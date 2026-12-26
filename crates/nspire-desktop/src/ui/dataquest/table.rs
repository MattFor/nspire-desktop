//! The Table view of a DataQuest page: every run's columns side by side. The cells of manual columns are typed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use nspire_doc::apps::{DataColumn, DataWorld, MAX_DATA_ROWS, Run, Vernier};

use super::DataQuestView;

/// Columns shown over all runs, far above what a handheld records: GTK builds a cell for each column of every row it
/// shows, and a hostile file may hold thousands of columns.
const MAX_TABLE_COLUMNS: usize = 512;

/// Columns added before the window takes its turn.
const COLUMNS_AT_ONCE: usize = 4;

/// What the theme keeps free left and right of a heading, together.
const HEAD_PADDING: i32 = 14;

/// A cell that shows now: its widget, and the place of its column and its row.
struct Bound {
	widget: gtk::Widget,
	column: usize,
	row: usize,
}

/// The columns of all runs and the cells that show.
pub struct Table {
	/// The widget.
	pub view: gtk::ColumnView,
	rows: gtk::StringList,
	columns: RefCell<Vec<DataColumn>>,
	bound: RefCell<Vec<Bound>>,
	/// The columns are headed for the only run, without its name.
	alone: Cell<bool>,
	/// Set while cells are filled: their text is not typed then.
	filling: Cell<bool>,
	/// More columns are on their way.
	growing: Cell<bool>,
}

/// A column the table shows: its run and its width.
type Shown<'a> = (&'a Run, &'a DataColumn, i32);

/// The columns that the page does not hide.
fn shown<'a>(world: &'a DataWorld, page: &'a Vernier) -> impl Iterator<Item = Shown<'a>> {
	let all = world.runs.iter().flat_map(|r| r.columns.iter().map(move |c| (r, c)));
	let stored = |c: &DataColumn| page.table.iter().find(|t| Some(t.0) == c.id);
	all.filter_map(move |(r, c)| match stored(c) {
		Some((_, false, _)) => None,
		// TI's 65 pixels are a column of 90 here.
		Some((.., width)) => Some((r, c, (*width).clamp(40, 400) as i32 * 90 / 65)),
		None => Some((r, c, 90)),
	})
	.take(MAX_TABLE_COLUMNS)
}

/// The rows shown: a manual column leaves an empty one to type into.
fn row_count(columns: &[DataColumn]) -> usize {
	let used = columns.iter().map(|c| c.values.len()).max().unwrap_or(0);
	if columns.iter().any(|c| c.manual) {
		(used + 1).max(20).min(MAX_DATA_ROWS.max(used))
	} else {
		used
	}
}

impl Table {
	/// The table of `world`; typed cells go to `owner`.
	pub fn new(world: &DataWorld, owner: &DataQuestView) -> Rc<Table> {
		let rows = gtk::StringList::new(&[]);
		let view = gtk::ColumnView::new(Some(gtk::NoSelection::new(Some(rows.clone()))));
		view.set_show_column_separators(true);
		view.set_show_row_separators(true);
		view.update_property(&[gtk::accessible::Property::Label("Table")]);
		let t = Rc::new(Table {
			view,
			rows,
			columns: RefCell::default(),
			bound: RefCell::default(),
			alone: Cell::new(false),
			filling: Cell::new(false),
			growing: Cell::new(false),
		});
		t.refresh(world, owner);
		t
	}

	/// Adds the columns that are missing, a few at a time: GTK builds some 200 cells for each at once.
	fn add_columns(self: &Rc<Self>, world: &DataWorld, owner: &DataQuestView) {
		let first = self.view.columns().n_items() as usize;
		let layout = self.view.create_pango_layout(None);
		let bold = pango::AttrList::new();
		bold.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
		layout.set_attributes(Some(&bold));
		// The name, or the short one where the column is too narrow for it, as TI does.
		let head = |c: &DataColumn, width: i32| {
			layout.set_text(&c.name);
			let sensor = world.sensors.iter().find(|s| s.column.is_some() && s.column == c.id);
			let names = [sensor.map(|s| s.short.clone()), Some(c.short.clone())];
			let short = names.into_iter().flatten().find(|n| !n.is_empty());
			short
				.filter(|_| layout.pixel_size().0 + HEAD_PADDING > width)
				.unwrap_or_else(|| c.name.clone())
		};
		let page = owner.page();
		let alone = world.runs.len() == 1;
		for (i, (r, c, width)) in shown(world, &page).enumerate().skip(first).take(COLUMNS_AT_ONCE) {
			let head = head(c, width);
			// The name of the only run stands over the table.
			let title = if alone { head } else { format!("{}\n{head}", r.name) };
			let col = gtk::ColumnViewColumn::new(Some(&title), Some(self.factory(i, c.manual, owner)));
			col.set_fixed_width(width);
			self.view.append_column(&col);
		}
		if (self.view.columns().n_items() as usize) < self.columns.borrow().len() && !self.growing.replace(true) {
			let (table, owner) = (Rc::downgrade(self), Rc::downgrade(&owner.0));
			// After the frame that shows the ones above.
			glib::idle_add_local_once(move || {
				if let (Some(t), Some(owner)) = (table.upgrade(), owner.upgrade()) {
					t.growing.set(false);
					DataQuestView(owner).fill_table();
				}
			});
		}
	}

	fn fit_rows(&self) {
		let want = row_count(&self.columns.borrow());
		let have = self.rows.n_items() as usize;
		if want > have {
			let new: Vec<String> = (have..want).map(|i| (i + 1).to_string()).collect();
			let new: Vec<&str> = new.iter().map(String::as_str).collect();
			self.rows.splice(have as u32, 0, &new);
		} else if want < have {
			self.rows.splice(want as u32, (have - want) as u32, &[]);
		}
	}

	/// Shows `world` in the same cells, without the columns from the first one that changed on, and adds the others;
	/// `false` when the headings change.
	pub fn refresh(self: &Rc<Self>, world: &DataWorld, owner: &DataQuestView) -> bool {
		let new: Vec<DataColumn> = shown(world, &owner.page()).map(|(_, c, _)| c.clone()).collect();
		let shape = |c: &DataColumn| (c.id, c.name.clone(), c.short.clone(), c.manual);
		let old = self.columns.borrow();
		if self.alone.replace(world.runs.len() == 1) != (world.runs.len() == 1) && !old.is_empty() {
			return false;
		}
		let same = new
			.iter()
			.zip(old.iter())
			.take_while(|(a, b)| shape(a) == shape(b))
			.count();
		drop(old);
		let columns = self.view.columns();
		while columns.n_items() as usize > same
			&& let Some(last) = columns
				.item(columns.n_items() - 1)
				.and_downcast::<gtk::ColumnViewColumn>()
		{
			self.view.remove_column(&last);
		}
		self.columns.replace(new);
		self.fit_rows();
		for b in self.bound.borrow().iter() {
			self.fill(b);
		}
		self.add_columns(world, owner);
		true
	}

	fn fill(&self, b: &Bound) {
		let columns = self.columns.borrow();
		let Some(c) = columns.get(b.column) else { return };
		self.filling.set(true);
		if let Some(l) = b.widget.downcast_ref::<gtk::Label>() {
			l.set_label(&c.cell(b.row));
		} else if let Some(e) = b.widget.downcast_ref::<gtk::Entry>()
			&& e.text() != c.cell(b.row)
		{
			e.set_text(&c.cell(b.row));
		}
		self.filling.set(false);
		if c.is_struck(b.row) {
			b.widget.add_css_class("dataquest-struck");
		} else {
			b.widget.remove_css_class("dataquest-struck");
		}
	}

	fn factory(self: &Rc<Self>, column: usize, typed: bool, owner: &DataQuestView) -> gtk::SignalListItemFactory {
		let factory = gtk::SignalListItemFactory::new();
		let (table, owner) = (Rc::downgrade(self), Rc::downgrade(&owner.0));
		factory.connect_setup(move |_, item| {
			let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
				return;
			};
			if !typed {
				let l = gtk::Label::new(None);
				l.set_xalign(1.0);
				item.set_child(Some(&l));
				return;
			}
			let e = gtk::Entry::builder().has_frame(false).width_chars(4).build();
			gtk::prelude::EntryExt::set_alignment(&e, 1.0);
			e.update_property(&[gtk::accessible::Property::Label("Cell")]);
			let commit = {
				let (table, owner, item) = (table.clone(), owner.clone(), item.downgrade());
				move |e: &gtk::Entry| -> Option<(Rc<Table>, usize)> {
					let (t, item) = (table.upgrade()?, item.upgrade()?);
					let row = item.position() as usize;
					t.commit(&DataQuestView(owner.upgrade()?), column, row, e);
					Some((t, row))
				}
			};
			let done = commit.clone();
			e.connect_activate(move |e| {
				if let Some((t, row)) = done(e) {
					t.focus(column, row + 1);
				}
			});
			let leave = gtk::EventControllerFocus::new();
			let (weak, at, t) = (e.downgrade(), item.downgrade(), table.clone());
			leave.connect_leave(move |_| {
				let (Some(e), Some(item), Some(t)) = (weak.upgrade(), at.upgrade(), t.upgrade()) else {
					return;
				};
				let row = item.position();
				if !t.is_typed(column, row as usize, &e) {
					return;
				}
				// Not inside the signal, see `on_leave`. A cell that shows another row by then has nothing typed.
				let commit = commit.clone();
				glib::MainContext::default().spawn_local_with_priority(glib::Priority::HIGH, async move {
					if item.position() == row {
						commit(&e);
					}
				});
			});
			e.add_controller(leave);
			let keys = gtk::EventControllerKey::new();
			let (table, at) = (table.clone(), item.downgrade());
			keys.connect_key_pressed(move |_, key, _, _| {
				let (Some(t), Some(item)) = (table.upgrade(), at.upgrade()) else {
					return glib::Propagation::Proceed;
				};
				let row = item.position() as usize;
				match key {
					gdk::Key::Escape => {
						t.bound
							.borrow()
							.iter()
							.filter(|b| (b.column, b.row) == (column, row))
							.for_each(|b| t.fill(b));
						glib::Propagation::Stop
					}
					gdk::Key::Down => t.focus(column, row + 1),
					gdk::Key::Up if row > 0 => t.focus(column, row - 1),
					_ => glib::Propagation::Proceed,
				}
			});
			e.add_controller(keys);
			item.set_child(Some(&e));
		});
		let table = Rc::downgrade(self);
		factory.connect_bind(move |_, item| {
			let (Some(t), Some(item)) = (table.upgrade(), item.downcast_ref::<gtk::ListItem>()) else {
				return;
			};
			if let Some(widget) = item.child() {
				let row = item.position() as usize;
				let b = Bound { widget, column, row };
				t.fill(&b);
				t.bound.borrow_mut().push(b);
			}
		});
		let table = Rc::downgrade(self);
		factory.connect_unbind(move |_, item| {
			let (Some(t), Some(item)) = (table.upgrade(), item.downcast_ref::<gtk::ListItem>()) else {
				return;
			};
			if let Some(w) = item.child() {
				t.bound.borrow_mut().retain(|b| b.widget != w);
			}
		});
		factory
	}

	/// Gives the keyboard to a typed cell and selects its text.
	pub fn focus(&self, column: usize, row: usize) -> glib::Propagation {
		if row >= self.rows.n_items() as usize {
			return glib::Propagation::Stop;
		}
		self.view.scroll_to(row as u32, None, gtk::ListScrollFlags::NONE, None);
		let cell = self
			.bound
			.borrow()
			.iter()
			.find(|b| (b.column, b.row) == (column, row))
			.map(|b| b.widget.clone());
		if let Some(w) = cell {
			w.grab_focus();
		}
		glib::Propagation::Stop
	}

	/// The typed cells' text goes to the document.
	fn commit(&self, owner: &DataQuestView, column: usize, row: usize, e: &gtk::Entry) {
		if self.filling.get() {
			return;
		}
		let (id, shown) = match self.columns.borrow().get(column) {
			Some(c) => (c.id, c.cell(row)),
			None => return,
		};
		let text = e.text();
		if text == shown {
			return;
		}
		if !id.is_some_and(|id| owner.type_cell(id, row, &text)) {
			e.set_text(&shown);
		}
	}

	/// Whether the cell's text is not what the document has.
	fn is_typed(&self, column: usize, row: usize, e: &gtk::Entry) -> bool {
		!self.filling.get()
			&& self
				.columns
				.borrow()
				.get(column)
				.is_some_and(|c| c.cell(row) != e.text())
	}

	/// Stores a cell still being typed.
	pub fn flush(&self, owner: &DataQuestView) {
		let typed = self
			.bound
			.borrow()
			.iter()
			.filter_map(|b| Some((b.column, b.row, b.widget.downcast_ref::<gtk::Entry>()?.clone())))
			.find(|(.., e)| e.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN));
		if let Some((column, row, e)) = typed {
			self.commit(owner, column, row, &e);
		}
	}
}
