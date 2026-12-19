//! The Program Editor and TI-Basic runs in the Calculator.

use super::*;

/// New program from the page list, Check Syntax & Store with TI's message at the line, Run into a Calculator,
/// `Disp` lines in the history, the `Request` dialog and Break.
pub fn editor_program(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	focus_main(c)?;
	c.h.xdotool(&["key", "9"])?;
	let (dlg, text) = c.h.dialog("New", 10)?;
	check(text.contains("Library Access:"), || text.clone())?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("2x");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	let text = c.h.answer("Input Error", "OK")?;
	check(text.contains("Name is invalid"), || text.clone())?;
	w.activate("insert-program");
	let (dlg, _) = c.h.dialog("New", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("squares");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("Program Editor", || t.program_view().0.is_some())?;
	let v = t.program_view().0.ok_or("program")?;
	let all = texts(v.root.upcast_ref()).join("\n");
	// Stored at once, as TI does: no `*`, and the variable exists.
	check(
		!all.contains("*squares") && t.doc.borrow().problem(0).is_ok_and(|p| p.variable("squares").is_some()),
		|| all.clone(),
	)?;
	check(all.contains("<b>squares</b>(") && all.contains("EndPrgm"), || {
		all.clone()
	})?;
	v.buffer().set_text("For k,1,3\nDisp k^2\nEndWhile");
	w.activate("program-store");
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("Expected EndFor"), || text.clone())?;
	let b = v.buffer();
	check(b.iter_at_mark(&b.get_insert()).line() == 2, || {
		"cursor on the EndWhile line".into()
	})?;
	// Typed with real keys: Enter indents inside the block.
	b.set_text("For k,1,3");
	b.place_cursor(&b.end_iter());
	v.view.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.h.xdotool(&["type", "--delay", "20", "Disp k"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.h.xdotool(&["type", "--delay", "20", "EndFor"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("typed lines", || v.body().len() == 4)?;
	check(v.body() == ["For k,1,3", "  Disp k", "EndFor", ""], || {
		format!("{:?}", v.body())
	})?;
	// TI's colours: `For` a statement word, `k` a name.
	let tags_at = |line, offset| {
		let b = v.buffer();
		b.iter_at_line_offset(line, offset)
			.map(|i| {
				i.tags()
					.iter()
					.filter_map(|t| t.name())
					.map(|n| n.to_string())
					.collect::<Vec<_>>()
			})
			.unwrap_or_default()
	};
	check(tags_at(0, 0) == ["word"] && tags_at(0, 4) == ["name"], || {
		format!("{:?} {:?}", tags_at(0, 0), tags_at(0, 4))
	})?;
	// Only edited lines are coloured again: pasted lines get their colours, an edit inside a string stays a string.
	let b = v.buffer();
	b.insert(&mut b.end_iter(), "Disp \"a=b\"\n©note");
	b.insert(&mut b.iter_at_line_offset(3, 7).ok_or("line 3")?, "If");
	check(
		tags_at(0, 0) == ["word"]
			&& tags_at(3, 0) == ["word"]
			&& tags_at(3, 7) == ["string"]
			&& tags_at(3, 10) == ["string"]
			&& tags_at(4, 1) == ["comment"]
			&& tags_at(4, 4) == ["comment"],
		|| {
			format!(
				"{:?} {:?} {:?} {:?}",
				tags_at(3, 0),
				tags_at(3, 7),
				tags_at(4, 1),
				tags_at(4, 4)
			)
		},
	)?;
	b.delete(&mut b.iter_at_line(3).ok_or("line 3")?, &mut b.end_iter());
	check(v.body() == ["For k,1,3", "  Disp k", "EndFor", ""], || {
		format!("{:?}", v.body())
	})?;
	// TI's counter: caret line / body lines.
	let all = texts(v.root.upcast_ref()).join("\n");
	check(all.contains("4/4"), || all.clone())?;
	w.activate("program-store");
	c.wait("stored", || {
		t.doc.borrow().problem(0).is_ok_and(|p| {
			p.variable("squares")
				.and_then(|v| v.body_lines())
				.is_some_and(|b| b.len() == 4)
		})
	})?;
	c.h.shot("60-program-editor.png")?;
	w.activate("program-run");
	c.wait("Calculator with the call", || {
		t.calc_view().is_some_and(|v| v.entry.text().contains("squares()"))
	})?;
	let calc = t.calc_view().ok_or("calculator")?;
	calc.entry.emit_activate();
	c.h.wait("run", 40, || calc_rows(c).len() == 1)?;
	let r = calc_rows(c).pop().map(|r| r.1).unwrap_or_default();
	check(r == "Done", || r.clone())?;
	// Disp lines: saved with the entry as TI saves them, shown above Done.
	let shown = calc_output(&t);
	check(shown == ["1", "2", "3"], || format!("{shown:?}"))?;
	let all = texts(t.calc_view().ok_or("calculator")?.root.upcast_ref()).join("\n");
	check(all.contains("1\n2\n3"), || all.clone())?;
	// DispAt rewrites its line of the run's output (the reference guide's z()).
	calc_type(
		c,
		"Define dz()=Prgm:For n,1,2:DispAt 1,\"N:\",n:Disp \"Hello\":EndFor:EndPrgm",
		false,
	)?;
	calc_type(c, "dz()", false)?;
	let shown = calc_output(&t);
	check(shown == ["N:\u{2009}2", "Hello", "Hello"], || format!("{shown:?}"))?;
	c.h.shot("63-program-dispat.png")?;
	// Request asks in a dialog; the answer is stored.
	let entry = t.calc_view().ok_or("calculator")?.entry.clone();
	entry.set_text("Request \"Width\",wd");
	entry.emit_activate();
	let (dlg, text) = c.h.dialog("Request", 20)?;
	check(text.contains("Width"), || text.clone())?;
	find_entry(dlg.upcast_ref()).ok_or("answer")?.set_text("7");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("stored answer", || {
		t.doc
			.borrow()
			.problem(0)
			.is_ok_and(|p| p.variable("wd").is_some_and(|v| v.value == "7"))
	})?;
	// TI shows and saves the echo left-aligned (sp:left 1).
	c.wait("echo", || calc_output(&t) == ["Width 7"])?;
	let left = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Calculator(c)) => c.entries.last().is_some_and(|e| e.left),
		_ => false,
	};
	check(left, || "echo saved left-aligned".into())?;
	c.h.pump(200);
	c.h.shot("67-program-echo.png")?;
	// Break (Esc) stops an endless loop.
	calc_type(c, "Define spin()=Prgm:Loop:EndLoop:EndPrgm", false)?;
	let rows = calc_rows(c).len();
	let entry = t.calc_view().ok_or("calculator")?.entry.clone();
	entry.set_text("spin()");
	entry.emit_activate();
	c.h.pump(300);
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.h.wait("Break", 20, || calc_rows(c).len() == rows + 1)?;
	let r = calc_rows(c).pop().map(|r| r.1).unwrap_or_default();
	check(r == "Error: Break", || r.clone())?;
	// F12, TI's Break on a computer, works in a program's dialog: a Text in an endless loop stops.
	calc_type(
		c,
		"Define nag()=Prgm:Loop:Text \"hi \"&mid(string(2^2000),1,600):EndLoop:EndPrgm",
		false,
	)?;
	let rows = calc_rows(c).len();
	let entry = t.calc_view().ok_or("calculator")?.entry.clone();
	entry.set_text("nag()");
	entry.emit_activate();
	let (dialog, text) = c.h.dialog("Text", 20)?;
	check(text.contains("hi"), || text.clone())?;
	c.h.shot("64-program-text-dialog.png")?;
	c.h.focus(&dialog)?;
	c.h.pump(100);
	c.h.xdotool(&["key", "F12"])?;
	c.h.wait("Break from the dialog", 20, || calc_rows(c).len() == rows + 1)?;
	let r = calc_rows(c).pop().map(|r| r.1).unwrap_or_default();
	check(r == "Error: Break", || r.clone())?;
	// The broken dialog's text is not added to the history.
	let shown = calc_output(&t);
	check(shown.is_empty(), || format!("{shown:?}"))?;
	c.h.shot("61-program-run.png")?;
	close_unsaved(c)
}

/// `getKey(1)` gets the keys typed in the Calculator by TI's names; once the program asked for a key, Esc is its
/// `"esc"` and F12 breaks.
pub fn editor_program_keys(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	focus_main(c)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "Define kk()=Prgm:Loop:Disp getKey(1):EndLoop:EndPrgm", false)?;
	let rows = calc_rows(c).len();
	let entry = t.calc_view().ok_or("calculator")?.entry.clone();
	entry.set_text("kk()");
	entry.emit_activate();
	c.h.pump(300);
	focus_main(c)?;
	c.h.xdotool(&[
		"key", "--delay", "80", "a", "shift+b", "Escape", "Return", "F5", "Up", "Down", "7",
	])?;
	c.h.pump(600);
	check(t.calc_view().is_some_and(|v| v.busy()), || {
		"Esc does not break a program that reads keys".into()
	})?;
	c.h.xdotool(&["key", "F12"])?;
	c.h.wait("Break", 20, || calc_rows(c).len() == rows + 1)?;
	let r = calc_rows(c).pop().map(|r| r.1).unwrap_or_default();
	check(r == "Error: Break", || r.clone())?;
	let shown = calc_output(&t);
	check(shown == ["a", "B", "esc", "enter", "down", "7"], || {
		format!("{shown:?}")
	})?;
	check(entry.text().is_empty(), || entry.text().to_string())?;
	c.h.shot("65-program-getkey.png")?;
	// A Func that asks is refused at Define, as TI does.
	let (_, r) = calc_type(c, "Define wf()=Func:Wait 1:Return 1:EndFunc", false)?;
	check(r == "Error: Invalid in a function or current expression", || r.clone())?;
	// Defect row 58: a long Disp line is shown cut and saved whole; a long Text prompt is cut in its dialog.
	// The long texts are digits of 2^5000 and 2^20000 from the CAS.
	let cas = giac("editor_program_keys");
	calc_type(c, "Define lng()=Prgm:Disp mid(string(2^5000),1,1500):EndPrgm", false)?;
	calc_type(c, "lng()", false)?;
	let cut = |text: &str, n: usize| text.lines().any(|l| l.chars().count() == n + 1 && l.ends_with('…'));
	let all = texts(t.calc_view().ok_or("calculator")?.root.upcast_ref()).join("\n");
	check(!cas || cut(&all, nspire_basic::LINE_CHARS), || all.clone())?;
	let saved = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Calculator(c)) => c.entries.last().and_then(|e| e.output.clone()),
		_ => None,
	};
	check(!cas || saved.is_some_and(|s| s.len() > 1500), || "saved whole".into())?;
	// Fractions and lists are saved as TI's templates and read back as linear text.
	calc_type(c, "Disp 1/3,{1,2}", false)?;
	let shown = calc_output(&t);
	check(shown == ["1/3\u{2009}{1,2}"], || format!("{shown:?}"))?;
	let saved = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Calculator(c)) => c.entries.last().and_then(|e| e.output.clone()),
		_ => None,
	};
	check(
		saved
			.as_deref()
			.is_some_and(|s| s.contains("0fraction") && s.contains("0list")),
		|| format!("{saved:?}"),
	)?;
	c.h.pump(300);
	c.h.shot("66-program-long-line.png")?;
	if cas {
		entry.set_text("Text mid(string(2^20000),1,5000)");
		entry.emit_activate();
		let (dlg, text) = c.h.dialog("Text", 30)?;
		check(cut(&text, 4000), || format!("{} chars", text.chars().count()))?;
		common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
		c.h.wait("Text done", 20, || !t.calc_view().is_some_and(|v| v.busy()))?;
	}
	// Check Syntax & Store refuses a Func that waits, at the line, as TI's Define does.
	c.w.activate("insert-program");
	let (dlg, _) = c.h.dialog("New", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("wf2");
	find_dropdown(dlg.upcast_ref()).ok_or("type")?.set_selected(1);
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("Function Editor", || t.program_view().0.is_some())?;
	let v = t.program_view().0.ok_or("program")?;
	v.buffer().set_text("Disp 1\nWait 1\nReturn 1");
	c.w.activate("program-store");
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("Invalid in a function"), || text.clone())?;
	let b = v.buffer();
	check(b.iter_at_mark(&b.get_insert()).line() == 1, || {
		"cursor on the Wait line".into()
	})?;
	close_unsaved(c)
}

/// Actions ▸ Find, Find and Replace, Go to Line, Change Library Access and Rename in the Program Editor.
pub fn editor_program_actions(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	w.activate("insert-program");
	let (dlg, _) = c.h.dialog("New", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("acts");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("Program Editor", || t.program_view().0.is_some())?;
	let v = t.program_view().0.ok_or("program")?;
	let b = v.buffer();
	b.set_text("Disp 1\nDISP 2\nLocal a\nDisp 3");
	b.place_cursor(&b.start_iter());
	let selected = |b: &gtk::TextBuffer| {
		b.selection_bounds()
			.map(|(s, e)| (s.line(), s.line_offset(), b.text(&s, &e, false).to_string()))
	};
	let ok = |dlg: &gtk::Window, label: &str| -> Result<(), String> {
		common::find_button(dlg.upcast_ref(), label)
			.ok_or(label.to_owned())?
			.emit_clicked();
		Ok(())
	};
	// Find goes on from the caret and ignores case.
	w.activate("program-find");
	let (dlg, text) = c.h.dialog("Find", 10)?;
	check(text.contains("Find:"), || text.clone())?;
	find_entry(dlg.upcast_ref()).ok_or("find entry")?.set_text("disp");
	c.h.shot("68-program-find.png")?;
	ok(&dlg, "OK")?;
	c.wait("first match", || selected(&b) == Some((0, 0, "Disp".into())))?;
	w.activate("program-find");
	let (dlg, _) = c.h.dialog("Find", 10)?;
	ok(&dlg, "OK")?;
	c.wait("second match", || selected(&b) == Some((1, 0, "DISP".into())))?;
	w.activate("program-find");
	let (dlg, _) = c.h.dialog("Find", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("find entry")?.set_text("nowhere");
	ok(&dlg, "OK")?;
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("The text was not found"), || text.clone())?;
	// Replace puts the new text over the match Find selected; Replace All in every place.
	w.activate("program-replace");
	let (dlg, text) = c.h.dialog("Find and Replace", 10)?;
	check(text.contains("Replace:"), || text.clone())?;
	let fields = entries(dlg.upcast_ref());
	fields.get(1).ok_or("replace entry")?.set_text("Text");
	ok(&dlg, "Replace")?;
	c.wait("replaced once", || {
		v.body() == ["Disp 1", "Text 2", "Local a", "Disp 3"]
	})?;
	w.activate("program-replace");
	let (dlg, _) = c.h.dialog("Find and Replace", 10)?;
	let fields = entries(dlg.upcast_ref());
	fields.first().ok_or("find entry")?.set_text("disp");
	fields.get(1).ok_or("replace entry")?.set_text("Text");
	ok(&dlg, "Replace All")?;
	c.wait("replaced", || v.body() == ["Text 1", "Text 2", "Local a", "Text 3"])?;
	// Go to Line puts the caret at the start of the line.
	w.activate("program-line");
	let (dlg, text) = c.h.dialog("Go to Line", 10)?;
	check(text.contains("Line Number:"), || text.clone())?;
	find_entry(dlg.upcast_ref()).ok_or("line entry")?.set_text("3");
	ok(&dlg, "OK")?;
	c.wait("line 3", || b.iter_at_mark(&b.get_insert()).line() == 2)?;
	// The shortcut, with a real key.
	v.view.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+g"])?;
	let (dlg, _) = c.h.dialog("Go to Line", 10)?;
	ok(&dlg, "Cancel")?;
	// Change Library Access marks the program to store again.
	let program = || match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Program(p)) => Some(p),
		_ => None,
	};
	w.activate("program-access");
	let (dlg, _) = c.h.dialog("Change Library Access", 10)?;
	find_dropdown(dlg.upcast_ref()).ok_or("access")?.set_selected(2);
	ok(&dlg, "OK")?;
	c.wait("LibPub", || {
		program().is_some_and(|p| p.access == Some(nspire_math::LibraryAccess::Public) && p.dirty)
	})?;
	c.wait("Define line", || {
		t.program_view()
			.0
			.is_some_and(|v| texts(v.root.upcast_ref()).join("\n").contains("Define LibPub "))
	})?;
	// Rename checks the text before it stores it under the new name.
	let v = t.program_view().0.ok_or("program")?;
	v.buffer().set_text("For k,1,3");
	w.activate("program-rename");
	let (dlg, _) = c.h.dialog("Rename", 10)?;
	entries(dlg.upcast_ref())
		.get(1)
		.ok_or("rename entry")?
		.set_text("acts2");
	ok(&dlg, "OK")?;
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("EndFor"), || text.clone())?;
	check(program().is_some_and(|p| p.name == "acts"), || "not renamed".into())?;
	v.buffer().set_text("Text 1\nText 2\nLocal a\nText 3");
	// Rename stores the program under the new name and drops the old variable.
	w.activate("program-rename");
	let (dlg, text) = c.h.dialog("Rename", 10)?;
	check(text.contains("Rename As:"), || text.clone())?;
	ok(&dlg, "OK")?;
	let text = c.h.answer("Input Error", "OK")?;
	check(text.contains("\"Rename As\" field is empty"), || text.clone())?;
	w.activate("program-rename");
	let (dlg, _) = c.h.dialog("Rename", 10)?;
	entries(dlg.upcast_ref())
		.get(1)
		.ok_or("rename entry")?
		.set_text("acts2");
	c.h.shot("69-program-rename.png")?;
	ok(&dlg, "OK")?;
	let vars = |n: &str| t.doc.borrow().problem(0).is_ok_and(|p| p.variable(n).is_some());
	c.wait("renamed", || vars("acts2") && !vars("acts"))?;
	check(program().is_some_and(|p| p.name == "acts2" && !p.dirty), || {
		"renamed program".into()
	})?;
	close_unsaved(c)
}

/// The entries of a dialog, in order.
fn entries(w: &gtk::Widget) -> Vec<gtk::Entry> {
	let mut out = Vec::new();
	let mut c = w.first_child();
	while let Some(ch) = c {
		match ch.downcast_ref::<gtk::Entry>() {
			Some(e) => out.push(e.clone()),
			None => out.extend(entries(&ch)),
		}
		c = ch.next_sibling();
	}
	out
}

/// Closes the current document without saving: a dirty one left open would ask first when a later case closes
/// the window.
fn close_unsaved(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || c.w.document_titles().len() + 1 == open)
}

/// The output lines of the newest entry in the page's Calculator.
fn calc_output(t: &DocTab) -> Vec<String> {
	match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Calculator(c)) => c
			.entries
			.last()
			.and_then(|e| e.output.as_deref())
			.map(nspire_basic::output_lines)
			.unwrap_or_default(),
		_ => Vec::new(),
	}
}

/// A library document in MyLib: after Tools ▸ Refresh Libraries, `zzlibtest\sq(4)` runs in any document.
pub fn editor_program_library(c: &Ctx) -> Result<(), String> {
	use nspire_doc::sym::{FLAG_LIB_PUBLIC, VarKind, Variable};
	let mut lib = Document::new(NewApp::Calculator);
	let variable = Variable {
		flags: FLAG_LIB_PUBLIC,
		params: Some("x".into()),
		..Variable::new("sq", VarKind::Function, "x*x")
	};
	lib.apply(Edit::SetVariable { problem: 0, variable })
		.map_err(|e| e.to_string())?;
	// Only inside the harness's scratch home, never a real MyLib folder.
	let dir = nspire_desktop::libraries::folder();
	check(
		dir.starts_with(&c.h.home) && std::env::var_os("NSPIRE_GUI_CHILD").is_some(),
		|| format!("{} is outside the scratch home", dir.display()),
	)?;
	let file = dir.join("zzlibtest.tns");
	check(!file.exists(), || format!("{} exists", file.display()))?;
	std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
	std::fs::write(&file, lib.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.w.activate("refresh-libraries");
	let (_, r) = calc_type(c, "zzlibtest\\sq(4)+1", false)?;
	check(r == "17", || r.clone())?;
	// Preferences ▸ Library folder moves MyLib: the library there runs, the default one no longer does.
	c.w.activate("preferences");
	let (prefs, text) = c.h.dialog("Preferences", 10)?;
	check(
		text.contains("Library folder (MyLib):") && text.contains(&*dir.to_string_lossy()),
		|| text.clone(),
	)?;
	c.h.shot("62-preferences-library.png")?;
	prefs.close();
	let moved = c.h.home.join("libs");
	std::fs::create_dir_all(&moved).map_err(|e| e.to_string())?;
	std::fs::rename(&file, moved.join("zzlibmv.tns")).map_err(|e| e.to_string())?;
	c.w.config.borrow_mut().set_library_folder(&moved);
	check(nspire_desktop::libraries::folder() == moved, || {
		"folder not moved".into()
	})?;
	c.w.activate("refresh-libraries");
	let (_, r) = calc_type(c, "zzlibmv\\sq(5)", false)?;
	check(r == "25", || r.clone())?;
	let (_, r) = calc_type(c, "zzlibtest\\sq(4)", false)?;
	check(r != "16", || r.clone())?;
	std::fs::remove_file(moved.join("zzlibmv.tns")).map_err(|e| e.to_string())?;
	c.w.config.borrow_mut().set_library_folder(&dir);
	c.w.activate("refresh-libraries");
	close_unsaved(c)
}
