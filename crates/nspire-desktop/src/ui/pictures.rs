//! Pictures behind a page, and Select ▸ Image: a click selects one, a drag moves it, a drag of its lower right corner
//! resizes it, Delete removes it. The view stores what [`Pictures::release`] and [`Pictures::removed_by`] return.
//! A place is x, y, width and height as parts of the page, from its top left corner: 0.5 is half of it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};
use nspire_doc::apps::PageImage;
use nspire_doc::image::Image;
use nspire_doc::{Edit, PaneId};

use super::dialogs;
use super::editor::DocTab;
use super::graphs::HANDHELD;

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
pub struct Pictures {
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

/// Where a new picture of `w` × `h` pixels goes: in the middle, as large as the page takes, in whole pixels, as TI
/// has it.
fn first_place(w: u32, h: u32) -> [f64; 4] {
	const PAGE: (f64, f64) = (318.0, 212.0);
	let (w, h) = (f64::from(w), f64::from(h));
	let fit = (PAGE.0 / w).min(PAGE.1 / h);
	// The small part keeps 318 from becoming 317.
	let side = |v: f64| (v * fit + 1e-6).floor().max(1.0);
	let (w, h) = (side(w), side(h));
	let edge = |page: f64, v: f64| ((page - v) / 2.0).floor() / page;
	[edge(PAGE.0, w), edge(PAGE.1, h), w / PAGE.0, h / PAGE.1]
}

/// Insert ▸ Image on a page with pictures behind it: the attachment, and the edit that `place` makes of its name, its
/// size in pixels and its place, in one step.
pub fn insert(
	tab: &DocTab,
	image: Image,
	pane: PaneId,
	place: impl FnOnce(String, (u32, u32), [f64; 4]) -> Edit,
) -> bool {
	if tab.is_read_only() {
		return false;
	}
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
	let size = (image.width, image.height);
	let place = place(name, size, first_place(size.0, size.1));
	tab.transaction("Insert Image", vec![Edit::AddImage { image }, place], Some(pane), false)
}

impl Pictures {
	/// Take the page's pictures; each is decoded once, off the main thread, and then drawn on `area`.
	pub fn load(self: &Rc<Self>, images: &[PageImage], tab: &DocTab, area: &impl IsA<gtk::Widget>) {
		let old = self.list.take();
		let mut missing: Vec<String> = Vec::new();
		let list: Vec<Picture> = images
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
		if self.picked.get().is_some_and(|i| i >= list.len()) {
			self.picked.set(None);
		}
		let changed = old.is_empty() != list.is_empty();
		*self.list.borrow_mut() = list;
		// Select ▸ Image is off on a page without one.
		if changed && let Some(w) = tab.window() {
			w.update_actions();
		}
		for name in missing {
			let Some(data) = tab.doc.borrow().file(&name).map(|f| f.data.clone()) else {
				continue;
			};
			let (weak, area) = (Rc::downgrade(self), area.as_ref().downgrade());
			glib::spawn_future_local(async move {
				let decoded = gio::spawn_blocking(move || {
					let image = Image::from_bmp(&data).ok()?;
					let (pixels, stride) = argb(&image)?;
					let side = |v: u32| i32::try_from(v).ok();
					Some((pixels, stride, side(image.width)?, side(image.height)?))
				})
				.await;
				let (Some(v), Ok(Some((pixels, stride, w, h)))) = (weak.upgrade(), decoded) else {
					return;
				};
				let surface = cairo::ImageSurface::create_for_data(pixels, cairo::Format::Rgb24, w, h, stride).ok();
				for p in v.list.borrow_mut().iter_mut().filter(|p| p.name == name) {
					p.surface.clone_from(&surface);
				}
				if let Some(a) = area.upgrade() {
					a.queue_draw();
				}
			});
		}
	}

	/// The pictures on a page of `width` × `height`, to draw under everything else.
	pub fn draw(&self, cr: &cairo::Context, width: f64, height: f64) {
		for (i, p) in self.list.borrow().iter().enumerate() {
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
			if self.picked.get() == Some(i) {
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

	/// Whether the page has none to select.
	pub fn is_empty(&self) -> bool {
		self.list.borrow().is_empty()
	}

	/// The selected picture when `key` deletes it; it is let go.
	pub fn removed_by(&self, key: gdk::Key) -> Option<usize> {
		let picked = self.picked.get();
		if picked.is_some() && matches!(key, gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::BackSpace) {
			self.unpick();
			return picked;
		}
		None
	}

	/// Selects the picture that was added last.
	pub fn pick_last(&self) {
		self.picked.set(self.list.borrow().len().checked_sub(1));
	}

	/// Leaves the picture alone.
	pub fn unpick(&self) {
		self.picked.set(None);
		self.drag.set(None);
	}

	/// A press at `at` with Select ▸ Image, on a page of `width` × `height`: the picture there is selected.
	pub fn press(&self, at: (f64, f64), (width, height): (f64, f64)) {
		let list = self.list.borrow();
		let picked = list.iter().rposition(|p| {
			let [x, y, w, h] = p.at;
			(x * width..=(x + w) * width).contains(&at.0) && (y * height..=(y + h) * height).contains(&at.1)
		});
		self.picked.set(picked);
		self.drag.set(picked.map(|i| {
			let [x, y, w, h] = list[i].at;
			let corner = ((x + w) * width - at.0).max((y + h) * height - at.1);
			(list[i].at, corner <= CORNER * HANDHELD)
		}));
	}

	/// The press moved by `(dx, dy)`, on a page of `width` × `height`.
	pub fn drag(&self, (dx, dy): (f64, f64), (width, height): (f64, f64)) {
		let (Some(i), Some(([x, y, w, h], resize))) = (self.picked.get(), self.drag.get()) else {
			return;
		};
		let (dx, dy) = (dx / width.max(1.0), dy / height.max(1.0));
		// A corner of it stays on the page.
		let at = if resize {
			[x, y, (w + dx).max(0.02), (h + dy).max(0.02)]
		} else {
			[(x + dx).clamp(0.02 - w, 0.98), (y + dy).clamp(0.02 - h, 0.98), w, h]
		};
		if let Some(p) = self.list.borrow_mut().get_mut(i) {
			p.at = at;
		}
	}

	/// The press ended: the picture that has a new place, and that place.
	pub fn release(&self) -> Option<(usize, [f64; 4])> {
		let (index, (before, _)) = (self.picked.get()?, self.drag.take()?);
		let at = self.list.borrow().get(index)?.at;
		(at != before).then_some((index, at))
	}

	/// For tests: the place of each picture that is drawn, and the selected one.
	pub fn shown(&self) -> (Vec<[f64; 4]>, Option<usize>) {
		let list = self.list.borrow();
		let drawn = list.iter().filter(|p| p.surface.is_some()).map(|p| p.at);
		(drawn.collect(), self.picked.get())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_new_picture_fills_the_page() {
		assert_eq!(first_place(240, 160), [0.0, 0.0, 1.0, 1.0]);
		assert_eq!(first_place(636, 212), [0.0, 0.25, 1.0, 0.5]);
		// What TI writes for a picture of 160 × 120.
		let six = first_place(160, 120).map(|v| format!("{v:.6}"));
		assert_eq!(six, ["0.056604", "0.000000", "0.886792", "1.000000"]);
		assert!(first_place(1, 60_000).iter().all(|v| (0.0..=1.0).contains(v)));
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
