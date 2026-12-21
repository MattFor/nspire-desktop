//! GUI case for parametric and polar graphs entered from Graph Entry/Edit.

use gtk::prelude::*;
use nspire_doc::apps::{App, coordinate_text};
use nspire_doc::{Document, Edit, NewApp, PaneId};

use crate::{Ctx, check, focus_main, tab};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Parametric `x1(t)=cos(t)`, `y1(t)=sin(t)` and polar `r1(θ)=2*cos(3*θ)` typed by keys, each one undo step;
/// Graph Trace on both; Hide/Show hides and shows the circle by a click; Ctrl+G is back to functions; Up in a
/// parametric entry edits x1 and its range.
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
	let typed = |text: &str| -> Result<(), String> {
		c.h.xdotool(&["type", "--delay", "20", text])?;
		c.h.xdotool(&["key", "Return"]).map(|_| ())
	};
	menu("parametric")?;
	check(
		v.entry_shown() && v.prompt.label() == "x1(t)=" && v.prompt2.label() == "y1(t)=",
		|| format!("{} {:?} {:?}", v.entry_shown(), v.prompt.label(), v.prompt2.label()),
	)?;
	let range = || -> Vec<String> { v.range_fields.iter().map(|f| f.text().to_string()).collect() };
	check(range() == ["0", "6.28", "0.13"], || format!("{:?}", range()))?;
	// Enter in x1 goes on to y1; Enter there draws the graph.
	v.entry.grab_focus();
	focus_main(c)?;
	typed("cos(t)")?;
	c.wait("y1 next", || v.entry2.has_focus())?;
	c.h.xdotool(&["type", "--delay", "20", "sin(t)"])?;
	c.h.pump(150);
	c.h.shot("graphs-parametric-entry.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("parametric drawn", || v.curve_names() == ["x1"])?;
	check(!v.entry_shown(), || "Enter hides the entry line".into())?;
	menu("polar")?;
	check(v.prompt.label() == "r1(θ)=", || v.prompt.label().to_string())?;
	v.entry.grab_focus();
	focus_main(c)?;
	typed("2*cos(3*theta)")?;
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
	// Graph Trace: t typed, Right by 0.1 (a 64th of 0 to 2π), Up to the rose in polar coordinates and back.
	let shows = |want: &str| -> Result<(), String> {
		c.wait(want, || v.trace_text().as_deref() == Some(want))
			.map_err(|e| format!("{e}; shows {:?}", v.trace_text()))
	};
	menu("graph-trace")?;
	c.wait("trace on", || v.trace_text().is_some())?;
	focus_main(c)?;
	c.h.xdotool(&["key", "0", "Return"])?;
	shows("x1,y1: ( 1 , 0 ), t= 0")?;
	c.h.xdotool(&["key", "Right"])?;
	let text = |v: f64| coordinate_text(v, nspire_math::format::DisplayDigits::FloatN(4));
	let (x, y) = (text(0.1f64.cos()), text(0.1f64.sin()));
	shows(&format!("x1,y1: ( {x} , {y} ), t= 0.1"))?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("on the rose", || {
		v.trace_text()
			.is_some_and(|t| t.starts_with("r1: ( ") && t.ends_with(" rad )"))
	})?;
	c.h.pump(150);
	c.h.shot("graphs-trace-polar.png")?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("back on the circle", || {
		v.trace_text().is_some_and(|t| t.starts_with("x1,y1: ( "))
	})?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("trace ended", || v.trace_text().is_none())?;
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
	// Up in a new parametric entry shows x1 with its range; Enter stores the new y and tmax, 0 and the step kept
	// exactly.
	menu("parametric")?;
	check(v.prompt.label() == "x2(t)=", || v.prompt.label().to_string())?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Up"])?;
	c.wait("x1 in the entry line", || v.prompt.label() == "x1(t)=")?;
	check(
		v.entry.text() == "cos(t)" && v.entry2.text() == "sin(t)" && range() == ["0", "6.28", "0.13"],
		|| format!("{:?} {:?} {:?}", v.entry.text(), v.entry2.text(), range()),
	)?;
	// Its box, unticked since Hide/Show hid it, shows and hides it.
	check(v.check.is_sensitive() && !v.check.is_active(), || "x1's box".into())?;
	v.check.set_active(true);
	c.wait("x1 shown by its box", || shown() == [true, true])?;
	v.check.set_active(false);
	c.wait("x1 hidden by its box", || shown() == [false, true])?;
	v.entry2.set_text("2*sin(t)");
	v.range_fields[1].set_text("3.5");
	v.entry2.set_position(-1);
	v.entry2.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	let ranges = || -> Vec<[f64; 3]> {
		match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => g.curves.iter().map(|c| c.range).collect(),
			_ => Vec::new(),
		}
	};
	c.wait("x1 redefined", || {
		stored().first().is_some_and(|c| c.1 == s(&["cos(t)", "2*sin(t)"]))
	})?;
	let tau = std::f64::consts::TAU;
	// The step as stored: 13 decimals.
	check(
		ranges()
			.first()
			.is_some_and(|r| r[..2] == [0.0, 3.5] && (r[2] - tau / 48.0).abs() < 1e-12),
		|| format!("{:?}", ranges()),
	)?;
	// Down from the y row goes to the next slot, x2; Down again to x3. A graph entered there is x3, y3 (TI e09).
	menu("parametric")?;
	check(v.prompt.label() == "x2(t)=", || v.prompt.label().to_string())?;
	check(!v.check.is_sensitive(), || "a new slot's box".into())?;
	v.entry2.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Down"])?;
	c.wait("x3 in the entry line", || v.prompt.label() == "x3(t)=")?;
	v.entry.set_text("t");
	v.entry2.set_text("t^2");
	v.entry2.set_position(-1);
	v.entry2.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("x3 drawn", || v.curve_names() == ["x1", "r1", "x3"])?;
	check(stored()[2].0 == s(&["x3", "y3"]), || format!("{:?}", stored()))?;
	// x3, the redefinition, five visibility steps, the attributes and the polar graph.
	for _ in 0..9 {
		w.activate("undo");
	}
	c.wait("polar undone", || {
		stored().len() == 1 && shown() == [true] && pens() == [(0, 0)]
	})?;
	check(stored()[0].1 == s(&["cos(t)", "sin(t)"]), || format!("{:?}", stored()))?;
	// A read-only page takes no redefinition, from the y row or a range field, and its box is insensitive.
	t.apply(Edit::SetSetting {
		name: "readOnlyMode".into(),
		value: "1".into(),
	});
	c.wait("read-only", || t.is_read_only() && !v.check.is_sensitive())?;
	menu("parametric")?;
	v.entry.set_text("t");
	v.entry2.set_text("9");
	v.range_fields[1].set_text("1");
	v.range_fields[1].emit_activate();
	v.entry2.emit_by_name::<()>("activate", &[]);
	c.h.pump(300);
	check(
		stored().len() == 1 && stored()[0].1 == s(&["cos(t)", "sin(t)"]) && (ranges()[0][1] - tau).abs() < 1e-12,
		|| format!("{:?} {:?}", stored(), ranges()),
	)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}
