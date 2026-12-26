//! The text of a shape on a Notes page (Insert ▸ Shape): a field whose characters have formats of their own.

use super::{MATH_FAMILY, NO_FILL, TextFormat, rgba, text_colour};
use crate::model::doc::ShapeRun;
use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use nspire_doc::apps::Font;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// The format of a character, and the format entry it came with.
type Look = (TextFormat, Option<u32>);

/// The field of a shape.
#[derive(Clone)]
pub(super) struct ShapeText(Rc<Inner>);

struct Inner {
	entry: gtk::Text,
	/// The mark before the text (Angle, Triangle, Circle).
	mark: Option<gtk::Label>,
	/// One for each character.
	looks: RefCell<Vec<Look>>,
	/// The page's format, for text in an empty shape.
	default: TextFormat,
	/// The format chosen for what is typed next at this place.
	next: Cell<Option<(usize, TextFormat)>>,
	/// The page is dark.
	dark: Cell<bool>,
}

impl ShapeText {
	/// Follows `entry`, which holds the text of `runs`.
	pub(super) fn new(
		entry: &gtk::Text,
		mark: Option<gtk::Label>,
		runs: &[ShapeRun],
		default: TextFormat,
		dark: bool,
	) -> Self {
		let looks = (runs.iter())
			.flat_map(|r| r.text.chars().map(|_| (r.format, r.id)))
			.collect();
		let t = Self(Rc::new(Inner {
			entry: entry.clone(),
			mark,
			looks: RefCell::new(looks),
			default,
			next: Cell::new(None),
			dark: Cell::new(dark),
		}));
		// The bindings have no methods for these two signals.
		let number = |v: &[glib::Value], i: usize| v[i].get::<u32>().unwrap_or(0) as usize;
		let weak = Rc::downgrade(&t.0);
		entry.buffer().connect_local("inserted-text", false, move |v| {
			let (at, n) = (number(v, 1), number(v, 3));
			if let Some(t) = weak.upgrade().map(ShapeText) {
				let at = at.min(t.0.looks.borrow().len());
				let look = match t.0.next.take() {
					Some((place, f)) if place == at => (f, None),
					_ => t.look_at(at),
				};
				t.0.looks.borrow_mut().splice(at..at, std::iter::repeat_n(look, n));
				t.draw();
			}
			None
		});
		let weak = Rc::downgrade(&t.0);
		entry.buffer().connect_local("deleted-text", false, move |v| {
			let (at, n) = (number(v, 1), number(v, 2));
			if let Some(t) = weak.upgrade().map(ShapeText) {
				let len = t.0.looks.borrow().len();
				t.0.looks.borrow_mut().drain(at.min(len)..at.saturating_add(n).min(len));
				t.draw();
			}
			None
		});
		t.draw();
		t
	}

	pub(super) fn entry(&self) -> &gtk::Text {
		&self.0.entry
	}

	/// The text, run by run of one format.
	pub(super) fn runs(&self) -> Vec<ShapeRun> {
		let mut runs: Vec<ShapeRun> = Vec::new();
		for (c, (format, id)) in self.0.entry.text().chars().zip(self.0.looks.borrow().iter()) {
			match runs.last_mut() {
				Some(r) if (r.format, r.id) == (*format, *id) => r.text.push(c),
				_ => runs.push(ShapeRun {
					text: c.into(),
					format: *format,
					id: *id,
				}),
			}
		}
		runs
	}

	/// The formats of the selected characters, or that of what is typed next.
	pub(super) fn formats(&self) -> Vec<TextFormat> {
		let range = self.selection();
		if !range.is_empty() {
			return self.0.looks.borrow()[range].iter().map(|l| l.0).collect();
		}
		vec![match self.0.next.get() {
			Some((at, f)) if at == range.start => f,
			_ => self.look_at(range.start).0,
		}]
	}

	/// The formats of all characters.
	pub(super) fn all_formats(&self) -> Vec<TextFormat> {
		self.0.looks.borrow().iter().map(|l| l.0).collect()
	}

	/// Changes the selected characters, all of them with `whole`; without a selection what is typed next.
	pub(super) fn change(&self, whole: bool, change: &dyn Fn(TextFormat) -> TextFormat) {
		let range = if whole {
			0..self.0.looks.borrow().len()
		} else {
			self.selection()
		};
		if range.is_empty() {
			if !whole {
				self.0.next.set(Some((range.start, change(self.formats()[0]))));
			}
			return;
		}
		for l in &mut self.0.looks.borrow_mut()[range] {
			l.0 = change(l.0);
		}
		self.draw();
	}

	fn selection(&self) -> Range<usize> {
		let len = self.0.looks.borrow().len();
		let place = |i: i32| usize::try_from(i).unwrap_or(0).min(len);
		match self.0.entry.selection_bounds() {
			Some((a, b)) => place(a.min(b))..place(a.max(b)),
			None => place(self.0.entry.position())..place(self.0.entry.position()),
		}
	}

	/// The format around a place: that of the character before it, else after it.
	fn look_at(&self, at: usize) -> Look {
		let looks = self.0.looks.borrow();
		let near = at.checked_sub(1).and_then(|i| looks.get(i)).or_else(|| looks.get(at));
		near.copied().unwrap_or((self.0.default, None))
	}

	/// Shows the text in its colours for a dark or a light page.
	pub(super) fn set_dark(&self, dark: bool) {
		self.0.dark.set(dark);
		self.draw();
	}

	fn draw(&self) {
		let dark = self.0.dark.get();
		let list = pango::AttrList::new();
		let mut at = 0;
		let runs = self.runs();
		for r in &runs {
			let end = at + u32::try_from(r.text.len()).unwrap_or(0);
			for mut a in attributes(&r.format, dark) {
				a.set_start_index(at);
				a.set_end_index(end);
				list.insert(a);
			}
			at = end;
		}
		let e = &self.0.entry;
		// The field's own width counts characters of the page's font.
		let layout = e.create_pango_layout(Some(&e.text()));
		layout.set_attributes(Some(&list));
		e.set_width_request(layout.pixel_size().0 + 1);
		e.set_attributes(Some(&list));
		if let Some(m) = &self.0.mark {
			// TI's mark has the look of the text where all of it has one.
			let first = runs.first().map_or(self.0.default, |r| r.format);
			let mut look = if runs.iter().all(|r| r.format == first) {
				first
			} else {
				self.0.default
			};
			(look.underline, look.strike) = (false, false);
			let list = pango::AttrList::new();
			attributes(&look, dark).into_iter().for_each(|a| list.insert(a));
			m.set_attributes(Some(&list));
		}
	}
}

fn scale(size: u16) -> f64 {
	f64::from(size) / f64::from(TextFormat::default().size)
}

/// The look of `f`, as the tags of the page's text give it.
fn attributes(f: &TextFormat, dark: bool) -> Vec<pango::Attribute> {
	let mut out: Vec<pango::Attribute> = Vec::new();
	if f.bold {
		out.push(pango::AttrInt::new_weight(pango::Weight::Bold).into());
	}
	if f.italic {
		out.push(pango::AttrInt::new_style(pango::Style::Italic).into());
	}
	if f.underline {
		out.push(pango::AttrInt::new_underline(pango::Underline::Single).into());
	}
	if f.strike {
		out.push(pango::AttrInt::new_strikethrough(true).into());
	}
	if f.subscript || f.superscript {
		let rise = if f.subscript { -3 } else { 4 };
		out.push(pango::AttrInt::new_rise(rise * pango::SCALE).into());
	}
	let small = if f.subscript || f.superscript { 0.75 } else { 1.0 };
	if small < 1.0 || f.size != TextFormat::default().size {
		out.push(pango::AttrFloat::new_scale(small * scale(f.size)).into());
	}
	if f.font == Font::Math {
		out.push(pango::AttrString::new_family(MATH_FAMILY).into());
	}
	let parts = |c: gdk::RGBA| [c.red(), c.green(), c.blue()].map(|v| (v * 65535.0) as u16);
	if f.fill != NO_FILL {
		let [r, g, b] = parts(rgba(f.fill));
		out.push(pango::AttrColor::new_background(r, g, b).into());
	}
	if let Some(c) = text_colour(f, dark) {
		let [r, g, b] = parts(c);
		out.push(pango::AttrColor::new_foreground(r, g, b).into());
	}
	out
}
