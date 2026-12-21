//! A new DataQuest page, and the empty experiment of a problem without DataQuest data, as TI 6.3 writes them.

use super::data_world;
use crate::sym::{self, VarKind, Variable};
use crate::xml::{self, Element, Node, Ns};
use crate::{Error, structure};

/// The elements whose text is, or starts with, the stamp of an object.
const STAMPS: [&str; 5] = ["stamp", "baseId", "traceId", "tableinfo", "replay_datasetid"];

/// A new page for the problem `root`. It shows the newest run; a problem without DataQuest data gets the empty
/// experiment.
pub(crate) fn new_page(root: &mut Element) -> Result<Element, Error> {
	let above = last_stamp(root);
	let mut page = template(include_str!("empty-page.xml"), above)?;
	let has_data = root
		.elements()
		.filter(|e| e.name == "controller")
		.flat_map(Element::elements)
		.any(|c| Ns::of(c, "urn:vstController").is_some());
	if !has_data {
		return empty_experiment(root).map(|()| page);
	}
	let world = data_world(root);
	let ids = |r: &super::Run| r.columns.iter().filter_map(|c| c.id).collect::<Vec<u32>>();
	let newest = world.runs.last().map(ids).unwrap_or_default();
	let id = |i: usize| newest.get(i).or(newest.first()).copied().unwrap_or(0).to_string();
	let ns = Ns::of(&page, "urn:TI.vstAppC1W").ok_or_else(|| structure("DataQuest page"))?;
	each(&mut page, &mut |e| {
		match e.local_name() {
			"baseId" => e.set_text(&id(0)),
			"traceId" => e.set_text(&id(1)),
			"table" => {
				let at = ns.find(e, "tableinfo").map_or(0, |(i, _)| i);
				e.children
					.retain(|c| c.as_element().is_none_or(|c| c.local_name() != "tableinfo"));
				let rows = world.runs.iter().flat_map(ids);
				let rows = rows.map(|c| Node::Element(ns.text_element("tableinfo", &format!("{c} 1 65 1 0"))));
				e.children.splice(at..at, rows.collect::<Vec<_>>());
			}
			_ => {}
		};
	});
	Ok(page)
}

/// Puts the empty experiment into the problem `root`: `run1` with the columns `x` and `y`, and their variables.
pub(crate) fn empty_experiment(root: &mut Element) -> Result<(), Error> {
	let data = Node::Element(template(include_str!("empty-experiment.xml"), last_stamp(root))?);
	let mut nodes = root.children.iter_mut().filter_map(Node::as_element_mut);
	if let Some(outer) = nodes.find(|e| e.name == "controller") {
		outer.self_closing = false;
		outer.children.push(data);
	} else {
		let mut outer = Element::new("controller");
		outer.children.push(data);
		let after_sym = root
			.indexed_elements()
			.find(|(_, e)| e.local_name() == "sym")
			.map_or(0, |(i, _)| i + 1);
		root.children.insert(after_sym, Node::Element(outer));
	}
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

/// The highest stamp in use: TI numbers the objects of a problem's DataQuest pages and data together.
fn last_stamp(e: &Element) -> u32 {
	let own = (e.local_name() == "stamp")
		.then(|| e.text().trim().parse().ok())
		.flatten();
	e.elements().map(last_stamp).max().max(own).unwrap_or(0)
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

fn each(e: &mut Element, f: &mut dyn FnMut(&mut Element)) {
	f(e);
	e.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.for_each(|c| each(c, f));
}
