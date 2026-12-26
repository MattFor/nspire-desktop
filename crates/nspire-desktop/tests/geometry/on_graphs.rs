//! The Geometry submenu on a Graphs page, with the mouse.

use nspire_desktop::ui::geometry::Tool;
use nspire_doc::apps::{FigObject, Graphs, Window};
use nspire_doc::sym::{VarKind, Variable};

use super::*;

/// Points in graph coordinates, on a graph and on an axis, a line with its crossings, a tangent and a length, all
/// on a page with a function. The pointer drags a point without panning the page, and pans it beside the figure;
/// Graph Trace, the entry line and Hide/Show work with the figure there.
pub fn editor_graphs_geometry(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "2"])?;
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	let g = t.graphs_view().ok_or("no Graphs view")?;
	// Undo builds the page again, and its figure with it.
	let v = || {
		tab(c)?
			.graphs_view()
			.and_then(|g| g.figure())
			.ok_or_else(|| "no figure over the graphs".to_owned())
	};
	g.entry.set_text("x^2/4-3");
	g.entry.set_position(-1);
	g.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1", || !g.entry_shown() && !g.values_at(0.0).is_empty())?;

	let objects = || figure(&t.doc.borrow()).map(|p| p.objects).unwrap_or_default();
	let count = |ctor: &str| objects().iter().filter(|o| o.constructor == ctor).count();
	let last = |ctor: &str| -> Result<FigObject, String> {
		let found = objects().into_iter().rfind(|o| o.constructor == ctor);
		found.ok_or_else(|| format!("no {ctor}"))
	};
	let window = || match t.doc.borrow().pane(PAGE).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Graphs(Graphs { window, .. })) => window.unwrap_or(Window::STANDARD),
		_ => Window::STANDARD,
	};
	// The page position of graph coordinates.
	let page = |x: f64, y: f64| -> Result<(f64, f64), String> {
		let [px, py] = figure(&t.doc.borrow())?.to_page([x, y]);
		Ok((px, py))
	};
	let click_at = |x: f64, y: f64| -> Result<(), String> {
		let (px, py) = page(x, y)?;
		click(c, &v()?, px, py)
	};
	let pick = |command: &str| w.activate_with("graphs-menu", command);

	pick("point");
	click_at(-6.0, 4.0)?;
	c.wait("a free point", || count("pton_axes") == 1)?;
	let p = last("pton_axes")?;
	check(
		p.param("x").is_some_and(|x| (x + 6.0).abs() < 0.05) && p.param("y").is_some_and(|y| (y - 4.0).abs() < 0.05),
		|| format!("{p:?}"),
	)?;
	focus_main(c)?;
	c.h.xdotool(&["type", "P"])?;
	c.wait("its name", || {
		v().is_ok_and(|v| v.mark_texts().iter().any(|m| m == "P"))
	})?;
	// The Point tool on the graph and on an axis puts the point on them.
	click_at(2.0, -2.0)?;
	c.wait("a point on the graph", || count("pton_g") == 1)?;
	click_at(7.0, 0.0)?;
	c.wait("a point on the axis", || count("pton_a") == 1)?;
	let shown = v()?.mark_texts();
	check(shown.iter().filter(|m| m.starts_with('(')).count() == 1, || {
		format!("{shown:?}")
	})?;

	pick("line");
	click_at(-6.0, 4.0)?;
	click_at(6.0, 0.0)?;
	c.wait("a line", || count("line_p") == 1)?;
	pick("intersection");
	click_at(-3.0, 3.0)?;
	click_at(-2.0, -2.0)?;
	c.wait("the crossings", || count("obj_seq") == 16)?;
	let seen: Vec<f64> = {
		let p = figure(&t.doc.borrow())?;
		let (fig, ti) = p.figure();
		let of = |id: u32| p.objects.iter().any(|o| o.id == id && o.constructor == "obj_seq");
		let shapes = fig.shapes();
		let points = shapes.iter().zip(ti).filter(|(_, id)| of(*id));
		points
			.filter_map(|(s, _)| match s {
				Some(Shape::Point(q)) => Some(p.to_graph([q.x, q.y])[0]),
				_ => None,
			})
			.collect()
	};
	check(seen.len() == 2, || format!("{seen:?}"))?;
	pick("tangent");
	click_at(4.0, 1.0)?;
	click_at(4.0, 1.0)?;
	c.wait("a tangent", || count("tgline_p") == 1)?;
	let equation = |m: &String| m.starts_with("y=2") && m.contains('x');
	c.wait("its equation", || {
		v().is_ok_and(|v| v.mark_texts().iter().any(equation))
	})?;
	pick("length");
	click_at(-6.0, 4.0)?;
	click_at(7.0, 0.0)?;
	click_at(-9.0, -4.0)?;
	c.wait("a length in graph units", || {
		v().is_ok_and(|v| v.mark_texts().iter().any(|m| m.ends_with(" u")))
	})?;
	c.h.shot("graphs-geometry.png")?;

	// Escape ends the tool. A drag of P moves it and leaves the window alone.
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("pointer", || v().is_ok_and(|v| v.tool() == Tool::Pointer))?;
	let drag = |from: (f64, f64), to: (f64, f64)| -> Result<(), String> {
		let (a, b) = (page(from.0, from.1)?, page(to.0, to.1)?);
		let ((x0, y0), (x1, y1)) = (screen(c, &v()?, a.0, a.1)?, screen(c, &v()?, b.0, b.1)?);
		c.h.xdotool(&["mousemove", &x0.to_string(), &y0.to_string()])?;
		c.h.pump(150);
		c.h.xdotool(&["mousedown", "1"])?;
		c.h.pump(100);
		for i in 1..=8 {
			let (x, y) = (x0 + (x1 - x0) * i / 8, y0 + (y1 - y0) * i / 8);
			c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
			c.h.pump(30);
		}
		c.h.xdotool(&["mouseup", "1"])?;
		c.h.pump(150);
		Ok(())
	};
	let before = window();
	let x_of = || last("pton_axes").ok().and_then(|p| p.param("x")).unwrap_or(f64::NAN);
	drag((-6.0, 4.0), (-7.0, 5.0))?;
	c.wait("P dragged", || (x_of() + 7.0).abs() < 0.1)?;
	check(window() == before, || format!("the page panned to {:?}", window()))?;
	// Beside the figure the page pans, and P keeps its coordinates.
	let x = x_of();
	drag((-8.5, -5.0), (-6.5, -5.0))?;
	c.wait("the page panned", || (window().xmin - before.xmin + 2.0).abs() < 0.2)?;
	check(x_of() == x, || format!("P went from {x} to {}", x_of()))?;
	c.h.shot("graphs-geometry-panned.png")?;
	w.activate("undo");
	c.wait("undo the pan", || window() == before)?;
	// The end of a line goes alone too.
	pick("line");
	click_at(-9.0, -2.0)?;
	click_at(-5.0, -2.0)?;
	c.wait("a second line", || count("line_p") == 2)?;
	pick("pointer");
	let end = || -> Result<(Pt, Pt), String> {
		let p = figure(&t.doc.borrow())?;
		let (line, (fig, ti)) = (last("line_p")?.id, p.figure());
		let shapes = fig.shapes();
		let part = *p.line_parts(&shapes, &ti).get(&line).ok_or("no part")?;
		match ti.iter().position(|t| *t == line).and_then(|i| shapes[i].clone()) {
			Some(Shape::Line(a, b)) => (b - a)
				.unit()
				.map(|dir| (a + dir * part[1], dir))
				.ok_or("no way".into()),
			s => Err(format!("{s:?}")),
		}
	};
	let (from, dir) = end()?;
	let to = from + dir * -4.0;
	let of_page = |p: Pt| {
		figure(&t.doc.borrow())
			.map(|g| g.to_graph([p.x, p.y]))
			.map(|[x, y]| (x, y))
	};
	drag(of_page(from)?, of_page(to)?)?;
	c.wait("a shorter line", || end().is_ok_and(|(at, _)| at.dist(to) < 0.2))
		.map_err(|e| format!("{e}: {:?} not {to:?} from {from:?}", end()))?;
	check(window() == before, || format!("the page panned to {:?}", window()))?;
	w.activate("undo");
	c.wait("the line as long as before", || {
		end().is_ok_and(|(at, _)| at.dist(from) < 1e-9)
	})?;
	// Its point is a step of its own.
	w.activate("undo");
	w.activate("undo");
	c.wait("no second line", || count("line_p") == 1 && x_of() == x)?;

	// Perpendicular takes an axis before or after the point, Parallel before it, and neither makes a point.
	let points = || objects().iter().filter(|o| o.class == "point").count();
	let had = points();
	pick("perpendicular");
	click_at(8.0, 0.0)?;
	click_at(x, 5.0)?;
	c.wait("a perpendicular to the x axis", || count("perpline_lp") == 1)?;
	click_at(x, 5.0)?;
	click_at(0.0, -5.5)?;
	c.wait("a perpendicular to the y axis", || count("perpline_lp") == 2)?;
	pick("parallel");
	click_at(0.0, -5.5)?;
	click_at(x, 5.0)?;
	c.wait("a parallel to the y axis", || count("paraline_lp") == 1)?;
	check(points() == had, || format!("{} points, not {had}", points()))?;
	c.h.shot("graphs-geometry-axis-lines.png")?;
	for _ in 0..3 {
		w.activate("undo");
	}
	c.wait("no such lines", || count("perpline_lp") + count("paraline_lp") == 0)?;

	// Redefine puts P on the graph.
	pick("redefine");
	click_at(x, 5.0)?;
	click_at(-4.0, 1.0)?;
	c.wait("P on the graph", || count("pton_g") == 3 && count("pton_axes") == 0)?;
	w.activate("undo");
	c.wait("P free again", || (x_of() - x).abs() < 1e-9)?;

	// Hide/Show takes the figure's objects as it takes graphs.
	pick("hide-show");
	click_at(x, 5.0)?;
	c.wait("P hidden", || last("pton_axes").is_ok_and(|p| !p.shown))?;
	click_at(-2.0, -2.0)?;
	c.wait("f1 hidden", || objects().iter().any(|o| o.class == "graph" && !o.shown))?;
	click_at(-2.0, -2.0)?;
	c.wait("f1 shown", || objects().iter().all(|o| o.class != "graph" || o.shown))?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("pointer again", || v().is_ok_and(|v| v.tool() == Tool::Pointer))?;
	// A menu command of the graphs ends a geometry tool.
	pick("circle");
	check(v()?.tool() == Tool::Circle, || format!("not {:?}", Tool::Circle))?;
	pick("graph-trace");
	check(v()?.tool() == Tool::Pointer, || format!("not {:?}", Tool::Pointer))?;
	c.h.xdotool(&["key", "Escape"])?;
	c.h.pump(100);
	keep_sample(&t, "geometry-on-graphs")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// A right click on a graph, and Select ▸ Grid, let the circle selected before go: Color, Hide and Delete are for what
/// was selected last.
pub fn editor_graphs_figure_let_go(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "2"])?;
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	let g = || t.graphs_view().ok_or_else(|| "no Graphs view".to_owned());
	let v = || g()?.figure().ok_or_else(|| "no figure over the graphs".to_owned());
	g()?.entry.set_text("x^2/4-3");
	g()?.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1", || {
		g().is_ok_and(|g| !g.entry_shown() && !g.values_at(0.0).is_empty())
	})?;
	let click_at = |x: f64, y: f64| -> Result<(), String> {
		let [px, py] = figure(&t.doc.borrow())?.to_page([x, y]);
		click(c, &v()?, px, py)
	};
	let circle = || {
		let page = figure(&t.doc.borrow()).ok()?;
		page.objects.into_iter().find(|o| o.class == "circle")
	};
	let run = |command: &str| w.activate_with("graphs-menu", command);
	run("circle");
	click_at(0.0, 3.0)?;
	click_at(1.5, 3.0)?;
	c.wait("a circle", || circle().is_some())?;
	run("pointer");
	let plain = circle().ok_or("no circle")?;
	let select = || -> Result<(), String> {
		c.wait("the graph", || g().is_ok_and(|g| g.is_drawn()))?;
		click_at(0.0, 4.5)?;
		c.wait("the circle selected", || {
			v().is_ok_and(|v| v.selected() == Some(plain.id))
		})
	};
	// The menu of the graph opens and goes again.
	let right_click = || -> Result<(), String> {
		let [px, py] = figure(&t.doc.borrow())?.to_page([4.0, 1.0]);
		let (x, y) = screen(c, &v()?, px, py)?;
		c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "3"])?;
		c.h.pump(400);
		c.h.shot("graphs-figure-let-go.png")?;
		c.h.xdotool(&["key", "Escape"])?;
		c.h.pump(200);
		check(g()?.has_picked(), || "the graph is not picked".into())
	};
	let colours = || g().map(|g| g.drawn_colours()).unwrap_or_default();
	let shows = || g().is_ok_and(|g| g.values_at(0.0).iter().any(|f| f.1));
	let same = || {
		check(circle().as_ref() == Some(&plain), || {
			format!("the circle changed: {:?}", circle())
		})
	};

	select()?;
	c.wait("Fill Color for the circle", || w.action_enabled("notes-fill-color"))?;
	right_click()?;
	check(v()?.selected().is_none(), || "the circle is still selected".into())?;
	c.wait("only Line Color", || {
		w.action_enabled("line-color") && !w.action_enabled("notes-fill-color")
	})?;
	let before = colours();
	w.activate_with("line-color", "Red");
	c.wait("a red graph", || colours() != before)?;
	same()?;

	select()?;
	right_click()?;
	run("picked-hide");
	c.wait("the graph hidden", || !shows())?;
	same()?;
	w.activate("undo");
	c.wait("the graph back", shows)?;

	select()?;
	right_click()?;
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("the graph deleted", || !shows())?;
	same()?;
	w.activate("undo");
	c.wait("the graph back", shows)?;

	run("grid-lines");
	c.wait("a grid", || w.action_enabled("graphs-select-grid"))?;
	select()?;
	w.activate_with("graphs-select-grid", "select-grid");
	c.wait("the grid picked", || g().is_ok_and(|g| g.has_picked()))?;
	w.activate_with("line-color", "Red");
	c.h.pump(200);
	same()
}

/// The analytic window of a Geometry page is a Graphs page in its rectangle: a drag inside it pans its window, one
/// beside it the page; Zoom, Graph Trace, Analyze Graph and the split-screen table work there, and a point on its
/// graph follows a zoom.
pub fn editor_geometry_analytic_tools(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "3"])?;
	c.wait("Geometry", || tab(c).is_ok_and(|t| t.geometry_view().is_some()))?;
	let t = tab(c)?;
	let v = || t.geometry_view().ok_or_else(|| "no Geometry view".to_owned());
	let graphs = || v()?.graphs().ok_or_else(|| "no analytic window".to_owned());
	let pick = |command: &str| w.activate_with("geometry-menu", command);
	pick("analytic-window");
	c.wait("the window", || graphs().is_ok_and(|g| g.entry_shown()))?;
	focus_main(c)?;
	c.h.xdotool(&["type", "x*x-4"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1", || v().is_ok_and(|v| v.curve_value("f1", 2.0) == Some(0.0)))?;
	let page = |x: f64, y: f64| -> Result<(f64, f64), String> {
		let [px, py] = figure(&t.doc.borrow())?.to_page([x, y]);
		Ok((px, py))
	};
	let drag = |(ax, ay): (f64, f64), (bx, by): (f64, f64)| -> Result<(), String> {
		let ((x0, y0), (x1, y1)) = (screen(c, &v()?, ax, ay)?, screen(c, &v()?, bx, by)?);
		c.h.xdotool(&["mousemove", &x0.to_string(), &y0.to_string()])?;
		c.h.pump(100);
		c.h.xdotool(&["mousedown", "1"])?;
		for i in 1..=6 {
			let (x, y) = (x0 + (x1 - x0) * i / 6, y0 + (y1 - y0) * i / 6);
			c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
			c.h.pump(30);
		}
		c.h.xdotool(&["mouseup", "1"])?;
		c.h.pump(150);
		Ok(())
	};
	c.h.pump(200);
	c.h.shot("geometry-analytic-tools.png")?;
	let view = || figure(&t.doc.borrow()).ok().and_then(|g| g.view);
	let window = || graphs().map(|g| g.window());
	let (at, was) = (view(), window()?);
	drag(page(-6.0, 4.0)?, page(-4.0, 4.0)?)?;
	c.wait("the window panned", || {
		window().is_ok_and(|n| (n.xmin - was.xmin + 2.0).abs() < 0.4)
	})?;
	check(view() == at, || format!("the page went to {:?}", view()))?;
	w.activate("undo");
	c.wait("the window back", || window().is_ok_and(|n| n == was))?;
	drag((60.0, 55.0), (58.0, 55.0))?;
	c.wait("the page panned", || view() != at)?;
	check(window()? == was, || format!("the window went to {:?}", window()))?;

	pick("point-on");
	let (x, y) = page(3.0, 5.0)?;
	click(c, &v()?, x, y)?;
	click(c, &v()?, x, y)?;
	let on = || {
		let p = figure(&t.doc.borrow()).ok()?;
		let o = p.objects.iter().find(|o| o.constructor == "pton_g")?;
		let [x, y] = p.to_graph(o.at?);
		Some((o.param("t")?, x, y))
	};
	c.wait("a point on f1", || on().is_some())?;
	pick("zoom-quadrant-1");
	c.wait("Quadrant 1", || window().is_ok_and(|n| n == Window::QUADRANT_1))?;
	let (kept, x, y) = on().ok_or("no point")?;
	check(
		(x - kept).abs() < 1e-6 && (y - (kept * kept - 4.0)).abs() < 1e-6,
		|| format!("the point at {kept} is drawn at {x}, {y}"),
	)?;
	pick("zoom-standard");
	c.wait("Standard", || window().is_ok_and(|n| n == Window::STANDARD))?;
	pick("graph-trace");
	c.wait("a trace", || graphs().is_ok_and(|g| g.trace_text().is_some()))?;
	let before = graphs()?.trace_text();
	c.h.xdotool(&["key", "Right"])?;
	c.wait("a step", || graphs().is_ok_and(|g| g.trace_text() != before))?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("no trace", || graphs().is_ok_and(|g| g.trace_text().is_none()))?;
	pick("analyze-zero");
	for x in [0.5, 4.0] {
		let (x, y) = page(x, -5.0)?;
		click(c, &v()?, x, y)?;
	}
	c.wait("the zero", || {
		graphs().is_ok_and(|g| g.point_texts().iter().any(|p| p == "(2, 0)"))
	})?;
	c.h.shot("geometry-analytic-zero.png")?;
	pick("split-table");
	c.wait("a table", || graphs().is_ok_and(|g| g.table_pane().is_some()))?;
	c.h.pump(200);
	c.h.shot("geometry-analytic-table.png")?;
	// A graph follows the variable in its function.
	let a = |value: &str| Edit::SetVariable {
		problem: 0,
		variable: Variable::new("a", VarKind::Number, value),
	};
	let f2 = Edit::Graphs {
		pane: PAGE,
		edit: GraphsEdit::SetFunction {
			name: "f2".into(),
			expr: nspire_math::parse("a*x").map_err(|e| e.to_string())?,
		},
	};
	let at_one = || v().ok().and_then(|v| v.curve_value("f2", 1.0));
	check(t.apply(a("2")) && t.apply(f2), || "refused".into())?;
	c.wait("f2", || at_one() == Some(2.0))?;
	check(t.apply(a("4")), || "refused".into())?;
	c.wait("f2 after a:=4", || at_one() == Some(4.0))
}

/// View ▸ Plane Geometry on a Graphs page and Graphing on a Geometry page: the page changes its view, menu and
/// header. Plane Geometry shows what was drawn there, Graphing that and what lies on the graphs; Undo goes back.
pub fn editor_geometry_views(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "2"])?;
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	let graphs = || t.graphs_view().ok_or_else(|| "no Graphs view".to_owned());
	let plane = || t.geometry_view().ok_or_else(|| "no Geometry view".to_owned());
	let g = graphs()?;
	g.entry.set_text("x/2");
	g.entry.set_position(-1);
	g.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1", || !g.entry_shown() && !g.values_at(0.0).is_empty())?;
	w.activate_with("graphs-menu", "point");
	let [x, y] = figure(&t.doc.borrow())?.to_page([-5.0, 4.0]);
	click(c, &g.figure().ok_or("no figure")?, x, y)?;
	focus_main(c)?;
	c.h.xdotool(&["type", "P"])?;
	let named = |marks: Vec<String>, name: &str| marks.iter().any(|m| m == name);
	let over = |name: &str| graphs().is_ok_and(|g| g.figure().is_some_and(|f| named(f.mark_texts(), name)));
	c.wait("P on the graphs", || over("P"))?;

	w.activate_with("graphs-menu", "plane-geometry");
	c.wait("Plane Geometry", || plane().is_ok())?;
	check(plane()?.mark_texts().is_empty() && t.angle_shown() == "DEG", || {
		format!("{:?} {}", plane().map(|v| v.mark_texts()), t.angle_shown())
	})?;
	w.activate_with("geometry-menu", "segment");
	click(c, &plane()?, 40.0, 48.0)?;
	click(c, &plane()?, 46.0, 48.0)?;
	c.wait("a segment", || {
		figure(&t.doc.borrow()).is_ok_and(|g| g.objects.iter().any(|o| o.constructor == "seg_pp"))
	})?;
	focus_main(c)?;
	c.h.xdotool(&["type", "B"])?;
	c.wait("its end named", || plane().is_ok_and(|v| named(v.mark_texts(), "B")))?;
	// A save stores a name that is still being typed.
	t.flush();
	check(
		figure(&t.doc.borrow())?
			.objects
			.iter()
			.any(|o| o.name.as_deref() == Some("B") || o.text.as_deref() == Some("B")),
		|| "the name is not in the document".into(),
	)?;
	c.h.pump(100);
	c.h.shot("geometry-view-plane.png")?;

	w.activate_with("geometry-menu", "graphing");
	c.wait("Graphing", || over("P") && over("B"))?;
	c.wait("its graph", || graphs().is_ok_and(|g| !g.values_at(0.0).is_empty()))?;
	c.h.pump(100);
	c.h.shot("geometry-view-graphing.png")?;
	w.activate("undo");
	c.wait("Plane Geometry again", || {
		plane().is_ok_and(|v| v.mark_texts() == ["B"])
	})?;
	Ok(())
}
