//! GUI case for parametric and polar graphs entered from Graph Entry/Edit.

use gtk::prelude::*;
use nspire_doc::apps::App;
use nspire_doc::{Document, NewApp, PaneId};

use crate::{Ctx, check, focus_main, tab};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Parametric `x1(t)=cos(t)`, `y1(t)=sin(t)` and polar `r1(θ)=2*cos(3*θ)`, each one undo step; Hide/Show hides
/// and shows the circle by a click; Ctrl+G is back to functions.
pub fn editor_graphs_curves(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("graphs-curves.tns");
	let doc = Document::new(NewApp::Graphs);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let stored = || -> Vec<(Vec<String>, Vec<String>)> {
		match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => g.curves.into_iter().map(|c| (c.names, c.exprs)).collect(),
			_ => Vec::new(),
		}
	};
	let enter = || -> Result<(), String> {
		v.entry.set_position(-1);
		v.entry.grab_focus();
		focus_main(c)?;
		c.h.xdotool(&["key", "Return"]).map(|_| ())
	};
	menu("parametric")?;
	check(
		v.entry_shown() && v.prompt.label() == "x1(t)=" && v.prompt2.label() == "y1(t)=",
		|| format!("{} {:?} {:?}", v.entry_shown(), v.prompt.label(), v.prompt2.label()),
	)?;
	v.entry.set_text("cos(t)");
	v.entry2.set_text("sin(t)");
	c.h.pump(150);
	c.h.shot("graphs-parametric-entry.png")?;
	enter()?;
	c.wait("parametric drawn", || v.curve_names() == ["x1"])?;
	check(!v.entry_shown(), || "Enter hides the entry line".into())?;
	menu("polar")?;
	check(v.prompt.label() == "r1(θ)=", || v.prompt.label().to_string())?;
	v.entry.set_text("2*cos(3*θ)");
	enter()?;
	c.wait("polar drawn", || v.curve_names() == ["x1", "r1"])?;
	let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
	check(
		stored()
			== [
				(s(&["x1", "y1"]), s(&["cos(t)", "sin(t)"])),
				(s(&["r1"]), s(&["2*cos(3*θ)"])),
			],
		|| format!("{:?}", stored()),
	)?;
	c.h.pump(200);
	c.h.shot("graphs-curves.png")?;
	// Attributes: a click on the circle where the rose is far, then medium and dotted (TI: apth 1, apst 1).
	let pens = || -> Vec<(u8, u8)> {
		match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => g.curves.iter().map(|c| (c.weight, c.style)).collect(),
			_ => Vec::new(),
		}
	};
	menu("attributes")?;
	v.click_at(-1.0, 0.0);
	let (dlg, text) = c.h.dialog("Attributes", 10)?;
	check(text.contains("x1") && text.contains("Line weight:"), || text.clone())?;
	for name in ["line-weight", "line-style"] {
		crate::find_named(dlg.upcast_ref(), name)
			.and_then(|w| w.downcast::<gtk::DropDown>().ok())
			.ok_or_else(|| format!("no {name}"))?
			.set_selected(1);
	}
	crate::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("circle medium and dotted", || pens() == [(1, 1), (0, 0)])?;
	c.h.pump(200);
	c.h.shot("graphs-attributes.png")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("Attributes off", || !v.tool_on())?;
	// Hide/Show: a click on the circle where the rose is far hides it; it stays faint until Escape.
	let shown = || -> Vec<bool> {
		match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => g.curves.iter().map(|c| c.visible).collect(),
			_ => Vec::new(),
		}
	};
	menu("hide-show")?;
	check(v.tool_on(), || "Hide/Show is on".into())?;
	v.click_at(-1.0, 0.0);
	c.wait("circle hidden", || shown() == [false, true])?;
	c.h.pump(200);
	c.h.shot("graphs-hide-show.png")?;
	v.click_at(-1.0, 0.0);
	c.wait("circle shown", || shown() == [true, true])?;
	v.click_at(-1.0, 0.0);
	c.wait("circle hidden again", || shown() == [false, true])?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("Hide/Show off", || !v.tool_on())?;
	c.h.xdotool(&["key", "ctrl+g"])?;
	c.wait("entry line back", || v.entry_shown())?;
	check(v.prompt.label() == "f1(x)=", || v.prompt.label().to_string())?;
	// Three visibility steps, the attributes and the polar graph.
	for _ in 0..5 {
		w.activate("undo");
	}
	c.wait("polar undone", || {
		stored().len() == 1 && shown() == [true] && pens() == [(0, 0)]
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}
