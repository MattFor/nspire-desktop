//! GUI case for View ▸ Hide Axes, Grid, Hide Axes End Values and Actions ▸ Delete all on a Graphs page.

use gtk::prelude::*;
use nspire_doc::apps::{App, Graphs, GraphsEdit};
use nspire_doc::{Document, Edit, NewApp, PaneId};

use crate::{Ctx, check, focus_main, tab};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Each View item is one undo step saved as TI writes it (TI session I) and drawn at once; Delete
/// all asks first and leaves an empty page with its grid.
pub fn editor_graphs_view(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("graphs-view.tns");
	let mut doc = Document::new(NewApp::Graphs);
	for (name, body) in [("f1", "sin(x)"), ("f2", "x^2|x>0"), ("f3", "derivative(x^3,x)|0<x<3")] {
		let edit = GraphsEdit::SetFunction {
			name: name.into(),
			expr: nspire_math::parse(body).map_err(|e| e.to_string())?,
		};
		doc.apply(Edit::Graphs { pane: PANE, edit })
			.map_err(|e| e.to_string())?;
	}
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let at = |x: f64| -> Vec<Option<f64>> {
		let values = t.graphs_view().map(|v| v.values_at(x)).unwrap_or_default();
		values.into_iter().map(|v| v.2.filter(|y| y.is_finite())).collect()
	};
	c.wait("graphs end with their domains", || {
		at(2.0)[1..] == [Some(4.0), Some(12.0)] && at(-2.0)[1..] == [None, None] && at(4.0)[1..] == [Some(16.0), None]
	})?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let stored = || -> Result<Graphs, String> {
		match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => Ok(g),
			other => Err(format!("{other:?}")),
		}
	};
	let state = || t.graphs_view().map(|v| v.view_state());
	let names = || t.graphs_view().map(|v| v.axis_names()).unwrap_or_default();
	c.wait("x at the right end of its axis, y at the top", || {
		matches!(&names()[..], [(x, left, down), (y, middle, top)]
			if x == "x" && y == "y" && left > middle && down > top)
	})
	.map_err(|e| format!("{e}: {:?}", names()))?;
	// In the corner of a first quadrant, the names stand beside the end values.
	let window = |xmin: f64, xmax: f64, ymin: f64, ymax: f64| {
		let window = nspire_plot::Window { xmin, xmax, ymin, ymax };
		t.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetWindow(window),
		})
	};
	window(0.0, 10.0, 0.0, 10.0);
	c.wait("the names clear of the end values", || {
		t.graphs_view()
			.is_some_and(|v| v.axis_names().len() == 2 && v.names_are_clear())
	})?;
	w.activate("undo");
	menu("hide-axes")?;
	c.wait("axes hidden", || state() == Some((false, true, 0)))?;
	c.wait("no names of axes", || names().is_empty())?;
	check(!stored()?.axes, || "Hide Axes is saved".into())?;
	// The current Grid item is grey, as in TI, and so is the table item that does not apply.
	let live = |a: &str| w.action_enabled(a);
	check(
		!live("graphs-grid-none") && live("graphs-grid-dots") && live("graphs-grid-lines"),
		|| "only No Grid grey".into(),
	)?;
	check(live("graphs-split-table") && !live("graphs-remove-table"), || {
		"Remove Table grey".into()
	})?;
	check(!live("graphs-select-grid"), || "no grid to select".into())?;
	menu("grid-dots")?;
	c.wait("dot grid", || state() == Some((false, true, 1)))?;
	c.wait("Dotted Grid grey", || {
		live("graphs-grid-none") && !live("graphs-grid-dots")
	})?;
	c.h.pump(150);
	c.h.shot("graphs-dot-grid-no-axes.png")?;
	menu("hide-axes")?;
	menu("grid-lines")?;
	menu("hide-end-values")?;
	c.wait("lined grid, no end values", || state() == Some((true, false, 2)))?;
	let g = stored()?;
	check(g.axes && !g.end_values && g.grid == 2, || {
		format!("{} {} {}", g.axes, g.end_values, g.grid)
	})?;
	c.h.pump(150);
	c.h.shot("graphs-lined-grid.png")?;
	w.activate("undo");
	c.wait("end values back", || state() == Some((true, true, 2)))?;
	// Select ▸ Grid: Line Color then colours the grid, which stays selected until Escape.
	check(live("graphs-select-grid") && !live("line-color"), || {
		"Select Grid is live, Line Color not".into()
	})?;
	menu("select-grid")?;
	c.wait("the grid takes a colour", || live("line-color"))?;
	c.h.pump(150);
	c.h.shot("graphs-grid-selected.png")?;
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.line-color", Some(&"Red".to_variant()))
		.map_err(|e| e.to_string())?;
	let red = nspire_doc::apps::palette_colour("Red");
	c.wait("a red grid", || {
		stored().is_ok_and(|g| Some(g.grid_colour) == red) && live("line-color")
	})?;
	c.h.pump(150);
	c.h.shot("graphs-grid-red.png")?;
	check(t.graphs_view().is_some_and(|v| v.area.is_focus()), || {
		"the graph keeps the keyboard".into()
	})?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the grid let go", || !live("line-color"))?;
	w.activate("undo");
	c.wait("the grey grid back", || {
		stored().is_ok_and(|g| g.grid_colour == nspire_doc::apps::GRID_COLOUR)
	})?;
	menu("delete-all")?;
	c.h.answer("Delete all", "Yes")?;
	c.wait("page emptied", || stored().is_ok_and(|g| g.functions.is_empty()))?;
	check(stored()?.grid == 2, || "Delete all keeps the grid".into())?;
	w.activate("undo");
	c.wait("functions back", || stored().is_ok_and(|g| g.functions.len() == 3))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
