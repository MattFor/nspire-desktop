//! Graph Entry/Edit ▸ Diff Eq.

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// `y1'=` with an initial condition: the slope field and the solution curve, a second condition, Runge-Kutta from the
/// dialog, a system of two with its direction field, and undo back to an empty page.
pub fn editor_graphs_diff_eq(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join("graphs-diff-eq.tns");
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
	let stored = || t.doc.borrow().diff_eq(PANE);
	// Where a solution is at x, by its nearest point.
	let at = |name: &str, x: f64| {
		let curves = view().ok()?.solution_curves();
		let points = &curves.iter().find(|s| s.0 == name)?.1;
		points
			.iter()
			.min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()))
			.map(|p| p.1)
	};
	let near = |name: &str, x: f64, y: f64, within: f64| at(name, x).is_some_and(|v| (v - y).abs() < within);
	menu("diff-eq")?;
	let v = view()?;
	c.wait("entry", || v.entry_shown() && v.prompt.label() == "y1'=")?;
	focus_main(c)?;
	// Enter without an equation, then with a condition TI refuses.
	v.entry.set_text("0.2*y1");
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Tab", "Tab"])?;
	c.h.xdotool(&["type", "0"])?;
	c.h.xdotool(&["key", "Tab"])?;
	c.h.xdotool(&["type", "one"])?;
	c.h.xdotool(&["key", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Invalid initial condition value"), || said.clone())?;
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+a", "1"])?;
	c.h.pump(100);
	c.h.shot("graphs-diff-eq-entry.png")?;
	c.h.xdotool(&["key", "Return"])?;
	// Euler with a step of 0.1: 1.02^(10 x).
	c.wait("a solution", || near("y1_1", 5.0, 1.02f64.powi(50), 1e-9))
		.map_err(|e| format!("{e}: {:?} {:?}", at("y1_1", 5.0), stored()))?;
	check(!v.entry_shown(), || "Enter hides the entry line".into())?;
	check(v.field_size() > 100, || format!("{} lines", v.field_size()))?;
	c.h.pump(150);
	c.h.shot("graphs-diff-eq.png")?;
	// A click picks the curve, and it stays so when the page is read again.
	let (width, height) = (f64::from(v.area.width()), f64::from(v.area.height()));
	let point = gtk::graphene::Point::new(
		(0.75 * width) as f32,
		((6.67 - 1.02f64.powi(50)) / 13.34 * height) as f32,
	);
	let p = v.area.compute_point(&w.win, &point).ok_or("no place")?;
	let (x, y) = (p.x().round().to_string(), p.y().round().to_string());
	c.h.xdotool(&["mousemove", &x, &y])?;
	c.h.pump(60);
	c.h.xdotool(&["click", "1"])?;
	c.wait("the solution picked", || v.picked_graph().as_deref() == Some("y1_1"))?;
	t.refresh_math();
	c.h.pump(100);
	check(v.picked_graph().as_deref() == Some("y1_1"), || {
		"a new reading let the solution go".into()
	})?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("let go", || !v.has_picked())?;
	// Trace starts on the curve at the middle of the window and goes from plotted point to plotted point.
	menu("graph-trace")?;
	focus_main(c)?;
	v.area.grab_focus();
	c.h.xdotool(&["key", "Right"])?;
	c.wait("a traced solution", || {
		v.trace_text()
			.is_some_and(|t| t.contains("y1_1") && t.contains("( 0.1 , 1.02 ), x= 0.1"))
	})
	.map_err(|e| format!("{e}: {:?}", v.trace_text()))?;
	// The next entry is y2'; Up goes back to the first with its condition, where one more is added.
	menu("diff-eq")?;
	c.wait("y2", || v.prompt.label() == "y2'=")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("y1 again", || v.prompt.label() == "y1'=" && v.entry.text() == "0.2*y1")?;
	let button = |name: &str| {
		crate::find_named(v.root.upcast_ref(), name)
			.and_downcast::<gtk::Button>()
			.ok_or_else(|| format!("no {name} button"))
	};
	button("add-initial-condition")?.emit_clicked();
	c.h.pump(100);
	c.h.xdotool(&["type", "1"])?;
	// An x without its y is not dropped.
	c.h.xdotool(&["key", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Wrong number of initial conditions"), || said.clone())?;
	focus_main(c)?;
	c.h.pump(100);
	c.h.xdotool(&["key", "Tab"])?;
	c.h.xdotool(&["type", "2"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("two solutions", || {
		near("y1_2", 1.0, 2.0, 1e-12) && near("y1_1", 0.0, 1.0, 1e-12)
	})?;
	// Runge-Kutta is nearer to the exact solution.
	menu("diff-eq")?;
	c.wait("entry again", || v.entry_shown())?;
	button("diffeq-parameters")?.emit_clicked();
	let (dialog, _) = c.h.dialog("Differential Equation", 10)?;
	c.h.pump(150);
	c.h.shot("graphs-diff-eq-dialog.png")?;
	crate::find_named(dialog.upcast_ref(), "solution-method")
		.and_downcast::<gtk::DropDown>()
		.ok_or("no method")?
		.set_selected(1);
	drop(dialog);
	c.h.answer("Differential Equation", "OK")?;
	c.wait("Runge-Kutta", || near("y1_1", 5.0, 1f64.exp(), 1e-3))
		.map_err(|e| format!("{e}: {:?}", at("y1_1", 5.0)))?;
	// A second equation needs its value in every condition.
	focus_main(c)?;
	v.entry.set_text("-y1");
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Wrong number of initial conditions"), || said.clone())?;
	focus_main(c)?;
	// `...`, x and y of the first condition; the add button, x and y of the second.
	for value in ["0", "3"] {
		c.h.xdotool(&["key", "Tab", "Tab", "Tab"])?;
		c.h.xdotool(&["type", value])?;
	}
	c.h.pump(100);
	c.h.shot("graphs-diff-eq-system-entry.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the system", || {
		near("y2_2", 1.0, 3.0, 1e-12) && near("y2_1", 0.0, 0.0, 1e-12)
	})
	.map_err(|e| format!("{e}: {:?}", stored()))?;
	let de = stored().ok_or("no system")?;
	check(
		de.name == "de1" && de.drawn() == [0, 1] && de.solutions.len() == 8,
		|| format!("{de:?}"),
	)?;
	c.wait("the field of the first equation", || {
		t.graphs_view().is_some_and(|v| v.field_size() > 100)
	})?;
	c.h.pump(150);
	c.h.shot("graphs-diff-eq-system.png")?;
	for _ in 0..4 {
		w.activate("undo");
	}
	c.wait("undone", || stored().is_none())
		.map_err(|e| format!("{e}: {:?}", stored()))?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}
