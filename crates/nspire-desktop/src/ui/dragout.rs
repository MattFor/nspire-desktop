//! Handheld files dragged out to the file manager (TI refuses these drags). The drop asks for `text/uri-list`;
//! only then are the files copied from the handheld, with the usual progress dialog, into a new folder under
//! `$XDG_RUNTIME_DIR/nspire-desktop`, and their URIs handed over. Drops inside the app never get here.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};

use super::window::{WeakWindow, Window};
use crate::model::transfer::{Item, Place};

const URI_LIST: &str = "text/uri-list";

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
				let base = glib::user_runtime_dir().join("nspire-desktop");
				// ponytail: copies stay until logout clears the runtime dir; the file manager copies them
				// after the drop returns, so they cannot be removed here.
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
