//! One Lua page's script on its own thread. The thread owns the script's `Session`, its timer and its repaints, and
//! draws each `on.paint` into a texture, so a slow, stuck or hostile script never holds up the main loop: the page
//! posts events and takes finished pictures.

use std::collections::VecDeque;
use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use gtk::{cairo, gdk, glib, pango};
use nspire_lua::{Breaker, DrawOp, Event, Request, Session, Step};

/// The host ends a request with an error after 1 s; the app kills it after this.
const BUDGET: Duration = Duration::from_secs(2);
/// At most one repaint in this time.
const FRAME: Duration = Duration::from_millis(16);
/// Drawing one paint stops after this.
const DRAW: Duration = Duration::from_secs(1);
/// Events that wait while a handler runs; later ones are dropped.
const MAX_WAITING: usize = 64;
/// Points of one polygon drawn: plenty for a 318 x 212 page.
const MAX_POINTS: usize = 4096;
/// Pixels a coordinate can lie outside the page; cairo works through every dash of a line.
const FAR: f64 = 10_000.0;

/// The page as the script sees it, and the device pixels of one of its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
	/// The page's width in TI's pixels.
	pub width: u32,
	/// Its height.
	pub height: u32,
	/// Device pixels of one.
	pub scale: f64,
}

/// What the script gives the page.
pub enum Out {
	/// The page after an `on.paint`, and the size it was drawn for.
	Frame(gdk::MemoryTexture, Size),
	/// The script stopped for good: its error, or why it could not run.
	Failed(String),
}

type Posted = (&'static str, Vec<String>);

#[derive(Default)]
struct Queue {
	events: VecDeque<Posted>,
	size: Option<Size>,
	stop: bool,
	breaker: Option<Breaker>,
}

#[derive(Default)]
struct Shared {
	queue: Mutex<Queue>,
	wake: Condvar,
}

impl Shared {
	fn lock(&self) -> MutexGuard<'_, Queue> {
		self.queue.lock().unwrap_or_else(PoisonError::into_inner)
	}
}

/// A running script; dropping it stops the script at once, whatever it does.
pub struct Worker {
	shared: Arc<Shared>,
	/// What the script gives, until it stops.
	pub out: async_channel::Receiver<Out>,
}

impl Worker {
	/// Runs `source` in the host program `host`.
	pub fn spawn(host: PathBuf, source: String, size: Size) -> Worker {
		let shared = Arc::<Shared>::default();
		let (tx, out) = async_channel::bounded(2);
		let queue = shared.clone();
		let spawned = std::thread::Builder::new().name("nspire-lua".into()).spawn(move || {
			let failed = match Session::start(&host) {
				Ok(session) => {
					{
						let mut q = queue.lock();
						if q.stop {
							return;
						}
						q.breaker = Some(session.breaker());
					}
					let mut run = Run::new(session, &queue, &tx, size);
					run.run(&source);
					run.failed
				}
				Err(e) => Some(format!("The script could not start: {e}")),
			};
			if let Some(m) = failed {
				let _ = tx.send_blocking(Out::Failed(m));
			}
		});
		if let Err(e) = spawned {
			eprintln!("nspire-desktop: cannot start a script thread: {e}");
		}
		Worker { shared, out }
	}

	/// Calls `on.NAME` with `args` once the script is free.
	pub fn event(&self, name: &'static str, args: Vec<String>) {
		let mut q = self.shared.lock();
		// Only the newest place of the pointer counts.
		if name == "mouseMove" && q.events.back().is_some_and(|(n, _)| *n == name) {
			q.events.pop_back();
		}
		if q.events.len() < MAX_WAITING {
			q.events.push_back((name, args));
		}
		self.shared.wake.notify_one();
	}

	/// Lays the page out anew.
	pub fn resize(&self, size: Size) {
		self.shared.lock().size = Some(size);
		self.shared.wake.notify_one();
	}
}

impl Drop for Worker {
	fn drop(&mut self) {
		let mut q = self.shared.lock();
		q.stop = true;
		if let Some(b) = &q.breaker {
			b.trigger();
		}
		self.shared.wake.notify_one();
	}
}

struct Run<'a> {
	session: Session,
	shared: &'a Shared,
	out: &'a async_channel::Sender<Out>,
	text: Text,
	size: Size,
	timer: Option<(Duration, Instant)>,
	/// The page waits for an `on.paint`.
	dirty: bool,
	failed: Option<String>,
}

impl<'a> Run<'a> {
	fn new(session: Session, shared: &'a Shared, out: &'a async_channel::Sender<Out>, size: Size) -> Run<'a> {
		Run {
			session,
			shared,
			out,
			text: Text::new(),
			size,
			timer: None,
			dirty: true,
			failed: None,
		}
	}

	fn run(&mut self, source: &str) {
		let Size { width, height, .. } = self.size;
		self.send(Request::Start { source, width, height });
		let mut next_paint = Instant::now();
		while self.failed.is_none() {
			let Some((size, events)) = self.wait(self.dirty.then_some(next_paint)) else {
				return;
			};
			if let Some(size) = size {
				let same = (size.width, size.height) == (self.size.width, self.size.height);
				self.size = size;
				self.dirty = true;
				if !same {
					self.handler("resize", &[size.width.to_string(), size.height.to_string()]);
				}
			}
			for (name, args) in events {
				self.handler(name, &args);
			}
			let now = Instant::now();
			if let Some((period, at)) = self.timer
				&& now >= at
			{
				// A late tick is not made up for.
				self.timer = Some((period, (at + period).max(now)));
				self.handler("timer", &[]);
			}
			if self.dirty && Instant::now() >= next_paint {
				next_paint = Instant::now() + FRAME;
				self.dirty = false;
				self.paint();
			}
		}
	}

	/// The next size and events, or none of them at the timer's or the repaint's time; `None` to stop.
	fn wait(&self, paint: Option<Instant>) -> Option<(Option<Size>, VecDeque<Posted>)> {
		let until = [paint, self.timer.map(|t| t.1)].into_iter().flatten().min();
		let mut q = self.shared.lock();
		loop {
			if q.stop {
				return None;
			}
			let left = until.map(|t| t.saturating_duration_since(Instant::now()));
			if q.size.is_some() || !q.events.is_empty() || left.is_some_and(|d| d.is_zero()) {
				return Some((q.size.take(), std::mem::take(&mut q.events)));
			}
			let wake = &self.shared.wake;
			q = match left {
				Some(d) => wake.wait_timeout(q, d).unwrap_or_else(PoisonError::into_inner).0,
				None => wake.wait(q).unwrap_or_else(PoisonError::into_inner),
			};
		}
	}

	fn handler(&mut self, name: &str, args: &[String]) {
		self.send(Request::Handler { name, args });
	}

	/// Sends `req` unless the script stopped; an error, an overrun or a crash stops it for good, as Break does.
	fn send(&mut self, req: Request) -> Vec<DrawOp> {
		if self.failed.is_some() {
			return Vec::new();
		}
		let (text, timer, dirty, failed) = (&self.text, &mut self.timer, &mut self.dirty, &mut self.failed);
		let reply = self.session.request_with(req, BUDGET, &mut |step| {
			match step {
				Step::Event(Event::Error(m)) => {
					failed.get_or_insert(m);
				}
				Step::Event(Event::Timer(period)) => *timer = period.map(|p| (p, Instant::now() + p)),
				Step::Event(Event::Invalidate) => *dirty = true,
				Step::Event(Event::Print(_)) => {}
				Step::Ask(q) => return Some(answer(text, q)),
			}
			Some(Vec::new())
		});
		reply.unwrap_or_else(|e| {
			self.failed.get_or_insert(e.to_string());
			Vec::new()
		})
	}

	fn paint(&mut self) {
		let Size { width, height, .. } = self.size;
		let ops = self.send(Request::Paint { width, height });
		if self.failed.is_none()
			&& let Some(frame) = self.text.frame(self.size, &ops)
			&& self.out.send_blocking(Out::Frame(frame, self.size)).is_err()
		{
			self.shared.lock().stop = true;
		}
	}
}

fn answer(text: &Text, q: &[String]) -> Vec<String> {
	match q {
		[name, family, style, size, s] if name == "measure" => {
			let size = size.parse().unwrap_or(12.0);
			let (w, h) = text.measure(&Font::new(family == "serif", style, size), s);
			vec![w.to_string(), h.to_string()]
		}
		_ => Vec::new(),
	}
}

/// The font of a `gc`.
struct Font {
	serif: bool,
	bold: bool,
	italic: bool,
	size: f64,
}

impl Font {
	fn new(serif: bool, style: &str, size: f64) -> Font {
		Font {
			serif,
			bold: style.contains('b'),
			italic: style.contains('i'),
			size,
		}
	}
}

/// Lays text out the same way to measure it and to draw it.
struct Text(pango::Context);

impl Text {
	fn new() -> Text {
		let context = pango::prelude::FontMapExt::create_context(&pangocairo::FontMap::default());
		// Widths that do not depend on the zoom.
		context.set_round_glyph_positions(false);
		if let Ok(mut o) = cairo::FontOptions::new() {
			o.set_hint_style(cairo::HintStyle::None);
			o.set_hint_metrics(cairo::HintMetrics::Off);
			pangocairo::functions::context_set_font_options(&context, Some(&o));
		}
		Text(context)
	}

	fn layout(&self, font: &Font, text: &str) -> pango::Layout {
		let mut d = pango::FontDescription::new();
		d.set_family(if font.serif { "Serif" } else { "Sans" });
		if font.bold {
			d.set_weight(pango::Weight::Bold);
		}
		if font.italic {
			d.set_style(pango::Style::Italic);
		}
		d.set_absolute_size(font.size.clamp(1.0, 400.0) * f64::from(pango::SCALE));
		let l = pango::Layout::new(&self.0);
		l.set_font_description(Some(&d));
		l.set_single_paragraph_mode(true);
		// Pango refuses a NUL.
		l.set_text(&text.replace('\0', ""));
		l
	}

	fn measure(&self, font: &Font, text: &str) -> (f64, f64) {
		let (w, h) = self.layout(font, text).size();
		(pixels(w), pixels(h))
	}

	/// The page after `ops`, in device pixels.
	fn frame(&self, size: Size, ops: &[DrawOp]) -> Option<gdk::MemoryTexture> {
		let device = |v: u32| (f64::from(v) * size.scale).ceil().clamp(1.0, 8192.0) as i32;
		let (w, h) = (device(size.width), device(size.height));
		let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
		{
			let cr = cairo::Context::new(&surface).ok()?;
			cr.scale(size.scale, size.scale);
			cr.set_source_rgb(1.0, 1.0, 1.0);
			cr.paint().ok()?;
			self.draw(&cr, ops);
		}
		let stride = usize::try_from(surface.stride()).ok()?;
		let bytes = glib::Bytes::from_owned(surface.take_data().ok()?);
		Some(gdk::MemoryTexture::new(w, h, PIXELS, &bytes, stride))
	}

	/// Draws the recorded calls from TI's defaults: black, sans-serif 12, a thin solid pen.
	fn draw(&self, cr: &cairo::Context, ops: &[DrawOp]) {
		let end = Instant::now() + DRAW;
		cr.set_source_rgb(0.0, 0.0, 0.0);
		cr.set_line_width(1.0);
		let mut font = Font::new(false, "r", 12.0);
		for op in ops {
			if Instant::now() > end {
				return;
			}
			self.op(cr, &mut font, op);
		}
	}

	fn op(&self, cr: &cairo::Context, font: &mut Font, op: &DrawOp) {
		let near = |v: f64| v.clamp(-FAR, FAR);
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
				*font = Font {
					serif: *serif,
					bold: *bold,
					italic: *italic,
					size: *size,
				}
			}
			DrawOp::Pen { width, broken } => {
				cr.set_line_width(*width);
				cr.set_dash(if *broken { &[3.0, 3.0] } else { &[] }, 0.0);
			}
			DrawOp::Text { text, x, y, align } => {
				let l = self.layout(font, text);
				let (base, height) = (pixels(l.baseline()), pixels(l.size().1));
				let top = match align.as_str() {
					"baseline" => y - base,
					"bottom" => y - height,
					"middle" => y - height / 2.0,
					_ => *y,
				};
				cr.move_to(near(*x), near(top));
				pangocairo::functions::show_layout(cr, &l);
				cr.new_path();
			}
			DrawOp::Rect { x, y, w, h, fill } => {
				cr.rectangle(near(*x), near(*y), near(*w), near(*h));
				paint(cr, *fill);
			}
			DrawOp::Line(a, b, c, d) => {
				cr.move_to(near(*a), near(*b));
				cr.line_to(near(*c), near(*d));
				paint(cr, false);
			}
			DrawOp::Poly { points, fill } => {
				for (x, y) in points.iter().take(MAX_POINTS) {
					cr.line_to(near(*x), near(*y));
				}
				paint(cr, *fill);
			}
			DrawOp::Arc {
				rect: [x, y, w, h],
				start,
				sweep,
				fill,
			} => {
				// cairo draws every turn of a huge sweep, up to 65 536 of them.
				let sweep = sweep.clamp(-360.0, 360.0);
				let (w, h) = (near(*w), near(*h));
				let (a0, a1) = (-start % 360.0 * PI / 180.0, -(start % 360.0 + sweep) * PI / 180.0);
				let _ = cr.save();
				cr.translate(near(*x) + w / 2.0, near(*y) + h / 2.0);
				cr.scale((w / 2.0).max(0.01), (h / 2.0).max(0.01));
				if *fill {
					cr.move_to(0.0, 0.0);
				}
				if sweep >= 0.0 {
					cr.arc_negative(0.0, 0.0, 1.0, a0, a1)
				} else {
					cr.arc(0.0, 0.0, 1.0, a0, a1)
				}
				let _ = cr.restore();
				paint(cr, *fill);
			}
		}
	}
}

/// Fills or strokes the path. A thin line covers one row of pixels, not two halves.
fn paint(cr: &cairo::Context, fill: bool) {
	if fill {
		let _ = cr.fill();
	} else if let Ok(path) = cr.copy_path() {
		cr.new_path();
		cr.translate(0.5, 0.5);
		cr.append_path(&path);
		cr.translate(-0.5, -0.5);
		let _ = cr.stroke();
	}
}

/// cairo's `ARgb32` in memory.
const PIXELS: gdk::MemoryFormat = if cfg!(target_endian = "little") {
	gdk::MemoryFormat::B8g8r8a8Premultiplied
} else {
	gdk::MemoryFormat::A8r8g8b8Premultiplied
};

fn pixels(units: i32) -> f64 {
	f64::from(units) / f64::from(pango::SCALE)
}

#[cfg(test)]
mod tests {
	use super::*;

	const PAGE: (i32, i32) = (318, 212);

	fn surface(ops: &[DrawOp]) -> cairo::ImageSurface {
		let s = cairo::ImageSurface::create(cairo::Format::Rgb24, PAGE.0, PAGE.1).unwrap();
		let cr = cairo::Context::new(&s).unwrap();
		cr.set_source_rgb(1.0, 1.0, 1.0);
		cr.paint().unwrap();
		Text::new().draw(&cr, ops);
		drop(cr);
		s
	}

	/// The columns with ink.
	fn inked(s: cairo::ImageSurface) -> Vec<usize> {
		let (w, stride) = (s.width() as usize, s.stride() as usize);
		let data = s.take_data().unwrap();
		(0..w)
			.filter(|x| data.chunks(stride).any(|row| row[x * 4..x * 4 + 3] != [255; 3]))
			.collect()
	}

	fn font(serif: bool, bold: bool, italic: bool, size: f64) -> DrawOp {
		DrawOp::Font {
			serif,
			bold,
			italic,
			size,
		}
	}

	fn text(text: &str, x: f64, y: f64) -> DrawOp {
		DrawOp::Text {
			text: text.into(),
			x,
			y,
			align: "top".into(),
		}
	}

	#[test]
	fn measured_text_is_as_wide_as_drawn_text() {
		for (serif, style, size) in [(false, "r", 12.0), (true, "bi", 24.0), (false, "b", 9.0)] {
			let s = "Hamburgefonts 0123H";
			let (w, h) = Text::new().measure(&Font::new(serif, style, size), s);
			let ink = inked(surface(&[
				font(serif, style.contains('b'), style.contains('i'), size),
				text(s, 10.0, 10.0),
			]));
			let drawn = (ink[ink.len() - 1] - ink[0]) as f64;
			assert!((w - drawn).abs() < size / 3.0, "{serif} {style} {size}: {w} {drawn}");
			assert!(h > size && h < size * 2.0, "{h}");
		}
	}

	#[test]
	fn one_paint_stays_cheap() {
		let arc = DrawOp::Arc {
			rect: [0.0, 0.0, 200.0, 200.0],
			start: 0.0,
			sweep: 1e9,
			fill: false,
		};
		let ops: Vec<DrawOp> = std::iter::repeat_n(arc, 1000)
			.chain([
				text("a\0b", 0.0, 0.0),
				DrawOp::Poly {
					points: (0..1_000_000)
						.map(|i| (f64::from(i % 300), f64::from(i % 200)))
						.collect(),
					fill: true,
				},
				DrawOp::Pen {
					width: 1.0,
					broken: true,
				},
				DrawOp::Line(0.0, 0.0, 1e300, 1e300),
				DrawOp::Rect {
					x: -1e18,
					y: 5.0,
					w: 1e19,
					h: 1e19,
					fill: false,
				},
			])
			.collect();
		let t = nspire_test::CpuInstant::now();
		surface(&ops);
		assert!(t.elapsed() < DRAW * 2, "{:?}", t.elapsed());
	}

	#[test]
	fn an_extreme_shape_does_not_spoil_the_page() {
		let ink = inked(surface(&[
			DrawOp::Arc {
				rect: [0.0, 0.0, 0.0, 0.0],
				start: f64::MAX,
				sweep: 10.0,
				fill: true,
			},
			DrawOp::Rect {
				x: 100.0,
				y: 100.0,
				w: 10.0,
				h: 10.0,
				fill: true,
			},
		]));
		assert!(ink.contains(&105), "{ink:?}");
	}
}
