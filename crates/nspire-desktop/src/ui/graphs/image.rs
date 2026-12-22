//! Pictures behind the Graphs page, and Actions ▸ Select ▸ Image: a click selects one, a drag moves it, a drag of its
//! lower right corner resizes it, Delete removes it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{cairo, gio, glib};
use nspire_doc::Edit;
use nspire_doc::apps::{Graphs, GraphsEdit};
use nspire_doc::image::Image;

use super::{GraphsView, HANDHELD, gdk};
use crate::ui::dialogs;
use crate::ui::editor::DocTab;

/// Pictures drawn on one page: a document can name any number.
const MAX_PICTURES: usize = 20;
/// The corner that resizes, in handheld pixels.
const CORNER: f64 = 8.0;

struct Picture {
	name: String,
	at: [f64; 4],
	surface: Option<cairo::ImageSurface>,
}

/// The page's pictures.
#[derive(Default)]
pub(super) struct Pictures {
	list: RefCell<Vec<Picture>>,
	picked: Cell<Option<usize>>,
	/// While dragged: the picture's place before, and whether its size changes.
	drag: Cell<Option<([f64; 4], bool)>>,
}

/// Pixels as cairo has them, with the bytes of a row.
fn argb(image: &Image) -> Option<(Vec<u8>, i32)> {
	let stride = cairo::Format::Rgb24.stride_for_width(image.width).ok()?;
	let row = usize::try_from(stride).ok()?;
	let mut out = vec![0; row * image.height as usize];
	for (from, to) in image
		.rgba
		.chunks_exact((image.width as usize * 4).max(1))
		.zip(out.chunks_exact_mut(row.max(1)))
	{
		for ([r, g, b, _], q) in from.as_chunks().0.iter().zip(to.as_chunks_mut().0) {
			*q = u32::from_be_bytes([0, *r, *g, *b]).to_ne_bytes();
		}
	}
	Some((out, stride))
}

/// Where a new picture of `w` × `h` pixels goes: in the middle at its own size, or as large as the page takes.
fn first_place(w: u32, h: u32) -> [f64; 4] {
	let (w, h) = (f64::from(w) / 318.0, f64::from(h) / 212.0);
	let fit = (1.0 / w.max(h)).min(1.0);
	let (w, h) = (w * fit, h * fit);
	[(1.0 - w) / 2.0, (1.0 - h) / 2.0, w, h]
}

impl GraphsView {
	/// Take the page's pictures from `graphs`; each is decoded once, off the main thread.
	pub(super) fn reload_pictures(&self, tab: &DocTab, graphs: &Graphs) {
		let old = self.pictures.list.take();
		let mut missing: Vec<String> = Vec::new();
		let list: Vec<Picture> = graphs
			.images
			.iter()
			.take(MAX_PICTURES)
			.map(|i| {
				let known = old.iter().find(|o| o.name == i.name);
				if known.is_none() && !missing.contains(&i.name) {
					missing.push(i.name.clone());
				}
				Picture {
					name: i.name.clone(),
					at: i.at,
					surface: known.and_then(|o| o.surface.clone()),
				}
			})
			.collect();
		if self.pictures.picked.get().is_some_and(|i| i >= list.len()) {
			self.pictures.picked.set(None);
		}
		let changed = old.is_empty() != list.is_empty();
		*self.pictures.list.borrow_mut() = list;
		// Select ▸ Image is off on a page without one.
		if changed && let Some(w) = tab.window() {
			w.update_actions();
		}
		for name in missing {
			let Some(data) = tab.doc.borrow().file(&name).map(|f| f.data.clone()) else {
				continue;
			};
			let weak = Rc::downgrade(&self.0);
			glib::spawn_future_local(async move {
				let decoded = gio::spawn_blocking(move || {
					let image = Image::from_bmp(&data).ok()?;
					let (pixels, stride) = argb(&image)?;
					let side = |v: u32| i32::try_from(v).ok();
					Some((pixels, stride, side(image.width)?, side(image.height)?))
				})
				.await;
				let (Some(v), Ok(Some((pixels, stride, w, h)))) = (weak.upgrade().map(GraphsView), decoded) else {
					return;
				};
				let surface = cairo::ImageSurface::create_for_data(pixels, cairo::Format::Rgb24, w, h, stride).ok();
				for p in v.pictures.list.borrow_mut().iter_mut().filter(|p| p.name == name) {
					p.surface.clone_from(&surface);
				}
				v.area.queue_draw();
			});
		}
	}

	/// The pictures under everything else on a page of `width` × `height`.
	pub(super) fn draw_pictures(&self, cr: &cairo::Context, width: f64, height: f64) {
		for (i, p) in self.pictures.list.borrow().iter().enumerate() {
			let [x, y, w, h] = [p.at[0] * width, p.at[1] * height, p.at[2] * width, p.at[3] * height];
			if let Some(s) = p.surface.as_ref().filter(|s| s.width() > 0 && s.height() > 0) {
				let _ = cr.save();
				cr.translate(x, y);
				cr.scale(w / f64::from(s.width()), h / f64::from(s.height()));
				if cr.set_source_surface(s, 0.0, 0.0).is_ok() {
					let _ = cr.paint();
				}
				let _ = cr.restore();
			}
			if self.pictures.picked.get() == Some(i) {
				// Seen on any picture: black dashes on white.
				cr.set_line_width(HANDHELD);
				for (colour, dash) in [(1.0, &[][..]), (0.0, &[4.0, 4.0][..])] {
					cr.set_source_rgb(colour, colour, colour);
					cr.set_dash(dash, 0.0);
					cr.rectangle(x, y, w, h);
					let _ = cr.stroke();
				}
				cr.set_dash(&[], 0.0);
				let c = 0.75 * CORNER;
				cr.rectangle(x + w - c, y + h - c, c, c);
				let _ = cr.fill();
			}
		}
	}

	/// Whether the page has pictures to select.
	pub fn has_pictures(&self) -> bool {
		!self.pictures.list.borrow().is_empty()
	}

	/// Leaves the picture alone.
	pub(super) fn drop_picture(&self) {
		self.pictures.picked.set(None);
		self.pictures.drag.set(None);
	}

	/// A press at widget point `at` with Select ▸ Image: the picture there is selected.
	pub(super) fn picture_down(&self, at: (f64, f64)) {
		let (width, height) = (f64::from(self.area.width()), f64::from(self.area.height()));
		let list = self.pictures.list.borrow();
		let picked = list.iter().rposition(|p| {
			let [x, y, w, h] = p.at;
			(x * width..=(x + w) * width).contains(&at.0) && (y * height..=(y + h) * height).contains(&at.1)
		});
		self.pictures.picked.set(picked);
		self.pictures.drag.set(picked.map(|i| {
			let [x, y, w, h] = list[i].at;
			let corner = ((x + w) * width - at.0).max((y + h) * height - at.1);
			(list[i].at, corner <= CORNER * HANDHELD)
		}));
		self.area.queue_draw();
	}

	/// The press moved by `(dx, dy)` pixels.
	pub(super) fn picture_drag(&self, dx: f64, dy: f64) {
		let (Some(i), Some(([x, y, w, h], resize))) = (self.pictures.picked.get(), self.pictures.drag.get()) else {
			return;
		};
		let dx = dx / f64::from(self.area.width().max(1));
		let dy = dy / f64::from(self.area.height().max(1));
		// A corner of it stays on the page.
		let at = if resize {
			[x, y, (w + dx).max(0.02), (h + dy).max(0.02)]
		} else {
			[(x + dx).clamp(0.02 - w, 0.98), (y + dy).clamp(0.02 - h, 0.98), w, h]
		};
		if let Some(p) = self.pictures.list.borrow_mut().get_mut(i) {
			p.at = at;
		}
		self.area.queue_draw();
	}

	/// The press ended: store where the picture is now.
	pub(super) fn picture_up(&self) {
		let (Some(index), Some((before, _))) = (self.pictures.picked.get(), self.pictures.drag.take()) else {
			return;
		};
		let now = self.pictures.list.borrow().get(index).map(|p| p.at);
		if let Some(at) = now.filter(|at| *at != before) {
			self.edit_picture(GraphsEdit::PlaceImage { index, at });
		}
	}

	/// Delete with a picture selected; `false` without one.
	pub(super) fn picture_key(&self, key: gdk::Key) -> bool {
		let Some(index) = self.pictures.picked.get() else {
			return false;
		};
		if !matches!(key, gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::BackSpace) {
			return false;
		}
		self.drop_picture();
		self.edit_picture(GraphsEdit::RemoveImage(index));
		true
	}

	fn edit_picture(&self, edit: GraphsEdit) {
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return;
		};
		tab.apply_from(Edit::Graphs { pane: self.pane, edit }, Some(self.pane));
		self.reload();
	}

	/// Insert ▸ Image: behind the page, selected so a drag moves it.
	pub fn insert_image(&self, image: Image) -> bool {
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return false;
		};
		let name = tab.doc.borrow().next_image_name(&image);
		let name = match name {
			Ok(n) => n,
			Err(e) => {
				if let Some(w) = tab.window() {
					dialogs::show_error(w.win.upcast_ref(), e.to_string());
				}
				return false;
			}
		};
		let index = self.pictures.list.borrow().len();
		let size = (image.width, image.height);
		let place = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::AddImage {
				name,
				size,
				at: first_place(size.0, size.1),
			},
		};
		let added = tab.transaction(
			"Insert Image",
			vec![Edit::AddImage { image }, place],
			Some(self.pane),
			false,
		);
		if added {
			self.reload();
			self.show_entry(false, true);
			self.set_tool(super::Tool::Image);
			self.pictures.picked.set(Some(index));
			self.area.queue_draw();
		}
		added
	}

	/// For tests: the place of each picture that is drawn, and the selected one.
	pub fn pictures(&self) -> (Vec<[f64; 4]>, Option<usize>) {
		let list = self.pictures.list.borrow();
		let drawn = list.iter().filter(|p| p.surface.is_some()).map(|p| p.at);
		(drawn.collect(), self.pictures.picked.get())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_new_picture_fits_the_page() {
		assert_eq!(first_place(159, 106), [0.25, 0.25, 0.5, 0.5]);
		let [x, y, w, h] = first_place(636, 212);
		assert_eq!((x, w), (0.0, 1.0));
		assert!((h - 0.5).abs() < 1e-12 && (y - 0.25).abs() < 1e-12);
	}

	#[test]
	fn pixels_are_in_cairos_order() {
		let image = Image {
			width: 1,
			height: 1,
			rgba: vec![255, 128, 1, 255],
		};
		let (pixels, stride) = argb(&image).expect("pixels");
		assert_eq!((pixels.len(), stride), (4, 4));
		assert_eq!(
			u32::from_ne_bytes([pixels[0], pixels[1], pixels[2], pixels[3]]),
			0x00ff_8001
		);
	}
}
