//! Pictures behind the Data & Statistics page and Actions ▸ Select Image, see [`crate::ui::pictures`].

use nspire_doc::Edit;
use nspire_doc::apps::DataStatsEdit;
use nspire_doc::image::Image;

use super::*;
use crate::ui::pictures;

impl DataStatsView {
	fn page_size(&self) -> (f64, f64) {
		(f64::from(self.area.width()), f64::from(self.area.height()))
	}

	/// Actions ▸ Select Image as the page has it: its label, and whether there is a picture.
	pub(super) fn image_item(&self) -> (String, bool) {
		let on = self.state.borrow().imaging.is_some();
		let label = if on { "Deselect Image" } else { "Select Image" };
		(label.to_owned(), on || !self.pictures.is_empty())
	}

	/// Actions ▸ Select Image, or Deselect Image while it is on.
	pub(super) fn select_image(&self) {
		if !self.end_image() && !self.pictures.is_empty() {
			self.set_zoom(None);
			self.state.borrow_mut().imaging = Some((0.0, 0.0));
			self.pictures.pick_last();
			self.image_changed();
		}
	}

	/// Leaves Select Image; `false` when it was off.
	pub(super) fn end_image(&self) -> bool {
		let on = self.state.borrow_mut().imaging.take().is_some();
		if on {
			self.pictures.unpick();
			self.image_changed();
		}
		on
	}

	/// The picture and the menu's item follow.
	fn image_changed(&self) {
		self.area.grab_focus();
		self.area.queue_draw();
		if let Some(tab) = self.tab.upgrade()
			&& let Some(w) = tab.window()
		{
			w.document_changed(&tab);
		}
	}

	/// A press with Select Image: the picture there is selected.
	pub(super) fn press_picture(&self, x: f64, y: f64) -> bool {
		let mut s = self.state.borrow_mut();
		let Some(from) = s.imaging.as_mut() else {
			return false;
		};
		*from = (x, y);
		self.area.grab_focus();
		self.pictures.press((x, y), self.page_size());
		self.area.queue_draw();
		true
	}

	/// The pointer moved with a picture.
	pub(super) fn drag_picture(&self, x: f64, y: f64) -> bool {
		let Some(from) = self.state.borrow().imaging else {
			return false;
		};
		self.pictures.drag((x - from.0, y - from.1), self.page_size());
		self.area.queue_draw();
		true
	}

	/// The press ended: store where the picture is now.
	pub(super) fn drop_picture(&self) -> bool {
		if self.state.borrow().imaging.is_none() {
			return false;
		}
		if let Some((index, at)) = self.pictures.release() {
			self.step("Move Image", vec![DataStatsEdit::PlaceImage { index, at }]);
		}
		true
	}

	/// Delete with a picture selected; `false` without one.
	pub(super) fn picture_key(&self, key: gdk::Key) -> bool {
		if self.tab.upgrade().is_none_or(|t| t.is_read_only()) {
			return false;
		}
		let Some(index) = self.pictures.removed_by(key) else {
			return false;
		};
		self.end_image();
		self.step("Remove Image", vec![DataStatsEdit::RemoveImage(index)]);
		true
	}

	/// Insert ▸ Image: behind the plot, selected so a drag moves it.
	pub fn insert_image(&self, image: Image) -> bool {
		let Some(tab) = self.tab.upgrade() else { return false };
		let pane = self.pane;
		let added = pictures::insert(&tab, image, pane, |name, size, at| Edit::DataStats {
			pane,
			edit: DataStatsEdit::AddImage { name, size, at },
		});
		if added {
			self.end_image();
			self.reload();
			self.select_image();
		}
		added
	}

	/// For tests: the place of each picture that is drawn, and the selected one.
	pub fn pictures(&self) -> (Vec<[f64; 4]>, Option<usize>) {
		self.pictures.shown()
	}
}
