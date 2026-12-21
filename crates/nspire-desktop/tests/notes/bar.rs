//! The format bar above the page.

use super::*;

/// Every button of the format bar is in sight, at its own size and with no scrollbar, in a Handheld preview smaller
/// than the bar and in a narrow window; the bar belongs to the active application and leaves with it.
pub(super) fn editor_notes_format_bar(c: &Ctx) -> Result<(), String> {
	const TIPS: [&str; 13] = [
		"Fill Color",
		"Line Color",
		"Text Color",
		"Font",
		"Font Size",
		"Increase Font Size",
		"Decrease Font Size",
		"Bold",
		"Italic",
		"Underline",
		"Superscript",
		"Subscript",
		"Strikethrough",
	];
	let w = &c.w;
	let open = w.document_titles().len();
	let size = w.win.default_size();
	w.activate("new-handheld");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let win = w.win.upcast_ref::<gtk::Widget>();
	let in_sight = |what: &str| -> Result<(), String> {
		c.h.pump(300);
		let area = t.root.compute_bounds(win).ok_or("page area")?;
		for tip in TIPS {
			let b = find_tip(t.root.upcast_ref(), tip).ok_or(format!("{what}: no {tip}"))?;
			let r = b.compute_bounds(win).ok_or(format!("{what}: {tip} has no place"))?;
			let own = b.measure(gtk::Orientation::Horizontal, -1).1 as f32;
			check(
				b.is_mapped() && area.contains_rect(&r) && (r.width() - own).abs() < 2.0,
				|| format!("{what}: {tip} at {r:?} (own width {own}) in {area:?}"),
			)?;
		}
		let bar = t
			.notes_view()
			.and_then(|v| v.format_bar.clone())
			.ok_or("no format bar")?;
		check(bar.ancestor(gtk::ScrolledWindow::static_type()).is_none(), || {
			format!("{what}: the bar scrolls")
		})
	};
	t.set_zoom(Some(150));
	in_sight("150 % page")?;
	c.h.shot("notes-format-bar.png")?;
	w.win.set_default_size(900, 700);
	in_sight("900 px window")?;
	c.h.shot("notes-format-bar-narrow.png")?;
	check(w.win.width() <= 900, || {
		format!("the window is {} px wide", w.win.width())
	})?;
	w.win.set_default_size(size.0, size.1);
	// A Calculator beside it: the bar follows the active application.
	w.activate("layout-left-right");
	w.activate("insert-calculator");
	c.wait("two applications", || t.pane_count() == 2 && t.calc_view().is_some())?;
	let bar = || find_tip(t.root.upcast_ref(), "Strikethrough").is_some();
	check(!bar(), || "the Calculator shows the Notes format bar".into())?;
	t.set_active(0);
	check(bar(), || "the Notes pane shows no format bar".into())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
