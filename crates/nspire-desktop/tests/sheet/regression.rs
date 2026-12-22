//! Save RegEqn to: a statistics column stores its function in the problem.

use super::*;
use nspire_desktop::model::lists::FORMULA_ROW;

/// The regression of two columns stores `f1` with its page, as one step; a changed cell changes `f1` and the column
/// that uses it, and Undo takes all of it back.
pub fn editor_lists_save_regression(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	for (row, y) in (1..).zip([3, 5, 7, 9]) {
		for (column, value) in [(0, row), (1, y)] {
			let cell = Cell {
				row,
				formula: value.to_string(),
				data: value.to_string(),
			};
			let edit = ListsEdit::SetCell { column, cell };
			doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
		}
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "regression.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	focus_main(c)?;
	let typed = |col: i32, row: i32, text: &str| -> Result<(), String> {
		let v = t.lists_view().ok_or("no spreadsheet")?;
		v.select(Selection::at(Pos::new(col, row)));
		v.begin_edit(Some(text.into()));
		v.end_edit(true);
		Ok(())
	};
	let f1 = || {
		let doc = t.doc.borrow();
		let f = doc.problem(0).ok()?.variable("f1")?;
		Some((f.params?, f.value))
	};
	let line = |value: &str| Some(("x".to_owned(), value.to_owned()));
	let left = || {
		match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
			Ok(App::Lists(s)) => s
				.columns
				.get(2)
				.map(|c| c.cells.iter().map(|x| x.data.clone()).collect()),
			_ => None,
		}
		.unwrap_or_else(Vec::new)
	};
	typed(
		4,
		FORMULA_ROW,
		"=LinRegMx(a[],b[],1 ): CopyVar Stat.RegEqn,'f1: CopyVar Stat., Stat1.",
	)?;
	c.wait("f1 in the problem", || f1() == line("2.*x+1."))
		.map_err(|e| format!("{e}: {:?}", f1()))?;
	typed(2, FORMULA_ROW, "=b[]-f1(a[])")?;
	c.wait("what the line leaves", || left() == ["0.", "0.", "0.", "0."])
		.map_err(|e| format!("{e}: {:?}", left()))?;
	typed(1, 4, "19")?;
	c.wait("f1 follows the cell", || f1() == line("5.*x+\u{2212}4."))
		.map_err(|e| format!("{e}: {:?}", f1()))?;
	c.wait("so does the column", || {
		left() == ["2.", "\u{2212}1.", "\u{2212}4.", "3."]
	})
	.map_err(|e| format!("{e}: {:?}", left()))?;
	t.undo();
	c.wait("one undo", || {
		f1() == line("2.*x+1.") && left() == ["0.", "0.", "0.", "0."]
	})
	.map_err(|e| format!("{e}: {:?} {:?}", f1(), left()))?;
	close_unsaved(c)
}
