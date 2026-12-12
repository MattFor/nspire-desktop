//! Handheld files dragged out to the file manager (TI refuses these drags). The drop asks for `text/uri-list`;
//! only then are the files copied from the handheld, with the usual progress dialog, into a new folder under
//! `$XDG_RUNTIME_DIR/nspire-desktop`, and their URIs handed over. Drops inside the app never get here.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};

use super::window::{WeakWindow, Window};
use crate::model::transfer::{Item, Place};

const URI_LIST: &str = "text/uri-list";

/// How long the copies of a drag stay: the file manager copies them after the drop returns, so not at once.
pub const KEEP: Duration = Duration::from_secs(3600);

/// The folder that holds a folder of copies for each drag.
pub fn base() -> PathBuf {
	glib::user_runtime_dir().join("nspire-desktop")
}

/// Remove the folders of copies under `base` older than `keep`. The runtime dir is in memory until logout.
pub fn prune(base: &Path, keep: Duration) {
	let Ok(dirs) = std::fs::read_dir(base) else { return };
	for d in dirs.flatten() {
		let old = d
			.metadata()
			.and_then(|m| m.modified())
			.ok()
			.and_then(|t| t.elapsed().ok())
			.is_some_and(|age| age > keep);
		if old && d.file_name().to_string_lossy().starts_with("drag-") {
			let _ = std::fs::remove_dir_all(d.path());
		}
	}
}

mod imp {
	use std::cell::RefCell;
	use std::future::Future;
	use std::pin::Pin;

	use super::*;

	#[derive(Default)]
	pub struct HandheldFiles {
		pub window: RefCell<Option<WeakWindow>>,
		pub items: RefCell<Vec<Item>>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for HandheldFiles {
		const NAME: &'static str = "NspireHandheldFiles";
		type Type = super::HandheldFiles;
		type ParentType = gdk::ContentProvider;
	}

	impl ObjectImpl for HandheldFiles {}

	impl ContentProviderImpl for HandheldFiles {
		fn formats(&self) -> gdk::ContentFormats {
			gdk::ContentFormats::new(&[URI_LIST])
		}

		fn write_mime_type_future(
			&self,
			mime_type: &str,
			stream: &gio::OutputStream,
			io_priority: glib::Priority,
		) -> Pin<Box<dyn Future<Output = Result<(), glib::Error>> + 'static>> {
			let window = self.window.borrow().as_ref().and_then(WeakWindow::upgrade);
			let (items, stream, wanted) = (self.items.borrow().clone(), stream.clone(), mime_type == URI_LIST);
			Box::pin(async move {
				let fail = |msg: &str| glib::Error::new(gio::IOErrorEnum::Failed, msg);
				let w = window.filter(|_| wanted).ok_or_else(|| fail("not available"))?;
				let base = super::base();
				super::prune(&base, super::KEEP);
				let dir = std::fs::create_dir_all(&base)
					.ok()
					.and_then(|()| glib::mkdtemp(base.join("drag-XXXXXX")))
					.ok_or_else(|| fail("no folder for the copies"))?;
				if !super::super::ops::transfer(w, items.clone(), Place::Computer(dir.clone()), false).await {
					return Err(fail("the files were not copied"));
				}
				let uris: String = items
					.iter()
					.map(|i| format!("{}\r\n", gio::File::for_path(dir.join(i.place.name())).uri()))
					.collect();
				stream
					.write_all_future(uris.into_bytes(), io_priority)
					.await
					.map_err(|(_, e)| e)?;
				Ok(())
			})
		}
	}
}

glib::wrapper! {
	/// Content of a drag of handheld rows: `text/uri-list`, produced on demand.
	pub struct HandheldFiles(ObjectSubclass<imp::HandheldFiles>) @extends gdk::ContentProvider;
}

impl HandheldFiles {
	/// Content for `items` (handheld files and folders) of window `w`.
	pub fn new(w: &Window, items: Vec<Item>) -> HandheldFiles {
		let p: HandheldFiles = glib::Object::new();
		*p.imp().window.borrow_mut() = Some(w.downgrade());
		*p.imp().items.borrow_mut() = items;
		p
	}
}

#[cfg(test)]
mod tests {
	use std::time::{Duration, SystemTime};

	#[test]
	fn prune_keeps_recent_drags() {
		let base = std::env::temp_dir().join(format!("nspire-dragout-{}", std::process::id()));
		for d in ["drag-old", "drag-new", "other"] {
			std::fs::create_dir_all(base.join(d).join("inner")).unwrap();
		}
		let hour_ago = SystemTime::now() - Duration::from_secs(7200);
		for d in ["drag-old", "other"] {
			std::fs::File::open(base.join(d))
				.unwrap()
				.set_modified(hour_ago)
				.unwrap();
		}
		super::prune(&base, super::KEEP);
		let left = |d: &str| base.join(d).exists();
		assert!(!left("drag-old") && left("drag-new") && left("other"));
		std::fs::remove_dir_all(&base).unwrap();
	}
}
