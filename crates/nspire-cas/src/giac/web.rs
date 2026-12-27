//! Giac on a web page: its own WebAssembly module next to this one, asked through a function that the page sets. A
//! request blocks until its reply. Giac looks at the clock itself; Break is the page's, which ends the worker with both
//! modules.
//!
//! In place of the end of a process, the page puts the memory of Giac back as it was with the prelude: after a crash,
//! and when asked to with [`RESTART`].

use super::process::{Failure, PRELUDE, Reply, escaped_error, parse_reply};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

static ASK: OnceLock<fn(&str) -> String> = OnceLock::new();

/// Sets the function that evaluates one line of Giac code: the lines that it printed, then the answer in the last.
pub fn set_giac(ask: fn(&str) -> String) {
	let _ = ASK.set(ask);
}

/// The Giac of the page in TI mode with the prelude loaded.
pub(crate) struct GiacProcess {
	ask: fn(&str) -> String,
	next_id: u64,
	/// The time limit that Giac has now.
	limit: Duration,
}

/// How many of Giac's own checks for Break share one look at the clock.
const CHECKS: &str = "ckevery 100";
/// The line that puts Giac back to its start, and the page's answer to one that ended it.
const RESTART: &str = "restart";
const DIED: &str = "died";

impl GiacProcess {
	pub(crate) fn spawn(_: &Path, timeout: Duration, brk: &AtomicBool) -> Result<Self, Failure> {
		let Some(ask) = ASK.get().copied() else {
			return Err(Failure::Spawn("no engine on this page".into()));
		};
		let mut process = GiacProcess {
			ask,
			next_id: 1,
			limit: Duration::ZERO,
		};
		if process.request("1", timeout, brk) != Ok(Reply::Ok("1".into())) {
			ask(CHECKS);
			for line in PRELUDE.lines() {
				ask(line);
			}
			match process.request("1", timeout, brk)? {
				Reply::Ok(t) if t == "1" => {}
				other => return Err(Failure::Spawn(format!("unexpected handshake reply {other:?}"))),
			}
		}
		Ok(process)
	}

	/// As the request to the child process: `ev__` prints a long reply and answers with its length.
	pub(crate) fn request(&mut self, code: &str, timeout: Duration, _: &AtomicBool) -> Result<Reply, Failure> {
		if code.contains(['\n', '\r', '\\']) {
			return Err(Failure::Protocol("line break or backslash in engine code".into()));
		}
		if self.limit != timeout {
			self.limit = timeout;
			(self.ask)(&format!("timeout {}", timeout.as_secs_f64()));
		}
		let id = self.next_id;
		self.next_id += 1;
		let out = (self.ask)(&format!("ev__({id},\"{}\")", code.replace('"', "\"\"")));
		if out == DIED {
			return Err(Failure::Died);
		}
		let tag = format!("@{id} ");
		let lines: Vec<String> = out.lines().map(|l| l.trim_end().to_owned()).collect();
		let answer = lines.last().map_or("", |l| l.trim_matches('"'));
		let reply = match answer.strip_prefix(&tag) {
			Some(rest) => match rest.strip_prefix('L').and_then(|n| n.parse::<usize>().ok()) {
				Some(length) => lines
					.iter()
					.find(|l| l.len() == length && l.starts_with(&tag))
					.map_or_else(
						|| Err(Failure::Protocol("no long reply".into())),
						|l| parse_reply(&l[tag.len()..]),
					),
				None => parse_reply(rest),
			},
			// `caseval` puts a mark before an error that `ev__` did not catch.
			None => Ok(Reply::Err(match out.split_once("GIAC_ERROR: ") {
				Some((_, m)) => m.rsplit(" Error: ").next().unwrap_or(m).trim().to_owned(),
				None => escaped_error(&lines),
			})),
		};
		match reply {
			Ok(Reply::Err(m)) if m.to_lowercase().contains("user interrupt") => {
				(self.ask)(RESTART);
				Err(Failure::Timeout)
			}
			reply => reply,
		}
	}

	/// The module lives as long as the page: see [`super::process`]'s for what wears a process.
	pub(crate) fn worn(&mut self, _: &AtomicBool) -> bool {
		false
	}
}
