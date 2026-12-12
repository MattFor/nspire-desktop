//! View ▸ Zoom: the page laid out at one base size and magnified, as TI magnifies the Handheld preview. Zoom 150 %
//! shows the page at the app's own text size, and 100 % is the handheld's 320 × 217 pixels.

use std::cell::{Cell, RefCell};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene, gsk};

/// TI's Zoom choices, in percent.
pub const ZOOMS: [u32; 9] = [100, 150, 200, 250, 300, 350, 400, 450, 500];

/// The size the page is laid out at: the handheld's 320 × 217 page at 150 %.
pub const BASE: (i32, i32) = (480, 326);

/// The magnification of a zoom in percent.
pub fn scale(percent: u32) -> f64 {
	f64::from(percent) / 150.0
}

/// The zoom a magnification shows, in whole percent.
pub fn percent(scale: f64) -> u32 {
	(scale * 150.0).round().clamp(0.0, f64::from(u32::MAX)) as u32
}

mod imp {
	use super::*;

	type Callback = Box<dyn Fn()>;

	#[derive(Default)]
	pub struct Zoom {
		pub child: RefCell<Option<gtk::Widget>>,
		/// The fixed magnification; 0 fits the page into the widget.
		pub fixed: Cell<f64>,
		pub shown: Cell<f64>,
		pub on_scale: RefCell<Option<Callback>>,
		/// Boldness in the Computer preview: the child fills the widget, laid out at its size ÷ this and drawn
		/// magnified by it; 0 is off.
		pub bold: Cell<f64>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for Zoom {
		const NAME: &'static str = "NspireZoom";
		type Type = super::Zoom;
		type ParentType = gtk::Widget;
	}

	impl ObjectImpl for Zoom {
		fn dispose(&self) {
			if let Some(c) = self.child.take() {
				c.unparent();
			}
		}
	}

	impl WidgetImpl for Zoom {
		fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
			let bold = self.bold.get();
			if bold > 0.0 {
				let (min, nat) = self.child.borrow().as_ref().map_or((0, 0), |c| {
					let (min, nat, _, _) = c.measure(orientation, -1);
					(min, nat)
				});
				let scaled = |v: i32| (f64::from(v) * bold).ceil() as i32;
				return (scaled(min), scaled(nat), -1, -1);
			}
			let base = if orientation == gtk::Orientation::Horizontal {
				BASE.0
			} else {
				BASE.1
			};
			match self.fixed.get() {
				s if s > 0.0 => {
					let n = (f64::from(base) * s).round() as i32;
					(n, n, -1, -1)
				}
				_ => (0, base, -1, -1),
			}
		}

		fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
			let Some(child) = self.child.borrow().clone() else {
				return;
			};
			let bold = self.bold.get();
			if bold > 0.0 {
				let w = ((f64::from(width) / bold) as i32).max(child.measure(gtk::Orientation::Horizontal, -1).0);
				let h = ((f64::from(height) / bold) as i32).max(child.measure(gtk::Orientation::Vertical, w).0);
				child.allocate(w, h, -1, Some(gsk::Transform::new().scale(bold as f32, bold as f32)));
				return;
			}
			// A child that cannot shrink to the base size is laid out at its minimum.
			let w = child.measure(gtk::Orientation::Horizontal, -1).0.max(BASE.0);
			let h = child.measure(gtk::Orientation::Vertical, w).0.max(BASE.1);
			let fit = (f64::from(width) / f64::from(w)).min(f64::from(height) / f64::from(h));
			// A fixed zoom of a page larger than the base size still fits in the widget's fixed size.
			let s = match self.fixed.get() {
				s if s > 0.0 => s.min(fit),
				_ => fit,
			};
			let x = (f64::from(width) - f64::from(w) * s) / 2.0;
			let y = (f64::from(height) - f64::from(h) * s) / 2.0;
			let t = gsk::Transform::new()
				.translate(&graphene::Point::new(x.max(0.0) as f32, y.max(0.0) as f32))
				.scale(s as f32, s as f32);
			child.allocate(w, h, -1, Some(t));
			if (self.shown.replace(s) - s).abs() > 1e-6 {
				let obj = self.obj().downgrade();
				// Not during layout: the callback changes other widgets.
				glib::idle_add_local_once(move || {
					if let Some(z) = obj.upgrade()
						&& let Some(f) = z.imp().on_scale.borrow().as_ref()
					{
						f();
					}
				});
			}
		}
	}
}

glib::wrapper! {
	/// One child laid out at [`BASE`] and magnified: by a fixed zoom, or to fit the widget.
	pub struct Zoom(ObjectSubclass<imp::Zoom>)
		@extends gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Zoom {
	fn default() -> Self {
		glib::Object::new()
	}
}

impl Zoom {
	/// The child, replacing the one before.
	pub fn set_child(&self, child: Option<&impl IsA<gtk::Widget>>) {
		if let Some(c) = self.imp().child.take() {
			c.unparent();
		}
		if let Some(c) = child {
			c.set_parent(self);
			*self.imp().child.borrow_mut() = Some(c.clone().upcast());
		}
		self.queue_resize();
	}

	/// A zoom in percent, or `None` to fit.
	pub fn set_zoom(&self, percent: Option<u32>) {
		self.imp().fixed.set(percent.map_or(0.0, scale));
		self.queue_resize();
	}

	/// Boldness: the child fills the widget, laid out at its size ÷ `scale` and drawn magnified by it; `None` goes
	/// back to the zoom.
	pub fn set_bold(&self, scale: Option<f64>) {
		let s = scale.unwrap_or(0.0);
		if self.imp().bold.replace(s) != s {
			self.queue_resize();
		}
	}

	/// The magnification shown.
	pub fn shown(&self) -> f64 {
		self.imp().shown.get()
	}

	/// Call `f` each time the magnification changes.
	pub fn connect_scale(&self, f: impl Fn() + 'static) {
		*self.imp().on_scale.borrow_mut() = Some(Box::new(f));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn percents() {
		assert!((scale(150) - 1.0).abs() < 1e-9);
		assert!((scale(100) * f64::from(BASE.0) - 320.0).abs() < 1e-9);
		assert_eq!(percent(scale(500)), 500);
		assert_eq!(percent(1.38), 207);
	}
}
