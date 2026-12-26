//! Window / Zoom of a Data & Statistics page.

use gtk::prelude::*;
use nspire_doc::apps::{DataStats, DataStatsEdit, PlotKind};

use super::dialog::{Field, ask};
use super::{DataStatsView, model};
use crate::ui::graphs::field_number;

impl DataStatsView {
	/// The window of the page's plot, for the axes with numbers: `None` for an axis of categories or without a scale.
	pub(super) fn window(&self) -> [Option<[f64; 2]>; 2] {
		let s = self.state.borrow();
		let spec = s.page.as_ref().and_then(|p| model::page_spec(&s.columns, p));
		let (Some(spec), Some(page)) = (spec, s.page.as_ref()) else {
			return [None, None];
		};
		// The page's own range where the plot has one.
		[(spec.x_range, true), (spec.y_range, false)]
			.map(|(auto, horizontal)| auto.map(|a| page.range(horizontal).unwrap_or(a)))
	}

	/// Window / Zoom ▸ Window Settings..., Zoom - Data, Zoom - In or Zoom - Out.
	pub(super) fn zoom(&self, command: &str) {
		match command {
			"window-settings" => self.window_settings(),
			"zoom-data" => {
				let s = self.state.borrow();
				let edit = s.page.as_ref().and_then(|p| model::zoom_data(&s.columns, p));
				drop(s);
				if let Some(edit) = edit {
					self.step("Zoom - Data", vec![edit]);
				}
			}
			_ if self.window().iter().any(Option::is_some) => {
				self.set_zoom(Some(command == "zoom-in"));
				self.area.grab_focus();
			}
			_ => {}
		}
	}

	/// Starts Zoom - In (true) or Zoom - Out, which the next clicks and boxes on the page do, or ends it. Whether that
	/// changed anything.
	pub(super) fn set_zoom(&self, zoom: Option<bool>) -> bool {
		let mut s = self.state.borrow_mut();
		let changed = s.zoom != zoom;
		s.zoom = zoom;
		s.rubber = None;
		drop(s);
		self.root
			.set_cursor_from_name(zoom.map(|closer| if closer { "zoom-in" } else { "zoom-out" }));
		changed
	}

	/// The zoom of a click at `from`, or of a box dragged to `to`.
	pub(super) fn zoom_at(&self, from: (f64, f64), to: (f64, f64)) {
		let s = self.state.borrow();
		let (Some(closer), Some(kind)) = (s.zoom, s.page.as_ref().and_then(DataStats::kind)) else {
			return;
		};
		// A press that slips by a pixel or two is a click.
		let to = if (from.0 - to.0).hypot(from.1 - to.1) < 4.0 {
			from
		} else {
			to
		};
		let lying = s.page.as_ref().is_some_and(DataStats::lying);
		let window = model::zoomed(&s.scene, (kind, lying), from, to, closer);
		drop(s);
		if window.iter().any(Option::is_some) {
			let label = if closer { "Zoom - In" } else { "Zoom - Out" };
			self.step(label, vec![DataStatsEdit::Window(window)]);
		} else {
			self.relayout();
		}
	}

	/// TI's dialog: the ends of each axis that has a scale. An axis of counts starts at 0 and has no lower end.
	fn window_settings(&self) {
		let Some(parent) = self.dialog_parent() else {
			return;
		};
		let window = self.window();
		let (kind, lying) = {
			let s = self.state.borrow();
			let page = s.page.as_ref();
			(page.and_then(DataStats::kind), page.is_some_and(DataStats::lying))
		};
		let counts = matches!(kind, Some(PlotKind::Histogram | PlotKind::BarChart));
		let counted = [lying, counts && !lying];
		let mut rows = Vec::new();
		let labels = [["XMin:", "XMax:"], ["YMin:", "YMax:"]];
		for ((range, labels), counted) in window.iter().zip(labels).zip(counted) {
			let ends = labels.into_iter().zip(range.iter().flatten());
			rows.extend(
				ends.skip(usize::from(counted))
					.map(|(l, v)| Field::Text(l, field_number(*v))),
			);
		}
		if rows.is_empty() {
			return;
		}
		let view = self.clone();
		ask(&parent, "Window Settings", rows, move |values| {
			let wrong = "Error: Invalid value(s).  Minimums must be smaller than maximums";
			let numbers: Option<Vec<f64>> = values
				.iter()
				.map(|v| model::number(v).filter(|v| v.is_finite()))
				.collect();
			let mut ends = numbers.ok_or(wrong)?.into_iter();
			let mut read = |counted: bool| Some([if counted { 0.0 } else { ends.next()? }, ends.next()?]);
			let [x, y] = window;
			let x = x.and_then(|_| read(counted[0]));
			let y = y.and_then(|_| read(counted[1]));
			let window = [x, y];
			if window.iter().flatten().any(|[lo, hi]| lo >= hi) {
				return Err(wrong.into());
			}
			view.step("Window Settings", vec![DataStatsEdit::Window(window)]);
			Ok(())
		});
	}
}
