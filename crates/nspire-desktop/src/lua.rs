//! One Lua page's script on its own thread. The thread owns the script's `Session`, its timer and its repaints, and
//! draws each `on.paint` into a texture, so a slow, stuck or hostile script never holds up the main loop: the page
//! posts events and takes finished pictures.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use gtk::{cairo, gdk, glib, pango};
use nspire_doc::image::Image;
use nspire_lua::{Breaker, DrawOp, Event, Request, Session, Start, Step};

/// The host ends a request with an error after 5 s; the app kills it after this.
const BUDGET: Duration = Duration::from_secs(6);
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
/// Pixels of all images a script holds.
const MAX_PIXELS: usize = 16 << 20;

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

/// A script and what the document holds for it.
#[derive(Default)]
pub struct Script {
	/// The text.
	pub source: String,
	/// The API level of a script that names none.
	pub api: String,
	/// The Handheld preview.
	pub handheld: bool,
	/// What `on.save` gave.
	pub state: String,
	/// The images of `_R.IMG` by name.
	pub images: Vec<(String, Image)>,
	/// Lines to stop at, when breakpoints are enabled.
	pub breakpoints: Option<Vec<String>>,
}

/// What the script gives the page.
pub enum Out {
	/// The page after an `on.paint`, and the size it was drawn for.
	Frame(gdk::MemoryTexture, Size),
	/// What it asked of the app, in order: the `call` lines of `nspire_lua::protocol`, and `print TEXT`.
	Calls(Vec<Vec<String>>),
	/// A question the script waits on: the `ask` lines, and where the answer's fields go.
	Ask(Vec<String>, async_channel::Sender<Vec<String>>),
	/// The script stopped for good: its error, or why it could not run.
	Failed(String),
}

type Posted = (&'static str, Vec<String>);

#[derive(Default)]
struct Queue {
	events: VecDeque<Posted>,
	size: Option<Size>,
	/// Suspended: no handler runs.
	paused: bool,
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
	/// Runs `script` in the host program `host`.
	pub fn spawn(host: PathBuf, script: Script, size: Size) -> Worker {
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
					let mut run = Run::new(session, &queue, &tx, size, script.handheld);
					run.run(script);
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

	/// Suspends or resumes the script: a suspended one gets no events and does not repaint.
	pub fn pause(&self, on: bool) {
		self.shared.lock().paused = on;
		self.shared.wake.notify_one();
	}

	/// Calls `on.NAME` with `args` once the script is free.
	pub fn event(&self, name: &'static str, args: Vec<String>) {
		let mut q = self.shared.lock();
		if q.paused && name != "save" {
			return;
		}
		// Only the newest place of the pointer counts.
		if name == "mouseMove" && q.events.back().is_some_and(|(n, _)| *n == name) {
			q.events.pop_back();
		}
		if q.events.len() < MAX_WAITING {
			q.events.push_back((name, args));
		}
		self.shared.wake.notify_one();
	}

	/// Stops the script at these lines from now on; none: nowhere.
	pub fn debug(&self, lines: Vec<String>) {
		let mut q = self.shared.lock();
		q.events.retain(|(n, _)| *n != "debug");
		q.events.push_back(("debug", lines));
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
		// A question nobody read holds the sender of its answer, which the script waits for.
		self.out.close();
		while self.out.try_recv().is_ok() {}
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
	/// `platform.window:setBackgroundColor`.
	background: [f64; 3],
	/// By the number of `op image`: the script's own from 1, the document's from -1 down.
	images: HashMap<i64, cairo::ImageSurface>,
	failed: Option<String>,
}

impl<'a> Run<'a> {
	fn new(
		session: Session,
		shared: &'a Shared,
		out: &'a async_channel::Sender<Out>,
		size: Size,
		handheld: bool,
	) -> Run<'a> {
		Run {
			session,
			shared,
			out,
			text: Text::new(handheld),
			size,
			timer: None,
			dirty: true,
			background: [1.0; 3],
			images: HashMap::new(),
			failed: None,
		}
	}

	fn run(&mut self, script: Script) {
		let Size { width, height, .. } = self.size;
		let mut names = Vec::new();
		for (id, (name, image)) in (1..).zip(&script.images) {
			let pixels = image.rgba.as_chunks::<4>().0.iter().copied();
			if let Some(s) = surface(image.width, image.height, pixels) {
				self.images.insert(-id, s);
			}
			names.push((name.clone(), image.width, image.height));
		}
		if let Some(lines) = &script.breakpoints {
			self.handler("debug", lines);
		}
		self.send(Request::Start(Start {
			source: &script.source,
			width,
			height,
			api: &script.api,
			handheld: script.handheld,
			state: &script.state,
			images: &names,
		}));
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
		let next = [paint, self.timer.map(|t| t.1)].into_iter().flatten().min();
		let mut q = self.shared.lock();
		loop {
			if q.stop {
				return None;
			}
			let until = next.filter(|_| !q.paused);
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
		let (background, images, out) = (&mut self.background, &mut self.images, self.out);
		let mut calls = Vec::new();
		let reply = self.session.request_with(req, BUDGET, &mut |step| {
			match step {
				Step::Event(Event::Error(m)) => {
					failed.get_or_insert(m);
				}
				Step::Event(Event::Timer(period)) => *timer = period.map(|p| (p, Instant::now() + p)),
				Step::Event(Event::Invalidate) => *dirty = true,
				Step::Event(Event::Print(m)) => calls.push(vec!["print".into(), m]),
				Step::Event(Event::Call(c)) => match &c.iter().map(String::as_str).collect::<Vec<_>>()[..] {
					["image", id, w, h, stride, data] => {
						let held: usize = images.values().map(|i| (i.width() * i.height()) as usize).sum();
						if held > MAX_PIXELS {
							failed.get_or_insert("The images of the script need too much memory.".into());
						} else if let (Ok(id), Some(i)) = (id.parse(), ti_image(w, h, stride, data)) {
							images.insert(id, i);
						}
					}
					["drop", id] => {
						id.parse().ok().and_then(|id: i64| images.remove(&id));
					}
					["background", c] => {
						let c: u32 = c.parse().unwrap_or(0xff_ffff);
						*background = [16, 8, 0].map(|s| f64::from((c >> s) as u8) / 255.0);
						*dirty = true;
					}
					_ => calls.push(c),
				},
				Step::Ask(q) => {
					if let Some(a) = measured(text, q) {
						return Some(a);
					}
					// What it did before it asked comes first; `None` when the page is gone.
					if !calls.is_empty() {
						out.send_blocking(Out::Calls(std::mem::take(&mut calls))).ok()?;
					}
					let (tx, rx) = async_channel::bounded(1);
					out.send_blocking(Out::Ask(q.to_vec(), tx)).ok()?;
					return rx.recv_blocking().ok();
				}
			}
			Some(Vec::new())
		});
		if !calls.is_empty() {
			let _ = out.send_blocking(Out::Calls(calls));
		}
		reply.unwrap_or_else(|e| {
			self.failed.get_or_insert(e.to_string());
			Vec::new()
		})
	}

	fn paint(&mut self) {
		let Size { width, height, .. } = self.size;
		let ops = self.send(Request::Paint { width, height });
		if self.failed.is_none()
			&& let Some(frame) = self.text.frame(self.size, self.background, &self.images, &ops)
			&& self.out.send_blocking(Out::Frame(frame, self.size)).is_err()
		{
			self.shared.lock().stop = true;
		}
	}
}

/// The answer to `measure`.
fn measured(text: &Text, q: &[String]) -> Option<Vec<String>> {
	let [name, family, style, size, s] = q else { return None };
	(name == "measure").then(|| {
		let size = size.parse().unwrap_or(12.0);
		let (w, h) = text.measure(&Font::new(family == "serif", style, size), s);
		vec![w.to_string(), h.to_string()]
	})
}

/// A picture for cairo from RGBA pixels, row by row.
fn surface(width: u32, height: u32, rgba: impl Iterator<Item = [u8; 4]>) -> Option<cairo::ImageSurface> {
	let (w, h) = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
	let mut s = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
	let stride = usize::try_from(s.stride()).ok()?;
	let mut data = s.data().ok()?;
	for (i, [r, g, b, a]) in rgba.take(width as usize * height as usize).enumerate() {
		let at = i / width as usize * stride + i % width as usize * 4;
		let by_alpha = |v: u8| u32::from(v) * u32::from(a) / 255;
		let argb = u32::from(a) << 24 | by_alpha(r) << 16 | by_alpha(g) << 8 | by_alpha(b);
		data[at..at + 4].copy_from_slice(&argb.to_ne_bytes());
	}
	drop(data);
	Some(s)
}

/// TI's image text: a header of 20 bytes, then rows of 16-bit pixels, opacity in the highest bit and five bits each
/// of red, green and blue. `data` holds one character a byte.
fn ti_image(width: &str, height: &str, stride: &str, data: &str) -> Option<cairo::ImageSurface> {
	let (w, h, stride): (u32, u32, usize) = (width.parse().ok()?, height.parse().ok()?, stride.parse().ok()?);
	if w == 0 || h == 0 || w as usize * h as usize > MAX_PIXELS {
		return None;
	}
	let bytes: Vec<u8> = data.chars().skip(20).map(|c| c as u8).collect();
	let pixels = (0..h as usize).flat_map(|y| {
		let bytes = &bytes;
		(0..w as usize).map(move |x| {
			let at = y * stride + x * 2;
			let v = bytes.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
			let five = |s: u32| ((v >> s & 31) * 255 / 31) as u8;
			[five(10), five(5), five(0), if v >> 15 == 1 { 255 } else { 0 }]
		})
	});
	surface(w, h, pixels)
}

/// The font of a `gc` or a `D2Editor`.
pub struct Font {
	serif: bool,
	bold: bool,
	italic: bool,
	size: f64,
}

impl Font {
	/// A font of `size` points; `style` holds `b`, `i` or both.
	pub fn new(serif: bool, style: &str, size: f64) -> Font {
		Font {
			serif,
			bold: style.contains('b'),
			italic: style.contains('i'),
			size,
		}
	}
}

/// One of TI's fonts: a line's height, and the width of [`SAMPLE`] in regular, bold, italic and bold italic.
type Metrics = [f64; 5];

const SAMPLE: &str = "Hamburgefonts 0123";

/// TI's sans-serif and serif fonts by size, as its Handheld page measures them. It has no other sizes.
const FONTS: [(f64, [Metrics; 2]); 7] = [
	(7.0, [[13.0, 87.0, 87.0, 87.0, 87.0], [13.0, 87.0, 87.0, 87.0, 87.0]]),
	(
		9.0,
		[[17.0, 114.0, 120.0, 115.0, 120.0], [16.0, 102.0, 109.0, 103.0, 106.0]],
	),
	(
		10.0,
		[[19.0, 120.0, 127.0, 120.0, 127.0], [17.0, 115.0, 120.0, 116.0, 118.0]],
	),
	(
		11.0,
		[[21.0, 137.0, 144.0, 135.0, 145.0], [19.0, 133.0, 138.0, 133.0, 136.0]],
	),
	(
		12.0,
		[[21.0, 149.0, 159.0, 149.0, 159.0], [20.0, 135.0, 143.0, 136.0, 139.0]],
	),
	(
		16.0,
		[[29.0, 201.0, 211.0, 201.0, 211.0], [26.0, 182.0, 193.0, 183.0, 188.0]],
	),
	(
		24.0,
		[[44.0, 302.0, 320.0, 302.0, 320.0], [41.0, 272.0, 289.0, 271.0, 281.0]],
	),
];

/// Lays text out the same way to measure it and to draw it.
pub struct Text {
	context: pango::Context,
	/// The Handheld page: TI takes the nearest of its fonts there.
	handheld: bool,
	/// How wide [`SAMPLE`] is in the desktop's fonts, in em.
	widths: RefCell<HashMap<(bool, bool, bool), f64>>,
}

impl Text {
	/// For the desktop's fonts as they are now.
	pub fn new(handheld: bool) -> Text {
		let context = pango::prelude::FontMapExt::create_context(&pangocairo::FontMap::default());
		// Widths that do not depend on the zoom.
		context.set_round_glyph_positions(false);
		if let Ok(mut o) = cairo::FontOptions::new() {
			o.set_hint_style(cairo::HintStyle::None);
			o.set_hint_metrics(cairo::HintMetrics::Off);
			pangocairo::functions::context_set_font_options(&context, Some(&o));
		}
		Text {
			context,
			handheld,
			widths: RefCell::default(),
		}
	}

	/// The height of a line and the width of [`SAMPLE`] in TI's font.
	fn metrics(&self, font: &Font) -> (f64, f64) {
		let size = font.size.clamp(1.0, 400.0);
		let of = |i: usize| {
			let m = FONTS[i].1[usize::from(font.serif)];
			(m[0], m[1 + usize::from(font.bold) + 2 * usize::from(font.italic)])
		};
		// The first font that is larger: sizes from 13 on take 16, and 18 and more take 24.
		let next = FONTS.iter().position(|f| f.0 > size).unwrap_or(FONTS.len());
		let last = next.saturating_sub(1);
		if self.handheld {
			return of(match size {
				13.0..16.0 => 5,
				18.0..24.0 => 6,
				_ => last,
			});
		}
		let (a, b) = (FONTS[last].0, FONTS.get(next).map_or(0.0, |f| f.0));
		if size <= a || b == 0.0 {
			let (h, w) = of(last);
			return (h * size / a, w * size / a);
		}
		let ((h, w), (h2, w2), t) = (of(last), of(next), (size - a) / (b - a));
		(h + (h2 - h) * t, w + (w2 - w) * t)
	}

	/// The baseline below the top of a line, and the line's height.
	fn line(&self, font: &Font) -> (f64, f64) {
		let height = self.metrics(font).0.round();
		((height * if font.serif { 0.83 } else { 0.8 }).round(), height)
	}

	/// The size of the desktop's font that is as wide as TI's at `font`, in pixels.
	pub fn size(&self, font: &Font) -> f64 {
		let look = (font.serif, font.bold, font.italic);
		let known = self.widths.borrow().get(&look).copied();
		let width = known.unwrap_or_else(|| {
			let width = (pixels(self.layout_at(font, 100.0, SAMPLE).size().0) / 100.0).max(1.0);
			self.widths.borrow_mut().insert(look, width);
			width
		});
		self.metrics(font).1 / width
	}

	fn layout(&self, font: &Font, text: &str) -> pango::Layout {
		self.layout_at(font, self.size(font), text)
	}

	fn layout_at(&self, font: &Font, size: f64, text: &str) -> pango::Layout {
		let mut d = pango::FontDescription::new();
		d.set_family(if font.serif { "Serif" } else { "Sans" });
		if font.bold {
			d.set_weight(pango::Weight::Bold);
		}
		if font.italic {
			d.set_style(pango::Style::Italic);
		}
		d.set_absolute_size(size * f64::from(pango::SCALE));
		let l = pango::Layout::new(&self.context);
		l.set_font_description(Some(&d));
		l.set_single_paragraph_mode(true);
		// Pango refuses a NUL.
		l.set_text(&text.replace('\0', ""));
		l
	}

	fn measure(&self, font: &Font, text: &str) -> (f64, f64) {
		(pixels(self.layout(font, text).size().0), self.line(font).1)
	}

	/// The page after `ops`, in device pixels.
	fn frame(
		&self,
		size: Size,
		[r, g, b]: [f64; 3],
		images: &HashMap<i64, cairo::ImageSurface>,
		ops: &[DrawOp],
	) -> Option<gdk::MemoryTexture> {
		let device = |v: u32| (f64::from(v) * size.scale).ceil().clamp(1.0, 8192.0) as i32;
		let (w, h) = (device(size.width), device(size.height));
		let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
		{
			let cr = cairo::Context::new(&surface).ok()?;
			cr.scale(size.scale, size.scale);
			cr.set_source_rgb(r, g, b);
			cr.paint().ok()?;
			self.draw(&cr, images, ops);
		}
		let stride = usize::try_from(surface.stride()).ok()?;
		let bytes = glib::Bytes::from_owned(surface.take_data().ok()?);
		Some(gdk::MemoryTexture::new(w, h, PIXELS, &bytes, stride))
	}

	/// Draws the recorded calls from TI's defaults: black, sans-serif 12, a thin solid pen.
	fn draw(&self, cr: &cairo::Context, images: &HashMap<i64, cairo::ImageSurface>, ops: &[DrawOp]) {
		let end = Instant::now() + DRAW;
		cr.set_source_rgb(0.0, 0.0, 0.0);
		cr.set_line_width(1.0);
		let mut font = Font::new(false, "r", 12.0);
		let mut color = [0.0, 0.0, 0.0, 1.0];
		for op in ops {
			if Instant::now() > end {
				return;
			}
			match op {
				DrawOp::Color(r, g, b) => {
					color = [
						f64::from(*r) / 255.0,
						f64::from(*g) / 255.0,
						f64::from(*b) / 255.0,
						color[3],
					];
				}
				DrawOp::Alpha(a) => color[3] = f64::from(*a) / 255.0,
				DrawOp::Image { id, at, matrix } => {
					if let Some(i) = images.get(id) {
						picture(cr, i, *at, *matrix, color[3]);
					}
				}
				op => self.op(cr, &mut font, op),
			}
			let [r, g, b, a] = color;
			cr.set_source_rgba(r, g, b, a);
		}
	}

	fn op(&self, cr: &cairo::Context, font: &mut Font, op: &DrawOp) {
		let near = |v: f64| v.clamp(-FAR, FAR);
		match op {
			DrawOp::Color(..) | DrawOp::Alpha(_) | DrawOp::Image { .. } => {}
			DrawOp::Clip {
				what,
				rect: [x, y, w, h],
			} => {
				if what != "intersect" {
					cr.reset_clip();
				}
				match what.as_str() {
					"reset" => return,
					"null" => cr.rectangle(0.0, 0.0, 0.0, 0.0),
					_ => cr.rectangle(near(*x), near(*y), near(*w), near(*h)),
				}
				cr.clip();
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
			DrawOp::Pen { width, style } => {
				cr.set_line_width(*width);
				let dash: &[f64] = match style.as_str() {
					"dotted" => &[*width, 2.0 * width],
					"dashed" => &[3.0 * width, 2.0 * width],
					_ => &[],
				};
				cr.set_dash(dash, 0.0);
			}
			DrawOp::Text { text, x, y, align } => {
				let l = self.layout(font, text);
				let (base, height) = self.line(font);
				let baseline = match align.as_str() {
					"baseline" => *y,
					"bottom" => y - height + base,
					"middle" => y - height / 2.0 + base,
					_ => y + base,
				};
				cr.move_to(near(*x), near(baseline) - pixels(l.baseline()));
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

/// Draws an image around `at`, turned and stretched by `[a, b, c, d]`.
fn picture(cr: &cairo::Context, i: &cairo::ImageSurface, at: (f64, f64), [a, b, c, d]: [f64; 4], alpha: f64) {
	// A matrix that cairo cannot invert would spoil the rest of the page.
	let sane = |v: f64| v.abs() < 1e5;
	if ![a, b, c, d, at.0, at.1].into_iter().all(sane) || (a * d - b * c).abs() < 1e-6 {
		return;
	}
	let _ = cr.save();
	cr.transform(cairo::Matrix::new(a, c, b, d, at.0, at.1));
	if cr
		.set_source_surface(i, f64::from(-i.width()) / 2.0, f64::from(-i.height()) / 2.0)
		.is_ok()
	{
		cr.source().set_filter(cairo::Filter::Nearest);
		let _ = cr.paint_with_alpha(alpha);
	}
	let _ = cr.restore();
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

	fn page(ops: &[DrawOp]) -> cairo::ImageSurface {
		let s = cairo::ImageSurface::create(cairo::Format::Rgb24, PAGE.0, PAGE.1).unwrap();
		let cr = cairo::Context::new(&s).unwrap();
		cr.set_source_rgb(1.0, 1.0, 1.0);
		cr.paint().unwrap();
		let red = surface(2, 1, [[255, 0, 0, 255], [0, 0, 0, 0]].into_iter()).unwrap();
		Text::new(true).draw(&cr, &HashMap::from([(1, red)]), ops);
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
		// TI's widths of the sample and line heights on the Handheld page.
		for (serif, style, size, sample, height) in [
			(false, "r", 12.0, 149.0, 21.0),
			(true, "bi", 20.0, 281.0, 41.0),
			(false, "b", 9.0, 120.0, 17.0),
			(true, "i", 14.0, 183.0, 26.0),
			(false, "bi", 6.0, 87.0, 13.0),
		] {
			let s = "Hamburgefonts 0123H";
			let (w, h) = Text::new(true).measure(&Font::new(serif, style, size), s);
			let ink = inked(page(&[
				font(serif, style.contains('b'), style.contains('i'), size),
				text(s, 10.0, 10.0),
			]));
			let drawn = (ink[ink.len() - 1] - ink[0]) as f64;
			assert!((w - drawn).abs() < size / 2.0, "{serif} {style} {size}: {w} {drawn}");
			let ours = Text::new(true).measure(&Font::new(serif, style, size), SAMPLE).0;
			assert!((ours / sample - 1.0).abs() < 0.02, "{ours} {sample}");
			assert_eq!(h, height);
		}
		// Other pages have every size.
		let height = |size| Text::new(false).measure(&Font::new(false, "r", size), "A").1;
		assert_eq!([3.5, 12.0, 14.0, 48.0].map(height), [7.0, 21.0, 25.0, 88.0]);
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
					style: "dotted".into(),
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
		page(&ops);
		assert!(t.elapsed() < DRAW * 2, "{:?}", t.elapsed());
	}

	#[test]
	fn images_and_the_clip() {
		let image = |x: f64, matrix: [f64; 4]| DrawOp::Image {
			id: 1,
			at: (x, 50.0),
			matrix,
		};
		let clip = |what: &str, x: f64, w: f64| DrawOp::Clip {
			what: what.into(),
			rect: [x, 0.0, w, 200.0],
		};
		// Ten times as wide: the left half is red, the right half shows the page.
		assert_eq!(
			inked(page(&[image(20.0, [10.0, 0.0, 0.0, 10.0])])),
			(10..20).collect::<Vec<_>>()
		);
		// Half a turn: the red half is at the right.
		assert_eq!(
			inked(page(&[image(20.0, [-10.0, 0.0, 0.0, -10.0])])),
			(20..30).collect::<Vec<_>>()
		);
		let bar = DrawOp::Rect {
			x: 0.0,
			y: 0.0,
			w: 300.0,
			h: 9.0,
			fill: true,
		};
		for (clips, seen) in [
			(vec![clip("set", 5.0, 10.0)], 5..15),
			(vec![clip("set", 5.0, 10.0), clip("intersect", 8.0, 90.0)], 8..15),
			(vec![clip("set", 5.0, 10.0), clip("set", 50.0, 3.0)], 50..53),
			(vec![clip("null", 0.0, 90.0)], 0..0),
			(vec![clip("null", 0.0, 90.0), clip("reset", 0.0, 0.0)], 0..300),
		] {
			let ops: Vec<_> = clips.into_iter().chain([bar.clone()]).collect();
			assert_eq!(inked(page(&ops)), seen.collect::<Vec<_>>(), "{ops:?}");
		}
		// The colour and the opacity last until the script changes them.
		let ops = [
			DrawOp::Alpha(0),
			image(20.0, [10.0, 0.0, 0.0, 10.0]),
			DrawOp::Color(9, 9, 9),
			bar,
		];
		assert!(inked(page(&ops)).is_empty());
	}

	#[test]
	fn an_extreme_shape_does_not_spoil_the_page() {
		let matrix = |matrix: [f64; 4]| DrawOp::Image {
			id: 1,
			at: (5.0, 5.0),
			matrix,
		};
		let ink = inked(page(&[
			matrix([0.0; 4]),
			matrix([1e200, 0.0, 0.0, 1.0]),
			matrix([1.0, 1.0, 1.0, 1.0]),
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
