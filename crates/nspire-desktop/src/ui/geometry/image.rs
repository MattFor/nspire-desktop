//! Pictures behind the Geometry page and Actions ▸ Select ▸ Image, see [`crate::ui::pictures`].

use nspire_doc::apps::{App, GraphsEdit};
use nspire_doc::image::Image;

use super::*;
use crate::ui::pictures;

impl GeometryView {
	fn page_size(&self) -> (f64, f64) {
		(f64::from(self.input.width()), f64::from(self.input.height()))
	}

	/// Read the page's pictures again. They are parts of the page that Graphs and Geometry share.
	pub(super) fn reload_pictures(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let app = tab.doc.borrow().pane(self.pane).and_then(|p| p.app());
		if let Ok(App::Graphs(g)) = app {
			self.pictures.load(&g.images, &tab, &self.area);
		}
	}

	/// Whether the page has pictures to select.
	pub fn has_pictures(&self) -> bool {
		!self.pictures.is_empty()
	}

	/// A press at widget point `at` with Select ▸ Image: the picture there is selected.
	pub(super) fn picture_down(&self, at: (f64, f64)) {
		self.pictures.press(at, self.page_size());
		self.area.queue_draw();
	}

	/// The press moved by `(dx, dy)` pixels.
	pub(super) fn picture_drag(&self, dx: f64, dy: f64) {
		self.pictures.drag((dx, dy), self.page_size());
		self.area.queue_draw();
	}

	/// The press ended: store where the picture is now.
	pub(super) fn picture_up(&self) {
		if let Some((index, at)) = self.pictures.release() {
			self.edit_picture(GraphsEdit::PlaceImage { index, at });
		}
	}

	/// Delete with a picture selected; `false` without one.
	pub(super) fn picture_key(&self, key: gdk::Key) -> bool {
		let removed = self.pictures.removed_by(key);
		if let Some(index) = removed {
			self.edit_picture(GraphsEdit::RemoveImage(index));
		}
		removed.is_some()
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
		let Some(tab) = self.tab.upgrade() else { return false };
		let pane = self.pane;
		let added = pictures::insert(&tab, image, pane, |name, size, at| Edit::Graphs {
			pane,
			edit: GraphsEdit::AddImage { name, size, at },
		});
		if added {
			self.reload();
			self.set_tool(Tool::Image);
			self.pictures.pick_last();
			self.area.queue_draw();
		}
		added
	}

	/// For tests: the place of each picture that is drawn, and the selected one.
	pub fn pictures(&self) -> (Vec<[f64; 4]>, Option<usize>) {
		self.pictures.shown()
	}
}
