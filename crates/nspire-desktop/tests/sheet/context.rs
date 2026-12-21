//! The right-click menu of cells, the name cell, the formula cell, rows and columns.

use super::*;
use gtk::gio;
use nspire_doc::sym::{VarKind, Variable};

/// The menu's labels, `|` between sections; submenus by their name.
fn labels(m: &gio::MenuModel) -> String {
	let sections = (0..m.n_items()).filter_map(|i| m.item_link(i, gio::MENU_LINK_SECTION));
	let names = |s: gio::MenuModel| {
		let label = |i| s.item_attribute_value(i, gio::MENU_ATTRIBUTE_LABEL, None);
		let all: Vec<String> = (0..s.n_items()).filter_map(|i| label(i)?.get::<String>()).collect();
		all.join(", ")
	};
	sections.map(names).collect::<Vec<_>>().join(" | ")
}

/// The Menu key opens the menu of what is selected, with TI's items; Variables types a name into a formula and links a
/// column from its name cell.
pub fn editor_lists_context_menu(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("speeds", VarKind::List, "{3,5}"),
	})
	.map_err(|e| e.to_string())?;
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "sheet-context.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	focus_main(c)?;
	let popup = || -> Option<gtk::PopoverMenu> {
		let parent = v.grid.parent()?;
		std::iter::successors(parent.first_child(), |w| w.next_sibling()).find_map(|w| w.downcast().ok())
	};
	for (at, want) in [
		(
			Pos::new(1, 2),
			"Cut, Copy, Paste | Variables, Insert Cell, Delete Cell, Fill | Resize, Summary Plot, Quick Graph",
		),
		(
			Pos::new(1, 0),
			"Cut, Copy, Paste | Variables, Generate Sequence, Data Capture, Clear Data | Resize, Summary Plot, Quick Graph",
		),
		(
			Pos::new(1, -1),
			"Cut, Paste | Variables | Resize, Summary Plot, Quick Graph",
		),
		(
			Pos::new(1, -2),
			"Cut, Copy, Paste | Insert Column, Delete Column, Move Column, Resize, Data",
		),
		(Pos::new(-1, 2), "Cut, Copy, Paste | Insert Row, Delete Row, Resize Row"),
	] {
		v.select(Selection::at(at));
		v.grid.grab_focus();
		c.h.xdotool(&["key", "Menu"])?;
		c.wait("the menu", || popup().is_some_and(|p| p.is_mapped()))?;
		let got = popup()
			.and_then(|p| p.menu_model())
			.map(|m| labels(&m))
			.unwrap_or_default();
		if at == Pos::new(1, 2) {
			c.h.shot("lists-context-menu.png")?;
		}
		c.h.xdotool(&["key", "Escape"])?;
		c.wait("the menu closed", || popup().is_none())?;
		check(got == want, || format!("{at:?}: {got}"))?;
	}
	let ready = || c.wait("Variables is active", || c.w.action_enabled("lists-typed"));
	v.select(Selection::at(Pos::new(1, 2)));
	ready()?;
	crate::activate_with(c, "lists-typed", "var:speeds▮")?;
	c.wait("the name in the cell", || v.entry.text() == "=speeds")
		.map_err(|e| format!("{e}: {:?}", v.entry.text()))?;
	v.end_edit(false);
	v.select(Selection::at(Pos::new(1, -1)));
	ready()?;
	crate::activate_with(c, "lists-typed", "var:speeds▮")?;
	v.end_edit(true);
	let linked = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns[1].name.clone(),
		_ => None,
	};
	c.wait("the column linked", || linked().as_deref() == Some("speeds"))?;
	close_unsaved(c)
}
