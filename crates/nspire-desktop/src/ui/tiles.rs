//! Window ▸ Show Documents in Tiles: every open document's page in a tile of its own, as TI shows them. A tile
//! holds the tab's page itself, so it stays live; the tab gets it back when the tiles go.

use gtk::prelude::*;

use super::editor::DocTab;
use super::window::Window;

/// The tiles view: a scrolling grid, left to right from the top left.
pub struct Tiles {
	/// The widget beside the document tabs in the work area.
	pub root: gtk::ScrolledWindow,
	flow: gtk::FlowBox,
}

impl Default for Tiles {
	fn default() -> Self {
		let flow = gtk::FlowBox::builder()
			.selection_mode(gtk::SelectionMode::None)
			.homogeneous(true)
			.valign(gtk::Align::Start)
			.halign(gtk::Align::Start)
			.max_children_per_line(64)
			.column_spacing(12)
			.row_spacing(12)
			.margin_top(12)
			.margin_bottom(12)
			.margin_start(12)
			.margin_end(12)
			.build();
		let root = gtk::ScrolledWindow::builder().child(&flow).build();
		Tiles { root, flow }
	}
}

impl Tiles {
	/// A tile for `tab`, after the others: its page moves out of the tab into the tile at 100 %.
	pub fn add(&self, w: &Window, tab: &DocTab) {
		w.release_focus(tab.root.upcast_ref());
		tab.holder.remove(&tab.root);
		let title = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		title.add_css_class("doc-tile-title");
		title.append(&gtk::Image::from_icon_name("nspire-document-symbolic"));
		let name = gtk::Label::builder()
			.xalign(0.0)
			.hexpand(true)
			.ellipsize(gtk::pango::EllipsizeMode::End)
			.build();
		tab.tab_label
			.bind_property("label", &name, "label")
			.sync_create()
			.build();
		title.append(&name);
		let restore = button("window-restore-symbolic", "Restore");
		let close = button("window-close-symbolic", "Close");
		title.append(&restore);
		title.append(&close);
		let tile = gtk::Box::new(gtk::Orientation::Vertical, 0);
		tile.add_css_class("doc-tile");
		// TI's tile: room for the handheld page at 100 % with its tab bar.
		tile.set_size_request(340, 300);
		tile.append(&title);
		tile.append(&tab.root);
		let (weak, t) = (w.downgrade(), tab.downgrade());
		restore.connect_clicked(move |_| {
			if let (Some(w), Some(t)) = (weak.upgrade(), t.upgrade()) {
				w.show_tab(&t);
				w.set_tiles(false);
			}
		});
		let (weak, t) = (w.downgrade(), tab.downgrade());
		close.connect_clicked(move |_| {
			if let (Some(w), Some(t)) = (weak.upgrade(), t.upgrade()) {
				w.spawn(|w| async move {
					w.close_tab(&t).await;
				});
			}
		});
		// A click anywhere in a tile makes its document current; the click still reaches the page.
		let press = gtk::GestureClick::new();
		press.set_propagation_phase(gtk::PropagationPhase::Capture);
		let (weak, t) = (w.downgrade(), tab.downgrade());
		press.connect_pressed(move |_, _, _, _| {
			if let (Some(w), Some(t)) = (weak.upgrade(), t.upgrade()) {
				w.show_tab(&t);
			}
		});
		tile.add_controller(press);
		let child = gtk::FlowBoxChild::builder().child(&tile).focusable(false).build();
		// Arrow keys a page leaves unused must not move the focus to another tile (FlowBox's own keys).
		let keys = gtk::EventControllerKey::new();
		keys.connect_key_pressed(|_, key, _, _| {
			use gtk::gdk::Key;
			let nav = matches!(
				key,
				Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::Page_Up | Key::Page_Down
			);
			if nav {
				gtk::glib::Propagation::Stop
			} else {
				gtk::glib::Propagation::Proceed
			}
		});
		child.add_controller(keys);
		self.flow.append(&child);
		tab.set_zoom(Some(100));
	}

	/// `tab`'s tile goes; the tab gets its page back.
	pub fn remove(&self, w: &Window, tab: &DocTab) {
		let Some(tile) = tab
			.root
			.parent()
			.and_downcast::<gtk::Box>()
			.filter(|b| b.has_css_class("doc-tile"))
		else {
			return;
		};
		w.release_focus(tile.upcast_ref());
		tile.remove(&tab.root);
		tab.holder.append(&tab.root);
		tab.set_zoom(w.config.borrow().zoom());
		if let Some(child) = tile.parent() {
			self.flow.remove(&child);
		}
	}

	/// Frame the tile of `current`, the current document, as TI does.
	pub fn mark(&self, current: Option<&DocTab>) {
		let tile = current.and_then(|t| t.root.parent());
		let mut c = self.flow.first_child();
		while let Some(child) = c {
			if let Some(t) = child.first_child() {
				if Some(&t) == tile.as_ref() {
					t.add_css_class("current");
				} else {
					t.remove_css_class("current");
				}
			}
			c = child.next_sibling();
		}
	}
}

fn button(icon: &str, tooltip: &str) -> gtk::Button {
	gtk::Button::builder()
		.icon_name(icon)
		.tooltip_text(tooltip)
		.css_classes(["flat", "circular"])
		.focus_on_click(false)
		.build()
}
