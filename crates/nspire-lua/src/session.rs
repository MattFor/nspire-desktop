//! The app side: one confined host per running script.

use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use crate::protocol::{self, DrawOp};
use crate::sandbox::{self, SandboxReport};

/// What the script did while it handled a request.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// `print`.
	Print(String),
	/// A Lua error, with `script:LINE:` in front.
	Error(String),
	/// `timer.start` (the period) or `timer.stop` (`None`).
	Timer(Option<Duration>),
	/// `platform.window:invalidate()`.
	Invalidate,
}

/// A request to the script.
#[derive(Clone, Copy, Debug)]
pub enum Request<'a> {
	/// Runs the script, then `on.construction`, `on.resize` and `on.activate`.
	Start {
		/// The script.
		source: &'a str,
		/// Page width in pixels.
		width: u32,
		/// Page height in pixels.
		height: u32,
	},
	/// `on.paint` on a page of this size.
	Paint {
		/// Page width in pixels.
		width: u32,
		/// Page height in pixels.
		height: u32,
	},
	/// Another `on.NAME` handler: `timer`, `charIn` (the character), `enterKey`, `escapeKey`, `tabKey`,
	/// `arrowKey` (`up`, `down`, `left`, `right`), `mouseDown`/`mouseUp`/`mouseMove` (x, y), `resize` (w, h).
	Handler {
		/// The handler name.
		name: &'a str,
		/// Its arguments.
		args: &'a [String],
	},
}

/// What a request produced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
	/// Drawing calls (only from `Paint`).
	pub ops: Vec<DrawOp>,
	/// Everything else, in order.
	pub events: Vec<Event>,
}

/// Why a request has no reply.
#[derive(Debug)]
pub enum RunError {
	/// The script did not answer within the time given; the host was killed.
	TooLong,
	/// The host is not running (killed, crashed or out of memory).
	Stopped,
	/// Writing to the host failed.
	Io(io::Error),
}

impl std::fmt::Display for RunError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			RunError::TooLong => f.write_str("The script ran too long and was stopped."),
			RunError::Stopped => f.write_str("The script stopped."),
			RunError::Io(e) => write!(f, "The script could not be reached: {e}"),
		}
	}
}

impl std::error::Error for RunError {}

enum Line {
	Op(DrawOp),
	Event(Event),
	Done,
}

/// One running script in a confined `nspire-lua-host`.
pub struct Session {
	child: Child,
	stdin: Option<ChildStdin>,
	lines: Receiver<Line>,
	_dir: tempfile::TempDir,
	/// The confinement the host got.
	pub report: SandboxReport,
}

impl Session {
	/// Starts the host at `host`; no script runs yet.
	pub fn start(host: &Path) -> io::Result<Session> {
		let mut s = sandbox::spawn(host, crate::host::MEMORY)?;
		let stdout = s.child.stdout.take().ok_or_else(|| io::Error::other("no stdout"))?;
		let stdin = s.child.stdin.take();
		let (tx, rx) = channel();
		std::thread::spawn(move || {
			for line in BufReader::new(stdout).lines() {
				let Ok(line) = line else { break };
				let f = protocol::fields(&line);
				let parsed = match f.first().map(String::as_str) {
					Some("op") => DrawOp::decode(&f[1..]).map(Line::Op),
					Some("print") => Some(Line::Event(Event::Print(f.get(1).cloned().unwrap_or_default()))),
					Some("error") => Some(Line::Event(Event::Error(f.get(1).cloned().unwrap_or_default()))),
					Some("timer") => {
						let ms = f.get(1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
						Some(Line::Event(Event::Timer((ms > 0).then(|| Duration::from_millis(ms)))))
					}
					Some("invalidate") => Some(Line::Event(Event::Invalidate)),
					Some("done") => Some(Line::Done),
					_ => None,
				};
				if let Some(p) = parsed
					&& tx.send(p).is_err()
				{
					break;
				}
			}
		});
		Ok(Session {
			child: s.child,
			stdin,
			lines: rx,
			_dir: s.dir,
			report: s.report,
		})
	}

	/// Sends `req` and waits for its reply; a script that takes longer than `budget` is killed (Break).
	pub fn request(&mut self, req: Request, budget: Duration) -> Result<Reply, RunError> {
		let line = match req {
			Request::Start { source, width, height } => {
				protocol::line(&["start", &width.to_string(), &height.to_string(), source])
			}
			Request::Paint { width, height } => protocol::line(&["paint", &width.to_string(), &height.to_string()]),
			Request::Handler { name, args } => {
				let mut parts = vec!["ev", name];
				parts.extend(args.iter().map(String::as_str));
				protocol::line(&parts)
			}
		};
		let stdin = self.stdin.as_mut().ok_or(RunError::Stopped)?;
		stdin
			.write_all(line.as_bytes())
			.and_then(|()| stdin.flush())
			.map_err(|e| {
				if e.kind() == io::ErrorKind::BrokenPipe {
					RunError::Stopped
				} else {
					RunError::Io(e)
				}
			})?;
		let end = Instant::now() + budget;
		let mut reply = Reply::default();
		loop {
			match self.lines.recv_timeout(end.saturating_duration_since(Instant::now())) {
				Ok(Line::Op(op)) => reply.ops.push(op),
				Ok(Line::Event(e)) => reply.events.push(e),
				Ok(Line::Done) => return Ok(reply),
				Err(RecvTimeoutError::Timeout) => {
					self.kill();
					return Err(RunError::TooLong);
				}
				Err(RecvTimeoutError::Disconnected) => {
					self.kill();
					return Err(RunError::Stopped);
				}
			}
		}
	}

	/// Stops the script at once (Break).
	pub fn kill(&mut self) {
		self.stdin = None;
		let _ = self.child.kill();
		let _ = self.child.wait();
	}

	/// Whether the host still runs.
	pub fn running(&mut self) -> bool {
		self.stdin.is_some() && matches!(self.child.try_wait(), Ok(None))
	}
}

impl Drop for Session {
	fn drop(&mut self) {
		self.kill();
	}
}
