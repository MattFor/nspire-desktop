//! Sampling `y = f(x)` for drawing.

use crate::Window;

/// Points of a curve in graph units, drawn as one polyline.
pub type Segment = Vec<(f64, f64)>;

/// Halvings that locate a break: to 2⁻⁴⁰ of a pixel column, or the precision of `f64`.
const HALVINGS: usize = 40;

/// Samples `f` across `window` for a drawing `columns` pixels wide: one point per pixel column, the curve broken
/// where `f` is undefined (not finite) or jumps (asymptotes, steps). Each piece runs up to its break, so a curve
/// reaches the window edge next to an asymptote and starts at the end of its domain (`√(x)` at 0).
pub fn sample(f: impl Fn(f64) -> f64, window: &Window, columns: usize) -> Vec<Segment> {
	let y = |x: f64| Some(f(x)).filter(|v| v.is_finite());
	let n = columns.max(2);
	let dx = (window.xmax - window.xmin) / n as f64;
	// A change of more than about three pixels between columns is checked for a jump.
	let steep = (window.ymax - window.ymin) / 64.0;
	let mut out = Vec::new();
	let mut seg = Segment::new();
	let mut prev: Option<(f64, Option<f64>)> = None;
	for i in 0..=n {
		let x = if i == n {
			window.xmax
		} else {
			window.xmin + i as f64 * dx
		};
		let v = y(x);
		match (prev, v) {
			(Some((x0, Some(a))), Some(b)) if (b - a).abs() > steep => {
				if let Some((left, right)) = jump(&y, (x0, a), (x, b), steep) {
					seg.push(left);
					finish(&mut out, &mut seg);
					seg.push(right);
				}
			}
			(Some((x0, Some(_))), None) => {
				seg.push(edge(&y, x0, x));
				finish(&mut out, &mut seg);
			}
			(Some((x0, None)), Some(_)) => seg.push(edge(&y, x, x0)),
			_ => {}
		}
		if let Some(b) = v {
			seg.push((x, b));
		}
		prev = Some((x, v));
	}
	finish(&mut out, &mut seg);
	out
}

fn finish(out: &mut Vec<Segment>, seg: &mut Segment) {
	seg.dedup();
	if seg.len() > 1 {
		out.push(std::mem::take(seg));
	} else {
		seg.clear();
	}
}

/// The last defined point from `inside` (defined) towards `outside` (undefined).
fn edge(y: &impl Fn(f64) -> Option<f64>, mut inside: f64, mut outside: f64) -> (f64, f64) {
	let mut value = y(inside).unwrap_or_default();
	for _ in 0..HALVINGS {
		let m = (inside + outside) / 2.0;
		if m == inside || m == outside {
			break;
		}
		match y(m) {
			Some(v) => (inside, value) = (m, v),
			None => outside = m,
		}
	}
	(inside, value)
}

/// Whether the curve jumps between two columns: halve towards the larger change until the interval is tiny. A
/// change that stays large there is a break; the points on each side of it are returned. A pole without a sign
/// change can be missed; the line it leaves runs outside the window, as both ends are past the same edge.
fn jump(
	y: &impl Fn(f64) -> Option<f64>,
	(mut x0, mut a): (f64, f64),
	(mut x1, mut b): (f64, f64),
	steep: f64,
) -> Option<((f64, f64), (f64, f64))> {
	for _ in 0..HALVINGS {
		let m = (x0 + x1) / 2.0;
		if m == x0 || m == x1 {
			break;
		}
		let Some(v) = y(m) else {
			// Undefined inside: a hole or a pole; end each side at its own edge.
			return Some((edge(y, x0, m), edge(y, x1, m)));
		};
		if (v - a).abs() >= (b - v).abs() {
			(x1, b) = (m, v);
		} else {
			(x0, a) = (m, v);
		}
	}
	((b - a).abs() > steep).then_some(((x0, a), (x1, b)))
}

#[cfg(test)]
mod tests {
	use super::*;

	const W: Window = Window::STANDARD;

	fn no_step_crosses(segs: &[Segment], at: &[f64]) {
		for s in segs {
			for p in s.windows(2) {
				assert!(
					!at.iter().any(|&c| p[0].0 < c && c < p[1].0),
					"a line crosses the break at {at:?}"
				);
			}
		}
	}

	#[test]
	fn smooth_curves_are_one_piece() {
		for f in [
			f64::sin,
			|x: f64| x * x - 3.0,
			|x: f64| x.abs() - 3.0,
			|x: f64| x.powi(9) / 1e8,
		] {
			let segs = sample(f, &W, 320);
			assert_eq!(segs.len(), 1);
			assert_eq!(segs[0].len(), 321);
			assert_eq!((segs[0][0].0, segs[0][320].0), (-10.0, 10.0));
		}
	}

	#[test]
	fn tangent_breaks_at_each_asymptote_and_reaches_the_edges() {
		let poles: Vec<f64> = (-3..3).map(|k| (f64::from(k) + 0.5) * std::f64::consts::PI).collect();
		let segs = sample(f64::tan, &W, 320);
		assert_eq!(segs.len(), poles.len() + 1);
		no_step_crosses(&segs, &poles);
		for s in &segs[1..] {
			assert!(s[0].1 < W.ymin * 100.0, "starts far below the window: {:?}", s[0]);
		}
		for s in &segs[..segs.len() - 1] {
			assert!(s[s.len() - 1].1 > W.ymax * 100.0, "ends far above the window");
		}
	}

	#[test]
	fn poles_with_and_without_a_sign_change() {
		let segs = sample(|x| 1.0 / (x - 2.0), &W, 320);
		assert_eq!(segs.len(), 2);
		assert!(segs[0].last().is_some_and(|p| p.1 < -1e6) && segs[1][0].1 > 1e6);
		let segs = sample(|x| 1.0 / (x * x), &W, 320);
		assert_eq!(segs.len(), 2, "x = 0 is a sample, undefined there");
		// A pole between samples without a sign change may stay joined: the line runs above the window.
		let segs = sample(|x| 1.0 / ((x - 0.01) * (x - 0.01)), &W, 320);
		for p in segs.iter().flat_map(|s| s.windows(2)) {
			if p[0].0 < 0.01 && 0.01 < p[1].0 {
				assert!(
					p[0].1 > W.ymax && p[1].1 > W.ymax,
					"a visible line across the pole: {p:?}"
				);
			}
		}
	}

	#[test]
	fn steps_are_not_joined() {
		let segs = sample(f64::floor, &W, 320);
		assert!(segs.len() >= 19, "{} pieces", segs.len());
		for s in &segs {
			assert!(s.iter().all(|p| p.1 == s[0].1), "one step per piece");
		}
	}

	#[test]
	fn domain_edges_are_found() {
		let segs = sample(f64::sqrt, &W, 320);
		assert_eq!(segs.len(), 1);
		assert!(
			segs[0][0].0 >= 0.0 && segs[0][0].0 < 1e-9,
			"starts at 0: {:?}",
			segs[0][0]
		);
		let segs = sample(f64::ln, &W, 320);
		assert_eq!(segs.len(), 1);
		assert!(segs[0][0].1 < W.ymin, "goes down past the window");
		let segs = sample(|x| (4.0 - x * x).sqrt(), &W, 320);
		assert_eq!(segs.len(), 1);
		let (first, last) = (segs[0][0], segs[0][segs[0].len() - 1]);
		assert!((first.0 + 2.0).abs() < 1e-9 && (last.0 - 2.0).abs() < 1e-9);
	}

	#[test]
	fn nothing_to_draw() {
		assert!(sample(|_| f64::NAN, &W, 320).is_empty());
		assert!(sample(|x| (-1.0 - x * x).sqrt(), &W, 320).is_empty());
	}

	/// Windows from someone else's document (not finite, inverted, empty, narrower than f64 resolves or wider
	/// than it holds): sampling, ticks, labels and zooms end, with a few points per column at most.
	#[test]
	fn hostile_windows_end() {
		let odd = [
			f64::NAN,
			f64::INFINITY,
			f64::NEG_INFINITY,
			0.0,
			5e-324,
			1e-320,
			-1e308,
			f64::MAX,
			3.0,
		];
		let curves: [fn(f64) -> f64; 4] = [f64::tan, |x| 1.0 / x, |x| (x * 1e300).sin(), |x| x.sqrt()];
		for &a in &odd {
			for &b in &odd {
				let w = Window {
					xmin: a,
					xmax: b,
					ymin: b,
					ymax: a,
				};
				for f in curves {
					let points: usize = sample(f, &w, 600).iter().map(Vec::len).sum();
					assert!(points <= 4 * 601, "{w:?}: {points} points");
				}
				let step = crate::tick_step(b - a, 600.0);
				assert!(crate::ticks(a, b, step).len() <= 10_001, "{w:?}");
				let _ = (crate::end_label(a), crate::number(b, 2));
				let _ = (w.zoom(2.0, (a, b)), w.pan(a, b), w.square(1.5), w.fit([a, b, f64::NAN]));
				let _ = Window::boxed((a, b), (b, a));
			}
		}
	}
}
