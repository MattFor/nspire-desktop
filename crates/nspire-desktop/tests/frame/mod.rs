//! GUI cases of the frame: View ▸ Zoom, the File ▸ Settings dialogs and the Refresh Libraries hook.

use super::*;

/// The page content's width on screen, magnification included.
fn page_width(t: &DocTab) -> Option<f32> {
	let zoom = find_type(t.root.upcast_ref(), "NspireZoom")?;
	let content = zoom.first_child()?;
	Some(content.compute_bounds(&t.root)?.width())
}

fn find_type(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
	if w.type_().name() == name {
		return Some(w.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(f) = find_type(&ch, name) {
			return Some(f);
		}
		c = ch.next_sibling();
	}
	None
}

fn zoom_to(c: &Ctx, target: &str) -> Result<(), String> {
	WidgetExt::activate_action(&c.w.win, "win.zoom", Some(&target.to_variant())).map_err(|e| e.to_string())
}

/// Pick choice `label` in the one-choice settings dialog `title` and press `button`.
fn settings_choice(c: &Ctx, title: &str, label: &str, button: &str) -> Result<(), String> {
	let (dlg, text) = c.h.dialog(title, 10)?;
	find_check(dlg.upcast_ref(), label)
		.ok_or_else(|| format!("no {label:?} in {text}"))?
		.set_active(true);
	drop(dlg);
	c.h.answer(title, button)?;
	Ok(())
}

pub(super) fn frame_zoom(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	check(w.action_enabled("zoom") && t.zoom_shown().is_some(), || {
		"Zoom in the Handheld preview".into()
	})?;
	// 100 % is the handheld's 320 pixels; 150 % the app's own size.
	for (z, width) in [("200", 640.0), ("100", 320.0), ("150", 480.0)] {
		zoom_to(c, z)?;
		c.wait(&format!("zoom {z}%"), || {
			page_width(&t).is_some_and(|px| (px - width).abs() < 2.0)
		})?;
		let status = texts(w.win.upcast_ref()).join("\n");
		check(status.contains(&format!("{z}%")), || status.clone())?;
		check(w.config.borrow().zoom() == z.parse().ok(), || "zoom remembered".into())?;
	}
	// Keys reach the magnified entry line.
	zoom_to(c, "200")?;
	c.wait("zoom 200%", || {
		page_width(&t).is_some_and(|px| (px - 640.0).abs() < 2.0)
	})?;
	c.h.shot("frame-zoom-200.png")?;
	let (_, r) = calc_type(c, "2+3", false)?;
	check(r == "5", || r.clone())?;
	zoom_to(c, "fit")?;
	c.wait("Fit", || {
		w.config.borrow().zoom().is_none() && t.zoom_shown().is_some_and(|z| z != 200)
	})?;
	c.h.shot("frame-zoom-fit.png")?;
	// TI greys Zoom in the Computer preview.
	WidgetExt::activate_action(&w.win, "win.preview", Some(&"computer".to_variant())).map_err(|e| e.to_string())?;
	c.wait("Computer preview", || {
		!w.action_enabled("zoom") && t.zoom_shown().is_none()
	})?;
	// The library code that fills in Refresh Libraries is not written yet.
	check(!w.action_enabled("refresh-libraries"), || {
		"refresh-libraries enabled".into()
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	// Page size Settings: Ctrl+N and New follow it; the menu's two New items keep their size.
	w.activate("page-size-settings");
	settings_choice(c, "Default Page Size Settings", "Computer page size", "OK")?;
	check(
		w.config.borrow().new_page_size() == nspire_doc::PageSize::Computer,
		|| "page size stored".into(),
	)?;
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	check(
		tab(c)?.doc.borrow().page_size_kind() == nspire_doc::PageSize::Computer,
		|| "new document in Computer page size".into(),
	)?;
	w.activate("new-handheld");
	c.wait("second document", || w.document_titles().len() == open + 2)?;
	check(
		tab(c)?.doc.borrow().page_size_kind() == nspire_doc::PageSize::Handheld,
		|| "New ... Handheld Page Size".into(),
	)?;
	w.activate("page-size-settings");
	settings_choice(c, "Default Page Size Settings", "Handheld page size", "Cancel")?;
	check(
		w.config.borrow().new_page_size() == nspire_doc::PageSize::Computer,
		|| "Cancel keeps the setting".into(),
	)?;
	w.activate("page-size-settings");
	settings_choice(c, "Default Page Size Settings", "Handheld page size", "OK")?;
	// Preview Settings: documents open in the chosen preview, else in their page size's.
	w.activate("preview-settings");
	settings_choice(c, "Preview Settings", "Computer Preview", "OK")?;
	w.activate("new");
	c.wait("third document", || w.document_titles().len() == open + 3)?;
	let n = tab(c)?;
	check(
		n.doc.borrow().page_size_kind() == nspire_doc::PageSize::Handheld
			&& n.preview() == nspire_doc::PageSize::Computer,
		|| "opened in the Computer preview".into(),
	)?;
	w.activate("preview-settings");
	settings_choice(c, "Preview Settings", "Document Default Setting", "OK")?;
	check(w.config.borrow().open_preview().is_none(), || "preview setting".into())?;
	for left in (open..open + 3).rev() {
		w.activate("close-document");
		c.wait("closed", || w.document_titles().len() == left)?;
	}
	Ok(())
}
