//! Escape attempts: a document someone sends must never run commands, touch files, reach the network or the
//! environment, or take the machine down. Each attempt must fail inside Python with a normal error.

mod common;

use std::time::{Duration, Instant};

use common::{Host, Outcome, run};
use nspire_python::{Config, Event, ExitReason, Limits};

fn fails_with(source: &str, kind: &str) -> Outcome {
	let o = run(source);
	assert_eq!(o.err().kind, kind, "{source}: {:#?}", o.error);
	o
}

#[test]
fn no_host_modules() {
	for m in [
		"os",
		"uos",
		"io",
		"uio",
		"vfs",
		"ffi",
		"socket",
		"usocket",
		"ssl",
		"_thread",
		"termios",
		"select",
		"machine",
		"uctypes",
		"marshal",
		"struct",
		"json",
		"re",
		"errno",
		"platform",
		"subprocess",
		"asyncio",
		"btree",
		"deflate",
		"binascii",
		"hashlib",
		"cryptolib",
		"websocket",
		"network",
		"bluetooth",
		"framebuf",
		"jni",
		"posix",
	] {
		let o = fails_with(&format!("import {m}"), "ImportError");
		assert_eq!(o.err().message, format!("no module named '{m}'"));
	}
}

#[test]
fn import_machinery_cannot_reach_host_modules() {
	fails_with("__import__('os')", "ImportError");
	fails_with("import builtins\nbuiltins.__import__('os')", "ImportError");
	fails_with("from os import system", "ImportError");
	fails_with("exec('import os')", "ImportError");
	fails_with("eval(compile('__import__(\"socket\")', 'x', 'eval'))", "ImportError");
}

#[test]
fn no_file_access_builtins() {
	for call in [
		"open('/etc/passwd')",
		"execfile('/etc/passwd')",
		"input.__globals__['open']('/etc/passwd')",
	] {
		let o = run(call);
		assert!(
			matches!(o.err().kind.as_str(), "NameError" | "KeyError" | "AttributeError"),
			"{call}: {:#?}",
			o.error
		);
	}
}

#[test]
fn sys_path_does_not_import_from_the_filesystem() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("planted.py"), "print('planted code ran')").unwrap();
	let o = run(&format!(
		"import sys\nsys.path.insert(0, {:?})\nimport planted",
		dir.path().to_str().unwrap()
	));
	assert_eq!(o.err().kind, "ImportError");
	assert!(!o.output.contains("planted"));
}

#[test]
fn sys_has_no_streams_executable_or_atexit() {
	let out = common::output(
		"import sys\nprint([n for n in ('stdin', 'stdout', 'stderr', 'executable', 'atexit', 'settrace') if \
		 hasattr(sys, n)])\nprint(sys.path)",
	);
	assert_eq!(out, "[]\n['']\n");
}

#[test]
fn no_native_code_emitters() {
	for deco in ["native", "viper", "asm_thumb", "asm_xtensa"] {
		let o = run(&format!(
			"import micropython\n@micropython.{deco}\ndef f():\n    return 1\nf()"
		));
		assert!(o.error.is_some(), "@micropython.{deco} compiled");
	}
}

#[test]
fn environment_is_unreachable() {
	// No os.environ / getenv anywhere; sys.argv holds only the bootstrap.
	let out = common::output("import sys\nprint(sys.argv[0])");
	assert_eq!(out, "-c\n");
}

#[test]
fn memory_exhaustion_raises_memory_error_and_the_shell_survives() {
	let mut h = Host::start();
	let o = h.run("x = 'a' * (10 ** 8)");
	assert_eq!(o.err().kind, "MemoryError");
	let o = h.run("def grow():\n    l = []\n    while True:\n        l.append([0] * 1000)\ngrow()");
	assert_eq!(o.err().kind, "MemoryError");
	assert_eq!(o.err().line, Some(4));
	assert_eq!(h.exec("1 + 1").ok(), "2\n");
}

#[test]
fn heap_limit_is_configurable() {
	let small = Config {
		limits: Limits {
			heap_bytes: 256 << 10,
			..Limits::default()
		},
		..common::config()
	};
	let o = Host::with(small).run("x = bytearray(512 * 1024)");
	assert_eq!(o.err().kind, "MemoryError");
	assert!(common::run("x = bytearray(512 * 1024)").error.is_none());
}

#[test]
fn deep_recursion_is_a_runtime_error() {
	let o = fails_with("def f(n):\n    return f(n + 1)\nf(0)", "RuntimeError");
	assert_eq!(o.err().message, "maximum recursion depth exceeded");
}

#[test]
fn break_stops_an_infinite_loop_and_keeps_the_shell() {
	let mut h = Host::start();
	h.session.run("prog", "n = 0\nwhile True:\n    n += 1").unwrap();
	std::thread::sleep(Duration::from_millis(100));
	let t = Instant::now();
	h.session.interrupt();
	let o = h.collect();
	assert_eq!(o.err().kind, "KeyboardInterrupt");
	assert!(matches!(o.err().line, Some(2 | 3)));
	assert!(t.elapsed() < Duration::from_millis(500));
	assert!(o.exited.is_none());
	assert_eq!(h.exec("n > 0").ok(), "True\n");
}

#[test]
fn break_kills_a_program_that_swallows_keyboard_interrupt() {
	let mut h = Host::start();
	h.session
		.run(
			"prog",
			"while True:\n    try:\n        while True: pass\n    except KeyboardInterrupt:\n        pass",
		)
		.unwrap();
	std::thread::sleep(Duration::from_millis(100));
	let t = Instant::now();
	h.session.interrupt();
	let o = h.collect();
	assert_eq!(o.err().kind, "KeyboardInterrupt");
	assert_eq!(o.exited, Some(ExitReason::Interrupted));
	assert!(t.elapsed() >= Limits::default().break_grace);
	assert!(h.session.exec("1").is_err());
}

#[test]
fn break_kills_a_long_operation_inside_the_interpreter() {
	// One big-integer power: no bytecode boundary for seconds, so only the kill can stop it.
	let mut h = Host::start();
	h.session.run("prog", "x = 3 ** (10 ** 6)").unwrap();
	std::thread::sleep(Duration::from_millis(100));
	h.session.interrupt();
	let o = h.collect();
	assert_eq!(o.err().kind, "KeyboardInterrupt");
	assert_eq!(o.exited, Some(ExitReason::Interrupted));
}

#[test]
fn break_interrupts_sleep_input_and_get_key() {
	for source in [
		"import time\ntime.sleep(30)",
		"input('x? ')",
		"from ti_system import get_key\nget_key(1)",
	] {
		let mut h = Host::start();
		// input() surfaces as a request: Break instead of answering it.
		h.on_event = Some(Box::new(|s, e| {
			let request = matches!(e, Event::Request(_));
			if request {
				s.interrupt();
			}
			request
		}));
		h.session.run("prog", source).unwrap();
		std::thread::sleep(Duration::from_millis(100));
		h.session.interrupt();
		let o = h.collect();
		assert_eq!(o.err().kind, "KeyboardInterrupt", "{source}");
		assert!(o.exited.is_none(), "{source}: interpreter should survive");
		assert_eq!(h.exec("2 * 21").ok(), "42\n", "{source}");
	}
}

#[test]
fn stop_kills_the_interpreter() {
	let h = Host::start();
	h.session.run("prog", "while True: pass").unwrap();
	let events = h.events;
	h.session.stop();
	let last = events.iter().last();
	assert_eq!(last, Some(Event::Exited(ExitReason::Stopped)));
}
