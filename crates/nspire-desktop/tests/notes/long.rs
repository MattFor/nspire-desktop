//! A page with more boxes than a page builds at once.

use super::*;
use nspire_doc::Document;
use nspire_doc::apps::{MathBox, NotesEdit, Paragraph};

/// The page opens with its first boxes and builds the others as the reader or the caret comes to them; until then
/// they count as text to every store, and Deactivate All reaches them.
pub(super) fn editor_notes_long_page(c: &Ctx) -> Result<(), String> {
	const LINES: usize = 70;
	const BOXES: usize = LINES * 20;
	let w = &c.w;
	let open = w.document_titles().len();
	let mut doc = Document::new(NewApp::Notes);
	let pane = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	let line = |i: usize| (i * 20..(i + 1) * 20).map(|k| format!("{k}+1"));
	for i in 0..=LINES {
		let paragraph = if i < LINES {
			Paragraph::new(line(i).map(|t| Inline::Math(MathBox::from_text(&t))).collect())
		} else {
			Paragraph::text("end")
		};
		let edit = if i == 0 {
			NotesEdit::SetParagraph { index: 0, paragraph }
		} else {
			NotesEdit::InsertParagraph { index: i, paragraph }
		};
		doc.apply(Edit::Notes { pane, edit }).map_err(|e| e.to_string())?;
	}
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(NewApp::Notes),
	})
	.map_err(|e| e.to_string())?;
	let path = c.h.home.join("long-page.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	c.h.pump(500);
	let first = v.math_boxes().len();
	check((1..BOXES).contains(&first), || format!("{first} boxes at once"))?;
	let want: Vec<String> = (0..LINES)
		.map(|i| line(i).collect())
		.chain(std::iter::once("end".to_owned()))
		.collect();
	let whole = |v: &nspire_desktop::ui::notes::NotesView| v.text().split('\n').eq(want.iter().map(String::as_str));
	check(whole(&v), || "the page lost text before it was built".into())?;
	let scroll = v.view.vadjustment().ok_or("no scrolling")?;
	c.h.wait("every box built by scrolling", 60, || {
		scroll.set_value(scroll.upper());
		v.math_boxes().len() == BOXES
	})
	.map_err(|e| format!("{e}: {}", v.math_boxes().len()))?;
	v.flush();
	check(whole(&v) && !t.dirty(), || "building the page changed it".into())?;
	let again = || -> Result<nspire_desktop::ui::notes::NotesView, String> {
		for page in [1, 0] {
			t.go_to(PageId { problem: 0, page });
			c.wait("the other page", || {
				t.notes_view()
					.is_some_and(|v| v.math_boxes().is_empty() == (page == 1))
			})?;
		}
		t.notes_view().ok_or_else(|| "notes".into())
	};
	// The caret at the end builds the page before it and stays at the end.
	let v = again()?;
	let b = v.buffer();
	b.place_cursor(&b.end_iter());
	c.h.wait("every box built for the caret", 60, || v.math_boxes().len() == BOXES)?;
	b.insert_at_cursor("ing");
	v.flush();
	let n = stored_notes(&t)?;
	check(
		n.paragraphs.len() == LINES + 1 && n.paragraphs[LINES].plain_text() == "ending",
		|| format!("{} paragraphs, last {:?}", n.paragraphs.len(), n.paragraphs.last()),
	)?;
	w.activate("undo");
	c.wait("undone", || {
		stored_notes(&t).is_ok_and(|n| n.paragraphs[LINES].plain_text() == "end")
	})?;
	let v = again()?;
	check(v.math_boxes().len() < BOXES, || "built at once".into())?;
	w.activate("notes-deactivate-all");
	let n = stored_notes(&t)?;
	let items = n.paragraphs.iter().flat_map(|p| &p.items);
	let off = items
		.filter(|i| matches!(i, Inline::Math(m) if !m.active()))
		.count();
	check(off == BOXES, || format!("{off} of {BOXES} boxes deactivated"))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
