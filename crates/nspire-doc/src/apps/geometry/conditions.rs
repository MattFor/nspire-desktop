//! Actions ▸ Set Conditions: an object shows only while its condition holds, and takes its colours from expressions
//! of the problem's variables.

use std::collections::HashMap;

use nspire_math::eval::{Environment, Num, Value};

use super::{Geometry, WORK, approximate, calculate, formula};
use crate::sym::Variable;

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
		self.0.get(&name.to_lowercase()).map(|v| Value::Number(Num::Approx(*v)))
	}
}

impl Geometry {
	/// Hides and colours the objects as their conditions say with the variables `vars`.
	pub(super) fn meet_conditions(&mut self, vars: &[Variable]) {
		if self.objects.iter().all(|o| o.conditions == Conditions::default()) {
			return;
		}
		let mut budget = WORK;
		let mut may = |expr: &str| match budget.checked_sub(1000 + expr.len()) {
			Some(left) => {
				budget = left;
				true
			}
			None => false,
		};
		let mut known = HashMap::new();
		for v in vars {
			// Only a number: the value of a function would hold for one argument.
			if v.params.is_none()
				&& may(&v.value)
				&& let Some((names, Some(value))) = calculate(&v.value, &[])
				&& names.is_empty()
			{
				known.insert(v.name.to_lowercase(), value);
			}
		}
		let known = Known(known);
		let mut value = |expr: &str| {
			let node = formula(expr, true).filter(|_| may(expr))?;
			approximate(&node, &known)
		};
		for o in &mut self.objects {
			let c = &o.conditions;
			if !c.show_when.is_empty() {
				o.shown &= matches!(value(&c.show_when), Some(Value::Bool(true)));
			}
			let mut colour = |expr: &str| match value(expr)? {
				// Below 1 and no number both become 0.
				Value::Number(n) => CONDITION_COLOURS
					.get((n.to_f64().round() as usize).checked_sub(1)?)
					.copied(),
				_ => None,
			};
			if !c.line.is_empty()
				&& let Some(rgb) = colour(&c.line)
			{
				o.colour = Some(rgb ^ 0x01_0000);
			}
			if !c.fill.is_empty()
				&& let Some(rgb) = colour(&c.fill)
			{
				o.fill = Some(rgb ^ 0x100);
			}
		}
	}
}
