//! Cut, Copy and Paste of cells: with the keyboard, the Edit menu and other programs' text.

use super::*;

/// Copy moves a formula's relative references and leaves `$` ones, Cut empties the cells, tab-separated text goes in
/// and out, each paste is one undo step, and a size that does not fit gets TI's message.
pub fn editor_lists_clipboard(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	for (column, row, formula, data) in [
		(0, 1, "1", "1"),
		(0, 2, "−2.5", "−2.5"),
		(1, 1, "=a1*2+$a$2", "−0.5"),
		(1, 2, "\"ab\"", "\"ab\""),
	] {
		let cell = Cell {
			row,
			formula: formula.into(),
			data: data.into(),
		};
		let edit = ListsEdit::SetCell { column, cell };
		doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "sheet-clipboard.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	let w = &c.w;
	let shown = |col: usize, row: u32| {
		let sheet = v.sheet();
		let cell = sheet.columns[col].cells.iter().find(|x| x.row == row);
		cell.map(|x| (x.formula.clone(), x.data.clone())).unwrap_or_default()
	};
	let is = |col, row, formula: &str, data: &str| {
		let (formula, data) = (formula.to_owned(), data.to_owned());
		c.wait(
			&format!("{}{row} = {data}", "abcdefghij".as_bytes()[col] as char),
			|| shown(col, row) == (formula.clone(), data.clone()),
		)
		.map_err(|e| format!("{e}: {:?}", shown(col, row)))
	};
	let range = |c0, r0, c1, r1| {
		v.select(Selection {
			anchor: Pos::new(c0, r0),
			cursor: Pos::new(c1, r1),
		});
		v.grid.grab_focus();
	};
	let clipboard = || -> Result<String, String> {
		let got = std::rc::Rc::new(std::cell::RefCell::new(None));
		let put = got.clone();
		w.win
			.clipboard()
			.read_text_async(None::<&gtk::gio::Cancellable>, move |r| {
				*put.borrow_mut() = Some(r.ok().flatten().map(|t| t.to_string()).unwrap_or_default());
			});
		c.wait("clipboard text", || got.borrow().is_some())?;
		Ok(got.take().unwrap_or_default())
	};
	// Ctrl+C on A1:B2, Ctrl+V on D3.
	range(0, 1, 1, 2);
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+c"])?;
	c.wait("the copied cells", || {
		clipboard().is_ok_and(|text| text == "1\t-0.5\n-2.5\t\"ab\"")
	})
	.map_err(|e| format!("{e}: {:?}", clipboard()))?;
	range(3, 3, 3, 3);
	c.h.xdotool(&["key", "ctrl+v"])?;
	is(4, 3, "=d3*2+$a$2", "−0.5")?;
	is(3, 4, "−2.5", "−2.5")?;
	is(4, 4, "\"ab\"", "\"ab\"")?;
	check(v.selection().rect() == (3, 4, 3, 4), || format!("{:?}", v.selection()))?;
	w.activate("undo");
	c.wait("paste undone", || {
		t.lists_view()
			.is_some_and(|v| v.sheet().columns[3].cells.is_empty() && v.sheet().columns[4].cells.is_empty())
	})?;
	let v = t.lists_view().ok_or("lists")?;
	// Edit ▸ Cut empties the cells, one undo step.
	v.select(Selection::at(Pos::new(0, 2)));
	w.update_actions();
	check(
		w.action_enabled("cut") && w.action_enabled("copy") && w.action_enabled("paste"),
		|| "Edit ▸ Cut, Copy and Paste act on cells".into(),
	)?;
	w.activate("cut");
	c.wait("A2 cut", || {
		v.sheet().columns[0].cells.len() == 1 && t.can_undo_redo().0
	})?;
	w.activate("undo");
	c.wait("A2 back", || {
		t.lists_view().is_some_and(|v| v.sheet().columns[0].cells.len() == 2)
	})?;
	let v = t.lists_view().ok_or("lists")?;
	// A file selected beside the sheet takes them only while the Content Explorer has the keyboard last.
	let name = w
		.computer
		.rows()
		.first()
		.map(|r| r.entry.name.clone())
		.ok_or("no files")?;
	w.computer.view.grab_focus();
	w.computer.select_names(&[&name]);
	c.wait("Cut leaves the cells", || !w.action_enabled("cut"))?;
	v.focus();
	c.wait("Cut takes the cells", || w.action_enabled("cut"))?;
	check(w.computer.selected().len() == 1, || {
		"the file is selected no more".into()
	})?;
	// Text of another program: decimals, a minus, a word, an empty field, Windows line ends.
	w.win.clipboard().set_text("4\t-0.5\r\nword\t\r\n");
	v.select(Selection::at(Pos::new(6, 1)));
	w.activate("paste");
	let sheet = || t.lists_view().map(|v| v.sheet());
	let data = |col: usize, row: u32| {
		let cell = sheet().and_then(|s| s.columns[col].cell(row).map(|x| x.data.clone()));
		cell.unwrap_or_default()
	};
	c.wait("pasted text", || {
		data(6, 1) == "4" && data(6, 2) == "\"word\"" && data(7, 1) == "−0.5"
	})
	.map_err(|e| format!("{e}: {:?}", (data(6, 1), data(6, 2), data(7, 1))))?;
	c.h.pump(200);
	c.h.shot("lists-clipboard.png")?;
	// A2:C3 is no multiple of two columns.
	v.select(Selection {
		anchor: Pos::new(0, 2),
		cursor: Pos::new(2, 3),
	});
	v.paste();
	let said = c.h.answer("Cannot Paste", "OK")?;
	check(said.contains("incompatible sizes"), || said.clone())?;
	// Column Z takes the first column only, after TI's question.
	v.select(Selection::at(Pos::new(25, 1)));
	v.paste();
	c.h.answer("Too Many Columns", "OK")?;
	c.wait("Z1", || data(25, 1) == "4")?;
	// A column that takes a cell loses its formula, after TI's question.
	let formula = || sheet().and_then(|s| s.columns[8].formula.clone());
	v.select(Selection::at(Pos::new(8, 0)));
	v.begin_edit(Some("=seq(n,n,1,3)".into()));
	v.end_edit(true);
	c.wait("the column's list", || data(8, 3) == "3")?;
	for (answer, kept) in [("Cancel", true), ("OK", false)] {
		v.select(Selection::at(Pos::new(8, 2)));
		v.begin_edit(Some("7".into()));
		v.end_edit(true);
		c.h.answer("Data Loss", answer)?;
		c.h.pump(200);
		c.wait("the column after the question", || {
			formula().is_some() == kept && data(8, 2) == if kept { "2" } else { "7" }
		})
		.map_err(|e| format!("{e}: {answer}: {:?} {:?}", formula(), data(8, 2)))?;
	}
	check(data(8, 3) == "3", || "the other values stay".into())?;
	close_unsaved(c)
}
