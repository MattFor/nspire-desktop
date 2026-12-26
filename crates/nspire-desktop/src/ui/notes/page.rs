//! The text of a Notes page: a text view that tells when it is drawn, as a new theme has no signal.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
	use std::cell::OnceCell;

	use super::*;

	#[derive(Default)]
	pub struct PageText {
		pub drawn: OnceCell<Box<dyn Fn()>>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for PageText {
		const NAME: &'static str = "NspireNotesText";
		type Type = super::PageText;
		type ParentType = gtk::TextView;
	}

	impl ObjectImpl for PageText {}

	impl WidgetImpl for PageText {
		fn snapshot(&self, snapshot: &gtk::Snapshot) {
			self.parent_snapshot(snapshot);
			if let Some(f) = self.drawn.get() {
				f();
			}
		}
	}

	impl TextViewImpl for PageText {}
}

glib::wrapper! {
	pub struct PageText(ObjectSubclass<imp::PageText>)
		@extends gtk::TextView, gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl PageText {
	/// Calls `f` after each drawing of `view`, a page's text.
	pub(super) fn connect_drawn(view: &gtk::TextView, f: impl Fn() + 'static) {
		if let Some(p) = view.downcast_ref::<PageText>() {
			let _ = p.imp().drawn.set(Box::new(f));
		}
	}
}
