//! The Calculator page: the history (entries left, results right, both drawn in 2D) above the structural 2D entry
//! line. Entries go to the problem's CAS engine as linear text with the document settings and the page's own `Ans`;
//! Enter evaluates, Ctrl+Enter approximates, Esc breaks a long evaluation. Up and Down move between a template's
//! fields, else select history items: Enter copies one to the entry line, Delete removes its pair. Every entry is
//! stored in the document with the variables it defined, and the entry line is stored when the page is left or the
//! document saved.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_cas::Cas;
use nspire_doc::apps::{App, Calculator, CalculatorEdit, HistoryEntry};
use nspire_doc::{Edit, PageSize, PaneId};
use nspire_math::format::CalculationMode;

use super::drawscreen::DrawScreen;
use super::editor::{DocTab, WeakTab};
use super::mathview::{MathEdit, MathView};
use crate::model::doc as model;
use crate::model::{calcmenu, catalog, wizards};

/// A Calculator pane. Clones share it.
#[derive(Clone)]
pub struct CalcView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Box,
	/// The entry line.
	pub entry: MathEdit,
	/// The Variables menu (Ctrl+L).
	pub vars: gtk::PopoverMenu,
	list: gtk::Box,
	scroll: gtk::ScrolledWindow,
	tab: WeakTab,
	pane: PaneId,
	busy: Cell<bool>,
	/// The selected history item: 2n is entry n, 2n + 1 its result.
	selected: Cell<Option<usize>>,
	/// The entry line as the document has it.
	stored: RefCell<String>,
	detached: Cell<bool>,
	/// History entries before the first row: a long history from a document shows its newest [`MAX_ROWS`].
	hidden: Cell<usize>,
}

impl std::ops::Deref for CalcView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// Utilities ▸ Catalog, Math Operators and Unit Conversions from TI's Catalog data (ui-reference 12.9): the `All`
/// list sorted, the `Math` list under its categories, the `Units` list with each unit's description.
/// Double-click or Enter inserts an entry into the current math field (`win.catalog-insert`).
pub fn catalog_bars() -> [gtk::Expander; 3] {
	[
		catalog_bar("Catalog", catalog::catalog(), "catalog-", false),
		catalog_bar("Math Operators", catalog::tab("Math"), "math-", false),
		catalog_bar("Unit Conversions", catalog::tab("Units"), "", true),
	]
}

/// Utilities ▸ Libraries (ui-reference 12.9.2): `Refresh Libraries`, then `Current Problem` with the `LibPub`
/// objects of `current`'s problem, then one closed category per library in MyLib with its `LibPub` objects. The
/// list is read again when the section opens and on Refresh.
pub fn libraries_bar(current: impl Fn() -> Option<DocTab> + 'static) -> gtk::Expander {
	let fill = move |holder: &gtk::Box| {
		while let Some(c) = holder.first_child() {
			holder.remove(&c);
		}
		let mut objects = current()
			.map(|t| nspire_doc::sym::problem_objects(&t.doc.borrow(), t.page().problem, catalog::CURRENT_PROBLEM))
			.unwrap_or_default();
		objects.extend(nspire_doc::sym::LibraryIndex::scan(&crate::libraries::folder()).objects);
		holder.append(&catalog_content(
			"Libraries",
			catalog::library_rows(&objects),
			"libs-",
			false,
		));
	};
	let fill = Rc::new(fill);
	let refresh = gtk::Button::builder()
		.label("Refresh Libraries")
		.halign(gtk::Align::Start)
		.css_classes(["flat"])
		.build();
	refresh.set_widget_name("libs-refresh");
	let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
	let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
	content.append(&refresh);
	content.append(&holder);
	let (h, f) = (holder.clone(), fill.clone());
	refresh.connect_clicked(move |b| {
		// The engines restart with the objects read again.
		let _ = b.activate_action("win.refresh-libraries", None);
		f(&h);
	});
	let bar = gtk::Expander::builder().label("Libraries").child(&content).build();
	bar.connect_expanded_notify(move |e| {
		if e.is_expanded() {
			(*fill)(&holder);
		}
	});
	bar
}

/// One bar: TI's categories as rows that open and close (all closed at first; ` ▸ ` separates the second level),
/// each entry named `prefix` + its name, its syntax as the tooltip. For units, the entries without a category
/// (Conversion Assistant, Conversion Symbol) are buttons above the list, as in TI.
fn catalog_bar(title: &str, rows: Vec<catalog::Row>, prefix: &str, units: bool) -> gtk::Expander {
	let content = catalog_content(title, rows, prefix, units);
	gtk::Expander::builder().label(title).child(&content).build()
}

/// A bar's list (named `title` for screen readers), the `Wizards On` check and the box under the list.
fn catalog_content(title: &str, rows: Vec<catalog::Row>, prefix: &str, units: bool) -> gtk::Box {
	let list = gtk::ListBox::new();
	list.update_property(&[gtk::accessible::Property::Label(title)]);
	list.set_activate_on_single_click(false);
	list.add_css_class("utilities-list");
	let (top, rows): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| units && r.category.is_empty());
	// TI marks entries with a wizard; the other names line up with them.
	let wands = rows.iter().any(|r| r.wizard);
	let mut inserts: Vec<Option<String>> = Vec::new();
	let mut syntaxes: Vec<String> = Vec::new();
	// Per row: the categories that must be open for it to show, and the category it opens and closes.
	let mut needs: Vec<Vec<String>> = Vec::new();
	let mut toggles: Vec<Option<String>> = Vec::new();
	let mut category = String::new();
	let heading = |text: &str, margin: i32| {
		let line = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		line.append(&gtk::Label::builder().label(text).xalign(0.0).hexpand(true).build());
		line.append(&gtk::Label::new(Some("▾")));
		let row = gtk::ListBoxRow::builder()
			.child(&line)
			.selectable(false)
			.margin_start(margin)
			.margin_end(8)
			.margin_top(4)
			.css_classes(["utilities-category"])
			.build();
		row.update_property(&[gtk::accessible::Property::Label(text)]);
		row.update_state(&[gtk::accessible::State::Expanded(Some(false))]);
		// One click opens or closes a category, as in TI; the list's double-click must not toggle it back.
		let click = gtk::GestureClick::new();
		click.connect_pressed(|g, n, _, _| {
			g.set_state(gtk::EventSequenceState::Claimed);
			if let Some(row) = g.widget().filter(|_| n == 1) {
				row.activate();
			}
		});
		row.add_controller(click);
		row
	};
	for r in rows {
		let level = i32::from(r.category.contains(" ▸ "));
		if r.category != category {
			let (first, second) = r.category.split_once(" ▸ ").unwrap_or((&r.category, ""));
			if !first.is_empty() && category.split(" ▸ ").next() != Some(first) {
				list.append(&heading(first, 4));
				inserts.push(None);
				syntaxes.push(String::new());
				needs.push(Vec::new());
				toggles.push(Some(first.to_owned()));
			}
			if !second.is_empty() {
				list.append(&heading(second, 16));
				inserts.push(None);
				syntaxes.push(String::new());
				needs.push(vec![first.to_owned()]);
				toggles.push(Some(r.category.clone()));
			}
			category.clone_from(&r.category);
		}
		needs.push(match category.split_once(" ▸ ") {
			Some((first, _)) => vec![first.to_owned(), category.clone()],
			None if category.is_empty() => Vec::new(),
			None => vec![category.clone()],
		});
		toggles.push(None);
		let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
		line.set_margin_start(if category.is_empty() { 4 } else { 16 + 12 * level });
		line.set_margin_end(8);
		// TI's private-use characters (ℯ, 𝒊, ᴇ, …) have no glyph in ordinary fonts.
		let shown = nspire_math::chars::to_unicode;
		if wands {
			line.set_spacing(4);
			line.append(&super::mathview::wizard_mark(r.wizard));
		}
		// TI greys its line for a problem without public objects; it cannot be chosen.
		let none = r.name == catalog::NO_PUBLIC_OBJECTS;
		let label = gtk::Label::builder()
			.label(shown(&r.name))
			.xalign(0.0)
			.hexpand(true)
			.build();
		if none {
			label.add_css_class("dim-label");
		}
		line.append(&label);
		let row = gtk::ListBoxRow::builder()
			.child(&line)
			.activatable(!r.insert.is_empty())
			.selectable(!none)
			.build();
		row.set_widget_name(&format!("{prefix}{}", r.name));
		if !r.syntax.is_empty() {
			row.set_tooltip_text(Some(&shown(&r.syntax)));
		}
		list.append(&row);
		inserts.push(Some(r.insert).filter(|i| !i.is_empty()));
		syntaxes.push(shown(&r.syntax));
	}
	// TI shows the selected entry's syntax in a box below the list.
	let help = super::mathview::help_box(&format!("{}help", if prefix.is_empty() { "units-" } else { prefix }));
	let h = help.clone();
	list.connect_row_selected(move |_, row| {
		let i = row.and_then(|r| usize::try_from(r.index()).ok());
		h.set_text(i.and_then(|i| syntaxes.get(i)).map_or("", String::as_str));
	});
	// TI: with `Wizards On` checked, an entry with a wizard opens its dialog in place of inserting text.
	let wizards_on = gtk::CheckButton::builder()
		.label("Wizards On")
		.margin_start(4)
		.visible(wands)
		.build();
	wizards_on.set_widget_name(&format!("{}wizards", if prefix.is_empty() { "units-" } else { prefix }));
	let on = wizards_on.clone();
	let open: Rc<RefCell<std::collections::HashSet<String>>> = Rc::default();
	let o = open.clone();
	list.set_filter_func(move |row| {
		let need = usize::try_from(row.index()).ok().and_then(|i| needs.get(i));
		need.is_none_or(|n| n.iter().all(|c| o.borrow().contains(c)))
	});
	list.connect_row_activated(move |l, row| {
		let Some(i) = usize::try_from(row.index()).ok() else {
			return;
		};
		if let Some(Some(c)) = toggles.get(i) {
			let now = !open.borrow().contains(c);
			if now {
				open.borrow_mut().insert(c.clone());
			} else {
				open.borrow_mut().remove(c);
			}
			if let Some(mark) = row.child().and_then(|b| b.last_child()).and_downcast::<gtk::Label>() {
				mark.set_text(if now { "▴" } else { "▾" });
			}
			row.update_state(&[gtk::accessible::State::Expanded(Some(now))]);
			l.invalidate_filter();
		} else if let Some(Some(text)) = inserts.get(i) {
			// The dialogs belong to the Calculator; elsewhere the text goes in as with Wizards On cleared.
			let dialog = wizards::catalog_dialog(text).filter(|_| {
				on.is_active()
					&& l.root()
						.and_downcast::<gtk::ApplicationWindow>()
						.and_then(|w| w.lookup_action("calc-dialog"))
						.is_some_and(|a| a.is_enabled())
			});
			match dialog {
				Some(id) => {
					let _ = l.activate_action("win.calc-dialog", Some(&id.to_variant()));
				}
				// Disabled unless a Calculator or Notes page of an editable document is active.
				None => {
					let _ = l.activate_action("win.catalog-insert", Some(&text.to_variant()));
				}
			}
		}
	});
	let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
	// TI: `Conversion Assistant` [Open], `Conversion Symbol (▶)` [Insert].
	let buttons = gtk::Grid::builder()
		.column_spacing(12)
		.row_spacing(6)
		.margin_start(24)
		.margin_top(6)
		.margin_bottom(6)
		.build();
	for (y, r) in (0..).zip(&top) {
		buttons.attach(&gtk::Label::builder().label(&r.name).xalign(0.0).build(), 0, y, 1, 1);
		let button = gtk::Button::with_label(if r.insert.is_empty() { "Open" } else { "Insert" });
		button.set_widget_name(&format!("units-{}", r.name));
		if r.insert.is_empty() {
			// The Conversion Assistant: OK inserts `_m▶_ft` where `win.catalog-insert` would.
			button.connect_clicked(|b| {
				let Some(parent) = b.root().and_downcast::<gtk::Window>() else {
					return;
				};
				let b = b.clone();
				glib::spawn_future_local(async move {
					if let Some((from, to)) = super::mathwiz::conversion_assistant(&parent).await {
						let text = catalog::conversion_text(&from, &to);
						let _ = b.activate_action("win.catalog-insert", Some(&text.to_variant()));
					}
				});
			});
		} else {
			button.set_action_name(Some("win.catalog-insert"));
			button.set_action_target_value(Some(&r.insert.to_variant()));
		}
		buttons.attach(&button, 1, y, 1, 1);
	}
	if !top.is_empty() {
		content.append(&buttons);
	}
	if matches!(prefix, "catalog-" | "math-") {
		content.append(
			&gtk::Label::builder()
				.label("Double-click on icon to insert item")
				.xalign(0.0)
				.margin_start(4)
				.css_classes(["dim-label"])
				.build(),
		);
	}
	// As in TI the list scrolls on its own, so the box under it stays in view.
	content.append(
		&gtk::ScrolledWindow::builder()
			.child(&list)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.min_content_height(super::mathview::SECTION_HEIGHT)
			.vexpand(true)
			.build(),
	);
	content.append(&wizards_on);
	content.append(&help);
	content
}

/// A Calculator menu item with a dialog of its own (`win.calc-dialog`, the dialog's id): TI's statistics
/// dialogs enter their command on OK and evaluate it.
pub fn open_dialog(tab: &DocTab, id: &str) {
	let (Some(v), Some(w)) = (tab.calc_view(), tab.window()) else {
		return;
	};
	if id == "addNewLine" {
		if v.entry.is_editable() && v.entry.edit(crate::model::mathwiz::add_new_line) {
			v.entry.grab_focus();
		}
		return;
	}
	let weak = Rc::downgrade(&v.0);
	let parent: gtk::Window = w.win.clone().upcast();
	if id == "ClearAZ" {
		glib::spawn_future_local(async move {
			let ok = super::dialogs::ask(
				&parent,
				"Clear a-z",
				"Clear 1-character variables a-z?",
				&["OK", "Cancel"],
				0,
			);
			if ok.await == Some(0)
				&& let Some(v) = weak.upgrade()
			{
				CalcView(v).evaluate("ClearAZ", false);
			}
		});
		return;
	}
	let vars = v.dialog_vars();
	// The math wizards put their command in the entry line; TI leaves it there unevaluated.
	if let paste @ ("polyRoots" | "deSolve") = id {
		let paste = paste.to_owned();
		glib::spawn_future_local(async move {
			let text = match paste.as_str() {
				"polyRoots" => super::mathwiz::find_roots(&parent, &vars).await,
				_ => super::mathwiz::de_solve(&parent).await,
			};
			if let Some(text) = text
				&& let Some(v) = weak.upgrade()
			{
				CalcView(v).insert_text(&text);
			}
		});
		return;
	}
	if let linear @ ("solveSystem" | "linSolveSystem") = id {
		let linear = linear == "linSolveSystem";
		glib::spawn_future_local(async move {
			if let Some((n, names)) = super::mathwiz::solve_system(&parent, linear).await
				&& let Some(v) = weak.upgrade()
				&& v.entry.is_editable()
			{
				v.entry
					.edit(|e| crate::model::mathwiz::insert_system(e, n, &names, linear));
				v.entry.grab_focus();
			}
		});
		return;
	}
	if id == "derivativeAt" {
		glib::spawn_future_local(async move {
			if let Some(row) = super::mathwiz::derivative_at(&parent).await
				&& let Some(v) = weak.upgrade()
				&& v.entry.is_editable()
			{
				v.entry.edit(|e| e.insert(row));
				v.entry.grab_focus();
			}
		});
		return;
	}
	let Some(d) = wizards::find(id) else { return };
	glib::spawn_future_local(async move {
		if let Some(command) = super::wizards::ask(&parent, d, &vars).await
			&& let Some(v) = weak.upgrade()
		{
			CalcView(v).evaluate(&command, false);
		}
	});
}

/// An expression in 2D, or the text as it is when it does not parse. Each can be narrower than its text: a long error
/// or text wraps, a long expression is cut off at the right (its tooltip and a click give it whole), so no row
/// widens the history past the pane.
fn math_or_text(text: &str) -> gtk::Widget {
	let label = |text: &str| {
		gtk::Label::builder()
			.label(text)
			.wrap(true)
			.wrap_mode(gtk::pango::WrapMode::WordChar)
			.build()
	};
	if text.starts_with("Error") {
		let l = label(text);
		l.add_css_class("calc-error");
		return l.upcast();
	}
	match nspire_math::parse(text) {
		Ok(n) => {
			let v = MathView::new(Some(&n));
			v.set_shrinkable();
			v.upcast()
		}
		Err(_) => label(text).upcast(),
	}
}

/// History rows built when a page opens: each is a dozen widgets made on the GTK thread, and a document can hold any
/// number of entries. Older entries stay in the document unseen; a ListView would show them all.
const MAX_ROWS: usize = 1000;

impl CalcView {
	/// The view of `calc` on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId, calc: &Calculator) -> CalcView {
		let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
		list.add_css_class("calc-history");
		// The scrollbar takes its own strip: drawn over the rows it hid the right end of every result.
		let scroll = gtk::ScrolledWindow::builder()
			.child(&list)
			.vexpand(true)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.overlay_scrolling(false)
			.build();
		let stored = calc
			.entry_line_expr()
			.map(|n| nspire_math::to_linear(&n).trim().to_owned())
			.unwrap_or_default();
		let entry = MathEdit::new();
		entry.set_text(&stored);
		entry.set_editable(!tab.is_read_only());
		entry.set_hexpand(true);
		entry.add_css_class("calc-entry");
		entry.update_property(&[gtk::accessible::Property::Label("Entry line")]);
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.append(&scroll);
		root.append(&entry);
		let vars = gtk::PopoverMenu::from_model(None::<&gio::MenuModel>);
		vars.set_position(gtk::PositionType::Top);
		vars.set_parent(&root);
		let v = CalcView(Rc::new(Inner {
			root,
			entry,
			vars,
			list,
			scroll,
			tab: tab.downgrade(),
			pane,
			busy: Cell::new(false),
			selected: Cell::new(None),
			stored: RefCell::new(stored),
			detached: Cell::new(false),
			hidden: Cell::new(calc.entries.len().saturating_sub(MAX_ROWS)),
		}));
		for e in &calc.entries[v.hidden.get()..] {
			v.add_row(e);
		}
		v.scroll_to_end();
		let weak = Rc::downgrade(&v.0);
		v.entry.connect_activate(move |e| {
			if let Some(v) = weak.upgrade() {
				CalcView(v).evaluate(&e.text(), false);
			}
		});
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&v.0);
		keys.connect_key_pressed(move |_, key, _, state| {
			let Some(v) = weak.upgrade().map(CalcView) else {
				return glib::Propagation::Proceed;
			};
			v.key(key, state)
		});
		v.entry.add_controller(keys);
		v
	}

	fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		use gdk::Key;
		let selected = self.selected.get();
		// A running entry gets Break, and a program that reads keys its getKey().
		if self.busy.get()
			&& let Some(t) = self.tab.upgrade()
			&& super::program::key(&t.cas(self.pane.problem), key, state) == glib::Propagation::Stop
		{
			return glib::Propagation::Stop;
		}
		match key {
			Key::Return | Key::KP_Enter if state.contains(gdk::ModifierType::CONTROL_MASK) => {
				self.evaluate(&self.entry.text(), true);
			}
			// Inside a template Up and Down move between its fields first.
			Key::Up | Key::KP_Up if selected.is_none() && self.entry.move_vertically(true) => {}
			Key::Down | Key::KP_Down if selected.is_none() && self.entry.move_vertically(false) => {}
			Key::Up | Key::KP_Up => self.move_selection(-1),
			Key::Down | Key::KP_Down => self.move_selection(1),
			Key::Return | Key::KP_Enter if selected.is_some() => self.copy_selected(),
			Key::Delete | Key::KP_Delete if selected.is_some() => self.delete_selected(),
			Key::Escape if selected.is_some() => self.select(None),
			_ => {
				// Typing goes back to the entry line.
				if selected.is_some() && (key.to_unicode().is_some() || key == Key::BackSpace) {
					self.select(None);
				}
				return glib::Propagation::Proceed;
			}
		}
		glib::Propagation::Stop
	}

	/// The history as shown: (input, result) linear texts.
	pub fn rows(&self) -> Vec<(String, String)> {
		let mut out = Vec::new();
		let mut c = self.list.first_child();
		while let Some(row) = c {
			let name = row.widget_name();
			if let Some((i, r)) = name.split_once('\u{1}') {
				out.push((i.to_owned(), r.to_owned()));
			}
			c = row.next_sibling();
		}
		out
	}

	/// Whether an entry is being evaluated.
	pub fn busy(&self) -> bool {
		self.busy.get()
	}

	/// The selected history item: 2n is the n-th entry, 2n + 1 its result.
	pub fn selected(&self) -> Option<usize> {
		self.selected.get()
	}

	fn add_row(&self, e: &HistoryEntry) {
		let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
		row.add_css_class("calc-row");
		// Tests and accessibility read the row's texts from its name.
		row.set_widget_name(&format!("{}\u{1}{}", e.input, e.display));
		let shown = e.output.as_deref().map(nspire_basic::output_lines).unwrap_or_default();
		// TI shows the echoes of Request and Text left-aligned on their own line, under the entry.
		let left = e.left && !shown.is_empty();
		if left {
			row.set_orientation(gtk::Orientation::Vertical);
		}
		for (text, align) in [(&e.input, gtk::Align::Start), (&e.display, gtk::Align::End)] {
			let w = math_or_text(text);
			// A program's lines stand above its result, right-aligned like TI's.
			let w = if align == gtk::Align::End && !shown.is_empty() {
				let lines = gtk::Box::new(gtk::Orientation::Vertical, 4);
				for line in &shown {
					let l = gtk::Label::new(Some(line));
					l.set_halign(if left { gtk::Align::Start } else { gtk::Align::End });
					// A long line ends at the page's edge; it must not widen the page.
					l.set_ellipsize(gtk::pango::EllipsizeMode::End);
					lines.append(&l);
				}
				w.set_halign(gtk::Align::End);
				lines.append(&w);
				lines.upcast()
			} else {
				w
			};
			w.set_halign(if left && align == gtk::Align::End {
				gtk::Align::Fill
			} else {
				align
			});
			w.set_valign(if shown.is_empty() {
				gtk::Align::Center
			} else {
				gtk::Align::Start
			});
			w.set_hexpand(align == gtk::Align::Start);
			w.set_tooltip_text(Some(text));
			// TI copies a history entry or result into the entry line.
			let click = gtk::GestureClick::new();
			let weak = Rc::downgrade(&self.0);
			let t = text.clone();
			click.connect_released(move |_, _, _, _| {
				if let Some(v) = weak.upgrade() {
					CalcView(v).insert_text(&t);
				}
			});
			w.add_controller(click);
			row.append(&w);
		}
		self.list.append(&row);
	}

	fn row_widget(&self, index: usize) -> Option<gtk::Widget> {
		let mut c = self.list.first_child();
		for _ in 0..index {
			c = c?.next_sibling();
		}
		c
	}

	fn slot_widget(&self, slot: usize) -> Option<gtk::Widget> {
		let first = self.row_widget(slot / 2)?.first_child()?;
		if slot.is_multiple_of(2) {
			Some(first)
		} else {
			first.next_sibling()
		}
	}

	fn select(&self, slot: Option<usize>) {
		if let Some(w) = self.selected.get().and_then(|s| self.slot_widget(s)) {
			w.remove_css_class("calc-selected");
		}
		self.selected.set(slot);
		let Some(w) = slot.and_then(|s| self.slot_widget(s)) else {
			return;
		};
		w.add_css_class("calc-selected");
		if let Some(b) = w.compute_bounds(&self.list) {
			self.scroll
				.vadjustment()
				.clamp_page(f64::from(b.y()), f64::from(b.y() + b.height()));
		}
	}

	/// Up (`-1`) and Down (`1`): from the entry line, Up selects the newest result, then its entry, then the
	/// result before; Down past the newest result returns to the entry line.
	fn move_selection(&self, delta: isize) {
		let slots = self.rows().len() * 2;
		let next = match self.selected.get() {
			None if delta < 0 => slots.checked_sub(1),
			None => None,
			Some(s) => s
				.checked_add_signed(delta)
				.map_or(Some(0), |n| (n < slots).then_some(n)),
		};
		self.select(next);
	}

	fn copy_selected(&self) {
		let Some(s) = self.selected.get() else { return };
		let text = self
			.rows()
			.get(s / 2)
			.map(|(i, r)| if s % 2 == 0 { i.clone() } else { r.clone() });
		self.select(None);
		if let Some(t) = text {
			self.insert_text(&t);
		}
	}

	/// Delete on a selected item removes its history pair, as one undo step.
	fn delete_selected(&self) {
		let (Some(s), Some(tab)) = (self.selected.get(), self.tab.upgrade()) else {
			return;
		};
		if tab.is_read_only() {
			return;
		}
		let edit = Edit::Calculator {
			pane: self.pane,
			edit: CalculatorEdit::Remove(self.hidden.get() + s / 2),
		};
		let Some(row) = self.row_widget(s / 2) else { return };
		self.select(None);
		if tab.apply_from(edit, Some(self.pane)) {
			self.list.remove(&row);
		}
		let slots = self.rows().len() * 2;
		self.select((slots > 0).then(|| s.min(slots - 1)));
	}

	/// Insert linear text at the entry line's caret (in 2D where it parses) and give it the keyboard.
	pub fn insert_text(&self, text: &str) {
		if !self.entry.is_editable() {
			return;
		}
		self.entry.insert_text(text);
		self.entry.grab_focus();
	}

	/// A menu item's text (`factor(▮)`, see `model::calcmenu::apply`) at the entry line's caret.
	pub fn insert_item(&self, spec: &str) {
		if !self.entry.is_editable() {
			return;
		}
		self.entry.edit(|e| calcmenu::apply(e, spec));
		self.entry.grab_focus();
	}

	/// The Variables menu (also Actions ▸ Recall Definition): the problem's variables and functions by name;
	/// choosing one inserts it. A grey `<none>` when the problem has none.
	pub fn show_variables(&self) {
		self.vars.set_menu_model(Some(&self.variables_menu()));
		if let Some(b) = self.entry.compute_bounds(&self.root) {
			let r = gdk::Rectangle::new(b.x() as i32, b.y() as i32, b.width() as i32, b.height() as i32);
			self.vars.set_pointing_to(Some(&r));
		}
		self.vars.popup();
	}

	/// The Variables menu's entries.
	pub fn variables_menu(&self) -> gio::Menu {
		let menu = gio::Menu::new();
		let Some(tab) = self.tab.upgrade() else { return menu };
		let mut names: Vec<String> = tab
			.doc
			.borrow()
			.problem(self.pane.problem)
			.map(|p| p.variables())
			.unwrap_or_default()
			.into_iter()
			.filter(|v| !v.is_hidden())
			.map(|v| v.name)
			.collect();
		names.sort_by_key(|n| n.to_lowercase());
		for n in &names {
			let i = gio::MenuItem::new(Some(n), None);
			i.set_action_and_target_value(Some("win.calc-insert"), Some(&n.to_variant()));
			menu.append_item(&i);
		}
		if names.is_empty() {
			menu.append(Some("<none>"), Some("win.unavailable"));
		}
		menu
	}

	/// The problem's variables by kind, for the dialogs' fields.
	pub fn dialog_vars(&self) -> super::wizards::Vars {
		let tab = self.tab.upgrade();
		tab.map(|t| super::wizards::Vars::of(&t, self.pane.problem))
			.unwrap_or_default()
	}

	fn scroll_to_end(&self) {
		let adj = self.scroll.vadjustment();
		glib::idle_add_local_once(move || adj.set_value(adj.upper()));
	}

	/// This Calculator's `Ans`, from its history.
	fn answer(&self, tab: &DocTab) -> Option<nspire_math::MathNode> {
		match tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			Ok(App::Calculator(c)) => model::last_answer(&c.entries),
			_ => None,
		}
	}

	/// Evaluate an entry (Enter; `approx` for Ctrl+Enter) and add it to the history.
	pub fn evaluate(&self, text: &str, approx: bool) {
		let text = text.trim().to_owned();
		if text.is_empty() || self.busy.get() {
			return;
		}
		let Some(tab) = self.tab.upgrade() else { return };
		if tab.is_read_only() {
			return;
		}
		self.select(None);
		let mut settings = tab.doc.borrow().display_settings();
		if approx {
			settings.calculation = CalculationMode::Approximate;
		}
		let node = match nspire_math::parse(&text) {
			Ok(n) => n,
			Err(e) => {
				let entry = model::history_entry(&text, None, &Err(format!("Error: {}", e.message)));
				self.commit(&tab, entry, &[], &[]);
				return;
			}
		};
		self.busy.set(true);
		let cas = tab.cas(self.pane.problem);
		let ans = self.answer(&tab);
		let v = self.clone();
		// Programs run on the engine's thread; their dialogs come back here.
		let (dialogs, asked) = async_channel::unbounded();
		if let Some(w) = tab.window() {
			let weak = Rc::downgrade(&self.0);
			super::program::serve_dialogs(w.win.clone().upcast(), asked, move |screen| {
				if let Some(v) = weak.upgrade() {
					CalcView(v).show_drawing(screen);
				}
			});
		}
		// TI draws on the handheld and in the handheld view only.
		let screen = (tab.preview() == PageSize::Handheld).then(Arc::<DrawScreen>::default);
		let mut io = super::program::ProgramIo::new(dialogs, &cas, screen.clone());
		glib::spawn_future_local(async move {
			let n = node.clone();
			let result = cas
				.call(move |c| {
					c.set_ans(ans);
					let before = c.definitions();
					let r = nspire_basic::run_entry(c, &n, &settings, &mut io);
					let at = r.as_ref().err().and_then(|e| e.program.clone().zip(e.line));
					let r = r.map_err(|e| model::error_text(&e.error));
					(r, at, before, c.definitions(), io.lines)
				})
				.await;
			v.busy.set(false);
			let (r, at, before, after, lines) = result.unwrap_or_else(|| {
				(
					Err("Error: Internal error".to_owned()),
					None,
					Vec::new(),
					Vec::new(),
					nspire_basic::Shown::default(),
				)
			});
			if let Some(s) = screen {
				s.finish(r.is_err());
			}
			let Some(tab) = v.tab.upgrade() else { return };
			let mut entry = model::history_entry(&text, Some(&node), &r);
			// What a program showed (Disp, Text), saved with the entry as TI does.
			entry.left = lines.left();
			entry.output = nspire_basic::output_tree(&lines.into_lines(), entry.left);
			v.commit(&tab, entry, &before, &after);
			if let (Some((name, line)), Err(text)) = (at, r) {
				super::progactions::failed(&tab, v.pane, &name, line, &text);
			}
		});
	}

	/// The drawing screen of the running program, over the history and the entry line until a key leaves it.
	fn show_drawing(&self, screen: Arc<DrawScreen>) {
		if self.detached.get() {
			return;
		}
		let (keys, back) = (Rc::downgrade(&self.0), Rc::downgrade(&self.0));
		super::drawscreen::open(
			&self.root,
			screen,
			move |key, state| {
				let tab = keys.upgrade().and_then(|v| Some((v.tab.upgrade()?, v.pane.problem)));
				tab.map_or(glib::Propagation::Proceed, |(t, problem)| {
					super::program::key(&t.cas(problem), key, state)
				})
			},
			move || {
				if let Some(v) = back.upgrade().map(CalcView) {
					v.scroll_to_end();
					v.entry.grab_focus();
				}
			},
		);
	}

	fn commit(
		&self,
		tab: &DocTab,
		entry: HistoryEntry,
		before: &[(String, nspire_cas::Definition)],
		after: &[(String, nspire_cas::Definition)],
	) {
		let vars = tab
			.doc
			.borrow()
			.problem(self.pane.problem)
			.map(|p| p.variables())
			.unwrap_or_default();
		let mut edits = vec![Edit::Calculator {
			pane: self.pane,
			edit: CalculatorEdit::Push(entry.clone()),
		}];
		// The stored entry line empties in the same step, so Undo takes back both.
		if !self.stored.borrow().is_empty() {
			edits.push(Edit::Calculator {
				pane: self.pane,
				edit: CalculatorEdit::SetEntryLine(None),
			});
		}
		edits.extend(model::variable_edits(self.pane.problem, &vars, before, after));
		if tab.transaction("Calculate", edits, Some(self.pane), true) {
			self.add_row(&entry);
			self.entry.set_text("");
			self.stored.borrow_mut().clear();
			self.scroll_to_end();
		}
		// A drawing screen over the page keeps the keys.
		if self.entry.is_visible() {
			self.entry.grab_focus();
		}
	}

	/// The page is re-rendered: this view never stores again.
	pub fn detach(&self) {
		self.detached.set(true);
	}

	/// Store the entry line in the document when it changed. Text that does not parse stays out (the document
	/// holds the entry line as a math tree). An entry that runs is still in the line: a Save or a question before the
	/// document closes must not miss it.
	pub fn flush(&self) {
		if self.detached.get() {
			return;
		}
		let Some(tab) = self.tab.upgrade() else { return };
		if tab.is_read_only() {
			return;
		}
		let text = self.entry.text().trim().to_owned();
		if text == *self.stored.borrow() {
			return;
		}
		let expr = match text.as_str() {
			"" => None,
			t => match nspire_math::parse(t) {
				Ok(n) => Some(n),
				Err(_) => return,
			},
		};
		let edit = Edit::Calculator {
			pane: self.pane,
			edit: CalculatorEdit::SetEntryLine(expr),
		};
		if tab.apply_from(edit, Some(self.pane)) {
			*self.stored.borrow_mut() = text;
		}
	}

	/// Actions ▸ Clear History. The entry line keeps what was typed.
	pub fn clear_history(&self) {
		let Some(t) = self.tab.upgrade() else { return };
		let edit = Edit::Calculator {
			pane: self.pane,
			edit: CalculatorEdit::Clear,
		};
		self.select(None);
		if t.apply_from(edit, Some(self.pane)) {
			self.hidden.set(0);
			while let Some(c) = self.list.first_child() {
				self.list.remove(&c);
			}
		}
	}
}
