//! GUI cases for Graphs pages.

use gtk::prelude::*;
use nspire_doc::apps::GraphsEdit;
use nspire_doc::apps::{App, COLOURS};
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
	enter("x^2-3")?;
	c.wait("f1 drawn", || at("f1", 2.0) == Some(1.0))?;
	check(!v.entry_shown(), || "Enter hides the entry line".into())?;
	c.h.xdotool(&["key", "ctrl+g"])?;
	c.wait("entry line back", || v.entry_shown())?;
	check(v.prompt.label() == "f2(x)=", || format!("{:?}", v.prompt.label()))?;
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
	let marks = v.mark_texts();
	check(marks[..4] == ["\u{2212}10", "10", "6.67", "\u{2212}6.67"], || {
		format!("{marks:?}")
	})?;
	c.h.shot("graphs-two-functions.png")?;
	// Up steps back through the functions; f1's box hides it.
	c.h.xdotool(&["key", "ctrl+g"])?;
	c.wait("entry line", || v.entry_shown())?;
	c.h.xdotool(&["key", "Up", "Up"])?;
	c.wait("f1 in the entry line", || v.prompt.label() == "f1(x)=")?;
	check(v.entry.text() == "x^2-3", || v.entry.text())?;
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
	eight_functions(c)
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
	c.h.pump(300);
	c.h.shot("graphs-eight.png")?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}
