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

/// Length, Area and Slope take an object and a click that places the result; Angle takes three points. The texts
/// show TI's four digits and follow a drag.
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
	];
	for (tool, clicks) in steps {
		w.activate_with("geometry-menu", tool);
		for &(x, y) in *clicks {
			v.click_page(x, y);
		}
	}
	let shown = || v.mark_texts();
	let want = ["8 cm", "12.57 cm\u{b2}", "0.75", "56.31\u{b0}"];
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
	check(numbers == ["length_s", "area_c", "slope_l", "angle_ppp"], || {
		format!("{numbers:?}")
	})?;
	c.h.shot("geometry-measurement.png")?;
	// B dragged: the length and the angle change, live and in the document.
	w.activate_with("geometry-menu", "pointer");
	v.drag_page((48.0, 50.0), (48.0, 54.0));
	check(
		shown().iter().any(|s| s == "8.944 cm") && shown().iter().any(|s| s == "82.87\u{b0}"),
		|| format!("{:?}", shown()),
	)?;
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
