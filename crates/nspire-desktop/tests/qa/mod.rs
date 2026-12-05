//! Cases of the `qa` review: defects found by walking the screens in a dark theme with a user gtk.css.

use super::*;

/// TI's math-font characters (U+F000 to U+F0FF) have no glyph in ordinary fonts; a symbol font draws them as
/// arrows or icons.
fn ti_private(s: &str) -> bool {
	s.chars().any(|c| ('\u{F000}'..='\u{F0FF}').contains(&c))
}

/// The Catalog, Math Operators, Document Tools and the keypad's popups show ℯ, 𝒊, ᴇ and TI's other characters
/// in Unicode; a Notes result sits level with its input; a Python snippet's empty fields stay readable.
pub fn ti_characters(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	w.show_toolbox("utilities");
	let root = w.win.upcast_ref::<gtk::Widget>();
	expand_all(root);
	c.h.pump(100);
	let raw: Vec<String> = texts(root).into_iter().filter(|s| ti_private(s)).collect();
	check(raw.is_empty(), || {
		format!("labels with TI's private characters: {raw:?}")
	})?;
	c.h.shot("qa-01-math-operators.png")?;

	w.activate("show-keypad");
	c.wait("keypad tab", || w.toolbox_page().as_deref() == Some("keypad"))?;
	let kp = &w.keypad;
	kp.key("pipopup").ok_or("key π▸")?.emit_clicked();
	let (items, _) = kp.popup_items().ok_or("π popup")?;
	let shown: Vec<String> = (0..items.len())
		.filter_map(|i| kp.popup_entry(i))
		.flat_map(|e| texts(&e))
		.collect();
	check(
		shown.len() == items.len() && !shown.iter().any(|s| ti_private(s)),
		|| format!("π popup shows {shown:?}"),
	)?;
	c.h.shot("qa-02-keypad-pi.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	// The prompt opens with its default button focused, not with its message selected.
	w.activate("close-document");
	let (prompt, _) = c.h.dialog("Save Document", 20)?;
	let focus = gtk::prelude::GtkWindowExt::focus(&prompt);
	check(focus.is_some_and(|f| f.is::<gtk::Button>()), || {
		"the prompt's focus is not a button".into()
	})?;
	c.h.shot("qa-02b-save-prompt.png")?;
	drop(prompt);
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;

	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	w.activate("notes-math-box");
	let m = v.math_boxes().pop().ok_or("no math box")?;
	m.set_text("2/3+1");
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("result", || !v.results().is_empty())?;
	c.h.pump(200);
	let m = v.math_boxes().into_iter().next().ok_or("no math box")?;
	let parent = m.parent().ok_or("math box frame")?;
	let result = m.next_sibling().ok_or("result area")?;
	let mid = |w: &gtk::Widget| w.compute_bounds(&parent).map(|b| b.y() + b.height() / 2.0);
	let (a, b) = (
		mid(m.upcast_ref()).ok_or("input bounds")?,
		mid(&result).ok_or("result bounds")?,
	);
	check((a - b).abs() <= 2.0, || format!("input centre {a}, result centre {b}"))?;
	c.h.shot("qa-03-notes-result.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;

	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "fields".into(),
		source: String::new(),
	});
	let p = t.python_view().ok_or("python")?;
	activate_with(c, "python-menu", "for \u{E008} in range(\u{E003}):\r@\u{E001}")?;
	check(p.source().contains('\u{E008}'), || format!("{:?}", p.source()))?;
	c.h.pump(200);
	c.h.shot("qa-04-python-fields.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

#[path = "../../../nspire-doc/tests/mutate/mod.rs"]
mod mutate;

/// Damaged documents (their XML broken on purpose, also inside a Notes page's math) open with TI's error or show
/// every page; the app never panics on them.
pub fn hostile_documents(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let seed = mutate::seed();
	let dir = c.h.home.join("hostile");
	std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
	// xorshift: the same documents every run.
	let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
	let mut next = move || {
		x ^= x << 13;
		x ^= x >> 7;
		x ^= x << 17;
		x as usize
	};
	let refused = || c.h.window("Error").is_some();
	let (mut shown, mut errors) = (0, 0);
	for n in 0..48 {
		let ops: Vec<(u8, usize, usize)> = (0..1 + next() % 4).map(|_| (next() as u8, next(), next())).collect();
		let Some(data) = mutate::damaged(&seed, next(), &ops) else {
			continue;
		};
		let path = dir.join(format!("hostile-{n}.tns"));
		std::fs::write(&path, &data).map_err(|e| e.to_string())?;
		w.open_computer_document(path);
		c.wait("opened or refused", || w.document_titles().len() > open || refused())?;
		if refused() {
			errors += 1;
			c.h.answer("Error", "OK")?;
			continue;
		}
		shown += 1;
		for _ in 0..8 {
			w.activate("next-page");
			c.h.pump(20);
		}
		w.activate("close-document");
		c.h.pump(50);
		// Views do not edit; a prompt here is a defect of its own.
		check(c.h.window("Save Document").is_none(), || {
			format!("hostile-{n} asks to save")
		})?;
		c.wait("closed", || w.document_titles().len() == open)?;
	}
	check(shown >= 20 && errors >= 1, || {
		format!("{shown} shown, {errors} refused")
	})?;
	// A file larger than any document is refused without reading it whole (sparse: no disk used).
	let huge = dir.join("huge.tns");
	std::fs::File::create(&huge)
		.and_then(|f| f.set_len(1 << 32))
		.map_err(|e| e.to_string())?;
	w.open_computer_document(huge);
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("larger than any"), || format!("the error says {said:?}"))
}
