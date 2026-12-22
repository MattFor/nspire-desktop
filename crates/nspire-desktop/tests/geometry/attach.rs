//! Attach and Detach in the menu of a text, with the mouse.

use nspire_doc::NewApp;
use nspire_doc::apps::{Construct, FigObject, GeometryEdit, Measurement, Side};

use super::*;

/// The handles of the tool hang a text below another one and a length at its right; the head takes them along, a hung
/// one stays, Detach ends the group and Delete takes a whole one.
pub fn editor_geometry_attach(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Geometry);
	c.wait("a Geometry page", || t.geometry_view().is_some())?;
	let edit = |edit| check(t.apply(Edit::Geometry { pane: PAGE, edit }), || "not applied".into());
	for (at, text) in [([38.0, 57.0], "first"), ([44.0, 53.0], "second")] {
		edit(GeometryEdit::AddText { at, text: text.into() })?;
	}
	for at in [[40.0, 44.0], [50.0, 44.0]] {
		edit(GeometryEdit::AddPoint { at })?;
	}
	let objects = || figure(&t.doc.borrow()).map(|g| g.objects).unwrap_or_default();
	let ends: Vec<u32> = objects().iter().filter(|o| o.class == "point").map(|o| o.id).collect();
	let (kind, parents) = (Construct::Segment, ends);
	edit(GeometryEdit::Add { kind, parents })?;
	let segment = objects().last().map(|o| o.id).ok_or("no segment")?;
	let (kind, of) = (Measurement::Length, vec![segment]);
	let at = Some([44.0, 47.0]);
	edit(GeometryEdit::Measure { kind, of, at })?;
	// Undo builds the page again.
	let view = || t.geometry_view().ok_or("no Geometry view");
	let v = view()?;
	c.wait("the texts", || {
		let texts = v.mark_texts();
		["first", "second", "10 cm"]
			.iter()
			.all(|w| texts.iter().any(|t| t == w))
	})?;
	c.h.pump(200);
	let text = |words: &str| -> Result<FigObject, String> {
		let found = objects()
			.into_iter()
			.find(|o| o.class == "text" && o.text.as_deref() == Some(words));
		found.ok_or_else(|| format!("no {words}"))
	};
	let menu = || crate::frame::find_type(v.root.upcast_ref(), "GtkPopoverMenu");
	let pick = |words: &str| -> Result<(), String> {
		let v = view()?;
		c.wait("the page laid out", || v.area.width() > 0)?;
		let (x, y) = v.mark_place(words).ok_or("no such text")?;
		c.h.xdotool(&["key", "Escape"])?;
		let id = text(words)?.id;
		click_px(c, &v, x + 5.0, y + 8.0)?;
		c.wait("the text selected", || v.selected() == Some(id))
	};
	let hang = |words: &str, on: &str, side: Side, shot: &str| -> Result<(), String> {
		pick(words)?;
		c.h.xdotool(&["key", "Menu"])?;
		c.wait("the menu", || {
			menu().is_some_and(|m| crate::texts(&m).iter().any(|t| t == "Attach"))
		})?;
		c.h.xdotool(&["key", "Escape"])?;
		c.wait("the menu gone", || menu().is_none())?;
		w.activate_with("geometry-menu", "picked-attach");
		c.wait("the tool", || v.tool() == Tool::Attach)?;
		c.h.pump(100);
		c.h.shot(shot)?;
		let places = v.handle_places();
		let at = places.iter().find(|(t, s, _)| t == on && *s == side);
		let (x, y) = at.ok_or_else(|| format!("no handle in {places:?}"))?.2;
		click_px(c, &v, x, y)?;
		let on = text(on)?.id;
		c.wait("the text hung", || {
			text(words).is_ok_and(|o| o.hung == Some((on, side)))
		})?;
		check(v.tool() == Tool::Pointer, || "the tool is still on".into())
	};
	hang("first", "second", Side::Below, "geometry-attach-first.png")?;
	hang("10 cm", "second", Side::Right, "geometry-attach.png")?;
	c.h.pump(100);
	c.h.shot("geometry-attached.png")?;
	let beside = || -> Result<(), String> {
		let (head, right, below) = (text("second")?, text("10 cm")?, text("first")?);
		let place = |o: &FigObject| o.at.ok_or("no place");
		let ([x, y], [r, s], [p, q]) = (place(&head)?, place(&right)?, place(&below)?);
		let [wide, high] = head.size;
		let off = [r - x - wide, s - y, p - x, q - y + high];
		check(off.iter().all(|d| d.abs() < 1e-6), || format!("{off:?}"))
	};
	beside()?;
	let at = |words: &str| v.mark_place(words).ok_or("no such text");
	let pull = |words: &str, by: (f64, f64)| -> Result<(), String> {
		let (x, y) = at(words)?;
		let from = v.page_at(x + 5.0, y + 8.0);
		let to = v.page_at(x + 5.0 + by.0, y + 8.0 + by.1);
		drag(c, &v, [from.x, from.y], [to.x, to.y])?;
		c.h.pump(100);
		Ok(())
	};
	let before = text("second")?.at;
	pull("first", (60.0, 30.0))?;
	check(text("second")?.at == before, || "a hung text moved the group".into())?;
	beside()?;
	pull("second", (40.0, -30.0))?;
	c.wait("the head moved", || text("second").is_ok_and(|o| o.at != before))?;
	beside()?;
	// Detach leaves them where they are.
	let places =
		|| -> Result<Vec<_>, String> { ["first", "second", "10 cm"].iter().map(|t| Ok(text(t)?.at)).collect() };
	let before = places()?;
	pick("10 cm")?;
	w.activate_with("geometry-menu", "picked-detach");
	c.wait("no group", || objects().iter().all(|o| o.hung.is_none()))?;
	let after = places()?;
	let same = before.iter().flatten().flatten().zip(after.iter().flatten().flatten());
	check(same.into_iter().all(|(a, b)| (a - b).abs() < 1e-6), || {
		format!("{before:?} {after:?}")
	})?;
	t.undo();
	c.wait("the group again", || text("first").is_ok_and(|o| o.hung.is_some()))?;
	pick("first")?;
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("the group gone", || {
		["first", "second", "10 cm"].iter().all(|words| text(words).is_err())
	})?;
	// Convert to analytic: the text goes to the analytic window, and shows with it.
	let (at, words) = ([44.0, 48.0], "axes".to_owned());
	edit(GeometryEdit::AddText { at, text: words })?;
	let shows = || view().is_ok_and(|v| v.mark_texts().iter().any(|t| t == "axes"));
	c.wait("the text", shows)?;
	c.h.pump(200);
	pick("axes")?;
	w.activate_with("geometry-menu", "picked-convert");
	c.wait("the text on the axes", || {
		text("axes").is_ok_and(|o| o.constructor == "an_text_")
	})?;
	check(!shows() && view()?.selected().is_none(), || {
		"the text is still here".into()
	})?;
	w.activate_with("geometry-menu", "analytic-window");
	c.wait("the text in the analytic window", shows)?;
	c.h.pump(200);
	c.h.shot("geometry-text-on-axes.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
