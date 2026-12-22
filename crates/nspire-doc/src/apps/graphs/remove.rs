//! Delete on one graph, or on one result of the Analyze Graph menu.

use super::{
	DiffEq, DiffEqSettings, Element, Error, Graphs, Ns, diffeq, equation, graph_id, id_of, invalid, objs, objs_mut,
	parents, read, sym,
};
use std::collections::HashSet;

/// `ids` with everything built on them; what comes later in the file is built on what comes before.
fn with_built_on(all: &Element, ns: &Ns, ids: &[u32]) -> HashSet<u32> {
	let mut gone: HashSet<u32> = ids.iter().copied().collect();
	for e in all.elements() {
		if parents(e, ns).iter().any(|p| gone.contains(p)) {
			gone.extend(id_of(e, ns));
		}
	}
	gone
}

/// `gone` with the objects of a kind in `kinds` that only served what goes: a graph's expressions, a number's points.
fn with_unused(all: &Element, ns: &Ns, mut gone: HashSet<u32>, kinds: &[&str]) -> HashSet<u32> {
	let of: Vec<(u32, Vec<u32>, bool)> = all
		.elements()
		.filter_map(|e| Some((id_of(e, ns)?, parents(e, ns), kinds.iter().any(|k| ns.is(e, k)))))
		.collect();
	loop {
		let needed: HashSet<u32> = of
			.iter()
			.filter(|(id, ..)| gone.contains(id))
			.flat_map(|(_, par, _)| par.iter().copied())
			.collect();
		let kept: HashSet<u32> = of
			.iter()
			.filter(|(id, ..)| !gone.contains(id))
			.flat_map(|(_, par, _)| par.iter().copied())
			.collect();
		let more: Vec<u32> = of
			.iter()
			.filter(|(id, _, kind)| *kind && needed.contains(id) && !kept.contains(id) && !gone.contains(id))
			.map(|o| o.0)
			.collect();
		if more.is_empty() {
			return gone;
		}
		gone.extend(more);
	}
}

fn remove(all: &mut Element, ns: &Ns, gone: &HashSet<u32>) {
	all.children.retain(|c| {
		!c.as_element()
			.and_then(|e| id_of(e, ns))
			.is_some_and(|id| gone.contains(&id))
	});
}

/// The variables graph `name` of `page` draws; none for an equation graph or a solution curve.
pub(super) fn variables(page: &Graphs, name: &str) -> Vec<String> {
	let same = |n: &String| sym::same_name(n, name);
	let mut names: Vec<String> = Vec::new();
	names.extend(page.functions.iter().map(|f| f.name.clone()).filter(same));
	names.extend(
		page.curves
			.iter()
			.find(|c| c.names.iter().any(same))
			.into_iter()
			.flat_map(|c| c.names.clone()),
	);
	names.extend(
		page.relations
			.iter()
			.map(|r| r.name.clone())
			.filter(|n| same(n) && !equation::is_equation(n)),
	);
	if page.sequences.iter().any(|s| s.pair.is_none() && same(&s.name)) {
		names.extend([format!("{name}.initialterms"), name.to_owned()]);
	}
	names
}

/// Takes graph `name` off the page with its label and what is built on it. Its variables go too, unless another page
/// draws them; a solution curve takes its whole system.
pub(super) fn remove_graph(root: &mut Element, path: [usize; 2], ns: &Ns, name: &str) -> Result<(), Error> {
	let w = root.element_mut(&path).ok_or_else(|| super::structure("pane"))?;
	let all = objs(w, ns).ok_or_else(|| super::structure("Graphs page without objects"))?;
	if diffeq::solution_id(all, ns, name).is_some() {
		let none = DiffEq {
			name: String::new(),
			equations: Vec::new(),
			settings: DiffEqSettings::default(),
			starts: Vec::new(),
			solutions: Vec::new(),
		};
		return diffeq::set_diff_eq(root, path, ns, none);
	}
	let id = graph_id(all, ns, name).ok_or_else(|| invalid(format!("no graph {name}")))?;
	let gone = with_unused(
		all,
		ns,
		with_built_on(all, ns, &[id]),
		&["expression", "systexpression", "point"],
	);
	let names = variables(&read(w, ns), name);
	remove(objs_mut(w, ns)?, ns, &gone);
	let elsewhere = root
		.elements()
		.flat_map(|card| card.elements())
		.filter_map(|w| Some((w, Ns::of(w, "urn:TI.GeoGrapher")?)))
		.any(|(w, ns)| objs(w, &ns).is_some_and(|all| graph_id(all, &ns, name).is_some()));
	if !elsewhere {
		for n in names {
			sym::remove(root, &n);
		}
	}
	Ok(())
}

/// Takes a result of Analyze Graph off the page: its object `id`, its texts and the points only it uses.
pub(super) fn remove_result(w: &mut Element, ns: &Ns, id: u32) -> Result<(), Error> {
	let page = read(w, ns);
	let results = (page.points.iter().map(|p| p.id))
		.chain(page.measures.iter().map(|m| m.id))
		.chain(page.conics.iter().map(|c| c.id));
	if id == 0 || !results.into_iter().any(|r| r == id) {
		return Err(invalid(format!("no result {id}")));
	}
	let all = objs_mut(w, ns)?;
	let gone = with_unused(all, ns, with_built_on(all, ns, &[id]), &["point"]);
	remove(all, ns, &gone);
	Ok(())
}
