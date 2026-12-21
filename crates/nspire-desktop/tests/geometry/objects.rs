//! Actions on the objects of a Geometry page, with the mouse: Redefine and Set Conditions.

use super::*;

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
	pick("pointer");
	Ok(())
}

fn free_points(g: &Geometry) -> usize {
	g.objects.iter().filter(|o| o.constructor == "point_").count()
}
