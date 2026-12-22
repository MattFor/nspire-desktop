//! Undo and Redo of every action that changes a spreadsheet.

use super::*;
use nspire_desktop::model::lists::{COLUMN_ROW, FORMULA_ROW, NAME_ROW, ROW_COL};
use nspire_desktop::ui::lists::ListsView;

/// What is selected, and the action on it.
type Step = (&'static str, Selection, fn(&Ctx, &ListsView) -> Result<(), String>);

fn menu(c: &Ctx, command: &str) -> Result<(), String> {
	crate::activate_with(c, "lists-menu", command)
}

pub(super) fn typed(v: &ListsView, text: &str) {
	v.begin_edit(Some(text.into()));
	v.end_edit(true);
}

/// Each action is one undo step, the values that follow from it included: Undo gives the document's bytes back, and
/// Redo what the action stored.
pub fn editor_lists_undo(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	let cell = |column: usize, row: u32, formula: &str, data: &str| ListsEdit::SetCell {
		column,
		cell: Cell {
			row,
			formula: formula.into(),
			data: data.into(),
		},
	};
	let name = |column: usize, name: &str| ListsEdit::SetColumnName {
		column,
		name: Some(name.into()),
	};
	let formula = |column: usize, formula: &str| ListsEdit::SetColumnFormula {
		column,
		formula: Some(formula.into()),
	};
	let mut edits = vec![name(0, "xs"), formula(1, "=a[]*2")];
	for (row, x) in (1..).zip([3, 1, 2]) {
		edits.push(cell(0, row, &x.to_string(), &x.to_string()));
		edits.push(cell(1, row, &(2 * x).to_string(), &(2 * x).to_string()));
		edits.push(cell(2, row, &format!("=a{row}+1"), &(x + 1).to_string()));
	}
	edits.push(cell(3, 1, "=sum(b[])", "12"));
	for edit in edits {
		doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "sheet-undo.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	focus_main(c)?;
	let now = || {
		t.flush_all();
		t.doc.borrow().save().unwrap_or_default()
	};
	let at = |col: i32, row: i32| Selection::at(Pos::new(col, row));
	let range = |c0, r0, c1, r1| Selection {
		anchor: Pos::new(c0, r0),
		cursor: Pos::new(c1, r1),
	};
	let steps: [Step; 22] = [
		("a value", at(0, 2), |_, v| {
			typed(v, "9");
			Ok(())
		}),
		("a formula", at(3, 2), |_, v| {
			typed(v, "=d1+$a$1");
			Ok(())
		}),
		("a column formula", at(3, FORMULA_ROW), |_, v| {
			typed(v, "=c[]+b[]");
			Ok(())
		}),
		("a name", at(2, NAME_ROW), |_, v| {
			typed(v, "zs");
			Ok(())
		}),
		("Delete", range(0, 1, 0, 2), |c, v| {
			v.grid.grab_focus();
			c.h.xdotool(&["key", "Delete"]).map(drop)
		}),
		("Cut", range(0, 1, 0, 2), |c, v| {
			v.grid.grab_focus();
			c.h.xdotool(&["key", "ctrl+x"]).map(drop)
		}),
		("Paste", at(0, 2), |c, _| {
			c.w.win.clipboard().set_text("7\t8\n9\t10");
			c.w.activate("paste");
			c.h.answer("Data Loss", "OK").map(drop)
		}),
		("Insert Cell", at(0, 1), |c, _| menu(c, "insert-cell")),
		("Insert Row", at(0, 2), |c, _| menu(c, "insert-row")),
		("Insert Column", at(1, 1), |c, _| menu(c, "insert-column")),
		("Delete Row", at(ROW_COL, 1), |_, v| {
			v.menu("delete");
			Ok(())
		}),
		("Delete Column", at(2, COLUMN_ROW), |_, v| {
			v.menu("delete");
			Ok(())
		}),
		("Clear Data", at(0, COLUMN_ROW), |c, _| menu(c, "clear")),
		("Fill", range(2, 1, 2, 6), |c, _| menu(c, "fill")),
		("Sort", at(0, COLUMN_ROW), |c, _| {
			menu(c, "sort")?;
			c.h.answer("Sort", "OK").map(drop)
		}),
		("Generate Sequence", at(3, FORMULA_ROW), |c, _| {
			menu(c, "sequence")?;
			let (d, _) = c.h.dialog("Sequence", 10)?;
			for (field, text) in [("Formula: u(n)=", "n^2"), ("nMax:", "5")] {
				let e = crate::find_named(d.upcast_ref(), field).and_downcast::<gtk::Entry>();
				e.ok_or(field)?.set_text(text);
			}
			crate::common::find_button(d.upcast_ref(), "OK")
				.ok_or("OK")?
				.emit_clicked();
			Ok(())
		}),
		("Maximize Column Width", at(0, 1), |c, _| menu(c, "max-width")),
		("Minimize Column Width", at(0, 1), |c, _| menu(c, "min-width")),
		("Resize Column Width", at(0, 1), |c, v| {
			menu(c, "resize-width")?;
			v.grid.grab_focus();
			c.h.xdotool(&["key", "Right", "Right", "Return"]).map(drop)
		}),
		("Resize Row Height", at(ROW_COL, 2), |c, v| {
			menu(c, "resize-height")?;
			v.grid.grab_focus();
			c.h.xdotool(&["key", "Down", "Return"]).map(drop)
		}),
		("Move Column", at(0, 1), |c, v| {
			menu(c, "move-column")?;
			v.grid.grab_focus();
			c.h.xdotool(&["key", "Right", "Right", "Return"]).map(drop)
		}),
		("Random numbers", at(3, FORMULA_ROW), |_, v| {
			typed(v, "=randInt(1,6,4)");
			Ok(())
		}),
	];
	let before = now();
	for (what, selection, act) in steps {
		let v = t.lists_view().ok_or("lists")?;
		v.select(selection);
		c.h.pump(50);
		act(c, &v).map_err(|e| format!("{what}: {e}"))?;
		c.wait(what, || now() != before)?;
		// What follows from it comes in the same step.
		c.h.pump(200);
		let after = now();
		t.undo();
		c.wait(&format!("{what} undone"), || now() == before)?;
		check(!t.can_undo_redo().0, || format!("{what} is more than one step"))?;
		t.redo();
		c.wait(&format!("{what} again"), || now() == after)?;
		t.undo();
		c.wait(&format!("{what} undone again"), || now() == before)?;
	}
	close_unsaved(c)
}
