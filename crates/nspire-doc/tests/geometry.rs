//! The figure of a Graphs & Geometry page: TI's construction read as objects built on their parents, and the
//! edits that add, move, name and delete them as TI writes them. With `NSPIRE_DOC_CORPUS` set, every Graphs &
//! Geometry page of the corpus reads and an added point undoes to the original bytes.
//!
//! With `NSPIRE_TI_SAMPLES=DIR` the documents are also written there, to open in TI's software.

use nspire_doc::apps::{Construct, FigObject, Geometry, GeometryEdit};
use nspire_doc::{AppKind, Document, Edit, NewApp, PaneId};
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

fn keep(doc: &Document, name: &str) {
	if let Some(dir) = std::env::var_os("NSPIRE_TI_SAMPLES") {
		let path = std::path::Path::new(&dir).join(format!("{name}.tns"));
		std::fs::write(&path, doc.save().expect("saves")).expect("sample written");
	}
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
		<gg:smrt>1</gg:smrt><gg:sm1>0</gg:sm1><gg:sm2>8</gg:sm2>"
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
		GeometryEdit::AddPointOn {
			on: s,
			at: [44.0, 30.0],
		},
		GeometryEdit::Delete(vec![999]),
		GeometryEdit::Rename {
			id: s,
			name: "s".into(),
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
			<gg:sm1>\u{2212}6</gg:sm1><gg:sm2>6</gg:sm2><gg:alco>65536</gg:alco><gg:acst>0</gg:acst><gg:apst>0</gg:apst>\
			<gg:apth>0</gg:apth><gg:asho>1</gg:asho><gg:ales>0</gg:ales><gg:lbl></gg:lbl><gg:stat>0</gg:stat>"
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
	let g = Geometry {
		scale: 1.0,
		unit: "cm".into(),
		view: None,
		scale_bar: false,
		objects,
	};
	let start = std::time::Instant::now();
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
