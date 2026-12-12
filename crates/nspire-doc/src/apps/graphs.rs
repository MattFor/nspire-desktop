//! Graphs & Geometry (`TI.GeoGrapher`, tns-format "Graphs"): the analytic window and the functions `f1(x)=…` a
//! Graphs page draws, read from TI's construction (`gg:fig/gg:objs`), and the edits that define, show, hide and
//! window them the way TI's software writes them. Every object an edit does not touch keeps its XML.
//!
//! A function is three objects: an `expression` (name, stored form, colour), the `graph` drawing it over the axes
//! (`par` = axes and expression, `asho` shown) and its `label`. The problem's `sym` holds the same function as a
//! variable with its colour in `c`, so the Calculator sees it.

use super::readonly::all_named;
use super::{check_text, set_child_text};
use crate::sym::{self, VarKind, Variable};
use crate::xml::{self, Element, Node, Ns};
use crate::{Error, invalid, structure};
use nspire_math::MathNode;
pub use nspire_plot::{Interest, Window};

/// TI's function colours in the order new functions take them: (`sym` colour, the construction's colour).
/// The construction writes each with one red step off, as observed (`0x0000FF` is stored as `0x0100FF`).
pub const COLOURS: [(u32, u32); 7] = [
	(0x0000FF, 0x0100FF),
	(0xFF0000, 0xFE0000),
	(0x000000, 0x010000),
	(0xFF00FF, 0xFE00FF),
	(0x008000, 0x018000),
	(0xFF9933, 0xFE9933),
	(0x993300, 0x9A3300),
];

/// Graphs & Geometry (`TI.GeoGrapher`).
#[derive(Debug, Clone, PartialEq)]
pub struct Graphs {
	/// `gg:fig/gg:mode` (Geometry pages use 2).
	pub mode: Option<String>,
	/// The analytic window.
	pub window: Option<Window>,
	/// The function graphs in construction order.
	pub functions: Vec<Function>,
	/// The construction (`gg:fig/gg:objs`) in file order.
	pub objects: Vec<GraphObject>,
	/// Image entries shown on the page.
	pub images: Vec<String>,
	/// Whether the entry line shows (`ToolGrapher/vis`).
	pub entry_line: bool,
	/// The axes' rectangle on the page (`srfx`, `srfy`, `srfw`, `srfh`; page units, y up).
	pub surface: Option<[f64; 4]>,
	/// Points Analyze Graph found.
	pub points: Vec<PointOfInterest>,
}

/// A point Analyze Graph found (`point` built with `pgrng`, `pggrng` on two graphs).
#[derive(Debug, Clone, PartialEq)]
pub struct PointOfInterest {
	/// Zero, minimum, maximum, inflection or intersection.
	pub kind: Interest,
	/// The functions it lies on, by name (two for an intersection).
	pub graphs: Vec<String>,
	/// The search bounds as clicked, lower first.
	pub bounds: [f64; 2],
	/// The point, in graph units.
	pub at: [f64; 2],
}

/// A function graph `name(x)=expr`.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
	/// `f1`; the prefix (`y`) for an unnamed one.
	pub name: String,
	/// The expression as TI stores it, templates spelled out (`((1)/(x-2))`).
	pub expr: String,
	/// The colour as `0xRRGGBB`.
	pub colour: u32,
	/// Whether the graph is drawn (its box in the entry line is ticked).
	pub visible: bool,
	/// Where its label hangs (`lbl_g`): `[t, dx, dy]`, its top left corner `(dx, dy)` page units (y up) from the
	/// curve's point at `x = t`.
	pub label: Option<[f64; 3]>,
}

/// One object of a construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphObject {
	/// `gg:id`.
	pub id: Option<u32>,
	/// The constructor, e.g. `axes_system`, `expression`, `scatter_plot`, `point`.
	pub kind: String,
	/// Ids of the objects it is built on (`gg:par`).
	pub parents: Vec<u32>,
	/// `gg:lbl`, when not empty.
	pub label: Option<String>,
	/// `gg:expr`, for objects defined by an expression.
	pub expr: Option<String>,
}

/// Changes to a Graphs page.
#[derive(Debug, Clone, PartialEq)]
pub enum GraphsEdit {
	/// Defines `name(x)` as `expr`: a new graph in the next colour, or a new expression for an existing one. The
	/// problem's variable `name` follows.
	SetFunction {
		/// Function name, `f1`.
		name: String,
		/// The body, in `x`.
		expr: MathNode,
	},
	/// Shows or hides a function's graph.
	SetVisible {
		/// Function name.
		name: String,
		/// Drawn or not.
		visible: bool,
	},
	/// Sets the window (Window Settings, the Zoom items, panning).
	SetWindow(Window),
	/// Shows or hides the entry line (`ToolGrapher/vis`).
	SetEntryLine(bool),
	/// Adds a point Analyze Graph found, with its coordinates below right of it.
	AddPoint(PointOfInterest),
}

/// A number as TI writes it in the construction: at most 13 decimals, U+2212 for minus.
pub fn ti_number(v: f64) -> String {
	nspire_plot::number(v, 13)
}

/// A number as TI writes it: U+2212 for minus, an exponent without `E` (`−1.9984014443253−13`).
fn parse_number(s: &str) -> Option<f64> {
	let s = s.trim().replace('\u{2212}', "-");
	s.parse().ok().or_else(|| {
		let at = s.rfind(['-', '+']).filter(|&i| i > 0)?;
		format!("{}e{}", &s[..at], &s[at..]).parse().ok()
	})
}

/// TI's `poi` for a kind of point.
fn poi(kind: Interest) -> u8 {
	match kind {
		Interest::Zero => 1,
		Interest::Minimum => 2,
		Interest::Maximum => 3,
		Interest::Inflection => 4,
		Interest::Intersection => 5,
	}
}

/// A coordinate as the Graphs page shows it: Float 4, U+2212 for minus, no trailing point (`3.142`, `−1`).
pub fn coordinate_text(v: f64) -> String {
	let s = nspire_math::format::DisplaySettings {
		digits: nspire_math::format::DisplayDigits::FloatN(4),
		..Default::default()
	};
	let text = nspire_math::to_linear(&nspire_math::format::format_float(v, &s));
	text.strip_suffix('.').map(str::to_owned).unwrap_or(text)
}

/// A point's coordinates as TI labels them, `(3.142, 0)`. A value under a billionth of the window's span shows
/// as 0: TI labels a zero found at y = −2e−13 so.
// ponytail: TI's own cut-off is not known; a billionth of the window is far below Float 4.
pub fn point_text(at: [f64; 2], window: &Window) -> String {
	let shown = |v: f64, span: f64| if v.abs() < span * 1e-9 { 0.0 } else { v };
	format!(
		"({}, {})",
		coordinate_text(shown(at[0], window.xmax - window.xmin)),
		coordinate_text(shown(at[1], window.ymax - window.ymin))
	)
}

fn objs<'e>(w: &'e Element, ns: &Ns) -> Option<&'e Element> {
	ns.child(w, "fig").and_then(|f| ns.child(f, "objs"))
}

fn id_of(e: &Element, ns: &Ns) -> Option<u32> {
	ns.text(e, "id").and_then(|v| v.trim().parse().ok())
}

fn parents(e: &Element, ns: &Ns) -> Vec<u32> {
	ns.text(e, "par")
		.map(|p| p.split_whitespace().filter_map(|v| v.parse().ok()).collect())
		.unwrap_or_default()
}

/// The function graphs: a `graph` of `type` 0 over the axes and an `expression`.
fn function_graphs<'e>(objs: &'e Element, ns: &'e Ns) -> impl Iterator<Item = (&'e Element, &'e Element)> + 'e {
	objs.elements().filter(|e| ns.is(e, "graph")).filter_map(move |g| {
		if ns.text(g, "type").is_some_and(|t| t.trim() != "0") {
			return None;
		}
		let p = parents(g, ns);
		let expr = objs
			.elements()
			.find(|e| ns.is(e, "expression") && p.len() == 2 && id_of(e, ns) == Some(p[1]))?;
		Some((g, expr))
	})
}

fn function_name(g: &Element, expr: &Element, ns: &Ns) -> String {
	ns.text(expr, "lbl").filter(|l| !l.is_empty()).unwrap_or_else(|| {
		let pref = ns.text(g, "pref").unwrap_or_default();
		pref.split('(').next().unwrap_or_default().to_owned()
	})
}

pub(crate) fn read(w: &Element, ns: &Ns) -> Graphs {
	let fig = ns.child(w, "fig");
	let objs = objs(w, ns);
	let objects = objs
		.map(|o| {
			o.elements()
				.map(|e| GraphObject {
					id: id_of(e, ns),
					kind: e.local_name().to_owned(),
					parents: parents(e, ns),
					label: ns.text(e, "lbl").filter(|l| !l.is_empty()),
					expr: ns.text(e, "expr"),
				})
				.collect()
		})
		.unwrap_or_default();
	let window = objs.and_then(|o| ns.child(o, "axes_system")).and_then(|a| {
		// TI 6 writes umin…vmax; xmin…ymax is an older spelling.
		let v = |new: &str, old: &str| {
			ns.text(a, new)
				.or_else(|| ns.text(a, old))
				.and_then(|t| parse_number(&t))
		};
		Some(Window {
			xmin: v("umin", "xmin")?,
			xmax: v("umax", "xmax")?,
			ymin: v("vmin", "ymin")?,
			ymax: v("vmax", "ymax")?,
		})
	});
	let numbers = |e: &Element, keys: [&str; 4]| -> Option<[f64; 4]> {
		let v = |k| ns.text(e, k).and_then(|t| parse_number(&t));
		Some([v(keys[0])?, v(keys[1])?, v(keys[2])?, v(keys[3])?])
	};
	let surface = objs
		.and_then(|o| ns.child(o, "axes_system"))
		.and_then(|a| numbers(a, ["srfx", "srfy", "srfw", "srfh"]));
	let label_of = |objs: &Element, g: &Element| {
		let gid = id_of(g, ns)?;
		let l = objs.elements().find(|l| ns.is(l, "label") && parents(l, ns) == [gid])?;
		let at = ns.child(l, "lbl_g")?;
		let v = |k| ns.text(at, k).and_then(|t| parse_number(&t));
		Some([v("t")?, v("dx")?, v("dy")?])
	};
	let functions = objs
		.map(|o| {
			function_graphs(o, ns)
				.map(|(g, e)| Function {
					label: label_of(o, g),
					name: function_name(g, e, ns),
					expr: ns.text(e, "expr").unwrap_or_default(),
					colour: ns
						.text(g, "alco")
						.and_then(|c| c.trim().parse().ok())
						.unwrap_or(COLOURS[0].1),
					visible: ns.text(g, "asho").is_none_or(|s| s.trim() != "0"),
				})
				.collect()
		})
		.unwrap_or_default();
	let mut widgets = Vec::new();
	all_named(w, "wdgt", &mut widgets);
	let entry_line = fig
		.and_then(|f| ns.child(f, "tool"))
		.and_then(|t| ns.child(t, "ToolGrapher"))
		.and_then(|t| ns.text(t, "vis"))
		.is_none_or(|v| v.trim() != "0");
	let points = objs.map(|o| points_of(o, ns)).unwrap_or_default();
	Graphs {
		points,
		entry_line,
		surface,
		mode: fig.and_then(|f| ns.text(f, "mode")),
		window,
		functions,
		objects,
		images: widgets
			.into_iter()
			.filter(|e| e.attr("type").as_deref() == Some("Image"))
			.filter_map(|e| find_named(e, "name").map(Element::text))
			.collect(),
	}
}

/// The Analyze Graph points of a construction: each `point` with `pgrng` or `pggrng`, its coordinates from the
/// two `coord_p` numbers built on it.
fn points_of(objs: &Element, ns: &Ns) -> Vec<PointOfInterest> {
	let names: Vec<(u32, String)> = function_graphs(objs, ns)
		.filter_map(|(g, e)| Some((id_of(g, ns)?, function_name(g, e, ns))))
		.collect();
	let coordinate = |pid: u32, ty: &str| {
		objs.elements()
			.filter(|n| ns.is(n, "number") && parents(n, ns) == [pid, 1])
			.find(|n| {
				ns.child(n, "coord_p")
					.and_then(|c| ns.text(c, "ty"))
					.is_some_and(|t| t.trim() == ty)
			})
			.and_then(|n| ns.text(n, "num"))
			.and_then(|t| parse_number(&t))
	};
	objs.elements()
		.filter(|e| ns.is(e, "point"))
		.filter_map(|p| {
			let range = ns.child(p, "pgrng").or_else(|| ns.child(p, "pggrng"))?;
			let pid = id_of(p, ns)?;
			let code: u8 = ns.text(range, "poi")?.trim().parse().ok()?;
			let kind = [
				Interest::Zero,
				Interest::Minimum,
				Interest::Maximum,
				Interest::Inflection,
				Interest::Intersection,
			]
			.into_iter()
			.find(|&k| poi(k) == code)?;
			let bound = |k| ns.text(range, k).and_then(|t| parse_number(&t));
			Some(PointOfInterest {
				kind,
				graphs: parents(p, ns)
					.iter()
					.filter_map(|id| names.iter().find(|n| n.0 == *id).map(|n| n.1.clone()))
					.collect(),
				bounds: [bound("min")?, bound("max")?],
				at: [coordinate(pid, "0")?, coordinate(pid, "1")?],
			})
		})
		.collect()
}

/// Writes the four objects of an Analyze Graph point (tns-format, Graphs): the `point`, its x and y `number`s
/// and the `text` `(x, y)` below right of it.
fn add_point(w: &mut Element, ns: &Ns, point: &PointOfInterest) -> Result<(), Error> {
	let g = read(w, ns);
	let win = g.window.unwrap_or(Window::STANDARD);
	let [sx, sy, sw, sh] = g
		.surface
		.unwrap_or([33.962_264_150_943_4, 38.691_823_899_371_1, 32.0, 64.0 / 3.0]);
	let objs = objs_mut(w, ns)?;
	let mut ids = String::new();
	for name in &point.graphs {
		let (gid, _, _) = function_ids(objs, ns, name).ok_or_else(|| invalid(format!("no graph {name}")))?;
		ids.push_str(&format!("{gid} "));
	}
	let next = objs.elements().filter_map(|e| id_of(e, ns)).max().unwrap_or(0) + 1;
	let (pid, nx, ny, tid) = (next, next + 1, next + 2, next + 3);
	let p = ns.prefix();
	let tail = format!(
		"<{p}:gpid>0</{p}:gpid><{p}:pin>0</{p}:pin><{p}:lhf></{p}:lhf><{p}:dlc></{p}:dlc><{p}:dfc></{p}:dfc><{p}:dbc></{p}:dbc>"
	);
	let range = if point.graphs.len() > 1 { "pggrng" } else { "pgrng" };
	let at = point.at;
	let px = sx + (at[0] - win.xmin) / (win.xmax - win.xmin) * sw;
	let py = sy + (at[1] - win.ymin) / (win.ymax - win.ymin) * sh;
	let number = |id: u32, ty: u8, v: f64| {
		format!(
			"<{p}:number><{p}:id>{id}</{p}:id><{p}:par>{pid} 1 </{p}:par><{p}:coord_p><{p}:ty>{ty}</{p}:ty></{p}:coord_p>\
			<{p}:num>{v}</{p}:num><{p}:cpr>0</{p}:cpr><{p}:anst>0</{p}:anst><{p}:apre>4</{p}:apre><{p}:aloc>0</{p}:aloc>\
			<{p}:asho>1</{p}:asho><{p}:acol>65536</{p}:acol><{p}:tge></{p}:tge><{p}:anfc>1</{p}:anfc><{p}:lbl></{p}:lbl>\
			<{p}:stat>16</{p}:stat>{tail}</{p}:number>",
			v = ti_number(v)
		)
	};
	let text = point_text(at, &win);
	let (xs, ys) = text[1..text.len() - 1].split_once(", ").unwrap_or_default();
	let chrs = format!("4 1 2 1 0 0 (\n1 2 1 0 0 1 {xs}\n5 3 2 1 0 0 ,\n2 4 1 0 0 2 {ys}\n3 5 2 1 0 0 )\n");
	// TI measures the text again on open; this is near its width for TI's font.
	let width = 0.704 * (xs.chars().count() + ys.chars().count() + 3) as f64 + 0.7;
	let [lo, hi] = point.bounds;
	let xml_text = format!(
		"<objs xmlns:{p}=\"{uri}\">\
		<{p}:point><{p}:id>{pid}</{p}:id><{p}:par>{ids}</{p}:par><{p}:{range}><{p}:min>{lo}</{p}:min><{p}:max>{hi}</{p}:max>\
		<{p}:poi>{kind}</{p}:poi><{p}:rgt>1</{p}:rgt><{p}:frtx>0</{p}:frtx><{p}:frty>0</{p}:frty><{p}:scdx>0</{p}:scdx>\
		<{p}:scdy>0</{p}:scdy></{p}:{range}><{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y><{p}:acol>65536</{p}:acol><{p}:adst>0</{p}:adst>\
		<{p}:ansy>0</{p}:ansy><{p}:asho>1</{p}:asho><{p}:aloc>0</{p}:aloc><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:point>\
		{n0}{n1}\
		<{p}:text><{p}:id>{tid}</{p}:id><{p}:par>{nx} {ny} 1 </{p}:par><{p}:an_text_><{p}:dx>0</{p}:dx><{p}:dy>\u{2212}0.3</{p}:dy>\
		<{p}:t>0</{p}:t><{p}:px>{ax}</{p}:px><{p}:py>{tpy}</{p}:py></{p}:an_text_><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>1</{p}:deta>\
		<{p}:atta>1</{p}:atta><{p}:x>{x}</{p}:x><{p}:y>{ty}</{p}:y><{p}:w>{width}</{p}:w><{p}:h>2.2138364779874</{p}:h>\
		<{p}:atco>1</{p}:atco><{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho><{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr>\
		<{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:text></objs>",
		uri = ns.uri(),
		kind = poi(point.kind),
		lo = ti_number(lo.min(hi)),
		hi = ti_number(lo.max(hi)),
		x = ti_number(px),
		y = ti_number(py),
		n0 = number(nx, 0, at[0]),
		n1 = number(ny, 1, at[1]),
		ax = ti_number(at[0]),
		tpy = ti_number(at[1] - 0.3 * (win.ymax - win.ymin) / sh),
		ty = ti_number(py - 0.3),
		width = ti_number(width),
		chrs = xml::escape(&chrs),
	);
	let parsed = xml::parse(&xml_text).map_err(|error| Error::Xml {
		entry: "Graphs".into(),
		error,
	})?;
	objs.self_closing = false;
	objs.children
		.extend(parsed.root.children.into_iter().filter(|c| c.as_element().is_some()));
	Ok(())
}

fn find_named<'e>(e: &'e Element, local: &str) -> Option<&'e Element> {
	e.elements()
		.find(|c| c.local_name() == local)
		.or_else(|| e.elements().find_map(|c| find_named(c, local)))
}

/// A new, empty Graphs page in the form TI 6.3 writes it on a handheld page.
pub(crate) fn new_widget(guid: &str) -> Result<Element, Error> {
	let text = include_str!("graphs-empty.xml").replace("{GUID}", guid);
	xml::parse(&text).map(|d| d.root).map_err(|error| Error::Xml {
		entry: "Graphs".into(),
		error,
	})
}

fn child_mut<'e>(e: &'e mut Element, ns: &Ns, local: &str) -> Option<&'e mut Element> {
	let (i, _) = ns.find(e, local)?;
	e.children[i].as_element_mut()
}

fn objs_mut<'e>(w: &'e mut Element, ns: &Ns) -> Result<&'e mut Element, Error> {
	child_mut(w, ns, "fig")
		.and_then(|f| child_mut(f, ns, "objs"))
		.ok_or_else(|| structure("Graphs page without gg:fig/gg:objs"))
}

/// Sets the text of an existing child; a missing one is left out, as TI leaves it.
fn set_text(e: &mut Element, ns: &Ns, local: &str, text: &str) {
	if let Some(c) = child_mut(e, ns, local)
		&& c.text() != text
	{
		c.set_text(text);
	}
}

fn object_mut<'e>(objs: &'e mut Element, ns: &Ns, id: u32) -> Option<&'e mut Element> {
	objs.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|e| id_of(e, ns) == Some(id))
}

/// Ids of the (graph, expression, label) of function `name`.
fn function_ids(objs: &Element, ns: &Ns, name: &str) -> Option<(u32, u32, Option<u32>)> {
	let (g, e) = function_graphs(objs, ns).find(|(g, e)| sym::same_name(&function_name(g, e, ns), name))?;
	let gid = id_of(g, ns)?;
	let label = objs
		.elements()
		.find(|l| ns.is(l, "label") && parents(l, ns) == [gid])
		.and_then(|l| id_of(l, ns));
	Some((gid, id_of(e, ns)?, label))
}

/// The label text of a function: `f1(x)=x^2` and a line break, after TI's six format numbers.
fn label_chrs(name: &str, linear: &str) -> String {
	format!("1 1 3 0 0 0 {name}(x)={linear}\n")
}

/// Sets `ToolGrapher/vis` of widget `w` in place, the document's structure unchanged; `false` when there is no
/// `vis` holding one text.
pub(crate) fn set_vis_in_place(w: &mut Element, ns: &Ns, shown: bool) -> bool {
	let vis = child_mut(w, ns, "fig")
		.and_then(|f| child_mut(f, ns, "tool"))
		.and_then(|t| child_mut(t, ns, "ToolGrapher"))
		.and_then(|t| child_mut(t, ns, "vis"));
	match vis {
		Some(v) if matches!(v.children.as_slice(), [Node::Text(_)]) => {
			v.set_text(if shown { "1" } else { "0" });
			true
		}
		_ => false,
	}
}

/// The problem root's Graphs widget at `path`, its namespace and the problem's `sym`.
pub(crate) fn apply(root: &mut Element, path: [usize; 2], ns: &Ns, edit: GraphsEdit) -> Result<(), Error> {
	match edit {
		GraphsEdit::SetFunction { name, expr } => {
			if !sym::valid_name(&name) {
				return Err(invalid(format!("{name:?} is not a function name")));
			}
			let linear = nspire_math::to_linear(&expr);
			let stored = nspire_math::edit::Editor::from_node(&expr).template_text();
			check_text(&linear)?;
			check_text(&stored)?;
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			let colour = set_function(w, ns, &name, &expr, &stored, &linear)?;
			let mut var = Variable::new(&name, VarKind::Function, &linear);
			var.params = Some("x".into());
			sym::set(root, &var)?;
			set_sym_colour(root, &name, colour);
			Ok(())
		}
		GraphsEdit::SetVisible { name, visible } => {
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			let objs = objs_mut(w, ns)?;
			let (gid, _, _) = function_ids(objs, ns, &name).ok_or_else(|| invalid(format!("no graph {name}")))?;
			let g = object_mut(objs, ns, gid).ok_or_else(|| structure("graph"))?;
			set_text(g, ns, "asho", if visible { "1" } else { "0" });
			Ok(())
		}
		GraphsEdit::SetWindow(win) => {
			let finite = [win.xmin, win.xmax, win.ymin, win.ymax].iter().all(|v| v.is_finite());
			if !finite || win.xmin >= win.xmax || win.ymin >= win.ymax {
				return Err(invalid("Minimums must be smaller than maximums"));
			}
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			set_window(w, ns, win)
		}
		GraphsEdit::SetEntryLine(shown) => {
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			let tool = child_mut(w, ns, "fig")
				.and_then(|f| child_mut(f, ns, "tool"))
				.and_then(|t| child_mut(t, ns, "ToolGrapher"))
				.ok_or_else(|| structure("Graphs page without gg:tool/gg:ToolGrapher"))?;
			set_child_text(tool, ns, "vis", if shown { "1" } else { "0" }, &[]);
			Ok(())
		}
		GraphsEdit::AddPoint(point) => {
			let usable = point.graphs.len() == if point.kind == Interest::Intersection { 2 } else { 1 }
				&& point.bounds.iter().chain(&point.at).all(|v| v.is_finite());
			if !usable {
				return Err(invalid("not a point of interest"));
			}
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			add_point(w, ns, &point)
		}
	}
}

/// Writes the `sym` colour of a function (`c`, plain `0xRRGGBB` in decimal).
fn set_sym_colour(root: &mut Element, name: &str, colour: u32) {
	let entries = root
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.filter(|e| e.name == "sym")
		.flat_map(|s| s.children.iter_mut().filter_map(Node::as_element_mut));
	for e in entries {
		if sym::names_in_entry(e).is_some_and(|n| sym::same_name(&n, name)) {
			e.set_attr("c", &colour.to_string());
		}
	}
}

/// Changes or adds the function's objects; returns its `sym` colour.
fn set_function(
	w: &mut Element,
	ns: &Ns,
	name: &str,
	expr: &MathNode,
	stored: &str,
	linear: &str,
) -> Result<u32, Error> {
	let window = read(w, ns).window.unwrap_or(Window::STANDARD);
	let fig = child_mut(w, ns, "fig").ok_or_else(|| structure("Graphs page without gg:fig"))?;
	let gcid = ns
		.text(fig, "gcid")
		.and_then(|t| parse_number(&t))
		.map_or(-1, |v| v as i64);
	let objs = objs_mut(w, ns)?;
	if let Some((gid, eid, lid)) = function_ids(objs, ns, name) {
		if let Some(e) = object_mut(objs, ns, eid) {
			set_text(e, ns, "expr", stored);
			set_text(e, ns, "relv", stored);
		}
		let colour = object_mut(objs, ns, gid)
			.map(|g| {
				set_text(g, ns, "expr", stored);
				ns.text(g, "alco").and_then(|c| c.trim().parse::<u32>().ok())
			})
			.unwrap_or_default()
			.unwrap_or(COLOURS[0].1);
		if let Some(l) = lid.and_then(|l| object_mut(objs, ns, l)) {
			set_text(l, ns, "chrs", &label_chrs(name, linear));
		}
		return Ok(COLOURS.iter().find(|c| c.1 == colour).map_or(colour, |c| c.0));
	}
	let index = usize::try_from(gcid + 1).unwrap_or(0) % COLOURS.len();
	let (sym_colour, colour) = COLOURS[index];
	let next = objs.elements().filter_map(|e| id_of(e, ns)).max().unwrap_or(0) + 1;
	let p = ns.prefix();
	let tail = format!(
		"<{p}:gpid>0</{p}:gpid><{p}:pin>0</{p}:pin><{p}:lhf></{p}:lhf><{p}:dlc></{p}:dlc><{p}:dfc></{p}:dfc><{p}:dbc></{p}:dbc>"
	);
	let (e, g, l) = (next, next + 1, next + 2);
	let (stored_x, name_x) = (xml::escape(stored), xml::escape(name));
	let step = ti_number((window.xmax - window.xmin) / 26.0);
	let (t, lx, ly, lw) = label_place(window, expr, name, linear);
	let xml_text = format!(
		"<objs xmlns:{p}=\"{uri}\">\
		<{p}:expression><{p}:id>{e}</{p}:id><{p}:r_expr></{p}:r_expr><{p}:expr>{stored_x}</{p}:expr><{p}:prms>x</{p}:prms>\
		<{p}:xtpe>1</{p}:xtpe><{p}:acol>{colour}</{p}:acol><{p}:relv>{stored_x}</{p}:relv><{p}:lbl>{name_x}</{p}:lbl>\
		<{p}:stat>8208</{p}:stat>{tail}</{p}:expression>\
		<{p}:graph><{p}:id>{g}</{p}:id><{p}:par>1 {e} </{p}:par><{p}:graph_e><{p}:step>{step}</{p}:step><{p}:nmpt>25</{p}:nmpt>\
		</{p}:graph_e><{p}:expr>{stored_x}</{p}:expr><{p}:pref>{name_x}(x)</{p}:pref><{p}:type>0</{p}:type>\
		<{p}:alco>{colour}</{p}:alco><{p}:afco>0</{p}:afco><{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho>\
		<{p}:alas>2</{p}:alas><{p}:adsc>0</{p}:adsc><{p}:alps>0</{p}:alps><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:graph>\
		<{p}:label><{p}:id>{l}</{p}:id><{p}:par>{g} </{p}:par><{p}:lbl_g><{p}:t>{t}</{p}:t><{p}:dx>0</{p}:dx>\
		<{p}:dy>\u{2212}0.5</{p}:dy><{p}:pset>0</{p}:pset><{p}:eqnm>0</{p}:eqnm></{p}:lbl_g><{p}:chrs>{chrs}</{p}:chrs>\
		<{p}:deta>1</{p}:deta><{p}:atta>1</{p}:atta><{p}:x>{lx}</{p}:x><{p}:y>{ly}</{p}:y><{p}:w>{lw}</{p}:w>\
		<{p}:h>2.2138364779874</{p}:h><{p}:atco>{colour}</{p}:atco><{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho>\
		<{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb>\
		<{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:label></objs>",
		uri = ns.uri(),
		chrs = xml::escape(&label_chrs(name, linear)),
	);
	let parsed = xml::parse(&xml_text).map_err(|error| Error::Xml {
		entry: "Graphs".into(),
		error,
	})?;
	objs.self_closing = false;
	objs.children
		.extend(parsed.root.children.into_iter().filter(|c| c.as_element().is_some()));
	let fig = child_mut(w, ns, "fig").ok_or_else(|| structure("gg:fig"))?;
	set_text(fig, ns, "gcid", &index.to_string());
	if let Some(tool) = child_mut(fig, ns, "tool").and_then(|t| child_mut(t, ns, "ToolGrapher")) {
		let history = format!("{}*{name}*", ns.text(tool, "dhs").unwrap_or_default());
		set_child_text(tool, ns, "dhs", &history, &["vis"]);
	}
	Ok(sym_colour)
}

/// Where a new function's label goes, in page units: anchored at the first whole `t` from 5 down to −5 where the
/// curve is in the window and the label ends left of the axes' right edge, hanging half a unit below the curve and
/// kept above the bottom. TI 6.3 placed 9 of 12 functions so; it places them again on open.
// ponytail: TI also keeps clear of the end values and put sin(x)'s label above its maximum; not copied.
fn label_place(win: Window, expr: &MathNode, name: &str, linear: &str) -> (String, String, String, String) {
	const SRFX: f64 = 33.962_264_150_943_4;
	const SRFY: f64 = 38.691_823_899_371_1;
	const SRFW: f64 = 32.0;
	const SRFH: f64 = 21.333_333_333_333_3;
	const HEIGHT: f64 = 2.213_836_477_987_4;
	let width = (name.chars().count() + 4 + linear.chars().count()) as f64 * 0.661;
	let f = nspire_math::eval::compile(
		expr,
		"x",
		&nspire_math::eval::NoEnvironment,
		nspire_math::format::AngleMode::Radian,
	)
	.ok();
	let page_x = |t: f64| SRFX + (t - win.xmin) / (win.xmax - win.xmin) * SRFW;
	let page_y = |y: f64| SRFY + (y - win.ymin) / (win.ymax - win.ymin) * SRFH;
	let y_at = |t: f64| {
		f.as_ref()
			.map(|f| f.eval(t))
			.filter(|y| y.is_finite() && (win.ymin..=win.ymax).contains(y))
	};
	let t = (-5..=5)
		.rev()
		.map(f64::from)
		.filter(|t| (win.xmin..=win.xmax).contains(t))
		.find(|&t| y_at(t).is_some() && page_x(t) + width <= SRFX + SRFW)
		.unwrap_or(2.0f64.clamp(win.xmin, win.xmax));
	let y = page_y(y_at(t).unwrap_or(0.0f64.clamp(win.ymin, win.ymax))) - 0.5;
	let y = y.clamp(SRFY + 0.5 + HEIGHT, SRFY + SRFH);
	(ti_number(t), ti_number(page_x(t)), ti_number(y), ti_number(width))
}

/// Writes the window and what TI derives from it: the axis end values, the axes' page extents, the tick steps
/// and each graph's sampling step.
fn set_window(w: &mut Element, ns: &Ns, win: Window) -> Result<(), Error> {
	let objs = objs_mut(w, ns)?;
	let axes = objs
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|e| ns.is(e, "axes_system"))
		.ok_or_else(|| structure("Graphs page without axes_system"))?;
	let geometry = |n: &str, d: f64| ns.text(axes, n).and_then(|t| parse_number(&t)).unwrap_or(d);
	let (srfw, srfh) = (geometry("srfw", 32.0), geometry("srfh", 64.0 / 3.0));
	for (k, v) in [
		("umin", win.xmin),
		("umax", win.xmax),
		("vmin", win.ymin),
		("vmax", win.ymax),
	] {
		set_text(axes, ns, k, &ti_number(v));
	}
	let sx = srfw / (win.xmax - win.xmin);
	let sy = srfh / (win.ymax - win.ymin);
	let ends = [win.xmax, win.xmin, win.ymax, win.ymin];
	let ticks = [
		nspire_plot::tick_step(win.xmax - win.xmin, srfw * 10.0),
		nspire_plot::tick_step(win.ymax - win.ymin, srfh * 10.0),
	];
	let mut texts = Vec::new();
	for e in objs.children.iter_mut().filter_map(Node::as_element_mut) {
		if ns.is(e, "axis") {
			let (lo, hi) = if ns.child(e, "xaxis").is_some() {
				(win.xmin * sx, win.xmax * sx)
			} else {
				(win.ymin * sy, win.ymax * sy)
			};
			set_text(e, ns, "sm1", &ti_number(lo));
			set_text(e, ns, "sm2", &ti_number(hi));
		} else if ns.is(e, "number") && parents(e, ns) == [1] {
			let ty = |kind: &str| {
				ns.child(e, kind)
					.and_then(|k| ns.text(k, "ty"))
					.and_then(|t| t.trim().parse::<usize>().ok())
			};
			let (value, text) = match (ty("axisval"), ty("axistic")) {
				(Some(i), _) if i < 4 => (ends[i], nspire_plot::end_label(ends[i])),
				(_, Some(i)) if i < 2 => (ticks[i], ti_number(ticks[i])),
				_ => continue,
			};
			set_text(e, ns, "num", &ti_number(value));
			if let Some(id) = id_of(e, ns) {
				texts.push((id, text));
			}
		} else if ns.is(e, "graph")
			&& let Some(g) = child_mut(e, ns, "graph_e")
		{
			set_text(g, ns, "step", &ti_number((win.xmax - win.xmin) / 26.0));
		}
	}
	for e in objs.children.iter_mut().filter_map(Node::as_element_mut) {
		if !ns.is(e, "text") {
			continue;
		}
		let p = parents(e, ns);
		if let Some((_, t)) = texts.iter().find(|(id, _)| p == [*id]) {
			let chrs = ns.text(e, "chrs").unwrap_or_default();
			// Six format numbers, then the text and a line break.
			let head: Vec<&str> = chrs.splitn(7, ' ').take(6).collect();
			if head.len() == 6 {
				set_text(e, ns, "chrs", &format!("{} {t}\n", head.join(" ")));
			}
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn numbers_as_ti_writes_them() {
		assert_eq!(
			parse_number("\u{2212}1.9984014443253\u{2212}13"),
			Some(-1.998_401_444_325_3e-13)
		);
		assert_eq!(parse_number("1.9984014443253\u{2212}13"), Some(1.998_401_444_325_3e-13));
		assert_eq!(parse_number("2.5+20"), Some(2.5e20));
		assert_eq!(parse_number("\u{2212}6.6666666666667"), Some(-6.666_666_666_666_7));
		assert_eq!(parse_number("\u{2212}"), None);
	}

	#[test]
	fn point_labels() {
		let w = Window::STANDARD;
		assert_eq!(point_text([std::f64::consts::PI, -1.998e-13], &w), "(3.142, 0)");
		assert_eq!(point_text([-4.712_388_980_345, 1.0], &w), "(\u{2212}4.712, 1)");
		assert_eq!(
			point_text([std::f64::consts::FRAC_PI_6, 0.499_999_999_999_7], &w),
			"(0.5236, 0.5)"
		);
	}
}
