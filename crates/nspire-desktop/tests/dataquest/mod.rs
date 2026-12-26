//! GUI cases for the menus of a DataQuest page.

pub mod events;
pub mod sensors;
pub mod setup;

use std::time::{Duration, Instant};

use gtk::prelude::*;
use nspire_desktop::ui::dataquest::DataQuestView;
use nspire_doc::apps::{App, DataWorld, HelperKind, METER, Vernier, VernierEdit, data_world};
use nspire_doc::{Document, PaneId};

use super::apps::dataquest_doc;
use super::limits::{cpu, longest_turn};
use super::{Ctx, Test, check, close_documents, find_entry, find_named, focus_main, tab};

pub const TESTS: &[(&str, Test)] = &[
	("dataquest_strike", dataquest_strike),
	("dataquest_graph", dataquest_graph),
	("dataquest_analyze", dataquest_analyze),
	("dataquest_columns", dataquest_columns),
	("dataquest_long_table", dataquest_long_table),
	("dataquest_cell_left", dataquest_cell_left),
	("dataquest_replay", dataquest_replay),
	("dataquest_send", dataquest_send),
	("dataquest_print", dataquest_print),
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
		c.wait("details hidden", || !v.details_shown() && now().details_hidden)?;
		c.w.activate("undo");
		c.wait("details back", || v.details_shown() && !now().details_hidden)?;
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
		let figures = selectable(v.root.upcast_ref()).ok_or("no figures to copy")?;
		figures.grab_focus();
		check(figures.selection_bounds().is_none(), || {
			"the figures are marked when they get the keyboard".into()
		})?;
		c.h.shot("dataquest-model.png")?;
		run("remove:0");
		c.wait("model removed", || {
			let h = now().graphs[0].helpers.clone();
			h.len() == 1 && matches!(h[0].kind, HelperKind::Fit { curve: 9, .. })
		})?;
		// The coefficients that TI's software stores for this run, and the one that it shows.
		let HelperKind::Fit { coef, .. } = now().graphs[0].helpers[0].kind.clone() else {
			return Err("no fit".into());
		};
		check(coef == [125.046368018, 0.966995144], || format!("stored {coef:?}"))?;
		let shown = selectable(v.root.upcast_ref()).ok_or("no figures")?.text();
		check(shown.contains("c: 0.034"), || shown.to_string())?;
		run("prediction-draw");
		drag(c, v, &[(2.0, 80.0), (4.0, 90.0), (8.0, 100.0), (15.0, 140.0)])?;
		c.wait("prediction stored", || now().graphs[0].prediction.len() == 1)?;
		check(v.region().is_none(), || format!("{:?}", v.region()))?;
		run("prediction-draw");
		drag(c, v, &[(2.0, 150.0), (6.0, 140.0), (10.0, 150.0)])?;
		c.wait("second stroke", || now().graphs[0].prediction.len() == 2)?;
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
		c.wait("match back", || !now().graphs[0].motion.is_empty())?;

		// The fit follows the data; with no reading left in its range it has no figures and no line.
		let fit = || now().graphs[0].helpers[0].kind.clone();
		let figures = || match fit() {
			HelperKind::Fit { coef, .. } => coef.len(),
			_ => 0,
		};
		let first = fit();
		drag(c, v, &[(5.1, 120.0), (6.0, 120.0), (9.0, 130.0)])?;
		run("strike-in");
		c.wait("fitted again", || fit() != first && figures() == 2)
			.map_err(|e| format!("{e}: {:?}", fit()))?;
		w.activate("undo");
		c.wait("the first fit", || fit() == first)?;
		drag(c, v, &[(1.0, 100.0), (4.0, 100.0), (20.0, 100.0)])?;
		run("strike-in");
		c.wait("no fit", || figures() == 0)?;
		c.h.shot("dataquest-no-fit.png")?;
		run("restore-all");
		c.wait("the fit is back", || fit() == first)
			.map_err(|e| format!("{e}: {:?}", fit()))
	})
}

/// The first label whose text can be marked.
fn selectable(w: &gtk::Widget) -> Option<gtk::Label> {
	if let Some(l) = w.downcast_ref::<gtk::Label>().filter(|l| l.is_selectable()) {
		return Some(l.clone());
	}
	std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| selectable(&c))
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
		} else if let Some(d) = f.downcast_ref::<gtk::DropDown>() {
			let names = d.model().and_downcast::<gtk::StringList>().ok_or("no list")?;
			let at = (0..names.n_items()).find(|&i| names.string(i).is_some_and(|s| s == *text));
			d.set_selected(at.ok_or_else(|| format!("{name} lists no {text}"))?);
		} else {
			f.downcast_ref::<gtk::Entry>()
				.ok_or_else(|| format!("{name} is no entry"))?
				.set_text(text);
		}
	}
	drop(d);
	c.h.answer(title, "OK").map(|_| ())
}

/// A table of many long columns comes in steps, and Undo takes away only what it must.
fn dataquest_long_table(c: &Ctx) -> Result<(), String> {
	on_graph(c, "zzdataquest-long.tns", 10, |t, v| {
		let w = &c.w;
		let run = |command: &str| w.activate_with("dataquest-menu", command);
		let columns = || v.table().map_or(0, |t| t.columns().n_items());
		for (i, name) in ["Mass", "Load", "Volume"].into_iter().enumerate() {
			run("new-manual");
			let end = ("End:", "2500");
			set_fields(c, "Column Options", &[("Name:", name), ("Generate Values", ""), end])?;
			c.wait("2500 readings", || {
				let w = world(&t.doc.borrow());
				w.runs[9].columns.get(i + 2).is_some_and(|c| c.values.len() == 2500)
			})?;
		}
		// The action itself, and then the longest turn of the window's loop.
		let step = |command: &str, want: u32| {
			let before = cpu();
			match command {
				"undo" => w.activate(command),
				_ => run(command),
			}
			let mut longest = cpu() - before;
			let until = Instant::now() + Duration::from_secs(60);
			while columns() != want && Instant::now() < until {
				longest = longest.max(longest_turn(20));
			}
			longest = longest.max(longest_turn(200));
			check(columns() == want, || format!("{command}: {} columns", columns()))?;
			Ok::<_, String>(longest)
		};
		let table = step("table", 50)?;
		let cells = v.table();
		let (stored, undone) = (step("store", 55)?, step("undo", 50)?);
		println!("longest turn: Table {table:?}, Store {stored:?}, Undo {undone:?}");
		check(v.table() == cells, || "Undo builds the table again".into())?;
		check(table.max(stored).max(undone) < Duration::from_secs(1), || {
			format!("{table:?} {stored:?} {undone:?}")
		})
	})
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
		c.wait("a word in the next row", || {
			let mass = now().runs[1].columns[2].clone();
			mass.texts.get(&7).is_some_and(|t| t == "x") && mass.values[..7] == values(1, "Mass")[..7]
		})?;
		w.activate("undo");
		c.wait("no word", || now().runs[1].columns[2].texts.is_empty())?;
		let mass = v.listed_columns().into_iter().find(|(n, _)| n == "run2.Mass");
		run(&format!("column:{}", mass.ok_or("Column Options lists no Mass")?.1));
		c.h.dialog("Column Options", 20)?;
		c.h.shot("dataquest-column-options.png")?;
		set_fields(
			c,
			"Column Options",
			&[
				("Name:", "Load"),
				("Color:", "Red"),
				("Point Marker:", "Pointer"),
				("Apply changes to all Data Sets", ""),
			],
		)?;
		c.wait("renamed", || {
			let w = now();
			w.runs
				.iter()
				.all(|r| r.columns[2].name == "Load" && r.columns[3].formula.as_deref() == Some("2Load"))
		})?;
		// TI's numbers of Red and of Pointer.
		let load = now().runs[1].columns[2].clone();
		check((load.colour, load.marker) == (12, 10), || format!("{load:?}"))?;
		check(v.allows("store"), || "Store Data Set with data".into())?;
		let columns = || v.table().map(|t| t.columns().n_items());
		let cells = v.table();
		run("store");
		c.wait("third run", || now().runs.len() == 3)?;
		check(v.table() == cells && columns() == Some(12), || {
			format!("a new data set adds its columns to the table: {:?}", columns())
		})?;
		c.h.pump(200);
		c.h.shot("dataquest-stored.png")?;
		check(!v.allows("store") && now().runs[2].columns.len() == 4, || {
			"an empty run is not stored".into()
		})?;
		for _ in 0..4 {
			w.activate("undo");
		}
		let typed = || now().runs.len() == 2 && now().runs[1].columns[2].name == "Mass" && values(1, "Mass").len() == 5;
		c.wait("undone", typed)
			.map_err(|e| format!("{e}: {:?}", values(1, "Mass")))?;

		// A column that the document hides.
		c.wait("8 columns", || columns() == Some(8))?;
		let info = |shown: u8| vec![("tblv/table/tableinfo".to_owned(), format!("431 {shown} 65 0 0"))];
		let set = |shown| {
			let edit = VernierEdit::Page(info(shown));
			t.apply(nspire_doc::Edit::Vernier { pane: PANE, edit });
		};
		set(0);
		c.wait("7 columns", || columns() == Some(7))
			.map_err(|e| format!("{e}: {:?}", columns()))?;
		set(1);
		c.wait("all columns", || columns() == Some(8))?;

		run("new-experiment");
		c.h.answer("Unsaved Data", "No")?;
		c.h.pump(200);
		check(typed(), || "No keeps the data".into())?;
		run("new-experiment");
		c.h.answer("Unsaved Data", "Yes")?;
		c.wait("an empty experiment on Meter", || {
			let runs = now().runs;
			runs.len() == 1 && runs[0].columns.iter().all(|c| c.values.is_empty()) && v.view() == METER
		})?;
		check(columns() != Some(2), || {
			"a table that does not show is built when it does".into()
		})?;
		c.h.shot("dataquest-new-experiment.png")?;
		check(!v.allows("statistics") && v.allows("new-manual"), || {
			"the menu of an empty experiment".into()
		})?;
		for view in ["graph", "table"] {
			run(view);
			c.h.pump(200);
			c.h.shot(&format!("dataquest-new-{view}.png"))?;
		}
		check(columns() == Some(2), || format!("{:?} columns", columns()))?;
		let cells = v.table().ok_or("no table")?;
		let first = entries(cells.upcast_ref())
			.into_iter()
			.next()
			.ok_or("no cell to type into")?;
		let at = first
			.compute_point(&cells, &gtk::graphene::Point::zero())
			.map(|p| p.x());
		check(at.is_some_and(|x| x >= 0.0), || {
			format!("the first column is at {at:?}")
		})?;
		for _ in 0..3 {
			w.activate("undo");
		}
		c.wait("the data back", typed)
	})
}

/// A typed cell is stored once when a click takes the keyboard to the Page Sorter or to another cell, which keeps it.
/// Text that is no number brings TI's message and the old value back. The first value of an experiment changes the menu:
/// the group of Document Tools that the keyboard goes to is made anew just then.
fn dataquest_cell_left(c: &Ctx) -> Result<(), String> {
	on_graph(c, "zzdataquest-left.tns", 2, |t, v| {
		let w = &c.w;
		let run = |command: &str| w.activate_with("dataquest-menu", command);
		let mass = || -> Option<Vec<f64>> {
			let w = world(&t.doc.borrow());
			let c = w.runs[1].columns.iter().find(|c| c.name == "Mass")?;
			Some(c.values.iter().copied().flatten().collect())
		};
		run("table");
		c.wait("Table", || v.table().is_some_and(|t| t.is_mapped()))?;
		run("new-manual");
		set_fields(c, "Column Options", &[("Name:", "Mass")])?;
		c.wait("manual column", || mass().is_some_and(|m| m.is_empty()))?;
		w.show_toolbox("sorter");
		c.h.pump(500);
		// Each row holds a typed cell for either run.
		let cell = |row: usize| -> Result<gtk::Entry, String> {
			let cells = v.table().ok_or("no table")?;
			entries(cells.upcast_ref())
				.into_iter()
				.nth(row * 2 + 1)
				.ok_or("no typed cell".into())
		};
		let type_and_click = |key: &str, to: &gtk::Widget| -> Result<(), String> {
			let b = to.compute_bounds(&w.win).ok_or("not in the window")?;
			let x = (b.x() + b.width() / 2.0).round().to_string();
			let y = (b.y() + b.height() / 2.0).round().to_string();
			c.h.xdotool(&["key", key, "mousemove", &x, &y, "click", "1"]).map(drop)
		};
		let focused = |e: &gtk::Entry| e.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);

		cell(0)?.grab_focus();
		let row = find_named(w.sorter.upcast_ref(), "page:0:0").ok_or("no row")?;
		type_and_click("8", &row)?;
		c.wait("stored from the Page Sorter", || mass() == Some(vec![8.0]))?;
		c.h.pump(300);
		w.activate("undo");
		c.wait("one step back", || mass().is_some_and(|m| m.is_empty()))?;

		cell(0)?.grab_focus();
		type_and_click("9", cell(1)?.upcast_ref())?;
		c.wait("stored from another cell", || mass() == Some(vec![9.0]))?;
		c.h.pump(300);
		check(focused(&cell(1)?), || "the other cell keeps the keyboard".into())?;

		type_and_click("x", cell(2)?.upcast_ref())?;
		c.wait("a word stays in its cell", || {
			cell(1).is_ok_and(|e| e.text() == "x") && mass() == Some(vec![9.0])
		})?;
		w.activate("undo");
		c.wait("the word undone", || cell(1).is_ok_and(|e| e.text().is_empty()))?;

		// Another page and another document take the table away in the same click.
		let here = t.page();
		w.activate("insert-page");
		c.wait("a second page", || t.page() != here)?;
		let away = t.page();
		let other = w.new_document();
		w.show_toolbox("sorter");
		for (key, tab) in [("5", false), ("6", true)] {
			w.show_tab(t);
			t.go_to(here);
			c.wait("the table again", || {
				t.dataquest_view()
					.is_some_and(|v| v.table().is_some_and(|t| t.is_mapped()))
			})?;
			c.h.pump(500);
			focus_main(c)?;
			let row = if tab { 3 } else { 2 };
			let v = t.dataquest_view().ok_or("no view")?;
			let cells = v.table().ok_or("no table")?;
			let from = entries(cells.upcast_ref())
				.into_iter()
				.nth(row * 2 + 1)
				.ok_or("no typed cell")?;
			from.grab_focus();
			let to = if tab {
				other.tab_label.clone().upcast()
			} else {
				find_named(w.sorter.upcast_ref(), "page:0:1").ok_or("no second row")?
			};
			type_and_click(key, &to)?;
			c.wait("away", || {
				if tab {
					w.current_tab().is_some_and(|n| n.root == other.root)
				} else {
					t.page() == away
				}
			})?;
			let want: f64 = key.parse().map_err(|_| "number")?;
			c.wait(&format!("{want} stored"), || {
				mass().is_some_and(|m| m.last() == Some(&want))
			})?;
		}
		close_documents(c, std::slice::from_ref(&t.root));
		w.show_tab(t);
		t.go_to(here);
		c.wait("the table once more", || t.dataquest_view().is_some())?;
		let v = &t.dataquest_view().ok_or("no view")?;

		run("new-experiment");
		c.h.answer("Unsaved Data", "Yes")?;
		let first = || -> Vec<f64> {
			let w = world(&t.doc.borrow());
			w.runs[0].columns[0].values.iter().copied().flatten().collect()
		};
		c.wait("an empty experiment", || first().is_empty() && !v.allows("statistics"))?;
		run("table");
		w.show_toolbox("tools");
		c.h.pump(500);
		let cells = v.table().ok_or("no table")?;
		entries(cells.upcast_ref()).first().ok_or("no typed cell")?.grab_focus();
		let group = || super::focus::tools_group(w.win.upcast_ref()).and_downcast::<gtk::Expander>();
		let old = group().ok_or("no group")?;
		c.h.xdotool(&["key", "7"])?;
		c.h.pump(100);
		check(old.grab_focus(), || "the group takes no focus".into())?;
		c.wait("stored from Document Tools", || first() == [7.0])?;
		check(!old.is_ancestor(&w.win) && group().is_some(), || {
			"the menu did not change".into()
		})
	})
}

/// Experiment ▸ Replay plays the newest run by its base column: the views show the rows due, Pause stops them, Advance
/// One adds a row, and at the end or on Stop Playback all data is back. The document keeps the settings, not the
/// playback.
fn dataquest_replay(c: &Ctx) -> Result<(), String> {
	on_graph(c, "zzdataquest-replay.tns", 2, |t, v| {
		let w = &c.w;
		let run = |command: &str| w.activate_with("dataquest-menu", command);
		let shown = || v.world().runs[1].columns[0].values.len();
		check(!v.allows("replay-pause") && !v.allows("replay-step"), || {
			"Pause without a playback".into()
		})?;
		let settings = || world(&t.doc.borrow()).replay;
		run("replay-advanced");
		set_fields(c, "Advanced Replay Settings", &[("Base Column:", "Row Numbers")])?;
		// The run itself stands for its rows.
		c.wait("rows", || {
			settings().base == settings().run && settings().base.is_some()
		})?;
		run("replay-advanced");
		set_fields(c, "Advanced Replay Settings", &[("Base Column:", "Time")])?;
		c.wait("Time", || settings().newest && settings().base == Some(1431))?;
		run("replay-rate");
		set_fields(c, "Playback Rate", &[("Playback Rate:", "fast"), ("Repeat", "")])?;
		let (_, text) = c.h.dialog("Playback Rate", 20)?;
		check(text.contains("must be a number"), || text.clone())?;
		c.h.answer("Playback Rate", "OK")?;
		set_fields(c, "Playback Rate", &[("Playback Rate:", "0.001")])?;
		c.wait("rate stored", || settings().repeat && settings().rate == 0.001)
			.map_err(|e| format!("{e}: {:?}", settings()))?;

		run("replay-start");
		c.wait("the first row", || shown() == 1)?;
		check(v.world().runs[0].columns[0].values.len() == 20, || {
			"the other run stays".into()
		})?;
		check(!v.allows("replay-step") && !v.allows("replay-advanced"), || {
			"Advance One and Advanced Settings while it plays".into()
		})?;
		let [pause, stop, step] = &v.player;
		check(pause.is_mapped() && !step.is_sensitive(), || "the buttons".into())?;
		pause.emit_clicked();
		check(v.is_paused() && pause.label().is_some_and(|l| l == "Resume"), || {
			"not paused".into()
		})?;
		for _ in 0..4 {
			step.emit_clicked();
		}
		check(shown() == 5, || format!("{} rows", shown()))?;
		// The graph traces run1 on the page.
		let traced = || {
			v.traces(0)
				.iter()
				.map(|t| (t.run().name.clone(), t.points().len()))
				.collect::<Vec<_>>()
		};
		check(traced() == [("run2".to_owned(), 5)], || format!("{:?}", traced()))?;
		c.h.shot("dataquest-replay.png")?;
		let undo = t.doc.borrow().can_undo();
		run("table");
		check(v.is_playing() && shown() == 5, || {
			"another view ends the playback".into()
		})?;
		stop.emit_clicked();
		check(!v.is_playing() && !stop.is_visible() && shown() == 20, || {
			format!("{} rows after Stop", shown())
		})?;
		check(
			undo && world(&t.doc.borrow()).runs[1].columns[0].values.len() == 20,
			|| "the playback reached the document".into(),
		)?;

		// A fast playback starts again at the end, until Repeat is off.
		run("replay-rate");
		set_fields(c, "Playback Rate", &[("Playback Rate:", "100")])?;
		c.wait("rate stored", || settings().rate == 100.0)?;
		run("replay-start");
		c.wait("half of it", || shown() > 10)?;
		c.wait("started again", || shown() < 10)?;
		run("new-run");
		check(!v.is_playing() && world(&t.doc.borrow()).runs.len() == 3, || {
			"a command about the data ends the playback".into()
		})
	})
}

/// Send To puts a page after this one with the data in it: every list in a sheet, a plot of Graph 1's columns, or
/// a scatter plot of each trace. One Undo takes the page away.
fn dataquest_send(c: &Ctx) -> Result<(), String> {
	on_graph(c, "zzdataquest-send.tns", 2, |t, v| {
		let w = &c.w;
		// A problem gets its lists when the data changes.
		for run in ["run:run1", "run:run2"] {
			w.activate_with("dataquest-menu", run);
			drag(c, v, &[(5.1, 120.0), (9.0, 130.0)])?;
			w.activate_with("dataquest-menu", "strike-in");
			w.activate_with("dataquest-menu", "restore-all");
		}
		let sent = PaneId { page: 1, ..PANE };
		let app = || t.doc.borrow().pane(sent).and_then(|p| p.app());
		for command in ["send-lists", "send-datastats", "send-graphs"] {
			w.activate_with("dataquest-menu", command);
			c.wait(command, || t.page().page == 1)?;
			c.h.pump(300);
			c.h.shot(&format!("dataquest-{command}.png"))?;
			match (command, app()) {
				("send-lists", Ok(App::Lists(s))) => {
					let names: Vec<_> = s.columns.iter().filter_map(|c| c.name.as_deref()).collect();
					check(
						names == ["run1.time", "run1.temperature", "run2.time", "run2.temperature"],
						|| format!("{names:?}"),
					)?;
				}
				("send-datastats", Ok(App::DataStats(_))) | ("send-graphs", Ok(App::Graphs(_))) => {}
				other => return Err(format!("{other:?}")),
			}
			w.activate("undo");
			c.wait("one page", || t.page().page == 0 && app().is_err())?;
			c.wait("DataQuest again", || t.dataquest_view().is_some())?;
		}
		Ok(())
	})
}

/// Options ▸ Print All Settings is stored with the page, and Print gives a sheet for each view it names. Collection
/// Setup stores the time between samples and the duration.
fn dataquest_print(c: &Ctx) -> Result<(), String> {
	use gtk::glib;
	on_graph(c, "zzdataquest-print.tns", 1, |t, v| {
		let run = |command: &str| c.w.activate_with("dataquest-menu", command);
		let now = || page(&t.doc.borrow()).unwrap_or_default().print;
		let sheets = || {
			let got = std::rc::Rc::new(std::cell::Cell::new(None));
			let (g, t) = (got.clone(), t.clone());
			glib::spawn_future_local(async move {
				g.set(Some(nspire_desktop::ui::print::sheets(&t).await.len()));
			});
			c.wait("sheets", || got.get().is_some())?;
			Ok::<_, String>(got.get().unwrap_or(0))
		};
		check(now() == 1 && sheets()? == 1, || "the view shown".into())?;
		run("print-all");
		c.wait("every view", || now() == 14)?;
		let n = sheets()?;
		check(n == 3 && v.view() == nspire_doc::apps::GRAPH, || format!("{n} sheets"))?;
		run("print-more");
		c.h.dialog("Print All Settings", 20)?;
		c.h.shot("dataquest-print-settings.png")?;
		c.h.answer("Print All Settings", "Cancel")?;
		run("print-current");
		c.wait("the view shown", || now() == 1)?;

		run("collection-setup");
		set_fields(
			c,
			"Collection Setup",
			&[("Interval (seconds/sample):", "0.5"), ("Duration (seconds):", "60")],
		)?;
		c.wait("stored", || {
			let w = world(&t.doc.borrow());
			w.interval == Some(0.5) && w.duration == Some(60.0)
		})
	})
}
