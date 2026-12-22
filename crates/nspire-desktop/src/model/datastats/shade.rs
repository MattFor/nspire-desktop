//! Shade Under Function: the region between a curve and the horizontal axis, and its area.

use super::{Drawn, Fit, Overlay, PAGE, Scene, Selected};
use nspire_doc::apps::{Coloured, DataStats, ShadeTarget};
use nspire_doc::sym::same_name;

/// A region being drawn: the curve, the edge of the first click and the pointer's place.
#[derive(Debug, Clone, PartialEq)]
pub struct Shading {
	/// The curve the region lies under.
	pub target: ShadeTarget,
	/// The first edge, once clicked.
	pub first: Option<f64>,
	/// Where the dotted line stands, once the pointer is on the plot.
	pub at: Option<f64>,
	/// The edge a drag moves, where it was; `None` while clicks set the edges.
	pub held: Option<f64>,
}

/// The curve Shade Under Function takes: the selected one, else the first function, fit or normal curve (run 9 saw
/// one curve on a page only).
pub fn shade_target(
	selected: Option<&Selected>,
	fits: &[Fit],
	overlays: &[Overlay],
	normal: bool,
) -> Option<ShadeTarget> {
	let function = |name: &str| {
		overlays
			.iter()
			.any(|o| same_name(&o.name, name) && matches!(o.draw, Drawn::Function(_)))
	};
	match selected {
		Some(Selected::Plotted(n)) if function(n) => return Some(ShadeTarget::Function(n.clone())),
		Some(Selected::Fit(f)) => return Some(ShadeTarget::Fit(*f)),
		Some(Selected::NormalPdf) if normal => return Some(ShadeTarget::NormalPdf),
		_ => {}
	}
	overlays
		.iter()
		.find(|o| matches!(o.draw, Drawn::Function(_)))
		.map(|o| ShadeTarget::Function(o.name.clone()))
		.or_else(|| fits.first().map(|f| ShadeTarget::Fit(f.fit)))
		.or_else(|| normal.then_some(ShadeTarget::NormalPdf))
}

/// The area under `f` between two edges, one or both infinite: midpoints over `x = c + w*t/(1-t²)`, -1 < t < 1, with
/// the window's middle `c` and width `w`. `None` for an area without end.
fn endless_area(f: &dyn Fn(f64) -> f64, [a, b]: [f64; 2], [c, w]: [f64; 2]) -> Option<f64> {
	let t = |x: f64| match (x - c) / w {
		u if u.is_infinite() => u.signum(),
		u => 2.0 * u / (1.0 + (1.0 + 4.0 * u * u).sqrt()),
	};
	let (from, to) = (t(a), t(b));
	let sum = |steps: usize| {
		let h = (to - from) / steps as f64;
		let part = |i: usize| {
			let t = from + h * (i as f64 + 0.5);
			let q = 1.0 - t * t;
			f(c + w * t / q) * w * (1.0 + t * t) / (q * q)
		};
		(0..steps).map(part).sum::<f64>() * h
	};
	let (rough, fine) = (sum(2000), sum(4000));
	((rough - fine).abs() <= 1e-3 * fine.abs().max(1e-9)).then_some(fine)
}

/// The area under `f` from `a` to `b` by Simpson's rule; `None` where the curve has a gap.
fn area(f: &dyn Fn(f64) -> f64, [a, b]: [f64; 2]) -> Option<f64> {
	const STEPS: usize = 2000;
	let h = (b - a) / STEPS as f64;
	let sum: f64 = (0..=STEPS)
		.map(|i| {
			let weight = match i {
				0 | STEPS => 1.0,
				i if i % 2 == 1 => 4.0,
				_ => 2.0,
			};
			weight * f(a + h * i as f64)
		})
		.sum();
	Some(sum * h / 3.0).filter(|v| v.is_finite())
}

/// The curve of `target`; `normal` is the scene's. `None` until the engine has worked it out.
fn curve<'a>(
	target: &ShadeTarget,
	normal: Option<[f64; 3]>,
	fits: &'a [Fit],
	overlays: &'a [Overlay],
) -> Option<Box<dyn Fn(f64) -> f64 + 'a>> {
	match target {
		ShadeTarget::Function(n) => match &overlays.iter().find(|o| same_name(&o.name, n))?.draw {
			Drawn::Function(f) => Some(Box::new(|x| f.eval(x))),
			Drawn::Value(_) => None,
		},
		ShadeTarget::Fit(f) => {
			let fit = fits.iter().find(|x| x.fit == *f)?;
			Some(Box::new(|x| fit.curve.eval(x)))
		}
		ShadeTarget::NormalPdf => {
			let bell = normal?;
			Some(Box::new(move |x| super::histogram::bell(bell, x)))
		}
	}
}

/// The plotted value, function, fit or normal curve within 6 px of pixel `(x, y)`, the one drawn last first.
pub fn curve_at(s: &Scene, fits: &[Fit], overlays: &[Overlay], x: f64, y: f64) -> Option<Selected> {
	const REACH: f64 = 6.0;
	let [lo, hi, vlo, vhi, left, right, bottom] = s.frame?;
	if !(hi > lo && vhi > vlo && (left..=right).contains(&x) && (0.0..=bottom).contains(&y)) {
		return None;
	}
	let near = |target: ShadeTarget| {
		let Some(f) = curve(&target, s.normal, fits, overlays) else {
			return false;
		};
		let at = |x: f64| {
			let v = f(lo + (x - left) / (right - left) * (hi - lo));
			(x, bottom - (v - vlo) / (vhi - vlo) * bottom)
		};
		// Pieces of the curve, as a steep one passes the pointer between two samples.
		let points: Vec<(f64, f64)> = (-6..=6).map(|d| at(x + f64::from(d))).collect();
		points.windows(2).any(|p| {
			let ((x0, y0), (x1, y1)) = (p[0], p[1]);
			let (dx, dy) = (x1 - x0, y1 - y0);
			let t = (((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
			(x0 + t * dx - x).hypot(y0 + t * dy - y) <= REACH
		})
	};
	let plotted = overlays.iter().rev().find(|o| match o.draw {
		Drawn::Value(v) if s.on_y => (bottom - (v - vlo) / (vhi - vlo) * bottom - y).abs() <= REACH,
		Drawn::Value(v) => (left + (v - lo) / (hi - lo) * (right - left) - x).abs() <= REACH,
		Drawn::Function(_) => near(ShadeTarget::Function(o.name.clone())),
	});
	plotted
		.map(|o| Selected::Plotted(o.name.clone()))
		.or_else(|| {
			let fit = fits.iter().rev().find(|f| near(ShadeTarget::Fit(f.fit)));
			fit.map(|f| Selected::Fit(f.fit))
		})
		.or_else(|| near(ShadeTarget::NormalPdf).then_some(Selected::NormalPdf))
}

/// Draws the page's regions and the one under way. The selected one and the one under way show their area. `height` is
/// the area's.
pub fn shade(
	s: &mut Scene,
	page: Option<&DataStats>,
	(drawn, selected): (Option<&Shading>, Option<&Selected>),
	fits: &[Fit],
	overlays: &[Overlay],
	height: f64,
) {
	let Some([lo, hi, vlo, vhi, left, right, bottom]) = s.frame else {
		return;
	};
	if !(hi > lo && vhi > vlo && right > left && bottom > 0.0) {
		return;
	}
	let px = |v: f64| left + (v - lo) / (hi - lo) * (right - left);
	let py = |v: f64| (bottom - (v - vlo) / (vhi - vlo) * bottom).clamp(0.0, bottom);
	let unit = height / PAGE.1;
	let ground = py(0.0);
	let half_open = drawn.and_then(|d| Some((&d.target, [d.first?, d.at?])));
	let regions = page.and_then(|p| p.plots.first()).map_or(&[][..], |p| &p.shades);
	let all = regions
		.iter()
		.filter(|(t, _)| drawn.is_none_or(|d| d.target != *t))
		.map(|(t, e)| (t, *e))
		.chain(half_open);
	for (target, [a, b]) in all {
		let Some(f) = curve(target, s.normal, fits, overlays) else {
			continue;
		};
		let edges = [a.min(b), a.max(b)];
		let (from, to) = (edges[0].max(lo), edges[1].min(hi));
		if from > to {
			continue;
		}
		let steps = ((px(to) - px(from)).ceil() as usize).max(1);
		let points: Vec<(f64, f64)> = (0..=steps)
			.map(|i| from + (to - from) * i as f64 / steps as f64)
			.map(|x| (px(x), f(x)))
			.filter(|p| p.1.is_finite())
			.map(|(x, y)| (x, py(y)))
			.collect();
		let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
			continue;
		};
		let sides = [first, last].map(|(x, y)| (x, y, x, ground));
		s.line(false, page, &Coloured::Edges(target.clone()), sides);
		let area = if edges.iter().all(|e| e.is_finite()) {
			area(&*f, edges)
		} else {
			endless_area(&*f, edges, [f64::midpoint(lo, hi), hi - lo])
		};
		let shows =
			matches!(selected, Some(Selected::Region(t)) if t == target) || drawn.is_some_and(|d| d.target == *target);
		if let Some(v) = area.filter(|_| shows) {
			// TI starts the area on the curve, over the region's middle.
			let mid = points[points.len() / 2];
			s.anchored.push((format!("{v:.3}"), mid.0, mid.1, 0.0, 0.0));
		}
		let mut region = vec![(first.0, ground)];
		region.extend(points);
		region.push((last.0, ground));
		s.areas.push(region);
		s.shaded.push((target.clone(), [first.0, last.0]));
	}
	if let Some(at) = drawn.and_then(|d| d.at).filter(|v| (lo..=hi).contains(v)) {
		s.dotted = Some((px(at), bottom));
		s.anchored
			.push((format!("{at:.3}"), px(at) + 3.0 * unit, 15.0 * unit, 0.0, 0.5));
	}
	// TI shows the box of an end while the pointer is near that end; its reach is not read, a quarter here.
	let place = drawn.and_then(|d| d.at).map(|at| (at - lo) / (hi - lo));
	let end = match place {
		Some(p) if p < 0.25 => Some((f64::NEG_INFINITY, "\u{2212}\u{221e}", left + 5.0 * unit)),
		Some(p) if p > 0.75 => Some((f64::INFINITY, "\u{221e}", right - 26.0 * unit)),
		_ => None,
	};
	if let Some((edge, text, x)) = end.filter(|e| drawn.is_some_and(|d| d.first != Some(e.0))) {
		let rect = [x, bottom / 2.0 - 11.0 * unit, 21.0 * unit, 22.0 * unit];
		s.squares.push((rect[0], rect[1], rect[2], rect[3]));
		s.anchored
			.push((text.into(), x + rect[2] / 2.0, bottom / 2.0, 0.5, 0.5));
		s.endless = Some((edge, rect));
	}
}

/// Whether `(x, y)` lies in the polygon.
pub fn inside(polygon: &[(f64, f64)], x: f64, y: f64) -> bool {
	let mut inside = false;
	for (i, &(x1, y1)) in polygon.iter().enumerate() {
		let (x0, y0) = polygon[(i + polygon.len() - 1) % polygon.len()];
		if (y0 > y) != (y1 > y) && x < (x1 - x0) * (y - y0) / (y1 - y0) + x0 {
			inside = !inside;
		}
	}
	inside
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_doc::apps::Plot;

	#[test]
	fn a_point_lies_in_its_region() {
		let region = [(0.0, 10.0), (0.0, 4.0), (10.0, 0.0), (10.0, 10.0)];
		assert!(inside(&region, 5.0, 5.0));
		assert!(!inside(&region, 2.0, 2.0));
		assert!(!inside(&region, 11.0, 5.0));
	}

	/// TI's 8.313 under `9*normPdf(x,3.66667,2.64575)` from −∞ to a click near 7.43; an area without end has no value.
	#[test]
	fn areas_reach_the_ends_of_the_numbers() {
		let bell = |x: f64| super::super::histogram::bell([3.0, 2.0, 1.0], x);
		let window = [3.0, 12.0];
		let whole = [f64::NEG_INFINITY, f64::INFINITY];
		let v = endless_area(&bell, whole, window).expect("area");
		assert_eq!(format!("{v:.3}"), "1.000");
		let half = endless_area(&bell, [3.0, f64::INFINITY], window).expect("area");
		assert_eq!(format!("{half:.3}"), "0.500");
		assert_eq!(endless_area(&|x| x + 1.0, whole, window), None);
		assert_eq!(endless_area(&|x| 1.0 / x, [1.0, f64::INFINITY], window), None);
	}

	/// A page that opens shows no area; the selected region and the one under way do.
	#[test]
	fn a_selected_region_shows_its_area() {
		let target = ShadeTarget::NormalPdf;
		let page = DataStats {
			plots: vec![Plot {
				shades: vec![(target.clone(), [1.0, 5.0])],
				..Plot::default()
			}],
			x: None,
			y: None,
			attributes: Vec::new(),
			axes: Vec::new(),
			nominal: [false; 2],
			split: None,
			images: Vec::new(),
		};
		let shown = |drawn: Option<&Shading>, selected: Option<&Selected>| {
			let mut s = Scene {
				frame: Some([0.0, 10.0, 0.0, 1.0, 0.0, 100.0, 100.0]),
				normal: Some([3.0, 2.0, 1.0]),
				..Scene::default()
			};
			shade(&mut s, Some(&page), (drawn, selected), &[], &[], 212.0);
			assert_eq!(s.areas.len(), 1);
			s.anchored.into_iter().map(|a| a.0).collect::<Vec<_>>()
		};
		assert!(shown(None, None).is_empty());
		assert_eq!(shown(None, Some(&Selected::Region(target.clone()))), ["0.683"]);
		let under_way = Shading {
			target,
			first: Some(1.0),
			at: Some(5.0),
			held: None,
		};
		assert!(shown(Some(&under_way), None).contains(&"0.683".into()));
	}

	/// Run 9: `x+1` from 6.22 to 7.42 has the area 9.384.
	#[test]
	fn areas_are_tis() {
		let line = |x: f64| x + 1.0;
		let v = area(&line, [6.219999999999999, 7.419999999999999]).expect("area");
		assert_eq!(format!("{v:.3}"), "9.384");
		assert_eq!(area(&line, [2.0, 2.0]), Some(0.0));
		assert_eq!(area(&|x: f64| (x - 1.0).ln(), [0.0, 2.0]), None);
	}
}
