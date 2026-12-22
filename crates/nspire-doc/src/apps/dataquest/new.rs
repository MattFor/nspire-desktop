//! A new DataQuest page, and the empty experiment of a problem without DataQuest data, as TI 6.3 writes them.

use std::collections::{HashMap, HashSet};

use super::edit::{child_mut, last_stamp, show};
use super::{CONTROLLER, METER, data_world, vernier};
use crate::sym::{self, VarKind, Variable};
use crate::xml::{self, Element, Node, Ns};
use crate::{Error, invalid, structure};

/// The namespace of a DataQuest page.
pub(super) const PAGE: &str = "urn:TI.vstAppC1W";

/// The elements whose text is, or starts with, the stamp of an object.
const STAMPS: [&str; 5] = ["stamp", "baseId", "traceId", "tableinfo", "replay_datasetid"];

/// A new page for the problem `root`. It shows the newest run; a problem without DataQuest data gets the empty
/// experiment.
pub(crate) fn new_page(root: &mut Element) -> Result<Element, Error> {
	let above = last_stamp(root);
	let mut page = template(include_str!("empty-page.xml"), above)?;
	if controller(root).is_none() {
		return empty_experiment(root).map(|()| page);
	}
	let world = data_world(root);
	let ids = |r: &super::Run| r.columns.iter().filter_map(|c| c.id).collect::<Vec<u32>>();
	let newest = world.runs.last().map(ids).unwrap_or_default();
	let id = |i: usize| newest.get(i).or(newest.first()).copied().unwrap_or(0).to_string();
	let all: Vec<u32> = world.runs.iter().flat_map(ids).collect();
	each(&mut page, &mut |e| match e.local_name() {
		"baseId" => e.set_text(&id(0)),
		"traceId" => e.set_text(&id(1)),
		"table" => list_columns(e, &all, &HashMap::new()),
		_ => {}
	});
	Ok(page)
}

/// The problem's DataQuest data.
pub(super) fn controller(root: &Element) -> Option<&Element> {
	root.elements()
		.filter(|e| e.name == "controller")
		.flat_map(Element::elements)
		.find(|c| Ns::of(c, CONTROLLER).is_some())
}

/// Whether `e` is a DataQuest application.
pub(super) fn is_page(e: &Element) -> bool {
	e.name == "wdgt" && Ns::of(e, PAGE).is_some()
}

/// Makes the `vst:table` of a page list the columns `ids`, each as `shown` says or as a new one.
pub(super) fn list_columns(table: &mut Element, ids: &[u32], shown: &HashMap<u32, String>) {
	let info = |c: &Node| c.as_element().is_some_and(|c| c.local_name() == "tableinfo");
	let Some(at) = table.children.iter().position(info) else {
		return;
	};
	let Some(name) = table.children[at].as_element().map(|c| c.name.clone()) else {
		return;
	};
	table.children.retain(|c| !info(c));
	let row = |id: &u32| {
		let how = shown.get(id).map_or("1 65 1 0", String::as_str);
		Node::Element(Element::with_text(&name, &format!("{id} {how}")))
	};
	table.children.splice(at..at, ids.iter().map(row).collect::<Vec<_>>());
}

/// Puts the empty experiment into the problem `root`: `run1` with the columns `x` and `y`, and their variables.
pub(crate) fn empty_experiment(root: &mut Element) -> Result<(), Error> {
	add_controller(root, template(include_str!("empty-experiment.xml"), last_stamp(root))?);
	let taken = sym::read(root);
	for (name, kind, value) in [
		("meter.x", VarKind::Number, "0."),
		("meter.y", VarKind::Number, "0."),
		("run1.x", VarKind::List, "{}"),
		("run1.y", VarKind::List, "{}"),
	] {
		if !taken.iter().any(|v| sym::same_name(&v.name, name)) {
			let mut v = Variable::new(name, kind, value);
			v.flags = if kind == VarKind::List { 262_144 } else { 0 };
			sym::set(root, &v)?;
		}
	}
	Ok(())
}

/// Puts DataQuest data into a problem without any, in front of its pages.
pub(super) fn add_controller(root: &mut Element, data: Element) {
	let mut nodes = root.children.iter_mut().filter_map(Node::as_element_mut);
	if let Some(outer) = nodes.find(|e| e.name == "controller") {
		outer.self_closing = false;
		outer.children.push(Node::Element(data));
		return;
	}
	let outer = Element::new("controller").child_with(data);
	let after_sym = root
		.indexed_elements()
		.find(|(_, e)| e.local_name() == "sym")
		.map_or(0, |(i, _)| i + 1);
	root.children.insert(after_sym, Node::Element(outer));
}

/// Picks the variables of the problem's runs and meters.
pub(super) fn data_variables(root: &Element) -> impl Fn(&Variable) -> bool + use<> {
	// `run1.time`, `meter.time`: a column without a name has variables too.
	let mut owners: HashSet<String> = data_world(root).runs.iter().map(|r| r.name.to_lowercase()).collect();
	owners.insert("meter".into());
	move |v| {
		v.name
			.split_once('.')
			.is_some_and(|(o, _)| owners.contains(&o.to_lowercase()))
	}
}

/// Experiment ▸ New Experiment: the data of the problem `root` goes, each of its DataQuest pages starts again on the
/// empty experiment. The page at `path` goes to Meter, the others keep their view.
pub(super) fn new_experiment(root: &mut Element, path: &[usize]) -> Result<(), Error> {
	let mut vars = sym::read(root);
	vars.retain(data_variables(root));
	if let Some(v) = vars.iter().find(|v| v.is_locked()) {
		return Err(invalid(format!("{} is locked", v.name)));
	}
	for v in &vars {
		sym::remove(root, &v.name);
	}
	for outer in root.children.iter_mut().filter_map(Node::as_element_mut) {
		if outer.name == "controller" {
			let data = |c: &Node| c.as_element().is_some_and(|c| Ns::of(c, CONTROLLER).is_some());
			outer.children.retain(|c| !data(c));
		}
	}
	empty_experiment(root)?;
	let mut pages = Vec::new();
	find_pages(root, &mut Vec::new(), &mut pages);
	for (at, view) in pages {
		let mut page = new_page(root)?;
		let ns = Ns::of(&page, PAGE).ok_or_else(|| structure("DataQuest page"))?;
		show(
			child_mut(&mut page, &ns, "app")?,
			&ns,
			if at == path { METER } else { view },
		)?;
		*root.element_mut(&at).ok_or_else(|| structure("DataQuest page"))? = page;
	}
	Ok(())
}

/// The DataQuest pages below `e`, which is at `at`: where each one is and the view it shows.
fn find_pages(e: &Element, at: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, u8)>) {
	for (i, c) in e.indexed_elements() {
		at.push(i);
		match Ns::of(c, PAGE) {
			Some(ns) if is_page(c) => {
				let view = vernier(c, &ns).view.and_then(|v| v.trim().parse().ok());
				out.push((at.clone(), view.unwrap_or(METER)));
			}
			_ => find_pages(c, at, out),
		}
		at.pop();
	}
}

/// TI's objects in `text`, numbered after the stamp `above`.
fn template(text: &str, above: u32) -> Result<Element, Error> {
	let mut root = xml::parse(text)
		.map_err(|error| Error::Xml {
			entry: "DataQuest".into(),
			error,
		})?
		.root;
	let next = |n: &str| n.parse::<u32>().map(|n| n.saturating_add(above).to_string()).ok();
	each(&mut root, &mut |e| {
		if let Some(n) = e.attr("laststmp").and_then(|n| next(&n)) {
			e.set_attr("laststmp", &n);
		}
		if STAMPS.contains(&e.local_name()) {
			let old = e.text();
			let (n, rest) = old.split_at(old.find(' ').unwrap_or(old.len()));
			if let Some(n) = next(n) {
				e.set_text(&format!("{n}{rest}"));
			}
		}
	});
	Ok(root)
}

pub(super) fn each(e: &mut Element, f: &mut dyn FnMut(&mut Element)) {
	f(e);
	e.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.for_each(|c| each(c, f));
}

#[cfg(test)]
mod tests {
	use nspire_math::format::AngleMode;

	use super::super::{ColumnSpec, TABLE, VernierEdit, apply};
	use super::*;

	/// The data and the settings of every DataQuest page of the problem start again; other variables stay.
	#[test]
	fn new_experiment_starts_again() {
		let text = "<prob xmlns=\"urn:TI.Problem\"><sym></sym><card></card><card></card></prob>";
		let mut root = xml::parse(text).unwrap().root;
		let page = new_page(&mut root).unwrap();
		// The controller stands after `sym` now.
		let paths = [[2, 0], [3, 0]];
		root.element_mut(&[2]).unwrap().children.push(Node::Element(page));
		let page = new_page(&mut root).unwrap();
		root.element_mut(&[3]).unwrap().children.push(Node::Element(page));
		sym::set(&mut root, &Variable::new("a", VarKind::Number, "5")).unwrap();
		let ns = Ns::fixed("vst", PAGE);
		let state = |root: &Element| {
			let page = |i: usize| vernier(root.element(&paths[i]).unwrap(), &ns);
			let mut names: Vec<String> = sym::read(root).into_iter().map(|v| v.name).collect();
			names.sort();
			let world = data_world(root);
			let runs: Vec<_> = world.runs.iter().map(|r| (r.name.clone(), r.columns.len())).collect();
			(names, runs, page(0).view, page(1).view)
		};
		let mut edit = |i: usize, e| apply(&mut root, &paths[i], &ns, e, AngleMode::Radian).map(|()| root.clone());
		edit(1, VernierEdit::SetView(TABLE)).unwrap();
		let fresh = state(&edit(0, VernierEdit::SetView(METER)).unwrap());
		edit(0, VernierEdit::NewRun).unwrap();
		let spec = ColumnSpec {
			name: "2 dist".into(),
			..ColumnSpec::default()
		};
		let values = vec![Some(1.0), Some(2.0)];
		edit(0, VernierEdit::AddColumn { spec, values }).unwrap();
		edit(0, VernierEdit::Page(vec![("graphView/graph/title".into(), "T".into())])).unwrap();
		let full = state(&edit(0, VernierEdit::SetView(TABLE)).unwrap());
		assert!(
			full.0.iter().any(|n| n == "run2.var_2_dist") && full.1.len() == 2,
			"{full:?}"
		);

		let root = edit(0, VernierEdit::NewExperiment).unwrap();
		assert_eq!(state(&root), fresh);
		assert_eq!(fresh.0, ["a", "meter.x", "meter.y", "run1.x", "run1.y"]);
		assert_eq!((fresh.2.as_deref(), fresh.3.as_deref()), (Some("1"), Some("4")));
		let ids: Vec<u32> = data_world(&root).runs[0].columns.iter().filter_map(|c| c.id).collect();
		for path in &paths {
			let page = vernier(root.element(path).unwrap(), &ns);
			assert_eq!(
				(page.graphs[0].title.as_str(), &page.graphs[0].traces[..]),
				("", &ids[1..])
			);
		}
	}
}
