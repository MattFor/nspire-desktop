//! Statistics results as variables of the document: `stat.Σx` and `stat.σx` are two of them.

use super::*;
use nspire_desktop::model::lists::{Pos, Selection};
use nspire_doc::apps::{App, Cell, ListsEdit};
use nspire_doc::sym::{VarKind, Variable};

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("statvars_calculator_keeps_both_sums", calculator_keeps_both_sums),
	("statvars_sheet_mends_mixed_sums", sheet_mends_mixed_sums),
	("statvars_sheet_of_two_lists", sheet_of_two_lists),
];

/// The stored values of `names` in the first problem.
fn values(t: &DocTab, names: &[&str]) -> Vec<Option<String>> {
	let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
	let value = |n: &&str| vars.iter().find(|v| v.name == **n).map(|v| v.value.clone());
	names.iter().map(value).collect()
}

/// Saves the current document as `path`, closes it and opens it again.
fn reopen(c: &Ctx, t: &DocTab, path: &std::path::Path) -> Result<DocTab, String> {
	c.w.save_tab_to(t, path)?;
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.wait("closed", || c.w.document_titles().len() + 1 == open)?;
	c.w.open_computer_document(path.to_owned());
	c.wait("opened again", || c.w.document_titles().len() == open)?;
	tab(c)
}

fn close(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let dirty = c.w.current_tab().is_some_and(|t| t.dirty());
	c.w.activate("close-document");
	if dirty {
		c.h.answer("Save Document", "No")?;
	}
	c.wait("closed", || c.w.document_titles().len() + 1 == open)
}

/// Both sums answer after the document was saved and opened again.
fn calculator_keeps_both_sums(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "OneVar {1,2,7,4,5}", false)?;
	let t = reopen(c, &t, &c.docs.join("both-sums.tns"))?;
	c.wait("Calculator", || t.calc_view().is_some())?;
	for (name, want) in [("stat.Σx", "19."), ("stat.σx", "2.13542"), ("stat.Σx²", "95.")] {
		let (_, r) = calc_type(c, name, false)?;
		check(r == want, || format!("{name} is {r}, not {want}"))?;
	}
	close(c)
}

/// One-Variable Statistics of two lists, by keys alone: a column for each list beside the labels, as TI saves it. They
/// ask before they cover data, go with one Undo and follow their lists, also in the document opened again.
fn sheet_of_two_lists(c: &Ctx) -> Result<(), String> {
	const PANE: PaneId = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	let mut doc = Document::new(NewApp::Lists);
	let lists = [
		(0, 1, 1),
		(0, 2, 2),
		(0, 3, 3),
		(0, 4, 4),
		(1, 1, 10),
		(1, 2, 20),
		(1, 3, 30),
		(1, 4, 60),
	];
	for (column, row, v) in lists.into_iter().chain([(4, 1, 7)]) {
		let (formula, data) = (v.to_string(), v.to_string());
		let cell = Cell { row, formula, data };
		let edit = ListsEdit::SetCell { column, cell };
		doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
	}
	let path = c.docs.join("two-lists.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let open = c.w.document_titles().len();
	c.w.open_computer_document(path.clone());
	c.wait("opened", || c.w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Lists page", || t.lists_view().is_some())?;
	// Of columns C to E the formula, the number of cells and the third one.
	let shown = |t: &DocTab| -> Vec<(Option<String>, usize, String)> {
		let doc = t.doc.borrow();
		let Ok(App::Lists(s)) = doc.pane(PANE).and_then(|p| p.app()) else {
			return Vec::new();
		};
		let column = |i: usize| {
			let col = s.columns.get(i)?;
			let sum = col.cell(3).map(|x| x.data.clone()).unwrap_or_default();
			Some((col.formula.clone(), col.cells.len(), sum))
		};
		(2..5).map(|i| column(i).unwrap_or_default()).collect()
	};
	let results = |a: &str, b: &str| {
		let formula = |x: &str, n| Some(format!("=OneVar({x}[],1): CopyVar Stat., Stat{n}."));
		vec![
			(None, 13, "\"Σx\"".to_owned()),
			(formula("a", 1), 13, a.to_owned()),
			(formula("b", 2), 13, b.to_owned()),
		]
	};
	let expect = |t: &DocTab, what: &str, want: &[(Option<String>, usize, String)]| {
		c.wait(what, || shown(t) == want)
			.map_err(|e| format!("{e}: {:?}", shown(t)))
	};
	let before = shown(&t);
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection {
		cursor: Pos::new(1, 4),
		anchor: Pos::new(0, 1),
	});
	activate_with(c, "lists-menu", "stat:OneVar")?;
	let (stage, text) = c.h.dialog("One-Variable Statistics", 10)?;
	check(text.contains("Num of Lists:"), || text.clone())?;
	c.h.focus(&stage)?;
	c.h.xdotool(&["key", "2", "Return"])?;
	c.wait("the number taken", || !stage.is_visible())?;
	drop(stage);
	let (fields, text) = c.h.dialog("One-Variable Statistics", 10)?;
	check(text.contains("X2 List:") && !text.contains("X3 List:"), || text.clone())?;
	c.h.focus(&fields)?;
	c.h.shot("statvars-two-lists-dialog.png")?;
	c.h.xdotool(&["key", "Return"])?;
	drop(fields);
	// The 7 in E1 is under the results of the second list only.
	c.h.answer("Data Loss", "OK")?;
	expect(&t, "a column for each list", &results("10.", "120."))?;
	c.h.shot("statvars-two-lists.png")?;
	c.w.activate("undo");
	expect(&t, "one Undo", &before)?;
	c.w.activate("redo");
	expect(&t, "Redo", &results("10.", "120."))?;
	let t = reopen(c, &t, &path)?;
	check(shown(&t) == results("10.", "120."), || format!("{:?}", shown(&t)))?;
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	for (column, a, b) in [(1, "10.", "67."), (0, "13.", "67.")] {
		v.select(Selection::at(Pos::new(column, 4)));
		focus_main(c)?;
		type_keys(c, "7\r")?;
		expect(&t, "the results follow their list", &results(a, b))?;
	}
	check(
		values(&t, &["stat1.Σx", "stat2.Σx"]) == ["13.", "67."].map(|v| Some(v.to_owned())),
		|| format!("{:?}", values(&t, &["stat1.Σx", "stat2.Σx"])),
	)?;
	close(c)
}

/// A document of version 1.0 holds one sum under the name of the other. The next change of the data stores both.
fn sheet_mends_mixed_sums(c: &Ctx) -> Result<(), String> {
	const PANE: PaneId = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	let mut doc = Document::new(NewApp::Lists);
	let mut edits: Vec<Edit> = (1..=5)
		.map(|row| ListsEdit::SetCell {
			column: 0,
			cell: Cell {
				row,
				formula: row.to_string(),
				data: row.to_string(),
			},
		})
		.chain([ListsEdit::SetColumnFormula {
			column: 3,
			formula: Some("=OneVar(a[],1): CopyVar Stat., Stat1.".into()),
		}])
		.map(|edit| Edit::Lists { pane: PANE, edit })
		.collect();
	for (name, value) in [("stat.σx", "15."), ("stat1.σx", "15."), ("stat1.σx²", "55.")] {
		let variable = Variable::new(name, VarKind::Number, value);
		edits.push(Edit::SetVariable { problem: 0, variable });
	}
	for e in edits {
		doc.apply(e).map_err(|e| e.to_string())?;
	}
	let path = c.docs.join("mixed-sums.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let open = c.w.document_titles().len();
	c.w.open_computer_document(path.clone());
	c.wait("opened", || c.w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(0, 3)));
	focus_main(c)?;
	type_keys(c, "7\r")?;
	let names = ["stat.Σx", "stat.σx", "stat.Σx²", "stat1.Σx", "stat1.σx", "stat1.Σx²"];
	let want = ["19.", "2.1354156504063", "95.", "19.", "2.1354156504063", "95."].map(|v| Some(v.to_owned()));
	c.wait("the sums", || values(&t, &names) == want)
		.map_err(|e| format!("{e}: {:?}", values(&t, &names)))?;
	c.h.shot("statvars-mended.png")?;
	let t = reopen(c, &t, &path)?;
	check(values(&t, &names) == want, || format!("{:?}", values(&t, &names)))?;
	close(c)
}
