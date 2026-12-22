//! The question's text in its grey band, with the teacher's pictures between the lines.

use gtk::graphene;
use gtk::prelude::*;
use nspire_doc::apps::Question;
use nspire_doc::image::Image;

use crate::ui::editor::DocTab;
use crate::ui::notes::{image_size, texture};
use crate::ui::zoom::BASE;

/// Pictures shown in one question: a document can name any number.
const MAX_PICTURES: usize = 20;
/// The band's padding, left and right together.
const PADDING: i32 = 24;

/// The picture `name` of the document, `width` × `height` handheld pixels but not wider than the page; its name when
/// it cannot be read.
fn picture(tab: &DocTab, name: &str, (width, height): (u32, u32)) -> gtk::Widget {
	let doc = tab.doc.borrow();
	let Some(image) = doc.file(name).and_then(|f| Image::from_bmp(&f.data).ok()) else {
		let missing = gtk::Label::builder().label(format!("[{name}]")).wrap(true).xalign(0.0);
		return missing.css_classes(["dim-label"]).build().upcast();
	};
	let (w, h) = image_size(width, height);
	let fit = (f64::from(BASE.0 - PADDING) / f64::from(w)).min(1.0);
	let side = |v: i32| (f64::from(v) * fit).round().max(1.0) as i32;
	// Drawn at its place in the text first: a `gtk::Picture` keeps the shape of what it holds.
	let (w, h) = (side(w), side(h));
	let s = gtk::Snapshot::new();
	s.append_texture(&texture(&image), &graphene::Rect::new(0.0, 0.0, w as f32, h as f32));
	let p = gtk::Picture::new();
	p.set_paintable(s.to_paintable(Some(&graphene::Size::new(w as f32, h as f32))).as_ref());
	p.set_size_request(w, h);
	p.set_alternative_text(Some("Picture of the question"));
	// In a column alone it would grow to the page's width.
	let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
	row.append(&p);
	row.upcast()
}

/// The band, and the label of the text's first part.
pub(super) fn build(tab: &DocTab, q: &Question) -> (gtk::Box, gtk::Label) {
	let band = gtk::Box::new(gtk::Orientation::Vertical, 8);
	band.add_css_class("question-prompt");
	let text = |lines: &[&str]| {
		let l = gtk::Label::builder().label(lines.join("\n").trim_matches('\n'));
		l.wrap(true).xalign(0.0).selectable(true).build()
	};
	let lines: Vec<&str> = q.prompt.split('\n').collect();
	let mut first = None;
	let mut from = 0;
	let mut add = |to: usize| {
		let l = text(lines.get(from..to).unwrap_or_default());
		from = from.max(to);
		if first.is_none() || !l.label().is_empty() {
			band.append(&l);
			first.get_or_insert(l);
		}
	};
	for (line, image) in q.pictures.iter().take(MAX_PICTURES) {
		add((line + 1).min(lines.len()));
		band.append(&picture(tab, &image.name, image.shown_size()));
	}
	add(lines.len());
	(band, first.unwrap_or_default())
}
