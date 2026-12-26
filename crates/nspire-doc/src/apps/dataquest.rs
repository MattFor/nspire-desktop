//! Vernier DataQuest (`TI.vstAppC1W`, spec section 7.10): recorded runs and the page's views. The page widget holds
//! only the views (`vst:app`); the runs live in the problem's `<controller>` (`urn:vstController`): `vst:dataWorld`
//! → `vst:dataSetPrettyName` + `vst:dataSet` per run → `vst:dataColumnPrettyName` + `vst:dataColumn` per column,
//! cells in `vst:cels` as `0-1;"1.000000000",…` **[files]**. Objects refer to each other by `vst:stamp`.

mod collect;
mod columns;
mod edit;
mod offline;

pub use collect::{Collection, Recorded, same_sensor};
pub use columns::{ColumnSpec, FormulaFault, MAX_COLUMN_NAME, MAX_DATA_ROWS, check_formula, column_style};
pub(crate) use edit::apply;
pub use edit::{VernierEdit, autoscale};
pub use offline::{KNOWN_SENSORS, KnownSensor, timing_texts};

use std::collections::BTreeMap;

use crate::xml::{Element, Ns};

pub(super) mod new;
pub(super) mod paste;

/// The most runs, columns per run and cells per column read: far above what the handheld records, low enough
/// that a hostile file cannot make the page build without end.
pub const MAX_RUNS: usize = 64;
/// See [`MAX_RUNS`].
pub const MAX_COLUMNS: usize = 64;
/// The columns one graph draws; each is drawn again at every change.
const MAX_TRACES: usize = 128;
/// See [`MAX_RUNS`].
pub const MAX_CELLS: usize = 100_000;
/// The most coefficients of a fit or a model read.
const MAX_COEFFICIENTS: usize = 32;
/// Proportional, the last curve of the Curve Fit menu.
const LAST_CURVE: u8 = 10;

/// The page: which view it shows and how its graphs are set up.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Vernier {
	/// `vst:app type`.
	pub app_type: Option<String>,
	/// `vst:app/vst:view`: the view shown.
	pub view: Option<String>,
	/// The graphs' horizontal axis.
	pub x_axis: Option<VernierAxis>,
	/// The column the graphs plot against (`vst:baseId`).
	pub base: Option<u32>,
	/// Graph 1 and 2.
	pub graphs: Vec<VernierGraph>,
	/// `vst:tangent`: Analyze ▸ Tangent.
	pub tangent: bool,
	/// Analyze ▸ Interpolate: the cursor stops between points too (`vst:snapToData` 0).
	pub interpolate: bool,
	/// `vst:ppNonEWE`: which points are marked.
	pub marks: u8,
	/// `vst:connectLinesNonEWE`: a line through the points.
	pub connect: bool,
	/// `vst:autoscaleAfter`.
	pub autoscale_after: u8,
	/// `vst:autoscaleDuring`.
	pub autoscale_during: u8,
	/// `vst:showTickLabels`.
	pub tick_labels: bool,
	/// `vst:infoboxdelta`: Examine Settings ▸ Position and Delta.
	pub delta: bool,
	/// The columns whose meter is hidden.
	pub hidden_meters: Vec<u32>,
	/// Options ▸ Hide Details: `vst:showFullUI` 0, once `vst:OverrideShowFullUI` says it was chosen.
	pub details_hidden: bool,
	/// `vst:tableinfo`: the columns of the Table view, whether each shows, and its width in the handheld's pixels.
	pub table: Vec<(u32, bool, u32)>,
	/// `vst:printAllflags` **[TI]**: 1 prints the view shown, else 2 the meters, 4 the graphs and 8 the table.
	pub print: u8,
}

/// One axis of the graph view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VernierAxis {
	/// `vst:label`, as shown.
	pub label: String,
	/// `vst:rangeMin`, `vst:rangeMax`.
	pub range: Option<(f64, f64)>,
	/// `vst:tick`: where TI puts the tick labels.
	pub ticks: Vec<f64>,
}

/// One graph of the graph view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VernierGraph {
	/// `vst:title`.
	pub title: String,
	/// The vertical axis.
	pub y_axis: VernierAxis,
	/// The columns traced, by stamp.
	pub traces: Vec<u32>,
	/// Which of them Examine Settings shows a reading of (`vst:examineOn`).
	pub examined: Vec<bool>,
	/// Whether Graph ▸ Show Graph leaves it out.
	pub hidden: bool,
	/// The analyses on it, in the order they were made.
	pub helpers: Vec<GraphHelper>,
	/// Analyze ▸ Draw Prediction: the points of each stroke, `vst:predPoints` and the `vst:point` after it **[TI]**.
	pub prediction: Vec<Vec<(f64, f64)>>,
	/// Analyze ▸ Motion Match: `vst:motionMatchPoint`; empty when it does not show.
	pub motion: Vec<(f64, f64)>,
}

/// An analysis on a graph (`vst:graphHelper`) **[TI]**.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphHelper {
	/// What it computes.
	pub kind: HelperKind,
	/// The column analysed, by stamp.
	pub trace: u32,
	/// The range of x it covers.
	pub range: (f64, f64),
	/// Whether its details show beside the graph (0 is collapsed).
	pub expanded: u8,
	/// Whether it is drawn on the graph.
	pub drawn: bool,
}

/// The kinds of [`GraphHelper`].
#[derive(Debug, Clone, PartialEq)]
pub enum HelperKind {
	/// Analyze ▸ Integral.
	Integral,
	/// Analyze ▸ Statistics.
	Statistics,
	/// Analyze ▸ Curve Fit.
	Fit {
		/// Which curve, numbered in the order of the menu from 0.
		curve: u8,
		/// The coefficients.
		coef: Vec<f64>,
		/// r.
		r: Option<f64>,
		/// r².
		r2: Option<f64>,
		/// The root mean square error.
		rmse: Option<f64>,
	},
	/// Analyze ▸ Model.
	Model {
		/// The function of x.
		body: String,
		/// Each coefficient: its name, value and spin increment.
		coef: Vec<(String, f64, f64)>,
	},
}

/// The views of a DataQuest page, as `vst:view` stores them **[TI]**: one bit each.
pub const METER: u8 = 1;
/// See [`METER`].
pub const GRAPH: u8 = 2;
/// See [`METER`].
pub const TABLE: u8 = 4;

/// `vst:mFlags` of what a page leaves out **[TI]**.
const HIDDEN: u32 = 8;

const CONTROLLER: &str = "urn:vstController";

/// `vst:dataCollection/vst:mode` **[TI]**: a reading at every interval.
pub const TIME_BASED: u32 = 1;
/// See [`TIME_BASED`]: a reading for each value that is typed.
pub const EVENTS_WITH_ENTRY: u32 = 2;
/// See [`TIME_BASED`]: readings that are kept one by one and numbered.
pub const SELECTED_EVENTS: u32 = 3;

/// The problem's recorded data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataWorld {
	/// The runs (data sets), in stored order.
	pub runs: Vec<Run>,
	/// The sensors set up (`vst:snsw/vst:snsr`): what the meter shows.
	pub sensors: Vec<Sensor>,
	/// `vst:dataCollection/vst:mode`, as [`TIME_BASED`].
	pub mode: Option<u32>,
	/// `vst:tbi`: seconds between samples.
	pub interval: Option<f64>,
	/// `vst:tbd`: the duration in seconds.
	pub duration: Option<f64>,
	/// `vst:strp`: a time based collection goes on until it is stopped and keeps the newest rows.
	pub strip: bool,
	/// Advanced Setup ▸ Triggering, once it is set up.
	pub trigger: Option<Trigger>,
	/// Average over 10 s of an events mode (`vst:ewea`, `vst:sea`).
	pub average: bool,
	/// `vst:usetyp`: Use Recommended Sensor Settings: a sensor brings its interval and duration when it is connected
	/// **[TI]**.
	pub recommended: bool,
	/// Nobody chose the interval and the duration yet: a sensor brings its own.
	pub untouched: bool,
	/// `vst:slopeoffset`: the points a slope is taken over.
	pub derivative_points: u32,
	/// Experiment ▸ Replay.
	pub replay: Replay,
}

/// What Experiment ▸ Replay plays back, from `vst:dataWorld`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Replay {
	/// `vst:replay_datasetid`: the run.
	pub run: Option<u32>,
	/// `vst:replay_most_current`: the newest run with data instead.
	pub newest: bool,
	/// `vst:replay_basecolumnid`: the column that times it; none is the run's own ([`DataColumn::base`]), and the
	/// stamp of the run counts rows **[TI]**.
	pub base: Option<u32>,
	/// `vst:replay_repeat`.
	pub repeat: bool,
	/// `vst:replay_playback_rate`.
	pub rate: f64,
}

/// A sensor set up for collection.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sensor {
	/// `vst:sensorcolnamelng`: `Temperature`.
	pub name: String,
	/// `vst:sensorcolnameshrt`: `Temp`, the table heading.
	pub short: String,
	/// `vst:sensordispunit`: `°F`.
	pub unit: String,
	/// `vst:sensorname`: what the user calls it.
	pub sensor: String,
	/// `vst:col`: the column it records into.
	pub column: Option<u32>,
	/// `vst:dchn` −1 **[TI]**: it is set up and was never connected.
	pub offline: bool,
	/// `vst:reversed`: the readings are turned over.
	pub reversed: bool,
	/// `vst:auto`: Vernier's number of the sensor type.
	pub number: u32,
	/// `vst:k0` to `vst:k2`: its calibration.
	pub k: [f64; 3],
	/// `vst:savecal`: the calibration belongs to the document.
	pub saved: bool,
}

/// Advanced Setup ▸ Triggering: a time based collection waits until a sensor crosses a value **[TI]**.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Trigger {
	/// Which of [`DataWorld::sensors`]; none when it is gone.
	pub sensor: Option<usize>,
	/// Increasing through the threshold, else decreasing.
	pub rising: bool,
	/// In the unit of the sensor's calibration.
	pub threshold: f64,
	/// The percentage of the points that come before the event.
	pub prestore: f64,
	/// Whether collections wait for it.
	pub enabled: bool,
}

/// `vst:trigtype` of [`Trigger::rising`], then of the other one **[TI]**.
const TRIGGER_TYPES: [u32; 2] = [3, 4];
/// The interval and the duration of a new experiment, in seconds.
pub const NEW_TIMING: (f64, f64) = (0.2, 40.0);

/// One run (data set).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Run {
	/// `vst:dataSetPrettyName`: `run1`, …
	pub name: String,
	/// `vst:stamp`.
	pub id: Option<u32>,
	/// Its columns, in stored order.
	pub columns: Vec<DataColumn>,
}

/// The variable of a column: `run1.var_2dist` for 2dist. TI writes `var_` before a digit, `_` for a space and a hyphen,
/// and keeps 15 characters **[TI]**.
fn variable_name(owner: &str, column: &str) -> Option<String> {
	let column = column.trim();
	let start = if column.starts_with(|c: char| c.is_ascii_digit()) {
		"var_"
	} else {
		""
	};
	let legal = |c| if matches!(c, ' ' | '-') { '_' } else { c };
	let short: String = start.chars().chain(column.chars().map(legal)).take(15).collect();
	Some(format!("{owner}.{short}").to_lowercase()).filter(|n| crate::sym::valid_name(n))
}

impl Run {
	/// The list variable that holds column number `column`; none when an earlier column has that variable.
	pub fn variable(&self, column: usize) -> Option<String> {
		let name = |c: &DataColumn| variable_name(&self.name, &c.name);
		let own = name(self.columns.get(column)?)?;
		let taken = self.columns[..column].iter().filter_map(name).any(|n| n == own);
		(!taken).then_some(own)
	}
}

/// One column of a run.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataColumn {
	/// `vst:dataColumnPrettyName`: `Time`, `Temperature`, …
	pub name: String,
	/// `vst:stamp`.
	pub id: Option<u32>,
	/// `vst:unit`.
	pub unit: String,
	/// `vst:prec`: digits after the point shown.
	pub precision: usize,
	/// `vst:expr`: the formula of a calculated column.
	pub formula: Option<String>,
	/// `vst:shnm`: the short name.
	pub short: String,
	/// `vst:color`: 1 is black, then the order of TI's list **[TI]**.
	pub colour: i32,
	/// `vst:PPType`: the marker of its points.
	pub marker: i32,
	/// `vst:edit`: its cells can be typed over.
	pub manual: bool,
	/// Whether the run was recorded over it: bit 2 of `dataColumnFlags`, as Time has, or bit 4, as a column of typed
	/// events has **[TI]**.
	pub base: bool,
	/// Velocity or Acceleration, which a motion sensor brings beside its Position: bit 14 of `dataColumnFlags` **[TI]**.
	pub motion: bool,
	/// `vst:rmin` and `vst:rmax`: the values its graph starts with.
	pub range: Option<(f64, f64)>,
	/// `vst:usf`: `precision` counts significant figures, not decimals.
	pub significant: bool,
	/// `vst:cels`: the cells; `None` for an empty one.
	pub values: Vec<Option<f64>>,
	/// The cells that hold words, by row; `values` has `None` there.
	pub texts: BTreeMap<usize, String>,
	/// The rows Data ▸ Strike Data took out: they stay in the table and leave graphs, analysis and lists.
	pub struck: Vec<bool>,
}

impl DataColumn {
	/// The heading TI shows: `Temperature (°F)`, or the name alone without a unit.
	pub fn heading(&self) -> String {
		if self.unit.is_empty() {
			self.name.clone()
		} else {
			format!("{} ({})", self.name, self.unit)
		}
	}

	/// Whether the cell is struck.
	pub fn is_struck(&self, row: usize) -> bool {
		self.struck.get(row).copied().unwrap_or(false)
	}

	/// A cell that counts: neither empty nor struck.
	pub fn kept(&self, row: usize) -> Option<f64> {
		self.values.get(row).copied().flatten().filter(|_| !self.is_struck(row))
	}

	/// A cell as TI shows it, with the column's digits after the point.
	pub fn cell(&self, row: usize) -> String {
		match self.values.get(row).copied().flatten() {
			Some(v) => self.show(v),
			None => self.texts.get(&row).cloned().unwrap_or_default(),
		}
	}

	/// A value with the column's digits.
	pub fn show(&self, v: f64) -> String {
		if self.significant && v != 0.0 {
			let decimals = self.precision as i32 - 1 - v.abs().log10().floor() as i32;
			return format!("{v:.*}", decimals.clamp(0, 12) as usize);
		}
		format!("{v:.*}", self.precision.min(12))
	}
}

impl DataWorld {
	/// The newest run: collection writes to it, Store Data Set keeps it and starts the next.
	pub fn latest(&self) -> Option<&Run> {
		self.runs.last()
	}

	/// The run holding column `id`, and the column.
	pub fn column(&self, id: u32) -> Option<(&Run, &DataColumn)> {
		self.runs
			.iter()
			.find_map(|r| r.columns.iter().find(|c| c.id == Some(id)).map(|c| (r, c)))
	}

	/// The places of the offline sensors that still wait when sensors of the kinds `connected` are connected: one that
	/// the document does not know yet stands for the first offline one of its kind.
	pub fn waiting(&self, mut connected: Vec<u32>) -> Vec<usize> {
		let mut stands = |s: &Sensor| {
			let at = connected.iter().position(|n| *n == s.number);
			at.map(|at| connected.swap_remove(at)).is_some()
		};
		for s in self.sensors.iter().filter(|s| !s.offline) {
			stands(s);
		}
		let offline = self.sensors.iter().enumerate().filter(|(_, s)| s.offline);
		offline.filter(|(_, s)| !stands(s)).map(|(i, _)| i).collect()
	}
}

fn number(e: &Element, ns: &Ns, local: &str) -> Option<f64> {
	ns.text(e, local)?.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

fn whole(e: &Element, ns: &Ns, local: &str) -> Option<u32> {
	ns.text(e, local)?.trim().parse().ok()
}

fn signed(e: &Element, ns: &Ns, local: &str) -> Option<i32> {
	ns.text(e, local)?.trim().parse().ok()
}

fn stamp(e: &Element, ns: &Ns) -> Option<u32> {
	whole(e, ns, "stamp")
}

fn axis(e: &Element, ns: &Ns) -> VernierAxis {
	VernierAxis {
		label: ns.text(e, "label").unwrap_or_default().trim_end().to_owned(),
		range: number(e, ns, "rangeMin").zip(number(e, ns, "rangeMax")),
		ticks: ns
			.children(e, "tick")
			.take(64)
			.filter_map(|t| t.text().trim().parse().ok().filter(|v: &f64| v.is_finite()))
			.collect(),
	}
}

fn is_hidden(e: &Element, ns: &Ns) -> bool {
	whole(e, ns, "mFlags").is_some_and(|f| f & HIDDEN != 0)
}

/// The two numbers of a drawn point.
fn point(e: &Element) -> Option<(f64, f64)> {
	let text = e.text();
	let mut n = text
		.split(|c: char| c.is_whitespace() || ",;()".contains(c))
		.filter(|t| !t.is_empty())
		.map(|t| t.parse::<f64>().ok().filter(|v| v.is_finite()));
	Some((n.next()??, n.next()??))
}

fn helper(e: &Element, ns: &Ns) -> Option<GraphHelper> {
	let range = number(e, ns, "graphHelperRangeMin").zip(number(e, ns, "graphHelperRangeMax"))?;
	let texts = |local: &'static str| ns.children(e, local).take(MAX_COEFFICIENTS).map(|c| c.text());
	let kind = match e.attr("helperType")?.trim() {
		"34" => HelperKind::Integral,
		"35" => HelperKind::Statistics,
		"36" => HelperKind::Fit {
			curve: whole(e, ns, "graphHelperCurveFitType")?
				.try_into()
				.ok()
				.filter(|c| *c <= LAST_CURVE)?,
			coef: texts("graphHelperCurveFitCoefficient")
				.map(|t| t.trim().parse().ok().filter(|v: &f64| v.is_finite()))
				.collect::<Option<_>>()?,
			r: number(e, ns, "graphHelperCurveFitR"),
			r2: number(e, ns, "graphHelperCurveFitR2"),
			rmse: number(e, ns, "graphHelperCurveFitRMSE"),
		},
		"37" => HelperKind::Model {
			body: ns.text(e, "graphHelperModelBody")?,
			coef: texts("graphHelperModelCoefficient")
				.map(|t| {
					let mut f = t.splitn(3, ',');
					let (v, step) = (f.next()?.trim().parse().ok()?, f.next()?.trim().parse().ok()?);
					Some((f.next()?.to_owned(), v, step))
				})
				.collect::<Option<_>>()?,
		},
		_ => return None,
	};
	Some(GraphHelper {
		kind,
		trace: whole(e, ns, "graphHelperTraceId")?,
		range,
		expanded: whole(e, ns, "graphHelperExpandState")
			.and_then(|v| v.try_into().ok())
			.unwrap_or(0),
		drawn: whole(e, ns, "graphHelperViewOnGraph") != Some(0),
	})
}

fn graph(g: &Element, ns: &Ns) -> VernierGraph {
	let mut prediction: Vec<Vec<(f64, f64)>> = Vec::new();
	for e in g.elements().take(MAX_CELLS) {
		if ns.is(e, "predPoints") {
			prediction.push(Vec::new());
		} else if ns.is(e, "point")
			&& let Some(stroke) = prediction.last_mut()
		{
			stroke.extend(point(e));
		}
	}
	let mut examine = ns.children(g, "examineOn").map(|t| t.text().trim() != "0");
	let mut traces: Vec<(u32, bool)> = Vec::new();
	for t in ns.children(g, "traceId") {
		let on = examine.next().unwrap_or(true);
		if traces.len() == MAX_TRACES {
			break;
		}
		if let Ok(id) = t.text().trim().parse()
			&& !traces.iter().any(|t| t.0 == id)
		{
			traces.push((id, on));
		}
	}
	// A graph that nobody drew on has a stroke without points.
	prediction.retain(|s| !s.is_empty());
	VernierGraph {
		title: ns.text(g, "title").unwrap_or_default(),
		y_axis: ns.child(g, "axis").map(|a| axis(a, ns)).unwrap_or_default(),
		traces: traces.iter().map(|t| t.0).collect(),
		examined: traces.iter().map(|t| t.1).collect(),
		hidden: is_hidden(g, ns),
		helpers: ns
			.children(g, "graphHelper")
			.take(MAX_COLUMNS)
			.filter_map(|h| helper(h, ns))
			.collect(),
		prediction,
		motion: if whole(g, ns, "showMotionMatch").is_some_and(|v| v != 0) {
			let points = ns.children(g, "motionMatchPoint").take(MAX_CELLS);
			points.filter_map(point).collect()
		} else {
			Vec::new()
		},
	}
}

pub(crate) fn vernier(w: &Element, ns: &Ns) -> Vernier {
	let app = ns.child(w, "app");
	let gv = app.and_then(|a| ns.child(a, "graphView"));
	let is = |local: &str, default: bool| gv.and_then(|g| whole(g, ns, local)).map_or(default, |v| v != 0);
	let small = |local: &str, default: u8| {
		gv.and_then(|g| whole(g, ns, local))
			.and_then(|v| v.try_into().ok())
			.unwrap_or(default)
	};
	Vernier {
		app_type: app.and_then(|a| a.attr("type")).map(|t| t.into_owned()),
		view: app.and_then(|a| ns.text(a, "view")),
		x_axis: gv.and_then(|g| ns.child(g, "axis")).map(|a| axis(a, ns)),
		base: gv.and_then(|g| whole(g, ns, "baseId")),
		graphs: gv
			.map(|g| ns.children(g, "graph").take(2).map(|g| graph(g, ns)).collect())
			.unwrap_or_default(),
		tangent: is("tangent", false),
		interpolate: !is("snapToData", true),
		marks: small("ppNonEWE", 1),
		connect: is("connectLinesNonEWE", true),
		autoscale_after: small("autoscaleAfter", 0),
		autoscale_during: small("autoscaleDuring", 3),
		tick_labels: is("showTickLabels", true),
		delta: is("infoboxdelta", false),
		hidden_meters: app
			.and_then(|a| ns.child(a, "mtrv"))
			.map(|m| {
				ns.children(m, "mtr")
					.filter(|m| is_hidden(m, ns))
					.filter_map(|m| m.attr("cstm")?.trim().parse().ok())
					.collect()
			})
			.unwrap_or_default(),
		details_hidden: app.is_some_and(|a| {
			let is = |local, n| whole(a, ns, local) == Some(n);
			is("OverrideShowFullUI", 1) && is("showFullUI", 0)
		}),
		table: app
			.and_then(|a| ns.child(ns.child(a, "tblv")?, "table"))
			.map(|t| {
				let column = |c: &Element| {
					let text = c.text();
					let mut n = text.split_whitespace().map(|n| n.parse::<u32>().ok());
					Some((n.next()??, n.next()?? != 0, n.next()??))
				};
				let all = ns.children(t, "tableinfo").take(MAX_COLUMNS * 8);
				all.filter_map(column).collect()
			})
			.unwrap_or_default(),
		print: app
			.and_then(|a| whole(a, ns, "printAllflags"))
			.and_then(|v| v.try_into().ok())
			.unwrap_or(1),
	}
}

/// The cells of `0-1;"1.000000000",1-1;"2.000000000",`: a digit that is 1 on a struck cell, a whole number (−1 in
/// recorded data), `;` and the quoted value, each cell followed by a comma **[TI]**.
fn raw_cells(text: &str) -> impl Iterator<Item = &str> {
	let mut quoted = false;
	text.split(move |c| {
		quoted ^= c == '"';
		c == ',' && !quoted
	})
	.map(str::trim)
	.filter(|c| !c.is_empty())
	.take(MAX_CELLS)
}

/// The cells of a column as `vst:cels` holds them.
#[derive(Default)]
struct Cells {
	values: Vec<Option<f64>>,
	texts: BTreeMap<usize, String>,
	struck: Vec<bool>,
}

fn cells(text: &str) -> Cells {
	let mut out = Cells::default();
	for (row, c) in raw_cells(text).enumerate() {
		let (flags, v) = c.split_once(';').unwrap_or(("", c));
		let v = v.trim().trim_matches('"');
		let number = v.parse::<f64>().ok().filter(|v| v.is_finite());
		// `nan` is a reading that a sensor could not take.
		if number.is_none() && !v.is_empty() && v != "nan" {
			out.texts.insert(row, v.to_owned());
		}
		out.values.push(number);
		out.struck.push(flags.starts_with('1'));
	}
	out
}

/// The recorded runs of a problem (its root element `prob`); empty without DataQuest data.
pub fn data_world(problem: &Element) -> DataWorld {
	let Some((controller, ns)) = problem
		.elements()
		.filter(|e| e.name == "controller")
		.flat_map(Element::elements)
		.find_map(|c| Some((c, Ns::of(c, CONTROLLER)?)))
	else {
		return DataWorld::default();
	};
	let set_up = || {
		let all = ns.children(controller, "snsw").flat_map(|s| ns.children(s, "snsr"));
		all.take(MAX_COLUMNS)
	};
	let sensors = set_up()
		.map(|s| Sensor {
			name: ns.text(s, "sensorcolnamelng").unwrap_or_default(),
			short: ns.text(s, "sensorcolnameshrt").unwrap_or_default(),
			unit: ns.text(s, "sensordispunit").unwrap_or_default(),
			sensor: ns.text(s, "sensorname").unwrap_or_default(),
			column: whole(s, &ns, "col").filter(|c| *c != 0),
			offline: ns.text(s, "dchn").is_some_and(|c| c.trim() == "-1"),
			reversed: whole(s, &ns, "reversed") == Some(1),
			number: whole(s, &ns, "auto").unwrap_or(0),
			k: ["k0", "k1", "k2"].map(|k| number(s, &ns, k).unwrap_or(0.0)),
			saved: whole(s, &ns, "savecal") == Some(1),
		})
		.collect();
	let dc = ns.child(controller, "dataCollection");
	let trigger = dc.and_then(|d| {
		let kind = whole(d, &ns, "trigtype").filter(|t| TRIGGER_TYPES.contains(t))?;
		let id = whole(d, &ns, "trigsen")?;
		Some(Trigger {
			sensor: set_up().position(|s| stamp(s, &ns) == Some(id)),
			rising: kind == TRIGGER_TYPES[0],
			threshold: number(d, &ns, "trigthresh")?,
			prestore: number(d, &ns, "trigpre").unwrap_or(0.0).clamp(0.0, 100.0),
			enabled: whole(d, &ns, "triggerenable") == Some(1),
		})
	});
	let interval = dc.and_then(|d| number(d, &ns, "tbi"));
	let duration = dc.and_then(|d| number(d, &ns, "tbd"));
	let recommended = dc.is_some_and(|d| whole(d, &ns, "usetyp") == Some(1));
	let mode = dc.and_then(|d| ns.text(d, "mode")?.trim().parse().ok());
	let average = match mode {
		Some(EVENTS_WITH_ENTRY) => "ewea",
		_ => "sea",
	};
	let mut out = DataWorld {
		sensors,
		trigger,
		mode,
		average: dc.is_some_and(|d| whole(d, &ns, average) == Some(1)),
		strip: dc.is_some_and(|d| whole(d, &ns, "strp") == Some(1)),
		recommended,
		// `usetyp` stays 1 in TI's documents after a choice, so the values of a new experiment count too **[TI]**.
		untouched: recommended && interval.zip(duration) == Some(NEW_TIMING),
		interval,
		duration,
		derivative_points: whole(controller, &ns, "slopeoffset").unwrap_or(5),
		..DataWorld::default()
	};
	let Some(world) = ns.child(controller, "dataWorld") else {
		return out;
	};
	out.replay = Replay {
		run: whole(world, &ns, "replay_datasetid"),
		newest: whole(world, &ns, "replay_most_current") != Some(0),
		base: whole(world, &ns, "replay_basecolumnid").filter(|b| *b != 0),
		repeat: whole(world, &ns, "replay_repeat") == Some(1),
		rate: number(world, &ns, "replay_playback_rate")
			.filter(|r| *r > 0.0)
			.unwrap_or(1.0),
	};
	let mut runs = Vec::new();
	let mut name = String::new();
	for e in world.elements() {
		if ns.is(e, "dataSetPrettyName") {
			name = e.text();
		} else if ns.is(e, "dataSet") && runs.len() < MAX_RUNS {
			let mut columns = Vec::new();
			let mut col_name = String::new();
			for c in e.elements() {
				if ns.is(c, "dataColumnPrettyName") {
					col_name = c.text();
				} else if ns.is(c, "dataColumn") && columns.len() < MAX_COLUMNS {
					let Cells { values, texts, struck } = ns.text(c, "cels").map(|t| cells(&t)).unwrap_or_default();
					let flags = c.attr("dataColumnFlags").and_then(|f| f.trim().parse::<u32>().ok());
					let flags = flags.unwrap_or(0);
					columns.push(DataColumn {
						name: std::mem::take(&mut col_name),
						id: stamp(c, &ns),
						unit: ns.text(c, "unit").unwrap_or_default(),
						precision: ns.text(c, "prec").and_then(|p| p.trim().parse().ok()).unwrap_or(0),
						formula: ns.text(c, "expr").filter(|f| !f.is_empty()),
						short: ns.text(c, "shnm").unwrap_or_default(),
						colour: signed(c, &ns, "color").unwrap_or(1),
						marker: signed(c, &ns, "PPType").unwrap_or(0),
						manual: whole(c, &ns, "edit").is_some_and(|v| v != 0),
						base: flags & 6 != 0,
						motion: flags & 0x4000 != 0,
						range: number(c, &ns, "rmin").zip(number(c, &ns, "rmax")).filter(|r| r.0 < r.1),
						significant: whole(c, &ns, "usf").is_some_and(|v| v != 0),
						values,
						texts,
						struck,
					});
				}
			}
			runs.push(Run {
				name: std::mem::take(&mut name),
				id: stamp(e, &ns),
				columns,
			});
		}
	}
	out.runs = runs;
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Getting Started 5.7 cut down: one run of two columns, one manual column with no cells.
	#[test]
	fn reads_runs_and_views() {
		let prob = crate::xml::parse(
			"<prob xmlns=\"urn:TI.Problem\"><sym></sym><controller><controller xmlns:vst=\"urn:vstController\" \
			 type=\"3\"><vst:dataWorld type=\"4\"><vst:stamp>234</vst:stamp><vst:dataSetPrettyName>run2\
			 </vst:dataSetPrettyName><vst:dataSet type=\"16\"><vst:stamp>237</vst:stamp><vst:dataColumnPrettyName>Time\
			 </vst:dataColumnPrettyName><vst:dataColumn type=\"17\"><vst:stamp>431</vst:stamp><vst:prec>0</vst:prec>\
			 <vst:unit>s</vst:unit><vst:expr></vst:expr><vst:cels>0-1;&quot;1.000000000&quot;,0-1;&quot;2.000000000\
			 &quot;</vst:cels></vst:dataColumn><vst:dataColumnPrettyName>Temperature</vst:dataColumnPrettyName>\
			 <vst:dataColumn type=\"17\"><vst:stamp>428</vst:stamp><vst:prec>1</vst:prec><vst:unit>°F</vst:unit>\
			 <vst:cels>0-1;&quot;163.399129927&quot;,0-1;&quot;nan&quot;</vst:cels></vst:dataColumn>\
			 <vst:dataColumnPrettyName>x</vst:dataColumnPrettyName><vst:dataColumn type=\"17\"><vst:stamp>270\
			 </vst:stamp><vst:cels></vst:cels></vst:dataColumn></vst:dataSet></vst:dataWorld></controller>\
			 </controller></prob>",
		)
		.unwrap()
		.root;
		let w = data_world(&prob);
		assert_eq!(w.runs.len(), 1);
		let r = &w.runs[0];
		assert_eq!((r.name.as_str(), r.id, r.columns.len()), ("run2", Some(237), 3));
		let (t, temp) = (&r.columns[0], &r.columns[1]);
		assert_eq!(
			(t.heading(), t.values.clone(), t.cell(1)),
			("Time (s)".into(), vec![Some(1.0), Some(2.0)], "2".into())
		);
		assert_eq!(
			(temp.heading().as_str(), temp.cell(0).as_str(), temp.values[1]),
			("Temperature (°F)", "163.4", None)
		);
		assert_eq!((r.columns[2].heading().as_str(), r.columns[2].values.len()), ("x", 0));
		assert_eq!(
			w.column(428).map(|(r, c)| (r.name.as_str(), c.name.as_str())),
			Some(("run2", "Temperature"))
		);
		assert_eq!(cells(&"0-1;\"1\",".repeat(MAX_CELLS + 5)).values.len(), MAX_CELLS);
	}
}
