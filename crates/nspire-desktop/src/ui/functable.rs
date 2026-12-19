//! The split-screen table beside a Graphs page (Table ▸ Split-screen Table, Ctrl+T): TI's function table, a column
//! of x from the table's start value in its steps and one column per graph, `f1(x):=` over its body in the graph's
//! colour (TI 6.3, `_study/graphs/s5/run/d16-table.png`). The Graphs view fills it from its compiled functions.

use gtk::prelude::*;
use gtk::{gdk, glib};

/// Rows shown, from the start value.
// TI scrolls past the last row and above the first; this table shows a fixed 100 rows.
pub const ROWS: usize = 100;

/// One dependent column as shown: `f1(x):=`, the body, its colour (`None`: the theme's text colour) and its cells.
pub struct Column {
	pub head: String,
	pub body: String,
	pub colour: Option<gdk::RGBA>,
	pub cells: Vec<String>,
}

/// The table's widget: a grid in a scrolled window.
#[derive(Clone)]
pub struct Table {
	pub root: gtk::ScrolledWindow,
	grid: gtk::Grid,
}

impl Table {
	/// An empty table; `key` gets its key presses first (Ctrl+T removes it).
	pub fn new(key: impl Fn(gdk::Key, gdk::ModifierType) -> glib::Propagation + 'static) -> Table {
		let grid = gtk::Grid::builder()
			.column_spacing(12)
			.row_spacing(2)
			.margin_start(6)
			.margin_end(6)
			.build();
		grid.add_css_class("function-table");
		let root = gtk::ScrolledWindow::builder().child(&grid).focusable(true).build();
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		keys.connect_key_pressed(move |_, k, _, state| key(k, state));
		root.add_controller(keys);
		let click = gtk::GestureClick::new();
		let weak = root.downgrade();
		click.connect_pressed(move |_, _, _, _| {
			if let Some(r) = weak.upgrade() {
				r.grab_focus();
			}
		});
		root.add_controller(click);
		Table { root, grid }
	}

	/// Show `xs` (the independent column, headed `var`) and `columns`.
	pub fn fill(&self, var: &str, xs: &[String], columns: &[Column]) {
		while let Some(c) = self.grid.first_child() {
			self.grid.remove(&c);
		}
		let cell = |text: &str, colour: Option<&gdk::RGBA>, x: i32, y: i32| {
			let l = gtk::Label::new(Some(text));
			l.set_xalign(1.0);
			l.set_max_width_chars(12);
			l.set_ellipsize(gtk::pango::EllipsizeMode::End);
			if let Some(c) = colour {
				let attrs = gtk::pango::AttrList::new();
				let byte = |v: f32| (v * 65535.0).round() as u16;
				attrs.insert(gtk::pango::AttrColor::new_foreground(
					byte(c.red()),
					byte(c.green()),
					byte(c.blue()),
				));
				l.set_attributes(Some(&attrs));
			}
			self.grid.attach(&l, x, y, 1, 1);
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
	}

	/// Put `w` at the head of column `x` (0 is x's): TI's ▼ list of functions over the empty column.
	pub fn attach_head(&self, w: &impl IsA<gtk::Widget>, x: i32) {
		self.grid.attach(w, x, 0, 1, 1);
	}

	/// For tests: the text of each row, cells joined by `|` (row 0 the heads, row 1 the bodies).
	pub fn rows(&self) -> Vec<String> {
		let mut rows: Vec<Vec<(i32, String)>> = Vec::new();
		let mut child = self.grid.first_child();
		while let Some(c) = child {
			let (x, y, _, _) = self.grid.query_child(&c);
			if let Some(l) = c.downcast_ref::<gtk::Label>() {
				let y = y as usize;
				if rows.len() <= y {
					rows.resize(y + 1, Vec::new());
				}
				rows[y].push((x, l.text().to_string()));
			}
			child = c.next_sibling();
		}
		rows.into_iter()
			.map(|mut r| {
				r.sort();
				r.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("|")
			})
			.collect()
	}
}
