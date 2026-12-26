//! Undo and Redo of what is not in front show it.

use nspire_doc::apps::{
	App, AxisVar, Cell, DataStatsEdit, GeometryEdit, GraphsEdit, ListsEdit, PlotKind, PlotSpec, VernierEdit,
};
use nspire_doc::sym::{VarKind, Variable};

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("undo_shows_the_page", undo_shows_the_page),
	("undo_shows_a_page_that_is_back", undo_shows_a_page_that_is_back),
	("undo_shows_the_pane", undo_shows_the_pane),
	("undo_leaves_the_waiting_layout", undo_leaves_the_waiting_layout),
	("undo_right_after_typing", undo_right_after_typing),
	("undo_during_a_drag", undo_during_a_drag),
	("undo_during_a_border_drag", undo_during_a_border_drag),
	("undo_puts_the_caret_in_a_program", undo_puts_the_caret_in_a_program),
	("undo_keeps_a_program_in_its_page", undo_keeps_a_program_in_its_page),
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

/// Undo and Redo in the Program Editor and the Python editor put the caret where the text changed.
fn undo_puts_the_caret_in_a_program(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Program {
		name: "p".into(),
		kind: nspire_math::BlockKind::Prgm,
	});
	let view = || t.program_view().0.ok_or("no Program Editor");
	c.wait("Program Editor", || t.program_view().0.is_some())?;
	for text in ["Disp 1", "\nDisp 2"] {
		let v = view()?;
		v.buffer().insert_at_cursor(text);
		v.flush();
	}
	let of = |v: &gtk::TextView| {
		let b = v.buffer();
		let text = b.text(&b.start_iter(), &b.end_iter(), true).to_string();
		(text, b.cursor_position(), v.has_focus())
	};
	let mut seen = Vec::new();
	for action in ["undo", "redo"] {
		c.w.activate(action);
		c.h.pump(300);
		seen.push(of(&view()?.view));
	}
	// More lines than the page shows.
	let v = view()?;
	v.buffer().insert_at_cursor(&"\nDisp 3".repeat(60));
	v.flush();
	drop(v);
	for action in ["undo", "redo"] {
		c.w.activate(action);
		c.h.pump(800);
	}
	let v = view()?;
	let caret = v.view.iter_location(&v.buffer().iter_at_mark(&v.buffer().get_insert()));
	let (_, y) = (v.view).buffer_to_window_coords(gtk::TextWindowType::Widget, caret.x(), caret.y());
	let room = v
		.view
		.ancestor(gtk::ScrolledWindow::static_type())
		.map_or(0, |s| s.height());
	drop((v, t));
	close_documents(c, &[]);
	let wanted = [("Disp 1".to_owned(), 6, true), ("Disp 1\nDisp 2".to_owned(), 13, true)];
	check(seen == wanted, || format!("{seen:?}"))?;
	// The last line may end a pixel below the page.
	check(y >= 0 && y + caret.height() <= room + 2, || {
		format!("the caret is at {y} of {room}")
	})?;
	// Python, with the caret elsewhere before Undo.
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "p".into(),
		source: "a=1\nb=2\nc=3".into(),
	});
	c.wait("Python page", || t.python_view().is_some())?;
	let v = t.python_view().ok_or("no Python page")?;
	let b = v.view.buffer();
	b.insert(&mut b.end_iter(), "4");
	v.flush();
	b.place_cursor(&b.start_iter());
	let mut seen = Vec::new();
	for action in ["undo", "redo"] {
		c.w.activate(action);
		c.h.pump(300);
		seen.push(of(&t.python_view().ok_or("no Python page")?.view));
	}
	drop((t, v));
	close_documents(c, &[]);
	let wanted = [
		("a=1\nb=2\nc=3".to_owned(), 11, true),
		("a=1\nb=2\nc=34".to_owned(), 12, true),
	];
	check(seen == wanted, || format!("{seen:?}"))
}

/// A program a little longer than its page: Undo and Redo show the caret, and no empty room below the last line.
fn undo_keeps_a_program_in_its_page(c: &Ctx) -> Result<(), String> {
	for count in [12, 20, 25, 32, 45] {
		focus_main(c)?;
		let t = c.w.new_document();
		t.insert_app(NewApp::Program {
			name: "p".into(),
			kind: nspire_math::BlockKind::Prgm,
		});
		let view = || t.program_view().0.ok_or("no Program Editor");
		c.wait("Program Editor", || t.program_view().0.is_some())?;
		let v = view()?;
		let lines: Vec<String> = (1..=count).map(|n| format!("c{n}:={n}")).collect();
		v.buffer().set_text(&lines.join("\n"));
		v.flush();
		c.h.pump(300);
		v.buffer().insert_at_cursor("00");
		v.flush();
		drop(v);
		let mut wrong = Vec::new();
		for action in ["undo", "redo", "undo"] {
			c.w.activate(action);
			c.h.pump(800);
			let v = view()?;
			let b = v.buffer();
			let place = |it: gtk::TextIter| {
				let at = v.view.iter_location(&it);
				let (_, y) = (v.view).buffer_to_window_coords(gtk::TextWindowType::Widget, at.x(), at.y());
				(y, y + at.height())
			};
			let (top, end) = (place(b.start_iter()).0, place(b.end_iter()).1);
			let caret = place(b.iter_at_mark(&b.get_insert()));
			let scroll = v.view.ancestor(gtk::ScrolledWindow::static_type());
			let room = scroll.map_or(0, |s| s.height());
			if caret.0 < 0 || caret.1 > room + 2 || top < 0 && end + 20 < room {
				wrong.push(format!(
					"{count} lines, {action}: text {top} to {end}, caret {caret:?}, page {room}"
				));
			}
		}
		drop(t);
		close_documents(c, &[]);
		check(wrong.is_empty(), || wrong.join("; "))?;
	}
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

/// Undo while the mouse holds a point of a plot, or the divider of a page, takes back the last step; letting go
/// changes nothing after it, and Redo stays.
fn undo_during_a_drag(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	for (n, l) in [("xs", "{1,2,3,4,5}"), ("ys", "{1,4,9,16,25}")] {
		let variable = Variable::new(n, VarKind::List, l);
		t.apply(Edit::SetVariable { problem: 0, variable });
	}
	t.insert_app(NewApp::DataStats);
	c.wait("Data & Statistics", || t.datastats_view().is_some())?;
	let v = t.datastats_view().ok_or("no plot")?;
	v.set_variable(true, Some("xs".into()));
	c.h.pump(300);
	v.set_variable(false, Some("ys".into()));
	c.wait("five points", || v.dots().len() == 5 && v.captions().1 == "ys")?;
	c.h.pump(300);
	let (x, y, _) = v.dots()[2];
	undo_in_drag(c, &t, v.area.upcast_ref(), (x, y), (0, -40)).map_err(|e| format!("point: {e}"))?;

	// The last step is on page 1, the divider that moves on page 3. Both pages have two panes.
	let halves = |page| {
		let pane = PaneId {
			problem: 0,
			page,
			pane: 1,
		};
		t.apply(Edit::InsertApp {
			pane,
			app: NewApp::Calculator,
		});
		let layout = nspire_doc::Layout::LEFT_RIGHT;
		let page = PageId { problem: 0, page };
		t.apply(Edit::SetLayout { page, layout });
	};
	halves(0);
	t.insert_app(NewApp::Notes);
	c.wait("page 3", || t.page().page == 2)?;
	halves(2);
	t.go_to(PageId { problem: 0, page: 0 });
	let notes = t.notes_view().ok_or("no Notes page")?;
	notes.buffer().insert_at_cursor("typed");
	notes.flush();
	t.go_to(PageId { problem: 0, page: 2 });
	c.h.pump(500);
	let divider = find_named(t.root.upcast_ref(), "divider").ok_or("no divider")?;
	let middle = (f64::from(divider.width()) / 2.0, f64::from(divider.height()) / 2.0);
	undo_in_drag(c, &t, &divider, middle, (60, 0)).map_err(|e| format!("divider: {e}"))?;
	drop((v, notes, divider, t));
	close_documents(c, &[]);
	Ok(())
}

/// The same while the mouse holds the border of a spreadsheet column.
fn undo_during_a_border_drag(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	for row in 1..3 {
		let cell = Cell {
			row,
			formula: "9".into(),
			data: "9".into(),
		};
		let edit = ListsEdit::SetCell { column: 0, cell };
		t.apply(Edit::Lists {
			pane: t.active_pane(),
			edit,
		});
	}
	c.h.pump(500);
	let grid = t.lists_view().ok_or("no sheet")?.grid.clone();
	let border = (10..75).map(|i| i * 4).find(|&x| {
		let from = gtk::graphene::Point::new(x as f32, 5.0);
		let Some(p) = grid.compute_point(&c.w.win, &from) else {
			return false;
		};
		let (x, y) = (p.x().round().to_string(), p.y().round().to_string());
		let moved = c.h.xdotool(&["mousemove", &x, &y]).is_ok();
		c.h.pump(40);
		moved && grid.cursor().and_then(|k| k.name()).as_deref() == Some("col-resize")
	});
	let at = (f64::from(border.ok_or("no border")?), 5.0);
	undo_in_drag(c, &t, grid.upcast_ref(), at, (40, 0))?;
	drop((grid, t));
	close_documents(c, &[]);
	Ok(())
}

/// Presses at `at` of `w`, moves by `by`, Undo, and lets go.
fn undo_in_drag(c: &Ctx, t: &DocTab, w: &gtk::Widget, at: (f64, f64), by: (i32, i32)) -> Result<(), String> {
	let mouse = |by: (i32, i32), more: &[&str]| {
		let from = gtk::graphene::Point::new(at.0 as f32, at.1 as f32);
		let p = w.compute_point(&c.w.win, &from).ok_or("no place")?;
		let (x, y) = (p.x().round() as i32 + by.0, p.y().round() as i32 + by.1);
		c.h.xdotool(&[&["mousemove", &x.to_string(), &y.to_string()], more].concat())?;
		c.h.pump(80);
		Ok::<_, String>((x, y))
	};
	let held = || format!("{:?}", t.doc.borrow().problem(0).map(|p| p.element().clone()));
	mouse((0, 0), &[])?;
	mouse((0, 0), &["mousedown", "1"])?;
	let mut end = (0, 0);
	for i in 1..=5 {
		end = mouse((by.0 * i / 5, by.1 * i / 5), &[])?;
	}
	c.w.activate("undo");
	c.h.pump(300);
	let undone = held();
	let redo = t.can_undo_redo().1;
	c.h.xdotool(&["mousemove", &end.0.to_string(), &end.1.to_string(), "mouseup", "1"])?;
	c.h.pump(500);
	check(redo && t.can_undo_redo().1, || "no Redo".into())?;
	check(held() == undone, || "letting go changed the document".into())
}
