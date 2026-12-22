//! Points with typed coordinates on a page with graphs: Point by Coordinates, `(` in a tool that takes a point, and
//! a double click on the coordinates of a free point.

use super::*;

/// The two expressions of `(x, y)` as typed so far, with or without the last bracket; no second one before its comma.
fn parts(text: &str) -> (&str, Option<&str>) {
	let text = text.strip_prefix('(').unwrap_or(text);
	let (mut depth, mut comma, mut end) = (0u32, None, text.len());
	for (i, c) in text.char_indices() {
		match c {
			'(' | '{' | '[' => depth += 1,
			')' if depth == 0 => {
				end = i;
				break;
			}
			')' | '}' | ']' => depth = depth.saturating_sub(1),
			',' if depth == 0 && comma.is_none() => comma = Some(i),
			_ => {}
		}
	}
	match comma {
		Some(comma) => (text[..comma].trim(), Some(text[comma + 1..end].trim())),
		None => (text[..end].trim(), None),
	}
}

/// The prompt: what was typed, the caret, and a new point's own coordinates where nothing is typed yet.
fn prompt(text: &str, at: [f64; 2]) -> String {
	let (x, y) = parts(text);
	let shown = |typed: &str, v: f64, here: bool| match (typed.is_empty(), here) {
		(true, true) => format!("|{}", Geometry::coordinate(v)),
		(true, false) => Geometry::coordinate(v),
		(false, true) => format!("{typed}|"),
		(false, false) => typed.to_owned(),
	};
	format!(
		"({}, {})",
		shown(x, at[0], y.is_none()),
		shown(y.unwrap_or_default(), at[1], y.is_some())
	)
}

impl GeometryView {
	/// Whether the tool in use would take a point now, on a page where points have coordinates.
	pub(super) fn takes_coordinates(&self) -> bool {
		if !self.page.borrow().as_ref().is_some_and(|p| p.graphing) {
			return false;
		}
		let taken = self.taken.borrow();
		match self.tool.get() {
			Tool::Point | Tool::ByCoordinates | Tool::Circle | Tool::Line | Tool::Ray | Tool::Polygon => true,
			Tool::Locus => false,
			_ => self.steps(taken.first().copied()).get(taken.len()) == Some(&Takes::Point),
		}
	}

	/// Ask for coordinates, those of `point` or of a new one, from `text` on.
	pub(super) fn ask_coordinates(&self, point: Option<u32>, text: String) {
		let (x, y) = self
			.pointer
			.get()
			.unwrap_or((f64::from(self.area.width()) / 2.0, f64::from(self.area.height()) / 2.0));
		let at = point
			.and_then(|p| self.point_at(p))
			.unwrap_or_else(|| self.page_at(x, y));
		self.retyped.set(point);
		*self.typing.borrow_mut() = Some((at, text));
		self.input.grab_focus();
		self.place_marks();
	}

	/// The prompt for the coordinates that are being typed.
	pub(super) fn typed_coordinates(&self) -> Option<String> {
		let typing = self.typing.borrow();
		let (at, text) = typing.as_ref().filter(|(_, t)| t.starts_with('('))?;
		if self.tool.get() == Tool::Text {
			return None;
		}
		let at = self.page.borrow().as_ref()?.to_graph([at.x, at.y]);
		Some(prompt(text, at))
	}

	/// A key while coordinates are typed: Return goes on to y, then takes the point; Escape lets it go.
	pub(super) fn type_coordinates(&self, key: gdk::Key) {
		let mut done = None;
		{
			let mut typing = self.typing.borrow_mut();
			let Some((at, text)) = typing.as_mut() else { return };
			match key {
				gdk::Key::Return | gdk::Key::KP_Enter => match parts(text) {
					(x, Some(y)) => done = Some((*at, x.to_owned(), y.to_owned())),
					_ => text.push_str(", "),
				},
				gdk::Key::Escape => *typing = None,
				gdk::Key::BackSpace => {
					text.pop();
					if text.is_empty() {
						*typing = None;
					}
				}
				_ => text.extend(key.to_unicode().filter(|c| !c.is_control())),
			}
		}
		if let Some((at, x, y)) = done {
			let point = self.retyped.get();
			let at = self
				.page
				.borrow()
				.as_ref()
				.map_or([0.0; 2], |p| p.to_graph([at.x, at.y]));
			let edit = GeometryEdit::Coordinates { point, at, x, y };
			// Coordinates the page refuses stay for a correction.
			if point.is_some() {
				if self.transact("Coordinates", edit) {
					self.typing.borrow_mut().take();
				}
			} else if let Some(id) = self.new_point(edit) {
				self.typing.borrow_mut().take();
				self.use_point(id);
			}
		}
		if self.typing.borrow().is_none() && self.tool.get() == Tool::ByCoordinates {
			self.set_tool(Tool::Pointer);
		}
		self.place_marks();
		self.area.queue_draw();
	}

	/// The free point whose coordinates are shown under widget pixel `(x, y)`, with what was typed for them.
	fn coordinates_at(&self, x: f64, y: f64) -> Option<(u32, String)> {
		let text = self.hit_label(x, y)?;
		let page = self.page.borrow();
		let page = page.as_ref().filter(|p| p.graphing)?;
		let point = self.coordinates_of(page, self.object(page, text)?)?;
		let now = self.object(page, point)?.typed.as_ref();
		let now = now.map(|[x, y]| format!("({x}, {y}"));
		Some((point, now.unwrap_or_else(|| "(".to_owned())))
	}

	/// The free point whose coordinates `text` shows.
	pub(super) fn coordinates_of(&self, page: &Geometry, text: &FigObject) -> Option<u32> {
		let number = self.object(page, *text.parents.first()?)?;
		let point = self.object(page, *number.parents.first()?)?;
		(number.constructor == "coord_p" && matches!(point.constructor.as_str(), "pton_axes" | "ptby2num"))
			.then_some(point.id)
	}

	/// A double click on coordinates types them again; the pointer over them shows what was typed.
	pub(super) fn add_coordinates(&self, drag: &gtk::GestureDrag) {
		let click = gtk::GestureClick::new();
		click.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		click.connect_pressed(move |g, n, x, y| {
			let Some(v) = weak.upgrade().map(GeometryView) else {
				return;
			};
			if n == 2
				&& v.tool.get() == Tool::Pointer
				&& let Some((point, text)) = v.coordinates_at(x, y)
			{
				g.set_state(gtk::EventSequenceState::Claimed);
				v.ask_coordinates(Some(point), text);
			}
		});
		self.pointed.add_controller(click.clone());
		// A press that begins to drag a text can still be the first of two clicks on it.
		click.group_with(drag);
		self.pointed.set_has_tooltip(true);
		let weak = Rc::downgrade(&self.0);
		self.pointed.connect_query_tooltip(move |_, x, y, _, tip| {
			let typed = weak.upgrade().map(GeometryView).and_then(|v| {
				let (point, text) = v.coordinates_at(f64::from(x), f64::from(y))?;
				let at = v.point_at(point)?;
				let at = v.page.borrow().as_ref()?.to_graph([at.x, at.y]);
				(text.len() > 1).then(|| prompt(&text, at).replace('|', ""))
			});
			tip.set_text(typed.as_deref());
			typed.is_some()
		});
	}
}

#[cfg(test)]
#[test]
fn typed_coordinates_split_at_their_own_comma() {
	assert_eq!(parts("(3, 2"), ("3", Some("2")));
	assert_eq!(parts("(-7,-4)"), ("-7", Some("-4")));
	assert_eq!(parts("(log(8,2), (a+1)*2)"), ("log(8,2)", Some("(a+1)*2")));
	assert_eq!(parts("(log(8,2)"), ("log(8,2)", None));
	assert_eq!(parts("(, 2"), ("", Some("2")));
	let at = [5.094_12, -0.062_9];
	assert_eq!(prompt("(", at), "(|5.094, \u{2212}0.0629)");
	assert_eq!(prompt("(4", at), "(4|, \u{2212}0.0629)");
	assert_eq!(prompt("(4, ", at), "(4, |\u{2212}0.0629)");
	assert_eq!(prompt("(4, a+1", at), "(4, a+1|)");
}
