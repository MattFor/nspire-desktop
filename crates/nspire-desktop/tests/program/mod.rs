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
	let name = find_entry(dlg.upcast_ref()).ok_or("name entry")?;
	c.wait("New is active", || dlg.is_active())?;
	c.h.xdotool(&["key", "2", "x"])?;
	c.wait("typed name", || name.text() == "2x")
		.map_err(|e| format!("{e}: {:?}", name.text()))?;
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("Invalid name."), || text.clone())?;
	// The dialog is back, with what was typed.
	let (dlg, _) = c.h.dialog("New", 10)?;
	check(find_entry(dlg.upcast_ref()).is_some_and(|e| e.text() == "2x"), || {
		"name kept".into()
	})?;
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
	// The message says how to store, and the counter shows the line, also with the caret in the parameters before.
	focus_main(c)?;
	b.set_text("Disp \"a->b\"\n5->x\nDisp x");
	common::find_class(v.root.upcast_ref(), "program-params")
		.ok_or("parameters")?
		.grab_focus();
	c.h.pump(100);
	let counter = |at: &str| texts(v.root.upcast_ref()).iter().any(|s| s == at);
	check(counter("0/3"), || "the caret is not in the parameters".into())?;
	w.activate("program-store");
	let text = c.h.answer("Error", "OK")?;
	check(
		text.contains("Syntax error\nTo store a value, type =: for the sign →."),
		|| text.clone(),
	)?;
	focus_main(c)?;
	check(b.iter_at_mark(&b.get_insert()).line() == 1 && counter("2/3"), || {
		texts(v.root.upcast_ref()).join("\n")
	})?;
	b.set_text("5=:x\nIf x=5 Then\nDisp x\nEndIf r");
	w.activate("program-store");
	let text = c.h.answer("Error", "OK")?;
	check(
		text.contains("Syntax error") && !text.contains("=:") && counter("4/4"),
		|| text.clone(),
	)?;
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
	c.h.answer("Error", "Cancel")?;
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
	c.h.answer("Error", "Cancel")?;
	// The broken dialog's text is not added to the history.
	let shown = calc_output(&t);
	check(shown.is_empty(), || format!("{shown:?}"))?;
	c.h.shot("61-program-run.png")?;
	close_unsaved(c)
}

/// The lines of a program show while it runs, also after its page was left; a key goes to it, Undo takes them away,
/// and an endless output leaves the window free and the history where it was scrolled.
pub fn editor_program_live(c: &Ctx) -> Result<(), String> {
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	t.insert_page();
	t.insert_app(NewApp::Notes);
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("the first page", || t.calc_view().is_some())?;
	calc_type(
		c,
		"Define mm()=Prgm:Local k:Disp \"Menu\":DispAt 2,\"1: Play\":k:=getKey(1):DispAt 2,\"Key\",k:Disp 1/3:\
		 k:=getKey(1):Disp \"End\":EndPrgm",
		false,
	)?;
	let rows = calc_rows(c).len();
	let enter = |text: &str| -> Result<nspire_desktop::ui::CalcView, String> {
		let v = t.calc_view().ok_or("no Calculator")?;
		v.entry.set_text(text);
		v.entry.emit_activate();
		Ok(v)
	};
	// Each label is one text, so the lines are looked for in all of them.
	let shows = |line: &str| {
		let all = t.calc_view().map(|v| texts(v.root.upcast_ref()).join("\n"));
		all.is_some_and(|a| a.lines().filter(|l| *l == line).count() == 1)
	};
	enter("mm()")?;
	c.wait("the menu", || shows("Menu") && shows("1: Play"))?;
	focus_main(c)?;
	c.h.pump(500);
	c.h.shot("program-live.png")?;
	c.h.xdotool(&["key", "a"])?;
	c.wait("the second line changes", || {
		shows("Key\u{2009}a") && shows("1/3") && !shows("1: Play")
	})?;
	check(calc_rows(c).len() == rows && !shows("End"), || {
		"the program has ended".into()
	})?;
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("the second page", || t.calc_view().is_none())?;
	c.h.pump(200);
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("the lines are back", || shows("Key\u{2009}a"))?;
	focus_main(c)?;
	t.calc_view().ok_or("no Calculator")?.entry.grab_focus();
	c.h.xdotool(&["key", "b"])?;
	c.h.wait("the program ends", 20, || calc_rows(c).len() == rows + 1)?;
	let shown = calc_output(&t);
	check(shown == ["Menu", "Key\u{2009}a", "1/3", "End"], || format!("{shown:?}"))?;
	c.h.pump(200);
	check(shows("Menu") && shows("End"), || "the lines show twice".into())?;
	c.h.shot("program-live-end.png")?;
	c.w.activate("calc-clear-history");
	c.wait("no history", || calc_rows(c).is_empty())?;
	enter("mm()")?;
	c.wait("the menu again", || shows("Menu"))?;
	c.w.activate("undo");
	c.wait("no lines after Undo", || !shows("Menu"))?;
	let v = t.calc_view().ok_or("no Calculator")?;
	check(v.entry.text() == "mm()" && v.rows().is_empty(), || {
		v.entry.text().to_string()
	})?;

	v.entry.set_text("");
	calc_type(
		c,
		"Define ee()=Prgm:Local i:i:=0:Loop:i:=i+1:Disp \"Line \",i:EndLoop:EndPrgm",
		false,
	)?;
	enter("ee()")?;
	c.wait("very many lines", || {
		let all = texts(v.root.upcast_ref()).join("\n");
		all.lines().count() > nspire_basic::MAX_LINES
	})?;
	let list = common::find_class(v.root.upcast_ref(), "calc-history").and_downcast::<gtk::ListView>();
	let adj = list.and_then(|l| l.vadjustment()).ok_or("no history")?;
	c.wait("the end in sight", || {
		adj.value() + adj.page_size() >= adj.upper() - 1.0
	})?;
	c.h.shot("program-live-many.png")?;
	let busy = CpuInstant::now();
	c.h.pump(3000);
	let worked = busy.elapsed();
	adj.set_value(1000.0);
	c.h.pump(1000);
	check((adj.value() - 1000.0).abs() < 20.0, || {
		format!("the page went back to {}", adj.value())
	})?;
	let rows = calc_rows(c).len();
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "F12"])?;
	c.h.wait("Break", 20, || calc_rows(c).len() == rows + 1)?;
	c.h.answer("Error", "Cancel")?;
	eprintln!("editor_program_live: the window worked {worked:?} of 3 s");
	check(worked < Duration::from_secs(2), || {
		format!("the window worked {worked:?} of 3 s")
	})?;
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
	c.h.answer("Error", "Cancel")?;
	let shown = calc_output(&t);
	check(shown == ["a", "B", "esc", "enter", "down", "7"], || {
		format!("{shown:?}")
	})?;
	check(entry.text().is_empty(), || entry.text().to_string())?;
	c.h.shot("65-program-getkey.png")?;
	// A Func that asks is refused at Define, as TI does.
	let (_, r) = calc_type(c, "Define wf()=Func:Wait 1:Return 1:EndFunc", false)?;
	check(r == "Error: Invalid in a function or current expression", || r.clone())?;
	// A long Disp line is shown cut and saved whole; a long Text prompt is cut in its dialog.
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
	// A short message stays on one line.
	let (error, _) = c.h.dialog("Error", 10)?;
	let message = error.child().and_then(|b| frame::find_type(&b, "GtkLabel"));
	let lines = message.and_downcast::<gtk::Label>().map(|l| l.layout().line_count());
	check(lines == Some(1), || format!("the message has {lines:?} lines"))?;
	drop(error);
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
	// A click on the empty part under EndPrgm types at the end of the program.
	focus_main(c)?;
	gtk::prelude::GtkWindowExt::set_focus(&w.win, None::<&gtk::Widget>);
	let at = gtk::graphene::Point::new(200.0, v.root.height() as f32 - 20.0);
	let p = v.root.compute_point(&w.win, &at).ok_or("the page's place")?;
	let (x, y) = (p.x().round().to_string(), p.y().round().to_string());
	c.h.xdotool(&["mousemove", &x, &y, "click", "1", "key", "4"])?;
	c.wait("4 typed at the end", || {
		b.text(&b.start_iter(), &b.end_iter(), false).ends_with("Disp 34")
	})?;
	b.set_text("Disp 1\nDISP 2\nLocal a\nDisp 3");
	b.place_cursor(&b.start_iter());
	// A long program scrolls in its view: GTK draws a view as high as 2500 lines whole for each key.
	b.set_text(&"a:=a+1\n".repeat(2500));
	b.place_cursor(&b.end_iter());
	c.h.pump(300);
	v.view.scroll_to_mark(&b.get_insert(), 0.0, false, 0.0, 0.0);
	c.wait("the last line in sight", || {
		v.view.visible_rect().y() > 2000 && v.view.height() < v.root.height()
	})?;
	c.h.shot("program-long.png")?;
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
	// The dialog comes back. A built-in name would hide the function in the whole problem.
	let (dlg, _) = c.h.dialog("Rename", 10)?;
	entries(dlg.upcast_ref()).get(1).ok_or("rename entry")?.set_text("sin");
	ok(&dlg, "OK")?;
	let text = c.h.answer("Input Error", "OK")?;
	check(text.contains("reserved name"), || text.clone())?;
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
	all_of(w)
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

/// Open, View, Import, Create Copy, Go Back and Close, from the Calculator's menu and the editor's own.
pub fn editor_program_files(c: &Ctx) -> Result<(), String> {
	use nspire_doc::sym::{FLAG_LIB_PRIVATE, FLAG_LOCKED, VarKind, Variable, block_value};
	let w = &c.w;
	let program = |name: &str, params: &str, flags: u32, line: &str| Variable {
		flags,
		params: Some(params.into()),
		..Variable::new(
			name,
			VarKind::Program,
			&block_value(nspire_math::BlockKind::Prgm, &[line.to_owned()]),
		)
	};
	let set = |d: &mut Document, variable| {
		d.apply(Edit::SetVariable { problem: 0, variable })
			.map_err(|e| e.to_string())
	};
	let mut lib = Document::new(NewApp::Calculator);
	set(
		&mut lib,
		program("one", "k", FLAG_LIB_PRIVATE | FLAG_LOCKED, "Disp k^3"),
	)?;
	let dir = nspire_desktop::libraries::folder();
	check(dir.starts_with(&c.h.home), || {
		format!("{} is outside the scratch home", dir.display())
	})?;
	let file = dir.join("zzopen.tns");
	std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
	std::fs::write(&file, lib.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.activate("refresh-libraries");

	let t = w.new_document();
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	check(
		!w.action_enabled("program-close") && !w.action_enabled("program-back"),
		|| "no editor yet".into(),
	)?;
	{
		let mut d = t.doc.borrow_mut();
		set(&mut d, program("one", "n", 0, "Disp n"))?;
		set(&mut d, program("zlock", "", FLAG_LOCKED, "Disp 9"))?;
		let f = Variable {
			params: Some("x".into()),
			..Variable::new("ff", VarKind::Function, "x+1")
		};
		set(&mut d, f)?;
	}
	let vars = |n: &str| {
		let d = t.doc.borrow();
		d.problem(0).ok().and_then(|p| p.variable(n))
	};
	let app = || match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Program(p)) => Some(p),
		_ => None,
	};
	let is = |name: &str| app().is_some_and(|p| p.name == name);
	let ok = |dlg: &gtk::Window, label: &str| -> Result<(), String> {
		common::find_button(dlg.upcast_ref(), label)
			.ok_or(label.to_owned())?
			.emit_clicked();
		Ok(())
	};
	// Open... lists functions and programs by name; the editor opens beside the Calculator it came from.
	let pick = |action: &str, n: i32| -> Result<(), String> {
		w.activate(action);
		let list = || find_named(t.content.upcast_ref(), "program-list").and_downcast::<gtk::ListBox>();
		c.wait("list of programs", || list().is_some_and(|l| l.is_mapped()))?;
		let list = list().ok_or("list")?;
		let names = texts(list.upcast_ref());
		let end = ["Prgm", "zlock", "(Locked)"].map(String::from);
		check(
			names[..4] == ["f(x)", "ff", "Prgm", "one"] && names.ends_with(&end),
			|| format!("{names:?}"),
		)?;
		c.h.shot("72-program-open.png")?;
		list.row_at_index(n).ok_or("row")?.activate();
		Ok(())
	};
	pick("program-open", 1)?;
	c.wait("editor of one", || is("one"))?;
	check(
		t.pane_count() == 2 && app().is_some_and(|p| p.params == "n" && !p.dirty),
		|| format!("{:?}", app()),
	)?;
	c.wait("the body has a line", || {
		t.program_view().0.is_some_and(|v| v.view.height() >= 10)
	})?;
	c.h.pump(100);
	c.h.shot("73-program-beside.png")?;
	c.wait("Go Back", || w.action_enabled("program-back"))?;
	w.activate("program-back");
	c.wait("back in the Calculator", || t.calc_view().is_some())?;
	pick("program-open", 1)?;
	c.wait("the same editor", || is("one") && t.pane_count() == 2)?;
	// Create Copy proposes the next free name.
	w.activate("program-copy");
	let (dlg, text) = c.h.dialog("Create Copy", 10)?;
	check(text.contains("Name:") && text.contains("Save As:"), || text.clone())?;
	let name = entries(dlg.upcast_ref()).pop().ok_or("name entry")?;
	check(name.text() == "one1", || name.text().into())?;
	name.set_text("ff");
	ok(&dlg, "OK")?;
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("Name already in use"), || text.clone())?;
	let (dlg, _) = c.h.dialog("Create Copy", 10)?;
	entries(dlg.upcast_ref()).pop().ok_or("name entry")?.set_text("two");
	c.h.shot("74-program-copy.png")?;
	ok(&dlg, "OK")?;
	c.wait("copy", || {
		is("two") && vars("two").is_some_and(|v| v.params.as_deref() == Some("n"))
	})?;
	check(
		t.layout_info().0 == nspire_doc::Layout::TALL_LEFT && t.pane_count() == 3,
		|| format!("{:?}", t.layout_info()),
	)?;
	// Close asks about changes that are not stored.
	let edit = |text: &str| -> Result<(), String> {
		t.program_view().0.ok_or("editor")?.buffer().set_text(text);
		Ok(())
	};
	edit("Disp n,n")?;
	w.activate("program-close");
	let text = c.h.answer("Save", "Cancel")?;
	check(text.contains("check the syntax and store?"), || text.clone())?;
	c.h.pump(200);
	check(is("two"), || "Cancel keeps the editor".into())?;
	w.activate("program-close");
	c.h.answer("Save", "Yes")?;
	c.wait("closed and stored; the editor it was made from is active", || {
		is("one") && t.pane_count() == 2 && vars("two").is_some_and(|v| v.value.contains("Disp n,n"))
	})?;
	// A function of one expression keeps that form.
	pick("program-open", 0)?;
	c.wait("editor of ff", || is("ff") && t.pane_count() == 3)?;
	check(
		app().is_some_and(|p| p.expression && !p.dirty && p.body == ["x+1"]),
		|| format!("{:?}", app()),
	)?;
	let shown = |word: &str| -> Result<bool, String> {
		let root = t.program_view().0.ok_or("editor")?.root.clone();
		Ok(all_of::<gtk::Label>(root.upcast_ref())
			.iter()
			.any(|l| l.label() == word && l.is_visible()))
	};
	check(!shown("Func")? && !shown("EndFunc")?, || "no block".into())?;
	edit("x+2")?;
	w.activate("program-store");
	check(vars("ff").is_some_and(|v| v.value == "x+2"), || {
		format!("{:?}", vars("ff"))
	})?;
	edit("If x>0\nReturn 1\n2")?;
	w.activate("program-store");
	check(vars("ff").is_some_and(|v| v.value.starts_with("Func")), || {
		format!("{:?}", vars("ff"))
	})?;
	check(shown("Func")? && shown("EndFunc")?, || "a block of lines".into())?;
	w.activate("program-close");
	c.wait("closed", || is("one") && t.pane_count() == 2)?;
	// View shows a library's object; only the problem's own can be edited.
	w.activate("program-view");
	let (dlg, text) = c.h.dialog("View", 10)?;
	check(text.contains("Location:") && text.contains("Current Problem"), || {
		text.clone()
	})?;
	let drops = |d: &gtk::Window| all_of::<gtk::DropDown>(d.upcast_ref());
	drops(&dlg).first().ok_or("location")?.set_selected(1);
	ok(&dlg, "OK")?;
	let (dlg, text) = c.h.dialog("one", 10)?;
	check(text.contains("1/1"), || text.clone())?;
	let view = find_named(dlg.upcast_ref(), "program-viewer")
		.and_downcast::<gtk::TextView>()
		.ok_or("viewer")?;
	let b = view.buffer();
	let shown = b.text(&b.start_iter(), &b.end_iter(), false);
	check(shown == "Define LibPriv one(k)=\nPrgm\nDisp k^3\nEndPrgm", || {
		shown.to_string()
	})?;
	let button = common::find_button(dlg.upcast_ref(), "Edit").ok_or("Edit")?;
	check(!button.is_sensitive(), || "a library object is not edited here".into())?;
	c.h.shot("75-program-view.png")?;
	ok(&dlg, "Cancel")?;
	// A locked program opens, says so, and cannot be changed.
	w.activate("program-view");
	let (dlg, _) = c.h.dialog("View", 10)?;
	drops(&dlg).get(1).ok_or("name")?.set_selected(3);
	ok(&dlg, "OK")?;
	let (dlg, _) = c.h.dialog("zlock", 10)?;
	ok(&dlg, "Edit")?;
	c.wait("locked program", || is("zlock"))?;
	let all = texts(t.program_view().0.ok_or("editor")?.root.upcast_ref()).join("\n");
	check(all.contains("(Locked) zlock"), || all.clone())?;
	check(!t.program_view().0.ok_or("editor")?.view.is_editable(), || {
		"a locked program takes no typing".into()
	})?;
	w.activate("program-close");
	c.wait("closed", || is("one"))?;
	// One that was locked after it was changed cannot be stored.
	edit("Disp 10")?;
	t.flush();
	set(&mut t.doc.borrow_mut(), program("one", "n", FLAG_LOCKED, "Disp n"))?;
	w.activate("program-store");
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("Variable is locked."), || text.clone())?;
	w.activate("program-close");
	let text = c.h.answer("Recent Changes Not Stored", "Yes")?;
	check(text.contains("discard changes and close?"), || text.clone())?;
	c.wait("closed", || app().is_none())?;
	check(vars("one").is_some_and(|v| v.value.contains("Disp n")), || {
		"changed".into()
	})?;
	// Import brings a library's program under a free name, not locked.
	w.activate("program-import");
	let (dlg, text) = c.h.dialog("Import", 10)?;
	check(text.contains("Library Name:") && text.contains("Import As:"), || {
		text.clone()
	})?;
	let name = entries(dlg.upcast_ref()).pop().ok_or("name entry")?;
	check(name.text() == "one1", || name.text().into())?;
	c.h.shot("76-program-import.png")?;
	ok(&dlg, "OK")?;
	c.wait("imported", || is("one1"))?;
	let v = vars("one1").ok_or("one1")?;
	check(
		!v.is_locked() && v.value.contains("k^3") && v.params.as_deref() == Some("k"),
		|| format!("{v:?}"),
	)?;
	std::fs::remove_file(&file).map_err(|e| e.to_string())?;
	w.activate("refresh-libraries");
	close_unsaved(c)
}

/// The widgets of one type under `w`, in order.
fn all_of<T: IsA<gtk::Widget>>(w: &gtk::Widget) -> Vec<T> {
	let mut out = Vec::new();
	let mut c = w.first_child();
	while let Some(ch) = c {
		match ch.downcast_ref::<T>() {
			Some(e) => out.push(e.clone()),
			None => out.extend(all_of(&ch)),
		}
		c = ch.next_sibling();
	}
	out
}

/// A program's drawing commands: its screen takes the page in the handheld view until a key leaves it, `Disp` lines
/// come after it, and the computer view refuses to draw, as TI's does.
pub fn editor_program_draw(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	t.set_preview(nspire_doc::PageSize::Computer);
	c.h.pump(200);
	calc_type(
		c,
		"Define zd()=Prgm:Disp 7:SetColor 220,30,30:FillRect 20,20,90,60:SetColor 0,0,0:SetPen 2,3:DrawCircle 200,90,50:\
		 SetPen 1,1:DrawPoly {30,80,130},{180,110,180}:DrawText 20,16,\"n =\",1/2:SetWindow 0,10,0,10:DrawLine 0,0,10,10:\
		 Loop:If getKey()=\"q\":Exit:EndLoop:EndPrgm",
		false,
	)?;
	let (_, r) = calc_type(c, "zd()", false)?;
	check(r.contains("Draw commands are only available on the handheld"), || {
		r.clone()
	})?;
	c.h.answer("Error", "Cancel")?;
	t.set_preview(nspire_doc::PageSize::Handheld);
	c.wait("handheld view", || t.calc_view().is_some())?;
	c.h.pump(200);
	let v = t.calc_view().ok_or("calculator")?;
	let rows = calc_rows(c).len();
	v.entry.set_text("zd()");
	v.entry.emit_activate();
	let screen = || find_named(v.root.upcast_ref(), "program-screen");
	c.h.wait("drawing screen", 20, || screen().is_some())?;
	check(!v.entry.is_visible(), || "the page is under the drawing".into())?;
	c.h.pump(400);
	c.h.shot("70-program-draw.png")?;
	// The program has the keys while it runs.
	focus_main(c)?;
	c.h.xdotool(&["key", "q"])?;
	c.h.wait("result", 20, || calc_rows(c).len() == rows + 1)?;
	let shown = calc_output(&t);
	check(shown == ["7"], || format!("{shown:?}"))?;
	c.h.pump(200);
	check(screen().is_some(), || "the drawing stays until a key".into())?;
	c.h.shot("71-program-draw-finished.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("page back", || screen().is_none() && v.entry.is_visible())?;
	close_unsaved(c)
}

/// A program that stops with an error shows TI's `Error`: View and Edit go to the line, and a drawing screen closes.
pub fn editor_program_errors(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	t.set_preview(nspire_doc::PageSize::Handheld);
	c.h.pump(200);
	use nspire_doc::sym::{VarKind, Variable, block_value};
	use nspire_math::BlockKind::{Func, Prgm};
	for (name, kind, block, params, body) in [
		(
			"inner",
			VarKind::Function,
			Func,
			"d",
			"If d>0 Then\nReturn dim(d)\nEndIf",
		),
		("outer", VarKind::Program, Prgm, "", "DrawLine 0,0,9,9\nDisp inner(5)"),
	] {
		let body: Vec<String> = body.lines().map(str::to_owned).collect();
		let variable = Variable {
			params: Some(params.into()),
			..Variable::new(name, kind, &block_value(block, &body))
		};
		let edit = Edit::SetVariable { problem: 0, variable };
		t.doc.borrow_mut().apply(edit).map_err(|e| e.to_string())?;
	}
	let v = t.calc_view().ok_or("calculator")?;
	let rows = calc_rows(c).len();
	v.entry.set_text("outer()");
	v.entry.emit_activate();
	let (dlg, text) = c.h.dialog("Error", 20)?;
	check(
		text.contains("Invalid Data type") && calc_rows(c).len() == rows + 1,
		|| text.clone(),
	)?;
	c.wait("the drawing screen closes", || {
		find_named(v.root.upcast_ref(), "program-screen").is_none() && v.entry.is_visible()
	})?;
	c.h.shot("77-program-error.png")?;
	drop(dlg);
	c.h.answer("Error", "View")?;
	// The error is in the function that the program called.
	let (dlg, text) = c.h.dialog("inner", 10)?;
	check(text.contains("2/3"), || text.clone())?;
	let view = find_named(dlg.upcast_ref(), "program-viewer")
		.and_downcast::<gtk::TextView>()
		.ok_or("listing")?;
	c.h.pump(500);
	c.h.shot("78-program-error-view.png")?;
	// Each line has its height: scrolled too early, the page showed the last line alone.
	let tops: Vec<i32> = (0..view.buffer().line_count())
		.filter_map(|n| Some(view.line_yrange(&view.buffer().iter_at_line(n)?).0))
		.collect();
	check(tops.is_sorted_by(|a, b| a < b) && view.visible_rect().y() <= 0, || {
		format!("the lines are at {tops:?}, the page at {:?}", view.visible_rect())
	})?;
	drop(dlg);
	c.h.answer("inner", "Edit")?;
	c.wait("the editor at the line", || {
		t.program_view().0.is_some_and(|p| {
			let b = p.buffer();
			texts(p.root.upcast_ref()).contains(&"inner".to_owned()) && b.iter_at_mark(&b.get_insert()).line() == 1
		})
	})?;
	close_unsaved(c)
}

/// Lines typed one after the other stay in sight from the first one while the page has room for all of them.
pub fn editor_program_in_sight(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	w.activate("insert-program");
	let (dlg, _) = c.h.dialog("New", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("sight");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("the program", || t.program_view().0.is_some())?;
	let v = t.program_view().0.ok_or("program")?;
	focus_main(c)?;
	v.view.grab_focus();
	c.h.pump(500);
	let top = || v.view.vadjustment().map_or(0.0, |a| a.value());
	for (n, line) in ["Local i,s", "s:=0", "For i,1,5", "s:=s+i", "EndFor", "Disp s"]
		.iter()
		.enumerate()
	{
		c.h.xdotool(&["type", "--delay", "10", line])?;
		c.h.pump(150);
		c.h.xdotool(&["key", "Return"])?;
		c.h.pump(700);
		if n == 4 {
			c.h.shot("program-in-sight.png")?;
		}
		check(top() == 0.0, || {
			format!("line {}: {} pixels of the first lines are out of sight", n + 1, top())
		})?;
	}
	w.win.clipboard().set_text("Disp 1\nDisp 2\nDisp 3\nDisp 4\nDisp 5");
	c.h.xdotool(&["key", "ctrl+v"])?;
	c.wait("the pasted lines", || v.body().len() == 11)?;
	c.h.pump(700);
	c.h.shot("program-in-sight-pasted.png")?;
	check(top() == 0.0, || format!("Paste: {} pixels are out of sight", top()))?;
	// With more lines than the page has room for, the caret stays in sight.
	for _ in 0..12 {
		c.h.xdotool(&["key", "Return"])?;
		c.h.pump(60);
	}
	let b = v.buffer();
	let caret = || v.view.iter_location(&b.iter_at_mark(&b.get_insert()));
	let seen = || v.view.visible_rect();
	c.wait("the caret in sight", || {
		v.body().len() == 23 && top() > 0.0 && caret().y() + caret().height() <= seen().y() + seen().height()
	})
	.map_err(|e| format!("{e}: the caret is at {:?}, the page shows {:?}", caret(), seen()))?;
	close_unsaved(c)
}
