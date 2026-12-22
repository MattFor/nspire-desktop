//! GUI cases for work with the keyboard alone.

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("keyboard_python_indent", keyboard_python_indent),
	("sorter_many_pages", sorter_many_pages),
];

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

/// With many pages the Page Sorter makes only the pictures in sight, and the others as they come into sight.
fn sorter_many_pages(c: &Ctx) -> Result<(), String> {
	const PAGES: usize = 300;
	let w = &c.w;
	let open = w.document_titles().len();
	let mut doc = nspire_doc::Document::new(NewApp::Notes);
	for i in 0..PAGES {
		let at = PageId {
			problem: i / 50,
			page: i % 50,
		};
		let app = Some(NewApp::Notes);
		let add = match at.page {
			_ if i == 0 => None,
			0 => Some(Edit::AddProblem { at: at.problem, app }),
			_ => Some(Edit::AddPage { at, app }),
		};
		let pane = PaneId {
			problem: at.problem,
			page: at.page,
			pane: 0,
		};
		let edit = nspire_doc::apps::NotesEdit::SetText(format!("Note {i}"));
		for e in add.into_iter().chain([Edit::Notes { pane, edit }]) {
			doc.apply(e).map_err(|e| e.to_string())?;
		}
	}
	let path = c.docs.join("sorter-many.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.show_toolbox("sorter");
	let notes = || -> Vec<String> {
		let all = texts(w.sorter.upcast_ref()).into_iter();
		all.filter(|s| s.starts_with("Note ")).collect()
	};
	c.wait("the pages in sight", || notes().iter().any(|n| n == "Note 2"))?;
	c.h.pump(300);
	c.h.shot("sorter-many.png")?;
	let made = notes().len();
	check(made < 20, || format!("{made} pictures for the pages in sight"))?;
	t.go_to(PageId { problem: 5, page: 49 });
	c.wait("the last pages", || notes().iter().any(|n| n == "Note 298"))?;
	c.h.pump(300);
	c.h.shot("sorter-many-end.png")?;
	let made = notes().len();
	check(made < 40, || format!("{made} pictures after the last page"))?;
	// The keypad's page sorter, `ctrl ▲`, scrolls to the page shown and does the same.
	w.show_toolbox("keypad");
	for key in ["ctrl", "up"] {
		w.keypad.key(key).ok_or("no such key")?.emit_clicked();
	}
	let notes = || -> Vec<String> {
		let all = texts(t.root.upcast_ref()).into_iter();
		all.filter(|s| s.starts_with("Note ")).collect()
	};
	c.wait("its last pages", || notes().iter().any(|n| n == "Note 295"))?;
	c.h.pump(300);
	c.h.shot("keypad-many-pages.png")?;
	let made = notes().len();
	check(made < 60, || format!("{made} pictures in the keypad's page sorter"))?;
	w.keypad.close();
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}
