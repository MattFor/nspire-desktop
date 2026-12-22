//! Pin of the page and of a graph.

use super::{
	Element, Error, Ns, child_mut, diffeq, graph_id, id_of, invalid, object_mut, objs, objs_mut, parse_number, set_text,
};
use crate::PaneRef;
use crate::apps::AppKind;

/// The views of a page in `bkgp`, each pinned by itself.
pub(crate) const GRAPHS: u32 = 1;
pub(crate) const PLANE: u32 = 2;

fn views(fig: &Element, ns: &Ns) -> u32 {
	let v = ns.text(fig, "bkgp").and_then(|t| parse_number(&t));
	v.map_or(0, |v| v as u32)
}

/// Whether the view `view` of the page is pinned.
pub(crate) fn page_pinned(fig: &Element, ns: &Ns, view: u32) -> bool {
	views(fig, ns) & view != 0
}

/// Pins the view `view` of the page, or lets it go; the other view stays as it is.
pub(crate) fn pin_page(w: &mut Element, ns: &Ns, view: u32, on: bool) -> Result<(), Error> {
	let fig = child_mut(w, ns, "fig").ok_or_else(|| invalid("no figure"))?;
	let rest = views(fig, ns) & !view;
	set_text(fig, ns, "bkgp", &(rest | if on { view } else { 0 }).to_string());
	Ok(())
}

/// Pins object `id`, or lets it go.
pub(crate) fn pin_object(w: &mut Element, ns: &Ns, id: u32, on: bool) -> Result<(), Error> {
	let e = object_mut(objs_mut(w, ns)?, ns, id).ok_or_else(|| invalid(format!("no object {id}")))?;
	if ns.find(e, "pin").is_none() {
		return Err(invalid(format!("object {id} cannot be pinned")));
	}
	set_text(e, ns, "pin", if on { "1" } else { "0" });
	Ok(())
}

fn id(all: &Element, ns: &Ns, name: &str) -> Option<u32> {
	diffeq::solution_id(all, ns, name).or_else(|| graph_id(all, ns, name))
}

pub(super) fn pin(w: &mut Element, ns: &Ns, name: Option<&str>, on: bool) -> Result<(), Error> {
	let Some(name) = name else {
		return pin_page(w, ns, GRAPHS, on);
	};
	let id = objs(w, ns).and_then(|all| id(all, ns, name));
	pin_object(w, ns, id.ok_or_else(|| invalid(format!("no graph {name}")))?, on)
}

/// Whether the graph `name` is pinned, or without a name the graphs' window.
pub fn graph_pinned(pane: &PaneRef, name: Option<&str>) -> bool {
	let w = pane.element();
	let Ok(ns) = AppKind::Graphs.ns(w) else { return false };
	let Some(name) = name else {
		return ns.child(w, "fig").is_some_and(|f| page_pinned(f, &ns, GRAPHS));
	};
	objs(w, &ns).is_some_and(|all| {
		let id = id(all, &ns, name);
		let graph = all.elements().find(|e| id.is_some() && id_of(e, &ns) == id);
		graph.is_some_and(|g| ns.text(g, "pin").is_some_and(|p| p.trim() == "1"))
	})
}
