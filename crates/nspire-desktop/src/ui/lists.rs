//! The Lists & Spreadsheet page: TI's grid of columns A to Z with the name cell and the formula cell (`◆`) above
//! rows 1 to 2500. Arrows move the cursor (Up past the name cell selects the column, Left past column A the row),
//! Shift+arrows select a range, Enter or typing edits the cell in place, Delete clears the selection. Every change
//! is one undo step in the document.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, pango};
use nspire_doc::apps::{
	App, DEFAULT_HEIGHT, DEFAULT_WIDTH, FunctionTable, ListsEdit, MAX_HEIGHT, MAX_WIDTH, Spreadsheet,
};
use nspire_doc::{Change, Edit, PageId, PaneId};
use nspire_math::chars::to_unicode;

use super::dialogs;
use super::editor::{DocTab, WeakTab};
use super::functable::{NO_FUNCTIONS, TableView, functions};
use super::sheetstore::spawn;
use super::wizards::Input;
use crate::model::calcmenu::CARET;
use crate::model::lists::{self as model, COLUMN_ROW, FORMULA_ROW, NAME_ROW, Pos, ROW_COL, Selection};

/// TI's warnings (tblt strings 138, 140, 148 and 150).
pub(super) const TOO_MANY_COLUMNS: (&str, &str) = (
	"Too Many Columns",
	"This application supports a maximum of 26 columns.  Continuing with this action may result in loss of some \
	 of your data. Do you wish to continue?",
);
pub(super) const TOO_MANY_ROWS: (&str, &str) = (
	"Too Many Rows",
	"This application supports a maximum of 2500 rows. Continuing with this action may result in loss of some of \
	 your data. Do you wish to continue?",
);
/// TI's message when Select Formula Range is chosen for a text that is not a formula.
const NOT_A_FORMULA: &str = "Cannot do a range selection in a formula not beginning with an equals";
/// TI's error when Quick Graph's columns have no list name.
const UNNAMED: &str = "The left hand column of the selection must be named.";
/// TI's error when a statistics output column is left of a column the command reads.
const INVALID_OUTPUT: (&str, &str) = (
	"Invalid output columns",
	"Output columns are not to the right of all input columns",
);
/// TI's question before output overwrites columns.
const DATA_LOSS: (&str, &str) = (
	"Data Loss",
	"This operation may overwrite data in the current column(s). Do you wish to proceed?",
);
/// TI's question before Sort replaces formulas with their values.
const SORT_OVERWRITES: &str =
	"This operation will overwrite expressions referencing other cells or globals. Do you wish to proceed?";

mod imp {
	use super::*;

	/// The drawing callback, set by the view; holds the view weakly.
	type Draw = Box<dyn Fn(&gtk::Widget, &gtk::Snapshot)>;

	#[derive(Default)]
	pub struct Grid {
		pub draw: RefCell<Option<Draw>>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for Grid {
		const NAME: &'static str = "NspireSheetGrid";
		type Type = super::Grid;
		type ParentType = gtk::Widget;

		fn class_init(klass: &mut Self::Class) {
			klass.set_accessible_role(gtk::AccessibleRole::Grid);
		}
	}

	impl ObjectImpl for Grid {}

	impl WidgetImpl for Grid {
		fn snapshot(&self, snapshot: &gtk::Snapshot) {
			if let Some(f) = self.draw.borrow().as_ref() {
				f(self.obj().upcast_ref(), snapshot);
			}
		}
	}
}

glib::wrapper! {
	/// The drawn grid.
	pub struct Grid(ObjectSubclass<imp::Grid>)
		@extends gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Grid {
	/// An empty grid that takes the keyboard, called `label` for a screen reader.
	pub(super) fn new(label: &str) -> Grid {
		let grid: Grid = glib::Object::new();
		grid.set_focusable(true);
		grid.set_focus_on_click(true);
		// The last row shows in part.
		grid.set_overflow(gtk::Overflow::Hidden);
		grid.set_hexpand(true);
		grid.set_vexpand(true);
		grid.update_property(&[gtk::accessible::Property::Label(label)]);
		grid
	}

	/// `f` draws the grid; it must hold its view weakly.
	pub(super) fn on_draw(&self, f: impl Fn(&gtk::Widget, &gtk::Snapshot) + 'static) {
		*self.imp().draw.borrow_mut() = Some(Box::new(f));
	}

	/// The height of a row of one line, from the font.
	pub(super) fn row_height(&self) -> f64 {
		let (_, logical) = self.create_pango_layout(Some("2500")).pixel_extents();
		(f64::from(logical.height()) * 1.45).round().max(12.0)
	}
}

/// TI's private letters have no glyph in ordinary fonts: `entry` shows ordinary ones, whoever types them.
pub(super) fn plain_letters(entry: &gtk::Entry) {
	entry.connect_changed(|e| {
		let text = e.text();
		let shown = to_unicode(&text);
		if shown != text.as_str() {
			let before: String = text.chars().take(e.position().max(0) as usize).collect();
			e.set_text(&shown);
			e.set_position(to_unicode(&before).chars().count() as i32);
		}
	});
}

/// Draw `t` in one line of the cell `at`, cut off with an ellipsis where it does not fit.
pub(super) fn draw_text(
	w: &gtk::Widget,
	s: &gtk::Snapshot,
	t: &str,
	at: &graphene::Rect,
	right: bool,
	color: &gdk::RGBA,
) {
	draw_line(w, s, t, at, (right, false), color);
}

/// [`draw_text`], in bold where `bold`.
fn draw_line(
	w: &gtk::Widget,
	s: &gtk::Snapshot,
	t: &str,
	at: &graphene::Rect,
	(right, bold): (bool, bool),
	color: &gdk::RGBA,
) {
	if t.is_empty() {
		return;
	}
	let pl = w.create_pango_layout(Some(&to_unicode(t)));
	if bold {
		let attrs = pango::AttrList::new();
		attrs.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
		pl.set_attributes(Some(&attrs));
	}
	pl.set_width(((at.width() - 6.0).max(1.0) as i32).saturating_mul(pango::SCALE));
	pl.set_ellipsize(pango::EllipsizeMode::End);
	pl.set_alignment(if right {
		pango::Alignment::Right
	} else {
		pango::Alignment::Left
	});
	let (_, logical) = pl.pixel_extents();
	s.save();
	s.push_clip(at);
	s.translate(&graphene::Point::new(
		at.x() + 3.0,
		at.y() + (at.height() - logical.height() as f32) / 2.0,
	));
	s.append_layout(&pl, color);
	s.pop();
	s.restore();
}

/// Draw the cursor: a frame around the cell `at`.
pub(super) fn draw_frame(s: &gtk::Snapshot, at: &graphene::Rect, color: &gdk::RGBA) {
	let (x, y, w, h) = (at.x(), at.y(), at.width(), at.height());
	for r in [
		graphene::Rect::new(x, y, w + 1.0, 2.0),
		graphene::Rect::new(x, y + h - 1.0, w + 1.0, 2.0),
		graphene::Rect::new(x, y, 2.0, h + 1.0),
		graphene::Rect::new(x + w - 1.0, y, 2.0, h + 1.0),
	] {
		s.append_color(color, &r);
	}
}

/// Sizes in pixels, from the font: TI's handheld pixels times `k`.
#[derive(Clone, Copy)]
struct Metrics {
	row: f64,
	head: f64,
	k: f64,
}

/// A Lists & Spreadsheet pane. Clones share it.
#[derive(Clone)]
pub struct ListsView(pub(super) Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Box,
	/// The grid; it has the keyboard.
	pub grid: Grid,
	/// The in-place cell editor.
	pub entry: gtk::Entry,
	overlay: gtk::Overlay,
	vbar: gtk::Scrollbar,
	/// TI's entry line under the grid: the current cell's name and its contents.
	cell_ref: gtk::Entry,
	contents: gtk::Label,
	pub(super) tab: WeakTab,
	pane: PaneId,
	pub(super) sheet: RefCell<Spreadsheet>,
	sel: Cell<Selection>,
	/// First data row and first column shown.
	top: Cell<i32>,
	left: Cell<usize>,
	/// The cell being edited.
	editing: Cell<Option<Pos>>,
	/// Column border being dragged: column and its width when the drag began.
	resizing: Cell<Option<(usize, u32)>>,
	/// Actions ▸ Move Column under way: the column and where it goes.
	moving: Cell<Option<(usize, usize)>>,
	/// Actions ▸ Resize ▸ Resize Column Width under way: the column and the width it shows.
	widening: Cell<Option<(usize, u32)>>,
	/// Actions ▸ Resize ▸ Resize Row Height under way: the row and the height it shows.
	raising: Cell<Option<(u32, u32)>>,
	/// Actions ▸ Select ▸ Select Formula Range under way: the cells whose reference goes into the edited formula.
	picking: Cell<Option<Selection>>,
	detached: Cell<bool>,
	/// The window's menu waits for an update to the selection ([`ListsView::menu_changed`]).
	menu_due: Cell<bool>,
	/// The function table the page shows instead of its cells.
	table: RefCell<Option<TableView>>,
}

impl std::ops::Deref for ListsView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// A pane's cursor, first row and first column.
type Kept = (WeakTab, PaneId, Selection, i32, usize);

thread_local! {
	/// Cursor and scroll of each pane, kept when the page is drawn again (undo, redo, other panes' edits).
	static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
}

impl ListsView {
	/// The view of `sheet` on `pane`, or of `table` when the page shows its function table.
	pub fn new(tab: &DocTab, pane: PaneId, sheet: &Spreadsheet, table: Option<FunctionTable>) -> ListsView {
		let grid = Grid::new("Spreadsheet");
		let entry = gtk::Entry::builder()
			.halign(gtk::Align::Start)
			.valign(gtk::Align::Start)
			.visible(false)
			.css_classes(["sheet-editor"])
			.build();
		entry.update_property(&[gtk::accessible::Property::Label("Cell")]);
		plain_letters(&entry);
		let overlay = gtk::Overlay::builder().child(&grid).hexpand(true).vexpand(true).build();
		overlay.add_overlay(&entry);
		let adj = gtk::Adjustment::new(1.0, 1.0, f64::from(model::LAST_ROW + 1), 1.0, 10.0, 10.0);
		let vbar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&adj));
		let sheet_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		sheet_row.append(&overlay);
		sheet_row.append(&vbar);
		let cell_ref = gtk::Entry::builder()
			.width_chars(5)
			.max_width_chars(5)
			.has_frame(false)
			.editable(false)
			.can_focus(false)
			.css_classes(["sheet-cell-ref", "heading"])
			.build();
		cell_ref.update_property(&[gtk::accessible::Property::Label("Go To")]);
		let contents = gtk::Label::builder()
			.xalign(0.0)
			.hexpand(true)
			.ellipsize(pango::EllipsizeMode::End)
			.margin_start(6)
			.build();
		let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		line.add_css_class("sheet-entry-line");
		line.append(&cell_ref);
		line.append(&contents);
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.add_css_class("lists-page");
		root.append(&sheet_row);
		root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
		root.append(&line);
		let (sel, top, left) = KEPT.with_borrow(|k| {
			k.iter()
				.find(|(t, p, ..)| *p == pane && t.upgrade().is_some_and(|t| t == *tab))
				.map_or((Selection::default(), 1, 0), |&(_, _, s, t, l)| (s, t, l))
		});
		let v = ListsView(Rc::new(Inner {
			root,
			grid,
			entry,
			overlay,
			vbar,
			cell_ref,
			contents,
			tab: tab.downgrade(),
			pane,
			sheet: RefCell::new(sheet.clone()),
			sel: Cell::new(sel),
			top: Cell::new(top),
			left: Cell::new(left),
			editing: Cell::new(None),
			resizing: Cell::new(None),
			moving: Cell::new(None),
			widening: Cell::new(None),
			raising: Cell::new(None),
			picking: Cell::new(None),
			detached: Cell::new(false),
			menu_due: Cell::new(false),
			table: RefCell::new(None),
		}));
		adj.set_value(f64::from(top));
		let weak = Rc::downgrade(&v.0);
		v.grid.on_draw(move |w, s| {
			if let Some(v) = weak.upgrade() {
				ListsView(v).draw(w, s);
			}
		});
		v.connect_input();
		v.connect_go_to();
		v.redraw();
		if let Some(t) = table {
			v.show_table(tab, t);
		}
		v
	}

	pub(super) fn weak(&self) -> Weak<Inner> {
		Rc::downgrade(&self.0)
	}

	fn connect_input(&self) {
		let keys = super::keypad::controller();
		let weak = self.weak();
		keys.connect_key_pressed(move |k, key, _, state| {
			let Some(v) = weak.upgrade().map(ListsView) else {
				return glib::Propagation::Proceed;
			};
			let done = v.key(key, state);
			if v.editing.get().is_some() {
				super::im::hand_over(k, key, &v.entry);
			}
			done
		});
		self.grid.add_controller(keys);
		// Typing into the editor: Enter stores, Escape cancels, Up and Down store and move.
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = self.weak();
		let composing = super::im::composing(&self.entry);
		keys.connect_key_pressed(move |_, key, _, state| {
			let Some(v) = weak.upgrade().map(ListsView).filter(|_| !composing.get()) else {
				return glib::Propagation::Proceed;
			};
			if v.picking.get().is_some() {
				return v.pick_key(key, state.contains(gdk::ModifierType::SHIFT_MASK));
			}
			match key {
				gdk::Key::Escape => v.end_edit(false),
				gdk::Key::Up | gdk::Key::KP_Up => v.enter(0, -1),
				gdk::Key::Down | gdk::Key::KP_Down => v.enter(0, 1),
				gdk::Key::Tab => v.enter(1, 0),
				_ => return glib::Propagation::Proceed,
			}
			glib::Propagation::Stop
		});
		self.entry.add_controller(keys);
		let weak = self.weak();
		self.entry.connect_activate(move |_| {
			if let Some(v) = weak.upgrade().map(ListsView) {
				v.enter(0, 1);
			}
		});
		let focus = gtk::EventControllerFocus::new();
		let weak = self.weak();
		focus.connect_leave(move |_| {
			let weak = weak.clone();
			// The menus and the toolbox act on the cell being edited; the new focus is known after this signal.
			glib::idle_add_local_once(move || {
				let Some(v) = weak.upgrade().map(ListsView).filter(|v| v.editing.get().is_some()) else {
					return;
				};
				let elsewhere = |f: &gtk::Widget| {
					let page = v.tab.upgrade().map(|t| t.content.clone());
					f.is_ancestor(&v.entry) || page.is_some_and(|p| !f.is_ancestor(&p))
				};
				if !v.root.root().and_then(|r| r.focus()).is_some_and(|f| elsewhere(&f)) {
					v.flush();
				}
			});
		});
		self.entry.add_controller(focus);
		// Clicks select; a double click edits; a drag on a column border in the top row resizes the column.
		let click = gtk::GestureClick::new();
		click.set_button(0);
		let weak = self.weak();
		click.connect_pressed(move |g, n, x, y| {
			let Some(v) = weak.upgrade().map(ListsView) else { return };
			let extend = g.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
			if let Some(s) = v.picking.get() {
				if let Some(p) = v.pick(x, y).filter(|p| p.data_row().is_some()) {
					let anchor = if extend { s.anchor } else { p };
					v.show_picked(Selection { anchor, cursor: p });
				}
				return;
			}
			v.end_edit(true);
			v.grid.grab_focus();
			let Some(p) = v.pick(x, y) else { return };
			if g.current_button() == gdk::BUTTON_SECONDARY {
				if !v.sel.get().contains(p) {
					v.select(Selection::at(p));
				}
				v.context_menu(x, y);
				return;
			}
			let mut s = v.sel.get();
			s.cursor = p;
			if !extend {
				s.anchor = p;
			}
			v.select(s);
			if n == 2 && p.column().is_some() && p.row >= NAME_ROW {
				v.begin_edit(None);
			}
		});
		self.grid.add_controller(click);
		let drag = gtk::GestureDrag::new();
		let weak = self.weak();
		drag.connect_drag_begin(move |_, x, y| {
			let Some(v) = weak.upgrade().map(ListsView) else { return };
			if let Some(c) = v.border_at(x, y) {
				let w = v.sheet.borrow().columns.get(c).map_or(DEFAULT_WIDTH, |c| c.width);
				v.resizing.set(Some((c, w)));
			}
		});
		// A drag over cells selects them, as Shift and the arrows do.
		let weak = self.weak();
		drag.connect_drag_update(move |g, dx, dy| {
			let Some(v) = weak.upgrade().map(ListsView) else { return };
			let at = g.start_point().and_then(|(x, y)| v.pick(x + dx, y + dy));
			let (Some(p), None) = (at, v.resizing.get()) else {
				return;
			};
			let picked = v.picking.get();
			let mut s = picked.unwrap_or_else(|| v.sel.get());
			let same = if s.rows() {
				p.col == ROW_COL
			} else if s.columns() {
				p.row < 1
			} else {
				p.data_row().is_some() && s.anchor.data_row().is_some()
			};
			if !same || p == s.cursor {
				return;
			}
			s.cursor = if s.columns() { Pos::new(p.col, COLUMN_ROW) } else { p };
			match picked {
				Some(_) => v.show_picked(s),
				None => v.select(s),
			}
		});
		let weak = self.weak();
		drag.connect_drag_end(move |g, dx, _| {
			let Some(v) = weak.upgrade().map(ListsView) else { return };
			// Without a start the page was drawn again below the pointer (Undo).
			if let Some((c, w)) = v.resizing.take().filter(|_| g.start_point().is_some()) {
				let k = v.metrics().k;
				let width = (f64::from(w) + dx / k).round().clamp(8.0, f64::from(MAX_WIDTH)) as u32;
				if width != w {
					v.apply(ListsEdit::SetColumnWidth { column: c, width });
				}
			}
		});
		self.grid.add_controller(drag);
		let motion = gtk::EventControllerMotion::new();
		let weak = self.weak();
		motion.connect_motion(move |_, x, y| {
			if let Some(v) = weak.upgrade().map(ListsView) {
				let cursor = v.border_at(x, y).map(|_| "col-resize");
				v.grid.set_cursor_from_name(cursor);
			}
		});
		self.grid.add_controller(motion);
		let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
		let weak = self.weak();
		scroll.connect_scroll(move |_, dx, dy| {
			if let Some(v) = weak.upgrade().map(ListsView) {
				v.scroll_by(dx.round() as i32, (dy * 3.0).round() as i32);
			}
			glib::Propagation::Stop
		});
		self.grid.add_controller(scroll);
		let weak = self.weak();
		self.vbar.adjustment().connect_value_changed(move |a| {
			if let Some(v) = weak.upgrade().map(ListsView) {
				let top = (a.value().round() as i32).clamp(1, model::LAST_ROW);
				if top != v.top.get() {
					v.top.set(top);
					v.end_edit(true);
					v.redraw();
				}
			}
		});
	}

	// ----- geometry -----

	fn metrics(&self) -> Metrics {
		let (_, logical) = self.grid.create_pango_layout(Some("2500")).pixel_extents();
		let row = self.grid.row_height();
		Metrics {
			row,
			head: f64::from(logical.width()) + 10.0,
			// TI's rows are 18 handheld pixels high.
			k: row / 18.0,
		}
	}

	fn col_width(&self, m: &Metrics, c: usize) -> f64 {
		let w = match self.widening.get() {
			Some((col, w)) if col == c => w,
			_ => self.sheet.borrow().columns.get(c).map_or(DEFAULT_WIDTH, |c| c.width),
		};
		// A stored width can be any u32; TI never writes one over MAX_WIDTH.
		(f64::from(w.min(MAX_WIDTH)) * m.k).round()
	}

	/// Left edge and width of column `c` when it is shown.
	fn col_x(&self, m: &Metrics, c: usize) -> Option<(f64, f64)> {
		let mut x = m.head;
		for i in self.left.get()..nspire_doc::apps::COLUMNS {
			let w = self.col_width(m, i);
			if i == c {
				return Some((x, w));
			}
			x += w;
		}
		None
	}

	/// The height of a data row in handheld pixels.
	fn row_height(&self, row: i32) -> u32 {
		let row = row.max(0) as u32;
		match self.raising.get() {
			Some((r, h)) if r == row => h,
			_ => self.sheet.borrow().heights.get(&row).copied().unwrap_or(DEFAULT_HEIGHT),
		}
	}

	/// The height of a row on screen.
	fn row_h(&self, m: &Metrics, row: i32) -> f64 {
		(m.row * f64::from(self.row_height(row)) / f64::from(DEFAULT_HEIGHT)).round()
	}

	/// Top of a row on screen (the two header rows are always shown).
	fn row_y(&self, m: &Metrics, row: i32) -> f64 {
		match row {
			NAME_ROW | COLUMN_ROW => 0.0,
			FORMULA_ROW => m.row,
			r => 2.0 * m.row + (self.top.get()..r).map(|r| self.row_h(m, r)).sum::<f64>(),
		}
	}

	/// How many of the rows from `from` on, up or down by `by`, are shown in full together.
	fn rows_from(&self, m: &Metrics, from: i32, by: i32) -> i32 {
		let room = f64::from(self.grid.height()) - 2.0 * m.row;
		let (mut used, mut n) = (self.row_h(m, from), 1);
		loop {
			used += self.row_h(m, from + by * n);
			if used > room {
				return n;
			}
			n += 1;
		}
	}

	fn visible_rows(&self, m: &Metrics) -> i32 {
		self.rows_from(m, self.top.get(), 1)
	}

	/// The cell under a point; the row number column gives a row, the letter part of the top row a column.
	fn pick(&self, x: f64, y: f64) -> Option<Pos> {
		let m = self.metrics();
		let row = match (y / m.row).floor() as i32 {
			0 => NAME_ROW,
			1 => FORMULA_ROW,
			_ => {
				let (mut row, mut end) = (self.top.get(), 2.0 * m.row);
				loop {
					end += self.row_h(&m, row);
					if y < end || row > model::LAST_ROW {
						break row;
					}
					row += 1;
				}
			}
		};
		if row > model::LAST_ROW {
			return None;
		}
		if x < m.head {
			return match row {
				NAME_ROW => None,
				FORMULA_ROW => None,
				r => Some(Pos::new(ROW_COL, r)),
			};
		}
		let col = (self.left.get()..nspire_doc::apps::COLUMNS)
			.find(|&c| self.col_x(&m, c).is_some_and(|(cx, w)| x >= cx && x < cx + w))?;
		Some(Pos::new(col as i32, row))
	}

	/// The column whose right border is under a point of the top row.
	fn border_at(&self, x: f64, y: f64) -> Option<usize> {
		let m = self.metrics();
		if y >= m.row {
			return None;
		}
		(self.left.get()..nspire_doc::apps::COLUMNS)
			.find(|&c| self.col_x(&m, c).is_some_and(|(cx, w)| (x - (cx + w)).abs() <= 3.0))
	}

	// ----- drawing -----

	pub(super) fn redraw(&self) {
		self.grid.queue_draw();
		let s = self.sel.get();
		let p = s.cursor;
		let name = match (p.column(), p.data_row()) {
			(Some(c), Some(r)) if !s.columns() => format!("{}{r}", model::letter(c)),
			(Some(c), _) => model::letter(c),
			(None, _) => String::new(),
		};
		if !self.cell_ref.is_editable() {
			self.cell_ref.set_text(&name);
		}
		self.contents.set_label(&if s.rows() || s.columns() {
			String::new()
		} else {
			// TI shows a linked cell as `a:=2.`.
			let name = self.linked(p).map(|n| format!("{n}:=")).unwrap_or_default();
			to_unicode(&format!("{name}{}", self.cell_text(p)))
		});
	}

	fn draw(&self, w: &gtk::Widget, s: &gtk::Snapshot) {
		let m = self.metrics();
		let (width, height) = (f64::from(w.width()), f64::from(w.height()));
		let fg = w.color();
		let tint = |a: f32| gdk::RGBA::new(fg.red(), fg.green(), fg.blue(), a);
		let rect = |x: f64, y: f64, rw: f64, rh: f64| graphene::Rect::new(x as f32, y as f32, rw as f32, rh as f32);
		let text = |t: &str, x: f64, y: f64, cw: f64, right: bool, color: &gdk::RGBA| {
			draw_text(w, s, t, &rect(x, y, cw, m.row), right, color);
		};
		let sheet = self.sheet.borrow();
		let settings = self
			.tab
			.upgrade()
			.map(|t| t.doc.borrow().display_settings())
			.unwrap_or_default();
		let sel = self.sel.get();
		let rows = self.visible_rows(&m);
		let top = self.top.get();
		let height_of = |r: i32| if r < 1 { m.row } else { self.row_h(&m, r) };
		// A line of text in the middle of a taller row, as TI shows it.
		let middle = |r: i32| self.row_y(&m, r) + ((height_of(r) - m.row) / 2.0).round();
		// Header backgrounds: the two top rows and the row numbers.
		s.append_color(&tint(0.07), &rect(0.0, 0.0, width, 2.0 * m.row));
		s.append_color(&tint(0.07), &rect(0.0, 2.0 * m.row, m.head, height));
		// Selection fill under the text.
		let (c0, c1, r0, r1) = sel.rect();
		let sel_tint = tint(0.16);
		for c in self.left.get()..nspire_doc::apps::COLUMNS {
			let Some((x, cw)) = self.col_x(&m, c) else { break };
			if x > width {
				break;
			}
			let ci = c as i32;
			if (c0..=c1).contains(&ci) || (sel.rows() && ci >= 0) {
				for r in [NAME_ROW, FORMULA_ROW].into_iter().chain(top..top + rows + 1) {
					if r >= r0.max(NAME_ROW) && r <= r1 && !(sel.columns() && r < 1) {
						s.append_color(&sel_tint, &rect(x, self.row_y(&m, r), cw, height_of(r)));
					}
				}
			}
			// Top row: the letter, then the list name.
			let col = sheet.columns.get(c);
			let name = col.and_then(|c| c.name.as_deref()).unwrap_or("");
			text(&model::letter(c), x, 0.0, cw, false, &tint(0.6));
			let lw = f64::from(w.create_pango_layout(Some("W")).pixel_extents().1.width()) + 4.0;
			text(name, x + lw, 0.0, cw - lw, false, &fg);
			let formula = col.and_then(|c| c.formula.as_deref()).unwrap_or("");
			text(formula, x, m.row, cw, false, &fg);
			if let Some(col) = col {
				for cell in &col.cells {
					let r = i32::try_from(cell.row).unwrap_or(i32::MAX);
					if r >= top && r <= top + rows {
						let shown = model::shown(&cell.data, &settings);
						let right = model::is_number(&cell.data);
						let look = (right, col.linked.contains_key(&cell.row));
						draw_line(w, s, &shown, &rect(x, middle(r), cw, m.row), look, &fg);
					}
				}
			}
		}
		// Row numbers and the formula row's mark.
		text("=", 0.0, m.row, m.head, false, &tint(0.6));
		for r in top..=(top + rows).min(model::LAST_ROW) {
			if sel.rows() && (r0..=r1).contains(&r) {
				s.append_color(&sel_tint, &rect(0.0, self.row_y(&m, r), m.head, height_of(r)));
			}
			text(&r.to_string(), 0.0, middle(r), m.head, true, &tint(0.6));
		}
		// Grid lines.
		let line = tint(0.22);
		for r in [NAME_ROW, FORMULA_ROW].into_iter().chain(top..=top + rows + 1) {
			s.append_color(&line, &rect(0.0, self.row_y(&m, r), width, 1.0));
		}
		s.append_color(&tint(0.5), &rect(0.0, 2.0 * m.row, width, 1.0));
		s.append_color(&line, &rect(m.head, 0.0, 1.0, height));
		for c in self.left.get()..nspire_doc::apps::COLUMNS {
			let Some((x, cw)) = self.col_x(&m, c) else { break };
			if x > width {
				break;
			}
			s.append_color(&line, &rect(x + cw, 0.0, 1.0, height));
		}
		// Move Column: a bar where the column goes.
		if let Some((from, to)) = self.moving.get()
			&& from != to
			&& let Some((x, cw)) = self.col_x(&m, to)
		{
			let x = if to > from { x + cw - 1.0 } else { x - 1.0 };
			s.append_color(&tint(0.9), &rect(x, 0.0, 3.0, height));
		}
		// Select Formula Range: a dotted frame.
		if let Some((x0, y0, x1, y1)) = self.picking.get().and_then(|p| {
			let (c0, c1, r0, r1) = p.rect();
			let (r0, r1) = (r0.max(top), r1.min(top + rows));
			let left = self.left.get().max(c0.max(0) as usize);
			let (x0, _) = self.col_x(&m, left)?;
			let (x1, w1) = self.col_x(&m, c1.max(0) as usize)?;
			(r0 <= r1).then(|| (x0, self.row_y(&m, r0), x1 + w1, self.row_y(&m, r1) + height_of(r1)))
		}) {
			let dot = |x: f64, y: f64| s.append_color(&tint(0.9), &rect(x, y, 2.0, 2.0));
			for i in 0..=((x1 - x0) / 5.0) as i32 {
				dot(x0 + 5.0 * f64::from(i), y0);
				dot(x0 + 5.0 * f64::from(i), y1 - 1.0);
			}
			for i in 0..=((y1 - y0) / 5.0) as i32 {
				dot(x0, y0 + 5.0 * f64::from(i));
				dot(x1 - 1.0, y0 + 5.0 * f64::from(i));
			}
		}
		// The cursor: a frame around the current cell.
		let p = sel.cursor;
		if let (Some(c), true) = (p.column(), p.row >= NAME_ROW)
			&& let Some((x, cw)) = self.col_x(&m, c)
			&& (p.row < 1 || (p.row >= top && p.row <= top + rows))
		{
			let cell = rect(x, self.row_y(&m, p.row), cw, height_of(p.row));
			draw_frame(s, &cell, &tint(0.9));
		}
	}

	// ----- selection -----

	/// The selection.
	pub fn selection(&self) -> Selection {
		self.sel.get()
	}

	/// Select and scroll the cursor into view.
	pub fn select(&self, s: Selection) {
		// Any other move ends Move Column and Resize Column Width (storing nothing); their own steps set them again.
		self.moving.set(None);
		self.widening.set(None);
		self.raising.set(None);
		self.sel.set(s);
		self.menu_changed();
		self.scroll_to(s.cursor);
		self.keep();
		self.redraw();
	}

	/// Scroll until the cell `p` is shown.
	fn scroll_to(&self, p: Pos) {
		let m = self.metrics();
		let rows = self.visible_rows(&m);
		let r = p.row;
		if r >= 1 {
			if r < self.top.get() {
				self.set_top(r);
			} else if r > self.top.get() + rows - 1 {
				self.set_top(r - self.rows_from(&m, r, -1) + 1);
			}
		}
		if let Some(c) = p.column() {
			if c < self.left.get() {
				self.left.set(c);
			} else {
				// Scroll right until the whole column fits.
				while self.left.get() < c
					&& self
						.col_x(&m, c)
						.is_none_or(|(x, w)| x + w > f64::from(self.grid.width()).max(m.head + w))
				{
					self.left.set(self.left.get() + 1);
				}
			}
		}
	}

	fn set_top(&self, top: i32) {
		self.top.set(top.clamp(1, model::LAST_ROW));
		self.vbar.adjustment().set_value(f64::from(self.top.get()));
	}

	fn scroll_by(&self, dcol: i32, drow: i32) {
		if drow != 0 {
			self.set_top(self.top.get() + drow);
		}
		if dcol != 0 {
			let left = (self.left.get() as i32 + dcol).clamp(0, nspire_doc::apps::COLUMNS as i32 - 1);
			self.left.set(left as usize);
		}
		self.keep();
		self.redraw();
	}

	fn keep(&self) {
		let (s, t, l) = (self.sel.get(), self.top.get(), self.left.get());
		KEPT.with_borrow_mut(|k| {
			k.retain(|(tab, p, ..)| tab.upgrade().is_some() && *p != self.pane);
			k.push((self.tab.clone(), self.pane, s, t, l));
		});
	}

	fn step(&self, dcol: i32, drow: i32, extend: bool) {
		let mut s = self.sel.get();
		s.step(dcol, drow, extend);
		self.select(s);
	}

	fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		use gdk::Key;
		let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
		let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
		let page = self.visible_rows(&self.metrics());
		// Resize Column Width: Left and Right show the width, Enter stores it as one step, Escape leaves it.
		if let Some((column, width)) = self.widening.get() {
			match key {
				Key::Left | Key::KP_Left | Key::Right | Key::KP_Right => {
					let wider = matches!(key, Key::Right | Key::KP_Right);
					self.widening.set(Some((column, model::resize_step(width, wider))));
					self.redraw();
				}
				Key::Return | Key::KP_Enter => {
					self.widening.set(None);
					let old = self
						.sheet
						.borrow()
						.columns
						.get(column)
						.map_or(DEFAULT_WIDTH, |c| c.width);
					if old != width {
						self.apply_all("Resize Column Width", vec![ListsEdit::SetColumnWidth { column, width }]);
					}
					self.redraw();
				}
				Key::Escape => {
					self.widening.set(None);
					self.redraw();
				}
				_ => return glib::Propagation::Proceed,
			}
			return glib::Propagation::Stop;
		}
		// Resize Row Height, the same with Up and Down in steps of TI's row height.
		if let Some((row, height)) = self.raising.get() {
			let show = |h: u32| self.raising.set(Some((row, h.clamp(DEFAULT_HEIGHT, MAX_HEIGHT))));
			match key {
				Key::Up | Key::KP_Up => show(height - DEFAULT_HEIGHT),
				Key::Down | Key::KP_Down => show(height + DEFAULT_HEIGHT),
				Key::Return | Key::KP_Enter => {
					self.raising.set(None);
					if self.row_height(row as i32) != height {
						self.apply_all("Resize Row Height", vec![ListsEdit::SetRowHeight { row, height }]);
					}
				}
				Key::Escape => self.raising.set(None),
				_ => return glib::Propagation::Proceed,
			}
			self.redraw();
			return glib::Propagation::Stop;
		}
		// Move Column: Left and Right pick the place, Enter moves, Escape leaves it.
		if let Some((from, to)) = self.moving.get() {
			let at = |to: usize| {
				self.select(Selection::at(Pos::new(to as i32, COLUMN_ROW)));
				self.moving.set(Some((from, to)));
			};
			match key {
				Key::Left | Key::KP_Left => at(to.saturating_sub(1)),
				Key::Right | Key::KP_Right => at((to + 1).min(nspire_doc::apps::COLUMNS - 1)),
				Key::Return | Key::KP_Enter => {
					self.moving.set(None);
					if from != to {
						self.settle();
						let edits = std::iter::once(ListsEdit::MoveColumn { from, to });
						let moved = model::moved_column(&self.sheet.borrow(), from, to);
						self.apply_all("Move Column", edits.chain(moved).collect());
					}
					self.redraw();
				}
				Key::Escape => self.select(Selection::at(Pos::new(from as i32, COLUMN_ROW))),
				_ => return glib::Propagation::Proceed,
			}
			return glib::Propagation::Stop;
		}
		match key {
			Key::Up | Key::KP_Up => self.step(0, -1, shift),
			Key::Down | Key::KP_Down => self.step(0, 1, shift),
			Key::Left | Key::KP_Left => self.step(-1, 0, shift),
			Key::Right | Key::KP_Right => self.step(1, 0, shift),
			Key::Page_Up | Key::KP_Page_Up => self.step(0, -page, shift),
			Key::Page_Down | Key::KP_Page_Down => self.step(0, page, shift),
			// TI's handheld keys: Ctrl+9 Page Up, Ctrl+3 Page Down.
			Key::_9 if ctrl => self.step(0, -page, false),
			Key::_3 if ctrl => self.step(0, page, false),
			Key::Home if ctrl => self.select(Selection::at(Pos::new(0, 1))),
			// Tab jumps between the name cell and the data.
			Key::Tab | Key::ISO_Left_Tab => {
				let p = self.sel.get().cursor;
				let col = p.col.max(0);
				let row = if p.row >= 1 { NAME_ROW } else { 1 };
				self.select(Selection::at(Pos::new(col, row)));
			}
			Key::g | Key::G if ctrl => self.go_to(),
			Key::t | Key::T if ctrl => self.switch_table(),
			Key::r | Key::R if ctrl => self.recalculate(),
			Key::c | Key::C if ctrl => {
				self.copy();
			}
			Key::x | Key::X if ctrl => self.cut(),
			Key::v | Key::V if ctrl => self.paste(),
			Key::Return | Key::KP_Enter => self.begin_edit(None),
			Key::Menu => self.menu_at_cursor(),
			Key::F10 if shift => self.menu_at_cursor(),
			Key::Delete | Key::KP_Delete => self.clear_selection(),
			Key::BackSpace => {
				self.clear_selection();
				self.begin_edit(Some(String::new()));
			}
			_ if ctrl || state.contains(gdk::ModifierType::ALT_MASK) => return glib::Propagation::Proceed,
			_ => match super::im::typed(key) {
				Some(text) => self.begin_edit(Some(text)),
				None => return glib::Propagation::Proceed,
			},
		}
		glib::Propagation::Stop
	}

	// ----- editing -----

	/// The text the editor of a cell starts with.
	pub(super) fn cell_text(&self, p: Pos) -> String {
		let sheet = self.sheet.borrow();
		let Some(col) = p.column().and_then(|c| sheet.columns.get(c)) else {
			return String::new();
		};
		match p.row {
			NAME_ROW => col.name.clone().unwrap_or_default(),
			FORMULA_ROW => col.formula.clone().unwrap_or_default(),
			r => u32::try_from(r)
				.ok()
				.and_then(|r| col.cell(r))
				.map(model::edit_text)
				.unwrap_or_default(),
		}
	}

	/// The variable that the cell `p` is linked to.
	fn linked(&self, p: Pos) -> Option<String> {
		let sheet = self.sheet.borrow();
		sheet.columns.get(p.column()?)?.linked.get(&p.data_row()?).cloned()
	}

	/// Variables ▸ Link To, on a cell: TI asks before the variable's value goes over what the cell holds.
	fn link_cell(&self, p: Pos, name: &str) {
		let (Some(column), Some(row)) = (p.column(), p.data_row()) else {
			return;
		};
		let Some(win) = self.root.root().and_downcast::<gtk::Window>() else {
			return;
		};
		let edit = ListsEdit::LinkCell {
			column,
			row,
			name: Some(name.to_owned()),
		};
		let filled = !self.cell_text(p).is_empty();
		let twice = {
			let sheet = self.sheet.borrow();
			let mut links = (sheet.columns.iter().enumerate()).flat_map(|(c, k)| k.linked.iter().map(move |l| (c, l)));
			links.any(|(c, (r, n))| (c, *r) != (column, row) && nspire_doc::sym::same_name(n, name))
		};
		let (weak, tab) = (self.weak(), self.tab.upgrade());
		tab.iter().for_each(|t| t.asking.set(true));
		glib::spawn_future_local(async move {
			let go = if twice {
				dialogs::ask(&win, "Link Error", nspire_doc::apps::LINKED_TWICE, &["OK"], 0).await;
				false
			} else {
				!filled || dialogs::proceed(&win, DATA_LOSS.0, DATA_LOSS.1).await
			};
			tab.iter().for_each(|t| t.asking.set(false));
			if go && let Some(v) = weak.upgrade().map(ListsView) {
				v.apply(edit);
				v.after_link(column, row);
			}
		});
	}

	/// Variables ▸ Store Var, on a cell: the variable gets the cell's value, and the two are linked. The cell keeps its
	/// formula, unless that reads the variable.
	fn store_var(&self, p: Pos) {
		let (Some(column), Some(row)) = (p.column(), p.data_row()) else {
			return;
		};
		let value = self
			.sheet
			.borrow()
			.columns
			.get(column)
			.and_then(|c| Some(c.cell(row)?.data.clone()))
			// A cell without a value, or with an error, has nothing to store.
			.filter(|v| !v.is_empty() && !v.starts_with(nspire_doc::apps::CELL_ERROR));
		let Some((win, value)) = self.root.root().and_downcast::<gtk::Window>().zip(value) else {
			return;
		};
		let problem = self.pane.problem;
		let weak = self.weak();
		glib::spawn_future_local(async move {
			let asked = super::scripteditor::prompt(&win, "Store Var", "Variable name", "").await;
			let name = asked.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
			let Some((name, v)) = name.zip(weak.upgrade().map(ListsView)) else {
				return;
			};
			let Some(tab) = v.tab.upgrade() else { return };
			let variable = nspire_doc::sym::Variable::new(&name, nspire_doc::sym::kind_of(&value), &value);
			let readers = model::followers(&v.sheet.borrow(), std::slice::from_ref(&name));
			let circular = readers.iter().any(|j| match j {
				model::Job::Cell(c, r, _) | model::Job::Circular(c, r, _) => (*c, *r) == (column, row),
				_ => false,
			});
			let link = ListsEdit::LinkCell {
				column,
				row,
				name: Some(name),
			};
			let pane = v.pane;
			let mut edits = vec![
				Edit::SetVariable { problem, variable },
				Edit::Lists { pane, edit: link },
			];
			let formula = v.sheet.borrow().columns.get(column).and_then(|c| c.cell(row).cloned());
			if let Some(cell) = formula.filter(|c| c.formula != c.data && !circular) {
				let edit = ListsEdit::SetCell { column, cell };
				edits.push(Edit::Lists { pane, edit });
			}
			tab.store_sheet("Store Var", edits, Some(pane));
			v.reload(&tab);
			v.after_link(column, row);
		});
	}

	/// The formulas that read the cell or its variable compute again.
	fn after_link(&self, column: usize, row: u32) {
		let Some(tab) = self.tab.upgrade() else { return };
		let sheet = self.sheet.borrow().clone();
		let jobs = model::dependents(&sheet, &[(column, row)]);
		if !jobs.is_empty() {
			self.run(&tab, sheet, jobs, Vec::new());
		}
	}

	/// Actions ▸ Select ▸ Select Formula Range, while a cell's formula is edited: Shift and the arrows or the mouse
	/// mark cells from the edited one on, Enter puts their reference in place of the editor's selected text.
	fn select_range(&self) {
		let Some(p) = self.editing.get().filter(|p| p.data_row().is_some()) else {
			return;
		};
		if self.entry.text().trim_start().starts_with('=') {
			self.show_picked(Selection::at(p));
		} else if let Some(win) = self.root.root().and_downcast::<gtk::Window>() {
			glib::spawn_future_local(async move {
				dialogs::ask(&win, "Selection Error", NOT_A_FORMULA, &["OK"], 0).await;
			});
		}
	}

	/// Mark the cells `s` for the formula, the last one in view.
	fn show_picked(&self, s: Selection) {
		self.picking.set(Some(s));
		self.scroll_to(s.cursor);
		self.place_entry();
		self.grid.queue_draw();
	}

	fn pick_key(&self, key: gdk::Key, shift: bool) -> glib::Propagation {
		use gdk::Key;
		let Some(mut s) = self.picking.get() else {
			return glib::Propagation::Proceed;
		};
		let page = self.visible_rows(&self.metrics());
		let by = match key {
			Key::Up | Key::KP_Up => (0, -1),
			Key::Down | Key::KP_Down => (0, 1),
			Key::Left | Key::KP_Left => (-1, 0),
			Key::Right | Key::KP_Right => (1, 0),
			Key::Page_Up | Key::KP_Page_Up => (0, -page),
			Key::Page_Down | Key::KP_Page_Down => (0, page),
			Key::Return | Key::KP_Enter => {
				self.picking.set(None);
				let name = |p: Pos| format!("{}{}", model::letter(p.col.max(0) as usize).to_lowercase(), p.row);
				let mut text = name(s.anchor);
				if s.anchor != s.cursor {
					text = format!("{text}:{}", name(s.cursor));
				}
				self.entry.delete_selection();
				let mut at = self.entry.position();
				self.entry.insert_text(&text, &mut at);
				self.entry.set_position(at);
				self.scroll_to(self.sel.get().cursor);
				self.place_entry();
				self.grid.queue_draw();
				return glib::Propagation::Stop;
			}
			Key::Escape => {
				self.picking.set(None);
				self.scroll_to(self.sel.get().cursor);
				self.place_entry();
				self.grid.queue_draw();
				return glib::Propagation::Stop;
			}
			Key::Shift_L | Key::Shift_R => return glib::Propagation::Proceed,
			_ => return glib::Propagation::Stop,
		};
		if shift {
			s.step(by.0, by.1, true);
			self.show_picked(s);
		}
		glib::Propagation::Stop
	}

	/// Put the editor over its cell, or at the edge of the grid nearest to it.
	fn place_entry(&self) {
		let Some(p) = self.editing.get() else { return };
		let m = self.metrics();
		let c = p.column().unwrap_or(0);
		let (x, w) = self.col_x(&m, c).unwrap_or_else(|| (m.head, self.col_width(&m, c)));
		let top = if p.row < 1 {
			self.row_y(&m, p.row)
		} else {
			let bottom = (f64::from(self.grid.height()) - m.row).max(2.0 * m.row);
			let spare = self.row_h(&m, p.row) - m.row;
			let y = if p.row < self.top.get() {
				0.0
			} else {
				self.row_y(&m, p.row) + spare / 2.0
			};
			y.clamp(2.0 * m.row, bottom)
		};
		self.entry.set_margin_start(x as i32);
		self.entry.set_margin_top(top as i32);
		self.entry.set_width_request(w.max(m.row * 3.0) as i32);
	}

	/// Edit the cursor's cell in place, starting with `text` (typing) or the cell's own text (Enter).
	pub fn begin_edit(&self, text: Option<String>) {
		let p = self.sel.get().cursor;
		if p.column().is_none() || p.row < NAME_ROW {
			return;
		}
		self.select(Selection::at(p));
		let mut text = text.unwrap_or_else(|| self.cell_text(p));
		// TI starts a column formula's edit with its `=`.
		if p.row == FORMULA_ROW && !text.starts_with('=') {
			text.insert(0, '=');
		}
		self.editing.set(Some(p));
		self.menu_changed();
		self.entry.set_text(&text);
		self.place_entry();
		self.entry.set_visible(true);
		// Select-on-focus would clear a selection made just after it (Data Capture's `var`).
		self.entry.grab_focus_without_selecting();
		self.entry.set_position(-1);
	}

	/// Leave the editor, storing what was typed (`store`) or not.
	pub fn end_edit(&self, store: bool) {
		let Some(p) = self.editing.take() else { return };
		self.picking.set(None);
		self.menu_changed();
		let mut text = model::retyped(&self.cell_text(p), &self.entry.text());
		if p.row == FORMULA_ROW && text.trim() == "=" {
			text.clear();
		}
		self.entry.set_visible(false);
		self.grid.grab_focus();
		if store && text != self.cell_text(p) {
			self.store(p, text.trim());
		}
	}

	/// Enters the open cell and moves on. A formula that reads itself stays open, under TI's message (run 12).
	fn enter(&self, dx: i32, dy: i32) {
		if let Some(p) = self.editing.get()
			&& let (Some(column), r @ (FORMULA_ROW | 1..)) = (p.column(), p.row)
			&& let Some(win) = self.root.root().and_downcast::<gtk::Window>()
			&& let text = self.entry.text()
			&& (r == FORMULA_ROW || text.trim().starts_with('='))
			&& let text = format!("={}", text.trim().trim_start_matches('='))
			&& model::circular(&self.sheet.borrow(), (column, u32::try_from(r).unwrap_or(0)), &text)
		{
			glib::spawn_future_local(async move {
				dialogs::ask(&win, "Syntax Error", "Circular definition", &["OK"], 0).await;
			});
			return;
		}
		self.end_edit(true);
		self.step(dx, dy, false);
	}

	/// Store typed text in a cell: a name, a column formula or a cell entry.
	pub(super) fn store(&self, p: Pos, text: &str) {
		let Some(column) = p.column() else { return };
		let opt = (!text.is_empty()).then(|| text.to_owned());
		let edit = match p.row {
			NAME_ROW => {
				let twice = opt.as_deref().is_some_and(|n| {
					let sheet = self.sheet.borrow();
					let named =
						|c: &nspire_doc::apps::Column| c.name.as_deref().is_some_and(|m| m.eq_ignore_ascii_case(n));
					sheet.columns.iter().enumerate().any(|(i, c)| i != column && named(c))
				});
				if let (true, Some(win)) = (twice, self.root.root().and_downcast::<gtk::Window>()) {
					glib::spawn_future_local(async move {
						dialogs::ask(&win, "Link Error", nspire_doc::apps::LINKED_TWICE, &["OK"], 0).await;
					});
					return;
				}
				ListsEdit::SetColumnName { column, name: opt }
			}
			FORMULA_ROW => {
				let formula = opt.map(|f| if f.starts_with('=') { f } else { format!("={f}") });
				// TI stores Data Capture's formula with a quote mark before the name.
				let formula = formula.map(|f| {
					let ti = model::capture_of(&f).map(|(n, a)| model::capture_formula(n, a));
					ti.unwrap_or(f)
				});
				self.store_cells(Vec::new(), vec![(column, formula)]);
				return;
			}
			r => {
				let row = u32::try_from(r).unwrap_or(1);
				self.store_over(vec![(column, row, text.to_owned())], |_| {});
				return;
			}
		};
		self.apply(edit);
	}

	/// Store typed entries (empty text clears a cell) and column formulas (`None` removes one), and compute them
	/// and every formula that reads them on the problem's engine; all of it goes into the document as one step.
	pub(super) fn store_cells(&self, entries: Vec<(usize, u32, String)>, formulas: Vec<(usize, Option<String>)>) {
		self.store_with(entries, formulas, None);
	}

	/// [`Self::store_cells`], then `stored`. A column that takes a cell loses its formula, after TI's question.
	pub(super) fn store_over(&self, entries: Vec<(usize, u32, String)>, stored: impl FnOnce(&ListsView) + 'static) {
		let mut over: Vec<usize> = entries.iter().map(|e| e.0).collect();
		over.sort_unstable();
		over.dedup();
		over.retain(|&c| self.sheet.borrow().columns.get(c).is_some_and(|c| c.formula.is_some()));
		let win = self.root.root().and_downcast::<gtk::Window>();
		let Some(win) = win.filter(|_| !over.is_empty()) else {
			self.store_cells(entries, Vec::new());
			stored(self);
			return;
		};
		let (weak, tab) = (self.weak(), self.tab.upgrade());
		tab.iter().for_each(|t| t.asking.set(true));
		glib::spawn_future_local(async move {
			let proceed = dialogs::proceed(&win, DATA_LOSS.0, DATA_LOSS.1).await;
			tab.iter().for_each(|t| t.asking.set(false));
			if proceed && let Some(v) = weak.upgrade().map(ListsView) {
				v.store_cells(entries, over.into_iter().map(|c| (c, None)).collect());
				stored(&v);
			}
		});
	}

	/// [`Self::store_cells`], with what `test` draws in the same step.
	fn store_with(
		&self,
		entries: Vec<(usize, u32, String)>,
		formulas: Vec<(usize, Option<String>)>,
		test: Option<model::DrawnTest>,
	) {
		let Some(tab) = self.tab.upgrade() else { return };
		// A document cannot hold a form feed or most control characters: typed, pasted or filled, they are dropped.
		let xml = |t: String| -> String { t.chars().filter(|&c| nspire_doc::xml::is_xml_char(c)).collect() };
		let entries: Vec<_> = entries.into_iter().map(|(c, r, t)| (c, r, xml(t))).collect();
		let formulas: Vec<_> = formulas.into_iter().map(|(c, f)| (c, f.map(xml))).collect();
		let mut sheet = self.sheet.borrow().clone();
		let mut edits = Vec::new();
		for (column, formula) in formulas.iter().cloned() {
			if let Some(col) = sheet.columns.get_mut(column) {
				col.formula.clone_from(&formula);
			}
			edits.push(ListsEdit::SetColumnFormula { column, formula });
		}
		// One pass a column: a sort or fill can store a whole page.
		let mut stored: HashMap<usize, HashSet<u32>> = HashMap::new();
		for (column, row, _) in &entries {
			stored.entry(*column).or_default().insert(*row);
		}
		for (column, rows) in &stored {
			if let Some(col) = sheet.columns.get_mut(*column) {
				col.cells.retain(|c| !rows.contains(&c.row));
			}
		}
		for (column, row, text) in &entries {
			let Some(col) = sheet.columns.get_mut(*column) else {
				continue;
			};
			match model::entry(text) {
				Some(formula) if formula.starts_with('=') => {
					// Shown empty, and read so by the next entry, until the engine's value arrives.
					col.cells.push(nspire_doc::apps::Cell {
						row: *row,
						formula: formula.clone(),
						data: String::new(),
					});
				}
				Some(value) => {
					let cell = nspire_doc::apps::Cell {
						row: *row,
						formula: value.clone(),
						data: value,
					};
					col.cells.push(cell.clone());
					edits.push(ListsEdit::SetCell { column: *column, cell });
				}
				None => edits.push(ListsEdit::ClearCell {
					column: *column,
					row: *row,
				}),
			}
		}
		let columns = formulas.iter().filter(|f| f.1.is_some()).map(|f| (f.0, 0));
		let changed: Vec<(usize, u32)> = entries.iter().map(|(c, r, _)| (*c, *r)).chain(columns).collect();
		let mut jobs = model::dependents(&sheet, &changed);
		// Data Capture ▸ Automatic records the variable's value at once (TI run 6).
		for (column, formula) in &formulas {
			if let Some((name, true)) = formula.as_deref().and_then(model::capture_of) {
				jobs.insert(0, model::Job::Capture(*column, name.to_owned(), false));
			}
		}
		let mut job = model::Run::new(&sheet, jobs, edits);
		job.test = test;
		self.run_job(&tab, sheet, job);
	}

	/// Show `sheet` at once and compute `jobs` on it ([`spawn`]).
	fn run(&self, tab: &DocTab, sheet: Spreadsheet, jobs: Vec<model::Job>, edits: Vec<ListsEdit>) {
		let job = model::Run::new(&sheet, jobs, edits);
		self.run_job(tab, sheet, job);
	}

	fn run_job(&self, tab: &DocTab, sheet: Spreadsheet, job: model::Run) {
		*self.sheet.borrow_mut() = sheet;
		self.redraw();
		spawn(tab, self.pane, self.weak(), job);
	}

	/// Run an item of TI's menu ([`model::MENU`]): a command, or text to type into the cell.
	pub fn menu(&self, command: &str) {
		if let Some(t) = self.table() {
			return t.menu(command);
		}
		let p = self.sel.get().cursor;
		let (col, row) = (p.col.max(0), p.row.max(1));
		// From the toolbox the keyboard goes back to the cell being edited.
		if self.editing.get().is_some() {
			self.entry.grab_focus_without_selecting();
		}
		match command {
			"select-row" => self.select(Selection::at(Pos::new(ROW_COL, row))),
			"select-column" => self.select(Selection::at(Pos::new(col, COLUMN_ROW))),
			"select-range" => self.select_range(),
			"goto" => self.go_to(),
			"recalculate" => self.recalculate(),
			"insert-cell" if p.row >= 1 => self.insert_as(Selection::at(p)),
			"insert-row" if p.row >= 1 => self.insert_as(Selection::at(Pos::new(ROW_COL, p.row))),
			"insert-column" => self.insert_as(Selection::at(Pos::new(col, COLUMN_ROW))),
			"sequence" => self.sequence(),
			"fill" => self.fill(),
			"sort" => self.sort(),
			"quick-graph" => self.quick_graph(),
			"summary-plot" => self.summary_plot(),
			"move-column" => {
				self.select(Selection::at(Pos::new(col, COLUMN_ROW)));
				self.moving.set(Some((col as usize, col as usize)));
			}
			// TI greys the Resize items on rows and on more than one column.
			"max-width" | "min-width" | "resize-width" if !model::one_column(&self.sel.get()) => {}
			"max-width" => self.apply(ListsEdit::SetColumnWidth {
				column: col as usize,
				width: model::MAX_RESIZE,
			}),
			"min-width" => self.apply(ListsEdit::SetColumnWidth {
				column: col as usize,
				width: model::MIN_RESIZE,
			}),
			"resize-width" => {
				let width = self
					.sheet
					.borrow()
					.columns
					.get(col as usize)
					.map_or(DEFAULT_WIDTH, |c| c.width);
				self.select(Selection::at(Pos::new(col, COLUMN_ROW)));
				self.widening.set(Some((col as usize, width.clamp(1, MAX_WIDTH))));
			}
			"resize-height" if self.sel.get().rows() => {
				self.select(Selection::at(Pos::new(ROW_COL, row)));
				self.raising.set(Some((row as u32, self.row_height(row))));
			}
			// TI types `=capture(var,1)` into the formula cell with `var` selected (TI run 6).
			id if id.starts_with("capture:") => {
				self.select(Selection::at(Pos::new(col, FORMULA_ROW)));
				self.type_text(&format!("capture(var{CARET},{})", &id["capture:".len()..]));
				let end = self.entry.position();
				self.entry.select_region(end - 3, end);
			}
			id if id.starts_with("stat:") => self.statistics(&id["stat:".len()..]),
			"clear" => self.clear_selection(),
			"delete" => self.delete(),
			// The name of a column links it to that list.
			"store-var" => self.store_var(p),
			"unlink" => match p.column().zip(p.data_row()) {
				Some((column, row)) => self.apply(ListsEdit::LinkCell {
					column,
					row,
					name: None,
				}),
				None => self.store(Pos::new(p.col, NAME_ROW), ""),
			},
			id if id.starts_with("link:") => match p.data_row() {
				Some(_) => self.link_cell(p, &id["link:".len()..]),
				None => self.store(Pos::new(p.col, NAME_ROW), &id["link:".len()..]),
			},
			"switch-table" => self.switch_table(),
			text if text.contains(CARET) => self.type_text(text.strip_prefix("var:").unwrap_or(text)),
			_ => {}
		}
	}

	/// Type a menu item's text at the caret, starting a formula edit of the cell first; the caret stays at `▮`.
	fn type_text(&self, spec: &str) {
		if self.editing.get().is_none() {
			let formula = self.sel.get().cursor.row == FORMULA_ROW;
			self.begin_edit(Some(if formula { String::new() } else { "=".into() }));
		}
		if self.editing.get().is_none() {
			return;
		}
		let (before, after) = spec.split_once(CARET).unwrap_or((spec, ""));
		let mut pos = self.entry.position();
		self.entry.insert_text(&format!("{before}{after}"), &mut pos);
		self.entry.set_position(pos - after.chars().count() as i32);
	}

	/// Table ▸ Switch to Table (Ctrl+T), as one step; [`TableView::switch`] goes back. With no function in the
	/// problem TI says so first and still switches (TI run 9).
	pub fn switch_table(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if self.table.borrow().is_some() {
			return;
		}
		let edit = Edit::Lists {
			pane: self.pane,
			edit: ListsEdit::ShowTable(true),
		};
		let label = "Switch to Table";
		let win = self.root.root().and_downcast::<gtk::Window>();
		match win.filter(|_| functions(&tab, self.pane).is_empty()) {
			Some(win) => {
				let weak = tab.downgrade();
				glib::spawn_future_local(async move {
					dialogs::ask(&win, "Table", NO_FUNCTIONS, &["OK"], 0).await;
					if let Some(tab) = weak.upgrade() {
						tab.transaction(label, vec![edit], None, false);
					}
				});
			}
			None => {
				tab.transaction(label, vec![edit], None, false);
			}
		}
	}

	/// The function table, when the page shows it.
	pub fn table(&self) -> Option<TableView> {
		self.table.borrow().clone()
	}

	/// The menu of the page as it is: the cells', or its table's.
	pub fn items(&self) -> &'static [crate::model::calcmenu::Item] {
		match self.table() {
			Some(t) if t.table().linked => model::SPLIT_TABLE_MENU,
			Some(_) => model::TABLE_MENU,
			None => model::MENU,
		}
	}

	/// Show the page's function table instead of its cells.
	fn show_table(&self, tab: &DocTab, t: FunctionTable) {
		let table = TableView::new(tab, self.pane, t);
		let mut child = self.root.first_child();
		while let Some(c) = child {
			c.set_visible(false);
			child = c.next_sibling();
		}
		self.root.prepend(&table.root);
		*self.table.borrow_mut() = Some(table);
		self.menu_changed();
	}

	/// Actions ▸ Go To (Ctrl+G): the cell box of the entry line takes a reference; Enter goes there.
	pub fn go_to(&self) {
		self.cell_ref.set_editable(true);
		self.cell_ref.set_can_focus(true);
		self.cell_ref.grab_focus();
		self.cell_ref.select_region(0, -1);
	}

	fn connect_go_to(&self) {
		let weak = self.weak();
		self.cell_ref.connect_activate(move |_| {
			if let Some(v) = weak.upgrade() {
				ListsView(v).end_go_to(true);
			}
		});
		let keys = gtk::EventControllerKey::new();
		let weak = self.weak();
		keys.connect_key_pressed(move |_, key, _, _| match (key, weak.upgrade()) {
			(gdk::Key::Escape, Some(v)) => {
				ListsView(v).end_go_to(false);
				glib::Propagation::Stop
			}
			_ => glib::Propagation::Proceed,
		});
		self.cell_ref.add_controller(keys);
		let focus = gtk::EventControllerFocus::new();
		let weak = self.weak();
		focus.connect_leave(move |_| {
			if let Some(v) = weak.upgrade().map(ListsView).filter(|v| v.cell_ref.is_editable()) {
				v.end_go_to(false);
			}
		});
		self.cell_ref.add_controller(focus);
	}

	fn end_go_to(&self, go: bool) {
		if !self.cell_ref.is_editable() {
			return;
		}
		let text = self.cell_ref.text().to_string();
		self.cell_ref.set_editable(false);
		self.cell_ref.set_can_focus(false);
		self.grid.grab_focus();
		if !go {
			self.redraw();
			return;
		}
		match model::parse_ref(&text) {
			Some(p) => self.select(Selection::at(p)),
			None => {
				self.redraw();
				if let Some(win) = self.root.root().and_downcast::<gtk::Window>() {
					glib::spawn_future_local(async move {
						dialogs::ask(&win, "Go To", "Invalid reference. Please try again.", &["OK"], 0).await;
					});
				}
			}
		}
	}

	/// Actions ▸ Recalculate (Ctrl+R): every formula of the page again, cells after the cells they read, then the
	/// column formulas.
	pub fn recalculate(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let sheet = self.sheet.borrow().clone();
		let jobs = model::all_formulas(&sheet);
		self.run(&tab, sheet, jobs, Vec::new());
	}

	/// Data ▸ Generate Sequence: TI's Sequence dialog, then the column formula `seqgen(…)` it writes.
	fn sequence(&self) {
		let Some(column) = self.sel.get().cursor.column() else {
			return;
		};
		let Some(win) = self.root.root().and_downcast::<gtk::Window>() else {
			return;
		};
		let fields = [
			("Formula: u(n)=", ""),
			("Initial Terms:", ""),
			("n0:", "1"),
			("nMax:", "255"),
			("nStep:", "1"),
			("Ceiling Value:", ""),
		]
		.map(|(label, text)| (label, super::wizards::entry(text)));
		let row = |(label, e): &(&str, gtk::Entry)| ((*label).to_owned(), super::wizards::Input::Plain(e.clone()));
		let rows = fields.iter().map(row).collect();
		let check = move |v: &[String]| {
			let wrong = |(i, title, text): (usize, _, &str)| {
				// The keyboard is there after the message **[TI]**.
				fields[i].1.grab_focus();
				(title, text.to_owned())
			};
			model::seqgen(v).map(|_| ()).map_err(wrong)
		};
		let weak = self.weak();
		glib::spawn_future_local(async move {
			let v = super::wizards::form(&win, "Sequence", rows, check).await;
			let formula = v.and_then(|v| model::seqgen(&v).ok());
			if let (Some(view), Some(formula)) = (weak.upgrade().map(ListsView), formula) {
				view.store_cells(Vec::new(), vec![(column, Some(formula))]);
			}
		});
	}

	/// Data ▸ Fill: the first cell of the selected range copied into the rest of it, its relative references moved
	/// along.
	// shortcut: the range is selected first; TI also lets the arrows pick it after Fill.
	fn fill(&self) {
		let (c0, c1, r0, r1) = self.sel.get().rect();
		let (Ok(first), Ok(last)) = (u32::try_from(r0), u32::try_from(r1)) else {
			return;
		};
		let source = match model::cell(&self.sheet.borrow(), c0.max(0) as usize, first) {
			Some(c) if first >= 1 && (c0 != c1 || r0 != r1) => c.formula.clone(),
			_ => return,
		};
		let (c0, c1) = (c0.max(0) as usize, c1.max(0) as usize);
		let mut entries = Vec::new();
		for c in c0..=c1 {
			for r in first..=last {
				if (c, r) == (c0, first) {
					continue;
				}
				let text = if source.starts_with('=') {
					let (dc, dr) = (c - c0, r - first);
					model::move_refs(&source, |rc, rr, ac, ar| {
						(if ac { rc } else { rc + dc }, if ar { rr } else { rr + dr })
					})
				} else {
					source.clone()
				};
				entries.push((c, r, text));
			}
		}
		self.store_cells(entries, Vec::new());
	}

	/// Actions ▸ Sort: TI's dialog (Range, Sort By, Sort) over the selected columns or cells, else the cursor's
	/// column; the rows move along with the column sorted by. Formulas in the range keep only their values, after
	/// TI's question.
	// shortcut: TI's More button (a second key, `Then:`) is left out.
	fn sort(&self) {
		let s = self.sel.get();
		let Some(win) = self.root.root().and_downcast::<gtk::Window>() else {
			return;
		};
		let sheet = self.sheet.borrow().clone();
		let (c0, c1, r0, r1) = s.rect();
		let whole = s.columns() || r0 < 1 || (c0 == c1 && r0 == r1);
		let (c0, c1) = (c0.max(0) as usize, c1.max(0) as usize);
		let last = sheet
			.columns
			.get(c0..=c1)
			.into_iter()
			.flatten()
			.flat_map(|c| c.cells.iter().map(|x| x.row))
			.max();
		let rows = match (whole, last) {
			(true, Some(last)) => 1..=last,
			(false, _) => r0 as u32..=r1 as u32,
			(true, None) => return,
		};
		let l = |c: usize| model::letter(c).to_lowercase();
		// shortcut: the Range text for several columns or cells is inferred; TI was seen with one column only.
		let range = match (whole, c0 == c1) {
			(true, true) => format!("{}[]", l(c0)),
			(true, false) => format!("{}[]:{}[]", l(c0), l(c1)),
			(false, _) => format!("{}{}:{}{}", l(c0), rows.start(), l(c1), rows.end()),
		};
		let cursor = (s.cursor.col.max(0) as usize).clamp(c0, c1);
		let text = gtk::Label::builder().label(range).xalign(0.0).build();
		let pick =
			|labels: Vec<String>, at: usize, values: Vec<i32>| Input::Pick(super::wizards::choice(labels, at), values);
		let fields = vec![
			("Range:".to_owned(), Input::Shown(text)),
			(
				"Sort By:".to_owned(),
				pick(
					(c0..=c1).map(l).collect(),
					cursor - c0,
					(c0..=c1).map(|c| c as i32).collect(),
				),
			),
			(
				"Sort:".to_owned(),
				pick(vec!["Ascending".into(), "Descending".into()], 0, vec![0, 1]),
			),
		];
		let weak = self.weak();
		glib::spawn_future_local(async move {
			let Some(v) = super::wizards::form(&win, "Sort", fields, |_| Ok(())).await else {
				return;
			};
			let key = v[1].parse().unwrap_or(c0);
			// Values can have come while the dialog was open, or still come.
			let Some(view) = weak.upgrade().map(ListsView) else {
				return;
			};
			view.settle();
			let sheet = view.sheet();
			let (entries, formulas, overwrites) = model::sort(&sheet, c0..=c1, rows, key, v[2] == "1");
			if overwrites && !dialogs::proceed(&win, "Sort", SORT_OVERWRITES).await {
				return;
			}
			if let Some(view) = weak.upgrade().map(ListsView) {
				view.store_cells(entries, formulas.into_iter().map(|c| (c, None)).collect());
			}
		});
	}

	/// Data ▸ Quick Graph: the selected column's list, or the first two's, plotted in a Data & Statistics pane that
	/// splits the page. The left column must be named, and a second one too.
	// shortcut: a page that already has two applications gets nothing; TI's behaviour there is not observed.
	fn quick_graph(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let (c0, c1, _, _) = self.sel.get().rect();
		let c0 = c0.max(0) as usize;
		let names: Vec<Option<String>> = {
			let sheet = self.sheet.borrow();
			(c0..=(c1.max(0) as usize).min(c0 + 1))
				.map(|c| sheet.columns.get(c).and_then(|x| x.name.clone()))
				.collect()
		};
		match &names[..] {
			[Some(x)] => _ = super::datastats::quick_graph(&tab, x, None),
			[Some(x), Some(y)] => _ = super::datastats::quick_graph(&tab, x, Some(y)),
			_ => {
				if let Some(win) = self.root.root().and_downcast::<gtk::Window>() {
					glib::spawn_future_local(async move {
						dialogs::ask(&win, "Quick Graph", UNNAMED, &["OK"], 0).await;
					});
				}
			}
		}
	}

	/// Statistics ▸ …: the Calculator's dialog `id`. A command (One-Variable Statistics, an interval, a test) asks
	/// TI's `1st Result Column:` too, then writes its labels into that column and its results, as TI's column formula,
	/// into the next; a distribution goes into the cursor's cell or column formula.
	fn statistics(&self, id: &str) {
		let (Some(d), Some(tab)) = (
			crate::model::wizards::DIALOGS.iter().find(|d| d.id == id),
			self.tab.upgrade(),
		) else {
			return;
		};
		let Some(win) = self.root.root().and_downcast::<gtk::Window>() else {
			return;
		};
		let vars = super::wizards::Vars::of(&tab, self.pane.problem);
		let defined: Vec<String> = {
			let doc = tab.doc.borrow();
			let vars = doc
				.problem(self.pane.problem)
				.map(|p| p.variables())
				.unwrap_or_default();
			vars.into_iter().map(|v| v.name).collect()
		};
		let s = self.sel.get();
		let p = s.cursor;
		let col = p.col.max(0) as usize;
		// The list fields start on the selected columns, by letter even when named; the output right of them, in A
		// past Z [TI].
		let (c0, c1) = if s.rows() {
			(col, col)
		} else {
			let (c0, c1, _, _) = s.rect();
			(c0.max(0) as usize, c1.max(0) as usize)
		};
		let l = |c: usize| format!("{}[]", model::letter(c % nspire_doc::apps::COLUMNS).to_lowercase());
		let columns: Vec<String> = (c0..=c1).map(l).collect();
		let next = l(c1 + 1);
		let weak = self.weak();
		glib::spawn_future_local(async move {
			if !d.command.ends_with(' ') {
				// TI's form shows Draw on the formula cell too; what it stores there is not known.
				let draw = model::draw_label(d.id).filter(|_| p.row >= 1);
				let asked = match draw {
					Some(label) => super::wizards::ask_draw(&win, d, &vars, label).await,
					None => super::wizards::ask(&win, d, &vars).await.map(|c| (c, false)),
				};
				let (Some((command, draw)), Some(view)) = (asked, weak.upgrade().map(ListsView)) else {
					return;
				};
				let text = model::distribution_formula(&command);
				match p.row {
					FORMULA_ROW => view.store_cells(Vec::new(), vec![(col, Some(text))]),
					r if r >= 1 && draw => {
						let test = model::drawn_cell(d.id, &command, col, r as u32);
						view.store_with(vec![(col, r as u32, text)], Vec::new(), test);
					}
					r if r >= 1 && model::lists_form(d.id) => view.store_cells(vec![(col, r as u32, text)], Vec::new()),
					// The Calculator's form: the command waits in the cell editor for Enter (TI run 7).
					r if r >= 1 => {
						view.select(Selection::at(p));
						view.begin_edit(Some(text));
					}
					_ => {}
				}
				return;
			}
			let draw = model::draw_label(d.id);
			let asked = super::wizards::ask_lists(&win, d, &vars, &columns, &next, draw).await;
			let Some((command, result, draw)) = asked else {
				return;
			};
			let Some(view) = weak.upgrade().map(ListsView) else {
				return;
			};
			let sheet = view.sheet.borrow().clone();
			let Some((r, formulas)) = model::stat_output(&sheet, d, &command, &result, &defined) else {
				dialogs::ask(&win, INVALID_OUTPUT.0, INVALID_OUTPUT.1, &["OK"], 0).await;
				return;
			};
			let mut used = sheet.columns.iter().skip(r).take(1 + formulas.len());
			if used.any(|c| !c.cells.is_empty() || c.formula.is_some())
				&& !dialogs::proceed(&win, DATA_LOSS.0, DATA_LOSS.1).await
			{
				return;
			}
			let test = model::test_arguments(&command)
				.filter(|_| draw)
				.map(|(function, args)| model::DrawnTest {
					id: d.id,
					column: r + 1,
					row: 0,
					function,
					args,
				});
			view.write_results(r, formulas, test);
		});
	}

	/// A statistics dialog's output: column `r` loses its formula and gets the labels ([`model::Job::Results`]), those
	/// after it get `formulas` and their values, with a drawn page for `test`.
	fn write_results(&self, r: usize, formulas: Vec<String>, test: Option<model::DrawnTest>) {
		let Some(tab) = self.tab.upgrade() else { return };
		let mut sheet = self.sheet.borrow().clone();
		let (mut edits, mut jobs) = (Vec::new(), Vec::new());
		for (column, formula) in (r..).zip([None].into_iter().chain(formulas.into_iter().map(Some))) {
			if let Some(col) = sheet.columns.get_mut(column) {
				col.formula.clone_from(&formula);
			}
			jobs.extend(formula.clone().map(|f| match column - r {
				1 => model::Job::Results(column, f),
				_ => model::Job::Column(column, f),
			}));
			edits.push(ListsEdit::SetColumnFormula { column, formula });
		}
		let mut run = model::Run::new(&sheet, jobs, edits);
		run.test = test;
		self.run_job(&tab, sheet, run);
	}

	/// Delete: empties every cell of the selection, as one step.
	pub fn clear_selection(&self) {
		let sel = self.sel.get();
		let (c0, c1, r0, r1) = sel.rect();
		let sheet = self.sheet.borrow().clone();
		let (mut cells, mut formulas) = (Vec::new(), Vec::new());
		for (c, col) in sheet.columns.iter().enumerate() {
			if !(c0..=c1).contains(&(c as i32)) {
				continue;
			}
			for cell in &col.cells {
				if (r0..=r1).contains(&i32::try_from(cell.row).unwrap_or(i32::MAX)) {
					cells.push((c, cell.row, String::new()));
				}
			}
			if r0 <= FORMULA_ROW && FORMULA_ROW <= r1 && col.formula.is_some() && !sel.columns() {
				formulas.push((c, None));
			}
		}
		// The formulas that read the cleared cells compute again.
		self.store_cells(cells, formulas);
	}

	// ----- rows and columns -----

	/// Insert a row (whole rows selected) or a column (whole columns selected) before the selection, else a cell.
	/// Insert at the selection where the main menu's item for it (Insert Column, Row or Cell) is active.
	pub fn insert(&self) {
		let s = self.sel.get();
		if self.may_insert(s) {
			self.insert_as(s);
		}
	}

	fn may_insert(&self, s: Selection) -> bool {
		let action = if s.columns() {
			model::action("insert-column")
		} else if s.rows() {
			model::action("insert-row")
		} else {
			model::action("insert-cell")
		};
		model::enabled(action, &s, self.editing.get().is_some(), &self.sheet.borrow())
	}

	/// Before cells move: a run under way stores its values by column and row.
	fn settle(&self) {
		if let Some(tab) = self.tab.upgrade() {
			super::sheetstore::settle_cells(&tab);
		}
	}

	/// Insert as if `s` were selected: a row, a column or a cell.
	fn insert_as(&self, s: Selection) {
		self.settle();
		let (c0, _, r0, _) = s.rect();
		let sheet = self.sheet.borrow().clone();
		let formulas;
		let mut voids = Vec::new();
		// TI asks before data leaves column Z or row 2500.
		let (edit, lost) = if s.columns() {
			// A page with fewer than 26 columns (another tool's) loses nothing.
			let z = sheet.columns.get(nspire_doc::apps::COLUMNS - 1);
			let lost = z.is_some_and(|z| z.name.is_some() || z.formula.is_some() || !z.cells.is_empty());
			let at = c0.max(0) as usize;
			formulas = model::moved_columns(&sheet, at, 1);
			(ListsEdit::InsertColumn { at }, lost.then_some(TOO_MANY_COLUMNS))
		} else {
			let Some(at) = u32::try_from(r0).ok().filter(|&r| r >= 1) else {
				return;
			};
			let column = (!s.rows()).then_some(c0.max(0) as usize);
			let moved = |cols| model::moved_formulas(&sheet, cols, at, 1);
			formulas = column.map_or_else(|| moved(0..=nspire_doc::apps::COLUMNS - 1), |c| moved(c..=c));
			let targets = || {
				sheet
					.columns
					.iter()
					.enumerate()
					.filter(move |(i, _)| column.is_none_or(|k| k == *i))
			};
			let lost = targets().any(|(_, c)| c.cell(nspire_doc::apps::MAX_ROWS).is_some());
			// TI gives a named or formula column a void cell in the new row inside its list.
			voids = targets()
				.filter(|(_, c)| (c.name.is_some() || c.formula.is_some()) && c.cells.iter().any(|x| x.row >= at))
				.map(|(column, _)| ListsEdit::SetCell {
					column,
					cell: nspire_doc::apps::Cell {
						row: at,
						formula: "_".into(),
						data: "_".into(),
					},
				})
				.collect();
			(
				ListsEdit::InsertRows { column, at, count: 1 },
				lost.then_some(TOO_MANY_ROWS),
			)
		};
		let edits: Vec<ListsEdit> = std::iter::once(edit).chain(voids).chain(formulas).collect();
		let Some((title, message)) = lost else {
			self.apply_all("Insert", edits);
			return;
		};
		let Some(win) = self.root.root().and_downcast::<gtk::Window>() else {
			return;
		};
		let weak = self.weak();
		glib::spawn_future_local(async move {
			let yes = dialogs::proceed(&win, title, message).await;
			if let (true, Some(v)) = (yes, weak.upgrade().map(ListsView)) {
				v.apply_all("Insert", edits);
			}
		});
	}

	/// Delete the selected rows, columns or cells (the cells below move up).
	pub fn delete(&self) {
		self.settle();
		let s = self.sel.get();
		let (c0, c1, r0, r1) = s.rect();
		let edits: Vec<ListsEdit> = if s.columns() {
			let mut edits: Vec<ListsEdit> = (c0..=c1)
				.rev()
				.map(|c| ListsEdit::DeleteColumn { at: c as usize })
				.collect();
			let (from, count) = (c1 as usize + 1, (c1 - c0 + 1) as isize);
			edits.extend(model::moved_columns(&self.sheet.borrow(), from, -count));
			edits
		} else {
			let Some(at) = u32::try_from(r0).ok().filter(|&r| r >= 1) else {
				return;
			};
			let count = u32::try_from(r1 - r0 + 1).unwrap_or(1);
			let (cols, mut edits) = if s.rows() {
				let all = ListsEdit::DeleteRows {
					column: None,
					at,
					count,
				};
				(0..=nspire_doc::apps::COLUMNS - 1, vec![all])
			} else {
				let cols = c0.max(0) as usize..=c1.max(0) as usize;
				let one = |c| ListsEdit::DeleteRows {
					column: Some(c),
					at,
					count,
				};
				(cols.clone(), cols.map(one).collect())
			};
			let sheet = self.sheet.borrow();
			edits.extend(model::moved_formulas(&sheet, cols, at + count, -(count as i32)));
			edits
		};
		self.apply_all("Delete", edits);
		let mut s = s;
		s.anchor = s.cursor;
		self.select(s);
	}

	fn menu_at_cursor(&self) {
		let (m, p) = (self.metrics(), self.sel.get().cursor);
		let x = self.col_x(&m, p.col.max(0) as usize).map_or(m.head, |(x, _)| x);
		self.context_menu(x, self.row_y(&m, p.row) + m.row);
	}

	/// The right-click menu of the selection, at a point of the page.
	fn context_menu(&self, x: f64, y: f64) {
		let s = self.sel.get();
		let menu = super::editor::action_menu(&model::context(&s), &|c| model::action(c).into());
		// GMenu crashes on a section it does not have.
		let section = if s.cursor.row >= 1 { 2 } else { 1 };
		if !s.columns() && !s.rows() && section < menu.n_items() {
			let section = menu.item_link(section, gio::MENU_LINK_SECTION);
			if let Some(m) = section.and_downcast::<gio::Menu>() {
				m.prepend_submenu(Some("Variables"), &self.variables_menu());
			}
		}
		super::functable::popup(&self.overlay, &menu, x, y);
	}

	/// The Variables menu (the toolbar's button) at the selected cell.
	pub fn show_variables(&self) {
		let (m, p) = (self.metrics(), self.sel.get().cursor);
		let x = self.col_x(&m, p.col.max(0) as usize).map_or(m.head, |(x, _)| x);
		super::functable::popup(&self.overlay, &self.variables_menu(), x, self.row_y(&m, p.row) + m.row);
	}

	/// The problem's variables; one types its name into the cell. TI's Link To stands in front: the head of a column
	/// takes a list's name, a cell a number's, and shows and changes that variable until Unlink.
	pub fn variables_menu(&self) -> gio::Menu {
		let menu = gio::Menu::new();
		let p = self.sel.get().cursor;
		let vars = self.tab.upgrade().map(|tab| {
			let doc = tab.doc.borrow();
			doc.problem(self.pane.problem)
				.map(|p| p.variables())
				.unwrap_or_default()
		});
		let mut vars: Vec<_> = vars
			.unwrap_or_default()
			.into_iter()
			.filter(|v| !v.is_hidden())
			.collect();
		vars.sort_by_key(|v| v.name.to_lowercase());
		let add = |menu: &gio::Menu, label: &str, command: String| {
			let item = gio::MenuItem::new(Some(label), None);
			let action = format!("win.{}", model::action(&command));
			item.set_action_and_target_value(Some(&action), Some(&command.to_variant()));
			menu.append_item(&item);
		};
		if let Some(column) = p.column().filter(|_| matches!(p.row, NAME_ROW | FORMULA_ROW)) {
			let sheet = self.sheet.borrow();
			let column = sheet.columns.get(column);
			let head = gio::Menu::new();
			let link = gio::Menu::new();
			// The values of a filled column would go over those of the list.
			if column.is_none_or(|c| c.cells.is_empty() && c.formula.is_none()) {
				for v in vars.iter().filter(|v| v.kind == nspire_doc::sym::VarKind::List) {
					add(&link, &v.name, format!("link:{}", v.name));
				}
			}
			if link.n_items() == 0 {
				head.append(Some("Link To"), Some("win.unavailable"));
			} else {
				head.append_submenu(Some("Link To"), &link);
			}
			if column.is_some_and(|c| c.name.is_some()) {
				add(&head, "Unlink", "unlink".to_owned());
			} else {
				head.append(Some("Unlink"), Some("win.unavailable"));
			}
			if p.row == NAME_ROW {
				return head;
			}
			menu.append_section(None, &head);
		}
		if p.data_row().is_some() {
			let head = gio::Menu::new();
			let linked = self.linked(p).is_some();
			let number = p.column().zip(p.data_row()).is_some_and(|(c, r)| {
				let sheet = self.sheet.borrow();
				let cell = sheet.columns.get(c).and_then(|c| c.cell(r));
				cell.is_some_and(|c| model::is_number(&c.data))
			});
			let item = |label: &str, command: &str, on: bool| match on {
				true => add(&head, label, command.to_owned()),
				false => head.append(Some(label), Some("win.unavailable")),
			};
			item("Store Var...", "store-var", !linked && number);
			item("Unlink", "unlink", linked);
			let link = gio::Menu::new();
			for v in vars.iter().filter(|v| v.kind == nspire_doc::sym::VarKind::Number) {
				add(&link, &v.name, format!("link:{}", v.name));
			}
			if link.n_items() == 0 {
				head.append(Some("Link To"), Some("win.unavailable"));
			} else {
				head.append_submenu(Some("Link To"), &link);
			}
			menu.append_section(None, &head);
		}
		let names: Vec<String> = vars.into_iter().map(|v| v.name).collect();
		let list = gio::Menu::new();
		for n in &names {
			add(&list, n, format!("var:{n}{CARET}"));
		}
		menu.append_section(None, &list);
		if names.is_empty() {
			menu.append(Some("<none>"), Some("win.unavailable"));
		}
		menu
	}

	// ----- the document -----

	fn apply(&self, edit: ListsEdit) {
		self.apply_all("Edit Spreadsheet", vec![edit]);
	}

	fn apply_all(&self, label: &str, edits: Vec<ListsEdit>) {
		if let Some(tab) = self.tab.upgrade() {
			commit(&tab, self.pane, Some(self), label, edits, Vec::new(), Vec::new());
		}
	}

	/// Read the page again from the document.
	pub(super) fn reload(&self, tab: &DocTab) {
		if let Ok(App::Lists(mut s)) = tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			super::sheetstore::add_waiting(tab, self.pane, &mut s);
			*self.sheet.borrow_mut() = s;
		}
		self.menu_changed();
		self.redraw();
	}

	/// Let the window grey its menu items for the new selection, edit state or contents, once the page is in place.
	pub(super) fn menu_changed(&self) {
		if self.menu_due.replace(true) {
			return;
		}
		let weak = self.weak();
		glib::idle_add_local_once(move || {
			let Some(v) = weak.upgrade().map(ListsView) else { return };
			v.menu_due.set(false);
			if let Some(w) = v.tab.upgrade().and_then(|t| t.window()) {
				w.update_actions();
			}
		});
	}

	/// The page as the view shows it.
	pub fn sheet(&self) -> Spreadsheet {
		self.sheet.borrow().clone()
	}

	/// Give the keyboard to the grid.
	pub fn focus(&self) {
		match self.table() {
			Some(t) => t.grid.grab_focus(),
			None => self.grid.grab_focus(),
		};
	}

	/// Store a cell still being edited.
	pub fn flush(&self) {
		if let Some(t) = self.table() {
			t.end_edit(true);
		}
		if !self.detached.get() && self.editing.get().is_some() {
			self.end_edit(true);
		}
	}

	/// Whether a cell of the page or of its table is open in the editor.
	pub(super) fn is_typing(&self) -> bool {
		self.editing.get().is_some() || self.table().is_some_and(|t| t.entry.is_mapped())
	}

	/// Whether the page is shown by another view now.
	pub(super) fn is_detached(&self) -> bool {
		self.detached.get()
	}

	/// The page is re-rendered: this view never stores again.
	pub fn detach(&self) {
		self.detached.set(true);
		if let Some(t) = self.table() {
			t.detach();
		}
	}
}

/// Apply `edits` to the page, and `variables` to the problem, as one step; `view`, when it still shows the page,
/// reads it back (the others render again from the change).
pub(super) fn commit(
	tab: &DocTab,
	pane: PaneId,
	view: Option<&ListsView>,
	label: &str,
	edits: Vec<ListsEdit>,
	variables: Vec<Edit>,
	after: Vec<Edit>,
) -> bool {
	if edits.is_empty() && variables.is_empty() && after.is_empty() {
		return false;
	}
	// One change of the page: each edit alone would copy the whole problem (65 ms on a full page).
	let edit = match edits.len() {
		0 => None,
		1 => edits.into_iter().next(),
		_ => Some(ListsEdit::Batch(edits)),
	};
	let mut edits: Vec<Edit> = edit.map(|edit| Edit::Lists { pane, edit }).into_iter().collect();
	edits.extend(variables);
	edits.extend(after);
	let stored = tab.store_sheet(label, edits, view.map(|_| pane));
	if let Some(v) = view {
		v.reload(tab);
	}
	stored
}

/// After another application changed the document (a list or variable stored in the Calculator): the formulas of each
/// Lists page that read a bound column it rewrote, or a variable it stored, compute again. Each page's results are a
/// step of their own.
pub fn follow(tab: &DocTab, changes: &[Change]) {
	let (mut stored, mut rewritten) = (Vec::new(), Vec::new());
	for c in changes {
		match c {
			Change::Pane(id) => rewritten.push(*id),
			Change::Variables { problem, names } => stored.extend(names.iter().map(|n| (*problem, n.clone()))),
			_ => {}
		}
	}
	let mut runs = Vec::new();
	{
		let doc = tab.doc.borrow();
		let mut problems: Vec<usize> = stored
			.iter()
			.map(|s| s.0)
			.chain(rewritten.iter().map(|p| p.problem))
			.collect();
		problems.sort_unstable();
		problems.dedup();
		let panes = problems.iter().filter_map(|&p| doc.problem(p).ok());
		for pane in panes.flat_map(|p| {
			p.pages()
				.flat_map(|page| page.panes().collect::<Vec<_>>())
				.collect::<Vec<_>>()
		}) {
			let (id, Ok(App::Lists(mut sheet))) = (pane.id(), pane.app()) else {
				continue;
			};
			super::sheetstore::add_waiting(tab, id, &mut sheet);
			let mut names: Vec<String> = stored
				.iter()
				.filter(|s| s.0 == id.problem)
				.map(|s| s.1.clone())
				.collect();
			// A rewritten page follows all its bound columns and linked cells.
			if rewritten.contains(&id) {
				names.extend(sheet.columns.iter().filter_map(|c| c.name.clone()));
				names.extend(sheet.columns.iter().flat_map(|c| c.linked.values().cloned()));
			}
			if !names.is_empty() {
				runs.push((id, sheet, names));
			}
		}
	}
	for (pane, sheet, names) in runs {
		let mut jobs = model::followers(&sheet, &names);
		jobs.extend(model::captures(&sheet, Some(&names)));
		if !jobs.is_empty() {
			let mut run = model::Run::new(&sheet, jobs, Vec::new());
			run.follows = tab.newest_step();
			spawn(tab, pane, Weak::new(), run);
		}
	}
}

/// Whether each action of [`model::ACTIONS`] is enabled, `view` being the Lists page of an editable document.
pub fn enabled(view: Option<ListsView>) -> impl Iterator<Item = (&'static str, bool)> {
	model::ACTIONS
		.map(|a| {
			let on = view.as_ref().is_some_and(|v| match v.table() {
				Some(t) => t.enabled(a),
				None => model::enabled(a, &v.sel.get(), v.editing.get().is_some(), &v.sheet.borrow()),
			});
			(a, on)
		})
		.into_iter()
}

/// The spreadsheets of `problem`.
fn sheets(tab: &DocTab, problem: usize) -> Vec<(PaneId, Spreadsheet)> {
	let doc = tab.doc.borrow();
	let Ok(p) = doc.problem(problem) else {
		return Vec::new();
	};
	p.pages()
		.flat_map(|page| page.panes().collect::<Vec<_>>())
		.filter_map(|pane| match pane.app() {
			Ok(App::Lists(sheet)) => Some((pane.id(), sheet)),
			_ => None,
		})
		.collect()
}

/// Every spreadsheet of the document again, after a setting that its values depend on. Random numbers stay.
pub fn calculate_again(tab: &DocTab) {
	use model::Job::{Cell, Column, Follow};
	let problems = 0..tab.doc.borrow().problem_count();
	for (pane, sheet) in problems.flat_map(|p| sheets(tab, p)) {
		let mut jobs = model::all_formulas(&sheet);
		jobs.retain(|j| !matches!(j, Cell(_, _, f) | Column(_, f) | Follow(_, f) if f.to_lowercase().contains("rand")));
		if !jobs.is_empty() {
			spawn(tab, pane, Weak::new(), model::Run::new(&sheet, jobs, Vec::new()));
		}
	}
}

/// Data Capture on every page of `problem`: with `None` (Ctrl+., TI's key) each Manual column records its variable's
/// value into its next row; else each Automatic column of a variable in `names`, which moves in the engine and is not
/// in the document yet (TI runs 6 and 12).
pub fn capture(tab: &DocTab, problem: usize, names: Option<&[String]>) {
	for (pane, sheet) in sheets(tab, problem) {
		let jobs = model::captures(&sheet, names);
		if !jobs.is_empty() {
			let mut run = model::Run::new(&sheet, jobs, Vec::new());
			run.live = names.is_some();
			spawn(tab, pane, Weak::new(), run);
		}
	}
}

/// The number of the problem's next `zzz_pN` variable.
pub(super) fn first_free(tab: &DocTab, problem: usize) -> u32 {
	let doc = tab.doc.borrow();
	model::first_free(&doc.problem(problem).map(|p| p.variables()).unwrap_or_default())
}

/// What Draw stores beside the cell at `column`, `row` (0: the column's formula): its link, the variables and a Data &
/// Statistics pane with the curve; and the page to show when the curve went on a new one.
pub(super) fn pane_edits(
	tab: &DocTab,
	pane: PaneId,
	column: usize,
	row: u32,
	d: model::Drawn,
) -> (Vec<Edit>, Option<PageId>) {
	let PaneId { problem, page, .. } = pane;
	let link = ListsEdit::SetLink {
		column,
		row,
		link: Some(d.link),
	};
	let mut edits = vec![Edit::Lists { pane, edit: link }];
	edits.extend(
		d.variables
			.into_iter()
			.map(|variable| Edit::SetVariable { problem, variable }),
	);
	let (curve, show) = super::datastats::curve_edits(tab, PageId { problem, page }, d.curve, d.window);
	edits.extend(curve);
	(edits, show)
}
