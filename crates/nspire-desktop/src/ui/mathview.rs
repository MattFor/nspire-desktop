//! 2D math widgets drawn from `nspire-math`'s layout (Pango text runs, Cairo strokes for fraction bars, radicals
//! and tall brackets): [`MathView`] shows an expression, [`MathEdit`] is the structural entry line and math box
//! editor over `nspire_math::edit`, and [`template_palette`] is Utilities ▸ Math Templates.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, pango};
use nspire_math::MathNode;
use nspire_math::edit::{Caret, Editor, Elem, Kind, Row, Tpl, Wizard};
use nspire_math::layout::{FontMetrics, Item, Layout, TextExtent, TextStyle};

use super::im::Im;

/// Space around the drawing, in pixels.
const PAD: f64 = 2.0;

/// The narrowest a shrinkable view gets, in pixels.
const SHRUNK_WIDTH: i32 = 48;

mod imp {
	use std::cell::{Cell, OnceCell, RefCell};
	use std::collections::BTreeSet;
	use std::rc::Rc;
	use std::sync::OnceLock;

	use glib::subclass::Signal;

	use super::*;

	#[derive(Default)]
	pub struct MathView {
		pub node: RefCell<Option<MathNode>>,
		pub layout: RefCell<Option<Rc<Layout>>>,
		/// May be narrower than the expression: the rest is cut off ([`super::MathView::set_shrinkable`]).
		pub shrink: Cell<bool>,
		/// How wide a line may be, for an expression that wraps.
		pub wrap: Cell<Option<i32>>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for MathView {
		const NAME: &'static str = "NspireMathView";
		type Type = super::MathView;
		type ParentType = gtk::Widget;
	}

	impl ObjectImpl for MathView {}

	impl WidgetImpl for MathView {
		fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
			let l = self.obj().layout();
			if orientation == gtk::Orientation::Horizontal {
				let w = (l.width + 2.0 * PAD).ceil() as i32;
				(if self.shrink.get() { w.min(SHRUNK_WIDTH) } else { w }, w, -1, -1)
			} else {
				let h = (l.ascent + l.descent + 2.0 * PAD).ceil() as i32;
				let base = (l.ascent + PAD).round() as i32;
				(h, h, base, base)
			}
		}

		fn snapshot(&self, snapshot: &gtk::Snapshot) {
			let obj = self.obj();
			let l = obj.layout();
			draw(
				obj.upcast_ref(),
				snapshot,
				&l,
				PAD,
				baseline_y(obj.upcast_ref(), &l),
				Look::Text,
			);
		}
	}

	pub struct MathEdit {
		pub editor: RefCell<Editor>,
		pub layout: RefCell<Option<Layout>>,
		pub editable: Cell<bool>,
		/// The text last set from outside, returned as it is until the first edit (lossless saving).
		pub loaded: RefCell<Option<String>>,
		/// What it holds was entered and runs: what is put in next starts a new line.
		pub entered: Cell<bool>,
		/// How far the drawing is scrolled left to keep the caret in view.
		pub scroll: Cell<f64>,
		/// A palette icon: a fixed cell, the template shrunk to fit and its fields drawn solid.
		pub icon: Cell<bool>,
		/// The field look the cached icon layout was made with (`set_faint_fields`).
		pub faint: Cell<bool>,
		/// Dead keys, Compose and input methods.
		pub im: OnceCell<Im>,
		/// How wide a line may be, for an expression that wraps.
		pub wrap: Cell<Option<i32>>,
		/// The names that hold a value, as [`nspire_math::name_key`] gives them: they are bold.
		pub known: RefCell<Rc<BTreeSet<String>>>,
	}

	impl Default for MathEdit {
		fn default() -> Self {
			MathEdit {
				editor: RefCell::default(),
				layout: RefCell::default(),
				editable: Cell::new(true),
				loaded: RefCell::default(),
				entered: Cell::new(false),
				scroll: Cell::new(0.0),
				icon: Cell::new(false),
				faint: Cell::new(false),
				im: OnceCell::new(),
				wrap: Cell::new(None),
				known: RefCell::default(),
			}
		}
	}

	#[glib::object_subclass]
	impl ObjectSubclass for MathEdit {
		const NAME: &'static str = "NspireMathEdit";
		type Type = super::MathEdit;
		type ParentType = gtk::Widget;

		fn class_init(klass: &mut Self::Class) {
			// Themed like a text entry.
			klass.set_css_name("entry");
			klass.set_accessible_role(gtk::AccessibleRole::TextBox);
		}
	}

	impl ObjectImpl for MathEdit {
		fn signals() -> &'static [Signal] {
			static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
			SIGNALS.get_or_init(|| vec![Signal::builder("activate").build(), Signal::builder("changed").build()])
		}

		fn constructed(&self) {
			self.parent_constructed();
			let obj = self.obj();
			obj.set_focusable(true);
			obj.set_focus_on_click(true);
			obj.set_cursor_from_name(Some("text"));
			obj.connect_controllers();
		}
	}

	impl WidgetImpl for MathEdit {
		fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
			let obj = self.obj();
			if self.icon.get() {
				let (w, h) = icon_cell(obj.upcast_ref());
				let n = if orientation == gtk::Orientation::Horizontal {
					w
				} else {
					h
				} as i32;
				return (n, n, -1, -1);
			}
			let l = obj.layout();
			if orientation == gtk::Orientation::Horizontal {
				// A field is at least two characters wide. One that expands (the entry line) scrolls instead of
				// widening the page; a math box grows with its content.
				let least = if self.editable.get() {
					font_px(obj.upcast_ref()) * 1.2
				} else {
					0.0
				};
				let w = (l.width.max(least) + 2.0 * PAD + 1.0).ceil() as i32;
				let min = if obj.hexpands() { w.min(48) } else { w };
				(min, w, -1, -1)
			} else {
				let h = (l.ascent + l.descent + 2.0 * PAD).ceil() as i32;
				let base = (l.ascent + PAD).round() as i32;
				(h, h, base, base)
			}
		}

		fn snapshot(&self, snapshot: &gtk::Snapshot) {
			let obj = self.obj();
			let l = obj.layout();
			if self.icon.get() {
				let (width, height) = (f64::from(obj.width()), f64::from(obj.height()));
				let top = (height - l.ascent - l.descent) / 2.0 + l.ascent;
				draw(
					obj.upcast_ref(),
					snapshot,
					&l,
					(width - l.width) / 2.0,
					top,
					if self.faint.get() { Look::Faint } else { Look::Icon },
				);
				return;
			}
			let own = self.editor.borrow();
			let composed = obj.composed(&own);
			let editor = composed.as_ref().unwrap_or(&own);
			let top = baseline_y(obj.upcast_ref(), &l);
			let (width, height) = (f64::from(obj.width()), f64::from(obj.height()));
			let caret = l.carets.iter().find(|c| c.at == *editor.caret());
			let room = width - 2.0 * PAD - 1.0;
			let mark = font_px(obj.upcast_ref()) * 0.3;
			let scroll = caret.map_or(0.0, |c| scrolled(self.scroll.get(), c.x, l.width, room, mark));
			self.scroll.set(scroll);
			// TI's ◀ and ▶ stand where the expression goes on past the field's ends.
			let (before, after) = (scroll > 0.0, scroll < l.width - room);
			let color = obj.color();
			let (from, to) = (
				if before { mark + PAD } else { 0.0 },
				if after { width - mark - PAD } else { width },
			);
			snapshot.push_clip(&graphene::Rect::new(
				from as f32,
				0.0,
				(to - from).max(0.0) as f32,
				height as f32,
			));
			let x0 = PAD - scroll;
			if let Some((a, b)) = editor.selection() {
				let mut shade = color;
				shade.set_alpha(color.alpha() * 0.25);
				let stops: Vec<_> = l
					.carets
					.iter()
					.filter(|c| c.at.path == editor.caret().path && (a..=b).contains(&c.at.pos))
					.collect();
				// One for each line: all but the last reach to the right end.
				let mut lines = stops.chunk_by(|c, d| c.top == d.top).peekable();
				while let Some(line) = lines.next() {
					let (s, e) = (line[0], line[line.len() - 1]);
					let end = if lines.peek().is_some() { l.width } else { e.x };
					snapshot.append_color(
						&shade,
						&graphene::Rect::new(
							(x0 + s.x) as f32,
							(top + s.top) as f32,
							(end - s.x) as f32,
							(s.bottom - s.top) as f32,
						),
					);
				}
			}
			draw(obj.upcast_ref(), snapshot, &l, x0, top, Look::Text);
			// TI shows the empty entry line as a field while a history item has the keyboard, and so an empty math box.
			let field = || ["calc-entry", "math-input"].iter().any(|c| obj.has_css_class(c));
			if editor.row().is_empty() && !obj.is_focus() && field() {
				let em = font_px(obj.upcast_ref());
				let cr = snapshot.append_cairo(&graphene::Rect::new(0.0, 0.0, width as f32, height as f32));
				cr.set_source_rgba(
					f64::from(color.red()),
					f64::from(color.green()),
					f64::from(color.blue()),
					f64::from(color.alpha()),
				);
				cr.set_line_width(1.0);
				cr.set_dash(&DASH, 0.0);
				cr.rectangle(
					PAD + 0.5,
					(top - em * 0.77).round() + 0.5,
					(em * 0.65).round(),
					(em * 0.95).round(),
				);
				let _ = cr.stroke();
			}
			if let Some(c) = caret.filter(|_| obj.has_focus()) {
				snapshot.append_color(
					&color,
					&graphene::Rect::new((x0 + c.x) as f32, (top + c.top) as f32, 1.0, (c.bottom - c.top) as f32),
				);
				if let Some(im) = self.im.get() {
					im.set_place(x0 + c.x, top + c.top, c.bottom - c.top);
					// The text being composed is underlined, as in a text entry.
					let from = c.at.pos.checked_sub(im.preedit().chars().count());
					let start = l
						.carets
						.iter()
						.find(|s| s.at.path == c.at.path && Some(s.at.pos) == from);
					if let Some(s) = start.filter(|_| composed.is_some()) {
						snapshot.append_color(
							&color,
							&graphene::Rect::new(
								(x0 + s.x) as f32,
								(top + c.bottom - 1.0) as f32,
								(c.x - s.x) as f32,
								1.0,
							),
						);
					}
				}
			}
			snapshot.pop();
			if before || after {
				let cr = snapshot.append_cairo(&graphene::Rect::new(0.0, 0.0, width as f32, height as f32));
				cr.set_source_rgba(
					f64::from(color.red()),
					f64::from(color.green()),
					f64::from(color.blue()),
					f64::from(color.alpha()),
				);
				for (shown, base, tip) in [(before, mark, 0.0), (after, width - mark, width)] {
					if shown {
						cr.move_to(base, height / 2.0 - mark);
						cr.line_to(tip, height / 2.0);
						cr.line_to(base, height / 2.0 + mark);
						cr.close_path();
						let _ = cr.fill();
					}
				}
			}
		}
	}
}

/// How far a field of `room` px is scrolled to show the caret at `x` in an expression `width` wide: as little as
/// possible from `now`, clear of the `mark` px at an end where the expression goes on.
fn scrolled(now: f64, x: f64, width: f64, room: f64, mark: f64) -> f64 {
	let max = (width - room).max(0.0);
	now.clamp(0.0, max)
		.min(x - mark - PAD)
		.max(x - room + mark + PAD)
		.clamp(0.0, max)
}

/// Where the baseline of `l` goes in `w`.
fn baseline_y(w: &gtk::Widget, l: &Layout) -> f64 {
	match w.baseline() {
		b if b >= 0 => f64::from(b),
		_ => l.ascent + PAD,
	}
}

/// The dashes of TI's empty fields.
const DASH: [f64; 2] = [3.0, 2.0];

/// How an expression is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
	/// On a page: empty fields are dashed boxes.
	Text,
	/// A palette icon: bold text, straight strokes on whole pixels, so its small boxes keep sharp edges.
	Icon,
	/// A palette icon with faint outlines for fields.
	Faint,
}

/// Draw `l` with its baseline at (`x0`, `top`) in `w`'s colour; dim strokes are faint.
fn draw(w: &gtk::Widget, snapshot: &gtk::Snapshot, l: &Layout, x0: f64, top: f64, look: Look) {
	let icon = look == Look::Icon;
	let color = w.color();
	let mut strokes = Vec::new();
	let shown = f64::from(w.width()) - x0;
	for item in &l.items {
		match item {
			// Past the widget's end: a result can have thousands of digits.
			Item::Text { x, .. } if *x > shown => {}
			Item::Text {
				x,
				y,
				text,
				size,
				style,
			} => {
				let pl = text_layout(w, text, *style, *size, icon);
				let base = f64::from(pl.baseline()) / f64::from(pango::SCALE);
				snapshot.save();
				snapshot.translate(&graphene::Point::new((x0 + x) as f32, (top + y - base) as f32));
				snapshot.append_layout(&pl, &color);
				snapshot.restore();
			}
			Item::Line { from, to, width } => strokes.push((vec![*from, *to], *width, false)),
			Item::Polyline { points, width, dim } => strokes.push((points.clone(), *width, *dim)),
		}
	}
	if strokes.is_empty() {
		return;
	}
	let (width, height) = (f64::from(w.width()), f64::from(w.height()));
	let cr = snapshot.append_cairo(&graphene::Rect::new(0.0, 0.0, width as f32, height as f32));
	for (points, lw, dim) in strokes {
		let field = points.first() == points.last();
		// Faint, but still readable on a dark background.
		let alpha = if dim || (field && look == Look::Faint) {
			0.6
		} else {
			1.0
		};
		cr.set_dash(if field && look == Look::Text { &DASH } else { &[] }, 0.0);
		cr.set_source_rgba(
			f64::from(color.red()),
			f64::from(color.green()),
			f64::from(color.blue()),
			f64::from(color.alpha()) * alpha,
		);
		let lw = if icon { lw.round().max(1.0) } else { lw.max(1.0) };
		let straight = (icon || field) && points.windows(2).all(|p| p[0].0 == p[1].0 || p[0].1 == p[1].1);
		// An odd width is centred on a pixel, an even one on a pixel edge.
		let off = if lw % 2.0 == 1.0 { 0.5 } else { 0.0 };
		let snap = |v: f64| if straight { (v - off).round() + off } else { v };
		cr.set_line_width(lw);
		for (i, (x, y)) in points.iter().enumerate() {
			let (x, y) = (snap(x0 + x), snap(top + y));
			if i == 0 {
				cr.move_to(x, y);
			} else {
				cr.line_to(x, y);
			}
		}
		if straight && points.first() == points.last() {
			cr.close_path();
		}
		let _ = cr.stroke();
	}
}

fn font_px(w: &gtk::Widget) -> f64 {
	let desc = w.pango_context().font_description().unwrap_or_default();
	let size = f64::from(desc.size()) / f64::from(pango::SCALE);
	let px = if desc.is_size_absolute() {
		size
	} else {
		size * 96.0 / 72.0
	};
	if px > 1.0 { px * 1.15 } else { 16.0 }
}

/// Width and height of a palette icon's cell.
fn icon_cell(w: &gtk::Widget) -> (f64, f64) {
	let px = font_px(w);
	((px * 2.8).round(), (px * 2.6).round())
}

fn text_layout(w: &gtk::Widget, text: &str, style: TextStyle, size: f64, bold: bool) -> pango::Layout {
	let pl = w.create_pango_layout(Some(text));
	let mut desc = pango::FontDescription::from_string("Serif");
	desc.set_absolute_size(size * f64::from(pango::SCALE));
	if style.italic {
		desc.set_style(pango::Style::Italic);
	}
	if bold || style.bold {
		desc.set_weight(pango::Weight::Bold);
	}
	pl.set_font_description(Some(&desc));
	pl
}

/// Text measures for one layout. The editor measures character by character: each is measured once.
struct Metrics<'a> {
	widget: &'a gtk::Widget,
	/// Icons are bold.
	bold: bool,
	known: Rc<BTreeSet<String>>,
	seen: RefCell<HashMap<(String, bool, bool, u64), TextExtent>>,
}

impl Metrics<'_> {
	fn new(widget: &gtk::Widget, bold: bool) -> Metrics<'_> {
		Metrics {
			widget,
			bold,
			known: Rc::default(),
			seen: RefCell::default(),
		}
	}
}

impl FontMetrics for Metrics<'_> {
	fn measure(&self, text: &str, style: TextStyle, size: f64) -> TextExtent {
		*self
			.seen
			.borrow_mut()
			.entry((text.to_owned(), style.italic, style.bold, size.to_bits()))
			.or_insert_with(|| {
				let pl = text_layout(self.widget, text, style, size, self.bold);
				let (_, logical) = pl.pixel_extents();
				let base = f64::from(pl.baseline()) / f64::from(pango::SCALE);
				TextExtent {
					width: f64::from(logical.width()),
					ascent: base - f64::from(logical.y()),
					descent: f64::from(logical.y() + logical.height()) - base,
				}
			})
	}

	fn known(&self, name: &str) -> bool {
		self.known.contains(&nspire_math::name_key(name))
	}
}

glib::wrapper! {
	/// An expression drawn in 2D.
	pub struct MathView(ObjectSubclass<imp::MathView>)
		@extends gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for MathView {
	fn default() -> Self {
		glib::Object::new()
	}
}

impl MathView {
	/// A view of `node` (empty for `None`).
	pub fn new(node: Option<&MathNode>) -> MathView {
		let v = MathView::default();
		v.set_node(node);
		v
	}

	/// Let the view be narrower than its expression, which it then cuts off at the right: one long expression in a
	/// row must not widen every row past the pane.
	pub fn set_shrinkable(&self) {
		self.imp().shrink.set(true);
		self.set_overflow(gtk::Overflow::Hidden);
		self.queue_resize();
	}

	/// Go on in the next line where the expression is wider than `width`; `None` keeps it on one line.
	pub fn set_wrap(&self, width: Option<i32>) {
		if self.imp().wrap.replace(width) != width {
			self.imp().layout.borrow_mut().take();
			self.queue_resize();
		}
	}

	/// Show another expression.
	pub fn set_node(&self, node: Option<&MathNode>) {
		let label = node.map(nspire_math::to_linear).unwrap_or_default();
		self.update_property(&[gtk::accessible::Property::Label(&label)]);
		self.set_tooltip_text(None);
		*self.imp().node.borrow_mut() = node.cloned();
		self.imp().layout.borrow_mut().take();
		self.queue_resize();
	}

	/// The expression shown.
	pub fn node(&self) -> Option<MathNode> {
		self.imp().node.borrow().clone()
	}

	fn layout(&self) -> Rc<Layout> {
		if let Some(l) = self.imp().layout.borrow().as_ref() {
			return l.clone();
		}
		let w: &gtk::Widget = self.upcast_ref();
		let l = Rc::new(match self.imp().node.borrow().as_ref() {
			Some(n) => {
				let width = self.imp().wrap.get().map(|w| f64::from(w) - 2.0 * PAD);
				nspire_math::layout::layout_lines(n, &Metrics::new(w, false), font_px(w), width)
			}
			None => Layout::default(),
		});
		*self.imp().layout.borrow_mut() = Some(l.clone());
		l
	}
}

glib::wrapper! {
	/// A structural 2D math field: the Calculator's entry line and Notes math boxes. Keys follow TI (`/` makes a
	/// fraction, `^` an exponent, `(` paired brackets, Ctrl+/ an empty fraction, arrows and Tab between fields,
	/// Up and Down between rows of a template, Shift+arrows select, Ctrl+X/C/V cut, copy and paste linear text,
	/// Alt+Enter and Shift+Enter add a matrix row or column). Enter emits `activate`; edits emit `changed`.
	pub struct MathEdit(ObjectSubclass<imp::MathEdit>)
		@extends gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for MathEdit {
	fn default() -> Self {
		glib::Object::new()
	}
}

thread_local! {
	static FOCUSED: RefCell<glib::WeakRef<MathEdit>> = RefCell::default();
}

/// The math field that last had the keyboard, while it exists.
pub fn last_focused() -> Option<MathEdit> {
	FOCUSED.with(|f| f.borrow().upgrade())
}

impl MathEdit {
	/// An empty field.
	pub fn new() -> MathEdit {
		MathEdit::default()
	}

	/// A palette icon that only shows `row`.
	pub(crate) fn display(row: Row) -> MathEdit {
		let e = MathEdit::new();
		e.imp().icon.set(true);
		e.imp().editor.borrow_mut().insert(row);
		e.set_editable(false);
		e.set_focusable(false);
		e.set_can_target(false);
		e.add_css_class("template-icon");
		e
	}

	/// A read-only expression that scrolls when it is wider than its place: a Calculator history item. The caret
	/// starts before it, so its beginning shows.
	pub(crate) fn item(text: &str) -> MathEdit {
		let e = MathEdit::new();
		e.set_text(text);
		e.edit(Editor::home);
		e.set_editable(false);
		e.set_hexpand(true);
		e.add_css_class("calc-item");
		e.update_property(&[
			gtk::accessible::Property::Label(text),
			gtk::accessible::Property::ReadOnly(true),
		]);
		e
	}

	fn connect_controllers(&self) {
		let keys = super::keypad::controller();
		let weak = self.downgrade();
		keys.connect_key_pressed(move |k, key, _, state| match weak.upgrade() {
			Some(e) if e.is_editable() && e.imp().im.get().is_some_and(|im| im.takes(k)) => glib::Propagation::Stop,
			Some(e) => e.key(key, state),
			None => glib::Propagation::Proceed,
		});
		let weak = self.downgrade();
		let shown = move || {
			if let Some(e) = weak.upgrade() {
				e.imp().layout.borrow_mut().take();
				e.queue_resize();
			}
		};
		let _ = self.imp().im.set(Im::new(self, &keys, Some(Box::new(shown))));
		self.add_controller(keys);
		let click = gtk::GestureClick::new();
		let weak = self.downgrade();
		click.connect_pressed(move |g, n, x, y| {
			// The text view behind a math box would take the keyboard back.
			g.set_state(gtk::EventSequenceState::Claimed);
			if let Some(e) = weak.upgrade() {
				e.end_composing();
				e.grab_focus();
				if n == 3 {
					e.edit(Editor::select_all);
				} else if let Some(c) = e.caret_at(x, y) {
					e.edit(|ed| ed.set_caret(c));
				}
			}
		});
		self.add_controller(click.clone());
		// A drag selects.
		let drag = gtk::GestureDrag::new();
		let from: Rc<RefCell<Option<Caret>>> = Rc::default();
		let (weak, start) = (self.downgrade(), from.clone());
		drag.connect_drag_begin(move |_, x, y| {
			*start.borrow_mut() = weak.upgrade().and_then(|e| e.caret_at(x, y));
		});
		let weak = self.downgrade();
		drag.connect_drag_update(move |g, dx, dy| {
			let (Some(e), Some((x, y))) = (weak.upgrade(), g.start_point()) else {
				return;
			};
			if let (Some(a), Some(b)) = (from.borrow().as_ref(), e.caret_at(x + dx, y + dy)) {
				g.set_state(gtk::EventSequenceState::Claimed);
				e.edit(|ed| ed.select(a, &b));
			}
		});
		self.add_controller(drag.clone());
		// Else the claim of the click cancels the drag.
		drag.group_with(&click);
		let focus = gtk::EventControllerFocus::new();
		let weak = self.downgrade();
		focus.connect_enter(move |_| {
			if let Some(e) = weak.upgrade() {
				FOCUSED.with(|f| f.borrow().set(Some(&e)));
				e.queue_draw();
			}
		});
		let weak = self.downgrade();
		focus.connect_leave(move |_| {
			if let Some(e) = weak.upgrade() {
				e.queue_draw();
			}
		});
		self.add_controller(focus);
	}

	fn layout(&self) -> Layout {
		let faint = FAINT_FIELDS.get();
		let stale = self.imp().icon.get() && self.imp().faint.get() != faint;
		if let Some(l) = self.imp().layout.borrow().as_ref().filter(|_| !stale) {
			return l.clone();
		}
		let w: &gtk::Widget = self.upcast_ref();
		let row = {
			let own = self.imp().editor.borrow();
			self.composed(&own).as_ref().unwrap_or(&own).row().clone()
		};
		let l = if self.imp().icon.get() {
			self.imp().faint.set(faint);
			// The earlier look: the entry line's faint fields and regular text.
			let lay = |size| {
				if faint {
					nspire_math::layout::layout_edit(&row, &Metrics::new(w, false), size)
				} else {
					nspire_math::layout::layout_icon(&row, &Metrics::new(w, true), size)
				}
			};
			// Lay a large template out again at a smaller size until it fits the cell.
			let (cw, ch) = icon_cell(w);
			let mut size = font_px(w) * 1.1;
			let mut l = lay(size);
			for _ in 0..3 {
				let fit = ((cw - 2.0 * PAD) / l.width).min((ch - 2.0 * PAD) / (l.ascent + l.descent));
				if fit >= 1.0 {
					break;
				}
				size *= fit * 0.98;
				l = lay(size);
			}
			l
		} else {
			let width = self.imp().wrap.get().map(|w| f64::from(w) - 2.0 * PAD - 1.0);
			let mut metrics = Metrics::new(w, false);
			metrics.known = self.imp().known.borrow().clone();
			nspire_math::layout::layout_edit_lines(&row, &metrics, font_px(w), width)
		};
		*self.imp().layout.borrow_mut() = Some(l.clone());
		l
	}

	/// The names that hold a value are bold here.
	pub fn set_known(&self, names: &Rc<BTreeSet<String>>) {
		if self.imp().known.replace(names.clone()) != *names {
			self.imp().layout.borrow_mut().take();
			self.queue_resize();
		}
	}

	/// `own` with the text that is being composed at its caret, while there is some: what the field shows.
	fn composed(&self, own: &Editor) -> Option<Editor> {
		let text = self.imp().im.get().map(Im::preedit).filter(|t| !t.is_empty())?;
		let mut e = own.clone();
		e.insert(text.chars().map(Elem::Char).collect());
		Some(e)
	}

	/// Whether an input method or a dead key composes text here: the keys then belong to it.
	pub fn composes(&self) -> bool {
		self.imp().im.get().is_some_and(Im::composes)
	}

	fn end_composing(&self) {
		if let Some(im) = self.imp().im.get() {
			im.reset();
		}
	}

	/// Run an editor operation; an edit ends the loaded text and emits `changed`.
	pub fn edit<R>(&self, f: impl FnOnce(&mut Editor) -> R) -> R {
		let imp = self.imp();
		imp.entered.set(false);
		let (r, changed) = {
			let mut ed = imp.editor.borrow_mut();
			let before = ed.row().clone();
			let r = f(&mut ed);
			let changed = *ed.row() != before;
			(r, changed)
		};
		if changed {
			imp.loaded.borrow_mut().take();
			imp.layout.borrow_mut().take();
			self.queue_resize();
			self.emit_by_name::<()>("changed", &[]);
		}
		self.queue_draw();
		r
	}

	/// An edit that puts something in: after [`MathEdit::set_entered`] it starts a new line.
	pub fn put<R>(&self, f: impl FnOnce(&mut Editor) -> R) -> R {
		let entered = self.imp().entered.get();
		self.edit(|e| {
			if entered {
				*e = Editor::default();
			}
			f(e)
		})
	}

	/// What the field holds was entered and runs. It stays in sight until something is put in; a move of the caret or
	/// a deletion goes on with it.
	pub fn set_entered(&self) {
		self.imp().entered.set(true);
	}

	/// Whether nothing was put in and the caret stayed since [`MathEdit::set_entered`].
	pub fn is_entered(&self) -> bool {
		self.imp().entered.get()
	}

	pub(crate) fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		use gdk::Key;
		use glib::Propagation::{Proceed, Stop};
		let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
		let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
		let alt = state.contains(gdk::ModifierType::ALT_MASK);
		let editable = self.is_editable();
		let handled = match key {
			Key::Return | Key::KP_Enter => {
				let matrix = editable
					&& ((alt && self.edit(Editor::add_matrix_row)) || (shift && self.edit(Editor::add_matrix_column)));
				if !matrix {
					self.emit_activate();
				}
				true
			}
			Key::a | Key::A if ctrl => {
				self.edit(Editor::select_all);
				true
			}
			Key::c | Key::C if ctrl => {
				self.copy_clipboard(false);
				true
			}
			Key::x | Key::X if ctrl => {
				self.copy_clipboard(editable);
				true
			}
			Key::v | Key::V if ctrl && editable => {
				self.paste_clipboard();
				true
			}
			// TI's Ctrl+÷: an empty fraction.
			Key::slash | Key::KP_Divide if ctrl && editable => {
				self.put(|e| e.insert(vec![Elem::Tpl(Tpl::empty(Kind::Fraction, 2))]));
				true
			}
			_ if ctrl || alt => false,
			Key::Left | Key::KP_Left => {
				self.edit(|e| e.left(shift));
				true
			}
			Key::Right | Key::KP_Right => {
				self.edit(|e| e.right(shift));
				true
			}
			Key::Up | Key::KP_Up => self.edit(|e| e.vertical(true)),
			Key::Down | Key::KP_Down => self.edit(|e| e.vertical(false)),
			Key::Home | Key::KP_Home | Key::End | Key::KP_End if shift => {
				self.edit(|e| e.select_to(matches!(key, Key::End | Key::KP_End)));
				true
			}
			Key::Home | Key::KP_Home => {
				self.edit(Editor::home);
				true
			}
			Key::End | Key::KP_End => {
				self.edit(Editor::end);
				true
			}
			Key::Tab | Key::KP_Tab | Key::ISO_Left_Tab => self.edit(|e| e.tab(shift)),
			Key::BackSpace if editable => {
				self.edit(Editor::backspace);
				true
			}
			Key::Delete | Key::KP_Delete if editable => {
				self.edit(Editor::delete);
				true
			}
			_ => match key.to_unicode().filter(|c| !c.is_control()) {
				Some(c) if editable => {
					self.put(|e| e.type_char(c));
					true
				}
				_ => false,
			},
		};
		if handled { Stop } else { Proceed }
	}

	/// The caret position nearest to a point of the widget.
	fn caret_at(&self, x: f64, y: f64) -> Option<Caret> {
		let l = self.layout();
		let lx = x - PAD + self.imp().scroll.get();
		let ly = y - baseline_y(self.upcast_ref(), &l);
		nspire_math::layout::caret_at(&l.carets, lx, ly)
	}

	/// Put the caret on the line above or below (`down`) of an expression that wraps; `false` when there is none.
	pub fn step_line(&self, down: bool) -> bool {
		let at = self.imp().editor.borrow().caret().clone();
		let to = nspire_math::layout::caret_on_next_line(&self.layout().carets, &at, down);
		to.map(|c| self.edit(|e| e.set_caret(c))).is_some()
	}

	fn copy_clipboard(&self, cut: bool) {
		let text = if cut {
			self.edit(Editor::cut)
		} else {
			self.imp().editor.borrow().copy()
		};
		if let Some(t) = text {
			self.clipboard().set_text(&t);
		}
	}

	fn paste_clipboard(&self) {
		let weak = self.downgrade();
		self.clipboard().read_text_async(None::<&gio::Cancellable>, move |r| {
			if let (Some(e), Ok(Some(text))) = (weak.upgrade(), r) {
				e.insert_text(&text);
			}
		});
	}

	/// The field as linear text: what was set, until the first edit; then the editor's text.
	pub fn text(&self) -> String {
		match self.imp().loaded.borrow().as_ref() {
			Some(t) => t.clone(),
			None => self.imp().editor.borrow().text(),
		}
	}

	/// As [`MathEdit::text`], but an edited field has every template spelled out, as TI's boxes have them.
	pub fn template_text(&self) -> String {
		match self.imp().loaded.borrow().as_ref() {
			Some(t) => t.clone(),
			None => self.imp().editor.borrow().template_text(),
		}
	}

	/// Replace the contents with linear text (in 2D where it parses), the caret at the end.
	pub fn set_text(&self, text: &str) {
		self.end_composing();
		*self.imp().editor.borrow_mut() = Editor::from_text(text);
		*self.imp().loaded.borrow_mut() = Some(text.to_owned());
		self.imp().entered.set(false);
		self.imp().layout.borrow_mut().take();
		self.queue_resize();
	}

	/// Put the caret at a position of the top row; `-1` is the end.
	pub fn set_position(&self, pos: i32) {
		self.edit(|e| match usize::try_from(pos) {
			Ok(p) => e.set_caret(Caret {
				path: Vec::new(),
				pos: p,
			}),
			Err(_) => e.end(),
		});
	}

	/// Insert linear text at the caret as a paste does (a name, a unit, a history entry). Nothing when read-only.
	pub fn insert_text(&self, text: &str) {
		if self.is_editable() {
			// A document cannot hold a form feed or most control characters.
			let text: String = text.chars().filter(|&c| nspire_doc::xml::is_xml_char(c)).collect();
			self.put(|e| e.paste(&text));
		}
	}

	/// Insert a Math Templates entry at the caret, the caret in field `start`. Nothing when read-only.
	pub fn insert_template(&self, row: Row, start: usize) {
		if self.is_editable() {
			self.put(|e| e.insert_template(row, start));
		}
	}

	/// Up (`up`) or Down inside a template; `false` when the caret has no field above or below.
	pub fn move_vertically(&self, up: bool) -> bool {
		self.edit(|e| e.vertical(up))
	}

	/// The editor's state (tests read the caret and the rows).
	pub fn editor(&self) -> Editor {
		self.imp().editor.borrow().clone()
	}

	/// Whether nothing is entered.
	pub fn is_empty(&self) -> bool {
		self.imp().editor.borrow().is_empty()
	}

	/// Go on in the next line where the expression is wider than `width`; `None` keeps it on one line.
	pub fn set_wrap(&self, width: Option<i32>) {
		if self.imp().wrap.replace(width) != width {
			self.imp().layout.borrow_mut().take();
			self.queue_resize();
		}
	}

	/// How far an expression wider than the field is scrolled, in pixels.
	pub fn scrolled_by(&self) -> f64 {
		self.imp().scroll.get()
	}

	/// Whether typing edits the field.
	pub fn is_editable(&self) -> bool {
		self.imp().editable.get()
	}

	/// Allow or refuse edits.
	pub fn set_editable(&self, editable: bool) {
		self.imp().editable.set(editable);
	}

	/// Take the keyboard (as an entry does without selecting its text).
	pub fn grab_focus_without_selecting(&self) -> bool {
		self.grab_focus()
	}

	/// Emit `activate` (Enter).
	pub fn emit_activate(&self) {
		self.emit_by_name::<()>("activate", &[]);
	}

	/// Run `f` on Enter.
	pub fn connect_activate<F: Fn(&MathEdit) + 'static>(&self, f: F) -> glib::SignalHandlerId {
		self.connect_local("activate", false, move |args| {
			if let Some(e) = args.first().and_then(|a| a.get::<MathEdit>().ok()) {
				f(&e);
			}
			None
		})
	}

	/// Run `f` after each edit.
	pub fn connect_changed<F: Fn(&MathEdit) + 'static>(&self, f: F) -> glib::SignalHandlerId {
		self.connect_local("changed", false, move |args| {
			if let Some(e) = args.first().and_then(|a| a.get::<MathEdit>().ok()) {
				f(&e);
			}
			None
		})
	}
}

/// The least height of a Utilities section's list or grid; the open section takes what the bars leave.
pub(crate) const SECTION_HEIGHT: i32 = 150;

/// Utilities ▸ Math Templates: the templates of `nspire_math::edit::palette()` drawn with empty fields. Activating
/// one (double-click, Enter) runs `win.math-template` with its index there.
pub fn template_palette() -> gtk::Expander {
	let flow = gtk::FlowBox::builder()
		.selection_mode(gtk::SelectionMode::Single)
		.activate_on_single_click(false)
		.homogeneous(true)
		// TI shows 7 to a row whatever the font: the cells grow with the font, the Toolbox with them.
		.min_children_per_line(7)
		.max_children_per_line(7)
		.row_spacing(2)
		.column_spacing(2)
		.margin_start(4)
		.margin_end(4)
		.css_classes(["template-grid"])
		.build();
	for (i, nspire_math::edit::Template { name, row, .. }) in nspire_math::edit::palette().into_iter().enumerate() {
		let view = MathEdit::display(row);
		view.set_halign(gtk::Align::Center);
		view.set_valign(gtk::Align::Center);
		let child = gtk::FlowBoxChild::builder().child(&view).tooltip_text(name).build();
		child.set_widget_name(&format!("template-{i}"));
		child.update_property(&[gtk::accessible::Property::Label(name)]);
		flow.append(&child);
	}
	flow.connect_child_activated(|f, child| {
		let index = child.index();
		// Disabled unless a Calculator or Notes page is active.
		let _ = f.activate_action("win.math-template", Some(&index.to_variant()));
	});
	let hint = gtk::Label::builder()
		.label("Double-click on icon to insert item")
		.xalign(0.0)
		.margin_start(4)
		.css_classes(["dim-label"])
		.build();
	// TI shows the selected template's name in a box below the grid.
	let help = help_box("templates-help");
	let h = help.clone();
	flow.connect_selected_children_changed(move |f| {
		let name = f.selected_children().first().and_then(WidgetExt::tooltip_text);
		h.set_text(name.as_deref().unwrap_or(""));
	});
	let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
	content.append(&hint);
	content.append(
		&gtk::ScrolledWindow::builder()
			.child(&flow)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.min_content_height(SECTION_HEIGHT)
			.vexpand(true)
			.build(),
	);
	// The templates with a dialog open it whether this is checked or not, as in TI's software.
	let wizards = gtk::CheckButton::builder().label("Wizards On").margin_start(4).build();
	wizards.set_widget_name("templates-wizards");
	content.append(&wizards);
	content.append(&help);
	gtk::Expander::builder()
		.label("Math Templates")
		.expanded(true)
		.child(&content)
		.build()
}

/// Utilities ▸ Symbols: TI's character grid, 7 to a row, in a pane that scrolls on its own. Activating a cell
/// (double-click, Enter) inserts its character into the current math field (`win.catalog-insert`).
pub fn symbol_palette() -> gtk::Expander {
	use crate::model::symbols::SYMBOLS;
	let flow = gtk::FlowBox::builder()
		.selection_mode(gtk::SelectionMode::Single)
		.activate_on_single_click(false)
		.homogeneous(true)
		.min_children_per_line(1)
		.max_children_per_line(7)
		.css_classes(["template-grid", "symbol-grid"])
		.build();
	for (i, c) in SYMBOLS.chars().enumerate() {
		let text = nspire_math::chars::to_unicode(c.encode_utf8(&mut [0; 4]));
		let label = gtk::Label::new(Some(&text));
		let child = gtk::FlowBoxChild::builder().child(&label).build();
		// A blank character gives the cell no name of its own.
		if text.trim().is_empty() {
			let code: Vec<String> = text.chars().map(|c| format!("U+{:04X}", u32::from(c))).collect();
			let name = if text == " " {
				"Space".to_owned()
			} else {
				code.join(" ")
			};
			child.update_property(&[gtk::accessible::Property::Label(&name)]);
		}
		// No installed font draws it: the cell keeps TI's place and still inserts; GTK draws a box with the code.
		if label.layout().unknown_glyphs_count() > 0 {
			let code: Vec<String> = text.chars().map(|c| format!("U+{:04X}", u32::from(c))).collect();
			child.set_tooltip_text(Some(&format!(
				"{}: no installed font has this character",
				code.join(" ")
			)));
		}
		child.set_widget_name(&format!("symbol-{i}"));
		flow.append(&child);
	}
	flow.connect_child_activated(|f, child| {
		let c = usize::try_from(child.index()).ok().and_then(|i| SYMBOLS.chars().nth(i));
		if let Some(c) = c {
			let _ = f.activate_action("win.catalog-insert", Some(&c.to_string().to_variant()));
		}
	});
	let hint = gtk::Label::builder()
		.label("Double-click on icon to insert item")
		.xalign(0.0)
		.margin_start(4)
		.css_classes(["dim-label"])
		.build();
	let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
	content.append(&hint);
	content.append(
		&gtk::ScrolledWindow::builder()
			.child(&flow)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.min_content_height(SECTION_HEIGHT)
			.vexpand(true)
			.margin_start(4)
			.margin_end(4)
			.build(),
	);
	gtk::Expander::builder().label("Symbols").child(&content).build()
}

thread_local! {
	static FAINT_FIELDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Preferences ▸ Math Templates fields: TI's heavy boxes (`false`, the default) or the earlier faint outlines the
/// size of a glyph. Every template icon shown redraws at once; hidden ones when they next draw.
pub fn set_faint_fields(on: bool) {
	fn redraw(w: &gtk::Widget) {
		if w.downcast_ref::<MathEdit>().is_some_and(|e| e.imp().icon.get()) {
			w.queue_draw();
		}
		let mut c = w.first_child();
		while let Some(ch) = c {
			redraw(&ch);
			c = ch.next_sibling();
		}
	}
	if FAINT_FIELDS.replace(on) != on {
		for w in gtk::Window::list_toplevels() {
			redraw(&w);
		}
	}
}

/// The box under a Utilities list that shows the selected entry's name or syntax, named `name`.
pub(crate) fn help_box(name: &str) -> gtk::Label {
	let l = gtk::Label::builder()
		.xalign(0.0)
		.yalign(0.0)
		.wrap(true)
		.wrap_mode(pango::WrapMode::WordChar)
		.css_classes(["utilities-help"])
		.build();
	l.set_widget_name(name);
	l
}

/// TI's marker for a Catalog entry with a wizard, drawn as a wand with a spark at its tip; `false` gives an empty
/// slot of the same width, so the names line up.
pub(crate) fn wizard_mark(wizard: bool) -> gtk::Widget {
	let a = gtk::DrawingArea::builder()
		.content_width(14)
		.content_height(14)
		.valign(gtk::Align::Center)
		.build();
	if !wizard {
		return a.upcast();
	}
	a.set_widget_name("wizard-mark");
	a.update_property(&[gtk::accessible::Property::Label("Wizard")]);
	a.set_draw_func(|a, cr, w, h| {
		let c = a.color();
		cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), c.alpha().into());
		let (w, h) = (f64::from(w), f64::from(h));
		cr.set_line_width(2.0);
		cr.move_to(1.5, h - 1.5);
		cr.line_to(w * 0.6, h * 0.4);
		let _ = cr.stroke();
		let (x, y, r) = (w * 0.75, h * 0.25, w * 0.22);
		cr.set_line_width(1.0);
		for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (0.7, 0.7), (0.7, -0.7)] {
			let k = if dx * dy == 0.0 { 1.0 } else { 0.6 };
			cr.move_to(x - dx * r * k, y - dy * r * k);
			cr.line_to(x + dx * r * k, y + dy * r * k);
		}
		let _ = cr.stroke();
	});
	a.upcast()
}

/// Ask for a template's size in TI's wizard dialog: (pieces, equations or rows; columns). `None` when cancelled.
pub async fn wizard_size(parent: &impl IsA<gtk::Window>, wizard: Wizard) -> Option<(usize, usize)> {
	let (title, first) = match wizard {
		Wizard::Pieces => ("Create Piecewise Function", "Number of function pieces"),
		Wizard::Equations => ("Create a System of Equations", "Number of equations"),
		Wizard::Matrix => ("Create a Matrix", "Number of rows:"),
	};
	let (tx, rx) = async_channel::bounded::<Option<(usize, usize)>>(1);
	let win = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder()
		.row_spacing(6)
		.column_spacing(12)
		.margin_top(18)
		.margin_bottom(12)
		.margin_start(18)
		.margin_end(18)
		.build();
	let spin = |row: i32, label: &str| {
		let s = gtk::SpinButton::with_range(1.0, 99.0, 1.0);
		s.set_value(3.0);
		super::wizards::activates_default(&s);
		grid.attach(&gtk::Label::builder().label(label).xalign(0.0).build(), 0, row, 1, 1);
		grid.attach(&s, 1, row, 1, 1);
		s
	};
	let rows = spin(0, first);
	// Only the matrix asks for a second number; the others keep it at its default.
	let cols = spin(1, "Number of columns:");
	if wizard != Wizard::Matrix {
		// TI's heading above the field: the title without `Create` and `a`.
		let heading = title.trim_start_matches("Create ").trim_start_matches("a ");
		grid.attach(
			&gtk::Label::builder().label(heading).css_classes(["dim-label"]).build(),
			0,
			-1,
			2,
			1,
		);
		cols.set_visible(false);
		if let Some(l) = grid.child_at(0, 1) {
			l.set_visible(false);
		}
	}
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_halign(gtk::Align::End);
	bar.set_margin_top(12);
	for (label, ok) in [("OK", true), ("Cancel", false)] {
		let b = gtk::Button::with_label(label);
		let (tx, rows, cols) = (tx.clone(), rows.clone(), cols.clone());
		b.connect_clicked(move |b| {
			let size = |s: &gtk::SpinButton| usize::try_from(s.value_as_int()).unwrap_or(1);
			let _ = tx.try_send(ok.then(|| (size(&rows), size(&cols))));
			super::dialogs::close_window(b);
		});
		if ok {
			win.set_default_widget(Some(&b));
		}
		bar.append(&b);
	}
	grid.attach(&bar, 0, 2, 2, 1);
	win.set_child(Some(&grid));
	super::dialogs::add_escape(&win);
	win.connect_close_request(move |_| {
		let _ = tx.try_send(None);
		glib::Propagation::Proceed
	});
	win.present();
	rows.grab_focus();
	rx.recv().await.ok().flatten()
}

#[cfg(test)]
mod tests {
	use super::scrolled;

	#[test]
	fn a_field_scrolls_no_further_than_the_caret_needs() {
		// An expression 500 wide in a field of 100, marks of 8 and PAD 2.
		let at = |now, x| scrolled(now, x, 500.0, 100.0, 8.0);
		assert_eq!(at(0.0, 0.0), 0.0);
		assert_eq!(at(0.0, 80.0), 0.0);
		// Clear of the mark at the right, then no move until the caret reaches the left one.
		assert_eq!(at(0.0, 95.0), 5.0);
		assert_eq!(at(400.0, 500.0), 400.0);
		assert_eq!(at(400.0, 420.0), 400.0);
		assert_eq!(at(400.0, 405.0), 395.0);
		assert_eq!(at(0.0, 500.0), 400.0);
		// An expression that fits never scrolls.
		assert_eq!(scrolled(50.0, 60.0, 80.0, 100.0, 8.0), 0.0);
	}
}
