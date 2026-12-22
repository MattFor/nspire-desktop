//! Data Capture ▸ Automatic of a variable that a slider moves.

use super::*;
use nspire_doc::apps::{Slider, SliderEdit};

/// Each value the slider passes goes into a row while it moves, before the slider stores its own; a column bound to a
/// list and a formula follow. One undo takes the rows of a move back.
pub fn editor_lists_live_capture(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Graphs);
	let lists = PaneId { page: 1, ..PANE };
	let column = |column: usize, name: Option<&str>, formula: &str| {
		let formula = Some(formula.to_owned());
		let name = name.map(|n| ListsEdit::SetColumnName {
			column,
			name: Some(n.into()),
		});
		name.into_iter()
			.chain([ListsEdit::SetColumnFormula { column, formula }])
	};
	let edits = column(0, Some("seen"), "=capture('v1,1)").chain(column(1, None, "=a[]*2"));
	let slider = SliderEdit::Add(Box::new(Slider::new("v1")));
	let first = [
		Edit::Slider {
			pane: PANE,
			edit: slider,
		},
		Edit::AddPage {
			at: PageId { problem: 0, page: 1 },
			app: Some(NewApp::Lists),
		},
	];
	for edit in first
		.into_iter()
		.chain(edits.map(|edit| Edit::Lists { pane: lists, edit }))
	{
		doc.apply(edit).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "live-capture.tns", &bytes, |t| t.graphs_view().is_some())?;
	let t = tab(c)?;
	focus_main(c)?;
	let rows = |col: usize| match t.doc.borrow().pane(lists).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns[col].cells.iter().map(|x| x.data.replace('−', "-")).collect(),
		_ => Vec::new(),
	};
	let slider = || t.graphs_view().and_then(|v| v.sliders.controls().pop());
	c.wait("a slider", || slider().is_some())?;
	for _ in 0..3 {
		let before = rows(0).len();
		slider().ok_or("no slider")?.key(gtk::gdk::Key::Left);
		c.wait("the next value", || rows(0).len() > before)
			.map_err(|e| format!("{e}: {:?}", rows(0)))?;
	}
	let seen = ["0.", "-1.", "-2."];
	check(rows(0) == seen, || format!("{:?}", rows(0)))?;
	c.wait("the formula follows", || rows(1) == ["0.", "-2.", "-4."])
		.map_err(|e| format!("{e}: {:?}", rows(1)))?;
	c.h.pump(200);
	check(rows(0) == seen, || format!("at rest: {:?}", rows(0)))?;
	while t.can_undo_redo().0 {
		t.undo();
	}
	c.h.pump(200);
	check(t.doc.borrow().save().is_ok_and(|now| now == bytes), || {
		format!("undone: {:?}", rows(0))
	})?;
	close_unsaved(c)
}
