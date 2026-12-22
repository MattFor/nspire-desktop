//! The Documents Toolbox's Keypad tab: our own drawing of a CX II keypad (TI's faceplate is not used). Its keys
//! never take the keyboard, so the field being edited keeps it. Each key is replayed on that field as the
//! computer keyboard would send it, or opens one of TI's keypad popups, which the keys then drive
//! (`model::keypad` holds what each key does; ui-reference 12.4).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_doc::PageId;
use nspire_math::edit::Editor;

use super::mathview::MathEdit;
use super::window::{WeakWindow, Window};
use crate::model::keypad::{Act, KEYS, Key, Look, Nav, Popup, Section, grid};

/// Name of the app's own key controllers. Keys are replayed on these only: GTK's own controllers read the event
/// being delivered, which a replayed key does not have.
const KEYS_NAME: &str = "app-keys";

/// The faceplates of TI's keypad menu: setting value and label.
pub const FACEPLATES: &[(&str, &str)] = &[("dark", "Dark"), ("light", "Light"), ("outline", "Outline")];

/// A key controller the keypad can replay keys on.
pub fn controller() -> gtk::EventControllerKey {
	let k = gtk::EventControllerKey::new();
	k.set_name(Some(KEYS_NAME));
	k
}

/// Deliver a key press to `win`'s focus as GTK would: the app's controllers in the capture phase from the window
/// down, then at the focus and bubbling up; then a text field's own editing; then the window's shortcuts.
pub fn press(win: &gtk::Window, key: gdk::Key, state: gdk::ModifierType) -> bool {
	let focus = GtkWindowExt::focus(win);
	let mut chain: Vec<gtk::Widget> = Vec::new();
	let mut w = focus.clone();
	while let Some(x) = w {
		w = x.parent();
		chain.push(x);
	}
	let fire = |w: &gtk::Widget, phases: &[gtk::PropagationPhase]| {
		let list = w.observe_controllers();
		(0..list.n_items())
			.filter_map(|i| list.item(i).and_downcast::<gtk::EventControllerKey>())
			.filter(|c| c.name().is_some_and(|n| n.as_str() == KEYS_NAME) && phases.contains(&c.propagation_phase()))
			.any(|c| c.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0u32, &state]))
	};
	use gtk::PropagationPhase::{Bubble, Capture, Target};
	chain.iter().rev().any(|w| fire(w, &[Capture]))
		|| chain.first().is_some_and(|w| fire(w, &[Target, Bubble]))
		|| chain.iter().skip(1).any(|w| fire(w, &[Bubble]))
		|| focus.is_some_and(|f| edit_text(&f, key, state))
		|| shortcut(win, key, state)
}

/// Type `text` key by key, as the keyboard would.
fn type_text(win: &gtk::Window, text: &str) {
	for c in text.chars() {
		press(win, char_key(c), gdk::ModifierType::empty());
	}
}

/// The key that types `c` (through a value: `Key` has no safe constructor from a keyval).
pub(super) fn char_key(c: char) -> gdk::Key {
	gdk::unicode_to_keyval(u32::from(c))
		.to_value()
		.get::<gdk::Key>()
		.unwrap_or(gdk::Key::VoidSymbol)
}

/// What a text view or text entry does with a key on its own (GTK handles these keys without controllers).
fn edit_text(focus: &gtk::Widget, key: gdk::Key, state: gdk::ModifierType) -> bool {
	use gdk::Key as G;
	use gtk::MovementStep as M;
	let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
	let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
	let typed = key.to_unicode().filter(|c| !c.is_control() && !ctrl).map(String::from);
	let step = match key {
		G::Left => Some((M::VisualPositions, -1)),
		G::Right => Some((M::VisualPositions, 1)),
		G::Up => Some((M::DisplayLines, -1)),
		G::Down => Some((M::DisplayLines, 1)),
		G::Home => Some((M::DisplayLineEnds, -1)),
		G::End => Some((M::DisplayLineEnds, 1)),
		G::Page_Up => Some((M::Pages, -1)),
		G::Page_Down => Some((M::Pages, 1)),
		_ => None,
	};
	if let Some(v) = focus.downcast_ref::<gtk::TextView>() {
		match (key, step, typed) {
			(_, Some((s, n)), _) => v.emit_move_cursor(s, n, shift),
			(G::BackSpace, ..) => v.emit_backspace(),
			(G::Return, ..) => v.emit_insert_at_cursor("\n"),
			(G::Tab, ..) => v.emit_insert_at_cursor("\t"),
			(G::a, ..) if ctrl => v.emit_select_all(true),
			(G::c, ..) if ctrl => v.emit_copy_clipboard(),
			(G::x, ..) if ctrl => v.emit_cut_clipboard(),
			(G::v, ..) if ctrl => v.emit_paste_clipboard(),
			(_, _, Some(t)) => v.emit_insert_at_cursor(&t),
			_ => return false,
		}
		return true;
	}
	if let Some(t) = focus.downcast_ref::<gtk::Text>() {
		match (key, step, typed) {
			(_, Some((s, n)), _) if s != M::Pages => t.emit_move_cursor(s, n, shift),
			(G::BackSpace, ..) => t.emit_backspace(),
			(G::c, ..) if ctrl => t.emit_copy_clipboard(),
			(G::x, ..) if ctrl => t.emit_cut_clipboard(),
			(G::v, ..) if ctrl => t.emit_paste_clipboard(),
			(_, _, Some(s)) => t.emit_insert_at_cursor(&s),
			_ => return false,
		}
		return true;
	}
	false
}

/// The window's shortcut for a key, if it has one.
fn shortcut(win: &gtk::Window, key: gdk::Key, state: gdk::ModifierType) -> bool {
	let Some(app) = win.application() else { return false };
	app.actions_for_accel(&gtk::accelerator_name(key, state))
		.iter()
		.any(|detailed| {
			gio::Action::parse_detailed_name(detailed)
				.is_ok_and(|(name, target)| win.activate_action(&name, target.as_ref()).is_ok())
		})
}

fn nav_key(nav: Nav) -> gdk::Key {
	use gdk::Key as G;
	match nav {
		Nav::Left => G::Left,
		Nav::Right => G::Right,
		Nav::Up => G::Up,
		Nav::Down => G::Down,
		Nav::Return => G::Return,
		Nav::BackSpace => G::BackSpace,
		Nav::Tab => G::Tab,
		Nav::Escape => G::Escape,
		Nav::Home => G::Home,
		Nav::End => G::End,
		Nav::PageUp => G::Page_Up,
		Nav::PageDown => G::Page_Down,
	}
}

fn mods(shift: bool, ctrl: bool) -> gdk::ModifierType {
	let mut m = gdk::ModifierType::empty();
	if shift {
		m |= gdk::ModifierType::SHIFT_MASK;
	}
	if ctrl {
		m |= gdk::ModifierType::CONTROL_MASK;
	}
	m
}

/// The math field with the keyboard, if one has it.
fn math_focus(win: &gtk::Window) -> Option<MathEdit> {
	GtkWindowExt::focus(win).and_downcast::<MathEdit>()
}

/// The Notes text with the keyboard, if it has it (TI's text-only key results were seen in Notes only).
fn notes_text(w: &Window) -> Option<gtk::TextView> {
	let notes = w.current_tab()?.notes_view()?;
	GtkWindowExt::focus(&w.win)
		.filter(|f| f.is_ancestor(&notes.root))
		.and_downcast::<gtk::TextView>()
}

/// What a popup entry does.
#[derive(Clone)]
enum Run {
	Action(String, Option<glib::Variant>),
	Submenu(gio::MenuModel),
	Type(String),
	Press(gdk::Key, gdk::ModifierType),
	Template(usize),
	Catalog(String),
	Popup(Popup),
	Page(PageId),
	/// `insert-` and an application: on a page of the document shown last, a new one when none is open.
	App(&'static str),
}

/// One popup entry.
#[derive(Clone)]
struct Item {
	label: String,
	/// The key that picks it in a menu.
	key: Option<char>,
	enabled: bool,
	run: Run,
}

/// The open popup.
struct Open {
	kind: Popup,
	popover: gtk::Popover,
	grid: gtk::Grid,
	cols: usize,
	items: Vec<Item>,
	sel: usize,
	/// Menus above the shown submenu, with their selection.
	back: Vec<(Vec<Item>, usize)>,
}

impl Open {
	/// Menus pick by key; lists jump to the first entry with a letter.
	fn picks(&self) -> bool {
		matches!(self.kind, Popup::Menu | Popup::Context | Popup::Doc | Popup::Home)
	}

	fn jumps(&self) -> bool {
		matches!(self.kind, Popup::Catalog | Popup::Variables)
	}
}

/// The Keypad tab.
#[derive(Clone)]
pub struct Keypad(Rc<Inner>);

/// The tab's parts.
pub struct Inner {
	/// The tab's widget.
	pub root: gtk::Box,
	case: gtk::Box,
	faceplate: gtk::MenuButton,
	window: RefCell<Option<WeakWindow>>,
	shift: Cell<bool>,
	ctrl: Cell<bool>,
	caps: Cell<bool>,
	latches: RefCell<Vec<(Act, gtk::Button)>>,
	popup: RefCell<Option<Open>>,
}

impl std::ops::Deref for Keypad {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

impl Keypad {
	/// The keypad with a faceplate (`dark`, `light` or `outline`).
	pub fn new(faceplate: &str) -> Keypad {
		let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
		root.set_margin_start(6);
		root.set_margin_end(6);
		root.set_margin_top(4);
		root.set_margin_bottom(6);
		let menu = gio::Menu::new();
		for (id, label) in FACEPLATES {
			let item = gio::MenuItem::new(Some(label), None);
			item.set_action_and_target_value(Some("win.keypad-faceplate"), Some(&id.to_variant()));
			menu.append_item(&item);
		}
		let button = gtk::MenuButton::builder()
			.menu_model(&menu)
			.halign(gtk::Align::Start)
			.tooltip_text("Faceplate")
			.has_frame(false)
			.build();
		let case = gtk::Box::new(gtk::Orientation::Vertical, 10);
		case.add_css_class("keypad");
		root.append(&button);
		root.append(&case);
		let kp = Keypad(Rc::new(Inner {
			root,
			case,
			faceplate: button,
			window: RefCell::new(None),
			shift: Cell::new(false),
			ctrl: Cell::new(false),
			caps: Cell::new(false),
			latches: RefCell::new(Vec::new()),
			popup: RefCell::new(None),
		}));
		for section in [Section::Top, Section::Math, Section::Alpha] {
			let g = gtk::Grid::builder()
				.column_homogeneous(true)
				.column_spacing(if section == Section::Alpha { 3 } else { 5 })
				.row_spacing(if section == Section::Alpha { 4 } else { 1 })
				.build();
			if section == Section::Top {
				let pad = gtk::Box::new(gtk::Orientation::Vertical, 0);
				pad.add_css_class("keypad-touchpad");
				g.attach(&pad, 2, 0, 3, 3);
			}
			for k in KEYS.iter().filter(|k| k.section == section) {
				g.attach(&kp.key_widget(k), k.col, k.row, k.width, 1);
			}
			kp.case.append(&g);
		}
		kp.set_faceplate(faceplate);
		kp
	}

	/// Connect to the window; keyboard keys then drive an open popup too.
	pub fn attach(&self, w: &Window) {
		*self.window.borrow_mut() = Some(w.downgrade());
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		keys.connect_key_pressed(move |_, key, _, state| {
			let Some(kp) = weak.upgrade().map(Keypad) else {
				return glib::Propagation::Proceed;
			};
			if !kp.popup_shows() {
				return glib::Propagation::Proceed;
			}
			// Shortcuts such as Ctrl+S act as usual and close the popup.
			if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
				kp.close();
				return glib::Propagation::Proceed;
			}
			use gdk::Key as G;
			let act = match key {
				G::Escape => Act::Key(Nav::Escape, false, false),
				G::Left => Act::Key(Nav::Left, false, false),
				G::Right => Act::Key(Nav::Right, false, false),
				G::Up => Act::Key(Nav::Up, false, false),
				G::Down => Act::Key(Nav::Down, false, false),
				G::Return | G::KP_Enter => Act::Key(Nav::Return, false, false),
				_ => Act::None,
			};
			let Some(w) = kp.window() else {
				return glib::Propagation::Proceed;
			};
			let used = match (act, key.to_unicode()) {
				(Act::None, Some(c)) if c.is_alphanumeric() => kp.pick(&w, c),
				(Act::None, None) => return glib::Propagation::Proceed,
				(Act::None, _) => false,
				_ => kp.popup_key(&w, act),
			};
			if used {
				glib::Propagation::Stop
			} else {
				kp.close();
				glib::Propagation::Proceed
			}
		});
		w.win.add_controller(keys);
		// A click anywhere but on the keypad or the popup closes the popup, as autohide would.
		let click = gtk::GestureClick::new();
		click.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		let win = w.win.clone();
		click.connect_pressed(move |g, _, x, y| {
			let Some(kp) = weak.upgrade().map(Keypad) else { return };
			// A click on the popup itself arrives from the popup's own surface.
			if g.current_event().and_then(|e| e.surface()) != win.surface() {
				return;
			}
			let on_keypad = win
				.pick(x, y, gtk::PickFlags::DEFAULT)
				.is_some_and(|p| p.is_ancestor(&kp.root));
			if !on_keypad {
				kp.close();
			}
		});
		w.win.add_controller(click);
	}

	fn window(&self) -> Option<Window> {
		self.window.borrow().as_ref().and_then(WeakWindow::upgrade)
	}

	/// Show a faceplate (`dark`, `light` or `outline`; anything else is dark).
	pub fn set_faceplate(&self, id: &str) {
		let (id, label) = FACEPLATES
			.iter()
			.find(|(f, _)| *f == id)
			.copied()
			.unwrap_or(FACEPLATES[0]);
		for (f, _) in FACEPLATES {
			self.case.remove_css_class(&format!("keypad-{f}"));
		}
		self.case.add_css_class(&format!("keypad-{id}"));
		self.faceplate.set_label(label);
	}

	fn key_widget(&self, k: &'static Key) -> gtk::Widget {
		let label = gtk::Label::new(Some(k.label));
		let b = gtk::Button::builder()
			.child(&label)
			.tooltip_text(k.tip)
			.focusable(false)
			.focus_on_click(false)
			.build();
		b.set_widget_name(k.id);
		b.add_css_class("keypad-key");
		b.add_css_class(match k.look {
			Look::General => "key-general",
			Look::Number => "key-number",
			Look::Letter => "key-letter",
			Look::Ctrl => "key-ctrl",
			Look::Arrow => "key-arrow",
		});
		b.update_property(&[gtk::accessible::Property::Label(k.tip)]);
		let weak = Rc::downgrade(&self.0);
		b.connect_clicked(move |_| {
			if let Some(kp) = weak.upgrade() {
				Keypad(kp).click(k);
			}
		});
		if matches!(k.plain, Act::Shift | Act::Ctrl) {
			self.latches.borrow_mut().push((k.plain, b.clone()));
		}
		if k.section == Section::Alpha || k.look == Look::Arrow {
			return b.upcast();
		}
		let cell = gtk::Box::new(gtk::Orientation::Vertical, 0);
		let above = gtk::Label::new(Some(k.above));
		above.add_css_class("keypad-above");
		cell.append(&above);
		cell.append(&b);
		cell.upcast()
	}

	/// The key `id` (TI's name, as in `model::keypad`), for tests.
	pub fn key(&self, id: &str) -> Option<gtk::Button> {
		fn find(w: &gtk::Widget, id: &str) -> Option<gtk::Button> {
			if w.widget_name() == id {
				return w.downcast_ref::<gtk::Button>().cloned();
			}
			let mut c = w.first_child();
			while let Some(x) = c {
				if let Some(b) = find(&x, id) {
					return Some(b);
				}
				c = x.next_sibling();
			}
			None
		}
		find(self.case.upcast_ref(), id)
	}

	/// The shown popup's entries and the chosen one, for tests.
	pub fn popup_items(&self) -> Option<(Vec<String>, usize)> {
		self.popup
			.borrow()
			.as_ref()
			.map(|o| (o.items.iter().map(|i| i.label.clone()).collect(), o.sel))
	}

	/// The popup's entry `i`, for tests.
	pub fn popup_entry(&self, i: usize) -> Option<gtk::Widget> {
		let p = self.popup.borrow();
		let o = p.as_ref()?;
		o.grid.child_at((i % o.cols) as i32, (i / o.cols) as i32)
	}

	fn latch(&self, shift: bool, ctrl: bool) {
		self.shift.set(shift);
		self.ctrl.set(ctrl);
		for (act, b) in self.latches.borrow().iter() {
			let on = match act {
				Act::Shift => shift || self.caps.get(),
				_ => ctrl,
			};
			if on {
				b.add_css_class("latched");
			} else {
				b.remove_css_class("latched");
			}
			b.update_state(&[gtk::accessible::State::Pressed(if on {
				gtk::AccessibleTristate::True
			} else {
				gtk::AccessibleTristate::False
			})]);
		}
	}

	/// A key was clicked.
	fn click(&self, k: &'static Key) {
		let Some(w) = self.window() else { return };
		let (shift, ctrl) = (self.shift.get(), self.ctrl.get());
		let act = k.act(shift, ctrl);
		match act {
			Act::Shift => return self.latch(!shift, ctrl),
			Act::Ctrl => return self.latch(shift, !ctrl),
			Act::Caps => {
				self.caps.set(!self.caps.get());
				return self.latch(false, false);
			}
			_ => self.latch(false, false),
		}
		if !self.popup_key(&w, act) {
			self.run(&w, act);
		}
	}

	/// Whether a popup is in sight. One that went out of sight with its document closes, or it would take the keys.
	fn popup_shows(&self) -> bool {
		let shows = self.popup.borrow().as_ref().map(|o| o.popover.is_mapped());
		if shows == Some(false) {
			self.close();
		}
		shows == Some(true)
	}

	/// Give the current document the keyboard if something else has it.
	fn focus_document(&self, w: &Window) {
		let Some(t) = w.current_tab() else { return };
		if !GtkWindowExt::focus(&w.win).is_some_and(|f| f.is_ancestor(&t.root)) {
			t.focus_page();
		}
	}

	fn run(&self, w: &Window, act: Act) {
		let win: &gtk::Window = w.win.upcast_ref();
		if !matches!(act, Act::None | Act::Shift | Act::Ctrl | Act::Caps | Act::Click) {
			self.focus_document(w);
		}
		match act {
			Act::None | Act::Shift | Act::Ctrl | Act::Caps | Act::Click => {}
			Act::Type(s) => {
				let letter = s.len() == 1 && s.chars().all(|c| c.is_ascii_lowercase());
				if letter && self.caps.get() {
					type_text(win, &s.to_uppercase());
				} else {
					type_text(win, s);
				}
			}
			Act::Operator(s) | Act::Literal(s) => {
				// TI's operator keys on an empty Calculator entry line start with `Ans`.
				if let Some(e) = math_focus(win).filter(|e| e.has_css_class("calc-entry") && e.text().is_empty()) {
					e.insert_text("Ans");
				}
				match math_focus(win) {
					Some(e) if matches!(act, Act::Literal(_)) => e.insert_text(s),
					_ => type_text(win, s),
				}
			}
			Act::Key(nav, shift, ctrl) => {
				press(win, nav_key(nav), mods(shift, ctrl));
			}
			Act::CtrlLetter(c) => {
				press(win, char_key(c), gdk::ModifierType::CONTROL_MASK);
			}
			Act::Template(i) => {
				let _ = WidgetExt::activate_action(
					&w.win,
					"win.math-template",
					Some(&i32::try_from(i).unwrap_or(0).to_variant()),
				);
			}
			Act::Action(name) => {
				let _ = WidgetExt::activate_action(&w.win, &format!("win.{name}"), None);
			}
			Act::Popup(p) => self.open(w, p),
			Act::Quote => {
				if math_focus(win).is_some() {
					type_text(win, "\"\"");
					press(win, gdk::Key::Left, gdk::ModifierType::empty());
				} else {
					type_text(win, "\"");
				}
			}
			Act::Newline => match math_focus(win).filter(MathEdit::is_editable) {
				Some(e) => _ = e.edit(Editor::add_matrix_row),
				None => _ = press(win, gdk::Key::Return, gdk::ModifierType::empty()),
			},
			Act::Column => {
				if let Some(e) = math_focus(win).filter(MathEdit::is_editable) {
					e.edit(Editor::add_matrix_column);
				}
			}
			Act::Approx => {
				if notes_text(w).is_some() {
					type_text(win, "approx(");
				} else {
					press(win, gdk::Key::Return, gdk::ModifierType::CONTROL_MASK);
				}
			}
			Act::Clear => {
				if let Some(e) = math_focus(win).filter(MathEdit::is_editable) {
					e.edit(|ed| *ed = nspire_math::edit::Editor::from_text(""));
				} else if let Some(v) = notes_text(w).filter(|v| v.is_editable()) {
					// TI cleared a one-line note; whether it clears the line or the note is not observed.
					v.emit_move_cursor(gtk::MovementStep::DisplayLineEnds, -1, false);
					v.emit_move_cursor(gtk::MovementStep::DisplayLineEnds, 1, true);
					if v.buffer().has_selection() {
						v.emit_backspace();
					}
				}
			}
		}
	}

	/// Open a popup at the field with the keyboard.
	fn open(&self, w: &Window, kind: Popup) {
		self.close();
		// The popup reads which actions are enabled; a selection change may not have reached them yet.
		w.update_actions();
		let tab = w.current_tab();
		self.focus_document(w);
		let numbered = |m: &gio::MenuModel| menu_items(w, m);
		let (items, cols) = match (kind, &tab) {
			(Popup::Home, _) => (home_items(w), 1),
			(_, None) => return,
			(Popup::Menu, Some(tab)) => (
				tab.tools_menu().map(|m| numbered(m.upcast_ref())).unwrap_or_default(),
				1,
			),
			(Popup::Context, Some(tab)) => (context_items(tab), 1),
			(Popup::Doc, _) => (numbered(w.doc_menu().upcast_ref()), 1),
			(Popup::Sorter, Some(tab)) => (page_items(tab), 3),
			(Popup::Variables, Some(tab)) => {
				let calc = tab.calc_view().map(|v| v.variables_menu());
				let menu = calc
					.or_else(|| Some(tab.lists_view()?.variables_menu()))
					.or_else(|| {
						let figure = tab.geometry_view().or_else(|| tab.graphs_view()?.figure())?;
						Some(figure.variables_menu())
					})
					.unwrap_or_else(|| {
						let m = gio::Menu::new();
						m.append(Some("<none>"), Some("win.unavailable"));
						m
					});
				let mut items = numbered(menu.upcast_ref());
				for i in &mut items {
					i.key = None;
				}
				(items, 1)
			}
			(Popup::Templates, _) => (
				nspire_math::edit::palette()
					.iter()
					.enumerate()
					.map(|(i, t)| Item {
						label: t.name.to_owned(),
						key: None,
						enabled: true,
						run: Run::Template(i),
					})
					.collect(),
				7,
			),
			(Popup::Catalog, _) => (
				crate::model::catalog::catalog()
					.into_iter()
					.map(|r| Item {
						label: r.name,
						key: None,
						enabled: true,
						run: Run::Catalog(r.insert),
					})
					.collect(),
				1,
			),
			_ => {
				let (entries, cols) = grid(kind);
				let items = entries
					.iter()
					.map(|s| Item {
						label: (*s).to_owned(),
						key: None,
						enabled: true,
						run: Run::Type((*s).to_owned()),
					})
					.collect();
				(items, cols)
			}
		};
		if items.is_empty() {
			return;
		}
		let grid = gtk::Grid::builder().column_spacing(2).row_spacing(1).build();
		let popover = gtk::Popover::builder()
			.autohide(false)
			.has_arrow(false)
			.position(gtk::PositionType::Bottom)
			.build();
		popover.add_css_class("keypad-popup");
		if kind == Popup::Catalog || items.len() > 24 && cols == 1 {
			let scroll = gtk::ScrolledWindow::builder()
				.child(&grid)
				.hscrollbar_policy(gtk::PolicyType::Never)
				.min_content_height(260)
				.max_content_height(260)
				.propagate_natural_width(true)
				.build();
			popover.set_child(Some(&scroll));
		} else if kind != Popup::Sorter {
			popover.set_child(Some(&grid));
		}
		let over: &gtk::Widget = tab.as_ref().map_or(self.root.upcast_ref(), |t| t.root.upcast_ref());
		if kind == Popup::Sorter {
			// Room for the scrollbar, which lies over the pictures.
			grid.set_margin_end(12);
			let scroll = gtk::ScrolledWindow::builder()
				.child(&grid)
				.hscrollbar_policy(gtk::PolicyType::Never)
				.max_content_height((over.height() - 40).max(150))
				.propagate_natural_height(true)
				.build();
			popover.set_child(Some(&scroll));
		}
		popover.set_parent(over);
		// TI's home screen and page sorter cover the page; the others open at the field with the keyboard.
		let field = GtkWindowExt::focus(&w.win).and_then(|f| f.compute_bounds(over));
		if matches!(kind, Popup::Home | Popup::Sorter) {
			popover.set_pointing_to(Some(&gdk::Rectangle::new(0, 0, over.width().max(1), 1)));
		} else if let Some(b) = field {
			let r = gdk::Rectangle::new(b.x() as i32, b.y() as i32, b.width().max(1.0) as i32, b.height() as i32);
			popover.set_pointing_to(Some(&r));
		}
		let sel = match (kind, &tab) {
			(Popup::Sorter, Some(t)) => items
				.iter()
				.position(|i| matches!(i.run, Run::Page(p) if p == t.page()))
				.unwrap_or(0),
			_ => 0,
		};
		*self.popup.borrow_mut() = Some(Open {
			kind,
			popover: popover.clone(),
			grid,
			cols,
			items,
			sel,
			back: Vec::new(),
		});
		self.fill();
		popover.popup();
	}

	/// Close the popup.
	pub fn close(&self) {
		if let Some(o) = self.popup.borrow_mut().take() {
			o.popover.popdown();
			if o.popover.parent().is_some() {
				super::take_off(&o.popover);
			}
		}
	}

	/// Show the popup's entries, the chosen one marked.
	fn fill(&self) {
		let popup = self.popup.borrow();
		let Some(o) = popup.as_ref() else { return };
		while let Some(c) = o.grid.first_child() {
			o.grid.remove(&c);
		}
		let palette = (o.kind == Popup::Templates).then(nspire_math::edit::palette);
		let tab = self.window().and_then(|w| w.current_tab());
		let pictures = match (o.kind, &tab) {
			(Popup::Sorter, Some(t)) => t.page_pictures(),
			_ => Vec::new(),
		};
		for (i, item) in o.items.iter().enumerate() {
			let child: gtk::Widget = match (&palette, &item.run) {
				(Some(p), Run::Template(t)) => super::mathview::MathEdit::display(p[*t].row.clone()).upcast(),
				(_, Run::Page(_)) => {
					let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
					b.append(&gtk::Label::builder().label(&item.label).xalign(0.0).build());
					if let Some(p) = pictures.get(i) {
						p.frame.set_margin_start(0);
						b.append(&p.frame);
					}
					b.upcast()
				}
				_ => {
					let arrow = if matches!(item.run, Run::Submenu(_)) {
						"  \u{25B8}"
					} else {
						""
					};
					let text = match item.key {
						Some(k) => format!("{k}  {}{arrow}", item.label),
						None => format!("{}{arrow}", item.label),
					};
					let l = gtk::Label::new(Some(&nspire_math::chars::to_unicode(&text)));
					l.set_xalign(if o.cols == 1 { 0.0 } else { 0.5 });
					l.upcast()
				}
			};
			let b = gtk::Button::builder()
				.child(&child)
				.focusable(false)
				.focus_on_click(false)
				.sensitive(item.enabled)
				.tooltip_text(item.label.as_str())
				.css_classes(["flat"])
				.build();
			let weak = Rc::downgrade(&self.0);
			b.connect_clicked(move |_| {
				let Some(kp) = weak.upgrade().map(Keypad) else { return };
				if let Some(o) = kp.popup.borrow_mut().as_mut() {
					o.sel = i;
				}
				if let Some(w) = kp.window() {
					kp.take(&w);
				}
			});
			let (col, row) = (i % o.cols, i / o.cols);
			o.grid.attach(&b, col as i32, row as i32, 1, 1);
		}
		if let (Some(t), Some(scroll)) = (tab, scroll_of(&o.grid))
			&& o.kind == Popup::Sorter
		{
			let (weak, pictures) = (t.downgrade(), Rc::new(pictures));
			let grid = o.grid.downgrade();
			let draw = move |a: &gtk::Adjustment| {
				let Some(grid) = grid.upgrade() else { return };
				let (weak, pictures, a) = (weak.clone(), pictures.clone(), a.downgrade());
				grid.add_tick_callback(move |grid, _| {
					let tab = weak.upgrade().zip(a.upgrade());
					if tab.is_some_and(|(t, a)| t.draw_pictures(&pictures, grid, &a)) {
						glib::ControlFlow::Continue
					} else {
						glib::ControlFlow::Break
					}
				});
			};
			let a = scroll.vadjustment();
			draw(&a);
			a.connect_value_changed(draw.clone());
			a.connect_page_size_notify(draw);
		}
		drop(popup);
		self.mark();
	}

	/// Mark the chosen entry.
	fn mark(&self) {
		let popup = self.popup.borrow();
		let Some(o) = popup.as_ref() else { return };
		let mut chosen = None;
		let mut next = o.grid.first_child();
		for i in 0.. {
			let Some(b) = next else { break };
			next = b.next_sibling();
			if i == o.sel {
				b.add_css_class("keypad-sel");
				chosen = Some(b);
			} else {
				b.remove_css_class("keypad-sel");
			}
		}
		// Keep the chosen entry in view in a scrolled list.
		if let (Some(b), Some(scroll)) = (chosen, scroll_of(&o.grid)) {
			glib::idle_add_local_once(move || {
				if let Some(r) = b.compute_bounds(&scroll) {
					let adj = scroll.vadjustment();
					let (top, bottom) = (
						f64::from(r.y()) + adj.value(),
						f64::from(r.y() + r.height()) + adj.value(),
					);
					if top < adj.value() {
						adj.set_value(top);
					} else if bottom > adj.value() + adj.page_size() {
						adj.set_value(bottom - adj.page_size());
					}
				}
			});
		}
	}

	/// A key while a popup is open; `false` when the popup closed and the key should act as usual.
	fn popup_key(&self, w: &Window, act: Act) -> bool {
		if !self.popup_shows() {
			return false;
		}
		let (kind, cols, picks, jumps, submenu) = {
			let p = self.popup.borrow();
			let Some(o) = p.as_ref() else { return false };
			let submenu = o.items.get(o.sel).is_some_and(|i| matches!(i.run, Run::Submenu(_)));
			(o.kind, o.cols, o.picks(), o.jumps(), submenu)
		};
		let step = |d: isize| {
			if let Some(o) = self.popup.borrow_mut().as_mut() {
				let n = o.items.len() as isize;
				o.sel = (o.sel as isize + d).rem_euclid(n.max(1)) as usize;
			}
			self.mark();
		};
		match act {
			Act::Key(Nav::Escape, ..) => self.back_or_close(),
			Act::Key(Nav::Left, ..) if cols == 1 => self.back_or_close(),
			Act::Key(Nav::Right, ..) if cols == 1 => {
				if submenu {
					self.take(w);
				}
			}
			Act::Key(Nav::Left, ..) => step(-1),
			Act::Key(Nav::Right, ..) => step(1),
			Act::Key(Nav::Up, ..) => step(-(cols as isize)),
			Act::Key(Nav::Down, ..) => step(cols as isize),
			Act::Key(Nav::Return, ..) | Act::Click => self.take(w),
			Act::Popup(p) if p == kind => self.close(),
			Act::Type(s) if (picks || jumps) && s.chars().count() == 1 => {
				self.pick(w, s.chars().next().unwrap_or(' '));
			}
			_ => {
				self.close();
				return false;
			}
		}
		true
	}

	/// A digit or letter in a popup: a menu takes the entry with that key, a list jumps to the first entry
	/// starting with it. `false` for the other popups.
	fn pick(&self, w: &Window, c: char) -> bool {
		let c = c.to_ascii_uppercase();
		let (picks, found) = {
			let p = self.popup.borrow();
			let Some(o) = p.as_ref().filter(|o| o.picks() || o.jumps()) else {
				return false;
			};
			let found = o.items.iter().position(|i| {
				if o.picks() {
					i.key == Some(c)
				} else {
					i.label.chars().next().is_some_and(|f| f.to_ascii_uppercase() == c)
				}
			});
			(o.picks(), found)
		};
		if let Some(i) = found {
			if let Some(o) = self.popup.borrow_mut().as_mut() {
				o.sel = i;
			}
			if picks {
				self.take(w);
			} else {
				self.mark();
			}
		}
		true
	}

	fn back_or_close(&self) {
		let up = self.popup.borrow_mut().as_mut().and_then(|o| {
			let (items, sel) = o.back.pop()?;
			o.items = items;
			o.sel = sel;
			Some(())
		});
		if up.is_some() {
			self.fill();
		} else {
			self.close();
		}
	}

	/// Take the chosen entry.
	fn take(&self, w: &Window) {
		let Some(item) = self.popup.borrow().as_ref().and_then(|o| o.items.get(o.sel).cloned()) else {
			return;
		};
		if !item.enabled {
			return;
		}
		if let Run::Submenu(m) = &item.run {
			let items = menu_items(w, m);
			if let Some(o) = self.popup.borrow_mut().as_mut() {
				let above = std::mem::replace(&mut o.items, items);
				o.back.push((above, o.sel));
				o.sel = 0;
			}
			return self.fill();
		}
		self.close();
		let win: &gtk::Window = w.win.upcast_ref();
		match item.run {
			Run::Submenu(_) => {}
			Run::Action(name, target) => {
				let _ = WidgetExt::activate_action(&w.win, &name, target.as_ref());
			}
			Run::Type(s) => {
				self.focus_document(w);
				type_text(win, &s);
			}
			Run::Press(key, state) => {
				self.focus_document(w);
				press(win, key, state);
			}
			Run::Template(i) => self.run(w, Act::Template(i)),
			Run::Catalog(text) => {
				let _ = WidgetExt::activate_action(&w.win, "win.catalog-insert", Some(&text.to_variant()));
			}
			Run::Popup(p) => self.open(w, p),
			Run::Page(p) => {
				if let Some(t) = w.current_tab() {
					t.go_to(p);
					t.focus_page();
				}
			}
			Run::App(insert) => {
				match w.last_document() {
					Some(t) => w.show_tab(&t),
					None => _ = w.new_document(),
				}
				w.activate(insert);
			}
		}
	}
}

/// The scrolled window around a popup's entries, if it has one.
fn scroll_of(grid: &gtk::Grid) -> Option<gtk::ScrolledWindow> {
	grid.ancestor(gtk::ScrolledWindow::static_type()).and_downcast()
}

/// `on`: TI's home screen as a list, with its keys: the Scratchpad, the document commands, then the applications.
fn home_items(w: &Window) -> Vec<Item> {
	let m = gio::Menu::new();
	let add = |key: &str, label: &str, action: &str| {
		let i = gio::MenuItem::new(Some(label), Some(action));
		i.set_attribute_value("key", Some(&key.to_variant()));
		m.append_item(&i);
	};
	add("A", "Scratchpad: Calculate", "win.scratchpad-calculate");
	add("B", "Scratchpad: Graph", "win.scratchpad-graph");
	add("1", "New", "win.new");
	add("2", "Browse", "win.show-explorer");
	if w.recent_menu.n_items() == 0 {
		add("3", "Recent", "win.unavailable");
	} else {
		let i = gio::MenuItem::new_submenu(Some("Recent"), &w.recent_menu);
		i.set_attribute_value("key", Some(&"3".to_variant()));
		m.append_item(&i);
	}
	add("4", "Current", "win.last-document");
	add("5", "Settings...", "win.preferences");
	let mut items = menu_items(w, m.upcast_ref());
	items.extend(
		[
			("Calculator", "insert-calculator"),
			("Graphs", "insert-graphs"),
			("Geometry", "insert-geometry"),
			("Lists & Spreadsheet", "insert-lists"),
			("Data & Statistics", "insert-datastats"),
			("Notes", "insert-notes"),
		]
		.map(|(label, insert)| Item {
			label: label.to_owned(),
			key: None,
			enabled: true,
			run: Run::App(insert),
		}),
	);
	items
}

/// `ctrl ▲`: the document's pages.
fn page_items(tab: &super::editor::DocTab) -> Vec<Item> {
	let doc = tab.doc.borrow();
	doc.problems()
		.flat_map(|p| p.pages().map(|p| p.id()).collect::<Vec<_>>())
		.map(|id| Item {
			label: crate::model::doc::page_label(id),
			key: None,
			enabled: true,
			run: Run::Page(id),
		})
		.collect()
}

/// A menu model's entries, sections flattened, numbered as TI numbers menus (its `key` attribute, else 1-9 then
/// A-Z); an entry is enabled when its action is.
fn menu_items(w: &Window, menu: &gio::MenuModel) -> Vec<Item> {
	fn walk(w: &Window, menu: &gio::MenuModel, out: &mut Vec<Item>) {
		for i in 0..menu.n_items() {
			if let Some(section) = menu.item_link(i, gio::MENU_LINK_SECTION) {
				walk(w, &section, out);
				continue;
			}
			let attr = |name: &str| {
				menu.item_attribute_value(i, name, Some(glib::VariantTy::STRING))
					.and_then(|v| v.get::<String>())
			};
			let label = attr(gio::MENU_ATTRIBUTE_LABEL).unwrap_or_default().replace('_', "");
			let key = attr("key").and_then(|k| k.chars().next());
			if let Some(sub) = menu.item_link(i, gio::MENU_LINK_SUBMENU) {
				out.push(Item {
					label,
					key,
					enabled: true,
					run: Run::Submenu(sub),
				});
				continue;
			}
			let action = attr(gio::MENU_ATTRIBUTE_ACTION).unwrap_or_default();
			let target = menu.item_attribute_value(i, gio::MENU_ATTRIBUTE_TARGET, None);
			let enabled = action
				.strip_prefix("win.")
				.and_then(|a| w.win.lookup_action(a))
				.is_some_and(|a| a.is_enabled());
			out.push(Item {
				label,
				key,
				enabled,
				run: Run::Action(action, target),
			});
		}
	}
	let mut out = Vec::new();
	walk(w, menu, &mut out);
	let mut next = ('1'..='9').chain('A'..='Z');
	for item in &mut out {
		if item.key.is_none() {
			item.key = next.next();
		}
	}
	out
}

/// `ctrl menu`: the context menu of the field with the keyboard.
fn context_items(tab: &super::editor::DocTab) -> Vec<Item> {
	let mut out = Vec::new();
	if tab.calc_view().is_some() {
		out.push(("Clear History", Run::Action("win.calc-clear-history".into(), None)));
	}
	let ctrl = gdk::ModifierType::CONTROL_MASK;
	out.extend([
		("Cut", Run::Press(gdk::Key::x, ctrl)),
		("Copy", Run::Press(gdk::Key::c, ctrl)),
		("Paste", Run::Press(gdk::Key::v, ctrl)),
		("Symbols...", Run::Popup(Popup::Symbols)),
		("Math Templates...", Run::Popup(Popup::Templates)),
	]);
	out.into_iter()
		.zip(('1'..='9').chain('A'..='Z'))
		.map(|((label, run), key)| Item {
			label: label.to_owned(),
			key: Some(key),
			enabled: true,
			run,
		})
		.collect()
}
