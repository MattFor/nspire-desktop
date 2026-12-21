//! The child process: one Lua 5.1 state with `string`, `table`, `math` and the safe part of the base library, and
//! the subset of TI's API built so far. It reads requests on stdin and answers on stdout (see `protocol`).

use std::io::Write;
use std::time::{Duration, Instant};

use mlua::{
	ChunkMode, Error, HookTriggers, IntoLuaMulti, Lua, LuaOptions, MultiValue, StdLib, Table, UserData,
	UserDataMethods, Value, VmState,
};

use crate::protocol::{self, DrawOp};

/// Memory for the Lua state.
pub const MEMORY: usize = 64 << 20;
/// Drawing calls in one `on.paint`.
const MAX_OPS: usize = 5_000;
/// Bytes of drawing calls in one `on.paint`: the app replays them on its GUI thread, so they must stay cheap.
const MAX_OP_BYTES: usize = 512 << 10;
/// Characters of one `drawString`: more can never show on a page, and each costs the app a glyph.
const MAX_TEXT: usize = 1024;
/// A request that runs longer ends with an error; the app kills the process a little later.
const SOFT_LIMIT: Duration = Duration::from_secs(1);
/// Characters `print` writes during one request; the rest is dropped.
const MAX_PRINT: usize = 256 << 10;

#[derive(Default)]
struct Out {
	lines: Vec<String>,
	ops: usize,
	op_bytes: usize,
	printed: usize,
	width: f64,
	height: f64,
	/// The gc in use records drawing calls (`on.paint`) rather than only measuring.
	record: bool,
	/// Its font: family, style, size.
	font: Font,
	/// `platform.window:setBackgroundColor`, painted before `on.paint`.
	background: Option<(u8, u8, u8)>,
}

#[derive(Clone, PartialEq)]
struct Font {
	family: String,
	style: String,
	size: f64,
}

impl Default for Font {
	fn default() -> Self {
		Font {
			family: "sansserif".into(),
			style: "r".into(),
			size: 12.0,
		}
	}
}

struct Deadline(Instant);

struct Started(Instant);

fn emit<S: AsRef<str>>(lua: &Lua, parts: &[S]) {
	if let Some(mut out) = lua.app_data_mut::<Out>() {
		out.lines.push(protocol::line(parts));
	}
}

/// Asks the app and waits for its answer. The script's time stands still, except while the app only measures text.
fn ask<S: AsRef<str>>(lua: &Lua, parts: &[S]) -> mlua::Result<Vec<String>> {
	let mut fields = vec!["ask"];
	fields.extend(parts.iter().map(AsRef::as_ref));
	emit(lua, &fields);
	flush(lua, "").map_err(Error::external)?;
	let t0 = Instant::now();
	let mut line = String::new();
	if !matches!(std::io::stdin().read_line(&mut line), Ok(n) if n > 0) {
		// The app is gone.
		std::process::exit(0);
	}
	if parts.first().is_some_and(|p| p.as_ref() != "measure")
		&& let Some(mut d) = lua.app_data_mut::<Deadline>()
	{
		d.0 += t0.elapsed();
	}
	let mut answer = protocol::fields(line.trim_end_matches('\n'));
	answer.remove(0);
	Ok(answer)
}

/// Writes what the script did so far, then `end`.
fn flush(lua: &Lua, end: &str) -> std::io::Result<()> {
	let lines = lua
		.app_data_mut::<Out>()
		.map(|mut o| std::mem::take(&mut o.lines))
		.unwrap_or_default();
	let mut stdout = std::io::stdout().lock();
	for l in lines {
		stdout.write_all(l.as_bytes())?;
	}
	stdout.write_all(end.as_bytes())?;
	stdout.flush()
}

/// The width and height of `text` in the gc's font.
fn measure(lua: &Lua, text: &str) -> mlua::Result<(f64, f64)> {
	let font = lua.app_data_ref::<Out>().map(|o| o.font.clone()).unwrap_or_default();
	let size = font.size.to_string();
	let a = ask(lua, &["measure", &font.family, &font.style, &size, text])?;
	let n = |i: usize| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(0.0);
	Ok((n(0), n(1)))
}

/// A message without mlua's wrapping and tracebacks.
fn message(e: &Error) -> String {
	match e {
		Error::RuntimeError(m) | Error::SyntaxError { message: m, .. } => {
			m.split("\nstack traceback:").next().unwrap_or_default().to_owned()
		}
		Error::CallbackError { cause, .. } => message(cause),
		Error::MemoryError(_) => "not enough memory".into(),
		e => e.to_string(),
	}
}

/// Records one drawing call, unless the gc only measures (`platform.withGC`).
fn op(lua: &Lua, op: DrawOp) -> mlua::Result<()> {
	let mut out = lua.app_data_mut::<Out>().ok_or_else(|| Error::runtime("no output"))?;
	if !out.record {
		return Ok(());
	}
	out.ops += 1;
	if out.ops > MAX_OPS {
		return Err(Error::runtime("too many drawing calls in one paint"));
	}
	let mut parts = vec!["op".to_string()];
	parts.extend(op.encode());
	let line = protocol::line(&parts);
	out.op_bytes += line.len();
	if out.op_bytes > MAX_OP_BYTES {
		return Err(Error::runtime("too much drawing in one paint"));
	}
	out.lines.push(line);
	Ok(())
}

fn byte(v: f64) -> u8 {
	v.clamp(0.0, 255.0) as u8
}

fn points(t: &Table) -> mlua::Result<Vec<(f64, f64)>> {
	let v: Vec<f64> = t.clone().sequence_values().collect::<mlua::Result<_>>()?;
	Ok(v.as_chunks::<2>().0.iter().map(|&[x, y]| (x, y)).collect())
}

/// The part of a string that can show on a page.
fn cut(mut text: String) -> String {
	if let Some((at, _)) = text.char_indices().nth(MAX_TEXT) {
		text.truncate(at);
	}
	text
}

/// The `gc` metatable. The methods live in it (`__index` is itself), so scripts can add their own, as TI's
/// Stopwatch does through `platform.withGC(getmetatable)`.
fn gc_metatable(lua: &Lua) -> mlua::Result<Table> {
	let mt = lua.create_table()?;
	mt.raw_set("__index", mt.clone())?;
	mt.raw_set(
		"setColorRGB",
		lua.create_function(|lua, (_, r, g, b): (Value, f64, Option<f64>, Option<f64>)| {
			let (r, g, b) = match (g, b) {
				(Some(g), Some(b)) => (byte(r), byte(g), byte(b)),
				_ => {
					let v = r.clamp(0.0, f64::from(0xff_ffff_u32)) as u32;
					((v >> 16) as u8, (v >> 8) as u8, v as u8)
				}
			};
			op(lua, DrawOp::Color(r, g, b))
		})?,
	)?;
	mt.raw_set(
		"setFont",
		lua.create_function(|lua, (_, family, style, size): (Value, String, String, f64)| {
			if let Some(mut out) = lua.app_data_mut::<Out>() {
				out.font = Font {
					family: family.clone(),
					style: style.clone(),
					size,
				};
			}
			op(
				lua,
				DrawOp::Font {
					serif: family == "serif",
					bold: style.contains('b'),
					italic: style.contains('i'),
					size,
				},
			)
		})?,
	)?;
	mt.raw_set(
		"setPen",
		lua.create_function(|lua, (_, size, style): (Value, Option<String>, Option<String>)| {
			let width = match size.as_deref() {
				Some("medium") => 2.0,
				Some("thick") => 3.0,
				_ => 1.0,
			};
			let broken = matches!(style.as_deref(), Some("dotted" | "dashed"));
			op(lua, DrawOp::Pen { width, broken })
		})?,
	)?;
	mt.raw_set(
		"drawString",
		lua.create_function(
			|lua, (_, text, x, y, align): (Value, String, f64, f64, Option<String>)| {
				let align = align.unwrap_or_else(|| "top".into());
				let text = cut(text);
				op(lua, DrawOp::Text { text, x, y, align })
			},
		)?,
	)?;
	for (name, fill) in [("drawRect", false), ("fillRect", true)] {
		let f = lua.create_function(move |lua, (_, x, y, w, h): (Value, f64, f64, f64, f64)| {
			op(lua, DrawOp::Rect { x, y, w, h, fill })
		})?;
		mt.raw_set(name, f)?;
	}
	mt.raw_set(
		"drawLine",
		lua.create_function(|lua, (_, a, b, c, d): (Value, f64, f64, f64, f64)| op(lua, DrawOp::Line(a, b, c, d)))?,
	)?;
	for (name, fill) in [("drawPolyLine", false), ("fillPolygon", true)] {
		let f = lua.create_function(move |lua, (_, t): (Value, Table)| {
			op(
				lua,
				DrawOp::Poly {
					points: points(&t)?,
					fill,
				},
			)
		})?;
		mt.raw_set(name, f)?;
	}
	for (name, fill) in [("drawArc", false), ("fillArc", true)] {
		let f = lua.create_function(
			move |lua, (_, x, y, w, h, start, sweep): (Value, f64, f64, f64, f64, f64, f64)| {
				op(
					lua,
					DrawOp::Arc {
						rect: [x, y, w, h],
						start,
						sweep,
						fill,
					},
				)
			},
		)?;
		mt.raw_set(name, f)?;
	}
	mt.raw_set(
		"getStringWidth",
		lua.create_function(|lua, (_, s): (Value, String)| Ok(measure(lua, &cut(s))?.0))?,
	)?;
	mt.raw_set(
		"getStringHeight",
		lua.create_function(|lua, (_, s): (Value, Option<String>)| Ok(measure(lua, &cut(s.unwrap_or_default()))?.1))?,
	)?;
	mt.raw_set("clipRect", lua.create_function(|_, _: MultiValue| Ok(()))?)?;
	Ok(mt)
}

/// A fresh `gc`: TI's defaults, recording when `record`.
fn new_gc(lua: &Lua, record: bool) -> mlua::Result<Table> {
	if let Some(mut out) = lua.app_data_mut::<Out>() {
		out.record = record;
		out.font = Font::default();
	}
	let gc = lua.create_table()?;
	gc.set_metatable(Some(lua.named_registry_value::<Table>("nspire.gc")?))?;
	Ok(gc)
}

struct Window;

impl UserData for Window {
	fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
		m.add_method("width", |lua, _, ()| {
			Ok(lua.app_data_ref::<Out>().map_or(0.0, |o| o.width))
		});
		m.add_method("height", |lua, _, ()| {
			Ok(lua.app_data_ref::<Out>().map_or(0.0, |o| o.height))
		});
		m.add_method("invalidate", |lua, _, _: MultiValue| {
			emit(lua, &["invalidate"]);
			Ok(())
		});
		m.add_method("setFocus", |_, _, _: MultiValue| Ok(()));
		m.add_method("setBackgroundColor", |lua, _, c: f64| {
			let v = c.clamp(0.0, f64::from(0xff_ffff_u32)) as u32;
			if let Some(mut out) = lua.app_data_mut::<Out>() {
				out.background = Some(((v >> 16) as u8, (v >> 8) as u8, v as u8));
			}
			Ok(())
		});
	}
}

/// Loads a chunk as text only: Lua 5.1 bytecode is not safe to load.
fn load_text(lua: &Lua, source: &str, name: Option<String>) -> mlua::Result<MultiValue> {
	let chunk = lua
		.load(source)
		.set_name(format!("={}", name.unwrap_or_else(|| "string".into())))
		.set_mode(ChunkMode::Text);
	match chunk.into_function() {
		Ok(f) => (f,).into_lua_multi(lua),
		Err(e) => (Value::Nil, message(&e)).into_lua_multi(lua),
	}
}

/// The Lua state with the safe libraries and TI's API.
pub fn state() -> mlua::Result<Lua> {
	let lua = Lua::new_with(StdLib::STRING | StdLib::TABLE | StdLib::MATH, LuaOptions::default())?;
	lua.set_memory_limit(MEMORY)?;
	lua.set_app_data(Out::default());
	lua.set_app_data(Deadline(Instant::now() + SOFT_LIMIT));
	lua.set_app_data(Started(Instant::now()));
	lua.set_hook(
		HookTriggers::new().every_nth_instruction(10_000),
		|lua, _| match lua.app_data_ref::<Deadline>() {
			Some(d) if Instant::now() > d.0 => Err(Error::runtime("the script ran too long")),
			_ => Ok(VmState::Continue),
		},
	)?;
	let g = lua.globals();
	for name in ["dofile", "loadfile", "require", "module", "gcinfo", "newproxy"] {
		g.raw_set(name, Value::Nil)?;
	}
	g.get::<Table>("string")?.raw_set("dump", Value::Nil)?;
	g.raw_set(
		"loadstring",
		lua.create_function(|lua, (s, name): (String, Option<String>)| load_text(lua, &s, name))?,
	)?;
	g.raw_set(
		"load",
		lua.create_function(|lua, (f, name): (mlua::Function, Option<String>)| {
			let mut source = String::new();
			loop {
				match f.call::<Option<String>>(())? {
					Some(piece) if !piece.is_empty() => source.push_str(&piece),
					_ => break,
				}
			}
			load_text(lua, &source, name)
		})?,
	)?;
	g.raw_set(
		"print",
		lua.create_function(|lua, args: MultiValue| {
			let text: Vec<String> = args.iter().map(|v| v.to_string()).collect::<mlua::Result<_>>()?;
			let text = text.join("\t");
			let fits = lua.app_data_mut::<Out>().is_some_and(|mut o| {
				o.printed = o.printed.saturating_add(text.len() + 1);
				o.printed <= MAX_PRINT
			});
			if fits {
				emit(lua, &["print", &text]);
			}
			Ok(())
		})?,
	)?;
	g.raw_set("on", lua.create_table()?)?;
	let platform = lua.create_table()?;
	platform.raw_set("window", Window)?;
	platform.raw_set("apilevel", "2.7")?;
	platform.raw_set(
		"withGC",
		lua.create_function(|lua, (f, rest): (mlua::Function, MultiValue)| {
			let (record, font) = lua
				.app_data_ref::<Out>()
				.map(|o| (o.record, o.font.clone()))
				.unwrap_or_default();
			let mut args = rest;
			args.push_back(Value::Table(new_gc(lua, false)?));
			let result = f.call::<MultiValue>(args);
			if let Some(mut out) = lua.app_data_mut::<Out>() {
				(out.record, out.font) = (record, font);
			}
			result
		})?,
	)?;
	g.raw_set("platform", platform)?;
	let timer = lua.create_table()?;
	timer.raw_set(
		"start",
		lua.create_function(|lua, period: f64| {
			let ms = (period * 1000.0).clamp(10.0, 86_400_000.0).round();
			emit(lua, &["timer".to_string(), ms.to_string()]);
			Ok(())
		})?,
	)?;
	timer.raw_set(
		"stop",
		lua.create_function(|lua, ()| {
			emit(lua, &["timer", "0"]);
			Ok(())
		})?,
	)?;
	timer.raw_set(
		"getMilliSecCounter",
		lua.create_function(|lua, ()| {
			Ok(lua
				.app_data_ref::<Started>()
				.map_or(0, |s| s.0.elapsed().as_millis() as u64 & 0xffff_ffff) as f64)
		})?,
	)?;
	g.raw_set("timer", timer)?;
	lua.set_named_registry_value("nspire.gc", gc_metatable(&lua)?)?;
	lua.load(PRELUDE).set_name("=prelude").exec()?;
	Ok(lua)
}

/// TI's calls that need nothing from the app yet.
// ponytail: var keeps values inside the script and math.eval answers nil; link both to the document's variables and
// the CAS when a script needs them shared.
const PRELUDE: &str = r#"
local values = {}
var = {
  store = function(name, value) values[string.lower(name)] = value end,
  recall = function(name) return values[string.lower(name)] end,
  monitor = function() end,
  unmonitor = function() end,
  list = function() local t = {} for k in pairs(values) do t[#t + 1] = k end return t end,
}
math.eval = function() return nil end
platform.hw = function() return 7 end
platform.isDeviceModeRendering = function() return false end
platform.isTabletModeRendering = function() return false end
local none = function() end
toolpalette = { register = none, enable = none, enableCopy = none, enableCut = none, enablePaste = none }
cursor = { set = none, show = none, hide = none }
-- TI's class(): instances of c look keys up in c, then in its parent; calling c makes one and runs its init.
function class(parent)
  local c = {}
  c.__index = function(_, k)
    local v = rawget(c, k)
    if v == nil and parent then v = parent[k] end
    return v
  end
  c.__call = function(cls, ...)
    local o = setmetatable({}, cls)
    if o.init then o:init(...) end
    return o
  end
  return setmetatable(c, c)
end
"#;

fn call_on(lua: &Lua, name: &str, args: MultiValue) -> mlua::Result<()> {
	let on: Table = lua.globals().get("on")?;
	match on.get::<Value>(name)? {
		Value::Function(f) => f.call(args),
		_ => Ok(()),
	}
}

fn set_size(lua: &Lua, w: Option<&String>, h: Option<&String>) {
	if let Some(mut out) = lua.app_data_mut::<Out>() {
		out.width = w.and_then(|v| v.parse().ok()).unwrap_or(out.width);
		out.height = h.and_then(|v| v.parse().ok()).unwrap_or(out.height);
	}
}

/// Runs one request.
pub fn handle(lua: &Lua, f: &[String]) -> mlua::Result<()> {
	lua.set_app_data(Deadline(Instant::now() + SOFT_LIMIT));
	if let Some(mut out) = lua.app_data_mut::<Out>() {
		(out.ops, out.op_bytes, out.printed) = (0, 0, 0);
	}
	match f.first().map(String::as_str) {
		Some("start") => {
			set_size(lua, f.get(1), f.get(2));
			let source = f.get(3).map_or("", String::as_str);
			lua.load(source).set_name("=script").set_mode(ChunkMode::Text).exec()?;
			call_on(lua, "construction", MultiValue::new())?;
			let (w, h) = lua.app_data_ref::<Out>().map_or((0.0, 0.0), |o| (o.width, o.height));
			call_on(lua, "resize", (w, h).into_lua_multi(lua)?)?;
			call_on(lua, "activate", MultiValue::new())
		}
		Some("paint") => {
			set_size(lua, f.get(1), f.get(2));
			let gc = new_gc(lua, true)?;
			let (bg, w, h) = lua
				.app_data_ref::<Out>()
				.map_or((None, 0.0, 0.0), |o| (o.background, o.width, o.height));
			if let Some((r, g, b)) = bg {
				op(lua, DrawOp::Color(r, g, b))?;
				op(
					lua,
					DrawOp::Rect {
						x: 0.0,
						y: 0.0,
						w,
						h,
						fill: true,
					},
				)?;
				op(lua, DrawOp::Color(0, 0, 0))?;
			}
			let result = call_on(lua, "paint", (gc,).into_lua_multi(lua)?);
			if let Some(mut out) = lua.app_data_mut::<Out>() {
				out.record = false;
			}
			result
		}
		Some("ev") => {
			let Some(name) = f.get(1) else { return Ok(()) };
			let mut args = MultiValue::new();
			for a in &f[2..] {
				let v = match name.as_str() {
					"charIn" | "arrowKey" => Value::String(lua.create_string(a)?),
					_ => Value::Number(a.parse().unwrap_or(0.0)),
				};
				args.push_back(v);
			}
			if name == "resize" {
				set_size(lua, f.get(2), f.get(3));
			}
			call_on(lua, name, args)
		}
		_ => Err(Error::runtime("unknown request")),
	}
}

/// The host's main loop.
pub fn run() -> std::process::ExitCode {
	let lua = match state() {
		Ok(l) => l,
		Err(e) => {
			let _ = std::io::stdout().write_all(protocol::line(&["error".to_string(), message(&e)]).as_bytes());
			return std::process::ExitCode::FAILURE;
		}
	};
	let mut line = String::new();
	loop {
		line.clear();
		// Not `lines()`, which holds the lock that `ask` needs.
		match std::io::stdin().read_line(&mut line) {
			Ok(n) if n > 0 => {}
			_ => return std::process::ExitCode::SUCCESS,
		}
		if let Err(e) = handle(&lua, &protocol::fields(line.trim_end_matches('\n'))) {
			emit(&lua, &["error".to_string(), message(&e)]);
		}
		if flush(&lua, "done\n").is_err() {
			return std::process::ExitCode::FAILURE;
		}
	}
}
