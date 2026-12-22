//! Analyze ▸ Shade Under Function: two clicks set the edges of the region.

use gtk::prelude::*;
use nspire_doc::apps::{DataStatsEdit, ShadeTarget};

use super::{DataStatsView, model};

impl DataStatsView {
	/// The curve Shade Under Function would take now.
	pub(super) fn shade_target(&self) -> Option<ShadeTarget> {
		let s = self.state.borrow();
		model::shade_target(s.selected.as_ref(), &s.fits, &s.overlays, s.scene.normal.is_some())
	}

	/// Starts the region: a dotted line follows the pointer.
	pub(super) fn start_shade(&self) {
		let Some(target) = self.shade_target() else {
			return;
		};
		self.set_zoom(None);
		self.state.borrow_mut().shading = Some(model::Shading {
			target,
			first: None,
			at: None,
			held: None,
		});
		self.root.set_cursor_from_name(Some("crosshair"));
		self.area.grab_focus();
		self.relayout();
	}

	/// Ends the region under way without shading. Whether there was one.
	pub(super) fn end_shade(&self) -> bool {
		let was = self.state.borrow_mut().shading.take().is_some();
		if was {
			self.root.set_cursor_from_name(None);
			self.relayout();
		}
		was
	}

	/// The value under the pointer, to a pixel.
	fn value_at(&self, x: f64) -> Option<f64> {
		let [lo, hi, _, _, left, right, _] = self.state.borrow().scene.frame?;
		let per_pixel = (hi - lo) / (right - left);
		let v = lo + (x.clamp(left, right) - left) * per_pixel;
		model::dragged_value(v, per_pixel)
			.parse()
			.ok()
			.filter(|v: &f64| v.is_finite())
	}

	/// The dotted line goes to the pointer.
	pub(super) fn move_shade(&self, x: f64) {
		if self.state.borrow().shading.is_none() {
			return;
		}
		let at = self.value_at(x);
		if let Some(d) = self.state.borrow_mut().shading.as_mut() {
			d.at = at;
		}
		self.relayout();
	}

	/// A press while a region is under way (true): the first sets an edge, the second shades.
	pub(super) fn press_shade(&self, x: f64, y: f64) -> bool {
		if self.state.borrow().shading.is_none() {
			return false;
		}
		let endless = self
			.state
			.borrow()
			.scene
			.endless
			.filter(|(_, [left, top, w, h])| (*left..=left + w).contains(&x) && (*top..=top + h).contains(&y));
		let Some(at) = endless.map(|e| e.0).or_else(|| self.value_at(x)) else {
			return true;
		};
		let done = {
			let mut s = self.state.borrow_mut();
			let Some(d) = s.shading.as_mut() else {
				return true;
			};
			d.at = Some(at);
			match d.first {
				Some(first) if first != at => Some((d.target.clone(), [first.min(at), first.max(at)])),
				_ => {
					d.first = Some(at);
					None
				}
			}
		};
		if let Some((target, edges)) = done {
			self.end_shade();
			let region = model::Selected::Region(target.clone());
			if self.step("Shade Under Function", vec![DataStatsEdit::Shade(target, Some(edges))]) {
				self.select(Some(region));
			}
		} else {
			self.relayout();
		}
		true
	}

	/// The region at a place of the page, and which of its edges is near.
	pub(super) fn region_at(&self, x: f64, y: f64) -> Option<(ShadeTarget, Option<usize>)> {
		const REACH: f64 = 4.0;
		let s = self.state.borrow();
		s.scene
			.shaded
			.iter()
			.enumerate()
			.rev()
			.find_map(|(i, (target, edges))| {
				let edge = edges.iter().position(|e| (e - x).abs() <= REACH);
				let area = s.scene.areas.get(i)?;
				let nudged = x.clamp(edges[0] + 0.5, (edges[1] - 0.5).max(edges[0] + 0.5));
				(model::inside(area, x, y) || edge.is_some() && model::inside(area, nudged, y))
					.then(|| (target.clone(), edge))
			})
	}

	/// A press in a region selects it (true), and one at its edge takes the edge.
	pub(super) fn press_region(&self, x: f64, y: f64) -> bool {
		let hit = self.region_at(x, y).map(|(target, edge)| {
			let s = self.state.borrow();
			let plot = s.page.as_ref().and_then(|p| p.plots.first());
			let edges = plot
				.and_then(|p| p.shades.iter().find(|(t, _)| *t == target))
				.map(|r| r.1);
			(target, edge.zip(edges))
		});
		let Some((target, edge)) = hit else {
			return false;
		};
		self.select(Some(model::Selected::Region(target.clone())));
		if let Some((i, edges)) = edge {
			self.state.borrow_mut().shading = Some(model::Shading {
				target,
				first: Some(edges[1 - i]),
				at: Some(edges[i]),
				held: Some(edges[i]),
			});
			self.relayout();
		}
		true
	}

	/// The pointer lets an edge go: the region takes it as one undo step.
	pub(super) fn drop_edge(&self) -> bool {
		let held = self.state.borrow().shading.clone().filter(|d| d.held.is_some());
		let Some(d) = held else {
			return false;
		};
		self.end_shade();
		if let (Some(a), Some(b)) = (d.first, d.at)
			&& d.at != d.held
			&& a != b
		{
			let edges = Some([a.min(b), a.max(b)]);
			self.step("Move Edge", vec![DataStatsEdit::Shade(d.target, edges)]);
		}
		true
	}

	/// For tests: the middle of the box that takes the region to the end of the numbers.
	pub fn endless_box(&self) -> Option<(f64, f64)> {
		let (_, [x, y, w, h]) = self.state.borrow().scene.endless?;
		Some((x + w / 2.0, y + h / 2.0))
	}

	/// For tests: whether a curve to shade under is drawn.
	pub fn shade_ready(&self) -> bool {
		self.shade_target().is_some()
	}
}
