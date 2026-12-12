//! Data & Statistics pages: a new page in TI's form, lists plotted as TI writes them, undo and reopening.
//!
//! With `NSPIRE_TI_SAMPLES=DIR` the documents are also written there, to open in TI's software.

use nspire_doc::apps::{AxisVar, DataStats, DataStatsEdit, PlotKind, PlotSpec};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{App, Document, Edit, NewApp, PageId, PaneId};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn page(doc: &Document) -> DataStats {
	match doc.pane(PANE).and_then(|p| p.app()) {
		Ok(App::DataStats(d)) => d,
		other => panic!("not a Data & Statistics page: {other:?}"),
	}
}

fn xml(doc: &Document) -> String {
	doc.problem(0).expect("problem").element().to_xml()
}

fn keep(doc: &Document, name: &str) {
	if let Some(dir) = std::env::var_os("NSPIRE_TI_SAMPLES") {
		let path = std::path::Path::new(&dir).join(format!("{name}.tns"));
		std::fs::write(&path, doc.save().expect("saves")).expect("sample written");
	}
}

/// A Data & Statistics page with TI's lists of run 1: `num2` numeric, `zcat` with three categories.
fn with_lists() -> Document {
	let mut doc = Document::new(NewApp::DataStats);
	for (name, value) in [
		("num2", "{2,3,1,4,5,3,6,7}"),
		("zcat", "{\"a\",\"b\",\"a\",\"c\",\"b\",\"a\",\"c\",\"a\"}"),
	] {
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new(name, VarKind::List, value),
		})
		.expect("stored");
	}
	doc
}

fn plot(doc: &mut Document, spec: PlotSpec) {
	doc.apply(Edit::DataStats {
		pane: PANE,
		edit: DataStatsEdit::Plot(spec),
	})
	.expect("plotted");
}

fn dot() -> PlotSpec {
	PlotSpec {
		x: Some(AxisVar {
			name: "num2".into(),
			categories: Vec::new(),
		}),
		y: None,
		kind: PlotKind::Dot,
		x_range: Some([0.4, 7.6]),
		y_range: None,
		bins: None,
		normal: None,
	}
}

/// TI keeps the data source per problem: a list one page plots shows up in the other pages' sources too, in order
/// of first use. Every page's caption is the problem's string list, plotted or not.
#[test]
fn data_source_is_shared_by_the_problem() {
	let mut doc = with_lists();
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(NewApp::DataStats),
	})
	.expect("second page");
	plot(&mut doc, dot());
	let second = PaneId {
		problem: 0,
		page: 1,
		pane: 0,
	};
	let split = PlotSpec {
		y: Some(AxisVar {
			name: "zcat".into(),
			categories: vec!["a".into(), "b".into(), "c".into()],
		}),
		..dot()
	};
	doc.apply(Edit::DataStats {
		pane: second,
		edit: DataStatsEdit::Plot(split),
	})
	.expect("plotted");
	for pane in [PANE, second] {
		match doc.pane(pane).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => {
				assert_eq!(d.attributes, ["num2", "zcat"], "{pane:?}");
				assert_eq!(d.caption(), Some("zcat"), "{pane:?}");
			}
			other => panic!("{other:?}"),
		}
	}
}

#[test]
fn new_page_is_tis_empty_page() {
	let doc = Document::new(NewApp::DataStats);
	let d = page(&doc);
	assert_eq!(d.kind(), Some(PlotKind::Case));
	assert_eq!((d.x.as_deref(), d.y.as_deref(), d.caption()), (None, None, None));
	assert_eq!(d.range(true), Some([0.0, 1.0]));
	assert_eq!(d.range(false), Some([0.0, 1.0]));
	let xml = doc.problem(0).expect("problem").element().to_xml();
	assert!(
		xml.contains("<dg:mFlags>3072</dg:mFlags>"),
		"TI 6.3's flags of a new page"
	);
	keep(&doc, "zzds-rt-empty");
}

#[test]
fn plots_survive_saving_and_undo() {
	let mut doc = with_lists();
	let before = doc.save().expect("saves");
	plot(&mut doc, dot());
	keep(&doc, "zzds-rt-dot");
	assert_eq!(xml(&doc).matches("D2EditorVtbl").count(), 7);
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	let d = page(&back);
	assert_eq!(d.x.as_deref(), Some("num2"));
	assert_eq!(d.kind(), Some(PlotKind::Dot));
	assert_eq!(d.range(true), Some([0.4, 7.6]));
	assert_eq!(d.attributes, ["num2"]);
	doc.undo();
	assert_eq!(doc.save().expect("saves"), before, "undo gives back the saved bytes");

	let split = PlotSpec {
		kind: PlotKind::Box,
		y: Some(AxisVar {
			name: "zcat".into(),
			categories: vec!["a".into(), "b".into(), "c".into()],
		}),
		..dot()
	};
	plot(&mut doc, split);
	keep(&doc, "zzds-rt-box-split");
	let d = page(&doc);
	assert_eq!((d.x.as_deref(), d.y.as_deref()), (Some("num2"), Some("zcat")));
	assert_eq!(d.attributes, ["num2", "zcat"]);
	// TI's own save of this page (round trip, tns-format 7.8): rows sorted, no frequency axis, 10 editor states.
	let x = xml(&doc);
	assert!(x.contains("<dg:sortOrder>1</dg:sortOrder>"));
	assert!(x.contains("<dg:FrequencyAxis>0</dg:FrequencyAxis><dg:TicsEnabled>0</dg:TicsEnabled><dg:ScaleMode>3"));
	assert_eq!(x.matches("D2EditorVtbl").count(), 10);

	let mut hist = with_lists();
	let spec = PlotSpec {
		kind: PlotKind::Histogram,
		x_range: Some([0.5, 9.5]),
		y_range: Some([0.0, 2.3]),
		bins: Some([1.0, 1.0, 0.0]),
		..dot()
	};
	plot(&mut hist, spec);
	keep(&hist, "zzds-rt-histogram");
	assert_eq!(page(&hist).kind(), Some(PlotKind::Histogram));

	let mut normal = with_lists();
	let spec = PlotSpec {
		kind: PlotKind::NormalProbability,
		y_range: Some([-1.840_944_653_897_49, 1.840_944_653_897_49]),
		normal: Some([3.875, 2.031_009_601_160_4]),
		..dot()
	};
	plot(&mut normal, spec);
	keep(&normal, "zzds-rt-normal");
	let d = page(&normal);
	assert_eq!(
		d.plots[0].expressions,
		["(zzz_dummy-3.875\u{f000}+0)/2.03100960116\u{f000}+0"]
	);
}

#[test]
fn plots_the_page_cannot_write_are_refused() {
	let mut doc = with_lists();
	let before = doc.save().expect("saves");
	for spec in [
		// A string list on x is a categorical plot: not written yet.
		PlotSpec {
			x: Some(AxisVar {
				name: "zcat".into(),
				categories: vec!["a".into()],
			}),
			..dot()
		},
		PlotSpec {
			kind: PlotKind::Histogram,
			..dot()
		},
		PlotSpec {
			x: Some(AxisVar {
				name: "1x".into(),
				categories: Vec::new(),
			}),
			..dot()
		},
	] {
		assert!(
			doc.apply(Edit::DataStats {
				pane: PANE,
				edit: DataStatsEdit::Plot(spec),
			})
			.is_err()
		);
	}
	assert_eq!(doc.save().expect("saves"), before);
}
