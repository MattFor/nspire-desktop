//! TI compatibility mode: with it on, known errors of TI's software 6.3 come back, so that answers match a handheld.
//! `docs/ti-bugs.md` lists them.

use crate::commands::distributions::ln_gamma;
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);

/// Turn the mode on or off for every engine of this process. It starts off.
pub fn set(on: bool) {
	ON.store(on, Ordering::Relaxed);
}

/// Whether the mode is on.
pub fn on() -> bool {
	ON.load(Ordering::Relaxed)
}

/// TI ends its continued fractions after this many steps, or at a smaller change than [`SETTLED`]. Large degrees of
/// freedom need more.
const STEPS: u32 = 100;
const SETTLED: f64 = 3e-7;

/// A continued fraction by Lentz's method from its first values `c` and `d`; `step(m)` gives the terms `(a, b)` of step
/// `m`.
fn fraction<const N: usize>(mut c: f64, mut d: f64, step: impl Fn(f64) -> [(f64, f64); N]) -> f64 {
	let mut h = d;
	for m in 1..=STEPS {
		let mut change = 1.0;
		for (a, b) in step(f64::from(m)) {
			d = 1.0 / (a * d + b);
			c = b + a / c;
			change = c * d;
			h *= change;
		}
		if (change - 1.0).abs() < SETTLED {
			break;
		}
	}
	h
}

/// TI's upper incomplete gamma function `Q(a, x)` for `x ≥ a`.
pub(crate) fn gamma_q(a: f64, x: f64) -> f64 {
	let b = x + 1.0 - a;
	let h = fraction(f64::INFINITY, 1.0 / b, |m| [(-m * (m - a), b + 2.0 * m)]);
	(a * x.ln() - x - ln_gamma(a)).exp() * h
}

/// TI's incomplete beta function `I_x(a, b)` for x between 0 and 1.
pub(crate) fn beta_i(a: f64, b: f64, x: f64) -> f64 {
	let front = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
	let part = |a: f64, b: f64, x: f64| {
		let even = |m: f64| m * (b - m) * x / ((a - 1.0 + 2.0 * m) * (a + 2.0 * m));
		let odd = |m: f64| -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 1.0 + 2.0 * m));
		front / a
			* fraction(1.0, 1.0 / (1.0 - (a + b) * x / (a + 1.0)), |m| {
				[(even(m), 1.0), (odd(m), 1.0)]
			})
	};
	if x < (a + 1.0) / (a + b + 2.0) {
		part(a, b, x)
	} else {
		1.0 - part(b, a, 1.0 - x)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn fractions_stop_as_in_ti() {
		// χ²Cdf(0,1ᴇ6,1ᴇ6) and FCdf(0,1,1ᴇ6,1ᴇ6) of TI 6.3 are 0.33005525530401 and 0.51737032581245.
		assert!((1.0 - gamma_q(5e5, 5e5) - 0.330_055_255).abs() < 1e-6);
		assert!((1.0 - beta_i(5e5, 5e5, 0.5) - 0.517_370_326).abs() < 1e-6);
		// Small ones settle first: the median of F with 4 and 4 degrees of freedom, and ℯ^(−3).
		assert!((beta_i(2.0, 2.0, 0.5) - 0.5).abs() < 1e-7);
		assert!((gamma_q(1.0, 3.0) - (-3f64).exp()).abs() < 1e-7);
	}
}
