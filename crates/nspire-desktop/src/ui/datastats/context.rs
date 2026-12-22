//! The menu of a right click, the Menu key and Shift+F10 on a Data & Statistics page.

use super::*;
use crate::model::datastatsmenu;

impl DataStatsView {
	pub(super) fn add_context_menu(&self) {
		let click = gtk::GestureClick::builder().button(3).build();
		let weak = Rc::downgrade(&self.0);
		click.connect_pressed(move |_, _, x, y| {
			if let Some(v) = weak.upgrade().map(DataStatsView) {
				v.area.grab_focus();
				let axis = v.axis_at(x, y);
				let object = v.object_at(x, y).filter(|_| axis.is_none());
				if object.is_some() || v.state.borrow().selected.is_some() {
					v.select(object);
				}
				v.context_menu(axis, x, y);
			}
		});
		self.marks.add_controller(click);
		let keys = gtk::EventControllerKey::new();
		let weak = Rc::downgrade(&self.0);
		keys.connect_key_pressed(move |_, key, _, mods| {
			let menu = key == gdk::Key::Menu || key == gdk::Key::F10 && mods.contains(gdk::ModifierType::SHIFT_MASK);
			let Some(v) = weak.upgrade().filter(|_| menu).map(DataStatsView) else {
				return glib::Propagation::Proceed;
			};
			v.context_menu(None, f64::from(v.area.width()) / 2.0, f64::from(v.area.height()) / 2.0);
			glib::Propagation::Stop
		});
		self.area.add_controller(keys);
	}

	/// The axis band at a place: whether it is the horizontal one.
	fn axis_at(&self, x: f64, y: f64) -> Option<bool> {
		let s = self.state.borrow();
		let on = |b: &(f64, f64, f64, f64)| (b.0..b.0 + b.2).contains(&x) && (b.1..b.1 + b.3).contains(&y);
		s.scene.bands.iter().position(on).map(|i| i == 1)
	}

	/// What lies over the plot at a place: a text, a line, a curve or a region. A data point there comes first.
	fn object_at(&self, x: f64, y: f64) -> Option<model::Selected> {
		if let Some(t) = self.text_at(x, y) {
			return Some(model::Selected::Text(t.id));
		}
		{
			let s = self.state.borrow();
			let lines = s.page.as_ref()?.plots.first().map_or(&[][..], |p| &p.movables);
			if let Some((i, _)) = model::grip(&s.scene, lines, x, y) {
				return Some(model::Selected::Line(lines.get(i)?.name.clone()));
			}
			if s.scene.dots.iter().any(|d| (d.0 - x).hypot(d.1 - y) <= s.scene.radius) {
				return None;
			}
			if let Some(curve) = model::curve_at(&s.scene, &s.fits, &s.overlays, x, y) {
				return Some(curve);
			}
		}
		self.region_at(x, y).map(|r| model::Selected::Region(r.0))
	}

	fn context_menu(&self, axis: Option<bool>, x: f64, y: f64) {
		if self.tab.upgrade().is_none_or(|t| t.is_read_only()) {
			return;
		}
		let items = {
			let s = self.state.borrow();
			let (Some(page), None) = (s.page.as_ref(), &s.curve) else {
				return;
			};
			match (axis, &s.selected, page.kind()) {
				(Some(horizontal), ..) => {
					let list = if horizontal { &page.x } else { &page.y };
					match list {
						Some(_) => datastatsmenu::axis(horizontal),
						None => datastatsmenu::empty_axis(horizontal),
					}
				}
				(None, Some(model::Selected::Plotted(n)), _)
					if s.overlays
						.iter()
						.any(|o| o.name == *n && matches!(o.draw, model::Drawn::Value(_))) =>
				{
					datastatsmenu::VALUE
				}
				(None, Some(object), _) => datastatsmenu::object(object),
				(None, None, Some(kind)) => datastatsmenu::context(kind),
				(None, None, None) => return,
			}
		};
		let menu = menu_of(Some(self), items);
		prune(&menu);
		if menu.n_items() == 0 {
			return;
		}
		let pop = gtk::PopoverMenu::from_model(Some(&menu));
		pop.set_parent(&self.marks);
		pop.set_has_arrow(false);
		pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
		pop.connect_closed(|p| {
			let p = p.clone();
			glib::idle_add_local_once(move || p.unparent());
		});
		pop.popup();
	}
}

/// Takes out what cannot be used, and submenus and sections that hold nothing then.
fn prune(menu: &gio::Menu) {
	for i in (0..menu.n_items()).rev() {
		let link = |name: &str| menu.item_link(i, name).and_downcast::<gio::Menu>();
		let gone = match link(gio::MENU_LINK_SECTION).or_else(|| link(gio::MENU_LINK_SUBMENU)) {
			Some(sub) => {
				prune(&sub);
				sub.n_items() == 0
			}
			None => menu
				.item_attribute_value(i, gio::MENU_ATTRIBUTE_ACTION, None)
				.is_some_and(|a| a.str() == Some("win.unavailable")),
		};
		if gone {
			menu.remove(i);
		}
	}
}
