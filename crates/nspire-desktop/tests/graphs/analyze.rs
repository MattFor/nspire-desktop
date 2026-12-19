//! GUI case for Analyze Graph on sin(x) and 0.5: the points and numbers TI 6.3 found with the same bounds
//! (facts/graphs.md, round 2), each one undo step.

use gtk::prelude::*;
use nspire_doc::apps::{App, GraphsEdit, Interest, Measure, MeasureKind, PointOfInterest};
use nspire_doc::{Document, Edit, NewApp, PaneId};

use crate::{Ctx, check, focus_main, giac, tab};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Zero, Minimum, Maximum, Inflection and Intersection, then a search that finds nothing.
pub fn editor_graphs_analyze(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let mut doc = Document::new(NewApp::Graphs);
	for (name, e) in [("f1", "sin(x)"), ("f2", "0.5")] {
		let edit = GraphsEdit::SetFunction {
			name: name.into(),
			expr: nspire_math::parse(e).map_err(|e| e.to_string())?,
		};
		doc.apply(Edit::Graphs { pane: PANE, edit })
			.map_err(|e| e.to_string())?;
	}
	let path = c.docs.join("graphs-analyze.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.wait("compiled", || v.values_at(0.0).iter().all(|f| f.2.is_some()))?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let points = || -> Vec<PointOfInterest> {
		match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => g.points,
			_ => Vec::new(),
		}
	};
	let asks = |want: &str| {
		c.wait(want, || v.analyze_prompt().as_deref() == Some(want))
			.map_err(|e| format!("{e}; asks {:?}", v.analyze_prompt()))
	};
	// The first graph with a real click on f1 at x = 3.
	menu("analyze-zero")?;
	asks("graph?")?;
	let (px, py) = {
		let at = v.pixel_of(3.0, 3f64.sin());
		let pt = v
			.area
			.compute_point(&w.win, &gtk::graphene::Point::new(at.0 as f32, at.1 as f32))
			.ok_or("area position")?;
		(pt.x().round() as i32, pt.y().round() as i32)
	};
	focus_main(c)?;
	c.h.xdotool(&["mousemove", &px.to_string(), &py.to_string()])?;
	c.h.pump(150);
	c.h.shot("graphs-analyze-graph.png")?;
	c.h.xdotool(&["click", "1"])?;
	asks("lower bound?")?;
	v.click_at(2.9, 0.0);
	asks("upper bound?")?;
	v.click_at(3.6, 0.0);
	c.wait("zero stored", || points().len() == 1)?;
	// TI: (3.1415926535898, −1.9984014443253−13), shown (3.142, 0); TI's own x is good to about 1e-7.
	let near = |p: &PointOfInterest, kind: Interest, x: f64, y: f64| {
		p.kind == kind && (p.at[0] - x).abs() < 1e-7 && (p.at[1] - y).abs() < 1e-7
	};
	let pi = std::f64::consts::PI;
	check(near(&points()[0], Interest::Zero, pi, 0.0), || {
		format!("{:?}", points())
	})?;
	check(v.analyze_prompt().is_none(), || "a result ends the tool".into())?;
	// Minimum, Maximum, Inflection on f1; Intersection of f1 and f2.
	let cases = [
		("analyze-minimum", Interest::Minimum, [4.0, 5.5], 1.5 * pi, -1.0),
		("analyze-maximum", Interest::Maximum, [-5.3, -4.2], -1.5 * pi, 1.0),
		("analyze-inflection", Interest::Inflection, [-4.0, -2.5], -pi, 0.0),
		(
			"analyze-intersection",
			Interest::Intersection,
			[0.2, 1.0],
			pi / 6.0,
			0.5,
		),
	];
	for (i, (cmd, kind, [lo, hi], x, y)) in cases.into_iter().enumerate() {
		menu(cmd)?;
		asks("graph?")?;
		v.click_at(1.0, 1f64.sin());
		if kind == Interest::Intersection {
			asks("2nd graph?")?;
			v.click_at(-8.0, 0.5);
		}
		asks("lower bound?")?;
		v.click_at(lo, 0.0);
		asks("upper bound?")?;
		v.click_at(hi, 0.0);
		c.wait(cmd, || points().len() == i + 2)?;
		check(near(&points()[i + 1], kind, x, y), || format!("{:?}", points()))?;
	}
	let names: Vec<_> = points().iter().map(|p| p.graphs.join(" ")).collect();
	check(names == ["f1", "f1", "f1", "f1", "f1 f2"], || format!("{names:?}"))?;
	c.wait("labels", || v.point_texts().len() == 5)?;
	let texts = v.point_texts();
	check(
		texts
			== [
				"(3.142, 0)",
				"(4.712, \u{2212}1)",
				"(\u{2212}4.712, 1)",
				"(\u{2212}3.142, 0)",
				"(0.5236, 0.5)",
			],
		|| format!("{texts:?}"),
	)?;
	c.h.pump(200);
	c.h.shot("graphs-analyze.png")?;
	// Nothing between the bounds: TI's Error dialog, no point.
	menu("analyze-zero")?;
	v.click_at(1.0, 1f64.sin());
	v.click_at(0.5, 0.0);
	v.click_at(2.5, 0.0);
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("No zero found within the specified bounds"), || {
		said.clone()
	})?;
	check(points().len() == 5, || format!("{:?}", points()))?;
	// dy/dx, Integral and Bounded Area with TI's clicks: 0.5179146860055, −1.0613238634212, 0.5519960571629.
	let measures = || -> Vec<Measure> {
		match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => g.measures,
			_ => Vec::new(),
		}
	};
	// The CAS gives the three numbers.
	let cas = giac("editor_graphs_analyze");
	if cas {
		menu("analyze-dydx")?;
		v.click_at(1.0, 1f64.sin());
		asks("position?")?;
		v.click_at(-1.026_384_911_366_2, 0.0);
		c.wait("dy/dx", || measures().len() == 1)?;
		menu("analyze-integral")?;
		v.click_at(1.0, 1f64.sin());
		asks("lower bound?")?;
		v.click_at(-pi, 0.0);
		v.click_at(-1.509_433_962_264_2, 0.0);
		c.wait("integral", || measures().len() == 2)?;
		menu("analyze-bounded-area")?;
		v.click_at(1.0, 1f64.sin());
		asks("2nd graph?")?;
		v.click_at(-8.0, 0.5);
		v.click_at(0.949_619_644_316_5, 0.0);
		v.click_at(2.222_167_991_635, 0.0);
		c.wait("bounded area", || measures().len() == 3)?;
		let got: Vec<(MeasureKind, f64)> = measures().iter().map(|m| (m.kind, m.value)).collect();
		let want = [
			(MeasureKind::Slope, 0.517_914_686_005_5),
			(MeasureKind::Integral, -1.061_323_863_421_2),
			(MeasureKind::Area, 0.551_996_057_162_9),
		];
		check(
			got.iter()
				.zip(want)
				.all(|(g, w)| g.0 == w.0 && (g.1 - w.1).abs() < 1e-6),
			|| format!("{got:?}"),
		)?;
		c.wait("numbers shown", || v.measure_texts().len() == 3)?;
		let texts = v.measure_texts();
		check(texts == ["0.5179", "\u{2212}1.061", "0.552"], || format!("{texts:?}"))?;
		c.h.pump(200);
		c.h.shot("graphs-analyze-measures.png")?;
	}
	// Escape ends a search half asked.
	menu("analyze-maximum")?;
	asks("graph?")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("tool ended", || v.analyze_prompt().is_none())?;
	// Each point and number is one undo step.
	for _ in 0..if cas { 4 } else { 1 } {
		w.activate("undo");
	}
	c.wait("the numbers and a point undone", || {
		measures().is_empty() && points().len() == 4
	})?;
	let after = tab(c)?.graphs_view().ok_or("no Graphs view")?;
	check(after.point_texts().len() == 4, || format!("{:?}", after.point_texts()))?;
	// With f2 hidden, Zero takes f1 without asking for the graph; Intersection still asks (TI: e21, e22).
	tab(c)?.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetVisible {
			name: "f2".into(),
			visible: false,
		},
	});
	let v = tab(c)?.graphs_view().ok_or("no Graphs view")?;
	c.wait("f2 hidden", || {
		let f = v.values_at(0.0);
		f.iter().any(|f| f.0 == "f2" && !f.1) && f.iter().all(|f| f.2.is_some())
	})?;
	let asks = |want: &str| {
		c.wait(want, || v.analyze_prompt().as_deref() == Some(want))
			.map_err(|e| format!("{e}; asks {:?}", v.analyze_prompt()))
	};
	menu("analyze-zero")?;
	asks("lower bound?")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("tool ended", || v.analyze_prompt().is_none())?;
	menu("analyze-intersection")?;
	asks("graph?")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("tool ended", || v.analyze_prompt().is_none())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}
