//! GUI cases for the menus of a DataQuest page.

use gtk::prelude::*;
use nspire_desktop::ui::dataquest::DataQuestView;
use nspire_doc::apps::{App, DataWorld, HelperKind, Vernier, data_world};
use nspire_doc::{Document, PaneId};

use super::apps::dataquest_doc;
use super::{Ctx, Test, check, find_entry, focus_main, tab};

pub const TESTS: &[(&str, Test)] = &[
	("dataquest_strike", dataquest_strike),
	("dataquest_graph", dataquest_graph),
	("dataquest_analyze", dataquest_analyze),
	("dataquest_columns", dataquest_columns),
];

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn page(d: &Document) -> Result<Vernier, String> {
	match d.pane(PANE).and_then(|p| p.app()) {
		Ok(App::Vernier(v)) => Ok(v),
		other => Err(format!("{other:?}")),
	}
}

fn world(d: &Document) -> DataWorld {
	d.problem(0).map(|p| data_world(p.element())).unwrap_or_default()
}

/// Opens a document of `runs` runs on its Graph view and gives the body the view; closes it after.
fn on_graph(
	c: &Ctx,
	name: &str,
	runs: usize,
	body: impl FnOnce(&nspire_desktop::ui::editor::DocTab, &DataQuestView) -> Result<(), String>,
) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join(name);
	std::fs::write(&path, dataquest_doc(runs).0).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("DataQuest document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("DataQuest page", || t.dataquest_view().is_some())?;
	let v = t.dataquest_view().ok_or("no DataQuest view")?;
	w.activate_with("dataquest-menu", "graph");
	c.wait("Graph", || v.area.width() > 100 && v.area.is_mapped())?;
	focus_main(c)?;
	body(&t, &v)?;
	drop((v, t));
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The place in the window of the reading at `x`, `y` on graph `graph`.
fn at(c: &Ctx, v: &DataQuestView, graph: usize, x: f64, y: f64) -> Result<[String; 2], String> {
	let frames = v.frames(f64::from(v.area.width()), f64::from(v.area.height()));
	let f = frames.iter().find(|f| f.graph == graph).ok_or("graph not shown")?;
	let (px, py) = f.at((x, y));
	let p = v
		.area
		.compute_point(&c.w.win, &gtk::graphene::Point::new(px as f32, py as f32))
		.ok_or("graph position")?;
	Ok([p.x(), p.y()].map(|v| v.round().to_string()))
}

/// Drags the pointer over the points of a graph.
fn drag(c: &Ctx, v: &DataQuestView, points: &[(f64, f64)]) -> Result<(), String> {
	for (i, &(x, y)) in points.iter().enumerate() {
		let [px, py] = at(c, v, 0, x, y)?;
		c.h.xdotool(&["mousemove", &px, &py])?;
		c.h.pump(60);
		if i == 0 {
			c.h.xdotool(&["mousedown", "1"])?;
			c.h.pump(60);
		}
	}
	c.h.xdotool(&["mouseup", "1"])?;
	c.h.pump(100);
	Ok(())
}

/// The entries of a box, top to bottom.
fn entries(w: &gtk::Widget) -> Vec<gtk::Entry> {
	let mut out: Vec<gtk::Entry> = w.downcast_ref::<gtk::Entry>().cloned().into_iter().collect();
	let mut child = w.first_child();
	while let Some(c) = child {
		out.extend(entries(&c));
		child = c.next_sibling();
	}
	out
}

/// Fills the entries of the box `title` and accepts it.
fn fill(c: &Ctx, title: &str, texts: &[&str]) -> Result<(), String> {
	let (d, _) = c.h.dialog(title, 20)?;
	let found = entries(d.upcast_ref());
	check(found.len() == texts.len(), || {
		format!("{title}: {} fields", found.len())
	})?;
	for (e, t) in found.iter().zip(texts) {
		e.set_text(t);
	}
	drop((found, d));
	c.h.answer(title, "OK").map(|_| ())
}

/// Dragging over the graph selects a region. Strike Data takes its rows out of the graph, the analyses and the
/// run's lists, and leaves them struck in the table; Restore Data and Undo bring them back. The region stays
/// selected for the next command.
fn dataquest_strike(c: &Ctx) -> Result<(), String> {
	on_graph(c, "zzdataquest-strike.tns", 2, |t, v| {
		let w = &c.w;
		let struck = |run: usize| -> Vec<usize> {
			let w = world(&t.doc.borrow());
			(0..20)
				.filter(|&r| w.runs[run].columns.iter().all(|c| c.is_struck(r)))
				.collect()
		};
		let plotted = || v.traces(0)[0].points().len();
		check(!v.allows("strike-in"), || "Strike Data without a region".into())?;
		drag(c, v, &[(5.1, 120.0), (6.0, 120.0), (9.0, 130.0)])?;
		c.wait("region", || v.region() == Some((5.0, 9.0)))
			.map_err(|e| format!("{e}: {:?}", v.region()))?;
		c.h.shot("dataquest-region.png")?;
		w.activate_with("dataquest-menu", "strike-in");
		c.wait("rows struck", || struck(0) == [4, 5, 6, 7, 8] && plotted() == 15)
			.map_err(|e| format!("{e}: {:?}", struck(0)))?;
		check(struck(1).is_empty(), || "the other run stays".into())?;
		check(v.region() == Some((5.0, 9.0)), || format!("{:?}", v.region()))?;
		let list = t
			.doc
			.borrow()
			.problem(0)
			.ok()
			.and_then(|p| p.variable("run1.time"))
			.map(|l| l.value)
			.unwrap_or_default();
		check(list.starts_with("{1.,2.,3.,4.,_,_,_,_,_,10.,"), || list.clone())?;
		c.h.shot("dataquest-struck.png")?;
		// Statistics over everything counts what is left.
		drag(c, v, &[(1.0, 100.0), (4.0, 100.0), (20.0, 100.0)])?;
		w.activate_with("dataquest-menu", "integral");
		let (_, text) = c.h.dialog("Integral", 20)?;
		check(text.contains("Samples: 15"), || text.clone())?;
		c.h.answer("Integral", "Cancel")?;
		w.activate_with("dataquest-menu", "table");
		c.wait("Table", || v.table().is_some_and(|t| t.is_mapped()))?;
		c.h.pump(300);
		c.h.shot("dataquest-struck-table.png")?;
		w.activate_with("dataquest-menu", "graph");
		drag(c, v, &[(2.9, 120.0), (5.0, 120.0), (11.0, 130.0)])?;
		c.wait("second region", || v.region().is_some_and(|r| r.1 < 12.0))?;
		w.activate_with("dataquest-menu", "strike-outside");
		c.wait("outside struck", || struck(0).len() > 14)?;
		w.activate_with("dataquest-menu", "restore-in");
		c.wait("region restored", || !struck(0).contains(&5) && struck(0).contains(&15))?;
		w.activate_with("dataquest-menu", "restore-all");
		c.wait("all restored", || struck(0).is_empty() && plotted() == 20)?;
		// Back over Restore All, Restore, Strike and the Graph view.
		for _ in 0..4 {
			w.activate("undo");
		}
		c.wait("undone", || struck(0) == [4, 5, 6, 7, 8])
	})
}

/// Graph ▸ Show Graph, Graph Title, the variable and data set lists, Window Settings, Autoscale and Zoom, and the
/// options of the graph: each is stored in the page, and the view follows it and Undo.
fn dataquest_graph(c: &Ctx) -> Result<(), String> {
	on_graph(c, "zzdataquest-graph.tns", 3, |t, v| {
		let w = &c.w;
		let run = |command: &str| w.activate_with("dataquest-menu", command);
		let now = || page(&t.doc.borrow()).unwrap_or_default();
		let traced = || -> Vec<String> { v.traces(0).iter().map(|t| t.run().name.clone()).collect() };
		run("graph-title");
		fill(c, "Graph Title", &["Cooling coffee"])?;
		c.wait("title", || now().graphs[0].title == "Cooling coffee")?;
		run("window-settings");
		fill(c, "Window Settings", &["2", "12", "60", "160"])?;
		c.wait("window", || {
			let p = now();
			p.x_axis.and_then(|a| a.range) == Some((2.0, 12.0)) && p.graphs[0].y_axis.range == Some((60.0, 160.0))
		})?;
		c.h.shot("dataquest-window.png")?;
		run("autoscale");
		c.wait("autoscaled", || now().x_axis.and_then(|a| a.range) == Some((0.0, 20.0)))
			.map_err(|e| format!("{e}: {:?}", now().x_axis))?;
		run("zoom-in");
		c.wait("zoomed", || now().x_axis.and_then(|a| a.range) == Some((5.0, 15.0)))?;
		w.activate("undo");
		c.wait("zoom undone", || v.x_range() == Some((0.0, 20.0)))?;
		run("run:run2");
		c.wait("run2", || traced() == ["run2"])?;
		run("run-all");
		c.wait("all runs", || traced() == ["run1", "run2", "run3"])?;
		c.h.shot("dataquest-runs.png")?;
		run("tick-labels");
		c.wait("no tick labels", || !now().tick_labels)?;
		run("tangent");
		c.wait("tangent", || now().tangent)?;
		let [x, y] = at(c, v, 0, 4.0, 110.0)?;
		c.h.xdotool(&["mousemove", &x, &y])?;
		c.h.xdotool(&["click", "1"])?;
		let slope = |s: &String| s.starts_with("Slope: \u{2212}");
		c.wait("slope", || super::common::texts(v.root.upcast_ref()).iter().any(slope))?;
		c.h.shot("dataquest-tangent.png")?;
		c.h.xdotool(&["key", "Right"])?;
		c.wait("next reading", || {
			super::common::texts(v.root.upcast_ref()).contains(&"5 s".to_owned())
		})?;
		run("details");
		c.wait("details hidden", || !v.details_shown())?;
		run("details");
		run("meters");
		c.h.answer("Meter Settings", "Cancel")?;
		run("point-options");
		c.h.answer("Point Options", "OK")?;
		run("derivative-settings");
		c.h.answer("Settings", "OK")?;
		run("autoscale-settings");
		c.h.answer("Autoscale Settings", "OK")?;
		run("examine-settings");
		c.h.answer("Examine", "OK")?;
		check(world(&t.doc.borrow()).derivative_points == 5, || {
			"derivative points".into()
		})
	})
}

/// Analyze ▸ Model asks for a function and its coefficients and draws it; Draw Prediction draws under the pointer;
/// Motion Match and Remove; each analysis is on the page after saving.
fn dataquest_analyze(c: &Ctx) -> Result<(), String> {
	on_graph(c, "zzdataquest-analyze.tns", 1, |t, v| {
		let w = &c.w;
		let run = |command: &str| w.activate_with("dataquest-menu", command);
		let now = || page(&t.doc.borrow()).unwrap_or_default();
		run("model");
		let (d, _) = c.h.dialog("Model", 20)?;
		find_entry(d.upcast_ref())
			.ok_or("no function field")?
			.set_text("a\u{b7}x+b");
		drop(d);
		c.h.answer("Model", "OK")?;
		fill(c, "Set Coefficient Values", &["-4", "0.5", "150", "1"])?;
		let model = HelperKind::Model {
			body: "a\u{b7}x+b".into(),
			coef: vec![("a".into(), -4.0, 0.5), ("b".into(), 150.0, 1.0)],
		};
		c.wait("model stored", || {
			now().graphs[0].helpers.iter().map(|h| &h.kind).eq([&model])
		})?;
		run("fit-natural");
		c.h.answer("Fit: Natural Exponential", "OK")?;
		c.wait("fit stored", || now().graphs[0].helpers.len() == 2)?;
		c.h.shot("dataquest-model.png")?;
		run("remove:0");
		c.wait("model removed", || {
			let h = now().graphs[0].helpers.clone();
			h.len() == 1 && matches!(h[0].kind, HelperKind::Fit { curve: 9, .. })
		})?;
		run("prediction-draw");
		drag(c, v, &[(2.0, 80.0), (4.0, 90.0), (8.0, 100.0), (15.0, 140.0)])?;
		c.wait("prediction stored", || now().graphs[0].prediction.len() > 2)?;
		check(v.region().is_none(), || format!("{:?}", v.region()))?;
		run("match-position");
		c.wait("match", || now().graphs[0].motion.len() > 2)?;
		c.h.shot("dataquest-prediction.png")?;
		run("prediction-clear");
		run("match-remove");
		c.wait("cleared", || {
			let g = &now().graphs[0];
			g.prediction.is_empty() && g.motion.is_empty()
		})?;
		w.activate("undo");
		c.wait("match back", || !now().graphs[0].motion.is_empty())
	})
}

/// The widget of a box that has the label `name`, or stands beside it.
fn field(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
	let labelled = w
		.downcast_ref::<gtk::CheckButton>()
		.is_some_and(|b| b.label().is_some_and(|l| l == name));
	if labelled || w.widget_name() == name {
		return Some(w.clone());
	}
	let mut child = w.first_child();
	while let Some(c) = child {
		if let Some(found) = field(&c, name) {
			return Some(found);
		}
		child = c.next_sibling();
	}
	None
}

/// Sets the texts and check boxes of the box `title` by their labels and accepts it.
fn set_fields(c: &Ctx, title: &str, values: &[(&str, &str)]) -> Result<(), String> {
	let (d, _) = c.h.dialog(title, 20)?;
	for (name, text) in values {
		let f = field(d.upcast_ref(), name).ok_or_else(|| format!("no field {name}"))?;
		if let Some(b) = f.downcast_ref::<gtk::CheckButton>() {
			b.set_active(true);
		} else {
			f.downcast_ref::<gtk::Entry>()
				.ok_or_else(|| format!("{name} is no entry"))?
				.set_text(text);
		}
	}
	drop(d);
	c.h.answer(title, "OK").map(|_| ())
}

/// Data ▸ New Manual Column with generated values, New Calculated Column, typed cells, Column Options and Store Data
/// Set: the calculated column follows every step, and Undo takes each one back.
fn dataquest_columns(c: &Ctx) -> Result<(), String> {
	on_graph(c, "zzdataquest-columns.tns", 2, |t, v| {
		let w = &c.w;
		let run = |command: &str| w.activate_with("dataquest-menu", command);
		let now = || world(&t.doc.borrow());
		let values = |run: usize, name: &str| -> Vec<Option<f64>> {
			let w = now();
			let c = w.runs[run].columns.iter().find(|c| c.name == name);
			c.map(|c| c.values.clone()).unwrap_or_default()
		};
		run("table");
		c.wait("Table", || v.table().is_some_and(|t| t.is_mapped()))?;
		run("new-manual");
		set_fields(
			c,
			"Column Options",
			&[
				("Name:", "Mass"),
				("Units:", "g"),
				("Generate Values", ""),
				("End:", "3"),
				("Increment:", "0.5"),
			],
		)?;
		c.wait("manual column", || {
			values(1, "Mass") == [1.0, 1.5, 2.0, 2.5, 3.0].map(Some)
		})?;
		check(now().runs[0].columns.len() == 3 && values(0, "Mass").is_empty(), || {
			"the other run gets an empty column".into()
		})?;
		run("new-calculated");
		set_fields(c, "Column Options", &[("Name:", "Twice"), ("Expression:", "2Mass")])?;
		c.wait("calculated column", || {
			values(1, "Twice").first() == Some(&Some(2.0)) && values(1, "Twice").get(4) == Some(&Some(6.0))
		})?;
		// The first empty cell of the newest run's Mass: 2 columns and 2 new ones in each run.
		let cells = v.table().ok_or("no table")?;
		c.h.pump(200);
		let entry = {
			let all = entries(cells.upcast_ref());
			// Each row holds a typed cell for either run.
			all.into_iter().nth(5 * 2 + 1).ok_or("no typed cell")?
		};
		entry.grab_focus();
		c.h.xdotool(&["type", "8"])?;
		c.h.xdotool(&["key", "Return"])?;
		c.wait("typed", || values(1, "Mass").get(5) == Some(&Some(8.0)))?;
		c.h.xdotool(&["type", "--", "-1.5"])?;
		c.h.xdotool(&["key", "Return"])?;
		c.wait("the next row", || values(1, "Twice").get(6) == Some(&Some(-3.0)))
			.map_err(|e| format!("{e}: {:?}", values(1, "Mass")))?;
		check(v.table().as_ref() == Some(&cells), || "typing keeps the table".into())?;
		c.h.shot("dataquest-columns.png")?;
		c.h.xdotool(&["type", "x"])?;
		c.h.xdotool(&["key", "Return"])?;
		let (_, text) = c.h.dialog("Table", 20)?;
		check(text.contains("must be a number"), || text.clone())?;
		c.h.answer("Table", "OK")?;
		check(values(1, "Mass").len() == 7, || "no text in the column".into())?;
		let mass = v.listed_columns().into_iter().find(|(n, _)| n == "run2.Mass");
		run(&format!("column:{}", mass.ok_or("Column Options lists no Mass")?.1));
		c.h.dialog("Column Options", 20)?;
		c.h.shot("dataquest-column-options.png")?;
		set_fields(
			c,
			"Column Options",
			&[("Name:", "Load"), ("Apply changes to all Data Sets", "")],
		)?;
		c.wait("renamed", || {
			let w = now();
			w.runs
				.iter()
				.all(|r| r.columns[2].name == "Load" && r.columns[3].formula.as_deref() == Some("2Load"))
		})?;
		check(v.allows("store"), || "Store Data Set with data".into())?;
		run("store");
		c.wait("third run", || now().runs.len() == 3)?;
		check(!v.allows("store") && now().runs[2].columns.len() == 4, || {
			"an empty run is not stored".into()
		})?;
		for _ in 0..4 {
			w.activate("undo");
		}
		c.wait("undone", || {
			now().runs.len() == 2 && now().runs[1].columns[2].name == "Mass" && values(1, "Mass").len() == 5
		})
		.map_err(|e| format!("{e}: {:?}", values(1, "Mass")))
	})
}
