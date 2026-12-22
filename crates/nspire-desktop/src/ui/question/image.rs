//! The answer area of an image question: the picture, with a box or a button at each place to answer.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, graphene};
use nspire_doc::apps::{ImageQuestion, SpotKind};
use nspire_doc::image::Image;

use crate::ui::editor::DocTab;
use crate::ui::notes::{keep_xml_chars_in, texture};
use crate::ui::zoom::BASE;

/// The widgets of an image question.
pub(super) struct Picture {
	/// The picture under the places.
	pub root: gtk::Overlay,
	/// A button for each point.
	pub choices: Vec<gtk::CheckButton>,
	/// A box for each label.
	pub labels: Vec<gtk::Entry>,
}

/// The picture as wide as the page, and as high as it and its places need.
fn paintable(tab: &DocTab, q: &ImageQuestion) -> Option<gdk::Paintable> {
	let ends = q.spots.iter().map(|s| s.at).chain([q.at]).map(|at| at[1] + at[3]);
	let height = ends.fold(0.05, f64::max);
	let width = f64::from(BASE.0);
	let [x, y, w, h] = q.at.map(|v| (v * width) as f32);
	let s = gtk::Snapshot::new();
	let doc = tab.doc.borrow();
	let file = q.file.as_ref().and_then(|name| doc.file(name));
	if let Some(image) = file.and_then(|f| Image::from_bmp(&f.data).ok())
		&& w > 0.0
		&& h > 0.0
	{
		s.append_texture(&texture(&image), &graphene::Rect::new(x, y, w, h));
	}
	s.to_paintable(Some(&graphene::Size::new(width as f32, (height * width) as f32)))
}

/// The answer area of `q`.
pub(super) fn build(tab: &DocTab, q: &ImageQuestion, editable: bool) -> Picture {
	let picture = gtk::Picture::new();
	picture.set_paintable(paintable(tab, q).as_ref());
	picture.set_alternative_text(Some("Picture of the question"));
	let root = gtk::Overlay::builder().child(&picture).build();
	let mut choices: Vec<gtk::CheckButton> = Vec::new();
	let mut labels = Vec::new();
	let mut places: Vec<(gtk::Widget, [f64; 4])> = Vec::new();
	for s in &q.spots {
		let [x, y, w, h] = s.at;
		let (spot, at) = if q.kind == SpotKind::Label {
			let e = gtk::Entry::builder()
				.hexpand(true)
				.width_chars(1)
				.editable(editable)
				.build();
			keep_xml_chars_in(&e);
			e.update_property(&[gtk::accessible::Property::Label(&s.name)]);
			let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
			let letter = gtk::Label::new(Some(&s.name));
			letter.set_width_request((s.letter * f64::from(BASE.0)) as i32);
			row.append(&letter);
			row.append(&e);
			labels.push(e);
			(row.upcast::<gtk::Widget>(), [x - s.letter, y, w + s.letter, h])
		} else {
			let b = gtk::CheckButton::with_label(&s.name);
			if q.kind == SpotKind::One
				&& let Some(first) = choices.first()
			{
				b.set_group(Some(first));
			}
			b.set_sensitive(editable);
			choices.push(b.clone());
			// As wide as its letter needs: more would hide the picture.
			(b.upcast(), [x, y, 0.0, h])
		};
		spot.add_css_class("question-spot");
		root.add_overlay(&spot);
		places.push((spot, at));
	}
	let places = Rc::new(places);
	root.connect_get_child_position(move |root, child| {
		let (_, at) = places.iter().find(|(w, _)| w == child)?;
		let min = child.preferred_size().0;
		let [x, y, w, h] = at.map(|v| (v * f64::from(root.width())).round() as i32);
		Some(gdk::Rectangle::new(x, y, w.max(min.width()), h.max(min.height())))
	});
	Picture { root, choices, labels }
}
