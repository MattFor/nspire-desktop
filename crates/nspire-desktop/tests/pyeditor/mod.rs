//! GUI cases for the Python editor (ui-reference 12.11).

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[("editor_python_fields", editor_python_fields)];

/// The handheld's round trip python-snippet: a snippet's empty fields show TI's grey hint words and stay one
/// character each in the program; typing replaces the selected field.
fn editor_python_fields(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "snip".into(),
		source: String::new(),
	});
	let p = t.python_view().ok_or("python")?;
	activate_with(c, "python-menu", "for \u{E008} in range(\u{E003}):\r@\u{E001}")?;
	check(p.source() == "for \u{E008} in range(\u{E003}):\n  \u{E001}", || {
		format!("{:?}", p.source())
	})?;
	c.h.pump(200);
	// A snippet put in before the first draw keeps the first line in view (it was scrolled out).
	check(p.view.visible_rect().y() <= 0, || {
		format!("scrolled to {}", p.view.visible_rect().y())
	})?;
	// `size` takes the room of four letters, as TI draws it.
	let b = p.buffer();
	let width = |offset: i32| p.view.iter_location(&b.iter_at_offset(offset)).width();
	let (letter, size) = (width(0), width(15));
	check(
		b.iter_at_offset(15).paintable().is_some() && size >= 4 * letter - 1,
		|| format!("field {size} px, letter {letter} px"),
	)?;
	c.h.shot("python-fields.png")?;
	p.view.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["type", "i"])?;
	c.wait("the first field typed over", || {
		p.source() == "for i in range(\u{E003}):\n  \u{E001}"
	})
	.map_err(|e| format!("{e}: {:?}", p.source()))?;
	p.flush();
	let stored = match t.doc.borrow().pane(t.active_pane()).and_then(|x| x.app()) {
		Ok(nspire_doc::App::PythonEditor(e)) => e.source.unwrap_or_default(),
		other => return Err(format!("{other:?}")),
	};
	check(stored == p.source(), || format!("{stored:?}"))?;
	// Drawn again from the document, as when it is opened: the hints keep their room.
	t.render();
	c.h.pump(200);
	let p = t.python_view().ok_or("python again")?;
	let b = p.buffer();
	let width = |offset: i32| p.view.iter_location(&b.iter_at_offset(offset)).width();
	let (letter, size) = (width(0), width(15));
	check(p.source() == stored && (size - 4 * letter).abs() <= 1, || {
		format!("field {size} px, letter {letter} px, {:?}", p.source())
	})?;
	c.h.shot("python-fields-reopened.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
