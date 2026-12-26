//! Documents written by other tools.

#![allow(clippy::unwrap_used)]

use nspire_doc::apps::{
	App, CalculatorEdit, Construct, Edit3d, Geometry, GeometryEdit, GraphsEdit, HistoryEntry, Slider, SliderEdit,
	Window, data_world, view_3d,
};
use nspire_doc::{Document, Edit, NewApp, PaneId};

const P0: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// A Calculator document whose `Problem1.xml` is a plain deflated entry (method 8) with `xml` as its text.
fn plain_problem(edit: impl Fn(&str) -> String) -> Vec<u8> {
	with_problem(&Document::new(NewApp::Calculator), edit)
}

/// `doc` with the text of its `Problem1.xml` changed by `edit`.
fn with_problem(doc: &Document, edit: impl Fn(&str) -> String) -> Vec<u8> {
	let mut pkg = nspire_tns::Package::read(&doc.save().unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
	let xml = edit(&e.xml().unwrap());
	*e = nspire_tns::RawEntry::new_file("Problem1.xml", xml.as_bytes()).unwrap();
	pkg.write().unwrap()
}

/// Free tag spacing in another tool's plain entry (two spaces before an attribute, a line break inside a tag) still
/// saves after an edit: the entry stays plain, where TIXC refused its own output.
#[test]
fn edited_problem_with_free_spacing_still_saves() {
	for (what, from, to) in [
		("two spaces", "<prob ", "<prob  "),
		("a line break", "<prob ", "<prob\n"),
	] {
		let bytes = plain_problem(|xml| xml.replacen(from, to, 1));
		let mut doc = Document::open(&bytes).unwrap();
		assert_eq!(
			doc.save().unwrap(),
			bytes,
			"{what}: an unedited document saves unchanged"
		);
		doc.apply(Edit::Calculator {
			pane: P0,
			edit: CalculatorEdit::Push(HistoryEntry::new("1+1", "2")),
		})
		.unwrap();
		let saved = doc.save();
		assert!(
			saved.is_ok(),
			"{what}: the edited document cannot be saved: {:?}",
			saved.err()
		);
		let back = Document::open(&saved.unwrap()).unwrap();
		match back.pane(P0).unwrap().app().unwrap() {
			App::Calculator(c) => assert_eq!(c.entries.len(), 1, "{what}"),
			other => panic!("{what}: {other:?}"),
		}
		let pkg = nspire_tns::Package::read(&back.save().unwrap()).unwrap();
		let e = pkg.entries.iter().find(|e| e.name == "Problem1.xml").unwrap();
		assert_eq!(e.method, nspire_tns::METHOD_DEFLATE, "{what}: the entry stays plain");
	}
}

/// `xml` with TI's exponent sign (U+F000) in each decimal number of a page or of recorded data, and how many it found.
fn with_exponents(xml: &str) -> (String, usize) {
	let (mut out, mut found) = (String::new(), 0);
	for part in xml.split_inclusive('<') {
		let text = part.split_once('>').map_or("", |p| p.1.trim_end_matches('<'));
		let number = text.contains('.') && nspire_doc::apps::parse_number(text).is_some();
		if number && ["gg:", "dg:", "vst:"].iter().any(|p| part.starts_with(p)) {
			let new = match text.split_once('E') {
				Some((mantissa, exponent)) => format!(">{mantissa}\u{F000}{exponent}<"),
				None => format!(">{text}\u{F000}0<"),
			};
			out += &part.replacen(&format!(">{text}<"), &new, 1);
			found += 1;
		} else {
			out += part;
		}
	}
	(out, found)
}

/// TI writes `−0.000001` as `−1` U+F000 `−6`, on every kind of page.
#[test]
fn numbers_with_tis_exponent_sign_read_on_every_page() {
	let all = |doc: &Document| {
		let pane = doc.pane(P0).unwrap();
		let figure = Geometry::of(&pane).map(|g| {
			let (figure, ti) = g.figure();
			let parts = g.line_parts(&figure.shapes(), &ti);
			(figure.shapes(), std::collections::BTreeMap::from_iter(parts), g)
		});
		let text = format!(
			"{:?} {figure:?} {:?} {:?} {:?}",
			pane.app(),
			view_3d(pane.element()),
			pane.sliders(),
			data_world(doc.problem(0).unwrap().element()),
		);
		// The parameters of an object stay as they are written.
		text.replace("\\u{f000}0", "")
	};
	let parse = |text: &str| nspire_math::parse(text).unwrap();
	let line = |doc: &mut Document, at: [[f64; 2]; 2]| {
		for at in at {
			doc.apply(Edit::Geometry {
				pane: P0,
				edit: GeometryEdit::AddPoint { at },
			})
			.unwrap();
		}
		let figure = Geometry::of(&doc.pane(P0).unwrap()).unwrap();
		let points = figure.objects.iter().filter(|o| o.class == "point").map(|o| o.id);
		let parents = points.collect();
		doc.apply(Edit::Geometry {
			pane: P0,
			edit: GeometryEdit::Add {
				kind: Construct::Line,
				parents,
			},
		})
		.unwrap();
	};
	let graphs = |doc: &mut Document, edit: GraphsEdit| doc.apply(Edit::Graphs { pane: P0, edit }).unwrap();
	for (kind, least) in [
		(NewApp::Graphs, 30),
		(NewApp::Geometry, 20),
		(NewApp::DataStats, 3),
		(NewApp::DataQuest, 3),
	] {
		let name = format!("{kind:?}");
		let mut doc = Document::new(kind.clone());
		match kind {
			NewApp::Graphs => {
				line(&mut doc, [[40.5, 50.5], [47.25, 55.5]]);
				graphs(
					&mut doc,
					GraphsEdit::SetFunction {
						name: "f1".into(),
						expr: parse("x^2"),
					},
				);
				graphs(
					&mut doc,
					GraphsEdit::SetSequence {
						name: "u1".into(),
						expr: parse("u1(n-1)*0.8+2"),
						initial: vec![parse("1.5")],
						range: [1, 99, 1],
					},
				);
				graphs(
					&mut doc,
					GraphsEdit::SetWindow(Window {
						xmin: -4.5,
						xmax: 7.25,
						ymin: -0.5,
						ymax: 9.5,
					}),
				);
				let edit = Edit3d::SetFunction {
					name: "z1".into(),
					expr: parse("x*y"),
				};
				doc.apply(Edit::Graphs3d { pane: P0, edit }).unwrap();
			}
			NewApp::Geometry => line(&mut doc, [[40.5, 50.5], [47.25, 55.5]]),
			_ => {}
		}
		if !matches!(kind, NewApp::DataQuest) {
			let edit = SliderEdit::Add(Box::new(Slider::new("a")));
			doc.apply(Edit::Slider { pane: P0, edit }).unwrap();
		}
		let xml = doc.problem(0).unwrap().element().to_xml();
		let found = with_exponents(&xml).1;
		assert!(found >= least, "{name}: {found} numbers");
		let same = Document::open(&with_problem(&doc, str::to_owned)).unwrap();
		let back = Document::open(&with_problem(&doc, |xml| with_exponents(xml).0)).unwrap();
		assert_eq!(all(&back), all(&same), "{name}");
	}
}
