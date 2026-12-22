//! A graph's label after a drag.

use super::{
	Element, Error, Node, Ns, child_mut, diffeq, graph_id, invalid, objs_mut, parents, parse_number, ti_number,
};

/// Moves the label of graph `name` by `by` page units: its place, and its offset from the point it hangs from.
pub(super) fn move_label(w: &mut Element, ns: &Ns, name: &str, by: [f64; 2]) -> Result<(), Error> {
	if !by.iter().all(|v| v.is_finite()) {
		return Err(invalid("not a place"));
	}
	let all = objs_mut(w, ns)?;
	let id = diffeq::solution_id(all, ns, name).or_else(|| graph_id(all, ns, name));
	let label = id.and_then(|id| {
		let mut labels = all.children.iter_mut().filter_map(Node::as_element_mut);
		labels.find(|l| ns.is(l, "label") && parents(l, ns).first() == Some(&id))
	});
	let label = label.ok_or_else(|| invalid(format!("no label of {name}")))?;
	shift(label, ns, ["x", "y"], by);
	let mut inside = label.children.iter_mut().filter_map(Node::as_element_mut);
	if let Some(anchor) = inside.find(|a| ns.child(a, "dx").is_some()) {
		shift(anchor, ns, ["dx", "dy"], by);
	}
	Ok(())
}

fn shift(e: &mut Element, ns: &Ns, keys: [&str; 2], by: [f64; 2]) {
	for (key, d) in keys.into_iter().zip(by) {
		if let Some(c) = child_mut(e, ns, key)
			&& let Some(v) = parse_number(&c.text())
		{
			c.set_text(&ti_number(v + d));
		}
	}
}
