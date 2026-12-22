//! Trace ▸ Path Plot: the graphs of one kind drawn step by step, as they are plotted.

use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use nspire_plot::Viewport;

use super::{GraphsView, HANDHELD, Target, Tool, number, pen, trace_step};

/// TI follows no more graphs than this at once.
const MOST: usize = 4;
/// Time from one step to the next.
const BEAT: Duration = Duration::from_millis(100);
/// With more steps than this the path has no dots: they would lie on each other.
const DOTS: f64 = 2000.0;

/// The graphs a Path Plot follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathKind {
	Function,
	Parametric,
	Polar,
}

impl PathKind {
	/// What to say on a page that shows no graph of the kind.
	pub fn missing(self) -> &'static str {
		match self {
			PathKind::Function => "The page shows no function graph for Path Plot to follow.",
			PathKind::Parametric => "The page shows no parametric graph for Path Plot to follow.",
			PathKind::Polar => "The page shows no polar graph for Path Plot to follow.",
		}
	}
}

/// What Path Setup sets. It is the page's until it closes: nothing of it is saved.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PathSetup {
	pub kind: PathKind,
	/// Automatic without one.
	pub step: Option<f64>,
	/// The rest of each graph shows faint.
	pub future: bool,
	/// The coordinates of each graph's newest point show.
	pub coordinates: bool,
}

impl Default for PathSetup {
	fn default() -> PathSetup {
		PathSetup {
			kind: PathKind::Function,
			step: None,
			future: false,
			coordinates: true,
		}
	}
}

/// A Path Plot on the page.
pub(super) struct PathPlot {
	targets: Vec<Target>,
	/// The first and the last value of `x`, `t` or `θ`.
	range: [f64; 2],
	step: f64,
	/// The value it is at.
	at: f64,
	/// It plays.
	timer: Option<glib::SourceId>,
	bar: gtk::Box,
	play: gtk::Button,
}

impl PathPlot {
	/// `by` steps on; a step ends on a multiple of the step from the start, and none leaves the range.
	fn go(&mut self, by: f64) {
		let [from, to] = self.range;
		let steps = (self.at - from) / self.step;
		let next = if by > 0.0 {
			(steps + 1e-9).floor()
		} else {
			(steps - 1e-9).ceil()
		} + by;
		self.at = (from + next * self.step).clamp(from, to);
	}

	fn stop(&mut self) {
		if let Some(t) = self.timer.take() {
			t.remove();
		}
	}
}

impl GraphsView {
	/// Path Plot ▸ Function, Parametric or Polar: it stands at the first value until it is played.
	pub(super) fn start_path(&self, kind: PathKind) {
		self.set_tool(Tool::Pointer);
		let mut setup = self.path_setup.get();
		setup.kind = kind;
		self.path_setup.set(setup);
		let targets: Vec<Target> = self
			.traceable()
			.into_iter()
			.filter(|t| match (*t, kind) {
				(Target::Function(_), PathKind::Function) => true,
				(Target::Curve(i), PathKind::Parametric) => self.params.borrow()[i].names.len() == 2,
				(Target::Curve(i), PathKind::Polar) => self.params.borrow()[i].names.len() == 1,
				_ => false,
			})
			.collect();
		if targets.is_empty() || targets.len() > MOST {
			if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
				let text = if targets.is_empty() {
					kind.missing()
				} else {
					"Path Plot follows up to 4 graphs. Hide some of them and try again."
				};
				glib::spawn_future_local(async move { crate::ui::dialogs::info(&w.win, text).await });
			}
			return;
		}
		self.show_entry(false, true);
		let window = self.window.get();
		let (range, auto) = targets
			.iter()
			.filter_map(|t| match t {
				Target::Curve(i) => Some(self.params.borrow()[*i].range),
				_ => None,
			})
			.map(|[a, b, step]| ([a.min(b), a.max(b)], step.abs()))
			.reduce(|(a, s), (b, r)| ([a[0].min(b[0]), a[1].max(b[1])], s.min(r)))
			.unwrap_or_else(|| {
				let step = self.trace_step.get().value().unwrap_or_else(|| trace_step(&window));
				([window.xmin, window.xmax], step)
			});
		let step = setup.step.unwrap_or(auto);
		// Two foreign range ends can be equal or no numbers.
		if !(range[1] - range[0] > 0.0 && step > 0.0) {
			return;
		}
		let button = |text: &str, name: &str| {
			let b = gtk::Button::with_label(text);
			b.set_widget_name(name);
			// The arrow keys stay the page's.
			b.set_focus_on_click(false);
			b
		};
		let (reset, play) = (button("Reset", "path-reset"), button("Play", "path-play"));
		let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		bar.set_halign(gtk::Align::Start);
		bar.set_valign(gtk::Align::Start);
		bar.set_margin_start(12);
		bar.set_margin_top(12);
		bar.append(&reset);
		bar.append(&play);
		let weak = Rc::downgrade(&self.0);
		play.connect_clicked(move |_| {
			if let Some(v) = weak.upgrade().map(GraphsView) {
				let playing = v.path.borrow().as_ref().is_some_and(|p| p.timer.is_some());
				v.play_path(!playing);
			}
		});
		let weak = Rc::downgrade(&self.0);
		reset.connect_clicked(move |_| {
			if let Some(v) = weak.upgrade().map(GraphsView) {
				v.path_to(f64::NEG_INFINITY);
			}
		});
		// The page's corner: over an analytic window the bar would cover the graphs.
		let page = self.entry_row.ancestor(gtk::Overlay::static_type());
		page.and_downcast::<gtk::Overlay>()
			.unwrap_or_else(|| self.root.clone())
			.add_overlay(&bar);
		*self.path.borrow_mut() = Some(PathPlot {
			targets,
			range,
			step,
			at: range[0],
			timer: None,
			bar,
			play,
		});
		self.path_moved();
	}

	/// Escape, another tool or another view ends it.
	pub(super) fn end_path(&self) {
		let Some(mut path) = self.path.borrow_mut().take() else {
			return;
		};
		path.stop();
		if let Some(page) = path.bar.parent().and_downcast::<gtk::Overlay>() {
			page.remove_overlay(&path.bar);
		}
		self.path_moved();
	}

	fn play_path(&self, on: bool) {
		if let Some(p) = self.path.borrow_mut().as_mut() {
			p.stop();
			if on {
				// From the end it begins again.
				if p.at >= p.range[1] {
					p.at = p.range[0];
				}
				let weak = Rc::downgrade(&self.0);
				p.timer = Some(glib::timeout_add_local(BEAT, move || {
					weak.upgrade()
						.map_or(glib::ControlFlow::Break, |v| GraphsView(v).beat())
				}));
			}
		}
		self.path_moved();
	}

	/// One step of the animation.
	fn beat(&self) -> glib::ControlFlow {
		let more = self.path.borrow_mut().as_mut().is_some_and(|p| {
			p.go(1.0);
			let more = p.at < p.range[1];
			if !more {
				// This source ends by itself.
				p.timer = None;
			}
			more
		});
		self.path_moved();
		if more {
			glib::ControlFlow::Continue
		} else {
			glib::ControlFlow::Break
		}
	}

	/// The Path Plot stops at `at`, or at the end of its range nearest to it; `false` without one.
	pub(super) fn path_to(&self, at: f64) -> bool {
		match self.path.borrow_mut().as_mut() {
			Some(p) => {
				p.stop();
				p.at = at.clamp(p.range[0], p.range[1]);
			}
			None => return false,
		}
		self.path_moved();
		true
	}

	fn path_moved(&self) {
		if let Some(p) = self.path.borrow().as_ref() {
			p.play.set_label(if p.timer.is_some() { "Pause" } else { "Play" });
		}
		self.place_marks();
		self.area.queue_draw();
	}

	/// The coordinates of each graph's newest point, in the form of Graph Trace.
	pub(super) fn path_texts(&self) -> Vec<(Option<gdk::RGBA>, String)> {
		let path = self.path.borrow();
		path.iter()
			.filter(|_| self.path_setup.get().coordinates)
			.flat_map(|p| p.targets.iter().filter_map(|t| self.graph_text(*t, p.at, false)))
			.collect()
	}

	/// The point of a graph at a value of `x`, `t` or `θ`.
	fn path_point(&self, target: Target, at: f64) -> Option<(f64, f64)> {
		let (x, y) = match target {
			Target::Function(i) => (at, self.curves.borrow().get(i)?.compiled.as_ref()?.eval(at)),
			Target::Curve(i) => {
				let params = self.params.borrow();
				let c = params.get(i)?;
				// Graphs of other ranges begin later or end earlier.
				let [a, b, _] = c.range;
				(a.min(b)..=a.max(b)).contains(&at).then_some(())?;
				c.at(at)?
			}
			Target::Sequence(_) | Target::Solution(_) => return None,
		};
		(x.is_finite() && y.is_finite()).then_some((x, y))
	}

	/// Whether the Path Plot draws this graph, not the page.
	pub(super) fn path_has(&self, target: Target) -> bool {
		self.path.borrow().as_ref().is_some_and(|p| p.targets.contains(&target))
	}

	/// The graphs up to the value the path is at, with a dot at each step, and the rest faint when it shows.
	pub(super) fn draw_path(&self, cr: &gtk::cairo::Context, vp: &Viewport) {
		let path = self.path.borrow();
		let Some(p) = path.as_ref() else { return };
		let fg = self.area.color();
		let limit = 4.0 * (vp.width + vp.height);
		for &target in &p.targets {
			// The graph as values and points, a gap where it breaks.
			let (graph, colour, weight, style) = match target {
				Target::Function(i) => {
					let curves = self.curves.borrow();
					let Some((c, (_, pieces))) = curves.get(i).and_then(|c| Some((c, c.drawn.last()?))) else {
						continue;
					};
					let mut graph = Vec::new();
					for piece in pieces.iter() {
						graph.extend(piece.iter().map(|&(x, y)| (x, Some((x, y)))));
						graph.extend(piece.last().map(|&(x, _)| (x, None)));
					}
					(graph, c.colour, c.weight, c.style)
				}
				Target::Curve(i) => {
					let params = self.params.borrow();
					let Some(c) = params.get(i) else { continue };
					let ([a, b, _], points) = (c.range, c.points());
					let value = |k: usize| a + (b - a) * k as f64 / points.len().saturating_sub(1).max(1) as f64;
					let graph = points.iter().enumerate().map(|(k, q)| (value(k), *q)).collect();
					(graph, c.colour, c.weight, c.style)
				}
				Target::Sequence(_) | Target::Solution(_) => continue,
			};
			let colour = colour.unwrap_or(fg);
			let stroke = |points: &mut dyn Iterator<Item = Option<(f64, f64)>>| {
				let mut down = false;
				for q in points {
					if let Some((x, y)) = q {
						let (px, py) = vp.to_px(x, y);
						let (px, py) = (px.clamp(-limit, limit), py.clamp(-limit, limit));
						if down {
							cr.line_to(px, py);
						} else {
							cr.move_to(px, py);
						}
					}
					down = q.is_some();
				}
				let _ = cr.stroke();
			};
			let ink = |alpha: f32| {
				let [r, g, b] = [colour.red(), colour.green(), colour.blue()].map(f64::from);
				cr.set_source_rgba(r, g, b, f64::from(alpha * colour.alpha()));
			};
			pen(cr, weight, style, false);
			let now = self.path_point(target, p.at);
			if self.path_setup.get().future {
				ink(0.3);
				let rest = graph.iter().filter(|(v, _)| *v >= p.at).map(|(_, q)| *q);
				stroke(&mut now.map(Some).into_iter().chain(rest));
			}
			ink(1.0);
			let done = graph.iter().filter(|(v, _)| *v <= p.at).map(|(_, q)| *q);
			stroke(&mut done.chain(now.map(Some)));
			let steps = (p.at - p.range[0]) / p.step;
			let dots = (0..=steps.min(DOTS) as u32).map(|k| p.range[0] + f64::from(k) * p.step);
			let dots = dots
				.filter(|_| steps <= DOTS)
				.filter_map(|v| self.path_point(target, v));
			for ((x, y), r) in dots.map(|q| (q, 1.2)).chain(now.map(|q| (q, 2.0))) {
				let (px, py) = vp.to_px(x, y);
				if px.abs() <= limit && py.abs() <= limit {
					cr.new_sub_path();
					cr.arc(px, py, r * HANDHELD, 0.0, std::f64::consts::TAU);
				}
			}
			let _ = cr.fill();
		}
		// TI marks the value on the graphs of functions with a dotted line.
		if self.path_setup.get().kind == PathKind::Function {
			let (x, _) = vp.to_px(p.at, 0.0);
			cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), fg.alpha().into());
			cr.set_line_width(HANDHELD);
			cr.set_dash(&[HANDHELD, 2.0 * HANDHELD], 0.0);
			cr.move_to(x.round() + 0.5, 0.0);
			cr.line_to(x.round() + 0.5, vp.height);
			let _ = cr.stroke();
			cr.set_dash(&[], 0.0);
		}
	}

	/// Left and Right step, Up and Down show or hide the rest of the graphs, a number goes to its value.
	pub(super) fn path_key(&self, key: gdk::Key) -> bool {
		use gdk::Key;
		let Some(at) = self.path.borrow().as_ref().map(|p| p.at) else {
			return false;
		};
		let mut setup = self.path_setup.get();
		match key {
			Key::Left | Key::KP_Left | Key::Right | Key::KP_Right => {
				let back = matches!(key, Key::Left | Key::KP_Left);
				if let Some(p) = self.path.borrow_mut().as_mut() {
					p.stop();
					p.go(if back { -1.0 } else { 1.0 });
				}
				self.path_moved();
			}
			Key::Up | Key::KP_Up | Key::Down | Key::KP_Down => {
				setup.future = !setup.future;
				self.path_setup.set(setup);
				self.path_moved();
			}
			Key::Escape => self.end_path(),
			_ => {
				let var = match setup.kind {
					PathKind::Function => "x",
					PathKind::Parametric => "t",
					PathKind::Polar => "θ",
				};
				let first = self.path.borrow().as_ref().and_then(|p| p.targets.first().copied());
				let near = first.and_then(|t| self.path_point(t, at)).unwrap_or((0.0, 0.0));
				return self.ask_number(key, var, self.viewport().to_px(near.0, near.1));
			}
		}
		true
	}

	/// Path Plot ▸ Path Setup.
	pub(super) fn ask_path_setup(&self, parent: &gtk::Window) {
		let now = self.path_setup.get();
		let dlg = gtk::Window::builder()
			.title("Path Setup")
			.transient_for(parent)
			.modal(true)
			.resizable(false)
			.build();
		let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
		let kind = gtk::DropDown::from_strings(&["Function", "Parametric", "Polar"]);
		kind.set_selected(now.kind as u32);
		let text = now.step.map_or_else(|| "Automatic".to_owned(), |s| s.to_string());
		let step = gtk::Entry::builder().text(text).activates_default(true).build();
		step.set_widget_name("path-step");
		let named = |row: i32, text: &str, w: &gtk::Widget| {
			let l = gtk::Label::builder().label(text).xalign(1.0).build();
			w.update_property(&[gtk::accessible::Property::Label(text.trim_end_matches(':'))]);
			grid.attach(&l, 0, row, 1, 1);
			grid.attach(w, 1, row, 1, 1);
		};
		named(0, "Graph Type:", kind.upcast_ref());
		named(1, "Path Step:", step.upcast_ref());
		let future = gtk::CheckButton::with_label("Show Future Path");
		future.set_active(now.future);
		let coordinates = gtk::CheckButton::with_label("Show Point Coordinates");
		coordinates.set_active(now.coordinates);
		let (ok, cancel) = (gtk::Button::with_label("OK"), gtk::Button::with_label("Cancel"));
		let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		bar.set_homogeneous(true);
		bar.set_halign(gtk::Align::End);
		bar.append(&ok);
		bar.append(&cancel);
		let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
		body.set_margin_top(12);
		body.set_margin_bottom(12);
		body.set_margin_start(12);
		body.set_margin_end(12);
		body.append(&grid);
		body.append(&future);
		body.append(&coordinates);
		body.append(&bar);
		dlg.set_child(Some(&body));
		dlg.set_default_widget(Some(&ok));
		let view = self.clone();
		ok.connect_clicked(move |b| {
			let typed = step.text();
			let typed = typed.trim();
			let step = if typed.is_empty() || typed.eq_ignore_ascii_case("automatic") {
				None
			} else {
				match number(typed).filter(|s| s.is_finite() && *s > 0.0) {
					Some(s) => Some(s),
					// The dialog stays for a correction.
					None => {
						if let Some(p) = b.root().and_downcast::<gtk::Window>() {
							crate::ui::dialogs::show_error(&p, "Path step must be positive".into());
						}
						return;
					}
				}
			};
			let kind = match kind.selected() {
				1 => PathKind::Parametric,
				2 => PathKind::Polar,
				_ => PathKind::Function,
			};
			view.path_setup.set(PathSetup {
				kind,
				step,
				future: future.is_active(),
				coordinates: coordinates.is_active(),
			});
			// A path on the page begins again with the new settings.
			if view.path.borrow().is_some() {
				view.start_path(kind);
			}
			crate::ui::dialogs::close_window(b);
		});
		cancel.connect_clicked(crate::ui::dialogs::close_window);
		crate::ui::dialogs::add_escape(&dlg);
		dlg.present();
	}

	/// For tests: the value the Path Plot is at, and whether it plays.
	pub fn path_state(&self) -> Option<(f64, bool)> {
		self.path.borrow().as_ref().map(|p| (p.at, p.timer.is_some()))
	}
}
