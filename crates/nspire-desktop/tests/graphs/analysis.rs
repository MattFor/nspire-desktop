//! Analyze Graph's bounds from the keyboard, and its results after a graph changed.

use super::*;
use crate::giac;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Bounds and dy/dx's position may be typed; the point and the number follow a redefined function, and go when the
/// graph no longer has them.
pub fn editor_graphs_analyze_follow(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join("graphs-follow.tns");
	let function = |expr: &str| -> Result<Edit, String> {
		Ok(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetFunction {
				name: "f1".into(),
				expr: nspire_math::parse(expr).map_err(|e| e.to_string())?,
			},
		})
	};
	let mut doc = Document::new(NewApp::Graphs);
	doc.apply(function("x^2-4")?).map_err(|e| e.to_string())?;
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let view = || t.graphs_view().ok_or_else(|| "no Graphs view".to_owned());
	c.wait("compiled", || {
		view().is_ok_and(|v| v.values_at(3.0).first().is_some_and(|f| f.2 == Some(5.0)))
	})?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let asks = |q: &str| view().is_ok_and(|v| v.analyze_prompt().is_some_and(|p| p == q));
	crate::focus_main(c)?;
	let typed = |key: &str| {
		c.h.xdotool(&["key", key])?;
		c.wait("x= entry", || view().is_ok_and(|v| v.trace_entry.is_visible()))?;
		c.h.xdotool(&["key", "Return"])
	};
	let shows = |points: &[&str], numbers: &[&str]| {
		c.wait(&format!("{points:?} {numbers:?}"), || {
			view().is_ok_and(|v| v.point_texts() == points && v.measure_texts() == numbers)
		})
		.map_err(|e| format!("{e}: {:?}", view().map(|v| (v.point_texts(), v.measure_texts()))))
	};
	menu("analyze-zero")?;
	c.wait("lower", || asks("lower bound?"))?;
	focus_main(c)?;
	typed("1")?;
	c.wait("upper", || asks("upper bound?"))?;
	typed("5")?;
	shows(&["(2, 0)"], &[])?;
	// The CAS gives dy/dx.
	let cas = giac("editor_graphs_analyze_follow");
	let slope = |s: &'static str| if cas { vec![s] } else { Vec::new() };
	if cas {
		menu("analyze-dydx")?;
		c.wait("position", || asks("position?"))?;
		focus_main(c)?;
		typed("1")?;
	}
	shows(&["(2, 0)"], &slope("2"))?;
	t.apply(function("x^3-27")?);
	shows(&["(3, 0)"], &slope("3"))?;
	c.h.pump(200);
	c.h.shot("graphs-follow.png")?;
	t.apply(function("x^2+1")?);
	c.wait("the zero is gone", || {
		view().is_ok_and(|v| v.shown_point_texts().is_empty() && v.measure_texts() == slope("2"))
	})?;
	w.activate("undo");
	shows(&["(3, 0)"], &slope("3"))?;
	// A function of a function with a variable: the integral follows the variable.
	let store = |name: &str, kind: VarKind, params: Option<&str>, value: &str| {
		let mut variable = Variable::new(name, kind, value);
		variable.params = params.map(str::to_owned);
		t.apply(Edit::SetVariable { problem: 0, variable });
	};
	store("a", VarKind::Number, None, "2");
	store("g", VarKind::Function, Some("x"), "a*x^2-1");
	t.apply(function("g(x)")?);
	c.wait("2x²−1 is drawn", || {
		view().is_ok_and(|v| v.values_at(3.0).first().is_some_and(|f| f.2 == Some(17.0)))
	})?;
	if cas {
		menu("analyze-integral")?;
		c.wait("lower", || asks("lower bound?"))?;
		focus_main(c)?;
		typed("0")?;
		c.wait("upper", || asks("upper bound?"))?;
		typed("3")?;
		let numbers = || view().map(|v| v.measure_texts()).unwrap_or_default();
		c.wait("the integral", || numbers().last().is_some_and(|n| n == "15"))
			.map_err(|e| format!("{e}: {:?}", numbers()))?;
		store("a", VarKind::Number, None, "1");
		c.wait("the integral with a = 1", || numbers().last().is_some_and(|n| n == "6"))
			.map_err(|e| format!("{e}: {:?}", numbers()))?;
		// The file has that number too, and one Undo takes both back.
		let kept = |want: f64| {
			let Ok(doc) = t.doc.borrow().save().map(|b| Document::open(&b)) else {
				return false;
			};
			let doc = doc.expect("opens");
			let app = doc.pane(t.active_pane()).map(|p| p.app());
			matches!(app, Ok(Ok(App::Graphs(g))) if g.measures.last().is_some_and(|m| (m.value - want).abs() < 1e-9))
		};
		c.wait("the number of now in the file", || kept(6.0))?;
		w.activate("undo");
		c.wait("the integral with a = 2 again", || {
			numbers().last().is_some_and(|n| n == "15") && kept(15.0)
		})?;
		w.activate("redo");
		c.wait("a = 1 again", || {
			numbers().last().is_some_and(|n| n == "6") && kept(6.0)
		})?;
		let shown = || view().is_ok_and(|v| v.measures_shown());
		check(shown(), || "the numbers are hidden".into())?;
		t.apply(Edit::DeleteVariable {
			problem: 0,
			name: "a".into(),
		});
		c.wait("no number without a graph", || !shown())?;
	}
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
