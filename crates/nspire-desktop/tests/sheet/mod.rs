//! Lists & Spreadsheet pages a document can hold but TI never writes, and menu rules that must hold on every path.

use super::*;
use nspire_desktop::model::lists::{Pos, Selection};
use nspire_doc::apps::{App, Cell, ListsEdit};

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

/// Opens `bytes` as `name`; the time until `ready` holds.
fn open_timed(
	c: &Ctx,
	name: &str,
	bytes: &[u8],
	ready: impl Fn(&DocTab) -> bool,
) -> Result<std::time::Duration, String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join(name);
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	let start = std::time::Instant::now();
	w.open_computer_document(path);
	c.h.wait("opened", 300, || {
		w.document_titles().len() == open + 1 && w.current_tab().is_some_and(|t| ready(&t))
	})?;
	Ok(start.elapsed())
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
	let rows = || t.lists_view().and_then(|v| v.table_rows());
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
	fn drop_down(w: &gtk::Widget) -> Option<gtk::DropDown> {
		if let Some(d) = w.downcast_ref::<gtk::DropDown>() {
			return Some(d.clone());
		}
		let mut c = w.first_child();
		while let Some(ch) = c {
			if let Some(d) = drop_down(&ch) {
				return Some(d);
			}
			c = ch.next_sibling();
		}
		None
	}
	let pick = || t.lists_view().and_then(|v| drop_down(v.root.upcast_ref()));
	c.wait("▼ over the empty column", || pick().is_some())
		.map_err(|e| format!("{e}: {:?}", rows()))?;
	pick().ok_or("▼")?.set_selected(1);
	c.wait("f1's column", || row(0) == "x|f1(x):=" && row(4) == "2.|4.")
		.map_err(|e| format!("{e}: {:?}", rows()))?;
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
	// Beside a Graphs pane the item is grey and does nothing: a table there is the Graphs page's split table.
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
	let on = |a: &str| nspire_desktop::ui::lists::enabled(t.lists_view()).any(|(b, on)| a == b && on);
	check(!on("lists-table"), || {
		"Switch to Table is active beside a Graphs pane".into()
	})?;
	t.lists_view().ok_or("lists")?.switch_table(true);
	c.h.pump(300);
	check(rows().is_none() && t.lists_view().is_some(), || {
		"the page switched beside a Graphs pane".into()
	})?;
	check(sheet().as_deref() == Some("5"), || format!("A1 holds {:?}", sheet()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
