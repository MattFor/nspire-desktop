//! Vernier DataQuest (`TI.vstAppC1W`, spec section 7.10): recorded runs and the page's views. The page widget holds
//! only the views (`vst:app`); the runs live in the problem's `<controller>` (`urn:vstController`): `vst:dataWorld`
//! → `vst:dataSetPrettyName` + `vst:dataSet` per run → `vst:dataColumnPrettyName` + `vst:dataColumn` per column,
//! cells in `vst:cels` as `0-1;"1.000000000",…` **[files]**. Objects refer to each other by `vst:stamp`.

use crate::xml::{Element, Ns};

pub(super) mod new;

/// The most runs, columns per run and cells per column read: far above what the handheld records, low enough
/// that a hostile file cannot make the page build without end.
pub const MAX_RUNS: usize = 64;
/// See [`MAX_RUNS`].
pub const MAX_COLUMNS: usize = 64;
/// See [`MAX_RUNS`].
pub const MAX_CELLS: usize = 100_000;

/// The page: which view it shows and how its graph is set up.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Vernier {
	/// `vst:app type`.
	pub app_type: Option<String>,
	/// `vst:app/vst:view`: the view shown.
	pub view: Option<String>,
	/// The graph's horizontal axis.
	pub x_axis: Option<VernierAxis>,
	/// The column the graph plots against (`vst:baseId`).
	pub base: Option<u32>,
	/// Graph 1 and 2: their vertical axis and the column each traces (`vst:traceId`).
	pub graphs: Vec<VernierGraph>,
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
	/// The column traced, by stamp.
	pub trace: Option<u32>,
}

/// The views of a DataQuest page, as `vst:view` stores them **[TI]** (Meter 1 and Graph 2 observed; Table 3
/// inferred).
pub const METER: u8 = 1;
/// See [`METER`].
pub const GRAPH: u8 = 2;
/// See [`METER`].
pub const TABLE: u8 = 3;

/// Changes to a DataQuest page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VernierEdit {
	/// View ▸ Meter, Graph or Table.
	SetView(u8),
}

pub(crate) fn apply(w: &mut Element, ns: &Ns, edit: VernierEdit) -> Result<(), crate::Error> {
	let VernierEdit::SetView(view) = edit;
	if ![METER, GRAPH, TABLE].contains(&view) {
		return Err(crate::invalid(format!("no DataQuest view {view}")));
	}
	let (i, _) = ns
		.find(w, "app")
		.ok_or_else(|| crate::structure("DataQuest page without vst:app"))?;
	let app = w.children[i]
		.as_element_mut()
		.ok_or_else(|| crate::structure("vst:app"))?;
	let (j, _) = ns
		.find(app, "view")
		.ok_or_else(|| crate::structure("DataQuest page without vst:view"))?;
	let e = app.children[j]
		.as_element_mut()
		.ok_or_else(|| crate::structure("vst:view"))?;
	e.set_text(&view.to_string());
	Ok(())
}

/// The problem's recorded data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataWorld {
	/// The runs (data sets), in stored order.
	pub runs: Vec<Run>,
	/// The sensors set up (`vst:snsw/vst:snsr`): what the meter shows.
	pub sensors: Vec<Sensor>,
	/// `vst:dataCollection/vst:mode`: 1 is Time Based **[TI]**.
	pub mode: Option<u32>,
	/// `vst:tbi`: seconds between samples.
	pub interval: Option<f64>,
	/// `vst:tbd`: the duration in seconds.
	pub duration: Option<f64>,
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
	/// `vst:col`: the column it records into.
	pub column: Option<u32>,
}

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
	/// `vst:cels`: the cells; `None` for an empty one.
	pub values: Vec<Option<f64>>,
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

	/// A cell as TI shows it, with the column's digits after the point.
	pub fn cell(&self, row: usize) -> String {
		match self.values.get(row).copied().flatten() {
			Some(v) => format!("{v:.*}", self.precision.min(12)),
			None => String::new(),
		}
	}
}

impl DataWorld {
	/// The run holding column `id`, and the column.
	pub fn column(&self, id: u32) -> Option<(&Run, &DataColumn)> {
		self.runs
			.iter()
			.find_map(|r| r.columns.iter().find(|c| c.id == Some(id)).map(|c| (r, c)))
	}
}

fn number(e: &Element, ns: &Ns, local: &str) -> Option<f64> {
	ns.text(e, local)?.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

fn stamp(e: &Element, ns: &Ns) -> Option<u32> {
	ns.text(e, "stamp")?.trim().parse().ok()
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

pub(crate) fn vernier(w: &Element, ns: &Ns) -> Vernier {
	let app = ns.child(w, "app");
	let gv = app.and_then(|a| ns.child(a, "graphView"));
	Vernier {
		app_type: app.and_then(|a| a.attr("type")).map(|t| t.into_owned()),
		view: app.and_then(|a| ns.text(a, "view")),
		x_axis: gv.and_then(|g| ns.child(g, "axis")).map(|a| axis(a, ns)),
		base: gv.and_then(|g| ns.text(g, "baseId")?.trim().parse().ok()),
		graphs: gv
			.map(|g| {
				ns.children(g, "graph")
					.take(2)
					.map(|g| VernierGraph {
						title: ns.text(g, "title").unwrap_or_default(),
						y_axis: ns.child(g, "axis").map(|a| axis(a, ns)).unwrap_or_default(),
						trace: ns.text(g, "traceId").and_then(|t| t.trim().parse().ok()),
					})
					.collect()
			})
			.unwrap_or_default(),
	}
}

/// `0-1;"1.000000000",0-1;"2.000000000"`: one cell per comma, the value quoted after `;`.
// ponytail: `1-1` before `;` marks a struck cell **[TI]**; read as a plain value, so struck rows still count in graphs
// and analysis. Saving keeps the prefix, as the cells are never written back.
fn cells(text: &str) -> Vec<Option<f64>> {
	text.split(',')
		.filter(|c| !c.is_empty())
		.take(MAX_CELLS)
		.map(|c| {
			let v = c.split_once(';').map_or(c, |(_, v)| v).trim().trim_matches('"');
			v.parse().ok().filter(|v: &f64| v.is_finite())
		})
		.collect()
}

/// The recorded runs of a problem (its root element `prob`); empty without DataQuest data.
pub fn data_world(problem: &Element) -> DataWorld {
	let Some((controller, ns)) = problem
		.elements()
		.filter(|e| e.name == "controller")
		.flat_map(Element::elements)
		.find_map(|c| Some((c, Ns::of(c, "urn:vstController")?)))
	else {
		return DataWorld::default();
	};
	let sensors = ns
		.children(controller, "snsw")
		.flat_map(|s| ns.children(s, "snsr"))
		.take(MAX_COLUMNS)
		.map(|s| Sensor {
			name: ns.text(s, "sensorcolnamelng").unwrap_or_default(),
			short: ns.text(s, "sensorcolnameshrt").unwrap_or_default(),
			unit: ns.text(s, "sensordispunit").unwrap_or_default(),
			column: ns.text(s, "col").and_then(|c| c.trim().parse().ok()),
		})
		.collect();
	let dc = ns.child(controller, "dataCollection");
	let mut out = DataWorld {
		sensors,
		mode: dc.and_then(|d| ns.text(d, "mode")?.trim().parse().ok()),
		interval: dc.and_then(|d| number(d, &ns, "tbi")),
		duration: dc.and_then(|d| number(d, &ns, "tbd")),
		..DataWorld::default()
	};
	let Some(world) = ns.child(controller, "dataWorld") else {
		return out;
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
					columns.push(DataColumn {
						name: std::mem::take(&mut col_name),
						id: stamp(c, &ns),
						unit: ns.text(c, "unit").unwrap_or_default(),
						precision: ns.text(c, "prec").and_then(|p| p.trim().parse().ok()).unwrap_or(0),
						formula: ns.text(c, "expr").filter(|f| !f.is_empty()),
						values: ns.text(c, "cels").map(|t| cells(&t)).unwrap_or_default(),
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
		assert_eq!(cells(&"0-1;\"1\",".repeat(MAX_CELLS + 5)).len(), MAX_CELLS);
	}
}
