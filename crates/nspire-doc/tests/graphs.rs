//! Graphs pages: new pages in TI's form, functions defined, shown, hidden and windowed as TI writes them.
//!
//! With `NSPIRE_TI_SAMPLES=DIR` the documents are also written there, to open in TI's software.

use nspire_doc::apps::{COLOURS, Graphs, GraphsEdit, Interest, PointOfInterest, Window};
use nspire_doc::{App, Document, Edit, NewApp, PaneId};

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
