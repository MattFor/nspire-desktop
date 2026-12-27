//! The Giac child process: spawn, handshake, framed request/response over pipes, timeouts and Break.
//!
//! Framing over the stock `giac` CLI: every request is one line `ev__(<id>,"<code>")`. The prelude's `ev__`
//! evaluates the code inside `try`/`catch` and returns one string, `@<id> O <tree>` or `@<id> E <message codes>`,
//! which the CLI prints as one quoted line. Prompts, echoes and diagnostics are other lines and are skipped, so
//! the reader only has to find the line that starts with `"@<id> `. The tree and the message are pure ASCII
//! (strings travel as byte codes), so no quoting or encoding issues can reach us. A second line, `"!<id>"`, follows
//! a request without a reply after [`POLL`]: the CLI reads it only once the request is done, so its echo ends the
//! wait even when Giac returned an error that `ev__`'s `catch` never saw. Not after each one: the CLI takes a
//! millisecond or more for a line, whatever it holds. The CLI prints a long string as `Done`, so `ev__` print()s a long
//! reply as one unquoted line on stderr and returns `@<id> L<length>`; the reader then waits for the line of that
//! length, which can come after the end line. Writes go through a thread of their own: a child that stops reading (a
//! full pipe) must not hold the wait past its time limit or Break.

#[cfg(target_arch = "wasm32")]
pub(crate) use super::web::GiacProcess;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

/// The serializer prelude, written in Giac's own language (Xcas syntax, read before `maple_mode(3)`).
pub(crate) const PRELUDE: &str = include_str!("prelude.giac");

/// [`PRELUDE`] with neighbouring definitions on one line, as the CLI takes a millisecond or more for each line.
#[cfg(not(target_arch = "wasm32"))]
fn prelude() -> String {
	let end = |l: &str| if l.contains(":=") { ' ' } else { '\n' };
	PRELUDE.lines().flat_map(|l| l.chars().chain([end(l)])).collect()
}

/// The first request: 1 for a Giac before 2.0.
#[cfg(not(target_arch = "wasm32"))]
const BEFORE_2: &str = r#"ifte(inString(version(),"giac 1.")>0,1,0)"#;
/// How long the child may take to start and read the prelude.
#[cfg(not(target_arch = "wasm32"))]
const STARTUP_TIMEOUT: Duration = Duration::from_secs(20);
/// Memory the child may write to after its start: a short expression can ask for hundreds of megabytes a second. Not
/// its address space, of which every thread reserves 72 MB: an inverse of a matrix takes 2.3 GB of that on 32 cores.
#[cfg(target_os = "linux")]
const MAX_DATA: u64 = 2 << 30;
/// Seconds of processor time that the child may still use, renewed every second while a request runs. A child whose
/// app was killed gets no more and ends.
#[cfg(target_os = "linux")]
const CPU_LEASE: u64 = if cfg!(test) { 3 } else { 60 };
/// Poll interval for Break while waiting for a reply.
#[cfg(not(target_arch = "wasm32"))]
const POLL: Duration = Duration::from_millis(10);

/// One reply of the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reply {
	/// The serialized result tree.
	Ok(String),
	/// Giac's error message (decoded, quotes removed).
	Err(String),
}

/// Why a request produced no reply. In every case except `Spawn` the process is gone afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
	/// The executable could not be started or did not finish the handshake.
	Spawn(String),
	/// No reply within the time limit; the process was killed.
	Timeout,
	/// Break was requested; the process was killed.
	Break,
	/// The process exited or closed its output.
	Died,
	/// The reply could not be understood.
	Protocol(String),
}

/// A running `giac` CLI in TI mode with the prelude loaded.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct GiacProcess {
	child: Child,
	input: Sender<Vec<u8>>,
	lines: Receiver<Vec<u8>>,
	next_id: u64,
	/// Giac 1.9: see [`GiacProcess::worn`].
	frees_names: bool,
	/// `next_id` when the table of variables was last looked at.
	looked: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl GiacProcess {
	/// Start `program`, load the prelude and wait until it answers, for at most `timeout` (and never past the
	/// start limit). `brk` ends the wait as it ends a request.
	pub(crate) fn spawn(program: &Path, timeout: Duration, brk: &AtomicBool) -> Result<Self, Failure> {
		let mut child = Command::new(program)
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			// English messages, no user configuration.
			.env("LANG", "C")
			.env("LC_ALL", "C")
			.env_remove("LANGUAGE")
			// Giac built with FLTK opens a window on the display it finds; the engine draws nothing.
			.env_remove("DISPLAY")
			.env_remove("WAYLAND_DISPLAY")
			// OpenBLAS (Fedora) takes memory for every processor: over 4 GB on 32.
			.env("OMP_NUM_THREADS", "1")
			.env("OPENBLAS_NUM_THREADS", "1")
			.spawn()
			.map_err(|e| Failure::Spawn(format!("cannot start {}: {e}", program.display())))?;
		let (Some(mut stdin), Some(stdout), Some(stderr)) =
			(child.stdin.take(), child.stdout.take(), child.stderr.take())
		else {
			let _ = child.kill();
			let _ = child.wait();
			return Err(Failure::Spawn("no pipes to the engine".into()));
		};
		let (input, pending) = channel::<Vec<u8>>();
		let writer = std::thread::Builder::new().name("giac-writer".into()).spawn(move || {
			for bytes in pending {
				if stdin.write_all(&bytes).and_then(|()| stdin.flush()).is_err() {
					break;
				}
			}
		});
		if let Err(e) = writer {
			let _ = child.kill();
			let _ = child.wait();
			return Err(Failure::Spawn(format!("cannot start the writer thread: {e}")));
		}
		let (tx, rx) = channel();
		let read = |stream: Box<dyn Read + Send>, tx: std::sync::mpsc::Sender<Vec<u8>>, replies: bool| {
			std::thread::Builder::new()
				.name("giac-reader".into())
				.spawn(move || {
					let mut reader = BufReader::new(stream);
					loop {
						let mut line = Vec::new();
						match reader.read_until(b'\n', &mut line) {
							Ok(0) | Err(_) => break,
							// stderr carries only print()ed replies; its diagnostics are not ours.
							Ok(_) if !replies || line.starts_with(b"@") => {
								if tx.send(line).is_err() {
									break;
								}
							}
							Ok(_) => {}
						}
					}
				})
				.map(drop)
				.map_err(|e| Failure::Spawn(format!("cannot start the reader thread: {e}")))
		};
		let started = read(Box::new(stdout), tx.clone(), false).and_then(|()| read(Box::new(stderr), tx, true));
		if let Err(e) = started {
			let _ = child.kill();
			let _ = child.wait();
			return Err(e);
		}
		let mut process = GiacProcess {
			child,
			input,
			lines: rx,
			next_id: 1,
			frees_names: false,
			looked: 0,
		};
		let started = process
			.write_raw(&prelude())
			.and_then(|()| process.request(BEFORE_2, timeout.min(STARTUP_TIMEOUT), brk));
		match started {
			Ok(Reply::Ok(t)) if t == "0" || t == "1" => {
				process.frees_names = t == "1";
				#[cfg(target_os = "linux")]
				process.limit_memory();
				Ok(process)
			}
			Ok(other) => Err(Failure::Spawn(format!("unexpected handshake reply {other:?}"))),
			Err(Failure::Spawn(e)) => Err(Failure::Spawn(e)),
			Err(Failure::Break) => Err(Failure::Break),
			// The entry's own limit ran out: a time-out as for any request. The start limit: no engine.
			Err(Failure::Timeout) if timeout < STARTUP_TIMEOUT => Err(Failure::Timeout),
			Err(e) => Err(Failure::Spawn(format!("handshake failed: {e:?}"))),
		}
	}

	/// Sets `MAX_DATA` on top of what the libraries took at the start. Without the limit the engine still works.
	#[cfg(target_os = "linux")]
	fn limit_memory(&self) {
		let status = std::fs::read_to_string(format!("/proc/{}/status", self.child.id())).unwrap_or_default();
		let used = status.lines().find_map(|l| {
			l.strip_prefix("VmData:")?
				.trim()
				.strip_suffix(" kB")?
				.parse::<u64>()
				.ok()
		});
		if let (Some(used), Ok(pid)) = (used, i32::try_from(self.child.id())) {
			let max = MAX_DATA + used * 1024;
			let _ = rlimit::prlimit(pid, rlimit::Resource::DATA, Some((max, max)), None);
		}
	}

	fn write_raw(&mut self, text: &str) -> Result<(), Failure> {
		// The writer ends only when a write failed: the child is gone or closed its input.
		self.input.send(text.as_bytes().to_vec()).map_err(|_| {
			self.kill();
			Failure::Died
		})
	}

	/// Evaluate one line of Giac code (TI mode). `brk` aborts the wait; `timeout` bounds it. Code containing a
	/// line break or a backslash is refused: either could end the quoted request early.
	pub(crate) fn request(&mut self, code: &str, timeout: Duration, brk: &AtomicBool) -> Result<Reply, Failure> {
		if code.contains(['\n', '\r', '\\']) {
			return Err(Failure::Protocol("line break or backslash in engine code".into()));
		}
		let id = self.next_id;
		self.next_id += 1;
		let line = format!("ev__({id},\"{}\")\n", code.replace('"', "\"\""));
		self.write_raw(&line)?;
		let tag = format!("@{id} ");
		let end = format!("\"!{id}\"");
		// What the CLI printed for this request in place of a reply.
		let mut printed = Vec::new();
		// The length of a reply that comes on stderr, and the lines there with the tag: print() can write one too.
		let mut long = None;
		let mut tagged: Vec<String> = Vec::new();
		let mut end_sent = false;
		let deadline = Instant::now() + timeout;
		let mut renew = Instant::now();
		loop {
			if brk.load(Ordering::Relaxed) {
				self.kill();
				return Err(Failure::Break);
			}
			let now = Instant::now();
			if now >= deadline {
				self.kill();
				return Err(Failure::Timeout);
			}
			if now >= renew {
				#[cfg(target_os = "linux")]
				self.renew_lease();
				renew = now + Duration::from_secs(1);
			}
			match self.lines.recv_timeout(POLL.min(deadline - now)) {
				Ok(bytes) => {
					let text = String::from_utf8_lossy(&bytes);
					let text = text.trim_end();
					// The CLI prints a long result as `Done`: the prelude print()s those, without quotes.
					let quoted = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
					match quoted.unwrap_or(text).strip_prefix(&tag) {
						Some(_) if quoted.is_none() => tagged.push(text.to_owned()),
						Some(rest) => match rest.strip_prefix('L') {
							Some(length) => long = length.parse().ok(),
							None => return parse_reply(rest),
						},
						None if text == end && long.is_none() => return Ok(Reply::Err(escaped_error(&printed))),
						None if text != end => printed.push(text.to_owned()),
						None => {}
					}
					if let Some(reply) = tagged.iter().find(|t| Some(t.len()) == long) {
						return parse_reply(&reply[tag.len()..]);
					}
				}
				Err(RecvTimeoutError::Timeout) if !end_sent => {
					self.write_raw(&format!("{end}\n"))?;
					end_sent = true;
				}
				Err(RecvTimeoutError::Timeout) => {}
				Err(RecvTimeoutError::Disconnected) => {
					// How it ended is the only trace of a crash or of the memory limit.
					let _ = self.child.kill();
					match self.child.wait() {
						Ok(status) => eprintln!("nspire-cas: the engine ended: {status}"),
						Err(e) => eprintln!("nspire-cas: the engine ended: {e}"),
					}
					return Err(Failure::Died);
				}
			}
		}
	}

	/// Whether the table of variables holds a name that Giac has freed. Giac 1.9 leaves one there after each infinite
	/// sum. Later requests compare names with freed memory: by chance a function of the prelude or an assumption is
	/// then not found, and answers are wrong until the process ends.
	pub(crate) fn worn(&mut self, brk: &AtomicBool) -> bool {
		if !self.frees_names || self.looked == self.next_id {
			return false;
		}
		let table = self.request("wn__()", STARTUP_TIMEOUT, brk);
		self.looked = self.next_id;
		// The second in Approximate mode.
		!matches!(table, Ok(Reply::Ok(t)) if t == "0" || t == "(f 0)")
	}

	/// Moves the limit of processor time to `CPU_LEASE` from now.
	#[cfg(target_os = "linux")]
	fn renew_lease(&self) {
		let pid = self.child.id();
		// Fields 14 and 15 of stat, in ticks of 1/100 s; the name before them can hold spaces.
		let used = std::fs::read_to_string(format!("/proc/{pid}/stat"))
			.ok()
			.and_then(|stat| {
				let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
				let mut ticks = || fields.next()?.parse::<u64>().ok();
				Some((ticks()? + ticks()?) / 100)
			});
		if let (Some(used), Ok(pid)) = (used, i32::try_from(pid)) {
			let limit = (used + CPU_LEASE, rlimit::INFINITY);
			// Without the limit the engine still works.
			let _ = rlimit::prlimit(pid, rlimit::Resource::CPU, Some(limit), None);
		}
	}

	/// Stop the child now.
	pub(crate) fn kill(&mut self) {
		let _ = self.child.kill();
		let _ = self.child.wait();
	}

	/// The child's process id (for tests that simulate a crash).
	#[cfg(test)]
	pub(crate) fn id(&self) -> u32 {
		self.child.id()
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for GiacProcess {
	fn drop(&mut self) {
		self.kill();
	}
}

pub(crate) fn parse_reply(rest: &str) -> Result<Reply, Failure> {
	if let Some(tree) = rest.strip_prefix("O ") {
		return Ok(Reply::Ok(tree.to_owned()));
	}
	if let Some(codes) = rest.strip_prefix("E ") {
		let message = decode_codes(codes).ok_or_else(|| Failure::Protocol(format!("bad error codes {codes}")))?;
		let message = message.trim().trim_matches('"').to_owned();
		return Ok(Reply::Err(message));
	}
	Err(Failure::Protocol(format!("unknown reply {rest}")))
}

/// The message of an error that escaped `ev__`. Giac prints `diff(x^2,"a")`'s as `"… in ev__(…) …` and then
/// ` Error: Bad Argument Value"`; a parse error inside a command (`normal("a">0)`) as the bare string
/// `"Uninitialized local variable r__"`. Echoed input (`12>> …`) and earlier sentinels are skipped.
pub(crate) fn escaped_error(printed: &[String]) -> String {
	if let Some(m) = printed.iter().find_map(|l| l.strip_prefix(" Error: ")) {
		return m.trim_end_matches('"').to_owned();
	}
	printed
		.iter()
		.rev()
		.find(|l| l.starts_with('"') && !l.starts_with("\"!"))
		.map_or_else(|| "engine error".to_owned(), |l| l.trim_matches('"').to_owned())
}

/// Text from the prelude's byte-code form `.104.105.` (UTF-8, decoded lossily).
pub(crate) fn decode_codes(codes: &str) -> Option<String> {
	let inner = codes.trim().strip_prefix('.')?;
	let mut bytes = Vec::new();
	for part in inner.split('.').filter(|p| !p.is_empty()) {
		bytes.push(part.parse::<u8>().ok()?);
	}
	Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Where the `giac` executable is: `$NSPIRE_GIAC`, else `giac` on `PATH`, else `/usr/bin/giac`.
pub fn locate_giac() -> Option<PathBuf> {
	if let Some(p) = std::env::var_os("NSPIRE_GIAC").map(PathBuf::from) {
		return p.is_file().then_some(p);
	}
	std::env::var_os("PATH")
		.into_iter()
		.flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
		.map(|dir| dir.join("giac"))
		.chain(std::iter::once(PathBuf::from("/usr/bin/giac")))
		.find(|p| p.is_file())
}

/// Cancels the evaluation in progress from another thread (TI's Break).
#[derive(Debug, Clone, Default)]
pub struct BreakHandle(pub(crate) Arc<AtomicBool>);

impl BreakHandle {
	/// Request Break: the running evaluation stops with error 180 "Break", and the engine restarts on the next
	/// evaluation with the problem's definitions replayed.
	pub fn trigger(&self) {
		self.0.store(true, Ordering::Relaxed);
	}

	pub(crate) fn clear(&self) {
		self.0.store(false, Ordering::Relaxed);
	}

	pub(crate) fn flag(&self) -> &AtomicBool {
		&self.0
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn giac() -> Option<GiacProcess> {
		let Some(path) = locate_giac() else {
			eprintln!("skipped: giac not installed");
			return None;
		};
		Some(GiacProcess::spawn(&path, STARTUP_TIMEOUT, &AtomicBool::new(false)).expect("giac starts"))
	}

	/// Giac takes the later of two definitions without a word.
	#[test]
	fn prelude_defines_each_name_once() {
		let mut names: Vec<&str> = PRELUDE
			.lines()
			.filter_map(|l| l.split_once(":=")?.0.split('(').next())
			.collect();
		let all = names.len();
		names.sort_unstable();
		names.dedup();
		assert_eq!(names.len(), all);
	}

	#[test]
	fn decodes_byte_codes() {
		assert_eq!(decode_codes(".104.105."), Some("hi".into()));
		assert_eq!(decode_codes("."), Some(String::new()));
		assert_eq!(decode_codes(".206.187."), Some("λ".into()));
		assert_eq!(decode_codes("104"), None);
		assert_eq!(decode_codes(".999."), None);
	}

	#[cfg(target_os = "linux")]
	#[test]
	fn memory_is_limited() {
		let Some(mut g) = giac() else { return };
		let limits = std::fs::read_to_string(format!("/proc/{}/limits", g.child.id())).unwrap();
		let line = limits.lines().find(|l| l.starts_with("Max data size")).unwrap();
		let max: u64 = line.split_whitespace().nth(3).unwrap().parse().unwrap();
		// The start itself takes little, whatever library the system's Giac uses.
		assert!((MAX_DATA..MAX_DATA + (1 << 30)).contains(&max), "{line}");
		// Decimal matrices go to the number library: it has room under the limit.
		let answer = g.request(
			"size(eigenvals(ranm(60,60)*1.0))",
			STARTUP_TIMEOUT,
			&AtomicBool::new(false),
		);
		assert_eq!(answer, Ok(Reply::Ok("60".into())));
	}

	#[cfg(target_os = "linux")]
	#[test]
	fn a_calculation_ends_without_the_app() {
		let Some(mut g) = giac() else { return };
		let no = AtomicBool::new(false);
		// Longer than the lease, so it was renewed.
		let long = "nextprime(10^3000)";
		let answer = g.request(long, Duration::from_secs(2 * CPU_LEASE), &no);
		assert_eq!(answer, Err(Failure::Timeout));

		let mut g = giac().unwrap();
		g.request("1", Duration::from_secs(10), &no).unwrap();
		// Nobody waits for the reply, as after the end of the app.
		g.write_raw(&format!("{long}\n")).unwrap();
		let end = Instant::now() + Duration::from_secs(60 * CPU_LEASE);
		while g.child.try_wait().unwrap().is_none() {
			assert!(Instant::now() < end, "the engine goes on without the app");
			std::thread::sleep(POLL);
		}
	}

	#[test]
	fn round_trips_and_errors() {
		let Some(mut g) = giac() else { return };
		let no = AtomicBool::new(false);
		let t = Duration::from_secs(10);
		assert_eq!(g.request("1+1", t, &no), Ok(Reply::Ok("2".into())));
		assert_eq!(g.request("{1,2}", t, &no), Ok(Reply::Ok("(v 23 1 2)".into())));
		assert_eq!(g.request("\"a\"\"b\"", t, &no), Ok(Reply::Ok("(s .97.34.98.)".into())));
		assert!(matches!(g.request("1+", t, &no), Ok(Reply::Err(m)) if m.contains("Parse error")));
		// State survives between requests.
		assert_eq!(g.request("a__t:=5", t, &no), Ok(Reply::Ok("5".into())));
		assert_eq!(g.request("a__t*2", t, &no), Ok(Reply::Ok("10".into())));
		assert!(matches!(g.request("1\n2", t, &no), Err(Failure::Protocol(_))));
		assert!(matches!(g.request("\"a\\\"", t, &no), Err(Failure::Protocol(_))));
		// An error Giac returns rather than throws still ends the request at once.
		let start = Instant::now();
		assert!(matches!(g.request("diff(x^2,\"a\")", t, &no), Ok(Reply::Err(m)) if m.contains("Bad Argument")));
		assert!(start.elapsed() < Duration::from_secs(5));
		assert_eq!(g.request("3+1", t, &no), Ok(Reply::Ok("4".into())));
		// So does one that leaves ev__ with no reply at all: a parse error inside normal().
		assert!(matches!(g.request("normal(\"a\">0)", t, &no), Ok(Reply::Err(_))));
		assert!(start.elapsed() < Duration::from_secs(5));
		assert_eq!(g.request("3+2", t, &no), Ok(Reply::Ok("5".into())));
		// A long result arrives at once (the CLI printed `Done` in its place and the request timed out), and the
		// framing stays in step after it.
		for _ in 0..20 {
			let start = Instant::now();
			assert!(matches!(g.request("expand((x+1)^400)", t, &no), Ok(Reply::Ok(tree)) if tree.len() > 10_000));
			assert!(start.elapsed() < Duration::from_secs(5));
			assert_eq!(g.request("3+3", t, &no), Ok(Reply::Ok("6".into())));
		}
		// Many round trips keep the framing in step.
		for k in 0..200 {
			assert_eq!(g.request(&format!("{k}+1"), t, &no), Ok(Reply::Ok((k + 1).to_string())));
		}
	}

	#[test]
	fn a_freed_name_in_the_table_is_seen() {
		let Some(mut g) = giac() else { return };
		let no = AtomicBool::new(false);
		let t = Duration::from_secs(10);
		let table = |g: &mut GiacProcess| g.request("wn__()", t, &no);
		assert_eq!(table(&mut g), Ok(Reply::Ok("0".into())));
		g.request("tZa:=5", t, &no).unwrap();
		g.request("assume(tZx>=2)", t, &no).unwrap();
		assert_eq!(
			g.request("sum(1/3^tZk,tZk,1,4)", t, &no),
			Ok(Reply::Ok("(q 40 81)".into()))
		);
		assert_eq!(table(&mut g), Ok(Reply::Ok("0".into())));
		for mode in [
			"md__(1,0,1,quote([]))",
			"md__(0,1,0,quote([]))",
			"md__(1,0,0,quote([]))",
		] {
			g.request(mode, t, &no).unwrap();
			assert!(!g.worn(&no), "{mode}");
		}
		let sum = g.request("sum(1/3^tZk,tZk,1,+infinity)", t, &no);
		assert_eq!(sum, Ok(Reply::Ok("(q 1 2)".into())));
		// Only Giac 1.9 leaves one.
		let left = if g.frees_names { "1" } else { "0" };
		assert_eq!(table(&mut g), Ok(Reply::Ok(left.into())));
		assert_eq!(g.worn(&no), g.frees_names);
	}

	/// Requests of every kind in turn: with and without an end line, each gets its own reply.
	#[test]
	fn each_request_gets_its_own_reply() {
		let Some(mut g) = giac() else { return };
		let no = AtomicBool::new(false);
		let t = Duration::from_secs(20);
		for k in 0..8 {
			// Longer than POLL.
			let slow = format!("irem(nextprime(10^150+{k})-10^150,2)");
			assert_eq!(g.request(&slow, t, &no), Ok(Reply::Ok("1".into())));
			assert_eq!(g.request(&format!("{k}+1"), t, &no), Ok(Reply::Ok((k + 1).to_string())));
			assert!(matches!(g.request("diff(x^2,\"a\")", t, &no), Ok(Reply::Err(m)) if m.contains("Bad Argument")));
			// What Giac prints is no reply, though it looks like one.
			for forged in ["O 5", "E .104.105.", "L"] {
				let print = format!("print(\"@{} {forged}\")", g.next_id);
				assert_eq!(g.request(&print, t, &no), Ok(Reply::Ok("0".into())));
			}
			let long = g.request("expand((x+1)^400)", t, &no);
			assert!(matches!(long, Ok(Reply::Ok(tree)) if tree.len() > 10_000));
			let escaped = Ok(Reply::Err("Uninitialized local variable r__".into()));
			assert_eq!(g.request("normal(\"a\">0)", t, &no), escaped);
			let forged = format!("[print(\"@{} O 5\"),expand((x+1)^400)]", g.next_id);
			assert!(matches!(g.request(&forged, t, &no), Ok(Reply::Ok(tree)) if tree.len() > 10_000));
		}
	}

	#[test]
	fn a_child_that_ends_at_work_is_reported() {
		let Some(mut g) = giac() else { return };
		let pid = g.id().to_string();
		let t = std::thread::spawn(move || {
			std::thread::sleep(Duration::from_millis(200));
			Command::new("kill").args(["-9", &pid]).status()
		});
		let no = AtomicBool::new(false);
		let answer = g.request("nextprime(10^1500)", Duration::from_secs(60), &no);
		assert_eq!(answer, Err(Failure::Died));
		let _ = t.join();
	}

	#[test]
	fn timeout_and_break_kill_the_child() {
		let Some(mut g) = giac() else { return };
		let no = AtomicBool::new(false);
		let slow = "nextprime(10^1500)";
		let start = Instant::now();
		assert_eq!(g.request(slow, Duration::from_millis(300), &no), Err(Failure::Timeout));
		assert!(start.elapsed() < Duration::from_secs(5));
		assert_eq!(g.request("1", Duration::from_secs(1), &no), Err(Failure::Died));

		let Some(mut g) = giac() else { return };
		let brk = Arc::new(AtomicBool::new(false));
		let b2 = brk.clone();
		let t = std::thread::spawn(move || {
			std::thread::sleep(Duration::from_millis(200));
			b2.store(true, Ordering::Relaxed);
		});
		assert_eq!(g.request(slow, Duration::from_secs(60), &brk), Err(Failure::Break));
		let _ = t.join();
	}

	#[test]
	fn a_crashed_child_is_reported() {
		let Some(mut g) = giac() else { return };
		let pid = g.id();
		let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
		let no = AtomicBool::new(false);
		assert_eq!(g.request("1", Duration::from_secs(5), &no), Err(Failure::Died));
	}

	#[test]
	fn the_engine_gets_no_display() {
		let Some(g) = giac() else { return };
		let env = std::fs::read(format!("/proc/{}/environ", g.id())).unwrap();
		assert!(
			!env.split(|&b| b == 0)
				.any(|v| v.starts_with(b"DISPLAY=") || v.starts_with(b"WAYLAND_DISPLAY="))
		);
	}

	#[test]
	fn missing_executable_is_a_spawn_failure() {
		assert!(matches!(
			GiacProcess::spawn(Path::new("/nonexistent/giac"), STARTUP_TIMEOUT, &AtomicBool::new(false)),
			Err(Failure::Spawn(_))
		));
	}

	#[test]
	fn a_silent_start_obeys_the_time_limit_and_break() {
		// An engine that never answers its start (a broken install): tail reads on and prints at the end of its input.
		let silent = Path::new("tail");
		let no = AtomicBool::new(false);
		let start = Instant::now();
		assert_eq!(
			GiacProcess::spawn(silent, Duration::from_millis(300), &no).err(),
			Some(Failure::Timeout)
		);
		assert!(start.elapsed() < Duration::from_secs(5));

		let brk = Arc::new(AtomicBool::new(false));
		let b2 = brk.clone();
		let t = std::thread::spawn(move || {
			std::thread::sleep(Duration::from_millis(200));
			b2.store(true, Ordering::Relaxed);
		});
		let start = Instant::now();
		assert_eq!(
			GiacProcess::spawn(silent, Duration::from_secs(60), &brk).err(),
			Some(Failure::Break)
		);
		assert!(start.elapsed() < Duration::from_secs(5));
		let _ = t.join();
	}
}
