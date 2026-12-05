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
	// TI's counter: caret line / body lines.
	let all = texts(v.root.upcast_ref()).join("\n");
	check(all.contains("4/4"), || all.clone())?;
	w.activate("program-store");
	c.wait("stored", || {
		t.doc.borrow().problem(0).is_ok_and(|p| p.variable("squares").is_some())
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
	c.h.shot("61-program-run.png")?;
	Ok(())
}
