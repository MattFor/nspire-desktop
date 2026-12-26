//! Where the caret is after Undo and Redo.

use super::*;
use nspire_desktop::ui::notes::NotesView;

/// The caret goes to what Undo and Redo change: typing goes on there, in the text and in a math box.
pub(super) fn editor_notes_undo_caret(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	focus_main(c)?;
	let view = || t.notes_view().ok_or("no Notes page");
	let store = || -> Result<NotesView, String> {
		let v = view()?;
		v.flush();
		Ok(v)
	};
	let keys = |k: &str| c.h.xdotool(&["key", k]);
	let types = |text: &str| c.h.xdotool(&["type", "--delay", "20", text]);
	let line = |n: i32| -> Result<String, String> {
		let v = view()?;
		Ok(v.text().lines().nth(n as usize).unwrap_or_default().to_owned())
	};
	let v = view()?;
	let b = v.buffer();
	let text: Vec<String> = (0..60).map(|n| format!("line {n}")).collect();
	b.set_text(&text.join("\n"));
	v.flush();
	// The end of a line in the middle of a page that scrolls.
	let mut at = b.iter_at_line(40).ok_or("no line 40")?;
	at.forward_to_line_end();
	b.place_cursor(&at);
	v.view.grab_focus();
	types(" wrong")?;
	c.wait("typed", || line(40).is_ok_and(|l| l == "line 40 wrong"))?;
	store()?;
	keys("ctrl+z")?;
	c.wait("undone", || line(40).is_ok_and(|l| l == "line 40"))?;
	c.h.pump(300);
	let in_sight = || -> Result<bool, String> {
		let v = view()?;
		let caret = v.view.iter_location(&v.buffer().iter_at_mark(&v.buffer().get_insert()));
		let page = v.view.visible_rect();
		Ok(caret.y() >= page.y() && caret.y() + caret.height() <= page.y() + page.height())
	};
	c.wait("the caret in sight after Undo", || in_sight().is_ok_and(|s| s))?;
	types("!")?;
	c.wait("typed after Undo", || line(40).is_ok_and(|l| l == "line 40!"))
		.map_err(|e| format!("{e}: {:?}, first {:?}", line(40), line(0)))?;
	store()?;
	keys("ctrl+z")?;
	c.wait("undone again", || line(40).is_ok_and(|l| l == "line 40"))?;
	keys("ctrl+y")?;
	c.wait("redone", || line(40).is_ok_and(|l| l == "line 40!"))?;
	c.h.pump(300);
	c.wait("the caret in sight after Redo", || in_sight().is_ok_and(|s| s))?;
	types("?")?;
	c.wait("typed after Redo", || line(40).is_ok_and(|l| l == "line 40!?"))
		.map_err(|e| format!("{e}: {:?}, first {:?}", line(40), line(0)))?;
	c.h.shot("notes-undo-caret.png")?;

	// A step that changed a math box alone leads into the box.
	let v = store()?;
	let m = v.insert_math_box().ok_or("no math box")?;
	m.set_text("12");
	text_behind(&v);
	m.grab_focus();
	store()?;
	keys("End")?;
	types("3")?;
	c.wait("the box changed", || m.text() == "123")?;
	store()?;
	keys("ctrl+z")?;
	let first = || view().ok()?.math_boxes().first().cloned();
	c.wait("the box undone", || first().is_some_and(|m| m.text() == "12"))?;
	types("4")?;
	c.wait("typed in the box", || first().is_some_and(|m| m.text() == "124"))
		.map_err(|e| format!("{e}: {:?}, first {:?}", first().map(|m| m.text()), line(0)))?;
	drop((m, v, b, t));
	focus::close(c)
}
