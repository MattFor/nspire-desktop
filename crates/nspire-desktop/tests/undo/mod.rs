//! Undo and Redo of what is not in front show it.

use nspire_doc::apps::{
	App, AxisVar, Cell, DataStatsEdit, GeometryEdit, GraphsEdit, ListsEdit, PlotKind, PlotSpec, VernierEdit,
};

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("undo_shows_the_page", undo_shows_the_page),
	("undo_shows_a_page_that_is_back", undo_shows_a_page_that_is_back),
	("undo_shows_the_pane", undo_shows_the_pane),
	("undo_leaves_the_waiting_layout", undo_leaves_the_waiting_layout),
	("undo_right_after_typing", undo_right_after_typing),
];

/// A change of the page `pane`, which stands in front.
fn change(c: &Ctx, t: &DocTab, pane: PaneId, app: &NewApp) -> Result<(), String> {
	let edit = match app {
		NewApp::Calculator => return calc_type(c, "1+2", false).map(drop),
		NewApp::Notes => {
			let v = t.notes_view().ok_or("no Notes page")?;
			v.buffer().insert_at_cursor("typed");
			v.flush();
			return Ok(());
		}
		NewApp::Program { .. } => {
			let v = t.program_view().0.ok_or("no Program Editor")?;
			v.view.buffer().insert_at_cursor("Disp 1");
			v.flush();
			return Ok(());
		}
		NewApp::PythonEditor { .. } => {
			let v = t.python_view().ok_or("no Python page")?;
			v.view.buffer().insert_at_cursor("print(1)\n");
			v.flush();
			return Ok(());
		}
		NewApp::Graphs => Edit::Graphs {
			pane,
			edit: GraphsEdit::SetFunction {
				name: "f1".into(),
				expr: nspire_math::parse("x^2").map_err(|e| e.to_string())?,
			},
		},
		NewApp::Geometry => Edit::Geometry {
			pane,
			edit: GeometryEdit::AddPoint { at: [10.0, 10.0] },
		},
		NewApp::Lists => Edit::Lists {
			pane,
			edit: ListsEdit::SetCell {
				column: 0,
				cell: Cell {
					row: 1,
					formula: "=5".into(),
					data: "5".into(),
				},
			},
		},
		NewApp::DataStats => Edit::DataStats {
			pane,
			edit: DataStatsEdit::Plot(PlotSpec {
				x: Some(AxisVar {
					name: "m".into(),
					categories: Vec::new(),
				}),
				y: None,
				kind: PlotKind::Dot,
				x_range: Some([0.0, 10.0]),
				y_range: None,
				bins: None,
				normal: None,
			}),
		},
		_ => Edit::Vernier {
			pane,
			edit: VernierEdit::Data(vec![("slopeoffset".into(), "7".into())]),
		},
	};
	check(t.apply_from(edit, Some(pane)), || format!("{app:?} takes no change"))
}

/// A change on another page: Undo and Redo go there, whatever kind of page it is, with the keyboard. A line that waits
/// for Enter stays, and nothing that the pages store on the way ends Redo.
fn undo_shows_the_page(c: &Ctx) -> Result<(), String> {
	let kinds = [
		NewApp::Calculator,
		NewApp::Notes,
		NewApp::Graphs,
		NewApp::Geometry,
		NewApp::Lists,
		NewApp::DataStats,
		NewApp::DataQuest,
		NewApp::PythonEditor {
			name: "snake".into(),
			source: String::new(),
		},
		NewApp::Program {
			name: "p".into(),
			kind: nspire_math::BlockKind::Prgm,
		},
	];
	focus_main(c)?;
	let mut wrong = Vec::new();
	for app in kinds {
		if app == NewApp::Calculator && !giac("undo_shows_the_page") {
			continue;
		}
		let t = c.w.new_document();
		let page = |page| PageId { problem: 0, page };
		t.insert_app(NewApp::Calculator);
		t.insert_app(app.clone());
		c.wait("the page", || t.page() == page(1))?;
		c.h.pump(300);
		let held = || {
			let doc = t.doc.borrow();
			let files: Vec<_> = doc.files().iter().map(|f| (f.name.clone(), f.data.clone())).collect();
			format!("{:?} {files:?}", doc.problem(0).map(|p| p.element().clone()))
		};
		let before = held();
		let pane = t.active_pane();
		change(c, &t, pane, &app)?;
		let after = held();
		check(before != after, || format!("{app:?}: no change"))?;
		let mut see = |what: &str, want: &str| {
			let focus = GtkWindowExt::focus(&c.w.win);
			let keys = focus.is_some_and(|f| f.is_ancestor(&t.content));
			if t.page() != page(1) || !keys || held() != want {
				let same = held() == want;
				wrong.push(format!(
					"{app:?}, {what}: page {:?}, keyboard on the page {keys}, document {same}",
					t.page()
				));
			}
		};
		t.insert_app(NewApp::Calculator);
		c.wait("the third page", || t.page() == page(2) && t.calc_view().is_some())?;
		t.go_to(page(0));
		// The step before is the new page: a change on a page that was there.
		t.undo();
		t.go_to(page(0));
		c.wait("the first page", || t.calc_view().is_some())?;
		let line = || t.calc_view().map(|v| v.entry.text()).unwrap_or_default();
		t.calc_view().ok_or("no Calculator")?.entry.set_text("5+");
		c.w.activate("undo");
		c.h.pump(900);
		see("Undo", &before);
		t.go_to(page(0));
		c.h.pump(100);
		check(line() == "5+", || format!("{app:?}: the line is {:?}", line()))?;
		c.w.activate("redo");
		c.h.pump(900);
		see("Redo", &after);
		c.w.activate("undo");
		c.h.pump(100);
		see("Undo in front", &before);
		check(t.can_undo_redo().1, || format!("{app:?}: Redo is gone"))?;
		drop(t);
		close_documents(c, &[]);
	}
	check(wrong.is_empty(), || wrong.join("\n"))
}

/// The text of the Notes page in front.
fn text(t: &DocTab) -> String {
	t.notes_view().map(|v| v.text().trim().to_owned()).unwrap_or_default()
}

/// A page or a problem that was deleted shows when Undo brings it back, an empty page too. While other pages come and
/// go, the page in front stays in front.
fn undo_shows_a_page_that_is_back(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	let page = |problem, page| PageId { problem, page };
	let named = |name: &str| -> Result<(), String> {
		c.wait("Notes page", || t.notes_view().is_some())?;
		let v = t.notes_view().ok_or("no Notes page")?;
		v.buffer().insert_at_cursor(name);
		v.flush();
		Ok(())
	};
	t.insert_app(NewApp::Notes);
	named("first")?;
	t.insert_app(NewApp::Notes);
	named("second")?;
	t.insert_page();
	t.insert_problem();
	t.insert_app(NewApp::Notes);
	named("other problem")?;
	let at = |what: &str, want: PageId, words: &str| {
		c.h.pump(100);
		check(t.page() == want && text(&t) == words, || {
			format!("{what}: {:?} with {:?}, not {want:?}", t.page(), text(&t))
		})
	};
	// Its text, from another problem.
	t.go_to(page(0, 0));
	c.w.activate("undo");
	at("the text of another problem", page(1, 0), "")?;
	t.go_to(page(0, 0));
	c.w.activate("redo");
	at("Redo of it", page(1, 0), "other problem")?;

	t.go_to(page(0, 1));
	check(t.delete_page(), || "not deleted".into())?;
	t.go_to(page(1, 0));
	c.w.activate("undo");
	at("a page", page(0, 1), "second")?;

	t.go_to(page(0, 2));
	check(t.pane_count() == 0 && t.delete_page(), || "not deleted".into())?;
	t.go_to(page(0, 0));
	c.w.activate("undo");
	at("an empty page", page(0, 2), "")?;

	t.go_to(page(1, 0));
	t.delete_problem();
	t.go_to(page(0, 0));
	c.w.activate("undo");
	at("a problem", page(1, 0), "other problem")?;

	// A page before the one in front goes and comes.
	t.apply(Edit::MovePage {
		page: page(0, 1),
		to: page(0, 0),
	});
	t.go_to(page(0, 0));
	at("moved", page(0, 0), "second")?;
	c.w.activate("undo");
	at("the page in front moves back", page(0, 1), "second")?;
	drop(t);
	close_documents(c, &[]);
	Ok(())
}

/// A layout that waits for its second application belongs to the page where it was chosen, not to the one that Undo
/// brings back, also when that one takes its number.
fn undo_leaves_the_waiting_layout(c: &Ctx) -> Result<(), String> {
	let page = |page| PageId { problem: 0, page };
	for gone in [1, 0] {
		let t = c.w.new_document();
		t.insert_app(NewApp::Calculator);
		t.insert_app(NewApp::Notes);
		c.wait("the second page", || t.page() == page(1))?;
		t.go_to(page(gone));
		check(t.delete_page(), || "not deleted".into())?;
		t.go_to(page(0));
		t.select_layout(nspire_doc::Layout::LEFT_RIGHT);
		c.h.pump(100);
		let free = || {
			texts(t.content.upcast_ref())
				.iter()
				.any(|s| s.contains("Add Calculator"))
		};
		check(free(), || "no free pane".into())?;
		c.w.activate("undo");
		c.h.pump(300);
		check(t.page() == page(gone) && !free(), || {
			format!("page {gone} back: {:?}, free pane {}", t.page(), free())
		})?;
		drop(t);
		close_documents(c, &[]);
	}
	Ok(())
}

/// On a page with two applications the one that Undo changes gets the keyboard.
fn undo_shows_the_pane(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	let pane = PaneId {
		problem: 0,
		page: 0,
		pane: 1,
	};
	t.apply(Edit::InsertApp {
		pane,
		app: NewApp::Calculator,
	});
	t.set_active(0);
	t.focus_page();
	let v = t.notes_view().ok_or("no Notes pane")?;
	v.buffer().insert_at_cursor("typed");
	v.flush();
	focus_main(c)?;
	for (action, words) in [("undo", ""), ("redo", "typed")] {
		t.set_active(1);
		t.focus_page();
		c.wait("the keyboard in the Calculator", || {
			t.calc_view().is_some_and(|v| v.entry.has_focus())
		})?;
		c.w.activate(action);
		c.wait("the keyboard in Notes", || {
			t.active_pane().pane == 0 && t.notes_view().is_some_and(|v| v.view.has_focus())
		})
		.map_err(|e| format!("{action}: {e}, pane {:?}", t.active_pane()))?;
		check(text(&t) == words, || format!("{action}: {:?}", text(&t)))?;
	}
	let notes = t.doc.borrow().pane(PaneId { pane: 0, ..pane }).and_then(|p| p.app());
	check(matches!(notes, Ok(App::Notes(_))), || format!("{notes:?}"))?;
	drop((v, t));
	close_documents(c, &[]);
	Ok(())
}

/// In a document without steps, as one just opened, Undo is there with the first letter and with the first entry.
fn undo_right_after_typing(c: &Ctx) -> Result<(), String> {
	let program = NewApp::Program {
		name: "p".into(),
		kind: nspire_math::BlockKind::Prgm,
	};
	let python = NewApp::PythonEditor {
		name: "snake".into(),
		source: String::new(),
	};
	focus_main(c)?;
	for (i, app) in [NewApp::Notes, program, python, NewApp::Calculator]
		.into_iter()
		.enumerate()
	{
		let path = c.docs.join(format!("no-steps-{i}.tns"));
		let file = Document::new(app.clone()).save().map_err(|e| e.to_string())?;
		std::fs::write(&path, file).map_err(|e| e.to_string())?;
		c.w.open_computer_document(path);
		c.wait("opened", || c.w.current_tab().is_some_and(|t| t.pane_count() == 1))?;
		let t = c.w.current_tab().ok_or("no tab")?;
		c.h.pump(300);
		let on = || c.w.action_enabled("undo");
		check(!on(), || format!("{app:?}: a step at the start"))?;
		let held = || format!("{:?}", t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()));
		let before = held();
		t.focus_page();
		c.h.xdotool(&["key", "7"])?;
		if app == NewApp::Calculator {
			let v = t.calc_view().ok_or("no Calculator")?;
			c.wait("the letter", || v.entry.text() == "7")?;
			v.entry.emit_activate();
			check(v.busy() && on(), || "Undo is off while the first entry runs".into())?;
			c.w.activate("undo");
			check(!v.busy() && !on() && v.entry.text() == "7", || v.entry.text())?;
			c.wait("the engine is free", || t.settled())?;
			check(v.rows().is_empty(), || format!("{:?}", v.rows()))?;
		} else {
			c.wait(&format!("{app:?}: Undo with the first letter"), on)?;
			check(held() == before, || format!("{app:?}: the letter was stored first"))?;
			c.w.activate("undo");
			c.h.pump(900);
			check(held() == before && !on(), || format!("{app:?}: {}", held()))?;
			check(t.can_undo_redo().1, || format!("{app:?}: no Redo"))?;
		}
		drop(t);
		close_documents(c, &[]);
	}
	Ok(())
}
