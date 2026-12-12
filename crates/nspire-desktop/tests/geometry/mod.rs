//! GUI cases for Geometry pages.

use gtk::prelude::*;
use nspire_desktop::ui::geometry::{GeometryView, Tool};
use nspire_doc::apps::Geometry;
use nspire_doc::{Document, PaneId};
use nspire_geo::{Pt, Shape};

use super::{Ctx, Test, check, focus_main, keep_sample, tab};

pub(super) const TESTS: &[(&str, Test)] = &[
	("editor_geometry", editor_geometry),
	("editor_geometry_mouse", editor_geometry_mouse),
	("editor_geometry_constructions", editor_geometry_constructions),
	("editor_geometry_measurement", editor_geometry_measurement),
	("editor_geometry_shapes", editor_geometry_shapes),
	("editor_geometry_transformations", editor_geometry_transformations),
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
		// A click off a line or segment takes nothing: the perpendicular waits for its line.
		("perpendicular", &[(30.0, 40.0), (41.5, 50.0), (45.0, 44.0)]),
		("parallel", &[(45.0, 47.0), (40.0, 50.0)]),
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
		("slope", &[(36.0, 47.0), (35.0, 46.0)]),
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
	// Delete all leaves the hidden analytic window; Hide Scale hides the bar.
	w.activate_with("geometry-menu", "delete-all");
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
	let (px, py) = v.px_of(Pt::new(x, y));
	let pt = v
		.area
		.compute_point(&c.w.win, &gtk::graphene::Point::new(px as f32, py as f32))
		.ok_or("page position")?;
	Ok((pt.x().round() as i32, pt.y().round() as i32))
}

/// One real click on the page at page point `(x, y)`.
fn click(c: &Ctx, v: &GeometryView, x: f64, y: f64) -> Result<(), String> {
	let (sx, sy) = screen(c, v, x, y)?;
	c.h.xdotool(&["mousemove", &sx.to_string(), &sy.to_string(), "click", "1"])?;
	c.h.pump(100);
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
	let (x0, y0) = screen(c, &v, 40.0, 50.0)?;
	let (x1, y1) = screen(c, &v, 42.0, 51.0)?;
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
	c.wait("A dragged", || {
		a_at().is_some_and(|[x, y]| Pt::new(x, y).dist(Pt::new(42.0, 51.0)) < 0.1)
	})?;
	let at = a_at().ok_or("A")?;
	let (fig, _) = figure(&t.doc.borrow())?.figure();
	let through = fig.shapes().into_iter().flatten().find_map(|s| match s {
		Shape::Line(p, q) => Some((p, q)),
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
