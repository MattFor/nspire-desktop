//! Hostile documents and pastes: a page opens a huge document without a stall or unbounded memory, and a paste
//! keeps what a document can hold.

use super::*;
use nspire_doc::apps::{App, CalculatorEdit, HistoryEntry, ImageRef, Inline, NotesEdit, Paragraph};
use nspire_doc::image::Image;
use std::time::Instant;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	(
		"editor_notes_image_named_many_times",
		editor_notes_image_named_many_times,
	),
	("editor_calc_long_history", editor_calc_long_history),
	("editor_notes_paste_control_char", editor_notes_paste_control_char),
	("editor_python_long_program_typing", editor_python_long_program_typing),
	("editor_program_paste_control_char", editor_program_paste_control_char),
	("editor_sorter_long_history_edit", editor_sorter_long_history_edit),
	("editor_sorter_hidden_edit", editor_sorter_hidden_edit),
	("editor_sorter_shown_edit", editor_sorter_shown_edit),
	("editor_math_paste_control_char", editor_math_paste_control_char),
	("editor_lists_control_char", editor_lists_control_char),
	("editor_calc_engine_fault", editor_calc_engine_fault),
];

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Resident memory in MB.
fn rss_mb() -> u64 {
	std::fs::read_to_string("/proc/self/statm")
		.ok()
		.and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
		.unwrap_or(0)
		* 4
		/ 1024
}

/// Writes `bytes` to the test folder and opens them; the time until `ready` holds.
fn open_timed(c: &Ctx, name: &str, bytes: &[u8], ready: impl Fn(&DocTab) -> bool) -> Result<Duration, String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join(name);
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	let start = Instant::now();
	w.open_computer_document(path);
	c.h.wait("opened", 300, || {
		w.document_titles().len() == open + 1 && w.current_tab().is_some_and(|t| ready(&t))
	})?;
	Ok(start.elapsed())
}

fn close_current(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.wait("closed", 60, || c.w.document_titles().len() + 1 == open)
}

/// One 1000 × 1000 image shown 40 times on a Notes page shares one decoded texture: before, each
/// reference decoded the attachment again and kept its own 4 MB texture.
fn editor_notes_image_named_many_times(c: &Ctx) -> Result<(), String> {
	const SIDE: u32 = 1000;
	const REFS: usize = 40;
	let mut doc = Document::new(NewApp::Notes);
	let image = Image {
		width: SIDE,
		height: SIDE,
		rgba: (0..SIDE * SIDE).flat_map(|i| [(i % 251) as u8, 90, 200, 255]).collect(),
	};
	let name = doc.next_image_name(&image).map_err(|e| e.to_string())?;
	doc.apply(Edit::AddImage { image }).map_err(|e| e.to_string())?;
	let items = vec![Inline::Image(ImageRef::new(&name, SIDE, SIDE)); REFS];
	doc.apply(Edit::Notes {
		pane: PANE,
		edit: NotesEdit::SetParagraph {
			index: 0,
			paragraph: Paragraph::new(items),
		},
	})
	.map_err(|e| e.to_string())?;
	let bytes = doc.save().map_err(|e| e.to_string())?;
	let before = rss_mb();
	open_timed(c, "hostile-images.tns", &bytes, |t| {
		t.notes_view().is_some_and(|v| v.pictures().len() == REFS)
	})?;
	c.h.pump(500);
	let grown = rss_mb().saturating_sub(before);
	close_current(c)?;
	// One decoded copy is 4 MB; shared, 40 references cost little more than that.
	check(grown < 64, || {
		format!("{REFS} references to one {SIDE}x{SIDE} image grew memory by {grown} MB: one texture per reference")
	})
}

/// A Calculator page with 50 000 history entries (about 6 MB of XML) opens with only its newest 1000 entries built
/// on the GTK thread; Delete on the newest shown row removes the document's last entry, not one 49 000 earlier.
fn editor_calc_long_history(c: &Ctx) -> Result<(), String> {
	const ROWS: usize = 50_000;
	let mut doc = Document::new(NewApp::Calculator);
	doc.apply(Edit::Calculator {
		pane: PANE,
		edit: CalculatorEdit::Push(HistoryEntry::new("1+1", "2")),
	})
	.map_err(|e| e.to_string())?;
	let mut pkg = nspire_tns::Package::read(&doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.ok_or("Problem1.xml")?;
	let xml = e.xml().map_err(|e| e.to_string())?;
	let (start, end) = (
		xml.find("<sp:erow").ok_or("no erow")?,
		xml.find("</sp:erow>").ok_or("no erow end")? + "</sp:erow>".len(),
	);
	let xml = format!("{}{}{}", &xml[..start], xml[start..end].repeat(ROWS), &xml[end..]);
	let header = e.cipher_header();
	e.set_xml(&xml, header).map_err(|e| e.to_string())?;
	let bytes = pkg.write().map_err(|e| e.to_string())?;
	let took = open_timed(c, "hostile-history.tns", &bytes, |t| t.calc_view().is_some())?;
	c.h.pump(200);
	let t = c.w.current_tab().ok_or("no tab")?;
	let v = t.calc_view().ok_or("calc view")?;
	let shown = v.rows().len();
	let entries = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Calculator(calc)) => calc.entries.len(),
		_ => 0,
	};
	check(shown == 1000, || {
		format!("a {ROWS}-entry history took {took:?} to open, {shown} rows built on the GTK thread")
	})?;
	// The newest result, then Delete: the document loses its last entry.
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Up"])?;
	c.wait("selected", || v.selected() == Some(1999))?;
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("deleted", || entries() == ROWS - 1)?;
	check(v.rows().len() == 999, || format!("{} rows", v.rows().len()))?;
	drop((v, t));
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.h.wait("closed", 60, || c.w.document_titles().len() + 1 == open)
}

/// A form feed pasted into a saved Notes page is dropped as it comes in: before, every store of the
/// page was refused, the tab stayed clean, and Close lost what was typed after it without a question.
fn editor_notes_paste_control_char(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	v.buffer().insert_at_cursor("Saved text. ");
	v.flush();
	w.save_tab_to(&t, &c.docs.join("hostile-control.tns"))?;
	check(!t.dirty(), || "dirty right after Save".into())?;
	v.buffer().insert_at_cursor("Pasted\u{c}text.\u{b} Typed after it.");
	v.flush();
	c.h.pump(300);
	close_dialogs(c);
	let stored = stored_notes(&t).map(|n| n.plain_text()).unwrap_or_default();
	let (dirty, shown) = (t.dirty(), v.text());
	check(
		stored.contains("Pastedtext. Typed after it.") && dirty && !shown.contains(['\u{b}', '\u{c}']),
		|| format!("the page shows {shown:?}, the document holds {stored:?}, dirty {dirty}"),
	)?;
	drop((v, t));
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.h.wait("closed", 60, || c.w.document_titles().len() + 1 == open)
}

/// A Python editor page with a 20 000-line program: a typed character costs little on the GTK thread, and the
/// colours follow once typing pauses. Before, each change tokenized and tagged the whole program.
fn editor_python_long_program_typing(c: &Ctx) -> Result<(), String> {
	const LINES: usize = 20_000;
	let source = "x = 1  # count\nif x > 0: print('ok', 2.5)\n".repeat(LINES / 2);
	let doc = Document::new(NewApp::PythonEditor {
		name: "big.py".into(),
		source,
	});
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "hostile-python.tns", &bytes, |t| t.python_view().is_some())?;
	c.h.pump(300);
	let b =
		c.w.current_tab()
			.and_then(|t| t.python_view())
			.ok_or("python view")?
			.buffer();
	let mut it = b.start_iter();
	let start = thread_cpu();
	for _ in 0..5 {
		b.insert(&mut it, "y");
	}
	let per_key = (thread_cpu() - start) / 5;
	b.insert(&mut it, " = 'z' ");
	c.h.pump(600);
	// `yyyyy = 'z' x = 1`: the new string is coloured once typing paused.
	let string = b.tag_table().lookup("py-string").ok_or("py-string tag")?;
	let coloured = b.iter_at_offset(9).has_tag(&string);
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.h.wait("closed", 60, || c.w.document_titles().len() + 1 == open)?;
	check(per_key < Duration::from_millis(100) && coloured, || {
		format!(
			"one typed character in a {LINES}-line program took {per_key:?} of the GTK thread; string coloured: {coloured}"
		)
	})
}

/// The Program Editor: a form feed pasted into a saved program is dropped, so the lines after it are
/// stored and the tab is dirty.
fn editor_program_paste_control_char(c: &Ctx) -> Result<(), String> {
	for text in ["\nDisp 2\nDisp 3", "\nDisp 2\u{c}\nDisp 3"] {
		let (stored, dirty) = program_after_paste(c, text)?;
		check(stored.contains("Disp 3") && !stored.contains('\u{c}') && dirty, || {
			format!("{text:?}: the program holds {stored:?}, dirty {dirty}")
		})?;
	}
	Ok(())
}

/// A saved program `Disp 1`, then `text` typed after it and stored: the stored body and whether the tab is dirty.
fn program_after_paste(c: &Ctx, text: &str) -> Result<(String, bool), String> {
	let w = &c.w;
	let t = w.new_document();
	w.activate("insert-program");
	let (dlg, _) = c.h.dialog("New", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("ff");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("Program Editor", || t.program_view().0.is_some())?;
	let v = t.program_view().0.ok_or("program")?;
	let b = v.buffer();
	b.insert_at_cursor("Disp 1");
	v.flush();
	w.save_tab_to(&t, &c.docs.join("hostile-program.tns"))?;
	check(!t.dirty(), || "dirty right after Save".into())?;
	b.insert_at_cursor(text);
	v.flush();
	c.h.pump(300);
	close_dialogs(c);
	let stored = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(App::Program(p)) => p.body.join("\n"),
		_ => String::new(),
	};
	let dirty = t.dirty();
	drop((v, t));
	let open = w.document_titles().len();
	w.activate("close-document");
	if dirty {
		c.h.answer("Save Document", "No")?;
	}
	c.h.wait("closed", 60, || w.document_titles().len() + 1 == open)?;
	Ok((stored, dirty))
}

const HISTORY_ROWS: usize = 60_000;

/// A Notes page 1.1 and a Calculator page 1.2 with `HISTORY_ROWS` entries, as saved bytes (about 23 KB).
fn long_history_doc() -> Result<Vec<u8>, String> {
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(NewApp::Calculator),
	})
	.map_err(|e| e.to_string())?;
	doc.apply(Edit::Calculator {
		pane: PaneId { page: 1, ..PANE },
		edit: CalculatorEdit::Push(HistoryEntry::new("1+1", "2")),
	})
	.map_err(|e| e.to_string())?;
	let mut pkg = nspire_tns::Package::read(&doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.ok_or("Problem1.xml")?;
	let xml = e.xml().map_err(|e| e.to_string())?;
	let (start, end) = (
		xml.find("<sp:erow").ok_or("no erow")?,
		xml.find("</sp:erow>").ok_or("no erow end")? + "</sp:erow>".len(),
	);
	let xml = format!(
		"{}{}{}",
		&xml[..start],
		xml[start..end].repeat(HISTORY_ROWS),
		&xml[end..]
	);
	let header = e.cipher_header();
	e.set_xml(&xml, header).map_err(|e| e.to_string())?;
	pkg.write().map_err(|e| e.to_string())
}

/// Page 1.2 is a Calculator with 60 000 entries, never visited: an edit on 1.1 does not fill the hidden Page Sorter
/// (and so does not render 1.2), and the sorter, once shown, has its rows.
fn editor_sorter_long_history_edit(c: &Ctx) -> Result<(), String> {
	let bytes = long_history_doc()?;
	c.w.show_toolbox("explorer");
	open_timed(c, "hostile-sorter-history.tns", &bytes, |t| t.notes_view().is_some())?;
	c.h.pump(500);
	let t = c.w.current_tab().ok_or("tab")?;
	let v = t.notes_view().ok_or("notes on 1.1")?;
	let first = c.w.sorter.first_child();
	v.buffer().insert_at_cursor("x");
	v.flush();
	c.h.pump(200);
	let refilled = c.w.sorter.first_child() != first;
	c.w.show_toolbox("sorter");
	c.wait("sorter rows", || {
		find_named(c.w.sorter.upcast_ref(), "page:0:1").is_some()
	})?;
	c.w.show_toolbox("explorer");
	drop((v, t));
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.h.wait("closed", 60, || c.w.document_titles().len() + 1 == open)?;
	check(!refilled, || {
		format!(
			"one stored edit on page 1.1 beside an unvisited {HISTORY_ROWS}-entry Calculator on 1.2 refilled the \
			 hidden Page Sorter"
		)
	})
}

/// The rendering inside the Page Sorter thumbnail of row `name`.
fn thumb_page(c: &Ctx, name: &str) -> Option<gtk::Widget> {
	let row = find_named(c.w.sorter.upcast_ref(), name)?;
	row.first_child()?.last_child()?.first_child()?.first_child()
}

/// While the Page Sorter shows, an edit on 1.1 keeps the rows and the thumbnail of 1.2, a Calculator with 60 000
/// entries never visited, and Undo reuses it; an edit of 1.2 renders that one page again. Before, each stored edit
/// refilled every row and rendered 1.2 again from a save and a read of the whole document.
fn editor_sorter_shown_edit(c: &Ctx) -> Result<(), String> {
	let bytes = long_history_doc()?;
	c.w.show_toolbox("explorer");
	open_timed(c, "hostile-sorter-shown.tns", &bytes, |t| t.notes_view().is_some())?;
	c.w.show_toolbox("sorter");
	c.wait("sorter rows", || thumb_page(c, "page:0:1").is_some())?;
	c.h.pump(300);
	let (row, thumb) = (
		find_named(c.w.sorter.upcast_ref(), "page:0:0"),
		thumb_page(c, "page:0:1"),
	);
	let t = c.w.current_tab().ok_or("tab")?;
	let v = t.notes_view().ok_or("notes on 1.1")?;
	v.buffer().insert_at_cursor("x");
	v.flush();
	c.h.pump(200);
	let kept = find_named(c.w.sorter.upcast_ref(), "page:0:0") == row && thumb_page(c, "page:0:1") == thumb;
	// Undo refills the rows; the rendering of 1.2 is reused, not built again.
	c.w.activate("undo");
	c.h.pump(300);
	let undone = thumb_page(c, "page:0:1") == thumb;
	let row = find_named(c.w.sorter.upcast_ref(), "page:0:0");
	t.apply(Edit::Calculator {
		pane: PaneId { page: 1, ..PANE },
		edit: CalculatorEdit::Push(HistoryEntry::new("2+2", "4")),
	});
	c.h.pump(200);
	let renewed = thumb_page(c, "page:0:1").is_some_and(|p| Some(&p) != thumb.as_ref())
		&& find_named(c.w.sorter.upcast_ref(), "page:0:0") == row;
	c.w.show_toolbox("explorer");
	drop((v, t));
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.h.wait("closed", 60, || c.w.document_titles().len() + 1 == open)?;
	check(kept && undone && renewed, || {
		format!(
			"beside an unvisited {HISTORY_ROWS}-entry Calculator: rows and thumbnail kept: {kept}; thumbnail reused \
			 after Undo: {undone}; renewed after an edit of 1.2, rows kept: {renewed}"
		)
	})
}

/// A stored edit in a 50-page document of 40 KB Notes pages does not fill the hidden Page Sorter.
fn editor_sorter_hidden_edit(c: &Ctx) -> Result<(), String> {
	let long = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(700);
	let mut doc = Document::new(NewApp::Notes);
	for page in 0..50 {
		if page > 0 {
			doc.apply(Edit::AddPage {
				at: PageId { problem: 0, page },
				app: Some(NewApp::Notes),
			})
			.map_err(|e| e.to_string())?;
		}
		doc.apply(Edit::Notes {
			pane: PaneId { page, ..PANE },
			edit: NotesEdit::SetText(long.clone()),
		})
		.map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	c.w.show_toolbox("explorer");
	open_timed(c, "hostile-sorter-50.tns", &bytes, |t| t.notes_view().is_some())?;
	c.h.pump(500);
	let v = c.w.current_tab().and_then(|t| t.notes_view()).ok_or("notes")?;
	let first = c.w.sorter.first_child();
	v.buffer().insert_at_cursor("x");
	v.flush();
	c.h.pump(200);
	let refilled = c.w.sorter.first_child() != first;
	drop(v);
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.h.wait("closed", 60, || c.w.document_titles().len() + 1 == open)?;
	check(!refilled, || {
		"one stored edit on page 1.1 of a 50-page document of 40 KB pages refilled the hidden Page Sorter".into()
	})
}

/// Math boxes and the Calculator entry line: pasted text loses the characters a document cannot hold.
fn editor_math_paste_control_char(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("calculator")?;
	v.entry.insert_text("1+\u{c}2\u{1}");
	let text = v.entry.text().to_string();
	v.entry.set_text("");
	c.h.pump(200);
	let dirty = t.dirty();
	drop((v, t));
	let open = w.document_titles().len();
	w.activate("close-document");
	if dirty {
		c.h.answer("Save Document", "No")?;
	}
	c.h.wait("closed", 60, || w.document_titles().len() + 1 == open)?;
	check(text == "1+2", || format!("the entry line holds {text:?}"))
}

/// A Lists cell keeps what was typed without the characters a document cannot hold: before, the store of the cell
/// was refused and the entry lost.
fn editor_lists_control_char(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	v.begin_edit(Some("1\u{c}2\u{1}".into()));
	v.end_edit(true);
	c.h.pump(300);
	close_dialogs(c);
	let cells: Vec<String> = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s
			.columns
			.iter()
			.flat_map(|c| c.cells.iter().map(|c| c.data.clone()))
			.collect(),
		_ => Vec::new(),
	};
	drop((v, t));
	let open = w.document_titles().len();
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.h.wait("closed", 60, || w.document_titles().len() + 1 == open)?;
	check(cells == ["12"], || format!("the page holds {cells:?}"))
}

/// A panic in one evaluation ends only that engine: the next entry starts a fresh one with the problem's variables.
/// Before, every later entry of the document showed "Error: Internal error" until it was opened again.
fn editor_calc_engine_fault(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "a:=5", false)?;
	let cas = t.cas(0);
	let fault = cas.call(|_| -> u8 { panic!("a fault in one evaluation") });
	let lost = glib::MainContext::default().block_on(fault).is_none();
	drop(cas);
	let (_, result) = calc_type(c, "a+1", false)?;
	drop(t);
	let open = w.document_titles().len();
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.h.wait("closed", 60, || w.document_titles().len() + 1 == open)?;
	check(lost && result == "6", || {
		format!(
			"the faulty call ended with a value: {}; a+1 then gave {result:?}",
			!lost
		)
	})
}
