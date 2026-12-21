//! Graphs & Geometry (`TI.GeoGrapher`, tns-format "Graphs"): the analytic window and the functions `f1(x)=…` a
//! Graphs page draws, read from TI's construction (`gg:fig/gg:objs`), and the edits that define, show, hide and
//! window them the way TI's software writes them. Every object an edit does not touch keeps its XML.
//!
//! A function is three objects: an `expression` (name, stored form, colour), the `graph` drawing it over the axes
//! (`par` = axes and expression, `asho` shown) and its `label`. The problem's `sym` holds the same function as a
//! variable with its colour in `c`, so the Calculator sees it.

use std::collections::HashMap;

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
	/// Numbers Analyze Graph measured: dy/dx, integrals, bounded areas.
	pub measures: Vec<Measure>,
	/// Parametric and polar graphs.
	pub curves: Vec<ParamGraph>,
	/// Scatter plots of two lists.
	pub scatters: Vec<ScatterPlot>,
	/// Relations and inequalities in x and y.
	pub relations: Vec<Relation>,
	/// Trace Step (`gg:fig/gg:trst` and `gg:trmd`).
	pub trace_step: TraceStep,
	/// View ▸ Hide Axes: the axes show (`axes_system/asho` not 0).
	pub axes: bool,
	/// View ▸ Hide Axes End Values: the end values show (`axes_system/aalh` not 1).
	pub end_values: bool,
	/// View ▸ Grid: 0 no grid, 1 dots, 2 lines (`grid/agst` while its `asho` is 1).
	pub grid: u8,
}

/// Graph Trace's step as TI saves it (facts/graphs.md, Trace Step).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum TraceStep {
	/// From the window: `trst` −1, `trmd` 0.
	#[default]
	Automatic,
	/// Typed in Trace ▸ Trace Step: the step, `trmd` 1.
	Fixed(f64),
	/// Set by Zoom – Decimal: 0.1, `trmd` 2.
	Decimal,
}

impl TraceStep {
	/// The step in x; `None` for Automatic.
	pub fn value(self) -> Option<f64> {
		match self {
			TraceStep::Automatic => None,
			TraceStep::Fixed(s) => Some(s),
			TraceStep::Decimal => Some(0.1),
		}
	}
}

/// A parametric (`graphp`, `x1(t)` and `y1(t)`) or polar (`graphpol`, `r1(θ)`) graph.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamGraph {
	/// `x1` and `y1`, or `r1` alone for a polar graph.
	pub names: Vec<String>,
	/// Their bodies as TI stores them, templates spelled out.
	pub exprs: Vec<String>,
	/// The parameter: `t`, or `θ` for a polar graph.
	pub var: String,
	/// The parameter's first and last value and the step between samples.
	pub range: [f64; 3],
	/// The colour as TI stores it (`alco`).
	pub colour: u32,
	/// Whether the graph is drawn.
	pub visible: bool,
	/// Line weight as [`Function::weight`].
	pub weight: u8,
	/// Line style as [`Function::style`].
	pub style: u8,
	/// Where its label hangs: `[t, dx, dy]`, the parameter's value (`θ` for a polar graph) and the offset in page
	/// units from the curve's point there.
	pub label: Option<[f64; 3]>,
	/// The graph object's id; ids grow in construction order, which Trace's Up and Down follow.
	pub id: Option<u32>,
}

/// A scatter plot `s1` of two lists: a `scatter_plot` over a `systexpression` named `s1` of two `expression`s that
/// name the lists (TI 6.3, Getting Started page 3).
#[derive(Debug, Clone, PartialEq)]
pub struct ScatterPlot {
	/// `s1`.
	pub name: String,
	/// The list of x values, by name.
	pub x: String,
	/// The list of y values, by name.
	pub y: String,
	/// The colour as TI stores it (`acol`).
	pub colour: u32,
	/// Whether the dots are drawn.
	pub visible: bool,
	/// The `scatter_plot` object's id.
	pub id: Option<u32>,
	/// The dot (from 0) the shown label `(xs,ys)` hangs at (`lbl_sp t`); `None` when it is hidden.
	pub label: Option<usize>,
}

/// A relation `rel1(x,y)` such as `x^2+y^2=9` or the inequality `y>x^2`: an `expression` in `x,y` and the
/// `graph_r` drawn from it (s8, K).
#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
	/// `rel1`.
	pub name: String,
	/// The relation as typed.
	pub expr: String,
	/// The colour as TI stores it (`alco`); an inequality's region takes it too, lightened.
	pub colour: u32,
	/// Whether it is drawn.
	pub visible: bool,
	/// The `graph_r` object's id.
	pub id: Option<u32>,
	/// The top left corner of its shown label, in graph units.
	pub label: Option<[f64; 2]>,
}

/// What a [`Measure`] measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureKind {
	/// dy/dx at a point of a graph (`dydx_g`).
	Slope,
	/// The integral of a graph between two bounds on the x axis (`intg_g`, grey under the graph).
	Integral,
	/// The area between two graphs (`area_gg`, grey between them).
	Area,
}

/// A number Analyze Graph measured, shown at its spot.
#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
	/// Slope, integral or bounded area.
	pub kind: MeasureKind,
	/// The functions, by name: two for a bounded area.
	pub graphs: Vec<String>,
	/// The points that define it, in graph units: dy/dx's point on the graph; the bounds, on the x axis
	/// (Integral) or on the first graph (Bounded Area). Read back, `y` comes from the page position.
	pub points: Vec<[f64; 2]>,
	/// The value.
	pub value: f64,
	/// The top left corner of the number, in graph units.
	pub at: [f64; 2],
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
	/// Line weight (`apth`): 0 thin, 1 medium, 2 thick.
	pub weight: u8,
	/// Line style (`apst`): 0 continuous, 1 dotted, 2 dashed.
	pub style: u8,
	/// Where its label hangs (`lbl_g`): `[t, dx, dy]`, its top left corner `(dx, dy)` page units (y up) from the
	/// curve's point at `x = t`.
	pub label: Option<[f64; 3]>,
	/// The graph object's id, as [`ParamGraph::id`].
	pub id: Option<u32>,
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
	/// Actions ▸ Attributes: a graph's line weight and style (0 to 2, as [`Function`]).
	SetAttributes {
		/// Function name, or a parametric or polar graph's first name.
		name: String,
		/// 0 thin, 1 medium, 2 thick.
		weight: u8,
		/// 0 continuous, 1 dotted, 2 dashed.
		style: u8,
	},
	/// Sets the window (Window Settings, the Zoom items, panning).
	SetWindow(Window),
	/// Shows or hides the entry line (`ToolGrapher/vis`).
	SetEntryLine(bool),
	/// Trace Step; a fixed step must be positive.
	SetTraceStep(TraceStep),
	/// Adds a point Analyze Graph found, with its coordinates below right of it.
	AddPoint(PointOfInterest),
	/// Adds dy/dx, an integral or a bounded area with its number and, for the last two, the grey region.
	AddMeasure(Measure),
	/// Adds a parametric graph `x(t)`, `y(t)`, named `xN`, `yN`. The problem's variables `xN` and `yN` follow.
	AddParametric {
		/// The body of `xN(t)`.
		x: MathNode,
		/// The body of `yN(t)`.
		y: MathNode,
		/// tmin, tmax and tstep ([`CURVE_RANGE`] as TI starts it).
		range: [f64; 3],
		/// N, 1 to 99, as the entry line showed it; `None` takes the first free N.
		slot: Option<u32>,
	},
	/// Adds a polar graph `r(θ)`, named `rN`.
	AddPolar {
		/// The body of `rN(θ)`.
		r: MathNode,
		/// θmin, θmax and θstep.
		range: [f64; 3],
		/// N as for [`GraphsEdit::AddParametric`].
		slot: Option<u32>,
	},
	/// Defines relation `relN(x,y)`: `x^2+y^2=9`, or an inequality such as `y>x^2`. An existing one is redefined
	/// in place; a new one takes the next colour, under `name` when it is free or else the first free N. Its
	/// variable follows.
	SetRelation {
		/// `rel1`, or `None` for a new one under the first free N.
		name: Option<String>,
		/// The relation: `=`, `<`, `≤`, `>` or `≥` between two expressions in x and y.
		relation: MathNode,
	},
	/// Redefines the parametric or polar graph whose first name is `name` (`x1`, `r1`): its bodies (two or one)
	/// and its range. The problem's variables follow.
	SetCurve {
		/// `x1` or `r1`.
		name: String,
		/// The new bodies, in the graph's order.
		exprs: Vec<MathNode>,
		/// tmin, tmax and tstep.
		range: [f64; 3],
	},
	/// Defines scatter plot `name` (`s1`) as the lists `x` and `y`, by name: a new plot in the next colour, or new
	/// lists for an existing one. The lists stay the problem's variables.
	SetScatter {
		/// `s1` to `s99`.
		name: String,
		/// The list of x values.
		x: String,
		/// The list of y values.
		y: String,
	},
	/// View ▸ Hide Axes / Show Axes: the axes with their end values and tick steps.
	SetAxes(bool),
	/// View ▸ Hide Axes End Values and its undo.
	SetEndValues(bool),
	/// View ▸ Grid: 0 No Grid, 1 Dot Grid, 2 Lined Grid.
	SetGrid(u8),
	/// Actions ▸ Delete all: every object a new page does not have, and the problem's variables of the graphs.
	DeleteAll,
	/// The table pane's Table ▸ Edit Table Settings...: the first row's x and the step of the split-screen tables
	/// beside the page.
	SetTableSettings {
		/// `defaultIndependantStartValue`.
		start: f64,
		/// `defaultIndependantStepValue`, not 0.
		step: f64,
	},
	/// Ties the page to the split-screen table beside it: the graph takes the table's `variant`, as TI writes the
	/// pair when it splits a page. Without it TI takes the table for a foreign one: its menu offers Switch to Lists
	/// & Spreadsheet, and Ctrl+T on the graph adds a second table (s8, J and K).
	LinkTable,
}

/// The range TI 6.3 gives a new parametric or polar graph in radians: 0 to 2π in 48 steps (facts/graphs.md,
/// round 3).
pub const CURVE_RANGE: [f64; 3] = [0.0, std::f64::consts::TAU, std::f64::consts::TAU / 48.0];

/// A parametric or polar range the page can draw: finite, the first value below the last, a positive step.
fn check_range([t0, t1, step]: [f64; 3]) -> Result<(), Error> {
	if [t0, t1, step].iter().all(|v| v.is_finite()) && t0 < t1 && step > 0.0 {
		Ok(())
	} else {
		Err(invalid("Invalid value(s)."))
	}
}

/// TI's `nmpt` for a range: the number of steps less one (47 for 48).
fn nmpt([t0, t1, step]: [f64; 3]) -> u64 {
	(((t1 - t0) / step).round() as u64).saturating_sub(1)
}

/// `graphp_e` / `graphpol_e` children for a range.
fn range_xml(p: &str, range: [f64; 3]) -> String {
	let [t0, t1, step] = range;
	format!(
		"<{p}:step>{}</{p}:step><{p}:nmpt>{}</{p}:nmpt><{p}:tmin>{}</{p}:tmin><{p}:tmax>{}</{p}:tmax>",
		ti_number(step),
		nmpt(range),
		ti_number(t0),
		ti_number(t1)
	)
}

/// A number as TI writes it in the construction: at most 13 decimals, U+2212 for minus.
pub fn ti_number(v: f64) -> String {
	nspire_plot::number(v, 13)
}

/// A number as TI writes it: U+2212 for minus, U+F000 (TI's EE) before an exponent (`−1.9984014443253`
/// U+F000 `−13`).
fn parse_number(s: &str) -> Option<f64> {
	let s = s.trim().replace('\u{2212}', "-").replace('\u{F000}', "e");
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

/// The first object named `local` for each id: one pass, so a foreign page of many objects reads in linear time.
fn by_id<'e>(objs: &'e Element, ns: &Ns, local: &str) -> HashMap<u32, &'e Element> {
	let mut map = HashMap::new();
	for e in objs.elements().filter(|e| ns.is(e, local)) {
		if let Some(id) = id_of(e, ns) {
			map.entry(id).or_insert(e);
		}
	}
	map
}

/// The first object named `local` built on each single parent (a graph's `label`, a number's `text`).
fn by_parent<'e>(objs: &'e Element, ns: &Ns, local: &str) -> HashMap<u32, &'e Element> {
	let mut map = HashMap::new();
	for e in objs.elements().filter(|e| ns.is(e, local)) {
		if let [p] = parents(e, ns)[..] {
			map.entry(p).or_insert(e);
		}
	}
	map
}

/// The function graphs: a `graph` of `type` 0 over the axes and an `expression`.
pub(crate) fn function_graphs<'e>(
	objs: &'e Element,
	ns: &'e Ns,
) -> impl Iterator<Item = (&'e Element, &'e Element)> + 'e {
	let exprs = by_id(objs, ns, "expression");
	objs.elements().filter(|e| ns.is(e, "graph")).filter_map(move |g| {
		if ns.text(g, "type").is_some_and(|t| t.trim() != "0") {
			return None;
		}
		match parents(g, ns)[..] {
			[_, e] => Some((g, *exprs.get(&e)?)),
			_ => None,
		}
	})
}

fn function_name(g: &Element, expr: &Element, ns: &Ns) -> String {
	ns.text(expr, "lbl").filter(|l| !l.is_empty()).unwrap_or_else(|| {
		let pref = ns.text(g, "pref").unwrap_or_default();
		pref.split('(').next().unwrap_or_default().to_owned()
	})
}

/// The window and the axes' rectangle of a construction's `axes_system`.
fn axes_of(objs: Option<&Element>, ns: &Ns) -> (Option<Window>, Option<[f64; 4]>) {
	let Some(a) = objs.and_then(|o| ns.child(o, "axes_system")) else {
		return (None, None);
	};
	let v = |k: &str| ns.text(a, k).and_then(|t| parse_number(&t));
	// TI 6 writes umin…vmax; xmin…ymax is an older spelling.
	let end = |new: &str, old: &str| if ns.child(a, new).is_some() { v(new) } else { v(old) };
	let window = end("umin", "xmin")
		.zip(end("umax", "xmax"))
		.zip(end("vmin", "ymin").zip(end("vmax", "ymax")))
		.map(|((xmin, xmax), (ymin, ymax))| Window { xmin, xmax, ymin, ymax });
	let surface = v("srfx")
		.zip(v("srfy"))
		.zip(v("srfw").zip(v("srfh")))
		.map(|((x, y), (w, h))| [x, y, w, h]);
	(window, surface)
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
	let (window, surface) = axes_of(objs, ns);
	let labels = objs.map(|o| by_parent(o, ns, "label")).unwrap_or_default();
	let label_of = |g: &Element| {
		let l = labels.get(&id_of(g, ns)?)?;
		let at = ns.child(l, "lbl_g")?;
		let v = |k| ns.text(at, k).and_then(|t| parse_number(&t));
		Some([v("t")?, v("dx")?, v("dy")?])
	};
	let functions = objs
		.map(|o| {
			function_graphs(o, ns)
				.map(|(g, e)| Function {
					id: id_of(g, ns),
					label: label_of(g),
					name: function_name(g, e, ns),
					expr: ns.text(e, "expr").unwrap_or_default(),
					colour: ns
						.text(g, "alco")
						.and_then(|c| c.trim().parse().ok())
						.unwrap_or(COLOURS[0].1),
					visible: ns.text(g, "asho").is_none_or(|s| s.trim() != "0"),
					weight: attribute(g, ns, "apth"),
					style: attribute(g, ns, "apst"),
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
	let page = Page::new(window, surface);
	let measures = objs.map(|o| measures_of(o, ns, &page)).unwrap_or_default();
	let curves = objs.map(|o| curves_of(o, ns, &labels)).unwrap_or_default();
	let scatters = objs.map(|o| scatters_of(o, ns)).unwrap_or_default();
	let relations = objs.map(|o| relations_of(o, ns, &page)).unwrap_or_default();
	let trace_step = match (
		fig.and_then(|f| ns.text(f, "trmd")).as_deref().map(str::trim),
		fig.and_then(|f| ns.text(f, "trst")).and_then(|t| parse_number(&t)),
	) {
		(Some("2"), _) => TraceStep::Decimal,
		(_, Some(s)) if s > 0.0 => TraceStep::Fixed(s),
		_ => TraceStep::Automatic,
	};
	let flag = |e: Option<&Element>, k: &str| e.and_then(|e| ns.text(e, k)).map(|t| t.trim().to_owned());
	let axes_system = objs.and_then(|o| ns.child(o, "axes_system"));
	let grid = objs.and_then(|o| ns.child(o, "grid"));
	Graphs {
		axes: flag(axes_system, "asho").as_deref() != Some("0"),
		end_values: flag(axes_system, "aalh").as_deref() != Some("1"),
		grid: match (flag(grid, "asho").as_deref(), flag(grid, "agst").as_deref()) {
			(Some("1"), Some("1")) => 1,
			(Some("1"), Some("2")) => 2,
			_ => 0,
		},
		trace_step,
		points,
		measures,
		curves,
		scatters,
		relations,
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
	let names: HashMap<u32, String> = function_graphs(objs, ns)
		.filter_map(|(g, e)| Some((id_of(g, ns)?, function_name(g, e, ns))))
		.collect();
	// The first `coord_p` number of each (point, 0 for x or 1 for y), in one pass.
	let mut coordinates: HashMap<(u32, u8), Option<f64>> = HashMap::new();
	for n in objs.elements().filter(|n| ns.is(n, "number")) {
		let (Some(c), &[pid, 1]) = (ns.child(n, "coord_p"), parents(n, ns).as_slice()) else {
			continue;
		};
		if let Some(ty) = ns.text(c, "ty").and_then(|t| t.trim().parse().ok()) {
			let value = ns.text(n, "num").and_then(|t| parse_number(&t));
			coordinates.entry((pid, ty)).or_insert(value);
		}
	}
	let coordinate = |pid: u32, ty: u8| coordinates.get(&(pid, ty)).copied().flatten();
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
				graphs: parents(p, ns).iter().filter_map(|id| names.get(id).cloned()).collect(),
				bounds: [bound("min")?, bound("max")?],
				at: [coordinate(pid, 0)?, coordinate(pid, 1)?],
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
	let next = free_ids(objs, ns, 4)?;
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

/// Graph units against page units: the window over the axes' rectangle (y up in both).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Page {
	pub(crate) win: Window,
	pub(crate) s: [f64; 4],
}

impl Page {
	pub(crate) fn new(win: Option<Window>, surface: Option<[f64; 4]>) -> Page {
		Page {
			win: win.filter(Window::is_valid).unwrap_or(Window::STANDARD),
			s: surface
				.filter(|s| s.iter().all(|v| v.is_finite()) && s[2] > 0.0 && s[3] > 0.0)
				.unwrap_or([33.962_264_150_943_4, 38.691_823_899_371_1, 32.0, 64.0 / 3.0]),
		}
	}

	pub(crate) fn of(objs: Option<&Element>, ns: &Ns) -> Page {
		let (win, surface) = axes_of(objs, ns);
		Page::new(win, surface)
	}

	pub(crate) fn to_page(self, [x, y]: [f64; 2]) -> [f64; 2] {
		let (w, s) = (self.win, self.s);
		[
			s[0] + (x - w.xmin) / (w.xmax - w.xmin) * s[2],
			s[1] + (y - w.ymin) / (w.ymax - w.ymin) * s[3],
		]
	}

	pub(crate) fn to_graph(self, [px, py]: [f64; 2]) -> [f64; 2] {
		let (w, s) = (self.win, self.s);
		[
			w.xmin + (px - s[0]) / s[2] * (w.xmax - w.xmin),
			w.ymin + (py - s[1]) / s[3] * (w.ymax - w.ymin),
		]
	}
}

/// The parametric and polar graphs of a construction.
/// A line attribute (`apth`, `apst`): 0 to 2, 0 when missing.
fn attribute(g: &Element, ns: &Ns, key: &str) -> u8 {
	ns.text(g, key)
		.and_then(|t| t.trim().parse().ok())
		.filter(|v| *v <= 2)
		.unwrap_or(0)
}

/// The graph object of function `name`, of the parametric or polar graph whose first name it is, or of the scatter
/// plot or relation `name`.
fn graph_id(objs: &Element, ns: &Ns, name: &str) -> Option<u32> {
	function_ids(objs, ns, name).map(|ids| ids.0).or_else(|| {
		objs.elements()
			.filter(|g| ns.is(g, "graphp") || ns.is(g, "graphpol") || ns.is(g, "graph_r"))
			.find(|g| {
				ns.text(g, "preu")
					.or_else(|| ns.text(g, "pre"))
					.or_else(|| ns.text(g, "rllb"))
					.is_some_and(|n| sym::same_name(n.trim(), name))
			})
			.and_then(|g| id_of(g, ns))
			.or_else(|| scatter_ids(objs, ns, name).map(|ids| ids.0))
	})
}

fn curves_of(objs: &Element, ns: &Ns, labels: &HashMap<u32, &Element>) -> Vec<ParamGraph> {
	objs.elements()
		.filter_map(|g| {
			let text = |k| ns.text(g, k);
			let (names, exprs, range) = if ns.is(g, "graphp") {
				(
					vec![text("preu")?, text("prev")?],
					vec![text("expu")?, text("expv")?],
					ns.child(g, "graphp_e")?,
				)
			} else if ns.is(g, "graphpol") {
				(vec![text("pre")?], vec![text("exp")?], ns.child(g, "graphpol_e")?)
			} else {
				return None;
			};
			let v = |k| ns.text(range, k).and_then(|t| parse_number(&t));
			let label = id_of(g, ns).and_then(|gid| {
				let l = labels.get(&gid)?;
				let at = ns.child(l, "lbl_gp").or_else(|| ns.child(l, "lbl_gpol"))?;
				let v = |k| ns.text(at, k).and_then(|t| parse_number(&t));
				Some([v("t").or_else(|| v("thta"))?, v("dx")?, v("dy")?])
			});
			Some(ParamGraph {
				names,
				exprs,
				var: text("pvar").unwrap_or_else(|| "t".into()),
				range: [v("tmin")?, v("tmax")?, v("step")?],
				colour: text("alco").and_then(|c| c.trim().parse().ok()).unwrap_or(COLOURS[0].1),
				visible: text("asho").is_none_or(|s| s.trim() != "0"),
				weight: attribute(g, ns, "apth"),
				style: attribute(g, ns, "apst"),
				label,
				id: id_of(g, ns),
			})
		})
		.collect()
}

/// The scatter plots: each `scatter_plot` (`par` the systexpression and the axes) with the two lists its
/// systexpression's expressions name.
fn scatters_of(objs: &Element, ns: &Ns) -> Vec<ScatterPlot> {
	let systems = by_id(objs, ns, "systexpression");
	let exprs = by_id(objs, ns, "expression");
	// Each plot's shown label by the plot's id.
	let labels: HashMap<u32, usize> = objs
		.elements()
		.filter(|e| ns.is(e, "label") && ns.text(e, "asho").is_none_or(|v| v.trim() != "0"))
		.filter_map(|l| {
			let t = ns.child(l, "lbl_sp").and_then(|s| ns.text(s, "t"))?;
			let t = parse_number(&t).filter(|t| t.is_finite() && *t >= 0.0)?;
			Some((*parents(l, ns).first()?, t as usize))
		})
		.collect();
	let list = |id: u32| {
		exprs
			.get(&id)
			.and_then(|e| ns.text(e, "expr"))
			.map(|t| t.trim().to_owned())
	};
	objs.elements()
		.filter(|e| ns.is(e, "scatter_plot"))
		.filter_map(|s| {
			let sys = systems.get(parents(s, ns).first()?)?;
			let [x, y] = parents(sys, ns)[..] else {
				return None;
			};
			Some(ScatterPlot {
				name: ns.text(sys, "lbl").unwrap_or_default().trim().to_owned(),
				x: list(x)?,
				y: list(y)?,
				colour: ns
					.text(s, "acol")
					.and_then(|c| c.trim().parse().ok())
					.unwrap_or(COLOURS[0].1),
				visible: ns.text(s, "asho").is_none_or(|v| v.trim() != "0"),
				id: id_of(s, ns),
				label: id_of(s, ns).and_then(|id| labels.get(&id).copied()),
			})
		})
		.collect()
}

/// The relations: each `graph_r` (`par` the axes and an `expression` in `x,y`).
fn relations_of(objs: &Element, ns: &Ns, page: &Page) -> Vec<Relation> {
	let exprs = by_id(objs, ns, "expression");
	let labels = by_parent(objs, ns, "label");
	let num = |e: &Element, k: &str| ns.text(e, k).and_then(|t| parse_number(&t));
	objs.elements()
		.filter(|g| ns.is(g, "graph_r"))
		.filter_map(|g| {
			let e = parents(g, ns).iter().find_map(|id| exprs.get(id)).copied();
			let text = |el: Option<&Element>, k: &str| {
				el.and_then(|el| ns.text(el, k))
					.map(|t| t.trim().to_owned())
					.filter(|t| !t.is_empty())
			};
			Some(Relation {
				name: text(Some(g), "rllb").or_else(|| text(e, "lbl")).unwrap_or_default(),
				expr: text(e, "expr").or_else(|| text(Some(g), "rlst"))?,
				colour: text(Some(g), "alco")
					.and_then(|c| c.parse().ok())
					.unwrap_or(COLOURS[0].1),
				visible: text(Some(g), "asho").is_none_or(|v| v != "0"),
				id: id_of(g, ns),
				label: id_of(g, ns)
					.and_then(|id| labels.get(&id))
					.filter(|l| text(Some(l), "asho").is_none_or(|v| v != "0"))
					.and_then(|l| Some(page.to_graph([num(l, "x")?, num(l, "y")?]))),
			})
		})
		.collect()
}

/// The ids of scatter plot `name`: the plot, its two expressions and its label.
fn scatter_ids(objs: &Element, ns: &Ns, name: &str) -> Option<(u32, [u32; 2], Option<u32>)> {
	let systems = by_id(objs, ns, "systexpression");
	let plot = objs.elements().filter(|e| ns.is(e, "scatter_plot")).find(|s| {
		parents(s, ns)
			.first()
			.and_then(|p| systems.get(p))
			.and_then(|sys| ns.text(sys, "lbl"))
			.is_some_and(|l| sym::same_name(l.trim(), name))
	})?;
	let pid = id_of(plot, ns)?;
	let [x, y] = parents(systems.get(parents(plot, ns).first()?)?, ns)[..] else {
		return None;
	};
	let label = objs
		.elements()
		.filter(|e| ns.is(e, "label"))
		.find(|l| parents(l, ns) == [pid])
		.and_then(|l| id_of(l, ns));
	Some((pid, [x, y], label))
}

/// Writes scatter plot `name` of lists `x` and `y` as TI 6.3 stores one (Getting Started page 3): two expressions
/// naming the lists, a `systexpression` named `name` of both, the `scatter_plot` over it and the axes, and its label
/// `(x,y)`, hidden as in TI's sample. A plot of that name gets the new lists instead.
fn set_scatter(w: &mut Element, ns: &Ns, name: &str, x: &str, y: &str) -> Result<(), Error> {
	let label = format!("1 1 3 0 0 0 ({x},{y})\n");
	let g = read(w, ns);
	let objs = objs_mut(w, ns)?;
	if let Some((_, lists, lid)) = scatter_ids(objs, ns, name) {
		for (id, list) in lists.into_iter().zip([x, y]) {
			let e = object_mut(objs, ns, id).ok_or_else(|| structure("expression"))?;
			for key in ["expr", "relv", "lbl"] {
				set_text(e, ns, key, list);
			}
		}
		if let Some(l) = lid.and_then(|id| object_mut(objs, ns, id)) {
			set_text(l, ns, "chrs", &label);
		}
		return Ok(());
	}
	let page = Page::new(g.window, g.surface);
	// Plots take TI's colours in turn, as parametric graphs do (the second red, s8, J).
	let colour = COLOURS[g.scatters.len() % COLOURS.len()].1;
	let next = free_ids(objs, ns, 5)?;
	let p = ns.prefix();
	let tail = format!(
		"<{p}:gpid>0</{p}:gpid><{p}:pin>0</{p}:pin><{p}:lhf></{p}:lhf><{p}:dlc></{p}:dlc><{p}:dfc></{p}:dfc><{p}:dbc></{p}:dbc>"
	);
	let mut body = String::new();
	for (i, list) in [x, y].into_iter().enumerate() {
		let l = xml::escape(list);
		body.push_str(&format!(
			"<{p}:expression><{p}:id>{id}</{p}:id><{p}:r_expr></{p}:r_expr><{p}:expr>{l}</{p}:expr><{p}:prms></{p}:prms>\
			<{p}:xtpe>0</{p}:xtpe><{p}:acol>65536</{p}:acol><{p}:relv>{l}</{p}:relv><{p}:lbl>{l}</{p}:lbl>\
			<{p}:stat>73744</{p}:stat>{tail}</{p}:expression>",
			id = next + i as u32,
		));
	}
	let (sid, pid, lid) = (next + 2, next + 3, next + 4);
	// The label's place: TI measures and places labels again on open; the axes' middle is a start.
	let [lx, ly] = page.to_page([
		(page.win.xmin + page.win.xmax) / 2.0,
		(page.win.ymin + page.win.ymax) / 2.0,
	]);
	body.push_str(&format!(
		"<{p}:systexpression><{p}:id>{sid}</{p}:id><{p}:par>{next} {second} </{p}:par><{p}:r_systexpr></{p}:r_systexpr>\
		<{p}:lbl>{n}</{p}:lbl><{p}:stat>16</{p}:stat>{tail}</{p}:systexpression>\
		<{p}:scatter_plot><{p}:id>{pid}</{p}:id><{p}:par>{sid} 1 </{p}:par><{p}:scat_s><{p}:z>0</{p}:z></{p}:scat_s>\
		<{p}:acol>{colour}</{p}:acol><{p}:asho>1</{p}:asho><{p}:adst>0</{p}:adst><{p}:ansy>0</{p}:ansy><{p}:adcn>0</{p}:adcn>\
		<{p}:apac>{apac}</{p}:apac><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:scatter_plot>\
		<{p}:label><{p}:id>{lid}</{p}:id><{p}:par>{pid} </{p}:par><{p}:lbl_sp><{p}:t>2</{p}:t><{p}:dx>0</{p}:dx><{p}:dy>0</{p}:dy>\
		<{p}:pset>0</{p}:pset></{p}:lbl_sp><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>1</{p}:deta><{p}:atta>1</{p}:atta>\
		<{p}:x>{lx}</{p}:x><{p}:y>{ly}</{p}:y><{p}:w>{lw}</{p}:w><{p}:h>2.2138364779874</{p}:h><{p}:atco>{colour}</{p}:atco>\
		<{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho><{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb>\
		<{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:label>",
		second = next + 1,
		n = xml::escape(name),
		// Sixteen -1, ASCII minus, as TI writes them.
		apac = "-1 ".repeat(16),
		chrs = xml::escape(&label),
		lx = ti_number(lx),
		ly = ti_number(ly),
		lw = ti_number((x.chars().count() + y.chars().count() + 3) as f64 * 0.661),
	));
	let parsed = xml::parse(&format!("<objs xmlns:{p}=\"{uri}\">{body}</objs>", uri = ns.uri())).map_err(|error| {
		Error::Xml {
			entry: "Graphs".into(),
			error,
		}
	})?;
	objs.self_closing = false;
	objs.children
		.extend(parsed.root.children.into_iter().filter(|c| c.as_element().is_some()));
	// The entry line's history of plots, as TI keeps it (`*s1**s2*`, s8, J).
	if let Some(tool) = child_mut(w, ns, "fig")
		.and_then(|f| child_mut(f, ns, "tool"))
		.and_then(|t| child_mut(t, ns, "ToolScatterPlotGrapher"))
	{
		let had = ns.text(tool, "shs").unwrap_or_default();
		if !had.contains(&format!("*{name}*")) {
			set_child_text(tool, ns, "shs", &format!("{}*{name}*", had.trim()), &["vis"]);
		}
	}
	Ok(())
}

/// Writes a parametric (two bodies) or polar (one) graph as TI 6.3 does (facts/graphs.md, round 3): its
/// expressions, for a parametric one a `systexpression` of both, the `graphp` or `graphpol` over `range`, and its
/// label at t = 0. Returns the `sym` colour.
fn add_curve(
	w: &mut Element,
	ns: &Ns,
	names: &[String],
	bodies: &[(MathNode, String)],
	range: [f64; 3],
) -> Result<u32, Error> {
	let g = read(w, ns);
	let page = Page::new(g.window, g.surface);
	let polar = names.len() == 1;
	let var = if polar { "θ" } else { "t" };
	// ponytail: TI gave the first parametric and the first polar graph blue after two functions; one sample.
	let same = g.curves.iter().filter(|c| (c.names.len() == 1) == polar).count();
	let (sym_colour, colour) = COLOURS[same % COLOURS.len()];
	let objs = objs_mut(w, ns)?;
	let count = if polar { 3 } else { 5 };
	let next = free_ids(objs, ns, count)?;
	let p = ns.prefix();
	let tail = format!(
		"<{p}:gpid>0</{p}:gpid><{p}:pin>0</{p}:pin><{p}:lhf></{p}:lhf><{p}:dlc></{p}:dlc><{p}:dfc></{p}:dfc><{p}:dbc></{p}:dbc>"
	);
	let mut body = String::new();
	for (i, (name, (_, stored))) in names.iter().zip(bodies).enumerate() {
		let (s, n) = (xml::escape(stored), xml::escape(name));
		body.push_str(&format!(
			"<{p}:expression><{p}:id>{id}</{p}:id><{p}:r_expr></{p}:r_expr><{p}:expr>{s}</{p}:expr><{p}:prms>{var}</{p}:prms>\
			<{p}:xtpe>1</{p}:xtpe><{p}:acol>{colour}</{p}:acol><{p}:relv>{s}</{p}:relv><{p}:lbl>{n}</{p}:lbl>\
			<{p}:stat>8208</{p}:stat>{tail}</{p}:expression>",
			id = next + i as u32,
		));
	}
	let (sid, gid) = if polar { (next, next + 1) } else { (next + 2, next + 3) };
	let lid = gid + 1;
	if !polar {
		body.push_str(&format!(
			"<{p}:systexpression><{p}:id>{sid}</{p}:id><{p}:par>{next} {y} </{p}:par><{p}:r_systexpr></{p}:r_systexpr>\
			<{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>{tail}</{p}:systexpression>",
			y = next + 1,
		));
	}
	let range = range_xml(p, range);
	let escaped: Vec<String> = bodies.iter().map(|b| xml::escape(&b.1).into_owned()).collect();
	let n: Vec<String> = names.iter().map(|n| xml::escape(n).into_owned()).collect();
	let (tag, label_tag, exprs, anchor, label, height) = if polar {
		(
			"graphpol",
			"lbl_gpol",
			format!(
				"<{p}:exp>{}</{p}:exp><{p}:pre>{}</{p}:pre><{p}:pvar>θ</{p}:pvar>",
				escaped[0], n[0]
			),
			format!("<{p}:thta>0</{p}:thta>"),
			curve_label(names, bodies),
			"2.2138364779874",
		)
	} else {
		(
			"graphp",
			"lbl_gp",
			format!(
				"<{p}:expu>{}</{p}:expu><{p}:expv>{}</{p}:expv><{p}:preu>{}</{p}:preu><{p}:prev>{}</{p}:prev><{p}:pvar>t</{p}:pvar>",
				escaped[0], escaped[1], n[0], n[1]
			),
			format!("<{p}:t>0</{p}:t>"),
			curve_label(names, bodies),
			"4.2264150943396",
		)
	};
	let extra = if polar {
		format!("<{p}:apcs>0</{p}:apcs>")
	} else {
		String::new()
	};
	// The label hangs at t = 0: x(0), y(0), or (r(0), 0) for a polar graph.
	let at0 = |b: &MathNode| {
		nspire_math::eval::compile(
			b,
			var,
			&nspire_math::eval::NoEnvironment,
			nspire_math::format::AngleMode::Radian,
		)
		.ok()
		.map(|f| f.eval(0.0))
		.filter(|v| v.is_finite())
		.unwrap_or(0.0)
	};
	let start = if polar {
		[at0(&bodies[0].0), 0.0]
	} else {
		[at0(&bodies[0].0), at0(&bodies[1].0)]
	};
	// TI measures the label again on open; a parametric one shows as two lines in a brace.
	let width = names
		.iter()
		.zip(bodies)
		.map(|(n, b)| (n.chars().count() + 4 + nspire_math::to_linear(&b.0).chars().count()) as f64 * 0.661)
		.fold(0.0, f64::max)
		+ if polar { 0.0 } else { 0.9 };
	let [lx, ly] = page.to_page(start);
	body.push_str(&format!(
		"<{p}:{tag}><{p}:id>{gid}</{p}:id><{p}:par>1 {sid} </{p}:par><{p}:{tag}_e>{range}</{p}:{tag}_e>{exprs}\
		<{p}:alco>{colour}</{p}:alco><{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:adsp>0</{p}:adsp>\
		{extra}<{p}:alps>0</{p}:alps><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:{tag}>\
		<{p}:label><{p}:id>{lid}</{p}:id><{p}:par>{gid} </{p}:par><{p}:{label_tag}>{anchor}<{p}:dx>0</{p}:dx><{p}:dy>0</{p}:dy>\
		</{p}:{label_tag}><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>1</{p}:deta><{p}:atta>1</{p}:atta><{p}:x>{x}</{p}:x>\
		<{p}:y>{y}</{p}:y><{p}:w>{lw}</{p}:w><{p}:h>{height}</{p}:h><{p}:atco>{colour}</{p}:atco><{p}:afon>0</{p}:afon>\
		<{p}:asho>1</{p}:asho><{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr>\
		<{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:label>",
		chrs = xml::escape(&format!("1 1 3 0 0 0 {label}\n")),
		x = ti_number(lx),
		y = ti_number(ly),
		lw = ti_number(width),
	));
	let parsed = xml::parse(&format!("<objs xmlns:{p}=\"{uri}\">{body}</objs>", uri = ns.uri())).map_err(|error| {
		Error::Xml {
			entry: "Graphs".into(),
			error,
		}
	})?;
	objs.self_closing = false;
	objs.children
		.extend(parsed.root.children.into_iter().filter(|c| c.as_element().is_some()));
	let fig = child_mut(w, ns, "fig").ok_or_else(|| structure("gg:fig"))?;
	if let Some(tool) = child_mut(fig, ns, "tool").and_then(|t| child_mut(t, ns, "ToolGrapher")) {
		let (key, after) = if polar { ("pohs", "phs") } else { ("phs", "dhs") };
		let history = format!("{}*{}*", ns.text(tool, key).unwrap_or_default(), names.join(";"));
		set_child_text(tool, ns, key, &history, &["vis", after]);
	}
	Ok(sym_colour)
}

/// The constructor element of a measured number and its kind.
const MEASURES: [(&str, MeasureKind); 3] = [
	("dydx_g", MeasureKind::Slope),
	("intg_g", MeasureKind::Integral),
	("area_gg", MeasureKind::Area),
];

/// dy/dx, integrals and bounded areas: `number`s built with `dydx_g`, `intg_g`, `area_gg` on their graphs and
/// points, each shown by a `text` built on it.
fn measures_of(objs: &Element, ns: &Ns, page: &Page) -> Vec<Measure> {
	let names: HashMap<u32, String> = function_graphs(objs, ns)
		.filter_map(|(g, e)| Some((id_of(g, ns)?, function_name(g, e, ns))))
		.collect();
	let num = |e: &Element, k: &str| ns.text(e, k).and_then(|t| parse_number(&t));
	let position = |e: &Element| Some(page.to_graph([num(e, "x")?, num(e, "y")?]));
	let (point_objs, texts) = (by_id(objs, ns, "point"), by_parent(objs, ns, "text"));
	// A point on a graph or on the x axis keeps its x in `t`; a snapped one only its page position.
	let point = |id: u32| {
		let p = point_objs.get(&id)?;
		let [x, y] = position(p)?;
		let t = ns
			.child(p, "pton_g")
			.or_else(|| ns.child(p, "pton_a"))
			.and_then(|c| num(c, "t"));
		Some([t.unwrap_or(x), y])
	};
	objs.elements()
		.filter(|e| ns.is(e, "number"))
		.filter_map(|n| {
			let kind = MEASURES.iter().find(|m| ns.child(n, m.0).is_some())?.1;
			let par = parents(n, ns);
			let graphs: Vec<String> = par.iter().filter_map(|id| names.get(id).cloned()).collect();
			let points: Vec<[f64; 2]> = par.iter().filter_map(|&id| point(id)).collect();
			let nid = id_of(n, ns)?;
			let at = texts
				.get(&nid)
				.and_then(|t| position(t))
				.or_else(|| points.first().copied())?;
			Some(Measure {
				kind,
				graphs,
				points,
				value: num(n, "num")?,
				at,
			})
		})
		.collect()
}

/// Writes dy/dx, an integral or a bounded area as TI 6.3 does (tns-format, Graphs): its points (`pton_g` on the
/// graph, `pton_a` on the x axis), the `number`, the `text` showing it and, for the last two, the grey hint.
fn add_measure(w: &mut Element, ns: &Ns, m: &Measure) -> Result<(), Error> {
	let g = read(w, ns);
	let page = Page::new(g.window, g.surface);
	let objs = objs_mut(w, ns)?;
	let mut graphs = String::new();
	for name in &m.graphs {
		let (gid, _, _) = function_ids(objs, ns, name).ok_or_else(|| invalid(format!("no graph {name}")))?;
		graphs.push_str(&format!("{gid} "));
	}
	let xaxis = objs
		.elements()
		.find(|e| ns.is(e, "axis") && ns.child(e, "xaxis").is_some())
		.and_then(|e| id_of(e, ns))
		.unwrap_or(2);
	let first = graphs.split(' ').next().unwrap_or_default().to_owned();
	let next = free_ids(objs, ns, 5)?;
	let p = ns.prefix();
	let tail = format!(
		"<{p}:gpid>0</{p}:gpid><{p}:pin>0</{p}:pin><{p}:lhf></{p}:lhf><{p}:dlc></{p}:dlc><{p}:dfc></{p}:dfc><{p}:dbc></{p}:dbc>"
	);
	let mut body = String::new();
	let mut points = String::new();
	for (i, at) in m.points.iter().enumerate() {
		let id = next + i as u32;
		let t = ti_number(at[0]);
		let (par, ctor) = if m.kind == MeasureKind::Integral {
			(
				xaxis.to_string(),
				format!(
					"<{p}:pton_a><{p}:type>1</{p}:type><{p}:t>{t}</{p}:t><{p}:aani>0</{p}:aani><{p}:aanb>0</{p}:aanb>\
					<{p}:sg>0</{p}:sg></{p}:pton_a>"
				),
			)
		} else {
			(
				first.clone(),
				format!(
					"<{p}:pton_g><{p}:t>{t}</{p}:t><{p}:rstv>0</{p}:rstv><{p}:eqnm>1</{p}:eqnm><{p}:gcrx>0</{p}:gcrx>\
					<{p}:gcry>0</{p}:gcry><{p}:aani>0</{p}:aani><{p}:aanb>0</{p}:aanb><{p}:sg>0</{p}:sg></{p}:pton_g>"
				),
			)
		};
		let [x, y] = page.to_page(*at);
		body.push_str(&format!(
			"<{p}:point><{p}:id>{id}</{p}:id><{p}:par>{par} </{p}:par>{ctor}<{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y>\
			<{p}:acol>65536</{p}:acol><{p}:adst>0</{p}:adst><{p}:ansy>0</{p}:ansy><{p}:asho>1</{p}:asho><{p}:aloc>0</{p}:aloc>\
			<{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:point>",
			x = ti_number(x),
			y = ti_number(y),
		));
		points.push_str(&format!("{id} "));
	}
	let nid = next + m.points.len() as u32;
	let tag = MEASURES.iter().find(|k| k.1 == m.kind).map_or("dydx_g", |k| k.0);
	let shown = coordinate_text(m.value);
	let [tx, ty] = page.to_page(m.at);
	// TI measures the text again on open; this is near its width for TI's font.
	let width = 0.704 * shown.chars().count() as f64 + 0.4;
	body.push_str(&format!(
		"<{p}:number><{p}:id>{nid}</{p}:id><{p}:par>{graphs}{points}</{p}:par><{p}:{tag}></{p}:{tag}><{p}:num>{v}</{p}:num>\
		<{p}:cpr>0</{p}:cpr><{p}:anst>0</{p}:anst><{p}:apre>4</{p}:apre><{p}:aloc>0</{p}:aloc><{p}:asho>1</{p}:asho>\
		<{p}:acol>0</{p}:acol><{p}:tge></{p}:tge><{p}:anfc>1</{p}:anfc><{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>{tail}</{p}:number>\
		<{p}:text><{p}:id>{tid}</{p}:id><{p}:par>{nid} </{p}:par><{p}:text_><{p}:dx>0</{p}:dx><{p}:dy>0</{p}:dy><{p}:t>{t}</{p}:t>\
		</{p}:text_><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>1</{p}:deta><{p}:atta>1</{p}:atta><{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y>\
		<{p}:w>{width}</{p}:w><{p}:h>2.2138364779874</{p}:h><{p}:atco>1</{p}:atco><{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho>\
		<{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl>\
		<{p}:stat>0</{p}:stat>{tail}</{p}:text>",
		v = ti_number(m.value),
		tid = nid + 1,
		t = if m.kind == MeasureKind::Slope { "0" } else { "0.5" },
		chrs = xml::escape(&format!("1 1 1 0 0 1 {shown}\n")),
		x = ti_number(tx),
		y = ti_number(ty),
		width = ti_number(width),
	));
	let hint = match m.kind {
		MeasureKind::Slope => None,
		MeasureKind::Integral => Some(("integral_hint", "intg_hint")),
		MeasureKind::Area => Some(("area_hint", "area_gg_hint")),
	};
	if let Some((hint, inner)) = hint {
		body.push_str(&format!(
			"<{p}:{hint}><{p}:id>{hid}</{p}:id><{p}:par>{graphs}{points}{nid} </{p}:par><{p}:{inner}></{p}:{inner}>\
			<{p}:alco>65536</{p}:alco><{p}:afco>12632512</{p}:afco><{p}:apst>0</{p}:apst><{p}:avst>0</{p}:avst>\
			<{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:{hint}>",
			hid = nid + 2,
		));
	}
	let parsed = xml::parse(&format!("<objs xmlns:{p}=\"{uri}\">{body}</objs>", uri = ns.uri())).map_err(|error| {
		Error::Xml {
			entry: "Graphs".into(),
			error,
		}
	})?;
	objs.self_closing = false;
	objs.children
		.extend(parsed.root.children.into_iter().filter(|c| c.as_element().is_some()));
	Ok(())
}

/// The first of `count` new object ids after the largest one; TI's ids are 32 bits.
fn free_ids(objs: &Element, ns: &Ns, count: u32) -> Result<u32, Error> {
	objs.elements()
		.filter_map(|e| id_of(e, ns))
		.max()
		.unwrap_or(0)
		.checked_add(1)
		.filter(|n| n.checked_add(count - 1).is_some())
		.ok_or_else(|| invalid("the page has no free object id"))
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

pub(crate) fn child_mut<'e>(e: &'e mut Element, ns: &Ns, local: &str) -> Option<&'e mut Element> {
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

/// The problem root's Graphs widget at `path`, its namespace and the problem's `sym`; a split-screen table on
/// the page follows the graphs.
pub(crate) fn apply(root: &mut Element, path: [usize; 2], ns: &Ns, edit: GraphsEdit) -> Result<(), Error> {
	apply_edit(root, path, ns, edit)?;
	sync_tables(root, path, ns);
	Ok(())
}

fn apply_edit(root: &mut Element, path: [usize; 2], ns: &Ns, edit: GraphsEdit) -> Result<(), Error> {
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
			let gid = graph_id(objs, ns, &name).ok_or_else(|| invalid(format!("no graph {name}")))?;
			let g = object_mut(objs, ns, gid).ok_or_else(|| structure("graph"))?;
			set_text(g, ns, "asho", if visible { "1" } else { "0" });
			Ok(())
		}
		GraphsEdit::SetAttributes { name, weight, style } => {
			if weight > 2 || style > 2 {
				return Err(invalid("no such line weight or style"));
			}
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			let objs = objs_mut(w, ns)?;
			let gid = graph_id(objs, ns, &name).ok_or_else(|| invalid(format!("no graph {name}")))?;
			let g = object_mut(objs, ns, gid).ok_or_else(|| structure("graph"))?;
			// A scatter plot has dot attributes (`adst`), not line ones.
			if ns.is(g, "scatter_plot") {
				return Err(invalid(format!("{name} has no line attributes")));
			}
			set_text(g, ns, "apth", &weight.to_string());
			set_text(g, ns, "apst", &style.to_string());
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
		GraphsEdit::SetTraceStep(step) => {
			let (trst, trmd) = match step {
				TraceStep::Automatic => ("\u{2212}1".to_owned(), "0"),
				TraceStep::Fixed(s) if s.is_finite() && s > 0.0 => (ti_number(s), "1"),
				TraceStep::Fixed(_) => return Err(invalid("the trace step must be a positive number")),
				TraceStep::Decimal => ("0.1".to_owned(), "2"),
			};
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			let fig = child_mut(w, ns, "fig").ok_or_else(|| structure("Graphs page without gg:fig"))?;
			set_child_text(fig, ns, "trst", &trst, &["mode"]);
			set_child_text(fig, ns, "trmd", trmd, &["trst"]);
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
		GraphsEdit::AddParametric { x, y, range, slot } => {
			add_curve_edit(root, path, ns, (&["x", "y"], slot), vec![x, y], range)
		}
		GraphsEdit::AddPolar { r, range, slot } => add_curve_edit(root, path, ns, (&["r"], slot), vec![r], range),
		GraphsEdit::SetRelation { name, relation } => set_relation(root, path, ns, name, &relation),
		GraphsEdit::SetCurve { name, exprs, range } => {
			check_range(range)?;
			let bodies = stored_bodies(exprs)?;
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			let (names, colour) = set_curve(w, ns, &name, &bodies, range)?;
			let var = if names.len() == 1 { "θ" } else { "t" };
			for (name, (e, _)) in names.iter().zip(&bodies) {
				let mut v = Variable::new(name, VarKind::Function, &nspire_math::to_linear(e));
				v.params = Some(var.into());
				sym::set(root, &v)?;
				set_sym_colour(root, name, colour);
			}
			Ok(())
		}
		GraphsEdit::AddMeasure(m) => {
			let (graphs, points) = match m.kind {
				MeasureKind::Slope => (1, 1),
				MeasureKind::Integral => (1, 2),
				MeasureKind::Area => (2, 2),
			};
			let finite = m
				.points
				.iter()
				.flatten()
				.chain(&m.at)
				.chain([&m.value])
				.all(|v| v.is_finite());
			if m.graphs.len() != graphs || m.points.len() != points || !finite {
				return Err(invalid("not a measurement"));
			}
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			add_measure(w, ns, &m)
		}
		GraphsEdit::SetScatter { name, x, y } => {
			for n in [&name, &x, &y] {
				if !sym::valid_name(n) {
					return Err(invalid(format!("{n:?} is not a name")));
				}
			}
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			set_scatter(w, ns, &name, &x, &y)
		}
		GraphsEdit::SetAxes(shown) => {
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			set_axes_view(objs_mut(w, ns)?, ns, Some(shown), None);
			Ok(())
		}
		GraphsEdit::SetEndValues(shown) => {
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			set_axes_view(objs_mut(w, ns)?, ns, None, Some(shown));
			Ok(())
		}
		GraphsEdit::SetGrid(style) => {
			if style > 2 {
				return Err(invalid("no such grid"));
			}
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			let objs = objs_mut(w, ns)?;
			let grid = child_mut(objs, ns, "grid").ok_or_else(|| structure("Graphs page without gg:grid"))?;
			// TI: No Grid agst 0, asho 0, stat 16; Dot Grid agst 1, Lined Grid agst 2, both asho 1, stat 0 (s7, I).
			set_text(grid, ns, "agst", &style.to_string());
			set_text(grid, ns, "asho", if style == 0 { "0" } else { "1" });
			set_text(grid, ns, "stat", if style == 0 { "16" } else { "0" });
			Ok(())
		}
		GraphsEdit::DeleteAll => {
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			let g = read(w, ns);
			let objs = objs_mut(w, ns)?;
			// A new page's objects are 1 to 21; TI keeps those, its grid and window too (s7, I).
			objs.children
				.retain(|n| n.as_element().is_none_or(|e| id_of(e, ns).is_some_and(|id| id <= 21)));
			set_axes_view(objs, ns, None, Some(true));
			let names = g
				.functions
				.iter()
				.map(|f| f.name.clone())
				.chain(g.curves.into_iter().flat_map(|c| c.names))
				.chain(g.relations.into_iter().map(|r| r.name));
			for name in names.collect::<Vec<_>>() {
				sym::remove(root, &name);
			}
			Ok(())
		}
		GraphsEdit::SetTableSettings { start, step } => {
			// TI's messages (tblt 215, 216).
			if !start.is_finite() {
				return Err(invalid("Only real number values are allowed for start value."));
			}
			if !step.is_finite() || step == 0.0 {
				return Err(invalid("Only real number values are allowed for step size."));
			}
			let card = root.element_mut(&[path[0]]).ok_or_else(|| structure("card"))?;
			let mut found = false;
			for w in card.children.iter_mut().filter_map(Node::as_element_mut) {
				if function_table(w).is_none() {
					continue;
				}
				let Some(ft) = sub_mut(w, "functiontable") else {
					continue;
				};
				let prefix = ft.name.split_once(':').map_or("", |(p, _)| p).to_owned();
				let fns = Ns::fixed(&prefix, "urn:TI.FunctionTable");
				set_text(ft, &fns, "defaultIndependantStartValue", &table_number(start));
				set_text(ft, &fns, "defaultIndependantStepValue", &table_number(step));
				found = true;
			}
			if found {
				Ok(())
			} else {
				Err(invalid("no table beside the page"))
			}
		}
		GraphsEdit::LinkTable => {
			let card = root.element(&[path[0]]).ok_or_else(|| structure("card"))?;
			let variant = card
				.elements()
				.filter(|w| function_table(w).is_some())
				.find_map(|w| field(w, "variant"))
				.ok_or_else(|| invalid("no table beside the page"))?;
			let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
			set_child_text(w, ns, "variant", variant.trim(), &["value"]);
			Ok(())
		}
	}
}

/// A table setting as TI writes it: `13.` for a whole number (s8, J), else as in the construction.
fn table_number(v: f64) -> String {
	let s = ti_number(v);
	if v.fract() == 0.0 && !s.contains(['.', 'e', 'E']) {
		s + "."
	} else {
		s
	}
}

/// The axes' `asho` and `aalh` with the texts of their end values (`axisval`) and tick steps (`axistic`): Hide Axes
/// hides all of them (`asho` 0), Hide Axes End Values sets `aalh` 1 and the end values' `stat` 16 (s7, I).
fn set_axes_view(objs: &mut Element, ns: &Ns, axes: Option<bool>, ends: Option<bool>) {
	let of_kind = |kind: &str| -> Vec<u32> {
		objs.elements()
			.filter(|e| ns.is(e, "number") && ns.child(e, kind).is_some())
			.filter_map(|e| id_of(e, ns))
			.collect()
	};
	let (ends_ids, ticks) = (of_kind("axisval"), of_kind("axistic"));
	for e in objs.children.iter_mut().filter_map(Node::as_element_mut) {
		if ns.is(e, "axes_system") {
			if let Some(shown) = axes {
				set_text(e, ns, "asho", if shown { "1" } else { "0" });
			}
			if let Some(shown) = ends {
				set_text(e, ns, "aalh", if shown { "0" } else { "1" });
			}
			continue;
		}
		let p = parents(e, ns);
		let end = p.len() == 1 && ends_ids.contains(&p[0]);
		if !ns.is(e, "text") || !(end || p.len() == 1 && ticks.contains(&p[0])) {
			continue;
		}
		if let Some(shown) = axes {
			set_text(e, ns, "asho", if shown { "1" } else { "0" });
		}
		if let (Some(shown), true) = (ends, end) {
			set_text(e, ns, "stat", if shown { "0" } else { "16" });
		}
	}
}

/// The names a new parametric (`["x", "y"]`) or polar (`["r"]`) graph gets (`x1`, `y1`): index `slot` if it is
/// free for every prefix among the problem's variables and the page's graphs, or with no slot the first free index.
pub fn curve_names(variables: &[String], page: &Graphs, prefixes: &[&str], slot: Option<u32>) -> Option<Vec<String>> {
	let used = |n: &str| {
		variables.iter().any(|t| sym::same_name(t, n))
			|| page.functions.iter().any(|f| sym::same_name(&f.name, n))
			|| page.curves.iter().flat_map(|c| &c.names).any(|c| sym::same_name(c, n))
	};
	let free = |i: &u32| (1..=99).contains(i) && prefixes.iter().all(|p| !used(&format!("{p}{i}")));
	let index = match slot {
		Some(i) => Some(i).filter(free)?,
		None => (1..=99).find(free)?,
	};
	Some(prefixes.iter().map(|p| format!("{p}{index}")).collect())
}

/// A new parametric or polar graph under the slot's index or the first one free for every prefix (`x1`, `y1`), and
/// its variables.
fn add_curve_edit(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	(prefixes, slot): (&[&str], Option<u32>),
	exprs: Vec<MathNode>,
	range: [f64; 3],
) -> Result<(), Error> {
	check_range(range)?;
	let taken: Vec<String> = sym::read(root).into_iter().map(|v| v.name).collect();
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let names = curve_names(&taken, &read(w, ns), prefixes, slot).ok_or_else(|| invalid("no free graph name"))?;
	let bodies = stored_bodies(exprs)?;
	let colour = add_curve(w, ns, &names, &bodies, range)?;
	let var = if names.len() == 1 { "θ" } else { "t" };
	for (name, (e, _)) in names.iter().zip(&bodies) {
		let mut v = Variable::new(name, VarKind::Function, &nspire_math::to_linear(e));
		v.params = Some(var.into());
		sym::set(root, &v)?;
		set_sym_colour(root, name, colour);
	}
	Ok(())
}

/// Whether `relation` is one TI graphs: `=`, `<`, `≤`, `>` or `≥` between expressions with no unknown but x and y.
pub fn is_relation(relation: &MathNode) -> bool {
	use nspire_math::BinaryOp::{Eq, Ge, Gt, Le, Lt, Sub};
	struct Y;
	impl nspire_math::eval::Environment for Y {
		fn variable(&self, name: &str) -> Option<nspire_math::eval::Value> {
			name.eq_ignore_ascii_case("y")
				.then_some(nspire_math::eval::Value::Number(nspire_math::eval::Num::Approx(0.5)))
		}
	}
	match relation {
		MathNode::Binary {
			op: Eq | Lt | Le | Gt | Ge,
			lhs,
			rhs,
		} => {
			let body = MathNode::Binary {
				op: Sub,
				lhs: lhs.clone(),
				rhs: rhs.clone(),
			};
			nspire_math::eval::compile(&body, "x", &Y, nspire_math::format::AngleMode::Radian).is_ok()
		}
		_ => false,
	}
}

/// [`GraphsEdit::SetRelation`]: a new relation in TI's form (s8, K) or new text for an existing one.
fn set_relation(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	name: Option<String>,
	relation: &MathNode,
) -> Result<(), Error> {
	use nspire_math::BinaryOp::Eq;
	if !is_relation(relation) {
		return Err(invalid("Invalid Input"));
	}
	let typed = nspire_math::to_linear(relation);
	let stored = nspire_math::edit::Editor::from_node(relation).template_text();
	check_text(&typed)?;
	check_text(&stored)?;
	let equation = matches!(relation, MathNode::Binary { op: Eq, .. });
	let taken: Vec<String> = sym::read(root).into_iter().map(|v| v.name).collect();
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let g = read(w, ns);
	let win = g.window.unwrap_or(Window::STANDARD);
	// TI's step for an inequality: a fiftieth of the x range (s8, K).
	let step = ti_number((win.xmax - win.xmin) / 50.0);
	let flags = if equation { 1 } else { 7 };
	let fill = |colour: u32| if equation { 268_435_199 } else { colour };
	let existing = name
		.as_deref()
		.and_then(|n| g.relations.iter().find(|r| sym::same_name(&r.name, n)));
	let (name, colour) = match existing {
		Some(r) => {
			let (name, gid, alco) = (r.name.clone(), r.id.ok_or_else(|| structure("graph_r"))?, r.colour);
			let objs = objs_mut(w, ns)?;
			let eid = object_mut(objs, ns, gid)
				.map(|g| parents(g, ns))
				.and_then(|p| p.get(1).copied())
				.ok_or_else(|| structure("graph_r"))?;
			// The general form a new relation gets: TI's classification of the old text no longer holds.
			let e = object_mut(objs, ns, eid).ok_or_else(|| structure("relation"))?;
			for (k, v) in [("expr", typed.as_str()), ("relv", &stored), ("xtpe", "4")] {
				set_text(e, ns, k, v);
			}
			let gr = object_mut(objs, ns, gid).ok_or_else(|| structure("relation"))?;
			for (k, v) in [
				("rlst", stored.as_str()),
				("expr", &stored),
				("rlfl", &flags.to_string()),
				("cful", ""),
				("type", "0"),
				("afco", &fill(alco).to_string()),
			] {
				set_text(gr, ns, k, v);
			}
			if let Some(range) = child_mut(gr, ns, "graph_rg") {
				set_text(range, ns, "step", &step);
			}
			if let Some(l) = objs
				.children
				.iter_mut()
				.filter_map(Node::as_element_mut)
				.find(|l| ns.is(l, "label") && parents(l, ns).first() == Some(&gid))
			{
				set_text(l, ns, "chrs", &format!("1 1 3 0 0 0 {typed}\n"));
			}
			(name, COLOURS.iter().find(|c| c.1 == alco).map_or(COLOURS[0].0, |c| c.0))
		}
		None => {
			let free = |n: &String| {
				!taken.iter().any(|t| sym::same_name(t, n)) && !g.relations.iter().any(|r| sym::same_name(&r.name, n))
			};
			let name = match name {
				Some(n) if free(&n) => n,
				Some(n) => return Err(invalid(format!("{n} is already defined"))),
				None => (1..=99)
					.map(|i| format!("rel{i}"))
					.find(free)
					.ok_or_else(|| invalid("no free graph name"))?,
			};
			let (sym_colour, colour) = COLOURS[g.relations.len() % COLOURS.len()];
			let page = Page::new(g.window, g.surface);
			let objs = objs_mut(w, ns)?;
			let eid = free_ids(objs, ns, 3)?;
			let (gid, lid) = (eid + 1, eid + 2);
			let p = ns.prefix();
			let tail = format!(
				"<{p}:gpid>0</{p}:gpid><{p}:pin>0</{p}:pin><{p}:lhf></{p}:lhf><{p}:dlc></{p}:dlc><{p}:dfc></{p}:dfc><{p}:dbc></{p}:dbc>"
			);
			let (t, s, n) = (xml::escape(&typed), xml::escape(&stored), xml::escape(&name));
			// The label right of centre under the x axis, one row lower for each relation before it; TI places it
			// again on open.
			let [lx, ly] = page.to_page([win.xmin + 0.65 * (win.xmax - win.xmin), 0.0]);
			let ly = ly - 3.0 * g.relations.len() as f64;
			let body = format!(
				"<{p}:expression><{p}:id>{eid}</{p}:id><{p}:r_expr></{p}:r_expr><{p}:expr>{t}</{p}:expr><{p}:prms>x,y</{p}:prms>\
				<{p}:xtpe>4</{p}:xtpe><{p}:acol>{colour}</{p}:acol><{p}:relv>{s}</{p}:relv><{p}:lbl>{n}</{p}:lbl>\
				<{p}:stat>8208</{p}:stat>{tail}</{p}:expression>\
				<{p}:graph_r><{p}:id>{gid}</{p}:id><{p}:par>1 {eid} </{p}:par><{p}:graph_rg><{p}:step>{step}</{p}:step>\
				<{p}:nmpt>49</{p}:nmpt></{p}:graph_rg><{p}:rllb>{n}</{p}:rllb><{p}:rlst>{s}</{p}:rlst><{p}:rlfl>{flags}</{p}:rlfl>\
				<{p}:arls>255</{p}:arls><{p}:rlmp>0</{p}:rlmp><{p}:clab></{p}:clab><{p}:cful></{p}:cful><{p}:lbpf>1</{p}:lbpf>\
				<{p}:cnct>0</{p}:cnct><{p}:expr>{s}</{p}:expr><{p}:pref></{p}:pref><{p}:type>0</{p}:type><{p}:alco>{colour}</{p}:alco>\
				<{p}:afco>{fill}</{p}:afco><{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:alas>2</{p}:alas>\
				<{p}:adsc>0</{p}:adsc><{p}:alps>0</{p}:alps><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:graph_r>\
				<{p}:label><{p}:id>{lid}</{p}:id><{p}:par>{gid} </{p}:par><{p}:lbl_gr><{p}:t>0</{p}:t><{p}:dx>0</{p}:dx>\
				<{p}:dy>0</{p}:dy><{p}:pset>0</{p}:pset><{p}:eqnm>1</{p}:eqnm></{p}:lbl_gr><{p}:chrs>{chrs}</{p}:chrs>\
				<{p}:deta>1</{p}:deta><{p}:atta>1</{p}:atta><{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y><{p}:w>{lw}</{p}:w>\
				<{p}:h>2.9182389937107</{p}:h><{p}:atco>{colour}</{p}:atco><{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho>\
				<{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb>\
				<{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tail}</{p}:label>",
				// TI's step for an inequality: a fiftieth of the x range (s8, K).
				fill = fill(colour),
				chrs = xml::escape(&format!("1 1 3 0 0 0 {typed}\n")),
				x = ti_number(lx),
				y = ti_number(ly),
				lw = ti_number(typed.chars().count() as f64 * 0.661),
			);
			let parsed =
				xml::parse(&format!("<objs xmlns:{p}=\"{uri}\">{body}</objs>", uri = ns.uri())).map_err(|error| {
					Error::Xml {
						entry: "Graphs".into(),
						error,
					}
				})?;
			objs.self_closing = false;
			objs.children
				.extend(parsed.root.children.into_iter().filter(|c| c.as_element().is_some()));
			(name, sym_colour)
		}
	};
	let mut v = Variable::new(&name, VarKind::Function, &typed);
	v.params = Some("x,y".into());
	sym::set(root, &v)?;
	set_sym_colour(root, &name, colour);
	Ok(())
}

/// Bodies with their stored form (templates spelled out), both checked as document text.
fn stored_bodies(exprs: Vec<MathNode>) -> Result<Vec<(MathNode, String)>, Error> {
	let mut bodies = Vec::new();
	for e in exprs {
		let stored = nspire_math::edit::Editor::from_node(&e).template_text();
		check_text(&stored)?;
		check_text(&nspire_math::to_linear(&e))?;
		bodies.push((e, stored));
	}
	Ok(bodies)
}

/// A parametric or polar graph's label: `r1(θ)=…`, or `system(x1(t)=…,y1(t)=…)`.
fn curve_label(names: &[String], bodies: &[(MathNode, String)]) -> String {
	let var = if names.len() == 1 { "θ" } else { "t" };
	let rows: Vec<String> = names
		.iter()
		.zip(bodies)
		.map(|(n, b)| format!("{n}({var})={}", nspire_math::to_linear(&b.0)))
		.collect();
	match rows.as_slice() {
		[one] => one.clone(),
		_ => format!("system({})", rows.join(",")),
	}
}

/// Redefines the parametric or polar graph whose first name is `name` in place: its expressions, the graph's
/// bodies and range, and its label. Returns its names and `sym` colour.
fn set_curve(
	w: &mut Element,
	ns: &Ns,
	name: &str,
	bodies: &[(MathNode, String)],
	range: [f64; 3],
) -> Result<(Vec<String>, u32), Error> {
	let objs = objs_mut(w, ns)?;
	let g = objs
		.elements()
		.filter(|g| ns.is(g, "graphp") || ns.is(g, "graphpol"))
		.find(|g| {
			ns.text(g, "preu")
				.or_else(|| ns.text(g, "pre"))
				.is_some_and(|n| sym::same_name(&n, name))
		})
		.ok_or_else(|| invalid(format!("no graph {name}")))?;
	let polar = ns.is(g, "graphpol");
	let keys: &[&str] = if polar { &["pre"] } else { &["preu", "prev"] };
	let names: Vec<String> = keys.iter().filter_map(|k| ns.text(g, k)).collect();
	let gid = id_of(g, ns).ok_or_else(|| structure("graph id"))?;
	let colour = ns
		.text(g, "alco")
		.and_then(|c| c.trim().parse::<u32>().ok())
		.unwrap_or(COLOURS[0].1);
	// A polar graph is built on its expression; a parametric one on a `systexpression` of two.
	let built_on = parents(g, ns).get(1).copied();
	let expr_ids = if polar {
		built_on.into_iter().collect()
	} else {
		let systems = by_id(objs, ns, "systexpression");
		built_on
			.and_then(|s| systems.get(&s).map(|s| parents(s, ns)))
			.unwrap_or_default()
	};
	let label = by_parent(objs, ns, "label").get(&gid).and_then(|l| id_of(l, ns));
	if names.len() != bodies.len() || expr_ids.len() != bodies.len() {
		return Err(structure("a parametric or polar graph without its expressions"));
	}
	for (id, (_, stored)) in expr_ids.iter().zip(bodies) {
		if let Some(e) = object_mut(objs, ns, *id) {
			set_text(e, ns, "expr", stored);
			set_text(e, ns, "relv", stored);
		}
	}
	let g = object_mut(objs, ns, gid).ok_or_else(|| structure("graph"))?;
	let keys: &[&str] = if polar { &["exp"] } else { &["expu", "expv"] };
	for (k, (_, stored)) in keys.iter().zip(bodies) {
		set_text(g, ns, k, stored);
	}
	let [t0, t1, step] = range;
	if let Some(e) = child_mut(g, ns, if polar { "graphpol_e" } else { "graphp_e" }) {
		for (k, v) in [
			("step", ti_number(step)),
			("nmpt", nmpt(range).to_string()),
			("tmin", ti_number(t0)),
			("tmax", ti_number(t1)),
		] {
			set_text(e, ns, k, &v);
		}
	}
	if let Some(l) = label.and_then(|l| object_mut(objs, ns, l)) {
		set_text(l, ns, "chrs", &format!("1 1 3 0 0 0 {}\n", curve_label(&names, bodies)));
	}
	Ok((names, COLOURS.iter().find(|c| c.1 == colour).map_or(colour, |c| c.0)))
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
	let next = free_ids(objs, ns, 3)?;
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
pub(crate) fn set_window(w: &mut Element, ns: &Ns, win: Window) -> Result<(), Error> {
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

/// The most function-table columns read or written; a page with more graphs tabulates the first ones.
pub const MAX_TABLE_COLUMNS: usize = 99;

/// A Graphs page's split-screen table: a `tabulator` widget beside it that shows its function table
/// (`showingLnS` 0), one column `name(var):=body` per graph in construction order (TI 6.3, `s5/dump/d-table`).
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionTable {
	/// `defaultIndependantStartValue`: the first row's x.
	pub start: f64,
	/// `defaultIndependantStepValue`: x from one row to the next.
	pub step: f64,
	/// The dependent columns.
	pub columns: Vec<TableColumn>,
}

/// A dependent column of a [`FunctionTable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableColumn {
	/// The graph's name (`f1`).
	pub name: String,
	/// Its variable (`x`, `t`, `θ`).
	pub var: String,
	/// Its body in linear form (`sin(x)`).
	pub body: String,
	/// `color`: the `sym` colour with its lowest bit flipped (254 for blue, 16711681 for red, as TI writes them).
	pub colour: u32,
}

impl TableColumn {
	fn formula(&self) -> String {
		format!("{}({}):={}", self.name, self.var, self.body)
	}
}

fn field(e: &Element, local: &str) -> Option<String> {
	e.elements().find(|c| c.local_name() == local).map(Element::text)
}

fn sub<'e>(e: &'e Element, local: &str) -> Option<&'e Element> {
	e.elements().find(|c| c.local_name() == local)
}

fn sub_mut<'e>(e: &'e mut Element, local: &str) -> Option<&'e mut Element> {
	e.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|c| c.local_name() == local)
}

/// The function table `w` shows, when it is a `tabulator` widget showing one; `None` for a spreadsheet.
pub fn function_table(w: &Element) -> Option<FunctionTable> {
	if w.attr("type").as_deref() != Some("tabulator") || field(w, "showingLnS")?.trim() != "0" {
		return None;
	}
	let ft = sub(w, "functiontable")?;
	let number = |local| {
		field(ft, local)
			.and_then(|t| parse_number(&t))
			.filter(|v| v.is_finite())
	};
	let columns = sub(ft, "table")
		.and_then(|t| sub(t, "columns"))
		.into_iter()
		.flat_map(Element::elements)
		.filter_map(|c| {
			let formula = field(c, "formula")?;
			// TI's later saves write `=f1(x):=sin(x)` (session H, out-rt).
			let (head, body) = formula.trim().strip_prefix('=').unwrap_or(&formula).split_once(":=")?;
			let (name, var) = head
				.trim()
				.strip_suffix(')')?
				.split_once('(')
				.filter(|(n, _)| !n.trim().is_empty())?;
			let colour = sub(c, "columnSpecifics")
				.and_then(|s| field(s, "color"))
				.and_then(|t| t.trim().parse().ok())
				.unwrap_or(COLOURS[0].0 ^ 1);
			Some(TableColumn {
				name: name.trim().into(),
				var: var.trim().into(),
				body: body.trim().into(),
				colour,
			})
		})
		.take(MAX_TABLE_COLUMNS)
		.collect();
	Some(FunctionTable {
		start: number("defaultIndependantStartValue").unwrap_or(0.0),
		step: number("defaultIndependantStepValue")
			.filter(|&s| s != 0.0)
			.unwrap_or(1.0),
		columns,
	})
}

/// The columns a table of page `g` shows: every named graph, x1 before y1, in construction order.
fn table_columns(g: &Graphs) -> Vec<TableColumn> {
	let linear = |e: &str| nspire_math::parse(e).map_or_else(|_| e.to_owned(), |n| nspire_math::to_linear(&n));
	// The construction's colour is one red step off the `sym` colour, the table's one blue step.
	let column = |name: &str, var: &str, body: &str, colour: u32| TableColumn {
		name: name.into(),
		var: var.into(),
		body: linear(body),
		colour: colour ^ 0x01_0001,
	};
	let mut cols: Vec<(u32, TableColumn)> = g
		.functions
		.iter()
		.filter(|f| !f.name.is_empty())
		.map(|f| (f.id.unwrap_or(u32::MAX), column(&f.name, "x", &f.expr, f.colour)))
		.collect();
	for c in &g.curves {
		for (n, e) in c.names.iter().zip(&c.exprs) {
			cols.push((c.id.unwrap_or(u32::MAX), column(n, &c.var, e, c.colour)));
		}
	}
	cols.sort_by_key(|(id, _)| *id);
	cols.into_iter().map(|(_, c)| c).take(MAX_TABLE_COLUMNS).collect()
}

/// TI's function-table columns: the independent one, one per graph, then an empty one.
fn table_column_elements(ft: &Ns, columns: &[TableColumn]) -> Element {
	let t = |local: &str, text: &str| ft.text_element(local, text);
	let base = |ty: &str, nv: &str| {
		Element::new(&ft.name("column"))
			.attr_with("type", ty)
			.child_with(t("columnWidthNative", "70"))
			.child_with(t("columnWidth", "68"))
			.child_with(t("columnCharWidth", "8.000000"))
			.child_with(t("columnFlags", "0"))
			.child_with(t("nvColumnWidth", nv))
	};
	let dependent = "function table dependant column";
	let mut all = Element::new(&ft.name("columns"))
		.child_with(base("function table independant column", "45").child_with(t("autoSize", "1")));
	for c in columns {
		let mut specifics = Element::new(&ft.name("columnSpecifics"))
			.child_with(t("scrollDelta", "0"))
			.child_with(t("color", &c.colour.to_string()));
		// Seven `askCell`s 1 to 7 on every column TI wrote; their use is not known.
		for i in 1..=7 {
			specifics = specifics.child_with(t("askCell", &i.to_string()));
		}
		all = all.child_with(
			base(dependent, "0")
				.child_with(t("formula", &c.formula()))
				.child_with(specifics),
		);
	}
	all.child_with(base(dependent, "0"))
}

impl crate::Document {
	/// A split-screen table for the Graphs page on `pane`, to paste beside it ([`crate::Edit::PasteApp`]).
	///
	/// # Errors
	/// [`Error::InvalidEdit`] when `pane` holds no Graphs page.
	pub fn function_table_clip(&self, pane: crate::PaneId) -> Result<crate::AppClip, Error> {
		let p = self.pane(pane)?;
		let super::App::Graphs(g) = p.app()? else {
			return Err(invalid("not a Graphs page"));
		};
		// A GUID the document holds: pasting gives the table a fresh one.
		let guid = field(p.element(), "guid")
			.filter(|g| !g.trim().is_empty())
			.unwrap_or_else(|| "0".repeat(32));
		let mut w = super::new_widget(&super::NewApp::Lists, &guid)?;
		let ns = Ns::fixed("tb", "urn:tabulator");
		set_text(&mut w, &ns, "showingLnS", "0");
		// TI's pair with the page ([`GraphsEdit::LinkTable`]): the page's own when it has one, else the time of the
		// split in seconds, as TI writes it.
		let variant = field(p.element(), "variant")
			.map(|v| v.trim().to_owned())
			.filter(|v| !v.is_empty())
			.unwrap_or_else(|| {
				std::time::SystemTime::now()
					.duration_since(std::time::UNIX_EPOCH)
					.map_or(1, |d| d.as_secs())
					.to_string()
			});
		set_child_text(&mut w, &ns, "variant", &variant, &["value"]);
		set_table_columns(&mut w, &table_columns(&g))?;
		Ok(crate::AppClip {
			widget: w,
			files: Vec::new(),
		})
	}
}

/// Shows the `tabulator` widget `w` as its function table (`showingLnS` 0) or as its cells (TI run 9).
pub(crate) fn show_table(w: &mut Element, ns: &Ns, table: bool) -> Result<(), Error> {
	let s = child_mut(w, ns, "showingLnS").ok_or_else(|| structure("Lists page without showingLnS"))?;
	s.set_text(if table { "0" } else { "1" });
	Ok(())
}

/// Sets the dependent columns of the function table in the `tabulator` widget `w`; an empty one follows them.
pub(crate) fn set_table_columns(w: &mut Element, columns: &[TableColumn]) -> Result<(), Error> {
	if columns.len() > MAX_TABLE_COLUMNS {
		return Err(invalid(format!("a table shows at most {MAX_TABLE_COLUMNS} functions")));
	}
	let ft = Ns::fixed("tb", "urn:TI.FunctionTable");
	let table = sub_mut(w, "functiontable")
		.and_then(|f| child_mut(f, &ft, "table"))
		.ok_or_else(|| structure("function table"))?;
	table.children = vec![Node::Element(table_column_elements(&ft, columns))];
	Ok(())
}

/// Rewrites the columns of the split-screen tables on the Graphs page's card (`path[0]`) when its graphs changed,
/// so a table never holds a definition the page no longer has.
fn sync_tables(root: &mut Element, path: [usize; 2], ns: &Ns) {
	let Some(card) = root.element_mut(&[path[0]]) else {
		return;
	};
	// Most pages have no table: read the page only for one.
	if !card.elements().any(|w| function_table(w).is_some()) {
		return;
	}
	let Some(g) = card.element(&[path[1]]).map(|w| read(w, ns)) else {
		return;
	};
	let wanted = table_columns(&g);
	for w in card.children.iter_mut().filter_map(Node::as_element_mut) {
		if function_table(w).is_none_or(|t| t.columns == wanted) {
			continue;
		}
		let Some(ft) = sub_mut(w, "functiontable") else {
			continue;
		};
		let prefix = ft.name.split_once(':').map_or("", |(p, _)| p).to_owned();
		let fns = Ns::fixed(&prefix, "urn:TI.FunctionTable");
		if let Some(table) = sub_mut(ft, "table") {
			table.children = vec![Node::Element(table_column_elements(&fns, &wanted))];
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn numbers_as_ti_writes_them() {
		assert_eq!(
			parse_number("\u{2212}1.9984014443253\u{F000}\u{2212}13"),
			Some(-1.998_401_444_325_3e-13)
		);
		assert_eq!(
			parse_number("1.9984014443253\u{F000}\u{2212}13"),
			Some(1.998_401_444_325_3e-13)
		);
		assert_eq!(parse_number("1.9984014443253\u{2212}13"), Some(1.998_401_444_325_3e-13));
		assert_eq!(parse_number("2.5+20"), Some(2.5e20));
		assert_eq!(parse_number("\u{2212}6.6666666666667"), Some(-6.666_666_666_666_7));
		assert_eq!(parse_number("\u{2212}"), None);
	}

	/// A new page inside a problem root, with `extra` objects appended to its construction.
	fn page_with(extra: &str) -> (Element, Ns) {
		let w = new_widget("g").expect("a new page");
		let mut root = xml::parse(&format!("<r><s>{}</s></r>", w.to_xml()))
			.expect("parses")
			.root;
		let page = root.element_mut(&[0, 0]).expect("page");
		let ns = crate::AppKind::Graphs.ns(page).expect("namespace");
		let p = ns.prefix().to_owned();
		let parsed = xml::parse(&format!("<objs xmlns:{p}=\"{}\">{extra}</objs>", ns.uri())).expect("objects parse");
		objs_mut(page, &ns)
			.expect("objects")
			.children
			.extend(parsed.root.children);
		(root, ns)
	}

	#[test]
	fn ids_at_the_top_of_their_range_refuse_new_objects() {
		let (mut root, ns) = page_with(&format!("<gg:text><gg:id>{}</gg:id></gg:text>", u32::MAX - 1));
		let function = GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: nspire_math::parse("x").expect("parses"),
		};
		assert!(apply(&mut root, [0, 0], &ns, function).is_err());
		let polar = GraphsEdit::AddPolar {
			r: nspire_math::parse("θ").expect("parses"),
			range: CURVE_RANGE,
			slot: None,
		};
		assert!(apply(&mut root, [0, 0], &ns, polar).is_err());
	}

	/// Row 52 of the review: each point's numbers were found by a scan of the whole page.
	#[test]
	fn many_analyze_points_read_in_linear_time() {
		let n = 4000;
		let objects: String = (0..n)
			.map(|i| {
				let id = 100 + 3 * i;
				let number = |k: u32, ty: u32, v: u32| {
					format!(
						"<gg:number><gg:id>{k}</gg:id><gg:par>{id} 1 </gg:par><gg:coord_p><gg:ty>{ty}</gg:ty></gg:coord_p>\
						<gg:num>{v}</gg:num></gg:number>"
					)
				};
				format!(
					"<gg:point><gg:id>{id}</gg:id><gg:par>9 </gg:par><gg:pgrng><gg:min>0</gg:min><gg:max>1</gg:max>\
					<gg:poi>1</gg:poi></gg:pgrng></gg:point>{}{}",
					number(id + 1, 0, i),
					number(id + 2, 1, 2 * i)
				)
			})
			.collect();
		let (mut root, ns) = page_with(&objects);
		let page = root.element_mut(&[0, 0]).expect("page");
		let start = nspire_test::CpuInstant::now();
		let g = read(page, &ns);
		// A scan of the page per point made this about 1.6e8 element checks.
		assert!(
			start.elapsed() < std::time::Duration::from_secs(5),
			"{:?}",
			start.elapsed()
		);
		assert_eq!(g.points.len(), n as usize);
		assert_eq!(g.points[7].at, [7.0, 14.0]);
	}

	/// TI's own scatter plot (Getting Started page 3, the fields that matter) reads as `s1` of its two lists; a plot
	/// whose systexpression lacks a list is skipped.
	#[test]
	fn tis_relations_are_read() {
		// TI's forms of `x^2+y^2=9` and the inequality `y>x^2` (s8, K), trimmed to the fields read.
		let rel = |eid: u32, gid: u32, name: &str, typed: &str, stored: &str, colour: u32, shown: u8| {
			format!(
				"<gg:expression><gg:id>{eid}</gg:id><gg:r_expr></gg:r_expr><gg:expr>{typed}</gg:expr><gg:prms>x,y</gg:prms>\
				<gg:xtpe>4</gg:xtpe><gg:acol>{colour}</gg:acol><gg:relv>{stored}</gg:relv><gg:lbl>{name}</gg:lbl>\
				<gg:stat>8208</gg:stat></gg:expression><gg:graph_r><gg:id>{gid}</gg:id><gg:par>1 {eid} </gg:par>\
				<gg:graph_rg><gg:step>0.1308996938996</gg:step><gg:nmpt>49</gg:nmpt></gg:graph_rg><gg:rllb>{name}</gg:rllb>\
				<gg:rlst>{stored}</gg:rlst><gg:rlfl>1</gg:rlfl><gg:cful>cir_center(0,0,3)</gg:cful><gg:expr>{stored}</gg:expr>\
				<gg:type>0</gg:type><gg:alco>{colour}</gg:alco><gg:afco>268435199</gg:afco><gg:asho>{shown}</gg:asho>\
				</gg:graph_r>"
			)
		};
		// rel1's label where TI put it; rel2's is hidden.
		let label = |id: u32, par: u32, shown: u8| {
			format!(
				"<gg:label><gg:id>{id}</gg:id><gg:par>{par} </gg:par><gg:lbl_gr><gg:t>0</gg:t></gg:lbl_gr>\
				<gg:x>54.725</gg:x><gg:y>49.3089622641509</gg:y><gg:asho>{shown}</gg:asho></gg:label>"
			)
		};
		let objects = format!(
			"{}{}{}{}<gg:graph_r><gg:id>40</gg:id><gg:par>1 99 </gg:par></gg:graph_r>",
			rel(30, 31, "rel1", "x^2+y^2=9", "x^(2)+y^(2)=9", 65791, 1),
			label(32, 31, 1),
			rel(33, 34, "rel2", "y&gt;x^2", "y&gt;x^(2)", 16646144, 0),
			label(35, 34, 0),
		);
		let (mut root, ns) = page_with(&objects);
		let page = root.element_mut(&[0, 0]).expect("page");
		let mut g = read(page, &ns);
		let at = g.relations[0].label.take().expect("rel1's label");
		let back = Page::new(g.window, g.surface).to_page(at);
		assert!(
			(back[0] - 54.725).abs() < 1e-9 && (back[1] - 49.308_962_264_150_9).abs() < 1e-9,
			"{back:?}"
		);
		assert_eq!(
			g.relations,
			[
				Relation {
					name: "rel1".into(),
					expr: "x^2+y^2=9".into(),
					colour: 65791,
					visible: true,
					id: Some(31),
					label: None,
				},
				Relation {
					name: "rel2".into(),
					expr: "y>x^2".into(),
					colour: 16646144,
					visible: false,
					id: Some(34),
					label: None,
				},
			],
			"a graph_r without its expression is skipped"
		);
		let show = GraphsEdit::SetVisible {
			name: "REL2".into(),
			visible: true,
		};
		apply(&mut root, [0, 0], &ns, show).expect("shown");
		let page = root.element_mut(&[0, 0]).expect("page");
		assert!(read(page, &ns).relations[1].visible);
	}

	#[test]
	fn a_relation_ti_classified_is_redefined_in_the_general_form() {
		// TI's own `y>x^2` (s8, K): solved for y, a parabola.
		let objects = "<gg:expression><gg:id>33</gg:id><gg:expr>y&gt;x^2</gg:expr><gg:prms>x,y</gg:prms><gg:xtpe>3</gg:xtpe>\
			<gg:acol>16646144</gg:acol><gg:relv>x^(2)</gg:relv><gg:lbl>rel2</gg:lbl></gg:expression><gg:graph_r><gg:id>34</gg:id>\
			<gg:par>1 33 </gg:par><gg:graph_rg><gg:step>0.1</gg:step><gg:nmpt>49</gg:nmpt></gg:graph_rg><gg:rllb>rel2</gg:rllb>\
			<gg:rlst>y&gt;x^(2)</gg:rlst><gg:rlfl>7</gg:rlfl><gg:cful>par_vtx_x(1,0,0)</gg:cful><gg:expr>x^2</gg:expr>\
			<gg:type>2</gg:type><gg:alco>16646144</gg:alco><gg:afco>16646144</gg:afco><gg:asho>1</gg:asho></gg:graph_r>";
		let (mut root, ns) = page_with(objects);
		// The problem's variables go first, as in a document.
		root.children.insert(0, Node::Element(Element::new("sym")));
		let set = |root: &mut Element, text: &str| {
			let edit = GraphsEdit::SetRelation {
				name: Some("rel2".into()),
				relation: nspire_math::parse(text).expect("parses"),
			};
			apply(root, [1, 0], &ns, edit).expect("redefined");
			let xml = root.to_xml();
			let field = |k: &str| {
				let gr = &xml[xml.find("<gg:graph_r>").expect("graph_r")..];
				let at = gr.find(&format!("<gg:{k}>")).expect(k) + k.len() + 5;
				gr[at..at + gr[at..].find('<').expect("end")].to_owned()
			};
			["rlfl", "afco", "type", "cful", "expr", "step"].map(field)
		};
		assert_eq!(
			set(&mut root, "x^2+y^2=4"),
			["1", "268435199", "0", "", "x^(2)+y^(2)=4", "0.4"]
		);
		assert_eq!(set(&mut root, "y<x"), ["7", "16646144", "0", "", "y&lt;x", "0.4"]);
		let xml = root.to_xml();
		assert!(
			xml.contains("<gg:expr>y&lt;x</gg:expr><gg:prms>x,y</gg:prms><gg:xtpe>4</gg:xtpe>"),
			"{xml}"
		);
		assert!(xml.contains("<gg:relv>y&lt;x</gg:relv>"), "{xml}");
	}

	#[test]
	fn tis_scatter_plot_is_read() {
		let expr = |id: u32, list: &str| {
			format!(
				"<gg:expression><gg:id>{id}</gg:id><gg:r_expr></gg:r_expr><gg:expr>{list}</gg:expr><gg:prms></gg:prms>\
				<gg:xtpe>0</gg:xtpe><gg:acol>65536</gg:acol><gg:relv>{list}</gg:relv><gg:lbl>{list}</gg:lbl></gg:expression>"
			)
		};
		let plot = |sys: u32, id: u32, name: &str, pars: &str| {
			format!(
				"<gg:systexpression><gg:id>{sys}</gg:id><gg:par>{pars}</gg:par><gg:r_systexpr></gg:r_systexpr>\
				<gg:lbl>{name}</gg:lbl><gg:stat>16</gg:stat></gg:systexpression><gg:scatter_plot><gg:id>{id}</gg:id>\
				<gg:par>{sys} 1 </gg:par><gg:scat_s><gg:z>0</gg:z></gg:scat_s><gg:acol>65791</gg:acol><gg:asho>1</gg:asho>\
				<gg:adst>0</gg:adst></gg:scatter_plot>"
			)
		};
		let objects = format!(
			"{}{}{}{}",
			expr(60, "xcoord"),
			expr(61, "ycoord"),
			plot(62, 63, "s1", "60 61 "),
			plot(70, 71, "s2", "60 ")
		);
		let (mut root, ns) = page_with(&objects);
		let page = root.element_mut(&[0, 0]).expect("page");
		let g = read(page, &ns);
		assert_eq!(
			g.scatters,
			[ScatterPlot {
				name: "s1".into(),
				x: "xcoord".into(),
				y: "ycoord".into(),
				colour: COLOURS[0].1,
				visible: true,
				id: Some(63),
				label: None,
			}]
		);
		let attributes = GraphsEdit::SetAttributes {
			name: "s1".into(),
			weight: 1,
			style: 1,
		};
		assert!(
			apply(&mut root, [0, 0], &ns, attributes).is_err(),
			"a scatter plot has no line"
		);
		let hide = GraphsEdit::SetVisible {
			name: "S1".into(),
			visible: false,
		};
		apply(&mut root, [0, 0], &ns, hide).expect("hidden");
		let page = root.element_mut(&[0, 0]).expect("page");
		assert!(!read(page, &ns).scatters[0].visible);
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
