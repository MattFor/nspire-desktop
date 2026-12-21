//! Points of interest of `y = f(x)` between two x values: what Graph Trace snaps to and Analyze Graph finds.

/// A point of interest of a curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interest {
	/// `f(x) = 0`.
	Zero,
	/// A local minimum.
	Minimum,
	/// A local maximum.
	Maximum,
	/// Where the curve meets another one.
	Intersection,
	/// Where the curvature changes sign.
	Inflection,
}

impl Interest {
	/// The name TI's Trace shows beside the point (`[str: phoenix/geog]`).
	pub fn name(self) -> &'static str {
		match self {
			Interest::Zero => "zero",
			Interest::Minimum => "minimum",
			Interest::Maximum => "maximum",
			Interest::Intersection => "intersection",
			Interest::Inflection => "inflection point",
		}
	}
}

/// Pieces the range is cut into to find sign changes.
const PIECES: usize = 256;

/// The x of the point of `kind` of `f` between `lo` and `hi` (either order) nearest `lo`. `g` is the other curve
/// of an intersection. `None` where TI says "No zero found within the specified bounds" and the like: a pole or
/// a jump is not a zero, and an end of the range is not an extremum. A curve that only touches has a zero there, and so
/// has one that ends there (`√(x)`).
pub fn locate(kind: Interest, f: &dyn Fn(f64) -> f64, g: Option<&dyn Fn(f64) -> f64>, lo: f64, hi: f64) -> Option<f64> {
	if !(lo.is_finite() && hi.is_finite()) || lo == hi {
		return None;
	}
	let d = (hi - lo) / PIECES as f64;
	// The function whose sign change marks the point, and whether its value there must be near zero.
	let h: Box<dyn Fn(f64) -> f64> = match kind {
		Interest::Zero => Box::new(f),
		Interest::Intersection => {
			let g = g?;
			Box::new(move |x| f(x) - g(x))
		}
		// Slope and curvature from central differences: narrow enough to place the point to about 1e-9 of the
		// range, wide enough to stay above rounding (and never under f64's step at x).
		Interest::Minimum | Interest::Maximum => Box::new(move |x: f64| {
			let e = (d.abs() * 1e-3).max(x.abs() * 1e-12);
			f(x + e) - f(x - e)
		}),
		Interest::Inflection => Box::new(move |x: f64| {
			let e = (d.abs() * 0.05).max(x.abs() * 1e-7);
			f(x - e) - 2.0 * f(x) + f(x + e)
		}),
	};
	let wanted = |a: f64, b: f64| match kind {
		Interest::Minimum => a < 0.0 && b > 0.0,
		Interest::Maximum => a > 0.0 && b < 0.0,
		_ => a * b < 0.0,
	};
	// Slope and curvature run the other way when the range does.
	let dir = if hi > lo { 1.0 } else { -1.0 };
	let flip = |v: f64| {
		if matches!(kind, Interest::Minimum | Interest::Maximum) {
			v * dir
		} else {
			v
		}
	};
	let mut a = flip(h(lo));
	if a == 0.0 && matches!(kind, Interest::Zero | Interest::Intersection) {
		return Some(lo);
	}
	let crosses = matches!(kind, Interest::Zero | Interest::Intersection);
	let mut before = f64::NAN;
	for i in 1..=PIECES {
		let x0 = lo + (i - 1) as f64 * d;
		let x1 = if i == PIECES { hi } else { lo + i as f64 * d };
		let b = flip(h(x1));
		if crosses {
			let touches = before * a > 0.0 && a * b > 0.0 && a.abs() <= before.abs() && a.abs() <= b.abs();
			let x = if touches {
				touch(&h, x0 - d, x1, before.abs().max(b.abs()))
			} else if a.is_finite() != b.is_finite() {
				domain_end(&h, x0, x1)
			} else {
				None
			};
			if x.is_some() {
				return x;
			}
			before = a;
		}
		if a.is_finite() && b.is_finite() && (wanted(a, b) || (b == 0.0 && a != 0.0 && wanted(a, -a))) {
			let x = bisect(&|x| flip(h(x)), x0, x1, a);
			// Halving towards 0 would end at 1e-60; a point that close to the origin is the origin.
			let x = if x.abs() < (hi - lo).abs() * 1e-12 { 0.0 } else { x };
			// A pole or a jump changes sign without passing zero. A zero's value shrinks towards the point, even
			// a ninth root's; a jump's stays the same and a pole's grows.
			let size = |at: [f64; 3]| at.into_iter().map(|v| flip(h(v)).abs()).fold(0.0, f64::max);
			let e = (d.abs() * 1e-6).max(x.abs() * 1e-12);
			if size([x.next_down(), x, x.next_up()]) <= 0.5 * size([x - e, x, x + e]) && f(x).is_finite() {
				return Some(x);
			}
		}
		a = b;
	}
	None
}

/// The first point of interest of `f` after `from`, up to and with `to`: a zero, an extremum or an intersection
/// with one of `others`, the way Trace meets it.
pub fn next_interest(
	f: &dyn Fn(f64) -> f64,
	others: &[&dyn Fn(f64) -> f64],
	from: f64,
	to: f64,
) -> Option<(f64, Interest)> {
	// Not the point Trace is on.
	let start = from + (to - from) * 1e-9;
	let mut found = Vec::new();
	for kind in [Interest::Zero, Interest::Minimum, Interest::Maximum] {
		found.extend(locate(kind, f, None, start, to).map(|x| (x, kind)));
	}
	for g in others {
		found.extend(locate(Interest::Intersection, f, Some(*g), start, to).map(|x| (x, Interest::Intersection)));
	}
	found
		.into_iter()
		.min_by(|a, b| (a.0 - from).abs().total_cmp(&(b.0 - from).abs()))
}

/// Where |h| is least between `a` and `b`, when it is 0 there but for rounding; `size` is |h| at the ends.
fn touch(h: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64, size: f64) -> Option<f64> {
	let range = (b - a).abs();
	for _ in 0..80 {
		let (m, n) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
		if h(m).abs() <= h(n).abs() {
			b = n;
		} else {
			a = m;
		}
	}
	let x = (a + b) / 2.0;
	// Around a double root the values are lost in rounding: the shortest number in there is the root, if one is.
	let unit = 10f64.powf((range * 1e-6).log10().floor());
	let short = (x / unit).round() * unit;
	let x = if h(short).abs() <= h(x).abs() { short } else { x };
	(h(x).abs() <= 1e-9 * size).then_some(x)
}

/// The end of the domain of `h` between `a` and `b`, one of which is outside it, when `h` is 0 there.
fn domain_end(h: &dyn Fn(f64) -> f64, a: f64, b: f64) -> Option<f64> {
	let (mut inside, mut outside) = if h(a).is_finite() { (a, b) } else { (b, a) };
	let (start, size) = (inside, h(inside).abs());
	for _ in 0..200 {
		let m = (inside + outside) / 2.0;
		if m == inside || m == outside {
			break;
		}
		if h(m).is_finite() {
			inside = m;
		} else {
			outside = m;
		}
	}
	let near_zero = inside.abs() < (start - outside).abs() * 1e-12;
	let x = if near_zero { 0.0 } else { inside };
	// A root leaves about the root of f64's step at the last number it takes.
	(h(x).abs() <= 1e-6 * size).then_some(x)
}

/// Halves `[a, b]` around the sign change of `h` (`ha` = h(a)) down to f64's precision.
fn bisect(h: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64, mut ha: f64) -> f64 {
	for _ in 0..200 {
		let m = (a + b) / 2.0;
		if m == a || m == b {
			break;
		}
		let hm = h(m);
		if hm == 0.0 {
			return m;
		}
		if (hm < 0.0) == (ha < 0.0) {
			(a, ha) = (m, hm);
		} else {
			b = m;
		}
	}
	(a + b) / 2.0
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::f64::consts::{FRAC_PI_2, PI};

	fn near(got: Option<f64>, want: f64) -> bool {
		got.is_some_and(|x| (x - want).abs() < 1e-7)
	}

	#[test]
	fn each_kind_on_sin() {
		let f = |x: f64| x.sin();
		assert!(near(locate(Interest::Zero, &f, None, 2.9, 3.6), PI));
		assert!(near(locate(Interest::Minimum, &f, None, 4.0, 5.5), 3.0 * FRAC_PI_2));
		assert!(near(locate(Interest::Maximum, &f, None, -5.3, -4.2), -3.0 * FRAC_PI_2));
		assert!(near(locate(Interest::Inflection, &f, None, -4.0, -2.5), -PI));
		let half = |_: f64| 0.5;
		assert!(near(
			locate(Interest::Intersection, &f, Some(&half), 0.2, 1.0),
			PI / 6.0
		));
		// Bounds in either order; the point nearest the first one.
		assert!(near(locate(Interest::Maximum, &f, None, -4.2, -5.3), -3.0 * FRAC_PI_2));
		assert!(near(locate(Interest::Zero, &f, None, 7.0, -1.0), 2.0 * PI));
		assert_eq!(locate(Interest::Zero, &f, None, -0.15, 0.15), Some(0.0));
	}

	#[test]
	fn nothing_found() {
		let f = |x: f64| x.sin();
		assert_eq!(locate(Interest::Zero, &f, None, 0.5, 2.5), None);
		assert_eq!(
			locate(Interest::Maximum, &f, None, 2.0, 4.0),
			None,
			"an end is not a maximum"
		);
		assert_eq!(
			locate(Interest::Intersection, &f, None, 0.0, 1.0),
			None,
			"no other curve"
		);
		// A pole changes sign but is no zero.
		let pole = |x: f64| 1.0 / (x - 2.0);
		assert_eq!(locate(Interest::Zero, &pole, None, 1.0, 3.0), None);
		assert_eq!(locate(Interest::Zero, &|_| f64::NAN, None, 1.0, 3.0), None);
		// Nor does a jump (defects row 73): floor(x) − 0.5, a step from −1e-6 to 1, floor(x) against 0.5.
		let step = |x: f64| x.floor() - 0.5;
		assert_eq!(locate(Interest::Zero, &step, None, 0.5, 1.5), None);
		let small = |x: f64| if x < 1.0 { -1e-6 } else { 1.0 };
		assert_eq!(locate(Interest::Zero, &small, None, 0.5, 1.5), None);
		let floor = |x: f64| x.floor();
		let half = |_: f64| 0.5;
		assert_eq!(locate(Interest::Intersection, &floor, Some(&half), 0.5, 1.5), None);
		// sign(x) jumps at 0 (TI's sign(0) is ±1); tan has a pole at π/2 and no zero in 1…2.
		assert_eq!(locate(Interest::Zero, &f64::signum, None, -1.0, 1.0), None);
		assert_eq!(locate(Interest::Zero, &f64::tan, None, 1.0, 2.0), None);
		assert_eq!(locate(Interest::Zero, &|x: f64| 1.0 / x, None, -1.0, 1.0), None);
	}

	/// Zeros steeper than a cube root are still zeros (defects row 79): fifth, seventh and ninth roots of x − 2,
	/// and tan at π.
	#[test]
	fn steep_zeros() {
		for n in [5, 7, 9] {
			let root = move |x: f64| (x - 2.0).signum() * (x - 2.0).abs().powf(1.0 / f64::from(n));
			assert!(near(locate(Interest::Zero, &root, None, 1.5, 2.6), 2.0), "root {n}");
		}
		assert!(near(locate(Interest::Zero, &f64::tan, None, 3.0, 3.3), PI));
		assert_eq!(locate(Interest::Minimum, &|_| 1.0, None, 1.0, 3.0), None, "flat");
	}

	#[test]
	fn trace_meets_points_in_its_direction() {
		let f = |x: f64| x.sin();
		let half = |_: f64| 0.5;
		let others: [&dyn Fn(f64) -> f64; 1] = [&half];
		assert_eq!(next_interest(&f, &others, 0.0, 0.3), None, "x = 0 is where Trace is");
		let (x, kind) = next_interest(&f, &others, 0.3, 0.6).expect("intersection");
		assert!((x - PI / 6.0).abs() < 1e-7 && kind == Interest::Intersection);
		let (x, kind) = next_interest(&f, &others, 1.5, 1.8).expect("maximum");
		assert!((x - FRAC_PI_2).abs() < 1e-7 && kind == Interest::Maximum);
		let (x, kind) = next_interest(&f, &others, 3.3, 3.0).expect("zero, going left");
		assert!((x - PI).abs() < 1e-7 && kind == Interest::Zero);
		assert_eq!(kind.name(), "zero");
	}
}
