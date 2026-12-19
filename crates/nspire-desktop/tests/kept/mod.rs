//! Typed and pasted text that must reach the document: every field that stores with its page takes in only what a
//! document can hold, so a refused store cannot lose the work typed after it.

use super::*;
use nspire_doc::apps::App;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("editor_program_paste_windows_lines", editor_program_paste_windows_lines),
	("editor_program_params_control_char", editor_program_params_control_char),
];

fn close_unsaved(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let dirty = w.current_tab().is_some_and(|t| t.dirty());
	w.activate("close-document");
	if dirty {
		c.h.answer("Save Document", "No")?;
	}
	c.h.wait("closed", 60, || w.document_titles().len() + 1 == open)
}

/// A new program `ff` holding `Disp 1`, saved; `params` pasted into its parameters field and `text` after the body,
/// then stored. The stored body and whether the tab is dirty.
fn program_after(c: &Ctx, params: Option<&str>, text: &str) -> Result<(String, bool), String> {
	let w = &c.w;
	let t = w.new_document();
	w.activate("insert-program");
	let (dlg, _) = c.h.dialog("New", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("ff");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("Program Editor", || t.program_view().0.is_some())?;
	let v = t.program_view().0.ok_or("program")?;
	let b = v.buffer();
	b.insert_at_cursor("Disp 1");
	v.flush();
	w.save_tab_to(&t, &c.docs.join("kept-program.tns"))?;
	check(!t.dirty(), || "dirty right after Save".into())?;
	if let Some(p) = params {
		find_entry(v.root.upcast_ref())
			.ok_or("parameters entry")?
			.insert_text(p, &mut 0);
	}
	b.insert_at_cursor(text);
	v.flush();
	c.h.pump(300);
	close_dialogs(c);
	let stored = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(App::Program(p)) => format!("{}({})={}", p.name, p.params, p.body.join("\n")),
		_ => String::new(),
	};
	let dirty = t.dirty();
	drop((v, t));
	close_unsaved(c)?;
	Ok((stored, dirty))
}

/// Lines pasted from a Windows file end in CR LF, or in a lone CR: the program keeps them as the lines shown.
fn editor_program_paste_windows_lines(c: &Ctx) -> Result<(), String> {
	for text in ["\r\nDisp 2\r\nDisp 3", "\rDisp 2\rDisp 3"] {
		let (stored, dirty) = program_after(c, None, text)?;
		check(stored.ends_with("=Disp 1\nDisp 2\nDisp 3") && dirty, || {
			format!("{text:?}: the program holds {stored:?}, dirty {dirty}")
		})?;
	}
	Ok(())
}

/// A form feed, a control character and a line break pasted into the parameters field are dropped: the parameters
/// and the body typed after them are stored.
fn editor_program_params_control_char(c: &Ctx) -> Result<(), String> {
	let (stored, dirty) = program_after(c, Some("a\u{c}b,\u{1}c\r\n"), "\nDisp 2")?;
	check(stored == "ff(ab,c)=Disp 1\nDisp 2" && dirty, || {
		format!("the program holds {stored:?}, dirty {dirty}")
	})
}
