//! One computer-algebra engine per problem on its own thread: Giac evaluations can take seconds (and up to the
//! time limit), so the main loop only waits on a channel.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use nspire_cas::{BreakHandle, Cas, CasError, GiacCas, Outcome, Variable};
use nspire_math::MathNode;
use nspire_math::format::DisplaySettings;
use rustix::time::{ClockId, clock_gettime};

type Job = Box<dyn FnOnce(&mut GiacCas) + Send>;

/// The thread that owns one problem's [`GiacCas`]. Clones share it; it ends when the last clone is dropped.
#[derive(Clone)]
pub struct CasWorker {
	jobs: mpsc::Sender<Job>,
	brk: BreakHandle,
	/// How often Break was asked for: it stops the math boxes that wait behind the running one too.
	breaks: Arc<AtomicUsize>,
	/// Set when the document uses another engine from now on, so no Break reaches this one.
	replaced: Arc<AtomicBool>,
	keys: Arc<Keys>,
	/// Set when a job panicked or the document closed: the thread ends.
	dead: Arc<AtomicBool>,
	open: Arc<OpenJobs>,
}

/// Every job holds a copy of the content until it is done.
#[derive(Default)]
struct OpenJobs(Arc<()>);

/// The engine a document uses for a problem.
pub struct InUse(pub CasWorker);

impl Drop for InUse {
	fn drop(&mut self) {
		self.0.replaced.store(true, Ordering::Relaxed);
	}
}

/// How much processor time a math box may use when nobody asked for it: as a page is drawn, a document opens or a
/// variable changes. By the clock, a busy computer would stop a quick box, and the document would keep its old result.
const UNASKED: Duration = Duration::from_secs(10);

/// How many times the limit such a run may take by the clock: `Wait` and Giac use no time of the engine's thread.
const PATIENCE: u32 = 3;

/// The processor time this thread has used.
fn worked() -> Duration {
	Duration::try_from(clock_gettime(ClockId::ThreadCPUTime)).unwrap_or_default()
}

/// Why math boxes run.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cause {
	/// Enter in a box.
	Enter,
	/// A variable changed, or the document opened.
	Change,
	/// Their page is drawn.
	Page,
}

/// The [`nspire_basic::Io`] of math boxes: no dialogs, no keys. Break ends their runs, and so does `end`; those
/// nobody asked for have a time limit, and one stopped by it sets `end` for the others. A run whose results are to
/// be stored ends with its engine: the values it read are gone.
pub struct BoxIo {
	worker: CasWorker,
	breaks: usize,
	end: Arc<AtomicBool>,
	limit: Option<Duration>,
	/// When the run started, by the clock and by the thread's processor time.
	since: Option<(Instant, Duration)>,
	/// The engine that was put away finishes them.
	outlives: bool,
}

impl BoxIo {
	/// Runs `node` as the Calculator does; `Break` when it was stopped, before or while it ran.
	///
	/// # Errors
	/// TI's error.
	pub fn run(&mut self, c: &mut GiacCas, node: &MathNode, settings: &DisplaySettings) -> Result<Outcome, CasError> {
		use nspire_basic::Io;
		self.since = Some((Instant::now(), worked()));
		if self.interrupted() {
			return Err(CasError::ti(180));
		}
		let out = nspire_basic::run_entry(c, node, settings, self).map_err(|e| e.error);
		if out.is_err() && self.late() {
			self.end.store(true, Ordering::Relaxed);
		}
		out
	}

	/// Whether TI's Break ended the run, not a change of a variable.
	pub fn broken(&self) -> bool {
		self.worker.breaks.load(Ordering::Relaxed) != self.breaks
	}

	fn late(&self) -> bool {
		self.limit.zip(self.since).is_some_and(|(limit, (start, work))| {
			let clock = start.elapsed();
			clock > limit && (clock > limit * PATIENCE || worked().saturating_sub(work) > limit)
		})
	}
}

impl nspire_basic::Io for BoxIo {
	fn disp(&mut self, _: &[MathNode]) {}

	fn request(&mut self, _: &str, _: bool) -> Option<String> {
		None
	}

	fn text(&mut self, _: &str) {}

	fn interrupted(&self) -> bool {
		self.broken()
			|| self.end.load(Ordering::Relaxed)
			|| !self.outlives && self.worker.replaced.load(Ordering::Relaxed)
			|| self.late()
	}
}

/// Keys pressed while a TI-Basic program runs, for its `getKey()`.
#[derive(Default)]
pub struct Keys {
	/// TI's key names, oldest first.
	pub queue: Mutex<VecDeque<String>>,
	/// Set once the program asked for a key: Esc is then its key, no longer Break.
	pub asked: AtomicBool,
}

impl CasWorker {
	/// Start an engine with the problem's variables defined.
	pub fn spawn(variables: Vec<Variable>) -> CasWorker {
		let (jobs, rx) = mpsc::channel::<Job>();
		let mut cas = GiacCas::new();
		let brk = cas.break_handle();
		let dead = Arc::<AtomicBool>::default();
		let ended = dead.clone();
		// A program can call itself 255 times.
		let spawned = thread::Builder::new()
			.name("nspire-cas".into())
			.stack_size(nspire_basic::STACK)
			.spawn(move || {
				let settings = nspire_math::format::DisplaySettings::default();
				// The MyLib objects (`library\name`) first: the problem's own variables come after them.
				for v in crate::libraries::definitions().into_iter().chain(variables) {
					// A value TI stored but our layer cannot define stays out of the engine.
					let _ = cas.restore(v, &settings);
				}
				while let Ok(job) = rx.recv() {
					if ended.load(Ordering::Relaxed) {
						break;
					}
					// The engine's state after a panic is unknown: end it, and the next call starts a fresh one.
					if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut cas))).is_err() {
						ended.store(true, Ordering::Relaxed);
						break;
					}
				}
			});
		if let Err(e) = spawned {
			eprintln!("nspire-desktop: cannot start the CAS thread: {e}");
		}
		CasWorker {
			jobs,
			brk,
			breaks: Arc::default(),
			replaced: Arc::default(),
			keys: Arc::default(),
			dead,
			open: Arc::default(),
		}
	}

	/// Whether the engine still runs: false after a job panicked and after [`CasWorker::end`].
	pub fn alive(&self) -> bool {
		!self.dead.load(Ordering::Relaxed)
	}

	/// Whether both are the same engine.
	pub fn is(&self, other: &CasWorker) -> bool {
		Arc::ptr_eq(&self.dead, &other.dead)
	}

	/// Whether no job runs or waits.
	pub fn idle(&self) -> bool {
		Arc::strong_count(&self.open.0) == 1
	}

	/// Run `f` on the engine's thread; `None` when the thread is gone.
	pub async fn call<T: Send + 'static>(&self, f: impl FnOnce(&mut GiacCas) -> T + Send + 'static) -> Option<T> {
		self.start(f)?.recv().await.ok()
	}

	/// Queue `f` for the engine's thread; its answer comes on the channel. `None` when the thread is gone.
	pub fn start<T: Send + 'static>(
		&self,
		f: impl FnOnce(&mut GiacCas) -> T + Send + 'static,
	) -> Option<async_channel::Receiver<T>> {
		let (tx, rx) = async_channel::bounded(1);
		let open = Arc::clone(&self.open.0);
		let job: Job = Box::new(move |c| {
			let _open = open;
			let _ = tx.send_blocking(f(c));
		});
		self.jobs.send(job).ok()?;
		Some(rx)
	}

	/// What runs math boxes on this engine until `end` is set.
	pub fn box_io(&self, end: Arc<AtomicBool>, cause: Cause) -> BoxIo {
		BoxIo {
			worker: self.clone(),
			breaks: self.breaks.load(Ordering::Relaxed),
			end,
			limit: (cause != Cause::Enter).then_some(UNASKED),
			since: None,
			outlives: cause == Cause::Page,
		}
	}

	/// TI's Break: the running evaluation stops with `Error: Break`.
	pub fn interrupt(&self) {
		self.breaks.fetch_add(1, Ordering::Relaxed);
		self.brk.trigger();
	}

	/// Waits until `end` closes, as a run on `old` ends. Break ends that run.
	pub fn wait_for(&self, old: &CasWorker, end: &async_channel::Receiver<()>) {
		let before = self.breaks.load(Ordering::Relaxed);
		while end.try_recv() == Err(async_channel::TryRecvError::Empty) {
			if self.breaks.load(Ordering::Relaxed) != before {
				old.interrupt();
			}
			thread::sleep(Duration::from_millis(5));
		}
	}

	/// Stop what runs and drop what waits, because the document closes. Returns when that is done, or after a second:
	/// a busy Giac would run on without the app.
	pub fn end(&self) {
		self.dead.store(true, Ordering::Relaxed);
		let start = Instant::now();
		while !self.idle() && start.elapsed() < Duration::from_secs(1) {
			// Again each time: an evaluation that just starts clears the flag.
			self.interrupt();
			thread::sleep(Duration::from_millis(5));
		}
	}

	/// The keys of TI-Basic runs on this engine.
	pub fn keys(&self) -> Arc<Keys> {
		self.keys.clone()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A run of a function without end in a math box, started on `worker`'s thread.
	fn endless(worker: &CasWorker, mut io: BoxIo) -> mpsc::Receiver<Result<Outcome, CasError>> {
		let (tx, rx) = mpsc::channel();
		let job: Job = Box::new(move |c| {
			let settings = DisplaySettings::default();
			for text in ["Define w()=Func:While true:EndWhile:EndFunc", "w()"] {
				let out = io.run(c, &nspire_math::parse(text).unwrap(), &settings);
				if text == "w()" {
					let _ = tx.send(out);
				}
			}
		});
		assert!(worker.jobs.send(job).is_ok());
		rx
	}

	#[test]
	fn a_math_box_that_waits_for_a_processor_goes_on() {
		let worker = CasWorker::spawn(Vec::new());
		let mut io = worker.box_io(Arc::default(), Cause::Change);
		let limit = Duration::from_millis(500);
		io.limit = Some(limit);
		io.since = Some((Instant::now(), worked()));
		thread::sleep(limit * 6 / 5);
		assert!(!io.late());
		let work = worked();
		while worked() - work <= limit {}
		assert!(io.late());
		// One that only waits ends too.
		io.limit = Some(limit / 10);
		io.since = Some((Instant::now(), worked()));
		thread::sleep(limit / 10 * (PATIENCE + 1));
		assert!(io.late());
	}

	#[test]
	fn break_ends_the_run_that_an_engine_waits_for() {
		let [old, new] = [(); 2].map(|()| CasWorker::spawn(Vec::new()));
		let (ended, end) = async_channel::bounded::<()>(1);
		let mut io = old.box_io(Arc::default(), Cause::Enter);
		let run = old.start(move |c| {
			let _ended = ended;
			let mut run = |t: &str| io.run(c, &nspire_math::parse(t).unwrap(), &DisplaySettings::default());
			run("Define w()=Func:While true:EndWhile:EndFunc").unwrap();
			run("w()").map(|o| o.display)
		});
		let (own, before) = (new.clone(), old.clone());
		let waits = new.start(move |_| own.wait_for(&before, &end)).unwrap();
		thread::sleep(Duration::from_millis(300));
		assert!(waits.is_empty());
		new.interrupt();
		let start = Instant::now();
		waits.recv_blocking().unwrap();
		assert!(start.elapsed() < Duration::from_secs(8));
		assert_eq!(run.unwrap().recv_blocking().unwrap(), Err(CasError::ti(180)));
	}

	#[test]
	fn a_math_box_without_end_stops() {
		let worker = CasWorker::spawn(Vec::new());
		let stopped = |rx: mpsc::Receiver<Result<Outcome, CasError>>| {
			let out = rx.recv_timeout(Duration::from_secs(8)).expect("it still runs");
			assert_eq!(out.map(|o| o.display), Err(CasError::ti(180)));
		};
		let pause = || thread::sleep(Duration::from_millis(200));
		// Break stops the one that runs and the one that waits.
		let runs = [Cause::Enter, Cause::Change].map(|why| endless(&worker, worker.box_io(Arc::default(), why)));
		pause();
		worker.interrupt();
		runs.into_iter().for_each(stopped);
		// So does the end of the page.
		let end: Arc<AtomicBool> = Arc::default();
		let run = endless(&worker, worker.box_io(end.clone(), Cause::Enter));
		pause();
		end.store(true, Ordering::Relaxed);
		stopped(run);
		// A run nobody asked for ends by itself, and those behind it do not start.
		let end: Arc<AtomicBool> = Arc::default();
		let mut io = worker.box_io(end.clone(), Cause::Page);
		assert_eq!(io.limit, Some(UNASKED));
		io.limit = Some(Duration::from_millis(200));
		stopped(endless(&worker, io));
		assert!(end.load(Ordering::Relaxed));
		// The engine that Undo put away finishes only what a page draws.
		let stops = |why| nspire_basic::Io::interrupted(&worker.box_io(Arc::default(), why));
		let all = || [Cause::Enter, Cause::Change, Cause::Page].map(stops);
		assert_eq!(all(), [false; 3]);
		drop(InUse(worker.clone()));
		assert_eq!(all(), [true, true, false]);
	}
}
