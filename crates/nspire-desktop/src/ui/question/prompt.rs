//! The question's text in its grey band, with the teacher's pictures between the lines.

use std::cell::{Cell, RefCell};

use gtk::prelude::*;
use gtk::{graphene, pango};
use nspire_doc::apps::{BLACK, Looks, NO_FILL, Question, TextFormat};
use nspire_doc::image::Image;

use crate::ui::editor::DocTab;
use crate::ui::graphs::is_dark;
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

/// `looks` as attributes; colours on a dark page are lighter, except on a fill, which keeps the teacher's.
fn attributes(looks: &Looks, dark: bool) -> pango::AttrList {
	let all = pango::AttrList::new();
	let colour = |rgb: u32| [16, 8, 0].map(|shift| ((rgb >> shift & 0xFF) * 0x101) as u16);
	for (at, f) in looks {
		let add = |mut a: pango::Attribute| {
			a.set_start_index(at.start as u32);
			a.set_end_index(at.end as u32);
			all.insert(a);
		};
		if f.bold {
			add(pango::AttrInt::new_weight(pango::Weight::Bold).upcast());
		}
		if f.italic {
			add(pango::AttrInt::new_style(pango::Style::Italic).upcast());
		}
		if f.underline {
			add(pango::AttrInt::new_underline(pango::Underline::Single).upcast());
		}
		if f.strike {
			add(pango::AttrInt::new_strikethrough(true).upcast());
		}
		let mut scale = f64::from(f.size) / f64::from(TextFormat::default().size);
		// As on a Notes page.
		if f.subscript || f.superscript {
			scale *= 0.75;
			add(pango::AttrInt::new_rise(if f.subscript { -3 } else { 4 } * pango::SCALE).upcast());
		}
		if scale != 1.0 {
			add(pango::AttrFloat::new_scale(scale).upcast());
		}
		let filled = f.fill != NO_FILL;
		if filled {
			let [r, g, b] = colour(f.fill);
			add(pango::AttrColor::new_background(r, g, b).upcast());
		}
		if f.color != BLACK || filled {
			let rgb = if f.color == BLACK { 0 } else { f.color };
			let [r, g, b] = colour(nspire_plot::page_colour(rgb, dark && !filled));
			add(pango::AttrColor::new_foreground(r, g, b).upcast());
		}
	}
	all
}

/// The labels whose text has looks of its own, with colours for a light or a dark page.
#[derive(Default)]
pub(super) struct Dressed {
	labels: RefCell<Vec<(gtk::Label, Looks)>>,
	dark: Cell<bool>,
}

impl Dressed {
	/// Draws the looks of a label's text.
	pub(super) fn add(&self, label: &gtk::Label, looks: Looks) {
		if !looks.is_empty() {
			label.set_attributes(Some(&attributes(&looks, self.dark.get())));
			self.labels.borrow_mut().push((label.clone(), looks));
		}
	}

	pub(super) fn is_empty(&self) -> bool {
		self.labels.borrow().is_empty()
	}

	/// The colours are those for the page as it is: light, dark or paper.
	pub(super) fn is_coloured(&self) -> bool {
		self.labels
			.borrow()
			.first()
			.is_none_or(|(l, _)| self.dark.get() == is_dark(&l.color()))
	}

	/// Gives the texts these colours.
	pub(super) fn recolour(&self) {
		if self.is_coloured() {
			return;
		}
		self.dark.set(!self.dark.get());
		for (l, looks) in self.labels.borrow().iter() {
			l.set_attributes(Some(&attributes(looks, self.dark.get())));
		}
	}
}

/// The band, and the label of the text's first part.
pub(super) fn build(tab: &DocTab, q: &Question, dressed: &Dressed) -> (gtk::Box, gtk::Label) {
	let band = gtk::Box::new(gtk::Orientation::Vertical, 8);
	band.add_css_class("question-prompt");
	let lines: Vec<&str> = q.prompt.split('\n').collect();
	let text = |from: usize, to: usize| {
		let part = lines.get(from..to).unwrap_or_default().join("\n");
		let shown = part.trim_matches('\n');
		let l = gtk::Label::builder().label(shown);
		let l = l.wrap(true).xalign(0.0).selectable(true).build();
		let before: usize = lines.iter().take(from).map(|l| l.len() + 1).sum();
		let start = before + part.len() - part.trim_start_matches('\n').len();
		let end = start + shown.len();
		let looks = q.looks.iter().filter(|(at, _)| at.start < end && at.end > start);
		dressed.add(
			&l,
			looks
				.map(|(at, f)| (at.start.max(start) - start..at.end.min(end) - start, *f))
				.collect(),
		);
		l
	};
	let mut first = None;
	let mut from = 0;
	let mut add = |to: usize| {
		let l = text(from, to);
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

#[cfg(test)]
mod tests {
	use nspire_doc::apps::{NO_FILL, TextFormat};

	use super::attributes;

	/// A mark in the teacher's yellow keeps its black text on a dark page; a blue word gets lighter there.
	#[test]
	fn a_text_on_a_fill_keeps_its_colour() {
		let format = |color: u32, fill: u32| TextFormat {
			color,
			fill,
			..TextFormat::default()
		};
		let looks = vec![(0..4, format(0, 0xFF_FF00)), (5..8, format(0xFF, NO_FILL))];
		let colours = |dark: bool| {
			let all = attributes(&looks, dark).attributes();
			let of = |kind| all.iter().filter(move |a| a.type_() == kind);
			let shown: Vec<String> = of(gtk::pango::AttrType::Foreground)
				.map(|a| a.downcast_ref::<gtk::pango::AttrColor>().unwrap().color().to_string())
				.collect();
			(shown, of(gtk::pango::AttrType::Background).count())
		};
		let (light, dark) = (colours(false), colours(true));
		assert_eq!(light, (vec!["#000000000000".into(), "#00000000ffff".into()], 1));
		assert_eq!((dark.0[0].as_str(), dark.1), ("#000000000000", 1));
		assert_ne!(dark.0[1], light.0[1]);
	}
}
