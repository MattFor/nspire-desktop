//! Geometry on a Graphs page: points in graph coordinates, on graphs and on axes, crossings and tangents of graphs,
//! and measurements in graph units, written as TI writes them and following the functions and the window.

use nspire_doc::apps::{
	App, Conditions, Construct, FigObject, Geometry, GeometryEdit, Graphs, GraphsEdit, Measurement, TransferValue,
	Transform, Window,
};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Document, Edit, NewApp, PaneId};
use nspire_geo::{Pt, Shape};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn page(doc: &Document) -> Geometry {
	Geometry::of(&doc.pane(PANE).expect("pane")).expect("a Graphs & Geometry pane")
}

fn edit(doc: &mut Document, edit: GeometryEdit) -> u32 {
	doc.apply(Edit::Geometry { pane: PANE, edit }).expect("applies");
	page(doc).objects.iter().map(|o| o.id).max().expect("objects")
}

fn graph(doc: &mut Document, name: &str, expr: &str) -> u32 {
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetFunction {
			name: name.into(),
			expr: nspire_math::parse(expr).expect("parses"),
		},
	})
	.expect("defines");
	let g = page(doc);
	g.objects.iter().rfind(|o| o.class == "graph").expect("a graph").id
}

fn window(doc: &mut Document, w: Window) {
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetWindow(w),
	})
	.expect("sets the window");
}

/// TI's form of both: `text_` without parents stays on the page, `an_text_` on the axes goes with the window.
#[test]
fn a_text_is_converted_to_geometric_and_back() {
	let mut doc = Document::new(NewApp::Graphs);
	let place = at(&doc, 3.0, 5.0);
	let id = edit(
		&mut doc,
		GeometryEdit::AddText {
			at: place,
			text: "here".into(),
		},
	);
	let shown = |doc: &Document| {
		let g = page(doc);
		let (fig, ti) = g.figure();
		let kept = object(doc, id).at.expect("a place");
		let texts = g.texts(&fig.shapes(), &ti);
		texts.get(&id).map_or(kept, |(_, p)| [p.x, p.y])
	};
	let near = |a: [f64; 2], b: [f64; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
	let right = |by: f64| Window {
		xmin: -10.0 + by,
		xmax: 10.0 + by,
		ymin: -20.0 / 3.0,
		ymax: 20.0 / 3.0,
	};
	edit(&mut doc, GeometryEdit::Convert { id });
	let o = object(&doc, id);
	assert_eq!(
		(o.constructor.as_str(), o.parents.len(), o.param("px")),
		("text_", 0, None)
	);
	window(&mut doc, right(2.0));
	assert!(near(shown(&doc), place), "{:?}", shown(&doc));
	edit(&mut doc, GeometryEdit::Convert { id });
	let o = object(&doc, id);
	assert_eq!((o.constructor.as_str(), &o.parents[..]), ("an_text_", &[1][..]));
	let there = page(&doc).to_graph(place);
	assert!(near([o.param("px").expect("x"), o.param("py").expect("y")], there));
	window(&mut doc, right(4.0));
	assert!(near(shown(&doc), at(&doc, there[0], there[1])), "{:?}", shown(&doc));
	let seen = shown(&doc);
	edit(&mut doc, GeometryEdit::Convert { id });
	assert!(near(shown(&doc), seen), "{:?} is not {seen:?}", shown(&doc));
	edit(&mut doc, GeometryEdit::Convert { id });
	// A graph's label is no text of its own.
	graph(&mut doc, "f1", "x");
	let label = page(&doc).objects.iter().find(|o| o.class == "label").map(|o| o.id);
	let edit = GeometryEdit::Convert {
		id: label.expect("a label"),
	};
	assert!(doc.apply(Edit::Geometry { pane: PANE, edit }).is_err());
}

/// TI's numbers for a text at (38, 57) of a new Geometry page: its place on the axes of the analytic window.
#[test]
fn a_text_of_a_geometry_page_goes_to_the_axes_and_back() {
	let mut doc = Document::new(NewApp::Geometry);
	let (at, text) = ([38.0, 57.0], "first".to_owned());
	let id = edit(&mut doc, GeometryEdit::AddText { at, text });
	let before = object(&doc, id);
	edit(&mut doc, GeometryEdit::Convert { id });
	let o = object(&doc, id);
	assert_eq!((o.constructor.as_str(), &o.parents[..]), ("an_text_", &[1][..]));
	assert_eq!(o.at, Some(at));
	for (k, ti) in [("px", -9.921_383_647_798_7), ("py", 17.685_515_704_383_7)] {
		let v = o.param(k).expect(k);
		assert!((v - ti).abs() < 1e-9, "{k} {v}");
	}
	// The page shows it with the analytic window.
	assert!(page(&doc).of_graphs().contains(&id));
	edit(&mut doc, GeometryEdit::AnalyticWindow(true));
	assert!(!page(&doc).of_graphs().contains(&id));
	edit(&mut doc, GeometryEdit::Convert { id });
	edit(&mut doc, GeometryEdit::AnalyticWindow(false));
	assert!(!page(&doc).of_graphs().contains(&id));
	let back = object(&doc, id);
	assert_eq!(
		(&back.constructor, &back.parents),
		(&before.constructor, &before.parents)
	);
	assert!(near(back.at.expect("a place"), at));
}

fn object(doc: &Document, id: u32) -> FigObject {
	page(doc).objects.iter().find(|o| o.id == id).expect("object").clone()
}

/// The page position of graph coordinates `x`, `y`.
fn at(doc: &Document, x: f64, y: f64) -> [f64; 2] {
	page(doc).to_page([x, y])
}

/// The graph coordinates of every point of class `ctor` as the figure draws it.
fn drawn(doc: &Document, ctor: &str) -> Vec<[f64; 2]> {
	let g = page(doc);
	let (fig, ti) = g.figure();
	let mut out: Vec<[f64; 2]> = fig
		.shapes()
		.iter()
		.zip(ti)
		.filter(|(_, t)| g.objects.iter().any(|o| o.id == *t && o.constructor == ctor))
		.filter_map(|(s, _)| match s {
			Some(Shape::Point(p)) => Some(g.to_graph([p.x, p.y])),
			_ => None,
		})
		.collect();
	out.sort_by(|a, b| a[0].total_cmp(&b[0]));
	out
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
	(a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// Set Conditions on a graph: it is not visible while the condition is false, and takes the colour of its number. The
/// file keeps the graph's own tick and colour.
#[test]
fn conditions_hide_and_colour_a_graph() {
	let mut doc = Document::new(NewApp::Graphs);
	graph(&mut doc, "f1", "x");
	let id = graph(&mut doc, "f2", "x^2");
	let conditions = Conditions {
		show_when: "n>1".into(),
		line: "n+6".into(),
		fill: String::new(),
	};
	let set = GeometryEdit::Conditions {
		id,
		conditions: conditions.clone(),
	};
	edit(&mut doc, set);
	let pane = doc.pane(PANE).expect("pane");
	assert_eq!(Graphs::conditions(&pane, "f2"), Some((id, conditions)));
	let shown = |doc: &Document| {
		let g = Graphs::shown(&doc.pane(PANE).expect("pane")).expect("graphs");
		g.functions.iter().map(|f| (f.visible, f.colour)).collect::<Vec<_>>()
	};
	let stored = |doc: &Document| match doc.pane(PANE).expect("pane").app() {
		Ok(App::Graphs(g)) => g.functions.iter().map(|f| (f.visible, f.colour)).collect::<Vec<_>>(),
		_ => panic!("a Graphs page"),
	};
	let own = stored(&doc);
	assert!(own.iter().all(|(visible, _)| *visible));
	// Without a value for n the condition does not hold.
	assert_eq!(shown(&doc), [own[0], (false, own[1].1)]);
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("n", VarKind::Number, "2"),
	})
	.expect("stores");
	let coloured = shown(&doc);
	assert_eq!(coloured[0], own[0]);
	assert!(coloured[1].0 && coloured[1].1 != own[1].1, "{coloured:?}");
	assert_eq!(stored(&doc), own);
	// TI clears the tick of a graph that its condition hides: the condition still decides, and it leaves a graph that
	// shows.
	edit(&mut doc, GeometryEdit::Show { id, shown: false });
	assert_eq!(shown(&doc), coloured);
	let conditions = Conditions::default();
	edit(&mut doc, GeometryEdit::Conditions { id, conditions });
	assert_eq!(shown(&doc), own);
}

const CLOSE: Window = Window {
	xmin: -5.0,
	xmax: 5.0,
	ymin: -10.0 / 3.0,
	ymax: 10.0 / 3.0,
};

#[test]
fn points_keep_their_graph_coordinates_through_a_zoom() {
	let mut doc = Document::new(NewApp::Graphs);
	let to = at(&doc, 3.0, 2.0);
	let p = edit(&mut doc, GeometryEdit::AddPoint { at: to });
	let o = object(&doc, p);
	assert_eq!((o.constructor.as_str(), &o.parents[..]), ("pton_axes", &[1][..]));
	assert!(near([o.param("x").unwrap(), o.param("y").unwrap()], [3.0, 2.0]));
	window(&mut doc, CLOSE);
	let o = object(&doc, p);
	assert!(near([o.param("x").unwrap(), o.param("y").unwrap()], [3.0, 2.0]));
	// TI keeps the cached place on the page in step.
	assert!(near(o.at.unwrap(), at(&doc, 3.0, 2.0)) && !near(o.at.unwrap(), to));
	let to = at(&doc, -1.0, 0.5);
	edit(&mut doc, GeometryEdit::Move(vec![(p, to)]));
	assert!(near(drawn(&doc, "pton_axes")[0], [-1.0, 0.5]));
}

#[test]
fn a_point_on_a_graph_shows_its_coordinates_and_follows_the_function() {
	let mut doc = Document::new(NewApp::Graphs);
	let f = graph(&mut doc, "f1", "x^2/4");
	let place = at(&doc, 2.0, 1.0);
	let text = edit(&mut doc, GeometryEdit::AddPointOn { on: f, at: place });
	let g = page(&doc);
	let point = g
		.objects
		.iter()
		.find(|o| o.constructor == "pton_g")
		.expect("on the graph");
	assert_eq!(point.parents, [f]);
	assert!((point.param("t").unwrap() - 2.0).abs() < 0.01);
	let shown = |doc: &Document| {
		let g = page(doc);
		let (fig, ti) = g.figure();
		g.texts(&fig.shapes(), &ti)[&text].0.clone()
	};
	let coordinates: Vec<f64> = g
		.objects
		.iter()
		.filter(|o| o.constructor == "coord_p")
		.map(|o| o.value.unwrap())
		.collect();
	assert!(near([coordinates[0], coordinates[1]], [2.0, 1.0]) || (coordinates[0] - 2.0).abs() < 0.01);
	let id = point.id;
	let to = at(&doc, 4.0, 4.0);
	edit(&mut doc, GeometryEdit::Move(vec![(id, to)]));
	assert_eq!(shown(&doc), "(4, 4)");
	assert_eq!(object(&doc, text).text.as_deref(), Some("(4,4)"), "as TI stores it");
	graph(&mut doc, "f1", "x-1");
	assert_eq!(shown(&doc), "(4, 3)");
	let y = page(&doc)
		.objects
		.iter()
		.rfind(|o| o.constructor == "coord_p")
		.unwrap()
		.value;
	assert!(y.is_some_and(|y| (y - 3.0).abs() < 1e-3), "{y:?}");
	// On an axis, by its coordinate.
	let axis = page(&doc).objects.iter().find(|o| o.constructor == "yaxis").unwrap().id;
	let place = at(&doc, 0.2, -3.0);
	edit(&mut doc, GeometryEdit::AddPointOn { on: axis, at: place });
	let on = page(&doc)
		.objects
		.iter()
		.find(|o| o.constructor == "pton_a")
		.unwrap()
		.clone();
	assert!((on.param("t").unwrap() + 3.0).abs() < 1e-9);
	assert!(near(drawn(&doc, "pton_a")[0], [0.0, -3.0]));
}

#[test]
fn crossings_of_graphs_are_those_ti_finds() {
	let mut doc = Document::new(NewApp::Graphs);
	doc.apply(Edit::SetSetting {
		name: "angf".into(),
		value: "1".into(),
	})
	.expect("radian");
	let f = graph(&mut doc, "f1", "sin(x)");
	let g = graph(&mut doc, "f2", "1/(x-2)");
	edit(&mut doc, GeometryEdit::AddIntersection { a: f, b: g });
	let objects = page(&doc).objects;
	let sequence = objects.iter().find(|o| o.class == "sequence").expect("a sequence");
	assert_eq!(
		(sequence.constructor.as_str(), &sequence.parents[..]),
		("pts_gg", &[f, g][..])
	);
	assert_eq!(sequence.param("xmin").zip(sequence.param("xmax")), Some((-10.0, 10.0)));
	assert_eq!(objects.iter().filter(|o| o.constructor == "obj_seq").count(), 16);
	// The x values TI 6.3 stores for these functions.
	let ti = [
		-9.336_452_141_220_8,
		-6.402,
		-2.937_656_764_428_7,
		-0.425,
		6.506_928_052_908_3,
		9.287_115_044_191,
	];
	let found = drawn(&doc, "obj_seq");
	assert_eq!(found.len(), ti.len());
	for (p, x) in found.iter().zip(ti) {
		assert!((p[0] - x).abs() < 1e-3, "{} is not {x}", p[0]);
	}
	assert!((found[0][0] - ti[0]).abs() < 1e-9 && (found[4][0] - ti[4]).abs() < 1e-9);
	// Fewer crossings: the points left over have no place and no text.
	graph(&mut doc, "f1", "0.25");
	assert_eq!(drawn(&doc, "obj_seq").len(), 1);
	assert!(near(drawn(&doc, "obj_seq")[0], [6.0, 0.25]));
	let g = page(&doc);
	let (fig, ids) = g.figure();
	let texts = g.texts(&fig.shapes(), &ids);
	let mut shown: Vec<&str> = texts.values().map(|t| t.0.as_str()).filter(|t| !t.is_empty()).collect();
	shown.sort_unstable();
	assert_eq!(shown, ["(6, 0.25)"]);
	// They come back.
	graph(&mut doc, "f1", "sin(x)");
	assert_eq!(drawn(&doc, "obj_seq").len(), ti.len());
	assert!(doc.undo().is_some());
}

#[test]
fn lines_circles_and_tangents_meet_a_graph() {
	let mut doc = Document::new(NewApp::Graphs);
	let f = graph(&mut doc, "f1", "x^2-4");
	let (a, b) = (at(&doc, 0.0, 0.0), at(&doc, 3.0, 0.0));
	let a = edit(&mut doc, GeometryEdit::AddPoint { at: a });
	let line = edit(
		&mut doc,
		GeometryEdit::AddLine {
			from: a,
			toward: b,
			ray: false,
		},
	);
	edit(&mut doc, GeometryEdit::AddIntersection { a: f, b: line });
	let s = page(&doc)
		.objects
		.iter()
		.find(|o| o.constructor == "pts_lg")
		.unwrap()
		.clone();
	assert_eq!(s.parents, [line, f], "the line first");
	let found = drawn(&doc, "obj_seq");
	assert!(near(found[0], [-2.0, 0.0]) && near(found[1], [2.0, 0.0]) && found.len() == 2);
	// A circle's radius is stored in graph units.
	let radius = b[0] - at(&doc, 0.0, 0.0)[0];
	let circle = edit(&mut doc, GeometryEdit::AddCircle { centre: a, radius });
	assert!((object(&doc, circle).param("r").unwrap() - 3.0).abs() < 1e-9);
	edit(&mut doc, GeometryEdit::AddIntersection { a: circle, b: f });
	assert!(page(&doc).objects.iter().any(|o| o.constructor == "pts_cg"));
	for [x, y] in drawn(&doc, "obj_seq") {
		assert!((y - (x * x - 4.0)).abs() < 1e-6);
	}
	// The tangent at x = 1 is y = 2x − 5, and shows it.
	let place = at(&doc, 1.0, -3.0);
	let text = edit(&mut doc, GeometryEdit::AddTangent { on: f, at: place });
	let point = page(&doc)
		.objects
		.iter()
		.find(|o| o.constructor == "pton_g")
		.unwrap()
		.id;
	edit(&mut doc, GeometryEdit::Move(vec![(point, place)]));
	assert_eq!(object(&doc, text).constructor, "equa_l");
	assert_eq!(object(&doc, text).text.as_deref(), Some("y=2x-5"));
	let g = page(&doc);
	let (fig, ti) = g.figure();
	let tangent = g.objects.iter().find(|o| o.constructor == "tgline_p").unwrap().id;
	let i = ti.iter().position(|&t| t == tangent).unwrap();
	let Some(Shape::Line(p, q)) = fig.shapes()[i] else {
		panic!("no tangent")
	};
	assert!(((q.y - p.y) / (q.x - p.x) - 2.0).abs() < 1e-3);
}

#[test]
fn a_points_coordinates_keep_their_place_in_graph_units() {
	let mut doc = Document::new(NewApp::Graphs);
	let (to, place) = (at(&doc, 2.0, -4.0), at(&doc, 0.0, -2.0));
	let of = edit(&mut doc, GeometryEdit::AddPoint { at: to });
	let text = edit(&mut doc, GeometryEdit::AddCoordinates { of, at: place });
	let o = object(&doc, text);
	assert_eq!((o.constructor.as_str(), &o.parents[2..]), ("an_text_", &[1][..]));
	assert!(near([o.param("px").unwrap(), o.param("py").unwrap()], [0.0, -2.0]));
	assert!(near([o.param("dx").unwrap(), o.param("dy").unwrap()], [-3.2, 3.2]));
	assert_eq!(o.text.as_deref(), Some("(2,\u{2212}4)"));
}

#[test]
fn measurements_are_in_graph_units() {
	let mut doc = Document::new(NewApp::Graphs);
	let point = |doc: &mut Document, x: f64, y: f64| {
		let to = at(doc, x, y);
		edit(doc, GeometryEdit::AddPoint { at: to })
	};
	let (a, b) = (point(&mut doc, 1.0, 1.0), point(&mut doc, 4.0, 5.0));
	let s = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Segment,
			parents: vec![a, b],
		},
	);
	let place = at(&doc, 0.0, 5.0);
	let text = edit(
		&mut doc,
		GeometryEdit::Measure {
			kind: Measurement::Length,
			of: vec![s],
			at: Some(place),
		},
	);
	let o = object(&doc, text);
	assert_eq!((o.constructor.as_str(), o.text.as_deref()), ("an_text_", Some("5 u")));
	assert!(near([o.param("px").unwrap(), o.param("py").unwrap()], [0.0, 5.0]));
	// A zoom changes no length; the text stays inside the page.
	window(&mut doc, CLOSE);
	let o = object(&doc, text);
	assert_eq!(o.text.as_deref(), Some("5 u"));
	let top = at(&doc, 0.0, CLOSE.ymax)[1];
	assert!(o.at.unwrap()[1] <= top + 1e-9, "{:?} is above {top}", o.at);
	let to = at(&doc, 1.0, 2.0);
	edit(&mut doc, GeometryEdit::Move(vec![(b, to)]));
	assert_eq!(object(&doc, text).text.as_deref(), Some("1 u"));
}

/// Measurement transfer: a typed value is a coordinate of an axis, a way along a vector and an arc of a circle from a
/// point on it. TI's numbers.
#[test]
fn values_go_to_axes_vectors_and_circles() {
	let mut doc = Document::new(NewApp::Graphs);
	let point = |doc: &mut Document, x: f64, y: f64| {
		let to = at(doc, x, y);
		edit(doc, GeometryEdit::AddPoint { at: to })
	};
	let two = |doc: &mut Document, kind: Construct, a: [f64; 2], b: [f64; 2]| {
		let parents = vec![point(doc, a[0], a[1]), point(doc, b[0], b[1])];
		edit(doc, GeometryEdit::Add { kind, parents })
	};
	let circle = two(&mut doc, Construct::Circle, [-6.0, -3.0], [-4.0, -3.0]);
	let vector = two(&mut doc, Construct::Vector, [3.0, -2.0], [8.0, -2.0]);
	let segment = two(&mut doc, Construct::Segment, [3.0, -4.0], [8.0, -4.0]);
	let axis = |ctor: &str| {
		let g = page(&doc);
		g.objects.iter().find(|o| o.constructor == ctor).expect("an axis").id
	};
	let (x, y) = (axis("xaxis"), axis("yaxis"));
	let typed = |value: f64| TransferValue::Typed {
		value,
		at: [60.0, 57.0],
	};
	let mut transfer =
		|value: TransferValue, on: u32, from: Option<u32>| edit(&mut doc, GeometryEdit::Transfer { value, on, from });
	let on_x = transfer(typed(3.0), x, None);
	let on_y = transfer(typed(2.0), y, None);
	let on_vector = transfer(typed(2.0), vector, None);
	let from = at(&doc, -8.0, -3.2);
	let from = edit(&mut doc, GeometryEdit::AddPointOn { on: circle, at: from });
	let start = object(&doc, from).param("t").expect("its place");
	let on_circle = edit(
		&mut doc,
		GeometryEdit::Transfer {
			value: typed(4.0),
			on: circle,
			from: Some(from),
		},
	);
	for (id, ctor, parents, want) in [
		(on_x, "meastr_a", vec![x, on_x - 2], [3.0, 0.0]),
		(on_y, "meastr_a", vec![y, on_y - 2], [0.0, 2.0]),
		(on_vector, "meastr_v", vec![vector, on_vector - 2], [5.0, -2.0]),
		(
			on_circle,
			"meastr_c",
			vec![circle, from, on_circle - 2],
			[-6.0 + 2.0 * (start + 2.0).cos(), -3.0 + 2.0 * (start + 2.0).sin()],
		),
	] {
		let o = object(&doc, id);
		assert_eq!((o.constructor.as_str(), &o.parents), (ctor, &parents));
		assert!(
			near(page(&doc).to_graph(o.at.expect("a place")), want),
			"{ctor} {:?}",
			o.at
		);
		assert!(
			drawn(&doc, ctor).iter().any(|q| near(*q, want)),
			"{ctor} is not at {want:?}"
		);
	}
	// A longer unit on the page moves nothing in graph coordinates.
	window(&mut doc, CLOSE);
	assert!(near(drawn(&doc, "meastr_v")[0], [5.0, -2.0]));
	assert!(near(drawn(&doc, "meastr_a")[1], [3.0, 0.0]));
	for (value, on, from) in [
		(typed(2.0), segment, None),
		(typed(2.0), circle, None),
		(typed(2.0), circle, Some(on_x)),
		(typed(f64::NAN), vector, None),
		(typed(2.0), vector, Some(from)),
	] {
		let edit = GeometryEdit::Transfer { value, on, from };
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit }).is_err());
	}
}

/// The place of a point on a line is stored as TI does: through two points as the fraction of the way from one to the
/// other, on another line as a length in graph units.
#[test]
fn a_point_on_a_line_is_stored_by_the_kind_of_line() {
	let mut doc = Document::new(NewApp::Graphs);
	let mut point = |x: f64, y: f64| {
		let to = at(&doc, x, y);
		edit(&mut doc, GeometryEdit::AddPoint { at: to })
	};
	let (a, b, c) = (point(-6.0, 1.0), point(-2.0, 3.0), point(4.0, -5.0));
	let line = |doc: &mut Document, kind: Construct, parents: Vec<u32>| edit(doc, GeometryEdit::Add { kind, parents });
	let through = line(&mut doc, Construct::Line, vec![a, b]);
	let parallel = line(&mut doc, Construct::Parallel, vec![through, c]);
	let (on, along) = (at(&doc, 0.0, 4.0), at(&doc, 8.0, -3.0));
	let on = edit(&mut doc, GeometryEdit::AddPointOn { on: through, at: on });
	let along = edit(
		&mut doc,
		GeometryEdit::AddPointOn {
			on: parallel,
			at: along,
		},
	);
	let t = |doc: &Document, id: u32| object(doc, id).param("t").expect("its place");
	assert!((t(&doc, on) - 1.5).abs() < 1e-9, "{}", t(&doc, on));
	assert!((t(&doc, along) - 20f64.sqrt()).abs() < 1e-9, "{}", t(&doc, along));
	window(&mut doc, CLOSE);
	let points = drawn(&doc, "pton_l");
	assert!(
		near(points[0], [0.0, 4.0]) && near(points[1], [8.0, -3.0]),
		"{points:?}"
	);
	let to = at(&doc, 2.0, 3.0);
	let edit = GeometryEdit::Move(vec![(b, to)]);
	doc.apply(Edit::Geometry { pane: PANE, edit }).expect("moves");
	assert!((t(&doc, on) - 1.5).abs() < 1e-9);
	assert!(near(drawn(&doc, "pton_l")[0], [6.0, 4.0]));
}

/// The document keeps `√(2)`, `1/3` and `sin(1)` exact, and a graph with such a variable has points and crossings.
#[test]
fn a_graph_with_an_exact_variable_is_there_to_build_on() {
	let mut doc = Document::new(NewApp::Graphs);
	let f = graph(&mut doc, "f1", "a*x");
	for (value, slope) in [
		("√(2)", 2f64.sqrt()),
		("1/3", 1.0 / 3.0),
		("sin(1)", 1f64.sin()),
		("1.5", 1.5),
	] {
		let variable = Variable::new("a", VarKind::Number, value);
		doc.apply(Edit::SetVariable { problem: 0, variable }).expect("sets");
		let to = at(&doc, 2.0, 2.0 * slope);
		let p = edit(&mut doc, GeometryEdit::AddPointOn { on: f, at: to });
		let place = object(&doc, p).at.expect("a place");
		assert!(
			near(page(&doc).to_graph(place), [2.0, 2.0 * slope]),
			"{value}: {place:?}"
		);
	}
}

/// TI's numbers for a new document, whose Geometry Angle is degree and whose Angle is radian.
#[test]
fn angles_on_a_graphs_page_are_in_the_graphing_angle() {
	let mut doc = Document::new(NewApp::Graphs);
	let mut point = |x: f64, y: f64| {
		let to = at(&doc, x, y);
		edit(&mut doc, GeometryEdit::AddPoint { at: to })
	};
	let arms = [
		point(7.1069182389937, -6.0377358490566),
		point(8.0503144654088, -4.5283018867925),
		point(9.559748427673, -6.0377358490566),
	];
	let (of, centre) = (
		point(-8.9308176100629, 2.9559748427673),
		point(-7.9245283018868, 2.9559748427673),
	);
	edit(
		&mut doc,
		GeometryEdit::Measure {
			kind: Measurement::Angle,
			of: arms.to_vec(),
			at: None,
		},
	);
	let g = page(&doc);
	let angle = g.objects.iter().find(|o| o.constructor == "angle_ppp").expect("angle");
	assert!(
		angle.value.is_some_and(|v| (v - 1.343997478741).abs() < 1e-9),
		"{angle:?}"
	);
	let text = g.objects.iter().find(|o| o.constructor == "an_text_").expect("text");
	assert_eq!(text.text.as_deref(), Some("1.344 rad"));
	let place = at(&doc, 0.0, 0.0);
	edit(
		&mut doc,
		GeometryEdit::Transform {
			kind: Transform::Rotation,
			of,
			by: centre,
			value: Some(90.0),
			at: place,
		},
	);
	let image = drawn(&doc, "rot_ao")[0];
	assert!(
		(image[0] + 7.47361).abs() < 1e-4 && (image[1] - 2.05636).abs() < 1e-4,
		"{image:?}"
	);
}

#[test]
fn typed_coordinates_follow_their_variables() {
	let mut doc = Document::new(NewApp::Graphs);
	let of = edit(
		&mut doc,
		GeometryEdit::Coordinates {
			point: None,
			at: [7.0, 7.0],
			x: "3".into(),
			y: "2".into(),
		},
	) - 3;
	let p = object(&doc, of);
	assert_eq!((p.param("x"), p.param("y")), (Some(3.0), Some(2.0)));
	assert_eq!(p.typed, Some(["3".to_owned(), "2".to_owned()]));
	assert_eq!(object(&doc, of + 3).text.as_deref(), Some("(3,2)"));
	// The point gets a new id when its coordinates begin or cease to name variables.
	let point = |doc: &Document| {
		let is = |o: &nspire_doc::apps::FigObject| matches!(o.constructor.as_str(), "pton_axes" | "ptby2num");
		page(doc).objects.into_iter().find(is).expect("the point")
	};
	let typed = |doc: &mut Document, x: &str, y: &str| {
		let of = point(doc).id;
		doc.apply(Edit::Geometry {
			pane: PANE,
			edit: GeometryEdit::Coordinates {
				point: Some(of),
				at: [0.0, 0.0],
				x: x.into(),
				y: y.into(),
			},
		})
	};
	assert!(typed(&mut doc, "a", "a^2").is_err(), "a is not there");
	assert_eq!(object(&doc, of).typed, Some(["3".to_owned(), "2".to_owned()]));
	let store = |doc: &mut Document, value: &str| {
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new("a", VarKind::Number, value),
		})
		.expect("stores");
	};
	store(&mut doc, "2");
	typed(&mut doc, "a", "a^2-1").expect("types");
	assert!(near(drawn(&doc, "ptby2num")[0], [2.0, 3.0]));
	store(&mut doc, "\u{2212}1.5");
	assert!(near(drawn(&doc, "ptby2num")[0], [-1.5, 1.25]));
	// TI's form: the axes, a number with the variable's name, and a number on an expression.
	let of = point(&doc);
	assert_eq!(of.typed, Some(["a".to_owned(), "a^2-1".to_owned()]));
	let [axes, x, y] = of.parents[..] else {
		panic!("{:?}", of.parents)
	};
	let (x, y) = (object(&doc, x), object(&doc, y));
	assert_eq!(
		(axes, x.constructor.as_str(), x.name.as_deref()),
		(1, "num_", Some("a"))
	);
	assert_eq!((y.constructor.as_str(), y.param("type")), ("calc", Some(1.0)));
	// The number follows its variable, and what stands on it goes along.
	assert_eq!((x.value, y.value), (Some(-1.5), Some(1.25)));
	assert_eq!(object(&doc, y.parents[0]).text.as_deref(), Some("a^2-1"));
	let of = of.id;
	assert!(of > y.id && of < object(&doc, of + 1).id, "parents come first");
	// Only its expressions move it, and only Redefine takes them away.
	let to = at(&doc, 5.0, 5.0);
	let moved = GeometryEdit::Move(vec![(of, to)]);
	assert!(
		doc.apply(Edit::Geometry {
			pane: PANE,
			edit: moved
		})
		.is_err()
	);
	for (x, y) in [("3+", "2"), ("nn", "2"), ("{1,2}", "2")] {
		assert!(typed(&mut doc, x, y).is_err(), "{x}");
	}
	// A number beside a variable stays, and one alone lets the point move along the other axis.
	typed(&mut doc, "a", "3/2").expect("types");
	assert!(near(drawn(&doc, "ptby2num")[0], [-1.5, 1.5]));
	typed(&mut doc, "\u{2212}1.5", "").expect("types");
	let of = point(&doc).id;
	let moved = GeometryEdit::Move(vec![(of, to)]);
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: moved,
	})
	.expect("moves");
	assert!(near(drawn(&doc, "pton_axes")[0], [-1.5, 5.0]));
	edit(
		&mut doc,
		GeometryEdit::Redefine {
			point: of,
			on: None,
			at: to,
		},
	);
	let free = page(&doc).objects.into_iter().find(|o| o.constructor == "pton_axes");
	let free = free.expect("the point");
	assert_eq!(free.typed, None);
	assert!(free.param("x").is_some_and(|x| (x - 5.0).abs() < 1e-9));
}

#[test]
fn a_perpendicular_to_an_axis_and_a_missing_graph_are_safe() {
	let mut doc = Document::new(NewApp::Graphs);
	let to = at(&doc, 2.0, 3.0);
	let p = edit(&mut doc, GeometryEdit::AddPoint { at: to });
	let axis = page(&doc).objects.iter().find(|o| o.constructor == "xaxis").unwrap().id;
	edit(&mut doc, GeometryEdit::AddPointOn { on: axis, at: to });
	assert!(near(drawn(&doc, "pton_a")[0], [2.0, 0.0]));
	// A function only the CAS can work out keeps its points where they were saved.
	let f = graph(&mut doc, "f1", "x");
	let place = at(&doc, 1.0, 1.0);
	edit(&mut doc, GeometryEdit::AddPointOn { on: f, at: place });
	let was = drawn(&doc, "pton_g")[0];
	graph(&mut doc, "f1", "taylor(t^2,t,2)");
	assert!(near(drawn(&doc, "pton_g")[0], was));
	// An integral moves them: the page works it out itself.
	graph(&mut doc, "f1", "integral(t^2,t,0,x)");
	assert!(near(drawn(&doc, "pton_g")[0], [1.0, 1.0 / 3.0]));
	let before = page(&doc).objects.len();
	for bad in [
		GeometryEdit::AddIntersection { a: f, b: f },
		GeometryEdit::AddIntersection { a: f, b: p },
		GeometryEdit::AddTangent { on: axis, at: place },
		GeometryEdit::AddPointOn {
			on: f,
			at: [f64::NAN, 0.0],
		},
		GeometryEdit::Move(vec![(1, place)]),
	] {
		assert!(
			doc.apply(Edit::Geometry {
				pane: PANE,
				edit: bad.clone()
			})
			.is_err(),
			"{bad:?}"
		);
	}
	assert_eq!(page(&doc).objects.len(), before);
	assert!(Pt::new(was[0], was[1]).is_finite());
}

/// View ▸ Graphing and Plane Geometry: Graphing shows what lies on the graphs and what lies on the page, Plane
/// Geometry only the second. The axes go where a new page of that view has them, and points of the graphs keep
/// their coordinates.
#[test]
fn a_page_switches_between_graphing_and_plane_geometry() {
	let places = |doc: &Document| -> Vec<(&'static str, f64)> {
		let xml = doc.pane(PANE).expect("pane").element().to_xml();
		let mut out = Vec::new();
		for k in ["srfx", "srfy", "srfw", "srfh", "sm1", "sm2", "fsmo", "mode"] {
			for rest in xml.split(&format!("<gg:{k}>")).skip(1) {
				let v = rest.split('<').next().expect("a value").replace('\u{2212}', "-");
				out.push((k, v.parse().expect("a number")));
			}
		}
		out
	};
	let same = |a: &Document, b: &Document| {
		let (a, b) = (places(a), places(b));
		assert_eq!(a.len(), b.len());
		for (a, b) in a.iter().zip(&b) {
			assert!(a.0 == b.0 && (a.1 - b.1).abs() < 1e-9, "{a:?} is not {b:?}");
		}
	};
	let (mut doc, geometry) = (Document::new(NewApp::Graphs), Document::new(NewApp::Geometry));
	let on_axes = at(&doc, 2.0, 3.0);
	edit(&mut doc, GeometryEdit::AddPoint { at: on_axes });
	graph(&mut doc, "f1", "x^2-1");
	edit(&mut doc, GeometryEdit::Graphing(false));
	same(&doc, &geometry);
	let points = |doc: &Document| -> Vec<Pt> {
		let shapes = page(doc).figure().0.shapes().to_vec();
		shapes
			.into_iter()
			.filter_map(|s| match s {
				Some(Shape::Point(p)) => Some(p),
				_ => None,
			})
			.collect()
	};
	assert_eq!(points(&doc), []);
	assert!(
		doc.apply(Edit::Geometry {
			pane: PANE,
			edit: GeometryEdit::Graphing(false),
		})
		.is_err()
	);
	edit(&mut doc, GeometryEdit::AddPoint { at: [40.0, 50.0] });
	assert_eq!(points(&doc), [Pt::new(40.0, 50.0)]);
	edit(&mut doc, GeometryEdit::Graphing(true));
	same(&doc, &Document::new(NewApp::Graphs));
	let both = points(&doc);
	let again = at(&doc, 2.0, 3.0);
	assert!(near(again, on_axes));
	for p in [again, [40.0, 50.0]] {
		assert!(both.iter().any(|q| near([q.x, q.y], p)), "{p:?} is not in {both:?}");
	}
	// Only the point made in Plane Geometry, and a circle round it, are of the plane.
	let g = page(&doc);
	let centre = |ctor: &str| g.objects.iter().find(|o| o.constructor == ctor).expect("a point").id;
	let (plane, axes) = (centre("point_"), centre("pton_axes"));
	assert_eq!(g.of_plane().into_iter().collect::<Vec<_>>(), [plane]);
	edit(
		&mut doc,
		GeometryEdit::AddCircle {
			centre: plane,
			radius: 2.0,
		},
	);
	edit(
		&mut doc,
		GeometryEdit::AddCircle {
			centre: axes,
			radius: 2.0,
		},
	);
	assert_eq!(page(&doc).of_plane().len(), 2);
}

/// Perpendicular and Parallel go by an axis as by a line, in TI's form (`perpline_lp` on the axis and the point), and
/// follow the window.
#[test]
fn an_axis_gives_a_perpendicular_and_a_parallel() {
	let mut doc = Document::new(NewApp::Graphs);
	let to = at(&doc, 3.0, 2.0);
	let p = edit(&mut doc, GeometryEdit::AddPoint { at: to });
	let axis = |doc: &Document, ctor: &str| {
		let g = page(doc);
		g.objects.iter().find(|o| o.constructor == ctor).expect("an axis").id
	};
	for (ctor, upright) in [("xaxis", [true, false]), ("yaxis", [false, true])] {
		for (kind, upright) in [Construct::Perpendicular, Construct::Parallel].into_iter().zip(upright) {
			let parents = vec![axis(&doc, ctor), p];
			let line = edit(
				&mut doc,
				GeometryEdit::Add {
					kind,
					parents: parents.clone(),
				},
			);
			assert_eq!(object(&doc, line).parents, parents);
			window(&mut doc, if upright { CLOSE } else { Window::STANDARD });
			let g = page(&doc);
			let (fig, ti) = g.figure();
			let of = |id: u32| fig.shapes()[ti.iter().position(|t| *t == id).expect("drawn")].clone();
			let (Some(Shape::Line(a, b)), Some(Shape::Point(at))) = (of(line), of(p)) else {
				panic!("no line through the point");
			};
			let same = if upright {
				[a.x - at.x, b.x - at.x]
			} else {
				[a.y - at.y, b.y - at.y]
			};
			assert!(
				same.iter().all(|d| d.abs() < 1e-9),
				"{kind:?} to {ctor}: {a:?} {b:?} {at:?}"
			);
		}
	}
}

/// The green dot on the first term is one with the sequence, which the Graphs view draws, and its place in the file
/// goes with the window.
#[test]
fn the_dot_of_a_first_term_follows_the_window() {
	let mut doc = Document::new(NewApp::Graphs);
	let parse = |t: &str| nspire_math::parse(t).expect("parses");
	let sequence = GraphsEdit::SetSequence {
		name: "u1".into(),
		expr: parse("u1(n-1)*0.8+2"),
		initial: vec![parse("1")],
		range: [1, 99, 1],
	};
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: sequence,
	})
	.expect("defines");
	let dot = |doc: &Document| {
		let g = page(doc);
		let mut dots = g.objects.iter().filter(|o| o.constructor == "pton_gseq_it");
		let (one, more) = (dots.next().expect("a dot").clone(), dots.next());
		assert!(more.is_none() && g.of_graphs().contains(&one.id));
		(one.at.expect("a place"), g.to_page([1.0, 1.0]))
	};
	let (before, want) = dot(&doc);
	assert!((before[0] - want[0]).abs() < 1e-6 && (before[1] - want[1]).abs() < 1e-6);
	let wide = Window {
		xmin: -5.0,
		xmax: 60.0,
		ymin: -3.0,
		ymax: 14.0,
	};
	window(&mut doc, wide);
	let (after, want) = dot(&doc);
	assert!(
		(after[0] - want[0]).abs() < 1e-6 && (after[1] - want[1]).abs() < 1e-6 && after != before,
		"{after:?}, not {want:?}"
	);
}

/// The Graphs view draws a scatter plot with its label, so the figure over it leaves both out.
#[test]
fn a_scatter_plot_has_one_label() {
	let mut doc = Document::new(NewApp::Graphs);
	for name in ["xs", "ys"] {
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new(name, VarKind::List, "{1,2,3}"),
		})
		.expect("stored");
	}
	let plot = GraphsEdit::SetScatter {
		name: "s1".into(),
		x: "xs".into(),
		y: "ys".into(),
	};
	doc.apply(Edit::Graphs { pane: PANE, edit: plot }).expect("plotted");
	let g = page(&doc);
	let drawn = g.of_graphs();
	let own = |o: &&FigObject| o.class == "scatter_plot" || o.class == "label" && o.name.is_none();
	let own: Vec<u32> = g.objects.iter().filter(own).map(|o| o.id).collect();
	assert!(own.contains(&25) && own.contains(&26), "{own:?}");
	assert!(own.iter().all(|id| drawn.contains(id)), "{own:?} {drawn:?}");
}
