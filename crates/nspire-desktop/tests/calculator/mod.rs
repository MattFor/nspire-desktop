//! GUI cases for the Calculator page.

use std::sync::mpsc;
use std::time::Duration;

use gtk::prelude::*;
use nspire_doc::apps::{Inline, MathBox, NotesEdit, Paragraph};
use nspire_doc::{Edit, NewApp, PageId, PaneId};

use super::notes::focus::{centre, close, tool};
use super::{Ctx, DocTab, Test, calc_keys, calc_type, check, find_button, find_named, focus_main, type_keys};

pub const TESTS: &[(&str, Test)] = &[
	("calculator_wide_items", calculator_wide_items),
	("calculator_long_entry", calculator_long_entry),
	("calculator_left_entry", calculator_left_entry),
	("calculator_left_line", calculator_left_line),
	("calculator_undo_entry", calculator_undo_entry),
	("calculator_two_entries", calculator_two_entries),
	("calculator_newest_in_sight", calculator_newest_in_sight),
	("calculator_two_undo", calculator_two_undo),
	("calculator_history_keys", calculator_history_keys),
	("calculator_saved_queue", calculator_saved_queue),
	("calculator_page_before", calculator_page_before),
	("calculator_undo_typed", calculator_undo_typed),
	("calculator_library", calculator_library),
	("calculator_lock", calculator_lock),
	("calculator_typed_meanwhile", calculator_typed_meanwhile),
	("calculator_dialog_cancelled", calculator_dialog_cancelled),
	("calculator_finance_errors", calculator_finance_errors),
	("calculator_finance_values", calculator_finance_values),
	("keypad_screens", keypad_screens),
];

/// `Define LibPub` and `Define LibPriv` on a Calculator page make a library that other documents can use; opened again,
/// the document still knows them, and a plain `Define` makes an own function of one.
fn calculator_library(c: &Ctx) -> Result<(), String> {
	use nspire_math::LibraryAccess::{Private, Public};
	let w = &c.w;
	let open = w.document_titles().len();
	let calculator = |t: &DocTab| {
		t.insert_app(NewApp::Calculator);
		c.wait("Calculator", || t.calc_view().is_some())
	};
	let access = |t: &DocTab| -> Result<Vec<_>, String> {
		let doc = t.doc.borrow();
		let vars = doc.problem(0).map_err(|e| e.to_string())?.variables();
		Ok(vars.iter().map(|v| (v.name.clone(), v.access())).collect())
	};
	let is = |t: &DocTab, want: &[(&str, _)]| {
		let have = access(t)?;
		let want: Vec<_> = want.iter().map(|(n, a)| ((*n).to_owned(), *a)).collect();
		check(have == want, || format!("{have:?}, not {want:?}"))
	};
	let dir = nspire_desktop::libraries::folder();
	// Only inside the harness's scratch home, never a real MyLib folder.
	check(
		dir.starts_with(&c.h.home) && std::env::var_os("NSPIRE_GUI_CHILD").is_some(),
		|| format!("{} is outside the scratch home", dir.display()),
	)?;
	let file = dir.join("zzcalclib.tns");
	std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

	let t = w.new_document();
	calculator(&t)?;
	calc_type(c, "Define tri(x)=3*x", false)?;
	is(&t, &[("tri", None)])?;
	// The same function again, now for the library.
	calc_type(c, "Define LibPub tri(x)=3*x", false)?;
	calc_type(c, "Define LibPriv two(x)=2*x", false)?;
	is(&t, &[("tri", Some(Public)), ("two", Some(Private))])?;
	calc_type(c, "1+1", false)?;
	is(&t, &[("tri", Some(Public)), ("two", Some(Private))])?;
	let bytes = t.doc.borrow().save().map_err(|e| e.to_string())?;
	std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;

	let t = w.new_document();
	calculator(&t)?;
	w.activate("refresh-libraries");
	let (_, r) = calc_type(c, "zzcalclib\\tri(21)+zzcalclib\\two(1)", false)?;
	check(r == "65", || r.clone())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;

	w.open_computer_document(file.clone());
	c.wait("the library opens", || w.document_titles().len() == open + 1)?;
	let t = w.current_tab().ok_or("no document")?;
	c.wait("its Calculator", || t.calc_view().is_some())?;
	let (_, r) = calc_type(c, "getVarInfo()", false)?;
	check(r.contains("LibPub") && r.contains("LibPriv"), || r.clone())?;
	is(&t, &[("tri", Some(Public)), ("two", Some(Private))])?;
	calc_type(c, "Define tri(x)=4*x", false)?;
	is(&t, &[("tri", None), ("two", Some(Private))])?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&file).map_err(|e| e.to_string())?;
	w.activate("refresh-libraries");
	Ok(())
}

/// `Lock` and `UnLock` are saved, for one variable, a group, and from a program. The document opened again, and one
/// after Undo, refuses a change with TI's error, and that entry is in the history.
fn calculator_lock(c: &Ctx) -> Result<(), String> {
	const LOCKED: &str = "Error: Variable is locked.";
	let w = &c.w;
	let open = w.document_titles().len();
	let is = |t: &DocTab, name: &str, want: Option<(&str, bool)>| {
		let doc = t.doc.borrow();
		let v = doc.problem(0).map_err(|e| e.to_string())?.variable(name);
		let have = v.as_ref().map(|v| (v.value.as_str(), v.is_locked()));
		check(have == want, || format!("{name}: {have:?}, not {want:?}"))
	};
	let enter = |text: &str, want: &str| {
		let (_, r) = calc_type(c, text, false)?;
		check(r == want, || format!("{text}: {r}, not {want}"))
	};
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	enter("a:=5", "5")?;
	enter("b:=6", "6")?;
	enter("Lock a,b", "Done")?;
	enter("UnLock b", "Done")?;
	is(&t, "a", Some(("5", true)))?;
	is(&t, "b", Some(("6", false)))?;
	enter("m.x:=1", "1")?;
	enter("m.y:=2", "2")?;
	enter("Lock m.", "Done")?;
	is(&t, "m.x", Some(("1", true)))?;
	is(&t, "m.y", Some(("2", true)))?;
	enter("d:=4", "4")?;
	enter("Define p()=Prgm:Lock d:EndPrgm", "Done")?;
	enter("p()", "Done")?;
	is(&t, "d", Some(("4", true)))?;
	// The entry that locks ends the history, and the document is still to be saved.
	check(!t.doc.borrow().can_undo() && t.dirty(), || {
		"the history after Lock".into()
	})?;
	// So does what a math box gets from that entry.
	let (page, notes) = (PageId { problem: 0, page: 0 }, PageId { problem: 0, page: 1 });
	let one = nspire_math::MathNode::int(1);
	let math = MathBox::from_text("n:=2*k").with_result(&one, &one, false);
	let paragraph = Paragraph::new(vec![Inline::Math(math)]);
	let edits = vec![
		Edit::AddPage {
			at: notes,
			app: Some(NewApp::Notes),
		},
		Edit::Notes {
			pane: PaneId {
				problem: 0,
				page: 1,
				pane: 0,
			},
			edit: NotesEdit::InsertParagraph { index: 0, paragraph },
		},
	];
	check(t.transaction("Box", edits, None, false), || "no Notes page".into())?;
	t.go_to(page);
	c.wait("Calculator again", || t.calc_view().is_some())?;
	enter("k:=3:Lock k", "Done")?;
	c.wait("the box", || is(&t, "n", Some(("6", false))).is_ok())?;
	is(&t, "k", Some(("3", true)))?;
	check(!t.doc.borrow().can_undo(), || "the box after Lock can be undone".into())?;
	let path = c.docs.join("Locked.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;

	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = w.current_tab().ok_or("no document")?;
	c.wait("its Calculator", || t.calc_view().is_some())?;
	enter("a:=6", LOCKED)?;
	is(&t, "a", Some(("5", true)))?;
	// The others of the list go.
	enter("DelVar b,a", LOCKED)?;
	is(&t, "a", Some(("5", true)))?;
	is(&t, "b", None)?;
	enter("UnLock a", "Done")?;
	enter("a:=7", "7")?;
	is(&t, "a", Some(("7", false)))?;
	t.undo();
	t.undo();
	is(&t, "a", Some(("5", true)))?;
	t.redo();
	is(&t, "a", Some(("5", false)))?;
	enter("a:=8", "8")?;
	t.undo();
	t.undo();
	enter("a:=9", LOCKED)?;
	is(&t, "a", Some(("5", true)))?;
	c.h.shot("calculator-lock.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// A place in `w` in screen pixels, `x` px from its left edge at half its height (the window sits at 0, 0).
fn place(c: &Ctx, w: &gtk::Widget, x: f32) -> Result<(String, String), String> {
	let p = w
		.compute_point(&c.w.win, &gtk::graphene::Point::new(x, w.height() as f32 / 2.0))
		.ok_or("not shown")?;
	Ok((p.x().round().to_string(), p.y().round().to_string()))
}

/// A history item wider than the page shows its beginning and scrolls with its caret; its result stands under it, a
/// short one beside its entry. A click puts the caret in an item, a drag selects, Enter copies to the entry line.
fn calculator_wide_items(c: &Ctx) -> Result<(), String> {
	const LONG: &str = "1+2+3+4+5+6+7+8+9+10+11+12+13+14+15+16+17+18+19+20+21+22+23+24+25+26+27+28+29+30+31+32+33+34+35+36+37+38+39+40";
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "2+3", false)?;
	calc_type(c, LONG, false)?;
	calc_type(c, "\"a wide text \"&\"and another one\"", false)?;
	c.h.pump(300);
	let v = t.calc_view().ok_or("calculator")?;
	let item = |slot: usize| v.item(slot).ok_or_else(|| format!("no item {slot}"));
	let bounds = |slot: usize| {
		item(slot)?
			.compute_bounds(&v.root)
			.ok_or_else(|| format!("item {slot} not shown"))
	};
	let (short, five) = (bounds(0)?, bounds(1)?);
	check(five.y() < short.y() + short.height(), || {
		"the result of 2+3 is not beside it".into()
	})?;
	check(short.x() >= 8.0, || format!("an entry starts at {}", short.x()))?;
	let (long, sum) = (bounds(2)?, bounds(3)?);
	check(sum.y() >= long.y() + long.height(), || {
		"the result of a wide entry is not under it".into()
	})?;
	let right = |b: &gtk::graphene::Rect| b.x() + b.width();
	check((right(&sum) - right(&five)).abs() < 1.0, || {
		format!("results end at {} and {}", right(&sum), right(&five))
	})?;
	check(right(&long) <= v.root.width() as f32, || {
		"a wide entry widens the page".into()
	})?;
	check(item(2)?.scrolled_by() == 0.0, || "a wide entry starts scrolled".into())?;
	c.h.shot("calculator-wide-start.png")?;
	// Up to the wide entry, Right into it: the caret stands at its end, which shows.
	calc_keys(c, &v, &["Up", "Up", "Up", "Up"])?;
	c.wait("wide entry selected", || v.selected() == Some(2))?;
	c.h.xdotool(&["key", "Right"])?;
	let wide = item(2)?;
	c.wait("caret in the item", || wide.has_focus() && wide.scrolled_by() > 0.0)?;
	check(v.selected().is_none(), || "still selected as a whole".into())?;
	c.h.shot("calculator-wide-end.png")?;
	// Its last two digits go to the entry line; End leaves the history; typing in an item goes on in the entry line.
	c.h.xdotool(&["key", "shift+Left", "shift+Left", "Return"])?;
	c.wait("part copied", || v.entry.text() == "40" && v.entry.has_focus())?;
	calc_keys(c, &v, &["Up", "Up", "Left"])?;
	c.wait("caret in the text", || !v.entry.has_focus())?;
	c.h.xdotool(&["key", "End"])?;
	c.wait("entry line", || v.entry.has_focus())?;
	calc_keys(c, &v, &["Up", "Up", "Left", "7"])?;
	c.wait("typed on", || v.entry.text() == "407" && v.entry.has_focus())?;
	// The mouse: a click, then a drag over `2+3`.
	v.entry.set_text("");
	v.show_first();
	c.h.pump(200);
	focus_main(c)?;
	let first = item(0)?;
	let (x, y) = place(c, first.upcast_ref(), 6.0)?;
	c.h.xdotool(&["mousemove", &x, &y])?;
	c.h.pump(200);
	c.h.xdotool(&["click", "1"])?;
	c.wait("clicked", || first.has_focus())?;
	c.h.xdotool(&["key", "ctrl+a"])?;
	c.wait("Ctrl+A", || first.editor().selection() == Some((0, 3)))?;
	c.h.xdotool(&["key", "Up", "Down", "Home"])?;
	c.wait("Home", || v.selected() == Some(0) && v.entry.has_focus())?;
	c.h.pump(600);
	c.h.xdotool(&["click", "--repeat", "3", "--delay", "50", "1"])?;
	c.wait("triple click", || {
		first.has_focus() && first.editor().selection() == Some((0, 3))
	})?;
	c.h.pump(600);
	check(v.entry.is_empty(), || format!("the click typed {:?}", v.entry.text()))?;
	let (end, _) = place(c, first.upcast_ref(), first.width() as f32 - 1.0)?;
	c.h.xdotool(&[
		"mousedown",
		"1",
		"mousemove",
		"--sync",
		&end,
		&y,
		"mousemove_relative",
		"--",
		"-1",
		"0",
		"mouseup",
		"1",
	])?;
	c.wait("dragged", || first.editor().selection() == Some((0, 3)))?;
	c.h.shot("calculator-drag.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("copied", || v.entry.text() == "2+3")?;
	drop((wide, first, v));
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The keypad keys that show a screen of their own: `on`, `scratch`, `ctrl ▲` and `ctrl trig`; and `↵` in a matrix.
fn keypad_screens(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("show-keypad");
	let kp = &w.keypad;
	let press = |ids: &[&str]| {
		ids.iter().try_for_each(|id| {
			kp.key(id).ok_or_else(|| format!("key {id}"))?.emit_clicked();
			Ok::<(), String>(())
		})
	};
	let labels = || kp.popup_items().map(|(l, _)| l).unwrap_or_default();
	// on works without a document. Its keys are TI's: 1 New.
	press(&["home"])?;
	check(labels().starts_with(&["Scratchpad: Calculate".into()]), || {
		format!("{:?}", labels())
	})?;
	press(&["one"])?;
	c.wait("New", || w.document_titles().len() == open + 1)?;
	let t = w.current_tab().ok_or("document")?;
	// The applications stand last: Notes.
	press(&["home"])?;
	c.h.pump(300);
	c.h.shot("keypad-home.png")?;
	press(&["up", "enter"])?;
	c.wait("Notes", || t.notes_view().is_some())?;
	// scratch: the Scratchpad, then its other page. It keeps its two pages.
	press(&["scratchpad"])?;
	let s = w.current_tab().ok_or("Scratchpad")?;
	check(w.is_scratchpad(&s) && s != t, || "scratch shows no Scratchpad".into())?;
	check(
		!w.action_enabled("insert-page") && !w.action_enabled("delete-page"),
		|| "the Scratchpad's pages can change".into(),
	)?;
	let rows = |s: &DocTab| s.calc_view().map(|v| v.rows()).unwrap_or_default();
	// The Calculator's menu without Functions & Programs, the Graphs menu without Geometry.
	let items = || {
		let menu = s.tools_menu().and_then(|m| m.item_link(0, "section"));
		menu.map_or(0, |m| m.n_items())
	};
	check(items() == 8, || format!("{} items in the Calculate menu", items()))?;
	press(&["two", "plus", "three", "enter"])?;
	c.wait("2+3", || rows(&s) == [("2+3".to_owned(), "5".to_owned())])?;
	c.h.pump(300);
	c.h.shot("keypad-scratchpad.png")?;
	press(&["scratchpad"])?;
	c.wait("Graph", || s.graphs_view().is_some())?;
	c.h.pump(300);
	c.h.shot("keypad-scratchpad-graph.png")?;
	check(items() == 8, || format!("{} items in the Graph menu", items()))?;
	// 4 Current goes back to the document; closing the Scratchpad asks nothing and keeps what is in it.
	press(&["home", "four"])?;
	c.wait("Current", || w.current_tab().as_ref() == Some(&t))?;
	press(&["home", "lca"])?;
	c.wait("Calculate", || s.calc_view().is_some())?;
	w.activate("close-document");
	c.wait("Scratchpad closed", || w.document_titles().len() == open + 1)?;
	press(&["scratchpad"])?;
	c.wait("kept", || {
		rows(&s) == [("2+3".to_owned(), "5".to_owned())] && s.root.is_mapped()
	})?;
	// Save copies its pages to the document shown last, as a problem of their own.
	press(&["ctrl", "scratchpad"])?;
	let (dlg, text) = c.h.dialog("Save to Document", 10)?;
	check(text.contains("Calculate") && text.contains("Save to:"), || text.clone())?;
	c.h.shot("scratchpad-save.png")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("saved to the document", || {
		w.current_tab().as_ref() == Some(&t) && t.page() == PageId { problem: 1, page: 0 }
	})?;
	check(rows(&t) == rows(&s), || format!("{:?}", rows(&t)))?;
	let pages = |t: &DocTab| -> Vec<usize> { t.doc.borrow().problems().map(|p| p.page_count()).collect() };
	check(pages(&t) == [1, 2], || format!("{:?}", pages(&t)))?;
	w.activate("undo");
	c.wait("undone", || pages(&t) == [1])?;
	// To a new document, Calculate only.
	press(&["scratchpad"])?;
	press(&["ctrl", "scratchpad"])?;
	let (dlg, _) = c.h.dialog("Save to Document", 10)?;
	find_named(dlg.upcast_ref(), "Graph")
		.and_downcast::<gtk::CheckButton>()
		.ok_or("no Graph")?
		.set_active(false);
	find_named(dlg.upcast_ref(), "Save to:")
		.and_downcast::<gtk::DropDown>()
		.ok_or("no Save to")?
		.set_selected(0);
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("a new document", || w.document_titles().len() == open + 3)?;
	let new = w.current_tab().ok_or("new document")?;
	c.wait("its Calculate page", || {
		new != s && new != t && new.dirty() && pages(&new) == [1] && rows(&new) == rows(&s)
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed the new document", || w.document_titles().len() == open + 2)?;
	// Clear Scratchpad.
	w.show_scratchpad(Some(0));
	press(&["doc"])?;
	c.wait("the doc menu", || labels().iter().any(|l| l == "Clear Scratchpad"))?;
	press(&["esc"])?;
	w.activate("clear-scratchpad");
	c.wait("cleared", || rows(&s).is_empty() && pages(&s) == [2])?;
	check(w.current_tab().as_ref() == Some(&s) && s.page().page == 0, || {
		format!("at {:?}", s.page())
	})?;
	w.activate("undo");
	c.wait("back", || rows(&s) == [("2+3".to_owned(), "5".to_owned())])?;
	w.activate("clear-scratchpad");
	c.wait("cleared again", || rows(&s).is_empty())?;
	w.activate("close-document");
	c.wait("closed again", || w.document_titles().len() == open + 1)?;
	// ctrl ▲: the pages, the shown one chosen; enter goes to one, ctrl ▼ leaves.
	w.show_tab(&t);
	t.insert_app(NewApp::Calculator);
	press(&["ctrl", "up"])?;
	check(kp.popup_items() == Some((vec!["1.1".into(), "1.2".into()], 1)), || {
		format!("{:?}", kp.popup_items())
	})?;
	c.h.pump(300);
	c.h.shot("keypad-pages.png")?;
	press(&["ctrl", "down"])?;
	check(kp.popup_items().is_none() && t.page().page == 1, || "ctrl ▼".into())?;
	press(&["ctrl", "up", "left", "enter"])?;
	c.wait("page 1.1", || t.page().page == 0)?;
	press(&["ctrl", "right"])?;
	// ↵ adds a matrix row, shift ↵ a column.
	let v = t.calc_view().ok_or("calculator")?;
	v.entry.edit(|e| e.insert(nspire_math::edit::matrix(1, 2)));
	press(&["one", "return", "shift", "return"])?;
	check(v.entry.text() == "[[1,,][,,]]", || format!("{:?}", v.entry.text()))?;
	press(&["ctrl", "backspace"])?;
	// ctrl trig: the guide.
	press(&["ctrl", "trigpopup"])?;
	let help = || {
		gtk::Window::list_toplevels()
			.into_iter()
			.filter_map(|w| w.downcast::<gtk::Window>().ok())
			.find(|w| w.title().is_some_and(|t| t.ends_with("Help")))
	};
	c.wait("help", || help().is_some())?;
	if let Some(h) = help() {
		h.close();
	}
	drop((v, s));
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// An entry that runs long says so and can be stopped; what is typed meanwhile stays, and closing the document ends it.
fn calculator_long_entry(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let before = giacs();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("no Calculator")?;
	let stop = find_button(v.root.upcast_ref(), "Break").ok_or("no Break")?;
	let cas = t.cas(0);
	let (gate, held) = mpsc::channel::<()>();
	let engine = cas.clone();
	gtk::glib::spawn_future_local(async move {
		engine
			.call(move |_| {
				let _ = held.recv_timeout(Duration::from_secs(20));
			})
			.await;
	});
	v.entry.set_text("123+4");
	v.entry.emit_activate();
	check(!stop.is_mapped(), || "a short entry shows Break".into())?;
	c.wait("Break", || stop.is_mapped())?;
	c.h.shot("calculator-long-entry.png")?;
	v.entry.set_text("12+30");
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the result", || v.rows() == [("123+4".to_owned(), "127".to_owned())])?;
	check(!stop.is_mapped() && v.entry.text() == "12+30", || v.entry.text())?;
	v.entry.emit_activate();
	c.wait("the next entry", || v.rows().len() == 2 && v.entry.text().is_empty())?;
	calc_type(c, "Define spin()=Prgm:Loop:EndLoop:EndPrgm", false)?;
	let endless = || {
		v.entry.set_text("spin()");
		v.entry.emit_activate();
		c.wait("Break again", || stop.is_mapped())
	};
	endless()?;
	stop.emit_clicked();
	c.wait("stopped", || v.rows().last().is_some_and(|r| r.1 == "Error: Break"))?;
	c.h.answer("Error", "Cancel")?;
	// Break ends Giac too: its process goes.
	let long = || {
		v.entry.set_text("factor(2^293-1)");
		v.entry.emit_activate();
		c.wait("Break for Giac", || stop.is_mapped() && giacs().len() > before.len())
	};
	long()?;
	stop.emit_clicked();
	c.wait("Giac stopped", || {
		v.rows()
			.last()
			.is_some_and(|r| r.0.contains("293") && r.1 == "Error: Break")
	})?;
	check(giacs() == before, || {
		format!("Giac runs on: {:?}, before {before:?}", giacs())
	})?;
	v.entry.set_text("");
	long()?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	check(giacs() == before, || {
		format!("Giac runs on: {:?}, before {before:?}", giacs())
	})?;
	let ended = std::rc::Rc::new(std::cell::Cell::new(false));
	let done = ended.clone();
	gtk::glib::spawn_future_local(async move {
		cas.call(|_| ()).await;
		done.set(true);
	});
	c.wait("the engine is free", || ended.get())
}

/// What is typed while an entry runs starts a new line, wherever the caret stood in the entry. A move of the caret goes
/// on with the entry.
fn calculator_typed_meanwhile(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("no Calculator")?;
	let hold = || {
		let (gate, held) = mpsc::channel::<()>();
		let engine = t.cas(0);
		gtk::glib::spawn_future_local(async move {
			engine
				.call(move |_| {
					let _ = held.recv_timeout(Duration::from_secs(20));
				})
				.await;
		});
		gate
	};
	calc_keys(c, &v, &["Escape"])?;
	// The caret stays in the brackets, and in the denominator.
	for (n, (typed, entry, next, want)) in [
		("factor(35", "factor(35)", "8*8", "8*8"),
		("1/2", "1/2", "+3", "+3"),
		("20+3", "20+3", "9", "9"),
	]
	.into_iter()
	.enumerate()
	{
		let gate = hold();
		type_keys(c, typed)?;
		calc_keys(c, &v, &["Return"])?;
		check(v.busy() && v.entry.text() == entry, || v.entry.text())?;
		type_keys(c, next)?;
		let line = v.entry.text();
		check(line.ends_with(want) && !line.contains(entry), || {
			format!("{typed}, then {next}: {line}")
		})?;
		gate.send(()).map_err(|e| e.to_string())?;
		c.wait("the result", || v.rows().len() == n + 1)?;
		check(v.rows()[n].0 == entry && v.entry.text() == line, || {
			format!("{:?}, then {:?}", v.rows(), v.entry.text())
		})?;
		v.entry.set_text("");
	}
	let gate = hold();
	type_keys(c, "7+1")?;
	calc_keys(c, &v, &["Return", "Left", "0"])?;
	check(v.entry.text() == "7+01", || v.entry.text())?;
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the last result", || v.rows().len() == 4)?;
	check(v.entry.text() == "7+01", || v.entry.text())?;
	drop((v, t));
	close(c)
}

/// Entries typed while one runs wait for it, each with the answer of the one before. Undo takes back the newest, and
/// one that waited has its place in the file too.
fn calculator_two_entries(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let hold = || {
		let (gate, held) = mpsc::channel::<()>();
		let engine = t.cas(0);
		gtk::glib::spawn_future_local(async move {
			engine
				.call(move |_| {
					let _ = held.recv_timeout(Duration::from_secs(20));
				})
				.await;
		});
		gate
	};
	let v = t.calc_view().ok_or("no Calculator")?;
	let rows = || t.calc_view().map(|v| v.rows()).unwrap_or_default();
	let row = |a: &str, b: &str| (a.to_owned(), b.to_owned());
	calc_keys(c, &v, &["Escape"])?;
	// Enter again on the same text is the same entry.
	let gate = hold();
	for typed in ["p:=7", "p+1", "ans*2"] {
		type_keys(c, typed)?;
		calc_keys(c, &v, &["Return", "Return"])?;
	}
	check(v.busy() && rows().is_empty() && v.entry.text() == "ans*2", || {
		v.entry.text()
	})?;
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("three results", || rows().len() == 3)
		.map_err(|e| format!("{e}: {:?}, {:?}", rows(), v.entry.text()))?;
	let three = [row("p:=7", "7"), row("p+1", "8"), row("ans*2", "16")];
	check(rows() == three && !v.busy() && v.entry.text().is_empty(), || {
		format!("{:?}, {:?}", rows(), v.entry.text())
	})?;
	// One that cannot be read does not keep the next one.
	let enter = |text: &str| {
		v.entry.set_text(text);
		v.entry.emit_activate();
	};
	let gate = hold();
	["1+1", "2+", "3+3"].into_iter().for_each(enter);
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("three more", || rows().len() == 6)?;
	check(
		rows()[3] == row("1+1", "2") && rows()[4].1.starts_with("Error") && rows()[5] == row("3+3", "6"),
		|| format!("{:?}", rows()),
	)?;
	// Undo: the newest is in the line again, the one that runs goes on.
	let gate = hold();
	["4+4", "5+5"].into_iter().for_each(enter);
	let saved = nspire_doc::Document::open(&t.bytes()?).map_err(|e| e.to_string())?;
	let saved = format!("{:?}", saved.pane(t.active_pane()).and_then(|p| p.app()));
	check(saved.contains("Break"), || {
		format!("the entry that runs is not in the file: {saved}")
	})?;
	c.w.activate("undo");
	check(v.busy() && v.entry.text() == "5+5", || v.entry.text())?;
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the engine is free", || t.settled())?;
	c.h.pump(200);
	check(
		rows().len() == 7 && rows()[6] == row("4+4", "8") && v.entry.text() == "5+5",
		|| format!("{:?}, {:?}", rows(), v.entry.text()),
	)?;
	// The page is left: they run on for their Calculator.
	let gate = hold();
	["6+6", "7+7"].into_iter().for_each(enter);
	t.insert_app(NewApp::Calculator);
	c.wait("the second page", || t.page().page == 1)?;
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the engine is free", || t.settled())?;
	c.h.pump(200);
	check(rows().is_empty(), || format!("on the wrong page: {:?}", rows()))?;
	t.go_to(PageId { problem: 0, page: 0 });
	check(rows().len() == 9 && rows()[8] == row("7+7", "14"), || {
		format!("{:?}", rows())
	})?;
	drop((v, t));
	close(c)
}

/// After Cancel in a dialog from the Document Tools the keyboard is in the entry line again, where it was, and a click
/// in the empty history leaves it there.
fn calculator_dialog_cancelled(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some_and(|v| v.root.width() > 0))?;
	let v = t.calc_view().ok_or("no Calculator")?;
	calc_keys(c, &v, &["Escape"])?;
	type_keys(c, "12")?;
	// Only its group is open: the items are then in sight.
	let name = "2:Derivative at a Point...";
	tool(c, name)?;
	super::focus::tool(c.w.win.upcast_ref(), name).ok_or("no item")?;
	// The name of a group closes and opens it.
	for _ in 0..2 {
		c.h.pump(400);
		let [x, y] = centre(c, &tool(c, "4:Calculus")?)?;
		c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	}
	c.h.pump(400);
	let [x, y] = centre(c, &tool(c, name)?)?;
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	let (dlg, _) = c.h.dialog("Derivative at a Point", 10)?;
	c.h.focus(&dlg)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("cancelled", || !dlg.is_visible())?;
	focus_main(c)?;
	type_keys(c, "34")?;
	check(v.entry.text() == "1234", || format!("after Escape: {}", v.entry.text()))?;
	let b = v.root.compute_bounds(&c.w.win).ok_or("no place in the window")?;
	let (x, y) = (b.center().x().round(), (b.y() + b.height() / 4.0).round());
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"])?;
	c.h.pump(200);
	type_keys(c, "5")?;
	check(v.entry.text() == "12345", || {
		format!("after a click in the history: {}", v.entry.text())
	})?;
	drop((v, t));
	close(c)
}

/// The Finance Solver puts the value of what is typed in its place, and the lists beside its fields hold the numbers.
fn calculator_finance_values(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	for entry in ["a:=12", "b:=x+1", "c:={1,2}"] {
		calc_type(c, entry, false)?;
	}
	c.w.activate("finance-solver");
	let (dlg, _) = c.h.dialog("Finance Solver", 10)?;
	let entry = |name: &str| {
		find_named(dlg.upcast_ref(), name)
			.and_then(|e| e.downcast::<gtk::Entry>().ok())
			.ok_or_else(|| format!("no {name}"))
	};
	c.h.focus(&dlg)?;
	// The list holds the one number, over a field with a wrong text too, and says nothing about it.
	let n = entry("tvm.n")?;
	n.set_text("abc");
	c.h.xdotool(&["key", "alt+Down"])?;
	c.h.pump(400);
	c.h.shot("calculator-finance-list.png")?;
	c.h.xdotool(&["key", "Down", "End", "Return"])?;
	c.wait("the name", || n.text() == "a" && n.focus_child().is_some())?;
	c.h.xdotool(&["key", "Tab"])?;
	c.wait("the value of a", || n.text() == "12")?;
	let rate = entry("tvm.i")?;
	c.h.xdotool(&["type", "a/2"])?;
	c.h.xdotool(&["key", "Tab"])?;
	c.wait("a quotient", || rate.text() == "6")?;
	// Enter in the next field waits for the values of the others.
	n.set_text("a*30");
	let (value, payment) = (entry("tvm.pv")?, entry("tvm.pmt")?);
	value.set_text("√(2)");
	payment.grab_focus();
	payment.emit_activate();
	c.wait("the payment", || payment.text() == "\u{2212}0.084852813808236")?;
	c.h.shot("calculator-finance-solved.png")?;
	check(n.text() == "360" && value.text() == "√(2)", || {
		format!("{} {}", n.text(), value.text())
	})?;
	let stored = |name: &str| {
		let doc = t.doc.borrow();
		doc.problem(0).ok()?.variable(name).map(|v| v.value)
	};
	check(
		stored("tvm.n").as_deref() == Some("360") && stored("tvm.pv").as_deref() == Some("√(2)"),
		|| format!("{:?} {:?}", stored("tvm.n"), stored("tvm.pv")),
	)?;
	// Nothing typed here can store a variable.
	value.grab_focus();
	value.set_text("a:=5");
	payment.grab_focus();
	let said = c.h.answer("Error", "OK")?;
	check(said.starts_with("Input argument must be numeric"), || said.clone())?;
	c.wait("the field at fault", || value.focus_child().is_some())?;
	dlg.close();
	c.wait("closed", || !dlg.is_visible())?;
	let (_, r) = calc_type(c, "a", false)?;
	check(r == "12", || r.clone())?;
	close(c)
}

/// The Finance Solver names what is wrong and goes back to that field, and it keeps its size while its status changes.
fn calculator_finance_errors(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	c.w.activate("finance-solver");
	let (dlg, _) = c.h.dialog("Finance Solver", 10)?;
	let field = |name: &str| find_named(dlg.upcast_ref(), name).ok_or_else(|| format!("no {name}"));
	let entry =
		|name: &str| field(name).and_then(|e| e.downcast::<gtk::Entry>().map_err(|_| format!("{name} is no entry")));
	let has_keys = |e: &gtk::Entry| e.focus_child().is_some();
	c.h.focus(&dlg)?;
	c.h.pump(200);
	let size = (dlg.width(), dlg.height());
	let same = |when: &str| {
		c.h.pump(100);
		check((dlg.width(), dlg.height()) == size, || {
			format!("{when}: {:?}, first {size:?}", (dlg.width(), dlg.height()))
		})
	};
	entry("tvm.n")?.set_text("360");
	same("typed")?;
	let rate = entry("tvm.i")?;
	rate.grab_focus();
	same("the next field")?;
	rate.set_text("abc");
	entry("tvm.pv")?.grab_focus();
	let said = c.h.answer("Error", "OK")?;
	check(said.starts_with("Input argument must be numeric"), || said.clone())?;
	c.wait("the field at fault", || {
		has_keys(&rate) && rate.selection_bounds() == Some((0, 3))
	})?;
	// Its own value does not count when it is what Enter asks for, but nothing fits zeros.
	rate.emit_activate();
	let said = c.h.answer("Error", "OK")?;
	check(said.starts_with("No sign change"), || said.clone())?;
	c.wait("the field again", || has_keys(&rate))?;
	// The number of payments and the payment have errors of their own.
	entry("tvm.n")?.set_text("0");
	rate.set_text("5");
	entry("tvm.pv")?.set_text("100");
	for (name, text) in [("tvm.pmt", "No solution found"), ("tvm.n", "Domain error")] {
		let field = entry(name)?;
		field.grab_focus();
		field.emit_activate();
		let said = c.h.answer("Error", "OK")?;
		check(said.starts_with(text), || said.clone())?;
		c.wait("the calculated field again", || has_keys(&field))?;
	}
	entry("tvm.n")?.set_text("360");
	rate.set_text("6");
	entry("tvm.pv")?.set_text("x");
	entry("tvm.pmt")?.emit_activate();
	let said = c.h.answer("Error", "OK")?;
	check(said.starts_with("Input argument must be numeric"), || said.clone())?;
	let value = entry("tvm.pv")?;
	c.wait("the second field at fault", || has_keys(&value))?;
	value.set_text("200000");
	for name in ["tvm.ppy", "tvm.cpy", "tvm.pmtat"] {
		field(name)?.grab_focus();
		same(name)?;
	}
	let payment = entry("tvm.pmt")?;
	payment.grab_focus();
	payment.emit_activate();
	c.wait("the payment", || payment.text().starts_with('\u{2212}'))?;
	same("solved")?;
	entry("tvm.fv")?.grab_focus();
	same("left")?;
	// Escape closes it with a wrong value too, and asks nothing.
	entry("tvm.fv")?.set_text("x");
	c.h.focus(&dlg)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("closed", || !dlg.is_visible())?;
	c.h.pump(300);
	check(c.h.window("Error").is_none(), || "Escape brings an error".into())?;
	drop((t, dlg));
	close(c)
}

/// The Giac processes that this process started.
fn giacs() -> Vec<String> {
	// `PID (NAME) STATE PARENT …`; not every distribution has pgrep.
	let own = format!(" {} ", std::process::id());
	let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
	let stats = all.filter_map(|p| std::fs::read_to_string(p.path().join("stat")).ok());
	stats
		.filter_map(|s| {
			let (name, rest) = s.rsplit_once(") ")?;
			let ours = name.contains("giac") && rest.get(1..)?.starts_with(&own);
			ours.then(|| name.to_owned())
		})
		.collect()
}

/// Undo takes back a line that was typed and left, and showing its page leaves Redo as it is.
fn calculator_left_line(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	let page = |page| PageId { problem: 0, page };
	let line = || t.calc_view().map(|v| v.entry.text().to_string()).unwrap_or_default();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	t.insert_app(NewApp::Calculator);
	c.wait("the second page", || t.page() == page(1) && t.calc_view().is_some())?;
	t.go_to(page(0));
	c.wait("the first page", || t.page() == page(0) && t.calc_view().is_some())?;
	t.calc_view().ok_or("no Calculator")?.entry.set_text("1+2");
	t.go_to(page(1));
	c.wait("the line is in the document", || t.doc.borrow().can_undo())?;
	w.activate("undo");
	t.go_to(page(0));
	c.wait("the line is gone", || t.page() == page(0) && line().is_empty())
		.map_err(|e| format!("{e}: {}", line()))?;
	t.go_to(page(1));
	c.h.pump(100);
	check(t.doc.borrow().can_redo(), || "Redo is lost".into())?;
	w.activate("redo");
	t.go_to(page(0));
	c.wait("the line again", || line() == "1+2")
		.map_err(|e| format!("{e}: {}", line()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// An entry goes on when its page is left. Its Calculator gets the result, also when pages moved meanwhile.
fn calculator_left_entry(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	let page = |page| PageId { problem: 0, page };
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	// The engine is held while the pages change.
	let run = |text: &str| {
		let (gate, held) = mpsc::channel::<()>();
		let engine = t.cas(0);
		gtk::glib::spawn_future_local(async move {
			engine
				.call(move |_| {
					let _ = held.recv_timeout(Duration::from_secs(20));
				})
				.await;
		});
		let v = t.calc_view().ok_or("no Calculator")?;
		v.entry.set_text(text);
		v.entry.emit_activate();
		Ok::<_, String>(gate)
	};
	let rows = || t.calc_view().map(|v| v.rows()).unwrap_or_default();
	let line = || t.calc_view().map(|v| v.entry.text().to_string()).unwrap_or_default();
	let row = |a: &str, b: &str| (a.to_owned(), b.to_owned());
	// Left and shown again: it still runs there, and what is typed there stays.
	let gate = run("123+4")?;
	t.insert_app(NewApp::Calculator);
	c.wait("the second page", || t.page() == page(1) && t.calc_view().is_some())?;
	check(t.calc_view().is_some_and(|v| !v.busy()), || {
		"the other page runs".into()
	})?;
	t.go_to(page(0));
	let v = t.calc_view().ok_or("no Calculator")?;
	let stop = find_button(v.root.upcast_ref(), "Break").ok_or("no Break")?;
	c.wait("Break on the page shown again", || v.busy() && stop.is_mapped())?;
	v.entry.set_text("12+");
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the result", || rows() == [row("123+4", "127")])?;
	check(!stop.is_mapped() && !v.busy() && v.entry.text() == "12+", || {
		v.entry.text()
	})?;
	v.entry.set_text("");
	// The document has the line in another form: it is the same entry, so the line empties when it ends.
	let gate = run("2z")?;
	t.go_to(page(1));
	t.go_to(page(0));
	c.wait("the entry on its line", || line() == "2z")
		.map_err(|e| format!("{e}: {}", line()))?;
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("an empty line", || rows().len() == 2 && line().is_empty())
		.map_err(|e| format!("{e}: {}", line()))?;
	// Such an entry is saved while it runs, and its page is left before it ends.
	let gate = run("3z")?;
	c.h.pump(100);
	let file = nspire_doc::Document::open(&t.bytes()?).map_err(|e| e.to_string())?;
	match file.pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::App::Calculator(k)) => check(k.entries.len() == 2, || format!("{:?}", k.entries))?,
		other => return Err(format!("{other:?}")),
	}
	t.go_to(page(1));
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the engine is done", || t.settled())?;
	c.h.pump(100);
	t.go_to(page(0));
	c.wait("an empty line on the page that was left", || {
		rows().len() == 3 && line().is_empty()
	})
	.map_err(|e| format!("{e}: {} {:?}", line(), rows()))?;
	// The page before it goes: the result follows the Calculator.
	t.go_to(page(1));
	let gate = run("20+3")?;
	t.apply(Edit::DeletePage { page: page(0) });
	c.wait("one page", || {
		t.page() == page(0) && t.calc_view().is_some_and(|v| v.busy())
	})?;
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the result after the move", || rows() == [row("20+3", "23")])?;
	check(t.calc_view().is_some_and(|v| v.entry.text().is_empty()), || {
		"the entry line keeps the entry".into()
	})?;
	// Not on the page shown: the result waits there.
	let gate = run("30+3")?;
	t.insert_app(NewApp::Calculator);
	c.wait("a new page", || t.page() == page(1))?;
	gate.send(()).map_err(|e| e.to_string())?;

	c.wait("the engine is done", || t.settled())?;
	c.h.pump(100);
	check(rows().is_empty(), || format!("on the wrong page: {:?}", rows()))?;
	t.go_to(page(0));
	check(rows() == [row("20+3", "23"), row("30+3", "33")], || {
		format!("{:?}", rows())
	})?;
	// Break before the engine is free: the entry does not start.
	let gate = run("factor(2^293-1)")?;
	let v = t.calc_view().ok_or("no Calculator")?;
	let stop = find_button(v.root.upcast_ref(), "Break").ok_or("no Break")?;
	c.wait("Break for the waiting entry", || stop.is_mapped())?;
	stop.emit_clicked();
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("it did not start", || {
		v.rows()
			.last()
			.is_some_and(|r| r.0.contains("293") && r.1 == "Error: Break")
	})?;
	// F12 on another page is Break too.
	let gate = run("factor(2^293-1)")?;
	gate.send(()).map_err(|e| e.to_string())?;
	t.go_to(page(1));
	focus_main(c)?;
	t.focus_page();
	c.h.pump(100);
	check(!t.settled(), || "nothing runs".into())?;
	c.h.xdotool(&["key", "F12"])?;
	c.wait("Break from the other page", || t.settled())?;
	t.go_to(page(0));
	c.wait("its result", || rows().len() == 4 && rows()[3].1 == "Error: Break")?;
	// Its Calculator goes: the entry stops.
	let gate = run("factor(2^293-1)")?;
	gate.send(()).map_err(|e| e.to_string())?;
	t.apply(Edit::DeletePage { page: page(0) });
	c.wait("stopped", || t.settled())?;
	c.h.pump(100);
	check(rows().is_empty(), || format!("in another Calculator: {:?}", rows()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Undo while an entry runs takes that entry back, never the finished one before it.
fn calculator_undo_entry(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let rows = || t.calc_view().map(|v| v.rows()).unwrap_or_default();
	let line = || t.calc_view().map(|v| v.entry.text()).unwrap_or_default();
	let busy = || t.calc_view().is_some_and(|v| v.busy());
	let row = |a: &str, b: &str| (a.to_owned(), b.to_owned());
	let enter = |text: &str| {
		let v = t.calc_view().ok_or("no Calculator")?;
		v.entry.set_text(text);
		v.entry.emit_activate();
		Ok::<_, String>(())
	};
	// The entry waits until the engine is let go.
	let run = |text: &str| {
		let (gate, held) = mpsc::channel::<()>();
		let engine = t.cas(0);
		gtk::glib::spawn_future_local(async move {
			engine
				.call(move |_| {
					let _ = held.recv_timeout(Duration::from_secs(20));
				})
				.await;
		});
		enter(text)?;
		check(busy(), || format!("{text} does not run"))?;
		Ok::<_, String>(gate)
	};
	let settle = |gate: mpsc::Sender<()>| {
		gate.send(()).map_err(|e| e.to_string())?;
		c.wait("the engine is free", || t.settled())?;
		c.h.pump(200);
		check(
			gtk::Window::list_toplevels().iter().filter(|w| w.is_visible()).count() == 1,
			|| "a message".into(),
		)
	};
	// The first entry of a new page: the page stays.
	let gate = run("1+1")?;
	w.activate("undo");
	check(t.calc_view().is_some() && !busy() && line() == "1+1", line)?;
	settle(gate)?;
	check(rows().is_empty() && line() == "1+1", || format!("{:?}", rows()))?;
	// After finished entries: they stay, and the variable is not defined.
	for (n, text) in ["2+3", "4*5"].iter().enumerate() {
		enter(text)?;
		c.wait(text, || rows().len() == n + 1)?;
	}
	let two = [row("2+3", "5"), row("4*5", "20")];
	check(rows() == two, || format!("{:?}", rows()))?;
	let gate = run("k:=12+3")?;
	w.activate("undo");
	check(rows() == two && !busy() && line() == "k:=12+3", line)?;
	settle(gate)?;
	check(rows() == two && line() == "k:=12+3", || format!("{:?}", rows()))?;
	enter("k")?;
	c.wait("k", || rows().len() == 3)?;
	check(rows()[2] == row("k", "k"), || format!("{:?}", rows()))?;
	// A newer step goes first, and the entry goes on.
	let gate = run("7+7")?;
	t.insert_app(NewApp::Calculator);
	c.wait("a new page", || t.page().page == 1)?;
	w.activate("undo");
	c.wait("one page", || t.page().page == 0 && busy())?;
	settle(gate)?;
	c.wait("its result", || rows().len() == 4 && rows()[3] == row("7+7", "14"))?;
	// Other text in the line stays, and the entry is in the history as after Break.
	let gate = run("9+9")?;
	let v = t.calc_view().ok_or("no Calculator")?;
	v.entry.set_text("8+");
	w.activate("undo");
	settle(gate)?;
	c.wait("Break", || rows().len() == 5 && rows()[4] == row("9+9", "Error: Break"))?;
	check(line() == "8+", line)?;
	// Ctrl+Z right after Enter, whichever comes first.
	focus_main(c)?;
	v.entry.set_text("5*5");
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Return", "ctrl+z"])?;
	c.h.pump(1000);
	check(rows().len() == 5, || format!("{:?}", rows()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// On a full page each new answer is in sight above the entry line, also a high one, one after a look at the start and
/// the end of an output that is higher than the page.
fn calculator_newest_in_sight(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("no Calculator")?;
	let mut hidden = Vec::new();
	for i in 1..=24_usize {
		if i == 20 {
			v.show_first();
			c.h.pump(200);
		}
		let text = match i {
			8 => "Define dd(n)=Prgm:Local i:For i,1,n:Disp i:EndFor:EndPrgm".into(),
			9 | 22 => "dd(30)".into(),
			5 | 10 | 15 | 20 => format!("[[{i}/7][2/3][1/9]]"),
			_ => format!("{i}+900"),
		};
		v.entry.set_text(&text);
		v.entry.emit_activate();
		c.wait("the answer", || v.rows().len() == i && t.settled())?;
		c.h.pump(400);
		let of = |w: &gtk::Widget| w.compute_bounds(&v.root);
		let answer = v.item(2 * i - 1).and_then(|w| of(w.upcast_ref()));
		let below = answer.zip(of(v.entry.upcast_ref()));
		if below.is_none_or(|(r, line)| r.y() + r.height() > line.y() + 1.0) {
			hidden.push((i, below.map(|(r, line)| (r.y() + r.height(), line.y()))));
		}
	}
	c.h.shot("calculator-newest.png")?;
	drop((v, t));
	close(c)?;
	check(hidden.is_empty(), || {
		format!("{} of 24 hidden: {hidden:?}", hidden.len())
	})
}

/// Two entries wait, Undo twice.
fn calculator_two_undo(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let (gate, held) = mpsc::channel::<()>();
	let engine = t.cas(0);
	gtk::glib::spawn_future_local(async move {
		engine
			.call(move |_| {
				let _ = held.recv_timeout(Duration::from_secs(20));
			})
			.await;
	});
	let v = t.calc_view().ok_or("no Calculator")?;
	for text in ["1+1", "2+2", "3+3"] {
		v.entry.set_text(text);
		v.entry.emit_activate();
	}
	c.w.activate("undo");
	c.w.activate("undo");
	let two = v.entry.text();
	c.w.activate("redo");
	c.w.activate("redo");
	let redo = v.entry.text();
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the engine is free", || t.settled())?;
	c.h.pump(500);
	let rows = v.rows();
	drop((v, t));
	close(c)?;
	check(format!("{two}{redo}{rows:?}").contains("2+2"), || {
		"2+2 is nowhere".into()
	})
}

/// An entry waits, other text is in the line, one Undo.
fn calculator_undo_typed(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let (gate, held) = mpsc::channel::<()>();
	let engine = t.cas(0);
	gtk::glib::spawn_future_local(async move {
		engine
			.call(move |_| {
				let _ = held.recv_timeout(Duration::from_secs(20));
			})
			.await;
	});
	let v = t.calc_view().ok_or("no Calculator")?;
	for text in ["1+1", "2+2"] {
		v.entry.set_text(text);
		v.entry.emit_activate();
	}
	v.entry.set_text("9-8");
	c.w.activate("undo");
	let one = v.entry.text();
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the engine is free", || t.settled())?;
	c.h.pump(500);
	let rows = v.rows();
	drop((v, t));
	close(c)?;
	check(format!("{one}{rows:?}").contains("2+2"), || {
		format!("2+2 is nowhere: {one:?} {rows:?}")
	})
}

/// Two empty Calculators, an entry runs in the first, a page comes before it.
fn calculator_page_before(c: &Ctx) -> Result<(), String> {
	let page = |page: usize| PageId { problem: 0, page };
	let mut wrong = Vec::new();
	for typed in [false, true] {
		let t = c.w.new_document();
		t.insert_app(NewApp::Calculator);
		t.insert_page();
		t.insert_app(NewApp::Calculator);
		c.wait("the second page", || t.page() == page(1))?;
		t.go_to(page(0));
		c.wait("the first page", || t.page() == page(0) && t.calc_view().is_some())?;
		let (gate, held) = mpsc::channel::<()>();
		let engine = t.cas(0);
		gtk::glib::spawn_future_local(async move {
			engine
				.call(move |_| {
					let _ = held.recv_timeout(Duration::from_secs(20));
				})
				.await;
		});
		let v = t.calc_view().ok_or("no Calculator")?;
		v.entry.set_text("1+1");
		v.entry.emit_activate();
		if typed {
			v.entry.set_text("9-8");
		}
		t.apply(nspire_doc::Edit::AddPage {
			at: page(0),
			app: Some(NewApp::Notes),
		});
		c.h.pump(300);
		gate.send(()).map_err(|e| e.to_string())?;
		c.wait("the engine is free", || t.settled())?;
		c.h.pump(500);
		let entries = |p: usize| {
			let doc = t.doc.borrow();
			let app = doc
				.pane(PaneId {
					problem: 0,
					page: p,
					pane: 0,
				})
				.and_then(|p| p.app());
			match app {
				Ok(nspire_doc::App::Calculator(k)) => Some(
					k.entries
						.iter()
						.map(|e| (e.input.clone(), e.display.clone()))
						.collect::<Vec<_>>(),
				),
				_ => None,
			}
		};
		let now = (entries(1), entries(2));
		if now.0.as_ref().is_none_or(Vec::is_empty) {
			wrong.push(format!("typed {typed}: {now:?}"));
		}
		drop((v, t));
		close(c)?;
	}
	check(wrong.is_empty(), || wrong.join("; "))
}

/// What a file has of entries that wait, saved from their page and from another one.
fn calculator_saved_queue(c: &Ctx) -> Result<(), String> {
	let page = |page: usize| PageId { problem: 0, page };
	let mut wrong = Vec::new();
	for away in [false, true] {
		let t = c.w.new_document();
		t.insert_app(NewApp::Calculator);
		t.insert_page();
		t.insert_app(NewApp::Notes);
		t.go_to(page(0));
		c.wait("the first page", || t.page() == page(0) && t.calc_view().is_some())?;
		let (gate, held) = mpsc::channel::<()>();
		let engine = t.cas(0);
		gtk::glib::spawn_future_local(async move {
			engine
				.call(move |_| {
					let _ = held.recv_timeout(Duration::from_secs(20));
				})
				.await;
		});
		let v = t.calc_view().ok_or("no Calculator")?;
		for text in ["1+1", "2+2", "3+3"] {
			v.entry.set_text(text);
			v.entry.emit_activate();
		}
		v.entry.set_text("9-8");
		if away {
			t.go_to(page(1));
			c.h.pump(200);
		}
		let file = nspire_doc::Document::open(&t.bytes()?).map_err(|e| e.to_string())?;
		let saved = format!(
			"{:?}",
			file.pane(PaneId {
				problem: 0,
				page: 0,
				pane: 0
			})
			.and_then(|p| p.app())
		);
		let has: Vec<&str> = ["1+1", "2+2", "3+3", "9-8"]
			.into_iter()
			.filter(|x| saved.contains(x))
			.collect();
		if has.len() < 4 {
			wrong.push(format!("away {away}: only {has:?}"));
		}
		gate.send(()).map_err(|e| e.to_string())?;
		c.wait("the engine is free", || t.settled())?;
		c.h.pump(300);
		drop((v, t));
		close(c)?;
	}
	check(wrong.is_empty(), || wrong.join("; "))
}

/// Ctrl+C on a chosen answer copies it and keeps it chosen; Page Up, Page Down, Ctrl+Home and Ctrl+End move through a
/// long history. A name can be a text.
fn calculator_history_keys(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("no Calculator")?;
	for i in 1..=30_usize {
		let text = match i {
			1 => "#(\"a1\"):=5".into(),
			2 => "a1+1".into(),
			_ => format!("{i}+100"),
		};
		v.entry.set_text(&text);
		v.entry.emit_activate();
		c.wait("the answer", || v.rows().len() == i && t.settled())?;
	}
	check(v.rows()[1].1 == "6", || format!("{:?}", v.rows()[1]))?;
	let list = super::common::find_class(v.root.upcast_ref(), "calc-history").and_downcast::<gtk::ListView>();
	let a = list.and_then(|l| l.vadjustment()).ok_or("no history")?;
	let end = |a: &gtk::Adjustment| a.value() + a.page_size() >= a.upper() - 1.0;
	c.wait("the newest answer", || end(&a))?;
	v.entry.grab_focus();
	c.h.pump(300);
	c.h.xdotool(&["key", "Page_Up"])?;
	c.wait("a page up", || !end(&a) && a.value() > 0.0)
		.map_err(|e| format!("{e}: {} of {}, {}", a.value(), a.upper(), a.page_increment()))?;
	c.h.xdotool(&["key", "ctrl+Home"])?;
	c.wait("the oldest entry", || a.value() < 1.0)?;
	c.h.xdotool(&["key", "Page_Down"])?;
	c.wait("a page down", || a.value() > 1.0 && !end(&a))?;
	c.h.xdotool(&["key", "ctrl+End"])?;
	c.wait("the end", || end(&a))?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("the answer chosen", || {
		super::common::find_class(v.root.upcast_ref(), "calc-selected").is_some()
	})?;
	c.h.xdotool(&["key", "ctrl+c"])?;
	let text = std::rc::Rc::new(std::cell::RefCell::new(None));
	c.wait("the copied answer", || {
		let got = text.clone();
		let read = move |r: Result<Option<gtk::glib::GString>, _>| *got.borrow_mut() = r.ok().flatten();
		v.entry
			.clipboard()
			.read_text_async(None::<&gtk::gio::Cancellable>, read);
		text.borrow().as_deref() == Some("130")
	})
	.map_err(|e| format!("{e}: {text:?}"))?;
	check(
		super::common::find_class(v.root.upcast_ref(), "calc-selected").is_some(),
		|| "nothing is chosen any more".into(),
	)?;
	drop((v, t));
	close(c)
}
