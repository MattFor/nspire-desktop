//! The mathematics behind the demos of the website, worked out by the crates of Nspire Desktop: typed entries,
//! relations, a system of differential equations, a surface and a construction. `../demo.js` draws the numbers.
//! Points come as `x, y, x, y, …` in graph units, with NaN between two curves.

mod calc;
#[cfg(not(test))]
mod menus;

/// The tables of the program that need no window toolkit, from its own files.
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "../../../crates/nspire-desktop/src/model"]
mod model {
	pub mod calcmenu;
	pub mod keypad;
	pub mod mathwiz;
	pub mod symbols;
	pub mod wizards;
}

// The few functions that these files ask of two crates which this one does without
#[cfg(not(test))]
extern crate self as nspire_cas;
#[cfg(not(test))]
extern crate self as nspire_doc;
#[cfg(not(test))]
pub mod compat {
	pub fn on() -> bool {
		false
	}
}
#[cfg(not(test))]
pub mod apps {
	pub fn parse_number(text: &str) -> Option<f64> {
		text.trim()
			.replace('\u{2212}', "-")
			.replace('\u{F000}', "e")
			.parse()
			.ok()
	}
}
#[cfg(not(test))]
pub mod sym {
	pub fn valid_name(name: &str) -> bool {
		matches!(nspire_math::parse(name), Ok(nspire_math::MathNode::Symbol(_)))
	}

	pub fn free_name(name: &str) -> bool {
		valid_name(name) && nspire_math::reserved(name).is_none()
	}
}

use std::cell::RefCell;
use std::f64::consts::TAU;

use nspire_geo::{Def, Figure, Pt, Shape};
use nspire_math::eval::{CompiledFunction, Environment, Slot, UserFunction, Value, compile_with};
use nspire_math::format::AngleMode;
use nspire_math::{BinaryOp, MathNode, parse, same_name};
use nspire_plot::ode::{Method, solve};
use nspire_plot::space::{Camera, Colouring, Item, Look, Mesh, Show, Space, picture};
use nspire_plot::{Grid, Window, chains, end_label, page_colour, sample, tick_step, ticks};
use nspire_plot::{Interest, locate};
use wasm_bindgen::prelude::wasm_bindgen;

/// Collects the names that an entry reads besides its variables.
#[derive(Default)]
struct Letters(RefCell<Vec<String>>);

impl Environment for Letters {
	fn variable(&self, name: &str) -> Option<Value> {
		let mut names = self.0.borrow_mut();
		if !names.iter().any(|n| same_name(n, name)) {
			names.push(name.to_owned());
		}
		Some(Value::int(1))
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		calc::function(name)
	}
}

const UNREADABLE: &str = "This entry cannot be read.";
const NO_GRAPH: &str = "This entry has no graph.";

/// Entries that share their letters: a function, a relation, the two sides of a system, the three of a surface.
#[wasm_bindgen]
pub struct Entries {
	compiled: Vec<CompiledFunction>,
	seconds: Vec<Slot>,
	letters: Vec<(String, Slot)>,
}

impl Entries {
	/// `bodies` as functions of `variable` and of `seconds`; any other name is a letter.
	fn compile(bodies: &[MathNode], variable: &str, seconds: &[&str]) -> Result<Entries, String> {
		let slots: Vec<(&str, Slot)> = seconds.iter().map(|s| (*s, Slot::default())).collect();
		let asked = Letters::default();
		for body in bodies {
			compile_with(body, variable, &slots, &asked, AngleMode::Radian).map_err(|_| NO_GRAPH)?;
		}
		let letters: Vec<(String, Slot)> = asked.0.into_inner().into_iter().map(|n| (n, Slot::default())).collect();
		let all: Vec<(&str, Slot)> = slots
			.iter()
			.cloned()
			.chain(letters.iter().map(|(n, s)| (n.as_str(), s.clone())))
			.collect();
		let compiled = bodies
			.iter()
			.map(|b| compile_with(b, variable, &all, &Letters::default(), AngleMode::Radian))
			.collect::<Result<_, _>>()
			.map_err(|_| NO_GRAPH)?;
		Ok(Entries {
			compiled,
			seconds: slots.into_iter().map(|(_, s)| s).collect(),
			letters,
		})
	}

	fn at(&self, entry: usize, first: f64, seconds: &[f64]) -> f64 {
		for (slot, v) in self.seconds.iter().zip(seconds) {
			slot.set(*v);
		}
		self.compiled[entry].eval(first)
	}

	fn slopes(&self, y: &[f64]) -> Vec<f64> {
		(0..self.compiled.len()).map(|i| self.at(i, 0.0, y)).collect()
	}
}

fn read(text: &str) -> Result<MathNode, String> {
	parse(text).map_err(|_| UNREADABLE.to_owned())
}

/// The two sides of an equation.
fn sides(node: MathNode) -> Result<(MathNode, MathNode), MathNode> {
	match node {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => Ok((*lhs, *rhs)),
		other => Err(other),
	}
}

fn joined(curves: impl IntoIterator<Item = Vec<(f64, f64)>>) -> Vec<f64> {
	let mut out = Vec::new();
	for curve in curves {
		out.extend(curve.into_iter().flat_map(|(x, y)| [x, y]));
		out.extend([f64::NAN; 2]);
	}
	out
}

#[wasm_bindgen]
impl Entries {
	/// `f(x)`, also typed as `y=f(x)`.
	pub fn function(text: &str) -> Result<Entries, String> {
		let body = match sides(read(text)?) {
			Ok((MathNode::Symbol(name), rhs)) if same_name(&name, "y") => rhs,
			Ok(_) => return Err(NO_GRAPH.to_owned()),
			Err(body) => body,
		};
		Entries::compile(&[body], "x", &[])
	}

	/// `r(θ)`.
	pub fn polar(text: &str) -> Result<Entries, String> {
		Entries::compile(&[read(text)?], "θ", &[])
	}

	/// `x(t)` and `y(t)`.
	pub fn parametric(x: &str, y: &str) -> Result<Entries, String> {
		Entries::compile(&[read(x)?, read(y)?], "t", &[])
	}

	/// An equation in x and y.
	pub fn relation(text: &str) -> Result<Entries, String> {
		let (lhs, rhs) = sides(read(text)?).map_err(|_| "A relation needs an equals sign.")?;
		Entries::compile(&[MathNode::binary(BinaryOp::Sub, lhs, rhs)], "x", &["y"])
	}

	/// The slopes of y1 and y2.
	pub fn system(first: &str, second: &str) -> Result<Entries, String> {
		Entries::compile(&[read(first)?, read(second)?], "x", &["y1", "y2"])
	}

	/// x, y and z of t and u.
	pub fn surface(x: &str, y: &str, z: &str) -> Result<Entries, String> {
		Entries::compile(&[read(x)?, read(y)?, read(z)?], "t", &["u"])
	}

	/// The value of the first entry.
	pub fn value(&self, x: f64) -> f64 {
		self.at(0, x, &[])
	}

	/// The x of a zero (0), a minimum, a maximum, a meeting with `other` or an inflection (4) between two bounds; NaN
	/// where there is none.
	pub fn locate(&self, kind: usize, other: &Entries, lower: f64, upper: f64) -> f64 {
		let kinds = [
			Interest::Zero,
			Interest::Minimum,
			Interest::Maximum,
			Interest::Intersection,
			Interest::Inflection,
		];
		let second = |x| other.value(x);
		locate(kinds[kind], &|x| self.value(x), Some(&second), lower, upper).unwrap_or(f64::NAN)
	}

	/// A parametric graph from 0 to `end` in `steps` steps.
	pub fn path(&self, end: f64, steps: usize) -> Vec<f64> {
		joined([(0..=steps)
			.map(|i| {
				let t = end * i as f64 / steps as f64;
				(self.at(0, t, &[]), self.at(1, t, &[]))
			})
			.collect()])
	}

	/// The names that want a value.
	pub fn letters(&self) -> Vec<String> {
		self.letters.iter().map(|(n, _)| n.clone()).collect()
	}

	/// Gives a letter its value.
	pub fn set(&self, letter: usize, value: f64) {
		if let Some((_, slot)) = self.letters.get(letter) {
			slot.set(value);
		}
	}

	/// The graph of a function in a window `columns` pixels wide.
	pub fn graph(&self, xmin: f64, xmax: f64, ymin: f64, ymax: f64, columns: usize) -> Vec<f64> {
		let window = Window { xmin, xmax, ymin, ymax };
		joined(sample(|x| self.at(0, x, &[]), &window, columns))
	}

	/// A polar graph from 0 to `end` in `steps` steps.
	pub fn turn(&self, end: f64, steps: usize) -> Vec<f64> {
		joined([(0..=steps)
			.map(|i| {
				let angle = end * i as f64 / steps as f64;
				let r = self.at(0, angle, &[]);
				(r * angle.cos(), r * angle.sin())
			})
			.collect()])
	}

	/// A relation's curves in a window `width` × `height` pixels, from a value every `cell` pixels.
	pub fn curves(&self, xmin: f64, xmax: f64, ymin: f64, ymax: f64, width: f64, height: f64, cell: f64) -> Vec<f64> {
		let (cols, rows) = ((width / cell).ceil() as usize + 1, (height / cell).ceil() as usize + 1);
		let (dx, dy) = ((xmax - xmin) / width, (ymax - ymin) / height);
		let mut values = Vec::with_capacity(cols * rows);
		for row in 0..rows {
			let y = ymax - row as f64 * cell * dy;
			values.extend((0..cols).map(|col| self.at(0, xmin + col as f64 * cell * dx, &[y])));
		}
		let grid = Grid {
			values: &values,
			cols,
			cell,
		};
		joined(
			chains(&grid.contour())
				.into_iter()
				.map(|c| c.into_iter().map(|(x, y)| (xmin + x * dx, ymax - y * dy)).collect()),
		)
	}

	/// The solution of a system from a start: y1 and y2 until the time `end`.
	pub fn solution(&self, y1: f64, y2: f64, end: f64) -> Vec<f64> {
		let path = solve(
			&|_, y| self.slopes(y),
			(0.0, &[y1, y2]),
			[0.0, end],
			0.02,
			Method::RungeKutta(1e-4),
		);
		joined([path.into_iter().map(|(_, y)| (y[0], y[1])).collect()])
	}

	/// The slopes of a system at each of `points`.
	pub fn field(&self, points: &[f64]) -> Vec<f64> {
		points.chunks_exact(2).flat_map(|p| self.slopes(p)).collect()
	}

	/// A surface over t from 0 to `t` and u from −`u` to `u`, seen from (`theta`, `phi`) on an area `size` pixels
	/// wide: for each thing to paint, in order, its corners' number, its colour and the corners. Two corners are a line.
	pub fn paint(&self, t: f64, u: f64, theta: f64, phi: f64, size: f64, dark: bool) -> Vec<f64> {
		let space = Space {
			min: [-3.4 - u; 3],
			max: [3.4 + u; 3],
			..Space::STANDARD
		};
		let columns = ((t / TAU * 72.0).ceil() as usize + 1).max(2);
		let mesh = Mesh::parametric(([0.0, t], columns), ([-u, u], 9), |u, ts| {
			ts.iter().map(|t| [0, 1, 2].map(|i| self.at(i, *t, &[u]))).collect()
		});
		let blue = page_colour(0x00_00FF, dark);
		let look = Look {
			fill: Some(Colouring::Sides {
				top: blue,
				bottom: blue,
			}),
			wire: Some(0x17_211F),
			opacity: 1.0,
			shading: 0.7,
		};
		let show = Show {
			frame: false,
			axes: false,
			legend: false,
			ends: false,
			mark: false,
			arrows: false,
		};
		let camera = Camera {
			theta,
			phi,
			distance: 1.1,
			perspective: false,
		};
		let page = picture(
			&camera.view(size, size),
			&space,
			show,
			&[(&mesh.solids(&space, None), look)],
			None,
			1.0,
		);
		let mut out = Vec::new();
		for item in &page.items {
			let (corners, colour) = match item {
				Item::Face { corners, colour, .. } => (&page.corners[corners.clone()], *colour),
				Item::Wire { ends, colour, .. } => (&ends[..], *colour),
				_ => continue,
			};
			out.extend([corners.len() as f64, f64::from(colour)]);
			out.extend(corners.iter().flatten());
		}
		out
	}
}

/// The folds of a paper circle around the origin that bring its edge to a point: the locus of the perpendicular
/// bisector of that point and a point on the circle.
#[wasm_bindgen]
pub fn folds(radius: f64, x: f64, y: f64) -> Vec<f64> {
	let mut figure = Figure::new();
	let mut add = |def| figure.add(def).ok();
	let lines = (|| {
		let centre = add(Def::Point(Pt::new(0.0, 0.0)))?;
		let circle = add(Def::CircleRadius { centre, radius })?;
		let point = add(Def::Point(Pt::new(x, y)))?;
		let driver = add(Def::PointOn { on: circle, t: 0.0 })?;
		let fold = add(Def::PerpBisectorOf(point, driver))?;
		add(Def::Locus { driver, traced: fold })
	})();
	match lines.and_then(|id| figure.shapes().get(id).cloned().flatten()) {
		Some(Shape::Curve(lines)) => joined(lines.into_iter().map(|l| l.into_iter().map(|p| (p.x, p.y)).collect())),
		_ => Vec::new(),
	}
}

/// The marks on an axis `pixels` long.
#[wasm_bindgen]
pub fn marks(min: f64, max: f64, pixels: f64) -> Vec<f64> {
	ticks(min, max, tick_step(max - min, pixels))
}

/// A number as the program writes it at the end of an axis.
#[wasm_bindgen]
pub fn label(value: f64) -> String {
	end_label(value)
}

/// A colour of the program on a light or a dark page.
#[wasm_bindgen]
pub fn colour(rgb: u32, dark: bool) -> u32 {
	page_colour(rgb, dark)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn letters_become_sliders() {
		let f = Entries::function("y=a*sin(x)+sin(a*x)+π").unwrap();
		assert_eq!(f.letters(), ["a"]);
		f.set(0, 2.0);
		assert!((f.at(0, 1.0, &[]) - (2.0 * 1f64.sin() + 2f64.sin() + TAU / 2.0)).abs() < 1e-12);
		for bad in ["", "2+", "x=2", "\"a\""] {
			assert!(Entries::function(bad).is_err(), "{bad}");
		}
		assert!(Entries::relation("x+y").is_err());
	}

	#[test]
	fn curves_lie_on_their_equation() {
		let circle = Entries::relation("x^2+y^2=r^2").unwrap();
		circle.set(0, 3.0);
		let points = circle.curves(-6.0, 6.0, -4.0, 4.0, 600.0, 400.0, 4.0);
		let radii = points.chunks(2).filter(|p| p[0].is_finite()).map(|p| p[0].hypot(p[1]));
		assert!(points.len() > 200 && radii.clone().all(|r| (r - 3.0).abs() < 0.01));
	}

	#[test]
	fn van_der_pol_ends_on_its_cycle() {
		let s = Entries::system("y2", "a*(1-y1^2)*y2-y1").unwrap();
		s.set(0, 1.0);
		let path = s.solution(0.1, 0.0, 40.0);
		let widest = path[path.len() / 2..].iter().step_by(2).copied().fold(0.0, f64::max);
		assert!((widest - 2.0086).abs() < 0.01, "{widest}");
	}

	#[test]
	fn folds_touch_the_ellipse() {
		let lines = folds(3.0, 1.0, 0.0);
		// Each tangent of the ellipse with the foci (0, 0) and (1, 0) keeps the product of their distances: b² = 2
		for l in lines.chunks(6) {
			let (dx, dy) = (l[2] - l[0], l[3] - l[1]);
			let from = |x: f64| (dx * -l[1] - dy * (x - l[0])) / dx.hypot(dy);
			assert!((from(0.0) * from(1.0) - 2.0).abs() < 1e-6);
		}
		assert!(lines.len() > 200);
	}
}
