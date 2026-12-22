//! GUI cases for work with the keyboard alone.

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[("keyboard_python_indent", keyboard_python_indent)];

fn close(c: &Ctx, open: usize) -> Result<(), String> {
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || c.w.document_titles().len() == open)
}

/// Enter keeps the indent of the line, a colon adds two spaces, and each Enter is one undo step; the on-screen
/// keypad's `enter` does the same.
fn keyboard_python_indent(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "avg".into(),
		source: String::new(),
	});
	c.wait("Python editor", || t.python_view().is_some())?;
	c.h.pump(200);
	focus_main(c)?;
	let p = t.python_view().ok_or("python")?;
	p.view.grab_focus();
	let lines = ["def avg(v):", "s=0", "for i in v:", "s+=i"];
	for line in lines {
		c.h.xdotool(&["type", line])?;
		c.h.xdotool(&["key", "Return"])?;
	}
	let typed = "def avg(v):\n  s=0\n  for i in v:\n    s+=i\n    ";
	c.wait("indented lines", || p.source() == typed)
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	// Dedent, then split a line: the new one takes the indent of the text before the caret.
	c.h.xdotool(&["key", "shift+Tab"])?;
	c.h.xdotool(&["type", "return s"])?;
	c.h.xdotool(&["key", "Left", "Return"])?;
	let split = "def avg(v):\n  s=0\n  for i in v:\n    s+=i\n  return \n  s";
	c.wait("split line", || p.source() == split)
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	c.h.shot("python-indent.png")?;
	w.activate("undo");
	let whole = "def avg(v):\n  s=0\n  for i in v:\n    s+=i\n  return s";
	let source = || t.python_view().map(|p| p.source()).unwrap_or_default();
	c.wait("one undo step", || source() == whole)
		.map_err(|e| format!("{e}: {:?}", source()))?;
	let p = t.python_view().ok_or("python")?;
	let b = p.buffer();
	b.place_cursor(&b.iter_at_offset(11));
	p.view.grab_focus();
	w.activate("show-keypad");
	w.keypad.key("enter").ok_or("no enter key")?.emit_clicked();
	c.wait("the keypad's enter", || source().starts_with("def avg(v):\n  \n  s=0"))
		.map_err(|e| format!("{e}: {:?}", source()))?;
	close(c, open)
}
