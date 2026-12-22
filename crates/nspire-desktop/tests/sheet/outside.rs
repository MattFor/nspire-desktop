//! Values stored from outside a spreadsheet: Python, a program, a math box.

use super::*;
use nspire_doc::apps::{AxisVar, DataStatsEdit, GraphsEdit, Inline, MathBox, NotesEdit, Paragraph, PlotKind, PlotSpec};
use nspire_doc::sym::{VarKind, Variable};

/// The math box `text`, which gave 2.
fn ran(text: &str) -> Result<Paragraph, String> {
	let two = nspire_math::parse("2").map_err(|e| e.to_string())?;
	let math = MathBox::from_text(text).with_result(&two, &two, false);
	Ok(Paragraph::new(vec![Inline::Math(math)]))
}

/// Python, a program and a Lua script store `a`, the first two also the list `m`: the cells that read them, the graph
/// `a*x`, the dot plot of `m`, the math box `b:=a+1` and the cell that reads `b` all follow.
pub fn editor_lists_follows_programs(c: &Ctx) -> Result<(), String> {
	let at = |page, pane| PaneId { page, pane, ..PANE };
	let mut doc = Document::new(NewApp::Lists);
	let cell = |row, formula: &str, data: &str| {
		let cell = Cell {
			row,
			formula: formula.into(),
			data: data.into(),
		};
		let edit = ListsEdit::SetCell { column: 0, cell };
		Edit::Lists { pane: PANE, edit }
	};
	let list = AxisVar {
		name: "m".into(),
		categories: Vec::new(),
	};
	let plot = PlotSpec {
		x: Some(list),
		y: None,
		kind: PlotKind::Dot,
		x_range: Some([0.0, 10.0]),
		y_range: None,
		bins: None,
		normal: None,
	};
	let calculator = Edit::AddPage {
		at: at(1, 0).page_id(),
		app: Some(NewApp::Calculator),
	};
	let paragraph = ran("b:=a+1")?;
	let script = "function on.construction() var.store('a', 9) end";
	let script = Edit::AddPage {
		at: at(2, 0).page_id(),
		app: Some(NewApp::Lua { source: script.into() }),
	};
	for edit in [
		Edit::SetVariable {
			problem: 0,
			variable: Variable::new("a", VarKind::Number, "1"),
		},
		Edit::SetVariable {
			problem: 0,
			variable: Variable::new("b", VarKind::Number, "2"),
		},
		Edit::SetVariable {
			problem: 0,
			variable: Variable::new("m", VarKind::List, "{1,2}"),
		},
		cell(1, "=a+1", "2"),
		cell(2, "=sum(m)", "3"),
		cell(3, "=10*b", "20"),
		Edit::InsertApp {
			pane: at(0, 1),
			app: NewApp::PythonShell,
		},
		Edit::InsertApp {
			pane: at(0, 2),
			app: NewApp::Graphs,
		},
		Edit::InsertApp {
			pane: at(0, 3),
			app: NewApp::DataStats,
		},
		Edit::Graphs {
			pane: at(0, 2),
			edit: GraphsEdit::SetFunction {
				name: "f1".into(),
				expr: nspire_math::parse("a*x").map_err(|e| e.to_string())?,
			},
		},
		Edit::DataStats {
			pane: at(0, 3),
			edit: DataStatsEdit::Plot(plot),
		},
		calculator,
		Edit::InsertApp {
			pane: at(1, 1),
			app: NewApp::Notes,
		},
		Edit::Notes {
			pane: at(1, 1),
			edit: NotesEdit::SetParagraph { index: 0, paragraph },
		},
		script,
	] {
		doc.apply(edit).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "outside.tns", &bytes, |t| !t.shell_views().is_empty())?;
	let t = tab(c)?;
	let cells = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns[0].cells.iter().map(|x| x.data.clone()).collect(),
		_ => Vec::new(),
	};
	let slope = || {
		t.set_active(2);
		t.graphs_view().and_then(|v| v.values_at(1.0).first()?.2)
	};
	let dots = || {
		t.set_active(3);
		t.datastats_view().map_or(0, |v| v.dots().len())
	};
	let all = |want: [&str; 3], a: f64, n: usize| {
		c.wait("the page follows", || {
			cells() == want && slope() == Some(a) && dots() == n
		})
		.map_err(|e| format!("{e}: {:?}, not {want:?}, slope {:?}, {} dots", cells(), slope(), dots()))
	};
	all(["2", "3", "20"], 1.0, 2)?;
	let shell = t.shell_views().first().cloned().ok_or("shell")?;
	for line in [
		"from ti_system import *",
		"store_value('a', 5)",
		"store_list('m', [4,5,6])",
	] {
		c.wait(line, || !t.python.running())?;
		shell.entry.set_text(line);
		shell.entry.emit_activate();
	}
	all(["6", "15", "60"], 5.0, 3)?;
	c.h.shot("lists-follows-python.png")?;
	// A program of the Calculator, on the page behind.
	t.go_to(at(1, 0).page_id());
	c.wait("Calculator", || t.calc_view().is_some())?;
	let run = |text: &str| {
		let v = t.calc_view().ok_or("no Calculator")?;
		v.entry.set_text(text);
		v.entry.emit_activate();
		c.wait(text, || t.settled())
	};
	run("Define p()=Prgm:7\u{2192}a:{1,1}\u{2192}m:EndPrgm")?;
	run("p()")?;
	t.go_to(PANE.page_id());
	all(["8", "2", "80"], 7.0, 2)?;
	t.go_to(at(2, 0).page_id());
	let stored = || t.doc.borrow().problem(0).ok()?.variable("a").map(|v| v.value);
	c.wait("the script stores", || stored().as_deref() == Some("9"))
		.map_err(|e| format!("{e}: a is {:?}", stored()))?;
	t.go_to(PANE.page_id());
	all(["10", "2", "100"], 9.0, 2)?;
	close_unsaved(c)
}

/// A math box and a cell that read each other come to rest after a few rounds.
pub fn editor_lists_box_circle(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	let notes = PaneId { pane: 1, ..PANE };
	let lists = |edit| Edit::Lists { pane: PANE, edit };
	let number = |name: &str, value: &str| Edit::SetVariable {
		problem: 0,
		variable: Variable::new(name, VarKind::Number, value),
	};
	let cell = |row, formula: &str, data: &str| Cell {
		row,
		formula: formula.into(),
		data: data.into(),
	};
	for edit in [
		number("b", "2"),
		lists(ListsEdit::SetCell {
			column: 0,
			cell: cell(1, "=b", "2"),
		}),
		lists(ListsEdit::SetColumnName {
			column: 0,
			name: Some("c".into()),
		}),
		Edit::InsertApp {
			pane: notes,
			app: NewApp::Notes,
		},
		Edit::Notes {
			pane: notes,
			edit: NotesEdit::SetParagraph {
				index: 0,
				paragraph: ran("b:=sum(c)+1")?,
			},
		},
	] {
		doc.apply(edit).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "circle.tns", &bytes, |t| !t.notes_views().is_empty())?;
	let t = tab(c)?;
	let reader = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns[0]
			.cell(1)
			.and_then(|c| c.data.parse().ok())
			.unwrap_or(f64::NAN),
		_ => f64::NAN,
	};
	// The second value finds the sheets as ready to follow as the first one did.
	for (row, text) in [(2, "5"), (3, "1")] {
		let start = reader();
		t.set_active(0);
		let v = t.lists_view().ok_or("lists")?;
		v.select(Selection::at(Pos::new(0, row)));
		super::undo::typed(&v, text);
		let (mut last, mut since) = (start, std::time::Instant::now());
		c.wait("the circle rests", || {
			if reader() != last {
				(last, since) = (reader(), std::time::Instant::now());
			}
			last != start && since.elapsed().as_secs() >= 2
		})
		.map_err(|e| format!("{e}: row {row}, A1 went from {start} to {last}"))?;
		// A round adds the typed values and 1.
		if last - start > 100.0 {
			return Err(format!("A1 went from {start} to {last}"));
		}
	}
	close_unsaved(c)
}
