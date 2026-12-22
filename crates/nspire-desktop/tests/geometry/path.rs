//! Trace ▸ Path Plot on a Graphs page.

use super::*;

/// Path Plot stands at the window's left edge until Play; an arrow stops it and steps, a number goes to its value,
/// and Path Setup sets the step. Escape gives the whole graph back.
pub fn editor_graphs_path_plot(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "2"])?;
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	let g = t.graphs_view().ok_or("no Graphs view")?;
	g.entry.set_text("x^2/4-3");
	g.entry.set_position(-1);
	g.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1", || {
		!g.entry_shown() && g.values_at(0.0).iter().any(|f| f.1 && f.2 == Some(-3.0))
	})?;

	w.activate_with("graphs-menu", "path-function");
	c.wait("the path", || g.path_state() == Some((-10.0, false)))?;
	check(g.trace_text().as_deref() == Some("f1: ( \u{2212}10 , 22 )"), || {
		format!("{:?}", g.trace_text())
	})?;
	crate::common::find_button(g.root.upcast_ref(), "Play")
		.ok_or("no Play")?
		.emit_clicked();
	c.wait("it plays", || {
		g.path_state().is_some_and(|(x, plays)| plays && x > -9.0)
	})?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Right"])?;
	c.wait("a step stops it", || g.path_state().is_some_and(|(_, plays)| !plays))?;
	c.h.xdotool(&["key", "2"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("x=2", || g.path_state() == Some((2.0, false)))?;
	c.h.shot("graphs-path-plot.png")?;
	c.h.xdotool(&["key", "Up"])?;
	c.h.pump(200);
	c.h.shot("graphs-path-plot-future.png")?;

	w.activate_with("graphs-menu", "path-setup");
	let (dlg, body) = c.h.dialog("Path Setup", 10)?;
	check(body.contains("Path Step:") && body.contains("Show Future Path"), || {
		body.clone()
	})?;
	crate::find_named(dlg.upcast_ref(), "path-step")
		.and_then(|w| w.downcast::<gtk::Entry>().ok())
		.ok_or("no path-step")?
		.set_text("0.5");
	crate::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("it begins again", || g.path_state() == Some((-10.0, false)))?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Right"])?;
	c.wait("a step of 0.5", || g.path_state() == Some((-9.5, false)))?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("no path", || g.path_state().is_none())
}

/// A Geometry page has Path Plot too: Plane Geometry says that it shows no graph, the analytic window plots its own.
/// Select ▸ Grid is grey without a grid, and gives the window's grid to Line Color.
pub fn editor_geometry_path_plot(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let run = |command: &str| w.activate_with("geometry-menu", command);
	run("path-function");
	let said = c.h.answer("Information", "OK")?;
	check(said.contains("no function graph"), || said.clone())?;
	check(!w.action_enabled("graphs-select-grid"), || "no grid to select".into())?;

	run("analytic-window");
	let graphs = || t.geometry_view().and_then(|v| v.graphs());
	c.wait("the window", || graphs().is_some_and(|g| g.entry_shown()))?;
	focus_main(c)?;
	c.h.xdotool(&["type", "x*x-4"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1", || {
		t.geometry_view().is_some_and(|v| v.curve_value("f1", 2.0) == Some(0.0))
	})?;
	run("path-function");
	let state = || graphs().and_then(|g| g.path_state());
	c.wait("the path", || state().is_some_and(|(_, plays)| !plays))?;
	let from = state().map_or(0.0, |s| s.0);
	focus_main(c)?;
	c.h.xdotool(&["key", "Right"])?;
	c.wait("a step", || state().is_some_and(|(x, _)| x > from))?;
	c.h.pump(150);
	c.h.shot("geometry-path-plot.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("no path", || state().is_none())?;

	run("grid-lines");
	c.wait("a grid", || w.action_enabled("graphs-select-grid"))?;
	check(!w.action_enabled("line-color"), || "nothing to colour yet".into())?;
	w.activate_with("graphs-select-grid", "select-grid");
	c.wait("the grid takes a colour", || w.action_enabled("line-color"))?;
	w.activate_with("line-color", "Red");
	let red = nspire_doc::apps::palette_colour("Red");
	c.wait("a red grid", || match t.doc.borrow().pane(PAGE).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Graphs(g)) => Some(g.grid_colour) == red,
		_ => false,
	})?;
	c.h.pump(150);
	c.h.shot("geometry-grid-red.png").map(drop)
}
