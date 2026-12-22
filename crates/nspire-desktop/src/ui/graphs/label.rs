//! A drag with the pointer on a graph's label moves it.

use gtk::prelude::*;
use nspire_doc::Edit;
use nspire_doc::apps::GraphsEdit;
use nspire_plot::Viewport;

use super::{GraphsView, MathView, Tool};

/// A graph's label on the page: the graph, the label, and its top left corner, which may lie outside the page.
#[derive(Clone)]
pub(super) struct Spot {
	graph: String,
	label: MathView,
	at: (f64, f64),
}

impl GraphsView {
	/// Puts the label of graph `name` at `at`, moved inside the page.
	pub(super) fn put_label(&self, name: &str, label: &MathView, at: (f64, f64), vp: &Viewport) {
		let (x, y) = inside(label, at, vp);
		self.marks.move_(label, x, y);
		self.label_spots.borrow_mut().push(Spot {
			graph: name.to_owned(),
			label: label.clone(),
			at,
		});
	}

	/// The button went down at `at`: on a label, the drag is the label's.
	pub(super) fn label_down(&self, at: (f64, f64)) {
		let editable = self.tool.get() == Tool::Pointer && self.tab.upgrade().is_some_and(|t| !t.is_read_only());
		let hit = |s: &&Spot| {
			let (x, y) = self.marks.child_position(&s.label);
			s.label.is_visible()
				&& (x..=x + f64::from(s.label.width())).contains(&at.0)
				&& (y..=y + f64::from(s.label.height())).contains(&at.1)
		};
		let spots = self.label_spots.borrow();
		let found = spots.iter().rev().find(hit).filter(|_| editable);
		*self.label_drag.borrow_mut() = found.map(|s| (s.clone(), self.marks.child_position(&s.label)));
	}

	/// Whether the drag is a label's, which then follows the pointer.
	pub(super) fn label_follows(&self, dx: f64, dy: f64) -> bool {
		let drag = self.label_drag.borrow();
		if let Some((s, (x, y))) = drag.as_ref() {
			let (x, y) = inside(&s.label, (x + dx, y + dy), &self.viewport());
			self.marks.move_(&s.label, x, y);
		}
		drag.is_some()
	}

	/// The button went up: a moved label stays there, in one undo step.
	pub(super) fn label_up(&self, dx: f64, dy: f64) -> bool {
		let Some((s, (x, y))) = self.label_drag.take() else {
			return false;
		};
		let vp = self.viewport();
		let (x, y) = inside(&s.label, (x + dx, y + dy), &vp);
		let unit = vp.width / self.surface.get().map_or(32.0, |s| s[2]);
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::MoveLabel {
				name: s.graph,
				by: [(x - s.at.0) / unit, (s.at.1 - y) / unit],
			},
		};
		if self.tab.upgrade().is_some_and(|t| t.apply_from(edit, Some(self.pane))) {
			self.reload();
		}
		true
	}

	/// For tests: where the label of graph `name` is, in graph units.
	pub fn label_place(&self, name: &str) -> Option<[f64; 2]> {
		let spots = self.label_spots.borrow();
		let s = spots.iter().find(|s| s.graph == name && s.label.is_visible())?;
		let (x, y) = self.marks.child_position(&s.label);
		let at = self.viewport().from_px(x, y);
		Some([at.0, at.1])
	}
}

/// `at`, moved so that `label` lies inside the page.
fn inside(label: &MathView, at: (f64, f64), vp: &Viewport) -> (f64, f64) {
	let size = |o| f64::from(label.measure(o, -1).1);
	let (lw, lh) = (size(gtk::Orientation::Horizontal), size(gtk::Orientation::Vertical));
	(
		at.0.clamp(0.0, (vp.width - lw).max(0.0)),
		at.1.clamp(0.0, (vp.height - lh).max(0.0)),
	)
}
