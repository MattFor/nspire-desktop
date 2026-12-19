//! GUI case for the split-screen table's rows above its start and past its first hundred, and Edit Table Settings.

use gtk::prelude::*;
use nspire_doc::apps::{GraphsEdit, function_table};
use nspire_doc::{Document, Edit, NewApp, PaneId};

use crate::{Ctx, check, focus_main, tab};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// The x of a table row as the table shows it (`−20.`).
fn x_of(row: &str) -> Option<f64> {
	let x = row.split('|').next()?.replace('\u{2212}', "-");
	x.trim_end_matches('.').parse().ok()
}

/// f1 = x^2 beside its table: Up on the first row shows x below the start as TI does, Page Down goes on past the
/// rows the table holds, and Edit Table Settings sets the start and step as one undo step.
pub fn editor_graphs_table_scroll(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("graphs-table-scroll.tns");
	let mut doc = Document::new(NewApp::Graphs);
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: nspire_math::parse("x^2").map_err(|e| e.to_string())?,
		},
	})
	.map_err(|e| e.to_string())?;
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let menu = |cmd: &str| {
		t.set_active(0);
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	// The split rebuilds the page's views: fetch the view each time, the page's or the table's owner.
	let view = || t.graphs_view().or_else(|| t.table_owner());
	let rows = || view().map(|v| v.table_rows()).unwrap_or_default();
	let row = |i: usize| rows().get(i).cloned().unwrap_or_default();
	menu("split-table")?;
	c.wait("table", || {
		t.pane_count() == 2 && row(2) == "0.|0." && row(3) == "1.|1."
	})
	.map_err(|e| format!("{e}; {:?}", rows()))?;
	let g = t.graphs_view().ok_or("no Graphs view")?;
	let table = g.table_widget().ok_or("no table widget")?;
	let first = || x_of(&g.table_rows().get(2).cloned().unwrap_or_default());
	// Up on the first row: the rows above the start come in, x = −1 at the top as in TI (s8, j07).
	table.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("rows above the start", || first() == Some(-40.0))
		.map_err(|e| format!("{e}; {:?}", g.table_rows()))?;
	check(
		g.table_rows().iter().any(|r| r == "\u{2212}1.|1." || r == "-1.|1."),
		|| format!("{:?}", g.table_rows()),
	)?;
	let adj = table.vadjustment();
	check(adj.value() > 0.0, || "the first row x = −1 stays in view".into())?;
	c.h.pump(200);
	c.h.shot("graphs-table-above.png")?;
	// Page Down past the rows the table holds: it moves them on.
	for _ in 0..40 {
		c.h.xdotool(&["key", "Page_Down"])?;
		c.h.pump(20);
	}
	c.wait("rows past the first hundred", || first().is_some_and(|x| x > 100.0))
		.map_err(|e| format!("{e}; {:?}", g.table_rows().get(2)))?;
	let shown: Vec<f64> = g.table_rows().iter().skip(2).filter_map(|r| x_of(r)).collect();
	check(shown.windows(2).all(|p| p[1] - p[0] == 1.0), || {
		format!("steps of 1: {shown:?}")
	})?;
	// Edit Table Settings from the table's own menu: TI's fields and messages, the x at the top of the view as the
	// start (s8, k06), then a start of −2 in steps of 0.5.
	let top = g.table_settings().map(|s| s.0).ok_or("no table")?;
	check(top > 100.0, || format!("start {top} at the top"))?;
	t.set_active(1);
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&"table-settings".to_variant()))
		.map_err(|e| e.to_string())?;
	let (dlg, text) = c.h.dialog("Table", 10)?;
	for label in ["Table Start:", "Table Step:", "Independent:", "Dependent:"] {
		check(text.contains(label), || text.clone())?;
	}
	let field = |name: &str| {
		crate::find_named(dlg.upcast_ref(), name)
			.and_then(|w| w.downcast::<gtk::Entry>().ok())
			.ok_or_else(|| format!("no {name}"))
	};
	let start = field("table-start")?.text();
	check(start == top.to_string() && field("table-step")?.text() == "1", || {
		format!("start {start} for {top}")
	})?;
	let ok = || crate::common::find_button(dlg.upcast_ref(), "OK").ok_or("OK");
	field("table-step")?.set_text("0");
	ok()?.emit_clicked();
	let said = c.h.answer("Error", "OK")?;
	check(
		said.contains("Only real number values are allowed for step size."),
		|| said.clone(),
	)?;
	field("table-start")?.set_text("-2");
	field("table-step")?.set_text("1/2");
	ok()?.emit_clicked();
	let stored = || {
		t.doc
			.borrow()
			.pane(PaneId { pane: 1, ..PANE })
			.ok()
			.and_then(|p| function_table(p.element()))
			.map(|f| (f.start, f.step))
	};
	c.wait("settings stored", || stored() == Some((-2.0, 0.5)))?;
	c.wait("rows from −2", || {
		x_of(&row(2)) == Some(-2.0) && row(2).ends_with("|4.") && row(3).ends_with("|2.25")
	})
	.map_err(|e| format!("{e}; {:?}", &rows()[..4.min(rows().len())]))?;
	check(
		view()
			.and_then(|v| v.table_widget())
			.is_some_and(|tb| tb.vadjustment().value() == 0.0),
		|| "the start row at the top".into(),
	)?;
	c.h.pump(200);
	c.h.shot("graphs-table-settings.png")?;
	w.activate("undo");
	c.wait("settings undone", || stored() == Some((0.0, 1.0)))?;
	c.wait("rows from 0 again", || row(2) == "0.|0.")?;
	// Table ▸ Remove Table from the table's own menu.
	t.set_active(1);
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&"remove-table".to_variant()))
		.map_err(|e| e.to_string())?;
	c.wait("table removed", || t.pane_count() == 1)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
