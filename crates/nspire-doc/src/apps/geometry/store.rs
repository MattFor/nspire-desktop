//! A measurement or a result of Calculate stored to a variable: the variable follows the figure.

use super::{FigObject, Geometry, Measurement, n, object_mut, objs_mut, read, set_text, text_width, write_positions};
use crate::sym::{self, VarKind, Variable};
use crate::xml::{Element, Ns};
use crate::{Error, invalid, structure};

/// `stat` of a number with a variable's name, and of one without.
const NAMED: &str = "8208";
const PLAIN: &str = "16";

impl FigObject {
	/// The page works this number out itself: a measurement or a result of Calculate.
	fn worked_out(&self) -> bool {
		self.class == "number" && (self.constructor == "calc" || Measurement::of_ctor(&self.constructor).is_some())
	}

	/// The variable the number is stored to.
	pub(super) fn variable(&self) -> Option<&str> {
		self.name.as_deref().filter(|_| self.worked_out())
	}

	/// What TI writes before the value of the number.
	pub(super) fn prefix(&self) -> String {
		self.variable().map(|n| format!("{n}=")).unwrap_or_default()
	}
}

impl Geometry {
	/// The variable that number `id` is stored to: none for a number without one.
	pub fn stored_to(&self, id: u32) -> Option<&str> {
		self.objects.iter().find(|o| o.id == id)?.variable()
	}

	/// Whether the value of `id` can be stored to a variable.
	pub fn storable(&self, id: u32) -> bool {
		self.objects.iter().any(|o| o.id == id && o.worked_out())
	}
}

/// Gives number `id` of `page` the variable `name`; an empty name takes its variable off.
pub(super) fn name(w: &mut Element, ns: &Ns, page: &Geometry, id: u32, name: &str) -> Result<(), Error> {
	if !page.storable(id) {
		return Err(invalid("only a measurement or a result is stored to a variable"));
	}
	if !name.is_empty() && !sym::valid_name(name) {
		return Err(invalid(format!("{name:?} is not a valid variable name")));
	}
	let taken = |o: &FigObject| o.id != id && o.variable().is_some_and(|n| nspire_math::same_name(n, name));
	if page.objects.iter().any(taken) {
		return Err(invalid(format!("{name} has another value of this page")));
	}
	let mut after = page.clone();
	if let Some(o) = after.objects.iter_mut().find(|o| o.id == id) {
		o.name = Some(name.to_owned()).filter(|n| !n.is_empty());
	}
	// The value stays live only while its text is what the page would write.
	let text = |o: &&mut FigObject| super::is_text(&o.constructor) && o.parents.first() == Some(&id);
	let old = page.stored_to(id).map(|n| format!("{n}=")).unwrap_or_default();
	let new = if name.is_empty() {
		String::new()
	} else {
		format!("{name}=")
	};
	let objs = objs_mut(w, ns)?;
	for o in after.objects.iter_mut().filter(text) {
		if let Some(t) = &mut o.text {
			*t = format!("{new}{}", t.strip_prefix(&old).unwrap_or(t));
			if let Some(e) = object_mut(objs, ns, o.id) {
				set_text(e, ns, "w", &n(text_width(t)));
			}
		}
	}
	let e = object_mut(objs, ns, id).ok_or_else(|| invalid(format!("no object {id}")))?;
	set_text(e, ns, "lbl", name);
	set_text(e, ns, "stat", if name.is_empty() { PLAIN } else { NAMED });
	let (fig, ti) = after.figure();
	write_positions(objs, ns, &after, &fig, &ti);
	Ok(())
}

/// The variables of the numbers of the pane at `path` get the values that the page shows. A locked variable stays.
pub(crate) fn store_numbers(root: &mut Element, path: [usize; 2], ns: &Ns) -> Result<(), Error> {
	let page = read(root.element_mut(&path).ok_or_else(|| structure("pane"))?, ns);
	let stored: Vec<(&str, f64)> = page.objects.iter().filter_map(|o| o.variable().zip(o.value)).collect();
	if stored.is_empty() {
		return Ok(());
	}
	let known = sym::read(root);
	for (name, value) in stored {
		let old = known.iter().find(|v| nspire_math::same_name(&v.name, name));
		let mut text = nspire_plot::number(value, 14);
		if !text.contains(['.', '\u{F000}']) {
			text.push('.');
		}
		if old.is_none_or(|v| !v.is_locked() && v.value != text) {
			sym::set(root, &Variable::new(name, VarKind::Number, &text))?;
		}
	}
	Ok(())
}
