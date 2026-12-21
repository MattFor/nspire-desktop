//! Sliders on a Geometry page.

use super::*;

/// A slider on a Geometry page is in one place with and without the analytic window, whose graph follows it; keys on
/// it do not reach the page, and Move, its place and Delete are stored.
pub(super) fn editor_slider_geometry(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Geometry);
	c.wait("Geometry", || t.geometry_view().is_some())?;
	focus_main(c)?;
	let view = || t.geometry_view().ok_or("no Geometry view");
	activate_with(c, "geometry-menu", "insert-slider")?;
	let (dlg, _) = c.h.dialog("Slider Settings", 10)?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	let sliders = || view().map(|v| v.sliders.controls()).unwrap_or_default();
	c.wait("a slider", || {
		sliders().len() == 1 && stored(&t, "v1").as_deref() == Some("1")
	})?;
	focus_main(c)?;
	c.h.pump(200);
	// It can be moved from the place it got.
	let place = || {
		t.doc
			.borrow()
			.pane(PANE)
			.ok()
			.and_then(|p| Some(p.sliders().first()?.place))
	};
	let first = place();
	c.h.xdotool(&["key", "Down", "Down", "Return"])?;
	c.wait("moved", || place() != first)?;

	// The analytic window: one slider for the page and the window, and a graph with it.
	activate_with(c, "geometry-menu", "analytic-window")?;
	c.wait("the window", || view().is_ok_and(|v| v.graphs().is_some()))?;
	let g = view()?.graphs().ok_or("no window")?;
	g.entry.set_text("v1*x+k");
	g.entry.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	let (dlg, _) = c.h.dialog("Create Sliders", 10)?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("a slider for k too", || sliders().len() == 2)?;
	let at = |x: f64| {
		let g = view().ok()?.graphs()?;
		g.values_at(x).first().and_then(|f| f.2)
	};
	c.wait("the graph", || at(2.0) == Some(3.0))?;
	focus_main(c)?;
	let s = sliders().remove(0);
	s.root.grab_focus();
	c.h.xdotool(&["key", "Right"])?;
	c.wait("the graph follows", || {
		at(2.0) == Some(5.0) && stored(&t, "v1").as_deref() == Some("2.")
	})?;
	c.h.pump(200);
	c.h.shot("slider-geometry.png")?;
	keep_sample(&t, "slider-geometry")?;
	w.activate("undo");
	c.wait("undo", || {
		at(2.0) == Some(3.0) && stored(&t, "v1").as_deref() == Some("1")
	})?;
	check(drawn(c) == 2, || format!("{} sliders drawn", drawn(c)))?;

	activate_with(c, "geometry-menu", "analytic-window")?;
	c.wait("no window", || view().is_ok_and(|v| v.graphs().is_none()))?;
	check(sliders().len() == 2, || format!("{} sliders", sliders().len()))?;
	let s = sliders().remove(1);
	s.root.grab_focus();
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("deleted", || sliders().len() == 1)?;
	check(stored(&t, "k").is_some(), || "the variable stays".into())
}
