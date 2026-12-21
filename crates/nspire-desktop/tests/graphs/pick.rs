//! A click with the pointer picks a graph or a result of Analyze Graph; Delete takes it off the page.

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// The focus of a parabola goes alone, the graph with what is on it; Escape and a click on nothing let go; one undo
/// step brings each back.
pub fn editor_graphs_delete(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join("graphs-delete.tns");
	let mut doc = Document::new(NewApp::Graphs);
	for (name, body) in [("f1", "x^2/4-3"), ("f2", "x")] {
		let expr = nspire_math::parse(body).expect("parses");
		let edit = GraphsEdit::SetFunction {
			name: name.into(),
			expr,
		};
		doc.apply(Edit::Graphs { pane: PANE, edit })
			.map_err(|e| e.to_string())?;
	}
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let view = || t.graphs_view().ok_or_else(|| "no Graphs view".to_owned());
	view()?.show_entry(false, true);
	c.h.pump(300);
	// A real click at a graph point.
	let click = |x: f64, y: f64| -> Result<(), String> {
		let v = view()?;
		let (width, height) = (f64::from(v.area.width()), f64::from(v.area.height()));
		let at = gtk::graphene::Point::new(((x + 10.0) / 20.0 * width) as f32, ((6.67 - y) / 13.34 * height) as f32);
		let p = v.area.compute_point(&w.win, &at).ok_or("no place")?;
		let (x, y) = (p.x().round() as i32, p.y().round() as i32);
		c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
		c.h.pump(60);
		c.h.xdotool(&["click", "1"])?;
		c.h.pump(100);
		Ok(())
	};
	let names = || view().map(|v| v.values_at(0.0).len()).unwrap_or_default();
	let foci = || view().map(|v| v.conic_texts().len()).unwrap_or_default();
	let picked = || view().is_ok_and(|v| v.has_picked());
	let enabled = || w.win.lookup_action("line-color").is_some_and(|a| a.is_enabled());
	let press = |key: &str| c.h.xdotool(&["key", key]).map(|_| ());
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&"conic-foci".to_variant()))
		.map_err(|e| e.to_string())?;
	view()?.click_at(4.0, 1.0);
	c.wait("the focus", || foci() == 1)?;
	focus_main(c)?;
	click(-8.0, 0.0 + 5.0)?;
	press("Escape")?;
	c.h.pump(80);

	check(!enabled(), || "Line Color is on with nothing picked".into())?;
	click(4.0, 1.0)?;
	c.wait("f1 picked", || picked() && enabled())?;
	let colours = || view().map(|v| v.drawn_colours()).unwrap_or_default();
	let blue = colours();
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.line-color", Some(&"Red".to_variant()))
		.map_err(|e| e.to_string())?;
	// f2 has the palette's red.
	c.wait("f1 red", || colours() == [blue[1], blue[1]] && picked())?;
	c.h.shot("graphs-colour.png")?;
	w.activate("undo");
	c.wait("the colour back", || colours() == blue)?;
	view()?.show_entry(false, true);
	c.h.pump(300);
	click(4.0, 1.0)?;
	c.wait("f1 picked after the undo", picked)?;
	press("Escape")?;
	c.wait("let go", || !picked())?;
	click(0.0, -2.0)?;
	c.wait("the focus picked", picked)?;
	c.h.shot("graphs-delete.png")?;
	press("Delete")?;
	c.wait("the focus gone", || foci() == 0)?;
	check(names() == 2, || format!("{} functions", names()))?;
	w.activate("undo");
	c.wait("the focus back", || foci() == 1)?;
	view()?.show_entry(false, true);
	c.h.pump(300);

	click(-5.0, 3.25)?;
	c.wait("f1 picked again", picked)?;
	click(-8.0, 2.0)?;
	c.wait("a click on nothing", || !picked())?;
	c.h.xdotool(&["click", "3"])?;
	c.h.pump(400);
	c.h.shot("graphs-context-page.png")?;
	press("Escape")?;
	click(-5.0, 3.25)?;
	c.h.xdotool(&["click", "3"])?;
	c.h.pump(400);
	c.h.shot("graphs-context.png")?;
	press("Escape")?;
	c.h.pump(200);
	check(picked(), || "the menu let the graph go".into())?;
	press("BackSpace")?;
	c.wait("f1 gone with its focus", || names() == 1 && foci() == 0)
		.map_err(|e| format!("{e}: {} functions, {} foci", names(), foci()))?;
	w.activate("undo");
	c.wait("f1 back", || names() == 2 && foci() == 1)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
