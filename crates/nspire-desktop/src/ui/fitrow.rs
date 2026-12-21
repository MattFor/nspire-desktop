//! A row whose less important parts give way in a narrow window: the toolbar and the status bar. What it leaves out
//! is also in the menus.

use std::cell::RefCell;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// Which of the parts `(width, level)` show in `room` pixels: all, or fewer until the rest fits. The highest level
/// goes first; level 0 always stays.
fn shown(parts: &[(i32, u8)], room: i32) -> Vec<bool> {
	let mut limit = u8::MAX;
	loop {
		let on = |&(_, level): &(i32, u8)| level == 0 || level < limit;
		let width: i32 = parts.iter().filter(|p| on(p)).map(|p| p.0).sum();
		let next = parts.iter().filter(|p| on(p)).map(|p| p.1).max().unwrap_or(0);
		if width <= room || next == 0 {
			return parts.iter().map(on).collect();
		}
		limit = next;
	}
}

mod imp {
	use super::*;

	#[derive(Default)]
	pub struct FitRow {
		/// The parts from left to right, each with its level.
		pub parts: RefCell<Vec<(gtk::Widget, u8)>>,
		/// This part starts at least so far from the row's start while there is room.
		pub start: RefCell<Option<(gtk::Widget, i32)>>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for FitRow {
		const NAME: &'static str = "NspireFitRow";
		type Type = super::FitRow;
		type ParentType = gtk::Widget;
	}

	impl ObjectImpl for FitRow {
		fn dispose(&self) {
			self.start.take();
			for (w, _) in self.parts.take() {
				w.unparent();
			}
		}
	}

	impl WidgetImpl for FitRow {
		fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
			let (mut min, mut nat) = (0, 0);
			for (w, level) in self.parts.borrow().iter().filter(|(w, _)| w.should_layout()) {
				let (m, n, _, _) = w.measure(orientation, -1);
				if orientation == gtk::Orientation::Vertical {
					min = min.max(m);
					nat = nat.max(n);
				} else {
					min += if *level == 0 { m } else { 0 };
					nat += n;
				}
			}
			(min, nat, -1, -1)
		}

		fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
			let parts = self.parts.borrow();
			let parts: Vec<_> = parts.iter().filter(|(w, _)| w.should_layout()).collect();
			let sizes: Vec<(i32, i32)> = parts
				.iter()
				.map(|(w, _)| {
					let (min, nat, _, _) = w.measure(gtk::Orientation::Horizontal, -1);
					(min, nat)
				})
				.collect();
			let naturals: Vec<_> = parts.iter().zip(&sizes).map(|(p, s)| (s.1, p.1)).collect();
			let on = shown(&naturals, width);
			let mut widths: Vec<i32> = sizes.iter().zip(&on).map(|(s, on)| if *on { s.0 } else { 0 }).collect();
			// Beyond the smallest widths, the last parts grow to their natural width first.
			let mut room = (width - widths.iter().sum::<i32>()).max(0);
			for i in (0..parts.len()).rev().filter(|&i| on[i]) {
				let more = (sizes[i].1 - sizes[i].0).min(room);
				widths[i] += more;
				room -= more;
			}
			let start = self.start.borrow();
			let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
			let mut x = 0;
			for (i, (w, _)) in parts.iter().enumerate() {
				w.set_child_visible(on[i]);
				if !on[i] {
					continue;
				}
				if let Some((_, at)) = start.as_ref().filter(|s| s.0 == *w) {
					let gap = (at - x).clamp(0, room);
					x += gap;
					room -= gap;
				}
				if w.compute_expand(gtk::Orientation::Horizontal) {
					widths[i] += room;
					room = 0;
				}
				let at = if rtl { width - x - widths[i] } else { x };
				w.size_allocate(&gtk::Allocation::new(at, 0, widths[i], height), -1);
				x += widths[i];
			}
		}
	}
}

glib::wrapper! {
	/// The row.
	pub struct FitRow(ObjectSubclass<imp::FitRow>)
		@extends gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for FitRow {
	fn default() -> Self {
		glib::Object::new()
	}
}

impl FitRow {
	/// Add `part`. Parts of level 0 always show; in a narrow window the highest level goes first.
	pub fn append(&self, part: &impl IsA<gtk::Widget>, level: u8) {
		part.set_parent(self);
		self.imp().parts.borrow_mut().push((part.clone().upcast(), level));
	}

	/// Change the level of `part`.
	pub fn set_level(&self, part: &impl IsA<gtk::Widget>, level: u8) {
		for p in self.imp().parts.borrow_mut().iter_mut().filter(|p| &p.0 == part) {
			p.1 = level;
		}
		self.queue_resize();
	}

	/// Start `part` at least `at` pixels from the row's start while there is room.
	pub fn set_start(&self, part: &impl IsA<gtk::Widget>, at: i32) {
		*self.imp().start.borrow_mut() = Some((part.clone().upcast(), at));
		self.queue_allocate();
	}
}

#[cfg(test)]
mod tests {
	use super::shown;

	#[test]
	fn the_highest_level_goes_first() {
		let parts = [(100, 0), (50, 2), (30, 3), (30, 3), (40, 1)];
		assert_eq!(shown(&parts, 250), [true; 5]);
		assert_eq!(shown(&parts, 249), [true, true, false, false, true]);
		assert_eq!(shown(&parts, 189), [true, false, false, false, true]);
		assert_eq!(shown(&parts, 20), [true, false, false, false, false]);
	}
}
