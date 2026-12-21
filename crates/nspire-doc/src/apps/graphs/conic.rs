//! What Analyze Conics put on a Graphs page: points, lines and numbers of a conic. TI keeps how each is made
//! (`conic_foci` on the graph), not only where it is, so they follow their graph.

use super::{
	Error, Ns, Page, append, by_id, coordinate_text, coordinates_xml, fields, free_ids, graph_id, id_of, invalid,
	object, objs_mut, parents, parse_number, ti_number,
};
use crate::xml::Element;
use std::collections::HashMap;

/// The items of Analyze Conics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConicPart {
	/// Center.
	Center,
	/// Vertices.
	Vertices,
	/// Foci.
	Foci,
	/// Axes of Symmetry.
	Axes,
	/// Directrix.
	Directrix,
	/// Asymptotes.
	Asymptotes,
	/// Radius.
	Radius,
	/// Eccentricity.
	Eccentricity,
	/// Latus Rectum.
	LatusRectum,
}

/// Each item with TI's name for how it is made.
const PARTS: [(ConicPart, &str); 9] = [
	(ConicPart::Center, "conic_ctr"),
	(ConicPart::Vertices, "conic_vertices"),
	(ConicPart::Foci, "conic_foci"),
	(ConicPart::Axes, "conic_saxes"),
	(ConicPart::Directrix, "conic_directx"),
	(ConicPart::Asymptotes, "conic_asympt"),
	(ConicPart::Radius, "conic_srad"),
	(ConicPart::Eccentricity, "conic_ecc"),
	(ConicPart::LatusRectum, "conic_latusr"),
];

impl ConicPart {
	fn tag(self) -> &'static str {
		PARTS.iter().find(|p| p.0 == self).map_or("", |p| p.1)
	}

	/// Whether it shows a number.
	pub fn is_number(self) -> bool {
		matches!(self, ConicPart::Radius | ConicPart::Eccentricity)
	}

	/// Whether it shows lines with their equations.
	pub fn is_line(self) -> bool {
		matches!(self, ConicPart::Axes | ConicPart::Directrix | ConicPart::Asymptotes)
	}
}

/// One use of an Analyze Conics item.
#[derive(Debug, Clone, PartialEq)]
pub struct ConicMark {
	/// Its object's id in the file; 0 for a new one.
	pub id: u32,
	/// The conic: a function, a relation or an equation (`e1`).
	pub graph: String,
	/// What it shows.
	pub part: ConicPart,
	/// Its points in graph units, two of each segment; for a radius the direction from the centre alone.
	pub points: Vec<[f64; 2]>,
	/// The equation of each line, and where it stands in graph units.
	pub equations: Vec<(String, [f64; 2])>,
	/// The radius or the eccentricity, and where the number stands in graph units.
	pub value: Option<(f64, [f64; 2])>,
}

/// The colour of its lines and of a radius's ends.
const COLOUR: &str = "3355647";

pub(super) fn conics_of(objs: &Element, ns: &Ns, page: &Page, graphs: &[&str]) -> Vec<ConicMark> {
	let names: Vec<(u32, &str)> = graphs
		.iter()
		.filter_map(|n| Some((graph_id(objs, ns, n)?, *n)))
		.collect();
	// A number's text hangs on the number and the axes.
	let texts: HashMap<u32, &Element> = objs
		.elements()
		.filter(|e| ns.is(e, "text"))
		.filter_map(|e| Some((*parents(e, ns).first()?, e)))
		.collect();
	let numbers = by_id(objs, ns, "number");
	let num = |e: &Element, k: &str| ns.text(e, k).and_then(|t| parse_number(&t));
	let place = |e: &Element| Some(page.to_graph([num(e, "x")?, num(e, "y")?]));
	objs.elements()
		.filter_map(|e| {
			let (part, made) = PARTS.iter().find_map(|(p, tag)| Some((*p, ns.child(e, tag)?)))?;
			let on = parents(e, ns).first().copied()?;
			let graph = names.iter().find(|n| n.0 == on)?.1.to_owned();
			let id = id_of(e, ns)?;
			let number = match part {
				ConicPart::Eccentricity => Some(e),
				ConicPart::Radius => {
					let on_it = |n: &&Element| parents(n, ns).contains(&id) && ns.child(n, "conic_nrad").is_some();
					numbers.values().copied().find(on_it)
				}
				_ => None,
			};
			let value = number.and_then(|n| {
				let text = texts.get(&id_of(n, ns)?)?;
				Some((num(n, "num")?, place(text)?))
			});
			let points = match part {
				ConicPart::Radius => vec![[num(made, "ux")?, num(made, "uy")?]],
				_ => Vec::new(),
			};
			// `par` of an equation is the item, its line, the axes.
			let equations = objs
				.elements()
				.filter(|t| part.is_line() && ns.is(t, "text") && parents(t, ns).first() == Some(&id))
				.filter_map(|t| {
					let chrs = ns.text(t, "chrs")?;
					let text = chrs.splitn(7, ' ').nth(6)?.trim_end().to_owned();
					Some((text, place(t)?))
				})
				.collect();
			Some(ConicMark {
				id,
				graph,
				part,
				points,
				equations,
				value,
			})
		})
		.collect()
}

/// Puts `mark` on the page.
pub(super) fn add_conic(w: &mut Element, ns: &Ns, mark: &ConicMark) -> Result<(), Error> {
	let numbers = mark
		.points
		.iter()
		.chain(mark.equations.iter().map(|e| &e.1))
		.chain(mark.value.iter().map(|v| &v.1))
		.flatten();
	if !numbers.chain(mark.value.iter().map(|v| &v.0)).all(|v| v.is_finite()) {
		return Err(invalid("not a part of a conic"));
	}
	let g = super::read(w, ns);
	let page = Page::new(g.window, g.surface);
	let objs = objs_mut(w, ns)?;
	let on = graph_id(objs, ns, &mark.graph).ok_or_else(|| invalid(format!("no graph {}", mark.graph)))?;
	let p = ns.prefix();
	let made = |inner: &str| format!("<{p}:{0}>{inner}</{p}:{0}>", mark.part.tag());
	let first = free_ids(
		objs,
		ns,
		1 + 4 * mark.points.len().max(mark.equations.len()).max(2) as u32,
	)?;
	let mut out = String::new();
	let mut next = first;
	// The points of these three are black with their coordinates; TI keeps two in a sequence, an unused one empty.
	let found = |id: u32, head: String, at: Option<[f64; 2]>| {
		let [x, y] = at.map_or([0.0; 2], |at| page.to_page(at)).map(ti_number);
		let mut look = fields(
			p,
			&[("x", &x), ("y", &y), ("acol", "65536"), ("adst", "0"), ("ansy", "0")],
		);
		look += &fields(p, &[("asho", "1"), ("aloc", "0"), ("lbl", ""), ("stat", "0")]);
		let ids = [id, id + 1, id + 2, id + 3];
		object(p, "point", id, &(head + &look)) + &coordinates_xml(p, ids, at, &page.win, page.s)
	};
	if matches!(mark.part, ConicPart::Center | ConicPart::Vertices | ConicPart::Foci) {
		if mark.points.is_empty() {
			return Err(invalid("no such point"));
		}
		let par = |id: u32| format!("<{p}:par>{id} </{p}:par>");
		if mark.part == ConicPart::Center {
			out += &found(first, par(on) + &made(""), mark.points.first().copied());
		} else {
			let all = par(on) + &made("") + &fields(p, &[("lbl", ""), ("stat", "16")]);
			out += &object(p, "sequence", first, &all);
			for i in 0..2 {
				let nth = format!("<{p}:obj_seq><{p}:i>{i}</{p}:i></{p}:obj_seq>");
				let at = mark.points.get(i as usize).copied();
				out += &found(first + 1 + 4 * i, par(first) + &nth, at);
			}
		}
		return append(objs, ns, &out);
	}
	let mut add = |tag: &str, inner: String| {
		let id = next;
		next += 1;
		out += &object(p, tag, id, &inner);
		id
	};
	let line = |head: String, colour: &str| {
		head + &fields(
			p,
			&[
				("smrt", "0"),
				("sm1", "0"),
				("sm2", "0"),
				("alco", colour),
				("acst", "0"),
			],
		) + &fields(
			p,
			&[
				("apst", "1"),
				("apth", "0"),
				("asho", "1"),
				("ales", "0"),
				("lbl", ""),
				("stat", "0"),
			],
		)
	};
	let point = |head: String, at: [f64; 2]| {
		let [x, y] = page.to_page(at).map(ti_number);
		head + &fields(
			p,
			&[
				("x", &x),
				("y", &y),
				("acol", COLOUR),
				("adst", "0"),
				("ansy", "0"),
				("asho", "1"),
				("aloc", "0"),
				("lbl", ""),
				("stat", "64"),
			],
		)
	};
	let par = |ids: &[u32]| {
		let ids: String = ids.iter().map(|id| format!("{id} ")).collect();
		format!("<{p}:par>{ids}</{p}:par>")
	};
	let nth = |i: usize| format!("<{p}:obj_seq><{p}:i>{i}</{p}:i></{p}:obj_seq>");
	let sequence = par(&[on]) + &made("") + &fields(p, &[("lbl", ""), ("stat", "16")]);
	match mark.part {
		ConicPart::LatusRectum => {
			let all = add("sequence", sequence);
			for i in 0..mark.points.len() / 2 {
				add("segment", line(par(&[all]) + &nth(i), COLOUR));
			}
		}
		ConicPart::Axes | ConicPart::Directrix | ConicPart::Asymptotes => {
			let all = add("sequence", sequence);
			for (i, (text, at)) in mark.equations.iter().enumerate() {
				let id = add("line", line(par(&[all]) + &nth(i), COLOUR));
				let win = page.win;
				let t = (at[0] - win.xmin) / (win.xmax - win.xmin);
				let anchor = fields(p, &[("t", &ti_number(t)), ("dx", "0"), ("dy", "0")]);
				let head = par(&[all, id, 1]) + &format!("<{p}:equa_x>{anchor}</{p}:equa_x>");
				add(
					"text",
					label(p, head, &format!("1 1 2 1 0 0 {text}\n"), (page.to_page(*at), "65791")),
				);
			}
		}
		_ => {
			let (value, at) = mark.value.ok_or_else(|| invalid("no value"))?;
			let (made_by, parents) = if mark.part == ConicPart::Radius {
				let u = *mark.points.first().ok_or_else(|| invalid("no radius"))?;
				let along = fields(p, &[("ux", &ti_number(u[0])), ("uy", &ti_number(u[1]))]);
				let radius = add("segment", line(par(&[on]) + &made(&along), "5657941"));
				for i in 0..2 {
					let head = par(&[radius]) + &format!("<{p}:vx_subl><{p}:i>{i}</{p}:i></{p}:vx_subl>");
					add(
						"point",
						point(head, mark.points.get(1 + i).copied().unwrap_or_default()),
					);
				}
				(format!("<{p}:conic_nrad></{p}:conic_nrad>"), vec![on, radius])
			} else {
				(made(""), vec![on])
			};
			let number = fields(
				p,
				&[
					("num", &ti_number(value)),
					("cpr", "1"),
					("anst", "0"),
					("apre", "2"),
					("aloc", "0"),
					("asho", "1"),
					("acol", "0"),
					("tge", "2"),
					("anfc", "1"),
					("lbl", ""),
					("stat", "16"),
				],
			);
			let number = add("number", par(&parents) + &made_by + &number);
			let [x, y] = page.to_page(at);
			// Where it stands from the middle of the page.
			let middle = [page.s[0] + page.s[2] / 2.0, page.s[1] + page.s[3] / 2.0];
			let anchor = fields(
				p,
				&[
					("dx", "0"),
					("dy", "0"),
					("t", "1"),
					("px", &ti_number(x - middle[0])),
					("py", &ti_number(y - middle[1])),
				],
			);
			let head = par(&[number, 1]) + &format!("<{p}:an_text_>{anchor}</{p}:an_text_>");
			let shown = coordinate_text(value, nspire_math::format::DisplayDigits::FloatN(4));
			add("text", label(p, head, &format!("1 1 1 0 0 1 {shown}\n"), ([x, y], "1")));
		}
	}
	append(objs, ns, &out)
}

/// A `text` after its parents and anchor `head`, at `at` in page units.
fn label(p: &str, head: String, chrs: &str, (at, colour): ([f64; 2], &str)) -> String {
	let length = chrs.trim_end().chars().count().saturating_sub(12);
	head + &fields(
		p,
		&[
			("chrs", chrs),
			("deta", "1"),
			("atta", "1"),
			("x", &ti_number(at[0])),
			("y", &ti_number(at[1])),
			("w", &ti_number(length as f64 * 0.661 + 0.4)),
			("h", "2.2138364779874"),
			("atco", colour),
			("afon", "0"),
			("asho", "1"),
			("ldis", "0"),
			("tgtr", "0"),
			("tgtb", "0"),
			("tgfr", "0"),
			("tgfb", "0"),
			("lbl", ""),
			("stat", "0"),
		],
	)
}
