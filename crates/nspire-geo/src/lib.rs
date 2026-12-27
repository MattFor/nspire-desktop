//! TI-Nspire plane geometry without widgets. A [`Figure`] holds objects, each defined by its parents (two points
//! for a segment, a circle and a point for a tangent); [`Figure::shapes`] works every object out again, so moving a
//! free point moves everything built on it.
//!
//! Coordinates are TI's figure coordinates: page units, y up. Geometry pages draw with it; `nspire-doc` maps TI's
//! saved constructions onto it.

mod conic;
mod curve;
mod graph;
mod shape;
mod spread;
mod stroke;

pub use conic::Line;
pub use curve::across;
pub use graph::Graph;
use graph::crossings;
pub use shape::{EPS, Pt, Shape, circumcircle, intersect};
pub use spread::{processors, spread};
pub use stroke::{Stroke, parabola_of, read_stroke};

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::sync::{Arc, OnceLock};

/// An object's place in its figure.
pub type Id = usize;

/// How an object is built.
#[derive(Debug, Clone, PartialEq)]
pub enum Def {
	/// A free point.
	Point(Pt),
	/// A function's graph in the page's analytic window. A point on it is at `t` its x, page units.
	Graph(Graph),
	/// A point on an object at position `t` ([`Shape::at`], on a conic [`Conic::at`]).
	PointOn {
		/// The object.
		on: Id,
		/// Its position.
		t: f64,
	},
	/// One crossing of two objects, the `index`th in [`intersect`]'s order.
	Intersection {
		/// First object.
		a: Id,
		/// Second object.
		b: Id,
		/// Which crossing.
		index: usize,
	},
	/// The line through two points.
	Line(Id, Id),
	/// The segment between two points.
	Segment(Id, Id),
	/// The ray from a point through another.
	Ray(Id, Id),
	/// The line through a point in a fixed direction (TI's Line tool).
	LineDir {
		/// The point.
		point: Id,
		/// The direction, any length but 0.
		dir: Pt,
	},
	/// The ray from a point in a fixed direction (TI's Ray tool).
	RayDir {
		/// The point.
		point: Id,
		/// The direction, any length but 0.
		dir: Pt,
	},
	/// The vector from a point to another.
	Vector(Id, Id),
	/// The tangent to a circle, an arc or a graph at a point on it.
	Tangent {
		/// The circle, arc or graph.
		to: Id,
		/// The point.
		at: Id,
	},
	/// A circle by its centre and a point on it.
	Circle {
		/// Centre point.
		centre: Id,
		/// A point on the circle.
		through: Id,
	},
	/// A circle by its centre and a fixed radius.
	CircleRadius {
		/// Centre point.
		centre: Id,
		/// Radius in page units.
		radius: f64,
	},
	/// The arc from the first point through the second to the third.
	Arc(Id, Id, Id),
	/// The ellipse with the first two points as foci through the third, as [`ELLIPSE_POINTS`] corners.
	Ellipse(Id, Id, Id),
	/// The hyperbola with the first two points as foci through the third: [`hyperbola`].
	Hyperbola(Id, Id, Id),
	/// The conic through five points: [`conic_through`].
	Conic5([Id; 5]),
	/// The parabola with the first point as focus and the second as vertex: [`parabola`].
	Parabola(Id, Id),
	/// The parabola with a point as focus and a straight object as directrix: [`parabola`].
	ParabolaLine {
		/// The focus.
		focus: Id,
		/// The line, segment, ray or vector.
		line: Id,
	},
	/// A triangle by its corners.
	Triangle(Id, Id, Id),
	/// A rectangle: one side from the first point to the second, the opposite side through the third point's level.
	Rectangle(Id, Id, Id),
	/// A polygon by its corners, at least three.
	Polygon(Vec<Id>),
	/// A regular polygon by its centre, one corner and its number of sides; a star when `step` is above 1.
	RegularPolygon {
		/// Centre point.
		centre: Id,
		/// A corner.
		vertex: Id,
		/// Sides, at least three.
		sides: u32,
		/// How many of the `sides` equal turns lie between neighbouring corners: 1 to `sides − 1` (TI's `r`).
		step: u32,
	},
	/// The line through a point at right angles to a straight object.
	Perpendicular {
		/// The line, segment, ray or vector.
		to: Id,
		/// The point.
		through: Id,
	},
	/// The line through a point parallel to a straight object.
	Parallel {
		/// The line, segment, ray or vector.
		to: Id,
		/// The point.
		through: Id,
	},
	/// The perpendicular bisector of a segment.
	PerpBisector(Id),
	/// The line that halves the angle at the second point.
	AngleBisector(Id, Id, Id),
	/// The midpoint of a segment.
	Midpoint(Id),
	/// The point midway between two points.
	Middle(Id, Id),
	/// The mark of the angle at the second point: [`angle_mark`].
	AngleMark(Id, Id, Id),
	/// The mark of the directed angle at the second point: [`dir_angle_mark`].
	DirAngleMark(Id, Id, Id),
	/// The path of point `traced` while point `driver` runs along the object it is on: the positions at
	/// [`LOCUS_POINTS`] places as a closed polygon (there and back on an object with two ends). Another object leaves
	/// its outline at each place, a [`Shape::Curve`] of them all.
	Locus {
		/// A point on an object.
		driver: Id,
		/// A point or another object built on it.
		traced: Id,
	},
	/// A circle by its centre and a segment's length (TI's Compass).
	CircleSeg {
		/// Centre point.
		centre: Id,
		/// The segment whose length is the radius.
		segment: Id,
	},
	/// A rectangle on the side from `a` to `b`, `height` away along that side turned +90° (TI's Rectangle).
	RectSide {
		/// First corner.
		a: Id,
		/// Second corner.
		b: Id,
		/// Signed height, page units.
		height: f64,
	},
	/// Corner `index` of a polygon, counted from 0; end 0 or 1 of a segment; the centre (0) of a circle.
	Vertex {
		/// The polygon, triangle, rectangle, segment or circle.
		of: Id,
		/// Which corner.
		index: usize,
	},
	/// Side `index` of a polygon, from corner `index` to the next one.
	Side {
		/// The polygon, triangle or rectangle.
		of: Id,
		/// Which side, counted from 0.
		index: usize,
	},
	/// The perpendicular bisector of two points.
	PerpBisectorOf(Id, Id),
	/// The image of an object under a transformation (TI's Transformation menu).
	Image {
		/// The object: a point, a straight object, a circle, an arc or a polygon.
		of: Id,
		/// The transformation.
		by: Map,
	},
	/// The point a distance along a straight object from its first point, or from a point on a circle or polygon:
	/// counter-clockwise, or in the order of its corners (TI's Measurement transfer).
	Transfer {
		/// The straight object, circle or polygon.
		on: Id,
		/// Where the distance starts on a circle or polygon.
		from: Option<Id>,
		/// The distance.
		by: Distance,
	},
}

/// A distance in page units: fixed, or a length on the figure that changes with it.
#[derive(Debug, Clone, PartialEq)]
pub enum Distance {
	/// Page units.
	Fixed(f64),
	/// [`length`] of these objects, times a factor.
	Length(Vec<Id>, f64),
}

/// A transformation of the plane, by the objects that define it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Map {
	/// A half-turn about a point (Symmetry).
	HalfTurn(Id),
	/// A mirror in a line, segment, ray or vector (Reflection).
	Mirror(Id),
	/// A shift by a vector (Translation).
	Shift(Id),
	/// A turn about a point, in degrees counter-clockwise (Rotation).
	Turn {
		/// Centre point.
		centre: Id,
		/// The angle.
		degrees: f64,
	},
	/// A scale about a point (Dilation).
	Scale {
		/// Centre point.
		centre: Id,
		/// The factor, not 0.
		factor: f64,
	},
}

/// An affine map `p ↦ m·p + t`.
struct Affine {
	m: [f64; 4],
	t: Pt,
}

impl Affine {
	fn of(by: &Map, s: &[Option<Shape>]) -> Option<Affine> {
		let p = |id| point(s, id);
		let about = |c: Pt, m: [f64; 4]| Affine {
			m,
			t: c - Pt::new(m[0] * c.x + m[1] * c.y, m[2] * c.x + m[3] * c.y),
		};
		Some(match *by {
			Map::HalfTurn(c) => about(p(c)?, [-1.0, 0.0, 0.0, -1.0]),
			Map::Mirror(l) => {
				let (a, b, ..) = s.get(l)?.as_ref()?.linear()?;
				let u = (b - a).unit()?;
				let (xx, xy, yy) = (u.x * u.x, u.x * u.y, u.y * u.y);
				about(a, [2.0 * xx - 1.0, 2.0 * xy, 2.0 * xy, 2.0 * yy - 1.0])
			}
			Map::Shift(v) => match s.get(v)?.as_ref()? {
				Shape::Vector(a, b) => Affine {
					m: [1.0, 0.0, 0.0, 1.0],
					t: *b - *a,
				},
				_ => return None,
			},
			Map::Turn { centre, degrees } => {
				let (sin, cos) = degrees.to_radians().sin_cos();
				about(p(centre)?, [cos, -sin, sin, cos])
			}
			Map::Scale { centre, factor } => about(p(centre)?, [factor, 0.0, 0.0, factor]),
		})
	}

	fn apply(&self, q: Pt) -> Pt {
		Pt::new(self.m[0] * q.x + self.m[1] * q.y, self.m[2] * q.x + self.m[3] * q.y) + self.t
	}

	/// The image of a shape: a circle's radius scales, a mirror turns an arc the other way.
	fn shape(&self, shape: &Shape) -> Option<Shape> {
		let f = |q: &Pt| self.apply(*q);
		let det = self.m[0] * self.m[3] - self.m[1] * self.m[2];
		Some(match shape {
			Shape::Point(q) => Shape::Point(f(q)),
			Shape::Line(a, b) => Shape::Line(f(a), f(b)),
			Shape::Ray(a, b) => Shape::Ray(f(a), f(b)),
			Shape::Segment(a, b) => Shape::Segment(f(a), f(b)),
			Shape::Vector(a, b) => Shape::Vector(f(a), f(b)),
			Shape::Polygon(v) => Shape::Polygon(v.iter().map(f).collect()),
			Shape::Curve(v) => Shape::Curve(v.iter().map(|piece| piece.iter().map(f).collect()).collect()),
			Shape::Circle { centre, radius } => Shape::Circle {
				centre: f(centre),
				radius: radius * det.abs().sqrt(),
			},
			Shape::Arc {
				centre,
				radius,
				start,
				sweep,
			} => {
				let c = f(centre);
				Shape::Arc {
					centre: c,
					radius: radius * det.abs().sqrt(),
					start: (f(&(*centre + Pt::new(start.cos(), start.sin()) * *radius)) - c).angle(),
					sweep: sweep * det.signum(),
				}
			}
		})
	}
}

/// What a definition needs of a parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
	Point,
	Round,
	Straight,
	Segment,
	Any,
}

impl Def {
	/// The objects it is built on.
	pub fn parents(&self) -> Vec<Id> {
		self.needs().into_iter().map(|(id, _)| id).collect()
	}

	fn needs(&self) -> Vec<(Id, Need)> {
		use Need::{Any, Point as P, Round, Segment as Seg, Straight};
		match self {
			Def::Point(_) | Def::Graph(_) => Vec::new(),
			Def::Locus { driver, traced } => vec![(*driver, P), (*traced, Any)],
			Def::PointOn { on, .. } => vec![(*on, Any)],
			Def::Intersection { a, b, .. } => vec![(*a, Any), (*b, Any)],
			Def::Line(a, b) | Def::Segment(a, b) | Def::Ray(a, b) | Def::Vector(a, b) => vec![(*a, P), (*b, P)],
			Def::Tangent { to, at } => vec![(*to, Round), (*at, P)],
			Def::Circle { centre, through } => vec![(*centre, P), (*through, P)],
			Def::CircleRadius { centre, .. } => vec![(*centre, P)],
			Def::LineDir { point, .. } | Def::RayDir { point, .. } => vec![(*point, P)],
			Def::Parabola(f, v) => vec![(*f, P), (*v, P)],
			Def::ParabolaLine { focus, line } => vec![(*focus, P), (*line, Straight)],
			Def::Arc(a, b, c)
			| Def::Ellipse(a, b, c)
			| Def::Hyperbola(a, b, c)
			| Def::Triangle(a, b, c)
			| Def::Rectangle(a, b, c)
			| Def::AngleBisector(a, b, c)
			| Def::AngleMark(a, b, c)
			| Def::DirAngleMark(a, b, c) => {
				vec![(*a, P), (*b, P), (*c, P)]
			}
			Def::Perpendicular { to, through } | Def::Parallel { to, through } => vec![(*to, Straight), (*through, P)],
			Def::PerpBisector(s) | Def::Midpoint(s) => vec![(*s, Seg)],
			Def::Middle(a, b) | Def::PerpBisectorOf(a, b) => vec![(*a, P), (*b, P)],
			Def::Polygon(v) => v.iter().map(|&i| (i, P)).collect(),
			Def::Conic5(v) => v.iter().map(|&i| (i, P)).collect(),
			Def::RegularPolygon { centre, vertex, .. } => vec![(*centre, P), (*vertex, P)],
			Def::CircleSeg { centre, segment } => vec![(*centre, P), (*segment, Seg)],
			Def::RectSide { a, b, .. } => vec![(*a, P), (*b, P)],
			Def::Vertex { of, .. } | Def::Side { of, .. } => vec![(*of, Any)],
			Def::Transfer { on, from, by } => {
				let mut v = vec![(*on, if from.is_some() { Any } else { Straight })];
				v.extend(from.map(|p| (p, P)));
				if let Distance::Length(ids, _) = by {
					v.extend(ids.iter().map(|&i| (i, Any)));
				}
				v
			}
			Def::Image { of, by } => {
				let mut v = vec![(*of, Any)];
				v.push(match *by {
					Map::HalfTurn(c) | Map::Turn { centre: c, .. } | Map::Scale { centre: c, .. } => (c, P),
					Map::Mirror(l) | Map::Shift(l) => (l, Straight),
				});
				v
			}
		}
	}

	/// Whether it makes a point.
	pub fn is_point(&self) -> bool {
		matches!(
			self,
			Def::Point(_)
				| Def::PointOn { .. }
				| Def::Intersection { .. }
				| Def::Midpoint(_)
				| Def::Middle(..)
				| Def::Vertex { .. }
				| Def::Transfer { .. }
		)
	}

	fn is_straight(&self) -> bool {
		matches!(
			self,
			Def::Line(..)
				| Def::Segment(..)
				| Def::Ray(..)
				| Def::Vector(..)
				| Def::LineDir { .. }
				| Def::RayDir { .. }
				| Def::Tangent { .. }
				| Def::Perpendicular { .. }
				| Def::Parallel { .. }
				| Def::PerpBisector(_)
				| Def::PerpBisectorOf(..)
				| Def::Side { .. }
				| Def::AngleBisector(..)
		)
	}

	fn is_round(&self) -> bool {
		matches!(
			self,
			Def::Circle { .. } | Def::CircleRadius { .. } | Def::CircleSeg { .. } | Def::Arc(..)
		)
	}

	fn is_graph(&self) -> bool {
		matches!(self, Def::Graph(_))
	}

	fn is_conic(&self) -> bool {
		matches!(
			self,
			Def::Ellipse(..) | Def::Hyperbola(..) | Def::Conic5(_) | Def::Parabola(..) | Def::ParabolaLine { .. }
		)
	}
}

/// Why an object cannot be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
	/// A parent id that names no object (or a later one).
	NoObject(Id),
	/// A parent of the wrong kind, e.g. a circle where a point is needed.
	WrongKind(Id),
	/// Too few corners or sides, or the same point twice where two are needed.
	Degenerate,
}

impl std::fmt::Display for Error {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Error::NoObject(id) => write!(f, "no object {id}"),
			Error::WrongKind(id) => write!(f, "object {id} cannot be used here"),
			Error::Degenerate => f.write_str("the object would be degenerate"),
		}
	}
}

impl std::error::Error for Error {}

/// Objects in the order they were made; a parent always comes before its children.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Figure {
	objects: Vec<Option<Def>>,
	/// For each object, the one whose kind it has: itself, or for an image what it is an image of.
	base: Vec<Id>,
	worked: Worked,
}

/// What [`Figure::shapes`] worked out, until the figure changes. It is no part of what a figure is.
#[derive(Debug, Clone, Default)]
struct Worked(OnceLock<Arc<[Option<Shape>]>>);

impl PartialEq for Worked {
	fn eq(&self, _: &Worked) -> bool {
		true
	}
}

/// What one run of [`Figure::shapes`] may still do, and what it need not do again.
struct Work<'a> {
	/// Corners it may read and make.
	left: usize,
	/// The crossings of a graph with another object: each of them is an object of its own.
	met: Met,
	/// Those of two graphs, which nothing on the page moves.
	graphs: &'a Met,
}

/// The crossings of pairs of objects.
type Met = HashMap<(Id, Id), Vec<Pt>>;

impl Figure {
	/// An empty figure.
	pub fn new() -> Figure {
		Figure::default()
	}

	/// What an object is: an image is what its object is.
	fn kind(&self, id: Id) -> Option<&Def> {
		self.get(id)?;
		self.get(*self.base.get(id)?)
	}

	/// Adds an object built on earlier ones; returns its id.
	pub fn add(&mut self, def: Def) -> Result<Id, Error> {
		for (id, need) in def.needs() {
			let parent = self.kind(id).ok_or(Error::NoObject(id))?;
			let fits = match need {
				Need::Point => parent.is_point(),
				Need::Round => parent.is_round() || parent.is_conic() || self.graph(id).is_some(),
				Need::Straight => parent.is_straight(),
				Need::Segment => matches!(parent, Def::Segment(..) | Def::Side { .. }),
				Need::Any => true,
			};
			if !fits {
				return Err(Error::WrongKind(id));
			}
		}
		let parents = def.parents();
		// Linear: a foreign polygon can have many corners.
		let distinct = |n: usize| {
			let mut seen = std::collections::HashSet::new();
			parents.iter().take(n).all(|p| seen.insert(*p))
		};
		let ok = match &def {
			Def::Polygon(v) => v.len() >= 3 && distinct(v.len()),
			Def::Conic5(_) => distinct(5),
			Def::RegularPolygon { sides, step, .. } => *sides >= 3 && (1..*sides).contains(step) && distinct(2),
			// One of them straight or round: two polygons would cross every side with every side.
			Def::Intersection { a, b, .. } => {
				let path = |id: Id| {
					self.kind(id)
						.is_some_and(|d| d.is_straight() || d.is_round() || d.is_graph() || d.is_conic())
				};
				a != b && (path(*a) || path(*b))
			}
			Def::Locus { driver, traced } => driver < traced && matches!(self.get(*driver), Some(Def::PointOn { .. })),
			Def::LineDir { dir, .. } | Def::RayDir { dir, .. } => dir.is_finite() && dir.len() > EPS,
			Def::RectSide { height, .. } => height.is_finite() && height.abs() > EPS && distinct(2),
			Def::CircleSeg { .. } | Def::Vertex { .. } | Def::Side { .. } => true,
			Def::Transfer { by, .. } => match by {
				Distance::Fixed(d) => d.is_finite(),
				Distance::Length(ids, times) => (1..=2).contains(&ids.len()) && times.is_finite(),
			},
			Def::Image { by, .. } => match by {
				Map::Turn { degrees, .. } => degrees.is_finite(),
				Map::Scale { factor, .. } => factor.is_finite() && *factor != 0.0,
				_ => true,
			},
			Def::PointOn { .. }
			| Def::ParabolaLine { .. }
			| Def::Tangent { .. }
			| Def::CircleRadius { .. }
			| Def::Point(_)
			| Def::Graph(_)
			| Def::Perpendicular { .. }
			| Def::Parallel { .. }
			| Def::PerpBisector(_)
			| Def::Midpoint(_) => true,
			_ => distinct(parents.len()),
		};
		if !ok {
			return Err(Error::Degenerate);
		}
		self.base.push(match &def {
			Def::Image { of, .. } => self.base[*of],
			_ => self.objects.len(),
		});
		self.objects.push(Some(def));
		self.worked = Worked::default();
		Ok(self.objects.len() - 1)
	}

	/// The definition of object `id`, unless it was removed.
	pub fn get(&self, id: Id) -> Option<&Def> {
		self.objects.get(id).and_then(Option::as_ref)
	}

	/// One more than the largest id.
	pub fn len(&self) -> usize {
		self.objects.len()
	}

	/// No objects were ever added.
	pub fn is_empty(&self) -> bool {
		self.objects.is_empty()
	}

	/// Every object worked out, by id: `None` for removed objects and for those that do not exist in the current
	/// position (two parallel lines' crossing, a point on a removed object).
	pub fn shapes(&self) -> Arc<[Option<Shape>]> {
		self.worked.0.get_or_init(|| self.work_out().into()).clone()
	}

	fn work_out(&self) -> Vec<Option<Shape>> {
		let mut out: Vec<Option<Shape>> = Vec::with_capacity(self.objects.len());
		// A foreign file can make small objects into big work (many big polygons, their images, loci over them):
		// past this many corners read and made, the rest stays undrawn.
		let mut work = Work {
			left: WORK,
			met: Met::new(),
			graphs: &self.graphs_met(),
		};
		for def in &self.objects {
			let s = match def {
				Some(Def::Locus { driver, traced }) => self.locus(*driver, *traced, &out, &mut work),
				Some(d) => self.charged(d, &out, &mut work),
				None => None,
			};
			out.push(s);
		}
		out
	}

	/// The crossings of the graphs with each other, over the processors: no more than [`WORK`] lets the page have.
	fn graphs_met(&self) -> Met {
		// A thread is worth its start from about a millisecond of work.
		const EACH: usize = 6_000;
		let mut left = WORK;
		let mut seen = HashSet::new();
		let pairs: Vec<_> = (self.objects.iter().flatten())
			.filter_map(|def| match def {
				Def::Intersection { a, b, .. } => Some(((*a, *b), self.graph(*a)?, self.graph(*b)?)),
				_ => None,
			})
			.filter(|(ids, ..)| seen.insert(*ids))
			.map_while(|pair| {
				left = left.checked_sub(pair.1.search())?;
				Some(pair)
			})
			.collect();
		let met = spread(&pairs, (WORK - left) / EACH, |(_, g, h)| g.meets(h));
		pairs.iter().map(|(ids, ..)| *ids).zip(met).collect()
	}

	/// The graph that object `id` is.
	fn graph(&self, id: Id) -> Option<&Graph> {
		match self.get(id)? {
			Def::Graph(g) => Some(g),
			_ => None,
		}
	}

	/// Whether object `id` is a conic.
	fn is_conic(&self, id: Id) -> bool {
		self.kind(id).is_some_and(Def::is_conic)
	}

	/// The exact conic that object `id` is, for a search along it, which costs as much as its corners.
	fn exact(&self, id: Id, out: &[Option<Shape>], budget: &mut usize) -> Option<Conic> {
		// An image of an image goes back to the conic itself: at most so many steps.
		let cost = 2 * PARABOLA_POINTS + (id - self.base[id]);
		*budget = budget.checked_sub(cost).unwrap_or_default();
		if *budget == 0 {
			return None;
		}
		self.rail(id, out)
	}

	/// [`charged`], with what hangs on a graph or a conic worked out from its function, not from its corners.
	fn charged(&self, def: &Def, out: &[Option<Shape>], work: &mut Work) -> Option<Shape> {
		let on = match def {
			Def::PointOn { on: a, .. } | Def::Tangent { to: a, .. } => *a,
			Def::Intersection { a, b, index } => {
				if ![*a, *b].iter().any(|&i| self.graph(i).is_some() || self.is_conic(i)) {
					return charged(def, out, &mut work.left);
				}
				if !work.met.contains_key(&(*a, *b)) {
					let met = self.meet(*a, *b, out, work);
					work.met.insert((*a, *b), met);
				}
				return work.met[&(*a, *b)].get(*index).copied().map(Shape::Point);
			}
			_ => return charged(def, out, &mut work.left),
		};
		let conic = if self.is_conic(on) {
			Some(self.exact(on, out, &mut work.left)?)
		} else {
			None
		};
		match (def, conic, self.graph(on)) {
			(Def::PointOn { t, .. }, Some(c), _) => c.at(*t).map(Shape::Point),
			(Def::PointOn { t, .. }, _, Some(g)) => g.at(*t).map(Shape::Point),
			(Def::Tangent { at, .. }, Some(c), _) => {
				let p = point(out, *at)?;
				Some(Shape::Line(p, p + c.direction(c.project(p)?.0)?))
			}
			(Def::Tangent { at, .. }, _, Some(g)) => {
				let p = point(out, *at)?;
				Some(Shape::Line(p, p + g.direction(p.x)?.unit()?))
			}
			_ => charged(def, out, &mut work.left),
		}
	}

	/// Where objects `a` and `b` cross: with a graph or a conic from left to right, else as [`intersect`] says.
	pub fn crossings(&self, a: Id, b: Id) -> Vec<Pt> {
		let mut work = Work {
			left: WORK,
			met: Met::new(),
			graphs: &Met::new(),
		};
		self.meet(a, b, &self.shapes(), &mut work)
	}

	fn meet(&self, a: Id, b: Id, out: &[Option<Shape>], work: &mut Work) -> Vec<Pt> {
		let budget = &mut work.left;
		let (graph, other) = if self.graph(a).is_some() { (a, b) } else { (b, a) };
		let Some(Some(s)) = out.get(other) else {
			return Vec::new();
		};
		let g = self.graph(graph);
		let (first, second) = if self.is_conic(other) {
			(other, graph)
		} else {
			(graph, other)
		};
		if self.is_conic(first) {
			let Some(c) = self.exact(first, out, budget) else {
				return Vec::new();
			};
			if let Some(g) = g {
				*budget = budget.saturating_sub(g.search());
				return c.meets(g);
			}
			let conic = if self.is_conic(second) {
				match self.exact(second, out, budget) {
					None => return Vec::new(),
					c => c,
				}
			} else {
				None
			};
			return match out.get(second) {
				Some(Some(s)) => c.crossings(s, conic),
				_ => Vec::new(),
			};
		}
		let Some(g) = g else {
			return match out.get(graph) {
				Some(Some(t)) if graph == a => intersect(t, s),
				Some(Some(t)) => intersect(s, t),
				_ => Vec::new(),
			};
		};
		let Some(left) = budget.checked_sub(g.search()) else {
			*budget = 0;
			return Vec::new();
		};
		*budget = left;
		match work.graphs.get(&(a, b)) {
			Some(met) => met.clone(),
			None => crossings(g, s, self.graph(other)),
		}
	}

	/// The places on `path`, object `on`, that a point running along it takes, and whether the path has two ends.
	fn places(&self, on: Id, path: &Shape) -> Option<(Vec<f64>, bool)> {
		let n = LOCUS_POINTS;
		if self.is_conic(on) {
			let ellipse = matches!(path, Shape::Polygon(v) if v.len() == ELLIPSE_POINTS);
			return ellipse.then(|| ((0..n).map(|k| TAU / 2.0 * k as f64 / n as f64).collect(), false));
		}
		let round = |to: f64| (0..n).map(|k| to * k as f64 / n as f64).collect();
		let along = |lo: f64, hi: f64| (0..n).map(|k| lo + (hi - lo) * k as f64 / (n - 1) as f64).collect();
		Some(match path {
			Shape::Curve(_) => {
				let (lo, hi) = self.graph(on)?.span()?;
				(along(lo, hi), true)
			}
			Shape::Circle { .. } => (round(TAU), false),
			Shape::Segment(..) | Shape::Vector(..) | Shape::Arc { .. } => (along(0.0, 1.0), true),
			// Each corner is a place.
			Shape::Polygon(v) if (1..n).contains(&v.len()) => {
				let each = n.div_ceil(v.len());
				((0..v.len() * each).map(|k| k as f64 / each as f64).collect(), false)
			}
			Shape::Polygon(v) => (round(v.len() as f64), false),
			// Far to both sides, close together near the line's own points.
			Shape::Line(a, b) | Shape::Ray(a, b) => {
				let from = if matches!(path, Shape::Line(..)) { -89.0 } else { 0.0 };
				let far = |d: f64| 10.0 * d.to_radians().tan() / a.dist(*b);
				(along(from, 89.0).into_iter().map(far).collect(), true)
			}
			Shape::Point(_) => return None,
		})
	}

	/// A locus: object `traced` worked out again with `driver` at each of [`LOCUS_POINTS`] places on its path.
	fn locus(&self, driver: Id, traced: Id, out: &[Option<Shape>], work: &mut Work) -> Option<Shape> {
		let Some(Def::PointOn { on, .. }) = self.get(driver) else {
			return None;
		};
		let budget = &mut work.left;
		let path = out.get(*on)?.as_ref()?;
		let graph = self.graph(*on);
		let conic = if self.is_conic(*on) {
			self.exact(*on, out, budget)
		} else {
			None
		};
		let (ts, ends) = self.places(*on, path)?;
		// The copy below costs every corner before `traced`.
		let copy = out.get(..=traced)?.iter().map(size).fold(0, usize::saturating_add);
		let Some(left) = budget.checked_sub(copy) else {
			*budget = 0;
			return None;
		};
		*budget = left;
		let mut tmp = out[..=traced].to_vec();
		let mut pts = Vec::with_capacity(ts.len());
		let mut copies = Vec::new();
		for t in ts {
			tmp[driver] = match (graph, conic) {
				(Some(g), _) => g.at(t),
				(_, Some(c)) => c.at(t),
				_ => path.at(t),
			}
			.map(Shape::Point);
			// The crossings move with the driver.
			let mut work = Work {
				left: *budget,
				met: Met::new(),
				graphs: work.graphs,
			};
			for j in driver + 1..=traced {
				tmp[j] = match &self.objects[j] {
					Some(Def::Locus { .. }) | None => None,
					Some(d) => {
						let s = self.charged(d, &tmp, &mut work);
						*budget = work.left;
						if *budget == 0 {
							return None;
						}
						s
					}
				};
			}
			match &tmp[traced] {
				Some(Shape::Point(p)) => pts.push(*p),
				Some(s) => {
					let copy = s.outline();
					*budget = budget.saturating_sub(copy.iter().map(Vec::len).sum());
					copies.extend(copy);
				}
				None => {}
			}
		}
		if !copies.is_empty() {
			return Some(Shape::Curve(copies));
		}
		if ends {
			let back: Vec<Pt> = pts
				.iter()
				.rev()
				.skip(1)
				.take(pts.len().saturating_sub(2))
				.copied()
				.collect();
			pts.extend(back);
		}
		(pts.len() >= 2).then_some(Shape::Polygon(pts))
	}

	/// Moves a point the user drags: a free point goes to `to`, a point on an object to the nearest position on it.
	/// Other points cannot be dragged; returns whether anything moved.
	pub fn move_point(&mut self, id: Id, to: Pt) -> bool {
		if !to.is_finite() {
			return false;
		}
		let on = match self.get(id) {
			Some(Def::PointOn { on, .. }) => *on,
			Some(Def::Point(_)) => {
				self.objects[id] = Some(Def::Point(to));
				self.worked = Worked::default();
				return true;
			}
			_ => return false,
		};
		let shapes = self.shapes();
		let near = if self.is_conic(on) {
			self.rail(on, &shapes).and_then(|c| c.project(to))
		} else {
			shapes.get(on).and_then(Option::as_ref).and_then(|s| s.project(to))
		};
		let Some((t, at)) = near else {
			return false;
		};
		let t = if self.graph(on).is_some() { at.x } else { t };
		self.objects[id] = Some(Def::PointOn { on, t });
		self.worked = Worked::default();
		true
	}

	/// The free points an object rests on, itself included when it is one: what moves when it is dragged.
	pub fn free_points(&self, id: Id) -> Vec<Id> {
		let mut seen = vec![false; self.objects.len()];
		let mut out = Vec::new();
		let mut todo = vec![id];
		while let Some(i) = todo.pop() {
			// Each object once: a figure can reach one point along many paths.
			if seen.get_mut(i).is_none_or(|s| std::mem::replace(s, true)) {
				continue;
			}
			match self.get(i) {
				Some(Def::Point(_)) => out.push(i),
				Some(d) => todo.extend(d.parents()),
				None => {}
			}
		}
		out.sort_unstable();
		out
	}

	/// Every object built on `id`, directly or not, by id.
	pub fn dependents(&self, id: Id) -> Vec<Id> {
		let mut hit = vec![false; self.objects.len()];
		if let Some(h) = hit.get_mut(id) {
			*h = true;
		}
		let mut out = Vec::new();
		for (i, def) in self.objects.iter().enumerate().skip(id + 1) {
			if def.as_ref().is_some_and(|d| d.parents().iter().any(|&p| hit[p])) {
				hit[i] = true;
				out.push(i);
			}
		}
		out
	}

	/// Removes an object and everything built on it; returns the removed ids.
	pub fn remove(&mut self, id: Id) -> Vec<Id> {
		if self.get(id).is_none() {
			return Vec::new();
		}
		let mut gone = vec![id];
		gone.extend(self.dependents(id));
		for &i in &gone {
			self.objects[i] = None;
		}
		self.worked = Worked::default();
		gone
	}
}

fn point(shapes: &[Option<Shape>], id: Id) -> Option<Pt> {
	match shapes.get(id)? {
		Some(Shape::Point(p)) => Some(*p),
		_ => None,
	}
}

/// The corners of one side of a parabola.
pub const PARABOLA_POINTS: usize = 241;

/// The parabola with focus `f` and vertex `v` as a path there and back (a [`Shape::Polygon`] that encloses
/// nothing): [`PARABOLA_POINTS`] corners, closer near the vertex, at most 100 units to each side and 1000 along
/// the axis. `None` when the focus is on the vertex. Pages draw [`parabola_pieces`] instead, out to the window.
// Hit tests and crossings use this finite path: a click on the drawn curve beyond 100 units misses it.
pub fn parabola(f: Pt, v: Pt) -> Option<Shape> {
	let p = f.dist(v);
	let axis = (f - v).unit()?;
	let side = axis.perp();
	let reach = (4.0 * p * 1000.0).sqrt().min(100.0);
	if !(p.is_finite() && reach > EPS && v.is_finite()) {
		return None;
	}
	let n = PARABOLA_POINTS;
	let pts: Vec<Pt> = (0..n)
		.map(|k| {
			let t = 2.0 * k as f64 / (n - 1) as f64 - 1.0;
			let s = reach * t * t * t;
			v + side * s + axis * (s * s / (4.0 * p))
		})
		.collect();
	let back: Vec<Pt> = pts.iter().rev().skip(1).take(n - 2).copied().collect();
	Some(Shape::Polygon(pts.into_iter().chain(back).collect()))
}

/// A conic's exact curve. [`Figure::shapes`] keeps conics as corners for hit tests.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Conic {
	/// The points `centre + u·cos t + v·sin t`: `u` and `v` are the half axes as vectors.
	Ellipse {
		/// Centre.
		centre: Pt,
		/// The half axis through the foci.
		u: Pt,
		/// The other half axis.
		v: Pt,
	},
	/// The parabola with this focus and vertex.
	Parabola {
		/// Focus.
		focus: Pt,
		/// Vertex.
		vertex: Pt,
	},
	/// The points `centre ± u·cosh s + v·sinh s`: two branches; `u` and `v` are the half axes as vectors.
	Hyperbola {
		/// Centre.
		centre: Pt,
		/// The half axis through the foci.
		u: Pt,
		/// The other half axis.
		v: Pt,
	},
}

impl Conic {
	/// The distance from `p` to the exact curve, as far out as it goes; [`Figure::shapes`] keeps a parabola and a
	/// hyperbola only out to 100 units.
	pub fn distance(self, p: Pt) -> f64 {
		let pieces: Vec<Vec<Pt>> = match self {
			Conic::Ellipse { centre, u, v } => vec![
				(0..=720)
					.map(|k| {
						let (s, c) = (TAU * f64::from(k) / 720.0).sin_cos();
						centre + u * c + v * s
					})
					.collect(),
			],
			Conic::Parabola { focus, vertex } => {
				// The curve inside a box around `p` reaching the vertex: a nearer point of it is in there.
				let r = p.dist(vertex) + 1.0;
				parabola_pieces(focus, vertex, p - Pt::new(r, r), p + Pt::new(r, r))
					.iter()
					.map(|[a, q, b]| {
						(0..=512)
							.map(|k| {
								let t = f64::from(k) / 512.0;
								*a * ((1.0 - t) * (1.0 - t)) + *q * (2.0 * t * (1.0 - t)) + *b * (t * t)
							})
							.collect()
					})
					.collect()
			}
			// The vertex is within `|u| + |v|` of the centre, a nearest point within twice that and `p`'s distance.
			Conic::Hyperbola { centre, u, v } => {
				hyperbola_pieces(centre, u, v, 2.0 * (p.dist(centre) + u.len() + v.len()))
			}
		};
		Shape::Curve(pieces).distance(p)
	}
}

/// The corners of one branch of a hyperbola.
pub const HYPERBOLA_POINTS: usize = 241;

/// The centre and half axes (`u` towards `g`, `v` across) of the hyperbola with foci `f`, `g` through `t`; `None`
/// when `t` is as far from both foci (a line) or on their line outside them (two rays).
fn hyperbola_axes(f: Pt, g: Pt, t: Pt) -> Option<(Pt, Pt, Pt)> {
	let a = (t.dist(f) - t.dist(g)).abs() / 2.0;
	let c = f.dist(g) / 2.0;
	let b = (c * c - a * a).sqrt();
	let u = (g - f).unit()?;
	(a > EPS && b > EPS && b.is_finite()).then_some(((f + g) * 0.5, u * a, u.perp() * b))
}

/// The hyperbola with foci `f`, `g` through `t` as its two branches ([`Shape::Curve`]), [`HYPERBOLA_POINTS`]
/// corners each, closer near the vertex: at most 100 units across the focal axis and 1000 along it. `None` as
/// for [`hyperbola_axes`]. Pages draw [`hyperbola_pieces`] instead, out to the window.
pub fn hyperbola(f: Pt, g: Pt, t: Pt) -> Option<Shape> {
	let (m, u, v) = hyperbola_axes(f, g, t)?;
	hyperbola_shape(m, u, v)
}

/// [`hyperbola`] from the centre and half axes (at right angles).
fn hyperbola_shape(m: Pt, u: Pt, v: Pt) -> Option<Shape> {
	// The end of sinh s: 100 units across, at most 1000 along.
	let end = (100.0 / v.len()).min(((1000.0 / u.len()).powi(2) - 1.0).max(0.0).sqrt());
	if !(end > EPS && m.is_finite()) {
		return None;
	}
	let n = HYPERBOLA_POINTS;
	let branch = |side: f64| {
		(0..n)
			.map(|k| {
				let s = end * (2.0 * k as f64 / (n - 1) as f64 - 1.0).powi(3);
				m + u * (side * (1.0 + s * s).sqrt()) + v * s
			})
			.collect()
	};
	Some(Shape::Curve(vec![branch(1.0), branch(-1.0)]))
}

/// Both branches of the hyperbola `centre ± u·cosh s + v·sinh s`, each as 512 corners evenly spread in `s`, out to
/// at least `reach` from the centre (a box of that half diagonal around the centre holds all of it that is
/// inside). Empty when `u` and `v` are parallel or a value is not finite.
pub fn hyperbola_pieces(centre: Pt, u: Pt, v: Pt, reach: f64) -> Vec<Vec<Pt>> {
	// The curve is at least `low`·cosh s from the centre: the smallest stretch of the map (cosh, sinh) → u, v.
	let low = u.cross(v).abs() / (u.dot(u) + v.dot(v)).sqrt();
	let end = (reach / low).max(1.0).acosh();
	if !(low > EPS && end.is_finite() && centre.is_finite()) {
		return Vec::new();
	}
	const N: i32 = 512;
	[1.0, -1.0]
		.map(|side| {
			(0..N)
				.map(|k| {
					let s = end * (2.0 * f64::from(k) / f64::from(N - 1) - 1.0);
					centre + u * (side * s.cosh()) + v * s.sinh()
				})
				.collect()
		})
		.into()
}

impl Figure {
	/// [`Figure::conic`] with the pair of `u` and `v` that [`Def::PointOn`] counts from.
	pub fn rail(&self, id: Id, shapes: &[Option<Shape>]) -> Option<Conic> {
		let c = self.conic(id, shapes)?;
		let first = match self.get(id) {
			Some(Def::Conic5(v)) => point(shapes, v[0]),
			_ => None,
		};
		Some(first.map_or(c, |p| c.from(p)))
	}

	/// The exact conic that object `id` is (an ellipse, a parabola or an image of one), from `shapes` as
	/// [`Figure::shapes`] made them; `None` for other objects and for a conic that is not drawn.
	pub fn conic(&self, id: Id, shapes: &[Option<Shape>]) -> Option<Conic> {
		shapes.get(id)?.as_ref()?;
		let p = |id| point(shapes, id);
		// Down the chain of images to the conic itself; a parent always has a smaller id.
		let mut maps = Vec::new();
		let mut at = id;
		let conic = loop {
			match self.get(at)? {
				Def::Image { of, by } if *of < at => {
					maps.push(Affine::of(by, shapes)?);
					at = *of;
				}
				Def::Ellipse(f, g, t) => {
					let (f, g, t) = (p(*f)?, p(*g)?, p(*t)?);
					let a = (t.dist(f) + t.dist(g)) / 2.0;
					let b = (a * a - f.dist(g).powi(2) / 4.0).sqrt();
					let u = (g - f).unit()?;
					break Conic::Ellipse {
						centre: (f + g) * 0.5,
						u: u * a,
						v: u.perp() * b,
					};
				}
				Def::Hyperbola(f, g, t) => {
					let (centre, u, v) = hyperbola_axes(p(*f)?, p(*g)?, p(*t)?)?;
					break Conic::Hyperbola { centre, u, v };
				}
				Def::Conic5(v) => {
					let q: Vec<Pt> = v.iter().map(|&i| p(i)).collect::<Option<_>>()?;
					break conic_through(q.try_into().ok()?)?;
				}
				Def::Parabola(f, v) => {
					break Conic::Parabola {
						focus: p(*f)?,
						vertex: p(*v)?,
					};
				}
				Def::ParabolaLine { focus, line } => {
					let f = p(*focus)?;
					let (a, b, ..) = shapes.get(*line)?.as_ref()?.linear()?;
					let d = (b - a).unit()?;
					break Conic::Parabola {
						focus: f,
						vertex: (f + a + d * (f - a).dot(d)) * 0.5,
					};
				}
				_ => return None,
			}
		};
		Some(maps.iter().rev().fold(conic, |c, m| match c {
			Conic::Ellipse { centre, u, v } => {
				let o = m.apply(centre);
				Conic::Ellipse {
					centre: o,
					u: m.apply(centre + u) - o,
					v: m.apply(centre + v) - o,
				}
			}
			Conic::Hyperbola { centre, u, v } => {
				let o = m.apply(centre);
				Conic::Hyperbola {
					centre: o,
					u: m.apply(centre + u) - o,
					v: m.apply(centre + v) - o,
				}
			}
			Conic::Parabola { focus, vertex } => Conic::Parabola {
				focus: m.apply(focus),
				vertex: m.apply(vertex),
			},
		}))
	}
}

/// Quadratic Bézier pieces `[start, control, end]` of the parabola with focus `f` and vertex `v` that hold all of it
/// inside the box from `lo` to `hi` (corners, either order): exact, and no larger than a few times the box, so a
/// drawing reaches the box's edges however far the vertex is. Empty when none of it is inside or a value is not
/// finite.
pub fn parabola_pieces(f: Pt, v: Pt, lo: Pt, hi: Pt) -> Vec<[Pt; 3]> {
	let p = f.dist(v);
	let Some(axis) = (f - v).unit() else {
		return Vec::new();
	};
	let side = axis.perp();
	// The curve is v + side·s + axis·s²/(4p). A point of the box has s and the height along the axis in these ranges.
	let corners = [lo, hi, Pt::new(lo.x, hi.y), Pt::new(hi.x, lo.y)];
	let range = |d: Pt| {
		corners
			.iter()
			.map(|c| (*c - v).dot(d))
			.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)))
	};
	let ((s_lo, s_hi), (h_lo, h_hi)) = (range(side), range(axis));
	if !(p.is_finite()
		&& p > EPS
		&& s_lo.is_finite()
		&& s_hi.is_finite()
		&& h_lo.is_finite()
		&& h_hi.is_finite()
		&& h_hi >= 0.0)
	{
		return Vec::new();
	}
	let (inner, outer) = ((4.0 * p * h_lo.max(0.0)).sqrt(), (4.0 * p * h_hi).sqrt());
	let at = |s: f64| v + side * s + axis * (s * s / (4.0 * p));
	let spans: &[(f64, f64)] = if inner > 0.0 {
		&[(-outer, -inner), (inner, outer)]
	} else {
		&[(-outer, outer)]
	};
	spans
		.iter()
		.map(|&(a, b)| (a.max(s_lo), b.min(s_hi)))
		.filter(|(a, b)| a < b)
		// The control point is where the tangents at both ends meet.
		.map(|(a, b)| [at(a), at(a) + (side + axis * (a / (2.0 * p))) * ((b - a) / 2.0), at(b)])
		.filter(|q| q.iter().all(|x| x.is_finite()))
		.collect()
}

/// The centre and half axes as vectors (as [`Conic::Ellipse`]) of an ellipse from the [`ELLIPSE_POINTS`] corners
/// [`Figure::shapes`] makes of it; `None` for another number of corners.
pub fn ellipse_axes(corners: &[Pt]) -> Option<(Pt, Pt, Pt)> {
	let n = ELLIPSE_POINTS;
	(corners.len() == n).then_some(())?;
	let centre = (corners[0] + corners[n / 2]) * 0.5;
	Some((centre, corners[0] - centre, corners[n / 4] - centre))
}

/// An ellipse from its centre and half axes as [`ELLIPSE_POINTS`] corners, from the end of `u` towards `v`.
fn ellipse_shape(m: Pt, u: Pt, v: Pt) -> Shape {
	Shape::Polygon(
		(0..ELLIPSE_POINTS)
			.map(|k| {
				let (s, c) = (TAU * k as f64 / ELLIPSE_POINTS as f64).sin_cos();
				m + u * c + v * s
			})
			.collect(),
	)
}

/// The determinant of a 5 × 5 matrix, by elimination with the largest pivot.
fn det5(mut m: [[f64; 5]; 5]) -> f64 {
	let mut det = 1.0;
	for col in 0..5 {
		let pivot = (col..5)
			.max_by(|&a, &b| m[a][col].abs().total_cmp(&m[b][col].abs()))
			.unwrap_or(col);
		if m[pivot][col] == 0.0 {
			return 0.0;
		}
		if pivot != col {
			m.swap(pivot, col);
			det = -det;
		}
		det *= m[col][col];
		for row in col + 1..5 {
			let k = m[row][col] / m[col][col];
			for j in col..5 {
				m[row][j] -= k * m[col][j];
			}
		}
	}
	det
}

/// The conic through five points (Conic by Five Points): an ellipse, a hyperbola or a parabola. `None` when the
/// points do not fix one conic (four on a line) or it is a pair of lines.
pub fn conic_through(p: [Pt; 5]) -> Option<Conic> {
	// About the points' middle, in units of their spread: the equation is then well scaled.
	let mid = p.iter().fold(Pt::new(0.0, 0.0), |s, q| s + *q) * 0.2;
	let spread = (p.iter().map(|q| q.dist(mid).powi(2)).sum::<f64>() / 5.0).sqrt();
	if !(spread > EPS && spread.is_finite() && mid.is_finite()) {
		return None;
	}
	let rows = p.map(|q| {
		let (x, y) = ((q.x - mid.x) / spread, (q.y - mid.y) / spread);
		[x * x, x * y, y * y, x, y, 1.0]
	});
	// a x² + b xy + c y² + d x + e y + f = 0: the coefficients are the signed minors without each column.
	let mut k = [0.0; 6];
	for (col, out) in k.iter_mut().enumerate() {
		let minor = rows.map(|r| {
			let mut m = [0.0; 5];
			for (j, v) in r.iter().enumerate().filter(|(j, _)| *j != col) {
				m[j - usize::from(j > col)] = *v;
			}
			m
		});
		*out = if col % 2 == 0 { 1.0 } else { -1.0 } * det5(minor);
	}
	let scale = k.iter().fold(0.0f64, |s, v| s.max(v.abs()));
	if !(scale > 1e-12 && scale.is_finite()) {
		return None;
	}
	let k @ [a, b, c, d, e, f] = k.map(|v| v / scale);
	// A pair of lines: the 3 × 3 form is singular.
	let full =
		a * (c * f - e * e / 4.0) - b / 2.0 * (b / 2.0 * f - e * d / 4.0) + d / 2.0 * (b * e / 4.0 - c * d / 2.0);
	if full.abs() < 1e-9 {
		return None;
	}
	let back = |q: Pt| mid + q * spread;
	Some(match conic_of(k)? {
		Conic::Ellipse { centre, u, v } => Conic::Ellipse {
			centre: back(centre),
			u: u * spread,
			v: v * spread,
		},
		Conic::Hyperbola { centre, u, v } => Conic::Hyperbola {
			centre: back(centre),
			u: u * spread,
			v: v * spread,
		},
		Conic::Parabola { focus, vertex } => Conic::Parabola {
			focus: back(focus),
			vertex: back(vertex),
		},
	})
}

/// The conic `a·x² + b·x·y + c·y² + d·x + e·y + f = 0`; `None` for a line, a pair of lines, a point or no curve.
pub fn conic_of(k: [f64; 6]) -> Option<Conic> {
	let scale = k[0].abs().max(k[1].abs()).max(k[2].abs());
	if !(scale > 0.0 && k.iter().all(|v| v.is_finite())) {
		return None;
	}
	let [a, b, c, d, e, f] = k.map(|v| v / scale);
	// The principal axes of the quadratic part.
	let turn = 0.5 * b.atan2(a - c);
	let (e1, e2) = (Pt::new(turn.cos(), turn.sin()), Pt::new(-turn.sin(), turn.cos()));
	let along = |w: Pt| a * w.x * w.x + b * w.x * w.y + c * w.y * w.y;
	let (l1, l2) = (along(e1), along(e2));
	if l1.abs().min(l2.abs()) < 1e-9 {
		// A parabola: across its axis `n`, l s² + d' s + e' h + f = 0 along it.
		let (l, n, w) = if l1.abs() > l2.abs() {
			(l1, e1, e2)
		} else {
			(l2, e2, e1)
		};
		let (dn, dw) = (d * n.x + e * n.y, d * w.x + e * w.y);
		if dw.abs() <= 1e-9 * dn.abs().max(1e-6) {
			return None;
		}
		let s0 = -dn / (2.0 * l);
		let h0 = -(l * s0 * s0 + dn * s0 + f) / dw;
		let vertex = n * s0 + w * h0;
		// h − h0 = −(l / e')(s − s0)²: it opens towards −l/e' along `w`, 1/(4|l/e'|) to the focus.
		let opens = w * (-(l / dw).signum());
		let focus = vertex + opens * ((dw / l).abs() / 4.0);
		return Some(Conic::Parabola { focus, vertex });
	}
	let det = 4.0 * a * c - b * b;
	let centre = Pt::new((b * e - 2.0 * c * d) / det, (b * d - 2.0 * a * e) / det);
	let (at_x, at_y) = (d * centre.x / 2.0, e * centre.y / 2.0);
	let f0 = f + at_x + at_y;
	// The lines cross at the centre, a point's equation holds there.
	if f0.abs() <= 1e-12 * f.abs().max(at_x.abs()).max(at_y.abs()) {
		return None;
	}
	let (s1, s2) = (-f0 / l1, -f0 / l2);
	let (u, v, hyperbola) = match (s1 > 0.0, s2 > 0.0) {
		(true, true) => (e1 * s1.sqrt(), e2 * s2.sqrt(), false),
		(true, false) => (e1 * s1.sqrt(), e2 * (-s2).sqrt(), true),
		(false, true) => (e2 * s2.sqrt(), e1 * (-s1).sqrt(), true),
		(false, false) => return None,
	};
	(centre.is_finite() && u.is_finite() && v.is_finite()).then_some(())?;
	Some(if hyperbola {
		Conic::Hyperbola { centre, u, v }
	} else {
		Conic::Ellipse { centre, u, v }
	})
}

/// The corners an ellipse is hit-tested with; [`Figure::conic`] gives the curve that is drawn and measured.
pub const ELLIPSE_POINTS: usize = 120;

/// How much work [`Figure::shapes`] does at most, in corners read and made.
const WORK: usize = 4_000_000;

/// The corners a shape holds: what reading or making it costs.
fn size(s: &Option<Shape>) -> usize {
	match s {
		Some(Shape::Polygon(v)) => v.len(),
		Some(Shape::Curve(v)) => v.iter().map(Vec::len).sum(),
		_ => 1,
	}
}

/// [`evaluate`], paid from `budget` by the corners it reads and makes; nothing once the budget is spent.
fn charged(def: &Def, s: &[Option<Shape>], budget: &mut usize) -> Option<Shape> {
	if *budget == 0 {
		return None;
	}
	let read: usize = def.parents().iter().map(|&p| s.get(p).map_or(1, size)).sum();
	// An image of a polygon makes as many corners as it reads: paid in `read`.
	let made = match def {
		Def::RegularPolygon { sides, .. } => *sides as usize,
		Def::Ellipse(..) => ELLIPSE_POINTS,
		Def::Hyperbola(..) | Def::Conic5(_) => 2 * HYPERBOLA_POINTS.max(PARABOLA_POINTS),
		Def::Parabola(..) | Def::ParabolaLine { .. } => 2 * PARABOLA_POINTS,
		Def::Graph(g) => g.corners(),
		_ => 1,
	};
	match budget.checked_sub(read.saturating_add(made)) {
		Some(left) => *budget = left,
		None => {
			*budget = 0;
			return None;
		}
	}
	evaluate(def, s)
}

fn evaluate(def: &Def, s: &[Option<Shape>]) -> Option<Shape> {
	let p = |id| point(s, id);
	let two = |a, b| -> Option<(Pt, Pt)> {
		let (a, b) = (p(a)?, p(b)?);
		(a.dist(b) > EPS).then_some((a, b))
	};
	Some(match def {
		// Worked out by Figure::locus, which knows the definitions between its points.
		Def::Locus { .. } => return None,
		Def::Point(q) => Shape::Point(*q),
		Def::Graph(g) => Shape::Curve(g.pieces.clone()),
		Def::PointOn { on, t } => Shape::Point(s.get(*on)?.as_ref()?.at(*t)?),
		Def::Intersection { a, b, index } => {
			Shape::Point(*intersect(s.get(*a)?.as_ref()?, s.get(*b)?.as_ref()?).get(*index)?)
		}
		Def::Line(a, b) => two(*a, *b).map(|(a, b)| Shape::Line(a, b))?,
		Def::Ray(a, b) => two(*a, *b).map(|(a, b)| Shape::Ray(a, b))?,
		Def::LineDir { point, dir } => Shape::Line(p(*point)?, p(*point)? + dir.unit()?),
		Def::RayDir { point, dir } => Shape::Ray(p(*point)?, p(*point)? + dir.unit()?),
		Def::Segment(a, b) => Shape::Segment(p(*a)?, p(*b)?),
		Def::Vector(a, b) => Shape::Vector(p(*a)?, p(*b)?),
		Def::Tangent { to, at } => {
			let (c, r) = s.get(*to)?.as_ref()?.round()?;
			let q = c + (p(*at)? - c).unit()? * r;
			Shape::Line(q, q + (q - c).unit()?.perp())
		}
		Def::Circle { centre, through } => {
			let (c, t) = two(*centre, *through)?;
			Shape::Circle {
				centre: c,
				radius: c.dist(t),
			}
		}
		Def::CircleRadius { centre, radius } => {
			(radius.is_finite() && *radius > EPS).then_some(())?;
			Shape::Circle {
				centre: p(*centre)?,
				radius: *radius,
			}
		}
		Def::Arc(a, m, b) => {
			let (a, m, b) = (p(*a)?, p(*m)?, p(*b)?);
			let (c, r) = circumcircle(a, m, b)?;
			let start = (a - c).angle();
			let ccw = ((b - c).angle() - start).rem_euclid(TAU);
			let to_mid = ((m - c).angle() - start).rem_euclid(TAU);
			let sweep = if to_mid < ccw { ccw } else { ccw - TAU };
			Shape::Arc {
				centre: c,
				radius: r,
				start,
				sweep,
			}
		}
		Def::Ellipse(f, g, t) => {
			let (f, g, t) = (p(*f)?, p(*g)?, p(*t)?);
			// Half the axes: a from the sum of the distances to the foci, b from a and the half focal distance.
			let a = (t.dist(f) + t.dist(g)) / 2.0;
			let b = (a * a - f.dist(g).powi(2) / 4.0).sqrt();
			let u = (g - f).unit()?;
			let m = (f + g) * 0.5;
			(b > EPS && a.is_finite()).then_some(())?;
			ellipse_shape(m, u * a, u.perp() * b)
		}
		Def::Hyperbola(f, g, t) => hyperbola(p(*f)?, p(*g)?, p(*t)?)?,
		Def::Conic5(v) => {
			let corners: Vec<Pt> = v.iter().map(|&i| p(i)).collect::<Option<_>>()?;
			match conic_through(corners.try_into().ok()?)? {
				Conic::Ellipse { centre, u, v } => ellipse_shape(centre, u, v),
				Conic::Hyperbola { centre, u, v } => hyperbola_shape(centre, u, v)?,
				Conic::Parabola { focus, vertex } => parabola(focus, vertex)?,
			}
		}
		Def::Parabola(f, v) => parabola(p(*f)?, p(*v)?)?,
		Def::ParabolaLine { focus, line } => {
			let f = p(*focus)?;
			let (a, b, ..) = s.get(*line)?.as_ref()?.linear()?;
			let d = (b - a).unit()?;
			// The vertex halves the way from the focus to its foot on the directrix.
			let foot = a + d * (f - a).dot(d);
			parabola(f, (f + foot) * 0.5)?
		}
		Def::Triangle(a, b, c) => Shape::Polygon(vec![p(*a)?, p(*b)?, p(*c)?]),
		Def::Rectangle(a, b, c) => {
			let (a, b) = two(*a, *b)?;
			let n = (b - a).unit()?.perp();
			let h = n * (p(*c)? - a).dot(n);
			Shape::Polygon(vec![a, b, b + h, a + h])
		}
		Def::RectSide { a, b, height } => {
			let (a, b) = two(*a, *b)?;
			let h = (b - a).unit()?.perp() * *height;
			Shape::Polygon(vec![a, b, b + h, a + h])
		}
		Def::CircleSeg { centre, segment } => match s.get(*segment)?.as_ref()? {
			Shape::Segment(a, b) if a.dist(*b) > EPS => Shape::Circle {
				centre: p(*centre)?,
				radius: a.dist(*b),
			},
			_ => return None,
		},
		Def::Vertex { of, index } => Shape::Point(match (s.get(*of)?.as_ref()?, index) {
			(Shape::Polygon(v), _) => *v.get(*index)?,
			(Shape::Segment(a, _) | Shape::Vector(a, _), 0) | (Shape::Circle { centre: a, .. }, 0) => *a,
			(Shape::Segment(_, b) | Shape::Vector(_, b), 1) => *b,
			_ => return None,
		}),
		Def::Image { of, by } => Affine::of(by, s)?.shape(s.get(*of)?.as_ref()?)?,
		Def::Transfer { on, from, by } => {
			let d = match by {
				Distance::Fixed(d) => *d,
				Distance::Length(ids, times) => {
					length(&ids.iter().map(|&i| s.get(i)?.as_ref()).collect::<Option<Vec<_>>>()?)? * times
				}
			};
			let on = s.get(*on)?.as_ref()?;
			Shape::Point(match (on, from) {
				(Shape::Circle { centre, radius }, Some(from)) => on.at((p(*from)? - *centre).angle() + d / radius)?,
				(Shape::Polygon(_), Some(from)) => {
					let path = Shape::Curve(on.outline());
					let round: f64 = path.edges().iter().map(|(a, b)| a.dist(*b)).sum();
					path.at((path.project(p(*from)?)?.0 + d / round).rem_euclid(1.0))?
				}
				_ => {
					let (a, b, ..) = on.linear()?;
					a + (b - a).unit()? * d
				}
			})
		}
		Def::Polygon(v) => Shape::Polygon(v.iter().map(|&i| p(i)).collect::<Option<_>>()?),
		Def::RegularPolygon {
			centre,
			vertex,
			sides,
			step,
		} => {
			let (c, v) = two(*centre, *vertex)?;
			let n = (*sides).max(3);
			// Clockwise from the given corner, as TI numbers a regular polygon's corners.
			Shape::Polygon(
				(0..n)
					.map(|k| v.rotate(c, -TAU * f64::from(k) * f64::from(*step) / f64::from(n)))
					.collect(),
			)
		}
		Def::Perpendicular { to, through } | Def::Parallel { to, through } => {
			let (a, b, ..) = s.get(*to)?.as_ref()?.linear()?;
			let d = (b - a).unit()?;
			let q = p(*through)?;
			Shape::Line(
				q,
				q + if matches!(def, Def::Perpendicular { .. }) {
					d.perp()
				} else {
					d
				},
			)
		}
		Def::PerpBisector(seg) => {
			let (a, b, ..) = s.get(*seg)?.as_ref()?.linear()?;
			let m = (a + b) * 0.5;
			Shape::Line(m, m + (b - a).unit()?.perp())
		}
		Def::PerpBisectorOf(a, b) => {
			let (a, b) = two(*a, *b)?;
			let m = (a + b) * 0.5;
			Shape::Line(m, m + (b - a).unit()?.perp())
		}
		Def::Side { of, index } => match s.get(*of)?.as_ref()? {
			Shape::Polygon(v) => Shape::Segment(*v.get(*index)?, v[(index + 1) % v.len()]),
			_ => return None,
		},
		Def::Midpoint(seg) => {
			let (a, b, ..) = s.get(*seg)?.as_ref()?.linear()?;
			Shape::Point((a + b) * 0.5)
		}
		Def::Middle(a, b) => Shape::Point((p(*a)? + p(*b)?) * 0.5),
		Def::AngleMark(a, v, c) => angle_mark(p(*a)?, p(*v)?, p(*c)?)?,
		Def::DirAngleMark(a, v, c) => dir_angle_mark(p(*a)?, p(*v)?, p(*c)?)?,
		Def::AngleBisector(a, v, c) => {
			let (a, v, c) = (p(*a)?, p(*v)?, p(*c)?);
			let (u, w) = ((a - v).unit()?, (c - v).unit()?);
			// A straight angle's two directions cancel: its bisector is the perpendicular at the vertex.
			Shape::Line(v, v + (u + w).unit().unwrap_or_else(|| u.perp()))
		}
	})
}

/// Regular Polygon's sides and step for the pointer `turn` degrees round the centre from the first corner,
/// clockwise positive, −180 to 180 (TI 6.3, runs 5 and 7). Clockwise: about 360° / turn sides, 3 to 16, step 1.
/// Counter-clockwise: a star `{n/k}` whose k/n is nearest turn / 360, n at most 16, k at least 2, n and k without a
/// common factor, the larger n on a tie. Nothing within 15° of the corner (TI showed nothing at 10°, a polygon at 20°).
pub fn regular_sides(turn: f64) -> Option<(u32, u32)> {
	const MOST: u32 = 16;
	if !turn.is_finite() || turn.abs() < 15.0 {
		return None;
	}
	if turn > 0.0 {
		return Some(((360.0 / turn).round().clamp(3.0, f64::from(MOST)) as u32, 1));
	}
	let r = -turn / 360.0;
	let gcd = |mut a: u32, mut b: u32| {
		while b != 0 {
			(a, b) = (b, a % b);
		}
		a
	};
	(5..=MOST)
		.flat_map(|n| (2..n.div_ceil(2)).map(move |k| (n, k)))
		.filter(|&(n, k)| gcd(n, k) == 1)
		.map(|(n, k)| ((r - f64::from(k) / f64::from(n)).abs(), n, k))
		.min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
		.map(|(_, n, k)| (n, k))
}

/// What Length measures, in page units: a segment's or vector's length, the distance between two points, a circle's
/// circumference, an arc's length, a polygon's perimeter.
pub fn length(of: &[&Shape]) -> Option<f64> {
	let l = match of {
		[Shape::Segment(a, b) | Shape::Vector(a, b)] | [Shape::Point(a), Shape::Point(b)] => a.dist(*b),
		[Shape::Circle { radius, .. }] => TAU * radius,
		[Shape::Arc { radius, sweep, .. }] => radius * sweep.abs(),
		[p @ Shape::Polygon(_)] => p.edges().iter().map(|(a, b)| a.dist(*b)).sum(),
		_ => return None,
	};
	l.is_finite().then_some(l)
}

/// The radius of an angle's mark, page units (TI 6.3 places the angle's text from it).
pub const ANGLE_MARK: f64 = 0.9;

/// The mark of the angle at `v` from `a` to `c`: the arc of radius [`ANGLE_MARK`] across the smaller angle,
/// starting on the side of `a`.
pub fn angle_mark(a: Pt, v: Pt, c: Pt) -> Option<Shape> {
	let (u, w) = ((a - v).unit()?, (c - v).unit()?);
	Some(Shape::Arc {
		centre: v,
		radius: ANGLE_MARK,
		start: u.angle(),
		sweep: u.cross(w).atan2(u.dot(w)),
	})
}

/// How many places a locus is worked out at (TI's `nmpt`).
pub const LOCUS_POINTS: usize = 40;

/// The radius a directed angle's mark is drawn with, page units; its text is placed from [`ANGLE_MARK`] (TI 6.3).
pub const DIR_ANGLE_MARK: f64 = 2.67;

/// The mark of the directed angle at `v` from `a` to `c`: the arc of radius [`DIR_ANGLE_MARK`] from the side of `a`
/// counter-clockwise (y up) to the side of `c`, 0 to 2π.
pub fn dir_angle_mark(a: Pt, v: Pt, c: Pt) -> Option<Shape> {
	let (u, w) = ((a - v).unit()?, (c - v).unit()?);
	Some(Shape::Arc {
		centre: v,
		radius: DIR_ANGLE_MARK,
		start: u.angle(),
		sweep: u.cross(w).atan2(u.dot(w)).rem_euclid(TAU),
	})
}

#[cfg(test)]
mod tests;
