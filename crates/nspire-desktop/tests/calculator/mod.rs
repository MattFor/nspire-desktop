//! GUI cases for the Calculator page.

use gtk::prelude::*;
use nspire_doc::{NewApp, PageId};

use super::{Ctx, DocTab, Test, calc_keys, calc_type, check, find_button, find_named, focus_main};

pub const TESTS: &[(&str, Test)] = &[
	("calculator_wide_items", calculator_wide_items),
	("keypad_screens", keypad_screens),
];

/// A place in `w` in screen pixels, `x` px from its left edge at half its height (the window sits at 0, 0).
fn place(c: &Ctx, w: &gtk::Widget, x: f32) -> Result<(String, String), String> {
	let p = w
		.compute_point(&c.w.win, &gtk::graphene::Point::new(x, w.height() as f32 / 2.0))
		.ok_or("not shown")?;
	Ok((p.x().round().to_string(), p.y().round().to_string()))
}

/// A history item wider than the page shows its beginning and scrolls with its caret; its result stands under it, a
/// short one beside its entry. A click puts the caret in an item, a drag selects, Enter copies to the entry line.
fn calculator_wide_items(c: &Ctx) -> Result<(), String> {
	const LONG: &str = "1+2+3+4+5+6+7+8+9+10+11+12+13+14+15+16+17+18+19+20+21+22+23+24+25+26+27+28+29+30+31+32+33+34+35+36+37+38+39+40";
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "2+3", false)?;
	calc_type(c, LONG, false)?;
	calc_type(c, "\"a wide text \"&\"and another one\"", false)?;
	c.h.pump(300);
	let v = t.calc_view().ok_or("calculator")?;
	let item = |slot: usize| v.item(slot).ok_or_else(|| format!("no item {slot}"));
	let bounds = |slot: usize| {
		item(slot)?
			.compute_bounds(&v.root)
			.ok_or_else(|| format!("item {slot} not shown"))
	};
	let (short, five) = (bounds(0)?, bounds(1)?);
	check(five.y() < short.y() + short.height(), || {
		"the result of 2+3 is not beside it".into()
	})?;
	check(short.x() >= 8.0, || format!("an entry starts at {}", short.x()))?;
	let (long, sum) = (bounds(2)?, bounds(3)?);
	check(sum.y() >= long.y() + long.height(), || {
		"the result of a wide entry is not under it".into()
	})?;
	let right = |b: &gtk::graphene::Rect| b.x() + b.width();
	check((right(&sum) - right(&five)).abs() < 1.0, || {
		format!("results end at {} and {}", right(&sum), right(&five))
	})?;
	check(right(&long) <= v.root.width() as f32, || {
		"a wide entry widens the page".into()
	})?;
	check(item(2)?.scrolled_by() == 0.0, || "a wide entry starts scrolled".into())?;
	c.h.shot("calculator-wide-start.png")?;
	// Up to the wide entry, Right into it: the caret stands at its end, which shows.
	calc_keys(c, &v, &["Up", "Up", "Up", "Up"])?;
	c.wait("wide entry selected", || v.selected() == Some(2))?;
	c.h.xdotool(&["key", "Right"])?;
	let wide = item(2)?;
	c.wait("caret in the item", || wide.has_focus() && wide.scrolled_by() > 0.0)?;
	check(v.selected().is_none(), || "still selected as a whole".into())?;
	c.h.shot("calculator-wide-end.png")?;
	// Its last two digits go to the entry line; End leaves the history; typing in an item goes on in the entry line.
	c.h.xdotool(&["key", "shift+Left", "shift+Left", "Return"])?;
	c.wait("part copied", || v.entry.text() == "40" && v.entry.has_focus())?;
	calc_keys(c, &v, &["Up", "Up", "Left"])?;
	c.wait("caret in the text", || !v.entry.has_focus())?;
	c.h.xdotool(&["key", "End"])?;
	c.wait("entry line", || v.entry.has_focus())?;
	calc_keys(c, &v, &["Up", "Up", "Left", "7"])?;
	c.wait("typed on", || v.entry.text() == "407" && v.entry.has_focus())?;
	// The mouse: a click, then a drag over `2+3`.
	v.entry.set_text("");
	v.show_first();
	c.h.pump(200);
	focus_main(c)?;
	let first = item(0)?;
	let (x, y) = place(c, first.upcast_ref(), 6.0)?;
	c.h.xdotool(&["mousemove", &x, &y])?;
	c.h.pump(200);
	c.h.xdotool(&["click", "1"])?;
	c.wait("clicked", || first.has_focus())?;
	c.h.xdotool(&["key", "ctrl+a"])?;
	c.wait("Ctrl+A", || first.editor().selection() == Some((0, 3)))?;
	c.h.xdotool(&["key", "Up", "Down", "Home"])?;
	c.wait("Home", || v.selected() == Some(0) && v.entry.has_focus())?;
	c.h.pump(600);
	c.h.xdotool(&["click", "--repeat", "3", "--delay", "50", "1"])?;
	c.wait("triple click", || {
		first.has_focus() && first.editor().selection() == Some((0, 3))
	})?;
	c.h.pump(600);
	check(v.entry.is_empty(), || format!("the click typed {:?}", v.entry.text()))?;
	let (end, _) = place(c, first.upcast_ref(), first.width() as f32 - 1.0)?;
	c.h.xdotool(&[
		"mousedown",
		"1",
		"mousemove",
		"--sync",
		&end,
		&y,
		"mousemove_relative",
		"--",
		"-1",
		"0",
		"mouseup",
		"1",
	])?;
	c.wait("dragged", || first.editor().selection() == Some((0, 3)))?;
	c.h.shot("calculator-drag.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("copied", || v.entry.text() == "2+3")?;
	drop((wide, first, v));
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The keypad keys that show a screen of their own: `on`, `scratch`, `ctrl ▲` and `ctrl trig`; and `↵` in a matrix.
fn keypad_screens(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("show-keypad");
	let kp = &w.keypad;
	let press = |ids: &[&str]| {
		ids.iter().try_for_each(|id| {
			kp.key(id).ok_or_else(|| format!("key {id}"))?.emit_clicked();
			Ok::<(), String>(())
		})
	};
	let labels = || kp.popup_items().map(|(l, _)| l).unwrap_or_default();
	// on works without a document. Its keys are TI's: 1 New.
	press(&["home"])?;
	check(labels().starts_with(&["Scratchpad: Calculate".into()]), || {
		format!("{:?}", labels())
	})?;
	press(&["one"])?;
	c.wait("New", || w.document_titles().len() == open + 1)?;
	let t = w.current_tab().ok_or("document")?;
	// The applications stand last: Notes.
	press(&["home"])?;
	c.h.pump(300);
	c.h.shot("keypad-home.png")?;
	press(&["up", "enter"])?;
	c.wait("Notes", || t.notes_view().is_some())?;
	// scratch: the Scratchpad, then its other page. It keeps its two pages.
	press(&["scratchpad"])?;
	let s = w.current_tab().ok_or("Scratchpad")?;
	check(w.is_scratchpad(&s) && s != t, || "scratch shows no Scratchpad".into())?;
	check(
		!w.action_enabled("insert-page") && !w.action_enabled("delete-page"),
		|| "the Scratchpad's pages can change".into(),
	)?;
	let rows = |s: &DocTab| s.calc_view().map(|v| v.rows()).unwrap_or_default();
	// The Calculator's menu without Functions & Programs, the Graphs menu without Geometry.
	let items = || {
		let menu = s.tools_menu().and_then(|m| m.item_link(0, "section"));
		menu.map_or(0, |m| m.n_items())
	};
	check(items() == 8, || format!("{} items in the Calculate menu", items()))?;
	press(&["two", "plus", "three", "enter"])?;
	c.wait("2+3", || rows(&s) == [("2+3".to_owned(), "5".to_owned())])?;
	c.h.pump(300);
	c.h.shot("keypad-scratchpad.png")?;
	press(&["scratchpad"])?;
	c.wait("Graph", || s.graphs_view().is_some())?;
	c.h.pump(300);
	c.h.shot("keypad-scratchpad-graph.png")?;
	check(items() == 8, || format!("{} items in the Graph menu", items()))?;
	// 4 Current goes back to the document; closing the Scratchpad asks nothing and keeps what is in it.
	press(&["home", "four"])?;
	c.wait("Current", || w.current_tab().as_ref() == Some(&t))?;
	press(&["home", "lca"])?;
	c.wait("Calculate", || s.calc_view().is_some())?;
	w.activate("close-document");
	c.wait("Scratchpad closed", || w.document_titles().len() == open + 1)?;
	press(&["scratchpad"])?;
	c.wait("kept", || {
		rows(&s) == [("2+3".to_owned(), "5".to_owned())] && s.root.is_mapped()
	})?;
	// Save copies its pages to the document shown last, as a problem of their own.
	press(&["ctrl", "scratchpad"])?;
	let (dlg, text) = c.h.dialog("Save to Document", 10)?;
	check(text.contains("Calculate") && text.contains("Save to:"), || text.clone())?;
	c.h.shot("scratchpad-save.png")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("saved to the document", || {
		w.current_tab().as_ref() == Some(&t) && t.page() == PageId { problem: 1, page: 0 }
	})?;
	check(rows(&t) == rows(&s), || format!("{:?}", rows(&t)))?;
	let pages = |t: &DocTab| -> Vec<usize> { t.doc.borrow().problems().map(|p| p.page_count()).collect() };
	check(pages(&t) == [1, 2], || format!("{:?}", pages(&t)))?;
	w.activate("undo");
	c.wait("undone", || pages(&t) == [1])?;
	// To a new document, Calculate only.
	press(&["scratchpad"])?;
	press(&["ctrl", "scratchpad"])?;
	let (dlg, _) = c.h.dialog("Save to Document", 10)?;
	find_named(dlg.upcast_ref(), "Graph")
		.and_downcast::<gtk::CheckButton>()
		.ok_or("no Graph")?
		.set_active(false);
	find_named(dlg.upcast_ref(), "Save to:")
		.and_downcast::<gtk::DropDown>()
		.ok_or("no Save to")?
		.set_selected(0);
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("a new document", || w.document_titles().len() == open + 3)?;
	let new = w.current_tab().ok_or("new document")?;
	c.wait("its Calculate page", || {
		new != s && new != t && new.dirty() && pages(&new) == [1] && rows(&new) == rows(&s)
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed the new document", || w.document_titles().len() == open + 2)?;
	// Clear Scratchpad.
	w.show_scratchpad(Some(0));
	press(&["doc"])?;
	c.wait("the doc menu", || labels().iter().any(|l| l == "Clear Scratchpad"))?;
	press(&["esc"])?;
	w.activate("clear-scratchpad");
	c.wait("cleared", || rows(&s).is_empty() && pages(&s) == [2])?;
	check(w.current_tab().as_ref() == Some(&s) && s.page().page == 0, || {
		format!("at {:?}", s.page())
	})?;
	w.activate("undo");
	c.wait("back", || rows(&s) == [("2+3".to_owned(), "5".to_owned())])?;
	w.activate("clear-scratchpad");
	c.wait("cleared again", || rows(&s).is_empty())?;
	w.activate("close-document");
	c.wait("closed again", || w.document_titles().len() == open + 1)?;
	// ctrl ▲: the pages, the shown one chosen; enter goes to one, ctrl ▼ leaves.
	w.show_tab(&t);
	t.insert_app(NewApp::Calculator);
	press(&["ctrl", "up"])?;
	check(kp.popup_items() == Some((vec!["1.1".into(), "1.2".into()], 1)), || {
		format!("{:?}", kp.popup_items())
	})?;
	c.h.pump(300);
	c.h.shot("keypad-pages.png")?;
	press(&["ctrl", "down"])?;
	check(kp.popup_items().is_none() && t.page().page == 1, || "ctrl ▼".into())?;
	press(&["ctrl", "up", "left", "enter"])?;
	c.wait("page 1.1", || t.page().page == 0)?;
	press(&["ctrl", "right"])?;
	// ↵ adds a matrix row, shift ↵ a column.
	let v = t.calc_view().ok_or("calculator")?;
	v.entry.edit(|e| e.insert(nspire_math::edit::matrix(1, 2)));
	press(&["one", "return", "shift", "return"])?;
	check(v.entry.text() == "[[1,,][,,]]", || format!("{:?}", v.entry.text()))?;
	press(&["ctrl", "backspace"])?;
	// ctrl trig: the guide.
	press(&["ctrl", "trigpopup"])?;
	let help = || {
		gtk::Window::list_toplevels()
			.into_iter()
			.filter_map(|w| w.downcast::<gtk::Window>().ok())
			.find(|w| w.title().is_some_and(|t| t.ends_with("Help")))
	};
	c.wait("help", || help().is_some())?;
	if let Some(h) = help() {
		h.close();
	}
	drop((v, s));
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
