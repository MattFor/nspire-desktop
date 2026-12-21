//! Differential equations and equation templates on Graphs pages, saved as TI's software writes them.

use nspire_doc::apps::{DiffEq, DiffEqSettings, Equation, Graphs, GraphsEdit, Start};
use nspire_doc::{App, Document, Edit, Error, NewApp, PaneId};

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

fn apply(doc: &mut Document, edit: GraphsEdit) -> Result<(), Error> {
	doc.apply(Edit::Graphs { pane: PANE, edit }).map(|_| ())
}

fn problem_xml(doc: &Document) -> String {
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	back.problem(0).expect("problem").element().to_xml()
}

fn body(text: &str) -> Option<Equation> {
	Some(Equation {
		expr: text.into(),
		visible: true,
	})
}

#[test]
fn a_differential_equation_is_saved_as_ti_writes_it() {
	let mut doc = Document::new(NewApp::Graphs);
	let de = DiffEq {
		equations: vec![body("0.2*y1")],
		starts: vec![Start { x: 0.0, y: vec![1.0] }],
		..DiffEq::default()
	};
	apply(&mut doc, GraphsEdit::SetDiffEq(de)).expect("defined");
	let xml = problem_xml(&doc);
	for part in [
		"<e t=\"5\" f=\"1048576\" c=\"0\"><n>de1</n><v>&quot;DIFEQ&quot;</v><x>0,1,0,\u{2212}10,10,0.1,14,1,0.001,0,1,\
		 &quot;y1&quot;,1,0,1,1,\u{2212}1,4,1,&quot;&quot;,&quot;y1&quot;1,2,</x></e>",
		"<n>y1p</n><p>x,y1</p><v>0.2*y1</v>",
		"<gg:expr>0.2*y1</gg:expr><gg:prms>x,y1</gg:prms><gg:xtpe>1</gg:xtpe><gg:acol>65536</gg:acol>\
		 <gg:relv>0.2*y1</gg:relv><gg:lbl>y1p</gg:lbl><gg:stat>8208</gg:stat>",
		"<gg:systexpression><gg:id>30</gg:id><gg:par>22 23 24 25 26 27 28 29 </gg:par><gg:r_systexpr></gg:r_systexpr>\
		 <gg:lbl>DE1</gg:lbl><gg:stat>73744</gg:stat>",
		"<gg:diffeqfoc><gg:id>31</gg:id><gg:par>1 30 </gg:par><gg:rdfqfoc></gg:rdfqfoc><gg:asho>1</gg:asho>\
		 <gg:lbl>de1_1</gg:lbl>",
		"<gg:graphdfq><gg:id>32</gg:id><gg:par>31 </gg:par><gg:obj_seq><gg:i>0</gg:i></gg:obj_seq><gg:dfqn>DE1</gg:dfqn>\
		 <gg:dsln>1</gg:dsln><gg:deq1>1</gg:deq1><gg:deq2>2</gg:deq2>",
		"<gg:chrs>1 1 3 0 0 0 y1_1\n</gg:chrs>",
		"<gg:pton_gdfq_it><gg:n>0</gg:n><gg:xic>0</gg:xic><gg:yic>1</gg:yic><gg:iniv>*</gg:iniv></gg:pton_gdfq_it>",
	] {
		assert!(xml.contains(part), "{part}");
	}
	assert_eq!(xml.matches("<gg:graphdfq>").count(), 4);
	assert_eq!(xml.matches("<gg:pton_gdfq_it>").count(), 4);
	let read = doc.diff_eq(PANE).expect("a system");
	assert_eq!(read.name, "de1");
	assert_eq!(read.equations, [body("0.2*y1")]);
	assert_eq!(read.starts, [Start { x: 0.0, y: vec![1.0] }]);
	assert_eq!(read.solutions.len(), 4);
}

#[test]
fn a_system_keeps_its_looks_and_goes_with_delete_all() {
	let mut doc = Document::new(NewApp::Graphs);
	let empty = problem_xml(&doc);
	let one = DiffEq {
		equations: vec![body("-y1")],
		starts: vec![Start { x: 0.0, y: vec![1.0] }],
		..DiffEq::default()
	};
	apply(&mut doc, GraphsEdit::SetDiffEq(one)).expect("defined");
	let hide = GraphsEdit::SetVisible {
		name: "y1_1".into(),
		visible: false,
	};
	apply(&mut doc, hide).expect("hidden");
	let mut two = doc.diff_eq(PANE).expect("a system");
	two.equations.push(body("y1"));
	assert!(
		apply(&mut doc, GraphsEdit::SetDiffEq(two.clone())).is_err(),
		"the second unknown has no value at x₀"
	);
	two.starts[0].y.push(0.0);
	apply(&mut doc, GraphsEdit::SetDiffEq(two)).expect("two unknowns");
	let read = doc.diff_eq(PANE).expect("a system");
	assert_eq!(read.solutions.len(), 8);
	let first = &read.solutions[0];
	assert!(
		!first.visible && read.solutions[4].visible,
		"the hidden curve stays hidden"
	);
	assert_eq!((first.axes, read.solutions[4].axes), ([0, 1], [0, 2]));
	let mut odd = read.clone();
	odd.settings = DiffEqSettings {
		range: [5.0, 1.0, 0.1],
		..DiffEqSettings::default()
	};
	assert!(apply(&mut doc, GraphsEdit::SetDiffEq(odd)).is_err());
	apply(&mut doc, GraphsEdit::DeleteAll).expect("deleted");
	assert_eq!(doc.diff_eq(PANE), None);
	let xml = problem_xml(&doc);
	assert!(!xml.contains("de1") && !xml.contains("y1p") && !xml.contains("y2p"));
	for _ in 0..4 {
		doc.undo().expect("undone");
	}
	assert_eq!(problem_xml(&doc), empty);
}

#[test]
fn an_equation_is_saved_as_ti_writes_it() {
	let mut doc = Document::new(NewApp::Graphs);
	let ellipse = |text: &str, form: &str| GraphsEdit::SetEquation {
		name: "e1".into(),
		relation: nspire_math::parse(text).expect("parses"),
		form: form.into(),
	};
	let first = ellipse("(x-11)^2/4^2+(y-0)^2/2^2=1", "ellip_center(11,4,0,2)");
	apply(&mut doc, first).expect("defined");
	let xml = problem_xml(&doc);
	for part in [
		"<gg:expr>(x-11)^2/4^2+(y-0)^2/2^2=1</gg:expr><gg:prms></gg:prms><gg:xtpe>4</gg:xtpe>",
		"<gg:relv>(x-11)^2/4^2+(y-0)^2/2^2=1</gg:relv><gg:lbl></gg:lbl><gg:stat>73744</gg:stat>",
		"<gg:graph_c><gg:id>23</gg:id><gg:par>1 22 </gg:par><gg:graph_ec><gg:step>0.1308996938996</gg:step>\
		 <gg:nmpt>49</gg:nmpt></gg:graph_ec><gg:clab>e1</gg:clab><gg:cful>ellip_center(11,4,0,2)</gg:cful>\
		 <gg:lbpf>1</gg:lbpf><gg:cnct>0</gg:cnct>",
		"<gg:lbl_gc><gg:t>0</gg:t><gg:dx>0</gg:dx><gg:dy>0</gg:dy><gg:pset>0</gg:pset><gg:eqnm>1</gg:eqnm></gg:lbl_gc>\
		 <gg:chrs>1 1 3 0 0 0 (x-11)^2/4^2+y^2/2^2=1\n</gg:chrs>",
	] {
		assert!(xml.contains(part), "{part}");
	}
	assert!(!xml.contains("<n>e1</n>"), "TI keeps no variable for it");
	let r = &graphs(&doc).relations;
	assert_eq!((r[0].name.as_str(), r.len()), ("e1", 1));
	assert!(r[0].label.is_some());
	let second = ellipse("(x-1)^2/4^2+(y-2)^2/3^2=1", "ellip_center(1,4,2,3)");
	apply(&mut doc, second).expect("redefined");
	let r = &graphs(&doc).relations;
	assert_eq!((r[0].expr.as_str(), r.len()), ("(x-1)^2/4^2+(y-2)^2/3^2=1", 1));
	assert!(problem_xml(&doc).contains("ellip_center(1,4,2,3)"));
}

/// A parametric graph, a scatter plot and a Custom sequence are systems of two expressions too: no differential
/// equation is read from them, and one beside them comes and goes without them.
#[test]
fn a_system_leaves_the_other_graphs_alone() {
	let mut doc = Document::new(NewApp::Graphs);
	let parse = |t: &str| nspire_math::parse(t).expect("parses");
	for edit in [
		GraphsEdit::AddParametric {
			x: parse("t"),
			y: parse("t^2"),
			range: nspire_doc::apps::CURVE_RANGE,
			slot: None,
		},
		GraphsEdit::SetScatter {
			name: "s1".into(),
			x: "a".into(),
			y: "b".into(),
		},
		GraphsEdit::SetCustom {
			name: "p1".into(),
			pair: ["u1".into(), "u2".into()],
			range: nspire_doc::apps::SEQUENCE_RANGE,
		},
	] {
		apply(&mut doc, edit).expect("added");
	}
	assert_eq!(doc.diff_eq(PANE), None);
	let before = graphs(&doc);
	let de = |equations| DiffEq {
		name: String::new(),
		equations,
		settings: DiffEqSettings::default(),
		starts: Vec::new(),
		solutions: Vec::new(),
	};
	apply(&mut doc, GraphsEdit::SetDiffEq(de(vec![body("0.2*y1")]))).expect("defined");
	assert_eq!(doc.diff_eq(PANE).map(|d| d.name), Some("de1".into()));
	apply(&mut doc, GraphsEdit::SetDiffEq(de(Vec::new()))).expect("removed");
	let after = graphs(&doc);
	assert_eq!(after.curves, before.curves);
	assert_eq!(after.scatters, before.scatters);
	assert_eq!(after.sequences, before.sequences);
	assert_eq!(
		(after.curves.len(), after.scatters.len(), after.sequences.len()),
		(1, 1, 1)
	);
}
