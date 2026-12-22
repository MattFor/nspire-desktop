//! Lists & Spreadsheet pages a document can hold but TI never writes, and menu rules that must hold on every path.

mod clip;
mod context;
mod full_page;
mod live;
mod open_cell;
mod outside;
mod pvalue;
mod regression;
mod rows;
mod summary;
mod table;
mod undo;

use super::*;
use nspire_desktop::model::lists::{Pos, Selection};
use nspire_doc::apps::{App, Cell, ListsEdit};

/// The cases of the files beside this one, a group with its own app.
pub(super) const TESTS: &[(&str, Test)] = &[
	("editor_lists_clipboard", clip::editor_lists_clipboard),
	("editor_lists_row_height", rows::editor_lists_row_height),
	("editor_lists_select_range", rows::editor_lists_select_range),
	("editor_lists_table_menu", table::editor_lists_table_menu),
	("editor_lists_sequence_table", table::editor_lists_sequence_table),
	("editor_lists_shade_p_value", pvalue::editor_lists_shade_p_value),
	("editor_lists_open_cell", open_cell::editor_lists_open_cell),
	("editor_lists_page_moves", open_cell::editor_lists_page_moves),
	(
		"editor_lists_drawn_page_moves",
		open_cell::editor_lists_drawn_page_moves,
	),
	("editor_lists_reads_itself", open_cell::editor_lists_reads_itself),
	("editor_lists_private_letters", open_cell::editor_lists_private_letters),
	("editor_lists_context_menu", context::editor_lists_context_menu),
	("editor_lists_full_page", full_page::editor_lists_full_page),
	("editor_lists_undo", undo::editor_lists_undo),
	("editor_lists_live_capture", live::editor_lists_live_capture),
	("editor_lists_save_regression", regression::editor_lists_save_regression),
	("editor_lists_follows_programs", outside::editor_lists_follows_programs),
	("editor_lists_box_circle", outside::editor_lists_box_circle),
	("editor_lists_summary_plot", summary::editor_lists_summary_plot),
];

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn close_unsaved(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let dirty = w.current_tab().is_some_and(|t| t.dirty());
	w.activate("close-document");
	if dirty {
		c.h.answer("Save Document", "No")?;
	}
	c.h.wait("closed", 60, || w.document_titles().len() + 1 == open)
}

/// Insert ▸ Insert Cell is grey on a column with a column formula. The right-click menu's Insert Cell runs
/// `ListsView::insert`: it must leave the page as the grey main-menu item does.
pub fn editor_lists_insert_cell_in_formula_column(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	let mut edits = vec![ListsEdit::SetColumnFormula {
		column: 0,
		formula: Some("=seq(n,n,1,5)".into()),
	}];
	edits.extend((1..=5u32).map(|row| ListsEdit::SetCell {
		column: 0,
		cell: Cell {
			row,
			formula: row.to_string(),
			data: row.to_string(),
		},
	}));
	for edit in edits {
		doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "sheet-insert-cell.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(0, 2)));
	c.h.pump(100);
	let grey = !nspire_desktop::ui::lists::enabled(Some(v.clone())).any(|(a, on)| a == "lists-insert-cell" && on);
	let page = || {
		t.doc
			.borrow()
			.pane(t.active_pane())
			.map(|p| p.element().to_xml())
			.map_err(|e| e.to_string())
	};
	let before = page()?;
	v.insert();
	c.h.pump(500);
	close_dialogs(c);
	let after = page()?;
	let undo = t.doc.borrow().can_undo();
	drop((v, t));
	close_unsaved(c)?;
	check(grey, || "Insert Cell is active on a formula column".into())?;
	check(before == after, || {
		format!("Insert Cell is grey on A2 but the right-click's insert changed the page (undo step: {undo})")
	})
}

/// Column widths a document can store but TI never writes, u32::MAX on A and 0 on B: the page opens, a cell of
/// each column takes an edit, and Resize Column Width on A stores a width TI allows.
pub fn editor_lists_hostile_widths(c: &Ctx) -> Result<(), String> {
	lists_widths(c, "4294967295")
}

/// The same with 1 000 000 on A.
pub fn editor_lists_wide_column(c: &Ctx) -> Result<(), String> {
	lists_widths(c, "1000000")
}

fn lists_widths(c: &Ctx, a: &str) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	for column in 0..3 {
		let cell = Cell {
			row: 1,
			formula: (column + 1).to_string(),
			data: (column + 1).to_string(),
		};
		doc.apply(Edit::Lists {
			pane: PANE,
			edit: ListsEdit::SetCell { column, cell },
		})
		.map_err(|e| e.to_string())?;
	}
	let mut pkg = nspire_tns::Package::read(&doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.ok_or("Problem1.xml")?;
	let xml = e.xml().map_err(|e| e.to_string())?;
	let mut parts = xml.split("<tb:columnWidth>");
	let mut out = parts.next().ok_or("no columns")?.to_owned();
	for (i, p) in parts.enumerate() {
		let (old, rest) = p.split_once("</tb:columnWidth>").ok_or("columnWidth")?;
		let w = match i {
			0 => a,
			1 => "0",
			_ => old,
		};
		out.push_str(&format!("<tb:columnWidth>{w}</tb:columnWidth>{rest}"));
	}
	check(out.contains(&format!("<tb:columnWidth>{a}<")), || {
		"no width changed".into()
	})?;
	let header = e.cipher_header();
	e.set_xml(&out, header).map_err(|e| e.to_string())?;
	let bytes = pkg.write().map_err(|e| e.to_string())?;
	let took = open_timed(c, "sheet-widths.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	for col in [0, 1] {
		v.select(Selection::at(Pos::new(col, 1)));
		v.begin_edit(None);
		c.h.pump(200);
		v.end_edit(false);
	}
	v.select(Selection::at(Pos::new(0, 1)));
	v.menu("resize-width");
	c.h.pump(100);
	focus_main(c)?;
	c.h.xdotool(&["key", "Left", "Return"])?;
	c.h.pump(300);
	close_dialogs(c);
	let _ = c.h.shot("sheet-widths.png");
	let widths = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns.iter().take(3).map(|c| c.width).collect::<Vec<_>>(),
		_ => Vec::new(),
	};
	drop((v, t));
	close_unsaved(c)?;
	check(
		took < std::time::Duration::from_secs(10) && widths.first().is_some_and(|w| (1..=320).contains(w)),
		|| format!("opened in {took:?}; widths after Resize Column Width {widths:?}"),
	)
}

/// Table ▸ Switch to Table on a problem without functions says so and still switches; Undo takes it back. With f1
/// defined, ▼ over the empty column shows f1 and its values, and Switch to Lists & Spreadsheet brings the cells back.
pub fn editor_lists_switch_table(c: &Ctx) -> Result<(), String> {
	use nspire_doc::sym::{VarKind, Variable};
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let sheet = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s
			.columns
			.first()
			.and_then(|c| c.cells.first())
			.map(|c| c.formula.clone()),
		_ => None,
	};
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(0, 1)));
	v.begin_edit(Some("5".into()));
	v.end_edit(true);
	c.wait("A1", || sheet().as_deref() == Some("5"))?;
	drop(v);
	let rows = || t.tables().first().map(|v| v.texts());
	let row = |i: usize| rows().and_then(|r| r.get(i).cloned()).unwrap_or_default();
	super::activate_with(c, "lists-menu", "switch-table")?;
	c.h.answer("Table", "OK")?;
	c.wait("the table", || rows().is_some())?;
	t.undo();
	c.wait("Undo shows the cells", || t.lists_view().is_some() && rows().is_none())?;
	t.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable {
			params: Some("x".into()),
			..Variable::new("f1", VarKind::Function, "x*x")
		},
	});
	super::activate_with(c, "lists-menu", "switch-table")?;
	c.wait("the table, no message", || rows().is_some())?;
	// Choose on the empty column lists f1; Enter takes it, and the table has the keyboard again.
	let focused = || {
		let on = gtk::prelude::GtkWindowExt::focus(&c.w.win);
		t.tables()
			.first()
			.is_some_and(|v| on.is_some_and(|w| w.is_ancestor(&v.root)))
	};
	t.tables().first().ok_or("no table")?.grid.grab_focus();
	c.wait("the keyboard on the table", focused)?;
	super::activate_with(c, "lists-menu", "table-choose")?;
	c.h.pump(300);
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1's column", || row(0) == "x|f1(x):=" && row(4) == "2.|4.")
		.map_err(|e| format!("{e}: {:?}", rows()))?;
	c.wait("the keyboard on the table again", focused)
		.map_err(|e| format!("{e}, not on {:?}", gtk::prelude::GtkWindowExt::focus(&c.w.win)))?;
	let stored = || {
		let doc = t.doc.borrow();
		doc.pane(PANE)
			.ok()
			.and_then(|p| nspire_doc::apps::function_table(p.element()))
	};
	check(
		stored().is_some_and(|s| s.columns.len() == 1 && s.columns[0].body == "x*x"),
		|| format!("{:?}", stored()),
	)?;
	c.h.pump(200);
	c.h.shot("lists-table.png")?;
	super::activate_with(c, "lists-menu", "switch-lists")?;
	c.wait("the cells again", || t.lists_view().is_some() && rows().is_none())?;
	check(sheet().as_deref() == Some("5"), || format!("A1 holds {:?}", sheet()))?;
	// Beside a Graphs pane the page still has a table of its own, which Ctrl+T on the graph leaves alone.
	let page = PageId { problem: 0, page: 0 };
	t.apply(Edit::SetLayout {
		page,
		layout: nspire_doc::Layout::LEFT_RIGHT,
	});
	t.apply(Edit::InsertApp {
		pane: PaneId { pane: 1, ..PANE },
		app: NewApp::Graphs,
	});
	c.wait("Graphs beside", || t.pane_count() == 2 && t.lists_view().is_some())?;
	super::activate_with(c, "lists-menu", "switch-table")?;
	c.wait("the table beside the graph", || rows().is_some() && t.pane_count() == 2)?;
	t.set_active(1);
	super::activate_with(c, "graphs-menu", "split-table")?;
	c.h.pump(200);
	check(rows().is_some() && t.pane_count() == 2, || "the table went".into())?;
	t.set_active(0);
	super::activate_with(c, "lists-menu", "switch-lists")?;
	c.wait("the cells beside the graph", || rows().is_none() && t.pane_count() == 2)?;
	check(sheet().as_deref() == Some("5"), || format!("A1 holds {:?}", sheet()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
