//! Shapes in the plane and what constructions and tools need of them: a position along a shape, the nearest
//! position to a point, distances and crossings.

use std::f64::consts::TAU;
use std::ops::{Add, Mul, Sub};

/// A point or a vector in page units, y up (TI's figure coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pt {
	/// Rightwards.
	pub x: f64,
	/// Upwards.
	pub y: f64,
}

impl Pt {
	/// The point `(x, y)`.
	pub const fn new(x: f64, y: f64) -> Pt {
		Pt { x, y }
	}

	/// Dot product.
	pub fn dot(self, o: Pt) -> f64 {
		self.x * o.x + self.y * o.y
	}

	/// The z part of the cross product: positive when `o` turns left from `self`.
	pub fn cross(self, o: Pt) -> f64 {
		self.x * o.y - self.y * o.x
	}

	/// Length as a vector.
	pub fn len(self) -> f64 {
		self.x.hypot(self.y)
	}

	/// Distance to `o`.
	pub fn dist(self, o: Pt) -> f64 {
		(o - self).len()
	}

	/// Turned a quarter turn counter-clockwise.
	pub fn perp(self) -> Pt {
		Pt::new(-self.y, self.x)
	}

	/// The same direction, length 1; `None` for the zero vector.
	pub fn unit(self) -> Option<Pt> {
		let l = self.len();
		(l > EPS && l.is_finite()).then(|| self * (1.0 / l))
	}

	/// Turned by `angle` radians counter-clockwise about `centre`.
	pub fn rotate(self, centre: Pt, angle: f64) -> Pt {
		let (s, c) = angle.sin_cos();
		let d = self - centre;
		centre + Pt::new(d.x * c - d.y * s, d.x * s + d.y * c)
	}

	/// Direction angle of the vector, radians in (−π, π].
	pub fn angle(self) -> f64 {
		self.y.atan2(self.x)
	}

	/// Both coordinates finite.
	pub fn is_finite(self) -> bool {
		self.x.is_finite() && self.y.is_finite()
	}
}

impl Add for Pt {
	type Output = Pt;
	fn add(self, o: Pt) -> Pt {
		Pt::new(self.x + o.x, self.y + o.y)
	}
}

impl Sub for Pt {
	type Output = Pt;
	fn sub(self, o: Pt) -> Pt {
		Pt::new(self.x - o.x, self.y - o.y)
	}
}

impl Mul<f64> for Pt {
	type Output = Pt;
	fn mul(self, k: f64) -> Pt {
		Pt::new(self.x * k, self.y * k)
	}
}

/// Below this, lengths count as zero and directions as parallel.
pub const EPS: f64 = 1e-12;

/// A drawn object, worked out from its definition.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
	/// A point.
	Point(Pt),
	/// The line through two different points.
	Line(Pt, Pt),
	/// From the first point through the second and on.
	Ray(Pt, Pt),
	/// Between two points.
	Segment(Pt, Pt),
	/// From the first point to the second, drawn with an arrowhead.
	Vector(Pt, Pt),
	/// A circle.
	Circle {
		/// Centre.
		centre: Pt,
		/// Radius, positive.
		radius: f64,
	},
	/// Part of a circle from angle `start`, turning `sweep` radians (negative: clockwise).
	Arc {
		/// Centre.
		centre: Pt,
		/// Radius, positive.
		radius: f64,
		/// Start angle, radians from the x direction.
		start: f64,
		/// Signed sweep, |sweep| < 2π.
		sweep: f64,
	},
	/// A closed polygon: triangle, rectangle, polygon, regular polygon.
	Polygon(Vec<Pt>),
	/// Open pieces through corners, not joined to each other: a hyperbola's two branches.
	Curve(Vec<Vec<Pt>>),
}

impl Shape {
	/// For lines, rays, segments and vectors: the two points and the range of `s` in `a + s·(b − a)`.
	pub fn linear(&self) -> Option<(Pt, Pt, f64, f64)> {
		match *self {
			Shape::Line(a, b) => Some((a, b, f64::NEG_INFINITY, f64::INFINITY)),
			Shape::Ray(a, b) => Some((a, b, 0.0, f64::INFINITY)),
			Shape::Segment(a, b) | Shape::Vector(a, b) => Some((a, b, 0.0, 1.0)),
			_ => None,
		}
	}

	/// For circles and arcs: centre and radius.
	pub fn round(&self) -> Option<(Pt, f64)> {
		match *self {
			Shape::Circle { centre, radius } | Shape::Arc { centre, radius, .. } => Some((centre, radius)),
			_ => None,
		}
	}

	/// The shape as chains of corners; a line and a ray are cut off far outside every page.
	pub(crate) fn outline(&self) -> Vec<Vec<Pt>> {
		const FAR: f64 = 1000.0;
		const ROUND: usize = 60;
		let arc = |to: f64| {
			let at = |k: usize| self.at(to * k as f64 / ROUND as f64);
			(0..=ROUND).filter_map(at).collect()
		};
		match self {
			Shape::Point(_) => Vec::new(),
			Shape::Line(a, b) | Shape::Ray(a, b) => {
				let far = (*b - *a).unit().unwrap_or_default() * FAR;
				let start = if matches!(self, Shape::Line(..)) { *a - far } else { *a };
				vec![vec![start, *a + far]]
			}
			Shape::Segment(a, b) | Shape::Vector(a, b) => vec![vec![*a, *b]],
			Shape::Circle { .. } => vec![arc(TAU)],
			Shape::Arc { .. } => vec![arc(1.0)],
			Shape::Polygon(v) => vec![v.iter().chain(v.first()).copied().collect()],
			Shape::Curve(pieces) => pieces.clone(),
		}
	}

	/// The edges of a polygon, closing edge last; those of a curve, piece by piece.
	pub fn edges(&self) -> Vec<(Pt, Pt)> {
		match self {
			Shape::Polygon(v) if v.len() >= 2 => (0..v.len()).map(|i| (v[i], v[(i + 1) % v.len()])).collect(),
			Shape::Curve(pieces) => pieces.iter().flat_map(|v| v.windows(2).map(|w| (w[0], w[1]))).collect(),
			_ => Vec::new(),
		}
	}

	/// The point at position `t`: on a line or ray the signed distance from its first point towards the second;
	/// on a segment or vector the fraction of the way; on a circle the angle in radians; on a polygon the number of
	/// the side and the fraction of the way along it; on an arc and a curve the fraction of its length.
	pub fn at(&self, t: f64) -> Option<Pt> {
		let p = match self {
			Shape::Point(p) => *p,
			Shape::Line(a, b) | Shape::Ray(a, b) => {
				let t = if matches!(self, Shape::Ray(..)) { t.max(0.0) } else { t };
				*a + (*b - *a).unit()? * t
			}
			Shape::Segment(a, b) | Shape::Vector(a, b) => *a + (*b - *a) * t.clamp(0.0, 1.0),
			Shape::Circle { centre, radius } => *centre + Pt::new(t.cos(), t.sin()) * *radius,
			Shape::Arc {
				centre,
				radius,
				start,
				sweep,
			} => {
				let a = start + sweep * t.clamp(0.0, 1.0);
				*centre + Pt::new(a.cos(), a.sin()) * *radius
			}
			Shape::Polygon(v) => {
				let t = t.rem_euclid(v.len() as f64);
				let a = *v.get(t as usize)?;
				a + (v[(t as usize + 1) % v.len()] - a) * t.fract()
			}
			Shape::Curve(_) => {
				let edges = self.edges();
				let total: f64 = edges.iter().map(|(a, b)| a.dist(*b)).sum();
				let mut left = t.clamp(0.0, 1.0) * total;
				// The end, where rounding can leave `left` past the last edge.
				let mut out = edges.last()?.1;
				for (a, b) in edges {
					let l = a.dist(b);
					if left <= l {
						out = if l > EPS { a + (b - a) * (left / l) } else { a };
						break;
					}
					left -= l;
				}
				out
			}
		};
		p.is_finite().then_some(p)
	}

	/// The position on the shape nearest to `p` and the point there (see [`Shape::at`]).
	pub fn project(&self, p: Pt) -> Option<(f64, Pt)> {
		match self {
			Shape::Point(q) => Some((0.0, *q)),
			Shape::Line(a, b) | Shape::Ray(a, b) => {
				let u = (*b - *a).unit()?;
				let mut t = (p - *a).dot(u);
				if matches!(self, Shape::Ray(..)) {
					t = t.max(0.0);
				}
				Some((t, *a + u * t))
			}
			Shape::Segment(a, b) | Shape::Vector(a, b) => {
				let d = *b - *a;
				let l2 = d.dot(d);
				let t = if l2 > EPS {
					((p - *a).dot(d) / l2).clamp(0.0, 1.0)
				} else {
					0.0
				};
				Some((t, *a + d * t))
			}
			Shape::Circle { centre, .. } => {
				let t = (p - *centre).angle();
				Some((t, self.at(t)?))
			}
			Shape::Arc {
				centre, start, sweep, ..
			} => {
				let a = (p - *centre).angle();
				// Fraction of the sweep from the start, in the sweep's direction.
				let f = ((a - start) * sweep.signum()).rem_euclid(TAU) / sweep.abs();
				let t = if f <= 1.0 {
					f
				} else if p.dist(self.at(0.0)?) <= p.dist(self.at(1.0)?) {
					0.0
				} else {
					1.0
				};
				Some((t, self.at(t)?))
			}
			Shape::Polygon(_) | Shape::Curve(_) => {
				let edges = self.edges();
				let total: f64 = edges.iter().map(|(a, b)| a.dist(*b)).sum();
				if total <= EPS {
					return Some((0.0, edges.first()?.0));
				}
				let mut best: Option<(f64, f64, Pt)> = None;
				let mut before = 0.0;
				for (i, (a, b)) in edges.into_iter().enumerate() {
					let (f, q) = Shape::Segment(a, b).project(p)?;
					let d = p.dist(q);
					if best.is_none_or(|(bd, _, _)| d < bd) {
						let t = if let Shape::Polygon(_) = self {
							i as f64 + f
						} else {
							(before + f * a.dist(b)) / total
						};
						best = Some((d, t, q));
					}
					before += a.dist(b);
				}
				best.map(|(_, t, q)| (t, q))
			}
		}
	}

	/// Distance from `p` to the shape's outline (a polygon's edges, not its inside).
	pub fn distance(&self, p: Pt) -> f64 {
		self.project(p).map_or(f64::INFINITY, |(_, q)| p.dist(q))
	}

	/// Whether the whole shape lies in the box from its lowest corner `lo` to its highest `hi`.
	pub fn within(&self, lo: Pt, hi: Pt) -> bool {
		let inside = |p: Pt| (lo.x..=hi.x).contains(&p.x) && (lo.y..=hi.y).contains(&p.y);
		match self {
			Shape::Point(p) => inside(*p),
			Shape::Line(..) | Shape::Ray(..) => false,
			Shape::Segment(a, b) | Shape::Vector(a, b) => inside(*a) && inside(*b),
			Shape::Circle { centre, radius } => {
				let r = Pt::new(*radius, *radius);
				inside(*centre - r) && inside(*centre + r)
			}
			Shape::Arc {
				centre,
				radius,
				start,
				sweep,
			} => (0..=32).all(|i| {
				let a = start + sweep * f64::from(i) / 32.0;
				inside(*centre + Pt::new(a.cos(), a.sin()) * *radius)
			}),
			Shape::Polygon(v) => v.iter().all(|p| inside(*p)),
			Shape::Curve(v) => v.iter().flatten().all(|p| inside(*p)),
		}
	}

	/// Whether `p` is inside a polygon or circle (for selecting a filled shape).
	pub fn contains(&self, p: Pt) -> bool {
		match self {
			Shape::Circle { centre, radius } => p.dist(*centre) <= *radius,
			Shape::Polygon(v) => {
				let mut inside = false;
				for (a, b) in self.edges() {
					if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
						inside = !inside;
					}
				}
				inside && v.len() >= 3
			}
			_ => false,
		}
	}

	/// Whether point `p` of the whole line or circle is on this part of it.
	pub(crate) fn holds(&self, p: Pt) -> bool {
		match self.linear() {
			Some((a, b, ..)) => self.on_linear((p - a).dot(b - a) / (b - a).dot(b - a)),
			None => self.on_arc(p),
		}
	}

	fn on_linear(&self, s: f64) -> bool {
		self.linear()
			.is_some_and(|(_, _, lo, hi)| s >= lo - 1e-9 && s <= hi + 1e-9)
	}

	fn on_arc(&self, p: Pt) -> bool {
		match self {
			Shape::Arc {
				centre, start, sweep, ..
			} => {
				let f = (((p - *centre).angle() - start) * sweep.signum()).rem_euclid(TAU);
				f <= sweep.abs() + 1e-9 || f >= TAU - 1e-9
			}
			_ => true,
		}
	}
}

/// Where two shapes cross, in a fixed order: along the first shape when it is straight, otherwise counter-clockwise
/// seen from the first circle's centre, starting left of the line between the centres.
// A fixed order, not branch continuity: a crossing can swap with its twin when a drag turns the figure over.
pub fn intersect(a: &Shape, b: &Shape) -> Vec<Pt> {
	if let Shape::Polygon(_) | Shape::Curve(_) = a {
		return a
			.edges()
			.iter()
			.flat_map(|&(p, q)| intersect(&Shape::Segment(p, q), b))
			.collect();
	}
	if let Shape::Polygon(_) | Shape::Curve(_) = b {
		let mut out: Vec<Pt> = b
			.edges()
			.iter()
			.flat_map(|&(p, q)| intersect(a, &Shape::Segment(p, q)))
			.collect();
		if let Some((p, q, _, _)) = a.linear() {
			let d = q - p;
			out.sort_by(|x, y| (*x - p).dot(d).total_cmp(&(*y - p).dot(d)));
		}
		return out;
	}
	match (a.linear(), b.linear(), a.round(), b.round()) {
		(Some((p, q, _, _)), Some((r, s, _, _)), _, _) => {
			let (d, e) = (q - p, s - r);
			let den = d.cross(e);
			if den.abs() <= EPS {
				return Vec::new();
			}
			let t = (r - p).cross(e) / den;
			let u = (r - p).cross(d) / den;
			if a.on_linear(t) && b.on_linear(u) {
				vec![p + d * t]
			} else {
				Vec::new()
			}
		}
		(Some((p, q, _, _)), None, _, Some((c, r))) => line_circle(p, q, c, r)
			.into_iter()
			.filter(|&(t, x)| a.on_linear(t) && b.on_arc(x))
			.map(|(_, x)| x)
			.collect(),
		(None, Some(_), Some(_), _) => intersect(b, a),
		(None, None, Some((c1, r1)), Some((c2, r2))) => circle_circle(c1, r1, c2, r2)
			.into_iter()
			.filter(|&x| a.on_arc(x) && b.on_arc(x))
			.collect(),
		_ => Vec::new(),
	}
}

/// Crossings of the line `p + t·(q − p)` with a circle, by `t`.
fn line_circle(p: Pt, q: Pt, c: Pt, r: f64) -> Vec<(f64, Pt)> {
	let d = q - p;
	let (a, b, k) = (d.dot(d), 2.0 * (p - c).dot(d), (p - c).dot(p - c) - r * r);
	if a <= EPS {
		return Vec::new();
	}
	let disc = b * b - 4.0 * a * k;
	if disc < -1e-9 * (b * b).max(1.0) {
		return Vec::new();
	}
	let root = disc.max(0.0).sqrt();
	let mut ts = vec![(-b - root) / (2.0 * a)];
	if root > EPS {
		ts.push((-b + root) / (2.0 * a));
	}
	ts.into_iter().map(|t| (t, p + d * t)).collect()
}

/// Crossings of two circles: the one left of the direction from the first centre to the second first.
fn circle_circle(c1: Pt, r1: f64, c2: Pt, r2: f64) -> Vec<Pt> {
	let d = c1.dist(c2);
	if d <= EPS || d > r1 + r2 + 1e-9 || d < (r1 - r2).abs() - 1e-9 {
		return Vec::new();
	}
	let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
	let h = (r1 * r1 - a * a).max(0.0).sqrt();
	let u = (c2 - c1) * (1.0 / d);
	let m = c1 + u * a;
	if h <= EPS {
		return vec![m];
	}
	vec![m + u.perp() * h, m - u.perp() * h]
}

/// The circle through three points: centre and radius; `None` when they are on one line.
pub fn circumcircle(a: Pt, b: Pt, c: Pt) -> Option<(Pt, f64)> {
	let d = 2.0 * (b - a).cross(c - a);
	if d.abs() <= EPS {
		return None;
	}
	let (ab, ac) = (b - a, c - a);
	let o = Pt::new(
		(ac.y * ab.dot(ab) - ab.y * ac.dot(ac)) / d,
		(ab.x * ac.dot(ac) - ac.x * ab.dot(ab)) / d,
	);
	Some((a + o, o.len()))
}
