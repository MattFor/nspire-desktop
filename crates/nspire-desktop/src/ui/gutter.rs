//! The strip left of a script: line numbers, breakpoints and the line where the script stands.

use std::cell::{Cell, OnceCell, RefCell};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

/// Pixels for the breakpoint and the arrow, left of the numbers.
const MARK: f32 = 14.0;

#[derive(Default)]
pub struct Imp {
	view: OnceCell<glib::WeakRef<gtk::TextView>>,
	/// Breakpoints: they move with their lines.
	marks: RefCell<Vec<gtk::TextMark>>,
	/// Where the script stands, from 0.
	stop: Cell<Option<i32>>,
}

#[glib::object_subclass]
impl ObjectSubclass for Imp {
	const NAME: &'static str = "NspireScriptGutter";
	type Type = Gutter;
	type ParentType = gtk::Widget;
}

impl ObjectImpl for Imp {}

impl WidgetImpl for Imp {
	fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
		if orientation == gtk::Orientation::Vertical {
			return (0, 0, -1, -1);
		}
		let digits = self.view().map_or(1, |v| v.buffer().line_count().to_string().len());
		let width = self
			.obj()
			.create_pango_layout(Some(&"0".repeat(digits.max(3))))
			.pixel_size()
			.0;
		let width = width + MARK as i32 + 8;
		(width, width, -1, -1)
	}

	fn snapshot(&self, snapshot: &gtk::Snapshot) {
		let (Some(view), w) = (self.view(), self.obj()) else {
			return;
		};
		let breakpoints = w.breakpoints();
		let mut dim = w.color();
		dim.set_alpha(dim.alpha() * 0.6);
		let shown = view.visible_rect();
		let (mut at, _) = view.line_at_y(shown.y());
		loop {
			let (y, height) = view.line_yrange(&at);
			let (_, y) = view.buffer_to_window_coords(gtk::TextWindowType::Left, 0, y);
			if y > w.height() {
				break;
			}
			let line = at.line();
			let layout = w.create_pango_layout(Some(&(line + 1).to_string()));
			let (width, text) = layout.pixel_size();
			let middle = y as f32 + text.min(height) as f32 / 2.0;
			if breakpoints.contains(&line) {
				let dot = graphene::Rect::new(3.0, middle - 4.0, 8.0, 8.0);
				snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(dot, 4.0));
				snapshot.append_color(&gdk::RGBA::new(0.75, 0.15, 0.1, 1.0), &dot);
				snapshot.pop();
			}
			if self.stop.get() == Some(line) {
				let cr = snapshot.append_cairo(&graphene::Rect::new(3.0, middle - 5.0, 10.0, 10.0));
				cr.set_source_color(&w.color());
				let middle = f64::from(middle);
				cr.move_to(4.0, middle - 4.0);
				cr.line_to(11.0, middle);
				cr.line_to(4.0, middle + 4.0);
				let _ = cr.fill();
			}
			snapshot.save();
			snapshot.translate(&graphene::Point::new((w.width() - width - 4) as f32, y as f32));
			snapshot.append_layout(&layout, &dim);
			snapshot.restore();
			if !at.forward_line() {
				break;
			}
		}
	}
}

impl Imp {
	fn view(&self) -> Option<gtk::TextView> {
		self.view.get()?.upgrade()
	}
}

glib::wrapper! {
	/// The strip of one text view.
	pub struct Gutter(ObjectSubclass<Imp>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Gutter {
	/// Puts a strip beside the text of `view`; a click on it calls `toggled` after the breakpoint of that line changed.
	pub fn attach(view: &gtk::TextView, toggled: impl Fn() + 'static) -> Gutter {
		let g: Gutter = glib::Object::new();
		let _ = g.imp().view.set(view.downgrade());
		g.set_accessible_role(gtk::AccessibleRole::Presentation);
		view.set_gutter(gtk::TextWindowType::Left, Some(&g));
		let weak = g.downgrade();
		view.buffer().connect_changed(move |_| {
			if let Some(g) = weak.upgrade() {
				g.queue_resize();
			}
		});
		let weak = g.downgrade();
		view.connect_vadjustment_notify(move |v| {
			let Some(a) = v.vadjustment() else { return };
			let weak = weak.clone();
			a.connect_value_changed(move |_| {
				if let Some(g) = weak.upgrade() {
					g.queue_draw();
				}
			});
		});
		let click = gtk::GestureClick::new();
		let weak = g.downgrade();
		click.connect_pressed(move |_, _, _, y| {
			let Some(g) = weak.upgrade() else { return };
			let Some(view) = g.imp().view() else { return };
			let (_, y) = view.window_to_buffer_coords(gtk::TextWindowType::Left, 0, y as i32);
			g.toggle(view.line_at_y(y).0.line());
			toggled();
		});
		g.add_controller(click);
		g
	}

	/// Lines with a breakpoint, from 0.
	pub fn breakpoints(&self) -> Vec<i32> {
		let Some(view) = self.imp().view() else {
			return Vec::new();
		};
		let marks = self.imp().marks.borrow();
		let mut lines: Vec<i32> = marks.iter().map(|m| view.buffer().iter_at_mark(m).line()).collect();
		lines.sort_unstable();
		lines.dedup();
		lines
	}

	/// Sets or removes the breakpoint of a line.
	pub fn toggle(&self, line: i32) {
		let Some(b) = self.imp().view().map(|v| v.buffer()) else {
			return;
		};
		let mut marks = self.imp().marks.borrow_mut();
		let before = marks.len();
		marks.retain(|m| {
			let other = b.iter_at_mark(m).line() != line;
			if !other {
				b.delete_mark(m);
			}
			other
		});
		if marks.len() == before
			&& let Some(at) = b.iter_at_line(line)
		{
			// It goes down with its text when Enter is typed in front of it.
			marks.push(b.create_mark(None, &at, false));
		}
		drop(marks);
		self.queue_draw();
	}

	/// Shows where the script stands.
	pub fn set_stop(&self, line: Option<i32>) {
		self.imp().stop.set(line);
		self.queue_draw();
	}
}
