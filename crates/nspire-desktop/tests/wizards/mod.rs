//! GUI cases of the Calculator's dialogs (`ui::wizards`): TI's statistics dialogs enter their command.

use super::*;

/// Set the entry of the field labelled `label` in `win`.
fn fill(win: &gtk::Window, label: &str, text: &str) -> Result<(), String> {
	let w = find_named(win.upcast_ref(), label).ok_or_else(|| format!("no field {label}"))?;
	let e = w
		.clone()
		.downcast::<gtk::Entry>()
		.ok()
		.or_else(|| w.first_child().and_then(|c| c.downcast::<gtk::Entry>().ok()))
		.ok_or_else(|| format!("{label} is not an entry"))?;
	e.set_text(text);
	Ok(())
}

pub(super) fn editor_calc_dialogs(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("calculator")?;
	check(w.action_enabled("calc-dialog"), || "calc-dialog is disabled".into())?;
	let cas = giac("editor_calc_dialogs");
	// A distribution: its defaults, an empty field refused by name, then the command evaluated.
	activate_with(c, "calc-dialog", "normCdf")?;
	let (dlg, text) = c.h.dialog("Normal Cdf", 10)?;
	check(text.contains("Lower Bound:") && text.contains("μ:"), || text.clone())?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	let error = c.h.answer("Input Error", "OK")?;
	check(
		error.contains("Required field is empty!\nField # 2:\n  Upper Bound:"),
		|| error.clone(),
	)?;
	fill(&dlg, "Upper Bound:", "1.96")?;
	c.h.shot("calc-dialog-normcdf.png")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("normCdf row", || v.rows().len() == 1)?;
	let (input, result) = v.rows().pop().unwrap_or_default();
	check(input == "normCdf(\u{2212}∞,1.96,0,1)", || input.clone())?;
	check(result.starts_with("0.975"), || result.clone())?;
	// A stats calculation: the stage first, then the list field offering the problem's lists.
	calc_type(c, "a:={1,2,3,4,5}", false)?;
	activate_with(c, "calc-dialog", "OneVar")?;
	c.h.answer("One-Variable Statistics", "OK")?;
	let (dlg, text) = c.h.dialog("One-Variable Statistics", 10)?;
	check(text.contains("X1 List:") && text.contains("Frequency List:"), || {
		text.clone()
	})?;
	fill(&dlg, "X1 List:", "a")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("OneVar row", || v.rows().len() == 3)?;
	let (input, result) = v.rows().pop().unwrap_or_default();
	// TI enters `OneVar a,1: stat.results`; the history row shows it as the printer writes it.
	check(input == "OneVar a,1:stat.results", || input.clone())?;
	check(!result.starts_with("Error"), || result.clone())?;
	let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
	check(vars.iter().any(|v| v.name == "stat.\u{F003}"), || {
		vars.iter().map(|v| v.name.clone()).collect::<Vec<_>>().join(" ")
	})?;
	// The keyboard alone: a letter picks in a choice, Enter there is OK, Tab goes from field to field.
	activate_with(c, "calc-dialog", "tTest")?;
	let (dlg, _) = c.h.dialog("t Test", 10)?;
	let method = find_named(dlg.upcast_ref(), "Data Input Method:")
		.and_downcast::<gtk::DropDown>()
		.ok_or("no input method")?;
	c.h.focus(&dlg)?;
	c.h.xdotool(&["key", "s"])?;
	c.wait("Stats", || method.selected() == 1)?;
	c.h.xdotool(&["key", "ctrl+d"])?;
	c.h.pump(200);
	check(method.selected() == 1, || "Ctrl+D picked Data".into())?;
	c.h.xdotool(&["key", "d"])?;
	c.wait("Data", || method.selected() == 0)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the next stage", || !method.is_mapped())?;
	let (dlg, _) = c.h.dialog("t Test", 10)?;
	let field = |name: &str| {
		find_named(dlg.upcast_ref(), name)
			.and_then(|w| find_entry(&w))
			.ok_or_else(|| format!("no {name}"))
	};
	let (mu, list) = (field("μ0:")?, field("List:")?);
	c.h.focus(&dlg)?;
	c.h.xdotool(&["key", "ctrl+a"])?;
	c.h.xdotool(&["type", "70"])?;
	c.h.xdotool(&["key", "Tab"])?;
	c.h.xdotool(&["type", "score"])?;
	c.wait("both fields", || mu.text() == "70" && list.text() == "score")?;
	// Alt+Down opens the names of a field.
	c.h.xdotool(&["key", "alt+Down"])?;
	c.h.pump(300);
	c.h.shot("calc-dialog-names.png")?;
	c.h.xdotool(&["key", "Down", "Return"])?;
	c.wait("a name picked", || list.text() != "score" && !list.text().is_empty())?;
	dlg.close();
	c.wait("closed the dialog", || !dlg.is_visible())?;
	// Cancel enters nothing.
	activate_with(c, "calc-dialog", "invNorm")?;
	c.h.answer("Inverse Normal", "Cancel")?;
	check(v.rows().len() == 3, || format!("{:?}", v.rows()))?;
	// Clear a-z asks first, then deletes the one-letter variables.
	activate_with(c, "calc-dialog", "ClearAZ")?;
	let text = c.h.answer("Clear a-z", "OK")?;
	check(text.contains("Clear 1-character variables a-z?"), || text.clone())?;
	c.wait("ClearAZ row", || v.rows().len() == 4)?;
	let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
	check(!vars.iter().any(|v| v.name == "a"), || {
		vars.iter().map(|v| v.name.clone()).collect::<Vec<_>>().join(" ")
	})?;
	// Find Roots of Polynomial: degree and kind, then the coefficients; TI leaves the command in the entry line.
	activate_with(c, "calc-dialog", "polyRoots")?;
	c.h.answer("Find Roots of a Polynomial", "OK")?;
	let (dlg, text) = c.h.dialog("Roots of a Polynomial", 10)?;
	check(text.contains("a₂x² + a₁x + a₀ = 0"), || text.clone())?;
	for (label, value) in [("a₂=", "1"), ("a₁=", "3"), ("a₀=", "2")] {
		fill(&dlg, label, value)?;
	}
	c.h.shot("calc-dialog-roots.png")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("roots pasted", || v.entry.text() == "polyRoots(x^2+3*x+2,x)")?;
	check(v.rows().len() == 4, || format!("{:?}", v.rows()))?;
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("roots row", || v.rows().len() == 5)?;
	let (_, result) = v.rows().pop().unwrap_or_default();
	check(!cas || result.contains('2') && !result.starts_with("Error"), || {
		result.clone()
	})?;
	// Solve System of Equations: TI leaves solve(system(▮,▮),{x,y}) in the entry line, the caret in the system.
	activate_with(c, "calc-dialog", "solveSystem")?;
	c.h.answer("Solve a System of Equations", "OK")?;
	c.wait("system inserted", || v.entry.text().starts_with("solve("))?;
	let text = v.entry.text();
	check(text.ends_with(",{x,y})"), || text.clone())?;
	check(v.entry.editor().caret().path.len() == 2, || {
		format!("{:?}", v.entry.editor().caret())
	})?;
	v.entry.set_text("");
	// Derivative at a Point: d/dx(▮)|x=2 with the caret in the expression, which our CAS then evaluates.
	activate_with(c, "calc-dialog", "derivativeAt")?;
	let (dlg, _) = c.h.dialog("Derivative at a Point", 10)?;
	fill(&dlg, "Value:", "2")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("derivative inserted", || v.entry.text().ends_with("|x=2"))?;
	let rows = v.rows().len();
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["type", "x*x"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("derivative row", || v.rows().len() == rows + 1)?;
	let (_, result) = v.rows().pop().unwrap_or_default();
	check(!cas || result == "4", || result.clone())?;
	// Functions & Programs ▸ Add New Line: a new line in a Func block, as TI.
	v.entry.set_text("");
	v.entry
		.edit(|e| nspire_desktop::model::calcmenu::apply(e, "Func\n:  ▮\n:EndFunc"));
	activate_with(c, "calc-dialog", "addNewLine")?;
	c.wait("new line", || v.entry.text() == "Func\n:  \n:  \n:EndFunc")?;
	// Differential Equation Solver: TI pastes deSolve(…) unevaluated.
	v.entry.set_text("");
	activate_with(c, "calc-dialog", "deSolve")?;
	let (dlg, _) = c.h.dialog("Differential Equation Solver", 10)?;
	for (label, value) in [
		("Equation:", "y'=2*y"),
		("Independent Var:", "x"),
		("Dependent Var:", "y"),
	] {
		fill(&dlg, label, value)?;
	}
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("deSolve pasted", || v.entry.text().starts_with("deSolve("))?;
	let text = v.entry.text();
	check(text.ends_with(",x,y)"), || text.clone())?;
	v.entry.set_text("");
	// Notes ▸ Actions ▸ Evaluate & Replace: the whole box without a selection, else the selection.
	t.insert_page();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let n = t.notes_view().ok_or("notes")?;
	w.activate("notes-math-box");
	focus_main(c)?;
	type_keys(c, "2+3")?;
	let m = n.math_boxes().pop().ok_or("no math box")?;
	check(w.action_enabled("notes-evaluate-replace"), || {
		"Evaluate & Replace disabled".into()
	})?;
	w.activate("notes-evaluate-replace");
	c.wait("box replaced", || m.text() == "5")?;
	check(n.results().iter().all(String::is_empty), || {
		format!("{:?}", n.results())
	})?;
	// TI leaves the result selected.
	check(m.editor().copy().as_deref() == Some("5"), || {
		format!("{:?}", m.editor().selection())
	})?;
	c.h.xdotool(&["key", "End"])?;
	type_keys(c, "+2*3")?;
	c.h.xdotool(&["key", "shift+Left", "shift+Left", "shift+Left"])?;
	c.h.pump(100);
	w.activate("notes-evaluate-replace");
	c.wait("selection replaced", || m.text() == "5+6")?;
	check(m.editor().copy().as_deref() == Some("6"), || {
		format!("{:?}", m.editor().selection())
	})?;
	// A fraction comes back as a template, selected whole.
	m.set_text("1/2+1/3");
	w.activate("notes-evaluate-replace");
	c.wait("fraction replaced", || m.text() == "5/6")?;
	check(m.editor().copy().as_deref() == Some("5/6"), || {
		format!("{:?}", m.editor().selection())
	})?;
	c.h.shot("notes-evaluate-replace.png")?;
	// The dialogs answer into a math box too, which evaluates the command.
	m.set_text("");
	c.wait("the dialogs in a math box", || w.action_enabled("calc-dialog"))?;
	activate_with(c, "calc-dialog", "normCdf")?;
	let (dlg, _) = c.h.dialog("Normal Cdf", 10)?;
	fill(&dlg, "Upper Bound:", "1.96")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("normCdf in the box", || m.text() == "normCdf(\u{2212}∞,1.96,0,1)")?;
	c.wait("its result", || n.results().iter().any(|r| r.contains("0.975")))?;
	// The Finance Solver stores its values in the problem; the box keeps its text.
	w.activate("finance-solver");
	let (dlg, _) = c.h.dialog("Finance Solver", 10)?;
	let field = |name: &str| {
		find_named(dlg.upcast_ref(), name)
			.and_downcast::<gtk::Entry>()
			.ok_or_else(|| format!("no {name}"))
	};
	field("tvm.n")?.set_text("60");
	field("tvm.i")?.set_text("5");
	field("tvm.pv")?.set_text("20000");
	field("tvm.pmt")?.emit_activate();
	check(field("tvm.pmt")?.text() == "\u{2212}1056.5636905448", || {
		field("tvm.pmt").map(|e| e.text().to_string()).unwrap_or_default()
	})?;
	dlg.close();
	check(m.text() == "normCdf(\u{2212}∞,1.96,0,1)", || m.text())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
