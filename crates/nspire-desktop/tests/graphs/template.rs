//! Graph Entry/Edit ▸ Equation Templates.

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// An equation template asks for its coefficients in fields that Tab walks: TI's messages refuse an empty field, a
/// name and a zero denominator; Enter draws `e1`, which comes back in its fields.
pub fn editor_graphs_template(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join("graphs-template.tns");
	let doc = Document::new(NewApp::Graphs);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let view = || t.graphs_view().ok_or_else(|| "no Graphs view".to_owned());
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let stored = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g
			.relations
			.iter()
			.map(|r| (r.name.clone(), r.expr.clone()))
			.collect::<Vec<_>>(),
		_ => Vec::new(),
	};
	menu("template-ellipse")?;
	let v = view()?;
	c.wait("the template", || v.entry_shown() && v.prompt.label() == "e1")?;
	let names: Vec<&str> = v.template_fields().iter().map(|f| f.0).collect();
	check(names == ["h", "a", "k", "b"], || format!("{names:?}"))?;
	check(!v.entry.is_visible(), || "no free text beside the fields".into())?;
	focus_main(c)?;
	c.h.xdotool(&["key", "1", "Tab", "0", "Tab", "0", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Denominator cannot be zero"), || said.clone())?;
	let set = |name: &str, value: &str| {
		if let Some((_, f)) = v.template_fields().into_iter().find(|f| f.0 == name) {
			f.set_text(value);
			f.grab_focus();
		}
	};
	set("a", "4");
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Required field is empty!"), || said.clone())?;
	set("b", "q");
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Coefficients must evaluate to numeric values"), || {
		said.clone()
	})?;
	set("b", "2");
	focus_main(c)?;
	c.h.pump(150);
	c.h.shot("graphs-template-entry.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("e1 drawn", || {
		stored() == [("e1".to_owned(), "(x-1)^2/4^2+(y-0)^2/2^2=1".to_owned())]
			&& view().is_ok_and(|v| !v.entry_shown() && v.relation_shapes().first().is_some_and(|s| s.0 > 50))
	})
	.map_err(|e| format!("{e}: {:?}", stored()))?;
	let label = view()?.relation_labels();
	check(label == ["(x-1)^2/4^2+y^2/2^2=1"], || format!("{label:?}"))?;
	c.h.pump(150);
	c.h.shot("graphs-template.png")?;
	// The next template is e2; Up goes back to e1, its coefficients in the fields.
	menu("template-line-slope")?;
	c.wait("e2", || v.entry_shown() && v.prompt.label() == "e2")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("e1 back", || v.prompt.label() == "e1" && v.check.is_active())?;
	let fields: Vec<(&str, String)> = v
		.template_fields()
		.iter()
		.map(|f| (f.0, f.1.text().to_string()))
		.collect();
	check(
		fields
			== [
				("h", "1".into()),
				("a", "4".into()),
				("k", "0".into()),
				("b", "2".into()),
			],
		|| format!("{fields:?}"),
	)?;
	// A function's entry line has its free text again.
	menu("function")?;
	c.wait("function entry", || {
		v.prompt.label() == "f1(x)=" && v.entry.is_visible()
	})?;
	w.activate("undo");
	c.wait("undone", || stored().is_empty())?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}
