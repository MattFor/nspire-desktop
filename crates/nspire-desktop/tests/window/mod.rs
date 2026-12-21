//! The window on any desktop: its icons, its size on small screens, and the menus of the frame.

use super::frame::find_type;
use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("window_icons", window_icons),
	("window_half_screen", window_half_screen),
	("window_tab_menu", window_tab_menu),
];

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
