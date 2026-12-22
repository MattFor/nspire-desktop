//! Sliders: the control, its settings, the layer that holds the sliders of a Graphs, Geometry or Data & Statistics
//! page, and Create Sliders. The values and the steps are in [`crate::model::slider`].
//!
//! While a slider moves, only the problem's engine learns the value, one value at a time; the document gets it once
//! the slider rests, as one undo step.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib, pango};
use nspire_cas::{Cas, Definition};
use nspire_doc::apps::{Slider, SliderEdit};
use nspire_doc::sym::{VarKind, Variable, same_name, valid_name};
use nspire_doc::{Edit, PaneId};

use super::dialogs;
use super::editor::{DocTab, WeakTab};
use super::graphs::number;
use crate::model::slider::{self as model, Latest, Move, Scale};

/// Pages are laid out at one and a half times the handheld's pixels.
const PX: f64 = 1.5;
/// Space around the parts of a slider, and between them.
const PAD: f64 = 4.0;
/// Half the thumb's width along the track, and its height across it.
const THUMB: (f64, f64) = (5.0, 14.0);
/// Two arrows of a minimized slider.
const ARROW: f64 = 12.0;
/// The time a frame takes: a moving slider computes at most once in it.
const FRAME: Duration = Duration::from_millis(16);

/// What the pointer holds.
#[derive(Clone, Copy, PartialEq)]
enum Grab {
	/// The thumb, taken at this distance from its middle.
	Thumb(f64),
	/// The slider itself, at this point of it, and whether it moved: a press that does not is a click.
	Body(f64, f64, bool),
}

/// A part of the control under a point.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
	Thumb,
	Track,
	Less,
	More,
	Body,
}

/// Where the parts of a control are, in its own pixels.
struct Shape {
	size: (f64, f64),
	/// `a = 1`.
	label: (f64, f64),
	/// The track's lower and upper end.
	track: Option<[(f64, f64); 2]>,
	/// The least and the greatest value beside the track's ends.
	ends: Option<[(f64, f64); 2]>,
}

/// Stores what the control shows now together with one more edit, or with `true` deletes the slider.
type Store = Box<dyn Fn(bool, Option<Edit>) -> bool>;

/// The parts and the state of a [`Control`].
pub struct Inner {
	/// The widget.
	pub root: gtk::Fixed,
	area: gtk::DrawingArea,
	/// `a = 1`, the least and the greatest value.
	texts: [gtk::Label; 3],
	tab: WeakTab,
	pane: PaneId,
	slider: RefCell<Slider>,
	value: Cell<Option<f64>>,
	live: Latest<f64>,
	/// The value moved and the document does not have it yet.
	moved: Cell<bool>,
	grab: Cell<Option<Grab>>,
	timer: RefCell<Option<glib::SourceId>>,
	/// Move is on: the arrow keys move the slider itself, until Enter, Escape or a click elsewhere.
	carried: Cell<bool>,
	/// The field open over a part of the slider, and the text it opened with.
	typing: RefCell<Option<(gtk::Text, Field, String)>>,
	/// How many values the engine was given.
	computed: Cell<u32>,
	/// How a page that is not a layer stores the slider (Notes).
	store: Option<Store>,
	/// The slider's number on its pane, on a layer.
	index: Cell<usize>,
	layer: RefCell<Weak<LayerInner>>,
}

impl Inner {
	/// The clock stops because the slider leaves the screen: the engine gets the document's value back.
	fn stop(&self) {
		let Some(t) = self.timer.take() else { return };
		t.remove();
		self.live.forget();
		if let Some(tab) = self.tab.upgrade().filter(|_| self.moved.replace(false)) {
			tell_engine(&tab, self.pane.problem, vec![self.slider.borrow().clone()]);
		}
	}
}

impl Drop for Inner {
	fn drop(&mut self) {
		self.stop();
	}
}

/// One slider on a page. Clones share it.
#[derive(Clone)]
pub struct Control(Rc<Inner>);

impl std::ops::Deref for Control {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// A number as the page shows it with the slider's Display Digits.
fn shown(tab: &DocTab, digits: u8, v: f64) -> String {
	let s = crate::model::mathbox::box_settings(tab.doc.borrow().display_settings(), Some(&digits.to_string()), None);
	nspire_math::to_linear(&nspire_math::format::format_float(v, &s))
}

/// A value as TI's text, which reads back exactly: whole numbers stay exact.
fn text_of(v: f64) -> String {
	// Adding zero turns −0 into 0.
	(model::round14(v) + 0.0).to_string().replace('-', "\u{2212}")
}

/// The value of a slider that moved: a decimal, as TI stores it (`3.`).
fn decimal(v: f64) -> String {
	let t = text_of(v);
	if t.contains(['.', 'e']) { t } else { t + "." }
}

/// The smaller text of the scale.
fn small() -> pango::AttrList {
	let attrs = pango::AttrList::new();
	attrs.insert(pango::AttrFloat::new_scale(0.8));
	attrs
}

/// A typed limit or step as the document keeps it. TI's software stores the value of an expression, and reads a
/// stored `2π` as 2.
fn plain(text: &str) -> String {
	let t = text.trim();
	let text = match (nspire_doc::apps::slider_number(t), number(t)) {
		// All digits: a step of 1/3 must reach the end of 0 to 1.
		(None, Some(v)) if v == 0.0 || (1e-6..1e15).contains(&v.abs()) => (v + 0.0).to_string(),
		(None, Some(v)) => format!("{v:e}").replace('e', "\u{F000}"),
		_ => return t.to_owned(),
	};
	text.replace('-', "\u{2212}")
}

const BAD_RANGE: &str = "Error: Invalid value(s).  Minimums must be smaller than maximums";

/// A stored or typed number; an expression such as `2π` counts too.
fn value_of(text: &str) -> Option<f64> {
	nspire_doc::apps::slider_number(text).or_else(|| number(text))
}

fn scale_of(s: &Slider) -> Option<Scale> {
	Scale::new(value_of(&s.min)?, value_of(&s.max)?, value_of(&s.step).unwrap_or(0.0))
}

fn variable(tab: &DocTab, problem: usize, name: &str) -> Option<Variable> {
	tab.doc.borrow().problem(problem).ok()?.variable(name)
}

/// The edit that gives `name` the value `text`.
fn set_variable(tab: &DocTab, problem: usize, name: &str, text: &str) -> Option<Edit> {
	let node = nspire_math::parse(text).ok()?;
	let old = variable(tab, problem, name);
	Some(Edit::SetVariable {
		problem,
		variable: crate::model::doc::variable_of(name, &Definition::Value(node), old.as_ref()),
	})
}

/// The edit that gives the variable of `s` its value, when it does not have it.
pub(super) fn new_value(tab: &DocTab, problem: usize, s: &Slider) -> Option<Edit> {
	let now = variable(tab, problem, &s.name).and_then(|v| value_of(&v.value));
	if now == value_of(&s.value) {
		return None;
	}
	set_variable(tab, problem, &s.name, &s.value)
}

/// Give `name` the value `text` in the problem's engine, then wait until every view has computed with it. `passing`:
/// the document gets the value only when the slider rests.
async fn drive(tab: &DocTab, problem: usize, name: String, text: &str, passing: bool) {
	let Ok(node) = nspire_math::parse(text) else {
		return;
	};
	let settings = tab.doc.borrow().display_settings();
	let cas = tab.cas(problem);
	let engine = cas.clone();
	let moving = (problem, nspire_math::name_key(&name));
	if passing {
		(tab.moving.borrow_mut()).insert(moving.clone(), Definition::Value(node.clone()));
	}
	let names = [name.clone()];
	cas.call(move |c| {
		let _ = c.define(&name, Definition::Value(node), &settings);
	})
	.await;
	tab.follow_engine();
	// A value stored meanwhile is captured as each stored one; one that Undo took back is not.
	if passing && tab.moving.borrow().contains_key(&moving) {
		super::lists::capture(tab, problem, Some(&names));
	}
	// A task of its own: it runs after the ones the views just started, and the engine answers in order.
	let _ = glib::spawn_future_local(async move { engine.call(|_| ()).await }).await;
}

impl Control {
	/// The control of `slider`. `store` is for a page that keeps its sliders elsewhere than in a layer.
	pub fn new(tab: &DocTab, pane: PaneId, slider: Slider, store: Option<Store>) -> Control {
		let root = gtk::Fixed::builder()
			.focusable(true)
			.accessible_role(gtk::AccessibleRole::Slider)
			.halign(gtk::Align::Start)
			.valign(gtk::Align::Start)
			.build();
		root.set_widget_name("slider");
		root.add_css_class("slider");
		let area = gtk::DrawingArea::builder().css_classes(["slider-track"]).build();
		root.put(&area, 0.0, 0.0);
		let texts = std::array::from_fn(|i| {
			let l = gtk::Label::new(None);
			if i > 0 {
				l.set_attributes(Some(&small()));
			}
			root.put(&l, 0.0, 0.0);
			l
		});
		let c = Control(Rc::new(Inner {
			root,
			area,
			texts,
			tab: tab.downgrade(),
			pane,
			slider: RefCell::new(slider),
			value: Cell::new(None),
			live: Latest::default(),
			moved: Cell::new(false),
			grab: Cell::new(None),
			timer: RefCell::new(None),
			carried: Cell::new(false),
			typing: RefCell::default(),
			computed: Cell::new(0),
			store,
			index: Cell::new(0),
			layer: RefCell::default(),
		}));
		let weak = Rc::downgrade(&c.0);
		c.area.set_draw_func(move |a, cr, _, _| {
			if let Some(c) = weak.upgrade().map(Control) {
				c.draw(a, cr);
			}
		});
		let weak = Rc::downgrade(&c.0);
		c.root.connect_has_focus_notify(move |r| {
			if let Some(c) = weak.upgrade().map(Control) {
				c.area.queue_draw();
				if !r.has_focus() {
					c.put_down();
				}
			}
		});
		// A page that is gone animates nothing.
		let weak = Rc::downgrade(&c.0);
		c.root.connect_unrealize(move |_| {
			if let Some(c) = weak.upgrade() {
				c.stop();
			}
		});
		let weak = Rc::downgrade(&c.0);
		c.root.connect_realize(move |_| {
			if let Some(c) = weak.upgrade().map(Control) {
				c.animate();
			}
		});
		c.add_pointer();
		c.add_keys();
		c.add_menu();
		let slider = c.slider.borrow().clone();
		c.show(slider);
		c
	}

	/// Show `slider` with its variable's value.
	fn show(&self, slider: Slider) {
		*self.slider.borrow_mut() = slider;
		self.read_value();
		self.resize();
		if self.root.is_realized() {
			self.animate();
		}
	}

	/// The variable's value now; the stored one when there is no such number. A value on its way wins.
	pub fn read_value(&self) {
		let Some(tab) = self.tab.upgrade().filter(|_| !self.moved.get()) else {
			return;
		};
		let s = self.slider.borrow();
		let v = match variable(&tab, self.pane.problem, &s.name) {
			Some(v) if model::numeric(&v) => value_of(&v.value),
			_ => None,
		};
		self.value.set(v.or_else(|| value_of(&s.value)));
		drop(s);
		self.tell();
	}

	/// Show the value: the texts, the thumb, and the state for assistive technology.
	fn tell(&self) {
		self.texts[0].set_label(&self.label());
		let s = self.slider.borrow();
		let v = self.value.get().unwrap_or_default();
		self.root.update_property(&[
			gtk::accessible::Property::Label(&s.name),
			gtk::accessible::Property::ValueNow(v),
			gtk::accessible::Property::ValueText(&text_of(v)),
		]);
		if let Some(k) = scale_of(&s) {
			self.root.update_property(&[
				gtk::accessible::Property::ValueMin(k.min),
				gtk::accessible::Property::ValueMax(k.max),
			]);
		}
		self.root
			.set_tooltip_text((!s.show_variable && !s.minimized).then(|| self.label()).as_deref());
		self.area.queue_draw();
	}

	/// `a = 1`.
	pub fn label(&self) -> String {
		let s = self.slider.borrow();
		let v = match (self.tab.upgrade(), self.value.get()) {
			(Some(tab), Some(v)) => shown(&tab, s.digits, v),
			_ => "undef".into(),
		};
		format!("{} = {v}", s.name)
	}

	/// The limits as the slider shows them: at the track's ends with the document's digits (0), as in TI's software.
	fn ends(&self, digits: u8) -> [String; 2] {
		let s = self.slider.borrow();
		[&s.min, &s.max].map(|t| match (self.tab.upgrade(), value_of(t)) {
			(Some(tab), Some(v)) => shown(&tab, digits, v),
			_ => t.clone(),
		})
	}

	/// The length of the track in the control's pixels.
	fn track(&self) -> f64 {
		f64::from(self.slider.borrow().track) * PX
	}

	fn shape(&self) -> Shape {
		let s = self.slider.borrow().clone();
		let extent = |text: &str, is_small: bool| {
			let l = self.root.create_pango_layout(Some(text));
			l.set_attributes(is_small.then(small).as_ref());
			let (w, h) = l.pixel_size();
			(f64::from(w), f64::from(h))
		};
		// The label keeps the width of its longest value, so the control does not jump while it moves.
		let widest = || {
			let ends = self.ends(s.digits);
			let v = ends
				.iter()
				.max_by_key(|t| t.chars().count())
				.cloned()
				.unwrap_or_default();
			let a = extent(&format!("{} = {v}", s.name), false);
			let b = extent(&self.label(), false);
			(a.0.max(b.0), a.1.max(b.1))
		};
		if s.minimized {
			let (w, h) = widest();
			let (aw, ah) = if s.vertical {
				(ARROW, ARROW * 2.0)
			} else {
				(ARROW * 2.0, ARROW)
			};
			let inner = h.max(ah);
			return Shape {
				size: (w + aw + PAD * 3.0, inner + PAD * 2.0),
				label: (aw + PAD * 2.0, PAD + (inner - h) / 2.0),
				track: None,
				ends: None,
			};
		}
		let (lw, lh) = if s.show_variable { widest() } else { (0.0, 0.0) };
		let scale = if s.show_scale {
			self.ends(0).map(|e| extent(&e, true))
		} else {
			[(0.0, 0.0); 2]
		};
		let len = self.track();
		let (half, across) = THUMB;
		if s.vertical {
			let top = PAD + lh + scale[1].1 / 2.0 + half;
			// The numbers stand left of the track, as in TI's software.
			let sw = scale[0].0.max(scale[1].0);
			let gap = if s.show_scale { PAD } else { 0.0 };
			let w = lw.max(sw + gap + across) + PAD * 2.0;
			let x = PAD + sw + gap + across / 2.0;
			return Shape {
				size: (w, top + len + half + scale[0].1 / 2.0 + PAD),
				label: (PAD, PAD),
				track: Some([(x, top + len), (x, top)]),
				ends: s.show_scale.then_some([
					(PAD + sw - scale[0].0, top + len - scale[0].1 / 2.0),
					(PAD + sw - scale[1].0, top - scale[1].1 / 2.0),
				]),
			};
		}
		let left = PAD + half.max(scale[0].0 / 2.0);
		let right = PAD + half.max(scale[1].0 / 2.0);
		let y = PAD + lh + across / 2.0;
		let w = (left + len + right).max(lw + PAD * 2.0);
		Shape {
			size: (w, y + across / 2.0 + scale[0].1.max(scale[1].1) + PAD),
			label: (PAD, PAD),
			track: Some([(left, y), (left + len, y)]),
			ends: s.show_scale.then_some([
				(left - scale[0].0 / 2.0, y + across / 2.0),
				(left + len - scale[1].0 / 2.0, y + across / 2.0),
			]),
		}
	}

	fn resize(&self) {
		let shape = self.shape();
		let (w, h) = (shape.size.0.ceil() as i32, shape.size.1.ceil() as i32);
		self.area.set_size_request(w, h);
		self.root.set_size_request(w, h);
		let s = self.slider.borrow();
		let [name, low, high] = &self.texts;
		name.set_visible(s.show_variable || s.minimized);
		self.root.move_(name, shape.label.0, shape.label.1);
		for (i, (l, text)) in [low, high].into_iter().zip(self.ends(0)).enumerate() {
			l.set_visible(shape.ends.is_some());
			l.set_label(&text);
			if let Some(at) = shape.ends {
				self.root.move_(l, at[i].0, at[i].1);
			}
		}
		drop(s);
		self.tell();
	}

	/// The thumb's middle.
	fn thumb(&self, shape: &Shape) -> Option<(f64, f64)> {
		let [a, b] = shape.track?;
		let k = scale_of(&self.slider.borrow())?;
		let t = k.position(self.value.get()?);
		Some((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))
	}

	fn part(&self, x: f64, y: f64) -> Part {
		let shape = self.shape();
		let vertical = self.slider.borrow().vertical;
		let (half, across) = THUMB;
		let (rx, ry) = if vertical {
			(across / 2.0, half)
		} else {
			(half, across / 2.0)
		};
		// Two pixels more than drawn: the thumb is small under a finger or a coarse pointer.
		let near = |(px, py): (f64, f64), rx: f64, ry: f64| (x - px).abs() <= rx + 2.0 && (y - py).abs() <= ry + 2.0;
		match (shape.track, self.thumb(&shape)) {
			(Some(_), Some(at)) if near(at, rx, ry) => Part::Thumb,
			(Some([a, b]), _) => {
				let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
				let (hx, hy) = ((b.0 - a.0).abs() / 2.0, (b.1 - a.1).abs() / 2.0);
				if near(mid, hx.max(4.0), hy.max(4.0)) {
					Part::Track
				} else {
					Part::Body
				}
			}
			_ if vertical && x <= PAD + ARROW => {
				if y < shape.size.1 / 2.0 {
					Part::More
				} else {
					Part::Less
				}
			}
			_ if x <= PAD + ARROW => Part::Less,
			_ if x <= PAD + ARROW * 2.0 && !vertical => Part::More,
			_ => Part::Body,
		}
	}

	fn draw(&self, area: &gtk::DrawingArea, cr: &cairo::Context) {
		let shape = self.shape();
		let s = self.slider.borrow().clone();
		let fg = area.color();
		let ink = |cr: &cairo::Context, a: f64| {
			cr.set_source_rgba(
				fg.red().into(),
				fg.green().into(),
				fg.blue().into(),
				f64::from(fg.alpha()) * a,
			);
		};
		let (w, h) = shape.size;
		// TI frames a slider that is being moved, and a minimized one that has the keyboard.
		if self.carried.get() || (s.minimized && self.root.has_focus()) {
			cr.rectangle(1.0, 1.0, w - 2.0, h - 2.0);
			ink(cr, 1.0);
			cr.set_line_width(if self.carried.get() { 2.0 } else { 1.0 });
			let _ = cr.stroke();
		}
		let Some([a, b]) = shape.track else {
			let scale = scale_of(&s).zip(self.value.get());
			let half = ARROW / 2.0;
			for (key, dir) in [(Move::Down, -1.0), (Move::Up, 1.0)] {
				let on = self.can_move() && scale.is_some_and(|(k, v)| k.moved(v, key).is_some());
				ink(cr, if on { 1.0 } else { 0.35 });
				let (x, y) = if s.vertical {
					(PAD + half, h / 2.0 - dir * half)
				} else {
					(PAD + ARROW + dir * half, h / 2.0)
				};
				// The tip points where the value goes: to the side, or up and down.
				for (along, across) in [(-1.5, -3.5), (1.5, 0.0), (-1.5, 3.5)] {
					let along = along * dir;
					if s.vertical {
						cr.line_to(x + across, y - along);
					} else {
						cr.line_to(x + along, y + across);
					}
				}
				cr.set_line_width(1.5);
				let _ = cr.stroke();
			}
			return;
		};
		ink(cr, 0.6);
		cr.set_line_width(2.0);
		cr.move_to(a.0, a.1);
		cr.line_to(b.0, b.1);
		let _ = cr.stroke();
		if let Some((x, y)) = self.thumb(&shape) {
			// A marker whose tip points at the scale.
			let (half, across) = (THUMB.0, THUMB.1 / 2.0);
			let marker = [
				(-half, -across),
				(half, -across),
				(half, across - half),
				(0.0, across),
				(-half, across - half),
			];
			for (along, out) in marker {
				if s.vertical {
					cr.line_to(x - out, y + along);
				} else {
					cr.line_to(x + along, y + out);
				}
			}
			cr.close_path();
			ink(cr, if self.can_move() { 1.0 } else { 0.35 });
			let _ = cr.fill();
		}
	}

	// ----- the value -----

	/// Whether the variable can take a value: a number, or not there yet, and not locked.
	fn can_move(&self) -> bool {
		let Some(tab) = self.tab.upgrade() else {
			return false;
		};
		let s = self.slider.borrow();
		scale_of(&s).is_some()
			&& self.value.get().is_some()
			&& variable(&tab, self.pane.problem, &s.name).is_none_or(|v| model::numeric(&v) && !v.is_locked())
	}

	/// Move the thumb to `v`: drawn at once, computed when the engine is free, stored when the slider rests.
	fn go(&self, v: f64) {
		if !self.can_move() || self.value.get() == Some(v) {
			return;
		}
		self.value.set(Some(v));
		self.moved.set(true);
		self.tell();
		if !self.live.want(v) {
			return;
		}
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			loop {
				let Some(c) = weak.upgrade().map(Control) else { return };
				let Some(v) = c.live.take() else {
					c.rest();
					return;
				};
				let Some(tab) = c.tab.upgrade() else { return };
				let name = c.slider.borrow().name.clone();
				let problem = c.pane.problem;
				c.computed.set(c.computed.get() + 1);
				drop(c);
				let started = std::time::Instant::now();
				drive(&tab, problem, name, &decimal(v), true).await;
				drop(tab);
				glib::timeout_future(FRAME.saturating_sub(started.elapsed())).await;
			}
		});
	}

	/// The engine has the newest value: unless the slider still moves, store it.
	fn rest(&self) {
		if self.grab.get().is_none() && self.timer.borrow().is_none() {
			self.flush();
		}
	}

	/// Store a value the document does not have yet, as one undo step.
	pub fn flush(&self) {
		self.put_down();
		self.close_field(true);
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return;
		};
		// The values of an animation pass: a step for each would push the user's own out of Undo.
		if self.playing() {
			return;
		}
		let mut s = self.slider.borrow().clone();
		if let Some(value) = self.settle(&tab, &mut s) {
			self.put(&tab, "Move Slider", s, Some(value));
		}
	}

	/// The slider's variable with the value shown, while the document does not have it.
	pub(super) fn moving(&self) -> Option<Variable> {
		let v = self.value.get().filter(|_| self.moved.get())?;
		Some(Variable::new(&self.slider.borrow().name, VarKind::Number, &decimal(v)))
	}

	fn playing(&self) -> bool {
		self.timer.borrow().is_some()
	}

	/// Give `s` the value shown, when the document does not have it, and the edit for its variable.
	fn settle(&self, tab: &DocTab, s: &mut Slider) -> Option<Edit> {
		let v = self.value.get().filter(|_| self.moved.replace(false))?;
		s.value = decimal(v);
		let name = s.name.clone();
		// The loop that tells the engine ends with this control; the document's value must be the engine's too.
		if self.live.busy()
			&& let Ok(node) = nspire_math::parse(&s.value)
		{
			self.live.forget();
			let (cas, settings) = (tab.cas(self.pane.problem), tab.doc.borrow().display_settings());
			let name = name.clone();
			glib::spawn_future_local(async move {
				cas.call(move |c| {
					let _ = c.define(&name, Definition::Value(node), &settings);
				})
				.await
			});
		}
		set_variable(tab, self.pane.problem, &name, &s.value)
	}

	/// Store the slider as `s` with `more` in one undo step.
	fn put(&self, tab: &DocTab, label: &str, s: Slider, more: Option<Edit>) -> bool {
		*self.slider.borrow_mut() = s.clone();
		if let Some(f) = &self.store {
			return f(false, more);
		}
		let edit = Edit::Slider {
			pane: self.pane,
			edit: SliderEdit::Set(self.index.get(), Box::new(s)),
		};
		let edits = std::iter::once(edit).chain(more).collect();
		tab.transaction(label, edits, Some(self.pane), true)
	}

	/// Change how the slider looks, as one undo step.
	fn change(&self, label: &str, f: impl FnOnce(&mut Slider)) {
		self.flush();
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return;
		};
		let mut s = self.slider.borrow().clone();
		f(&mut s);
		// An animation that stops leaves its value, in the same step.
		let value = if s.animate { None } else { self.settle(&tab, &mut s) };
		self.put(&tab, label, s.clone(), value);
		self.show(s);
	}

	/// Start or stop the clock of an animated slider.
	fn animate(&self) {
		let on = self.slider.borrow().animate;
		if !on {
			if let Some(t) = self.timer.take() {
				t.remove();
			}
			return;
		}
		if self.timer.borrow().is_some() {
			return;
		}
		let weak = Rc::downgrade(&self.0);
		let id = glib::timeout_add_local(model::TICK, move || {
			// Deleted with the text around it, a Notes page's slider is off the page before it is gone.
			let Some(c) = weak.upgrade().map(Control) else {
				return glib::ControlFlow::Break;
			};
			if c.root.parent().is_none() {
				// Ending here ends the clock: nothing is left to remove.
				c.timer.take();
				return glib::ControlFlow::Break;
			}
			if c.grab.get().is_none()
				&& let (Some(k), Some(v)) = (scale_of(&c.slider.borrow()), c.value.get())
			{
				c.go(k.next(v));
			}
			glib::ControlFlow::Continue
		});
		*self.timer.borrow_mut() = Some(id);
	}
}

// ----- pointer, keys and menu -----

impl Control {
	fn add_pointer(&self) {
		let drag = gtk::GestureDrag::new();
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_begin(move |g, x, y| {
			let Some(c) = weak.upgrade().map(Control) else { return };
			if c.in_field(x, y) {
				g.set_state(gtk::EventSequenceState::Denied);
				return;
			}
			c.root.grab_focus();
			// The page under the control must not pan or trace.
			g.set_state(gtk::EventSequenceState::Claimed);
			c.press(x, y);
		});
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_update(move |g, dx, dy| {
			if let (Some(c), Some((x, y))) = (weak.upgrade().map(Control), g.start_point()) {
				c.drag(x + dx, y + dy);
			}
		});
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_end(move |_, _, _| {
			if let Some(c) = weak.upgrade().map(Control) {
				c.release();
			}
		});
		self.root.add_controller(drag);
		let menu = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
		let weak = Rc::downgrade(&self.0);
		menu.connect_pressed(move |g, _, x, y| {
			if let Some(c) = weak.upgrade().map(Control) {
				g.set_state(gtk::EventSequenceState::Claimed);
				c.root.grab_focus();
				c.popup(x, y);
			}
		});
		self.root.add_controller(menu);
	}

	fn press(&self, x: f64, y: f64) {
		let grab = match self.part(x, y) {
			Part::Less => return self.key_move(Move::Down),
			Part::More => return self.key_move(Move::Up),
			Part::Thumb => {
				let at = self.thumb(&self.shape()).unwrap_or((x, y));
				Grab::Thumb(if self.slider.borrow().vertical {
					y - at.1
				} else {
					x - at.0
				})
			}
			// A click on the track brings the thumb there.
			Part::Track => Grab::Thumb(0.0),
			Part::Body => Grab::Body(x, y, false),
		};
		self.grab.set(Some(grab));
		if grab == Grab::Thumb(0.0) {
			self.drag(x, y);
		}
	}

	fn drag(&self, x: f64, y: f64) {
		match self.grab.get() {
			Some(Grab::Thumb(off)) => {
				let Some([a, b]) = self.shape().track else { return };
				let vertical = self.slider.borrow().vertical;
				let t = if vertical {
					(y - off - a.1) / (b.1 - a.1)
				} else {
					(x - off - a.0) / (b.0 - a.0)
				};
				let scale = scale_of(&self.slider.borrow());
				if let (Some(k), Some(v)) = (scale, self.value.get()) {
					self.go(k.at(v, t));
				}
			}
			Some(Grab::Body(gx, gy, moved)) => {
				if !moved && (x - gx).hypot(y - gy) < 3.0 {
					return;
				}
				self.grab.set(Some(Grab::Body(gx, gy, true)));
				if let Some(l) = self.on_layer() {
					l.shift(self, x - gx, y - gy);
				}
			}
			None => {}
		}
	}

	fn release(&self) {
		match self.grab.take() {
			Some(Grab::Thumb(_)) if !self.live.busy() => self.rest(),
			Some(Grab::Body(x, y, false)) => self.click(x, y),
			Some(Grab::Body(..)) => {
				let place = self.slider.borrow().place;
				self.keep_place(place);
			}
			_ => {}
		}
	}

	/// Store a new place, when it changed.
	fn keep_place(&self, place: [f64; 2]) {
		let stored = self.tab.upgrade().and_then(|t| {
			let doc = t.doc.borrow();
			Some(doc.pane(self.pane).ok()?.sliders().get(self.index.get())?.place)
		});
		if stored.is_some_and(|p| p != place) {
			self.change("Move Slider", |s| s.place = place);
		}
	}

	fn key_move(&self, key: Move) {
		let scale = scale_of(&self.slider.borrow());
		if let (Some(k), Some(v)) = (scale, self.value.get())
			&& let Some(v) = k.moved(v, key)
		{
			self.go(v);
		}
	}

	fn add_keys(&self) {
		let keys = super::keypad::controller();
		let weak = Rc::downgrade(&self.0);
		keys.connect_key_pressed(move |_, key, _, state| {
			let with = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK;
			let Some(c) = weak.upgrade().map(Control).filter(|_| !state.intersects(with)) else {
				return glib::Propagation::Proceed;
			};
			if c.typing.borrow().is_some() {
				let tab = matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab);
				return if tab {
					glib::Propagation::Proceed
				} else {
					glib::Propagation::Stop
				};
			}
			let typed = key.to_unicode().is_some_and(|k| !matches!(k, '\t' | '\u{1b}'));
			// The text a Notes slider stands in must not get what is typed on the slider.
			if c.key(key).is_stop() || (typed && c.store.is_some()) {
				glib::Propagation::Stop
			} else {
				glib::Propagation::Proceed
			}
		});
		self.root.add_controller(keys);
	}

	/// A key press.
	pub fn key(&self, key: gdk::Key) -> glib::Propagation {
		use gdk::Key;
		if let Some(l) = self.on_layer().filter(|_| self.carried.get()) {
			let step = 2.0 * PX;
			let (dx, dy) = match key {
				Key::Left | Key::KP_Left => (-step, 0.0),
				Key::Right | Key::KP_Right => (step, 0.0),
				Key::Up | Key::KP_Up => (0.0, -step),
				Key::Down | Key::KP_Down => (0.0, step),
				Key::Return | Key::KP_Enter | Key::Escape => {
					self.put_down();
					return glib::Propagation::Stop;
				}
				_ => return glib::Propagation::Proceed,
			};
			l.shift(self, dx, dy);
			return glib::Propagation::Stop;
		}
		match key {
			Key::Left | Key::KP_Left | Key::Down | Key::KP_Down => self.key_move(Move::Down),
			Key::Right | Key::KP_Right | Key::Up | Key::KP_Up => self.key_move(Move::Up),
			Key::Home | Key::KP_Home => self.key_move(Move::Home),
			Key::End | Key::KP_End => self.key_move(Move::End),
			Key::Page_Up | Key::KP_Page_Up => self.key_move(Move::PageUp),
			Key::Page_Down | Key::KP_Page_Down => self.key_move(Move::PageDown),
			Key::Delete | Key::KP_Delete | Key::BackSpace => self.delete(),
			Key::Menu => self.popup(0.0, f64::from(self.root.height())),
			_ => return glib::Propagation::Proceed,
		}
		glib::Propagation::Stop
	}

	fn on_layer(&self) -> Option<Layer> {
		self.layer.borrow().upgrade().map(Layer)
	}

	/// Move: the arrow keys move the slider until Enter, Escape or a click elsewhere. In an idle: the menu or the
	/// dialog this comes from still has the keyboard.
	fn carry(&self) {
		self.flush();
		let weak = Rc::downgrade(&self.0);
		glib::idle_add_local_once(move || {
			if let Some(c) = weak.upgrade() {
				c.root.grab_focus();
				c.carried.set(true);
				c.area.queue_draw();
			}
		});
	}

	/// The end of Move: the new place is stored.
	fn put_down(&self) {
		if self.carried.replace(false) {
			self.area.queue_draw();
			let place = self.slider.borrow().place;
			self.keep_place(place);
		}
	}

	fn add_menu(&self) {
		let group = gio::SimpleActionGroup::new();
		for (name, f) in [
			("move", Control::carry as fn(&Control)),
			("settings", Control::settings),
			("minimize", |c| {
				c.change("Minimize Slider", |s| s.minimized = !s.minimized)
			}),
			("animate", Control::toggle_animation),
			("delete", Control::delete),
		] {
			let a = gio::SimpleAction::new(name, None);
			let weak = Rc::downgrade(&self.0);
			a.connect_activate(move |_, _| {
				if let Some(c) = weak.upgrade().map(Control) {
					f(&c);
				}
			});
			group.add_action(&a);
		}
		self.root.insert_action_group("slider", Some(&group));
	}

	/// The context menu.
	fn popup(&self, x: f64, y: f64) {
		if self.tab.upgrade().is_none_or(|t| t.is_read_only()) {
			return;
		}
		let s = self.slider.borrow().clone();
		let m = gio::Menu::new();
		if self.on_layer().is_some() {
			m.append(Some("Move"), Some("slider.move"));
		}
		m.append(Some("Settings..."), Some("slider.settings"));
		m.append(
			Some(if s.minimized { "Maximize" } else { "Minimize" }),
			Some("slider.minimize"),
		);
		m.append(
			Some(if s.animate { "Stop Animate" } else { "Animate" }),
			Some("slider.animate"),
		);
		m.append(Some("Delete"), Some("slider.delete"));
		super::popup_menu(self.root.upcast_ref(), &m, x, y);
	}

	fn toggle_animation(&self) {
		let on = !self.slider.borrow().animate;
		self.change(if on { "Animate Slider" } else { "Stop Animate" }, |s| s.animate = on);
	}

	/// Delete the slider; its variable stays.
	fn delete(&self) {
		self.flush();
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return;
		};
		if let Some(f) = &self.store {
			f(true, None);
			return;
		}
		let edit = Edit::Slider {
			pane: self.pane,
			edit: SliderEdit::Remove(self.index.get()),
		};
		if tab.transaction("Delete Slider", vec![edit], Some(self.pane), true)
			&& let Some(l) = self.on_layer()
		{
			l.reload();
			if let Some(p) = l.root.upgrade() {
				p.child_focus(gtk::DirectionType::TabForward);
			}
		}
	}

	/// For tests: the control's state as `a = 1`, its limits and its style.
	pub fn state(&self) -> (String, Slider) {
		(self.label(), self.slider.borrow().clone())
	}

	/// For tests: how many values the engine was given.
	pub fn computed(&self) -> u32 {
		self.computed.get()
	}

	/// For tests: the middle of the thumb in the control's pixels.
	pub fn thumb_at(&self) -> Option<(f64, f64)> {
		self.thumb(&self.shape())
	}
}

// ----- the layer -----

/// The state of a [`Layer`].
pub struct LayerInner {
	root: glib::WeakRef<gtk::Overlay>,
	tab: WeakTab,
	pane: PaneId,
	controls: RefCell<Vec<Control>>,
}

/// The sliders of a Graphs, Geometry or Data & Statistics page, over its drawing. Clones share it.
#[derive(Clone)]
pub struct Layer(Rc<LayerInner>);

impl std::ops::Deref for Layer {
	type Target = LayerInner;

	fn deref(&self) -> &LayerInner {
		&self.0
	}
}

impl Layer {
	/// The sliders of `pane` over `root`, still empty: the page that owns them reads them with [`Layer::reload`].
	pub fn new(tab: &DocTab, pane: PaneId, root: &gtk::Overlay) -> Layer {
		let l = Layer(Rc::new(LayerInner {
			root: root.downgrade(),
			tab: tab.downgrade(),
			pane,
			controls: RefCell::default(),
		}));
		let weak = Rc::downgrade(&l.0);
		root.connect_get_child_position(move |o, child| {
			let l = weak.upgrade()?;
			let place = {
				let controls = l.controls.borrow();
				let c = controls.iter().find(|c| c.root.upcast_ref::<gtk::Widget>() == child)?;
				c.slider.borrow().place
			};
			let min = child.preferred_size().0;
			let (w, h) = (min.width(), min.height());
			let at = |place: f64, page: i32, size: i32| {
				(place * f64::from(page))
					.round()
					.clamp(0.0, f64::from((page - size).max(0))) as i32
			};
			Some(gdk::Rectangle::new(
				at(place[0], o.width(), w),
				at(place[1], o.height(), h),
				w,
				h,
			))
		});
		l
	}

	/// Read the sliders from the document again.
	pub fn reload(&self) {
		let (Some(tab), Some(root)) = (self.tab.upgrade(), self.root.upgrade()) else {
			return;
		};
		let sliders = tab
			.doc
			.borrow()
			.pane(self.pane)
			.map(|p| p.sliders())
			.unwrap_or_default();
		let mut controls = self.controls.borrow_mut();
		while controls.len() > sliders.len() {
			if let Some(c) = controls.pop() {
				root.remove_overlay(&c.root);
			}
		}
		for (n, s) in sliders.into_iter().take(model::MAX_SHOWN).enumerate() {
			match controls.get(n) {
				Some(c) if *c.slider.borrow() == s => c.read_value(),
				// The one that moves keeps its state until it rests.
				Some(c) if c.grab.get().is_some() || (c.moved.get() && !c.playing()) => {}
				Some(c) => {
					c.moved.set(false);
					c.show(s);
				}
				None => {
					let c = Control::new(&tab, self.pane, s, None);
					c.index.set(n);
					*c.layer.borrow_mut() = Rc::downgrade(&self.0);
					controls.push(c.clone());
					root.add_overlay(&c.root);
				}
			}
		}
	}

	/// Store what the sliders have not stored yet.
	pub fn flush(&self) {
		for c in self.controls() {
			c.flush();
		}
	}

	/// The sliders, in document order.
	pub fn controls(&self) -> Vec<Control> {
		self.controls.borrow().clone()
	}

	/// Move a slider so its corner is `(dx, dy)` pixels from where it stands, inside the page.
	fn shift(&self, c: &Control, dx: f64, dy: f64) {
		let Some(root) = self.root.upgrade() else { return };
		let (w, h) = (f64::from(root.width().max(1)), f64::from(root.height().max(1)));
		let (cw, ch) = (f64::from(c.root.width()), f64::from(c.root.height()));
		let place = c.slider.borrow().place;
		let at = |p: f64, d: f64, page: f64, size: f64| ((p * page + d).clamp(0.0, (page - size).max(0.0))) / page;
		c.slider.borrow_mut().place = [at(place[0], dx, w, cw), at(place[1], dy, h, ch)];
		root.queue_allocate();
	}
}

// ----- dialogs -----

/// A modal dialog of `body` with OK and Cancel; the button is OK, still without its action.
fn dialog(parent: &gtk::Window, title: &str, body: &impl IsA<gtk::Widget>) -> (gtk::Window, gtk::Button) {
	let dlg = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_homogeneous(true);
	bar.set_halign(gtk::Align::End);
	bar.append(&ok);
	bar.append(&cancel);
	let outer = gtk::Box::new(gtk::Orientation::Vertical, 12);
	for set in [
		gtk::Box::set_margin_top,
		gtk::Box::set_margin_bottom,
		gtk::Box::set_margin_start,
		gtk::Box::set_margin_end,
	] {
		set(&outer, 12);
	}
	outer.append(body);
	outer.append(&bar);
	dlg.set_child(Some(&outer));
	dlg.set_default_widget(Some(&ok));
	cancel.connect_clicked(dialogs::close_window);
	dialogs::add_escape(&dlg);
	(dlg, ok)
}

/// TI's words for a name a variable cannot have.
fn bad_name(name: &str) -> String {
	format!(
		"The variable name {name} cannot be used.\nMake sure that the name:\n\u{25c6}  does not begin with a digit\n\
		 \u{25c6}  does not contain spaces or special characters\n\
		 \u{25c6}  does not use underscore or period in invalid manner\n\
		 \u{25c6}  does not exceed the maximum length"
	)
}

/// The variable `name` if there is one, or TI's words about a name a slider cannot take.
fn numeric_or_new(tab: &DocTab, problem: usize, name: &str) -> Result<Option<Variable>, String> {
	if !valid_name(name) {
		return Err(bad_name(name));
	}
	let var = variable(tab, problem, name);
	if var.as_ref().is_some_and(|v| !model::numeric(v)) {
		return Err("Variable type can only be numeric.".into());
	}
	Ok(var)
}

/// The names of the problem's numeric variables.
fn numeric_names(tab: &DocTab, problem: usize) -> Vec<String> {
	tab.doc
		.borrow()
		.problem(problem)
		.map(|p| p.variables())
		.unwrap_or_default()
		.iter()
		.filter(|v| model::numeric(v) && !v.is_hidden())
		.map(|v| v.name.clone())
		.collect()
}

/// The fields of Slider Settings.
struct Fields {
	name: gtk::Entry,
	value: gtk::Entry,
	min: gtk::Entry,
	max: gtk::Entry,
	step: gtk::DropDown,
	step_value: gtk::Entry,
	style: gtk::DropDown,
	digits: gtk::DropDown,
	checks: [gtk::CheckButton; 3],
}

/// TI's Display Digits list: Auto, Float, Float 1 to 12, Fix 0 to 12.
fn digit_names() -> Vec<String> {
	["Auto".to_owned(), "Float".to_owned()]
		.into_iter()
		.chain((1..=12).map(|n| format!("Float {n}")))
		.chain((0..=12).map(|n| format!("Fix {n}")))
		.collect()
}

impl Fields {
	fn new(tab: &DocTab, problem: usize, s: &Slider, value: f64) -> (Fields, gtk::Grid) {
		let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
		let row = |r: i32, label: &str, w: &gtk::Widget| {
			let l = gtk::Label::builder().label(label).xalign(1.0).build();
			let name = label.trim_end_matches(':');
			w.set_widget_name(&name.to_lowercase().replace(' ', "-"));
			w.update_property(&[gtk::accessible::Property::Label(name)]);
			grid.attach(&l, 0, r, 1, 1);
			grid.attach(w, 1, r, 1, 1);
		};
		let entry = |text: &str| gtk::Entry::builder().text(text).activates_default(true).build();
		let f = Fields {
			name: entry(&s.name),
			value: entry(&text_of(value)),
			min: entry(&s.min),
			max: entry(&s.max),
			step: gtk::DropDown::from_strings(&["Automatic", "Enter Value..."]),
			step_value: entry(""),
			style: gtk::DropDown::from_strings(&["Horizontal", "Vertical"]),
			digits: gtk::DropDown::from_strings(&digit_names().iter().map(String::as_str).collect::<Vec<_>>()),
			checks: ["Minimized", "Show Variable", "Show Scale"].map(gtk::CheckButton::with_label),
		};
		// The problem's numbers, one click from the name.
		let names = numeric_names(tab, problem);
		let pick = gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
		let at = names.iter().position(|n| same_name(n, &s.name));
		pick.set_selected(at.map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
		pick.set_widget_name("variables");
		pick.update_property(&[gtk::accessible::Property::Label("Variables")]);
		pick.set_visible(!names.is_empty());
		let (name, shown) = (f.name.downgrade(), names);
		pick.connect_selected_notify(move |d| {
			if let (Some(e), Some(n)) = (name.upgrade(), shown.get(d.selected() as usize)) {
				e.set_text(n);
			}
		});
		// A variable that has a value brings it along.
		let (value, weak) = (f.value.downgrade(), tab.downgrade());
		f.name.connect_changed(move |e| {
			if let (Some(tab), Some(field)) = (weak.upgrade(), value.upgrade())
				&& let Some(v) = variable(&tab, problem, e.text().trim()).filter(model::numeric)
				&& let Some(v) = value_of(&v.value)
			{
				field.set_text(&text_of(v));
			}
		});
		f.name.set_hexpand(true);
		let pair = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		pair.append(&f.name);
		pair.append(&pick);
		let steps = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		steps.append(&f.step);
		steps.append(&f.step_value);
		row(0, "Variable:", pair.upcast_ref());
		f.name.set_widget_name("name");
		f.name.update_property(&[gtk::accessible::Property::Label("Variable")]);
		row(1, "Value:", f.value.upcast_ref());
		row(2, "Minimum:", f.min.upcast_ref());
		row(3, "Maximum:", f.max.upcast_ref());
		row(4, "Step Size:", steps.upcast_ref());
		f.step.update_property(&[gtk::accessible::Property::Label("Step Size")]);
		f.step_value.set_widget_name("step");
		f.step_value
			.update_property(&[gtk::accessible::Property::Label("Step Size value")]);
		row(5, "Style:", f.style.upcast_ref());
		row(6, "Display Digits:", f.digits.upcast_ref());
		for (i, (c, on)) in f
			.checks
			.iter()
			.zip([s.minimized, s.show_variable, s.show_scale])
			.enumerate()
		{
			c.set_active(on);
			grid.attach(c, 1, 7 + i as i32, 1, 1);
		}
		let own_step = value_of(&s.step).is_some_and(|v| v > 0.0);
		f.step.set_selected(own_step.into());
		if own_step {
			f.step_value.set_text(&s.step);
		}
		f.step_value.set_visible(own_step);
		let field = f.step_value.downgrade();
		f.step.connect_selected_notify(move |d| {
			if let Some(e) = field.upgrade() {
				e.set_visible(d.selected() == 1);
				if d.selected() == 1 {
					e.grab_focus();
				}
			}
		});
		f.style.set_selected(s.vertical.into());
		f.digits.set_selected(s.digits.into());
		(f, grid)
	}

	/// The slider the fields describe, or TI's message about the first wrong one.
	fn read(&self, tab: &DocTab, problem: usize, old: &Slider) -> Result<Slider, String> {
		let name = self.name.text().trim().to_owned();
		let var = numeric_or_new(tab, problem, &name)?;
		let text = |e: &gtk::Entry| plain(&e.text());
		let own_step = self.step.selected() == 1;
		let mut s = Slider {
			name,
			min: text(&self.min),
			max: text(&self.max),
			step: if own_step { text(&self.step_value) } else { "0".into() },
			vertical: self.style.selected() == 1,
			digits: u8::try_from(self.digits.selected()).unwrap_or(0),
			minimized: self.checks[0].is_active(),
			show_variable: self.checks[1].is_active(),
			show_scale: self.checks[2].is_active(),
			..old.clone()
		};
		if own_step && value_of(&s.step).is_none_or(|v| v <= 0.0) {
			return Err("Enter a valid step size value.".into());
		}
		if scale_of(&s).is_none() {
			return Err(BAD_RANGE.into());
		}
		let v = value_of(&self.value.text()).ok_or("Error: Invalid value(s)")?;
		if value_of(&s.value) != Some(v) {
			s.value = text_of(v);
		}
		if var.is_some_and(|x| x.is_locked() && value_of(&x.value) != Some(v)) {
			return Err("Error: Variable is locked.".into());
		}
		Ok(s)
	}
}

/// Slider Settings for `s`: `done` gets the new slider and its value.
fn settings(
	tab: &DocTab,
	parent: &gtk::Window,
	problem: usize,
	s: Slider,
	value: f64,
	done: impl Fn(&DocTab, Slider) + 'static,
) {
	let (fields, grid) = Fields::new(tab, problem, &s, value);
	let (dlg, ok) = dialog(parent, "Slider Settings", &grid);
	fields.name.grab_focus();
	let tab = tab.downgrade();
	ok.connect_clicked(move |b| {
		let (Some(tab), Some(win)) = (tab.upgrade(), b.root().and_downcast::<gtk::Window>()) else {
			return;
		};
		match fields.read(&tab, problem, &s) {
			Ok(s) => {
				let range = scale_of(&s).zip(value_of(&s.value));
				let outside = range.is_some_and(|(k, v)| v < k.min || v > k.max);
				done(&tab, s);
				let parent = win.transient_for();
				dialogs::close_window(b);
				if let Some(p) = parent.filter(|_| outside) {
					glib::spawn_future_local(async move {
						let text = "Current Value is outside slider range. Slider will not display properly.";
						dialogs::ask(&p, dialogs::WARNING, text, &["OK"], 0).await;
					});
				}
			}
			// The dialog stays open for a correction.
			Err(msg) => dialogs::show_error(&win, msg),
		}
	});
	dlg.present();
}

impl Control {
	/// Slider Settings.
	pub fn settings(&self) {
		self.flush();
		let Some((tab, win)) = self
			.tab
			.upgrade()
			.and_then(|t| Some((t.clone(), t.window()?.win.clone())))
		else {
			return;
		};
		if tab.is_read_only() {
			return;
		}
		let (s, v) = (self.slider.borrow().clone(), self.value.get().unwrap_or(1.0));
		let weak = Rc::downgrade(&self.0);
		settings(&tab, win.upcast_ref(), self.pane.problem, s, v, move |_, s| {
			if let Some(c) = weak.upgrade().map(Control) {
				c.take_settings(s);
			}
		});
	}

	fn take_settings(&self, s: Slider) {
		let Some(tab) = self.tab.upgrade() else { return };
		let problem = self.pane.problem;
		let value = new_value(&tab, problem, &s);
		if value.is_none() && s == *self.slider.borrow() {
			return;
		}
		let was = self.slider.borrow().clone();
		if self.put(&tab, "Slider Settings", s.clone(), value) {
			self.moved.set(false);
			self.live.forget();
			self.show(s.clone());
			// An animation leaves a passing value in the engine, also for the variable that the slider had.
			let was = Some(was).filter(|w| w.name != s.name);
			tell_engine(&tab, problem, was.into_iter().chain([s]).collect());
		}
	}
}

// ----- typing on the slider -----

/// The parts of a slider that open a field on a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
	Variable,
	Value,
	Minimum,
	Maximum,
}

impl Control {
	/// Where the value starts in `a = 1.`, from the control's left edge.
	fn value_left(&self) -> f64 {
		let before = format!("{} = ", self.slider.borrow().name);
		self.shape().label.0 + f64::from(self.root.create_pango_layout(Some(&before)).pixel_size().0)
	}

	/// A click at `(x, y)`: on the name, the value or an end of the scale it opens a field there.
	fn click(&self, x: f64, y: f64) {
		let on = |t: &gtk::Label| t.is_visible() && self.over(t, x, y);
		let field = match self.texts.iter().position(on) {
			Some(0) if x < self.value_left() => Field::Variable,
			Some(0) => Field::Value,
			Some(1) => Field::Minimum,
			Some(_) => Field::Maximum,
			None => return,
		};
		self.type_over(field);
	}

	/// Whether the point `(x, y)` of the control is on `part`.
	fn over(&self, part: &impl IsA<gtk::Widget>, x: f64, y: f64) -> bool {
		let at = self
			.root
			.compute_point(part, &gtk::graphene::Point::new(x as f32, y as f32));
		at.is_some_and(|p| part.contains(p.x().into(), p.y().into()))
	}

	/// A field over a part of the slider. Enter stores what is typed, Escape does not.
	fn type_over(&self, what: Field) {
		if self.tab.upgrade().is_none_or(|t| t.is_read_only()) || (what == Field::Value && !self.can_move()) {
			return;
		}
		self.flush();
		let (shape, s) = (self.shape(), self.slider.borrow().clone());
		let [low, high] = shape.ends.unwrap_or([shape.label; 2]);
		let ((left, top), old) = match what {
			Field::Variable => (shape.label, s.name),
			Field::Value => (
				(self.value_left(), shape.label.1),
				self.value.get().map(text_of).unwrap_or_default(),
			),
			Field::Minimum => (low, s.min),
			Field::Maximum => (high, s.max),
		};
		let field = gtk::Text::builder().text(&old).css_classes(["view"]).build();
		field.set_widget_name("slider-field");
		field.update_property(&[gtk::accessible::Property::Label(&format!("{what:?}"))]);
		let fit = |t: &gtk::Text| t.set_width_chars(i32::from(t.text_length()).max(3) + 1);
		fit(&field);
		field.connect_changed(fit);
		let weak = Rc::downgrade(&self.0);
		field.connect_activate(move |t| {
			let Some(c) = weak.upgrade().map(Control) else { return };
			match c.take_text(what, &t.text()) {
				Ok(()) => c.close_field(false),
				// The field stays open for a correction.
				Err(msg) => {
					if let Some(w) = c.tab.upgrade().and_then(|t| t.window()) {
						dialogs::show_error(w.win.upcast_ref(), msg);
					}
				}
			}
		});
		let keys = gtk::EventControllerKey::new();
		let weak = Rc::downgrade(&self.0);
		keys.connect_key_pressed(move |_, key, _, _| {
			if key != gdk::Key::Escape {
				return glib::Propagation::Proceed;
			}
			if let Some(c) = weak.upgrade().map(Control) {
				c.close_field(false);
			}
			glib::Propagation::Stop
		});
		field.add_controller(keys);
		let weak = Rc::downgrade(&self.0);
		field.connect_has_focus_notify(move |t| {
			let (weak, t) = (weak.clone(), t.clone());
			// The window's focus widget changes after this signal. Under a dialog it is still the field, which stays.
			glib::idle_add_local_once(move || {
				let Some(c) = weak.upgrade().map(Control) else { return };
				if !t.is_focus() && c.typing.borrow().as_ref().is_some_and(|(f, ..)| *f == t) {
					c.close_field(true);
				}
			});
		});
		self.root.put(&field, left, top);
		*self.typing.borrow_mut() = Some((field.clone(), what, old));
		field.grab_focus();
	}

	/// Whether `(x, y)` is in the open field.
	fn in_field(&self, x: f64, y: f64) -> bool {
		self.typing.borrow().as_ref().is_some_and(|(f, ..)| self.over(f, x, y))
	}

	/// Close the field; with `store` the document gets what was typed in it, when it is right.
	fn close_field(&self, store: bool) {
		let Some((field, what, old)) = self.typing.take() else {
			return;
		};
		if store && field.text() != old {
			let _ = self.take_text(what, &field.text());
		}
		if field.has_focus() {
			self.root.grab_focus();
		}
		self.root.remove(&field);
	}

	/// Store what was typed, or say in TI's words what is wrong with it.
	fn take_text(&self, what: Field, text: &str) -> Result<(), String> {
		let Some(tab) = self.tab.upgrade() else { return Ok(()) };
		let text = text.trim();
		let mut s = self.slider.borrow().clone();
		let number = "Error: Input argument must be numeric\nOnly inputs containing numeric values are allowed.";
		let value = match what {
			Field::Variable => {
				s.name = text.to_owned();
				let old = numeric_or_new(&tab, self.pane.problem, text)?;
				old.and_then(|v| value_of(&v.value)).or(self.value.get())
			}
			Field::Value => Some(value_of(text).ok_or(number)?),
			Field::Minimum | Field::Maximum => {
				value_of(text).ok_or(number)?;
				let end = if what == Field::Minimum { &mut s.min } else { &mut s.max };
				*end = plain(text);
				scale_of(&s).ok_or(BAD_RANGE)?;
				// The variable stays as it is, also when something else gave it its value.
				if s != *self.slider.borrow() && self.put(&tab, "Slider Settings", s.clone(), None) {
					self.show(s);
				}
				return Ok(());
			}
		};
		if let Some(v) = value.filter(|&v| value_of(&s.value) != Some(v)) {
			s.value = text_of(v);
		}
		self.take_settings(s);
		Ok(())
	}
}

// ----- new sliders -----

impl Layer {
	/// Insert Slider: Slider Settings for a new variable, then the slider at TI's place, to be moved from there.
	pub fn insert(&self) {
		self.flush();
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return;
		};
		let weak = Rc::downgrade(&self.0);
		ask_new(&tab, self.pane.problem, &self.controls(), move |_, s| {
			let Some(l) = weak.upgrade().map(Layer) else { return };
			if l.add("Insert Slider", vec![s])
				&& let Some(c) = l.controls().pop()
			{
				c.carry();
			}
		});
	}

	/// Add `sliders` with their values, as one undo step.
	fn add(&self, label: &str, sliders: Vec<Slider>) -> bool {
		let Some(tab) = self.tab.upgrade() else { return false };
		if self.controls().len() + sliders.len() > model::MAX_SHOWN {
			if let Some(w) = tab.window() {
				let msg = format!("A page can have {} sliders at most.", model::MAX_SHOWN);
				dialogs::show_error(w.win.upcast_ref(), msg);
			}
			return false;
		}
		let problem = self.pane.problem;
		let edits = sliders.iter().flat_map(|s| {
			let slider = Edit::Slider {
				pane: self.pane,
				edit: SliderEdit::Add(Box::new(s.clone())),
			};
			std::iter::once(slider).chain(new_value(&tab, problem, s))
		});
		let edits = edits.collect();
		if !tab.transaction(label, edits, Some(self.pane), true) {
			return false;
		}
		self.reload();
		tell_engine(&tab, problem, sliders);
		true
	}

	/// Create Sliders: when an entered graph (`typed`, in `params`) uses names without a value, ask which of them get
	/// a slider, then make those down the left side.
	pub fn offer(&self, typed: &[impl AsRef<str>], params: &[&str]) {
		let Some((tab, win)) = self
			.tab
			.upgrade()
			.and_then(|t| Some((t.clone(), t.window()?.win.clone())))
		else {
			return;
		};
		let mut undefined: Vec<String> = {
			let doc = tab.doc.borrow();
			let vars = doc
				.problem(self.pane.problem)
				.map(|p| p.variables())
				.unwrap_or_default();
			let bodies = typed.iter().filter_map(|t| nspire_math::parse(t.as_ref()).ok());
			bodies.flat_map(|b| model::undefined(&b, params, &vars)).collect()
		};
		undefined.sort();
		undefined.dedup();
		if undefined.is_empty() || undefined.len() > model::MAX_CREATED || tab.is_read_only() {
			return;
		}
		let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
		let question = gtk::Label::builder().label("Create a slider for:").xalign(0.0).build();
		body.append(&question);
		let checks: Vec<gtk::CheckButton> = undefined
			.iter()
			.map(|n| {
				let c = gtk::CheckButton::with_label(n);
				c.set_active(true);
				body.append(&c);
				c
			})
			.collect();
		let (dlg, ok) = dialog(win.upcast_ref(), "Create Sliders", &body);
		let weak = Rc::downgrade(&self.0);
		ok.connect_clicked(move |b| {
			let names: Vec<&String> = undefined
				.iter()
				.zip(&checks)
				.filter(|(_, c)| c.is_active())
				.map(|p| p.0)
				.collect();
			if let Some(l) = weak.upgrade().map(Layer) {
				l.create(&names);
			}
			dialogs::close_window(b);
		});
		GtkWindowExt::set_focus(&dlg, Some(&ok));
		dlg.present();
	}

	fn create(&self, names: &[&String]) {
		let places = model::stacked(names.len());
		let sliders: Vec<Slider> = names
			.iter()
			.zip(places)
			.map(|(n, place)| Slider {
				place,
				..Slider::new(n)
			})
			.collect();
		if !sliders.is_empty() {
			self.add("Create Sliders", sliders);
		}
	}
}

/// Slider Settings for a new slider on a page that has the sliders `there`; `done` gets it.
pub(super) fn ask_new(tab: &DocTab, problem: usize, there: &[Control], done: impl Fn(&DocTab, Slider) + 'static) {
	let Some(win) = tab.window().map(|w| w.win.clone()) else {
		return;
	};
	let vars = tab
		.doc
		.borrow()
		.problem(problem)
		.map(|p| p.variables())
		.unwrap_or_default();
	let used = there.iter().map(|c| c.state().1.name);
	let taken: Vec<String> = vars.into_iter().map(|v| v.name).chain(used).collect();
	let s = Slider::new(&model::free_name(taken.iter().map(String::as_str)));
	settings(tab, win.upcast_ref(), problem, s, 1.0, done);
}

/// Give the engine the document's values of the sliders' variables.
pub(super) fn tell_engine(tab: &DocTab, problem: usize, sliders: Vec<Slider>) {
	for s in &sliders {
		tab.moving
			.borrow_mut()
			.remove(&(problem, nspire_math::name_key(&s.name)));
	}
	let tab = tab.clone();
	glib::spawn_future_local(async move {
		for s in sliders {
			if let Some(v) = variable(&tab, problem, &s.name) {
				drive(&tab, problem, s.name, &v.value, false).await;
			}
		}
	});
}
