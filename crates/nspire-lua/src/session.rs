//! The app side: one confined host per running script.

use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use rustix::time::{ClockId, clock_gettime};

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
	/// Anything else it asks of the app: a name and its arguments, as `protocol` lists them.
	Call(Vec<String>),
}

/// A script and the page it runs on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Start<'a> {
	/// The script.
	pub source: &'a str,
	/// Page width in pixels.
	pub width: u32,
	/// Page height in pixels.
	pub height: u32,
	/// The API level of a script that names none; empty: the newest.
	pub api: &'a str,
	/// The page shows as on the handheld.
	pub handheld: bool,
	/// What `on.save` gave when the document was saved (Lua text), or nothing.
	pub state: &'a str,
	/// The images of `_R.IMG`: name, width and height. `gc:drawImage` names the first one -1, the next -2.
	pub images: &'a [(String, u32, u32)],
}

/// A request to the script.
#[derive(Clone, Copy, Debug)]
pub enum Request<'a> {
	/// Runs the script, then `on.construction`, `on.restore`, `on.resize`, `on.getFocus` and `on.activate`.
	Start(Start<'a>),
	/// `on.paint` on a page of this size.
	Paint {
		/// Page width in pixels.
		width: u32,
		/// Page height in pixels.
		height: u32,
	},
	/// Another `on.NAME` handler: `timer`, `charIn` (the character), `enterKey`, `arrowKey` (`up`, `down`, `left`,
	/// `right`), `mouseMove` (x, y), `resize` (w, h), `varChange` (names), `menu` (the item's number), ….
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

/// What the script does or needs while it handles a request, in order.
#[derive(Debug)]
pub enum Step<'a> {
	/// Something it did; the answer is not used.
	Event(Event),
	/// A question (`measure`, …) and its arguments: the script waits for the answer's fields.
	Ask(&'a [String]),
}

enum Line {
	Op(DrawOp),
	Event(Event),
	Ask(Vec<String>),
	Done,
	/// Break, or the host ended.
	End,
}

/// Ends a running request from another thread: [`Session::request_with`] kills the host and returns
/// [`RunError::Stopped`].
#[derive(Clone)]
pub struct Breaker(Sender<Line>);

impl Breaker {
	/// Break.
	pub fn trigger(&self) {
		let _ = self.0.send(Line::End);
	}
}

/// One running script in a confined `nspire-lua-host`.
pub struct Session {
	child: Child,
	stdin: Option<ChildStdin>,
	lines: Receiver<Line>,
	breaker: Breaker,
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
		let breaker = Breaker(tx.clone());
		std::thread::spawn(move || {
			for line in BufReader::new(stdout).lines() {
				let Ok(line) = line else { break };
				let f = protocol::fields(&line);
				let parsed = match f.first().map(String::as_str) {
					Some("op") => DrawOp::decode(&f[1..]).map(Line::Op),
					Some("call") => Some(Line::Event(Event::Call(f[1..].to_vec()))),
					Some("print") => Some(Line::Event(Event::Print(f.get(1).cloned().unwrap_or_default()))),
					Some("error") => Some(Line::Event(Event::Error(f.get(1).cloned().unwrap_or_default()))),
					Some("timer") => {
						let ms = f.get(1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
						Some(Line::Event(Event::Timer((ms > 0).then(|| Duration::from_millis(ms)))))
					}
					Some("invalidate") => Some(Line::Event(Event::Invalidate)),
					Some("ask") => Some(Line::Ask(f[1..].to_vec())),
					Some("done") => Some(Line::Done),
					_ => None,
				};
				if let Some(p) = parsed
					&& tx.send(p).is_err()
				{
					break;
				}
			}
			let _ = tx.send(Line::End);
		});
		Ok(Session {
			child: s.child,
			stdin,
			lines: rx,
			breaker,
			_dir: s.dir,
			report: s.report,
		})
	}

	/// Ends a request that runs, from another thread.
	pub fn breaker(&self) -> Breaker {
		self.breaker.clone()
	}

	/// Sends `req` and waits for its reply; a script that takes longer than `budget` is killed (Break). Its questions
	/// get empty answers.
	pub fn request(&mut self, req: Request, budget: Duration) -> Result<Reply, RunError> {
		let mut events = Vec::new();
		let ops = self.request_with(req, budget, &mut |step| {
			if let Step::Event(e) = step {
				events.push(e);
			}
			Some(Vec::new())
		})?;
		Ok(Reply { ops, events })
	}

	/// Sends `req` and hands its events and questions to `step` as they come; `None` from it stops the script.
	/// `budget` is processor time, so that a busy machine stops no script early. The time `step` takes to answer is
	/// not the script's, except the work to measure text. Returns the drawing calls.
	pub fn request_with(
		&mut self,
		req: Request,
		budget: Duration,
		step: &mut dyn FnMut(Step) -> Option<Vec<String>>,
	) -> Result<Vec<DrawOp>, RunError> {
		let pid = self.child.id();
		sandbox::renew(pid, budget);
		let before = sandbox::cpu_time(pid);
		let mut measured = Duration::ZERO;
		self.write(&match req {
			Request::Start(s) => {
				let mut parts = vec![
					"start".to_owned(),
					s.width.to_string(),
					s.height.to_string(),
					s.api.to_owned(),
					u8::from(s.handheld).to_string(),
					s.state.to_owned(),
					s.source.to_owned(),
				];
				for (name, w, h) in s.images {
					parts.extend([name.clone(), w.to_string(), h.to_string()]);
				}
				protocol::line(&parts)
			}
			Request::Paint { width, height } => protocol::line(&["paint", &width.to_string(), &height.to_string()]),
			Request::Handler { name, args } => {
				let mut parts = vec!["ev", name];
				parts.extend(args.iter().map(String::as_str));
				protocol::line(&parts)
			}
		})?;
		let mut end = Instant::now() + budget;
		let mut ops = Vec::new();
		loop {
			match self.lines.recv_timeout(end.saturating_duration_since(Instant::now())) {
				Ok(Line::Op(op)) => ops.push(op),
				Ok(Line::Event(e)) => {
					step(Step::Event(e));
				}
				Ok(Line::Ask(q)) => {
					let (t0, cpu) = (Instant::now(), clock_gettime(ClockId::ThreadCPUTime));
					let Some(answer) = step(Step::Ask(&q)) else {
						self.kill();
						return Err(RunError::Stopped);
					};
					let mut parts = vec!["answer".to_owned()];
					parts.extend(answer);
					self.write(&protocol::line(&parts))?;
					if q.first().is_some_and(|name| name == "measure") {
						let work = clock_gettime(ClockId::ThreadCPUTime) - cpu;
						measured += Duration::try_from(work).unwrap_or_default();
					} else {
						end += t0.elapsed();
					}
				}
				Ok(Line::Done) => return Ok(ops),
				Ok(Line::End) | Err(RecvTimeoutError::Disconnected) => {
					self.kill();
					return Err(RunError::Stopped);
				}
				Err(RecvTimeoutError::Timeout) => {
					let used = before
						.zip(sandbox::cpu_time(pid))
						.map(|(before, now)| now - before + measured);
					if let Some(left) = used.and_then(|used| budget.checked_sub(used)) {
						end = Instant::now() + left.max(Duration::from_millis(10));
						continue;
					}
					self.kill();
					return Err(RunError::TooLong);
				}
			}
		}
	}

	fn write(&mut self, line: &str) -> Result<(), RunError> {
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
			})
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
