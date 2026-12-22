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

/// A tangent on a graph follows a slider while its thumb is held and while it plays, before a value is stored.
pub(super) fn editor_slider_tangent(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Graphs);
	c.wait("Graphs", || t.graphs_view().is_some())?;
	focus_main(c)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	v.entry.set_text("a*x^2");
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	let (dlg, _) = c.h.dialog("Create Sliders", 10)?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("the graph", || v.values_at(1.0).first().and_then(|f| f.2) == Some(1.0))?;
	w.activate_with("graphs-menu", "tangent");
	let page = t
		.doc
		.borrow()
		.pane(PANE)
		.and_then(|p| Geometry::of(&p))
		.map_err(|e| e.to_string())?;
	let [x, y] = page.to_page([1.0, 1.0]);
	for _ in 0..2 {
		v.figure().ok_or("no figure")?.click_page(x, y);
	}
	let equation = || {
		let marks = t.graphs_view().and_then(|g| g.figure()).map(|f| f.mark_texts());
		marks.into_iter().flatten().find(|m| m.starts_with("y="))
	};
	c.wait("its equation", || equation().is_some_and(|m| m.starts_with("y=2")))?;
	w.activate_with("graphs-menu", "pointer");
	focus_main(c)?;

	let s = t.graphs_view().ok_or("no Graphs view")?.sliders.controls().remove(0);
	c.h.pump(200);
	let (x, y) = on_screen(c, &s, s.thumb_at().ok_or("no thumb")?)?;
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "mousedown", "1"])?;
	for i in 1..=30 {
		c.h.xdotool(&["mousemove", &(x - i * 6).to_string(), &y.to_string()])?;
	}
	c.wait("the tangent follows before the button is up", || {
		s.label() == "a = \u{2212}5." && equation().is_some_and(|m| m.starts_with("y=-10"))
	})
	.map_err(|e| format!("{e}: {}, {:?}", s.label(), equation()))?;
	check(stored(&t, "a").as_deref() == Some("1"), || {
		"a drag stores nothing before it ends".into()
	})?;
	c.h.shot("slider-tangent.png")?;
	let held = equation();
	c.h.xdotool(&["mouseup", "1"])?;
	c.wait("the value stored", || stored(&t, "a").as_deref() == Some("\u{2212}5."))?;
	check(equation() == held, || format!("{held:?}, then {:?}", equation()))?;

	let play = || {
		let s = t.graphs_view().and_then(|g| g.sliders.controls().into_iter().next());
		s.ok_or("no slider")?
			.root
			.activate_action("slider.animate", None)
			.map_err(|e| e.to_string())
	};
	play()?;
	c.wait("the tangent follows the animation", || {
		equation().is_some_and(|m| m.starts_with("y=6"))
	})?;
	check(stored(&t, "a").as_deref() == Some("\u{2212}5."), || {
		"an animation stores nothing".into()
	})?;
	play()?;
	c.wait("the animation stores its last value", || {
		stored(&t, "a").as_deref() != Some("\u{2212}5.")
	})
}
