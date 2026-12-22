//! GUI cases for text made of several keys: dead keys, Compose and what an input method does with them.

use std::process::Command;

use gtk::prelude::*;
use nspire_desktop::model::lists::{FORMULA_ROW, NAME_ROW, Pos, Selection};
use nspire_doc::apps::{Geometry, NewApp};
use nspire_doc::{Document, PaneId};

use super::common::check;
use super::{Ctx, Test, focus_main};

pub(super) const TESTS: &[(&str, Test)] = &[
	("compose_calculator", |c| with_dead_keys(c, compose_calculator)),
	("compose_math_box", |c| with_dead_keys(c, compose_math_box)),
	("compose_cells", |c| with_dead_keys(c, compose_cells)),
	("compose_point_name", |c| with_dead_keys(c, compose_point_name)),
	("compose_script", |c| with_dead_keys(c, compose_script)),
];

const FIRST: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Run `case` on a US keyboard with dead keys, its Menu key as Compose.
fn with_dead_keys(c: &Ctx, case: Test) -> Result<(), String> {
	let set = |args: &[&str]| {
		Command::new("setxkbmap")
			.args(args)
			.env("DISPLAY", &c.h.display)
			.status()
	};
	match set(&["us", "intl", "-option", "compose:menu"]) {
		Ok(s) => check(s.success(), || format!("setxkbmap: {s}"))?,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
			eprintln!("dead keys skipped: setxkbmap is not installed");
			return Ok(());
		}
		Err(e) => return Err(format!("setxkbmap: {e}")),
	}
	c.h.pump(200);
	let done = case(c);
	let _ = set(&["us", "-option", ""]);
	c.h.pump(200);
	done
}

fn keys(c: &Ctx, keys: &[&str]) -> Result<(), String> {
	c.h.xdotool(&[&["key"], keys].concat())?;
	c.h.pump(100);
	Ok(())
}

fn close(c: &Ctx, open: usize) -> Result<(), String> {
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || c.w.document_titles().len() == open)
}

fn is(what: &str, got: String, want: &str) -> Result<(), String> {
	check(got == want, || format!("{what}: {got:?}, expected {want:?}"))
}

fn compose_calculator(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("calculator")?;
	v.entry.grab_focus();
	focus_main(c)?;
	keys(c, &["2", "Return"])?;
	c.wait("an entry in the history", || v.rows().len() == 1)?;
	keys(c, &["r", "dead_acute"])?;
	check(v.entry.composes(), || "the dead key does not wait for a letter".into())?;
	is("before the letter", v.entry.text(), "r")?;
	c.h.shot("compose-entry.png")?;
	keys(c, &["e", "s"])?;
	is("after the letter", v.entry.text(), "rés")?;
	check(!v.entry.composes(), || "it still composes".into())?;
	keys(c, &["Multi_key", "s", "s"])?;
	is("Compose", v.entry.text(), "résß")?;
	// A composed `^` opens an exponent as the key does.
	v.entry.set_text("x");
	v.entry.set_position(-1);
	keys(c, &["dead_circumflex", "space", "2"])?;
	is("a composed ^", v.entry.text(), "x^2")?;
	keys(c, &["dead_acute", "BackSpace"])?;
	is("a dead key taken back", v.entry.text(), "x^2")?;
	// A new text in the field ends what was composed.
	keys(c, &["dead_acute"])?;
	v.entry.set_text("");
	check(!v.entry.composes(), || "new text keeps what was composed".into())?;
	// Typing on a history item goes on in the entry line, a dead key too.
	let item = v.item(0).ok_or("no history item")?;
	item.grab_focus();
	keys(c, &["dead_diaeresis", "o"])?;
	is("from the history", v.entry.text(), "ö")?;
	v.entry.set_text("");
	keys(c, &["Up"])?;
	check(v.selected().is_some(), || "Up selects nothing".into())?;
	keys(c, &["dead_acute", "a"])?;
	is("from the selection", v.entry.text(), "á")?;
	v.entry.set_text("");
	close(c, open)
}

fn compose_math_box(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let e = v.insert_math_box().ok_or("no math box")?;
	e.grab_focus();
	focus_main(c)?;
	// Backspace takes the accent back, not the empty box.
	keys(c, &["dead_acute"])?;
	check(e.composes(), || "the dead key does not wait for a letter".into())?;
	keys(c, &["BackSpace"])?;
	check(v.math_boxes().len() == 1 && !e.composes(), || "the box is gone".into())?;
	keys(c, &["dead_tilde", "n"])?;
	is("box", e.text(), "ñ")?;
	keys(c, &["BackSpace", "BackSpace"])?;
	check(v.math_boxes().is_empty(), || "Backspace leaves the empty box".into())?;
	close(c, open)
}

fn compose_cells(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists", || t.lists_view().is_some())?;
	let v = t.lists_view().ok_or("lists")?;
	let at = |row| v.select(Selection::at(Pos::new(0, row)));
	v.focus();
	focus_main(c)?;
	at(NAME_ROW);
	keys(c, &["dead_acute"])?;
	is("nothing yet", v.entry.text().to_string(), "")?;
	keys(c, &["e", "t"])?;
	is("name", v.entry.text().to_string(), "ét")?;
	keys(c, &["Return"])?;
	c.wait("the name", || v.sheet().columns[0].name.as_deref() == Some("ét"))?;
	// A plain letter, the `=` that TI adds to a formula, and the keypad.
	at(FORMULA_ROW);
	keys(c, &["2"])?;
	is("formula", v.entry.text().to_string(), "=2")?;
	keys(c, &["Escape", "equal"])?;
	is("typed =", v.entry.text().to_string(), "=")?;
	// Escape while a letter is awaited leaves the cell open.
	keys(c, &["5", "dead_acute", "Escape"])?;
	is("still open", v.entry.text().to_string(), "=5")?;
	check(v.entry.get_visible(), || "Escape closed the cell".into())?;
	keys(c, &["Escape"])?;
	check(!v.entry.get_visible(), || "Escape leaves the cell open".into())?;
	at(1);
	c.w.show_toolbox("keypad");
	v.focus();
	c.w.keypad.key("seven").ok_or("no key 7")?.emit_clicked();
	is("keypad", v.entry.text().to_string(), "7")?;
	keys(c, &["Escape"])?;
	close(c, open)
}

fn compose_point_name(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::Geometry);
	c.wait("Geometry", || t.geometry_view().is_some())?;
	let v = t.geometry_view().ok_or("geometry")?;
	v.menu("point");
	v.click_page(40.0, 50.0);
	focus_main(c)?;
	keys(c, &["dead_acute", "e", "1", "Return"])?;
	let names = || {
		let doc = t.doc.borrow();
		let page = doc.pane(FIRST).and_then(|p| Geometry::of(&p));
		page.map_or_else(
			|_| Vec::new(),
			|g| g.objects.into_iter().filter_map(|o| o.name).collect::<Vec<_>>(),
		)
	};
	check(names().iter().any(|n| n == "é1"), || format!("{:?}", names()))?;
	close(c, open)
}

fn compose_script(c: &Ctx) -> Result<(), String> {
	let source = "local got = '' \
		function on.charIn(ch) got = got .. ch platform.window:invalidate() end \
		function on.paint(gc) \
			if got == '\u{e9}a' then gc:setColorRGB(0, 200, 0) gc:fillRect(0, 0, 100, 100) end \
		end";
	let app = NewApp::Lua { source: source.into() };
	let path = c.docs.join("compose.tns");
	let doc = Document::new(app).save().map_err(|e| e.to_string())?;
	std::fs::write(&path, doc).map_err(|e| e.to_string())?;
	let open = c.w.document_titles().len();
	c.w.open_computer_document(path);
	c.wait("Lua document", || c.w.document_titles().len() == open + 1)?;
	c.h.pump(600);
	focus_main(c)?;
	c.h.xdotool(&["mousemove", "700", "300", "click", "1"])?;
	keys(c, &["dead_acute", "e", "a"])?;
	c.h.pump(400);
	let green = super::lua::count(c, "compose-script.png", [0, 200, 0])?;
	check(green > 1000, || {
		format!("{green} green pixels: the script did not get é and a")
	})?;
	c.w.activate("close-document");
	c.wait("closed", || c.w.document_titles().len() == open)
}
