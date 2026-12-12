//! GUI cases for the Python editor (ui-reference 12.11).

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("editor_python_fields", editor_python_fields),
	("editor_python_edit", editor_python_edit),
	("editor_python_undo", editor_python_undo),
];

/// A real Ctrl+Z in a long program shows the undone text with the caret's line in view and the keyboard still in
/// the editor; text typed just before Tab stays when the Tab is undone.
fn editor_python_undo(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "undo".into(),
		source: (0..40).map(|i| format!("x{i} = {i}\n")).collect(),
	});
	let p = t.python_view().ok_or("python")?;
	let b = p.buffer();
	c.h.pump(200);
	p.view.grab_focus();
	focus_main(c)?;
	b.place_cursor(&b.iter_at_line(35).ok_or("line 35")?);
	p.view.scroll_mark_onscreen(&b.get_insert());
	c.h.pump(200);
	c.h.xdotool(&["type", "y"])?;
	c.h.xdotool(&["key", "Tab"])?;
	c.wait("typed and indented", || p.source().contains("\n  yx35 = 35\n"))
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	c.h.xdotool(&["key", "ctrl+z"])?;
	let now = || t.python_view().map(|v| v.source()).unwrap_or_default();
	c.wait("Tab undone, y kept", || now().contains("\nyx35 = 35\n"))
		.map_err(|e| format!("{e}: {:?}", now()))?;
	c.h.pump(300);
	let p = t.python_view().ok_or("python")?;
	let b = p.buffer();
	let caret = b.iter_at_mark(&b.get_insert());
	let (at, seen) = (p.view.iter_location(&caret), p.view.visible_rect());
	check(
		caret.line() == 35 && at.y() >= seen.y() && at.y() + at.height() <= seen.y() + seen.height(),
		|| {
			format!(
				"caret on line {} at y {}, view {}..{}",
				caret.line(),
				at.y(),
				seen.y(),
				seen.y() + seen.height()
			)
		},
	)?;
	c.h.shot("python-undo.png")?;
	c.h.xdotool(&["type", "z"])?;
	c.wait("typed after Undo", || {
		now().lines().nth(35).is_some_and(|l| l.contains('z'))
	})
	.map_err(|e| format!("{e}: {:?}", now().lines().nth(35).map(str::to_owned)))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Edit ▸ Indent (Tab), Dedent (Shift+Tab), Comment/Uncomment (Ctrl+T) and Go to Next Line (Ctrl+Enter) in the
/// editor, by real keys and by the menu, one undo step each; the Shell's input line takes the first three and its
/// Beginning and End of Line.
fn editor_python_edit(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "edit".into(),
		source: "def f():\nx = 1\nreturn x".into(),
	});
	let p = t.python_view().ok_or("python")?;
	let b = p.buffer();
	c.h.pump(200);
	p.view.grab_focus();
	focus_main(c)?;
	let line = |n: i32| b.iter_at_line(n).ok_or("line");
	b.select_range(&line(1)?, &b.end_iter());
	c.h.xdotool(&["key", "Tab"])?;
	c.wait("two lines indented", || p.source() == "def f():\n  x = 1\n  return x")
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	check(p.view.has_focus(), || "Tab left the editor".into())?;
	c.h.shot("python-edit-indent.png")?;
	c.h.xdotool(&["key", "shift+Tab"])?;
	c.wait("dedented", || p.source() == "def f():\nx = 1\nreturn x")
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	w.activate("undo");
	let now = || t.python_view().map(|v| v.source()).unwrap_or_default();
	c.wait("Undo indents again", || now() == "def f():\n  x = 1\n  return x")
		.map_err(|e| format!("{e}: {:?}", now()))?;
	let p = t.python_view().ok_or("python")?;
	let b = p.buffer();
	b.place_cursor(&b.start_iter());
	p.view.grab_focus();
	c.h.xdotool(&["key", "ctrl+t"])?;
	c.wait("commented", || p.source().starts_with("#def f():\n"))
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	activate_with(c, "python-edit", "comment")?;
	c.wait("uncommented by the menu", || p.source().starts_with("def f():\n"))
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	b.place_cursor(&b.iter_at_line_offset(1, 3).ok_or("x")?);
	p.view.grab_focus();
	c.h.xdotool(&["key", "ctrl+Return"])?;
	c.wait("next line at the indent", || {
		p.source() == "def f():\n  x = 1\n  \n  return x"
	})
	.map_err(|e| format!("{e}: {:?}", p.source()))?;
	check(b.iter_at_mark(&b.get_insert()).line() == 2, || {
		"caret not on the new line".into()
	})?;
	// The Shell's input line.
	w.activate("python-go-shell");
	c.wait("Shell page", || t.shell_view().is_some())?;
	let s = t.shell_view().ok_or("shell")?;
	s.entry.set_text("x = 1");
	s.entry.grab_focus_without_selecting();
	s.entry.set_position(2);
	c.h.pump(100);
	c.h.xdotool(&["key", "Tab"])?;
	c.wait("Shell line indented", || s.entry.text() == "  x = 1")
		.map_err(|e| format!("{e}: {:?}", s.entry.text()))?;
	check(s.entry.position() == 4, || format!("caret at {}", s.entry.position()))?;
	c.h.xdotool(&["key", "ctrl+t"])?;
	c.wait("Shell line commented", || s.entry.text() == "#  x = 1")
		.map_err(|e| format!("{e}: {:?}", s.entry.text()))?;
	activate_with(c, "python-edit", "line-start")?;
	check(s.entry.position() == 0, || format!("caret at {}", s.entry.position()))?;
	c.h.xdotool(&["key", "ctrl+2"])?;
	c.h.pump(100);
	check(s.entry.position() == 8, || format!("caret at {}", s.entry.position()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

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
