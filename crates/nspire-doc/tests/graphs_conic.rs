//! Analyze Conics as TI saves it.

use nspire_doc::apps::{ConicMark, ConicPart, GraphsEdit, Measure, MeasureKind, palette_colour};
use nspire_doc::{App, Document, Edit, NewApp, PaneId};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// The parts are what TI 6.3 saved for Foci on `x^2/4-3`: the focus with its coordinates, then an empty second one.
#[test]
fn a_focus_is_saved_with_its_coordinates_as_ti_writes_it() {
	let mut doc = Document::new(NewApp::Graphs);
	let mut apply = |edit: GraphsEdit| doc.apply(Edit::Graphs { pane: PANE, edit }).map(|_| ());
	apply(GraphsEdit::SetFunction {
		name: "f1".into(),
		expr: nspire_math::parse("x^2/4-3").expect("parses"),
	})
	.expect("defined");
	let mark = |points: Vec<[f64; 2]>| {
		GraphsEdit::AddConic(ConicMark {
			id: 0,
			graph: "f1".into(),
			part: ConicPart::Foci,
			points,
			equations: Vec::new(),
			value: None,
		})
	};
	assert!(apply(mark(Vec::new())).is_err());
	apply(mark(vec![[0.0, -2.0]])).expect("added");
	let back = Document::open(&doc.save().expect("saved")).expect("opened");
	let g = match back.pane(PANE).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g,
		other => panic!("not a Graphs page: {other:?}"),
	};
	assert_eq!(g.conics.len(), 1);
	assert_eq!((g.conics[0].graph.as_str(), g.conics[0].part), ("f1", ConicPart::Foci));
	let xml = back.problem(0).expect("a problem").element().to_xml();
	assert_eq!(xml.matches("<gg:obj_seq>").count(), 2);
	assert_eq!(xml.matches("<gg:coord_p>").count(), 4);
	assert_eq!(xml.matches("<gg:xx>").count(), 1, "the unused point has no place");
	for part in [
		"<gg:aloc>0</gg:aloc><gg:xx>0</gg:xx><gg:xy>\u{2212}2</gg:xy><gg:qy>0</gg:qy><gg:qr>0</gg:qr><gg:lbl></gg:lbl>",
		"<gg:conic_foci></gg:conic_foci>",
		"<gg:chrs>4 1 2 1 0 0 (\n1 2 1 0 0 1 0\n5 3 2 1 0 0 ,\n2 4 1 0 0 2 \u{2212}2\n3 5 2 1 0 0 )\n</gg:chrs>",
		"<gg:chrs>4 1 2 1 0 0 (\n1 2 1 0 0 1 \n5 3 2 1 0 0 ,\n2 4 1 0 0 2 \n3 5 2 1 0 0 )\n</gg:chrs>",
		"<gg:text_><gg:dx>0</gg:dx><gg:dy>\u{2212}0.3</gg:dy><gg:t>0</gg:t></gg:text_>",
	] {
		assert!(xml.contains(part), "{part}\n{xml}");
	}
}

/// A parabola has one axis and one latus rectum; TI keeps an empty second one of each.
#[test]
fn a_parabola_keeps_an_empty_second_part() {
	let mut doc = Document::new(NewApp::Graphs);
	let mut apply = |edit: GraphsEdit| doc.apply(Edit::Graphs { pane: PANE, edit }).map(|_| ());
	apply(GraphsEdit::SetFunction {
		name: "f1".into(),
		expr: nspire_math::parse("(x-1)^2/4-3").expect("parses"),
	})
	.expect("defined");
	apply(GraphsEdit::SetColour {
		name: "f1".into(),
		rgb: palette_colour("Red").expect("a colour"),
	})
	.expect("coloured");
	let mark = |part: ConicPart, points: Vec<[f64; 2]>, text: &str, at: [f64; 2]| ConicMark {
		id: 0,
		graph: "f1".into(),
		part,
		points,
		equations: vec![(text.into(), at)],
		value: None,
	};
	let marks = [
		mark(ConicPart::Axes, Vec::new(), "x=1", [1.0, 5.0]),
		mark(
			ConicPart::LatusRectum,
			vec![[3.0, -2.0], [-1.0, -2.0]],
			"4 u",
			[1.0, -2.0],
		),
	];
	for m in marks {
		apply(GraphsEdit::AddConic(m)).expect("added");
	}
	let back = Document::open(&doc.save().expect("saved")).expect("opened");
	let Ok(App::Graphs(g)) = back.pane(PANE).and_then(|p| p.app()) else {
		panic!("not a Graphs page");
	};
	let texts = |i: usize| g.conics[i].equations.iter().map(|e| e.0.as_str()).collect::<Vec<_>>();
	assert_eq!((texts(0), texts(1)), (vec!["x=1"], vec!["4 u"]));
	let xml = back.problem(0).expect("a problem").element().to_xml();
	for (part, count) in [
		("<gg:obj_seq>", 4),
		("<gg:vx_subl>", 4),
		("<gg:lengths_x>", 2),
		("<gg:num>4</gg:num>", 1),
		("<gg:tge>4</gg:tge>", 1),
		("<gg:chrs>1 1 1 0 0 1 4 u\n</gg:chrs>", 1),
		("<gg:chrs>1 1 1 0 0 1 \n</gg:chrs>", 1),
		("<gg:chrs>1 1 2 1 0 0 \n</gg:chrs>", 1),
		// Lines and the ends of segments have the graph's red lightened, the axis's equation has it as it is.
		("<gg:alco>16659251</gg:alco>", 2),
		("<gg:acol>16659251</gg:acol>", 4),
		("<gg:atco>16646144</gg:atco>", 2),
	] {
		assert_eq!(xml.matches(part).count(), count, "{part}\n{xml}");
	}
}

/// Delete takes a result with its texts and the points only it uses, and a graph with all that is built on it.
#[test]
fn a_result_and_a_graph_come_off_the_page_alone() {
	let mut doc = Document::new(NewApp::Graphs);
	let ids = |doc: &Document| {
		let Ok(App::Graphs(g)) = doc.pane(PANE).and_then(|p| p.app()) else {
			panic!("not a Graphs page");
		};
		let conics = g.conics.iter().map(|c| c.id).collect::<Vec<_>>();
		(
			g.functions.len(),
			g.measures.iter().map(|m| m.id).collect::<Vec<_>>(),
			conics,
		)
	};
	let text = |doc: &Document| doc.problem(0).expect("a problem").element().to_xml();
	let apply = |doc: &mut Document, edit: GraphsEdit| doc.apply(Edit::Graphs { pane: PANE, edit }).map(|_| ());
	let empty = text(&doc);
	for (name, body) in [("f1", "x^2/4-3"), ("f2", "x")] {
		let expr = nspire_math::parse(body).expect("parses");
		apply(
			&mut doc,
			GraphsEdit::SetFunction {
				name: name.into(),
				expr,
			},
		)
		.expect("defined");
	}
	let functions = text(&doc);
	let integral = Measure {
		id: 0,
		kind: MeasureKind::Integral,
		graphs: vec!["f1".into()],
		points: vec![[-1.0, 0.0], [1.0, 0.0]],
		value: -5.8333,
		at: [0.0, -3.0],
	};
	let foci = ConicMark {
		id: 0,
		graph: "f1".into(),
		part: ConicPart::Foci,
		points: vec![[0.0, -2.0]],
		equations: Vec::new(),
		value: None,
	};
	apply(&mut doc, GraphsEdit::AddMeasure(integral)).expect("measured");
	let measured = text(&doc);
	apply(&mut doc, GraphsEdit::AddConic(foci)).expect("added");
	let (_, measures, conics) = ids(&doc);
	assert!(
		apply(&mut doc, GraphsEdit::RemoveResult(1)).is_err(),
		"the axes are no result"
	);
	apply(&mut doc, GraphsEdit::RemoveResult(conics[0])).expect("removed");
	assert_eq!(text(&doc), measured);
	apply(&mut doc, GraphsEdit::RemoveResult(measures[0])).expect("removed");
	assert_eq!(text(&doc), functions);
	doc.undo().expect("undone");
	apply(&mut doc, GraphsEdit::Remove("f1".into())).expect("removed");
	assert_eq!(ids(&doc), (1, Vec::new(), Vec::new()));
	assert!(
		doc.problem(0)
			.expect("a problem")
			.variables()
			.iter()
			.all(|v| v.name != "f1")
	);
	apply(&mut doc, GraphsEdit::Remove("F2".into())).expect("removed");
	assert!(apply(&mut doc, GraphsEdit::Remove("f2".into())).is_err());
	let objects = |xml: &str| xml.matches("<gg:id>").count();
	assert_eq!(objects(&text(&doc)), objects(&empty));
}

/// Line Color colours the graph with its label, expression and variable; a new body keeps the colour.
#[test]
fn a_graph_takes_a_line_colour() {
	let mut doc = Document::new(NewApp::Graphs);
	let apply = |doc: &mut Document, edit: GraphsEdit| doc.apply(Edit::Graphs { pane: PANE, edit }).map(|_| ());
	let define = |doc: &mut Document, name: &str, body: &str| {
		let expr = nspire_math::parse(body).expect("parses");
		apply(
			doc,
			GraphsEdit::SetFunction {
				name: name.into(),
				expr,
			},
		)
		.expect("defined");
	};
	let text = |doc: &Document| doc.problem(0).expect("a problem").element().to_xml();
	let colours = |doc: &Document| {
		let Ok(App::Graphs(g)) = doc.pane(PANE).and_then(|p| p.app()) else {
			panic!("not a Graphs page");
		};
		g.functions.iter().map(|f| f.colour).collect::<Vec<_>>()
	};
	define(&mut doc, "f1", "x^2");
	define(&mut doc, "f2", "x");
	let before = text(&doc);
	let dodger = palette_colour("Dodger Blue").expect("a colour");
	let set = |name: &str, rgb: u32| GraphsEdit::SetColour { name: name.into(), rgb };
	apply(&mut doc, set("F1", dodger)).expect("coloured");
	assert_eq!(colours(&doc), [dodger + 0x1_0000, 0xFE_0000]);
	let stored = (dodger + 0x1_0000).to_string();
	// The graph, its expression and its label; then the variable.
	assert_eq!(text(&doc).matches(&format!(">{stored}<")).count(), 3);
	assert_eq!(text(&doc).matches(&format!("c=\"{dodger}\"")).count(), 1);
	define(&mut doc, "f1", "x^3");
	assert_eq!(colours(&doc)[0], dodger + 0x1_0000);
	assert_eq!(text(&doc).matches(&format!("c=\"{dodger}\"")).count(), 1);
	doc.undo().expect("undone");
	doc.undo().expect("undone");
	assert_eq!(text(&doc), before);
	assert!(apply(&mut doc, set("f3", dodger)).is_err());
	assert!(apply(&mut doc, set("f1", 0x100_0000)).is_err());
}

/// A drag of a label changes its offset from the graph's point and its place, nothing else.
#[test]
fn a_label_moves_from_its_point() {
	let mut doc = Document::new(NewApp::Graphs);
	let mut apply = |edit: GraphsEdit| {
		doc.apply(Edit::Graphs { pane: PANE, edit })?;
		doc.pane(PANE).and_then(|p| p.app())
	};
	let label = |app: App| match app {
		App::Graphs(g) => g.functions[0].label.expect("a label"),
		other => panic!("not a Graphs page: {other:?}"),
	};
	let set = GraphsEdit::SetFunction {
		name: "f1".into(),
		expr: nspire_math::parse("x").expect("parses"),
	};
	let [t, dx, dy] = label(apply(set).expect("defined"));
	let by = |name: &str, by: [f64; 2]| GraphsEdit::MoveLabel { name: name.into(), by };
	let moved = label(apply(by("F1", [1.5, -2.0])).expect("moved"));
	assert_eq!(moved, [t, dx + 1.5, dy - 2.0]);
	assert!(apply(by("f2", [1.0, 0.0])).is_err() && apply(by("f1", [f64::NAN, 0.0])).is_err());
}
