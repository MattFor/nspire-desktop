//! The equations of Graph Entry/Edit ▸ Equation Templates: `e1`, a `graph_c` over the axes with its label. TI keeps
//! no variable for them.

use super::{
	COLOURS, Error, LabelObject, Ns, Page, Variable, Window, append, by_parent, check_text, fields, free_ids, id_of,
	invalid, is_relation, object, object_mut, objs_mut, parents, read, set_text, structure, sym, ti_number,
};
use crate::xml::Element;
use nspire_math::{BinaryOp, MathNode};

/// Whether `name` is an equation's, `e1` to `e99`.
pub(super) fn is_equation(name: &str) -> bool {
	let number = name.strip_prefix(['e', 'E']).and_then(|n| n.parse::<u32>().ok());
	number.is_some_and(|n| (1..=99).contains(&n))
}

/// Defines equation `name`: a new graph in the next colour, or a new relation for an existing one. `form` is TI's
/// name for the template with its coefficients.
pub(super) fn set_equation(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	name: &str,
	relation: &MathNode,
	form: &str,
) -> Result<(), Error> {
	if !is_equation(name) {
		return Err(invalid(format!("{name:?} is not an equation's name")));
	}
	let variables: Vec<Variable> = sym::read(root);
	let equation = matches!(relation, MathNode::Binary { op: BinaryOp::Eq, .. });
	if !equation || !is_relation(relation, &variables) {
		return Err(invalid("Invalid Input"));
	}
	let typed = nspire_math::to_linear(relation);
	check_text(&typed)?;
	check_text(form)?;
	let label = format!(
		"1 1 3 0 0 0 {}\n",
		nspire_math::to_linear(&relation_label(name, relation))
	);
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let g = read(w, ns);
	let win = g.window.unwrap_or(Window::STANDARD);
	let objs = objs_mut(w, ns)?;
	if let Some(r) = g.relations.iter().find(|r| sym::same_name(&r.name, name)) {
		let gid = r.id.ok_or_else(|| structure("graph_c"))?;
		let hung = by_parent(objs, ns, "label").get(&gid).and_then(|l| id_of(l, ns));
		let graph = object_mut(objs, ns, gid).ok_or_else(|| structure("graph_c"))?;
		let body = parents(graph, ns).get(1).copied().ok_or_else(|| structure("graph_c"))?;
		set_text(graph, ns, "expr", &typed);
		set_text(graph, ns, "cful", form);
		let e = object_mut(objs, ns, body).ok_or_else(|| structure("equation"))?;
		set_text(e, ns, "expr", &typed);
		set_text(e, ns, "relv", &typed);
		if let Some(l) = hung.and_then(|l| object_mut(objs, ns, l)) {
			set_text(l, ns, "chrs", &label);
		}
		return Ok(());
	}
	let p = ns.prefix();
	let colour = COLOURS[g.relations.len() % COLOURS.len()].1;
	let c = colour.to_string();
	let eid = free_ids(objs, ns, 3)?;
	let expression = format!("<{p}:r_expr></{p}:r_expr>")
		+ &fields(
			p,
			&[
				("expr", &typed),
				("prms", ""),
				("xtpe", "4"),
				("acol", &c),
				("relv", &typed),
				("lbl", ""),
				("stat", "73744"),
			],
		);
	let graph = format!("<{p}:par>1 {eid} </{p}:par><{p}:graph_ec>")
		+ &fields(p, &[("step", &ti_number(std::f64::consts::PI / 24.0)), ("nmpt", "49")])
		+ &format!("</{p}:graph_ec>")
		+ &fields(
			p,
			&[
				("clab", name),
				("cful", form),
				("lbpf", "1"),
				("cnct", "0"),
				("expr", &typed),
				("pref", ""),
				("type", "0"),
				("alco", &c),
				("afco", "0"),
				("apst", "0"),
				("apth", "0"),
				("asho", "1"),
				("alas", "0"),
				("adsc", "0"),
				("alps", "0"),
				("lbl", ""),
				("stat", "0"),
			],
		);
	// Right of centre under the x axis, one row lower for each relation before it; TI places it again on open.
	let [x, y] = Page::new(g.window, g.surface).to_page([win.xmin + 0.65 * (win.xmax - win.xmin), 0.0]);
	let text = label.trim_start_matches("1 1 3 0 0 0 ").trim_end();
	let label = LabelObject {
		id: eid + 2,
		on: eid + 1,
		constructor: (
			"lbl_gc",
			&[("t", "0"), ("dx", "0"), ("dy", "0"), ("pset", "0"), ("eqnm", "1")],
		),
		text,
		at: [x, y - 3.0 * g.relations.len() as f64],
		size: [text.chars().count() as f64 * 0.661, 2.918_238_993_710_7],
		colour,
		stat: "0",
	};
	let body = object(p, "expression", eid, &expression) + &object(p, "graph_c", eid + 1, &graph) + &label.xml(p);
	append(objs, ns, &body)
}

/// What the label of the relation or equation `name` shows for `typed`.
pub fn relation_label(name: &str, typed: &MathNode) -> MathNode {
	if is_equation(name) {
		without_zeros(typed)
	} else {
		typed.clone()
	}
}

/// `e` with `a−0` and `a+0` as `a`: TI's label of an equation around the origin.
fn without_zeros(e: &MathNode) -> MathNode {
	let zero = |n: &MathNode| nspire_math::to_linear(n) == "0";
	match e {
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Sub,
			lhs,
			rhs,
		} if zero(rhs) => without_zeros(lhs),
		MathNode::Binary { op, lhs, rhs } => MathNode::Binary {
			op: *op,
			lhs: Box::new(without_zeros(lhs)),
			rhs: Box::new(without_zeros(rhs)),
		},
		other => other.clone(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn labels_leave_zeros_out() {
		let label = |t: &str| nspire_math::to_linear(&without_zeros(&nspire_math::parse(t).expect("parses")));
		assert_eq!(label("(x-0)^2/2^2-(y-0)^2/1^2=1"), "x^2/2^2-y^2/1^2=1");
		assert_eq!(label("y=2*x+3"), "y=2*x+3");
		assert!(is_equation("e12") && !is_equation("e0") && !is_equation("rel1"));
	}
}
