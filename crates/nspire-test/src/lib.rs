//! Helpers for the tests of this workspace.

use std::time::Duration;

/// [`std::time::Instant`] in CPU time of the calling thread. A budget for work on one thread measured in it holds on
/// a busy machine (parallel builds, a shared CI runner), where wall-clock time also counts the waits for a core.
#[derive(Clone, Copy, Debug)]
pub struct CpuInstant(Duration);

impl CpuInstant {
	/// The CPU time this thread has used up to now.
	pub fn now() -> Self {
		let stat = std::fs::read_to_string("/proc/thread-self/schedstat").expect("/proc/thread-self/schedstat");
		let ns = stat.split_whitespace().next().and_then(|n| n.parse().ok());
		Self(Duration::from_nanos(ns.expect("run time in schedstat")))
	}

	/// The CPU time used since. Ask on the thread that took the start.
	pub fn elapsed(&self) -> Duration {
		Self::now().0 - self.0
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn work_counts_and_waiting_does_not() {
		let start = CpuInstant::now();
		std::thread::sleep(Duration::from_millis(200));
		assert!(start.elapsed() < Duration::from_millis(100));
		while start.elapsed() < Duration::from_millis(120) {}
	}
}
