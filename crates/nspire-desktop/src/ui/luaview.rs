//! A Lua page running its script (editor-design 7.9.1): `on.paint` draws on a white page, timers, keys and the mouse
//! reach the script's `on.*` handlers, and errors show under the page. The script runs in a confined
//! `nspire-lua-host`; the page going away stops it.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use nspire_doc::apps::LuaScript;
use nspire_lua::{DrawOp, Event, Request, Session};

/// The host ends a request with an error after 1 s; the app kills it after this.
const BUDGET: Duration = Duration::from_secs(2);

struct State {
	session: RefCell<Option<Session>>,
	source: String,
	started: Cell<bool>,
	timer: RefCell<Option<glib::SourceId>>,
	area: glib::WeakRef<gtk::DrawingArea>,
	error: glib::WeakRef<gtk::Label>,
	/// `1.1`: the page's number, for TI's error page.
	page: String,
	/// No timer tick or redraw before this: a slow handler or paint leaves the GUI thread free four times as long as
	/// it took.
	rest_until: Cell<Option<Instant>>,
	/// A redraw waits for the rest to end.
	redraw_due: Cell<bool>,
}

impl Drop for State {
	fn drop(&mut self) {
		if let Some(id) = self.timer.take() {
			id.remove();
		}
	}
}

impl State {
	/// Stops the script and puts TI's error page in place of the page **[TI]**.
	fn fail(&self, message: &str) {
		self.stop();
		let (area, label, text) = (self.area.clone(), self.error.clone(), error_page(&self.page, message));
		// on.paint fails inside the draw function, where GTK ignores the switch: make it once GTK is out.
		glib::idle_add_local_once(move || {
			if let Some(a) = area.upgrade() {
				a.set_visible(false);
			}
			if let Some(l) = label.upgrade() {
				l.set_text(&text);
				l.set_visible(true);
			}
		});
	}

	/// Sends `req`; a script that ran too long or died stops for good, as Break does.
	fn send(self: &Rc<Self>, req: Request) -> Vec<DrawOp> {
		let reply = match self.session.borrow_mut().as_mut() {
			Some(s) => s.request(req, BUDGET),
			None => return Vec::new(),
		};
		match reply {
			Ok(r) => {
				self.events(r.events);
				r.ops
			}
			Err(e) => {
				self.stop();
				self.fail(&e.to_string());
				Vec::new()
			}
		}
	}

	fn stop(&self) {
		self.session.borrow_mut().take();
		if let Some(id) = self.timer.take() {
			id.remove();
		}
	}

	fn events(self: &Rc<Self>, events: Vec<Event>) {
		for e in events {
			match e {
				Event::Error(m) => self.fail(&m),
				Event::Invalidate => self.redraw(),
				Event::Timer(period) => {
					if let Some(id) = self.timer.take() {
						id.remove();
					}
					if let Some(p) = period {
						let weak = Rc::downgrade(self);
						let id = glib::timeout_add_local(p, move || tick(&weak));
						*self.timer.borrow_mut() = Some(id);
					}
				}
				Event::Print(_) => {}
			}
		}
	}

	fn handler(self: &Rc<Self>, name: &str, args: &[String]) {
		self.send(Request::Handler { name, args });
	}

	/// Rests four times as long as the work since `t0` took; an earlier, longer rest stays.
	fn rest(&self, t0: Instant) {
		let until = Instant::now() + t0.elapsed() * 4;
		self.rest_until
			.set(Some(self.rest_until.get().map_or(until, |t| t.max(until))));
	}

	/// Redraws now, or once when the rest ends (an `on.paint` that invalidates would redraw at once again).
	fn redraw(self: &Rc<Self>) {
		let wait = self
			.rest_until
			.get()
			.map_or(Duration::ZERO, |t| t.saturating_duration_since(Instant::now()));
		if wait.is_zero() {
			if let Some(a) = self.area.upgrade() {
				a.queue_draw();
			}
		} else if !self.redraw_due.replace(true) {
			let weak = Rc::downgrade(self);
			glib::timeout_add_local_once(wait, move || {
				if let Some(st) = weak.upgrade() {
					st.redraw_due.set(false);
					st.redraw();
				}
			});
		}
	}
}

fn tick(weak: &Weak<State>) -> glib::ControlFlow {
	let Some(st) = weak.upgrade() else {
		return glib::ControlFlow::Break;
	};
	let t0 = Instant::now();
	if st.rest_until.get().is_some_and(|t| t0 < t) {
		return glib::ControlFlow::Continue;
	}
	st.handler("timer", &[]);
	st.rest(t0);
	if st.session.borrow().is_some() {
		glib::ControlFlow::Continue
	} else {
		// stop() already took the source id; returning Break removes it.
		glib::ControlFlow::Break
	}
}

/// TI's text for a script error on page `page`: `Line N:` and Lua's message, or TI's memory notice.
pub fn error_page(page: &str, message: &str) -> String {
	// A label refuses a NUL; a script can put one in its message.
	let message = &message.replace('\0', "");
	if message == "not enough memory" {
		return "Insufficient Memory\n\nThis application was stopped because of insufficient available memory.".into();
	}
	let detail = message
		.strip_prefix("script:")
		.and_then(|m| m.split_once(": "))
		.filter(|(line, _)| line.parse::<u32>().is_ok())
		.map_or_else(|| message.to_owned(), |(line, m)| format!("Line {line}:\n{m}"));
	format!(
		"Error\n\nPage {page} has encountered an error.\nPlease contact the author with the following information.\n\n{detail}"
	)
}

/// The page for `script` on `pane`.
pub fn new(script: &LuaScript, pane: nspire_doc::PaneId) -> gtk::Widget {
	let Some(host) = nspire_lua::locate_host() else {
		let l = gtk::Label::new(Some(
			"This page runs a Lua script, which needs nspire-lua-host. It comes with Nspire Desktop but was not \
			 found. Install the app again, or see docs/install.md to build it.",
		));
		l.set_wrap(true);
		return l.upcast();
	};
	let area = gtk::DrawingArea::new();
	area.set_hexpand(true);
	area.set_vexpand(true);
	area.set_focusable(true);
	area.update_property(&[gtk::accessible::Property::Label("Lua page")]);
	let error = gtk::Label::new(None);
	error.set_xalign(0.0);
	error.set_yalign(0.0);
	error.set_wrap(true);
	error.set_selectable(true);
	error.set_visible(false);
	error.set_vexpand(true);
	error.add_css_class("lua-error");
	let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
	root.append(&area);
	root.append(&error);
	let session = match Session::start(&host) {
		Ok(s) => Some(s),
		Err(e) => {
			error.set_text(&format!("The script could not start: {e}"));
			error.set_visible(true);
			None
		}
	};
	let st = Rc::new(State {
		session: RefCell::new(session),
		source: script.source.clone(),
		started: Cell::new(false),
		timer: RefCell::new(None),
		area: area.downgrade(),
		error: error.downgrade(),
		page: format!("{}.{}", pane.problem + 1, pane.page + 1),
		rest_until: Cell::new(None),
		redraw_due: Cell::new(false),
	});
	let s = st.clone();
	area.connect_resize(move |_, w, h| {
		let (width, height) = (w.max(0) as u32, h.max(0) as u32);
		if s.started.replace(true) {
			s.handler("resize", &[width.to_string(), height.to_string()]);
		} else {
			let source = s.source.clone();
			s.send(Request::Start {
				source: &source,
				width,
				height,
			});
		}
	});
	let s = st.clone();
	area.set_draw_func(move |_, cr, w, h| {
		cr.set_source_rgb(1.0, 1.0, 1.0);
		let _ = cr.paint();
		if !s.started.get() {
			return;
		}
		let t0 = Instant::now();
		let ops = s.send(Request::Paint {
			width: w.max(0) as u32,
			height: h.max(0) as u32,
		});
		render(cr, &ops);
		s.rest(t0);
	});
	let keys = gtk::EventControllerKey::new();
	let s = st.clone();
	keys.connect_key_pressed(move |_, key, _, mods| {
		if mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
			return glib::Propagation::Proceed;
		}
		let arrow = |d: &str| ("arrowKey", vec![d.to_string()]);
		let (name, args) = match key {
			gdk::Key::Return | gdk::Key::KP_Enter => ("enterKey", Vec::new()),
			gdk::Key::Escape => ("escapeKey", Vec::new()),
			gdk::Key::Tab => ("tabKey", Vec::new()),
			gdk::Key::BackSpace => ("backspaceKey", Vec::new()),
			gdk::Key::Delete => ("deleteKey", Vec::new()),
			gdk::Key::Up => arrow("up"),
			gdk::Key::Down => arrow("down"),
			gdk::Key::Left => arrow("left"),
			gdk::Key::Right => arrow("right"),
			k => match k.to_unicode().filter(|c| !c.is_control()) {
				Some(c) => ("charIn", vec![c.to_string()]),
				None => return glib::Propagation::Proceed,
			},
		};
		s.handler(name, &args);
		glib::Propagation::Stop
	});
	area.add_controller(keys);
	let click = gtk::GestureClick::new();
	let s = st.clone();
	click.connect_pressed(move |g, _, x, y| {
		if let Some(w) = g.widget() {
			w.grab_focus();
		}
		s.handler("mouseDown", &[x.round().to_string(), y.round().to_string()]);
	});
	let s = st.clone();
	click.connect_released(move |_, _, x, y| s.handler("mouseUp", &[x.round().to_string(), y.round().to_string()]));
	area.add_controller(click);
	root.upcast()
}

/// Draws the recorded calls from TI's defaults: black, sans-serif 12, a thin solid pen.
/// Points of one polygon drawn: plenty for a 318 x 212 page.
const MAX_POINTS: usize = 4096;

fn render(cr: &cairo::Context, ops: &[DrawOp]) {
	cr.set_source_rgb(0.0, 0.0, 0.0);
	cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
	cr.set_font_size(12.0);
	cr.set_line_width(1.0);
	for op in ops {
		match op {
			DrawOp::Color(r, g, b) => {
				cr.set_source_rgb(f64::from(*r) / 255.0, f64::from(*g) / 255.0, f64::from(*b) / 255.0)
			}
			DrawOp::Font {
				serif,
				bold,
				italic,
				size,
			} => {
				let slant = if *italic {
					cairo::FontSlant::Italic
				} else {
					cairo::FontSlant::Normal
				};
				let weight = if *bold {
					cairo::FontWeight::Bold
				} else {
					cairo::FontWeight::Normal
				};
				cr.select_font_face(if *serif { "Serif" } else { "Sans" }, slant, weight);
				cr.set_font_size(size.clamp(1.0, 400.0));
			}
			DrawOp::Pen { width, broken } => {
				cr.set_line_width(*width);
				cr.set_dash(if *broken { &[3.0, 3.0] } else { &[] }, 0.0);
			}
			DrawOp::Text { text, x, y, align } => {
				let Ok(fe) = cr.font_extents() else { continue };
				let base = match align.as_str() {
					"baseline" => *y,
					"bottom" => y - fe.descent(),
					"middle" => y + (fe.ascent() - fe.descent()) / 2.0,
					_ => y + fe.ascent(),
				};
				cr.move_to(*x, base);
				// cairo panics on a NUL, which would abort the app inside GTK's draw callback.
				let _ = cr.show_text(&text.replace('\0', ""));
			}
			DrawOp::Rect { x, y, w, h, fill } => {
				cr.rectangle(*x, *y, *w, *h);
				let _ = if *fill { cr.fill() } else { cr.stroke() };
			}
			DrawOp::Line(a, b, c, d) => {
				cr.move_to(*a, *b);
				cr.line_to(*c, *d);
				let _ = cr.stroke();
			}
			DrawOp::Poly { points, fill } => {
				for (i, (x, y)) in points.iter().take(MAX_POINTS).enumerate() {
					if i == 0 { cr.move_to(*x, *y) } else { cr.line_to(*x, *y) }
				}
				if *fill {
					cr.close_path();
					let _ = cr.fill();
				} else {
					let _ = cr.stroke();
				}
			}
			DrawOp::Arc {
				rect: [x, y, w, h],
				start,
				sweep,
				fill,
			} => {
				// cairo draws every turn of a huge sweep, up to 65 536 of them.
				let sweep = if sweep.is_finite() {
					sweep.clamp(-360.0, 360.0)
				} else {
					0.0
				};
				let (cx, cy) = (x + w / 2.0, y + h / 2.0);
				let (a0, a1) = (-start * PI / 180.0, -(start + sweep) * PI / 180.0);
				cr.save().ok();
				cr.translate(cx, cy);
				cr.scale((w / 2.0).max(0.01), (h / 2.0).max(0.01));
				if *fill {
					cr.move_to(0.0, 0.0);
				} else {
					cr.new_path();
				}
				if sweep >= 0.0 {
					cr.arc_negative(0.0, 0.0, 1.0, a0, a1)
				} else {
					cr.arc(0.0, 0.0, 1.0, a0, a1)
				}
				cr.restore().ok();
				let _ = if *fill { cr.fill() } else { cr.stroke() };
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::error_page;

	#[test]
	fn error_page_as_ti_shows_it() {
		let head = "Error\n\nPage 2.3 has encountered an error.\nPlease contact the author with the following information.\n\n";
		assert_eq!(
			error_page("2.3", "script:4: attempt to index local 't' (a nil value)"),
			format!("{head}Line 4:\nattempt to index local 't' (a nil value)")
		);
		assert_eq!(
			error_page("2.3", "the script ran too long"),
			format!("{head}the script ran too long")
		);
		assert!(error_page("1.1", "not enough memory").starts_with("Insufficient Memory\n\n"));
		assert!(error_page("1.1", "script:2: a\0b").ends_with("Line 2:\nab"));
	}

	#[test]
	fn one_paint_stays_cheap() {
		use nspire_lua::DrawOp;
		let surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 318, 212).unwrap();
		let cr = gtk::cairo::Context::new(&surface).unwrap();
		let arc = DrawOp::Arc {
			rect: [0.0, 0.0, 200.0, 200.0],
			start: 0.0,
			sweep: 1e9,
			fill: false,
		};
		let ops: Vec<DrawOp> = std::iter::repeat_n(arc, 1000)
			.chain([
				DrawOp::Text {
					text: "a\0b".into(),
					x: 0.0,
					y: 0.0,
					align: "top".into(),
				},
				DrawOp::Poly {
					points: (0..1_000_000)
						.map(|i| (f64::from(i % 300), f64::from(i % 200)))
						.collect(),
					fill: true,
				},
			])
			.collect();
		// CPU time of this thread: the paint's own cost, which a busy machine does not inflate as it does wall time.
		let cpu = || {
			let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
			std::time::Duration::from_nanos(stat.split_whitespace().next().unwrap().parse().unwrap())
		};
		let t = cpu();
		super::render(&cr, &ops);
		assert!(cpu() - t < std::time::Duration::from_secs(1), "{:?}", cpu() - t);
	}
}
