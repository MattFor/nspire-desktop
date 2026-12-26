//! The window on any desktop: its icons, its size on small screens, and the menus of the frame.

use nspire_doc::apps::{App, GraphsEdit, NotesEdit, PlotKind};

use super::frame::find_type;
use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("window_icons", window_icons),
	("window_half_screen", window_half_screen),
	("window_tab_menu", window_tab_menu),
	("window_page_keys", window_page_keys),
	("window_sorter_rows", window_sorter_rows),
	("window_default_settings", window_default_settings),
	("window_sorter_pictures", window_sorter_pictures),
	("window_keyboard_home", window_keyboard_home),
	("window_sorter_kept_picture", window_sorter_kept_picture),
	("window_group_four", window_group_four),
	("window_insert_dataquest", window_insert_dataquest),
	("window_problem_limit", window_problem_limit),
	("window_chosen_pane", window_chosen_pane),
	("window_tools_stay", window_tools_stay),
];

/// An application goes into the empty pane it was chosen in, and empty panes leave the page its shape.
fn window_chosen_pane(c: &Ctx) -> Result<(), String> {
	use nspire_doc::AppKind;
	let w = &c.w;
	super::close_documents(c, &[]);
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("the page", || t.content.width() > 0)?;
	let shape = || (t.content.width(), t.content.height());
	let whole = shape();
	t.select_layout(nspire_doc::Layout::FOUR);
	c.h.pump(300);
	c.h.shot("window-empty-panes.png")?;
	check(shape() == whole, || format!("{whole:?} became {:?}", shape()))?;
	// Which quarter of the page a widget stands in: (right, bottom).
	let quarter_of = |v: &gtk::Widget, page: &gtk::Box| {
		let b = v.compute_bounds(page)?;
		let (x, y) = (b.x() + b.width() / 2.0, b.y() + b.height() / 2.0);
		Some((x > whole.0 as f32 / 2.0, y > whole.1 as f32 / 2.0))
	};
	let quarter = |v: &gtk::Widget| quarter_of(v, &t.content);
	fn lists(v: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
		if v.has_css_class("add-app") {
			out.push(v.clone());
			return;
		}
		let mut child = v.first_child();
		while let Some(ch) = child {
			// The first item of each list stands for it.
			let n = out.len();
			lists(&ch, out);
			if out.len() > n && ch.has_css_class("add-app") {
				return;
			}
			child = ch.next_sibling();
		}
	}
	let choose = |at: (bool, bool), key: &str| -> Result<(), String> {
		let mut found = Vec::new();
		lists(t.content.upcast_ref(), &mut found);
		let item = found
			.iter()
			.find(|i| {
				let pane = i.ancestor(gtk::Frame::static_type());
				pane.and_then(|p| quarter(&p)) == Some(at)
			})
			.ok_or("no list there")?;
		focus_main(c)?;
		item.grab_focus();
		c.h.xdotool(&["key", key]).map(drop)
	};
	choose((false, true), "6")?;
	c.wait("Notes", || t.pane_count() == 2)?;
	c.h.pump(300);
	let notes = |t: &DocTab| t.notes_view().map(|v| v.view.clone().upcast::<gtk::Widget>());
	let v = notes(&t).ok_or("no Notes")?;
	c.h.shot("window-chosen-pane.png")?;
	check(quarter(&v) == Some((false, true)), || {
		format!("Notes stands at {:?}", quarter(&v))
	})?;
	choose((true, false), "2")?;
	c.wait("Graphs", || t.pane_count() == 3)?;
	c.h.pump(300);
	let kinds = |t: &DocTab| -> Vec<AppKind> {
		let doc = t.doc.borrow();
		let page = doc.problem(0).and_then(|p| p.page(0));
		page.map(|p| p.panes().map(|a| a.kind()).collect()).unwrap_or_default()
	};
	// The file has them clockwise.
	check(
		kinds(&t) == [AppKind::Calculator, AppKind::Graphs, AppKind::Notes],
		|| format!("{:?}", kinds(&t)),
	)?;
	check(shape() == whole, || format!("{whole:?} became {:?}", shape()))?;
	choose((true, true), "6")?;
	c.wait("four", || t.pane_count() == 4)?;
	c.h.shot("window-four-panes.png")?;
	let notes_stay = |after: &str| -> Result<(), String> {
		c.wait("three applications", || t.pane_count() == 3)?;
		c.h.pump(300);
		t.set_active(2);
		let at = notes(&t).and_then(|v| quarter(&v));
		check(at == Some((false, true)), || {
			format!("Notes stands at {at:?} after {after}")
		})
	};
	w.activate("undo");
	notes_stay("Undo")?;
	w.activate("redo");
	c.wait("four again", || t.pane_count() == 4)?;
	w.activate("undo");
	notes_stay("Redo and Undo")?;
	// Another page with free panes leaves the first one as it is.
	w.activate("insert-page");
	t.insert_app(NewApp::Notes);
	t.select_layout(nspire_doc::Layout::FOUR);
	c.h.pump(300);
	choose((true, true), "6")?;
	c.wait("Notes on page 1.2", || t.pane_count() == 2)?;
	t.go_to(PageId { problem: 0, page: 0 });
	notes_stay("work on another page")?;
	// The file has the free pane too.
	t.apply(Edit::RemoveApp {
		pane: PaneId {
			problem: 0,
			page: 0,
			pane: 1,
		},
	});
	let path = c.h.home.join("window-places.tns");
	t.save_to(&path)?;
	super::close_documents(c, &[]);
	w.open_computer_document(path);
	c.wait("opened again", || super::tab(c).is_ok_and(|t| t.pane_count() == 2))?;
	c.h.pump(300);
	let t = super::tab(c)?;
	t.set_active(1);
	let at = notes(&t).and_then(|v| quarter_of(&v, &t.content));
	c.h.shot("window-places-opened.png")?;
	check(at == Some((false, true)), || {
		format!("Notes stands at {at:?} in the file")
	})
}

/// The groups of Document Tools stay as the user has them, after an edit and when an item of the menu changes.
fn window_tools_stay(c: &Ctx) -> Result<(), String> {
	fn group(w: &gtk::Widget, label: &str) -> Option<gtk::Expander> {
		if let Some(e) = w.downcast_ref::<gtk::Expander>()
			&& e.label().is_some_and(|l| l == label)
		{
			return Some(e.clone());
		}
		let inner = w.downcast_ref::<gtk::Expander>().and_then(gtk::Expander::child);
		inner
			.into_iter()
			.chain(std::iter::successors(w.first_child(), WidgetExt::next_sibling))
			.find_map(|c| group(&c, label))
	}
	let w = &c.w;
	super::close_documents(c, &[]);
	let t = w.new_document();
	t.insert_app(NewApp::Graphs);
	w.show_toolbox("tools");
	let find = |label: &str| group(w.win.upcast_ref(), label).ok_or_else(|| format!("no group {label}"));
	c.wait("Document Tools", || find("8:Geometry").is_ok())?;
	let (closed, open) = (find("4:Window / Zoom")?, find("1:Points & Lines")?);
	closed.set_expanded(false);
	open.set_expanded(true);
	let expr = nspire_math::parse("x^2").map_err(|e| format!("{e:?}"))?;
	t.apply(Edit::Graphs {
		pane: PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		},
		edit: GraphsEdit::SetFunction {
			name: "f1".into(),
			expr,
		},
	});
	c.h.pump(300);
	c.h.shot("window-tools-stay.png")?;
	check(
		find("4:Window / Zoom")? == closed && !closed.is_expanded() && find("1:Points & Lines")?.is_expanded(),
		|| "an edit filled Document Tools again".into(),
	)?;
	// F6, then a digit for the group and one for its item: the tool runs and the page has the keyboard. Enter does too.
	let in_tools = || super::focus::in_tools(c);
	let on_page = || GtkWindowExt::focus(&w.win).is_some_and(|f| f.is_ancestor(&t.root));
	t.apply(Edit::Graphs {
		pane: PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		},
		edit: GraphsEdit::SetFunction {
			name: "f2".into(),
			expr: nspire_math::parse("x+1").map_err(|e| format!("{e:?}"))?,
		},
	});
	let g = t.graphs_view().ok_or("no Graphs view")?;
	focus_main(c)?;
	t.focus_page();
	for enter in [false, true] {
		c.h.xdotool(&["key", "F6"])?;
		c.wait("the keyboard in the tools", in_tools)?;
		c.h.xdotool(&["key", "6"])?;
		c.wait("Analyze Graph open", || {
			find("6:Analyze Graph").is_ok_and(|e| e.is_expanded())
		})?;
		if enter {
			c.h.xdotool(&["key", "Down", "Down", "Down", "Return"])?;
		} else {
			c.h.xdotool(&["key", "4"])?;
		}
		c.wait("Intersection asks for a graph", || {
			g.analyze_prompt().as_deref() == Some("graph?")
		})?;
		check(on_page(), || format!("the keyboard is not on the page, Enter: {enter}"))?;
		c.h.xdotool(&["key", "Escape"])?;
		c.wait("the tool has ended", || g.analyze_prompt().is_none())?;
	}
	// A box plot has other items than a dot plot.
	t.apply(Edit::SetVariable {
		problem: 0,
		variable: nspire_doc::sym::Variable::new("nums", nspire_doc::sym::VarKind::List, "{1,2,3,4,9}"),
	});
	t.insert_app(NewApp::DataStats);
	c.wait("Data & Statistics", || t.datastats_view().is_some())?;
	// The page after the full one took it.
	let kind = || {
		let doc = t.doc.borrow();
		let id = PaneId {
			problem: 0,
			page: 1,
			pane: 0,
		};
		match doc.pane(id).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => d.kind(),
			_ => None,
		}
	};
	let v = t.datastats_view().ok_or("no view")?;
	v.x_caption.emit_clicked();
	c.wait("the variables", || v.picking())?;
	v.choose("nums");
	c.wait("a dot plot", || kind() == Some(PlotKind::Dot))?;
	let first = find("1:Plot Type")?;
	first.set_expanded(false);
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.datastats-menu", Some(&"box-plot".to_variant()))
		.map_err(|e| e.to_string())?;
	c.wait("the other menu", || find("1:Plot Type").is_ok_and(|e| e != first))?;
	check(!find("1:Plot Type")?.is_expanded(), || {
		"a closed group is open again".into()
	})?;
	// The keyboard goes back to the page after an item, and with Escape.
	focus_main(c)?;
	t.focus_page();
	c.h.xdotool(&["key", "F6"])?;
	c.wait("the keyboard in the tools", in_tools)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Plot Type open", || find("1:Plot Type").is_ok_and(|e| e.is_expanded()))?;
	c.h.shot("window-tools-keys.png")?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("a histogram", || kind() == Some(PlotKind::Histogram))?;
	c.wait("the page has the keyboard", on_page)?;
	c.h.xdotool(&["key", "F6"])?;
	c.wait("the tools again", in_tools)?;
	// Other items come while the keyboard is on a group: it stays on that group.
	c.h.xdotool(&["key", "Down"])?;
	let on = || GtkWindowExt::focus(&w.win).map(|f| (f.widget_name(), f));
	c.h.pump(200);
	let (name, old) = on().ok_or("no focus")?;
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.datastats-menu", Some(&"box-plot".to_variant()))
		.map_err(|e| e.to_string())?;
	c.wait("the items of a box plot", || on().is_some_and(|(_, f)| f != old))?;
	check(in_tools() && on().is_some_and(|(n, _)| n == name), || {
		format!("the keyboard went from {name} to {:?}", on())
	})?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the page again", on_page)?;
	// The Page Sorter names a Geometry page.
	t.insert_app(NewApp::Geometry);
	w.show_toolbox("sorter");
	c.wait("Geometry in the sorter", || {
		texts(w.sorter.upcast_ref()).iter().any(|l| l.contains("Geometry"))
	})?;
	w.show_toolbox("explorer");
	Ok(())
}

/// The words in quotes in `text` that name a symbolic icon.
fn icon_names(text: &str) -> impl Iterator<Item = &str> {
	text.split('"').filter(|s| {
		s.ends_with("-symbolic")
			&& s.bytes()
				.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
	})
}

/// Every icon the program names draws on a desktop whose icon theme has none of them: it is in the program's own
/// resources or in GTK's.
fn window_icons(_: &Ctx) -> Result<(), String> {
	fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
		for p in files_in(dir) {
			if p.is_dir() {
				sources(&p, out);
			} else if p.extension().is_some_and(|e| e == "rs") {
				out.push(p);
			}
		}
	}
	let bare = gtk::IconTheme::new();
	bare.set_theme_name(Some("no-such-theme"));
	bare.set_search_path(&[]);
	bare.add_resource_path("/com/mattfor/NspireDesktop/icons");
	let mut files = Vec::new();
	sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
	let mut seen = 0;
	for f in &files {
		let text = std::fs::read_to_string(f).map_err(|e| e.to_string())?;
		for name in icon_names(&text) {
			seen += 1;
			check(bare.has_icon(name), || {
				format!("{} names {name}, which only an icon theme has", f.display())
			})?;
		}
	}
	check(seen > 40, || format!("found only {seen} icon names"))
}

/// The window works on half of a 1366-pixel screen and on a 1024 x 768 one, with each application and each tab of
/// the Documents Toolbox: nothing makes it wider, and what the bars leave out is what the menus have.
fn window_half_screen(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let before = (w.win.default_width(), w.win.default_height());
	let open = w.document_titles().len();
	let t = w.new_document();
	let mut wrong = Vec::new();
	let apps = [
		("calculator", NewApp::Calculator),
		("graphs", NewApp::Graphs),
		("geometry", NewApp::Geometry),
		("lists", NewApp::Lists),
		("data", NewApp::DataStats),
		("notes", NewApp::Notes),
		(
			"python",
			NewApp::PythonEditor {
				name: "narrow.py".into(),
				source: "print(1)\n".into(),
			},
		),
	];
	for (name, app) in apps {
		t.insert_app(app);
		for (width, height) in [(1024, 700), (683, 700)] {
			w.win.set_default_size(width, height);
			for toolbox in ["tools", "sorter", "keypad", "utilities", "explorer"] {
				w.show_toolbox(toolbox);
				c.h.pump(250);
				let (min, ..) = w.win.measure(gtk::Orientation::Horizontal, -1);
				if w.win.width() > width {
					wrong.push(format!("{name}, {toolbox}: {} px wide, needs {min}", w.win.width()));
				}
				let cut = shown_scroll(w.win.upcast_ref()).filter(|a| a.upper() > a.page_size() + 0.5);
				if let Some(a) = cut {
					wrong.push(format!(
						"{name}, {toolbox} at {width}: shows {} of {} px",
						a.page_size(),
						a.upper()
					));
				}
				if name == "calculator" || toolbox == "tools" {
					c.h.shot(&format!("window-{width}-{name}-{toolbox}.png"))?;
				}
			}
		}
	}
	w.show_toolbox("explorer");
	w.win.set_default_size(before.0, before.1);
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	check(wrong.is_empty(), || wrong.join("\n"))
}

/// The sideways scrolling of the Documents Toolbox tab shown, when it can scroll.
fn shown_scroll(w: &gtk::Widget) -> Option<gtk::Adjustment> {
	let stack = find_named(w, "toolbox").and_downcast::<gtk::Stack>()?;
	let page = stack.visible_child().and_downcast::<gtk::ScrolledWindow>()?;
	Some(page.hadjustment())
}

/// Ctrl+Page Up and Ctrl+Page Down stay in the document at its first and its last page.
fn window_page_keys(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	super::close_documents(c, &[]);
	let tabs: Vec<DocTab> = (0..3).map(|_| w.new_document()).collect();
	let t = &tabs[1];
	w.show_tab(t);
	t.insert_app(NewApp::Graphs);
	for app in [NewApp::Graphs, NewApp::Calculator, NewApp::Lists] {
		let name = format!("{app:?}");
		w.activate("insert-page");
		c.wait("an empty page", || t.pane_count() == 0)?;
		t.insert_app(app);
		c.h.pump(300);
		super::focus_main(c)?;
		let last = t.page();
		check(last.page > 0, || format!("{name}: page {last:?}"))?;
		for (key, want) in [
			("Page_Down", last.page),
			("Page_Down", last.page),
			("Page_Up", last.page - 1),
			("Page_Down", last.page),
		] {
			t.focus_page();
			c.h.xdotool(&["key", &format!("ctrl+{key}")])?;
			c.h.pump(200);
			let shown = w.current_tab().map(|t| t.tab_label.label().to_string());
			check(
				w.current_tab().is_some_and(|c| c.root == t.root) && t.page().page == want,
				|| format!("{name}, {key}: page {:?} of {shown:?}, not {want}", t.page()),
			)?;
		}
	}
	t.go_to(PageId { problem: 0, page: 0 });
	t.focus_page();
	c.h.xdotool(&["key", "ctrl+Page_Up"])?;
	c.h.pump(200);
	check(w.current_tab().is_some_and(|c| c.root == t.root), || {
		"Page_Up on the first page left the document".into()
	})?;
	super::close_documents(c, &[]);
	Ok(())
}

/// A right click on a document tab puts it in front and opens TI's menu: Close; Close Others and Close All with
/// more documents; Next and Previous where there is one.
fn window_tab_menu(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	super::close_documents(c, &[]);
	let tabs: Vec<DocTab> = (0..3).map(|_| w.new_document()).collect();
	c.h.pump(300);
	let name = |i: usize| tabs[i].tab_label.label().to_string();
	let menu = |i: usize| {
		tabs[i]
			.tab_label
			.parent()
			.and_then(|p| find_type(&p, "GtkPopoverMenu"))
			.filter(gtk::Widget::is_visible)
	};
	let pick = |i: usize, item: Option<&str>| -> Result<Vec<String>, String> {
		let l = &tabs[i].tab_label;
		let at = l
			.compute_point(&w.win, &gtk::graphene::Point::new(4.0, l.height() as f32 / 2.0))
			.ok_or("tab position")?;
		let (x, y) = (at.x().round().to_string(), at.y().round().to_string());
		c.h.xdotool(&["mousemove", &x, &y, "click", "3"])?;
		c.wait("the tab's menu", || menu(i).is_some_and(|m| !texts(&m).is_empty()))?;
		let m = menu(i).ok_or("no menu")?;
		let shown = texts(&m).into_iter().filter(|s| s != "Ctrl+W").collect();
		if let Some(item) = item {
			let b = find_label(&m, item)
				.and_then(|l| l.ancestor(glib::Type::from_name("GtkModelButton")?))
				.ok_or_else(|| format!("no {item}"))?;
			check(b.activate(), || format!("{item} does not activate"))?;
		} else {
			c.h.shot("window-tab-menu.png")?;
			m.downcast::<gtk::Popover>().map_err(|_| "no popover")?.popdown();
		}
		c.h.pump(300);
		Ok(shown)
	};
	let titled = |i: usize| w.current_tab().is_some_and(|t| t.tab_label.label() == name(i));
	let first = pick(0, Some("Next"))?;
	check(first == ["Close", "Close Others", "Close All", "Next"], || {
		format!("first tab: {first:?}")
	})?;
	check(titled(1), || "Next did not go to the second document".into())?;
	let middle = pick(1, None)?;
	check(
		middle == ["Close", "Close Others", "Close All", "Next", "Previous"],
		|| format!("middle tab: {middle:?}"),
	)?;
	let last = pick(2, Some("Previous"))?;
	check(last == ["Close", "Close Others", "Close All", "Previous"], || {
		format!("last tab: {last:?}")
	})?;
	check(titled(1), || "Previous did not go to the second document".into())?;
	pick(1, Some("Close Others"))?;
	c.wait("the others closed", || w.document_titles() == [name(1)])?;
	let only = pick(1, Some("Close"))?;
	check(only == ["Close"], || format!("only tab: {only:?}"))?;
	c.wait("all closed", || w.document_titles().is_empty())
}

/// The Page Sorter keeps the row of every page that stays as it was: when a page before it comes, goes or moves,
/// when another page changes, and when Undo brings the old order back. Two pages alike have a row each.
fn window_sorter_rows(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	close_documents(c, &[]);
	let mut doc = Document::new(NewApp::Notes);
	let page = |page| PageId { problem: 0, page };
	let note = |at: usize| PaneId {
		problem: 0,
		page: at,
		pane: 0,
	};
	for (at, text) in ["one", "two", "two", "four"].into_iter().enumerate() {
		if at > 0 {
			doc.apply(Edit::AddPage {
				at: page(at),
				app: Some(NewApp::Notes),
			})
			.map_err(|e| e.to_string())?;
		}
		doc.apply(Edit::Notes {
			pane: note(at),
			edit: NotesEdit::SetText(text.into()),
		})
		.map_err(|e| e.to_string())?;
	}
	let path = c.docs.join("sorter-rows.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == 1)?;
	let t = w.current_tab().ok_or("tab")?;
	w.show_toolbox("sorter");
	c.wait("rows", || find_named(w.sorter.upcast_ref(), "page:0:3").is_some())?;
	// Each page row from the top: its widget and the text of its thumbnail.
	let rows = || -> Vec<(gtk::Widget, String)> {
		(0..t.doc.borrow().problem(0).map_or(0, |p| p.page_count()))
			.filter_map(|i| find_named(w.sorter.upcast_ref(), &format!("page:0:{i}")))
			.map(|r| {
				let text = texts(&r).join(" ");
				(r, text)
			})
			.collect()
	};
	let order = || {
		let mut at = 0;
		std::iter::from_fn(|| {
			at += 1;
			w.sorter.row_at_index(at - 1).map(|r| r.widget_name().to_string())
		})
		.collect::<Vec<_>>()
	};
	// The pictures come after the rows.
	c.wait("four pictures", || rows().last().is_some_and(|r| r.1.contains("four")))?;
	let start = rows();
	check(
		start.len() == 4 && start[1].1.contains("two") && start[2].1.contains("two") && start[1].0 != start[2].0,
		|| format!("rows at the start: {start:?}"),
	)?;
	// A new second page: the rows after it move down and take new numbers.
	t.apply(Edit::AddPage {
		at: page(1),
		app: Some(NewApp::Calculator),
	});
	c.h.pump(200);
	let more = rows();
	check(
		more.len() == 5 && more[2].0 == start[1].0 && more[3].0 == start[2].0 && more[4].0 == start[3].0,
		|| format!("after a new page: {more:?}"),
	)?;
	check(more[4].1.starts_with("1.5  Notes"), || more[4].1.clone())?;
	check(
		order() == ["problem:0", "page:0:0", "page:0:1", "page:0:2", "page:0:3", "page:0:4"],
		|| format!("{:?}", order()),
	)?;
	w.activate("undo");
	c.h.pump(200);
	let back = rows();
	check(
		back.len() == 4 && back[1..].iter().zip(&start[1..]).all(|(a, b)| a.0 == b.0),
		|| format!("after Undo: {back:?}"),
	)?;
	// The last page moves up and shows; the two between keep their rows, in their new places.
	t.move_page(page(3), page(1));
	c.h.pump(200);
	let moved = rows();
	check(
		moved.len() == 4 && moved[2].0 == start[1].0 && moved[3].0 == start[2].0 && order().len() == 5,
		|| format!("after a move: {moved:?}"),
	)?;
	w.activate("undo");
	c.h.pump(200);
	// A page that is not shown changes: its row alone is new.
	let before = rows();
	let shown = t.page().page;
	let other = if shown == 3 { 0 } else { 3 };
	t.apply(Edit::Notes {
		pane: note(other),
		edit: NotesEdit::SetText("changed".into()),
	});
	c.h.pump(200);
	let after = rows();
	check(after[other].1.contains("changed"), || format!("{:?}", after[other]))?;
	for i in (0..4).filter(|i| *i != other) {
		check(before[i].0 == after[i].0, || {
			format!("the row of page 1.{} was made again", i + 1)
		})?;
	}
	w.show_toolbox("explorer");
	drop(t);
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().is_empty())?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}

/// Document Settings: Restore asks and fills in the factory values; Make Default asks, stores the settings in this
/// document and gives them to every new one.
fn window_default_settings(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	close_documents(c, &[]);
	let t = w.new_document();
	let open = || -> Result<(gtk::Window, gtk::DropDown), String> {
		w.activate("document-settings");
		let (d, _) = c.h.dialog("Document Settings", 10)?;
		let angle = find_named(d.upcast_ref(), "angf").and_downcast::<gtk::DropDown>();
		Ok((d, angle.ok_or("no Angle")?))
	};
	let press = |d: &gtk::Window, label: &str| -> Result<(), String> {
		find_button(d.upcast_ref(), label)
			.ok_or(format!("no {label}"))?
			.emit_clicked();
		Ok(())
	};
	let (d, angle) = open()?;
	c.h.shot("window-document-settings.png")?;
	angle.set_selected(1);
	press(&d, "Restore")?;
	c.h.answer("Restore Defaults", "Cancel")?;
	check(angle.selected() == 1, || "Cancel restored the settings".into())?;
	press(&d, "Restore")?;
	c.h.answer("Restore Defaults", "OK")?;
	c.wait("factory values", || angle.selected() == 0)?;
	angle.set_selected(2);
	press(&d, "Make Default")?;
	c.h.answer("Apply and Save as Default", "Cancel")?;
	check(
		d.is_visible() && t.doc.borrow().setting("angf").as_deref() != Some("3"),
		|| "Cancel stored the settings".into(),
	)?;
	press(&d, "Make Default")?;
	c.h.answer("Apply and Save as Default", "OK")?;
	c.wait("stored in this document", || {
		t.doc.borrow().setting("angf").as_deref() == Some("3")
	})?;
	drop((d, angle));
	let new = w.new_document();
	check(new.doc.borrow().setting("angf").as_deref() == Some("3"), || {
		"a new document has other settings".into()
	})?;
	check(!w.action_enabled("undo"), || {
		"a new document has a change to undo".into()
	})?;
	// Factory values again, for the other cases.
	let (d, angle) = open()?;
	angle.set_selected(0);
	press(&d, "Make Default")?;
	c.h.answer("Apply and Save as Default", "OK")?;
	c.wait("closed", || c.h.window("Document Settings").is_none())?;
	drop((d, angle));
	let last = w.new_document();
	check(last.doc.borrow().setting("angf").as_deref() != Some("3"), || {
		"factory values are not the default again".into()
	})?;
	drop((t, new, last));
	close_documents(c, &[]);
	Ok(())
}

/// The Page Sorter draws graph and data pages that were never shown, only those in sight, without a change to the
/// document; it follows the page shown.
fn window_sorter_pictures(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	close_documents(c, &[]);
	let mut doc = Document::new(NewApp::Notes);
	let page = |page| PageId { problem: 0, page };
	for at in 1..13 {
		let app = if at % 2 == 1 { NewApp::Graphs } else { NewApp::DataStats };
		doc.apply(Edit::AddPage {
			at: page(at),
			app: Some(app),
		})
		.map_err(|e| e.to_string())?;
	}
	let expr = nspire_math::parse("x^2-3").map_err(|e| format!("{e:?}"))?;
	doc.apply(Edit::Graphs {
		pane: PaneId {
			problem: 0,
			page: 1,
			pane: 0,
		},
		edit: GraphsEdit::SetFunction {
			name: "f1".into(),
			expr,
		},
	})
	.map_err(|e| e.to_string())?;
	let path = c.docs.join("sorter-pictures.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.show_toolbox("sorter");
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == 1)?;
	let t = w.current_tab().ok_or("tab")?;
	let row = |at: usize| find_named(w.sorter.upcast_ref(), &format!("page:0:{at}"));
	// A page's own view holds a drawing; the plain rendering is text.
	let drawn = |at: usize| row(at).is_some_and(|r| find_type(&r, "GtkDrawingArea").is_some());
	c.wait("the graph in the sorter", || drawn(1) && drawn(2))?;
	c.h.pump(500);
	c.h.shot("window-sorter-pictures.png")?;
	check(!drawn(11), || "a page out of sight is drawn".into())?;
	check(!t.dirty() && !w.action_enabled("undo"), || {
		"drawing changed the document".into()
	})?;
	// The page shown comes into sight, and its neighbours are drawn.
	t.go_to(page(12));
	let in_sight = || -> Option<bool> {
		let (r, a) = (row(12)?, w.sorter.adjustment()?);
		let b = r.compute_bounds(&w.sorter)?;
		Some(f64::from(b.y()) >= a.value() - 1.0 && f64::from(b.y() + b.height()) <= a.value() + a.page_size() + 1.0)
	};
	c.wait("page 1.13 in sight", || in_sight() == Some(true))?;
	c.wait("page 1.12 drawn", || drawn(11))?;
	check(!t.dirty(), || "going to a page changed the document".into())?;
	w.show_toolbox("explorer");
	drop(t);
	close_documents(c, &[]);
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}

/// The keyboard starts in the file list, goes back to the page after a menu, and to the list after the last
/// document; the toolbox buttons stay in place when a tab makes the sidebar wider.
fn window_keyboard_home(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	close_documents(c, &[]);
	let focus = || GtkWindowExt::focus(&w.win);
	let bar = find_type(w.win.upcast_ref(), "GtkPopoverMenuBar").ok_or("menu bar")?;
	w.new_document();
	let t = w.current_tab().ok_or("tab")?;
	t.insert_app(NewApp::Calculator);
	c.wait("the entry line has the keyboard", || {
		focus().is_some_and(|f| f.is_ancestor(&t.root))
	})?;
	let had = focus();
	let item = bar.first_child().ok_or("File")?;
	let menu = item
		.first_child()
		.and_then(|l| l.next_sibling())
		.and_then(|p| p.downcast::<gtk::Popover>().ok())
		.ok_or("its menu")?;
	item.grab_focus();
	menu.popup();
	c.wait("the menu", || menu.is_mapped())?;
	menu.popdown();
	c.wait("the keyboard back on the page", || focus() == had)?;
	drop(t);
	w.show_toolbox("explorer");
	let last = || {
		find_named(w.win.upcast_ref(), "toolbox-tabs")
			.and_then(|b| b.last_child())
			.and_then(|b| b.compute_bounds(&w.win))
			.map(|b| b.x())
	};
	c.h.pump(300);
	let narrow = last();
	w.show_toolbox("keypad");
	c.h.pump(300);
	check(narrow.is_some() && last() == narrow, || {
		format!("Content Explorer's button moved from {narrow:?} to {:?}", last())
	})?;
	w.show_toolbox("explorer");
	close_documents(c, &[]);
	let list = w.active_pane().view.clone();
	c.wait("the file list has the keyboard", || {
		focus().is_some_and(|f| f.is_ancestor(&list))
	})
}

/// A page left right after a change to it, before the next frame, keeps a picture of itself, not an empty one.
fn window_sorter_kept_picture(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	close_documents(c, &[]);
	w.new_document();
	let t = w.current_tab().ok_or("tab")?;
	t.insert_app(NewApp::Graphs);
	w.show_toolbox("sorter");
	c.h.pump(300);
	let root: gtk::Widget = t.root.clone().upcast();
	find_type(&root, "GtkDrawingArea").ok_or("no graph")?.queue_draw();
	w.activate("insert-page");
	c.wait("page 1.2", || t.page().page == 1)?;
	c.wait("a picture of page 1.1 that is not empty", || {
		let row = find_named(w.sorter.upcast_ref(), "page:0:0");
		let zoom = row.and_then(|r| find_type(&r, "NspireZoom"));
		zoom.is_some_and(|z| drawn_colours(&z).is_ok_and(|ink| ink > 1))
	})?;
	drop(t);
	w.show_toolbox("explorer");
	close_documents(c, &[]);
	Ok(())
}

/// How many colours `w` draws.
fn drawn_colours(w: &gtk::Widget) -> Result<usize, String> {
	let snapshot = gtk::Snapshot::new();
	gtk::WidgetPaintable::new(Some(w)).snapshot(&snapshot, f64::from(w.width()), f64::from(w.height()));
	let Some(node) = snapshot.to_node() else { return Ok(0) };
	let renderer = w.native().and_then(|n| n.renderer()).ok_or("no renderer")?;
	let mut d = gtk::gdk::TextureDownloader::new(&renderer.render_texture(&node, None));
	d.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
	let (bytes, _) = d.download_bytes();
	Ok(bytes
		.as_chunks::<4>()
		.0
		.iter()
		.collect::<std::collections::HashSet<_>>()
		.len())
}

/// Group joins the next page until the page holds four applications, in TI's layouts, and stops there.
fn window_group_four(c: &Ctx) -> Result<(), String> {
	use nspire_doc::Layout;
	let w = &c.w;
	super::close_documents(c, &[]);
	let t = w.new_document();
	for _ in 0..5 {
		t.insert_app(NewApp::Notes);
	}
	t.go_to(PageId { problem: 0, page: 0 });
	for (panes, layout) in [(2, Layout::LEFT_RIGHT), (3, Layout::TALL_LEFT), (4, Layout::FOUR)] {
		check(w.action_enabled("group"), || {
			format!("Group is off before {panes} panes")
		})?;
		w.activate("group");
		c.wait("grouped", || t.pane_count() == panes)?;
		check(t.layout_info().0 == layout, || format!("{:?}", t.layout_info()))?;
	}
	c.h.shot("window-group-four.png")?;
	keep_sample(&t, "group-four")?;
	check(!w.action_enabled("group"), || "a fifth application has no place".into())
}

/// Insert ▸ Problem in a full document says how many problems a document holds.
fn window_problem_limit(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	super::close_documents(c, &[]);
	let t = w.new_document();
	while t.doc.borrow().problem_count() < 30 {
		check(t.apply(Edit::AddProblem { at: 1, app: None }), || {
			"no new problem".into()
		})?;
	}
	w.activate("insert-problem");
	let said = c.h.answer("Error", "OK")?;
	check(
		said.contains("A document holds at most 30 problems") && !said.contains("invalid edit"),
		|| said,
	)?;
	check(t.doc.borrow().problem_count() == 30, || "another problem".into())
}

/// 7 on an empty page adds a DataQuest page, which shows each of its views with the empty run.
fn window_insert_dataquest(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	super::close_documents(c, &[]);
	let t = w.new_document();
	super::focus_main(c)?;
	t.focus_page();
	c.h.xdotool(&["key", "7"])?;
	c.wait("the new page", || t.pane_count() == 1)?;
	let kind = t.doc.borrow().pane(pane(0, 0, 0)).map(|p| p.kind()).ok();
	check(kind == Some(nspire_doc::AppKind::Vernier), || format!("{kind:?}"))?;
	c.h.pump(400);
	c.h.shot("window-dataquest-meter.png")?;
	keep_sample(&t, "dataquest-new")
}
