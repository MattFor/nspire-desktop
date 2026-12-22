//! Which conic a relation in x and y is, and what Analyze Conics shows of it.

use nspire_doc::apps::{ConicPart, coordinate_text};
use nspire_geo::{Conic, Line, Pt, conic_of};
use nspire_math::format::DisplayDigits;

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

/// The points, lines and segments an item shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shapes {
	/// Drawn as dots.
	pub points: Vec<Pt>,
	/// Drawn across the page, each with its equation.
	pub lines: Vec<Line>,
	/// Drawn between their ends.
	pub segments: Vec<[Pt; 2]>,
}

/// What `part` of `c` shows; a radius goes along the unit vector `along`.
pub fn shapes(c: Conic, part: ConicPart, along: Pt) -> Shapes {
	let points = |points: Vec<Pt>| Shapes {
		points,
		..Shapes::default()
	};
	let lines = |lines: Vec<Line>| Shapes {
		lines,
		..Shapes::default()
	};
	match part {
		ConicPart::Center => points(c.centre().into_iter().collect()),
		ConicPart::Vertices => points(c.vertices()),
		ConicPart::Foci => points(c.foci()),
		ConicPart::Axes => lines(c.symmetry()),
		ConicPart::Directrix => lines(c.directrices()),
		ConicPart::Asymptotes => lines(c.asymptotes()),
		ConicPart::LatusRectum => Shapes {
			segments: c.latus_recta(),
			..Shapes::default()
		},
		ConicPart::Radius => match (c.centre(), c.radius()) {
			(Some(m), Some(r)) => {
				let end = m + along * r;
				Shapes {
					points: vec![m, end],
					segments: vec![[m, end]],
					..Shapes::default()
				}
			}
			_ => Shapes::default(),
		},
		ConicPart::Eccentricity => Shapes::default(),
	}
}

/// The number `part` shows.
pub fn value(c: Conic, part: ConicPart) -> Option<f64> {
	match part {
		ConicPart::Radius => c.radius(),
		ConicPart::Eccentricity => Some(c.eccentricity()),
		_ => None,
	}
}

/// Whether `c` has a `part`: no foci on a circle, no centre on a parabola.
pub fn has(c: Conic, part: ConicPart) -> bool {
	value(c, part).is_some() || shapes(c, part, Pt::new(1.0, 0.0)) != Shapes::default()
}

/// The equation of a line, its numbers as fractions where they are: `y=1/2*x-3`, `x=5`.
pub fn equation((p, d): Line) -> String {
	let size = p.len().max(1.0);
	if d.x.abs() <= 1e-9 * d.len() {
		return format!("x={}", number(p.x, size));
	}
	let slope = d.y / d.x;
	let at_zero = p.y - slope * p.x;
	let m = number(slope, 1.0);
	let constant = number(at_zero.abs(), size);
	let sign = if at_zero < 0.0 { "-" } else { "+" };
	match (m.as_str(), constant.as_str()) {
		("0", c) => format!("y={}{c}", if at_zero < 0.0 && c != "0" { "\u{2212}" } else { "" }),
		(m, c) => {
			let along = match m {
				"1" => "x".to_owned(),
				"\u{2212}1" => "\u{2212}x".to_owned(),
				m => format!("{m}*x"),
			};
			if c == "0" {
				format!("y={along}")
			} else {
				format!("y={along}{sign}{c}")
			}
		}
	}
}

/// The length of a segment as TI writes it, `8/3 u`, and its middle, where it stands.
pub fn length([a, b]: [Pt; 2]) -> (String, [f64; 2]) {
	let size = a.dist(b);
	let middle = a + (b - a) * 0.5;
	(format!("{} u", number(size, size.max(1.0))), [middle.x, middle.y])
}

/// `v` as a fraction with a small denominator, else with four digits; `size` is what rounding is measured against.
fn number(v: f64, size: f64) -> String {
	for q in 1..=100u32 {
		let p = v * f64::from(q);
		if (p - p.round()).abs() <= 1e-9 * size * f64::from(q) && p.abs() < 1e9 {
			let p = p.round() as i64;
			let sign = if p < 0 { "\u{2212}" } else { "" };
			let p = p.unsigned_abs();
			return if q == 1 {
				format!("{sign}{p}")
			} else {
				format!("{sign}{p}/{q}")
			};
		}
	}
	coordinate_text(v, DisplayDigits::FloatN(4)).replace('-', "\u{2212}")
}

/// Where the equation of `line` stands: on it at x of `at`, an upright line's beside y of `at`; `x` is the window's.
pub fn on_line((p, d): Line, at: [f64; 2], x: [f64; 2]) -> [f64; 2] {
	if d.x.abs() <= 1e-9 * d.len() {
		return [p.x, at[1]];
	}
	let at_x = at[0].clamp(x[0], x[1]);
	[at_x, p.y + (at_x - p.x) * d.y / d.x]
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

	#[test]
	fn equations_of_lines_and_parts_of_conics() {
		let line = |x: f64, y: f64, dx: f64, dy: f64| equation((Pt::new(x, y), Pt::new(dx, dy)));
		assert_eq!(line(0.0, 0.0, 2.0, -1.0), "y=\u{2212}1/2*x");
		assert_eq!(line(0.0, 0.0, 1.0, 1.0), "y=x");
		assert_eq!(line(1.0, 0.0, 0.0, 3.0), "x=1");
		assert_eq!(line(4.0, -2.0, -1.0, 0.0), "y=\u{2212}2");
		assert_eq!(line(1.0, 0.0, 3.0, 1.0), "y=1/3*x-1/3");
		assert_eq!(line(0.0, 2f64.sqrt(), 1.0, 0.0), "y=1.414");
		let circle = of(|x, y| (x + 5.0).powi(2) + (y - 3.0).powi(2) - 4.0).expect("a circle");
		assert!(has(circle, ConicPart::Radius) && has(circle, ConicPart::Center));
		assert!(!has(circle, ConicPart::Foci) && !has(circle, ConicPart::Asymptotes));
		let s = shapes(circle, ConicPart::Radius, Pt::new(0.0, -1.0));
		assert!(s.points[1].dist(Pt::new(-5.0, 1.0)) < 1e-9);
		let parabola = of(|x, y| y - x * x / 4.0 + 3.0).expect("a parabola");
		assert_eq!(value(parabola, ConicPart::Eccentricity), Some(1.0));
		assert!(!has(parabola, ConicPart::Center));
		assert_eq!(
			on_line((Pt::new(0.0, 1.0), Pt::new(1.0, 1.0)), [2.0, 9.0], [-10.0, 10.0]),
			[2.0, 3.0]
		);
	}
}
