//! Large documents: what the window builds of them stays small.

use super::*;
use nspire_doc::apps::{Cell, ListsEdit};

/// The cases of this file.
pub(super) const TESTS: &[(&str, Test)] = &[("editor_sorter_full_sheet", editor_sorter_full_sheet)];

/// The Page Sorter's plain picture of a spreadsheet with 2500 rows, beside a program, builds the first rows only, in
/// the right place.
fn editor_sorter_full_sheet(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let mut doc = Document::new(NewApp::Notes);
	let page = PageId { problem: 0, page: 1 };
	let app = Some(NewApp::Lists);
	doc.apply(Edit::AddPage { at: page, app }).map_err(|e| e.to_string())?;
	let cell = |row: u32| ListsEdit::SetCell {
		column: 0,
		cell: Cell {
			row,
			formula: format!("{}", row + 7000),
			data: format!("{}", row + 7000),
		},
	};
	let pane = PaneId {
		problem: 0,
		page: 1,
		pane: 0,
	};
	let edit = ListsEdit::Batch((1..=2500).map(cell).collect());
	doc.apply(Edit::Lists { pane, edit }).map_err(|e| e.to_string())?;
	let layout = nspire_doc::Layout::LEFT_RIGHT;
	doc.apply(Edit::SetLayout { page, layout }).map_err(|e| e.to_string())?;
	let beside = PaneId { pane: 1, ..pane };
	let app = NewApp::PythonEditor {
		name: "p".into(),
		source: String::new(),
	};
	doc.apply(Edit::InsertApp { pane: beside, app })
		.map_err(|e| e.to_string())?;
	let path = c.docs.join("full-sheet.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let open = w.document_titles().len();
	w.show_toolbox("sorter");
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let row = || find_named(w.sorter.upcast_ref(), "page:0:1");
	// The picture of a page comes once the row is in sight.
	let text = || row().map(|r| common::texts(&r).join(" ")).unwrap_or_default();
	let first = || text().contains("7001") && text().contains("7010");
	c.wait("the first rows in the sorter", first)?;
	let text = text();
	w.show_toolbox("explorer");
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	check(!text.contains("7100"), || format!("{} bytes of rows", text.len()))
}
