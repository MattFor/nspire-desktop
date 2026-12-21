//! A window's menu bar. GTK leaves the keyboard on it when a menu closes: here the widget that had it gets it back.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

/// The menu bar for `model`.
pub fn new(model: &impl IsA<gio::MenuModel>) -> gtk::PopoverMenuBar {
	let bar = gtk::PopoverMenuBar::from_model(Some(model));
	let before: Rc<RefCell<glib::WeakRef<gtk::Widget>>> = Rc::default();
	let last = before.clone();
	bar.connect_root_notify(move |bar| {
		let Some(win) = bar.root().and_downcast::<gtk::Window>() else {
			return;
		};
		let (b, last) = (bar.downgrade(), last.clone());
		win.connect_focus_widget_notify(move |win| {
			if let (Some(bar), Some(f)) = (b.upgrade(), GtkWindowExt::focus(win))
				&& !holds(&bar, &f)
			{
				last.borrow().set(Some(&f));
			}
		});
	});
	for menu in menus(&bar) {
		let (b, before) = (bar.downgrade(), before.clone());
		menu.connect_closed(move |_| {
			let (b, before) = (b.clone(), before.clone());
			// Later: the item's action may move the keyboard, and Left or Right opens the next menu.
			glib::idle_add_local_once(move || {
				let Some(bar) = b.upgrade() else { return };
				let Some(win) = bar.root().and_downcast::<gtk::Window>() else {
					return;
				};
				let kept = GtkWindowExt::focus(&win).is_none_or(|f| holds(&bar, &f));
				let Some(w) = before.borrow().upgrade() else { return };
				if kept && w.is_mapped() && !menus(&bar).iter().any(|m| m.is_visible()) {
					// A text field keeps its cursor: a plain grab selects all its text.
					match w.downcast_ref::<gtk::Text>() {
						Some(t) => t.grab_focus_without_selecting(),
						None => w.grab_focus(),
					};
				}
			});
		});
	}
	bar
}

fn holds(bar: &gtk::PopoverMenuBar, w: &gtk::Widget) -> bool {
	w == bar.upcast_ref::<gtk::Widget>() || w.is_ancestor(bar)
}

/// The menus of `bar`, one under each of its items.
fn menus(bar: &gtk::PopoverMenuBar) -> Vec<gtk::Popover> {
	let children = |w: &gtk::Widget| std::iter::successors(w.first_child(), WidgetExt::next_sibling);
	children(bar.upcast_ref())
		.flat_map(|item| children(&item).collect::<Vec<_>>())
		.filter_map(|w| w.downcast().ok())
		.collect()
}
