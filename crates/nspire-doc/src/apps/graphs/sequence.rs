//! Sequences `u1(n)=…` of a Graphs page: an `expression` in `n`, the `graphseq` over the axes, its `label` and the
//! `point` of its first term. The problem holds the body as the function `u1` and the first terms as the list
//! `u1.initialterms`.

use super::{
	COLOURS, Error, LabelObject, Ns, Page, Variable, append, attribute, by_parent, check_text, child_mut, fields,
	free_ids, id_of, invalid, object, object_mut, objs_mut, parents, parse_number, read, set_child_text,
	set_sym_colour, set_text, stored_bodies, structure, sym, ti_number,
};
use crate::xml::Element;
use nspire_math::MathNode;
use nspire_plot::Window;

/// `f` bit of a sequence's variable.
const FLAG_SEQUENCE: u32 = 524_288;

/// nmin, nmax and nstep of a new sequence.
pub const SEQUENCE_RANGE: [i64; 3] = [1, 99, 1];

/// A sequence `u1(n)` and its plot, a dot per term.
#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
	/// `u1`.
	pub name: String,
	/// The body in `n`, as typed.
	pub expr: String,
	/// The first terms, as typed.
	pub initial: Vec<String>,
	/// nmin, nmax and nstep.
	pub range: [i64; 3],
	/// The colour as TI stores it (`alco`).
	pub colour: u32,
	/// Whether the plot is drawn.
	pub visible: bool,
	/// Line weight and style, as [`super::Function`].
	pub weight: u8,
	/// Line style.
	pub style: u8,
	/// The `graphseq` object's id.
	pub id: Option<u32>,
	/// Where its label hangs: `[n, dx, dy]`, the term and the offset in page units from its dot.
	pub label: Option<[f64; 3]>,
	/// Custom, `p1`: the sequences its dots take x and y from; it has no body of its own.
	pub pair: Option<[String; 2]>,
}

pub(super) fn sequences_of(objs: &Element, ns: &Ns) -> Vec<Sequence> {
	let labels = by_parent(objs, ns, "label");
	objs.elements()
		.filter(|g| ns.is(g, "graphseq") || ns.is(g, "graphphs"))
		.filter_map(|g| {
			let text = |k: &str| ns.text(g, k).map(|t| t.trim().to_owned());
			let custom = ns.is(g, "graphphs");
			let e = ns.child(g, if custom { "graphphs_e" } else { "graphseq_e" })?;
			let whole = |k: &str| {
				let v = ns.text(e, k).and_then(|t| parse_number(&t))?;
				(v.fract() == 0.0 && v.abs() < 1e15).then_some(v as i64)
			};
			let initial = ns.text(e, "inis").unwrap_or_default();
			let label = id_of(g, ns).and_then(|id| labels.get(&id)).and_then(|l| {
				let at = ns.child(l, if custom { "lbl_gphs" } else { "lbl_gseq" })?;
				let v = |k| ns.text(at, k).and_then(|t| parse_number(&t));
				Some([v("n")?, v("dx")?, v("dy")?])
			});
			let expr = || text("orgs").filter(|t| !t.is_empty()).or_else(|| text("exp1"));
			Some(Sequence {
				name: text(if custom { "pnam" } else { "pre1" })?,
				expr: if custom { String::new() } else { expr()? },
				pair: if custom {
					Some([text("pre1")?, text("pre2")?])
				} else {
					None
				},
				initial: split_terms(&initial),
				range: [whole("nmin")?, whole("nmax")?, whole("step")?],
				colour: text("alco").and_then(|c| c.parse().ok()).unwrap_or(COLOURS[0].1),
				visible: text("asho").is_none_or(|v| v != "0"),
				weight: attribute(g, ns, "apth"),
				style: attribute(g, ns, "apst"),
				id: id_of(g, ns),
				label,
			})
		})
		.collect()
}

/// `1,{2,3}` at its outer commas.
fn split_terms(text: &str) -> Vec<String> {
	match nspire_math::parse(&format!("{{{text}}}")) {
		Ok(MathNode::List(items)) => items.iter().map(nspire_math::to_linear).collect(),
		_ => Vec::new(),
	}
}

/// A sequence as [`super::GraphsEdit::SetSequence`] gives it.
pub(super) struct Typed<'a> {
	pub name: &'a str,
	pub expr: MathNode,
	pub initial: Vec<MathNode>,
	pub range: [i64; 3],
}

/// `name` is `letter` and a slot from 1 to 99.
fn check_name(name: &str, letter: char) -> Result<(), Error> {
	let slot = name
		.to_lowercase()
		.strip_prefix(letter)
		.and_then(|n| n.parse::<u32>().ok());
	match slot.filter(|n| (1..=99).contains(n)) {
		Some(_) => Ok(()),
		None => Err(invalid(format!("{name:?} is not a sequence name"))),
	}
}

fn check_terms([first, last, step]: [i64; 3]) -> Result<(), Error> {
	if first > last || step < 1 || [first, last, step].iter().any(|v| v.abs() > 1_000_000_000) {
		return Err(invalid("Invalid value(s)."));
	}
	Ok(())
}

/// Defines Custom plot `name`: a dot per n at a term of each sequence in `pair`. TI keeps no variable for it.
pub(super) fn set_custom(
	w: &mut Element,
	ns: &Ns,
	name: &str,
	pair: &[String; 2],
	range: [i64; 3],
) -> Result<(), Error> {
	check_name(name, 'p')?;
	pair.iter().try_for_each(|u| check_name(u, 'u'))?;
	check_terms(range)?;
	let g = read(w, ns);
	let p = ns.prefix();
	let [x, y] = pair;
	let [first, last, step] = range;
	let numbers = [
		("step", step.to_string()),
		("nmpt", ((last - first) / step + 2).to_string()),
		("nmin", ti_number(first as f64)),
		("nmax", ti_number(last as f64)),
	];
	let shown = format!("{name}:({x}(n),{y}(n))");
	let objs = objs_mut(w, ns)?;
	if let Some(s) = g.sequences.iter().find(|s| sym::same_name(&s.name, name)) {
		let gid = s.id.ok_or_else(|| structure("graphphs"))?;
		let system = object_mut(objs, ns, gid).and_then(|g| parents(g, ns).get(1).copied());
		let bodies = system
			.and_then(|s| object_mut(objs, ns, s))
			.map(|s| parents(s, ns))
			.unwrap_or_default();
		for (id, u) in bodies.iter().zip(pair) {
			if let Some(e) = object_mut(objs, ns, *id) {
				set_text(e, ns, "expr", &format!("{u}(n)"));
				set_text(e, ns, "relv", &format!("{u}(n)"));
				set_text(e, ns, "lbl", u);
			}
		}
		let hung = by_parent(objs, ns, "label").get(&gid).and_then(|l| id_of(l, ns));
		let graph = object_mut(objs, ns, gid).ok_or_else(|| structure("graphphs"))?;
		set_text(graph, ns, "pre1", x);
		set_text(graph, ns, "pre2", y);
		if let Some(e) = child_mut(graph, ns, "graphphs_e") {
			for (k, v) in &numbers {
				set_text(e, ns, k, v);
			}
		}
		if let Some(l) = hung.and_then(|l| object_mut(objs, ns, l)) {
			set_text(l, ns, "chrs", &format!("1 1 3 0 0 0 {shown}\n"));
		}
		return Ok(());
	}
	let colour = COLOURS[g.sequences.iter().filter(|s| s.pair.is_some()).count() % COLOURS.len()].1;
	let id = free_ids(objs, ns, 5)?;
	let mut body = String::new();
	for (i, u) in pair.iter().enumerate() {
		let term = format!("{u}(n)");
		body += &object(
			p,
			"expression",
			id + i as u32,
			&(format!("<{p}:r_expr></{p}:r_expr>")
				+ &fields(
					p,
					&[
						("expr", &term),
						("prms", "n"),
						("xtpe", "1"),
						("acol", "65536"),
						("relv", &term),
						("lbl", u),
						("stat", "73744"),
					],
				)),
		);
	}
	body += &object(
		p,
		"systexpression",
		id + 2,
		&(format!("<{p}:par>{} {} </{p}:par><{p}:r_systexpr></{p}:r_systexpr>", id, id + 1)
			+ &fields(p, &[("lbl", name), ("stat", "16")])),
	);
	let numbers: Vec<(&str, &str)> = numbers.iter().map(|(k, v)| (*k, v.as_str())).collect();
	body += &object(
		p,
		"graphphs",
		id + 3,
		&(format!(
			"<{p}:par>1 {} </{p}:par><{p}:graphphs_e>{}</{p}:graphphs_e>",
			id + 2,
			fields(p, &numbers)
		) + &fields(
			p,
			&[
				("pre1", x),
				("pre2", y),
				("pvar", "n"),
				("pnam", name),
				("alco", &colour.to_string()),
				("apst", "0"),
				("apth", "0"),
				("asho", "1"),
				("adst", "0"),
				("ansy", "0"),
				("adcn", "0"),
				("asqm", "3"),
				("lbl", ""),
				("stat", "0"),
			],
		)),
	);
	// TI leaves the label at 0,0 until it has worked the first dot out.
	body += &LabelObject {
		id: id + 4,
		on: id + 3,
		constructor: ("lbl_gphs", &[("n", &ti_number(first as f64)), ("dx", "0"), ("dy", "0")]),
		text: &shown,
		at: [0.0; 2],
		size: [shown.chars().count() as f64 * 0.661, 2.415_094_339_622_6],
		colour,
		stat: "16",
	}
	.xml(p);
	append(objs, ns, &body)?;
	let tool = child_mut(w, ns, "fig")
		.and_then(|f| child_mut(f, ns, "tool"))
		.and_then(|t| child_mut(t, ns, "ToolCustomGrapher"));
	if let Some(tool) = tool {
		let history = format!("{}*{name}*", ns.text(tool, "phhs").unwrap_or_default());
		set_child_text(tool, ns, "phhs", &history, &["vis"]);
	}
	Ok(())
}

/// Defines a sequence: a new plot in the next colour, or new bodies for an existing one; its variables follow.
pub(super) fn set_sequence(root: &mut Element, path: [usize; 2], ns: &Ns, typed: Typed) -> Result<(), Error> {
	let Typed {
		name,
		expr,
		initial,
		range: [first, last, step],
	} = typed;
	check_name(name, 'u')?;
	check_terms([first, last, step])?;
	let linear = nspire_math::to_linear(&expr);
	let stored = stored_bodies(vec![expr])?.remove(0).1;
	let terms: Vec<String> = initial.iter().map(nspire_math::to_linear).collect();
	let terms = terms.join(",");
	check_text(&terms)?;
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let g = read(w, ns);
	let numbers = [
		("step", step.to_string()),
		("nmpt", ((last - first) / step + 2).to_string()),
		("nmin", ti_number(first as f64)),
		("nmax", ti_number(last as f64)),
		("nini", initial.len().to_string()),
		("inis", terms.clone()),
		("iniv", initial_marks(&initial, first, g.window)),
	];
	let label = format!("{name}(n)={linear}");
	let page = Page::new(g.window, g.surface);
	let values: Vec<f64> = (0..initial.len()).map(|i| first_term(&initial[i..])).collect();
	let at = page.to_page([first as f64, values.first().copied().unwrap_or(0.0)]);
	// A green point on each initial term.
	let points = |gid: u32, id: u32| -> String {
		let term = |(i, v): (usize, &f64)| {
			let n = first + i as i64;
			let at = page.to_page([n as f64, *v]);
			object(
				ns.prefix(),
				"point",
				id + i as u32,
				&term_point(ns.prefix(), gid, n, *v, at, g.window),
			)
		};
		values.iter().enumerate().map(term).collect()
	};
	let (name, sym_colour) = match g.sequences.iter().find(|s| sym::same_name(&s.name, name)) {
		Some(s) => {
			let gid = s.id.ok_or_else(|| structure("graphseq"))?;
			let objs = objs_mut(w, ns)?;
			let built_on = object_mut(objs, ns, gid).map(|g| parents(g, ns)).unwrap_or_default();
			let hung = by_parent(objs, ns, "label").get(&gid).and_then(|l| id_of(l, ns));
			if let Some(e) = built_on.get(1).and_then(|e| object_mut(objs, ns, *e)) {
				set_text(e, ns, "expr", &stored);
				set_text(e, ns, "relv", &stored);
			}
			let graph = object_mut(objs, ns, gid).ok_or_else(|| structure("graphseq"))?;
			set_text(graph, ns, "exp1", &stored);
			set_text(graph, ns, "orgs", &stored);
			if let Some(e) = child_mut(graph, ns, "graphseq_e") {
				for (k, v) in &numbers {
					set_text(e, ns, k, v);
				}
			}
			if let Some(l) = hung.and_then(|l| object_mut(objs, ns, l)) {
				set_text(l, ns, "chrs", &format!("1 1 3 0 0 0 {label}\n"));
			}
			// The points come and go with the initial terms.
			let on = |e: &Element| ns.child(e, "pton_gseq_it").is_some() && parents(e, ns).contains(&gid);
			objs.children.retain(|c| !c.as_element().is_some_and(on));
			if !values.is_empty() {
				let id = free_ids(objs, ns, values.len() as u32)?;
				append(objs, ns, &points(gid, id))?;
			}
			let rgb = COLOURS.iter().find(|c| c.1 == s.colour).map_or(s.colour, |c| c.0);
			(s.name.clone(), rgb)
		}
		None => {
			let (sym_colour, colour) = COLOURS[g.sequences.iter().filter(|s| s.pair.is_none()).count() % COLOURS.len()];
			let objs = objs_mut(w, ns)?;
			let eid = free_ids(objs, ns, 3 + values.len() as u32)?;
			let mut body = new_objects(ns.prefix(), eid, colour, (name, &stored), &numbers, (&label, at));
			body += &points(eid + 1, eid + 3);
			append(objs, ns, &body)?;
			let tool = child_mut(w, ns, "fig")
				.and_then(|f| child_mut(f, ns, "tool"))
				.and_then(|t| child_mut(t, ns, "ToolSequenceGrapher"));
			if let Some(tool) = tool {
				let history = format!("{}*{name}*", ns.text(tool, "sqhs").unwrap_or_default());
				set_child_text(tool, ns, "sqhs", &history, &["vis"]);
			}
			(name.to_owned(), sym_colour)
		}
	};
	let mut v = Variable::new(&name, sym::VarKind::Function, &linear);
	v.params = Some("n".into());
	v.flags = FLAG_SEQUENCE;
	sym::set(root, &v)?;
	set_sym_colour(root, &name, sym_colour);
	let lag = ti_number(lowest_offset(&linear, &name) as f64);
	sym::set_extra(root, &name, &format!("1,{lag},0,{stored}"));
	let mut v = Variable::new(
		&format!("{name}.initialterms"),
		sym::VarKind::List,
		&format!("{{{terms}}}"),
	);
	v.flags = sym::FLAG_HIDDEN;
	sym::set(root, &v)
}

/// The first initial term as a number; 0 for one only the problem's variables give.
fn first_term(initial: &[MathNode]) -> f64 {
	let compiled = initial.first().and_then(|t| {
		nspire_math::eval::compile(
			t,
			"n",
			&nspire_math::eval::NoEnvironment,
			nspire_math::format::AngleMode::Radian,
		)
		.ok()
	});
	compiled.map(|f| f.eval(0.0)).filter(|v| v.is_finite()).unwrap_or(0.0)
}

pub(super) fn outside(window: Option<Window>, [x, y]: [f64; 2]) -> bool {
	window.is_some_and(|w| !(w.xmin..=w.xmax).contains(&x) || !(w.ymin..=w.ymax).contains(&y))
}

/// `iniv`: per initial term its number and whether its dot is outside `[xmin, xmax, ymin, ymax]`.
fn initial_marks(initial: &[MathNode], first: i64, window: Option<Window>) -> String {
	let marks: Vec<String> = (0..initial.len())
		.map(|i| {
			let at = [(first + i as i64) as f64, first_term(&initial[i..])];
			format!("{}\u{f000}+{}", i + 1, u8::from(outside(window, at)))
		})
		.collect();
	marks.join(",")
}

/// The lowest k of the `name(n+k)` in the linear text `body`; 0 without one.
fn lowest_offset(body: &str, name: &str) -> i64 {
	let body = body.to_lowercase().replace('\u{2212}', "-");
	let call = format!("{}(n", name.to_lowercase());
	body.match_indices(&call)
		.filter_map(|(at, _)| body[at + call.len()..].split(')').next()?.trim().parse::<i64>().ok())
		.fold(0, i64::min)
}

/// The expression, graph and label of a new sequence from id `eid` on. `label`: its text and its place in page units.
fn new_objects(
	p: &str,
	eid: u32,
	colour: u32,
	(name, stored): (&str, &str),
	numbers: &[(&str, String)],
	(label, at): (&str, [f64; 2]),
) -> String {
	let c = colour.to_string();
	let expression = format!("<{p}:r_expr></{p}:r_expr>")
		+ &fields(
			p,
			&[
				("expr", stored),
				("prms", "n"),
				("xtpe", "1"),
				("acol", &c),
				("relv", stored),
				("lbl", name),
				("stat", "8208"),
			],
		);
	let numbers: Vec<(&str, &str)> = numbers.iter().map(|(k, v)| (*k, v.as_str())).collect();
	let number = |k: &str| numbers.iter().find(|f| f.0 == k).map_or("", |f| f.1);
	let (gid, n) = (eid + 1, number("nmin"));
	let outside = number("iniv").split(',').next().is_some_and(|m| m.ends_with("+1"));
	let graph = format!(
		"<{p}:par>1 {eid} </{p}:par><{p}:graphseq_e>{}</{p}:graphseq_e>",
		fields(p, &numbers),
	) + &fields(
		p,
		&[
			("exp1", stored),
			("pre1", name),
			("pvar", "n"),
			("alco", &c),
			("apst", "0"),
			("apth", "0"),
			("asho", "1"),
			("adst", "0"),
			("ansy", "0"),
			("adct", "0"),
			("adcw", "1"),
			("asqm", "1"),
			("npvl", "0"),
			("orgs", stored),
			("alps", "0"),
			("lbl", &format!("{name}.initialterms")),
			("stat", "8192"),
		],
	);
	let label = LabelObject {
		id: eid + 2,
		on: gid,
		constructor: ("lbl_gseq", &[("n", n), ("dx", "0"), ("dy", "0")]),
		text: label,
		at,
		size: [label.chars().count() as f64 * 0.661, 2.213_836_477_987_4],
		colour,
		stat: if outside { "16" } else { "0" },
	};
	object(p, "expression", eid, &expression) + &object(p, "graphseq", gid, &graph) + &label.xml(p)
}

/// The green point on the first term, at `at` in page units.
fn term_point(p: &str, gid: u32, n: i64, value: f64, at: [f64; 2], window: Option<Window>) -> String {
	let index = ti_number(n as f64);
	let free = if outside(window, [n as f64, value]) { "0" } else { "2" };
	format!(
		"<{p}:par>{gid} </{p}:par><{p}:pton_gseq_it>{}</{p}:pton_gseq_it>",
		fields(
			p,
			&[
				("n", &index),
				("xit", &index),
				("yit", &ti_number(value)),
				("dof", free),
				("iniv", "*"),
			]
		)
	) + &fields(
		p,
		&[
			("x", &ti_number(at[0])),
			("y", &ti_number(at[1])),
			("acol", "98304"),
			("adst", "7"),
			("ansy", "7"),
			("asho", "1"),
			("aloc", "0"),
			("lbl", ""),
			("stat", "0"),
		],
	)
}
