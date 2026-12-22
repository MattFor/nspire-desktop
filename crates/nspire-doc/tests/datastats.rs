//! Data & Statistics pages: a new page in TI's form, lists plotted as TI writes them, undo and reopening.
//!
//! With `NSPIRE_TI_SAMPLES=DIR` the documents are also written there, to open in TI's software.

use nspire_doc::apps::{AxisVar, DataStats, DataStatsEdit, Movable, PlotKind, PlotSpec, Regression};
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

fn numeric(name: &str) -> Option<AxisVar> {
	Some(AxisVar {
		name: name.into(),
		categories: Vec::new(),
	})
}

/// A movable line as the app adds it: the page's line and the problem's function.
fn movable(doc: &mut Document, pane: PaneId, name: &str, m: f64, b: f64) {
	doc.apply(Edit::DataStats {
		pane,
		edit: DataStatsEdit::MovableLine(Movable {
			name: name.into(),
			m,
			b,
			locked: false,
			..Movable::default()
		}),
	})
	.expect("movable line");
	let function = Variable {
		params: Some("x".into()),
		..Variable::new(name, VarKind::Function, &nspire_doc::apps::line_text(m, b, 11, ""))
	};
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: function,
	})
	.expect("function");
}

/// Three pages of one problem: a scatter plot with a movable line and Show Linear (mx+b), a pie chart, a scatter
/// plot with a falling movable line that crosses the y axis above 0. Each page lists all five lists in the order the
/// pages used them. With `NSPIRE_TI_SAMPLES` this is the document opened in TI's software (tns-format 7.8).
#[test]
fn pages_with_analyses_and_charts_reopen() {
	let mut doc = Document::new(NewApp::DataStats);
	for (name, value) in [
		("a1", "{1,2,2,3,3,3,4,5,10}"),
		("b1", "{2,4,4,6,8,9,12,13,15}"),
		("e1", "{\"d\",\"b\",\"a\",\"d\",\"c\",\"b\",\"d\",\"e\",\"f\",\"g\"}"),
		("x3", "{1,2,3,4,5}"),
		("y3", "{9,7,6,4,2}"),
	] {
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new(name, VarKind::List, value),
		})
		.expect("stored");
	}
	let pane = |page: usize| PaneId {
		problem: 0,
		page,
		pane: 0,
	};
	for page in [1, 2] {
		doc.apply(Edit::AddPage {
			at: PageId { problem: 0, page },
			app: Some(NewApp::DataStats),
		})
		.expect("page");
	}
	let scatter = |x: &str, y: &str, xr: [f64; 2], yr: [f64; 2]| PlotSpec {
		x: numeric(x),
		y: numeric(y),
		kind: PlotKind::Scatter,
		x_range: Some(xr),
		y_range: Some(yr),
		bins: None,
		normal: None,
	};
	let steps = [
		(0, scatter("a1", "b1", [0.1, 10.9], [0.7, 16.3])),
		(
			1,
			PlotSpec {
				x: Some(AxisVar {
					name: "e1".into(),
					categories: ["a", "b", "c", "d", "e", "f", "g"].map(String::from).into(),
				}),
				y: None,
				kind: PlotKind::PieChart,
				x_range: None,
				y_range: None,
				bins: None,
				normal: None,
			},
		),
		(2, scatter("x3", "y3", [0.6, 5.4], [1.3, 9.7])),
	];
	for (page, spec) in steps {
		doc.apply(Edit::DataStats {
			pane: pane(page),
			edit: DataStatsEdit::Plot(spec),
		})
		.expect("plotted");
	}
	movable(&mut doc, pane(0), "m1", 1.805_555_555_555_555, -1.430_555_555_555_556);
	doc.apply(Edit::DataStats {
		pane: pane(0),
		edit: DataStatsEdit::Regression {
			fit: Regression::LinearMx,
			x: "a1".into(),
			y: "b1".into(),
			equation: "1.47024*x+2.72024".into(),
			r2: Some("r\u{B2} = 0.743142".into()),
		},
	})
	.expect("regression");
	movable(&mut doc, pane(2), "m2", -1.5, 8.25);
	keep(&doc, "zzds-rt-analyses");
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	for page in 0..3 {
		match back.pane(pane(page)).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => {
				assert_eq!(d.attributes, ["a1", "b1", "e1", "x3", "y3"], "page {page}");
				assert_eq!(d.caption(), Some("e1"), "page {page}");
			}
			other => panic!("{other:?}"),
		}
	}
	let first = match back.pane(pane(0)).and_then(|p| p.app()) {
		Ok(App::DataStats(d)) => d,
		other => panic!("{other:?}"),
	};
	assert_eq!(first.plots[0].expressions, ["LinRegMx  a1,b1"]);
	assert_eq!(first.plots[0].movables.len(), 1);
	// An X-Y line plot of the same lists keeps the line and the fit (run 5); another plot type takes them off.
	let page0 = |doc: &Document| match doc.pane(pane(0)).and_then(|p| p.app()) {
		Ok(App::DataStats(d)) => (d.plots[0].movables.len(), d.plots[0].expressions.clone()),
		other => panic!("{other:?}"),
	};
	let mut spec = scatter("a1", "b1", [0.1, 10.9], [0.7, 16.3]);
	for kind in [PlotKind::XyLine, PlotKind::Scatter] {
		spec.kind = kind;
		let edit = DataStatsEdit::Plot(spec.clone());
		doc.apply(Edit::DataStats { pane: pane(0), edit }).expect("plot type");
		assert_eq!(page0(&doc), (1, vec!["LinRegMx  a1,b1".to_owned()]), "{kind:?}");
	}
	spec.kind = PlotKind::Dot;
	spec.y = None;
	doc.apply(Edit::DataStats {
		pane: pane(0),
		edit: DataStatsEdit::Plot(spec),
	})
	.expect("dot plot");
	assert_eq!(page0(&doc), (0, Vec::new()));
}

/// A colour of a list holds on every page of the problem; a caption that names a list stays when the page changes.
#[test]
fn colours_are_shared_and_captions_stay() {
	let mut doc = with_lists();
	plot(&mut doc, dot());
	let edit = |doc: &mut Document, edit| {
		doc.apply(Edit::DataStats { pane: PANE, edit })
			.map(|_| ())
			.expect("edit");
	};
	assert_eq!(page(&doc).caption(), Some("zcat"));
	// A picture lies last in the plot, where TI reads it; its attachment comes and goes with it.
	let image = nspire_doc::image::Image {
		width: 2,
		height: 1,
		rgba: vec![255; 8],
	};
	let name = doc.next_image_name(&image).expect("encodes");
	doc.apply(Edit::AddImage { image }).expect("added");
	let (size, at) = ((2, 1), [0.25, 0.0, 0.5, 0.5]);
	let add = DataStatsEdit::AddImage {
		name: name.clone(),
		size,
		at,
	};
	edit(&mut doc, add);
	let xml = |doc: &nspire_doc::Document| doc.problem(0).expect("problem").element().to_xml();
	let stored = xml(&doc);
	let last = stored.split_once("</dg:DG_GRAPH>").expect("page").1;
	assert!(
		last.starts_with("<dg:Image><dg:wdgt type=\"Image\"><dg:path></dg:path>"),
		"{last}"
	);
	assert!(last.contains("</dg:wdgt></dg:Image></dg:DG_WIDGET>"), "{last}");
	let index = 0;
	let at = [0.0, 0.5, 0.5, 0.5];
	edit(&mut doc, DataStatsEdit::PlaceImage { index, at });
	assert_eq!(page(&doc).images[0].at, at);
	// A second picture takes the place of the first.
	let image = nspire_doc::image::Image {
		width: 1,
		height: 1,
		rgba: vec![9; 4],
	};
	let second = doc.next_image_name(&image).expect("encodes");
	doc.apply(Edit::AddImage { image }).expect("added");
	let add = DataStatsEdit::AddImage {
		name: second.clone(),
		size: (1, 1),
		at,
	};
	edit(&mut doc, add);
	let names: Vec<_> = page(&doc).images.iter().map(|i| i.name.clone()).collect();
	assert_eq!(names, std::slice::from_ref(&second));
	assert!(doc.file(&name).is_none() && doc.file(&second).is_some());
	let name = second;
	edit(&mut doc, DataStatsEdit::RemoveImage(index));
	assert!(page(&doc).images.is_empty() && doc.file(&name).is_none());
	assert!(!xml(&doc).contains("dg:Image"));

	edit(&mut doc, DataStatsEdit::Caption("num2".into()));
	let kind = PlotKind::Box;
	plot(&mut doc, PlotSpec { kind, ..dot() });
	assert_eq!(page(&doc).caption(), Some("num2"));
	doc.undo().expect("undo");
	doc.undo().expect("undo");
	assert_eq!(page(&doc).caption(), Some("zcat"));
	let of = nspire_doc::apps::Coloured::List("num2".into(), None);
	edit(&mut doc, DataStatsEdit::Colour { of, name: "Red".into() });
	let colours = page(&doc).plots[0].list_colours.clone();
	assert!(
		colours.contains(&("num2".into(), vec![(String::new(), 0xFF_0100)])),
		"{colours:?}"
	);
	// TI's software draws a movable line in the colour of its variable.
	let line = Movable {
		name: "m1".into(),
		m: 2.5,
		vertical: true,
		..Movable::default()
	};
	edit(&mut doc, DataStatsEdit::MovableLine(line));
	let variable = Variable::new("m1", VarKind::Number, "2.5");
	let problem = 0;
	doc.apply(Edit::SetVariable { problem, variable })
		.expect("the line's variable");
	let of = nspire_doc::apps::Coloured::Line("m1".into());
	edit(
		&mut doc,
		DataStatsEdit::Colour {
			of,
			name: "Blue".into(),
		},
	);
	let entry = "f=\"0\" c=\"255\"><n>m1</n>";
	assert!(xml(&doc).contains(entry), "{}", xml(&doc));
}
