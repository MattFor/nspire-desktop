//! Actions ▸ Text, Coordinates and Equations and Calculate on a Graphs page, with the mouse.

use nspire_doc::apps::{Construct, GeometryEdit, Measurement};

use super::*;

/// Coordinates of a point and the equation of a line stand where the second click puts them and follow a drag; a text
/// stays at its graph coordinates; Calculate works a text out with numbers of the page.
pub fn editor_graphs_texts(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "2"])?;
	c.wait("Graphs", || tab(c).is_ok_and(|t| t.graphs_view().is_some()))?;
	let t = tab(c)?;
	// An edit from outside builds the page again, and its figure with it.
	let v = || {
		let g = t.graphs_view().and_then(|g| g.figure());
		g.ok_or_else(|| "no figure over the graphs".to_owned())
	};
	let texts = || v().map(|v| v.mark_texts()).unwrap_or_default();
	t.graphs_view().ok_or("no Graphs view")?.show_entry(false, true);
	c.h.pump(200);
	let at = |x: f64, y: f64| -> Result<(), String> {
		let [px, py] = figure(&t.doc.borrow())?.to_page([x, y]);
		click(c, &v()?, px, py)
	};
	let pick = |command: &str| w.activate_with("graphs-menu", command);
	let has = |text: &str| texts().iter().any(|m| m == text);
	let seen = |text: &str| c.wait(text, || has(text)).map_err(|e| format!("{e}: {:?}", texts()));
	let add = |edit: GeometryEdit| -> Result<(), String> {
		check(t.apply(Edit::Geometry { pane: PAGE, edit }), || "not added".into())
	};
	let on = |x: f64, y: f64| figure(&t.doc.borrow()).map(|p| p.to_page([x, y]));
	add(GeometryEdit::AddPoint { at: on(-6.0, -4.0)? })?;
	add(GeometryEdit::AddPoint { at: on(-8.0, 2.0)? })?;
	add(GeometryEdit::AddPoint { at: on(-4.0, 4.0)? })?;
	let ids: Vec<u32> = {
		let objects = figure(&t.doc.borrow())?.objects;
		objects.iter().filter(|o| o.class == "point").map(|o| o.id).collect()
	};
	add(GeometryEdit::Add {
		kind: Construct::Line,
		parents: ids[1..].to_vec(),
	})?;
	c.h.pump(250);

	pick("coordinates");
	at(-6.0, -4.0)?;
	c.h.pump(80);
	check(!has("(\u{2212}6, \u{2212}4)"), || "the text waits for its place".into())?;
	at(-5.0, -3.0)?;
	seen("(\u{2212}6, \u{2212}4)")?;
	at(-6.0, 3.0)?;
	at(0.0, 5.0)?;
	seen("y=0.5x+6")?;

	pick("text");
	at(3.0, 5.0)?;
	focus_main(c)?;
	c.h.xdotool(&["type", "2*a+b"])?;
	c.h.xdotool(&["key", "Return"])?;
	seen("2·a+b")?;
	c.h.xdotool(&["key", "Escape"])?;
	let spot = |text: &str| {
		let p = figure(&t.doc.borrow()).ok()?;
		let o = p.objects.iter().find(|o| o.text.as_deref() == Some(text))?;
		Some((o.constructor.clone(), o.parents.len(), [o.param("px")?, o.param("py")?]))
	};
	let near = |a: [f64; 2], b: [f64; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.1);
	check(
		spot("2*a+b").is_some_and(|(k, n, p)| k == "an_text_" && n == 1 && near(p, [3.0, 5.0])),
		|| format!("{:?}", spot("2*a+b")),
	)?;

	// The text, then a number for a and one for b, then the place. No number is on the page yet but a radius.
	add(GeometryEdit::AddCircle {
		centre: ids[0],
		radius: 1.0,
	})?;
	let circle = figure(&t.doc.borrow())?.objects.iter().map(|o| o.id).max().unwrap_or(0);
	add(GeometryEdit::Measure {
		kind: Measurement::Length,
		of: vec![circle],
		at: Some(on(3.0, -3.0)?),
	})?;
	c.h.pump(250);
	c.h.shot("graphs-texts.png")?;
	pick("calculate");
	at(3.3, 4.8)?;
	at(3.2, -3.2)?;
	at(3.2, -3.2)?;
	at(3.0, 2.0)?;
	let value = || {
		let p = figure(&t.doc.borrow()).ok()?;
		p.objects
			.iter()
			.rfind(|o| o.constructor == "calc")
			.and_then(|o| o.value)
	};
	c.wait("a result", || value().is_some())
		.map_err(|e| format!("{e}: {:?}", texts()))?;
	c.h.pump(100);
	c.h.shot("graphs-texts-calculate.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("pointer", || v().is_ok_and(|v| v.tool() == Tool::Pointer))?;
	c.h.pump(100);

	// Another window: the text keeps its graph coordinates, the line its equation.
	let left = |text: &str| v().ok()?.mark_place(text).map(|p| p.0);
	let before = left("2·a+b").ok_or("no text")?;
	pick("zoom-out");
	at(0.0, 0.0)?;
	c.wait("zoomed", || left("2·a+b").is_some_and(|x| (x - before).abs() > 20.0))
		.map_err(|e| format!("{e}: {before} {:?}", left("2·a+b")))?;
	seen("y=0.5x+6")?;
	// Convert to geometric: the text stays on the page while the window moves.
	let menu = |wanted: &str| -> Result<(), String> {
		let v = v()?;
		let (x, y) = v.mark_place("2·a+b").ok_or("no text")?;
		click_px(c, &v, x + 6.0, y + 8.0)?;
		c.wait("the text selected", || v.selected().is_some())?;
		c.h.xdotool(&["key", "Menu"])?;
		c.wait(wanted, || crate::texts(w.win.upcast_ref()).iter().any(|t| t == wanted))?;
		c.h.shot("graphs-texts-convert.png")?;
		c.h.xdotool(&["key", "Escape"])?;
		Ok(())
	};
	menu("Convert to geometric")?;
	w.activate_with("geometry-menu", "picked-convert");
	c.wait("a geometric text", || {
		figure(&t.doc.borrow()).is_ok_and(|p| {
			let mut texts = p.objects.iter().filter(|o| o.text.as_deref() == Some("2*a+b"));
			texts.any(|o| o.constructor == "text_")
		})
	})?;
	let before = left("2·a+b").ok_or("no text")?;
	let was = on(8.0, 0.0)?;
	pick("zoom-in");
	at(0.0, 0.0)?;
	c.wait("zoomed in", || on(8.0, 0.0).is_ok_and(|p| (p[0] - was[0]).abs() > 1.0))?;
	let after = left("2·a+b").ok_or("no text")?;
	check((after - before).abs() < 1.0, || format!("{before} {after}"))?;
	menu("Convert to analytic")?;
	w.activate_with("geometry-menu", "picked-convert");
	c.wait("a text on the axes", || {
		spot("2*a+b").is_some_and(|(k, n, _)| k == "an_text_" && n == 1)
	})?;
	let bytes = t.doc.borrow().save().map_err(|e| e.to_string())?;
	let back = Document::open(&bytes).map_err(|e| e.to_string())?;
	let kept = figure(&back)?;
	for ctor in ["an_text_", "equa_l", "coord_p", "calc"] {
		check(kept.objects.iter().any(|o| o.constructor == ctor), || {
			format!("no {ctor}")
		})?;
	}
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
