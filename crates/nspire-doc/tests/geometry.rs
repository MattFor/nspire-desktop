//! The figure of a Graphs & Geometry page: TI's construction read as objects built on their parents, and the
//! edits that add, move, name and delete them as TI writes them. With `NSPIRE_DOC_CORPUS` set, every Graphs &
//! Geometry page of the corpus reads and an added point undoes to the original bytes.
//!
//! With `NSPIRE_TI_SAMPLES=DIR` the documents are also written there, to open in TI's software.

use nspire_doc::apps::{
	App, CONDITION_COLOURS, Conditions, Construct, FigObject, Geometry, GeometryEdit, GraphsEdit, Measurement,
	TransferValue, Transform,
};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{AppKind, Document, Edit, NewApp, PageId, PaneId};
use nspire_geo::{Conic, Pt, Shape};
use nspire_math::format::DisplayDigits;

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

/// The page's objects of one constructor.
fn find(doc: &Document, ctor: &str) -> Vec<FigObject> {
	let mut objects = page(doc).objects;
	objects.retain(|o| o.constructor == ctor);
	objects
}

fn keep(doc: &Document, name: &str) {
	if let Some(dir) = std::env::var_os("NSPIRE_TI_SAMPLES") {
		let path = std::path::Path::new(&dir).join(format!("{name}.tns"));
		std::fs::write(&path, doc.save().expect("saves")).expect("sample written");
	}
}

/// A page of `objects` whose angles are in unit `angle` (1 radian, 2 degree, 3 gradian).
fn figure_of(angle: u8, objects: Vec<FigObject>) -> Geometry {
	let mut g = Geometry::default();
	g.angle = angle;
	g.objects = objects;
	g
}

fn point_at(doc: &Document, id: u32) -> Pt {
	let g = page(doc);
	let (fig, ti) = g.figure();
	let i = ti.iter().position(|&t| t == id).expect("in the figure");
	match fig.shapes()[i] {
		Some(Shape::Point(p)) => p,
		ref s => panic!("{id} is {s:?}"),
	}
}

/// Actions ▸ Redefine: a free point goes onto a segment made after it, with the segment built on it behind both; it
/// comes free again, and onto another point, which takes its place. What is built on a point cannot carry it.
#[test]
fn a_point_is_redefined_onto_an_object_and_onto_a_point() {
	let mut doc = Document::new(NewApp::Geometry);
	let point = |doc: &mut Document, x: f64, y: f64| edit(doc, GeometryEdit::AddPoint { at: [x, y] });
	let segment = |doc: &mut Document, a: u32, b: u32| {
		edit(
			doc,
			GeometryEdit::Add {
				kind: Construct::Segment,
				parents: vec![a, b],
			},
		)
	};
	let (p, q) = (point(&mut doc, 40.0, 50.0), point(&mut doc, 40.0, 55.0));
	let own = segment(&mut doc, p, q);
	edit(
		&mut doc,
		GeometryEdit::Rename {
			id: p,
			name: "P".into(),
		},
	);
	let (a, b) = (point(&mut doc, 44.0, 44.0), point(&mut doc, 52.0, 44.0));
	let on = segment(&mut doc, a, b);
	let redefine = |point: u32, on: Option<u32>, at: [f64; 2]| Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Redefine { point, on, at },
	};
	let refused = doc.apply(redefine(p, Some(own), [40.0, 52.0]));
	assert!(refused.is_err(), "a point rests on its own segment");
	doc.apply(redefine(p, Some(on), [46.0, 45.0])).expect("redefines");
	let moved = &find(&doc, "pton_l")[0];
	assert_eq!(moved.parents, [on]);
	assert_eq!(point_at(&doc, moved.id), Pt::new(46.0, 44.0));
	assert_eq!(moved.at, Some([46.0, 44.0]));
	// The segment and the name follow it, behind the segment that carries it now.
	assert_eq!(
		find(&doc, "seg_pp")
			.iter()
			.map(|s| s.parents.clone())
			.collect::<Vec<_>>(),
		[vec![a, b], vec![moved.id, q]]
	);
	assert_eq!(find(&doc, "lbl_p")[0].parents, [moved.id]);
	let ids: Vec<u32> = page(&doc).objects.iter().map(|o| o.id).collect();
	assert!(ids.windows(2).all(|w| w[0] < w[1]), "{ids:?}");
	edit(&mut doc, GeometryEdit::Move(vec![(b, [52.0, 52.0])]));
	assert_eq!(point_at(&doc, moved.id), Pt::new(46.0, 46.0));

	doc.apply(redefine(moved.id, None, [41.0, 57.0])).expect("comes free");
	let free = find(&doc, "point_");
	let last = free.last().expect("a free point");
	assert_eq!((last.at, last.parents.len()), (Some([41.0, 57.0]), 0));
	let before = page(&doc).objects.len();
	doc.apply(redefine(last.id, Some(a), [44.0, 44.0])).expect("merges");
	assert_eq!(page(&doc).objects.len(), before - 2, "the point and its name are gone");
	assert_eq!(find(&doc, "seg_pp")[1].parents, [a, q]);
	assert!(
		doc.apply(redefine(a, Some(q), [40.0, 55.0])).is_err(),
		"a segment with one end"
	);
	for _ in 0..4 {
		doc.undo();
	}
	assert_eq!(find(&doc, "seg_pp")[0].parents, [p, q]);
}

/// The midpoint of two points follows both.
#[test]
fn a_midpoint_of_two_points_is_tis_form() {
	let (mut doc, [a, b, ..]) = triangle();
	edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::MidpointOfTwo,
			parents: vec![a, b],
		},
	);
	let middle = page(&doc).objects.into_iter().find(|o| o.constructor == "midpt_pp");
	let middle = middle.expect("a midpoint");
	assert_eq!((middle.class.as_str(), middle.parents), ("point", vec![a, b]));
	let half = |doc: &Document| (point_at(doc, a) + point_at(doc, b)) * 0.5;
	assert!(point_at(&doc, middle.id).dist(half(&doc)) < 1e-9);
	edit(&mut doc, GeometryEdit::Move(vec![(a, [40.0, 41.0])]));
	assert!(point_at(&doc, middle.id).dist(half(&doc)) < 1e-9);
}

/// A triangle's side is a segment for the tools that take one, and two points have a perpendicular bisector.
#[test]
fn sides_of_a_triangle_and_two_points_are_built_on() {
	let (mut doc, [a, b, c, ..]) = triangle();
	let on = |doc: &mut Document, kind: Construct, parents: Vec<u32>| {
		edit(doc, GeometryEdit::Add { kind, parents });
	};
	on(&mut doc, Construct::Triangle, vec![a, b, c]);
	let of = find(&doc, "triangle_ppp")[0].id;
	edit(&mut doc, GeometryEdit::AddSide { of, index: 1 });
	let side = find(&doc, "side_pol").remove(0);
	assert_eq!((side.class.as_str(), &side.parents[..]), ("segment", &[of][..]));
	assert_eq!(side.param("i"), Some(1.0));
	on(&mut doc, Construct::Midpoint, vec![side.id]);
	on(&mut doc, Construct::PerpBisector, vec![side.id]);
	on(&mut doc, Construct::PerpBisectorOfTwo, vec![b, c]);
	assert_eq!(find(&doc, "perpbis_pp")[0].parents, [b, c]);
	edit(&mut doc, GeometryEdit::Move(vec![(c, [40.0, 41.0])]));
	let half = (point_at(&doc, b) + point_at(&doc, c)) * 0.5;
	let middle = find(&doc, "midpt_s")[0].id;
	assert!(point_at(&doc, middle).dist(half) < 1e-9);
	let (fig, ti) = page(&doc).figure();
	let line = |ctor: &str| {
		let id = find(&doc, ctor)[0].id;
		fig.shapes()[ti.iter().position(|&t| t == id).expect("in the figure")].clone()
	};
	assert_eq!(line("perpbis_s"), line("perpbis_pp"));
	let past = doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::AddSide { of, index: 3 },
	});
	assert!(past.is_err(), "a triangle has three sides");
}

/// The place of a point on a triangle, an arc and an ellipse is the number TI 6.3 stores.
#[test]
fn points_on_polygons_arcs_and_ellipses_are_tis_forms() {
	let mut doc = Document::new(NewApp::Geometry);
	let shape = |doc: &mut Document, kind: Construct, at: [[f64; 2]; 3]| {
		let parents = at.map(|at| edit(doc, GeometryEdit::AddPoint { at })).to_vec();
		edit(doc, GeometryEdit::Add { kind, parents })
	};
	let triangle = [
		[43.5853773584906, 40.4536163522013],
		[50.0256289308176, 40.4536163522013],
		[46.8055031446541, 45.9882075471698],
	];
	let arc = [
		[59.987893081761, 50.8183962264151],
		[62.1011006289308, 52.4284591194969],
		[63.7772047166467, 50.419500469068],
	];
	let ellipse = [
		[61.2960691823899, 57.2586477987421],
		[64.4155660377358, 57.2586477987421],
		[62.8055031446541, 59.1705974842767],
	];
	for (kind, corners, at, ctor, t) in [
		(Construct::Triangle, triangle, [46.8055031446541, 40.4], "pton_pol", 0.5),
		(
			Construct::Arc,
			arc,
			[63.0420408094529, 52.0422685413365],
			"pton_arc",
			0.6816275462139,
		),
		(
			Construct::Ellipse,
			ellipse,
			[62.8070442914349, 55.3466741315499],
			"pton_gco",
			1.01996335838,
		),
	] {
		let on = shape(&mut doc, kind, corners);
		let id = edit(&mut doc, GeometryEdit::AddPointOn { on, at });
		let point = find(&doc, ctor).remove(0);
		assert_eq!((point.id, &point.parents[..]), (id, &[on][..]));
		let stored = point.param("t").expect("its place");
		assert!((stored - t).abs() < 1e-3, "{ctor}: {stored} is not {t}");
		assert!(point_at(&doc, id).dist(Pt::new(at[0], at[1])) < 0.1);
	}
	// Dragged, it goes to another side; dragged with its triangle, it keeps its place there.
	let id = find(&doc, "pton_pol")[0].id;
	edit(&mut doc, GeometryEdit::Move(vec![(id, [49.0, 43.5])]));
	let t = find(&doc, "pton_pol")[0].param("t").expect("its place");
	assert!((1.0..2.0).contains(&t), "{t}");
}

/// A name and a measurement's text are dragged: they keep the new distance from their object.
#[test]
fn a_dragged_text_goes_with_its_object() {
	let (mut doc, [a, b, _, s, _]) = triangle();
	edit(
		&mut doc,
		GeometryEdit::Rename {
			id: a,
			name: "A".into(),
		},
	);
	edit(
		&mut doc,
		GeometryEdit::Measure {
			kind: Measurement::Length,
			of: vec![s],
			at: Some([44.0, 31.0]),
		},
	);
	let name = find(&doc, "lbl_p")[0].id;
	let text = find(&doc, "text_").pop().expect("the length").id;
	let place = |doc: &Document, id: u32| page(doc).objects.iter().find(|o| o.id == id).and_then(|o| o.at);
	for id in [name, text] {
		let [x, y] = place(&doc, id).expect("its place");
		edit(&mut doc, GeometryEdit::MoveText { id, by: [2.0, 1.5] });
		assert_eq!(place(&doc, id), Some([x + 2.0, y + 1.5]));
	}
	let mut without = doc.clone();
	edit(&mut without, GeometryEdit::Delete(vec![name, text]));
	assert!(find(&without, "length_s").is_empty() && find(&without, "lbl_p").is_empty());
	assert!(page(&without).objects.iter().any(|o| o.id == a && o.name.is_none()));
	let before = [name, text].map(|id| place(&doc, id).expect("its place"));
	edit(&mut doc, GeometryEdit::Move(vec![(a, [41.0, 33.0]), (b, [49.0, 33.0])]));
	for (id, [x, y]) in [name, text].into_iter().zip(before) {
		let [u, v] = place(&doc, id).expect("its place");
		assert!(
			(u - x - 1.0).abs() < 1e-9 && (v - y - 3.0).abs() < 1e-9,
			"{id}: {u} {v}"
		);
	}
	let bad = Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::MoveText { id: s, by: [1.0, 1.0] },
	};
	assert!(doc.apply(bad).is_err(), "a segment is no text");
}

/// Actions ▸ Set Conditions: an object shows while its condition holds and takes its colours from numbers, both
/// with the problem's variables.
#[test]
fn conditions_hide_and_colour_an_object() {
	let (mut doc, [a, _, _, s, _]) = triangle();
	let set = |doc: &mut Document, id: u32, when: &str, line: &str| {
		doc.apply(Edit::Geometry {
			pane: PANE,
			edit: GeometryEdit::Conditions {
				id,
				conditions: Conditions {
					show_when: when.into(),
					line: line.into(),
					fill: String::new(),
				},
			},
		})
	};
	let store = |doc: &mut Document, value: &str| {
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new("n", VarKind::Number, value),
		})
		.expect("stores");
	};
	let object = |doc: &Document, id: u32| page(doc).objects.into_iter().find(|o| o.id == id).expect("object");
	set(&mut doc, s, "n>=2 and n<5", "n+3").expect("sets");
	assert!(!object(&doc, s).shown, "n is not there");
	for (value, shown, colour) in [("2", true, 4), ("4.5", true, 7), ("5", false, 7), ("-3", false, 0)] {
		store(&mut doc, value);
		let o = object(&doc, s);
		assert_eq!(o.shown, shown, "n = {value}");
		if colour > 0 {
			assert_eq!(o.colour, Some(CONDITION_COLOURS[colour] ^ 0x01_0000), "n = {value}");
		}
	}
	assert_eq!(object(&doc, s).conditions.show_when, "n≥2 and n<5");
	assert!(set(&mut doc, a, "n>", "").is_err());
	assert!(set(&mut doc, a, "", "seq(k,k,1,9)").is_err());
	set(&mut doc, s, "", "").expect("clears");
	assert!(object(&doc, s).shown);
}

/// A triangle ABC with side AB as a segment, as TI's tools leave it.
fn triangle() -> (Document, [u32; 5]) {
	let mut doc = Document::new(NewApp::Geometry);
	let a = edit(&mut doc, GeometryEdit::AddPoint { at: [40.0, 30.0] });
	let b = edit(&mut doc, GeometryEdit::AddPoint { at: [48.0, 30.0] });
	let c = edit(&mut doc, GeometryEdit::AddPoint { at: [44.0, 36.0] });
	let s = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Segment,
			parents: vec![a, b],
		},
	);
	let t = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Triangle,
			parents: vec![a, b, c],
		},
	);
	(doc, [a, b, c, s, t])
}

#[test]
fn settings_name_points_and_make_triangle_angles_whole() {
	let mut doc = Document::new(NewApp::Geometry);
	for name in ["gg_autolabeling", "gg_integerangles"] {
		let on = Edit::SetSetting {
			name: name.into(),
			value: "1".into(),
		};
		doc.apply(on).expect("sets");
	}
	for at in [[40.0, 30.0], [48.0, 30.5], [44.3, 36.1]] {
		edit(&mut doc, GeometryEdit::AddPoint { at });
	}
	let points = |doc: &Document| -> Vec<(u32, String, [f64; 2])> {
		let g = page(doc);
		let points = g.objects.into_iter().filter(|o| o.class == "point");
		points
			.map(|o| (o.id, o.name.unwrap_or_default(), o.at.expect("a place")))
			.collect()
	};
	let names: Vec<String> = points(&doc).into_iter().map(|p| p.1).collect();
	assert_eq!(names, ["A", "B", "C"]);
	let parents: Vec<u32> = points(&doc).iter().map(|p| p.0).collect();
	let whole = |doc: &Document| {
		let at: Vec<Pt> = points(doc).iter().map(|p| Pt::new(p.2[0], p.2[1])).collect();
		(0..3).all(|k| {
			let (p, q, r) = (at[k], at[(k + 1) % 3], at[(k + 2) % 3]);
			let angle = ((q - p).angle() - (r - p).angle()).to_degrees().rem_euclid(360.0);
			(angle - angle.round()).abs() < 1e-6
		})
	};
	assert!(!whole(&doc));
	let kind = Construct::Triangle;
	edit(
		&mut doc,
		GeometryEdit::Add {
			kind,
			parents: parents.clone(),
		},
	);
	assert!(whole(&doc), "{:?}", points(&doc));
	edit(&mut doc, GeometryEdit::Move(vec![(parents[1], [49.7, 28.2])]));
	assert!(whole(&doc), "{:?}", points(&doc));
	let [x, y] = points(&doc)[1].2;
	assert!((x - 49.7).abs() < 0.3 && (y - 28.2).abs() < 0.3, "{x} {y}");
	assert_eq!(points(&doc).len(), 3);
}

#[test]
fn a_new_page_holds_only_the_analytic_window() {
	let doc = Document::new(NewApp::Geometry);
	let g = page(&doc);
	assert_eq!((g.scale, g.unit.as_str()), (1.0, "cm"));
	assert_eq!(g.view, Some([33.9622641509434, 59.9245283018868]), "TI 6.3's new page");
	assert!(g.scale_bar);
	let graphs = doc.pane(PANE).expect("pane").app();
	assert!(matches!(graphs, Ok(nspire_doc::apps::App::Graphs(ref v)) if v.mode.as_deref() == Some("2")));
	assert_eq!(g.objects.len(), 21);
	let window = |c: &str| nspire_doc::apps::ANALYTIC.contains(&c) || ["label", "number", "text"].contains(&c);
	assert!(g.objects.iter().all(|o| window(&o.class)));
	let axes = &g.objects[0];
	assert_eq!(
		(axes.id, axes.class.as_str(), axes.constructor.as_str()),
		(1, "axes_system", "axes")
	);
	let tick = g
		.objects
		.iter()
		.find(|o| o.constructor == "axistic")
		.expect("tick step");
	assert_eq!(tick.param("ty"), Some(0.0));
	assert!(g.figure().0.is_empty(), "nothing to draw yet");
}

#[test]
fn points_segments_and_triangles_are_tis_objects() {
	let (doc, [a, b, c, s, t]) = triangle();
	assert_eq!(
		[a, b, c, s, t],
		[22, 23, 24, 25, 26],
		"numbered after the 21 analytic objects"
	);
	let g = page(&doc);
	let o = |id: u32| g.objects.iter().find(|o| o.id == id).expect("object").clone();
	assert_eq!((o(a).class.as_str(), o(a).constructor.as_str()), ("point", "point_"));
	assert_eq!(o(a).at, Some([40.0, 30.0]));
	assert_eq!(
		(o(s).constructor.as_str(), o(s).parents.clone()),
		("seg_pp", vec![a, b])
	);
	assert_eq!(
		(o(t).constructor.as_str(), o(t).parents.clone()),
		("triangle_ppp", vec![a, b, c])
	);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	assert!(
		xml.contains("<gg:segment><gg:id>25</gg:id><gg:par>22 23 </gg:par><gg:seg_pp></gg:seg_pp>"),
		"{xml}"
	);
	let (fig, ti) = g.figure();
	assert_eq!(ti, [a, b, c, s, t]);
	assert!(matches!(fig.shapes()[4], Some(Shape::Polygon(ref v)) if v.len() == 3));
	keep(&doc, "zzgeo-rt-triangle");
}

#[test]
fn moving_a_point_moves_what_is_built_on_it_and_its_name() {
	let (mut doc, [a, b, _, s, _]) = triangle();
	edit(
		&mut doc,
		GeometryEdit::Rename {
			id: b,
			name: "B".into(),
		},
	);
	let label = page(&doc)
		.objects
		.iter()
		.find(|o| o.class == "label" && o.parents == [b])
		.expect("label")
		.clone();
	assert_eq!(
		(label.constructor.as_str(), label.text.as_deref()),
		("lbl_p", Some("B"))
	);
	assert_eq!(
		page(&doc)
			.objects
			.iter()
			.find(|o| o.id == b)
			.and_then(|o| o.name.clone()),
		Some("B".into())
	);
	let before = doc.save().expect("saves");
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Move(vec![(b, [50.0, 33.0])]),
	})
	.expect("moves");
	let g = page(&doc);
	assert_eq!(
		g.objects.iter().find(|o| o.id == label.id).and_then(|o| o.at),
		Some([50.0, 33.0])
	);
	let (fig, _) = g.figure();
	assert_eq!(
		fig.shapes()[3],
		Some(Shape::Segment(Pt::new(40.0, 30.0), Pt::new(50.0, 33.0)))
	);
	// Reopened, the move is there; undone, the document is as before.
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert_eq!(point_at(&back, b), Pt::new(50.0, 33.0));
	doc.undo().expect("undoes");
	assert_eq!(doc.save().expect("saves"), before);
	// Only free points move.
	let err = doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Move(vec![(s, [0.0, 0.0])]),
	});
	assert!(err.is_err());
	assert_eq!(point_at(&doc, a), Pt::new(40.0, 30.0));
}

#[test]
fn names_change_and_go() {
	let (mut doc, [a, ..]) = triangle();
	edit(
		&mut doc,
		GeometryEdit::Rename {
			id: a,
			name: "A".into(),
		},
	);
	edit(
		&mut doc,
		GeometryEdit::Rename {
			id: a,
			name: "P₁".into(),
		},
	);
	let labels = |doc: &Document| {
		page(doc)
			.objects
			.iter()
			.filter(|o| o.class == "label" && o.parents == [a])
			.map(|o| o.text.clone().unwrap_or_default())
			.collect::<Vec<_>>()
	};
	assert_eq!(labels(&doc), ["P₁"]);
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Rename {
			id: a,
			name: String::new(),
		},
	})
	.expect("renames");
	assert!(labels(&doc).is_empty());
	let bad = GeometryEdit::Rename {
		id: a,
		name: "A\nB".into(),
	};
	assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
}

#[test]
fn deleting_a_point_takes_what_is_built_on_it() {
	let (mut doc, [a, b, c, s, t]) = triangle();
	edit(
		&mut doc,
		GeometryEdit::Rename {
			id: a,
			name: "A".into(),
		},
	);
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Delete(vec![a]),
	})
	.expect("deletes");
	let ids: Vec<u32> = page(&doc).objects.iter().map(|o| o.id).filter(|&id| id > 21).collect();
	assert_eq!(ids, [b, c]);
	assert!(!ids.contains(&s) && !ids.contains(&t));
}

#[test]
fn a_point_on_a_line_stays_on_it() {
	let (mut doc, [a, b, ..]) = triangle();
	let line = edit(
		&mut doc,
		GeometryEdit::AddLine {
			from: a,
			toward: [48.0, 30.0],
			ray: false,
		},
	);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	assert!(xml.contains(&format!(
		"<gg:line><gg:id>{line}</gg:id><gg:par>{a} </gg:par><gg:line_p><gg:ux>1</gg:ux><gg:uy>0</gg:uy></gg:line_p>\
		<gg:smrt>1</gg:smrt><gg:sm1>\u{2212}0.000001</gg:sm1><gg:sm2>8</gg:sm2>"
	)));
	let p = edit(
		&mut doc,
		GeometryEdit::AddPointOn {
			on: line,
			at: [43.0, 32.0],
		},
	);
	assert_eq!(point_at(&doc, p), Pt::new(43.0, 30.0));
	let on = page(&doc).objects.iter().find(|o| o.id == p).expect("point").clone();
	assert_eq!((on.constructor.as_str(), on.param("t")), ("pton_l", Some(3.0)));
	// The line moves with A and keeps its direction; the point keeps its distance from A.
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Move(vec![(a, [40.0, 33.0]), (b, [40.0, 38.0])]),
	})
	.expect("moves");
	let q = point_at(&doc, p);
	assert!(q.dist(Pt::new(43.0, 33.0)) < 1e-9, "{q:?}");
	assert_eq!(
		page(&doc).objects.iter().find(|o| o.id == p).and_then(|o| o.at),
		Some([43.0, 33.0])
	);
	// Dragged, it slides along the line.
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Move(vec![(p, [45.0, 35.0])]),
	})
	.expect("slides");
	assert!(point_at(&doc, p).dist(Pt::new(45.0, 33.0)) < 1e-9);
	let ray = edit(
		&mut doc,
		GeometryEdit::AddLine {
			from: b,
			toward: [40.0, 40.0],
			ray: true,
		},
	);
	let g = page(&doc);
	let (fig, ti) = g.figure();
	let i = ti.iter().position(|&t| t == ray).expect("in the figure");
	assert_eq!(
		fig.shapes()[i],
		Some(Shape::Ray(Pt::new(40.0, 38.0), Pt::new(40.0, 39.0)))
	);
	keep(&doc, "zzgeo-rt-lines");
}

#[test]
fn edits_refuse_what_ti_cannot_build() {
	let (mut doc, [a, b, _, s, _]) = triangle();
	for bad in [
		GeometryEdit::Add {
			kind: Construct::Segment,
			parents: vec![a],
		},
		GeometryEdit::Add {
			kind: Construct::Segment,
			parents: vec![a, a],
		},
		GeometryEdit::AddCircle { centre: s, radius: 1.0 },
		GeometryEdit::AddCircle { centre: a, radius: 0.0 },
		GeometryEdit::AddLine {
			from: a,
			toward: [40.0, 30.0],
			ray: false,
		},
		GeometryEdit::AddPoint { at: [f64::NAN, 0.0] },
		// TI puts points on segments too (run 3), not on points.
		GeometryEdit::AddPointOn {
			on: a,
			at: [44.0, 30.0],
		},
		GeometryEdit::Delete(vec![999]),
		// The axes take no name.
		GeometryEdit::Rename {
			id: 1,
			name: "t".into(),
		},
	] {
		let before = doc.save().expect("saves");
		assert!(
			doc.apply(Edit::Geometry {
				pane: PANE,
				edit: bad.clone()
			})
			.is_err(),
			"{bad:?}"
		);
		assert_eq!(doc.save().expect("saves"), before, "{bad:?} changed nothing");
	}
	assert_eq!(point_at(&doc, b), Pt::new(48.0, 30.0));
}

#[test]
fn corpus_figures_read_and_undo_to_the_original() {
	let Some(dirs) = std::env::var_os("NSPIRE_DOC_CORPUS") else {
		eprintln!("skipped: set NSPIRE_DOC_CORPUS to folders of .tns documents");
		return;
	};
	let mut files = Vec::new();
	let mut todo: Vec<_> = std::env::split_paths(&dirs).collect();
	while let Some(d) = todo.pop() {
		for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
			let p = e.path();
			if p.is_dir() {
				todo.push(p);
			} else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("tns")) {
				files.push(p);
			}
		}
	}
	let mut panes = 0;
	for f in files {
		let data = std::fs::read(&f).expect("readable");
		let Ok(mut doc) = Document::open(&data) else { continue };
		let ids: Vec<PaneId> = doc
			.problems()
			.flat_map(|p| {
				p.pages()
					.flat_map(|g| g.panes().map(|w| w.id()).collect::<Vec<_>>())
					.collect::<Vec<_>>()
			})
			.collect();
		for id in ids {
			let pane = doc.pane(id).expect("pane");
			if pane.kind() != AppKind::Graphs {
				continue;
			}
			let g = Geometry::of(&pane).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
			let n = pane.element().to_xml().matches("<gg:id>").count();
			assert_eq!(g.objects.len(), n, "{}: every object read", f.display());
			assert!(
				g.objects.windows(2).all(|w| w[0].id < w[1].id),
				"{}: ids ascend",
				f.display()
			);
			let (_, ti) = g.figure();
			assert!(ti.windows(2).all(|w| w[0] < w[1]));
			doc.apply(Edit::Geometry {
				pane: id,
				edit: GeometryEdit::AddPoint { at: [40.0, 30.0] },
			})
			.unwrap_or_else(|e| panic!("{}: {e}", f.display()));
			doc.undo().expect("undoes");
			assert_eq!(
				doc.save().expect("saves"),
				data,
				"{}: undo restores the bytes",
				f.display()
			);
			panes += 1;
		}
	}
	eprintln!("{panes} Graphs & Geometry panes");
}

#[test]
fn constructions_are_written_as_ti_writes_them_and_follow_a_move() {
	let (mut doc, [a, b, c, s, _]) = triangle();
	let add = |doc: &mut Document, kind: Construct, parents: Vec<u32>| edit(doc, GeometryEdit::Add { kind, parents });
	let perp = add(&mut doc, Construct::Perpendicular, vec![s, c]);
	let para = add(&mut doc, Construct::Parallel, vec![perp, a]);
	let bis = add(&mut doc, Construct::PerpBisector, vec![s]);
	let ang = add(&mut doc, Construct::AngleBisector, vec![b, a, c]);
	let mid = add(&mut doc, Construct::Midpoint, vec![s]);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	// TI 6.3's forms (run 2 of 2026-12-05).
	let line = |id: u32, par: &str, ctor: &str| {
		format!(
			"<gg:line><gg:id>{id}</gg:id><gg:par>{par}</gg:par><gg:{ctor}></gg:{ctor}><gg:smrt>1</gg:smrt>\
			<gg:sm1>\u{2212}6.000001</gg:sm1><gg:sm2>6.000001</gg:sm2><gg:alco>65536</gg:alco><gg:acst>0</gg:acst>\
			<gg:apst>0</gg:apst><gg:apth>0</gg:apth><gg:asho>1</gg:asho><gg:ales>0</gg:ales><gg:lbl></gg:lbl><gg:stat>0</gg:stat>"
		)
	};
	for want in [
		line(perp, &format!("{s} {c} "), "perpline_lp"),
		line(para, &format!("{perp} {a} "), "paraline_lp"),
		line(bis, &format!("{s} "), "perpbis_s"),
		line(ang, &format!("{b} {a} {c} "), "anglebis_ppp"),
		format!(
			"<gg:point><gg:id>{mid}</gg:id><gg:par>{s} </gg:par><gg:midpt_s></gg:midpt_s><gg:x>44</gg:x><gg:y>30</gg:y>"
		),
	] {
		assert!(xml.contains(&want), "{want}\n{xml}");
	}
	keep(&doc, "zzgeo-rt-constructions");
	// B moves: the midpoint's cached place follows, and so does every line.
	edit(&mut doc, GeometryEdit::Move(vec![(b, [48.0, 34.0])]));
	assert_eq!(
		page(&doc).objects.iter().find(|o| o.id == mid).and_then(|o| o.at),
		Some([44.0, 32.0])
	);
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let g = page(&back);
	let (fig, ti) = g.figure();
	assert_eq!(ti.len(), 10, "every object is in the figure");
	let shape = |id: u32| fig.shapes()[ti.iter().position(|&t| t == id).expect("in the figure")].clone();
	let Some(Shape::Line(p, q)) = shape(perp) else {
		panic!("{:?}", shape(perp))
	};
	assert!(p.dist(Pt::new(44.0, 36.0)) < 1e-9 && (q - p).dot(Pt::new(8.0, 4.0)).abs() < 1e-9);
	assert!(matches!(shape(bis), Some(Shape::Line(m, _)) if m.dist(Pt::new(44.0, 32.0)) < 1e-9));
	// The tools take only what TI's do.
	for (kind, parents) in [
		(Construct::Perpendicular, vec![a, c]),
		(Construct::Midpoint, vec![perp]),
		(Construct::PerpBisector, vec![a]),
		(Construct::AngleBisector, vec![a, a, c]),
		(Construct::Parallel, vec![s]),
	] {
		let before = doc.save().expect("saves");
		assert!(
			doc.apply(Edit::Geometry {
				pane: PANE,
				edit: GeometryEdit::Add { kind, parents }
			})
			.is_err()
		);
		assert_eq!(doc.save().expect("saves"), before);
	}
}

#[test]
fn measurements_are_tis_numbers_and_texts_and_follow_a_move() {
	let (mut doc, [a, b, c, s, _]) = triangle();
	let measure = |doc: &mut Document, kind: Measurement, of: Vec<u32>, at: Option<[f64; 2]>| {
		edit(doc, GeometryEdit::Measure { kind, of, at })
	};
	let text_of = |doc: &Document, id: u32| {
		let g = page(doc);
		let o = g.objects.iter().find(|o| o.id == id).expect("text").clone();
		(o.text.unwrap_or_default(), o.at)
	};
	let length = measure(&mut doc, Measurement::Length, vec![s], Some([47.0, 32.0]));
	let circle = edit(&mut doc, GeometryEdit::AddCircle { centre: c, radius: 2.0 });
	let area = measure(&mut doc, Measurement::Area, vec![circle], Some([44.0, 39.0]));
	let line = edit(
		&mut doc,
		GeometryEdit::AddLine {
			from: a,
			toward: [44.0, 33.0],
			ray: false,
		},
	);
	let slope = measure(&mut doc, Measurement::Slope, vec![line], Some([42.0, 33.0]));
	let arc = measure(&mut doc, Measurement::Angle, vec![b, a, c], None);
	let angle = arc - 1;
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	// TI 6.3's forms (run 2 of 2026-12-05).
	for want in [
		format!(
			"<gg:number><gg:id>{}</gg:id><gg:par>{s} </gg:par><gg:length_s><gg:untx>0</gg:untx><gg:unty>0</gg:unty></gg:length_s>\
			<gg:num>8</gg:num><gg:cpr>0</gg:cpr><gg:anst>0</gg:anst><gg:apre>4</gg:apre><gg:aloc>0</gg:aloc><gg:asho>1</gg:asho>\
			<gg:acol>0</gg:acol><gg:tge></gg:tge><gg:anfc>1</gg:anfc><gg:lbl></gg:lbl><gg:stat>16</gg:stat>",
			length - 1
		),
		format!(
			"<gg:text><gg:id>{length}</gg:id><gg:par>{} </gg:par><gg:text_><gg:dx>0</gg:dx><gg:dy>2</gg:dy><gg:t>0.875</gg:t>\
			</gg:text_><gg:chrs>1 1 1 0 0 1 8 cm\n</gg:chrs><gg:deta>1</gg:deta><gg:atta>1</gg:atta><gg:x>47</gg:x><gg:y>32</gg:y>",
			length - 1
		),
		format!(
			"<gg:number><gg:id>{}</gg:id><gg:par>{b} {a} {c} </gg:par><gg:angle_ppp></gg:angle_ppp>",
			arc - 2
		),
		format!(
			"<gg:circle_arc><gg:id>{arc}</gg:id><gg:par>{} </gg:par><gg:arcofa></gg:arcofa><gg:alco>65536</gg:alco>\
			<gg:apst>1</gg:apst><gg:apth>0</gg:apth><gg:asho>1</gg:asho><gg:lbl></gg:lbl><gg:stat>0</gg:stat>",
			arc - 2
		),
	] {
		assert!(xml.contains(&want), "{want}\n{xml}");
	}
	assert_eq!(text_of(&doc, area).0, "12.57 cm\u{b2}");
	assert_eq!(text_of(&doc, slope).0, "0.75");
	// The angle's text sits by the start of its mark: A plus 0.9 along AB, then TI's offset of −0.4.
	assert_eq!(text_of(&doc, angle), ("56.31\u{b0}".into(), Some([40.5, 30.0])));
	let g = page(&doc);
	let (fig, ti) = g.figure();
	let mark = fig.shapes()[ti.iter().position(|&t| t == arc).expect("the mark is drawn")].clone();
	assert!(matches!(mark, Some(Shape::Arc { radius, start, .. }) if radius == 0.9 && start == 0.0));
	keep(&doc, "zzgeo-rt-measurements");
	// B moves: numbers, texts and their places follow.
	edit(&mut doc, GeometryEdit::Move(vec![(b, [48.0, 34.0])]));
	assert_eq!(text_of(&doc, length), ("8.944 cm".into(), Some([47.0, 35.5])));
	let num = page(&doc)
		.objects
		.iter()
		.find(|o| o.id == length - 1)
		.and_then(|o| o.value);
	assert!(num.is_some_and(|v| (v - 80f64.sqrt()).abs() < 1e-12), "{num:?}");
	assert_eq!(text_of(&doc, angle).0, "29.74\u{b0}");
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert_eq!(text_of(&back, length).0, "8.944 cm");
	// Deleting A takes the measurements built on it.
	edit(&mut doc, GeometryEdit::Delete(vec![a]));
	let left: Vec<u32> = page(&doc).objects.iter().map(|o| o.id).collect();
	assert!(
		![length, angle, arc, slope].iter().any(|id| left.contains(id)),
		"{left:?}"
	);
	assert!(left.contains(&area));
	// What a tool cannot measure is refused and changes nothing.
	let (mut doc, [a, _, c, s, _]) = triangle();
	let vertical = edit(
		&mut doc,
		GeometryEdit::AddLine {
			from: a,
			toward: [40.0, 35.0],
			ray: false,
		},
	);
	for (kind, of) in [
		(Measurement::Length, vec![vertical]),
		(Measurement::Length, vec![a, s]),
		(Measurement::Area, vec![s]),
		(Measurement::Area, vec![a]),
		(Measurement::Angle, vec![a, a, c]),
		(Measurement::Slope, vec![vertical]),
		(Measurement::Length, vec![s, s]),
	] {
		let before = doc.save().expect("saves");
		let bad = GeometryEdit::Measure { kind, of, at: None };
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
		assert_eq!(doc.save().expect("saves"), before);
	}
}

/// Measurements in a foreign file: cycles, wrong parents, a mark on a number that is no angle, a NaN value. None
/// panics, none is worked out from what it cannot measure, and a drag never saves a NaN.
#[test]
fn hostile_measurements_stay_as_saved() {
	let o = |id: u32, class: &str, ctor: &str, parents: &[u32], value: Option<f64>, text: Option<&str>| FigObject {
		id,
		class: class.into(),
		constructor: ctor.into(),
		parents: parents.to_vec(),
		at: (class == "point").then_some([f64::from(id), 1.0]),
		value,
		text: text.map(Into::into),
		shown: true,
		..FigObject::default()
	};
	let g = figure_of(
		2,
		vec![
			o(22, "point", "point_", &[], None, None),
			o(23, "point", "point_", &[], None, None),
			o(24, "segment", "seg_pp", &[22, 23], None, None),
			o(30, "number", "length_s", &[31], Some(1.0), None),
			o(31, "text", "text_", &[30], None, Some("1 cm")),
			o(32, "number", "length_s", &[22], Some(1.0), None),
			o(33, "text", "text_", &[32], None, Some("1 cm")),
			o(34, "number", "angle_ppp", &[22, 23], Some(1.0), None),
			o(35, "text", "text_", &[34], None, Some("1\u{b0}")),
			o(36, "circle_arc", "arcofa", &[32], None, None),
			o(37, "number", "angle_ppp", &[22, 22, 23], Some(1.0), None),
			o(38, "text", "text_", &[37], None, Some("1\u{b0}")),
			o(39, "number", "length_s", &[24], Some(f64::NAN), None),
			o(40, "text", "text_", &[39], None, Some("NaN cm")),
			o(41, "text", "text_", &[], None, Some("hi")),
			o(42, "number", "perim_c", &[24], Some(1.0), None),
			o(43, "text", "text_", &[42], None, Some("1 cm")),
		],
	);
	let (fig, ti) = g.figure();
	assert!(!ti.contains(&36), "a mark needs an angle");
	let texts = g.texts(&fig.shapes(), &ti);
	let ids: Vec<u32> = texts.keys().copied().collect();
	assert_eq!(ids, [40], "only the segment's length is worked out again");
	assert_eq!(texts[&40].0, "1 cm");
	assert!(texts[&40].1.is_finite());
	// A line made vertical keeps its last slope; a segment shrunk to nothing is 0 long. Every number stays finite.
	let (mut doc, [_, b, c, s, _]) = triangle();
	let length = edit(
		&mut doc,
		GeometryEdit::Measure {
			kind: Measurement::Length,
			of: vec![s],
			at: None,
		},
	);
	let parallel = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Parallel,
			parents: vec![s, c],
		},
	);
	let slope = edit(
		&mut doc,
		GeometryEdit::Measure {
			kind: Measurement::Slope,
			of: vec![parallel],
			at: None,
		},
	);
	let text = |doc: &Document, id: u32| {
		page(doc)
			.objects
			.iter()
			.find(|o| o.id == id)
			.and_then(|o| o.text.clone())
	};
	edit(&mut doc, GeometryEdit::Move(vec![(b, [40.0, 34.0])]));
	assert_eq!(text(&doc, length).as_deref(), Some("4 cm"));
	assert_eq!(text(&doc, slope).as_deref(), Some("0"));
	edit(&mut doc, GeometryEdit::Move(vec![(b, [40.0, 30.0])]));
	assert_eq!(text(&doc, length).as_deref(), Some("0 cm"));
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	assert!(!xml.contains("NaN") && !xml.contains("inf"), "{xml}");
}

/// Run 5's forms: two lines or segments cross in one `point_ll`; two circles in a `pts_cc` sequence, the crossing
/// left of the line from the first centre to the second first. Both follow a move; what does not cross is refused.
#[test]
fn crossings_of_lines_and_of_circles_are_tis_forms() {
	let (mut doc, [a, b, c, s, _]) = triangle();
	let d = edit(&mut doc, GeometryEdit::AddPoint { at: [44.0, 26.0] });
	let cd = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Line,
			parents: vec![c, d],
		},
	);
	let x = edit(&mut doc, GeometryEdit::AddIntersection { a: s, b: cd });
	let one = edit(&mut doc, GeometryEdit::AddCircle { centre: a, radius: 5.0 });
	let two = edit(&mut doc, GeometryEdit::AddCircle { centre: b, radius: 5.0 });
	let last = edit(&mut doc, GeometryEdit::AddIntersection { a: one, b: two });
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	for want in [
		format!(
			"<gg:point><gg:id>{x}</gg:id><gg:par>{s} {cd} </gg:par><gg:point_ll></gg:point_ll><gg:x>44</gg:x><gg:y>30</gg:y>\
			<gg:acol>65536</gg:acol><gg:adst>0</gg:adst><gg:ansy>0</gg:ansy><gg:asho>1</gg:asho><gg:aloc>0</gg:aloc><gg:lbl></gg:lbl>\
			<gg:stat>0</gg:stat>"
		),
		format!(
			"<gg:sequence><gg:id>{}</gg:id><gg:par>{one} {two} </gg:par><gg:pts_cc></gg:pts_cc><gg:lbl></gg:lbl><gg:stat>16</gg:stat>",
			last - 2
		),
		format!(
			"<gg:point><gg:id>{}</gg:id><gg:par>{} </gg:par><gg:obj_seq><gg:i>0</gg:i></gg:obj_seq><gg:x>44</gg:x><gg:y>33</gg:y>",
			last - 1,
			last - 2
		),
		format!(
			"<gg:point><gg:id>{last}</gg:id><gg:par>{} </gg:par><gg:obj_seq><gg:i>1</gg:i></gg:obj_seq><gg:x>44</gg:x><gg:y>27</gg:y>",
			last - 2
		),
	] {
		assert!(xml.contains(&want), "{want}\n{xml}");
	}
	keep(&doc, "zzgeo-rt-crossings");
	// D moves right: the lines' crossing follows; B moves: so do the circles'.
	edit(&mut doc, GeometryEdit::Move(vec![(d, [47.0, 26.0]), (b, [46.0, 30.0])]));
	assert!(point_at(&doc, x).dist(Pt::new(45.8, 30.0)) < 1e-9);
	assert_eq!(point_at(&doc, last - 1), Pt::new(43.0, 34.0));
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert!([x, last - 1, last].iter().all(|id| page(&back).figure().1.contains(id)));
	// Parallel lines, segments that miss each other, a circle with itself: refused, nothing changes.
	let parallel = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Parallel,
			parents: vec![s, c],
		},
	);
	let e = edit(&mut doc, GeometryEdit::AddPoint { at: [60.0, 40.0] });
	let ce = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Segment,
			parents: vec![c, e],
		},
	);
	let before = doc.save().expect("saves");
	for (a, b) in [(s, parallel), (ce, s), (one, one), (a, one)] {
		let bad = GeometryEdit::AddIntersection { a, b };
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err(), "{a} {b}");
	}
	assert_eq!(doc.save().expect("saves"), before);
}

/// Run 5: TI's `{15/2}` star (`pol_reg` `s 15 r 2`) puts its corner points where TI saved them.
#[test]
fn star_polygons_put_corners_where_ti_does() {
	let o = |id: u32, ctor: &str, parents: &[u32], params: &[(&str, &str)], at: Option<[f64; 2]>| FigObject {
		id,
		class: if ctor == "pol_reg" { "polygon" } else { "point" }.into(),
		constructor: ctor.into(),
		parents: parents.to_vec(),
		params: params.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(),
		at,
		shown: true,
		..FigObject::default()
	};
	let g = figure_of(
		2,
		vec![
			o(61, "point_", &[], &[], Some([62.440251572327, 41.3081761006289])),
			o(62, "point_", &[], &[], Some([64.0503144654088, 41.3081761006289])),
			o(63, "pol_reg", &[61, 62], &[("s", "15"), ("r", "2")], None),
			o(64, "vx_pol", &[63], &[("i", "1")], None),
			o(77, "vx_pol", &[63], &[("i", "14")], None),
		],
	);
	let (fig, ti) = g.figure();
	let at = |id: u32| match fig.shapes()[ti.iter().position(|&t| t == id).expect("drawn")] {
		Some(Shape::Point(p)) => p,
		ref s => panic!("{s:?}"),
	};
	for (id, want) in [
		(64, Pt::new(63.5175939322507, 40.1116661929421)),
		(77, Pt::new(63.5175939322507, 42.5046860083158)),
	] {
		assert!(at(id).dist(want) < 1e-9, "{id}: {:?}", at(id));
	}
}

/// Run 5: Directed Angle turns counter-clockwise from the first arm, 0° to 360°; its mark is a green
/// `dirangle_ca`. Both follow a move.
#[test]
fn directed_angles_are_tis_forms_and_follow() {
	let (mut doc, [a, b, c, _, _]) = triangle();
	let measure = |doc: &mut Document, of: Vec<u32>| {
		edit(
			doc,
			GeometryEdit::Measure {
				kind: Measurement::DirAngle,
				of,
				at: None,
			},
		)
	};
	let up = measure(&mut doc, vec![b, a, c]);
	let down = measure(&mut doc, vec![c, a, b]);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	for want in [
		format!(
			"<gg:number><gg:id>{}</gg:id><gg:par>{b} {a} {c} </gg:par><gg:dirangle_ppp><gg:dira>0</gg:dira>\
			<gg:ckws>16646144</gg:ckws><gg:ctcw>98304</gg:ctcw></gg:dirangle_ppp><gg:num>56.3099324740202</gg:num>",
			up - 2
		),
		format!(
			"<gg:circle_arc><gg:id>{up}</gg:id><gg:par>{} </gg:par><gg:dirangle_ca></gg:dirangle_ca><gg:alco>98304</gg:alco>\
			<gg:apst>0</gg:apst><gg:apth>0</gg:apth><gg:asho>1</gg:asho>",
			up - 2
		),
	] {
		assert!(xml.contains(&want), "{want}\n{xml}");
	}
	let text = |doc: &Document, id: u32| {
		page(doc)
			.objects
			.iter()
			.find(|o| o.id == id)
			.and_then(|o| o.text.clone())
	};
	assert_eq!(text(&doc, up - 1).as_deref(), Some("56.31\u{b0}"));
	assert_eq!(text(&doc, down - 1).as_deref(), Some("303.7\u{b0}"));
	let g = page(&doc);
	let (fig, ti) = g.figure();
	let mark = fig.shapes()[ti.iter().position(|&t| t == down).expect("the mark is drawn")].clone();
	assert!(matches!(mark, Some(Shape::Arc { sweep, .. }) if (sweep.to_degrees() - 303.69).abs() < 0.01));
	// C below AB: the first turns past 180°.
	edit(&mut doc, GeometryEdit::Move(vec![(c, [44.0, 24.0])]));
	assert_eq!(text(&doc, up - 1).as_deref(), Some("303.7\u{b0}"));
	assert_eq!(text(&doc, down - 1).as_deref(), Some("56.31\u{b0}"));
}

/// Run 4's form: Regular Polygon names the centre and the corner, `s` and `r` 1, and its other corners are `vx_pol`
/// points numbered clockwise; they follow the corner.
#[test]
fn regular_polygons_are_tis_forms_and_follow() {
	let (mut doc, [a, b, _, s, _]) = triangle();
	let last = edit(
		&mut doc,
		GeometryEdit::AddRegularPolygon {
			centre: a,
			vertex: b,
			sides: 6,
			step: 1,
		},
	);
	let hex = last - 5;
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	for want in [
		format!(
			"<gg:polygon><gg:id>{hex}</gg:id><gg:par>{a} {b} </gg:par><gg:pol_reg><gg:s>6</gg:s><gg:r>1</gg:r></gg:pol_reg>\
			<gg:alco>65536</gg:alco><gg:afco>268435199</gg:afco><gg:apst>0</gg:apst><gg:avst>0</gg:avst><gg:apth>0</gg:apth>\
			<gg:asho>1</gg:asho><gg:lbl></gg:lbl><gg:stat>0</gg:stat>"
		),
		format!(
			"<gg:point><gg:id>{}</gg:id><gg:par>{hex} </gg:par><gg:vx_pol><gg:i>3</gg:i></gg:vx_pol><gg:x>32</gg:x><gg:y>30</gg:y>",
			hex + 3
		),
	] {
		assert!(xml.contains(&want), "{want}\n{xml}");
	}
	assert!(point_at(&doc, hex + 1).dist(Pt::new(44.0, 30.0 - 48f64.sqrt())) < 1e-9);
	keep(&doc, "zzgeo-rt-regular-polygon");
	edit(&mut doc, GeometryEdit::Move(vec![(b, [40.0, 38.0])]));
	assert!(point_at(&doc, hex + 3).dist(Pt::new(40.0, 22.0)) < 1e-9);
	let before = doc.save().expect("saves");
	for (centre, vertex, sides, step) in [
		(a, b, 2, 1),
		(a, b, 1001, 1),
		(a, a, 5, 1),
		(s, b, 5, 1),
		(a, b, 5, 3),
		(a, b, 5, 0),
	] {
		let bad = GeometryEdit::AddRegularPolygon {
			centre,
			vertex,
			sides,
			step,
		};
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
	}
	assert_eq!(doc.save().expect("saves"), before);
	// Run 5's star {15/2}: `r` 2, corner 1 two fifteenths of a turn clockwise from the corner.
	let last = edit(
		&mut doc,
		GeometryEdit::AddRegularPolygon {
			centre: a,
			vertex: b,
			sides: 15,
			step: 2,
		},
	);
	let star = last - 14;
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	assert!(xml.contains("<gg:s>15</gg:s><gg:r>2</gg:r>"), "{xml}");
	let (c, v) = (point_at(&doc, a), point_at(&doc, b));
	let turned = v.rotate(c, -std::f64::consts::TAU * 2.0 / 15.0);
	assert!(point_at(&doc, star + 1).dist(turned) < 1e-9);
}

/// Run 3: Actions ▸ Text writes a `text` on no object, `chrs` type 2, unattached; it reads back where it was put.
#[test]
fn texts_are_tis_free_texts() {
	let (mut doc, _) = triangle();
	let id = edit(
		&mut doc,
		GeometryEdit::AddText {
			at: [50.0, 40.0],
			text: "a < b".into(),
		},
	);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	let want = format!(
		"<gg:text><gg:id>{id}</gg:id><gg:text_><gg:dx>0</gg:dx><gg:dy>0</gg:dy><gg:t>0</gg:t></gg:text_>\
		<gg:chrs>1 1 2 0 0 0 a &lt; b\n</gg:chrs><gg:deta>1</gg:deta><gg:atta>0</gg:atta><gg:x>50</gg:x><gg:y>40</gg:y>"
	);
	assert!(xml.contains(&want), "{want}\n{xml}");
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let g = page(&back);
	let o = g.objects.iter().find(|o| o.id == id).expect("the text");
	assert_eq!((o.text.as_deref(), o.at), (Some("a < b"), Some([50.0, 40.0])));
	let before = doc.save().expect("saves");
	for (at, text) in [([50.0, 40.0], ""), ([50.0, 40.0], "a\nb"), ([f64::NAN, 40.0], "a")] {
		let bad = GeometryEdit::AddText { at, text: text.into() };
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
	}
	assert_eq!(doc.save().expect("saves"), before);
}

/// Run 3's form: Locus names the driving point first, 40 places, `stat` 1024. The path follows its points.
#[test]
fn loci_are_tis_forms_and_follow() {
	let (mut doc, [a, b, ..]) = triangle();
	let circle = edit(&mut doc, GeometryEdit::AddCircle { centre: a, radius: 2.0 });
	let on = edit(
		&mut doc,
		GeometryEdit::AddPointOn {
			on: circle,
			at: [42.0, 30.0],
		},
	);
	let seg = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Segment,
			parents: vec![on, b],
		},
	);
	let mid = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Midpoint,
			parents: vec![seg],
		},
	);
	let locus = edit(
		&mut doc,
		GeometryEdit::AddLocus {
			traced: mid,
			driver: on,
		},
	);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	let want = format!(
		"<gg:polyline><gg:id>{locus}</gg:id><gg:par>{on} {mid} </gg:par><gg:locus_pt><gg:step>0</gg:step><gg:nmpt>40</gg:nmpt>\
		</gg:locus_pt><gg:alco>0</gg:alco><gg:apst>0</gg:apst><gg:apth>0</gg:apth><gg:asho>1</gg:asho><gg:adsc>0</gg:adsc>\
		<gg:adst>2</gg:adst><gg:ansy>2</gg:ansy><gg:lbl></gg:lbl><gg:stat>1024</gg:stat>"
	);
	assert!(xml.contains(&want), "{want}\n{xml}");
	let path = |doc: &Document| {
		let g = page(doc);
		let (fig, ti) = g.figure();
		match fig.shapes()[ti.iter().position(|&t| t == locus).expect("drawn")].clone() {
			Some(Shape::Polygon(v)) => v,
			s => panic!("{s:?}"),
		}
	};
	assert!(
		path(&doc)
			.iter()
			.all(|q| (q.dist(Pt::new(44.0, 30.0)) - 1.0).abs() < 1e-9)
	);
	keep(&doc, "zzgeo-rt-locus");
	edit(&mut doc, GeometryEdit::Move(vec![(b, [48.0, 34.0])]));
	assert!(
		path(&doc)
			.iter()
			.all(|q| (q.dist(Pt::new(44.0, 32.0)) - 1.0).abs() < 1e-9)
	);
	// The segment itself leaves its copies: TI's form names the driving point, the object and the point's path.
	let copies = edit(
		&mut doc,
		GeometryEdit::AddLocus {
			traced: seg,
			driver: on,
		},
	);
	let g = page(&doc);
	let o = g.objects.iter().find(|o| o.id == copies).expect("the locus");
	assert_eq!(
		(o.class.as_str(), o.constructor.as_str(), o.parents[..2].to_vec()),
		("locus", "locus_o", vec![on, seg])
	);
	let (fig, ti) = g.figure();
	let drawn = fig.shapes()[ti.iter().position(|&t| t == copies).expect("drawn")].clone();
	assert!(matches!(&drawn, Some(Shape::Curve(v)) if v.len() == 40), "{drawn:?}");
	let before = doc.save().expect("saves");
	for (traced, driver) in [(mid, a), (on, mid), (mid, mid)] {
		let bad = GeometryEdit::AddLocus { traced, driver };
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
	}
	assert_eq!(doc.save().expect("saves"), before);
}

/// Delete All takes every object but the hidden analytic window; Hide Scale writes `ToolScale/vis`.
#[test]
fn delete_all_keeps_the_window_and_the_scale_bar_toggles() {
	let (mut doc, [a, ..]) = triangle();
	edit(
		&mut doc,
		GeometryEdit::AddText {
			at: [30.0, 60.0],
			text: "note".into(),
		},
	);
	edit(&mut doc, GeometryEdit::AddCircle { centre: a, radius: 2.0 });
	let window: Vec<u32> = (1..=21).collect();
	assert!(page(&doc).objects.len() > window.len());
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::DeleteAll,
	})
	.expect("deletes");
	let left: Vec<u32> = page(&doc).objects.iter().map(|o| o.id).collect();
	assert_eq!(left, window);
	keep(&doc, "zzgeo-rt-delete-all");
	assert!(page(&doc).scale_bar);
	for shown in [false, true] {
		doc.apply(Edit::Geometry {
			pane: PANE,
			edit: GeometryEdit::ScaleBar(shown),
		})
		.expect("toggles");
		assert_eq!(page(&doc).scale_bar, shown);
	}
}

/// A pan moves the visible part's top left corner (`vpx`, `vpy`); the figure stays where it is.
#[test]
fn a_pan_moves_the_view_only() {
	let (mut doc, [a, ..]) = triangle();
	edit(&mut doc, GeometryEdit::Pan([30.0, 62.5]));
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	assert!(
		xml.contains("<gg:vpx>30</gg:vpx>") && xml.contains("<gg:vpy>62.5</gg:vpy>"),
		"{xml}"
	);
	assert_eq!(page(&doc).view, Some([30.0, 62.5]));
	assert_eq!(point_at(&doc, a), Pt::new(40.0, 30.0));
	let before = doc.save().expect("saves");
	let bad = GeometryEdit::Pan([f64::NAN, 0.0]);
	assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
	assert_eq!(doc.save().expect("saves"), before);
}

/// Run 5: Hide/Show sets the object's `asho`; what is built on a hidden object stays drawn and follows it.
#[test]
fn hide_show_sets_asho_and_keeps_what_hangs_on_it() {
	let (mut doc, [a, b, _, s, _]) = triangle();
	let mid = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Midpoint,
			parents: vec![s],
		},
	);
	edit(&mut doc, GeometryEdit::Show { id: s, shown: false });
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	assert!(xml.contains("<gg:asho>0</gg:asho>"), "{xml}");
	let g = page(&doc);
	let shown = |id: u32| g.objects.iter().find(|o| o.id == id).map(|o| o.shown);
	assert_eq!((shown(s), shown(mid)), (Some(false), Some(true)));
	edit(&mut doc, GeometryEdit::Move(vec![(b, [44.0, 30.0])]));
	assert_eq!(point_at(&doc, mid), Pt::new(42.0, 30.0));
	edit(&mut doc, GeometryEdit::Show { id: s, shown: true });
	assert_eq!(
		page(&doc).objects.iter().find(|o| o.id == s).map(|o| o.shown),
		Some(true)
	);
	// An id that is not there is refused.
	let before = doc.save().expect("saves");
	for id in [a + 1000, 0] {
		let bad = GeometryEdit::Show { id, shown: false };
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
	}
	assert_eq!(doc.save().expect("saves"), before);
}

/// Run 4's forms: the perimeter of a triangle, the area of a triangle, the circumference of a circle and the
/// distance between two points. A polygon's text names a side and the fraction along it; the distance's text is
/// unattached and stays where it was put when a point moves (run 7).
#[test]
fn perimeters_areas_and_distances_are_tis_forms_and_follow() {
	let (mut doc, [a, _, c, _, t]) = triangle();
	let measure = |doc: &mut Document, kind: Measurement, of: Vec<u32>, at: [f64; 2]| {
		edit(doc, GeometryEdit::Measure { kind, of, at: Some(at) })
	};
	let perimeter = measure(&mut doc, Measurement::Length, vec![t], [44.0, 29.0]);
	let area = measure(&mut doc, Measurement::Area, vec![t], [46.0, 34.0]);
	let circle = edit(&mut doc, GeometryEdit::AddCircle { centre: c, radius: 2.0 });
	let round = measure(&mut doc, Measurement::Length, vec![circle], [47.0, 36.0]);
	let distance = measure(&mut doc, Measurement::Length, vec![a, c], [47.0, 38.0]);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	for want in [
		format!("<gg:par>{t} </gg:par><gg:perim_pol></gg:perim_pol><gg:num>22.422205101856</gg:num>"),
		format!("<gg:par>{t} </gg:par><gg:area_pol></gg:area_pol><gg:num>24</gg:num>"),
		format!("<gg:par>{circle} </gg:par><gg:perim_c></gg:perim_c><gg:num>12.5663706143592</gg:num>"),
		format!(
			"<gg:par>{a} {c} </gg:par><gg:length_pp><gg:untx>0</gg:untx><gg:unty>0</gg:unty></gg:length_pp>\
			<gg:num>7.211102550928</gg:num>"
		),
		"<gg:text_><gg:dx>0</gg:dx><gg:dy>−1</gg:dy><gg:t>0.5</gg:t></gg:text_><gg:chrs>1 1 1 0 0 1 22.42 cm\n"
			.to_owned(),
		"<gg:t>1.6153846153846</gg:t></gg:text_><gg:chrs>1 1 1 0 0 1 24 cm²\n".to_owned(),
		"<gg:t>0</gg:t></gg:text_><gg:chrs>1 1 1 0 0 1 12.57 cm\n".to_owned(),
		"<gg:dx>3</gg:dx><gg:dy>2</gg:dy><gg:t>1</gg:t></gg:text_><gg:chrs>1 1 1 0 0 1 7.211 cm\n</gg:chrs>\
		<gg:deta>1</gg:deta><gg:atta>0</gg:atta>"
			.to_owned(),
	] {
		assert!(xml.contains(&want), "{want}\n{xml}");
	}
	keep(&doc, "zzgeo-rt-perimeters");
	// C moves up 4: each attached text keeps its side, fraction and offset.
	edit(&mut doc, GeometryEdit::Move(vec![(c, [44.0, 40.0])]));
	let g = page(&doc);
	let shown = |id: u32| {
		let o = g.objects.iter().find(|o| o.id == id).expect("text");
		(o.text.clone().unwrap_or_default(), o.at.unwrap_or_default())
	};
	let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9;
	for (id, text, at) in [
		(perimeter, "29.54 cm", [44.0, 29.0]),
		// 8/13 along B to C, then (6/13, 4/13).
		(area, "40 cm\u{b2}", [46.0, 30.0 + 84.0 / 13.0]),
		(round, "12.57 cm", [47.0, 40.0]),
		(distance, "10.77 cm", [47.0, 38.0]),
	] {
		let (s, p) = shown(id);
		assert!(s == text && near(p, at), "{id}: {s} {p:?}, want {text} {at:?}");
	}
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert_eq!(
		page(&back)
			.objects
			.iter()
			.find(|o| o.id == area)
			.and_then(|o| o.text.clone())
			.as_deref(),
		Some("40 cm\u{b2}")
	);
}

/// Run 3's forms: Line to a point, Point On a circle, Tangent, Circle arc, Rectangle with its corner points,
/// Compass. Each follows a move and reads back.
#[test]
fn points_on_tangents_arcs_rectangles_and_compass_are_tis_forms() {
	let (mut doc, [a, b, c, s, _]) = triangle();
	let line = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Line,
			parents: vec![a, b],
		},
	);
	let circle = edit(&mut doc, GeometryEdit::AddCircle { centre: c, radius: 2.0 });
	let top = edit(
		&mut doc,
		GeometryEdit::AddPointOn {
			on: circle,
			at: [44.0, 39.0],
		},
	);
	let tangent = edit(
		&mut doc,
		GeometryEdit::AddTangent {
			on: circle,
			at: [44.0, 30.0],
		},
	);
	let arc = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Arc,
			parents: vec![a, c, b],
		},
	);
	let corner3 = edit(&mut doc, GeometryEdit::AddRectangle { a, b, at: [48.0, 28.0] });
	let rect = corner3 - 2;
	let compass = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Compass,
			parents: vec![c, s],
		},
	);
	let quad = edit(&mut doc, GeometryEdit::AddPolygon(vec![a, b, c, top]));
	let tri = edit(&mut doc, GeometryEdit::AddPolygon(vec![a, b, c]));
	let second = edit(&mut doc, GeometryEdit::AddIntersection { a: compass, b: line });
	let seq = second - 2;
	assert!(point_at(&doc, seq + 1).dist(Pt::new(44.0 - 28f64.sqrt(), 30.0)) < 1e-9);
	assert!(point_at(&doc, second).dist(Pt::new(44.0 + 28f64.sqrt(), 30.0)) < 1e-9);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	for want in [
		format!("<gg:line><gg:id>{line}</gg:id><gg:par>{a} {b} </gg:par><gg:line_pp></gg:line_pp><gg:smrt>1</gg:smrt>"),
		format!("<gg:point><gg:id>{top}</gg:id><gg:par>{circle} </gg:par><gg:pton_c><gg:t>1.5707963267949</gg:t>"),
		format!(
			"<gg:point><gg:id>{}</gg:id><gg:par>{circle} </gg:par><gg:pton_c><gg:t>4.7123889803847</gg:t>",
			tangent - 1
		),
		format!(
			"<gg:line><gg:id>{tangent}</gg:id><gg:par>{} </gg:par><gg:tgline_p></gg:tgline_p><gg:smrt>1</gg:smrt>\
			<gg:sm1>\u{2212}3</gg:sm1><gg:sm2>3</gg:sm2><gg:alco>65536</gg:alco><gg:acst>1</gg:acst>",
			tangent - 1
		),
		format!(
			"<gg:circle_arc><gg:id>{arc}</gg:id><gg:par>{a} {c} {b} </gg:par><gg:carc_ppp></gg:carc_ppp><gg:alco>65536</gg:alco>\
			<gg:apst>0</gg:apst><gg:apth>0</gg:apth><gg:asho>1</gg:asho><gg:lbl></gg:lbl><gg:stat>0</gg:stat>"
		),
		format!(
			"<gg:polygon><gg:id>{rect}</gg:id><gg:par>{a} {b} </gg:par><gg:rect_pp><gg:d>\u{2212}2</gg:d><gg:ux>0</gg:ux>\
			<gg:uy>1</gg:uy></gg:rect_pp><gg:alco>65536</gg:alco><gg:afco>268435199</gg:afco><gg:apst>0</gg:apst><gg:avst>0</gg:avst>"
		),
		format!(
			"<gg:point><gg:id>{}</gg:id><gg:par>{rect} </gg:par><gg:vx_pol><gg:i>2</gg:i></gg:vx_pol><gg:x>48</gg:x><gg:y>28</gg:y>",
			rect + 1
		),
		format!(
			"<gg:circle><gg:id>{compass}</gg:id><gg:par>{c} {s} </gg:par><gg:compass_ps></gg:compass_ps><gg:alco>65536</gg:alco>"
		),
		format!(
			"<gg:polygon><gg:id>{quad}</gg:id><gg:par>{a} {b} {c} {top} </gg:par><gg:pol_pts></gg:pol_pts><gg:alco>65536</gg:alco>\
			<gg:afco>268435199</gg:afco><gg:apst>0</gg:apst><gg:avst>0</gg:avst><gg:apth>0</gg:apth><gg:asho>1</gg:asho>"
		),
		format!("<gg:triangle><gg:id>{tri}</gg:id><gg:par>{a} {b} {c} </gg:par><gg:triangle_ppp></gg:triangle_ppp>"),
		format!(
			"<gg:sequence><gg:id>{seq}</gg:id><gg:par>{line} {compass} </gg:par><gg:pts_lc></gg:pts_lc><gg:lbl></gg:lbl>\
			<gg:stat>16</gg:stat><gg:gpid>0</gg:gpid>"
		),
		format!(
			"<gg:point><gg:id>{second}</gg:id><gg:par>{seq} </gg:par><gg:obj_seq><gg:i>1</gg:i></gg:obj_seq><gg:x>"
		),
	] {
		assert!(xml.contains(&want), "{want}\n{xml}");
	}
	// Corner 3, made by the rectangle.
	assert!(xml.contains(
		"<gg:x>40</gg:x><gg:y>28</gg:y><gg:acol>65536</gg:acol><gg:adst>0</gg:adst><gg:ansy>0</gg:ansy><gg:asho>1</gg:asho>\
		<gg:aloc>0</gg:aloc><gg:lbl></gg:lbl><gg:stat>64</gg:stat>"
	));
	keep(&doc, "zzgeo-rt-shapes");
	// B moves: the rectangle turns with its side, the compass takes AB's new length.
	edit(&mut doc, GeometryEdit::Move(vec![(b, [48.0, 34.0])]));
	let corner = point_at(&doc, rect + 1);
	assert!(
		corner.dist(Pt::new(48.0 + 0.4 * 5f64.sqrt(), 34.0 - 0.8 * 5f64.sqrt())) < 1e-9,
		"{corner:?}"
	);
	let g = page(&doc);
	let o = g.objects.iter().find(|o| o.id == rect).expect("rectangle");
	assert!(
		(o.param("ux").unwrap() + 1.0 / 5f64.sqrt()).abs() < 1e-12
			&& (o.param("uy").unwrap() - 2.0 / 5f64.sqrt()).abs() < 1e-12
	);
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let g = page(&back);
	let (fig, ti) = g.figure();
	for id in [
		line,
		top,
		tangent,
		arc,
		rect,
		rect + 1,
		corner3,
		compass,
		quad,
		tri,
		seq + 1,
		second,
	] {
		assert!(ti.contains(&id), "{id} read back");
	}
	let i = ti.iter().position(|&t| t == compass).unwrap();
	assert!(matches!(fig.shapes()[i], Some(Shape::Circle { radius, .. }) if (radius - 80f64.sqrt()).abs() < 1e-9));
	// What TI's tools refuse changes nothing.
	for bad in [
		GeometryEdit::AddTangent {
			on: s,
			at: [44.0, 30.0],
		},
		GeometryEdit::AddRectangle {
			a,
			b: a,
			at: [44.0, 30.0],
		},
		GeometryEdit::AddRectangle { a, b, at: [44.0, 32.0] },
		GeometryEdit::AddSide { of: rect, index: 4 },
		GeometryEdit::Add {
			kind: Construct::Compass,
			parents: vec![c, line],
		},
		GeometryEdit::Add {
			kind: Construct::Line,
			parents: vec![a, a],
		},
		GeometryEdit::AddIntersection { a: line, b: s },
		GeometryEdit::AddPolygon(vec![a, b]),
		GeometryEdit::AddPolygon(vec![a, b, a, c]),
	] {
		let before = doc.save().expect("saves");
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
		assert_eq!(doc.save().expect("saves"), before);
	}
}

/// Runs 2 to 4's forms: Symmetry, Translation, Reflection, Rotation and Dilation of points, segments and circles,
/// a typed value as a number with its text, a named point's image named with a prime. Images follow a move.
#[test]
fn transformations_are_tis_images_and_follow() {
	let (mut doc, [a, b, c, s, t]) = triangle();
	edit(
		&mut doc,
		GeometryEdit::Rename {
			id: a,
			name: "A".into(),
		},
	);
	let image = |kind, of, by, value: Option<f64>, at: [f64; 2]| GeometryEdit::Transform {
		kind,
		of,
		by,
		value,
		at,
	};
	let half = edit(&mut doc, image(Transform::Symmetry, a, c, None, [0.0, 0.0])) - 1;
	let v = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Vector,
			parents: vec![a, b],
		},
	);
	let shifted = edit(&mut doc, image(Transform::Translation, s, v, None, [0.0, 0.0])) - 2;
	let circle = edit(&mut doc, GeometryEdit::AddCircle { centre: c, radius: 2.0 });
	let line = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Line,
			parents: vec![a, b],
		},
	);
	let mirrored = edit(&mut doc, image(Transform::Reflection, circle, line, None, [0.0, 0.0])) - 1;
	let flipped = edit(&mut doc, image(Transform::Reflection, t, line, None, [0.0, 0.0])) - 3;
	let turned = edit(&mut doc, image(Transform::Rotation, b, a, Some(90.0), [40.0, 30.0]));
	let scaled = edit(&mut doc, image(Transform::Dilation, s, c, Some(0.5), [44.0, 36.0])) - 2;
	assert_eq!(point_at(&doc, half), Pt::new(48.0, 42.0));
	let g = page(&doc);
	let o = |id: u32| g.objects.iter().find(|o| o.id == id).expect("object").clone();
	assert_eq!(o(half).name.as_deref(), Some("A '"));
	assert!(g.objects.iter().any(|l| l.class == "label" && l.parents == [half]));
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	for want in [
		format!(
			"<gg:point><gg:id>{half}</gg:id><gg:par>{a} {c} </gg:par><gg:symm_po></gg:symm_po><gg:x>48</gg:x><gg:y>42</gg:y>"
		),
		format!(
			"<gg:segment><gg:id>{shifted}</gg:id><gg:par>{s} {v} </gg:par><gg:transl_vo></gg:transl_vo><gg:smrt>0</gg:smrt>"
		),
		format!(
			"<gg:point><gg:id>{}</gg:id><gg:par>{shifted} </gg:par><gg:vx_subl><gg:i>1</gg:i></gg:vx_subl><gg:x>56</gg:x>\
			<gg:y>30</gg:y><gg:acol>65536</gg:acol><gg:adst>0</gg:adst><gg:ansy>0</gg:ansy><gg:asho>1</gg:asho><gg:aloc>0</gg:aloc>\
			<gg:lbl></gg:lbl><gg:stat>64</gg:stat>",
			shifted + 2
		),
		format!(
			"<gg:circle><gg:id>{mirrored}</gg:id><gg:par>{circle} {line} </gg:par><gg:refl_lo></gg:refl_lo><gg:alco>65536</gg:alco>"
		),
		format!(
			"<gg:point><gg:id>{}</gg:id><gg:par>{mirrored} </gg:par><gg:center_c></gg:center_c><gg:x>44</gg:x><gg:y>24</gg:y>",
			mirrored + 1
		),
		// Run 5: a triangle's image, object first, and its corners from 0.
		format!(
			"<gg:triangle><gg:id>{flipped}</gg:id><gg:par>{t} {line} </gg:par><gg:refl_lo></gg:refl_lo><gg:alco>65536</gg:alco>\
			<gg:afco>268435199</gg:afco><gg:apst>0</gg:apst><gg:avst>0</gg:avst><gg:apth>0</gg:apth><gg:asho>1</gg:asho>"
		),
		format!(
			"<gg:point><gg:id>{}</gg:id><gg:par>{flipped} </gg:par><gg:vx_pol><gg:i>2</gg:i></gg:vx_pol><gg:x>44</gg:x>\
			<gg:y>24</gg:y><gg:acol>65536</gg:acol><gg:adst>0</gg:adst><gg:ansy>0</gg:ansy><gg:asho>1</gg:asho><gg:aloc>0</gg:aloc>\
			<gg:lbl></gg:lbl><gg:stat>64</gg:stat>",
			flipped + 3
		),
		format!(
			"<gg:number><gg:id>{}</gg:id><gg:num_><gg:rstv>0</gg:rstv><gg:aani>0</gg:aani><gg:aanb>0</gg:aanb><gg:sg>0</gg:sg>\
			</gg:num_><gg:num>90</gg:num><gg:cpr>1</gg:cpr><gg:anst>0</gg:anst><gg:apre>9</gg:apre><gg:aloc>0</gg:aloc>\
			<gg:asho>1</gg:asho><gg:acol>0</gg:acol><gg:tge>90</gg:tge><gg:anfc>1</gg:anfc><gg:lbl></gg:lbl><gg:stat>16</gg:stat>",
			turned - 2
		),
		format!(
			"<gg:text><gg:id>{}</gg:id><gg:par>{} </gg:par><gg:text_><gg:dx>0</gg:dx><gg:dy>0</gg:dy><gg:t>0</gg:t></gg:text_>\
			<gg:chrs>1 1 1 0 0 1 90\n</gg:chrs><gg:deta>1</gg:deta><gg:atta>1</gg:atta><gg:x>40</gg:x><gg:y>30.5</gg:y>",
			turned - 1,
			turned - 2
		),
		format!(
			"<gg:point><gg:id>{turned}</gg:id><gg:par>{b} {} {a} </gg:par><gg:rot_ao></gg:rot_ao><gg:x>40</gg:x><gg:y>38</gg:y>",
			turned - 2
		),
		format!(
			"<gg:segment><gg:id>{scaled}</gg:id><gg:par>{s} {} {c} </gg:par><gg:rot_pno></gg:rot_pno>",
			scaled - 2
		),
	] {
		assert!(xml.contains(&want), "{want}\n{xml}");
	}
	keep(&doc, "zzgeo-rt-transformations");
	// C moves: what hangs on it follows.
	edit(&mut doc, GeometryEdit::Move(vec![(c, [44.0, 38.0])]));
	assert_eq!(point_at(&doc, half), Pt::new(48.0, 46.0));
	assert_eq!(point_at(&doc, scaled + 1), Pt::new(42.0, 34.0));
	assert_eq!(point_at(&doc, mirrored + 1), Pt::new(44.0, 22.0));
	assert_eq!(point_at(&doc, flipped + 3), Pt::new(44.0, 22.0));
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let (_, ti) = page(&back).figure();
	for id in [
		half,
		shifted,
		shifted + 2,
		mirrored,
		mirrored + 1,
		flipped,
		flipped + 3,
		turned,
		scaled,
		scaled + 2,
	] {
		assert!(ti.contains(&id), "{id} read back");
	}
	// What the tools cannot make changes nothing.
	for bad in [
		image(Transform::Symmetry, a, a, None, [0.0, 0.0]),
		image(Transform::Translation, s, s, None, [0.0, 0.0]),
		image(Transform::Rotation, b, a, None, [0.0, 0.0]),
		image(Transform::Symmetry, c, line, None, [0.0, 0.0]),
		image(Transform::Dilation, s, c, Some(0.0), [0.0, 0.0]),
		image(Transform::Reflection, circle, c, None, [0.0, 0.0]),
	] {
		let before = doc.save().expect("saves");
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
		assert_eq!(doc.save().expect("saves"), before);
	}
}

/// A `.tns` is foreign input: parents that come later or form a cycle, a NaN position and many objects must
/// neither hang nor give a position that is not finite.
#[test]
fn a_hostile_figure_reads_quickly_and_draws_only_finite_shapes() {
	let o = |id: u32, class: &str, ctor: &str, parents: &[u32], at: Option<[f64; 2]>| FigObject {
		id,
		class: class.into(),
		constructor: ctor.into(),
		parents: parents.to_vec(),
		at,
		shown: true,
		..FigObject::default()
	};
	let mut objects = vec![
		o(22, "point", "point_", &[], Some([f64::NAN, 1.0])),
		o(23, "segment", "seg_pp", &[24, 25], None),
		o(24, "point", "pton_l", &[24], Some([1.0, 1.0])),
		o(25, "segment", "seg_pp", &[26, 24], None),
		o(26, "segment", "seg_pp", &[25, 24], None),
		o(27, "point", "midpt_s", &[27], Some([f64::INFINITY, 0.0])),
	];
	let n = 40_000;
	objects.extend((0..n).map(|i| o(100 + i, "point", "point_", &[], Some([f64::from(i), 0.0]))));
	objects.extend((1..n).map(|i| o(100 + n + i, "segment", "seg_pp", &[100 + i - 1, 100 + i], None)));
	let g = figure_of(2, objects);
	let start = nspire_test::CpuInstant::now();
	let (fig, ti) = g.figure();
	let shapes = fig.shapes();
	assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
	assert_eq!(
		ti.len() as u32,
		1 + 2 * n - 1,
		"only 24 (as a free point) and the chain"
	);
	assert!(shapes.iter().flatten().all(|s| match s {
		Shape::Point(p) => p.is_finite(),
		Shape::Segment(a, b) => a.is_finite() && b.is_finite(),
		_ => false,
	}));
}

/// Run 5's forms in a foreign file with wrong parents and out-of-range numbers: nothing panics, nothing that
/// cannot be built is drawn, and every drawn shape is finite.
#[test]
fn hostile_crossings_stars_and_directed_marks_stay_undrawn() {
	let o = |id: u32, class: &str, ctor: &str, parents: &[u32], params: &[(&str, &str)]| FigObject {
		id,
		class: class.into(),
		constructor: ctor.into(),
		parents: parents.to_vec(),
		params: params.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(),
		at: (ctor == "point_").then_some([f64::from(id), 0.0]),
		shown: true,
		..FigObject::default()
	};
	let g = figure_of(
		2,
		vec![
			o(1, "point", "point_", &[], &[]),
			o(2, "point", "point_", &[], &[]),
			o(3, "circle", "circle_p", &[1], &[("r", "2")]),
			o(4, "point", "point_ll", &[3, 3], &[]),
			o(5, "point", "point_ll", &[1, 2], &[]),
			o(6, "sequence", "pts_cc", &[1, 2], &[]),
			o(7, "point", "obj_seq", &[6], &[("i", "0")]),
			o(8, "polygon", "pol_reg", &[1, 2], &[("s", "5"), ("r", "0")]),
			o(9, "polygon", "pol_reg", &[1, 2], &[("s", "5"), ("r", "7")]),
			o(10, "polygon", "pol_reg", &[1, 2], &[("s", "5"), ("r", "NaN")]),
			o(11, "point", "vx_pol", &[8], &[("i", "1")]),
			o(12, "number", "length_s", &[1], &[]),
			o(13, "circle_arc", "dirangle_ca", &[12], &[]),
			o(14, "polygon", "pol_reg", &[1, 2], &[("s", "5"), ("r", "2")]),
			o(15, "point", "vx_pol", &[14], &[("i", "999")]),
			o(16, "sequence", "pts_cc", &[3, 3], &[]),
			o(17, "point", "obj_seq", &[16], &[("i", "1")]),
		],
	);
	let (fig, ti) = g.figure();
	let shapes = fig.shapes();
	let drawn: Vec<u32> = ti
		.iter()
		.zip(shapes.iter())
		.filter(|(_, s)| s.is_some())
		.map(|(t, _)| *t)
		.collect();
	assert_eq!(drawn, [1, 2, 3, 14], "{drawn:?}");
	assert!(shapes.iter().flatten().all(|s| match s {
		Shape::Point(p) => p.is_finite(),
		Shape::Circle { centre, radius } => centre.is_finite() && radius.is_finite(),
		Shape::Polygon(v) => v.iter().all(|p| p.is_finite()),
		_ => false,
	}));
}

/// Foreign files that make small objects into big work: many 1000-sided regular polygons, crossings of huge
/// polygons, many measurements of one huge polygon, a locus over big polygons. Reading, drawing and the texts
/// stay quick.
#[test]
fn amplifying_figures_stay_quick() {
	let o = |id: u32, class: &str, ctor: &str, parents: Vec<u32>, params: &[(&str, &str)]| FigObject {
		id,
		class: class.into(),
		constructor: ctor.into(),
		parents,
		params: params.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(),
		at: (ctor == "point_").then_some([f64::from(id % 997), f64::from(id % 991)]),
		text: (class == "text").then(|| "1 cm".into()),
		value: (class == "number").then_some(1.0),
		shown: true,
		..FigObject::default()
	};
	let mut objects = vec![
		o(1, "point", "point_", vec![], &[]),
		o(2, "point", "point_", vec![], &[]),
	];
	let mut id = 10;
	let mut next = || {
		id += 1;
		id
	};
	// Two 20k-corner polygons, their crossings both ways, 20k perimeters of one.
	let corners: Vec<u32> = (0..20_000).map(|_| next()).collect();
	objects.extend(corners.iter().map(|&c| o(c, "point", "point_", vec![], &[])));
	let (p1, p2) = (next(), next());
	objects.push(o(p1, "polygon", "pol_pts", corners.clone(), &[]));
	objects.push(o(
		p2,
		"polygon",
		"pol_pts",
		corners.iter().rev().copied().collect(),
		&[],
	));
	objects.push(o(next(), "point", "point_ll", vec![p1, p2], &[]));
	let seq = next();
	objects.push(o(seq, "sequence", "pts_lc", vec![p1, p2], &[]));
	objects.push(o(next(), "point", "obj_seq", vec![seq], &[("i", "0")]));
	for _ in 0..20_000 {
		let n = next();
		objects.push(o(n, "number", "perim_pol", vec![p1], &[]));
		objects.push(o(next(), "text", "text_", vec![n], &[("t", "3.5")]));
	}
	// 50k regular polygons of 1000 sides.
	for _ in 0..50_000 {
		objects.push(o(
			next(),
			"polygon",
			"pol_reg",
			vec![1, 2],
			&[("s", "1000"), ("r", "1")],
		));
	}
	// A locus whose driver comes before the big polygons.
	let circle = next();
	objects.insert(2, o(circle, "circle", "circle_p", vec![1], &[("r", "2")]));
	let driver = next();
	objects.insert(3, o(driver, "point", "pton_c", vec![circle], &[("t", "1")]));
	let last = next();
	objects.push(o(
		last,
		"polygon",
		"pol_reg",
		vec![driver, 2],
		&[("s", "1000"), ("r", "1")],
	));
	let traced = next();
	objects.push(o(traced, "point", "vx_pol", vec![last], &[("i", "5")]));
	objects.push(o(next(), "polyline", "locus_pt", vec![driver, traced], &[]));
	let g = figure_of(2, objects);
	let start = nspire_test::CpuInstant::now();
	let (fig, ti) = g.figure();
	let shapes = fig.shapes();
	let texts = g.texts(&shapes, &ti);
	assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
	// Some of the perimeters show, not all.
	assert!((1..20_000).contains(&texts.len()), "{}", texts.len());
}

#[test]
fn a_circle_is_a_centre_and_a_radius() {
	let (mut doc, [a, ..]) = triangle();
	let c = edit(&mut doc, GeometryEdit::AddCircle { centre: a, radius: 2.0 });
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	assert!(xml.contains(&format!(
		"<gg:circle><gg:id>{c}</gg:id><gg:par>{a} </gg:par><gg:circle_p><gg:r>2</gg:r></gg:circle_p>\
		<gg:alco>65536</gg:alco><gg:afco>268435199</gg:afco>"
	)));
	edit(&mut doc, GeometryEdit::Move(vec![(a, [41.0, 31.0])]));
	let g = page(&doc);
	let (fig, ti) = g.figure();
	let i = ti.iter().position(|&t| t == c).expect("in the figure");
	assert_eq!(
		fig.shapes()[i],
		Some(Shape::Circle {
			centre: Pt::new(41.0, 31.0),
			radius: 2.0
		})
	);
	keep(&doc, "zzgeo-rt-circle");
}

/// Measurement transfer puts a point on a ray at the length's distance (run 6's `meastr_r`, the ray then the
/// number) and the point follows the segment; Attributes writes `apth` and `apst`. Other objects are refused.
#[test]
fn measurement_transfer_and_attributes_as_ti_writes_them() {
	let (mut doc, [a, b, _, s, t]) = triangle();
	let text = edit(
		&mut doc,
		GeometryEdit::Measure {
			kind: Measurement::Length,
			of: vec![s],
			at: Some([44.0, 29.0]),
		},
	);
	let number = text - 1;
	let start = edit(&mut doc, GeometryEdit::AddPoint { at: [30.0, 40.0] });
	let ray = edit(
		&mut doc,
		GeometryEdit::AddLine {
			from: start,
			toward: [30.0, 43.0],
			ray: true,
		},
	);
	let transfer = |number: u32, on: u32| GeometryEdit::Transfer {
		value: TransferValue::Number(number),
		on,
		from: None,
	};
	let p = edit(&mut doc, transfer(number, ray));
	let g = page(&doc);
	let o = g.objects.iter().find(|o| o.id == p).expect("the point");
	assert_eq!(
		(o.class.as_str(), o.constructor.as_str(), o.parents.as_slice()),
		("point", "meastr_r", &[ray, number][..])
	);
	assert_eq!(o.at, Some([30.0, 48.0]));
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Move(vec![(b, [50.0, 30.0])]),
	})
	.expect("moves");
	assert!(point_at(&doc, p).dist(Pt::new(30.0, 50.0)) < 1e-9);
	assert_eq!(
		page(&doc).objects.iter().find(|o| o.id == p).and_then(|o| o.at),
		Some([30.0, 50.0])
	);
	edit(
		&mut doc,
		GeometryEdit::Attributes {
			id: t,
			values: vec![("apth", 1), ("apst", 2)],
		},
	);
	let tri = page(&doc)
		.objects
		.into_iter()
		.find(|o| o.id == t)
		.expect("the triangle");
	assert_eq!((tri.weight, tri.style), (1, 2));
	for bad in [
		transfer(number, s),
		transfer(a, ray),
		GeometryEdit::Attributes {
			id: a,
			values: vec![("apth", 1), ("apst", 0)],
		},
		GeometryEdit::Attributes {
			id: s,
			values: vec![("apth", 3), ("apst", 0)],
		},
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
	keep(&doc, "geometry-transfer");
}

/// Edit ▸ Color of a triangle, a point and a segment: each takes what it has, the palette's values are TI's, and a text
/// or an unknown name takes none.
#[test]
fn objects_take_the_colours_of_the_palette() {
	let (mut doc, [a, _, _, s, t]) = triangle();
	let colour = |of: &[u32], name: &str, fill| Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Colour {
			of: of.to_vec(),
			name: name.into(),
			fill,
		},
	};
	let stored = |doc: &Document, id: u32| {
		let o = page(doc).objects.into_iter().find(|o| o.id == id).expect("the object");
		(o.colour, o.fill)
	};
	let segment = stored(&doc, s);
	doc.apply(colour(&[a, s, t], "Yellow", true)).expect("fills");
	assert_eq!(stored(&doc, t), (Some(65_536), Some(16_776_704)));
	assert_eq!(stored(&doc, s), segment);
	doc.apply(colour(&[a, t], "Red", false)).expect("colours");
	assert_eq!(stored(&doc, a).0, Some(16_646_144));
	assert_eq!(stored(&doc, t), (Some(16_646_144), Some(16_776_704)));
	doc.apply(colour(&[t], "None", true)).expect("empties");
	assert_eq!(stored(&doc, t).1, Some(268_435_199));
	for bad in [
		colour(&[s], "Red", true),
		colour(&[t], "None", false),
		colour(&[t], "Rot", true),
	] {
		assert!(doc.apply(bad.clone()).is_err(), "{bad:?}");
	}
}

/// Calculate of a free text with the length of AB for its variable: TI 6.3's four objects (run 6), a result that
/// follows a drag, and refusals for a missing value or a text that is no expression.
#[test]
fn calculate_writes_ti_s_objects_and_follows_the_figure() {
	let (mut doc, [_, b, _, s, _]) = triangle();
	let text = edit(
		&mut doc,
		GeometryEdit::Measure {
			kind: Measurement::Length,
			of: vec![s],
			at: Some([44.0, 29.0]),
		},
	);
	let number = text - 1;
	let expr = edit(
		&mut doc,
		GeometryEdit::AddText {
			at: [30.0, 40.0],
			text: "a*2".into(),
		},
	);
	let bad = edit(
		&mut doc,
		GeometryEdit::AddText {
			at: [30.0, 45.0],
			text: "3+".into(),
		},
	);
	assert_eq!(page(&doc).variables(expr), Some(vec!["a".to_owned()]));
	assert_eq!(page(&doc).variables(bad), None);
	let last = edit(
		&mut doc,
		GeometryEdit::Calculate {
			text: expr,
			values: vec![number],
			at: [50.0, 57.0],
		},
	);
	let g = page(&doc);
	let made: Vec<(&str, &str, &[u32])> = g
		.objects
		.iter()
		.filter(|o| o.id > bad)
		.map(|o| (o.class.as_str(), o.constructor.as_str(), o.parents.as_slice()))
		.collect();
	let e = bad + 1;
	assert_eq!(
		made,
		[
			("expression", "r_expr", &[][..]),
			("text_ref", "r_textref", &[expr, e][..]),
			("number", "calc", &[e, number][..]),
			("text", "text_", &[e + 2][..]),
		]
	);
	let result = |doc: &Document| {
		let g = page(doc);
		let n = g.objects.iter().find(|o| o.constructor == "calc").and_then(|o| o.value);
		let t = g.objects.iter().find(|o| o.id == last).and_then(|o| o.text.clone());
		(n, t)
	};
	assert_eq!(result(&doc), (Some(16.0), Some("16".to_owned())));
	assert!(
		!page(&doc).of_graphs().contains(&last),
		"a graph takes the result's text"
	);
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Move(vec![(b, [50.0, 30.0])]),
	})
	.expect("moves");
	assert_eq!(result(&doc), (Some(20.0), Some("20".to_owned())));
	for bad in [
		GeometryEdit::Calculate {
			text: expr,
			values: Vec::new(),
			at: [0.0, 0.0],
		},
		GeometryEdit::Calculate {
			text: bad,
			values: Vec::new(),
			at: [0.0, 0.0],
		},
		GeometryEdit::Calculate {
			text: number,
			values: vec![number],
			at: [0.0, 0.0],
		},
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
	keep(&doc, "geometry-calculate");
}

/// Versions 1.0.x named the first number for every name of a result.
#[test]
fn results_of_1_0_1_follow_all_their_numbers() {
	let (mut doc, [_, b, c, s, _]) = triangle();
	let mut length = |of| {
		let (kind, at) = (Measurement::Length, Some([44.0, 29.0]));
		edit(&mut doc, GeometryEdit::Measure { kind, of, at }) - 1
	};
	let numbers = [length(vec![s]), length(vec![b, c])];
	let add = GeometryEdit::AddText {
		at: [30.0, 40.0],
		text: "a-b".into(),
	};
	let text = edit(&mut doc, add);
	let calculate = GeometryEdit::Calculate {
		text,
		values: numbers.to_vec(),
		at: [50.0, 57.0],
	};
	edit(&mut doc, calculate);
	let mut pkg = nspire_tns::Package::read(&doc.save().expect("saves")).expect("reads");
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.expect("Problem1.xml");
	let xml = String::from_utf8(e.decode().expect("decodes")).expect("text");
	assert!(xml.contains("iobj>1 2 <"), "{xml}");
	let old = xml.replace("iobj>1 2 <", "iobj>1 1 <");
	*e = nspire_tns::RawEntry::new_file("Problem1.xml", old.as_bytes()).expect("packs");
	let mut doc = Document::open(&pkg.write().expect("writes")).expect("opens");
	let moved = GeometryEdit::Move(vec![(b, [50.0, 30.0])]);
	edit(&mut doc, moved);
	let g = page(&doc);
	let value = |id| {
		g.objects
			.iter()
			.find(|o| o.id == id)
			.and_then(|o| o.value)
			.expect("a number")
	};
	let result = g.objects.iter().find(|o| o.constructor == "calc").and_then(|o| o.value);
	let want = value(numbers[0]) - value(numbers[1]);
	assert!(
		want.abs() > 0.1 && (result.expect("a result") - want).abs() < 1e-3,
		"{result:?} {want}"
	);
}

/// Images of a line, a ray, a vector and an arc keep their class; a vector's image has its two ends as points, as a
/// segment's has. Each is drawn where the map puts it.
#[test]
fn images_of_lines_rays_vectors_and_arcs() {
	let (mut doc, [a, b, c, s, _]) = triangle();
	let line = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Line,
			parents: vec![a, c],
		},
	);
	let ray = edit(
		&mut doc,
		GeometryEdit::AddLine {
			from: b,
			toward: [48.0, 35.0],
			ray: true,
		},
	);
	let vector = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Vector,
			parents: vec![b, c],
		},
	);
	let arc = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Arc,
			parents: vec![a, c, b],
		},
	);
	for (of, class) in [(line, "line"), (ray, "ray"), (vector, "vector"), (arc, "circle_arc")] {
		let before = page(&doc).objects.len();
		edit(
			&mut doc,
			GeometryEdit::Transform {
				kind: Transform::Reflection,
				of,
				by: s,
				value: None,
				at: [0.0, 0.0],
			},
		);
		let g = page(&doc);
		let made: Vec<(&str, &str)> = g.objects[before..]
			.iter()
			.map(|o| (o.class.as_str(), o.constructor.as_str()))
			.collect();
		let mut want = vec![(class, "refl_lo")];
		if class == "vector" {
			want.extend([("point", "vx_subl"), ("point", "vx_subl")]);
		}
		assert_eq!(made, want);
	}
	// The vector's image runs from B to C mirrored in AB: (48, 30) to (44, 24).
	let g = page(&doc);
	let ends: Vec<[f64; 2]> = g
		.objects
		.iter()
		.filter(|o| o.constructor == "vx_subl")
		.filter_map(|o| o.at)
		.collect();
	assert_eq!(ends, [[48.0, 30.0], [44.0, 24.0]]);
	let (fig, ti) = g.figure();
	let shapes = fig.shapes();
	let arc_image = g.objects.iter().rev().find(|o| o.class == "circle_arc").map(|o| o.id);
	let i = ti
		.iter()
		.position(|&t| Some(t) == arc_image)
		.expect("the arc's image is in the figure");
	// The arc runs from A through C to B; its image's middle is C mirrored in AB.
	let middle = match &shapes[i] {
		Some(s @ Shape::Arc { .. }) => s.at(0.5),
		s => panic!("{s:?}"),
	};
	assert!(middle.is_some_and(|m| m.dist(Pt::new(44.0, 24.0)) < 1e-9), "{middle:?}");
	keep(&doc, "geometry-images");
}

/// A rotation by a measured angle (a foreign file's form) keeps its image in every Geometry Angle: TI stores the
/// angle in the unit it shows.
#[test]
fn a_rotation_by_a_measured_angle_reads_it_in_geometry_angle() {
	let o = |id: u32, class: &str, ctor: &str, parents: &[u32], at: Option<[f64; 2]>, value: Option<f64>| FigObject {
		id,
		class: class.into(),
		constructor: ctor.into(),
		parents: parents.to_vec(),
		at,
		value,
		shown: true,
		..FigObject::default()
	};
	for (angle, v) in [(2, 90.0), (3, 100.0), (1, std::f64::consts::FRAC_PI_2)] {
		let g = figure_of(
			angle,
			vec![
				o(1, "point", "point_", &[], Some([0.0, 0.0]), None),
				o(2, "point", "point_", &[], Some([1.0, 0.0]), None),
				o(3, "point", "point_", &[], Some([0.0, 1.0]), None),
				o(4, "number", "angle_ppp", &[2, 1, 3], None, Some(v)),
				o(5, "point", "rot_ao", &[2, 4, 1], None, None),
			],
		);
		let (fig, ti) = g.figure();
		let i = ti.iter().position(|&t| t == 5).expect("the image");
		match fig.shapes()[i] {
			Some(Shape::Point(p)) => assert!(p.dist(Pt::new(0.0, 1.0)) < 1e-9, "{angle}: {p:?}"),
			ref s => panic!("{s:?}"),
		}
	}
}

/// Settings ▸ Display Digits Float 6 and Geometry Angle Gradian, as TI 6.3 changed them in run 8: the page's
/// measurements take six digits (`apre` 6) and the angle is stored and shown in gradians. A drag and a new
/// measurement follow the new settings.
#[test]
fn measurements_follow_display_digits_and_geometry_angle() {
	let (mut doc, [a, b, c, s, _]) = triangle();
	let measure = |doc: &mut Document, kind, of| {
		edit(
			doc,
			GeometryEdit::Measure {
				kind,
				of,
				at: Some([41.0, 34.0]),
			},
		)
	};
	measure(&mut doc, Measurement::Length, vec![a, c]);
	measure(&mut doc, Measurement::Angle, vec![a, b, c]);
	// The text of two points hangs where the click falls along A to C (run 7): (1, 4) on (4, 6) is 28/52.
	let t = page(&doc)
		.objects
		.iter()
		.find(|o| o.constructor == "text_" && o.text.as_deref() == Some("7.211 cm"))
		.and_then(|o| o.param("t"));
	assert!(t.is_some_and(|t| (t - 28.0 / 52.0).abs() < 1e-9), "{t:?}");
	let shown = |doc: &Document| -> Vec<(String, u8)> {
		let g = page(doc);
		g.objects
			.iter()
			.filter(|o| o.class == "number" && o.constructor != "axisval" && o.constructor != "axistic")
			.map(|o| {
				let text = g
					.objects
					.iter()
					.find(|t| t.constructor == "text_" && t.parents == [o.id]);
				(
					text.and_then(|t| t.text.clone()).unwrap_or_default(),
					o.precision.unwrap_or(0),
				)
			})
			.collect()
	};
	assert_eq!(shown(&doc), [("7.211 cm".to_owned(), 4), ("56.31\u{b0}".to_owned(), 4)]);
	let (float, fix) = (DisplayDigits::FloatN, DisplayDigits::Fix);
	let settings = |digits: DisplayDigits, angle: u8| Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Settings { digits, angle },
	};
	doc.apply(settings(float(6), 3)).expect("applies");
	for (name, value) in [("gg_ddig", "7"), ("gg_geomang", "3")] {
		doc.apply(Edit::SetSetting {
			name: name.into(),
			value: value.into(),
		})
		.expect("sets");
	}
	assert_eq!((page(&doc).digits, page(&doc).angle), (float(6), 3));
	assert_eq!(
		shown(&doc),
		[("7.2111 cm".to_owned(), 6), ("62.5666 grad".to_owned(), 6)]
	);
	// Attributes gives the length digits of its own: the settings leave them, until it follows the settings again.
	{
		let mut doc = Document::open(&doc.save().expect("saves")).expect("opens");
		let id = |doc: &Document, ctor: &str| {
			let g = page(doc);
			g.objects.iter().find(|o| o.constructor == ctor).expect("a number").id
		};
		let length = id(&doc, "length_pp");
		let own = |doc: &mut Document, digits| {
			let values = vec![("apre", digits)];
			edit(doc, GeometryEdit::Attributes { id: length, values });
		};
		own(&mut doc, 2);
		assert_eq!(shown(&doc)[0], ("7.2 cm".to_owned(), 2));
		doc.apply(settings(float(5), 3)).expect("applies");
		assert_eq!(shown(&doc), [("7.2 cm".to_owned(), 2), ("62.567 grad".to_owned(), 5)]);
		own(&mut doc, 0);
		assert_eq!(shown(&doc)[0], ("7.2111 cm".to_owned(), 6));
		let values = vec![("apth", 1)];
		let edit = GeometryEdit::Attributes { id: length, values };
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit }).is_err());
	}
	let angle = page(&doc)
		.objects
		.iter()
		.find(|o| o.constructor == "angle_ppp")
		.and_then(|o| o.value);
	assert!(angle.is_some_and(|v| (v - 62.566_591_6).abs() < 1e-6), "{angle:?}");
	edit(&mut doc, GeometryEdit::Move(vec![(c, [44.0, 38.0])]));
	assert_eq!(
		shown(&doc),
		[("8.94427 cm".to_owned(), 6), ("70.4833 grad".to_owned(), 6)]
	);
	measure(&mut doc, Measurement::Length, vec![s]);
	assert_eq!(shown(&doc).last(), Some(&("8 cm".to_owned(), 6)));
	// Geometry Angle alone keeps each number's digits.
	doc.apply(settings(float(6), 2)).expect("applies");
	doc.apply(Edit::SetSetting {
		name: "gg_geomang".into(),
		value: "2".into(),
	})
	.expect("sets");
	assert_eq!(shown(&doc)[1], ("63.4349\u{b0}".to_owned(), 6));
	for bad in [float(0), float(13), fix(13)] {
		assert!(doc.apply(settings(bad, 2)).is_err(), "{bad:?}");
	}
	// Fix 2 shows two decimals, also in a file whose numbers still have their significant digits.
	let fix2 = Edit::SetSetting {
		name: "gg_ddig".into(),
		value: "16".into(),
	};
	let mut old = doc.clone();
	old.apply(fix2.clone()).expect("sets");
	edit(&mut old, GeometryEdit::Move(vec![(c, [44.0, 38.5])]));
	assert_eq!(shown(&old)[0].0, "9.39 cm");
	doc.apply(settings(fix(2), 2)).expect("applies");
	doc.apply(fix2).expect("sets");
	let wanted = [("8.94 cm", 2), ("63.43\u{b0}", 2), ("8.00 cm", 2)].map(|(t, d)| (t.to_owned(), d));
	assert_eq!(shown(&doc), wanted);
	edit(&mut doc, GeometryEdit::Move(vec![(c, [44.0, 38.5])]));
	assert_eq!(shown(&doc)[0].0, "9.39 cm");
	keep(&doc, "geometry-settings");
}

/// Shapes ▸ Ellipse: TI's `geoellipse` `el_ffp` on the two foci and a point, written as TI 6.3 writes its conics
/// (run 9 and 10). It follows a moved focus, reads back, and a point between the foci or a focus twice is refused.
#[test]
fn ellipses_are_tis_form_and_follow() {
	let (mut doc, [a, b, c, s, _]) = triangle();
	let e = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Ellipse,
			parents: vec![a, b, c],
		},
	);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	let want = format!(
		"<gg:geoellipse><gg:id>{e}</gg:id><gg:par>{a} {b} {c} </gg:par><gg:el_ffp></gg:el_ffp><gg:alco>65536</gg:alco>\
		<gg:afco>268435199</gg:afco><gg:apst>0</gg:apst><gg:apth>0</gg:apth><gg:asho>1</gg:asho><gg:lbl></gg:lbl>\
		<gg:stat>0</gg:stat><gg:gpid>0</gg:gpid>"
	);
	assert!(xml.contains(&want), "{want}\n{xml}");
	keep(&doc, "zzgeo-rt-ellipse");
	let corners = |doc: &Document| {
		let g = page(doc);
		let (fig, ti) = g.figure();
		let i = ti.iter().position(|&t| t == e).expect("in the figure");
		match fig.shapes()[i].clone() {
			Some(Shape::Polygon(v)) => v,
			s => panic!("{s:?}"),
		}
	};
	// Foci (40, 30) and (48, 30) through (44, 36): a = √52, its first corner the vertex right of the centre.
	assert!(corners(&doc)[0].dist(Pt::new(44.0 + 52f64.sqrt(), 30.0)) < 1e-9);
	edit(&mut doc, GeometryEdit::Move(vec![(b, [52.0, 30.0])]));
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	// Foci (40, 30) and (52, 30), √52 and 10 from (44, 36): the vertex a = (√52 + 10) / 2 right of (46, 30).
	let a2 = (52f64.sqrt() + 10.0) / 2.0;
	assert!(
		corners(&back)[0].dist(Pt::new(46.0 + a2, 30.0)) < 1e-9,
		"{:?}",
		corners(&back)[0]
	);
	let mid = edit(&mut doc, GeometryEdit::AddPoint { at: [44.0, 30.0] });
	for bad in [
		GeometryEdit::Add {
			kind: Construct::Ellipse,
			parents: vec![a, b, mid],
		},
		GeometryEdit::Add {
			kind: Construct::Ellipse,
			parents: vec![a, a, c],
		},
		GeometryEdit::Add {
			kind: Construct::Ellipse,
			parents: vec![a, s, c],
		},
	] {
		let before = doc.save().expect("saves");
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
		assert_eq!(doc.save().expect("saves"), before);
	}
}

/// Shapes ▸ Hyperbola: TI's `geohyperbola` `hyperb_ffp` on the two foci and a point (run 9), two branches not joined.
/// It follows a moved focus and reads back; a point as far from both foci, one on their line outside them, a focus
/// twice and a segment as a focus are refused.
#[test]
fn hyperbolas_are_tis_form_and_follow() {
	let (mut doc, [a, b, c, s, _]) = triangle();
	let p = edit(&mut doc, GeometryEdit::AddPoint { at: [46.0, 33.0] });
	let h = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Hyperbola,
			parents: vec![a, b, p],
		},
	);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	let want = format!(
		"<gg:geohyperbola><gg:id>{h}</gg:id><gg:par>{a} {b} {p} </gg:par><gg:hyperb_ffp></gg:hyperb_ffp>\
		<gg:alco>65536</gg:alco><gg:afco>268435199</gg:afco><gg:apst>0</gg:apst><gg:apth>0</gg:apth><gg:asho>1</gg:asho>\
		<gg:lbl></gg:lbl><gg:stat>0</gg:stat><gg:gpid>0</gg:gpid>"
	);
	assert!(xml.contains(&want), "{want}\n{xml}");
	keep(&doc, "zzgeo-rt-hyperbola");
	// The vertices: the middle corner of each branch.
	let vertices = |doc: &Document| {
		let g = page(doc);
		let (fig, ti) = g.figure();
		let i = ti.iter().position(|&t| t == h).expect("in the figure");
		match fig.shapes()[i].clone() {
			Some(Shape::Curve(v)) if v.len() == 2 => [v[0][v[0].len() / 2], v[1][v[1].len() / 2]],
			s => panic!("{s:?}"),
		}
	};
	// Foci (40, 30) and (48, 30), √45 and √13 from (46, 33): a = (√45 − √13) / 2 each side of (44, 30).
	let half = (45f64.sqrt() - 13f64.sqrt()) / 2.0;
	let [r, l] = vertices(&doc);
	assert!(r.dist(Pt::new(44.0 + half, 30.0)) < 1e-9, "{r:?}");
	assert!(l.dist(Pt::new(44.0 - half, 30.0)) < 1e-9, "{l:?}");
	edit(&mut doc, GeometryEdit::Move(vec![(b, [50.0, 30.0])]));
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	// Foci (40, 30) and (50, 30), √45 and 5 from (46, 33): a = (√45 − 5) / 2 right of (45, 30).
	let [r, _] = vertices(&back);
	assert!(r.dist(Pt::new(45.0 + (45f64.sqrt() - 5.0) / 2.0, 30.0)) < 1e-9, "{r:?}");
	let out = edit(&mut doc, GeometryEdit::AddPoint { at: [60.0, 30.0] });
	edit(&mut doc, GeometryEdit::Move(vec![(b, [48.0, 30.0])]));
	for bad in [vec![a, b, c], vec![a, b, out], vec![a, a, p], vec![a, s, p]] {
		let before = doc.save().expect("saves");
		let edit = GeometryEdit::Add {
			kind: Construct::Hyperbola,
			parents: bad,
		};
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit }).is_err());
		assert_eq!(doc.save().expect("saves"), before);
	}
}

/// Run 10: Area of an ellipse is TI's `number` `area_e`, πab in the page's unit squared, with its text unattached
/// where it was put and `t`, `dx`, `dy` as TI 6.3 stored them for the same place. The value follows a moved focus.
#[test]
fn an_ellipses_area_is_tis_area_e() {
	let mut doc = Document::new(NewApp::Geometry);
	let f = edit(
		&mut doc,
		GeometryEdit::AddPoint {
			at: [40.1006289308176, 58.1132075471698],
		},
	);
	let g = edit(
		&mut doc,
		GeometryEdit::AddPoint {
			at: [46.5408805031447, 58.1132075471698],
		},
	);
	let p = edit(
		&mut doc,
		GeometryEdit::AddPoint {
			at: [43.3207547169811, 54.8930817610063],
		},
	);
	let e = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Ellipse,
			parents: vec![f, g, p],
		},
	);
	let text = edit(
		&mut doc,
		GeometryEdit::Measure {
			kind: Measurement::Area,
			of: vec![e],
			at: Some([39.2924528301887, 52.2767295597484]),
		},
	);
	let number = text - 1;
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	let want =
		format!("<gg:number><gg:id>{number}</gg:id><gg:par>{e} </gg:par><gg:area_e></gg:area_e><gg:num>46.069186540");
	assert!(xml.contains(&want), "{want}\n{xml}");
	assert!(xml.contains("<gg:atta>0</gg:atta>"), "{xml}");
	keep(&doc, "zzgeo-rt-area-e");
	let shown = |doc: &Document| {
		let g = page(doc);
		let o = g.objects.iter().find(|o| o.id == text).expect("text").clone();
		(o.text.clone(), o.param("t"), o.param("dx"), o.param("dy"), o.detached)
	};
	let (s, t, dx, dy, detached) = shown(&doc);
	assert_eq!(s.as_deref(), Some("46.07 cm\u{b2}"));
	assert!(detached);
	for (got, ti) in [(t, 1.8725006097904), (dx, -1.4955211253967), (dy, -3.1603388120295)] {
		assert!(got.is_some_and(|v| (v - ti).abs() < 1e-3), "{got:?} for {ti}");
	}
	// Foci 8 apart through a point 5 from each: a = 5, b = 3, 15π.
	edit(
		&mut doc,
		GeometryEdit::Move(vec![(f, [39.3207547169811, 58.1132075471698])]),
	);
	edit(
		&mut doc,
		GeometryEdit::Move(vec![(g, [47.3207547169811, 58.1132075471698])]),
	);
	edit(
		&mut doc,
		GeometryEdit::Move(vec![(p, [43.3207547169811, 55.1132075471698])]),
	);
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert_eq!(shown(&back).0.as_deref(), Some("47.12 cm\u{b2}"));
}

/// Shapes ▸ Conic by Five Points: TI's `geogenericconic` `conic_5p` on run 10's five points, an ellipse through all
/// of them, as TI drew it; it reads back, and five points on two lines are refused.
#[test]
fn conics_by_five_points_are_tis_form() {
	let mut doc = Document::new(NewApp::Geometry);
	let at = [
		[52.9811320754717, 58.1132075471698],
		[55.496855345912, 59.3207547169811],
		[58.1132075471698, 58.1132075471698],
		[57.811320754717, 55.496855345912],
		[53.5849056603774, 55.496855345912],
	];
	let ids: Vec<u32> = at
		.iter()
		.map(|&at| edit(&mut doc, GeometryEdit::AddPoint { at }))
		.collect();
	let points = doc.save().expect("saves");
	let c = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Conic5,
			parents: ids.clone(),
		},
	);
	let made = doc.save().expect("saves");
	doc.undo().expect("undoes");
	assert_eq!(doc.save().expect("saves"), points);
	doc.redo().expect("redoes");
	assert_eq!(doc.save().expect("saves"), made);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	let want = format!(
		"<gg:geogenericconic><gg:id>{c}</gg:id><gg:par>{} {} {} {} {} </gg:par><gg:conic_5p></gg:conic_5p>\
		<gg:alco>65536</gg:alco><gg:afco>268435199</gg:afco><gg:apst>0</gg:apst><gg:apth>0</gg:apth><gg:asho>1</gg:asho>\
		<gg:lbl></gg:lbl><gg:stat>0</gg:stat><gg:gpid>0</gg:gpid>",
		ids[0], ids[1], ids[2], ids[3], ids[4]
	);
	assert!(xml.contains(&want), "{want}\n{xml}");
	keep(&doc, "zzgeo-rt-conic5");
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let g = page(&back);
	let (fig, ti) = g.figure();
	let shapes = fig.shapes();
	let i = ti.iter().position(|&t| t == c).expect("in the figure");
	let conic = fig.conic(i, &shapes);
	assert!(matches!(conic, Some(Conic::Ellipse { .. })), "{conic:?}");
	for [x, y] in at {
		assert!(conic.is_some_and(|k| k.distance(Pt::new(x, y)) < 1e-4));
	}
	let on_lines: Vec<u32> = [[30.0, 30.0], [31.0, 31.0], [32.0, 32.0], [31.0, 29.0], [32.0, 28.0]]
		.into_iter()
		.map(|at| edit(&mut doc, GeometryEdit::AddPoint { at }))
		.collect();
	let before = doc.save().expect("saves");
	let edit = GeometryEdit::Add {
		kind: Construct::Conic5,
		parents: on_lines,
	};
	assert!(doc.apply(Edit::Geometry { pane: PANE, edit }).is_err());
	assert_eq!(doc.save().expect("saves"), before);
}

/// Shapes ▸ Parabola: TI's `geoparabola`, `pab_fd` on a focus and a directrix or `pab_fv` on a focus and a vertex
/// (run 9). It follows its focus and reads back; a focus on its directrix or a vertex on its focus is refused.
#[test]
fn parabolas_are_tis_forms_and_follow() {
	let (mut doc, [a, b, c, s, t]) = triangle();
	let by_line = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::ParabolaLine,
			parents: vec![c, s],
		},
	);
	let by_vertex = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Parabola,
			parents: vec![c, a],
		},
	);
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	for (id, par, ctor) in [
		(by_line, format!("{c} {s}"), "pab_fd"),
		(by_vertex, format!("{c} {a}"), "pab_fv"),
	] {
		let want = format!(
			"<gg:geoparabola><gg:id>{id}</gg:id><gg:par>{par} </gg:par><gg:{ctor}></gg:{ctor}><gg:alco>65536</gg:alco>\
			<gg:afco>268435199</gg:afco><gg:apst>0</gg:apst><gg:apth>0</gg:apth><gg:asho>1</gg:asho><gg:lbl></gg:lbl>"
		);
		assert!(xml.contains(&want), "{want}\n{xml}");
	}
	keep(&doc, "zzgeo-rt-parabola");
	let through = |doc: &Document, id: u32, q: Pt| {
		let g = page(doc);
		let (fig, ti) = g.figure();
		let i = ti.iter().position(|&t| t == id).expect("in the figure");
		matches!(&fig.shapes()[i], Some(Shape::Polygon(v)) if v.iter().any(|p| p.dist(q) < 1e-9))
	};
	// Focus (44, 36) over AB at y 30: the vertex is (44, 33).
	assert!(through(&doc, by_line, Pt::new(44.0, 33.0)));
	assert!(through(&doc, by_vertex, Pt::new(40.0, 30.0)));
	edit(&mut doc, GeometryEdit::Move(vec![(c, [44.0, 40.0])]));
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	assert!(through(&back, by_line, Pt::new(44.0, 35.0)));
	for bad in [
		GeometryEdit::Add {
			kind: Construct::ParabolaLine,
			parents: vec![b, s],
		},
		GeometryEdit::Add {
			kind: Construct::Parabola,
			parents: vec![a, a],
		},
		GeometryEdit::Add {
			kind: Construct::ParabolaLine,
			parents: vec![c, t],
		},
	] {
		let before = doc.save().expect("saves");
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
		assert_eq!(doc.save().expect("saves"), before);
	}
}

/// TI's conic forms in a foreign file with wrong parents, a focus twice, NaN and huge positions: nothing panics,
/// what cannot be built is left out or undrawn, and every drawn corner is finite.
#[test]
fn hostile_conics_stay_undrawn_or_finite() {
	let o = |id: u32, class: &str, ctor: &str, parents: &[u32], at: Option<[f64; 2]>| FigObject {
		id,
		class: class.into(),
		constructor: ctor.into(),
		parents: parents.to_vec(),
		at,
		shown: true,
		..FigObject::default()
	};
	let objects = vec![
		o(22, "point", "point_", &[], Some([f64::NAN, 1.0])),
		o(23, "point", "point_", &[], Some([0.0, 0.0])),
		o(24, "point", "point_", &[], Some([1e308, 0.0])),
		o(25, "point", "point_", &[], Some([0.0, 1.0])),
		o(26, "line", "line_pp", &[23, 25], None),
		o(27, "geoellipse", "el_ffp", &[22, 23, 25], None),
		o(28, "geoellipse", "el_ffp", &[23, 23, 25], None),
		o(29, "geoellipse", "el_ffp", &[23, 24, 25], None),
		o(30, "geoellipse", "el_ffp", &[23, 25], None),
		o(31, "geoellipse", "el_ffp", &[26, 23, 25], None),
		o(32, "geoparabola", "pab_fv", &[23, 23], None),
		o(33, "geoparabola", "pab_fd", &[23, 23], None),
		o(34, "geoparabola", "pab_fd", &[25, 26], None),
		o(35, "geoparabola", "pab_fv", &[22, 23], None),
		o(36, "geoparabola", "pab_fv", &[23, 24], None),
		o(37, "geoparabola", "pab_fd", &[24, 26, 25], None),
		o(38, "geohyperbola", "hyperb_ffp", &[23, 24, 25], None),
		o(39, "geohyperbola", "hyperb_ffp", &[22, 23, 25], None),
		o(40, "geohyperbola", "hyperb_ffp", &[23, 23, 25], None),
	];
	let g = figure_of(2, objects);
	let (fig, ti) = g.figure();
	let shapes = fig.shapes();
	// Built: the huge conics and a focus on its directrix (undrawn or finite); not: a conic on the NaN point, a
	// focus twice, too few or too many parents, a line as a focus, a point as a directrix.
	for id in [29, 34, 36, 38] {
		assert!(ti.contains(&id), "{id} built");
	}
	for id in [27, 28, 30, 31, 32, 33, 35, 37, 39, 40] {
		assert!(!ti.contains(&id), "{id} left out");
	}
	let at = |id: u32| &shapes[ti.iter().position(|&t| t == id).expect("built")];
	for id in [29, 34, 38] {
		assert_eq!(at(id), &None, "{id} undrawn");
	}
	assert!(shapes.iter().flatten().all(|s| match s {
		Shape::Point(p) => p.is_finite(),
		Shape::Line(a, b) => a.is_finite() && b.is_finite(),
		Shape::Polygon(v) => v.iter().all(|p| p.is_finite()),
		Shape::Curve(v) => v.iter().flatten().all(|p| p.is_finite()),
		_ => false,
	}));
	assert!(matches!(at(36), Some(Shape::Polygon(_))));
}

/// Runs 9 and 11: View ▸ Show Analytic Window on a new page writes `mode` 0, `ToolGrapher/vis` 1 and the lowest y's
/// text one handheld pixel lower, byte for byte as TI 6.3 does; Hide Analytic Window and undo give back the original
/// bytes; the page reopens with the window shown.
#[test]
fn the_analytic_window_shows_and_hides_as_ti_writes_it() {
	let mut doc = Document::new(NewApp::Geometry);
	let xml = |doc: &Document| doc.pane(PANE).expect("pane").element().to_xml();
	let before = xml(&doc);
	assert!(!page(&doc).analytic);
	let window = |shown| Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::AnalyticWindow(shown),
	};
	doc.apply(window(true)).expect("shows");
	let ti = before
		.replace("<gg:y>45.6352201257862</gg:y>", "<gg:y>45.5345911949686</gg:y>")
		.replace(
			"<gg:ToolGrapher><gg:vis>0</gg:vis>",
			"<gg:ToolGrapher><gg:vis>1</gg:vis>",
		)
		.replace("<gg:mode>2</gg:mode>", "<gg:mode>0</gg:mode>");
	assert_ne!(ti, before);
	assert_eq!(xml(&doc), ti);
	keep(&doc, "zzgeo-rt-analytic");
	let reopened = Document::open(&doc.save().expect("saves")).expect("opens");
	assert!(page(&reopened).analytic);
	assert!(doc.apply(window(true)).is_err(), "shown twice");
	doc.apply(window(false)).expect("hides");
	assert_eq!(xml(&doc), before);
	doc.undo().expect("undoes the hide");
	assert_eq!(xml(&doc), ti);
	doc.undo().expect("undoes the show");
	assert_eq!(xml(&doc), before);
	doc.redo().expect("redoes");
	assert_eq!(xml(&doc), ti);
}

/// `<gg:TAG>` objects of a page's XML, as written.
fn objects_of<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
	let (open, close) = (format!("<gg:{tag}>"), format!("</gg:{tag}>"));
	xml.match_indices(&open)
		.filter_map(|(i, _)| xml[i..].find(&close).map(|j| &xml[i..i + j + close.len()]))
		.collect()
}

/// A Geometry page with the analytic window shown (`mode` 0) that holds a function reopens with it, and a Geometry
/// edit and a save keep the function's objects byte for byte.
#[test]
fn functions_on_an_analytic_geometry_page_survive_an_edit() {
	let mut doc = Document::new(NewApp::Geometry);
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::AnalyticWindow(true),
	})
	.expect("shows the window");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: nspire_math::parse("x^2").expect("parses"),
		},
	})
	.expect("defines f1");
	let mut doc = Document::open(&doc.save().expect("saves")).expect("opens");
	let graphs = |doc: &Document| match doc.pane(PANE).expect("pane").app() {
		Ok(App::Graphs(g)) => (g.mode, g.functions.len()),
		_ => panic!("not a Graphs & Geometry pane"),
	};
	assert_eq!(graphs(&doc), (Some("0".into()), 1));
	let xml = |doc: &Document| doc.pane(PANE).expect("pane").element().to_xml();
	let before = xml(&doc);
	let function: Vec<&str> = ["expression", "graph", "label"]
		.iter()
		.flat_map(|t| objects_of(&before, t))
		.collect();
	assert!(
		function.iter().any(|o| o.contains("<gg:pref>f1(x)</gg:pref>")),
		"{before}"
	);
	edit(&mut doc, GeometryEdit::AddPoint { at: [10.0, 10.0] });
	let saved = Document::open(&doc.save().expect("saves")).expect("reopens");
	let after = xml(&saved);
	assert_ne!(after, before);
	for o in &function {
		assert!(after.contains(o), "{o} changed in {after}");
	}
	assert_eq!(graphs(&saved), (Some("0".into()), 1));
	doc.undo().expect("undoes the point");
	assert_eq!(xml(&doc), before);
	// Hide Analytic Window keeps the function too, and Undo gives the page back byte for byte.
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::AnalyticWindow(false),
	})
	.expect("hides the window");
	let hidden = xml(&doc);
	for o in &function {
		assert!(hidden.contains(o), "{o} changed in {hidden}");
	}
	doc.undo().expect("undoes the hide");
	assert_eq!(xml(&doc), before);
}

/// Enter on the entry line hides the line (`ToolGrapher/vis` 0) as on a Graphs page and keeps `mode` 0: the page
/// reopens with the analytic window, and Hide Analytic Window and its Undo work from there.
#[test]
fn the_analytic_window_stays_without_its_entry_line() {
	let mut doc = Document::new(NewApp::Geometry);
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::AnalyticWindow(true),
	})
	.expect("shows the window");
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetEntryLine(false),
	})
	.expect("hides the entry line");
	let mut doc = Document::open(&doc.save().expect("saves")).expect("opens");
	let shown = |doc: &Document| Geometry::of(&doc.pane(PANE).expect("pane")).expect("Geometry").analytic;
	let xml = |doc: &Document| doc.pane(PANE).expect("pane").element().to_xml();
	let before = xml(&doc);
	assert!(shown(&doc), "{before}");
	assert!(before.contains("<gg:ToolGrapher><gg:vis>0</gg:vis>"), "{before}");
	doc.apply(Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::AnalyticWindow(false),
	})
	.expect("hides the window");
	assert!(!shown(&doc));
	assert!(xml(&doc).contains("<gg:mode>2</gg:mode>"));
	doc.undo().expect("undoes the hide");
	assert_eq!(xml(&doc), before);
}

/// Crossings, points and measurements of conics at the places TI 6.3 saved for the same page, in its forms: a sequence
/// with a point for each crossing there can be, and `t` as the tangent of half the angle, clockwise.
#[test]
fn conics_cross_carry_points_and_are_measured_as_in_ti() {
	let mut doc = Document::new(NewApp::Geometry);
	let mut build = |kind: Construct, at: &[[f64; 2]]| {
		let parents = at
			.iter()
			.map(|&at| edit(&mut doc, GeometryEdit::AddPoint { at }))
			.collect();
		edit(&mut doc, GeometryEdit::Add { kind, parents })
	};
	let ellipse = build(Construct::Ellipse, &[[38.0, 57.0], [42.0, 57.0], [40.0, 59.0]]);
	let across = build(Construct::Segment, &[[36.0, 58.0], [44.0, 58.4]]);
	let parabola = build(Construct::Parabola, &[[51.0, 56.0], [51.0, 55.0]]);
	let hyperbola = build(Construct::Hyperbola, &[[60.0, 57.0], [64.0, 57.0], [61.0, 58.5]]);
	let low = build(Construct::Segment, &[[58.5, 55.0], [65.5, 55.3]]);
	let second = build(Construct::Ellipse, &[[38.0, 48.0], [42.0, 48.0], [40.0, 50.0]]);
	let bowl = build(Construct::Parabola, &[[40.0, 47.5], [40.0, 47.0]]);
	let third = build(Construct::Ellipse, &[[43.0, 48.0], [47.0, 48.0], [45.0, 50.0]]);
	let five = build(
		Construct::Conic5,
		&[[58.0, 46.0], [55.0, 48.0], [52.0, 46.0], [55.0, 44.0], [57.121, 47.414]],
	);
	let mut round = |at: [f64; 2], radius: f64| {
		let centre = edit(&mut doc, GeometryEdit::AddPoint { at });
		edit(&mut doc, GeometryEdit::AddCircle { centre, radius })
	};
	let (left, right) = (round([44.5, 56.0], 2.5), round([55.0, 60.0], 1.5));
	let crossings = |doc: &mut Document, a: u32, b: u32| {
		let last = edit(doc, GeometryEdit::AddIntersection { a, b });
		let g = page(doc);
		let s = g
			.objects
			.iter()
			.rfind(|o| o.class == "sequence")
			.expect("a sequence")
			.clone();
		let points: Vec<[f64; 2]> = g
			.objects
			.iter()
			.filter(|o| o.parents == [s.id])
			.filter_map(|o| o.at)
			.collect();
		assert_eq!(last as usize, s.id as usize + points.len());
		(s.constructor, s.parents, points)
	};
	let near = |got: &[[f64; 2]], want: &[[f64; 2]]| {
		let same = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
		assert!(
			got.len() == want.len() && want.iter().all(|w| got.iter().any(|g| same(g, w))),
			"{got:?} {want:?}"
		);
	};
	let none = [0.0, 0.0];
	// The conic comes last, whichever was clicked first.
	for (a, b, ctor, first, want) in [
		(
			ellipse,
			across,
			"pts_lgco",
			across,
			vec![
				[42.140_859_043_104_6, 58.307_042_952_155_2],
				[37.620_334_986_746_2, 58.081_016_749_337_3],
			],
		),
		(
			left,
			ellipse,
			"pts_cgco",
			left,
			vec![
				[42.030_924_556_890_4, 55.607_996_867_061_8],
				[42.655_845_538_263, 57.687_926_041_405_7],
				none,
				none,
			],
		),
		(
			parabola,
			right,
			"pts_cgco",
			right,
			vec![
				[54.752_620_177_867_8, 58.520_539_549_835_2],
				[55.960_652_578_034, 61.152_018_499_988_9],
				none,
				none,
			],
		),
		(
			low,
			hyperbola,
			"pts_lgco",
			low,
			vec![
				[60.886_789_295_827_5, 55.102_290_969_821_2],
				[63.085_127_617_311_4, 55.196_505_469_313_3],
			],
		),
		(
			second,
			bowl,
			"pts_gcogco",
			second,
			vec![
				[42.146_054_816_509_6, 49.302_775_637_732],
				[37.853_945_183_490_4, 49.302_775_637_732],
				none,
				none,
			],
		),
		(
			second,
			third,
			"pts_gcogco",
			second,
			vec![[42.5, 48.935_414_346_693_5], [42.5, 47.064_585_653_306_5], none, none],
		),
	] {
		let (made, parents, points) = crossings(&mut doc, a, b);
		assert_eq!((made.as_str(), parents[0]), (ctor, first));
		near(&points, &want);
	}
	let apart = Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::AddIntersection { a: ellipse, b: third },
	};
	assert!(doc.apply(apart).is_err());

	// Point On at TI's places: the same `t`.
	for (on, at, t) in [
		(
			parabola,
			[51.989_160_371_978_6, 55.244_609_560_373_2],
			-0.494_580_185_989_3,
		),
		(
			hyperbola,
			[62.778_051_404_860_5, 56.855_227_748_323_8],
			0.039_206_079_807_2,
		),
		(five, [52.916_569_510_547_5, 47.439_449_787_570_5], -2.354_037_631_845_2),
		(
			ellipse,
			[38.011_242_960_116_9, 58.422_119_094_224_4],
			-2.395_202_766_679_4,
		),
	] {
		let id = edit(&mut doc, GeometryEdit::AddPointOn { on, at });
		let point = page(&doc).objects.into_iter().find(|o| o.id == id).expect("the point");
		assert_eq!(point.constructor, "pton_gco");
		assert!(
			(point.param("t").expect("t") - t).abs() < 1e-6,
			"{:?} is not {t}",
			point.params
		);
		let place = point_at(&doc, id);
		assert!(place.dist(Pt::new(at[0], at[1])) < 1e-6, "{place:?} is not {at:?}");
		// Dragged, it stays on its conic, and the file says so.
		edit(&mut doc, GeometryEdit::Move(vec![(id, [at[0] + 0.3, at[1] + 0.2])]));
		let moved = point_at(&doc, id);
		let (fig, ti) = page(&doc).figure();
		let conic = fig.conic(ti.iter().position(|t| *t == on).expect("the conic"), &fig.shapes());
		let conic = conic.expect("exact");
		assert!(moved.dist(place) > 0.1 && conic.distance(moved) < 1e-3, "{moved:?}");
		let line = edit(&mut doc, GeometryEdit::AddTangent { on, at });
		let line = page(&doc)
			.objects
			.into_iter()
			.find(|o| o.id == line)
			.expect("the tangent");
		assert_eq!(line.constructor, "tgline_p");
	}

	for (kind, of, ctor, want) in [
		(Measurement::Length, third, "length_e", 15.280_790_386_220_8),
		(Measurement::Area, five, "area_c5p", 18.849_521_387_058),
		(Measurement::Length, five, "length_c5p", 15.865_4),
	] {
		edit(
			&mut doc,
			GeometryEdit::Measure {
				kind,
				of: vec![of],
				at: Some([50.0, 52.0]),
			},
		);
		let value = find(&doc, ctor).first().and_then(|o| o.value).expect("a value");
		assert!((value - want).abs() < 1e-4, "{ctor} {value}");
	}
	for (kind, of) in [(Measurement::Length, parabola), (Measurement::Area, hyperbola)] {
		let edit = GeometryEdit::Measure {
			kind,
			of: vec![of],
			at: Some([50.0, 52.0]),
		};
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit }).is_err());
	}
	keep(&doc, "geometry-conics");

	// The page reads back the same after a save, and the crossings follow a dragged focus.
	let again = Document::open(&doc.save().expect("saves")).expect("opens");
	let all = |d: &Document| -> Vec<Option<Shape>> { page(d).figure().0.shapes().to_vec() };
	assert_eq!(all(&again), all(&doc));
	let focus = page(&doc)
		.objects
		.iter()
		.find(|o| o.id == ellipse)
		.expect("the ellipse")
		.parents[0];
	edit(&mut doc, GeometryEdit::Move(vec![(focus, [38.0, 57.5])]));
	let (fig, ti) = page(&doc).figure();
	let conic = fig
		.conic(ti.iter().position(|t| *t == ellipse).expect("it"), &fig.shapes())
		.expect("exact");
	let moved = page(&doc);
	let on: Vec<&FigObject> = moved
		.objects
		.iter()
		.filter(|o| {
			moved
				.objects
				.iter()
				.any(|s| o.parents == [s.id] && s.constructor == "pts_lgco" && s.parents[1] == ellipse)
		})
		.collect();
	assert_eq!(on.len(), 2);
	assert!(
		on.iter()
			.all(|o| o.at.is_some_and(|a| conic.distance(Pt::new(a[0], a[1])) < 1e-3)),
		"{on:?}"
	);
}

/// Pin of an object and of the page, as TI stores them.
#[test]
fn pin_holds_an_object_and_the_page() {
	let (mut doc, [a, ..]) = triangle();
	let held = |doc: &Document| {
		let g = page(doc);
		(
			g.pinned,
			g.objects.iter().filter(|o| o.pinned).map(|o| o.id).collect::<Vec<_>>(),
		)
	};
	assert_eq!(held(&doc), (false, vec![]));
	edit(&mut doc, GeometryEdit::Pin { id: Some(a), on: true });
	edit(&mut doc, GeometryEdit::Pin { id: None, on: true });
	assert_eq!(held(&doc), (true, vec![a]));
	let views = |doc: &Document, of: &str| {
		let xml = doc.pane(PANE).expect("pane").element().to_xml();
		assert!(xml.contains(&format!("<gg:bkgp>{of}</gg:bkgp>")), "{xml}");
	};
	views(&doc, "2");
	// TI keeps the pin of the graphs' window beside it: 1, and 3 for both.
	let window = |doc: &mut Document, on| {
		let edit = GraphsEdit::Pin { name: None, on };
		doc.apply(Edit::Graphs { pane: PANE, edit }).expect("a pin");
	};
	window(&mut doc, true);
	views(&doc, "3");
	window(&mut doc, false);
	assert_eq!(held(&doc), (true, vec![a]));
	edit(&mut doc, GeometryEdit::Pin { id: Some(a), on: false });
	edit(&mut doc, GeometryEdit::Pin { id: None, on: false });
	assert_eq!(held(&doc), (false, vec![]));
}

/// TI's form of a result with a variable: the number has the name, its text shows `name=`, and the variable has the
/// value in the unit of the page, with 14 digits.
#[test]
fn a_measurement_stored_to_a_variable_follows_the_figure() {
	let (mut doc, [a, _, c, ..]) = triangle();
	let of = vec![a, c];
	let at = Some([47.0, 38.0]);
	let kind = Measurement::Length;
	edit(&mut doc, GeometryEdit::Measure { kind, of, at });
	let number = page(&doc).objects.into_iter().find(|o| o.constructor == "length_pp");
	let length = number.expect("a length").id;
	let store = |doc: &mut Document, id: u32, name: &str| {
		let name = name.to_owned();
		let edit = GeometryEdit::Store { id, name };
		doc.apply(Edit::Geometry { pane: PANE, edit }).map(drop)
	};
	let value = |doc: &Document| {
		let v = doc.problem(0).expect("problem").variable("len");
		v.map(|v| v.value)
	};
	let text = |doc: &Document| {
		let g = page(doc);
		let t = g
			.objects
			.iter()
			.find(|o| o.constructor == "text_" && o.parents == [length]);
		t.and_then(|t| t.text.clone()).expect("text")
	};
	for bad in ["2x", "a b"] {
		assert!(store(&mut doc, length, bad).is_err(), "{bad}");
	}
	assert!(store(&mut doc, a, "len").is_err(), "a point has no value");
	store(&mut doc, length, "len").expect("stores");
	assert_eq!(
		(text(&doc).as_str(), value(&doc).as_deref()),
		("len=7.211 cm", Some("7.211102550928"))
	);
	assert_eq!(page(&doc).stored_to(length), Some("len"));
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	assert!(xml.contains("<gg:lbl>len</gg:lbl><gg:stat>8208</gg:stat>"), "{xml}");

	let [x, y] = page(&doc)
		.objects
		.iter()
		.find(|o| o.id == a)
		.and_then(|o| o.at)
		.expect("placed");
	edit(&mut doc, GeometryEdit::Move(vec![(a, [x - 1.0, y])]));
	let moved = value(&doc).expect("stays");
	assert_ne!(moved, "7.211102550928");
	assert!(
		text(&doc).starts_with("len=") && !text(&doc).contains("7.211"),
		"{}",
		text(&doc)
	);
	doc.undo().expect("undo");
	assert_eq!(value(&doc).as_deref(), Some("7.211102550928"));

	// Without its link the text keeps the name, as in TI's software, and the variable its last value.
	store(&mut doc, length, "").expect("ends");
	edit(&mut doc, GeometryEdit::Move(vec![(a, [x - 1.0, y])]));
	assert_eq!(value(&doc).as_deref(), Some("7.211102550928"));
	assert!(text(&doc).starts_with("len=") && page(&doc).stored_to(length).is_none());
	assert_eq!(object(&doc, length, "stat"), "16");
}

fn object(doc: &Document, id: u32, field: &str) -> String {
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	let from = &xml[xml.find(&format!("<gg:id>{id}</gg:id>")).expect("the object")..];
	let value = from.split_once(&format!("<gg:{field}>")).expect("the field").1;
	value.split("</gg:").next().unwrap_or_default().to_owned()
}

/// Link To, with the numbers of TI's run: a length moves its second point, a typed number shows the value, and both go
/// on with the variable, as it does with them.
#[test]
fn a_number_linked_to_a_variable_and_the_variable_follow_each_other() {
	let mut doc = Document::new(NewApp::Geometry);
	let set = |doc: &mut Document, name: &str, value: &str| {
		let variable = nspire_doc::sym::Variable::new(name, nspire_doc::sym::VarKind::Number, value);
		doc.apply(Edit::SetVariable { problem: 0, variable }).map(drop)
	};
	let link = |doc: &mut Document, id: u32, name: &str| {
		let name = name.to_owned();
		let edit = GeometryEdit::Link { id, name };
		doc.apply(Edit::Geometry { pane: PANE, edit }).map(drop)
	};
	let var = |doc: &Document, name: &str| doc.problem(0).unwrap().variable(name).map(|v| v.value);
	for (name, value) in [("a", "2."), ("b", "3.5"), ("l", "8")] {
		set(&mut doc, name, value).unwrap();
	}
	let text = edit(
		&mut doc,
		GeometryEdit::AddText {
			at: [36.0, 57.0],
			text: "8".into(),
		},
	);
	let [p, q, r] = [[36.0, 51.0], [44.0, 51.0], [40.0, 45.0]].map(|at| edit(&mut doc, GeometryEdit::AddPoint { at }));
	let segment = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Segment,
			parents: vec![p, q],
		},
	);
	let triangle = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Triangle,
			parents: vec![p, q, r],
		},
	);
	let measure = |doc: &mut Document, kind, of: u32| {
		let at = Some([38.0, 54.0]);
		edit(doc, GeometryEdit::Measure { kind, of: vec![of], at });
		let objects = page(doc).objects;
		let shown = objects.iter().rfind(|o| o.parents == [of] && o.class == "number");
		shown.expect("a number").id
	};
	let length = measure(&mut doc, Measurement::Length, segment);
	let area = measure(&mut doc, Measurement::Area, triangle);
	let shown = |doc: &Document, id: u32| {
		let page = page(doc);
		let by = |o: &&nspire_doc::apps::FigObject| o.id == id || o.class == "text" && o.parents == [id];
		page.objects
			.iter()
			.filter(by)
			.find_map(|o| o.text.clone())
			.expect("a text")
	};
	link(&mut doc, text, "A").expect("a text that is a number");
	link(&mut doc, length, "b").expect("a length");
	assert_eq!(
		(shown(&doc, text), shown(&doc, length)),
		("a=2.".into(), "b=3.5 cm".into())
	);
	assert_eq!(point_at(&doc, q), Pt::new(39.5, 51.0));
	let own = page(&doc)
		.objects
		.iter()
		.find(|o| o.constructor == "num_")
		.expect("its number")
		.id;
	let fields = ["num", "cpr", "apre", "tge", "lbl", "stat"];
	assert_eq!(fields.map(|f| object(&doc, own, f)), ["2", "1", "9", "2.", "a", "8208"]);
	assert_eq!(
		fields.map(|f| object(&doc, length, f)),
		["3.5", "0", "4", "3.5", "b", "8208"]
	);
	assert_eq!(
		(var(&doc, "a"), var(&doc, "b")),
		(Some("2.".into()), Some("3.5".into()))
	);
	// One number a variable; an area and a name that the problem lacks take no value.
	for (id, name) in [(length, "a"), (area, "l"), (area, "zz"), (p, "l")] {
		assert!(link(&mut doc, id, name).is_err(), "{name}");
	}

	// The variables change elsewhere, and one step takes it all back.
	set(&mut doc, "a", "5").unwrap();
	set(&mut doc, "b", "6").unwrap();
	assert_eq!(
		(shown(&doc, text), shown(&doc, length)),
		("a=5".into(), "b=6 cm".into())
	);
	assert_eq!(point_at(&doc, q), Pt::new(42.0, 51.0));
	assert_eq!(
		(object(&doc, own, "tge"), object(&doc, length, "tge")),
		("5".into(), "6".into())
	);
	doc.undo();
	assert_eq!(
		(shown(&doc, length), point_at(&doc, q)),
		("b=3.5 cm".into(), Pt::new(39.5, 51.0))
	);
	// The file has 13 decimals of a number: a smaller one is told by its text.
	for (value, text_of) in [
		("1.\u{F000}−20", "a=0.00000000000000000001"),
		("2.\u{F000}−20", "a=0.00000000000000000002"),
		("1.2345678901234\u{F000}−20", "a=0.0000000000000000000123456789"),
	] {
		set(&mut doc, "a", value).unwrap();
		edit(&mut doc, GeometryEdit::Move(vec![(r, [40.0, 44.0])]));
		assert_eq!(var(&doc, "a").as_deref(), Some(value));
		assert_eq!(shown(&doc, text), text_of);
	}
	set(&mut doc, "a", "5").unwrap();
	// A length cannot be negative: the variable keeps its value, as in TI's software.
	let refused = set(&mut doc, "b", "−2").expect_err("no such length").to_string();
	assert!(refused.contains(nspire_doc::apps::IN_USE), "{refused}");
	assert_eq!(var(&doc, "b").as_deref(), Some("3.5"));

	// A drag gives the variable the new length.
	edit(&mut doc, GeometryEdit::Move(vec![(q, [36.0, 56.0])]));
	assert_eq!(
		(var(&doc, "b").as_deref(), object(&doc, length, "tge").as_str()),
		(Some("5."), "")
	);
	// Store Var of a typed number, then Unlink: the text keeps the name.
	let store = |doc: &mut Document, id: u32, name: &str| {
		let name = name.to_owned();
		edit(doc, GeometryEdit::Store { id, name });
	};
	let typed = edit(
		&mut doc,
		GeometryEdit::AddText {
			at: [50.0, 57.0],
			text: "8".into(),
		},
	);
	store(&mut doc, typed, "tt");
	assert_eq!((shown(&doc, typed), var(&doc, "tt")), ("tt=8".into(), Some("8".into())));
	store(&mut doc, text, "");
	set(&mut doc, "a", "9").unwrap();
	assert_eq!(
		(shown(&doc, text), object(&doc, own, "stat")),
		("a=5".into(), "16".into())
	);
	assert_eq!(page(&doc).typed_number(text), Some(5.0));
}

/// Two pages that ask for different values of the same variables end with an error, not in a circle.
#[test]
fn numbers_that_contradict_each_other_end() {
	let mut doc = Document::new(NewApp::Geometry);
	let points = [36.0, 40.0, 48.0].map(|x| edit(&mut doc, GeometryEdit::AddPoint { at: [x, 50.0] }));
	let mut lengths = Vec::new();
	for of in [[points[0], points[1]], [points[2], points[1]]] {
		let (kind, at) = (Measurement::Length, None);
		edit(
			&mut doc,
			GeometryEdit::Measure {
				kind,
				of: of.to_vec(),
				at,
			},
		);
		lengths.push(
			page(&doc)
				.objects
				.iter()
				.rfind(|o| o.constructor == "length_pp")
				.expect("made")
				.id,
		);
	}
	for (id, name) in lengths.into_iter().zip(["a", "b"]) {
		let name = name.to_owned();
		edit(&mut doc, GeometryEdit::Store { id, name });
	}
	let at = nspire_doc::PageId { problem: 0, page: 0 };
	let clip = doc.copy_page(at).expect("a copy");
	doc.apply(Edit::PastePage { at, page: clip }).expect("a second page");
	let other = PaneId { page: 1, ..PANE };
	let moved = GeometryEdit::Move(vec![(points[2], [60.0, 50.0])]);
	let _ = doc.apply(Edit::Geometry {
		pane: other,
		edit: moved,
	});
	let variable = nspire_doc::sym::Variable::new("a", nspire_doc::sym::VarKind::Number, "7");
	let _ = doc.apply(Edit::SetVariable { problem: 0, variable });
}

/// TI's own labels of a segment and a circle: the corner is the place at `t` (of the segment, or an angle) plus
/// `dx dy`. They follow the figure and go with their object.
#[test]
fn a_label_of_a_line_or_a_circle_follows_it() {
	let (mut doc, [a, b, c, segment, _]) = triangle();
	let circle = edit(&mut doc, GeometryEdit::AddCircle { centre: c, radius: 2.0 });
	let place = |doc: &Document, id: u32| {
		let g = page(doc);
		let o = g.objects.iter().find(|o| o.id == id).expect("there");
		Pt::new(o.at.expect("placed")[0], o.at.expect("placed")[1])
	};
	let label = |doc: &Document, of: u32| {
		let g = page(doc);
		g.objects.into_iter().find(|o| o.class == "label" && o.parents == [of])
	};
	let [pa, pb, pc] = [a, b, c].map(|id| place(&doc, id));
	let middle = (pa + pb) * 0.5;
	let name = |id: u32, name: &str, at: Pt| GeometryEdit::Label {
		id,
		name: name.to_owned(),
		at: [at.x, at.y],
	};
	// Off the segment by 0.3 across it.
	let off = (pb - pa).unit().expect("a direction").perp() * 0.3;
	edit(&mut doc, name(segment, "s", middle + off));
	edit(&mut doc, name(circle, "k", pc + Pt::new(0.0, 2.5)));
	let s = label(&doc, segment).expect("the segment's label");
	assert_eq!((s.constructor.as_str(), s.text.as_deref()), ("lbl_l", Some("s")));
	assert!((s.param("t").expect("t") - 0.5).abs() < 1e-9, "{s:?}");
	assert!(Pt::new(s.param("dx").expect("dx"), s.param("dy").expect("dy")).dist(off) < 1e-9);
	let k = label(&doc, circle).expect("the circle's label");
	assert_eq!(k.constructor, "lbl_c");
	assert!(
		(k.param("t").expect("t") - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
		"{k:?}"
	);
	assert_eq!(k.param("dy"), Some(0.5));

	let by = Pt::new(2.0, 1.0);
	let to = |p: Pt| [p.x + by.x, p.y + by.y];
	edit(&mut doc, GeometryEdit::Move(vec![(b, to(pb)), (c, to(pc))]));
	let after = (pa + pb + by) * 0.5 + off;
	assert!(place(&doc, s.id).dist(after) < 1e-9);
	assert!(place(&doc, k.id).dist(pc + by + Pt::new(0.0, 2.5)) < 1e-9);

	edit(&mut doc, name(segment, "", middle));
	assert!(label(&doc, segment).is_none());
	edit(&mut doc, GeometryEdit::Delete(vec![circle]));
	assert!(label(&doc, circle).is_none());
	let bad = name(s.id, "t", middle);
	assert!(doc.apply(Edit::Geometry { pane: PANE, edit: bad }).is_err());
}

/// Where TI's software puts a point on a conic through five points by its `t`: it counts from the first point.
#[test]
fn a_point_on_a_conic_through_five_points_stands_where_tis_software_puts_it() {
	for (hyperbola, turn, centre, t, want) in [
		(
			false,
			0.5,
			[39.0, 54.0],
			-1.060_627_151_453_1,
			[37.934_738_016_517_8, 54.484_963_827_617_5],
		),
		(
			true,
			0.2,
			[46.0, 54.0],
			-0.410_483_186_378_6,
			[47.435_066_958_611_2, 55.765_115_628_349_9],
		),
		(
			true,
			1.7,
			[53.0, 54.0],
			0.261_837_923_654_8,
			[53.112_448_849_202_3, 55.053_377_431_459_6],
		),
		(
			false,
			2.0,
			[60.0, 54.0],
			-3.572_644_941_824_3,
			[60.585_971_878_806_9, 52.134_806_297_056_7],
		),
	] {
		let mut doc = Document::new(NewApp::Geometry);
		let points = [0.3f64, 1.2, 2.4, 3.6, 5.1].map(|a| {
			let (s, c) = a.sin_cos();
			let (x, y) = if hyperbola {
				((1.0 + s * s).sqrt().copysign(c), s)
			} else {
				(2.0 * c, s)
			};
			let (s, c) = f64::sin_cos(turn);
			edit(
				&mut doc,
				GeometryEdit::AddPoint {
					at: [centre[0] + x * c - y * s, centre[1] + x * s + y * c],
				},
			)
		});
		let kind = Construct::Conic5;
		let on = edit(
			&mut doc,
			GeometryEdit::Add {
				kind,
				parents: points.to_vec(),
			},
		);
		let id = edit(&mut doc, GeometryEdit::AddPointOn { on, at: want });
		let made = page(&doc).objects.into_iter().find(|o| o.id == id).expect("the point");
		let ours = made.param("t").expect("t");
		assert!((ours - t).abs() < 1e-6, "{hyperbola} {turn}: {ours}, TI {t}");
	}
}

/// The labels that TI's software gave an arc, a triangle, a polygon, a parabola and a conic through five points: with
/// the corner where TI put it, the place on the object is TI's.
#[test]
fn a_label_of_an_arc_a_polygon_or_a_conic_is_stored_as_in_tis_software() {
	let conic = [[57.0, 45.0], [60.0, 47.0], [63.0, 45.0], [60.0, 43.0], [62.0, 46.5]];
	let (arc, sides) = (
		[[35.5, 53.0], [38.0, 56.0], [40.0, 53.0]],
		[[43.0, 53.0], [46.0, 58.0], [49.0, 53.0]],
	);
	let polygon = [[51.0, 53.0], [51.0, 57.0], [54.0, 58.0], [56.0, 54.0]];
	for (kind, points, ctor, corner, stored) in [
		(
			Some(Construct::Arc),
			&arc[..],
			"lbl_ca",
			[36.4407232704403, 55.3466981132075],
			[0.3219327135256, 0.1332246229947, -0.1709505340097],
		),
		(
			Some(Construct::Triangle),
			&sides[..],
			"lbl_pol",
			[44.5916666666667, 55.4473270440252],
			[0.5003422123566, 0.0906400295967, -0.054384017758],
		),
		(
			None,
			&polygon[..],
			"lbl_pol",
			[51.0319182389937, 54.9441823899371],
			[0.4860455974843, 0.0319182389937, 0.0],
		),
		(
			Some(Construct::Parabola),
			&[[50.0, 42.0], [50.0, 41.0]][..],
			"lbl_gco",
			[47.0067610062893, 43.1705974842767],
			[1.4806139416805, -0.0320111103497, -0.0216201600219],
		),
		(
			Some(Construct::Conic5),
			&conic[..],
			"lbl_gco",
			[58.176572327044, 46.4913522012579],
			[0.4800052228032, 0.0367600152132, -0.0691641880347],
		),
	] {
		let mut doc = Document::new(NewApp::Geometry);
		let parents: Vec<u32> = (points.iter())
			.map(|&at| edit(&mut doc, GeometryEdit::AddPoint { at }))
			.collect();
		let moved = parents[0];
		let of = match kind {
			Some(kind) => edit(&mut doc, GeometryEdit::Add { kind, parents }),
			None => edit(&mut doc, GeometryEdit::AddPolygon(parents)),
		};
		let name = "x".to_owned();
		let label = edit(
			&mut doc,
			GeometryEdit::Label {
				id: of,
				name,
				at: corner,
			},
		);
		let o = |doc: &Document| page(doc).objects.into_iter().find(|o| o.id == label).expect("there");
		let made = o(&doc);
		assert_eq!((made.constructor.as_str(), &made.parents[..]), (ctor, &[of][..]));
		for (key, v) in ["t", "dx", "dy"].into_iter().zip(stored) {
			let ours = made.param(key).expect(key);
			assert!((ours - v).abs() < 1e-9, "{ctor} {key}: {ours}, TI {v}");
		}
		// It follows the object.
		let to = [points[0][0] - 0.3, points[0][1] + 0.4];
		edit(&mut doc, GeometryEdit::Move(vec![(moved, to)]));
		assert_ne!(o(&doc).at, made.at, "{ctor}");
	}
}

/// TI's own results of these expressions with a picked 5: it asks for names in the alphabet's order, and reads the
/// variables and functions of the problem by itself.
#[test]
fn calculate_reads_functions_and_the_problems_variables() {
	let (mut doc, [a, b, ..]) = triangle();
	for (name, kind, value) in [
		("m", nspire_doc::sym::VarKind::Number, "7"),
		("f1", nspire_doc::sym::VarKind::Function, "x^2/9-6"),
		("f2", nspire_doc::sym::VarKind::Function, "f2(x)+1"),
	] {
		let mut variable = nspire_doc::sym::Variable::new(name, kind, value);
		variable.params = name.starts_with('f').then(|| "x".to_owned());
		doc.apply(Edit::SetVariable { problem: 0, variable }).expect("stores");
	}
	let mut measure = |of: Vec<u32>| {
		let (kind, at) = (Measurement::Length, Some([44.0, 29.0]));
		edit(&mut doc, GeometryEdit::Measure { kind, of, at }) - 1
	};
	let eight = measure(vec![a, b]);
	edit(&mut doc, GeometryEdit::Move(vec![(b, [45.0, 30.0])]));
	let far = edit(&mut doc, GeometryEdit::AddPoint { at: [42.0, 30.0] });
	let (kind, at) = (Measurement::Length, Some([44.0, 25.0]));
	let two = edit(
		&mut doc,
		GeometryEdit::Measure {
			kind,
			of: vec![a, far],
			at,
		},
	) - 1;
	let mut y = 40.0;
	let mut calculate = |text: &str, values: Vec<u32>| {
		y += 1.0;
		let at = [30.0, y];
		let text = edit(&mut doc, GeometryEdit::AddText { at, text: text.into() });
		let asked = page(&doc).variables(text);
		let at = [50.0, y];
		let done = doc.apply(Edit::Geometry {
			pane: PANE,
			edit: GeometryEdit::Calculate { text, values, at },
		});
		let g = page(&doc);
		let n = g.objects.iter().rev().find(|o| o.constructor == "calc");
		(asked, done.is_ok().then(|| n.and_then(|n| n.value)).flatten())
	};
	let asked = |names: &[&str]| Some(names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>());
	for (text, value) in [
		("a*2", 10.0),
		("nCr(a,2)", 10.0),
		("sum({1,2,a})", 8.0),
		("f1(a)", -29.0 / 9.0),
		("round(a/3,2)", 1.67),
		("a!", 120.0),
		("a+m", 12.0),
	] {
		let (names, v) = calculate(text, vec![eight]);
		assert_eq!(names, asked(&["a"]), "{text}");
		assert!(v.is_some_and(|v| (v - value).abs() < 1e-9), "{text}: {v:?}");
	}
	assert_eq!(calculate("b-a", vec![two, eight]), (asked(&["a", "b"]), Some(3.0)));
	assert_eq!(calculate("m^2", vec![]), (asked(&[]), Some(49.0)));
	// A function that calls itself, a list, a sequence and a store.
	for refused in ["f2(a)", "{a,2}", "seq(i,i,1,a)", "a\u{2192}b"] {
		assert_eq!(calculate(refused, vec![eight]), (None, None), "{refused}");
	}

	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	for want in [
		"<gg:vars>a f1 </gg:vars><gg:type>0 1 </gg:type><gg:iobj>1 </gg:iobj>",
		"<gg:vars>a b </gg:vars><gg:type>0 0 </gg:type><gg:iobj>1 2 </gg:iobj>",
		"<gg:vars>m </gg:vars><gg:type>1 </gg:type><gg:iobj></gg:iobj>",
	] {
		assert!(xml.contains(want), "{want}: {xml}");
	}
	// The results follow the figure, the picked numbers in the stored order.
	edit(&mut doc, GeometryEdit::Move(vec![(b, [46.0, 30.0])]));
	let values: Vec<f64> = page(&doc)
		.objects
		.iter()
		.filter(|o| o.constructor == "calc")
		.filter_map(|o| o.value)
		.collect();
	assert_eq!(values, [12.0, 15.0, 9.0, -2.0, 2.0, 720.0, 13.0, 4.0, 49.0]);

	// `iobj` says which of the numbers each variable has: here `a` the second one and `b` the first.
	let mut pkg = nspire_tns::Package::read(&doc.save().expect("saves")).expect("reads");
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.expect("a problem");
	let xml = String::from_utf8(e.decode().expect("decodes")).expect("text");
	let xml = xml.replacen("iobj>1 2 <", "iobj>2 1 <", 1);
	*e = nspire_tns::RawEntry::new_file("Problem1.xml", xml.as_bytes()).expect("packs");
	let mut doc = Document::open(&pkg.write().expect("writes")).expect("opens");
	edit(&mut doc, GeometryEdit::Move(vec![(b, [47.0, 30.0])]));
	let g = page(&doc);
	let values: Vec<_> = g
		.objects
		.iter()
		.filter(|o| o.constructor == "calc")
		.map(|o| o.value)
		.collect();
	assert_eq!(values[7], Some(-5.0));
}

/// A text that is one number can be picked for Calculate: TI ties a number to it, one for all its uses.
#[test]
fn calculate_takes_a_number_typed_as_a_text() {
	let (mut doc, _) = triangle();
	let mut write = |at: [f64; 2], text: &str| edit(&mut doc, GeometryEdit::AddText { at, text: text.into() });
	let half = write([30.0, 40.0], "\u{2212}2.5");
	let words = write([30.0, 42.0], "5 cm");
	let sum = write([30.0, 44.0], "a+b*c");
	let calculate = |values: Vec<u32>| Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Calculate {
			text: sum,
			values,
			at: [50.0, 50.0],
		},
	};
	assert!(doc.apply(calculate(vec![half, half, words])).is_err());
	for _ in 0..2 {
		doc.apply(calculate(vec![half; 3])).expect("calculates");
	}
	let g = page(&doc);
	let of = |ctor: &str| g.objects.iter().filter(|o| o.constructor == ctor).collect::<Vec<_>>();
	let results: Vec<_> = of("calc").iter().map(|o| o.value).collect();
	assert_eq!(results, [Some(3.75), Some(3.75)]);
	let [number] = of("num_")[..] else {
		panic!("one number for the text")
	};
	assert_eq!(number.value, Some(-2.5));
	assert!(of("r_textref").iter().any(|o| o.parents == [half, number.id]));
}

/// Adds `text`, calculates it with `values` and gives the result's id.
fn result_of(doc: &mut Document, text: &str, values: Vec<u32>) -> u32 {
	let text = edit(
		doc,
		GeometryEdit::AddText {
			at: [30.0, 40.0],
			text: text.into(),
		},
	);
	edit(
		doc,
		GeometryEdit::Calculate {
			text,
			values,
			at: [50.0, 57.0],
		},
	);
	page(doc)
		.objects
		.iter()
		.filter(|o| o.constructor == "calc")
		.map(|o| o.id)
		.max()
		.expect("a result")
}

/// `k+1` stored to `k` would add one at every edit of the page.
#[test]
fn a_result_is_not_stored_to_a_variable_that_it_reads() {
	let (mut doc, [a, ..]) = triangle();
	let set = |doc: &mut Document, name: &str, kind, value: &str| {
		let mut variable = Variable::new(name, kind, value);
		variable.params = (kind == VarKind::Function).then(|| "x".to_owned());
		doc.apply(Edit::SetVariable { problem: 0, variable }).expect("sets");
	};
	set(&mut doc, "k", VarKind::Number, "1.");
	set(&mut doc, "m", VarKind::Number, "4.");
	set(&mut doc, "f", VarKind::Function, "x+k");
	set(&mut doc, "g", VarKind::Function, "x+1");
	let store = |id, name: &str| Edit::Geometry {
		pane: PANE,
		edit: GeometryEdit::Store { id, name: name.into() },
	};
	let direct = result_of(&mut doc, "k+1", vec![]);
	let called = result_of(&mut doc, "f(2)", vec![]);
	let picked = result_of(&mut doc, "z*2", vec![direct]);
	for id in [direct, called, picked] {
		assert!(doc.apply(store(id, "K")).is_err(), "{id}");
	}
	// By way of another stored result.
	doc.apply(store(direct, "m")).expect("stores");
	let round = result_of(&mut doc, "m+1", vec![]);
	assert!(doc.apply(store(round, "k")).is_err());
	doc.apply(store(round, "n")).expect("stores");
	// A function that makes the loop afterwards leaves the variable alone.
	let later = result_of(&mut doc, "g(1)", vec![]);
	doc.apply(store(later, "q")).expect("stores");
	set(&mut doc, "g", VarKind::Function, "x+q");
	for x in [41.0, 42.0] {
		edit(&mut doc, GeometryEdit::Move(vec![(a, [x, 31.0])]));
	}
	let value = |doc: &Document, n: &str| doc.problem(0).expect("problem").variable(n).map(|v| v.value);
	assert_eq!(
		["k", "m", "n", "q"].map(|n| value(&doc, n)),
		["1.", "2.", "3.", "2."].map(|v| Some(v.to_owned()))
	);
}

#[test]
fn a_small_or_a_large_result_is_stored_in_full() {
	for (text, want) in [
		("10^(\u{2212}20)", "1.\u{F000}\u{2212}20"),
		("10^300", "1.\u{F000}300"),
		("1/3", "0.33333333333333"),
	] {
		let (mut doc, _) = triangle();
		let id = result_of(&mut doc, text, vec![]);
		edit(&mut doc, GeometryEdit::Store { id, name: "z".into() });
		assert_eq!(doc.problem(0).expect("problem").variable("z").expect("z").value, want);
	}
}

/// A group of edits that locks a variable and then fails leaves the history of the document.
#[test]
fn a_failed_lock_keeps_the_history() {
	let (mut doc, _) = triangle();
	let set = |n: &str| Edit::SetVariable {
		problem: 0,
		variable: Variable::new(n, VarKind::Number, "1."),
	};
	doc.apply(set("k")).expect("sets");
	let lock = Edit::LockVariable {
		problem: 0,
		name: "k".into(),
		locked: true,
	};
	assert!(doc.apply_all(vec![lock, set("k")]).is_err());
	doc.apply(set("q")).expect("sets");
	doc.undo();
	assert!(doc.can_undo());
}

/// The parts of the lines and rays that show, in whole page units.
fn shown_parts(doc: &Document) -> std::collections::BTreeMap<u32, [i64; 2]> {
	let g = page(doc);
	let (fig, ti) = g.figure();
	let parts = g.line_parts(&fig.shapes(), &ti);
	parts
		.into_iter()
		.map(|(id, p)| (id, p.map(|t| t.round() as i64)))
		.collect()
}

#[test]
fn a_line_shows_the_part_that_the_document_gives_and_its_ends_move() {
	let (mut doc, [a, b, c, ..]) = triangle();
	let at = |id| point_at(&doc, id);
	let far = at(a) + (at(b) - at(a)).unit().expect("two places") * 20.0;
	let line = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Line,
			parents: vec![a, b],
		},
	);
	let ray = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Ray,
			parents: vec![a, c],
		},
	);
	let long = 2 + point_at(&doc, a).dist(point_at(&doc, b)).round() as i64;
	assert_eq!(shown_parts(&doc)[&line], [-6, long.max(6)]);
	assert_eq!(shown_parts(&doc)[&ray][0], 0, "a ray starts at its point");
	// It goes on past a point on it, not past a mirror image.
	edit(
		&mut doc,
		GeometryEdit::AddPointOn {
			on: line,
			at: [far.x, far.y],
		},
	);
	let beside = edit(&mut doc, GeometryEdit::AddPoint { at: [90.0, 45.0] });
	edit(
		&mut doc,
		GeometryEdit::Transform {
			kind: Transform::Reflection,
			of: beside,
			by: line,
			value: None,
			at: [0.0, 0.0],
		},
	);
	assert_eq!(shown_parts(&doc)[&line], [-6, 22]);
	let before = doc.save().expect("saves");
	edit(
		&mut doc,
		GeometryEdit::Extent {
			id: line,
			extent: [-15.0, 3.0],
		},
	);
	// As in TI's software, the points on the line stay on the part that shows.
	assert_eq!(shown_parts(&doc)[&line], [-15, 22]);
	// Numbers that version 1.0.1 wrote for lines across the page.
	for (id, extent) in [(line, [-6.0, 6.0]), (ray, [0.0, 30.0])] {
		edit(&mut doc, GeometryEdit::Extent { id, extent });
	}
	assert_eq!((shown_parts(&doc)[&line], shown_parts(&doc)[&ray]), ([-6, 22], [0, 30]));
	let again = Document::open(&doc.save().expect("saves")).expect("opens");
	assert_eq!(shown_parts(&again), shown_parts(&doc));
	for _ in 0..3 {
		doc.undo().expect("undoes");
	}
	assert_eq!(doc.save().expect("saves"), before);
	for (id, extent) in [(line, [3.0, 3.0]), (line, [0.0, f64::NAN]), (a, [0.0, 1.0])] {
		let edit = GeometryEdit::Extent { id, extent };
		assert!(doc.apply(Edit::Geometry { pane: PANE, edit }).is_err());
	}
}

#[test]
fn a_line_goes_past_its_intersection_points() {
	let (mut doc, [a, b, ..]) = triangle();
	let line = edit(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Line,
			parents: vec![a, b],
		},
	);
	let centre = edit(&mut doc, GeometryEdit::AddPoint { at: [60.0, 30.0] });
	let circle = edit(&mut doc, GeometryEdit::AddCircle { centre, radius: 3.0 });
	assert_eq!(shown_parts(&doc)[&line], [-6, 10]);
	edit(&mut doc, GeometryEdit::AddIntersection { a: line, b: circle });
	assert_eq!(shown_parts(&doc)[&line], [-6, 25]);
}

#[test]
fn lines_of_1_0_1_still_cross_the_page() {
	let old = include_bytes!("geometry/lines-1.0.1.tns");
	let mut doc = Document::open(old).expect("opens");
	let parts = shown_parts(&doc);
	assert_eq!((parts[&25], parts[&26]), ([-1000, 1000], [0, 1000]));
	// A new line beside them is as long as TI's, also after the next opening.
	let line = edit(
		&mut doc,
		GeometryEdit::AddLine {
			from: 22,
			toward: [45.0, 30.0],
			ray: false,
		},
	);
	let transform = GeometryEdit::Transform {
		kind: Transform::Symmetry,
		of: line,
		by: 24,
		value: None,
		at: [0.0, 0.0],
	};
	let image = edit(&mut doc, transform);
	let doc = Document::open(&doc.save().expect("saves")).expect("opens");
	assert_eq!(
		(shown_parts(&doc)[&line], shown_parts(&doc)[&image]),
		([-2, 6], [-6, 6])
	);
	assert_eq!(shown_parts(&doc)[&25], [-1000, 1000]);
	// TI's software writes the same numbers and means them.
	let mut pkg = nspire_tns::Package::read(old).expect("reads");
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Document.xml")
		.expect("Document.xml");
	let xml = String::from_utf8(e.decode().expect("decodes")).expect("text");
	let xml = xml.replacen(
		"<settings>",
		"<properties><product>28</product></properties><settings>",
		1,
	);
	*e = nspire_tns::RawEntry::new_file("Document.xml", xml.as_bytes()).expect("packs");
	let ti = Document::open(&pkg.write().expect("writes")).expect("opens");
	let parts = shown_parts(&ti);
	assert_eq!((parts[&25], parts[&26][0]), ([-6, 12], 0));
	// So do its lines on a page or in a pane that is pasted into a document of this library.
	let mut ours = Document::empty();
	let first = PageId { problem: 0, page: 0 };
	let page = ti.copy_page(first).expect("copies");
	let app = ti.copy_app(PANE).expect("copies");
	let second = PageId { problem: 0, page: 1 };
	ours.apply(Edit::PasteApp { pane: PANE, app }).expect("pastes");
	ours.apply(Edit::PastePage { at: second, page }).expect("pastes");
	for _ in 0..2 {
		ours = Document::open(&ours.save().expect("saves")).expect("opens");
		assert_eq!(shown_parts(&ours), parts);
	}
	ours.apply(Edit::DeletePage { page: first }).expect("deletes");
	assert_eq!(shown_parts(&ours), parts);
}

/// Version 1.0.1 wrote a length for a place on a line or ray through two points and on an image of such a line: points
/// 27, 28 and 32 and the slope's text 30. They stay where they were, a move of the line keeps them on it, and the file
/// then holds TI's fraction.
#[test]
fn places_on_lines_of_1_0_1_stay_where_they_were() {
	let mut doc = Document::open(include_bytes!("geometry/lines-1.0.1.tns")).expect("opens");
	let near = |a: Pt, b: [f64; 2]| a.dist(Pt::new(b[0], b[1])) < 1e-6;
	let text = |doc: &Document| {
		let g = page(doc);
		let (fig, ti) = g.figure();
		g.texts(&fig.shapes(), &ti)[&30].1
	};
	let t = |doc: &Document, id: u32| {
		let xml = doc.pane(PANE).expect("pane").element().to_xml();
		let own = xml.split_once(&format!("<gg:id>{id}</gg:id>")).expect("the object").1;
		own.split_once("<gg:t>")
			.expect("its place")
			.1
			.split_once('<')
			.expect("ends")
			.0
			.to_owned()
	};
	for (id, at) in [(27, [46.0, 38.0]), (28, [50.0, 30.0]), (32, [77.0, 26.0])] {
		assert!(near(point_at(&doc, id), at), "{id}: {:?}", point_at(&doc, id));
	}
	assert!(near(text(&doc), [49.0, 40.0]), "{:?}", text(&doc));
	assert_eq!([27, 28, 30, 32].map(|id| t(&doc, id)), ["10", "10", "13.4", "5"]);
	edit(&mut doc, GeometryEdit::Move(vec![(22, [40.0, 32.0])]));
	assert_eq!([27, 28, 32].map(|id| t(&doc, id)), ["2", "0.5", "1"]);
	let again = Document::open(&doc.save().expect("saves")).expect("opens");
	assert!(near(point_at(&again, 27), [46.0, 36.0]), "{:?}", point_at(&again, 27));
	assert_eq!(text(&again), text(&doc));
}
