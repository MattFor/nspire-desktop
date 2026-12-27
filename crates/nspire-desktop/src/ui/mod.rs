//! The GTK 4 interface: the main window (menu bar, toolbar, Documents Toolbox with the Content Explorer, work
//! area, status bar), the Screen Capture window and the dialogs.
//!
//! Plain GTK 4, no libadwaita: TI's frame is a traditional menu bar, toolbar and status bar, which libadwaita's
//! header-bar patterns do not fit, and libadwaita replaces the user's GTK theme with its own stylesheet. With
//! plain GTK the app follows the system theme (Adwaita, Greybird, Breeze, ...) and its icon theme.

mod calc;
mod capture;
mod conditions;
mod copyright;
pub mod dataquest;
pub mod datastats;
mod dialogs;
mod docsettings;
mod dragout;
mod drawscreen;
pub mod editor;
pub mod finance;
mod fitrow;
pub mod functable;
pub mod geometry;
pub mod graphmenu;
mod graphs;
mod graphwindow;
mod gutter;
mod help;
mod im;
mod info;
mod keypad;
pub mod lists;
mod luaeditor;
mod luaview;
mod mathbox;
mod mathview;
mod mathwiz;
mod menubar;
pub mod notes;
mod ops;
mod osinstall;
mod pane;
mod panes;
mod pictures;
mod prefs;
mod preview;
pub mod print;
mod progactions;
pub mod program;
pub mod python;
pub mod question;
mod scratchpad;
pub mod scripteditor;
pub mod session;
mod sheetclip;
mod sheetstore;
pub mod slider;
mod summary;
mod surface;
pub mod textsearch;
pub mod threed;
mod threedwindow;
mod tiles;
mod utilities;
pub mod widgets;
mod window;
pub mod wizards;
mod zoom;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

pub use calc::CalcView;
pub use capture::Captures;
pub use mathview::MathView;
pub use pane::{Location, Pane, Row, Side};
pub use window::Window;

use crate::backend::{Backend, Nspired};

/// Application ID, also the icon name and the `.desktop` file name.
pub const APP_ID: &str = "com.mattfor.NspireDesktop";
/// Program name.
pub const NAME: &str = "Nspire Desktop";
/// Project home, linked from About.
pub const HOME_URL: &str = "https://github.com/MattFor/nspire-desktop";
/// Where to support the project, linked from About.
pub const SUPPORT_URL: &str = "https://ko-fi.com/mattfor";
/// Help ▸ Visit education.ti.com: TI's English link `ti.education.home` **\[TI\]** (`upgrade.jar`
/// `links/links.properties`).
pub const TI_URL: &str = "http://education.ti.com/go/en";

const CSS: &str = r"
.slider { color: alpha(@theme_fg_color, 0.75); }
.slider:focus .slider-track { color: @theme_selected_bg_color; }
.toolbox-header { font-weight: bold; padding: 4px; background-color: alpha(currentColor, 0.10); }
.toolbox-tabs { padding: 2px 10px; background-color: alpha(currentColor, 0.06); }
.ce-pane-header { padding: 0 2px 0 8px; min-height: 26px; background-color: alpha(currentColor, 0.06);
	border-bottom: 1px solid alpha(currentColor, 0.15); }
.ce-pane:focus-within scrolledwindow.frame { border-color: @theme_selected_bg_color; }
.ce-empty { color: alpha(currentColor, 0.75); }
columnview.ce-list > listview > row > cell { padding-top: 1px; padding-bottom: 1px; }
columnview.ce-list > listview > row { min-height: 20px; }
listview:not(:focus-within) > row:selected { color: @theme_text_color; }
.ce-pane dropdown > button { padding-left: 6px; padding-right: 4px; }
.os-cas { color: #2a6fdb; }
.os-numeric { color: #d0352b; }
.os-exact { color: #2e9e44; }
.statusbar { padding: 2px 6px; border-top: 1px solid alpha(currentColor, 0.15); }
.toast { padding: 6px 8px 6px 12px; border-radius: 4px; border: 1px solid alpha(currentColor, 0.25);
	background-color: @theme_bg_color; box-shadow: 0 2px 6px alpha(black, 0.3); }
.capture-tile { padding: 4px; border: 2px solid transparent; }
flowboxchild:selected .capture-tile { border-color: @theme_selected_bg_color; }
flowboxchild:selected { background: none; color: @theme_fg_color; }
.fix-text { font-family: monospace; }
.preview-page-title { font-weight: bold; font-size: larger; }
textview.in-box { caret-color: transparent; }
textview.in-box > * { caret-color: currentColor; }
.page-header { padding: 2px 4px; background-color: alpha(currentColor, 0.10);
	border-bottom: 1px solid alpha(currentColor, 0.15); }
.page-number { font-weight: bold; padding: 0 6px; }
.page-thumb, .tool-hint { background-color: @theme_base_color; color: @theme_text_color; }
.tool-hint { padding: 0 3px; }
.calc-entry { border-radius: 0; }
.format-bar { padding: 1px 4px; border-bottom: 1px solid alpha(currentColor, 0.12); }
.python-name { padding: 3px 8px; font-weight: bold; border-bottom: 1px solid alpha(currentColor, 0.12); }
.status-button { padding: 0 4px; min-height: 0; min-width: 18px; }
.program-params, .program-params > text { padding: 0; min-height: 0; font-style: italic; }
.program-body { min-height: 1.3em; }
.status-entry { padding: 0 4px; min-height: 0; }
.add-app { min-height: 24px; padding: 1px 16px; }
.about-link { min-height: 0; padding: 0; }
.notice { padding: 6px 12px; border-bottom: 1px solid alpha(currentColor, 0.15);
	background-color: alpha(@theme_selected_bg_color, 0.12); }
";

/// Content that must keep its look in any theme: the keypad (a drawing of the handheld), the math box
/// states and printed pages (`.paper`; labels and formulas, which are a `widget` in CSS, keep their own colour, as graph
/// labels have). A user gtk.css (user priority) restyles every box, grid, button and entry, so this sits above it.
const CONTENT_CSS: &str = r"
.math-box { border: 1px solid alpha(currentColor, 0.35); border-radius: 2px; padding: 0 2px; }
.math-box.deactivated { background-color: alpha(currentColor, 0.15); }
.math-box.evaluated > .math-input { color: mix(currentColor, #3050ff, 0.65); }
.math-box.evaluated > .math-result { color: mix(currentColor, #009a00, 0.65); }
.math-box.evaluated > .math-result > * { color: inherit; }
.warning-sign { color: #c88800; }
.template-icon { border: none; background: none; box-shadow: none; outline: none; padding: 0; min-height: 0;
	min-width: 0; }
.template-grid flowboxchild:selected { background-color: alpha(@theme_selected_bg_color, 0.45); }
.symbol-grid label { font-size: 1.15em; min-height: 26px; }
.calc-history { background: none; }
.calc-history > row { padding: 0; margin: 0; border: none; background: none; box-shadow: none; }
.calc-row { padding: 4px 8px; border-bottom: 1px solid alpha(currentColor, 0.12); background: none; }
.calc-output { line-height: 1.3; }
.calc-item { border: none; background: none; box-shadow: none; outline: none; padding: 0; margin: 0;
	min-height: 0; min-width: 0; }
.calc-selected { background-color: @theme_selected_bg_color; color: @theme_selected_fg_color; }
.utilities > expander-widget > box > title { min-height: 22px; padding: 3px 6px;
	background-color: alpha(currentColor, 0.10); border: 1px solid alpha(currentColor, 0.15); }
.utilities-list row.utilities-category { border: 1px solid alpha(currentColor, 0.25); border-radius: 3px;
	padding: 2px 6px; }
.utilities-list row:selected, .widget-list row:selected { background-color: alpha(@theme_selected_bg_color, 0.45);
	color: @theme_fg_color; }
.utilities-list box { background-color: transparent; background-image: none; }
.page-sorter row:selected { background-color: alpha(@theme_selected_bg_color, 0.45); color: @theme_fg_color; }
.page-sorter row:selected > box { background-color: transparent; background-image: none; }
.lua-error { background-color: #ffffff; color: #000000; font-weight: bold; padding: 12px; }
.utilities-help { min-height: 48px; padding: 4px 6px; margin: 0 4px; border: 1px solid alpha(currentColor, 0.2); }
.doc-tools button.flat { border-color: transparent; }
.doc-tools button.flat:disabled { background-color: transparent; }
.doc-tools expander-widget { background-color: transparent; }
.doc-tools expander-widget > box > title { min-height: 24px; padding: 5px 4px; }
checkbutton > check:not(:checked):not(:indeterminate), checkbutton > radio:not(:checked):not(:indeterminate) {
	color: inherit; border: 1px solid alpha(currentColor, 0.6); }
.paper { background-color: #ffffff; color: #000000; }
.paper *:not(label) { background-color: transparent; background-image: none; box-shadow: none;
	border-color: alpha(currentColor, 0.25); outline-color: transparent; transition: none; }
.paper *:not(label):not(widget) { color: inherit; }
.paper entry.flat, .paper button.flat { border-color: transparent; }
.paper separator { background-color: alpha(currentColor, 0.25); }
.doc-tile { border: 2px solid alpha(currentColor, 0.15); }
.doc-tile.current { border-color: @theme_selected_bg_color; }
.doc-tile:not(.current) .doc-tile-title button { opacity: 0.45; }
.doc-tile-title { padding: 1px 2px 1px 6px; background-color: alpha(currentColor, 0.08); }
.doc-tile-title button { min-height: 18px; min-width: 18px; padding: 0; }
.keypad box, .keypad grid { background-color: transparent; background-image: none; border: none; }
.keypad { padding: 10px 8px 12px 8px; border-radius: 12px; }
.keypad-dark { background-color: #1d1e20; }
.keypad-light { background-color: #e3e5e8; }
.keypad-outline { background-color: transparent; border: 1px solid alpha(currentColor, 0.45); }
.keypad button.keypad-key { min-height: 20px; min-width: 0; padding: 1px 2px; border-radius: 5px; font-size: 11px;
	box-shadow: none; background-image: none; border: 1px solid transparent; }
.keypad button.key-letter { min-height: 17px; font-size: 10px; }
.keypad-above { font-size: 8px; min-height: 11px; }
.keypad-dark button.key-general, .keypad-dark button.key-letter { background-color: #ececec; color: #141414; }
.keypad-dark button.key-number { background-color: #575a60; color: #ffffff; }
.keypad-dark .keypad-above { color: #ec8d84; }
.keypad-dark .keypad-touchpad { background-color: #ececec; border-radius: 9px; }
.keypad-light button.key-general, .keypad-light button.key-letter { background-color: #ffffff; color: #141414;
	border-color: #b9bcc2; }
.keypad-light button.key-number { background-color: #6d7178; color: #ffffff; }
.keypad-light .keypad-above { color: #b23a31; }
.keypad-light .keypad-touchpad { background-color: #ffffff; border: 1px solid #b9bcc2; border-radius: 9px; }
.keypad-outline button.keypad-key { background-color: transparent; color: currentColor;
	border-color: alpha(currentColor, 0.55); }
.keypad-outline .keypad-touchpad { border: 1px solid alpha(currentColor, 0.55); border-radius: 9px; }
.keypad button.key-ctrl { background-color: #c4443b; color: #ffffff; }
.keypad button.key-arrow { background: none; border-color: transparent; color: #3a3a3a; font-size: 9px; }
.keypad-outline button.key-arrow { color: currentColor; }
.keypad button.keypad-key:active, .keypad button.keypad-key.latched { background-color: #e4a83c; color: #141414; }
.keypad button.keypad-key.latched { box-shadow: inset 0 0 0 2px #141414; font-weight: bold; }
.keypad button.keypad-key:disabled { opacity: 0.45; }
.keypad-popup button { padding: 1px 6px; min-height: 20px; background: none; border-color: transparent; box-shadow: none;
	color: currentColor; }
.keypad-popup button:hover { background-color: alpha(currentColor, 0.12); }
.keypad-popup button.keypad-sel { background-color: @theme_selected_bg_color; color: @theme_selected_fg_color; }
";

/// GTK 4.22 frees a focused widget that its parent dropped as soon as the focus moves on; a selectable text that
/// takes the focus then reads it (a crash). Each window keeps its focus widget until the main loop runs once more.
fn hold_focus(win: &gtk::Window) {
	let held = RefCell::new(GtkWindowExt::focus(win));
	win.connect_focus_widget_notify(move |w| {
		let old = held.replace(GtkWindowExt::focus(w));
		glib::idle_add_local_once(move || drop(old));
	});
}

/// Call `f` with `view` once the keyboard focus has left `widget`: right after the signal, never inside it. While GTK
/// sends the signal it walks from the old and from the new focus widget up to their common parent, and that walk never
/// ends when `f` takes one of them out of the window. Storing a text is enough for that: a tool or a page row that is
/// drawn anew may be the new focus widget.
pub fn on_leave<T: 'static>(widget: &impl IsA<gtk::Widget>, view: Weak<T>, f: impl Fn(Rc<T>) + 'static) {
	let f = Rc::new(f);
	let focus = gtk::EventControllerFocus::new();
	focus.connect_leave(move |_| {
		let Some(view) = view.upgrade() else { return };
		let mut call = Some((f.clone(), view));
		// Before the next event, so that no key or click finds the text not stored.
		glib::idle_add_local_full(glib::Priority::HIGH, move || {
			if let Some((f, view)) = call.take() {
				f(view);
			}
			glib::ControlFlow::Break
		});
	});
	widget.add_controller(focus);
}

/// Take a closed popover off its parent. Insensitive, it gives up the pointer first: GTK 4.14 crashes when it
/// lays out the window while the pointer still counts as inside a popover that is off its parent but not yet gone.
fn take_off(pop: &impl IsA<gtk::Widget>) {
	let root = pop.root();
	let focus = || root.as_ref().and_then(|r| r.focus());
	let had = focus();
	pop.set_sensitive(false);
	pop.unparent();
	// GTK 4.14 then takes the pointer's place in the popover for one in the window: the menu bar there takes the keys.
	if focus().is_some_and(|f| on_menu_bar(&f))
		&& let Some(w) = had.filter(|w| w.is_mapped() && !on_menu_bar(w))
	{
		give_keys(&w);
	}
}

/// Send the keys to `w`. A text field keeps its cursor: a plain grab selects all its text.
fn give_keys(w: &gtk::Widget) {
	match w.downcast_ref::<gtk::Text>() {
		Some(t) => t.grab_focus_without_selecting(),
		None => w.grab_focus(),
	};
}

/// The popover that holds `w`: for a submenu, the menu it belongs to.
fn popover_of(w: &gtk::Widget) -> Option<gtk::Popover> {
	std::iter::successors(w.parent(), WidgetExt::parent)
		.filter_map(|p| p.downcast().ok())
		.last()
}

/// Whether `w` is the menu bar or in one of its menus, which `menubar` handles.
fn on_menu_bar(w: &gtk::Widget) -> bool {
	w.is::<gtk::PopoverMenuBar>() || w.ancestor(gtk::PopoverMenuBar::static_type()).is_some()
}

/// When a popover of `win` closes and GTK leaves the keys in it, on the menu bar or nowhere, they go back to the widget
/// that had them before. Where a chosen item sent them, they stay.
fn return_keys(win: &gtk::Window) {
	let before = Rc::new(glib::WeakRef::<gtk::Widget>::new());
	let open = Rc::new(glib::WeakRef::<gtk::Popover>::new());
	win.connect_focus_widget_notify(move |w| {
		let Some(now) = GtkWindowExt::focus(w).filter(|f| !on_menu_bar(f)) else {
			return;
		};
		let Some(pop) = popover_of(&now) else {
			before.set(Some(&now));
			return;
		};
		if open.upgrade().as_ref() == Some(&pop) {
			return;
		}
		open.set(Some(&pop));
		let handler = Rc::new(Cell::new(None));
		let (own, before, open) = (handler.clone(), before.clone(), open.clone());
		handler.set(Some(pop.connect_closed(move |p| {
			if let Some(id) = own.take() {
				p.disconnect(id);
			}
			open.set(None);
			let mut call = Some((p.clone(), p.root(), before.upgrade()));
			// Not inside the signal, which may come while the focus changes; before the next event and frame.
			glib::idle_add_local_full(glib::Priority::HIGH, move || {
				if let Some((p, Some(root), Some(w))) = call.take()
					&& !p.is_visible()
					&& w.is_mapped()
					&& root
						.focus()
						.is_none_or(|f| on_menu_bar(&f) || popover_of(&f).as_ref() == Some(&p))
				{
					give_keys(&w);
				}
				glib::ControlFlow::Break
			});
		})));
	});
}

/// Open `menu` at `(x, y)` of `parent`, as a right click does.
fn popup_menu(parent: &gtk::Widget, menu: &gio::Menu, x: f64, y: f64) {
	let pop = gtk::PopoverMenu::from_model(Some(menu));
	pop.set_parent(parent);
	pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
	take_off_closed(&pop);
	pop.popup();
}

/// Take a menu off its parent when it closes, after its action ran; until then the parent lives on, though its list
/// may drop it (GTK warns of a widget finalized with its menu still inside).
fn take_off_closed(pop: &gtk::PopoverMenu) {
	let parent = pop.parent();
	pop.connect_closed(move |p| {
		let (p, parent) = (p.clone(), parent.clone());
		glib::idle_add_local_once(move || {
			take_off(&p);
			drop(parent);
		});
	});
}

/// Load our CSS and icons (handheld, OS image, app icon) into the display; guard the focus of every window.
pub fn setup_display() {
	gtk::Window::toplevels().connect_items_changed(|list, at, _, added| {
		for w in (at..at + added).filter_map(|i| list.item(i).and_downcast::<gtk::Window>()) {
			hold_focus(&w);
			return_keys(&w);
		}
	});
	gio::resources_register_include!("resources.gresource").unwrap_or_else(|e| eprintln!("nspire-desktop: {e}"));
	let Some(display) = gdk::Display::default() else { return };
	gtk::IconTheme::for_display(&display).add_resource_path("/com/mattfor/NspireDesktop/icons");
	let css = gtk::CssProvider::new();
	css.load_from_string(CSS);
	gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	let content = gtk::CssProvider::new();
	content.load_from_string(CONTENT_CSS);
	// A page that opens gives the keyboard to its first text: the text is not marked for that.
	let settings = gtk::Settings::for_display(&display);
	settings.set_gtk_label_select_on_focus(false);
	// GTK's caret is a pixel wide for each 25 of its height: a black bar beside a picture.
	settings.set_gtk_cursor_aspect_ratio(0.005);
	gtk::style_context_add_provider_for_display(&display, &content, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
	gtk::Window::set_default_icon_name(APP_ID);
}

/// Application-wide shortcuts. The Content Explorer's own keys (F2, Ctrl+C/V/A, Delete, F5) live on the
/// explorer so they never take keys from text fields.
pub fn set_accels(app: &gtk::Application) {
	for (action, keys) in [
		("win.new", &["<Control>n"][..]),
		("win.open", &["<Control>o"]),
		("win.close-document", &["<Control>w"]),
		("win.save", &["<Control>s"]),
		// Ctrl+Esc and Shift+Esc: the handheld's Undo and Redo keys.
		("win.undo", &["<Control>z", "<Control>Escape"]),
		("win.redo", &["<Control>y", "<Shift>Escape"]),
		("win.insert-page", &["<Control>i"]),
		("win.select-app", &["<Control>k"]),
		// TI's Ctrl+Left/Right would take word moves from text fields; the guidebook's alternative.
		("win.prev-page", &["<Control>Page_Up"]),
		("win.next-page", &["<Control>Page_Down"]),
		("win.notes-math-box", &["<Control>m"]),
		("win.notes-chem-box", &["<Control>e"]),
		("win.python-run", &["<Control>r"]),
		// Handheld capture has no key, as in TI: Ctrl+G belongs to Graphs' entry line and Python's Go to Line.
		("win.capture-page", &["<Control>j"]),
		("win.go-to-tools", &["F6"]),
		("win.print", &["<Control>p"]),
		("win.help", &["F1"]),
		("win.shortcuts", &["<Control>question"]),
		("win.quit", &["<Alt>F4"]),
	] {
		app.set_accels_for_action(action, keys);
	}
}

/// Build the main window on `app` with handhelds from `backend`.
pub fn new_window(app: &gtk::Application, backend: Arc<dyn Backend>) -> Window {
	Window::new(app, backend)
}

/// Run the application.
pub fn run() -> glib::ExitCode {
	let app = gtk::Application::builder()
		.application_id(APP_ID)
		.flags(gio::ApplicationFlags::HANDLES_OPEN)
		// GTK before 4.20 holds a logout up only for an app that registers.
		.register_session(true)
		.build();
	// ASCII: GLib prints --help in the locale's character set, and the C locale turns "…" into "?".
	app.set_option_context_parameter_string(Some("[FILE.tns...]"));
	app.set_option_context_summary(Some(
		"Open TI-Nspire documents, and manage the files, screen and OS of a handheld connected over USB.",
	));
	app.add_main_option(
		"version",
		glib::Char::from(0),
		glib::OptionFlags::NONE,
		glib::OptionArg::None,
		"Show the version and exit",
		None,
	);
	app.connect_handle_local_options(|_, options| {
		if options.contains("version") {
			println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
			return std::ops::ControlFlow::Break(glib::ExitCode::SUCCESS);
		}
		std::ops::ControlFlow::Continue(())
	});
	app.connect_startup(|app| {
		setup_display();
		set_accels(app);
		dragout::prune(&dragout::base(), dragout::KEEP);
		if let Ok(list) = std::env::var("NSPIRE_SIM_SENSOR") {
			match dataquest::simulate_sensors(&list) {
				Ok(()) => eprintln!("NSPIRE_SIM_SENSOR is set: DataQuest pages show simulated sensors"),
				Err(e) => eprintln!("NSPIRE_SIM_SENSOR: {e}"),
			}
		}
	});
	let main: Rc<RefCell<Option<Window>>> = Rc::default();
	let new = |app: &gtk::Application| {
		let w = new_window(app, Arc::new(Nspired));
		session::watch(&w);
		w
	};
	let m = main.clone();
	app.connect_activate(move |app| {
		m.borrow_mut().get_or_insert_with(|| new(app)).present();
	});
	app.connect_open(move |app, files, _| {
		let w = main.borrow_mut().get_or_insert_with(|| new(app)).clone();
		w.present();
		for p in files.iter().filter_map(gio::File::path) {
			w.open_computer_document(p);
		}
	});
	app.run()
}
