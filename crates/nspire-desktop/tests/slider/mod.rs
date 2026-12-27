//! GUI cases for sliders.

use gtk::prelude::*;
use nspire_desktop::ui::editor::DocTab;
use nspire_desktop::ui::slider::Control;
use nspire_doc::apps::{Geometry, Slider, SliderEdit};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Edit, NewApp, PageId, PaneId};

use super::{
	Ctx, activate_with, calc_type, check, find_button, find_label, find_named, focus_main, giac, keep_sample, tab,
};

mod figure;
mod notes;
mod stats;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// The value of `name` in the document.
fn stored(t: &DocTab, name: &str) -> Option<String> {
	Some(t.doc.borrow().problem(0).ok()?.variable(name)?.value)
}

/// How many sliders the window draws, whichever view holds them.
fn drawn(c: &Ctx) -> usize {
	fn count(w: &gtk::Widget) -> usize {
		let mut n = usize::from(w.has_css_class("slider") && w.is_mapped());
		let mut child = w.first_child();
		while let Some(x) = child {
			n += count(&x);
			child = x.next_sibling();
		}
		n
	}
	count(c.w.win.upcast_ref())
}

/// The point `(x, y)` of the control on the screen.
fn on_screen(c: &Ctx, s: &Control, (x, y): (f64, f64)) -> Result<(i32, i32), String> {
	let root = s.root.root().ok_or("not on a window")?;
	let p = s
		.root
		.compute_point(&root, &gtk::graphene::Point::new(x as f32, y as f32))
		.ok_or("no place")?;
	let win = c.h.xdotool(&["getwindowfocus", "getwindowgeometry", "--shell"])?;
	let at = |k: &str| {
		win.lines()
			.find_map(|l| l.strip_prefix(k)?.parse::<i32>().ok())
			.ok_or_else(|| win.clone())
	};
	Ok((at("X=")? + p.x().round() as i32, at("Y=")? + p.y().round() as i32))
}

/// A press on a slider in a pane that was not active, away and back: the pane stays in its place, and the value too.
pub fn editor_slider_inactive_pane(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(NewApp::Graphs);
	c.wait("Graphs", || t.graphs_view().is_some())?;
	let mut a = Slider::new("a");
	(a.value, a.min, a.max, a.step) = ("3".into(), "0".into(), "5".into(), "0.05".into());
	let edit = Edit::Slider {
		pane: PANE,
		edit: SliderEdit::Add(Box::new(a)),
	};
	check(t.apply(edit), || "no slider added".into())?;
	w.activate("layout-left-right");
	w.activate("insert-calculator");
	c.wait("the Calculator active", || {
		t.pane_count() == 2 && t.active_pane().pane == 1
	})?;
	focus_main(c)?;
	c.h.pump(200);
	t.set_active(0);
	let v = t.graphs_view().ok_or("no Graphs view")?;
	t.set_active(1);
	c.h.pump(200);
	let s = v.sliders.controls().into_iter().next().ok_or("no slider")?;
	let from = s.thumb_at().ok_or("no thumb")?;
	let (x, y) = on_screen(c, &s, from)?;
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "mousedown", "1"])?;
	c.wait("the Graphs pane active", || t.active_pane().pane == 0)?;
	c.h.pump(200);
	check(on_screen(c, &s, from)? == (x, y), || {
		"the page moved under the pointer".into()
	})?;
	for to in [x - 12, x] {
		c.h.xdotool(&["mousemove", &to.to_string(), &y.to_string()])?;
		c.h.pump(50);
	}
	c.h.shot("slider-inactive-pane.png")?;
	c.h.xdotool(&["mouseup", "1"])?;
	c.h.pump(200);
	check(s.label() == "a = 3.", || s.label())
}

/// Graphs: a function with an undefined name offers a slider for it, the slider's keys and a drag move the graph,
/// a drag computes no value twice and queues none, each rest is one undo step, and the settings, the context
/// menu's items and Delete are stored.
pub fn editor_slider_graphs(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	t.insert_app(nspire_doc::NewApp::Graphs);
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	focus_main(c)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let at = |x: f64| t.graphs_view().and_then(|v| v.values_at(x).first().and_then(|f| f.2));
	v.entry.set_text("a*x");
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	let (dlg, _) = c.h.dialog("Create Sliders", 10)?;
	c.h.shot("slider-create.png")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("a slider for a", || v.sliders.controls().len() == 1)?;
	let s = v.sliders.controls().remove(0);
	c.wait("f1 with a = 1", || at(2.0) == Some(2.0))?;
	check(stored(&t, "a").as_deref() == Some("1") && s.label() == "a = 1.", || {
		s.label()
	})?;
	c.h.pump(200);
	c.h.shot("slider-graphs.png")?;

	// Keys.
	focus_main(c)?;
	s.root.grab_focus();
	c.h.xdotool(&["key", "Right"])?;
	c.wait("a = 2", || {
		stored(&t, "a").as_deref() == Some("2.") && at(2.0) == Some(4.0)
	})?;
	c.h.xdotool(&["key", "End"])?;
	c.wait("a = 5", || {
		stored(&t, "a").as_deref() == Some("5.") && at(2.0) == Some(10.0)
	})?;
	w.activate("undo");
	c.wait("undo", || {
		stored(&t, "a").as_deref() == Some("2.") && at(2.0) == Some(4.0)
	})?;

	// A drag: the page was drawn again after the undo.
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let s = v.sliders.controls().remove(0);
	c.h.pump(200);
	let thumb = s.thumb_at().ok_or("no thumb")?;
	let (x, y) = on_screen(c, &s, thumb)?;
	let (before, started) = (s.computed(), std::time::Instant::now());
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "mousedown", "1"])?;
	for i in 1..=60 {
		c.h.xdotool(&["mousemove", &(x - i * 3).to_string(), &y.to_string()])?;
	}
	c.wait("the thumb at the left end", || s.label() == "a = \u{2212}5.")?;
	c.wait("the graph follows before the button is up", || at(2.0) == Some(-10.0))?;
	check(stored(&t, "a").as_deref() == Some("2."), || {
		"a drag stores nothing before it ends".into()
	})?;
	c.h.xdotool(&["mouseup", "1"])?;
	c.wait("the value stored", || stored(&t, "a").as_deref() == Some("\u{2212}5."))?;
	let computed = s.computed() - before;
	let frames = started.elapsed().as_millis() / 16 + 1;
	check((1..=7).contains(&computed) && u128::from(computed) <= frames, || {
		format!("7 values passed, {computed} computed in {frames} frames")
	})?;
	w.activate("undo");
	c.wait("the drag is one step", || stored(&t, "a").as_deref() == Some("2."))?;
	check(drawn(c) == 1, || format!("{} sliders drawn after an undo", drawn(c)))?;

	// A burst no engine can follow: the first and the last value are computed, nothing is queued.
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let s = v.sliders.controls().remove(0);
	let before = s.computed();
	for i in 0..400 {
		s.key(if i % 20 < 10 {
			gtk::gdk::Key::Right
		} else {
			gtk::gdk::Key::Left
		});
	}
	s.key(gtk::gdk::Key::End);
	c.wait("the last value", || {
		stored(&t, "a").as_deref() == Some("5.") && at(2.0) == Some(10.0)
	})?;
	check(s.computed() - before <= 2, || {
		format!("400 keys computed {} values", s.computed() - before)
	})?;

	// A click on the value and on the name opens a field there; wrong text is refused and Escape stores nothing.
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let s = v.sliders.controls().remove(0);
	let click = |dx: f64| -> Result<(), String> {
		let (x, y) = on_screen(c, &s, (dx, 12.0))?;
		c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"])?;
		c.wait("a field", || find_named(s.root.upcast_ref(), "slider-field").is_some())
			.map_err(|e| format!("{e} after a click at {x}, {y}"))
	};
	let closed = || find_named(s.root.upcast_ref(), "slider-field").is_none();
	// The value is the label's end, wherever the font puts it.
	let label = find_label(s.root.upcast_ref(), &s.label()).ok_or("no label")?;
	let label = label.compute_bounds(&s.root).ok_or("no bounds of the label")?;
	click(f64::from(label.x() + label.width()) - 4.0)?;
	c.h.xdotool(&["key", "ctrl+a"])?;
	c.h.xdotool(&["type", "x+1"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.h.answer("Error", "OK")?;
	check(!closed() && stored(&t, "a").as_deref() == Some("5."), || {
		"wrong text stored".into()
	})?;
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+a"])?;
	c.h.xdotool(&["type", "1.5"])?;
	c.h.shot("slider-typing.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("1.5 stored", || {
		closed() && stored(&t, "a").as_deref() == Some("1.5") && at(2.0) == Some(3.0)
	})?;
	click(8.0)?;
	c.h.xdotool(&["type", "b"])?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("closed", closed)?;
	check(s.label() == "a = 1.5" && stored(&t, "b").is_none(), || s.label())?;
	w.activate("undo");
	c.wait("typing is one step", || stored(&t, "a").as_deref() == Some("5."))?;

	// A click on an end of the scale opens a field there; an expression is stored as its value, as in TI's software.
	let slider = || t.graphs_view().and_then(|v| v.sliders.controls().into_iter().next());
	let ends = || slider().map(|s| [s.state().1.min, s.state().1.max]);
	let are = |low: &str, high: &str| ends().is_some_and(|e| e == [low, high]);
	let open = || slider().is_some_and(|s| find_named(s.root.upcast_ref(), "slider-field").is_some());
	let label = |i: usize| -> Option<gtk::Label> {
		let children = slider()?.root.observe_children();
		let labels = children
			.into_iter()
			.flatten()
			.filter_map(|w| w.downcast::<gtk::Label>().ok());
		labels.collect::<Vec<_>>().into_iter().nth(i)
	};
	// 1 is the minimum, 2 the maximum.
	let click = |i: usize| -> Result<(), String> {
		// Undo builds a new control.
		c.wait("the slider laid out", || slider().is_some_and(|s| s.root.width() > 0))?;
		let s = slider().ok_or("no slider")?;
		let at = label(i)
			.ok_or("no label")?
			.compute_point(&s.root, &gtk::graphene::Point::new(4.0, 6.0))
			.ok_or("no place")?;
		let (x, y) = on_screen(c, &s, (at.x().into(), at.y().into()))?;
		c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"])?;
		c.wait(&format!("a field on end {i} of {:?}", ends()), open)
	};
	let type_end = |i: usize, text: &str| -> Result<(), String> {
		click(i)?;
		c.h.xdotool(&["key", "ctrl+a"])?;
		c.h.xdotool(&["type", "--", text])?;
		c.h.xdotool(&["key", "Return"]).map(drop)
	};
	type_end(2, "-9")?;
	c.h.answer("Error", "OK")?;
	check(are("-5", "5"), || format!("{:?}", ends()))?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("closed", || !open())?;
	type_end(1, "-6")?;
	c.wait("the minimum", || are("-6", "5"))?;
	w.activate("undo");
	c.wait("the old minimum", || are("-5", "5"))?;
	// Another page gave the variable a value: an end of the scale leaves it alone.
	let seven = Variable::new("a", VarKind::Number, "7");
	let set = nspire_doc::Edit::SetVariable {
		problem: 0,
		variable: seven,
	};
	check(t.apply(set), || "a is not 7".into())?;
	c.h.pump(200);
	let step = || t.doc.borrow().undo_label().map(str::to_owned);
	let before = step();
	click(2)?;
	slider().ok_or("no slider")?.root.grab_focus();
	c.wait("closed without a word typed", || !open())?;
	check(step() == before && are("-5", "5"), || {
		format!("nothing typed: {:?} {:?}", step(), ends())
	})?;
	type_end(2, "2pi")?;
	c.wait("the maximum", || are("-5", "6.283185307179586"))?;
	check(stored(&t, "a").as_deref() == Some("7"), || {
		format!("the value went with the maximum: {:?}", stored(&t, "a"))
	})?;
	let shown = label(2).map(|l| l.label());
	check(shown.as_deref() == Some("6.28319"), || {
		format!("maximum shown as {shown:?}")
	})?;
	w.activate("undo");
	c.wait("the old maximum", || are("-5", "5"))?;
	w.activate("undo");
	c.wait("the old value", || stored(&t, "a").as_deref() == Some("5."))?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let s = v.sliders.controls().remove(0);

	// Settings.
	s.settings();
	let (dlg, _) = c.h.dialog("Slider Settings", 10)?;
	c.h.pump(200);
	c.h.shot("slider-settings.png")?;
	let field = |name: &str| {
		find_named(dlg.upcast_ref(), name)
			.and_then(|f| f.downcast::<gtk::Entry>().ok())
			.ok_or_else(|| format!("no field {name}"))
	};
	field("minimum")?.set_text("9");
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.h.answer("Error", "OK")?;
	field("minimum")?.set_text("0");
	field("maximum")?.set_text("2\u{3c0}");
	field("value")?.set_text("0.5");
	let style = find_named(dlg.upcast_ref(), "style").and_then(|f| f.downcast::<gtk::DropDown>().ok());
	style.ok_or("no Style")?.set_selected(1);
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("the settings", || s.state().1.vertical && at(2.0) == Some(1.0))?;
	check(
		s.state().1.max == "6.283185307179586" && stored(&t, "a").as_deref() == Some("0.5"),
		|| format!("{:?} {:?}", s.state(), stored(&t, "a")),
	)?;
	c.h.pump(200);
	c.h.shot("slider-vertical.png")?;
	keep_sample(&t, "slider-graphs")?;
	let act = |s: &Control, name: &str| {
		s.root
			.activate_action(&format!("slider.{name}"), None)
			.map_err(|e| e.to_string())
	};
	act(&s, "minimize")?;
	c.wait("minimized", || s.state().1.minimized)?;
	c.h.pump(200);
	c.h.shot("slider-minimized.png")?;
	act(&s, "animate")?;
	c.wait("it moves by itself", || at(2.0).is_some_and(|v| v > 1.0))?;
	act(&s, "animate")?;
	let moved = s.label();
	c.wait("the value stored", || stored(&t, "a").is_some_and(|v| v != "0.5"))?;
	c.h.pump(700);
	check(s.label() == moved, || {
		format!("still moving: {moved} then {}", s.label())
	})?;
	// Undo while it moves by itself: the graph shows the document's value again, not the engine's last one.
	let (kept, height) = (stored(&t, "a").ok_or("a")?, at(2.0));
	act(&s, "animate")?;
	c.wait("it moves again", || at(2.0).is_some_and(|f| Some(f) != height))?;
	let animated = || {
		t.graphs_view()
			.and_then(|v| Some(v.sliders.controls().first()?.state().1.animate))
	};
	// What passes by is no change of the document: a save stores no step of its own.
	t.bytes()?;
	check(stored(&t, "a").as_ref() == Some(&kept), || {
		"a save stored a passing value".into()
	})?;
	w.activate("undo");
	c.wait("one undo stops it", || animated() == Some(false))?;
	c.h.pump(700);
	check(stored(&t, "a").as_ref() == Some(&kept) && at(2.0) == height, || {
		format!(
			"a is {:?}, not {kept}; f1(2) is {:?}, not {height:?}",
			stored(&t, "a"),
			at(2.0)
		)
	})?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let s = v.sliders.controls().remove(0);
	act(&s, "delete")?;
	c.wait("deleted", || v.sliders.controls().is_empty())?;
	check(stored(&t, "a").is_some(), || "the variable stays".into())?;
	w.activate("undo");
	c.wait("back", || {
		t.graphs_view().is_some_and(|v| v.sliders.controls().len() == 1)
	})?;

	// Insert Slider asks for the settings first. The new slider can then be moved with the arrow keys.
	let sliders = || t.doc.borrow().pane(PANE).map_or_else(|_| Vec::new(), |p| p.sliders());
	focus_main(c)?;
	activate_with(c, "graphs-menu", "insert-slider")?;
	let (dlg, _) = c.h.dialog("Slider Settings", 10)?;
	find_button(dlg.upcast_ref(), "Cancel")
		.ok_or("no Cancel")?
		.emit_clicked();
	c.h.pump(200);
	check(sliders().len() == 1 && stored(&t, "v1").is_none(), || {
		"Cancel makes no slider".into()
	})?;
	activate_with(c, "graphs-menu", "insert-slider")?;
	let (dlg, _) = c.h.dialog("Slider Settings", 10)?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("v1", || sliders().len() == 2)?;
	check(stored(&t, "v1").as_deref() == Some("1"), || {
		format!("{:?}", stored(&t, "v1"))
	})?;
	let place = sliders()[1].place;
	focus_main(c)?;
	c.h.pump(200);
	c.h.shot("slider-inserted.png")?;
	c.h.xdotool(&["key", "Left", "Left", "Down", "Return"])?;
	c.wait("the place", || sliders()[1].place != place)?;
	let moved = [0, 1].map(|i| ((sliders()[1].place[i] - place[i]) * [320.0, 217.0][i]).round());
	check(moved == [-4.0, 2.0] && stored(&t, "v1").as_deref() == Some("1"), || {
		format!("moved by {moved:?}")
	})?;
	w.activate("undo");
	c.wait("the move is one step", || sliders()[1].place == place)?;
	w.activate("undo");
	c.wait("inserting is one step", || {
		sliders().len() == 1 && stored(&t, "v1").is_none()
	})?;
	check(drawn(c) == 1, || format!("{} sliders drawn", drawn(c)))?;

	// A file can hold any number of them.
	let many = (0..60).map(|_| Edit::Slider {
		pane: PANE,
		edit: SliderEdit::Add(Box::new(Slider::new("v1"))),
	});
	t.transaction("Many", many.collect(), None, false);
	c.wait("the first 50 of them", || drawn(c) == 50)?;
	check(sliders().len() == 61, || format!("{} kept", sliders().len()))
}

pub(super) const TESTS: &[(&str, super::Test)] = &[
	("editor_slider_graphs", editor_slider_graphs),
	("editor_slider_inactive_pane", editor_slider_inactive_pane),
	("editor_slider_notes", notes::editor_slider_notes),
	("editor_slider_datastats", stats::editor_slider_datastats),
	("editor_slider_geometry", figure::editor_slider_geometry),
	("editor_slider_tangent", figure::editor_slider_tangent),
];
