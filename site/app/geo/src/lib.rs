//! A figure of the program's geometry for a web page: objects by name, their shapes as numbers.

use nspire_geo::{Conic, Def, Figure, Map, Pt, Shape, length, regular_sides};
use wasm_bindgen::prelude::*;

/// The objects of a page; each is known by its place in the order they were made.
#[wasm_bindgen]
#[derive(Default)]
pub struct Plane {
	figure: Figure,
}

/// The definition called `kind` on the objects `on` with the numbers `n`.
fn def(kind: &str, on: &[usize], n: &[f64]) -> Option<Def> {
	let whole = |i: usize| n.get(i).map(|&v| v as usize);
	Some(match (kind, on, n) {
		("point", [], &[x, y]) => Def::Point(Pt::new(x, y)),
		("point-on", &[on], &[t]) => Def::PointOn { on, t },
		("intersection", &[a, b], _) => Def::Intersection { a, b, index: whole(0)? },
		("line", &[a, b], []) => Def::Line(a, b),
		("segment", &[a, b], []) => Def::Segment(a, b),
		("ray", &[a, b], []) => Def::Ray(a, b),
		("vector", &[a, b], []) => Def::Vector(a, b),
		("tangent", &[to, at], []) => Def::Tangent { to, at },
		("circle", &[centre, through], []) => Def::Circle { centre, through },
		("circle-radius", &[centre], &[radius]) => Def::CircleRadius { centre, radius },
		("circle-segment", &[centre, segment], []) => Def::CircleSeg { centre, segment },
		("circle-arc", &[a, b, c], []) => Def::Arc(a, b, c),
		("ellipse", &[f, g, p], []) => Def::Ellipse(f, g, p),
		("hyperbola", &[f, g, p], []) => Def::Hyperbola(f, g, p),
		("parabola", &[focus, vertex], []) => Def::Parabola(focus, vertex),
		("parabola-line", &[focus, line], []) => Def::ParabolaLine { focus, line },
		("conic", &[a, b, c, d, e], []) => Def::Conic5([a, b, c, d, e]),
		("triangle", &[a, b, c], []) => Def::Triangle(a, b, c),
		("rectangle", &[a, b, c], []) => Def::Rectangle(a, b, c),
		("polygon", corners @ [_, _, _, ..], []) => Def::Polygon(corners.to_vec()),
		("regular", &[centre, vertex], &[_, _]) => Def::RegularPolygon {
			centre,
			vertex,
			sides: whole(0)? as u32,
			step: whole(1)? as u32,
		},
		("perpendicular", &[to, through], []) => Def::Perpendicular { to, through },
		("parallel", &[to, through], []) => Def::Parallel { to, through },
		("bisector", &[a, b], []) => Def::PerpBisectorOf(a, b),
		("angle-bisector", &[a, v, b], []) => Def::AngleBisector(a, v, b),
		("midpoint", &[a, b], []) => Def::Middle(a, b),
		("vertex", &[of], _) => Def::Vertex { of, index: whole(0)? },
		("angle", &[a, v, b], []) => Def::AngleMark(a, v, b),
		("locus", &[driver, traced], []) => Def::Locus { driver, traced },
		("symmetry", &[of, centre], []) => Def::Image {
			of,
			by: Map::HalfTurn(centre),
		},
		("reflection", &[of, line], []) => Def::Image {
			of,
			by: Map::Mirror(line),
		},
		("translation", &[of, vector], []) => Def::Image {
			of,
			by: Map::Shift(vector),
		},
		("rotation", &[of, centre], &[degrees]) => Def::Image {
			of,
			by: Map::Turn { centre, degrees },
		},
		("dilation", &[of, centre], &[factor]) => Def::Image {
			of,
			by: Map::Scale { centre, factor },
		},
		_ => return None,
	})
}

/// The kind of a shape and its numbers.
fn numbers(shape: &Shape, conic: Option<Conic>) -> (f64, Vec<f64>) {
	let flat = |points: &[Pt]| points.iter().flat_map(|p| [p.x, p.y]).collect::<Vec<_>>();
	if let Some(Conic::Ellipse { centre, u, v }) = conic {
		return (9.0, flat(&[centre, u, v]));
	}
	match shape {
		Shape::Point(p) => (1.0, flat(&[*p])),
		Shape::Line(a, b) => (2.0, flat(&[*a, *b])),
		Shape::Ray(a, b) => (3.0, flat(&[*a, *b])),
		Shape::Segment(a, b) => (4.0, flat(&[*a, *b])),
		Shape::Vector(a, b) => (5.0, flat(&[*a, *b])),
		Shape::Circle { centre, radius } => (6.0, vec![centre.x, centre.y, *radius]),
		Shape::Arc {
			centre,
			radius,
			start,
			sweep,
		} => (7.0, vec![centre.x, centre.y, *radius, *start, *sweep]),
		Shape::Polygon(p) => (8.0, flat(p)),
		// Open pieces, a gap after each
		Shape::Curve(pieces) => (
			10.0,
			pieces
				.iter()
				.flat_map(|p| flat(p).into_iter().chain([f64::NAN, f64::NAN]))
				.collect(),
		),
	}
}

#[wasm_bindgen]
impl Plane {
	#[wasm_bindgen(constructor)]
	pub fn new() -> Plane {
		Plane::default()
	}

	/// Adds an object and gives its number.
	pub fn add(&mut self, kind: &str, on: &[usize], n: &[f64]) -> Result<usize, String> {
		let def = def(kind, on, n).ok_or("Unknown object")?;
		self.figure.add(def).map_err(|e| e.to_string())
	}

	/// Every object: its number, its kind, how many numbers follow, and those.
	pub fn shapes(&self) -> Vec<f64> {
		let shapes = self.figure.shapes();
		let mut out = Vec::new();
		for (id, shape) in shapes.iter().enumerate() {
			if let Some(shape) = shape {
				let (kind, data) = numbers(shape, self.figure.conic(id, &shapes));
				out.extend([id as f64, kind, data.len() as f64]);
				out.extend(data);
			}
		}
		out
	}

	/// Moves a point that a drag can move.
	pub fn drag(&mut self, id: usize, x: f64, y: f64) -> bool {
		self.figure.move_point(id, Pt::new(x, y))
	}

	/// The free points that an object rests on.
	pub fn free(&self, id: usize) -> Vec<usize> {
		self.figure.free_points(id)
	}

	/// The objects built on `id`.
	pub fn children(&self, id: usize) -> Vec<usize> {
		self.figure.dependents(id)
	}

	/// The place on object `on` nearest to a point, for a `point-on`.
	pub fn place(&self, on: usize, x: f64, y: f64) -> Option<f64> {
		let shapes = self.figure.shapes();
		let p = Pt::new(x, y);
		match self.figure.rail(on, &shapes) {
			Some(conic) => conic.project(p),
			None => shapes.get(on)?.as_ref()?.project(p),
		}
		.map(|(t, _)| t)
	}

	/// How far an object is from a point.
	pub fn distance(&self, id: usize, x: f64, y: f64) -> f64 {
		let shapes = self.figure.shapes();
		let Some(Some(shape)) = shapes.get(id) else {
			return f64::INFINITY;
		};
		shape.distance(Pt::new(x, y))
	}

	/// The crossings of two objects.
	pub fn crossings(&self, a: usize, b: usize) -> Vec<f64> {
		self.figure.crossings(a, b).iter().flat_map(|p| [p.x, p.y]).collect()
	}

	/// What Length measures on one object or between two points.
	pub fn length(&self, of: &[usize]) -> Option<f64> {
		let shapes = self.figure.shapes();
		if let &[id] = of
			&& let Some(conic) = self.figure.conic(id, &shapes)
		{
			return conic.length();
		}
		let of: Option<Vec<&Shape>> = of.iter().map(|&id| shapes.get(id)?.as_ref()).collect();
		length(&of?)
	}

	/// The area inside a circle, an ellipse or a polygon.
	pub fn area(&self, id: usize) -> Option<f64> {
		let shapes = self.figure.shapes();
		if let Some(conic) = self.figure.conic(id, &shapes) {
			return conic.area();
		}
		match shapes.get(id)?.as_ref()? {
			Shape::Circle { radius, .. } => Some(std::f64::consts::PI * radius * radius),
			shape @ Shape::Polygon(_) => {
				let twice: f64 = shape.edges().iter().map(|(a, b)| a.cross(*b)).sum();
				Some(twice.abs() / 2.0)
			}
			_ => None,
		}
	}
}

/// The sides and the step of a regular polygon for a pointer `turn` degrees round its centre.
#[wasm_bindgen]
pub fn sides(turn: f64) -> Vec<u32> {
	regular_sides(turn).map_or(Vec::new(), |(n, k)| vec![n, k])
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_figure_follows_its_points() {
		let mut p = Plane::new();
		let a = p.add("point", &[], &[0.0, 0.0]).unwrap();
		let b = p.add("point", &[], &[4.0, 0.0]).unwrap();
		let m = p.add("midpoint", &[a, b], &[]).unwrap();
		let c = p.add("circle", &[a, b], &[]).unwrap();
		assert!(p.drag(b, 6.0, 0.0));
		assert_eq!(p.distance(m, 3.0, 0.0), 0.0);
		assert!((p.area(c).unwrap() - 36.0 * std::f64::consts::PI).abs() < 1e-9);
		assert_eq!(p.length(&[a, b]), Some(6.0));
		assert!(p.add("segment", &[a], &[]).is_err());
	}
}
