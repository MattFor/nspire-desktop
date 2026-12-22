//! Analyze Graph's points and numbers follow their graphs: a changed function or variable finds and measures them
//! again. The page shows them so, and the file keeps the numbers of now; TI's software finds the points itself when
//! it opens the file.

use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{gio, glib};
use nspire_cas::Cas;
use nspire_doc::Edit;
use nspire_doc::apps::{
	App, GraphsEdit, Interest, Measure, MeasureKind, PointOfInterest, coordinate_text, graph_settings, point_text,
};
use nspire_math::MathNode;
use nspire_math::eval::CompiledFunction;

use super::{GraphsView, value_of};
use crate::ui::editor::DocTab;

/// What the CAS works a measured number out from: `bodies` are the graphs' expressions, `xs` the point or bounds.
pub(super) fn entry_of(kind: MeasureKind, bodies: &[String], xs: &[f64]) -> Option<MathNode> {
	let text = match (kind, bodies, xs) {
		(MeasureKind::Slope, [f, ..], [x, ..]) => format!("d(({f}),x)|x=({x})"),
		(MeasureKind::Integral, [f, ..], [a, b, ..]) => format!("nInt(({f}),x,({a}),({b}))"),
		(MeasureKind::Area, [f, g, ..], [a, b, ..]) => format!("nInt(abs(({f})-({g})),x,({a}),({b}))"),
		_ => return None,
	};
	nspire_math::parse(&text).ok()
}

/// A point to look for.
struct Job {
	kind: Interest,
	bounds: [f64; 2],
	f: Arc<CompiledFunction>,
	g: Option<Arc<CompiledFunction>>,
}

impl Job {
	/// Where the point is now; no numbers when it is gone.
	fn find(&self) -> [f64; 2] {
		let other = |x: f64| self.g.as_ref().map_or(f64::NAN, |g| g.eval(x));
		let g: Option<&dyn Fn(f64) -> f64> = if self.g.is_some() { Some(&other) } else { None };
		let [lo, hi] = self.bounds;
		let x = nspire_plot::locate(self.kind, &|x| self.f.eval(x), g, lo, hi);
		x.map_or([f64::NAN; 2], |x| [x, self.f.eval(x)])
	}
}

/// Whether two values are the same but for rounding.
fn same(a: f64, b: f64) -> bool {
	(a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1e-3)
}

impl GraphsView {
	/// Work the points and numbers out again, off the GTK thread; one whose graph no longer has it is not shown.
	pub(super) fn follow(&self, tab: &DocTab) {
		let generation = self.generation.get();
		let points: Vec<Option<Job>> = {
			let points = self.points.borrow();
			let job = |p: &PointOfInterest| {
				Some(Job {
					kind: p.kind,
					bounds: p.bounds,
					f: self.function(p.graphs.first())?,
					g: self.function(p.graphs.get(1)),
				})
			};
			points.iter().map(|(p, _)| job(p)).collect()
		};
		if points.iter().any(Option::is_some) {
			let weak = Rc::downgrade(&self.0);
			glib::spawn_future_local(async move {
				let search = move || points.iter().map(|j| Some(j.as_ref()?.find())).collect::<Vec<_>>();
				let found = gio::spawn_blocking(search).await;
				let (Some(v), Ok(found)) = (weak.upgrade().map(GraphsView), found) else {
					return;
				};
				if v.generation.get() != generation {
					return;
				}
				let (window, digits) = (v.window.get(), v.digits.get());
				for ((p, l), at) in v.points.borrow_mut().iter_mut().zip(found) {
					if let Some(at) = at.filter(|at| !(same(at[0], p.at[0]) && same(at[1], p.at[1]))) {
						p.at = at;
						l.set_text(&point_text(at, &window, digits));
					}
				}
				v.place_marks();
				v.area.queue_draw();
			});
		}
		let entries: Vec<Option<MathNode>> = {
			let (curves, measures) = (self.curves.borrow(), self.measures.borrow());
			let body = |name: &String| {
				let c = curves.iter().find(|c| c.name == *name)?;
				Some(nspire_math::to_linear(&c.body))
			};
			let entry = |m: &Measure| {
				let bodies: Vec<String> = m.graphs.iter().map(body).collect::<Option<_>>()?;
				let xs: Vec<f64> = m.points.iter().map(|p| p[0]).collect();
				entry_of(m.kind, &bodies, &xs)
			};
			measures.iter().map(|(m, _)| entry(m)).collect()
		};
		if entries.iter().all(Option::is_none) {
			return;
		}
		let mut settings = graph_settings(&tab.doc.borrow());
		settings.calculation = nspire_math::format::CalculationMode::Approximate;
		let cas = tab.cas(self.pane.problem);
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let answers = cas
				.call(move |c| {
					let answer = |e: &Option<MathNode>| c.evaluate(e.as_ref()?, &settings).ok().map(|o| o.value);
					entries.iter().map(answer).collect::<Vec<_>>()
				})
				.await;
			let (Some(v), Some(answers)) = (weak.upgrade().map(GraphsView), answers) else {
				return;
			};
			if v.generation.get() != generation {
				return;
			}
			let digits = v.digits.get();
			for ((m, l), answer) in v.measures.borrow_mut().iter_mut().zip(answers) {
				if let Some(value) = answer.and_then(|a| value_of(&a)).filter(|a| !same(*a, m.value)) {
					m.value = value;
					l.set_text(&coordinate_text(value, digits));
				}
			}
			v.place_marks();
			v.keep_measured();
		});
	}

	/// Stores the numbers of now in the newest step, which changed them. A document that only opened stays as it is.
	fn keep_measured(&self) {
		let Some(tab) = self.tab.upgrade().filter(|t| t.newest_step().is_some()) else {
			return;
		};
		let stored = match tab.doc.borrow().pane(self.pane).map(|p| p.app()) {
			Ok(Ok(App::Graphs(g))) => g.measures,
			_ => return,
		};
		let changed: Vec<(u32, f64)> = (self.measures.borrow().iter())
			.filter(|(m, _)| stored.iter().any(|s| s.id == m.id && !same(s.value, m.value)))
			.map(|(m, _)| (m.id, m.value))
			.collect();
		if !changed.is_empty() {
			let edit = GraphsEdit::SetMeasured(changed);
			tab.store_followers(vec![Edit::Graphs { pane: self.pane, edit }], self.pane);
		}
	}
}
