//! The menu of a right click or the Menu key: on an object what can be done with it, elsewhere the page's own tools.

use super::*;
use gtk::gio;

/// What an item of an object's menu does with the object.
type Does = fn(&GeometryView, u32);

impl GeometryView {
	/// Opens the menu on a right click, and gives its items their actions.
	pub(super) fn add_context_menu(&self) {
		let group = gio::SimpleActionGroup::new();
		let does: [(&str, Does); 5] = [
			("attributes", GeometryView::ask_attributes),
			("hide", |v, id| {
				v.apply("Hide/Show", GeometryEdit::Show { id, shown: false });
			}),
			("conditions", GeometryView::ask_conditions),
			("redefine", |v, id| {
				v.set_tool(Tool::Redefine);
				v.taken.borrow_mut().push(id);
			}),
			("delete", |v, _| v.delete_selected()),
		];
		for (name, run) in does {
			let action = gio::SimpleAction::new(name, None);
			let weak = Rc::downgrade(&self.0);
			action.connect_activate(move |_, _| {
				let v = weak.upgrade().map(GeometryView);
				let id = v.as_ref().and_then(|v| v.selected.borrow().last().copied());
				if let (Some(v), Some(id)) = (v, id) {
					run(&v, id);
				}
			});
			group.add_action(&action);
		}
		self.pointed.insert_action_group("figure", Some(&group));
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
		let menu = gio::Menu::new();
		if let Some(id) = id {
			self.set_tool(Tool::Pointer);
			let held = self.selected.borrow().contains(&id);
			if !held {
				*self.selected.borrow_mut() = vec![id];
			} else {
				// The menu is about the object under the pointer; Delete takes the others too.
				let mut selected = self.selected.borrow_mut();
				selected.retain(|&s| s != id);
				selected.push(id);
			}
			self.area.queue_draw();
			let page = self.page.borrow();
			let Some(o) = page.as_ref().and_then(|p| self.object(p, id)) else {
				return false;
			};
			if Takes::Lined.fits(&o.class) {
				menu.append(Some("Attributes"), Some("figure.attributes"));
			}
			menu.append(Some("Hide"), Some("figure.hide"));
			menu.append(Some("Set Conditions"), Some("figure.conditions"));
			if nspire_doc::apps::POINTS.contains(&o.constructor.as_str()) {
				menu.append(Some("Redefine"), Some("figure.redefine"));
			}
			menu.append(Some("Delete"), Some("figure.delete"));
		} else if self.host.is_some() || self.graphs().is_some() {
			return false;
		} else {
			for (label, command) in [
				("Hide/Show", "hide-show"),
				("Select Region", "select-region"),
				("Text", "text"),
				("Delete all", "delete-all"),
				("Erase Geometry Trace", "erase-trace"),
			] {
				menu.append(Some(label), Some(&format!("win.geometry-menu::{command}")));
			}
		}
		crate::ui::popup_menu(&self.pointed, &menu, x, y);
		true
	}
}
