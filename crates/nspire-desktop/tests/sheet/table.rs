//! The function table's own menu: Choose, Edit Expression, Delete Column, Resize, and Edit Table Settings with Ask.

use super::*;
use nspire_desktop::ui::functable::{Row, Spot, TableView};
use nspire_doc::apps::{FunctionTable, GraphsEdit, function_table};
use nspire_doc::sym::{VarKind, Variable};

const TABLE: PaneId = PaneId { pane: 1, ..PANE };

/// The split-screen table of a page with f1: each item of its menu changes the document as TI does, as one step.
pub fn editor_lists_table_menu(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let parse = |s: &str| nspire_math::parse(s).map_err(|e| e.to_string());
	let mut doc = Document::new(NewApp::Graphs);
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: parse("x^2+1")?,
		},
	})
	.map_err(|e| e.to_string())?;
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable {
			params: Some("x".into()),
			..Variable::new("g", VarKind::Function, "2*x")
		},
	})
	.map_err(|e| e.to_string())?;
	let path = c.docs.join("table-menu.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let open = w.document_titles().len();
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let table = || t.tables().first().cloned();
	let row = |i: usize| {
		let rows = table().map(|v| v.texts()).unwrap_or_default();
		rows.get(i).cloned().unwrap_or_default()
	};
	let stored = || -> Option<FunctionTable> {
		let doc = t.doc.borrow();
		doc.pane(TABLE).ok().and_then(|p| function_table(p.element()))
	};
	let view = || -> Result<TableView, String> { table().ok_or_else(|| "no table".into()) };
	let menu = |cmd: &str| crate::activate_with(c, "lists-menu", cmd);
	let on = |a: &str| nspire_desktop::ui::lists::enabled(t.lists_view()).any(|(b, on)| a == b && on);
	let keys = |keys: &[&str]| -> Result<(), String> {
		c.h.xdotool(&[&["key", "--delay", "40"], keys].concat())?;
		c.h.pump(150);
		Ok(())
	};
	crate::activate_with(c, "graphs-menu", "split-table")?;
	c.wait("the table", || row(3) == "1.|2.")
		.map_err(|e| format!("{e}: {}", row(3)))?;
	t.set_active(1);
	view()?.grid.grab_focus();
	focus_main(c)?;

	// Edit Expression redefines f1 on the graph beside the table; a wrong text gets TI's message and stays.
	menu("table-edit")?;
	let v = view()?;
	check(v.entry.is_mapped() && v.entry.text() == "x^2+1", || {
		v.entry.text().into()
	})?;
	v.entry.set_text("2*(");
	keys(&["Return"])?;
	c.h.answer("Syntax Error", "OK")?;
	c.wait("the text again", || v.entry.is_mapped() && v.entry.text() == "2*(")?;
	v.entry.set_text("x^2+2");
	v.entry.grab_focus();
	keys(&["Return"])?;
	let drawn = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g.functions.first().map(|f| f.expr.clone()).unwrap_or_default(),
		_ => String::new(),
	};
	c.wait("f1 redefined", || row(1) == "|x^2+2" && row(3) == "1.|3.")
		.map_err(|e| format!("{e}: {} {}", row(1), row(3)))?;
	check(drawn().ends_with("+2"), || format!("the graph draws {}", drawn()))?;
	let spot = view()?.spot();
	check(spot == Spot { col: 1, row: Row::Body }, || {
		format!("cursor at {spot:?}")
	})?;
	c.wait("the table's keyboard", || view().is_ok_and(|v| v.grid.is_focus()))?;
	focus_main(c)?;

	// ▾ on the empty column lists every function; g, without a graph, joins as TI stores it.
	view()?.go(Spot { col: 2, row: Row::Head });
	keys(&["Return"])?;
	keys(&["Down", "Return"])?;
	c.wait("g's column", || row(0) == "x|f1(x):=|g(x):=" && row(3) == "1.|3.|2.")
		.map_err(|e| format!("{e}: {} {}", row(0), row(3)))?;
	check(stored().is_some_and(|s| s.columns[1].colour == 1), || {
		format!("{:?}", stored())
	})?;

	// Resize: Minimize greys itself, Right widens by a character, Enter stores.
	menu("table-min")?;
	c.wait("narrow", || stored().is_some_and(|s| s.columns[1].width == 44))?;
	c.wait("Minimize greys itself", || {
		!on("lists-table-min") && on("lists-table-max")
	})?;
	menu("table-resize")?;
	keys(&["Right", "Right", "Return"])?;
	c.wait("wider", || stored().is_some_and(|s| s.columns[1].width == 60))?;
	c.h.shot("table-split.png")?;

	// Delete Column takes f1 off the table only; x has no column to delete.
	view()?.go(Spot {
		col: 1,
		row: Row::At(0),
	});
	menu("table-delete")?;
	c.wait("f1 deleted", || row(0) == "x|g(x):=")?;
	check(drawn().ends_with("+2"), || "the graph went too".into())?;
	view()?.go(Spot {
		col: 0,
		row: Row::At(0),
	});
	menu("table-delete")?;
	let said = c.h.answer("Selection Error", "OK")?;
	check(said.contains("Invalid selection for command"), || said.clone())?;
	check(!on("lists-table-max") && on("lists-table-min"), || {
		"greying on x".into()
	})?;

	// Independent: Ask takes typed x; the values are approximate, a letter stays one.
	let settings = |independent: u32, dependent: u32| -> Result<(), String> {
		menu("table-settings")?;
		let (dlg, _) = c.h.dialog("Table", 10)?;
		for (name, at) in [("table-independent", independent), ("table-dependent", dependent)] {
			crate::find_named(dlg.upcast_ref(), name)
				.and_then(|w| w.downcast::<gtk::DropDown>().ok())
				.ok_or(name)?
				.set_selected(at);
		}
		crate::common::find_button(dlg.upcast_ref(), "OK")
			.ok_or("OK")?
			.emit_clicked();
		c.h.pump(200);
		view()?.grid.grab_focus();
		focus_main(c)
	};
	settings(1, 0)?;
	c.wait("empty x", || row(2) == "|")?;
	c.h.xdotool(&["type", "--delay", "40", "3"])?;
	keys(&["Return"])?;
	c.h.xdotool(&["type", "--delay", "40", "1/2"])?;
	keys(&["Return"])?;
	c.h.xdotool(&["type", "--delay", "40", "a"])?;
	keys(&["Return"])?;
	// Only the CAS works with a letter.
	let letter = if giac("editor_lists_table_menu") {
		"a|2.*a"
	} else {
		"a|undef"
	};
	c.wait("values at the typed x", || {
		row(2) == "3|6." && row(3) == "1/2|1." && row(4) == letter
	})
	.map_err(|e| format!("{e}: {} {} {}", row(2), row(3), row(4)))?;
	check(
		stored().is_some_and(|s| s.typed == [(1, "3".into()), (2, "1/2".into()), (3, "a".into())]),
		|| format!("{:?}", stored()),
	)?;
	c.h.shot("table-ask.png")?;
	t.undo();
	c.wait("the last x undone", || row(4) == "|" && row(3) == "1/2|1.")?;
	view()?.grid.grab_focus();
	view()?.go(Spot {
		col: 0,
		row: Row::At(0),
	});
	keys(&["Delete"])?;
	c.wait("x cleared", || row(2) == "|" && row(3) == "1/2|1.")?;

	// Dependent: Ask shows a value on Enter and hides it again, also above Table Start.
	settings(0, 1)?;
	c.wait("no values", || row(2) == "0.|" && row(3) == "1.|")
		.map_err(|e| format!("{e}: {} {}", row(2), row(3)))?;
	view()?.go(Spot {
		col: 1,
		row: Row::At(1),
	});
	keys(&["Return"])?;
	c.wait("the value", || row(2) == "0.|" && row(3) == "1.|2.")
		.map_err(|e| format!("{e}: {} {}", row(2), row(3)))?;
	view()?.go(Spot {
		col: 1,
		row: Row::At(-2),
	});
	keys(&["Return"])?;
	c.wait("the value above the start", || row(2) == "−2.|−4." && row(5) == "1.|2.")
		.map_err(|e| format!("{e}: {} {}", row(2), row(5)))?;
	check(
		stored().is_some_and(|s| s.start == -2.0 && s.columns[0].asked == [4, 1]),
		|| format!("{:?}", stored()),
	)?;
	keys(&["Return"])?;
	c.wait("the value hidden", || row(2) == "−2.|" && row(5) == "1.|2.")?;

	// Remove Table keeps the cells of a table that has some (another program's file).
	let pane = t.active_pane();
	let cell = Cell {
		row: 1,
		formula: "7".into(),
		data: "7".into(),
	};
	let edit = ListsEdit::SetCell { column: 0, cell };
	t.apply_from(Edit::Lists { pane, edit }, None);
	menu("remove-table")?;
	c.wait("the cells", || t.lists_view().is_some_and(|v| v.table().is_none()))?;
	let kept = t.lists_view().is_some_and(|v| v.sheet().columns[0].cell(1).is_some());
	check(kept, || "Remove Table took the cells".into())?;
	close_unsaved(c)
}

/// The table of a page with a sequence: n and its terms from the first one, `undef` before it; Edit Expression redefines
/// the sequence itself, with its first terms.
pub fn editor_lists_sequence_table(c: &Ctx) -> Result<(), String> {
	let parse = |s: &str| nspire_math::parse(s).map_err(|e| e.to_string());
	let mut doc = Document::new(NewApp::Graphs);
	let edit = GraphsEdit::SetSequence {
		name: "u1".into(),
		expr: parse("0.5*u1(n-1)+3")?,
		initial: vec![parse("1")?],
		range: nspire_doc::apps::SEQUENCE_RANGE,
	};
	doc.apply(Edit::Graphs { pane: PANE, edit })
		.map_err(|e| e.to_string())?;
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "sequence-table.tns", &bytes, |t| t.graphs_view().is_some())?;
	let t = tab(c)?;
	let row = |i: usize| {
		let rows = t.tables().first().map(|v| v.texts()).unwrap_or_default();
		rows.get(i).cloned().unwrap_or_default()
	};
	let said = |e: String| format!("{e}: {:?}", (0..6).map(&row).collect::<Vec<_>>());
	crate::activate_with(c, "graphs-menu", "split-table")?;
	c.wait("the terms", || {
		row(0) == "n|u1(n):=" && row(2) == "0.|undef" && row(3) == "1.|1." && row(5) == "3.|4.75"
	})
	.map_err(said)?;
	t.set_active(1);
	let v = t.tables().first().cloned().ok_or("no table")?;
	check(
		v.spot()
			== Spot {
				col: 1,
				row: Row::At(1),
			},
		|| format!("{:?}", v.spot()),
	)?;
	v.grid.grab_focus();
	focus_main(c)?;
	c.h.shot("table-sequence.png")?;
	crate::activate_with(c, "lists-menu", "table-edit")?;
	v.entry.set_text("0.5*u1(n-1)+4");
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.wait("u1 redefined", || row(4) == "2.|4.5").map_err(said)?;
	let sequence = match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g.sequences.first().cloned(),
		_ => None,
	};
	check(
		sequence
			.as_ref()
			.is_some_and(|s| s.expr.ends_with("+4") && s.initial == ["1"]),
		|| format!("{sequence:?}"),
	)?;
	close_unsaved(c)
}
