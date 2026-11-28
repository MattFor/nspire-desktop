//! Device I/O off the GTK main thread: a discovery thread that turns the daemon's watch stream (or USB polling)
//! into hotplug events, and one worker thread per handheld that owns its connection and runs jobs sent from the
//! main thread.

use std::sync::{Arc, mpsc};
use std::thread;

use nspire_link::{Calculator, DeviceInfo};
use nspired::{DeviceEvent, DeviceSummary};

use crate::backend::Backend;
use crate::model::{errors, handhelds};

/// What the discovery thread reports.
#[derive(Debug)]
pub enum Discovery {
	/// A handheld arrived, changed or left.
	Event(DeviceEvent),
	/// Whether handhelds can be found at all (USB enumeration works or the daemon answers).
	Connectivity(bool),
}

/// Start the discovery thread. It ends when the receiver is dropped (checked at the next event or poll).
pub fn discover(backend: Arc<dyn Backend>) -> async_channel::Receiver<Discovery> {
	let (tx, rx) = async_channel::unbounded();
	let spawned = thread::Builder::new()
		.name("nspire-discovery".into())
		.spawn(move || run_discovery(&*backend, &tx));
	if let Err(e) = spawned {
		log_err(&format!("cannot start the discovery thread: {e}"));
	}
	rx
}

fn log_err(msg: &str) {
	eprintln!("nspire-desktop: {msg}");
}

fn run_discovery(backend: &dyn Backend, tx: &async_channel::Sender<Discovery>) {
	let mut known: Vec<DeviceSummary> = Vec::new();
	let mut online = None;
	let send = |d: Discovery| tx.send_blocking(d).is_ok();
	loop {
		match backend.watch() {
			Ok(events) => {
				// Handles opened while polling hold the USB device; drop them so the daemon can take over.
				for d in known.drain(..) {
					if !send(Discovery::Event(DeviceEvent::Removed(d))) {
						return;
					}
				}
				if online != Some(true) {
					online = Some(true);
					if !send(Discovery::Connectivity(true)) {
						return;
					}
				}
				for ev in events {
					let Ok(ev) = ev else { break };
					known.retain(|d| d.port != ev.device().port);
					if !matches!(ev, DeviceEvent::Removed(_)) {
						known.push(ev.device().clone());
					}
					if !send(Discovery::Event(ev)) {
						return;
					}
				}
				// The daemon went away, and with it every connection it served.
				for d in known.drain(..) {
					if !send(Discovery::Event(DeviceEvent::Removed(d))) {
						return;
					}
				}
			}
			Err(_) => {
				match backend.list() {
					Ok(now) => {
						for ev in handhelds::diff(&known, &now) {
							if !send(Discovery::Event(ev)) {
								return;
							}
						}
						known = now;
						if online != Some(true) {
							online = Some(true);
							if !send(Discovery::Connectivity(true)) {
								return;
							}
						}
					}
					Err(e) => {
						if online != Some(false) {
							log_err(&format!("cannot list handhelds: {e}"));
							online = Some(false);
							if !send(Discovery::Connectivity(false)) {
								return;
							}
						}
					}
				}
				if tx.is_closed() {
					return;
				}
				thread::sleep(backend.poll_interval());
			}
		}
	}
}

type Job = Box<dyn FnOnce(&mut dyn Calculator) + Send>;

/// The thread that owns one handheld's connection. Clones share it; the thread and the connection end when the
/// last clone is dropped.
#[derive(Clone, Debug)]
pub struct Worker {
	jobs: mpsc::Sender<Job>,
}

impl Worker {
	/// Open the handheld on `port` on a new thread. The receiver yields its device information, or TI's
	/// message when opening failed (the worker is then dead).
	pub fn spawn(
		backend: Arc<dyn Backend>,
		port: String,
	) -> (Worker, async_channel::Receiver<Result<DeviceInfo, String>>) {
		let (jobs, rx) = mpsc::channel::<Job>();
		let (opened_tx, opened) = async_channel::bounded(1);
		let name = format!("nspire-{port}");
		let spawned = thread::Builder::new().name(name).spawn(move || {
			let mut calc = match backend.open(&port) {
				Ok(c) => c,
				Err(e) => {
					let _ = opened_tx.send_blocking(Err(errors::connect(&e)));
					return;
				}
			};
			match calc.info() {
				Ok(info) => {
					if opened_tx.send_blocking(Ok(info)).is_err() {
						return;
					}
				}
				Err(e) => {
					let _ = opened_tx.send_blocking(Err(errors::handheld(errors::Op::Info, &e)));
					return;
				}
			}
			while let Ok(job) = rx.recv() {
				job(&mut *calc);
			}
		});
		if let Err(e) = spawned {
			log_err(&format!("cannot start a handheld thread: {e}"));
		}
		(Worker { jobs }, opened)
	}

	/// Run `f` on the handheld's thread and wait for its result without blocking the main loop. `None` when the
	/// worker has ended (the handheld could not be opened).
	pub async fn call<T: Send + 'static>(
		&self,
		f: impl FnOnce(&mut dyn Calculator) -> T + Send + 'static,
	) -> Option<T> {
		let (tx, rx) = async_channel::bounded(1);
		let job: Job = Box::new(move |c| {
			let _ = tx.send_blocking(f(c));
		});
		self.jobs.send(job).ok()?;
		rx.recv().await.ok()
	}
}
