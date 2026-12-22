//! Collision shapes.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use crate::body::Body;
use crate::budget::{Budget, Charge};
use crate::vect::{Bb, Vect, max, min};

/// A polygon may have this many vertices: two polygons are compared vertex by vertex, without a pause.
pub const MAX_VERTICES: usize = 1024;

/// A corner of a polygon and the edge that starts there.
#[derive(Debug)]
pub struct Vertex {
	/// The corner on the body.
	pub v: Vect,
	n: Vect,
	d: f64,
	/// The corner in the world, as of the last step.
	pub tv: Cell<Vect>,
	pub(crate) tn: Cell<Vect>,
	pub(crate) td: Cell<f64>,
}

/// What a shape looks like: on its body, and in the world as of the last step (`t…`).
#[derive(Debug)]
#[allow(missing_docs)]
pub enum ShapeKind {
	Circle {
		c: Vect,
		r: f64,
		tc: Cell<Vect>,
	},
	Segment {
		a: Vect,
		b: Vect,
		n: Vect,
		r: f64,
		ta: Cell<Vect>,
		tb: Cell<Vect>,
		tn: Cell<Vect>,
	},
	Poly(Box<[Vertex]>),
}

impl ShapeKind {
	/// A circle around `c`.
	pub fn circle(c: Vect, r: f64) -> ShapeKind {
		ShapeKind::Circle {
			c,
			r,
			tc: Cell::default(),
		}
	}

	/// A line from `a` to `b` with rounded ends, `r` thick on each side.
	pub fn segment(a: Vect, b: Vect, r: f64) -> ShapeKind {
		ShapeKind::Segment {
			a,
			b,
			n: (b - a).normalize().perp(),
			r,
			ta: Cell::default(),
			tb: Cell::default(),
			tn: Cell::default(),
		}
	}

	/// A convex polygon, its corners in the order that has the inside on the right.
	pub fn poly(corners: &[Vect], offset: Vect) -> ShapeKind {
		let next = corners.iter().cycle().skip(1);
		ShapeKind::Poly(
			corners
				.iter()
				.zip(next)
				.map(|(&a, &b)| {
					let (a, b) = (offset + a, offset + b);
					let n = (b - a).perp().normalize();
					Vertex {
						v: a,
						n,
						d: n.dot(a),
						tv: Cell::default(),
						tn: Cell::default(),
						td: Cell::default(),
					}
				})
				.collect(),
		)
	}

	/// Pairs are compared in this order: circle, segment, polygon.
	pub(crate) fn rank(&self) -> u8 {
		match self {
			ShapeKind::Circle { .. } => 0,
			ShapeKind::Segment { .. } => 1,
			ShapeKind::Poly(_) => 2,
		}
	}

	pub(crate) fn corners(&self) -> usize {
		if let ShapeKind::Poly(p) = self { p.len() } else { 1 }
	}
}

/// A shape on a body.
#[derive(Debug)]
pub struct Shape {
	/// What it looks like.
	pub kind: ShapeKind,
	pub(crate) id: u32,
	body: OnceCell<Rc<Body>>,
	bb: Cell<Bb>,
	/// It calls the collision handler, but nothing bounces off it.
	pub sensor: Cell<bool>,
	/// Elasticity.
	pub e: Cell<f64>,
	/// Friction.
	pub u: Cell<f64>,
	/// Speed of the surface, as of a conveyor belt.
	pub surface_v: Cell<Vect>,
	/// Selects the collision handler.
	pub collision_type: Cell<u32>,
	/// Shapes of the same group, 0 excepted, do not collide.
	pub group: Cell<u32>,
	/// Shapes collide when they share a bit.
	pub layers: Cell<u32>,
	_charge: Charge,
}

/// Where a segment meets a shape.
#[derive(Clone, Debug)]
pub struct Hit {
	/// The shape.
	pub shape: Rc<Shape>,
	/// Where on the segment, 0 to 1.
	pub t: f64,
	/// The normal of the surface.
	pub n: Vect,
}

impl Shape {
	/// A shape on `body`; without one it belongs to the static body of the space it is added to. `None` when the
	/// budget is used up or a polygon has more than [`MAX_VERTICES`] corners.
	pub fn new(budget: &Rc<Budget>, body: Option<Rc<Body>>, kind: ShapeKind) -> Option<Rc<Shape>> {
		let corners = kind.corners();
		if corners > MAX_VERTICES {
			return None;
		}
		let charge = Charge::new(budget, size_of::<Shape>() + corners * size_of::<Vertex>())?;
		Some(Rc::new(Shape {
			kind,
			id: budget.next_id(),
			body: body.map(OnceCell::from).unwrap_or_default(),
			bb: Cell::default(),
			sensor: Cell::default(),
			e: Cell::default(),
			u: Cell::default(),
			surface_v: Cell::default(),
			collision_type: Cell::default(),
			group: Cell::default(),
			layers: Cell::new(u32::MAX),
			_charge: charge,
		}))
	}

	/// Its body; `None` for a static shape that was not added yet.
	pub fn body(&self) -> Option<&Rc<Body>> {
		self.body.get()
	}

	pub(crate) fn body_or(&self, fixed: &Rc<Body>) -> &Rc<Body> {
		self.body.get_or_init(|| fixed.clone())
	}

	/// The bounding box as of the last step.
	pub fn bb(&self) -> Bb {
		self.bb.get()
	}

	/// Moves the shape to where its body is.
	pub fn update(&self) -> Bb {
		let Some(body) = self.body.get() else {
			return self.bb.get();
		};
		let (p, rot) = (body.p.get(), body.rot());
		let bb = match &self.kind {
			ShapeKind::Circle { c, r, tc } => {
				let at = p + c.rotate(rot);
				tc.set(at);
				Bb {
					l: at.x - r,
					b: at.y - r,
					r: at.x + r,
					t: at.y + r,
				}
			}
			ShapeKind::Segment {
				a, b, n, r, ta, tb, tn, ..
			} => {
				let (a, b) = (p + a.rotate(rot), p + b.rotate(rot));
				ta.set(a);
				tb.set(b);
				tn.set(n.rotate(rot));
				let (left, right) = if a.x < b.x { (a.x, b.x) } else { (b.x, a.x) };
				let (low, high) = if a.y < b.y { (a.y, b.y) } else { (b.y, a.y) };
				Bb {
					l: left - r,
					b: low - r,
					r: right + r,
					t: high + r,
				}
			}
			ShapeKind::Poly(corners) => {
				let mut bb: Option<Bb> = None;
				for c in corners {
					let n = c.n.rotate(rot);
					c.tn.set(n);
					c.td.set(p.dot(n) + c.d);
					let at = p + c.v.rotate(rot);
					c.tv.set(at);
					bb = Some(match bb {
						None => Bb {
							l: at.x,
							b: at.y,
							r: at.x,
							t: at.y,
						},
						Some(o) => Bb {
							l: min(o.l, at.x),
							b: min(o.b, at.y),
							r: max(o.r, at.x),
							t: max(o.t, at.y),
						},
					});
				}
				bb.unwrap_or_default()
			}
		};
		self.bb.set(bb);
		bb
	}

	/// Whether the point lies in the shape.
	pub fn contains(&self, p: Vect) -> bool {
		match &self.kind {
			ShapeKind::Circle { r, tc, .. } => tc.get().near(p, *r),
			ShapeKind::Segment { r, ta, tb, tn, .. } => {
				if !self.bb.get().contains_vect(p) {
					return false;
				}
				let (ta, tb, tn) = (ta.get(), tb.get(), tn.get());
				let dn = tn.dot(p) - ta.dot(tn);
				if dn.abs() - r > 0.0 {
					return false;
				}
				let dt = -tn.cross(p);
				let (from, to) = (-tn.cross(ta), -tn.cross(tb));
				if dt <= from {
					dt >= from - r && (ta - p).length_sq() < r * r
				} else {
					dt < to || (dt < to + r && (tb - p).length_sq() < r * r)
				}
			}
			ShapeKind::Poly(corners) => self.bb.get().contains_vect(p) && poly_contains(corners, p),
		}
	}

	/// Where the segment from `a` to `b` first meets the shape: place and normal.
	pub fn segment_query(self: &Rc<Shape>, a: Vect, b: Vect) -> Option<Hit> {
		let hit = match &self.kind {
			ShapeKind::Circle { r, tc, .. } => circle_segment_query(tc.get(), *r, a, b),
			ShapeKind::Segment { r, ta, tb, tn, .. } => {
				let (ta, tb, tn) = (ta.get(), tb.get(), tn.get());
				line_query(ta, tb, tn, *r, a, b).or_else(|| {
					if *r == 0.0 {
						return None;
					}
					let ends = (circle_segment_query(ta, *r, a, b), circle_segment_query(tb, *r, a, b));
					match ends {
						(Some(x), Some(y)) => Some(if x.0 < y.0 { x } else { y }),
						// The end that is not met counts as met at 1.
						(Some(x), None) => (x.0 < 1.0).then_some(x),
						(None, y) => y,
					}
				})
			}
			ShapeKind::Poly(corners) => {
				let mut hit = None;
				for (i, c) in corners.iter().enumerate() {
					let (n, d) = (c.tn.get(), c.td.get());
					let an = a.dot(n);
					if d > an {
						continue;
					}
					let bn = b.dot(n);
					let t = (d - an) / (bn - an);
					if t < 0.0 || 1.0 < t {
						continue;
					}
					let dt = -n.cross(a.lerp(b, t));
					let from = -n.cross(c.tv.get());
					let to = -n.cross(corners[(i + 1) % corners.len()].tv.get());
					if from <= dt && dt <= to {
						hit = Some((t, n));
					}
				}
				hit
			}
		};
		hit.map(|(t, n)| Hit {
			shape: self.clone(),
			t,
			n,
		})
	}
}

fn circle_segment_query(center: Vect, r: f64, a: Vect, b: Vect) -> Option<(f64, Vect)> {
	let (a, b) = (a - center, b - center);
	let qa = a.dot(a) - 2.0 * a.dot(b) + b.dot(b);
	let qb = -2.0 * a.dot(a) + 2.0 * a.dot(b);
	let qc = a.dot(a) - r * r;
	let det = qb * qb - 4.0 * qa * qc;
	if det >= 0.0 {
		let t = (-qb - det.sqrt()) / (2.0 * qa);
		if (0.0..=1.0).contains(&t) {
			return Some((t, a.lerp(b, t).normalize()));
		}
	}
	None
}

/// The sides of a thick line, without its ends.
fn line_query(ta: Vect, tb: Vect, tn: Vect, r: f64, a: Vect, b: Vect) -> Option<(f64, Vect)> {
	let n = if a.dot(tn) < ta.dot(tn) { -tn } else { tn };
	let (an, bn) = (a.dot(n), b.dot(n));
	if an == bn {
		return None;
	}
	let t = (ta.dot(n) + r - an) / (bn - an);
	if !(0.0 < t && t < 1.0) {
		return None;
	}
	let dt = -tn.cross(a.lerp(b, t));
	(-tn.cross(ta) < dt && dt < -tn.cross(tb)).then_some((t, n))
}

pub(crate) fn poly_contains(corners: &[Vertex], p: Vect) -> bool {
	!corners.iter().any(|c| c.tn.get().dot(p) - c.td.get() > 0.0)
}

/// The moment of inertia of a hollow or full circle.
pub fn moment_for_circle(m: f64, r1: f64, r2: f64, offset: Vect) -> f64 {
	m * (0.5 * (r1 * r1 + r2 * r2) + offset.length_sq())
}

/// The moment of inertia of a line.
pub fn moment_for_segment(m: f64, a: Vect, b: Vect) -> f64 {
	let length = (b - a).length();
	let offset = (a + b) * (1.0 / 2.0);
	m * (length * length / 12.0 + offset.length_sq())
}

/// The moment of inertia of a polygon.
pub fn moment_for_poly(m: f64, corners: &[Vect], offset: Vect) -> f64 {
	let (mut sum1, mut sum2) = (0.0, 0.0);
	for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
		let (v1, v2) = (a + offset, b + offset);
		let a = v2.cross(v1);
		sum1 += a * (v1.dot(v1) + v1.dot(v2) + v2.dot(v2));
		sum2 += a;
	}
	(m * sum1) / (6.0 * sum2)
}

/// The moment of inertia of a box.
pub fn moment_for_box(m: f64, width: f64, height: f64) -> f64 {
	m * (width * width + height * height) / 12.0
}
