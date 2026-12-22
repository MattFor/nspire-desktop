//! Review cases (wave 2, 2026-12-12): hostile documents that a page must open without a stall or unbounded
//! memory. Each case builds its document from bytes and fails while the defect is there.

use super::*;
use nspire_doc::apps::{CalculatorEdit, HistoryEntry, ImageRef, Inline, NotesEdit, Paragraph};
use nspire_doc::image::Image;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("older_notes_image_copies", older_notes_image_copies),
	("older_calc_history_rows", older_calc_history_rows),
	("older_python_colour_per_key", older_python_colour_per_key),
	(
		"older_notes_control_char_loses_text",
		older_notes_control_char_loses_text,
	),
	("older_sorter_refill_per_edit", older_sorter_refill_per_edit),
	(
		"older_program_control_char_loses_text",
		older_program_control_char_loses_text,
	),
	("older_sorter_long_history_per_edit", older_sorter_long_history_per_edit),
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
	let start = CpuInstant::now();
	w.open_computer_document(path);
	c.h.wait("opened", 300, || {
		w.document_titles().len() == open + 1 && w.current_tab().is_some_and(|t| ready(&t))
	})?;
	Ok(start.elapsed())
}

/// Closes the current document unsaved.
fn close_current(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.wait("closed or asked", 60, || {
		c.w.document_titles().len() + 1 == open || c.h.window("Save Document").is_some()
	})?;
	if c.h.window("Save Document").is_some() {
		c.h.answer("Save Document", "No")?;
	}
	c.h.wait("closed", 60, || c.w.document_titles().len() + 1 == open)
}

/// One 1000 × 1000 image shown 40 times on a Notes page. Each reference decodes the attachment again and keeps its
/// own texture (`ui/notes.rs` `insert_piece` → `Image::from_bmp`, `picture` → `glib::Bytes::from`), so memory
/// grows by 4 MB a reference; a document can name one image thousands of times.
fn older_notes_image_copies(c: &Ctx) -> Result<(), String> {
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
	open_timed(c, "review-images.tns", &bytes, |t| {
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

/// A Calculator page with 50 000 history entries (about 6 MB of XML). Every entry becomes a row of widgets on the
/// GTK thread at open (`ui/calc.rs` `CalcView::new` → `add_row`), with no cap.
fn older_calc_history_rows(c: &Ctx) -> Result<(), String> {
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
	let took = open_timed(c, "review-history.tns", &bytes, |t| t.calc_view().is_some())?;
	c.h.pump(200);
	let shown = c.w.current_tab().and_then(|t| t.calc_view()).map(|v| v.rows().len());
	close_current(c)?;
	check(took < Duration::from_secs(5), || {
		format!("a {ROWS}-entry history took {took:?} to open ({shown:?} rows built on the GTK thread)")
	})
}

/// A Python editor page with a 20 000-line program. Each buffer change runs `colour` (`ui/python.rs`), which
/// slices the whole buffer, tokenizes it and tags every token again: typing lags with the program's size, as the
/// Program Editor did before 863459f.
fn older_python_colour_per_key(c: &Ctx) -> Result<(), String> {
	const LINES: usize = 20_000;
	let source = "x = 1  # count\nif x > 0: print('ok', 2.5)\n".repeat(LINES / 2);
	let doc = Document::new(NewApp::PythonEditor {
		name: "big.py".into(),
		source,
	});
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "review-python.tns", &bytes, |t| t.python_view().is_some())?;
	c.h.pump(300);
	let b =
		c.w.current_tab()
			.and_then(|t| t.python_view())
			.ok_or("python view")?
			.buffer();
	let mut it = b.start_iter();
	let start = CpuInstant::now();
	for _ in 0..5 {
		b.insert(&mut it, "y");
	}
	let per_key = start.elapsed() / 5;
	c.h.pump(200);
	close_current(c)?;
	check(per_key < Duration::from_millis(100), || {
		format!("one typed character in a {LINES}-line program took {per_key:?} on the GTK thread")
	})
}

/// Text pasted from a PDF can hold a form feed (U+000C), which XML cannot carry. The Notes view keeps it, but every
/// store of the page is then refused as one transaction (`check_text`, an error dialog), so nothing typed on the
/// page after it reaches the document. The journal has no new step, so a saved tab stays clean: Close asks nothing
/// and Save writes the old page and marks it saved.
fn older_notes_control_char_loses_text(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	v.buffer().insert_at_cursor("Saved text. ");
	v.flush();
	w.save_tab_to(&t, &c.docs.join("review-control.tns"))?;
	check(!t.dirty(), || "dirty right after Save".into())?;
	v.buffer().insert_at_cursor("Pasted\u{c}text. Typed after it.");
	v.flush();
	c.h.pump(300);
	close_dialogs(c);
	let stored = stored_notes(&t).map(|n| n.plain_text()).unwrap_or_default();
	let dirty = t.dirty();
	let shown = v.text();
	close_current(c)?;
	check(stored.contains("Typed after it") || dirty, || {
		format!(
			"the page shows {shown:?}, the document holds {stored:?} and the tab is clean: Close drops the text \
			 without a question"
		)
	})
}

/// Row 92 with a long history: page 1.2 is a Calculator with 60 000 entries, never visited. Each stored edit on page
/// 1.1 refills the Page Sorter, whose thumbnail of 1.2 is `preview::pane_content`: a `gtk::Grid` with two labels
/// per entry, built again every time.
fn older_sorter_long_history_per_edit(c: &Ctx) -> Result<(), String> {
	const ROWS: usize = 60_000;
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
	let xml = format!("{}{}{}", &xml[..start], xml[start..end].repeat(ROWS), &xml[end..]);
	let header = e.cipher_header();
	e.set_xml(&xml, header).map_err(|e| e.to_string())?;
	let bytes = pkg.write().map_err(|e| e.to_string())?;
	let took = open_timed(c, "review-sorter-history.tns", &bytes, |t| t.notes_view().is_some())?;
	c.h.pump(500);
	let t = c.w.current_tab().ok_or("tab")?;
	let v = t.notes_view().ok_or("notes on 1.1")?;
	let start = CpuInstant::now();
	v.buffer().insert_at_cursor("x");
	v.flush();
	let edit = start.elapsed();
	c.h.pump(200);
	let start = CpuInstant::now();
	t.fill_sorter(&gtk::ListBox::new());
	let fill = start.elapsed();
	let start = CpuInstant::now();
	let saved = t.doc.borrow().save().map_err(|e| e.to_string())?;
	let save = start.elapsed();
	let start = CpuInstant::now();
	let _ = nspire_tns::Document::read(&saved);
	let read = start.elapsed();
	close_current(c)?;
	check(edit < Duration::from_millis(500), || {
		format!(
			"one stored edit on page 1.1 took {edit:?} beside an unvisited {ROWS}-entry Calculator on 1.2 \
			 ({} KB file; open {took:?}); alone: fill_sorter {fill:?}, save {save:?}, Document::read {read:?}",
			bytes.len() / 1024
		)
	})
}

/// Row 90 in the Program Editor: a form feed pasted into a program makes every store of it fail (`check_text`), and
/// the saved tab stays clean, so Close drops what was typed.
fn older_program_control_char_loses_text(c: &Ctx) -> Result<(), String> {
	let (stored, dirty) = program_after_paste(c, "\nDisp 2\nDisp 3")?;
	check(stored.contains("Disp 3") || dirty, || {
		format!("control without a form feed: {stored:?}")
	})?;
	let (stored, dirty) = program_after_paste(c, "\nDisp 2\u{c}\nDisp 3")?;
	check(stored.contains("Disp 3") || dirty, || {
		format!("the program holds {stored:?} and the tab is clean: Close drops the typed lines without a question")
	})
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
	w.save_tab_to(&t, &c.docs.join("review-program.tns"))?;
	check(!t.dirty(), || "dirty right after Save".into())?;
	b.insert_at_cursor(text);
	v.flush();
	c.h.pump(300);
	close_dialogs(c);
	let stored = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Program(p)) => p.body.join("\n"),
		_ => String::new(),
	};
	let dirty = t.dirty();
	close_current(c)?;
	Ok((stored, dirty))
}

/// Every stored edit refreshes the window (`changed` → `refresh_window` → `refresh_document_ui`), which refills the
/// Page Sorter whether it shows or not (`fill_sorter`): a row and a thumbnail per page, and for each page not yet
/// visited a full `save()` and `nspire_tns::Document::read` of the document, then a preview per pane. A 50-page
/// document (TI's limit for a problem) with 40 KB of Notes text a page makes each typed word cost all of that.
fn older_sorter_refill_per_edit(c: &Ctx) -> Result<(), String> {
	let long = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(700);
	let one = sorter_edit_time(c, 1, &long)?;
	let short = sorter_edit_time(c, 50, "A short note.")?;
	let fifty = sorter_edit_time(c, 50, &long)?;
	check(fifty.0 < Duration::from_millis(500), || {
		format!(
			"one stored edit on page 1.1 took {:?} in a 50-page document of 40 KB pages ({} KB; fill_sorter {:?}, \
			 save {:?}), {:?} with one such page, {:?} with 50 short pages (fill_sorter {:?})",
			fifty.0, fifty.1, fifty.2, fifty.3, one.0, short.0, short.2
		)
	})
}

/// One stored Notes edit on page 1.1 of a document of `pages` pages of `text`: its time, the file size in KB, and
/// the time of one `fill_sorter` and one `save` alone.
fn sorter_edit_time(c: &Ctx, pages: usize, text: &str) -> Result<(Duration, usize, Duration, Duration), String> {
	let mut doc = Document::new(NewApp::Notes);
	let text = text.to_owned();
	for page in 0..pages {
		if page > 0 {
			doc.apply(Edit::AddPage {
				at: PageId { problem: 0, page },
				app: Some(NewApp::Notes),
			})
			.map_err(|e| e.to_string())?;
		}
		doc.apply(Edit::Notes {
			pane: PaneId { page, ..PANE },
			edit: NotesEdit::SetText(text.clone()),
		})
		.map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, &format!("review-sorter-{pages}.tns"), &bytes, |t| {
		t.notes_view().is_some()
	})?;
	c.h.pump(500);
	let v = c.w.current_tab().and_then(|t| t.notes_view()).ok_or("notes")?;
	let start = CpuInstant::now();
	v.buffer().insert_at_cursor("x");
	v.flush();
	let edit = start.elapsed();
	c.h.pump(200);
	let t = c.w.current_tab().ok_or("tab")?;
	let start = CpuInstant::now();
	t.fill_sorter(&gtk::ListBox::new());
	let fill = start.elapsed();
	let start = CpuInstant::now();
	let _ = t.doc.borrow().save();
	let save = start.elapsed();
	close_current(c)?;
	Ok((edit, bytes.len() / 1024, fill, save))
}
