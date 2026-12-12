//! The child process: one Lua 5.1 state with `string`, `table`, `math` and the safe part of the base library, and
//! the subset of TI's API built so far. It reads requests on stdin and answers on stdout (see `protocol`).

use std::io::{BufRead, Write};
use std::time::{Duration, Instant};

use mlua::{
	ChunkMode, Error, HookTriggers, IntoLuaMulti, Lua, LuaOptions, MultiValue, StdLib, Table, UserData,
	UserDataMethods, Value, VmState,
};

use crate::protocol::{self, DrawOp};

/// Memory for the Lua state.
pub const MEMORY: usize = 64 << 20;
/// Drawing calls in one `on.paint`.
const MAX_OPS: usize = 100_000;
/// Bytes of drawing calls in one `on.paint`: the app replays them on its GUI thread, so they must stay cheap.
const MAX_OP_BYTES: usize = 512 << 10;
/// Characters of one `drawString`: more can never show on a page, and each costs the app a glyph.
const MAX_TEXT: usize = 1024;
/// A request that runs longer ends with an error; the app kills the process a little later.
const SOFT_LIMIT: Duration = Duration::from_secs(1);
/// TI's default font size.
const DEFAULT_SIZE: f64 = 12.0;

#[derive(Default)]
struct Out {
	lines: Vec<String>,
	ops: usize,
	op_bytes: usize,
	width: f64,
	height: f64,
	/// The gc in use records drawing calls (`on.paint`) rather than only measuring.
	record: bool,
	/// Its font size.
	size: f64,
	/// `platform.window:setBackgroundColor`, painted before `on.paint`.
	background: Option<(u8, u8, u8)>,
}

struct Deadline(Instant);

struct Started(Instant);

fn emit<S: AsRef<str>>(lua: &Lua, parts: &[S]) {
	if let Some(mut out) = lua.app_data_mut::<Out>() {
		out.lines.push(protocol::line(parts));
	}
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

fn size(lua: &Lua) -> f64 {
	lua.app_data_ref::<Out>().map_or(DEFAULT_SIZE, |o| o.size)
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
				out.size = size;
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
			|lua, (_, mut text, x, y, align): (Value, String, f64, f64, Option<String>)| {
				if let Some((cut, _)) = text.char_indices().nth(MAX_TEXT) {
					text.truncate(cut);
				}
				let align = align.unwrap_or_else(|| "top".into());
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
	// ponytail: fixed metrics (0.6 em per character); send the app's font metrics at start when layouts need them.
	mt.raw_set(
		"getStringWidth",
		lua.create_function(|lua, (_, s): (Value, String)| Ok((s.chars().count() as f64 * size(lua) * 0.6).round()))?,
	)?;
	mt.raw_set(
		"getStringHeight",
		lua.create_function(|lua, _: MultiValue| Ok((size(lua) * 1.4).round()))?,
	)?;
	mt.raw_set("clipRect", lua.create_function(|_, _: MultiValue| Ok(()))?)?;
	Ok(mt)
}

/// A fresh `gc`: TI's defaults, recording when `record`.
fn new_gc(lua: &Lua, record: bool) -> mlua::Result<Table> {
	if let Some(mut out) = lua.app_data_mut::<Out>() {
		out.record = record;
		out.size = DEFAULT_SIZE;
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
			emit(lua, &["print".to_string(), text.join("\t")]);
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
			let (record, size) = lua
				.app_data_ref::<Out>()
				.map_or((false, DEFAULT_SIZE), |o| (o.record, o.size));
			let mut args = rest;
			args.push_back(Value::Table(new_gc(lua, false)?));
			let result = f.call::<MultiValue>(args);
			if let Some(mut out) = lua.app_data_mut::<Out>() {
				(out.record, out.size) = (record, size);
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
		(out.ops, out.op_bytes) = (0, 0);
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
	let stdin = std::io::stdin().lock();
	let mut stdout = std::io::stdout().lock();
	for line in stdin.lines() {
		let Ok(line) = line else { break };
		if let Err(e) = handle(&lua, &protocol::fields(&line)) {
			emit(&lua, &["error".to_string(), message(&e)]);
		}
		let lines = lua
			.app_data_mut::<Out>()
			.map(|mut o| std::mem::take(&mut o.lines))
			.unwrap_or_default();
		for l in lines {
			if stdout.write_all(l.as_bytes()).is_err() {
				return std::process::ExitCode::FAILURE;
			}
		}
		if stdout.write_all(b"done\n").and_then(|()| stdout.flush()).is_err() {
			return std::process::ExitCode::FAILURE;
		}
	}
	std::process::ExitCode::SUCCESS
}
