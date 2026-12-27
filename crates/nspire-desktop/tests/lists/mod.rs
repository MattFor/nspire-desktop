//! Lists & Spreadsheet GUI cases (pulled into `gui.rs`).

use super::*;
use nspire_desktop::model::lists::{COLUMN_ROW, FORMULA_ROW, NAME_ROW, Pos, Selection};
use nspire_doc::apps::Spreadsheet;
use nspire_doc::sym::{VarKind, Variable};

fn stored(t: &DocTab) -> Result<Spreadsheet, String> {
	match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::App::Lists(s)) => Ok(s),
		other => Err(format!("{other:?}")),
	}
}

fn data(s: &Spreadsheet, col: usize) -> Vec<(u32, String)> {
	s.columns[col].cells.iter().map(|c| (c.row, c.data.clone())).collect()
}

/// A new page from the application list; typing into cells, a column name, moving with the arrows, Delete,
/// rows and columns inserted and deleted, a column resized, and undo and redo of all of it.
pub fn editor_lists(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	focus_main(c)?;
	c.wait("Press menu page", || w.action_enabled("insert-lists"))?;
	c.h.xdotool(&["key", "4"])?;
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	check(v.selection().cursor == Pos::new(0, 1), || {
		format!("{:?}", v.selection())
	})?;
	focus_main(c)?;
	type_keys(c, "1\r2\r3\r")?;
	c.wait("column A", || {
		stored(&t).is_ok_and(|s| data(&s, 0) == [(1, "1".into()), (2, "2".into()), (3, "3".into())])
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| data(&s, 0))))?;
	check(v.selection().cursor == Pos::new(0, 4), || {
		format!("{:?}", v.selection())
	})?;
	// Up to the name cell: a name.
	for _ in 0..5 {
		c.h.xdotool(&["key", "Up"])?;
	}
	c.h.pump(50);
	check(v.selection().cursor == Pos::new(0, NAME_ROW), || {
		format!("{:?}", v.selection())
	})?;
	type_keys(c, "xs\r")?;
	c.wait("name", || {
		stored(&t).is_ok_and(|s| s.columns[0].name.as_deref() == Some("xs"))
	})?;
	// Enter left the name cell for the formula cell. B1 and B2, then Delete on B1.
	check(v.selection().cursor == Pos::new(0, 0), || {
		format!("{:?}", v.selection())
	})?;
	c.h.xdotool(&["key", "Right", "Down"])?;
	type_keys(c, "\"abc\"\r7\r2+3\r-5\r")?;
	c.wait("column B", || stored(&t).is_ok_and(|s| s.columns[1].cells.len() == 4))?;
	// TI stores a typed entry unevaluated, its own value, in linear form.
	let pairs: Vec<(String, String)> = stored(&t)?.columns[1]
		.cells
		.iter()
		.map(|c| (c.formula.clone(), c.data.clone()))
		.collect();
	let want = ["\"abc\"", "7", "2+3", "−5"].map(|v| (v.to_owned(), v.to_owned()));
	check(pairs == want, || format!("{pairs:?}"))?;
	c.h.shot("lists-1-typed.png")?;
	c.h.xdotool(&["key", "Up", "Up", "Up", "Up", "Delete"])?;
	c.wait("B1 cleared", || {
		stored(&t).is_ok_and(|s| data(&s, 1) == [(2, "7".into()), (3, "2+3".into()), (4, "−5".into())])
	})?;
	// Whole row 1: insert a row before it; column A moves down, its list `xs` gets a void first (TI run 3).
	c.h.xdotool(&["key", "Left", "Left"])?;
	c.h.pump(50);
	check(v.selection().rows(), || format!("{:?}", v.selection()))?;
	v.insert();
	c.wait("row inserted", || {
		stored(&t).is_ok_and(|s| data(&s, 0).get(..2) == Some(&[(1, "_".into()), (2, "1".into())]))
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| data(&s, 0))))?;
	v.delete();
	c.wait("row deleted", || {
		stored(&t).is_ok_and(|s| data(&s, 0).first() == Some(&(1, "1".into())))
	})?;
	// Whole column A: insert a column; the named list moves to B.
	c.h.xdotool(&["key", "Right", "Up", "Up", "Up"])?;
	c.h.pump(50);
	check(v.selection().columns(), || format!("{:?}", v.selection()))?;
	v.insert();
	c.wait("column inserted", || {
		stored(&t).is_ok_and(|s| s.columns[1].name.as_deref() == Some("xs"))
	})?;
	c.h.shot("lists-2-columns.png")?;
	t.undo();
	c.wait("undo", || {
		stored(&t).is_ok_and(|s| s.columns[0].name.as_deref() == Some("xs"))
	})?;
	t.redo();
	c.wait("redo", || {
		stored(&t).is_ok_and(|s| s.columns[1].name.as_deref() == Some("xs"))
	})?;
	let v = t.lists_view().ok_or("lists after redo")?;
	check(v.selection().columns(), || {
		format!("selection kept: {:?}", v.selection())
	})?;
	keep_sample(&t, "lists-grid")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Cell formulas with references, a column formula that reads a list by name, and both computed again when a
/// cell they read changes; the named column is the list variable.
pub fn editor_lists_formulas(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	focus_main(c)?;
	c.wait("Press menu page", || w.action_enabled("insert-lists"))?;
	c.h.xdotool(&["key", "4"])?;
	c.wait("Lists page", || t.lists_view().is_some())?;
	focus_main(c)?;
	type_keys(c, "1\r2\r3\r")?;
	c.wait("column A", || stored(&t).is_ok_and(|s| s.columns[0].cells.len() == 3))?;
	for _ in 0..5 {
		c.h.xdotool(&["key", "Up"])?;
	}
	type_keys(c, "xs\r")?;
	c.wait("name", || {
		stored(&t).is_ok_and(|s| s.columns[0].name.as_deref() == Some("xs"))
	})?;
	let var = || {
		t.doc
			.borrow()
			.problem(0)
			.ok()
			.and_then(|p| p.variable("xs"))
			.map(|v| v.value)
	};
	check(var().as_deref() == Some("{1,2,3}"), || format!("xs: {:?}", var()))?;
	// Column C's formula cell, then D1.
	c.h.xdotool(&["key", "Right", "Right"])?;
	type_keys(c, "=xs*2\r")?;
	c.wait("column formula", || {
		stored(&t).is_ok_and(|s| data(&s, 2) == [(1, "2".into()), (2, "4".into()), (3, "6".into())])
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| data(&s, 2))))?;
	// Enter left the formula cell for C1.
	c.h.xdotool(&["key", "Right"])?;
	type_keys(c, "=a1+10\r")?;
	c.wait("cell formula", || {
		stored(&t).is_ok_and(|s| data(&s, 3) == [(1, "11".into())])
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| data(&s, 3))))?;
	// A1 changes: D1, column C and the list follow, in one step.
	let v = t.lists_view().ok_or("lists")?;
	v.select(nspire_desktop::model::lists::Selection::at(Pos::new(0, 1)));
	type_keys(c, "5\r")?;
	c.wait("recalculated", || {
		stored(&t).is_ok_and(|s| data(&s, 3) == [(1, "15".into())] && s.columns[2].cells[0].data == "10")
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| (data(&s, 2), data(&s, 3)))))?;
	check(var().as_deref() == Some("{5,2,3}"), || format!("xs: {:?}", var()))?;
	c.h.shot("lists-3-formulas.png")?;
	t.undo();
	c.wait("undo", || stored(&t).is_ok_and(|s| data(&s, 3) == [(1, "11".into())]))?;
	check(var().as_deref() == Some("{1,2,3}"), || {
		format!("xs after undo: {:?}", var())
	})?;
	// E1 reads the list by name and follows a change of A3 at once, without Recalculate.
	use nspire_desktop::model::lists::{COLUMN_ROW, ROW_COL, Selection};
	let v = t.lists_view().ok_or("lists after undo")?;
	v.select(Selection::at(Pos::new(4, 1)));
	focus_main(c)?;
	v.focus();
	type_keys(c, "=sum(xs)\r")?;
	c.wait("E1", || stored(&t).is_ok_and(|s| data(&s, 4) == [(1, "6".into())]))
		.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| data(&s, 4))))?;
	v.select(Selection::at(Pos::new(0, 3)));
	type_keys(c, "4\r")?;
	c.wait("E1 follows", || {
		stored(&t).is_ok_and(|s| data(&s, 4) == [(1, "7".into())])
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| data(&s, 4))))?;
	// A row inserted above row 1: D1 moves to D2 and reads A2, where its cell went (TI's Insert Row). The named
	// column A and the formula column C get a void cell in the new row, the cell columns D and E none.
	v.select(Selection::at(Pos::new(ROW_COL, 1)));
	v.insert();
	c.wait("references moved", || {
		stored(&t).is_ok_and(|s| s.columns[3].cell(2).is_some_and(|c| c.formula == "=a2+10"))
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| s.columns[3].cells.clone())))?;
	let row1 = |s: &Spreadsheet| {
		(0..5)
			.map(|i| s.columns[i].cell(1).map(|c| c.formula.clone()))
			.collect::<Vec<_>>()
	};
	let voids = stored(&t).map(|s| row1(&s));
	let want = vec![Some("_".to_owned()), None, Some("_".into()), None, None];
	check(voids.as_ref() == Ok(&want), || format!("row 1: {voids:?}"))?;
	check(var().as_deref() == Some("{_,1,2,4}"), || {
		format!("xs after Insert Row: {:?}", var())
	})?;
	// A column inserted before A: D2 moves to E2 and reads B2, where A2 went.
	v.select(Selection::at(Pos::new(0, COLUMN_ROW)));
	v.insert();
	c.wait("column references moved", || {
		stored(&t).is_ok_and(|s| s.columns[4].cell(2).is_some_and(|c| c.formula == "=b2+10"))
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| s.columns[4].cells.clone())))?;
	c.h.shot("lists-5-moved.png")?;
	keep_sample(&t, "lists-formulas")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// A list stored in a Calculator rewrites the column named after it; a list named in a column is a variable the
/// Calculator reads.
pub fn editor_lists_variables(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	focus_main(c)?;
	type_keys(c, "1\r2\r")?;
	c.wait("column A", || stored(&t).is_ok_and(|s| s.columns[0].cells.len() == 2))?;
	for _ in 0..4 {
		c.h.xdotool(&["key", "Up"])?;
	}
	type_keys(c, "xs\r")?;
	c.wait("name", || {
		stored(&t).is_ok_and(|s| s.columns[0].name.as_deref() == Some("xs"))
	})?;
	// Formulas that read the list: column C by its name, D1 by a cell; E1 reads ys, a Calculator variable.
	c.h.xdotool(&["key", "Right", "Right"])?;
	type_keys(c, "=xs*2\r")?;
	c.h.xdotool(&["key", "Right"])?;
	type_keys(c, "=a1*10\r")?;
	c.h.xdotool(&["key", "Right", "Up"])?;
	type_keys(c, "=sum(ys)\r")?;
	c.wait("formulas", || {
		stored(&t).is_ok_and(|s| {
			data(&s, 2).len() == 2 && data(&s, 3) == [(1, "10".into())] && s.columns[4].cell(1).is_some()
		})
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| (data(&s, 2), data(&s, 3), data(&s, 4)))))?;
	t.insert_page();
	t.insert_app(NewApp::Calculator);
	c.wait("page 1.2", || {
		t.page() == PageId { problem: 0, page: 1 } && t.calc_view().is_some()
	})?;
	let (_, sum) = calc_type(c, "sum(xs)", false)?;
	check(sum == "3", || format!("the Calculator reads the column: {sum}"))?;
	calc_type(c, "xs:={7,8,9}", false)?;
	calc_type(c, "ys:={1,2}", false)?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Lists page again", || t.lists_view().is_some())?;
	c.wait("the column follows", || {
		stored(&t).is_ok_and(|s| data(&s, 0) == [(1, "7".into()), (2, "8".into()), (3, "9".into())])
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| data(&s, 0))))?;
	// The formulas that read it follow too, and so does E1.
	let followed = [(1, "14".into()), (2, "16".into()), (3, "18".into())];
	c.wait("the formulas follow", || {
		stored(&t).is_ok_and(|s| {
			data(&s, 2) == followed && data(&s, 3) == [(1, "70".into())] && data(&s, 4) == [(1, "3".into())]
		})
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| (data(&s, 2), data(&s, 3), data(&s, 4)))))?;
	let v = t.lists_view().ok_or("lists")?;
	check(model_cell(&v.sheet(), 0, 3) == Some("9".into()), || {
		"the view shows the new list".into()
	})?;
	// A second column named after the same list: TI's Link Error, and the column stays unnamed.
	v.select(nspire_desktop::model::lists::Selection::at(Pos::new(1, NAME_ROW)));
	focus_main(c)?;
	type_keys(c, "xs\r")?;
	c.h.answer("Link Error", "OK")?;
	check(stored(&t)?.columns[1].name.is_none(), || "B was named".into())?;
	// The toolbar's Variables menu: Link To gives an empty column the list, Unlink takes its name off.
	v.select(Selection::at(Pos::new(5, FORMULA_ROW)));
	c.h.pump(200);
	w.activate("variables");
	c.wait("the Variables menu", || {
		crate::frame::find_type(v.root.upcast_ref(), "GtkPopoverMenu").is_some_and(|p| {
			let shown = crate::texts(&p);
			["Link To", "Unlink", "xs"].iter().all(|t| shown.iter().any(|s| s == t))
		})
	})?;
	c.h.shot("lists-variables.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	w.activate_with("lists-menu", "link:ys");
	c.wait("the linked column", || {
		stored(&t).is_ok_and(|s| s.columns[5].name.as_deref() == Some("ys") && data(&s, 5).len() == 2)
	})?;
	w.activate_with("lists-menu", "unlink");
	c.wait("no link", || stored(&t).is_ok_and(|s| s.columns[5].name.is_none()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Variables on a cell: Store Var links it to a number, Link To gives it one, and each follows the other with the
/// formulas that read them.
pub fn editor_lists_linked_cells(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	focus_main(c)?;
	type_keys(c, "4\r")?;
	c.h.xdotool(&["key", "Right", "Up"])?;
	type_keys(c, "=a1*10\r=k+1\r")?;
	let cells = |want: &[(usize, u32, &str)]| {
		let shown = |s: Spreadsheet| {
			let at = |&(c, r, _): &(usize, u32, &str)| model_cell(&s, c, r).unwrap_or_default();
			want.iter().map(at).collect::<Vec<_>>()
		};
		let want: Vec<String> = want.iter().map(|w| w.2.to_owned()).collect();
		c.wait("the cells", || stored(&t).map(shown).is_ok_and(|s| s == want))
			.map_err(|e| format!("{e} {want:?}: {:?}", stored(&t).map(shown)))
	};
	cells(&[(1, 1, "40"), (1, 2, "k+1")])?;
	let value = |n: &str| {
		let doc = t.doc.borrow();
		doc.problem(0).ok()?.variable(n).map(|v| v.value)
	};
	let at = |column: i32, row: i32| {
		let v = t.lists_view().ok_or("lists")?;
		v.select(Selection::at(Pos::new(column, row)));
		c.h.pump(100);
		Ok::<_, String>(v)
	};
	at(0, 1)?;
	w.activate_with("lists-menu", "store-var");
	let (d, _) = c.h.dialog("Store Var", 20)?;
	crate::find_entry(d.upcast_ref()).ok_or("no name field")?.set_text("k");
	drop(d);
	c.h.answer("Store Var", "OK")?;
	c.wait("the variable", || value("k").as_deref() == Some("4"))?;
	cells(&[(0, 1, "4"), (1, 1, "40"), (1, 2, "5")])?;
	// A number typed into the cell goes to the variable and to the formulas.
	at(0, 1)?;
	focus_main(c)?;
	type_keys(c, "6\r")?;
	cells(&[(0, 1, "6"), (1, 1, "60"), (1, 2, "7")])?;
	check(value("k").as_deref() == Some("6"), || format!("{:?}", value("k")))?;
	// The Calculator's value goes to the cell and to the formulas.
	t.insert_page();
	t.insert_app(NewApp::Calculator);
	c.wait("page 1.2", || t.calc_view().is_some())?;
	calc_type(c, "k:=2", false)?;
	calc_type(c, "m:=5", false)?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Lists page again", || t.lists_view().is_some())?;
	cells(&[(0, 1, "2"), (1, 1, "20"), (1, 2, "3")])?;
	let v = at(2, 3)?;
	w.activate_with("lists-menu", "link:m");
	cells(&[(2, 3, "5")])?;
	// The menu of a linked cell.
	at(2, 3)?;
	w.activate("variables");
	c.wait("the Variables menu", || {
		crate::frame::find_type(v.root.upcast_ref(), "GtkPopoverMenu").is_some_and(|p| {
			let shown = crate::texts(&p);
			(["Store Var...", "Unlink", "Link To", "k"].iter()).all(|t| shown.iter().any(|s| s == t))
		})
	})?;
	c.h.shot("lists-linked-cells.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	// One page links a number once; TI asks before a value goes over a filled cell.
	at(2, 4)?;
	w.activate_with("lists-menu", "link:k");
	c.h.answer("Link Error", "OK")?;
	at(2, 3)?;
	w.activate_with("lists-menu", "unlink");
	c.wait("no link", || stored(&t).is_ok_and(|s| s.columns[2].linked.is_empty()))?;
	at(1, 1)?;
	w.activate_with("lists-menu", "link:m");
	c.h.answer("Data Loss", "Cancel")?;
	check(stored(&t)?.columns[1].linked.is_empty(), || "B1 was linked".into())?;
	// Store Var keeps a formula, but not one that reads the variable, also through another cell.
	let store = |column: i32, row: i32, name: &str| {
		at(column, row)?;
		w.activate_with("lists-menu", "store-var");
		let (d, _) = c.h.dialog("Store Var", 20)?;
		crate::find_entry(d.upcast_ref()).ok_or("no name field")?.set_text(name);
		drop(d);
		c.h.answer("Store Var", "OK").map(|_| ())
	};
	store(1, 1, "p")?;
	at(3, 1)?;
	focus_main(c)?;
	type_keys(c, "=m\r=d1+1\r")?;
	cells(&[(3, 1, "5"), (3, 2, "6")])?;
	store(3, 2, "m")?;
	c.wait("the variable", || value("m").as_deref() == Some("6"))?;
	cells(&[(3, 1, "6"), (3, 2, "6")])?;
	at(0, 1)?;
	focus_main(c)?;
	type_keys(c, "3\r")?;
	cells(&[(0, 1, "3"), (1, 1, "30")])?;
	c.wait("the variable follows its formula", || {
		value("p").as_deref() == Some("30")
	})?;
	// Text is stored as text, and an error is no value.
	at(4, 1)?;
	focus_main(c)?;
	type_keys(c, "=\"ab\"&\"c\"\r=dim(5)\r")?;
	c.wait("the text and the error", || {
		stored(&t).is_ok_and(|s| (1..=2).all(|r| model_cell(&s, 4, r).is_some_and(|d| !d.is_empty())))
	})?;
	store(4, 1, "q")?;
	let kind = || {
		let doc = t.doc.borrow();
		doc.problem(0).ok()?.variable("q").map(|v| v.kind)
	};
	c.wait("a text variable", || kind() == Some(VarKind::String))
		.map_err(|e| format!("{e}: {:?}", kind()))?;
	at(4, 2)?;
	w.activate_with("lists-menu", "store-var");
	c.h.pump(300);
	check(c.h.window("Store Var").is_none(), || "an error can be stored".into())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Cells and columns typed while the engine is busy read the values of those typed before them.
pub fn editor_lists_typed_meanwhile(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let hold = || busy(c, &t);
	let gate = hold();
	focus_main(c)?;
	type_keys(c, "=2+3\r=a1+1\r=a2+1\r")?;
	// The first one is typed again: the third keeps to the second, which reads the new value.
	c.h.xdotool(&["key", "Up", "Up", "Up"])?;
	type_keys(c, "=4*10\r")?;
	gate.send(()).map_err(|e| e.to_string())?;
	let cells = |from: u32, want: &[&str]| {
		let shown = || {
			let s = stored(&t).ok()?;
			let rows = from..from + want.len() as u32;
			Some(
				rows.map(|r| model_cell(&s, 0, r).unwrap_or_default())
					.collect::<Vec<_>>(),
			)
		};
		c.wait("the cells", || shown().is_some_and(|s| s == want))
			.map_err(|e| format!("{e} {want:?}: {:?}", shown()))
	};
	cells(1, &["40", "41", "42"])?;
	let at = |row: i32| {
		let v = t.lists_view().ok_or("lists")?;
		v.select(Selection::at(Pos::new(0, row)));
		focus_main(c)
	};
	// One has its value, the next still computes, and a third that reads it is typed.
	at(5)?;
	let first = hold();
	type_keys(c, "=2+3\r")?;
	let second = hold();
	type_keys(c, "=a5+1\r")?;
	first.send(()).map_err(|e| e.to_string())?;
	cells(5, &["5"])?;
	type_keys(c, "=a6+1\r")?;
	second.send(()).map_err(|e| e.to_string())?;
	cells(5, &["5", "6", "7"])?;
	// A variable changes while a cell that reads it computes.
	let set = |v: &str| {
		let variable = Variable::new("n", VarKind::Number, v);
		t.apply(Edit::SetVariable { problem: 0, variable })
	};
	set("1");
	at(9)?;
	let gate = hold();
	type_keys(c, "=n*2\r")?;
	set("50");
	c.h.pump(100);
	gate.send(()).map_err(|e| e.to_string())?;
	cells(9, &["100"])?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

fn model_cell(s: &Spreadsheet, col: usize, row: u32) -> Option<String> {
	s.columns.get(col)?.cell(row).map(|c| c.data.clone())
}

/// TI's menu: Generate Sequence, Fill with a relative reference, Go To in the entry line, a List Math item
/// typed into a cell, Maximize and Minimize Column Width, Data Capture's formula and Move Column.
pub fn editor_lists_menus(c: &Ctx) -> Result<(), String> {
	use nspire_desktop::model::lists::Selection;
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	check(w.action_enabled("lists-menu"), || "lists-menu is disabled".into())?;
	let v = t.lists_view().ok_or("lists")?;
	// Data ▸ Generate Sequence in column A: TI's dialog and the formula it writes.
	activate_with(c, "lists-menu", "sequence")?;
	let (dlg, text) = c.h.dialog("Sequence", 10)?;
	check(text.contains("n0:") && text.contains("Ceiling Value:"), || text.clone())?;
	let entry = |label: &str| {
		find_named(dlg.upcast_ref(), label)
			.and_then(|w| w.downcast::<gtk::Entry>().ok())
			.ok_or_else(|| format!("no field {label}"))
	};
	// Enter is OK; a wrong formula says so and the dialog stays, with what was typed.
	entry("Formula: u(n)=")?.set_text("n^");
	entry("nMax:")?.set_text("5");
	c.wait("Sequence is active", || dlg.is_active())?;
	c.h.xdotool(&["key", "Return"])?;
	let text = c.h.answer("Syntax Error", "OK")?;
	check(text.contains("Syntax"), || text.clone())?;
	check(dlg.is_visible() && entry("nMax:")?.text() == "5", || {
		"values lost".into()
	})?;
	// The wrong formula is selected, so typing replaces it.
	let wrong = entry("Formula: u(n)=")?;
	let inside = GtkWindowExt::focus(&dlg).is_some_and(|f| f.is_ancestor(&wrong));
	check(inside && wrong.selection_bounds() == Some((0, 2)), || {
		format!("{:?}, {:?}", GtkWindowExt::focus(&dlg), wrong.selection_bounds())
	})?;
	c.h.shot("lists-sequence-wrong.png")?;
	wrong.set_text("n^2");
	c.h.shot("lists-sequence.png")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	let seq = |s: &Spreadsheet| (s.columns[0].formula.clone(), data(s, 0));
	c.wait("sequence", || {
		stored(&t).is_ok_and(|s| {
			s.columns[0].formula.as_deref() == Some("=seqgen(n^2,n,u,{1,5},{},1)") && data(&s, 0).len() == 5
		})
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| seq(&s))))?;
	// B1 reads A1; Data ▸ Fill over B1:B3 moves the reference down.
	v.select(Selection::at(Pos::new(1, 1)));
	focus_main(c)?;
	type_keys(c, "=a1*10\r")?;
	c.wait("B1", || stored(&t).is_ok_and(|s| data(&s, 1) == [(1, "10".into())]))?;
	v.select(Selection {
		cursor: Pos::new(1, 3),
		anchor: Pos::new(1, 1),
	});
	activate_with(c, "lists-menu", "fill")?;
	let filled = [(1, "10".into()), (2, "40".into()), (3, "90".into())];
	c.wait("filled", || stored(&t).is_ok_and(|s| data(&s, 1) == filled))
		.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| s.columns[1].cells.clone())))?;
	check(
		stored(&t)?.columns[1].cell(3).is_some_and(|c| c.formula == "=a3*10"),
		|| "B3's formula".into(),
	)?;
	// Actions ▸ Go To: the entry line's cell box takes C4.
	activate_with(c, "lists-menu", "goto")?;
	c.h.pump(50);
	type_keys(c, "c4\r")?;
	c.wait("at C4", || v.selection().cursor == Pos::new(2, 4))
		.map_err(|e| format!("{e}: {:?}", v.selection()))?;
	// Data ▸ List Math ▸ Sum of Elements starts a formula; the list goes in the brackets.
	activate_with(c, "lists-menu", "sum(▮)")?;
	c.h.pump(50);
	type_keys(c, "a[]\r")?;
	c.wait("sum", || {
		stored(&t).is_ok_and(|s| {
			s.columns[2]
				.cell(4)
				.is_some_and(|x| x.formula == "=sum(a[])" && x.data == "55")
		})
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| s.columns[2].cells.clone())))?;
	c.h.shot("lists-4-menus.png")?;
	// Actions ▸ Resize ▸ Maximize and Minimize Column Width: TI's 228 and 44.
	activate_with(c, "lists-menu", "max-width")?;
	v.select(Selection::at(Pos::new(1, 1)));
	activate_with(c, "lists-menu", "min-width")?;
	let widths = || stored(&t).map(|s| (s.columns[1].width, s.columns[2].width));
	c.wait("widths", || widths() == Ok((44, 228)))
		.map_err(|e| format!("{e}: {:?}", widths()))?;
	// Data ▸ Data Capture ▸ Manual: TI's text in D's formula cell with `var` selected, stored with TI's quote mark.
	v.select(Selection::at(Pos::new(3, 2)));
	activate_with(c, "lists-menu", "capture:0")?;
	c.h.pump(50);
	type_keys(c, "xs\r")?;
	c.wait("capture formula", || {
		stored(&t)
			.is_ok_and(|s| s.columns[3].formula.as_deref() == Some("=capture('xs,0)") && s.columns[3].cells.is_empty())
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| s.columns[3].formula.clone())))?;
	c.h.shot("lists-9-resize-capture.png")?;
	// Actions ▸ Move Column on B, Right twice, Enter: B goes after D with its cells and width (TI run 5).
	v.select(Selection::at(Pos::new(1, 1)));
	activate_with(c, "lists-menu", "move-column")?;
	focus_main(c)?;
	v.focus();
	c.h.xdotool(&["key", "Right", "Right"])?;
	c.h.pump(50);
	c.h.shot("lists-10-move-column.png")?;
	c.h.xdotool(&["key", "Return"])?;
	let order = |s: &Spreadsheet| {
		let f = |i: usize| {
			s.columns[i]
				.formula
				.clone()
				.or_else(|| s.columns[i].cell(1).map(|c| c.formula.clone()))
		};
		(f(1), f(2), f(3), s.columns[3].width)
	};
	let want = (None, Some("=capture('xs,0)".to_owned()), Some("=a1*10".to_owned()), 44);
	c.wait("moved", || stored(&t).is_ok_and(|s| order(&s) == want))
		.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| order(&s))))?;
	// A click elsewhere ends Move Column: typing then edits the cell, and no column moves.
	activate_with(c, "lists-menu", "move-column")?;
	v.select(Selection::at(Pos::new(4, 1)));
	focus_main(c)?;
	v.focus();
	type_keys(c, "5\r")?;
	c.wait("E1 typed", || {
		stored(&t).is_ok_and(|s| model_cell(&s, 4, 1).as_deref() == Some("5"))
	})?;
	check(stored(&t).is_ok_and(|s| order(&s) == want), || "a column moved".into())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Actions ▸ Sort: TI's dialog over a selected column, ascending; then two columns by the first, descending, where a
/// formula keeps only its value after TI's question.
pub fn editor_lists_sort(c: &Ctx) -> Result<(), String> {
	use nspire_desktop::model::lists::COLUMN_ROW;
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	focus_main(c)?;
	type_keys(c, "3\r1\r2\r")?;
	c.wait("column A", || stored(&t).is_ok_and(|s| s.columns[0].cells.len() == 3))?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(0, COLUMN_ROW)));
	activate_with(c, "lists-menu", "sort")?;
	let (dlg, text) = c.h.dialog("Sort", 10)?;
	check(text.contains("Range:") && text.contains("Sort By:"), || text.clone())?;
	let range = find_named(dlg.upcast_ref(), "Range:").and_then(|w| w.downcast::<gtk::Label>().ok());
	check(range.is_some_and(|l| l.text() == "a[]"), || "Range: a[]".into())?;
	c.h.shot("lists-6-sort.png")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	let up = [(1, "1".into()), (2, "2".into()), (3, "3".into())];
	c.wait("sorted", || stored(&t).is_ok_and(|s| data(&s, 0) == up))
		.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| data(&s, 0))))?;
	// B reads A: sorting A:B descending keeps B's values only.
	v.select(Selection::at(Pos::new(1, 1)));
	focus_main(c)?;
	type_keys(c, "=a1*10\r7\r8\r")?;
	c.wait("column B", || {
		stored(&t).is_ok_and(|s| data(&s, 1) == [(1, "10".into()), (2, "7".into()), (3, "8".into())])
	})?;
	v.select(Selection {
		cursor: Pos::new(1, COLUMN_ROW),
		anchor: Pos::new(0, COLUMN_ROW),
	});
	activate_with(c, "lists-menu", "sort")?;
	let (dlg, _) = c.h.dialog("Sort", 10)?;
	let pick = |label: &str, at: u32| {
		find_named(dlg.upcast_ref(), label)
			.and_then(|w| w.downcast::<gtk::DropDown>().ok())
			.map(|d| d.set_selected(at))
			.ok_or_else(|| format!("no field {label}"))
	};
	pick("Sort By:", 0)?;
	pick("Sort:", 1)?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.h.answer("Sort", "OK")?;
	let down = |s: &Spreadsheet| {
		(
			data(s, 0),
			s.columns[1].cells.iter().map(|x| x.formula.clone()).collect::<Vec<_>>(),
		)
	};
	let want = (
		vec![(1, "3".into()), (2, "2".into()), (3, "1".into())],
		vec!["8".to_owned(), "7".into(), "10".into()],
	);
	c.wait("sorted down", || stored(&t).is_ok_and(|s| down(&s) == want))
		.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| down(&s))))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Statistics ▸ Stat Calculations ▸ One-Variable Statistics from B1 on column A named xs: TI's run 4 output, labels in
/// C and the column formula `=OneVar(xs,1): CopyVar Stat., Stat1.` with its values in D.
pub fn editor_lists_statistics(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(0, NAME_ROW)));
	focus_main(c)?;
	type_keys(c, "xs\r")?;
	c.wait("name xs", || {
		stored(&t).is_ok_and(|s| s.columns[0].name.as_deref() == Some("xs"))
	})?;
	v.select(Selection::at(Pos::new(0, 1)));
	focus_main(c)?;
	type_keys(c, "1\r2\r3\r4\r")?;
	c.wait("column A", || stored(&t).is_ok_and(|s| s.columns[0].cells.len() == 4))?;
	v.select(Selection::at(Pos::new(1, 1)));
	activate_with(c, "lists-menu", "stat:OneVar")?;
	c.h.answer("One-Variable Statistics", "OK")?;
	let (dlg, text) = c.h.dialog("One-Variable Statistics", 10)?;
	check(text.contains("X1 List:") && text.contains("1st Result Column:"), || {
		text.clone()
	})?;
	let entry = |label: &str| {
		let w = find_named(dlg.upcast_ref(), label).ok_or_else(|| format!("no field {label}"))?;
		w.clone()
			.downcast::<gtk::Entry>()
			.ok()
			.or_else(|| w.first_child().and_then(|c| c.downcast::<gtk::Entry>().ok()))
			.ok_or_else(|| format!("{label} is not an entry"))
	};
	// TI's defaults: the cursor's column and the next.
	check(entry("X1 List:")?.text() == "b[]", || "X1 List: b[]".into())?;
	check(entry("1st Result Column:")?.text() == "c[]", || {
		"1st Result Column: c[]".into()
	})?;
	entry("X1 List:")?.set_text("xs");
	c.h.shot("lists-7-onevar.png")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	let formula = "=OneVar(xs,1): CopyVar Stat., Stat1.";
	let done = |s: &Spreadsheet| {
		s.columns.len() > 3
			&& s.columns[3].formula.as_deref() == Some(formula)
			&& data(s, 2).first().is_some_and(|x| x.1 == "\"Title\"")
			&& data(s, 3).get(..2) == Some(&[(1, "\"One-Variable Statistics\"".into()), (2, "2.5".into())])
	};
	c.wait("output columns", || stored(&t).is_ok_and(|s| done(&s)))
		.map_err(|e| {
			format!(
				"{e}: {:?}",
				stored(&t).map(|s| (
					s.columns.get(3).map(|c| c.formula.clone()),
					s.columns.iter().map(|c| c.cells.len()).collect::<Vec<_>>()
				))
			)
		})?;
	c.h.shot("lists-8-onevar-output.png")?;
	// The problem holds stat. and its Stat1. copy, as TI's run 4 saves them.
	let names = || {
		let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
		vars.into_iter().map(|v| v.name).collect::<Vec<_>>()
	};
	check(
		names().iter().any(|n| n == "stat1.n") && names().iter().any(|n| n == "stat.\u{F003}"),
		|| names().join(" "),
	)?;
	// Again from A1: the list field starts on its letter, named or not, and the output right of it, over C (TI
	// run 5): TI's Data Loss question; No keeps the columns.
	v.select(Selection::at(Pos::new(0, 1)));
	activate_with(c, "lists-menu", "stat:OneVar")?;
	c.h.answer("One-Variable Statistics", "OK")?;
	let (dlg, _) = c.h.dialog("One-Variable Statistics", 10)?;
	let field = |label: &str| {
		let w = find_named(dlg.upcast_ref(), label)?;
		w.clone()
			.downcast::<gtk::Entry>()
			.ok()
			.or_else(|| w.first_child()?.downcast::<gtk::Entry>().ok())
	};
	let texts = (
		field("X1 List:").map(|e| e.text().to_string()),
		field("1st Result Column:").map(|e| e.text().to_string()),
	);
	check(texts == (Some("a[]".into()), Some("b[]".into())), || {
		format!("{texts:?}")
	})?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	let text = c.h.answer("Data Loss", "Cancel")?;
	check(text.contains("may overwrite data"), || text.clone())?;
	check(
		stored(&t).is_ok_and(|s| s.columns[3].formula.as_deref() == Some(formula)),
		|| "D kept".into(),
	)?;
	// The column follows its list: a fifth value changes n.
	v.select(Selection::at(Pos::new(0, 5)));
	focus_main(c)?;
	type_keys(c, "10\r")?;
	c.wait("n follows", || {
		stored(&t).is_ok_and(|s| data(&s, 3).get(6).is_some_and(|x| x.1 == "5."))
	})
	.map_err(|e| format!("{e}: {:?}", stored(&t).map(|s| data(&s, 3))))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Data ▸ Quick Graph: an unnamed column gives TI's error; two named columns split the page with a Data & Statistics
/// scatter plot of them.
pub fn editor_lists_quick_graph(c: &Ctx) -> Result<(), String> {
	use nspire_desktop::model::lists::COLUMN_ROW;
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	for (col, name, cells) in [(0, "xs", "1\r2\r3\r4\r"), (1, "ys", "2\r4\r5\r8\r")] {
		v.select(Selection::at(Pos::new(col, NAME_ROW)));
		focus_main(c)?;
		type_keys(c, &format!("{name}\r"))?;
		v.select(Selection::at(Pos::new(col, 1)));
		focus_main(c)?;
		type_keys(c, cells)?;
		c.wait(name, || {
			stored(&t).is_ok_and(|s| s.columns.get(col as usize).is_some_and(|x| x.cells.len() == 4))
		})?;
	}
	v.select(Selection::at(Pos::new(2, COLUMN_ROW)));
	activate_with(c, "lists-menu", "quick-graph")?;
	let text = c.h.answer("Quick Graph", "OK")?;
	check(
		text.contains("The left hand column of the selection must be named."),
		|| text.clone(),
	)?;
	v.select(Selection {
		cursor: Pos::new(1, COLUMN_ROW),
		anchor: Pos::new(0, COLUMN_ROW),
	});
	activate_with(c, "lists-menu", "quick-graph")?;
	c.wait("Data & Statistics pane", || t.pane_count() == 2)?;
	c.h.shot("lists-9-quick-graph.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Data ▸ Fill over whole columns A to Z, first with a value, then with a formula: 64 999 cells each. The store,
/// commit included, stays short; the formulas compute on the CAS thread.
pub fn editor_lists_fill_page(c: &Ctx) -> Result<(), String> {
	use nspire_desktop::model::lists::COLUMN_ROW;
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	let columns = |a: i32, b: i32| Selection {
		cursor: Pos::new(a, COLUMN_ROW),
		anchor: Pos::new(b, COLUMN_ROW),
	};
	for (text, last, check_cell) in [("7\r", 25, "7"), ("=2*3\r", 25, "6")] {
		v.select(Selection::at(Pos::new(0, 1)));
		focus_main(c)?;
		type_keys(c, text)?;
		c.wait("A1", || {
			stored(&t).is_ok_and(|s| s.columns[0].cells.first().is_some_and(|x| x.data == check_cell))
		})?;
		v.select(columns(0, last));
		let start = std::time::Instant::now();
		activate_with(c, "lists-menu", "fill")?;
		let menu = start.elapsed();
		let full = |s: &Spreadsheet| {
			s.columns[..=last as usize]
				.iter()
				.all(|col| col.cells.len() == 2500 && col.cells.iter().all(|x| x.data == check_cell))
		};
		c.h.wait("filled", 300, || stored(&t).is_ok_and(|s| full(&s)))?;
		let all = start.elapsed();
		eprintln!(
			"fill {text:?} over {} columns: menu item {menu:?}, stored {all:?}",
			last + 1
		);
		// The bound is the whole store, the commit on the GUI thread included (1.1 s and 2.4 s on an idle PC).
		check(all < std::time::Duration::from_secs(60), || {
			format!("stored in {all:?}")
		})?;
	}
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Data ▸ Data Capture ▸ Automatic as TI run 6: the formula with `var` selected, stored as `=capture('v,1)`; it
/// records v's value at once and then each new value a Calculator page stores; the same value and Undo record
/// nothing.
pub fn editor_lists_capture(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "v:=1", false)?;
	t.insert_page();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	activate_with(c, "lists-menu", "capture:1")?;
	c.h.pump(50);
	check(v.entry.text() == "=capture(var,1)", || v.entry.text().to_string())?;
	check(v.entry.selection_bounds() == Some((9, 12)), || {
		format!("{:?}", v.entry.selection_bounds())
	})?;
	c.h.shot("lists-capture-var.png")?;
	type_keys(c, "v\r")?;
	let column = |t: &DocTab| match t.doc.borrow().pane(pane(0, 1, 0)).and_then(|p| p.app()) {
		Ok(nspire_doc::App::Lists(s)) => Some((s.columns[0].formula.clone(), data(&s, 0))),
		_ => None,
	};
	let want = |values: &[&str]| {
		let cells = (1..).zip(values).map(|(r, v)| (r, (*v).to_owned())).collect();
		Some((Some("=capture('v,1)".to_owned()), cells))
	};
	c.wait("v recorded at once", || column(&t) == want(&["1"]))
		.map_err(|e| format!("{e}: {:?}", column(&t)))?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Calculator again", || t.calc_view().is_some())?;
	calc_type(c, "v:=2", false)?;
	calc_type(c, "v:=2", false)?;
	calc_type(c, "v:=5", false)?;
	c.wait("1, 2, 5", || column(&t) == want(&["1", "2", "5"]))
		.map_err(|e| format!("{e}: {:?}", column(&t)))?;
	t.undo();
	c.h.pump(200);
	check(column(&t) == want(&["1", "2"]), || format!("undo: {:?}", column(&t)))?;
	// Manual in B: Enter records nothing; each Ctrl+. records v, also the same value; A (Automatic) stays.
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("Lists again", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(1, 1)));
	activate_with(c, "lists-menu", "capture:0")?;
	c.h.pump(50);
	type_keys(c, "v\r")?;
	let b = |t: &DocTab| match t.doc.borrow().pane(pane(0, 1, 0)).and_then(|p| p.app()) {
		Ok(nspire_doc::App::Lists(s)) => (s.columns[1].formula.clone(), data(&s, 1), data(&s, 0).len()),
		_ => (None, Vec::new(), 0),
	};
	let manual = |n: u32| {
		let cells = (1..=n).map(|r| (r, "5".to_owned())).collect();
		(Some("=capture('v,0)".to_owned()), cells, 2)
	};
	c.wait("Manual stored", || b(&t) == manual(0))
		.map_err(|e| format!("{e}: {:?}", b(&t)))?;
	focus_main(c)?;
	v.focus();
	c.h.xdotool(&["key", "ctrl+period"])?;
	c.wait("Ctrl+. once", || b(&t) == manual(1))
		.map_err(|e| format!("{e}: {:?}", b(&t)))?;
	c.h.xdotool(&["key", "ctrl+period"])?;
	c.wait("Ctrl+. twice", || b(&t) == manual(2))
		.map_err(|e| format!("{e}: {:?}", b(&t)))?;
	// From another page of the problem too.
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("the Calculator for Ctrl+.", || t.calc_view().is_some())?;
	t.focus_page();
	c.h.xdotool(&["key", "ctrl+period"])?;
	c.wait("Ctrl+. on the Calculator", || b(&t) == manual(3))
		.map_err(|e| format!("{e}: {:?}", b(&t)))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Actions ▸ Resize ▸ Resize Column Width: Right three times and Enter widens A from 68 to 92 as one undo step (TI run
/// 6); Escape and a click elsewhere store nothing; two selected columns leave the item without effect.
pub fn editor_lists_resize(c: &Ctx) -> Result<(), String> {
	use nspire_desktop::model::lists::COLUMN_ROW;
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	let width = |col: usize| stored(&t).map(|s| s.columns.get(col).map_or(0, |c| c.width));
	let start = width(0)?;
	check(start == 68, || format!("A starts at {start}"))?;
	activate_with(c, "lists-menu", "resize-width")?;
	check(v.selection() == Selection::at(Pos::new(0, COLUMN_ROW)), || {
		format!("{:?}", v.selection())
	})?;
	focus_main(c)?;
	v.focus();
	c.h.xdotool(&["key", "Right", "Right", "Right"])?;
	c.h.pump(50);
	c.h.shot("lists-resize-width.png")?;
	check(width(0) == Ok(68), || "stored before Enter".into())?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("92", || width(0) == Ok(92))
		.map_err(|e| format!("{e}: {:?}", width(0)))?;
	t.undo();
	c.wait("undo", || width(0) == Ok(68))
		.map_err(|e| format!("{e}: {:?}", width(0)))?;
	t.redo();
	c.wait("redo", || width(0) == Ok(92))?;
	// Undo and redo draw the page again: a new view.
	let v = t.lists_view().ok_or("lists")?;
	// Escape restores; a click elsewhere ends the mode; then arrows move the cursor again.
	activate_with(c, "lists-menu", "resize-width")?;
	focus_main(c)?;
	v.focus();
	c.h.xdotool(&["key", "Left", "Escape"])?;
	c.h.pump(50);
	check(v.selection() == Selection::at(Pos::new(0, COLUMN_ROW)), || {
		format!("after Escape {:?}", v.selection())
	})?;
	activate_with(c, "lists-menu", "resize-width")?;
	v.select(Selection::at(Pos::new(1, 1)));
	focus_main(c)?;
	v.focus();
	c.h.xdotool(&["key", "Left"])?;
	c.wait("Left moves", || v.selection() == Selection::at(Pos::new(0, 1)))
		.map_err(|e| format!("{e}: {:?}", v.selection()))?;
	check(width(0) == Ok(92) && width(1) == Ok(68), || {
		format!("{:?} {:?}", width(0), width(1))
	})?;
	// Two columns selected: TI greys Resize; here it does nothing.
	v.select(Selection {
		cursor: Pos::new(1, COLUMN_ROW),
		anchor: Pos::new(0, COLUMN_ROW),
	});
	activate_with(c, "lists-menu", "min-width")?;
	activate_with(c, "lists-menu", "resize-width")?;
	focus_main(c)?;
	v.focus();
	c.h.xdotool(&["key", "Right", "Return"])?;
	c.h.pump(50);
	check(width(0) == Ok(92) && width(1) == Ok(68), || {
		format!("{:?} {:?}", width(0), width(1))
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Menu items that do not apply to the selection are grey, as TI's (facts "Enable rules"): the Document Tools items on
/// a cell, on two columns (Shift+Right from a column), on a row and while a cell is edited, after each change.
pub fn editor_lists_greying(c: &Ctx) -> Result<(), String> {
	use nspire_desktop::model::lists::{COLUMN_ROW, ROW_COL};
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	w.show_toolbox("tools");
	let root = w.win.upcast_ref::<gtk::Widget>();
	expand_all(root);
	let items = [
		"1:Resize Column Width",
		"1:Insert Cell",
		"2:Insert Row",
		"3:Fill",
		"1:Normal Pdf...",
		"1:One-Variable Statistics...",
		"4:Convert Matrix to List",
	];
	let shown = || -> Result<String, String> {
		items
			.iter()
			.map(|l| {
				let item = find_label(root, l).ok_or_else(|| format!("no {l}"))?;
				Ok(if item.is_sensitive() { '1' } else { '0' })
			})
			.collect()
	};
	let expect = |c: &Ctx, kind: &str, want: &str| {
		c.wait(kind, || shown().is_ok_and(|s| s == want))
			.map_err(|e| format!("{e}: {:?}", shown()))
	};
	v.select(Selection::at(Pos::new(1, 2)));
	expect(c, "cell", "1111110")?;
	v.select(Selection::at(Pos::new(0, COLUMN_ROW)));
	focus_main(c)?;
	v.focus();
	c.h.xdotool(&["key", "shift+Right"])?;
	c.wait("A:B", || {
		let s = v.selection();
		s.columns() && s.rect().0 == 0 && s.rect().1 == 1
	})
	.map_err(|e| format!("{e}: {:?}", v.selection()))?;
	expect(c, "two columns", "0000010")?;
	v.select(Selection::at(Pos::new(ROW_COL, 3)));
	expect(c, "row", "0010000")?;
	c.h.shot("lists-greying-row.png")?;
	// While a cell is edited TI keeps Fill and the distributions.
	v.select(Selection::at(Pos::new(0, 1)));
	v.begin_edit(Some("1".into()));
	expect(c, "editing", "0001100")?;
	v.end_edit(false);
	expect(c, "cell", "1111110")?;
	// The keypad's menu key at once after a selection change: the popup shows the new state.
	v.select(Selection::at(Pos::new(ROW_COL, 3)));
	let kp = &w.keypad;
	let key = |id: &str| kp.key(id).ok_or_else(|| format!("key {id}"));
	for k in ["menu", "one", "two"] {
		key(k)?.emit_clicked();
	}
	let first = kp.popup_entry(0).ok_or("no Resize Column Width entry")?;
	check(!first.is_sensitive(), || {
		"Resize Column Width is active on a row in the keypad menu".into()
	})?;
	for _ in 0..3 {
		key("esc")?.emit_clicked();
	}
	check(kp.popup_items().is_none(), || "keypad popup still open".into())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Distributions from Lists write TI's cell (TI run 7): Normal Cdf (TI's Lists form) stores `=normcdf(-∞,1,0,1)` at
/// once as one undo step; Binomial Pdf (the Calculator's form) leaves `=binompdf(10,0.5,3)` in the cell editor until
/// Enter.
pub fn editor_lists_distributions(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	let fill = |title: &str, values: &[(&str, &str)]| -> Result<(), String> {
		let (dlg, _) = c.h.dialog(title, 10)?;
		for (label, value) in values {
			let f = find_named(dlg.upcast_ref(), label).ok_or_else(|| format!("no field {label}"))?;
			let e = f
				.clone()
				.downcast::<gtk::Entry>()
				.ok()
				.or_else(|| f.first_child().and_then(|c| c.downcast::<gtk::Entry>().ok()))
				.ok_or_else(|| format!("{label} is not an entry"))?;
			e.set_text(value);
		}
		find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
		Ok(())
	};
	let a1 = || {
		stored(&t)
			.ok()
			.and_then(|s| s.columns.first().and_then(|c| c.cell(1)).cloned())
	};
	v.select(Selection::at(Pos::new(0, 1)));
	activate_with(c, "lists-menu", "stat:normCdf")?;
	fill("Normal Cdf", &[("Upper Bound:", "1")])?;
	c.wait("normcdf", || {
		a1().is_some_and(|x| x.formula == "=normcdf(-∞,1,0,1)" && x.data.starts_with("0.84134474"))
	})
	.map_err(|e| format!("{e}: {:?}", a1()))?;
	t.undo();
	c.wait("undo", || a1().is_none())
		.map_err(|e| format!("{e}: {:?}", a1()))?;
	t.redo();
	c.wait("redo", || a1().is_some_and(|x| x.formula == "=normcdf(-∞,1,0,1)"))?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(1, 1)));
	activate_with(c, "lists-menu", "stat:binomPdf")?;
	fill(
		"Binomial Pdf",
		&[("Num Trials, n:", "10"), ("Prob Success, p:", "0.5"), ("X Value:", "3")],
	)?;
	c.wait("editor", || {
		WidgetExt::is_visible(&v.entry) && v.entry.text() == "=binompdf(10,0.5,3)"
	})
	.map_err(|e| format!("{e}: {:?}", v.entry.text()))?;
	let b1 = || {
		stored(&t)
			.ok()
			.and_then(|s| s.columns.get(1).and_then(|c| c.cell(1)).cloned())
	};
	check(b1().is_none(), || format!("stored before Enter: {:?}", b1()))?;
	c.h.shot("lists-distribution-editor.png")?;
	type_keys(c, "\r")?;
	c.wait("binompdf", || {
		b1().is_some_and(|x| x.formula == "=binompdf(10,0.5,3)" && x.data == "0.1171875")
	})
	.map_err(|e| format!("{e}: {:?}", b1()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Keeps the engine of `t`'s first problem busy until the returned end sends or goes.
fn busy(c: &Ctx, t: &DocTab) -> std::sync::mpsc::Sender<()> {
	let (gate, held) = std::sync::mpsc::channel::<()>();
	let engine = t.cas(0);
	gtk::glib::spawn_future_local(async move {
		engine
			.call(move |_| {
				let _ = held.recv_timeout(Duration::from_secs(20));
			})
			.await;
	});
	c.h.pump(50);
	gate
}

/// A new document with a spreadsheet, for `test`; closed without a save.
fn on_new_sheet(c: &Ctx, test: impl FnOnce(&DocTab) -> Result<(), String>) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	test(&t)?;
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || c.w.document_titles().len() == open)
}

fn type_at(c: &Ctx, t: &DocTab, col: i32, row: i32, keys: &str) -> Result<(), String> {
	t.lists_view().ok_or("lists")?.select(Selection::at(Pos::new(col, row)));
	focus_main(c)?;
	type_keys(c, keys)
}

/// Waits until the document and the page show `want`: column, row and value.
fn wait_cells(c: &Ctx, t: &DocTab, want: &[(usize, u32, &str)]) -> Result<(), String> {
	let shown = |s: &Spreadsheet| -> Vec<String> {
		want.iter()
			.map(|(col, row, _)| model_cell(s, *col, *row).unwrap_or_default())
			.collect()
	};
	let good = |s: &Spreadsheet| shown(s).iter().zip(want).all(|(a, b)| a == b.2);
	c.wait("the cells", || {
		stored(t).is_ok_and(|s| good(&s)) && t.lists_view().is_some_and(|v| good(&v.sheet()))
	})
	.map_err(|e| {
		let (doc, page) = (stored(t).map(|s| shown(&s)), t.lists_view().map(|v| shown(&v.sheet())));
		format!("{e} {want:?}: document {doc:?}, page {page:?}")
	})
}

/// While a cell computes, a column gets a name, or a column formula reads another one: later cells read the values.
pub fn editor_lists_waiting_columns(c: &Ctx) -> Result<(), String> {
	on_new_sheet(c, |t| {
		let gate = busy(c, t);
		type_at(c, t, 0, 1, "=2+3\r")?;
		type_at(c, t, 2, NAME_ROW, "abc\r")?;
		type_at(c, t, 1, 1, "=a1+1\r")?;
		drop(gate);
		wait_cells(c, t, &[(0, 1, "5"), (1, 1, "6")])?;
		let first = busy(c, t);
		type_at(c, t, 3, FORMULA_ROW, "=seq(k,k,1,3)\r")?;
		let second = busy(c, t);
		type_at(c, t, 4, FORMULA_ROW, "=d[]*2\r")?;
		drop(first);
		c.wait("column D", || {
			stored(t).is_ok_and(|s| model_cell(&s, 3, 3).as_deref() == Some("3"))
		})?;
		type_at(c, t, 5, 1, "=e2+1\r")?;
		drop(second);
		wait_cells(c, t, &[(3, 3, "3"), (4, 2, "4"), (5, 1, "5")])
	})
}

/// Cells move while they compute: each value stays with its cell, also when it comes after the longest wait.
pub fn editor_lists_waiting_move(c: &Ctx) -> Result<(), String> {
	on_new_sheet(c, |t| {
		type_at(c, t, 0, 1, "11\r")?;
		wait_cells(c, t, &[(0, 1, "11")])?;
		let insert = |held: u64| -> Result<(), String> {
			let gate = busy(c, t);
			type_at(c, t, 1, 1, "7\r=2+3\r=b2+1\r")?;
			t.lists_view().ok_or("lists")?.select(Selection::at(Pos::new(0, 1)));
			let free = std::thread::spawn(move || {
				std::thread::sleep(Duration::from_millis(held));
				drop(gate);
			});
			let start = std::time::Instant::now();
			c.w.activate_with("lists-menu", "insert-column");
			let waited = start.elapsed();
			free.join().map_err(|_| "the thread")?;
			check(waited < Duration::from_secs(4), || {
				format!("the window stood for {waited:?}")
			})?;
			wait_cells(c, t, &[(0, 1, ""), (1, 1, "11"), (2, 1, "7"), (2, 2, "5"), (2, 3, "6")])
		};
		insert(500)?;
		c.w.activate_with("lists-menu", "delete");
		type_at(c, t, 0, 1, "11\r")?;
		type_at(c, t, 1, 1, "0\r0\r0\r")?;
		wait_cells(c, t, &[(0, 1, "11"), (1, 1, "0"), (1, 3, "0")])?;
		insert(6500)?;
		// The values came later and belong to the same step. Undo gives the cells theirs again.
		c.w.activate("undo");
		wait_cells(
			c,
			t,
			&[(0, 1, "11"), (1, 1, "7"), (1, 2, "5"), (1, 3, "6"), (2, 1, "7")],
		)
	})
}

/// A variable changes while a cell that reads it computes, on the page and after the page is left.
pub fn editor_lists_waiting_variable(c: &Ctx) -> Result<(), String> {
	on_new_sheet(c, |t| {
		let page = |page: usize| nspire_doc::PageId { problem: 0, page };
		let set = |v: &str| {
			let variable = Variable::new("n", VarKind::Number, v);
			t.apply(Edit::SetVariable { problem: 0, variable })
		};
		set("1");
		t.apply(Edit::AddPage {
			at: page(1),
			app: Some(NewApp::Notes),
		});
		t.go_to(page(0));
		c.wait("Lists page", || t.lists_view().is_some())?;
		let gate = busy(c, t);
		type_at(c, t, 0, 1, "=n*2\r")?;
		set("50");
		// The new engine is ready long before the old one.
		c.h.pump(1500);
		drop(gate);
		wait_cells(c, t, &[(0, 1, "100")])?;
		let gate = busy(c, t);
		type_at(c, t, 1, 1, "=n*3\r")?;
		t.go_to(page(1));
		c.wait("Notes page", || t.notes_view().is_some())?;
		set("20");
		c.h.pump(100);
		drop(gate);
		c.h.pump(500);
		t.go_to(page(0));
		c.wait("Lists page", || t.lists_view().is_some())?;
		wait_cells(c, t, &[(0, 1, "40"), (1, 1, "60")])
	})
}

/// Undo and Redo while a later cell computes.
pub fn editor_lists_waiting_undo(c: &Ctx) -> Result<(), String> {
	on_new_sheet(c, |t| {
		type_at(c, t, 0, 1, "4\r")?;
		wait_cells(c, t, &[(0, 1, "4")])?;
		let first = busy(c, t);
		type_keys(c, "=a1+1\r")?;
		let second = busy(c, t);
		type_keys(c, "=a2+1\r")?;
		drop(first);
		c.wait("A2", || {
			stored(t).is_ok_and(|s| model_cell(&s, 0, 2).as_deref() == Some("5"))
		})?;
		let free = std::thread::spawn(move || {
			std::thread::sleep(Duration::from_millis(500));
			drop(second);
		});
		c.w.activate("undo");
		wait_cells(c, t, &[(0, 1, "4"), (0, 2, "5"), (0, 3, "")])?;
		free.join().map_err(|_| "the thread")?;
		c.w.activate("undo");
		wait_cells(c, t, &[(0, 1, "4"), (0, 2, ""), (0, 3, "")])?;
		c.w.activate("redo");
		c.w.activate("redo");
		wait_cells(c, t, &[(0, 1, "4"), (0, 2, "5"), (0, 3, "6")])
	})
}

/// Frees an engine that [`busy`] holds after the longest wait of a store.
fn free_late(gate: std::sync::mpsc::Sender<()>) -> std::thread::JoinHandle<()> {
	std::thread::spawn(move || {
		std::thread::sleep(Duration::from_millis(6500));
		drop(gate);
	})
}

/// A cell typed while a column formula gives an empty column does not read the column's old values.
pub fn editor_lists_waiting_empty(c: &Ctx) -> Result<(), String> {
	on_new_sheet(c, |t| {
		type_at(c, t, 0, FORMULA_ROW, "={7,8}\r")?;
		wait_cells(c, t, &[(0, 1, "7"), (0, 2, "8")])?;
		let gate = busy(c, t);
		type_at(c, t, 0, FORMULA_ROW, "={}\r")?;
		type_at(c, t, 1, 1, "=a1\r")?;
		type_at(c, t, 1, 2, "=sum(a[])\r")?;
		drop(gate);
		c.wait("the empty column", || {
			stored(t).is_ok_and(|s| data(&s, 0).is_empty() && data(&s, 1).len() == 2)
		})?;
		c.wait("the stores", || t.settled())?;
		type_at(c, t, 2, 1, "=a1\r=sum(a[])\r")?;
		c.wait("the same later", || {
			stored(t).is_ok_and(|s| data(&s, 2).len() == 2 && data(&s, 2) == data(&s, 1))
		})
		.map_err(|e| format!("{e}: {:?}", stored(t).map(|s| (data(&s, 1), data(&s, 2)))))
	})
}

/// One Undo of a variable takes back the cells that read it too, and one Redo brings both.
pub fn editor_lists_undo_follows(c: &Ctx) -> Result<(), String> {
	on_new_sheet(c, |t| {
		let set = |v: &str| {
			let variable = Variable::new("n", VarKind::Number, v);
			t.apply(Edit::SetVariable { problem: 0, variable })
		};
		let held = || {
			let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
			vars.into_iter().find(|v| v.name == "n").map(|v| v.value)
		};
		set("1");
		type_at(c, t, 0, 1, "=n*2\r=a1+1\r")?;
		wait_cells(c, t, &[(0, 1, "2"), (0, 2, "3")])?;
		set("50");
		wait_cells(c, t, &[(0, 1, "100"), (0, 2, "101")])?;
		c.w.activate("undo");
		check(held().as_deref() == Some("1"), || format!("{:?}", held()))?;
		wait_cells(c, t, &[(0, 1, "2"), (0, 2, "3")])?;
		c.w.activate("redo");
		check(held().as_deref() == Some("50"), || format!("{:?}", held()))?;
		wait_cells(c, t, &[(0, 1, "100"), (0, 2, "101")])
	})
}

/// Values come after the longest wait, when the cells that read a changed cell have moved, or Undo took the change back.
pub fn editor_lists_waiting_late(c: &Ctx) -> Result<(), String> {
	on_new_sheet(c, |t| {
		type_at(c, t, 0, 1, "1\r")?;
		type_at(c, t, 1, 1, "=a1*2\r")?;
		type_at(c, t, 2, 1, "99\r")?;
		wait_cells(c, t, &[(0, 1, "1"), (1, 1, "2"), (2, 1, "99")])?;
		let gate = busy(c, t);
		type_at(c, t, 0, 1, "5\r")?;
		let v = t.lists_view().ok_or("lists")?;
		v.select(Selection::at(Pos::new(0, 1)));
		let free = free_late(gate);
		c.w.activate_with("lists-menu", "insert-column");
		free.join().map_err(|_| "the thread")?;
		wait_cells(c, t, &[(0, 1, ""), (1, 1, "5"), (2, 1, "10"), (3, 1, "99")])?;
		let gate = busy(c, t);
		type_at(c, t, 1, 1, "6\r")?;
		let v = t.lists_view().ok_or("lists")?;
		v.select(Selection::at(Pos::new(2, COLUMN_ROW)));
		let free = free_late(gate);
		c.w.activate_with("lists-menu", "delete");
		free.join().map_err(|_| "the thread")?;
		c.h.pump(1000);
		wait_cells(c, t, &[(1, 1, "6"), (2, 1, "99"), (3, 1, "")])
	})?;
	on_new_sheet(c, |t| {
		let set = |v: &str| {
			let variable = Variable::new("n", VarKind::Number, v);
			t.apply(Edit::SetVariable { problem: 0, variable })
		};
		set("1");
		type_at(c, t, 0, 1, "=n*2\r")?;
		wait_cells(c, t, &[(0, 1, "2")])?;
		set("50");
		// The new engine is busy before the cells follow.
		let (gate, held) = std::sync::mpsc::channel::<()>();
		let _wait = t.cas(0).start(move |_| {
			let _ = held.recv_timeout(Duration::from_secs(20));
		});
		c.h.pump(300);
		let free = free_late(gate);
		c.w.activate("undo");
		free.join().map_err(|_| "the thread")?;
		c.h.pump(1000);
		wait_cells(c, t, &[(0, 1, "2")])
	})
}

/// While a cell computes, the page is left and shown again, or Sort opens: later cells and the sorted ones have values.
pub fn editor_lists_waiting_view(c: &Ctx) -> Result<(), String> {
	on_new_sheet(c, |t| {
		let page = |page: usize| nspire_doc::PageId { problem: 0, page };
		t.apply(Edit::AddPage {
			at: page(1),
			app: Some(NewApp::Notes),
		});
		t.go_to(page(0));
		c.wait("Lists page", || t.lists_view().is_some())?;
		let gate = busy(c, t);
		type_at(c, t, 0, 1, "=2+3\r")?;
		t.go_to(page(1));
		c.wait("Notes page", || t.notes_view().is_some())?;
		t.go_to(page(0));
		c.wait("Lists page", || t.lists_view().is_some())?;
		type_at(c, t, 1, 1, "=a1+1\r")?;
		drop(gate);
		wait_cells(c, t, &[(0, 1, "5"), (1, 1, "6")])?;
		type_at(c, t, 2, 1, "3\r")?;
		wait_cells(c, t, &[(2, 1, "3")])?;
		let gate = busy(c, t);
		type_at(c, t, 2, 2, "=2+5\r1\r")?;
		let v = t.lists_view().ok_or("lists")?;
		v.select(Selection::at(Pos::new(2, COLUMN_ROW)));
		activate_with(c, "lists-menu", "sort")?;
		let (dlg, _) = c.h.dialog("Sort", 10)?;
		// The values come while the dialog is open.
		drop(gate);
		wait_cells(c, t, &[(2, 1, "3"), (2, 2, "7"), (2, 3, "1")])?;
		find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
		c.h.answer("Sort", "OK")?;
		wait_cells(c, t, &[(2, 1, "1"), (2, 2, "3"), (2, 3, "7")])
	})
}

/// A statistics column computes longer than the wait, and its cells move meanwhile.
pub fn editor_lists_late_statistics(c: &Ctx) -> Result<(), String> {
	let mut seen = Vec::new();
	for (held, moves) in [(200, false), (6500, false), (6500, true)] {
		on_new_sheet(c, |t| {
			type_at(c, t, 0, 1, "1\r2\r3\r")?;
			wait_cells(c, t, &[(0, 1, "1"), (0, 3, "3")])?;
			let gate = busy(c, t);
			type_at(c, t, 1, FORMULA_ROW, "=OneVar(a[],1): CopyVar Stat., Stat1.\r")?;
			let free = std::thread::spawn(move || {
				std::thread::sleep(Duration::from_millis(held));
				drop(gate);
			});
			if moves {
				t.lists_view().ok_or("lists")?.select(Selection::at(Pos::new(0, 1)));
				c.w.activate_with("lists-menu", "insert-column");
			}
			free.join().map_err(|_| "the thread")?;
			c.wait("settled", || t.settled())?;
			c.h.pump(2000);
			let vars: Vec<String> = {
				let doc = t.doc.borrow();
				let p = doc.problem(0).map_err(|e| e.to_string())?;
				p.variables().into_iter().map(|v| v.name).collect()
			};
			let stat = vars.iter().filter(|n| n.to_lowercase().starts_with("stat")).count();
			let sheet = stored(t)?;
			let cells: Vec<usize> = sheet.columns.iter().map(|c| c.cells.len()).collect();
			let engine = t.cas(0);
			let (tx, rx) = std::sync::mpsc::channel();
			gtk::glib::spawn_future_local(async move {
				let n = engine.call(|c| c.variables().len()).await;
				let _ = tx.send(n);
			});
			c.h.pump(500);
			seen.push((held, moves, stat, cells, rx.try_recv().ok()));
			Ok(())
		})?;
	}
	check(seen.iter().all(|s| s.2 == seen[0].2 && s.2 > 0), || format!("{seen:?}"))
}

/// A store that takes longer than the wait, and its page moves meanwhile.
pub fn editor_lists_late_page_moves(c: &Ctx) -> Result<(), String> {
	let mut wrong = Vec::new();
	for insert in [true, false] {
		on_new_sheet(c, |t| {
			let page = |page: usize| nspire_doc::PageId { problem: 0, page };
			let cells = |p: usize| -> Option<Vec<Option<String>>> {
				let doc = t.doc.borrow();
				let pane = doc
					.pane(PaneId {
						problem: 0,
						page: p,
						pane: 0,
					})
					.ok()?;
				match pane.app() {
					Ok(nspire_doc::App::Lists(s)) => Some(vec![model_cell(&s, 0, 1), model_cell(&s, 1, 1)]),
					_ => None,
				}
			};
			type_at(c, t, 0, 1, "1\r")?;
			if !insert {
				// The other page: the same formula, another number.
				t.apply(Edit::AddPage {
					at: page(1),
					app: Some(NewApp::Lists),
				});
				t.go_to(page(1));
				c.wait("Lists page", || t.page() == page(1) && t.lists_view().is_some())?;
				type_at(c, t, 0, 1, "50\r")?;
				type_at(c, t, 1, 1, "=a1*2\r")?;
				wait_cells(c, t, &[(0, 1, "50"), (1, 1, "100")])?;
				t.go_to(page(0));
				c.wait("Lists page", || t.page() == page(0) && t.lists_view().is_some())?;
			}
			wait_cells(c, t, &[(0, 1, "1")])?;
			let gate = busy(c, t);
			type_at(c, t, 1, 1, "=a1*2\r")?;
			let free = std::thread::spawn(move || {
				std::thread::sleep(Duration::from_millis(7500));
				drop(gate);
			});
			let edit = if insert {
				Edit::AddPage {
					at: page(0),
					app: Some(NewApp::Notes),
				}
			} else {
				Edit::MovePage {
					page: page(0),
					to: page(1),
				}
			};
			check(t.apply(edit), || "the page did not move".into())?;
			free.join().map_err(|_| "the thread")?;
			c.wait("settled", || t.settled())?;
			c.h.pump(2000);
			t.go_to(page(1));
			c.h.pump(1500);
			let own = cells(1).and_then(|v| v[1].clone());
			let other = cells(0).map(|v| v[1].clone());
			if own.as_deref() != Some("2") || other.is_some_and(|o| o.as_deref() != Some("100")) {
				wrong.push(format!("insert {insert}: first {:?}, second {:?}", cells(0), cells(1)));
			}
			Ok(())
		})?;
	}
	check(wrong.is_empty(), || wrong.join("; "))
}
