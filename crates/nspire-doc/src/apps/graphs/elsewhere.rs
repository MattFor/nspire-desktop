//! The problem has one `f1`: every page that draws it draws its new expression.

use super::{function_ids, objs, set_function};
use crate::Error;
use crate::apps::threed;
use crate::sym::{VarKind, Variable};
use crate::xml::{Element, Node, Ns};

/// Gives each Graphs page of the problem `root` that draws the function `var` its expression. A function with
/// other parameters than the graph's stays as it is on the pages.
pub(crate) fn redefine(root: &mut Element, var: &Variable) -> Result<(), Error> {
	if var.kind != VarKind::Function {
		return Ok(());
	}
	let flat = var.params.as_deref() == Some("x");
	let Ok(expr) = nspire_math::parse(&var.value) else {
		return Ok(());
	};
	let stored = nspire_math::edit::Editor::from_node(&expr).template_text();
	let cards = root.children.iter_mut().filter_map(Node::as_element_mut);
	for w in cards.flat_map(|c| c.children.iter_mut().filter_map(Node::as_element_mut)) {
		let Some(ns) = Ns::of(w, "urn:TI.GeoGrapher") else {
			continue;
		};
		if !flat {
			threed::redefine(w, &ns, var)?;
		} else if objs(w, &ns).is_some_and(|all| function_ids(all, &ns, &var.name).is_some()) {
			set_function(w, &ns, &var.name, &expr, &stored, &var.value)?;
		}
	}
	Ok(())
}
