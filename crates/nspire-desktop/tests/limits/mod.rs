//! Graphs and lists that follow what the user changed elsewhere, the cost of heavy foreign pages on the GTK thread,
//! and one file in two tabs.

use super::*;
use nspire_doc::apps::{
	App, AxisVar, Cell, DataStatsEdit, GeometryEdit, GraphsEdit, ListsEdit, PlotKind, PlotSpec, Plotted,
};
use nspire_doc::apps::{Inline, MathBox, NotesEdit, Paragraph};
use nspire_doc::sym::{VarKind, Variable};

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("limits_analytic_function_follows", limits_analytic_function_follows),
	("limits_relation_cost", limits_relation_cost),
	("limits_doubling_functions", limits_doubling_functions),
	("limits_graph_of_a_shifted_function", limits_graph_of_a_shifted_function),
	(
		"limits_graph_of_an_iterated_function",
		limits_graph_of_an_iterated_function,
	),
	("limits_python_stores_small_numbers", limits_python_stores_small_numbers),
	(
		"limits_python_recalls_exact_numbers",
		limits_python_recalls_exact_numbers,
	),
	(
		"limits_graph_of_integrals_and_programs",
		limits_graph_of_integrals_and_programs,
	),
	("limits_plots_of_exact_values", limits_plots_of_exact_values),
	("limits_script_long_error", limits_script_long_error),
	("limits_text_that_evaluates_itself", limits_text_that_evaluates_itself),
	("limits_entry_that_evaluates_itself", limits_entry_that_evaluates_itself),
	(
		"limits_function_follows_a_new_value",
		limits_function_follows_a_new_value,
	),
	(
		"limits_window_closes_over_open_cell",
		limits_window_closes_over_open_cell,
	),
	("limits_open_twice", limits_open_twice),
	("limits_window_closes_over_script", limits_window_closes_over_script),
	("limits_save_over_open_file", limits_save_over_open_file),
	("limits_point_drag_cell_formulas", limits_point_drag_cell_formulas),
	("limits_many_plotted_functions", limits_many_plotted_functions),
	("limits_tiny_bins", limits_tiny_bins),
	("limits_remove_table_keeps_cells", limits_remove_table_keeps_cells),
	("limits_copy_through_a_link", limits_copy_through_a_link),
	("limits_relation_uses_variables", limits_relation_uses_variables),
	("limits_save_through_a_link", limits_save_through_a_link),
	("limits_equations_with_decimals", limits_equations_with_decimals),
	("limits_open_cell_is_saved", limits_open_cell_is_saved),
	("limits_open_cell_asks_on_close", limits_open_cell_asks_on_close),
];

/// A saved document with a Lists page, the keyboard on cell A1, and `text` typed there without Enter.
fn type_in_cell(c: &Ctx, name: &str, text: &str) -> Result<DocTab, String> {
	let bytes = Document::new(NewApp::Lists).save().map_err(|e| e.to_string())?;
	let t = open_doc(c, name, &bytes)?;
	c.wait("Lists page", || t.lists_view().is_some())?;
	focus_main(c)?;
	t.lists_view().ok_or("no Lists")?.focus();
	c.h.pump(200);
	c.h.xdotool(&["type", "--delay", "40", text])?;
	c.h.pump(300);
	c.h.shot(&format!("limits-{name}.png"))?;
	Ok(t)
}

fn cells_of(path: &Path) -> Result<Vec<String>, String> {
	let doc = Document::open(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let App::Lists(s) = doc.pane(PANE).and_then(|p| p.app()).map_err(|e| e.to_string())? else {
		return Err("no Lists page".into());
	};
	Ok(s.columns
		.iter()
		.flat_map(|c| c.cells.iter().map(|c| format!("{}={}", c.formula, c.data)))
		.collect())
}

/// Save while a cell is still open: the file holds what is typed there.
fn limits_open_cell_is_saved(c: &Ctx) -> Result<(), String> {
	let mut wrong = Vec::new();
	for (name, text) in [("open-value.tns", "42"), ("open-formula.tns", "=6*7")] {
		type_in_cell(c, name, text)?;
		c.w.activate("save");
		c.h.pump(1500);
		let cells = cells_of(&c.docs.join(name))?;
		if !cells.iter().any(|s| s.contains("42")) {
			wrong.push(format!("{text} typed, then Save: the file holds {cells:?}"));
		}
	}
	close_documents(c, &[]);
	check(wrong.is_empty(), || wrong.join("; "))
}

/// Close while a cell is still open: the app asks, and Yes stores what is typed there.
fn limits_open_cell_asks_on_close(c: &Ctx) -> Result<(), String> {
	let t = type_in_cell(c, "open-close.tns", "42")?;
	c.w.activate("close-document");
	let gone = || !c.w.tabs().iter().any(|o| o.root == t.root);
	c.wait("a question or a closed tab", || {
		gone() || c.h.window("Save Document").is_some()
	})?;
	check(!gone(), || "the tab closed without a question; 42 is lost".into())?;
	c.h.answer("Save Document", "Yes")?;
	c.wait("closed", gone)?;
	let cells = cells_of(&c.docs.join("open-close.tns"))?;
	check(cells.iter().any(|s| s.contains("42")), || {
		format!("the file holds {cells:?}")
	})
}

/// The same text typed in the Calculator is an error, and the app lives.
fn limits_entry_that_evaluates_itself(c: &Ctx) -> Result<(), String> {
	c.w.new_document();
	c.h.pump(300);
	focus_main(c)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Calculator", || tab(c).is_ok_and(|t| t.calc_view().is_some()))?;
	calc_type(c, "s:=\"expr(s)\"", false)?;
	let (_, result) = calc_type(c, "expr(s)", false)?;
	eprintln!("entry: {result}");
	check(result.starts_with("Error"), || result.clone())?;
	close(c)
}

/// `a:=5` after `q(x):=a*x^2`: the engine's answers about q are those with a = 5.
fn limits_function_follows_a_new_value(c: &Ctx) -> Result<(), String> {
	c.w.new_document();
	c.h.pump(300);
	focus_main(c)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Calculator", || tab(c).is_ok_and(|t| t.calc_view().is_some()))?;
	let entries = [
		"a:=3",
		"q(x):=a*x^2",
		"a:=5",
		"q(1)",
		"solve(q(x)=45,x)",
		"factor(q(x))",
		"nSolve(q(x)=45,x,0,9)",
	];
	let mut rows = Vec::new();
	for e in entries {
		rows.push(calc_type(c, e, false)?.1);
	}
	close(c)?;
	let right = ["3", "Done", "5", "5", "x=\u{2212}3 or x=3", "5*x^2", "3."];
	check(rows == right, || format!("{rows:?}, not {right:?}"))
}

/// A document whose Notes box evaluates a text that names itself opens, and the app lives.
fn limits_text_that_evaluates_itself(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("s", VarKind::String, "\"expr(s)\""),
	})
	.map_err(|e| e.to_string())?;
	let one = nspire_math::MathNode::int(1);
	let evaluated = MathBox::from_text("expr(s)").with_result(&one, &one, false);
	let text = Paragraph::new(vec![Inline::Math(evaluated)]);
	doc.apply(Edit::Notes {
		pane: PANE,
		edit: NotesEdit::SetParagraph {
			index: 0,
			paragraph: text,
		},
	})
	.map_err(|e| e.to_string())?;
	open_doc(c, "limits-own-text.tns", &doc.save().map_err(|e| e.to_string())?)?;
	let results = || {
		tab(c)
			.ok()
			.and_then(|t| t.notes_view())
			.map(|v| v.results())
			.unwrap_or_default()
	};
	c.h.pump(5_000);
	eprintln!("on open: {:?}", results());
	tab(c)?.notes_view().ok_or("no Notes view")?.evaluate_all();
	c.wait("a result", || !results().is_empty())?;
	eprintln!("evaluated: {:?}", results());
	close(c)
}

/// What is typed in a cell and not entered yet counts as unsaved when the main window closes, a formula too.
fn limits_window_closes_over_open_cell(c: &Ctx) -> Result<(), String> {
	let mut lost = Vec::new();
	for (name, text) in [("window-formula.tns", "=6*7"), ("window-value.tns", "42")] {
		let t = type_in_cell(c, name, text)?;
		c.w.win.close();
		let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
		while c.w.win.is_visible() && c.h.window("Save Document").is_none() && std::time::Instant::now() < end {
			c.h.pump(50);
		}
		if c.h.window("Save Document").is_none() {
			lost.push(format!(
				"{text}: no question (window visible: {})",
				c.w.win.is_visible()
			));
			break;
		}
		c.h.answer("Save Document", "Cancel")?;
		drop(t);
		c.w.activate("close-document");
		c.h.answer("Save Document", "No")?;
	}
	check(lost.is_empty(), || format!("{lost:?}"))
}

/// An equation with a decimal number, and numeric answers after a cubic, on the Calculator page.
fn limits_equations_with_decimals(c: &Ctx) -> Result<(), String> {
	c.w.new_document();
	c.h.pump(300);
	focus_main(c)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Calculator", || tab(c).is_ok_and(|t| t.calc_view().is_some()))?;
	let mut rows = Vec::new();
	for entry in [
		"solve(x^2=2.25,x)",
		"solve(2.*x+1=5,x)",
		"nInt(x^2,x,0,1)",
		"solve(x^3+x+1=0,x)",
		"nInt(x^2,x,0,1)",
	] {
		rows.push(calc_type(c, entry, false)?);
	}
	rows.push(calc_type(c, "solve(x^2=2,x)", true)?);
	c.h.shot("limits-equations.png")?;
	let results: Vec<_> = rows.iter().map(|(_, r)| r.replace('−', "-")).collect();
	let want = [
		"x=-1.5 or x=1.5",
		"x=2.",
		"0.333333",
		"x=-0.682328",
		"0.333333",
		"x=-1.41421 or x=1.41421",
	];
	check(results == want, || format!("{rows:?}"))
}

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// CPU time of this thread, which other programs on the machine do not change.
pub fn cpu() -> Duration {
	let ns = std::fs::read_to_string("/proc/thread-self/schedstat")
		.ok()
		.and_then(|s| s.split_whitespace().next()?.parse().ok())
		.unwrap_or(0);
	Duration::from_nanos(ns)
}

/// Runs the main loop for `ms` and returns the most CPU time one turn of it took.
pub fn longest_turn(ms: u64) -> Duration {
	let ctx = glib::MainContext::default();
	let end = std::time::Instant::now() + Duration::from_millis(ms);
	let mut longest = Duration::ZERO;
	while std::time::Instant::now() < end {
		let start = cpu();
		if ctx.iteration(false) {
			longest = longest.max(cpu() - start);
		} else {
			std::thread::sleep(Duration::from_millis(2));
		}
	}
	longest
}

fn open_doc(c: &Ctx, name: &str, bytes: &[u8]) -> Result<DocTab, String> {
	let path = c.docs.join(name);
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	let open = c.w.document_titles().len();
	c.w.open_computer_document(path);
	c.h.wait("opened", 300, || c.w.document_titles().len() == open + 1)?;
	tab(c)
}

fn close(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let dirty = w.current_tab().is_some_and(|t| t.dirty());
	w.activate("close-document");
	if dirty {
		c.h.answer("Save Document", "No")?;
	}
	c.h.wait("closed", 60, || w.document_titles().len() + 1 == open)
}

fn function(name: &str, body: &str) -> Result<Edit, String> {
	Ok(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetFunction {
			name: name.into(),
			expr: nspire_math::parse(body).map_err(|e| e.to_string())?,
		},
	})
}

fn number_variable(name: &str, value: &str) -> Edit {
	Edit::SetVariable {
		problem: 0,
		variable: Variable::new(name, VarKind::Number, value),
	}
}

/// f1(x)=f2(x)+1 and f3(x)=a·x in the analytic window follow a new f2 and a new a, as on a Graphs page.
fn limits_analytic_function_follows(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Geometry);
	for e in [
		Edit::Geometry {
			pane: PANE,
			edit: GeometryEdit::AnalyticWindow(true),
		},
		number_variable("a", "2"),
		function("f2", "x")?,
		function("f1", "f2(x)+1")?,
		function("f3", "a*x")?,
	] {
		doc.apply(e).map_err(|e| e.to_string())?;
	}
	let t = open_doc(c, "limits-analytic.tns", &doc.save().map_err(|e| e.to_string())?)?;
	c.wait("Geometry", || t.geometry_view().is_some())?;
	let at = |name: &str| t.geometry_view().and_then(|v| v.curve_value(name, 1.0));
	c.wait("compiled", || at("f1") == Some(2.0) && at("f3") == Some(2.0))
		.map_err(|e| format!("{e}: f1(1)={:?} f3(1)={:?}", at("f1"), at("f3")))?;
	check(t.apply(function("f2", "x+5")?), || "f2 refused".into())?;
	let first = c.wait("f1 follows f2", || at("f1") == Some(7.0)).map_err(|_| {
		format!(
			"f2(x):=x+5 leaves f1(x)=f2(x)+1 drawn at f1(1)={:?}, not 7; f2(1)={:?}",
			at("f1"),
			at("f2")
		)
	});
	check(t.apply(number_variable("a", "4")), || "a refused".into())?;
	let second = c
		.wait("f3 follows a", || at("f3") == Some(4.0))
		.map_err(|_| format!("a:=4 leaves f3(x)=a*x drawn at f3(1)={:?}, not 4", at("f3")));
	close(c)?;
	match (first, second) {
		(Ok(()), Ok(())) => Ok(()),
		(a, b) => Err([a.err(), b.err()].into_iter().flatten().collect::<Vec<_>>().join("; ")),
	}
}

fn relations(n: usize, text: impl Fn(usize) -> String) -> Result<Vec<u8>, String> {
	let mut doc = Document::new(NewApp::Graphs);
	for i in 0..n {
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetRelation {
				name: None,
				relation: nspire_math::parse(&text(i)).map_err(|e| e.to_string())?,
			},
		})
		.map_err(|e| e.to_string())?;
	}
	doc.save().map_err(|e| e.to_string())
}

/// The CPU time of one redraw of a Graphs page with one relation, with 99, and with one long relation.
fn limits_relation_cost(c: &Ctx) -> Result<(), String> {
	let mut out = Vec::new();
	let long = |i: usize| {
		let sum: Vec<String> = (0..900).map(|k| format!("sin({k}*x*y)")).collect();
		format!("{}<={i}", sum.join("+"))
	};
	for (what, bytes) in [
		("1 circle", relations(1, |_| "x^2+y^2<=9".into())?),
		("99 circles", relations(99, |i| format!("x^2+y^2<={i}"))?),
		("one relation of 900 terms", relations(1, long)?),
		("10 relations of 900 terms", relations(10, long)?),
	] {
		let t = open_doc(c, "limits-relations.tns", &bytes)?;
		c.wait("Graphs", || t.graphs_view().is_some())?;
		c.h.pump(300);
		let v = t.graphs_view().ok_or("graphs view")?;
		let mut w = v.window();
		w.xmax += 0.5;
		v.set_window(w);
		let turn = longest_turn(1500);
		println!("{what}: {turn:?}");
		out.push((what, turn));
		drop(v);
		drop(t);
		close(c)?;
	}
	check(out.iter().all(|(_, t)| *t < Duration::from_secs(2)), || {
		format!("CPU time of one redraw on the GTK thread: {out:?}")
	})
}

/// `x²+y²=a` with `a:=9` is the circle that `x²+y²=9` is.
fn limits_relation_uses_variables(c: &Ctx) -> Result<(), String> {
	let mut out = Vec::new();
	for text in ["x^2+y^2=9", "x^2+y^2=a", "y=g(x)+y^3"] {
		let mut doc = Document::new(NewApp::Graphs);
		for v in [
			Variable::new("a", VarKind::Number, "9"),
			Variable {
				params: Some("x".into()),
				..Variable::new("g", VarKind::Function, "x^2")
			},
		] {
			doc.apply(Edit::SetVariable {
				problem: 0,
				variable: v,
			})
			.map_err(|e| e.to_string())?;
		}
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetRelation {
				name: None,
				relation: nspire_math::parse(text).map_err(|e| e.to_string())?,
			},
		})
		.map_err(|e| format!("{text}: {e}"))?;
		let t = open_doc(c, "limits-relation.tns", &doc.save().map_err(|e| e.to_string())?)?;
		let drawn = || {
			let shapes = t.graphs_view().map(|v| v.relation_shapes()).unwrap_or_default();
			shapes.first().map_or(0, |d| d.0)
		};
		let _ = c.wait("the curve", || drawn() > 0);
		out.push((text, drawn()));
		drop(t);
		close(c)?;
	}
	check(out.iter().all(|(_, n)| *n > 0), || format!("segments drawn: {out:?}"))
}

/// Save on a document opened through a link writes the file the link names, and the link stays.
fn limits_save_through_a_link(c: &Ctx) -> Result<(), String> {
	let (real, link) = (c.docs.join("limits-target.tns"), c.docs.join("limits-file-link.tns"));
	let bytes = Document::new(NewApp::Notes).save().map_err(|e| e.to_string())?;
	std::fs::write(&real, &bytes).map_err(|e| e.to_string())?;
	std::os::unix::fs::symlink(&real, &link).map_err(|e| e.to_string())?;
	let open = c.w.document_titles().len();
	c.w.open_computer_document(link.clone());
	c.wait("opened", || c.w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	t.apply(Edit::Notes {
		pane: PANE,
		edit: nspire_doc::apps::NotesEdit::SetText("changed".into()),
	});
	let saved = c.w.save_tab_to(&t, &link);
	drop(t);
	close(c)?;
	let still = std::fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink());
	let changed = std::fs::read(&real).is_ok_and(|b| b != bytes);
	let _ = std::fs::remove_file(&link);
	let _ = std::fs::remove_file(&real);
	check(still && changed, || {
		format!("after Save ({saved:?}): the link is still a link: {still}, its file has the change: {changed}")
	})
}

/// f1=f2+f2, f2=f3+f3 and so on to f30=x: the page opens and the window still answers.
fn limits_doubling_functions(c: &Ctx) -> Result<(), String> {
	const N: usize = 30;
	let mut doc = Document::new(NewApp::Graphs);
	doc.apply(function(&format!("f{N}"), "x")?).map_err(|e| e.to_string())?;
	for i in (1..N).rev() {
		doc.apply(function(&format!("f{i}"), &format!("f{0}(x)+f{0}(x)", i + 1))?)
			.map_err(|e| e.to_string())?;
	}
	let t = open_doc(c, "limits-doubling.tns", &doc.save().map_err(|e| e.to_string())?)?;
	c.wait("Graphs", || t.graphs_view().is_some())?;
	let turn = longest_turn(4000);
	println!("doubling: {turn:?}");
	drop(t);
	close(c)?;
	// Without a limit each function takes twice the time of the one before: minutes. The figure's samples of all graphs
	// take up to 2.5 s in this build.
	check(turn < Duration::from_secs(10), || {
		format!("{N} functions that double through each other: one turn of the GTK thread takes {turn:?} of CPU")
	})
}

fn notes_text_of(path: &Path) -> Result<String, String> {
	let d = Document::open(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	match d.pane(PANE).and_then(|p| p.app()) {
		Ok(App::Notes(n)) => Ok(format!("{:?}", n.paragraphs)),
		_ => Err("no Notes page".into()),
	}
}

/// The same file opened twice before the first tab shows is one tab.
fn limits_open_twice(c: &Ctx) -> Result<(), String> {
	let path = c.docs.join("limits-twice.tns");
	let doc = Document::new(NewApp::Notes);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let open = c.w.document_titles().len();
	c.w.open_computer_document(path.clone());
	c.w.open_computer_document(path.clone());
	c.wait("opened", || c.w.document_titles().len() > open)?;
	c.h.pump(3000);
	let tabs = c.w.document_titles().len() - open;
	for _ in 0..tabs {
		close(c)?;
	}
	check(tabs == 1, || {
		format!("one file opened twice at once gives {tabs} tabs of it")
	})
}

/// Save As onto a file that is open in another tab: the two tabs must not write over each other unseen.
fn limits_save_over_open_file(c: &Ctx) -> Result<(), String> {
	let notes = |c: &Ctx, name: &str| -> Result<(DocTab, PathBuf), String> {
		let bytes = Document::new(NewApp::Notes).save().map_err(|e| e.to_string())?;
		let t = open_doc(c, name, &bytes)?;
		c.wait("Notes", || t.notes_view().is_some())?;
		Ok((t, c.docs.join(name)))
	};
	let (a, path) = notes(c, "limits-first.tns")?;
	let (b, _) = notes(c, "limits-second.tns")?;
	b.notes_view().ok_or("notes")?.buffer().insert_at_cursor("second work");
	if c.w.save_tab_to(&b, &path).is_err() {
		let third = c.docs.join("limits-third.tns");
		c.w.save_tab_to(&b, &third)?;
		let kept = !notes_text_of(&path)?.contains("second work") && notes_text_of(&third)?.contains("second work");
		drop((a, b));
		close(c)?;
		close(c)?;
		return check(kept, || "refused, and yet the file or the tab changed".into());
	}
	check(notes_text_of(&path)?.contains("second work"), || "not saved".into())?;
	let same = a.path() == b.path();
	a.notes_view().ok_or("notes")?.buffer().insert_at_cursor("first");
	let again = a.path().ok_or("path")?;
	c.w.save_tab_to(&a, &again)?;
	let held = notes_text_of(&path)?;
	let clean = !b.dirty();
	drop((a, b));
	close(c)?;
	close(c)?;
	check(held.contains("second work"), || {
		format!(
			"both tabs hold {path:?} ({same}); Save in the first wrote over the second's work, whose tab says saved ({clean})"
		)
	})
}

/// Dragging a scatter plot's point leaves the formulas of the other cells of its column.
fn limits_point_drag_cell_formulas(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = w.new_document();
	focus_main(c)?;
	c.wait("Press menu page", || w.action_enabled("insert-lists"))?;
	c.h.xdotool(&["key", "4"])?;
	c.wait("Lists page", || t.lists_view().is_some())?;
	for (column, name) in [(0, "xs"), (1, "ys")] {
		t.apply(Edit::Lists {
			pane: PANE,
			edit: ListsEdit::SetColumnName {
				column,
				name: Some(name.into()),
			},
		});
	}
	for row in 1..=5u32 {
		for (column, formula, data) in [
			(0usize, format!("={row}"), row.to_string()),
			(1, format!("=a{row}^2"), (row * row).to_string()),
		] {
			t.apply(Edit::Lists {
				pane: PANE,
				edit: ListsEdit::SetCell {
					column,
					cell: Cell { row, formula, data },
				},
			});
		}
	}
	let formulas = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s
			.columns
			.get(1)
			.map(|c| c.cells.iter().map(|c| c.formula.clone()).collect::<Vec<_>>())
			.unwrap_or_default(),
		_ => Vec::new(),
	};
	let list = || {
		t.doc
			.borrow()
			.problem(0)
			.ok()
			.and_then(|p| p.variable("ys"))
			.map(|v| v.value)
			.unwrap_or_default()
	};
	c.wait("computed", || list().replace(' ', "") == "{1,4,9,16,25}")
		.map_err(|e| format!("{e}: {} {:?}", list(), formulas()))?;
	let before = formulas();
	w.activate("insert-datastats");
	c.wait("Data & Statistics", || t.datastats_view().is_some())?;
	let v = t.datastats_view().ok_or("view")?;
	v.set_variable(true, Some("xs".into()));
	c.h.pump(500);
	v.set_variable(false, Some("ys".into()));
	c.wait("five points", || v.dots().len() == 5 && v.captions().1 == "ys")?;
	c.h.pump(500);
	let (ax, ay, _) = v.dots()[2];
	let pt = v
		.area
		.compute_point(&w.win, &gtk::graphene::Point::new(ax as f32, ay as f32))
		.ok_or("area position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
	c.h.pump(200);
	c.h.xdotool(&["mousedown", "1"])?;
	c.h.pump(200);
	for i in 1..=8 {
		c.h.xdotool(&["mousemove", &x.to_string(), &(y - 4 * i).to_string()])?;
		c.h.pump(50);
	}
	c.h.xdotool(&["mouseup", "1"])?;
	c.h.pump(1000);
	let (after, now) = (formulas(), list());
	println!("before {before:?}\nafter {after:?}\nlist {now}");
	close(c)?;
	let kept = |r: usize| before.get(r) == after.get(r);
	check([0, 1, 3, 4].iter().all(|&r| kept(r)), || {
		format!("a drag of point 3 replaced the formulas of the other cells: {before:?} is now {after:?}")
	})
}

/// A folder and a link to it: a file dropped from one onto the other is the same file, and Yes must not empty it.
fn limits_copy_through_a_link(c: &Ctx) -> Result<(), String> {
	let (real, link) = (c.docs.join("limits-real"), c.docs.join("limits-link"));
	std::fs::create_dir_all(&real).map_err(|e| e.to_string())?;
	std::os::unix::fs::symlink(&real, &link).map_err(|e| e.to_string())?;
	let file = real.join("keep.tns");
	std::fs::copy(c.docs.join("Getting Started.tns"), &file).map_err(|e| e.to_string())?;
	let size = || std::fs::metadata(&file).map_or(0, |m| m.len());
	let before = size();
	let item = Item {
		place: Place::Computer(file.clone()),
		is_dir: false,
	};
	let asked = c.w.drop_items(vec![item], Place::Computer(link.clone()));
	let answer = if asked {
		c.h.answer("Warning", "Yes")
	} else {
		Ok("not asked".into())
	};
	c.h.pump(1500);
	let after = size();
	let _ = std::fs::remove_file(&link);
	let _ = std::fs::remove_dir_all(&real);
	check(before > 0 && after == before, || {
		format!("the file held {before} bytes, and {after} after a drop onto a link to its folder ({answer:?})")
	})
}

/// A Graphs page grouped with a Lists page that shows its function table: Remove Table must not throw the cells away.
fn limits_remove_table_keeps_cells(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Graphs);
	let lists = PageId { problem: 0, page: 1 };
	let pane = PaneId { page: 1, ..PANE };
	let cell = |row: u32| Edit::Lists {
		pane,
		edit: ListsEdit::SetCell {
			column: 0,
			cell: Cell {
				row,
				formula: format!("={}", row * 7),
				data: (row * 7).to_string(),
			},
		},
	};
	for e in [
		function("f1", "x")?,
		Edit::AddPage {
			at: lists,
			app: Some(NewApp::Lists),
		},
		cell(1),
		cell(2),
		Edit::Lists {
			pane,
			edit: ListsEdit::ShowTable(true),
		},
		Edit::GroupPages {
			page: PageId { problem: 0, page: 0 },
		},
	] {
		doc.apply(e).map_err(|e| e.to_string())?;
	}
	let held = |d: &Document| {
		let mut n = 0;
		for p in d.problem(0).iter().flat_map(|p| p.pages().collect::<Vec<_>>()) {
			for q in p.panes() {
				if let Ok(App::Lists(s)) = q.app() {
					n += s.columns.iter().map(|c| c.cells.len()).sum::<usize>();
				}
			}
		}
		n
	};
	check(held(&doc) == 2, || format!("{} cells before", held(&doc)))?;
	let t = open_doc(c, "limits-table.tns", &doc.save().map_err(|e| e.to_string())?)?;
	c.wait("Graphs", || t.graphs_view().is_some())?;
	c.h.pump(500);
	c.h.shot("limits-table-before.png")?;
	t.graphs_view().ok_or("graphs")?.menu("remove-table");
	c.h.pump(1000);
	let left = held(&t.doc.borrow());
	drop(t);
	close(c)?;
	check(left == 2, || {
		format!("Remove Table on a Graphs page left {left} of the 2 cells of the Lists application beside it")
	})
}

fn scatter_doc() -> Result<Document, String> {
	let mut doc = Document::new(NewApp::DataStats);
	for (name, value) in [("xs", "{1,2,3,4,5}"), ("ys", "{9,7,6,4,2}")] {
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new(name, VarKind::List, value),
		})
		.map_err(|e| e.to_string())?;
	}
	Ok(doc)
}

/// Data & Statistics pages with 1, 10 and 40 plotted functions: the CPU time of one turn of the GTK thread.
fn limits_many_plotted_functions(c: &Ctx) -> Result<(), String> {
	let mut out = Vec::new();
	for (n, body) in [
		(1, "x+"),
		(10, "x+"),
		(1, "sin(x*100*"),
		(1, "sin(x*1000*"),
		(10, "sin(x*100*"),
		(40, "sin(x*100*"),
	] {
		let turn = plotted_functions(c, n, body)?;
		println!("plotted {n} of {body}: {turn:?}");
		out.push((n, body, turn));
	}
	check(out.iter().all(|(_, _, t)| *t < Duration::from_secs(2)), || {
		format!("CPU time of one turn of the GTK thread: {out:?}")
	})
}

fn plotted_functions(c: &Ctx, count: usize, body: &str) -> Result<Duration, String> {
	let text = |i: usize| {
		if body.contains('(') {
			format!("{body}{i})")
		} else {
			format!("{body}{i}")
		}
	};
	let t = open_doc(
		c,
		"limits-plotted.tns",
		&scatter_doc()?.save().map_err(|e| e.to_string())?,
	)?;
	c.wait("view", || t.datastats_view().is_some())?;
	let v = t.datastats_view().ok_or("view")?;
	v.set_variable(true, Some("xs".into()));
	c.h.pump(500);
	v.set_variable(false, Some("ys".into()));
	c.wait("five points", || v.dots().len() == 5 && v.captions().1 == "ys")?;
	let base = t.bytes()?;
	drop(v);
	drop(t);
	close(c)?;
	let mut doc = Document::open(&base).map_err(|e| e.to_string())?;
	for i in 1..=count {
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable {
				params: Some("x".into()),
				..Variable::new(&format!("g{i}"), VarKind::Function, &text(i))
			},
		})
		.map_err(|e| e.to_string())?;
		doc.apply(Edit::DataStats {
			pane: PANE,
			edit: DataStatsEdit::Plotted(Plotted {
				name: format!("g{i}"),
				expression: text(i),
				shown: text(i),
				function: true,
			}),
		})
		.map_err(|e| e.to_string())?;
	}
	let t = open_doc(c, "limits-plotted.tns", &doc.save().map_err(|e| e.to_string())?)?;
	c.wait("view", || t.datastats_view().is_some())?;
	let turn = longest_turn(5_000);
	c.h.shot(&format!("limits-plotted-{count}-{}.png", body.len()))?;
	drop(t);
	close(c)?;
	Ok(turn)
}

/// A stored bin width of 1e-300, 0 or a huge one, on a list of one value and on a spread one, opens and draws.
fn limits_tiny_bins(c: &Ctx) -> Result<(), String> {
	for list in ["{5}", "{1,2,3,4,1000000}"] {
		for width in [1e-300, 0.0, -1.0, 1e300, f64::NAN] {
			let mut doc = scatter_doc()?;
			doc.apply(Edit::SetVariable {
				problem: 0,
				variable: Variable::new("xs", VarKind::List, list),
			})
			.map_err(|e| e.to_string())?;
			doc.apply(Edit::DataStats {
				pane: PANE,
				edit: DataStatsEdit::Plot(PlotSpec {
					kind: PlotKind::Histogram,
					x: Some(AxisVar {
						name: "xs".into(),
						categories: Vec::new(),
					}),
					y: None,
					x_range: Some([0.0, 10.0]),
					y_range: Some([0.0, 5.0]),
					bins: Some([1.0, 0.0, 0.0]),
					normal: None,
				}),
			})
			.map_err(|e| e.to_string())?;
			let refused = doc
				.apply(Edit::DataStats {
					pane: PANE,
					edit: DataStatsEdit::Bins {
						bins: [width, 0.0, 0.0],
						x_range: [0.0, 10.0],
						y_range: [0.0, 5.0],
					},
				})
				.is_err();
			println!("{list} {width}: refused {refused}");
			let t = open_doc(c, "limits-bins.tns", &doc.save().map_err(|e| e.to_string())?)?;
			c.wait("view", || t.datastats_view().is_some())?;
			let turn = longest_turn(500);
			drop(t);
			close(c)?;
			check(turn < Duration::from_secs(2), || {
				format!("bins of {width} on {list}: {turn:?}")
			})?;
		}
	}
	Ok(())
}

/// f2(x)=f1(x-3) is f1 moved to the right, and f3(x)=f1(2*x) half as wide.
fn limits_graph_of_a_shifted_function(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Graphs);
	for (i, e) in ["x^2", "f1(x-3)", "f1(2*x)", "f1(x)+1"].iter().enumerate() {
		let edit = GraphsEdit::SetFunction {
			name: format!("f{}", i + 1),
			expr: nspire_math::parse(e).map_err(|e| e.to_string())?,
		};
		doc.apply(Edit::Graphs { pane: PANE, edit })
			.map_err(|e| e.to_string())?;
	}
	let t = open_doc(c, "limits-shifted.tns", &doc.save().map_err(|e| e.to_string())?)?;
	c.wait("Graphs page", || t.graphs_view().is_some())?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.wait("compiled", || v.values_at(1.0).iter().all(|f| f.2.is_some()))?;
	c.h.pump(500);
	c.h.shot("limits-shifted.png")?;
	let y: Vec<Option<f64>> = v.values_at(1.0).iter().map(|f| f.2).collect();
	check(y == [Some(1.0), Some(4.0), Some(4.0), Some(2.0)], || {
		format!("at x = 1 f1 to f4 are {y:?}, not 1, 4, 4 and 2")
	})
}

/// `store_value`, `store_list` and `eval_function` keep numbers that Python writes with an exponent.
fn limits_python_stores_small_numbers(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::PythonShell);
	c.wait("Shell page", || !t.shell_views().is_empty())?;
	let shell = t.shell_views().first().cloned().ok_or("shell")?;
	for line in [
		"from ti_system import *",
		"store_value('a', 1e-7)",
		"store_value('b', 1e16)",
		"store_list('l', [2.5e-6, 1])",
		"print(eval_function('abs', -1e-7))",
		"print('done')",
	] {
		c.h.wait(line, 20, || !t.python.running())?;
		shell.entry.set_text(line);
		shell.entry.emit_activate();
	}
	c.h.wait("done", 20, || t.python.transcript().ends_with("done\n"))?;
	let doc = t.doc.borrow();
	let stored: Vec<(String, f64)> = doc
		.problem(t.page().problem)
		.map_err(|e| e.to_string())?
		.variables()
		.iter()
		.map(|v| {
			let first = v.value.trim_start_matches('{').split(',').next().unwrap_or_default();
			let plain = first
				.replace('\u{2212}', "-")
				.replace(['\u{F000}', '\u{1D07}', 'E'], "e");
			(format!("{}={}", v.name, v.value), plain.parse().unwrap_or(f64::NAN))
		})
		.collect();
	drop(doc);
	let said = t.python.transcript();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || c.w.document_titles().len() == open)?;
	let want = [1e-7, 1e16, 2.5e-6];
	let right = stored.len() == 3 && stored.iter().zip(want).all(|(s, w)| (s.1 / w - 1.0).abs() < 1e-9);
	check(right && said.contains("1e-07\n"), || format!("{stored:?}, {said:?}"))
}

/// `recall_value` and `recall_list` read what the Calculator stores: fractions and roots too.
fn limits_python_recalls_exact_numbers(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::PythonShell);
	c.wait("Shell page", || !t.shell_views().is_empty())?;
	let shell = t.shell_views().first().cloned().ok_or("shell")?;
	let problem = t.page().problem;
	for (name, kind, value) in [
		("a", VarKind::Number, "1/4"),
		("b", VarKind::Number, "\u{2212}5/2"),
		("l", VarKind::List, "{1/2,3}"),
	] {
		let variable = Variable::new(name, kind, value);
		check(t.apply(Edit::SetVariable { problem, variable }), || {
			format!("{name} is not stored")
		})?;
	}
	for line in [
		"from ti_system import *",
		"print(recall_value('a'))",
		"print(recall_value('b'))",
		"print(recall_list('l'))",
		"print('done')",
	] {
		c.h.wait(line, 20, || !t.python.running())?;
		shell.entry.set_text(line);
		shell.entry.emit_activate();
	}
	c.h.wait("done", 20, || t.python.transcript().ends_with("done\n"))?;
	let said = t.python.transcript();
	c.w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || c.w.document_titles().len() == open)?;
	check(
		said.contains("0.25\n") && said.contains("-2.5\n") && said.contains("[0.5, 3"),
		|| said.clone(),
	)
}

/// Functions that only have a value for a number: integrals, sums, statistics and a function of several lines.
fn limits_graph_of_integrals_and_programs(c: &Ctx) -> Result<(), String> {
	const CASES: &[(&str, f64)] = &[
		("nInt(t^2,t,0,x)", 1.0 / 3.0),
		("\u{222B}(\u{212F}^(-t^2),t,0,x)", 0.746_824_132_812_427),
		("sum(seq(x^k/k!,k,0,3))", 8.0 / 3.0),
		("\u{2211}(x^k/k!,k,0,3)", 8.0 / 3.0),
		("nDeriv(x^3,x)", 3.000_001),
		("d(sin(x),x)", 0.540_302_305_868_14),
		("normPdf(x,0,1)", 0.241_970_724_519_143),
		("normCdf(0,x,0,1)", 0.341_344_746_068_543),
		("max(x,0.5)", 1.0),
		("polyEval({1,2},x)", 3.0),
		("det([[x,1][1,3]])", 2.0),
		("dotP({x,1},{2,x})", 3.0),
		("g(x)", 5.0),
		("h(x)", 7.0),
	];
	let mut doc = Document::new(NewApp::Graphs);
	for (name, body) in [
		("g", "Func\r:If t<0 Then\r:Return 4\r:Else\r:Return 5\r:EndIf\r:EndFunc"),
		(
			"h",
			"Func\r:Local s,i\r:s:=0\r:For i,1,3\r:s:=s+i*t\r:EndFor\r:Return s+1\r:EndFunc",
		),
	] {
		let mut v = Variable::new(name, VarKind::Function, body);
		v.params = Some("t".into());
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: v,
		})
		.map_err(|e| e.to_string())?;
	}
	for (i, (e, _)) in CASES.iter().enumerate() {
		let edit = GraphsEdit::SetFunction {
			name: format!("f{}", i + 1),
			expr: nspire_math::parse(e).map_err(|e| e.to_string())?,
		};
		doc.apply(Edit::Graphs { pane: PANE, edit })
			.map_err(|e| e.to_string())?;
	}
	let t = open_doc(c, "limits-integrals.tns", &doc.save().map_err(|e| e.to_string())?)?;
	c.wait("Graphs page", || t.graphs_view().is_some())?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.h.pump(8000);
	c.h.shot("limits-integrals.png")?;
	let wrong: Vec<String> = v
		.values_at(1.0)
		.iter()
		.zip(CASES)
		.filter(|(f, (_, want))| f.2.is_none_or(|y| (y - want).abs() > 1e-6))
		.map(|(f, (e, want))| format!("{e} at 1: {:?}, not {want}", f.2))
		.collect();
	check(wrong.is_empty(), || wrong.join("; "))
}

/// A script that ends with an error of ten million characters does not stop the window.
fn limits_script_long_error(c: &Ctx) -> Result<(), String> {
	let source = "error(string.rep('word ', 2000000))\n".to_owned();
	let mut doc = Document::new(NewApp::Lua { source });
	let t = open_doc(c, "limits-error.tns", &doc.save().map_err(|e| e.to_string())?)?;
	doc.undo();
	let ctx = gtk::glib::MainContext::default();
	let mut longest = std::time::Duration::ZERO;
	let mut shown = false;
	for _ in 0..2000 {
		let start = CpuInstant::now();
		if !ctx.iteration(false) {
			std::thread::sleep(std::time::Duration::from_millis(5));
		}
		longest = longest.max(start.elapsed());
		shown = shown
			|| common::texts(t.root.upcast_ref())
				.iter()
				.any(|s| s.starts_with("Error\n\n") || s.starts_with("Insufficient Memory"));
		if longest.as_secs() >= 2 {
			break;
		}
	}
	check(shown && longest.as_millis() < 500, || {
		format!("the error shows: {shown}; the longest turn of the main loop took {longest:?}")
	})
}

/// Script text not yet set in a saved document: closing the main window asks, as closing the document does.
fn limits_window_closes_over_script(c: &Ctx) -> Result<(), String> {
	fn text_view(w: &gtk::Widget) -> Option<gtk::TextView> {
		if let Some(t) = w.downcast_ref::<gtk::TextView>() {
			return Some(t.clone());
		}
		std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| text_view(&c))
	}
	let t = c.w.new_document();
	c.w.activate("insert-script");
	let (d, _) = c.h.dialog("Script Title", 20)?;
	find_entry(d.upcast_ref())
		.ok_or("no title field")?
		.set_text("Stopwatch");
	drop(d);
	c.h.answer("Script Title", "OK")?;
	c.wait("the editor", || c.h.window("Script Editor - Stopwatch").is_some())?;
	c.w.save_tab_to(&t, &c.docs.join("limits-script.tns"))?;
	let ed = c.h.window("Script Editor - Stopwatch").ok_or("no editor")?;
	text_view(ed.upcast_ref())
		.ok_or("no script text")?
		.buffer()
		.insert_at_cursor("-- an hour of work\n");
	check(!t.dirty(), || "the document is unsaved".into())?;
	c.w.win.close();
	c.h.answer("Save Script", "Cancel").map_err(|e| {
		format!(
			"the window closed without a question (visible: {}): {e}",
			c.w.win.is_visible()
		)
	})?;
	check(c.w.win.is_visible(), || "closed after Cancel".into())?;
	// Left open, it makes each later case wait for its question.
	ed.close();
	c.h.answer("Save Script", "No")?;
	drop((t, ed));
	close(c)
}

/// A list with roots, π or fractions, as the Calculator stores it, is a list of numbers for every plot.
fn limits_plots_of_exact_values(c: &Ctx) -> Result<(), String> {
	let list = |name: &str, value: &str| Variable::new(name, VarKind::List, value);
	let vars = [
		list("frac", "{1/2,1/3,2}"),
		list("roots", "{1,\u{221A}(2),\u{221A}(3),2}"),
		list("turns", "{0,\u{3C0}/6,\u{3C0}/2,\u{3C0}}"),
		list("sines", "{sin(1),sin(2),sin(3),0}"),
		list("plain", "{1,2,3,4}"),
	];
	let columns = nspire_desktop::model::datastats::columns_in(&vars, nspire_math::format::AngleMode::Radian);
	let mut wrong: Vec<String> = vars
		.iter()
		.filter(|v| !columns.iter().any(|k| k.name == v.name && k.is_numeric()))
		.map(|v| format!("Data & Statistics has no numbers of {} {}", v.name, v.value))
		.collect();
	let mut doc = Document::new(NewApp::Graphs);
	for variable in vars {
		doc.apply(Edit::SetVariable { problem: 0, variable })
			.map_err(|e| e.to_string())?;
	}
	for (name, y) in [("s1", "roots"), ("s2", "turns")] {
		let edit = GraphsEdit::SetScatter {
			name: name.into(),
			x: "plain".into(),
			y: y.into(),
		};
		doc.apply(Edit::Graphs { pane: PANE, edit })
			.map_err(|e| e.to_string())?;
	}
	let t = open_doc(c, "limits-exact.tns", &doc.save().map_err(|e| e.to_string())?)?;
	c.wait("Graphs page", || t.graphs_view().is_some())?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.h.pump(2000);
	c.h.shot("limits-exact.png")?;
	for name in ["s1", "s2"] {
		let dots = v.scatter_dots(name).map(|d| d.1.len());
		if dots != Some(4) {
			wrong.push(format!("scatter plot {name} has {dots:?} dots, not 4"));
		}
	}
	check(wrong.is_empty(), || wrong.join("; "))
}

/// A function of itself, twenty levels deep, must not stop the window.
fn limits_graph_of_an_iterated_function(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Graphs);
	let mut g = Variable::new("g", VarKind::Function, "3.5*t*(1-t)");
	g.params = Some("t".into());
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: g,
	})
	.map_err(|e| e.to_string())?;
	let deep = "g(".repeat(20) + "x" + &")".repeat(20);
	let edit = GraphsEdit::SetFunction {
		name: "f1".into(),
		expr: nspire_math::parse(&deep).map_err(|e| e.to_string())?,
	};
	doc.apply(Edit::Graphs { pane: PANE, edit })
		.map_err(|e| e.to_string())?;
	let start = CpuInstant::now();
	let t = open_doc(c, "limits-iterated.tns", &doc.save().map_err(|e| e.to_string())?)?;
	c.wait("Graphs page", || t.graphs_view().is_some())?;
	c.h.pump(3000);
	let took = start.elapsed();
	println!("TIME iterated function: {took:?}");
	check(took.as_secs() < 10, || format!("the window stood for {took:?}"))
}
