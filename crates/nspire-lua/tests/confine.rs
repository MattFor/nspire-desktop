//! The host's confinement and the first TI calls, against the real `nspire-lua-host`.

use std::path::Path;
use std::time::{Duration, Instant};

use nspire_lua::{DrawOp, Event, Reply, Request, RunError, Session, Start};

const BUDGET: Duration = Duration::from_secs(8);

fn session() -> Session {
	Session::start(Path::new(env!("CARGO_BIN_EXE_nspire-lua-host"))).expect("host starts")
}

fn start(s: &mut Session, source: &str) -> Result<Reply, RunError> {
	s.request(
		Request::Start(Start {
			source,
			width: 318,
			height: 212,
			..Start::default()
		}),
		BUDGET,
	)
}

fn errors(r: &Reply) -> Vec<String> {
	r.events
		.iter()
		.filter_map(|e| match e {
			Event::Error(m) => Some(m.clone()),
			_ => None,
		})
		.collect()
}

fn printed(r: &Reply) -> String {
	r.events
		.iter()
		.filter_map(|e| match e {
			Event::Print(m) => Some(m.as_str()),
			_ => None,
		})
		.collect::<Vec<_>>()
		.join("\n")
}

#[test]
fn paint_records_the_calls() {
	let mut s = session();
	let r = start(
		&mut s,
		"function on.paint(gc)\n gc:setColorRGB(255, 0, 0)\n gc:setFont('sansserif', 'b', 24)\n \
		 gc:drawString('0:00:00', 10, 20, 'top')\n gc:fillPolygon({0,0, 10,0, 5,8})\nend\n\
		 function on.resize(w, h) print(w, h) end\ntimer.start(0.1)",
	)
	.unwrap();
	assert!(errors(&r).is_empty(), "{r:?}");
	assert_eq!(printed(&r), "318\t212");
	assert!(
		r.events.contains(&Event::Timer(Some(Duration::from_millis(100)))),
		"{r:?}"
	);
	let r = s
		.request(
			Request::Paint {
				width: 318,
				height: 212,
			},
			BUDGET,
		)
		.unwrap();
	assert_eq!(r.ops.len(), 4, "{r:?}");
	assert_eq!(r.ops[0], DrawOp::Color(255, 0, 0));
	assert!(matches!(&r.ops[2], DrawOp::Text { text, .. } if text == "0:00:00"));
	assert!(matches!(&r.ops[3], DrawOp::Poly { points, fill: true } if points.len() == 3));
}

#[test]
fn errors_name_the_line_and_the_script_keeps_running() {
	let mut s = session();
	let r = start(&mut s, "x = 1\nfunction on.timer() local t = nil; t.x = 1 end").unwrap();
	assert!(errors(&r).is_empty());
	let r = s
		.request(
			Request::Handler {
				name: "timer",
				args: &[],
			},
			BUDGET,
		)
		.unwrap();
	let e = errors(&r);
	assert!(
		e.len() == 1 && e[0].starts_with("script:2:") && !e[0].contains("traceback"),
		"{e:?}"
	);
	let r = s
		.request(
			Request::Handler {
				name: "timer",
				args: &[],
			},
			BUDGET,
		)
		.unwrap();
	assert_eq!(errors(&r).len(), 1);
}

#[test]
fn host_access_is_gone() {
	let mut s = session();
	let r = start(
		&mut s,
		"for _, n in ipairs({'io', 'os', 'debug', 'dofile', 'loadfile', 'module', 'newproxy'}) do\n\
		 print(n, tostring(_G[n]))\nend\nprint('dump', tostring(string.dump))\n\
		 for _, n in ipairs({'io', 'os', 'debug', 'package', '/etc/passwd'}) do print(n, (pcall(require, n))) end\n\
		 local f, e = loadstring('\\27Lua' .. string.rep('x', 20))\nprint('binary', tostring(f), e ~= nil)\n\
		 local g = loadstring('return 6 * 7')\nprint('text', g())",
	)
	.unwrap();
	assert!(errors(&r).is_empty(), "{r:?}");
	let out = printed(&r);
	for n in ["io", "os", "debug", "dofile", "loadfile", "module", "newproxy", "dump"] {
		assert!(out.contains(&format!("{n}\tnil")), "{n}: {out}");
	}
	for n in ["io", "os", "debug", "package", "/etc/passwd"] {
		assert!(out.contains(&format!("{n}\tfalse")), "{n}: {out}");
	}
	assert!(out.contains("binary\tnil\ttrue"), "{out}");
	assert!(out.contains("text\t42"), "{out}");
}

#[test]
fn an_endless_loop_ends_within_the_budget() {
	let mut s = session();
	let t = Instant::now();
	let r = start(&mut s, "while true do end").unwrap();
	// The host's own limit ends it with an error after 5 s, inside the app's budget.
	assert!(errors(&r).iter().any(|e| e.contains("ran too long")), "{r:?}");
	assert!(t.elapsed() < BUDGET, "{:?}", t.elapsed());
	assert!(s.running());
}

#[test]
fn a_stuck_c_call_is_killed_at_the_budget() {
	let mut s = session();
	let t = Instant::now();
	// One string.find call that backtracks for minutes: the instruction hook cannot stop it.
	let r = s.request(
		Request::Start(Start {
			source: "string.find(string.rep('a', 30000), '.-.-.-.-.-b')",
			..Start::default()
		}),
		Duration::from_millis(500),
	);
	assert!(matches!(r, Err(RunError::TooLong)), "{r:?}");
	assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
	assert!(!s.running());
	assert!(matches!(start(&mut s, "x = 1"), Err(RunError::Stopped)));
}

#[test]
fn a_looping_script_ends_with_the_app() {
	const APP: &str = "NSPIRE_TEST_APP";
	if std::env::var_os(APP).is_some() {
		let source = "coroutine.wrap(function() while true do end end)()";
		let _ = session().request(
			Request::Start(Start {
				source,
				width: 318,
				height: 212,
				..Start::default()
			}),
			Duration::from_secs(3),
		);
		return;
	}
	let mut app = std::process::Command::new(std::env::current_exe().unwrap())
		.args(["--exact", "a_looping_script_ends_with_the_app"])
		.env(APP, "1")
		.stdout(std::process::Stdio::null())
		.spawn()
		.unwrap();
	// The state and the parent of a process.
	let stat = |pid: &str| {
		let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
		let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
		Some((fields.next()?.to_owned(), fields.next()?.to_owned()))
	};
	let app_id = app.id().to_string();
	let host = || {
		let all = std::fs::read_dir("/proc").unwrap().flatten();
		all.map(|e| e.file_name().to_string_lossy().into_owned())
			.find(|pid| stat(pid).is_some_and(|(_, parent)| parent == app_id))
	};
	let end = Instant::now() + Duration::from_secs(20);
	let pid = loop {
		if let Some(pid) = host() {
			break pid;
		}
		assert!(Instant::now() < end, "no host");
	};
	std::thread::sleep(Duration::from_millis(500));
	app.kill().unwrap();
	app.wait().unwrap();
	// One that ended stays as a zombie where the first process of a container collects no orphans.
	while stat(&pid).is_some_and(|(state, _)| state != "Z") {
		assert!(
			Instant::now() < end + Duration::from_secs(300),
			"{pid} goes on without the app"
		);
		std::thread::sleep(Duration::from_millis(100));
	}
}

#[test]
fn a_memory_bomb_stops_at_the_cap() {
	let mut s = session();
	let r = start(
		&mut s,
		"local t = {}\nlocal x = string.rep('x', 1000000)\nwhile true do t[#t + 1] = x .. #t end",
	)
	.unwrap();
	assert!(errors(&r).iter().any(|e| e.contains("not enough memory")), "{r:?}");
	assert!(s.running());
	let r = start(&mut s, "print(2 + 2)").unwrap();
	assert_eq!(printed(&r), "4");
}

#[test]
fn break_stops_the_host_at_once() {
	let mut s = session();
	start(&mut s, "x = 1").unwrap();
	let t = Instant::now();
	s.kill();
	assert!(!s.running());
	assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}

#[test]
fn the_host_cannot_read_files() {
	let mut s = session();
	// No io library; and the sandbox report says what the kernel enforced.
	let r = start(&mut s, "print(type(io))").unwrap();
	assert_eq!(printed(&r), "nil");
	assert!(s.report.rlimits, "{:?}", s.report);
	assert!(s.report.landlock.is_some(), "Landlock not enforced: {:?}", s.report);
}

#[test]
fn one_paint_cannot_send_unbounded_drawing() {
	let mut s = session();
	let paint = |s: &mut Session| {
		s.request(
			Request::Paint {
				width: 318,
				height: 212,
			},
			BUDGET,
		)
		.unwrap()
	};
	// 20 MB of text arrives as one string of 1000 characters.
	start(
		&mut s,
		"function on.paint(gc) gc:drawString(string.rep('x', 2e7), 0, 0) end",
	)
	.unwrap();
	let r = paint(&mut s);
	assert!(errors(&r).is_empty(), "{:?}", errors(&r));
	assert!(matches!(&r.ops[..], [DrawOp::Text { text, .. }] if text.chars().count() == 1000));
	// Many long strings stop at the paint's byte cap, with an error.
	let mut s = session();
	start(
		&mut s,
		"function on.paint(gc) for i = 1, 5000 do gc:drawString(string.rep('y', 2000), 0, i) end end",
	)
	.unwrap();
	let r = paint(&mut s);
	assert!(
		errors(&r).iter().any(|e| e.contains("too much drawing")),
		"{:?}",
		errors(&r)
	);
	assert!(r.ops.len() < 600, "{}", r.ops.len());
	// Cheap calls stop at 5000 a paint.
	let mut s = session();
	start(
		&mut s,
		"function on.paint(gc) for i = 1, 20000 do gc:fillRect(0, 0, 2000, 2000) end end",
	)
	.unwrap();
	let r = paint(&mut s);
	assert!(
		errors(&r).iter().any(|e| e.contains("too many drawing calls")),
		"{:?}",
		errors(&r)
	);
	assert_eq!(r.ops.len(), 5000);
}
