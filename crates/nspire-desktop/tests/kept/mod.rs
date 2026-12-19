//! Typed and pasted text that must reach the document: every field that stores with its page takes in only what a
//! document can hold, so a refused store cannot lose the work typed after it.

use super::*;
use nspire_doc::apps::App;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("editor_program_paste_windows_lines", editor_program_paste_windows_lines),
	("editor_program_params_control_char", editor_program_params_control_char),
	(
		"editor_question_answer_control_char",
		editor_question_answer_control_char,
	),
];

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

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

/// A self-check document with one open-response question, in TI 6.3's form.
fn open_question_doc() -> Result<Vec<u8>, String> {
	let mut pkg = nspire_tns::Package::read(&nspire_tns::notes("", "x").map_err(|e| e.to_string())?)
		.map_err(|e| e.to_string())?;
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.ok_or("Problem1.xml")?;
	let r2d = "&lt;r2dtotree&gt;&lt;node name=&quot;1doc&quot;&gt;&lt;node name=&quot;1para&quot;&gt;&lt;node \
	           name=&quot;1rtline&quot;&gt;&lt;leaf name=&quot;1word&quot;&gt;Name&lt;/leaf&gt;&lt;/node&gt;&lt;/node&gt;\
	           &lt;/node&gt;&lt;/r2dtotree&gt;";
	let xml = format!(
		"<?xml version=\"1.0\" encoding=\"UTF-8\" ?><prob xmlns=\"urn:TI.Problem\" ver=\"1.0\" pbname=\"\"><sym>\
		 </sym><card clay=\"0\" h1=\"10000\" h2=\"10000\" w1=\"10000\" w2=\"10000\"><isDummyCard>0</isDummyCard>\
		 <flag>0</flag><wdgt xmlns:qn=\"urn:TI.QuestionApp\" type=\"TI.QuestionApp\" ver=\"1.0\"><qn:mFlags>0\
		 </qn:mFlags><qn:value>7</qn:value><qn:cry>0</qn:cry><qn:legal>none</qn:legal><qn:schk>true</qn:schk>\
		 <qn:ques tmpl=\"1\" vers=\"2.0\"><qn:open case=\"0\"><qn:mtxt>{r2d}</qn:mtxt><qn:rstr>text(\"\")</qn:rstr>\
		 <qn:rsft>text(\"\")</qn:rsft></qn:open><qn:lout><qn:pcnt>0.000000</qn:pcnt><qn:ornt>0</qn:ornt></qn:lout>\
		 </qn:ques></wdgt></card></prob>"
	);
	let header = e.cipher_header();
	e.set_xml(&xml, header).map_err(|e| e.to_string())?;
	pkg.write().map_err(|e| e.to_string())
}

/// A form feed pasted into a saved open-response answer is dropped: what is typed after it is stored and the tab is
/// dirty, so Close asks before it loses the answer.
fn editor_question_answer_control_char(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let path = c.docs.join("kept-question.tns");
	std::fs::write(&path, open_question_doc()?).map_err(|e| e.to_string())?;
	let open = w.document_titles().len();
	w.open_computer_document(path.clone());
	c.wait("Question document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Question page", || t.question_view().is_some())?;
	let v = t.question_view().ok_or("question")?;
	let text = v.text.clone().ok_or("answer box")?;
	text.buffer().insert_at_cursor("Saved answer. ");
	v.flush();
	w.save_tab_to(&t, &path)?;
	check(!t.dirty(), || "dirty right after Save".into())?;
	text.buffer().insert_at_cursor("Pasted\u{c}text. Typed after it.");
	v.flush();
	c.h.pump(300);
	close_dialogs(c);
	let stored = match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Question(q)) => format!("{:?}", q.response),
		other => format!("{other:?}"),
	};
	let dirty = t.dirty();
	drop((v, t));
	close_unsaved(c)?;
	check(stored.contains("Pastedtext. Typed after it.") && dirty, || {
		format!("the answer stored is {stored}, dirty {dirty}")
	})
}
