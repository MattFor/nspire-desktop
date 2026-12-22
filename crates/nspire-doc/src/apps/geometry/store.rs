//! A measurement or a result of Calculate stored to a variable: the variable follows the figure.

use std::collections::{HashMap, HashSet};

use nspire_math::name_key;

use super::calculate;
use super::{
	FigObject, Geometry, Measurement, Settings, WORK, load, n, object_mut, objs_mut, pay, read, set_text, text_width,
	write_positions,
};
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

/// What each result of a page is worked out from.
struct Sources<'p> {
	/// The numbers picked for a result, and the names of the problem that it reads.
	of: HashMap<u32, (&'p [u32], Vec<String>)>,
	/// The number that a variable is stored from.
	stored: HashMap<String, u32>,
	budget: usize,
}

impl<'p> Sources<'p> {
	fn new(page: &'p Geometry) -> Self {
		let mut budget = WORK;
		let texts: HashMap<u32, &str> = page
			.objects
			.iter()
			.filter_map(|o| Some((o.id, o.text.as_deref()?)))
			.collect();
		let mut of = HashMap::new();
		for o in page.objects.iter().filter(|o| o.constructor == "calc") {
			let Some((expr, numbers)) = o.parents.split_first() else {
				continue;
			};
			let text = texts.get(expr).copied().unwrap_or_default();
			if !pay(&mut budget, 1000 + text.len()) {
				break;
			}
			let picked: Vec<String> = calculate::picked(o).into_iter().map(name_key).collect();
			let names = page.known.read(text).map(|e| page.known.reads(&e)).unwrap_or_default();
			let names = names.into_iter().filter(|n| !picked.contains(n)).collect();
			of.insert(o.id, (numbers, names));
		}
		let stored = page
			.objects
			.iter()
			.filter_map(|o| Some((name_key(o.variable()?), o.id)))
			.collect();
		Self { of, stored, budget }
	}

	/// Whether number `id` is worked out from the variable `name`: then the variable would change at every edit.
	fn reads(&mut self, id: u32, name: &str) -> bool {
		let name = name_key(name);
		let (mut seen, mut todo) = (HashSet::new(), vec![id]);
		while let Some(id) = todo.pop() {
			let Some((numbers, names)) = self.of.get(&id).filter(|_| seen.insert(id)) else {
				continue;
			};
			if names.contains(&name) || !pay(&mut self.budget, 100 + numbers.len() + names.len()) {
				return true;
			}
			todo.extend(*numbers);
			todo.extend(names.iter().filter_map(|n| self.stored.get(n)));
		}
		false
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
	if !name.is_empty() && Sources::new(page).reads(id, name) {
		return Err(invalid(format!("the result is worked out from {name}")));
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

/// The variables of the numbers of the pane at `path` get the values that the page shows: those that changed. A locked
/// variable stays, and so does one that its own number reads.
pub(crate) fn store_numbers(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	settings: Settings,
) -> Result<Vec<Variable>, Error> {
	let mut changed = Vec::new();
	let known = sym::read(root);
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	if read(w, ns).objects.iter().all(|o| o.variable().is_none()) {
		return Ok(changed);
	}
	let page = load(w, ns, &known, settings);
	let (fig, ti) = page.figure();
	// The page keeps 13 decimals of a number: 10^(−20) is 0 there.
	let live = page.measured(&fig.shapes(), &ti);
	let mut sources = Sources::new(&page);
	for o in &page.objects {
		let Some((name, value)) = o.variable().zip(live.get(&o.id).map(|m| m.value).or(o.value)) else {
			continue;
		};
		let old = known.iter().find(|v| nspire_math::same_name(&v.name, name));
		let text = sym::full_number(value);
		if old.is_none_or(|v| !v.is_locked() && v.value != text) && !sources.reads(o.id, name) {
			let variable = Variable::new(name, VarKind::Number, &text);
			sym::set(root, &variable)?;
			changed.push(variable);
		}
	}
	Ok(changed)
}
