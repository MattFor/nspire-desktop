//! Statistics results as variables of the document: `stat.Σx` and `stat.σx` are two of them.

use super::*;
use nspire_desktop::model::lists::{Pos, Selection};
use nspire_doc::apps::{Cell, ListsEdit};
use nspire_doc::sym::{VarKind, Variable};

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("statvars_calculator_keeps_both_sums", calculator_keeps_both_sums),
	("statvars_sheet_mends_mixed_sums", sheet_mends_mixed_sums),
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
