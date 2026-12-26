//! The keyboard leaves a Notes page while the page or the Document Tools change.

use super::*;
use nspire_desktop::ui::notes::NotesView;

/// The centre of `w` in the window, for xdotool.
pub fn centre(c: &Ctx, w: &impl IsA<gtk::Widget>) -> Result<[String; 2], String> {
	let b = w.compute_bounds(&c.w.win).ok_or("no place in the window")?;
	let at = b.center();
	Ok([at.x().round().to_string(), at.y().round().to_string()])
}

/// The item of the Document Tools that says `label`.
pub fn tool(c: &Ctx, label: &str) -> Result<gtk::Widget, String> {
	fn find(w: &gtk::Widget, label: &str) -> Option<gtk::Widget> {
		if w.downcast_ref::<gtk::Label>().is_some_and(|l| l.label() == label) {
			return Some(w.clone());
		}
		let mut child = w.first_child();
		while let Some(ch) = child {
			if let Some(f) = find(&ch, label) {
				return Some(f);
			}
			child = ch.next_sibling();
		}
		None
	}
	c.w.show_toolbox("tools");
	c.h.pump(300);
	find(c.w.win.upcast_ref(), label).ok_or_else(|| format!("no item {label}"))
}

/// A new document with an empty Notes page that has the keyboard.
fn new_page(c: &Ctx) -> Result<(DocTab, NotesView), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || {
		t.notes_view().is_some_and(|v| v.view.is_mapped() && v.view.width() > 0)
	})?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	c.h.pump(100);
	Ok((t, v))
}

/// Closes the document in front without a save.
pub fn close(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.wait("closed or asked", || {
		c.h.window("Save Document").is_some() || c.w.document_titles().len() < open
	})?;
	if c.h.window("Save Document").is_some() {
		c.h.answer("Save Document", "No")?;
	}
	c.wait("closed", || c.w.document_titles().len() < open)
}

/// The keyboard is on a widget of the window or on none, and Tab moves it on.
fn keyboard_moves(c: &Ctx, after: &str) -> Result<(), String> {
	let win: &gtk::Window = c.w.win.upcast_ref();
	let focus = || gtk::prelude::GtkWindowExt::focus(win);
	check(focus().is_none_or(|f| f.is_ancestor(win) && f.is_mapped()), || {
		format!("after {after} the keyboard is on {:?}, which is gone", focus())
	})?;
	win.child_focus(gtk::DirectionType::TabForward);
	c.h.pump(50);
	Ok(())
}

/// Text typed just before a click on a Document Tools item is stored, and the item runs; the window goes on.
pub(super) fn editor_notes_tool_after_typing(c: &Ctx) -> Result<(), String> {
	let (t, v) = new_page(c)?;
	let [x, y] = centre(c, &tool(c, "1:Q&A")?)?;
	v.view.grab_focus();
	c.h.pump(100);
	c.h.xdotool(&["type", "abc"])?;
	c.wait("typed", || v.text() == "abc")?;
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	// It asks before it erases the text, so the item ran.
	c.h.answer("Warning", "Cancel")?;
	check(v.text() == "abc", || format!("the page says {:?}", v.text()))?;
	keyboard_moves(c, "a tool")?;
	let stored = || {
		stored_notes(&t).map(|n| {
			n.paragraphs
				.iter()
				.map(nspire_doc::apps::Paragraph::plain_text)
				.collect::<String>()
		})
	};
	check(stored()? == "abc", || format!("stored: {:?}", stored()))?;
	drop(v);
	close(c)?;

	// A box whose text is not as it is stored makes one step, not one each time the page is stored.
	let (t, v) = new_page(c)?;
	let m = v.insert_math_box().ok_or("no math box")?;
	m.grab_focus();
	c.h.xdotool(&["type", "1+1. "])?;
	c.wait("typed in the box", || m.text() == "1+1. ")?;
	v.flush();
	let steps = || {
		let mut n = 0;
		while t.can_undo_redo().0 {
			t.undo();
			n += 1;
		}
		n
	};
	v.flush();
	v.flush();
	check(m.text() == "1+1. ", || format!("the box says {:?}", m.text()))?;
	let n = steps();
	check(n <= 2, || format!("{n} steps for a page and a box"))?;
	close(c)
}

/// A click in a math box puts the caret there, also after the keyboard was in the text.
pub(super) fn editor_notes_click_in_box(c: &Ctx) -> Result<(), String> {
	let (_, v) = new_page(c)?;
	let m = v.insert_math_box().ok_or("no math box")?;
	m.grab_focus();
	c.h.xdotool(&["type", "1+1"])?;
	c.wait("typed", || m.text() == "1+1")?;
	v.view.grab_focus();
	c.h.pump(200);
	check(!m.has_focus(), || "the box kept the keyboard".into())?;
	let b = m.compute_bounds(&c.w.win).ok_or("no place in the window")?;
	let (x, y) = ((b.x() + b.width() - 2.0).round(), b.center().y().round());
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"])?;
	c.wait("the box has the keyboard", || m.has_focus())?;
	c.h.xdotool(&["type", "5"])?;
	c.wait("typed in the box", || m.text() == "1+15")
		.map_err(|e| format!("{e}: box {:?}, page {:?}", m.text(), v.text()))?;
	// A drag selects, also one that ends far outside the box; the next click takes the selection away.
	let (left, x, y) = ((b.x() + 3.0).round().to_string(), x.to_string(), y.to_string());
	let end = (b.y() + b.height() + 120.0).round().to_string();
	for (to_x, to_y) in [(&x, &y), (&x, &end)] {
		c.h.pump(600);
		c.h.xdotool(&["mousemove", &left, &y, "mousedown", "1"])?;
		c.h.xdotool(&["mousemove", "--sync", to_x, to_y, "mousemove_relative", "--", "-1", "0"])?;
		c.h.xdotool(&["mouseup", "1"])?;
		c.wait("the drag selects", || m.has_focus() && m.editor().selection().is_some())
			.map_err(|e| format!("{e}: to {to_x} {to_y}"))?;
		check(!v.buffer().has_selection(), || "a selection in the page".into())?;
		c.h.pump(600);
		c.h.xdotool(&["mousemove", &left, &y, "click", "--repeat", "2", "--delay", "60", "1"])?;
		c.wait("the click sets the caret", || {
			m.has_focus() && m.editor().selection().is_none()
		})?;
	}
	c.h.xdotool(&["type", "2"])?;
	c.wait("typed at the click", || m.text() == "21+15")
		.map_err(|e| format!("{e}: {:?}", m.text()))?;
	drop((m, v));
	close(c)
}

/// While the caret is in a box, the text draws none of its own beside the box.
pub(super) fn editor_notes_one_caret(c: &Ctx) -> Result<(), String> {
	let (_, v) = new_page(c)?;
	v.view.grab_focus();
	let m = v.insert_math_box().ok_or("no math box")?;
	m.grab_focus();
	c.h.xdotool(&["type", "1+1"])?;
	c.wait("typed", || m.text() == "1+1")?;
	// A caret blinks: whether one of `pictures` has black in `w`, or in the 40 pixels `behind` it. GTK 4.14 can draw
	// it over two pixels in dark grey.
	let black = |w: &gtk::Widget, behind: bool, pictures: usize| -> Result<bool, String> {
		for n in 0..pictures {
			// Not in step with the blinking.
			c.h.pump(100 + 170 * (n as u64 % 4));
			let shot = c.h.shot("notes-one-caret.png")?;
			// The page can be laid out only now.
			let b = w.compute_bounds(&c.w.win).ok_or("no place in the window")?;
			let (left, width) = if behind {
				(b.x() + b.width() + 4.0, 40.0)
			} else {
				(b.x(), b.width())
			};
			let (left, width, top) = (left as usize, width as usize, b.y() as usize);
			let t = gtk::gdk::Texture::from_filename(shot).map_err(|e| e.to_string())?;
			let stride = t.width() as usize * 4;
			let mut data = vec![0; stride * t.height() as usize];
			t.download(&mut data, stride);
			let dark = |x: usize, y: usize| data[y * stride + x * 4..][..3].iter().all(|c| *c < 130);
			if (top..top + b.height() as usize).any(|y| (left..left + width).any(|x| dark(x, y))) {
				return Ok(true);
			}
		}
		Ok(false)
	};
	check(!black(m.upcast_ref(), true, 8)?, || "a second caret in the text".into())?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the text has the keyboard", || v.view.has_focus())?;
	check(black(m.upcast_ref(), true, 30)?, || "no caret in the text".into())?;
	// The name in a shape is a field in the text and has its own caret.
	let name = v.insert_shape(0).ok_or("no shape")?;
	name.set_text("");
	name.grab_focus();
	c.wait("the shape has the keyboard", || name.has_focus())?;
	check(black(name.upcast_ref(), false, 30)?, || "no caret in the shape".into())?;
	drop((m, name, v));
	close(c)
}

/// Enter in the last box of a page opens an empty one below it, Backspace removes an empty box, and Esc and Tab leave a
/// box to its right.
pub(super) fn editor_notes_box_enter(c: &Ctx) -> Result<(), String> {
	let (t, v) = new_page(c)?;
	let m = v.insert_math_box().ok_or("no math box")?;
	m.grab_focus();
	c.h.xdotool(&["type", "1+1"])?;
	c.wait("typed", || m.text() == "1+1")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("a second box with the keyboard", || {
		let boxes = v.math_boxes();
		boxes.len() == 2 && boxes[1].has_focus() && boxes[1].text().is_empty()
	})?;
	if giac("editor_notes_box_enter") {
		c.wait("the result", || v.results().first().is_some_and(|r| r == "2"))?;
	}
	c.h.xdotool(&["key", "BackSpace"])?;
	c.wait("the empty box is gone", || {
		v.math_boxes().len() == 1 && v.view.has_focus()
	})?;
	c.h.xdotool(&["type", "B"])?;
	c.wait("text in its place", || v.text().ends_with("\nB"))
		.map_err(|e| format!("{e}: {:?}", v.text()))?;
	for (key, letter) in [("Escape", "E"), ("Tab", "T")] {
		m.grab_focus();
		c.h.xdotool(&["key", key])?;
		c.wait("the text has the keyboard", || v.view.has_focus())?;
		c.h.xdotool(&["type", letter])?;
		c.wait("text beside the box", || {
			v.text().contains(&format!("{letter}\n")) || v.text().contains(&format!("{letter}E"))
		})
		.map_err(|e| format!("{key}: {e}: {:?}", v.text()))?;
	}
	// Something stands after the box now.
	m.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.h.pump(500);
	check(v.math_boxes().len() == 1 && m.has_focus(), || {
		format!("{} boxes", v.math_boxes().len())
	})?;
	drop((m, v, t));
	close(c)
}

/// Undo, a deletion, another page, a deleted page and a closed document take a math box away that has the keyboard.
pub(super) fn editor_notes_box_with_keyboard_goes(c: &Ctx) -> Result<(), String> {
	let boxed = |t: &DocTab| -> Result<(), String> {
		c.wait("Notes page", || t.notes_view().is_some_and(|v| v.view.is_mapped()))?;
		let v = t.notes_view().ok_or("notes")?;
		v.view.grab_focus();
		let m = v.insert_math_box().ok_or("no math box")?;
		m.grab_focus();
		c.h.xdotool(&["type", "1+1"])?;
		c.wait("typed", || m.text() == "1+1")?;
		check(m.has_focus(), || "the box has no keyboard".into())
	};
	let (t, v) = new_page(c)?;
	boxed(&t)?;
	let b = v.buffer();
	let (mut start, mut end) = b.bounds();
	b.delete(&mut start, &mut end);
	c.h.pump(100);
	keyboard_moves(c, "a deletion")?;

	boxed(&t)?;
	c.h.xdotool(&["key", "ctrl+z"])?;
	c.h.pump(300);
	keyboard_moves(c, "Undo in the box")?;
	while t.can_undo_redo().0 {
		t.undo();
	}
	c.h.pump(100);
	keyboard_moves(c, "Undo to the start")?;
	drop((t, v));
	close(c)?;

	let (t, _) = new_page(c)?;
	t.insert_page();
	t.insert_app(NewApp::Notes);
	c.wait("two pages", || t.page().page == 1)?;
	boxed(&t)?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.h.pump(100);
	keyboard_moves(c, "a page change")?;
	t.go_to(PageId { problem: 0, page: 1 });
	boxed(&t)?;
	c.h.xdotool(&["key", "F12"])?;
	c.h.pump(200);
	keyboard_moves(c, "F12")?;
	boxed(&t)?;
	c.w.activate("delete-page");
	c.h.pump(300);
	keyboard_moves(c, "Delete Page")?;
	t.go_to(PageId { problem: 0, page: 0 });
	boxed(&t)?;
	close(c)?;
	c.h.pump(100);
	keyboard_moves(c, "a closed document")
}
