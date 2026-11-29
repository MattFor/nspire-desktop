//! The GTK 4 interface: the main window (menu bar, toolbar, Documents Toolbox with the Content Explorer, work
//! area, status bar), the Screen Capture window and the dialogs.
//!
//! Plain GTK 4, no libadwaita: TI's frame is a traditional menu bar, toolbar and status bar, which libadwaita's
//! header-bar patterns do not fit, and libadwaita replaces the user's GTK theme with its own stylesheet. With
//! plain GTK the app follows the system theme (Adwaita, Greybird, Breeze, ...) and its icon theme.

mod calc;
mod capture;
mod dialogs;
mod docsettings;
mod dragout;
pub mod editor;
pub mod finance;
mod info;
mod mathbox;
mod mathview;
pub mod notes;
mod ops;
mod osinstall;
mod pane;
mod prefs;
mod preview;
pub mod python;
mod window;

use std::cell::RefCell;
use std::rc::Rc;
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
/// Project home, opened by Help ▸ Online Help.
pub const HOME_URL: &str = "https://github.com/MattFor/nspire-desktop";

const CSS: &str = r"
.toolbox-header { font-weight: bold; padding: 4px; background-color: alpha(currentColor, 0.10); }
.toolbox-tabs { padding: 2px; background-color: alpha(currentColor, 0.06); }
.ce-pane-header { padding: 0 2px 0 8px; min-height: 26px; background-color: alpha(currentColor, 0.06);
	border-bottom: 1px solid alpha(currentColor, 0.15); }
.ce-pane:focus-within scrolledwindow.frame { border-color: @theme_selected_bg_color; }
.ce-empty { color: alpha(currentColor, 0.75); }
columnview.ce-list > listview > row > cell { padding-top: 1px; padding-bottom: 1px; }
columnview.ce-list > listview > row { min-height: 20px; }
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
.notes-title { font-weight: bold; font-size: x-large; }
.notes-subhead { font-weight: bold; font-size: larger; }
.page-header { padding: 2px 4px; background-color: alpha(currentColor, 0.10);
	border-bottom: 1px solid alpha(currentColor, 0.15); }
.page-number { font-weight: bold; padding: 0 6px; }
.calc-row { padding: 4px 8px; border-bottom: 1px solid alpha(currentColor, 0.12); }
.calc-entry { border-radius: 0; }
.math-box { border: 1px solid alpha(currentColor, 0.35); border-radius: 2px; padding: 0 2px; }
.math-box.deactivated { background-color: alpha(currentColor, 0.15); }
.format-bar { padding: 1px 4px; border-bottom: 1px solid alpha(currentColor, 0.12); }
.python-name { padding: 3px 8px; font-weight: bold; border-bottom: 1px solid alpha(currentColor, 0.12); }
.status-button { padding: 0 4px; min-height: 0; }
.add-app { padding: 4px 16px; }
";

/// Load our CSS and icons (handheld, OS image, app icon) into the display.
pub fn setup_display() {
	gio::resources_register_include!("resources.gresource").unwrap_or_else(|e| eprintln!("nspire-desktop: {e}"));
	let Some(display) = gdk::Display::default() else { return };
	gtk::IconTheme::for_display(&display).add_resource_path("/com/mattfor/NspireDesktop/icons");
	let css = gtk::CssProvider::new();
	css.load_from_string(CSS);
	gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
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
		("win.undo", &["<Control>z"]),
		("win.redo", &["<Control>y"]),
		("win.insert-page", &["<Control>i"]),
		// TI's Ctrl+Left/Right would take word moves from text fields; the guidebook's alternative.
		("win.prev-page", &["<Control>Page_Up"]),
		("win.next-page", &["<Control>Page_Down"]),
		("win.notes-math-box", &["<Control>m"]),
		("win.notes-chem-box", &["<Control>e"]),
		("win.python-run", &["<Control>r"]),
		("win.capture", &["<Control>j"]),
		("win.help", &["F1"]),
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
		.build();
	app.connect_startup(|app| {
		setup_display();
		set_accels(app);
	});
	let main: Rc<RefCell<Option<Window>>> = Rc::default();
	let m = main.clone();
	app.connect_activate(move |app| {
		m.borrow_mut()
			.get_or_insert_with(|| new_window(app, Arc::new(Nspired)))
			.present();
	});
	app.connect_open(move |app, files, _| {
		let w = main
			.borrow_mut()
			.get_or_insert_with(|| new_window(app, Arc::new(Nspired)))
			.clone();
		w.present();
		for p in files.iter().filter_map(gio::File::path) {
			w.open_computer_document(p);
		}
	});
	app.run()
}
