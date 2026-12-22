//! One computer-algebra engine per problem on its own thread: Giac evaluations can take seconds (and up to the
//! time limit), so the main loop only waits on a channel.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use nspire_cas::{BreakHandle, Cas, Definition, GiacCas};

type Job = Box<dyn FnOnce(&mut GiacCas) + Send>;

/// The thread that owns one problem's [`GiacCas`]. Clones share it; it ends when the last clone is dropped.
#[derive(Clone)]
pub struct CasWorker {
	jobs: mpsc::Sender<Job>,
	brk: BreakHandle,
	keys: Arc<Keys>,
	/// Set when a job panicked or the document closed: the thread ends.
	dead: Arc<AtomicBool>,
	open: Arc<OpenJobs>,
}

/// Every job holds a copy of the content until it is done.
#[derive(Default)]
struct OpenJobs(Arc<()>);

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
	pub fn spawn(definitions: Vec<(String, Definition)>) -> CasWorker {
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
				for (name, def) in crate::libraries::definitions().into_iter().chain(definitions) {
					// A value TI stored but our layer cannot define stays out of the engine.
					let _ = cas.define(&name, def, &settings);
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
			keys: Arc::default(),
			dead,
			open: Arc::default(),
		}
	}

	/// Whether the engine still runs: false after a job panicked and after [`CasWorker::end`].
	pub fn alive(&self) -> bool {
		!self.dead.load(Ordering::Relaxed)
	}

	/// Whether no job runs or waits.
	pub fn idle(&self) -> bool {
		Arc::strong_count(&self.open.0) == 1
	}

	/// Run `f` on the engine's thread; `None` when the thread is gone.
	pub async fn call<T: Send + 'static>(&self, f: impl FnOnce(&mut GiacCas) -> T + Send + 'static) -> Option<T> {
		let (tx, rx) = async_channel::bounded(1);
		let open = Arc::clone(&self.open.0);
		let job: Job = Box::new(move |c| {
			let _open = open;
			let _ = tx.send_blocking(f(c));
		});
		self.jobs.send(job).ok()?;
		rx.recv().await.ok()
	}

	/// TI's Break: the running evaluation stops with `Error: Break`.
	pub fn interrupt(&self) {
		self.brk.trigger();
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
