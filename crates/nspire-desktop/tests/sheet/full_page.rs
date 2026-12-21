//! A page as full as TI allows: 2500 rows from another program, formulas over whole columns and Undo of each step.

use super::*;

/// 2500 pasted rows, a column formula over them, a cell that sums it and a cell that reads that: one typed number brings
/// all of them up to date in one step, and an error stays in its cell. Undo takes each step back.
pub fn editor_lists_full_page(c: &Ctx) -> Result<(), String> {
	let bytes = Document::new(NewApp::Lists).save().map_err(|e| e.to_string())?;
	open_timed(c, "sheet-full.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let data = |col: usize, row: u32| match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns[col].cell(row).map(|x| x.data.clone()).unwrap_or_default(),
		_ => String::new(),
	};
	let is = |col: usize, row: u32, want: &str| {
		c.h.wait(&format!("column {col} row {row} = {want}"), 60, || {
			data(col, row) == want
		})
		.map_err(|e| format!("{e}: {:?}", data(col, row)))
	};
	let enter = |col: i32, row: i32, text: &str| -> Result<(), String> {
		let v = t.lists_view().ok_or("lists")?;
		v.select(Selection::at(Pos::new(col, row)));
		v.begin_edit(Some(text.into()));
		v.end_edit(true);
		Ok(())
	};
	let text: Vec<String> = (1..=2500).map(|i| format!("{i}\t{}.5", 2 * i)).collect();
	c.w.win.clipboard().set_text(&text.join("\r\n"));
	t.lists_view().ok_or("lists")?.select(Selection::at(Pos::new(0, 1)));
	c.w.activate("paste");
	is(1, 2500, "5000.5")?;
	enter(2, 0, "=a[]+b[]")?;
	is(2, 2500, "7500.5")?;
	enter(3, 1, "=sum(c[])+$a$1")?;
	is(3, 1, "9380001.")?;
	enter(3, 2, "=d1-1")?;
	is(3, 2, "9380000.")?;
	enter(3, 3, "=dim(a1)")?;
	c.wait("an error in its cell", || data(3, 3).starts_with("Error: "))?;
	enter(3, 4, "=d4")?;
	is(3, 4, "Error: Circular definition")?;
	let before = nspire_test::CpuInstant::now();
	enter(0, 1, "101")?;
	is(3, 1, "9380201.")?;
	is(3, 2, "9380200.")?;
	check(before.elapsed() < Duration::from_secs(10), || {
		format!("one cell took {:?}", before.elapsed())
	})?;
	c.h.shot("lists-full-page.png")?;
	// One step brought all of them.
	t.undo();
	is(0, 1, "1")?;
	is(3, 2, "9380000.")?;
	for (col, row) in [(3, 4), (3, 3), (3, 2), (3, 1), (2, 2500), (1, 2500)] {
		check(!data(col, row).is_empty(), || {
			format!("column {col} row {row} is empty")
		})?;
		t.undo();
		is(col, row, "")?;
	}
	check(!t.can_undo_redo().0 && !t.dirty(), || "steps are left".into())?;
	close_unsaved(c)
}
