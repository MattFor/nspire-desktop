//! The child process: one Lua 5.1 state with `string`, `table`, `math` and the safe part of the base library, and
//! TI's API (`prelude.lua`). It reads requests on stdin and answers on stdout (see `protocol`).

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::time::{Duration, Instant};

use rustix::time::{ClockId, clock_gettime};

use mlua::{
	ChunkMode, Debug, DebugEvent, Error, Function, HookTriggers, IntoLuaMulti, Lua, LuaOptions, MultiValue, StdLib,
	Table, Value, Variadic, VmState,
};

use crate::{physics, protocol, scope, value};

/// Memory for the Lua state.
pub const MEMORY: usize = 64 << 20;
/// Drawing calls in one `on.paint`.
const MAX_OPS: usize = 5_000;
/// Bytes of drawing calls in one `on.paint`: the app replays them.
const MAX_OP_BYTES: usize = 512 << 10;
/// Characters of one `drawString`: more can never show on a page, and each costs the app a glyph.
const MAX_TEXT: usize = 1000;
/// Characters `print` writes during one request; the rest is dropped.
const MAX_PRINT: usize = 256 << 10;
/// Other calls that reach the app during one request, and their bytes.
const MAX_EVENTS: usize = 2_000;
const MAX_EVENT_BYTES: usize = 1 << 20;
/// Bytes of new images during one request.
const MAX_IMAGE_BYTES: usize = 16 << 20;
/// A request that takes more processor time ends with an error; the app kills the process a little later.
const SOFT_LIMIT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Out {
	lines: Vec<String>,
	ops: usize,
	op_bytes: usize,
	printed: usize,
	events: usize,
	event_bytes: usize,
	image_bytes: usize,
}

/// The processor time of the process at which the request ends. The clock would stop a script early on a busy machine.
struct Deadline(Duration);

fn cpu_time() -> Duration {
	clock_gettime(ClockId::ProcessCPUTime).try_into().unwrap_or_default()
}

/// The Script Editor's breakpoints, and the step it asked for.
#[derive(Default)]
struct Debugger {
	/// Whether the script starts with its breakpoints enabled.
	on: bool,
	lines: HashSet<usize>,
	/// Of a script that started so: the line and the local variables of each place where it can stop, the place that
	/// was last asked about, and where the breakpoints of other lines stop.
	places: Vec<(usize, Vec<String>)>,
	place: usize,
	stops: HashMap<usize, usize>,
	/// Stop at the next line that runs no deeper than this.
	step: Option<usize>,
	/// The globals from before the script.
	own: HashSet<String>,
}

/// Globals and callers the debugger shows, and characters of each text.
const MAX_SHOWN: usize = 500;
const MAX_SHOWN_TEXT: usize = 200;

/// The host's own calls that the app sees as fields of text.
type Fields = Variadic<Value>;

/// One field: text as it is, anything else as Lua writes it.
fn field(v: &Value) -> String {
	match v {
		Value::String(s) => s.to_string_lossy(),
		v => v.to_string().unwrap_or_default(),
	}
}

/// Tells the app something: see `protocol`.
fn emit(lua: &Lua, args: Fields) -> mlua::Result<()> {
	let mut parts: Vec<String> = args.iter().map(field).collect();
	let name = parts.first().cloned().unwrap_or_default();
	if !matches!(name.as_str(), "timer" | "invalidate") {
		parts.insert(0, "call".into());
	}
	let mut out = lua.app_data_mut::<Out>().ok_or_else(|| Error::runtime("no output"))?;
	if name == "drop" {
		// Comes from the garbage collector, where an error would end up anywhere: nothing to count.
	} else if name == "image"
		&& let (Some(last), Some(Value::String(data))) = (parts.last_mut(), args.last())
	{
		// The picture's bytes, one character each.
		*last = data.as_bytes().iter().map(|b| char::from(*b)).collect();
		out.image_bytes = out.image_bytes.saturating_add(last.len());
		if out.image_bytes > MAX_IMAGE_BYTES {
			return Err(fail(lua, "too many images at once"));
		}
	} else {
		out.events += 1;
		out.event_bytes = out.event_bytes.saturating_add(parts.iter().map(String::len).sum());
		if out.events > MAX_EVENTS || out.event_bytes > MAX_EVENT_BYTES {
			return Err(fail(lua, "too many calls at once"));
		}
	}
	out.lines.push(protocol::line(&parts));
	Ok(())
}

/// Records one drawing call. A shape's points come in a table: Lua passes at most 8000 values.
fn op(lua: &Lua, args: Fields) -> mlua::Result<()> {
	let mut parts = vec!["op".to_owned()];
	for v in args.iter() {
		match v {
			Value::Table(points) => {
				for v in points.sequence_values::<Value>() {
					parts.push(field(&v?));
				}
			}
			v => parts.push(cut(field(v), MAX_TEXT)),
		}
	}
	let line = protocol::line(&parts);
	let mut out = lua.app_data_mut::<Out>().ok_or_else(|| Error::runtime("no output"))?;
	out.ops += 1;
	out.op_bytes += line.len();
	if out.ops > MAX_OPS {
		return Err(fail(lua, "too many drawing calls in one paint"));
	}
	if out.op_bytes > MAX_OP_BYTES {
		return Err(fail(lua, "too much drawing in one paint"));
	}
	out.lines.push(line);
	Ok(())
}

/// The first `max` characters.
fn cut(mut text: String, max: usize) -> String {
	if let Some((at, _)) = text.char_indices().nth(max) {
		text.truncate(at);
	}
	text
}

/// Asks the app and waits for its answer. The script's time stands still; the app counts its work to measure text.
fn ask(lua: &Lua, args: Fields) -> mlua::Result<Variadic<String>> {
	question(lua, args.iter().map(field).collect()).map(Variadic::from_iter)
}

fn question(lua: &Lua, mut parts: Vec<String>) -> mlua::Result<Vec<String>> {
	let measure = parts.first().is_some_and(|p| p == "measure");
	if measure {
		parts = parts.into_iter().map(|p| cut(p, MAX_TEXT)).collect();
	}
	parts.insert(0, "ask".to_owned());
	if let Some(mut o) = lua.app_data_mut::<Out>() {
		o.lines.push(protocol::line(&parts));
	}
	flush(lua, "").map_err(Error::external)?;
	let mut line = String::new();
	if !matches!(std::io::stdin().read_line(&mut line), Ok(n) if n > 0) {
		// The app is gone.
		std::process::exit(0);
	}
	Ok(protocol::fields(line.trim_end_matches('\n'))
		.into_iter()
		.skip(1)
		.collect())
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

/// An error at the line of the script that runs.
pub(crate) fn fail(lua: &Lua, message: &str) -> Error {
	let line = (0..64).find_map(|level| {
		lua.inspect_stack(level, |d| {
			(d.source().short_src.as_deref() == Some("script"))
				.then(|| d.current_line())
				.flatten()
		})?
	});
	Error::runtime(match line {
		Some(n) => format!("script:{n}: {message}"),
		None => message.to_owned(),
	})
}

/// A message without mlua's wrapping, and the stack below it.
fn message(e: &Error) -> (String, String) {
	match e {
		Error::RuntimeError(m) | Error::SyntaxError { message: m, .. } => {
			let (m, stack) = m.split_once("\nstack traceback:").unwrap_or((m, ""));
			(m.to_owned(), stack.to_owned())
		}
		Error::CallbackError { cause, traceback } => {
			let (m, stack) = message(cause);
			(m, if stack.is_empty() { traceback.clone() } else { stack })
		}
		Error::MemoryError(_) => ("not enough memory".into(), String::new()),
		e => (e.to_string(), String::new()),
	}
}

/// An error for a script that runs too long.
pub(crate) fn in_time(lua: &Lua) -> mlua::Result<()> {
	match lua.app_data_ref::<Deadline>() {
		Some(d) if cpu_time() > d.0 => Err(fail(lua, "the script ran too long")),
		_ => Ok(()),
	}
}

/// Ends a script that runs too long; with `lines`, looks for breakpoints too, which costs time on every line.
fn hook(lua: &Lua, lines: bool) -> mlua::Result<()> {
	let mut when = HookTriggers::new().every_nth_instruction(10_000);
	when.every_line = lines;
	lua.set_hook(when, |lua, d| {
		if d.event() == DebugEvent::Line {
			at_line(lua, d)?;
			return Ok(VmState::Continue);
		}
		in_time(lua).map(|()| VmState::Continue)
	})
}

/// `ev debug LINE…` stops the script at these lines; without lines it runs on at full speed.
fn debug(lua: &Lua, lines: &[String]) -> mlua::Result<()> {
	let mut hooked = !lines.is_empty();
	if let Some(mut d) = lua.app_data_mut::<Debugger>() {
		d.on = true;
		d.lines = lines
			.iter()
			.filter_map(|l| l.parse().ok())
			.map(|l| d.stops.get(&l).copied().unwrap_or(l))
			.collect();
		d.step = None;
		hooked &= d.places.is_empty();
	}
	hook(lua, hooked)
}

/// The script with a call to [`at`] wherever it can stop: only so the debugger gets its local variables. `None` when
/// that takes more than Lua allows, such as 60 outer variables in a function.
fn debugged(lua: &Lua, source: &str) -> mlua::Result<Option<Function>> {
	let Some(s) = scope::instrument(source) else {
		return Ok(None);
	};
	let chunk = lua.load(s.source).set_name("=script").set_mode(ChunkMode::Text);
	let Ok(script) = chunk.into_function() else {
		return Ok(None);
	};
	let name = s.at.clone();
	let first = lua.create_function(move |lua, ()| {
		lua.globals().raw_set(name.as_str(), Value::Nil)?;
		lua.create_function(at)
	})?;
	lua.globals().raw_set(s.at, first)?;
	if let Some(mut d) = lua.app_data_mut::<Debugger>() {
		d.lines = d.lines.iter().map(|l| s.stops.get(l).copied().unwrap_or(*l)).collect();
		(d.places, d.stops) = (s.places, s.stops);
	}
	hook(lua, false)?;
	Ok(Some(script))
}

/// A script that is debugged calls this at each place where it can stop: with the place's number, for whether it
/// stops there, and then with functions that read the local variables.
fn at(lua: &Lua, args: Variadic<Value>) -> mlua::Result<bool> {
	let place = args.first().and_then(Value::as_usize);
	let (line, names) = {
		let Some(mut d) = lua.app_data_mut::<Debugger>() else {
			return Ok(false);
		};
		if let Some(n) = place {
			d.place = n;
		}
		let Some((line, names)) = d.places.get(d.place) else {
			return Ok(false);
		};
		if place.is_some() {
			let (hit, step) = (d.lines.contains(line), d.step);
			drop(d);
			return Ok(hit || step.is_some_and(|s| s == usize::MAX || depth(lua) <= s));
		}
		(*line, names.clone())
	};
	let mut values = Vec::new();
	for read in args.iter().filter_map(Value::as_function) {
		values.extend(read.call::<MultiValue>(())?);
	}
	// Lua gives a function with `...` a variable `arg`, which is nil when the function uses `...` itself.
	let locals = (names.iter().zip(&values))
		.filter(|(n, v)| *n != "arg" || !v.is_nil())
		.map(|(n, v)| shown(n, v))
		.collect();
	pause(lua, line, Some(locals))?;
	Ok(true)
}

/// How many calls run.
fn depth(lua: &Lua) -> usize {
	let runs = |level| lua.inspect_stack(level, |_| ()).is_some();
	let (mut low, mut high) = (0, 1);
	while runs(high) {
		(low, high) = (high, high * 2);
	}
	while high - low > 1 {
		let mid = usize::midpoint(low, high);
		if runs(mid) { low = mid } else { high = mid }
	}
	high
}

/// A line of the script is about to run: at a breakpoint or a step's end, waits for the editor's word.
fn at_line(lua: &Lua, d: &Debug) -> mlua::Result<()> {
	let line = match d.current_line() {
		Some(l) if d.source().short_src.as_deref() == Some("script") => l,
		_ => return Ok(()),
	};
	let (hit, step) = match lua.app_data_ref::<Debugger>() {
		Some(b) => (b.lines.contains(&line), b.step),
		None => return Ok(()),
	};
	if !hit && step.is_none_or(|s| s != usize::MAX && depth(lua) > s) {
		return Ok(());
	}
	pause(lua, line, None)
}

/// The script stands at `line` until the editor answers `run`, `into` or `over`, with the breakpoints. `locals` are
/// unknown when the script started without breakpoints.
fn pause(lua: &Lua, line: usize, locals: Option<Vec<[String; 3]>>) -> mlua::Result<()> {
	let mut callers = callers(lua);
	if let Some(c) = callers.first_mut() {
		c.1 = line;
	}
	let callers: Vec<_> = callers
		.iter()
		.map(|(name, line)| format!("{name}, line {line}"))
		.collect();
	let mut parts = vec!["pause".to_owned(), line.to_string(), callers.join("\n")];
	parts.push(locals.as_ref().map(|l| l.len().to_string()).unwrap_or_default());
	parts.extend(locals.into_iter().flatten().flatten());
	parts.extend(globals(lua));
	let answer = question(lua, parts)?;
	let (how, lines) = answer.split_first().map_or(("run", &[][..]), |(h, l)| (h.as_str(), l));
	debug(lua, lines)?;
	let step = match how {
		"into" => Some(usize::MAX),
		"over" => Some(depth(lua)),
		_ => return Ok(()),
	};
	let mut hooked = false;
	if let Some(mut d) = lua.app_data_mut::<Debugger>() {
		d.step = step;
		hooked = d.places.is_empty();
	}
	if hooked { hook(lua, true) } else { Ok(()) }
}

/// The script's functions that run and the line of each, the innermost first.
fn callers(lua: &Lua) -> Vec<(String, usize)> {
	let on: Option<Table> = lua.globals().raw_get("on").ok();
	let handler = |f: &Function| {
		on.as_ref()?
			.pairs::<String, Value>()
			.filter_map(Result::ok)
			.find(|(_, v)| v.as_function() == Some(f))
			.map(|(name, _)| format!("on.{name}"))
	};
	(0..MAX_SHOWN)
		.map_while(|level| {
			lua.inspect_stack(level, |d| {
				let s = d.source();
				(s.short_src.as_deref() == Some("script")).then(|| {
					let name = match s.what {
						"main" => "main chunk".to_owned(),
						_ => handler(&d.function())
							.or_else(|| d.names().name.map(|n| n.to_string()))
							.unwrap_or_else(|| "function".to_owned()),
					};
					(name, d.current_line().unwrap_or(0))
				})
			})
		})
		.flatten()
		.collect()
}

/// A variable's name, type and value for the debugger; no metamethod runs.
fn shown(name: &str, v: &Value) -> [String; 3] {
	let text = match v {
		Value::String(s) => format!("\"{}\"", s.to_string_lossy()),
		Value::Nil | Value::Boolean(_) | Value::Integer(_) | Value::Number(_) => field(v),
		_ => String::new(),
	};
	[
		cut(name.to_owned(), MAX_SHOWN_TEXT),
		if v.is_integer() { "number" } else { v.type_name() }.to_owned(),
		cut(text, MAX_SHOWN_TEXT),
	]
}

/// The script's own globals by name.
fn globals(lua: &Lua) -> Vec<String> {
	let mut all = Vec::new();
	let _ = lua.globals().for_each(|k: Value, v: Value| {
		let Value::String(k) = k else { return Ok(()) };
		let k = k.to_string_lossy();
		if lua.app_data_ref::<Debugger>().is_some_and(|d| !d.own.contains(&k)) {
			all.push(shown(&k, &v));
		}
		Ok(())
	});
	all.sort();
	all.truncate(MAX_SHOWN);
	all.into_flattened()
}

/// Loads a chunk as text only: Lua 5.1 bytecode is not safe to load.
fn load_text(lua: &Lua, source: &str, name: Option<String>) -> mlua::Result<MultiValue> {
	let chunk = lua
		.load(source)
		.set_name(format!("={}", name.unwrap_or_else(|| "string".into())))
		.set_mode(ChunkMode::Text);
	match chunk.into_function() {
		Ok(f) => (f,).into_lua_multi(lua),
		Err(e) => (Value::Nil, message(&e).0).into_lua_multi(lua),
	}
}

/// The Lua state with the safe libraries and TI's API.
pub fn state() -> mlua::Result<Lua> {
	let lua = Lua::new_with(StdLib::STRING | StdLib::TABLE | StdLib::MATH, LuaOptions::default())?;
	lua.set_memory_limit(MEMORY)?;
	lua.set_app_data(Out::default());
	lua.set_app_data(Deadline(cpu_time() + SOFT_LIMIT));
	hook(&lua, false)?;
	let g = lua.globals();
	for name in ["dofile", "loadfile", "require", "module"] {
		g.raw_set(name, Value::Nil)?;
	}
	g.get::<Table>("string")?.raw_set("dump", Value::Nil)?;
	g.raw_set(
		"loadstring",
		lua.create_function(|lua, (s, name): (String, Option<String>)| load_text(lua, &s, name))?,
	)?;
	g.raw_set(
		"load",
		lua.create_function(|lua, (f, name): (Function, Option<String>)| {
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
			if let Some(mut o) = lua.app_data_mut::<Out>() {
				o.printed = o.printed.saturating_add(text.len() + 1);
				if o.printed <= MAX_PRINT {
					o.lines.push(protocol::line(&["print", &text]));
				}
			}
			Ok(())
		})?,
	)?;
	let timer = lua.create_table()?;
	let started = Instant::now();
	timer.raw_set(
		"getMilliSecCounter",
		lua.create_function(move |_, ()| Ok((started.elapsed().as_millis() & 0xffff_ffff) as f64))?,
	)?;
	g.raw_set("timer", timer)?;
	let host: Table = lua.load(include_str!("prelude.lua")).set_name("=prelude").call((
		lua.create_function(emit)?,
		lua.create_function(ask)?,
		lua.create_function(op)?,
		lua.create_function(|_, v: Value| Ok(value::to_ti(&v)))?,
		lua.create_function(|lua, s: String| {
			Ok(match value::from_ti(lua, &s)? {
				Some(v) => (true, v),
				None => (false, Value::Nil),
			})
		})?,
		lua.create_function(|lua, v: Value| match v {
			Value::Error(e) => Ok(Value::String(lua.create_string(message(&e).0)?)),
			v => Ok(v),
		})?,
		lua.create_function(|_, codes: Variadic<u32>| {
			Ok(codes
				.iter()
				.map(|c| char::from_u32(*c).unwrap_or('\u{fffd}'))
				.collect::<String>())
		})?,
		lua.create_function(|lua, (s, name): (String, String)| load_text(lua, &s, Some(name)))?,
		lua.create_function(|lua, ()| physics::module(lua))?,
	))?;
	// Only the prelude makes userdata: `__gc` runs without the instruction hook.
	g.raw_set("newproxy", Value::Nil)?;
	lua.set_named_registry_value("nspire.host", host)?;
	let own = lua
		.globals()
		.pairs::<String, Value>()
		.filter_map(|p| Some(p.ok()?.0))
		.collect();
	lua.set_app_data(Debugger {
		own,
		..Debugger::default()
	});
	Ok(lua)
}

/// The `platform.apilevel = '…'` at the start of a line, which TI reads before it runs the script.
fn api_level(source: &str) -> Option<&str> {
	let line = source.lines().find(|l| {
		let l = l.trim_start();
		l.starts_with("platform.apilevel") || l.starts_with("platform.apiLevel")
	})?;
	let v = line.split_once('=')?.1.trim_start();
	let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
	let v = v[1..].split_once(quote)?.0;
	v.parse::<f64>().ok().map(|_| v)
}

/// Runs one request.
pub fn handle(lua: &Lua, f: &[String]) -> mlua::Result<()> {
	lua.set_app_data(Deadline(cpu_time() + SOFT_LIMIT));
	if let Some(mut d) = lua.app_data_mut::<Debugger>() {
		d.step = None;
	}
	if let Some(mut out) = lua.app_data_mut::<Out>() {
		let lines = std::mem::take(&mut out.lines);
		*out = Out {
			lines,
			..Out::default()
		};
	}
	let host: Table = lua.named_registry_value("nspire.host")?;
	let strings = |from: usize| -> mlua::Result<MultiValue> {
		f.iter()
			.skip(from)
			.map(|a| Ok(Value::String(lua.create_string(a)?)))
			.collect()
	};
	match f.first().map(String::as_str) {
		// start W H API HANDHELD STATE SOURCE (NAME W H)…
		Some("start") if f.len() >= 7 => {
			let source = &f[6];
			let script = lua
				.load(source.as_str())
				.set_name("=script")
				.set_mode(ChunkMode::Text)
				.into_function()?;
			let on = lua.app_data_ref::<Debugger>().is_some_and(|d| d.on);
			let script = if on { debugged(lua, source)? } else { None }.unwrap_or(script);
			let level = api_level(source).unwrap_or(if f[3].is_empty() { "2.7" } else { &f[3] });
			let mut args = strings(7)?;
			args.push_front(Value::Function(script));
			for a in [&f[5], &f[4], &f[2], &f[1], level] {
				args.push_front(Value::String(lua.create_string(a)?));
			}
			host.get::<Function>("start")?.call(args)
		}
		Some("paint") => {
			host.get::<Function>("size")?.call::<()>(strings(1)?)?;
			host.get::<Function>("paint")?.call(())
		}
		Some("ev") if f.get(1).is_some_and(|n| n == "debug") => debug(lua, &f[2..]),
		Some("ev") if f.len() >= 2 => match host.get::<Value>(f[1].as_str())? {
			Value::Function(h) => h.call(strings(2)?),
			_ => host.get::<Function>("call")?.call(strings(1)?),
		},
		_ => Err(Error::runtime("unknown request")),
	}
}

/// Whether the script's `platform.registerErrorHandler` function took the error.
fn handled(lua: &Lua, text: &str, stack: &str) -> bool {
	let (line, text) = text
		.strip_prefix("script:")
		.and_then(|m| m.split_once(": "))
		.unwrap_or(("0", text));
	let stack: Vec<&str> = stack
		.lines()
		.map(str::trim)
		.filter(|l| l.starts_with("script:"))
		.collect();
	let call = || {
		lua.named_registry_value::<Table>("nspire.host")?
			.get::<Function>("error")?
			.call::<bool>((line, text, stack.join("\n")))
	};
	call().unwrap_or(false)
}

/// The host's main loop.
pub fn run() -> std::process::ExitCode {
	let lua = match state() {
		Ok(l) => l,
		Err(e) => {
			let _ = std::io::stdout().write_all(protocol::line(&["error".to_string(), message(&e).0]).as_bytes());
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
		let f = protocol::fields(line.trim_end_matches('\n'));
		if let Err(e) = handle(&lua, &f) {
			let (text, stack) = message(&e);
			// Not for the first run, as in TI; and an overrun leaves no time for a handler.
			let own = f[0] != "start" && !text.ends_with("the script ran too long") && handled(&lua, &text, &stack);
			if !own && let Some(mut o) = lua.app_data_mut::<Out>() {
				o.lines.push(protocol::line(&["error".to_owned(), cut(text, MAX_TEXT)]));
			}
		}
		if flush(&lua, "done\n").is_err() {
			return std::process::ExitCode::FAILURE;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::api_level;

	#[test]
	fn api_level_of_a_script() {
		assert_eq!(api_level("-- x\nplatform.apilevel = '2.3'\n"), Some("2.3"));
		assert_eq!(api_level("platform.apiLevel=\"1.0\" x = 1"), Some("1.0"));
		assert_eq!(api_level("-- platform.apilevel = '1.0'\nx = 1"), None);
		assert_eq!(api_level("platform.apilevel = 'é"), None);
		assert_eq!(api_level("platform.apilevel = "), None);
	}
}
