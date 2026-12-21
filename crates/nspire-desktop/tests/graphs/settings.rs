//! Settings ▸ Settings... on a Graphs page.

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Graphs & Geometry Settings: Display Digits and Graphing Angle reach the graphs and Trace, the grid and the end
/// values the page, and plot labels hide until their graph is traced; all one undo step.
pub fn editor_graphs_settings(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join("graphs-settings.tns");
	let mut doc = Document::new(NewApp::Graphs);
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: nspire_math::parse("sin(x)").map_err(|e| e.to_string())?,
		},
	})
	.map_err(|e| e.to_string())?;
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let view = || t.graphs_view().ok_or_else(|| "no Graphs view".to_owned());
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let value = |x: f64| view().ok().and_then(|v| v.values_at(x).first().and_then(|f| f.2));
	c.wait("radians", || {
		value(90.0).is_some_and(|y| (y - 90f64.sin()).abs() < 1e-9)
	})?;
	let labels = || view().map(|v| v.function_labels()).unwrap_or_default();
	c.wait("a label", || labels() == ["f1"])?;
	menu("settings")?;
	let (dlg, body) = c.h.dialog("Graphs & Geometry Settings", 10)?;
	for text in [
		"Graphing Angle:",
		"Geometry Angle:",
		"Grid:",
		"Automatically hide plot labels",
	] {
		check(body.contains(text), || body.clone())?;
	}
	for (name, at) in [("gg_ddig", 7), ("gg_graphang", 2), ("gg_grid", 2)] {
		crate::find_named(dlg.upcast_ref(), name)
			.and_then(|w| w.downcast::<gtk::DropDown>().ok())
			.ok_or_else(|| format!("no {name}"))?
			.set_selected(at);
	}
	for (name, on) in [("gg_hideplotlabels", true), ("gg_axisendv", false)] {
		crate::find_named(dlg.upcast_ref(), name)
			.and_then(|w| w.downcast::<gtk::CheckButton>().ok())
			.ok_or_else(|| format!("no {name}"))?
			.set_active(on);
	}
	c.h.pump(200);
	c.h.shot("graphs-settings.png")?;
	crate::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("degrees", || value(90.0) == Some(1.0))?;
	let page = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => (g.grid, g.end_values),
		_ => (0, true),
	};
	check(page() == (2, false), || format!("{:?}", page()))?;
	c.wait("the label is hidden", || labels().is_empty())?;
	menu("graph-trace")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("six digits", || {
		view().is_ok_and(|v| v.trace_text().is_some_and(|t| t == "f1: ( 3 , 0.052336 )"))
	})
	.map_err(|e| format!("{e}: {:?}", view().ok().and_then(|v| v.trace_text())))?;
	check(labels() == ["f1"], || "the traced graph has its label".into())?;
	c.h.shot("graphs-settings-after.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	w.activate("undo");
	c.wait("undone", || {
		page() == (0, true) && value(90.0).is_some_and(|y| y != 1.0)
	})?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// Zoom – User goes back to the window the user made; the other zoom items are not such windows. Zoom – Decimal is a
/// pixel wider while the entry line shows.
pub fn editor_graphs_zoom_user(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join("graphs-zoom.tns");
	let doc = Document::new(NewApp::Graphs);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let zoom = |cmd: &str, xs: [f64; 2]| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())?;
		c.wait(cmd, || [v.window().xmin, v.window().xmax] == xs)
			.map_err(|e| format!("{e}: {:?}", v.window()))
	};
	v.set_window(nspire_plot::Window {
		xmin: -3.0,
		xmax: 5.0,
		..nspire_plot::Window::STANDARD
	});
	zoom("zoom-user", [-3.0, 5.0])?;
	zoom("zoom-standard", [-10.0, 10.0])?;
	zoom("zoom-quadrant-1", [-4.0, 20.0])?;
	zoom("zoom-user", [-3.0, 5.0])?;
	v.show_entry(true, false);
	zoom("zoom-decimal", [-32.0, 32.0])?;
	v.show_entry(false, false);
	zoom("zoom-decimal", [-31.95, 31.95])?;
	zoom("zoom-user", [-3.0, 5.0])?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
