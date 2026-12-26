//! The main window: TI's frame (menu bar, toolbar, Documents Toolbox, work area, status bar), the connected
//! handhelds and the actions behind every menu item.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_link::{DeviceInfo, EntryKind};

use super::capture::Captures;
use super::editor::DocTab;
use super::fitrow::FitRow;
use super::pane::{LookIn, Pane, Row, Side};
use super::{Location, dialogs, docsettings, info, mathbox, notes, ops, osinstall, prefs, python};
use crate::backend::Backend;
use crate::config::Config;
use crate::devices::{self, Discovery, Worker};
use crate::model::errors::{self, Op};
use crate::model::handhelds::{self, Change, Handheld};
use crate::model::listing::{Entry, Kind};
use crate::model::setup;
use crate::model::transfer::{Item, Place};

/// The status bar: TI's document items (page number, Settings, angle mode), then the handheld's.
#[derive(Debug)]
struct Status {
	row: FitRow,
	size: gtk::Label,
	page: gtk::Label,
	settings: gtk::Label,
	angle: gtk::Label,
	/// Shows while the TI compatibility mode is on, and opens Preferences.
	compat: gtk::Box,
	zoom: StatusCombo,
	zoom_part: gtk::Box,
	boldness: StatusCombo,
	boldness_part: gtk::Box,
	/// The parts about the current document, the page size first.
	doc_parts: [gtk::Box; 6],
	handheld: gtk::Label,
	battery: gtk::Label,
	storage: gtk::Label,
	/// Battery and storage, there only with a handheld.
	info_parts: [gtk::Box; 2],
}

/// The in-app "Screen Capture taken. View it." popup.
#[derive(Debug)]
struct Toast {
	widget: gtk::Box,
	timer: RefCell<Option<glib::SourceId>>,
}

/// The main window. Clones share it.
#[derive(Clone)]
pub struct Window(Rc<Inner>);

/// The window's widgets and state.
pub struct Inner {
	/// The GTK window.
	pub win: gtk::ApplicationWindow,
	/// Where handhelds and OS updates come from.
	pub backend: Arc<dyn Backend>,
	/// Settings.
	pub config: Rc<RefCell<Config>>,
	/// `Computer` pane.
	pub computer: Pane,
	/// `Connected Handhelds` pane.
	pub handheld: Pane,
	active: Cell<Side>,
	handhelds: RefCell<Vec<Handheld>>,
	workers: RefCell<HashMap<String, Worker>>,
	connectivity: Cell<bool>,
	/// The note under the toolbar about a missing part.
	notice: Notice,
	clipboard: RefCell<Vec<Item>>,
	page_clip: RefCell<Option<nspire_doc::PageClip>>,
	/// A problem copied in the Page Sorter; a copied page replaces it and the other way round.
	problem_clip: RefCell<Option<nspire_doc::ProblemClip>>,
	app_clip: RefCell<Option<nspire_doc::AppClip>>,
	/// The Page Sorter had the keyboard last: Edit ▸ Cut, Copy, Paste, Rename and Delete act on pages.
	sorter_focus: Cell<bool>,
	/// The Content Explorer had it last: Edit ▸ Cut, Copy and Paste act on its files, not on the cells of a sheet.
	files_focus: Cell<bool>,
	notebook: gtk::Notebook,
	/// The work area: the notebook (`tabs`) or the tiles (`tiles`).
	work: gtk::Stack,
	tiles: super::tiles::Tiles,
	tiles_menu: gio::Menu,
	handheld_page: gtk::Box,
	docs: RefCell<Vec<DocTab>>,
	/// The Scratchpad once it was opened, also while its tab is closed.
	pub(super) scratchpad: RefCell<Option<DocTab>>,
	/// The document shown last that is not the Scratchpad.
	pub(super) last_document: RefCell<Option<super::editor::WeakTab>>,
	untitled: Cell<usize>,
	status: Status,
	toast: Toast,
	/// The Screen Capture window.
	pub captures: Captures,
	sidebar: gtk::Box,
	toolbox: gtk::Stack,
	toolbox_tabs: Vec<(&'static str, gtk::ToggleButton)>,
	tools: gtk::Box,
	/// The application and the menu that `tools` shows.
	tools_shown: RefCell<Option<(nspire_doc::AppKind, String)>>,
	/// The Keypad tab.
	pub keypad: super::keypad::Keypad,
	/// The Utilities tab ([`super::utilities::pane`]).
	utilities: gtk::Stack,
	/// The Page Sorter list.
	pub sorter: gtk::ListBox,
	filling_sorter: Cell<bool>,
	paned: gtk::Paned,
	/// The sidebar width the user chose; a tab that needs more gets more while it shows.
	sidebar_width: Cell<i32>,
	pub(super) recent_menu: gio::Menu,
	docs_menu: gio::Menu,
	actions: RefCell<HashMap<&'static str, gio::SimpleAction>>,
	closing: Cell<bool>,
	/// The questions about unsaved documents are open.
	asking: Cell<bool>,
	/// GTK's cookie while the session is asked not to end.
	held: Cell<Option<u32>>,
}

impl std::ops::Deref for Window {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// A weak [`Window`].
#[derive(Clone)]
pub struct WeakWindow(Weak<Inner>);

impl WeakWindow {
	/// The window, if it still exists.
	pub fn upgrade(&self) -> Option<Window> {
		self.0.upgrade().map(Window)
	}
}

/// Select Layout in TI's order: action, our label (TI shows pictures) and the layout.
const LAYOUTS: &[(&str, &str, nspire_doc::Layout)] = &[
	("layout-single", "Full Page", nspire_doc::Layout::SINGLE),
	("layout-left-right", "Left and Right", nspire_doc::Layout::LEFT_RIGHT),
	("layout-top-bottom", "Top and Bottom", nspire_doc::Layout::TOP_BOTTOM),
	("layout-wide-top", "Wide Top, Two Below", nspire_doc::Layout::WIDE_TOP),
	(
		"layout-wide-bottom",
		"Two Above, Wide Bottom",
		nspire_doc::Layout::WIDE_BOTTOM,
	),
	(
		"layout-tall-right",
		"Two Left, Tall Right",
		nspire_doc::Layout::TALL_RIGHT,
	),
	(
		"layout-tall-left",
		"Tall Left, Two Right",
		nspire_doc::Layout::TALL_LEFT,
	),
	("layout-four", "Four Panes", nspire_doc::Layout::FOUR),
];

fn item(label: &str, action: &str, accel: Option<&str>) -> gio::MenuItem {
	let i = gio::MenuItem::new(Some(label), Some(action));
	if let Some(a) = accel {
		i.set_attribute_value("accel", Some(&a.to_variant()));
	}
	i
}

fn section(items: &[gio::MenuItem]) -> gio::Menu {
	let m = gio::Menu::new();
	for i in items {
		m.append_item(i);
	}
	m
}

fn menu(sections: &[gio::Menu]) -> gio::Menu {
	let m = gio::Menu::new();
	for s in sections {
		m.append_section(None, s);
	}
	m
}

/// The Zoom range in percent **\[TI\]** (`NspireApplication.getMin/MaxHandheldScaling`), the ends of the list.
const ZOOM_RANGE: (u32, u32) = (super::zoom::ZOOMS[0], super::zoom::ZOOMS[super::zoom::ZOOMS.len() - 1]);

/// The Boldness range in percent **\[TI\]** (`DocumentMode`); its list steps 25, its − and + step 10.
pub(super) const BOLDNESS: (u32, u32) = (100, 200);

fn boldness_menu() -> gio::Menu {
	let m = gio::Menu::new();
	for b in (BOLDNESS.0..=BOLDNESS.1).step_by(25) {
		m.append(Some(&format!("{b}%")), Some(&format!("win.boldness::{b}")));
	}
	m
}

/// The fit toggle's state for zoom state `zoom` (`fit` or a percent).
fn zoom_fit_state(zoom: &str) -> bool {
	zoom == "fit"
}

fn zoom_menu() -> gio::Menu {
	let m = gio::Menu::new();
	for z in super::zoom::ZOOMS {
		m.append(Some(&format!("{z}%")), Some(&format!("win.zoom::{z}")));
	}
	m.append(Some("Fit"), Some("win.zoom::fit"));
	m
}

fn filter_menu() -> gio::Menu {
	section(&[
		item("Show TI-Nspire\u{2122} content only", "win.filter::ti", None),
		item("Show all content", "win.filter::all", None),
	])
}

/// The gear / context menu of a pane (TI's order; lesson bundles and Press-to-Test left out).
fn options_menu(side: Side) -> gio::Menu {
	let mut first = vec![item("Open", "win.ce-open", None)];
	if side == Side::Handheld {
		first.push(item("Save to Computer...", "win.save-to-computer", None));
	}
	first.extend([
		item("Up a Level", "win.up", None),
		item("New Folder", "win.new-folder", None),
		item("Rename", "win.rename", Some("F2")),
	]);
	let mut handheld = vec![
		item("Capture Selected Handheld", "win.capture", None),
		item("Install OS", "win.install-os", None),
	];
	if side == Side::Handheld {
		handheld.push(item("Check for OS Update", "win.check-os-update", None));
	}
	let filter = gio::Menu::new();
	filter.append_submenu(Some("Filter By"), &filter_menu());
	menu(&[
		section(&first),
		section(&[
			item("Copy", "win.copy", Some("<Control>c")),
			item("Paste", "win.paste", Some("<Control>v")),
			item("Delete", "win.delete", Some("Delete")),
			item("Select All", "win.select-all", Some("<Control>a")),
		]),
		section(&[item("Refresh", "win.refresh", Some("F5"))]),
		section(&handheld),
		filter,
	])
}

fn tool_button(icon: &str, tooltip: &str, action: &str) -> gtk::Button {
	gtk::Button::builder()
		.icon_name(icon)
		.tooltip_text(tooltip)
		.action_name(action)
		.css_classes(["flat"])
		.focus_on_click(false)
		.build()
}

/// TI's split button: `button` with a ▾ beside it that opens `menu`.
fn split_button(button: &gtk::Button, tooltip: &str, menu: &gio::Menu) -> gtk::Box {
	let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
	b.add_css_class("linked");
	b.append(button);
	b.append(
		&gtk::MenuButton::builder()
			.menu_model(menu)
			.tooltip_text(tooltip)
			.has_frame(false)
			.build(),
	);
	b
}

/// A status bar `−` or `+` step button.
fn status_step(label: &str, tooltip: &str, action: &str) -> gtk::Button {
	let b = gtk::Button::builder()
		.label(label)
		.tooltip_text(tooltip)
		.action_name(action)
		.css_classes(["flat", "status-button"])
		.focus_on_click(false)
		.build();
	// A screen reader would say "minus" or "plus" for both pairs.
	b.update_property(&[gtk::accessible::Property::Label(tooltip)]);
	b
}

/// The next zoom or boldness from `percent` by TI's 10 % step, down (`-1`) or up, within `range`.
pub fn step10(percent: u32, dir: i32, range: (u32, u32)) -> u32 {
	let next = if dir < 0 {
		percent.saturating_sub(1) / 10 * 10
	} else {
		(percent / 10 + 1) * 10
	};
	next.clamp(range.0, range.1)
}

/// The width the sidebar leaves the page, whatever a Documents Toolbox tab needs.
const PAGE_MIN: i32 = 280;

/// A part of the status bar: a separator, then `first`.
fn status_part(first: &impl IsA<gtk::Widget>) -> gtk::Box {
	let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
	b.append(&gtk::Separator::new(gtk::Orientation::Vertical));
	b.append(first);
	b.set_margin_end(8);
	b
}

/// A group of toolbar buttons, led by a separator when `separated`.
fn tool_group(separated: bool) -> gtk::Box {
	let b = gtk::Box::new(gtk::Orientation::Horizontal, 2);
	if separated {
		b.append(&gtk::Separator::new(gtk::Orientation::Vertical));
	}
	b.set_margin_end(2);
	b
}

/// TI's editable combo of Zoom and Boldness: type a percent and press Enter, or pick one from the list.
#[derive(Debug)]
struct StatusCombo {
	root: gtk::Box,
	entry: gtk::Entry,
	shown: Rc<Cell<u32>>,
}

impl StatusCombo {
	fn new(menu: &gio::Menu, tooltip: &str, action: &'static str, range: (u32, u32)) -> Self {
		let entry = gtk::Entry::builder()
			.width_chars(5)
			.max_width_chars(5)
			.tooltip_text(tooltip)
			.css_classes(["status-entry"])
			.build();
		let list = gtk::MenuButton::builder()
			.menu_model(menu)
			.tooltip_text(tooltip)
			.css_classes(["flat", "status-button"])
			.build();
		let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		root.add_css_class("linked");
		root.append(&entry);
		root.append(&list);
		let shown = Rc::new(Cell::new(0));
		let s = shown.clone();
		entry.connect_activate(move |e| {
			if let Some(v) = typed_percent(&e.text(), range) {
				let _ = e.activate_action(action, Some(&v.to_string().to_variant()));
			}
			e.set_text(&format!("{}%", s.get()));
		});
		// Text typed without Enter is not applied: leaving the field shows the value again.
		let leave = gtk::EventControllerFocus::new();
		let (e, s) = (entry.clone(), shown.clone());
		leave.connect_leave(move |_| e.set_text(&format!("{}%", s.get())));
		entry.add_controller(leave);
		Self { root, entry, shown }
	}

	fn show(&self, percent: u32, sensitive: bool) {
		self.root.set_sensitive(sensitive);
		self.shown.set(percent);
		if self.entry.focus_child().is_none() {
			self.entry.set_text(&format!("{percent}%"));
		}
	}
}

/// A note under the toolbar: what is missing, the command that adds it, Copy Command and Close.
#[derive(Debug)]
struct Notice {
	row: gtk::Box,
	text: gtk::Label,
	command: gtk::Label,
	copy: gtk::Button,
	giac_checked: Cell<bool>,
}

impl Notice {
	fn new() -> Self {
		let text = gtk::Label::builder().xalign(0.0).wrap(true).selectable(true).build();
		let command = gtk::Label::builder()
			.xalign(0.0)
			.selectable(true)
			.css_classes(["fix-text"])
			.build();
		let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
		words.set_hexpand(true);
		words.append(&text);
		words.append(&command);
		let copy = gtk::Button::with_label("Copy Command");
		let close = gtk::Button::with_label("Close");
		let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
		row.add_css_class("notice");
		row.append(&words);
		for b in [&copy, &close] {
			b.set_valign(gtk::Align::Center);
			row.append(b);
		}
		row.set_visible(false);
		let c = command.clone();
		copy.connect_clicked(move |b| b.clipboard().set_text(&c.label()));
		let r = row.downgrade();
		close.connect_clicked(move |_| {
			if let Some(r) = r.upgrade() {
				r.set_visible(false);
			}
		});
		Self {
			row,
			text,
			command,
			copy,
			giac_checked: Cell::new(false),
		}
	}

	fn show(&self, text: &str, command: Option<&str>) {
		self.text.set_label(text);
		self.command.set_label(command.unwrap_or_default());
		self.command.set_visible(command.is_some());
		self.copy.set_visible(command.is_some());
		self.row.set_visible(true);
	}
}

/// A typed Zoom or Boldness as TI reads it: an optional `%`, rounded, kept in `range`. `None` keeps the value.
fn typed_percent(text: &str, range: (u32, u32)) -> Option<u32> {
	let t = text.trim();
	let v: f32 = t.strip_suffix('%').unwrap_or(t).trim().parse().ok()?;
	// NaN gives 0 and infinity u32::MAX, as Java's Math.round; both end at a limit.
	Some((v.round() as u32).clamp(range.0, range.1))
}

/// The window size made to fit the smallest screen, less a panel and a title bar: GNOME and KDE keep a window
/// that opens wider than the screen as it is.
fn fit_screens((width, height): (i32, i32), screens: &[(i32, i32)]) -> (i32, i32) {
	screens
		.iter()
		.fold((width, height), |(w, h), &(sw, sh)| (w.min(sw), h.min(sh - 64)))
}

/// How far left of the pointer a drag of `p` puts the divider: GTK before 4.18 counts the 6 pixels beside a narrow
/// handle, where it can be grabbed too, as part of the handle.
fn drag_error(p: &gtk::Paned) -> i32 {
	let dragged = p
		.observe_controllers()
		.iter::<glib::Object>()
		.flatten()
		.any(|c| c.downcast_ref::<gtk::GestureDrag>().is_some_and(|g| g.is_active()));
	if dragged && (gtk::major_version(), gtk::minor_version()) < (4, 18) {
		6
	} else {
		0
	}
}

fn place_text(w: &Window, p: &Place) -> String {
	match p {
		Place::Computer(path) => path.display().to_string(),
		Place::Handheld { port, path } => format!("{}:{path}", w.handheld_label(port)),
	}
}

impl Window {
	/// Build the main window.
	pub fn new(app: &gtk::Application, backend: Arc<dyn Backend>) -> Window {
		let config = Rc::new(RefCell::new(Config::load()));
		super::mathview::set_faint_fields(config.borrow().faint_template_fields());
		nspire_cas::compat::set(config.borrow().ti_compatibility());
		let screens = gdk::Display::default().map(|d| {
			d.monitors()
				.iter::<gdk::Monitor>()
				.filter_map(Result::ok)
				.map(|m| (m.geometry().width(), m.geometry().height()))
				.collect::<Vec<_>>()
		});
		let (width, height) = fit_screens(config.borrow().window_size(), &screens.unwrap_or_default());
		let win = gtk::ApplicationWindow::builder()
			.application(app)
			.title(super::NAME)
			.default_width(width)
			.default_height(height)
			.build();

		let recent_menu = gio::Menu::new();
		let docs_menu = gio::Menu::new();
		let tiles_menu = section(&[item("Show Documents in Tiles", "win.tiles", None)]);
		let menubar = super::menubar::new(&Self::menubar(&recent_menu, &docs_menu, &tiles_menu));

		// In a narrow window the page arrows go first (the page's own tab bar has them), then Document Preview and
		// Cut, Copy, Paste: the menus have them all.
		let toolbar = FitRow::default();
		toolbar.add_css_class("toolbar");
		let file = tool_group(false);
		file.append(&split_button(
			&tool_button("nspire-document-new-symbolic", "New document", "win.new"),
			"New document",
			&Self::new_menu(),
		));
		file.append(&tool_button(
			"nspire-document-open-symbolic",
			"Opens a document",
			"win.open",
		));
		file.append(&tool_button(
			"nspire-document-save-symbolic",
			"Saves a document",
			"win.save",
		));
		toolbar.append(&file, 0);
		let steps = tool_group(true);
		steps.append(&tool_button("nspire-undo-symbolic", "Undo", "win.undo"));
		steps.append(&tool_button("nspire-redo-symbolic", "Redo", "win.redo"));
		toolbar.append(&steps, 1);
		let clip = tool_group(false);
		clip.append(&tool_button("nspire-cut-symbolic", "Cut", "win.cut"));
		clip.append(&tool_button("nspire-copy-symbolic", "Copy", "win.copy"));
		clip.append(&tool_button("nspire-paste-symbolic", "Paste", "win.paste"));
		toolbar.append(&clip, 3);
		let insert_label = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		insert_label.append(&gtk::Image::from_icon_name("nspire-insert-symbolic"));
		insert_label.append(&gtk::Label::new(Some("Insert")));
		let page = tool_group(true);
		page.append(
			&gtk::MenuButton::builder()
				.child(&insert_label)
				.menu_model(&Self::insert_menu())
				.tooltip_text("Insert")
				.has_frame(false)
				.build(),
		);
		page.append(
			&gtk::Button::builder()
				.label("var")
				.tooltip_text("Opens Variables menu")
				.action_name("win.variables")
				.css_classes(["flat"])
				.focus_on_click(false)
				.build(),
		);
		page.append(
			&gtk::MenuButton::builder()
				.icon_name("nspire-page-layout-symbolic")
				.menu_model(&Self::layout_menu())
				.tooltip_text("Page Layout")
				.has_frame(false)
				.build(),
		);
		toolbar.append(&page, 0);
		let capture = tool_group(true);
		let capture_menu = section(&[
			item("Capture Page", "win.capture-page", Some("<Control>j")),
			item("Capture Selected Handheld", "win.capture", None),
		]);
		capture.append(&split_button(
			&tool_button("nspire-camera-symbolic", "Take Screen Capture", "win.capture-page"),
			"Take Screen Capture",
			&capture_menu,
		));
		toolbar.append(&capture, 2);
		let arrows = tool_group(true);
		arrows.append(&tool_button(
			"nspire-previous-symbolic",
			"Go to previous page",
			"win.prev-page",
		));
		arrows.append(&tool_button("nspire-next-symbolic", "Go to next page", "win.next-page"));
		toolbar.append(&arrows, 5);
		// TI's Document Preview at the right end: handheld picture, text and ▾.
		let preview_label = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		preview_label.append(&gtk::Image::from_icon_name("nspire-handheld-symbolic"));
		preview_label.append(&gtk::Label::new(Some("Document Preview")));
		toolbar.append(
			&gtk::MenuButton::builder()
				.child(&preview_label)
				.menu_model(&Self::preview_menu())
				.tooltip_text("Select document preview.")
				.has_frame(false)
				.halign(gtk::Align::End)
				.hexpand(true)
				.build(),
			4,
		);

		let computer = Pane::new(Side::Computer, "Computer", &options_menu(Side::Computer));
		let handheld = Pane::new(Side::Handheld, "Connected Handhelds", &options_menu(Side::Handheld));
		let explorer = gtk::Box::new(gtk::Orientation::Vertical, 4);
		explorer.set_homogeneous(true);
		explorer.set_vexpand(true);
		explorer.set_margin_top(4);
		explorer.append(&computer.root);
		explorer.append(&handheld.root);

		let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 0);
		let header = gtk::Label::new(Some("Documents Toolbox"));
		header.add_css_class("toolbox-header");
		// At fixed places: a tab that needs a wider sidebar must not move the buttons under the pointer.
		let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 20);
		tabs.set_widget_name("toolbox-tabs");
		tabs.add_css_class("toolbox-tabs");
		let tools = gtk::Box::new(gtk::Orientation::Vertical, 2);
		tools.set_margin_top(4);
		let sorter = gtk::ListBox::new();
		sorter.add_css_class("page-sorter");
		sorter.update_property(&[gtk::accessible::Property::Label("Page Sorter")]);
		sorter.set_placeholder(Some(&super::utilities::no_document()));
		let toolbox = gtk::Stack::new();
		toolbox.set_widget_name("toolbox");
		toolbox.set_vexpand(true);
		// Each tab is as wide as its contents, and scrolls sideways where a narrow window leaves it less.
		let tab = |child: &gtk::Widget, name: &str| {
			let scroll = gtk::ScrolledWindow::builder()
				.child(child)
				.propagate_natural_width(true)
				.build();
			toolbox.add_named(&scroll, Some(name));
		};
		tab(tools.upcast_ref(), "tools");
		tab(sorter.upcast_ref(), "sorter");
		let keypad = super::keypad::Keypad::new(&config.borrow().keypad_faceplate());
		tab(keypad.root.upcast_ref(), "keypad");
		// Libraries ▸ Current Problem reads the current tab's problem once the window exists.
		let this: Rc<RefCell<Option<WeakWindow>>> = Rc::default();
		let t = this.clone();
		let utilities =
			super::utilities::pane(move || t.borrow().as_ref().and_then(WeakWindow::upgrade)?.current_tab());
		tab(utilities.upcast_ref(), "utilities");
		toolbox.add_named(&explorer, Some("explorer"));
		let mut toolbox_tabs: Vec<(&'static str, gtk::ToggleButton)> = Vec::new();
		for (name, icon, tip) in [
			("tools", "nspire-tools-symbolic", "Document Tools"),
			("sorter", "nspire-page-sorter-symbolic", "Page Sorter"),
			("keypad", "nspire-keypad-symbolic", "Keypad"),
			("utilities", "nspire-utilities-symbolic", "Utilities"),
			("explorer", "nspire-explorer-symbolic", "Content Explorer"),
		] {
			let b = gtk::ToggleButton::builder()
				.icon_name(icon)
				.tooltip_text(tip)
				.css_classes(["flat"])
				.build();
			if let Some((_, first)) = toolbox_tabs.first() {
				b.set_group(Some(first));
			}
			let stack = toolbox.clone();
			b.connect_toggled(move |b| {
				if b.is_active() {
					stack.set_visible_child_name(name);
				}
			});
			tabs.append(&b);
			toolbox_tabs.push((name, b));
		}
		if let Some((_, b)) = toolbox_tabs.last() {
			b.set_active(true);
		}
		sidebar.append(&header);
		sidebar.append(&tabs);
		sidebar.append(&toolbox);

		let notebook = gtk::Notebook::builder()
			.tab_pos(gtk::PositionType::Bottom)
			.scrollable(true)
			.build();
		// On the first and the last page the actions of these keys are off, and GTK would open another document.
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		keys.connect_key_pressed(|_, key, _, state| {
			let pages = matches!(key, gdk::Key::Page_Up | gdk::Key::Page_Down);
			if pages && state.contains(gdk::ModifierType::CONTROL_MASK) {
				glib::Propagation::Stop
			} else {
				glib::Propagation::Proceed
			}
		});
		notebook.add_controller(keys);
		// TI's ≡ at the right end of the document tabs: the open documents.
		notebook.set_action_widget(
			&gtk::MenuButton::builder()
				.icon_name("nspire-list-symbolic")
				.menu_model(&docs_menu)
				.tooltip_text("Show List")
				.has_frame(false)
				.build(),
			gtk::PackType::End,
		);
		let handheld_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
		let page_scroll = gtk::ScrolledWindow::builder().child(&handheld_page).build();
		notebook.append_page(&page_scroll, Some(&gtk::Label::new(Some("Handheld"))));
		let tiles = super::tiles::Tiles::default();
		let work = gtk::Stack::new();
		work.add_named(&notebook, Some("tabs"));
		work.add_named(&tiles.root, Some("tiles"));

		let paned = gtk::Paned::builder()
			.orientation(gtk::Orientation::Horizontal)
			.start_child(&sidebar)
			.end_child(&work)
			.resize_start_child(false)
			.shrink_start_child(false)
			.position(config.borrow().sidebar_width())
			.vexpand(true)
			.build();

		let zoom = StatusCombo::new(&zoom_menu(), "Zoom", "win.zoom", ZOOM_RANGE);
		let zoom_fit = gtk::ToggleButton::builder()
			.icon_name("nspire-zoom-fit-symbolic")
			.action_name("win.zoom-fit")
			.tooltip_text("Zoom to Fit")
			.css_classes(["flat", "status-button"])
			.build();
		let boldness = StatusCombo::new(&boldness_menu(), "Boldness", "win.boldness", BOLDNESS);
		let (size, page, settings, angle) = (
			gtk::Label::new(None),
			gtk::Label::new(None),
			gtk::Label::new(Some("Settings")),
			gtk::Label::new(None),
		);
		settings.set_widget_name("status-settings");
		let compat = gtk::Button::builder()
			.label("TI compatibility mode")
			.name("status-ti-compatibility")
			.tooltip_text("Some answers are wrong, as in the TI-Nspire software. Click to open Preferences.")
			.action_name("win.preferences")
			.css_classes(["flat", "status-button"])
			.can_shrink(true)
			.build();
		let compat = status_part(&compat);
		compat.set_visible(config.borrow().ti_compatibility());
		let zoom_part = status_part(&gtk::Label::new(Some("Zoom:")));
		zoom_part.append(&zoom.root);
		zoom_part.append(&status_step("\u{2212}", "Zoom Out", "win.zoom-out"));
		zoom_part.append(&status_step("+", "Zoom In", "win.zoom-in"));
		zoom_part.append(&zoom_fit);
		let boldness_part = status_part(&gtk::Label::new(Some("Boldness:")));
		boldness_part.append(&boldness.root);
		boldness_part.append(&status_step("\u{2212}", "Less Bold", "win.boldness-down"));
		boldness_part.append(&status_step("+", "Bolder", "win.boldness-up"));
		let (battery, storage) = (gtk::Label::new(None), gtk::Label::new(None));
		storage.set_tooltip_text(Some("Space used of the storage capacity"));
		let status = Status {
			row: FitRow::default(),
			doc_parts: [
				status_part(&size),
				status_part(&page),
				status_part(&settings),
				status_part(&angle),
				zoom_part.clone(),
				boldness_part.clone(),
			],
			size,
			page,
			settings,
			angle,
			compat,
			zoom,
			zoom_part,
			boldness,
			boldness_part,
			handheld: gtk::Label::builder()
				.xalign(0.0)
				.ellipsize(gtk::pango::EllipsizeMode::End)
				.margin_end(8)
				.build(),
			info_parts: [status_part(&battery), status_part(&storage)],
			battery,
			storage,
		};
		// TI opens the document settings on a double-click only.
		let open = gtk::GestureClick::new();
		open.connect_pressed(|g, n, _, _| {
			if let Some(w) = g.widget().filter(|_| n == 2) {
				let _ = w.activate_action("win.document-settings", None);
			}
		});
		status.settings.add_controller(open);
		// The handheld under the sidebar, where TI's bar is empty, and the document's parts under the work area.
		let statusbar = status.row.clone();
		statusbar.add_css_class("statusbar");
		statusbar.append(&status.handheld, 0);
		statusbar.append(&status.info_parts[0], 7);
		statusbar.append(&status.info_parts[1], 8);
		// Zoom and Boldness get their levels with the preview (`zoom_shown`): TI greys the one that does not apply.
		for (part, level) in status.doc_parts.iter().zip([5, 0, 2, 1, 0, 6]) {
			part.set_visible(false);
			statusbar.append(part, level);
			if part.last_child().as_ref() == Some(status.angle.upcast_ref()) {
				statusbar.append(&status.compat, 0);
			}
		}

		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.append(&menubar);
		root.append(&toolbar);
		let notice = Notice::new();
		root.append(&notice.row);
		root.append(&paned);
		root.append(&statusbar);
		let overlay = gtk::Overlay::new();
		overlay.set_child(Some(&root));
		let toast = Self::build_toast();
		overlay.add_overlay(&toast.widget);
		win.set_child(Some(&overlay));

		let captures = Captures::new(app, config.clone());
		let w = Window(Rc::new(Inner {
			win,
			backend,
			config,
			computer,
			handheld,
			active: Cell::new(Side::Computer),
			handhelds: RefCell::new(Vec::new()),
			workers: RefCell::new(HashMap::new()),
			connectivity: Cell::new(true),
			notice,
			clipboard: RefCell::new(Vec::new()),
			page_clip: RefCell::new(None),
			problem_clip: RefCell::new(None),
			app_clip: RefCell::new(None),
			sorter_focus: Cell::new(false),
			files_focus: Cell::new(false),
			notebook,
			work,
			tiles,
			tiles_menu,
			handheld_page,
			docs: RefCell::new(Vec::new()),
			scratchpad: RefCell::new(None),
			last_document: RefCell::new(None),
			untitled: Cell::new(0),
			status,
			toast,
			captures,
			sidebar,
			toolbox,
			toolbox_tabs,
			tools,
			tools_shown: RefCell::default(),
			keypad,
			utilities,
			sorter,
			filling_sorter: Cell::new(false),
			sidebar_width: Cell::new(paned.position()),
			paned,
			recent_menu,
			docs_menu,
			actions: RefCell::new(HashMap::new()),
			closing: Cell::new(false),
			asking: Cell::new(false),
			held: Cell::new(None),
		}));
		w.setup_actions();
		w.keypad.attach(&w);
		// The page layout and preview keys; ui::set_accels holds the others.
		for (action, keys) in [
			("win.group", &["<Control>4"][..]),
			("win.ungroup", &["<Control>6"]),
			("win.python-check", &["<Control>b"]),
			("win.variables", &["<Control>l"]),
			("win.data-capture", &["<Control>period"]),
			("win.preview::handheld", &["<Alt><Shift>h"]),
			("win.preview::computer", &["<Alt><Shift>c"]),
		] {
			app.set_accels_for_action(action, keys);
		}
		w.setup_panes(&explorer);
		w.setup_toast_actions();
		w.setup_window_signals();
		let ti_only = w.config.borrow().ti_only();
		*this.borrow_mut() = Some(w.downgrade());
		w.set_filter(ti_only);
		w.rebuild_recent_menu();
		let start = w.config.borrow().computer_folder();
		w.navigate(&w.computer, Location::Folder(Place::Computer(start)));
		w.navigate(&w.handheld, Location::Handhelds);
		w.refresh_status();
		w.start_discovery();
		w
	}

	/// A weak handle.
	pub fn downgrade(&self) -> WeakWindow {
		WeakWindow(Rc::downgrade(&self.0))
	}

	/// Show the window, with the keyboard in the file list.
	pub fn present(&self) {
		self.win.present();
		self.focus_explorer();
	}

	/// Give the keyboard to the active list of the Content Explorer while no document is shown.
	fn focus_explorer(&self) {
		if self.toolbox_page().as_deref() == Some("explorer") && self.current_tab().is_none() {
			self.active_pane().take_focus();
		}
	}

	/// TI's Insert menu, as far as the editor has the applications.
	fn insert_menu() -> gio::Menu {
		let python = section(&[
			item("New...", "win.insert-python", None),
			item("Open...", "win.python-open", None),
			item("Shell", "win.insert-shell", None),
		]);
		let py = gio::Menu::new();
		py.append_submenu(
			Some("Program Editor"),
			&section(&[
				item("New...", "win.insert-program", None),
				item("Open...", "win.program-open", None),
				item("Import...", "win.program-import", None),
				item("View...", "win.program-view", None),
			]),
		);
		py.append_submenu(
			Some("Script Editor"),
			&section(&[
				item("Insert Script", "win.insert-script", None),
				item("Edit Script", "win.edit-script", None),
			]),
		);
		py.append_submenu(Some("Python"), &python);
		menu(&[
			section(&[
				item("Problem", "win.insert-problem", None),
				item("Page", "win.insert-page", Some("<Control>i")),
			]),
			section(&[
				item("Calculator", "win.insert-calculator", None),
				item("Graphs", "win.insert-graphs", None),
				item("Geometry", "win.insert-geometry", None),
				item("Lists & Spreadsheet", "win.insert-lists", None),
				item("Data & Statistics", "win.insert-datastats", None),
				item("Notes", "win.insert-notes", None),
				item("Vernier DataQuest\u{2122}", "win.insert-dataquest", None),
				item("Widget", "win.insert-widget", None),
			]),
			section(&[item("Image...", "win.insert-image", None)]),
			py,
		])
	}

	/// The keypad's `doc` popup: TI's Documents menu, made of the menu bar's File, Edit, View and Insert, the
	/// Page Layout menu and Document Settings; the Scratchpad's items with it.
	pub(super) fn doc_menu(&self) -> gio::Menu {
		let bar = Self::menubar(&self.recent_menu, &self.docs_menu, &self.tiles_menu);
		let m = gio::Menu::new();
		for i in 0..bar.n_items() {
			let label = bar
				.item_attribute_value(i, gio::MENU_ATTRIBUTE_LABEL, Some(glib::VariantTy::STRING))
				.and_then(|v| v.get::<String>())
				.unwrap_or_default();
			if let Some(sub) = bar
				.item_link(i, gio::MENU_LINK_SUBMENU)
				.filter(|_| ["File", "Edit", "View", "Insert"].contains(&label.replace('_', "").as_str()))
			{
				m.append_submenu(Some(&label.replace('_', "")), &sub);
			}
		}
		m.append_submenu(Some("Page Layout"), &Self::layout_menu());
		m.append(Some("Document Settings..."), Some("win.document-settings"));
		if self.current_tab().is_some_and(|t| self.is_scratchpad(&t)) {
			m.append(Some("Save to Document..."), Some("win.save"));
			m.append(Some("Clear Scratchpad"), Some("win.clear-scratchpad"));
		}
		m
	}

	/// Edit ▸ Page Layout: TI's eight layouts (TI's menu shows them as pictures), then TI's other items.
	fn layout_menu() -> gio::Menu {
		let select = gio::Menu::new();
		let layouts: Vec<gio::MenuItem> = LAYOUTS
			.iter()
			.map(|(action, label, _)| item(label, &format!("win.{action}"), None))
			.collect();
		select.append_submenu(Some("Select Layout"), &section(&layouts));
		menu(&[
			select,
			section(&[
				item("Select Application", "win.select-app", Some("<Control>k")),
				item("Swap Application", "win.swap-app", None),
				item("Delete Application", "win.delete-app", None),
				item("Delete Page", "win.delete-page", None),
			]),
			section(&[
				item("Group", "win.group", Some("<Control>4")),
				item("Ungroup", "win.ungroup", Some("<Control>6")),
			]),
		])
	}

	/// File's two New items, also the toolbar New's ▾.
	fn new_menu() -> gio::Menu {
		section(&[
			item(
				"New TI-Nspire\u{2122} Document - Handheld Page Size",
				"win.new-handheld",
				None,
			),
			item(
				"New TI-Nspire\u{2122} Document - Computer Page Size",
				"win.new-computer",
				None,
			),
		])
	}

	/// View ▸ Document Preview, also the toolbar's Document Preview ▾.
	fn preview_menu() -> gio::Menu {
		section(&[
			item("Handheld", "win.preview::handheld", Some("<Alt><Shift>h")),
			item("Computer", "win.preview::computer", Some("<Alt><Shift>c")),
		])
	}

	fn menubar(recent: &gio::Menu, docs: &gio::Menu, tiles: &gio::Menu) -> gio::Menu {
		let settings = section(&[
			item("Document Settings...", "win.document-settings", None),
			item("Keypad Options...", "win.keypad-options", None),
			item("Preview Settings...", "win.preview-settings", None),
			item("Page size Settings...", "win.page-size-settings", None),
			item("Preferences...", "win.preferences", None),
		]);
		let file_settings = gio::Menu::new();
		file_settings.append_submenu(Some("Settings"), &settings);
		let file_recent = gio::Menu::new();
		file_recent.append_submenu(Some("Recent Documents"), recent);
		let file_convert = gio::Menu::new();
		file_convert.append_submenu(
			Some("Convert to"),
			&section(&[
				item(
					"TI-Nspire\u{2122} Document - Handheld Page Size",
					"win.convert-handheld",
					None,
				),
				item(
					"TI-Nspire\u{2122} Document - Computer Page Size",
					"win.convert-computer",
					None,
				),
			]),
		);
		let file_new = Self::new_menu();
		file_new.append_item(&item("Open Document...", "win.open", Some("<Control>o")));
		file_new.append_item(&item("Close", "win.close-document", Some("<Control>w")));
		let file = menu(&[
			file_new,
			section(&[
				item("Save Document", "win.save", Some("<Control>s")),
				item("Save As...", "win.save-as", None),
				item("Save to Handheld...", "win.save-to-handheld", None),
			]),
			file_convert,
			section(&[item("Print...", "win.print", Some("<Control>p"))]),
			file_settings,
			section(&[item("View Copyright Information", "win.copyright", None)]),
			file_recent,
			section(&[item("Exit", "win.quit", Some("<Alt>F4"))]),
		]);
		let layout = gio::Menu::new();
		layout.append_submenu(Some("Page Layout"), &Self::layout_menu());
		layout.append_submenu(
			Some("Color"),
			&super::editor::calc_menu(crate::model::mathbox::COLOR, "calc-menu"),
		);
		let edit = menu(&[
			section(&[
				item("Undo", "win.undo", Some("<Control>z")),
				item("Redo", "win.redo", Some("<Control>y")),
			]),
			section(&[
				item("Cut", "win.cut", Some("<Control>x")),
				item("Copy", "win.copy", Some("<Control>c")),
				item("Paste", "win.paste", Some("<Control>v")),
			]),
			section(&[
				item("Rename", "win.rename", Some("F2")),
				item("Delete", "win.delete", Some("Delete")),
			]),
			layout,
		]);
		let filter = gio::Menu::new();
		filter.append_submenu(Some("Filter by"), &filter_menu());
		let preview = gio::Menu::new();
		preview.append_submenu(Some("Document Preview"), &Self::preview_menu());
		let zoom = gio::Menu::new();
		zoom.append_submenu(Some("Zoom"), &zoom_menu());
		let view = menu(&[
			preview,
			zoom,
			section(&[
				item("Previous Page", "win.prev-page", Some("<Control>Page_Up")),
				item("Next Page", "win.next-page", Some("<Control>Page_Down")),
			]),
			filter,
		]);
		let capture = gio::Menu::new();
		capture.append_submenu(
			Some("Screen Capture"),
			&section(&[
				item("Capture Page", "win.capture-page", Some("<Control>j")),
				item("Capture Selected Handheld", "win.capture", None),
			]),
		);
		let tools = menu(&[
			capture,
			section(&[
				item("Variables...", "win.variables", Some("<Control>l")),
				item("Refresh Libraries", "win.refresh-libraries", None),
				item("Install OS", "win.install-os", None),
				item("Handheld Information...", "win.handheld-info", None),
			]),
		]);
		let window = menu(&[
			section(&[item("Reset Workspace Layout", "win.reset-layout", None)]),
			section(&[
				item("Document Tools", "win.show-tools", None),
				item("Page Sorter", "win.show-sorter", None),
				item("Keypad", "win.show-keypad", None),
				item("Utilities", "win.show-utilities", None),
				item("Content Explorer", "win.show-explorer", None),
			]),
			section(&[item("Autohide Documents Toolbox", "win.autohide", None)]),
			tiles.clone(),
			section(&[item("Screen Capture Window", "win.capture-window", None)]),
			docs.clone(),
		]);
		let help = menu(&[
			section(&[
				item("Nspire Desktop Help", "win.help", Some("F1")),
				item("Keyboard Shortcuts", "win.shortcuts", Some("<Control>question")),
			]),
			section(&[item("Visit education.ti.com", "win.visit-ti", None)]),
			section(&[item("Check for OS Updates", "win.check-os-update", None)]),
			section(&[item("About Nspire Desktop", "win.about", None)]),
		]);
		let bar = gio::Menu::new();
		for (label, m) in [
			("_File", file),
			("_Edit", edit),
			("_View", view),
			("_Insert", Self::insert_menu()),
			("_Tools", tools),
			("_Window", window),
			("_Help", help),
		] {
			bar.append_submenu(Some(label), &m);
		}
		bar
	}

	fn build_toast() -> Toast {
		let widget = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		widget.add_css_class("toast");
		widget.set_halign(gtk::Align::End);
		widget.set_valign(gtk::Align::End);
		widget.set_margin_end(12);
		widget.set_margin_bottom(36);
		widget.set_visible(false);
		let icon = gtk::Image::from_icon_name("nspire-camera-symbolic");
		let text = gtk::Label::new(Some("Screen Capture taken."));
		text.set_markup("<b>Screen Capture taken.</b>");
		let view = gtk::Button::builder()
			.label("View it.")
			.action_name("win.capture-window")
			.focus_on_click(false)
			.build();
		view.add_css_class("link");
		view.add_css_class("flat");
		let close = gtk::Button::builder()
			.icon_name("window-close-symbolic")
			.action_name("win.hide-toast")
			.focus_on_click(false)
			.valign(gtk::Align::Start)
			.css_classes(["flat", "circular"])
			.tooltip_text("Close")
			.build();
		widget.append(&icon);
		widget.append(&text);
		widget.append(&view);
		widget.append(&close);
		Toast {
			widget,
			timer: RefCell::new(None),
		}
	}

	fn setup_toast_actions(&self) {
		self.add_action("hide-toast", |w| w.hide_toast());
	}

	/// Whether the capture popup is showing.
	pub fn toast_visible(&self) -> bool {
		self.toast.widget.is_visible()
	}

	fn show_toast(&self) {
		self.toast.widget.set_visible(true);
		if let Some(t) = self.toast.timer.borrow_mut().take() {
			t.remove();
		}
		let weak = self.downgrade();
		let id = glib::timeout_add_local_once(std::time::Duration::from_secs(6), move || {
			if let Some(w) = weak.upgrade() {
				w.toast.timer.borrow_mut().take();
				w.hide_toast();
			}
		});
		*self.toast.timer.borrow_mut() = Some(id);
	}

	/// Hide the capture popup; it lies over the page, so before a picture of it.
	pub fn hide_toast(&self) {
		if let Some(t) = self.toast.timer.borrow_mut().take() {
			t.remove();
		}
		// GTK would give the keyboard of its buttons to the first one of the toolbar.
		let inside = GtkWindowExt::focus(&self.win).is_some_and(|f| f.is_ancestor(&self.toast.widget));
		self.toast.widget.set_visible(false);
		if inside && let Some(t) = self.current_tab() {
			t.focus_page();
		}
	}

	/// Register `win.<name>`; the closure gets the window.
	fn add_action(&self, name: &'static str, f: impl Fn(&Window) + 'static) -> gio::SimpleAction {
		let a = gio::SimpleAction::new(name, None);
		let weak = self.downgrade();
		a.connect_activate(move |_, _| {
			if let Some(w) = weak.upgrade() {
				f(&w);
			}
		});
		self.win.add_action(&a);
		self.actions.borrow_mut().insert(name, a.clone());
		a
	}

	/// Run an async task with the window.
	pub fn spawn<F: std::future::Future<Output = ()> + 'static>(&self, f: impl FnOnce(Window) -> F) {
		glib::spawn_future_local(f(self.clone()));
	}

	/// Register a document action: the closure gets the window and the current tab.
	fn add_doc_action(&self, name: &'static str, f: impl Fn(&Window, &DocTab) + 'static) {
		self.add_action(name, move |w| {
			if let Some(t) = w.current_tab() {
				f(w, &t);
			}
		});
	}

	fn setup_document_actions(&self) {
		use nspire_doc::NewApp;
		self.add_action("new", |w| {
			w.new_document();
		});
		self.add_action("scratchpad", Window::toggle_scratchpad);
		self.add_action("scratchpad-calculate", |w| w.show_scratchpad(Some(0)));
		self.add_action("scratchpad-graph", |w| w.show_scratchpad(Some(1)));
		self.add_action("last-document", Window::show_last_document);
		self.add_action("clear-scratchpad", Window::clear_scratchpad);
		self.add_doc_action("save", |w, t| {
			let t = t.clone();
			w.spawn(|w| async move {
				ops::save(w, t, false).await;
			});
		});
		self.add_doc_action("save-as", |w, t| {
			let t = t.clone();
			w.spawn(|w| async move {
				ops::save(w, t, true).await;
			});
		});
		self.add_doc_action("document-settings", |_, t| docsettings::show(t));
		self.add_doc_action("undo", |w, t| w.keep_sorter(|| t.undo()));
		self.add_doc_action("redo", |w, t| w.keep_sorter(|| t.redo()));
		self.add_doc_action("prev-page", |_, t| t.step(-1));
		self.add_doc_action("next-page", |_, t| t.step(1));
		self.add_doc_action("insert-problem", |_, t| t.insert_problem());
		self.add_doc_action("insert-page", |_, t| t.insert_page());
		self.add_doc_action("insert-calculator", |_, t| t.insert_app(NewApp::Calculator));
		self.add_doc_action("insert-graphs", |_, t| t.insert_app(NewApp::Graphs));
		self.add_doc_action("insert-geometry", |_, t| t.insert_app(NewApp::Geometry));
		self.add_doc_action("insert-notes", |_, t| t.insert_app(NewApp::Notes));
		self.add_doc_action("insert-lists", |_, t| t.insert_app(NewApp::Lists));
		self.add_doc_action("insert-datastats", |_, t| t.insert_app(NewApp::DataStats));
		self.add_doc_action("insert-dataquest", |_, t| t.insert_app(NewApp::DataQuest));
		self.add_doc_action("insert-python", |w, t| {
			let t = t.clone();
			w.spawn(|_| python::new_program(t));
		});
		self.add_doc_action("python-open", |_, t| python::open_list(t));
		self.add_doc_action("insert-shell", |_, t| t.insert_app(NewApp::PythonShell));
		{
			use super::progactions::{What, run};
			for (name, what) in [
				("insert-program", What::New),
				("program-open", What::Open),
				("program-import", What::Import),
				("program-view", What::View),
			] {
				self.add_doc_action(name, move |w, t| {
					let t = t.clone();
					w.spawn(move |_| run(t, what));
				});
			}
		}
		self.add_doc_action("program-back", |_, t| super::progactions::go_back(t));
		self.add_doc_action("insert-script", |w, t| {
			let t = t.clone();
			w.spawn(|_| async move { _ = super::scripteditor::insert_script(t).await });
		});
		self.add_doc_action("edit-script", |_, t| _ = super::scripteditor::edit_script(t));
		self.add_doc_action("insert-widget", |w, t| {
			let t = t.clone();
			w.spawn(|_| super::widgets::insert_widget(t));
		});
		for (name, run) in [
			(
				"program-store",
				(|v| _ = v.check(true)) as fn(&super::program::ProgramView),
			),
			("program-check", |v| _ = v.check(false)),
			("program-run", |v| v.run()),
			("program-comment", |v| v.toggle_comment()),
			("program-find", |v| v.ask(super::program::Ask::Find)),
			("program-replace", |v| v.ask(super::program::Ask::Replace)),
			("program-line", |v| v.ask(super::program::Ask::Line)),
			("program-access", |v| v.ask(super::program::Ask::Access)),
			("program-rename", |v| v.ask(super::program::Ask::Rename)),
			("program-copy", |v| v.ask(super::program::Ask::Copy)),
			("program-close", |v| v.ask(super::program::Ask::Close)),
		] {
			self.add_doc_action(name, move |_, t| {
				if let Some(v) = t.program_view().0 {
					run(&v);
				}
			});
		}
		let insert = gio::SimpleAction::new("program-menu", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		insert.connect_activate(move |_, p| {
			let v = weak
				.upgrade()
				.and_then(|w| w.current_tab())
				.and_then(|t| t.program_view().0);
			if let (Some(v), Some(text)) = (v, p.and_then(glib::Variant::get::<String>)) {
				v.insert(&text);
			}
		});
		self.win.add_action(&insert);
		self.actions.borrow_mut().insert("program-menu", insert);
		self.add_doc_action("delete-page", |w, t| w.delete_page(t));
		self.add_action("new-computer", |w| {
			w.new_document_sized(nspire_doc::PageSize::Computer);
		});
		self.add_action("new-handheld", |w| {
			w.new_document_sized(nspire_doc::PageSize::Handheld);
		});
		self.add_action("keypad-options", prefs::keypad_options);
		self.add_action("preview-settings", prefs::preview_settings);
		self.add_action("page-size-settings", prefs::page_size_settings);
		let zoom = self.config.borrow().zoom();
		let state = zoom.map_or_else(|| "fit".to_owned(), |z| z.to_string());
		let zoom = gio::SimpleAction::new_stateful("zoom", Some(glib::VariantTy::STRING), &state.to_variant());
		let weak = self.downgrade();
		zoom.connect_activate(move |a, p| {
			let (Some(w), Some(v)) = (weak.upgrade(), p.and_then(glib::Variant::get::<String>)) else {
				return;
			};
			a.set_state(&v.to_variant());
			if let Some(fit) = w.actions.borrow().get("zoom-fit") {
				fit.set_state(&(v == "fit").to_variant());
			}
			let percent = v.parse().ok();
			w.config.borrow_mut().set_zoom(percent);
			for t in w.tabs() {
				t.set_zoom(percent);
			}
			w.zoom_shown();
		});
		self.win.add_action(&zoom);
		self.actions.borrow_mut().insert("zoom", zoom);
		// The status bar's − and + step 10 %, as TI's; the fit toggle keeps the zoom shown when it goes off.
		let shown = |w: &Window| w.current_tab().and_then(|t| t.zoom_shown()).unwrap_or(150);
		for (name, dir) in [("zoom-out", -1), ("zoom-in", 1)] {
			self.add_action(name, move |w| {
				w.activate_with("zoom", &step10(shown(w), dir, ZOOM_RANGE).to_string());
			});
		}
		let fit = gio::SimpleAction::new_stateful("zoom-fit", None, &zoom_fit_state(&state).to_variant());
		let weak = self.downgrade();
		fit.connect_activate(move |a, _| {
			if let Some(w) = weak.upgrade() {
				let on = a.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
				let to = if on { shown(&w).to_string() } else { "fit".to_owned() };
				w.activate_with("zoom", &to);
			}
		});
		self.win.add_action(&fit);
		self.actions.borrow_mut().insert("zoom-fit", fit);
		let boldness = gio::SimpleAction::new("boldness", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		boldness.connect_activate(move |_, p| {
			if let (Some(w), Some(v)) = (weak.upgrade(), p.and_then(|p| p.get::<String>()?.parse().ok())) {
				if let Some(t) = w.current_tab() {
					t.set_boldness(v);
				}
				w.zoom_shown();
			}
		});
		self.win.add_action(&boldness);
		self.actions.borrow_mut().insert("boldness", boldness);
		for (name, dir) in [("boldness-down", -1), ("boldness-up", 1)] {
			self.add_doc_action(name, move |w, t| {
				w.activate_with("boldness", &step10(t.boldness(), dir, BOLDNESS).to_string());
			});
		}
		// Tools ▸ Refresh Libraries: reads the library documents again; engines restart with them.
		self.add_action("refresh-libraries", |w| {
			crate::libraries::refresh();
			for t in w.tabs() {
				t.restart_cas();
			}
		});
		self.add_doc_action("cut-page", |w, t| w.cut_page(t));
		self.add_doc_action("copy-page", |w, t| w.copy_page(t));
		self.add_doc_action("paste-page", |w, t| w.paste_page(t));
		self.add_doc_action("cut-problem", |w, t| w.cut_problem(t));
		self.add_doc_action("copy-problem", |w, t| w.copy_problem(t));
		self.add_doc_action("delete-problem", |w, t| w.delete_problem(t));
		self.add_doc_action("rename-problem", |w, t| t.rename_problem(&w.sorter));
		for &(name, _, layout) in LAYOUTS {
			self.add_doc_action(name, move |_, t| t.select_layout(layout));
		}
		self.add_doc_action("select-app", |_, t| t.select_app());
		self.add_doc_action("swap-app", |_, t| t.swap_app());
		self.add_doc_action("delete-app", |_, t| t.delete_app());
		self.add_doc_action("group", |_, t| t.group());
		self.add_doc_action("ungroup", |_, t| t.ungroup());
		self.add_doc_action("convert-handheld", |_, t| t.convert(nspire_doc::PageSize::Handheld));
		self.add_doc_action("convert-computer", |_, t| t.convert(nspire_doc::PageSize::Computer));
		let preview =
			gio::SimpleAction::new_stateful("preview", Some(glib::VariantTy::STRING), &"handheld".to_variant());
		let weak = self.downgrade();
		preview.connect_activate(move |_, p| {
			let (Some(w), Some(v)) = (weak.upgrade(), p.and_then(glib::Variant::get::<String>)) else {
				return;
			};
			if let Some(t) = w.current_tab() {
				t.set_preview(if v == "computer" {
					nspire_doc::PageSize::Computer
				} else {
					nspire_doc::PageSize::Handheld
				});
			}
		});
		self.win.add_action(&preview);
		self.actions.borrow_mut().insert("preview", preview);
		self.add_doc_action("calc-clear-history", |_, t| {
			if let Some(v) = t.calc_view() {
				v.clear_history();
			}
		});
		self.add_doc_action("variables", |_, t| {
			if let Some(v) = t.calc_view() {
				v.show_variables();
			} else if let Some(v) = t.lists_view() {
				v.show_variables();
			} else if let Some(v) = t.geometry_view().or_else(|| t.graphs_view()?.figure()) {
				v.show_variables();
			}
		});
		self.add_doc_action("finance-solver", |_, t| {
			super::finance::show(t);
		});
		// Menu items the app does not have point here; it is never enabled.
		self.add_action("unavailable", |_| {});
		let item = gio::SimpleAction::new("calc-menu", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		item.connect_activate(move |_, p| {
			let (Some(t), Some(spec)) = (
				weak.upgrade().and_then(|w| w.current_tab()),
				p.and_then(glib::Variant::get::<String>),
			) else {
				return;
			};
			if let Some(v) = t.calc_view() {
				v.insert_item(&spec);
			} else if let Some(v) = t.notes_view() {
				v.insert_item(&spec);
			}
		});
		self.win.add_action(&item);
		self.actions.borrow_mut().insert("calc-menu", item);
		// `graphs-menu` runs any item; the items greyed by the page's state have one action each.
		let stateful = crate::model::graphsmenu::STATEFUL.map(|s| s.1);
		for name in std::iter::once("graphs-menu").chain(stateful) {
			let item = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
			let weak = self.downgrade();
			item.connect_activate(move |_, p| {
				let tab = weak.upgrade().and_then(|w| w.current_tab());
				let (Some(tab), Some(command)) = (tab, p.and_then(glib::Variant::str)) else {
					return;
				};
				super::graphmenu::used(command);
				if let Some(v) = tab.graphs_view() {
					v.menu(command);
				} else if let Some(v) = tab.geometry_view() {
					// The analytic window has a Graphs page's menu on its graphs; a picture is the page's.
					if let Some(g) = v.graphs().filter(|_| command != "select-image") {
						g.menu(command);
					} else {
						v.menu(command);
					}
				}
			});
			self.win.add_action(&item);
			self.actions.borrow_mut().insert(name, item);
		}
		let item = gio::SimpleAction::new("line-color", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		item.connect_activate(move |_, p| {
			let tab = weak.upgrade().and_then(|w| w.current_tab());
			let (Some(tab), Some(name)) = (tab, p.and_then(glib::Variant::str)) else {
				return;
			};
			if let Some(v) = tab.picked_figure() {
				v.set_colour(name, false);
			} else if let Some(v) = tab.page_graphs() {
				v.set_line_colour(name);
			} else if let Some(v) = tab.datastats_view() {
				v.set_colour(name, false);
			}
		});
		self.win.add_action(&item);
		self.actions.borrow_mut().insert("line-color", item);
		// `lists-menu` runs any item; the menu's items use one action per enable rule.
		for name in std::iter::once("lists-menu").chain(crate::model::lists::ACTIONS) {
			let item = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
			let weak = self.downgrade();
			item.connect_activate(move |_, p| {
				let tab = weak.upgrade().and_then(|w| w.current_tab());
				if let (Some(v), Some(command)) = (tab.and_then(|t| t.lists_view()), p.and_then(glib::Variant::str)) {
					v.menu(command);
				}
			});
			self.win.add_action(&item);
			self.actions.borrow_mut().insert(name, item);
		}
		let item = gio::SimpleAction::new("data-capture", None);
		let weak = self.downgrade();
		item.connect_activate(move |_, _| {
			if let Some(t) = weak.upgrade().and_then(|w| w.current_tab()) {
				super::lists::capture(&t, t.active_pane().problem, None);
			}
		});
		self.win.add_action(&item);
		self.actions.borrow_mut().insert("data-capture", item);
		let item = gio::SimpleAction::new("geometry-menu", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		item.connect_activate(move |_, p| {
			let tab = weak.upgrade().and_then(|w| w.current_tab());
			// The figure on a Graphs page has the menu of its objects.
			let view = tab.and_then(|t| t.geometry_view().or_else(|| t.graphs_view()?.figure()));
			if let (Some(v), Some(command)) = (view, p.and_then(glib::Variant::str)) {
				super::graphmenu::used(command);
				v.menu(command);
			}
		});
		self.win.add_action(&item);
		self.actions.borrow_mut().insert("geometry-menu", item);
		let item = gio::SimpleAction::new("threed-menu", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		item.connect_activate(move |_, p| {
			let tab = weak.upgrade().and_then(|w| w.current_tab());
			if let (Some(t), Some(command)) = (tab, p.and_then(glib::Variant::str)) {
				super::threed::menu(&t, command);
			}
		});
		self.win.add_action(&item);
		self.actions.borrow_mut().insert("threed-menu", item);
		let item = gio::SimpleAction::new("datastats-menu", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		item.connect_activate(move |_, p| {
			let tab = weak.upgrade().and_then(|w| w.current_tab());
			if let (Some(v), Some(command)) = (tab.and_then(|t| t.datastats_view()), p.and_then(glib::Variant::str)) {
				v.menu(command);
			}
		});
		self.win.add_action(&item);
		self.actions.borrow_mut().insert("datastats-menu", item);
		let item = gio::SimpleAction::new("question-menu", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		item.connect_activate(move |_, p| {
			let tab = weak.upgrade().and_then(|w| w.current_tab());
			if let (Some(t), Some(command)) = (tab, p.and_then(glib::Variant::str))
				&& let Some(v) = t.question_view()
			{
				super::question::menu(&t, &v, command);
			}
		});
		self.win.add_action(&item);
		self.actions.borrow_mut().insert("question-menu", item);
		let item = gio::SimpleAction::new("dataquest-menu", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		item.connect_activate(move |_, p| {
			let tab = weak.upgrade().and_then(|w| w.current_tab());
			if let (Some(v), Some(command)) = (tab.and_then(|t| t.dataquest_view()), p.and_then(glib::Variant::str)) {
				v.menu(command);
			}
		});
		self.win.add_action(&item);
		self.actions.borrow_mut().insert("dataquest-menu", item);
		let dialog = gio::SimpleAction::new("calc-dialog", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		dialog.connect_activate(move |_, p| {
			if let (Some(t), Some(id)) = (
				weak.upgrade().and_then(|w| w.current_tab()),
				p.and_then(glib::Variant::get::<String>),
			) {
				super::calc::open_dialog(&t, &id);
			}
		});
		self.win.add_action(&dialog);
		self.actions.borrow_mut().insert("calc-dialog", dialog);
		let var = gio::SimpleAction::new("calc-insert", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		var.connect_activate(move |_, p| {
			let (Some(field), Some(text)) = (
				weak.upgrade().and_then(|w| w.math_target()),
				p.and_then(glib::Variant::get::<String>),
			) else {
				return;
			};
			field.insert_text(&text);
			field.grab_focus();
		});
		self.win.add_action(&var);
		self.actions.borrow_mut().insert("calc-insert", var);
		let entry = gio::SimpleAction::new("catalog-insert", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		entry.connect_activate(move |_, p| {
			let (Some(field), Some(text)) = (
				weak.upgrade().and_then(|w| w.math_target()),
				p.and_then(glib::Variant::get::<String>),
			) else {
				return;
			};
			if field.is_editable() {
				field.put(|e| crate::model::calcmenu::apply(e, &crate::model::calcmenu::catalog_spec(&text)));
				field.grab_focus();
			}
		});
		self.win.add_action(&entry);
		self.actions.borrow_mut().insert("catalog-insert", entry);
		let template = gio::SimpleAction::new("math-template", Some(glib::VariantTy::INT32));
		let weak = self.downgrade();
		template.connect_activate(move |_, p| {
			let (Some(w), Some(index)) = (weak.upgrade(), p.and_then(glib::Variant::get::<i32>)) else {
				return;
			};
			let palette = nspire_math::edit::palette();
			let Some(t) = usize::try_from(index).ok().and_then(|i| palette.into_iter().nth(i)) else {
				return;
			};
			match t.wizard {
				None => {
					if let Some(field) = w.math_target() {
						field.insert_template(t.row, t.start);
						field.grab_focus();
					}
				}
				Some(wizard) => w.spawn(move |w| async move {
					if let Some((n, cols)) = super::mathview::wizard_size(&w.win, wizard).await
						&& let Some(field) = w.math_target()
					{
						field.insert_template(wizard.row(n, cols), 0);
						field.grab_focus();
					}
				}),
			}
		});
		self.win.add_action(&template);
		self.actions.borrow_mut().insert("math-template", template);
		self.add_doc_action("notes-math-box", |_, t| {
			if let Some(v) = t.notes_view() {
				v.insert_math_box();
			}
		});
		self.add_doc_action("notes-chem-box", |_, t| {
			if let Some(v) = t.notes_view() {
				v.insert_chem_box();
			}
		});
		self.add_doc_action("notes-slider", |_, t| {
			if let Some(v) = t.notes_view() {
				v.insert_slider();
			}
		});
		self.add_doc_action("notes-math-attributes", |_, t| {
			if let Some(v) = t.notes_view() {
				mathbox::show(t, &v);
			}
		});
		self.add_doc_action("notes-show-warning", |w, t| {
			if let Some(msg) = t.notes_view().and_then(|v| v.current_warnings()) {
				let win = w.win.clone();
				glib::spawn_future_local(async move {
					dialogs::ask(&win, dialogs::WARNING, &msg, &["OK"], 0).await;
				});
			}
		});
		self.add_doc_action("notes-show-error", |w, t| {
			if let Some(msg) = t.notes_view().and_then(|v| v.current_error()) {
				dialogs::show_error(w.win.upcast_ref(), msg);
			}
		});
		for (name, approx) in [("notes-evaluate", false), ("notes-approximate", true)] {
			self.add_doc_action(name, move |_, t| {
				if let Some(v) = t.notes_view() {
					v.evaluate_current(approx);
				}
			});
		}
		self.add_doc_action("notes-evaluate-replace", |_, t| {
			if let Some(v) = t.notes_view() {
				v.evaluate_replace();
			}
		});
		self.add_doc_action("notes-evaluate-selection", |_, t| {
			if let Some(v) = t.notes_view() {
				v.evaluate_selection(false);
			}
		});
		for (name, active) in [("notes-deactivate", false), ("notes-activate", true)] {
			self.add_doc_action(name, move |_, t| {
				if let Some(v) = t.notes_view() {
					v.set_active(active);
				}
			});
		}
		for (name, active) in [("notes-deactivate-all", false), ("notes-activate-all", true)] {
			self.add_doc_action(name, move |_, t| {
				if let Some(v) = t.notes_view() {
					v.set_all_active(active);
				}
			});
		}
		self.add_doc_action("insert-image", |w, t| {
			let t = t.clone();
			w.spawn(|_| notes::insert_image_dialog(t));
		});
		for (name, which) in [
			("notes-bold", "bold"),
			("notes-italic", "italic"),
			("notes-underline", "underline"),
			("notes-strike", "strike"),
			("notes-superscript", "superscript"),
			("notes-subscript", "subscript"),
		] {
			self.add_doc_action(name, move |_, t| {
				if let Some(v) = t.notes_view() {
					v.toggle(which);
				}
			});
		}
		for (name, a) in notes::actions(&self.downgrade()) {
			self.win.add_action(&a);
			self.actions.borrow_mut().insert(name, a);
		}
		self.add_doc_action("python-run", |_, t| {
			match t.python_view() {
				Some(v) => v.run(),
				// Ctrl+R in the Shell is Rerun Last Program.
				None => python::rerun(t),
			}
		});
		self.add_doc_action("python-reinit", |_, t| python::reinitialize(t));
		self.add_doc_action("python-check", |_, t| {
			if let Some(v) = t.python_view() {
				v.check_syntax();
			}
		});
		self.add_doc_action("python-go-shell", |_, t| {
			if let Some(v) = t.python_view() {
				v.go_to_shell();
			}
		});
		self.add_doc_action("python-install", |w, t| {
			let port = w.selected_handheld().or_else(|| {
				w.handheld_rows().into_iter().find_map(|r| match r.place {
					Place::Handheld { port, .. } => Some(port),
					Place::Computer(_) => None,
				})
			});
			if let Some(port) = port {
				let t = t.clone();
				w.spawn(|w| python::install_module(w, t, port));
			}
		});
		self.add_doc_action("python-rerun", |_, t| python::rerun(t));
		self.add_doc_action("python-clear-history", |_, t| python::clear_history(t));
		let var = gio::SimpleAction::new("python-var", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		var.connect_activate(move |_, p| {
			let (Some(t), Some(name)) = (
				weak.upgrade().and_then(|w| w.current_tab()),
				p.and_then(glib::Variant::get::<String>),
			) else {
				return;
			};
			python::insert_name(&t, &name);
		});
		self.win.add_action(&var);
		self.actions.borrow_mut().insert("python-var", var);
		let item = gio::SimpleAction::new("lua-menu", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		item.connect_activate(move |_, p| {
			let view = weak.upgrade().and_then(|w| w.current_tab()?.lua_view());
			if let (Some(v), Some(n)) = (view, p.and_then(glib::Variant::str)) {
				v.choose(n);
			}
		});
		self.win.add_action(&item);
		for (name, insert) in [
			("python-menu", python::insert_snippet as fn(&DocTab, &str)),
			("python-module", python::insert_module),
		] {
			let snippet = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
			let weak = self.downgrade();
			snippet.connect_activate(move |_, p| {
				let (Some(t), Some(template)) = (
					weak.upgrade().and_then(|w| w.current_tab()),
					p.and_then(glib::Variant::get::<String>),
				) else {
					return;
				};
				insert(&t, &template);
			});
			self.win.add_action(&snippet);
			self.actions.borrow_mut().insert(name, snippet);
		}
		let edit = gio::SimpleAction::new("python-edit", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		edit.connect_activate(move |_, p| {
			if let (Some(t), Some(what)) = (
				weak.upgrade().and_then(|w| w.current_tab()),
				p.and_then(glib::Variant::get::<String>),
			) {
				python::edit(&t, &what);
			}
		});
		self.win.add_action(&edit);
		self.actions.borrow_mut().insert("python-edit", edit);
		self.add_action("show-tools", |w| w.show_toolbox("tools"));
		self.add_action("go-to-tools", Self::go_to_tools);
		let keys = gtk::EventControllerKey::new();
		let weak = self.downgrade();
		keys.connect_key_pressed(move |_, key, _, state| {
			let plain = !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK);
			let taken = plain && weak.upgrade().is_some_and(|w| w.tools_key(key));
			if taken {
				glib::Propagation::Stop
			} else {
				glib::Propagation::Proceed
			}
		});
		self.tools.add_controller(keys);
		self.add_action("show-sorter", |w| w.show_toolbox("sorter"));
		self.add_action("show-keypad", |w| w.show_toolbox("keypad"));
		python::show_text_sizes(&self.config.borrow());
		let face = self.config.borrow().keypad_faceplate();
		let faceplate =
			gio::SimpleAction::new_stateful("keypad-faceplate", Some(glib::VariantTy::STRING), &face.to_variant());
		let weak = self.downgrade();
		faceplate.connect_activate(move |a, p| {
			let (Some(w), Some(id)) = (weak.upgrade(), p.and_then(glib::Variant::get::<String>)) else {
				return;
			};
			a.set_state(&id.to_variant());
			w.keypad.set_faceplate(&id);
			w.config.borrow_mut().set_keypad_faceplate(&id);
		});
		self.win.add_action(&faceplate);
		self.add_action("show-utilities", |w| w.show_toolbox("utilities"));
		let weak = self.downgrade();
		self.toolbox.connect_visible_child_name_notify(move |s| {
			if let Some(w) = weak
				.upgrade()
				.filter(|_| s.visible_child_name().as_deref() == Some("sorter"))
			{
				w.refresh_document_ui(true);
			}
		});
		if let Some(a) = self.sorter.adjustment() {
			let weak = self.downgrade();
			let draw = move |_: &gtk::Adjustment| {
				if let Some(w) = weak.upgrade()
					&& let Some(t) = w.current_tab()
				{
					t.draw_sorter(&w.sorter);
				}
			};
			a.connect_value_changed(draw.clone());
			a.connect_page_size_notify(draw);
		}
		let weak = self.downgrade();
		self.sorter.connect_row_selected(move |_, row| {
			let (Some(w), Some(row)) = (weak.upgrade(), row) else {
				return;
			};
			if w.filling_sorter.get() {
				return;
			}
			if let (Some(t), Some(page)) = (w.current_tab(), super::editor::row_page(row.upcast_ref())) {
				// GTK takes the keyboard from an open field next.
				t.flush();
				// The page gets a new row, but GTK still makes this one its cursor. So the change waits until GTK is
				// done, and comes before the next key, which would read a freed row.
				let row = row.clone();
				glib::idle_add_local_full(glib::Priority::HIGH, move || {
					t.go_to(page);
					w.focus_sorter();
					let _until_now = &row;
					glib::ControlFlow::Break
				});
			}
		});
		// Scoped to the sorter, like the Content Explorer's keys, so text fields keep theirs.
		let keys = gtk::ShortcutController::new();
		for (trigger, action) in super::help::SORTER_KEYS {
			keys.add_shortcut(gtk::Shortcut::new(
				gtk::ShortcutTrigger::parse_string(trigger),
				Some(gtk::NamedAction::new(action)),
			));
		}
		self.sorter.add_controller(keys);
		for (widget, sorter) in [
			(self.sorter.upcast_ref::<gtk::Widget>(), true),
			(self.work.upcast_ref(), false),
		] {
			let focus = gtk::EventControllerFocus::new();
			let weak = self.downgrade();
			focus.connect_enter(move |_| {
				if let Some(w) = weak.upgrade() {
					let files = w.files_focus.replace(false);
					if w.sorter_focus.replace(sorter) != sorter || files {
						w.update_actions();
					}
				}
			});
			widget.add_controller(focus);
		}
	}

	/// The document whose pages Edit ▸ Cut, Copy, Paste, Rename and Delete act on: the current one while the Page
	/// Sorter has the keyboard.
	fn sorter_tab(&self) -> Option<DocTab> {
		let shown = self.toolbox_page().as_deref() == Some("sorter");
		if self.sorter_focus.get() && shown {
			self.current_tab()
		} else {
			None
		}
	}

	/// The spreadsheet whose cells Edit ▸ Cut, Copy and Paste act on: the active one, unless files are selected in
	/// the Content Explorer beside it, which had the keyboard last.
	fn cells(&self) -> Option<super::lists::ListsView> {
		let files = self.files_focus.get()
			&& self.toolbox_page().as_deref() == Some("explorer")
			&& !self.active_pane().selected().is_empty();
		self.current_tab().filter(|_| !files)?.lists_view()
	}

	/// Give the keyboard to the Page Sorter's current page. `DocTab::draw_sorter` brings a new page into sight.
	pub fn focus_sorter(&self) {
		if let (Some(r), Some(a)) = (self.sorter.selected_row(), self.sorter.adjustment()) {
			let at = a.value();
			r.grab_focus();
			// Until the next layout the row has the place of the page before, and GTK scrolls there.
			a.set_value(at);
		}
	}

	/// Runs `step`, which makes the page anew and gives it the keyboard; the Page Sorter keeps it when it had it.
	fn keep_sorter(&self, step: impl FnOnce()) {
		let keep = self.sorter_tab().is_some();
		step();
		if keep {
			self.focus_sorter();
		}
	}

	fn copy_page(&self, t: &DocTab) {
		if let Some(clip) = t.copy_page() {
			*self.page_clip.borrow_mut() = Some(clip);
			self.problem_clip.take();
			self.update_actions();
		}
	}

	fn copy_problem(&self, t: &DocTab) {
		if let Some(clip) = t.copy_problem() {
			*self.problem_clip.borrow_mut() = Some(clip);
			self.page_clip.take();
			self.update_actions();
		}
	}

	fn delete_problem(&self, t: &DocTab) {
		self.keep_sorter(|| t.delete_problem());
	}

	fn cut_problem(&self, t: &DocTab) {
		if t.doc.borrow().problem_count() > 1 {
			self.copy_problem(t);
			self.delete_problem(t);
		}
	}

	/// The application Ctrl+C copied after Select Application, for Ctrl+V on an empty page of any document.
	pub fn app_clip(&self) -> Option<nspire_doc::AppClip> {
		self.app_clip.borrow().clone()
	}

	/// Whether Edit ▸ Paste puts the copied application on the current page: an empty page of an editable document.
	fn app_paste_target(&self) -> bool {
		self.app_clip.borrow().is_some() && self.current_tab().is_some_and(|t| t.pane_count() == 0)
	}

	/// Keep `app` for Ctrl+V.
	pub fn set_app_clip(&self, app: nspire_doc::AppClip) {
		*self.app_clip.borrow_mut() = Some(app);
		self.update_actions();
	}

	fn paste_page(&self, t: &DocTab) {
		let (page, problem) = (self.page_clip.borrow().clone(), self.problem_clip.borrow().clone());
		self.keep_sorter(|| match (page, problem) {
			(_, Some(clip)) => t.paste_problem(clip),
			(Some(clip), None) => t.paste_page(clip),
			(None, None) => {}
		});
	}

	fn delete_page(&self, t: &DocTab) {
		let (t, keep) = (t.clone(), self.sorter_focus.get());
		// Now, not in the next event: a drawn test that ends in between shows its own page.
		let gone = t.delete_page();
		self.spawn(move |w| async move {
			if !gone {
				t.delete_last_page().await;
			}
			if keep {
				w.focus_sorter();
			}
		});
	}

	fn cut_page(&self, t: &DocTab) {
		self.copy_page(t);
		self.delete_page(t);
	}

	fn setup_actions(&self) {
		self.add_action("open", |w| w.spawn(ops::open_dialog));
		self.add_action("close-document", |w| w.close_current_document());
		self.add_action("close-others", |w| w.close_documents(w.current_tab()));
		self.add_action("close-all", |w| w.close_documents(None));
		self.add_action("next-document", |w| w.step_document(1));
		self.add_action("previous-document", |w| w.step_document(-1));
		self.add_action("save-to-handheld", |w| w.spawn(ops::save_to_handheld));
		self.setup_document_actions();
		self.add_action("preferences", |w| {
			prefs::show(w);
		});
		self.add_action("quit", |w| w.win.close());
		let recent = gio::SimpleAction::new("open-recent", Some(glib::VariantTy::STRING));
		let weak = self.downgrade();
		recent.connect_activate(move |_, p| {
			if let (Some(w), Some(p)) = (weak.upgrade(), p.and_then(glib::Variant::get::<String>)) {
				w.open_computer_document(PathBuf::from(p));
			}
		});
		self.win.add_action(&recent);

		self.add_action("cut", |w| match (w.sorter_tab(), w.cells()) {
			(Some(t), _) => w.cut_page(&t),
			(None, Some(v)) => v.cut(),
			_ => {}
		});
		self.add_action("copy", |w| match (w.sorter_tab(), w.current_tab()) {
			(Some(t), _) => w.copy_page(&t),
			// After Select Application, Edit ▸ Copy copies the application, as Ctrl+C does.
			(None, Some(t)) if t.app_selected() => {
				if let Some(app) = t.copy_app() {
					w.set_app_clip(app);
				}
			}
			_ => match w.cells() {
				Some(v) => {
					v.copy();
				}
				None => w.copy_selection(),
			},
		});
		self.add_action("paste", |w| match (w.sorter_tab(), w.current_tab()) {
			(Some(t), _) => w.paste_page(&t),
			(None, Some(t)) if w.app_paste_target() => {
				if let Some(app) = w.app_clip() {
					t.paste_app(app);
				}
			}
			_ => match w.cells() {
				Some(v) => v.paste(),
				None => w.spawn(ops::paste),
			},
		});
		self.add_action("rename", |w| match w.sorter_tab() {
			Some(t) => t.rename_problem(&w.sorter),
			None => w.start_rename(),
		});
		self.add_action("delete", |w| match w.sorter_tab() {
			Some(t) => w.delete_page(&t),
			None => w.spawn(ops::delete),
		});
		self.add_action("ce-open", |w| {
			let p = w.active_pane();
			if let [row] = p.selected().as_slice() {
				w.open_row(&p, row);
			}
		});
		self.add_action("up", |w| w.up_a_level());
		self.add_action("new-folder", |w| w.spawn(ops::new_folder));
		self.add_action("select-all", |w| {
			w.active_pane().selection.select_all();
		});
		self.add_action("refresh", |w| {
			let p = w.active_pane();
			w.reload(&p);
		});
		self.add_action("save-to-computer", |w| w.spawn(ops::save_to_computer));

		let filter = gio::SimpleAction::new_stateful("filter", Some(glib::VariantTy::STRING), &"all".to_variant());
		let weak = self.downgrade();
		filter.connect_activate(move |_, p| {
			if let (Some(w), Some(v)) = (weak.upgrade(), p.and_then(glib::Variant::get::<String>)) {
				let on = v == "ti";
				w.config.borrow_mut().set_ti_only(on);
				w.set_filter(on);
			}
		});
		self.win.add_action(&filter);
		self.actions.borrow_mut().insert("filter", filter);

		self.add_action("capture", |w| w.spawn(ops::capture));
		self.add_doc_action("capture-page", |w, t| {
			w.hide_toast();
			let (w, tab) = (w.clone(), t.clone());
			super::print::after_paint(t.root.upcast_ref(), move || {
				tab.capture_page().map(|shot| w.add_capture(shot)).is_some()
			});
		});
		self.add_doc_action("copyright", |w, t| {
			super::copyright::show(&w.win, &t.doc.borrow().rights());
		});
		self.add_doc_action("print", |w, t| {
			let t = t.clone();
			w.spawn(|w| async move {
				super::print::print(w, t, None).await;
			});
		});
		self.add_action("install-os", |w| {
			if let Some(port) = w.selected_handheld() {
				w.spawn(|w| osinstall::install(w, port, None));
			}
		});
		self.add_action("check-os-update", |w| {
			if let Some(port) = w.selected_handheld() {
				w.spawn(|w| osinstall::check_for_update(w, port));
			}
		});
		self.add_action("handheld-info", |w| {
			if let Some(i) = w.selected_handheld().and_then(|p| w.handheld_info(&p)) {
				info::dialog(&w.win, &i);
			}
		});

		self.add_action("reset-layout", |w| {
			w.show_toolbox("explorer");
			w.sidebar_width.set(300);
			w.place_sidebar();
			w.computer.expand();
			w.handheld.expand();
		});
		self.add_action("show-explorer", |w| {
			w.show_toolbox("explorer");
			w.computer.view.grab_focus();
		});
		let autohide = gio::SimpleAction::new_stateful("autohide", None, &false.to_variant());
		let weak = self.downgrade();
		autohide.connect_activate(move |a, _| {
			let Some(w) = weak.upgrade() else { return };
			let hide = !a.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
			a.set_state(&hide.to_variant());
			w.sidebar.set_visible(!hide);
		});
		self.win.add_action(&autohide);
		self.actions.borrow_mut().insert("autohide", autohide);
		self.add_action("tiles", |w| w.set_tiles(!w.tiled()));
		self.add_action("capture-window", |w| {
			w.hide_toast();
			w.captures.present();
		});
		let document = gio::SimpleAction::new_stateful("document", Some(glib::VariantTy::INT32), &(-1i32).to_variant());
		let weak = self.downgrade();
		document.connect_activate(move |_, p| {
			let (Some(w), Some(i)) = (weak.upgrade(), p.and_then(glib::Variant::get::<i32>)) else {
				return;
			};
			let tab = usize::try_from(i).ok().and_then(|i| w.docs.borrow().get(i).cloned());
			if let Some(t) = tab {
				w.show_tab(&t);
			}
		});
		self.win.add_action(&document);
		self.actions.borrow_mut().insert("document", document);

		self.add_action("visit-ti", move |w| {
			gtk::UriLauncher::new(super::TI_URL).launch(Some(&w.win), None::<&gio::Cancellable>, |_| {});
		});
		self.add_action("help", |w| super::help::show_guide(w.win.upcast_ref()));
		self.add_action("shortcuts", |w| {
			if let Some(app) = w.win.application() {
				let bar = Self::menubar(&w.recent_menu, &w.docs_menu, &w.tiles_menu);
				super::help::show_shortcuts(w.win.upcast_ref(), &app, bar.upcast_ref());
			}
		});
		self.add_action("about", |w| {
			info::about(&w.win);
		});
	}

	fn setup_panes(&self, explorer: &gtk::Box) {
		let keys = gtk::ShortcutController::new();
		for (trigger, action) in super::help::EXPLORER_KEYS {
			keys.add_shortcut(gtk::Shortcut::new(
				gtk::ShortcutTrigger::parse_string(trigger),
				Some(gtk::NamedAction::new(action)),
			));
		}
		explorer.add_controller(keys);
		for pane in [&self.computer, &self.handheld] {
			self.setup_pane(pane);
		}
	}

	fn setup_pane(&self, pane: &Pane) {
		let side = pane.side;
		let activate = move |w: &Window| {
			let pages = w.sorter_focus.replace(false);
			let document = !w.files_focus.replace(true);
			if w.active.replace(side) != side || pages || document {
				w.update_actions();
			}
		};
		// Any press inside the pane (list, Look in, gear) makes it the one the menus act on.
		let press = gtk::GestureClick::builder()
			.button(0)
			.propagation_phase(gtk::PropagationPhase::Capture)
			.build();
		let weak = self.downgrade();
		press.connect_pressed(move |_, _, _, _| {
			if let Some(w) = weak.upgrade() {
				activate(&w);
			}
		});
		pane.root.add_controller(press);
		let focus = gtk::EventControllerFocus::new();
		let weak = self.downgrade();
		focus.connect_enter(move |_| {
			if let Some(w) = weak.upgrade() {
				activate(&w);
			}
		});
		pane.root.add_controller(focus);

		let weak = self.downgrade();
		pane.selection.connect_selection_changed(move |_, _, _| {
			if let Some(w) = weak.upgrade() {
				w.update_actions();
				if side == Side::Handheld {
					w.refresh_status();
				}
			}
		});
		let weak = self.downgrade();
		pane.view.connect_activate(move |view, pos| {
			let Some(w) = weak.upgrade() else { return };
			let row = view
				.model()
				.and_then(|m| m.item(pos))
				.and_downcast::<glib::BoxedAnyObject>()
				.map(|b| b.borrow::<Row>().clone());
			if let Some(row) = row {
				let p = w.pane(side).clone();
				w.open_row(&p, &row);
			}
		});
		let weak = self.downgrade();
		pane.look_in.connect_selected_notify(move |_| {
			let Some(w) = weak.upgrade() else { return };
			let p = w.pane(side).clone();
			if let Some(loc) = p.picked_look_in()
				&& loc != p.location()
			{
				w.navigate(&p, loc);
			}
		});
		let weak = self.downgrade();
		pane.connect_rename(move |p, old, new| {
			if let Some(w) = weak.upgrade() {
				let p = p.clone();
				w.spawn(|w| ops::rename(w, p, old, new));
			}
		});
		let weak = self.downgrade();
		pane.connect_row_menu(move |p, row, x, y, widget| {
			let Some(w) = weak.upgrade() else { return };
			if !p.selected().iter().any(|r| r.entry.name == row.entry.name) {
				p.select_names(&[row.entry.name.as_str()]);
			}
			activate(&w);
			w.update_actions();
			p.popup_menu(widget, x, y);
		});
		let menu_click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
		let weak = self.downgrade();
		menu_click.connect_pressed(move |_, _, x, y| {
			let Some(w) = weak.upgrade() else { return };
			activate(&w);
			w.update_actions();
			let p = w.pane(side).clone();
			p.popup_menu(p.view.upcast_ref(), x, y);
		});
		pane.view.add_controller(menu_click);

		// Drag and drop: rows out (to the other pane and the file manager), files and rows in.
		let drag = gtk::DragSource::new();
		drag.set_actions(gdk::DragAction::COPY);
		let weak = self.downgrade();
		drag.connect_prepare(move |_, _, _| {
			let w = weak.upgrade()?;
			w.drag_content(&w.pane(side).selected())
		});
		pane.view.add_controller(drag);
		let drop = gtk::DropTarget::new(glib::Type::INVALID, gdk::DragAction::COPY);
		drop.set_types(&[glib::BoxedAnyObject::static_type(), gdk::FileList::static_type()]);
		let weak = self.downgrade();
		drop.connect_drop(move |_, value, _, _| {
			let Some(w) = weak.upgrade() else { return false };
			let p = w.pane(side).clone();
			match w.drop_target(&p) {
				Some(target) => w.drop_value(value, target),
				None => false,
			}
		});
		pane.overlay.add_controller(drop);
		let weak = self.downgrade();
		pane.connect_cell_drop(move |_, value, row| {
			weak.upgrade().is_some_and(|w| w.drop_value(value, row.place.clone()))
		});
	}

	fn setup_window_signals(&self) {
		// A document dropped on the work area opens, as in TI's software.
		let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
		let weak = self.downgrade();
		drop.connect_drop(move |_, value, _, _| {
			let (Some(w), Ok(files)) = (weak.upgrade(), value.get::<gdk::FileList>()) else {
				return false;
			};
			w.open_dropped(&files.files())
		});
		self.work.add_controller(drop);
		let weak = self.downgrade();
		// After the switch: during switch-page the notebook still reports the old page as current.
		self.notebook.connect_page_notify(move |nb| {
			if let (Some(w), Some(n)) = (weak.upgrade(), nb.current_page()) {
				w.on_page_switched(n);
			}
		});
		let largest = Rc::new(Cell::new(self.paned.max_position()));
		let largest_now = largest.clone();
		let weak = self.downgrade();
		self.paned.connect_position_notify(move |p| {
			if let Some(w) = weak.upgrade() {
				w.status.row.set_start(&w.status.doc_parts[0], p.position());
				// Moved by the user: a resize of the window changes the largest position too, and `place_sidebar`
				// sets the width it wants.
				if p.max_position() == largest.get() && p.position() != w.wanted_sidebar() {
					w.sidebar_width.set(p.position() + drag_error(p));
					w.place_sidebar();
				}
			}
		});
		let weak = self.downgrade();
		self.paned.connect_max_position_notify(move |p| {
			largest_now.set(p.max_position());
			if let Some(w) = weak.upgrade() {
				w.place_sidebar_soon();
			}
		});
		let weak = self.downgrade();
		self.toolbox.connect_visible_child_notify(move |_| {
			if let Some(w) = weak.upgrade() {
				w.place_sidebar();
			}
		});
		let mut page = self.toolbox.first_child();
		while let Some(p) = page {
			if let Some(s) = p.downcast_ref::<gtk::ScrolledWindow>() {
				let weak = self.downgrade();
				// Not only `upper`: the tab may come back narrower with contents as wide as before.
				s.hadjustment().connect_changed(move |a| {
					if let Some(w) = weak.upgrade().filter(|_| a.upper() > a.page_size()) {
						w.place_sidebar_soon();
					}
				});
			}
			page = p.next_sibling();
		}
		self.status
			.row
			.set_start(&self.status.doc_parts[0], self.paned.position());
		let weak = self.downgrade();
		self.win.connect_close_request(move |_| {
			let Some(w) = weak.upgrade() else {
				return glib::Propagation::Proceed;
			};
			// Text typed a moment ago is not in the document yet.
			if !w.closing.get() {
				w.tabs().iter().for_each(DocTab::flush_all);
			}
			if w.closing.get() || !w.unsaved() {
				// Widgets emit signals while they are torn down; the handlers check this.
				w.closing.set(true);
				let scratchpad = w.scratchpad.borrow().clone();
				w.tabs().iter().chain(&scratchpad).for_each(DocTab::end_engines);
				w.save_layout();
				w.captures.window().destroy();
				return glib::Propagation::Proceed;
			}
			w.spawn(|w| async move {
				if w.ask_unsaved(true).await {
					w.end();
				}
			});
			glib::Propagation::Stop
		});
	}

	fn unsaved(&self) -> bool {
		let unsaved = |t: &DocTab| t.dirty() || super::scripteditor::dirty(t);
		self.captures.unsaved() || self.docs.borrow().iter().any(unsaved)
	}

	/// Close without a question.
	pub(super) fn end(&self) {
		self.closing.set(true);
		self.win.close();
	}

	/// TI's questions about each unsaved document and the captures. `false` when the user cancelled, or when they are
	/// open already. Without `can_cancel`, for an end that nobody can stop, there is no Cancel and each comes back
	/// until it is answered.
	pub(super) async fn ask_unsaved(&self, can_cancel: bool) -> bool {
		while self.asking.get() {
			if can_cancel {
				return false;
			}
			glib::timeout_future(std::time::Duration::from_millis(100)).await;
		}
		self.asking.set(true);
		let done = self.ask_each(can_cancel).await;
		self.asking.set(false);
		done
	}

	async fn ask_each(&self, can_cancel: bool) -> bool {
		let docs = self.docs.borrow().clone();
		for t in docs {
			while !ops::confirm_close(self, &t, can_cancel).await {
				if can_cancel {
					return false;
				}
			}
		}
		let msg = "Screens that have been added have not been saved.\nDo you want to save the screen shots?";
		let buttons = &["Save All", "No", "Cancel"][..if can_cancel { 3 } else { 2 }];
		while self.captures.unsaved() {
			let saved = match dialogs::ask(&self.win, dialogs::WARNING, msg, buttons, 0).await {
				Some(0) => self.captures.save_all().await,
				Some(1) => return true,
				_ => false,
			};
			if can_cancel {
				return saved;
			}
		}
		true
	}

	/// Asks the session not to end while something is unsaved. On XFCE, [`super::session`] does it.
	pub(super) fn hold_session(&self) {
		let Some(app) = self.win.application() else { return };
		match (self.held.get(), self.unsaved()) {
			(None, true) => {
				let why = Some("There are unsaved documents.");
				let cookie = app.inhibit(Some(&self.win), gtk::ApplicationInhibitFlags::LOGOUT, why);
				self.held.set(Some(cookie));
			}
			(Some(cookie), false) => {
				if cookie != 0 {
					app.uninhibit(cookie);
				}
				self.held.set(None);
			}
			_ => {}
		}
	}

	fn save_layout(&self) {
		let (width, height) = (self.win.default_width(), self.win.default_height());
		self.config
			.borrow_mut()
			.set_layout(width, height, self.sidebar_width.get());
	}

	/// The sidebar's width: what the user chose, or what the tab shown needs, as long as the page keeps
	/// [`PAGE_MIN`].
	fn wanted_sidebar(&self) -> i32 {
		let Some(page) = self.toolbox.visible_child() else {
			return self.sidebar_width.get();
		};
		let inner = page.downcast_ref::<gtk::ScrolledWindow>().and_then(|s| s.child());
		let (need, ..) = inner.unwrap_or(page).measure(gtk::Orientation::Horizontal, -1);
		let (least, ..) = self.sidebar.measure(gtk::Orientation::Horizontal, -1);
		let most = self.paned.width() - PAGE_MIN;
		self.sidebar_width.get().max(need).min(most).max(least)
	}

	fn place_sidebar(&self) {
		if self.paned.width() > 0 && self.sidebar.is_visible() {
			self.paned.set_position(self.wanted_sidebar());
		}
	}

	/// Place the sidebar once the layout now running is done.
	fn place_sidebar_soon(&self) {
		let weak = self.downgrade();
		glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
			if let Some(w) = weak.upgrade() {
				w.place_sidebar();
			}
			glib::ControlFlow::Break
		});
	}

	/// The pane on `side`.
	pub fn pane(&self, side: Side) -> &Pane {
		match side {
			Side::Computer => &self.computer,
			Side::Handheld => &self.handheld,
		}
	}

	/// The pane the Edit and options menus act on.
	pub fn active_pane(&self) -> Pane {
		self.pane(self.active.get()).clone()
	}

	/// Make `side` the active pane.
	pub fn set_active(&self, side: Side) {
		self.active.set(side);
		self.update_actions();
	}

	fn set_filter(&self, ti_only: bool) {
		if let Some(a) = self.actions.borrow().get("filter") {
			a.set_state(&(if ti_only { "ti" } else { "all" }).to_variant());
		}
		self.computer.set_ti_only(ti_only);
		self.handheld.set_ti_only(ti_only);
	}

	// ----- handhelds -----

	fn start_discovery(&self) {
		let rx = devices::discover(self.backend.clone());
		let weak = self.downgrade();
		glib::spawn_future_local(async move {
			while let Ok(d) = rx.recv().await {
				let Some(w) = weak.upgrade() else { break };
				w.on_discovery(d);
			}
		});
	}

	fn on_discovery(&self, d: Discovery) {
		match d {
			Discovery::Connectivity(on) => {
				self.connectivity.set(on);
			}
			Discovery::Event(ev) => {
				let change = handhelds::apply(&mut self.handhelds.borrow_mut(), ev);
				match change {
					Change::Added(i) | Change::Updated(i) => {
						let h = self.handhelds.borrow().get(i).cloned();
						if let Some(h) = h {
							self.sync_worker(&h);
						}
					}
					Change::Removed(port) => {
						self.workers.borrow_mut().remove(&port);
						self.handheld_gone(&port);
					}
					Change::None => return,
				}
			}
		}
		self.refresh_handhelds();
	}

	/// Start or stop the worker of a handheld after its state changed.
	fn sync_worker(&self, h: &Handheld) {
		let port = h.port().to_owned();
		if !handhelds::openable(h.summary.state) {
			if self.workers.borrow_mut().remove(&port).is_some() {
				self.handheld_gone(&port);
			}
			return;
		}
		if self.workers.borrow().contains_key(&port) {
			return;
		}
		let (worker, opened) = Worker::spawn(self.backend.clone(), port.clone());
		self.workers.borrow_mut().insert(port.clone(), worker);
		let weak = self.downgrade();
		glib::spawn_future_local(async move {
			let result = opened.recv().await;
			let Some(w) = weak.upgrade() else { return };
			{
				let mut list = w.handhelds.borrow_mut();
				let Some(h) = list.iter_mut().find(|h| h.port() == port) else {
					return;
				};
				match result {
					Ok(Ok(info)) => {
						h.info = Some(info);
						h.problem = None;
					}
					Ok(Err(msg)) => h.problem = Some(msg),
					Err(_) => h.problem = Some(errors::NOT_RESPONDING.to_owned()),
				}
			}
			if w.handhelds
				.borrow()
				.iter()
				.any(|h| h.port() == port && h.problem.is_some())
			{
				w.workers.borrow_mut().remove(&port);
			}
			w.refresh_handhelds();
		});
	}

	fn handheld_gone(&self, port: &str) {
		if matches!(self.handheld.location(), Location::Folder(Place::Handheld { port: p, .. }) if p == port) {
			self.navigate(&self.handheld, Location::Handhelds);
		}
		self.clipboard
			.borrow_mut()
			.retain(|i| !matches!(&i.place, Place::Handheld { port: p, .. } if p == port));
	}

	/// The worker of the handheld on `port`, if it is open.
	pub fn worker(&self, port: &str) -> Option<Worker> {
		self.workers.borrow().get(port).cloned()
	}

	/// The device information of the handheld on `port`, once known.
	pub fn handheld_info(&self, port: &str) -> Option<DeviceInfo> {
		self.handhelds
			.borrow()
			.iter()
			.find(|h| h.port() == port)
			.and_then(|h| h.info.clone())
	}

	/// Store fresh device information (after transfers change the free space).
	pub fn set_handheld_info(&self, port: &str, info: DeviceInfo) {
		if let Some(h) = self.handhelds.borrow_mut().iter_mut().find(|h| h.port() == port) {
			h.info = Some(info);
		}
		self.refresh_status();
	}

	/// Re-read a handheld's information in the background.
	pub fn refresh_info(&self, port: &str) {
		let Some(worker) = self.worker(port) else { return };
		let port = port.to_owned();
		self.spawn(|w| async move {
			if let Some(Ok(info)) = worker.call(|c| c.info()).await {
				w.set_handheld_info(&port, info);
			}
		});
	}

	/// Row label of the handheld on `port`.
	pub fn handheld_label(&self, port: &str) -> String {
		let list = self.handhelds.borrow();
		let labels = handhelds::labels(&list);
		list.iter()
			.position(|h| h.port() == port)
			.and_then(|i| labels.get(i).cloned())
			.unwrap_or_else(|| port.to_owned())
	}

	/// The connected handhelds' row labels, usable ones only.
	pub fn handheld_labels(&self) -> Vec<String> {
		self.handheld_rows().into_iter().map(|r| r.entry.name).collect()
	}

	fn usable(&self, port: &str) -> bool {
		self.workers.borrow().contains_key(port)
			&& self
				.handhelds
				.borrow()
				.iter()
				.any(|h| h.port() == port && h.info.is_some() && h.problem.is_none())
	}

	fn handheld_rows(&self) -> Vec<Row> {
		let list = self.handhelds.borrow();
		let labels = handhelds::labels(&list);
		list.iter()
			.zip(labels)
			.filter(|(h, _)| h.problem.is_none())
			.map(|(h, label)| Row {
				entry: Entry {
					name: label,
					kind: Kind::Handheld,
					size: None,
					modified: None,
				},
				place: Place::Handheld {
					port: h.port().to_owned(),
					path: "/".to_owned(),
				},
			})
			.collect()
	}

	/// The handheld that Capture Selected Handheld, Install OS and Check for OS Update act on: the one the
	/// handheld pane is in, else the selected handheld row, else the only usable handheld.
	pub fn selected_handheld(&self) -> Option<String> {
		let port = match self.handheld.location() {
			Location::Folder(Place::Handheld { port, .. }) => Some(port),
			_ => self
				.handheld
				.selected()
				.into_iter()
				.find_map(|r| match (r.entry.kind, r.place) {
					(Kind::Handheld, Place::Handheld { port, .. }) => Some(port),
					_ => None,
				}),
		};
		let port = port.or_else(|| {
			let usable: Vec<String> = self
				.handhelds
				.borrow()
				.iter()
				.map(|h| h.port().to_owned())
				.filter(|p| self.usable(p))
				.collect();
			match usable.as_slice() {
				[one] => Some(one.clone()),
				_ => None,
			}
		})?;
		self.usable(&port).then_some(port)
	}

	fn refresh_handhelds(&self) {
		if self.handheld.location() == Location::Handhelds {
			self.navigate(&self.handheld, Location::Handhelds);
		}
		self.refresh_status();
		self.update_actions();
	}

	fn refresh_status(&self) {
		if self.closing.get() {
			return;
		}
		let port = self.selected_handheld();
		let info = port.as_deref().and_then(|p| self.handheld_info(p));
		match (&port, &info) {
			(Some(p), Some(i)) => {
				self.status
					.handheld
					.set_label(&format!("Handheld: {}", self.handheld_label(p)));
				self.status.battery.set_label(&format!(
					"Battery: {}",
					crate::model::format::battery(i.battery, i.charging)
				));
				self.status
					.storage
					.set_label(&format!("Storage: {}", crate::model::format::storage(i)));
			}
			_ => {
				self.status.handheld.set_label("Handheld: Nothing Connected");
				self.status.battery.set_label("");
				self.status.storage.set_label("");
			}
		}
		for p in &self.status.info_parts {
			p.set_visible(info.is_some());
		}
		let label = port.as_deref().map(|p| self.handheld_label(p));
		let problem = self.handhelds.borrow().iter().find_map(|h| h.problem.clone());
		match (&info, problem) {
			_ if !self.connectivity.get() => info::fill_problem(
				&self.handheld_page,
				errors::NO_CONNECTIVITY,
				&format!("{}\n  {}", setup::NO_USB, setup::FLATPAK_USB),
			),
			(None, Some(problem)) => info::fill_problem(&self.handheld_page, info::CANNOT_USE, &problem),
			_ => info::fill_page(&self.handheld_page, label.as_deref(), info.as_ref()),
		}
	}

	// ----- navigation and loading -----

	fn computer_look_in(path: &Path) -> Vec<LookIn> {
		let home = glib::home_dir();
		let mut out: Vec<LookIn> = path
			.ancestors()
			.map(|p| LookIn {
				label: if p == home {
					"Home".to_owned()
				} else {
					p.file_name()
						.map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
				},
				icon: if p == home {
					"nspire-home-symbolic"
				} else if p.parent().is_none() {
					"nspire-drive-symbolic"
				} else {
					"nspire-folder-symbolic"
				},
				target: Location::Folder(Place::Computer(p.to_owned())),
			})
			.collect();
		const FOLDER: &str = "nspire-folder-symbolic";
		let mut places = vec![("Home".to_owned(), home.clone(), "nspire-home-symbolic")];
		for (label, dir) in [
			("Desktop", glib::UserDirectory::Desktop),
			("Documents", glib::UserDirectory::Documents),
			("Downloads", glib::UserDirectory::Downloads),
			("Music", glib::UserDirectory::Music),
			("Pictures", glib::UserDirectory::Pictures),
			("Videos", glib::UserDirectory::Videos),
		] {
			if let Some(d) = glib::user_special_dir(dir).filter(|d| *d != home && d.is_dir()) {
				places.push((label.to_owned(), d, FOLDER));
			}
		}
		for m in gio::VolumeMonitor::get().mounts() {
			if let Some(p) = m.root().path() {
				places.push((m.name().to_string(), p, "nspire-drive-symbolic"));
			}
		}
		for (label, p, icon) in places {
			let loc = Location::Folder(Place::Computer(p));
			if !out.iter().any(|l| l.target == loc) {
				out.push(LookIn {
					label,
					icon,
					target: loc,
				});
			}
		}
		out
	}

	fn handheld_look_in(&self, loc: &Location) -> Vec<LookIn> {
		let top = LookIn {
			label: "Connected Handhelds".to_owned(),
			icon: "nspire-handheld-symbolic",
			target: Location::Handhelds,
		};
		match loc {
			Location::Folder(Place::Handheld { port, path }) => {
				let mut out = Vec::new();
				let mut p = Some(path.as_str());
				while let Some(cur) = p {
					let at_root = cur == "/";
					out.push(LookIn {
						label: if at_root {
							self.handheld_label(port)
						} else {
							crate::model::names::base(cur).to_owned()
						},
						icon: if at_root {
							"nspire-handheld-symbolic"
						} else {
							"nspire-folder-symbolic"
						},
						target: Location::Folder(Place::Handheld {
							port: port.clone(),
							path: cur.to_owned(),
						}),
					});
					p = crate::model::names::parent(cur);
				}
				out.push(top);
				out
			}
			_ if self.handheld_rows().is_empty() => vec![LookIn {
				label: "No handheld selected".to_owned(),
				icon: "",
				target: Location::Handhelds,
			}],
			_ => vec![top],
		}
	}

	/// Show `loc` in `pane` and load it.
	pub fn navigate(&self, pane: &Pane, loc: Location) {
		let look_in = match (&loc, pane.side) {
			(Location::Folder(Place::Computer(p)), _) => Self::computer_look_in(p),
			_ => self.handheld_look_in(&loc),
		};
		pane.set_location(loc, look_in);
		// No stale rows of the previous folder while the new one loads (they could be opened).
		pane.clear_for_navigation();
		self.reload(pane);
	}

	/// Reload a pane in the background.
	pub fn reload(&self, pane: &Pane) {
		let pane = pane.clone();
		self.spawn(|w| async move {
			w.load(&pane).await;
		});
	}

	/// Load what `pane` shows; returns once the rows are in, or `false` when a later load or a navigation overtook it.
	pub async fn load(&self, pane: &Pane) -> bool {
		let generation = pane.next_generation();
		let loc = pane.location();
		let rows = match &loc {
			Location::Handhelds => {
				let rows = self.handheld_rows();
				let none = rows.is_empty();
				let text = if !self.connectivity.get() {
					Some(format!(
						"{}\nSee the Handheld page for details.",
						errors::NO_CONNECTIVITY
					))
				} else if none {
					// The pane is narrow: the first line here, the whole fix on the work area's Handheld page.
					Some(
						self.handhelds
							.borrow()
							.iter()
							.find_map(|h| h.problem.clone())
							.map_or_else(
								|| errors::NO_HANDHELD.to_owned(),
								|p| {
									format!(
										"{}\nSee the Handheld page for details.",
										p.lines().next().unwrap_or_default()
									)
								},
							),
					)
				} else {
					None
				};
				pane.set_empty(text.as_deref());
				pane.set_controls_enabled(!none);
				Ok(rows)
			}
			Location::Folder(Place::Computer(dir)) => {
				pane.set_controls_enabled(true);
				let d = dir.clone();
				let listed = gio::spawn_blocking(move || list_computer(&d)).await;
				match listed {
					Ok(Ok(rows)) => Ok(rows),
					Ok(Err(e)) => Err(errors::computer(Op::List, &e)),
					Err(_) => Err(errors::COMM_FAILURE.to_owned()),
				}
			}
			Location::Folder(Place::Handheld { port, path }) => {
				pane.set_controls_enabled(true);
				pane.set_empty(None);
				match self.worker(port) {
					None => Err(errors::NOT_RESPONDING.to_owned()),
					Some(worker) => {
						let p = path.clone();
						match worker.call(move |c| c.list_dir(&p)).await {
							Some(Ok(list)) => Ok(list
								.into_iter()
								.map(|e| Row {
									entry: Entry {
										modified: e.modified,
										..Entry::file(&e.name, e.kind == EntryKind::Directory, e.size)
									},
									place: Place::Handheld {
										port: port.clone(),
										path: crate::model::names::join(path, &e.name),
									},
								})
								.collect()),
							Some(Err(e)) => Err(errors::handheld(Op::List, &e)),
							None => Err(errors::NOT_RESPONDING.to_owned()),
						}
					}
				}
			}
		};
		if generation != pane.generation() || loc != pane.location() {
			return false;
		}
		match rows {
			Ok(rows) => {
				if !matches!(loc, Location::Handhelds) {
					pane.set_empty(None);
				}
				// The selection as it is now: the user may have clicked while the listing was on its way.
				let keep: Vec<String> = pane.selected().into_iter().map(|r| r.entry.name).collect();
				pane.set_rows(rows);
				let keep: Vec<&str> = keep.iter().map(String::as_str).collect();
				pane.select_names(&keep);
				if pane.side == Side::Handheld && pane.selected().is_empty() && matches!(loc, Location::Handhelds) {
					// The only handheld is the selected one, as if the user had clicked it.
					if let [only] = pane.rows().as_slice() {
						pane.select_names(&[only.entry.name.as_str()]);
					}
				}
			}
			Err(msg) => {
				pane.set_rows(Vec::new());
				dialogs::show_error(self.win.upcast_ref(), msg);
			}
		}
		self.update_actions();
		if pane.side == Side::Handheld {
			self.refresh_status();
		}
		true
	}

	fn up_a_level(&self) {
		let pane = self.active_pane();
		let target = match pane.location() {
			Location::Folder(Place::Handheld { path, .. }) if path == "/" => Some(Location::Handhelds),
			Location::Folder(p) => p.parent().map(Location::Folder),
			Location::Handhelds => None,
		};
		if let Some(t) = target {
			self.navigate(&pane, t);
		}
	}

	/// Double-click / Enter / Open on a row.
	pub fn open_row(&self, pane: &Pane, row: &Row) {
		match (row.entry.kind, &row.place) {
			(Kind::Handheld, Place::Handheld { port, .. }) => {
				if self.usable(port) {
					self.navigate(pane, Location::Folder(row.place.clone()));
				}
			}
			(Kind::Folder, _) => self.navigate(pane, Location::Folder(row.place.clone())),
			(Kind::Document, place) => {
				let place = place.clone();
				self.spawn(|w| ops::open_document(w, place));
			}
			(_, Place::Computer(p)) => {
				gtk::FileLauncher::new(Some(&gio::File::for_path(p))).launch(
					Some(&self.win),
					None::<&gio::Cancellable>,
					|_| {},
				);
			}
			_ => {}
		}
	}

	/// The folder a pane's current view stands for (the drop and paste target).
	pub fn drop_target(&self, pane: &Pane) -> Option<Place> {
		match pane.location() {
			Location::Folder(p) => Some(p),
			Location::Handhelds => {
				let rows = self.handheld_rows();
				let chosen = pane.selected().into_iter().find(|r| r.entry.kind == Kind::Handheld);
				chosen
					.or(if rows.len() == 1 { rows.into_iter().next() } else { None })
					.map(|r| r.place)
			}
		}
	}

	/// What dragging `rows` offers: the rows to the app's own panes, files to other programs.
	pub fn drag_content(&self, rows: &[Row]) -> Option<gdk::ContentProvider> {
		if rows.is_empty() || rows.iter().any(|r| r.entry.kind == Kind::Handheld) {
			return None;
		}
		let items: Vec<Item> = rows
			.iter()
			.map(|r| Item {
				place: r.place.clone(),
				is_dir: r.entry.kind == Kind::Folder,
			})
			.collect();
		let files: Vec<gio::File> = items
			.iter()
			.filter_map(|i| match &i.place {
				Place::Computer(p) => Some(gio::File::for_path(p)),
				Place::Handheld { .. } => None,
			})
			.collect();
		let external = if files.is_empty() {
			super::dragout::HandheldFiles::new(self, items.clone()).upcast()
		} else {
			gdk::ContentProvider::for_value(&gdk::FileList::from_array(&files).to_value())
		};
		let internal = gdk::ContentProvider::for_value(&glib::BoxedAnyObject::new(items).to_value());
		Some(gdk::ContentProvider::new_union(&[internal, external]))
	}

	/// Handle a drop of rows or files onto the folder `target`.
	pub fn drop_value(&self, value: &glib::Value, target: Place) -> bool {
		let items = if let Ok(obj) = value.get::<glib::BoxedAnyObject>() {
			match obj.try_borrow::<Vec<Item>>() {
				Ok(items) => items.clone(),
				Err(_) => return false,
			}
		} else if let Ok(files) = value.get::<gdk::FileList>() {
			files
				.files()
				.iter()
				.filter_map(gio::File::path)
				.map(|p| Item {
					is_dir: p.is_dir(),
					place: Place::Computer(p),
				})
				.collect()
		} else {
			return false;
		};
		self.drop_items(items, target)
	}

	/// What a drop of `items` onto `target` does (also used by tests).
	pub fn drop_items(&self, items: Vec<Item>, target: Place) -> bool {
		use crate::model::transfer::{Drop, decide_drop};
		match decide_drop(&items, &target) {
			Drop::Transfer => {
				self.spawn(|w| async move {
					ops::transfer(w, items, target, false).await;
				});
				true
			}
			Drop::InstallOs(file) => {
				if let Place::Handheld { port, .. } = target {
					self.spawn(|w| osinstall::install(w, port, Some(file)));
				}
				true
			}
			Drop::Refuse(msg) => {
				dialogs::show_error(self.win.upcast_ref(), msg.to_owned());
				false
			}
			Drop::Ignore => false,
		}
	}

	// ----- edit actions -----

	fn copy_selection(&self) {
		let rows = self.active_pane().selected();
		if rows.is_empty() || rows.iter().any(|r| r.entry.kind == Kind::Handheld) {
			return;
		}
		*self.clipboard.borrow_mut() = rows
			.into_iter()
			.map(|r| Item {
				is_dir: r.entry.kind == Kind::Folder,
				place: r.place,
			})
			.collect();
		self.update_actions();
	}

	/// What Copy put on the app's clipboard.
	pub fn clipboard_items(&self) -> Vec<Item> {
		self.clipboard.borrow().clone()
	}

	fn start_rename(&self) {
		let pane = self.active_pane();
		if let [row] = pane.selected().as_slice()
			&& row.entry.kind != Kind::Handheld
		{
			pane.start_rename(&row.entry.name);
		}
	}

	/// Enable menu items for the active pane's state (TI's rules, ui-reference 2.3).
	pub fn update_actions(&self) {
		if self.closing.get() {
			return;
		}
		let pane = self.active_pane();
		let sel = pane.selected();
		let loc = pane.location();
		let in_folder = matches!(loc, Location::Folder(_));
		let files = !sel.is_empty() && sel.iter().all(|r| r.entry.kind != Kind::Handheld);
		let handheld = self.selected_handheld().is_some();
		let tab = self.current_tab();
		let doc = tab.is_some();
		let figure = tab.as_ref().and_then(DocTab::picked_figure);
		let plot = tab.as_ref().and_then(DocTab::datastats_view);
		// The Scratchpad keeps its two pages.
		let paged = doc && !tab.as_ref().is_some_and(|t| self.is_scratchpad(t));
		let (undo, redo) = tab.as_ref().map_or((false, false), DocTab::can_undo_redo);
		let (prev, next) = tab.as_ref().map_or((false, false), DocTab::can_step);
		let kind = tab.as_ref().and_then(DocTab::active_kind);
		let is = |k: nspire_doc::AppKind| kind.as_ref() == Some(&k);
		// The Graphs page's grid and whether it has a table beside it.
		let graphs = tab
			.as_ref()
			.and_then(DocTab::page_graphs)
			.map(|v| (v.view_state().2, v.table_pane().is_some()));
		let math = is(nspire_doc::AppKind::Calculator) || is(nspire_doc::AppKind::Notes);
		let notes = tab.as_ref().and_then(DocTab::notes_view);
		let in_box = notes.as_ref().is_some_and(notes::NotesView::in_math_box);
		let calculates = in_box || is(nspire_doc::AppKind::Calculator);
		let pages = self.sorter_tab().is_some();
		let lists = self.cells().is_some();
		let clip = paged && (self.page_clip.borrow().is_some() || self.problem_clip.borrow().is_some());
		// A document keeps its last problem.
		let problems = paged && tab.as_ref().is_some_and(|t| t.doc.borrow().problem_count() > 1);
		let (layout, panes, next_panes) = tab
			.as_ref()
			.map_or((nspire_doc::Layout::SINGLE, 0, None), DocTab::layout_info);
		let size = tab.as_ref().map(|t| t.doc.borrow().page_size_kind());
		let zoom = !self.tiled() && tab.as_ref().is_some_and(|t| t.zoom_shown().is_some());
		// TI enables Boldness in the Computer preview only.
		let boldness = !self.tiled()
			&& doc
			&& tab
				.as_ref()
				.is_some_and(|t| t.preview() == nspire_doc::PageSize::Computer);
		let enable = [
			("ce-open", sel.len() == 1),
			(
				"up",
				matches!(&loc, Location::Folder(Place::Handheld { .. }))
					|| matches!(&loc, Location::Folder(Place::Computer(p)) if p.parent().is_some()),
			),
			("new-folder", in_folder),
			(
				"rename",
				if pages {
					paged
				} else {
					in_folder && sel.len() == 1 && files
				},
			),
			("cut", (pages && paged) || (lists && doc)),
			(
				"copy",
				if pages {
					doc
				} else {
					files || lists || tab.as_ref().is_some_and(DocTab::app_selected)
				},
			),
			(
				"paste",
				if pages {
					clip
				} else {
					self.app_paste_target()
						|| (lists && doc)
						|| !self.clipboard.borrow().is_empty() && self.drop_target(&pane).is_some()
				},
			),
			("delete", if pages { paged } else { in_folder && files }),
			("cut-page", paged),
			("copy-page", doc),
			("paste-page", clip),
			("rename-problem", paged),
			("cut-problem", problems),
			("copy-problem", doc),
			("delete-problem", problems),
			("select-app", panes >= 1),
			("swap-app", paged && panes >= 2),
			("delete-app", paged && panes >= 1),
			("group", paged && next_panes.is_some_and(|m| panes + m <= 4)),
			("ungroup", doc && panes >= 2),
			("convert-handheld", size == Some(nspire_doc::PageSize::Computer)),
			("convert-computer", size == Some(nspire_doc::PageSize::Handheld)),
			("preview", doc),
			("boldness", boldness),
			("boldness-down", boldness),
			("boldness-up", boldness),
			// TI enables Zoom in the Handheld preview only.
			("zoom", zoom),
			("zoom-out", zoom),
			("zoom-in", zoom),
			("zoom-fit", zoom),
			("refresh-libraries", true),
			("select-all", true),
			("refresh", true),
			("save-to-computer", pane.side == Side::Handheld && in_folder && files),
			("capture", handheld),
			("capture-page", doc),
			("print", doc),
			(
				"copyright",
				tab.as_ref().is_some_and(|t| !t.doc.borrow().rights().is_empty()),
			),
			// Any open document, also while the Handheld tab is the one shown.
			("tiles", !self.docs.borrow().is_empty()),
			("last-document", self.last_document().is_some()),
			("install-os", handheld),
			("check-os-update", handheld),
			("handheld-info", handheld),
			("close-document", doc),
			("close-others", doc),
			("close-all", doc),
			("next-document", doc),
			("previous-document", doc),
			("save-to-handheld", doc && !self.handheld_rows().is_empty()),
			("save", doc),
			("save-as", doc),
			("document-settings", doc),
			("undo", undo),
			("redo", redo),
			("prev-page", prev),
			("next-page", next),
			("insert-problem", paged),
			("insert-page", paged),
			("insert-calculator", paged),
			("insert-graphs", paged),
			("insert-geometry", paged),
			("insert-notes", paged),
			("insert-lists", paged),
			("insert-datastats", paged),
			("insert-dataquest", paged),
			("insert-python", paged),
			(
				"python-open",
				paged
					&& tab
						.as_ref()
						.is_some_and(|t| t.doc.borrow().files().iter().any(|f| f.name.ends_with(".py"))),
			),
			("insert-program", paged),
			("program-open", paged),
			("program-import", paged),
			("program-view", doc),
			("insert-script", paged),
			("insert-widget", paged),
			("edit-script", is(nspire_doc::AppKind::Lua)),
			("insert-shell", paged),
			("delete-page", paged),
			("calc-clear-history", is(nspire_doc::AppKind::Calculator)),
			(
				"variables",
				doc && (is(nspire_doc::AppKind::Calculator)
					|| is(nspire_doc::AppKind::Lists)
					|| tab.as_ref().is_some_and(|t| {
						t.geometry_view().is_some() || t.graphs_view().is_some_and(|v| v.figure().is_some())
					})),
			),
			("calc-menu", calculates),
			("graphs-menu", is(nspire_doc::AppKind::Graphs)),
			// The current Grid item is grey, as in TI; so is the table item that does not apply.
			(
				"graphs-select-image",
				tab.as_ref().is_some_and(|t| {
					t.graphs_view().is_some_and(|v| v.has_pictures())
						|| t.geometry_view().is_some_and(|v| v.has_pictures())
				}),
			),
			(
				"line-color",
				tab.as_ref()
					.and_then(DocTab::page_graphs)
					.is_some_and(|v| v.takes_line_colour())
					|| figure.as_ref().is_some_and(|v| v.takes_colour(false))
					|| plot.as_ref().is_some_and(|v| v.takes_colour(false)),
			),
			("graphs-select-grid", graphs.is_some_and(|(grid, _)| grid != 0)),
			("graphs-grid-none", graphs.is_some_and(|(grid, _)| grid != 0)),
			("graphs-grid-dots", graphs.is_some_and(|(grid, _)| grid != 1)),
			("graphs-grid-lines", graphs.is_some_and(|(grid, _)| grid != 2)),
			("graphs-split-table", graphs.is_some_and(|(_, table)| !table)),
			("graphs-remove-table", graphs.is_some_and(|(_, table)| table)),
			("lists-menu", is(nspire_doc::AppKind::Lists)),
			("data-capture", doc),
			("geometry-menu", is(nspire_doc::AppKind::Graphs)),
			("threed-menu", is(nspire_doc::AppKind::Graphs)),
			("datastats-menu", is(nspire_doc::AppKind::DataStats)),
			("question-menu", is(nspire_doc::AppKind::Question)),
			("dataquest-menu", is(nspire_doc::AppKind::Vernier)),
			("finance-solver", calculates),
			("calc-dialog", calculates),
			("unavailable", false),
			("calc-insert", math),
			("catalog-insert", math),
			("math-template", math),
			("notes-math-box", is(nspire_doc::AppKind::Notes)),
			("notes-chem-box", is(nspire_doc::AppKind::Notes)),
			("notes-slider", is(nspire_doc::AppKind::Notes)),
			("notes-math-attributes", in_box),
			(
				"notes-show-warning",
				in_box && notes.as_ref().is_some_and(|v| v.current_warnings().is_some()),
			),
			(
				"notes-show-error",
				in_box && notes.as_ref().is_some_and(|v| v.current_error().is_some()),
			),
			// TI disables these with the caret in text (ui-reference 12.13).
			("notes-evaluate", in_box),
			("notes-approximate", in_box),
			("notes-evaluate-selection", in_box),
			("notes-evaluate-replace", in_box),
			("notes-deactivate", in_box),
			("notes-activate", in_box),
			("notes-deactivate-all", is(nspire_doc::AppKind::Notes)),
			("notes-activate-all", is(nspire_doc::AppKind::Notes)),
			(
				"insert-image",
				doc && (is(nspire_doc::AppKind::Notes)
					|| is(nspire_doc::AppKind::Graphs)
					|| is(nspire_doc::AppKind::DataStats)),
			),
			("notes-bold", is(nspire_doc::AppKind::Notes)),
			("notes-italic", is(nspire_doc::AppKind::Notes)),
			("notes-underline", is(nspire_doc::AppKind::Notes)),
			("notes-strike", is(nspire_doc::AppKind::Notes)),
			("notes-superscript", is(nspire_doc::AppKind::Notes)),
			("notes-subscript", is(nspire_doc::AppKind::Notes)),
			("program-store", is(nspire_doc::AppKind::ProgramEditor)),
			("program-check", is(nspire_doc::AppKind::ProgramEditor)),
			("program-run", is(nspire_doc::AppKind::ProgramEditor)),
			("program-comment", is(nspire_doc::AppKind::ProgramEditor)),
			("program-find", is(nspire_doc::AppKind::ProgramEditor)),
			("program-replace", is(nspire_doc::AppKind::ProgramEditor)),
			("program-line", is(nspire_doc::AppKind::ProgramEditor)),
			("program-access", is(nspire_doc::AppKind::ProgramEditor)),
			("program-rename", is(nspire_doc::AppKind::ProgramEditor)),
			("program-copy", is(nspire_doc::AppKind::ProgramEditor)),
			("program-close", is(nspire_doc::AppKind::ProgramEditor)),
			(
				"program-back",
				doc && tab.as_ref().is_some_and(super::progactions::can_go_back),
			),
			("program-menu", is(nspire_doc::AppKind::ProgramEditor)),
			(
				"python-run",
				is(nspire_doc::AppKind::PythonEditor) || is(nspire_doc::AppKind::PythonShell),
			),
			("python-reinit", is(nspire_doc::AppKind::PythonShell)),
			("python-check", is(nspire_doc::AppKind::PythonEditor)),
			("python-go-shell", is(nspire_doc::AppKind::PythonEditor)),
			(
				"python-install",
				doc && (is(nspire_doc::AppKind::PythonEditor) || is(nspire_doc::AppKind::PythonShell))
					&& !self.handheld_rows().is_empty(),
			),
			("python-rerun", is(nspire_doc::AppKind::PythonShell)),
			("python-clear-history", is(nspire_doc::AppKind::PythonShell)),
			("python-var", is(nspire_doc::AppKind::PythonShell)),
			(
				"python-edit",
				is(nspire_doc::AppKind::PythonEditor) || is(nspire_doc::AppKind::PythonShell),
			),
			(
				"python-menu",
				is(nspire_doc::AppKind::PythonEditor) || is(nspire_doc::AppKind::PythonShell),
			),
			("python-module", is(nspire_doc::AppKind::PythonEditor)),
		];
		// A layout needs room for the page's applications; the current one is disabled, as in TI's pictures.
		let layouts = LAYOUTS.iter().map(|&(name, _, l)| {
			let slots = l.slots().unwrap_or(0);
			(name, paged && panes <= slots && (slots == 1 || layout != l))
		});
		let template = tab.as_ref().and_then(|t| t.notes_view()).map(|v| v.template());
		let notes = notes::enabled(is(nspire_doc::AppKind::Notes), template);
		let lists = super::lists::enabled(tab.as_ref().and_then(DocTab::lists_view));
		let fill = (figure.is_some_and(|v| v.takes_colour(true)) || plot.is_some_and(|v| v.takes_colour(true)))
			.then_some(("notes-fill-color", true));
		let actions = self.actions.borrow();
		for (name, on) in enable.into_iter().chain(layouts).chain(notes).chain(lists).chain(fill) {
			if let Some(a) = actions.get(name) {
				a.set_enabled(on);
			}
		}
	}

	/// Whether `win.<name>` is enabled.
	pub fn action_enabled(&self, name: &str) -> bool {
		self.actions.borrow().get(name).is_some_and(ActionExt::is_enabled)
	}

	/// Activate `win.<name>`.
	pub fn activate(&self, name: &str) {
		let a = self.actions.borrow().get(name).cloned();
		if let Some(a) = a {
			a.activate(None);
		}
	}

	/// Activate `win.<name>` with the string parameter `param`.
	pub fn activate_with(&self, name: &str, param: &str) {
		let a = self.actions.borrow().get(name).cloned();
		if let Some(a) = a {
			a.activate(Some(&param.to_variant()));
		}
	}

	// ----- documents -----

	/// The document tab shown, if the work area shows one.
	pub fn current_tab(&self) -> Option<DocTab> {
		let page = self.notebook.nth_page(self.notebook.current_page())?;
		self.docs
			.borrow()
			.iter()
			.find(|d| d.holder.upcast_ref::<gtk::Widget>() == &page)
			.cloned()
	}

	/// The open documents' names.
	pub fn document_titles(&self) -> Vec<String> {
		self.docs.borrow().iter().map(DocTab::name).collect()
	}

	/// The open document tabs.
	pub fn tabs(&self) -> Vec<DocTab> {
		self.docs.borrow().clone()
	}

	/// Preferences ▸ TI compatibility mode: kept, named in the status bar, and the open pages calculate again.
	pub fn set_ti_compatibility(&self, on: bool) {
		self.config.borrow_mut().set_ti_compatibility(on);
		nspire_cas::compat::set(on);
		self.status.compat.set_visible(on);
		self.tabs().iter().for_each(DocTab::calculate_again);
	}

	/// The path of the current document, if it is saved on the computer.
	pub fn current_document_path(&self) -> Option<PathBuf> {
		self.current_tab().and_then(|d| d.path())
	}

	/// The open tab of the file `path`, also when it was opened through a link.
	pub fn tab_for_path(&self, path: &Path) -> Option<DocTab> {
		self.docs.borrow().iter().find(|d| d.is_file(path)).cloned()
	}

	/// Whether a tab other than `tab` holds the file `path`.
	pub fn open_elsewhere(&self, tab: &DocTab, path: &Path) -> bool {
		self.docs.borrow().iter().any(|d| d != tab && d.is_file(path))
	}

	/// Open a `.tns` from the computer in a document tab.
	pub fn open_computer_document(&self, path: PathBuf) {
		self.spawn(|w| ops::open_document(w, Place::Computer(path)));
	}

	/// Open the `.tns` files of a drop on the work area. `false` when there is none.
	pub fn open_dropped(&self, files: &[gio::File]) -> bool {
		let docs: Vec<PathBuf> = files
			.iter()
			.filter_map(gio::File::path)
			.filter(|p| {
				p.file_name()
					.and_then(|n| crate::model::listing::extension(&n.to_string_lossy()))
					.as_deref()
					== Some("tns")
			})
			.collect();
		let opened = !docs.is_empty();
		for p in docs {
			self.open_computer_document(p);
		}
		opened
	}

	/// Ctrl+N and the toolbar's New: `Document1`, `Document2`, ... with an empty page, in the page size of Page size
	/// Settings.
	pub fn new_document(&self) -> DocTab {
		let size = self.config.borrow().new_page_size();
		self.new_document_sized(size)
	}

	/// A new document laid out for `size`.
	pub fn new_document_sized(&self, size: nspire_doc::PageSize) -> DocTab {
		let n = self.untitled.get() + 1;
		self.untitled.set(n);
		let mut doc = nspire_doc::Document::empty();
		let mut edits = super::docsettings::defaults(&self.config.borrow());
		if size != doc.page_size_kind() {
			edits.push(nspire_doc::Edit::SetPageSize { size });
		}
		for e in edits {
			let _ = doc.apply(e);
		}
		doc.clear_history();
		let tab = DocTab::new(self, doc, &crate::model::doc::untitled(n), None);
		self.add_tab(&tab);
		tab
	}

	/// Show a document in a new tab.
	pub fn add_tab(&self, tab: &DocTab) {
		let label = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		label.append(&gtk::Image::from_icon_name("nspire-document-symbolic"));
		// The Scratchpad's tab was closed before: its name is still in the old label.
		if let Some(old) = tab.tab_label.parent().and_downcast::<gtk::Box>() {
			old.remove(&tab.tab_label);
		}
		label.append(&tab.tab_label);
		let close = gtk::Button::builder()
			.icon_name("window-close-symbolic")
			.css_classes(["flat", "circular"])
			.tooltip_text("Close")
			.build();
		let (weak, t) = (self.downgrade(), tab.downgrade());
		close.connect_clicked(move |_| {
			if let (Some(w), Some(t)) = (weak.upgrade(), t.upgrade()) {
				w.spawn(|w| async move {
					w.close_tab(&t).await;
				});
			}
		});
		label.append(&close);
		let menu = gtk::GestureClick::builder().button(gtk::gdk::BUTTON_SECONDARY).build();
		let (weak, t) = (self.downgrade(), tab.downgrade());
		menu.connect_pressed(move |g, _, x, y| {
			if let (Some(w), Some(t), Some(label)) = (weak.upgrade(), t.upgrade(), g.widget()) {
				w.show_tab(&t);
				super::popup_menu(&label, &w.tab_menu(&t), x, y);
			}
		});
		label.add_controller(menu);
		self.docs.borrow_mut().push(tab.clone());
		// GTK (4.22, main too) never frees append_page's label, nor the default label it makes while tabs show.
		self.notebook.set_show_tabs(false);
		let n = self.notebook.append_page(&tab.holder, gtk::Widget::NONE);
		self.notebook.set_tab_label(&tab.holder, Some(&label));
		self.notebook.set_show_tabs(true);
		// set_tab_label leaves screen readers with "Page N"; name the tab after the document, without "Close".
		if let Some(t) = label.parent() {
			t.update_relation(&[gtk::accessible::Relation::LabelledBy(&[tab.tab_label.upcast_ref()])]);
		}
		if let Some(p) = tab.path() {
			self.remember_recent(&p);
		}
		self.missing_giac();
		self.rebuild_docs_menu();
		if self.tiled() {
			self.tiles.add(self, tab);
		}
		self.notebook.set_current_page(Some(n));
		self.on_page_switched(n);
		tab.focus_page();
	}

	/// TI's right-click menu of a document tab. What needs another document is there only with one.
	fn tab_menu(&self, tab: &DocTab) -> gio::Menu {
		let docs = self.docs.borrow();
		let at = docs.iter().position(|d| d == tab).unwrap_or(0);
		let close = section(&[item("Close", "win.close-document", None)]);
		if docs.len() > 1 {
			close.append(Some("Close Others"), Some("win.close-others"));
			close.append(Some("Close All"), Some("win.close-all"));
		}
		let go = gio::Menu::new();
		if at + 1 < docs.len() {
			go.append(Some("Next"), Some("win.next-document"));
		}
		if at > 0 {
			go.append(Some("Previous"), Some("win.previous-document"));
		}
		menu(&[close, go])
	}

	/// Close every document but `keep`, one after the other, until the user cancels.
	fn close_documents(&self, keep: Option<DocTab>) {
		let docs: Vec<DocTab> = self
			.docs
			.borrow()
			.iter()
			.filter(|d| Some(*d) != keep.as_ref())
			.cloned()
			.collect();
		self.spawn(|w| async move {
			for t in docs {
				w.show_tab(&t);
				if !w.close_tab(&t).await {
					return;
				}
			}
			if let Some(t) = keep {
				w.show_tab(&t);
			}
		});
	}

	/// Put the document `by` places after the current one in front.
	fn step_document(&self, by: isize) {
		let next = self.current_tab().and_then(|t| {
			let docs = self.docs.borrow();
			let at = docs.iter().position(|d| *d == t)?;
			docs.get(at.checked_add_signed(by)?).cloned()
		});
		if let Some(t) = next {
			self.show_tab(&t);
		}
	}

	/// Once per run, with the first document: say that symbolic results need Giac and how to install it here.
	fn missing_giac(&self) {
		if !self.notice.giac_checked.replace(true) && nspire_cas::locate_giac().is_none() {
			self.giac_notice();
		}
	}

	/// The note that Giac is missing, with the command that installs it on this distribution.
	pub fn giac_notice(&self) {
		match setup::giac_command_here() {
			Some(cmd) => self
				.notice
				.show(&format!("{} Install it with:", setup::NO_GIAC), Some(cmd)),
			None => self.notice.show(
				&format!(
					"{} Install the program giac from the packages of your distribution, or build it when there is \
					 no package.",
					setup::NO_GIAC
				),
				None,
			),
		}
	}

	/// The note under the toolbar, if it shows.
	pub fn notice_text(&self) -> Option<String> {
		self.notice
			.row
			.is_visible()
			.then(|| self.notice.text.label().to_string())
	}

	fn remember_recent(&self, p: &Path) {
		let mut c = self.config.borrow_mut();
		c.add_recent(p);
		if let Some(dir) = p.parent() {
			c.set_open_folder(dir);
		}
		drop(c);
		self.rebuild_recent_menu();
	}

	/// Take the keyboard focus away from `widget` and its children before they leave the window: GTK 4.22 kept
	/// a stale focus widget when the focused widget was removed, and crashed on the next focus change.
	pub fn release_focus(&self, widget: &gtk::Widget) {
		if GtkWindowExt::focus(&self.win).is_some_and(|f| f == *widget || f.is_ancestor(widget)) {
			GtkWindowExt::set_focus(&self.win, None::<&gtk::Widget>);
		}
	}

	/// Bring a document's tab to the front.
	pub fn show_tab(&self, tab: &DocTab) {
		if let Some(n) = self.notebook.page_num(&tab.holder) {
			self.notebook.set_current_page(Some(n));
		}
	}

	/// Whether Window ▸ Show Documents in Tiles is on.
	pub fn tiled(&self) -> bool {
		self.work.visible_child_name().as_deref() == Some("tiles")
	}

	/// Window ▸ Show Documents in Tiles (`true`) or in Tabs: TI names the item after what it switches to.
	pub fn set_tiles(&self, on: bool) {
		if on == self.tiled() {
			return;
		}
		for t in self.tabs() {
			if on {
				self.tiles.add(self, &t);
			} else {
				self.tiles.remove(self, &t);
			}
		}
		self.work.set_visible_child_name(if on { "tiles" } else { "tabs" });
		let label = if on {
			"Show Documents in Tabs"
		} else {
			"Show Documents in Tiles"
		};
		self.tiles_menu.remove_all();
		self.tiles_menu.append_item(&item(label, "win.tiles", None));
		self.on_page_switched(self.notebook.current_page().unwrap_or(0));
		if let Some(t) = self.current_tab() {
			t.focus_page();
		}
	}

	/// Save a document to `path` (File ▸ Save As... without the dialog). A file that another tab holds is refused, as
	/// by TI's software: a later Save in that tab would replace this one's work.
	pub fn save_tab_to(&self, tab: &DocTab, path: &Path) -> Result<(), String> {
		if self.open_elsewhere(tab, path) {
			return Err(errors::OPEN_NAME.to_owned());
		}
		if tab.is_read_only() && tab.is_file(path) {
			return Err(errors::read_only_file(path));
		}
		tab.save_to(path)?;
		self.remember_recent(path);
		self.rebuild_docs_menu();
		// A new file may be in the folder the Computer pane shows.
		self.reload(&self.computer);
		Ok(())
	}

	/// Close a document tab, asking about unsaved content first. `false` when the user cancelled.
	pub async fn close_tab(&self, tab: &DocTab) -> bool {
		if !ops::confirm_close(self, tab, true).await {
			return false;
		}
		// The Scratchpad goes on without its tab.
		if !self.is_scratchpad(tab) {
			tab.end_engines();
		}
		self.release_focus(tab.root.upcast_ref());
		self.tiles.remove(self, tab);
		if self.tiled() && self.docs.borrow().len() == 1 {
			// No tiles left: back to the tabs, where the Handheld page is.
			self.set_tiles(false);
		}
		if let Some(n) = self.notebook.page_num(&tab.holder) {
			self.notebook.remove_page(Some(n));
		}
		self.docs.borrow_mut().retain(|d| d != tab);
		self.rebuild_docs_menu();
		self.on_page_switched(self.notebook.current_page().unwrap_or(0));
		self.hold_session();
		self.focus_explorer();
		true
	}

	fn close_current_document(&self) {
		if let Some(t) = self.current_tab() {
			self.spawn(|w| async move {
				w.close_tab(&t).await;
			});
		}
	}

	/// Where Utilities insert: the math field that last had the keyboard on the current page, else the active
	/// Calculator's entry line, else a new math box on the active Notes page.
	pub(super) fn math_target(&self) -> Option<super::mathview::MathEdit> {
		let tab = self.current_tab()?;
		let focused =
			super::mathview::last_focused().filter(|f| f.is_editable() && f.is_mapped() && f.is_ancestor(&tab.root));
		focused
			.or_else(|| tab.calc_view().map(|v| v.entry.clone()))
			.or_else(|| tab.notes_view().and_then(|v| v.insert_math_box()))
	}

	/// Select a Documents Toolbox tab (`tools`, `sorter`, `keypad`, `utilities`, `explorer`).
	pub fn show_toolbox(&self, name: &str) {
		self.sidebar.set_visible(true);
		if let Some(a) = self.actions.borrow().get("autohide") {
			a.set_state(&false.to_variant());
		}
		if let Some((_, b)) = self.toolbox_tabs.iter().find(|(n, _)| *n == name) {
			b.set_active(true);
		}
	}

	/// The Documents Toolbox tab shown.
	pub fn toolbox_page(&self) -> Option<String> {
		self.toolbox.visible_child_name().map(|s| s.to_string())
	}

	/// A document tab changed: its name, page, edits or active application.
	pub fn document_changed(&self, tab: &DocTab) {
		self.document_edited(tab, true);
	}

	/// Undo alone: with each key, all of [`Window::document_edited`] would be slow.
	pub(super) fn enable_undo(&self, on: bool) {
		if let Some(a) = self.actions.borrow().get("undo") {
			a.set_enabled(on);
		}
	}

	/// As `document_changed`; the Page Sorter changes only with `sorter`.
	pub fn document_edited(&self, tab: &DocTab, sorter: bool) {
		self.hold_session();
		if self.closing.get() || self.current_tab().as_ref() != Some(tab) {
			return;
		}
		self.refresh_document_ui(sorter);
	}

	/// `rows`: bring the Page Sorter up to date.
	fn refresh_document_ui(&self, rows: bool) {
		let tab = self.current_tab();
		let title = match &tab {
			Some(t) => format!("{} - {}", t.display_name(), super::NAME),
			None => super::NAME.to_owned(),
		};
		self.win.set_title(Some(&title));
		for p in &self.status.doc_parts {
			p.set_visible(tab.is_some());
		}
		let page = if tab.is_some() { "sections" } else { "none" };
		self.utilities.set_visible_child_name(page);
		self.fill_tools(tab.as_ref());
		// Refilling removes the focused row; GTK must not keep it as the focus widget (see release_focus).
		let in_sorter = rows
			&& GtkWindowExt::focus(&self.win)
				.is_some_and(|f| f == *self.sorter.upcast_ref::<gtk::Widget>() || f.is_ancestor(&self.sorter));
		if in_sorter {
			self.release_focus(self.sorter.upcast_ref());
		}
		self.filling_sorter.set(true);
		match &tab {
			Some(t) => {
				let size = match t.doc.borrow().page_size_kind() {
					nspire_doc::PageSize::Handheld => "Page Size: Handheld",
					nspire_doc::PageSize::Computer => "Page Size: Computer",
				};
				self.status.size.set_label(size);
				if let Some(a) = self.actions.borrow().get("preview") {
					let preview = match t.preview() {
						nspire_doc::PageSize::Handheld => "handheld",
						nspire_doc::PageSize::Computer => "computer",
					};
					a.set_state(&preview.to_variant());
				}
				self.status.page.set_label(&crate::model::doc::page_label(t.page()));
				self.status.angle.set_label(t.angle_shown());
				// A hidden sorter is filled when it shows: a fill builds a thumbnail of every page.
				if rows && self.toolbox_page().as_deref() == Some("sorter") {
					t.fill_sorter(&self.sorter);
				}
			}
			None => {
				while let Some(c) = self.sorter.first_child() {
					self.sorter.remove(&c);
				}
			}
		}
		self.filling_sorter.set(false);
		if in_sorter {
			self.focus_sorter();
		}
		self.rebuild_docs_menu();
		self.zoom_shown();
		self.update_actions();
	}

	/// Fill Document Tools with the menu of the active application. The same menu stays as it is, and one that
	/// changed keeps the groups that the user opened and closed, and the keyboard on its item.
	fn fill_tools(&self, tab: Option<&DocTab>) {
		let menu = tab.and_then(|t| Some((t.active_kind()?, t.tools_menu()?)));
		let shown = menu.as_ref().map(|(kind, m)| (kind.clone(), menu_text(m.upcast_ref())));
		let before = self.tools_shown.replace(shown.clone());
		if before == shown && self.tools.first_child().is_some() {
			return;
		}
		// GTK would leave the keyboard with the removed row, where no key arrives.
		let focus = GtkWindowExt::focus(&self.win).filter(|f| f.is_ancestor(&self.tools));
		self.release_focus(self.tools.upcast_ref());
		let mut groups = HashMap::new();
		while let Some(c) = self.tools.first_child() {
			if before.as_ref().map(|b| &b.0) == shown.as_ref().map(|s| &s.0) {
				read_groups(&c, "", &mut groups);
			}
			self.tools.remove(&c);
		}
		match menu {
			Some((_, m)) => {
				let view = gtk::Box::new(gtk::Orientation::Vertical, 2);
				view.add_css_class("doc-tools");
				add_tools(&view, m.upcast_ref(), "", &groups);
				self.tools.append(&view);
			}
			None => self.tools.append(&empty_tools()),
		}
		if let Some(old) = focus
			&& !named(self.tools.upcast_ref(), &old.widget_name()).is_some_and(|w| w.grab_focus())
		{
			self.tools.child_focus(gtk::DirectionType::TabForward);
		}
	}

	/// Move the keyboard to Document Tools, and from there back to the page.
	fn go_to_tools(&self) {
		let focus = GtkWindowExt::focus(&self.win);
		if focus.is_some_and(|f| f.is_ancestor(&self.tools)) {
			if let Some(t) = self.current_tab() {
				t.focus_page();
			}
			return;
		}
		self.show_toolbox("tools");
		self.tools.child_focus(gtk::DirectionType::TabForward);
	}

	/// Take an item of Document Tools by key. As after TI's menu, the page has the keyboard then.
	fn take_tool(&self, item: &gtk::Button) {
		if !item.is_sensitive() {
			return;
		}
		let (action, target) = (item.action_name(), item.action_target_value());
		if let Some(t) = self.current_tab() {
			t.focus_page();
		}
		if let Some(action) = action {
			let _ = gtk::prelude::WidgetExt::activate_action(&self.win, &action, target.as_ref());
		}
	}

	/// A key on Document Tools: the digit or letter before an item takes it in the group that has the keyboard, as in
	/// TI's menu, Enter takes the item with the keyboard, and Escape goes back to the page.
	fn tools_key(&self, key: gdk::Key) -> bool {
		if key == gdk::Key::Escape {
			self.go_to_tools();
			return true;
		}
		if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space) {
			let item = GtkWindowExt::focus(&self.win).and_downcast::<gtk::Button>();
			if let Some(b) = &item {
				self.take_tool(b);
			}
			return item.is_some();
		}
		let Some(c) = key.to_unicode().filter(char::is_ascii_alphanumeric) else {
			return false;
		};
		let Some(group) = GtkWindowExt::focus(&self.win).and_then(|f| f.parent()) else {
			return false;
		};
		let lead = format!("{}:", c.to_ascii_uppercase());
		let mut child = group.first_child();
		while let Some(w) = child {
			child = w.next_sibling();
			if let Some(e) = w.downcast_ref::<gtk::Expander>()
				&& e.label().is_some_and(|l| l.starts_with(&lead))
			{
				e.set_expanded(true);
				if let Some(items) = e.child() {
					items.child_focus(gtk::DirectionType::TabForward);
				}
				show_group(e);
				return true;
			}
			if let Some(b) = w.downcast_ref::<gtk::Button>()
				&& b.child()
					.and_downcast::<gtk::Label>()
					.is_some_and(|l| l.label().starts_with(&lead))
			{
				self.take_tool(b);
				return true;
			}
		}
		false
	}

	/// The status bar's Zoom: the current document's magnification, insensitive outside the Handheld preview.
	pub fn zoom_shown(&self) {
		let tab = self.current_tab();
		let shown = tab.as_ref().and_then(|t| t.zoom_shown());
		let percent = shown.or_else(|| self.config.borrow().zoom()).unwrap_or(150);
		self.status.zoom.show(percent, shown.is_some() && !self.tiled());
		let computer = tab
			.as_ref()
			.is_some_and(|t| t.preview() == nspire_doc::PageSize::Computer);
		self.status.boldness_part.set_sensitive(computer && !self.tiled());
		self.status
			.row
			.set_level(&self.status.zoom_part, if computer { 6 } else { 0 });
		self.status
			.row
			.set_level(&self.status.boldness_part, if computer { 0 } else { 6 });
		if let Some(t) = &tab {
			t.show_boldness();
			t.rescale();
		}
		self.status
			.boldness
			.show(tab.map_or(150, |t| t.boldness()), computer && !self.tiled());
	}

	fn on_page_switched(&self, n: u32) {
		let current = self.notebook.nth_page(Some(n)).and_then(|p| {
			self.docs
				.borrow()
				.iter()
				.position(|d| d.holder.upcast_ref::<gtk::Widget>() == &p)
		});
		if let Some(a) = self.actions.borrow().get("document") {
			let i = current.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1);
			a.set_state(&i.to_variant());
		}
		let tab = current.and_then(|i| self.docs.borrow().get(i).cloned());
		if let Some(t) = tab.as_ref().filter(|t| !self.is_scratchpad(t)) {
			*self.last_document.borrow_mut() = Some(t.downgrade());
		}
		self.tiles.mark(tab.as_ref());
		self.refresh_document_ui(true);
	}

	fn rebuild_docs_menu(&self) {
		self.docs_menu.remove_all();
		for (i, d) in self.docs.borrow().iter().enumerate() {
			let item = gio::MenuItem::new(Some(&format!("{} {}.tns", i + 1, d.name())), None);
			item.set_action_and_target_value(
				Some("win.document"),
				Some(&i32::try_from(i).unwrap_or(i32::MAX).to_variant()),
			);
			self.docs_menu.append_item(&item);
		}
	}

	fn rebuild_recent_menu(&self) {
		self.recent_menu.remove_all();
		for (i, p) in self.config.borrow().recent().iter().enumerate() {
			let name = p
				.file_stem()
				.map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
			let item = gio::MenuItem::new(Some(&format!("{} {name}", i + 1)), None);
			item.set_action_and_target_value(Some("win.open-recent"), Some(&p.to_string_lossy().to_variant()));
			self.recent_menu.append_item(&item);
		}
	}

	// ----- screen capture -----

	/// Add a capture: Screen Capture window, clipboard, popup.
	pub fn add_capture(&self, shot: nspire_link::Screenshot) {
		let texture = self.captures.add(shot);
		self.hold_session();
		self.win.clipboard().set_texture(&texture);
		self.show_toast();
	}

	/// The text shown in progress dialogs for a place.
	pub fn place_text(&self, p: &Place) -> String {
		place_text(self, p)
	}
}

/// Scroll a group of Document Tools into sight once its items have their places: all of it, or from its name down.
fn show_group(group: &gtk::Expander) {
	let laid_out = Cell::new(false);
	group.add_tick_callback(move |e, _| {
		if !laid_out.replace(true) {
			return glib::ControlFlow::Continue;
		}
		let page = e.ancestor(gtk::ScrolledWindow::static_type());
		let page = page.and_downcast::<gtk::ScrolledWindow>();
		if let Some(s) = page
			&& let Some(b) = e.compute_bounds(&s)
		{
			let a = s.vadjustment();
			let top = a.value() + f64::from(b.y());
			a.clamp_page(top, top + f64::from(b.height()));
		}
		glib::ControlFlow::Break
	});
}

/// All that a menu says, for telling two menus apart.
fn menu_text(menu: &gio::MenuModel) -> String {
	let mut out = String::new();
	for i in 0..menu.n_items() {
		out.push('(');
		for name in [
			gio::MENU_ATTRIBUTE_LABEL,
			"key",
			gio::MENU_ATTRIBUTE_ACTION,
			gio::MENU_ATTRIBUTE_TARGET,
		] {
			if let Some(v) = menu.item_attribute_value(i, name, None) {
				out.push_str(&v.print(false));
			}
			out.push(',');
		}
		for link in [gio::MENU_LINK_SECTION, gio::MENU_LINK_SUBMENU] {
			if let Some(m) = menu.item_link(i, link) {
				out.push_str(&menu_text(&m));
			}
			out.push(';');
		}
		out.push(')');
	}
	out
}

/// The widget `name` in `w`.
fn named(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
	if w.widget_name() == name {
		return Some(w.clone());
	}
	std::iter::successors(w.first_child(), WidgetExt::next_sibling).find_map(|c| named(&c, name))
}

/// Which groups of Document Tools below `w` are open, by their labels from the top one down.
fn read_groups(w: &gtk::Widget, path: &str, groups: &mut HashMap<String, bool>) {
	let Some(e) = w.downcast_ref::<gtk::Expander>() else {
		let mut child = w.first_child();
		while let Some(c) = child {
			read_groups(&c, path, groups);
			child = c.next_sibling();
		}
		return;
	};
	let path = format!("{path}/{}", e.label().unwrap_or_default());
	if let Some(items) = e.child() {
		read_groups(&items, &path, groups);
	}
	groups.insert(path, e.is_expanded());
}

/// Add a menu's items to `b`, which is the group `path` of Document Tools: submenus as expanders (as `groups` has
/// them, else open at the top level), sections inside a submenu with a separator between them, labels led by their
/// `key` attribute (`1:Define`).
fn add_tools(b: &gtk::Box, menu: &gio::MenuModel, path: &str, groups: &HashMap<String, bool>) {
	let top = path.is_empty();
	for i in 0..menu.n_items() {
		if let Some(section) = menu.item_link(i, gio::MENU_LINK_SECTION) {
			if i > 0 && !top {
				b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
			}
			add_tools(b, &section, path, groups);
			continue;
		}
		let attr = |name: &str| {
			menu.item_attribute_value(i, name, Some(glib::VariantTy::STRING))
				.and_then(|v| v.get::<String>())
		};
		let mut label = attr(gio::MENU_ATTRIBUTE_LABEL).unwrap_or_default();
		if let Some(k) = attr("key") {
			label = format!("{k}:{label}");
		}
		if let Some(sub) = menu.item_link(i, gio::MENU_LINK_SUBMENU) {
			let items = gtk::Box::new(gtk::Orientation::Vertical, 0);
			items.set_margin_start(if top { 0 } else { 12 });
			let path = format!("{path}/{label}");
			add_tools(&items, &sub, &path, groups);
			let e = gtk::Expander::builder()
				.label(&label)
				.child(&items)
				.expanded(groups.get(&path).copied().unwrap_or(top))
				.name(&path)
				.build();
			b.append(&e);
			continue;
		}
		let l = gtk::Label::builder().label(&label).xalign(0.0).build();
		let button = gtk::Button::builder()
			.child(&l)
			.action_name(attr(gio::MENU_ATTRIBUTE_ACTION).unwrap_or_default().as_str())
			.css_classes(["flat"])
			.name(format!("{path}/{label}"))
			// A click leaves the keyboard on the page.
			.focus_on_click(false)
			.build();
		button.set_action_target_value(menu.item_attribute_value(i, gio::MENU_ATTRIBUTE_TARGET, None).as_ref());
		b.append(&button);
	}
}

/// TI's Document Tools text when the page has no application with menus.
fn empty_tools() -> gtk::Widget {
	let l = gtk::Label::builder()
		.label("Insert an application to enable this view.")
		.wrap(true)
		.margin_top(12)
		.build();
	l.add_css_class("dim-label");
	l.upcast()
}

/// List a computer folder.
fn list_computer(dir: &Path) -> std::io::Result<Vec<Row>> {
	let mut rows = Vec::new();
	for e in std::fs::read_dir(dir)? {
		let Ok(e) = e else { continue };
		let name = e.file_name().to_string_lossy().into_owned();
		if name.starts_with('.') {
			continue;
		}
		let path = e.path();
		// Follow symlinks for the kind and size; skip broken ones.
		let Ok(meta) = std::fs::metadata(&path) else { continue };
		rows.push(Row {
			entry: Entry::file(&name, meta.is_dir(), meta.len()),
			place: Place::Computer(path),
		});
	}
	Ok(rows)
}

#[cfg(test)]
mod tests {
	use super::{fit_screens, step10, typed_percent};

	#[test]
	fn window_fits_the_smallest_screen() {
		assert_eq!(fit_screens((1006, 704), &[]), (1006, 704));
		assert_eq!(fit_screens((1006, 704), &[(1920, 1080)]), (1006, 704));
		// 1920 x 1080 at 200 %, beside a 1366 x 768 screen.
		assert_eq!(fit_screens((1006, 704), &[(1366, 768), (960, 540)]), (960, 476));
	}

	#[test]
	fn typed_percents() {
		let r = (100, 500);
		assert_eq!(typed_percent(" 333% ", r), Some(333));
		assert_eq!(typed_percent("212.5", r), Some(213));
		assert_eq!(typed_percent("50", r), Some(100));
		assert_eq!(typed_percent("9000 %", r), Some(500));
		assert_eq!(typed_percent("big", r), None);
		assert_eq!(typed_percent("", r), None);
	}

	#[test]
	fn status_steps() {
		// TI 6.3: Fit 313 % → 310 → 300, then 300 → 310 → 320; Boldness 150 → 160 and back.
		let r = (100, 500);
		assert_eq!((step10(313, -1, r), step10(310, -1, r)), (310, 300));
		assert_eq!((step10(300, 1, r), step10(310, 1, r)), (310, 320));
		assert_eq!((step10(150, 1, r), step10(160, -1, r)), (160, 150));
		assert_eq!((step10(100, -1, r), step10(500, 1, r)), (100, 500));
		// A page not laid out yet shows 0 %.
		assert_eq!(step10(0, -1, r), 100);
	}
}
