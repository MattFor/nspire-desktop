//! A measurement, a result of Calculate or a typed number that has a variable: Store Var, Link To and Unlink. The
//! variable follows the figure, and the figure the variable.

use std::collections::{HashMap, HashSet};

use nspire_math::format::DisplayDigits;
use nspire_math::name_key;

use super::calculate::{self, typed_numbers};
use super::{
	FigObject, Geometry, GeometryEdit, Measurement, Settings, WORK, any_object, append, conditions, float, is_linked,
	load, n, number, object, object_mut, objs_mut, pay, read, set_chars, set_text, text_width, write_positions,
};

use crate::sym::{self, VarKind, Variable};
use crate::xml::{Element, Ns};
use crate::{Error, invalid, structure};

/// `stat` of a number with a variable, and of one without.
const NAMED: &str = "8208";
const PLAIN: &str = "16";

/// TI's message when a number of a figure cannot take the value of its variable.
pub const IN_USE: &str = "Cannot accept change, variable in use: Requested value is out of allowed range.";

impl FigObject {
	/// The page works this number out itself: a measurement or a result of Calculate.
	fn worked_out(&self) -> bool {
		self.class == "number" && (self.constructor == "calc" || Measurement::of_ctor(&self.constructor).is_some())
	}

	/// The name before the value of the number; Unlink leaves it there.
	fn value_name(&self) -> Option<&str> {
		(self.name.as_deref()).filter(|_| self.worked_out() || self.constructor == "num_")
	}

	/// The variable the number is linked to.
	pub(super) fn variable(&self) -> Option<&str> {
		self.value_name().filter(|_| self.linked)
	}

	/// What TI writes before the value of the number.
	pub(super) fn prefix(&self) -> String {
		self.value_name().map(|n| format!("{n}=")).unwrap_or_default()
	}
}

impl Geometry {
	pub(super) fn object(&self, id: u32) -> Option<&FigObject> {
		self.objects.iter().find(|o| o.id == id)
	}

	/// The number `id`, or the one that free text `id` has.
	pub(super) fn number_of(&self, id: u32) -> Option<&FigObject> {
		let own = self.objects.iter().find_map(|o| match o.parents[..] {
			[text, n] if o.class == "text_ref" && text == id => self.object(n).filter(|n| n.constructor == "num_"),
			_ => None,
		});
		own.or_else(|| self.object(id).filter(|o| o.class == "number"))
	}

	/// The variable that number `id`, or the number typed as free text `id`, is linked to.
	pub fn stored_to(&self, id: u32) -> Option<&str> {
		self.number_of(id)?.variable()
	}

	/// The name in front of the value that a text shows, and whether the number is linked to that variable, by the
	/// text's id.
	pub fn value_names(&self) -> HashMap<u32, (&str, bool)> {
		// Most pages have no such number: not one search for each text.
		if self.objects.iter().all(|o| o.value_name().is_none()) {
			return HashMap::new();
		}
		let texts = self
			.objects
			.iter()
			.filter(|o| matches!(o.class.as_str(), "label" | "text"));
		texts.filter_map(|o| Some((o.id, self.value_name(o.id)?))).collect()
	}

	fn value_name(&self, id: u32) -> Option<(&str, bool)> {
		let shown = self.object(id)?.parents.first().and_then(|&n| self.object(n));
		let n = shown.filter(|n| n.class == "number").or_else(|| self.number_of(id))?;
		Some((n.value_name()?, n.linked))
	}

	/// Whether the value of `id`, a number or a free text that is one, can be stored to a variable.
	pub fn storable(&self, id: u32) -> bool {
		self.object(id).is_some_and(FigObject::worked_out) || self.typed_number(id).is_some()
	}

	/// The texts that show number `id`.
	fn shown_by(&self, id: u32) -> Vec<&FigObject> {
		let tied = |t: &FigObject| {
			let of = |o: &FigObject| o.class == "text_ref" && o.parents == [t.id, id];
			self.objects.iter().any(of)
		};
		let shows = |o: &&FigObject| super::is_text(&o.constructor) && (o.parents.first() == Some(&id) || tied(o));
		self.objects.iter().filter(shows).collect()
	}

	/// The points at the ends of length `o`.
	fn ends(&self, o: &FigObject) -> Option<[u32; 2]> {
		let of = match o.constructor.as_str() {
			"length_pp" => o,
			"length_s" => (self.object(*o.parents.first()?))
				.filter(|s| matches!(s.constructor.as_str(), "seg_pp" | "vector_pp"))?,
			_ => return None,
		};
		of.parents[..].try_into().ok()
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
			let picked: Vec<String> = calculate::picked(o).into_iter().map(|(n, _)| name_key(n)).collect();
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

/// Gives number or free text `id` of `page` the variable `name`; an empty name takes its variable off.
pub(super) fn name(
	w: &mut Element,
	ns: &Ns,
	page: &Geometry,
	(id, next): (u32, u32),
	name: &str,
	(vars, settings): (&[Variable], Settings),
) -> Result<(), Error> {
	if !page.storable(id) {
		return Err(invalid(
			"only a measurement, a result or a typed number is stored to a variable",
		));
	}
	let of = page.number_of(id);
	if name.is_empty() {
		// TI leaves the name before the value.
		return match of.and_then(|o| object_mut(objs_mut(w, ns).ok()?, ns, o.id)) {
			Some(e) => {
				set_text(e, ns, "stat", PLAIN);
				Ok(())
			}
			None => Err(invalid("the number has no variable")),
		};
	}
	if !sym::valid_name(name) {
		return Err(invalid(format!("{name:?} is not a valid variable name")));
	}
	let own = of.map(|o| o.id);
	let taken = |o: &FigObject| Some(o.id) != own && o.variable().is_some_and(|n| sym::same_name(n, name));
	if page.objects.iter().any(taken) {
		return Err(invalid(crate::apps::LINKED_TWICE));
	}
	if own.is_some_and(|id| Sources::new(page).reads(id, name)) {
		return Err(invalid(format!("the result is worked out from {name}")));
	}
	let before = of.map(FigObject::prefix).unwrap_or_default();
	let (ids, body, _) = match own {
		Some(n) => (vec![n], String::new(), next),
		None => typed_numbers(ns.prefix(), page, &[id], next)?,
	};
	if !body.is_empty() {
		append(objs_mut(w, ns)?, ns, &body)?;
	}
	let id = ids[0];
	let mut after = load(w, ns, vars, settings);
	let texts: Vec<u32> = after.shown_by(id).iter().map(|t| t.id).collect();
	let objs = objs_mut(w, ns)?;
	for o in &mut after.objects {
		if o.id == id {
			o.name = Some(name.to_owned());
			o.linked = true;
		} else if texts.contains(&o.id)
			&& let Some(t) = &mut o.text
		{
			// A measurement stays live only while its text is what the page would write.
			*t = format!("{name}={}", t.strip_prefix(&before).unwrap_or(t));
			if let Some(e) = object_mut(objs, ns, o.id) {
				set_chars(e, ns, t);
				set_text(e, ns, "w", &n(text_width(t)));
			}
		}
	}
	let e = object_mut(objs, ns, id).ok_or_else(|| invalid(format!("no object {id}")))?;
	set_text(e, ns, "lbl", name);
	set_text(e, ns, "stat", NAMED);
	let (fig, ti) = after.figure();
	write_positions(objs, ns, &after, &fig, &ti);
	Ok(())
}

/// Link To: number or free text `id` gets the variable `name` of the problem and takes its value.
pub(super) fn link(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	(id, next): (u32, u32),
	name: &str,
	settings: Settings,
) -> Result<(), Error> {
	let vars = sym::read(root);
	let var = vars
		.iter()
		.find(|v| v.kind == VarKind::Number && sym::same_name(&v.name, name));
	let var = var.ok_or_else(|| invalid(format!("{name} is not a number of the problem")))?;
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let page = load(w, ns, &vars, settings);
	self::name(w, ns, &page, (id, next), &var.name, (&vars, settings))?;
	set_value(root, path, ns, var, settings)
}

/// The two values are the same to the 14 digits that TI stores.
pub(super) fn same(a: f64, b: f64) -> bool {
	(a - b).abs() <= 1e-13 * a.abs().max(b.abs())
}

fn value_of(var: &Variable) -> Option<f64> {
	conditions::numbers(std::slice::from_ref(var)).into_values().next()
}

/// The number of `page` that has the variable `var`.
fn linked<'p>(page: &'p Geometry, var: &Variable) -> Option<&'p FigObject> {
	let has = |o: &&FigObject| o.variable().is_some_and(|n| sym::same_name(n, &var.name));
	page.objects.iter().find(has)
}

/// Whether a number of the page `w` has the variable `var` and another value.
pub(crate) fn is_behind(w: &Element, ns: &Ns, var: &Variable) -> bool {
	let objs = ns.child(w, "fig").and_then(|f| ns.child(f, "objs"));
	let named = |e: &Element| ns.is(e, "number") && ns.text(e, "lbl").is_some_and(|n| sym::same_name(&n, &var.name));
	// Most pages have no such number: they are not read.
	if !objs.is_some_and(|o| o.elements().any(named)) {
		return false;
	}
	let page = read(w, ns);
	let Some(o) = linked(&page, var) else { return false };
	let value = value_of(var);
	let texts = page.shown_by(o.id);
	// A point's typed coordinate has no text.
	if o.constructor == "num_" && !texts.is_empty() {
		let text = value.map(|v| typed_text(o, var, v));
		return texts.iter().any(|t| t.text != text);
	}
	!o.value.zip(value).is_some_and(|(a, b)| shows(a, b))
}

/// The text of the typed number `o` for the value `to` of its variable: the number as the variable has it, unless it has
/// more digits than the text shows.
fn typed_text(o: &FigObject, var: &Variable, to: f64) -> String {
	let digits = var.value.chars().filter(char::is_ascii_digit).count();
	let written = number(&var.value).is_some() && !var.value.contains('\u{F000}');
	let value = if written && digits <= 9 {
		var.value.clone()
	} else {
		float(to, DisplayDigits::FloatN(o.precision.filter(|d| *d > 0).unwrap_or(9)))
	};
	format!("{}{value}", o.prefix())
}

/// The number `a` of a file, which has 13 decimals, stands for the value `b`.
fn shows(a: f64, b: f64) -> bool {
	same(a, b) || (a - b).abs() <= 1e-13
}

/// The number of the pane at `path` that has the variable `var` takes its value: a typed number as it is, a length by a
/// move of its second point. TI refuses the value for every other number.
pub(crate) fn set_value(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	var: &Variable,
	settings: Settings,
) -> Result<(), Error> {
	let refused = || invalid(IN_USE);
	let page = read(root.element_mut(&path).ok_or_else(|| structure("pane"))?, ns);
	let Some(o) = linked(&page, var) else { return Ok(()) };
	let to = value_of(var).ok_or_else(refused)?;
	let typed = o.constructor == "num_";
	if !typed && !o.value.is_some_and(|v| shows(v, to)) {
		let [a, b] = page.ends(o).filter(|_| to > 0.0).ok_or_else(refused)?;
		let place = |id: u32| page.object(id)?.at.map(|[x, y]| super::Pt::new(x, y));
		let (a, at) = place(a).zip(place(b)).ok_or_else(refused)?;
		// Two points at one place have no direction.
		let along = (at - a).unit().unwrap_or(super::Pt::new(1.0, 0.0));
		let to = a + along * (to / page.scale);
		let edit = GeometryEdit::Move(vec![(b, [to.x, to.y])]);
		super::apply(root, path, ns, edit, settings).map_err(|_| refused())?;
	}
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let page = read(w, ns);
	let o = linked(&page, var).ok_or_else(refused)?;
	if !typed && !o.value.is_some_and(|v| shows(v, to)) {
		return Err(refused());
	}
	let objs = objs_mut(w, ns)?;
	if typed {
		let text = typed_text(o, var, to);
		for t in page.shown_by(o.id) {
			if let Some(e) = object_mut(objs, ns, t.id) {
				set_chars(e, ns, &text);
				set_text(e, ns, "w", &n(text_width(&text)));
			}
		}
	}
	let e = object_mut(objs, ns, o.id).ok_or_else(refused)?;
	set_text(e, ns, "num", &n(to));
	set_text(e, ns, "tge", &var.value);
	if let Some((k, _)) = ns.find(e, &o.constructor)
		&& let Some(c) = e.children[k].as_element_mut()
		&& ns.find(c, "untx").is_some()
	{
		set_text(c, ns, "untx", "1");
	}
	if typed {
		// Results and points stand on it.
		let vars = sym::read(root);
		let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
		let page = load(w, ns, &vars, settings);
		let (fig, ti) = page.figure();
		write_positions(objs_mut(w, ns)?, ns, &page, &fig, &ti);
	}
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
	let named = |e: &Element| is_linked(ns.text(e, "stat")) && object(e, ns).variable().is_some();
	if !any_object(w, ns, named) {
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
		let old = known.iter().find(|v| sym::same_name(&v.name, name));
		let shown = page.shown_by(o.id).first().and_then(|t| t.text.as_deref());
		let shown = shown.filter(|_| o.constructor == "num_");
		let holds =
			|v: &Variable| value_of(v).is_some_and(|to| shown.map_or(same(to, value), |t| t == typed_text(o, v, to)));
		if old.is_some_and(|v| v.is_locked() || holds(v)) || sources.reads(o.id, name) {
			continue;
		}
		let typed = shown.and_then(|t| t.strip_prefix(&o.prefix()));
		let text = typed.map(str::to_owned).unwrap_or_else(|| sym::full_number(value));
		let variable = Variable::new(name, VarKind::Number, &text);
		sym::set(root, &variable)?;
		changed.push(variable);
	}
	Ok(changed)
}
