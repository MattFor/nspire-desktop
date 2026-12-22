//! The menu of a right click or the Menu key: on an object what can be done with it, elsewhere the page's own tools.

use super::*;
use crate::model::geometrymenu::{self, NUMBER_CONTEXT, OBJECT_CONTEXT, PAGE_CONTEXT, TEXT_CONTEXT};
use crate::ui::graphmenu;

/// Whether TI's menu offers `command` for object `o` of `page`.
fn offered(command: &str, o: &FigObject, page: &Geometry) -> bool {
	let class = o.class.as_str();
	match command {
		"label" => o.takes_label(),
		"attributes" => {
			class == "point" || Takes::Lined.fits(class) || o.parents.first().is_some_and(|&n| page.takes_digits(n))
		}
		"redefine" => nspire_doc::apps::POINTS.contains(&o.constructor.as_str()),
		"coordinates" => (page.graphing || page.analytic) && class != "segment" && Takes::Equation.fits(class),
		// Two points have a length between them, one has none.
		"length" => class != "point" && Takes::Length.fits(class),
		"area" => Takes::Closed.fits(class),
		"geometry-trace" => class == "point" || Takes::Lined.fits(class),
		"calculate" => page.variables(o.id).is_some(),
		"store-var" => o.parents.first().is_some_and(|&n| page.storable(n)),
		"unlink" => o.parents.first().is_some_and(|&n| page.stored_to(n).is_some()),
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
		let mut items = if let Some(id) = id {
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
		let Some(page) = page.as_ref() else { return false };
		let object = id.and_then(|id| self.object(page, id));
		if id.is_some() && object.is_none() {
			return false;
		}
		if let Some(o) = object.filter(|o| matches!(o.class.as_str(), "text" | "label")) {
			let number = |id: &u32| self.object(page, *id).is_some_and(|n| n.class == "number");
			items = if o.parents.first().is_some_and(number) {
				NUMBER_CONTEXT
			} else {
				TEXT_CONTEXT
			};
		}
		let mut items = items.to_vec();
		if object.map_or(page.pinned, |o| o.pinned) {
			geometrymenu::unpin(&mut items);
		}
		let action = |command: &str| {
			let on = match (object, command.strip_prefix("picked-")) {
				(Some(o), Some(command)) => offered(command, o, page),
				// Without graphs the window has nothing to show.
				_ if command.starts_with("zoom-") || command == "window-settings" => self.graphs().is_some(),
				_ => command != "erase-trace" || self.has_trace(),
			};
			if on {
				geometrymenu::action(command)
			} else {
				"unavailable".into()
			}
		};
		self.menu_at.set(self.page_at(x, y));
		let menu = graphmenu::context(&items, &self.tools(), &action);
		crate::ui::popup_menu(&self.pointed, &menu, x, y);
		true
	}

	/// Whether Erase Geometry Trace has something to take away.
	pub fn has_trace(&self) -> bool {
		!self.traced.borrow().is_empty() || !self.trail.borrow().is_empty()
	}

	/// Variables ▸ Store Var of number `id`: asks for the variable, now `name`; with `unlink` it has none from now on.
	fn store_number(&self, id: u32, name: String, unlink: bool) {
		if unlink {
			let name = String::new();
			self.apply("Unlink", GeometryEdit::Store { id, name });
			return;
		}
		let Some(w) = self.tab.upgrade().and_then(|t| t.window()) else {
			return;
		};
		let v = self.clone();
		glib::spawn_future_local(async move {
			let asked = crate::ui::scripteditor::prompt(w.win.upcast_ref(), "Store Var", "Variable name", &name).await;
			if let Some(name) = asked.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()) {
				v.apply("Store Var", GeometryEdit::Store { id, name });
			}
		});
	}

	/// What the menu of the object selected last does with it: `command` without its `picked-`. A tool starts with the
	/// object taken.
	pub(super) fn picked_menu(&self, command: &str) {
		let Some(id) = self.selected() else { return };
		match command {
			"attributes" => self.ask_attributes(id),
			"conditions" => self.ask_conditions(id),
			"store-var" | "unlink" => {
				let page = self.page.borrow();
				let number = page.as_ref().and_then(|p| {
					let n = *self.object(p, id)?.parents.first()?;
					Some((n, p.stored_to(n).unwrap_or_default().to_owned()))
				});
				drop(page);
				if let Some((number, name)) = number {
					self.store_number(number, name, command == "unlink");
				}
			}
			"delete" => self.delete_selected(),
			"hide" => {
				self.apply("Hide/Show", GeometryEdit::Show { id, shown: false });
			}
			"pin" => {
				let page = self.page.borrow();
				let on = page
					.as_ref()
					.and_then(|p| self.object(p, id))
					.is_some_and(|o| !o.pinned);
				drop(page);
				let label = if on { "Pin" } else { "Unpin" };
				self.apply(label, GeometryEdit::Pin { id: Some(id), on });
			}
			"length" | "area" => {
				let kind = if command == "area" {
					Measurement::Area
				} else {
					Measurement::Length
				};
				// TI puts the text at once, below and right of the pointer.
				let at = self.menu_at.get() + Pt::new(0.56, -0.06);
				self.apply(
					kind.title(),
					GeometryEdit::Measure {
						kind,
						of: vec![id],
						at: Some([at.x, at.y]),
					},
				);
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
					Tool::Redefine | Tool::Calculate => self.taken.borrow_mut().push(id),
					Tool::Trace => self.traced.borrow_mut().push(id),
					_ => self.take(id),
				}
				self.place_hint();
				self.area.queue_draw();
			}
		}
	}
}
