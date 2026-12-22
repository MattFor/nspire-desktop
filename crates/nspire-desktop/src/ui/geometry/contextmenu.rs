//! The menu of a right click or the Menu key: on an object what can be done with it, elsewhere the page's own tools.

use super::*;
use crate::model::geometrymenu::{OBJECT_CONTEXT, PAGE_CONTEXT};
use crate::ui::graphmenu;

/// Whether TI's menu offers `command` for object `o`.
fn offered(command: &str, o: &FigObject) -> bool {
	let class = o.class.as_str();
	match command {
		"label" | "angle" | "directed-angle" => class == "point",
		"attributes" => Takes::Lined.fits(class),
		"redefine" => nspire_doc::apps::POINTS.contains(&o.constructor.as_str()),
		"coordinates" => class != "segment" && Takes::Equation.fits(class),
		"length" => Takes::Length.fits(class),
		"area" => Takes::Closed.fits(class),
		"slope" => Takes::Straight.fits(class),
		"geometry-trace" => class == "point" || Takes::Lined.fits(class),
		_ => true,
	}
}

impl GeometryView {
	/// Opens the menu on a right click.
	pub(super) fn add_context_menu(&self) {
		let click = gtk::GestureClick::builder()
			.button(gdk::BUTTON_SECONDARY)
			.propagation_phase(gtk::PropagationPhase::Capture)
			.build();
		let weak = Rc::downgrade(&self.0);
		click.connect_pressed(move |g, _, x, y| {
			let Some(v) = weak.upgrade().map(GeometryView) else {
				return;
			};
			if v.context_menu(v.text_at(x, y).or_else(|| v.hit(x, y, false)), (x, y)) {
				g.set_state(gtk::EventSequenceState::Claimed);
			}
		});
		self.pointed.add_controller(click);
	}

	/// The menu key: on the object selected last, or else where the pointer is.
	pub(super) fn context_key(&self) -> bool {
		let selected = self.selected.borrow().last().copied();
		if let Some((id, at)) = selected.and_then(|id| Some((id, self.handle(id)?))) {
			return self.context_menu(Some(id), at);
		}
		let middle = (f64::from(self.area.width()) / 2.0, f64::from(self.area.height()) / 2.0);
		let (x, y) = self.pointer.get().unwrap_or(middle);
		self.context_menu(self.text_at(x, y).or_else(|| self.hit(x, y, false)), (x, y))
	}

	/// A place on object `id`, in widget pixels.
	fn handle(&self, id: u32) -> Option<(f64, f64)> {
		let shapes = self.figure.borrow().shapes();
		let near = self.page_at(f64::from(self.area.width()) / 2.0, f64::from(self.area.height()) / 2.0);
		let (_, at) = shapes[self.fig_id(id)?].as_ref()?.project(near)?;
		Some(self.px_of(at))
	}

	/// Opens the menu of object `id`, or the page's, at widget pixel `(x, y)`; false when it belongs to the page under
	/// this view.
	fn context_menu(&self, id: Option<u32>, (x, y): (f64, f64)) -> bool {
		self.input.grab_focus();
		let items = if let Some(id) = id {
			self.set_tool(Tool::Pointer);
			let mut selected = self.selected.borrow_mut();
			// The menu is about the object under the pointer; Delete takes the other selected ones too.
			if !selected.contains(&id) {
				selected.clear();
			}
			selected.retain(|&s| s != id);
			selected.push(id);
			drop(selected);
			self.selection_changed();
			OBJECT_CONTEXT
		} else if self.host.is_some() || self.graphs().is_some() {
			return false;
		} else {
			PAGE_CONTEXT
		};
		let page = self.page.borrow();
		let object = id.zip(page.as_ref()).and_then(|(id, p)| self.object(p, id));
		if id.is_some() && object.is_none() {
			return false;
		}
		let action = |command: &str| {
			let on = match object {
				Some(o) => offered(command.trim_start_matches("picked-"), o),
				None => command != "erase-trace" || self.has_trace(),
			};
			if on { "geometry-menu" } else { "unavailable" }.to_owned()
		};
		let menu = graphmenu::context(items, &self.tools(), &action);
		crate::ui::popup_menu(&self.pointed, &menu, x, y);
		true
	}

	/// Whether Erase Geometry Trace has something to take away.
	pub fn has_trace(&self) -> bool {
		!self.traced.borrow().is_empty() || !self.trail.borrow().is_empty()
	}

	/// What the menu of the object selected last does with it: `command` without its `picked-`. A tool starts with the
	/// object taken.
	pub(super) fn picked_menu(&self, command: &str) {
		let Some(id) = self.selected() else { return };
		match command {
			"attributes" => self.ask_attributes(id),
			"conditions" => self.ask_conditions(id),
			"delete" => self.delete_selected(),
			"hide" => {
				self.apply("Hide/Show", GeometryEdit::Show { id, shown: false });
			}
			"label" => {
				self.commit_name();
				let page = self.page.borrow();
				let name = page.as_ref().and_then(|p| self.object(p, id)?.name.clone());
				drop(page);
				self.placed.set(Some(id));
				*self.naming.borrow_mut() = Some((id, name.unwrap_or_default()));
				self.place_marks();
			}
			_ => {
				self.menu(command);
				match self.tool.get() {
					Tool::Redefine => self.taken.borrow_mut().push(id),
					Tool::Trace => self.traced.borrow_mut().push(id),
					_ => self.take(id),
				}
				self.area.queue_draw();
			}
		}
	}
}
