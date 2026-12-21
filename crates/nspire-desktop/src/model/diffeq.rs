//! A system of first-order differential equations `y1'=…` on a Graphs page: its slopes, the field drawn from them
//! and its solution curves.

use nspire_math::MathNode;
use nspire_math::eval::{CompiledFunction, Environment, EvalError, Slot, compile_with};
use nspire_math::format::AngleMode;
use nspire_plot::Viewport;

/// The equations ready to evaluate, in the order of the unknowns.
pub struct System {
	names: Vec<String>,
	unknowns: Vec<Slot>,
	slopes: Vec<Option<CompiledFunction>>,
}

impl System {
	/// The equations `(y1, body)`; an empty one has no body and its slope is no number.
	pub fn new(
		equations: &[(String, Option<MathNode>)],
		env: &dyn Environment,
		angle: AngleMode,
	) -> Result<System, EvalError> {
		let names: Vec<String> = equations.iter().map(|e| e.0.clone()).collect();
		let unknowns: Vec<Slot> = equations.iter().map(|_| Slot::default()).collect();
		let slots: Vec<(&str, Slot)> = names.iter().map(String::as_str).zip(unknowns.iter().cloned()).collect();
		let slopes = equations
			.iter()
			.map(|(_, body)| {
				body.as_ref()
					.map(|b| compile_with(b, "x", &slots, env, angle))
					.transpose()
			})
			.collect::<Result<_, _>>()?;
		Ok(System {
			names,
			unknowns,
			slopes,
		})
	}

	/// The place of unknown `name`.
	pub fn index(&self, name: &str) -> Option<usize> {
		self.names.iter().position(|n| n.eq_ignore_ascii_case(name))
	}

	/// The slopes of all unknowns at `x` and `y`.
	pub fn slopes(&self, x: f64, y: &[f64]) -> Vec<f64> {
		for (slot, v) in self.unknowns.iter().zip(y) {
			slot.set(*v);
		}
		self.slopes
			.iter()
			.map(|f| f.as_ref().map_or(f64::NAN, |f| f.eval(x)))
			.collect()
	}
}

/// A length of the field's lines against the space between them, as TI draws them.
const LENGTH: f64 = 0.62;

/// The lines of a field on `vp`, `resolution` of them across: each through the middle of its square, along
/// `(dx, dy)` of `along` there, in pixels from the tail to the head.
pub fn field(vp: &Viewport, resolution: u32, along: impl Fn(f64, f64) -> (f64, f64)) -> Vec<[(f64, f64); 2]> {
	let cell = vp.width / f64::from(resolution.max(1));
	if cell.is_nan() || cell <= 1.0 {
		return Vec::new();
	}
	let rows = (vp.height / cell).ceil();
	let top = (vp.height - rows * cell) / 2.0;
	let mut out = Vec::new();
	for row in 0..rows as u32 {
		for col in 0..resolution {
			let (px, py) = ((f64::from(col) + 0.5) * cell, top + (f64::from(row) + 0.5) * cell);
			let (x, y) = vp.from_px(px, py);
			let (dx, dy) = along(x, y);
			// The direction as it looks on the page, whose axes may differ in scale.
			let (dx, dy) = (
				dx * vp.width / (vp.window.xmax - vp.window.xmin),
				-dy * vp.height / (vp.window.ymax - vp.window.ymin),
			);
			let len = dx.hypot(dy);
			if len.is_finite() && len > 0.0 {
				let half = cell * LENGTH / 2.0 / len;
				out.push([(px - dx * half, py - dy * half), (px + dx * half, py + dy * half)]);
			}
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_math::eval::NoEnvironment;
	use nspire_plot::Window;

	#[test]
	fn slopes_of_a_system_and_its_field() {
		let parse = |t: &str| nspire_math::parse(t).ok();
		let equations = [("y1".to_owned(), parse("y2")), ("y2".to_owned(), parse("-y1+x"))];
		let s = System::new(&equations, &NoEnvironment, AngleMode::Radian).expect("compiles");
		assert_eq!(s.slopes(3.0, &[1.0, 5.0]), [5.0, 2.0]);
		assert_eq!(s.index("Y2"), Some(1));
		let vp = Viewport {
			window: Window::STANDARD,
			width: 318.0,
			height: 212.0,
		};
		let lines = field(&vp, 14, |_, _| (1.0, 1.0));
		assert_eq!(lines.len(), 14 * 10);
		let [(x0, y0), (x1, y1)] = lines[0];
		assert!(
			(x1 - x0 - (y0 - y1)).abs() < 1e-9 && x1 > x0,
			"up to the right: {:?}",
			lines[0]
		);
		assert!(field(&vp, 14, |_, _| (1.0, f64::NAN)).is_empty());
	}
}
