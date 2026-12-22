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
	let stored = || {
		let v = t.doc.borrow().problem(0).ok().and_then(|p| p.variable("v1"));
		v.map(|v| v.value.replace('−', "-")).unwrap_or_default()
	};
	let engine = || {
		let v1 = t.cas(0).start(|c| nspire_cas::Cas::definition(c, "v1").cloned());
		match v1.and_then(|v| v.recv_blocking().ok()).flatten() {
			Some(nspire_cas::Definition::Value(n)) => nspire_math::to_linear(&n).replace('−', "-"),
			other => format!("{other:?}"),
		}
	};
	c.wait("a slider", || slider().is_some())?;
	for _ in 0..3 {
		let before = rows(0).len();
		slider().ok_or("no slider")?.key(gtk::gdk::Key::Left);
		c.wait("the next value", || rows(0).len() > before)
			.map_err(|e| format!("{e}: {:?}", rows(0)))?;
		// The stored list starts a new engine: it has the slider's value although the document does not.
		check(rows(0).last() == Some(&engine()), || {
			format!("the engine has {}: {:?}", engine(), rows(0))
		})?;
	}
	let seen = ["0.", "-1.", "-2."];
	check(rows(0) == seen, || format!("{:?}", rows(0)))?;
	c.wait("the formula follows", || rows(1) == ["0.", "-2.", "-4."])
		.map_err(|e| format!("{e}: {:?}", rows(1)))?;
	c.h.pump(200);
	let end = || (stored(), engine(), rows(0));
	let at_rest = ("-2.".to_owned(), "-2.".to_owned(), seen.map(String::from).to_vec());
	check(end() == at_rest, || format!("at rest: {:?}", end()))?;
	// Undo at once takes the next move back and records nothing; Redo is still there.
	slider().ok_or("no slider")?.key(gtk::gdk::Key::Left);
	t.undo();
	c.h.pump(500);
	check(end() == at_rest && t.can_undo_redo().1, || {
		format!("undone at once: {:?} {:?}", end(), t.can_undo_redo())
	})?;
	t.redo();
	c.h.pump(200);
	check((stored(), engine()) == ("-3.".into(), "-3.".into()), || {
		format!("redone: {:?}", end())
	})?;
	// An animation stores nothing. When its page is left, or its slider gets another variable, the engine has the
	// document's value again, and that value is no new row.
	let at_start = rows(0).len();
	let animated = slider().ok_or("no slider")?;
	(animated.root.activate_action("slider.animate", None)).map_err(|e| e.to_string())?;
	drop(animated);
	let given_back = |n: usize| {
		let rows = rows(0);
		check(engine() == "-3." && !rows[n..].iter().any(|r| r == "-3."), || {
			format!("the engine has {}: {rows:?}", engine())
		})
	};
	c.wait("it moves by itself", || rows(0).len() > at_start + 1)?;
	t.go_to(lists.page_id());
	c.h.pump(500);
	given_back(at_start)?;
	t.go_to(PANE.page_id());
	let n = rows(0).len();
	c.wait("it moves again", || rows(0).len() > n + 1)?;
	slider().ok_or("no slider")?.settings();
	let (dlg, _) = c.h.dialog("Slider Settings", 10)?;
	let name = find_named(dlg.upcast_ref(), "name").and_then(|f| f.downcast::<gtk::Entry>().ok());
	name.ok_or("no name")?.set_text("b");
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("another variable", || slider().is_some_and(|s| s.state().1.name == "b"))?;
	c.h.pump(500);
	given_back(n)?;
	while t.can_undo_redo().0 {
		t.undo();
	}
	c.h.pump(200);
	check(t.doc.borrow().save().is_ok_and(|now| now == bytes), || {
		format!("undone: {:?}", rows(0))
	})?;
	close_unsaved(c)
}
