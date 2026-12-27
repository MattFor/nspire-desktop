//! The Graphs page: the window drawn with cairo (axes, tick marks, end values, the functions in their colours)
//! with each function's label in 2D, and TI's entry line `f1(x)=` over the top. Enter defines the function in the
//! page and as the problem's variable and hides the entry line; Ctrl+G shows it again with the next free name. Up
//! and Down step through the functions, the box beside the name shows or hides the graph. Functions are compiled
//! on the problem's CAS thread with its variables, so Calculator definitions work; what the numeric compiler cannot
//! do the CAS simplifies first. A drag pans, the Zoom items and Window Settings change the window, Graph Trace
//! walks a point along a function, Analyze Graph finds zeros, extrema, intersections and inflections and measures
//! dy/dx, integrals and bounded areas. Parametric and polar graphs are drawn and entered too.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_cas::{Cas, Definition};
use nspire_doc::apps::{
	App, CURVE_RANGE, Conditions, ConicPart, GRID_COLOUR, Graphs, GraphsEdit, Interest, Look, MAX_EQUATIONS,
	MAX_POINTS, Measure, MeasureKind, PALETTE, PointOfInterest, Scale, TraceStep, Window, curve_names, function_label,
	function_table, graph_label, graph_settings, palette_colour, shown_colour, with_digits,
};
use nspire_doc::{Edit, Layout, PaneId};
use nspire_math::chars::to_unicode;
use nspire_math::eval::{CompiledFunction, Environment, EvalError, Slot, UserFunction, Value};
use nspire_math::format::{AngleMode, DisplayDigits};
use nspire_math::{BinaryOp, MathNode};
use nspire_plot::Viewport;

use super::editor::{DocTab, WeakTab};
use super::functable;
use super::geometry::{self, GeometryView};
use super::mathview::{MathEdit, MathView};
use super::pictures::Pictures;
use crate::model::func::TooSlow;

mod conic;
mod diffeq;
mod dots;
mod follow;
mod image;
mod label;
mod pathplot;
mod pick;
mod sampling;
mod sequence;
mod template;
use diffeq::DiffEqs;
pub(crate) use dots::dot;
pub use pathplot::PathKind;
use sampling::{Formula, Kept, Pieces, Points, Shape};
use sequence::Sequence;
pub(super) use sequence::{KeptSequence, with_sequences};
use template::TemplateRow;

/// The page is laid out at 150 % of the handheld's pixels (`zoom::BASE`); ticks and marks are sized in handheld
/// pixels.
pub(super) const HANDHELD: f64 = 1.5;

/// Analyze Graph's points and measured numbers the page shows, each kind: a foreign document can hold any number,
/// and each gets a label. The rest stay in the document.
// shortcut: past 200 results the page shows the first 200 only; no class page comes near it.
const MAX_MARKS: usize = 200;

/// One function as the page draws it.
struct Curve {
	name: String,
	/// The body in `x`.
	body: MathNode,
	/// `None`: the theme's text colour (TI's black, readable on a dark theme too).
	colour: Option<gdk::RGBA>,
	visible: bool,
	/// Line weight and style (`Function::weight`, `Function::style`).
	weight: u8,
	style: u8,
	compiled: Option<Arc<CompiledFunction>>,
	too_slow: TooSlow,
	label: MathView,
	/// Where the label hangs: `[t, dx, dy]` from the page (`Function::label`).
	anchor: Option<[f64; 3]>,
	/// The graph object's id: Trace's Up and Down follow construction order.
	id: u32,
	drawn: Rc<Kept<Pieces>>,
}

/// A parametric or polar graph as drawn.
struct ParamCurve {
	/// `x1` and `y1`, or `r1`.
	names: Vec<String>,
	/// Their bodies in `var`.
	bodies: Vec<MathNode>,
	/// `t` or `θ`.
	var: String,
	/// First and last value of `var` and TI's step.
	range: [f64; 3],
	colour: Option<gdk::RGBA>,
	visible: bool,
	weight: u8,
	style: u8,
	compiled: Vec<Option<Arc<CompiledFunction>>>,
	too_slow: TooSlow,
	/// Where the label hangs: `[t, dx, dy]` (`ParamGraph::label`).
	anchor: Option<[f64; 3]>,
	label: MathView,
	/// The graph object's id.
	id: u32,
	/// θ's unit: the document's angle, which the body is compiled in too (TI's Graphing Angle Auto follows it).
	angle: AngleMode,
	drawn: Rc<Kept<Points>>,
}

impl ParamCurve {
	/// The curve's point at `t`, once compiled.
	fn at(&self, t: f64) -> Option<(f64, f64)> {
		curve_point(&self.compiled, t, self.angle)
	}

	/// The curve as drawn, in graph units; `None` breaks the line.
	fn points(&self) -> Rc<Points> {
		self.drawn.last().map(|d| d.1).unwrap_or_default()
	}

	/// 8 samples for each of TI's steps, 8 to 4096: a document's range can be anything.
	fn samples(&self) -> usize {
		let [t0, t1, step] = self.range;
		((t1 - t0) / step * 8.0).abs().clamp(8.0, 4096.0) as usize
	}

	/// The `t` whose point is nearest pixel `(px, py)`: the nearest sample, then a golden-section search beside it
	/// (Trace arriving from another graph, as TI does).
	fn nearest(&self, vp: &Viewport, (px, py): (f64, f64)) -> Option<f64> {
		let [t0, t1, _] = self.range;
		let gap = |t: f64| {
			self.at(t).map_or(f64::INFINITY, |(x, y)| {
				let (cx, cy) = vp.to_px(x, y);
				(cx - px).hypot(cy - py)
			})
		};
		let n = self.samples();
		let t_of = |i: usize| t0 + (t1 - t0) * i as f64 / n as f64;
		let best = (0..=n)
			.map(|i| (i, gap(t_of(i))))
			.filter(|(_, d)| d.is_finite())
			.fold(None, |b: Option<(usize, f64)>, (i, d)| match b {
				Some((_, bd)) if bd <= d => b,
				_ => Some((i, d)),
			})?
			.0;
		let (mut a, mut b) = (t_of(best.saturating_sub(1)), t_of((best + 1).min(n)));
		let r = (5f64.sqrt() - 1.0) / 2.0;
		for _ in 0..40 {
			let (c, d) = (b - r * (b - a), a + r * (b - a));
			if gap(c) <= gap(d) {
				b = d;
			} else {
				a = c;
			}
		}
		Some((a + b) / 2.0)
	}
}

/// A scatter plot as drawn: its dots, the pairs of the two lists where both hold a number.
struct Scatter {
	/// `s1`.
	name: String,
	/// The lists by name.
	x: String,
	y: String,
	colour: Option<gdk::RGBA>,
	visible: bool,
	points: Vec<(f64, f64)>,
	/// The shown label `(xs,ys)` and the dot (from 0) it hangs at.
	label: Option<(usize, gtk::Label)>,
	/// The graph object's id.
	id: u32,
}

/// A relation in x and y as drawn: the zero line of `lhs − rhs`, and for an inequality the region where it holds.
struct Relation {
	/// `rel1`.
	name: String,
	/// The relation as typed.
	text: String,
	/// `lhs − rhs`.
	body: MathNode,
	/// `Eq`, or the inequality's operator.
	op: nspire_math::BinaryOp,
	colour: Option<gdk::RGBA>,
	visible: bool,
	weight: u8,
	style: u8,
	/// `lhs − rhs` in x with y in its slot, once compiled, and the sampling thread's own; one with problem variables
	/// comes from the CAS thread.
	compiled: Option<(Formula, Arc<Mutex<Formula>>)>,
	/// It reads no variable of the problem.
	closed: bool,
	angle: AngleMode,
	drawn: Rc<Kept<Shape>>,
	/// The graph object's id.
	id: u32,
	/// Its label `x²+y²=9` and the label's top left corner in graph units (`nspire_doc::apps::Relation::label`).
	label: MathView,
	anchor: Option<[f64; 2]>,
}

impl Relation {
	/// `x^2+y^2=9` or `y>x^2`; `None` for anything else. A long one takes time: the parts of `old`, the same relation
	/// before a reload, are used again.
	fn parse(
		r: &nspire_doc::apps::Relation,
		colour: Option<gdk::RGBA>,
		angle: AngleMode,
		old: Option<Relation>,
	) -> Option<Relation> {
		if let Some(o) = old.filter(|o| o.text == r.expr && o.colour == colour && o.angle == angle) {
			return Some(Relation {
				anchor: r.label,
				weight: r.weight,
				style: r.style,
				visible: r.visible,
				id: r.id.unwrap_or(0),
				compiled: o.compiled.filter(|_| o.closed),
				..o
			});
		}
		let typed = nspire_math::parse(&r.expr).ok()?;
		let (op, body) = nspire_doc::apps::relation_body(&typed)?;
		let label = MathView::new(Some(&nspire_doc::apps::relation_label(&r.name, &typed)));
		let rgb = shown_colour(r.colour);
		if rgb != 0 {
			label.add_css_class(&format!("graph-{rgb:06x}"));
		}
		let compiled = compile_relation(&body, &nspire_math::eval::NoEnvironment, angle);
		Some(Relation {
			closed: compiled.is_some(),
			compiled,
			angle,
			label,
			anchor: r.label,
			name: r.name.clone(),
			text: r.expr.clone(),
			weight: r.weight,
			style: r.style,
			drawn: Rc::default(),
			id: r.id.unwrap_or(0),
			body,
			op,
			colour,
			visible: r.visible,
		})
	}

	/// `lhs − rhs` at `(x, y)`; NaN until it is compiled.
	fn value(&self, x: f64, y: f64) -> f64 {
		let here = self.compiled.as_ref().map(|c| &c.0);
		here.map_or(f64::NAN, |f| sampling::value(f, x, y))
	}

	/// Its line as drawn last, in pixels of `vp`.
	fn lines(&self, vp: &Viewport) -> Vec<Vec<(f64, f64)>> {
		let Some((at, shape)) = self.drawn.last() else {
			return Vec::new();
		};
		let here = |&(x, y): &(f64, f64)| {
			let (x, y) = at.from_px(x, y);
			vp.to_px(x, y)
		};
		shape.line.iter().map(|l| l.iter().map(here).collect()).collect()
	}

	/// The point of its line beside pixel `p`, in pixels, by Newton's steps.
	fn settle(&self, vp: &Viewport, p: (f64, f64)) -> Option<(f64, f64)> {
		const H: f64 = 1e-3;
		let f = |x: f64, y: f64| {
			let (x, y) = vp.from_px(x, y);
			self.value(x, y)
		};
		let (mut x, mut y) = p;
		for _ in 0..20 {
			let v = f(x, y);
			let gx = (f(x + H, y) - f(x - H, y)) / (2.0 * H);
			let gy = (f(x, y + H) - f(x, y - H)) / (2.0 * H);
			let g = gx * gx + gy * gy;
			if !(v.is_finite() && g.is_finite()) {
				return None;
			}
			if g == 0.0 {
				break;
			}
			(x, y) = (x - v * gx / g, y - v * gy / g);
			if v * v <= g * 1e-18 {
				break;
			}
		}
		((x - p.0).hypot(y - p.1) < 4.0 * HANDHELD).then_some((x, y))
	}

	/// Whether its line passes within `reach` pixels of `(px, py)`: `lhs − rhs` changes sign around it.
	fn near(&self, vp: &Viewport, (px, py): (f64, f64), reach: f64) -> bool {
		let around = Viewport {
			window: Window {
				xmin: vp.from_px(px - reach, 0.0).0,
				xmax: vp.from_px(px + reach, 0.0).0,
				ymin: vp.from_px(0.0, py + reach).1,
				ymax: vp.from_px(0.0, py - reach).1,
			},
			width: 2.0 * reach,
			height: 2.0 * reach,
		};
		let (values, _) = sampling::grid(|x, y| self.value(x, y), &around, reach / 4.0);
		let signs = values.iter().filter(|v| v.is_finite()).map(|v| *v < 0.0);
		signs.clone().any(|s| s) && signs.clone().any(|s| !s)
	}
}

/// The point on a sequence's first term (`acol` 98304).
const FIRST_TERM: gdk::RGBA = gdk::RGBA::new(0.0, 0.5, 0.0, 1.0);

/// A relation's `lhs − rhs` as a function of x with y in a slot, for the window's thread and for the sampling one.
fn compile_relation(
	body: &MathNode,
	env: &dyn Environment,
	angle: AngleMode,
) -> Option<(Formula, Arc<Mutex<Formula>>)> {
	let formula = || {
		let y = Slot::default();
		let f = nspire_math::eval::compile_with(body, "x", &[("y", y.clone())], env, angle).ok()?;
		Some((Arc::new(f), y))
	};
	Some((formula()?, Arc::new(Mutex::new(formula()?))))
}

/// What Graph Trace is on: a function (an index into `curves`), a parametric or polar graph (into `params`), a
/// sequence (into `sequences`) or a solution curve.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
	Function(usize),
	Curve(usize),
	Sequence(usize),
	Solution(usize),
	Relation(usize),
}

/// What the entry line defines.
#[derive(Clone, Copy, PartialEq)]
enum EntryKind {
	/// `f1(x)=`.
	Function,
	/// `x1(t)=` over `y1(t)=`.
	Parametric,
	/// `r1(θ)=`.
	Polar,
	/// `s1` with `x←` over `y←`, two lists by name.
	Scatter,
	/// `rel1(x,y)`: a relation or an inequality.
	Relation,
	/// `u1(n)=` over `Initial Terms:=`.
	Sequence,
	/// `p1` with `x←` over `y←`, two sequences by name.
	Custom,
	/// `e1`: a relation from an equation template, its coefficients in fields.
	Template,
	/// `y1'=` over its initial conditions.
	DiffEq,
}

/// What stands in the entry line without Enter.
#[derive(Clone)]
pub(super) struct Typed {
	kind: EntryKind,
	/// The number of a graph that is there already; else the line has the next free one.
	slot: Option<u32>,
	/// The template's equation.
	equation: &'static str,
	/// [`GraphsView::fields`].
	fields: Vec<String>,
	/// A differential equation with the others and their initial conditions.
	draft: Option<diffeq::Draft>,
}

/// What a click on the drawing does.
#[derive(Clone, Copy, PartialEq)]
enum Tool {
	/// A drag pans.
	Pointer,
	/// Zoom – In (0.5) or Out (2): the click is the new middle.
	Zoom(f64),
	/// Zoom – Box: the first corner, once clicked.
	Box(Option<(f64, f64)>),
	/// An Analyze Graph item: the graphs picked (indices into `curves`) and the lower bound, once clicked.
	Analyze {
		kind: Analysis,
		graphs: [Option<usize>; 2],
		lower: Option<f64>,
	},
	/// An Analyze Conics item: a click picks the conic, for a number a second one its place.
	Conic(ConicPart),
	/// Actions ▸ Select ▸ Image: a click selects a picture behind the page, a drag moves or resizes it.
	Image,
	/// Actions ▸ Hide/Show: hidden graphs show faint, a click hides or shows one.
	HideShow,
	/// Actions ▸ Attributes: a click on a graph asks for its line weight and style.
	Attributes,
	/// Actions ▸ Set Conditions: a click on a graph asks when it shows, and for its colours.
	Conditions,
}

/// Where an arrow key moves the pointer of a page's tool: 5 handheld pixels, 1 with Shift. It starts in the middle.
pub(crate) fn step_pointer(
	area: &gtk::DrawingArea,
	from: Option<(f64, f64)>,
	key: gdk::Key,
	state: gdk::ModifierType,
) -> Option<(f64, f64)> {
	use gdk::Key;
	let (dx, dy) = match key {
		Key::Left | Key::KP_Left => (-1.0, 0.0),
		Key::Right | Key::KP_Right => (1.0, 0.0),
		Key::Up | Key::KP_Up => (0.0, -1.0),
		Key::Down | Key::KP_Down => (0.0, 1.0),
		_ => return None,
	};
	let step = HANDHELD
		* if state.contains(gdk::ModifierType::SHIFT_MASK) {
			1.0
		} else {
			5.0
		};
	let (w, h) = (f64::from(area.width()), f64::from(area.height()));
	let (x, y) = from.unwrap_or((w / 2.0, h / 2.0));
	Some(((x + dx * step).clamp(0.0, w), (y + dy * step).clamp(0.0, h)))
}

/// The pointer that the arrow keys move, in the page's text colour.
pub(crate) fn draw_cross(cr: &gtk::cairo::Context, fg: &gdk::RGBA, (x, y): (f64, f64)) {
	let (x, y, arm) = (x.round() + 0.5, y.round() + 0.5, 8.0 * HANDHELD);
	cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), 1.0);
	// Bolder than the axes, or it is lost on them.
	cr.set_line_width(1.5 * HANDHELD);
	cr.set_dash(&[], 0.0);
	for (dx, dy) in [(arm, 0.0), (0.0, arm)] {
		cr.move_to(x - dx, y - dy);
		cr.line_to(x + dx, y + dy);
	}
	let _ = cr.stroke();
}

/// The multiple of `step` that is a `pixel` long at least: closer dots lie on each other and cost a value each.
fn apart(step: f64, pixel: f64) -> f64 {
	step * (pixel / step).ceil().max(1.0)
}

/// A graph's line (Actions ▸ Attributes): thin, medium or thick; continuous, dotted or dashed. `hover` doubles it.
// shortcut: widths and dash lengths are matched to TI's screenshots by eye.
pub(crate) fn pen(cr: &gtk::cairo::Context, weight: u8, style: u8, hover: bool) {
	// TI's lines are 1, 3 and 5 pixels wide; its dots are squares, two apart, and its dashes three long.
	let w = HANDHELD * f64::from(1 + 2 * weight.min(2)) * if hover { 2.0 } else { 1.0 };
	cr.set_line_width(w);
	cr.set_line_cap(gtk::cairo::LineCap::Butt);
	match style {
		1 => cr.set_dash(&[w, 2.0 * w], 0.0),
		2 => cr.set_dash(&[3.0 * w, 2.0 * w], 0.0),
		_ => cr.set_dash(&[], 0.0),
	}
}

/// An Analyze Graph item.
#[derive(Clone, Copy, PartialEq)]
enum Analysis {
	/// Zero, Minimum, Maximum, Intersection, Inflection.
	Point(Interest),
	/// dy/dx.
	Slope,
	/// Integral.
	Integral,
	/// Bounded Area.
	Area,
}

impl Analysis {
	fn two_graphs(self) -> bool {
		matches!(self, Analysis::Point(Interest::Intersection) | Analysis::Area)
	}
}

impl Tool {
	/// Whether hidden graphs show faint while the tool is on.
	fn shows_hidden(self) -> bool {
		matches!(self, Tool::HideShow | Tool::Conditions)
	}

	/// What Analyze Graph asks for next (`[str: phoenix/geog]` 625-629).
	fn prompt(self) -> Option<&'static str> {
		let Tool::Analyze { kind, graphs, lower } = self else {
			return None;
		};
		Some(match (graphs, lower) {
			([None, _], _) => "graph?",
			([Some(_), None], _) if kind.two_graphs() => "2nd graph?",
			_ if kind == Analysis::Slope => "position?",
			(_, None) => "lower bound?",
			_ => "upper bound?",
		})
	}
}

/// TI's message when Analyze Graph finds nothing between the bounds (`[str: phoenix/geog]` 424-428).
fn not_found(kind: Interest) -> String {
	let what = match kind {
		Interest::Inflection => "inflection",
		k => k.name(),
	};
	format!("No {what} found within the specified bounds")
}

/// A Graphs pane. Clones share it.
#[derive(Clone)]
pub struct GraphsView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Overlay,
	/// The drawing.
	pub area: gtk::DrawingArea,
	/// The geometry on the page, over the drawing; none on a page that shows no Graphing view.
	figure: RefCell<Option<GeometryView>>,
	/// Told after each reload: a Geometry page that shows this one as its analytic window.
	on_reload: RefCell<Option<Box<dyn Fn()>>>,
	/// The entry line: its row, and the second row of a parametric entry.
	entry_box: gtk::Box,
	/// The entry line's row: box, prompt, expression.
	pub entry_row: gtk::Box,
	template: TemplateRow,
	diffeq: DiffEqs,
	/// Automatically hide plot labels, and the graph under the pointer while it is on.
	hide_labels: Cell<bool>,
	/// The thread that makes pictures of curves and relations, and whether a redraw leaves them all to it.
	sampling: RefCell<Option<sampling::Job>>,
	slow: Cell<bool>,
	/// Where each graph's label is, and the one a drag moves with its place before.
	label_spots: RefCell<Vec<label::Spot>>,
	/// The graphs, by id, that Attributes gave another look than the usual one.
	looks: RefCell<HashMap<u32, Look>>,
	label_drag: RefCell<Option<(label::Spot, (f64, f64))>>,
	under: RefCell<Option<String>>,
	/// Automatically find points of interest: Trace names a zero or an extremum it passes.
	find_points: Cell<bool>,
	/// Display Digits of the page's coordinates.
	digits: Cell<DisplayDigits>,
	/// The second row of a parametric entry: `y1(t)=` and its expression.
	row2: gtk::Box,
	/// A parametric or polar entry's last row: `0≤t≤6.28 tstep=0.13`, three fields.
	range_row: gtk::Box,
	/// tmin, tmax and tstep.
	pub range_fields: [gtk::Entry; 3],
	/// `≤t≤` and `tstep=` (θ for a polar entry).
	range_marks: [gtk::Label; 2],
	/// The range the fields show, exactly: a field left as shown keeps its value (6.28 stays 2π).
	range: Cell<[f64; 3]>,
	/// `y1(t)=`.
	pub prompt2: gtk::Label,
	/// The body of `y1(t)`.
	pub entry2: MathEdit,
	/// What the entry line defines.
	kind: Cell<EntryKind>,
	/// Parametric and polar graphs.
	params: RefCell<Vec<ParamCurve>>,
	/// Scatter plots.
	scatters: RefCell<Vec<Scatter>>,
	relations: RefCell<Vec<Relation>>,
	sequences: RefCell<Vec<Sequence>>,
	conics: RefCell<Vec<conic::Mark>>,
	pictures: Rc<Pictures>,
	/// Trace ▸ Path Plot on the page, and what Path Setup sets.
	path: RefCell<Option<pathplot::PathPlot>>,
	path_setup: Cell<pathplot::PathSetup>,
	/// The circle or conic whose number waits for its place, and the way its radius goes.
	conic_pick: RefCell<Option<(String, nspire_geo::Pt)>>,
	/// Trace Step.
	trace_step: Cell<TraceStep>,
	/// The step Zoom – Decimal replaced; a later zoom brings it back, as TI does (it keeps it in memory only).
	before_decimal: Cell<TraceStep>,
	/// The last window that was typed, dragged or zoomed to by a click, and the window of the last other zoom item.
	user_window: Cell<Option<Window>>,
	preset: Cell<Option<Window>>,
	/// Shows or hides the function in the entry line.
	pub check: gtk::CheckButton,
	/// `f1(x)=`.
	pub prompt: gtk::Label,
	/// The expression.
	pub entry: MathEdit,
	/// End values, tick labels, axis names and function labels over the drawing.
	marks: gtk::Fixed,
	end_labels: [gtk::Label; 6],
	/// The names at the ends of the axes.
	axis_names: [gtk::Label; 2],
	tab: WeakTab,
	pane: PaneId,
	/// [`DocTab::app_number`] of the pane.
	number: Option<u64>,
	window: Cell<Window>,
	/// The axes' rectangle on the page (page units): its size gives the page unit and the aspect.
	surface: Cell<Option<[f64; 4]>>,
	/// The page's scale: 1 but on pages of older versions.
	scale: Cell<f64>,
	tool: Cell<Tool>,
	/// The pointer over the drawing, for Zoom – Box's rectangle.
	pointer: Cell<Option<(f64, f64)>>,
	/// The arrow keys moved the pointer last: the page draws it.
	by_key: Cell<bool>,
	/// Where the mouse is: GTK reports one that rests again after each change under it.
	mouse: Cell<(f64, f64)>,
	/// Graph Trace: the traced graph and x, or t for a parametric or polar graph.
	trace: Cell<Option<(Target, f64)>>,
	/// Where the last trace was: Graph Trace starts there again, as TI does.
	last_trace: Cell<Option<(Target, f64)>>,
	/// Trace on a relation: its point in graph units and the way of Right in pixels.
	on_line: Cell<nspire_plot::Place>,
	/// Trace All: the trace's x on every function graph at once.
	trace_all: Cell<bool>,
	/// `x=`, or `t=` / `θ=` beside the typed trace position.
	trace_prompt: gtk::Label,
	/// `f1: ( 0.3 , 0.2955 )` at the bottom right while tracing.
	trace_label: gtk::Label,
	/// `zero`, `maximum` beside a point Trace snapped to.
	trace_tip: gtk::Label,
	/// What Trace snapped to.
	snapped: Cell<Option<nspire_plot::Interest>>,
	/// `x=` for a typed trace position.
	pub trace_entry: gtk::Box,
	trace_x: gtk::Entry,
	/// Analyze Graph's question (`graph?`, `lower bound?`) or its message, at the bottom left.
	ask: gtk::Label,
	/// The last message of [`GraphsView::tell_blank`].
	blank: RefCell<String>,
	/// `graph f1` beside the pointer while Analyze Graph asks for a graph.
	graph_tip: gtk::Label,
	/// The curve under the pointer, drawn thick while Analyze Graph asks for a graph.
	hover: Cell<Option<usize>>,
	/// What the pointer picked, for Delete.
	picked: RefCell<Option<pick::Picked>>,
	/// Bumped when Analyze Graph starts or ends; a late result of an older search is dropped.
	search: Cell<u64>,
	/// Points Analyze Graph found, each with its `(x, y)` label.
	points: RefCell<Vec<(PointOfInterest, gtk::Label)>>,
	/// What dy/dx, Integral and Bounded Area measured, each with its number.
	measures: RefCell<Vec<(Measure, gtk::Label)>>,
	curves: RefCell<Vec<Curve>>,
	/// The entry line's name slot, 1 to 99 (`f3`, `x3`/`y3`, `r3`): Up and Down step through them, defined or
	/// not, as TI does.
	slot: Cell<u32>,
	/// The function name of the entry line was free when the line got it.
	fresh: Cell<bool>,
	/// [`GraphsView::fields`] as the page has them.
	filled: RefCell<Vec<String>>,
	/// Bumped on every compile request; a late answer to an older one is dropped.
	generation: Cell<u64>,
	/// The engine has not answered to the last [`GraphsView::recompile`].
	compiling: Cell<bool>,
	/// The page is dark: colours are drawn lighter.
	dark: Cell<bool>,
	/// View ▸ Hide Axes, Hide Axes End Values and Grid as the page stores them: axes, end values, grid style.
	view: Cell<(bool, bool, u8)>,
	grid_colour: Cell<u32>,
	/// XScale and YScale of Window Settings.
	scales: RefCell<[Scale; 2]>,
	pub sliders: super::slider::Layer,
	/// The analytic window of a Geometry page, which shows the pictures itself.
	part: bool,
}

impl std::ops::Deref for GraphsView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// TI's construction colour as drawn: the palette's own value (lightened on a dark page), black as the theme's
/// text colour.
pub(super) fn colour_of(stored: u32, dark: bool) -> Option<gdk::RGBA> {
	let rgb = shown_colour(stored);
	if rgb == 0 {
		return None;
	}
	Some(rgba(nspire_plot::page_colour(rgb, dark)))
}

pub(super) fn rgba(rgb: u32) -> gdk::RGBA {
	let c = |shift: u32| f32::from(((rgb >> shift) & 0xFF) as u8) / 255.0;
	gdk::RGBA::new(c(16), c(8), c(0), 1.0)
}

/// Light text means a dark page.
pub(super) fn is_dark(fg: &gdk::RGBA) -> bool {
	0.2126 * fg.red() + 0.7152 * fg.green() + 0.0722 * fg.blue() > 0.5
}

/// A coordinate in characters that the page's font has.
pub(super) fn coordinate_text(v: f64, digits: DisplayDigits) -> String {
	to_unicode(&nspire_doc::apps::coordinate_text(v, digits))
}

/// A number in a field of a dialog, as it can be typed: a very small or very large one in E notation.
pub(super) fn field_number(v: f64) -> String {
	if v == 0.0 || (1e-4..1e14).contains(&v.abs()) {
		nspire_plot::number(v, 13)
	} else {
		to_unicode(&nspire_doc::apps::ti_number(v))
	}
}

/// A point's coordinates in characters that the page's font has.
fn point_text(at: [f64; 2], window: &Window, digits: DisplayDigits) -> String {
	to_unicode(&nspire_doc::apps::point_text(at, window, digits))
}

/// A number beside an axis with at most `decimals` decimals; one of eleven digits or more, or below 0.0001, in E
/// notation.
fn axis_number(v: f64, decimals: usize) -> String {
	if v.abs() >= 1e10 {
		return coordinate_text(v, DisplayDigits::FloatN(6)).replace(".ᴇ", "ᴇ");
	}
	if decimals == 2 || v.abs() < 1e-4 {
		return nspire_plot::end_label(v);
	}
	nspire_plot::number(v, decimals)
}

/// The end values of an axis, with more decimals where two would make them the same.
fn end_values(min: f64, max: f64) -> [String; 2] {
	// What a zoom leaves of a 0.
	let rest = (max - min) * 1e-12;
	let [min, max] = [min, max].map(|v| if v.abs() < rest { 0.0 } else { v });
	let short = [min, max].map(|v| axis_number(v, 2));
	if short[0] != short[1] {
		return short;
	}
	let longer = (3..=14).map(|n| [min, max].map(|v| nspire_plot::number(v, n)));
	longer.into_iter().find(|t| t[0] != t[1]).unwrap_or(short)
}

/// CSS classes for the label colours (`graph-RRGGBB`), lightened inside `.graphs-dark`.
pub(super) fn add_css() {
	thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
	if DONE.replace(true) {
		return;
	}
	let css: String = PALETTE
		.iter()
		.filter_map(|p| palette_colour(p.0))
		.filter(|&c| c != 0)
		.map(|c| {
			format!(
				".graph-{c:06x} {{ color: #{c:06x}; }}\n.graphs-dark .graph-{c:06x} {{ color: #{:06x}; }}\n",
				nspire_plot::page_colour(c, true)
			)
		})
		.collect();
	if let Some(display) = gdk::Display::default() {
		let p = gtk::CssProvider::new();
		p.load_from_string(&format!(
			"{css}.graph-hidden, .graphs-dark .graph-hidden {{ color: alpha(@theme_fg_color, 0.35); }}\n\
			 .graphs-entry {{ background-color: @theme_base_color; border-bottom: 1px solid @borders; }}\n\
			 .graphs-mark {{ font-size: 0.8em; }}\n\
			 .graphs-tip {{ background-color: #ffff99; color: black; border: 1px solid #808080; padding: 0 2px; }}\n\
			 .graphs-ask {{ background-color: @theme_base_color; color: @theme_fg_color; border: 1px solid @theme_fg_color; padding: 1px 4px; }}"
		));
		gtk::style_context_add_provider_for_display(&display, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	}
}

/// The entry line's slots: `f1` to `f99`, as TI cycles through them.
const SLOTS: u32 = 99;

/// One turn in `angle`: 2π, 360 or 400.
fn turn(angle: AngleMode) -> f64 {
	match angle {
		AngleMode::Radian => std::f64::consts::TAU,
		AngleMode::Degree => 360.0,
		AngleMode::Gradian => 400.0,
	}
}

/// Whether the variable is a function of x, which the page can draw.
fn is_of_x(v: &nspire_doc::sym::Variable) -> bool {
	v.kind == nspire_doc::sym::VarKind::Function && v.params.as_deref() == Some("x")
}

/// The point at `t` of a parametric graph `x(t)`, `y(t)` or a polar one `r(t)`.
fn curve_point(functions: &[Option<Arc<CompiledFunction>>], t: f64, angle: AngleMode) -> Option<(f64, f64)> {
	let (x, y) = match functions {
		[Some(r)] => polar_point(r.eval(t), t, angle),
		[Some(fx), Some(fy)] => (fx.eval(t), fy.eval(t)),
		_ => return None,
	};
	(x.is_finite() && y.is_finite()).then_some((x, y))
}

/// The point at distance `r` and angle `t` in `angle`'s unit.
fn polar_point(r: f64, t: f64, angle: AngleMode) -> (f64, f64) {
	let a = t * std::f64::consts::TAU / turn(angle);
	(r * a.cos(), r * a.sin())
}

/// The default range of a new parametric or polar graph: one turn in 48 steps, 0 to 2π ([`CURVE_RANGE`]), 360 or
/// 400.
// shortcut: TI's Degree and Gradian ranges were not seen; one turn is assumed.
fn default_range(angle: AngleMode) -> [f64; 3] {
	let t = turn(angle);
	[0.0, t, t / 48.0]
}

/// Zoom – Data's window around `points`, a tenth of each range added at both ends as Data & Statistics does; `None`
/// without a point.
// Not seen in TI: its margin on a Graphs page; Data & Statistics' rule is the nearest one known.
pub(super) fn data_window(points: impl Iterator<Item = (f64, f64)> + Clone) -> Option<Window> {
	let (xmin, xmax) = crate::model::datastats::data_range(points.clone().map(|p| p.0))?;
	let (ymin, ymax) = crate::model::datastats::data_range(points.map(|p| p.1))?;
	Some(Window { xmin, xmax, ymin, ymax })
}

/// Typed text as a number: any expression without variables (`2*π`, `-10`).
pub(super) fn number(text: &str) -> Option<f64> {
	value_of(&nspire_math::parse(text).ok()?)
}

/// A result without variables as a number.
fn value_of(e: &MathNode) -> Option<f64> {
	// No name is the variable: `x` is not a number.
	let f = nspire_math::eval::compile(e, "", &nspire_math::eval::NoEnvironment, AngleMode::Radian).ok()?;
	Some(f.eval(0.0)).filter(|v| v.is_finite())
}

/// Trace Step Automatic: a 64th of the window's width to one significant digit (0.3 for −10…10, as TI 6.3).
fn trace_step(w: &Window) -> f64 {
	one_digit((w.xmax - w.xmin) / 64.0)
}

/// A positive step to one significant digit, at least 1 in that digit (0.3125 is 0.3, 0.098 is 0.1).
fn one_digit(raw: f64) -> f64 {
	let unit = 10f64.powf(raw.log10().floor());
	(raw / unit).round().max(1.0) * unit
}

/// The problem's definitions as the numeric compiler reads them.
pub(super) struct Definitions(pub(super) Vec<(String, Definition)>);

impl Environment for Definitions {
	fn variable(&self, name: &str) -> Option<Value> {
		let key = nspire_math::name_key(name);
		match self.0.iter().find(|(k, _)| *k == key).map(|(_, d)| d) {
			Some(Definition::Value(v)) => nspire_math::eval::evaluate(
				v,
				&nspire_math::eval::NoEnvironment,
				&nspire_math::format::DisplaySettings::default(),
			)
			.ok(),
			_ => None,
		}
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		let key = nspire_math::name_key(name);
		match self.0.iter().find(|(k, _)| *k == key).map(|(_, d)| d) {
			Some(Definition::Function { params, body }) => Some(UserFunction {
				params: params.clone(),
				body: body.clone(),
			}),
			_ => None,
		}
	}

	fn real(&self, name: &str, args: usize, angle: AngleMode) -> Option<nspire_math::eval::RealFunction> {
		Timed(self, &TooSlow::default()).real(name, args, angle)
	}
}

/// [`Definitions`] that note when a program uses up the time of its graph.
struct Timed<'a>(&'a Definitions, &'a TooSlow);

impl Environment for Timed<'_> {
	fn variable(&self, name: &str) -> Option<Value> {
		self.0.variable(name)
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		self.0.function(name)
	}

	fn real(&self, name: &str, args: usize, angle: AngleMode) -> Option<nspire_math::eval::RealFunction> {
		let definitions = &self.0.0;
		let program = definitions.iter().any(|(k, d)| {
			k == name
				&& matches!(d, Definition::Program { kind: nspire_math::BlockKind::Func, params, .. } if params.len() == args)
		});
		if program {
			return Some(crate::model::func::program(name, definitions, angle, self.1));
		}
		nspire_cas::realfn::real(name, args)
	}
}

/// Compile `body` in `x` on the CAS thread: numerically with the problem's variables, or after the CAS has
/// simplified it (a derivative, a CAS-only function).
pub(super) fn compile(
	cas: &mut impl Cas,
	body: &MathNode,
	var: &str,
	settings: &nspire_math::format::DisplaySettings,
) -> Option<CompiledFunction> {
	compile_timed(cas, body, var, settings, &TooSlow::default())
}

/// [`compile`] that sets `too_slow` later, when a program in `body` uses up its time.
fn compile_timed(
	cas: &mut impl Cas,
	body: &MathNode,
	var: &str,
	settings: &nspire_math::format::DisplaySettings,
	too_slow: &TooSlow,
) -> Option<CompiledFunction> {
	let env = Definitions(cas.definitions());
	match nspire_math::eval::compile(body, var, &Timed(&env, too_slow), settings.angle) {
		Ok(f) => Some(f),
		Err(EvalError::NeedsCas) => {
			let (f, domain) = match nspire_math::eval::split_domain(body) {
				Some((f, condition)) => (f, Some(condition)),
				None => (body, None),
			};
			let given = |e: &MathNode, condition: MathNode| MathNode::binary(BinaryOp::With, e.clone(), condition);
			let mut value = if cas.definition(var).is_some() {
				// A value that the problem stored under the variable's name is not that of the graph.
				let own = MathNode::Symbol(format!("{var}\u{2}"));
				let var = MathNode::Symbol(var.to_owned());
				let f = given(f, MathNode::binary(BinaryOp::Eq, var.clone(), own.clone()));
				let value = cas.evaluate(&f, settings).ok()?.value;
				given(&value, MathNode::binary(BinaryOp::Eq, own, var))
			} else {
				cas.evaluate(f, settings).ok()?.value
			};
			if let Some(domain) = domain {
				value = given(&value, domain.clone());
			}
			let env = Definitions(cas.definitions());
			nspire_math::eval::compile(&value, var, &Timed(&env, too_slow), settings.angle).ok()
		}
		Err(_) => None,
	}
}

impl GraphsView {
	/// The view of the Graphs page on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId) -> GraphsView {
		Self::with_sliders(tab, pane, None)
	}

	/// As [`GraphsView::new`], for a page of which it is a part and that shows the `sliders` itself.
	pub fn with_sliders(tab: &DocTab, pane: PaneId, sliders: Option<super::slider::Layer>) -> GraphsView {
		add_css();
		let area = gtk::DrawingArea::new();
		area.set_hexpand(true);
		area.set_vexpand(true);
		area.set_focusable(true);
		area.update_property(&[gtk::accessible::Property::Label("Graph")]);
		let check = gtk::CheckButton::new();
		check.set_tooltip_text(Some("Show or hide the graph"));
		let prompt = gtk::Label::new(Some("f1(x)="));
		let entry = MathEdit::new();
		entry.set_hexpand(true);
		entry.update_property(&[gtk::accessible::Property::Label("Entry line")]);
		let entry_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		for w in [
			check.upcast_ref::<gtk::Widget>(),
			prompt.upcast_ref(),
			entry.upcast_ref(),
		] {
			entry_row.append(w);
		}
		let template = TemplateRow::new();
		entry_row.append(&template.root);
		let diffeq = DiffEqs::new();
		entry_row.append(&diffeq.settings);
		let prompt2 = gtk::Label::new(None);
		let entry2 = MathEdit::new();
		entry2.set_hexpand(true);
		entry2.update_property(&[gtk::accessible::Property::Label("Entry line, second row")]);
		let row2 = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		// Lined up under the first row's prompt.
		let indent = check.preferred_size().1.width() + 6;
		prompt2.set_margin_start(indent);
		row2.append(&prompt2);
		row2.append(&entry2);
		row2.set_visible(false);
		let range_fields: [gtk::Entry; 3] = std::array::from_fn(|i| {
			let e = gtk::Entry::builder().width_chars(5).max_width_chars(7).build();
			e.set_widget_name(["tmin", "tmax", "tstep"][i]);
			e.update_property(&[gtk::accessible::Property::Label(["Minimum", "Maximum", "Step"][i])]);
			e
		});
		let range_marks = [gtk::Label::new(Some("≤t≤")), gtk::Label::new(Some("tstep="))];
		let range_row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
		range_row.set_margin_start(indent);
		for (i, f) in range_fields.iter().enumerate() {
			range_row.append(f);
			if let Some(l) = range_marks.get(i) {
				range_row.append(l);
			}
		}
		range_row.set_visible(false);
		let entry_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
		entry_box.add_css_class("graphs-entry");
		entry_box.set_valign(gtk::Align::Start);
		entry_box.append(&entry_row);
		entry_box.append(&row2);
		entry_box.append(&range_row);
		entry_box.append(&diffeq.rows);
		let marks = gtk::Fixed::new();
		marks.set_can_target(false);
		let axis_mark = |_| {
			let l = gtk::Label::new(None);
			l.add_css_class("graphs-mark");
			marks.put(&l, 0.0, 0.0);
			l
		};
		let end_labels = std::array::from_fn(axis_mark);
		let axis_names = std::array::from_fn(axis_mark);
		let trace_label = gtk::Label::new(None);
		trace_label.set_visible(false);
		marks.put(&trace_label, 0.0, 0.0);
		let trace_tip = gtk::Label::new(None);
		trace_tip.add_css_class("graphs-tip");
		trace_tip.set_visible(false);
		marks.put(&trace_tip, 0.0, 0.0);
		let trace_x = gtk::Entry::builder().width_chars(8).build();
		trace_x.update_property(&[gtk::accessible::Property::Label("Trace x")]);
		let trace_entry = gtk::Box::new(gtk::Orientation::Horizontal, 2);
		let trace_prompt = gtk::Label::new(Some("x="));
		trace_entry.append(&trace_prompt);
		trace_entry.append(&trace_x);
		trace_entry.set_halign(gtk::Align::Start);
		trace_entry.set_valign(gtk::Align::Start);
		trace_entry.set_visible(false);
		let graph_tip = gtk::Label::new(None);
		graph_tip.set_visible(false);
		marks.put(&graph_tip, 0.0, 0.0);
		let ask = gtk::Label::new(None);
		ask.add_css_class("graphs-ask");
		ask.set_halign(gtk::Align::Start);
		ask.set_valign(gtk::Align::End);
		ask.set_margin_start(6);
		ask.set_margin_bottom(6);
		ask.set_can_target(false);
		ask.set_visible(false);
		let root = gtk::Overlay::new();
		root.set_child(Some(&area));
		root.add_overlay(&marks);
		root.add_overlay(&entry_box);
		root.add_overlay(&trace_entry);
		root.add_overlay(&ask);
		let v = GraphsView(Rc::new(Inner {
			part: sliders.is_some(),
			sliders: sliders.unwrap_or_else(|| super::slider::Layer::new(tab, pane, &root)),
			root,
			area,
			figure: RefCell::new(None),
			on_reload: RefCell::new(None),
			entry_box,
			entry_row,
			template,
			diffeq,
			hide_labels: Cell::new(false),
			sampling: RefCell::default(),
			slow: Cell::new(false),
			label_spots: RefCell::default(),
			looks: RefCell::default(),
			label_drag: RefCell::default(),
			under: RefCell::new(None),
			find_points: Cell::new(true),
			digits: Cell::new(DisplayDigits::FloatN(4)),
			row2,
			range_row,
			range_fields,
			range_marks,
			range: Cell::new(CURVE_RANGE),
			prompt2,
			entry2,
			kind: Cell::new(EntryKind::Function),
			params: RefCell::new(Vec::new()),
			scatters: RefCell::new(Vec::new()),
			relations: RefCell::new(Vec::new()),
			sequences: RefCell::default(),
			conics: RefCell::default(),
			pictures: Rc::default(),
			path: RefCell::default(),
			path_setup: Cell::default(),
			conic_pick: RefCell::default(),
			trace_step: Cell::new(TraceStep::Automatic),
			before_decimal: Cell::new(TraceStep::Automatic),
			user_window: Cell::new(None),
			preset: Cell::new(None),
			check,
			prompt,
			entry,
			marks,
			end_labels,
			axis_names,
			tab: tab.downgrade(),
			pane,
			number: tab.app_number(pane),
			window: Cell::new(Window::STANDARD),
			surface: Cell::new(None),
			scale: Cell::new(1.0),
			tool: Cell::new(Tool::Pointer),
			pointer: Cell::new(None),
			by_key: Cell::new(false),
			mouse: Cell::default(),
			trace: Cell::new(None),
			last_trace: Cell::new(None),
			on_line: Cell::default(),
			trace_all: Cell::new(false),
			trace_prompt,
			trace_label,
			trace_tip,
			snapped: Cell::new(None),
			trace_entry,
			trace_x,
			ask,
			blank: RefCell::default(),
			graph_tip,
			hover: Cell::new(None),
			picked: RefCell::new(None),
			search: Cell::new(0),
			points: RefCell::new(Vec::new()),
			measures: RefCell::new(Vec::new()),
			curves: RefCell::new(Vec::new()),
			slot: Cell::new(1),
			fresh: Cell::new(false),
			filled: RefCell::default(),
			generation: Cell::new(0),
			compiling: Cell::new(false),
			dark: Cell::new(false),
			view: Cell::new((true, true, 0)),
			grid_colour: Cell::new(GRID_COLOUR),
			scales: RefCell::default(),
		}));
		let weak = Rc::downgrade(&v.0);
		v.area.set_draw_func(move |_, cr, width, height| {
			if let Some(v) = weak.upgrade() {
				GraphsView(v).draw(cr, f64::from(width), f64::from(height));
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.area.connect_resize(move |_, _, _| {
			if let Some(v) = weak.upgrade() {
				// Not during layout: moving the marks queues another one.
				glib::idle_add_local_once(move || GraphsView(v).place_marks());
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.entry.connect_activate(move |e| {
			if let Some(v) = weak.upgrade() {
				GraphsView(v).enter(&e.text());
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.entry2.connect_activate(move |_| {
			if let Some(v) = weak.upgrade().map(GraphsView) {
				if v.entry.text().trim().is_empty() {
					v.entry.grab_focus();
				} else {
					v.enter(&v.entry.text());
				}
			}
		});
		for f in &v.range_fields {
			let weak = Rc::downgrade(&v.0);
			f.connect_activate(move |_| {
				if let Some(v) = weak.upgrade().map(GraphsView) {
					v.enter(&v.entry.text());
				}
			});
		}
		// The y row: Up goes back to the x row, Down to the next graph.
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&v.0);
		keys.connect_key_pressed(move |_, key, _, _| {
			let Some(v) = weak.upgrade().map(GraphsView).filter(|v| !v.entry2.composes()) else {
				return glib::Propagation::Proceed;
			};
			match key {
				gdk::Key::Up | gdk::Key::KP_Up if !v.entry2.move_vertically(true) => {
					v.entry.grab_focus();
				}
				gdk::Key::Down | gdk::Key::KP_Down if !v.entry2.move_vertically(false) => v.step(1),
				_ => return glib::Propagation::Proceed,
			}
			glib::Propagation::Stop
		});
		v.entry2.add_controller(keys);
		let weak = Rc::downgrade(&v.0);
		v.check.connect_toggled(move |c| {
			if let Some(v) = weak.upgrade() {
				GraphsView(v).set_visible(c.is_active());
			}
		});
		v.add_pointer();
		v.connect_diffeq();
		let weak = Rc::downgrade(&v.0);
		v.trace_x.connect_activate(move |e| {
			if let Some(v) = weak.upgrade().map(GraphsView) {
				v.trace_entry.set_visible(false);
				v.area.grab_focus();
				let Some(x) = number(&e.text()) else {
					return;
				};
				if v.path_to(x) {
					return;
				}
				if let Tool::Analyze { kind, graphs, lower } = v.tool.get() {
					v.analyze_at(kind, graphs, lower, x);
				} else if let Some((target, _)) = v.trace.get() {
					v.trace_to(target, x, None);
				}
			}
		});
		let keys = super::keypad::controller();
		let weak = Rc::downgrade(&v.0);
		keys.connect_key_pressed(
			move |_, key, _, _| match weak.upgrade().filter(|_| key == gdk::Key::Escape) {
				Some(v) => {
					v.trace_entry.set_visible(false);
					v.area.grab_focus();
					glib::Propagation::Stop
				}
				None => glib::Propagation::Proceed,
			},
		);
		v.trace_x.add_controller(keys);
		for w in [
			v.entry.upcast_ref::<gtk::Widget>(),
			v.area.upcast_ref(),
			v.template.root.upcast_ref(),
		] {
			let keys = super::keypad::controller();
			keys.set_propagation_phase(gtk::PropagationPhase::Capture);
			let weak = Rc::downgrade(&v.0);
			keys.connect_key_pressed(move |_, key, _, state| match weak.upgrade() {
				Some(v) => GraphsView(v).key(key, state),
				None => glib::Propagation::Proceed,
			});
			w.add_controller(keys);
		}
		v.reload();
		// A view rebuilt by an undo keeps what Ctrl+G did.
		let shown = tab.line_shown(pane).unwrap_or_else(|| {
			tab.doc
				.borrow()
				.pane(pane)
				.ok()
				.and_then(|p| p.app().ok())
				.is_some_and(|a| match a {
					App::Graphs(g) => g.entry_line,
					_ => true,
				})
		});
		v.show_entry(shown, false);
		// What was typed before the page was left, without Enter. The page's picture shows it too.
		let typed = v.number.and_then(|n| tab.entry_texts.borrow().get(&n).cloned());
		if let Some(typed) = typed.filter(|_| shown) {
			v.show_typed(typed);
		}
		v
	}

	fn show_typed(&self, typed: Typed) {
		self.template.equation.set(typed.equation);
		match typed.slot {
			Some(slot) => {
				self.kind.set(typed.kind);
				self.slot.set(slot);
				self.show_current(false);
			}
			// The line of a new view.
			None if typed.kind == EntryKind::Function => {}
			None => self.start_curve(typed.kind),
		}
		if let Some(draft) = typed.draft {
			return self.show_draft(draft);
		}
		self.entry.set_text(&typed.fields[0]);
		self.entry2.set_text(&typed.fields[1]);
		let fields = self.template.fields.borrow();
		let others = self.range_fields.iter().chain(fields.iter().map(|f| &f.1));
		others.zip(&typed.fields[2..]).for_each(|(f, text)| f.set_text(text));
	}

	/// The texts of the entry line: its two rows, the range and the template's fields.
	fn fields(&self) -> Vec<String> {
		let fields = self.template.fields.borrow();
		let others = self.range_fields.iter().chain(fields.iter().map(|f| &f.1));
		let rows = [self.entry.text(), self.entry2.text()].into_iter();
		rows.chain(others.map(|f| f.text().into())).collect()
	}

	/// Re-read the page from the document and compile its functions again (a variable may have changed).
	pub fn reload(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let Ok(graphs) = tab.doc.borrow().pane(self.pane).and_then(|p| Graphs::shown(&p)) else {
			return;
		};
		let picked = self.picked.take();
		self.window.set(graphs.window.unwrap_or(Window::STANDARD));
		self.surface.set(graphs.surface);
		self.scale.set(graphs.scale);
		self.view.set((graphs.axes, graphs.end_values, graphs.grid));
		for (l, name) in self.axis_names.iter().zip(&graphs.axis_names) {
			l.set_label(name);
		}
		self.grid_colour.set(graphs.grid_colour);
		self.scales.replace(*graphs.scales.clone());
		self.looks.replace(graphs.looks.iter().copied().collect());
		// The values of the problem's variables, for the labels that show them.
		let vars = if graphs.looks.iter().any(|l| l.1.values) {
			let doc = tab.doc.borrow();
			let problem = doc.problems().nth(self.pane.problem);
			problem.map(|p| p.variables()).unwrap_or_default()
		} else {
			Vec::new()
		};
		let dark = is_dark(&self.area.color());
		self.dark.set(dark);
		let settings = graph_settings(&tab.doc.borrow());
		let angle = settings.angle;
		self.digits.set(settings.digits);
		let on = |name: &str| tab.doc.borrow().setting(name).map(|v| v.trim() != "0");
		self.hide_labels.set(on("gg_hideplotlabels").unwrap_or(false));
		self.find_points.set(on("gg_autopoi").unwrap_or(true));
		if dark {
			self.root.add_css_class("graphs-dark");
		} else {
			self.root.remove_css_class("graphs-dark");
		}
		let old = std::mem::take(&mut *self.curves.borrow_mut());
		// Unchanged functions keep drawing until the CAS thread answers (a pan must not blank the trace).
		let kept = |name: &str, body: &MathNode| {
			old.iter()
				.find(|c| c.name == name && c.body == *body)
				.map(|c| (c.compiled.clone(), c.drawn.clone(), Some((c.colour, c.label.clone()))))
				.unwrap_or_default()
		};
		let curves: Vec<Curve> = graphs
			.functions
			.iter()
			.filter_map(|f| {
				let body = nspire_math::parse(&f.expr).ok()?;
				let colour = colour_of(f.colour, dark);
				let (compiled, drawn, label) = kept(&f.name, &body);
				let text = with_digits(
					&function_label(&f.name, &body, self.look(f.id.unwrap_or(0)), &vars),
					settings.digits,
				);
				let shown = nspire_math::parse(&text).ok();
				let label = label.filter(|l| l.0 == colour && l.1.node() == shown).map_or_else(
					|| {
						let label = MathView::new(shown.as_ref());
						let rgb = shown_colour(f.colour);
						if rgb != 0 {
							label.add_css_class(&format!("graph-{rgb:06x}"));
						}
						self.marks.put(&label, 0.0, 0.0);
						label
					},
					|l| l.1,
				);
				Some(Curve {
					compiled,
					too_slow: TooSlow::default(),
					drawn,
					name: f.name.clone(),
					body,
					colour,
					visible: f.visible,
					weight: f.weight,
					style: f.style,
					anchor: f.label,
					label,
					id: f.id.unwrap_or(0),
				})
			})
			.collect();
		// A label that stays is not laid out again.
		for c in old.iter().filter(|c| curves.iter().all(|n| n.label != c.label)) {
			self.marks.remove(&c.label);
		}
		*self.curves.borrow_mut() = curves;
		let old = self.params.take();
		for c in &old {
			self.marks.remove(&c.label);
		}
		let params = graphs
			.curves
			.iter()
			.filter_map(|c| {
				let bodies: Vec<MathNode> = c
					.exprs
					.iter()
					.map(|e| nspire_math::parse(e).ok())
					.collect::<Option<_>>()?;
				// TI's label: `r1(θ)=…`, or `x1(t)=…` over `y1(t)=…` in a system template.
				let text = with_digits(
					&graph_label(&c.names, &c.var, &bodies, self.look(c.id.unwrap_or(0)), &vars),
					settings.digits,
				);
				let label = MathView::new(nspire_math::parse(&text).ok().as_ref());
				let rgb = shown_colour(c.colour);
				if rgb != 0 {
					label.add_css_class(&format!("graph-{rgb:06x}"));
				}
				label.set_visible(false);
				self.marks.put(&label, 0.0, 0.0);
				let (compiled, drawn) = old
					.iter()
					.find(|o| o.names == c.names && o.bodies == bodies && o.var == c.var)
					.map_or_else(
						|| (vec![None; bodies.len()], Rc::default()),
						|o| (o.compiled.clone(), o.drawn.clone()),
					);
				Some(ParamCurve {
					names: c.names.clone(),
					bodies,
					var: c.var.clone(),
					range: c.range,
					colour: colour_of(c.colour, dark),
					visible: c.visible,
					weight: c.weight,
					style: c.style,
					compiled,
					too_slow: TooSlow::default(),
					anchor: c.label,
					label,
					id: c.id.unwrap_or(0),
					angle,
					drawn,
				})
			})
			.collect();
		*self.params.borrow_mut() = params;
		// The lists are read again on every reload, so the dots follow a changed list.
		let lists = if graphs.scatters.is_empty() {
			Vec::new()
		} else {
			let doc = tab.doc.borrow();
			let vars = doc
				.problems()
				.nth(self.pane.problem)
				.map(|p| p.variables())
				.unwrap_or_default();
			crate::model::datastats::columns_in(&vars, doc.display_settings().angle)
		};
		let list = |name: &str| lists.iter().find(|c| nspire_doc::sym::same_name(&c.name, name));
		for s in self.scatters.take() {
			if let Some((_, l)) = s.label {
				self.marks.remove(&l);
			}
		}
		*self.scatters.borrow_mut() = graphs
			.scatters
			.iter()
			.map(|s| Scatter {
				name: s.name.clone(),
				x: s.x.clone(),
				y: s.y.clone(),
				colour: colour_of(s.colour, dark),
				visible: s.visible,
				id: s.id.unwrap_or(0),
				points: list(&s.x)
					.zip(list(&s.y))
					.map(|(x, y)| crate::model::datastats::pairs(x, y))
					.unwrap_or_default(),
				label: s.label.map(|t| {
					let l = gtk::Label::new(None);
					l.set_markup(&format!(
						"<b>{}</b>",
						glib::markup_escape_text(&format!("({},{})", s.x, s.y))
					));
					let rgb = shown_colour(s.colour);
					if rgb != 0 {
						l.add_css_class(&format!("graph-{rgb:06x}"));
					}
					l.set_visible(false);
					self.marks.put(&l, 0.0, 0.0);
					(t, l)
				}),
			})
			.collect();
		let mut old = self.relations.take();
		let labels: Vec<MathView> = old.iter().map(|r| r.label.clone()).collect();
		// Each relation is sampled for every view: as many as the entry line has slots.
		let relations: Vec<Relation> = graphs
			.relations
			.iter()
			.take(SLOTS as usize)
			.filter_map(|r| {
				let o = old.iter().position(|o| o.name == r.name).map(|i| old.swap_remove(i));
				Relation::parse(r, colour_of(r.colour, dark), angle, o)
			})
			.collect();
		for l in labels.iter().filter(|l| relations.iter().all(|r| r.label != **l)) {
			self.marks.remove(l);
		}
		for r in relations.iter().filter(|r| r.label.parent().is_none()) {
			self.marks.put(&r.label, 0.0, 0.0);
		}
		*self.relations.borrow_mut() = relations;
		self.reload_sequences(&graphs, dark, &vars);
		self.reload_conics(&graphs);
		if !self.part {
			self.pictures.load(&graphs.images, &tab, &self.area);
		}
		self.reload_diffeq(&tab, dark);
		self.trace_step.set(graphs.trace_step);
		let old = self.points.take();
		for (_, l) in &old {
			self.marks.remove(l);
		}
		let points = graphs
			.points
			.iter()
			.take(MAX_MARKS)
			.map(|p| {
				// Where the last search found it, until the next one answers (a pan must not move it back).
				let known = old
					.iter()
					.find(|(o, _)| (o.kind, &o.graphs, o.bounds) == (p.kind, &p.graphs, p.bounds));
				let p = PointOfInterest {
					at: known.map_or(p.at, |k| k.0.at),
					..p.clone()
				};
				let l = gtk::Label::new(Some(&point_text(p.at, &self.window.get(), self.digits.get())));
				self.marks.put(&l, 0.0, 0.0);
				(p, l)
			})
			.collect();
		*self.points.borrow_mut() = points;
		let old = self.measures.take();
		for (_, l) in &old {
			self.marks.remove(l);
		}
		let measures = graphs
			.measures
			.iter()
			.take(MAX_MARKS)
			.map(|m| {
				let known = old
					.iter()
					.find(|(o, _)| (o.kind, &o.graphs, &o.points) == (m.kind, &m.graphs, &m.points));
				let m = Measure {
					value: known.map_or(m.value, |k| k.0.value),
					..m.clone()
				};
				let l = gtk::Label::new(Some(&coordinate_text(m.value, self.digits.get())));
				self.marks.put(&l, 0.0, 0.0);
				(m, l)
			})
			.collect();
		*self.measures.borrow_mut() = measures;

		match self.figure() {
			Some(f) => f.reload_layer(),
			None if graphs.mode.as_deref().map(str::trim) == Some("1") => self.add_figure(&tab),
			None => {}
		}
		self.sliders.reload();
		self.show_current(true);
		self.keep_picked(picked);
		self.recompile(&tab);
		self.place_marks();
		self.area.queue_draw();
		if let Some(f) = self.on_reload.borrow().as_ref() {
			f();
		}
	}

	/// Compile every function on the CAS thread; the graph is drawn again when they arrive.
	pub(super) fn recompile(&self, tab: &DocTab) {
		let generation = self.generation.get() + 1;
		self.generation.set(generation);
		self.compiling.set(true);
		self.stop_sampling();
		self.compute_sequences(tab);
		self.compute_diffeq(tab);
		let bodies: Vec<(String, MathNode)> = self
			.curves
			.borrow()
			.iter()
			.map(|c| (c.name.clone(), c.body.clone()))
			.collect();
		for c in self.curves.borrow_mut().iter_mut() {
			c.too_slow = TooSlow::default();
		}
		let slow: Vec<TooSlow> = self.curves.borrow().iter().map(|c| c.too_slow.clone()).collect();
		for c in self.params.borrow_mut().iter_mut() {
			c.too_slow = TooSlow::default();
		}
		let params: Vec<(String, MathNode, TooSlow)> = self
			.params
			.borrow()
			.iter()
			.flat_map(|c| c.bodies.iter().map(|b| (c.var.clone(), b.clone(), c.too_slow.clone())))
			.collect();
		let relations: Vec<Option<MathNode>> = self
			.relations
			.borrow()
			.iter()
			.map(|r| r.compiled.is_none().then(|| r.body.clone()))
			.collect();
		let settings = graph_settings(&tab.doc.borrow());
		let cas = tab.cas(self.pane.problem);
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let compiled = cas
				.call(move |c| {
					// The engine learns the functions too, as TI's Calculator sees them.
					for (name, body) in &bodies {
						let def = Definition::Function {
							params: vec!["x".into()],
							body: body.clone(),
						};
						let _ = c.define(name, def, &settings);
					}
					let functions = bodies
						.iter()
						.zip(&slow)
						.map(|((_, b), s)| compile_timed(c, b, "x", &settings, s).map(Arc::new))
						.collect::<Vec<_>>();
					let params = params
						.iter()
						.map(|(var, b, s)| compile_timed(c, b, var, &settings, s).map(Arc::new))
						.collect::<Vec<_>>();
					let env = Definitions(c.definitions());
					let relations = relations
						.iter()
						.map(|b| compile_relation(b.as_ref()?, &env, settings.angle))
						.collect::<Vec<_>>();
					(functions, params, relations)
				})
				.await;
			let Some(v) = weak.upgrade().map(GraphsView) else {
				return;
			};
			if v.generation.get() != generation {
				return;
			}
			v.compiling.set(false);
			let Some((compiled, params, relations)) = compiled else {
				return;
			};
			v.stop_sampling();
			for (c, f) in v.curves.borrow_mut().iter_mut().zip(compiled) {
				c.drawn.defined(f.is_some());
				c.compiled = f;
			}
			let mut params = params.into_iter();
			for c in v.params.borrow_mut().iter_mut() {
				c.compiled = c.bodies.iter().map(|_| params.next().flatten()).collect();
				c.drawn.defined(c.compiled.iter().all(Option::is_some));
			}
			for (r, f) in v.relations.borrow_mut().iter_mut().zip(relations) {
				if r.compiled.is_none() {
					r.drawn.defined(f.is_some());
					r.compiled = f;
				}
			}
			v.tell_blank();
			v.place_marks();
			v.area.queue_draw();
			// A table beside the page shows the new graphs.
			if let Some(tab) = v.tab.upgrade() {
				tab.refresh_tables();
				v.follow(&tab);
			}
		});
	}

	/// Says once which graphs have no numbers to draw: a name without a value, a function that only the Calculator
	/// works out, a program that takes too long.
	fn tell_blank(&self) {
		let (mut names, mut slow) = (Vec::new(), Vec::new());
		for c in self.curves.borrow().iter().filter(|c| c.visible) {
			if c.compiled.is_none() {
				names.push(format!("{}(x)", c.name));
			} else if c.too_slow.load(Ordering::Relaxed) {
				slow.push(format!("{}(x)", c.name));
			}
		}
		for c in self.params.borrow().iter() {
			if c.visible && c.too_slow.load(Ordering::Relaxed) {
				slow.extend(c.names.iter().map(|n| format!("{n}({})", c.var)));
			}
			let bodies = c.names.iter().zip(&c.compiled);
			names.extend(
				bodies
					.filter(|(_, f)| c.visible && f.is_none())
					.map(|(n, _)| format!("{n}({})", c.var)),
			);
		}
		let message = if !names.is_empty() {
			format!("Cannot draw {}", names.join(", "))
		} else if !slow.is_empty() {
			format!("Too slow to draw: {}", slow.join(", "))
		} else {
			String::new()
		};
		if self.blank.replace(message.clone()) != message && self.tool.get().prompt().is_none() {
			self.ask.set_visible(!message.is_empty());
			self.ask.set_label(&message);
		}
	}

	/// A View item as one undo step; the page draws again when the document answers.
	fn set_view(&self, edit: GraphsEdit) {
		if let Some(tab) = self.tab.upgrade() {
			tab.apply_from(Edit::Graphs { pane: self.pane, edit }, Some(self.pane));
			self.reload();
			// The menu greys the current Grid item: its state is the view's, known after the reload.
			if let Some(w) = tab.window() {
				w.update_actions();
			}
		}
	}

	/// Actions ▸ Delete all, after TI's question (`Delete all`, Yes is the default).
	fn delete_all(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let Some(w) = tab.window() else {
			return;
		};
		let (weak, win) = (Rc::downgrade(&self.0), w.win.clone());
		glib::spawn_future_local(async move {
			let answer = super::dialogs::ask(
				&win,
				"Delete all",
				"Are you sure you want to delete everything?",
				&["Yes", "No"],
				0,
			)
			.await;
			if let (Some(0), Some(v)) = (answer, weak.upgrade().map(GraphsView)) {
				v.set_view(GraphsEdit::DeleteAll);
			}
		});
	}

	/// Hang `l` from graph point `at`, `below` it and inside the view; hidden without a point in the window.
	fn place_mark(&self, l: &gtk::Label, at: Option<[f64; 2]>, vp: &Viewport, below: f64) {
		let spot = at
			.map(|[x, y]| vp.to_px(x, y))
			.filter(|(px, py)| (0.0..=vp.width).contains(px) && (0.0..=vp.height).contains(py));
		l.set_visible(spot.is_some());
		if let Some((px, py)) = spot {
			let size = |o| f64::from(l.measure(o, -1).1);
			let (lw, lh) = (size(gtk::Orientation::Horizontal), size(gtk::Orientation::Vertical));
			self.marks.move_(
				l,
				px.min((vp.width - lw).max(0.0)),
				(py + below).min((vp.height - lh).max(0.0)),
			);
		}
	}

	/// For tests: the page's axes, end values and grid as drawn.
	pub fn view_state(&self) -> (bool, bool, u8) {
		self.view.get()
	}

	/// The pane of the split-screen table beside the page, when it has one.
	pub fn table_pane(&self) -> Option<PaneId> {
		let tab = self.tab.upgrade()?;
		let doc = tab.doc.borrow();
		let page = doc
			.problem(self.pane.problem)
			.and_then(|p| p.page(self.pane.page))
			.ok()?;
		page.panes()
			.find(|p| function_table(p.element()).is_some_and(|t| t.linked))
			.map(|p| p.id())
	}

	/// Table ▸ Split-screen Table and Remove Table (Ctrl+T both): the table beside the page, or the page alone again.
	/// One undo step each; a page that holds another application beside the graph is left as it is.
	fn toggle_table(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if self.pane.pane != 0 {
			return;
		}
		self.flush();
		if let Some(table) = self.table_pane() {
			functable::remove(&tab, table);
			return;
		}
		let page = nspire_doc::PageId {
			problem: self.pane.problem,
			page: self.pane.page,
		};
		let other = PaneId { pane: 1, ..self.pane };
		let edits = {
			let doc = tab.doc.borrow();
			let count = doc
				.problem(page.problem)
				.and_then(|p| p.page(page.page))
				.map(|p| p.pane_count());
			match count {
				Ok(1) => match doc.function_table_clip(self.pane) {
					Ok(app) => vec![
						Edit::PasteApp { pane: other, app },
						Edit::Graphs {
							pane: self.pane,
							edit: GraphsEdit::LinkTable,
						},
						Edit::SetLayout {
							page,
							layout: Layout {
								code: 1,
								h1: 10_000,
								h2: 10_000,
								w1: 5_000,
								w2: 5_000,
							},
						},
					],
					Err(_) => return,
				},
				_ => return,
			}
		};
		tab.transaction("Split-screen Table", edits, None, false);
	}

	fn viewport(&self) -> Viewport {
		Viewport {
			window: self.window.get(),
			width: f64::from(self.area.width().max(1)),
			height: f64::from(self.area.height().max(1)),
		}
	}

	/// Tick steps in x and y for the current size.
	fn steps(&self, vp: &Viewport) -> (f64, f64) {
		let w = vp.window;
		let scales = self.scales.borrow();
		let step = |own: &Scale, span: f64, length: f64| {
			own.as_ref().map_or_else(
				|| nspire_plot::tick_step(span, length / HANDHELD / self.scale.get()),
				|s| s.1,
			)
		};
		(
			step(&scales[0], w.xmax - w.xmin, vp.width),
			step(&scales[1], w.ymax - w.ymin, vp.height),
		)
	}

	fn draw(&self, cr: &gtk::cairo::Context, width: f64, height: f64) {
		let vp = Viewport {
			window: self.window.get(),
			width,
			height,
		};
		let w = vp.window;
		let fg = self.area.color();
		// The theme is known once the page is on screen.
		if is_dark(&fg) != self.dark.get() {
			let weak = Rc::downgrade(&self.0);
			self.dark.set(is_dark(&fg));
			glib::idle_add_local_once(move || {
				if let Some(v) = weak.upgrade() {
					GraphsView(v).reload();
				}
			});
		}
		let set = |c: &gdk::RGBA| {
			cr.set_source_rgba(
				f64::from(c.red()),
				f64::from(c.green()),
				f64::from(c.blue()),
				f64::from(c.alpha()),
			)
		};
		self.pictures.draw(cr, width, height);
		let limit = 4.0 * (width + height);
		// Hide/Show and Set Conditions draw hidden graphs light grey, as TI does.
		let hide_show = self.tool.get().shows_hidden();
		self.sample(&vp, hide_show);
		// Integrals and bounded areas: TI's grey (lighter on a dark page) under the curves and axes.
		if self.dark.get() {
			cr.set_source_rgba(0.75, 0.75, 0.75, 0.35);
		} else {
			cr.set_source_rgb(0.75, 0.75, 0.75);
		}
		for (m, _) in self
			.measures
			.borrow()
			.iter()
			.filter(|(m, _)| m.kind != MeasureKind::Slope)
		{
			let [a, b, ..] = m.points.as_slice() else {
				continue;
			};
			// Only the part in the window; a foreign document's bounds can be anything.
			let (lo, hi) = (a[0].min(b[0]).max(w.xmin), a[0].max(b[0]).min(w.xmax));
			// min and max skip NaN, so a NaN bound gives lo == hi here.
			if lo >= hi {
				continue;
			}
			let Some(upper) = self.edge(m.graphs.first(), lo, hi) else {
				continue;
			};
			let lower = match m.kind {
				MeasureKind::Area => self.edge(m.graphs.get(1), lo, hi),
				_ => Some(vec![(lo, 0.0), (hi, 0.0)]),
			};
			let Some(lower) = lower else {
				continue;
			};
			for (x, y) in upper.into_iter().chain(lower.into_iter().rev()) {
				let (px, py) = vp.to_px(x, y);
				cr.line_to(px, py.clamp(-limit, limit));
			}
			cr.close_path();
			let _ = cr.fill();
		}
		let (axes, _, grid) = self.view.get();
		let (sx, sy) = self.steps(&vp);
		// View ▸ Grid: TI's light grey dots or lines at the tick steps, under the axes; thick while it is selected.
		if grid > 0 {
			let (rgb, dark) = (self.grid_colour.get(), self.dark.get());
			if dark && rgb == GRID_COLOUR {
				set(&fg.with_alpha(0.25));
			} else {
				set(&rgba(nspire_plot::page_colour(rgb, dark)));
			}
			let thick = if self.has_picked_grid() { 3.0 } else { 1.0 };
			cr.set_line_width(thick);
			let px = |t: f64, x: bool| {
				let (a, b) = if x { vp.to_px(t, 0.0) } else { vp.to_px(0.0, t) };
				if x { a.round() + 0.5 } else { b.round() + 0.5 }
			};
			let xs: Vec<f64> = nspire_plot::ticks(w.xmin, w.xmax, sx)
				.into_iter()
				.map(|t| px(t, true))
				.collect();
			let ys: Vec<f64> = nspire_plot::ticks(w.ymin, w.ymax, sy)
				.into_iter()
				.map(|t| px(t, false))
				.collect();
			// A foreign window with thousands of steps each way gets no dots (lines still draw).
			if grid == 2 {
				for &x in &xs {
					cr.move_to(x, 0.0);
					cr.line_to(x, height);
				}
				for &y in &ys {
					cr.move_to(0.0, y);
					cr.line_to(width, y);
				}
				let _ = cr.stroke();
			} else if xs.len() * ys.len() <= 40_000 {
				for &x in &xs {
					for &y in &ys {
						let side = HANDHELD * thick;
						cr.rectangle(x - side / 2.0, y - side / 2.0, side, side);
					}
				}
				let _ = cr.fill();
			}
		}
		// Axes through the origin, or along the nearer edge when the origin is outside the window.
		let (ox, oy) = vp.to_px(0.0f64.clamp(w.xmin, w.xmax), 0.0f64.clamp(w.ymin, w.ymax));
		let (ox, oy) = (ox.round() + 0.5, oy.round() + 0.5);
		if axes {
			set(&fg);
			cr.set_line_width(1.0);
			cr.move_to(0.0, oy);
			cr.line_to(width, oy);
			cr.move_to(ox, 0.0);
			cr.line_to(ox, height);
			let half = 2.0 * HANDHELD;
			// The lined grid takes the tick marks' place (TI, s7, i09).
			let (xticks, yticks) = if grid == 2 {
				(Vec::new(), Vec::new())
			} else {
				(
					nspire_plot::ticks(w.xmin, w.xmax, sx),
					nspire_plot::ticks(w.ymin, w.ymax, sy),
				)
			};
			for t in xticks {
				let x = vp.to_px(t, 0.0).0.round() + 0.5;
				cr.move_to(x, oy - half);
				cr.line_to(x, oy + half);
			}
			for t in yticks {
				let y = vp.to_px(0.0, t).1.round() + 0.5;
				cr.move_to(ox - half, y);
				cr.line_to(ox + half, y);
			}
			let _ = cr.stroke();
			// Arrowheads at the positive ends.
			let a = 3.0 * HANDHELD;
			cr.move_to(width, oy);
			cr.line_to(width - 2.0 * a, oy - a);
			cr.line_to(width - 2.0 * a, oy + a);
			cr.close_path();
			cr.move_to(ox, 0.0);
			cr.line_to(ox - a, 2.0 * a);
			cr.line_to(ox + a, 2.0 * a);
			cr.close_path();
			let _ = cr.fill();
		}
		cr.set_line_join(gtk::cairo::LineJoin::Round);
		// Analyze Graph draws the graph under the pointer and the ones picked thick.
		let thick = |i: usize| {
			self.hover.get() == Some(i)
				|| matches!(self.tool.get(), Tool::Analyze { graphs, .. } if graphs.contains(&Some(i)))
		};
		let colour = |c: Option<&gdk::RGBA>, visible: bool| {
			if visible {
				*c.unwrap_or(&fg)
			} else {
				fg.with_alpha(0.35)
			}
		};
		for (i, c) in self
			.curves
			.borrow()
			.iter()
			.enumerate()
			.filter(|(i, c)| (c.visible || hide_show) && !self.path_has(Target::Function(*i)))
		{
			let Some((_, pieces)) = c.drawn.last() else {
				continue;
			};
			pen(cr, c.weight, c.style, thick(i));
			set(&colour(c.colour.as_ref(), c.visible));
			if let Some((f, step)) = c.compiled.as_ref().zip(self.discrete(c.id)) {
				let step = apart(step, (w.xmax - w.xmin) / vp.width);
				let count = ((w.xmax - w.xmin) / step).min(f64::from(MAX_POINTS)) as u32;
				for x in (0..=count).map(|k| w.xmin + f64::from(k) * step) {
					self.square_at(cr, &vp, (x, f.eval(x)), thick(i));
				}
				continue;
			}
			for seg in pieces.iter() {
				for (i, &(x, y)) in seg.iter().enumerate() {
					let (px, py) = vp.to_px(x, y);
					let py = py.clamp(-limit, limit);
					if i == 0 {
						cr.move_to(px, py);
					} else {
						cr.line_to(px, py);
					}
				}
			}
			let _ = cr.stroke();
		}
		// Parametric and polar graphs.
		for (i, c) in self.params.borrow().iter().enumerate() {
			if !(c.visible || hide_show) || self.path_has(Target::Curve(i)) {
				continue;
			}
			pen(
				cr,
				c.weight,
				c.style,
				c.names.first().is_some_and(|n| self.is_picked(n)),
			);
			set(&colour(c.colour.as_ref(), c.visible));
			if self.discrete(c.id).is_some() {
				let [t0, t1, step] = c.range;
				let count = ((t1 - t0) / step).abs().min(f64::from(MAX_POINTS)) as u32;
				let points: Vec<_> = (0..=count).filter_map(|k| c.at(t0 + f64::from(k) * step)).collect();
				if self.look(c.id).points == 2 {
					dots::connect(cr, points.iter().map(|&(x, y)| vp.to_px(x, y)));
				}
				for &p in &points {
					self.square_at(cr, &vp, p, false);
				}
				continue;
			}
			let mut pen = false;
			for &p in c.points().iter() {
				let Some((x, y)) = p else {
					pen = false;
					continue;
				};
				let (px, py) = vp.to_px(x, y);
				let (px, py) = (px.clamp(-limit, limit), py.clamp(-limit, limit));
				if pen {
					cr.line_to(px, py);
				} else {
					cr.move_to(px, py);
				}
				pen = true;
			}
			let _ = cr.stroke();
		}
		// Relations: an inequality's region in its colour, lightened, then the boundary, dotted where it is not part
		// of the region (TI, s8, J and K).
		for r in self.relations.borrow().iter().filter(|r| r.visible || hide_show) {
			let c = colour(r.colour.as_ref(), r.visible);
			let Some((from, shape)) = r.drawn.last() else {
				continue;
			};
			if !shape.region.is_empty() {
				// Lighter on a dark page, where the line colours are lightened too.
				set(&c.with_alpha(if self.dark.get() { 0.3 } else { 0.45 } * c.alpha()));
				sampling::in_view(cr, &from, &vp, || {
					for &[x, y, width] in &shape.region {
						cr.rectangle(x, y, width, shape.cell);
					}
				});
				let _ = cr.fill();
			}
			set(&c);
			let under = matches!(self.tool.get(), Tool::Conic(_)) && self.under.borrow().as_ref() == Some(&r.name);
			let picked = under || self.is_picked(&r.name);
			let style = match r.style {
				0 if matches!(r.op, BinaryOp::Lt | BinaryOp::Gt) => 1,
				style => style,
			};
			pen(cr, r.weight, style, picked);
			if style == 0 {
				cr.set_line_cap(gtk::cairo::LineCap::Round);
			}
			sampling::in_view(cr, &from, &vp, || {
				for line in &shape.line {
					cr.new_sub_path();
					for &(x, y) in line {
						cr.line_to(x, y);
					}
				}
			});
			let _ = cr.stroke();
		}
		self.draw_diffeq(cr, &vp, &fg, hide_show);
		self.draw_conics(cr, &vp);
		self.draw_path(cr, &vp);
		// Scatter plots and sequences: a dot per pair in the plot's colour, the size of Analyze Graph's points.
		let near = |&(x, y): &(f64, f64)| {
			let (px, py) = vp.to_px(x, y);
			(px.abs() <= limit && py.abs() <= limit).then_some((px, py))
		};
		let dots = |c: Option<&gdk::RGBA>, visible: bool, points: &[(f64, f64)], look: Look, picked: bool| {
			set(&colour(c, visible));
			for at in points.iter().filter_map(near) {
				dots::dot(cr, look.dot, at, if picked { 1.5 } else { 1.0 } * HANDHELD);
			}
		};
		let lines = |c: Option<&gdk::RGBA>, visible: bool, points: &[(f64, f64)], look: Look| {
			if look.points > 0 {
				set(&colour(c, visible));
				pen(cr, look.line.0, look.line.1, false);
				dots::connect(cr, points.iter().filter_map(near));
			}
		};
		for s in self.scatters.borrow().iter().filter(|s| s.visible || hide_show) {
			let look = self.look(s.id);
			lines(s.colour.as_ref(), s.visible, &s.points, look);
			dots(s.colour.as_ref(), s.visible, &s.points, look, self.is_picked(&s.name));
		}
		for s in self.sequences.borrow().iter().filter(|s| s.visible || hide_show) {
			let (look, picked) = (self.look(s.id), self.is_picked(&s.name));
			lines(s.colour.as_ref(), s.visible, &s.terms, look);
			dots(s.colour.as_ref(), s.visible, &s.terms, look, picked);
			// The initial terms, where TI has its green points.
			let first = s.initial.len().min(s.terms.len());
			dots(Some(&FIRST_TERM), s.visible, &s.terms[..first], look, picked);
		}
		pen(cr, 0, 0, false);
		// The trace point: a circle crossed by an X, in the curve's colour; Trace All has one per function and a
		// dotted line at x (TI).
		let all = self.traced_all();
		if let Some(&(_, x, _)) = all.first() {
			let (px, _) = vp.to_px(x, 0.0);
			set(&fg);
			cr.set_line_width(1.0);
			cr.set_dash(&[2.0 * HANDHELD, 2.0 * HANDHELD], 0.0);
			cr.move_to(px, 0.0);
			cr.line_to(px, vp.height);
			let _ = cr.stroke();
			cr.set_dash(&[], 0.0);
		}
		for (c, x, y) in if all.is_empty() {
			self.traced().into_iter().collect()
		} else {
			all
		} {
			let (px, py) = vp.to_px(x, y);
			if py.is_finite() {
				set(c.as_ref().unwrap_or(&fg));
				cr.set_line_width(1.0);
				let (r, arm) = (3.0 * HANDHELD, 6.0 * HANDHELD);
				cr.new_sub_path();
				cr.arc(px, py, r, 0.0, std::f64::consts::TAU);
				for (dx, dy) in [(arm, arm), (arm, -arm)] {
					cr.move_to(px - dx, py - dy);
					cr.line_to(px + dx, py + dy);
				}
				let _ = cr.stroke();
			}
		}
		// Analyze Graph's points: black dots.
		set(&fg);
		let measured = self
			.measures
			.borrow()
			.iter()
			.flat_map(|(m, _)| self.spots(m).0)
			.collect::<Vec<_>>();
		let found = self
			.points
			.borrow()
			.iter()
			.map(|(p, _)| p.at)
			.chain(measured)
			.collect::<Vec<_>>();
		for [x, y] in found.into_iter().filter(|[x, y]| x.is_finite() && y.is_finite()) {
			let (px, py) = vp.to_px(x, y);
			cr.new_sub_path();
			cr.arc(px, py, 2.0 * HANDHELD, 0.0, std::f64::consts::TAU);
		}
		let _ = cr.fill();
		self.draw_picked(cr);
		// A bound to click: a dotted vertical line at the pointer.
		if let (Some("lower bound?" | "upper bound?"), Some((x, _))) = (self.tool.get().prompt(), self.pointer.get()) {
			cr.set_line_width(HANDHELD);
			cr.set_dash(&[HANDHELD, 2.0 * HANDHELD], 0.0);
			cr.move_to(x.round() + 0.5, 0.0);
			cr.line_to(x.round() + 0.5, height);
			let _ = cr.stroke();
			cr.set_dash(&[], 0.0);
		}
		if let (Tool::Box(Some((x0, y0))), Some((x1, y1))) = (self.tool.get(), self.pointer.get()) {
			set(&fg);
			cr.set_line_width(1.0);
			cr.set_dash(&[4.0, 3.0], 0.0);
			cr.rectangle(x0.min(x1) + 0.5, y0.min(y1) + 0.5, (x1 - x0).abs(), (y1 - y0).abs());
			let _ = cr.stroke();
		}
		if let (true, Some(at)) = (self.by_key.get(), self.pointer.get()) {
			draw_cross(cr, &fg, at);
		}
	}

	/// What Attributes made of the graph `id`.
	fn look(&self, id: u32) -> Look {
		self.looks.borrow().get(&id).copied().unwrap_or_default()
	}

	/// The step of the graph `id` when it is discrete.
	fn discrete(&self, id: u32) -> Option<f64> {
		Some(self.look(id))
			.filter(|l| l.points > 0 && l.step > 0.0)
			.map(|l| l.step)
	}

	/// The dot of a discrete graph at `(x, y)`, when that is on the page.
	fn square_at(&self, cr: &gtk::cairo::Context, vp: &Viewport, (x, y): (f64, f64), picked: bool) {
		let at = vp.to_px(x, y);
		if (0.0..=vp.width).contains(&at.0) && (0.0..=vp.height).contains(&at.1) {
			dots::square(cr, at, if picked { 1.5 } else { 1.0 } * HANDHELD);
		}
	}

	/// Put the end values, tick labels and function labels where TI shows them.
	fn place_marks(&self) {
		let vp = self.viewport();
		let w = vp.window;
		let (sx, sy) = self.steps(&vp);
		let (ox, oy) = vp.to_px(0.0f64.clamp(w.xmin, w.xmax), 0.0f64.clamp(w.ymin, w.ymax));
		let size = |l: &gtk::Widget| {
			(
				f64::from(l.measure(gtk::Orientation::Horizontal, -1).1),
				f64::from(l.measure(gtk::Orientation::Vertical, -1).1),
			)
		};
		let gap = 2.0 * HANDHELD;
		// A step typed as `pi/2` shows as `π/2`.
		let mark = |i: usize, step: f64| {
			let own = self.scales.borrow()[i]
				.as_ref()
				.map(|s| nspire_doc::apps::scale_text(&s.0));
			own.unwrap_or_else(|| axis_number(step, 6))
		};
		// xmin, xmax below the x axis at the ends; ymax, ymin left of the y axis at the ends; the steps beside the
		// first tick of each axis.
		let ([xmin, xmax], [ymin, ymax]) = (end_values(w.xmin, w.xmax), end_values(w.ymin, w.ymax));
		let texts = [xmin, xmax, ymax, ymin, mark(0, sx), mark(1, sy)];
		let (axes, ends, _) = self.view.get();
		let mut taken: Vec<[f64; 4]> = Vec::new();
		for (i, (l, t)) in self.end_labels.iter().zip(texts).enumerate() {
			l.set_label(&t);
			l.set_visible(axes && (ends || i >= 4));
			let (lw, lh) = size(l.upcast_ref());
			let (x, y) = match i {
				0 => (0.0, oy + gap),
				1 => (vp.width - lw, oy + gap),
				2 => (ox - lw - gap, 0.0),
				3 => (ox - lw - gap, vp.height - lh),
				4 => (vp.to_px(sx, 0.0).0 - lw / 2.0, oy + gap),
				_ => (ox - lw - gap, vp.to_px(0.0, sy).1 - lh / 2.0),
			};
			let (x, y) = (
				x.clamp(0.0, (vp.width - lw).max(0.0)),
				y.clamp(0.0, (vp.height - lh).max(0.0)),
			);
			self.marks.move_(l, x, y);
			// A step whose tick is far outside the window would lie on an end value.
			if i >= 4
				&& taken
					.iter()
					.any(|t| x < t[2] && t[0] < x + lw && y < t[3] && t[1] < y + lh)
			{
				l.set_visible(false);
			} else if l.is_visible() && i < 4 {
				taken.push([x, y, x + lw, y + lh]);
			}
		}
		// The names over the right end of the x axis, and right of the y axis at the top, clear of ymax.
		for (i, l) in self.axis_names.iter().enumerate() {
			l.set_visible(axes && !l.label().is_empty());
			let (lw, lh) = size(l.upcast_ref());
			let (x, y) = if i == 0 {
				(vp.width - lw, oy - gap - lh)
			} else {
				let beside = |t: &&[f64; 4]| t[1] < lh && t[2] > ox;
				let ymax = taken.iter().find(beside).map_or(ox, |t| t[2]);
				(ymax + 3.0 * gap, 0.0)
			};
			let (x, y) = (
				x.clamp(0.0, (vp.width - lw).max(0.0)),
				y.clamp(0.0, (vp.height - lh).max(0.0)),
			);
			let mut x = x;
			if l.is_visible() {
				let over = |x: f64| {
					let on = |t: &&[f64; 4]| x < t[2] && t[0] < x + lw && y < t[3] && t[1] < y + lh;
					taken.iter().find(on).map(|t| t[0] - gap - lw)
				};
				while let Some(left) = over(x) {
					x = left;
				}
				taken.push([x, y, x + lw, y + lh]);
			}
			self.marks.move_(l, x, y);
		}
		// Trace's coordinates at the bottom right, in the traced function's colour.
		self.trace_label.set_visible(false);
		match self.traced().zip(self.trace_tip.is_visible().then_some(())) {
			Some(((_, x, y), ())) if y.is_finite() => {
				let (px, py) = vp.to_px(x, y);
				let (lw, lh) = size(self.trace_tip.upcast_ref());
				self.marks.move_(
					&self.trace_tip,
					(px + 3.0 * gap).clamp(0.0, (vp.width - lw).max(0.0)),
					(py - lh / 2.0).clamp(0.0, (vp.height - lh).max(0.0)),
				);
			}
			_ => self.trace_tip.set_visible(false),
		}
		let lines = match self.traced_all() {
			all if all.is_empty() => self
				.trace_text_now()
				.into_iter()
				.chain(self.path_texts())
				.collect::<Vec<_>>(),
			all => all
				.into_iter()
				.zip(
					self.curves
						.borrow()
						.iter()
						.filter(|c| c.visible && c.compiled.is_some()),
				)
				.map(|((colour, x, y), c)| {
					(
						colour,
						format!("<b>{}:</b> ( {} , {} )", c.name, self.coordinate(x), self.coordinate(y)),
					)
				})
				.collect(),
		};
		if !lines.is_empty() {
			let hex = |v: f32| (v * 255.0).round() as u8;
			let text = lines
				.into_iter()
				.map(|(colour, text)| match colour {
					Some(c) => format!(
						"<span foreground=\"#{:02x}{:02x}{:02x}\">{text}</span>",
						hex(c.red()),
						hex(c.green()),
						hex(c.blue())
					),
					None => text,
				})
				.collect::<Vec<_>>()
				.join("\n");
			self.trace_label.set_markup(&text);
			self.trace_label.set_visible(true);
			let (lw, lh) = size(self.trace_label.upcast_ref());
			self.marks.move_(
				&self.trace_label,
				(vp.width - lw - gap).max(0.0),
				(vp.height - lh - gap).max(0.0),
			);
		}
		// Each label hangs from its curve's point at t, so it follows a pan or zoom as in TI.
		let unit = vp.width / self.surface.get().map_or(32.0, |s| s[2]);
		// A point's coordinates: left edge at the point, 0.3 page units below it. A measured number: its top left
		// corner at its spot.
		let points = self.points.borrow();
		let measures = self.measures.borrow();
		let labels = points
			.iter()
			.map(|(p, l)| (p.at, 0.3 * unit, l))
			.chain(measures.iter().map(|(m, l)| (self.spots(m).1, 0.0, l)));
		for (at, below, l) in labels {
			self.place_mark(l, Some(at), &vp, below);
		}
		// No number of a graph that has none now: a name in its function lost its value.
		if !self.compiling.get() {
			let gone = |m: &Measure| m.graphs.iter().any(|g| self.function(Some(g)).is_none());
			measures
				.iter()
				.filter(|(m, _)| gone(m))
				.for_each(|(_, l)| l.set_visible(false));
		}
		drop((points, measures));
		// A scatter plot's label: left edge at its dot, as TI hangs it.
		for s in self.scatters.borrow().iter() {
			let Some((t, l)) = &s.label else {
				continue;
			};
			let at = s
				.points
				.get((*t).min(s.points.len().saturating_sub(1)))
				.filter(|_| s.visible);
			let spot = at
				.map(|&(x, y)| vp.to_px(x, y))
				.filter(|(px, py)| (0.0..=vp.width).contains(px) && (0.0..=vp.height).contains(py));
			l.set_visible(spot.is_some());
			if let Some((px, py)) = spot {
				let (lw, lh) = size(l.upcast_ref());
				self.marks
					.move_(l, px.min((vp.width - lw).max(0.0)), py.min((vp.height - lh).max(0.0)));
			}
		}
		self.label_spots.take();
		// Their labels are grey too.
		let hide_show = self.tool.get().shows_hidden();
		// With Automatically hide plot labels, only the graph under the pointer or traced has its label.
		let active = self
			.hide_labels
			.get()
			.then(|| [self.under.borrow().clone(), self.traced_name()]);
		let shows = |name: &str, visible: bool| {
			let is = |a: &[Option<String>; 2]| a.iter().flatten().any(|n| n == name);
			hide_show || visible && active.as_ref().is_none_or(is)
		};
		let grey = |l: &MathView, visible: bool| {
			if visible {
				l.remove_css_class("graph-hidden");
			} else {
				l.add_css_class("graph-hidden");
			}
		};
		for c in self.curves.borrow().iter() {
			let spot = c
				.compiled
				.as_ref()
				.zip(c.anchor)
				.filter(|_| shows(&c.name, c.visible))
				.map(|(f, [t, dx, dy])| (vp.to_px(t, f.eval(t)), dx, dy))
				.filter(|((_, py), ..)| py.is_finite());
			grey(&c.label, c.visible);
			c.label.set_visible(spot.is_some());
			if let Some(((px, py), dx, dy)) = spot {
				self.put_label(&c.name, &c.label, (px + dx * unit, py - dy * unit), &vp);
			}
		}
		// A relation's label stays where the page put it (TI places it again on open).
		for r in self.relations.borrow().iter() {
			grey(&r.label, r.visible);
			let spot = r
				.anchor
				.filter(|_| shows(&r.name, r.visible))
				.map(|[x, y]| vp.to_px(x, y));
			r.label.set_visible(spot.is_some());
			if let Some(at) = spot {
				self.put_label(&r.name, &r.label, at, &vp);
			}
		}
		for c in self.params.borrow().iter() {
			grey(&c.label, c.visible);
			let spot = c
				.anchor
				.filter(|_| shows(&c.names[0], c.visible))
				.and_then(|[t, dx, dy]| Some((c.at(t)?, dx, dy)))
				.map(|((x, y), dx, dy)| (vp.to_px(x, y), dx, dy));
			c.label.set_visible(spot.is_some());
			if let Some(((px, py), dx, dy)) = spot {
				self.put_label(&c.names[0], &c.label, (px + dx * unit, py - dy * unit), &vp);
			}
		}
		for s in self.diffeq.solutions.borrow().iter() {
			grey(&s.label, s.visible);
		}
		self.place_solution_labels(&vp, unit, |n, v| shows(n, v));
		self.place_conics(&vp, 0.3 * unit);
		for s in self.sequences.borrow().iter() {
			grey(&s.label, s.visible);
			let spot = s
				.anchor
				.filter(|_| shows(&s.name, s.visible))
				.and_then(|[n, dx, dy]| {
					let (x, y) = s.terms[s.nearest(n)?];
					Some((vp.to_px(x, y), dx, dy))
				})
				.filter(|((px, _), ..)| (0.0..=vp.width).contains(px));
			s.label.set_visible(spot.is_some());
			if let Some(((px, py), dx, dy)) = spot {
				self.put_label(&s.name, &s.label, (px + dx * unit, py - dy * unit), &vp);
			}
		}
		if let Some(f) = self.figure() {
			f.follow();
		}
	}

	/// The traced graph's name, a parametric one's first.
	fn traced_name(&self) -> Option<String> {
		match self.trace.get()?.0 {
			Target::Function(i) => self.curves.borrow().get(i).map(|c| c.name.clone()),
			Target::Curve(i) => self.params.borrow().get(i).and_then(|c| c.names.first().cloned()),
			Target::Sequence(i) => self.sequences.borrow().get(i).map(|s| s.name.clone()),
			Target::Solution(i) => self.diffeq.solutions.borrow().get(i).map(|s| s.name.clone()),
			Target::Relation(i) => self.relations.borrow().get(i).map(|r| r.name.clone()),
		}
	}

	/// The traced graph's colour and point, while tracing.
	fn traced(&self) -> Option<(Option<gdk::RGBA>, f64, f64)> {
		let (target, v) = self.trace.get()?;
		match target {
			Target::Function(i) => {
				let curves = self.curves.borrow();
				let c = curves.get(i)?;
				Some((c.colour, v, c.compiled.as_ref()?.eval(v)))
			}
			Target::Curve(i) => {
				let params = self.params.borrow();
				let c = params.get(i)?;
				let (x, y) = c.at(v)?;
				Some((c.colour, x, y))
			}
			Target::Sequence(i) => {
				let sequences = self.sequences.borrow();
				let s = sequences.get(i)?;
				let (x, y) = s.terms[s.nearest(v)?];
				Some((s.colour, x, y))
			}
			Target::Solution(i) => {
				let solutions = self.diffeq.solutions.borrow();
				let s = solutions.get(i)?;
				let (x, y) = *s.points.get(s.nearest(v)?)?;
				Some((s.colour, x, y))
			}
			Target::Relation(i) => {
				let relations = self.relations.borrow();
				let r = relations.get(i)?;
				let (vp, at) = (self.viewport(), self.on_line.get().at);
				// A slider can have moved the line.
				let px = r.settle(&vp, vp.to_px(at.0, at.1));
				let (x, y) = px.map_or(at, |p| vp.from_px(p.0, p.1));
				let w = vp.window;
				let whole = |v: f64, size: f64| if v.abs() < 1e-9 * size { 0.0 } else { v };
				Some((r.colour, whole(x, w.xmax - w.xmin), whole(y, w.ymax - w.ymin)))
			}
		}
	}

	/// Trace All's points: every shown function graph at the trace's x, in construction order.
	fn traced_all(&self) -> Vec<(Option<gdk::RGBA>, f64, f64)> {
		let Some((Target::Function(_), x)) = self.trace.get().filter(|_| self.trace_all.get()) else {
			return Vec::new();
		};
		let curves = self.curves.borrow();
		curves
			.iter()
			.filter(|c| c.visible)
			.filter_map(|c| Some((c.colour, x, c.compiled.as_ref()?.eval(x))))
			.collect()
	}

	/// A coordinate as the page shows it, `undef` for none.
	fn coordinate(&self, v: f64) -> String {
		if v.is_finite() {
			coordinate_text(v, self.digits.get())
		} else {
			"undef".into()
		}
	}

	/// Trace's coordinates as TI shows them, as markup, and their colour: `f1: ( 0.3 ,
	/// 0.2955 )`, `x1,y1: ( 0.9914 , 0.1305 ), t= 0.1309`, or a polar graph's `r1: ( 1.013 , 0.3465 rad )`.
	fn trace_text_now(&self) -> Option<(Option<gdk::RGBA>, String)> {
		let (target, v) = self.trace.get()?;
		match target {
			Target::Sequence(i) => {
				let (colour, x, y) = self.traced()?;
				let sequences = self.sequences.borrow();
				let s = sequences.get(i)?;
				let n = self.coordinate(s.numbers[s.nearest(v)?]);
				let (name, x, y) = (&s.name, self.coordinate(x), self.coordinate(y));
				Some((colour, format!("<b>{name}:</b> ( {x} , {y} ), <i>n</i>= {n}")))
			}
			Target::Solution(_) => {
				let (colour, x, y) = self.traced()?;
				let name = self.traced_name()?;
				let (at, x, y) = (self.coordinate(v), self.coordinate(x), self.coordinate(y));
				Some((colour, format!("<i>{name}:</i> ( {x} , {y} ), <i>x</i>= {at}")))
			}
			Target::Relation(_) => {
				let (colour, x, y) = self.traced()?;
				let (name, x, y) = (self.traced_name()?, self.coordinate(x), self.coordinate(y));
				Some((colour, format!("<b>{name}:</b> ( {x} , {y} )")))
			}
			_ => self.graph_text(target, v, self.snapped.get() == Some(nspire_plot::Interest::Zero)),
		}
	}

	/// The coordinates of a function's or curve's point at `v`, and its colour; `zero` when it was found as a zero.
	fn graph_text(&self, target: Target, v: f64, zero: bool) -> Option<(Option<gdk::RGBA>, String)> {
		match target {
			Target::Sequence(_) | Target::Solution(_) | Target::Relation(_) => None,
			Target::Function(i) => {
				let curves = self.curves.borrow();
				let c = curves.get(i)?;
				// sin(π) is 1.2e-16; TI shows a zero as 0.
				let y = if zero {
					0.0
				} else {
					c.compiled.as_ref().map_or(f64::NAN, |f| f.eval(v))
				};
				let text = format!("<b>{}:</b> ( {} , {} )", c.name, self.coordinate(v), self.coordinate(y));
				Some((c.colour, text))
			}
			Target::Curve(i) => {
				let params = self.params.borrow();
				let c = params.get(i)?;
				let text = match c.compiled.as_slice() {
					[Some(r)] => {
						// shortcut: TI's unit after θ in Degree and Gradian mode was not seen; ° and ᵍ are assumed.
						let unit = match c.angle {
							AngleMode::Radian => " <i>rad</i>",
							AngleMode::Degree => "°",
							AngleMode::Gradian => "ᵍ",
						};
						format!(
							"<b>{}:</b> ( {} , {}{unit} )",
							c.names[0],
							self.coordinate(r.eval(v)),
							self.coordinate(v)
						)
					}
					_ => {
						let (x, y) = c.at(v).unwrap_or((f64::NAN, f64::NAN));
						format!(
							"<b>{}:</b> ( {} , {} ), <i>{}</i>= {}",
							c.names.join(","),
							self.coordinate(x),
							self.coordinate(y),
							c.var,
							self.coordinate(v)
						)
					}
				};
				Some((c.colour, text))
			}
		}
	}

	/// The drawn curve nearest the pixel `(px, py)`, within a few pixels.
	/// Hide/Show: the graph under the pointer, hidden ones too, by name, and whether it shows.
	fn any_graph_at(&self, px: f64, py: f64) -> Option<(String, bool)> {
		let vp = self.viewport();
		let reach = 6.0 * HANDHELD;
		let function = self.curve_near(px, py, true).map(|i| {
			let c = &self.curves.borrow()[i];
			(c.name.clone(), c.visible)
		});
		let near = |p: &ParamCurve| {
			p.points()
				.iter()
				.flatten()
				.map(|&(x, y)| {
					let (cx, cy) = vp.to_px(x, y);
					(cx - px).hypot(cy - py)
				})
				.fold(f64::INFINITY, f64::min)
		};
		let param = self
			.params
			.borrow()
			.iter()
			.map(|p| (p, near(p)))
			.filter(|(_, d)| *d <= reach)
			.min_by(|a, b| a.1.total_cmp(&b.1))
			.and_then(|(p, _)| Some((p.names.first()?.clone(), p.visible)));
		let sequence = || {
			let sequences = self.sequences.borrow();
			let s = sequences.iter().find(|s| {
				s.terms.iter().any(|&(x, y)| {
					let (cx, cy) = vp.to_px(x, y);
					(cx - px).hypot(cy - py) <= reach
				})
			})?;
			Some((s.name.clone(), s.visible))
		};
		let scatter = || {
			let scatters = self.scatters.borrow();
			let near = |&(x, y): &(f64, f64)| {
				let (cx, cy) = vp.to_px(x, y);
				(cx - px).hypot(cy - py) <= reach
			};
			let s = scatters.iter().find(|s| s.points.iter().any(near))?;
			Some((s.name.clone(), s.visible))
		};
		function
			.or(param)
			.or_else(sequence)
			.or_else(scatter)
			.or_else(|| self.solution_near(&vp, (px, py), reach))
	}

	fn curve_at(&self, px: f64, py: f64) -> Option<usize> {
		self.curve_near(px, py, false)
	}

	/// The function graph nearest the pointer within reach; hidden ones too when `hidden`.
	fn curve_near(&self, px: f64, py: f64, hidden: bool) -> Option<usize> {
		let vp = self.viewport();
		let reach = 6.0 * HANDHELD;
		let curves = self.curves.borrow();
		let distance = |f: &CompiledFunction| {
			// Columns around the pointer, so a steep part counts too.
			(-4..=4)
				.map(|i| {
					let x = px + f64::from(i) * HANDHELD;
					let (cx, cy) = vp.to_px(vp.from_px(x, 0.0).0, f.eval(vp.from_px(x, 0.0).0));
					(cx - px).hypot(cy - py)
				})
				.filter(|d| d.is_finite())
				.fold(f64::INFINITY, f64::min)
		};
		(0..curves.len())
			.filter(|&i| curves[i].visible || hidden)
			.filter_map(|i| Some((i, distance(curves[i].compiled.as_deref()?))))
			.filter(|&(_, d)| d <= reach)
			.min_by(|a, b| a.1.total_cmp(&b.1))
			.map(|(i, _)| i)
	}

	/// The compiled function named `name`.
	fn function(&self, name: Option<&String>) -> Option<Arc<CompiledFunction>> {
		let name = name?;
		self.curves.borrow().iter().find(|c| c.name == *name)?.compiled.clone()
	}

	/// A measured number's dots and the spot of its number, from the functions as they are now: dy/dx at its
	/// point on the graph; an integral's bounds on the x axis, an area's on the first graph, the number over the
	/// middle of the region (TI's `t` 0.5).
	fn spots(&self, m: &Measure) -> (Vec<[f64; 2]>, [f64; 2]) {
		let Some(f) = self.function(m.graphs.first()) else {
			return (m.points.clone(), m.at);
		};
		let on = |x: f64| [x, f.eval(x)];
		match (m.kind, m.points.as_slice()) {
			(MeasureKind::Slope, [p, ..]) => (vec![on(p[0])], on(p[0])),
			(MeasureKind::Integral, [a, b, ..]) => (vec![[a[0], 0.0], [b[0], 0.0]], on((a[0] + b[0]) / 2.0)),
			(MeasureKind::Area, [a, b, ..]) => (vec![on(a[0]), on(b[0])], on((a[0] + b[0]) / 2.0)),
			_ => (m.points.clone(), m.at),
		}
	}

	/// An Analyze Graph item: ask for the graph. With one function graph drawn, an item on one graph takes it
	/// without asking, as TI does; parametric and polar graphs are not analyzed.
	fn start_analyze(&self, kind: Analysis) {
		self.end_trace();
		self.show_entry(false, true);
		let shown: Vec<usize> = {
			let curves = self.curves.borrow();
			(0..curves.len())
				.filter(|&i| curves[i].visible && curves[i].compiled.is_some())
				.collect()
		};
		let first = match shown.as_slice() {
			[only] if !kind.two_graphs() => Some(*only),
			_ => None,
		};
		self.set_tool(Tool::Analyze {
			kind,
			graphs: [first, None],
			lower: None,
		});
		self.place_marks();
	}

	/// A click with an Analyze Graph item: a graph, then the bounds; the second bound starts the search.
	fn analyze_click(&self, kind: Analysis, graphs: [Option<usize>; 2], lower: Option<f64>, at: (f64, f64)) {
		let next = match graphs {
			[None, _] => match self.curve_at(at.0, at.1) {
				Some(i) => [Some(i), None],
				None => return,
			},
			[Some(first), None] if kind.two_graphs() => match self.curve_at(at.0, at.1) {
				Some(i) if i != first => [Some(first), Some(i)],
				_ => return,
			},
			_ => return self.analyze_at(kind, graphs, lower, self.viewport().from_px(at.0, at.1).0),
		};
		self.hover.set(None);
		self.set_tool(Tool::Analyze {
			kind,
			graphs: next,
			lower: None,
		});
	}

	/// A bound, or dy/dx's position, clicked or typed.
	fn analyze_at(&self, kind: Analysis, graphs: [Option<usize>; 2], lower: Option<f64>, x: f64) {
		match (kind, lower) {
			(Analysis::Slope, _) => self.measure(MeasureKind::Slope, graphs, [x, x]),
			(_, None) => self.set_tool(Tool::Analyze {
				kind,
				graphs,
				lower: Some(x),
			}),
			(Analysis::Point(k), Some(lo)) => self.search(k, graphs, [lo, x]),
			(Analysis::Area, Some(lo)) => self.measure(MeasureKind::Area, graphs, [lo, x]),
			(Analysis::Integral, Some(lo)) => self.measure(MeasureKind::Integral, graphs, [lo, x]),
		}
	}

	/// Look for the point between the bounds off the GTK thread, then store it as one undo step.
	fn search(&self, kind: Interest, graphs: [Option<usize>; 2], bounds: [f64; 2]) {
		let (f, g, names) = {
			let curves = self.curves.borrow();
			let get = |i: Option<usize>| i.and_then(|i| curves.get(i));
			let names: Vec<String> = graphs.iter().filter_map(|&i| get(i).map(|c| c.name.clone())).collect();
			(
				get(graphs[0]).and_then(|c| c.compiled.clone()),
				get(graphs[1]).and_then(|c| c.compiled.clone()),
				names,
			)
		};
		self.set_tool(Tool::Pointer);
		let Some(f) = f else {
			return;
		};
		let search = self.search.get();
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let found = gio::spawn_blocking(move || {
				let other = |x: f64| g.as_ref().map_or(f64::NAN, |g| g.eval(x));
				let g: Option<&dyn Fn(f64) -> f64> = if g.is_some() { Some(&other) } else { None };
				nspire_plot::locate(kind, &|x| f.eval(x), g, bounds[0], bounds[1]).map(|x| [x, f.eval(x)])
			})
			.await;
			let Some(v) = weak.upgrade().map(GraphsView).filter(|v| v.search.get() == search) else {
				return;
			};
			// TI says so in its Error dialog.
			let Ok(Some(at)) = found else {
				if let Some(w) = v.tab.upgrade().and_then(|t| t.window()) {
					super::dialogs::show_error(w.win.upcast_ref(), not_found(kind));
				}
				return;
			};
			let Some(tab) = v.tab.upgrade() else {
				return;
			};
			let edit = Edit::Graphs {
				pane: v.pane,
				edit: GraphsEdit::AddPoint(PointOfInterest {
					id: 0,
					kind,
					graphs: names,
					bounds,
					at,
				}),
			};
			if tab.apply_from(edit, Some(v.pane)) {
				v.reload();
			}
		});
	}

	/// dy/dx at `xs[0]`, or the integral or bounded area from `xs[0]` to `xs[1]`: the value from the problem's CAS
	/// in Approximate mode, off the GTK thread, then one undo step.
	fn measure(&self, kind: MeasureKind, graphs: [Option<usize>; 2], xs: [f64; 2]) {
		// An area is never negative. shortcut: an integral keeps the click order; TI's sign for bounds clicked
		// right to left is not observed.
		let xs = if kind == MeasureKind::Area {
			[xs[0].min(xs[1]), xs[0].max(xs[1])]
		} else {
			xs
		};
		let picked: Vec<(String, MathNode)> = {
			let curves = self.curves.borrow();
			graphs
				.iter()
				.flatten()
				.filter_map(|&i| curves.get(i).map(|c| (c.name.clone(), c.body.clone())))
				.collect()
		};
		self.set_tool(Tool::Pointer);
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let bodies: Vec<String> = picked.iter().map(|p| nspire_math::to_linear(&p.1)).collect();
		let Some(entry) = follow::entry_of(kind, &bodies, &xs) else {
			return;
		};
		let mut settings = graph_settings(&tab.doc.borrow());
		settings.calculation = nspire_math::format::CalculationMode::Approximate;
		let cas = tab.cas(self.pane.problem);
		let search = self.search.get();
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let answer = cas.call(move |c| c.evaluate(&entry, &settings).map(|o| o.value)).await;
			let Some(v) = weak.upgrade().map(GraphsView).filter(|v| v.search.get() == search) else {
				return;
			};
			let value = match answer {
				Some(Ok(n)) => value_of(&n),
				Some(Err(e)) => {
					v.ask.set_label(&format!("Error: {e}"));
					v.ask.set_visible(true);
					return;
				}
				None => None,
			};
			let Some(value) = value else {
				v.ask.set_label("undef");
				v.ask.set_visible(true);
				return;
			};
			let Some(tab) = v.tab.upgrade() else {
				return;
			};
			let names: Vec<String> = picked.into_iter().map(|p| p.0).collect();
			let points = match kind {
				MeasureKind::Slope => vec![[xs[0], 0.0]],
				_ => vec![[xs[0], 0.0], [xs[1], 0.0]],
			};
			let mut m = Measure {
				id: 0,
				kind,
				graphs: names,
				points,
				value,
				at: [0.0; 2],
			};
			// The page positions TI stores: the points on the graph, the number at its spot.
			let (dots, at) = v.spots(&m);
			m.points = dots;
			m.at = at;
			let edit = Edit::Graphs {
				pane: v.pane,
				edit: GraphsEdit::AddMeasure(m),
			};
			if tab.apply_from(edit, Some(v.pane)) {
				v.reload();
			}
		});
	}

	/// For tests: dy/dx, integrals and bounded areas as shown.
	pub fn measure_texts(&self) -> Vec<String> {
		self.measures
			.borrow()
			.iter()
			.map(|(_, l)| l.text().to_string())
			.collect()
	}

	/// For tests: whether those numbers show.
	pub fn measures_shown(&self) -> bool {
		self.measures.borrow().iter().any(|(_, l)| l.is_visible())
	}

	/// For tests: Analyze Graph's question or message, while it shows.
	pub fn analyze_prompt(&self) -> Option<String> {
		self.ask.is_visible().then(|| self.ask.text().to_string())
	}

	/// For tests: the pixel of graph point `(x, y)` on the drawing.
	pub fn pixel_of(&self, x: f64, y: f64) -> (f64, f64) {
		self.viewport().to_px(x, y)
	}

	/// For tests: the labels of Analyze Graph's points.
	pub fn point_texts(&self) -> Vec<String> {
		self.points.borrow().iter().map(|(_, l)| l.text().to_string()).collect()
	}

	/// For tests: those of the points on the page now.
	pub fn shown_point_texts(&self) -> Vec<String> {
		let points = self.points.borrow();
		points
			.iter()
			.filter(|(_, l)| l.is_visible())
			.map(|(_, l)| l.text().to_string())
			.collect()
	}

	fn end_trace(&self) {
		self.trace.set(None);
		self.trace_all.set(false);
		self.trace_tip.set_visible(false);
	}

	/// Graph Trace: where the last trace ended, as TI does; else on the first drawn graph, at the
	/// middle of the window.
	fn start_trace(&self, all: bool) {
		self.set_tool(Tool::Pointer);
		// Trace All takes function graphs only, as TI's shot shows; parametric and polar were not seen.
		let list: Vec<Target> = self
			.traceable()
			.into_iter()
			.filter(|t| !all || matches!(t, Target::Function(_)))
			.collect();
		let Some(&first) = list.first() else {
			return;
		};
		self.trace_all.set(all);
		self.show_entry(false, true);
		if let Some((target, v)) = self.last_trace.get().filter(|(t, _)| list.contains(t)) {
			return match target {
				Target::Relation(_) => self.arrive(target, self.on_line.get().at),
				_ => self.trace_to(target, v, None),
			};
		}
		let w = self.window.get();
		let step = self.trace_step.get().value().unwrap_or_else(|| trace_step(&w));
		let middle = ((w.xmin + w.xmax) / 2.0 / step).round() * step;
		// TI starts at the upper left of a circle around the middle.
		let aside = match first {
			Target::Relation(_) => (w.xmax - w.xmin) / 10.0,
			_ => 0.0,
		};
		self.arrive(first, (middle - aside, (w.ymin + w.ymax) / 2.0 + aside));
	}

	/// Trace arrives on `target` from graph point `at` (start, Up, Down): a function at the same x, a parametric
	/// or polar graph and a relation at the point nearest `at`.
	fn arrive(&self, target: Target, at: (f64, f64)) {
		match target {
			Target::Function(i) => self.trace_on(i, at.0),
			Target::Curve(i) => {
				let vp = self.viewport();
				let pixel = vp.to_px(at.0, at.1);
				let t = self.params.borrow().get(i).and_then(|c| c.nearest(&vp, pixel));
				if let Some(t) = t {
					self.trace_to(target, t, None);
				}
			}
			Target::Sequence(i) => {
				let n = self.sequences.borrow().get(i).and_then(|s| s.near(at));
				if let Some(n) = n {
					self.trace_to(target, n, None);
				}
			}
			Target::Solution(i) => {
				let vp = self.viewport();
				let x = self
					.diffeq
					.solutions
					.borrow()
					.get(i)
					.and_then(|s| s.nearest_to(&vp, at));
				if let Some(x) = x {
					self.trace_to(target, x, None);
				}
			}
			Target::Relation(i) => {
				self.trace_line(i, |lines, vp| nspire_plot::Place::nearest(lines, vp.to_px(at.0, at.1)))
			}
		}
	}

	/// Trace goes to the place that `find` has on the line of relation `i`, in pixels.
	fn trace_line(&self, i: usize, find: impl Fn(&[Vec<(f64, f64)>], &Viewport) -> Option<nspire_plot::Place>) {
		let vp = self.viewport();
		let place = self.relations.borrow().get(i).and_then(|r| {
			let place = find(&r.lines(&vp), &vp)?;
			let at = r.settle(&vp, place.at)?;
			Some(nspire_plot::Place {
				at: vp.from_px(at.0, at.1),
				..place
			})
		});
		if let Some(place) = place {
			self.on_line.set(place);
			self.trace_to(Target::Relation(i), place.at.0, None);
		}
	}

	/// Trace arrives on curve `i` at `x` (start, Up, Down): a zero or extremum within half a step takes it.
	fn trace_on(&self, i: usize, x: f64) {
		let half = trace_step(&self.window.get()) / 2.0;
		match self.interest(i, x - half, x + half) {
			Some((p, kind)) => self.trace_to(Target::Function(i), p, Some(kind)),
			None => self.trace_to(Target::Function(i), x, None),
		}
	}

	/// The first zero or extremum of curve `i` after `from`, up to `to`. TI 6.3 does not snap to intersections.
	fn interest(&self, i: usize, from: f64, to: f64) -> Option<(f64, nspire_plot::Interest)> {
		let f = self
			.curves
			.borrow()
			.get(i)?
			.compiled
			.clone()
			.filter(|_| self.find_points.get())?;
		nspire_plot::next_interest(&|x| f.eval(x), &[], from, to)
	}

	/// Put the trace point on `target` at `x` (t on a parametric or polar graph), named `tip` when it snapped. A
	/// point outside the window pans it (one undo step) so the point is a tenth of the window inside the edge it
	/// passed, as TI does.
	fn trace_to(&self, target: Target, x: f64, tip: Option<nspire_plot::Interest>) {
		self.trace.set(Some((target, x)));
		self.last_trace.set(Some((target, x)));
		let Some((_, x, y)) = self.traced() else {
			self.place_marks();
			self.area.queue_draw();
			return;
		};
		self.snapped.set(tip);
		self.trace_tip.set_label(tip.map_or("", |k| k.name()));
		self.trace_tip.set_visible(tip.is_some());
		let w = self.window.get();
		let inside = |v: f64, lo: f64, hi: f64| {
			let m = (hi - lo) / 10.0;
			if v > hi {
				v + m - hi
			} else if v < lo {
				v - m - lo
			} else {
				0.0
			}
		};
		let dx = inside(x, w.xmin, w.xmax);
		let dy = if y.is_finite() { inside(y, w.ymin, w.ymax) } else { 0.0 };
		if dx != 0.0 || dy != 0.0 {
			self.set_window(w.pan(dx, dy));
		}
		self.place_marks();
		self.area.queue_draw();
	}

	/// The graphs Trace can be on, drawn and compiled, in construction order as TI's Up takes them.
	fn traceable(&self) -> Vec<Target> {
		let curves = self.curves.borrow();
		let params = self.params.borrow();
		let mut list: Vec<(u32, Target)> = curves
			.iter()
			.enumerate()
			.filter(|(_, c)| c.visible && c.compiled.is_some())
			.map(|(i, c)| (c.id, Target::Function(i)))
			.chain(
				params
					.iter()
					.enumerate()
					.filter(|(_, c)| c.visible && c.compiled.iter().all(Option::is_some))
					.map(|(i, c)| (c.id, Target::Curve(i))),
			)
			.chain(
				self.sequences
					.borrow()
					.iter()
					.enumerate()
					.filter(|(_, s)| s.visible && !s.terms.is_empty())
					.map(|(i, s)| (s.id, Target::Sequence(i))),
			)
			.chain(
				self.diffeq
					.solutions
					.borrow()
					.iter()
					.enumerate()
					.filter(|(_, s)| s.visible && !s.points.is_empty())
					.map(|(i, s)| (s.id, Target::Solution(i))),
			)
			.chain(
				self.relations
					.borrow()
					.iter()
					.enumerate()
					.filter(|(_, r)| r.visible && r.drawn.last().is_some_and(|(_, s)| !s.line.is_empty()))
					.map(|(i, r)| (r.id, Target::Relation(i))),
			)
			.collect();
		list.sort_by_key(|t| t.0);
		list.into_iter().map(|t| t.1).collect()
	}

	/// Left / Right move by the trace step, Up / Down change function, a number moves to that x.
	fn trace_key(&self, key: gdk::Key) -> bool {
		use gdk::Key;
		let Some((target, x)) = self.trace.get() else {
			return false;
		};
		let w = self.window.get();
		// A parametric or polar graph steps in t on a 64th of its range (0.1 for 0 to 2π, as TI).
		let range = match target {
			Target::Curve(i) => self.params.borrow().get(i).map(|c| c.range),
			_ => None,
		};
		let auto = match (target, range) {
			(_, Some([t0, t1, _])) => one_digit((t1 - t0) / 64.0),
			// TI's steps on x²+y²=9 are 0.2157 long in a window of 20.
			(Target::Relation(_), _) => (w.xmax - w.xmin) / 92.7,
			_ => trace_step(&w),
		};
		let step = self.trace_step.get().value().unwrap_or(auto);
		let next = |delta: isize| {
			let list = self.traceable();
			let at = list.iter().position(|&j| j == target).unwrap_or(0);
			list.get((at as isize + delta).rem_euclid(list.len().max(1) as isize) as usize)
				.copied()
				.unwrap_or(target)
		};
		let here = self.traced().map_or((x, 0.0), |t| (t.1, t.2));
		match key {
			Key::Left | Key::KP_Left | Key::Right | Key::KP_Right => {
				let dir = if matches!(key, Key::Left | Key::KP_Left) {
					-1.0
				} else {
					1.0
				};
				let to = ((x + dir * step) / step).round() * step;
				match (target, range) {
					// A sequence goes from term to term.
					(Target::Sequence(i), _) => {
						let to = self.sequences.borrow().get(i).and_then(|s| {
							let at = s.nearest(x)?.saturating_add_signed(dir as isize);
							s.numbers.get(at).copied()
						});
						if let Some(n) = to {
							self.trace_to(target, n, None);
						}
					}
					// A solution goes from plotted point to plotted point.
					(Target::Solution(i), _) => {
						let to = self
							.diffeq
							.solutions
							.borrow()
							.get(i)
							.and_then(|s| s.beside(x, dir as isize));
						if let Some(x) = to {
							self.trace_to(target, x, None);
						}
					}
					(Target::Relation(i), _) => self.trace_line(i, |lines, vp| {
						let nspire_plot::Place { at, way } = self.on_line.get();
						let at = vp.to_px(at.0, at.1);
						let step = dir * step * vp.width / (w.xmax - w.xmin);
						nspire_plot::Place { at, way }.along(lines, step)
					}),
					// shortcut: TI's behaviour past tmin or tmax was not seen; the point stops there.
					(_, Some([t0, t1, _])) => self.trace_to(target, to.clamp(t0, t1), None),
					// Trace All steps by the trace step only (TI: 0 to 0.3).
					(Target::Function(_), None) if self.trace_all.get() => self.trace_to(target, to, None),
					// A zero or extremum on the way stops the step there.
					(Target::Function(i), None) => match self.interest(i, x, to) {
						Some((p, kind)) => self.trace_to(target, p, Some(kind)),
						None => self.trace_to(target, to, None),
					},
					(Target::Curve(_), None) => {}
				}
			}
			Key::Up | Key::KP_Up | Key::Down | Key::KP_Down if self.trace_all.get() => {}
			Key::Up | Key::KP_Up => self.arrive(next(1), here),
			Key::Down | Key::KP_Down => self.arrive(next(-1), here),
			Key::Escape => {
				self.end_trace();
				self.place_marks();
				self.area.queue_draw();
			}
			_ => {
				// shortcut: TI's prompt for a typed t was not seen; `t=` follows its `x=`.
				let var = match target {
					Target::Curve(i) => self.params.borrow().get(i).map_or("t".into(), |c| c.var.clone()),
					Target::Function(_) | Target::Solution(_) => "x".into(),
					Target::Sequence(_) => "n".into(),
					// shortcut: a relation can have several points at one x; what TI asks was not seen.
					Target::Relation(_) => return false,
				};
				return self.ask_number(key, &var, self.viewport().to_px(here.0, here.1));
			}
		}
		true
	}

	/// The first character of a number opens `x=` below pixel `at`; whether `key` was one.
	fn ask_number(&self, key: gdk::Key, var: &str, at: (f64, f64)) -> bool {
		let start = |c: &char| c.is_ascii_digit() || matches!(c, '-' | '.');
		let Some(c) = key.to_unicode().filter(start) else {
			return false;
		};
		self.trace_prompt.set_label(&format!("{var}="));
		self.trace_entry.set_margin_start((at.0 + 4.0) as i32);
		self.trace_entry.set_margin_top((at.1 + 8.0).max(0.0) as i32);
		self.trace_x.set_text(&c.to_string());
		self.trace_entry.set_visible(true);
		self.trace_x.grab_focus();
		self.trace_x.set_position(-1);
		true
	}

	/// A key while a tool waits for a click: the arrows move the pointer, Enter clicks there.
	fn pointer_key(&self, key: gdk::Key, state: gdk::ModifierType) -> bool {
		let tool = self.tool.get();
		if matches!(tool, Tool::Pointer | Tool::Image) {
			return false;
		}
		if let Some((x, y)) = step_pointer(&self.area, self.pointer.get(), key, state) {
			self.pointed(x, y);
			self.pointer.set(Some((x, y)));
			self.by_key.set(true);
			self.area.queue_draw();
			return true;
		}
		let at = self.pointer.get().filter(|_| self.by_key.get());
		let (Some(at), gdk::Key::Return | gdk::Key::KP_Enter) = (at, key) else {
			return false;
		};
		self.click(tool, at);
		// The next question goes on from here.
		if self.tool.get() != Tool::Pointer {
			self.pointer.set(Some(at));
			self.by_key.set(true);
		}
		true
	}

	/// A number typed where Analyze Graph asks for a bound or a position.
	fn bound_key(&self, key: gdk::Key) -> bool {
		let asks = matches!(
			self.tool.get().prompt(),
			Some("lower bound?" | "upper bound?" | "position?")
		);
		let middle = (f64::from(self.area.width()) / 2.0, f64::from(self.area.height()) / 2.0);
		asks && self.ask_number(key, "x", self.pointer.get().unwrap_or(middle))
	}

	/// For tests: the name beside a point Trace snapped to.
	pub fn trace_tip(&self) -> Option<String> {
		self.trace_tip.is_visible().then(|| self.trace_tip.text().to_string())
	}

	/// For tests: the trace coordinates as shown, while tracing.
	pub fn trace_text(&self) -> Option<String> {
		self.trace_label
			.is_visible()
			.then(|| self.trace_label.text().to_string())
	}

	/// The drawing's height over its width, as the page's axes have it.
	fn aspect(&self) -> f64 {
		self.surface.get().map_or(2.0 / 3.0, |s| s[3] / s[2])
	}

	/// The window shown.
	pub fn window(&self) -> Window {
		self.window.get()
	}

	/// XScale and YScale as typed; none is Auto.
	pub fn scales(&self) -> [Scale; 2] {
		self.scales.borrow().clone()
	}

	/// Show `w` and store it in the page as one undo step.
	pub fn set_window(&self, w: Window) {
		self.set_window_and(w, &[]);
	}

	/// Window Settings ▸ OK: the window and both scales as one undo step.
	pub fn set_window_scales(&self, w: Window, scales: [Scale; 2]) {
		let more = (scales != self.scales()).then_some(GraphsEdit::SetScales(scales));
		self.set_window_and(w, more.as_slice());
	}

	/// The window and other page settings as one undo step.
	fn set_window_and(&self, w: Window, more: &[GraphsEdit]) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let edits = std::iter::once(GraphsEdit::SetWindow(w))
			.chain(more.iter().cloned())
			.map(|edit| Edit::Graphs { pane: self.pane, edit })
			.collect();
		tab.transaction("Window", edits, Some(self.pane), true);
		self.reload();
	}

	/// Drag to pan; with Zoom – In, Out or Box a click zooms.
	fn add_pointer(&self) {
		let drag = gtk::GestureDrag::new();
		let start = Rc::new(Cell::new(Window::STANDARD));
		let weak = Rc::downgrade(&self.0);
		let s = start.clone();
		drag.connect_drag_begin(move |_, x, y| {
			if let Some(v) = weak.upgrade() {
				v.area.grab_focus();
				s.set(v.window.get());
				// A message of Analyze Graph goes with the next click.
				if v.tool.get().prompt().is_none() {
					v.ask.set_visible(false);
				}
				let v = GraphsView(v);
				match v.tool.get() {
					Tool::Image => v.picture_down((x, y)),
					_ => v.label_down((x, y)),
				}
			}
		});
		let weak = Rc::downgrade(&self.0);
		let s = start.clone();
		drag.connect_drag_update(move |_, dx, dy| {
			let Some(v) = weak.upgrade().map(GraphsView) else {
				return;
			};
			if let Some(f) = v.figure() {
				f.hide_guide();
			}
			if v.label_follows(dx, dy) {
				return;
			}
			if v.tool.get() == Tool::Pointer {
				if v.pinned(None) {
					return;
				}
				let vp = v.viewport();
				let w = s.get();
				v.window
					.set(w.pan(-dx / vp.width * (w.xmax - w.xmin), dy / vp.height * (w.ymax - w.ymin)));
				v.place_marks();
				v.area.queue_draw();
			} else if v.tool.get() == Tool::Image {
				v.picture_drag(dx, dy);
			}
		});
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_end(move |g, dx, dy| {
			let (Some(v), Some((x, y))) = (weak.upgrade().map(GraphsView), g.start_point()) else {
				return;
			};
			let moved = dx.hypot(dy) >= 4.0;
			if !moved {
				v.label_follows(0.0, 0.0);
				v.label_drag.take();
			}
			match v.tool.get() {
				Tool::Pointer if v.label_up(dx, dy) => {}
				Tool::Pointer if moved && v.pinned(None) => {}
				Tool::Pointer if moved => v.set_window(v.window.get()),
				Tool::Pointer => v.pick((x, y)),
				Tool::Image => v.picture_up(),
				tool => v.click(tool, (x + dx, y + dy)),
			}
		});
		self.area.add_controller(drag);
		let click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
		let weak = Rc::downgrade(&self.0);
		click.connect_pressed(move |_, _, x, y| {
			if let Some(v) = weak.upgrade().map(GraphsView) {
				v.context((x, y));
			}
		});
		self.area.add_controller(click);
		let motion = gtk::EventControllerMotion::new();
		let weak = Rc::downgrade(&self.0);
		motion.connect_motion(move |_, x, y| {
			if let Some(v) = weak.upgrade().map(GraphsView) {
				let rests = v.mouse.replace((x, y)) == (x, y);
				if rests && v.by_key.get() {
					return;
				}
				if v.by_key.replace(false) {
					v.area.queue_draw();
				}
				v.pointed(x, y);
			}
		});
		let weak = Rc::downgrade(&self.0);
		motion.connect_enter(move |_, x, y| {
			if let Some(v) = weak.upgrade() {
				v.mouse.set((x, y));
			}
		});
		self.area.add_controller(motion);
	}

	/// The pointer is at widget point `(x, y)`: what the tool in use shows there.
	fn pointed(&self, x: f64, y: f64) {
		match self.tool.get().prompt() {
			Some("graph?" | "2nd graph?") => {
				let hover = self.curve_at(x, y);
				if hover != self.hover.get() {
					self.hover.set(hover);
					self.area.queue_draw();
				}
				let name = hover.and_then(|i| self.curves.borrow().get(i).map(|c| c.name.clone()));
				self.graph_tip.set_visible(name.is_some());
				if let Some(name) = name {
					self.graph_tip.set_label(&format!("graph {name}"));
					self.marks.move_(&self.graph_tip, x + 12.0, (y - 24.0).max(0.0));
				}
			}
			Some(_) => {
				self.pointer.set(Some((x, y)));
				self.area.queue_draw();
			}
			None if matches!(self.tool.get(), Tool::Box(Some(_))) => {
				self.pointer.set(Some((x, y)));
				self.area.queue_draw();
			}
			None if matches!(self.tool.get(), Tool::Conic(_)) => {
				if let Tool::Conic(part) = self.tool.get() {
					self.conic_hover(part, (x, y));
				}
			}
			None if self.hide_labels.get() => {
				let under = self
					.any_graph_at(x, y)
					.map(|g| g.0)
					.or_else(|| self.relation_at((x, y)).map(|r| r.0));
				if *self.under.borrow() != under {
					*self.under.borrow_mut() = under;
					self.place_marks();
				}
			}
			None => {}
		}
	}

	/// The relation drawn at widget point `at`: its name and whether it shows.
	fn relation_at(&self, at: (f64, f64)) -> Option<(String, bool)> {
		let vp = self.viewport();
		let relations = self.relations.borrow();
		let r = relations.iter().find(|r| r.near(&vp, at, 6.0 * HANDHELD))?;
		Some((r.name.clone(), r.visible))
	}

	/// A click with a zoom tool at widget point `at`.
	fn click(&self, tool: Tool, at: (f64, f64)) {
		let vp = self.viewport();
		let point = vp.from_px(at.0, at.1);
		match tool {
			Tool::Zoom(factor) => {
				self.set_tool(Tool::Pointer);
				self.zoom(self.window.get().zoom(factor, point));
			}
			Tool::Box(None) => {
				self.pointer.set(Some(at));
				self.tool.set(Tool::Box(Some(at)));
			}
			Tool::Box(Some(first)) => {
				self.set_tool(Tool::Pointer);
				if let Some(w) = Window::boxed(vp.from_px(first.0, first.1), point) {
					self.zoom(w);
				}
			}
			Tool::Analyze { kind, graphs, lower } => self.analyze_click(kind, graphs, lower, at),
			Tool::Conic(part) => self.conic_click(part, at),
			Tool::HideShow => {
				let Some((name, visible)) = self.any_graph_at(at.0, at.1).or_else(|| self.relation_at(at)) else {
					return;
				};
				let Some(tab) = self.tab.upgrade() else {
					return;
				};
				if self.conditions_of(&name).is_some_and(|(_, c)| !c.show_when.is_empty()) {
					let v = self.clone();
					super::conditions::offer(&tab, move || v.ask_conditions(&name));
					return;
				}
				let edit = Edit::Graphs {
					pane: self.pane,
					edit: GraphsEdit::SetVisible {
						name,
						visible: !visible,
					},
				};
				if tab.apply_from(edit, Some(self.pane)) {
					self.reload();
				}
			}
			Tool::Attributes => {
				if let Some((name, _)) = self.any_graph_at(at.0, at.1).or_else(|| self.relation_at(at)) {
					self.ask_attributes(name);
				}
			}
			Tool::Conditions => {
				if let Some((name, _)) = self.any_graph_at(at.0, at.1).or_else(|| self.relation_at(at)) {
					self.ask_conditions(&name);
				}
			}
			Tool::Pointer | Tool::Image => {}
		}
	}

	/// The object of graph `name` and its conditions.
	fn conditions_of(&self, name: &str) -> Option<(u32, Conditions)> {
		let tab = self.tab.upgrade()?;
		let doc = tab.doc.borrow();
		Graphs::conditions(&doc.pane(self.pane).ok()?, name)
	}

	/// Set Conditions of graph `name`.
	pub(super) fn ask_conditions(&self, name: &str) {
		if let Some(((id, now), tab)) = self.conditions_of(name).zip(self.tab.upgrade()) {
			let v = self.clone();
			super::conditions::edit(&tab, self.pane, id, &now, move || v.reload());
		}
	}

	/// The dialog for the attributes of graph `name`.
	fn ask_attributes(&self, name: String) {
		let Some(tab) = self.tab.upgrade() else { return };
		let now = tab.doc.borrow().pane(self.pane).ok().and_then(|p| {
			let id = nspire_doc::apps::graph_named(&p, &name)?;
			nspire_doc::apps::attributes(&p, id)
		});
		if let Some((now, w)) = now.zip(tab.window()) {
			let (view, graph) = (self.clone(), name.clone());
			super::graphwindow::attributes(w.win.upcast_ref(), &name, now, move |(values, points)| {
				view.set_attributes(graph.clone(), values, points);
			});
		}
	}

	/// Call `f` after each reload of the page.
	pub fn connect_reload(&self, f: impl Fn() + 'static) {
		*self.on_reload.borrow_mut() = Some(Box::new(f));
	}

	/// Back to the pointer.
	pub fn end_tool(&self) {
		self.set_tool(Tool::Pointer);
	}

	/// The geometry on the page.
	pub fn figure(&self) -> Option<GeometryView> {
		self.figure.borrow().clone()
	}

	/// Put the geometry over the drawing, under the entry line.
	fn add_figure(&self, tab: &DocTab) {
		let weak = Rc::downgrade(&self.0);
		let host = move || weak.upgrade().map(|v| (v.window.get(), v.tool.get() == Tool::Pointer));
		let figure = GeometryView::over(tab, self.pane, &self.area, Box::new(host));
		self.root.add_overlay(&figure.root);
		figure.root.insert_after(&self.root, Some(&self.marks));
		let weak = Rc::downgrade(&self.0);
		figure.connect_function(move |body| {
			if let Some(v) = weak.upgrade() {
				GraphsView(v).define_function(body);
			}
		});
		*self.figure.borrow_mut() = Some(figure);
	}

	fn set_tool(&self, tool: Tool) {
		self.pictures.unpick();
		self.set_picked(None);
		self.end_path();
		// The figure's objects are hidden, shown and styled by the same tools.
		if let Some(f) = self.figure() {
			f.set_tool(match tool {
				Tool::HideShow => geometry::Tool::HideShow,
				Tool::Attributes => geometry::Tool::Attributes,
				Tool::Conditions => geometry::Tool::Conditions,
				_ => geometry::Tool::Pointer,
			});
		}
		self.tool.set(tool);
		self.pointer.set(None);
		self.hover.set(None);
		self.graph_tip.set_visible(false);
		self.search.set(self.search.get() + 1);
		self.ask.set_label(tool.prompt().unwrap_or_default());
		self.ask.set_visible(tool.prompt().is_some());
		self.area
			.set_cursor_from_name(Some(if tool == Tool::Pointer { "default" } else { "crosshair" }));
		self.place_marks();
		self.area.queue_draw();
	}

	/// Zoom – Fit: y over what the shown functions take in the x range, one value per column.
	fn fit(&self) -> Window {
		let w = self.window.get();
		let columns = self.area.width().max(2);
		let curves = self.curves.borrow();
		let shown: Vec<_> = curves
			.iter()
			.filter(|c| c.visible)
			.filter_map(|c| c.compiled.clone())
			.collect();
		w.fit((0..=columns).flat_map(|i| {
			let x = w.xmin + (w.xmax - w.xmin) * f64::from(i) / f64::from(columns);
			shown.iter().map(move |f| f.eval(x))
		}))
	}

	/// Fill the entry line with the current function, or an empty one with the next free name. `keep`: a redraw
	/// (theme, variables, window) leaves what is typed for the same function alone.
	fn show_current(&self, keep: bool) {
		let before = self.fields();
		self.show_kind(keep);
		let now = self.fields();
		if !keep || now != before {
			self.filled.replace(now);
		}
	}

	fn show_kind(&self, keep: bool) {
		let template = self.kind.get() == EntryKind::Template;
		self.entry.set_visible(!template);
		self.template.root.set_visible(template);
		if !self.is_diffeq() {
			self.hide_diffeq_entry();
		}
		match self.kind.get() {
			EntryKind::Function => {}
			EntryKind::Scatter => return self.show_scatter_entry(keep),
			EntryKind::Relation => return self.show_relation_entry(keep),
			EntryKind::Sequence => return self.show_sequence_entry(keep),
			EntryKind::Custom => return self.show_custom_entry(keep),
			EntryKind::Template => return self.show_template_entry(keep),
			EntryKind::DiffEq => return self.show_diffeq_entry(keep),
			_ => return self.show_curve_entry(keep),
		}
		self.row2.set_visible(false);
		self.range_row.set_visible(false);
		let mut name = format!("f{}", self.slot.get());
		let curves = self.curves.borrow();
		let on_page = |n: &str| curves.iter().any(|c| c.name.eq_ignore_ascii_case(n));
		let mut known = self.variable(&name);
		let shown = keep && self.prompt.label() == format!("{name}(x)=");
		if shown && self.fresh.get() && !on_page(&name) && known.is_some() {
			// The Calculator beside the page took the name: the line takes the next one, and keeps its text.
			self.slot.set(self.free_slot(&["f"]));
			name = format!("f{}", self.slot.get());
			known = self.variable(&name);
			self.prompt.set_label(&format!("{name}(x)="));
		}
		self.fresh.set(!on_page(&name) && known.is_none());
		let (text, visible, defined) = match curves.iter().find(|c| c.name.eq_ignore_ascii_case(&name)) {
			Some(c) => (nspire_math::to_linear(&c.body), c.visible, true),
			// One of another page or of the Calculator: Enter draws it here too.
			None => (known.filter(is_of_x).map(|v| v.value).unwrap_or_default(), false, false),
		};
		drop(curves);
		let prompt = format!("{name}(x)=");
		if !shown {
			self.prompt.set_label(&prompt);
			self.entry.set_text(&text);
		}
		self.check.set_sensitive(defined);
		if self.check.is_active() != visible {
			self.check.set_active(visible);
		}
	}

	/// The parametric or polar graph of the entry line's slot (`x3`, `r3`), an index into `params`.
	fn slot_curve(&self) -> Option<usize> {
		let polar = self.kind.get() == EntryKind::Polar;
		let name = format!("{}{}", if polar { "r" } else { "x" }, self.slot.get());
		self.params
			.borrow()
			.iter()
			.position(|c| (c.names.len() == 1) == polar && c.names[0].eq_ignore_ascii_case(&name))
	}

	/// A parametric or polar graph in the entry line: `x3(t)=` over `y3(t)=`, or `r3(θ)=`, then its range.
	fn show_curve_entry(&self, keep: bool) {
		let polar = self.kind.get() == EntryKind::Polar;
		let slot = self.slot.get();
		let (var, step) = if polar { ("θ", "θstep=") } else { ("t", "tstep=") };
		let prompt = if polar {
			format!("r{slot}(θ)=")
		} else {
			format!("x{slot}(t)=")
		};
		let current = self.slot_curve();
		let (bodies, visible, range) = match current.and_then(|i| {
			self.params.borrow().get(i).map(|c| {
				let bodies: Vec<String> = c.bodies.iter().map(nspire_math::to_linear).collect();
				(bodies, c.visible, c.range)
			})
		}) {
			Some(found) => found,
			None => (Vec::new(), false, default_range(self.angle())),
		};
		if !(keep && self.prompt.label() == prompt) {
			self.prompt.set_label(&prompt);
			self.entry.set_text(bodies.first().map_or("", String::as_str));
			self.entry2.set_text(bodies.get(1).map_or("", String::as_str));
			self.show_range(range);
		}
		self.prompt2.set_label(&format!("y{slot}(t)="));
		self.range_marks[0].set_label(&format!("≤{var}≤"));
		self.range_marks[1].set_label(step);
		self.row2.set_visible(!polar);
		self.range_row.set_visible(true);
		self.check.set_sensitive(current.is_some());
		if self.check.is_active() != visible {
			self.check.set_active(visible);
		}
	}

	/// A scatter plot in the entry line: `s3`, its x list after `x←` and its y list after `y←` (TI 6.3).
	fn show_scatter_entry(&self, keep: bool) {
		let name = format!("s{}", self.slot.get());
		let found = self
			.scatters
			.borrow()
			.iter()
			.find(|s| s.name.eq_ignore_ascii_case(&name))
			.map(|s| (s.x.clone(), s.y.clone(), s.visible));
		let prompt = format!("{name}  x←");
		if !(keep && self.prompt.label() == prompt) {
			self.prompt.set_label(&prompt);
			let (x, y) = found.as_ref().map_or(("", ""), |f| (f.0.as_str(), f.1.as_str()));
			self.entry.set_text(x);
			self.entry2.set_text(y);
		}
		self.prompt2.set_label("y←");
		self.row2.set_visible(true);
		self.range_row.set_visible(false);
		self.check.set_sensitive(found.is_some());
		let visible = found.is_some_and(|f| f.2);
		if self.check.is_active() != visible {
			self.check.set_active(visible);
		}
	}

	/// A relation in the entry line: `rel3(x,y)` and its text (TI puts the text on a second row; s8, J).
	fn show_relation_entry(&self, keep: bool) {
		let name = format!("rel{}", self.slot.get());
		let found = self
			.relations
			.borrow()
			.iter()
			.find(|r| r.name.eq_ignore_ascii_case(&name))
			.map(|r| (r.text.clone(), r.visible));
		let prompt = format!("{name}(x,y):");
		if !(keep && self.prompt.label() == prompt) {
			self.prompt.set_label(&prompt);
			self.entry.set_text(found.as_ref().map_or("", |f| f.0.as_str()));
		}
		self.row2.set_visible(false);
		self.range_row.set_visible(false);
		self.check.set_sensitive(found.is_some());
		let visible = found.is_some_and(|f| f.1);
		if self.check.is_active() != visible {
			self.check.set_active(visible);
		}
	}

	/// Enter on a relation entry: define it, then hide the line. Anything but a relation in x and y gets TI's
	/// `Invalid Input`.
	fn enter_relation(&self, text: &str) {
		let name = format!("rel{}", self.slot.get());
		let relation = match nspire_math::parse(text) {
			Ok(r) if nspire_doc::apps::is_relation(&r, &self.variables()) => r,
			_ => return self.refuse("Invalid Input".into()),
		};
		self.define(GraphsEdit::SetRelation {
			name: Some(name),
			relation,
		});
	}

	/// The problem's variable `name`.
	fn variable(&self, name: &str) -> Option<nspire_doc::sym::Variable> {
		let tab = self.tab.upgrade()?;
		let doc = tab.doc.borrow();
		doc.problem(self.pane.problem).ok()?.variable(name)
	}

	/// The problem's variables.
	fn variables(&self) -> Vec<nspire_doc::sym::Variable> {
		let Some(tab) = self.tab.upgrade() else {
			return Vec::new();
		};
		let doc = tab.doc.borrow();
		doc.problem(self.pane.problem)
			.map(|p| p.variables())
			.unwrap_or_default()
	}

	/// A graph of the entry line as one undo step with the line hidden, as TI's Enter does.
	fn define(&self, edit: GraphsEdit) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let edit = Edit::Graphs { pane: self.pane, edit };
		let hide = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetEntryLine(false),
		};
		let typed = match self.kind.get() {
			EntryKind::Parametric => vec![self.entry.text(), self.entry2.text()],
			EntryKind::Polar => vec![self.entry.text()],
			_ => Vec::new(),
		};
		if tab.transaction(edit.label(), vec![edit, hide], Some(self.pane), true) {
			self.kind.set(EntryKind::Function);
			self.reload();
			self.show_entry(false, true);
			self.sliders.offer(&typed, &["t", "\u{3b8}"]);
		}
	}

	/// What the entry line cannot take, in a dialog; the line stays for a correction.
	fn refuse(&self, message: String) {
		if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
			super::dialogs::show_error(w.win.upcast_ref(), message);
		}
	}

	/// Enter on a scatter plot entry: plot the two lists, then hide the line. TI takes lists by name; anything else
	/// gets its `Invalid input.`
	fn enter_scatter(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let lists: Vec<String> = tab
			.doc
			.borrow()
			.problems()
			.nth(self.pane.problem)
			.map(|p| p.variables())
			.unwrap_or_default()
			.into_iter()
			.filter(|v| v.kind == nspire_doc::sym::VarKind::List)
			.map(|v| v.name)
			.collect();
		let list = |text: String| {
			lists
				.iter()
				.find(|n| nspire_doc::sym::same_name(n, text.trim()))
				.cloned()
		};
		let (Some(x), Some(y)) = (list(self.entry.text()), list(self.entry2.text())) else {
			return self.refuse("Invalid input.".into());
		};
		self.define(GraphsEdit::SetScatter {
			name: format!("s{}", self.slot.get()),
			x,
			y,
		});
	}

	/// Zoom – Data: the window around the shown scatter plots' dots.
	fn data_window(&self) -> Option<Window> {
		data_window(
			self.scatters
				.borrow()
				.iter()
				.filter(|s| s.visible)
				.flat_map(|s| s.points.iter().copied()),
		)
	}

	/// For tests: whether scatter plot `name` is drawn, and its dots.
	pub fn scatter_dots(&self, name: &str) -> Option<(bool, Vec<(f64, f64)>)> {
		self.scatters
			.borrow()
			.iter()
			.find(|s| s.name == name)
			.map(|s| (s.visible, s.points.clone()))
	}

	/// For tests: the text of scatter plot `name`'s label while it shows.
	pub fn scatter_label(&self, name: &str) -> Option<String> {
		let scatters = self.scatters.borrow();
		let (_, l) = scatters.iter().find(|s| s.name == name)?.label.as_ref()?;
		l.is_visible().then(|| l.text().to_string())
	}

	/// The angle the page's graphs take.
	fn angle(&self) -> AngleMode {
		self.tab
			.upgrade()
			.map_or(AngleMode::Radian, |t| graph_settings(&t.doc.borrow()).angle)
	}

	/// Fill the range fields with two decimals, as TI shows them (`6.28`, `0.13`), and keep the exact values.
	fn show_range(&self, range: [f64; 3]) {
		self.range.set(range);
		for (f, v) in self.range_fields.iter().zip(range) {
			f.set_text(&nspire_plot::end_label(v));
		}
	}

	/// The range as typed; a field left as shown keeps its exact value.
	fn typed_range(&self) -> Option<[f64; 3]> {
		let exact = self.range.get();
		let mut out = [0.0; 3];
		for ((f, v), o) in self.range_fields.iter().zip(exact).zip(&mut out) {
			let text = f.text();
			*o = if text == nspire_plot::end_label(v) {
				v
			} else {
				number(&text.replace('\u{2212}', "-"))?
			};
		}
		Some(out)
	}

	/// The first slot that is free for `prefixes` (`f`, `x` and `y`, `r`) among the problem's variables and the
	/// page's graphs.
	fn free_slot(&self, prefixes: &[&str]) -> u32 {
		let names = self.tab.upgrade().and_then(|tab| {
			let doc = tab.doc.borrow();
			let variables: Vec<String> = doc
				.problems()
				.nth(self.pane.problem)
				.map(|p| p.variables().into_iter().map(|v| v.name).collect())
				.unwrap_or_default();
			match doc.pane(self.pane).and_then(|p| p.app()) {
				Ok(App::Graphs(g)) => curve_names(&variables, &g, prefixes, None),
				_ => None,
			}
		});
		names
			.and_then(|n| n.first().and_then(|n| n[1..].parse().ok()))
			.unwrap_or(1)
	}

	/// Graph Entry/Edit ▸ Parametric or Polar: the entry line with a new graph of that kind.
	fn start_curve(&self, kind: EntryKind) {
		let slot = match kind {
			EntryKind::Scatter => {
				let used = |n: u32| {
					let name = format!("s{n}");
					self.scatters
						.borrow()
						.iter()
						.any(|s| s.name.eq_ignore_ascii_case(&name))
				};
				(1..=SLOTS).find(|&n| !used(n)).unwrap_or(SLOTS)
			}
			EntryKind::Relation => {
				let used = |n: u32| {
					let name = format!("rel{n}");
					self.relations
						.borrow()
						.iter()
						.any(|r| r.name.eq_ignore_ascii_case(&name))
				};
				(1..=SLOTS).find(|&n| !used(n)).unwrap_or(SLOTS)
			}
			EntryKind::Sequence => self.free_sequence_slot(false),
			EntryKind::Custom => self.free_sequence_slot(true),
			EntryKind::Template => self.free_template_slot(),
			EntryKind::DiffEq => self.free_equation_slot(),
			EntryKind::Polar => self.free_slot(&["r"]),
			_ => self.free_slot(&["x", "y"]),
		};
		self.open_entry(kind, slot);
	}

	/// The entry line at graph `slot` of `kind`.
	fn open_entry(&self, kind: EntryKind, slot: u32) {
		self.end_trace();
		self.set_tool(Tool::Pointer);
		self.kind.set(kind);
		self.slot.set(slot);
		self.show_current(false);
		self.entry_box.set_visible(true);
		if let Some(tab) = self.tab.upgrade() {
			tab.keep_shown(self.pane, Some(true));
		}
		self.focus_entry();
	}

	fn focus_entry(&self) {
		if self.kind.get() == EntryKind::Template {
			self.focus_template();
		} else {
			self.entry.grab_focus();
		}
	}

	/// Enter on a parametric or polar entry: add the graph, then hide the line.
	fn enter_curve(&self) {
		if self.kind.get() == EntryKind::Scatter {
			return self.enter_scatter();
		}
		let parse = |t: &str| nspire_math::parse(t).map_err(|e| format!("Syntax error: {e}"));
		let range = self.typed_range().ok_or_else(|| "Invalid value(s).".to_owned());
		let name = self
			.slot_curve()
			.and_then(|i| self.params.borrow().get(i).map(|c| c.names[0].clone()));
		let edit = range.and_then(|range| match (self.kind.get(), name) {
			(EntryKind::Parametric, Some(name)) => Ok(GraphsEdit::SetCurve {
				name,
				exprs: vec![parse(&self.entry.text())?, parse(&self.entry2.text())?],
				range,
			}),
			(EntryKind::Parametric, None) => Ok(GraphsEdit::AddParametric {
				x: parse(&self.entry.text())?,
				y: parse(&self.entry2.text())?,
				range,
				slot: Some(self.slot.get()),
			}),
			(_, Some(name)) => Ok(GraphsEdit::SetCurve {
				name,
				exprs: vec![parse(&self.entry.text())?],
				range,
			}),
			(_, None) => Ok(GraphsEdit::AddPolar {
				r: parse(&self.entry.text())?,
				range,
				slot: Some(self.slot.get()),
			}),
		});
		match edit {
			Ok(edit) => self.define(edit),
			Err(message) => self.refuse(message),
		}
	}

	/// Trace Step in x; `None` is Automatic.
	pub fn trace_step(&self) -> Option<f64> {
		self.trace_step.get().value()
	}

	/// Set Trace Step (`None`: Automatic) as one undo step.
	pub fn set_trace_step(&self, step: Option<f64>) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let step = step.map_or(TraceStep::Automatic, TraceStep::Fixed);
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetTraceStep(step),
		};
		if tab.apply_from(edit, Some(self.pane)) {
			self.trace_step.set(step);
		}
	}

	/// A zoom: the window, and the step Zoom – Decimal replaced back, as one undo step.
	// shortcut: TI was seen bringing the step back after Zoom – Standard only; the other zooms are assumed alike.
	fn zoom(&self, w: Window) {
		self.zoom_with(w, None);
	}

	fn zoom_with(&self, w: Window, more: Option<GraphsEdit>) {
		let step =
			(self.trace_step.get() == TraceStep::Decimal).then(|| GraphsEdit::SetTraceStep(self.before_decimal.take()));
		self.set_window_and(w, &more.into_iter().chain(step).collect::<Vec<_>>());
	}

	/// A zoom item with a window of its own. Zoom – User goes back to the window before it.
	fn preset(&self, w: Window) {
		self.keep_user_window();
		// TI's Standard takes the scales back to Auto.
		let auto = [None, None];
		self.zoom_with(w, (self.scales() != auto).then_some(GraphsEdit::SetScales(auto)));
		self.preset.set(Some(self.window.get()));
	}

	fn keep_user_window(&self) {
		let now = self.window.get();
		if self.preset.get() != Some(now) {
			self.user_window.set(Some(now));
		}
	}

	/// Set a graph's attributes as one undo step.
	pub fn set_attributes(&self, name: String, values: Vec<(&'static str, usize)>, points: Option<(f64, u32)>) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetAttributes { name, values, points },
		};
		if tab.apply_from(edit, Some(self.pane)) {
			self.reload();
		}
	}

	/// For tests: whether a tool (Hide/Show, Attributes, a zoom or an Analyze item) is on.
	pub fn tool_on(&self) -> bool {
		self.tool.get() != Tool::Pointer
	}

	/// For tests: the parametric and polar graphs that are compiled, by their first name.
	pub fn curve_names(&self) -> Vec<String> {
		self.params
			.borrow()
			.iter()
			.filter(|c| c.compiled.iter().all(Option::is_some))
			.filter_map(|c| c.names.first().cloned())
			.collect()
	}

	/// Ctrl+G: show the entry line with a new function, or hide it.
	pub fn show_entry(&self, shown: bool, focus: bool) {
		if shown {
			self.kind.set(EntryKind::Function);
			self.slot.set(self.free_slot(&["f"]));
			self.show_current(false);
		}
		self.entry_box.set_visible(shown);
		if let Some(tab) = self.tab.upgrade() {
			tab.keep_shown(self.pane, Some(shown));
		}
		if focus {
			if shown {
				self.entry.grab_focus();
			} else {
				self.area.grab_focus();
			}
		}
	}

	/// Before a save or a page change: store whether the entry line shows (`ToolGrapher/vis`). TI's Ctrl+G is no
	/// undo step and does not mark the document changed; the save writes it.
	pub fn flush(&self) {
		self.sliders.flush();
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if let Some(f) = self.figure() {
			f.flush();
		}
		let stored = match tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => g.entry_line,
			_ => return,
		};
		let shown = self.entry_shown();
		if stored != shown && !tab.doc.borrow_mut().set_entry_line_unrecorded(self.pane, shown) {
			let edit = Edit::Graphs {
				pane: self.pane,
				edit: GraphsEdit::SetEntryLine(shown),
			};
			tab.apply_from(edit, Some(self.pane));
		}
	}

	/// What Enter has not taken yet.
	fn typed(&self) -> Option<Typed> {
		if !self.entry_shown() {
			return None;
		}
		let kind = self.kind.get();
		let fields = self.fields();
		let draft = self.typed_draft();
		let filled = self.filled.borrow();
		let typed = |(i, text): (usize, &String)| !text.trim().is_empty() && filled.get(i) != Some(text);
		if draft.is_none() && (self.is_diffeq() || !fields.iter().enumerate().any(typed)) {
			return None;
		}
		let there = match kind {
			EntryKind::Function => !self.fresh.get(),
			// Its box shows or hides a graph that is there.
			_ => self.check.get_sensitive(),
		};
		Some(Typed {
			kind,
			slot: there.then(|| self.slot.get()),
			equation: self.template.equation.get(),
			fields,
			draft,
		})
	}

	/// Keep what is typed for the view that shows this page next.
	pub fn keep_line(&self) {
		let (Some(tab), Some(number)) = (self.tab.upgrade(), self.number) else {
			return;
		};
		let mut texts = tab.entry_texts.borrow_mut();
		match self.typed() {
			Some(typed) => texts.insert(number, typed),
			None => texts.remove(&number),
		};
	}

	/// Whether the entry line shows.
	pub fn entry_shown(&self) -> bool {
		self.entry_box.is_visible()
	}

	/// Give the keyboard to the page: the entry line when it shows.
	pub fn focus(&self) {
		if self.entry_shown() {
			self.focus_entry();
		} else {
			self.area.grab_focus();
		}
	}

	fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		use gdk::Key;
		if self.entry.composes() {
			return glib::Propagation::Proceed;
		}
		let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
		match key {
			// Shortcuts with Ctrl or Alt (Ctrl+Z, Ctrl+1) pass through a trace.
			_ if !self.entry_shown()
				&& !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK)
				&& (self.path_key(key)
					|| self.picture_key(key)
					|| self.pointer_key(key, state)
					|| self.conic_key(key)
					|| self.bound_key(key)
					|| self.trace_key(key)) => {}
			Key::Menu if self.area.has_focus() => self.context_at_pointer(),
			Key::F10 if self.area.has_focus() && state.contains(gdk::ModifierType::SHIFT_MASK) => {
				self.context_at_pointer();
			}
			_ if self.area.has_focus()
				&& !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK)
				&& self.picked_key(key) => {}
			Key::g | Key::G if ctrl => self.show_entry(!self.entry_shown(), true),
			Key::t | Key::T if ctrl => self.toggle_table(),
			Key::Escape if self.tool.get() != Tool::Pointer => self.set_tool(Tool::Pointer),
			// Backspace in an empty function entry starts an inequality.
			Key::BackSpace
				if self.entry_shown()
					&& self.kind.get() == EntryKind::Function
					&& self.entry.is_editable()
					&& self.entry.text().is_empty() =>
			{
				self.start_curve(EntryKind::Relation);
				self.entry.set_text("y<");
			}
			Key::Up | Key::KP_Up if self.entry_shown() && !self.entry.move_vertically(true) => self.step(-1),
			// A parametric entry's Down goes to its y row first.
			Key::Down | Key::KP_Down if self.entry_shown() && !self.entry.move_vertically(false) => {
				if self.has_second_row() {
					self.entry2.grab_focus();
				} else {
					self.step(1);
				}
			}
			_ => return glib::Propagation::Proceed,
		}
		glib::Propagation::Stop
	}

	/// Up / Down in the entry line: the previous or next slot of the same type, defined or not, f99 after f1.
	fn step(&self, delta: isize) {
		let slots = if self.is_diffeq() {
			self.keep_draft();
			MAX_EQUATIONS as u32
		} else {
			SLOTS
		};
		for _ in 0..slots {
			let slot = (i64::from(self.slot.get()) - 1 + delta as i64).rem_euclid(i64::from(slots)) + 1;
			self.slot.set(slot as u32);
			// A name that holds a number, a program or `f1(t)` is no graph's.
			let other = |v: nspire_doc::sym::Variable| !is_of_x(&v);
			if self.kind.get() != EntryKind::Function || !self.variable(&format!("f{slot}")).is_some_and(other) {
				break;
			}
		}
		self.show_current(false);
		self.focus_entry();
	}

	/// Enter: define the function in the entry line, then hide the line.
	fn enter(&self, text: &str) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if text.trim().is_empty() {
			return;
		}
		match self.kind.get() {
			EntryKind::Function => self.show_current(true),
			EntryKind::Relation => return self.enter_relation(text),
			EntryKind::Custom if self.entry2.text().trim().is_empty() => {
				self.entry2.grab_focus();
				return;
			}
			EntryKind::Sequence | EntryKind::Custom => return self.enter_sequence(),
			EntryKind::DiffEq => return self.enter_diffeq(),
			// Its fields have their own Enter.
			EntryKind::Template => return,
			EntryKind::Parametric | EntryKind::Scatter if self.entry2.text().trim().is_empty() => {
				self.entry2.grab_focus();
				return;
			}
			_ => return self.enter_curve(),
		}
		let name = self.prompt.label().trim_end_matches("(x)=").to_owned();
		let expr = match nspire_math::parse(text) {
			Ok(e) => e,
			Err(e) => {
				if let Some(w) = tab.window() {
					super::dialogs::show_error(w.win.upcast_ref(), format!("Syntax error: {e}"));
				}
				return;
			}
		};
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetFunction { name, expr },
		};
		let hide = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetEntryLine(false),
		};
		if tab.transaction(edit.label(), vec![edit, hide], Some(self.pane), true) {
			self.reload();
			self.show_entry(false, true);
			self.sliders.offer(&[text], &["x"]);
		}
	}

	/// The next function that neither the page nor the problem has becomes `body`.
	fn define_function(&self, body: &str) {
		let (Some(tab), Ok(expr)) = (self.tab.upgrade(), nspire_math::parse(body)) else {
			return;
		};
		let name = format!("f{}", self.free_slot(&["f"]));
		// With every slot in use the first one comes back.
		if self.variable(&name).is_some() {
			return;
		}
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetFunction { name, expr },
		};
		if tab.transaction(edit.label(), vec![edit], Some(self.pane), true) {
			self.reload();
			// An open entry line goes on to the next free name.
			if self.entry_shown() {
				self.show_entry(true, false);
			}
		}
	}

	/// The box beside the name: show or hide the function in the entry line.
	fn set_visible(&self, visible: bool) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if self.is_diffeq() {
			if let Some(edit) = self.set_equation_visible(visible)
				&& tab.apply_from(Edit::Graphs { pane: self.pane, edit }, Some(self.pane))
			{
				self.reload();
			}
			return;
		}
		let name = match self.kind.get() {
			EntryKind::Function => {
				let name = format!("f{}", self.slot.get());
				self.curves
					.borrow()
					.iter()
					.find(|c| c.name.eq_ignore_ascii_case(&name) && c.visible != visible)
					.map(|c| c.name.clone())
			}
			EntryKind::Scatter => {
				let name = format!("s{}", self.slot.get());
				self.scatters
					.borrow()
					.iter()
					.find(|s| s.name.eq_ignore_ascii_case(&name) && s.visible != visible)
					.map(|s| s.name.clone())
			}
			kind @ (EntryKind::Relation | EntryKind::Template) => {
				let prefix = if kind == EntryKind::Relation { "rel" } else { "e" };
				let name = format!("{prefix}{}", self.slot.get());
				self.relations
					.borrow()
					.iter()
					.find(|r| r.name.eq_ignore_ascii_case(&name) && r.visible != visible)
					.map(|r| r.name.clone())
			}
			kind @ (EntryKind::Sequence | EntryKind::Custom) => {
				let letter = if kind == EntryKind::Custom { 'p' } else { 'u' };
				let name = format!("{letter}{}", self.slot.get());
				self.sequences
					.borrow()
					.iter()
					.find(|s| s.name.eq_ignore_ascii_case(&name) && s.visible != visible)
					.map(|s| s.name.clone())
			}
			_ => self.slot_curve().and_then(|i| {
				let params = self.params.borrow();
				params
					.get(i)
					.filter(|c| c.visible != visible)
					.map(|c| c.names[0].clone())
			}),
		};
		let Some(name) = name else {
			return;
		};
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetVisible { name, visible },
		};
		if tab.apply_from(edit, Some(self.pane)) {
			self.reload();
		}
	}

	/// A `win.graphs-menu` command; whether it is one of the graphs' own, not the geometry's.
	pub fn menu(&self, command: &str) -> bool {
		let figure = self.figure();
		if let Some(f) = &figure {
			f.set_tool(geometry::Tool::Pointer);
		}
		match command {
			"entry-line" => self.show_entry(!self.entry_shown(), true),
			"function" => self.show_entry(true, true),
			"insert-slider" => self.sliders.insert(),
			"attributes" => {
				self.show_entry(false, true);
				self.set_tool(Tool::Attributes);
			}
			"set-conditions" => {
				self.show_entry(false, true);
				self.set_tool(Tool::Conditions);
			}
			"hide-show" => {
				self.show_entry(false, true);
				self.set_tool(if self.tool.get() == Tool::HideShow {
					Tool::Pointer
				} else {
					Tool::HideShow
				});
			}
			"hide-axes" => self.set_view(GraphsEdit::SetAxes(!self.view.get().0)),
			"hide-end-values" => self.set_view(GraphsEdit::SetEndValues(!self.view.get().1)),
			"grid-none" => self.set_view(GraphsEdit::SetGrid(0)),
			"grid-dots" => self.set_view(GraphsEdit::SetGrid(1)),
			"grid-lines" => self.set_view(GraphsEdit::SetGrid(2)),
			"delete-all" => self.delete_all(),
			"picked-attributes" => self.picked_attributes(),
			"picked-hide" => self.picked_hide(),
			"picked-delete" => self.delete_picked(),
			"picked-conditions" => self.picked_conditions(),
			"picked-edit" => self.picked_edit(),
			"picked-pin" => {
				if let Some(name) = self.picked_graph() {
					self.toggle_pin(Some(name));
				}
			}
			"pin" => self.toggle_pin(None),
			"split-table" if self.table_pane().is_none() => self.toggle_table(),
			"remove-table" if self.table_pane().is_some() => self.toggle_table(),
			"parametric" => self.start_curve(EntryKind::Parametric),
			"polar" => self.start_curve(EntryKind::Polar),
			"scatter-plot" => self.start_curve(EntryKind::Scatter),
			"relation" => self.start_curve(EntryKind::Relation),
			"sequence" => self.start_curve(EntryKind::Sequence),
			"sequence-custom" => self.start_curve(EntryKind::Custom),
			"diff-eq" => self.start_curve(EntryKind::DiffEq),
			"zoom-data" => {
				if let Some(w) = self.data_window() {
					self.preset(w);
				}
			}
			"trace-step" => {
				if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
					super::graphwindow::trace_step(self, w.win.upcast_ref());
				}
			}
			"window-settings" => {
				if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
					super::graphwindow::show(self, w.win.upcast_ref());
				}
			}
			"zoom-box" => self.set_tool(Tool::Box(None)),
			"zoom-in" => self.set_tool(Tool::Zoom(0.5)),
			"zoom-out" => self.set_tool(Tool::Zoom(2.0)),
			"zoom-standard" => self.preset(Window::STANDARD),
			"zoom-quadrant-1" => self.preset(Window::QUADRANT_1),
			"zoom-trig" => self.preset(Window::trig(self.aspect())),
			"zoom-fit" => self.preset(self.fit()),
			"zoom-square" => self.preset(self.window.get().square(self.aspect())),
			"zoom-user" => {
				if let Some(w) = self
					.user_window
					.get()
					.filter(|_| self.preset.get() == Some(self.window.get()))
				{
					self.zoom(w);
				}
			}
			// TI's Zoom – Decimal sets Trace Step to 0.1 too (z-decimal, d-dec).
			"zoom-decimal" => {
				if self.trace_step.get() != TraceStep::Decimal {
					self.before_decimal.set(self.trace_step.get());
				}
				// TI counts a pixel more while the entry line shows.
				let w = if self.entry_shown() {
					Window {
						xmin: -32.0,
						xmax: 32.0,
						..Window::DECIMAL
					}
				} else {
					Window::DECIMAL
				};
				self.keep_user_window();
				self.set_window_and(w, &[GraphsEdit::SetTraceStep(TraceStep::Decimal)]);
				self.preset.set(Some(self.window.get()));
			}
			"graph-trace" => self.start_trace(false),
			"trace-all" => self.start_trace(true),
			"analyze-zero" => self.start_analyze(Analysis::Point(Interest::Zero)),
			"analyze-minimum" => self.start_analyze(Analysis::Point(Interest::Minimum)),
			"analyze-maximum" => self.start_analyze(Analysis::Point(Interest::Maximum)),
			"analyze-intersection" => self.start_analyze(Analysis::Point(Interest::Intersection)),
			"analyze-inflection" => self.start_analyze(Analysis::Point(Interest::Inflection)),
			"analyze-dydx" => self.start_analyze(Analysis::Slope),
			"analyze-integral" => self.start_analyze(Analysis::Integral),
			"analyze-bounded-area" => self.start_analyze(Analysis::Area),
			"conic-center" => self.start_conic(ConicPart::Center),
			"conic-vertices" => self.start_conic(ConicPart::Vertices),
			"conic-foci" => self.start_conic(ConicPart::Foci),
			"conic-axes" => self.start_conic(ConicPart::Axes),
			"conic-directrix" => self.start_conic(ConicPart::Directrix),
			"conic-asymptotes" => self.start_conic(ConicPart::Asymptotes),
			"conic-radius" => self.start_conic(ConicPart::Radius),
			"conic-eccentricity" => self.start_conic(ConicPart::Eccentricity),
			"conic-latus-rectum" => self.start_conic(ConicPart::LatusRectum),
			"path-function" => self.start_path(pathplot::PathKind::Function),
			"path-parametric" => self.start_path(pathplot::PathKind::Parametric),
			"path-polar" => self.start_path(pathplot::PathKind::Polar),
			"path-setup" => {
				if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
					self.ask_path_setup(w.win.upcast_ref());
				}
			}
			"select-image" => {
				self.show_entry(false, true);
				self.set_tool(Tool::Image);
			}
			"select-grid" => {
				self.show_entry(false, true);
				self.set_tool(Tool::Pointer);
				self.set_picked(Some(pick::Picked::Grid));
				self.area.grab_focus();
			}
			"settings" => {
				if let Some(tab) = self.tab.upgrade() {
					super::docsettings::show_graphs(&tab);
				}
			}
			other => {
				if let Some(equation) = crate::model::template::equation(other) {
					self.start_template(equation);
					return true;
				}
				self.set_tool(Tool::Pointer);
				self.show_entry(false, true);
				if let Some(f) = figure {
					f.menu(command);
				}
				return false;
			}
		}
		if command.starts_with("zoom-") {
			self.area.grab_focus();
		}
		true
	}

	/// For tests: a click on the drawing at graph point `(x, y)`, as the zoom tools take it.
	pub fn click_at(&self, x: f64, y: f64) {
		let at = self.viewport().to_px(x, y);
		self.click(self.tool.get(), at);
	}

	/// For tests: per function, its name, whether it is drawn and its value at `x`.
	pub fn values_at(&self, x: f64) -> Vec<(String, bool, Option<f64>)> {
		self.curves
			.borrow()
			.iter()
			.map(|c| (c.name.clone(), c.visible, c.compiled.as_ref().map(|f| f.eval(x))))
			.collect()
	}

	/// For tests: each function's colour as drawn (`0xRRGGBB`), `None` for the theme's text colour.
	pub fn drawn_colours(&self) -> Vec<Option<u32>> {
		let byte = |v: f32| u32::from((v * 255.0).round() as u8);
		self.curves
			.borrow()
			.iter()
			.map(|c| {
				c.colour
					.map(|c| byte(c.red()) << 16 | byte(c.green()) << 8 | byte(c.blue()))
			})
			.collect()
	}

	/// For tests: each relation as drawn, the segments of its line and the samples in its region.
	pub fn relation_shapes(&self) -> Vec<(usize, usize)> {
		let size = |r: &Relation| {
			let (_, s) = r.drawn.last()?;
			let region: f64 = s.region.iter().map(|b| b[2] / s.cell).sum();
			let line = s.line.iter().map(|l| l.len().saturating_sub(1)).sum();
			Some((line, region as usize))
		};
		let relations = self.relations.borrow();
		relations.iter().map(|r| size(r).unwrap_or_default()).collect()
	}

	/// For tests: the text of the label of the function or parametric graph `name`.
	pub fn label_text(&self, name: &str) -> Option<String> {
		let (curves, params) = (self.curves.borrow(), self.params.borrow());
		let function = curves.iter().find(|c| c.name == name).map(|c| &c.label);
		let curve = || params.iter().find(|c| c.names[0] == name).map(|c| &c.label);
		let node = function.or_else(curve)?.node()?;
		Some(nspire_math::to_linear(&node))
	}

	/// For tests: the function graphs whose label shows.
	pub fn function_labels(&self) -> Vec<String> {
		let curves = self.curves.borrow();
		curves
			.iter()
			.filter(|c| c.label.is_visible())
			.map(|c| c.name.clone())
			.collect()
	}

	/// For tests: the relations' labels while they show.
	pub fn relation_labels(&self) -> Vec<String> {
		self.relations
			.borrow()
			.iter()
			.filter(|r| r.label.is_visible())
			.filter_map(|r| r.label.node())
			.map(|n| nspire_math::to_linear(&n))
			.collect()
	}

	/// For tests: the names of the axes that show, each with its left and top edge on the page.
	pub fn axis_names(&self) -> Vec<(String, f64, f64)> {
		let shown = self.axis_names.iter().filter(|l| l.is_visible());
		let place = |l: &gtk::Label| self.marks.child_position(l);
		shown.map(|l| (l.label().to_string(), place(l).0, place(l).1)).collect()
	}

	/// For tests: no name of an axis lies on an end value or a tick label.
	pub fn names_are_clear(&self) -> bool {
		let on = |a: &gtk::Label, b: &gtk::Label| {
			let bounds = a.compute_bounds(&self.marks).zip(b.compute_bounds(&self.marks));
			bounds.is_some_and(|(a, b)| a.intersection(&b).is_some())
		};
		let shown = |l: &&gtk::Label| l.is_mapped();
		let mut names = self.axis_names.iter().filter(shown);
		names.all(|n| !self.end_labels.iter().filter(shown).any(|e| on(n, e)))
	}

	/// For tests: the end values and tick labels as shown.
	pub fn mark_texts(&self) -> Vec<String> {
		let shown = self.end_labels.iter().filter(|l| l.is_visible());
		shown.map(|l| l.label().to_string()).collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Body, turn and default range share the document's angle: a quarter turn points up and the
	/// range ends after one turn in each mode.
	#[test]
	fn zoom_data_frames_the_dots() {
		let w = data_window([(1.0, 4.0), (3.0, 6.0), (2.0, f64::NAN)].into_iter()).expect("a window");
		let got = [w.xmin, w.xmax, w.ymin, w.ymax];
		assert!(
			got.iter().zip([0.8, 3.2, 3.8, 6.2]).all(|(a, b)| (a - b).abs() < 1e-12),
			"{got:?}"
		);
		let one = data_window([(5.0, 5.0)].into_iter()).expect("one dot");
		assert!(one.xmin < 5.0 && one.xmax > 5.0, "{one:?}");
		assert!(data_window(std::iter::empty()).is_none());
	}

	#[test]
	fn small_and_large_numbers_have_the_exponent_sign_of_the_font() {
		assert_eq!(
			coordinate_text(-1.5e-7, DisplayDigits::FloatN(4)),
			"\u{2212}1.5ᴇ\u{2212}7"
		);
	}

	#[test]
	fn the_numbers_of_a_huge_axis_are_short() {
		assert_eq!(end_values(-1e25, 1e25), ["\u{2212}1ᴇ25", "1ᴇ25"]);
		assert_eq!(end_values(-10.0, 20.0 / 3.0), ["\u{2212}10", "6.67"]);
	}

	#[test]
	fn a_value_stored_as_x_is_not_the_x_of_a_graph() {
		if nspire_cas::locate_giac().is_none() {
			eprintln!("skipped: giac not installed");
			return;
		}
		let s = nspire_math::format::DisplaySettings::default();
		let mut cas = nspire_cas::GiacCas::new();
		for entry in ["x:=-3", "a:=2", "f(t):=a*t^2|t>0"] {
			cas.evaluate(&nspire_math::parse(entry).expect(entry), &s).expect(entry);
		}
		// The last two need the engine.
		for (body, at_2, at_minus_2) in [
			("x^2|x>0", 4.0, f64::NAN),
			("f(x)", 8.0, f64::NAN),
			("a*x|a=5", 10.0, -10.0),
			("∫(t^2,t,0,x)", 8.0 / 3.0, -8.0 / 3.0),
			("d(x^3,x)", 12.0, 12.0),
		] {
			let f = compile(&mut cas, &nspire_math::parse(body).expect(body), "x", &s).expect(body);
			for (x, want) in [(2.0, at_2), (-2.0, at_minus_2)] {
				let y = f.eval(x);
				let same = if want.is_nan() {
					y.is_nan()
				} else {
					(y - want).abs() < 1e-9
				};
				assert!(same, "{body} at {x}: {y}, not {want}");
			}
		}
		assert_eq!(
			cas.evaluate(&MathNode::Symbol("x".into()), &s).expect("x").value,
			nspire_math::parse("-3").expect("-3")
		);
	}

	#[test]
	fn fields_show_numbers_that_can_be_typed() {
		for (v, text) in [
			(-0.5, "\u{2212}0.5"),
			(250_000.0, "250000"),
			(6.794_289_124_546_8e-19, "6.7942891245468ᴇ\u{2212}19"),
			(1e17, "1ᴇ+17"),
		] {
			assert_eq!(field_number(v), text);
			assert_eq!(number(text), Some(v), "{text}");
		}
	}

	#[test]
	fn end_values_of_a_narrow_window_differ() {
		assert_eq!(end_values(-10.0, 6.6666), ["\u{2212}10", "6.67"]);
		assert_eq!(end_values(0.009_528, 0.009_548), ["0.00953", "0.00955"]);
		assert_eq!(end_values(6.794e-19, 1.0068e-16), ["6.8ᴇ\u{2212}19", "1ᴇ\u{2212}16"]);
		assert_eq!(end_values(-1e-17, 10.0), ["0", "10"]);
		assert_eq!(end_values(-3.62e-5, 6e-5), ["\u{2212}3.6ᴇ\u{2212}5", "6ᴇ\u{2212}5"]);
		assert_eq!(end_values(-2.17e-4, 4e-4), ["\u{2212}0.00022", "0.0004"]);
		assert_eq!(
			[2e-6, 0.0005, 0.005].map(|step| axis_number(step, 6)),
			["2ᴇ\u{2212}6", "0.0005", "0.005"]
		);
	}

	/// A graph that sums many terms of another one is drawn without the engine, which would write out every term.
	#[test]
	fn sums_of_sums_have_a_graph() {
		if nspire_cas::locate_giac().is_none() {
			eprintln!("skipped: giac not installed");
			return;
		}
		let s = nspire_math::format::DisplaySettings::default();
		let mut cas = nspire_cas::GiacCas::new();
		let f1 = "f1(x):=sum(seq(sin(k*x)/k,k,1,300))";
		cas.evaluate(&nspire_math::parse(f1).expect(f1), &s).expect(f1);
		let start = std::time::Instant::now();
		let body = "sum(seq(f1(x+j),j,1,10))/10-3";
		let f = compile(&mut cas, &nspire_math::parse(body).expect(body), "x", &s).expect(body);
		let f1 = |x: f64| (1..=300).map(|k| (f64::from(k) * x).sin() / f64::from(k)).sum::<f64>();
		let want = (1..=10).map(|j| f1(0.5 + f64::from(j))).sum::<f64>() / 10.0 - 3.0;
		assert!((f.eval(0.5) - want).abs() < 1e-9, "{} not {want}", f.eval(0.5));
		assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
	}

	#[test]
	fn polar_graphs_use_one_angle_unit() {
		for (angle, quarter) in [
			(AngleMode::Radian, std::f64::consts::FRAC_PI_2),
			(AngleMode::Degree, 90.0),
			(AngleMode::Gradian, 100.0),
		] {
			let (x, y) = polar_point(2.0, quarter, angle);
			assert!(x.abs() < 1e-12 && (y - 2.0).abs() < 1e-12, "{angle:?}");
			assert_eq!(default_range(angle)[1], 4.0 * quarter, "{angle:?}");
		}
		assert_eq!(default_range(AngleMode::Radian), CURVE_RANGE);
		assert_eq!(default_range(AngleMode::Degree), [0.0, 360.0, 7.5]);
	}
}
