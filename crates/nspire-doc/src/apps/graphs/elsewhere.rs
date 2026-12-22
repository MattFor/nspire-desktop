//! The problem has one `f1`: every page that draws it draws its new expression.

use super::attributes::{relabel, shows_values};
use super::{function_ids, objs, set_function};
use crate::Error;
use crate::apps::threed;
use crate::sym::{self, VarKind, Variable};
use crate::xml::{Element, Node, Ns};

fn page(w: &Element) -> Option<Ns> {
	Ns::of(w, "urn:TI.GeoGrapher")
}

/// Gives each Graphs page of the problem `root` that draws the function `var` its expression, and the labels with
/// values the value of `var`. A function with other parameters than the graph's stays as it is on the pages.
pub(crate) fn redefine(root: &mut Element, var: &Variable) -> Result<(), Error> {
	let function = var.kind == VarKind::Function;
	let flat = var.params.as_deref() == Some("x");
	let expr = nspire_math::parse(&var.value).ok().filter(|_| function);
	let values = matches!(var.kind, VarKind::Function | VarKind::Number)
		&& root
			.elements()
			.flat_map(Element::elements)
			.any(|w| page(w).is_some_and(|ns| shows_values(w, &ns)));
	if expr.is_none() && !values {
		return Ok(());
	}
	let vars = if values { sym::read(root) } else { Vec::new() };
	let cards = root.children.iter_mut().filter_map(Node::as_element_mut);
	for w in cards.flat_map(|c| c.children.iter_mut().filter_map(Node::as_element_mut)) {
		let Some(ns) = page(w) else {
			continue;
		};
		if let Some(expr) = &expr {
			if !flat {
				threed::redefine(w, &ns, var)?;
			} else if objs(w, &ns).is_some_and(|all| function_ids(all, &ns, &var.name).is_some()) {
				let stored = nspire_math::edit::Editor::from_node(expr).template_text();
				set_function(w, &ns, &var.name, expr, &stored, &var.value)?;
			}
		}
		relabel(w, &ns, &vars, None);
	}
	Ok(())
}
