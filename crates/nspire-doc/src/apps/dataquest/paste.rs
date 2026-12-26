//! A copied DataQuest page takes the runs of its problem along **[TI]**: the page itself holds only the views.

use std::collections::HashMap;

use super::columns::{highest, same, show_in_tables};
use super::edit::{child_mut, controller_mut, last_stamp, push, set_text, store_lists};
use super::new::{add_controller, controller, data_variables, each, is_page, list_columns};
use super::{CONTROLLER, MAX_COLUMNS, MAX_RUNS, Run, data_world, variable_name};
use crate::sym::{self, Variable, same_name};
use crate::xml::{Element, Node, Ns};
use crate::{Error, invalid, structure};

/// The data that the DataQuest pages in `copied` show, with its variables, as a problem without pages. None when
/// `copied`, a card or an application of the problem `root`, has no such page.
pub(crate) fn copied_data(root: &Element, copied: &Element) -> Option<Element> {
	let has_page = is_page(copied) || copied.elements().any(is_page);
	let data = has_page.then(|| controller(root)).flatten()?;
	let mut sym = Element::new("sym");
	let vars = sym::entries(root, data_variables(root));
	sym.children.extend(vars.into_iter().map(Node::Element));
	let outer = Element::new("controller").child_with(data.clone());
	Some(Element::new("prob").child_with(sym).child_with(outer))
}

/// Numbers the objects that come in, and knows where each of them went.
struct Import {
	ns: Ns,
	stamp: u32,
	tracker: u32,
	/// Whether the problem had no DataQuest data: the sensors come along then.
	first: bool,
	/// Old stamp, new stamp.
	moved: HashMap<u32, u32>,
	/// The new columns, for the tables of the other pages.
	added: Vec<(Option<u32>, u32)>,
}

impl Import {
	fn number(&mut self, e: &mut Element) -> Result<u32, Error> {
		self.stamp = self.stamp.saturating_add(1);
		set_text(e, &self.ns, "stamp", &self.stamp.to_string())?;
		Ok(self.stamp)
	}

	/// Another document may bind the namespace to another prefix.
	fn rename(&self, e: &mut Element) {
		each(e, &mut |e| e.name = self.ns.name(e.local_name()));
	}

	/// Adds a copy of `column` to a run, without its cells when they are another run's.
	fn add(&mut self, set: &mut Element, name: &str, column: &Element, with_cells: bool) -> Result<u32, Error> {
		let mut e = column.clone();
		self.rename(&mut e);
		let id = self.number(&mut e)?;
		self.tracker = self.tracker.saturating_add(1);
		set_text(&mut e, &self.ns, "trackerId", &self.tracker.to_string())?;
		if !self.first {
			set_text(&mut e, &self.ns, "snst", "0")?;
		}
		if !with_cells {
			set_text(&mut e, &self.ns, "cels", "")?;
		}
		push(
			set,
			&self.ns,
			Element::with_text(&self.ns.name("dataColumnPrettyName"), name),
		);
		push(set, &self.ns, e);
		self.added.push((None, id));
		Ok(id)
	}

	/// The new stamp of the column or run `old` names; 0, which is none, for one that is nowhere.
	fn follow(&self, old: &str) -> u32 {
		let old = old.split_whitespace().next().and_then(|t| t.parse::<u32>().ok());
		old.and_then(|o| self.moved.get(&o)).copied().unwrap_or(0)
	}

	/// Points what an element says about a column or a run at its new place.
	fn point(&self, e: &mut Element) {
		match e.local_name() {
			"baseId"
			| "traceId"
			| "graphHelperTraceId"
			| "col"
			| "time"
			| "replay_datasetid"
			| "replay_basecolumnid" => e.set_text(&self.follow(&e.text()).to_string()),
			"mtr" => {
				if let Some(id) = e.attr("cstm").map(|t| self.follow(&t)) {
					e.set_attr("cstm", &id.to_string());
				}
			}
			_ => {}
		}
	}
}

/// Brings `data` ([`copied_data`]) into the problem `root` and points the pages in `copied` at it. A run that the
/// problem has already does not come twice; one whose name is taken gets a free name **[TI]**.
pub(crate) fn paste_data(root: &mut Element, copied: &mut Element, data: &Element) -> Result<(), Error> {
	let missing = || structure("DataQuest data");
	let theirs = data_world(data);
	let their_vars = sym::read(data);
	let from = controller(data).ok_or_else(missing)?;
	let from_ns = Ns::of(from, CONTROLLER).ok_or_else(missing)?;
	let from_world = from_ns.child(from, "dataWorld").ok_or_else(missing)?;
	let stamps = [last_stamp(root), last_stamp(copied), last_stamp(data)];

	let first = controller(root).is_none();
	if first {
		// The settings and the sensors; the runs follow.
		let mut c = from.clone();
		let world = child_mut(&mut c, &from_ns, "dataWorld")?;
		world.children.retain(|c| {
			c.as_element()
				.is_none_or(|c| !from_ns.is(c, "dataSet") && !from_ns.is(c, "dataSetPrettyName"))
		});
		add_controller(root, c);
	}
	let ours = data_world(root);
	let vars = sym::read(root);
	let (c, ns) = controller_mut(root)?;
	let mut import = Import {
		stamp: stamps.into_iter().max().unwrap_or(0),
		tracker: highest(c, "trackerId"),
		first,
		moved: HashMap::new(),
		added: Vec::new(),
		ns: ns.clone(),
	};
	let mut new = Vec::new();
	for (run, set) in theirs.runs.iter().zip(from_ns.children(from_world, "dataSet")) {
		let Some(held) = ours.runs.iter().find(|o| is_same(o, run)) else {
			new.push((run, set));
			continue;
		};
		import.moved.extend(run.id.zip(held.id));
		let (names, held_names) = (names_of(run), names_of(held));
		for (i, c) in run.columns.iter().enumerate() {
			let to = place(&names, i, &held_names).and_then(|j| held.columns[j].id);
			import.moved.extend(c.id.zip(to));
		}
	}

	let world = child_mut(c, &ns, "dataWorld")?;
	// The runs of a problem have the same columns in the same order.
	let mut columns = ns.children(world, "dataSet").last().map(columns_of).unwrap_or_default();
	let mut column_names: Vec<String> = columns.iter().map(|(n, _)| n.clone()).collect();
	let had = columns.len();
	for (run, set) in &new {
		let names = names_of(run);
		for (i, (name, column)) in columns_of(set).into_iter().enumerate().take(names.len()) {
			if place(&names, i, &column_names).is_none() {
				column_names.push(name.clone());
				columns.push((name, column));
			}
		}
	}
	if columns.len() > MAX_COLUMNS || ours.runs.len() + new.len() > MAX_RUNS {
		return Err(invalid(format!(
			"A problem holds at most {MAX_RUNS} data sets of {MAX_COLUMNS} columns"
		)));
	}
	let elements = world.children.iter_mut().filter_map(Node::as_element_mut);
	for set in elements.filter(|e| ns.is(e, "dataSet")) {
		for (name, column) in &columns[had..] {
			import.add(set, name, column, false)?;
		}
	}
	let mut runs: Vec<String> = ours.runs.iter().map(|r| r.name.clone()).collect();
	let mut sets = Vec::new();
	let mut lists = Vec::new();
	for (run, set) in new {
		let own = columns_of(set);
		let mut e = set.clone();
		import.rename(&mut e);
		e.children.retain(|c| {
			c.as_element()
				.is_none_or(|c| !ns.is(c, "dataColumn") && !ns.is(c, "dataColumnPrettyName"))
		});
		let id = import.number(&mut e)?;
		import.moved.extend(run.id.map(|old| (old, id)));
		let names = names_of(run);
		for (i, (name, blank)) in columns.iter().enumerate() {
			let held = place(&column_names, i, &names);
			let column = held.and_then(|j| own.get(j)).map_or(blank, |(_, c)| c);
			let id = import.add(&mut e, name, column, held.is_some())?;
			import
				.moved
				.extend(held.and_then(|j| run.columns[j].id).map(|old| (old, id)));
		}
		// A list keeps more digits than the cells.
		let held: Vec<(&str, &Variable)> = (0..run.columns.len())
			.filter_map(|i| {
				let name = run.variable(i)?;
				let list = their_vars.iter().find(|v| same_name(&v.name, &name))?;
				Some((run.columns[i].name.as_str(), list))
			})
			.collect();
		let is_free = |n: &String| {
			let taken = |(column, list): &(&str, &Variable)| {
				let name = variable_name(n, column).unwrap_or_default();
				vars.iter().any(|v| same_name(&v.name, &name) && v.value != list.value)
			};
			!runs.iter().any(|o| same_name(o, n)) && !held.iter().any(taken)
		};
		let numbered = (1..=u32::MAX).map(|n| format!("run{n}"));
		let name = std::iter::once(run.name.clone()).chain(numbered).find(is_free);
		let name = name.ok_or_else(missing)?;
		lists.extend(held.into_iter().filter_map(|(column, list)| {
			let name = variable_name(&name, column)?;
			Some(Variable { name, ..list.clone() })
		}));
		sets.push(Element::with_text(&ns.name("dataSetPrettyName"), &name));
		sets.push(e);
		runs.push(name);
	}
	let is = |c: &Node, f: &dyn Fn(&Element) -> bool| c.as_element().is_some_and(f);
	let end = world.children.iter().rposition(|c| is(c, &|c| ns.is(c, "dataSet")));
	let at = end.map(|i| i + 1).or_else(|| {
		let settings = |c: &Element| c.local_name().starts_with("replay_");
		world.children.iter().position(|c| is(c, &settings))
	});
	let at = at.unwrap_or(world.children.len());
	world.children.splice(at..at, sets.into_iter().map(Node::Element));
	if first {
		each(c, &mut |e| import.point(e));
	}

	let meters = their_vars.into_iter().filter(|v| {
		let meter = v.name.to_lowercase().starts_with("meter.");
		meter && !vars.iter().any(|o| same_name(&o.name, &v.name))
	});
	for v in lists.into_iter().chain(meters) {
		sym::set(root, &v)?;
	}
	let world = data_world(root);
	for id in world.runs.iter().filter_map(|r| r.id) {
		store_lists(root, id)?;
	}
	show_in_tables(root, &import.added, 1, 1);
	let ids: Vec<u32> = world
		.runs
		.iter()
		.flat_map(|r| &r.columns)
		.filter_map(|c| c.id)
		.collect();
	point_pages(copied, &mut import, &ids);
	Ok(())
}

/// Gives the objects of the DataQuest pages stamps of this problem and points them at its columns `ids`.
fn point_pages(e: &mut Element, import: &mut Import, ids: &[u32]) {
	if !is_page(e) {
		let children = e.children.iter_mut().filter_map(Node::as_element_mut);
		return children.for_each(|c| point_pages(c, import, ids));
	}
	each(e, &mut |e| match e.local_name() {
		"stamp" => {
			import.stamp = import.stamp.saturating_add(1);
			e.set_text(&import.stamp.to_string());
		}
		"table" => {
			let mut shown = HashMap::new();
			for c in e.elements().filter(|c| c.local_name() == "tableinfo") {
				let text = c.text();
				if let Some((_, how)) = text.trim().split_once(' ') {
					shown.insert(import.follow(&text), how.to_owned());
				}
			}
			list_columns(e, ids, &shown);
		}
		_ => import.point(e),
	});
}

/// Whether the problem has the run `new` as `held`: the same readings under the same column names. An empty run needs
/// its name too.
fn is_same(held: &Run, new: &Run) -> bool {
	let (names, held_names) = (names_of(new), names_of(held));
	new.columns.iter().enumerate().all(|(i, c)| {
		let h = place(&names, i, &held_names).map(|j| &held.columns[j]);
		h.is_some_and(|h| h.values == c.values && h.texts == c.texts && h.struck == c.struck)
	}) && (same_name(&held.name, &new.name) || new.columns.iter().any(|c| !c.values.is_empty()))
}

fn names_of(run: &Run) -> Vec<String> {
	run.columns.iter().map(|c| c.name.clone()).collect()
}

/// Where `other` has column `i` of `names`. Two sensors of one kind can give two columns of one name.
fn place(names: &[String], i: usize, other: &[String]) -> Option<usize> {
	let nth = names[..i].iter().filter(|n| same(n, &names[i])).count();
	let mut held = other.iter().enumerate().filter(|(_, n)| same(n, &names[i]));
	held.nth(nth).map(|(j, _)| j)
}

/// The columns of a `vst:dataSet`: the name and the element of each.
fn columns_of(set: &Element) -> Vec<(String, Element)> {
	let mut name = String::new();
	let mut out = Vec::new();
	for c in set.elements() {
		match c.local_name() {
			"dataColumnPrettyName" => name = c.text(),
			"dataColumn" => out.push((std::mem::take(&mut name), c.clone())),
			_ => {}
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn columns_of_one_name_keep_apart() {
		let names = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
		let two = names("Time Temp temp");
		assert_eq!(place(&two, 2, &names("Temp x Temp")), Some(2));
		assert_eq!(place(&two, 1, &names("x TEMP")), Some(1));
		assert_eq!(place(&two, 2, &names("Time Temp")), None);
	}
}
