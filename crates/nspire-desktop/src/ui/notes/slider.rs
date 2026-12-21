//! Sliders in the text of a Notes page. The control and its settings are in [`crate::ui::slider`].

use std::rc::Rc;

use gtk::prelude::*;
use nspire_doc::Edit;
use nspire_doc::apps::{Inline, Slider, slider_leaf, slider_of};
use nspire_doc::xml::Element;

use super::{Anchor, NotesView, Piece};
use crate::ui::slider::{self, Control};

impl NotesView {
	/// Insert ▸ Slider: Slider Settings for a new variable, then the slider at the cursor.
	pub fn insert_slider(&self) {
		let v = self.target();
		if !Rc::ptr_eq(&v.0, &self.0) {
			return v.insert_slider();
		}
		let Some(tab) = self.tab.upgrade().filter(|_| self.view.is_editable()) else {
			return;
		};
		self.flush();
		let weak = Rc::downgrade(&self.0);
		slider::ask_new(&tab, self.pane.problem, &self.sliders(), move |tab, s| {
			let Some(v) = weak.upgrade().map(NotesView).filter(|v| !v.detached.get()) else {
				return;
			};
			let s = Slider { place: [0.0; 2], ..s };
			let mut it = v.buffer.iter_at_mark(&v.buffer.get_insert());
			v.insert_slider_box(&mut it, slider_leaf(None, &s), s.clone());
			if let Some(c) = v.own_sliders().pop() {
				c.root.grab_focus();
			}
			v.pending
				.borrow_mut()
				.extend(slider::new_value(tab, v.pane.problem, &s));
			if v.store() {
				slider::tell_engine(tab, v.pane.problem, vec![s]);
			}
		});
	}

	/// The slider `s`, which is stored as `original`.
	pub(super) fn insert_slider_box(&self, it: &mut gtk::TextIter, original: Element, s: Slider) {
		let Some(tab) = self.tab.upgrade() else { return };
		let anchor = self.buffer.create_child_anchor(it);
		let (weak, at) = (Rc::downgrade(&self.0), anchor.clone());
		let store = move |delete: bool, more: Option<Edit>| {
			let Some(v) = weak.upgrade().map(NotesView).filter(|_| !at.is_deleted()) else {
				return false;
			};
			if delete {
				let mut start = v.buffer.iter_at_child_anchor(&at);
				let mut end = start;
				end.forward_char();
				v.buffer.delete(&mut start, &mut end);
				v.view.grab_focus();
			}
			v.pending.borrow_mut().extend(more);
			v.store()
		};
		let control = Control::new(&tab, self.pane, s, Some(Box::new(store)));
		self.view.add_child_at_anchor(&control.root, &anchor);
		self.anchors
			.borrow_mut()
			.push((anchor, Anchor::Slider { control, original }));
	}

	/// The sliders in the text of this part.
	pub(super) fn own_sliders(&self) -> Vec<Control> {
		let anchors = self.anchors.borrow();
		let sliders = anchors.iter().filter(|(at, _)| !at.is_deleted());
		sliders
			.filter_map(|(_, a)| match a {
				Anchor::Slider { control, .. } => Some(control.clone()),
				_ => None,
			})
			.collect()
	}

	/// The page's sliders.
	pub fn sliders(&self) -> Vec<Control> {
		self.parts().iter().flat_map(NotesView::own_sliders).collect()
	}
}

/// The leaf of the slider that `control` shows; `original` unchanged while they agree.
pub(super) fn piece(control: &Control, original: &Element) -> Piece {
	let s = control.state().1;
	let same = slider_of(original).as_ref() == Some(&s);
	Piece::Keep(Inline::Other(if same {
		original.clone()
	} else {
		slider_leaf(Some(original), &s)
	}))
}
