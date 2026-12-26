//! Actions ▸ Attributes: the choices TI's picker has for each kind of graph and object, by the field that keeps
//! each, and what the drawing of a graph takes from them.

use std::collections::HashMap;

use nspire_math::format::{DisplayDigits, DisplaySettings};
use nspire_math::{MathNode, to_linear};

use super::{
	Element, Error, Node, Ns, child_mut, id_of, invalid, object_mut, objs, objs_mut, parents, parse_number, set_text,
	ti_number,
};
use crate::PaneRef;
use crate::apps::AppKind;
use crate::sym::{self, VarKind, Variable};

/// One row of Attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
	/// The field that keeps it.
	pub field: &'static str,
	/// What it is called.
	pub title: &'static str,
	/// Its choices, in the order of the stored numbers from 0.
	pub choices: &'static [&'static str],
	/// The choice in force.
	pub now: usize,
}

/// What a discrete graph is worked out at: TI's rows Step size and Number of points.
pub type Points = (f64, u32);

type Row = (&'static str, &'static str, &'static [&'static str]);

const WEIGHT: Row = ("apth", "Line weight", &["Thin", "Medium", "Thick"]);
const STYLE: Row = ("apst", "Line style", &["Continuous", "Dotted", "Dashed"]);
const LABEL: Row = ("alas", "Label style", &["f", "f(x)", "f(x)=…", "y=f(x)", "y=…"]);
const PARAMETERS: Row = ("alps", "Label parameters", &["Show names", "Show values"]);
const DISCRETE: Row = ("adsc", "Graph", &["Continuous", "Discrete"]);
const DISCRETE_CURVE: Row = (
	"adsp",
	"Graph",
	&["Continuous", "Discrete", "Discrete, points connected"],
);
const CONNECTED_TERMS: Row = ("adct", "Points", &["Not connected", "Connected"]);
const CONNECTED: Row = ("adcn", "Points", &["Not connected", "Connected"]);
const DOT: Row = (
	"adst",
	"Point style",
	&[
		"Circle",
		"Empty circle",
		"Square",
		"Empty square",
		"Cross",
		"Plus",
		"Thin",
		"Large",
		"Empty large",
		"Larger",
		"Empty larger",
		"Largest",
		"Empty largest",
	],
);

/// Digits of its own for a measurement: 0 for those of the settings, else Float n.
const DIGITS: Row = (
	"apre",
	"Display digits",
	&[
		"As in the settings",
		"Float 1",
		"Float 2",
		"Float 3",
		"Float 4",
		"Float 5",
		"Float 6",
		"Float 7",
		"Float 8",
		"Float 9",
		"Float 10",
		"Float 11",
		"Float 12",
	],
);

/// The rows of an object of the kind `class`, in TI's order.
fn rows(class: &str) -> &'static [Row] {
	match class {
		"graph" => &[WEIGHT, STYLE, LABEL, PARAMETERS, DISCRETE],
		"graphp" | "graphpol" => &[WEIGHT, STYLE, PARAMETERS, DISCRETE_CURVE],
		"graphseq" => &[DOT, PARAMETERS, CONNECTED_TERMS, WEIGHT, STYLE],
		"scatter_plot" | "graphphs" => &[DOT, CONNECTED],
		"point" => &[DOT],
		"number" => &[DIGITS],
		_ => &[WEIGHT, STYLE],
	}
}

/// The field of `g` as a choice: a number TI does not have is the first one.
fn choice(g: &Element, ns: &Ns, field: &str, count: usize) -> Option<usize> {
	// Without `cpr` a number has the digits of the settings.
	if field == "apre" && ns.text(g, "cpr").is_none_or(|c| c.trim() != "1") {
		return Some(0);
	}
	let v: usize = ns.text(g, field)?.trim().parse().unwrap_or(0);
	Some(if v < count { v } else { 0 })
}

/// The element with a graph's step and number of points.
fn range(g: &Element, ns: &Ns) -> Option<&'static str> {
	["graph_e", "graphp_e", "graphpol_e"]
		.into_iter()
		.find(|k| ns.child(g, k).is_some())
}

/// The rows of `g`, and the points it has while it is discrete.
pub(crate) fn attributes_of(g: &Element, ns: &Ns) -> (Vec<Attribute>, Option<Points>) {
	let of = rows(g.local_name()).iter().filter_map(|&(field, title, choices)| {
		let now = choice(g, ns, field, choices.len())?;
		Some(Attribute {
			field,
			title,
			choices,
			now,
		})
	});
	let points = range(g, ns).and_then(|k| ns.child(g, k)).and_then(|e| {
		let v = |k| ns.text(e, k).and_then(|t| parse_number(&t));
		Some((v("step")?, v("nmpt")?.max(0.0) as u32))
	});
	(of.collect(), points)
}

/// Sets fields of the object `id`, and the step and number of points of a graph.
pub(crate) fn set_attributes(
	w: &mut Element,
	ns: &Ns,
	id: u32,
	values: &[(&'static str, usize)],
	points: Option<Points>,
) -> Result<(), Error> {
	let g = object_mut(objs_mut(w, ns)?, ns, id).ok_or_else(|| invalid(format!("no object {id}")))?;
	let known = attributes_of(g, ns).0;
	for (field, v) in values {
		if !known.iter().any(|a| a.field == *field && *v < a.choices.len()) {
			return Err(invalid(format!("object {id} has no {field} {v}")));
		}
	}
	for (field, v) in values {
		set_text(g, ns, field, &v.to_string());
		if *field == "adst" {
			set_text(g, ns, "ansy", &v.to_string());
		}
	}
	if let Some((step, count)) = points {
		if !(step > 0.0 && step.is_finite()) || !(1..=MAX_POINTS).contains(&count) {
			return Err(invalid("a step is positive, and a graph has 1 to 10000 points"));
		}
		let e = range(g, ns)
			.and_then(|k| child_mut(g, ns, k))
			.ok_or_else(|| invalid(format!("object {id} has no points")))?;
		set_text(e, ns, "step", &ti_number(step));
		set_text(e, ns, "nmpt", &count.to_string());
	}
	Ok(())
}

/// Attributes of the object `id` of a Graphs or Geometry page.
pub fn attributes(pane: &PaneRef, id: u32) -> Option<(Vec<Attribute>, Option<Points>)> {
	let w = pane.element();
	let ns = AppKind::Graphs.ns(w).ok()?;
	let g = objs(w, &ns)?.elements().find(|e| id_of(e, &ns) == Some(id))?;
	Some(attributes_of(g, &ns))
}

/// The id of the graph `name`: a function, the first name of a parametric graph, a plot or a relation.
pub fn graph_named(pane: &PaneRef, name: &str) -> Option<u32> {
	let w = pane.element();
	let ns = AppKind::Graphs.ns(w).ok()?;
	super::graph_id(objs(w, &ns)?, &ns, name)
}

/// The points of a discrete graph at most.
pub const MAX_POINTS: u32 = 10_000;

/// How a graph is drawn and labelled, apart from its line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
	/// A function's label (`alas`): `f1`, `f1(x)`, `f1(x)=…`, `y=f1(x)` or `y=…`.
	pub label: u8,
	/// The label has the values of the variables in place of their names (`alps`).
	pub values: bool,
	/// 0 a line, 1 dots, 2 dots with lines between them (`adsc`, `adsp`); for a sequence or a scatter plot 0 dots,
	/// 1 dots with lines (`adct`, `adcn`).
	pub points: u8,
	/// The style of the dots (`adst`).
	pub dot: u8,
	/// The step of a discrete graph.
	pub step: f64,
	/// Weight and style of the lines between the dots of a sequence.
	pub line: (u8, u8),
}

impl Default for Look {
	fn default() -> Look {
		Look {
			label: 2,
			values: false,
			points: 0,
			dot: 0,
			step: 0.0,
			line: (0, 0),
		}
	}
}

fn look_of(g: &Element, ns: &Ns) -> Look {
	let (rows, points) = attributes_of(g, ns);
	let at = |fields: &[&str]| rows.iter().find(|a| fields.contains(&a.field)).map(|a| a.now as u8);
	let discrete = at(&["adsc", "adsp", "adct", "adcn"]).unwrap_or(0);
	Look {
		label: at(&["alas"]).unwrap_or(2),
		values: at(&["alps"]) == Some(1),
		points: discrete,
		dot: at(&["adst"]).unwrap_or(0),
		// The step matters to a discrete graph alone.
		step: points.filter(|_| discrete > 0).map_or(0.0, |p| p.0),
		line: match at(&["adct"]) {
			Some(1) => (at(&["apth"]).unwrap_or(0), at(&["apst"]).unwrap_or(0)),
			_ => (0, 0),
		},
	}
}

fn is_graph(e: &Element, ns: &Ns) -> bool {
	const GRAPHS: [&str; 7] = [
		"graph",
		"graphp",
		"graphpol",
		"graph_r",
		"graphseq",
		"graphphs",
		"scatter_plot",
	];
	GRAPHS.iter().any(|k| ns.is(e, k))
}

/// The graphs, by id, with a look that is not the usual one.
pub(super) fn looks_of(objs: &Element, ns: &Ns) -> Vec<(u32, Look)> {
	let graphs = objs.elements().filter(|e| is_graph(e, ns));
	graphs
		.filter_map(|g| Some((id_of(g, ns)?, look_of(g, ns))))
		.filter(|(_, l)| *l != Look::default())
		.collect()
}

/// A label takes no more values once it has this many bytes: a file can name a huge number thousands of times.
const LONGEST_LABEL: usize = 4000;

/// `linear` with the values of the number variables `vars` in place of their names; `own` stays.
pub fn with_values(linear: &str, vars: &[Variable], own: &str) -> String {
	let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
	let mut out = String::new();
	let mut rest = linear;
	while let Some(c) = rest.chars().next() {
		let end = rest.find(|c| !word(c)).unwrap_or(rest.len()).max(c.len_utf8());
		let (name, after) = rest.split_at(end);
		let value = vars.iter().find(|v| {
			v.kind == VarKind::Number
				&& out.len() + v.value.len() <= LONGEST_LABEL
				&& sym::same_name(&v.name, name)
				&& !sym::same_name(own, name)
				&& !after.starts_with('(')
		});
		match value {
			Some(v) if v.value.chars().all(|c| c.is_ascii_digit() || c == '.') => out += &v.value,
			Some(v) => out += &format!("({})", v.value),
			None => out += name,
		}
		rest = after;
	}
	out
}

/// `linear` with its decimal numbers at the page's Display Digits, as TI's labels have them: `0.5313*x^2`.
pub fn with_digits(linear: &str, digits: DisplayDigits) -> String {
	let s = DisplaySettings {
		digits,
		..Default::default()
	};
	let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
	let mut out = String::new();
	let mut rest = linear;
	while let Some(c) = rest.chars().next() {
		let end = rest.find(|c| !word(c)).unwrap_or(rest.len()).max(c.len_utf8());
		let (token, after) = rest.split_at(end);
		let decimal = token.contains('.') && token.chars().all(|c| c.is_ascii_digit() || c == '.');
		match token.parse().ok().filter(|_| decimal) {
			Some(v) => out += &to_linear(&nspire_math::format::format_float(v, &s)),
			None => out += token,
		}
		rest = after;
	}
	out
}

/// `body` as a label shows it: with values in place of names where `look` asks for them. `own` is the graph's own
/// variable.
pub fn label_body(body: &MathNode, own: &str, look: Look, vars: &[Variable]) -> String {
	let linear = to_linear(body);
	if look.values {
		with_values(&linear, vars, own)
	} else {
		linear
	}
}

/// The label of the function `name` with the body `body`.
pub fn function_label(name: &str, body: &MathNode, look: Look, vars: &[Variable]) -> String {
	let body = label_body(body, "x", look, vars);
	match look.label {
		0 => name.to_owned(),
		1 => format!("{name}(x)"),
		3 => format!("y={name}(x)"),
		4 => format!("y={body}"),
		_ => format!("{name}(x)={body}"),
	}
}

/// The label of a parametric or polar graph: `r1(θ)=…`, or both rows in a system template.
pub fn curve_label(names: &[String], var: &str, bodies: &[MathNode], look: Look, vars: &[Variable]) -> String {
	let row = |(n, b): (&String, &MathNode)| format!("{n}({var})={}", label_body(b, var, look, vars));
	let rows: Vec<String> = names.iter().zip(bodies).map(row).collect();
	match rows.as_slice() {
		[one] => one.clone(),
		_ => format!("system({})", rows.join(",")),
	}
}

/// Whether a graph of the page `w` has a label with values.
pub(super) fn shows_values(w: &Element, ns: &Ns) -> bool {
	objs(w, ns).is_some_and(|all| looks_of(all, ns).iter().any(|(_, l)| l.values))
}

/// Writes the labels of the graphs of the page `w` that do not have the usual look, and of the graph `also`.
/// `vars` are the variables of the problem, for the labels with values.
pub(super) fn relabel(w: &mut Element, ns: &Ns, vars: &[Variable], also: Option<u32>) {
	let page = super::read(w, ns);
	let look = |id: Option<u32>| {
		let known = page
			.looks
			.iter()
			.find(|(i, _)| Some(*i) == id)
			.map(|l| l.1)
			.unwrap_or_default();
		let usual = (known.label, known.values) == (2, false);
		id.filter(|_| !usual || id == also).map(|id| (id, known))
	};
	let parse = |t: &String| nspire_math::parse(t).ok();
	let mut texts = HashMap::new();
	for f in &page.functions {
		if let Some(((id, look), body)) = look(f.id).zip(parse(&f.expr)) {
			texts.insert(id, function_label(&f.name, &body, look, vars));
		}
	}
	for c in &page.curves {
		if let Some(((id, look), bodies)) = look(c.id).zip(c.exprs.iter().map(parse).collect::<Option<Vec<_>>>()) {
			texts.insert(id, curve_label(&c.names, &c.var, &bodies, look, vars));
		}
	}
	for s in page.sequences.iter().filter(|s| s.pair.is_none()) {
		if let Some(((id, look), body)) = look(s.id).zip(parse(&s.expr)) {
			texts.insert(id, format!("{}(n)={}", s.name, label_body(&body, "n", look, vars)));
		}
	}
	let Ok(all) = objs_mut(w, ns) else { return };
	for l in all.children.iter_mut().filter_map(Node::as_element_mut) {
		if ns.is(l, "label")
			&& let Some(text) = parents(l, ns).first().and_then(|id| texts.get(id))
		{
			set_text(l, ns, "chrs", &format!("1 1 3 0 0 0 {text}\n"));
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn labels_have_the_digits_of_the_page() {
		let at = |text: &str, digits| with_digits(text, digits);
		let four = DisplayDigits::FloatN(4);
		// TI's label of this function, the page at Float 4.
		assert_eq!(
			at("f2(x)=0.53125*x^2-2.09375*x-0.90625", four),
			"f2(x)=0.5313*x^2-2.094*x-0.9063"
		);
		assert_eq!(at("f1(x)=123456*x+a1.b", four), "f1(x)=123456*x+a1.b");
		assert_eq!(at("y=2.5*x", DisplayDigits::Fix(2)), "y=2.50*x");
	}

	#[test]
	fn values_stand_in_the_place_of_names() {
		let vars = [
			Variable::new("a", VarKind::Number, "2"),
			Variable::new("b", VarKind::Number, "\u{2212}1.5"),
			Variable::new("x", VarKind::Number, "7"),
			Variable::new("l", VarKind::List, "{1,2}"),
		];
		assert_eq!(with_values("a*x+B^2-sin(a)", &vars, "x"), "2*x+(\u{2212}1.5)^2-sin(2)");
		assert_eq!(with_values("a(x)+l+ab+2a", &vars, "x"), "a(x)+l+ab+2a");
		let huge = [Variable::new("h", VarKind::Number, &"9".repeat(3000))];
		assert!(with_values(&"h+".repeat(1000), &huge, "x").len() < 2 * LONGEST_LABEL);
	}
}
