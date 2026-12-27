//! GUI cases for Geometry pages.

mod attach;
mod graph_texts;
mod objects;
mod on_graphs;
mod path;

use gtk::prelude::*;
use nspire_desktop::ui::geometry::{GeometryView, Tool};
use nspire_doc::apps::{Geometry, GraphsEdit};
use nspire_doc::{Document, Edit, PaneId};
use nspire_geo::{Pt, Shape};

use super::{Ctx, Test, check, find_label, focus_main, keep_sample, tab};

pub(super) const TESTS: &[(&str, Test)] = &[
	("editor_geometry", editor_geometry),
	("editor_geometry_mouse", editor_geometry_mouse),
	("editor_geometry_constructions", editor_geometry_constructions),
	("editor_geometry_measurement", editor_geometry_measurement),
	("editor_geometry_shapes", editor_geometry_shapes),
	("editor_geometry_transformations", editor_geometry_transformations),
	("editor_geometry_attributes", editor_geometry_attributes),
	("editor_geometry_ellipse", editor_geometry_ellipse),
	("editor_geometry_hyperbola", editor_geometry_hyperbola),
	("editor_geometry_trace", editor_geometry_trace),
	("editor_geometry_line_ends", editor_geometry_line_ends),
	("editor_geometry_parabola", editor_geometry_parabola),
	("editor_geometry_smooth_conics", editor_geometry_smooth_conics),
	("editor_geometry_analytic_window", editor_geometry_analytic_window),
	("editor_geometry_analytic_view", editor_geometry_analytic_view),
	("editor_geometry_analytic_functions", editor_geometry_analytic_functions),
	("editor_geometry_entry_line", editor_geometry_entry_line),
	("editor_graphs_geometry", on_graphs::editor_graphs_geometry),
	("editor_graphs_figure_let_go", on_graphs::editor_graphs_figure_let_go),
	("editor_graphs_texts", graph_texts::editor_graphs_texts),
	(
		"editor_geometry_analytic_tools",
		on_graphs::editor_geometry_analytic_tools,
	),
	("editor_geometry_views", on_graphs::editor_geometry_views),
	("editor_geometry_redefine", objects::editor_geometry_redefine),
	("editor_geometry_mathdraw", objects::editor_geometry_mathdraw),
	("editor_graphs_mathdraw", objects::editor_graphs_mathdraw),
	("editor_graphs_conditions", objects::editor_graphs_conditions),
	("editor_graphs_coordinates", objects::editor_graphs_coordinates),
	("editor_graphs_path_plot", path::editor_graphs_path_plot),
	("editor_geometry_path_plot", path::editor_geometry_path_plot),
	("editor_geometry_guides", objects::editor_geometry_guides),
	("editor_geometry_context_menu", objects::editor_geometry_context_menu),
	(
		"editor_geometry_linked_numbers",
		objects::editor_geometry_linked_numbers,
	),
	("editor_geometry_attach", attach::editor_geometry_attach),
	("editor_geometry_split", objects::editor_geometry_split),
	("editor_geometry_conics", objects::editor_geometry_conics),
];

const PAGE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn figure(doc: &Document) -> Result<Geometry, String> {
	doc.pane(PAGE).and_then(|p| Geometry::of(&p)).map_err(|e| e.to_string())
}

fn point(g: &Geometry, name: &str) -> Option<[f64; 2]> {
	g.objects
		.iter()
		.find(|o| o.class == "point" && o.name.as_deref() == Some(name))
		.and_then(|o| o.at)
}

/// Key 3 on a new page adds Geometry as TI writes it. The Point tool puts points, a typed letter names the last
/// one; Segment, Circle (centre, then the radius) and Triangle build on them. The pointer drags a point and what
/// is built on it follows; undo puts it back.
pub fn editor_geometry(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let g = figure(&t.doc.borrow())?;
	check(
		g.view == Some([33.9622641509434, 59.9245283018868]) && g.scale_bar,
		|| format!("{:?} {}", g.view, g.scale_bar),
	)?;
	v.menu("point");
	for (x, y, name) in [(40.0, 50.0, "A"), (48.0, 50.0, "B"), (44.0, 44.0, "C")] {
		v.click_page(x, y);
		focus_main(c)?;
		c.h.xdotool(&["type", name])?;
		c.wait(name, || v.mark_texts().iter().any(|m| m == name))?;
	}
	v.menu("segment");
	v.click_page(40.0, 50.0);
	v.click_page(48.0, 50.0);
	v.menu("circle");
	v.click_page(44.0, 44.0);
	v.click_page(46.0, 44.0);
	v.menu("triangle");
	for (x, y) in [(40.0, 50.0), (48.0, 50.0), (44.0, 44.0)] {
		v.click_page(x, y);
	}
	let g = figure(&t.doc.borrow())?;
	let built: Vec<(&str, &str)> = g.objects[21..]
		.iter()
		.map(|o| (o.class.as_str(), o.constructor.as_str()))
		.collect();
	check(
		built
			== [
				("point", "point_"),
				("label", "lbl_p"),
				("point", "point_"),
				("label", "lbl_p"),
				("point", "point_"),
				("label", "lbl_p"),
				("segment", "seg_pp"),
				("circle", "circle_p"),
				("triangle", "triangle_ppp"),
			],
		|| format!("{built:?}"),
	)?;
	let circle = g.objects.iter().find(|o| o.class == "circle").ok_or("no circle")?;
	check(circle.param("r").is_some_and(|r| (r - 2.0).abs() < 1e-9), || {
		format!("{:?}", circle.params)
	})?;
	c.h.shot("geometry-built.png")?;
	v.menu("pointer");
	v.drag_page((40.0, 50.0), (41.0, 51.0));
	let moved = point(&figure(&t.doc.borrow())?, "A");
	check(
		moved.is_some_and(|[x, y]| Pt::new(x, y).dist(Pt::new(41.0, 51.0)) < 1e-9),
		|| format!("{moved:?}"),
	)?;
	keep_sample(&t, "geometry-ui")?;
	w.activate("undo");
	c.wait("A back", || {
		figure(&t.doc.borrow()).is_ok_and(|g| point(&g, "A") == Some([40.0, 50.0]))
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// The Construction tools build on a segment, a line and points as TI's do, and what they build follows a drag.
pub fn editor_geometry_constructions(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let steps: &[(&str, &[(f64, f64)])] = &[
		("point", &[(40.0, 50.0), (48.0, 50.0), (45.0, 44.0)]),
		("segment", &[(40.0, 50.0), (48.0, 50.0)]),
		// The point first; the line first works too, as in the next one.
		("perpendicular", &[(45.0, 44.0), (41.5, 50.0)]),
		// A click off a line or segment takes nothing: the parallel waits for its line.
		("parallel", &[(30.0, 40.0), (45.0, 47.0), (40.0, 50.0)]),
		("perpendicular-bisector", &[(46.5, 50.0)]),
		("angle-bisector", &[(48.0, 50.0), (40.0, 50.0), (45.0, 44.0)]),
		("midpoint", &[(42.5, 50.0)]),
	];
	for (tool, clicks) in steps {
		w.activate_with("geometry-menu", tool);
		for &(x, y) in *clicks {
			v.click_page(x, y);
		}
	}
	let g = figure(&t.doc.borrow())?;
	let built: Vec<(&str, &str)> = g.objects[21..]
		.iter()
		.map(|o| (o.class.as_str(), o.constructor.as_str()))
		.collect();
	check(
		built
			== [
				("point", "point_"),
				("point", "point_"),
				("point", "point_"),
				("segment", "seg_pp"),
				("line", "perpline_lp"),
				("line", "paraline_lp"),
				("line", "perpbis_s"),
				("line", "anglebis_ppp"),
				("point", "midpt_s"),
			],
		|| format!("{built:?}"),
	)?;
	let mid = |g: &Geometry| g.objects.iter().find(|o| o.constructor == "midpt_s").and_then(|o| o.at);
	check(mid(&g) == Some([44.0, 50.0]), || format!("{:?}", mid(&g)))?;
	c.h.shot("geometry-constructions.png")?;
	w.activate_with("geometry-menu", "pointer");
	v.drag_page((48.0, 50.0), (48.0, 52.0));
	let g = figure(&t.doc.borrow())?;
	check(
		mid(&g).is_some_and(|[x, y]| Pt::new(x, y).dist(Pt::new(44.0, 51.0)) < 1e-9),
		|| format!("{:?}", mid(&g)),
	)?;
	c.h.shot("geometry-constructions-dragged.png")?;
	keep_sample(&t, "geometry-constructions")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// Length, Area and Slope take an object and a click that places the result; Length also takes two points, a circle
/// or a triangle, Area a triangle. Angle takes three points. The texts show TI's four digits and follow a drag.
pub fn editor_geometry_measurement(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let steps: &[(&str, &[(f64, f64)])] = &[
		("point", &[(40.0, 50.0), (48.0, 50.0), (44.0, 44.0)]),
		("segment", &[(40.0, 50.0), (48.0, 50.0)]),
		("length", &[(46.0, 50.0), (46.0, 52.0)]),
		("circle", &[(44.0, 44.0), (46.0, 44.0)]),
		("area", &[(42.0, 44.0), (38.0, 44.0)]),
		("line", &[(40.0, 50.0), (44.0, 53.0)]),
		("slope", &[(43.0, 52.25), (35.0, 46.0)]),
		("angle", &[(48.0, 50.0), (40.0, 50.0), (44.0, 44.0)]),
		// Run 4: a triangle's area and perimeter, a circle's circumference, the distance between two points.
		("triangle", &[(40.0, 50.0), (48.0, 50.0), (44.0, 44.0)]),
		("area", &[(46.0, 47.0), (50.0, 46.0)]),
		("length", &[(46.0, 47.0), (50.0, 44.0)]),
		("length", &[(44.0, 42.0), (44.0, 40.5)]),
		("length", &[(40.2, 50.0), (44.0, 44.0), (36.0, 53.0)]),
		("directed-angle", &[(48.0, 50.0), (40.0, 50.0), (44.0, 44.0)]),
	];
	for (tool, clicks) in steps {
		w.activate_with("geometry-menu", tool);
		for &(x, y) in *clicks {
			// The one real click: 3 px off A along AB, it takes A, not the segment or the triangle.
			if (x, y) == (40.2, 50.0) {
				click(c, &v, x, y)?;
			} else {
				v.click_page(x, y);
			}
		}
	}
	let shown = || v.mark_texts();
	let want = [
		"8 cm",
		"12.57 cm\u{b2}",
		"0.75",
		"56.31\u{b0}",
		"24 cm\u{b2}",
		"22.42 cm",
		"12.57 cm",
		"7.211 cm",
		"303.7\u{b0}",
	];
	check(want.iter().all(|m| shown().iter().any(|s| s == m)), || {
		format!("{:?}", shown())
	})?;
	let g = figure(&t.doc.borrow())?;
	let numbers: Vec<&str> = g
		.objects
		.iter()
		.filter(|o| o.class == "number" && o.id > 21)
		.map(|o| o.constructor.as_str())
		.collect();
	let ctors = [
		"length_s",
		"area_c",
		"slope_l",
		"angle_ppp",
		"area_pol",
		"perim_pol",
		"perim_c",
		"length_pp",
		"dirangle_ppp",
	];
	check(numbers == ctors, || format!("{numbers:?}"))?;
	// Actions ▸ Text: a click, the text, Return.
	w.activate_with("geometry-menu", "text");
	v.click_page(56.0, 58.0);
	focus_main(c)?;
	c.h.xdotool(&["type", "base AB"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the text", || v.mark_texts().iter().any(|m| m == "base AB"))?;
	c.h.shot("geometry-measurement.png")?;
	// B dragged: the length and the angle change, live and in the document.
	w.activate_with("geometry-menu", "pointer");
	v.drag_page((48.0, 50.0), (48.0, 54.0));
	let moved = [
		"8.944 cm",
		"82.87\u{b0}",
		"32 cm\u{b2}",
		"26.93 cm",
		"7.211 cm",
		"277.1\u{b0}",
	];
	check(moved.iter().all(|m| shown().iter().any(|s| s == m)), || {
		format!("{:?}", shown())
	})?;
	let g = figure(&t.doc.borrow())?;
	check(g.objects.iter().any(|o| o.text.as_deref() == Some("8.944 cm")), || {
		"the document keeps the old length".into()
	})?;
	c.h.shot("geometry-measurement-dragged.png")?;
	keep_sample(&t, "geometry-measurement")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// Line to a point, Point On a segment and a circle, Tangent, Circle arc, Rectangle and Compass, clicked as in TI
/// and saved in TI 6.3's forms; the compass circle follows its segment. Hide/Show hides and shows the rectangle.
pub fn editor_geometry_shapes(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let steps: &[(&str, &[(f64, f64)])] = &[
		("point", &[(40.0, 50.0), (48.0, 50.0), (44.0, 44.0)]),
		("line", &[(40.0, 50.0), (48.0, 50.0)]),
		("segment", &[(40.0, 50.0), (44.0, 44.0)]),
		// One click on the segment makes nothing: Point On takes the object, then the place.
		("point-on", &[(42.0, 47.0), (42.5, 47.2)]),
		("circle", &[(58.0, 52.0), (61.0, 52.0)]),
		("point-on", &[(61.0, 52.0), (58.0, 55.5)]),
		("tangent", &[(55.0, 52.0), (58.0, 48.0)]),
		("circle-arc", &[(36.0, 40.0), (39.0, 42.0), (42.0, 40.0)]),
		("rectangle", &[(50.0, 42.0), (56.0, 42.0), (56.0, 40.0)]),
		("compass", &[(43.0, 45.5), (48.0, 50.0)]),
		("intersection", &[(36.0, 50.0), (61.0, 52.0)]),
		(
			"polygon",
			&[(44.0, 59.0), (50.0, 59.0), (51.0, 56.0), (45.0, 56.5), (44.0, 59.0)],
		),
		// Locus: the midpoint of B and the point on the circle, then that point.
		("segment", &[(58.0, 55.0), (48.0, 50.0)]),
		("midpoint", &[(53.0, 52.5)]),
		("locus", &[(53.0, 52.5), (58.0, 55.0)]),
	];
	for (tool, clicks) in steps {
		w.activate_with("geometry-menu", tool);
		for &(x, y) in *clicks {
			v.click_page(x, y);
		}
	}
	// Regular Polygon: centre, corner, the pointer a quarter turn clockwise shows `{4}`, Return makes it.
	w.activate_with("geometry-menu", "regular-polygon");
	v.click_page(37.0, 55.0);
	v.click_page(39.0, 55.0);
	focus_main(c)?;
	let (sx, sy) = screen(c, &v, 37.0, 53.0)?;
	c.h.xdotool(&["mousemove", &sx.to_string(), &sy.to_string()])?;
	c.wait("{4}", || v.mark_texts().iter().any(|m| m == "{4}"))?;
	c.h.shot("geometry-regular-polygon.png")?;
	// Counter-clockwise makes a star: 135° shows `{8/3}` (TI, run 7); then back to the quarter turn.
	let (qx, qy) = screen(c, &v, 37.0 - 2f64.sqrt(), 55.0 + 2f64.sqrt())?;
	c.h.xdotool(&["mousemove", &qx.to_string(), &qy.to_string()])?;
	c.wait("{8/3}", || v.mark_texts().iter().any(|m| m == "{8/3}"))?;
	c.h.pump(100);
	c.h.shot("geometry-star-polygon.png")?;
	c.h.xdotool(&["mousemove", &sx.to_string(), &sy.to_string()])?;
	c.wait("{4} again", || v.mark_texts().iter().any(|m| m == "{4}"))?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the square", || {
		figure(&t.doc.borrow()).is_ok_and(|g| g.objects.iter().any(|o| o.constructor == "pol_reg"))
	})?;
	let g = figure(&t.doc.borrow())?;
	let built: Vec<&str> = g
		.objects
		.iter()
		.filter(|o| o.id > 21)
		.map(|o| o.constructor.as_str())
		.collect();
	let want = [
		"point_",
		"point_",
		"point_",
		"line_pp",
		"seg_pp",
		"pton_l",
		"point_",
		"circle_p",
		"pton_c",
		"pton_c",
		"tgline_p",
		"point_",
		"point_",
		"point_",
		"carc_ppp",
		"point_",
		"point_",
		"rect_pp",
		"vx_pol",
		"vx_pol",
		"compass_ps",
		"pts_lc",
		"obj_seq",
		"obj_seq",
		"point_",
		"point_",
		"point_",
		"point_",
		"pol_pts",
		"seg_pp",
		"midpt_s",
		"locus_pt",
		"point_",
		"point_",
		"pol_reg",
		"vx_pol",
		"vx_pol",
		"vx_pol",
	];
	check(built == want, || format!("{built:?}"))?;
	let at = |ctor: &str, k: usize| {
		g.objects
			.iter()
			.filter(|o| o.constructor == ctor)
			.nth(k)
			.and_then(|o| o.at)
			.map(|[x, y]| ((x * 1000.0).round() / 1000.0, (y * 1000.0).round() / 1000.0))
	};
	let (fig, ti) = g.figure();
	let locus = g.objects.iter().find(|o| o.constructor == "locus_pt").map(|o| o.id);
	let path = locus
		.and_then(|id| ti.iter().position(|&t| t == id))
		.and_then(|i| fig.shapes()[i].clone());
	check(
		matches!(&path, Some(Shape::Polygon(v)) if v.len() == 40
			&& v.iter().all(|q| (q.dist(Pt::new(53.0, 51.0)) - 1.5).abs() < 1e-6)),
		|| format!("locus {path:?}"),
	)?;
	let square: Vec<_> = (2..5).map(|k| at("vx_pol", k)).collect();
	check(
		square == [Some((37.0, 53.0)), Some((35.0, 55.0)), Some((37.0, 57.0))],
		|| format!("square {square:?}"),
	)?;
	check(at("pton_c", 0) == Some((58.0, 55.0)), || {
		format!("top {:?}", at("pton_c", 0))
	})?;
	check(at("pton_c", 1) == Some((58.0, 49.0)), || {
		format!("bottom {:?}", at("pton_c", 1))
	})?;
	check(
		at("vx_pol", 0) == Some((56.0, 40.0)) && at("vx_pol", 1) == Some((50.0, 40.0)),
		|| format!("corners {:?} {:?}", at("vx_pol", 0), at("vx_pol", 1)),
	)?;
	let near = |p: Option<(f64, f64)>, x: f64| p.is_some_and(|(a, b)| (a - x).abs() < 2e-3 && (b - 50.0).abs() < 2e-3);
	let crossings = (at("obj_seq", 0), at("obj_seq", 1));
	check(
		near(crossings.0, 58.0 - 5f64.sqrt()) && near(crossings.1, 58.0 + 5f64.sqrt()),
		|| format!("crossings {crossings:?}"),
	)?;
	let tangent_t = g
		.objects
		.iter()
		.filter(|o| o.constructor == "pton_c")
		.nth(1)
		.and_then(|o| o.param("t"));
	check(
		tangent_t.is_some_and(|t| (t - 1.5 * std::f64::consts::PI).abs() < 1e-9),
		|| format!("t {tangent_t:?}"),
	)?;
	c.h.shot("geometry-shapes.png")?;
	// C dragged down: segment AC grows and the compass circle with it.
	w.activate_with("geometry-menu", "pointer");
	v.drag_page((44.0, 44.0), (44.0, 42.0));
	let g = figure(&t.doc.borrow())?;
	let (fig, ti) = g.figure();
	let compass = g.objects.iter().find(|o| o.constructor == "compass_ps").map(|o| o.id);
	let radius = compass
		.and_then(|id| ti.iter().position(|&t| t == id))
		.and_then(|i| match fig.shapes()[i] {
			Some(Shape::Circle { radius, .. }) => Some(radius),
			_ => None,
		});
	check(radius.is_some_and(|r| (r - 80f64.sqrt()).abs() < 1e-9), || {
		format!("radius {radius:?}")
	})?;
	c.h.shot("geometry-shapes-dragged.png")?;
	// Hide/Show: a click hides the rectangle (`asho` 0), drawn faint while the tool is on; a second click shows it.
	let shown =
		|| figure(&t.doc.borrow()).map(|g| g.objects.iter().find(|o| o.constructor == "rect_pp").map(|o| o.shown));
	w.activate_with("geometry-menu", "hide-show");
	v.click_page(53.0, 42.0);
	check(shown()? == Some(false), || "the rectangle stays shown".into())?;
	c.h.shot("geometry-hide-show.png")?;
	v.click_page(53.0, 42.0);
	check(shown()? == Some(true), || "the rectangle stays hidden".into())?;
	keep_sample(&t, "geometry-shapes")?;
	// Delete all asks first, then leaves the hidden analytic window; Hide Scale hides the bar.
	w.activate_with("geometry-menu", "delete-all");
	c.h.dialog("Delete all", 10)?;
	c.h.pump(100);
	c.h.shot("geometry-delete-all-ask.png")?;
	c.h.answer("Delete all", "Yes")?;
	w.activate_with("geometry-menu", "scale");
	let g = figure(&t.doc.borrow())?;
	check(g.objects.len() == 21 && !g.scale_bar, || {
		format!("{} objects, scale bar {}", g.objects.len(), g.scale_bar)
	})?;
	c.h.shot("geometry-delete-all.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// Symmetry of a point (two points: the first is the centre), Reflection of a circle in a line, Translation and
/// Rotation of a segment, Dilation of a point with a typed factor, Translation of a triangle; named images get a
/// prime; images follow a drag. Intersection Point(s) of two circles and of two lines.
pub fn editor_geometry_transformations(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	v.menu("point");
	for (x, y, name) in [(40.0, 50.0, "A"), (48.0, 50.0, "B"), (44.0, 44.0, "C")] {
		v.click_page(x, y);
		focus_main(c)?;
		c.h.xdotool(&["type", name])?;
		c.wait(name, || v.mark_texts().iter().any(|m| m == name))?;
	}
	let steps: &[(&str, &[(f64, f64)])] = &[
		("segment", &[(40.0, 50.0), (48.0, 50.0)]),
		("vector", &[(36.0, 40.0), (36.0, 42.0)]),
		("circle", &[(56.0, 44.0), (58.0, 44.0)]),
		("line", &[(40.0, 50.0), (44.0, 44.0)]),
		("symmetry", &[(44.0, 44.0), (40.0, 50.0)]),
		("reflection", &[(42.0, 47.0), (58.0, 44.0)]),
		("translation", &[(44.0, 50.0), (36.0, 41.0)]),
		("rotation", &[(44.0, 50.0), (44.0, 44.0)]),
	];
	for (tool, clicks) in steps {
		w.activate_with("geometry-menu", tool);
		for &(x, y) in *clicks {
			v.click_page(x, y);
		}
	}
	focus_main(c)?;
	c.h.xdotool(&["type", "90"])?;
	c.h.xdotool(&["key", "Return"])?;
	// The keys reach the page only while the test waits.
	c.wait("90", || v.mark_texts().iter().any(|m| m == "90"))?;
	w.activate_with("geometry-menu", "dilation");
	v.click_page(44.0, 44.0);
	v.click_page(48.0, 50.0);
	focus_main(c)?;
	c.h.xdotool(&["type", "0.5"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("B '", || v.mark_texts().iter().any(|m| m == "B '"))?;
	// Run 5: a triangle's image; the crossings of two circles and of two lines.
	let steps: &[(&str, &[(f64, f64)])] = &[
		("triangle", &[(52.0, 54.0), (58.0, 54.0), (55.0, 57.0)]),
		("translation", &[(55.0, 54.0), (36.0, 41.0)]),
		("circle", &[(59.0, 44.0), (61.0, 44.0)]),
		("intersection", &[(54.0, 44.0), (61.0, 44.0)]),
		("line", &[(60.0, 40.0), (64.0, 46.0)]),
		("line", &[(60.0, 46.0), (64.0, 40.0)]),
		("intersection", &[(61.0, 41.5), (63.0, 41.5)]),
	];
	for (tool, clicks) in steps {
		w.activate_with("geometry-menu", tool);
		for &(x, y) in *clicks {
			v.click_page(x, y);
		}
	}
	let g = figure(&t.doc.borrow())?;
	let built: Vec<&str> = g
		.objects
		.iter()
		.filter(|o| o.id > 21 && o.constructor != "lbl_p")
		.map(|o| o.constructor.as_str())
		.collect();
	let want = [
		"point_",
		"point_",
		"point_",
		"seg_pp",
		"point_",
		"point_",
		"vector_pp",
		"point_",
		"circle_p",
		"line_pp",
		"symm_po",
		"refl_lo",
		"center_c",
		"transl_vo",
		"vx_subl",
		"vx_subl",
		"num_",
		"text_",
		"rot_ao",
		"vx_subl",
		"vx_subl",
		"num_",
		"text_",
		"rot_pno",
		"point_",
		"point_",
		"point_",
		"triangle_ppp",
		"transl_vo",
		"vx_pol",
		"vx_pol",
		"vx_pol",
		"point_",
		"circle_p",
		"pts_cc",
		"obj_seq",
		"obj_seq",
		// A Line's second click on nothing gives a direction.
		"point_",
		"line_p",
		"point_",
		"line_p",
		"point_ll",
	];
	check(built == want, || format!("{built:?}"))?;
	let at = |ctor: &str| -> Vec<[f64; 2]> {
		g.objects
			.iter()
			.filter(|o| o.constructor == ctor)
			.filter_map(|o| o.at)
			.collect()
	};
	check(at("vx_pol") == [[52.0, 56.0], [58.0, 56.0], [55.0, 59.0]], || {
		format!("{:?}", at("vx_pol"))
	})?;
	let h = 1.75f64.sqrt();
	let near = |p: &[[f64; 2]], q: &[[f64; 2]]| {
		p.len() == q.len() && p.iter().zip(q).all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9)
	};
	check(
		near(&at("obj_seq"), &[[57.5, 44.0 + h], [57.5, 44.0 - h]]) && near(&at("point_ll"), &[[62.0, 43.0]]),
		|| format!("{:?} {:?}", at("obj_seq"), at("point_ll")),
	)?;
	check(point(&g, "A '") == Some([48.0, 38.0]), || {
		format!("A' {:?}", point(&g, "A '"))
	})?;
	check(point(&g, "B '") == Some([46.0, 47.0]), || {
		format!("B' {:?}", point(&g, "B '"))
	})?;
	let shown = v.mark_texts();
	check(
		["A '", "90", "0.5"].iter().all(|m| shown.iter().any(|s| s == m)),
		|| format!("{shown:?}"),
	)?;
	c.h.shot("geometry-transformations.png")?;
	// C dragged: the images about it follow.
	w.activate_with("geometry-menu", "pointer");
	v.drag_page((44.0, 44.0), (44.0, 42.0));
	let g = figure(&t.doc.borrow())?;
	check(
		point(&g, "A '") == Some([48.0, 34.0]) && point(&g, "B '") == Some([46.0, 46.0]),
		|| format!("{:?} {:?}", point(&g, "A '"), point(&g, "B '")),
	)?;
	c.h.shot("geometry-transformations-dragged.png")?;
	// A drag on nothing pans the page 2 units right; the document keeps the new view.
	let view = |g: &nspire_doc::apps::Geometry| g.view.unwrap_or_default();
	let before = view(&g);
	v.drag_page((62.0, 57.0), (60.0, 57.0));
	let after = view(&figure(&t.doc.borrow())?);
	check(
		(after[0] - before[0] - 2.0).abs() < 1e-9 && (after[1] - before[1]).abs() < 1e-9,
		|| format!("{before:?} to {after:?}"),
	)?;
	c.h.shot("geometry-panned.png")?;
	// Hide/Show: a hidden point's name goes with it, and shows faint while the tool is on.
	let b = point(&figure(&t.doc.borrow())?, "B").ok_or("no B")?;
	w.activate_with("geometry-menu", "hide-show");
	v.click_page(b[0], b[1]);
	check(v.mark_texts().iter().any(|m| m == "B"), || {
		format!("{:?}", v.mark_texts())
	})?;
	w.activate_with("geometry-menu", "pointer");
	check(!v.mark_texts().iter().any(|m| m == "B"), || {
		format!("{:?}", v.mark_texts())
	})?;
	c.h.shot("geometry-hidden-name.png")?;
	keep_sample(&t, "geometry-transformations")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// The screen pixel of page point `(x, y)`.
fn screen(c: &Ctx, v: &GeometryView, x: f64, y: f64) -> Result<(i32, i32), String> {
	// A page built again (Undo, Redo, Settings) has no place in the window until the next frame lays it out.
	c.wait("the page laid out", || v.area.width() > 0 && v.area.height() > 0)?;
	let (px, py) = v.px_of(Pt::new(x, y));
	let pt = v
		.area
		.compute_point(&c.w.win, &gtk::graphene::Point::new(px as f32, py as f32))
		.ok_or("page position")?;
	Ok((pt.x().round() as i32, pt.y().round() as i32))
}

/// A real drag on the page from page point `from` to `to`.
fn drag(c: &Ctx, v: &GeometryView, from: [f64; 2], to: [f64; 2]) -> Result<(), String> {
	let (x0, y0) = screen(c, v, from[0], from[1])?;
	let (x1, y1) = screen(c, v, to[0], to[1])?;
	c.h.xdotool(&["mousemove", &x0.to_string(), &y0.to_string()])?;
	c.h.pump(150);
	c.h.xdotool(&["mousedown", "1"])?;
	c.h.pump(150);
	for i in 1..=10 {
		let (x, y) = (x0 + (x1 - x0) * i / 10, y0 + (y1 - y0) * i / 10);
		c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
		c.h.pump(30);
	}
	c.h.xdotool(&["mouseup", "1"])?;
	Ok(())
}

/// One real click on the page at page point `(x, y)`.
pub(super) fn click(c: &Ctx, v: &GeometryView, x: f64, y: f64) -> Result<(), String> {
	let (sx, sy) = screen(c, v, x, y)?;
	c.h.xdotool(&["mousemove", &sx.to_string(), &sy.to_string(), "click", "1"])?;
	c.h.pump(100);
	Ok(())
}

/// One real click at widget pixel `(x, y)` of the page.
fn click_px(c: &Ctx, v: &GeometryView, x: f64, y: f64) -> Result<(), String> {
	c.wait("the page laid out", || v.area.width() > 0 && v.area.height() > 0)?;
	let pt = v
		.area
		.compute_point(&c.w.win, &gtk::graphene::Point::new(x as f32, y as f32))
		.ok_or("page position")?;
	let (sx, sy) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &sx.to_string(), &sy.to_string(), "click", "1"])?;
	c.h.pump(100);
	Ok(())
}

/// With the mouse: a segment and its length, a ray (its `sm2` the click's distance, at least 6), Measurement transfer of
/// the length onto the ray (the point follows the segment), Calculate of a text with the length for its variable
/// (the result follows too), and Attributes making the segment thick and dotted.
pub fn editor_geometry_attributes(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	check(t.angle_shown() == "DEG", || {
		format!("the header shows {}", t.angle_shown())
	})?;
	let count =
		|ctor: &str| figure(&t.doc.borrow()).map_or(0, |g| g.objects.iter().filter(|o| o.constructor == ctor).count());
	let steps: &[(&str, &[(f64, f64)])] = &[
		("segment", &[(40.0, 54.0), (46.0, 54.0)]),
		("length", &[(43.0, 54.0), (43.0, 56.0)]),
		("ray", &[(40.0, 46.0), (48.0, 46.0)]),
	];
	for (tool, clicks) in steps {
		w.activate_with("geometry-menu", tool);
		for &(x, y) in *clicks {
			click(c, &v, x, y)?;
		}
	}
	c.wait("the ray", || count("ray_p") == 1)?;
	let g = figure(&t.doc.borrow())?;
	let ray_id = g.objects.iter().find(|o| o.constructor == "ray_p").ok_or("no ray")?.id;
	// `sm2` is a field of the object, not of its constructor: read it from the XML after `ray_p`.
	let xml = t.doc.borrow().pane(PAGE).map_err(|e| e.to_string())?.element().to_xml();
	let sm2 = xml
		.split_once("ray_p>")
		.and_then(|(_, s)| s.split_once("sm2>"))
		.and_then(|(_, s)| s.split('<').next())
		.and_then(|s| s.parse::<f64>().ok());
	check(sm2.is_some_and(|d| (d - 8.0).abs() < 0.1), || {
		format!("ray sm2 {sm2:?}")
	})?;
	// A real click inside the length's text.
	let click_length = || -> Result<(), String> {
		let g = figure(&t.doc.borrow())?;
		let length = g
			.objects
			.iter()
			.find(|o| o.constructor == "length_s")
			.ok_or("no length")?
			.id;
		let text = g
			.objects
			.iter()
			.find(|o| o.constructor == "text_" && o.parents == [length])
			.and_then(|o| o.at)
			.ok_or("no length text")?;
		let (tx, ty) = v.px_of(Pt::new(text[0], text[1]));
		click_px(c, &v, tx + 6.0, ty + 6.0)
	};
	// Measurement transfer: the length's text, then the ray.
	w.activate_with("geometry-menu", "measurement-transfer");
	click_length()?;
	click(c, &v, 42.0, 46.0)?;
	c.wait("the transferred point", || count("meastr_r") == 1)?;
	let moved = |g: &Geometry| {
		g.objects
			.iter()
			.find(|o| o.constructor == "meastr_r")
			.and_then(|o| o.at)
	};
	let at = moved(&figure(&t.doc.borrow())?);
	check(
		at.is_some_and(|[x, y]| Pt::new(x, y).dist(Pt::new(46.0, 46.0)) < 0.1),
		|| format!("{at:?}"),
	)?;
	let par = figure(&t.doc.borrow())?
		.objects
		.iter()
		.find(|o| o.constructor == "meastr_r")
		.map(|o| o.parents.clone());
	check(
		par.as_ref().is_some_and(|p| p.first() == Some(&ray_id) && p.len() == 2),
		|| format!("{par:?}"),
	)?;
	// A typed value goes along a vector and, from a point on it, round a circle.
	let steps: &[(&str, &[(f64, f64)])] = &[
		("vector", &[(40.0, 42.0), (48.0, 42.0)]),
		("circle", &[(58.0, 46.0), (60.0, 46.0)]),
	];
	for (tool, clicks) in steps {
		w.activate_with("geometry-menu", tool);
		for &(x, y) in *clicks {
			click(c, &v, x, y)?;
		}
	}
	for (typed, clicks, ctor, want) in [
		("3", &[(46.0, 42.0)][..], "meastr_v", Pt::new(43.0, 42.0)),
		(
			"2",
			&[(58.0, 48.0), (58.0, 48.0)][..],
			"meastr_c",
			Pt::new(58.0 - 2.0 * 1f64.sin(), 46.0 + 2.0 * 1f64.cos()),
		),
	] {
		w.activate_with("geometry-menu", "measurement-transfer");
		focus_main(c)?;
		c.h.xdotool(&["type", typed])?;
		c.wait("the typed value", || v.mark_texts().contains(&format!("{typed}|")))?;
		c.h.xdotool(&["key", "Return"])?;
		for &(x, y) in clicks {
			click(c, &v, x, y)?;
		}
		c.wait("the point of the typed value", || count(ctor) == 1)?;
		let at = figure(&t.doc.borrow())?
			.objects
			.iter()
			.find(|o| o.constructor == ctor)
			.and_then(|o| o.at);
		check(at.is_some_and(|[x, y]| Pt::new(x, y).dist(want) < 0.1), || {
			format!("{ctor} {at:?}, not {want:?}")
		})?;
	}
	c.h.shot("geometry-transfer.png")?;
	// The segment longer by 2: the point moves 2 along the ray.
	w.activate_with("geometry-menu", "pointer");
	v.drag_page((46.0, 54.0), (48.0, 54.0));
	let at = moved(&figure(&t.doc.borrow())?);
	check(
		at.is_some_and(|[x, y]| Pt::new(x, y).dist(Pt::new(48.0, 46.0)) < 0.1),
		|| format!("after the drag {at:?}"),
	)?;
	// Calculate: the text a*2, then the length's text for a, then the place; the result follows a drag.
	w.activate_with("geometry-menu", "text");
	click(c, &v, 52.0, 58.0)?;
	focus_main(c)?;
	c.h.xdotool(&["type", "a*2"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the text", || v.mark_texts().iter().any(|m| m == "a·2"))?;
	w.activate_with("geometry-menu", "calculate");
	let (ex, ey) = v.px_of(Pt::new(52.0, 58.0));
	click_px(c, &v, ex + 6.0, ey + 6.0)?;
	c.wait("the name it asks for", || {
		v.hint_shown().is_some_and(|h| h.ends_with("click a value for a"))
	})?;
	click_length()?;
	click(c, &v, 52.0, 52.0)?;
	// The result is twice the length, and its text shows on the page.
	let doubled = || {
		figure(&t.doc.borrow()).ok().and_then(|g| {
			let length = g.objects.iter().find(|o| o.constructor == "length_s")?.value?;
			let calc = g.objects.iter().find(|o| o.constructor == "calc")?;
			let text = g.objects.iter().find(|o| o.parents == [calc.id])?.text.clone()?;
			let value = calc.value?;
			((value - 2.0 * length).abs() < 1e-9).then_some((value, text))
		})
	};
	c.wait("the result", || {
		doubled().is_some_and(|(_, s)| v.mark_texts().contains(&s))
	})?;
	let before = doubled().map(|(x, _)| x);
	w.activate_with("geometry-menu", "pointer");
	v.drag_page((48.0, 54.0), (47.0, 54.0));
	c.wait("the result follows", || {
		doubled().is_some_and(|(x, s)| Some(x) != before && v.mark_texts().contains(&s))
	})?;
	check(count("calc") == 1 && count("r_expr") == 1, || "no calc".into())?;
	// A number typed as a text is a value too.
	w.activate_with("geometry-menu", "text");
	click(c, &v, 58.0, 58.0)?;
	focus_main(c)?;
	c.h.xdotool(&["type", "7"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the number", || v.mark_texts().iter().any(|m| m == "7"))?;
	w.activate_with("geometry-menu", "calculate");
	click_px(c, &v, ex + 6.0, ey + 6.0)?;
	let (nx, ny) = v.px_of(Pt::new(58.0, 58.0));
	click_px(c, &v, nx + 4.0, ny + 6.0)?;
	click(c, &v, 58.0, 48.0)?;
	c.wait("twice seven", || v.mark_texts().iter().any(|m| m == "14"))?;
	w.activate_with("geometry-menu", "pointer");
	// Settings: Float 6 and Gradian reach the page's numbers and the document as one step.
	w.activate_with("geometry-menu", "settings");
	let (dlg, body) = c.h.dialog("Graphs & Geometry Settings", 10)?;
	check(body.contains("Geometry Angle:"), || body.clone())?;
	for (name, at) in [("gg_ddig", 7), ("gg_geomang", 3)] {
		crate::find_named(dlg.upcast_ref(), name)
			.and_then(|w| w.downcast::<gtk::DropDown>().ok())
			.ok_or_else(|| format!("no {name}"))?
			.set_selected(at);
	}
	c.h.pump(200);
	c.h.shot("geometry-settings.png")?;
	crate::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("six digits", || {
		figure(&t.doc.borrow()).is_ok_and(|g| {
			g.digits == nspire_math::format::DisplayDigits::FloatN(6)
				&& g.angle == 3
				&& g.objects
					.iter()
					.any(|o| o.constructor == "length_s" && o.precision == Some(6))
		})
	})?;
	check(t.doc.borrow().setting("gg_geomang").as_deref() == Some("3"), || {
		"gg_geomang".into()
	})?;
	check(t.angle_shown() == "GRAD", || {
		format!("the header shows {}", t.angle_shown())
	})?;
	// A change of the document's settings builds the page's view again.
	let v = t.geometry_view().ok_or("no Geometry view")?;
	// Attributes: a click on the segment, then thick and dotted.
	w.activate_with("geometry-menu", "attributes");
	click(c, &v, 41.0, 54.0)?;
	let (dlg, body) = c.h.dialog("Attributes", 10)?;
	check(body.contains("Line weight:"), || body.clone())?;
	for (name, at) in [("line-weight", 2), ("line-style", 1)] {
		crate::find_named(dlg.upcast_ref(), name)
			.and_then(|w| w.downcast::<gtk::DropDown>().ok())
			.ok_or_else(|| format!("no {name}"))?
			.set_selected(at);
	}
	crate::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	let pen = || {
		figure(&t.doc.borrow()).ok().and_then(|g| {
			g.objects
				.iter()
				.find(|o| o.class == "segment")
				.map(|o| (o.weight, o.style))
		})
	};
	c.wait("thick and dotted", || pen() == Some((2, 1)))?;
	// A measurement has digits of its own.
	let length = || {
		figure(&t.doc.borrow())
			.ok()
			.and_then(|g| {
				let n = g
					.objects
					.iter()
					.find(|o| o.class == "number" && o.constructor.starts_with("length"))?
					.id;
				g.objects
					.iter()
					.find(|o| o.parents.first() == Some(&n) && o.class == "text")?
					.text
					.clone()
			})
			.unwrap_or_default()
	};
	let (lx, ly) = v.mark_place(&length()).ok_or("the length has no place")?;
	click_px(c, &v, lx + 6.0, ly + 6.0)?;
	let (dlg, _) = c.h.dialog("Attributes", 10)?;
	crate::find_named(dlg.upcast_ref(), "display-digits")
		.and_then(|w| w.downcast::<gtk::DropDown>().ok())
		.ok_or("no display-digits")?
		.set_selected(2);
	crate::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("the length with 2 digits", || {
		length() == "7 cm" || length() == "7.0 cm"
	})
	.map_err(|e| format!("{e}: {}", length()))?;
	w.activate("undo");
	c.wait("its digits back", || length().len() > 6)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	w.activate_with("geometry-menu", "attributes");
	// A point has a style in place of a line.
	click(c, &v, 40.0, 46.0)?;
	let (dlg, body) = c.h.dialog("Attributes", 10)?;
	check(body.contains("Point style:") && !body.contains("Line weight:"), || {
		body.clone()
	})?;
	crate::find_named(dlg.upcast_ref(), "point-style")
		.and_then(|w| w.downcast::<gtk::DropDown>().ok())
		.ok_or("no point-style")?
		.set_selected(10);
	crate::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("a large ring", || {
		figure(&t.doc.borrow()).is_ok_and(|g| g.objects.iter().any(|o| o.class == "point" && o.dot == 10))
	})?;
	// Reflection of the ray in the segment: the image is a ray.
	w.activate_with("geometry-menu", "reflection");
	click(c, &v, 41.0, 54.0)?;
	click(c, &v, 43.0, 46.0)?;
	c.wait("the ray's image", || {
		figure(&t.doc.borrow()).is_ok_and(|g| g.objects.iter().any(|o| o.class == "ray" && o.constructor == "refl_lo"))
	})?;
	c.h.pump(200);
	c.h.shot("geometry-attributes.png")?;
	// Hide/Show takes a text: it stays faint while the tool is on.
	w.activate_with("geometry-menu", "hide-show");
	click_px(c, &v, ex + 6.0, ey + 6.0)?;
	let free = || {
		figure(&t.doc.borrow()).ok().and_then(|g| {
			g.objects
				.iter()
				.find(|o| o.class == "text" && o.text.as_deref() == Some("a*2"))
				.map(|o| o.shown)
		})
	};
	c.wait("the text hidden", || free() == Some(false))?;
	check(v.mark_texts().iter().any(|m| m == "a·2"), || {
		format!("{:?}", v.mark_texts())
	})?;
	c.h.pump(100);
	c.h.shot("geometry-hidden-text.png")?;
	w.activate_with("geometry-menu", "pointer");
	check(!v.mark_texts().iter().any(|m| m == "a·2"), || {
		format!("{:?}", v.mark_texts())
	})?;
	// An angle now shows in gradians: B, A and the ray's start make a right angle.
	w.activate_with("geometry-menu", "angle");
	for (x, y) in [(47.0, 54.0), (40.0, 54.0), (40.0, 46.0)] {
		click(c, &v, x, y)?;
	}
	c.wait("an angle in gradians", || {
		v.mark_texts().iter().any(|m| m.ends_with(" grad"))
	})?;
	c.h.pump(100);
	c.h.shot("geometry-angle-grad.png")?;
	keep_sample(&t, "geometry-attributes")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// The Point tool puts a point where the mouse clicks, and the Line tool takes a point and a direction; the
/// pointer drags the point with the mouse and the line follows. Undo and Redo step through the drag and the line.
pub fn editor_geometry_mouse(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let count =
		|class: &str| figure(&t.doc.borrow()).map_or(0, |g| g.objects.iter().filter(|o| o.class == class).count());
	let a_at = || figure(&t.doc.borrow()).ok().and_then(|g| point(&g, "A"));
	w.activate_with("geometry-menu", "point");
	click(c, &v, 40.0, 50.0)?;
	c.wait("a point", || count("point") == 1)?;
	focus_main(c)?;
	c.h.xdotool(&["type", "A"])?;
	c.wait("name A", || v.mark_texts().iter().any(|m| m == "A"))?;
	// A widget pixel is 1/15 of a page unit.
	w.activate_with("geometry-menu", "line");
	c.wait("A stored", || a_at().is_some())?;
	let a = a_at();
	check(
		a.is_some_and(|[x, y]| Pt::new(x, y).dist(Pt::new(40.0, 50.0)) < 0.1),
		|| format!("{a:?}"),
	)?;
	// Line: the point A, then a click that gives the direction and makes no point.
	click(c, &v, 40.0, 50.0)?;
	click(c, &v, 44.0, 53.0)?;
	c.wait("line", || count("line") == 1)?;
	let g = figure(&t.doc.borrow())?;
	let line = g.objects.iter().find(|o| o.class == "line").ok_or("no line")?.clone();
	let a_id = g
		.objects
		.iter()
		.find(|o| o.name.as_deref() == Some("A"))
		.map(|o| o.id)
		.ok_or("no A")?;
	check(
		line.constructor == "line_p"
			&& line.parents == [a_id]
			&& line.param("ux").is_some_and(|u| (u - 0.8).abs() < 0.02)
			&& line.param("uy").is_some_and(|u| (u - 0.6).abs() < 0.02)
			&& count("point") == 1,
		|| format!("{line:?}"),
	)?;
	// Escape takes the pointer back; a real drag moves A, and the line with it.
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("pointer", || v.tool() == Tool::Pointer)?;
	drag(c, &v, [40.0, 50.0], [42.0, 51.0])?;
	c.wait("A dragged", || {
		a_at().is_some_and(|[x, y]| Pt::new(x, y).dist(Pt::new(42.0, 51.0)) < 0.1)
	})?;
	// The name goes alone.
	let name_at = || {
		let g = figure(&t.doc.borrow()).ok()?;
		g.objects.iter().find(|o| o.constructor == "lbl_p").and_then(|o| o.at)
	};
	let (was, [x, y]) = (a_at(), name_at().ok_or("no name")?);
	drag(c, &v, [x + 0.3, y - 0.8], [x + 3.3, y + 1.2])?;
	c.wait("the name dragged", || {
		name_at().is_some_and(|[u, v]| (u - x - 3.0).abs() < 0.1 && (v - y - 2.0).abs() < 0.1)
	})?;
	check(a_at() == was, || format!("A went too: {:?}", a_at()))?;
	w.activate("undo");
	c.wait("the name back", || name_at() == Some([x, y]))?;
	let v = tab(c)?.geometry_view().ok_or("no Geometry view")?;
	click(c, &v, x + 0.3, y - 0.8)?;
	c.h.shot("geometry-name-selected.png")?;
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("the name deleted", || {
		name_at().is_none() && a_at().is_none() && count("point") == 1
	})?;
	w.activate("undo");
	c.wait("the name again", || name_at() == Some([x, y]) && a_at() == was)?;
	let at = a_at().ok_or("A")?;
	let (fig, _) = figure(&t.doc.borrow())?.figure();
	let through = fig.shapes().iter().flatten().find_map(|s| match s {
		Shape::Line(p, q) => Some((*p, *q)),
		_ => None,
	});
	check(
		through
			.is_some_and(|(p, q)| p.dist(Pt::new(at[0], at[1])) < 1e-9 && ((q - p).y / (q - p).x - 0.75).abs() < 0.05),
		|| format!("{through:?} {at:?}"),
	)?;
	c.h.shot("geometry-mouse.png")?;
	// Undo puts A back and Redo moves it again; the line undone and redone comes back as it was.
	w.activate("undo");
	c.wait("undo the drag", || a_at() == a)?;
	w.activate("redo");
	c.wait("redo the drag", || a_at() == Some(at))?;
	w.activate("undo");
	w.activate("undo");
	c.wait("undo the line", || count("line") == 0 && a_at() == a)?;
	w.activate("redo");
	c.wait("redo the line", || count("line") == 1)?;
	let again = figure(&t.doc.borrow())?;
	let redone = again.objects.iter().find(|o| o.class == "line").ok_or("no line")?;
	check(*redone == line, || format!("{redone:?} after {line:?}"))?;
	w.activate("redo");
	c.wait("redo the drag again", || a_at() == Some(at))?;
	// The page shown after Redo takes clicks.
	let v = tab(c)?.geometry_view().ok_or("no Geometry view")?;
	w.activate_with("geometry-menu", "point");
	click(c, &v, 46.0, 46.0)?;
	c.wait("a point after Redo", || count("point") == 2)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// Shapes ▸ Ellipse: two foci and a point, clicked on empty page, make three points and TI's `el_ffp`; a dragged
/// focus takes the ellipse with it; undo and redo take it away and back. Area measures it as TI's `area_e`.
pub fn editor_geometry_ellipse(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let ellipse = || {
		figure(&t.doc.borrow())
			.ok()
			.and_then(|g| g.objects.iter().find(|o| o.constructor == "el_ffp").cloned())
	};
	w.activate_with("geometry-menu", "ellipse");
	for (x, y) in [(40.0, 50.0), (46.0, 50.0), (43.0, 54.0)] {
		v.click_page(x, y);
	}
	c.wait("ellipse", || ellipse().is_some())?;
	let e = ellipse().ok_or("no ellipse")?;
	check(e.class == "geoellipse" && e.parents.len() == 3, || format!("{e:?}"))?;
	// Foci 6 apart through a point 5 from each: a = 5, so the first corner is 5 right of the centre (43, 50).
	let first = || {
		let (fig, ti) = figure(&t.doc.borrow()).ok()?.figure();
		let i = ti.iter().position(|&id| id == e.id)?;
		match fig.shapes().get(i)? {
			Some(Shape::Polygon(v)) => v.first().copied(),
			_ => None,
		}
	};
	check(first().is_some_and(|p| p.dist(Pt::new(48.0, 50.0)) < 1e-9), || {
		format!("{:?}", first())
	})?;
	c.h.pump(100);
	c.h.shot("geometry-ellipse.png")?;
	// The pointer drags the second focus 2 up: the ellipse turns with its foci.
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("pointer", || v.tool() == Tool::Pointer)?;
	v.drag_page((46.0, 50.0), (46.0, 52.0));
	c.wait("ellipse turned", || first().is_some_and(|p| p.y > 50.5))?;
	w.activate("undo");
	c.wait("focus back", || {
		first().is_some_and(|p| p.dist(Pt::new(48.0, 50.0)) < 1e-9)
	})?;
	w.activate("undo");
	c.wait("no ellipse", || ellipse().is_none())?;
	w.activate("redo");
	c.wait("ellipse again", || ellipse().is_some())?;
	// Run 10: Area takes the ellipse, its text goes below it: πab = 20π.
	let area = || {
		figure(&t.doc.borrow())
			.ok()
			.and_then(|g| g.objects.iter().find(|o| o.constructor == "area_e").cloned())
	};
	// Undo and redo draw the page anew.
	let v = t.geometry_view().ok_or("no Geometry view")?;
	w.activate_with("geometry-menu", "area");
	v.click_page(48.0, 50.0);
	v.click_page(50.0, 56.0);
	c.wait("area", || area().is_some())?;
	c.wait("area shown", || v.mark_texts().iter().any(|s| s == "62.83 cm\u{b2}"))?;
	c.h.pump(100);
	c.h.shot("geometry-ellipse-area.png")?;
	w.activate("undo");
	c.wait("no area", || area().is_none())?;
	Ok(())
}

/// Shapes ▸ Hyperbola: two foci and a point make TI's `hyperb_ffp` with two branches; Conic by Five Points makes
/// `conic_5p`. A click with the pointer far
/// out on a branch, or on a parabola 200 units from its vertex, selects it; undo and redo take the hyperbola away and
/// back.
pub fn editor_geometry_hyperbola(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let made = |ctor: &str| {
		figure(&t.doc.borrow())
			.ok()
			.and_then(|g| g.objects.iter().find(|o| o.constructor == ctor).cloned())
	};
	w.activate_with("geometry-menu", "hyperbola");
	for (x, y) in [(40.0, 50.0), (46.0, 50.0), (44.0, 52.0)] {
		v.click_page(x, y);
	}
	c.wait("hyperbola", || made("hyperb_ffp").is_some())?;
	let h = made("hyperb_ffp").ok_or("no hyperbola")?;
	check(h.class == "geohyperbola" && h.parents.len() == 3, || format!("{h:?}"))?;
	let branches = || {
		let (fig, ti) = figure(&t.doc.borrow()).ok()?.figure();
		let i = ti.iter().position(|&id| id == h.id)?;
		match fig.shapes().get(i)? {
			Some(Shape::Curve(b)) => Some(b.len()),
			_ => None,
		}
	};
	check(branches() == Some(2), || format!("{:?}", branches()))?;
	w.activate("undo");
	c.wait("no hyperbola", || made("hyperb_ffp").is_none())?;
	w.activate("redo");
	c.wait("hyperbola again", || made("hyperb_ffp").is_some_and(|o| o.id == h.id))?;
	// Undo and redo draw the page anew.
	let v = t.geometry_view().ok_or("no Geometry view")?;
	// Run 10's five points, 5 units left, make TI's `conic_5p`.
	w.activate_with("geometry-menu", "conic-five-points");
	for (x, y) in [
		(47.98, 58.11),
		(50.5, 59.32),
		(53.11, 58.11),
		(52.81, 55.5),
		(48.58, 55.5),
	] {
		v.click_page(x, y);
	}
	c.wait("conic", || made("conic_5p").is_some())?;
	let k = made("conic_5p").ok_or("no conic")?;
	check(k.class == "geogenericconic" && k.parents.len() == 5, || {
		format!("{k:?}")
	})?;
	w.activate_with("geometry-menu", "parabola");
	v.click_page(52.0, 49.0);
	v.click_page(52.0, 48.0);
	c.wait("parabola", || made("pab_fv").is_some())?;
	let p = made("pab_fv").ok_or("no parabola")?;
	c.h.pump(100);
	c.h.shot("geometry-hyperbola.png")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("pointer", || v.tool() == Tool::Pointer)?;
	// Foci 6 apart, √20 and √8 from the point: a = √5 − √2, b² = 9 − a². The branch 300 units above the centre.
	let a = 5f64.sqrt() - 2f64.sqrt();
	let b = (9.0 - a * a).sqrt();
	v.click_page(43.0 + a * (1.0 + (300.0 / b).powi(2)).sqrt(), 350.0);
	c.wait("far branch selected", || v.selected() == Some(h.id))?;
	// Focus 1 above the vertex: y = x² / 4 from it.
	v.click_page(252.0, 48.0 + 10_000.0);
	c.wait("far parabola selected", || v.selected() == Some(p.id))?;
	Ok(())
}

/// Trace ▸ Geometry Trace: a click on a point or a segment, then drags, leave a copy at each step; the document
/// keeps only the point's new place, as TI's does (run 10). Erase Geometry Trace takes the copies away.
pub fn editor_geometry_trace(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let built = || {
		figure(&t.doc.borrow()).map_or(Vec::new(), |g| {
			g.objects
				.iter()
				.filter(|o| o.id > 21)
				.map(|o| (o.constructor.clone(), o.at))
				.collect()
		})
	};
	w.activate_with("geometry-menu", "point");
	v.click_page(40.0, 50.0);
	c.wait("a point", || built().len() == 1)?;
	w.activate_with("geometry-menu", "geometry-trace");
	v.click_page(40.0, 50.0);
	for (from, to) in [
		((40.0, 50.0), (42.0, 51.0)),
		((42.0, 51.0), (44.0, 52.0)),
		((44.0, 52.0), (46.0, 53.0)),
	] {
		v.drag_page(from, to);
	}
	// A copy where each step started; the point itself is at the end.
	c.wait("three copies", || v.trace_marks().len() == 3)?;
	let marks = v.trace_marks();
	check(
		marks
			.iter()
			.zip([(40.0, 50.0), (42.0, 51.0), (44.0, 52.0)])
			.all(|(m, (x, y))| matches!(m, Shape::Point(p) if p.dist(Pt::new(x, y)) < 1e-9)),
		|| format!("{marks:?}"),
	)?;
	let b = built();
	check(
		b.len() == 1
			&& b[0].0 == "point_"
			&& b[0]
				.1
				.is_some_and(|[x, y]| Pt::new(x, y).dist(Pt::new(46.0, 53.0)) < 1e-9),
		|| format!("{b:?}"),
	)?;
	c.h.pump(100);
	c.h.shot("geometry-trace.png")?;
	w.activate_with("geometry-menu", "erase-trace");
	c.wait("erased", || v.trace_marks().is_empty())?;
	// A traced segment leaves a copy of itself where a dragged end moved it from.
	w.activate_with("geometry-menu", "segment");
	v.click_page(40.0, 47.0);
	v.click_page(44.0, 47.0);
	c.wait("a segment", || built().len() == 4)?;
	w.activate_with("geometry-menu", "geometry-trace");
	v.click_page(42.0, 47.0);
	v.drag_page((44.0, 47.0), (45.0, 49.0));
	let copied = |m: &[Shape]| {
		matches!(m, [Shape::Segment(a, b)]
			if a.dist(Pt::new(40.0, 47.0)) < 1e-9 && b.dist(Pt::new(44.0, 47.0)) < 1e-9)
	};
	c.wait("a copy of the segment", || copied(&v.trace_marks()))?;
	c.h.pump(100);
	c.h.shot("geometry-trace-segment.png")?;
	w.activate_with("geometry-menu", "erase-trace");
	c.wait("erased again", || v.trace_marks().is_empty())?;
	Ok(())
}

/// A line shows from 2 units before its point to 6 units on, and a click past its end takes nothing. A drag of an end
/// makes it longer or shorter; a ray keeps its start.
pub fn editor_geometry_line_ends(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let extent = |class: &str| {
		let g = figure(&t.doc.borrow()).ok()?;
		g.objects.iter().find(|o| o.class == class)?.extent
	};
	let is = |class: &str, from: f64, to: f64| {
		extent(class).is_some_and(|[a, b]| (a - from).abs() < 0.15 && (b - to).abs() < 0.15)
	};
	w.activate_with("geometry-menu", "line");
	v.click_page(40.0, 50.0);
	v.click_page(44.0, 50.0);
	c.wait("a line", || is("line", 0.0, 6.0))?;
	w.activate_with("geometry-menu", "ray");
	v.click_page(40.0, 45.0);
	v.click_page(44.0, 45.0);
	c.wait("a ray", || is("ray", 0.0, 6.0))?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("pointer", || v.tool() == Tool::Pointer)?;
	click(c, &v, 48.0, 50.0)?;
	check(v.selected().is_none(), || "a click past the end takes the line".into())?;
	drag(c, &v, [46.0, 50.0], [50.0, 50.4])?;
	c.wait("a longer line", || is("line", -2.0, 10.0))?;
	click(c, &v, 48.0, 50.0)?;
	check(v.selected().is_some(), || {
		"a click on the longer part takes nothing".into()
	})?;
	drag(c, &v, [38.0, 50.0], [36.0, 50.0])?;
	c.wait("longer before its point too", || is("line", -4.0, 10.0))?;
	drag(c, &v, [46.0, 45.0], [43.0, 45.0])?;
	c.wait("a shorter ray", || is("ray", 0.0, 3.0))?;
	c.h.shot("geometry-line-ends.png")?;
	// Beside its start a ray still moves with its point.
	drag(c, &v, [40.7, 45.0], [40.7, 43.0])?;
	c.h.pump(200);
	check(is("ray", 0.0, 3.0), || format!("{:?}", extent("ray")))?;
	w.activate("undo");
	w.activate("undo");
	c.wait("the ray back", || is("ray", 0.0, 6.0) && is("line", -4.0, 10.0))?;
	Ok(())
}

/// Shapes ▸ Parabola: the focus, then a click on a line makes TI's `pab_fd` on that directrix; the focus, then a click
/// on nothing makes the vertex point and `pab_fv` (run 9).
pub fn editor_geometry_parabola(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let built = || {
		figure(&t.doc.borrow()).map_or(Vec::new(), |g| {
			g.objects
				.iter()
				.filter(|o| o.id > 21)
				.map(|o| o.constructor.clone())
				.collect::<Vec<_>>()
		})
	};
	w.activate_with("geometry-menu", "line");
	v.click_page(38.0, 46.0);
	v.click_page(50.0, 46.0);
	c.wait("line", || built().len() == 2)?;
	w.activate_with("geometry-menu", "parabola");
	v.click_page(44.0, 49.0);
	v.click_page(46.0, 46.0);
	c.wait("parabola on the line", || built().len() == 4)?;
	v.click_page(44.0, 49.0);
	v.click_page(44.0, 51.0);
	c.wait("parabola by its vertex", || built().len() == 6)?;
	let b = built();
	check(
		b == ["point_", "line_p", "point_", "pab_fd", "point_", "pab_fv"],
		|| format!("{b:?}"),
	)?;
	c.h.pump(100);
	c.h.shot("geometry-parabola.png")?;
	Ok(())
}

/// An ellipse and a parabola are smooth curves at 100 % and at 500 %; the parabola runs out to the page's edges.
/// The shots are for a look: the curve tests are the unit tests in `ui/geometry.rs`.
pub fn editor_geometry_smooth_conics(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let built = || {
		figure(&t.doc.borrow()).map_or(Vec::new(), |g| {
			g.objects
				.iter()
				.filter(|o| o.id > 21)
				.map(|o| o.constructor.clone())
				.collect::<Vec<_>>()
		})
	};
	w.activate_with("geometry-menu", "ellipse");
	for (x, y) in [(46.0, 49.0), (54.0, 49.0), (50.0, 52.0)] {
		v.click_page(x, y);
	}
	c.wait("ellipse", || built().len() == 4)?;
	w.activate_with("geometry-menu", "parabola");
	v.click_page(50.0, 46.0);
	v.click_page(50.0, 45.0);
	c.wait("parabola", || built().len() == 7)?;
	let zoom =
		|z: &str| WidgetExt::activate_action(&w.win, "win.zoom", Some(&z.to_variant())).map_err(|e| e.to_string());
	for z in [100, 500] {
		zoom(&z.to_string())?;
		c.wait(&format!("zoom {z}%"), || t.zoom_shown() == Some(z))?;
		c.h.pump(200);
		c.h.shot(&format!("geometry-conics-{z}.png"))?;
	}
	zoom("fit")?;
	c.wait("Fit", || w.config.borrow().zoom().is_none())?;
	Ok(())
}

/// View ▸ Show Analytic Window keeps the Geometry view and shows the window's frame, axes and end values, saved as
/// TI writes it (`mode` 0); undo and redo take it away and back. A document saved so reopens as a Geometry page
/// with the window, as TI's does (run 11).
pub fn editor_geometry_analytic_window(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let shown = || figure(&t.doc.borrow()).is_ok_and(|g| g.analytic);
	let ends = |v: &GeometryView| v.mark_texts().iter().any(|m| m == "6.67");
	check(!ends(&v), || format!("{:?}", v.mark_texts()))?;
	w.activate_with("geometry-menu", "analytic-window");
	c.wait("window shown", shown)?;
	let xml = t.doc.borrow().pane(PAGE).map_err(|e| e.to_string())?.element().to_xml();
	check(
		xml.contains("<gg:mode>0</gg:mode>") && xml.contains("<gg:ToolGrapher><gg:vis>1</gg:vis>"),
		|| "TI's stored form".into(),
	)?;
	let v = t.geometry_view().ok_or("no Geometry view after the command")?;
	c.wait("end values", || ends(&v))?;
	c.h.pump(100);
	c.h.shot("geometry-analytic.png")?;
	// Hide/Show on the end value 6.67 leaves the window's objects alone.
	v.menu("hide-show");
	v.click_page(41.3, 50.3);
	c.h.pump(300);
	v.menu("pointer");
	let now = t.doc.borrow().pane(PAGE).map_err(|e| e.to_string())?.element().to_xml();
	check(now == xml, || "the window's label took a click".into())?;
	w.activate("undo");
	c.wait("hidden by undo", || !shown())?;
	c.wait("no end values", || !t.geometry_view().is_some_and(|v| ends(&v)))?;
	w.activate("redo");
	c.wait("shown by redo", shown)?;
	let path = c.docs.join("geometry-analytic.tns");
	std::fs::write(&path, t.doc.borrow().save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let open = w.document_titles().len();
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("a Geometry page with the window", || {
		t.geometry_view().is_some_and(|v| ends(&v))
	})?;
	Ok(())
}

/// Functions of a Geometry page are drawn inside its analytic window as TI draws them, and
/// follow what they read; Hide Analytic Window hides them, and Undo brings them back.
pub fn editor_geometry_analytic_functions(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	w.activate_with("geometry-menu", "analytic-window");
	c.wait("window shown", || figure(&t.doc.borrow()).is_ok_and(|g| g.analytic))?;
	for (name, body) in [("f1", "x^2"), ("f2", "-x+1")] {
		let expr = nspire_math::parse(body).map_err(|e| e.to_string())?;
		let name = name.into();
		check(
			t.apply(Edit::Graphs {
				pane: PAGE,
				edit: GraphsEdit::SetFunction { name, expr },
			}),
			|| "the function was refused".into(),
		)?;
	}
	let drawn = || t.geometry_view().map(|v| v.curve_names()).unwrap_or_default();
	c.wait("both drawn", || drawn() == ["f1", "f2"])?;
	c.h.pump(100);
	c.h.shot("geometry-analytic-functions.png")?;
	// A changed function that another one reads is drawn again with it.
	let redefine = |name: &str, body: &str| -> Result<(), String> {
		let edit = GraphsEdit::SetFunction {
			name: name.into(),
			expr: nspire_math::parse(body).map_err(|e| e.to_string())?,
		};
		check(t.apply(Edit::Graphs { pane: PAGE, edit }), || {
			format!("{name} was refused")
		})
	};
	redefine("f2", "f1(x)+1")?;
	let f2 = || t.geometry_view().and_then(|v| v.curve_value("f2", 2.0));
	c.wait("f2 reads f1", || f2() == Some(5.0))?;
	redefine("f1", "x^2+x")?;
	c.wait("f2 follows f1", || f2() == Some(7.0))?;
	w.activate("undo");
	w.activate("undo");
	c.wait("f2 as it was", || f2() == Some(-1.0))?;
	w.activate_with("geometry-menu", "analytic-window");
	c.wait("hidden with the window", || drawn().is_empty())?;
	w.activate("undo");
	c.wait("back by undo", || drawn() == ["f1", "f2"])?;
	Ok(())
}

/// Show Analytic Window puts TI's entry line `f1(x)=` over the page with the caret in it. Enter defines f1, draws it
/// in the window and hides the line, as on a Graphs page; Ctrl+G shows it again for f2. View ▸ Hide Entry Line hides
/// it, the menu then reads Show Entry Line, and a save stores the hidden line with the window still shown.
pub fn editor_geometry_entry_line(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let shown = || t.geometry_view().is_some_and(|v| v.entry_shown());
	check(!shown(), || "an entry line without the window".into())?;
	w.activate_with("geometry-menu", "analytic-window");
	c.wait("the entry line", shown)?;
	c.h.pump(100);
	c.h.shot("geometry-entry-line.png")?;
	let drawn = || t.geometry_view().map(|v| v.curve_names()).unwrap_or_default();
	focus_main(c)?;
	c.h.xdotool(&["type", "x*x"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1 drawn", || drawn() == ["f1"])?;
	c.wait("the line hidden", || !shown())?;
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+g"])?;
	c.wait("the line again", shown)?;
	c.h.xdotool(&["type", "1-x"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f2 drawn", || drawn() == ["f1", "f2"])?;
	w.activate_with("geometry-menu", "function");
	c.wait("Function shows the line", shown)?;
	let items = || {
		t.tools_menu()
			.map(|m| menu_labels(m.upcast_ref()).1)
			.unwrap_or_default()
	};
	check(items().iter().any(|l| l == "Hide Entry Line"), || {
		format!("{:?}", items())
	})?;
	w.activate_with("geometry-menu", "entry-line");
	c.wait("hidden by the menu", || !shown())?;
	check(items().iter().any(|l| l == "Show Entry Line"), || {
		format!("{:?}", items())
	})?;
	let saved = t.bytes()?;
	let saved = Document::open(&saved).map_err(|e| e.to_string())?;
	let xml = saved.pane(PAGE).map_err(|e| e.to_string())?.element().to_xml();
	check(
		xml.contains("<gg:mode>0</gg:mode>") && xml.contains("<gg:ToolGrapher><gg:vis>0</gg:vis>"),
		|| "the hidden line was not stored".into(),
	)?;
	check(figure(&saved).is_ok_and(|g| g.analytic), || {
		"the window was lost".into()
	})
}

/// The labels of `menu`'s top level, then of every item below it.
fn menu_labels(menu: &gtk::gio::MenuModel) -> (Vec<String>, Vec<String>) {
	fn walk(m: &gtk::gio::MenuModel, top: bool, out: &mut (Vec<String>, Vec<String>)) {
		for i in 0..m.n_items() {
			if let Some(l) = m
				.item_attribute_value(i, "label", Some(gtk::glib::VariantTy::STRING))
				.and_then(|v| v.get::<String>())
			{
				if top { &mut out.0 } else { &mut out.1 }.push(l);
			}
			if let Some(s) = m.item_link(i, "section") {
				walk(&s, top, out);
			}
			if let Some(s) = m.item_link(i, "submenu") {
				walk(&s, false, out);
			}
		}
	}
	let mut out = (Vec::new(), Vec::new());
	walk(menu, true, &mut out);
	out
}

/// While the analytic window shows, the page's menu is TI's Graphs menu with its 8:Geometry, the item reads Hide
/// Analytic Window and the scale bar stays (run 18). Hide Axes End Values, Hide Axes and the grid change the window
/// as on a Graphs page, one undo step each, and a save keeps them. Hide Scale reads Show Scale while the bar is hidden.
pub fn editor_geometry_analytic_view(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let menu = || t.tools_menu().map(|m| menu_labels(m.upcast_ref())).unwrap_or_default();
	let has = |all: &[String], l: &str| all.iter().any(|m| m == l);
	let (top, items) = menu();
	check(
		top.len() == 9 && has(&items, "Show Analytic Window") && has(&items, "Hide Scale"),
		|| format!("{top:?} {items:?}"),
	)?;
	w.activate_with("geometry-menu", "scale");
	c.wait("Show Scale", || has(&menu().1, "Show Scale"))?;
	w.activate("undo");
	c.wait("Hide Scale", || has(&menu().1, "Hide Scale"))?;
	w.activate_with("geometry-menu", "analytic-window");
	c.wait("window shown", || figure(&t.doc.borrow()).is_ok_and(|g| g.analytic))?;
	let (top, items) = menu();
	let graphs = [
		"Actions",
		"View",
		"Graph Entry/Edit",
		"Window / Zoom",
		"Trace",
		"Analyze Graph",
		"Table",
		"Geometry",
		"Settings...",
	];
	check(
		top == graphs
			&& has(&items, "Hide Analytic Window")
			&& !has(&items, "Show Analytic Window")
			&& has(&items, "Ellipse")
			&& has(&items, "Geometry Trace"),
		|| format!("{top:?} {items:?}"),
	)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	check(v.scale_shown(), || "the scale is gone".into())?;
	let units = crate::texts(t.root.upcast_ref());
	check(!has(&units, "DEG"), || format!("the header has a unit: {units:?}"))?;
	let marks = || t.geometry_view().map(|v| v.mark_texts()).unwrap_or_default();
	c.wait("end values", || has(&marks(), "6.67") && has(&marks(), "2"))?;
	let view = || match t.doc.borrow().pane(PAGE).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Graphs(g)) => Some((g.axes, g.end_values, g.grid)),
		_ => None,
	};
	w.activate_with("geometry-menu", "hide-end-values");
	c.wait("no end values", || !has(&marks(), "6.67") && has(&marks(), "2"))?;
	w.activate_with("geometry-menu", "hide-axes");
	c.wait("no axes", || !has(&marks(), "2") && !has(&marks(), "y"))?;
	w.activate_with("geometry-menu", "grid-lines");
	c.wait("lined grid", || view() == Some((false, false, 2)))?;
	c.h.pump(100);
	c.h.shot("geometry-analytic-view.png")?;
	w.activate("undo");
	w.activate("undo");
	c.wait("axes back", || view() == Some((true, false, 0)) && has(&marks(), "2"))?;
	w.activate("undo");
	c.wait("end values back", || has(&marks(), "6.67"))?;
	w.activate_with("geometry-menu", "grid-dots");
	c.wait("dot grid", || view() == Some((true, true, 1)))?;
	c.h.pump(100);
	c.h.shot("geometry-analytic-grid.png")?;
	let path = c.docs.join("geometry-analytic-view.tns");
	std::fs::write(&path, t.doc.borrow().save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let saved = Document::open(&std::fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let kept = match saved.pane(PAGE).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Graphs(g)) => Some((g.mode, g.grid)),
		_ => None,
	};
	check(kept == Some((Some("0".into()), 1)), || format!("{kept:?}"))?;
	w.activate_with("geometry-menu", "analytic-window");
	c.wait("window hidden", || figure(&t.doc.borrow()).is_ok_and(|g| !g.analytic))?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	check(v.scale_shown() && has(&menu().1, "Show Analytic Window"), || {
		"the scale or the item did not come back".into()
	})
}
