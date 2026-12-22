//! Edits that must keep the user's work: a long Calculator history edited, undone and saved entry by entry, and
//! pasted text in every field that stores with its page.

use super::*;
use nspire_doc::apps::{App, CalculatorEdit, HistoryEntry};

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("old_calc_long_history_edits", old_calc_long_history_edits),
	("old_program_paste_crlf", old_program_paste_crlf),
	("old_program_params_control_char", old_program_params_control_char),
	("old_question_answer_control_char", old_question_answer_control_char),
	(
		"old_paste_keeps_tab_and_private_chars",
		old_paste_keeps_tab_and_private_chars,
	),
	("old_graphs_table_hostile_values", old_graphs_table_hostile_values),
	("old_calc_char_result", old_calc_char_result),
	("old_lists_char_formula", old_lists_char_formula),
	("old_lists_char_dependent", old_lists_char_dependent),
	("old_lists_capture_odd_values", old_lists_capture_odd_values),
	("old_notes_many_image_refs", old_notes_many_image_refs),
	("old_lua_huge_string", old_lua_huge_string),
	("old_geometry_far_window", old_geometry_far_window),
	("old_lists_hostile_widths", old_lists_hostile_widths),
	("old_lists_wide_column", old_lists_wide_column),
	(
		"old_lists_insert_cell_in_formula_column",
		old_lists_insert_cell_in_formula_column,
	),
];

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn inputs(doc: &Document) -> Vec<String> {
	match doc.pane(PANE).and_then(|p| p.app()) {
		Ok(App::Calculator(c)) => c.entries.iter().map(|e| e.input.clone()).collect(),
		_ => Vec::new(),
	}
}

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

/// A 1500-entry history. Delete on the first shown row, Undo, Delete on a later row, Undo
/// and Redo, then Save: after each step the document holds exactly the expected entries, in order.
fn old_calc_long_history_edits(c: &Ctx) -> Result<(), String> {
	const N: usize = 1500;
	let mut doc = Document::new(NewApp::Calculator);
	for i in 0..N {
		doc.apply(Edit::Calculator {
			pane: PANE,
			edit: CalculatorEdit::Push(HistoryEntry::new(&format!("{i}+0"), &i.to_string())),
		})
		.map_err(|e| e.to_string())?;
	}
	let all = inputs(&doc);
	let path = c.docs.join("edge-history.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let w = &c.w;
	let open = w.document_titles().len();
	w.open_computer_document(path.clone());
	c.h.wait("opened", 120, || {
		w.document_titles().len() == open + 1 && w.current_tab().is_some_and(|t| t.calc_view().is_some())
	})?;
	let t = tab(c)?;
	let shown = |t: &DocTab| {
		t.calc_view()
			.map(|v| v.rows().into_iter().map(|(i, _)| i).collect::<Vec<_>>())
			.unwrap_or_default()
	};
	let held = |t: &DocTab| inputs(&t.doc.borrow());
	let without = |gone: &[usize]| -> Vec<String> {
		all.iter()
			.enumerate()
			.filter(|(i, _)| !gone.contains(i))
			.map(|(_, s)| s.clone())
			.collect()
	};
	check(shown(&t) == all, || {
		format!("{} rows shown, first {:?}", shown(&t).len(), shown(&t).first())
	})?;
	// Up past the oldest row stays on it.
	let v = t.calc_view().ok_or("calc view")?;
	v.entry.grab_focus();
	c.h.xdotool(&["key", "--repeat", "3100", "--delay", "1", "Up"])?;
	c.wait("first row selected", || v.selected() == Some(0))?;
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("deleted", || held(&t).len() == N - 1)?;
	check(held(&t) == without(&[0]), || {
		let h = held(&t);
		let lost: Vec<&String> = all.iter().filter(|s| !h.contains(s)).collect();
		format!("Delete on the first shown row ({}) removed {lost:?}", all[0])
	})?;
	drop(v);
	w.activate("undo");
	c.wait("undone", || held(&t).len() == N)?;
	check(held(&t) == all && shown(&t) == all, || {
		format!("after Undo: {} entries, {} rows", held(&t).len(), shown(&t).len())
	})?;
	// Undo rebuilt the view: the newest input row is four steps up (result, input, result, input).
	let v = t.calc_view().ok_or("calc view")?;
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Up", "Up", "Up", "Up"])?;
	c.wait("row selected", || v.selected() == Some(2 * N - 4))?;
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("deleted", || held(&t).len() == N - 1)?;
	drop(v);
	let expected = without(&[N - 2]);
	check(held(&t) == expected, || {
		"Delete on the newest row but one removed another entry".into()
	})?;
	w.activate("undo");
	c.wait("undone", || held(&t).len() == N)?;
	w.activate("redo");
	c.wait("redone", || held(&t).len() == N - 1)?;
	check(held(&t) == expected, || "Redo removed another entry".into())?;
	w.save_tab_to(&t, &path)?;
	let back = Document::open(&std::fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	check(inputs(&back) == expected, || {
		format!("the saved document holds {} entries", inputs(&back).len())
	})?;
	drop(t);
	close_unsaved(c)
}

/// A new program `ff` holding `Disp 1`, saved; `text` pasted after it and stored. The stored body and whether the
/// tab is dirty.
fn program_after(c: &Ctx, name: &str, params: Option<&str>, text: &str) -> Result<(String, bool), String> {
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
	w.save_tab_to(&t, &c.docs.join(name))?;
	check(!t.dirty(), || "dirty right after Save".into())?;
	if let Some(p) = params {
		let e = find_entry(v.root.upcast_ref()).ok_or("parameters entry")?;
		let mut at = 0;
		e.insert_text(p, &mut at);
	}
	b.insert_at_cursor(text);
	v.flush();
	c.h.pump(300);
	close_dialogs(c);
	let stored = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(App::Program(p)) => p.body.join("\n"),
		_ => String::new(),
	};
	let dirty = t.dirty();
	drop((v, t));
	close_unsaved(c)?;
	Ok((stored, dirty))
}

/// Lines pasted from a Windows file end in CR LF: the program keeps them. Before, `\r` stayed in each line, every
/// store was refused, the tab stayed clean and Close lost the lines without a question.
fn old_program_paste_crlf(c: &Ctx) -> Result<(), String> {
	let (stored, dirty) = program_after(c, "edge-crlf.tns", None, "\r\nDisp 2\r\nDisp 3")?;
	check(stored.contains("Disp 3") && dirty, || {
		format!("the program holds {stored:?}, dirty {dirty}")
	})
}

/// A form feed in the parameters field: the body typed after it is still stored.
fn old_program_params_control_char(c: &Ctx) -> Result<(), String> {
	let (stored, dirty) = program_after(c, "edge-params.tns", Some("a\u{c}b,\u{1}c"), "\nDisp 2")?;
	check(stored.contains("Disp 2") && dirty, || {
		format!("the program holds {stored:?}, dirty {dirty}")
	})
}

/// A self-check document with one open-response question (TI 6.3's form, as in the apps cases).
fn open_question_doc() -> Vec<u8> {
	let mut pkg = nspire_tns::Package::read(&nspire_tns::notes("", "x").unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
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
	e.set_xml(&xml, header).unwrap();
	pkg.write().unwrap()
}

/// A form feed pasted into an open-response answer: what is typed after it is still stored (or the tab says it is
/// not). Before, each store was refused and the saved tab stayed clean.
fn old_question_answer_control_char(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let path = c.docs.join("edge-question.tns");
	std::fs::write(&path, open_question_doc()).map_err(|e| e.to_string())?;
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
	check(stored.contains("Typed after it") || dirty, || {
		format!("the answer stored is {stored}, the tab is clean")
	})
}

/// Tab, line breaks and TI's private-use symbols pasted into Notes and a program are kept, as typed.
fn old_paste_keeps_tab_and_private_chars(c: &Ctx) -> Result<(), String> {
	let kept = "a\tb \u{F000}\u{F005}\u{F02F} \u{1D400}";
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	v.buffer().insert_at_cursor(&format!("{kept}\nsecond"));
	v.flush();
	let stored = stored_notes(&t).map(|n| n.plain_text()).unwrap_or_default();
	drop((v, t));
	close_unsaved(c)?;
	check(stored.contains(kept) && stored.contains("second"), || {
		format!("Notes stored {stored:?}")
	})?;
	let (body, _) = program_after(c, "edge-kept.tns", None, &format!("\nDisp \"{kept}\""))?;
	check(body.contains(kept), || format!("the program holds {body:?}"))
}

/// A Graphs page with `functions` graphs and a split-screen table, its start and step values replaced by `start` and
/// `step` as text in the stored XML.
fn graphs_table_doc(functions: usize, start: &str, step: &str) -> Result<Vec<u8>, String> {
	use nspire_doc::apps::GraphsEdit;
	let e = |e: nspire_doc::Error| e.to_string();
	let mut doc = Document::new(NewApp::Graphs);
	for i in 1..=functions {
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetFunction {
				name: format!("f{i}"),
				expr: nspire_math::parse(&format!("x+{i}")).map_err(|e| e.to_string())?,
			},
		})
		.map_err(e)?;
	}
	let app = doc.function_table_clip(PANE).map_err(e)?;
	doc.apply(Edit::PasteApp {
		pane: PaneId { pane: 1, ..PANE },
		app,
	})
	.map_err(e)?;
	doc.apply(Edit::SetLayout {
		page: PageId { problem: 0, page: 0 },
		layout: nspire_doc::Layout {
			code: 1,
			h1: 10_000,
			h2: 10_000,
			w1: 5_000,
			w2: 5_000,
		},
	})
	.map_err(e)?;
	let mut pkg = nspire_tns::Package::read(&doc.save().map_err(e)?).map_err(|e| e.to_string())?;
	let entry = pkg
		.entries
		.iter_mut()
		.find(|x| x.name == "Problem1.xml")
		.ok_or("Problem1.xml")?;
	let xml = entry.xml().map_err(|e| e.to_string())?;
	let swap = |xml: &str, local: &str, value: &str| -> Result<String, String> {
		let open = format!("{local}>");
		let at = xml.find(&open).ok_or(format!("no {local}"))? + open.len();
		let end = at + xml[at..].find('<').ok_or("no end")?;
		Ok(format!("{}{value}{}", &xml[..at], &xml[end..]))
	};
	let xml = swap(&xml, "defaultIndependantStartValue", start)?;
	let xml = swap(&xml, "defaultIndependantStepValue", step)?;
	let header = entry.cipher_header();
	entry.set_xml(&xml, header).map_err(|e| e.to_string())?;
	pkg.write().map_err(|e| e.to_string())
}

/// Split-screen tables from another tool: start and step at the ends of f64, subnormal, overflowing to infinity, or
/// not numbers; and a page with 150 graphs. Each opens with its table filled, and an edit stays quick.
fn old_graphs_table_hostile_values(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	for (n, (functions, start, step)) in [
		(2, "1.7976931348623157E308", "1.7976931348623157E308"),
		(2, "-1.7976931348623157E308", "1E308"),
		(2, "5E-324", "5E-324"),
		(2, "4.4E-323", "-4.9E-324"),
		(2, "NaN", "inf"),
		(2, "1E400", "-0"),
		(150, "0", "1"),
	]
	.into_iter()
	.enumerate()
	{
		let path = c.docs.join(format!("edge-table-{n}.tns"));
		std::fs::write(&path, graphs_table_doc(functions, start, step)?).map_err(|e| e.to_string())?;
		let open = w.document_titles().len();
		let t0 = CpuInstant::now();
		w.open_computer_document(path);
		c.h.wait("opened", 120, || {
			w.document_titles().len() == open + 1
				&& w.current_tab()
					.and_then(|t| t.tables().into_iter().next())
					.is_some_and(|v| v.texts().len() > 2)
		})?;
		let took = t0.elapsed();
		let t = tab(c)?;
		let rows = t.tables().first().map(|v| v.texts()).unwrap_or_default();
		let columns = rows.first().map_or(0, |r| r.split('|').count());
		drop(t);
		close_unsaved(c)?;
		check(took < Duration::from_secs(10) && rows.len() > 2, || {
			format!(
				"start {start}, step {step}, {functions} graphs: opened in {took:?} with {} rows",
				rows.len()
			)
		})?;
		eprintln!(
			"table {n}: {} rows, {columns} columns, {took:?}; row 2 {:?}",
			rows.len(),
			rows.get(2)
		);
	}
	Ok(())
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

/// `char(12)` evaluates to a character no document can hold. The entries typed with it and after it are stored, or
/// the tab says the work is not saved.
fn old_calc_char_result(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let path = c.docs.join("edge-char-calc.tns");
	w.save_tab_to(&t, &path)?;
	calc_type(c, "2+2", false)?;
	let first = calc_type(c, "char(12)", false).unwrap_or_else(|e| ("-".into(), e));
	let line = t.calc_view().map(|v| v.entry.text().to_string());
	let _ = c.h.shot("edge-char-calc.png");
	let second = calc_type(c, "1+1", false).unwrap_or_else(|e| ("-".into(), e));
	c.h.pump(300);
	close_dialogs(c);
	let held = calc_inputs(&t, t.active_pane());
	let dirty = t.dirty();
	let saved = w.save_tab_to(&t, &path);
	let back = std::fs::read(&path)
		.ok()
		.and_then(|b| Document::open(&b).ok())
		.map(|d| inputs(&d))
		.unwrap_or_default();
	drop(t);
	close_unsaved(c)?;
	check(back == ["2+2", "char(12)", "1+1"] || (dirty && saved.is_err()), || {
		format!(
			"rows {first:?} {second:?}, entry line {line:?}; the tab holds {held:?}, dirty {dirty}; Save gave {saved:?}, the file holds {back:?}"
		)
	})
}

/// The same on a Lists page: 7 in A1, `=char(12)` in A2, then 5 in B1. The formula is plain text and must stay.
fn old_lists_char_formula(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists", || t.lists_view().is_some())?;
	let path = c.docs.join("edge-char-lists.tns");
	w.save_tab_to(&t, &path)?;
	focus_main(c)?;
	type_keys(c, "7\r")?;
	c.wait("A1", || lists_cells(&t).len() == 1)?;
	type_keys(c, "=char(12)\r")?;
	c.h.pump(3000);
	let _ = c.h.shot("edge-char-lists.png");
	let view = |t: &DocTab| {
		t.lists_view()
			.map(|v| {
				let s = v.sheet();
				s.columns
					.iter()
					.enumerate()
					.flat_map(|(i, c)| {
						c.cells
							.iter()
							.map(move |x| (i, x.row, x.formula.clone(), x.data.clone()))
					})
					.collect::<Vec<_>>()
			})
			.unwrap_or_default()
	};
	let after_char = view(&t);
	close_dialogs(c);
	focus_main(c)?;
	c.h.xdotool(&["key", "Right", "Up", "Up"])?;
	type_keys(c, "5\r")?;
	c.h.pump(3000);
	let now = view(&t);
	close_dialogs(c);
	let held = lists_cells(&t);
	let dirty = t.dirty();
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
	let want = |h: &[(usize, u32, String)]| {
		h.iter().any(|x| x.0 == 0 && x.1 == 2 && x.2 == "=char(12)")
			&& h.iter().any(|x| x.0 == 1 && x.1 == 1 && x.2 == "5")
	};
	check(want(&held) && back == Some(3), || {
		format!(
			"the view held {after_char:?} after the char cell, then {now:?}; the page holds {held:?}, dirty {dirty}, Save gave {saved:?}, \
			 the file holds {back:?} cells"
		)
	})
}

/// Opens `bytes` as `name`; the time until `ready` holds.
fn open_timed(
	c: &Ctx,
	name: &str,
	bytes: &[u8],
	ready: impl Fn(&DocTab) -> bool,
) -> Result<std::time::Duration, String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join(name);
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	let start = CpuInstant::now();
	w.open_computer_document(path);
	c.h.wait("opened", 300, || {
		w.document_titles().len() == open + 1 && w.current_tab().is_some_and(|t| ready(&t))
	})?;
	Ok(start.elapsed())
}

/// A Notes page that names one 4 × 4 image 20 000 times opens in seconds, as a 1500-entry history does.
fn old_notes_many_image_refs(c: &Ctx) -> Result<(), String> {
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
	doc.apply(Edit::Notes {
		pane: PANE,
		edit: NotesEdit::SetParagraph {
			index: 0,
			paragraph: Paragraph::new(vec![Inline::Image(ImageRef::new(&name, 4, 4)); REFS]),
		},
	})
	.map_err(|e| e.to_string())?;
	let bytes = doc.save().map_err(|e| e.to_string())?;
	let took = open_timed(c, "edge-image-refs.tns", &bytes, |t| t.notes_view().is_some())?;
	let shown =
		c.w.current_tab()
			.and_then(|t| t.notes_view())
			.map(|v| v.pictures().len());
	// The window answers again once the page is built.
	let t = CpuInstant::now();
	c.wait("a turn", || true)?;
	let turn = t.elapsed();
	close_unsaved(c)?;
	check(took + turn < std::time::Duration::from_secs(10), || {
		format!("{REFS} references opened in {took:?}, next turn {turn:?}, {shown:?} pictures")
	})
}

/// A Lua `on.paint` that draws a 50-million-character string, the third trigger of the slow paint: the window keeps
/// answering.
fn old_lua_huge_string(c: &Ctx) -> Result<(), String> {
	let source = "function on.paint(gc) gc:drawString(string.rep('x', 5e7), 0, 0) end\n";
	let bytes = Document::new(NewApp::Lua { source: source.into() })
		.save()
		.map_err(|e| e.to_string())?;
	let took = open_timed(c, "edge-lua-string.tns", &bytes, |_| true)?;
	let (start, mut blocked) = (std::time::Instant::now(), std::time::Duration::ZERO);
	while start.elapsed() < std::time::Duration::from_secs(5) {
		let t = CpuInstant::now();
		c.wait("a turn", || true)?;
		if t.elapsed() > std::time::Duration::from_millis(100) {
			blocked += t.elapsed();
		}
	}
	let _ = c.h.shot("edge-lua-string.png");
	close_unsaved(c)?;
	check(blocked < std::time::Duration::from_millis(2000), || {
		format!("opened in {took:?}, then the main loop was blocked {blocked:?} of 5 s")
	})
}

/// A Geometry page whose analytic window runs from 10^17 to 10^17 + 96 with a tick step of 2. Each tick position is
/// past 2^53, so `k + 1.0 == k`: the page must still draw and the window keep answering.
fn old_geometry_far_window(c: &Ctx) -> Result<(), String> {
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
			eprintln!("old_geometry_far_window: the window stopped answering while it drew the page");
			std::process::exit(1);
		}
	});
	let run = || -> Result<std::time::Duration, String> {
		let took = open_timed(c, "edge-far-window.tns", &bytes, |t| t.geometry_view().is_some())?;
		for _ in 0..10 {
			c.h.pump(100);
		}
		let _ = c.h.shot("edge-far-window.png");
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

/// Insert ▸ Insert Cell is grey on a column with a column formula (`model::enabled`, "lists-insert-cell"). The
/// right-click menu's Insert Cell runs `ListsView::insert` with no such rule: it must leave the page as the grey
/// main-menu item does.
fn old_lists_insert_cell_in_formula_column(c: &Ctx) -> Result<(), String> {
	use nspire_desktop::model::lists::{Pos, Selection};
	use nspire_doc::apps::{Cell, ListsEdit};
	let mut doc = Document::new(NewApp::Lists);
	let mut edits = vec![ListsEdit::SetColumnFormula {
		column: 0,
		formula: Some("=seq(n,n,1,5)".into()),
	}];
	edits.extend((1..=5u32).map(|row| ListsEdit::SetCell {
		column: 0,
		cell: Cell {
			row,
			formula: row.to_string(),
			data: row.to_string(),
		},
	}));
	for edit in edits {
		doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "edge-insert-cell.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(0, 2)));
	c.h.pump(100);
	let grey = !nspire_desktop::ui::lists::enabled(Some(v.clone())).any(|(a, on)| a == "lists-insert-cell" && on);
	let before = t
		.doc
		.borrow()
		.pane(t.active_pane())
		.map(|p| p.element().to_xml())
		.map_err(|e| e.to_string())?;
	v.insert();
	c.h.pump(500);
	close_dialogs(c);
	let after = t
		.doc
		.borrow()
		.pane(t.active_pane())
		.map(|p| p.element().to_xml())
		.map_err(|e| e.to_string())?;
	let undo = t.doc.borrow().can_undo();
	drop((v, t));
	close_unsaved(c)?;
	check(!grey || before == after, || {
		format!("Insert Cell is grey on A2 but the right-click's insert changed the page (undo step: {undo})")
	})
}

/// Column widths a document can store but TI never writes, u32::MAX on A and 0 on B: the page opens, a cell of
/// each column takes an edit, and Resize Column Width on A stores a width TI allows.
fn old_lists_hostile_widths(c: &Ctx) -> Result<(), String> {
	lists_widths(c, "4294967295")
}

/// The same with 1 000 000 on A, a width that draws without overflow.
fn old_lists_wide_column(c: &Ctx) -> Result<(), String> {
	lists_widths(c, "1000000")
}

fn lists_widths(c: &Ctx, a: &str) -> Result<(), String> {
	use nspire_desktop::model::lists::{Pos, Selection};
	use nspire_doc::apps::{Cell, ListsEdit};
	let mut doc = Document::new(NewApp::Lists);
	for column in 0..3 {
		let cell = Cell {
			row: 1,
			formula: (column + 1).to_string(),
			data: (column + 1).to_string(),
		};
		doc.apply(Edit::Lists {
			pane: PANE,
			edit: ListsEdit::SetCell { column, cell },
		})
		.map_err(|e| e.to_string())?;
	}
	let mut pkg = nspire_tns::Package::read(&doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.ok_or("Problem1.xml")?;
	let xml = e.xml().map_err(|e| e.to_string())?;
	let mut parts = xml.split("<tb:columnWidth>");
	let mut out = parts.next().ok_or("no columns")?.to_owned();
	for (i, p) in parts.enumerate() {
		let rest = p.split_once("</tb:columnWidth>").ok_or("columnWidth")?.1;
		let w = match i {
			0 => a.to_owned(),
			1 => "0".to_owned(),
			_ => p.split_once("</tb:columnWidth>").ok_or("columnWidth")?.0.to_owned(),
		};
		out.push_str(&format!("<tb:columnWidth>{w}</tb:columnWidth>{rest}"));
	}
	check(out.contains(&format!("<tb:columnWidth>{a}<")), || {
		"no width changed".into()
	})?;
	let header = e.cipher_header();
	e.set_xml(&out, header).map_err(|e| e.to_string())?;
	let bytes = pkg.write().map_err(|e| e.to_string())?;
	let took = open_timed(c, "edge-widths.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	for col in [0, 1] {
		v.select(Selection::at(Pos::new(col, 1)));
		v.begin_edit(None);
		c.h.pump(200);
		v.end_edit(false);
	}
	v.select(Selection::at(Pos::new(0, 1)));
	v.menu("resize-width");
	c.h.pump(100);
	focus_main(c)?;
	c.h.xdotool(&["key", "Left", "Return"])?;
	c.h.pump(300);
	close_dialogs(c);
	let _ = c.h.shot("edge-widths.png");
	let widths = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns.iter().take(3).map(|c| c.width).collect::<Vec<_>>(),
		_ => Vec::new(),
	};
	drop((v, t));
	close_unsaved(c)?;
	check(
		took < std::time::Duration::from_secs(10) && widths.first().is_some_and(|w| (1..=320).contains(w)),
		|| format!("opened in {took:?}; widths after Resize Column Width {widths:?}"),
	)
}

/// A1 holds `=char(b1)` and B1 65. Typing 12 into B1, a plain number, makes A1's value a character no document can
/// hold: B1's 12 is stored all the same, or the tab says it is not saved.
fn old_lists_char_dependent(c: &Ctx) -> Result<(), String> {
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
	let path = c.docs.join("edge-char-dependent.tns");
	w.save_tab_to(&t, &path)?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(nspire_desktop::model::lists::Selection::at(
		nspire_desktop::model::lists::Pos::new(1, 1),
	));
	focus_main(c)?;
	type_keys(c, "12\r")?;
	c.h.pump(3000);
	let _ = c.h.shot("edge-char-dependent.png");
	close_dialogs(c);
	let held = lists_cells(&t);
	let dirty = t.dirty();
	drop((v, t));
	close_unsaved(c)?;
	check(
		held.iter().any(|x| x.0 == 1 && x.1 == 1 && x.2 == "12") || dirty,
		|| format!("B1's 12 is not stored and the tab is clean: the page holds {held:?}"),
	)?;
	check(held.iter().any(|x| x.0 == 1 && x.1 == 1 && x.2 == "12"), || {
		format!("B1's 12 is not stored (the tab says unsaved): the page holds {held:?}")
	})
}

/// Data Capture ▸ Automatic of `v` on a Lists page, then `v` set on the Calculator page to a list and to `char(12)`,
/// then to 7: each value the column records is stored, the 7 after the others too.
fn old_lists_capture_odd_values(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "v:=1", false)?;
	t.insert_page();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	activate_with(c, "lists-menu", "capture:1")?;
	c.h.pump(50);
	type_keys(c, "v\r")?;
	let column = |t: &DocTab| match t.doc.borrow().pane(pane(0, 1, 0)).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns[0].cells.iter().map(|x| x.data.clone()).collect::<Vec<_>>(),
		_ => Vec::new(),
	};
	c.wait("v recorded", || column(&t) == ["1"])
		.map_err(|e| format!("{e}: {:?}", column(&t)))?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Calculator again", || t.calc_view().is_some())?;
	let mut rows = Vec::new();
	for e in ["v:={2,3}", "v:=char(12)", "v:=7"] {
		close_dialogs(c);
		// A refused entry stays on the entry line.
		if let Some(v) = t.calc_view() {
			v.entry.set_text("");
		}
		rows.push(calc_type(c, e, false).map(|r| r.1).unwrap_or_else(|e| e));
	}
	c.h.pump(500);
	let _ = c.h.shot("edge-capture-odd.png");
	close_dialogs(c);
	let got = column(&t);
	let inputs = calc_inputs(&t, pane(0, 0, 0));
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	check(
		got.last().is_some_and(|v| v == "7") && inputs.iter().any(|i| i == "v:=7"),
		|| format!("the column holds {got:?}; Calculator rows {rows:?}, stored inputs {inputs:?}"),
	)
}
