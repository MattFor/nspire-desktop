//! What the page draws of its curves and relations, kept for the view it was made for. A redraw makes for itself what
//! takes a few milliseconds; the rest threads make, each one graph after the other, while the page shows the pictures
//! of the last view in their place. The next view or definition stops the threads.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{cairo, gio, glib};
use nspire_math::BinaryOp::{self, Eq, Ge, Gt, Lt};
use nspire_math::eval::{CompiledFunction, Slot};
use nspire_math::format::AngleMode;
use nspire_plot::Viewport;

use super::{GraphsView, HANDHELD, curve_point};

/// What one redraw may make itself.
const AT_ONCE: Duration = Duration::from_millis(12);

/// What the relations of a page may take together on the thread, and the bars and corners a page draws of them; past
/// it they get coarser cells.
const RELATIONS: Duration = Duration::from_secs(6);
const PARTS: usize = 200_000;

/// How long the thread works before the page shows what is done.
const BATCH: Duration = Duration::from_millis(150);

/// Pixels between two samples of a relation: as drawn, and the coarser ones of a costly relation.
const FINE: f64 = 2.0;
const MIDDLE: f64 = 4.0;
const COARSE: f64 = 8.0;
const COARSEST: f64 = 64.0;

/// A curve in graph units, without its gaps.
pub(super) type Pieces = Vec<Vec<(f64, f64)>>;

/// The points of a parametric or polar graph in order, `None` where it has none.
pub(super) type Points = Vec<Option<(f64, f64)>>;

/// `lhs − rhs` of a relation in x, with y in the slot.
pub(super) type Formula = (Arc<CompiledFunction>, Slot);

/// A relation's picture in the pixels of its view.
#[derive(Default)]
pub(super) struct Shape {
	/// The region: left, top and width of bars, each `cell` high.
	pub region: Vec<[f64; 3]>,
	pub cell: f64,
	/// The boundary, broken where it is not part of the region.
	pub line: Pieces,
}

/// The last picture of a graph with its view, and whether the graph is still the same.
pub(super) struct Kept<T>(RefCell<Option<(Viewport, Rc<T>)>>, Cell<bool>);

impl<T> Default for Kept<T> {
	fn default() -> Kept<T> {
		Kept(RefCell::new(None), Cell::new(false))
	}
}

impl<T> Kept<T> {
	/// The last picture, of whatever view.
	pub(super) fn last(&self) -> Option<(Viewport, Rc<T>)> {
		self.0.borrow().clone()
	}

	/// The graph has a new formula: the last picture shows until there is a new one. Without a formula there is none.
	pub(super) fn defined(&self, formula: bool) {
		self.1.set(false);
		if !formula {
			self.0.take();
		}
	}

	fn is_current(&self) -> bool {
		self.1.get()
	}

	fn is_for(&self, vp: &Viewport) -> bool {
		self.is_current() && self.0.borrow().as_ref().is_some_and(|(at, _)| at == vp)
	}

	fn keep(&self, vp: &Viewport, made: T) {
		self.0.replace(Some((*vp, Rc::new(made))));
		self.1.set(true);
	}
}

/// The work on the threads; without it, they stop.
pub(super) struct Job {
	view: Viewport,
	stop: Arc<AtomicBool>,
	/// The threads that still work.
	threads: Cell<usize>,
	/// A thread ended without its pictures: nothing waits for them, and only another view asks again.
	failed: Cell<bool>,
}

impl Job {
	/// A thread ended; whether all pictures are there.
	fn ended(&self, failed: bool) -> bool {
		self.threads.set(self.threads.get() - 1);
		self.failed.set(self.failed.get() || failed);
		self.threads.get() == 0 && !self.failed.get()
	}
}

thread_local! {
	/// One clone for each thread of all pages.
	static THREADS: Rc<()> = Rc::default();
}

impl Drop for Job {
	fn drop(&mut self) {
		self.stop.store(true, Ordering::Relaxed);
	}
}

/// An index into the page's graphs of each kind.
#[derive(Clone, Copy)]
enum Item {
	Curve(usize),
	Param(usize),
	Relation(usize),
}

/// What a picture is made from.
enum Work {
	Curve(Arc<CompiledFunction>),
	Param {
		functions: Vec<Option<Arc<CompiledFunction>>>,
		/// First and last parameter, and the steps between them.
		range: [f64; 2],
		steps: usize,
		angle: AngleMode,
	},
	/// A formula of its own: the window's thread sets the slot of the page's.
	Relation(Arc<Mutex<Formula>>, BinaryOp),
}

enum Made {
	Curve(Pieces),
	Param(Points),
	Relation(Shape),
}

impl Work {
	/// The picture for `vp`, a relation's with samples `cell` pixels apart; `None` once `give_up` says so, and for a
	/// relation with more than `parts` bars and corners.
	fn run(&self, vp: &Viewport, cell: f64, parts: usize, give_up: &dyn Fn() -> bool) -> Option<Made> {
		let made = match self {
			Work::Curve(f) => {
				let f = |x| if give_up() { f64::NAN } else { f.eval(x) };
				Made::Curve(nspire_plot::sample(f, &vp.window, vp.width as usize))
			}
			Work::Param {
				functions,
				range: [first, last],
				steps,
				angle,
			} => {
				let t = |i: usize| first + (last - first) * i as f64 / *steps as f64;
				let points = (0..=*steps).map(|i| (!give_up()).then(|| curve_point(functions, t(i), *angle))?);
				Made::Param(points.collect())
			}
			Work::Relation(formula, op) => {
				let formula = formula.lock().ok()?;
				let f = |x, y| if give_up() { f64::NAN } else { value(&formula, x, y) };
				let (values, cols) = grid(f, vp, cell);
				if give_up() {
					return None;
				}
				let s = shape(&values, cols, cell, *op);
				if s.region.len() + s.line.iter().map(Vec::len).sum::<usize>() > parts {
					return None;
				}
				Made::Relation(s)
			}
		};
		(!give_up()).then_some(made)
	}
}

/// `lhs − rhs` at `(x, y)`.
pub(super) fn value((f, slot): &Formula, x: f64, y: f64) -> f64 {
	slot.set(y);
	f.eval(x)
}

/// `f` on a grid over the view, `cell` pixels apart, row by row, and the columns.
pub(super) fn grid(f: impl Fn(f64, f64) -> f64, vp: &Viewport, cell: f64) -> (Vec<f64>, usize) {
	let cols = (vp.width / cell).ceil() as usize + 1;
	let rows = (vp.height / cell).ceil() as usize + 1;
	let mut values = Vec::with_capacity(cols * rows);
	for r in 0..rows {
		let y = vp.from_px(0.0, r as f64 * cell).1;
		values.extend((0..cols).map(|c| f(vp.from_px(c as f64 * cell, 0.0).0, y)));
	}
	(values, cols)
}

fn shape(values: &[f64], cols: usize, cell: f64, op: BinaryOp) -> Shape {
	let inside = |v: f64| match op {
		Eq => false,
		Gt | Ge => v > 0.0,
		_ => v < 0.0,
	};
	let mut region = Vec::new();
	for (row, line) in values.chunks(cols).enumerate() {
		let mut col = 0;
		for bar in line.chunk_by(|a, b| inside(*a) == inside(*b)) {
			if inside(bar[0]) {
				let (x, y) = (col as f64 * cell, row as f64 * cell);
				region.push([x - cell / 2.0, y - cell / 2.0, bar.len() as f64 * cell]);
			}
			col += bar.len();
		}
	}
	let segments = nspire_plot::Grid { values, cols, cell }.contour();
	let line = if matches!(op, Lt | Gt) {
		// A strict boundary keeps the segments in every other square of a fine checkerboard, which reads as TI's
		// dotted line in any direction (s8, L).
		let square = 1.5 * HANDHELD;
		let kept = segments.iter().filter(|[(x0, y0), (x1, y1)]| {
			let (mx, my) = ((x0 + x1) / (2.0 * square), (y0 + y1) / (2.0 * square));
			(mx.floor() + my.floor()) as i64 % 2 == 0
		});
		kept.map(|s| s.to_vec()).collect()
	} else {
		nspire_plot::chains(&segments)
	};
	Shape { region, cell, line }
}

/// Makes a path in the pixels of view `from` where they lie in `vp`: the picture of the last view moves with the page.
pub(super) fn in_view(cr: &cairo::Context, from: &Viewport, vp: &Viewport, path: impl FnOnce()) {
	if from == vp {
		return path();
	}
	let place = |x: f64, y: f64| {
		let (x, y) = from.from_px(x, y);
		vp.to_px(x, y)
	};
	let ((x0, y0), (x1, y1)) = (place(0.0, 0.0), place(100.0, 100.0));
	let (sx, sy) = ((x1 - x0) / 100.0, (y1 - y0) / 100.0);
	// Cairo keeps a pixel in 24 bits.
	let fits = |scale: f64, at: f64| (1e-3..1e3).contains(&scale) && at.abs() < 1e6;
	if fits(sx, x0) && fits(sy, y0) && cr.save().is_ok() {
		cr.translate(x0, y0);
		cr.scale(sx, sy);
		path();
		let _ = cr.restore();
	}
}

impl GraphsView {
	/// What `vp` still needs, of hidden graphs too with `all`.
	fn to_sample(&self, vp: &Viewport, all: bool) -> Vec<(Item, Work)> {
		let mut out = Vec::new();
		let measures = self.measures.borrow();
		// The edge of a shaded area, whose graph may be hidden.
		let shaded = |name: &String| measures.iter().any(|(m, _)| m.graphs.contains(name));
		for (i, c) in self.curves.borrow().iter().enumerate() {
			if let Some(f) = c.compiled.as_ref()
				&& (c.visible || all || shaded(&c.name))
				&& !c.drawn.is_for(vp)
			{
				out.push((Item::Curve(i), Work::Curve(f.clone())));
			}
		}
		for (i, c) in self.params.borrow().iter().enumerate() {
			if (c.visible || all) && !c.drawn.is_current() && c.compiled.iter().all(Option::is_some) {
				let work = Work::Param {
					functions: c.compiled.clone(),
					range: [c.range[0], c.range[1]],
					steps: c.samples(),
					angle: c.angle,
				};
				out.push((Item::Param(i), work));
			}
		}
		for (i, r) in self.relations.borrow().iter().enumerate() {
			if let Some((_, own)) = r.compiled.as_ref()
				&& (r.visible || all)
				&& !r.drawn.is_for(vp)
			{
				out.push((Item::Relation(i), Work::Relation(own.clone(), r.op)));
			}
		}
		out
	}

	fn keep(&self, item: Item, vp: &Viewport, made: Made) {
		match (item, made) {
			(Item::Curve(i), Made::Curve(m)) => {
				if let Some(c) = self.curves.borrow().get(i) {
					c.drawn.keep(vp, m);
				}
			}
			(Item::Param(i), Made::Param(m)) => {
				if let Some(c) = self.params.borrow().get(i) {
					c.drawn.keep(vp, m);
				}
			}
			(Item::Relation(i), Made::Relation(m)) => {
				if let Some(r) = self.relations.borrow().get(i) {
					r.drawn.keep(vp, m);
				}
			}
			_ => {}
		}
	}

	/// Function `name` from `lo` to `hi` as drawn: the edge of a shaded area.
	pub(super) fn edge(&self, name: Option<&String>, lo: f64, hi: f64) -> Option<Vec<(f64, f64)>> {
		let curves = self.curves.borrow();
		let c = curves.iter().find(|c| Some(&c.name) == name)?;
		let (f, (_, pieces)) = (c.compiled.as_ref()?, c.drawn.last()?);
		let inside = pieces.iter().flatten().filter(|(x, _)| (lo..hi).contains(x));
		let mut edge = vec![(lo, f.eval(lo))];
		edge.extend(inside);
		edge.push((hi, f.eval(hi)));
		edge.retain(|(_, y)| y.is_finite());
		Some(edge)
	}

	/// Definitions changed, and with them what a picture costs.
	pub(super) fn stop_sampling(&self) {
		self.sampling.take();
		self.slow.set(false);
	}

	/// Makes the pictures for `vp`, now or on a thread, which draws the page again after each.
	pub(super) fn sample(&self, vp: &Viewport, all: bool) {
		if self.sampling.borrow().as_ref().is_some_and(|j| j.view == *vp) {
			return;
		}
		self.sampling.take();
		let mut left = self.to_sample(vp, all);
		let relations = self.relations.borrow().len().max(1);
		// A plain curve has about 2000 parts.
		let (limit, parts) = (RELATIONS / relations as u32, (PARTS / relations).max(3000));
		if !self.slow.get() {
			let until = Instant::now() + AT_ONCE;
			let (calls, over) = (Cell::new(0u32), Cell::new(false));
			let give_up = || {
				let n = calls.get().wrapping_add(1);
				calls.set(n);
				// The first ones too: one value of an integral or a program may take long.
				if (n < 8 || n.is_multiple_of(8)) && Instant::now() >= until {
					over.set(true);
				}
				over.get()
			};
			left.retain(|(item, work)| {
				let made = work.run(vp, FINE, parts, &give_up);
				made.map(|m| self.keep(*item, vp, m)).is_none()
			});
			self.slow.set(over.get());
		}
		if left.is_empty() {
			return;
		}
		let busy = THREADS.with(Rc::strong_count) - 1;
		let threads = nspire_geo::processors().saturating_sub(busy).clamp(1, left.len());
		let stop = Arc::new(AtomicBool::new(false));
		*self.sampling.borrow_mut() = Some(Job {
			view: *vp,
			stop: stop.clone(),
			threads: Cell::new(threads),
			failed: Cell::default(),
		});
		let task = |(item, work)| {
			let cell = if matches!(item, Item::Relation(_)) {
				COARSE
			} else {
				FINE
			};
			Task { item, work, cell }
		};
		// Every thread has graphs of its own, so the pictures of one come in order.
		let mut shares: Vec<VecDeque<Task>> = (0..threads).map(|_| VecDeque::new()).collect();
		for (i, t) in left.into_iter().map(task).enumerate() {
			shares[i % threads].push_back(t);
		}
		for share in shares {
			self.sample_share(share, *vp, (limit, parts), stop.clone());
		}
	}

	/// Makes the pictures of `left` on a thread, unless `stop` says that they are not wanted any more.
	fn sample_share(
		&self,
		mut left: VecDeque<Task>,
		vp: Viewport,
		(limit, parts): (Duration, usize),
		stop: Arc<AtomicBool>,
	) {
		let (weak, counted) = (Rc::downgrade(&self.0), THREADS.with(Rc::clone));
		glib::spawn_future_local(async move {
			let _counted = counted;
			while !left.is_empty() {
				let stopped = stop.clone();
				let run = move || batch(left, &vp, limit, parts, &|| stopped.load(Ordering::Relaxed));
				let done = gio::spawn_blocking(run).await;
				let view = weak.upgrade().map(GraphsView);
				let Some(v) = view.filter(|_| !stop.load(Ordering::Relaxed)) else {
					return;
				};
				let Ok(Some((made, more))) = done else {
					if let Some(job) = &*v.sampling.borrow() {
						job.ended(true);
					}
					return;
				};
				for (item, made) in made {
					v.keep(item, &vp, made);
				}
				v.area.queue_draw();
				left = more;
			}
			if let Some(v) = weak.upgrade().filter(|_| !stop.load(Ordering::Relaxed)) {
				let all = v.sampling.borrow().as_ref().is_some_and(|j| j.ended(false));
				if all {
					v.sampling.take();
					GraphsView(v).tell_blank();
				}
			}
		});
	}

	/// Whether the page still waits for the engine or for pictures of its view.
	pub fn is_sampling(&self) -> bool {
		match &*self.sampling.borrow() {
			Some(job) => job.threads.get() > 0,
			None => {
				let to_do = || !self.to_sample(&self.viewport(), false).is_empty();
				self.area.is_mapped() && (self.compiling.get() || to_do())
			}
		}
	}

	/// For tests: whether the page is on the screen with all pictures of its view.
	pub fn is_drawn(&self) -> bool {
		self.area.is_mapped() && self.area.width() > 1 && !self.is_sampling()
	}
}

/// A picture that the thread has to make, a relation's with samples `cell` pixels apart.
struct Task {
	item: Item,
	work: Work,
	cell: f64,
}

/// Finished pictures, in order: a later one of the same graph is the finer one.
type Done = Vec<(Item, Made)>;

/// The pictures that are done after [`BATCH`], and the tasks left; `None` once `give_up` says so. A relation gets a
/// coarse picture first, then a finer one that takes no longer than `limit`.
fn batch(
	mut tasks: VecDeque<Task>,
	vp: &Viewport,
	limit: Duration,
	parts: usize,
	give_up: &dyn Fn() -> bool,
) -> Option<(Done, VecDeque<Task>)> {
	let start = Instant::now();
	let mut done = Vec::new();
	while start.elapsed() < BATCH
		&& let Some(mut t) = tasks.pop_front()
	{
		let begun = Instant::now();
		let made = t.work.run(vp, t.cell, parts, give_up);
		let took = begun.elapsed();
		if give_up() {
			return None;
		}
		let Some(made) = made else {
			// Too many parts. Past the middle the coarse picture stays.
			if t.cell != MIDDLE && t.cell < COARSEST {
				t.cell *= 2.0;
				tasks.push_front(t);
			}
			continue;
		};
		done.push((t.item, made));
		if t.cell != COARSE {
			continue;
		}
		let time = |cell: f64| took.mul_f64((COARSE / cell).powi(2));
		let finer = [FINE, MIDDLE].into_iter().find(|c| time(*c) <= limit);
		if let Some(cell) = finer {
			t.cell = cell;
			// Every relation gets its coarse picture before one takes long.
			if time(cell) > BATCH {
				tasks.push_back(t);
			} else {
				tasks.push_front(t);
			}
		}
	}
	Some((done, tasks))
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_plot::Window;

	#[test]
	fn a_relation_is_drawn_in_bars_and_stops_when_told() {
		let vp = Viewport {
			window: Window {
				xmin: -10.0,
				xmax: 10.0,
				ymin: -10.0,
				ymax: 10.0,
			},
			width: 40.0,
			height: 40.0,
		};
		let formula = super::super::compile_relation(
			&nspire_math::parse("y-x").expect("parses"),
			&nspire_math::eval::NoEnvironment,
			AngleMode::Radian,
		);
		let (_, own) = formula.expect("compiles");
		let work = Work::Relation(own, Gt);
		let Some(Made::Relation(s)) = work.run(&vp, FINE, 1000, &|| false) else {
			panic!("no picture");
		};
		// 21 rows of 21 samples: above the diagonal one bar a row, 20 samples in the first and none in the last.
		assert_eq!(s.region.len(), 20);
		assert_eq!(s.region[0], [-1.0, -1.0, 40.0]);
		assert_eq!(s.region.iter().map(|r| r[2]).sum::<f64>(), 2.0 * 210.0);
		assert!(!s.line.is_empty());
		assert!(work.run(&vp, FINE, 1000, &|| true).is_none());
		assert!(work.run(&vp, FINE, 20, &|| false).is_none());
	}

	#[test]
	fn a_relation_with_too_many_parts_gets_coarser_cells() {
		let vp = Viewport {
			window: Window::STANDARD,
			width: 640.0,
			height: 480.0,
		};
		let cells = |text: &str, parts: usize| {
			let relation = nspire_math::parse(text).expect("parses");
			let formula =
				super::super::compile_relation(&relation, &nspire_math::eval::NoEnvironment, AngleMode::Radian);
			let work = Work::Relation(formula.expect("compiles").1, Gt);
			let item = Item::Relation(0);
			let mut left = VecDeque::from([Task {
				item,
				work,
				cell: COARSE,
			}]);
			let mut cells = Vec::new();
			while !left.is_empty() {
				let (done, more) = batch(left, &vp, RELATIONS, parts, &|| false).expect("not stopped");
				for (_, made) in done {
					if let Made::Relation(s) = made {
						cells.push(s.cell);
					}
				}
				left = more;
			}
			cells
		};
		assert_eq!(cells("y-x", 3000), [COARSE, FINE]);
		assert_eq!(cells("sin(1000*x*y)", 3000), [2.0 * COARSE]);
	}

	#[test]
	fn a_changed_graph_keeps_its_last_picture() {
		let vp = Viewport {
			window: Window::STANDARD,
			width: 10.0,
			height: 10.0,
		};
		let kept = Kept::default();
		assert!(kept.last().is_none() && !kept.is_for(&vp));
		kept.keep(&vp, 1);
		let wider = Viewport { width: 20.0, ..vp };
		assert!(kept.is_for(&vp) && !kept.is_for(&wider));
		kept.defined(true);
		assert!(!kept.is_for(&vp) && kept.last().is_some_and(|k| *k.1 == 1));
		kept.defined(false);
		assert!(kept.last().is_none());
	}
}
