//! Selected cases, which all pages of a problem share, and Graph Trace.

use std::collections::BTreeSet;

use gtk::prelude::*;

use super::model::{self, Mark, Scene};
use super::{DataStatsView, bars};

impl DataStatsView {
	/// The selected cases of the problem, as rows from 0.
	pub fn selected_cases(&self) -> BTreeSet<usize> {
		self.tab
			.upgrade()
			.and_then(|t| t.cases.borrow().get(&self.pane.problem).cloned())
			.unwrap_or_default()
	}

	/// Selects cases on every page of the problem.
	fn set_cases(&self, cases: BTreeSet<usize>) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if self.selected_cases() == cases {
			return;
		}
		tab.cases.borrow_mut().insert(self.pane.problem, cases);
		for v in tab.datastats_views() {
			v.relayout();
		}
	}

	/// A click at `(x, y)`: its cases join the selection, and a click beside every part ends the selection (run 9).
	pub(super) fn pick_cases(&self, x: f64, y: f64) {
		let hit = model::cases_at(&self.state.borrow().scene, x, y);
		let mut cases = if hit.is_empty() {
			BTreeSet::new()
		} else {
			self.selected_cases()
		};
		self.point_at(hit.first().copied());
		cases.extend(hit);
		self.set_cases(cases);
	}

	/// Actions ▸ Select All Points.
	pub(super) fn select_all(&self) {
		let n = self.state.borrow().columns.iter().map(|c| c.items.len()).max();
		self.set_cases((0..n.unwrap_or(0)).collect());
	}

	/// Analyze ▸ Graph Trace: the trace takes the first stop and the keyboard.
	pub(super) fn start_trace(&self) {
		{
			let mut s = self.state.borrow_mut();
			s.trace = (!s.stops.0.is_empty()).then_some(s.stops.1);
		}
		self.area.grab_focus();
		self.relayout();
	}

	/// Moves the trace `step` stops along (0 ends it); false when no trace is on.
	// Whether TI wraps at the last point is not observed; the trace stops there.
	pub(super) fn trace_step(&self, step: i32) -> bool {
		{
			let mut s = self.state.borrow_mut();
			let Some(i) = s.trace else {
				return false;
			};
			let last = s.stops.0.len().saturating_sub(1);
			s.trace = (step != 0).then(|| i.saturating_add_signed(step as isize).min(last));
		}
		self.relayout();
		true
	}

	/// The label of the trace, none without one.
	pub fn trace_label(&self) -> Option<String> {
		let s = self.state.borrow();
		Some(s.stops.0.get(s.trace?)?.label.clone())
	}
}

/// Makes the outline of a mark the path; `share` takes the foot of a bar and the end of a slice. The mark's colour.
fn outline(cr: &gtk::cairo::Context, s: &Scene, mark: Mark, share: f64) -> Option<u32> {
	cr.new_path();
	match mark {
		Mark::Dot(i) => {
			let &(x, y, rgb) = s.dots.get(i)?;
			bars::shape(cr, s.shapes.get(i).copied().unwrap_or(0), (x, y, s.radius));
			Some(rgb)
		}
		Mark::Spot(i) => {
			let &(x, y, rgb) = s.spots.get(i)?;
			bars::shape(cr, 0, (x, y, 2.0 * s.radius));
			Some(rgb)
		}
		Mark::Bar(i) => {
			let &(x, y, w, h, rgb) = s.rects.get(i)?;
			let part = (h * share).round();
			cr.rectangle(x.round() + 0.5, (y + h).round() - part + 0.5, w.round(), part);
			Some(rgb)
		}
		Mark::Slice(i) => {
			let &(cx, cy, r, a0, a1, rgb) = s.wedges.get(i)?;
			cr.move_to(cx, cy);
			cr.arc(cx, cy, r, a1 - (a1 - a0) * share, a1);
			cr.close_path();
			Some(rgb)
		}
		Mark::Cross(x, y, _) => {
			let r = 6.0;
			for (dx, dy) in [(r, r), (r, -r)] {
				cr.move_to(x - dx, y - dy);
				cr.line_to(x + dx, y + dy);
			}
			None
		}
	}
}

/// Draws the selected parts light with a thick outline, and the trace's mark with a thick outline only.
pub(super) fn draw(cr: &gtk::cairo::Context, s: &Scene, trace: Option<Mark>, ink: &dyn Fn(f32)) {
	cr.set_line_width(3.0);
	for &(mark, share) in &s.lit {
		if let Some(rgb) = outline(cr, s, mark, share) {
			let light = |shift: u32| 0.8 + 0.2 * f64::from((rgb >> shift) & 0xFF) / 255.0;
			cr.set_source_rgb(light(16), light(8), light(0));
			let _ = cr.fill_preserve();
		}
		ink(1.0);
		let _ = cr.stroke();
	}
	if let Some(mark) = trace {
		if matches!(mark, Mark::Cross(_, _, true)) {
			cr.set_line_width(1.0);
		}
		outline(cr, s, mark, 1.0);
		ink(1.0);
		let _ = cr.stroke();
	}
	cr.set_line_width(1.0);
}
