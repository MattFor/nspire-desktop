//! The applications of a page with several, sized as TI stores the page's layout (`h1 h2 w1 w2`, in 1/10000 of
//! the page), with dividers the mouse drags.

use std::cell::{Cell, RefCell};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use nspire_doc::Layout;

/// The gap between two panes, which is also the divider's grab zone (TI's gap is two handheld pixels).
const GAP: i32 = 6;
/// A dragged divider stays this far from the page's edges, in 1/10000.
// shortcut: TI's own limit is not observed; take it from TI once a drag to the edge is saved.
const EDGE: u32 = 1000;
const FULL: u32 = 10000;

/// A grid cell of `model::layout_cell`: column, row, width, height.
type GridCell = (i32, i32, i32, i32);

/// A divider: the one between the page's two rows or columns, or the one inside row or column `0` / `1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
	/// Between the two rows or columns.
	Main,
	/// Inside one row or column.
	Band(usize),
}

/// Layouts made of two columns (1, 5, 6); the others are rows.
fn by_columns(code: u32) -> bool {
	matches!(code, 1 | 5 | 6)
}

/// The rows or columns that hold two panes.
fn split_bands(code: u32) -> [bool; 2] {
	match code {
		3 | 6 => [false, true],
		4 | 5 => [true, false],
		7 => [true, true],
		_ => [false, false],
	}
}

/// The dividers of a layout. The four panes of clay 7 share one divider across both rows (TI 6.3: dragging the
/// top one moved both and saved it in `w1` and `w2`).
pub fn splits(code: u32) -> Vec<Split> {
	if !(1..=7).contains(&code) {
		return Vec::new();
	}
	let bands = split_bands(code);
	let shared = code == 7;
	std::iter::once(Split::Main)
		.chain((0..2).filter(|&b| bands[b] && !(shared && b == 1)).map(Split::Band))
		.collect()
}

/// Where divider `s` stands, in 1/10000 of the page's width (a vertical divider) or height.
pub fn value(l: &Layout, s: Split) -> u32 {
	match (s, by_columns(l.code)) {
		(Split::Main, true) | (Split::Band(0), false) => l.w1,
		(Split::Main, false) | (Split::Band(0), true) => l.h1,
		(Split::Band(_), true) => l.h2,
		(Split::Band(_), false) => l.w2,
	}
}

/// `l` with divider `s` moved to `v`, as TI 6.3 writes it: the main divider in both values of its kind, clay 7's
/// shared divider in `w1` and `w2`, and 9500 for a row or column without a divider of its own (ui-reference
/// 12.12).
pub fn with(mut l: Layout, s: Split, v: u32) -> Layout {
	const UNSPLIT: u32 = 9500;
	let v = v.clamp(EDGE, FULL - EDGE);
	let cols = by_columns(l.code);
	match (s, cols) {
		(Split::Main, true) => (l.w1, l.w2) = (v, v),
		(Split::Main, false) => (l.h1, l.h2) = (v, v),
		(Split::Band(_), false) if l.code == 7 => (l.w1, l.w2) = (v, v),
		(Split::Band(0), true) => l.h1 = v,
		(Split::Band(_), true) => l.h2 = v,
		(Split::Band(0), false) => l.w1 = v,
		(Split::Band(_), false) => l.w2 = v,
	}
	let bands = split_bands(l.code);
	for b in (0..2).filter(|&b| !bands[b]) {
		match (cols, b) {
			(true, 0) => l.h1 = UNSPLIT,
			(true, _) => l.h2 = UNSPLIT,
			(false, 0) => l.w1 = UNSPLIT,
			(false, _) => l.w2 = UNSPLIT,
		}
	}
	l
}

/// Whether divider `s` runs top to bottom.
fn vertical(code: u32, s: Split) -> bool {
	by_columns(code) == (s == Split::Main)
}

/// The rectangle of grid cell `(col, row, width, height)` (`model::layout_cell`) in 1/10000 of the page:
/// left, top, right, bottom. A layout without dividers splits the page evenly.
pub fn cell_rect(l: &Layout, cell: GridCell, grid: (i32, i32)) -> [u32; 4] {
	let (col, row, w, h) = cell;
	let even = |at: i32, of: i32| u32::try_from(at).unwrap_or(0) * FULL / u32::try_from(of.max(1)).unwrap_or(1);
	if splits(l.code).is_empty() || grid.0 > 2 || grid.1 > 2 {
		return [
			even(col, grid.0),
			even(row, grid.1),
			even(col + w, grid.0),
			even(row + h, grid.1),
		];
	}
	let cols = by_columns(l.code);
	// Across: the band (row or column) the cell is in; along: its place inside the band.
	let (band, at, span, whole) = if cols { (col, row, h, w) } else { (row, col, w, h) };
	let main = value(l, Split::Main);
	let band_range = match (whole, band) {
		(2, _) => [0, FULL],
		(_, 0) => [0, main],
		_ => [main, FULL],
	};
	let b = usize::try_from(band).unwrap_or(0).min(1);
	let inner = value(l, Split::Band(b));
	let along = match (span == 2 || !split_bands(l.code)[b], at) {
		(true, _) => [0, FULL],
		(_, 0) => [0, inner],
		_ => [inner, FULL],
	};
	if cols {
		[band_range[0], along[0], band_range[1], along[1]]
	} else {
		[along[0], band_range[0], along[1], band_range[1]]
	}
}

/// The span of divider `s`: `(position, from, to)` in 1/10000, along its own direction.
fn divider_line(l: &Layout, s: Split) -> (u32, u32, u32) {
	let main = value(l, Split::Main);
	match s {
		Split::Main => (main, 0, FULL),
		Split::Band(_) if l.code == 7 => (value(l, s), 0, FULL),
		Split::Band(0) => (value(l, s), 0, main),
		Split::Band(_) => (value(l, s), main, FULL),
	}
}

fn px(size: i32, v: u32) -> i32 {
	(i64::from(size) * i64::from(v) / i64::from(FULL)) as i32
}

mod imp {
	use super::*;

	type Moved = Box<dyn Fn(Layout)>;

	#[derive(Default)]
	pub struct Panes {
		pub layout: Cell<Option<Layout>>,
		pub cells: RefCell<Vec<(gtk::Widget, GridCell)>>,
		pub dividers: RefCell<Vec<(gtk::Widget, Split)>>,
		pub on_moved: RefCell<Option<Moved>>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for Panes {
		const NAME: &'static str = "NspirePanes";
		type Type = super::Panes;
		type ParentType = gtk::Widget;
	}

	impl ObjectImpl for Panes {
		fn dispose(&self) {
			for (w, _) in self.cells.take() {
				w.unparent();
			}
			for (w, _) in self.dividers.take() {
				w.unparent();
			}
		}
	}

	impl Panes {
		pub fn layout(&self) -> Layout {
			self.layout.get().unwrap_or(Layout::SINGLE)
		}

		pub fn grid(&self) -> (i32, i32) {
			let cells = self.cells.borrow();
			let cols = cells.iter().map(|(_, c)| c.0 + c.2).max().unwrap_or(1);
			let rows = cells.iter().map(|(_, c)| c.1 + c.3).max().unwrap_or(1);
			(cols, rows)
		}
	}

	impl WidgetImpl for Panes {
		fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
			// What an even split needs, whatever the dividers: a drag never resizes (and rescales) the page, and a
			// pane narrower than its content clips it.
			let grid = self.grid();
			let horizontal = orientation == gtk::Orientation::Horizontal;
			let (mut min, mut nat) = (0, 0);
			for (w, cell) in self.cells.borrow().iter() {
				let (cells, span) = if horizontal { (grid.0, cell.2) } else { (grid.1, cell.3) };
				let (m, n, _, _) = w.first_child().map_or((0, 0, -1, -1), |c| c.measure(orientation, -1));
				let need = |v: i32| (v + GAP) * cells / span.max(1);
				min = min.max(need(m));
				nat = nat.max(need(n));
			}
			(min, nat.max(min), -1, -1)
		}

		fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
			let (l, grid) = (self.layout(), self.grid());
			let half = GAP / 2;
			for (w, cell) in self.cells.borrow().iter() {
				let r = cell_rect(&l, *cell, grid);
				let x0 = px(width, r[0]) + if r[0] > 0 { GAP - half } else { 0 };
				let y0 = px(height, r[1]) + if r[1] > 0 { GAP - half } else { 0 };
				let x1 = px(width, r[2]) - if r[2] < FULL { half } else { 0 };
				let y1 = px(height, r[3]) - if r[3] < FULL { half } else { 0 };
				w.size_allocate(&gtk::Allocation::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0)), -1);
			}
			for (d, s) in self.dividers.borrow().iter() {
				let (at, from, to) = divider_line(&l, *s);
				let rect = if vertical(l.code, *s) {
					let (y0, y1) = (px(height, from), px(height, to));
					gtk::Allocation::new(px(width, at) - half, y0, GAP, y1 - y0)
				} else {
					let (x0, x1) = (px(width, from), px(width, to));
					gtk::Allocation::new(x0, px(height, at) - half, x1 - x0, GAP)
				};
				d.size_allocate(&rect, -1);
			}
		}
	}
}

glib::wrapper! {
	/// The panes of one page.
	pub struct Panes(ObjectSubclass<imp::Panes>)
		@extends gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Panes {
	/// Panes for `layout`; `movable` gives them dividers the mouse drags.
	pub fn new(layout: Layout, movable: bool) -> Panes {
		let p: Panes = glib::Object::new();
		p.set_hexpand(true);
		p.set_vexpand(true);
		p.imp().layout.set(Some(layout));
		if movable {
			for s in splits(layout.code) {
				p.add_divider(s);
			}
		}
		p
	}

	/// Put `child` in grid cell `(col, row, width, height)` of `model::layout_cell`.
	pub fn attach(&self, child: &impl IsA<gtk::Widget>, cell: GridCell) {
		// Dividers stay last, so they are on top and take the pointer first.
		let before = self.imp().dividers.borrow().first().map(|(d, _)| d.clone());
		let clip: Clip = glib::Object::new();
		child.set_parent(&clip);
		clip.insert_before(self, before.as_ref());
		self.imp().cells.borrow_mut().push((clip.upcast(), cell));
		self.queue_resize();
	}

	/// Call `f` with the page's new layout when a drag of a divider ends.
	pub fn connect_moved(&self, f: impl Fn(Layout) + 'static) {
		*self.imp().on_moved.borrow_mut() = Some(Box::new(f));
	}

	/// The layout the panes show.
	pub fn layout(&self) -> Layout {
		self.imp().layout()
	}

	fn add_divider(&self, s: Split) {
		let code = self.layout().code;
		let d = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		d.set_widget_name("divider");
		d.set_cursor_from_name(Some(if vertical(code, s) { "col-resize" } else { "row-resize" }));
		let drag = gtk::GestureDrag::new();
		let across = vertical(code, s);
		// The pointer in the panes' coordinates: the divider itself moves with the drag.
		let at = move |g: &gtk::GestureDrag, p: &Panes, x: f64, y: f64| {
			g.widget()
				.and_then(|d| d.compute_point(p, &gtk::graphene::Point::new(x as f32, y as f32)))
				.map_or(0.0, |pt| f64::from(if across { pt.x() } else { pt.y() }))
		};
		let start = std::rc::Rc::new(Cell::new((0, 0.0)));
		let (weak, from) = (self.downgrade(), start.clone());
		drag.connect_drag_begin(move |g, x, y| {
			if let Some(p) = weak.upgrade() {
				from.set((value(&p.layout(), s), at(g, &p, x, y)));
			}
		});
		let (weak, from) = (self.downgrade(), start);
		drag.connect_drag_update(move |g, dx, dy| {
			let (Some(p), Some((x, y))) = (weak.upgrade(), g.start_point()) else {
				return;
			};
			let size = if across { p.width() } else { p.height() };
			let (v0, origin) = from.get();
			let offset = at(g, &p, x + dx, y + dy) - origin;
			let v = f64::from(v0) + offset * f64::from(FULL) / f64::from(size.max(1));
			let l = with(p.layout(), s, v.round().clamp(0.0, f64::from(FULL)) as u32);
			if l != p.layout() {
				p.imp().layout.set(Some(l));
				p.queue_resize();
			}
		});
		let weak = self.downgrade();
		drag.connect_drag_end(move |g, _, _| {
			// Without a start the page was drawn again below the pointer.
			if g.start_point().is_some()
				&& let Some(p) = weak.upgrade()
				&& let Some(f) = p.imp().on_moved.borrow().as_ref()
			{
				f(p.layout());
			}
		});
		d.add_controller(drag);
		d.set_parent(self);
		self.imp().dividers.borrow_mut().push((d.upcast(), s));
	}
}

mod clip {
	use super::*;

	#[derive(Default)]
	pub struct Clip;

	#[glib::object_subclass]
	impl ObjectSubclass for Clip {
		const NAME: &'static str = "NspirePaneClip";
		type Type = super::Clip;
		type ParentType = gtk::Widget;
	}

	impl ObjectImpl for Clip {
		fn constructed(&self) {
			self.parent_constructed();
			self.obj().set_overflow(gtk::Overflow::Hidden);
		}

		fn dispose(&self) {
			if let Some(c) = self.obj().first_child() {
				c.unparent();
			}
		}
	}

	impl WidgetImpl for Clip {
		fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
			let nat = self
				.obj()
				.first_child()
				.map_or(0, |c| c.measure(orientation, for_size).1);
			(0, nat, -1, -1)
		}

		fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
			if let Some(c) = self.obj().first_child() {
				let w = width.max(c.measure(gtk::Orientation::Horizontal, -1).0);
				let h = height.max(c.measure(gtk::Orientation::Vertical, w).0);
				c.allocate(w, h, -1, None);
			}
		}
	}
}

glib::wrapper! {
	/// One pane: lets it be narrower than its content, which it clips.
	pub struct Clip(ObjectSubclass<clip::Clip>)
		@extends gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::model::doc::layout_cell;

	fn rects(l: Layout, n: usize) -> Vec<[u32; 4]> {
		let cells: Vec<_> = (0..n).map(|i| layout_cell(l.code, n, i)).collect();
		let grid = (
			cells.iter().map(|c| c.0 + c.2).max().unwrap_or(1),
			cells.iter().map(|c| c.1 + c.3).max().unwrap_or(1),
		);
		cells.into_iter().map(|c| cell_rect(&l, c, grid)).collect()
	}

	#[test]
	fn default_layouts_split_evenly() {
		assert_eq!(
			rects(Layout::LEFT_RIGHT, 2),
			[[0, 0, 5000, 10000], [5000, 0, 10000, 10000]]
		);
		assert_eq!(
			rects(Layout::TOP_BOTTOM, 2),
			[[0, 0, 10000, 5000], [0, 5000, 10000, 10000]]
		);
		// clay 3: the wide top pane, then bottom right and bottom left (TI's order).
		assert_eq!(
			rects(Layout::WIDE_TOP, 3),
			[[0, 0, 10000, 5000], [5000, 5000, 10000, 10000], [0, 5000, 5000, 10000]]
		);
		assert_eq!(
			rects(Layout::TALL_LEFT, 3),
			[[0, 0, 5000, 10000], [5000, 0, 10000, 5000], [5000, 5000, 10000, 10000]]
		);
		assert_eq!(rects(Layout::FOUR, 4)[2], [5000, 5000, 10000, 10000]);
	}

	#[test]
	fn dragged_dividers() {
		// TI 6.3's saved drags (ui-reference 12.12), as h1 h2 w1 w2.
		let hw = |l: Layout| (l.h1, l.h2, l.w1, l.w2);
		let l = with(Layout::LEFT_RIGHT, Split::Main, 3531);
		assert_eq!(hw(l), (9500, 9500, 3531, 3531));
		assert_eq!(rects(l, 2)[0], [0, 0, 3531, 10000]);
		let l = with(Layout::WIDE_TOP, Split::Band(1), 7000);
		assert_eq!(hw(l), (5000, 5000, 9500, 7000));
		assert_eq!(
			rects(l, 3),
			[[0, 0, 10000, 5000], [7000, 5000, 10000, 10000], [0, 5000, 7000, 10000]]
		);
		assert_eq!(
			hw(with(Layout::TALL_RIGHT, Split::Main, 6500)),
			(5000, 9500, 6500, 6500)
		);
		let l = with(Layout::FOUR, Split::Band(0), 3593);
		assert_eq!(hw(l), (5000, 5000, 3593, 3593));
		assert_eq!(rects(l, 4)[2], [3593, 5000, 10000, 10000]);
		assert_eq!(with(Layout::LEFT_RIGHT, Split::Main, 0).w1, EDGE);
		assert_eq!(splits(0), []);
		assert_eq!(splits(5), [Split::Main, Split::Band(0)]);
		assert_eq!(splits(7), [Split::Main, Split::Band(0)]);
		// The second run's horizontal drags.
		assert_eq!(
			hw(with(Layout::TOP_BOTTOM, Split::Main, 2834)),
			(2834, 2834, 9500, 9500)
		);
		assert_eq!(
			hw(with(Layout::TALL_RIGHT, Split::Band(0), 6935)),
			(6935, 9500, 5000, 5000)
		);
		assert_eq!(hw(with(Layout::FOUR, Split::Main, 3571)), (3571, 3571, 5000, 5000));
		// The third run: clay 3's main divider, both dividers of clay 4 and 6 (out/zzobs-frame-split3.tns).
		assert_eq!(hw(with(Layout::WIDE_TOP, Split::Main, 3248)), (3248, 3248, 9500, 5000));
		assert_eq!(
			hw(with(Layout::WIDE_BOTTOM, Split::Band(0), 2500)),
			(5000, 5000, 2500, 9500)
		);
		let l = with(Layout::TALL_LEFT, Split::Band(1), 3248);
		assert_eq!(hw(with(l, Split::Main, 3593)), (9500, 3248, 3593, 3593));
	}
}
