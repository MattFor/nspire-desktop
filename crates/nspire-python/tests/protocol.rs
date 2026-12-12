//! The host protocol: ordering, large and binary-unsafe data, crashes and misuse of the session API.

mod common;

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

/// Every line from the interpreter is hostile. User code reaches `_nshost` (`import _nshost`, `import __main__`,
/// `print.__globals__`), so a program can write any line on the protocol pipe; the host stays up. Lines longer than
/// the heap allows are tested in `session::tests`.
#[test]
fn hostile_protocol_lines_leave_the_host_up() {
	let mut h = Host::start();
	// Nesting deeper than the host's stack (it aborted the app).
	assert_eq!(
		h.run("import _nshost\n_nshost.send('(' * 200000)\nprint('after')").ok(),
		"after\n"
	);
	// Junk lines as long as the heap allows, many times.
	let o = h.run("import _nshost\nfor i in range(20):\n  _nshost.send('x' * 2000000)\nprint('after')");
	assert_eq!(o.ok(), "after\n");
	// A request for image number -2**63 (the host computed n - 1).
	let o = h.run("import _nshost\n_nshost.send(repr(('c', 1, 'image', -2**63)))\nprint('after')");
	assert_eq!(o.ok(), "after\n");
	assert_eq!(h.run("print('still')").ok(), "still\n");
}
