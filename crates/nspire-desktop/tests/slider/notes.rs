//! Sliders in the text of a Notes page.

use super::*;

/// A slider in the text: its value moves the math boxes of the page, and a graph and a cell of other pages follow; it
/// is stored in the text, copied, deleted with the text around it, and one undo step brings it back.
pub(super) fn editor_slider_notes(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if !giac("editor_slider_notes") {
		return Ok(());
	}
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes", || t.notes_view().is_some())?;
	focus_main(c)?;
	let notes = || t.notes_view().ok_or("no Notes view");
	let v = notes()?;
	v.buffer().insert_at_cursor("Speed ");
	w.activate("notes-slider");
	let (dlg, _) = c.h.dialog("Slider Settings", 10)?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("a slider in the text", || v.sliders().len() == 1)?;
	c.wait("v1 = 1", || stored(&t, "v1").as_deref() == Some("1"))?;
	focus_main(c)?;
	v.view.grab_focus();
	let b = v.buffer();
	b.place_cursor(&b.end_iter());
	b.insert_at_cursor(" twice ");
	let m = v.insert_math_box().ok_or("no math box")?;
	m.set_text("2*v1");
	crate::text_behind(&v);
	m.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the result", || v.results() == ["2"])?;

	let s = v.sliders().remove(0);
	s.root.grab_focus();
	c.h.xdotool(&["key", "Right"])?;
	c.wait("the box follows the slider", || v.results() == ["4."])?;
	c.wait("stored", || stored(&t, "v1").as_deref() == Some("2."))?;
	c.h.pump(200);
	c.h.shot("slider-notes.png")?;
	// A letter does not land in the text while the slider has the keyboard.
	let text = v.text();
	c.h.xdotool(&["key", "q"])?;
	c.h.pump(200);
	check(v.text() == text, || format!("{:?} became {:?}", text, v.text()))?;

	// The text does not take the drag of the thumb for a selection.
	let (x, y) = on_screen(c, &s, s.thumb_at().ok_or("no thumb")?)?;
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "mousedown", "1"])?;
	for i in 1..=60 {
		c.h.xdotool(&["mousemove", &(x - i * 3).to_string(), &y.to_string()])?;
	}
	c.wait("the box follows the drag", || v.results() == ["\u{2212}10."])?;
	c.h.xdotool(&["mouseup", "1"])?;
	c.wait("the drag stored", || stored(&t, "v1").as_deref() == Some("\u{2212}5."))?;
	check(!v.buffer().has_selection(), || "a selection".into())?;

	// A burst computes the first and the last value only.
	let before = s.computed();
	for i in 0..200 {
		s.key(if i % 6 < 3 {
			gtk::gdk::Key::Right
		} else {
			gtk::gdk::Key::Left
		});
	}
	s.key(gtk::gdk::Key::End);
	c.wait("the last value", || {
		v.results() == ["10."] && stored(&t, "v1").as_deref() == Some("5.")
	})?;
	check(s.computed() - before <= 2, || {
		format!("200 keys computed {} values", s.computed() - before)
	})?;
	w.activate("undo");
	c.wait("undo", || {
		stored(&t, "v1").as_deref() != Some("5.") && notes().is_ok_and(|v| v.sliders().len() == 1)
	})?;

	// Delete, and undo.
	let v = notes()?;
	let s = v.sliders().remove(0);
	s.root
		.activate_action("slider.delete", None)
		.map_err(|e| e.to_string())?;
	c.wait("deleted", || v.sliders().is_empty())?;
	check(stored(&t, "v1").is_some(), || "the variable stays".into())?;
	w.activate("undo");
	c.wait("back in the text", || notes().is_ok_and(|v| v.sliders().len() == 1))?;

	// A value another page gives the variable shows on the slider.
	t.insert_page();
	t.insert_app(NewApp::Calculator);
	c.wait("page 1.2", || t.calc_view().is_some())?;
	calc_type(c, "v1:=3", false)?;
	c.wait("v1 = 3", || stored(&t, "v1").as_deref() == Some("3"))?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("the slider shows 3", || {
		notes().is_ok_and(|v| v.sliders().first().is_some_and(|s| s.label() == "v1 = 3."))
	})?;
	keep_sample(&t, "slider-notes")?;

	// Saved and opened again, nothing changed.
	let path = c.docs.join("Slider notes.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("the slider again", || {
		t.notes_view()
			.is_some_and(|v| v.sliders().first().is_some_and(|s| s.label() == "v1 = 3."))
	})?;
	c.h.pump(300);
	check(!t.dirty(), || "opening the page changed the document".into())?;
	check(drawn(c) == 1, || format!("{} sliders drawn", drawn(c)))?;
	w.activate("close-document");
	c.wait("closed again", || w.document_titles().len() == open)
}
