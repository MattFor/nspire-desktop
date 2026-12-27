//! The clock: std's, or on a web page the one that the page sets, as `wasm32-unknown-unknown` has none.

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

#[cfg(target_arch = "wasm32")]
pub use web::{Instant, set};

#[cfg(target_arch = "wasm32")]
mod web {
	use std::sync::OnceLock;
	use std::time::Duration;

	static NOW: OnceLock<fn() -> f64> = OnceLock::new();

	/// Sets the clock: milliseconds since 1970.
	pub fn set(now: fn() -> f64) {
		let _ = NOW.set(now);
	}

	/// `std::time::Instant` for a web page: milliseconds since 1970, 0 without a clock.
	#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
	pub struct Instant(f64);

	impl Instant {
		/// The time now.
		pub fn now() -> Self {
			Instant(NOW.get().map_or(0.0, |now| now()))
		}

		/// The time since then.
		pub fn elapsed(&self) -> Duration {
			Self::now().checked_duration_since(*self).unwrap_or_default()
		}

		/// `None` when `earlier` is later.
		pub fn checked_duration_since(&self, earlier: Self) -> Option<Duration> {
			Duration::try_from_secs_f64((self.0 - earlier.0) / 1000.0).ok()
		}

		pub(crate) fn seed(self) -> i64 {
			self.0 as i64
		}
	}

	impl std::ops::Add<Duration> for Instant {
		type Output = Self;

		fn add(self, d: Duration) -> Self {
			Instant(self.0 + d.as_secs_f64() * 1000.0)
		}
	}
}
