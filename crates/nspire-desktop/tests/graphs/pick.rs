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
		// An undo makes the page anew: its graphs show when the engine has answered.
		c.wait("the graphs", || view().is_ok_and(|v| v.is_drawn()))?;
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
	// A drag takes the label of f2 along, and nothing else.
	let label = || view().ok().and_then(|v| v.label_place("f2"));
	let window = || {
		let saved = t.doc.borrow().pane(PANE).and_then(|p| p.app());
		saved.map(|a| match a {
			App::Graphs(g) => g.window,
			_ => None,
		})
	};
	c.wait("a label", || label().is_some())?;
	let (from, before) = (label().ok_or("no label")?, window().map_err(|e| e.to_string())?);
	let place = |x: f64, y: f64| -> Result<[String; 2], String> {
		let v = view()?;
		let (width, height) = (f64::from(v.area.width()), f64::from(v.area.height()));
		let at = gtk::graphene::Point::new(((x + 10.0) / 20.0 * width) as f32, ((6.67 - y) / 13.34 * height) as f32);
		let p = v.area.compute_point(&w.win, &at).ok_or("no place")?;
		Ok([p.x().round().to_string(), p.y().round().to_string()])
	};
	let [x, y] = place(from[0] + 0.5, from[1] - 0.3)?;
	c.h.xdotool(&["mousemove", &x, &y])?;
	c.h.pump(80);
	c.h.xdotool(&["mousedown", "1"])?;
	for i in 1..=5 {
		let part = f64::from(i) / 5.0;
		let [x, y] = place(from[0] + 0.5 - 12.0 * part, from[1] - 0.3 - 7.0 * part)?;
		c.h.xdotool(&["mousemove", &x, &y])?;
		c.h.pump(40);
	}
	c.h.xdotool(&["mouseup", "1"])?;
	let near = |want: [f64; 2]| label().is_some_and(|l| (l[0] - want[0]).hypot(l[1] - want[1]) < 0.1);
	c.wait("the label moved", || near([from[0] - 12.0, from[1] - 7.0]))
		.map_err(|e| format!("{e}: {from:?} {:?}", label()))?;
	check(window().map_err(|e| e.to_string())? == before, || {
		"the page moved too".into()
	})?;
	c.h.shot("graphs-label-moved.png")?;
	w.activate("undo");
	c.wait("the label back", || near(from))?;
	view()?.show_entry(false, true);
	c.h.pump(300);
	let names = || view().map(|v| v.values_at(0.0).len()).unwrap_or_default();
	let foci = || view().map(|v| v.conic_texts().len()).unwrap_or_default();
	let picked = || view().is_ok_and(|v| v.has_picked());
	let enabled = || w.win.lookup_action("line-color").is_some_and(|a| a.is_enabled());
	crate::focus_main(c)?;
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
	// The page is read again when a variable changes elsewhere, and when the engine answers late.
	t.refresh_math();
	c.h.pump(100);
	check(picked() && enabled(), || "a new reading let the graph go".into())?;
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
	// Edit Relation: the entry line with this graph's own function.
	w.activate_with("graphs-menu", "picked-edit");
	c.wait("the entry line with f1", || {
		view().is_ok_and(|v| v.entry_shown() && v.prompt.label() == "f1(x)=" && v.entry.text().contains("-3"))
	})?;
	view()?.show_entry(false, true);
	c.h.pump(200);
	click(-5.0, 3.25)?;
	c.wait("f1 picked for the last time", picked)?;
	press("BackSpace")?;
	c.wait("f1 gone with its focus", || names() == 1 && foci() == 0)
		.map_err(|e| format!("{e}: {} functions, {} foci", names(), foci()))?;
	w.activate("undo");
	c.wait("f1 back", || names() == 2 && foci() == 1)?;
	// Pin holds the graph in the file, and the page against a drag.
	view()?.show_entry(false, true);
	c.h.pump(200);
	click(-5.0, 3.25)?;
	c.wait("f1 picked to pin it", picked)?;
	w.activate_with("graphs-menu", "picked-pin");
	c.wait("f1 pinned", || view().is_ok_and(|v| v.pinned(Some("f1"))))?;
	click(-8.0, 2.0)?;
	w.activate_with("graphs-menu", "pin");
	c.wait("the page pinned", || view().is_ok_and(|v| v.pinned(None)))?;
	let drag = || -> Result<(), String> {
		let [x, y] = place(-8.0, -2.0)?;
		c.h.xdotool(&["mousemove", &x, &y])?;
		c.h.pump(80);
		c.h.xdotool(&["mousedown", "1"])?;
		for i in 1..=5 {
			let [x, y] = place(-8.0 + f64::from(i), -2.0)?;
			c.h.xdotool(&["mousemove", &x, &y])?;
			c.h.pump(40);
		}
		c.h.xdotool(&["mouseup", "1"])?;
		c.h.pump(100);
		Ok(())
	};
	let before = window().map_err(|e| e.to_string())?;
	drag()?;
	check(window().is_ok_and(|w| w == before), || {
		"a drag moved a pinned page".into()
	})?;
	w.activate_with("graphs-menu", "pin");
	c.wait("the page let go", || view().is_ok_and(|v| !v.pinned(None)))?;
	drag()?;
	c.wait("the drag pans", || window().is_ok_and(|w| w != before))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
