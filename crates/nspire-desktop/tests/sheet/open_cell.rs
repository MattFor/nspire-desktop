//! What is typed in a cell and not entered yet when the document is saved, closed or undone.

use super::*;
use nspire_desktop::model::lists::FORMULA_ROW;
use nspire_doc::apps::{NotesEdit, Paragraph};

/// A saved document with a Lists page, and `text` typed in A1 without Enter.
fn type_in_cell(c: &Ctx, name: &str, text: &str) -> Result<DocTab, String> {
	let bytes = Document::new(NewApp::Lists).save().map_err(|e| e.to_string())?;
	open_timed(c, name, &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	focus_main(c)?;
	let v = t.lists_view().ok_or("lists")?;
	v.focus();
	c.h.xdotool(&["type", "--delay", "40", text])?;
	c.wait("typed", || v.entry.is_mapped() && v.entry.text() == text)?;
	Ok(t)
}

/// A1 of the page as `formula=value`.
fn a1(doc: &Document) -> String {
	a1_on(doc, PANE)
}

fn a1_on(doc: &Document, pane: PaneId) -> String {
	match doc.pane(pane).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns[0].cell(1).map(|c| format!("{}={}", c.formula, c.data)),
		_ => None,
	}
	.unwrap_or_default()
}

/// A formula that reads itself does not go in: TI's message, then the editor with the text again.
pub fn editor_lists_reads_itself(c: &Ctx) -> Result<(), String> {
	let t = type_in_cell(c, "reads-itself.tns", "=a1+1")?;
	let v = t.lists_view().ok_or("lists")?;
	c.h.xdotool(&["key", "Return"])?;
	let text = c.h.answer("Syntax Error", "OK")?;
	check(text.contains("Circular definition"), || text)?;
	c.h.pump(200);
	check(
		v.entry.is_mapped() && v.entry.text() == "=a1+1" && a1(&t.doc.borrow()).is_empty(),
		|| format!("{:?} {}", v.entry.text(), a1(&t.doc.borrow())),
	)?;
	v.entry.set_text("=b1+1");
	v.entry.emit_activate();
	c.wait("the formula", || a1(&t.doc.borrow()).starts_with("=b1+1="))?;
	v.select(Selection::at(Pos::new(1, FORMULA_ROW)));
	v.begin_edit(Some("b[]".into()));
	v.entry.emit_activate();
	c.h.answer("Syntax Error", "OK")?;
	v.end_edit(false);
	close_unsaved(c)
}

/// What is typed in a cell stays with its page when the pages move at once: it goes with a deleted page and comes back
/// with it, and the spreadsheet that takes the page's number does not get it.
pub fn editor_lists_page_moves(c: &Ctx) -> Result<(), String> {
	let (first, second) = (PageId { problem: 0, page: 0 }, PageId { problem: 0, page: 1 });
	let mut doc = Document::new(NewApp::Lists);
	doc.apply(Edit::AddPage {
		at: second,
		app: Some(NewApp::Lists),
	})
	.map_err(|e| e.to_string())?;
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "page-moves.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	focus_main(c)?;
	let on = |page: PageId| {
		a1_on(
			&t.doc.borrow(),
			PaneId {
				page: page.page,
				..PANE
			},
		)
	};
	let type_in = |text: &str| -> Result<(), String> {
		let v = t.lists_view().ok_or("lists")?;
		v.focus();
		c.h.xdotool(&["type", "--delay", "40", text])?;
		c.wait("typed", || v.entry.is_mapped() && v.entry.text() == text)
	};
	type_in("=6*7")?;
	c.w.activate("delete-page");
	let pages = || t.doc.borrow().problem(0).map_or(0, |p| p.page_count());
	c.wait("the page is gone", || pages() == 1)?;
	c.h.pump(400);
	check(on(first).is_empty() && c.h.window("Error").is_none(), || {
		format!("the other page has {:?}", on(first))
	})?;
	c.w.activate("undo");
	c.wait("the page is back", || pages() == 2)?;
	check(on(first) == "=6*7=42" && on(second).is_empty(), || {
		format!("{:?} and {:?}", on(first), on(second))
	})?;
	c.w.activate("undo");
	c.wait("nothing typed", || on(first).is_empty())?;
	t.go_to(first);
	type_in("5")?;
	t.flush();
	t.apply(Edit::MovePage {
		page: first,
		to: second,
	});
	c.h.pump(400);
	check(on(first).is_empty() && on(second) == "5=5", || {
		format!("moved: {:?} and {:?}", on(first), on(second))
	})?;
	close_unsaved(c)
}

/// A test with Draw on a full page adds a page: Delete Page on another page meanwhile takes that page.
pub fn editor_lists_drawn_page_moves(c: &Ctx) -> Result<(), String> {
	for (ms, held) in [(1, 0), (15, 0), (45, 0), (1, 600)] {
		drawn_page_moves(c, ms, held).map_err(|e| format!("after {ms} ms, held {held} ms: {e}"))?;
	}
	Ok(())
}

/// `held`: how long nothing is dispatched, so that the test ends before Delete Page is chosen and shows its page after.
fn drawn_page_moves(c: &Ctx, ms: u64, held: u64) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	let mut run = |e: Edit| doc.apply(e).map(|_| ()).map_err(|e| e.to_string());
	for row in 1..=3u32 {
		let cell = Cell {
			row,
			formula: row.to_string(),
			data: row.to_string(),
		};
		run(Edit::Lists {
			pane: PANE,
			edit: ListsEdit::SetCell { column: 0, cell },
		})?;
	}
	for pane in 1..4 {
		run(Edit::InsertApp {
			pane: PaneId { pane, ..PANE },
			app: NewApp::Calculator,
		})?;
	}
	for (page, text) in [(1, "pageone"), (2, "pagetwo")] {
		let at = PageId { problem: 0, page };
		run(Edit::AddPage {
			at,
			app: Some(NewApp::Notes),
		})?;
		run(Edit::Notes {
			pane: PaneId { page, ..PANE },
			edit: NotesEdit::InsertParagraph {
				index: 0,
				paragraph: Paragraph::text(text),
			},
		})?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, &format!("drawn-page-{ms}-{held}.tns"), &bytes, |t| {
		t.lists_view().is_some()
	})?;
	let t = tab(c)?;
	t.lists_view().ok_or("lists")?.select(Selection::at(Pos::new(0, 1)));
	activate_with(c, "lists-menu", "stat:tTest")?;
	let ok = |w: &gtk::Window| {
		find_button(w.upcast_ref(), "OK")
			.map(|b| b.emit_clicked())
			.ok_or("no OK")
	};
	let named = |w: &gtk::Window, name: &str| find_named(w.upcast_ref(), name);
	ok(&c.h.dialog("t Test", 10)?.0)?;
	c.wait("the form", || {
		c.h.dialog("t Test", 1).is_ok_and(|(d, _)| named(&d, "Draw:").is_some())
	})?;
	let (form, _) = c.h.dialog("t Test", 10)?;
	let field = named(&form, "μ0:").ok_or("no μ0")?;
	let entry = field.clone().downcast::<gtk::Entry>().ok();
	entry
		.or_else(|| field.first_child().and_downcast())
		.ok_or("no entry")?
		.set_text("1");
	named(&form, "Draw:")
		.and_downcast::<gtk::CheckButton>()
		.ok_or("no Draw")?
		.set_active(true);
	c.h.pump(100);
	ok(&form)?;
	c.h.pump(ms);
	// The page of `text`, and whether one has the curve.
	let page = |text: &str| -> Option<usize> {
		let doc = t.doc.borrow();
		let problem = doc.problem(0).ok()?;
		problem.pages().position(|p| {
			p.panes().any(|p| match p.app() {
				Ok(App::Notes(n)) => n.paragraphs.iter().any(|p| p.plain_text() == text),
				Ok(App::DataStats(_)) => text == "curve",
				_ => false,
			})
		})
	};
	t.go_to(PageId {
		problem: 0,
		page: page("pagetwo").ok_or("no second page")?,
	});
	std::thread::sleep(std::time::Duration::from_millis(held));
	c.w.activate("delete-page");
	c.wait("the page is gone", || page("pagetwo").is_none())
		.map_err(|e| format!("{e}; pageone is {:?}", page("pageone")))?;
	c.wait("the curve", || page("curve").is_some())?;
	c.h.pump(300);
	check(
		page("pageone").is_some() && page("pagetwo").is_none() && c.h.window("Error").is_none(),
		|| format!("pageone {:?}, pagetwo {:?}", page("pageone"), page("pagetwo")),
	)?;
	close_unsaved(c)
}

/// Save, Close and closing the window store what is typed in an open cell, the value of a formula too; Undo takes it
/// back and Redo brings it again.
pub fn editor_lists_open_cell(c: &Ctx) -> Result<(), String> {
	let file = |name: &str| -> Result<String, String> {
		let bytes = std::fs::read(c.docs.join(name)).map_err(|e| e.to_string())?;
		Ok(a1(&Document::open(&bytes).map_err(|e| e.to_string())?))
	};
	for (name, text, want) in [
		("open-value.tns", "42", "42=42"),
		("open-formula.tns", "=6*7", "=6*7=42"),
	] {
		type_in_cell(c, name, text)?;
		c.w.activate("save");
		c.wait("saved", || file(name).is_ok_and(|f| f == want))
			.map_err(|e| format!("{e}: {:?}", file(name)))?;
		close_unsaved(c)?;
	}
	let t = type_in_cell(c, "open-close.tns", "42")?;
	let gone = || !c.w.tabs().iter().any(|o| o.root == t.root);
	c.w.activate("close-document");
	c.h.answer("Save Document", "Yes")?;
	c.wait("closed", gone)?;
	check(file("open-close.tns")? == "42=42", || {
		format!("{:?}", file("open-close.tns"))
	})?;
	// Over a column formula Close waits for the answer to Data Loss.
	let t = type_in_cell(c, "open-over.tns", "42")?;
	let v = t.lists_view().ok_or("lists")?;
	v.end_edit(false);
	t.apply(Edit::Lists {
		pane: PANE,
		edit: ListsEdit::SetColumnFormula {
			column: 0,
			formula: Some("=seq(n,n,1,3)".into()),
		},
	});
	c.w.activate("save");
	c.wait("saved", || !t.dirty())?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(0, 1)));
	v.begin_edit(Some("42".into()));
	c.w.activate("close-document");
	c.h.answer("Data Loss", "OK")?;
	c.wait("the value in the open document", || a1(&t.doc.borrow()) == "42=42")?;
	close_unsaved(c)?;
	type_in_cell(c, "open-window.tns", "=6*7")?;
	c.w.win.close();
	c.h.answer("Save Document", "Cancel")?;
	check(c.w.win.is_visible(), || "the window closed over an open cell".into())?;
	close_unsaved(c)?;
	// A signal, as at a logout.
	nspire_desktop::ui::session::watch(&c.w);
	c.h.pump(200);
	let t = type_in_cell(c, "open-signal.tns", "=6*7")?;
	std::process::Command::new("kill")
		.args(["-TERM", &std::process::id().to_string()])
		.status()
		.map_err(|e| e.to_string())?;
	c.h.answer("Save Document", "Cancel")?;
	check(t.dirty() && a1(&t.doc.borrow()) == "=6*7=42", || a1(&t.doc.borrow()))?;
	drop(t);
	close_unsaved(c)?;
	let t = type_in_cell(c, "open-undo.tns", "=6*7")?;
	t.undo();
	c.wait("the cell taken back", || a1(&t.doc.borrow()).is_empty() && !t.dirty())
		.map_err(|e| format!("{e}: {}", a1(&t.doc.borrow())))?;
	t.redo();
	c.wait("the cell again", || a1(&t.doc.borrow()) == "=6*7=42")
		.map_err(|e| format!("{e}: {}", a1(&t.doc.borrow())))?;
	// The finished cell stays when the next one is open, with or without a change; then Undo takes it.
	for typed in [Some("8".to_owned()), None] {
		// Undo of a change draws the page again.
		let v = t.lists_view().ok_or("lists")?;
		v.select(Selection::at(Pos::new(0, 1 + i32::from(typed.is_some()))));
		v.begin_edit(typed);
		c.wait("an open cell", || v.entry.is_mapped())?;
		t.undo();
		c.wait("the typing ended", || !v.entry.is_mapped())?;
		check(a1(&t.doc.borrow()) == "=6*7=42", || {
			"Undo took the finished cell".into()
		})?;
	}
	t.undo();
	c.wait("the finished cell taken back", || a1(&t.doc.borrow()).is_empty())?;
	close_unsaved(c)
}

/// TI's private letters have no glyph in ordinary fonts: the editor shows ordinary ones, and the document keeps TI's.
pub fn editor_lists_private_letters(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	let cell = Cell {
		row: 1,
		formula: "=\u{F021}Pdf(1,5,7)".into(),
		data: "0.5".into(),
	};
	let edit = ListsEdit::SetCell { column: 0, cell };
	(doc.apply(Edit::Lists { pane: PANE, edit })).map_err(|e| e.to_string())?;
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "letters.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	let shows = |text: &str| check(v.entry.text() == text, || format!("{:?}, not {text:?}", v.entry.text()));
	c.h.shot("lists-letters.png")?;
	v.begin_edit(None);
	shows("=FPdf(1,5,7)")?;
	v.entry.emit_activate();
	check(!t.can_undo_redo().0, || "a cell left as it is was stored".into())?;
	v.select(Selection::at(Pos::new(0, 1)));
	v.begin_edit(None);
	v.entry.set_text("=FPdf(2,5,7)*1");
	// The keypad types TI's exponent mark.
	v.entry.set_position(-1);
	v.entry
		.delegate()
		.ok_or("no text")?
		.emit_by_name::<()>("insert-at-cursor", &[&"\u{F000}1"]);
	shows("=FPdf(2,5,7)*1\u{1D07}1")?;
	v.entry.emit_activate();
	c.wait("the formula", || {
		a1(&t.doc.borrow()).starts_with("=\u{F021}Pdf(2,5,7)*1\u{F000}1=1.")
	})
	.map_err(|e| format!("{e}: {:?}", a1(&t.doc.borrow())))?;
	close_unsaved(c)
}
