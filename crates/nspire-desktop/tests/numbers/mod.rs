//! The numbers that pages draw and store are the right ones.

use super::*;
use nspire_doc::apps::GraphsEdit;
use nspire_doc::sym::{VarKind, Variable};

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("numbers_graphs_of_graphs", numbers_graphs_of_graphs),
	("numbers_python_keeps_values", numbers_python_keeps_values),
	("numbers_exact_lists_plot", numbers_exact_lists_plot),
	("numbers_graphs_without_formula", numbers_graphs_without_formula),
	("numbers_blank_graph_tells", numbers_blank_graph_tells),
	("numbers_slow_graph_tells", numbers_slow_graph_tells),
	("numbers_doubtful_answer_warns", numbers_doubtful_answer_warns),
];

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// A saved document whose first page is a Graphs page with `functions` as f1, f2, … and `variables` in its problem.
fn graphs_doc(c: &Ctx, name: &str, variables: Vec<Variable>, functions: &[&str]) -> Result<DocTab, String> {
	let mut doc = Document::new(NewApp::Graphs);
	for variable in variables {
		doc.apply(Edit::SetVariable { problem: 0, variable })
			.map_err(|e| e.to_string())?;
	}
	for (i, e) in functions.iter().enumerate() {
		let edit = GraphsEdit::SetFunction {
			name: format!("f{}", i + 1),
			expr: nspire_math::parse(e).map_err(|e| e.to_string())?,
		};
		doc.apply(Edit::Graphs { pane: PANE, edit })
			.map_err(|e| e.to_string())?;
	}
	open(c, name, &mut doc)
}

/// `doc` saved as `name` and opened on its Graphs page.
fn open(c: &Ctx, name: &str, doc: &mut Document) -> Result<DocTab, String> {
	let path = c.docs.join(name);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let open = c.w.document_titles().len();
	c.w.open_computer_document(path);
	c.wait("opened", || c.w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Graphs page", || t.graphs_view().is_some())?;
	Ok(t)
}

fn close(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let dirty = c.w.current_tab().is_some_and(|t| t.dirty());
	c.w.activate("close-document");
	if dirty {
		c.h.answer("Save Document", "No")?;
	}
	c.wait("closed", || c.w.document_titles().len() + 1 == open)
}

/// A list with a root or π, as the Calculator stores it, has its dots in a scatter plot.
fn numbers_exact_lists_plot(c: &Ctx) -> Result<(), String> {
	let list = |name: &str, value: &str| Variable::new(name, VarKind::List, value);
	let vars = vec![list("n", "{1,2,3,4}"), list("roots", "{1,√(2),√(3),π/2}")];
	let mut doc = Document::new(NewApp::Graphs);
	for variable in vars {
		doc.apply(Edit::SetVariable { problem: 0, variable })
			.map_err(|e| e.to_string())?;
	}
	let edit = GraphsEdit::SetScatter {
		name: "s1".into(),
		x: "n".into(),
		y: "roots".into(),
	};
	doc.apply(Edit::Graphs { pane: PANE, edit })
		.map_err(|e| e.to_string())?;
	let t = open(c, "numbers-exact-lists.tns", &mut doc)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let dots = || v.scatter_dots("s1").map_or(0, |d| d.1.len());
	c.wait("the dots", || dots() == 4)?;
	c.h.shot("numbers-exact-lists.png")?;
	close(c)
}

/// `f1(x-3)` is f1 moved to the right, `f1(2*x)` is half as wide, and a function of a function of a function (twenty
/// deep) draws at once.
fn numbers_graphs_of_graphs(c: &Ctx) -> Result<(), String> {
	let mut g = Variable::new("g", VarKind::Function, "3.5*t*(1-t)");
	g.params = Some("t".into());
	let deep = "g(".repeat(20) + "x" + &")".repeat(20);
	let t = graphs_doc(
		c,
		"graphs-of-graphs.tns",
		vec![g],
		&["x^2", "f1(x-3)", "f1(2*x)", "f1(x)+1", &deep],
	)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.wait("compiled", || v.values_at(1.0).iter().all(|f| f.2.is_some()))?;
	c.h.pump(300);
	c.h.shot("numbers-graphs-of-graphs.png")?;
	let values = |x: f64| {
		v.values_at(x)
			.iter()
			.map(|f| f.2.unwrap_or(f64::NAN))
			.collect::<Vec<_>>()
	};
	for x in [1.0, 0.25] {
		let twenty = (0..20).fold(x, |v: f64, _| 3.5 * v * (1.0 - v));
		let want = [x * x, (x - 3.0) * (x - 3.0), 4.0 * x * x, x * x + 1.0, twenty];
		let got = values(x);
		check(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-12), || {
			format!("at x = {x} the graphs are {got:?}, not {want:?}")
		})?;
	}
	close(c)
}

/// A stored `Func` of x.
fn func(name: &str, lines: &[&str]) -> Variable {
	let lines: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
	Variable {
		params: Some("x".into()),
		..Variable::new(
			name,
			VarKind::Program,
			&nspire_doc::sym::block_value(nspire_math::BlockKind::Func, &lines),
		)
	}
}

/// Functions without a formula that a graph could draw: probabilities, and integrals up to x.
fn numbers_graphs_without_formula(c: &Ctx) -> Result<(), String> {
	// The values at 1, from mpmath.
	const CASES: [(&str, f64); 7] = [
		("normPdf(x,0,1)", 0.241_970_724_519_143),
		("normCdf(0,x,0,1)", 0.341_344_746_068_543),
		("∫(ℯ^(−t^2),t,0,x)", 0.746_824_132_812_427),
		("nInt(t^2,t,0,x)", 1.0 / 3.0),
		("binomPdf(10,0.3,x)", 0.121_060_821),
		("nDerivative(x^3,x)", 3.0),
		("steps(x)", 4.0),
	];
	let steps = func("steps", &["If x<0 Then", "Return −x", "EndIf", "Return int(x)+3"]);
	let t = graphs_doc(c, "numbers-without-formula.tns", vec![steps], &CASES.map(|(e, _)| e))?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.h.pump(5000);
	c.h.shot("numbers-without-formula.png")?;
	let wrong: Vec<String> = v
		.values_at(1.0)
		.iter()
		.zip(CASES)
		.filter(|(f, (_, want))| f.2.is_none_or(|y| (y - want).abs() > 1e-10))
		.map(|(f, (e, want))| format!("{e} at 1: {:?}, not {want}", f.2))
		.collect();
	check(wrong.is_empty(), || wrong.join("; "))?;
	check(v.analyze_prompt().is_none(), || {
		format!("message: {:?}", v.analyze_prompt())
	})?;
	close(c)
}

/// A graph of a program that never ends says so, and the graph beside it is drawn.
fn numbers_slow_graph_tells(c: &Ctx) -> Result<(), String> {
	let endless = func("endless", &["While true", "EndWhile"]);
	let t = graphs_doc(c, "numbers-slow.tns", vec![endless], &["x^2", "endless(x)"])?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.wait("message", || {
		v.analyze_prompt().as_deref() == Some("Too slow to draw: f2(x)")
	})
	.map_err(|e| format!("{e}: {:?}", v.analyze_prompt()))?;
	c.h.pump(300);
	c.h.shot("numbers-slow.png")?;
	close(c)
}

/// A graph that has no numbers says so.
fn numbers_blank_graph_tells(c: &Ctx) -> Result<(), String> {
	let t = graphs_doc(
		c,
		"numbers-blank.tns",
		Vec::new(),
		&["x^2", "zz*x", "nInt(nInt(t*u,u,0,t),t,0,x)"],
	)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.wait("message", || {
		v.analyze_prompt().as_deref() == Some("Cannot draw f2(x), f3(x)")
	})
	.map_err(|e| format!("{e}: {:?}", v.analyze_prompt()))?;
	c.h.pump(300);
	c.h.shot("numbers-blank.png")?;
	close(c)
}

/// An integral that does not settle has a warning sign left of its entry, also after a save.
fn numbers_doubtful_answer_warns(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator page", || t.calc_view().is_some())?;
	let row = calc_type(c, "round(nInt(sin(1/x),x,0,1),4)", false)?;
	check(row.1 == "0.5041", || format!("{row:?}"))?;
	fn has_sign(w: &gtk::Widget) -> bool {
		let next = |w: &gtk::Widget| w.next_sibling();
		w.tooltip_text().is_some_and(|t| t == "Questionable accuracy")
			|| std::iter::successors(w.first_child(), next).any(|c| has_sign(&c))
	}
	let warned = |t: &DocTab| t.calc_view().is_some_and(|v| has_sign(v.root.upcast_ref()));
	check(warned(&t), || "no warning".into())?;
	let entry = t.calc_view().and_then(|v| v.item(0)).ok_or("no entry")?;
	let before = entry.prev_sibling().and_then(|w| w.tooltip_text());
	check(before.as_deref() == Some("Questionable accuracy"), || {
		format!("{before:?}")
	})?;
	c.h.pump(300);
	c.h.shot("numbers-doubtful.png")?;
	let path = c.docs.join("numbers-doubtful.tns");
	c.w.save_tab_to(&t, &path)?;
	close(c)?;
	c.w.open_computer_document(path);
	c.wait("opened", || c.w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("the warning after a save", || warned(&t))?;
	close(c)
}

/// A program stores 1e-7 as 1e-7, and reads the exact values that the Calculator stores.
fn numbers_python_keeps_values(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::PythonShell);
	c.wait("Shell page", || !t.shell_views().is_empty())?;
	let shell = t.shell_views().first().cloned().ok_or("shell")?;
	let problem = t.page().problem;
	for (name, kind, value) in [
		("p", VarKind::Number, "1/4"),
		("q", VarKind::Number, "\u{221A}(2)"),
		("l", VarKind::List, "{1/2,3}"),
	] {
		let variable = Variable::new(name, kind, value);
		check(t.apply(Edit::SetVariable { problem, variable }), || {
			format!("{name} is not stored")
		})?;
	}
	for line in [
		"from ti_system import *",
		"store_value('a', 1e-7)",
		"store_value('b', -2.5e16)",
		"store_list('m', [2.5e-6, 1])",
		"print('back', recall_value('a'), recall_value('b'), recall_list('m'))",
		"print('exact', recall_value('p'), round(recall_value('q'), 5), recall_list('l'))",
		"print('abs', eval_function('abs', -1e-7))",
		"store_value('n', float('nan'))",
		"recall_value('nothere')",
		"recall_list('p')",
		"recall_value('l')",
		"print('done')",
	] {
		c.h.wait(line, 20, || !t.python.running())?;
		shell.entry.set_text(line);
		shell.entry.emit_activate();
	}
	c.h.wait("done", 20, || t.python.transcript().ends_with("done\n"))?;
	let said = t.python.transcript();
	let stored: Vec<String> = {
		let doc = t.doc.borrow();
		let problem = doc.problem(problem).map_err(|e| e.to_string())?;
		let value = |n: &str| problem.variable(n).map(|v| v.value);
		["a", "b", "m", "n"].iter().map(|n| format!("{:?}", value(n))).collect()
	};
	c.h.shot("numbers-python.png")?;
	let want = [
		"back 1e-07 -2.5e+16 [2.5e-06, 1]\n",
		"exact 0.25 1.41421 [0.5, 3]\n",
		"abs 1e-07\n",
		"n cannot be stored",
		"TypeError: Variable does not exist",
		"TypeError: Variable must be a list",
		"TypeError: Variable must be a number",
	];
	let missing: Vec<_> = want.iter().filter(|w| !said.contains(**w)).collect();
	close(c)?;
	c.wait("one document less", || c.w.document_titles().len() == open)?;
	check(missing.is_empty() && stored[3] == "None", || {
		format!("not said: {missing:?}; stored {stored:?}; the Shell: {said:?}")
	})
}
