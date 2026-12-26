//! A running interpreter: the Shell state of one problem, driven over the host protocol.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, Signal, kill_process};

use crate::canvas::{DrawOp, encode_hex};
use crate::protocol::{self, literal, tuple};
use crate::sandbox::{self, SandboxReport};
use crate::{Config, Value};

const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_QUEUED_KEYS: usize = 64;
/// Bounded queues: an app that reads slower than a program prints holds the program back (the pipes fill up)
/// instead of buffering without limit.
const QUEUE: usize = 64;
/// The longest line the interpreter can mean: its heap is 4 MiB. User code can write any bytes on the channel, so
/// a longer line is dropped unread instead of held.
const MAX_LINE: u64 = 8 << 20;
/// What a crash report keeps of the lines that were no message.
const MAX_DIAGNOSTIC: usize = 64 << 10;
/// Most drawing operations in one [`Event::Draw`]: a program that draws without pause still gives the app
/// bounded batches.
const MAX_BATCH: usize = 1024;
/// How long the host waits for the interpreter to read what it writes. The boot code reads whenever the host
/// writes, so a child that stops reading is hostile and is killed: the app's thread must never block on it.
const STALL: Duration = Duration::from_secs(3);
const BOOTSTRAP: &str = "import _nshost\n_t=_nshost.take()\nexec(compile(eval(_t[1]()),'<boot>','exec'))";

/// Python modules bundled with the runner, served to `import` by name.
const LIB: &[(&str, &str)] = &[
	("ti_system", include_str!("../python/ti_system.py")),
	("ti_draw", include_str!("../python/ti_draw.py")),
	("ti_image", include_str!("../python/ti_image.py")),
	("ti_plotlib", include_str!("../python/ti_plotlib.py")),
	("ti_hub", include_str!("../python/ti_hub.py")),
	("ti_rover", include_str!("../python/ti_rover.py")),
	("ti_innovator", include_str!("../python/ti_innovator.py")),
	("time", include_str!("../python/time.py")),
];

/// Something the interpreter did. Received from the channel returned by [`Session::start`].
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// Text for the Shell (`print`, the echo of a Shell expression).
	Output(String),
	/// The program waits for the app; answer with [`Session::reply`].
	Request(Request),
	/// Drawing operations for the [`crate::Canvas`], in order.
	Draw(Vec<DrawOp>),
	/// `ti_system.clear_history()`.
	ClearHistory,
	/// The command ([`Session::run`] / [`Session::exec`]) completed; the Shell's global names, for the
	/// Variables menu.
	Finished {
		/// Names of the Shell's globals, sorted, without `_`-prefixed ones.
		globals: Vec<String>,
	},
	/// The command raised an error (including `KeyboardInterrupt` after Break).
	Error(ProgramError),
	/// The interpreter process ended; the session cannot be used any more.
	Exited(ExitReason),
}

/// A request only the app can answer: the Shell's input line or the document's variables.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
	/// `input(prompt)`: reply with [`Value::Str`].
	Input {
		/// Prompt to show in the Shell.
		prompt: String,
	},
	/// `ti_system.recall_value(name)`: reply with a number (or the variable's value).
	Recall {
		/// TI variable name as the program wrote it.
		name: String,
	},
	/// `ti_system.recall_list(name)`: reply with [`Value::List`].
	RecallList {
		/// TI variable name.
		name: String,
	},
	/// `ti_system.store_value(name, value)`: reply with [`Value::None`] once stored.
	Store {
		/// TI variable name.
		name: String,
		/// An int, big int or float.
		value: Value,
	},
	/// `ti_system.store_list(name, values)`: reply with [`Value::None`] once stored.
	StoreList {
		/// TI variable name.
		name: String,
		/// Numbers.
		values: Vec<Value>,
	},
	/// `ti_system.eval_function(name, value)`: evaluate the document's function `name` at `arg`.
	EvalFunction {
		/// TI function name.
		name: String,
		/// The argument, a number.
		arg: Value,
	},
}

/// The Python exception a [`HostError`] raises in the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostErrorKind {
	/// `NameError`: no such variable or function.
	Name,
	/// `ValueError`: the value cannot be used (for example a variable that is not a number).
	Value,
	/// `TypeError`.
	Type,
}

/// A refused [`Request`]: raised in the program as `kind(message)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostError {
	/// Exception class.
	pub kind: HostErrorKind,
	/// Exception message.
	pub message: String,
}

/// A Python error that ended a command, in the form TI's Shell shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramError {
	/// Exception class name, e.g. `NameError`, `SyntaxError`, `KeyboardInterrupt`.
	pub kind: String,
	/// The exception's message (may be empty).
	pub message: String,
	/// Line in the program (or Shell input) where it happened, for *Go to Line*.
	pub line: Option<u32>,
	/// The full traceback text, as printed in the Shell.
	pub traceback: String,
}

/// Why the interpreter process ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExitReason {
	/// [`Session::stop`] or drop.
	Stopped,
	/// Break did not stop the program within the grace period, so it was killed.
	Interrupted,
	/// The interpreter died on its own.
	Crashed {
		/// Exit code, if it exited.
		code: Option<i32>,
		/// Signal number, if it was killed.
		signal: Option<i32>,
		/// Whatever it printed outside the protocol.
		diagnostic: String,
	},
}

/// Starting a session failed.
#[derive(Debug)]
pub enum StartError {
	/// No interpreter binary was configured or found by [`crate::locate_interpreter`].
	InterpreterNotFound,
	/// The process could not be started.
	Spawn(std::io::Error),
	/// The interpreter started but did not complete its boot.
	Boot(String),
}

impl std::fmt::Display for StartError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			// Short lines: the Shell does not wrap. Builders find build.sh and NSPIRE_PYTHON_INTERPRETER in install.md.
			StartError::InterpreterNotFound => write!(
				f,
				"Python needs nspire-micropython.\nIt comes with Nspire Desktop but\nwas not found. Install the app\n\
				 again, or see docs/install.md."
			),
			StartError::Spawn(e) => write!(f, "cannot start the Python interpreter: {e}"),
			StartError::Boot(d) => write!(f, "the Python interpreter failed to start: {d}"),
		}
	}
}

impl std::error::Error for StartError {}

/// A call that does not fit the session's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionError {
	/// A command is still running.
	Busy,
	/// [`Session::reply`] without an outstanding [`Request`] (or after Break abandoned it).
	NoPendingRequest,
	/// The interpreter process has ended.
	Exited,
}

impl std::fmt::Display for SessionError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(match self {
			SessionError::Busy => "a Python command is still running",
			SessionError::NoPendingRequest => "the program is not waiting for a reply",
			SessionError::Exited => "the Python interpreter has stopped",
		})
	}
}

impl std::error::Error for SessionError {}

#[derive(Default)]
struct State {
	busy: bool,
	command: u64,
	/// The current command's secret: only the boot code knows it, so user code cannot forge `s`, `f` or `e`.
	token: i64,
	file: String,
	/// The interpreter reported `('s',)` for the current command: SIGINT now lands inside it.
	running: bool,
	break_for: Option<u64>,
	killed: bool,
	stopping: bool,
	exited: bool,
	pending: Option<i64>,
	key_wait: Option<i64>,
	/// The current command has called `get_key`.
	keys_read: bool,
	keys: VecDeque<String>,
	mouse: Option<(i32, i32)>,
}

struct Shared {
	pid: Pid,
	stdin: Mutex<Option<ChildStdin>>,
	state: Mutex<State>,
	grace: Duration,
}

impl Shared {
	fn state(&self) -> MutexGuard<'_, State> {
		self.state.lock().unwrap_or_else(|e| e.into_inner())
	}

	/// Writes one line; the pipe is non-blocking, so a child that stops reading is killed after `STALL`.
	fn write(&self, line: &str) -> Result<(), SessionError> {
		let mut stdin = self.stdin.lock().unwrap_or_else(|e| e.into_inner());
		let pipe = stdin.as_mut().ok_or(SessionError::Exited)?;
		let mut rest = line.as_bytes();
		while !rest.is_empty() {
			match pipe.write(rest) {
				Ok(n) => rest = &rest[n..],
				Err(e) if e.kind() == ErrorKind::Interrupted => {}
				Err(e) if e.kind() == ErrorKind::WouldBlock => {
					let timeout = Timespec::try_from(STALL).ok();
					let mut fds = [PollFd::new(&*pipe, PollFlags::OUT)];
					if !matches!(poll(&mut fds, timeout.as_ref()), Ok(1..)) {
						self.signal(&self.state(), Signal::KILL);
						stdin.take();
						return Err(SessionError::Exited);
					}
				}
				Err(_) => return Err(SessionError::Exited),
			}
		}
		Ok(())
	}

	fn reply(&self, id: i64, value: Value) {
		// A failed write means the process is gone; the pump reports that.
		let _ = self.write(&tuple(&["r".into(), Value::Int(id), value]));
	}

	/// Signals the child unless it has been reaped (its pid could be reused); call with the state locked.
	fn signal(&self, st: &State, sig: Signal) {
		if !st.exited {
			let _ = kill_process(self.pid, sig);
		}
	}
}

enum Msg {
	Line(String),
	Raw(String),
	Closed,
}

/// One interpreter process holding a Shell's state.
///
/// TI's *Run* starts a fresh interpreter: start a new session per run and call [`Session::run`]; later Shell
/// lines go to the same session through [`Session::exec`]. Everything the interpreter does arrives on the event
/// channel; requests block the program until [`Session::reply`].
pub struct Session {
	shared: Arc<Shared>,
	sandbox: SandboxReport,
	_dir: tempfile::TempDir,
}

impl Session {
	/// Starts a confined interpreter and waits until it is ready for commands.
	pub fn start(config: Config) -> Result<(Session, Receiver<Event>), StartError> {
		let interpreter = config.interpreter.clone().or_else(crate::locate_interpreter);
		let interpreter: PathBuf = interpreter
			.filter(|p| p.is_file())
			.ok_or(StartError::InterpreterNotFound)?;
		let args = vec![
			"-X".to_string(),
			format!("heapsize={}", config.limits.heap_bytes),
			"-c".into(),
			BOOTSTRAP.into(),
		];
		let sandbox::Spawned { mut child, dir, report } =
			sandbox::spawn(&interpreter, &args, config.limits.heap_bytes).map_err(StartError::Spawn)?;
		let pid = Pid::from_child(&child);
		let (tx, rx) = mpsc::sync_channel(QUEUE);
		let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take())
		else {
			return Err(StartError::Spawn(std::io::Error::other("missing pipes")));
		};
		// Without O_NONBLOCK a child that never reads would block `write` for good.
		rustix::io::ioctl_fionbio(&stdin, true).map_err(|e| StartError::Spawn(e.into()))?;
		read_lines(stderr, tx.clone());
		read_raw(stdout, tx);
		let shared = Arc::new(Shared {
			pid,
			stdin: Mutex::new(Some(stdin)),
			state: Mutex::default(),
			grace: config.limits.break_grace,
		});

		let names: Vec<Value> = LIB.iter().map(|(n, _)| Value::from(*n)).collect();
		let mut boot = String::from("_LIB = ");
		literal(&Value::List(names), &mut boot);
		boot.push('\n');
		boot.push_str(include_str!("../python/_boot.py"));
		let mut line = String::new();
		literal(&Value::Str(boot), &mut line);
		line.push('\n');
		let mut diagnostic = String::new();
		// Even if the write fails (the process already exited), collect what it printed.
		let wrote = shared.write(&line).is_ok();
		let ready = wait_ready(&rx, &mut diagnostic) && wrote;
		if !ready {
			let _ = child.kill();
			let _ = child.wait();
			return Err(StartError::Boot(diagnostic));
		}

		let (events, receiver) = mpsc::sync_channel(QUEUE);
		let pump = Pump {
			shared: shared.clone(),
			rx,
			events,
			config,
			child,
			diagnostic,
			draws: Vec::new(),
		};
		std::thread::Builder::new()
			.name("nspire-python".into())
			.spawn(move || pump.run())
			.map_err(StartError::Spawn)?;
		Ok((
			Session {
				shared,
				sandbox: report,
				_dir: dir,
			},
			receiver,
		))
	}

	/// Runs a program (its source and name, e.g. `"hello"`) in the Shell's globals.
	pub fn run(&self, name: &str, source: &str) -> Result<(), SessionError> {
		self.command(format!("{name}.py"), &["run".into(), name.into(), source.into()])
	}

	/// Compiles a program without running it (Check Syntax): [`Event::Finished`] when it compiles, else
	/// [`Event::Error`] with the `SyntaxError` and its line. The Shell's globals are not touched.
	pub fn check(&self, name: &str, source: &str) -> Result<(), SessionError> {
		self.command(format!("{name}.py"), &["check".into(), name.into(), source.into()])
	}

	/// Executes one Shell input (a statement or block); expression results are echoed as [`Event::Output`].
	pub fn exec(&self, code: &str) -> Result<(), SessionError> {
		self.command("<stdin>".into(), &["exec".into(), code.into()])
	}

	fn command(&self, file: String, msg: &[Value]) -> Result<(), SessionError> {
		let token = {
			let mut st = self.shared.state();
			if st.exited || st.stopping {
				return Err(SessionError::Exited);
			}
			if st.busy {
				return Err(SessionError::Busy);
			}
			st.busy = true;
			st.keys_read = false;
			st.command += 1;
			st.file = file;
			st.token = secret();
			st.token
		};
		let mut msg = msg.to_vec();
		msg.push(Value::Int(token));
		self.shared.write(&tuple(&msg))
	}

	/// Answers the outstanding [`Request`].
	pub fn reply(&self, reply: Result<Value, HostError>) -> Result<(), SessionError> {
		let id = self
			.shared
			.state()
			.pending
			.take()
			.ok_or(SessionError::NoPendingRequest)?;
		match reply {
			Ok(value) => self.shared.write(&tuple(&["r".into(), Value::Int(id), value])),
			Err(e) => {
				let kind = match e.kind {
					HostErrorKind::Name => "NameError",
					HostErrorKind::Value => "ValueError",
					HostErrorKind::Type => "TypeError",
				};
				self.shared
					.write(&tuple(&["x".into(), Value::Int(id), kind.into(), e.message.into()]))
			}
		}
	}

	/// A key press for `ti_system.get_key()`, named as TI names keys: `"1"`, `"esc"`, `"enter"`, `"up"`, ...
	pub fn press_key(&self, key: &str) {
		let waiting = {
			let mut st = self.shared.state();
			let waiting = st.key_wait.take();
			if waiting.is_none() && st.keys.len() < MAX_QUEUED_KEYS {
				st.keys.push_back(key.to_string());
			}
			waiting
		};
		if let Some(id) = waiting {
			self.shared.reply(id, key.into());
		}
	}

	/// Whether the current (or last) command has called `ti_system.get_key()`: a program that reads keys expects
	/// Esc as the `"esc"` key rather than as Break.
	pub fn reads_keys(&self) -> bool {
		self.shared.state().keys_read
	}

	/// The pointer over the canvas in screen pixels, or `None` outside it (`get_mouse()` gives `(-1, -1)`).
	pub fn set_mouse(&self, position: Option<(i32, i32)>) {
		self.shared.state().mouse = position;
	}

	/// TI's Break: raises `KeyboardInterrupt` in the running command. A program that does not stop within
	/// [`crate::Limits::break_grace`] (it caught the exception, or is stuck inside one long operation) is killed:
	/// [`Event::Error`] `KeyboardInterrupt`, then [`Event::Exited`] with [`ExitReason::Interrupted`].
	pub fn interrupt(&self) {
		let command = {
			let mut st = self.shared.state();
			if !st.busy || st.exited || st.break_for == Some(st.command) {
				return;
			}
			st.break_for = Some(st.command);
			st.pending = None;
			st.key_wait = None;
			// Before the command has started, the signal waits for its `('s',)` (see dispatch).
			if st.running {
				self.shared.signal(&st, Signal::INT);
			}
			st.command
		};
		let shared = self.shared.clone();
		std::thread::spawn(move || {
			std::thread::sleep(shared.grace);
			let mut st = shared.state();
			if st.busy && st.command == command && !st.exited {
				st.killed = true;
				shared.signal(&st, Signal::KILL);
			}
		});
	}

	/// What confinement the interpreter got.
	pub fn sandbox(&self) -> SandboxReport {
		self.sandbox
	}

	/// Kills the interpreter; [`Event::Exited`] with [`ExitReason::Stopped`] follows. Dropping does the same.
	pub fn stop(self) {}
}

impl Drop for Session {
	fn drop(&mut self) {
		{
			let mut st = self.shared.state();
			st.stopping = true;
			self.shared.signal(&st, Signal::KILL);
		}
		// Not joined: the pump may be waiting for the app to read events. It reaps the process and ends once the
		// pipes close and the receiver drains or is dropped.
		self.shared.stdin.lock().unwrap_or_else(|e| e.into_inner()).take();
	}
}

fn read_lines(pipe: impl Read + Send + 'static, tx: SyncSender<Msg>) {
	std::thread::spawn(move || {
		let mut reader = BufReader::new(pipe);
		let mut buf = Vec::new();
		let mut read = |buf: &mut Vec<u8>| {
			buf.clear();
			matches!(reader.by_ref().take(MAX_LINE).read_until(b'\n', buf), Ok(n) if n > 0)
		};
		while read(&mut buf) {
			let line = if buf.last() == Some(&b'\n') {
				buf.pop();
				String::from_utf8_lossy(&buf).into_owned()
			} else if buf.len() as u64 == MAX_LINE {
				while read(&mut buf) && buf.last() != Some(&b'\n') {}
				format!("(a line over {MAX_LINE} bytes was dropped)")
			} else {
				String::from_utf8_lossy(&buf).into_owned()
			};
			if tx.send(Msg::Line(line)).is_err() {
				return;
			}
		}
		let _ = tx.send(Msg::Closed);
	});
}

/// Keeps `line` for a crash report, up to `MAX_DIAGNOSTIC` bytes in all.
fn note(diagnostic: &mut String, line: &str) {
	let room = MAX_DIAGNOSTIC.saturating_sub(diagnostic.len());
	let mut end = line.len().min(room);
	while !line.is_char_boundary(end) {
		end -= 1;
	}
	if end > 0 {
		diagnostic.push_str(&line[..end]);
		diagnostic.push('\n');
	}
}

fn read_raw(mut pipe: impl Read + Send + 'static, tx: SyncSender<Msg>) {
	std::thread::spawn(move || {
		let mut buf = [0u8; 8192];
		while let Ok(n @ 1..) = pipe.read(&mut buf) {
			if tx
				.send(Msg::Raw(String::from_utf8_lossy(&buf[..n]).into_owned()))
				.is_err()
			{
				return;
			}
		}
		let _ = tx.send(Msg::Closed);
	});
}

fn wait_ready(rx: &Receiver<Msg>, diagnostic: &mut String) -> bool {
	let deadline = std::time::Instant::now() + STARTUP_TIMEOUT;
	loop {
		match rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
			Ok(Msg::Line(l)) if l == "('ready',)" => return true,
			Ok(Msg::Line(l) | Msg::Raw(l)) => note(diagnostic, &l),
			Ok(Msg::Closed) => {}
			Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return false,
		}
	}
}

struct Pump {
	shared: Arc<Shared>,
	rx: Receiver<Msg>,
	events: SyncSender<Event>,
	config: Config,
	child: Child,
	diagnostic: String,
	draws: Vec<DrawOp>,
}

impl Pump {
	fn run(mut self) {
		let mut open = 2;
		while open > 0 {
			// Consecutive drawing operations that are already queued go out as one batch.
			let msg = if self.draws.is_empty() {
				self.rx.recv().ok()
			} else {
				match self.rx.try_recv() {
					Ok(m) => Some(m),
					Err(TryRecvError::Empty) => {
						self.flush();
						continue;
					}
					Err(TryRecvError::Disconnected) => None,
				}
			};
			let Some(msg) = msg else { break };
			match msg {
				Msg::Closed => open -= 1,
				Msg::Raw(text) => self.emit(Event::Output(text)),
				Msg::Line(line) => match protocol::parse(&line) {
					Some(Value::List(items)) => {
						self.dispatch(items);
						if self.draws.len() >= MAX_BATCH {
							self.flush();
						}
					}
					_ => note(&mut self.diagnostic, &line),
				},
			}
		}
		self.flush();
		self.exit();
	}

	fn emit(&mut self, event: Event) {
		if !matches!(event, Event::Draw(_)) {
			self.flush();
		}
		let _ = self.events.send(event);
	}

	fn flush(&mut self) {
		if !self.draws.is_empty() {
			let _ = self.events.send(Event::Draw(std::mem::take(&mut self.draws)));
		}
	}

	fn dispatch(&mut self, items: Vec<Value>) {
		let Some(Value::Str(tag)) = items.first() else { return };
		let token = self.shared.state().token;
		match (tag.as_str(), &items[1..]) {
			("o", [Value::Str(text)]) => self.emit(Event::Output(text.clone())),
			("d", args) => {
				if let Some(op) = DrawOp::from_wire(args) {
					self.draws.push(op);
				}
			}
			("h", []) => self.emit(Event::ClearHistory),
			("s", [Value::Int(t)]) if *t == token => {
				let mut st = self.shared.state();
				st.running = true;
				if st.break_for == Some(st.command) {
					self.shared.signal(&st, Signal::INT);
				}
			}
			("c", [Value::Int(id), Value::Str(op), args @ ..]) => self.request(*id, op, args),
			("f", [Value::Int(t), Value::List(names)]) if *t == token => {
				self.done();
				let globals = names.iter().filter_map(|n| n.as_str().map(str::to_string)).collect();
				self.emit(Event::Finished { globals });
			}
			("e", [Value::Int(t), Value::Str(kind), Value::Str(traceback)]) if *t == token => {
				let file = self.done();
				self.emit(Event::Error(program_error(kind, traceback, &file)));
			}
			_ => {}
		}
	}

	/// Ends the current command; returns its file name.
	fn done(&mut self) -> String {
		let mut st = self.shared.state();
		st.busy = false;
		st.running = false;
		st.pending = None;
		st.key_wait = None;
		std::mem::take(&mut st.file)
	}

	fn request(&mut self, id: i64, op: &str, args: &[Value]) {
		let text = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default().to_string();
		let request = match op {
			"lib" => {
				let source = LIB
					.iter()
					.find(|(n, _)| Some(*n) == args.first().and_then(Value::as_str));
				return self.shared.reply(id, source.map_or(Value::None, |(_, s)| (*s).into()));
			}
			"module" => {
				let source = self.config.modules.get(&text(0)).cloned();
				return self.shared.reply(id, source.map_or(Value::None, Value::Str));
			}
			"image" => {
				let image = match args.first() {
					Some(Value::Int(n)) => n
						.checked_sub(1)
						.and_then(|i| usize::try_from(i).ok())
						.and_then(|i| self.config.images.get(i)),
					Some(Value::Str(name)) => self.config.images.iter().find(|i| &i.name == name),
					_ => None,
				};
				let found = image.map_or(Value::None, |i| {
					Value::List(vec![
						i.name.clone().into(),
						Value::Int(i.width.into()),
						Value::Int(i.height.into()),
						encode_hex(&i.rgb).into(),
					])
				});
				return self.shared.reply(id, found);
			}
			"key" => {
				let wait = args.first() == Some(&Value::Bool(true));
				let key = {
					let mut st = self.shared.state();
					st.keys_read = true;
					match st.keys.pop_front() {
						Some(k) => Some(k),
						None if wait => {
							st.key_wait = Some(id);
							None
						}
						None => Some(String::new()),
					}
				};
				if let Some(k) = key {
					self.shared.reply(id, k.into());
				}
				return;
			}
			"mouse" => {
				let (x, y) = self.shared.state().mouse.unwrap_or((-1, -1));
				return self.shared.reply(id, Value::List(vec![x.into(), y.into()]));
			}
			"input" => Request::Input { prompt: text(0) },
			"recall" => Request::Recall { name: text(0) },
			"recall_list" => Request::RecallList { name: text(0) },
			"store" => Request::Store {
				name: text(0),
				value: args.get(1).cloned().unwrap_or(Value::None),
			},
			"store_list" => Request::StoreList {
				name: text(0),
				values: match args.get(1) {
					Some(Value::List(v)) => v.clone(),
					_ => Vec::new(),
				},
			},
			"eval" => Request::EvalFunction {
				name: text(0),
				arg: args.get(1).cloned().unwrap_or(Value::None),
			},
			_ => return,
		};
		self.shared.state().pending = Some(id);
		self.emit(Event::Request(request));
	}

	fn exit(mut self) {
		let (busy, killed, stopping) = {
			let mut st = self.shared.state();
			// Taken before reaping, so no signal can reach a recycled pid.
			st.exited = true;
			(st.busy, st.killed, st.stopping)
		};
		self.shared.stdin.lock().unwrap_or_else(|e| e.into_inner()).take();
		let status = self.child.wait().ok();
		let reason = if stopping {
			ExitReason::Stopped
		} else if killed {
			ExitReason::Interrupted
		} else {
			use std::os::unix::process::ExitStatusExt;
			ExitReason::Crashed {
				code: status.and_then(|s| s.code()),
				signal: status.and_then(|s| s.signal()),
				diagnostic: std::mem::take(&mut self.diagnostic),
			}
		};
		if busy && !stopping {
			let (kind, message) = if killed {
				("KeyboardInterrupt", "")
			} else {
				("SystemError", "the Python interpreter stopped unexpectedly")
			};
			let traceback = if message.is_empty() {
				format!("{kind}\n")
			} else {
				format!("{kind}: {message}\n")
			};
			self.emit(Event::Error(ProgramError {
				kind: kind.into(),
				message: message.into(),
				line: None,
				traceback,
			}));
		}
		self.emit(Event::Exited(reason));
	}
}

/// A number the child cannot guess: std's hasher keys are random per process.
fn secret() -> i64 {
	use std::hash::{BuildHasher, Hasher};
	std::hash::RandomState::new().build_hasher().finish().cast_signed()
}

/// Builds the Shell's view of a traceback: frames of the runner's own code are dropped (TI's built-in modules
/// are C code and never appear in tracebacks), the line is the innermost frame in the command's file.
fn program_error(kind: &str, traceback: &str, file: &str) -> ProgramError {
	let internal = |l: &str| {
		l.trim_start().strip_prefix("File \"").is_some_and(|rest| {
			rest.starts_with("<boot>\"") || LIB.iter().any(|(n, _)| rest.starts_with(&format!("{n}.py\"")))
		})
	};
	let traceback: String = traceback
		.lines()
		.filter(|l| !internal(l))
		.map(|l| format!("{l}\n"))
		.collect();
	let needle = format!("File \"{file}\", line ");
	let line = traceback
		.lines()
		.filter_map(|l| l.trim_start().strip_prefix(&needle))
		.next_back()
		.and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok());
	let last = traceback.lines().next_back().unwrap_or_default();
	let message = last
		.strip_prefix(kind)
		.and_then(|r| r.strip_prefix(": "))
		.unwrap_or_default()
		.to_string();
	ProgramError {
		kind: kind.to_string(),
		message,
		line,
		traceback,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn overlong_lines_are_dropped_and_diagnostics_bounded() {
		let long = usize::try_from(MAX_LINE).unwrap() + 10;
		let mut input = b"('o', 'a')\n".to_vec();
		input.resize(input.len() + long, b'(');
		input.extend_from_slice(b"\n('o', 'b')\ntail");
		let (tx, rx) = mpsc::sync_channel(QUEUE);
		read_lines(std::io::Cursor::new(input), tx);
		let lines: Vec<String> = rx
			.iter()
			.map_while(|m| match m {
				Msg::Line(l) => Some(l),
				_ => None,
			})
			.collect();
		assert_eq!(lines.len(), 4);
		assert_eq!(lines[0], "('o', 'a')");
		assert!(lines[1].starts_with("(a line over") && lines[1].len() < 100);
		assert_eq!(lines[2..], ["('o', 'b')", "tail"]);
		let mut diagnostic = String::new();
		for _ in 0..100 {
			note(&mut diagnostic, &"é".repeat(1000));
		}
		assert!(diagnostic.len() <= MAX_DIAGNOSTIC + 1);
	}

	#[test]
	fn traceback_drops_runner_frames_and_finds_the_program_line() {
		let tb = "Traceback (most recent call last):\n  File \"<boot>\", line 120, in _command\n  File \"prog.py\", \
		          line 7, in <module>\n  File \"prog.py\", line 3, in f\n  File \"ti_draw.py\", line 40, in set_color\n\
		          ValueError: Value is out of range 0 to 255\n";
		let e = program_error("ValueError", tb, "prog.py");
		assert_eq!(e.line, Some(3));
		assert_eq!(e.message, "Value is out of range 0 to 255");
		assert!(
			!e.traceback.contains("<boot>") && !e.traceback.contains("ti_draw.py"),
			"{}",
			e.traceback
		);
	}

	#[test]
	fn traceback_without_message() {
		let e = program_error(
			"KeyboardInterrupt",
			"Traceback (most recent call last):\nKeyboardInterrupt\n",
			"x.py",
		);
		assert_eq!((e.message.as_str(), e.line), ("", None));
	}

	#[test]
	fn a_looping_program_ends_with_the_app() {
		const APP: &str = "NSPIRE_TEST_APP";
		if std::env::var_os(APP).is_some() {
			let interpreter = concat!(env!("CARGO_MANIFEST_DIR"), "/micropython/out/nspire-micropython");
			let (session, _events) = Session::start(Config {
				interpreter: Some(interpreter.into()),
				..Config::default()
			})
			.unwrap();
			session.run("loop.py", "while True:\n  pass\n").unwrap();
			eprintln!("pid {}", session.shared.pid.as_raw_nonzero());
			std::thread::sleep(Duration::from_secs(60));
			return;
		}
		let mut app = std::process::Command::new(std::env::current_exe().unwrap())
			.args([
				"--exact",
				"session::tests::a_looping_program_ends_with_the_app",
				"--nocapture",
			])
			.env(APP, "1")
			.stdout(std::process::Stdio::null())
			.stderr(std::process::Stdio::piped())
			.spawn()
			.unwrap();
		let lines = std::io::BufRead::lines(std::io::BufReader::new(app.stderr.take().unwrap()));
		let pid = lines
			.map_while(Result::ok)
			.find_map(|l| Some(l.split_once("pid ")?.1.trim().to_owned()))
			.unwrap();
		// One that ended stays as a zombie where the first process of a container collects no orphans.
		let stat = || std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
		let runs = || stat().rsplit_once(')').is_some_and(|(_, s)| !s.starts_with(" Z"));
		// The interpreter looks for the app once in a second of processor time: on a busy computer, that is any time.
		let ticks = || -> u64 {
			let stat = stat();
			let fields = stat.rsplit_once(") ").map_or("", |(_, s)| s).split(' ');
			fields.skip(11).take(2).filter_map(|n| n.parse::<u64>().ok()).sum()
		};
		std::thread::sleep(Duration::from_secs(2));
		assert!(runs(), "it loops while the app is there");
		app.kill().unwrap();
		app.wait().unwrap();
		let limit = ticks() + 500;
		while runs() {
			assert!(ticks() < limit, "goes on without the app: {}", stat());
			std::thread::sleep(Duration::from_millis(100));
		}
	}

	#[test]
	fn interpreter_process_is_confined() {
		// An inheritable descriptor in the parent must not reach the interpreter.
		let leak = std::fs::File::open("/dev/null").unwrap();
		rustix::io::fcntl_setfd(&leak, rustix::io::FdFlags::empty()).unwrap();
		let interpreter = PathBuf::from(concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/micropython/out/nspire-micropython"
		));
		let (session, _events) = Session::start(Config {
			interpreter: Some(interpreter),
			..Config::default()
		})
		.unwrap();
		let proc = PathBuf::from(format!("/proc/{}", session.shared.pid.as_raw_nonzero()));
		let mut fds: Vec<String> = std::fs::read_dir(proc.join("fd"))
			.unwrap()
			.map(|e| e.unwrap().file_name().into_string().unwrap())
			.collect();
		fds.sort();
		assert_eq!(fds, ["0", "1", "2"]);
		let environ = std::fs::read(proc.join("environ")).unwrap();
		assert!(environ.is_empty() || environ.starts_with(b"TZ=") && environ.iter().filter(|b| **b == 0).count() == 1);
		assert_eq!(std::fs::read_link(proc.join("cwd")).unwrap(), session._dir.path());
		let status = std::fs::read_to_string(proc.join("status")).unwrap();
		assert!(status.contains("NoNewPrivs:\t1"), "{status}");
		let limits = std::fs::read_to_string(proc.join("limits")).unwrap();
		let limit = |name: &str| {
			let line = limits.lines().find(|l| l.starts_with(name)).unwrap();
			line[name.len()..].split_whitespace().next().unwrap().to_string()
		};
		assert_eq!(limit("Max processes"), "0");
		assert_eq!(limit("Max file size"), "0");
		assert_eq!(limit("Max open files"), "8");
		assert_eq!(limit("Max core file size"), "0");
		assert_eq!(limit("Max address space"), ((4u64 << 20) + (256 << 20)).to_string());
		let report = session.sandbox();
		// An older kernel ABI (CI runners) reports Partial; the filesystem rules hold either way.
		assert_ne!(report.landlock, crate::LandlockStatus::Unavailable, "{report:?}");
		assert!(report.rlimits, "{report:?}");
	}
}
