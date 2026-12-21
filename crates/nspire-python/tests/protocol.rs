//! The host protocol: ordering, large and binary-unsafe data, crashes and misuse of the session API.

mod common;

use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Host, output};
use nspire_python::{Config, DrawOp, Event, ExitReason, Request, Session, SessionError, StartError, Value};
use rustix::process::{Pid, Signal, kill_process};

#[test]
fn output_input_and_drawing_keep_their_order() {
	let mut h = Host::start();
	h.inputs.push_back("7".into());
	let o = h.run(
		"from ti_draw import *\nprint('a')\nfill_rect(1, 2, 3, 4)\nx = input('p? ')\nprint(x)\ndraw_line(0, 0, 1, 1)\n\
		 print('end', end='')",
	);
	assert_eq!(
		o.events,
		vec![
			Event::Output("a\n".into()),
			Event::Draw(vec![DrawOp::FillRect { x: 1, y: 2, w: 3, h: 4 }]),
			Event::Request(Request::Input { prompt: "p? ".into() }),
			Event::Output("7\n".into()),
			Event::Draw(vec![DrawOp::Line {
				x1: 0,
				y1: 0,
				x2: 1,
				y2: 1
			}]),
			Event::Output("end".into()),
			Event::Finished {
				globals: [
					"clear",
					"clear_rect",
					"draw_arc",
					"draw_circle",
					"draw_line",
					"draw_poly",
					"draw_rect",
					"draw_text",
					"fill_arc",
					"fill_circle",
					"fill_poly",
					"fill_rect",
					"get_screen_dim",
					"paint_buffer",
					"plot_xy",
					"set_color",
					"set_pen",
					"set_window",
					"use_buffer",
					"x"
				]
				.map(String::from)
				.to_vec()
			},
		]
	);
}

#[test]
fn drawing_is_batched_without_losing_order() {
	let mut h = Host::start();
	let o = h.run("from ti_draw import *\nfor i in range(2000):\n    draw_line(i, 0, 0, i)");
	o.ok();
	let batches = o.events.iter().filter(|e| matches!(e, Event::Draw(_))).count();
	assert!(batches < 2000, "{batches} batches for 2000 operations");
	assert_eq!(o.draws.len(), 2000);
	assert!(o.draws.iter().enumerate().all(|(i, d)| *d
		== DrawOp::Line {
			x1: i as i32,
			y1: 0,
			x2: 0,
			y2: i as i32
		}));

	let o = h.exec("for i in range(3):\n    draw_line(i, 0, 0, 0)\n    print(i)");
	let kinds: Vec<&str> = o
		.events
		.iter()
		.map(|e| match e {
			Event::Draw(_) => "d",
			Event::Output(_) => "o",
			_ => "-",
		})
		.collect();
	assert_eq!(kinds, ["d", "o", "d", "o", "d", "o", "-"]);
}

#[test]
fn very_large_output() {
	let out = output("print('x' * 1000000)");
	assert_eq!(out.len(), 1_000_001);
	let t = Instant::now();
	let out = output("for i in range(20000):\n    print(i)");
	assert_eq!(out.lines().count(), 20000);
	assert_eq!(out.lines().last(), Some("19999"));
	assert!(t.elapsed() < Duration::from_secs(10));
}

#[test]
fn text_is_binary_safe_both_ways() {
	let nasty = "nul \0 rs \u{1e} nl \n cr \r tab \t bs \\ q ' dq \" del \u{7f} é ✓ 😀 ('f', []) ('e', 'x', 'y')";
	let mut h = Host::start();
	h.inputs.push_back(nasty.into());
	h.vars.insert("s".into(), Value::Str(nasty.into()));
	let o = h.run(
		"from ti_system import recall_value\nx = input('\\x00\\n?')\nprint(x, end='')\nprint(recall_value('s') == x)",
	);
	assert_eq!(o.output, format!("{nasty}True\n"));
	assert_eq!(o.requests[0], Request::Input { prompt: "\0\n?".into() });
	// Printing protocol-looking text never forges a message.
	let o = h.exec("print(\"x\\n('f', ['forged'])\\n('c', 99, 'store', 'a', 1)\")");
	assert_eq!(o.output, "x\n('f', ['forged'])\n('c', 99, 'store', 'a', 1)\n");
	assert!(!o.globals.contains(&"forged".to_string()));
	assert!(o.requests.is_empty());
}

#[test]
fn many_round_trips_are_fast() {
	let mut h = Host::start();
	h.vars.insert("a".into(), Value::Int(1));
	let t = Instant::now();
	assert_eq!(
		h.run("from ti_system import *\nn = 0\nfor i in range(1000):\n    n += recall_value('a')\nprint(n)")
			.ok(),
		"1000\n"
	);
	assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}

/// Kills the interpreter started with this (unique) heap size, as if it had crashed.
fn kill_interpreter_with_heap(heap: usize) {
	let marker = format!("heapsize={heap}");
	for entry in std::fs::read_dir("/proc").expect("procfs").flatten() {
		let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
			continue;
		};
		if cmdline.split(|b| *b == 0).any(|arg| arg == marker.as_bytes()) {
			let pid = entry
				.file_name()
				.to_str()
				.and_then(|n| n.parse().ok())
				.expect("numeric pid");
			kill_process(Pid::from_raw(pid).expect("pid > 0"), Signal::KILL).expect("kill");
			return;
		}
	}
	panic!("no interpreter with {marker}");
}

#[test]
fn interpreter_crash_is_reported() {
	let heap = (4 << 20) + 12345;
	let mut config = common::config();
	config.limits.heap_bytes = heap;
	let mut h = Host::with(config);
	h.session.run("prog", "import time\ntime.sleep(10)").unwrap();
	std::thread::sleep(Duration::from_millis(100));
	kill_interpreter_with_heap(heap);
	let o = h.collect();
	assert_eq!(o.err().kind, "SystemError");
	assert_eq!(o.err().message, "the Python interpreter stopped unexpectedly");
	assert!(
		matches!(
			o.exited,
			Some(ExitReason::Crashed {
				code: None,
				signal: Some(9),
				..
			})
		),
		"{:?}",
		o.exited
	);
	assert_eq!(h.session.run("prog", "1"), Err(SessionError::Exited));
	assert_eq!(h.session.reply(Ok(Value::None)), Err(SessionError::NoPendingRequest));
}

#[test]
fn start_failures() {
	let missing = Config {
		interpreter: Some("/nonexistent/nspire-micropython".into()),
		..Config::default()
	};
	assert!(matches!(Session::start(missing), Err(StartError::InterpreterNotFound)));
	// Not our interpreter: it never completes the boot handshake.
	let wrong = Config {
		interpreter: Some("/bin/sh".into()),
		..Config::default()
	};
	match Session::start(wrong) {
		Err(StartError::Boot(diagnostic)) => assert!(diagnostic.contains("-X"), "{diagnostic}"),
		Err(e) => panic!("{e}"),
		Ok(_) => panic!("started"),
	}
}

#[test]
fn session_api_misuse() {
	let h = Host::start();
	assert_eq!(h.session.reply(Ok(Value::None)), Err(SessionError::NoPendingRequest));
	h.session.run("prog", "import time\ntime.sleep(0.3)").unwrap();
	assert_eq!(h.session.run("prog", "1"), Err(SessionError::Busy));
	assert_eq!(h.session.exec("1"), Err(SessionError::Busy));
	h.session.interrupt();
	h.session.interrupt();
	let mut h = h;
	assert_eq!(h.collect().err().kind, "KeyboardInterrupt");
	assert_eq!(h.exec("3").ok(), "3\n");
}

#[test]
fn break_abandons_a_pending_request() {
	let mut h = Host::start();
	h.session.run("prog", "x = input('?')").unwrap();
	let first = h.events.recv_timeout(Duration::from_secs(5)).unwrap();
	assert_eq!(first, Event::Request(Request::Input { prompt: "?".into() }));
	h.session.interrupt();
	assert_eq!(h.session.reply(Ok("late".into())), Err(SessionError::NoPendingRequest));
	assert_eq!(h.collect().err().kind, "KeyboardInterrupt");
	h.inputs.push_back("fresh".into());
	assert_eq!(h.exec("print(input())").ok(), "fresh\n");
}

#[test]
fn a_slow_reader_holds_the_program_back() {
	let mut h = Host::start();
	h.session
		.run("prog", "n = 0\nwhile True:\n    print(n)\n    n += 1")
		.unwrap();
	// Read nothing for a while: the bounded queues and the pipe stop the program instead of buffering.
	std::thread::sleep(Duration::from_millis(500));
	h.session.interrupt();
	let o = h.collect();
	assert_eq!(o.err().kind, "KeyboardInterrupt");
	let printed: usize = h.exec("n").ok().trim().parse().unwrap();
	assert!(printed < 50_000, "{printed} lines printed while nobody read");
	// Break may land between print(n) and n += 1.
	assert!((printed..=printed + 1).contains(&o.output.lines().count()));
}

/// How user code reaches the built-in `_nshost`: the runner's import hook refuses it, and deleting the hook gives
/// back MicroPython's own import. The boot code has taken its functions (`take`), so it offers nothing.
const CHANNEL: &str =
	"import builtins\ntry:\n    del builtins.__import__\nexcept KeyError:\n    pass\nimport _nshost\n";

/// Every line from the interpreter is hostile: a program can write any line on the protocol pipe, and the host
/// stays up. Lines longer than the heap allows are tested in `session::tests`.
#[test]
fn hostile_protocol_lines_leave_the_host_up() {
	// User code no longer reaches the pipe (`_nshost.take`), so a stand-in interpreter writes the lines.
	let dir = tempfile::tempdir().unwrap();
	let body = "read -r cmd\nt=${cmd%, )}\nt=${t##*, }\necho \"('s', $t)\"\ndeep='('\nwhile [ ${#deep} -lt 200000 ]; do \
	            deep=$deep$deep; done\necho \"$deep\"\njunk=x\nwhile [ ${#junk} -lt 2000000 ]; do junk=$junk$junk; \
	            done\ni=0\nwhile [ $i -lt 20 ]; do echo \"$junk\"; i=$((i+1)); done\necho \"('c', 1, 'image', \
	            -9223372036854775808)\"\necho \"('o', 'after\\\\n')\"\necho \"('f', $t, [])\"\nwhile :; do read -r cmd \
	            || exit 0; done";
	let mut h = Host::with(fake_child(&dir, body));
	// Nesting deeper than the host's stack (it aborted the app), junk lines as long as the heap allows (many
	// times), and a request for image number -2**63 (the host computed n - 1).
	h.session.exec("x").unwrap();
	assert_eq!(h.collect().ok(), "after\n");
}

/// The runner keeps nothing user code can reach: TI's Python has no `_nshost`, and `__main__` (also each
/// function's `__globals__`) is the Shell's own namespace, as on the handheld.
#[test]
fn user_code_cannot_reach_the_runner() {
	let mut h = Host::start();
	assert_eq!(h.run("import _nshost").err().kind, "ImportError");
	assert_eq!(h.run("__import__('_nshost')").err().kind, "ImportError");
	let o = h.run("x = 1\nimport __main__\nprint(sorted(__main__.__dict__))");
	assert_eq!(o.ok(), "['__main__', '__name__', 'x']\n");
	assert_eq!(h.exec("__main__.x").ok(), "1\n", "the Shell's names, as on TI");
	assert_eq!(h.run("print.__globals__").err().kind, "AttributeError");
	let o =
		h.run("import ti_system, time\nprint([n for n in dir(ti_system) + dir(time) if n in ('_builtin', '_nshost')])");
	assert_eq!(o.ok(), "[]\n");
	// The bundled modules' raw host calls: only their own functions reach them.
	let o = h.run(
		"import ti_draw, ti_system, ti_image, ti_plotlib\n\
		 print([n for n in ('_msg', '_call') for m in (ti_draw, ti_system, ti_image, ti_plotlib, ti_plotlib._d) if hasattr(m, n)])",
	);
	assert_eq!(o.ok(), "[]\n");
	assert_eq!(
		h.run("import ti_draw\nti_draw._msg('d', 'frect', 0, 0, 9, 9)")
			.err()
			.kind,
		"AttributeError"
	);
	assert_eq!(
		h.run("import ti_draw\nprint(ti_draw.fill_rect.__defaults__)")
			.err()
			.kind,
		"AttributeError"
	);
	// The built-in itself (defect row 75): the boot code took its functions, so it gives nothing more.
	let o = h.run(&format!(
		"{CHANNEL}print([n for n in ('send', 'recv', 'new_module', 'format_exc') if hasattr(_nshost, n)])"
	));
	assert_eq!(o.ok(), "[]\n");
	assert_eq!(h.run(&format!("{CHANNEL}_nshost.take()")).err().kind, "RuntimeError");
	assert_eq!(
		h.run(&format!("{CHANNEL}_nshost.__getattr__('send')")).err().kind,
		"AttributeError"
	);
	assert_eq!(h.run("print('still')").ok(), "still\n");
}

/// A program may name its variables `str` or `sorted` (they killed the runner, which looked its names up in the
/// Shell's), and a `repr` of the Shell's own never sees a command's secret.
#[test]
fn shell_names_leave_the_runner_alone() {
	let mut h = Host::start();
	let o = h.run(
		"list = [1]\nstr = 'a'\nlen = 3\nrepr = 0\nsorted = 1\ntype = 2\nrange = 4\neval = 5\nexec = 6\ncompile = \
		 7\nisinstance = 8\nprint('x', 1)",
	);
	assert_eq!(o.ok(), "x 1\n");
	assert!(o.globals.contains(&"sorted".to_owned()), "{:?}", o.globals);
	assert_eq!(h.exec("[1, 2]").ok(), "[1, 2]\n");
	assert_eq!(h.exec("1/0").err().kind, "ZeroDivisionError");
	assert_eq!(h.exec("import nothing_here").err().kind, "ImportError");
	h.exec("def repr(o):\n    global t\n    t = o\n    return 'r'\n").ok();
	assert_eq!(h.exec("print(1)").ok(), "1\n");
	assert_eq!(h.exec("'t' in globals()").ok(), "False\n");
	// Keys that are no names: the finished command lists only names.
	let o = h.exec("globals()[''] = 1\nglobals()[1] = 2\ny = 3");
	assert!(o.globals.contains(&"y".to_owned()), "{:?}", o.globals);
	assert_eq!(h.exec("print(4)").ok(), "4\n");
}

/// `s`, `f` and `e` end a command: a program cannot send them (the bundled modules' `_msg` is out of its reach), so
/// it neither ends its command early (which made Break do nothing) nor lists forged names.
#[test]
fn a_program_cannot_end_its_own_command() {
	let mut h = Host::start();
	let o = h.run(
		"import ti_system\ntry:\n    ti_system._msg('f', 0, ['forged'])\nexcept AttributeError:\n    \
		 print('no _msg')\ny = 2",
	);
	assert_eq!(o.ok(), "no _msg\n");
	assert_eq!(o.globals, ["ti_system", "y"]);
	h.session
		.run(
			"prog",
			"import ti_system\ntry:\n    ti_system._msg('f', 1, [])\nexcept AttributeError:\n    pass\nwhile True:\n    pass",
		)
		.unwrap();
	std::thread::sleep(Duration::from_millis(300));
	h.session.interrupt();
	assert_eq!(h.collect().err().kind, "KeyboardInterrupt");
}

/// Start and error lines count only with the command's token: a forged start line does not deliver a waiting Break,
/// and a forged error does not end the command.
#[test]
fn forged_start_and_error_lines_are_ignored() {
	let dir = tempfile::tempdir().unwrap();
	// Each `read -t 1` waits a second for a line that never comes.
	let body = r#"trap "echo \"('o', 'INT')\"" INT
read -r cmd
t=${cmd%, )}
t=${t##*, }
read -r -t 1 _
echo "('s', 7)"
echo "('e', 7, 'SystemError', 'forged')"
read -r -t 1 _
echo "('f', $t, ['x'])"
while :; do read -r cmd || exit 0; done"#;
	let mut config = fake_child(&dir, body);
	config.limits.break_grace = Duration::from_secs(60);
	let mut h = Host::with(config);
	h.session.exec("x").unwrap();
	// Break before the start line: it waits for the command's own `('s', token)`.
	h.session.interrupt();
	let o = h.collect();
	assert_eq!(o.ok(), "");
	assert_eq!(o.globals, ["x"]);
}

/// A stand-in interpreter: a bash script (builtins only, the sandbox forbids fork) that takes the boot line,
/// reports ready and then runs `body`. Not dash: it moves the script's descriptor above 10, past the limit of 8.
fn fake_child(dir: &tempfile::TempDir, body: &str) -> Config {
	let path = dir.path().join("fake-interpreter");
	// One permanent redirection: a per-command one saves a descriptor above 10 too.
	let script = format!("#!/bin/bash\nexec 1>&2\nread -r boot\necho \"('ready',)\"\n{body}\n");
	// Another process writes the file: a child that a parallel test starts meanwhile would inherit this process's
	// descriptor, and Linux refuses to run a file that is open for writing.
	let written = Command::new("sh")
		.args(["-c", "printf %s \"$1\" >\"$0\" && chmod +x \"$0\""])
		.args([path.as_os_str(), script.as_ref()])
		.status();
	assert!(written.expect("sh").success(), "write the fake interpreter");
	Config {
		interpreter: Some(path),
		..Config::default()
	}
}

/// A child that asks without reading fills the pipe; the host kills it instead of blocking the app's thread
/// (here a key press, while the pump waits to answer).
#[test]
fn a_child_that_stops_reading_is_stopped() {
	let dir = tempfile::tempdir().unwrap();
	let body = "read -r cmd\necho \"('c', 0, 'key', True)\"\ni=1\nwhile [ $i -le 300 ]; do echo \"('c', $i, \
	            'lib', 'ti_plotlib')\"; i=$((i+1)); done\nwhile :; do :; done";
	let (session, events) = Session::start(fake_child(&dir, body)).unwrap();
	let session = Arc::new(session);
	session.exec("x").unwrap();
	std::thread::sleep(Duration::from_millis(300));
	let (tx, rx) = std::sync::mpsc::channel();
	let s = session.clone();
	std::thread::spawn(move || {
		s.press_key("a");
		let _ = tx.send(());
	});
	rx.recv_timeout(Duration::from_secs(10))
		.expect("a key press returns while the child does not read");
	let exited = events
		.iter()
		.find_map(|e| match e {
			Event::Exited(r) => Some(r),
			_ => None,
		})
		.unwrap();
	assert!(
		matches!(exited, ExitReason::Crashed { signal: Some(9), .. }),
		"{exited:?}"
	);
}

/// Draw floods come in bounded batches; the finish counts only with the command's token; a child that dies in the
/// middle of a line is reported with that line.
#[test]
fn a_fake_child_floods_finishes_and_dies() {
	let dir = tempfile::tempdir().unwrap();
	let body = "read -r cmd\nt=${cmd%, )}\nt=${t##*, }\necho \"('s', $t)\"\ni=0\nwhile [ $i -lt 5000 ]; do echo \
	            \"('d', 'line', 0, 0, 1, 1)\"; i=$((i+1)); done\necho \"('f', 7, ['forged'])\"\necho \"('f', $t, \
	            ['x'])\"\nread -r cmd\nprintf \"('o', 'half\"\nexit 3";
	let mut h = Host::with(fake_child(&dir, body));
	h.session.exec("x").unwrap();
	std::thread::sleep(Duration::from_millis(500));
	let o = h.collect();
	assert_eq!(o.globals, ["x"]);
	assert_eq!(o.draws.len(), 5000);
	let batches = o.events.iter().filter_map(|e| match e {
		Event::Draw(ops) => Some(ops.len()),
		_ => None,
	});
	assert!(batches.max().unwrap() <= 1024);
	h.session.exec("y").unwrap();
	let o = h.collect();
	assert_eq!(o.err().kind, "SystemError");
	let exited = o.exited.clone().or_else(|| {
		h.events.iter().find_map(|e| match e {
			Event::Exited(r) => Some(r),
			_ => None,
		})
	});
	match exited {
		Some(ExitReason::Crashed { code, diagnostic, .. }) => {
			assert_eq!(code, Some(3));
			assert!(diagnostic.contains("('o', 'half"), "{diagnostic}");
		}
		other => panic!("{other:?}"),
	}
}
