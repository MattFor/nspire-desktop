//! Which conic a relation in x and y is.

use nspire_geo::{Conic, conic_of};

/// The conic `value(x, y) = 0`; `None` when `value` is no polynomial of degree two in x and y, or its curve is no
/// conic (a line, two lines, nothing).
pub fn of(value: impl Fn(f64, f64) -> f64) -> Option<Conic> {
	let f = value(0.0, 0.0);
	let at = |x: f64, y: f64| value(x, y) - f;
	let (right, left, up, down) = (at(1.0, 0.0), at(-1.0, 0.0), at(0.0, 1.0), at(0.0, -1.0));
	let (a, d) = ((right + left) / 2.0, (right - left) / 2.0);
	let (c, e) = ((up + down) / 2.0, (up - down) / 2.0);
	let k = [a, at(1.0, 1.0) - a - c - d - e, c, d, e, f];
	// The same polynomial everywhere, not only at those six points.
	let holds = [(3.0, -2.0), (-7.0, 5.0), (0.5, 11.0), (-13.0, -0.25), (40.0, 30.0)]
		.iter()
		.all(|&(x, y)| {
			let terms = [k[0] * x * x, k[1] * x * y, k[2] * y * y, k[3] * x, k[4] * y, k[5]];
			let size = terms.iter().fold(0.0f64, |m, t| m.max(t.abs()));
			(terms.iter().sum::<f64>() - value(x, y)).abs() <= 1e-9 * size
		});
	// What rounding left of a coefficient that is 0.
	let size = k.iter().fold(0.0f64, |m, v| m.max(v.abs()));
	let k = k.map(|v| if v.abs() < 1e-13 * size { 0.0 } else { v });
	holds.then(|| conic_of(k)).flatten()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn conics_are_told_from_other_curves() {
		let c = of(|x, y| x * x + y * y - 9.0).expect("a circle");
		assert!((c.radius().expect("a radius") - 3.0).abs() < 1e-12);
		assert!(matches!(of(|x, y| x * y - 1.0), Some(Conic::Hyperbola { .. })));
		assert!(matches!(of(|x, y| y - x * x / 4.0 + 3.0), Some(Conic::Parabola { .. })));
		let tall = of(|x, y| (x - 1.0).powi(2) / 4.0 + (y + 2.0).powi(2) / 9.0 - 1.0).expect("an ellipse");
		assert!((tall.eccentricity() - 5f64.sqrt() / 3.0).abs() < 1e-9);
		assert_eq!(of(|x, y| y - x), None);
		assert_eq!(of(|x, y| y - x.sin()), None);
		assert_eq!(of(|x, y| y - x.powi(3)), None);
		assert_eq!(of(|x, y| x.abs() + y * y - 1.0), None);
		assert_eq!(of(|_, _| f64::NAN), None);
	}
}
