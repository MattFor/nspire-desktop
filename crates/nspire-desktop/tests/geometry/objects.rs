//! Actions on the objects of a Geometry page, with the mouse: Redefine and Set Conditions.

use super::*;
use nspire_doc::PageId;
use nspire_doc::apps::{Construct, GeometryEdit, Measurement, NewApp};
use nspire_doc::sym::{VarKind, Variable};

/// Redefine takes a point, then the segment it goes onto. Set Conditions hides the segment while its condition does
/// not hold; Hide/Show on it offers to change the condition, and an empty one shows it again.
pub fn editor_geometry_redefine(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let pick = |command: &str| w.activate_with("geometry-menu", command);
	let one = |ctor: &str| {
		let objects = figure(&t.doc.borrow()).map(|g| g.objects).unwrap_or_default();
		objects.into_iter().find(|o| o.constructor == ctor)
	};
	pick("segment");
	click(c, &v, 40.0, 50.0)?;
	click(c, &v, 46.0, 50.0)?;
	pick("point");
	click(c, &v, 43.0, 55.0)?;
	c.wait("the objects", || {
		one("seg_pp").is_some() && figure(&t.doc.borrow()).is_ok_and(|g| free_points(&g) == 3)
	})?;
	pick("redefine");
	click(c, &v, 43.0, 55.0)?;
	click(c, &v, 44.0, 50.0)?;
	c.wait("the point on the segment", || {
		one("pton_l").is_some_and(|p| {
			p.at.is_some_and(|[x, y]| (x - 44.0).abs() < 0.1 && (y - 50.0).abs() < 0.1)
				&& one("seg_pp").is_some_and(|s| p.parents == [s.id])
		})
	})?;

	let conditions = |when: &str| -> Result<(), String> {
		let (dlg, body) = c.h.dialog("Conditional Attributes", 10)?;
		check(body.contains("Show When:") && body.contains("Fill Color:"), || {
			body.clone()
		})?;
		crate::find_named(dlg.upcast_ref(), "show-when")
			.and_then(|w| w.downcast::<gtk::Entry>().ok())
			.ok_or("no show-when")?
			.set_text(when);
		c.h.pump(100);
		c.h.shot("geometry-conditions.png")?;
		crate::common::find_button(dlg.upcast_ref(), "OK")
			.ok_or("OK")?
			.emit_clicked();
		Ok(())
	};
	pick("set-conditions");
	click(c, &v, 41.5, 50.0)?;
	conditions("n>1")?;
	c.wait("the segment hidden", || one("seg_pp").is_some_and(|s| !s.shown))?;
	pick("hide-show");
	click(c, &v, 41.5, 50.0)?;
	let (dlg, _) = c.h.dialog("Object Has Conditions", 10)?;
	crate::common::find_button(dlg.upcast_ref(), "Modify Conditions")
		.ok_or("Modify Conditions")?
		.emit_clicked();
	conditions("")?;
	c.wait("the segment again", || one("seg_pp").is_some_and(|s| s.shown))?;

	// A box around the segment and its points takes them, not the point beside it; they move and go together.
	pick("point");
	click(c, &v, 60.0, 50.0)?;
	pick("select-region");
	click(c, &v, 38.0, 53.0)?;
	click(c, &v, 48.0, 47.0)?;
	c.h.shot("geometry-region.png")?;
	v.drag_page((40.0, 50.0), (41.0, 52.0));
	let segment = one("seg_pp").ok_or("the segment")?;
	let ends: Vec<[f64; 2]> = figure(&t.doc.borrow())?
		.objects
		.iter()
		.filter(|o| segment.parents.contains(&o.id))
		.filter_map(|o| o.at)
		.collect();
	check(
		ends.len() == 2 && ends.iter().all(|[_, y]| (y - 52.0).abs() < 0.1),
		|| format!("{ends:?}"),
	)?;
	v.area.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("the box's objects gone", || {
		one("seg_pp").is_none() && figure(&t.doc.borrow()).is_ok_and(|g| free_points(&g) == 1)
	})?;
	pick("pointer");
	Ok(())
}

fn free_points(g: &Geometry) -> usize {
	g.objects.iter().filter(|o| o.constructor == "point_").count()
}

/// MathDraw: strokes become a circle, a line and one square to it; clicks make named points, their midpoint, and a
/// scribble takes all away.
pub fn editor_geometry_mathdraw(c: &Ctx) -> Result<(), String> {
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
		|ctor: &str| figure(&t.doc.borrow()).map_or(0, |g| g.objects.iter().filter(|o| o.constructor == ctor).count());
	w.activate_with("geometry-menu", "mathdraw");

	// With the mouse, a little out of round.
	let (x, y) = screen(c, &v, 50.0, 50.0)?;
	let ring = |i: i32| {
		let a = f64::from(i) * std::f64::consts::TAU / 16.0;
		(
			(f64::from(x) + 62.0 * a.cos()).round(),
			(f64::from(y) + 58.0 * a.sin()).round(),
		)
	};
	// The page must see each step: GTK joins moves that come while it waits.
	for i in 0..=16 {
		let (px, py) = ring(i);
		c.h.xdotool(&["mousemove", &px.to_string(), &py.to_string()])?;
		if i == 0 {
			c.h.xdotool(&["mousedown", "1"])?;
		}
		c.h.pump(30);
	}
	c.h.xdotool(&["mouseup", "1"])?;
	c.wait("a circle", || count("circle_p") == 1)?;
	c.h.shot("geometry-mathdraw.png")?;

	// The circle and its centre are one step.
	let objects = || figure(&t.doc.borrow()).map_or(0, |g| g.objects.len());
	let drawn = objects();
	t.undo();
	check(objects() + 2 == drawn, || {
		format!("{} of {drawn} after Undo", objects())
	})?;
	t.redo();
	check(objects() == drawn, || format!("{} of {drawn} after Redo", objects()))?;

	v.draw_page(&[(38.5, 41.0), (45.0, 41.2), (62.0, 41.6)]);
	v.draw_page(&[(66.0, 41.0), (66.3, 48.0), (66.4, 59.0)]);
	check(count("line_p") == 2, || format!("{} lines", count("line_p")))?;
	let directions: Vec<Pt> = {
		let g = figure(&t.doc.borrow())?;
		let (f, _) = g.figure();
		f.shapes()
			.iter()
			.filter_map(|s| match s.as_ref()? {
				nspire_geo::Shape::Line(a, b) => (*b - *a).unit(),
				_ => None,
			})
			.collect()
	};
	check(directions[0].dot(directions[1]).abs() < 1e-9, || {
		format!("the second line is not square to the first: {directions:?}")
	})?;

	v.click_page(41.0, 57.0);
	v.click_page(45.0, 57.0);
	c.wait("names", || {
		let names = v.mark_texts();
		["A", "B"].iter().all(|n| names.iter().any(|m| m == n))
	})?;
	for x in [41.0, 45.0, 41.0] {
		v.click_page(x, 57.0);
	}
	let middle = figure(&t.doc.borrow())?
		.objects
		.into_iter()
		.find(|o| o.constructor == "midpt_pp")
		.ok_or("no midpoint")?;
	check(middle.at.is_some_and(|[x, _]| (x - 43.0).abs() < 1e-6), || {
		format!("{middle:?}")
	})?;

	v.draw_page(&[(38.0, 59.0), (68.0, 55.0), (38.0, 51.0), (68.0, 46.0), (38.0, 40.0)]);
	let left = figure(&t.doc.borrow())?;
	let points = left.objects.iter().filter(|o| o.class == "point" && o.shown).count();
	check(points == 0 && count("circle_p") == 0, || {
		format!("{points} points are left")
	})?;
	w.activate_with("geometry-menu", "pointer");
	Ok(())
}

/// On a page with graphs a drawn bow is a function under a name that the problem does not use; scales that differ keep
/// MathDraw off, in TI's words.
pub fn editor_graphs_mathdraw(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "2"])?;
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	// The problem's `f1`, stored outside this page.
	let variable = Variable {
		params: Some("x".into()),
		..Variable::new("f1", VarKind::Function, "x^2")
	};
	check(t.apply(Edit::SetVariable { problem: 0, variable }), || "f1".into())?;
	let g = t.graphs_view().ok_or("no Graphs view")?;
	// The page's scale is known only when it has its size.
	let wide = |v: &GeometryView| v.px_of(Pt::new(40.0, 50.0)).0 - v.px_of(Pt::new(35.0, 50.0)).0 > 20.0;
	c.wait("the page's size", || g.figure().is_some_and(|v| wide(&v)))?;
	w.activate_with("graphs-menu", "mathdraw");
	let drawing = || g.figure().is_some_and(|v| v.tool() == Tool::MathDraw);
	check(drawing(), || "MathDraw is off in the standard window".into())?;
	let page = figure(&t.doc.borrow())?;
	let bow: Vec<(f64, f64)> = (0..=20)
		.map(|i| f64::from(i) * 0.3 - 1.0)
		.map(|x| page.to_page([x, 0.52 * (x - 2.0) * (x - 2.0) - 3.0]))
		.map(|[x, y]| (x, y))
		.collect();
	g.figure().ok_or("no figure")?.draw_page(&bow);
	c.wait("the function", || g.values_at(2.0).iter().any(|(_, _, y)| y.is_some()))?;
	let at = g.values_at(2.0);
	check(
		matches!(&at[..], [(name, _, Some(y))] if name == "f2" && (y + 3.0).abs() < 0.3),
		|| format!("{at:?}"),
	)?;
	c.h.shot("graphs-mathdraw.png")?;
	// The hint hides the whole end value of the y axis under it, not its lower half.
	let hint = crate::common::find_class(t.root.upcast_ref(), "tool-hint")
		.and_then(|h| h.compute_bounds(&g.area))
		.ok_or("no hint")?;
	check(hint.y() <= 0.0, || format!("the hint starts at {}", hint.y()))?;

	w.activate_with("graphs-menu", "zoom-fit");
	w.activate_with("graphs-menu", "mathdraw");
	let (dlg, text) = c.h.dialog("Information", 10)?;
	check(text.contains("the x and y scales are not identical"), || text.clone())?;
	crate::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	// What the message advises helps.
	w.activate_with("graphs-menu", "pointer");
	c.wait("the pointer", || !drawing())?;
	w.activate_with("graphs-menu", "zoom-square");
	w.activate_with("graphs-menu", "mathdraw");
	c.wait("MathDraw after Zoom Square", drawing)
}

/// Set Conditions on a graph: it shows while the condition holds and takes the colour of its number. Its menu asks for
/// them too, and Hide/Show offers to change them.
pub fn editor_graphs_conditions(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "2"])?;
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	let g = || t.graphs_view().ok_or("no Graphs view");
	{
		let entry = &g()?.entry;
		entry.set_text("x/2");
		entry.set_position(-1);
		entry.grab_focus();
	}
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1", || {
		g().is_ok_and(|g| !g.entry_shown() && !g.values_at(0.0).is_empty())
	})?;
	let set = |value: &str| {
		let variable = Variable::new("a", VarKind::Number, value);
		check(t.apply(Edit::SetVariable { problem: 0, variable }), || "a".into())
	};
	set("1")?;
	let shows = || g().is_ok_and(|g| g.values_at(0.0).iter().any(|(_, visible, _)| *visible));
	// A click finds a graph once it is worked out.
	let on_graph = || {
		c.wait("the graph", || {
			g().is_ok_and(|g| g.values_at(4.0).iter().any(|(.., y)| *y == Some(2.0)))
		})?;
		let [x, y] = figure(&t.doc.borrow())?.to_page([4.0, 2.0]);
		click(c, &g()?.figure().ok_or("no figure")?, x, y)
	};
	let fill = |fields: &[(&str, &str)]| -> Result<(), String> {
		let (dlg, _) = c.h.dialog("Conditional Attributes", 10)?;
		for (name, text) in fields {
			crate::find_named(dlg.upcast_ref(), name)
				.and_then(|w| w.downcast::<gtk::Entry>().ok())
				.ok_or_else(|| format!("no {name}"))?
				.set_text(text);
		}
		crate::common::find_button(dlg.upcast_ref(), "OK")
			.ok_or("OK")?
			.emit_clicked();
		Ok(())
	};
	w.activate_with("graphs-menu", "set-conditions");
	on_graph()?;
	fill(&[("show-when", "a>1"), ("line-color", "a+5")])?;
	c.wait("the graph hidden", || !shows())?;
	set("2")?;
	c.wait("the graph in red", || {
		shows() && g().is_ok_and(|g| g.drawn_colours() == [Some(0xFF_0000)])
	})?;
	c.h.shot("graphs-conditions.png")?;

	w.activate_with("graphs-menu", "hide-show");
	on_graph()?;
	let (dlg, _) = c.h.dialog("Object Has Conditions", 10)?;
	crate::common::find_button(dlg.upcast_ref(), "Modify Conditions")
		.ok_or("Modify Conditions")?
		.emit_clicked();
	fill(&[("show-when", "a>2"), ("line-color", "")])?;
	c.wait("the graph hidden again", || !shows())?;
	c.h.shot("graphs-conditions-hidden.png")?;
	w.activate("undo");
	c.wait("the first condition", shows)
}

/// Point by Coordinates types x and y; the point stays there under the pointer and follows a variable typed for it
/// after a double click on its coordinates. `(` types the corners of a segment and the point a circle goes through.
pub fn editor_graphs_coordinates(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "2"])?;
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	let g = t.graphs_view().ok_or("no Graphs view")?;
	let v = g.figure().ok_or("no figure")?;
	let wide = || v.px_of(Pt::new(40.0, 50.0)).0 - v.px_of(Pt::new(35.0, 50.0)).0 > 20.0;
	c.wait("the page's size", wide)?;
	let objects = || figure(&t.doc.borrow()).map(|p| p.objects).unwrap_or_default();
	let count = |ctor: &str| objects().iter().filter(|o| o.constructor == ctor).count();
	let place = |i: usize| {
		let points = objects().into_iter().filter(|o| o.constructor == "pton_axes");
		points.skip(i).find_map(|o| Some((o.param("x")?, o.param("y")?)))
	};
	let keys = |text: &str| c.h.xdotool(&["type", "--delay", "30", "--", text]);
	let page = |x: f64, y: f64| -> Result<(f64, f64), String> {
		let [px, py] = figure(&t.doc.borrow())?.to_page([x, y]);
		Ok((px, py))
	};

	w.activate_with("graphs-menu", "point-by-coordinates");
	focus_main(c)?;
	keys("3")?;
	c.h.xdotool(&["key", "Return"])?;
	keys("4")?;
	c.wait("both typed", || v.mark_texts().iter().any(|m| m == "(3, 4|)"))?;
	c.h.shot("graphs-coordinates-typed.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the point", || place(0) == Some((3.0, 4.0)))?;
	check(v.tool() == Tool::Pointer, || format!("{:?}", v.tool()))?;
	v.drag_page(page(3.0, 4.0)?, page(-3.0, 1.0)?);
	check(place(0) == Some((3.0, 4.0)), || format!("{:?}", place(0)))?;

	// Coordinates of a variable that is not there are refused; the prompt stays for a correction.
	let (px, py) = page(3.0, 4.0)?;
	let (px, py) = v.px_of(Pt::new(px, py));
	let text = v.page_at(px + 10.0, py + 10.0);
	let (x, y) = screen(c, &v, text.x, text.y)?;
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
	c.h.xdotool(&["click", "--repeat", "2", "--delay", "60", "1"])?;
	c.wait("typed again", || v.mark_texts().iter().any(|m| m == "(3, 4|)"))?;
	c.h.xdotool(&["key", "BackSpace"])?;
	keys("nn")?;
	c.h.xdotool(&["key", "Return"])?;
	let error = c.h.answer("Error", "OK")?;
	c.h.pump(300);
	check(v.mark_texts().iter().any(|m| m == "(3, nn|)"), || {
		format!("{error} {:?}", v.mark_texts())
	})?;
	focus_main(c)?;
	c.h.xdotool(&["key", "BackSpace", "BackSpace", "BackSpace", "BackSpace", "BackSpace"])?;
	keys("-5, 2*3")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the new place", || place(0) == Some((-5.0, 6.0)))?;

	w.activate_with("graphs-menu", "segment");
	focus_main(c)?;
	for corner in ["(-7,-4)", "(-3,-1)"] {
		keys(corner)?;
		c.h.xdotool(&["key", "Return"])?;
		c.wait("typed", || !v.mark_texts().iter().any(|m| m.contains('|')))?;
	}
	c.wait("a segment", || count("seg_pp") == 1)?;
	w.activate_with("graphs-menu", "circle");
	focus_main(c)?;
	click(c, &v, page(5.0, -3.0)?.0, page(5.0, -3.0)?.1)?;
	c.wait("the centre", || count("pton_axes") == 4)?;
	keys("(7,-3")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("a circle through a typed point", || count("circle_pp") == 1)?;
	c.h.shot("graphs-coordinates.png").map(|_| ())
}

/// The pointer names what is under it; Tab goes on to the next object there, which a click then selects. View hides
/// the names and shows them again.
pub fn editor_geometry_guides(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	c.wait("the page laid out", || v.area.width() > 0 && v.area.height() > 0)?;
	let point_to = |x: f64, y: f64| -> Result<(), String> {
		let (sx, sy) = screen(c, &v, x, y)?;
		c.h.xdotool(&["mousemove", &sx.to_string(), &sy.to_string()])
			.map(|_| ())
	};
	let shows = |text: Option<&str>| v.guide_shown().as_deref() == text;

	w.activate_with("geometry-menu", "segment");
	click(c, &v, 40.0, 50.0)?;
	click(c, &v, 50.0, 50.0)?;
	let class = |id: Option<u32>| {
		let objects = figure(&t.doc.borrow()).map(|g| g.objects).unwrap_or_default();
		objects.into_iter().find(|o| Some(o.id) == id).map(|o| o.class)
	};
	c.wait("a segment", || {
		figure(&t.doc.borrow()).is_ok_and(|g| g.objects.iter().any(|o| o.class == "segment"))
	})?;
	point_to(45.0, 50.0)?;
	c.wait("a new point on it", || shows(Some("point on")))?;
	w.activate_with("geometry-menu", "pointer");
	point_to(45.2, 50.0)?;
	c.wait("its name", || shows(Some("segment")))?;
	point_to(50.0, 50.0)?;
	c.wait("its end", || shows(Some("point  tab")))?;
	focus_main(c)?;
	v.focus();
	c.h.xdotool(&["key", "Tab"])?;
	c.wait("the next object", || shows(Some("segment  tab")))?;
	c.h.shot("geometry-guides.png")?;
	c.h.xdotool(&["click", "1"])?;
	c.wait("the segment selected", || {
		class(v.selected()).as_deref() == Some("segment")
	})?;
	point_to(45.0, 40.0)?;
	c.wait("nothing there", || shows(None))?;

	w.activate_with("geometry-menu", "selection-guides");
	point_to(45.0, 50.0)?;
	c.h.pump(200);
	check(shows(None), || format!("{:?}", v.guide_shown()))?;
	let menu = t.tools_menu().ok_or("no menu")?;
	let labels = menu_labels(menu.upcast_ref());
	let show = |l: &String| l == "Show Object Selection Guides";
	check(labels.0.iter().chain(&labels.1).any(show), || format!("{labels:?}"))?;
	w.activate_with("geometry-menu", "selection-guides");
	point_to(45.2, 50.0)?;
	c.wait("shown again", || shows(Some("segment")))?;

	// In a drag the name is not left behind, and the edge of the page does not cut the length's text.
	w.activate_with("geometry-menu", "length");
	click(c, &v, 45.2, 50.0)?;
	click(c, &v, 60.0, 52.0)?;
	let length = || v.mark_texts().into_iter().find(|t| t.ends_with(" cm"));
	c.wait("the length", || length().is_some_and(|t| t.starts_with("10")))?;
	w.activate_with("geometry-menu", "pointer");
	point_to(50.0, 50.0)?;
	c.wait("the end again", || shows(Some("point  tab")))?;
	c.h.xdotool(&["mousedown", "1"])?;
	for x in [51.0, 54.0, 58.0] {
		point_to(x, 50.0)?;
	}
	c.wait("the end dragged", || length().is_some_and(|t| t.starts_with("18")))
		.map_err(|e| format!("{e}: {:?}", length()))?;
	check(shows(None), || format!("{:?}", v.guide_shown()))?;
	c.h.pump(100);
	c.h.shot("geometry-guides-drag.png")?;
	let text = find_label(v.root.upcast_ref(), &length().ok_or("no length")?).ok_or("no text")?;
	let right = text.compute_bounds(&v.area).map_or(f32::MAX, |b| b.x() + b.width());
	check(right <= v.area.width() as f32, || {
		format!("{right} of {}", v.area.width())
	})?;
	c.h.xdotool(&["mouseup", "1"])?;
	c.wait("the name again", || shows(Some("point  tab")))
}

/// Tools on conics, with real clicks: the crossings of an ellipse with a segment and with a parabola, a point on the
/// parabola that stays on it in a drag, a tangent of the ellipse, its length from the right-click menu; Pin holds an
/// object and the page.
pub fn editor_geometry_conics(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let objects = || figure(&t.doc.borrow()).map(|g| g.objects).unwrap_or_default();
	let count = |ctor: &str| objects().iter().filter(|o| o.constructor == ctor).count();
	// Ellipse: centre (43, 50), half axes 5 and 4. Parabola: y = 47 + (x − 43)²/4.
	let tools: [(&str, &[(f64, f64)]); 3] = [
		("ellipse", &[(40.0, 50.0), (46.0, 50.0), (43.0, 54.0)]),
		("parabola", &[(43.0, 48.0), (43.0, 47.0)]),
		("segment", &[(36.0, 52.4), (50.0, 52.4)]),
	];
	for (tool, clicks) in tools {
		w.activate_with("geometry-menu", tool);
		for &(x, y) in clicks {
			click(c, &v, x, y)?;
		}
	}
	c.wait("the objects", || {
		count("el_ffp") == 1 && count("pab_fv") == 1 && count("seg_pp") == 1
	})?;
	w.activate_with("geometry-menu", "intersection");
	click(c, &v, 37.0, 52.4)?;
	click(c, &v, 38.0, 50.0)?;
	c.wait("the crossings with the segment", || count("pts_lgco") == 1)?;
	click(c, &v, 38.0, 50.0)?;
	click(c, &v, 41.0, 48.0)?;
	c.wait("the crossings with the parabola", || count("pts_gcogco") == 1)?;
	// (39, 52.4) and (47, 52.4): 0.8² + 0.6² = 1. A click is a whole pixel, less than this many units.
	const PIXEL: f64 = 0.1;
	let g = figure(&t.doc.borrow())?;
	for x in [39.0, 47.0] {
		check(
			g.objects
				.iter()
				.any(|o| o.constructor == "obj_seq" && o.at.is_some_and(|a| (a[0] - x).hypot(a[1] - 52.4) < PIXEL)),
			|| {
				let found: Vec<_> = g
					.objects
					.iter()
					.filter(|o| o.constructor == "obj_seq")
					.map(|o| o.at)
					.collect();
				format!("no crossing at {x}: {found:?}")
			},
		)?;
	}
	w.activate_with("geometry-menu", "point-on");
	click(c, &v, 45.0, 48.0)?;
	click(c, &v, 45.0, 48.0)?;
	c.wait("a point on the parabola", || count("pton_gco") == 1)?;
	w.activate_with("geometry-menu", "tangent");
	click(c, &v, 40.0, 46.8)?;
	click(c, &v, 40.0, 46.8)?;
	c.wait("a tangent", || count("tgline_p") == 1)?;
	w.activate_with("geometry-menu", "pointer");
	let on = || objects().into_iter().find(|o| o.constructor == "pton_gco");
	let place = || on().and_then(|o| o.at).unwrap_or_default();
	drag(c, &v, [45.0, 48.0], [46.0, 49.5])?;
	c.wait("the point dragged", || place()[0] > 45.5)?;
	let [x, y] = place();
	check((y - 47.0 - (x - 43.0).powi(2) / 4.0).abs() < 2.0 * PIXEL, || {
		format!("({x}, {y}) is off the parabola")
	})?;
	let right = |x: f64, y: f64| -> Result<(), String> {
		let (sx, sy) = screen(c, &v, x, y)?;
		c.h.xdotool(&["mousemove", &sx.to_string(), &sy.to_string(), "click", "3"])?;
		c.h.pump(300);
		Ok(())
	};
	right(38.0, 50.0)?;
	w.activate_with("geometry-menu", "picked-length");
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the length of the ellipse", || {
		count("length_e") == 1
			&& v.mark_texts()
				.iter()
				.any(|s| s.starts_with("28.") && s.ends_with(" cm"))
	})?;
	c.h.shot("geometry-conics.png")?;

	// Pinned, the point stays, and so does the page.
	right(x, y)?;
	w.activate_with("geometry-menu", "picked-pin");
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the point pinned", || on().is_some_and(|o| o.pinned))?;
	drag(c, &v, [x, y], [x - 1.5, y - 1.5])?;
	c.h.pump(200);
	check(place() == [x, y], || format!("a pinned point moved to {:?}", place()))?;
	let view = || figure(&t.doc.borrow()).ok().and_then(|g| g.view);
	let before = view();
	w.activate_with("geometry-menu", "pin");
	drag(c, &v, [55.0, 58.0], [57.0, 58.0])?;
	c.h.pump(200);
	check(view() == before, || {
		format!("a pinned page moved: {before:?} {:?}", view())
	})?;
	w.activate_with("geometry-menu", "pin");
	drag(c, &v, [55.0, 58.0], [57.0, 58.0])?;
	c.wait("the page moved", || view() != before)
}

/// A page in half of the document page keeps its scale and shows less, as TI's does.
pub fn editor_geometry_split(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	let view = || tab(c).ok().and_then(|t| t.geometry_view());
	c.wait("Geometry", || view().is_some())?;
	let v = view().ok_or("no Geometry view")?;
	w.activate_with("geometry-menu", "segment");
	click(c, &v, 36.0, 50.0)?;
	click(c, &v, 42.0, 50.0)?;
	w.activate_with("geometry-menu", "pointer");
	let long = || -> Result<i32, String> {
		let v = view().ok_or("no Geometry view")?;
		Ok(screen(c, &v, 42.0, 50.0)?.0 - screen(c, &v, 36.0, 50.0)?.0)
	};
	let whole = long()?;
	for layout in ["layout-left-right", "layout-top-bottom"] {
		w.activate(layout);
		c.h.pump(300);
		let half = long()?;
		c.h.shot(&format!("geometry-{layout}.png"))?;
		check((half - whole).abs() <= 1, || {
			format!("{layout}: 6 cm are {half} pixels long, {whole} on a full page")
		})?;
	}
	Ok(())
}

/// The actions of the items called `label`, from the top of the menu down.
fn named(menu: &gtk::gio::MenuModel, label: &str) -> Vec<String> {
	let mut out = Vec::new();
	for i in 0..menu.n_items() {
		let text = |name: &str| menu.item_attribute_value(i, name, None).and_then(|v| v.get::<String>());
		if text("label").as_deref() == Some(label) {
			out.extend(text("action"));
		}
		for link in ["section", "submenu"] {
			out.extend(menu.item_link(i, link).iter().flat_map(|m| named(m, label)));
		}
	}
	out
}

/// Variables ▸ Link To: a length and a typed number take the value of a variable, follow it from the Calculator, and
/// the Calculator reads what a drag of the figure gives.
pub fn editor_geometry_linked_numbers(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("a Calculator page", || t.calc_view().is_some())?;
	crate::calc_type(c, "a:=2", false)?;
	crate::calc_type(c, "b:=6", false)?;
	t.insert_page();
	t.insert_app(NewApp::Geometry);
	c.wait("a Geometry page", || t.geometry_view().is_some())?;
	let pane = PaneId {
		problem: 0,
		page: 1,
		pane: 0,
	};
	let edit = |edit| t.apply(Edit::Geometry { pane, edit });
	for at in [[36.0, 50.0], [46.0, 50.0]] {
		check(edit(GeometryEdit::AddPoint { at }), || "no point".into())?;
	}
	let objects = || {
		let page = t.doc.borrow().pane(pane).and_then(|p| Geometry::of(&p));
		page.map(|g| g.objects).unwrap_or_default()
	};
	let ends: Vec<u32> = objects().iter().filter(|o| o.class == "point").map(|o| o.id).collect();
	let (kind, parents) = (Construct::Segment, ends.clone());
	check(edit(GeometryEdit::Add { kind, parents }), || "no segment".into())?;
	let segment = objects()
		.iter()
		.rfind(|o| o.class == "segment")
		.map(|o| o.id)
		.ok_or("no segment")?;
	let (kind, of) = (Measurement::Length, vec![segment]);
	let at = Some([39.0, 53.0]);
	check(edit(GeometryEdit::Measure { kind, of, at }), || "no length".into())?;
	let text = "3".to_owned();
	check(edit(GeometryEdit::AddText { at: [38.0, 57.0], text }), || {
		"no text".into()
	})?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let shows = |want: &[&str]| {
		c.wait("the texts", || {
			let shown = v.mark_texts();
			want.iter().all(|w| shown.iter().any(|s| s == w))
		})
		.map_err(|e| format!("{e} {want:?}: {:?}", v.mark_texts()))
	};
	shows(&["10 cm", "3"])?;
	let menu = || crate::frame::find_type(v.root.upcast_ref(), "GtkPopoverMenu");
	let link = |text: &str, name: &str| -> Result<(), String> {
		let (x, y) = v.mark_place(text).ok_or("no such text")?;
		click_px(c, &v, x + 5.0, y + 8.0)?;
		c.wait("the text selected", || {
			let id = v.selected();
			objects().iter().any(|o| Some(o.id) == id && o.class == "text")
		})?;
		w.activate("variables");
		c.wait("the Variables menu", || {
			menu().is_some_and(|m| {
				let shown = crate::texts(&m);
				["Store Var...", "Unlink", "Link To", "a", "b"]
					.iter()
					.all(|t| shown.iter().any(|s| s == t))
			})
		})?;
		c.h.xdotool(&["key", "Escape"])?;
		c.wait("the menu gone", || menu().is_none())?;
		w.activate_with("geometry-menu", &format!("picked-link:{name}"));
		Ok(())
	};
	link("10 cm", "b")?;
	link("3", "a")?;
	shows(&["b=6 cm", "a=2"])?;
	c.h.shot("geometry-linked-numbers.png")?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("the Calculator page", || t.calc_view().is_some())?;
	crate::calc_type(c, "b:=8", false)?;
	// A length cannot be negative: the entry stays to mend, and the engine has the old value.
	let view = t.calc_view().ok_or("no Calculator")?;
	let rows = crate::calc_rows(c).len();
	view.entry.set_text("b:=−1");
	view.entry.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(
		said.contains(nspire_doc::apps::IN_USE) && !said.contains("invalid edit"),
		|| said.clone(),
	)?;
	let place = |id: u32| objects().iter().find(|o| o.id == id).and_then(|o| o.at);
	check(place(ends[1]) == Some([44.0, 50.0]), || format!("{:?}", place(ends[1])))?;
	check(edit(GeometryEdit::Move(vec![(ends[1], [40.0, 50.0])])), || {
		"no move".into()
	})?;
	let doc_has = |n: &str| t.doc.borrow().problem(0).ok()?.variable(n).map(|v| v.value);
	check(doc_has("b").as_deref() == Some("4."), || format!("{:?}", doc_has("b")))?;
	check(
		crate::calc_rows(c).len() == rows && view.entry.text() == "b:=−1",
		|| "the entry went".into(),
	)?;
	view.entry.set_text("");
	let (_, sum) = crate::calc_type(c, "b+1", false)?;
	check(sum == "5.", || sum.clone())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Midpoint takes a side of a triangle. A right click on an object opens its menu, one beside it the page's; the
/// Menu key opens the menu of the object selected.
pub fn editor_geometry_context_menu(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = t.geometry_view().ok_or("no Geometry view")?;
	let objects = || figure(&t.doc.borrow()).map(|g| g.objects).unwrap_or_default();
	let count = |ctor: &str| objects().iter().filter(|o| o.constructor == ctor).count();
	w.activate_with("geometry-menu", "triangle");
	for (x, y) in [(40.0, 44.0), (54.0, 44.0), (47.0, 54.0)] {
		click(c, &v, x, y)?;
	}
	c.wait("a triangle", || count("triangle_ppp") == 1)?;
	w.activate_with("geometry-menu", "midpoint");
	c.wait("the hint", || {
		v.hint_shown().is_some_and(|h| h.starts_with("Midpoint: "))
	})?;
	click(c, &v, 45.0, 44.0)?;
	c.wait("the middle of a side", || {
		count("side_pol") == 1 && count("midpt_s") == 1
	})?;
	w.activate_with("geometry-menu", "perpendicular-bisector");
	click(c, &v, 40.0, 44.0)?;
	click(c, &v, 47.0, 54.0)?;
	c.wait("the bisector of two corners", || count("perpbis_pp") == 1)?;
	w.activate_with("geometry-menu", "point-on");
	click(c, &v, 50.5, 49.0)?;
	click(c, &v, 50.5, 49.0)?;
	c.wait("a point on the triangle", || count("pton_pol") == 1)?;
	w.activate_with("geometry-menu", "pointer");
	c.wait("no hint", || v.hint_shown().is_none())?;

	let items = || {
		crate::frame::find_type(v.root.upcast_ref(), "GtkPopoverMenu")
			.filter(gtk::Widget::is_visible)
			.map(|p| crate::texts(&p))
			.unwrap_or_default()
	};
	let right = |x: f64, y: f64| -> Result<(), String> {
		let (sx, sy) = screen(c, &v, x, y)?;
		c.h.xdotool(&["mousemove", &sx.to_string(), &sy.to_string(), "click", "3"])
			.map(|_| ())
	};
	right(39.4, 51.87)?;
	c.wait("the bisector's menu", || !items().is_empty())?;
	c.h.shot("geometry-context-menu.png")?;
	let shown = items();
	let mut at = shown.iter();
	for want in [
		"Recent",
		"Label",
		"Attributes",
		"Hide",
		"Delete",
		"Redefine",
		"Coordinates and Equations",
		"Measurement",
		"Geometry Trace",
		"Pin",
		"Color",
		"Conditions...",
		// The submenu's page comes after the menu's own.
		"Length",
		"Area",
	] {
		check(at.any(|i| i == want), || format!("no {want} in its place: {shown:?}"))?;
	}
	// Label names the line where the click was.
	c.h.xdotool(&["key", "Down", "Return"])?;
	c.wait("the menu gone", || items().is_empty())?;
	c.h.xdotool(&["key", "m"])?;
	c.wait("the name typed", || v.mark_texts().contains(&"m".to_owned()))?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the bisector named", || {
		objects()
			.iter()
			.any(|o| o.constructor == "lbl_l" && o.text.as_deref() == Some("m"))
	})?;
	c.h.shot("geometry-line-label.png")?;
	// Beside the label, which has a menu of its own.
	right(46.5, 46.9)?;
	c.wait("the bisector's menu", || !items().is_empty())?;
	c.h.xdotool(&["key", "Down", "Down", "Down", "Return"])?;
	c.wait("the bisector hidden", || {
		objects().iter().any(|o| o.constructor == "perpbis_pp" && !o.shown)
	})?;
	c.wait("the menu gone", || items().is_empty())?;
	right(62.0, 58.0)?;
	c.wait("the page's menu", || items().contains(&"Delete all".to_owned()))?;
	check(
		["Point On", "Perpendicular Bisector", "Midpoint", "Triangle"]
			.iter()
			.all(|t| items().iter().any(|i| i == t)),
		|| format!("the tools used are not in Recent: {:?}", items()),
	)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the menu gone", || items().is_empty())?;
	// Label takes the point under the pointer: its name is typed on the page.
	right(47.0, 44.0)?;
	c.wait("the midpoint's menu", || !items().is_empty())?;
	c.h.xdotool(&["key", "Down", "Return"])?;
	c.wait("the menu gone", || items().is_empty())?;
	c.h.xdotool(&["key", "Q", "Return"])?;
	c.wait("the midpoint named", || {
		objects()
			.iter()
			.any(|o| o.constructor == "midpt_s" && o.name.as_deref() == Some("Q"))
	})?;
	// A point has no length: the menu's own Length is grey, and the tool stays to choose in Recent.
	w.activate_with("geometry-menu", "length");
	w.activate_with("geometry-menu", "pointer");
	right(47.0, 44.0)?;
	c.wait("the midpoint's menu", || !items().is_empty())?;
	let menu = crate::frame::find_type(v.root.upcast_ref(), "GtkPopoverMenu")
		.and_downcast::<gtk::PopoverMenu>()
		.and_then(|p| p.menu_model())
		.ok_or("no menu")?;
	let lengths = named(&menu, "Length");
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the menu gone", || items().is_empty())?;
	check(lengths == ["win.geometry-menu", "win.unavailable"], || {
		format!("{lengths:?}")
	})?;
	// Length measures at once.
	right(43.5, 49.0)?;
	c.wait("the triangle's menu", || !items().is_empty())?;
	w.activate_with("geometry-menu", "picked-length");
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the menu gone", || items().is_empty())?;
	c.wait("the perimeter", || count("perim_pol") == 1)?;
	// A polygon takes a name too.
	right(43.5, 49.0)?;
	c.wait("the triangle's menu", || !items().is_empty())?;
	c.h.xdotool(&["key", "Down", "Return"])?;
	c.wait("the menu gone", || items().is_empty())?;
	c.h.xdotool(&["key", "d", "Return"])?;
	c.wait("the triangle named", || {
		objects()
			.iter()
			.any(|o| o.constructor == "lbl_pol" && o.text.as_deref() == Some("d"))
	})?;
	c.h.shot("geometry-polygon-label.png")?;
	// Variables ▸ Store Var gives the measurement a name; the variable has its value until Unlink.
	let number = objects().iter().find(|o| o.constructor == "perim_pol").map(|o| o.id);
	let text = || objects().into_iter().find(|o| o.parents.first().copied() == number);
	let variable = || {
		let doc = t.doc.borrow();
		doc.problem(0).ok()?.variable("edge").map(|v| v.value)
	};
	let [x, y] = text().and_then(|o| o.at).ok_or("no text")?;
	right(x + 1.0, y - 0.6)?;
	c.wait("the measurement's menu", || {
		items().contains(&"Store Var...".to_owned())
	})?;
	c.h.shot("geometry-measurement-menu.png")?;
	w.activate_with("geometry-menu", "picked-store-var");
	c.h.xdotool(&["key", "Escape"])?;
	let (d, _) = c.h.dialog("Store Var", 20)?;
	crate::find_entry(d.upcast_ref())
		.ok_or("no name field")?
		.set_text("edge");
	drop(d);
	c.h.answer("Store Var", "OK")?;
	c.wait("the variable", || variable().is_some_and(|v| v.starts_with("38.4")))?;
	c.h.shot("geometry-stored.png")?;
	check(v.mark_texts().iter().any(|t| t.starts_with("edge=38.4")), || {
		format!("{:?}", v.mark_texts())
	})?;
	w.activate_with("geometry-menu", "picked-unlink");
	// TI leaves the name in the text.
	c.wait("no link", || {
		figure(&t.doc.borrow()).is_ok_and(|g| number.is_some_and(|n| g.stored_to(n).is_none()))
	})?;
	check(v.mark_texts().iter().any(|t| t.starts_with("edge=38.4")), || {
		format!("{:?}", v.mark_texts())
	})?;
	check(variable().is_some(), || "the variable went".into())?;
	// A tool of the menu starts with the object taken.
	right(50.5, 49.0)?;
	c.wait("the point's menu", || !items().is_empty())?;
	w.activate_with("geometry-menu", "picked-redefine");
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the menu gone", || items().is_empty())?;
	w.activate_with("geometry-menu", "pointer");
	click(c, &v, 60.0, 58.0)?;
	click(c, &v, 41.4, 46.0)?;
	c.wait("the triangle selected", || v.selected().is_some())?;
	c.wait("its colours to choose", || {
		w.action_enabled("line-color") && w.action_enabled("notes-fill-color")
	})?;
	w.activate_with("line-color", "Red");
	w.activate_with("notes-fill-color", "Yellow");
	c.wait("a red triangle, filled yellow", || {
		objects()
			.iter()
			.any(|o| o.constructor == "triangle_ppp" && (o.colour, o.fill) == (Some(16_646_144), Some(16_776_704)))
	})?;
	c.h.shot("geometry-colours.png")?;
	c.h.xdotool(&["key", "Menu"])?;
	c.wait("the triangle's menu", || items().contains(&"Delete".to_owned()))?;
	c.h.xdotool(&["key", "Down", "Down", "Down", "Down", "Return"])?;
	c.wait("the triangle deleted", || {
		count("triangle_ppp") == 0 && count("side_pol") == 0
	})
}
