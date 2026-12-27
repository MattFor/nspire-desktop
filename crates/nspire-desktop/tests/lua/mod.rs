//! GUI cases for Lua pages: scripts of our own that draw, count, read the mouse and the keys, and hostile ones.

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;
use nspire_desktop::lua::{Script, Size, Worker};
use nspire_desktop::ui::scripteditor::{self, ScriptEditor};
use nspire_doc::apps::{App, NewApp, ScriptAccess};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Document, Edit, PaneId};

use super::common::texts;
use super::frame::find_type;
use super::pyeditor::{all, fill_form};
use super::{Ctx, check, find_check, tab};

/// The `nspire-lua-host` processes this test started.
fn hosts() -> usize {
	let me = std::process::id().to_string();
	std::fs::read_dir("/proc")
		.into_iter()
		.flatten()
		.flatten()
		.filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
		.filter(|stat| {
			let comm = stat.split(['(', ')']).nth(1).unwrap_or_default();
			let ppid = stat.rsplit(')').next().unwrap_or_default().split_whitespace().nth(1);
			comm == "nspire-lua-host" && ppid == Some(me.as_str())
		})
		.count()
}

/// A document whose first page runs the first script; the others share that page.
pub(super) fn open(c: &Ctx, name: &str, scripts: &[&str]) -> Result<(), String> {
	let app = |s: &str| NewApp::Lua { source: s.to_owned() };
	let mut doc = Document::new(app(scripts[0]));
	for (pane, s) in scripts.iter().enumerate().skip(1) {
		let pane = PaneId {
			problem: 0,
			page: 0,
			pane,
		};
		doc.apply(Edit::InsertApp { pane, app: app(s) })
			.map_err(|e| e.to_string())?;
	}
	let path = c.docs.join(name);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let n = c.w.document_titles().len();
	c.w.open_computer_document(path);
	c.wait("Lua document", || c.w.document_titles().len() == n + 1)
}

fn close(c: &Ctx) -> Result<(), String> {
	let n = c.w.document_titles().len();
	c.w.activate("close-document");
	c.wait("closed", || c.w.document_titles().len() + 1 == n)?;
	c.wait("hosts stopped", || hosts() == 0)
}

/// Pixels of exactly `rgb` on a screenshot.
pub(super) fn count(c: &Ctx, shot: &str, rgb: [u8; 3]) -> Result<usize, String> {
	let t = gdk::Texture::from_filename(c.h.shot(shot)?).map_err(|e| e.to_string())?;
	let stride = t.width() as usize * 4;
	let mut data = vec![0; stride * t.height() as usize];
	t.download(&mut data, stride);
	let [r, g, b] = rgb;
	Ok(data.chunks(4).filter(|p| p[..3] == [b, g, r]).count())
}

/// The text of TI's error pages that show.
fn errors(c: &Ctx) -> Vec<String> {
	texts(c.w.win.upcast_ref())
		.into_iter()
		.filter(|s| s.starts_with("Error\n\n") || s.starts_with("Insufficient Memory"))
		.collect()
}

/// Runs the main loop for `time` or until `done`: the CPU time of all its turns, and of the longest.
fn gtk_time(time: Duration, done: impl Fn() -> bool) -> (Duration, Duration) {
	let (cpu, mut slowest) = (nspire_test::CpuInstant::now(), Duration::ZERO);
	let (ctx, start) = (gtk::glib::MainContext::default(), std::time::Instant::now());
	while start.elapsed() < time && !done() {
		let turn = nspire_test::CpuInstant::now();
		if !ctx.iteration(false) {
			std::thread::sleep(Duration::from_millis(2));
		}
		slowest = slowest.max(turn.elapsed());
	}
	(cpu.elapsed(), slowest)
}

fn error_line(c: &Ctx, end: &str) -> Result<(), String> {
	c.wait(end, || errors(c).iter().any(|s| s.ends_with(end)))
		.map_err(|e| format!("{e}: {:?}", errors(c)))
}

/// A Lua page runs its script in nspire-lua-host: `on.paint` draws, the timer and errors reach the page, and closing
/// the document stops the host.
fn lua_page(c: &Ctx) -> Result<(), String> {
	open(
		c,
		"zzlua.tns",
		&["local n = 0\n\
		function on.paint(gc)\n  gc:setColorRGB(0, 90, 160)\n  gc:fillRect(10, 10, 120, 40)\n  \
		gc:setColorRGB(255, 255, 255)\n  gc:setFont('sansserif', 'b', 16)\n  gc:drawString('ticks ' .. n, 18, 30, 'middle')\n  \
		gc:setColorRGB(0, 0, 0)\n  gc:drawArc(150, 10, 40, 40, 0, 270)\n  gc:fillPolygon({200,50, 240,10, 240,50})\nend\n\
		function on.timer()\n  n = n + 1\n  platform.window:invalidate()\n  if n == 200 then timer.stop(); error('all ticks') end\nend\n\
		timer.start(0.02)\n"],
	)?;
	c.wait("a running host", || hosts() == 1)?;
	c.wait("the page", || {
		count(c, "lua-page.png", [0, 90, 160]).is_ok_and(|n| n > 5000)
	})?;
	// TI's error page takes the page's place and the script stops.
	error_line(c, "Line 15:\nall ticks")?;
	check(errors(c)[0].contains("Page 1.1 has encountered an error."), || {
		format!("{:?}", errors(c))
	})?;
	c.wait("host stopped by the error", || hosts() == 0)?;
	c.h.shot("lua-error.png")?;
	close(c)?;

	// An error in on.paint: the error page takes the page's place too.
	open(
		c,
		"zzluapaint.tns",
		&["function on.paint(gc)\n  gc:drawString('x', 1, 1)\n  local t = nil\n  t.x = 1\nend\n"],
	)?;
	error_line(c, "Line 4:\nattempt to index local 't' (a nil value)")?;
	c.h.shot("lua-paint-error.png")?;
	close(c)
}

/// Scripts that never answer, or answer late, leave the window free, and a page beside them runs on.
fn lua_slow_scripts(c: &Ctx) -> Result<(), String> {
	let clock = "local n = 0\nfunction on.timer() n = n + 1; platform.window:invalidate() end\n\
		function on.paint(gc)\n  gc:setColorRGB(0, 90, 160)\n  gc:fillRect(0, 0, n % 100, 50)\nend\ntimer.start(0.02)\n";
	// One string.find call that runs for minutes: the script's own time limit cannot end it, the app does.
	let stuck = "function on.timer() string.find(string.rep('a', 30000), '.-.-.-.-.-b') end\ntimer.start(0.01)\n";
	open(c, "zzluastuck.tns", &[clock, stuck])?;
	c.wait("both hosts", || hosts() == 2)?;
	let (mut turns, ctx) = (0, gtk::glib::MainContext::default());
	while errors(c).is_empty() {
		ctx.iteration(false);
		std::thread::sleep(Duration::from_millis(5));
		turns += 1;
		check(turns < 20_000, || "the stuck script was not stopped".into())?;
	}
	check(turns > 20, || format!("{turns} turns of the main loop"))?;
	error_line(c, "The script ran too long and was stopped.")?;
	c.wait("the page beside it runs on", || {
		hosts() == 1 && count(c, "lua-stuck.png", [0, 90, 160]).is_ok_and(|n| n > 500)
	})?;
	close(c)?;

	// The first overrun of a handler stops the script for good.
	open(
		c,
		"zzlualoop.tns",
		&["timer.start(0.01)\nfunction on.timer() while true do end end\n"],
	)?;
	error_line(c, "the script ran too long")?;
	close(c)?;

	// A paint of 300 ms that a 10 ms timer and the paint itself ask for again, with as many calls as one paint may
	// have: it stays inside the limits, and the GTK thread has next to nothing to do.
	open(
		c,
		"zzluaslowpaint.tns",
		&[
			"timer.start(0.01)\nfunction on.timer() platform.window:invalidate() end\n\
		function on.paint(gc)\n  local t = timer.getMilliSecCounter()\n  \
		for i = 1, 4000 do gc:fillRect(0, 0, 2000, 2000) end\n  \
		while timer.getMilliSecCounter() - t < 300 do end\n  platform.window:invalidate()\nend\n",
		],
	)?;
	c.wait("a running host", || hosts() == 1)?;
	let cpu = nspire_test::CpuInstant::now();
	c.h.pump(3000);
	let used = cpu.elapsed();
	check(used < Duration::from_millis(1000), || {
		format!("the GTK thread worked {used:?} of 3 s")
	})?;
	check(hosts() == 1 && errors(c).is_empty(), || {
		format!("the slow painter was stopped: {:?}", errors(c))
	})?;
	drop(tab(c)?);
	close(c)
}

/// A variable of the first problem, as the document holds it.
fn value(c: &Ctx, name: &str) -> Option<String> {
	let t = tab(c).ok()?;
	let doc = t.doc.borrow();
	Some(doc.problem(0).ok()?.variable(name)?.value)
}

pub(super) fn wait_value(c: &Ctx, name: &str, want: &str) -> Result<(), String> {
	c.wait(name, || value(c, name).as_deref() == Some(want))
		.map_err(|e| format!("{e}: {:?}, not {want}; {:?}", value(c, name), errors(c)))
}

fn set(c: &Ctx, name: &str, text: &str) -> Result<(), String> {
	let kind = if text.starts_with('{') {
		VarKind::List
	} else {
		VarKind::Number
	};
	let variable = Variable::new(name, kind, text);
	check(tab(c)?.apply(Edit::SetVariable { problem: 0, variable }), || {
		format!("{name} not set")
	})
}

/// Closes the document without saving it.
pub(super) fn discard(c: &Ctx) -> Result<(), String> {
	let n = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || c.w.document_titles().len() + 1 == n)?;
	c.wait("hosts stopped", || hosts() == 0)
}

/// Where the script's pixel (x, y) is in the window.
fn place(c: &Ctx, x: f32, y: f32) -> Result<[String; 2], String> {
	let page = find_type(c.w.win.upcast_ref(), "NspireLuaScreen").ok_or("no Lua page")?;
	let at = gtk::graphene::Point::new((x + 0.5) * 1.5, (y + 0.5) * 1.5);
	let at = page.compute_point(&c.w.win, &at).ok_or("page position")?;
	Ok([at.x(), at.y()].map(|v| (v.round() as i32).to_string()))
}

/// A game: a timer moves the ball and the arrow keys move the paddle.
fn lua_game(c: &Ctx) -> Result<(), String> {
	let source = "platform.apilevel = '2.4'
local x, y, dx, dy, paddle, hits, last = 100, 20, 3, 4, 140, 0
local w, h = 318, 212
function on.construction() timer.start(0.02) cursor.hide() end
function on.resize(a, b) w, h = a, b end
function on.timer()
  local now = timer.getMilliSecCounter()
  if last and now < last then error('time ran backwards') end
  last = now
  x, y = x + dx, y + dy
  if x < 5 or x > w - 5 then dx = -dx end
  if y < 5 then dy = -dy end
  if y > h - 15 then dy, hits = -math.abs(dy), hits + 1 var.store('hits', hits) end
  platform.window:invalidate()
end
function on.arrowKey(k)
  paddle = paddle + (k == 'left' and -40 or k == 'right' and 40 or 0)
  var.store('paddle', paddle)
end
function on.paint(gc)
  gc:setColorRGB(0, 90, 160) gc:fillRect(paddle, h - 10, 50, 6)
  gc:setColorRGB(200, 0, 0) gc:fillArc(x - 5, y - 5, 10, 10, 0, 360)
end
";
	open(c, "zzluagame.tns", &[source])?;
	c.wait("the paddle", || {
		count(c, "lua-game.png", [0, 90, 160]).is_ok_and(|n| n > 300)
	})?;
	c.wait("the third hit", || {
		value(c, "hits").is_some_and(|v| v.parse::<u32>().is_ok_and(|n| n >= 3))
	})?;
	c.h.focus(&c.w.win)?;
	tab(c)?.focus_page();
	c.h.xdotool(&["key", "Left"])?;
	wait_value(c, "paddle", "100")?;
	c.h.xdotool(&["key", "Right"])?;
	wait_value(c, "paddle", "140")?;
	check(errors(c).is_empty(), || format!("{:?}", errors(c)))?;
	discard(c)
}

/// A plot: the arrow keys move a point along a curve, the pointer reads coordinates, and the other keys arrive as TI
/// names them.
fn lua_plot(c: &Ctx) -> Result<(), String> {
	let source = "platform.apilevel = '2.4'
local color = require 'color'
local at, w, h = 0, 1, 1
local function log(name)
  return function(...) var.store('last', name .. table.concat({...}, ' ')) end
end
local function y(x) return h / 2 - 40 * math.sin(x / 20) end
function on.resize(a, b) w, h = a, b end
function on.paint(gc)
  gc:setColorRGB(color.lightgray) gc:setPen('thin', 'dotted')
  for x = 0, w, 20 do gc:drawLine(x, 0, x, h) end
  gc:setPen('medium', 'smooth') gc:setColorRGB(0, 90, 160)
  local p = {}
  for x = 0, w, 2 do p[#p + 1] = x p[#p + 1] = y(x) end
  gc:drawPolyLine(p)
  gc:setColorRGB(200, 0, 0) gc:fillArc(at - 4, y(at) - 4, 8, 8, 0, 360)
  gc:setFont('serif', 'i', 11) gc:drawString('x = ' .. at, 4, h - 4, 'bottom')
end
function on.arrowRight() at = at + 10 var.store('at', at) platform.window:invalidate() end
function on.arrowKey(k) var.store('arrow', k) end
on.charIn, on.returnKey, on.escapeKey, on.tabKey = log 'char ', log 'return', log 'escape', log 'tab'
on.mouseDown, on.rightMouseDown, on.clearKey = log 'down ', log 'right ', log 'clear'
function on.mouseMove(x, y) var.store('where', {x, y}) end
";
	open(c, "zzluaplot.tns", &[source])?;
	c.wait("the curve", || {
		count(c, "lua-plot.png", [0, 90, 160]).is_ok_and(|n| n > 300)
	})?;
	c.h.focus(&c.w.win)?;
	tab(c)?.focus_page();
	for _ in 0..3 {
		c.h.xdotool(&["key", "Right"])?;
	}
	wait_value(c, "at", "30")?;
	for (key, name, want) in [
		("Left", "arrow", "\"left\""),
		("a", "last", "\"char a\""),
		("Return", "last", "\"return\""),
		("Escape", "last", "\"escape\""),
		("Tab", "last", "\"tab\""),
		("ctrl+Delete", "last", "\"clear\""),
	] {
		c.h.xdotool(&["key", key])?;
		wait_value(c, name, want)?;
	}
	let [x, y] = place(c, 40.0, 25.0)?;
	c.h.xdotool(&["mousemove", &x, &y])?;
	wait_value(c, "where", "{40,25}")?;
	c.h.xdotool(&["click", "1"])?;
	wait_value(c, "last", "\"down 40 25\"")?;
	c.h.xdotool(&["click", "3"])?;
	wait_value(c, "last", "\"right 40 25\"")?;
	c.h.shot("lua-plot.png")?;
	// All that a script stores is one undo step.
	check(tab(c)?.can_undo_redo() == (true, false), || "no undo".into())?;
	tab(c)?.undo();
	check(value(c, "at").is_none() && !tab(c)?.can_undo_redo().0, || {
		format!("more than one step: {:?}", value(c, "at"))
	})?;
	close(c)
}

/// `var` and `math` reach the document: a list that one page stores shows in the other, `on.varChange` sees what the
/// user changes and can refuse it, and the CAS answers.
fn lua_variables(c: &Ctx) -> Result<(), String> {
	if !super::common::giac("lua_variables") {
		return Ok(());
	}
	let writer = "function on.construction()
  var.store('squares', {1, 4, 9}) var.store('half', 0.5) var.store('m', {{1, 2}, {3, 4}})
  var.store('far', {1/0, -1/0}) var.monitor('n') var.store('ready', 1)
end
function on.varChange(names)
  local n = var.recall('n')
  if type(n) ~= 'number' or n > 100 then return -1 end
  var.store('twice', math.eval('2*n')) var.store('shown', math.evalStr('1/3+1/3'))
  local v, e = math.eval('1+') var.store('syntax', e)
  local far = var.recall('far') var.store('ends', far[1] == 1/0 and far[2] == -1/0 and 1 or 0)
  var.store('third', var.recall('part1'))
  var.store('refused', tostring(var.store('squares', 1)))
end
";
	let reader = "var.monitor('squares')
function on.varChange(names) var.store('seen', var.recall(names[1])[3]) end
";
	open(c, "zzluavar.tns", &[writer, reader])?;
	wait_value(c, "squares", "{1,4,9}")?;
	wait_value(c, "half", "0.5")?;
	wait_value(c, "m", "[[1,2][3,4]]")?;
	wait_value(c, "ready", "1")?;
	set(c, "part1", "1/3")?;
	set(c, "squares", "{1,4,16}")?;
	wait_value(c, "seen", "16")?;
	let lock = |name: &str| {
		tab(c).map(|t| {
			t.apply(Edit::LockVariable {
				problem: 0,
				name: name.into(),
				locked: true,
			})
		})
	};
	lock("squares")?;
	set(c, "n", "21")?;
	wait_value(c, "twice", "42")?;
	wait_value(c, "ends", "1")?;
	wait_value(c, "shown", "\"2/3\"")?;
	wait_value(c, "syntax", "910")?;
	c.wait("third", || {
		value(c, "third").is_some_and(|v| v.starts_with("0.33333333333"))
	})?;
	// A locked variable stays, and only the script hears of it.
	wait_value(c, "refused", "\"cannot store\"")?;
	check(
		value(c, "squares").as_deref() == Some("{1,4,16}") && errors(c).is_empty(),
		|| format!("{:?} {:?}", value(c, "squares"), errors(c)),
	)?;
	// Refused by the script: the value from before comes back.
	set(c, "n", "500")?;
	wait_value(c, "n", "21")?;
	discard(c)?;

	// An evaluation without end is broken off, and the problem's engine serves the next one.
	let endless = "function on.construction()
  math.eval('Define spin()=Prgm:Loop:EndLoop:EndPrgm')
  local v, e = math.eval('spin()')
  var.store('ended', e) var.store('after', math.eval('2*3'))
end
";
	open(c, "zzluaspin.tns", &[endless])?;
	wait_value(c, "ended", "\"cannot evaluate expression\"")?;
	wait_value(c, "after", "6")?;
	discard(c)
}

/// `toolpalette` shows in Document Tools, a page left and shown again goes on where it was, and what `on.save` gives
/// comes back with the file.
fn lua_tools(c: &Ctx) -> Result<(), String> {
	let source = "local n = 0
local function add(box, item) n = n + (item == 'Add 10' and 10 or 1) var.store('n', n) end
toolpalette.register({
  {'Count', {'Add 1', add}, {'Add 10', add}, '-', {'Never', add}},
  {'View', {'Reset', function() n = 0 var.store('n', n) end}},
})
toolpalette.enable('Count', 'Never', false)
function on.save() return {n = n} end
function on.restore(s) n = s.n var.store('restored', n) end
function on.deactivate() var.store('away', n) end
";
	open(c, "zzluatools.tns", &[source])?;
	c.wait("a running host", || hosts() == 1)?;
	c.w.show_toolbox("tools");
	let shown = || texts(c.w.win.upcast_ref());
	c.wait("the tool boxes", || {
		let t = shown();
		["Count", "View"].iter().all(|n| t.iter().any(|s| s == n))
	})
	.map_err(|e| format!("{e}: {:?}", shown()))?;
	c.h.shot("lua-tools.png")?;
	let view = |c: &Ctx| tab(c)?.lua_view().ok_or_else(|| "no Lua view".to_owned());
	view(c)?.choose("1");
	view(c)?.choose("2");
	wait_value(c, "n", "11")?;
	// Another page and back: the same script goes on.
	let first = tab(c)?.page();
	tab(c)?.insert_page();
	wait_value(c, "away", "11")?;
	tab(c)?.go_to(first);
	view(c)?.choose("1");
	wait_value(c, "n", "12")?;
	check(hosts() == 1, || format!("{} hosts", hosts()))?;
	c.w.activate("save");
	c.wait("saved", || tab(c).is_ok_and(|t| !t.dirty()))?;
	close(c)?;
	let n = c.w.document_titles().len();
	c.w.open_computer_document(c.docs.join("zzluatools.tns"));
	c.wait("opened again", || c.w.document_titles().len() == n + 1)?;
	wait_value(c, "restored", "12")?;
	discard(c)
}

/// Whether a label with the text `t` shows below `w`.
fn shows(w: &gtk::Widget, t: &str) -> bool {
	w.is_mapped()
		&& (w.downcast_ref::<gtk::Label>().is_some_and(|l| l.label() == t)
			|| std::iter::successors(w.first_child(), WidgetExt::next_sibling).any(|c| shows(&c, t)))
}

/// The Script Editor on the document's active Lua page.
fn editor(c: &Ctx) -> Result<ScriptEditor, String> {
	c.wait("the script's page", || tab(c).is_ok_and(|t| t.lua_view().is_some()))?;
	scripteditor::edit_script(&tab(c)?).ok_or_else(|| "no Script Editor".into())
}

fn script_action(e: &ScriptEditor, name: &str) -> Result<(), String> {
	WidgetExt::activate_action(&e.win, &format!("script.{name}"), None).map_err(|e| format!("{name}: {e}"))
}

fn text(v: &gtk::TextView) -> String {
	let b = v.buffer();
	b.text(&b.start_iter(), &b.end_iter(), false).into()
}

/// Debug in the Script Editor: a breakpoint stops the script, Step Into and Step Over go on from there, the panels
/// show its callers, globals and prints, and the window stays free all the time.
fn lua_debugger(c: &Ctx) -> Result<(), String> {
	let source = "local function add(a)
  total = total + a
  return total
end
total, name = 0, 'x'
function on.charIn(c)
  add(1)
  print('done', total)
  var.store('total', total)
end
print('started')
";
	open(c, "zzluadebug.tns", &[source])?;
	let e = editor(c)?;
	let status = |want: &str| {
		c.wait(want, || e.status.text() == want)
			.map_err(|m| format!("{m}: {:?}", e.status.text()))
	};
	let key = |k: &str| {
		c.h.focus(&c.w.win)?;
		tab(c)?.lua_view().ok_or("no Lua view")?.focus();
		c.h.xdotool(&["key", k]).map(drop)
	};
	status("Running")?;
	// Breakpoints wait until they are enabled.
	e.toggle_breakpoint(7);
	key("a")?;
	wait_value(c, "total", "1")?;
	c.wait("the print", || text(&e.panels[0]).ends_with("done\t1\n"))?;
	script_action(&e, "enable-breakpoints")?;
	status("Debugging")?;
	key("a")?;
	status("Stepping")?;
	check(text(&e.panels[2]) == "on.charIn, line 7", || text(&e.panels[2]))?;
	check(text(&e.panels[3]).starts_with("Choose Set Script"), || {
		text(&e.panels[3])
	})?;
	let globals = text(&e.panels[1]);
	check(globals.contains("name\t\"x\"") && globals.contains("total\t1"), || {
		globals.clone()
	})?;
	c.h.focus(&e.win)?;
	c.h.xdotool(&["key", "ctrl+i"])?;
	c.wait("inside the function", || {
		text(&e.panels[2]) == "add, line 2\non.charIn, line 7"
	})
	.map_err(|m| format!("{m}: {}", text(&e.panels[2])))?;
	c.h.shot("lua-debugger.png")?;
	c.h.xdotool(&["key", "ctrl+o"])?;
	c.wait("the next line", || {
		text(&e.panels[2]).starts_with("add, line 3") && text(&e.panels[1]).contains("total\t2")
	})?;
	check(value(c, "total").as_deref() == Some("1"), || "the script ran on".into())?;
	c.h.xdotool(&["key", "alt+r"])?;
	wait_value(c, "total", "2")?;
	status("Debugging")?;
	// A suspended script gets no keys.
	script_action(&e, "suspend")?;
	status("Paused")?;
	key("a")?;
	c.h.pump(300);
	check(value(c, "total").as_deref() == Some("2"), || "it did not rest".into())?;
	script_action(&e, "resume")?;
	status("Debugging")?;
	// The breakpoint is gone with a second click; closing the editor lets a standing script run on.
	e.toggle_breakpoint(7);
	key("a")?;
	wait_value(c, "total", "3")?;
	// A script that starts with breakpoints enabled shows its local variables.
	script_action(&e, "set-script")?;
	c.wait("the new start", || text(&e.panels[0]).ends_with("started\n"))?;
	e.toggle_breakpoint(2);
	key("b")?;
	status("Stepping")?;
	check(text(&e.panels[3]) == "a\t1", || text(&e.panels[3]))?;
	e.book.set_current_page(Some(3));
	c.h.shot("lua-locals.png")?;
	c.h.focus(&e.win)?;
	c.h.xdotool(&["key", "ctrl+o"])?;
	c.wait("the next line", || text(&e.panels[2]).starts_with("add, line 3"))?;
	c.h.xdotool(&["key", "ctrl+o"])?;
	c.wait("the caller", || {
		text(&e.panels[2]) == "on.charIn, line 8" && text(&e.panels[3]) == "c\t\"b\"\nadd\tfunction"
	})
	.map_err(|m| format!("{m}: {} {}", text(&e.panels[2]), text(&e.panels[3])))?;
	e.toggle_breakpoint(2);
	script_action(&e, "resume")?;
	wait_value(c, "total", "1")?;
	e.toggle_breakpoint(9);
	key("a")?;
	status("Stepping")?;
	script_action(&e, "close")?;
	wait_value(c, "total", "2")?;
	drop(e);
	discard(c)
}

/// The Script Editor's other items: Find, Replace, Goto Line, Set Minimum API, Print, the View menu, an error's
/// place in the Console, and Save Document with a text that was not set.
fn lua_editor(c: &Ctx) -> Result<(), String> {
	open(
		c,
		"zzluaeditor.tns",
		&["-- first\nlocal first = 'first' .. 1\nprint(first)\n"],
	)?;
	let e = editor(c)?;
	let b = e.view.buffer();
	// The Console shows what comes while the editor is open; Set Script starts the same text anew.
	script_action(&e, "set-script")?;
	c.wait("the print", || text(&e.panels[0]).ends_with("first1\n"))?;
	let tags = |line: i32, column: i32| -> Vec<String> {
		let at = b
			.iter_at_line_offset(line, column)
			.map(|i| i.tags())
			.unwrap_or_default();
		at.iter().filter_map(|t| t.name()).map(String::from).collect()
	};
	check(tags(0, 3) == ["py-comment"] && tags(1, 0) == ["py-keyword"], || {
		format!("{:?} {:?}", tags(0, 3), tags(1, 0))
	})?;
	let selected = || b.selection_bounds().map(|(s, _)| (s.line(), s.line_offset()));
	c.h.focus(&e.win)?;
	c.h.xdotool(&["key", "ctrl+f"])?;
	fill_form(c, "Find", &["first"], &[])?;
	c.wait("the first match", || selected() == Some((0, 3)))?;
	script_action(&e, "replace")?;
	fill_form(c, "Replace", &["first", "again"], &["Replace All"])?;
	c.wait("all replaced", || {
		text(&e.view) == "-- again\nlocal again = 'again' .. 1\nprint(again)\n"
	})?;
	check(e.win.title().is_some_and(|t| t.ends_with('*')), || {
		"no * in the title".into()
	})?;
	c.h.focus(&e.win)?;
	c.h.xdotool(&["key", "ctrl+g"])?;
	let (d, _) = c.h.dialog("Go to Line", 10)?;
	c.h.focus(&d)?;
	c.h.xdotool(&["type", "2"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("line 2", || b.iter_at_mark(&b.get_insert()).line() == 1)?;
	let place = |t: &str| shows(e.win.upcast_ref(), t);
	check(place("2 : 1"), || "the status bar is not on line 2".into())?;
	b.insert_at_cursor("--\n");
	check(place("3 : 1"), || "the status bar does not follow a paste".into())?;
	b.undo();
	check(place("2 : 1"), || "the status bar does not follow Undo".into())?;

	let first = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	let api = || match tab(c).ok()?.doc.borrow().pane(first).ok()?.app() {
		Ok(App::Lua(s)) => s.minimum_api,
		_ => None,
	};
	script_action(&e, "set-api")?;
	fill_form(c, "Set Minimum API Level", &["2"], &[])?;
	let refused = c.h.answer("Error", "OK")?;
	check(refused.contains("MAJOR.MINOR"), || refused.clone())?;
	fill_form(c, "Set Minimum API Level", &["2.3"], &[])?;
	c.wait("the API level", || api() == Some((2, 3)))?;
	let pdf = c.docs.join("zzluaeditor.pdf");
	let printed = e.print(Some(pdf.clone()));
	// The font of the text makes most of the file.
	let bytes = std::fs::metadata(&pdf).map_err(|e| e.to_string())?.len();
	check(printed == 1 && bytes > 3000, || {
		format!("{printed} pages, {bytes} bytes")
	})?;

	// View: a panel, the toolbar's words, and the title over the page.
	c.h.shot("lua-editor.png")?;
	let shown = |t: &str| shows(e.win.upcast_ref(), t);
	c.wait("the panels", || shown("Callstack") && shown("Step\nInto"))?;
	script_action(&e, "callstack")?;
	script_action(&e, "labels")?;
	c.wait("fewer panels", || !shown("Callstack") && !shown("Step\nInto"))?;
	script_action(&e, "defaults")?;
	c.wait("the panels again", || shown("Callstack") && shown("Step\nInto"))?;
	script_action(&e, "set-title")?;
	fill_form(c, "Script Title", &["Clock face"], &[])?;
	let titled = || tab(c).is_ok_and(|t| shows(t.root.upcast_ref(), "Clock face"));
	c.h.pump(200);
	check(!titled(), || "a title that nobody asked for".into())?;
	script_action(&e, "title-shown")?;
	c.wait("the title over the page", titled)?;
	script_action(&e, "title-shown")?;
	c.wait("no title", || !titled())?;
	drop(e);

	// Save Document takes the text along; the script starts anew and its error shows here too.
	let e = editor(c)?;
	b.insert(&mut b.end_iter(), "error('at the end')\n");
	c.w.activate("save");
	c.wait("saved", || tab(c).is_ok_and(|t| !t.dirty()))?;
	check(!e.dirty(), || "the editor's text was not set".into())?;
	c.wait("the error", || e.status.text() == "Error")?;
	c.wait("the error in the Console", || {
		text(&e.panels[0]).ends_with("again1\nscript:4: at the end\n")
	})
	.map_err(|m| format!("{m}: {:?}", text(&e.panels[0])))?;
	b.set_text("for i=1,90 do print('line ' .. i) end\n");
	c.w.activate("save");
	let console = e.panels[0].vadjustment().ok_or("no Console")?;
	c.wait("the last line in sight", || {
		let end = console.value() + console.page_size() >= console.upper() - 1.0;
		end && text(&e.panels[0]).ends_with("line 90\n")
	})
	.map_err(|m| format!("{m}: {} of {}", console.value(), console.upper()))?;
	c.wait("saved again", || tab(c).is_ok_and(|t| !t.dirty()))?;
	script_action(&e, "close")?;
	drop((e, b));
	close(c)
}

/// Set Permissions: both passwords must be the same, a protected script asks for it, View opens it read-only, and
/// Unprotected takes the password away.
fn lua_password(c: &Ctx) -> Result<(), String> {
	open(c, "zzluapassword.tns", &["print('mine')\n"])?;
	let script = || match tab(c)
		.ok()?
		.doc
		.borrow()
		.pane(PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		})
		.ok()?
		.app()
	{
		Ok(App::Lua(s)) => Some((s.access, s.password)),
		_ => None,
	};
	let form = |title: &str, words: &[&str], choice: &[&str], button: &str| {
		let (d, text) = c.h.dialog(title, 10)?;
		for l in choice {
			find_check(d.upcast_ref(), l)
				.ok_or_else(|| format!("no {l:?} in {text}"))?
				.set_active(true);
		}
		let entries = all::<gtk::PasswordEntry>(d.upcast_ref());
		for (e, word) in entries.iter().zip(words) {
			e.set_text(word);
		}
		// After a refused password the keyboard is in its field.
		if title == "Set Permissions" && words.is_empty() && choice.is_empty() {
			c.wait("the password field", || {
				GtkWindowExt::focus(&d).is_some_and(|f| f.is_ancestor(&entries[0]))
			})?;
		}
		if title == "Set Permissions" && words.len() == 2 {
			c.h.shot("lua-permissions.png")?;
		}
		drop(d);
		c.h.answer(title, button)
	};
	const VIEW: &str = "View only (script can be viewed, but not edited)";
	const SET: &str = "Set Permissions";
	const ASK: &str = "Password Protected";

	let e = editor(c)?;
	let title = e.win.title();
	script_action(&e, "set-access")?;
	form(SET, &["one", "two"], &[VIEW], "OK")?;
	let refused = c.h.answer("Error", "OK")?;
	check(refused.contains("do not match"), || refused.clone())?;
	form(SET, &[], &[], "OK")?;
	let refused = c.h.answer("Error", "OK")?;
	check(refused.contains("requires a password"), || refused.clone())?;
	form(SET, &["zzword", "zzword"], &[], "OK")?;
	c.wait("a protected script", || {
		script().is_some_and(|(a, p)| a == ScriptAccess::View && p.is_some_and(|p| !p.contains("zzword")))
	})?;
	check(e.view.is_editable(), || "its author cannot edit it".into())?;
	script_action(&e, "close")?;
	drop(e);

	// The way in: a wrong password, View, then the right password.
	let shown = || {
		gtk::Window::list_toplevels()
			.iter()
			.any(|w| w.is_visible() && w.downcast_ref::<gtk::Window>().is_some_and(|w| w.title() == title))
	};
	let ask = || {
		check(scripteditor::edit_script(&tab(c)?).is_none(), || {
			"no password asked".into()
		})
	};
	c.wait("the editor closed", || !shown())?;
	ask()?;
	form(ASK, &["zzwrong"], &[], "OK")?;
	let refused = c.h.answer("Error", "OK")?;
	check(refused.contains("incorrect"), || refused.clone())?;
	form(ASK, &[], &[], "View")?;
	c.wait("the editor", shown)?;
	let e = editor(c)?;
	check(!e.view.is_editable(), || "View lets edit".into())?;
	script_action(&e, "close")?;
	drop(e);
	c.wait("the editor closed", || !shown())?;
	ask()?;
	form(ASK, &["zzword"], &[], "OK")?;
	c.wait("the editor", shown)?;
	let e = editor(c)?;
	check(e.view.is_editable(), || "the password does not open it".into())?;
	script_action(&e, "set-access")?;
	form(SET, &[], &["Unprotected"], "OK")?;
	c.wait("no protection", || script() == Some((ScriptAccess::All, None)))?;
	script_action(&e, "close")?;
	drop(e);
	discard(c)
}

/// A form of `D2Editor`s: Tab goes from field to field, a filter refuses letters, the listener sees each change, and
/// what shows in a math box is TI's expression in the script.
fn lua_form(c: &Ctx) -> Result<(), String> {
	let source = "local name, count, sum = D2Editor.newRichText(), D2Editor.newRichText(), D2Editor.newRichText()
name:move(20, 30):resize(150, 22):setBorder(1):setBorderColor(0x808080):setFocus()
count:move(20, 70):resize(150, 22):setBorder(1):setTextColor(0x0000C0):setText('7')
sum:move(20, 110):resize(150, 22):setBorder(1):setReadOnly(true)
local function show()
  sum:setExpression((name:getText() or '') .. ' \\\\0el {' .. (count:getText() or '') .. '}')
  var.store('shown', sum:getExpression())
end
name:setTextChangeListener(show) count:setTextChangeListener(show)
name:registerFilter { tabKey = function() count:setFocus() return true end }
count:registerFilter {
  charIn = function(ch) return not ch:find('%d') end,
  enterKey = function() name:setFocus() var.store('where', {count:hasFocus() and 1 or 0, name:hasFocus() and 1 or 0}) end,
}
function on.tabKey() var.store('page', 'tab') end
function on.escapeKey() var.store('page', 'escape') end
function on.paint(gc)
  gc:setFont('sansserif', 'b', 12) gc:drawString('Name', 20, 26, 'bottom') gc:drawString('Count', 20, 66, 'bottom')
end
";
	open(c, "zzluaform.tns", &[source])?;
	c.wait("a running host", || hosts() == 1)?;
	c.h.focus(&c.w.win)?;
	tab(c)?.focus_page();
	let typed = |s: &str| c.h.xdotool(&["type", "--delay", "20", s]).map(drop);
	let key = |s: &str| c.h.xdotool(&["key", s]).map(drop);
	c.h.pump(500);
	typed("Ada")?;
	wait_value(c, "shown", "\"Ada \\0el {7}\"")?;
	key("Tab")?;
	c.h.pump(300);
	typed("x4y2")?;
	wait_value(c, "shown", "\"Ada \\0el {742}\"")?;
	c.h.shot("lua-form.png")?;
	key("BackSpace")?;
	wait_value(c, "shown", "\"Ada \\0el {74}\"")?;
	key("Return")?;
	wait_value(c, "where", "{0,1}")?;
	c.h.pump(300);
	// An editor has no use for Escape: the page gets it.
	key("Escape")?;
	wait_value(c, "page", "\"escape\"")?;
	typed("!")?;
	wait_value(c, "shown", "\"Ada! \\0el {74}\"")?;
	// A click beside the fields takes the keyboard from them, a click on one gives it back.
	let [x, y] = place(c, 250.0, 60.0)?;
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	key("Tab")?;
	wait_value(c, "page", "\"tab\"")?;
	let [x, y] = place(c, 160.0, 80.0)?;
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	c.h.pump(300);
	typed("0")?;
	wait_value(c, "shown", "\"Ada! \\0el {740}\"")?;
	discard(c)
}

/// A math box in a `D2Editor` shows in 2D and takes keys: the script reads TI's expression, arrows go in and out, Tab
/// goes from field to field, and Undo takes back what was typed.
fn lua_math_box(c: &Ctx) -> Result<(), String> {
	let source = "local e, flat = D2Editor.newRichText(), D2Editor.newRichText()
e:move(20, 20):resize(270, 70):setBorder(1):setFocus()
flat:move(20, 110):resize(270, 60):setBorder(1):setDisable2DinRT(true):setReadOnly(true)
flat:setExpression('flat \\\\0el {x^2}')
local last
local function show()
  local text, at = e:getExpressionSelection()
  text, at = text or '', at or 1
  if last ~= text .. at then last = text .. at var.store('shown', (text:gsub('\\n', '|'))) end
end
e:setSizeChangeListener(function(_, w, h) var.store('tall', h) end)
e:registerFilter {
  escapeKey = function() e:createMathBox() return true end,
  charIn = function(ch)
    if ch == 'S' then e:setExpression('p \\\\0el {((x+1)/(2))} q', 11) end
    if ch == 'R' or ch == 'W' then e:setReadOnly(ch == 'R') end
    return ch:find('%u') ~= nil
  end,
}
function on.timer() show() end
function on.tabKey() var.store('page', 'tab') end
timer.start(0.05)
";
	open(c, "zzluamath.tns", &[source])?;
	c.wait("a running host", || hosts() == 1)?;
	c.h.focus(&c.w.win)?;
	tab(c)?.focus_page();
	let typed = |s: &str| c.h.xdotool(&["type", "--delay", "20", s]).map(drop);
	// The script answers some keys, so each has its time.
	let keys = |keys: &[&str]| {
		keys.iter().try_for_each(|k| {
			c.h.xdotool(&["key", k])?;
			c.h.pump(120);
			Ok::<_, String>(())
		})
	};
	let shown = |want: &str| wait_value(c, "shown", &format!("\"{want}\""));
	c.h.pump(500);
	typed("a")?;
	shown("a")?;
	let line = value(c, "tall").and_then(|v| v.parse::<i32>().ok());
	keys(&["Escape"])?;
	shown("a\\0el {}")?;
	typed("1/2Z")?;
	shown("a\\0el {((1)/(2))}")?;
	c.wait("a taller text", || {
		value(c, "tall").and_then(|v| v.parse::<i32>().ok()) > line.map(|h| h + 5)
	})?;
	// Out of the denominator, out of the box, and back.
	keys(&["Right", "Right"])?;
	typed("b")?;
	shown("a\\0el {((1)/(2))}b")?;
	keys(&["Left", "Left"])?;
	typed("+x")?;
	shown("a\\0el {((1)/(2))+x}b")?;
	c.h.shot("lua-math-box.png")?;
	// Up to the numerator, Tab to the next field, and from the last one to the script.
	keys(&["Home", "Right"])?;
	typed("3")?;
	shown("a\\0el {((31)/(2))+x}b")?;
	c.h.shot("lua-math-box-2.png")?;
	keys(&["Tab"])?;
	typed("4")?;
	shown("a\\0el {((31)/(42))+x}b")?;
	check(value(c, "page").is_none(), || "a Tab went to the script".into())?;
	keys(&["Tab", "Tab"])?;
	wait_value(c, "page", "\"tab\"")?;
	// Each stretch of letters is a step.
	keys(&["ctrl+z"])?;
	shown("a\\0el {((31)/(2))+x}b")?;
	keys(&["ctrl+y"])?;
	shown("a\\0el {((31)/(42))+x}b")?;
	// Enter goes on behind the box, in a new line.
	keys(&["End", "Return"])?;
	typed("c")?;
	shown("a\\0el {((31)/(42))+x}|cb")?;
	// All goes and comes back.
	keys(&["ctrl+a", "ctrl+x"])?;
	shown("")?;
	keys(&["ctrl+z"])?;
	shown("a\\0el {((31)/(42))+x}|cb")?;
	// Backspace takes an empty box away.
	keys(&["ctrl+End", "Escape"])?;
	shown("a\\0el {((31)/(42))+x}|cb\\0el {}")?;
	keys(&["BackSpace"])?;
	shown("a\\0el {((31)/(42))+x}|cb")?;
	// A click goes into a box: here to its end.
	let [x, y] = place(c, 75.0, 38.0)?;
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	c.h.pump(300);
	keys(&["End"])?;
	typed("5")?;
	shown("a\\0el {((31)/(42))+x5}|cb")?;
	// The script's text with the cursor in a numerator.
	typed("S7")?;
	shown("p \\0el {((7x+1)/(2))} q")?;
	typed("R")?;
	c.h.pump(300);
	typed("8")?;
	keys(&["BackSpace"])?;
	shown("p \\0el {((7x+1)/(2))} q")?;
	typed("W")?;
	c.h.pump(300);
	typed("8")?;
	shown("p \\0el {((78x+1)/(2))} q")?;
	discard(c)
}

/// The sides of each text field that have a mark.
fn marks(c: &Ctx) -> Vec<String> {
	let mut fields = Vec::new();
	let mut all = vec![c.w.win.clone().upcast::<gtk::Widget>()];
	while let Some(w) = all.pop() {
		if w.has_css_class("lua-field") {
			let sides = w
				.css_classes()
				.iter()
				.filter_map(|s| Some(s.strip_prefix("more-")?.to_owned()))
				.collect::<Vec<_>>();
			fields.push(sides.join(" "));
		}
		let mut child = w.last_child();
		while let Some(w) = child {
			child = w.prev_sibling();
			all.push(w);
		}
	}
	fields
}

/// Red marks show on the sides of a `D2Editor` where its text goes on, and none on a field that shows it all.
fn lua_hidden_text(c: &Ctx) -> Result<(), String> {
	let source = "local e, line, field = D2Editor.newRichText(), D2Editor.newRichText(), D2Editor.newRichText()
e:move(20, 20):resize(120, 60):setBorder(1):setText('one two three four five six seven eight nine ten', 1):setFocus()
line:move(20, 100):resize(120, 25):setBorder(1):setWordWrapWidth(-1):setText('one two three four five six seven eight', 1)
field:move(160, 100):resize(120, 22):setBorder(1):setText('all of it')
";
	open(c, "zzluahidden.tns", &[source])?;
	c.wait("a running host", || hosts() == 1)?;
	c.h.focus(&c.w.win)?;
	tab(c)?.focus_page();
	let want = |sides: [&str; 3]| {
		c.wait("marks", || marks(c) == sides)
			.map_err(|e| format!("{e}: {:?}", marks(c)))
	};
	want(["bottom", "right", ""])?;
	let red = |name: &str| count(c, name, [255, 0, 0]);
	c.wait("two red marks", || red("lua-hidden.png").is_ok_and(|n| n > 60))?;
	c.h.xdotool(&["key", "ctrl+End"])?;
	want(["top", "right", ""])?;
	let [x, y] = place(c, 60.0, 112.0)?;
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	c.h.pump(300);
	c.h.xdotool(&["key", "End"])?;
	want(["top", "left", ""])?;
	c.h.xdotool(&["key", "--repeat", "25", "Left"])?;
	want(["top", "left right", ""])?;
	c.h.shot("lua-hidden-2.png")?;
	close(c)
}

/// A field that grows with its text gets the height of all its lines, and more of it when they are shorter.
fn lua_growing_field(c: &Ctx) -> Result<(), String> {
	let source = "local e = D2Editor.newRichText():move(20, 5):resize(120, 22):setBorder(1):setFocus()
e:setSizeChangeListener(function(e, w, h) e:resize(120, h) var.store('tall', h) end)
e:setTextChangeListener(function(e)
  local text = e:getText() or ''
  if text:find('4') then e:setText((text:gsub('4', 'one two three four '))) end
  if text:find('5') then e:setText('one two three four'):setWordWrapWidth(50) end
  var.store('said', e:getText())
end)
";
	open(c, "zzluagrow.tns", &[source])?;
	c.wait("a running host", || hosts() == 1)?;
	c.h.focus(&c.w.win)?;
	tab(c)?.focus_page();
	let tall = || value(c, "tall").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
	let grown = |lines: i32| {
		// 16 to 21 for a line, by the font.
		c.wait("the height", || (lines * 16..lines * 22 + 8).contains(&tall()))
			.map_err(|e| format!("{e}: {} for {lines} lines; {:?}", tall(), errors(c)))
	};
	c.h.pump(500);
	c.h.xdotool(&["type", "a"])?;
	wait_value(c, "said", "\"a\"")?;
	grown(1)?;
	// Each after the script's text for the one before.
	let four = "one two three four ";
	for n in 1..=3 {
		c.h.xdotool(&["type", "4"])?;
		wait_value(c, "said", &format!("\"a{}\"", four.repeat(n)))?;
	}
	grown(4)?;
	c.h.shot("lua-growing.png")?;
	c.h.xdotool(&["key", "ctrl+a", "BackSpace"])?;
	grown(1)?;
	c.h.xdotool(&["type", "5"])?;
	wait_value(c, "said", "\"one two three four\"")?;
	grown(4)?;
	c.wait("the whole text", || marks(c) == [""])?;
	c.h.shot("lua-growing-2.png")?;
	discard(c)
}

/// The Resources panel: an image file goes into the page under a name, the script draws it, and it leaves the document
/// with its last name.
fn lua_images(c: &Ctx) -> Result<(), String> {
	let blue = [0, 130, 255];
	let source = "local cat = _R.IMG.cat and image.new(_R.IMG.cat)
function on.paint(gc) if cat then gc:drawImage(cat, 256, 60) end end
";
	open(c, "zzluaimage.tns", &[source])?;
	let photo = c.docs.join("zz-cat 1.png");
	let picture = |file: &std::path::Path, [r, g, b]: [u8; 3]| {
		let pixels = gtk::glib::Bytes::from_owned([r, g, b, 255].repeat(60 * 40));
		gdk::MemoryTexture::new(60, 40, gdk::MemoryFormat::R8g8b8a8, &pixels, 240)
			.save_to_png(file)
			.map_err(|e| e.to_string())
	};
	picture(&photo, blue)?;
	let e = editor(c)?;
	let add = || {
		let (e, photo) = (e.clone(), photo.clone());
		let done = std::rc::Rc::new(std::cell::RefCell::new(None));
		let out = done.clone();
		gtk::glib::spawn_future_local(async move {
			*out.borrow_mut() = Some(e.add_image_file(&photo).await);
		});
		done
	};
	let held = || -> Vec<(String, String)> {
		let first = PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		};
		match tab(c).map(|t| t.doc.borrow().pane(first).and_then(|p| p.app())) {
			Ok(Ok(App::Lua(s))) => s.resources,
			_ => Vec::new(),
		}
	};
	let named = |name: &str| matches!(&held()[..], [(n, _)] if n == name);
	let done = add();
	fill_form(c, "Insert Image", &["my cat"], &[])?;
	let refused = c.h.answer("Error", "OK")?;
	check(refused.contains("letters, numbers, and underscores"), || {
		refused.clone()
	})?;
	fill_form(c, "Insert Image", &["cat"], &[])?;
	c.wait("the image in the page", || {
		named("cat") && *done.borrow() == Some(Ok(()))
	})?;
	c.wait("the drawn image", || {
		count(c, "lua-image.png", blue).is_ok_and(|n| n > 1000)
	})?;
	// The same picture again.
	let done = add();
	c.wait("a refusal", || {
		*done.borrow() == Some(Err("Image already exists as \"cat\"".into()))
	})?;
	script_action(&e, "image-rename")?;
	fill_form(c, "Rename Image", &["dog"], &[])?;
	c.wait("the new name", || named("dog"))?;
	e.book.set_current_page(Some(4));
	script_action(&e, "image-preview")?;
	c.wait("the preview", || c.h.window("60 by 40 image").is_some())?;
	c.h.shot("lua-images.png")?;
	c.h.window("60 by 40 image").ok_or("no preview")?.close();
	let file = held()[0].1.clone();
	script_action(&e, "image-remove")?;
	let kept = || tab(c).is_ok_and(|t| t.doc.borrow().file(&file).is_some());
	c.wait("no image", || held().is_empty() && !kept())?;
	tab(c)?.undo();
	check(named("dog") && kept(), || "Undo did not bring the image back".into())?;

	// A list: what the script has stays out, the rest comes in one step; a wrong row keeps all out.
	picture(&c.docs.join("zz-red.png"), [200, 0, 0])?;
	picture(&c.docs.join("zz-green.png"), [0, 200, 0])?;
	let list = c.docs.join("zz-list.csv");
	let insert = |rows: &str| -> Result<_, String> {
		std::fs::write(&list, rows).map_err(|e| e.to_string())?;
		let (e, list) = (e.clone(), list.clone());
		let done = std::rc::Rc::new(std::cell::RefCell::new(None));
		let out = done.clone();
		gtk::glib::spawn_future_local(async move {
			*out.borrow_mut() = Some(e.add_image_file(&list).await);
		});
		Ok(done)
	};
	let done = insert("red,zz-red.png\nred,zz-green.png\nowl,zz-none.png\n")?;
	c.wait("the wrong rows", || {
		(done.borrow().as_ref())
			.is_some_and(|r| matches!(r, Err(m) if m.contains("Line 2, \"red\"") && m.contains("Line 3, \"owl\"")))
	})?;
	check(named("dog"), || format!("{:?}", held()))?;
	insert("dog,zz-red.png\n\"red\",\"zz-red.png\"\nsky,zz-cat 1.png\ngreen,zz-green.png\n")?;
	let left = c.h.answer("Information", "OK")?;
	check(left.contains("Line 1, \"dog\"") && left.contains("\"sky\""), || {
		left.clone()
	})?;
	let names = || held().into_iter().map(|(n, _)| n).collect::<Vec<_>>().join(" ");
	check(names() == "dog red green", names)?;
	tab(c)?.undo();
	check(names() == "dog", names)?;
	script_action(&e, "close")?;
	drop(e);
	discard(c)
}

/// A script whose question nobody read stops with its page.
fn lua_unread_question(c: &Ctx) -> Result<(), String> {
	let script = Script {
		source: "print(var.recall('a')) print(var.recall('b'))".into(),
		api: "2.3".into(),
		..Script::default()
	};
	let size = Size {
		width: 318,
		height: 212,
		scale: 1.0,
	};
	let host = nspire_lua::locate_host().ok_or("no host")?;
	let worker = Worker::spawn(host, script, size);
	c.wait("a question", || worker.out.len() == 1)?;
	drop(worker);
	c.wait("hosts stopped", || hosts() == 0)
}

/// A script that fills the document with variables, and one that changes ten long text fields all the time, meet their
/// limits: `var.store` fails, and the window stays free.
fn lua_floods(c: &Ctx) -> Result<(), String> {
	open(
		c,
		"zzluahoard.tns",
		&["local n = 0
function on.timer()
  n = n + 1
  if var.store('v' .. n, string.rep('x', 200000)) == 'cannot store' then timer.stop() var.store('stored', n) end
end
timer.start(0.01)
"],
	)?;
	c.wait("a refused variable", || value(c, "stored").is_some())?;
	let held: usize = {
		let t = tab(c)?;
		let doc = t.doc.borrow();
		let problem = doc.problem(0).map_err(|e| e.to_string())?;
		problem.variables().iter().map(|v| v.value.len()).sum()
	};
	check((3 << 20..=5 << 20).contains(&held), || {
		format!("{held} bytes of variables")
	})?;
	discard(c)?;

	// Long texts, then as many math boxes as show in 2D, each as deep and as long as a box can be.
	for (name, big) in [
		("zzluafields.tns", "string.rep('wide ', 12000)"),
		(
			"zzluaboxes.tns",
			"string.rep('\\\\0el {' .. string.rep('((1)/(', 20) .. string.rep('x+', 40) .. '1' .. string.rep('))', 20) .. '} ', 40)",
		),
	] {
		let source = format!(
			"local big, e, n = {big}, {{}}, 0
for i = 1, 10 do e[i] = D2Editor.newRichText():move(i * 10, 10):resize(100, 100):setSizeChangeListener(print) end
function on.timer()
  n = n + 1
  for i = 1, 10 do e[i]:setText(big .. n):setFontSize(6 + n % 20):setFocus() end
end
timer.start(0.01)
"
		);
		open(c, name, &[&source])?;
		c.wait("a running host", || hosts() == 1)?;
		let (used, slowest) = gtk_time(Duration::from_secs(3), || false);
		// About 1.7 s and 0.17 s here, more on a slow processor; without the page's own brake the window hangs.
		check(
			used < Duration::from_millis(2600) && slowest < Duration::from_secs(1),
			|| format!("{name}: the GTK thread worked {used:?} of 3 s, {slowest:?} at once"),
		)?;
		check(errors(c).is_empty() && hosts() == 1, || format!("{:?}", errors(c)))?;
		close(c)?;
	}

	// Long names in Document Tools, then an error of ten million characters.
	c.w.show_toolbox("tools");
	open(
		c,
		"zzlualong.tns",
		&["local long = string.rep('word ', 50000)
toolpalette.register({{long, {long, function() end}}})
function on.timer() error(string.rep(long, 40)) end
timer.start(0.5)
"],
	)?;
	let (_, slowest) = gtk_time(Duration::from_secs(60), || !errors(c).is_empty());
	check(!errors(c).is_empty() && slowest < Duration::from_secs(1), || {
		format!("the GTK thread worked {slowest:?} at once; {} errors", errors(c).len())
	})?;
	close(c)?;

	// 1000 x 1000 pixels each time, all kept.
	open(
		c,
		"zzluaimages.tns",
		&["local data = '\\232\\3\\0\\0\\232\\3\\0\\0\\0\\0\\16\\0\\208\\7\\0\\0\\16\\0\\1\\0' .. string.rep('a', 2000000)
local kept = {}
function on.timer() kept[#kept + 1] = image.new(data) end
timer.start(0.01)
"],
	)?;
	error_line(c, "The images of the script need too much memory.")?;
	close(c)
}

pub const TESTS: &[(&str, super::Test)] = &[
	("lua_floods", lua_floods),
	("lua_form", lua_form),
	("lua_math_box", lua_math_box),
	("lua_hidden_text", lua_hidden_text),
	("lua_growing_field", lua_growing_field),
	("lua_debugger", lua_debugger),
	("lua_editor", lua_editor),
	("lua_images", lua_images),
	("lua_password", lua_password),
	("lua_unread_question", lua_unread_question),
	("lua_page", lua_page),
	("lua_slow_scripts", lua_slow_scripts),
	("lua_game", lua_game),
	("lua_plot", lua_plot),
	("lua_variables", lua_variables),
	("lua_tools", lua_tools),
];
