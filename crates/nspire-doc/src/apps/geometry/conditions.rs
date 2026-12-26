//! What expressions of the problem's variables decide: Actions ▸ Set Conditions, where an object shows only while its
//! condition holds and takes its colours from expressions, and a point's typed coordinates.

use std::collections::HashMap;

use nspire_math::eval::{Environment, Num, Value};
use nspire_math::name_key;

use super::{Geometry, WORK, approximate, calculate, formula, set_text};
use crate::sym::Variable;
use crate::xml::{Element, Ns};
use crate::{Error, invalid, structure};

/// The conditions of an object in TI's linear form; an empty one is not set.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Conditions {
	/// Show When (`lhf`): the object shows only while this is true.
	pub show_when: String,
	/// Line Color (`dlc`): a number from 1 to 15, an index of [`CONDITION_COLOURS`] plus one.
	pub line: String,
	/// Fill Color (`dfc`), as Line Color.
	pub fill: String,
}

/// What the numbers 1 to 15 mean in Line Color and Fill Color.
pub const CONDITION_COLOURS: [u32; 15] = [
	0x00_0080, 0x00_00FF, 0x1E_90FF, 0x00_8000, 0x99_3300, 0xFF_00FF, 0xFF_0000, 0xFF_9933, 0xFF_FF00, 0xFF_FFFF,
	0xDF_DFDF, 0xC0_C0C0, 0x87_8787, 0x54_5454, 0x00_0000,
];

struct Known(HashMap<String, f64>);

impl Environment for Known {
	fn variable(&self, name: &str) -> Option<Value> {
		self.0.get(&name_key(name)).map(|v| Value::Number(Num::Approx(*v)))
	}
}

/// The number `expr` stands for.
fn finite(v: Option<Value>) -> Option<f64> {
	match v? {
		Value::Number(n) => Some(n.to_f64()).filter(|v| v.is_finite()),
		_ => None,
	}
}

/// Values of expressions, up to [`WORK`] in all.
struct Values {
	known: Known,
	budget: usize,
}

impl Values {
	fn new(vars: &[Variable]) -> Values {
		let mut values = Values {
			known: Known(HashMap::new()),
			budget: WORK,
		};
		for v in vars {
			// Only a number: the value of a function would hold for one argument.
			if v.params.is_none()
				&& values.may(&v.value)
				&& let Some((names, Some(value))) = calculate(&v.value, &[])
				&& names.is_empty()
			{
				values.known.0.insert(name_key(&v.name), value);
			}
		}
		values
	}

	fn may(&mut self, expr: &str) -> bool {
		let left = self.budget.checked_sub(1000 + expr.len());
		self.budget = left.unwrap_or(self.budget);
		left.is_some()
	}

	fn of(&mut self, expr: &str) -> Option<Value> {
		let node = formula(expr, true).filter(|_| self.may(expr))?;
		approximate(&node, &self.known)
	}

	/// Whether an object with the Show When condition `expr` shows; `None` without one. TI also stores the answer in
	/// the object's own tick (`asho`), so that says nothing where a condition is set.
	fn holds(&mut self, expr: &str) -> Option<bool> {
		(!expr.is_empty()).then(|| matches!(self.of(expr), Some(Value::Bool(true))))
	}

	/// The colour that `expr` numbers; `None` leaves the object's own.
	fn colour(&mut self, expr: &str) -> Option<u32> {
		if expr.is_empty() {
			return None;
		}
		match self.of(expr)? {
			// Below 1 and no number both become 0.
			Value::Number(n) => CONDITION_COLOURS
				.get((n.to_f64().round() as usize).checked_sub(1)?)
				.copied(),
			_ => None,
		}
	}
}

/// The value of each variable that is one number, by its [`name_key`].
pub(super) fn numbers(vars: &[Variable]) -> HashMap<String, f64> {
	Values::new(vars).known.0
}

/// The form in which TI stores the line colour `rgb`.
fn line_colour(rgb: u32) -> u32 {
	rgb ^ 0x01_0000
}

/// What an object's conditions say: whether it shows, and the colours that replace its own (`0xRRGGBB`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Met {
	/// Show When holds, or is not set.
	pub shown: bool,
	/// Line Color.
	pub line: Option<u32>,
	/// Fill Color.
	pub fill: Option<u32>,
}

impl Conditions {
	/// What each of `all` says with the variables `vars`.
	pub fn met(all: &[&Conditions], vars: &[Variable]) -> Vec<Met> {
		// Without conditions no variable has to be worked out.
		let set = all.iter().any(|c| **c != Conditions::default());
		let mut values = Values::new(if set { vars } else { &[] });
		all.iter()
			.map(|c| Met {
				shown: values.holds(&c.show_when).unwrap_or(true),
				line: values.colour(&c.line),
				fill: values.colour(&c.fill),
			})
			.collect()
	}

	/// The conditions an object has.
	pub(in crate::apps) fn read(e: &Element, ns: &Ns) -> Conditions {
		Self::of(|key| ns.text(e, key))
	}

	/// The conditions among an object's fields.
	pub(super) fn of(field: impl Fn(&str) -> Option<String>) -> Conditions {
		let text = |key| field(key).unwrap_or_default();
		Conditions {
			show_when: text("lhf"),
			line: text("dlc"),
			fill: text("dfc"),
		}
	}

	/// Stores them in an object, in TI's linear form.
	pub(in crate::apps) fn write(&self, e: &mut Element, ns: &Ns) -> Result<(), Error> {
		for (field, text, logic) in [
			("lhf", &self.show_when, true),
			("dlc", &self.line, false),
			("dfc", &self.fill, false),
		] {
			let stored = if text.trim().is_empty() {
				String::new()
			} else {
				let node = formula(text, logic).ok_or_else(|| invalid(format!("{text}: not a condition")))?;
				nspire_math::to_linear(&node)
			};
			if ns.find(e, field).is_none() {
				return Err(structure("an object without its condition fields"));
			}
			set_text(e, ns, field, &stored);
		}
		Ok(())
	}
}

/// For each object of `objs` with conditions its id, whether it shows with the variables `vars`, and its line colour;
/// `None` is what the object says itself.
pub(crate) fn follow_conditions(
	objs: &Element,
	ns: &Ns,
	vars: impl FnOnce() -> Vec<Variable>,
) -> HashMap<u32, (Option<bool>, Option<u32>)> {
	let set: Vec<(u32, Conditions)> = objs
		.elements()
		.map(|e| (e, Conditions::read(e, ns)))
		.filter(|(_, c)| *c != Conditions::default())
		.filter_map(|(e, c)| Some((ns.text(e, "id")?.trim().parse().ok()?, c)))
		.collect();
	if set.is_empty() {
		return HashMap::new();
	}
	let mut values = Values::new(&vars());
	set.into_iter()
		.map(|(id, c)| {
			let line = values.colour(&c.line).map(line_colour);
			(id, (values.holds(&c.show_when), line))
		})
		.collect()
}

impl Geometry {
	/// Hides and colours the objects as their conditions say with the variables `vars`, and puts the points with
	/// typed coordinates where these say; one without a value has no place.
	pub(super) fn follow_variables(&mut self, vars: &[Variable]) {
		let plain = |o: &super::FigObject| o.conditions == Conditions::default() && o.typed.is_none();
		if self.objects.iter().all(plain) {
			return;
		}
		let mut values = Values::new(vars);
		for o in &mut self.objects {
			for (k, expr) in ["x", "y"].into_iter().zip(o.typed.iter().flatten()) {
				if expr.is_empty() {
					continue;
				}
				o.params.retain(|(p, _)| p != k);
				if let Some(v) = finite(values.of(expr)) {
					o.params.push((k.to_owned(), super::n(v)));
				} else {
					// Its stored place is that of an older value.
					o.at = None;
				}
			}
			let c = &o.conditions;
			o.shown = values.holds(&c.show_when).unwrap_or(o.shown);
			o.colour = values.colour(&c.line).map(line_colour).or(o.colour);
			o.fill = values.colour(&c.fill).map(|rgb| rgb ^ 0x100).or(o.fill);
		}
	}
}
