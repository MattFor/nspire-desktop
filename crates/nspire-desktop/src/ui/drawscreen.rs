//! The drawing screen of a TI-Basic program. As on the handheld it takes the whole Calculator page, `Running…` and
//! then `Finished` above 318 × 212 pixels, from the first drawing command until a key leaves it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{cairo, glib};
use nspire_basic::Draw;
use nspire_math::MathNode;
use nspire_python::{Canvas, DrawOp, PenSize, PenStyle, Rgb};

/// TI's page is 320 × 240: a dark title, a strip, and the screen in a frame one pixel wide.
const PAGE: (f64, f64) = (320.0, 240.0);
const TITLE: f64 = 23.0;
const TOP: f64 = 27.0;
/// Most characters of a `DrawText`, some fifteen screen widths.
const MAX_TEXT: usize = 1024;
/// The pixels of a `DrawText` below its baseline; its y is their bottom.
const DESCENT: i32 = 3;
/// How often a running program's drawing is shown.
const FRAME: Duration = Duration::from_millis(33);

/// What a program draws: the CAS thread adds to it, the page shows it.
#[derive(Default)]
pub struct DrawScreen {
	canvas: Mutex<Canvas>,
	changed: AtomicBool,
	finished: AtomicBool,
	failed: AtomicBool,
}

impl DrawScreen {
	/// One drawing command.
	pub fn draw(&self, what: Draw) {
		if let Ok(mut c) = self.canvas.lock() {
			super::python::draw(&mut c, &ops(what));
		}
		self.changed.store(true, Ordering::Release);
	}

	/// The program ended: what its buffer still holds shows, the title says so, and a key leaves the screen. After an
	/// error the screen closes at once.
	pub fn finish(&self, failed: bool) {
		self.draw(Draw::PaintBuffer);
		self.failed.store(failed, Ordering::Release);
		self.finished.store(true, Ordering::Release);
	}

	/// The drawing as a 318 × 212 picture.
	pub fn picture(&self) -> Option<cairo::ImageSurface> {
		super::python::render(&*self.canvas.lock().ok()?)
	}
}

fn text(v: &MathNode) -> String {
	match v {
		MathNode::Str(s) => s.clone(),
		v => nspire_math::chars::to_unicode(&nspire_math::to_linear(v)),
	}
}

/// The canvas's operations for a command.
fn ops(what: Draw) -> Vec<DrawOp> {
	let line = |(x1, y1), (x2, y2)| DrawOp::Line { x1, y1, x2, y2 };
	vec![match what {
		Draw::Line(a, b) => line(a, b),
		Draw::Rect((x, y), (w, h), false) => DrawOp::Rect { x, y, w, h },
		Draw::Rect((x, y), (w, h), true) => DrawOp::FillRect { x, y, w, h },
		Draw::Circle((x, y), r, false) => DrawOp::Circle { x, y, r },
		Draw::Circle((x, y), r, true) => DrawOp::FillCircle { x, y, r },
		Draw::Arc((x, y), (w, h), (start, span), fill) => {
			let (start, span) = (f64::from(start), f64::from(span));
			if fill {
				DrawOp::FillArc {
					x,
					y,
					w,
					h,
					start,
					span,
				}
			} else {
				DrawOp::Arc {
					x,
					y,
					w,
					h,
					start,
					span,
				}
			}
		}
		Draw::Poly(points, true) => DrawOp::FillPoly(points),
		// The canvas's own outline joins the ends.
		Draw::Poly(points, false) => return points.windows(2).map(|p| line(p[0], p[1])).collect(),
		Draw::Text((x, y), values) => {
			let all: String = values.iter().map(text).collect();
			// Cairo's show_text panics on a NUL.
			let text = all.chars().filter(|&c| c != '\0').take(MAX_TEXT).collect();
			// The canvas takes the baseline.
			let y = y.saturating_sub(DESCENT);
			DrawOp::Text { x, y, text }
		}
		Draw::Plot((x, y), shape) => DrawOp::PlotXY { x, y, shape },
		Draw::Clear(part) => DrawOp::Clear(part.map(|((x, y), (w, h))| (x, y, w, h))),
		Draw::Color(r, g, b) => DrawOp::SetColor(Rgb { r, g, b }),
		Draw::Pen(size, style) => DrawOp::SetPen(
			match size {
				1 => PenSize::Thin,
				2 => PenSize::Medium,
				_ => PenSize::Thick,
			},
			match style {
				1 => PenStyle::Solid,
				2 => PenStyle::Dotted,
				_ => PenStyle::Dashed,
			},
		),
		Draw::UseBuffer => DrawOp::UseBuffer,
		Draw::PaintBuffer => DrawOp::PaintBuffer,
		Draw::Window => return Vec::new(),
	}]
}

/// Puts `screen` over the widgets of the page `root`. While the program runs, `running` gets the keys (Break and
/// `getKey()`); after it any key, or a click, brings the page back and calls `left`.
pub fn open(
	root: &gtk::Box,
	screen: Arc<DrawScreen>,
	running: impl Fn(gtk::gdk::Key, gtk::gdk::ModifierType) -> glib::Propagation + 'static,
	left: impl Fn() + 'static,
) {
	let mut below = Vec::new();
	let mut child = root.first_child();
	while let Some(w) = child {
		child = w.next_sibling();
		if w.is_visible() && !w.is::<gtk::Popover>() {
			w.set_visible(false);
			below.push(w);
		}
	}
	let area = gtk::DrawingArea::builder()
		.hexpand(true)
		.vexpand(true)
		.focusable(true)
		.build();
	area.set_widget_name("program-screen");
	area.update_property(&[gtk::accessible::Property::Label("Drawing screen")]);
	let s = screen.clone();
	area.set_draw_func(move |_, cr, w, h| {
		// A cairo error stops this frame only.
		let _ = paint(cr, &s, f64::from(w), f64::from(h));
	});
	root.append(&area);
	area.grab_focus();

	let r = root.clone();
	let leave = std::rc::Rc::new(move |area: &gtk::Widget| {
		if area.parent().is_none() {
			return;
		}
		r.remove(area);
		below.iter().for_each(|w| w.set_visible(true));
		left();
	});
	let keys = super::keypad::controller();
	let (s, l) = (screen.clone(), leave.clone());
	keys.connect_key_pressed(move |c, key, _, state| {
		if !s.finished.load(Ordering::Acquire) {
			return running(key, state);
		}
		// Shortcuts keep their work, and a modifier alone is no key.
		if state.intersects(gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::ALT_MASK)
			|| c.current_event()
				.and_then(|e| e.downcast::<gtk::gdk::KeyEvent>().ok())
				.is_some_and(|e| e.is_modifier())
		{
			return glib::Propagation::Proceed;
		}
		if let Some(w) = c.widget() {
			l(&w);
		}
		glib::Propagation::Stop
	});
	area.add_controller(keys);
	let click = gtk::GestureClick::new();
	let (s, l) = (screen.clone(), leave.clone());
	click.connect_released(move |c, _, _, _| {
		if let Some(w) = c.widget().filter(|_| s.finished.load(Ordering::Acquire)) {
			l(&w);
		}
	});
	area.add_controller(click);

	let weak = area.downgrade();
	glib::timeout_add_local(FRAME, move || {
		let Some(area) = weak.upgrade() else {
			return glib::ControlFlow::Break;
		};
		let finished = screen.finished.load(Ordering::Acquire);
		if screen.changed.swap(false, Ordering::AcqRel) || finished {
			area.queue_draw();
		}
		if finished {
			if screen.failed.load(Ordering::Acquire) {
				leave(area.upcast_ref());
			}
			glib::ControlFlow::Break
		} else {
			glib::ControlFlow::Continue
		}
	});
}

fn paint(cr: &cairo::Context, screen: &DrawScreen, width: f64, height: f64) -> Result<(), cairo::Error> {
	let scale = (width / PAGE.0).min(height / PAGE.1);
	cr.translate((width - PAGE.0 * scale) / 2.0, (height - PAGE.1 * scale) / 2.0);
	cr.scale(scale, scale);
	cr.set_source_rgb(0.2, 0.2, 0.2);
	cr.rectangle(0.0, 0.0, PAGE.0, PAGE.1);
	cr.fill()?;
	cr.set_source_rgb(0.5, 0.5, 0.58);
	cr.rectangle(0.0, TITLE, PAGE.0, TOP - TITLE);
	cr.fill()?;
	cr.set_source_rgb(1.0, 1.0, 1.0);
	cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
	cr.set_font_size(12.0);
	cr.move_to(7.0, 16.0);
	cr.show_text(if screen.finished.load(Ordering::Acquire) {
		"Finished"
	} else {
		"Running…"
	})?;
	if let Some(picture) = screen.picture() {
		cr.set_source_surface(&picture, 1.0, TOP)?;
		// Whole pixels, as the handheld shows them.
		cr.source().set_filter(cairo::Filter::Nearest);
		cr.paint()?;
	}
	Ok(())
}
