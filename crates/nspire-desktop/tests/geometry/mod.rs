//! GUI cases for Geometry pages.

use nspire_doc::apps::Geometry;
use nspire_doc::{Document, PaneId};
use nspire_geo::Pt;

use super::{Ctx, check, focus_main, keep_sample, tab};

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
