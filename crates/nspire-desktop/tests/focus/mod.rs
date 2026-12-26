//! The keyboard focus leaves a view whose text is stored then, and what is drawn anew may be the widget clicked on.

use std::cell::Cell;
use std::rc::Rc;

use nspire_doc::apps::App;

use super::frame::find_type;
use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("focus_every_page", focus_every_page),
	("focus_guard", focus_guard),
	("focus_leaves_program", focus_leaves_program),
	("focus_tool_at_once", focus_tool_at_once),
	("focus_after_menus", focus_after_menus),
	("focus_elsewhere_at_once", focus_elsewhere_at_once),
	("focus_arrows_stay", focus_arrows_stay),
	("focus_after_capture", focus_after_capture),
	("focus_in_sorter", focus_in_sorter),
	("focus_click_in_sorter", focus_click_in_sorter),
	("focus_quick_keys_in_sorter", focus_quick_keys_in_sorter),
];

/// The item `label` of Document Tools, with its group open and the others closed.
pub fn tool(w: &gtk::Widget, label: &str) -> Option<gtk::Button> {
	if let Some(b) = w.downcast_ref::<gtk::Button>() {
		return texts(w).iter().any(|t| t.contains(label)).then(|| b.clone());
	}
	let inner = w.downcast_ref::<gtk::Expander>().and_then(gtk::Expander::child);
	let found = inner
		.into_iter()
		.chain(std::iter::successors(w.first_child(), WidgetExt::next_sibling))
		.filter_map(|c| tool(&c, label))
		.next();
	if let Some(e) = w.downcast_ref::<gtk::Expander>() {
		e.set_expanded(found.is_some());
	}
	found
}

/// A new document with a page of `kind` shown, after a Notes page.
fn open_kind(c: &Ctx, kind: &str) -> Result<DocTab, String> {
	let w = &c.w;
	if kind == "Question" {
		let path = c.docs.join("zzfocus.tns");
		std::fs::write(&path, apps::question_doc()).map_err(|e| e.to_string())?;
		w.open_computer_document(path);
		c.wait("the questions", || tab(c).is_ok_and(|t| t.question_view().is_some()))?;
		let t = tab(c)?;
		t.go_to(PageId { problem: 0, page: 2 });
		c.wait("the text box", || t.question_view().is_some_and(|v| v.text.is_some()))?;
		return Ok(t);
	}
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	w.activate("insert-page");
	c.wait("an empty page", || t.page().page == 1 && t.pane_count() == 0)?;
	let action = match kind {
		"Program" => "insert-program",
		"Python" => "insert-python",
		_ => {
			t.insert_app(NewApp::Notes);
			c.wait(kind, || t.pane_count() == 1)?;
			return Ok(t);
		}
	};
	w.activate(action);
	let (dlg, _) = c.h.dialog("New", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("once");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait(kind, || t.program_view().0.is_some() || t.python_view().is_some())?;
	Ok(t)
}

/// Give the keyboard to the text of the page.
fn focus_text(t: &DocTab) {
	match t.question_view().and_then(|v| v.text.clone()) {
		Some(text) => {
			text.grab_focus();
		}
		None => t.focus_page(),
	}
}

/// Typing, then at once a click on another tab or on a page of the Page Sorter, or the window's close button: the
/// last word is in the document. The big page takes long to store.
fn focus_elsewhere_at_once(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	for kind in ["Program", "Python", "Question", "Notes", "Notes with many boxes"] {
		close_documents(c, &[]);
		let other = w.new_document();
		other.insert_app(NewApp::Notes);
		let t = open_kind(c, kind)?;
		let page = t.page();
		let away = PageId { problem: 0, page: 0 };
		let pane = t.active_pane();
		if kind == "Notes with many boxes" {
			let v = t.notes_view().ok_or("notes")?;
			for i in 0..60 {
				v.buffer().insert_at_cursor(" and ");
				v.insert_math_box().ok_or("no math box")?.set_text(&format!("{i}+1"));
			}
			t.flush();
			c.wait("the boxes", || v.math_boxes().len() == 60)?;
		}
		w.show_toolbox("sorter");
		for (target, word) in [("tab", "zebra"), ("sorter", "yacht"), ("close", "quail")] {
			w.show_tab(&t);
			t.go_to(page);
			c.wait("the page", || t.page() == page)?;
			c.h.pump(900);
			focus_main(c)?;
			focus_text(&t);
			c.h.pump(100);
			let mut keys: Vec<String> = vec!["key".into()];
			keys.extend(word.chars().map(String::from));
			if target != "close" {
				let to = match target {
					"tab" => other.tab_label.clone().upcast::<gtk::Widget>(),
					_ => find_named(w.sorter.upcast_ref(), "page:0:0").ok_or("no row")?,
				};
				let b = to.compute_bounds(&w.win).ok_or("not in the window")?;
				keys.push("mousemove".into());
				keys.push((b.x() + b.width() / 2.0).round().to_string());
				keys.push((b.y() + b.height() / 2.0).round().to_string());
				keys.extend(["click".into(), "1".into()]);
			}
			let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
			c.h.xdotool(&keys)?;
			let xml = || format!("{:?}", t.doc.borrow().pane(pane).and_then(|p| p.app()));
			match target {
				"tab" => c.wait("the other tab", || {
					w.current_tab().is_some_and(|n| n.root == other.root)
				})?,
				"sorter" => c.wait("the first page", || t.page() == away)?,
				_ => {
					// The keys are in the text, the timer that stores it has not run.
					c.h.pump(100);
					w.win.close();
					c.h.dialog("Save Document", 20)?;
					check(xml().contains(word), || {
						format!("{kind}: asked before {word} was stored")
					})?;
					c.h.answer("Save Document", "Cancel")?;
				}
			}
			c.wait(&format!("{kind}, {target}: {word}"), || xml().contains(word))?;
		}
	}
	w.show_toolbox("explorer");
	Ok(())
}

/// Typing, then at once a click on a tool: the text is stored in one step, and the tool does its work.
fn focus_tool_at_once(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	for (kind, label) in [
		("Notes", "Chem Box"),
		("Program", "Go to Line"),
		("Python", "Go to Line"),
		("Question", "Current Question"),
	] {
		close_documents(c, &[]);
		let t = open_kind(c, kind)?;
		w.show_toolbox("tools");
		focus_main(c)?;
		let list = || find_css(w.win.upcast_ref(), "doc-tools");
		c.wait("the tools", || list().and_then(|l| tool(&l, label)).is_some())?;
		c.h.pump(300);
		let button = list().and_then(|l| tool(&l, label)).ok_or("no tool")?;
		let b = button.compute_bounds(&w.win).ok_or("not in the window")?;
		let (x, y) = ((b.x() + 40.0).to_string(), (b.y() + b.height() / 2.0).to_string());
		focus_text(&t);
		c.h.pump(200);
		let xml = || format!("{:?}", t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()));
		let before = xml();
		check(!before.contains("zebra"), || before.clone())?;
		c.h.xdotool(&["key", "z", "e", "b", "r", "a", "mousemove", &x, &y, "click", "1"])?;
		if kind == "Question" {
			// The answer was stored, then the tool took it off: two steps.
			c.wait("the answer stored and cleared", || {
				t.doc.borrow().undo_label().is_some() && !xml().contains("zebra")
			})?;
			c.h.pump(900);
			w.activate("undo");
			c.wait("the answer is back", || xml().contains("zebra"))?;
			w.activate("undo");
			c.wait("no answer", || xml() == before)?;
			continue;
		}
		if kind == "Notes" {
			c.wait("a chem box", || {
				t.notes_view().is_some_and(|v| v.chem_boxes().len() == 1)
			})?;
		} else {
			let (dlg, _) = c.h.dialog("Go to Line", 10)?;
			dlg.close();
			c.wait("no dialog", || c.h.window("Go to Line").is_none())?;
		}
		c.wait("the text", || xml().contains("zebra"))?;
		check(button.is_ancestor(&w.win), || {
			format!("{kind}: the tools were filled anew")
		})?;
		c.h.pump(900);
		w.activate("undo");
		c.wait("one step back", || xml() == before)?;
	}
	w.show_toolbox("explorer");
	Ok(())
}

fn find_css(w: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
	if w.has_css_class(class) {
		return Some(w.clone());
	}
	std::iter::successors(w.first_child(), WidgetExt::next_sibling).find_map(|c| find_css(&c, class))
}

/// Whether a row of Document Tools that the window still has got the keyboard.
pub(super) fn in_tools(c: &Ctx) -> bool {
	let focus = GtkWindowExt::focus(&c.w.win).filter(|f| f.root().is_some());
	std::iter::successors(focus, WidgetExt::parent).any(|p| p.has_css_class("doc-tools"))
}

/// The first group of Document Tools.
pub(super) fn tools_group(w: &gtk::Widget) -> Option<gtk::Widget> {
	find_css(w, "doc-tools").and_then(|l| find_type(&l, "GtkExpander"))
}

/// Click the title of a group, or the middle of another widget, with the mouse.
fn click(c: &Ctx, v: &gtk::Widget) -> Result<(), String> {
	let b = v.compute_bounds(&c.w.win).ok_or("not in the window")?;
	let title = v.downcast_ref::<gtk::Expander>().and_then(gtk::Expander::label_widget);
	let down = title.map_or(b.height() / 2.0, |t| t.height() as f32 / 2.0);
	let (x, y) = (b.x() + b.width() / 2.0, b.y() + down);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"])?;
	c.h.pump(200);
	Ok(())
}

/// On a page of every application: a click elsewhere while something is typed, and the page with the keyboard goes.
fn focus_every_page(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	close_documents(c, &[]);
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	let (first, second) = (PageId { problem: 0, page: 0 }, PageId { problem: 0, page: 1 });
	let in_tools = || in_tools(c);
	for app in [
		NewApp::Notes,
		NewApp::Calculator,
		NewApp::Lists,
		NewApp::Graphs,
		NewApp::DataStats,
		NewApp::Geometry,
		NewApp::DataQuest,
	] {
		let name = format!("{app:?}");
		t.go_to(first);
		w.activate("insert-page");
		c.wait("an empty page", || t.page() == second && t.pane_count() == 0)?;
		t.insert_app(app);
		c.wait(&name, || t.pane_count() == 1)?;
		w.show_toolbox("sorter");
		c.h.pump(200);
		focus_main(c)?;
		t.focus_page();
		c.h.xdotool(&["key", "1"])?;
		c.h.pump(100);
		let row = find_named(w.sorter.upcast_ref(), "page:0:0").ok_or("no row")?;
		click(c, &row)?;
		c.wait("the first page", || t.page() == first)?;
		// Its group of tools, by the mouse, right after typing.
		t.go_to(second);
		w.show_toolbox("tools");
		c.h.pump(200);
		t.focus_page();
		c.h.xdotool(&["key", "2"])?;
		if let Some(e) = tools_group(w.win.upcast_ref()) {
			click(c, &e)?;
		}
		// The page goes while it has the keyboard, then the tools take it.
		t.focus_page();
		c.h.xdotool(&["key", "3"])?;
		// The key reaches the page first, as from one person's hands.
		c.h.pump(100);
		w.activate("delete-page");
		c.wait("the page is gone", || t.page() == first)?;
		c.h.xdotool(&["key", "F6"])?;
		c.wait("the keyboard in the tools", in_tools)?;
		c.h.xdotool(&["key", "Escape"])?;
		c.wait("the keyboard on the page", || {
			GtkWindowExt::focus(&w.win).is_some_and(|f| f.is_ancestor(&t.root))
		})
		.map_err(|e| format!("{name}: {e}"))?;
		w.activate("undo");
		c.wait("the page is back", || {
			t.doc.borrow().problem(first.problem).is_ok_and(|p| p.page_count() == 2)
		})?;
		t.go_to(second);
		t.focus_page();
		w.activate("delete-page");
		c.wait("the page is gone again", || t.page() == first)?;
	}
	// The tab with the keyboard goes, then another one is clicked.
	t.focus_page();
	let other = w.new_document();
	other.insert_app(NewApp::Lists);
	other.focus_page();
	c.h.xdotool(&["key", "4"])?;
	close_documents(c, std::slice::from_ref(&t.root));
	t.focus_page();
	c.h.xdotool(&["key", "F6"])?;
	c.wait("the keyboard in the tools", in_tools)?;
	w.show_toolbox("explorer");
	Ok(())
}

/// A handler of `on_leave` may take the old and the new focus widget out of the window.
fn focus_guard(c: &Ctx) -> Result<(), String> {
	for take_old in [true, false] {
		let (old, new) = (gtk::Entry::new(), gtk::Button::with_label("new"));
		let (left, right) = (
			gtk::Box::new(gtk::Orientation::Vertical, 0),
			gtk::Box::new(gtk::Orientation::Vertical, 0),
		);
		left.append(&old);
		right.append(&new);
		let both = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		both.append(&left);
		both.append(&right);
		let calls = Rc::new(Cell::new(0));
		let gone = if take_old { left } else { right };
		let (root, taken) = (both.clone(), gone.clone());
		// As in the app, before the window is shown: a controller added later does not know that the focus is there.
		nspire_desktop::ui::on_leave(&old, Rc::downgrade(&calls), move |n| {
			n.set(n.get() + 1);
			if taken.parent().is_some() {
				root.remove(&taken);
			}
		});
		let win = gtk::Window::builder().title("Focus").child(&both).build();
		win.present();
		c.wait("the window", || win.is_mapped())?;
		old.grab_focus();
		new.grab_focus();
		check(calls.get() == 0, || "called inside the signal".into())?;
		c.wait("the call", || calls.get() == 1 && gone.parent().is_none())?;
		c.h.pump(200);
		win.destroy();
	}
	Ok(())
}

/// Text typed in the Program Editor is stored once, whatever is clicked next.
fn focus_leaves_program(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	close_documents(c, &[]);
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	w.activate("insert-program");
	let (dlg, _) = c.h.dialog("New", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("leaves");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("Program Editor", || t.program_view().0.is_some())?;
	let page = t.active_pane();
	let stored = || -> Vec<String> {
		match t.doc.borrow().pane(page).and_then(|p| p.app()) {
			Ok(App::Program(p)) => p.body,
			_ => Vec::new(),
		}
	};
	let program = PageId {
		problem: page.problem,
		page: page.page,
	};
	w.show_toolbox("sorter");
	c.h.pump(300);
	let before = stored();
	type Leave<'a> = (&'a str, Box<dyn Fn() -> Result<(), String> + 'a>);
	let ways: [Leave; 3] = [
		(
			"a row of the Page Sorter",
			Box::new(|| {
				let row = find_named(w.sorter.upcast_ref(), "page:0:0").ok_or("no row")?;
				row.grab_focus();
				Ok(())
			}),
		),
		(
			"Document Tools",
			Box::new(|| {
				w.show_toolbox("tools");
				let group = tools_group(w.win.upcast_ref()).ok_or("no group")?;
				check(group.grab_focus(), || "the group takes no focus".into())
			}),
		),
		(
			"another page at once",
			Box::new(|| {
				// The view that holds the text goes before the call comes.
				t.go_to(PageId { problem: 0, page: 0 });
				Ok(())
			}),
		),
	];
	for (n, (name, leave)) in ways.iter().enumerate() {
		t.go_to(program);
		c.wait("the program", || t.program_view().0.is_some())?;
		focus_main(c)?;
		let v = t.program_view().0.ok_or("program")?;
		v.view.grab_focus();
		c.wait("the keyboard in the program", || v.view.has_focus())?;
		let line = format!("Disp {n}");
		v.buffer().set_text(&line);
		leave()?;
		c.wait(name, || stored() == [line.clone()])?;
		c.h.pump(900);
		check(stored() == [line.clone()], || format!("{name}: {:?}", stored()))?;
		w.activate("undo");
		c.wait("one step back", || stored() == before)?;
	}
	w.show_toolbox("explorer");
	Ok(())
}

/// The popover in `w` that is open.
fn open_popover(w: &gtk::Widget) -> Option<gtk::Popover> {
	let here = w.downcast_ref::<gtk::Popover>().filter(|p| p.is_visible()).cloned();
	here.or_else(|| std::iter::successors(w.first_child(), WidgetExt::next_sibling).find_map(|c| open_popover(&c)))
}

/// Escape closes a menu, and the keys go back to the widget that had them: after the menu of a page, with a submenu
/// open too, of a document tab and of a file, and after GTK's own menu of a text. A chosen item keeps them where it
/// sent them.
fn focus_after_menus(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let focus = || GtkWindowExt::focus(&w.win);
	let menu = || open_popover(w.win.upcast_ref());
	let escape = |what: &str, had: Option<gtk::Widget>| -> Result<(), String> {
		c.wait(&format!("{what}: a menu"), || menu().is_some())?;
		c.h.pump(200);
		// One for a submenu, one for the menu.
		for _ in 0..2 {
			if menu().is_some() {
				c.h.xdotool(&["key", "Escape"])?;
				c.h.pump(300);
			}
		}
		check(menu().is_none(), || format!("{what}: Escape leaves the menu open"))?;
		let now = focus();
		check(now == had, || {
			format!("{what}: the keys are at {now:?}, not at {had:?}")
		})
	};
	// A left click first: it may give the keys to another widget.
	let right = |what: &str, on: &gtk::Widget| -> Result<(), String> {
		let b = on
			.compute_bounds(&w.win)
			.ok_or_else(|| format!("{what}: not in the window"))?;
		let (x, y) = (b.x() + b.width() / 2.0, b.y() + b.height() / 2.0);
		let (x, y) = (x.round().to_string(), y.round().to_string());
		c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
		c.h.pump(500);
		let had = focus();
		check(had.is_some(), || format!("{what}: nothing has the keys"))?;
		c.h.xdotool(&["click", "3"])?;
		escape(what, had)
	};
	focus_main(c)?;
	for (what, app) in [
		("Graphs", NewApp::Graphs),
		("Geometry", NewApp::Geometry),
		("Lists", NewApp::Lists),
		("Notes", NewApp::Notes),
	] {
		close_documents(c, &[]);
		let t = w.new_document();
		t.insert_app(app);
		c.wait(what, || t.pane_count() >= 1)?;
		c.h.pump(500);
		t.focus_page();
		right(what, t.content.upcast_ref())?;
		if what == "Graphs" {
			let had = focus();
			let submenu = || -> Result<(), String> {
				// GTK 4.14 finds the widget under the pointer again only when the pointer moves.
				c.h.xdotool(&["mousemove_relative", "3", "3", "click", "3"])?;
				c.wait("the page's menu", || menu().is_some())?;
				c.h.pump(200);
				let zoom = || focus().filter(|f| texts(f).iter().any(|t| t.contains("Zoom")));
				// Recent is grey until a command was used, and the keys go past it then.
				for _ in 0..6 {
					if zoom().is_none() {
						c.h.xdotool(&["key", "Down"])?;
						c.h.pump(50);
					}
				}
				let item = zoom().ok_or("no Zoom in the page's menu")?;
				c.h.xdotool(&["key", "Right"])?;
				c.wait("the keys are in the submenu", || zoom().is_some_and(|f| f != item))
			};
			submenu()?;
			escape("submenu", had.clone())?;
			submenu()?;
			c.h.xdotool(&["key", "Down", "Return"])?;
			let (dlg, _) = c.h.dialog("Window Settings", 10)?;
			c.h.focus(&dlg)?;
			c.h.xdotool(&["key", "Escape"])?;
			c.wait("no dialog", || c.h.window("Window Settings").is_none())?;
			focus_main(c)?;
			check(focus() == had, || {
				format!("after a dialog the keys are at {:?}, not at {had:?}", focus())
			})?;
		}
	}
	let t = tab(c)?;
	right("tab", t.tab_label.upcast_ref())?;
	t.insert_app(NewApp::Calculator);
	c.wait("a Calculator", || t.calc_view().is_some())?;
	t.focus_page();
	c.h.pump(300);
	let had = focus();
	w.activate("variables");
	escape("Variables", had)?;
	w.show_toolbox("explorer");
	c.h.pump(300);
	right("files", w.computer.view.upcast_ref())?;

	let p = &w.computer;
	c.select(p, &["notes.txt"])?;
	p.popup_menu(p.view.upcast_ref(), 20.0, 20.0);
	c.wait("the files' menu", || menu().is_some())?;
	c.h.pump(200);
	let item = menu()
		.and_then(|m| find_label(m.upcast_ref(), "Rename"))
		.and_then(|l| l.ancestor(glib::Type::from_name("GtkModelButton")?))
		.ok_or("no Rename")?;
	check(item.activate(), || "Rename does not activate".into())?;
	c.wait("rename entry", || p.rename_entry().is_some())?;
	c.h.pump(500);
	let entry = p.rename_entry().ok_or("the entry went")?;
	check(focus().is_some_and(|f| f.is_ancestor(&entry)), || {
		format!("Rename: the keys are at {:?}", focus())
	})?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("no entry", || p.rename_entry().is_none())?;
	close_documents(c, &[]);
	Ok(())
}

/// Arrow keys that a page has no use for leave the keyboard in the page: after a colour from the menu of a graph, and
/// after a second click on an axis label closed its list of variables.
fn focus_arrows_stay(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let click = |on: &gtk::Widget, x: f32, y: f32| -> Result<(), String> {
		let at = gtk::graphene::Point::new(x * on.width() as f32, y * on.height() as f32);
		let p = on.compute_point(&w.win, &at).ok_or("no place")?;
		let (x, y) = (p.x().round().to_string(), p.y().round().to_string());
		c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
		c.h.pump(300);
		Ok(())
	};
	let stays = |t: &DocTab, what: &str| -> Result<(), String> {
		c.h.xdotool(&["key", "Down", "Down", "Down"])?;
		c.h.pump(300);
		let now = GtkWindowExt::focus(&w.win);
		check(now.as_ref().is_some_and(|f| f.is_ancestor(&t.content)), || {
			format!("{what}: the keys left the page for {now:?}")
		})
	};
	let pane = pane(0, 0, 0);
	let t = w.new_document();
	t.insert_app(NewApp::Graphs);
	t.apply(nspire_doc::Edit::Graphs {
		pane,
		edit: nspire_doc::apps::GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: nspire_math::parse("x/2").map_err(|e| e.to_string())?,
		},
	});
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.wait("the graph", || v.is_drawn() && v.drawn_colours().len() == 1)?;
	v.show_entry(false, true);
	focus_main(c)?;
	c.h.pump(500);
	let blue = v.drawn_colours();
	// (4, 2) in the standard window.
	click(v.area.upcast_ref(), 0.7, 0.5 - 2.0 / 13.34)?;
	check(v.has_picked(), || "no graph picked".into())?;
	let had = GtkWindowExt::focus(&w.win);
	c.h.xdotool(&["click", "3"])?;
	let item = |label: &str| {
		let here = |l: &gtk::Widget| {
			l.downcast_ref::<gtk::Label>()
				.is_some_and(|l| l.label() == label && l.is_mapped())
		};
		fn find(w: &gtk::Widget, here: &dyn Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
			let mut below = std::iter::successors(w.first_child(), WidgetExt::next_sibling);
			here(w)
				.then(|| w.clone())
				.or_else(|| below.find_map(|c| find(&c, here)))
		}
		find(open_popover(w.win.upcast_ref())?.upcast_ref(), &here)?.ancestor(glib::Type::from_name("GtkModelButton")?)
	};
	for label in ["Color", "Line Color", "Red"] {
		c.wait(label, || item(label).is_some())?;
		c.h.pump(400);
		check(item(label).is_some_and(|i| i.activate()), || label.into())?;
	}
	c.wait("a red graph", || v.drawn_colours() != blue)?;
	c.h.pump(500);
	let now = GtkWindowExt::focus(&w.win);
	check(now == had, || format!("Red: the keys are at {now:?}, not at {had:?}"))?;
	stays(&t, "Red")?;
	close_documents(c, &[]);

	let t = w.new_document();
	t.insert_app(NewApp::DataStats);
	t.apply(nspire_doc::Edit::SetVariable {
		problem: 0,
		variable: nspire_doc::sym::Variable::new("num2", nspire_doc::sym::VarKind::List, "{2,3,1,4,5,3,6,7}"),
	});
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	c.wait("the points", || v.dots().len() == 8)?;
	c.h.pump(300);
	click(v.y_caption.upcast_ref(), 0.5, 0.5)?;
	check(v.picking(), || "no list of variables".into())?;
	click(v.y_caption.upcast_ref(), 0.5, 0.5)?;
	check(!v.picking(), || "the list stays".into())?;
	stays(&t, "y label")?;
	close_documents(c, &[]);
	Ok(())
}

/// `View it.` opens the Screen Capture window, and when that closes the keys are where they were before.
fn focus_after_capture(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("a page", || t.notes_view().is_some())?;
	focus_main(c)?;
	t.focus_page();
	c.h.pump(300);
	let had = GtkWindowExt::focus(&w.win);
	let shown = w.captures.window().clone();
	for by_key in [false, true] {
		c.h.xdotool(&["key", "ctrl+j"])?;
		c.wait("the popup", || w.toast_visible())?;
		c.h.pump(300);
		let view = common::find_button(w.win.upcast_ref(), "View it.").ok_or("no View it.")?;
		if by_key {
			view.grab_focus();
			c.h.xdotool(&["key", "Return"])?;
		} else {
			let b = view.compute_bounds(&w.win).ok_or("no place")?;
			let (x, y) = (b.x() + b.width() / 2.0, b.y() + b.height() / 2.0);
			let (x, y) = (x.round().to_string(), y.round().to_string());
			c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
		}
		c.wait("the window", || shown.is_visible())?;
		c.h.pump(300);
		shown.activate_action("cap.close", None).map_err(|e| e.to_string())?;
		c.wait("no window", || !shown.is_visible())?;
		focus_main(c)?;
		c.h.pump(300);
		let now = GtkWindowExt::focus(&w.win);
		check(now == had && had.is_some(), || {
			format!("by key {by_key}: the keys are at {now:?}, not at {had:?}")
		})?;
	}
	close_documents(c, &[]);
	Ok(())
}

/// The Page Sorter shows the current page, a pasted one too, and keeps the keys after Paste, Undo and Redo.
fn focus_in_sorter(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	for _ in 0..12 {
		t.insert_app(NewApp::Notes);
		t.insert_page();
	}
	t.insert_app(NewApp::Notes);
	w.show_toolbox("sorter");
	focus_main(c)?;
	c.h.pump(500);
	let last = page_count(&t, 0) - 1;
	let in_sight = |page: usize| -> Result<(), String> {
		c.wait(&format!("page {page} in sight"), || {
			let Ok(row) = sorter_row(c, &format!("page:0:{page}")) else {
				return false;
			};
			let Some(scroll) = row.ancestor(gtk::ScrolledWindow::static_type()) else {
				return false;
			};
			let b = row.compute_bounds(&scroll);
			b.is_some_and(|b| b.height() > 0.0 && b.y() >= -1.0 && b.y() + b.height() <= scroll.height() as f32 + 1.0)
		})
	};
	for page in [0, last] {
		w.sorter.select_row(Some(&sorter_row(c, &format!("page:0:{page}"))?));
		c.wait("the page", || t.page().page == page)?;
		in_sight(page)?;
		if page == 0 {
			c.h.xdotool(&["key", "ctrl+c"])?;
			c.h.pump(100);
		}
	}
	for (key, pages) in [("ctrl+v", last + 2), ("ctrl+z", last + 1), ("ctrl+y", last + 2)] {
		c.h.xdotool(&["key", key])?;
		c.wait(key, || page_count(&t, 0) == pages)?;
		c.h.pump(500);
		check(in_sorter(c), || {
			format!("{key}: the keys are at {:?}", GtkWindowExt::focus(&w.win))
		})?;
		if key == "ctrl+v" {
			in_sight(last + 1)?;
			c.h.shot("focus-sorter-pasted.png")?;
		}
	}
	w.show_toolbox("explorer");
	close_documents(c, &[]);
	Ok(())
}

/// Arrow keys right behind a click on a page go on from that page. GTK still uses the row clicked then.
fn focus_quick_keys_in_sorter(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = keyboard::open_notes(c, 9)?;
	w.show_toolbox("sorter");
	focus_main(c)?;
	c.h.pump(1000);
	for i in 0..24 {
		// Two pages that are in sight, one after the other.
		let to = i % 2;
		let row = sorter_row(c, &format!("page:0:{to}"))?;
		let middle = gtk::graphene::Point::new(row.width() as f32 / 2.0, row.height() as f32 / 2.0);
		let p = row.compute_point(&w.win, &middle).ok_or("no place")?;
		drop(row);
		let (x, y) = (p.x().round().to_string(), p.y().round().to_string());
		// The keys wait in the queue behind the click, so nothing of the app runs between them.
		c.h.xdotool(&[
			"mousemove",
			&x,
			&y,
			"click",
			"1",
			"key",
			"--delay",
			"0",
			"Down",
			"Down",
			"Up",
		])?;
		c.wait("the page below the one clicked", || t.page().page == to + 1)
			.map_err(|e| format!("round {i}: {e}: {}", t.page().page))?;
		c.h.pump(400);
		w.sorter.adjustment().ok_or("no adjustment")?.set_value(0.0);
		c.h.pump(100);
	}
	drop(t);
	close_documents(c, &[]);
	Ok(())
}

/// After the wheel, a click on a page in sight leaves the list where it is, so that the next click hits the same page.
fn focus_click_in_sorter(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	for (pages, turns) in [(9, "4"), (285, "40")] {
		let t = keyboard::open_notes(c, pages)?;
		w.show_toolbox("sorter");
		focus_main(c)?;
		c.h.pump(500);
		let list = &w.sorter;
		let scroll = list.ancestor(gtk::ScrolledWindow::static_type()).ok_or("no scroll")?;
		let at = list.adjustment().ok_or("no adjustment")?;
		let click = |row: &gtk::ListBoxRow| -> Result<(), String> {
			let middle = gtk::graphene::Point::new(row.width() as f32 / 2.0, row.height() as f32 / 2.0);
			let p = row.compute_point(&w.win, &middle).ok_or("no place")?;
			let (x, y) = (p.x().round().to_string(), p.y().round().to_string());
			c.h.xdotool(&["mousemove", &x, &y, "click", "1"]).map(drop)
		};
		let first = sorter_row(c, "page:0:1")?;
		click(&first)?;
		c.wait("page 1.2", || t.page().page == 1)?;
		c.h.pump(500);
		c.h.xdotool(&["click", "--repeat", turns, "--delay", "20", "5"])?;
		c.h.pump(1000);
		// The lowest page that is in sight as a whole.
		let whole = |r: &gtk::ListBoxRow| {
			let b = r.compute_bounds(&scroll);
			b.is_some_and(|b| b.height() > 50.0 && b.y() >= 0.0 && b.y() + b.height() <= scroll.height() as f32)
		};
		let row = (0..)
			.map_while(|i| list.row_at_index(i))
			.filter(|r| r.widget_name().starts_with("page:") && whole(r))
			.last()
			.ok_or("no page in sight")?;
		let (name, before) = (row.widget_name(), at.value());
		check(before > 100.0, || format!("the wheel went to {before}"))?;
		click(&row)?;
		c.wait("the page clicked", || {
			list.selected_row().is_some_and(|r| r.widget_name() == name)
		})?;
		c.h.pump(1000);
		check(at.value() == before, || {
			format!(
				"{pages} pages: a click on {name} took the list from {before} to {}",
				at.value()
			)
		})?;
		check(in_sorter(c), || "the keys left the Page Sorter".into())?;
		// The arrow keys go on from there, and the page they reach comes into sight.
		for (key, times) in [("Down", 3), ("Up", 6)] {
			let from = t.page().page;
			for _ in 0..times {
				c.h.xdotool(&["key", key])?;
				c.h.pump(100);
			}
			c.wait(key, || {
				t.page().page != from && list.selected_row().is_some_and(|r| whole(&r))
			})?;
		}
	}
	w.show_toolbox("explorer");
	close_documents(c, &[]);
	Ok(())
}
