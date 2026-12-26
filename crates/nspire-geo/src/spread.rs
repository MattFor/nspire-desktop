//! The same work on many things, over the processors.

use std::panic::resume_unwind;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, Builder};

/// The threads that long work may take: one processor stays free, but there is always one thread.
pub fn processors() -> usize {
	static ALL: OnceLock<usize> = OnceLock::new();
	let all = *ALL.get_or_init(|| thread::available_parallelism().map_or(1, |n| n.get()));
	(all - 1).max(1)
}

/// `f` of each of `items`, in their order, on at most `most` threads, this one among them: a computer with two
/// processors does it all on this thread.
pub fn spread<T: Sync, R: Send>(items: &[T], most: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
	let threads = most.min(processors()).min(items.len());
	if threads < 2 {
		return items.iter().map(f).collect();
	}
	let next = AtomicUsize::new(0);
	let work = || {
		let mut done = Vec::new();
		loop {
			let i = next.fetch_add(1, Ordering::Relaxed);
			let Some(item) = items.get(i) else {
				return done;
			};
			done.push((i, f(item)));
		}
	};
	let mut all = thread::scope(|s| {
		// Without a new thread, those that run do its work.
		let others: Vec<_> = (1..threads)
			.map_while(|_| Builder::new().spawn_scoped(s, work).ok())
			.collect();
		let mut all = work();
		for t in others {
			all.extend(t.join().unwrap_or_else(|e| resume_unwind(e)));
		}
		all
	});
	all.sort_unstable_by_key(|(i, _)| *i);
	all.into_iter().map(|(_, r)| r).collect()
}
