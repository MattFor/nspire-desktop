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

/// The problem's variables that are numbers, and the work left for expressions that read them.
struct Known {
	values: HashMap<String, f64>,
	work: usize,
}

impl Environment for Known {
	fn variable(&self, name: &str) -> Option<Value> {
		let value = self.values.get(&name_key(name));
		value.map(|v| Value::Number(Num::Approx(*v)))
	}
}

impl Known {
	fn new(vars: &[Variable]) -> Known {
		let mut known = Known {
			values: HashMap::new(),
			work: WORK,
		};
		for v in vars {
			// Only a number: the value of a function would hold for one argument.
			if v.params.is_none()
				&& known.may(&v.value)
				&& let Some((names, Some(value))) = calculate(&v.value, &[])
				&& names.is_empty()
			{
				known.values.insert(name_key(&v.name), value);
			}
		}
		known
	}

	fn may(&mut self, expr: &str) -> bool {
		let left = self.work.checked_sub(1000 + expr.len());
		self.work = left.unwrap_or(self.work);
		left.is_some()
	}

	/// What `expr` stands for.
	fn value(&mut self, expr: &str) -> Option<Value> {
		let node = formula(expr, true).filter(|_| self.may(expr))?;
		approximate(&node, self)
	}

	fn finite(&mut self, expr: &str) -> Option<f64> {
		match self.value(expr)? {
			Value::Number(n) => Some(n.to_f64()).filter(|v| v.is_finite()),
			_ => None,
		}
	}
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
		let mut known = Known::new(if set { vars } else { &[] });
		all.iter().map(|c| c.say(&mut known)).collect()
	}

	fn say(&self, known: &mut Known) -> Met {
		let shown = self.show_when.is_empty() || matches!(known.value(&self.show_when), Some(Value::Bool(true)));
		let mut colour = |expr: &str| match Some(expr).filter(|e| !e.is_empty()).and_then(|e| known.value(e))? {
			// Below 1 and no number both become 0.
			Value::Number(n) => CONDITION_COLOURS
				.get((n.to_f64().round() as usize).checked_sub(1)?)
				.copied(),
			_ => None,
		};
		Met {
			shown,
			line: colour(&self.line),
			fill: colour(&self.fill),
		}
	}

	/// The conditions an object has.
	pub(in crate::apps) fn read(e: &Element, ns: &Ns) -> Conditions {
		let text = |key| ns.text(e, key).unwrap_or_default();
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

impl Geometry {
	/// Hides and colours the objects as their conditions say with the variables `vars`, and puts the points with
	/// typed coordinates where these say; one without a value has no place.
	pub(super) fn follow_variables(&mut self, vars: &[Variable]) {
		let plain = |o: &super::FigObject| o.conditions == Conditions::default() && o.typed.is_none();
		if self.objects.iter().all(plain) {
			return;
		}
		let mut known = Known::new(vars);
		for o in &mut self.objects {
			for (k, expr) in ["x", "y"].into_iter().zip(o.typed.iter().flatten()) {
				if expr.is_empty() {
					continue;
				}
				o.params.retain(|(p, _)| p != k);
				if let Some(v) = known.finite(expr) {
					o.params.push((k.to_owned(), super::n(v)));
				} else {
					// Its stored place is that of an older value.
					o.at = None;
				}
			}
			let met = o.conditions.say(&mut known);
			o.shown &= met.shown;
			if let Some(rgb) = met.line {
				o.colour = Some(rgb ^ 0x01_0000);
			}
			if let Some(rgb) = met.fill {
				o.fill = Some(rgb ^ 0x100);
			}
		}
	}
}
