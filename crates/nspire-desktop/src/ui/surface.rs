//! The points of the 3D view's graphs, computed with the problem's definitions on the CAS thread.

use nspire_cas::Cas;
use nspire_doc::apps::Space;
use nspire_math::MathNode;
use nspire_math::eval::{CompiledFunction, Environment, EvalError, Num, UserFunction, Value, compile};
use nspire_math::format::{AngleMode, DisplaySettings};
use nspire_plot::space::Mesh;

use super::graphs::Definitions;

/// What a 3D graph is the graph of.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Formula {
	/// z(x, y).
	Function(MathNode),
	/// x(t, u), y(t, u) and z(t, u), with the ranges of t and u.
	Parametric(Box<[MathNode; 3]>, [[f64; 2]; 2]),
}

/// The problem's definitions with one more variable, the one that stays the same along a row of points.
struct Row<'a> {
	env: &'a dyn Environment,
	name: &'static str,
	value: f64,
}

impl Environment for Row<'_> {
	fn variable(&self, name: &str) -> Option<Value> {
		if name.eq_ignore_ascii_case(self.name) {
			Some(Value::Number(Num::Approx(self.value)))
		} else {
			self.env.variable(name)
		}
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		self.env.function(name)
	}
}

fn mesh(
	env: &dyn Environment,
	formula: &Formula,
	space: &Space,
	resolution: [u32; 2],
	angle: AngleMode,
) -> Result<Mesh, EvalError> {
	let (names, ranges) = match formula {
		Formula::Function(_) => (["x", "y"], [0, 1].map(|k| [space.min[k], space.max[k]])),
		Formula::Parametric(_, ranges) => (["t", "u"], *ranges),
	};
	let row = |body: &MathNode, value: f64| -> Result<CompiledFunction, EvalError> {
		let name = names[1];
		compile(body, names[0], &Row { env, name, value }, angle)
	};
	// An expression that cannot be drawn at all, not one with a hole at this value.
	let probe = ranges[1][0] + (ranges[1][1] - ranges[1][0]) * 0.489;
	let along = |body: &MathNode, value: f64, at: &[f64]| match row(body, value) {
		Ok(f) => at.iter().map(|v| f.eval(*v)).collect(),
		Err(_) => vec![f64::NAN; at.len()],
	};
	let resolution = resolution.map(|n| n as usize);
	Ok(match formula {
		Formula::Function(body) => {
			row(body, probe)?;
			Mesh::function(space, resolution, |y, xs| along(body, y, xs))
		}
		Formula::Parametric(bodies, _) => {
			for body in bodies.iter() {
				row(body, probe)?;
			}
			let [t, u] = [0, 1].map(|k| (ranges[k], resolution[k]));
			Mesh::parametric(t, u, |u, ts| {
				let [x, y, z] = bodies.each_ref().map(|body| along(body, u, ts));
				(0..ts.len()).map(|i| [x[i], y[i], z[i]]).collect()
			})
		}
	})
}

/// The points of a graph; none for an expression without a number anywhere. What the numeric engine cannot do the
/// CAS simplifies first.
pub(super) fn points(
	cas: &mut impl Cas,
	formula: &Formula,
	space: &Space,
	resolution: [u32; 2],
	settings: &DisplaySettings,
) -> Option<Mesh> {
	let env = Definitions(cas.definitions());
	match mesh(&env, formula, space, resolution, settings.angle) {
		Err(EvalError::NeedsCas) => {
			let mut simplified = formula.clone();
			let bodies = match &mut simplified {
				Formula::Function(body) => std::slice::from_mut(body),
				Formula::Parametric(bodies, _) => bodies.as_mut_slice(),
			};
			for body in bodies {
				*body = cas.evaluate(body, settings).ok()?.value;
			}
			let env = Definitions(cas.definitions());
			mesh(&env, &simplified, space, resolution, settings.angle).ok()
		}
		other => other.ok(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_cas::Definition;

	fn math(text: &str) -> MathNode {
		nspire_math::parse(text).expect("parses")
	}

	fn drawn(formula: &Formula) -> Option<Vec<[f64; 3]>> {
		let env = Definitions(vec![
			("a".into(), Definition::Value(math("2"))),
			// Its parameter has the name of the row's variable.
			(
				"g".into(),
				Definition::Function {
					params: vec!["y".into()],
					body: math("y^2"),
				},
			),
		]);
		let mesh = mesh(&env, formula, &Space::STANDARD, [11, 11], AngleMode::Radian).ok()?;
		Some(mesh.points().to_vec())
	}

	#[test]
	fn points_use_x_y_and_the_problems_definitions() {
		let at = |expr: &str, x: f64, y: f64| {
			let points = drawn(&Formula::Function(math(expr))).expect("drawn");
			let near = |p: &&[f64; 3]| (p[0] - x).abs() < 1e-9 && (p[1] - y).abs() < 1e-9;
			points.iter().find(near).expect("a point there")[2]
		};
		assert_eq!(at("x^2-y^2", 3.0, 2.0), 5.0);
		assert_eq!(at("a*x+y", 3.0, -2.0), 4.0);
		assert_eq!(at("g(x)+y", 3.0, 2.0), 11.0);
		assert_eq!(at("7", 0.0, 0.0), 7.0);
		assert!(at("sqrt(9-x^2-y^2)", 5.0, 5.0).is_nan());
		assert!(!at("1/x", 0.0, 1.0).is_finite());
		assert!(drawn(&Formula::Function(math("x+qq"))).is_none(), "an unknown variable");
	}

	#[test]
	fn a_parametric_surface_uses_t_and_u() {
		let bodies = Box::new(["a*cos(t)", "a*sin(t)", "u"].map(math));
		let points = drawn(&Formula::Parametric(bodies, [[0.0, 6.0], [-1.0, 1.0]])).expect("drawn");
		assert_eq!(points.len(), 121);
		assert!(points.iter().all(|p| (p[0].hypot(p[1]) - 2.0).abs() < 1e-9));
		assert_eq!((points[0], points[120][2]), ([2.0, 0.0, -1.0], 1.0));
	}
}
