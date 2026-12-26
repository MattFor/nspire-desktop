//! GUI cases for work with the keyboard alone.

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("keyboard_python_indent", keyboard_python_indent),
	("sorter_many_pages", sorter_many_pages),
	("keypad_many_pages", keypad_many_pages),
	("sorter_long_names", sorter_long_names),
	("sorter_lists_page", sorter_lists_page),
	("keyboard_graph_tools", keyboard_graph_tools),
	("keyboard_geometry_tools", keyboard_geometry_tools),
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

/// Open a document with this many Notes pages, `Note 0` and on, 50 in a problem.
pub fn open_notes(c: &Ctx, pages: usize) -> Result<DocTab, String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let mut doc = nspire_doc::Document::new(NewApp::Notes);
	for i in 0..pages {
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
	let path = c.docs.join(format!("notes-{pages}.tns"));
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	tab(c)
}

/// The notes of [`open_notes`] that `w` shows.
fn notes_in(w: &impl IsA<gtk::Widget>) -> Vec<String> {
	let all = texts(w.upcast_ref()).into_iter();
	all.filter(|s| s.starts_with("Note ")).collect()
}

/// The keypad's page sorter, `ctrl ▲`, in a document longer than the screen: the arrow keys and the mouse wheel both
/// reach the last page.
fn keypad_many_pages(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = open_notes(c, 40)?;
	w.show_toolbox("keypad");
	c.h.pump(300);
	focus_main(c)?;
	t.focus_page();
	let show = || -> Result<(), String> {
		for key in ["ctrl", "up"] {
			w.keypad.key(key).ok_or("no such key")?.emit_clicked();
		}
		c.wait("the first pages", || notes_in(&t.root).iter().any(|n| n == "Note 1"))?;
		let made = notes_in(&t.root).len();
		check(made < 30, || format!("{made} pictures at first"))
	};
	// The wheel goes first: a page that was shown keeps its picture, which holds no text to look for.
	show()?;
	let (x, y) = (t.root.width() as f32 / 2.0, 150.0);
	let at = t.root.compute_point(&w.win, &gtk::graphene::Point::new(x, y));
	let at = at.ok_or("the page's place")?;
	c.h.xdotool(&["mousemove", &(at.x() as i32).to_string(), &(at.y() as i32).to_string()])?;
	c.h.xdotool(&["click", "--repeat", "60", "--delay", "15", "5"])?;
	c.wait("the last page by wheel", || {
		notes_in(&t.root).iter().any(|n| n == "Note 39")
	})?;
	c.h.pump(300);
	c.h.shot("keypad-pages-wheel.png")?;
	c.h.xdotool(&["mousemove", "200", "685"])?;
	w.keypad.close();
	show()?;
	press(c, "Down", 13)?;
	c.wait("the last page by keys", || {
		notes_in(&t.root).iter().any(|n| n == "Note 39")
	})?;
	c.h.pump(300);
	c.h.shot("keypad-pages-keys.png")?;
	press(c, "Return", 1)?;
	c.wait("page 1.40", || t.page().page == 39)?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.h.pump(300);
	show()?;
	// Behind another document the open popup takes no keys.
	w.new_document();
	c.h.pump(300);
	press(c, "Right", 1)?;
	check(w.keypad.popup_items().is_none(), || {
		"the hidden popup takes the keys".into()
	})?;
	w.activate("close-document");
	c.wait("the new document closed", || w.document_titles().len() == open + 1)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// Four applications on a page and a long problem name do not widen the Documents Toolbox.
fn sorter_long_names(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	let page = PageId { problem: 0, page: 0 };
	let layout = nspire_doc::Layout::FOUR;
	check(t.apply(Edit::SetLayout { page, layout }), || "no four panes".into())?;
	for (pane, app) in [(1, NewApp::Lists), (2, NewApp::Calculator), (3, NewApp::Notes)] {
		let pane = PaneId {
			problem: 0,
			page: 0,
			pane,
		};
		check(t.apply(Edit::InsertApp { pane, app }), || "no application".into())?;
	}
	let name = "Linear regression of the measured temperatures".to_owned();
	check(t.apply(Edit::RenameProblem { problem: 0, name }), || "no name".into())?;
	w.show_toolbox("tools");
	c.h.pump(300);
	let width = || t.root.compute_bounds(&w.win).map_or(0.0, |b| b.x());
	let before = width();
	w.show_toolbox("sorter");
	c.h.pump(300);
	c.h.shot("sorter-long-names.png")?;
	let after = width();
	check(before > 0.0 && before == after, || {
		format!("the Toolbox goes from {before} to {after} pixels")
	})?;
	w.show_toolbox("explorer");
	close(c, open)
}

/// With many pages the Page Sorter makes only the pictures in sight, and the others as they come into sight.
fn sorter_many_pages(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = open_notes(c, 300)?;
	w.show_toolbox("sorter");
	let notes = || notes_in(&w.sorter);
	c.wait("the pages in sight", || notes().iter().any(|n| n == "Note 2"))?;
	c.h.pump(300);
	c.h.shot("sorter-many.png")?;
	let made = notes().len();
	check(made < 20, || format!("{made} pictures for the pages in sight"))?;
	// Page 3.1 comes in at the lower edge. A higher window shows the one below too, without a scroll.
	t.go_to(PageId { problem: 2, page: 0 });
	c.wait("page 2.50", || notes().iter().any(|n| n == "Note 99"))?;
	c.h.pump(300);
	check(!notes().iter().any(|n| n == "Note 101"), || {
		"page 3.2 is in sight".into()
	})?;
	let (width, height) = (w.win.width(), w.win.height());
	w.win.set_default_size(width, height + 80);
	c.wait("page 3.2", || notes().iter().any(|n| n == "Note 101"))?;
	// The list follows to a page also while the window takes a new size.
	for (problem, page, near) in [(4, 0, "Note 199"), (5, 49, "Note 298")] {
		w.win.set_default_size(width, height);
		t.go_to(PageId { problem, page });
		c.wait(near, || notes().iter().any(|n| n == near))?;
		w.win.set_default_size(width, height + 80);
		c.h.pump(300);
	}
	w.win.set_default_size(width, height);
	c.h.pump(300);
	c.h.shot("sorter-many-end.png")?;
	let made = notes().len();
	check(made < 40, || format!("{made} pictures after the last page"))?;
	// The keypad's page sorter, `ctrl ▲`, scrolls to the page shown and does the same.
	w.show_toolbox("keypad");
	for key in ["ctrl", "up"] {
		w.keypad.key(key).ok_or("no such key")?.emit_clicked();
	}
	let notes = || notes_in(&t.root);
	c.wait("its last pages", || notes().iter().any(|n| n == "Note 295"))?;
	c.h.pump(300);
	c.h.shot("keypad-many-pages.png")?;
	let made = notes().len();
	check(made < 60, || format!("{made} pictures in the keypad's page sorter"))?;
	w.keypad.close();
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// Presses of one key.
fn press(c: &Ctx, key: &str, times: usize) -> Result<(), String> {
	let keys = vec![key; times];
	c.h.xdotool(&[&["key"], keys.as_slice()].concat())?;
	c.h.pump(200);
	Ok(())
}

/// Analyze Graph's Zero without a mouse: the arrows move a pointer that the page draws, Enter clicks there.
fn keyboard_graph_tools(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Graphs);
	c.wait("Graphs", || t.graphs_view().is_some())?;
	for (name, text) in [("f1", "x"), ("f2", "x+5")] {
		let expr = nspire_math::parse(text).map_err(|e| format!("{e:?}"))?;
		let edit = nspire_doc::apps::GraphsEdit::SetFunction {
			name: name.into(),
			expr,
		};
		let pane = PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		};
		t.apply(Edit::Graphs { pane, edit });
	}
	c.h.pump(300);
	focus_main(c)?;
	// The mouse rests on the status bar.
	c.h.xdotool(&["mousemove", "200", "685"])?;
	t.focus_page();
	w.activate_with("graphs-menu", "analyze-zero");
	c.h.pump(200);
	let v = t.graphs_view().ok_or("graphs")?;
	let asks = |what: Option<&str>| {
		let now = v.analyze_prompt();
		check(now.as_deref() == what, || format!("{what:?} expected, asks {now:?}"))
	};
	asks(Some("graph?"))?;
	// The pointer starts in the middle, where the line passes.
	press(c, "Right", 1)?;
	press(c, "Left", 1)?;
	c.h.shot("keyboard-which-graph.png")?;
	press(c, "Return", 1)?;
	asks(Some("lower bound?"))?;
	press(c, "Left", 6)?;
	press(c, "Return", 1)?;
	asks(Some("upper bound?"))?;
	press(c, "Right", 12)?;
	c.h.shot("keyboard-bound.png")?;
	press(c, "Return", 1)?;
	c.wait("the zero", || v.point_texts().iter().any(|p| p == "(0, 0)"))
		.map_err(|e| format!("{e}: {:?}", v.point_texts()))?;
	close(c, open)
}

/// A segment without a mouse, then its end point selected and deleted.
fn keyboard_geometry_tools(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Geometry);
	c.wait("Geometry", || t.geometry_view().is_some())?;
	c.h.pump(300);
	focus_main(c)?;
	// The mouse rests on the page: the keys go on from there, and it does not take the pointer back.
	c.h.xdotool(&["mousemove", "600", "400"])?;
	t.focus_page();
	let v = t.geometry_view().ok_or("geometry")?;
	let segments = || {
		let pane = PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		};
		let doc = t.doc.borrow();
		let page = doc.pane(pane).and_then(|p| nspire_doc::apps::Geometry::of(&p));
		page.map_or(0, |g| g.objects.iter().filter(|o| o.constructor == "seg_pp").count())
	};
	w.activate_with("geometry-menu", "segment");
	press(c, "Left", 8)?;
	press(c, "Return", 1)?;
	press(c, "Up", 6)?;
	press(c, "shift+Right", 3)?;
	c.h.shot("keyboard-segment.png")?;
	press(c, "Return", 1)?;
	check(segments() == 1, || format!("{} segments", segments()))?;
	press(c, "Escape", 1)?;
	press(c, "Return", 1)?;
	check(v.selected().is_some(), || "nothing selected".into())?;
	press(c, "Delete", 1)?;
	check(segments() == 0, || "the segment stays".into())?;
	close(c, open)
}

/// A spreadsheet page that was not open yet has its grid in the Page Sorter.
fn sorter_lists_page(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let mut doc = nspire_doc::Document::new(NewApp::Notes);
	let at = PageId { problem: 0, page: 1 };
	let app = Some(NewApp::Lists);
	doc.apply(Edit::AddPage { at, app }).map_err(|e| e.to_string())?;
	let path = c.docs.join("sheet-behind.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	w.show_toolbox("sorter");
	let grid = || super::common::find_class(&sorter_row(c, "page:0:1").ok()?.upcast(), "lists-page");
	c.wait("the page's own grid", || grid().is_some())?;
	c.h.shot("sorter-sheet.png")?;
	w.show_toolbox("explorer");
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}
