//! One section of the Content Explorer: header with the collapse button, the `Look in:` row with the gear
//! (options) button, and the `Name` / `Size` list. The pane is a view; `window.rs` loads it and acts on it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};

use crate::model::format;
use crate::model::listing::{self, Column, Entry};
use crate::model::transfer::Place;

/// Which pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
	/// `Computer`.
	Computer,
	/// `Connected Handhelds`.
	Handheld,
}

/// What a pane shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
	/// A folder (a handheld's root is `/` on that handheld).
	Folder(Place),
	/// The list of connected handhelds.
	Handhelds,
}

/// One row: what it shows and where it is. A handheld row's place is that handheld's `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
	/// Shown name, kind and size.
	pub entry: Entry,
	/// Location.
	pub place: Place,
}

/// An entry of the `Look in` list.
#[derive(Clone, Debug)]
pub struct LookIn {
	/// Label.
	pub label: String,
	/// Icon name.
	pub icon: &'static str,
	/// Where it leads.
	pub target: Location,
}

/// The widgets of one Name cell, kept while the cell is bound so a rename can start in place.
#[derive(Clone, Debug)]
struct NameCell {
	stack: gtk::Stack,
	entry: gtk::Entry,
	editing: Rc<Cell<bool>>,
}

type RenameFn = Rc<dyn Fn(&Pane, String, String)>;
type RowFn = Rc<dyn Fn(&Pane, &Row, f64, f64, &gtk::Widget)>;
type DropFn = Rc<dyn Fn(&Pane, &glib::Value, &Row) -> bool>;

/// A Content Explorer pane. Clones share the pane.
#[derive(Clone)]
pub struct Pane(Rc<Inner>);

/// The pane's widgets and state.
pub struct Inner {
	/// Which pane.
	pub side: Side,
	/// Top-level widget.
	pub root: gtk::Box,
	/// Header title.
	pub title: gtk::Label,
	body: gtk::Box,
	/// The collapse (double chevron) button.
	pub collapse: gtk::Button,
	/// `Look in:` drop-down.
	pub look_in: gtk::DropDown,
	look_in_items: RefCell<Vec<LookIn>>,
	look_in_labels: gtk::StringList,
	updating: Cell<bool>,
	/// The gear (options) button.
	pub gear: gtk::MenuButton,
	/// The context menu.
	pub context: gtk::PopoverMenu,
	store: gio::ListStore,
	filter: gtk::CustomFilter,
	/// Selection over the filtered, sorted rows.
	pub selection: gtk::MultiSelection,
	/// The list.
	pub view: gtk::ColumnView,
	/// `Name` column.
	pub name_col: gtk::ColumnViewColumn,
	/// `Size` column.
	pub size_col: gtk::ColumnViewColumn,
	/// `Type` and `Date Modified`: Save to Handheld shows them, the Content Explorer does not.
	pub type_col: gtk::ColumnViewColumn,
	/// See `type_col`.
	pub date_col: gtk::ColumnViewColumn,
	/// Overlay holding the list and the empty-state text (drop target for the current folder).
	pub overlay: gtk::Overlay,
	empty: gtk::Label,
	location: RefCell<Location>,
	ti_only: Rc<Cell<bool>>,
	cells: RefCell<HashMap<String, NameCell>>,
	/// A rename to start once the list has bound the row's cell: the row's name, and what was typed when a new
	/// listing interrupted it.
	pending_rename: RefCell<Option<(String, Option<glib::GString>)>>,
	generation: Cell<u64>,
	refocus: Cell<bool>,
	on_rename: RefCell<Option<RenameFn>>,
	on_row_menu: RefCell<Option<RowFn>>,
	on_cell_drop: RefCell<Option<DropFn>>,
}

impl std::ops::Deref for Pane {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

fn row_of(obj: &glib::Object) -> Option<Row> {
	obj.downcast_ref::<glib::BoxedAnyObject>()
		.map(|b| b.borrow::<Row>().clone())
}

impl Pane {
	/// Build a pane titled `title` whose options and context menus show `menu`.
	pub fn new(side: Side, title: &str, menu: &gio::Menu) -> Pane {
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.add_css_class("ce-pane");
		root.set_vexpand(true);
		let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		header.add_css_class("ce-pane-header");
		let name = title;
		let title = gtk::Label::builder()
			.label(title)
			.xalign(0.0)
			.hexpand(true)
			.ellipsize(pango::EllipsizeMode::End)
			.build();
		let collapse = gtk::Button::from_icon_name("pan-up-symbolic");
		collapse.add_css_class("flat");
		collapse.set_tooltip_text(Some("Collapse"));
		collapse.update_property(&[gtk::accessible::Property::Label(&format!("Collapse {name}"))]);
		header.append(&title);
		header.append(&collapse);
		root.append(&header);

		let body = gtk::Box::new(gtk::Orientation::Vertical, 4);
		body.set_vexpand(true);
		body.set_margin_start(6);
		body.set_margin_end(6);
		body.set_margin_bottom(6);
		let look_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		look_row.set_margin_top(4);
		let look_label = gtk::Label::new(Some("Look in:"));
		let look_in_labels = gtk::StringList::new(&[]);
		let look_in = gtk::DropDown::new(Some(look_in_labels.clone()), None::<gtk::Expression>);
		look_in.set_hexpand(true);
		let gear = gtk::MenuButton::builder()
			.icon_name("emblem-system-symbolic")
			.always_show_arrow(true)
			.menu_model(menu)
			.tooltip_text("Options")
			.build();
		look_in.update_relation(&[gtk::accessible::Relation::LabelledBy(&[look_label.upcast_ref()])]);
		look_row.append(&look_label);
		look_row.append(&look_in);
		look_row.append(&gear);
		body.append(&look_row);

		let store = gio::ListStore::new::<glib::BoxedAnyObject>();
		let ti_only = Rc::new(Cell::new(false));
		let flag = ti_only.clone();
		let filter = gtk::CustomFilter::new(move |o| row_of(o).is_some_and(|r| listing::visible(&r.entry, flag.get())));
		let filtered = gtk::FilterListModel::new(Some(store.clone()), Some(filter.clone()));
		let view = gtk::ColumnView::new(None::<gtk::MultiSelection>);
		view.add_css_class("ce-list");
		view.set_vexpand(true);
		let sorter = |column: Column| {
			gtk::CustomSorter::new(move |a, b| match (row_of(a), row_of(b)) {
				(Some(a), Some(b)) => listing::compare(&a.entry, &b.entry, column).into(),
				_ => gtk::Ordering::Equal,
			})
		};
		let name_col = gtk::ColumnViewColumn::new(Some("Name"), None::<gtk::ListItemFactory>);
		name_col.set_expand(true);
		name_col.set_resizable(true);
		name_col.set_sorter(Some(&sorter(Column::Name)));
		let size_col = gtk::ColumnViewColumn::new(Some("Size"), None::<gtk::ListItemFactory>);
		// A little wider than TI's 60 px, which cuts `14,194 KB` short.
		size_col.set_fixed_width(80);
		size_col.set_sorter(Some(&sorter(Column::Size)));
		let type_col = gtk::ColumnViewColumn::new(Some("Type"), None::<gtk::ListItemFactory>);
		type_col.set_fixed_width(70);
		type_col.set_sorter(Some(&sorter(Column::Type)));
		type_col.set_visible(false);
		let date_col = gtk::ColumnViewColumn::new(Some("Date Modified"), None::<gtk::ListItemFactory>);
		date_col.set_fixed_width(195);
		date_col.set_sorter(Some(&sorter(Column::Modified)));
		date_col.set_visible(false);
		view.append_column(&name_col);
		view.append_column(&size_col);
		view.append_column(&type_col);
		view.append_column(&date_col);
		let sorted = gtk::SortListModel::new(Some(filtered), view.sorter());
		let selection = gtk::MultiSelection::new(Some(sorted));
		view.set_model(Some(&selection));
		view.sort_by_column(Some(&name_col), gtk::SortType::Ascending);

		// A Name column dragged wider scrolls inside the list: as a minimum width it widened the sidebar for good.
		let scrolled = gtk::ScrolledWindow::builder().child(&view).vexpand(true).build();
		scrolled.add_css_class("frame");
		let overlay = gtk::Overlay::new();
		overlay.set_child(Some(&scrolled));
		let empty = gtk::Label::builder()
			.wrap(true)
			.justify(gtk::Justification::Center)
			.halign(gtk::Align::Fill)
			.valign(gtk::Align::Center)
			// Below the column headers, and the pane keeps room for it: a short pane drew it over them.
			// shortcut: 32 px covers the header in Adwaita and a user gtk.css; measure the header if a theme exceeds it.
			.margin_top(32)
			.margin_start(12)
			.margin_end(12)
			.selectable(true)
			.visible(false)
			.build();
		empty.add_css_class("ce-empty");
		overlay.add_overlay(&empty);
		overlay.set_measure_overlay(&empty, true);
		body.append(&overlay);
		root.append(&body);

		// Screen readers name the list after the pane; the column view's inner list is the part with the focus.
		let by_title = [gtk::accessible::Relation::LabelledBy(&[title.upcast_ref()])];
		view.update_relation(&by_title);
		let mut child = view.first_child();
		while let Some(c) = child {
			if c.accessible_role() == gtk::AccessibleRole::List {
				c.update_relation(&by_title);
			}
			child = c.next_sibling();
		}
		// Parented to the Box: GtkStack and GtkColumnView do not release foreign children when disposed.
		let context = gtk::PopoverMenu::from_model(Some(menu));
		context.set_parent(&root);
		context.set_has_arrow(false);
		context.set_halign(gtk::Align::Start);

		let pane = Pane(Rc::new(Inner {
			side,
			root,
			title,
			body,
			collapse,
			look_in,
			look_in_items: RefCell::new(Vec::new()),
			look_in_labels,
			updating: Cell::new(false),
			gear,
			context,
			store,
			filter,
			selection,
			view,
			name_col,
			size_col,
			type_col,
			date_col,
			overlay,
			empty,
			location: RefCell::new(Location::Handhelds),
			ti_only,
			cells: RefCell::new(HashMap::new()),
			pending_rename: RefCell::new(None),
			generation: Cell::new(0),
			refocus: Cell::new(false),
			on_rename: RefCell::new(None),
			on_row_menu: RefCell::new(None),
			on_cell_drop: RefCell::new(None),
		}));
		pane.setup_factories();
		pane.setup_look_in_factory();
		let p = pane.downgrade();
		pane.collapse.connect_clicked(move |b| {
			if let Some(p) = p.upgrade() {
				let shown = !p.body.is_visible();
				p.body.set_visible(shown);
				b.set_icon_name(if shown { "pan-up-symbolic" } else { "pan-down-symbolic" });
				b.set_tooltip_text(Some(if shown { "Collapse" } else { "Expand" }));
			}
		});
		pane
	}

	/// A weak handle.
	pub fn downgrade(&self) -> WeakPane {
		WeakPane(Rc::downgrade(&self.0))
	}

	fn setup_look_in_factory(&self) {
		let factory = gtk::SignalListItemFactory::new();
		factory.connect_setup(|_, item| {
			let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
				return;
			};
			let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
			b.append(&gtk::Image::new());
			b.append(
				&gtk::Label::builder()
					.ellipsize(pango::EllipsizeMode::End)
					.xalign(0.0)
					.build(),
			);
			item.set_child(Some(&b));
		});
		let weak = self.downgrade();
		factory.connect_bind(move |_, item| {
			let (Some(item), Some(p)) = (item.downcast_ref::<gtk::ListItem>(), weak.upgrade()) else {
				return;
			};
			let Some(b) = item.child() else { return };
			let items = p.look_in_items.borrow();
			let Some(li) = usize::try_from(item.position()).ok().and_then(|i| items.get(i)) else {
				return;
			};
			if let Some(img) = b.first_child().and_downcast::<gtk::Image>() {
				img.set_icon_name((!li.icon.is_empty()).then_some(li.icon));
				img.set_visible(!li.icon.is_empty());
			}
			if let Some(l) = b.last_child().and_downcast::<gtk::Label>() {
				l.set_label(&li.label);
			}
		});
		self.look_in.set_factory(Some(&factory));
	}

	fn setup_factories(&self) {
		let name = gtk::SignalListItemFactory::new();
		let weak = self.downgrade();
		name.connect_setup(move |_, item| {
			let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
				return;
			};
			let Some(p) = weak.upgrade() else { return };
			let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
			let icon = gtk::Image::new();
			let label = gtk::Label::builder()
				.xalign(0.0)
				.ellipsize(pango::EllipsizeMode::End)
				.build();
			let entry = gtk::Entry::new();
			let stack = gtk::Stack::builder()
				.hexpand(true)
				.vhomogeneous(false)
				.interpolate_size(false)
				.build();
			stack.add_named(&label, Some("label"));
			stack.add_named(&entry, Some("entry"));
			b.append(&icon);
			b.append(&stack);
			let bound: Rc<RefCell<Option<Row>>> = Rc::new(RefCell::new(None));
			let editing = Rc::new(Cell::new(false));
			p.wire_cell(b.upcast_ref(), &bound);
			p.wire_rename(&stack, &entry, &bound, &editing);
			// SAFETY-free per-cell state: kept in a closure owned by the item's notify handler.
			let cell = NameCell {
				stack: stack.clone(),
				entry: entry.clone(),
				editing,
			};
			let weak = p.downgrade();
			item.connect_item_notify(move |item| {
				let Some(p) = weak.upgrade() else { return };
				let row = item.item().as_ref().and_then(row_of);
				let mut cells = p.cells.borrow_mut();
				if let Some(old) = bound.borrow().as_ref()
					&& cells.get(&old.entry.name).is_some_and(|c| c.stack == cell.stack)
				{
					cells.remove(&old.entry.name);
				}
				if let Some(r) = &row {
					icon.set_icon_name(Some(listing::icon_name(r.entry.kind)));
					icon.set_css_classes(&[os_class(&r.entry.name)]);
					label.set_label(&r.entry.name);
					cells.insert(r.entry.name.clone(), cell.clone());
				}
				drop(cells);
				if !cell.editing.get() {
					cell.stack.set_visible_child_name("label");
				}
				// After the bind: a focus grab here would run inside GTK's update of the list.
				if row.as_ref().map(|r| &r.entry.name) == p.pending_rename.borrow().as_ref().map(|(name, _)| name) {
					let weak = p.downgrade();
					glib::idle_add_local_once(move || {
						if let Some(p) = weak.upgrade() {
							p.try_rename();
						}
					});
				}
				*bound.borrow_mut() = row;
			});
			item.set_child(Some(&b));
		});
		self.name_col.set_factory(Some(&name));

		self.text_cells(&self.size_col, 1.0, |e| e.size.map(format::size_kb).unwrap_or_default());
		self.text_cells(&self.type_col, 0.0, |e| listing::type_text(e).to_owned());
		self.text_cells(&self.date_col, 0.0, |e| {
			e.modified
				.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
				.and_then(|d| i64::try_from(d.as_secs()).ok())
				.and_then(|s| glib::DateTime::from_unix_local(s).ok())
				.map(|d| date_text(&d))
				.unwrap_or_default()
		});
	}

	/// A column of one label per row, its text from the row's entry.
	fn text_cells(&self, col: &gtk::ColumnViewColumn, xalign: f32, text: fn(&Entry) -> String) {
		let cells = gtk::SignalListItemFactory::new();
		let weak = self.downgrade();
		cells.connect_setup(move |_, item| {
			let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
				return;
			};
			let Some(p) = weak.upgrade() else { return };
			let label = gtk::Label::builder()
				.xalign(xalign)
				.ellipsize(pango::EllipsizeMode::End)
				.build();
			let bound: Rc<RefCell<Option<Row>>> = Rc::new(RefCell::new(None));
			p.wire_cell(label.upcast_ref(), &bound);
			let l = label.clone();
			item.connect_item_notify(move |item| {
				let row = item.item().as_ref().and_then(row_of);
				l.set_label(&row.as_ref().map(|r| text(&r.entry)).unwrap_or_default());
				*bound.borrow_mut() = row;
			});
			item.set_child(Some(&label));
		});
		col.set_factory(Some(&cells));
	}

	/// Right-click and drop handling of one cell.
	fn wire_cell(&self, w: &gtk::Widget, bound: &Rc<RefCell<Option<Row>>>) {
		let click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
		let (weak, b, cw) = (self.downgrade(), bound.clone(), w.clone());
		click.connect_pressed(move |g, _, x, y| {
			let (Some(p), Some(row)) = (weak.upgrade(), b.borrow().clone()) else {
				return;
			};
			g.set_state(gtk::EventSequenceState::Claimed);
			let f = p.on_row_menu.borrow().clone();
			if let Some(f) = f {
				f(&p, &row, x, y, &cw);
			}
		});
		w.add_controller(click);
		// GTK selects a row when the button comes up; a drag that starts on an unselected row must carry that row.
		let press = gtk::GestureClick::builder()
			.button(gdk::BUTTON_PRIMARY)
			.propagation_phase(gtk::PropagationPhase::Capture)
			.build();
		let (weak, b) = (self.downgrade(), bound.clone());
		press.connect_pressed(move |g, _, _, _| {
			let (Some(p), Some(row)) = (weak.upgrade(), b.borrow().clone()) else {
				return;
			};
			let adding = g
				.current_event_state()
				.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
			if !adding && !p.selected().iter().any(|r| r.entry.name == row.entry.name) {
				p.select_names(&[&row.entry.name]);
			}
		});
		w.add_controller(press);
		let drop = gtk::DropTarget::new(glib::Type::INVALID, gdk::DragAction::COPY);
		drop.set_types(&[glib::BoxedAnyObject::static_type(), gdk::FileList::static_type()]);
		let b = bound.clone();
		drop.connect_accept(move |_, _| b.borrow().as_ref().is_some_and(|r| r.entry.is_container()));
		let (weak, b) = (self.downgrade(), bound.clone());
		drop.connect_drop(move |_, value, _, _| {
			let (Some(p), Some(row)) = (weak.upgrade(), b.borrow().clone()) else {
				return false;
			};
			let f = p.on_cell_drop.borrow().clone();
			f.is_some_and(|f| f(&p, value, &row))
		});
		w.add_controller(drop);
	}

	fn wire_rename(
		&self,
		stack: &gtk::Stack,
		entry: &gtk::Entry,
		bound: &Rc<RefCell<Option<Row>>>,
		editing: &Rc<Cell<bool>>,
	) {
		let finish = {
			let (weak, stack, entry, bound, editing) = (
				self.downgrade(),
				stack.clone(),
				entry.clone(),
				bound.clone(),
				editing.clone(),
			);
			Rc::new(move |commit: bool| {
				if !editing.replace(false) {
					return;
				}
				stack.set_visible_child_name("label");
				let (Some(p), Some(row)) = (weak.upgrade(), bound.borrow().clone()) else {
					return;
				};
				p.view.grab_focus();
				if commit {
					let f = p.on_rename.borrow().clone();
					if let Some(f) = f {
						f(&p, row.entry.name, entry.text().into());
					}
				}
			})
		};
		let f = finish.clone();
		entry.connect_activate(move |_| f(true));
		let keys = gtk::EventControllerKey::new();
		let f = finish.clone();
		keys.connect_key_pressed(move |_, key, _, _| {
			if key == gdk::Key::Escape {
				f(false);
				glib::Propagation::Stop
			} else {
				glib::Propagation::Proceed
			}
		});
		entry.add_controller(keys);
		let focus = gtk::EventControllerFocus::new();
		focus.connect_leave(move |c| {
			let Some(e) = c.widget() else { return };
			// Only the window may have lost the keys: GTK 4.14 does that for a moment after a menu item such as Rename.
			let kept = e.root().and_then(|r| r.focus()).is_some_and(|f| f.is_ancestor(&e));
			if !kept {
				finish(true);
			}
		});
		entry.add_controller(focus);
	}

	/// Called when an inline rename is committed: `(pane, old name, typed text)`.
	pub fn connect_rename(&self, f: impl Fn(&Pane, String, String) + 'static) {
		*self.on_rename.borrow_mut() = Some(Rc::new(f));
	}

	/// Called on a right-click on a row: `(pane, row, x, y, cell widget)`.
	pub fn connect_row_menu(&self, f: impl Fn(&Pane, &Row, f64, f64, &gtk::Widget) + 'static) {
		*self.on_row_menu.borrow_mut() = Some(Rc::new(f));
	}

	/// Called on a drop onto a folder or handheld row.
	pub fn connect_cell_drop(&self, f: impl Fn(&Pane, &glib::Value, &Row) -> bool + 'static) {
		*self.on_cell_drop.borrow_mut() = Some(Rc::new(f));
	}

	/// Start an inline rename of the row `name` (scrolled into view first); `false` if there is no such row.
	pub fn start_rename(&self, name: &str) -> bool {
		let Some(pos) = self.rows().iter().position(|r| r.entry.name == name) else {
			return false;
		};
		self.view.scroll_to(
			u32::try_from(pos).unwrap_or(u32::MAX),
			None,
			gtk::ListScrollFlags::NONE,
			None,
		);
		*self.pending_rename.borrow_mut() = Some((name.to_owned(), None));
		self.try_rename();
		true
	}

	/// Start the pending rename once the list has bound the row's cell (a frame or more after a scroll or reload).
	fn try_rename(&self) {
		let Some((name, typed)) = self.pending_rename.borrow().clone() else {
			return;
		};
		let Some(cell) = self.cells.borrow().get(&name).cloned() else {
			return;
		};
		self.pending_rename.take();
		cell.entry.set_text(typed.as_deref().unwrap_or(&name));
		cell.editing.set(true);
		cell.stack.set_visible_child_name("entry");
		cell.entry.grab_focus();
		if typed.is_some() {
			cell.entry.set_position(-1);
			return;
		}
		// Select the name without its extension, as file managers do.
		let stem = name.rfind('.').filter(|&i| i > 0).unwrap_or(name.len());
		cell.entry
			.select_region(0, i32::try_from(name[..stem].chars().count()).unwrap_or(-1));
	}

	/// The entry of an inline rename in progress (for tests and focus checks).
	pub fn rename_entry(&self) -> Option<gtk::Entry> {
		self.cells
			.borrow()
			.values()
			.find(|c| c.editing.get())
			.map(|c| c.entry.clone())
	}

	/// Give the keyboard to the list, now or once it has rows.
	pub fn take_focus(&self) {
		self.refocus.set(self.store.n_items() == 0);
		self.view.grab_focus();
	}

	/// Empty the list for a new folder, remembering whether it had the keyboard focus (removing the focused
	/// row moves the focus elsewhere; [`Pane::set_rows`] brings it back).
	pub fn clear_for_navigation(&self) {
		self.pending_rename.take();
		self.refocus
			.set(self.refocus.get() || self.root.focus_child().is_some());
		self.set_rows(Vec::new());
	}

	/// Replace the rows.
	pub fn set_rows(&self, rows: Vec<Row>) {
		// A rename goes on in the new rows. Leaving its entry here would commit a half-typed name.
		let renaming = self.cells.borrow().iter().find_map(|(name, cell)| {
			cell.editing.replace(false).then(|| {
				cell.stack.set_visible_child_name("label");
				(name.clone(), Some(cell.entry.text()))
			})
		});
		if let Some(renaming) = renaming
			&& rows.iter().any(|r| r.entry.name == renaming.0)
		{
			*self.pending_rename.borrow_mut() = Some(renaming);
		}
		let objs: Vec<glib::BoxedAnyObject> = rows.into_iter().map(glib::BoxedAnyObject::new).collect();
		// GTK 4.22 frees a focused row it drops and then reads it when the empty text takes the focus: a crash.
		// The list was losing the focus anyway; a navigation gives it back below.
		if let Some(root) = self.view.root()
			&& root.focus().is_some_and(|f| f.is_ancestor(&self.view))
		{
			root.set_focus(None::<&gtk::Widget>);
		}
		self.store.splice(0, self.store.n_items(), &objs);
		// Back to the list, unless the user put the focus elsewhere meanwhile (a replugged handheld).
		let free = |r: gtk::Root| r.focus().is_none_or(|f| f.is_ancestor(&self.root));
		if !objs.is_empty() && self.refocus.replace(false) && self.view.root().is_some_and(free) {
			self.view.grab_focus();
		}
	}

	/// Every row, in display order (filtered and sorted).
	pub fn rows(&self) -> Vec<Row> {
		(0..self.selection.n_items())
			.filter_map(|i| self.selection.item(i).as_ref().and_then(row_of))
			.collect()
	}

	/// Every row, hidden ones too.
	pub fn all_rows(&self) -> Vec<Row> {
		(0..self.store.n_items())
			.filter_map(|i| self.store.item(i).as_ref().and_then(row_of))
			.collect()
	}

	/// Selected rows, in display order.
	pub fn selected(&self) -> Vec<Row> {
		let set = self.selection.selection();
		(0..set.size())
			.filter_map(|n| self.selection.item(set.nth(u32::try_from(n).unwrap_or(u32::MAX))))
			.filter_map(|o| row_of(&o))
			.collect()
	}

	/// Select exactly the rows with these names.
	pub fn select_names(&self, names: &[&str]) {
		self.selection.unselect_all();
		for (i, r) in self.rows().iter().enumerate() {
			if names.contains(&r.entry.name.as_str()) {
				self.selection.select_item(u32::try_from(i).unwrap_or(u32::MAX), false);
			}
		}
	}

	/// What the pane shows.
	pub fn location(&self) -> Location {
		self.location.borrow().clone()
	}

	/// Show `location` with this `Look in` list (current entry first).
	pub fn set_location(&self, location: Location, look_in: Vec<LookIn>) {
		*self.location.borrow_mut() = location;
		self.updating.set(true);
		let labels: Vec<String> = look_in.iter().map(|l| l.label.clone()).collect();
		*self.look_in_items.borrow_mut() = look_in;
		let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
		self.look_in_labels.splice(0, self.look_in_labels.n_items(), &refs);
		self.look_in.set_selected(0);
		self.updating.set(false);
	}

	/// Where the `Look in` entry the user picked leads (`None` while the pane updates the list itself).
	pub fn picked_look_in(&self) -> Option<Location> {
		if self.updating.get() {
			return None;
		}
		let i = usize::try_from(self.look_in.selected()).ok()?;
		self.look_in_items.borrow().get(i).map(|l| l.target.clone())
	}

	/// Show `text` over the list (`None` hides it).
	pub fn set_empty(&self, text: Option<&str>) {
		self.empty.set_label(text.unwrap_or(""));
		self.empty.set_visible(text.is_some());
	}

	/// The empty-state text, if shown.
	pub fn empty_text(&self) -> Option<String> {
		self.empty.is_visible().then(|| self.empty.label().into())
	}

	/// Apply the content filter.
	pub fn set_ti_only(&self, on: bool) {
		self.ti_only.set(on);
		self.filter.changed(gtk::FilterChange::Different);
	}

	/// Enable or disable `Look in` and the gear.
	pub fn set_controls_enabled(&self, on: bool) {
		self.look_in.set_sensitive(on);
		self.gear.set_sensitive(on);
	}

	/// Whether the body is collapsed.
	pub fn collapsed(&self) -> bool {
		!self.body.is_visible()
	}

	/// Expand the body.
	pub fn expand(&self) {
		if self.collapsed() {
			self.collapse.emit_clicked();
		}
	}

	/// A new load generation; results of older loads are dropped.
	pub fn next_generation(&self) -> u64 {
		self.generation.set(self.generation.get() + 1);
		self.generation.get()
	}

	/// The current load generation.
	pub fn generation(&self) -> u64 {
		self.generation.get()
	}

	/// Pop up the context menu at `(x, y)` of `widget`.
	pub fn popup_menu(&self, widget: &gtk::Widget, x: f64, y: f64) {
		let (px, py) = widget
			.compute_point(&self.root, &gtk::graphene::Point::new(x as f32, y as f32))
			.map_or((x, y), |p| (f64::from(p.x()), f64::from(p.y())));
		self.context
			.set_pointing_to(Some(&gdk::Rectangle::new(px as i32, py as i32, 1, 1)));
		self.context.popup();
	}
}

/// CSS class colouring OS image icons per type (TI badges `.tcc2` blue, `.tco2` red, `.tct2` green).
fn os_class(name: &str) -> &'static str {
	match listing::extension(name).as_deref() {
		Some("tcc2" | "tcc" | "tnc" | "tmc") => "os-cas",
		Some("tco2" | "tco" | "tno" | "tmo") => "os-numeric",
		Some("tct2") => "os-exact",
		_ => "row-icon",
	}
}

/// A weak [`Pane`].
#[derive(Clone)]
pub struct WeakPane(std::rc::Weak<Inner>);

impl WeakPane {
	/// The pane, if it still exists.
	pub fn upgrade(&self) -> Option<Pane> {
		self.0.upgrade().map(Pane)
	}
}

/// TI's Date Modified: Java's medium date and time (`DateFormat.getDateTimeInstance`) as Java 22 writes it in US
/// English, `Dec 12, 2026, 7:35:12 PM` with a narrow space before PM.
fn date_text(d: &glib::DateTime) -> String {
	const MONTHS: [&str; 12] = [
		"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
	];
	let h = d.hour();
	format!(
		"{} {}, {}, {}:{:02}:{:02}\u{202f}{}",
		MONTHS[usize::try_from(d.month() - 1).unwrap_or(0) % 12],
		d.day_of_month(),
		d.year(),
		(h + 11) % 12 + 1,
		d.minute(),
		d.second(),
		if h < 12 { "AM" } else { "PM" }
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn dates_as_ti_writes_them() {
		let at = |h, m| glib::DateTime::from_utc(2026, 12, 2, h, m, 5.0).unwrap();
		assert_eq!(date_text(&at(19, 35)), "Dec 2, 2026, 7:35:05\u{202f}PM");
		assert_eq!(date_text(&at(0, 0)), "Dec 2, 2026, 12:00:05\u{202f}AM");
		assert_eq!(date_text(&at(12, 1)), "Dec 2, 2026, 12:01:05\u{202f}PM");
	}
}
