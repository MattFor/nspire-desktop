//! GUI cases for the Python editor (ui-reference 12.11).

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("editor_python_fields", editor_python_fields),
	("editor_shell_fields", editor_shell_fields),
	("editor_python_choices", editor_python_choices),
	("editor_python_edit", editor_python_edit),
	("editor_python_undo", editor_python_undo),
	("editor_python_search", editor_python_search),
	("editor_python_open_close", editor_python_open_close),
	("editor_python_text_size", editor_python_text_size),
];

/// Actions ▸ Close takes the editor off the page and keeps its program; Open... lists the document's programs and
/// shows the one picked in its editor, or in a new one.
fn editor_python_open_close(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	c.h.pump(100);
	check(!w.action_enabled("python-open"), || "Open... without a program".into())?;
	// A on an empty page lists what Python offers, with TI's numbers as keys.
	focus_main(c)?;
	c.h.xdotool(&["key", "a"])?;
	c.h.pump(400);
	c.h.shot("python-add.png")?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Shell from the list", || t.shell_view().is_some())?;
	w.activate("undo");
	c.wait("empty page again", || t.shell_view().is_none())?;
	for name in ["first", "second"] {
		t.insert_app(NewApp::PythonEditor {
			name: name.into(),
			source: format!("print({name:?})\n"),
		});
	}
	let shown = || t.python_view().map(|v| v.source());
	let pages = || t.doc.borrow().problem(0).map_or(0, |p| p.page_count());
	c.wait("the second editor", || shown().is_some_and(|s| s.contains("second")))?;
	// Typed a moment ago, not stored yet: Close keeps it.
	let b = t.python_view().ok_or("python")?.buffer();
	b.insert(&mut b.end_iter(), "x=5\n");
	drop(b);
	activate_with(c, "python-edit", "close")?;
	let closed = || pages() == 1 && shown().is_some_and(|s| s.contains("first"));
	c.wait("closed, with its page", closed)?;
	let kept = t.doc.borrow().file("second.py").map(|f| f.data.clone());
	check(kept.as_deref() == Some(b"print(\"second\")\nx=5\n".as_slice()), || {
		format!("kept {:?}", kept.map(|k| String::from_utf8_lossy(&k).into_owned()))
	})?;
	w.activate("undo");
	c.wait("back with Undo", || pages() == 2)?;
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("the program again", || shown().is_some_and(|s| s.contains("x=5")))?;
	w.activate("redo");
	c.wait("closed again", closed)?;
	// From the first program's page: the list has both, and the closed one opens in a new editor.
	let before = pages();
	focus_main(c)?;
	activate_with(c, "python-edit", "open")?;
	c.h.pump(400);
	c.h.shot("python-open.png")?;
	c.h.xdotool(&["key", "Down", "Return"])?;
	c.wait("the closed program", || shown().is_some_and(|s| s.contains("x=5")))
		.map_err(|e| format!("{e}: {:?}", shown()))?;
	// The first one has an editor: Open shows it and adds none.
	let after = pages();
	w.activate("python-open");
	c.h.pump(400);
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the first program", || shown().is_some_and(|s| s.contains("first")))
		.map_err(|e| format!("{e}: {:?}", shown()))?;
	check(after == before + 1 && pages() == after, || {
		format!("{before} pages, then {after}, then {}", pages())
	})?;
	// An editor beside a free half takes its page along too, and the split page behind it stays split.
	let layout = nspire_doc::Layout::LEFT_RIGHT;
	for page in 0..2 {
		let page = PageId { problem: 0, page };
		check(t.apply(Edit::SetLayout { page, layout }), || {
			format!("no split of {page:?}")
		})?;
	}
	let pane = PaneId {
		problem: 0,
		page: 1,
		pane: 1,
	};
	let app = NewApp::Calculator;
	check(t.apply(Edit::InsertApp { pane, app }), || "no Calculator".into())?;
	activate_with(c, "python-edit", "close")?;
	c.wait("the split page", || pages() == 1 && t.pane_count() == 2)?;
	check(t.layout_info().0 == layout, || format!("{:?}", t.layout_info()))?;
	// As the last page as well.
	t.insert_app(NewApp::PythonEditor {
		name: "third".into(),
		source: "z=1\n".into(),
	});
	c.wait("the third editor", || shown().is_some_and(|s| s.contains("z=1")))?;
	let page = t.page();
	check(t.apply(Edit::SetLayout { page, layout }), || {
		"no split of the last page".into()
	})?;
	activate_with(c, "python-edit", "close")?;
	c.wait("the split page again", || pages() == 1 && t.pane_count() == 2)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Actions ▸ Settings...: a text size for the Python pages of each view; the Shell follows it.
fn editor_python_text_size(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "size".into(),
		source: "abcdefghij".into(),
	});
	t.set_preview(nspire_doc::PageSize::Computer);
	c.h.pump(300);
	let width = || {
		t.python_view()
			.map_or(0, |p| p.view.iter_location(&p.buffer().end_iter()).x())
	};
	let usual = width();
	activate_with(c, "python-edit", "settings")?;
	let (d, _) = c.h.dialog("Settings", 10)?;
	let sizes = all::<gtk::DropDown>(d.upcast_ref());
	check(sizes.len() == 1 && sizes[0].selected() == 3, || {
		format!("{} lists", sizes.len())
	})?;
	sizes[0].set_selected(0);
	drop((sizes, d));
	c.h.answer("Settings", "OK")?;
	c.wait("smaller text", || width() < usual * 8 / 10)
		.map_err(|e| format!("{e}: {usual} px, then {} px", width()))?;
	c.h.shot("python-text-size.png")?;
	// The other view keeps its own size.
	t.set_preview(nspire_doc::PageSize::Handheld);
	c.wait("the usual size in the Handheld view", || (width() - usual).abs() <= 2)
		.map_err(|e| format!("{e}: {usual} px, now {} px", width()))?;
	check(w.config.borrow().python_text_size(false) == 7, || {
		"size not kept".into()
	})?;
	w.config.borrow_mut().set_python_text_size(false, 11);
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The widgets of type `T` under `w`, in order.
pub fn all<T: IsA<gtk::Widget>>(w: &gtk::Widget) -> Vec<T> {
	let mut out: Vec<T> = w.downcast_ref::<T>().cloned().into_iter().collect();
	let mut c = w.first_child();
	while let Some(ch) = c {
		out.extend(all::<T>(&ch));
		c = ch.next_sibling();
	}
	out
}

/// Fill the form `title`'s entries with `texts`, tick `checks` and press OK.
pub fn fill_form(c: &Ctx, title: &str, texts: &[&str], checks: &[&str]) -> Result<String, String> {
	let (d, text) = c.h.dialog(title, 10)?;
	for (e, s) in all::<gtk::Entry>(d.upcast_ref()).iter().zip(texts) {
		e.set_text(s);
	}
	for l in checks {
		find_check(d.upcast_ref(), l)
			.ok_or_else(|| format!("no {l:?} in {text}"))?
			.set_active(true);
	}
	drop(d);
	c.h.answer(title, "OK")?;
	Ok(text)
}

/// Edit ▸ Find, Replace, Go to Line, Insert Line Above and Paste Line Below, and Tab to the next snippet field, as
/// in TI's editor; Actions ▸ Rename... and Create Copy...; the Shell's Run..., dir(), From PROGRAM
/// import *... and Go to Python Editor.
fn editor_python_search(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	let program = "abc=1\nAbc=2\nprint(abc+Abc)";
	t.insert_app(NewApp::PythonEditor {
		name: "zzobsa".into(),
		source: program.into(),
	});
	let p = t.python_view().ok_or("python")?;
	let b = p.buffer();
	c.h.pump(200);
	p.view.grab_focus();
	focus_main(c)?;
	let picked = || b.selection_bounds().map(|(s, e)| (s.offset(), e.offset()));
	b.place_cursor(&b.start_iter());
	c.h.xdotool(&["key", "ctrl+f"])?;
	c.h.dialog("Find", 10)?;
	c.h.shot("python-find.png")?;
	let form = fill_form(c, "Find", &["abc"], &[])?;
	check(form.contains("Find whole words only"), || form)?;
	c.wait("first match", || picked() == Some((0, 3)))?;
	// The selection fills Find; the search goes on after it, any case, then in the case of Abc.
	activate_with(c, "python-edit", "find")?;
	fill_form(c, "Find", &[], &[])?;
	c.wait("Abc", || picked() == Some((6, 9)))
		.map_err(|e| format!("{e}: {:?}", picked()))?;
	activate_with(c, "python-edit", "find")?;
	fill_form(c, "Find", &[], &["Match case"])?;
	c.wait("the last Abc", || picked() == Some((22, 25)))
		.map_err(|e| format!("{e}: {:?}", picked()))?;
	activate_with(c, "python-edit", "find")?;
	fill_form(c, "Find", &["zzz"], &[])?;
	let error = c.h.answer("Error", "OK")?;
	check(error.contains("The text was not found"), || error)?;
	c.h.answer("Find", "Cancel")?;
	activate_with(c, "python-edit", "find")?;
	fill_form(c, "Find", &[""], &[])?;
	let error = c.h.answer("Error", "OK")?;
	check(error.contains("Input Error. \"Find\" field is empty."), || error)?;
	c.h.answer("Find", "Cancel")?;
	c.h.xdotool(&["key", "ctrl+h"])?;
	c.h.dialog("Replace", 10)?;
	c.h.shot("python-replace.png")?;
	fill_form(c, "Replace", &["abc", "q"], &["Replace All"])?;
	// Match case stays on from Find.
	c.wait("all replaced", || p.source() == "q=1\nAbc=2\nprint(q+Abc)")
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	w.activate("undo");
	let p = t.python_view().ok_or("python")?;
	let b = p.buffer();
	c.wait("one undo step", || p.source() == program)
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	// Go to Line by keys: the line number is selected, Enter answers OK.
	c.h.xdotool(&["key", "ctrl+g"])?;
	let (goto, _) = c.h.dialog("Go to Line", 10)?;
	c.h.shot("python-goto.png")?;
	c.h.focus(&goto)?;
	c.h.xdotool(&["type", "3"])?;
	c.h.xdotool(&["key", "Return"])?;
	let line = || b.iter_at_mark(&b.get_insert()).line();
	c.wait("line 3", || line() == 2 && c.h.window("Go to Line").is_none())
		.map_err(|e| format!("{e}: line {}", line()))?;
	activate_with(c, "python-edit", "line-above")?;
	check(p.source() == "abc=1\nAbc=2\n\nprint(abc+Abc)" && line() == 2, || {
		format!("{:?} line {}", p.source(), line())
	})?;
	p.view.clipboard().set_text("pasted");
	activate_with(c, "python-edit", "paste-below")?;
	c.wait("pasted below", || {
		p.source() == "abc=1\nAbc=2\n\npasted\nprint(abc+Abc)"
	})
	.map_err(|e| format!("{e}: {:?}", p.source()))?;
	check(line() == 3, || format!("line {}", line()))?;
	c.h.shot("python-search.png")?;
	b.set_text(program);
	p.flush();
	// Rename, Create Copy, and a name in use.
	activate_with(c, "python-edit", "rename")?;
	fill_form(c, "Rename", &["zzrenamed"], &[])?;
	let file = |n: &str| t.doc.borrow().file(n).is_some();
	c.wait("renamed", || file("zzrenamed.py") && !file("zzobsa.py"))?;
	activate_with(c, "python-edit", "copy")?;
	fill_form(c, "Create Copy", &["zzcopy"], &[])?;
	c.wait("copied", || {
		file("zzcopy.py") && t.python_view().is_some_and(|v| v.source() == program)
	})?;
	activate_with(c, "python-edit", "rename")?;
	fill_form(c, "Rename", &["zzrenamed"], &[])?;
	let error = c.h.answer("Error", "OK")?;
	check(error.contains("Name already in use"), || error)?;
	activate_with(c, "python-edit", "rename")?;
	fill_form(c, "Rename", &[&"a".repeat(33)], &[])?;
	let error = c.h.answer("Error", "OK")?;
	check(error.contains("Name cannot be longer than 32 characters."), || error)?;
	// The Shell: Run... lists the programs at the input line.
	w.activate("python-go-shell");
	c.wait("Shell page", || t.shell_view().is_some())?;
	let s = t.shell_view().ok_or("shell")?;
	activate_with(c, "python-edit", "dir")?;
	check(s.entry.text() == "dir()", || s.entry.text().to_string())?;
	s.entry.set_text("");
	let rows = || all::<gtk::ListBoxRow>(s.entry.upcast_ref());
	activate_with(c, "python-edit", "run")?;
	c.wait("program list", || rows().len() == 2)?;
	c.h.shot("python-shell-run.png")?;
	rows()[1].activate();
	c.h.wait("ran", 20, || {
		t.python.transcript().contains("from zzrenamed import *\n3\n")
	})
	.map_err(|e| format!("{e}: {:?}", t.python.transcript()))?;
	activate_with(c, "python-edit", "import")?;
	c.wait("program list", || rows().len() == 2)?;
	rows()[0].activate();
	c.wait("import line", || s.entry.text() == "from zzcopy import *")
		.map_err(|e| format!("{e}: {:?}", s.entry.text()))?;
	activate_with(c, "python-edit", "go-editor")?;
	c.wait("the program run last", || {
		t.page().page == 0 && t.python_view().is_some()
	})?;
	// Tab goes to the next empty field of a snippet.
	let p = t.python_view().ok_or("python")?;
	let b = p.buffer();
	b.insert(&mut b.end_iter(), "\n");
	b.place_cursor(&b.end_iter());
	p.view.grab_focus();
	focus_main(c)?;
	activate_with(c, "python-menu", "for \u{E008} in range(\u{E003}):\r@\u{E001}")?;
	c.h.xdotool(&["type", "i"])?;
	c.h.xdotool(&["key", "Tab"])?;
	c.h.xdotool(&["type", "9"])?;
	c.h.xdotool(&["key", "Tab"])?;
	c.h.xdotool(&["type", "x"])?;
	c.wait("fields filled by Tab", || {
		p.source().ends_with("\nfor i in range(9):\n  x")
	})
	.map_err(|e| format!("{e}: {:?}", p.source()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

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
	// An empty program: Insert Line Above inserts nothing and Find has nothing to search (ui-reference 12.11).
	activate_with(c, "python-edit", "line-above")?;
	activate_with(c, "python-edit", "find")?;
	c.h.pump(200);
	check(p.source().is_empty() && c.h.window("Find").is_none(), || {
		format!("{:?}", p.source())
	})?;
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

/// The empty fields of a snippet show their hint words in the Shell too, in its input line and in a line entered with
/// one: the font has no glyph for their characters.
fn editor_shell_fields(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonShell);
	c.wait("Shell page", || t.shell_view().is_some())?;
	focus_main(c)?;
	let s = t.shell_view().ok_or("shell")?;
	let line = s
		.entry
		.delegate()
		.and_downcast::<gtk::Text>()
		.ok_or("the line's text")?;
	activate_with(c, "python-menu", "for \u{E008} in range(\u{E003}):\r@\u{E001}")?;
	c.h.pump(300);
	let width =
		|from: usize, to: usize| line.compute_cursor_extents(to).0.x() - line.compute_cursor_extents(from).0.x();
	// A letter can be 8.8 pixels wide, and the places are whole ones.
	let (letter, index, size) = (width(0, 4) / 4.0, width(4, 5), width(15, 16));
	check(
		(index - 5.0 * letter).abs() < 2.0 && (size - 4.0 * letter).abs() < 2.0,
		|| format!("index {index} px, size {size} px, a letter {letter} px"),
	)?;
	c.h.shot("shell-fields.png")?;
	c.h.xdotool(&["type", "i"])?;
	c.wait("the first field typed over", || {
		s.entry.text() == "for i in range(\u{E003}):"
	})
	.map_err(|e| format!("{e}: {:?}", s.entry.text()))?;
	c.h.xdotool(&["key", "Tab"])?;
	c.wait("the second field selected", || {
		s.entry.selection_bounds() == Some((15, 16))
	})?;
	c.h.pump(200);
	c.h.shot("shell-fields-second.png")?;
	// The fields in view as the line scrolls.
	s.entry.set_text(&format!("{}\u{E003}", "x = 1234567890 + ".repeat(20)));
	s.entry.set_position(-1);
	c.h.pump(200);
	c.h.shot("shell-fields-scrolled.png")?;
	s.entry.set_text("abs(\u{E009})");
	s.entry.emit_activate();
	c.h.wait("the line ran", 20, || {
		!t.python.running() && t.python.transcript().contains("Error")
	})?;
	c.h.shot("shell-fields-entered.png")?;
	check(s.entry.attributes().is_none_or(|a| a.attributes().is_empty()), || {
		"room in the empty line".into()
	})?;
	// Keys after a click in the text above go to the line, and a wrapped word gets no hyphen.
	let text = common::find_class(s.root.upcast_ref(), "python-shell").ok_or("no text")?;
	let at = gtk::graphene::Point::new(60.0, 60.0);
	let at = text.compute_point(&w.win, &at).ok_or("no place")?;
	let (x, y) = ((at.x() as i32).to_string(), (at.y() as i32).to_string());
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	c.h.pump(200);
	c.h.shot("shell-clicked.png")?;
	check(!s.entry.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN), || {
		"the click missed the text".into()
	})?;
	c.h.xdotool(&["type", "--delay", "40", "print(300*'word')"])?;
	c.wait("the typed line", || s.entry.text() == "print(300*'word')")
		.map_err(|e| format!("{e}: {:?}", s.entry.text()))?;
	c.h.xdotool(&["key", "Return"])?;
	c.h.wait("the words", 20, || {
		!t.python.running() && t.python.transcript().contains(&"word".repeat(300))
	})?;
	c.h.pump(300);
	c.h.shot("shell-words.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// A snippet field with a fixed set of values opens their list, in the editor and in the Shell: the value picked takes
/// the field's place and the next field is selected.
fn editor_python_choices(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "pick".into(),
		source: String::new(),
	});
	c.h.pump(300);
	focus_main(c)?;
	let p = t.python_view().ok_or("python")?;
	activate_with(c, "python-menu", "set_pen(\"\u{E05E}\",\"\u{E056}\")\r")?;
	c.h.pump(400);
	c.h.shot("python-choices.png")?;
	c.h.xdotool(&["key", "Down", "Return"])?;
	c.wait("medium", || p.source().starts_with("set_pen(\"medium\",\"\u{E056}\")"))
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	// The next field's list opens by itself; Escape leaves the field selected, to type in.
	c.h.pump(400);
	c.h.xdotool(&["key", "Escape"])?;
	c.h.pump(400);
	c.h.xdotool(&["type", "x"])?;
	c.wait("typed", || p.source().starts_with("set_pen(\"medium\",\"x\")"))
		.map_err(|e| format!("{e}: {:?}", p.source()))?;
	check(p.go_to_shell(), || "no Shell".into())?;
	c.h.pump(300);
	let s = t.shell_view().ok_or("shell")?;
	activate_with(c, "python-menu", "plt.axes(\"\u{E01D}\")\r")?;
	c.h.pump(400);
	c.h.shot("python-choices-shell.png")?;
	c.h.xdotool(&["key", "Down", "Down", "Return"])?;
	c.wait("axes", || s.entry.text() == "plt.axes(\"axes\")")
		.map_err(|e| format!("{e}: {:?}", s.entry.text()))?;
	// A snippet in place of a selection, and in place of the field that one leaves selected.
	// Tab closes the list as Escape does.
	for close in ["Escape", "Tab", "Escape"] {
		s.entry.select_region(0, -1);
		activate_with(c, "python-menu", "set_pen(\"\u{E05E}\",\"\u{E056}\")\r")?;
		c.h.pump(400);
		let list_open = || {
			let focus = s.entry.root().and_then(|r| r.focus());
			focus.is_some_and(|f| f.ancestor(gtk::Popover::static_type()).is_some())
		};
		c.wait("the first list", list_open)?;
		c.h.xdotool(&["key", "Down", "Return"])?;
		c.wait("the first value", || s.entry.text().starts_with("set_pen(\"medium"))?;
		c.wait("the second list", list_open)?;
		c.h.pump(400);
		c.h.xdotool(&["key", close])?;
		c.wait("no list", || !list_open())?;
		c.h.pump(200);
		c.h.xdotool(&["type", "x"])?;
		c.wait("the second field typed over", || {
			s.entry.text() == "set_pen(\"medium\",\"x\")"
		})
		.map_err(|e| format!("{e}: {:?}", s.entry.text()))?;
	}
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
