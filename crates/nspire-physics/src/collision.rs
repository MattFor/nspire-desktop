//! Where two shapes touch.

use std::cell::Cell;

use crate::arbiter::Contact;
use crate::shape::{Shape, ShapeKind, Vertex, poly_contains};
use crate::vect::{Vect, min, or_infinity, v};

/// The most contact points of a pair.
pub(crate) const MAX_CONTACTS: usize = 6;
/// Shapes may sink into each other this far, so that a contact at rest does not flicker.
pub(crate) const SLOP: f64 = 0.1_f32 as f64;

/// Names a contact from one step to the next.
fn hash(id: u32, i: usize) -> u32 {
	const COEF: u32 = 3344921057;
	id.wrapping_mul(COEF) ^ (i as u32).wrapping_mul(COEF)
}

/// Contacts found so far; those after the last room overwrite it.
struct Found<'a> {
	room: &'a [Contact],
	n: Cell<usize>,
}

impl Found<'_> {
	fn add(&self, p: Vect, n: Vect, dist: f64, hash: u32) {
		let i = self.n.get();
		self.room[i.min(MAX_CONTACTS - 1)].init(p, n, dist, hash);
		self.n.set((i + 1).min(MAX_CONTACTS));
	}
}

/// Writes the contacts of two shapes, the lower [`ShapeKind::rank`] first, and tells their number.
pub(crate) fn collide(a: &Shape, b: &Shape, room: &[Contact]) -> usize {
	use ShapeKind::{Circle, Poly, Segment};
	let found = Found { room, n: Cell::new(0) };
	match (&a.kind, &b.kind) {
		(Circle { r: r1, tc: c1, .. }, Circle { r: r2, tc: c2, .. }) => {
			circles(c1.get(), c2.get(), *r1, *r2, &found);
		}
		(Circle { r: r1, tc, .. }, Segment { r, ta, tb, tn, .. }) => {
			circle_segment(tc.get(), *r1, (ta.get(), tb.get(), tn.get(), *r), &found);
		}
		(Circle { r, tc, .. }, Poly(p)) => circle_poly(tc.get(), *r, p, &found),
		(Segment { r, ta, tb, tn, .. }, Poly(p)) => {
			segment_poly((ta.get(), tb.get(), tn.get(), *r), a.id, p, b.id, &found);
		}
		(Poly(p), Poly(q)) => polys((p, a.id), (q, b.id), &found),
		_ => {}
	}
	found.n.get()
}

fn circles(p1: Vect, p2: Vect, r1: f64, r2: f64, found: &Found) -> bool {
	let mindist = r1 + r2;
	let delta = p2 - p1;
	let distsq = delta.length_sq();
	if distsq >= mindist * mindist {
		return false;
	}
	let dist = distsq.sqrt();
	let p = p1 + delta * (0.5 + (r1 - 0.5 * mindist) / or_infinity(dist));
	let n = if dist == 0.0 { v(1.0, 0.0) } else { delta * (1.0 / dist) };
	found.add(p, n, dist - mindist, 0);
	true
}

type Line = (Vect, Vect, Vect, f64);

fn circle_segment(tc: Vect, r1: f64, (ta, tb, tn, r2): Line, found: &Found) {
	let rsum = r1 + r2;
	let dn = tn.dot(tc) - ta.dot(tn);
	let dist = dn.abs() - rsum;
	if dist > 0.0 {
		return;
	}
	let dt = -tn.cross(tc);
	let (from, to) = (-tn.cross(ta), -tn.cross(tb));
	if dt < from {
		if dt >= from - rsum {
			circles(tc, ta, r1, r2, found);
		}
	} else if dt < to {
		let n = if dn < 0.0 { tn } else { -tn };
		found.add(tc + n * (r1 + dist * 0.5), n, dist, 0);
	} else if dt < to + rsum {
		circles(tc, tb, r1, r2, found);
	}
}

/// The distance of the polygon to an axis.
fn value_on_axis(p: &[Vertex], n: Vect, d: f64) -> f64 {
	let mut values = p.iter().map(|c| n.dot(c.tv.get()));
	let first = values.next().unwrap_or_default();
	values.fold(first, min) - d
}

/// The edge of `axes` that `p` has sunk through least, and how far; `None` when one parts the two.
fn least_overlap(p: &[Vertex], axes: &[Vertex]) -> Option<(usize, f64)> {
	let mut best = None;
	for (i, c) in axes.iter().enumerate() {
		let dist = value_on_axis(p, c.tn.get(), c.td.get());
		if dist > 0.0 {
			return None;
		}
		if best.is_none_or(|(_, least)| dist > least) {
			best = Some((i, dist));
		}
	}
	best
}

type Poly<'a> = (&'a [Vertex], u32);

fn polys(a: Poly, b: Poly, found: &Found) {
	let Some((i1, min1)) = least_overlap(b.0, a.0) else {
		return;
	};
	let Some((i2, min2)) = least_overlap(a.0, b.0) else {
		return;
	};
	let (n, dist) = if min1 > min2 {
		(a.0[i1].tn.get(), min1)
	} else {
		(-b.0[i2].tn.get(), min2)
	};
	let corners = |of: Poly, inside: &dyn Fn(Vect) -> bool| {
		for (i, c) in of.0.iter().enumerate() {
			if inside(c.tv.get()) {
				found.add(c.tv.get(), n, dist, hash(of.1, i));
			}
		}
	};
	corners(a, &|p| poly_contains(b.0, p));
	corners(b, &|p| poly_contains(a.0, p));
	if found.n.get() == 0 {
		// They overlap like the triangles of a star: no corner is inside. Leave out the edges that look away.
		corners(a, &|p| contains_partial(b.0, p, -n));
		corners(b, &|p| contains_partial(a.0, p, n));
	}
}

fn contains_partial(corners: &[Vertex], p: Vect, n: Vect) -> bool {
	!corners
		.iter()
		.any(|c| c.tn.get().dot(n) >= 0.0 && c.tn.get().dot(p) - c.td.get() > 0.0)
}

fn segment_poly((ta, tb, tn, r): Line, seg_id: u32, p: &[Vertex], id: u32, found: &Found) {
	let d = tn.dot(ta);
	let norm = value_on_axis(p, tn, d) - r;
	let neg = value_on_axis(p, -tn, -d) - r;
	if neg > 0.0 || norm > 0.0 {
		return;
	}
	let mut best = (0, f64::NEG_INFINITY);
	for (i, c) in p.iter().enumerate() {
		let n = c.tn.get();
		let dist = min(n.dot(ta) - r, n.dot(tb) - r) - c.td.get();
		if dist > 0.0 {
			return;
		}
		if dist > best.1 {
			best = (i, dist);
		}
	}
	let (mini, mut poly_min) = best;
	let n = -p[mini].tn.get();
	for (i, end) in [ta, tb].into_iter().enumerate() {
		let at = end + n * r;
		if poly_contains(p, at) {
			found.add(at, n, poly_min, hash(seg_id, i));
		}
	}
	poly_min -= SLOP;
	if norm >= poly_min || neg >= poly_min {
		let (dist, coef) = if norm > neg { (norm, 1.0) } else { (neg, -1.0) };
		let (dta, dtb) = (tn.cross(ta), tn.cross(tb));
		let n = tn * coef;
		for (i, c) in p.iter().enumerate() {
			let at = c.tv.get();
			if at.dot(n) < tn.dot(ta) * coef + r {
				let dt = tn.cross(at);
				if dta >= dt && dt >= dtb {
					found.add(at, n, dist, hash(id, i));
				}
			}
		}
	}
	if found.n.get() == 0 {
		let (a, b) = (p[mini].tv.get(), p[(mini + 1) % p.len()].tv.get());
		let _ = circles(ta, a, r, 0.0, found)
			|| circles(tb, a, r, 0.0, found)
			|| circles(ta, b, r, 0.0, found)
			|| circles(tb, b, r, 0.0, found);
	}
}

fn circle_poly(tc: Vect, r: f64, p: &[Vertex], found: &Found) {
	let mut best = (0, f64::NEG_INFINITY);
	for (i, c) in p.iter().enumerate() {
		let dist = c.tn.get().dot(tc) - c.td.get() - r;
		if dist > 0.0 {
			return;
		}
		if dist > best.1 {
			best = (i, dist);
		}
	}
	let (mini, least) = best;
	let n = p[mini].tn.get();
	let (a, b) = (p[mini].tv.get(), p[(mini + 1) % p.len()].tv.get());
	let (dta, dtb, dt) = (n.cross(a), n.cross(b), n.cross(tc));
	if dt < dtb {
		circles(tc, b, r, 0.0, found);
	} else if dt < dta {
		found.add(tc - n * (r + least / 2.0), -n, least, 0);
	} else {
		circles(tc, a, r, 0.0, found);
	}
}
