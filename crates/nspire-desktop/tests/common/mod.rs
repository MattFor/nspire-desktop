//! Shared harness of the GUI and hardware tests: a private Xvfb display and D-Bus session, a scratch home, and
//! helpers that pump the GTK main loop, find dialogs and take screenshots. Nothing reaches the user's screen,
//! session bus or settings.
//!
//! Rust 2024 makes `std::env::set_var` unsafe (and this crate forbids `unsafe`), so the test binary re-runs
//! itself as a child with the environment set: the parent owns the display and the scratch folders, the child
//! runs GTK on its main thread.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gio, glib};

/// Set in the child.
const CHILD: &str = "NSPIRE_GUI_CHILD";
/// Names the cases to run, `a,b`.
pub const ONLY: &str = "NSPIRE_GUI_ONLY";

/// Kills its process on drop.
struct Guard(Child);

impl Drop for Guard {
	fn drop(&mut self) {
		// SIGTERM, so Xvfb removes its lock file and socket (Child::kill would send SIGKILL).
		let _ = Command::new("kill").arg(self.0.id().to_string()).status();
		let _ = self.0.wait();
	}
}

/// Display `n` has no socket, and its lock file is missing or names a dead process (X servers replace stale
/// locks). The socket matters: a server started with `-displayfd` (ours, `xlab`'s) leaves no lock file.
fn looks_free(n: u32) -> bool {
	!Path::new(&format!("/tmp/.X11-unix/X{n}")).exists()
		&& match std::fs::read_to_string(format!("/tmp/.X{n}-lock")) {
			Err(_) => true,
			Ok(pid) => !Path::new(&format!("/proc/{}", pid.trim())).exists(),
		}
}

/// Xvfb on the first display between :90 and :119 it can take. Another server may start on the same display
/// between the check and the start; `-displayfd` settles it: Xvfb writes the number once it accepts clients, or
/// exits when the display is taken, and the next one is tried. While all thirty are taken (other suites, `xlab`),
/// it waits up to 15 minutes for one.
fn start_xvfb(screen: &str) -> (u32, Guard) {
	const WAIT: Duration = Duration::from_secs(15 * 60);
	let start = Instant::now();
	for round in 0.. {
		if let Some(started) = try_xvfb(screen) {
			return started;
		}
		if start.elapsed() > WAIT {
			break;
		}
		if round == 0 {
			eprintln!("gui: displays :90 to :119 are all taken; waiting for one");
		}
		std::thread::sleep(Duration::from_secs(3));
	}
	panic!("no free display between :90 and :119 for 15 minutes")
}

fn try_xvfb(screen: &str) -> Option<(u32, Guard)> {
	use std::io::BufRead;
	for n in (90..120).filter(|&n| looks_free(n)) {
		let mut xvfb = Command::new("Xvfb")
			.args([
				format!(":{n}"),
				"-screen".into(),
				"0".into(),
				format!("{screen}x24"),
				"-nolisten".into(),
				"tcp".into(),
				"-displayfd".into(),
				"1".into(),
			])
			.stdout(Stdio::piped())
			.stderr(Stdio::null())
			.spawn()
			.expect("Xvfb");
		let mut ready = String::new();
		let out = xvfb.stdout.take().expect("Xvfb stdout");
		let _ = std::io::BufReader::new(out).read_line(&mut ready);
		let guard = Guard(xvfb);
		if ready.trim() == n.to_string() {
			return Some((n, guard));
		}
	}
	None
}

/// The test list a binary runs in its child.
pub type Tests = fn(&Harness) -> Vec<(&'static str, Result<(), String>)>;

/// Run `tests` in a child process on a private display. `wrap` prefixes the child command (e.g. `flock`).
pub fn run(name: &str, wrap: &[String], tests: Tests) -> ExitCode {
	run_with(name, wrap, &[], tests)
}

/// [`run`] with extra environment for the child.
pub fn run_with(name: &str, wrap: &[String], env: &[(&str, String)], tests: Tests) -> ExitCode {
	if std::env::var_os(CHILD).is_some() {
		return child(tests);
	}
	if run_child(name, wrap, env, None) {
		ExitCode::SUCCESS
	} else {
		ExitCode::FAILURE
	}
}

/// [`run_with`] for a suite whose cases come in groups. Each group has a child, a display and a home of its own, and
/// `NSPIRE_GUI_JOBS` of them run side by side (by default half the cores, at most 4). `NSPIRE_GUI_ONLY` stands in
/// for the groups: its cases run in one child.
pub fn run_groups(
	name: &str,
	wrap: &[String],
	env: &[(&str, String)],
	groups: &[Vec<&'static str>],
	tests: Tests,
) -> ExitCode {
	if std::env::var_os(CHILD).is_some() || std::env::var_os(ONLY).is_some() {
		return run_with(name, wrap, env, tests);
	}
	let jobs = std::env::var("NSPIRE_GUI_JOBS")
		.ok()
		.and_then(|n| n.parse().ok())
		.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4)));
	let next = AtomicUsize::new(0);
	let [passed, failed] = [AtomicUsize::new(0), AtomicUsize::new(0)];
	std::thread::scope(|s| {
		for _ in 0..jobs.min(groups.len()) {
			s.spawn(|| {
				while let Some(group) = groups.get(next.fetch_add(1, Ordering::Relaxed)) {
					let (ok, bad) = run_group(name, wrap, env, group);
					passed.fetch_add(ok, Ordering::Relaxed);
					failed.fetch_add(bad, Ordering::Relaxed);
				}
			});
		}
	});
	let (passed, failed) = (passed.into_inner(), failed.into_inner());
	summary(passed, failed);
	if failed == 0 && passed == groups.iter().map(Vec::len).sum::<usize>() {
		ExitCode::SUCCESS
	} else {
		ExitCode::FAILURE
	}
}

/// Run one group and print its output in one piece. Gives how many cases passed and failed; a case without a result
/// (the child died) counts as failed.
fn run_group(name: &str, wrap: &[String], env: &[(&str, String)], group: &[&str]) -> (usize, usize) {
	use std::io::{Read, Seek};
	let start = Instant::now();
	let mut log = tempfile::tempfile().expect("log of a group");
	let env: Vec<_> = env.iter().cloned().chain([(ONLY, group.join(","))]).collect();
	let ended_well = run_child(name, wrap, &env, Some(&log));
	let mut text = Vec::new();
	log.rewind().expect("log of a group");
	log.read_to_end(&mut text).expect("log of a group");
	// The group's own sum would read as the suite's.
	let mut text: String = String::from_utf8_lossy(&text)
		.lines()
		.filter(|l| !l.starts_with("test result: "))
		.fold(String::new(), |all, l| all + l + "\n");
	let has = |text: &str, case: &str, result: &str| text.lines().any(|l| l == format!("test {case} ... {result}"));
	let mut passed = 0;
	for case in group {
		if has(&text, case, "ok") {
			passed += 1;
		} else if !has(&text, case, "FAILED") {
			text += &format!("test {case} ... FAILED\n    the test process ended without a result\n");
		}
	}
	let mut failed = group.len() - passed;
	if !ended_well && failed == 0 {
		text += "    every case passed, but the test process did not end well\n";
		failed = 1;
	}
	println!("{text}{name}: {} cases in {:.0?}\n", group.len(), start.elapsed());
	(passed, failed)
}

fn summary(passed: usize, failed: usize) {
	println!(
		"\ntest result: {}. {passed} passed; {failed} failed",
		if failed == 0 { "ok" } else { "FAILED" },
	);
}

/// Run this binary as the child on a private display, bus and scratch home; its output goes to `log` when given.
/// True when it ended with success.
fn run_child(name: &str, wrap: &[String], env: &[(&str, String)], log: Option<&std::fs::File>) -> bool {
	let scratch = tempfile::Builder::new()
		.prefix("nspire-desktop-gui")
		.tempdir()
		.expect("scratch dir");
	let home = scratch.path().join("home");
	// Lower-case XDG folders, set through user-dirs.dirs as on the developer's machines.
	for d in [
		"documents",
		"pictures",
		"downloads",
		".config",
		".local/share",
		".cache",
		"runtime",
	] {
		std::fs::create_dir_all(home.join(d)).expect("scratch home");
	}
	std::fs::write(
		home.join(".config/user-dirs.dirs"),
		"XDG_DOCUMENTS_DIR=\"$HOME/documents\"\nXDG_PICTURES_DIR=\"$HOME/pictures\"\nXDG_DOWNLOAD_DIR=\"$HOME/downloads\"\n",
	)
	.expect("user-dirs");
	// A user's look: NSPIRE_GUI_CSS is copied in as the scratch home's gtk.css, NSPIRE_GUI_THEME becomes GTK_THEME.
	if let Some(css) = std::env::var_os("NSPIRE_GUI_CSS") {
		std::fs::create_dir_all(home.join(".config/gtk-4.0")).expect("gtk-4.0 folder");
		std::fs::copy(&css, home.join(".config/gtk-4.0/gtk.css")).expect("NSPIRE_GUI_CSS");
	}
	let theme = std::env::var("NSPIRE_GUI_THEME").unwrap_or_default();
	// NSPIRE_GUI_SCREEN (WxH) tries another screen: 3840x2160 with GDK_SCALE=2 is a 4K monitor.
	let screen = std::env::var("NSPIRE_GUI_SCREEN").unwrap_or_else(|_| "1280x800".into());
	let (n, _xvfb) = start_xvfb(&screen);
	eprintln!("{name}: display :{n}");
	// The child's and the bus's: a service the bus starts (a portal dialog) shows on the private display and
	// reads the scratch home, never the user's.
	let private = [
		("DISPLAY", PathBuf::from(format!(":{n}"))),
		("HOME", home.clone()),
		("XDG_CONFIG_HOME", home.join(".config")),
		("XDG_DATA_HOME", home.join(".local/share")),
		("XDG_CACHE_HOME", home.join(".cache")),
		("XDG_RUNTIME_DIR", home.join("runtime")),
	];
	// Without these, each test bus starts four processes of the desktop (gvfs), which watch folders and drives; the
	// system limits such watches per user.
	let own_files = [("GIO_USE_VFS", "local"), ("GIO_USE_VOLUME_MONITOR", "unix")];
	let mut dbus = Command::new("dbus-daemon")
		.args(["--session", "--nofork", "--nopidfile", "--print-address=1"])
		.envs(private.iter().map(|(k, v)| (k, v)))
		.env_remove("WAYLAND_DISPLAY")
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.spawn()
		.expect("dbus-daemon");
	let mut address = String::new();
	{
		use std::io::BufRead;
		let out = dbus.stdout.take().expect("dbus stdout");
		std::io::BufReader::new(out)
			.read_line(&mut address)
			.expect("dbus address");
	}
	let _dbus = Guard(dbus);
	let shots = std::env::var_os("NSPIRE_SHOTS")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gui-shots"));
	std::fs::create_dir_all(&shots).expect("screenshot folder");
	let exe = std::env::current_exe().expect("test binary");
	let mut cmd = match wrap {
		[] => Command::new(&exe),
		[first, rest @ ..] => {
			let mut c = Command::new(first);
			c.args(rest).arg(&exe);
			c
		}
	};
	cmd.envs(env.iter().map(|(k, v)| (k, v)));
	if theme.is_empty() {
		cmd.env_remove("GTK_THEME");
	} else {
		cmd.env("GTK_THEME", &theme);
	}
	if let Some(log) = log {
		cmd.stdout(log.try_clone().expect("log"))
			.stderr(log.try_clone().expect("log"));
	}
	let status = cmd
		.env(CHILD, "1")
		.envs(private.iter().map(|(k, v)| (k, v)))
		.env_remove("WAYLAND_DISPLAY")
		// GTK's own words ("Ctrl", "Cancel") stay English; numbers follow the caller's locale, as for a user.
		.env("LANGUAGE", "en")
		.envs(own_files)
		.env("GDK_BACKEND", "x11")
		.env("GSK_RENDERER", "cairo")
		.env("GTK_A11Y", "test")
		.env("NO_AT_BRIDGE", "1")
		.env("GSETTINGS_BACKEND", "memory")
		.env("GTK_USE_PORTAL", "0")
		// The same for GTK 4.22, which waits 25 s for a portal before it shows its own file dialog.
		.env("GDK_DEBUG", "no-portals")
		// Dead keys and Compose, and never the input method of the desktop the tests are started from.
		.env("GTK_IM_MODULE", "gtk-im-context-simple")
		.env("DBUS_SESSION_BUS_ADDRESS", address.trim())
		.env("NSPIRE_SHOTS", &shots)
		.env("NSPIRE_DISPLAY", format!(":{n}"))
		.status()
		.expect("test child");
	eprintln!("{name}: screenshots in {}", shots.display());
	if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
		eprintln!("{name}: the test process died of signal {signal} (11 is a crash)");
	}
	status.success()
}

static CHILD_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
/// Seconds after [`CHILD_START`] at which the running case started.
static CASE_START: AtomicU64 = AtomicU64::new(0);
/// The running case's last wait or xdotool command, named when the time limit ends the case.
static STEP: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn step(s: String) {
	if let Ok(mut last) = STEP.lock() {
		*last = s;
	}
}

/// Call when a case starts: the child's time limit counts from here, not from the start of the whole run.
pub fn case_started() {
	if let Some(s) = CHILD_START.get() {
		CASE_START.store(s.elapsed().as_secs(), Ordering::Relaxed);
	}
}

/// Critical messages of GTK and its libraries since the last call of [`criticals`].
static CRITICAL: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Harmless messages, as (part of the text, first GTK 4 minor version without it).
const HARMLESS: &[(&str, u32)] = &[
	// The box layout tries wider and wider sizes for a window that is too low for its content, and complains when
	// wrapped text needs more height at some width. It then takes the smaller height, as later versions do at once.
	("Expect overlapping widgets.", 18),
	// A notebook with arrows gives the two hidden ones a height of 0 once, less than their own padding.
	("gtk_widget_measure: assertion 'for_size >= -1' failed", 18),
];

/// Fails with the critical messages since the last call: GTK goes on after one, but on freed or wrong objects.
pub fn criticals() -> Result<(), String> {
	let mut all = std::mem::take(&mut *CRITICAL.lock().unwrap());
	all.dedup();
	check(all.is_empty(), || {
		format!("critical messages:\n    {}", all.join("\n    "))
	})
}

fn collect_criticals() {
	glib::log_set_writer_func(|level, fields| {
		if level == glib::LogLevel::Critical {
			let field = |key| {
				fields
					.iter()
					.find(|f| f.key() == key)
					.and_then(|f| f.value_str())
					.unwrap_or_default()
			};
			let text = field("MESSAGE");
			let harmless = |&(part, fixed): &(&str, u32)| text.contains(part) && gtk::minor_version() < fixed;
			if !HARMLESS.iter().any(harmless) {
				let text = format!("{}: {text}", field("GLIB_DOMAIN"));
				CRITICAL.lock().unwrap().push(text);
			}
		}
		glib::log_writer_default(level, fields)
	});
}

fn child(tests: Tests) -> ExitCode {
	collect_criticals();
	// A hung case must not keep the display and the bus alive: give up after five minutes on one case.
	let limit = std::env::var("NSPIRE_GUI_TIMEOUT")
		.ok()
		.and_then(|s| s.parse().ok())
		.unwrap_or(300);
	let start = *CHILD_START.get_or_init(Instant::now);
	std::thread::spawn(move || {
		while start.elapsed().as_secs() < CASE_START.load(Ordering::Relaxed) + limit {
			std::thread::sleep(Duration::from_secs(1));
		}
		let last = STEP.lock().map(|s| s.clone()).unwrap_or_default();
		eprintln!("test child: one case ran for {limit} s; its last step: {last}");
		std::process::abort();
	});
	// GTK prints this without end when a handler takes a widget out of the window while the focus leaves or enters it.
	glib::log_set_default_handler(|domain, level, text| {
		if text.contains("GTK_IS_WIDGET") {
			let last = STEP.lock().map(|s| s.clone()).unwrap_or_default();
			eprintln!("test child: {text}; its last step: {last}");
			std::process::abort();
		}
		glib::log_default_handler(domain, level, Some(text));
	});
	gtk::init().expect("GTK on the private display");
	nspire_desktop::ui::setup_display();
	let app = gtk::Application::builder()
		.application_id("com.mattfor.NspireDesktop.Test")
		.flags(gio::ApplicationFlags::NON_UNIQUE)
		.build();
	app.register(None::<&gio::Cancellable>)
		.expect("register the application");
	nspire_desktop::ui::set_accels(&app);
	let h = Harness {
		app,
		home: PathBuf::from(std::env::var_os("HOME").expect("HOME")),
		shots: PathBuf::from(std::env::var_os("NSPIRE_SHOTS").expect("NSPIRE_SHOTS")),
		display: std::env::var("NSPIRE_DISPLAY").expect("NSPIRE_DISPLAY"),
	};
	let results = tests(&h);
	let mut failed = 0;
	for (name, r) in &results {
		match r {
			Ok(()) => println!("test {name} ... ok"),
			Err(e) => {
				failed += 1;
				println!("test {name} ... FAILED\n    {e}");
			}
		}
	}
	summary(results.len() - failed, failed);
	if failed == 0 {
		ExitCode::SUCCESS
	} else {
		ExitCode::FAILURE
	}
}

/// What a test gets.
pub struct Harness {
	/// The registered application.
	pub app: gtk::Application,
	/// Scratch home.
	pub home: PathBuf,
	/// Screenshot folder.
	pub shots: PathBuf,
	/// `:90` to `:119`.
	pub display: String,
}

impl Harness {
	/// Run the main loop for `ms` milliseconds, then until it has nothing ready.
	pub fn pump(&self, ms: u64) {
		let end = Instant::now() + Duration::from_millis(ms);
		// On a loaded machine a frame can always be due, so the main loop may never run dry: stop waiting for that
		// after 30 s and say so.
		let cap = end + Duration::from_secs(30);
		let ctx = glib::MainContext::default();
		loop {
			let idle = !ctx.iteration(false);
			let now = Instant::now();
			if idle && now >= end {
				return;
			}
			if now >= cap {
				let last = STEP.lock().map(|s| s.clone()).unwrap_or_default();
				eprintln!("gui: the main loop did not run dry for 30 s after a pause of {ms} ms; last step: {last}");
				return;
			}
			if idle {
				std::thread::sleep(Duration::from_millis(5));
			}
		}
	}

	/// Pump until `cond` holds, at most `secs` seconds.
	pub fn wait(&self, what: &str, secs: u64, mut cond: impl FnMut() -> bool) -> Result<(), String> {
		step(format!("waiting for {what}"));
		// A shared CI runner or a busy machine is much slower than a free one, and no case measures speed here.
		let end = Instant::now() + Duration::from_secs(secs) * 3;
		let ctx = glib::MainContext::default();
		loop {
			// As in pump: a main loop that never runs dry must not hide the condition or the time limit.
			let slice = (Instant::now() + Duration::from_millis(50)).min(end);
			while Instant::now() < slice && ctx.iteration(false) {}
			if cond() {
				return Ok(());
			}
			if Instant::now() > end {
				return Err(format!("timed out waiting for {what}"));
			}
			std::thread::sleep(Duration::from_millis(10));
		}
	}

	/// The visible top-level window titled `title`.
	pub fn window(&self, title: &str) -> Option<gtk::Window> {
		gtk::Window::list_toplevels()
			.into_iter()
			.filter_map(|w| w.downcast::<gtk::Window>().ok())
			.find(|w| w.is_visible() && w.title().as_deref() == Some(title))
	}

	/// Wait for a dialog titled `title` and return it with its text.
	pub fn dialog(&self, title: &str, secs: u64) -> Result<(gtk::Window, String), String> {
		let mut found = None;
		self.wait(&format!("dialog {title:?}"), secs, || {
			found = self.window(title);
			found.is_some()
		})?;
		let w = found.ok_or("no dialog")?;
		let text = texts(w.upcast_ref()).join("\n");
		Ok((w, text))
	}

	/// Wait for a dialog and press its button `label`; returns the dialog text.
	pub fn answer(&self, title: &str, label: &str) -> Result<String, String> {
		let (w, text) = self.dialog(title, 20)?;
		let b =
			find_button(w.upcast_ref(), label).ok_or_else(|| format!("no button {label:?} in {title:?}: {text}"))?;
		let weak = w.downgrade();
		b.emit_clicked();
		drop((b, w));
		self.pump(50);
		// A closed dialog must be freed; a handler holding its own window keeps it and all its widgets forever.
		// Its timers and futures may hold it a moment longer, more so on a loaded machine.
		self.wait(&format!("{title:?} freed once closed"), 5, || {
			weak.upgrade().is_none_or(|w| w.is_visible())
		})
		.map_err(|_| format!("{title:?} closed but is still in memory"))?;
		Ok(text)
	}

	/// Save a screenshot of the whole private display.
	pub fn shot(&self, name: &str) -> Result<PathBuf, String> {
		self.pump(300);
		let path = self.shots.join(name);
		let ok = Command::new("import")
			.args(["-display", &self.display, "-window", "root"])
			.arg(&path)
			.status()
			.map_err(|e| e.to_string())?
			.success();
		if ok {
			Ok(path)
		} else {
			Err(format!("import failed for {name}"))
		}
	}

	/// Give `win` the X input focus, so xdotool's keys reach it. Its X id comes from GTK: `xdotool search` walks
	/// every window, and xdotool 3 (Ubuntu 24.04) exits when another client closes one meanwhile.
	pub fn focus(&self, win: &impl IsA<gtk::Native>) -> Result<(), String> {
		let id = win
			.surface()
			.and_downcast::<gdk4_x11::X11Surface>()
			.ok_or("the window has no X11 surface")?
			.xid();
		self.xdotool(&["windowfocus", "--sync", &id.to_string()]).map(drop)
	}

	/// Run xdotool on the private display.
	pub fn xdotool(&self, args: &[&str]) -> Result<String, String> {
		step(format!("xdotool {}", args.join(" ")));
		let out = Command::new("xdotool")
			.args(function_keys_by_code(args))
			.env("DISPLAY", &self.display)
			.output()
			.map_err(|e| e.to_string())?;
		if out.status.success() {
			Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
		} else {
			Err(format!("xdotool {args:?}: {}", String::from_utf8_lossy(&out.stderr)))
		}
	}
}

/// `args` with F1, F2 and the other function keys of a `key`, `keydown` or `keyup` command given as keycodes, which
/// xdotool sends without a modifier. xkeyboard-config 2.48 maps Alt to the base level of those keys, and xdotool
/// 3.20160805 (Debian, Ubuntu) then holds Alt down with them.
fn function_keys_by_code(args: &[&str]) -> Vec<String> {
	let code = |k: &str| {
		let n = k.strip_prefix('F')?;
		if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
			return None;
		}
		let found = gtk::gdk::Display::default()?.map_keyval(gtk::gdk::Key::from_name(k)?)?;
		found
			.iter()
			.find(|m| m.group() == 0 && m.level() == 0)
			.map(|m| m.keycode().to_string())
	};
	if !matches!(args.first(), Some(&("key" | "keydown" | "keyup"))) {
		return args.iter().map(|a| (*a).to_owned()).collect();
	}
	args.iter()
		.map(|a| {
			a.split('+')
				.map(|k| code(k).unwrap_or_else(|| k.to_owned()))
				.collect::<Vec<_>>()
				.join("+")
		})
		.collect()
}

/// Every label text below `w`.
pub fn texts(w: &gtk::Widget) -> Vec<String> {
	let mut out = Vec::new();
	// GTK keeps its tooltip, hidden and with its last text, in the window or menu last under the pointer.
	if w.type_().name() == "GtkTooltipWindow" && !w.is_visible() {
		return out;
	}
	if let Some(l) = w.downcast_ref::<gtk::Label>()
		&& !l.label().is_empty()
	{
		out.push(l.label().to_string());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		out.extend(texts(&ch));
		c = ch.next_sibling();
	}
	out
}

/// The button labelled `label` (mnemonic underscores ignored) below `w`.
pub fn find_button(w: &gtk::Widget, label: &str) -> Option<gtk::Button> {
	if let Some(b) = w.downcast_ref::<gtk::Button>()
		&& b.label().is_some_and(|l| l.replace('_', "") == label)
	{
		return Some(b.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(b) = find_button(&ch, label) {
			return Some(b);
		}
		c = ch.next_sibling();
	}
	None
}

/// Whether Giac is installed. Without it a case checks all but the Giac answers and says it skipped them.
pub fn giac(case: &str) -> bool {
	let found = nspire_cas::locate_giac().is_some();
	if !found {
		eprintln!("{case}: Giac answers skipped: giac is not installed");
	}
	found
}

/// Check a condition with a message.
pub fn check(ok: bool, msg: impl FnOnce() -> String) -> Result<(), String> {
	if ok { Ok(()) } else { Err(msg()) }
}

/// The first widget with the CSS class `class` in `w`.
pub fn find_class(w: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
	if w.has_css_class(class) {
		return Some(w.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(found) = find_class(&ch, class) {
			return Some(found);
		}
		c = ch.next_sibling();
	}
	None
}
