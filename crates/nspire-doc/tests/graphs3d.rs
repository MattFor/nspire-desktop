//! The 3D Graphing view: its defaults, graphs in TI's form, the box, the camera, looks and the trace, undone.
//!
//! With `NSPIRE_TI_SAMPLES=DIR` the documents are also written there, to open in TI's software.

use nspire_doc::apps::{
	Body3d, Camera, ColourBy, Conditions, Edit3d, Format3d, GraphsEdit, Look3d, Part3d, Space, Trace3d, View3d,
	palette, view_3d,
};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Document, Edit, NewApp, PageId, PaneId};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn view(doc: &Document) -> View3d {
	view_3d(doc.pane(PANE).expect("pane").element()).expect("a 3D view")
}

fn edit(doc: &mut Document, edit: Edit3d) {
	doc.apply(Edit::Graphs3d { pane: PANE, edit }).expect("applies");
}

fn refused(doc: &mut Document, edit: Edit3d) {
	let before = xml(doc);
	assert!(doc.apply(Edit::Graphs3d { pane: PANE, edit }).is_err());
	assert!(xml(doc) == before, "unchanged");
}

fn define(doc: &mut Document, name: &str, expr: &str) {
	let expr = nspire_math::parse(expr).expect("parses");
	let name = name.into();
	edit(doc, Edit3d::SetFunction { name, expr });
}

/// The problem XML as saved and reopened.
fn xml(doc: &Document) -> String {
	let back = Document::open(&doc.save().expect("saves")).expect("reopens");
	back.problem(0).expect("problem").element().to_xml()
}

fn keep(doc: &Document, name: &str) {
	if let Some(dir) = std::env::var_os("NSPIRE_TI_SAMPLES") {
		let path = std::path::Path::new(&dir).join(format!("{name}.tns"));
		std::fs::write(&path, doc.save().expect("saves")).expect("sample written");
	}
}

#[test]
fn a_new_page_has_tis_3d_view() {
	for app in [NewApp::Graphs, NewApp::Geometry] {
		let mut doc = Document::new(app.clone());
		let v = view(&doc);
		assert!(!v.active && !v.entry_line && v.graphs.is_empty() && !v.trace.active);
		assert_eq!((v.space, v.camera), (Space::STANDARD, Camera::STANDARD));
		assert!(v.show.frame && v.show.axes && v.show.legend && v.show.ends && v.show.arrows);
		assert_eq!(
			(v.trace.steps, v.trace.transparency, v.trace.colour),
			(20, 20, 0x1E90FF)
		);
		let start = xml(&doc);
		edit(&mut doc, Edit3d::Activate);
		let v = view(&doc);
		assert!(v.active && v.entry_line);
		assert!(xml(&doc).contains("<gg:ToolGrapher><gg:vis>0</gg:vis>"));
		let graphing = app == NewApp::Graphs;
		edit(&mut doc, Edit3d::Leave { graphing });
		assert!(!view(&doc).active && !view(&doc).entry_line);
		let hidden = start.replace("<gg:ToolGrapher><gg:vis>1<", "<gg:ToolGrapher><gg:vis>0<");
		assert!(xml(&doc) == hidden, "the view it had before");
		// To the other view, as from one to the other without the 3D view between them.
		edit(&mut doc, Edit3d::Activate);
		edit(&mut doc, Edit3d::Leave { graphing: !graphing });
		let through = xml(&doc);
		let mut direct = Document::new(app.clone());
		let other = nspire_doc::apps::GeometryEdit::Graphing(!graphing);
		direct
			.apply(Edit::Geometry {
				pane: PANE,
				edit: other,
			})
			.expect("switches");
		assert!(through == xml(&direct), "{app:?}");
	}
}

#[test]
fn a_function_is_written_as_ti_writes_it() {
	let mut doc = Document::new(NewApp::Graphs);
	edit(&mut doc, Edit3d::Activate);
	define(&mut doc, "z1", "x^2-y^2");
	let text = xml(&doc);
	// TI 6.3's own objects, its ids apart.
	for part in [
		"<gg:r_expr></gg:r_expr><gg:expr>x^(2)-y^(2)</gg:expr><gg:prms>x,y</gg:prms><gg:xtpe>0</gg:xtpe>\
		<gg:acol>65536</gg:acol><gg:relv>x^(2)-y^(2)</gg:relv><gg:lbl>z1</gg:lbl><gg:stat>8208</gg:stat>",
		"<gg:graph3d_e></gg:graph3d_e><gg:alco>65536</gg:alco><gg:afco>65791</gg:afco><gg:abco>65791</gg:abco>\
		<gg:atns>30</gg:atns><gg:ashd>50</gg:ashd><gg:acmo>0</gg:acmo><gg:adft>0</gg:adft><gg:arex>21</gg:arex>\
		<gg:arey>21</gg:arey><gg:alas>2</gg:alas><gg:asho>1</gg:asho><gg:lbl></gg:lbl><gg:stat>0</gg:stat>",
		"<gg:lbl_g3d><gg:t>0</gg:t><gg:dx>0</gg:dx><gg:dy>0</gg:dy></gg:lbl_g3d>\
		<gg:chrs>1 1 3 0 0 0 z1(x,y)=x^2-y^2\n</gg:chrs><gg:deta>1</gg:deta><gg:atta>1</gg:atta><gg:x>0</gg:x>\
		<gg:y>0</gg:y><gg:w>0</gg:w><gg:h>0</gg:h><gg:atco>65536</gg:atco><gg:afon>0</gg:afon><gg:asho>1</gg:asho>\
		<gg:ldis>1</gg:ldis><gg:tgtr>0</gg:tgtr><gg:tgtb>0</gg:tgtb><gg:tgfr>0</gg:tgfr><gg:tgfb>0</gg:tgfb>",
		"<gg:dhs>*z1*</gg:dhs>",
		"<gg:mode>3</gg:mode>",
		"<n>z1</n><p>x,y</p><v>x^2-y^2</v>",
	] {
		assert!(text.contains(part), "{part}");
	}
	let v = view(&doc);
	assert_eq!(
		(v.graphs[0].name.as_str(), &v.graphs[0].body),
		("z1", &Body3d::Function("x^(2)-y^(2)".into()))
	);
	assert_eq!(
		(v.graphs[0].look, v.graphs[0].visible, v.graphs[0].label),
		(Look3d::NEW, true, false)
	);
	// A second expression for z1 stays one graph; the 2D view keeps its own graphs.
	define(&mut doc, "z1", "x*y");
	assert_eq!(view(&doc).graphs.len(), 1);
	assert!(xml(&doc).contains("z1(x,y)=x*y\n"));
	let expr = nspire_math::parse("x^2").expect("parses");
	let function = GraphsEdit::SetFunction {
		name: "f1".into(),
		expr,
	};
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: function,
	})
	.expect("defined");
	assert_eq!(view(&doc).graphs.len(), 1);
	keep(&doc, "graphs3d-function");
	for name in ["z0", "z100", "z01", "f1", "z", "Z1"] {
		let expr = nspire_math::parse("x").expect("parses");
		refused(
			&mut doc,
			Edit3d::SetFunction {
				name: name.into(),
				expr,
			},
		);
	}
}

#[test]
fn every_change_reads_back_and_undoes() {
	let mut doc = Document::new(NewApp::Graphs);
	edit(&mut doc, Edit3d::Activate);
	define(&mut doc, "z1", "x+y");
	define(&mut doc, "z2", "x*y");
	let start = xml(&doc);
	let look = Look3d {
		format: Format3d::Wire,
		resolution: [11, 200],
		transparency: 0,
		shading: 100,
		wire: 0xFF0000,
		top: 0x008000,
		bottom: 0xFF9933,
		colouring: ColourBy::Height,
	};
	let space = Space {
		min: [-3.0, 0.0, -0.5],
		max: [3.0, 1.0, 20.0],
		step: [0.5, 0.1, 2.0],
		aspect: [2.0, 1.0, 1.0],
	};
	let camera = Camera {
		theta: 1.25,
		phi: 3.0,
		distance: 2.28,
		perspective: true,
	};
	let trace = Trace3d {
		active: true,
		z: 0.5,
		steps: 40,
		resolution: 11,
		transparency: 50,
		colour: 0x993300,
	};
	let name = || "z2".to_owned();
	let changes = [
		Edit3d::SetLook { name: name(), look },
		Edit3d::SetVisible {
			name: name(),
			visible: false,
		},
		Edit3d::SetLabel {
			name: name(),
			shown: true,
		},
		Edit3d::SetSpace(space),
		Edit3d::SetCamera(camera),
		Edit3d::SetPart(Part3d::Frame, false),
		Edit3d::SetPart(Part3d::Axes, false),
		Edit3d::SetPart(Part3d::Legend, false),
		Edit3d::SetPart(Part3d::Ends, false),
		Edit3d::SetPart(Part3d::EntryLine, false),
		Edit3d::SetTrace(trace),
	];
	let steps = changes.len();
	for change in changes {
		edit(&mut doc, change);
	}
	let v = view(&Document::open(&doc.save().expect("saves")).expect("reopens"));
	assert_eq!(
		(v.graphs[1].look, v.graphs[1].visible, v.graphs[1].label),
		(look, false, true)
	);
	assert_eq!(
		(v.graphs[0].look, v.graphs[0].visible, v.graphs[0].label),
		(Look3d::NEW, true, false)
	);
	assert_eq!((v.space, v.camera, v.trace), (space, camera, trace));
	assert!(!v.show.frame && !v.show.axes && !v.show.legend && !v.show.ends && !v.entry_line);
	// TI names them so: 3D Trace Setup with other steps changes `adcp` alone.
	let stored = format!(
		"<gg:adcp>{}</gg:adcp><gg:atns>{}</gg:atns>",
		trace.steps, trace.transparency
	);
	assert!(xml(&doc).contains(&stored), "{stored}");
	keep(&doc, "graphs3d-changed");
	for _ in 0..steps {
		doc.undo().expect("undoes");
	}
	assert!(xml(&doc) == start, "undone");
}

#[test]
fn the_parts_of_the_box_are_stored_for_each_axis_too() {
	let mut doc = Document::new(NewApp::Graphs);
	let start = xml(&doc);
	// What TI 6.3 changes with each item of its View menu.
	let cases = [
		(Part3d::Frame, "asbx", "0", vec!["bls", "mns", "mxs", "tcs"]),
		(Part3d::Axes, "asho", "0", vec!["als"]),
		(Part3d::Legend, "aslg", "0", vec!["lls"]),
		(Part3d::Ends, "aalh", "1", vec!["mns", "mxs"]),
	];
	for (part, switch, value, each) in cases {
		edit(&mut doc, Edit3d::SetPart(part, false));
		let (mut expected, was) = (start.clone(), if value == "1" { "0" } else { "1" });
		let axes = expected.find("<gg:axes_3d>").expect("axes");
		let tail = expected.split_off(axes);
		let mut tail = tail.replacen(&format!("<gg:{switch}>{was}<"), &format!("<gg:{switch}>{value}<"), 1);
		for suffix in each {
			for a in ["x", "y", "z"] {
				tail = tail.replacen(&format!("<gg:{a}{suffix}>1<"), &format!("<gg:{a}{suffix}>0<"), 1);
			}
		}
		assert!(xml(&doc) == expected + &tail, "{part:?}");
		edit(&mut doc, Edit3d::SetPart(part, true));
		assert!(xml(&doc) == start, "{part:?} shown again");
	}
	// The box brings its end values back only when they show.
	edit(&mut doc, Edit3d::SetPart(Part3d::Ends, false));
	edit(&mut doc, Edit3d::SetPart(Part3d::Frame, false));
	edit(&mut doc, Edit3d::SetPart(Part3d::Frame, true));
	assert!(xml(&doc).contains("<gg:xmns>0</gg:xmns>") && !view(&doc).show.ends);
}

#[test]
fn the_number_in_the_name_picks_the_colour() {
	let mut doc = Document::new(NewApp::Graphs);
	for name in ["z2", "z7", "z8"] {
		define(&mut doc, name, "x");
	}
	let colours: Vec<_> = view(&doc).graphs.iter().map(|g| (g.look.top, g.look.bottom)).collect();
	assert_eq!(colours, [0xFF0000, 0x993300, 0x0000FF].map(|c| (c, c)));
	assert!(xml(&doc).contains("<gg:afco>16646144</gg:afco><gg:abco>16646144</gg:abco>"));
}

#[test]
fn a_distance_off_tis_steps_has_no_number() {
	let mut doc = Document::new(NewApp::Graphs);
	let camera = Camera {
		distance: 5.0,
		..Camera::STANDARD
	};
	edit(&mut doc, Edit3d::SetCamera(camera));
	assert!(xml(&doc).contains("<gg:cidx>-1</gg:cidx>"));
	edit(&mut doc, Edit3d::SetCamera(Camera::STANDARD));
	assert!(xml(&doc).contains("<gg:cidx>4</gg:cidx>"));
}

#[test]
fn every_palette_colour_reads_back() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "z1", "x+y");
	assert_eq!(view(&doc).background, 0xFFFFFF);
	edit(&mut doc, Edit3d::SetBackground(0xE0E0E0));
	assert!(xml(&doc).contains("<gg:afco>14737888</gg:afco>"), "as TI's light grey");
	for (name, rgb) in palette() {
		edit(&mut doc, Edit3d::SetBackground(rgb));
		assert_eq!(view(&doc).background, rgb, "{name} {rgb:06X}");
		let look = Look3d {
			top: rgb,
			bottom: rgb,
			wire: rgb,
			..Look3d::NEW
		};
		edit(
			&mut doc,
			Edit3d::SetLook {
				name: "z1".into(),
				look,
			},
		);
		assert_eq!(view(&doc).graphs[0].look, look, "{name} {rgb:06X}");
	}
	assert_eq!(palette().find(|p| p.0 == "Orange"), Some(("Orange", 0xFF9933)));
}

#[test]
fn a_changed_function_changes_on_every_page() {
	let mut doc = Document::new(NewApp::Graphs);
	let at = PageId { problem: 0, page: 1 };
	doc.apply(Edit::AddPage {
		at,
		app: Some(NewApp::Graphs),
	})
	.expect("adds");
	let math = |e: &str| nspire_math::parse(e).expect("parses");
	let parametric = |exprs: [&str; 3]| Edit3d::SetParametric {
		name: "xp1".into(),
		exprs: Box::new(exprs.map(math)),
		ranges: [[0.0, 1.0]; 2],
	};
	let there = PaneId { page: 1, ..PANE };
	for pane in [PANE, there] {
		let edit = Edit3d::SetFunction {
			name: "z1".into(),
			expr: math("x"),
		};
		doc.apply(Edit::Graphs3d { pane, edit }).expect("defines");
		let edit = parametric(["t", "u", "1"]);
		doc.apply(Edit::Graphs3d { pane, edit }).expect("defines");
	}
	let start = xml(&doc);
	let bodies = |doc: &Document| -> Vec<Body3d> {
		let pane = doc.pane(there).expect("pane");
		let view = view_3d(pane.element()).expect("a 3D view");
		view.graphs.into_iter().map(|g| g.body).collect()
	};
	let drawn = |z: &str, exprs: [&str; 3]| {
		vec![
			Body3d::Function(z.into()),
			Body3d::Parametric {
				exprs: exprs.map(Into::into),
				ranges: [[0.0, 1.0]; 2],
			},
		]
	};
	// On the first page, then as a variable; other parameters are another function.
	edit(
		&mut doc,
		Edit3d::SetFunction {
			name: "z1".into(),
			expr: math("x+y"),
		},
	);
	edit(&mut doc, parametric(["t", "u", "2"]));
	assert_eq!(bodies(&doc), drawn("x+y", ["t", "u", "2"]));
	assert!(xml(&doc).matches("z1(x,y)=x+y\n").count() == 2, "both labels");
	let mut store = |name: &str, params: &str, value: &str| {
		let mut variable = Variable::new(name, VarKind::Function, value);
		variable.params = Some(params.into());
		doc.apply(Edit::SetVariable { problem: 0, variable }).expect("stores");
	};
	store("z1", "x,y", "x*y");
	store("yp1", "t,u", "t*u");
	store("zp1", "a,b", "a");
	assert_eq!(bodies(&doc), drawn("x*y", ["t", "t*u", "2"]));
	for _ in 0..5 {
		doc.undo().expect("undoes");
	}
	assert!(xml(&doc) == start);
}

#[test]
fn a_page_reads_as_many_graphs_as_there_are_names() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "z1", "x+y");
	let widget = doc.pane(PANE).expect("pane").element().to_xml();
	let (start, end) = (
		widget.find("<gg:graph3d>").expect("a graph"),
		widget.find("</gg:graph3d>").expect("its end") + "</gg:graph3d>".len(),
	);
	let many = widget[..start].to_owned() + &widget[start..end].repeat(500) + &widget[end..];
	let root = nspire_doc::xml::parse(&many).expect("parses").root;
	assert_eq!(view_3d(&root).expect("a 3D view").graphs.len(), 198);
}

#[test]
fn ranges_too_wide_to_draw_read_as_the_standard_box() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "z1", "x+y");
	let mut widget = doc.pane(PANE).expect("pane").element().to_xml();
	for (key, value) in [("xmin", "-1.7E308"), ("xmax", "1.7E308")] {
		let start = widget.rfind(&format!("<gg:{key}>")).expect("a range") + key.len() + 5;
		let end = start + widget[start..].find('<').expect("its end");
		widget.replace_range(start..end, value);
	}
	let root = nspire_doc::xml::parse(&widget).expect("parses").root;
	assert_eq!(view_3d(&root).expect("a 3D view").space, Space::STANDARD);
}

#[test]
fn a_parametric_graph_is_three_functions() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "z1", "x+y");
	let start = xml(&doc);
	let math = |exprs: [&str; 3]| exprs.map(|e| nspire_math::parse(e).expect("parses"));
	let turn = [0.0, std::f64::consts::TAU];
	let set = |exprs, ranges| Edit3d::SetParametric {
		name: "xp1".into(),
		exprs: Box::new(math(exprs)),
		ranges,
	};
	edit(
		&mut doc,
		set(["(3+cos(u))*cos(t)", "(3+cos(u))*sin(t)", "sin(u)"], [turn; 2]),
	);
	keep(&doc, "graphs3d-parametric");
	// TI 6.3's own objects, its ids apart.
	let text = xml(&doc);
	for part in [
		"<gg:expr>sin(u)</gg:expr><gg:prms>t,u</gg:prms><gg:xtpe>0</gg:xtpe><gg:acol>65536</gg:acol>\
		<gg:relv>sin(u)</gg:relv><gg:lbl>zp1</gg:lbl><gg:stat>8208</gg:stat>",
		"<gg:r_systexpr></gg:r_systexpr><gg:lbl></gg:lbl><gg:stat>16</gg:stat>",
		"<gg:graph3dp_e><gg:tmin>0</gg:tmin><gg:tmax>6.283185",
		"</gg:umax></gg:graph3dp_e><gg:expx></gg:expx><gg:expy></gg:expy><gg:expz></gg:expz><gg:prex></gg:prex>\
		<gg:prey></gg:prey><gg:prez></gg:prez><gg:alco>65536</gg:alco>",
		"<gg:adft>0</gg:adft><gg:aret>21</gg:aret><gg:areu>21</gg:areu><gg:alas>2</gg:alas>",
		"<gg:lbl_g3dp><gg:t>0</gg:t><gg:dx>0</gg:dx><gg:dy>0</gg:dy></gg:lbl_g3dp>\
		<gg:chrs>1 1 3 0 0 0 system(xp1(t,u)=",
		"<gg:phs>*xp1*yp1*zp1*</gg:phs>",
	] {
		assert!(text.contains(part), "{part}");
	}
	let v = view(&Document::open(&doc.save().expect("saves")).expect("reopens"));
	assert_eq!((v.graphs.len(), v.graphs[1].name.as_str()), (2, "xp1"));
	let body = |doc: &Document| match view(doc).graphs[1].body.clone() {
		Body3d::Parametric { exprs, ranges } => (exprs, ranges),
		Body3d::Function(e) => panic!("{e}"),
	};
	let (exprs, ranges) = body(&doc);
	assert_eq!(exprs[2], "sin(u)");
	assert!(
		ranges.iter().all(|r| r[0] == 0.0 && (r[1] - turn[1]).abs() < 1e-9),
		"{ranges:?}"
	);
	let variables = |doc: &Document| -> Vec<String> {
		let vars = doc.problem(0).expect("problem").variables();
		vars.into_iter().map(|v| v.name).collect()
	};
	assert_eq!(variables(&doc), ["z1", "xp1", "yp1", "zp1"]);

	let ranges = [[-1.0, 1.0], [0.0, 2.0]];
	edit(
		&mut doc,
		Edit3d::SetRanges {
			name: "xp1".into(),
			ranges,
		},
	);
	assert_eq!((&body(&doc).0[2], body(&doc).1), (&"sin(u)".to_owned(), ranges));
	edit(&mut doc, set(["t", "u", "t*u"], ranges));
	assert_eq!(view(&doc).graphs.len(), 2, "in place");
	assert_eq!(body(&doc), (["t", "u", "t*u"].map(String::from), ranges));

	refused(&mut doc, set(["t", "u", "1"], [[1.0, 1.0], [0.0, 1.0]]));
	for name in ["yp1", "xp0", "xp100", "z1"] {
		let edit = Edit3d::SetParametric {
			name: name.into(),
			exprs: Box::new(math(["t", "u", "1"])),
			ranges,
		};
		refused(&mut doc, edit);
	}
	let expr = nspire_math::parse("t").expect("parses");
	refused(
		&mut doc,
		Edit3d::SetFunction {
			name: "xp1".into(),
			expr,
		},
	);
	edit(&mut doc, Edit3d::Delete("xp1".into()));
	assert_eq!((view(&doc).graphs.len(), variables(&doc)), (1, vec!["z1".to_owned()]));
	let left = xml(&doc);
	assert!(
		!left.contains("graph3dp") && !left.contains("systexpression"),
		"nothing stays"
	);
	for _ in 0..4 {
		doc.undo().expect("undoes");
	}
	assert!(xml(&doc) == start, "undone");
}

#[test]
fn a_page_brings_its_functions_to_another_problem() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "z1", "a*x");
	let exprs = Box::new(["t", "u", "b"].map(|e| nspire_math::parse(e).expect("parses")));
	let (name, ranges) = ("xp1".into(), [[0.0, 1.0]; 2]);
	edit(&mut doc, Edit3d::SetParametric { name, exprs, ranges });
	for name in ["a", "b", "c"] {
		let variable = Variable::new(name, VarKind::Number, "2");
		doc.apply(Edit::SetVariable { problem: 0, variable }).expect("stores");
	}
	let page = doc.copy_page(PageId { problem: 0, page: 0 }).expect("copies");
	doc.apply(Edit::AddProblem { at: 1, app: None }).expect("adds");
	let at = PageId { problem: 1, page: 1 };
	doc.apply(Edit::PastePage { at, page }).expect("pastes");
	let there = doc.problem(1).expect("problem").variables();
	let mut names: Vec<_> = there.into_iter().map(|v| v.name).collect();
	names.sort();
	assert_eq!(names, ["a", "b", "xp1", "yp1", "z1", "zp1"]);
}

#[test]
fn conditions_hide_and_colour_a_graph() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "z1", "x+y");
	let set = |show_when: &str| Edit3d::SetConditions {
		name: "z1".into(),
		conditions: Conditions {
			show_when: show_when.into(),
			line: String::new(),
			fill: "a+5".into(),
		},
	};
	edit(&mut doc, set("a>1"));
	assert!(xml(&doc).contains("<gg:lhf>a&gt;1</gg:lhf><gg:dlc></gg:dlc><gg:dfc>a+5</gg:dfc>"));
	let met = |doc: &Document, a: &str| {
		let vars = [Variable::new("a", VarKind::Number, a)];
		Conditions::met(&[&view(doc).graphs[0].conditions], &vars)[0]
	};
	let (on, off) = (met(&doc, "2"), met(&doc, "1"));
	// Colour 7 is red, colour 6 magenta.
	assert_eq!((on.shown, on.line, on.fill), (true, None, Some(0xFF0000)));
	assert_eq!((off.shown, off.fill), (false, Some(0xFF00FF)));
	refused(&mut doc, set("a>"));
}

#[test]
fn deleting_a_graph_takes_its_label_and_variable() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "z1", "x+y");
	define(&mut doc, "z2", "x*y");
	edit(&mut doc, Edit3d::Delete("z1".into()));
	let text = xml(&doc);
	assert!(!text.contains("<n>z1</n>") && !text.contains("z1(x,y)") && text.contains("z2(x,y)"));
	assert_eq!(view(&doc).graphs.len(), 1);
	refused(&mut doc, Edit3d::Delete("z1".into()));
}

#[test]
fn values_tis_dialogs_refuse_change_nothing() {
	let mut doc = Document::new(NewApp::Graphs);
	define(&mut doc, "z1", "x+y");
	let (space, camera, trace) = (Space::STANDARD, Camera::STANDARD, view(&doc).trace);
	for bad in [
		Edit3d::SetSpace(Space {
			max: [-5.0; 3],
			..space
		}),
		Edit3d::SetSpace(Space {
			step: [0.0; 3],
			..space
		}),
		Edit3d::SetSpace(Space {
			aspect: [f64::NAN; 3],
			..space
		}),
		Edit3d::SetSpace(Space {
			min: [-1.7e308; 3],
			max: [1.7e308; 3],
			..space
		}),
		Edit3d::SetCamera(Camera {
			distance: 0.5,
			..camera
		}),
		Edit3d::SetCamera(Camera {
			theta: f64::INFINITY,
			..camera
		}),
		Edit3d::SetTrace(Trace3d { steps: 0, ..trace }),
		Edit3d::SetLook {
			name: "z1".into(),
			look: Look3d {
				resolution: [1, 21],
				..Look3d::NEW
			},
		},
		Edit3d::SetLook {
			name: "z1".into(),
			look: Look3d {
				transparency: 101,
				..Look3d::NEW
			},
		},
	] {
		refused(&mut doc, bad);
	}
}
