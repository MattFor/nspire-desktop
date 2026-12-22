//! Attach: every other text shows a box, with a handle at each side where the picked text can hang.

use nspire_doc::apps::Side;

use super::*;

/// From a text's box to its handle, and how far beside the handle a click may be, in widget pixels.
const REACH: f64 = 12.0;
const NEAR: f64 = 7.0;

/// A side of text `on`: the text's box (x, y, width, height), and the handle.
struct Handle {
	on: u32,
	side: Side,
	frame: (f64, f64, f64, f64),
	at: (f64, f64),
}

/// The box round a text's label at `(x, y)`.
pub(super) fn frame(l: &gtk::Label, (x, y): (f64, f64)) -> (f64, f64, f64, f64) {
	(
		x - 2.5,
		y - 0.5,
		f64::from(l.width()) + 5.0,
		f64::from(l.height()) + 1.0,
	)
}

impl GeometryView {
	/// The texts that go with object `id`, itself last.
	pub(super) fn with_group(&self, id: u32) -> Vec<u32> {
		let page = self.page.borrow();
		let mut group = page.as_ref().map(|p| p.group(id)).unwrap_or_default();
		group.retain(|&t| t != id);
		group.push(id);
		group
	}

	/// The handles for text `id`. A label that the graphs under the figure draw has none.
	fn handles(&self, page: &Geometry, id: u32) -> Vec<Handle> {
		let labels = self.labels.borrow();
		let handle = |(on, side): (u32, Side)| {
			let (l, _) = labels.iter().find(|(_, o)| *o == Some(on))?;
			let frame = frame(l, self.marks.child_position(l));
			let (x, y, w, h) = frame;
			let at = match side {
				Side::Right => (x + w + REACH, y + h / 2.0),
				Side::Below => (x + w / 2.0, y + h + REACH),
			};
			Some(Handle { on, side, frame, at })
		};
		page.handles(id).into_iter().filter_map(handle).collect()
	}

	/// Whether text `id` has a place to hang.
	pub(super) fn can_hang(&self, page: &Geometry, id: u32) -> bool {
		!self.handles(page, id).is_empty()
	}

	/// Starts the tool for text `id`.
	pub(super) fn attach(&self, id: u32) {
		self.set_tool(Tool::Attach);
		self.taken.borrow_mut().push(id);
		self.area.queue_draw();
	}

	/// Draws the boxes and handles while the tool is on.
	pub(super) fn draw_handles(&self, cr: &gtk::cairo::Context) {
		let page = self.page.borrow();
		let text = self.taken.borrow().first().copied();
		let Some((page, text)) = page.as_ref().zip(text).filter(|_| self.tool.get() == Tool::Attach) else {
			return;
		};
		for h in self.handles(page, text) {
			let ((x, y, w, height), (to_x, to_y)) = (h.frame, h.at);
			cr.rectangle(x, y, w, height);
			match h.side {
				Side::Right => {
					cr.move_to(x + w, to_y);
					cr.line_to(to_x - 2.5, to_y);
				}
				Side::Below => {
					cr.move_to(to_x, y + height);
					cr.line_to(to_x, to_y - 2.5);
				}
			}
			cr.new_sub_path();
			cr.arc(to_x, to_y, 2.5, 0.0, std::f64::consts::TAU);
			let _ = cr.stroke();
		}
	}

	/// A click with the tool: on a handle the text hangs there, elsewhere nothing happens.
	pub(super) fn attach_click(&self, x: f64, y: f64) {
		let page = self.page.borrow();
		let text = self.taken.borrow().first().copied();
		let Some((p, text)) = page.as_ref().zip(text) else {
			return;
		};
		let far = |h: &Handle| (h.at.0 - x).hypot(h.at.1 - y);
		let handles = self.handles(p, text).into_iter().filter(|h| far(h) <= NEAR);
		let near = handles.min_by(|a, b| far(a).total_cmp(&far(b)));
		drop(page);
		if let Some(Handle { on, side, .. }) = near {
			self.set_tool(Tool::Pointer);
			self.apply("Attach", GeometryEdit::Attach { text, on, side });
			let group = self.with_group(text);
			*self.selected.borrow_mut() = group;
			self.selection_changed();
		}
	}

	/// For tests: where the handles are, each with the words of its text and its side.
	pub fn handle_places(&self) -> Vec<(String, Side, (f64, f64))> {
		let page = self.page.borrow();
		let text = self.taken.borrow().first().copied();
		let Some((page, text)) = page.as_ref().zip(text).filter(|_| self.tool.get() == Tool::Attach) else {
			return Vec::new();
		};
		let words = |id: u32| self.object(page, id).and_then(|o| o.text.clone());
		let handles = self.handles(page, text).into_iter();
		handles
			.map(|h| (words(h.on).unwrap_or_default(), h.side, h.at))
			.collect()
	}
}
