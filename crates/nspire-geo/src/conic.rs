//! What Analyze Conics shows of a conic: its centre, vertices, foci, axes of symmetry, directrices, asymptotes,
//! radius, eccentricity and latus rectum.

use crate::{Conic, Pt};

/// A line: a point on it and its direction.
pub type Line = (Pt, Pt);

impl Conic {
	/// Centre, the half axis through the foci and the other one, each rightwards or up; `None` for a parabola.
	fn axes(self) -> Option<(Pt, Pt, Pt)> {
		let (c, u, v) = match self {
			Conic::Ellipse { centre, u, v } if v.len() > u.len() => (centre, v, u),
			Conic::Ellipse { centre, u, v } | Conic::Hyperbola { centre, u, v } => (centre, u, v),
			Conic::Parabola { .. } => return None,
		};
		let forward = |u: Pt| {
			let upright = u.x.abs() <= 1e-9 * u.len();
			let back = if upright { u.y < 0.0 } else { u.x < 0.0 };
			if back { u * -1.0 } else { u }
		};
		Some((c, forward(u), forward(v)))
	}

	/// Whether it is a circle, within a billionth of its radius.
	pub fn is_circle(self) -> bool {
		matches!(self, Conic::Ellipse { u, v, .. } if (u.len() - v.len()).abs() <= 1e-9 * u.len())
	}

	/// The centre; a parabola has none.
	pub fn centre(self) -> Option<Pt> {
		self.axes().map(|a| a.0)
	}

	/// The vertex of a parabola, the two on the focal axis of an ellipse or a hyperbola; none for a circle.
	pub fn vertices(self) -> Vec<Pt> {
		match (self, self.axes()) {
			(Conic::Parabola { vertex, .. }, _) => vec![vertex],
			(_, Some((c, u, _))) if !self.is_circle() => vec![c + u, c - u],
			_ => Vec::new(),
		}
	}

	/// The foci; none for a circle.
	pub fn foci(self) -> Vec<Pt> {
		match (self, self.axes()) {
			(Conic::Parabola { focus, .. }, _) => vec![focus],
			(_, Some((c, u, _))) if !self.is_circle() => {
				let f = u * self.eccentricity();
				vec![c + f, c - f]
			}
			_ => Vec::new(),
		}
	}

	/// 0 for a circle, 1 for a parabola.
	pub fn eccentricity(self) -> f64 {
		let Some((_, u, v)) = self.axes() else {
			return 1.0;
		};
		let ratio = (v.len() / u.len()).powi(2);
		match self {
			_ if self.is_circle() => 0.0,
			Conic::Hyperbola { .. } => (1.0 + ratio).sqrt(),
			_ => (1.0 - ratio).max(0.0).sqrt(),
		}
	}

	/// The axes of symmetry, the focal one first; none for a circle.
	pub fn symmetry(self) -> Vec<Line> {
		match (self, self.axes()) {
			(Conic::Parabola { focus, vertex }, _) => vec![(vertex, focus - vertex)],
			(_, Some((c, u, v))) if !self.is_circle() => vec![(c, u), (c, v)],
			_ => Vec::new(),
		}
	}

	/// The directrices; none for a circle.
	pub fn directrices(self) -> Vec<Line> {
		match (self, self.axes()) {
			(Conic::Parabola { focus, vertex }, _) => {
				let away = vertex - focus;
				vec![(vertex + away, away.perp())]
			}
			(_, Some((c, u, v))) if !self.is_circle() => {
				let d = u * (1.0 / self.eccentricity());
				vec![(c + d, v), (c - d, v)]
			}
			_ => Vec::new(),
		}
	}

	/// The asymptotes of a hyperbola.
	pub fn asymptotes(self) -> Vec<Line> {
		match self {
			Conic::Hyperbola { .. } => {
				let (c, u, v) = self.axes().expect("a hyperbola has axes");
				vec![(c, u - v), (c, u + v)]
			}
			_ => Vec::new(),
		}
	}

	/// The radius of a circle.
	pub fn radius(self) -> Option<f64> {
		match self {
			Conic::Ellipse { u, .. } if self.is_circle() => Some(u.len()),
			_ => None,
		}
	}

	/// The ends of each latus rectum, the chord through a focus along the directrix, the left or lower one first; none
	/// for a circle.
	pub fn latus_recta(self) -> Vec<[Pt; 2]> {
		let half = match (self, self.axes()) {
			(Conic::Parabola { focus, vertex }, _) => (focus - vertex).perp() * -2.0,
			(_, Some((_, u, v))) => v * (v.len() / u.len()),
			_ => return Vec::new(),
		};
		self.foci().into_iter().rev().map(|f| [f + half, f - half]).collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::conic_of;

	fn near(a: &[Pt], b: &[(f64, f64)]) {
		let same = a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.dist(Pt::new(q.0, q.1)) < 1e-9);
		assert!(same, "{a:?} {b:?}");
	}

	/// Whether each line passes through its point of `at` with the slope beside it (infinite: upright).
	fn lines(got: &[Line], at: &[(f64, f64, f64)]) {
		assert_eq!(got.len(), at.len(), "{got:?}");
		for ((p, d), (x, y, slope)) in got.iter().zip(at) {
			let along = if slope.is_finite() {
				Pt::new(1.0, *slope)
			} else {
				Pt::new(0.0, 1.0)
			};
			let off = (*p - Pt::new(*x, *y)).cross(*d) / d.len();
			assert!(
				off.abs() < 1e-9 && (d.cross(along) / d.len()).abs() < 1e-9,
				"{p:?} {d:?}"
			);
		}
	}

	#[test]
	fn an_ellipse_a_hyperbola_and_a_parabola() {
		// (x−1)²/16 + y²/4 = 1.
		let e = conic_of([4.0, 0.0, 16.0, -8.0, 0.0, -60.0]).expect("an ellipse");
		let c = 12f64.sqrt();
		near(&e.vertices(), &[(5.0, 0.0), (-3.0, 0.0)]);
		near(&e.foci(), &[(1.0 + c, 0.0), (1.0 - c, 0.0)]);
		assert!((e.eccentricity() - c / 4.0).abs() < 1e-12 && e.radius().is_none());
		lines(&e.symmetry(), &[(1.0, 0.0, 0.0), (1.0, 0.0, f64::INFINITY)]);
		lines(
			&e.directrices(),
			&[
				(1.0 + 16.0 / c, 0.0, f64::INFINITY),
				(1.0 - 16.0 / c, 0.0, f64::INFINITY),
			],
		);
		near(
			&e.latus_recta().concat(),
			&[(1.0 - c, 1.0), (1.0 - c, -1.0), (1.0 + c, 1.0), (1.0 + c, -1.0)],
		);
		// Taller than wide: the focal axis is upright.
		let tall = conic_of([4.0, 0.0, 1.0, 0.0, 0.0, -4.0]).expect("an ellipse");
		near(&tall.vertices(), &[(0.0, 2.0), (0.0, -2.0)]);
		// y²/1 − x²/4 = 1.
		let h = conic_of([-0.25, 0.0, 1.0, 0.0, 0.0, -1.0]).expect("a hyperbola");
		assert!((h.eccentricity() - 5f64.sqrt()).abs() < 1e-12);
		let mut slopes: Vec<f64> = h.asymptotes().iter().map(|(_, d)| d.y / d.x).collect();
		slopes.sort_by(f64::total_cmp);
		let wide = conic_of([0.25, 0.0, -1.0, 0.0, 0.0, -1.0]).expect("a hyperbola");
		let falling = wide.asymptotes()[0].1;
		assert!((falling.y / falling.x + 0.5).abs() < 1e-12, "{falling:?}");
		assert!(
			(slopes[0] + 0.5).abs() < 1e-12 && (slopes[1] - 0.5).abs() < 1e-12,
			"{slopes:?}"
		);
		// y = x²/4: focus (0,1), directrix y = −1, latus rectum 4 long.
		let p = conic_of([0.25, 0.0, 0.0, 0.0, -1.0, 0.0]).expect("a parabola");
		near(&p.vertices(), &[(0.0, 0.0)]);
		near(&p.foci(), &[(0.0, 1.0)]);
		lines(&p.directrices(), &[(0.0, -1.0, 0.0)]);
		lines(&p.symmetry(), &[(0.0, 0.0, f64::INFINITY)]);
		near(&p.latus_recta().concat(), &[(2.0, 1.0), (-2.0, 1.0)]);
		assert!(p.centre().is_none() && p.eccentricity() == 1.0 && p.asymptotes().is_empty());
	}

	#[test]
	fn a_circle_has_a_radius_only() {
		// (x+6)² + (y−3)² = 4.
		let c = conic_of([1.0, 0.0, 1.0, 12.0, -6.0, 41.0]).expect("a circle");
		assert!((c.radius().expect("a radius") - 2.0).abs() < 1e-9 && c.eccentricity() == 0.0);
		near(&[c.centre().expect("a centre")], &[(-6.0, 3.0)]);
		assert!(c.foci().is_empty() && c.vertices().is_empty() && c.latus_recta().is_empty());
		assert!(c.symmetry().is_empty() && c.directrices().is_empty());
		// A small one far away.
		let c = conic_of([1.0, 0.0, 1.0, -2000.0, 0.0, 999_999.0]).expect("a circle");
		assert!((c.radius().expect("a radius") - 1.0).abs() < 1e-6);
		// No conic: a line, two lines, no point at all.
		for k in [
			[0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
			[1.0, 0.0, -1.0, 0.0, 0.0, 0.0],
			[1.0, 0.0, 1.0, 0.0, 0.0, 4.0],
		] {
			assert_eq!(conic_of(k), None, "{k:?}");
		}
	}
}
