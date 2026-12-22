//! GUI cases for Graphs pages.

mod analysis;
mod analyze;
mod attributes;
mod conics;
mod curves;
mod diffeq;
mod image;
mod pages;
mod pick;
mod relation;
mod scatter;
mod sequence;
mod settings;
mod slow;
mod table;
mod tablescroll;
mod template;
mod trace_all;
mod view;
pub use analysis::editor_graphs_analyze_follow;
pub use analyze::editor_graphs_analyze;
pub use attributes::TESTS;
pub use conics::editor_graphs_conics;
pub use curves::editor_graphs_curves;
pub use diffeq::editor_graphs_diff_eq;
pub use image::{editor_geometry_image, editor_graphs_image};
pub use pages::editor_graphs_pages;
pub use pick::editor_graphs_delete;
pub use relation::editor_graphs_relation;
pub use scatter::editor_graphs_scatter;
pub use sequence::editor_graphs_sequence;
pub use settings::{editor_graphs_settings, editor_graphs_zoom_user};
pub use slow::editor_graphs_slow;
pub use table::editor_graphs_table;
pub use tablescroll::editor_graphs_table_scroll;
pub use template::editor_graphs_template;
pub use trace_all::editor_graphs_trace_all;
pub use view::editor_graphs_view;

use gtk::prelude::*;
use nspire_doc::apps::{App, COLOURS};
use nspire_doc::apps::{GraphsEdit, Window};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Document, Edit, NewApp, PaneId};

use super::{Ctx, calc_type, check, focus_main, keep_sample, tab};

const GRAPHS: PaneId = PaneId {
	problem: 0,
	page: 1,
	pane: 0,
};

/// Insert ▸ Graphs after a Calculator page. Functions typed in the entry line take TI's colours and stored forms;
/// Enter hides the line, Ctrl+G brings it back with the next name, Up steps back to an earlier function and its
/// box hides it. The graphs read the Calculator's variables and follow a change of them.
pub fn editor_graphs(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Calculator", || tab(c).is_ok_and(|t| t.calc_view().is_some()))?;
	let (_, r) = calc_type(c, "a:=2", false)?;
	check(r == "2", || r.clone())?;
	w.activate("insert-graphs");
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	check(v.entry_shown() && v.prompt.label() == "f1(x)=", || {
		format!("entry line {} {:?}", v.entry_shown(), v.prompt.label())
	})?;
	let at = |name: &str, x: f64| v.values_at(x).into_iter().find(|f| f.0 == name).and_then(|f| f.2);
	let enter = |text: &str| -> Result<(), String> {
		v.entry.set_text(text);
		v.entry.set_position(-1);
		v.entry.grab_focus();
		focus_main(c)?;
		c.h.xdotool(&["key", "Return"]).map(|_| ())
	};
	// A redraw (the theme known at the first draw, a variable) keeps what is typed.
	v.entry.set_text("x^2-");
	v.reload();
	check(v.entry.text() == "x^2-", || v.entry.text())?;
	enter("x^2-3")?;
	c.wait("f1 drawn", || at("f1", 2.0) == Some(1.0))?;
	check(!v.entry_shown(), || "Enter hides the entry line".into())?;
	c.h.xdotool(&["key", "ctrl+g"])?;
	c.wait("entry line back", || v.entry_shown())?;
	check(v.prompt.label() == "f2(x)=" && !v.check.is_active(), || {
		format!("{:?} ticked {}", v.prompt.label(), v.check.is_active())
	})?;
	enter("a*x")?;
	c.wait("f2 drawn with the Calculator's a", || at("f2", 3.0) == Some(6.0))?;
	let graphs = || match t.doc.borrow().pane(GRAPHS).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => Ok(g),
		other => Err(format!("{other:?}")),
	};
	let g = graphs()?;
	let stored: Vec<(&str, &str, u32)> = g
		.functions
		.iter()
		.map(|f| (f.name.as_str(), f.expr.as_str(), f.colour))
		.collect();
	check(
		stored == [("f1", "x^(2)-3", COLOURS[0].1), ("f2", "a*x", COLOURS[1].1)],
		|| format!("{stored:?}"),
	)?;
	check(!g.entry_line, || "Enter saves the entry line hidden".into())?;
	let marks = v.mark_texts();
	check(marks[..4] == ["\u{2212}10", "10", "6.67", "\u{2212}6.67"], || {
		format!("{marks:?}")
	})?;
	c.h.shot("graphs-two-functions.png")?;
	// Up steps back through the functions; f1's box hides it.
	c.h.xdotool(&["key", "ctrl+g"])?;
	c.wait("entry line", || v.entry_shown())?;
	check(!graphs()?.entry_line, || "Ctrl+G is no edit".into())?;
	t.flush();
	check(graphs()?.entry_line, || "a save stores the entry line shown".into())?;
	c.h.xdotool(&["key", "Up", "Up"])?;
	c.wait("f1 in the entry line", || v.prompt.label() == "f1(x)=")?;
	check(v.entry.text() == "x^2-3" && v.check.is_active(), || v.entry.text())?;
	v.check.set_active(false);
	c.wait("f1 hidden", || graphs().is_ok_and(|g| !g.functions[0].visible))?;
	check(v.values_at(0.0).first().is_some_and(|f| !f.1), || {
		format!("{:?}", v.values_at(0.0))
	})?;
	// A new value of a redraws f2.
	t.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("a", VarKind::Number, "3"),
	});
	c.wait("f2 follows a", || at("f2", 3.0) == Some(9.0))?;
	c.h.shot("graphs-hidden-and-redefined.png")?;
	keep_sample(&t, "graphs-ui")?;
	w.activate("undo");
	w.activate("undo");
	c.wait("f1 shown again", || graphs().is_ok_and(|g| g.functions[0].visible))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	eight_functions(c)?;
	zoom(c)?;
	trace(c)
}

/// The eight functions of nspire-doc's `graphs-eight` sample, for a side-by-side look with TI's drawing of it:
/// seven colours and the first again, poles, a domain edge, a corner.
fn eight_functions(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let mut doc = Document::new(NewApp::Graphs);
	let pane = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	let list = [
		"x^2", "sin(x)", "1/(x-2)", "x^3-2*x", "√(x)", "ln(x)", "abs(x)-3", "tan(x)",
	];
	for (i, e) in list.iter().enumerate() {
		let edit = GraphsEdit::SetFunction {
			name: format!("f{}", i + 1),
			expr: nspire_math::parse(e).map_err(|e| e.to_string())?,
		};
		doc.apply(Edit::Graphs { pane, edit }).map_err(|e| e.to_string())?;
	}
	let path = c.docs.join("graphs-eight.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let v = tab(c)?.graphs_view().ok_or("no Graphs view")?;
	c.wait("all eight compiled", || {
		v.values_at(1.0).iter().filter(|f| f.2.is_some()).count() == 8
	})?;
	let values = v.values_at(4.0);
	let near = |i: usize, want: f64| values[i].2.is_some_and(|y| (y - want).abs() < 1e-9);
	check(near(2, 0.5) && near(4, 2.0) && near(6, 1.0), || format!("{values:?}"))?;
	// TI's blue on a light page; lighter on a dark one (MattFor's look), so it reads.
	let fg = v.area.color();
	let dark = 0.2126 * fg.red() + 0.7152 * fg.green() + 0.0722 * fg.blue() > 0.5;
	let want = nspire_plot::page_colour(COLOURS[0].0, dark);
	c.wait("f1's colour for the page", || {
		v.drawn_colours().first() == Some(&Some(want))
	})
	.map_err(|e| format!("{e}: {:06x?}", v.drawn_colours()))?;
	c.h.shot("graphs-eight.png")?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}

/// Graph Trace on sin(x) and 1/(x-2), as TI 6.3 traced them: from x = 0 in steps of 0.3, Up to the next function,
/// a typed x, Escape.
fn trace(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let mut doc = Document::new(NewApp::Graphs);
	let pane = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	for (name, e) in [("f1", "sin(x)"), ("f2", "1/(x-2)")] {
		let edit = GraphsEdit::SetFunction {
			name: name.into(),
			expr: nspire_math::parse(e).map_err(|e| e.to_string())?,
		};
		doc.apply(Edit::Graphs { pane, edit }).map_err(|e| e.to_string())?;
	}
	let path = c.docs.join("graphs-trace.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let v = tab(c)?.graphs_view().ok_or("no Graphs view")?;
	c.wait("compiled", || v.values_at(0.0).iter().all(|f| f.2.is_some()))?;
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&"graph-trace".to_variant()))
		.map_err(|e| e.to_string())?;
	let shows = |want: &str| -> Result<(), String> {
		c.wait(want, || v.trace_text().as_deref() == Some(want))
			.map_err(|e| format!("{e}; shows {:?}", v.trace_text()))
	};
	shows("f1: ( 0 , 0 )")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Right"])?;
	shows("f1: ( 0.3 , 0.2955 )")?;
	c.h.xdotool(&["key", "Right", "Right", "Right", "Right"])?;
	shows("f1: ( 1.5 , 0.9975 )")?;
	// The step to 1.8 crosses the maximum: Trace stops there and names it, then goes on to 1.8.
	c.h.xdotool(&["key", "Right"])?;
	shows("f1: ( 1.571 , 1 )")?;
	check(v.trace_tip() == Some("maximum".into()), || {
		format!("{:?}", v.trace_tip())
	})?;
	c.h.shot("graphs-trace-maximum.png")?;
	c.h.xdotool(&["key", "Right"])?;
	shows("f1: ( 1.8 , 0.9738 )")?;
	check(v.trace_tip().is_none(), || format!("{:?}", v.trace_tip()))?;
	// Going left it stops at the maximum too.
	c.h.xdotool(&["key", "Left"])?;
	shows("f1: ( 1.571 , 1 )")?;
	c.h.xdotool(&["key", "Up"])?;
	shows("f2: ( 1.571 , \u{2212}2.33 )")?;
	c.h.pump(200);
	c.h.shot("graphs-trace.png")?;
	// Down lands on f1 within half a step of its maximum: it snaps there (TI run 6, from x = 1.5).
	c.h.xdotool(&["key", "Down"])?;
	shows("f1: ( 1.571 , 1 )")?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("x= entry", || v.trace_entry.is_visible())?;
	c.h.xdotool(&["key", "Return"])?;
	shows("f1: ( 3 , 0.1411 )")?;
	c.h.xdotool(&["key", "Right"])?;
	shows("f1: ( 3.142 , 0 )")?;
	check(v.trace_tip() == Some("zero".into()), || format!("{:?}", v.trace_tip()))?;
	// Past the right edge the window pans: the point a tenth of the width inside it (TI: −7.8…12.2).
	c.h.xdotool(&["key", "9", "period", "9", "Return"])?;
	shows("f1: ( 9.9 , \u{2212}0.4575 )")?;
	c.h.xdotool(&["key", "Right"])?;
	shows("f1: ( 10.2 , \u{2212}0.6999 )")?;
	let win = v.window();
	check((win.xmin + 7.8).abs() < 1e-9 && (win.xmax - 12.2).abs() < 1e-9, || {
		format!("{win:?}")
	})?;
	// Ctrl+Right is not a trace step.
	c.h.xdotool(&["key", "ctrl+Right"])?;
	c.h.pump(200);
	shows("f1: ( 10.2 , \u{2212}0.6999 )")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("trace ended", || v.trace_text().is_none())?;
	// Trace Step 0.5: one undo step, saved as trst; Right goes on by 0.5.
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&"trace-step".to_variant()))
		.map_err(|e| e.to_string())?;
	let (dlg, text) = c.h.dialog("Trace Step", 10)?;
	let field = super::find_named(dlg.upcast_ref(), "trace-step")
		.and_then(|w| w.downcast::<gtk::Entry>().ok())
		.ok_or("no trace-step field")?;
	check(text.contains("Trace Step:") && field.text() == "Automatic", || {
		text.clone()
	})?;
	field.set_text("0");
	super::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.h.answer("Error", "OK")?;
	field.set_text("0.5");
	super::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("trace step set", || v.trace_step() == Some(0.5))?;
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&"graph-trace".to_variant()))
		.map_err(|e| e.to_string())?;
	c.wait("trace again", || v.trace_text().is_some())?;
	focus_main(c)?;
	c.h.xdotool(&["key", "4"])?;
	c.wait("x= entry", || v.trace_entry.is_visible())?;
	c.h.xdotool(&["key", "Return"])?;
	shows("f1: ( 4 , \u{2212}0.7568 )")?;
	c.h.xdotool(&["key", "Right"])?;
	shows("f1: ( 4.5 , \u{2212}0.9775 )")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("trace ended", || v.trace_text().is_none())?;
	// Zoom – Decimal sets Trace Step 0.1 with the window; Zoom – Standard brings 0.5 back (TI: d-dec, d-decstd).
	let zoom = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	zoom("zoom-decimal")?;
	c.wait("decimal", || v.trace_step() == Some(0.1) && v.window().xmax == 31.95)?;
	zoom("zoom-standard")?;
	c.wait("standard", || v.trace_step() == Some(0.5) && v.window().xmax == 10.0)?;
	// The undos build the page's views again: the zooms and the step, one step each.
	for (i, want) in [Some(0.1), Some(0.5), None].into_iter().enumerate() {
		w.activate("undo");
		c.wait(&format!("undo {i}"), || {
			tab(c)
				.ok()
				.and_then(|t| t.graphs_view())
				.is_some_and(|v| v.trace_step() == want)
		})?;
	}
	// A read-only document cannot hide a graph: the box is insensitive.
	tab(c)?.apply(Edit::SetSetting {
		name: "readOnlyMode".into(),
		value: "1".into(),
	});
	c.wait("read-only page", || {
		tab(c).is_ok_and(|t| t.is_read_only() && t.graphs_view().is_some_and(|v| !v.check.is_sensitive()))
	})?;
	// Nor take a trace step or line attributes.
	let v = tab(c)?.graphs_view().ok_or("no Graphs view")?;
	v.set_trace_step(Some(1.0));
	v.set_attributes("f1".into(), vec![("apth", 2), ("apst", 2)], None);
	let f1 = match tab(c)?.doc.borrow().pane(pane).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g.functions.first().map(|f| (f.weight, f.style)),
		_ => None,
	};
	check(v.trace_step().is_none() && f1 == Some((0, 0)), || {
		format!("{:?} {f1:?}", v.trace_step())
	})?;
	w.activate("close-document");
	c.h.pump(300);
	if c.h.window("Save Document").is_some() {
		c.h.answer("Save Document", "No")?;
	}
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}

/// Window / Zoom on f1(x)=x²−3: Fit as TI fits it, Trig, In at a click, a drag that pans, Window Settings and its
/// error; each one undo step.
fn zoom(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	w.activate("insert-graphs");
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	v.entry.set_text("x^2-3");
	v.entry.set_position(-1);
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1 drawn", || {
		v.values_at(2.0).first().is_some_and(|f| f.2 == Some(1.0))
	})?;
	let pane = t.active_pane();
	let stored = || match t.doc.borrow().pane(pane).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g.window,
		_ => None,
	};
	let near = |w: Window, want: [f64; 4], tol: f64| {
		[w.xmin, w.xmax, w.ymin, w.ymax]
			.iter()
			.zip(want)
			.all(|(a, b)| (a - b).abs() < tol)
	};
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	// TI 6.3: −13.0012137898067…107.0197745302515.
	menu("zoom-fit")?;
	check(near(v.window(), [-10.0, 10.0, -13.0012, 107.0198], 0.03), || {
		format!("{:?}", v.window())
	})?;
	check(stored() == Some(v.window()), || format!("{:?}", stored()))?;
	menu("zoom-trig")?;
	let tau = std::f64::consts::TAU;
	check(
		near(v.window(), [-tau, tau, -tau * 2.0 / 3.0, tau * 2.0 / 3.0], 1e-9),
		|| format!("{:?}", v.window()),
	)?;
	menu("zoom-in")?;
	v.click_at(1.0, 1.0);
	let half = (tau / 2.0, tau / 3.0);
	check(
		near(
			v.window(),
			[1.0 - half.0, 1.0 + half.0, 1.0 - half.1, 1.0 + half.1],
			1e-6,
		),
		|| format!("{:?}", v.window()),
	)?;
	// A drag to the right shows more of the left.
	let before = v.window();
	let (aw, ah) = (v.area.width() as f32, v.area.height() as f32);
	let pt = v
		.area
		.compute_point(&w.win, &gtk::graphene::Point::new(aw * 0.6, ah * 0.6))
		.ok_or("area position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
	c.h.pump(150);
	c.h.xdotool(&["mousedown", "1"])?;
	c.h.pump(150);
	for i in 1..=10 {
		c.h.xdotool(&["mousemove", &(x + 8 * i).to_string(), &y.to_string()])?;
		c.h.pump(30);
	}
	c.h.xdotool(&["mouseup", "1"])?;
	c.wait("panned", || stored().is_some_and(|s| s.xmin < before.xmin - 0.1))?;
	let s = stored().ok_or("window")?;
	check(
		(s.ymin - before.ymin).abs() < 1e-9 && ((s.xmax - s.xmin) - (before.xmax - before.xmin)).abs() < 1e-9,
		|| format!("{s:?} after {before:?}"),
	)?;
	c.h.shot("graphs-zoomed-panned.png")?;
	menu("window-settings")?;
	let (dlg, text) = c.h.dialog("Window Settings", 10)?;
	for label in ["XMin:", "XMax:", "XScale:", "YMin:", "YMax:", "YScale:"] {
		check(text.contains(label), || text.clone())?;
	}
	let field = |name: &str| {
		super::find_named(dlg.upcast_ref(), name)
			.and_then(|w| w.downcast::<gtk::Entry>().ok())
			.ok_or_else(|| format!("no {name}"))
	};
	field("xmin")?.set_text("5");
	field("xmax")?.set_text("-5");
	super::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	// TI's text, "Error: " included (round 4, d09).
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Error: Invalid value(s).  Minimums"), || said.clone())?;
	field("xmin")?.set_text("-2*π");
	field("xmax")?.set_text("3");
	check(
		field("xscale")?.text() == "Auto" && field("yscale")?.text() == "Auto",
		|| "the scales are Auto at first".into(),
	)?;
	field("ymin")?.set_text("-1");
	field("ymax")?.set_text("8");
	field("xscale")?.set_text("0.01");
	super::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	let said = c.h.answer("Error", "OK")?;
	check(!said.contains("Minimums"), || said.clone())?;
	field("xscale")?.set_text("pi/2");
	super::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("window set", || {
		stored().is_some_and(|s| near(s, [-tau, 3.0, -1.0, 8.0], 1e-9))
	})?;
	check(
		v.mark_texts()[..6] == ["\u{2212}6.28", "3", "8", "\u{2212}1", "π/2", "0.5"],
		|| format!("{:?}", v.mark_texts()),
	)?;
	c.h.shot("graphs-window-scale.png")?;
	// Ctrl+G is no undo step, and an undo of another step keeps the entry line it showed (TI, round 2).
	menu("entry-line")?;
	check(v.entry_shown(), || "Ctrl+G shows the entry line".into())?;
	// Window Settings, the pan, In, Trig and Fit are one undo step each.
	for _ in 0..5 {
		w.activate("undo");
	}
	// Undo draws the page anew: read the window from the document.
	c.wait("standard again", || {
		stored().is_some_and(|s| near(s, [-10.0, 10.0, -20.0 / 3.0, 20.0 / 3.0], 1e-9))
	})?;
	let after = tab(c)?.graphs_view().ok_or("no Graphs view")?;
	check(stored() == Some(after.window()), || format!("{:?}", after.window()))?;
	check(after.entry_shown(), || "an undo hid the entry line".into())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
