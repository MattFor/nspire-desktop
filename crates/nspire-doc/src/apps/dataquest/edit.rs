//! Edits of a DataQuest page and of the recorded data of its problem.

use std::collections::BTreeSet;

use nspire_math::format::AngleMode;

use super::{
	CONTROLLER, Collection, ColumnSpec, DataColumn, GRAPH, GraphHelper, HIDDEN, HelperKind, MAX_COLUMNS, METER, TABLE,
	Trigger, collect, columns, data_world, finite, new, offline, raw_cells, stamp,
};
use crate::sym::{FLAG_DATAQUEST, VarKind, Variable};
use crate::xml::{Element, Node, Ns};
use crate::{Error, invalid, structure};

/// Changes to a DataQuest page and to the recorded data of its problem.
#[derive(Debug, Clone, PartialEq)]
pub enum VernierEdit {
	/// View ▸ Meter, Graph or Table.
	SetView(u8),
	/// Sets texts of the page: the element's path below `vst:app` (`graphView/graph.1/title`, `.1` being the second
	/// of its name) and its text.
	Page(Vec<(String, String)>),
	/// The same below the problem's `urn:vstController` element (`slopeoffset`, `dataCollection/mode`).
	Data(Vec<(String, String)>),
	/// An axis: the horizontal one, or the vertical one of a graph.
	Axis {
		/// The graph, or `None` for the horizontal axis.
		graph: Option<usize>,
		/// The range shown.
		range: (f64, f64),
	},
	/// Graph ▸ Autoscale Now of an axis.
	Autoscale {
		/// The graph, or `None` for the horizontal axis.
		graph: Option<usize>,
		/// The least and the greatest reading.
		data: (f64, f64),
	},
	/// Graph ▸ Select Y-axis Variables and Select Data Set: the columns a graph traces and its label.
	Traces {
		/// The graph.
		graph: usize,
		/// The columns, by stamp.
		columns: Vec<u32>,
		/// The label of the vertical axis.
		label: String,
	},
	/// Graph ▸ Show Graph: which of the two graphs show.
	ShowGraphs([bool; 2]),
	/// Options ▸ Show/Hide Meters: the columns whose meter is hidden.
	HideMeters(Vec<u32>),
	/// The analyses of a graph.
	Helpers {
		/// The graph.
		graph: usize,
		/// All of them, in order.
		helpers: Vec<GraphHelper>,
	},
	/// Analyze ▸ Draw Prediction: the strokes drawn; none clears it.
	Prediction {
		/// The graph.
		graph: usize,
		/// The points of each stroke.
		strokes: Vec<Vec<(f64, f64)>>,
	},
	/// Analyze ▸ Motion Match: the corners of the curve to match; none removes it.
	Motion {
		/// The graph.
		graph: usize,
		/// The points.
		points: Vec<(f64, f64)>,
	},
	/// Data ▸ Strike Data and Restore Data: these rows of a run, in every column.
	Strike {
		/// The run, by stamp.
		run: u32,
		/// The rows, from 0.
		rows: Vec<usize>,
		/// Struck, or back in the data.
		struck: bool,
	},
	/// Experiment ▸ New Experiment: the problem's data and the settings of its DataQuest pages start again.
	NewExperiment,
	/// Data ▸ New Data Set: an empty run with the columns of the newest one.
	NewRun,
	/// Readings of sensors, or none yet when a collection starts.
	Collect(Collection),
	/// The sensors connected, before anything is collected: their settings, and a column in every run. Readings stay.
	SetUp(Collection),
	/// Configure Sensor ▸ Add Offline Sensor: one that is set up before it is connected. Its readings are not used.
	AddOffline(Collection),
	/// The unit of an offline sensor and whether its readings are turned over. A connected one of its kind takes them.
	SetOffline {
		/// Its place in the list of the sensors.
		sensor: usize,
		/// The unit.
		unit: String,
		/// Reverse.
		reversed: bool,
	},
	/// Takes the offline sensor at this place in the list of the sensors out.
	RemoveOffline(usize),
	/// Experiment ▸ Calibrate.
	SetCalibration {
		/// Its place in the list of the sensors.
		sensor: usize,
		/// Its coefficients.
		k: [f64; 3],
		/// Save Calibration with Document.
		saved: bool,
	},
	/// Experiment ▸ Advanced Setup ▸ Triggering ▸ Set Up. Its sensor is a place in the list of the sensors.
	SetTrigger(Trigger),
	/// Experiment ▸ Collection Mode: what a run is recorded over.
	SetMode {
		/// `vst:mode`, as [`super::TIME_BASED`].
		mode: u32,
		/// The column of the times or the events; its colour and marker are its own.
		base: ColumnSpec,
		/// Average over 10 s.
		average: bool,
	},
	/// Data ▸ New Manual Column (no formula) or New Calculated Column, in every run.
	AddColumn {
		/// What Column Options set.
		spec: ColumnSpec,
		/// The cells of Generate Values, for the newest run.
		values: Vec<Option<f64>>,
	},
	/// Data ▸ Column Options.
	SetColumns {
		/// The columns, by stamp: one, or the same one of every run.
		columns: Vec<u32>,
		/// What it sets.
		spec: ColumnSpec,
	},
	/// Typed cells of a manual column.
	SetCells {
		/// The column, by stamp.
		column: u32,
		/// The first row, from 0.
		row: usize,
		/// The values; `None` empties a cell.
		values: Vec<Option<f64>>,
	},
	/// Words typed into a cell of a manual column.
	SetWords {
		/// The column, by stamp.
		column: u32,
		/// The row, from 0.
		row: usize,
		/// The words.
		words: String,
	},
}

impl VernierEdit {
	/// The name of the step in Undo.
	pub(crate) fn label(&self) -> &'static str {
		match self {
			VernierEdit::SetView(_) => "View",
			VernierEdit::Page(_) | VernierEdit::HideMeters(_) => "Options",
			VernierEdit::Data(_) => "Settings",
			VernierEdit::Axis { .. } | VernierEdit::Traces { .. } | VernierEdit::ShowGraphs(_) => "Graph",
			VernierEdit::Autoscale { .. } => "Autoscale",
			VernierEdit::Helpers { .. } | VernierEdit::Prediction { .. } | VernierEdit::Motion { .. } => "Analyze",
			VernierEdit::Strike { struck: true, .. } => "Strike Data",
			VernierEdit::Strike { struck: false, .. } => "Restore Data",
			VernierEdit::NewExperiment => "New Experiment",
			VernierEdit::NewRun => "New Data Set",
			VernierEdit::Collect(_) => "Collection",
			VernierEdit::SetUp(_) | VernierEdit::SetOffline { .. } => "Set Up Sensors",
			VernierEdit::AddOffline(_) => "Add Offline Sensor",
			VernierEdit::RemoveOffline(_) => "Remove Offline Sensor",
			VernierEdit::SetTrigger(_) => "Triggering",
			VernierEdit::SetCalibration { .. } => "Calibrate",
			VernierEdit::SetMode { .. } => "Collection Mode",
			VernierEdit::AddColumn { spec, .. } if spec.formula.is_some() => "New Calculated Column",
			VernierEdit::AddColumn { .. } => "New Manual Column",
			VernierEdit::SetColumns { .. } => "Column Options",
			VernierEdit::SetCells { .. } | VernierEdit::SetWords { .. } => "Edit Cell",
		}
	}
}

/// Child `local` of `e`, for writing.
pub(super) fn child_mut<'e>(e: &'e mut Element, ns: &Ns, local: &str) -> Result<&'e mut Element, Error> {
	nth_mut(e, ns, local, 0).ok_or_else(|| structure(format!("DataQuest data without vst:{local}")))
}

fn nth_mut<'e>(e: &'e mut Element, ns: &Ns, local: &str, n: usize) -> Option<&'e mut Element> {
	e.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.filter(|c| ns.is(c, local))
		.nth(n)
}

fn graph_mut<'e>(app: &'e mut Element, ns: &Ns, graph: usize) -> Result<&'e mut Element, Error> {
	nth_mut(child_mut(app, ns, "graphView")?, ns, "graph", graph)
		.ok_or_else(|| invalid(format!("no graph {}", graph + 1)))
}

/// Adds `new` to a TI object, whose last element is `vst:start`.
pub(super) fn push(e: &mut Element, ns: &Ns, new: Element) {
	let end = e
		.children
		.iter()
		.rposition(|c| c.as_element().is_some_and(|c| ns.is(c, "start")))
		.unwrap_or(e.children.len());
	e.children.insert(end, Node::Element(new));
}

/// Puts `new` where the elements `local` were, or after the last of `after`.
fn replace(e: &mut Element, ns: &Ns, local: &str, after: &[&str], new: Vec<Element>) {
	let is = |c: &Node, name: &str| c.as_element().is_some_and(|c| ns.is(c, name));
	let first = e.children.iter().position(|c| is(c, local));
	e.children.retain(|c| !is(c, local));
	let last = |e: &Element| e.children.iter().rposition(|c| after.iter().any(|a| is(c, a)));
	let at = first.or_else(|| last(e).map(|i| i + 1));
	match at {
		Some(at) => {
			e.children.splice(at..at, new.into_iter().map(Node::Element));
		}
		None => new.into_iter().for_each(|n| push(e, ns, n)),
	}
}

/// Sets the text of the element at `path`; a missing last element is added.
pub(super) fn set_text(e: &mut Element, ns: &Ns, path: &str, text: &str) -> Result<(), Error> {
	let (here, rest) = path.split_once('/').map_or((path, None), |(a, b)| (a, Some(b)));
	let (name, n) = here
		.split_once('.')
		.and_then(|(a, n)| Some((a, n.parse().ok()?)))
		.unwrap_or((here, 0));
	match (nth_mut(e, ns, name, n), rest) {
		(Some(c), Some(rest)) => set_text(c, ns, rest, text),
		(Some(c), None) => {
			c.set_text(text);
			Ok(())
		}
		(None, None) => {
			push(e, ns, Element::with_text(&ns.name(name), text));
			Ok(())
		}
		(None, Some(_)) => Err(structure(format!("DataQuest data without vst:{here}"))),
	}
}

/// A number as TI writes it in this data: nine decimals, zero as `0`.
pub(super) fn decimal(v: f64) -> String {
	if v == 0.0 { "0".into() } else { format!("{v:.9}") }
}

/// Sets or clears [`HIDDEN`] in the object's `vst:mFlags`.
fn set_hidden(e: &mut Element, ns: &Ns, hidden: bool) -> Result<(), Error> {
	let flags: u32 = ns.text(e, "mFlags").and_then(|f| f.trim().parse().ok()).unwrap_or(0);
	let new = if hidden { flags | HIDDEN } else { flags & !HIDDEN };
	set_text(e, ns, "mFlags", &new.to_string())
}

/// The distance of the ticks for a span: 1, 2 or 5 times a power of ten, at least a fifth of it. Also that first digit.
fn tick_step(span: f64) -> (f64, f64) {
	let least = span / 5.0;
	let power = 10f64.powf(least.log10().floor());
	[1.0, 2.0, 5.0]
		.into_iter()
		.map(|m| (m * power, m))
		.find(|s| s.0 >= least * (1.0 - 1e-9))
		.unwrap_or((10.0 * power, 1.0))
}

/// The range and the ticks Autoscale gives readings from `lo` to `hi`: 70 to 170 with a tick each 20 for 72 to 163.4,
/// 50 to 350 with a tick each 50 for 86 to 305, 0 to 600 with a tick each 200 for 1 to 600 **[TI]**.
pub fn autoscale((lo, hi): (f64, f64)) -> ((f64, f64), Vec<f64>) {
	let (step, digit) = tick_step(hi - lo);
	let unit = if digit == 2.0 { step / 2.0 } else { step };
	let (a, b) = ((lo / unit).floor() * unit, (hi / unit).ceil() * unit);
	let ticks = (0..12).map(|i| a + f64::from(i) * step);
	((a, b), ticks.take_while(|t| *t <= b + step * 1e-9).collect())
}

/// Sets an axis: the horizontal one, or the vertical one of `graph`.
fn set_axis(app: &mut Element, ns: &Ns, graph: Option<usize>, range: (f64, f64), ticks: Vec<f64>) -> Result<(), Error> {
	if !(range.0.is_finite() && range.1.is_finite() && range.0 < range.1) {
		return Err(invalid(format!("no axis from {} to {}", range.0, range.1)));
	}
	let owner = match graph {
		Some(g) => graph_mut(app, ns, g)?,
		None => child_mut(app, ns, "graphView")?,
	};
	let axis = child_mut(owner, ns, "axis")?;
	set_text(axis, ns, "rangeMin", &decimal(range.0))?;
	set_text(axis, ns, "rangeMax", &decimal(range.1))?;
	let tick = |v: f64| Element::with_text(&ns.name("tick"), &decimal(v));
	replace(axis, ns, "tick", &["rangeMax"], ticks.into_iter().map(tick).collect());
	Ok(())
}

/// The highest stamp of a problem: TI numbers the objects of all its DataQuest pages and data together.
pub(super) fn last_stamp(root: &Element) -> u32 {
	fn walk(e: &Element, max: &mut u32) {
		if e.local_name() == "stamp" {
			*max = (*max).max(e.text().trim().parse().unwrap_or(0));
		}
		e.elements().for_each(|c| walk(c, max));
	}
	let mut max = 0;
	walk(root, &mut max);
	max
}

/// One of TI's objects, with the elements all of them start and end with.
pub(super) fn object(ns: &Ns, local: &str, class: &str, stamp: u32, fields: Vec<(&str, String)>) -> Element {
	let field = |name: &str, text: &str| Element::with_text(&ns.name(name), text);
	let mut e = Element::new(&ns.name(local)).attr_with("type", class);
	e = e
		.child_with(field("stop", "1"))
		.child_with(field("stamp", &stamp.to_string()))
		.child_with(field("mFlags", "2048"));
	for (name, text) in fields {
		e = e.child_with(field(name, &text));
	}
	e.child_with(field("start", "1"))
}

fn helper(ns: &Ns, h: &GraphHelper, stamp: u32) -> Element {
	let mut f = vec![
		("graphHelperTraceId", h.trace.to_string()),
		("graphHelperRangeMin", decimal(h.range.0)),
		("graphHelperRangeMax", decimal(h.range.1)),
		("graphHelperExpandState", h.expanded.to_string()),
		("graphHelperViewOnGraph", u8::from(h.drawn).to_string()),
	];
	let class = match &h.kind {
		HelperKind::Integral => "34",
		HelperKind::Statistics => "35",
		HelperKind::Fit {
			curve,
			coef,
			r,
			r2,
			rmse,
		} => {
			f.push(("graphHelperCurveFitType", curve.to_string()));
			f.extend(coef.iter().map(|c| ("graphHelperCurveFitCoefficient", decimal(*c))));
			for (name, v) in [
				("graphHelperCurveFitR", r),
				("graphHelperCurveFitR2", r2),
				("graphHelperCurveFitRMSE", rmse),
			] {
				f.extend(v.map(|v| (name, decimal(v))));
			}
			"36"
		}
		HelperKind::Model { body, coef } => {
			f.push(("graphHelperModelBody", body.clone()));
			for (name, v, step) in coef {
				f.push(("graphHelperModelCoefficient", format!("{v:.6},{step:.6},{name}")));
			}
			"37"
		}
	};
	object(ns, "graphHelper", class, stamp, f).attr_with("helperType", class)
}

fn app_mut<'e>(root: &'e mut Element, path: &[usize], ns: &Ns) -> Result<&'e mut Element, Error> {
	child_mut(root.element_mut(path).ok_or_else(|| structure("pane"))?, ns, "app")
}

/// Puts the page on a view; the others are hidden.
pub(super) fn show(app: &mut Element, ns: &Ns, view: u8) -> Result<(), Error> {
	child_mut(app, ns, "view")?.set_text(&view.to_string());
	for (v, name) in [(METER, "mtrv"), (GRAPH, "graphView"), (TABLE, "tblv")] {
		if let Some(e) = nth_mut(app, ns, name, 0) {
			set_hidden(e, ns, v != view)?;
		}
	}
	Ok(())
}

/// Applies an edit to the problem `root`, whose pane widget is at `path`.
pub(crate) fn apply(
	root: &mut Element,
	path: &[usize],
	ns: &Ns,
	edit: VernierEdit,
	angle: AngleMode,
) -> Result<(), Error> {
	let stamps = last_stamp(root);
	match edit {
		VernierEdit::SetView(view) => {
			if ![METER, GRAPH, TABLE].contains(&view) {
				return Err(invalid(format!("no DataQuest view {view}")));
			}
			show(app_mut(root, path, ns)?, ns, view)?;
		}
		VernierEdit::Page(texts) => {
			let app = app_mut(root, path, ns)?;
			for (at, text) in &texts {
				set_text(app, ns, at, text)?;
			}
		}
		VernierEdit::Data(texts) => {
			let (c, ns) = controller_mut(root)?;
			for (path, text) in &texts {
				set_text(c, &ns, path, text)?;
			}
			if texts.iter().any(|t| t.0 == "slopeoffset") {
				columns::recalculate(root, angle)?;
			}
		}
		VernierEdit::Axis { graph, range } => {
			let ticks = nspire_plot::ticks(range.0, range.1, tick_step(range.1 - range.0).0);
			set_axis(app_mut(root, path, ns)?, ns, graph, range, ticks)?;
		}
		VernierEdit::Autoscale { graph, data } => {
			let (range, ticks) = autoscale(data);
			set_axis(app_mut(root, path, ns)?, ns, graph, range, ticks)?;
		}
		VernierEdit::Traces { graph, columns, label } => {
			let g = graph_mut(app_mut(root, path, ns)?, ns, graph)?;
			let old = super::graph(g, ns);
			let mut new = Vec::new();
			for c in &columns {
				let at = old.traces.iter().position(|t| t == c);
				let examined = at.and_then(|i| old.examined.get(i)).copied().unwrap_or(true);
				for (name, v) in [("traceId", *c), ("examineOn", examined.into()), ("expandMarker", 0)] {
					new.push(Element::with_text(&ns.name(name), &v.to_string()));
				}
			}
			for name in ["examineOn", "expandMarker"] {
				replace(g, ns, name, &[], Vec::new());
			}
			replace(g, ns, "traceId", &["title"], new);
			set_text(g, ns, "axis/label", &label)?;
			// A column has a range of its own until there are values **[TI]**.
			let world = data_world(root);
			let traced: Vec<&DataColumn> = columns.iter().filter_map(|c| Some(world.column(*c)?.1)).collect();
			let empty = traced.iter().all(|c| c.values.iter().all(Option::is_none));
			if let Some(range) = traced.first().filter(|_| empty).and_then(|c| c.range) {
				let graph = Some(graph);
				apply(root, path, ns, VernierEdit::Axis { graph, range }, angle)?;
			}
		}
		VernierEdit::ShowGraphs(shown) => {
			if shown == [false, false] {
				return Err(invalid("one graph has to show"));
			}
			let app = app_mut(root, path, ns)?;
			for (i, on) in shown.into_iter().enumerate() {
				set_hidden(graph_mut(app, ns, i)?, ns, !on)?;
			}
		}
		VernierEdit::HideMeters(columns) => {
			let view = child_mut(app_mut(root, path, ns)?, ns, "mtrv")?;
			for m in view
				.children
				.iter_mut()
				.filter_map(Node::as_element_mut)
				.filter(|m| ns.is(m, "mtr"))
			{
				let id = m.attr("cstm").and_then(|c| c.trim().parse::<u32>().ok());
				set_hidden(m, ns, id.is_some_and(|c| columns.contains(&c)))?;
			}
		}
		VernierEdit::Helpers { graph, helpers } => {
			let g = graph_mut(app_mut(root, path, ns)?, ns, graph)?;
			let new = helpers.iter().zip(stamps + 1..).map(|(h, s)| helper(ns, h, s));
			// An analysis this app cannot read stays in the file.
			let old = ns.children(g, "graphHelper").enumerate();
			let unread = old.filter(|(i, h)| *i >= MAX_COLUMNS || super::helper(h, ns).is_none());
			let new = new.chain(unread.map(|(_, h)| h.clone())).collect();
			replace(g, ns, "graphHelper", &["axis"], new);
		}
		VernierEdit::Prediction { graph, strokes } => {
			let g = graph_mut(app_mut(root, path, ns)?, ns, graph)?;
			let mut new = Vec::new();
			for stroke in &strokes {
				new.push(Element::with_text(&ns.name("predPoints"), "1"));
				let points = stroke.iter().map(|p| Element::with_text(&ns.name("point"), &pair(*p)));
				new.extend(points);
			}
			replace(g, ns, "point", &[], Vec::new());
			// TI reads these elements in this order, and forgets the drawn points at `showMotionMatch`.
			replace(g, ns, "predPoints", &["showMotionMatch", "motionMatchPoint"], new);
		}
		VernierEdit::Motion { graph, points } => {
			let g = graph_mut(app_mut(root, path, ns)?, ns, graph)?;
			set_text(g, ns, "showMotionMatch", if points.is_empty() { "0" } else { "1" })?;
			let new = points
				.iter()
				.map(|p| Element::with_text(&ns.name("motionMatchPoint"), &pair(*p)))
				.collect();
			replace(g, ns, "motionMatchPoint", &["showMotionMatch"], new);
		}
		VernierEdit::Strike { run, rows, struck } => {
			let rows = rows.into_iter().collect();
			edit_run(root, run, |r, ns| {
				for c in r.children.iter_mut().filter_map(Node::as_element_mut) {
					if ns.is(c, "dataColumn") {
						let cels = child_mut(c, ns, "cels")?;
						let text = strike_cells(&cels.text(), &rows, struck);
						cels.set_text(&text);
					}
				}
				Ok(())
			})?;
			store_lists(root, run)?;
			columns::recalculate(root, angle)?;
		}
		VernierEdit::NewExperiment => new::new_experiment(root, path)?,
		VernierEdit::NewRun => columns::new_run(root)?,
		VernierEdit::Collect(c) => collect::collect(root, path, ns, &c, angle)?,
		VernierEdit::SetUp(c) => {
			collect::set_up(root, &c)?;
			columns::recalculate(root, angle)?;
		}
		VernierEdit::AddOffline(c) => {
			collect::add_offline(root, &c)?;
			offline::recommend(root)?;
			columns::recalculate(root, angle)?;
		}
		VernierEdit::SetOffline { sensor, unit, reversed } => offline::set(root, sensor, &unit, reversed)?,
		VernierEdit::RemoveOffline(sensor) => {
			offline::remove(root, sensor)?;
			offline::recommend(root)?;
			columns::recalculate(root, angle)?;
		}
		VernierEdit::SetTrigger(t) => collect::set_trigger(root, &t)?,
		VernierEdit::SetCalibration { sensor, k, saved } => {
			let (c, ns) = controller_mut(root)?;
			let s = nth_mut(child_mut(c, &ns, "snsw")?, &ns, "snsr", sensor);
			let s = s.ok_or_else(|| invalid(format!("no sensor {}", sensor + 1)))?;
			for (name, k) in ["k0", "k1", "k2"].into_iter().zip(k) {
				set_text(s, &ns, name, &decimal(k))?;
			}
			set_text(s, &ns, "savecal", if saved { "1" } else { "0" })?;
		}
		VernierEdit::SetMode { mode, base, average } => {
			collect::set_mode(root, mode, &base, average)?;
			columns::recalculate(root, angle)?;
		}
		VernierEdit::AddColumn { spec, values } => {
			columns::add_column(root, &spec, &values)?;
			columns::recalculate(root, angle)?;
		}
		VernierEdit::SetColumns { columns: ids, spec } => {
			columns::set_columns(root, &ids, &spec)?;
			columns::recalculate(root, angle)?;
		}
		VernierEdit::SetCells { column, row, values } => {
			columns::set_cells(root, column, row, &values, None)?;
			columns::recalculate(root, angle)?;
		}
		VernierEdit::SetWords { column, row, words } => {
			columns::set_cells(root, column, row, &[None], Some(&words))?;
			columns::recalculate(root, angle)?;
		}
	}
	Ok(())
}

/// A drawn point.
fn pair((x, y): (f64, f64)) -> String {
	format!("{},{}", decimal(x), decimal(y))
}

/// The problem's DataQuest controller, for writing.
pub(super) fn controller_mut(root: &mut Element) -> Result<(&mut Element, Ns), Error> {
	root.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.filter(|e| e.name == "controller")
		.flat_map(|e| e.children.iter_mut().filter_map(Node::as_element_mut))
		.find_map(|c| Ns::of(c, CONTROLLER).map(|ns| (c, ns)))
		.ok_or_else(|| structure("problem without DataQuest data"))
}

/// Runs `f` on the `vst:dataSet` with stamp `run`.
pub(super) fn edit_run(
	root: &mut Element,
	run: u32,
	f: impl FnOnce(&mut Element, &Ns) -> Result<(), Error>,
) -> Result<(), Error> {
	let (c, ns) = controller_mut(root)?;
	let world = child_mut(c, &ns, "dataWorld")?;
	let set = world
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|e| ns.is(e, "dataSet") && stamp(e, &ns) == Some(run))
		.ok_or_else(|| invalid(format!("no data set {run}")))?;
	f(set, &ns)
}

/// `vst:cels` with the strike flag of `rows` set or cleared.
fn strike_cells(text: &str, rows: &BTreeSet<usize>, struck: bool) -> String {
	raw_cells(text)
		.enumerate()
		.map(|(row, c)| match c.strip_prefix(['0', '1']) {
			Some(rest) if rows.contains(&row) && c.contains(';') => format!("{}{rest},", u8::from(struck)),
			_ => format!("{c},"),
		})
		.collect()
}

/// Each column of a run is a list variable; TI writes a struck cell as `_` and an empty one as `1.*undef`. An element
/// that already says what its cell says keeps its digits: TI stores more of them in the list than in the cell.
pub(super) fn store_lists(root: &mut Element, run: u32) -> Result<(), Error> {
	let world = data_world(root);
	let Some(r) = world.runs.iter().find(|r| r.id == Some(run)) else {
		return Ok(());
	};
	let vars = crate::sym::read(root);
	for (i, c) in r.columns.iter().enumerate() {
		let Some(name) = r.variable(i) else { continue };
		let old = vars.iter().find(|v| crate::sym::same_name(&v.name, &name));
		let had = old.and_then(|v| super::super::list_items(&v.value)).unwrap_or_default();
		let items: Vec<String> = (0..c.values.len())
			.map(|i| match (c.kept(i), had.get(i)) {
				(None, _) if c.is_struck(i) => "_".into(),
				// TI writes words as an expression: one that is a name is that variable.
				(None, _) => match c.texts.get(&i).map(|t| t.to_lowercase()) {
					Some(name) if crate::sym::free_name(&name) => name,
					_ => "1.*undef".into(),
				},
				(Some(v), Some(t)) if finite(t).is_some_and(|h| (h - v).abs() <= 5e-10) => t.trim().to_owned(),
				(Some(v), _) => list_number(v),
			})
			.collect();
		let value = format!("{{{}}}", items.join(","));
		if old.is_some_and(|v| v.value == value) {
			continue;
		}
		if old.is_some_and(Variable::is_locked) {
			return Err(invalid(format!("{name} is locked")));
		}
		let mut var = Variable::new(&name, VarKind::List, &value);
		// TI drops the flag of a list with a struck element or words **[TI]**.
		if c.texts.is_empty() && !(0..c.values.len()).any(|i| c.is_struck(i)) {
			var.flags = FLAG_DATAQUEST;
		}
		crate::sym::set(root, &var)?;
	}
	Ok(())
}

/// A number of a stored list: `1.`, `0.25`, `−3.5`.
pub(super) fn list_number(v: f64) -> String {
	let s = nspire_plot::number(v, 13);
	if s.contains(['.', '\u{F000}']) {
		s
	} else {
		format!("{s}.")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const PROBLEM: &str = "<prob xmlns=\"urn:TI.Problem\"><sym><e t=\"1\" f=\"262144\" c=\"0\"><n>run2.time</n>\
		<v>{1.,2.,3.}</v></e><e t=\"1\" f=\"262144\" c=\"0\"><n>run2.temperature</n>\
		<v>{163.3991299269999,−2.5,0.25}</v></e></sym><controller><controller xmlns:vst=\"urn:vstController\" \
		type=\"3\"><vst:dataWorld type=\"4\"><vst:dataSetPrettyName>run2</vst:dataSetPrettyName><vst:dataSet \
		type=\"16\"><vst:stamp>237</vst:stamp><vst:dataColumnPrettyName>Time</vst:dataColumnPrettyName>\
		<vst:dataColumn type=\"17\"><vst:stamp>431</vst:stamp><vst:cels>0-1;&quot;1.000000000&quot;,\
		0-1;&quot;2.000000000&quot;,0-1;&quot;3.000000000&quot;,</vst:cels></vst:dataColumn>\
		<vst:dataColumnPrettyName>Temperature</vst:dataColumnPrettyName><vst:dataColumn type=\"17\">\
		<vst:stamp>428</vst:stamp><vst:cels>0-1;&quot;163.399129927&quot;,0-1;&quot;-2.500000000&quot;,\
		0-1;&quot;0.250000000&quot;,</vst:cels></vst:dataColumn></vst:dataSet></vst:dataWorld></controller>\
		</controller></prob>";

	fn list(root: &Element, name: &str) -> String {
		let vars = crate::sym::read(root);
		vars.into_iter()
			.find(|v| v.name == name)
			.map(|v| v.value)
			.unwrap_or_default()
	}

	/// The ranges and ticks TI 6.3 stored for these readings.
	#[test]
	fn autoscales_as_ti() {
		assert_eq!(autoscale((1.0, 600.0)), ((0.0, 600.0), vec![0.0, 200.0, 400.0, 600.0]));
		assert_eq!(
			autoscale((72.049, 163.399)),
			((70.0, 170.0), vec![70.0, 90.0, 110.0, 130.0, 150.0, 170.0])
		);
		let ticks = vec![50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0];
		assert_eq!(autoscale((86.0, 305.0)), ((50.0, 350.0), ticks));
		let ticks = vec![70.0, 80.0, 90.0, 100.0, 110.0, 120.0];
		assert_eq!(autoscale((76.324, 111.987)), ((70.0, 120.0), ticks));
	}

	/// TI 6.3 sets the first digit of each struck cell to 1 in every column of the run and writes `_` for it in the
	/// run's lists; the value stays in the cell.
	#[test]
	fn strikes_and_restores_rows() {
		let mut root = crate::xml::parse(PROBLEM).unwrap().root;
		let before = root.to_xml();
		let ns = Ns::fixed("vst", "urn:TI.vstAppC1W");
		let mut strike = |struck| {
			let edit = VernierEdit::Strike {
				run: 237,
				rows: vec![0, 2],
				struck,
			};
			apply(&mut root, &[], &ns, edit, AngleMode::Radian).unwrap();
			root.clone()
		};
		let root = strike(true);
		assert!(root.to_xml().contains(
			"<vst:cels>1-1;&quot;163.399129927&quot;,0-1;&quot;-2.500000000&quot;,1-1;&quot;0.250000000&quot;,</vst:cels>"
		));
		assert_eq!(list(&root, "run2.time"), "{_,2.,_}");
		assert_eq!(list(&root, "run2.temperature"), "{_,\u{2212}2.5,_}");
		let w = data_world(&root);
		let temp = &w.runs[0].columns[1];
		assert_eq!(
			(temp.values[0], temp.kept(0), temp.kept(1)),
			(Some(163.399129927), None, Some(-2.5))
		);
		assert!(temp.is_struck(2));
		let root = strike(false);
		assert_eq!(list(&root, "run2.temperature"), "{163.399129927,\u{2212}2.5,0.25}");
		let cells = |x: &str| x.split("<controller>").nth(1).map(str::to_owned);
		assert_eq!(cells(&root.to_xml()), cells(&before));
	}

	const PAGE: &str = "<prob xmlns=\"urn:TI.Problem\"><card><wdgt xmlns:vst=\"urn:TI.vstAppC1W\" \
		type=\"TI.vstAppC1W\"><vst:app type=\"19\"><vst:stamp>183</vst:stamp><vst:view>2</vst:view><vst:mtrv \
		type=\"21\"><vst:mtr type=\"38\" cstm=\"435\"><vst:mFlags>2048</vst:mFlags><vst:start>1</vst:start></vst:mtr>\
		</vst:mtrv><vst:graphView type=\"22\"><vst:axis><vst:label>Time (s)</vst:label><vst:rangeMin>0</vst:rangeMin>\
		<vst:rangeMax>600.000000000</vst:rangeMax><vst:tick>0</vst:tick><vst:tick>600.000000000</vst:tick></vst:axis>\
		<vst:baseId>431</vst:baseId><vst:snapToData>1</vst:snapToData><vst:graph type=\"31\"><vst:stamp>282\
		</vst:stamp><vst:mFlags>2048</vst:mFlags><vst:title></vst:title><vst:traceId>428</vst:traceId><vst:axis>\
		<vst:label>Temperature (°F) </vst:label><vst:rangeMin>70.000000000</vst:rangeMin>\
		<vst:rangeMax>170.000000000</vst:rangeMax></vst:axis><vst:showMotionMatch>0</vst:showMotionMatch>\
		<vst:start>1</vst:start></vst:graph><vst:graph \
		type=\"31\"><vst:mFlags>2056</vst:mFlags><vst:title></vst:title><vst:axis><vst:label></vst:label></vst:axis>\
		<vst:start>1</vst:start></vst:graph><vst:start>1</vst:start></vst:graphView><vst:tblv type=\"23\"><vst:table \
		type=\"27\"><vst:tableinfo>431 1 65 0 0</vst:tableinfo><vst:tableinfo>428 0 132 1 0</vst:tableinfo></vst:table>\
		</vst:tblv></vst:app></wdgt></card></prob>";

	/// Each menu choice comes back from what it stored.
	#[test]
	fn page_edits_read_back() {
		let mut root = crate::xml::parse(PAGE).unwrap().root;
		let ns = Ns::fixed("vst", "urn:TI.vstAppC1W");
		let mut set = |edit| {
			apply(&mut root, &[0, 0], &ns, edit, AngleMode::Radian).unwrap();
			super::super::vernier(root.element(&[0, 0]).unwrap(), &ns)
		};
		let page = set(VernierEdit::Page(vec![
			("graphView/snapToData".into(), "0".into()),
			("graphView/graph.1/title".into(), "Cooling".into()),
			("graphView/showTickLabels".into(), "0".into()),
		]));
		assert!(page.interpolate && !page.tick_labels && page.graphs[1].hidden);
		assert!(!page.details_hidden && page.table == [(431, true, 65), (428, false, 132)]);
		let page = set(VernierEdit::Page(vec![("showFullUI".into(), "0".into())]));
		assert!(!page.details_hidden, "nobody chose it");
		let page = set(VernierEdit::Page(vec![("OverrideShowFullUI".into(), "1".into())]));
		assert!(page.details_hidden);
		assert_eq!(
			(page.graphs[0].title.as_str(), page.graphs[1].title.as_str()),
			("", "Cooling")
		);
		let page = set(VernierEdit::Axis {
			graph: None,
			range: (0.0, 100.0),
		});
		let x = page.x_axis.unwrap();
		assert_eq!(
			(x.range, x.ticks),
			(Some((0.0, 100.0)), vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0])
		);
		let page = set(VernierEdit::ShowGraphs([true, true]));
		assert!(!page.graphs[1].hidden);
		let page = set(VernierEdit::HideMeters(vec![435]));
		assert_eq!(page.hidden_meters, [435]);
		let page = set(VernierEdit::Traces {
			graph: 0,
			columns: vec![428, 932],
			label: "Temperature (°F)".into(),
		});
		assert_eq!(page.graphs[0].traces, [428, 932]);
		let page = set(VernierEdit::Page(vec![(
			"graphView/graph/examineOn.1".into(),
			"0".into(),
		)]));
		assert_eq!(page.graphs[0].examined, [true, false]);
		let page = set(VernierEdit::Traces {
			graph: 0,
			columns: vec![932, 428],
			label: "Temperature (°F)".into(),
		});
		assert_eq!(page.graphs[0].examined, [false, true]);
		let helpers = vec![
			GraphHelper {
				kind: HelperKind::Integral,
				trace: 428,
				range: (0.0, 600.0),
				expanded: 2,
				drawn: true,
			},
			GraphHelper {
				kind: HelperKind::Fit {
					curve: 0,
					coef: vec![-0.125, 140.0],
					r: Some(-0.5),
					r2: Some(0.25),
					rmse: None,
				},
				trace: 428,
				range: (100.0, 200.5),
				expanded: 0,
				drawn: false,
			},
			GraphHelper {
				kind: HelperKind::Model {
					body: "a*x+b".into(),
					coef: vec![("a".into(), 1.5, 0.1), ("b".into(), 0.0, 1.0)],
				},
				trace: 428,
				range: (0.0, 600.0),
				expanded: 1,
				drawn: true,
			},
		];
		let page = set(VernierEdit::Helpers {
			graph: 0,
			helpers: helpers.clone(),
		});
		assert_eq!(page.graphs[0].helpers, helpers);
		let points = vec![(1.0, 2.5), (3.0, -4.0)];
		for strokes in [vec![points.clone()], Vec::new(), vec![points.clone(), vec![(5.0, 0.0)]]] {
			let page = set(VernierEdit::Prediction {
				graph: 0,
				strokes: strokes.clone(),
			});
			assert_eq!(page.graphs[0].prediction, strokes);
		}
		let page = set(VernierEdit::Motion {
			graph: 0,
			points: points.clone(),
		});
		assert_eq!(page.graphs[0].motion, points);
		let xml = root.to_xml();
		assert!(xml.contains("<vst:graphHelper type=\"36\" helperType=\"36\"><vst:stop>1</vst:stop>"));
		// Coefficients with TI's exponent sign.
		let small = xml
			.replace(">-0.125000000<", ">\u{2212}1.25\u{F000}\u{2212}7<")
			.replace(">1.500000,0.100000,a<", ">1.5\u{F000}\u{2212}7,1\u{F000}\u{2212}8,a<");
		let small = crate::xml::parse(&small).unwrap().root;
		let page = super::super::vernier(small.element(&[0, 0]).unwrap(), &ns);
		let [_, fit, model] = &page.graphs[0].helpers[..] else {
			panic!("{:?}", page.graphs[0].helpers)
		};
		assert!(matches!(&fit.kind, HelperKind::Fit { coef, .. } if coef[..] == [-1.25e-7, 140.0]));
		assert!(matches!(&model.kind, HelperKind::Model { coef, .. } if coef[0] == ("a".into(), 1.5e-7, 1e-8)));
		// TI reads the drawings in this order only.
		assert!(xml.contains(
			"<vst:showMotionMatch>1</vst:showMotionMatch><vst:motionMatchPoint>1.000000000,2.500000000\
			</vst:motionMatchPoint><vst:motionMatchPoint>3.000000000,-4.000000000</vst:motionMatchPoint>\
			<vst:predPoints>1</vst:predPoints><vst:point>1.000000000,2.500000000</vst:point>\
			<vst:point>3.000000000,-4.000000000</vst:point><vst:predPoints>1</vst:predPoints>\
			<vst:point>5.000000000,0</vst:point>"
		));
	}
}
