//! Sliders on a Data & Statistics page.

use super::*;
use nspire_doc::apps::App;

/// A slider on a plot: the plotted value follows it at once, a spreadsheet cell of another page when it rests, and
/// undo takes both back.
pub(super) fn editor_slider_datastats(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if !giac("editor_slider_datastats") {
		return Ok(());
	}
	let t = w.new_document();
	focus_main(c)?;
	c.wait("Press menu page", || w.action_enabled("insert-lists"))?;
	c.h.xdotool(&["key", "4"])?;
	c.wait("Lists", || t.lists_view().is_some())?;
	for (name, value) in [("xs", "{1,2,3,4,5}"), ("ys", "{9,7,6,4,2}")] {
		t.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new(name, VarKind::List, value),
		});
	}
	w.activate("insert-datastats");
	c.wait("Data & Statistics", || t.datastats_view().is_some())?;
	for (horizontal, name) in [(true, "xs"), (false, "ys")] {
		let v = t.datastats_view().ok_or("no Data & Statistics view")?;
		v.set_variable(horizontal, Some(name.into()));
	}
	c.wait("a plot", || t.datastats_view().is_some_and(|v| v.dots().len() == 5))?;
	focus_main(c)?;

	activate_with(c, "datastats-menu", "insert-slider")?;
	let (dlg, _) = c.h.dialog("Slider Settings", 10)?;
	let field = |name: &str| {
		find_named(dlg.upcast_ref(), name)
			.and_then(|f| f.downcast::<gtk::Entry>().ok())
			.ok_or_else(|| format!("no field {name}"))
	};
	field("value")?.set_text("3");
	field("minimum")?.set_text("1");
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	let slider = || t.datastats_view().and_then(|v| v.sliders.controls().pop());
	c.wait("a slider", || slider().is_some())?;
	check(stored(&t, "v1").as_deref() == Some("3"), || {
		format!("{:?}", stored(&t, "v1"))
	})?;
	// A cell of the Lists page, where v1 without the mark is the cell V1.
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Lists again", || t.lists_view().is_some())?;
	focus_main(c)?;
	c.h.xdotool(&["type", "=2*'v1"])?;
	c.h.xdotool(&["key", "Return"])?;
	let cell = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns.first().and_then(|c| Some(c.cells.first()?.data.clone())),
		_ => None,
	};
	c.wait("the cell", || cell().as_deref() == Some("6"))
		.map_err(|e| format!("{e}: {:?}", cell()))?;
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("the slider again", || slider().is_some())?;

	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	activate_with(c, "datastats-menu", "plot-value")?;
	v.entry.set_text("v1");
	v.entry.emit_activate();
	let labels = || t.datastats_view().map(|v| v.plotted_labels()).unwrap_or_default();
	c.wait("a value plotted", || labels() == ["v2:=3."])
		.map_err(|e| format!("{e}: {:?}", labels()))?;

	let s = slider().ok_or("no slider")?;
	focus_main(c)?;
	c.h.pump(200);
	let thumb = s.thumb_at().ok_or("no thumb")?;
	let (x, y) = on_screen(c, &s, thumb)?;
	let before = s.computed();
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "mousedown", "1"])?;
	for i in 1..=60 {
		c.h.xdotool(&["mousemove", &(x + i * 3).to_string(), &y.to_string()])?;
	}
	c.wait("the plot follows before the button is up", || labels() == ["v2:=5."])?;
	check(stored(&t, "v1").as_deref() == Some("3"), || {
		"a drag stores nothing before it ends".into()
	})?;
	c.h.shot("slider-datastats.png")?;
	c.h.xdotool(&["mouseup", "1"])?;
	c.wait("the value and the cell stored", || {
		stored(&t, "v1").as_deref() == Some("5.") && cell().as_deref() == Some("10.")
	})
	.map_err(|e| format!("{e}: {:?} {:?}", stored(&t, "v1"), cell()))?;
	check(s.computed() - before <= 5, || {
		format!("5 values passed, {} computed", s.computed() - before)
	})?;
	// The cells that follow are a step of their own, as after any other change of a variable.
	w.activate("undo");
	c.wait("the cell is back", || cell().as_deref() == Some("6"))?;
	w.activate("undo");
	c.wait("the value is back", || {
		stored(&t, "v1").as_deref() == Some("3") && slider().is_some_and(|s| s.label() == "v1 = 3.")
	})
	.map_err(|e| format!("{e}: {:?} {:?} {:?}", stored(&t, "v1"), cell(), labels()))?;
	check(drawn(c) == 1, || format!("{} sliders drawn", drawn(c)))?;
	keep_sample(&t, "slider-datastats")
}
