//! TI's random numbers: after `RandSeed n` the sequence of a handheld.
//!
//! L'Ecuyer's combined generator (Communications of the ACM 31, 1988). The start values and the scale are those that
//! give the answers of TI's software for eight seeds, and of the reference guide (`RandSeed 1147`: 0.158206).

use std::cell::Cell;

const M1: i64 = 2_147_483_563;
const M2: i64 = 2_147_483_399;
const SCALE: f64 = 4.656_613_059_555e-10;

/// A sequence of random numbers.
#[derive(Debug)]
pub struct Random(Cell<(i64, i64)>);

impl Default for Random {
	/// A sequence of its own at each start.
	fn default() -> Self {
		let r = Random(Cell::new((0, 0)));
		#[cfg(not(target_arch = "wasm32"))]
		{
			let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
			r.seed(now.map_or(1, |d| {
				1 + i64::from(d.subsec_nanos()) + d.as_secs().cast_signed() % 1_000_000_000
			}));
		}
		#[cfg(target_arch = "wasm32")]
		r.seed(1 + crate::clock::Instant::now().seed());
		r
	}
}

impl Random {
	/// `RandSeed n`: −5 is as 5, and 0 gives the sequence of a handheld after a reset.
	pub fn seed(&self, n: i64) {
		let n = n.saturating_abs();
		self.0.set(if n == 0 {
			(12_345, 67_890)
		} else {
			(40_014 * (n % M1) % M1, n % M2)
		});
	}

	/// The next number, from 0 to 1.
	pub fn draw(&self) -> f64 {
		let (a, b) = self.0.get();
		let (a, b) = (a * 40_014 % M1, b * 40_692 % M2);
		self.0.set((a, b));
		let z = if a > b { a - b } else { a - b + M1 - 1 };
		z as f64 * SCALE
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

	/// What TI's software gives.
	#[test]
	fn the_sequence_of_ti() {
		let r = Random::default();
		let near = |x: f64, want: f64| assert!((x - want).abs() < 1e-14, "{x}, not {want}");
		for (seed, want) in [
			(1147, 0.158_205_971_403_67),
			(0, 0.943_597_402_492_13),
			(5, 0.727_803_862_462_47),
			(-5, 0.727_803_862_462_47),
			(2, 0.491_121_545_077_9),
		] {
			r.seed(seed);
			near(r.draw(), want);
		}
		r.seed(1);
		for want in [
			0.745_560_772_771_22,
			0.855_900_597_109_18,
			0.225_360_061_684_82,
			0.469_229_187_980_57,
			0.686_690_213_649_4,
			0.084_924_133_635_719,
			0.080_063_066_857_51,
			0.621_907_917_541_73,
		] {
			near(r.draw(), want);
		}
		for n in [0, i64::MAX, i64::MIN, M1, M2] {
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
