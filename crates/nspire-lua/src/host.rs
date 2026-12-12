//! The child process: one Lua 5.1 state with `string`, `table`, `math` and the safe part of the base library, and
//! the subset of TI's API built so far. It reads requests on stdin and answers on stdout (see `protocol`).

use std::cell::Cell;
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
/// A request that runs longer ends with an error; the app kills the process a little later.
const SOFT_LIMIT: Duration = Duration::from_secs(1);
/// TI's default font size.
const DEFAULT_SIZE: f64 = 12.0;

#[derive(Default)]
struct Out {
	lines: Vec<String>,
	ops: usize,
	width: f64,
	height: f64,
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

/// `gc`: records drawing calls when `record`, only measures otherwise (`platform.withGC`).
struct Gc {
	record: bool,
	size: Cell<f64>,
}

impl Gc {
	fn op(&self, lua: &Lua, op: DrawOp) -> mlua::Result<()> {
		if !self.record {
			return Ok(());
		}
		let mut out = lua.app_data_mut::<Out>().ok_or_else(|| Error::runtime("no output"))?;
		out.ops += 1;
		if out.ops > MAX_OPS {
			return Err(Error::runtime("too many drawing calls in one paint"));
		}
		let mut parts = vec!["op".to_string()];
		parts.extend(op.encode());
		out.lines.push(protocol::line(&parts));
		Ok(())
	}
}

fn byte(v: f64) -> u8 {
	v.clamp(0.0, 255.0) as u8
}

fn points(t: &Table) -> mlua::Result<Vec<(f64, f64)>> {
	let v: Vec<f64> = t.clone().sequence_values().collect::<mlua::Result<_>>()?;
	Ok(v.as_chunks::<2>().0.iter().map(|&[x, y]| (x, y)).collect())
}

impl UserData for Gc {
	fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
		m.add_method("setColorRGB", |lua, gc, (r, g, b): (f64, Option<f64>, Option<f64>)| {
			let (r, g, b) = match (g, b) {
				(Some(g), Some(b)) => (byte(r), byte(g), byte(b)),
				_ => {
					let v = r.clamp(0.0, f64::from(0xff_ffff_u32)) as u32;
					((v >> 16) as u8, (v >> 8) as u8, v as u8)
				}
			};
			gc.op(lua, DrawOp::Color(r, g, b))
		});
		m.add_method("setFont", |lua, gc, (family, style, size): (String, String, f64)| {
			gc.size.set(size);
			gc.op(
				lua,
				DrawOp::Font {
					serif: family == "serif",
					bold: style.contains('b'),
					italic: style.contains('i'),
					size,
				},
			)
		});
		m.add_method("setPen", |lua, gc, (size, style): (Option<String>, Option<String>)| {
			let width = match size.as_deref() {
				Some("medium") => 2.0,
				Some("thick") => 3.0,
				_ => 1.0,
			};
			let broken = matches!(style.as_deref(), Some("dotted" | "dashed"));
			gc.op(lua, DrawOp::Pen { width, broken })
		});
		m.add_method(
			"drawString",
			|lua, gc, (text, x, y, align): (String, f64, f64, Option<String>)| {
				let align = align.unwrap_or_else(|| "top".into());
				gc.op(lua, DrawOp::Text { text, x, y, align })
			},
		);
		for (name, fill) in [("drawRect", false), ("fillRect", true)] {
			m.add_method(name, move |lua, gc, (x, y, w, h): (f64, f64, f64, f64)| {
				gc.op(lua, DrawOp::Rect { x, y, w, h, fill })
			});
		}
		m.add_method("drawLine", |lua, gc, (a, b, c, d): (f64, f64, f64, f64)| {
			gc.op(lua, DrawOp::Line(a, b, c, d))
		});
		for (name, fill) in [("drawPolyLine", false), ("fillPolygon", true)] {
			m.add_method(name, move |lua, gc, t: Table| {
				gc.op(
					lua,
					DrawOp::Poly {
						points: points(&t)?,
						fill,
					},
				)
			});
		}
		for (name, fill) in [("drawArc", false), ("fillArc", true)] {
			m.add_method(
				name,
				move |lua, gc, (x, y, w, h, start, sweep): (f64, f64, f64, f64, f64, f64)| {
					gc.op(
						lua,
						DrawOp::Arc {
							rect: [x, y, w, h],
							start,
							sweep,
							fill,
						},
					)
				},
			);
		}
		// ponytail: fixed metrics (0.6 em per character); send the app's font metrics at start when layouts need them.
		m.add_method("getStringWidth", |_, gc, s: String| {
			Ok((s.chars().count() as f64 * gc.size.get() * 0.6).round())
		});
		m.add_method("getStringHeight", |_, gc, _: String| Ok((gc.size.get() * 1.4).round()));
		m.add_method("clipRect", |_, _, _: MultiValue| Ok(()));
	}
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
			let gc = lua.create_userdata(Gc {
				record: false,
				size: Cell::new(DEFAULT_SIZE),
			})?;
			let mut args = MultiValue::new();
			args.extend(rest);
			args.push_back(Value::UserData(gc));
			f.call::<MultiValue>(args)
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
	let cursor = lua.create_table()?;
	for name in ["set", "show", "hide"] {
		cursor.raw_set(name, lua.create_function(|_, _: MultiValue| Ok(()))?)?;
	}
	g.raw_set("cursor", cursor)?;
	Ok(lua)
}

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
		out.ops = 0;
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
			let gc = lua.create_userdata(Gc {
				record: true,
				size: Cell::new(DEFAULT_SIZE),
			})?;
			call_on(lua, "paint", (gc,).into_lua_multi(lua)?)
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
