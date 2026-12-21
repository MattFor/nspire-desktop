//! Sequences on Graphs pages: `u1(n)=…` with its initial terms, saved as TI's software writes them.

use nspire_doc::apps::{Graphs, GraphsEdit, SEQUENCE_RANGE};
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

fn sequence(doc: &mut Document, name: &str, expr: &str, initial: &[&str], range: [i64; 3]) -> Result<(), Error> {
	let edit = GraphsEdit::SetSequence {
		name: name.into(),
		expr: nspire_math::parse(expr).expect("parses"),
		initial: initial.iter().map(|t| nspire_math::parse(t).expect("parses")).collect(),
		range,
	};
	doc.apply(Edit::Graphs { pane: PANE, edit }).map(|_| ())
}

fn problem_xml(doc: &Document) -> String {
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	back.problem(0).expect("problem").element().to_xml()
}

#[test]
fn sequences_are_saved_as_ti_writes_them() {
	let mut doc = Document::new(NewApp::Graphs);
	sequence(&mut doc, "u1", "0.5*u1(n-1)+3", &["1"], SEQUENCE_RANGE).expect("defined");
	sequence(&mut doc, "u2", "n^2/10", &[], SEQUENCE_RANGE).expect("defined");
	let xml = problem_xml(&doc);
	for part in [
		"<e t=\"6\" f=\"524288\" c=\"255\"><n>u1</n><p>n</p><v>0.5*u1(n-1)+3</v><x>1,\u{2212}1,0,0.5*u1(n-1)+3</x></e>\
		 <e t=\"1\" f=\"256\" c=\"0\"><n>u1.initialterms</n><v>{1}</v></e>",
		"<n>u2</n><p>n</p><v>n^2/10</v><x>1,0,0,((n^(2))/(10))</x></e>",
		"<n>u2.initialterms</n><v>{}</v>",
		"<gg:graphseq><gg:id>23</gg:id><gg:par>1 22 </gg:par><gg:graphseq_e><gg:step>1</gg:step><gg:nmpt>100</gg:nmpt>\
		 <gg:nmin>1</gg:nmin><gg:nmax>99</gg:nmax><gg:nini>1</gg:nini><gg:inis>1</gg:inis>\
		 <gg:iniv>1\u{f000}+0</gg:iniv></gg:graphseq_e><gg:exp1>0.5*u1(n-1)+3</gg:exp1><gg:pre1>u1</gg:pre1>",
		"<gg:nini>0</gg:nini><gg:inis></gg:inis><gg:iniv></gg:iniv>",
		"<gg:pton_gseq_it><gg:n>1</gg:n><gg:xit>1</gg:xit><gg:yit>1</gg:yit><gg:dof>2</gg:dof><gg:iniv>*</gg:iniv>\
		 </gg:pton_gseq_it><gg:x>",
		"<gg:acol>98304</gg:acol><gg:adst>7</gg:adst><gg:ansy>7</gg:ansy><gg:asho>1</gg:asho>",
		"<gg:sqhs>*u1**u2*</gg:sqhs>",
	] {
		assert!(xml.contains(part), "{part}");
	}
	assert_eq!(
		xml.matches("<gg:pton_gseq_it>").count(),
		1,
		"no term point without initial terms"
	);
	let s = graphs(&doc).sequences;
	assert_eq!((s[0].name.as_str(), s[0].expr.as_str()), ("u1", "0.5*u1(n-1)+3"));
	assert_eq!(
		(s[0].initial.as_slice(), s[0].range),
		(&["1".to_owned()][..], [1, 99, 1])
	);
	assert!(s[1].initial.is_empty());
}

#[test]
fn a_sequence_is_redefined_hidden_deleted_and_undone() {
	let mut doc = Document::new(NewApp::Graphs);
	sequence(&mut doc, "u1", "n/2", &[], SEQUENCE_RANGE).expect("defined");
	let before = problem_xml(&doc);
	sequence(&mut doc, "u1", "u1(n-1)+u1(n-2)", &["1", "10"], [0, 20, 2]).expect("redefined");
	let xml = problem_xml(&doc);
	assert!(
		xml.contains("<gg:iniv>1\u{f000}+0,2\u{f000}+1</gg:iniv>"),
		"10 is above the window"
	);
	assert!(xml.contains("<x>1,\u{2212}2,0,u1(n-1)+u1(n-2)</x>"));
	assert_eq!(xml.matches("<gg:pton_gseq_it>").count(), 2, "a point per initial term");
	let s = graphs(&doc).sequences;
	assert_eq!(s.len(), 1);
	assert_eq!((s[0].initial.len(), s[0].range), (2, [0, 20, 2]));
	sequence(&mut doc, "u1", "n/2", &[], SEQUENCE_RANGE).expect("redefined");
	assert!(
		!problem_xml(&doc).contains("<gg:pton_gseq_it>"),
		"the points go with the initial terms"
	);
	doc.undo().expect("undone");
	doc.undo().expect("undone");
	assert_eq!(problem_xml(&doc), before);
	let hide = GraphsEdit::SetVisible {
		name: "u1".into(),
		visible: false,
	};
	doc.apply(Edit::Graphs { pane: PANE, edit: hide }).expect("hidden");
	assert!(!graphs(&doc).sequences[0].visible);
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::DeleteAll,
	})
	.expect("deleted");
	assert!(graphs(&doc).sequences.is_empty());
	assert!(!problem_xml(&doc).contains("initialterms"));
	assert!(sequence(&mut doc, "u0", "n", &[], SEQUENCE_RANGE).is_err());
	assert!(sequence(&mut doc, "u1", "n", &[], [5, 1, 1]).is_err());
	assert!(sequence(&mut doc, "u1", "n", &[], [1, 5, 0]).is_err());
}

/// The parts are what TI 6.3 saved for Custom with `u1` over `u2(n)` as the page's second sequence graph.
#[test]
fn a_custom_plot_is_saved_as_ti_writes_it() {
	let mut doc = Document::new(NewApp::Graphs);
	sequence(&mut doc, "u1", "u1(n-1)+u1(n-2)", &["1", "1"], SEQUENCE_RANGE).expect("defined");
	let custom = |doc: &mut Document, x: &str, y: &str, range: [i64; 3]| {
		let edit = GraphsEdit::SetCustom {
			name: "p1".into(),
			pair: [x.into(), y.into()],
			range,
		};
		doc.apply(Edit::Graphs { pane: PANE, edit }).map(|_| ())
	};
	custom(&mut doc, "u1", "u2", SEQUENCE_RANGE).expect("defined");
	let xml = problem_xml(&doc);
	let end =
		"<gg:gpid>0</gg:gpid><gg:pin>0</gg:pin><gg:lhf></gg:lhf><gg:dlc></gg:dlc><gg:dfc></gg:dfc><gg:dbc></gg:dbc>";
	let body = |id: u32, u: &str| {
		format!(
			"<gg:expression><gg:id>{id}</gg:id><gg:r_expr></gg:r_expr><gg:expr>{u}(n)</gg:expr><gg:prms>n</gg:prms>\
			 <gg:xtpe>1</gg:xtpe><gg:acol>65536</gg:acol><gg:relv>{u}(n)</gg:relv><gg:lbl>{u}</gg:lbl>\
			 <gg:stat>73744</gg:stat>{end}</gg:expression>"
		)
	};
	for part in [
		body(27, "u1") + &body(28, "u2"),
		format!(
			"<gg:systexpression><gg:id>29</gg:id><gg:par>27 28 </gg:par><gg:r_systexpr></gg:r_systexpr>\
			 <gg:lbl>p1</gg:lbl><gg:stat>16</gg:stat>{end}</gg:systexpression>"
		),
		format!(
			"<gg:graphphs><gg:id>30</gg:id><gg:par>1 29 </gg:par><gg:graphphs_e><gg:step>1</gg:step>\
			 <gg:nmpt>100</gg:nmpt><gg:nmin>1</gg:nmin><gg:nmax>99</gg:nmax></gg:graphphs_e><gg:pre1>u1</gg:pre1>\
			 <gg:pre2>u2</gg:pre2><gg:pvar>n</gg:pvar><gg:pnam>p1</gg:pnam><gg:alco>65791</gg:alco><gg:apst>0</gg:apst>\
			 <gg:apth>0</gg:apth><gg:asho>1</gg:asho><gg:adst>0</gg:adst><gg:ansy>0</gg:ansy><gg:adcn>0</gg:adcn>\
			 <gg:asqm>3</gg:asqm><gg:lbl></gg:lbl><gg:stat>0</gg:stat>{end}</gg:graphphs>"
		),
		"<gg:lbl_gphs><gg:n>1</gg:n><gg:dx>0</gg:dx><gg:dy>0</gg:dy></gg:lbl_gphs>\
		 <gg:chrs>1 1 3 0 0 0 p1:(u1(n),u2(n))\n</gg:chrs>"
			.to_owned(),
		"<gg:phhs>*p1*</gg:phhs>".to_owned(),
	] {
		assert!(xml.contains(&part), "{part}\n{xml}");
	}
	custom(&mut doc, "u2", "u1", [0, 20, 2]).expect("redefined");
	let s = graphs(&doc).sequences;
	assert_eq!(s.len(), 2);
	assert_eq!(s[1].pair, Some(["u2".to_owned(), "u1".to_owned()]));
	assert_eq!((s[1].name.as_str(), s[1].range), ("p1", [0, 20, 2]));
	assert!(problem_xml(&doc).contains("p1:(u2(n),u1(n))"));
	let hide = GraphsEdit::SetVisible {
		name: "p1".into(),
		visible: false,
	};
	doc.apply(Edit::Graphs { pane: PANE, edit: hide }).expect("hidden");
	assert!(!graphs(&doc).sequences[1].visible && graphs(&doc).sequences[0].visible);
	assert!(custom(&mut doc, "x", "u1", SEQUENCE_RANGE).is_err());
	// A sequence defined later is u2 in the second colour, whatever the Custom plots took.
	sequence(&mut doc, "u2", "n/2", &[], SEQUENCE_RANGE).expect("defined");
	let s = graphs(&doc).sequences;
	assert!(s[2].colour != s[0].colour && s[1].colour == s[0].colour);
}
