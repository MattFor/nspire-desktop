//! The points of a Graphs page. TI's software reads the place of some of them in graph units (`xx xy qy qr`) when it
//! opens the page, and crashes where it is missing.

use nspire_doc::apps::{
	ConicMark, ConicPart, Construct, DiffEq, Equation, Geometry, GeometryEdit, GraphsEdit, Interest, Measure,
	MeasureKind, Measurement, PointOfInterest, Start,
};
use nspire_doc::{Document, Edit, NewApp, PaneId};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// The content of the first `gg:tag` in `text`.
fn content<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
	let (_, rest) = text.split_once(&format!("<gg:{tag}>"))?;
	Some(rest.split_once(&format!("</gg:{tag}>"))?.0)
}

/// How the object with this text is made: the element after its parents.
fn constructor(object: &str) -> &str {
	let after = object.split_once("</gg:par><gg:").map_or("", |t| t.1);
	&after[..after.find('>').unwrap_or(0)]
}

/// The constructor of each point, of its sequence for one of several, and the point's text.
fn points(xml: &str) -> Vec<(String, &str)> {
	let point = |text| {
		let object = content(text, "point")?;
		let mut made = constructor(object);
		if made == "obj_seq" {
			let sequence = format!("<gg:sequence><gg:id>{}</gg:id>", content(object, "par")?.trim());
			made = constructor(xml.split_once(&sequence)?.1);
		}
		Some((made.to_owned(), object))
	};
	let starts = xml.match_indices("<gg:point>");
	starts.map(|(i, _)| point(&xml[i..]).expect("a point")).collect()
}

#[test]
fn every_point_ti_places_in_graph_units_has_its_place() {
	let mut doc = Document::new(NewApp::Graphs);
	let body = |text: &str| nspire_math::parse(text).expect("parses");
	let mut edits = vec![
		GraphsEdit::SetSequence {
			name: "u1".into(),
			expr: body("n/2"),
			initial: Vec::new(),
			range: [1, 10, 1],
		},
		GraphsEdit::SetDiffEq(DiffEq {
			equations: vec![Some(Equation {
				expr: "0.2*y1".into(),
				visible: true,
			})],
			starts: vec![Start { x: 0.0, y: vec![1.0] }],
			..DiffEq::default()
		}),
	];
	for (name, text) in [("f1", "x^2-4"), ("f2", "x")] {
		let (name, expr) = (name.into(), body(text));
		edits.push(GraphsEdit::SetFunction { name, expr });
	}
	for (kind, graphs, at) in [
		(Interest::Zero, vec!["f1"], [2.0, 0.0]),
		(Interest::Minimum, vec!["f1"], [0.0, -4.0]),
		(Interest::Intersection, vec!["f1", "f2"], [2.561_553, 2.561_553]),
	] {
		edits.push(GraphsEdit::AddPoint(PointOfInterest {
			id: 0,
			kind,
			graphs: graphs.into_iter().map(Into::into).collect(),
			bounds: [-1.0, 3.0],
			at,
		}));
	}
	for (kind, graphs, points, value) in [
		(MeasureKind::Slope, vec!["f1"], vec![[1.0, -3.0]], 2.0),
		(
			MeasureKind::Integral,
			vec!["f1"],
			vec![[-1.0, 0.0], [1.0, 0.0]],
			-22.0 / 3.0,
		),
		(
			MeasureKind::Area,
			vec!["f1", "f2"],
			vec![[-1.0, -3.0], [1.0, -3.0]],
			22.0 / 3.0,
		),
	] {
		edits.push(GraphsEdit::AddMeasure(Measure {
			id: 0,
			kind,
			graphs: graphs.into_iter().map(Into::into).collect(),
			points,
			value,
			at: [0.0, -3.0],
		}));
	}
	for (name, text, form) in [
		("e1", "(x-1)^2/5^2+(y-2)^2/3^2=1", "ellip_center(1,5,2,3)"),
		("e2", "(x-6)^2+(y-5)^2=1^2", "cir_center(6,5,1)"),
	] {
		edits.push(GraphsEdit::SetEquation {
			name: name.into(),
			relation: body(text),
			form: form.into(),
		});
	}
	let none = || (Vec::new(), None);
	for (graph, part, points, (equations, value)) in [
		("e1", ConicPart::Center, vec![[1.0, 2.0]], none()),
		("e1", ConicPart::Vertices, vec![[6.0, 2.0], [-4.0, 2.0]], none()),
		("e1", ConicPart::Foci, vec![[5.0, 2.0], [-3.0, 2.0]], none()),
		("f1", ConicPart::Vertices, vec![[0.0, -4.0]], none()),
		("f1", ConicPart::Foci, vec![[0.0, -3.75]], none()),
		(
			"e1",
			ConicPart::Axes,
			Vec::new(),
			(vec![("y=2", [-8.0, 2.0]), ("x=1", [1.0, 6.0])], None),
		),
		(
			"f1",
			ConicPart::Directrix,
			Vec::new(),
			(vec![("y=\u{2212}17/4", [-8.0, -4.25])], None),
		),
		(
			"f1",
			ConicPart::LatusRectum,
			vec![[0.5, -3.75], [-0.5, -3.75]],
			(vec![("1 u", [0.0, -3.75])], None),
		),
		(
			"e2",
			ConicPart::Radius,
			vec![[0.0, -1.0]],
			(Vec::new(), Some((1.0, [6.0, 4.0]))),
		),
		(
			"e1",
			ConicPart::Eccentricity,
			Vec::new(),
			(Vec::new(), Some((0.8, [1.0, 1.0]))),
		),
	] {
		edits.push(GraphsEdit::AddConic(ConicMark {
			id: 0,
			graph: graph.into(),
			part,
			points,
			equations: equations.into_iter().map(|(t, at)| (t.to_owned(), at)).collect(),
			value,
		}));
	}
	for edit in edits {
		let what = format!("{edit:?}");
		doc.apply(Edit::Graphs { pane: PANE, edit })
			.unwrap_or_else(|e| panic!("{what}: {e}"));
	}
	let page = |doc: &Document| Geometry::of(&doc.pane(PANE).expect("a pane")).expect("a page");
	let graphs: Vec<u32> = page(&doc)
		.objects
		.iter()
		.filter(|o| o.class == "graph")
		.map(|o| o.id)
		.collect();
	let mut draw = |edit: GeometryEdit| {
		let what = format!("{edit:?}");
		doc.apply(Edit::Geometry { pane: PANE, edit })
			.unwrap_or_else(|e| panic!("{what}: {e}"));
		page(&doc).objects.iter().map(|o| o.id).max().expect("an object")
	};
	let at = [[10.0, 40.0], [20.0, 50.0], [30.0, 45.0]];
	let [a, b, c] = at.map(|at| draw(GeometryEdit::AddPoint { at }));
	for (kind, parents) in [(Construct::Triangle, vec![a, b, c]), (Construct::Circle, vec![a, b])] {
		draw(GeometryEdit::Add { kind, parents });
	}
	let side = draw(GeometryEdit::Add {
		kind: Construct::Segment,
		parents: vec![a, b],
	});
	let [middle, straight] = [Construct::Midpoint, Construct::Line];
	draw(GeometryEdit::Add {
		kind: middle,
		parents: vec![side],
	});
	let line = draw(GeometryEdit::Add {
		kind: straight,
		parents: vec![b, c],
	});
	for (kind, of) in [
		(Measurement::Length, vec![side]),
		(Measurement::Length, vec![a, c]),
		(Measurement::Angle, vec![a, b, c]),
	] {
		draw(GeometryEdit::Measure { kind, of, at: None });
	}
	draw(GeometryEdit::AddCoordinates { of: a, at: at[1] });
	draw(GeometryEdit::AddCoordinates { of: line, at: at[1] });
	let on = graphs[0];
	draw(GeometryEdit::AddPointOn { on, at: at[1] });
	draw(GeometryEdit::AddTangent { on, at: at[1] });
	draw(GeometryEdit::AddIntersection { a: on, b: graphs[1] });
	draw(GeometryEdit::AddRectangle { a, b, at: at[2] });
	draw(GeometryEdit::AddRegularPolygon {
		centre: a,
		vertex: b,
		sides: 5,
		step: 1,
	});
	let back = Document::open(&doc.save().expect("saves")).expect("opens");
	let xml = back.problem(0).expect("a problem").element().to_xml();
	let found = points(&xml);
	let place = ["aloc", "xx", "xy", "qy", "qr", "lbl"];
	for (made, object) in &found {
		let conic = matches!(made.as_str(), "conic_ctr" | "conic_vertices" | "conic_foci");
		let unused = object.contains("<gg:x>0</gg:x><gg:y>0</gg:y>");
		let fields: Vec<&str> = object.split("<gg:").filter_map(|t| t.split('>').next()).collect();
		assert_eq!(
			fields.windows(6).any(|w| w == place),
			conic && !unused,
			"{made}: {object}"
		);
	}
	let count = |made: &str| found.iter().filter(|f| f.0 == made).count();
	assert_eq!(["conic_ctr", "conic_vertices", "conic_foci"].map(count), [1, 4, 4]);
	for made in [
		"vx_subl",
		"pton_axes",
		"pton_g",
		"pton_a",
		"pgrng",
		"pggrng",
		"pts_gg",
		"midpt_s",
	] {
		assert!(count(made) > 0, "{made}");
	}
	let of = |made: &str| found.iter().find(|f| f.0 == made).expect("a point").1;
	assert_eq!(content(of("conic_ctr"), "xx"), Some("1"));
	assert_eq!(content(of("conic_ctr"), "xy"), Some("2"));
}
