//! Object selection guides: the object under the pointer draws thick with its name beside the pointer. Where several
//! lie there, Tab goes on to the next.

use super::*;

thread_local! {
	/// View ▸ Hide Object Selection Guides: no words beside the pointer, for every page until the app ends.
	static HIDDEN: Cell<bool> = const { Cell::new(false) };
}

/// Whether View ▸ Hide Object Selection Guides was chosen.
pub fn hidden() -> bool {
	HIDDEN.get()
}

/// TI's word for an object.
fn kind(o: &FigObject) -> &str {
	match (o.class.as_str(), o.constructor.as_str()) {
		("point", "obj_seq" | "point_ll") => "intersection point",
		("polygon", "rect_pp") => "rectangle",
		("circle_arc", _) => "circle arc",
		("polyline", _) => "locus",
		("geogenericconic", _) => "conic",
		(class, _) => class.trim_start_matches("geo"),
	}
}

impl GeometryView {
	/// The one of `found`, the nearest first, that Tab has gone on to.
	pub(super) fn turned(&self, found: &[u32]) -> Option<u32> {
		found.get(self.turn.get() % found.len().max(1)).copied()
	}

	/// What a click at widget pixel `(x, y)` would take, the nearest first, and whether it would put a new point on it.
	fn takeable(&self, x: f64, y: f64) -> (Vec<u32>, bool) {
		let tool = self.tool.get();
		let taken = self.taken.borrow();
		let want = match tool {
			Tool::Text | Tool::ByCoordinates | Tool::MathDraw | Tool::Region | Tool::Image | Tool::Calculate => {
				return (Vec::new(), false);
			}
			Tool::Pointer | Tool::HideShow | Tool::Conditions | Tool::Trace => return (self.hits(x, y, false), false),
			Tool::Attributes => Takes::Lined,
			Tool::Transfer if taken.last().and_then(|&t| self.class(t)).as_deref() == Some("circle") => Takes::Point,
			Tool::Transfer if !taken.is_empty() || self.typing.borrow().is_some() => Takes::Transfer,
			Tool::Redefine | Tool::Point | Tool::Circle | Tool::Line | Tool::Ray => Takes::Point,
			_ => match self.wanted(x, y) {
				Some(want) => want,
				None if tool == Tool::Polygon => Takes::Point,
				None => return (Vec::new(), false),
			},
		};
		let mut found = self.hits_fitting(x, y, want);
		if found.is_empty() && matches!(want, Takes::Segment | Takes::Straight | Takes::Direction) {
			found.extend(self.side_at(x, y).map(|(of, _)| of));
		}
		// A step that takes a point makes one on a path; so does Point On.
		let makes = want == Takes::Point && found.is_empty() && tool != Tool::Locus && tool.transform().is_none();
		if makes {
			return (self.hits_fitting(x, y, Takes::Path), true);
		}
		(found, tool == Tool::PointOn)
	}

	/// The words beside the pointer, and whether Tab has another object there.
	fn guide_text(&self, x: f64, y: f64) -> Option<(u32, String, bool)> {
		let (found, new_point) = self.takeable(x, y);
		let id = self.turned(&found)?;
		let page = self.page.borrow();
		let page = page.as_ref()?;
		let o = self.object(page, id)?;
		let name = match o.class.as_str() {
			// A graph goes by the name of its function.
			"graph" => o.parents.get(1).and_then(|&e| self.object(page, e)?.name.clone()),
			"axis" => Some(if o.constructor == "yaxis" { "y" } else { "x" }.to_owned()),
			_ => o.name.clone(),
		};
		let kind = if new_point { "point on" } else { kind(o) };
		let text = name.filter(|_| !new_point).map_or_else(
			|| kind.to_owned(),
			|n| format!("{kind} <i>{}</i>", glib::markup_escape_text(&n)),
		);
		Some((id, text, found.len() > 1))
	}

	/// Shows the guide for the pointer where it is now.
	pub(super) fn place_guide(&self) {
		let at = self.pointer.get().filter(|_| self.drag.borrow().is_none());
		let found = at.and_then(|(x, y)| Some(((x, y), self.guide_text(x, y)?)));
		let under = found.as_ref().map(|(_, (id, ..))| *id);
		if self.under.replace(under) != under {
			self.area.queue_draw();
		}
		// Without the guides the object still draws thick, as in TI.
		let Some(((x, y), (_, text, more))) = found.filter(|_| !hidden()) else {
			self.guide.set_visible(false);
			return;
		};
		let tab = if more { "  <small>tab</small>" } else { "" };
		let markup = text + tab;
		if self.guide.label() != markup {
			self.guide.set_markup(&markup);
		}
		self.guide.set_visible(true);
		// Above and right of the pointer, inside the page.
		let (_, size) = self.guide.preferred_size();
		let (w, h) = (f64::from(size.width()), f64::from(size.height()));
		let left = (x + 16.0).min(f64::from(self.area.width()) - w).max(0.0);
		let top = if y - 12.0 - h < 0.0 { y + 20.0 } else { y - 12.0 - h };
		self.marks.move_(&self.guide, left, top);
	}

	/// A drag began: the words would stay there, as no motion comes here while the button is down.
	pub(in crate::ui) fn hide_guide(&self) {
		self.guide.set_visible(false);
	}

	/// Tab goes on to the next object under the pointer; false where there is no other.
	pub(super) fn turn_guide(&self) -> bool {
		let more = self
			.pointer
			.get()
			.is_some_and(|(x, y)| !hidden() && self.takeable(x, y).0.len() > 1);
		if more {
			self.turn.set(self.turn.get() + 1);
			self.place_guide();
		}
		more
	}

	/// View ▸ Hide or Show Object Selection Guides.
	pub(super) fn toggle_guides(&self) {
		HIDDEN.set(!hidden());
		self.turn.set(0);
		self.place_guide();
		// The menu names what it does next.
		if let Some(tab) = self.tab.upgrade()
			&& let Some(w) = tab.window()
		{
			w.document_edited(&tab, false);
		}
	}

	/// For tests: the words beside the pointer.
	pub fn guide_shown(&self) -> Option<String> {
		self.guide.is_visible().then(|| self.guide.text().to_string())
	}
}
