//! Graphs pages: new pages in TI's form, functions defined, shown, hidden and windowed as TI writes them.
//!
//! With `NSPIRE_TI_SAMPLES=DIR` the documents are also written there, to open in TI's software.

use nspire_doc::apps::{
	COLOURS, CURVE_RANGE, FunctionTable, Graphs, GraphsEdit, Interest, ListsEdit, MAX_TABLE_COLUMNS, Measure,
	MeasureKind, PointOfInterest, ScatterPlot, TraceStep, Window, function_table,
};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{App, Document, Edit, Layout, NewApp, PageId, PaneId};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn graphs(doc: &Document) -> Graphs {
	match doc.pane(PANE).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g,
		other => panic!("not a Graphs page: {other:?}"),
	}
}

fn define(doc: &mut Document, name: &str, expr: &str) {
	let expr = nspire_math::parse(expr).expect("parses");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetFunction {
			name: name.into(),
			expr,
		},
	})
	.expect("defined");
}

fn keep(doc: &Document, name: &str) {
	if let Some(dir) = std::env::var_os("NSPIRE_TI_SAMPLES") {
		let path = std::path::Path::new(&dir).join(format!("{name}.tns"));
		std::fs::write(&path, doc.save().expect("saves")).expect("sample written");
	}
}

#[test]
fn a_new_page_has_the_grid_of_the_document() {
	let mut doc = Document::new(NewApp::Calculator);
	doc.apply(Edit::SetSetting {
		name: "gg_grid".into(),
		value: "1".into(),
	})
	.expect("set");
	let at = PageId { problem: 0, page: 0 };
	let app = Some(NewApp::Graphs);
	doc.apply(Edit::AddPage { at, app }).expect("page added");
	assert_eq!(graphs(&doc).grid, 1);
}

#[test]
fn a_changed_function_changes_on_every_page() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "x^2");
	let at = PageId { problem: 0, page: 1 };
	let app = Some(NewApp::Graphs);
	doc.apply(Edit::AddPage { at, app }).expect("page added");
	let second = PaneId { page: 1, ..PANE };
	let expr = nspire_math::parse("x+1").expect("parses");
	let edit = GraphsEdit::SetFunction {
		name: "F1".into(),
		expr,
	};
	doc.apply(Edit::Graphs { pane: second, edit }).expect("defined");
	let first = |doc: &Document| graphs(doc).functions[0].expr.clone();
	assert_eq!(first(&doc), "x+1");
	let mut f1 = nspire_doc::sym::Variable::new("f1", nspire_doc::sym::VarKind::Function, "sin(x)+2");
	let store = |doc: &mut Document, variable| doc.apply(Edit::SetVariable { problem: 0, variable });
	store(&mut doc, f1.clone()).expect("stored");
	assert_eq!(first(&doc), "x+1", "a function of nothing has no graph");
	f1.params = Some("x".into());
	store(&mut doc, f1).expect("stored");
	assert_eq!(first(&doc), "sin(x)+2");
	doc.undo().expect("undone");
	assert_eq!(first(&doc), "x+1");
}

/// The problem XML as saved and reopened.
fn problem_xml(doc: &Document) -> String {
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	back.problem(0).expect("problem").element().to_xml()
}

#[test]
fn new_page_is_tis_empty_graphs_page() {
	let doc = Document::new(NewApp::Graphs);
	let g = graphs(&doc);
	assert_eq!(g.window, Some(Window::STANDARD));
	assert!(g.functions.is_empty());
	assert_eq!(g.mode.as_deref(), Some("1"));
	let xml = problem_xml(&doc);
	assert!(xml.contains("<gg:gcid>-1</gg:gcid>"), "no function colour taken yet");
	let guid = xml
		.split("<gg:guid>")
		.nth(1)
		.and_then(|s| s.split('<').next())
		.unwrap_or_default();
	assert!(
		guid.len() == 32 && guid.bytes().all(|b| b.is_ascii_hexdigit()),
		"guid {guid:?}"
	);
}

/// TI's software draws `x^2|x>0` without its condition and keeps `piecewise(x^2,x>0)`.
#[test]
fn a_domain_is_stored_as_a_piece() {
	let mut doc = Document::new(NewApp::Graphs);
	for (name, typed, stored, linear) in [
		("f1", "x^2|x>0", "piecewise(x^(2),x>0)", "piecewise(x^2,x>0)"),
		("f2", "x^(2|x>0)", "x^(piecewise(2,x>0))", "x^(piecewise(2,x>0))"),
		("f3", "a*x|a=2", "a*x|a=2", "a*x|a=2"),
	] {
		define(&mut doc, name, typed);
		let g = graphs(&doc);
		let f = g.functions.iter().find(|f| f.name == name).expect("graphed");
		assert_eq!(f.expr, stored);
		let problem = doc.problem(0).expect("problem");
		assert_eq!(problem.variable(name).expect("variable").value, linear);
	}
}

#[test]
fn functions_take_tis_colours_and_stored_forms() {
	let mut doc = Document::new(NewApp::Graphs);
	let list = [
		("f1", "x^2", "x^(2)", "x^2"),
		("f2", "sin(x)", "sin(x)", "sin(x)"),
		("f3", "1/(x-2)", "((1)/(x-2))", "1/(x-2)"),
		("f4", "x^3-2*x", "x^(3)-2*x", "x^3-2*x"),
		("f5", "√(x)", "√(x)", "√(x)"),
		("f6", "ln(x)", "ln(x)", "ln(x)"),
		("f7", "abs(x)-3", "abs(x)-3", "abs(x)-3"),
		("f8", "tan(x)", "tan(x)", "tan(x)"),
	];
	for (name, typed, _, _) in list {
		define(&mut doc, name, typed);
	}
	let g = graphs(&doc);
	assert_eq!(g.functions.len(), list.len());
	let problem = doc.problem(0).expect("problem");
	let xml = problem.element().to_xml();
	for (i, ((name, _, stored, linear), f)) in list.iter().zip(&g.functions).enumerate() {
		assert_eq!((f.name.as_str(), f.expr.as_str()), (*name, *stored));
		// Seven colours, then round again (observed in TI 6.3 with twelve functions).
		assert_eq!(f.colour, COLOURS[i % 7].1, "{name}");
		assert!(f.visible);
		let v = problem.variable(name).expect("variable");
		assert_eq!((v.value.as_str(), v.params.as_deref()), (*linear, Some("x")));
		let entry = format!("<e t=\"6\" f=\"0\" c=\"{}\"><n>{name}</n><p>x</p>", COLOURS[i % 7].0);
		assert!(xml.contains(&entry), "{entry}");
		assert!(xml.contains(&format!("<gg:chrs>1 1 3 0 0 0 {name}(x)={linear}\n</gg:chrs>")));
	}
	assert!(
		xml.contains("<gg:gcid>0</gg:gcid>"),
		"the eighth function took colour 0 again"
	);
	assert!(xml.contains("<gg:dhs>*f1**f2**f3**f4**f5**f6**f7**f8*</gg:dhs>"));
	// TI anchored the labels of x², 1/(x-2) and tan(x) at t = 2, 4 and 5, half a unit below the curve.
	for (i, t) in [(0, 2.0), (2, 4.0), (7, 5.0)] {
		let at = g.functions[i].label;
		assert!(at == Some([t, 0.0, -0.5]), "{}: {at:?}", g.functions[i].name);
	}
	keep(&doc, "graphs-eight");
}

#[test]
fn redefine_hide_and_window() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "x^2-3");
	define(&mut doc, "f2", "x/2");
	let saved = doc.save().expect("saves");
	define(&mut doc, "f1", "x^3");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetVisible {
			name: "f2".into(),
			visible: false,
		},
	})
	.expect("hidden");
	let win = Window {
		xmin: -2.0 * std::f64::consts::PI,
		xmax: 2.0 * std::f64::consts::PI,
		ymin: -3.0,
		ymax: 10.0,
	};
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetWindow(win),
	})
	.expect("windowed");
	let g = graphs(&doc);
	assert_eq!(g.functions.len(), 2);
	assert_eq!(
		(g.functions[0].expr.as_str(), g.functions[0].colour),
		("x^(3)", COLOURS[0].1)
	);
	assert!(g.functions[0].visible && !g.functions[1].visible);
	let w = g.window.expect("window");
	assert!((w.xmax - win.xmax).abs() < 1e-12 && w.ymin == -3.0 && w.ymax == 10.0);
	let xml = problem_xml(&doc);
	assert!(xml.contains("<gg:umin>\u{2212}6.2831853071796</gg:umin>"));
	assert!(
		xml.contains("<gg:chrs>1 1 1 0 0 1 6.28\n</gg:chrs>"),
		"x end value as TI writes it"
	);
	assert!(xml.contains("<gg:chrs>1 1 1 0 0 1 \u{2212}3\n</gg:chrs>"));
	assert!(
		xml.contains("<gg:chrs>1 1 1 0 0 1 0.5\n</gg:chrs>"),
		"x tick step as TI shows it"
	);
	assert!(xml.contains("<gg:chrs>1 1 3 0 0 0 f1(x)=x^3\n</gg:chrs>"));
	assert_eq!(
		doc.problem(0).expect("problem").variable("f1").expect("f1").value,
		"x^3"
	);
	keep(&doc, "graphs-window-hidden");
	let bad = Window { xmin: 1.0, ..win };
	assert!(
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetWindow(Window { xmax: 1.0, ..bad }),
		})
		.is_err()
	);
	// The refused window is not a step.
	for _ in 0..3 {
		doc.undo();
	}
	assert_eq!(doc.save().expect("saves"), saved, "undo gives back the saved bytes");
}

/// The place a label hangs at: x, then the offset from the curve.
fn hung(doc: &Document) -> [f64; 3] {
	graphs(doc).functions[0].label.expect("a label")
}

#[test]
fn a_label_whose_curve_left_the_window_takes_a_new_place() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "x^2-3");
	assert_eq!(hung(&doc)[0], 3.0);
	define(&mut doc, "f1", "x^2+1");
	assert_eq!(hung(&doc), [2.0, 0.0, -0.5]);
	let apply = |doc: &mut Document, edit: GraphsEdit| doc.apply(Edit::Graphs { pane: PANE, edit }).expect("applies");
	apply(
		&mut doc,
		GraphsEdit::MoveLabel {
			name: "f1".into(),
			by: [1.0, 2.0],
		},
	);
	let moved = hung(&doc);
	define(&mut doc, "f1", "x^2+2");
	assert_eq!(hung(&doc), moved, "it stays while its curve is there");
	let window = |xmin, xmax, ymin, ymax| GraphsEdit::SetWindow(Window { xmin, xmax, ymin, ymax });
	apply(&mut doc, window(-10.0, 10.0, 0.0, 5.0));
	assert_eq!(hung(&doc), [1.0, 0.0, -0.5]);
	// Nowhere in the window: the label keeps its place.
	apply(&mut doc, window(-10.0, 10.0, -50.0, -40.0));
	assert_eq!(hung(&doc), [1.0, 0.0, -0.5]);
}

/// XScale and YScale as TI keeps them: `timu` and `tivu` of the axes, the typed text in the mark, its value in
/// `num`; Auto has no text.
#[test]
fn a_scale_of_its_own_stays_when_the_window_changes() {
	let mut doc = Document::new(NewApp::Graphs);
	let saved = doc.save().expect("saves");
	let apply = |doc: &mut Document, edit: GraphsEdit| doc.apply(Edit::Graphs { pane: PANE, edit });
	assert_eq!(*graphs(&doc).scales, [None, None]);
	let own = [Some(("2".to_owned(), 2.0)), None];
	apply(&mut doc, GraphsEdit::SetScales(own.clone())).expect("set");
	assert_eq!(*graphs(&doc).scales, own);
	let marks = |doc: &Document, x: &str, y: &str| {
		let xml = problem_xml(doc);
		for (axis, eh, num) in [(0, "2", x), (1, "", y)] {
			let mark =
				format!("<gg:axistic><gg:ty>{axis}</gg:ty><gg:eh>{eh}</gg:eh></gg:axistic><gg:num>{num}</gg:num>");
			assert!(xml.contains(&mark), "{mark}\n{xml}");
		}
	};
	marks(&doc, "2", "1");
	let axes = |doc: &Document, fields: &str| assert!(problem_xml(doc).contains(fields), "{fields}");
	axes(
		&doc,
		"<gg:timu>1</gg:timu><gg:timv>0</gg:timv><gg:tivu>2</gg:tivu><gg:tivv>−1</gg:tivv>",
	);
	let wide = Window {
		xmin: -50.0,
		xmax: 50.0,
		ymin: -40.0,
		ymax: 40.0,
	};
	apply(&mut doc, GraphsEdit::SetWindow(wide)).expect("windowed");
	marks(&doc, "2", "5");
	let half_pi = [None, Some(("pi/2".to_owned(), std::f64::consts::FRAC_PI_2))];
	apply(&mut doc, GraphsEdit::SetScales(half_pi)).expect("set");
	axes(
		&doc,
		"<gg:timu>0</gg:timu><gg:timv>1</gg:timv><gg:tivu>2</gg:tivu><gg:tivv>1.5707963267949</gg:tivv>",
	);
	let xml = problem_xml(&doc);
	assert!(xml.contains("<gg:eh>pi/2</gg:eh></gg:axistic><gg:num>1.5707963267949</gg:num>"));
	assert!(
		xml.contains("<gg:tge>π/2</gg:tge>") && xml.contains(" π/2\n</gg:chrs>"),
		"{xml}"
	);
	doc.undo();
	let bad = [None, Some(("0".to_owned(), 0.0))];
	assert!(apply(&mut doc, GraphsEdit::SetScales(bad)).is_err());
	apply(&mut doc, GraphsEdit::SetScales([None, None])).expect("Auto again");
	assert_eq!(*graphs(&doc).scales, [None, None]);
	axes(&doc, "<gg:timu>0</gg:timu><gg:timv>0</gg:timv>");
	for _ in 0..3 {
		doc.undo();
	}
	assert_eq!(doc.save().expect("saves"), saved);
}

#[test]
fn entry_line_shown_or_hidden_is_saved() {
	let mut doc = Document::new(NewApp::Graphs);
	assert!(graphs(&doc).entry_line, "a new page shows the entry line");
	let saved = doc.save().expect("saves");
	let set = |doc: &mut Document, shown| {
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetEntryLine(shown),
		})
		.expect("set");
	};
	set(&mut doc, false);
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert!(!graphs(&back).entry_line);
	assert!(problem_xml(&doc).contains("<gg:ToolGrapher><gg:vis>0</gg:vis>"));
	set(&mut doc, true);
	assert!(graphs(&doc).entry_line);
	doc.undo();
	doc.undo();
	assert_eq!(doc.save().expect("saves"), saved);
}

/// Trace Step as TI 6.3 wrote it (round 4, `d-step`, `d-dec`): Automatic `−1` and 0, a typed step and 1,
/// Zoom – Decimal's 0.1 and 2.
#[test]
fn trace_step_is_saved_as_ti_writes_it() {
	let mut doc = Document::new(NewApp::Graphs);
	assert_eq!(graphs(&doc).trace_step, TraceStep::Automatic);
	let saved = |doc: &Document, trst: &str, trmd: &str| {
		let xml = problem_xml(doc);
		assert!(
			xml.contains(&format!("<gg:trst>{trst}</gg:trst><gg:trmd>{trmd}</gg:trmd>")),
			"trst {trst}, trmd {trmd}"
		);
	};
	saved(&doc, "\u{2212}1", "0");
	let set = |doc: &mut Document, step| {
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetTraceStep(step),
		})
	};
	assert!(set(&mut doc, TraceStep::Fixed(0.0)).is_err(), "a step must be positive");
	for (step, trst, trmd) in [
		(TraceStep::Fixed(0.25), "0.25", "1"),
		(TraceStep::Decimal, "0.1", "2"),
		(TraceStep::Automatic, "\u{2212}1", "0"),
	] {
		set(&mut doc, step).expect("set");
		saved(&doc, trst, trmd);
		let back = Document::open(&doc.save().expect("saves")).expect("reopens");
		assert_eq!(graphs(&back).trace_step, step);
	}
	doc.undo().expect("undone");
	assert_eq!(graphs(&doc).trace_step, TraceStep::Decimal);
}

/// Actions ▸ Attributes as TI 6.3 wrote medium and dotted for `f1` (round 4, `d-attr`).
#[test]
fn attributes_are_saved_as_ti_writes_them() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "sin(x)");
	let set = |doc: &mut Document, weight, style| {
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetAttributes {
				name: "f1".into(),
				values: vec![("apth", weight), ("apst", style)],
				points: None,
			},
		})
	};
	assert!(set(&mut doc, 3, 0).is_err(), "three weights");
	set(&mut doc, 1, 1).expect("set");
	assert!(problem_xml(&doc).contains("<gg:apst>1</gg:apst><gg:apth>1</gg:apth>"));
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let f = &graphs(&back).functions[0];
	assert_eq!((f.weight, f.style), (1, 1));
	doc.undo().expect("undone");
	let f = &graphs(&doc).functions[0];
	assert_eq!((f.weight, f.style), (0, 0));
}

/// The other rows of Attributes, as TI wrote them for `f1`: the label with its style and values, and a discrete graph.
#[test]
fn a_label_keeps_its_style_and_follows_the_values() {
	let mut doc = Document::new(NewApp::Graphs);
	let set_a = |doc: &mut Document, value: &str| {
		let variable = Variable::new("a", VarKind::Number, value);
		doc.apply(Edit::SetVariable { problem: 0, variable })
			.expect("a variable");
	};
	set_a(&mut doc, "2");
	define(&mut doc, "f1", "a*x/4+3");
	let set = |doc: &mut Document, values, points| {
		let name = "f1".into();
		let edit = GraphsEdit::SetAttributes { name, values, points };
		doc.apply(Edit::Graphs { pane: PANE, edit })
	};
	let label = |doc: &Document, text: &str| {
		let xml = problem_xml(doc);
		assert!(
			xml.contains(&format!("<gg:chrs>1 1 3 0 0 0 {text}\n</gg:chrs>")),
			"{text}\n{xml}"
		);
	};
	set(&mut doc, vec![("alas", 4), ("alps", 1), ("adsc", 1)], Some((2.0, 12))).expect("set");
	label(&doc, "y=2*x/4+3");
	let xml = problem_xml(&doc);
	assert!(xml.contains("<gg:step>2</gg:step><gg:nmpt>12</gg:nmpt>"), "{xml}");
	let look = graphs(&doc).looks[0].1;
	assert_eq!((look.label, look.values, look.points, look.step), (4, true, 1, 2.0));
	set_a(&mut doc, "\u{2212}3");
	label(&doc, "y=(\u{2212}3)*x/4+3");
	define(&mut doc, "f1", "a*x");
	label(&doc, "y=(\u{2212}3)*x");
	set(&mut doc, vec![("alas", 2), ("alps", 0), ("adsc", 0)], None).expect("set back");
	label(&doc, "f1(x)=a*x");
	assert_eq!(graphs(&doc).looks, []);
	for (values, points) in [
		(vec![("alas", 5)], None),
		(vec![("adst", 1)], None),
		(Vec::new(), Some((0.0, 5))),
		(Vec::new(), Some((1.0, 0))),
	] {
		assert!(set(&mut doc, values, points).is_err());
	}
}

#[test]
fn entry_line_is_set_outside_the_undo_journal() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "x^2");
	doc.undo().expect("undone");
	assert!(doc.can_redo());
	assert!(doc.set_entry_line_unrecorded(PANE, false));
	assert!(!graphs(&doc).entry_line);
	assert!(!doc.can_undo() && doc.can_redo(), "no undo step, redo kept");
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert!(!graphs(&back).entry_line, "the save writes it");
	doc.redo().expect("redone");
	assert!(!graphs(&doc).entry_line);
	assert_eq!(graphs(&doc).functions.len(), 1);
}

/// Analyze Graph's points as TI 6.3 wrote them for the same bounds (tns-format, Graphs: `out-analyze`).
#[test]
fn analyze_points_are_saved_as_ti_writes_them() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "sin(x)");
	define(&mut doc, "f2", "0.5");
	let pi = std::f64::consts::PI;
	let points = [
		(
			Interest::Zero,
			vec!["f1"],
			[2.893_081_761_006_3, 3.584_905_660_377_4],
			[pi, -1.998_401_444_325_3e-13],
		),
		(
			Interest::Intersection,
			vec!["f1", "f2"],
			[0.943_396_226_415_1, 0.188_679_245_283],
			[pi / 6.0, 0.5],
		),
	];
	for (kind, graphs, bounds, at) in &points {
		let point = PointOfInterest {
			id: 0,
			kind: *kind,
			graphs: graphs.iter().map(|g| g.to_string()).collect(),
			bounds: *bounds,
			at: *at,
		};
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::AddPoint(point),
		})
		.expect("point added");
	}
	keep(&doc, "graphs-analyze");
	let xml = problem_xml(&doc);
	for part in [
		"<gg:point><gg:id>28</gg:id><gg:par>23 </gg:par><gg:pgrng><gg:min>2.8930817610063</gg:min>\
		 <gg:max>3.5849056603774</gg:max><gg:poi>1</gg:poi><gg:rgt>1</gg:rgt>",
		// srfx + (π + 10) / 20 · srfw on our new page (TI's srfx differs a little: 33.925).
		"<gg:x>54.9888123966871</gg:x>",
		"<gg:number><gg:id>29</gg:id><gg:par>28 1 </gg:par><gg:coord_p><gg:ty>0</gg:ty></gg:coord_p>\
		 <gg:num>3.1415926535898</gg:num>",
		"<gg:text><gg:id>31</gg:id><gg:par>29 30 1 </gg:par><gg:an_text_><gg:dx>0</gg:dx><gg:dy>\u{2212}0.3</gg:dy>\
		 <gg:t>0</gg:t><gg:px>3.1415926535898</gg:px><gg:py>\u{2212}0.1875000000002</gg:py></gg:an_text_>",
		"<gg:chrs>4 1 2 1 0 0 (\n1 2 1 0 0 1 3.142\n5 3 2 1 0 0 ,\n2 4 1 0 0 2 0\n3 5 2 1 0 0 )\n</gg:chrs>",
		"<gg:par>23 26 </gg:par><gg:pggrng><gg:min>0.188679245283</gg:min><gg:max>0.9433962264151</gg:max>\
		 <gg:poi>5</gg:poi>",
		"1 2 1 0 0 1 0.5236\n5 3 2 1 0 0 ,\n2 4 1 0 0 2 0.5\n",
	] {
		assert!(xml.contains(part), "missing {part}");
	}
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let read = graphs(&back).points;
	assert_eq!(read.len(), 2);
	assert_eq!(read[1].kind, Interest::Intersection);
	assert_eq!(read[1].graphs, ["f1", "f2"]);
	assert_eq!(read[1].bounds, [0.188_679_245_283, 0.943_396_226_415_1], "lower first");
	assert!((read[0].at[0] - pi).abs() < 1e-12 && read[0].at[1].abs() < 1e-12);
	// A point needs its graphs.
	let lonely = PointOfInterest {
		id: 0,
		kind: Interest::Intersection,
		graphs: vec!["f1".into()],
		bounds: [0.0, 1.0],
		at: [0.5, 0.5],
	};
	assert!(
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::AddPoint(lonely)
		})
		.is_err()
	);
}

/// dy/dx, Integral and Bounded Area as TI 6.3 wrote them for the same clicks (tns-format, Graphs: `out-analyze`).
#[test]
fn measures_are_saved_as_ti_writes_them() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "sin(x)");
	define(&mut doc, "f2", "0.5");
	let pi = std::f64::consts::PI;
	let on = |x: f64| [x, x.sin()];
	let measures = [
		(
			MeasureKind::Slope,
			vec!["f1"],
			vec![on(-1.026_384_911_366_2)],
			0.517_914_686_005_5,
		),
		(
			MeasureKind::Integral,
			vec!["f1"],
			vec![[-pi, 0.0], [-1.509_433_962_264_2, 0.0]],
			-1.061_323_863_421_2,
		),
		(
			MeasureKind::Area,
			vec!["f1", "f2"],
			vec![on(0.949_619_644_316_5), on(2.222_167_991_635)],
			0.551_996_057_162_9,
		),
	];
	for (kind, graphs, points, value) in &measures {
		let mid = (points[0][0] + points[points.len() - 1][0]) / 2.0;
		let m = Measure {
			id: 0,
			kind: *kind,
			graphs: graphs.iter().map(|g| g.to_string()).collect(),
			points: points.clone(),
			value: *value,
			at: on(mid),
		};
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::AddMeasure(m),
		})
		.expect("measure added");
	}
	keep(&doc, "graphs-measures");
	let xml = problem_xml(&doc);
	for part in [
		"<gg:point><gg:id>28</gg:id><gg:par>23 </gg:par><gg:pton_g><gg:t>\u{2212}1.0263849113662</gg:t><gg:rstv>0</gg:rstv>\
		 <gg:eqnm>1</gg:eqnm>",
		"<gg:number><gg:id>29</gg:id><gg:par>23 28 </gg:par><gg:dydx_g></gg:dydx_g><gg:num>0.5179146860055</gg:num>",
		"<gg:text><gg:id>30</gg:id><gg:par>29 </gg:par><gg:text_><gg:dx>0</gg:dx><gg:dy>0</gg:dy><gg:t>0</gg:t></gg:text_>\
		 <gg:chrs>1 1 1 0 0 1 0.5179\n</gg:chrs>",
		"<gg:point><gg:id>31</gg:id><gg:par>2 </gg:par><gg:pton_a><gg:type>1</gg:type><gg:t>\u{2212}3.1415926535898</gg:t>",
		"<gg:number><gg:id>33</gg:id><gg:par>23 31 32 </gg:par><gg:intg_g></gg:intg_g><gg:num>\u{2212}1.0613238634212</gg:num>",
		"<gg:t>0.5</gg:t></gg:text_><gg:chrs>1 1 1 0 0 1 \u{2212}1.061\n</gg:chrs>",
		"<gg:integral_hint><gg:id>35</gg:id><gg:par>23 31 32 33 </gg:par><gg:intg_hint></gg:intg_hint><gg:alco>65536</gg:alco>\
		 <gg:afco>12632512</gg:afco>",
		"<gg:point><gg:id>36</gg:id><gg:par>23 </gg:par><gg:pton_g><gg:t>0.9496196443165</gg:t>",
		"<gg:number><gg:id>38</gg:id><gg:par>23 26 36 37 </gg:par><gg:area_gg></gg:area_gg><gg:num>0.5519960571629</gg:num>",
		"<gg:area_hint><gg:id>40</gg:id><gg:par>23 26 36 37 38 </gg:par><gg:area_gg_hint></gg:area_gg_hint>",
	] {
		assert!(xml.contains(part), "missing {part}");
	}
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let read = graphs(&back).measures;
	assert_eq!(read.len(), 3);
	for (r, (kind, graphs, points, value)) in read.iter().zip(&measures) {
		assert_eq!(
			(r.kind, &r.graphs),
			(*kind, &graphs.iter().map(|g| g.to_string()).collect::<Vec<_>>())
		);
		assert!((r.value - value).abs() < 1e-12);
		assert_eq!(r.points.len(), points.len());
		for (a, b) in r.points.iter().zip(points) {
			assert!((a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-9, "{a:?} {b:?}");
		}
	}
	let wrong = Measure {
		id: 0,
		kind: MeasureKind::Area,
		graphs: vec!["f1".into()],
		points: vec![[0.0, 0.0], [1.0, 0.0]],
		value: 1.0,
		at: [0.0, 0.0],
	};
	assert!(
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::AddMeasure(wrong)
		})
		.is_err()
	);
	// Its function changed: the number and its text do too.
	let set = |id: u32, value: f64| Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetMeasured(vec![(id, value)]),
	};
	doc.apply(set(33, -4.0 / 3.0)).expect("the number of now");
	let xml = problem_xml(&doc);
	for part in [
		"<gg:intg_g></gg:intg_g><gg:num>\u{2212}1.3333333333333</gg:num>",
		"<gg:t>0.5</gg:t></gg:text_><gg:chrs>1 1 1 0 0 1 \u{2212}1.333\n</gg:chrs>",
	] {
		assert!(xml.contains(part), "missing {part}");
	}
	assert!(doc.apply(set(31, 1.0)).is_err(), "a point is no number");
	assert!(doc.apply(set(33, f64::NAN)).is_err());
}

/// Parametric and polar graphs as TI 6.3 wrote `x1(t)=cos(t)`, `y1(t)=sin(t)` and `r1(θ)=2*cos(3*θ)`
/// (facts/graphs.md, round 3).
#[test]
fn parametric_and_polar_are_saved_as_ti_writes_them() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "sin(x)");
	let parse = |s: &str| nspire_math::parse(s).expect("parses");
	for edit in [
		GraphsEdit::AddParametric {
			x: parse("cos(t)"),
			y: parse("sin(t)"),
			range: CURVE_RANGE,
			slot: None,
		},
		GraphsEdit::AddPolar {
			r: parse("2*cos(3*θ)"),
			range: CURVE_RANGE,
			slot: None,
		},
		GraphsEdit::AddParametric {
			x: parse("t"),
			y: parse("t^2"),
			range: CURVE_RANGE,
			slot: None,
		},
	] {
		doc.apply(Edit::Graphs { pane: PANE, edit }).expect("graph added");
	}
	keep(&doc, "graphs-curves");
	let xml = problem_xml(&doc);
	for part in [
		"<gg:expression><gg:id>25</gg:id><gg:r_expr></gg:r_expr><gg:expr>cos(t)</gg:expr><gg:prms>t</gg:prms><gg:xtpe>1</gg:xtpe>\
		 <gg:acol>65791</gg:acol><gg:relv>cos(t)</gg:relv><gg:lbl>x1</gg:lbl><gg:stat>8208</gg:stat>",
		"<gg:systexpression><gg:id>27</gg:id><gg:par>25 26 </gg:par><gg:r_systexpr></gg:r_systexpr><gg:lbl></gg:lbl>\
		 <gg:stat>16</gg:stat>",
		"<gg:graphp><gg:id>28</gg:id><gg:par>1 27 </gg:par><gg:graphp_e><gg:step>0.1308996938996</gg:step><gg:nmpt>47</gg:nmpt>\
		 <gg:tmin>0</gg:tmin><gg:tmax>6.2831853071796</gg:tmax></gg:graphp_e><gg:expu>cos(t)</gg:expu><gg:expv>sin(t)</gg:expv>\
		 <gg:preu>x1</gg:preu><gg:prev>y1</gg:prev><gg:pvar>t</gg:pvar><gg:alco>65791</gg:alco>",
		"<gg:lbl_gp><gg:t>0</gg:t><gg:dx>0</gg:dx><gg:dy>0</gg:dy></gg:lbl_gp><gg:chrs>1 1 3 0 0 0 system(x1(t)=cos(t),y1(t)=sin(t))\n",
		"<gg:expression><gg:id>30</gg:id><gg:r_expr></gg:r_expr><gg:expr>2*cos(3*θ)</gg:expr><gg:prms>θ</gg:prms>",
		"<gg:graphpol><gg:id>31</gg:id><gg:par>1 30 </gg:par><gg:graphpol_e><gg:step>0.1308996938996</gg:step>",
		"<gg:exp>2*cos(3*θ)</gg:exp><gg:pre>r1</gg:pre><gg:pvar>θ</gg:pvar><gg:alco>65791</gg:alco>",
		"<gg:adsp>0</gg:adsp><gg:apcs>0</gg:apcs><gg:alps>0</gg:alps>",
		"<gg:chrs>1 1 3 0 0 0 r1(θ)=2*cos(3*θ)\n",
		"<gg:expu>t</gg:expu><gg:expv>t^(2)</gg:expv><gg:preu>x2</gg:preu><gg:prev>y2</gg:prev>",
		"<gg:phs>*x1;y1**x2;y2*</gg:phs><gg:pohs>*r1*</gg:pohs>",
		"<e t=\"6\" f=\"0\" c=\"255\"><n>r1</n><p>θ</p><v>2*cos(3*θ)</v></e>",
		"<e t=\"6\" f=\"0\" c=\"255\"><n>x1</n><p>t</p><v>cos(t)</v></e>",
	] {
		assert!(xml.contains(part), "missing {part}");
	}
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let curves = graphs(&back).curves;
	let read: Vec<(Vec<String>, Vec<String>, String)> = curves
		.iter()
		.map(|c| (c.names.clone(), c.exprs.clone(), c.var.clone()))
		.collect();
	let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
	assert_eq!(
		read,
		[
			(s(&["x1", "y1"]), s(&["cos(t)", "sin(t)"]), "t".to_string()),
			(s(&["r1"]), s(&["2*cos(3*θ)"]), "θ".to_string()),
			(s(&["x2", "y2"]), s(&["t", "t^(2)"]), "t".to_string()),
		]
	);
	assert!((curves[0].range[1] - std::f64::consts::TAU).abs() < 1e-9 && curves[0].visible);
	assert!(
		curves.iter().all(|c| c.label == Some([0.0, 0.0, 0.0])),
		"labels at t = 0 and θ = 0"
	);
	// A function named x3 makes the next parametric graph x4, y4.
	let mut doc = back;
	define(&mut doc, "x3", "1");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::AddParametric {
			x: parse("t"),
			y: parse("1"),
			range: CURVE_RANGE,
			slot: None,
		},
	})
	.expect("graph added");
	assert_eq!(graphs(&doc).curves[3].names, ["x4", "y4"]);
	assert!(doc.undo().is_some());
	assert_eq!(graphs(&doc).curves.len(), 3);
	// The entry line's slot names the graph; a slot in use or out of 1…99 is refused.
	let add = |slot| Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::AddPolar {
			r: parse("1"),
			range: CURVE_RANGE,
			slot: Some(slot),
		},
	};
	doc.apply(add(7)).expect("polar graph in slot 7");
	assert_eq!(graphs(&doc).curves[3].names, ["r7"]);
	for slot in [1, 7, 0, 100] {
		assert!(doc.apply(add(slot)).is_err(), "slot {slot}");
	}
}

/// The entry line redefines a parametric or polar graph in place: bodies, range, label and variables; the colour
/// and the objects stay.
#[test]
fn parametric_and_polar_are_redefined_in_place() {
	let mut doc = Document::new(NewApp::Graphs);
	let parse = |s: &str| nspire_math::parse(s).expect("parses");
	for edit in [
		GraphsEdit::AddParametric {
			x: parse("cos(t)"),
			y: parse("sin(t)"),
			range: CURVE_RANGE,
			slot: None,
		},
		GraphsEdit::AddPolar {
			r: parse("2*cos(3*θ)"),
			range: CURVE_RANGE,
			slot: None,
		},
	] {
		doc.apply(Edit::Graphs { pane: PANE, edit }).expect("graph added");
	}
	let before = graphs(&doc).objects.len();
	let set = |name: &str, exprs: Vec<&str>, range: [f64; 3]| GraphsEdit::SetCurve {
		name: name.into(),
		exprs: exprs.into_iter().map(parse).collect(),
		range,
	};
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: set("x1", vec!["2*cos(t)", "sin(t)/2"], [-1.0, 3.0, 0.5]),
	})
	.expect("parametric redefined");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: set("r1", vec!["θ"], [0.0, 360.0, 7.5]),
	})
	.expect("polar redefined");
	let g = graphs(&doc);
	assert_eq!(g.objects.len(), before, "no object added");
	assert_eq!(g.curves[0].exprs, ["2*cos(t)", "((sin(t))/(2))"]);
	assert_eq!(g.curves[0].range, [-1.0, 3.0, 0.5]);
	assert_eq!(
		(g.curves[1].exprs[0].as_str(), g.curves[1].range),
		("θ", [0.0, 360.0, 7.5])
	);
	assert_eq!(g.curves[0].colour, COLOURS[0].1, "the colour stays");
	let xml = problem_xml(&doc);
	for part in [
		"<gg:graphp_e><gg:step>0.5</gg:step><gg:nmpt>7</gg:nmpt><gg:tmin>\u{2212}1</gg:tmin><gg:tmax>3</gg:tmax>",
		"<gg:graphpol_e><gg:step>7.5</gg:step><gg:nmpt>47</gg:nmpt><gg:tmin>0</gg:tmin><gg:tmax>360</gg:tmax>",
		"<gg:expression><gg:id>22</gg:id><gg:r_expr></gg:r_expr><gg:expr>2*cos(t)</gg:expr>",
		"<gg:relv>((sin(t))/(2))</gg:relv><gg:lbl>y1</gg:lbl>",
		"1 1 3 0 0 0 system(x1(t)=2*cos(t),y1(t)=sin(t)/2)\n",
		"1 1 3 0 0 0 r1(θ)=θ\n",
		"<e t=\"6\" f=\"0\" c=\"255\"><n>y1</n><p>t</p><v>sin(t)/2</v></e>",
	] {
		assert!(xml.contains(part), "missing {part}");
	}
	// A function name, a missing graph, a reversed range and a zero step are refused.
	for edit in [
		set("f1", vec!["t"], CURVE_RANGE),
		set("x2", vec!["t", "t"], CURVE_RANGE),
		set("x1", vec!["t", "t"], [3.0, 1.0, 0.1]),
		set("r1", vec!["θ"], [0.0, 1.0, 0.0]),
		set("x1", vec!["t"], CURVE_RANGE),
	] {
		assert!(doc.apply(Edit::Graphs { pane: PANE, edit }).is_err());
	}
	assert!(doc.undo().is_some());
	assert_eq!(graphs(&doc).curves[1].exprs, ["2*cos(3*θ)"]);
}

#[test]
fn page_is_added_next_to_other_applications() {
	let mut doc = Document::new(NewApp::Calculator);
	doc.apply(Edit::AddPage {
		at: nspire_doc::PageId { problem: 0, page: 1 },
		app: Some(NewApp::Graphs),
	})
	.expect("page added");
	let pane = PaneId {
		problem: 0,
		page: 1,
		pane: 0,
	};
	doc.apply(Edit::Graphs {
		pane,
		edit: GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: nspire_math::parse("2*x+1").expect("parses"),
		},
	})
	.expect("defined");
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert!(matches!(back.pane(pane).and_then(|p| p.app()), Ok(App::Graphs(g)) if g.functions.len() == 1));
	assert_eq!(
		back.problem(0).expect("problem").variable("f1").expect("f1").value,
		"2*x+1"
	);
}

const TABLE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 1,
};

/// Ctrl+T as the app runs it: the table pasted beside the graph and the page split in halves, one undo step.
fn split_table(doc: &mut Document) {
	let clip = doc.function_table_clip(PANE).expect("a table for the page");
	let page = PageId { problem: 0, page: 0 };
	let layout = Layout {
		code: 1,
		h1: 10_000,
		h2: 10_000,
		w1: 5_000,
		w2: 5_000,
	};
	doc.begin("Split-screen Table");
	doc.apply(Edit::PasteApp { pane: TABLE, app: clip })
		.expect("table pasted");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::LinkTable,
	})
	.expect("table linked");
	doc.apply(Edit::SetLayout { page, layout }).expect("page split");
	doc.commit();
}

fn table(doc: &Document) -> Option<FunctionTable> {
	function_table(doc.pane(TABLE).ok()?.element())
}

fn formulas(doc: &Document) -> Vec<String> {
	table(doc)
		.map(|t| {
			t.columns
				.iter()
				.map(|c| format!("{}({}):={} {}", c.name, c.var, c.body, c.colour))
				.collect()
		})
		.unwrap_or_default()
}

#[test]
fn split_screen_table_is_saved_as_ti_writes_it() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "sin(x)");
	let parse = |s: &str| nspire_math::parse(s).expect("parses");
	for edit in [
		GraphsEdit::AddParametric {
			x: parse("cos(t)"),
			y: parse("sin(t)"),
			range: CURVE_RANGE,
			slot: None,
		},
		GraphsEdit::AddPolar {
			r: parse("2*cos(3*θ)"),
			range: CURVE_RANGE,
			slot: None,
		},
	] {
		doc.apply(Edit::Graphs { pane: PANE, edit }).expect("graph added");
	}
	split_table(&mut doc);
	keep(&doc, "graphs-table");
	// TI's d-table page: one column per graph in construction order, blue as 254.
	assert_eq!(
		formulas(&doc),
		[
			"f1(x):=sin(x) 254",
			"x1(t):=cos(t) 254",
			"y1(t):=sin(t) 254",
			"r1(θ):=2*cos(3*θ) 254"
		]
	);
	let xml = problem_xml(&doc);
	assert!(
		xml.contains("<card clay=\"1\" h1=\"10000\" h2=\"10000\" w1=\"5000\" w2=\"5000\">"),
		"{xml}"
	);
	for part in [
		"<tb:showingLnS>0</tb:showingLnS>",
		"<tb:column type=\"function table dependant column\"><tb:columnWidthNative>70</tb:columnWidthNative>\
		 <tb:columnWidth>68</tb:columnWidth><tb:columnCharWidth>8.000000</tb:columnCharWidth><tb:columnFlags>0</tb:columnFlags>\
		 <tb:nvColumnWidth>0</tb:nvColumnWidth><tb:formula>f1(x):=sin(x)</tb:formula><tb:columnSpecifics>\
		 <tb:scrollDelta>0</tb:scrollDelta><tb:color>254</tb:color><tb:askCell>1</tb:askCell>",
		"<tb:nvColumnWidth>0</tb:nvColumnWidth></tb:column></tb:columns></tb:table></tb:functiontable></wdgt></card>",
	] {
		assert!(xml.contains(part), "{part} missing in {xml}");
	}
	let guids: Vec<&str> = xml
		.split("guid>")
		.skip(1)
		.step_by(2)
		.map(|s| s.split('<').next().unwrap_or(""))
		.collect();
	assert_eq!(guids.len(), 2, "{guids:?}");
	assert_ne!(guids[0], guids[1], "the table has a GUID of its own");
	// TI's pair that ties the table to the page, right after each widget's `value` (s8, K).
	let variant = |p: &str| {
		xml.split(&format!("<{p}:value>"))
			.nth(1)
			.and_then(|s| s.split_once(&format!("<{p}:variant>")))
			.filter(|(between, _)| between.split('<').count() == 2)
			.and_then(|(_, s)| s.split('<').next())
			.and_then(|v| v.parse::<u64>().ok())
	};
	assert!(variant("gg").is_some_and(|v| v > 1_700_000_000), "{xml}");
	assert_eq!(variant("gg"), variant("tb"));
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert_eq!(table(&back), table(&doc), "read back as written");
	// A new graph and a redefinition reach the table in the same undo step; the second, red, as 16711681.
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::AddParametric {
			x: parse("t"),
			y: parse("t^2"),
			range: CURVE_RANGE,
			slot: None,
		},
	})
	.expect("graph added");
	assert_eq!(formulas(&doc)[4..], ["x2(t):=t 16711681", "y2(t):=t^2 16711681"]);
	define(&mut doc, "f1", "x^2");
	assert_eq!(formulas(&doc)[0], "f1(x):=x^2 254");
	doc.undo().expect("undone");
	assert_eq!(formulas(&doc)[0], "f1(x):=sin(x) 254");
	doc.undo().expect("undone");
	doc.undo().expect("table removed");
	assert_eq!(table(&doc), None);
	assert_eq!(
		doc.problem(0).and_then(|p| p.page(0)).map(|p| p.layout().code).ok(),
		Some(0)
	);
	doc.redo().expect("redone");
	assert_eq!(formulas(&doc).len(), 4);
}

/// The page's own table follows its graphs: a new body, a graph that is gone, a new graph; a column deleted from it
/// stays away, and then new graphs do too, as in TI. Widths, typed x and shown values stay.
#[test]
fn split_screen_table_follows_the_graphs() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "x");
	define(&mut doc, "f2", "2*x");
	split_table(&mut doc);
	let mut t = table(&doc).expect("a table");
	assert!(t.linked);
	t.width = 44;
	t.typed = vec![(1, "1/2".into()), (3, "a".into())];
	t.set_auto([false, false]);
	t.columns[0].width = 100;
	t.columns[0].asked = vec![3];
	let set = |t: &FunctionTable| Edit::Lists {
		pane: TABLE,
		edit: ListsEdit::SetTable(Box::new(t.clone())),
	};
	doc.apply(set(&t)).expect("table set");
	assert_eq!(table(&doc).as_ref(), Some(&t));
	let xml = problem_xml(&doc);
	for part in [
		"<tb:defaultIndependantAutoModeValue>0</tb:defaultIndependantAutoModeValue>",
		"<tb:defaultDependantAutoModeValue>0</tb:defaultDependantAutoModeValue>",
		"<tb:cells><tb:cell><tb:rowId>1</tb:rowId><tb:formula>=1/2</tb:formula><tb:data>1/2</tb:data></tb:cell>",
		"<tb:columnWidthNative>46</tb:columnWidthNative><tb:columnWidth>44</tb:columnWidth>\
		 <tb:columnCharWidth>5.000000</tb:columnCharWidth>",
	] {
		assert!(xml.contains(part), "{part} missing in {xml}");
	}
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert_eq!(table(&back).as_ref(), Some(&t), "read back as written");
	define(&mut doc, "f1", "x^2");
	define(&mut doc, "f3", "3");
	assert_eq!(formulas(&doc), ["f1(x):=x^2 254", "f2(x):=2*x 16711681", "f3(x):=3 1"]);
	let now = table(&doc).expect("a table");
	assert_eq!(
		(now.width, now.columns[0].width, &now.columns[0].asked),
		(44, 100, &vec![3])
	);
	assert_eq!(now.typed, t.typed);
	let mut less = now.clone();
	less.columns.remove(1);
	doc.apply(set(&less)).expect("column deleted");
	define(&mut doc, "f1", "x^3");
	define(&mut doc, "f4", "4");
	assert_eq!(formulas(&doc), ["f1(x):=x^3 254", "f3(x):=3 1"]);
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::DeleteAll,
	})
	.expect("graphs deleted");
	assert!(formulas(&doc).is_empty());
	// Rows and widths out of range are refused.
	for bad in [
		FunctionTable { width: 0, ..t.clone() },
		FunctionTable {
			typed: vec![(2501, "1".into())],
			..t.clone()
		},
		FunctionTable {
			typed: vec![(1, " ".into())],
			..t.clone()
		},
	] {
		assert!(doc.apply(set(&bad)).is_err());
	}
}

/// Edit Table Settings writes the start and step as TI does (`13.` for a whole number) and refuses what TI refuses.
#[test]
fn table_settings_are_saved_as_ti_writes_them() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "f1", "x^2");
	split_table(&mut doc);
	let now = table(&doc).expect("a table");
	let settings = |start: f64, step: f64| Edit::Lists {
		pane: TABLE,
		edit: ListsEdit::SetTable(Box::new(FunctionTable {
			start,
			step,
			..now.clone()
		})),
	};
	doc.apply(settings(-13.0, 0.25)).expect("settings set");
	let xml = problem_xml(&doc);
	for part in [
		"<tb:defaultIndependantStartValue>\u{2212}13.</tb:defaultIndependantStartValue>",
		"<tb:defaultIndependantStepValue>0.25</tb:defaultIndependantStepValue>",
	] {
		assert!(xml.contains(part), "{part} missing in {xml}");
	}
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let t = table(&back).expect("a table");
	assert_eq!((t.start, t.step), (-13.0, 0.25));
	for (start, step, message) in [(f64::NAN, 1.0, "start value"), (0.0, f64::INFINITY, "step size")] {
		let e = doc.apply(settings(start, step)).expect_err("refused").to_string();
		assert!(
			e.contains(&format!("Only real number values are allowed for {message}.")),
			"{e}"
		);
	}
	doc.undo().expect("undone");
	assert_eq!(table(&doc).map(|t| (t.start, t.step)), Some((0.0, 1.0)));
}

#[test]
fn hostile_function_tables_are_read_safely() {
	let widget = |showing: &str, columns: &str| {
		format!(
			"<wdgt xmlns:tb=\"urn:tabulator\" type=\"tabulator\" ver=\"1.0\"><tb:showingLnS>{showing}</tb:showingLnS>\
			 <tb:functiontable xmlns:tb=\"urn:TI.FunctionTable\"><tb:defaultIndependantStartValue>\u{2212}2.5</tb:defaultIndependantStartValue>\
			 <tb:defaultIndependantStepValue>0</tb:defaultIndependantStepValue><tb:table><tb:columns>{columns}</tb:columns></tb:table>\
			 </tb:functiontable></wdgt>"
		)
	};
	let read = |showing: &str, columns: &str| {
		function_table(&nspire_doc::xml::parse(&widget(showing, columns)).expect("parses").root)
	};
	assert_eq!(read("1", ""), None, "a spreadsheet");
	assert_eq!(read("2", ""), None);
	let t = read(
		"0",
		"<tb:column><tb:formula>f1(x)=x</tb:formula></tb:column><tb:column><tb:formula>(:=</tb:formula></tb:column>\
		 <tb:column><tb:formula>=g(x):=x</tb:formula><tb:columnSpecifics><tb:color>-7</tb:color></tb:columnSpecifics></tb:column>",
	)
	.expect("a table");
	assert_eq!((t.start, t.step), (-2.5, 0.0), "TI stores a zero step too");
	assert_eq!(t.columns.len(), 1, "formulas without := or a name are skipped");
	assert_eq!(
		(t.columns[0].name.as_str(), t.columns[0].body.as_str()),
		("g", "x"),
		"TI's later `=` is read"
	);
	assert_eq!(t.columns[0].colour, 254);
	let many = "<tb:column><tb:formula>f1(x):=x</tb:formula></tb:column>".repeat(5000);
	assert_eq!(read("0", &many).expect("a table").columns.len(), MAX_TABLE_COLUMNS);
}

/// The text objects of the end values (`axisval`) and tick steps (`axistic`) with one field, from the saved XML.
fn axis_texts(xml: &str, field: &str) -> Vec<String> {
	[8, 10, 12, 14, 16, 18]
		.iter()
		.map(|id| {
			let at = xml.find(&format!("<gg:text><gg:id>{id}</gg:id>")).expect("axis text");
			let rest = &xml[at..];
			let rest = &rest[..rest.find("</gg:text>").expect("closed")];
			let open = format!("<gg:{field}>");
			let v = &rest[rest.find(&open).expect("field") + open.len()..];
			v[..v.find('<').expect("text")].to_owned()
		})
		.collect()
}

#[test]
fn axes_end_values_and_grid_are_saved_as_ti_writes_them() {
	let mut doc = Document::new(NewApp::Graphs);
	let g = graphs(&doc);
	assert!(g.axes && g.end_values && g.grid == 0);
	let view = |doc: &mut Document, edit: GraphsEdit| doc.apply(Edit::Graphs { pane: PANE, edit }).expect("applied");
	// Session I (s7): Hide Axes hides the axes, their end values and tick steps.
	view(&mut doc, GraphsEdit::SetAxes(false));
	let xml = problem_xml(&doc);
	assert!(!graphs(&doc).axes);
	assert!(
		xml.contains("<gg:aazm>4</gg:aazm><gg:apth>1</gg:apth><gg:asho>0</gg:asho>"),
		"{xml}"
	);
	assert_eq!(axis_texts(&xml, "asho"), ["0"; 6]);
	view(&mut doc, GraphsEdit::SetAxes(true));
	assert_eq!(axis_texts(&problem_xml(&doc), "asho"), ["1"; 6]);
	// Hide Axes End Values: aalh 1, the four end values' stat 16.
	view(&mut doc, GraphsEdit::SetEndValues(false));
	let xml = problem_xml(&doc);
	assert!(!graphs(&doc).end_values && xml.contains("<gg:aalh>1</gg:aalh>"));
	assert_eq!(axis_texts(&xml, "stat"), ["16", "16", "16", "16", "0", "0"]);
	for (style, agst, asho, stat) in [(1, "1", "1", "0"), (2, "2", "1", "0"), (0, "0", "0", "16")] {
		view(&mut doc, GraphsEdit::SetGrid(style));
		assert_eq!(graphs(&doc).grid, style);
		let want = format!(
			"<gg:agst>{agst}</gg:agst><gg:apth>0</gg:apth><gg:aptx>4</gg:aptx><gg:apst>0</gg:apst><gg:asho>{asho}</gg:asho>\
			 <gg:lbl></gg:lbl><gg:stat>{stat}</gg:stat>"
		);
		assert!(problem_xml(&doc).contains(&want), "{want}");
	}
	assert!(
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetGrid(3)
		})
		.is_err()
	);
	// Line Color of the selected grid; TI writes its black as 65536.
	assert_eq!(graphs(&doc).grid_colour, nspire_doc::apps::GRID_COLOUR);
	view(&mut doc, GraphsEdit::SetGridColour(0));
	assert!(problem_xml(&doc).contains("<gg:grid_as></gg:grid_as><gg:acol>65536</gg:acol>"));
	assert_eq!(graphs(&doc).grid_colour, 0);
}

#[test]
fn delete_all_keeps_a_new_pages_objects() {
	let mut doc = Document::new(NewApp::Graphs);
	let fresh = graphs(&doc).objects.len();
	define(&mut doc, "f1", "sin(x)");
	define(&mut doc, "f2", "0.5");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::AddPolar {
			r: nspire_math::parse("2").expect("parses"),
			range: CURVE_RANGE,
			slot: None,
		},
	})
	.expect("polar");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetGrid(2),
	})
	.expect("grid");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetEndValues(false),
	})
	.expect("ends");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::DeleteAll,
	})
	.expect("deleted");
	let g = graphs(&doc);
	assert_eq!(g.objects.len(), fresh, "{:?}", g.objects);
	assert!(g.functions.is_empty() && g.curves.is_empty());
	assert_eq!(
		(g.grid, g.end_values),
		(2, true),
		"TI keeps the grid and shows the end values again"
	);
	assert!(problem_xml(&doc).contains("<sym></sym>") || !problem_xml(&doc).contains("<n>f1</n>"));
	doc.undo().expect("undone");
	assert_eq!(graphs(&doc).functions.len(), 2);
}

fn store_list(doc: &mut Document, name: &str, value: &str) {
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: nspire_doc::sym::Variable::new(name, nspire_doc::sym::VarKind::List, value),
	})
	.expect("list stored");
}

fn scatter(doc: &mut Document, name: &str, x: &str, y: &str) -> Result<(), nspire_doc::Error> {
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetScatter {
			name: name.into(),
			x: x.into(),
			y: y.into(),
		},
	})
	.map(|_| ())
}

#[test]
fn scatter_plots_are_saved_as_ti_writes_them() {
	let mut doc = Document::new(NewApp::Graphs);
	store_list(&mut doc, "xs", "{1,2,3}");
	store_list(&mut doc, "ys", "{4,5,6}");
	scatter(&mut doc, "s1", "xs", "ys").expect("plotted");
	let g = graphs(&doc);
	assert_eq!(
		g.scatters,
		[ScatterPlot {
			name: "s1".into(),
			x: "xs".into(),
			y: "ys".into(),
			colour: COLOURS[0].1,
			visible: true,
			id: Some(25),
			label: Some(2),
		}]
	);
	let xml = problem_xml(&doc);
	// TI 6.3, Getting Started page 3: the lists' expressions, the system `s1`, the plot over it and the axes; the
	// label shown at the third dot and the entry line's history as TI's own entry writes them (s8, J).
	for part in [
		"<gg:expression><gg:id>22</gg:id><gg:r_expr></gg:r_expr><gg:expr>xs</gg:expr><gg:prms></gg:prms><gg:xtpe>0</gg:xtpe>\
		 <gg:acol>65536</gg:acol><gg:relv>xs</gg:relv><gg:lbl>xs</gg:lbl><gg:stat>73744</gg:stat>",
		"<gg:systexpression><gg:id>24</gg:id><gg:par>22 23 </gg:par><gg:r_systexpr></gg:r_systexpr><gg:lbl>s1</gg:lbl>\
		 <gg:stat>16</gg:stat>",
		"<gg:scatter_plot><gg:id>25</gg:id><gg:par>24 1 </gg:par><gg:scat_s><gg:z>0</gg:z></gg:scat_s>\
		 <gg:acol>65791</gg:acol><gg:asho>1</gg:asho><gg:adst>0</gg:adst><gg:ansy>0</gg:ansy><gg:adcn>0</gg:adcn>\
		 <gg:apac>-1 -1 -1 -1 -1 -1 -1 -1 -1 -1 -1 -1 -1 -1 -1 -1 </gg:apac><gg:lbl></gg:lbl><gg:stat>0</gg:stat>",
		"<gg:label><gg:id>26</gg:id><gg:par>25 </gg:par><gg:lbl_sp><gg:t>2</gg:t><gg:dx>0</gg:dx><gg:dy>0</gg:dy>\
		 <gg:pset>0</gg:pset></gg:lbl_sp><gg:chrs>1 1 3 0 0 0 (xs,ys)\n</gg:chrs>",
		"<gg:atco>65791</gg:atco><gg:afon>0</gg:afon><gg:asho>1</gg:asho>",
		"<gg:ToolScatterPlotGrapher><gg:vis>0</gg:vis><gg:shs>*s1*</gg:shs></gg:ToolScatterPlotGrapher>",
	] {
		let part: String = part.split('\t').collect();
		assert!(xml.contains(&part), "{part}\n{xml}");
	}
	assert!(!xml.contains("<n>s1</n>"), "TI keeps no variable for a scatter plot");
	keep(&doc, "zzgr-scatter");
	// For TI: the plot beside f1 and a split-screen table.
	let mut sample = doc.clone();
	define(&mut sample, "f1", "sin(x)");
	keep(&sample, "zzgr-k");
	split_table(&mut sample);
	keep(&sample, "zzgr-j");
	// New lists for s1 keep its objects; a second plot takes the next colour.
	scatter(&mut doc, "s1", "ys", "xs").expect("redefined");
	scatter(&mut doc, "s2", "xs", "xs").expect("second plot");
	let g = graphs(&doc);
	assert_eq!(
		g.scatters
			.iter()
			.map(|s| (s.name.as_str(), s.x.as_str(), s.y.as_str(), s.colour, s.id))
			.collect::<Vec<_>>(),
		[
			("s1", "ys", "xs", COLOURS[0].1, Some(25)),
			("s2", "xs", "xs", COLOURS[1].1, Some(30))
		]
	);
	let xml = problem_xml(&doc);
	assert!(xml.contains("(ys,xs)"), "the label follows");
	assert!(xml.contains("<gg:shs>*s1**s2*</gg:shs>"), "{xml}");
	assert!(scatter(&mut doc, "s3", "xs", "1+x").is_err(), "a list is named");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetVisible {
			name: "s2".into(),
			visible: false,
		},
	})
	.expect("hidden");
	assert!(!graphs(&doc).scatters[1].visible);
	// Delete all removes the plots and leaves the lists.
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::DeleteAll,
	})
	.expect("deleted");
	assert!(graphs(&doc).scatters.is_empty());
	let xml = problem_xml(&doc);
	assert!(xml.contains("<n>xs</n>") && xml.contains("<n>ys</n>"), "{xml}");
}

fn relation(doc: &mut Document, name: Option<&str>, text: &str) -> Result<(), nspire_doc::Error> {
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetRelation {
			name: name.map(Into::into),
			relation: nspire_math::parse(text).expect("parses"),
		},
	})
	.map(|_| ())
}

#[test]
fn relations_are_saved_as_ti_writes_them() {
	let mut doc = Document::new(NewApp::Graphs);
	relation(&mut doc, None, "x^2+y^2=9").expect("a circle");
	relation(&mut doc, None, "y>x^2").expect("an inequality");
	let shown = |doc: &Document| {
		graphs(doc)
			.relations
			.iter()
			.map(|r| (r.name.clone(), r.expr.clone(), r.colour, r.visible))
			.collect::<Vec<_>>()
	};
	assert_eq!(
		shown(&doc),
		[
			("rel1".into(), "x^2+y^2=9".into(), COLOURS[0].1, true),
			("rel2".into(), "y>x^2".into(), COLOURS[1].1, true),
		],
		"TI's colours in turn (s8, K)"
	);
	let xml = problem_xml(&doc);
	for part in [
		"<n>rel1</n><p>x,y</p><v>x^2+y^2=9</v>",
		"<gg:expr>x^2+y^2=9</gg:expr><gg:prms>x,y</gg:prms><gg:xtpe>4</gg:xtpe><gg:acol>65791</gg:acol>\
		 <gg:relv>x^(2)+y^(2)=9</gg:relv><gg:lbl>rel1</gg:lbl><gg:stat>8208</gg:stat>",
		"<gg:rllb>rel1</gg:rllb><gg:rlst>x^(2)+y^(2)=9</gg:rlst><gg:rlfl>1</gg:rlfl><gg:arls>255</gg:arls>",
		"<gg:alco>65791</gg:alco><gg:afco>268435199</gg:afco>",
		"<gg:rllb>rel2</gg:rllb><gg:rlst>y&gt;x^(2)</gg:rlst><gg:rlfl>7</gg:rlfl>",
		"<gg:alco>16646144</gg:alco><gg:afco>16646144</gg:afco>",
		"<gg:chrs>1 1 3 0 0 0 y&gt;x^2\n</gg:chrs>",
	] {
		assert!(xml.contains(part), "{part} in {xml}");
	}
	keep(&doc, "zzgr-l");
	relation(&mut doc, Some("REL1"), "x^2+y^2=4").expect("redefined");
	assert_eq!(shown(&doc)[0].1, "x^2+y^2=4");
	let xml = problem_xml(&doc);
	assert!(xml.contains("<gg:rlst>x^(2)+y^(2)=4</gg:rlst>") && xml.contains("0 0 0 x^2+y^2=4\n</gg:chrs>"));
	for bad in ["x+1", "x^2+z=1", "{1,2}=y"] {
		assert!(relation(&mut doc, None, bad).is_err(), "{bad}");
	}
	doc.undo();
	assert_eq!(shown(&doc)[0].1, "x^2+y^2=9", "undo");
	// A new one takes the name the entry line shows when it is free.
	relation(&mut doc, Some("rel9"), "y=x").expect("rel9");
	assert_eq!(shown(&doc)[2].0, "rel9");
	define(&mut doc, "f1", "x");
	assert!(relation(&mut doc, Some("f1"), "y=x").is_err(), "a taken name");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::DeleteAll,
	})
	.expect("deleted");
	assert!(
		!problem_xml(&doc).contains("<n>rel1</n>"),
		"Delete all drops the relations' variables"
	);
	relation(&mut doc, None, "y=x").expect("again");
	assert_eq!(shown(&doc)[0].0, "rel1");
	let is = |text: &str, variables: &[nspire_doc::sym::Variable]| {
		nspire_doc::apps::is_relation(&nspire_math::parse(text).expect("parses"), variables)
	};
	assert!(is("x*y≤1", &[]));
	assert!(!is("y≤a*f1(x)", &[]));
	// Names the problem defines may stand in a relation.
	define(&mut doc, "f1", "x^2");
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: nspire_doc::sym::Variable::new("a", nspire_doc::sym::VarKind::Number, "2"),
	})
	.expect("stored");
	assert!(is("y≤a*f1(x)", &doc.problem(0).expect("a problem").variables()));
	relation(&mut doc, None, "y≤a*f1(x)").expect("drawn");
	assert!(relation(&mut doc, None, "y≤b*x").is_err());
}
