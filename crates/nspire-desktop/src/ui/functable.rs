//! The split-screen table beside a Graphs page (Table ▸ Split-screen Table, Ctrl+T): TI's function table, a column
//! of x from the table's start value in its steps and one column per graph, `f1(x):=` over its body in the graph's
//! colour (TI 6.3, `_study/graphs/s5/run/d16-table.png`). The Graphs view fills it from its compiled functions.
//! As in TI the heads stay while the rows scroll, and the rows go on without end both ways: the table holds
//! [`ROWS`] rows and asks its owner to move them by [`SHIFT`] rows when the scroll reaches an end.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

/// Rows the table holds at a time.
pub const ROWS: usize = 100;

/// Rows the owner moves the table by at an end of the scroll.
pub const SHIFT: i64 = 40;

/// Width of every cell in characters: TI's columns have one width, and the heads line up with the rows.
const CELL_CHARS: i32 = 11;

/// One dependent column as shown: `f1(x):=`, the body, its colour (`None`: the theme's text colour) and its cells.
pub struct Column {
	pub head: String,
	pub body: String,
	pub colour: Option<gdk::RGBA>,
	pub cells: Vec<String>,
}

/// The table's widget: the heads over the rows, which scroll.
#[derive(Clone)]
pub struct Table {
	pub root: gtk::Box,
	scroller: gtk::ScrolledWindow,
	heads: gtk::Grid,
	grid: gtk::Grid,
	/// The labels in the order [`Table::fill`] makes them, kept while the shape stays.
	labels: Rc<RefCell<(usize, usize, Vec<gtk::Label>)>>,
	shift: Shift,
}

/// What moves the rows (see [`Table::connect_shift`]).
type Shift = Rc<RefCell<Option<Box<dyn Fn(i64)>>>>;

impl Table {
	/// An empty table; `key` gets its key presses first (Ctrl+T removes it).
	pub fn new(key: impl Fn(gdk::Key, gdk::ModifierType) -> glib::Propagation + 'static) -> Table {
		let grid = || {
			let g = gtk::Grid::builder()
				.column_spacing(12)
				.row_spacing(2)
				.margin_start(6)
				.margin_end(6)
				.build();
			g.add_css_class("function-table");
			g
		};
		let (heads, rows) = (grid(), grid());
		let scroller = gtk::ScrolledWindow::builder()
			.child(&rows)
			.focusable(true)
			.vexpand(true)
			.build();
		let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
		root.append(&heads);
		root.append(&scroller);
		let table = Table {
			root: root.clone(),
			scroller: scroller.clone(),
			heads,
			grid: rows,
			labels: Rc::default(),
			shift: Rc::default(),
		};
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = table.downgrade();
		keys.connect_key_pressed(move |_, k, _, state| {
			if key(k, state) == glib::Propagation::Stop {
				return glib::Propagation::Stop;
			}
			let Some(t) = weak() else {
				return glib::Propagation::Proceed;
			};
			let page = (t.scroller.vadjustment().page_size() / t.row_height()).floor().max(1.0);
			let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
			// TI's keys: Ctrl+9 Page Up, Ctrl+3 Page Down (its help).
			let rows = match k {
				gdk::Key::Up => -1.0,
				gdk::Key::Down => 1.0,
				gdk::Key::Page_Up => -page,
				gdk::Key::Page_Down => page,
				gdk::Key::_9 | gdk::Key::KP_9 if ctrl => -page,
				gdk::Key::_3 | gdk::Key::KP_3 if ctrl => page,
				_ => return glib::Propagation::Proceed,
			};
			t.scroll_rows(rows);
			glib::Propagation::Stop
		});
		scroller.add_controller(keys);
		// The wheel goes through scroll_rows too, so it carries on past either end.
		let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
		wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = table.downgrade();
		wheel.connect_scroll(move |_, _, dy| {
			if let Some(t) = weak() {
				t.scroll_rows(dy * 3.0);
			}
			glib::Propagation::Stop
		});
		scroller.add_controller(wheel);
		// A drag of the scroll bar to an end.
		let weak = table.downgrade();
		scroller.connect_edge_reached(move |_, pos| {
			if let Some(t) = weak() {
				match pos {
					gtk::PositionType::Top => t.move_rows(-SHIFT),
					gtk::PositionType::Bottom => t.move_rows(SHIFT),
					_ => {}
				}
			}
		});
		let click = gtk::GestureClick::new();
		let weak = scroller.downgrade();
		click.connect_pressed(move |_, _, _, _| {
			if let Some(s) = weak.upgrade() {
				s.grab_focus();
			}
		});
		root.add_controller(click);
		table
	}

	/// A handle that does not keep the table alive.
	fn downgrade(&self) -> impl Fn() -> Option<Table> + 'static {
		let (root, scroller) = (self.root.downgrade(), self.scroller.downgrade());
		let (heads, grid) = (self.heads.downgrade(), self.grid.downgrade());
		let (labels, shift) = (Rc::downgrade(&self.labels), Rc::downgrade(&self.shift));
		move || {
			Some(Table {
				root: root.upgrade()?,
				scroller: scroller.upgrade()?,
				heads: heads.upgrade()?,
				grid: grid.upgrade()?,
				labels: labels.upgrade()?,
				shift: shift.upgrade()?,
			})
		}
	}

	/// `f` moves the rows by its argument (−[`SHIFT`] up, [`SHIFT`] down) and fills the table again.
	pub fn connect_shift(&self, f: impl Fn(i64) + 'static) {
		*self.shift.borrow_mut() = Some(Box::new(f));
	}

	/// The scrolled window of the rows: it takes the keys.
	pub fn scroller(&self) -> &gtk::ScrolledWindow {
		&self.scroller
	}

	/// The row (from 0) at the top of the view.
	pub fn top_row(&self) -> usize {
		(self.scroller.vadjustment().value() / self.row_height()).round() as usize
	}

	/// The height of one row in the scrolled window's units.
	fn row_height(&self) -> f64 {
		let h = self.grid.child_at(0, 2).map_or(0, |c| c.height());
		(f64::from(h) + f64::from(self.grid.row_spacing())).max(1.0)
	}

	/// Have the owner move the rows by `by` and keep the same rows in view.
	fn move_rows(&self, by: i64) {
		let adj = self.scroller.vadjustment();
		let value = adj.value() - by as f64 * self.row_height();
		match self.shift.borrow().as_ref() {
			Some(f) => f(by),
			None => return,
		}
		adj.set_value(value.clamp(adj.lower(), (adj.upper() - adj.page_size()).max(adj.lower())));
	}

	/// Scroll by `rows` rows; past an end the owner moves the rows first.
	fn scroll_rows(&self, rows: f64) {
		let adj = self.scroller.vadjustment();
		let want = adj.value() + rows * self.row_height();
		let end = (adj.upper() - adj.page_size()).max(adj.lower());
		if want < adj.lower() {
			self.move_rows(-SHIFT);
		} else if want > end {
			self.move_rows(SHIFT);
		}
		let end = (adj.upper() - adj.page_size()).max(adj.lower());
		adj.set_value((adj.value() + rows * self.row_height()).clamp(adj.lower(), end));
	}

	/// Show `xs` (the independent column, headed `var`) and `columns`.
	pub fn fill(&self, var: &str, xs: &[String], columns: &[Column]) {
		let colour_attrs = |colour: Option<&gdk::RGBA>| {
			colour.map(|c| {
				let attrs = gtk::pango::AttrList::new();
				let byte = |v: f32| (v * 65535.0).round() as u16;
				attrs.insert(gtk::pango::AttrColor::new_foreground(
					byte(c.red()),
					byte(c.green()),
					byte(c.blue()),
				));
				attrs
			})
		};
		// (text, colour) in the order the labels are made: the x column, then each column's head, body and cells.
		let mut texts: Vec<(&str, Option<&gdk::RGBA>)> = vec![(var, None)];
		texts.extend(xs.iter().map(|x| (x.as_str(), None)));
		for col in columns {
			texts.push((&col.head, col.colour.as_ref()));
			texts.push((&col.body, col.colour.as_ref()));
			texts.extend(col.cells.iter().map(|v| (v.as_str(), None)));
		}
		let shape = (xs.len(), columns.len());
		let mut kept = self.labels.borrow_mut();
		// The same shape refills the labels in place: no widgets made or laid out anew.
		if (kept.0, kept.1) == shape && kept.2.len() == texts.len() {
			for (l, (text, colour)) in kept.2.iter().zip(&texts) {
				if l.text() != *text {
					l.set_text(text);
				}
				l.set_attributes(colour_attrs(*colour).as_ref());
			}
			return;
		}
		for g in [&self.heads, &self.grid] {
			while let Some(c) = g.first_child() {
				g.remove(&c);
			}
		}
		let mut labels = Vec::with_capacity(texts.len());
		// Rows 0 and 1 (heads, bodies) go over the scrolled rows, which start at 2.
		let mut cell = |text: &str, colour: Option<&gdk::RGBA>, x: i32, y: i32| {
			let l = gtk::Label::new(Some(text));
			l.set_xalign(1.0);
			l.set_width_chars(CELL_CHARS);
			l.set_max_width_chars(CELL_CHARS);
			l.set_ellipsize(gtk::pango::EllipsizeMode::End);
			l.set_attributes(colour_attrs(colour).as_ref());
			let g = if y < 2 { &self.heads } else { &self.grid };
			g.attach(&l, x, y, 1, 1);
			labels.push(l);
		};
		cell(var, None, 0, 0);
		for (i, x) in xs.iter().enumerate() {
			cell(x, None, 0, i as i32 + 2);
		}
		for (c, col) in columns.iter().enumerate() {
			let x = c as i32 + 1;
			cell(&col.head, col.colour.as_ref(), x, 0);
			cell(&col.body, col.colour.as_ref(), x, 1);
			for (i, v) in col.cells.iter().enumerate() {
				cell(v, None, x, i as i32 + 2);
			}
		}
		*kept = (shape.0, shape.1, labels);
	}

	/// Put `w` at the head of column `x` (0 is x's): TI's ▼ list of functions over the empty column.
	pub fn attach_head(&self, w: &impl IsA<gtk::Widget>, x: i32) {
		self.grid.attach(w, x, 0, 1, 1);
	}

	/// For tests: the text of each row, cells joined by `|` (row 0 the heads, row 1 the bodies).
	pub fn rows(&self) -> Vec<String> {
		let mut rows: Vec<Vec<(i32, String)>> = Vec::new();
		for g in [&self.heads, &self.grid] {
			let mut child = g.first_child();
			while let Some(c) = child {
				let (x, y, _, _) = g.query_child(&c);
				if let Some(l) = c.downcast_ref::<gtk::Label>() {
					let y = y as usize;
					if rows.len() <= y {
						rows.resize(y + 1, Vec::new());
					}
					rows[y].push((x, l.text().to_string()));
				}
				child = c.next_sibling();
			}
		}
		rows.into_iter()
			.map(|mut r| {
				r.sort();
				r.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("|")
			})
			.collect()
	}
}
