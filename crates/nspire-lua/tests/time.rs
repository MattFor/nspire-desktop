//! A script has its time in processor time. Alone in this file: the test finds the host as its only child process.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use nspire_lua::{Event, Request, RunError, Session, Start, Step};

#[test]
fn a_busy_machine_stops_no_script_early_and_measuring_counts() {
	let mut s = Session::start(Path::new(env!("CARGO_BIN_EXE_nspire-lua-host"))).expect("host starts");
	let me = std::process::id().to_string();
	let parent = |pid: &str| {
		let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
		Some(stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.to_owned())
	};
	let pid = std::fs::read_dir("/proc")
		.unwrap()
		.flatten()
		.map(|e| e.file_name().to_string_lossy().into_owned())
		.find(|pid| parent(pid).as_ref() == Some(&me))
		.expect("the host");
	let signal = move |name: &str| {
		assert!(
			Command::new("kill")
				.args([name, pid.as_str()])
				.status()
				.unwrap()
				.success()
		)
	};
	let start = |source| {
		Request::Start(Start {
			source,
			width: 318,
			height: 212,
			..Start::default()
		})
	};

	// The machine has no processor for the host for three times its budget.
	signal("-STOP");
	let later = std::thread::spawn(move || {
		std::thread::sleep(Duration::from_millis(1500));
		signal("-CONT");
	});
	let reply = s.request(start("print(1 + 1)"), Duration::from_millis(500));
	later.join().unwrap();
	assert_eq!(reply.expect("the script ends").events, [Event::Print("2".into())]);

	// The app does the work here, and it counts.
	let mut asked = 0;
	let reply = s.request_with(
		start("platform.withGC(function(gc) while true do gc:getStringWidth('a') end end)"),
		Duration::from_millis(500),
		&mut |step| {
			if let Step::Ask(_) = step {
				let t = Instant::now();
				while t.elapsed() < Duration::from_millis(10) {}
				asked += 1;
			}
			(asked < 5000).then(|| vec!["8".into(), "16".into()])
		},
	);
	assert!(matches!(reply, Err(RunError::TooLong)), "{reply:?} after {asked}");
}
