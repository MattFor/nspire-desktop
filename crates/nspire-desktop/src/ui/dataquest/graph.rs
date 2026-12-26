//! The Graph view of a DataQuest page: drawing, the examined point, the selected region and drawn predictions.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use nspire_doc::apps::{DataColumn, DataWorld, GraphHelper, HelperKind, Run, VernierEdit};

use super::{DataQuestView, analysis};
use crate::ui::graphs::is_dark;

/// A column plotted against its run's column of the horizontal axis.
#[derive(Clone)]
pub struct Trace {
	world: Rc<DataWorld>,
	run: usize,
	x: usize,
	y: usize,
}

impl Trace {
	/// The run.
	pub fn run(&self) -> &Run {
		&self.world.runs[self.run]
	}

	/// The column plotted against.
	pub fn x(&self) -> &DataColumn {
		&self.run().columns[self.x]
	}

	/// The column plotted.
	pub fn y(&self) -> &DataColumn {
		&self.run().columns[self.y]
	}

	/// The points that count, in the order of x.
	pub fn points(&self) -> Vec<(f64, f64)> {
		analysis::points(self.x(), self.y(), (f64::NEG_INFINITY, f64::INFINITY))
	}
}

/// Where a graph is drawn, and the ranges it shows.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
	/// Graph 1 is 0.
	pub graph: usize,
	left: f64,
	right: f64,
	top: f64,
	bottom: f64,
	x: (f64, f64),
	y: (f64, f64),
}

impl Frame {
	/// The place of a point.
	pub fn at(&self, (x, y): (f64, f64)) -> (f64, f64) {
		(
			self.left + (x - self.x.0) / (self.x.1 - self.x.0) * (self.right - self.left),
			self.bottom - (y - self.y.0) / (self.y.1 - self.y.0) * (self.bottom - self.top),
		)
	}

	/// The point at a place, kept inside the graph.
	fn point(&self, px: f64, py: f64) -> (f64, f64) {
		let part = |v: f64, a: f64, b: f64| ((v - a) / (b - a)).clamp(0.0, 1.0);
		(
			self.x.0 + part(px, self.left, self.right) * (self.x.1 - self.x.0),
			self.y.0 + part(py, self.bottom, self.top) * (self.y.1 - self.y.0),
		)
	}
}

/// What dragging on the graph does.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Tool {
	/// Selects a region.
	#[default]
	Region,
	/// Draws a prediction on this graph.
	Predict(usize),
}

/// The colours of a column in the order of Column Options, each with the number a document stores (`vst:color`)
/// **[TI]**.
pub const COLOURS: [(&str, i32, u32); 16] = [
	("Blue", 2, 0x0000FF),
	("Brown", 3, 0x993300),
	("Red", 12, 0xFF0000),
	("Green", 7, 0x008000),
	("Navy", 10, 0x000080),
	("Orange", 11, 0xFF9933),
	("Dodger Blue", 0, 0x1E90FF),
	("Magenta", 8, 0xFF00FF),
	("White", 15, 0xFFFFFF),
	("Yellow", 14, 0xFFFF00),
	("Purple", 13, 0x663399),
	("Black", 1, 0x000000),
	("Dark Gray", 4, 0x555555),
	("Medium Gray", 9, 0xC0C0C0),
	("Gray", 5, 0x888888),
	("Light Gray", 6, 0xE0E0E0),
];

/// The markers in the order of Column Options, each with the number a document stores (`vst:PPType`). A column without
/// one of its own has −1 and shows the first **[TI]**.
pub const MARKERS: [(&str, i32); 13] = [
	("Circle", 7),
	("Pentagon", 0),
	("Square", 1),
	("Tilted Square", 6),
	("Triangle", 9),
	("Pennant", 2),
	("Rectangle", 3),
	("Rotated Rectangle", 8),
	("Diamond", 11),
	("Rotated Diamond", 4),
	("Inverted Triangle", 5),
	("Pointer", 10),
	("Double Hash", 12),
];

/// The outline of a marker of radius 1, y down (empty for a circle).
fn marker(kind: &str) -> Vec<(f64, f64)> {
	let turned = |corners: &[(f64, f64)]| -> Vec<(f64, f64)> { corners.iter().map(|&(x, y)| (y, x)).collect() };
	let triangle = [(0.0, -1.0), (0.95, 0.75), (-0.95, 0.75)];
	let rectangle = [(-1.0, -0.55), (1.0, -0.55), (1.0, 0.55), (-1.0, 0.55)];
	let diamond = [(0.0, -1.0), (0.6, 0.0), (0.0, 1.0), (-0.6, 0.0)];
	match kind {
		"Pentagon" => (0..5)
			.map(|i| (f64::from(i) * std::f64::consts::TAU / 5.0).sin_cos())
			.map(|(s, c)| (s, -c))
			.collect(),
		"Square" => vec![(-0.8, -0.8), (0.8, -0.8), (0.8, 0.8), (-0.8, 0.8)],
		"Pennant" => vec![(-0.9, -0.65), (1.0, 0.0), (-0.9, 0.65)],
		"Rectangle" => rectangle.into(),
		"Rotated Rectangle" => turned(&rectangle),
		"Diamond" => diamond.into(),
		"Rotated Diamond" => turned(&diamond),
		"Triangle" => triangle.into(),
		"Inverted Triangle" => triangle.iter().map(|&(x, y)| (x, -y)).collect(),
		"Tilted Square" => vec![(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)],
		"Pointer" => vec![(-0.6, -1.0), (0.6, -1.0), (0.6, 0.4), (0.0, 1.0), (-0.6, 0.4)],
		_ => Vec::new(),
	}
}

/// Colour number `colour` of a document as the page draws it; black is the text colour `fg`, and a number that TI
/// does not know too.
fn set_colour(cr: &cairo::Context, fg: &gdk::RGBA, colour: i32, alpha: f64) {
	let Some(&(.., rgb @ 1..)) = COLOURS.iter().find(|c| c.1 == colour) else {
		cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), alpha);
		return;
	};
	let rgb = nspire_plot::page_colour(rgb, is_dark(fg));
	let part = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
	cr.set_source_rgba(part(16), part(8), part(0), alpha);
}

/// A marker as TI draws it: hollow on the graph, filled in the details **[TI]**.
fn draw_marker(cr: &cairo::Context, kind: i32, (x, y): (f64, f64), r: f64, filled: bool) {
	let kind = MARKERS.iter().find(|m| m.1 == kind).map_or(MARKERS[0].0, |m| m.0);
	cr.new_path();
	if kind == "Double Hash" {
		for d in [-0.35 * r, 0.35 * r] {
			cr.move_to(x + d, y - r);
			cr.line_to(x + d, y + r);
			cr.move_to(x - r, y + d);
			cr.line_to(x + r, y + d);
		}
		let _ = cr.stroke();
		return;
	}
	let corners = marker(kind);
	if corners.is_empty() {
		cr.arc(x, y, 0.85 * r, 0.0, std::f64::consts::TAU);
	}
	for (dx, dy) in corners {
		cr.line_to(x + r * dx, y + r * dy);
	}
	cr.close_path();
	let _ = if filled { cr.fill() } else { cr.stroke() };
}

/// The marker and colour of a column, for the details beside the graph (`filled`) and the meters.
pub fn swatch(column: &DataColumn, filled: bool) -> gtk::DrawingArea {
	let area = gtk::DrawingArea::builder().content_width(14).content_height(14).build();
	let (kind, colour) = (column.marker, column.colour);
	area.set_draw_func(move |a, cr, w, h| {
		set_colour(cr, &a.color(), colour, 1.0);
		cr.set_line_width(1.5);
		draw_marker(cr, kind, (f64::from(w) / 2.0, f64::from(h) / 2.0), 5.5, filled);
	});
	area
}

/// Whether each of the ticks `at` keeps its number beside the numbers of the two ends: TI leaves one out that would
/// stand nearer to an end's number than its own size. All are the middle and size of a number along the axis.
fn clear_of_ends(at: &[(f64, f64)], ends: [(f64, f64); 2]) -> Vec<bool> {
	let clear = |t: &(f64, f64)| {
		let gap = |e: &(f64, f64)| (t.0 - e.0).abs() - (t.1 + e.1) / 2.0;
		ends.iter().all(|e| gap(e) >= t.1)
	};
	at.iter().map(clear).collect()
}

/// The numbers at `ticks` and at the `ends` of the axis: with the digits of the column, and as many more as the ticks
/// need to differ. Zero has none **[TI]**.
fn tick_labels(ticks: &[f64], ends: (f64, f64), digits: usize) -> Vec<String> {
	let step = ticks
		.windows(2)
		.map(|t| (t[1] - t[0]).abs())
		.fold(f64::INFINITY, f64::min);
	let needed = if step.is_normal() && step < 1.0 {
		(-step.log10() - 1e-9).ceil() as usize
	} else {
		0
	};
	let d = digits.max(needed.min(12));
	let label = |t: &f64| {
		let s = format!("{t:.d$}");
		if s.trim_start_matches(['-', '0', '.']).is_empty() {
			"0".to_owned()
		} else {
			s.replace('-', "\u{2212}")
		}
	};
	ticks.iter().chain([&ends.0, &ends.1]).map(label).collect()
}

/// A polyline; a break where a point has no place.
fn polyline(cr: &cairo::Context, points: impl Iterator<Item = (f64, f64)>) {
	let mut pen = false;
	for (x, y) in points {
		// Cairo's coordinates end at 2^23: a pole's branch is cut far outside the graph.
		if !(x.is_finite() && y.is_finite()) {
			pen = false;
			continue;
		}
		let y = y.clamp(-1e5, 1e5);
		if pen {
			cr.line_to(x, y)
		} else {
			cr.move_to(x, y)
		}
		pen = true;
	}
	let _ = cr.stroke();
}

/// A prediction with the points it was drawn by, as TI marks them: open at the ends, filled between. The points of a
/// line drawn in one go lie too close for marks.
fn draw_prediction(cr: &cairo::Context, points: Vec<(f64, f64)>) {
	polyline(cr, points.iter().copied());
	let apart = |a: &(f64, f64), b: &(f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) >= 12.0;
	for (i, p) in points.iter().enumerate() {
		let inner = i > 0 && i + 1 < points.len();
		if inner && !(apart(p, &points[i - 1]) && apart(p, &points[i + 1])) {
			continue;
		}
		cr.new_path();
		cr.arc(p.0, p.1, 5.0, 0.0, std::f64::consts::TAU);
		let _ = if inner { cr.fill() } else { cr.stroke() };
	}
}

impl DataQuestView {
	/// The columns a graph traces. A page that names none shows the first run's first two columns on Graph 1.
	pub fn traces(&self, graph: usize) -> Vec<Trace> {
		let (page, world) = (self.page(), self.world());
		let trace = |run: usize, x: usize, y: usize| Trace {
			world: world.clone(),
			run,
			x,
			y,
		};
		let stored = page.graphs.get(graph).map(|g| g.traces.clone()).unwrap_or_default();
		let found: Vec<Trace> = stored
			.iter()
			.filter_map(|id| {
				let (i, r) = world
					.runs
					.iter()
					.enumerate()
					.find(|(_, r)| r.columns.iter().any(|c| c.id == Some(*id)))?;
				let y = r.columns.iter().position(|c| c.id == Some(*id))?;
				Some(trace(i, analysis::base_column(&page, &world, r), y))
			})
			.collect();
		let played = self.playing_run();
		if let Some(run) = played.filter(|&run| found.iter().all(|t| t.run != run)) {
			// A run that plays back takes the place of the traced ones.
			let place = |name: &str| world.runs[run].columns.iter().position(|c| c.name == name);
			let mut own: Vec<(usize, usize)> = Vec::new();
			for t in &found {
				own.extend(place(&t.x().name).zip(place(&t.y().name)).filter(|p| !own.contains(p)));
			}
			return own.into_iter().map(|(x, y)| trace(run, x, y)).collect();
		}
		if !found.is_empty() || graph > 0 || !stored.is_empty() {
			return found;
		}
		let first = world.runs.iter().position(|r| r.columns.len() > 1);
		first.map(|i| trace(i, 0, 1)).into_iter().collect()
	}

	/// The graphs Show Graph leaves on the page.
	pub fn shown_graphs(&self) -> Vec<usize> {
		let page = self.page();
		let shown: Vec<usize> = (0..page.graphs.len()).filter(|&i| !page.graphs[i].hidden).collect();
		if shown.is_empty() { vec![0] } else { shown }
	}

	/// The stored range of an axis, or the span of its data.
	pub fn x_range(&self) -> Option<(f64, f64)> {
		let stored = self.page().x_axis.as_ref().and_then(|a| a.range);
		let span = || {
			let traces: Vec<Trace> = self.shown_graphs().into_iter().flat_map(|g| self.traces(g)).collect();
			span(traces.iter().flat_map(Trace::points).map(|p| p.0))
		};
		stored.or_else(span).filter(|r| r.1 > r.0)
	}

	/// The same for a graph's vertical axis.
	pub fn y_range(&self, graph: usize) -> Option<(f64, f64)> {
		let stored = self.page().graphs.get(graph).and_then(|g| g.y_axis.range);
		let span = || span(self.traces(graph).iter().flat_map(Trace::points).map(|p| p.1));
		stored.or_else(span).filter(|r| r.1 > r.0)
	}

	/// Where each graph shown is drawn on an area of `w` by `h`.
	pub fn frames(&self, w: f64, h: f64) -> Vec<Frame> {
		let Some(x) = self.x_range() else { return Vec::new() };
		let page = self.page();
		let shown = self.shown_graphs();
		let each = h / shown.len() as f64;
		let labels = if page.tick_labels { 1.0 } else { 0.0 };
		shown
			.iter()
			.enumerate()
			.filter_map(|(i, &graph)| {
				let titled = page.graphs.get(graph).is_some_and(|g| !g.title.is_empty());
				let top = each * i as f64 + 14.0 + if titled { 20.0 } else { 0.0 };
				let f = Frame {
					graph,
					left: 28.0 + 42.0 * labels,
					right: w - 16.0,
					top,
					bottom: each * (i + 1) as f64 - 34.0 - 18.0 * labels,
					x,
					y: self.y_range(graph)?,
				};
				(f.right > f.left && f.bottom > f.top).then_some(f)
			})
			.collect()
	}

	/// The value of a trace at the examined point: its nearest reading, or the line between readings with
	/// Interpolate on.
	pub fn value_at(&self, trace: &Trace, x: f64) -> Option<(f64, f64)> {
		let p = trace.points();
		let near = *p.iter().min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()))?;
		if !self.page().interpolate {
			return Some(near);
		}
		let i = p.partition_point(|q| q.0 < x);
		match (i.checked_sub(1).and_then(|i| p.get(i)), p.get(i)) {
			(Some(a), Some(b)) if b.0 > a.0 => Some((x, a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0))),
			_ => Some(near),
		}
	}

	/// The slope of a trace at `x` over the readings Derivative Settings names.
	pub fn slope_at(&self, trace: &Trace, x: f64) -> Option<f64> {
		let p = trace.points();
		let n = self.world().derivative_points.clamp(3, 99) as usize;
		let near = p
			.iter()
			.enumerate()
			.min_by(|a, b| (a.1.0 - x).abs().total_cmp(&(b.1.0 - x).abs()))?
			.0;
		let from = near.saturating_sub(n / 2);
		let to = (near + n / 2 + 1).min(p.len());
		analysis::slope(&p[from..to])
	}

	pub(super) fn draw(&self, cr: &cairo::Context, w: f64, h: f64) {
		for f in self.frames(w, h) {
			let _ = cr.save();
			self.draw_graph(cr, &f);
			let _ = cr.restore();
		}
	}

	fn draw_graph(&self, cr: &cairo::Context, f: &Frame) {
		let page = self.page();
		let fg = self.area.color();
		let set = |a: f64| cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), a);
		let traces = self.traces(f.graph);
		let graph = page.graphs.get(f.graph);
		cr.set_font_size(12.0);
		let ticks = |axis: Option<&nspire_doc::apps::VernierAxis>, lo: f64, hi: f64| {
			axis.map(|a| a.ticks.clone())
				.filter(|t| !t.is_empty())
				.unwrap_or_else(|| nspire_plot::ticks(lo, hi, nspire_plot::tick_step(hi - lo, 300.0)))
		};
		let inside = |v: &&f64, r: (f64, f64)| (r.0..=r.1).contains(*v);
		let xticks = ticks(page.x_axis.as_ref(), f.x.0, f.x.1);
		let yticks = ticks(graph.map(|g| &g.y_axis), f.y.0, f.y.1);
		// The selected region: a grey band between two lines.
		if let Some((a, b)) = self.region.get() {
			let (l, r) = (f.at((a.max(f.x.0), 0.0)).0, f.at((b.min(f.x.1), 0.0)).0);
			if r >= l {
				set(0.13);
				cr.rectangle(l, f.top, r - l, f.bottom - f.top);
				let _ = cr.fill();
				set(1.0);
				cr.set_line_width(1.5);
				for x in [l, r] {
					cr.move_to(x, f.top);
					cr.line_to(x, f.bottom);
				}
				let _ = cr.stroke();
			}
		}
		set(0.25);
		cr.set_line_width(1.0);
		for &t in xticks.iter().filter(|t| inside(t, f.x)) {
			let x = f.at((t, 0.0)).0;
			cr.move_to(x, f.top);
			cr.line_to(x, f.bottom);
		}
		for &t in yticks.iter().filter(|t| inside(t, f.y)) {
			let y = f.at((0.0, t)).1;
			cr.move_to(f.left, y);
			cr.line_to(f.right, y);
		}
		let _ = cr.stroke();
		set(1.0);
		cr.rectangle(f.left, f.top, f.right - f.left, f.bottom - f.top);
		if f.y.0 < 0.0 && f.y.1 > 0.0 {
			let y = f.at((0.0, 0.0)).1;
			cr.move_to(f.left, y);
			cr.line_to(f.right, y);
		}
		let _ = cr.stroke();
		self.draw_labels(cr, f, &traces, (&xticks, &yticks));
		cr.rectangle(f.left, f.top, f.right - f.left, f.bottom - f.top);
		cr.clip();
		self.draw_helpers(cr, f, &traces, &set);
		for t in &traces {
			let points: Vec<(f64, f64)> = t.points().into_iter().map(|p| f.at(p)).collect();
			set_colour(cr, &fg, t.y().colour, 1.0);
			cr.set_line_width(1.5);
			if page.connect {
				polyline(cr, points.iter().copied());
			}
			let step = match page.marks {
				MARK_NONE => usize::MAX,
				MARK_ALL => 1,
				_ => (points.len() / 8).max(1),
			};
			for &(x, y) in points.iter().step_by(step).filter(|_| step != usize::MAX) {
				draw_marker(cr, t.y().marker, (x, y), 4.5, false);
			}
		}
		if let Some(g) = graph {
			cr.set_line_width(2.5);
			set(0.55);
			polyline(cr, g.motion.iter().map(|p| f.at(*p)));
			set(1.0);
			cr.set_line_width(1.5);
			for stroke in &g.prediction {
				draw_prediction(cr, stroke.iter().map(|p| f.at(*p)).collect());
			}
		}
		if self.tool.get() == Tool::Predict(f.graph) {
			set(1.0);
			cr.set_line_width(1.5);
			polyline(cr, self.drawn.borrow().iter().map(|p| f.at(*p)));
		}
		set(1.0);
		self.draw_ranges(cr, f, &traces);
		self.draw_examined(cr, f, &traces, &set);
		if let Some(text) = self.waiting_text(f.graph) {
			set(0.6);
			let size = |points: f64| {
				cr.set_font_size(points);
				cr.text_extents(&text).map_or((0.0, 0.0), |e| (e.width(), e.height()))
			};
			let room = 0.9 * (f.right - f.left);
			let (mut w, mut h) = size(24.0);
			if w > room {
				(w, h) = size(24.0 * room / w);
			}
			cr.move_to((f.left + f.right - w) / 2.0, (f.top + f.bottom + h) / 2.0);
			let _ = cr.show_text(&text);
		}
	}

	fn draw_labels(&self, cr: &cairo::Context, f: &Frame, traces: &[Trace], (xt, yt): (&[f64], &[f64])) {
		let page = self.page();
		let graph = page.graphs.get(f.graph);
		let text = |s: &str, x: f64, y: f64, centre: bool| {
			let width = cr.text_extents(s).map_or(0.0, |e| e.width());
			// The last number of the x axis stays on the page.
			let centred = (x - width / 2.0).min(f.right + 15.0 - width);
			cr.move_to(if centre { centred } else { x - width }, y);
			let _ = cr.show_text(s);
		};
		if page.tick_labels {
			let digits = |c: Option<&DataColumn>| c.map_or(1, |c| c.precision.min(6));
			// The numbers that show and their places: those of the ends, and of the ticks that leave them room.
			let shown = |ticks: &[f64], ends: (f64, f64), digits: usize, place: &dyn Fn(f64, &str) -> (f64, f64)| {
				let ticks: Vec<f64> = ticks.iter().copied().filter(|t| *t > ends.0 && *t < ends.1).collect();
				let mut names = tick_labels(&ticks, ends, digits);
				let mut at: Vec<(f64, f64)> = ticks.iter().zip(&names).map(|(t, n)| place(*t, n)).collect();
				let last = names.split_off(ticks.len());
				let ends = [place(ends.0, &last[0]), place(ends.1, &last[1])];
				let keep = clear_of_ends(&at, ends);
				at.extend(ends);
				names.extend(last);
				let kept = keep.into_iter().chain([true, true]);
				let all = names.into_iter().zip(at).zip(kept);
				all.filter(|(_, k)| *k).map(|((n, p), _)| (n, p.0)).collect::<Vec<_>>()
			};
			let place = |v: f64, name: &str| {
				let width = cr.text_extents(name).map_or(0.0, |e| e.width());
				(f.at((v, 0.0)).0.min(f.right + 10.0 - width / 2.0), width)
			};
			for (name, x) in shown(xt, f.x, digits(traces.first().map(Trace::x)), &place) {
				text(&name, x, f.bottom + 16.0, true);
			}
			let place = |v: f64, _: &str| (f.at((0.0, v)).1, 9.0);
			for (name, y) in shown(yt, f.y, digits(traces.first().map(Trace::y)), &place) {
				text(&name, f.left - 6.0, y + 4.0, false);
			}
		}
		let stored = |l: Option<&String>| l.map(|l| l.trim().to_owned()).filter(|l| !l.is_empty());
		// TI's software writes the word `test` into a page that it has not drawn yet.
		let xlabel = stored(page.x_axis.as_ref().map(|a| &a.label))
			.filter(|l| l != "test")
			.or_else(|| traces.first().map(|t| t.x().heading()))
			.unwrap_or_default();
		let under = f.bottom + if page.tick_labels { 38.0 } else { 20.0 };
		text(&xlabel, (f.left + f.right) / 2.0, under, true);
		let ylabel = stored(graph.map(|g| &g.y_axis.label))
			.or_else(|| traces.first().map(|t| t.y().heading()))
			.unwrap_or_default();
		let _ = cr.save();
		cr.translate(16.0, (f.top + f.bottom) / 2.0);
		cr.rotate(-std::f64::consts::FRAC_PI_2);
		// A long label of one graph must not run into the label of the next.
		let long = cr.text_extents(&ylabel).map_or(0.0, |e| e.width()) / (f.bottom - f.top + 24.0);
		if long > 1.0 {
			cr.scale(1.0 / long, 1.0 / long);
		}
		text(&ylabel, 0.0, 0.0, true);
		let _ = cr.restore();
		if let Some(title) = graph.map(|g| &g.title).filter(|t| !t.is_empty()) {
			cr.set_font_size(14.0);
			text(title, (f.left + f.right) / 2.0, f.top - 8.0, true);
			cr.set_font_size(12.0);
		}
	}

	/// Integrals shade their area; fits and models are lines in the text colour, as TI draws them in black.
	fn draw_helpers(&self, cr: &cairo::Context, f: &Frame, traces: &[Trace], set: &dyn Fn(f64)) {
		let page = self.page();
		let Some(g) = page.graphs.get(f.graph) else { return };
		for h in g.helpers.iter().filter(|h| h.drawn) {
			let Some(t) = traces.iter().find(|t| t.y().id == Some(h.trace)) else {
				continue;
			};
			match &h.kind {
				HelperKind::Integral => {
					let p = analysis::points(t.x(), t.y(), h.range);
					let (Some(first), Some(last)) = (p.first(), p.last()) else {
						continue;
					};
					let start = f.at((first.0, 0.0));
					cr.move_to(start.0, start.1.clamp(-1e5, 1e5));
					for q in &p {
						let (x, y) = f.at(*q);
						cr.line_to(x, y);
					}
					let end = f.at((last.0, 0.0));
					cr.line_to(end.0, end.1.clamp(-1e5, 1e5));
					cr.close_path();
					set_colour(cr, &self.area.color(), t.y().colour, 0.3);
					let _ = cr.fill();
				}
				HelperKind::Statistics => {}
				kind => {
					let Some(at) = self.curve(kind) else { continue };
					set(1.0);
					cr.set_line_width(1.2);
					let n = 400;
					let xs = (0..=n).map(|i| f.x.0 + (f.x.1 - f.x.0) * f64::from(i) / f64::from(n));
					polyline(cr, xs.map(|x| f.at((x, at(x)))));
				}
			}
		}
	}

	/// TI's brackets at the ends of each analysis: at the height of its curve, of the mean for Statistics, or at the
	/// foot of the graph without one.
	fn draw_ranges(&self, cr: &cairo::Context, f: &Frame, traces: &[Trace]) {
		let page = self.page();
		let Some(g) = page.graphs.get(f.graph) else { return };
		cr.set_line_width(2.0);
		// TI marks the range of Statistics also with View in graph off.
		let marked = |h: &&GraphHelper| h.drawn || h.kind == HelperKind::Statistics;
		for h in g.helpers.iter().filter(marked) {
			let Some(t) = traces.iter().find(|t| t.y().id == Some(h.trace)) else {
				continue;
			};
			let points = analysis::points(t.x(), t.y(), h.range);
			let curve = self.curve(&h.kind);
			let mean = || points.iter().map(|p| p.1).sum::<f64>() / points.len() as f64;
			let ends = [(h.range.0, points.first(), 1.0), (h.range.1, points.last(), -1.0)];
			for (x, point, side) in ends.into_iter().filter(|e| (f.x.0..=f.x.1).contains(&e.0)) {
				let y = match (&h.kind, point) {
					(HelperKind::Integral, Some(p)) => Some(p.1),
					(HelperKind::Statistics, Some(_)) => Some(mean()),
					_ => curve.as_ref().map(|c| c(x)),
				};
				let y = y.filter(|y| y.is_finite()).unwrap_or(f.y.0).clamp(f.y.0, f.y.1);
				let (x, y) = f.at((x, y));
				cr.move_to(x + 6.0 * side, y - 9.0);
				cr.line_to(x, y - 9.0);
				cr.line_to(x, y + 9.0);
				cr.line_to(x + 6.0 * side, y + 9.0);
			}
		}
		let _ = cr.stroke();
	}

	/// A fit or a model as a function of x.
	pub(super) fn curve(&self, kind: &HelperKind) -> Option<Box<dyn Fn(f64) -> f64>> {
		match kind {
			HelperKind::Fit { curve, coef, .. } if !coef.is_empty() => {
				let (curve, coef) = (*curve, coef.clone());
				Some(Box::new(move |x| analysis::curve_at(curve, &coef, x)))
			}
			HelperKind::Model { body, coef } => {
				let f = analysis::function(body, coef, self.angle())?;
				Some(Box::new(move |x| f.eval(x)))
			}
			_ => None,
		}
	}

	/// The circle on the examined point of each trace, and its tangent.
	fn draw_examined(&self, cr: &cairo::Context, f: &Frame, traces: &[Trace], set: &dyn Fn(f64)) {
		let Some(x) = self.cursor.get() else { return };
		let tangent = self.page().tangent;
		for (i, t) in traces.iter().enumerate() {
			let Some(p) = self.value_at(t, x).filter(|_| self.examines(f.graph, i)) else {
				continue;
			};
			let (px, py) = f.at(p);
			set(1.0);
			cr.set_line_width(1.5);
			cr.new_sub_path();
			cr.arc(px, py, 7.0, 0.0, std::f64::consts::TAU);
			let _ = cr.stroke();
			if let Some(m) = self.slope_at(t, p.0).filter(|_| tangent) {
				let end = |x: f64| f.at((x, p.1 + m * (x - p.0)));
				polyline(cr, [f.x.0, f.x.1].map(end).into_iter());
			}
		}
	}

	/// Puts the examined point at `x`.
	pub fn examine(&self, x: Option<f64>) {
		self.cursor.set(x);
		self.refresh_details();
		self.area.queue_draw();
	}

	/// Selects the readings from `a` to `b`, or none.
	pub fn select(&self, region: Option<(f64, f64)>) {
		let old = self.region.replace(region.map(|(a, b)| (a.min(b), a.max(b))));
		if old.is_some() != region.is_some() {
			self.menu_changed();
		}
		self.area.queue_draw();
	}

	/// The x of the reading nearest to `x`, as the pointer picks it; `x` itself with Interpolate on.
	fn snap(&self, x: f64) -> f64 {
		let traces: Vec<Trace> = self.shown_graphs().into_iter().flat_map(|g| self.traces(g)).collect();
		traces
			.iter()
			.filter_map(|t| self.value_at(t, x))
			.map(|p| p.0)
			.min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
			.unwrap_or(x)
	}

	fn step(&self, back: bool) {
		let Some(t) = self.shown_graphs().into_iter().flat_map(|g| self.traces(g)).next() else {
			return;
		};
		let p = t.points();
		let next = match self.cursor.get() {
			None => p.first(),
			Some(x) if back => p.iter().rev().find(|q| q.0 < x),
			Some(x) => p.iter().find(|q| q.0 > x),
		};
		if let Some(q) = next {
			self.examine(Some(q.0));
		}
	}

	pub(super) fn connect_graph(&self) {
		self.area.set_focusable(true);
		self.area.set_focus_on_click(true);
		let weak = Rc::downgrade(&self.0);
		self.area.set_draw_func(move |_, cr, w, h| {
			if let Some(v) = weak.upgrade() {
				DataQuestView(v).draw(cr, f64::from(w), f64::from(h));
			}
		});
		let drag = gtk::GestureDrag::new();
		let frame = |v: &DataQuestView, y: f64| {
			let all = v.frames(f64::from(v.area.width()), f64::from(v.area.height()));
			all.iter().find(|f| y <= f.bottom).or(all.last()).copied()
		};
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_begin(move |_, _, _| {
			if let Some(v) = weak.upgrade().map(DataQuestView) {
				v.area.grab_focus();
				v.drawn.borrow_mut().clear();
			}
		});
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_update(move |g, dx, dy| {
			let (Some(v), Some((x, y))) = (weak.upgrade().map(DataQuestView), g.start_point()) else {
				return;
			};
			let Some(f) = frame(&v, y) else { return };
			let p = f.point(x + dx, y + dy);
			match v.tool.get() {
				Tool::Predict(graph) => {
					if f.graph == graph && v.drawn.borrow().last().is_none_or(|q| p.0 > q.0) {
						v.drawn.borrow_mut().push(p);
						v.area.queue_draw();
					}
				}
				Tool::Region => {
					if dx.abs() >= 4.0 || v.region.get().is_some() {
						let to = v.snap(p.0);
						v.select(Some((v.snap(f.point(x, y).0), to)));
						v.examine(Some(to));
					}
				}
			}
		});
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_end(move |g, dx, _| {
			let (Some(v), Some((x, y))) = (weak.upgrade().map(DataQuestView), g.start_point()) else {
				return;
			};
			match v.tool.get() {
				Tool::Predict(graph) => {
					let stroke = v.drawn.take();
					if stroke.len() > 1 {
						v.tool.set(Tool::Region);
						let old = v.page().graphs.get(graph).map(|g| g.prediction.clone());
						let strokes = old.into_iter().flatten().chain([stroke]).collect();
						v.edit(VernierEdit::Prediction { graph, strokes });
						v.menu_changed();
					}
				}
				Tool::Region if dx.abs() < 4.0 => {
					v.select(None);
					if let Some(f) = frame(&v, y) {
						v.examine(Some(v.snap(f.point(x, y).0)));
					}
				}
				Tool::Region => {}
			}
		});
		self.area.add_controller(drag);
		let keys = gtk::EventControllerKey::new();
		let weak = Rc::downgrade(&self.0);
		keys.connect_key_pressed(move |_, key, _, state| {
			let Some(v) = weak.upgrade().map(DataQuestView) else {
				return glib::Propagation::Proceed;
			};
			match key {
				gdk::Key::Left | gdk::Key::Right => {
					let from = v.cursor.get();
					v.step(key == gdk::Key::Left);
					if state.contains(gdk::ModifierType::SHIFT_MASK)
						&& let (Some(from), Some(to)) = (from, v.cursor.get())
					{
						// The end the cursor was on moves.
						let fixed = match v.region.get() {
							Some((a, b)) if (from - b).abs() < (from - a).abs() => a,
							Some((_, b)) => b,
							None => from,
						};
						v.select(Some((fixed, to)));
					}
				}
				gdk::Key::Escape if v.tool.get() != Tool::Region => {
					v.tool.set(Tool::Region);
					v.drawn.borrow_mut().clear();
					v.area.queue_draw();
				}
				gdk::Key::Escape if v.region.get().is_some() => v.select(None),
				_ => return glib::Propagation::Proceed,
			}
			glib::Propagation::Stop
		});
		self.area.add_controller(keys);
	}
}

/// `vst:ppNonEWE`: which readings carry a marker.
pub const MARK_NONE: u8 = 0;
/// See [`MARK_NONE`]: some of them, spread over the run.
pub const MARK_SOME: u8 = 1;
/// See [`MARK_NONE`].
pub const MARK_ALL: u8 = 2;

fn span(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
	let (lo, hi) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
	(lo.is_finite() && hi > lo).then_some((lo, hi))
}

/// The span of the readings a graph shows, for Autoscale: horizontal and vertical.
pub fn data_span(points: &[(f64, f64)]) -> Option<((f64, f64), (f64, f64))> {
	let widen = |r: Option<(f64, f64)>, one: f64| r.unwrap_or((one - 1.0, one + 1.0));
	let first = points.first()?;
	Some((
		widen(span(points.iter().map(|p| p.0)), first.0),
		widen(span(points.iter().map(|p| p.1)), first.1),
	))
}

#[cfg(test)]
mod tests {
	use super::{MARKERS, clear_of_ends, marker, tick_labels};

	#[test]
	fn every_marker_but_the_circle_and_the_hash_has_an_outline() {
		for (name, _) in MARKERS {
			let round = ["Circle", "Double Hash"].contains(&name);
			assert_eq!(marker(name).is_empty(), round, "{name}");
		}
	}

	#[test]
	fn ticks_closer_than_the_digits_of_their_column_get_more() {
		assert_eq!(
			tick_labels(&[-0.5, 0.0, 0.5], (-1.0, 1.0), 0),
			["\u{2212}0.5", "0", "0.5", "\u{2212}1.0", "1.0"]
		);
		assert_eq!(
			tick_labels(&[200.0, 400.0], (0.0, 600.0), 0),
			["200", "400", "0", "600"]
		);
		assert_eq!(tick_labels(&[0.1, 0.2], (0.0, 0.3), 1), ["0.1", "0.2", "0", "0.3"]);
		assert_eq!(
			tick_labels(&[-1e-17, 0.05], (-1.0, 1.0), 1),
			["0", "0.05", "\u{2212}1.00", "1.00"]
		);
		assert_eq!(tick_labels(&[], (0.0, 3.0), 2), ["0", "3.00"]);
	}

	/// TI's axis of 0 to 12 has numbers at 0, 5.00 and 12.00, and none at its tick 10.
	#[test]
	fn a_number_beside_the_one_of_an_end_goes() {
		let place = |v: f64| (v * 28.0, 35.0);
		let kept = clear_of_ends(&[place(5.0), place(10.0)], [place(0.0), place(11.5)]);
		assert_eq!(kept, [true, false]);
	}
}
