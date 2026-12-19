//! GUI case for Graph Entry/Edit ▸ Scatter Plot and Window / Zoom ▸ Zoom – Data on a Graphs page.

use gtk::prelude::*;
use nspire_doc::apps::{App, COLOURS, Graphs};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Document, Edit, NewApp, PaneId};

use crate::{Ctx, check, focus_main, tab};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn list(name: &str, value: &str) -> Edit {
	Edit::SetVariable {
		problem: 0,
		variable: Variable::new(name, VarKind::List, value),
	}
}

/// Scatter Plot shows `s1  x←` over `y←`. The names of two lists give a dot per pair in TI's first colour, one undo
/// step in TI's form; a name that is no list gets TI's `Invalid input.`. A changed list moves the dots, Zoom – Data
/// frames them, Up brings the plot back into the entry line and its box hides it.
pub fn editor_graphs_scatter(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("graphs-scatter.tns");
	let mut doc = Document::new(NewApp::Graphs);
	for (name, value) in [("xs", "{1,2,3,4}"), ("ys", "{2,4,1,3}")] {
		doc.apply(list(name, value)).map_err(|e| e.to_string())?;
	}
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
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
	let enter = || -> Result<(), String> {
		v.entry2.set_position(-1);
		v.entry2.grab_focus();
		focus_main(c)?;
		c.h.xdotool(&["key", "Return"]).map(|_| ())
	};
	menu("scatter-plot")?;
	c.wait("scatter entry", || v.entry_shown() && v.prompt.label() == "s1  x←")?;
	check(v.prompt2.label() == "y←" && v.prompt2.is_visible(), || {
		v.prompt2.label().into()
	})?;
	v.entry.set_text("xs");
	v.entry2.set_text("nolist");
	enter()?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Invalid input."), || said.clone())?;
	check(stored()?.scatters.is_empty(), || "nothing plotted".into())?;
	v.entry2.set_text("ys");
	enter()?;
	let dots = |want: &[(f64, f64)]| v.scatter_dots("s1").is_some_and(|(shown, p)| shown && p == want);
	c.wait("s1 drawn", || dots(&[(1.0, 2.0), (2.0, 4.0), (3.0, 1.0), (4.0, 3.0)]))?;
	let g = stored()?;
	check(
		g.scatters.len() == 1 && g.scatters[0].x == "xs" && g.scatters[0].colour == COLOURS[0].1,
		|| format!("{:?}", g.scatters),
	)?;
	check(!v.entry_shown(), || "Enter hides the entry line".into())?;
	// TI's own entry shows the label at the third dot (s8, j11).
	c.wait("s1's label", || v.scatter_label("s1").as_deref() == Some("(xs,ys)"))?;
	c.h.pump(150);
	c.h.shot("graphs-scatter.png")?;
	// The dots follow the list.
	t.apply(list("ys", "{5,6,7,8}"));
	c.wait("dots moved", || dots(&[(1.0, 5.0), (2.0, 6.0), (3.0, 7.0), (4.0, 8.0)]))?;
	// Zoom – Data: x 1…4 and y 5…8 with a tenth added at each end.
	let before = v.window();
	menu("zoom-data")?;
	let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
	c.wait("framed", || {
		let w = v.window();
		near(w.xmin, 0.7) && near(w.xmax, 4.3) && near(w.ymin, 4.7) && near(w.ymax, 8.3)
	})?;
	c.h.pump(150);
	c.h.shot("graphs-scatter-zoom-data.png")?;
	w.activate("undo");
	// An undo builds the page's view again.
	c.wait("window back", || t.graphs_view().is_some_and(|v| v.window() == before))?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	// A second plot takes s2; Up shows s1 with its lists and its ticked box, which hides it.
	menu("scatter-plot")?;
	c.wait("s2 entry", || v.entry_shown() && v.prompt.label() == "s2  x←")?;
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("s1 in the entry line", || v.prompt.label() == "s1  x←")?;
	check(
		v.entry.text() == "xs" && v.entry2.text() == "ys" && v.check.is_active(),
		|| format!("{} {} {}", v.entry.text(), v.entry2.text(), v.check.is_active()),
	)?;
	v.check.set_active(false);
	c.wait("s1 hidden", || stored().is_ok_and(|g| !g.scatters[0].visible))?;
	c.wait("its label hidden", || {
		t.graphs_view().is_some_and(|v| v.scatter_label("s1").is_none())
	})?;
	w.activate("undo");
	c.wait("s1 shown", || {
		stored().is_ok_and(|g| g.scatters[0].visible)
			&& t.graphs_view()
				.is_some_and(|v| v.scatter_dots("s1").is_some_and(|s| s.0))
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
