//! A page with relations as TI writes them: drawn as lines, an inequality's region shaded.

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// TI's `x^2+y^2=9` and `y>x^2`, trimmed to the fields read; ids clear of a new page's.
const RELATIONS: &str = "<gg:expression><gg:id>90</gg:id><gg:r_expr></gg:r_expr><gg:expr>x^2+y^2=9</gg:expr>\
	<gg:prms>x,y</gg:prms><gg:xtpe>4</gg:xtpe><gg:acol>65791</gg:acol><gg:relv>x^(2)+y^(2)=9</gg:relv><gg:lbl>rel1</gg:lbl>\
	<gg:stat>8208</gg:stat></gg:expression><gg:graph_r><gg:id>91</gg:id><gg:par>1 90 </gg:par><gg:rllb>rel1</gg:rllb>\
	<gg:rlst>x^(2)+y^(2)=9</gg:rlst><gg:alco>65791</gg:alco><gg:asho>1</gg:asho></gg:graph_r>\
	<gg:expression><gg:id>93</gg:id><gg:r_expr></gg:r_expr><gg:expr>y&gt;x^2</gg:expr><gg:prms>x,y</gg:prms>\
	<gg:xtpe>3</gg:xtpe><gg:acol>16646144</gg:acol><gg:relv>x^(2)</gg:relv><gg:lbl>rel2</gg:lbl><gg:stat>8208</gg:stat>\
	</gg:expression><gg:graph_r><gg:id>94</gg:id><gg:par>1 93 </gg:par><gg:rllb>rel2</gg:rllb>\
	<gg:rlst>y&gt;x^(2)</gg:rlst><gg:alco>16646144</gg:alco><gg:afco>16646144</gg:afco><gg:asho>1</gg:asho></gg:graph_r>\
	<gg:label><gg:id>92</gg:id><gg:par>91 </gg:par><gg:x>54.725</gg:x><gg:y>49.3089622641509</gg:y><gg:asho>1</gg:asho>\
	</gg:label><gg:label><gg:id>95</gg:id><gg:par>94 </gg:par><gg:x>49.925</gg:x><gg:y>49.3089622641509</gg:y>\
	<gg:asho>1</gg:asho></gg:label>";

/// TI's relations open and draw: the circle as a line, `y>x^2` as a region above its dotted boundary, each with its
/// label where TI put it; hiding one is saved. Graph Entry/Edit ▸ Relation shows `rel3(x,y):`; anything but a relation gets TI's `Invalid Input`; a
/// relation is drawn, saved in one undo step and comes back in the entry line.
pub fn editor_graphs_relation(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let doc = Document::new(NewApp::Graphs);
	let mut pkg = nspire_tns::Package::read(&doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.ok_or("Problem1.xml")?;
	let xml = e.xml().map_err(|e| e.to_string())?;
	let at = xml.find("</gg:objs>").ok_or("no objects")?;
	let xml = format!("{}{RELATIONS}{}", &xml[..at], &xml[at..]);
	let header = e.cipher_header();
	e.set_xml(&xml, header).map_err(|e| e.to_string())?;
	let path = c.h.home.join("graphs-relation.tns");
	std::fs::write(&path, pkg.write().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let view = || t.graphs_view();
	c.wait("relations drawn", || {
		view().is_some_and(|v| {
			let s = v.relation_shapes();
			s.len() == 2 && s[0].0 > 50 && s[0].1 == 0 && s[1].0 > 20 && s[1].1 > 1000
		})
	})
	.map_err(|e| format!("{e}: {:?}", view().map(|v| v.relation_shapes())))?;
	c.wait("labels", || {
		view().is_some_and(|v| v.relation_labels() == ["x^2+y^2=9", "y>x^2"])
	})?;
	c.h.pump(150);
	c.h.shot("graphs-relation.png")?;
	let relations = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g.relations.iter().map(|r| r.visible).collect::<Vec<_>>(),
		_ => Vec::new(),
	};
	t.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetVisible {
			name: "rel2".into(),
			visible: false,
		},
	});
	c.wait("rel2 hidden", || {
		relations() == [true, false] && view().is_some_and(|v| v.area.width() > 1)
	})?;
	// Hide/Show: a click on the circle hides it, a second shows it again.
	let v = view().ok_or("no Graphs view")?;
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&"hide-show".to_variant()))
		.map_err(|e| e.to_string())?;
	v.click_at(3.0, 0.0);
	c.wait("rel1 hidden", || relations() == [false, false])?;
	let v = view().ok_or("no Graphs view")?;
	v.click_at(3.0, 0.0);
	c.wait("rel1 shown", || relations() == [true, false])?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	// Graph Trace goes along the circle, in TI from ( -2.121 , 2.121 ) with two Rights to ( -2.403 , 1.795 ).
	c.wait("the circle drawn again", || {
		view().is_some_and(|v| v.relation_shapes().first().is_some_and(|s| s.0 > 50))
	})?;
	let v = view().ok_or("no Graphs view")?;
	let traced = || -> Option<(f64, f64)> {
		let text = v.trace_text()?.replace('\u{2212}', "-");
		let (x, y) = text.strip_prefix("rel1: ( ")?.strip_suffix(" )")?.split_once(" , ")?;
		Some((x.parse().ok()?, y.parse().ok()?))
	};
	let near = |x: f64, y: f64| traced().is_some_and(|t| (t.0 - x).hypot(t.1 - y) < 0.06);
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&"graph-trace".to_variant()))
		.map_err(|e| e.to_string())?;
	c.wait("the trace on the circle", || near(-2.121, 2.121))
		.map_err(|e| format!("{e}: {:?}", v.trace_text()))?;
	let start = traced().ok_or("no point")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Right", "Right"])?;
	c.wait("two steps on", || near(-2.403, 1.795))
		.map_err(|e| format!("{e}: {:?}", v.trace_text()))?;
	c.h.shot("graphs-relation-trace.png")?;
	let round = traced().map_or(0.0, |(x, y)| x.hypot(y));
	check((round - 3.0).abs() < 2e-3, || format!("{round} from the centre"))?;
	c.h.xdotool(&["key", "Left", "Left"])?;
	c.wait("back", || {
		traced().is_some_and(|t| (t.0 - start.0).hypot(t.1 - start.1) < 5e-3)
	})
	.map_err(|e| format!("{e}: {:?}, {start:?}", v.trace_text()))?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("no trace", || v.trace_text().is_none())?;
	// A new relation from the menu.
	let v = view().ok_or("no Graphs view")?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let enter = |text: &str| -> Result<(), String> {
		v.entry.set_text(text);
		v.entry.set_position(-1);
		v.entry.grab_focus();
		focus_main(c)?;
		c.h.xdotool(&["key", "Return"]).map(|_| ())
	};
	menu("relation")?;
	c.wait("relation entry", || v.entry_shown() && v.prompt.label() == "rel3(x,y):")?;
	enter("x+1")?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Invalid Input"), || said.clone())?;
	check(relations().len() == 2, || "nothing added".into())?;
	enter("x*y<1")?;
	c.wait("rel3 drawn", || {
		relations() == [true, false, true]
			&& view().is_some_and(|v| v.relation_shapes().get(2).is_some_and(|s| s.0 > 20 && s.1 > 1000))
	})?;
	check(!v.entry_shown(), || "Enter hides the entry line".into())?;
	c.wait("its label", || {
		view().is_some_and(|v| v.relation_labels() == ["x^2+y^2=9", "x*y<1"])
	})?;
	c.h.pump(150);
	c.h.shot("graphs-relation-new.png")?;
	w.activate("undo");
	c.wait("rel3 undone", || relations().len() == 2)?;
	// Down steps the entry to rel4; Enter defines rel4, the name shown. Undo rebuilt the view.
	let v = view().ok_or("no Graphs view")?;
	menu("relation")?;
	c.wait("rel3 again", || v.entry_shown() && v.prompt.label() == "rel3(x,y):")?;
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Down"])?;
	c.wait("rel4", || v.prompt.label() == "rel4(x,y):")?;
	v.entry.set_text("x>1 and y<2");
	v.entry.set_position(-1);
	c.h.xdotool(&["key", "Return"])?;
	let names = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g.relations.iter().map(|r| r.name.clone()).collect::<Vec<_>>(),
		_ => Vec::new(),
	};
	c.wait("rel4 defined", || names() == ["rel1", "rel2", "rel4"])?;
	// Its line ends at y = 2: about 9 × 8.7 of 20 × 13.3.
	let quarter = || view().and_then(|v| Some((v.relation_shapes().last()?.1, v.area.width() * v.area.height())));
	c.wait("rel4 covers a part of the page", || {
		quarter().is_some_and(|(cells, page)| (0.24..0.36).contains(&(4.0 * cells as f64 / f64::from(page))))
	})
	.map_err(|e| format!("{e}: {:?}", quarter()))?;
	c.h.pump(100);
	c.h.shot("graphs-relation-and.png")?;
	// Backspace in an empty function entry starts an inequality.
	let v = view().ok_or("no Graphs view")?;
	menu("function")?;
	c.wait("a function entry", || {
		v.entry_shown() && v.prompt.label().ends_with("(x)=")
	})?;
	v.entry.set_text("");
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "BackSpace"])?;
	c.wait("an inequality", || {
		v.prompt.label().starts_with("rel") && v.entry.text() == "y<"
	})
	.map_err(|e| format!("{e}: {} {}", v.prompt.label(), v.entry.text()))?;
	c.h.xdotool(&["key", "Escape"])?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
