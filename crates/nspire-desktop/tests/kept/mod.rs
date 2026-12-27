//! Work that must reach the document and pages that must not stall the window: every field that stores with its page
//! takes in only what a document can hold, so a refused store cannot lose the work typed after it, and a page with
//! extreme stored values still opens.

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
	(
		"editor_geometry_far_analytic_window",
		editor_geometry_far_analytic_window,
	),
	("editor_calc_char_result", editor_calc_char_result),
	("editor_lists_char_formula", editor_lists_char_formula),
	("editor_lists_char_dependent", editor_lists_char_dependent),
	("editor_notes_many_image_refs", editor_notes_many_image_refs),
	("editor_notes_shape_control_char", editor_notes_shape_control_char),
	("editor_question_answer_stored_cr", editor_question_answer_stored_cr),
	("editor_notes_stored_cr", editor_notes_stored_cr),
	("editor_calc_line_kept", editor_calc_line_kept),
	("editor_graphs_line_kept", editor_graphs_line_kept),
	("editor_graphs_kinds_kept", editor_graphs_kinds_kept),
	("editor_graphs_3d_line_kept", editor_graphs_3d_line_kept),
	("editor_calc_line_beside", editor_calc_line_beside),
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

/// A Geometry page whose analytic window runs from 10^17 to 10^17 + 96 with a tick step of 2. Each tick position is
/// past 2^53, where `k + 1.0 == k`: the page still draws and the window keeps answering.
fn editor_geometry_far_analytic_window(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::GeometryEdit;
	let mut doc = Document::new(NewApp::Geometry);
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::AnalyticWindow(true),
	})
	.map_err(|e| e.to_string())?;
	let mut pkg = nspire_tns::Package::read(&doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.ok_or("Problem1.xml")?;
	let xml = e.xml().map_err(|e| e.to_string())?;
	let far = xml.replace(
		"<gg:umin>\u{2212}10</gg:umin><gg:umax>10</gg:umax>",
		"<gg:umin>100000000000000000</gg:umin><gg:umax>100000000000000096</gg:umax>",
	);
	check(far != xml, || "no window to change".into())?;
	let header = e.cipher_header();
	e.set_xml(&far, header).map_err(|e| e.to_string())?;
	let bytes = pkg.write().map_err(|e| e.to_string())?;
	// A hang holds the GTK thread: end the run with the reason instead of waiting for ever.
	let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
	let flag = done.clone();
	std::thread::spawn(move || {
		std::thread::sleep(std::time::Duration::from_secs(90));
		if !flag.load(std::sync::atomic::Ordering::SeqCst) {
			eprintln!("editor_geometry_far_analytic_window: the window stopped answering while it drew the page");
			std::process::exit(1);
		}
	});
	let run = || -> Result<std::time::Duration, String> {
		let took = open_timed(c, "kept-far-window.tns", &bytes, |t| t.geometry_view().is_some())?;
		for _ in 0..10 {
			c.h.pump(100);
		}
		let _ = c.h.shot("kept-far-window.png");
		close_unsaved(c)?;
		Ok(took)
	};
	let took = run();
	// Disarmed on every path, so a later case is not cut short.
	done.store(true, std::sync::atomic::Ordering::SeqCst);
	let took = took?;
	check(took < std::time::Duration::from_secs(10), || {
		format!("opened in {took:?}")
	})
}

fn calc_entries(doc: &Document) -> Vec<String> {
	match doc.pane(PANE).and_then(|p| p.app()) {
		Ok(App::Calculator(c)) => c.entries.iter().map(|e| e.input.clone()).collect(),
		_ => Vec::new(),
	}
}

/// What the stored document holds of a Lists page: (column, row, formula) of every cell.
fn lists_cells(t: &DocTab) -> Vec<(usize, u32, String)> {
	match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s
			.columns
			.iter()
			.enumerate()
			.flat_map(|(i, c)| c.cells.iter().map(move |x| (i, x.row, x.formula.clone())))
			.collect(),
		_ => Vec::new(),
	}
}

/// `char(12)` evaluates to a character no document can hold: the entry and those after it are stored and saved.
fn editor_calc_char_result(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let path = c.docs.join("kept-char-calc.tns");
	w.save_tab_to(&t, &path)?;
	calc_type(c, "2+2", false)?;
	let first = calc_type(c, "char(12)", false).unwrap_or_else(|e| ("-".into(), e));
	let second = calc_type(c, "1+1", false).unwrap_or_else(|e| ("-".into(), e));
	c.h.pump(300);
	close_dialogs(c);
	let held = calc_inputs(&t, t.active_pane());
	let saved = w.save_tab_to(&t, &path);
	let back = std::fs::read(&path)
		.ok()
		.and_then(|b| Document::open(&b).ok())
		.map(|d| calc_entries(&d))
		.unwrap_or_default();
	drop(t);
	close_unsaved(c)?;
	check(back == ["2+2", "char(12)", "1+1"], || {
		format!("rows {first:?} {second:?}; the tab holds {held:?}; Save gave {saved:?}, the file holds {back:?}")
	})
}

/// The same on a Lists page: 7 in A1, `=char(12)` in A2, then 5 in B1. The formula and the cells after it stay.
fn editor_lists_char_formula(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists", || t.lists_view().is_some())?;
	let path = c.docs.join("kept-char-lists.tns");
	w.save_tab_to(&t, &path)?;
	focus_main(c)?;
	type_keys(c, "7\r")?;
	c.wait("A1", || lists_cells(&t).len() == 1)?;
	type_keys(c, "=char(12)\r")?;
	c.h.pump(3000);
	close_dialogs(c);
	focus_main(c)?;
	c.h.xdotool(&["key", "Right", "Up", "Up"])?;
	type_keys(c, "5\r")?;
	c.h.pump(3000);
	close_dialogs(c);
	let held = lists_cells(&t);
	let saved = w.save_tab_to(&t, &path);
	let back = std::fs::read(&path)
		.ok()
		.and_then(|b| Document::open(&b).ok())
		.and_then(|d| match d.pane(t.active_pane()).and_then(|p| p.app()) {
			Ok(App::Lists(s)) => Some(s.columns.iter().map(|c| c.cells.len()).sum::<usize>()),
			_ => None,
		});
	drop(t);
	close_unsaved(c)?;
	let kept = held.iter().any(|x| x.0 == 0 && x.1 == 2 && x.2 == "=char(12)")
		&& held.iter().any(|x| x.0 == 1 && x.1 == 1 && x.2 == "5");
	check(kept && back == Some(3), || {
		format!("the page holds {held:?}, Save gave {saved:?}, the file holds {back:?} cells")
	})
}

/// A1 holds `=char(b1)` and B1 65. Typing 12 into B1, a plain number, makes A1's value a character no document can
/// hold: B1's 12 is stored all the same.
fn editor_lists_char_dependent(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists", || t.lists_view().is_some())?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Right"])?;
	type_keys(c, "65\r")?;
	c.wait("B1", || lists_cells(&t).iter().any(|x| x.0 == 1 && x.2 == "65"))?;
	c.h.xdotool(&["key", "Left", "Up"])?;
	type_keys(c, "=char(b1)\r")?;
	c.wait("A1", || lists_cells(&t).iter().any(|x| x.0 == 0 && x.2 == "=char(b1)"))?;
	w.save_tab_to(&t, &c.docs.join("kept-char-dependent.tns"))?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(nspire_desktop::model::lists::Selection::at(
		nspire_desktop::model::lists::Pos::new(1, 1),
	));
	focus_main(c)?;
	type_keys(c, "12\r")?;
	c.h.pump(3000);
	close_dialogs(c);
	let held = lists_cells(&t);
	let dirty = t.dirty();
	drop((v, t));
	close_unsaved(c)?;
	check(
		held.iter().any(|x| x.0 == 1 && x.1 == 1 && x.2 == "12") && dirty,
		|| format!("B1's 12 is not stored (dirty {dirty}): the page holds {held:?}"),
	)
}

/// A Notes page that names one 4 × 4 image 20 000 times opens in seconds and shows every one. A flush with no edit
/// stores nothing; text typed on the page stores with every reference kept, in order; Undo takes the text back.
fn editor_notes_many_image_refs(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::{ImageRef, Inline, NotesEdit, Paragraph};
	use nspire_doc::image::Image;
	const REFS: usize = 20_000;
	let mut doc = Document::new(NewApp::Notes);
	let image = Image {
		width: 4,
		height: 4,
		rgba: (0..16u8).flat_map(|i| [i * 16, 90, 200, 255]).collect(),
	};
	let name = doc.next_image_name(&image).map_err(|e| e.to_string())?;
	doc.apply(Edit::AddImage { image }).map_err(|e| e.to_string())?;
	let mut items = vec![Inline::Image(ImageRef::new(&name, 4, 4)); REFS];
	items.splice(1500..1500, Paragraph::text("between").items);
	doc.apply(Edit::Notes {
		pane: PANE,
		edit: NotesEdit::SetParagraph {
			index: 0,
			paragraph: Paragraph::new(items),
		},
	})
	.map_err(|e| e.to_string())?;
	doc.apply(Edit::Notes {
		pane: PANE,
		edit: NotesEdit::InsertParagraph {
			index: 1,
			paragraph: Paragraph::text("last"),
		},
	})
	.map_err(|e| e.to_string())?;
	// Each paragraph as image names and texts.
	let summary = |n: &nspire_doc::apps::Notes| -> Vec<Vec<String>> {
		let item = |i: &Inline| match i {
			Inline::Image(r) => r.name.clone(),
			Inline::Text(t) => t.text.clone(),
			other => format!("{other:?}"),
		};
		n.paragraphs
			.iter()
			.map(|p| p.items.iter().map(item).collect())
			.collect()
	};
	let before = match doc.pane(PANE).and_then(|p| p.app()) {
		Ok(App::Notes(n)) => summary(&n),
		other => return Err(format!("{other:?}")),
	};
	let bytes = doc.save().map_err(|e| e.to_string())?;
	let took = open_timed(c, "kept-image-refs.tns", &bytes, |t| t.notes_view().is_some())?;
	let t = CpuInstant::now();
	c.wait("a turn", || true)?;
	let turn = t.elapsed();
	let tab = tab(c)?;
	let v = tab.notes_view().ok_or("notes")?;
	let _ = c.h.shot("kept-image-refs.png");
	// With the caret at the end the whole page is built: 6 page units an image, 16 in a strip.
	let strips = 1500usize.div_ceil(16) + (REFS - 1500).div_ceil(16);
	let b = v.buffer();
	b.place_cursor(&b.end_iter());
	let t = std::time::Instant::now();
	let whole = c.wait("the whole page", || {
		let (first, last) = b.bounds();
		b.slice(&first, &last, true).matches('\u{FFFC}').count() == strips
	});
	let rest = t.elapsed();
	b.place_cursor(&b.start_iter());
	// A flush with no edit stores nothing.
	v.flush();
	let untouched = (tab.dirty(), summary(&stored_notes(&tab)?) == before);
	b.insert(&mut b.start_iter(), "Typed. ");
	v.flush();
	let after = summary(&stored_notes(&tab)?);
	drop((b, v));
	c.w.activate("undo");
	let undone = c.wait("undone", || stored_notes(&tab).is_ok_and(|n| summary(&n) == before));
	drop(tab);
	close_unsaved(c)?;
	// Unbounded, it took 78 s to 138 s in a debug build.
	check(
		took + turn + rest < std::time::Duration::from_secs(20) && whole.is_ok(),
		|| format!("{REFS} references opened in {took:?}, next turn {turn:?}, the rest {rest:?}: {whole:?}"),
	)?;
	check(untouched == (false, true), || {
		format!("a flush with no edit left the tab dirty or the page changed: {untouched:?}")
	})?;
	undone.map_err(|e| format!("Undo of the typed text: {e}"))?;
	let mut want = before.clone();
	want[0].insert(0, "Typed. ".into());
	check(after == want, || {
		let lens = |p: &[Vec<String>]| p.iter().map(Vec::len).collect::<Vec<_>>();
		let first = after.first().and_then(|p| p.first());
		format!(
			"after typing the page holds {:?} items, first {first:?}; want {:?}",
			lens(&after),
			lens(&want)
		)
	})
}

/// A form feed and a line break pasted into a Notes shape are dropped as they come in: the shape shows what it
/// stores, on one line, and the text typed after it stores too.
fn editor_notes_shape_control_char(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::{Inline, shape_runs};
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	b.insert_at_cursor("Saved. ");
	v.flush();
	w.save_tab_to(&t, &c.docs.join("kept-shape.tns"))?;
	check(!t.dirty(), || "dirty right after Save".into())?;
	b.place_cursor(&b.end_iter());
	v.insert_shape(0).ok_or("no shape")?.insert_text("a\u{c}b\r\nc", &mut 0);
	b.insert(&mut b.end_iter(), " Typed after it.");
	v.flush();
	c.h.pump(300);
	close_dialogs(c);
	let n = stored_notes(&t)?;
	let shapes: Vec<String> = n
		.paragraphs
		.iter()
		.flat_map(|p| &p.items)
		.filter_map(|i| match i {
			Inline::Other(e) => shape_runs(e).map(|s| s.1.into_iter().map(|r| r.1).collect()),
			_ => None,
		})
		.collect();
	let text = n.plain_text();
	let dirty = t.dirty();
	drop((v, t));
	close_unsaved(c)?;
	check(shapes == ["ab c"] && text.contains("Typed after it.") && dirty, || {
		format!("shapes {shapes:?}, text {text:?}, dirty {dirty}")
	})
}

/// A stored answer with a CR line end (TI's writer stores CR as `&#13;`) opens unchanged: the box shows a LF, and a
/// flush with no edit leaves the tab clean and the answer as stored. Ctrl+Z has nothing to undo there.
fn editor_question_answer_stored_cr(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	use nspire_doc::apps::{Answer, QuestionEdit};
	let path = c.docs.join("kept-question-cr.tns");
	let mut doc = Document::open(&open_question_doc()?).map_err(|e| e.to_string())?;
	doc.apply(Edit::Question {
		pane: PANE,
		edit: QuestionEdit::Answer(Answer::Text("a\r\nb".into())),
	})
	.map_err(|e| e.to_string())?;
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let open = w.document_titles().len();
	w.open_computer_document(path.clone());
	c.wait("Question document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Question page", || t.question_view().is_some())?;
	let before = match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Question(q)) => format!("{:?}", q.response),
		other => format!("{other:?}"),
	};
	let v = t.question_view().ok_or("question")?;
	v.text.clone().ok_or("no text box")?.grab_focus();
	c.h.pump(100);
	c.h.xdotool(&["key", "ctrl+z"])?;
	c.h.pump(300);
	v.flush();
	c.h.pump(100);
	let after = match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Question(q)) => format!("{:?}", q.response),
		other => format!("{other:?}"),
	};
	let dirty = t.dirty();
	drop((v, t));
	close_unsaved(c)?;
	check(!dirty && after == before && before.contains("\\r"), || {
		format!("stored {before}, after a flush {after}, dirty {dirty}")
	})
}

/// A Notes paragraph whose stored text holds a CR (TI's writer stores it as `&#13;`) opens unchanged: a flush with no
/// edit leaves the tab clean and the text as stored.
fn editor_notes_stored_cr(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::{NotesEdit, Paragraph};
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::Notes {
		pane: PANE,
		edit: NotesEdit::SetParagraph {
			index: 0,
			paragraph: Paragraph::text("a\rb"),
		},
	})
	.map_err(|e| e.to_string())?;
	let text = |n: &nspire_doc::apps::Notes| format!("{:?}", n.paragraphs);
	let before = match doc.pane(PANE).and_then(|p| p.app()) {
		Ok(App::Notes(n)) => text(&n),
		other => return Err(format!("{other:?}")),
	};
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "kept-notes-cr.tns", &bytes, |t| t.notes_view().is_some())?;
	let tab = tab(c)?;
	let v = tab.notes_view().ok_or("notes")?;
	v.flush();
	let after = text(&stored_notes(&tab)?);
	let dirty = tab.dirty();
	drop((v, tab));
	close_unsaved(c)?;
	check(!dirty && after == before && before.contains("\\r"), || {
		format!("stored {before}, after a flush {after}, dirty {dirty}")
	})
}

/// The text in the entry line of the page shown, after `typed` was put there.
fn line(t: &DocTab, typed: Option<&str>) -> Option<String> {
	let calc = t.calc_view().map(|v| v.entry.clone());
	let entry = calc.or_else(|| t.graphs_view().map(|v| v.entry.clone()))?;
	typed.into_iter().for_each(|text| entry.set_text(text));
	Some(entry.text())
}

/// `text` typed on the middle one of three pages of `app` is there after each step on the pages and in them, after its
/// Undo and after its Redo, and on no other page. A whole entry of a Calculator is a step of its own when its page is
/// left: Undo takes it back.
fn line_kept(c: &Ctx, app: &NewApp, change: &dyn Fn(&DocTab), text: &str) -> Result<Vec<String>, String> {
	let w = &c.w;
	let page = |page| PageId { problem: 0, page };
	type Step<'a> = (&'a str, usize, &'a dyn Fn(&DocTab), Option<usize>);
	let delete = |t: &DocTab, p| assert!(t.apply(Edit::DeletePage { page: page(p) }));
	// From which page, and where the text is then.
	let steps: &[Step<'_>] = &[
		("leave the page", 0, &|_| (), Some(1)),
		("change this page", 1, change, Some(1)),
		("change another page", 2, change, Some(1)),
		("add a page before", 0, &|t| t.insert_page(), Some(2)),
		("move a page behind it", 0, &|t| t.move_page(page(0), page(2)), Some(0)),
		("move its page", 1, &|t| t.move_page(page(1), page(0)), Some(0)),
		("delete a page before", 0, &|t| delete(t, 0), Some(0)),
		("delete its page", 1, &|t| delete(t, 1), None),
	];
	let own_step = matches!(app, NewApp::Calculator) && nspire_math::parse(text).is_ok();
	let mut lost = Vec::new();
	for (name, from, act, after) in steps {
		for (when, keys) in [("done", 0), ("undone", 1), ("redone", 2)] {
			let t = w.new_document();
			(0..3).for_each(|_| t.insert_app(app.clone()));
			t.go_to(page(1));
			line(&t, Some(text)).ok_or("no entry line")?;
			t.go_to(page(*from));
			act(&t);
			["undo", "redo"][..keys].iter().for_each(|k| w.activate(k));
			let undone = (*name != "leave the page" || !own_step).then_some(1);
			let at = if keys == 1 { undone } else { *after };
			// The page shown first: a visit of the others stores what they hold.
			let shown = t.page().page;
			let pages = t.doc.borrow().problems().next().map_or(0, |p| p.page_count());
			for p in std::iter::once(shown).chain((0..pages).filter(|p| *p != shown)) {
				t.go_to(page(p));
				let now = line(&t, None).unwrap_or_default();
				if now != if Some(p) == at { text } else { "" } {
					lost.push(format!("{name}, {when}: page {} has {now:?}", p + 1));
				}
			}
			drop(t);
			close_unsaved(c)?;
		}
	}
	Ok(lost)
}

fn lines_kept(c: &Ctx, app: &NewApp, change: &dyn Fn(&DocTab), texts: &[&str]) -> Result<(), String> {
	let mut lost = Vec::new();
	for text in texts {
		lost.extend(line_kept(c, app, change, text)?);
	}
	check(lost.is_empty(), || {
		format!("{} of {texts:?}:\n{}", lost.len(), lost.join("\n"))
	})
}

/// Half an entry and a whole one, typed without Enter, stay on their Calculator page while the document is open.
fn editor_calc_line_kept(c: &Ctx) -> Result<(), String> {
	let change = |t: &DocTab| {
		let edit = nspire_doc::apps::CalculatorEdit::Push(nspire_doc::apps::HistoryEntry::new("1+1", "2"));
		let pane = t.active_pane();
		t.apply(Edit::Calculator { pane, edit });
	};
	lines_kept(c, &NewApp::Calculator, &change, &["5+", "5+3"])
}

/// The same for a function on a Graphs page.
fn editor_graphs_line_kept(c: &Ctx) -> Result<(), String> {
	let change = |t: &DocTab| {
		let edit = nspire_doc::apps::GraphsEdit::SetFunction {
			name: "f7".into(),
			expr: nspire_math::MathNode::int(7),
		};
		let pane = t.active_pane();
		t.apply(Edit::Graphs { pane, edit });
	};
	lines_kept(c, &NewApp::Graphs, &change, &["x+", "x+3"])
}

/// Every other kind of graph that the entry line takes: its rows, its fields and its initial conditions.
fn editor_graphs_kinds_kept(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let page = |page| PageId { problem: 0, page };
	let mut lost = Vec::new();
	for kind in [
		"parametric",
		"polar",
		"scatter-plot",
		"relation",
		"sequence",
		"sequence-custom",
		"template-ellipse",
		"diff-eq",
	] {
		let t = w.new_document();
		t.insert_app(NewApp::Notes);
		t.insert_app(NewApp::Graphs);
		let line = || {
			let v = t.graphs_view()?;
			let mut fields = Vec::new();
			let mut stack = vec![v.entry.parent()?.parent()?];
			while let Some(w) = stack.pop() {
				let mut child = w.first_child();
				while let Some(w) = child {
					child = w.next_sibling();
					match w.downcast::<gtk::Entry>() {
						Ok(e) => fields.push(e),
						Err(w) if w.get_visible() => stack.push(w),
						Err(_) => {}
					}
				}
			}
			Some((v, fields))
		};
		let texts = || {
			line().map(|(v, fields)| {
				let fields: Vec<_> = fields.iter().map(|f| f.text().to_string()).collect();
				(v.prompt.label(), v.entry.text(), v.entry2.text(), fields)
			})
		};
		WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&kind.to_variant())).map_err(|e| e.to_string())?;
		let (v, fields) = line().ok_or("no Graphs view")?;
		if kind != "template-ellipse" {
			v.entry.set_text("2+");
			if v.entry2.is_visible() {
				v.entry2.set_text("3+");
			}
		}
		fields
			.iter()
			.enumerate()
			.for_each(|(i, f)| f.set_text(&format!("{i}+")));
		let typed = texts();
		check(kind != "template-ellipse" || fields.len() == 4, || {
			format!("{kind}: {} fields", fields.len())
		})?;
		t.go_to(page(0));
		t.insert_page();
		t.go_to(page(2));
		if texts() != typed {
			lost.push(format!("{kind}: {:?}, not {typed:?}", texts()));
		}
		w.activate("undo");
		if texts() != typed {
			lost.push(format!("{kind}, undone: {:?}, not {typed:?}", texts()));
		}
		drop((v, fields, t));
		close_unsaved(c)?;
	}
	check(lost.is_empty(), || lost.join("\n"))
}

/// The rows of the 3D view.
fn editor_graphs_3d_line_kept(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	for (kind, rows) in [("function", 1), ("parametric", 3)] {
		let t = w.new_document();
		t.insert_app(NewApp::Notes);
		t.insert_app(NewApp::Graphs);
		for command in ["open", kind] {
			WidgetExt::activate_action(&w.win, "win.threed-menu", Some(&command.to_variant()))
				.map_err(|e| e.to_string())?;
		}
		let texts = || {
			let v = t.space_view()?;
			Some((v.prompts[0].label(), v.entries.each_ref().map(|e| e.text())))
		};
		let v = t.space_view().ok_or("no 3D view")?;
		v.entries[..rows].iter().for_each(|e| e.set_text("2+"));
		let typed = texts();
		t.go_to(PageId { problem: 0, page: 0 });
		t.insert_page();
		t.go_to(PageId { problem: 0, page: 2 });
		check(texts() == typed, || format!("{kind}: {:?}, not {typed:?}", texts()))?;
		w.activate("undo");
		check(texts() == typed, || {
			format!("{kind}, undone: {:?}, not {typed:?}", texts())
		})?;
		drop((v, t));
		close_unsaved(c)?;
	}
	Ok(())
}

/// The line of a Calculator that gets an application beside it, and one whose entry ended while its page was left.
fn editor_calc_line_beside(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	line(&t, Some("5+")).ok_or("no entry line")?;
	check(t.add_beside(NewApp::Notes, "Add", |_| Vec::new()), || "no Notes".into())?;
	// Its pane is the second one then, and the first again.
	t.swap_app();
	t.delete_app();
	check(line(&t, None).as_deref() == Some("5+"), || {
		format!("{:?}", line(&t, None))
	})?;
	line(&t, Some("6*7"));
	t.calc_view().ok_or("no Calculator")?.evaluate("6*7", false);
	t.insert_app(NewApp::Notes);
	c.wait("the result", || t.settled())?;
	c.h.pump(200);
	t.go_to(PageId { problem: 0, page: 0 });
	let v = t.calc_view().ok_or("no Calculator")?;
	check(v.rows().len() == 1 && v.entry.text().is_empty(), || {
		format!("{:?}, then {:?}", v.rows(), v.entry.text())
	})?;
	drop((v, t));
	close_unsaved(c)
}
