//! GUI cases for Notes formats, templates, comments and shapes (ui-reference 12.13, tns-format 7.1).

use super::*;
use nspire_doc::apps::{BLACK, Inline, NO_FILL, Notes, PALETTE, TextFormat};

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[("editor_notes_colors", editor_notes_colors)];

/// The first paragraph's text runs with their formats.
fn runs(n: &Notes) -> Vec<(String, TextFormat)> {
	n.paragraphs[0]
		.items
		.iter()
		.filter_map(|i| match i {
			Inline::Text(r) => Some((r.text.clone(), n.format_of(r.format))),
			_ => None,
		})
		.collect()
}

/// The widget below `w` whose tooltip is `tip`.
fn find_tip(w: &gtk::Widget, tip: &str) -> Option<gtk::Widget> {
	if w.tooltip_text().as_deref() == Some(tip) {
		return Some(w.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(f) = find_tip(&ch, tip) {
			return Some(f);
		}
		c = ch.next_sibling();
	}
	None
}

/// The state of `win.<name>` as a string.
fn state(c: &Ctx, name: &str) -> String {
	c.w.win
		.lookup_action(name)
		.and_then(|a| a.state())
		.and_then(|s| s.get::<String>())
		.unwrap_or_default()
}

/// Text and fill colours (TI's palette names) from the colour actions the format bar and Edit ▸ Color run: the
/// stored format entries, the drawing, the checked colour, a format added on top, Undo, Redo and a reopened copy.
fn editor_notes_colors(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	let b = v.buffer();
	b.insert_at_cursor("navy fill plain");
	v.flush();
	check(
		w.action_enabled("notes-text-color") && w.action_enabled("notes-fill-color"),
		|| "colours disabled on a Notes page".into(),
	)?;
	let navy = PALETTE[0].2;
	let yellow = PALETTE[8].1;
	b.select_range(&b.iter_at_offset(0), &b.iter_at_offset(4));
	activate_with(c, "notes-text-color", "Navy")?;
	b.select_range(&b.iter_at_offset(5), &b.iter_at_offset(9));
	activate_with(c, "notes-fill-color", "Yellow")?;
	// Black on default text is the default format: nothing to store.
	b.select_range(&b.iter_at_offset(10), &b.iter_at_offset(15));
	activate_with(c, "notes-text-color", "Black")?;
	// Bold on coloured text keeps the colour.
	b.select_range(&b.iter_at_offset(0), &b.iter_at_offset(2));
	w.activate("notes-bold");
	v.flush();
	let colored = |n: &Notes| -> Vec<(String, bool, u32, u32)> {
		runs(n).into_iter().map(|(s, f)| (s, f.bold, f.color, f.fill)).collect()
	};
	let want = vec![
		("na".to_owned(), true, navy, NO_FILL),
		("vy".to_owned(), false, navy, NO_FILL),
		(" ".to_owned(), false, BLACK, NO_FILL),
		("fill".to_owned(), false, BLACK, yellow),
		(" plain".to_owned(), false, BLACK, NO_FILL),
	];
	let n = stored_notes(&t)?;
	check(colored(&n) == want, || format!("{:?}", colored(&n)))?;
	check(n.formats.len() == 4, || format!("{} format entries", n.formats.len()))?;
	// The caret's colour is the checked one; colours are drawn, black keeps the theme's colour.
	b.place_cursor(&b.iter_at_offset(3));
	c.h.pump(50);
	check(
		state(c, "notes-text-color") == "Navy" && state(c, "notes-fill-color") == "None",
		|| format!("{} {}", state(c, "notes-text-color"), state(c, "notes-fill-color")),
	)?;
	b.place_cursor(&b.iter_at_offset(7));
	c.h.pump(50);
	check(state(c, "notes-fill-color") == "Yellow", || {
		state(c, "notes-fill-color")
	})?;
	let look = |at: i32, f: fn(&gtk::TextTag) -> Option<gdk::RGBA>| {
		b.iter_at_offset(at)
			.tags()
			.iter()
			.find_map(|t| f(t).filter(|_| t.name().is_some_and(|n| n.starts_with("look:"))))
	};
	let fg = |t: &gtk::TextTag| t.is_foreground_set().then(|| t.foreground_rgba()).flatten();
	let bg = |t: &gtk::TextTag| t.is_background_set().then(|| t.background_rgba()).flatten();
	let rgb = |c: gdk::RGBA| [c.red(), c.green(), c.blue()].map(|x| (x * 255.0).round() as u32);
	// tns-format 7.1: Navy `tc` 0x000081, Yellow `fc` 0xFFFE00.
	check(
		look(1, fg).map(rgb) == Some([0, 0, 129])
			&& look(6, bg).map(rgb) == Some([255, 254, 0])
			&& look(12, fg).is_none(),
		|| format!("{:?} {:?} {:?}", look(1, fg), look(6, bg), look(12, fg)),
	)?;
	// The format bar's text colour palette, the caret's colour framed.
	let button = find_tip(v.root.upcast_ref(), "Text Color")
		.and_downcast::<gtk::MenuButton>()
		.ok_or("no Text Color button")?;
	button.popup();
	c.h.pump(200);
	c.h.shot("notes-colors.png")?;
	button.popdown();
	keep_sample(&t, "notes-colors")?;
	// Undo takes the colours back and Redo brings them back.
	w.activate("undo");
	c.wait("colours undone", || {
		stored_notes(&t).is_ok_and(|n| runs(&n).iter().all(|(_, f)| f.color == BLACK && f.fill == NO_FILL))
	})?;
	w.activate("redo");
	c.wait("colours redone", || stored_notes(&t).is_ok_and(|n| colored(&n) == want))?;
	// Saved and opened again.
	let path = c.docs.join("Colors.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	check(stored_notes(&t).is_ok_and(|n| colored(&n) == want), || {
		format!("{:?}", stored_notes(&t).map(|n| colored(&n)))
	})?;
	let v = t.notes_view().ok_or("notes")?;
	v.flush();
	check(!t.dirty(), || "showing the colours edited the page".into())?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}
