//! What the right-click menus of the graph, figure and 3D pages share: `Recent` first, then a page's own items.

use std::cell::RefCell;

use gtk::gio;
use gtk::prelude::*;

use super::editor::action_menu;
use crate::model::calcmenu::Item;

/// Commands that Recent offers.
const RECENTS: usize = 9;

thread_local! {
	/// The commands chosen last, the newest first; every page's.
	static RECENT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// A page's menu ran `command`. What a menu does to the object under it is no tool to choose again.
pub fn used(command: &str) {
	if command.starts_with("picked-") {
		return;
	}
	RECENT.with_borrow_mut(|r| {
		r.retain(|c| c != command);
		r.insert(0, command.to_owned());
		// More than one menu shows, so that other pages' tools do not empty this page's list.
		r.truncate(4 * RECENTS);
	});
}

/// The item of `command` in the menu `items`.
fn item_of(items: &[Item], command: &str) -> Option<Item> {
	items.iter().find_map(|i| match i {
		Item::Insert(_, c) if *c == command => Some(*i),
		Item::Sub(_, sub) => item_of(sub, command),
		_ => None,
	})
}

/// The recent commands that the page's menu `tools` has.
fn recent(tools: &[Item]) -> Vec<Item> {
	RECENT.with_borrow(|r| r.iter().filter_map(|c| item_of(tools, c)).take(RECENTS).collect())
}

/// The menu of a right click: Recent, with those of the page's `tools`, then `items`. `action` names the action of
/// each command; `unavailable` greys one.
pub fn context(items: &[Item], tools: &[Item], action: &dyn Fn(&str) -> String) -> gio::Menu {
	let menu = action_menu(items, action);
	let first = menu.item_link(0, gio::MENU_LINK_SECTION).and_downcast::<gio::Menu>();
	let recent = action_menu(&recent(tools), action);
	first.as_ref().unwrap_or(&menu).prepend_submenu(Some("Recent"), &recent);
	menu
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::model::{geometrymenu, graphsmenu};

	#[test]
	fn recent_holds_what_the_page_has_newest_first() {
		for c in ["point", "zoom-in", "picked-hide", "segment", "point"] {
			used(c);
		}
		let labels = |tools: &[Item]| recent(tools).iter().map(Item::label).collect::<Vec<_>>();
		assert_eq!(labels(&geometrymenu::menu(false, true, false)), ["Point", "Segment"]);
		assert_eq!(labels(graphsmenu::MENU), ["Point", "Segment", "Zoom – In"]);
	}
}
