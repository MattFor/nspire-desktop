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

/// The equation of a line of a conic around `centre`, its numbers exact where they are: `y=1/2*x-3`, `x=√(13)+1`.
pub fn equation((p, d): Line, centre: Pt) -> String {
	let size = p.len().max(1.0);
	if d.x.abs() <= 1e-9 * d.len() {
		return format!("x={}", number(p.x, centre.x, size));
	}
	if d.y.abs() <= 1e-9 * d.len() {
		return format!("y={}", number(p.y, centre.y, size));
	}
	let slope = d.y / d.x;
	let at_zero = p.y - slope * p.x;
	let along = match number(slope, 0.0, 1.0).as_str() {
		"1" => "x".to_owned(),
		"\u{2212}1" => "\u{2212}x".to_owned(),
		m => format!("{m}*x"),
	};
	let sign = if at_zero < 0.0 { "-" } else { "+" };
	match number(at_zero.abs(), 0.0, size).as_str() {
		"0" => format!("y={along}"),
		c => format!("y={along}{sign}{c}"),
	}
}

/// The length of a segment as TI writes it, `8/3 u`, and its middle, where it stands.
pub fn length([a, b]: [Pt; 2]) -> (String, [f64; 2]) {
	let size = a.dist(b);
	let middle = a + (b - a) * 0.5;
	(format!("{} u", number(size, 0.0, size.max(1.0))), [middle.x, middle.y])
}

/// A point of a conic around `centre` as TI's Auto writes it, `(√(13)+1, 2)`; `None` when a coordinate has no such form.
pub fn point(p: Pt, centre: Pt) -> Option<String> {
	let size = p.len().max(1.0);
	let (x, y) = (exact(p.x, centre.x, size)?, exact(p.y, centre.y, size)?);
	Some(format!("({x}, {y})"))
}

/// [`exact`], else four digits.
fn number(v: f64, centre: f64, size: f64) -> String {
	exact(v, centre, size).unwrap_or_else(|| {
		nspire_math::chars::to_unicode(&coordinate_text(v, DisplayDigits::FloatN(4))).replace('-', "\u{2212}")
	})
}

/// `v` as TI's Auto writes it: a fraction with a small denominator, or such a root beside `centre`: `√(13)/3`,
/// `1-9*√(13)/13`. `size` is what rounding is measured against.
pub fn exact(v: f64, centre: f64, size: f64) -> Option<String> {
	let fraction = |v: f64| {
		let (p, q) = ratio(v, 1e-9 * size)?;
		let sign = if p < 0 { "\u{2212}" } else { "" };
		Some(format!("{sign}{}", over(&p.unsigned_abs().to_string(), q)))
	};
	if let Some(text) = fraction(v) {
		return Some(text);
	}
	let beside = fraction(centre)?;
	let d = v - centre;
	// √(p/q) = √(p·q)/q, and the largest square goes before the root.
	let (p, q) = ratio(d * d, 1e-11 * (d * d).max(1.0)).filter(|r| r.0 < 1_000_000)?;
	let n = p * q;
	let k = (1..=n).take_while(|k| k * k <= n).filter(|k| n % (k * k) == 0).last()?;
	let common = (1..=q).rev().find(|g| k % g == 0 && q % g == 0)?;
	let root = format!("√({})", n / (k * k));
	let root = match k / common {
		1 => root,
		k => format!("{k}*{root}"),
	};
	let root = over(&root, q / common);
	Some(match (beside.as_str(), beside.strip_prefix('\u{2212}')) {
		("0", _) if d < 0.0 => format!("\u{2212}{root}"),
		("0", _) => root,
		(m, _) if d < 0.0 => format!("{m}-{root}"),
		(_, Some(m)) => format!("{root}-{m}"),
		(m, None) => format!("{root}+{m}"),
	})
}

/// The fraction `v` is, but for `error`.
fn ratio(v: f64, error: f64) -> Option<(i64, i64)> {
	(1..=100).find_map(|q: i32| {
		let p = v * f64::from(q);
		let near = (p - p.round()).abs() <= error * f64::from(q) && p.abs() < 1e9;
		near.then(|| (p.round() as i64, i64::from(q)))
	})
}

fn over(p: &str, q: i64) -> String {
	if q == 1 { p.to_owned() } else { format!("{p}/{q}") }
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
		let line = |x: f64, y: f64, dx: f64, dy: f64| equation((Pt::new(x, y), Pt::new(dx, dy)), Pt::new(1.0, 2.0));
		assert_eq!(line(0.0, 0.0, 2.0, -1.0), "y=\u{2212}1/2*x");
		assert_eq!(line(0.0, 0.0, 1.0, 1.0), "y=x");
		assert_eq!(line(1.0, 0.0, 0.0, 3.0), "x=1");
		assert_eq!(line(4.0, -2.0, -1.0, 0.0), "y=\u{2212}2");
		assert_eq!(line(1.0, 0.0, 3.0, 1.0), "y=1/3*x-1/3");
		assert_eq!(line(0.0, 2f64.cbrt(), 1.0, 0.0), "y=1.26");
		assert_eq!(line(5.0, 2.0 - 5f64.sqrt(), 1.0, 0.0), "y=2-√(5)");
		// TI's own texts for (x-1)²/3²-(y-2)²/2²=1.
		let hyperbola = of(|x, y| (x - 1.0).powi(2) / 9.0 - (y - 2.0).powi(2) / 4.0 - 1.0).expect("a hyperbola");
		let centre = hyperbola.centre().expect("a centre");
		let mut texts: Vec<String> = Vec::new();
		for part in [
			ConicPart::Foci,
			ConicPart::Directrix,
			ConicPart::Asymptotes,
			ConicPart::LatusRectum,
		] {
			let s = shapes(hyperbola, part, Pt::new(1.0, 0.0));
			texts.extend(s.points.iter().filter_map(|p| point(*p, centre)));
			texts.extend(s.lines.iter().map(|l| equation(*l, centre)));
			texts.extend(s.segments.iter().map(|s| length(*s).0));
		}
		texts.sort();
		let mut want = [
			"(√(13)+1, 2)",
			"(1-√(13), 2)",
			"x=9*√(13)/13+1",
			"x=1-9*√(13)/13",
			"y=\u{2212}2/3*x+8/3",
			"y=2/3*x+4/3",
			"8/3 u",
			"8/3 u",
		];
		want.sort_unstable();
		assert_eq!(texts, want);
		let e = value(hyperbola, ConicPart::Eccentricity).expect("a number");
		assert_eq!(exact(e, 0.0, 1.0).as_deref(), Some("√(13)/3"));
		assert_eq!(
			exact(-3.0 - 8f64.sqrt(), -3.0, 6.0).as_deref(),
			Some("\u{2212}3-2*√(2)")
		);
		assert_eq!(exact(0.5f64.sqrt() - 3.0, -3.0, 6.0).as_deref(), Some("√(2)/2-3"));
		assert_eq!(exact(std::f64::consts::PI, 0.0, 1.0), None);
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
