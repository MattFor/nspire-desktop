//! GUI cases for Lua pages: scripts of our own that draw, count, read the mouse and the keys, and hostile ones.

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;
use nspire_doc::apps::NewApp;
use nspire_doc::{Document, Edit, PaneId};

use super::common::texts;
use super::{Ctx, check, tab};

pub const TESTS: &[(&str, super::Test)] = &[("lua_page", lua_page), ("lua_slow_scripts", lua_slow_scripts)];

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
fn open(c: &Ctx, name: &str, scripts: &[&str]) -> Result<(), String> {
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
fn count(c: &Ctx, shot: &str, rgb: [u8; 3]) -> Result<usize, String> {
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
