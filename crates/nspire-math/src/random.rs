//! TI's random numbers: after `RandSeed n` the sequence of a handheld.
//!
//! L'Ecuyer's combined generator (Communications of the ACM 31, 1988) with the start values TI makes of the seed.
//! Checked against the reference guide (`RandSeed 1147` gives 0.158206) and recorded answers of TI's software.

use std::cell::Cell;

const M1: i64 = 2_147_483_563;
const M2: i64 = 2_147_483_399;

/// A sequence of random numbers.
#[derive(Debug)]
pub struct Random(Cell<(i64, i64)>);

impl Default for Random {
	/// A sequence of its own at each start.
	fn default() -> Self {
		let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
		let r = Random(Cell::new((0, 0)));
		r.seed(now.map_or(1, |d| {
			1 + i64::from(d.subsec_nanos()) + d.as_secs().cast_signed() % 1_000_000_000
		}));
		r
	}
}

impl Random {
	/// `RandSeed n`; 0 gives the sequence of a handheld after a reset.
	pub fn seed(&self, n: i64) {
		self.0.set(if n == 0 {
			(12_345, 67_890)
		} else {
			((40_014 * (n % M1)).rem_euclid(M1), n.rem_euclid(M2))
		});
	}

	/// The next number, from 0 to 1.
	pub fn draw(&self) -> f64 {
		let (a, b) = self.0.get();
		let (a, b) = (a * 40_014 % M1, b * 40_692 % M2);
		self.0.set((a, b));
		let r = (a - b) as f64 / M1 as f64;
		if r < 0.0 { r + 1.0 } else { r }
	}

	/// Where the sequence stands, for [`Random::back`].
	pub fn place(&self) -> (i64, i64) {
		self.0.get()
	}

	/// Goes back to an earlier place, so that an answer given up half way leaves the sequence as it was.
	pub fn back(&self, place: (i64, i64)) {
		self.0.set(place);
	}

	/// A whole number from `lo` to `hi`.
	pub fn whole(&self, lo: f64, hi: f64) -> f64 {
		lo + ((hi - lo + 1.0) * self.draw()).floor()
	}

	/// A number of the standard normal distribution (Marsaglia's polar method).
	pub fn normal(&self) -> f64 {
		loop {
			let (u, w) = (2.0 * self.draw() - 1.0, 2.0 * self.draw() - 1.0);
			let s = u * u + w * w;
			if s < 1.0 && s > 0.0 {
				return w * (-2.0 * s.ln() / s).sqrt();
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What TI's software and the reference guide give.
	#[test]
	fn the_sequence_of_ti() {
		let r = Random::default();
		let six = |x: f64| (x * 1e6).round() / 1e6;
		r.seed(1147);
		assert_eq!(six(r.draw()), 0.158_206);
		r.seed(1);
		let first: Vec<f64> = (0..8).map(|_| six(r.draw())).collect();
		assert_eq!(
			first,
			[
				0.745_561, 0.855_901, 0.225_36, 0.469_229, 0.686_69, 0.084_924, 0.080_063, 0.621_908
			]
		);
		for n in [0, -5, i64::MAX, i64::MIN, M1, M2] {
			r.seed(n);
			assert!((0..100).all(|_| (0.0..1.0).contains(&r.draw())), "{n}");
		}
	}

	#[test]
	fn a_place_comes_back() {
		let r = Random::default();
		let place = r.place();
		let a = [r.draw(), r.normal(), r.whole(1.0, 6.0)];
		r.back(place);
		assert_eq!(a, [r.draw(), r.normal(), r.whole(1.0, 6.0)]);
		assert!((0..200).all(|_| (1.0..=6.0).contains(&r.whole(1.0, 6.0))));
	}
}
