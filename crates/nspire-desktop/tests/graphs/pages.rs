//! Two Graphs pages of one problem share its functions.

use super::*;

/// The entry line of a new page starts with the first name that the problem does not use. Up shows the function of
/// the other page, and a new expression for it changes both pages.
pub fn editor_graphs_pages(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let mut doc = Document::new(NewApp::Graphs);
	let pane = |page| PaneId {
		problem: 0,
		page,
		pane: 0,
	};
	let expr = nspire_math::parse("x^2").map_err(|e| e.to_string())?;
	let edit = GraphsEdit::SetFunction {
		name: "f1".into(),
		expr,
	};
	doc.apply(Edit::Graphs { pane: pane(0), edit })
		.map_err(|e| e.to_string())?;
	let path = c.h.home.join("graphs-pages.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let names = || match t.graphs_view() {
		Some(v) => v.values_at(0.0).into_iter().map(|f| f.0).collect(),
		None => vec!["no Graphs view".to_owned()],
	};
	c.wait("the first page", || names() == ["f1"])?;
	w.activate("insert-graphs");
	c.wait("a second page", || {
		names().is_empty() && t.graphs_view().is_some_and(|v| v.entry_shown())
	})?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	check(v.prompt.label() == "f2(x)=" && v.entry.text().is_empty(), || {
		format!("{:?} {:?}", v.prompt.label(), v.entry.text())
	})?;
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("the other page's function", || {
		v.prompt.label() == "f1(x)=" && v.entry.text() == "x^2"
	})?;
	v.entry.set_text("x+1");
	v.entry.set_position(-1);
	c.h.xdotool(&["key", "Return"])?;
	let on = |page| match t.doc.borrow().pane(pane(page)).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g.functions.iter().map(|f| f.expr.clone()).collect::<Vec<_>>(),
		_ => Vec::new(),
	};
	c.wait("both pages changed", || on(0) == ["x+1"] && on(1) == ["x+1"])
		.map_err(|e| format!("{e}: {:?} {:?}", on(0), on(1)))?;
	// The Calculator takes f2 while its line is typed: the text goes to f3. A number has no line.
	let v = t.graphs_view().ok_or("no Graphs view")?;
	v.show_entry(true, true);
	c.wait("a new line", || v.prompt.label() == "f2(x)=")?;
	v.entry.set_text("x-5");
	let mut f2 = Variable::new("f2", VarKind::Function, "x^3");
	f2.params = Some("x".into());
	for variable in [f2, Variable::new("f4", VarKind::Number, "7")] {
		t.doc
			.borrow_mut()
			.apply(Edit::SetVariable { problem: 0, variable })
			.map_err(|e| e.to_string())?;
	}
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f3 drawn", || on(1) == ["x+1", "x-5"])
		.map_err(|e| format!("{e}: {:?}", on(1)))?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	v.show_entry(true, true);
	c.wait("the next line", || v.prompt.label() == "f5(x)=")?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("no line for a number", || {
		v.prompt.label() == "f3(x)=" && v.entry.text() == "x-5"
	})?;
	// A function without Enter stays on its line, on another page and on a new one.
	let v = t.graphs_view().ok_or("no Graphs view")?;
	v.entry.set_text("x-6");
	let line = || {
		t.graphs_view()
			.map(|v| (v.prompt.label().to_string(), v.entry.text().to_string()))
	};
	let same = |prompt: &str, text: &str| line().is_some_and(|l| l.0 == prompt && l.1 == text);
	t.go_to(pane(0).page_id());
	c.wait("the first page's line", || !same("f3(x)=", "x-6"))?;
	t.go_to(pane(1).page_id());
	c.wait("the text again", || same("f3(x)=", "x-6"))
		.map_err(|e| format!("{e}: {:?}", line()))?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	v.show_entry(true, true);
	v.entry.set_text("x-7");
	w.activate("insert-page");
	c.wait("a new page", || t.graphs_view().is_none())?;
	t.go_to(pane(1).page_id());
	c.wait("the new text again", || same("f5(x)=", "x-7"))
		.map_err(|e| format!("{e}: {:?}", line()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
