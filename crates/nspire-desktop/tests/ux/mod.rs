//! What a first-time user meets: the built-in guide, the Keyboard Shortcuts window, plain messages for what is
//! missing, and an accessible name on everything that takes the keyboard focus.

use super::frame::find_type;
use super::*;
use nspire_desktop::model::setup;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("ux_help_guide", ux_help_guide),
	("ux_shortcuts", ux_shortcuts),
	("ux_udev_rule", ux_udev_rule),
	("ux_giac_notice", ux_giac_notice),
	("ux_no_usb", ux_no_usb),
	("ux_accessible_names", ux_accessible_names),
	("ux_looks", ux_looks),
	("ux_save_as", ux_save_as),
	("ux_save_as_again", ux_save_as_again),
	("ux_press_selects_row", ux_press_selects_row),
	("ux_drop_opens", ux_drop_opens),
];

/// Press `key` in the window titled `title` (a regex for xdotool).
fn key_in(c: &Ctx, title: &str, key: &str) -> Result<(), String> {
	let id = c.h.xdotool(&["search", "--name", title])?;
	let id = id.lines().next().ok_or("window id")?.to_owned();
	c.h.xdotool(&["windowfocus", "--sync", &id])?;
	c.h.pump(100);
	c.h.xdotool(&["key", key])?;
	c.h.pump(200);
	Ok(())
}

/// F1 opens the guide built into the program; a second F1 shows the same window; Escape closes it.
fn ux_help_guide(c: &Ctx) -> Result<(), String> {
	check(c.h.app.accels_for_action("win.help") == ["F1"], || {
		"F1 is not Help".into()
	})?;
	focus_main(c)?;
	c.h.xdotool(&["key", "F1"])?;
	let (win, _) = c.h.dialog("Nspire Desktop Help", 10)?;
	let shown = texts(win.upcast_ref());
	for want in ["Nspire Desktop Guide", "Connect a handheld", "Move files"] {
		check(shown.iter().any(|t| t == want), || format!("{want:?} not in {shown:?}"))?;
	}
	c.h.shot("ux-guide.png")?;
	c.w.activate("help");
	c.h.pump(200);
	let guides = gtk::Window::list_toplevels()
		.into_iter()
		.filter_map(|w| w.downcast::<gtk::Window>().ok())
		.filter(|w| w.is_visible() && w.title().as_deref() == Some("Nspire Desktop Help"))
		.count();
	check(guides == 1, || format!("{guides} guide windows"))?;
	key_in(c, "^Nspire Desktop Help$", "Escape")?;
	c.wait("Escape closes the guide", || !win.is_visible())
}

/// Open the first menu of the main window with the keyboard and return it. F10 goes to the menu bar: GTK 4.24 and
/// later focus the first title there, as GTK 3 did, and Down opens its menu; older GTK opens the menu at once.
pub(super) fn key_open_menu(c: &Ctx) -> Result<gtk::Widget, String> {
	let bar = find_type(c.w.win.upcast_ref(), "GtkPopoverMenuBar").ok_or("menu bar")?;
	let title = bar.first_child().ok_or("first menu title")?;
	let menu = find_type(&title, "GtkPopoverMenu").ok_or("first menu")?;
	let on_title = || GtkWindowExt::focus(&c.w.win).is_some_and(|f| f == title);
	c.h.xdotool(&["key", "F10"])?;
	c.wait("F10 goes to the menu bar", || menu.is_visible() || on_title())?;
	if !menu.is_visible() {
		c.h.xdotool(&["key", "Down"])?;
	}
	c.wait("the first menu opens", || menu.is_visible())?;
	Ok(menu)
}

/// Ctrl+? lists every key the application binds, named as in its menus, and the Content Explorer's own keys.
fn ux_shortcuts(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let menu = key_open_menu(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("Escape closes it", || !menu.is_visible())?;
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+question"])?;
	let (win, _) = c.h.dialog("Keyboard Shortcuts", 10)?;
	let shown = texts(win.upcast_ref());
	c.h.shot("ux-shortcuts.png")?;
	let app = &c.h.app;
	for action in app.list_action_descriptions() {
		for accel in app.accels_for_action(&action) {
			let (key, mods) = gtk::accelerator_parse(&accel).ok_or(format!("{accel} does not parse"))?;
			let label = gtk::accelerator_get_label(key, mods).to_string();
			check(shown.iter().any(|t| t.split(", ").any(|k| k == label)), || {
				format!("{action} ({label}) is not listed")
			})?;
		}
	}
	for (what, key) in [
		("File \u{25b8} Save Document", "Ctrl+S"),
		("Edit \u{25b8} Rename", "F2"),
		("Refresh", "F5"),
		("Python: Run, Rerun Last Program in the Shell", "Ctrl+R"),
	] {
		check(shown.iter().any(|t| t == what), || format!("{what:?} not in {shown:?}"))?;
		check(shown.iter().any(|t| t.split(", ").any(|k| k == key)), || {
			format!("{key} not listed")
		})?;
	}
	check(!shown.iter().any(|t| t.starts_with("win.")), || {
		format!("an action without a name: {shown:?}")
	})?;
	key_in(c, "^Keyboard Shortcuts$", "Escape")?;
	c.wait("Escape closes the list", || !win.is_visible())
}

/// No daemon and no access to USB devices, as in a Flatpak without `--device=all`: listing handhelds fails.
struct NoUsb;

impl Backend for NoUsb {
	fn watch(&self) -> Result<Events, ConnectError> {
		Err(ConnectError::NoDaemon)
	}

	fn list(&self) -> Result<Vec<DeviceSummary>, ConnectError> {
		Err(ConnectError::NoDevice)
	}

	fn open(&self, _: &str) -> Result<Box<dyn Calculator>, ConnectError> {
		Err(ConnectError::NoDevice)
	}

	fn poll_interval(&self) -> Duration {
		Duration::from_millis(100)
	}
}

/// The visible button labelled `label` below `w`.
fn visible_button(w: &gtk::Widget, label: &str) -> Option<gtk::Button> {
	if let Some(b) = w.downcast_ref::<gtk::Button>()
		&& b.label().as_deref() == Some(label)
		&& b.is_drawable()
	{
		return Some(b.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(b) = visible_button(&ch, label) {
			return Some(b);
		}
		c = ch.next_sibling();
	}
	None
}

fn clipboard_text(c: &Ctx) -> Result<String, String> {
	let got: std::rc::Rc<RefCell<Option<String>>> = std::rc::Rc::default();
	let g = got.clone();
	let clip = c.w.win.clipboard();
	glib::spawn_future_local(async move {
		let text = clip.read_text_future().await.ok().flatten();
		*g.borrow_mut() = Some(text.map(|s| s.to_string()).unwrap_or_default());
	});
	c.wait("the clipboard", || got.borrow().is_some())?;
	Ok(got.take().unwrap_or_default())
}

/// A handheld this user may not open: the Handheld page says why, and Copy Command copies the udev commands.
fn ux_udev_rule(c: &Ctx) -> Result<(), String> {
	close_documents(c, &[]);
	let was_connected = c.w.selected_handheld().is_some();
	c.backend.detach(PORT);
	c.backend
		.attach_state("usb:1-7", &c.sim(), DeviceState::PermissionDenied);
	let shown = || texts(c.w.win.upcast_ref());
	c.wait("the udev text", || {
		shown().iter().any(|t| t == "The handheld cannot be used")
	})?;
	// The page's own button: without Giac the notice under the toolbar has a Copy Command too.
	let page = find_label(c.w.win.upcast_ref(), "The handheld cannot be used")
		.and_then(|l| l.parent())
		.ok_or("no Handheld page")?;
	let copy = visible_button(&page, "Copy Command").ok_or("no Copy Command")?;
	c.h.shot("ux-udev-rule.png")?;
	copy.emit_clicked();
	let copied = clipboard_text(c)?;
	check(
		copied.contains("/etc/udev/rules.d/70-ti-nspire.rules") && copied.contains("udevadm control --reload-rules"),
		|| format!("copied {copied:?}"),
	)?;
	check(!copied.contains("No permission"), || {
		"copied the explanation too".into()
	})?;
	c.backend.detach("usb:1-7");
	c.wait("the handheld gone", || {
		!shown().iter().any(|t| t == "The handheld cannot be used")
	})?;
	if was_connected {
		c.connect()?;
	}
	Ok(())
}

/// Without Giac a note under the toolbar names the command that installs it here, and Copy Command copies it.
fn ux_giac_notice(c: &Ctx) -> Result<(), String> {
	c.w.giac_notice();
	let text = c.w.notice_text().ok_or("no notice")?;
	check(text.starts_with(setup::NO_GIAC), || text.clone())?;
	c.h.shot("ux-giac-notice.png")?;
	match setup::giac_command_here() {
		Some(cmd) => {
			visible_button(c.w.win.upcast_ref(), "Copy Command")
				.ok_or("no Copy Command")?
				.emit_clicked();
			let copied = clipboard_text(c)?;
			check(copied == cmd, || format!("copied {copied:?}, not {cmd:?}"))?;
		}
		None => check(text.contains("program giac"), || text.clone())?,
	}
	let notice = visible_button(c.w.win.upcast_ref(), "Close").ok_or("no Close")?;
	notice.emit_clicked();
	c.wait("Close hides the notice", || c.w.notice_text().is_none())
}

/// No daemon and no USB access: both the pane and the Handheld page say so, and the page names the fix.
fn ux_no_usb(c: &Ctx) -> Result<(), String> {
	let w = nspire_desktop::ui::new_window(&c.h.app, Arc::new(NoUsb));
	w.present();
	c.wait("the connectivity text", || {
		w.handheld
			.empty_text()
			.is_some_and(|t| t.starts_with(errors::NO_CONNECTIVITY))
	})?;
	let shown = texts(w.win.upcast_ref());
	check(shown.iter().any(|t| t.contains(setup::FLATPAK_USB)), || {
		format!("{shown:?}")
	})?;
	check(visible_button(w.win.upcast_ref(), "Copy Command").is_some(), || {
		"no Copy Command".into()
	})?;
	c.h.shot("ux-no-usb.png")?;
	w.win.close();
	c.wait("the second window closed", || !w.win.is_visible())
}

/// Roles that hold other widgets and pass the focus on, or that a screen reader reads by their text.
const NO_NAME_NEEDED: &[gtk::AccessibleRole] = &[
	gtk::AccessibleRole::Generic,
	gtk::AccessibleRole::Group,
	gtk::AccessibleRole::None,
	gtk::AccessibleRole::Presentation,
	gtk::AccessibleRole::Window,
	gtk::AccessibleRole::Dialog,
	gtk::AccessibleRole::Application,
	gtk::AccessibleRole::Separator,
	gtk::AccessibleRole::Label,
	gtk::AccessibleRole::Heading,
];

/// Roles whose name is the text they hold.
const NAMED_BY_CONTENT: &[gtk::AccessibleRole] = &[
	gtk::AccessibleRole::Button,
	gtk::AccessibleRole::ToggleButton,
	gtk::AccessibleRole::Checkbox,
	gtk::AccessibleRole::Radio,
	gtk::AccessibleRole::Link,
	gtk::AccessibleRole::MenuItem,
	gtk::AccessibleRole::MenuItemCheckbox,
	gtk::AccessibleRole::MenuItemRadio,
	gtk::AccessibleRole::Tab,
	gtk::AccessibleRole::Row,
	gtk::AccessibleRole::Cell,
	gtk::AccessibleRole::GridCell,
	gtk::AccessibleRole::ListItem,
	gtk::AccessibleRole::TreeItem,
	gtk::AccessibleRole::ColumnHeader,
	gtk::AccessibleRole::RowHeader,
	gtk::AccessibleRole::Switch,
];

fn has_text(w: &gtk::Widget) -> bool {
	let own = if let Some(l) = w.downcast_ref::<gtk::Label>() {
		!l.label().trim().is_empty()
	} else if let Some(b) = w.downcast_ref::<gtk::Button>() {
		b.label().is_some_and(|l| !l.trim().is_empty())
	} else if let Some(i) = w.downcast_ref::<gtk::Inscription>() {
		i.text().is_some_and(|t| !t.trim().is_empty())
	} else {
		false
	};
	own || {
		let mut c = w.first_child();
		let mut found = false;
		while let Some(ch) = c {
			if ch.is_visible() && has_text(&ch) {
				found = true;
				break;
			}
			c = ch.next_sibling();
		}
		found
	}
}

/// What a screen reader can call `w`: its label, the widget that labels it, its tooltip (GTK 4.14 and newer
/// read it when nothing else names a widget) or, for buttons, rows and cells, the text inside.
fn named(w: &gtk::Widget) -> bool {
	gtk::test_accessible_has_property(w, gtk::AccessibleProperty::Label)
		|| gtk::test_accessible_has_relation(w, gtk::AccessibleRelation::LabelledBy)
		|| w.tooltip_text().is_some_and(|t| !t.trim().is_empty())
		|| (NAMED_BY_CONTENT.contains(&w.accessible_role()) && has_text(w))
		// GtkMenuButton names its inner button after itself.
		|| w.parent().is_some_and(|p| p.is::<gtk::MenuButton>() && named(&p))
}

fn describe(w: &gtk::Widget) -> String {
	let mut path = Vec::new();
	let mut p = w.parent();
	while let Some(x) = p {
		if path.len() == 4 {
			break;
		}
		path.push(x.type_().name().to_owned());
		p = x.parent();
	}
	let text = w.downcast_ref::<gtk::TextView>().map(|t| {
		let b = t.buffer();
		b.text(&b.start_iter(), &b.end_iter(), false)
			.chars()
			.take(40)
			.collect::<String>()
	});
	format!(
		"{} {text:?} ({:?}, {:?}) in {}",
		w.type_().name(),
		w.accessible_role(),
		w.css_classes(),
		path.join(" < ")
	)
}

fn expanders(w: &gtk::Widget, out: &mut Vec<gtk::Expander>) {
	if let Some(e) = w.downcast_ref::<gtk::Expander>() {
		out.push(e.clone());
	}
	let mut ch = w.first_child();
	while let Some(c) = ch {
		expanders(&c, out);
		ch = c.next_sibling();
	}
}

/// Every widget below `a` in the accessibility tree that takes the keyboard focus and has no name.
fn unnamed(a: &gtk::Accessible, out: &mut Vec<String>) {
	if let Some(w) = a.downcast_ref::<gtk::Widget>() {
		if !w.is_drawable() {
			return;
		}
		// A widget whose parent cannot take the focus cannot take it either.
		let ancestors_allow = std::iter::successors(Some(w.clone()), gtk::Widget::parent).all(|x| x.can_focus());
		let takes_focus = w.is_focusable() && ancestors_allow && w.is_sensitive();
		if takes_focus && !NO_NAME_NEEDED.contains(&w.accessible_role()) && !named(w) {
			out.push(describe(w));
		}
	}
	let mut child = a.first_accessible_child();
	while let Some(ch) = child {
		unnamed(&ch, out);
		child = ch.next_accessible_sibling();
	}
}

/// Every control that takes the keyboard focus has a name a screen reader can say: each Documents Toolbox tab,
/// each application page with its Document Tools, and the main dialogs.
fn ux_accessible_names(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let mut missing: Vec<String> = Vec::new();
	let mut look = |place: &str, win: &gtk::Widget| {
		let mut out = Vec::new();
		unnamed(win.upcast_ref(), &mut out);
		missing.extend(out.into_iter().map(|d| format!("{place}: {d}")));
	};
	close_documents(c, &[]);
	if w.selected_handheld().is_none() {
		c.connect()?;
	}
	for tab in ["explorer", "tools", "sorter", "keypad", "utilities"] {
		w.show_toolbox(tab);
		c.h.pump(200);
		look(tab, w.win.upcast_ref());
	}
	let t = w.new_document();
	let apps = [
		("calculator", NewApp::Calculator),
		("graphs", NewApp::Graphs),
		("geometry", NewApp::Geometry),
		("lists", NewApp::Lists),
		("data & statistics", NewApp::DataStats),
		("notes", NewApp::Notes),
		(
			"program editor",
			NewApp::Program {
				name: "prog".into(),
				kind: nspire_math::BlockKind::Prgm,
			},
		),
		(
			"python editor",
			NewApp::PythonEditor {
				name: "names.py".into(),
				source: "print(1)\n".into(),
			},
		),
		("python shell", NewApp::PythonShell),
	];
	for (name, app) in apps {
		t.insert_app(app);
		c.h.pump(400);
		w.show_toolbox("tools");
		c.h.pump(200);
		look(name, w.win.upcast_ref());
		w.show_toolbox("keypad");
		c.h.pump(100);
		look(&format!("{name}, keypad"), w.win.upcast_ref());
	}
	// The panes that fill once a document is open, and every section of Utilities opened.
	w.show_toolbox("sorter");
	c.h.pump(200);
	look("sorter, document open", w.win.upcast_ref());
	w.show_toolbox("utilities");
	c.h.pump(200);
	let mut sections = Vec::new();
	expanders(w.win.upcast_ref(), &mut sections);
	sections.retain(gtk::Expander::is_mapped);
	check(!sections.is_empty(), || "Utilities shows no section".into())?;
	for e in &sections {
		e.set_expanded(true);
		c.h.pump(400);
		let title = e.label().unwrap_or_default();
		look(&format!("utilities, {title}"), w.win.upcast_ref());
	}
	sections[0].set_expanded(true);
	c.h.pump(200);
	for (action, title) in [
		("preferences", "Preferences"),
		("document-settings", "Document Settings"),
		("keypad-options", "Keypad Options"),
		("handheld-info", "Handheld Information"),
		("shortcuts", "Keyboard Shortcuts"),
		("help", "Nspire Desktop Help"),
	] {
		w.activate(action);
		let (d, _) = c.h.dialog(title, 10)?;
		c.h.pump(200);
		look(title, d.upcast_ref());
		d.close();
		c.h.pump(100);
	}
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	check(missing.is_empty(), || {
		format!(
			"{} focusable controls without a name:\n{}",
			missing.len(),
			missing.join("\n")
		)
	})
}

/// Set an enum setting that newer GTK versions have, by its nick. `false` when this GTK lacks it.
fn set_enum_setting(s: &gtk::Settings, name: &str, nick: &str) -> bool {
	let Some(p) = s.find_property(name) else {
		return false;
	};
	match glib::EnumClass::with_type(p.value_type()).and_then(|e| e.to_value_by_nick(nick)) {
		Some(v) => {
			s.set_property_from_value(name, &v);
			true
		}
		None => false,
	}
}

/// With a document open, the window fits a 1366 x 768 screen in the default look, at 150 % text size, with
/// high contrast and in the dark look. Screenshots of each go to the shots folder.
fn ux_looks(c: &Ctx) -> Result<(), String> {
	let s = gtk::Settings::default().ok_or("no GTK settings")?;
	close_documents(c, &[]);
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	t.insert_app(NewApp::Lists);
	c.w.show_toolbox("keypad");
	c.h.pump(400);
	let mut problems = Vec::new();
	let mut fits = |look: &str| {
		c.h.pump(400);
		let (min_w, ..) = c.w.win.measure(gtk::Orientation::Horizontal, -1);
		let (min_h, ..) = c.w.win.measure(gtk::Orientation::Vertical, -1);
		// Tiled at half of a 1920-pixel screen, or 1920 x 1080 at 200 %: 960 wide. A 768-pixel screen keeps about
		// 700 for a window under a panel and a title bar.
		let width = if look == "large text" { 1366 } else { 900 };
		if min_w > width || min_h > 700 {
			problems.push(format!(
				"{look}: the window needs {min_w} x {min_h}; widest: {}",
				widest(c.w.win.upcast_ref())
			));
		}
		if let Err(e) = c.h.shot(&format!("ux-look-{}.png", look.replace(' ', "-"))) {
			problems.push(e);
		}
	};
	fits("default");
	let dpi = s.gtk_xft_dpi();
	s.set_gtk_xft_dpi(96 * 1024 * 3 / 2);
	fits("large text");
	s.set_gtk_xft_dpi(dpi);
	if set_enum_setting(&s, "gtk-interface-contrast", "more") {
		fits("high contrast");
		set_enum_setting(&s, "gtk-interface-contrast", "no-preference");
	}
	let dark = s.is_gtk_application_prefer_dark_theme();
	s.set_gtk_application_prefer_dark_theme(true);
	fits("dark");
	s.set_gtk_application_prefer_dark_theme(dark);
	c.w.show_toolbox("tools");
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	check(problems.is_empty(), || problems.join("\n"))
}

/// Save As puts the new name everywhere: the Computer pane lists the new file at once, and the page header above
/// the page shows the new name.
fn ux_save_as(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	close_documents(c, &[]);
	c.go(&w.computer, Location::Folder(Place::Computer(c.docs.clone())))?;
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.h.pump(200);
	let path = c.docs.join("ux-saved-as.tns");
	w.save_tab_to(&t, &path)?;
	let listed = c.h.wait("the Computer pane lists the new file", 5, || {
		w.computer.rows().iter().any(|r| r.entry.name == "ux-saved-as.tns")
	});
	let header = texts(t.root.upcast_ref()).iter().any(|s| s == "ux-saved-as");
	w.activate("close-document");
	c.h.pump(300);
	let _ = std::fs::remove_file(&path);
	c.go(&w.computer, Location::Folder(Place::Computer(c.docs.clone())))?;
	listed?;
	check(header, || "the page header still shows the old name".into())
}

/// A folder that takes no file: after the message Save As is back with the typed name.
fn ux_save_as_again(c: &Ctx) -> Result<(), String> {
	use std::os::unix::fs::PermissionsExt;
	let w = &c.w;
	// GTK's own dialog has other entries and no title: the one with the name of a document.
	fn name_entry(w: &gtk::Widget) -> Option<gtk::Entry> {
		let named = w.downcast_ref::<gtk::Entry>().filter(|e| e.text().ends_with(".tns"));
		let children = std::iter::successors(w.first_child(), gtk::Widget::next_sibling);
		named
			.cloned()
			.or_else(|| children.into_iter().find_map(|c| name_entry(&c)))
	}
	let chooser = || -> Result<(gtk::Widget, gtk::Entry), String> {
		let find = || {
			let mut all = gtk::Window::list_toplevels()
				.into_iter()
				.filter(gtk::Widget::is_visible);
			all.find_map(|d| Some((d.clone(), name_entry(&d)?)))
		};
		c.wait("the save dialog", || find().is_some())?;
		find().ok_or_else(|| "no save dialog".into())
	};
	close_documents(c, &[]);
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.h.pump(200);
	let locked = c.h.home.join("locked");
	std::fs::create_dir_all(&locked).map_err(|e| e.to_string())?;
	let lock = |mode| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode));
	lock(0o555).map_err(|e| e.to_string())?;
	w.activate("save-as");
	let (dlg, name) = chooser()?;
	name.set_text(&locked.join("typed.tns").to_string_lossy());
	c.h.pump(300);
	find_button(&dlg, "Save").ok_or("no Save")?.emit_clicked();
	drop((name, dlg));
	let told = c.h.answer("Error", "OK")?;
	let (dlg, name) = chooser()?;
	let kept = c.wait("the typed name", || name.text() == "typed.tns");
	let text = name.text();
	c.h.shot("ux-save-as-again.png")?;
	lock(0o755).map_err(|e| e.to_string())?;
	c.h.pump(300);
	find_button(&dlg, "Save").ok_or("no Save")?.emit_clicked();
	drop((name, dlg));
	let saved = c.wait("saved there", || locked.join("typed.tns").is_file());
	w.activate("close-document");
	c.h.pump(300);
	kept.map_err(|e| format!("{e}: {text:?} after {told:?}"))?;
	saved
}

/// A drag that starts on a row that is not selected carries that row: the press selects it before the drag
/// begins.
fn ux_press_selects_row(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	w.show_toolbox("explorer");
	c.go(&w.computer, Location::Folder(Place::Computer(c.docs.clone())))?;
	c.h.pump(300);
	let names: Vec<String> = w.computer.rows().iter().map(|r| r.entry.name.clone()).collect();
	let (first, other) = match names.as_slice() {
		[a, b, ..] => (a.clone(), b.clone()),
		_ => return Err(format!("two rows needed, the folder shows {names:?}")),
	};
	w.computer.select_names(&[&first]);
	c.h.pump(200);
	let mut labels = Vec::new();
	collect_labels(w.computer.view.upcast_ref(), &other, &mut labels);
	let cell = labels.first().ok_or_else(|| format!("no cell shows {other}"))?;
	let mid = gtk::graphene::Point::new(cell.width() as f32 / 2.0, cell.height() as f32 / 2.0);
	let pt = cell.compute_point(&w.win, &mid).ok_or("cell position")?;
	c.h.xdotool(&["mousemove", &(pt.x() as i32).to_string(), &(pt.y() as i32).to_string()])?;
	c.h.pump(150);
	c.h.xdotool(&["mousedown", "1"])?;
	c.h.pump(200);
	let held: Vec<String> = w.computer.selected().iter().map(|r| r.entry.name.clone()).collect();
	c.h.xdotool(&["mouseup", "1"])?;
	c.h.pump(200);
	check(held == [other.clone()], || {
		format!("with the button still down on {other}, the selection is {held:?}")
	})
}

/// The chain of widgets that sets a minimum width: at each level the child that needs the most.
fn widest(w: &gtk::Widget) -> String {
	let mut out = Vec::new();
	let mut at = Some(w.clone());
	while let Some(w) = at {
		out.push(format!(
			"{} {}",
			w.css_name(),
			w.measure(gtk::Orientation::Horizontal, -1).0
		));
		let mut best: Option<(i32, gtk::Widget)> = None;
		let mut ch = w.first_child();
		while let Some(c) = ch {
			let m = if c.is_visible() {
				c.measure(gtk::Orientation::Horizontal, -1).0
			} else {
				0
			};
			if best.as_ref().is_none_or(|(b, _)| m > *b) {
				best = Some((m, c.clone()));
			}
			ch = c.next_sibling();
		}
		at = best.filter(|(m, _)| *m > 0).map(|(_, c)| c);
	}
	out.join(" > ")
}

fn collect_labels(w: &gtk::Widget, text: &str, out: &mut Vec<gtk::Widget>) {
	if w.downcast_ref::<gtk::Label>().is_some_and(|l| l.label() == text) && w.is_drawable() {
		out.push(w.clone());
	}
	let mut ch = w.first_child();
	while let Some(c) = ch {
		collect_labels(&c, text, out);
		ch = c.next_sibling();
	}
}

/// A `.tns` dropped on the work area opens as a document; other files are left alone.
fn ux_drop_opens(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	close_documents(c, &[]);
	let work = find_type(w.win.upcast_ref(), "GtkNotebook")
		.and_then(|n| n.parent())
		.ok_or("no work area")?;
	let takes_files = work
		.observe_controllers()
		.iter::<glib::Object>()
		.filter_map(Result::ok)
		.filter_map(|o| o.downcast::<gtk::DropTarget>().ok())
		.any(|d| d.types().contains(&gdk::FileList::static_type()));
	check(takes_files, || "the work area takes no dropped files".into())?;
	let doc = c.docs.join("ux-dropped.tns");
	let text = c.docs.join("ux-dropped.txt");
	let bytes = Document::new(NewApp::Calculator).save().map_err(|e| e.to_string())?;
	std::fs::write(&doc, bytes).map_err(|e| e.to_string())?;
	std::fs::write(&text, "x").map_err(|e| e.to_string())?;
	let taken = w.open_dropped(&[gio::File::for_path(&text), gio::File::for_path(&doc)]);
	let opened =
		c.h.wait("the dropped document opens", 10, || w.document_titles().len() == 1);
	let titles = w.document_titles();
	close_documents(c, &[]);
	let _ = std::fs::remove_file(&doc);
	let _ = std::fs::remove_file(&text);
	check(taken, || "the drop was refused".into())?;
	opened?;
	check(titles.iter().any(|t| t.contains("ux-dropped")), || {
		format!("{titles:?}")
	})
}
