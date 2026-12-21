//! Analyze Conics as TI saves it.

use nspire_doc::apps::{ConicMark, ConicPart, GraphsEdit};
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
	for part in [
		"<gg:conic_foci></gg:conic_foci>",
		"<gg:chrs>4 1 2 1 0 0 (\n1 2 1 0 0 1 0\n5 3 2 1 0 0 ,\n2 4 1 0 0 2 \u{2212}2\n3 5 2 1 0 0 )\n</gg:chrs>",
		"<gg:chrs>4 1 2 1 0 0 (\n1 2 1 0 0 1 \n5 3 2 1 0 0 ,\n2 4 1 0 0 2 \n3 5 2 1 0 0 )\n</gg:chrs>",
		"<gg:text_><gg:dx>0</gg:dx><gg:dy>\u{2212}0.3</gg:dy><gg:t>0</gg:t></gg:text_>",
	] {
		assert!(xml.contains(part), "{part}\n{xml}");
	}
}
