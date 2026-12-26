//! Resize Row Height, Select Formula Range and selecting cells with the mouse.

use super::*;

/// The middle of a cell on the display, from where its editor opens.
fn middle(c: &Ctx, v: &nspire_desktop::ui::lists::ListsView, col: i32, row: i32) -> Result<(String, String), String> {
	let old = v.selection();
	v.select(Selection::at(Pos::new(col, row)));
	v.begin_edit(None);
	let (x, y) = (v.entry.margin_start() as f32 + 12.0, v.entry.margin_top() as f32 + 8.0);
	v.end_edit(false);
	v.select(old);
	let at = v
		.grid
		.compute_point(&c.w.win, &gtk::graphene::Point::new(x, y))
		.ok_or("no point")?;
	Ok((at.x().round().to_string(), at.y().round().to_string()))
}

/// Down on Resize Row Height makes the row taller by one row's height and Enter stores it as one step; rows below
/// move, and the mouse and the keyboard still find their cells.
pub fn editor_lists_row_height(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	for row in 1..=30u32 {
		let cell = Cell {
			row,
			formula: row.to_string(),
			data: row.to_string(),
		};
		let edit = ListsEdit::SetCell { column: 0, cell };
		doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "sheet-heights.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	let on = |v: &nspire_desktop::ui::lists::ListsView| {
		nspire_desktop::ui::lists::enabled(Some(v.clone())).any(|(a, on)| a == "lists-row-height" && on)
	};
	check(!on(&v), || "Resize Row Height is active on a cell".into())?;
	v.select(Selection::at(Pos::new(-1, 2)));
	check(on(&v), || "Resize Row Height is grey on a row".into())?;
	v.grid.grab_focus();
	focus_main(c)?;
	let before = middle(c, &v, 0, 3)?;
	v.select(Selection::at(Pos::new(-1, 2)));
	v.menu("resize-height");
	c.h.xdotool(&["key", "Down", "Down", "Up", "Down", "Return"])?;
	let stored = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.heights.into_iter().collect::<Vec<_>>(),
		_ => Vec::new(),
	};
	c.wait("height stored", || stored() == [(2, 81)])
		.map_err(|e| format!("{e}: {:?}", stored()))?;
	c.h.pump(200);
	c.h.shot("lists-row-height.png")?;
	// A3 is lower now and a click still finds it; End of the page still shows the last row in full.
	let (x, y) = middle(c, &v, 0, 3)?;
	check(
		y.parse::<i32>().unwrap_or(0) > before.1.parse::<i32>().unwrap_or(0) + 20,
		|| format!("A3 at {y}, was at {}", before.1),
	)?;
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	c.wait("A3 selected", || v.selection() == Selection::at(Pos::new(0, 3)))
		.map_err(|e| format!("{e}: {:?}", v.selection()))?;
	v.select(Selection::at(Pos::new(0, 30)));
	v.begin_edit(None);
	let bottom = v.entry.margin_top() + v.entry.height().max(10);
	v.end_edit(false);
	check(bottom <= v.grid.height() + 2, || {
		format!("A30 ends at {bottom} of {}", v.grid.height())
	})?;
	c.w.activate("undo");
	c.wait("height undone", || stored().is_empty())?;
	// Escape leaves the row as it was.
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(-1, 1)));
	v.menu("resize-height");
	v.grid.grab_focus();
	c.h.xdotool(&["key", "Down", "Escape"])?;
	c.h.pump(200);
	check(stored().is_empty(), || format!("{:?}", stored()))?;
	close_unsaved(c)
}

/// Select Formula Range marks cells from the edited one with Shift and the arrows or with the mouse; Enter puts the
/// reference in place of the selected text. A drag over the grid selects cells.
pub fn editor_lists_select_range(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	for (column, row, data) in [(0, 1, "1"), (1, 1, "2"), (0, 2, "3"), (1, 2, "4")] {
		let cell = Cell {
			row,
			formula: data.into(),
			data: data.into(),
		};
		let edit = ListsEdit::SetCell { column, cell };
		doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "sheet-range.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	let data = |col: usize, row: u32| {
		let cell = v.sheet().columns[col].cell(row).map(|x| x.data.clone());
		cell.unwrap_or_default()
	};
	let (a1, b2) = (middle(c, &v, 0, 1)?, middle(c, &v, 1, 2)?);
	let drag = || -> Result<(), String> {
		c.h.xdotool(&["mousemove", &a1.0, &a1.1, "mousedown", "1"])?;
		c.h.pump(60);
		for i in 1..=8 {
			let at = |a: &str, b: &str| {
				let (a, b) = (a.parse::<i32>().unwrap_or(0), b.parse::<i32>().unwrap_or(0));
				(a + (b - a) * i / 8).to_string()
			};
			c.h.xdotool(&["mousemove", &at(&a1.0, &b2.0), &at(&a1.1, &b2.1)])?;
			c.h.pump(20);
		}
		c.h.xdotool(&["mouseup", "1"])?;
		c.h.pump(60);
		Ok(())
	};
	focus_main(c)?;
	drag()?;
	c.wait("A1:B2 dragged", || v.selection().rect() == (0, 1, 1, 2))
		.map_err(|e| format!("{e}: {:?}", v.selection()))?;
	// In a formula: `=sum()` with the parentheses selected.
	v.select(Selection::at(Pos::new(2, 1)));
	v.begin_edit(Some("=sum()".into()));
	v.entry.select_region(4, 6);
	let on = nspire_desktop::ui::lists::enabled(Some(v.clone())).any(|(a, on)| a == "lists-select-range" && on);
	check(on, || "Select Formula Range is grey in a formula".into())?;
	// From the toolbox, whose click takes the keyboard: the edit goes on.
	c.w.show_toolbox("tools");
	let root = c.w.win.upcast_ref::<gtk::Widget>();
	expand_all(root);
	let item = || find_label(root, "3:Select Formula Range").and_then(|l| l.parent()?.downcast::<gtk::Button>().ok());
	c.wait("Select Formula Range in the toolbox", || {
		item().is_some_and(|b| b.is_sensitive())
	})?;
	if let Some(b) = item() {
		b.grab_focus();
		c.h.pump(60);
		b.emit_clicked();
	}
	check(v.entry.text() == "=sum()" && v.entry.is_mapped(), || {
		"the toolbox ended the edit".into()
	})?;
	c.h.xdotool(&["key", "shift+Left", "shift+Left", "Left"])?;
	c.h.pump(100);
	c.h.shot("lists-select-range.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the reference", || v.entry.text() == "=sumc1:a1")
		.map_err(|e| format!("{e}: {:?}", v.entry.text()))?;
	// The same with the mouse, inside the parentheses; Enter then stores the cell.
	v.entry.set_text("=sum()");
	v.entry.set_position(5);
	v.menu("select-range");
	drag()?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the dragged reference", || v.entry.text() == "=sum(a1:b2)")
		.map_err(|e| format!("{e}: {:?}", v.entry.text()))?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the sum", || data(2, 1) == "10")
		.map_err(|e| format!("{e}: {:?}", data(2, 1)))?;
	// Not in a text.
	v.select(Selection::at(Pos::new(3, 2)));
	v.begin_edit(Some("12".into()));
	v.menu("select-range");
	let said = c.h.answer("Selection Error", "OK")?;
	check(said.contains("not beginning with an equals"), || said.clone())?;
	v.end_edit(false);
	drop(v);
	close_unsaved(c)
}
