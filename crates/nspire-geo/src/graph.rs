//! A function's graph among the figure's objects: points on it, its tangents and its crossings.

use std::sync::Arc;

use crate::{Pt, Shape};

/// The graph of `y = f(x)` in page units.
#[derive(Clone)]
pub struct Graph {
	/// The page y at a page x; not finite where the function has no value.
	pub f: Arc<dyn Fn(f64) -> f64 + Send + Sync>,
	/// The graph inside its window as open pieces from left to right, broken where the function jumps.
	pub pieces: Vec<Vec<Pt>>,
}

impl std::fmt::Debug for Graph {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "Graph({} corners)", self.corners())
	}
}

impl PartialEq for Graph {
	fn eq(&self, other: &Graph) -> bool {
		self.pieces == other.pieces
	}
}

impl Graph {
	/// The point at `x`.
	pub fn at(&self, x: f64) -> Option<Pt> {
		Some(Pt::new(x, (self.f)(x))).filter(|p| p.is_finite())
	}

	/// The direction of the tangent at `x`: `(1, f′(x))`.
	pub fn direction(&self, x: f64) -> Option<Pt> {
		// Five points: exact for a cubic, and the rounding stays below what a page shows.
		let h = 1e-3;
		let f = |k: f64| (self.f)(x + k * h);
		let slope = (f(-2.0) - 8.0 * f(-1.0) + 8.0 * f(1.0) - f(2.0)) / (12.0 * h);
		slope.is_finite().then(|| Pt::new(1.0, slope))
	}

	/// The leftmost and the rightmost x of the graph in its window.
	pub fn span(&self) -> Option<(f64, f64)> {
		Some((self.pieces.first()?.first()?.x, self.pieces.last()?.last()?.x))
	}

	pub(crate) fn corners(&self) -> usize {
		self.pieces.iter().map(Vec::len).sum()
	}

	/// What a search along the graph costs: some evaluations of its function for each corner.
	pub(crate) fn search(&self) -> usize {
		self.corners().saturating_mul(4)
	}

	/// Where the graph crosses or touches graph `h`, from left to right.
	pub(crate) fn meets(&self, h: &Graph) -> Vec<Pt> {
		zeros(self, |x| (self.f)(x) - (h.f)(x))
	}
}

/// Where graph `g` crosses or touches `other`, from left to right: another graph when `graph` is given, else a
/// straight or round shape; other shapes cross nowhere.
pub(crate) fn crossings(g: &Graph, other: &Shape, graph: Option<&Graph>) -> Vec<Pt> {
	if let Some(h) = graph {
		return g.meets(h);
	}
	// Zero where the graph's point at `x` is on `other`, with a sign for each of its sides.
	let side = |x: f64| {
		let y = (g.f)(x);
		match (other.linear(), other.round()) {
			(Some((a, b, ..)), _) => (b - a).unit().map_or(f64::NAN, |u| u.cross(Pt::new(x, y) - a)),
			(_, Some((c, r))) => Pt::new(x, y).dist(c) - r,
			_ => f64::NAN,
		}
	};
	let mut out = zeros(g, side);
	out.retain(|p| other.distance(*p) < 1e-6);
	out
}

/// The points of graph `g` where `side` of x is 0, from left to right.
pub(crate) fn zeros(g: &Graph, side: impl Fn(f64) -> f64) -> Vec<Pt> {
	let mut out: Vec<Pt> = Vec::new();
	let mut found = |x: f64| {
		if let Some(p) = g.at(x).filter(|_| side(x).abs() < 1e-6)
			&& out.last().is_none_or(|q| p.x - q.x > 1e-6)
		{
			out.push(p);
		}
	};
	for piece in &g.pieces {
		let s: Vec<(f64, f64)> = piece.iter().map(|p| (p.x, side(p.x))).collect();
		if s.first().is_some_and(|p| p.1 == 0.0) {
			found(s[0].0);
		}
		for (i, w) in s.windows(2).enumerate() {
			let ((mut lo, a), (mut hi, b)) = (w[0], w[1]);
			if b == 0.0 {
				found(hi);
			} else if a * b < 0.0 {
				for _ in 0..60 {
					let m = (lo + hi) / 2.0;
					// Nothing lies between them.
					if m == lo || m == hi {
						break;
					}
					if side(m) * a > 0.0 { lo = m } else { hi = m }
				}
				found((lo + hi) / 2.0);
			} else if let Some(&(end, c)) = s.get(i + 2)
				&& b.abs() < a.abs()
				&& b.abs() <= c.abs()
				&& b * c > 0.0
			{
				// The same side on both ends: it may touch between them.
				let (mut lo, mut hi) = (lo, end);
				for _ in 0..80 {
					let (p, q) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
					if side(p).abs() < side(q).abs() { hi = q } else { lo = p }
				}
				found((lo + hi) / 2.0);
			}
		}
	}
	out
}
