//! Reads a sensor on a thread of its own.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::Duration;

use crate::{Error, Memory, Port, Reading};

/// What a [`Stream`] tells.
#[derive(Debug)]
pub enum Event {
	/// The sensor is open; this is what it says about itself.
	Ready(Memory),
	/// A reading of the run with this number.
	Reading(u64, Reading),
	/// The sensor is gone or gave up. Nothing follows.
	Gone(Error),
}

/// A sensor that is read on a thread of its own. Dropping it stops the sensor and closes it.
pub struct Stream(Sender<(u64, f64)>);

/// How long the thread waits for a reading before it looks for a new order.
const TURN: Duration = Duration::from_millis(50);

impl Stream {
	/// Opens `port`. `tell` runs on the thread.
	pub fn new(port: Port, tell: impl FnMut(Event) + Send + 'static) -> Self {
		let (orders, inbox) = channel();
		std::thread::spawn(move || run(&port, &inbox, tell));
		Self(orders)
	}

	/// Starts run `number` with a reading every `interval` seconds, and ends the run before.
	pub fn start(&self, number: u64, interval: f64) {
		// The thread ends only after `Event::Gone`, which says it all.
		let _ = self.0.send((number, interval));
	}
}

fn run(port: &Port, inbox: &Receiver<(u64, f64)>, mut tell: impl FnMut(Event)) {
	let mut sensor = match port.open() {
		Ok(s) => s,
		Err(e) => return tell(Event::Gone(e)),
	};
	tell(Event::Ready(sensor.about().clone()));
	let mut current = None;
	loop {
		let order = match current {
			Some(_) => inbox.try_recv(),
			None => inbox.recv_timeout(Duration::from_secs(1)).map_err(|e| match e {
				RecvTimeoutError::Timeout => TryRecvError::Empty,
				RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
			}),
		};
		let step = match order {
			Ok((number, interval)) => {
				current = Some(number);
				sensor.start(interval).map(|()| None)
			}
			Err(TryRecvError::Disconnected) => {
				// Nobody listens any more, and a device that is gone needs no stop.
				let _ = sensor.stop();
				return;
			}
			Err(TryRecvError::Empty) => sensor.next(TURN),
		};
		match (step, current) {
			(Ok(Some(r)), Some(number)) => tell(Event::Reading(number, r)),
			(Ok(_), _) => {}
			(Err(e), _) => return tell(Event::Gone(e)),
		}
	}
}
