//! Coloured text of a Notes page in a dark theme.

use super::*;

/// Navy text and a navy shape are lighter while the theme is dark, also when it changes with the page open. A colour
/// that reads there, text on a fill, the stored colours and the printed page stay as they are.
pub(super) fn editor_notes_dark_theme(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let settings = gtk::Settings::default().ok_or("no settings")?;
	let was_dark = settings.is_gtk_application_prefer_dark_theme();
	settings.set_gtk_application_prefer_dark_theme(false);
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	let b = v.buffer();
	b.insert_at_cursor("NAVY YELLOW FILL ");
	b.select_range(&b.start_iter(), &b.end_iter());
	activate_with(c, "notes-size", "24")?;
	for (from, to, action, colour) in [
		(0, 4, "notes-text-color", "Navy"),
		(5, 11, "notes-text-color", "Yellow"),
		(12, 16, "notes-text-color", "Navy"),
		(12, 16, "notes-fill-color", "Yellow"),
	] {
		b.select_range(&b.iter_at_offset(from), &b.iter_at_offset(to));
		activate_with(c, action, colour)?;
	}
	b.place_cursor(&b.end_iter());
	activate_with(c, "notes-shape", "Segment")?;
	let shape = v.shapes().pop().ok_or("no shape")?.1;
	shape.set_text("AB");
	shape.select_region(0, -1);
	activate_with(c, "notes-text-color", "Navy")?;
	v.flush();
	let rgb = |v: u32| [16, 8, 0].map(|s| f64::from(v >> s & 0xFF) / 255.0);
	// The three words, then the shape.
	let shown = || -> Vec<[f64; 3]> {
		// Print builds the page again.
		let Some(v) = t.notes_view() else { return Vec::new() };
		let b = v.buffer();
		let word = |at: i32| {
			let tags = b.iter_at_offset(at).tags();
			let c = tags.iter().find_map(gtk::TextTag::foreground_rgba);
			c.map(|c| [c.red(), c.green(), c.blue()].map(f64::from))
				.unwrap_or_default()
		};
		let list = v
			.shapes()
			.pop()
			.and_then(|s| s.1.attributes())
			.map(|l| l.attributes())
			.unwrap_or_default();
		let shape = list
			.iter()
			.filter(|a| a.type_() == gtk::pango::AttrType::Foreground)
			.find_map(|a| {
				let c = a.downcast_ref::<gtk::pango::AttrColor>()?.color();
				Some([c.red(), c.green(), c.blue()].map(|v| f64::from(v) / 65535.0))
			});
		[word(1), word(6), word(13), shape.unwrap_or_default()].into()
	};
	let same = |a: &[[f64; 3]], b: &[[f64; 3]]| {
		a.len() == b.len()
			&& a.iter()
				.flatten()
				.zip(b.iter().flatten())
				.all(|(x, y)| (x - y).abs() < 0.005)
	};
	let (navy, yellow) = (PALETTE[0].2, PALETTE[8].2);
	let lighter = rgb(nspire_plot::page_colour(navy, true));
	let light = [rgb(navy), rgb(yellow), rgb(navy), rgb(navy)];
	let dark = [lighter, rgb(yellow), rgb(navy), lighter];
	check(same(&shown(), &light), || format!("light: {:?}", shown()))?;
	let stored = stored_notes(&t)?;
	settings.set_gtk_application_prefer_dark_theme(true);
	c.wait("the colours of a dark page", || same(&shown(), &dark))
		.map_err(|e| format!("{e}: {:?}", shown()))?;
	c.h.pump(200);
	c.h.shot("notes-dark.png")?;
	// Text typed there, and a page that opens there.
	v.view.grab_focus();
	b.select_range(&b.start_iter(), &b.iter_at_offset(1));
	activate_with(c, "notes-text-color", "Blue")?;
	let blue = rgb(nspire_plot::page_colour(PALETTE[1].2, true));
	let first = || b.start_iter().tags().iter().find_map(gtk::TextTag::foreground_rgba);
	let near = |c: gdk::RGBA| same(&[[c.red(), c.green(), c.blue()].map(f64::from)], &[blue]);
	check(first().is_some_and(near), || format!("{:?}", first()))?;
	w.activate("undo");
	c.wait("navy again", || same(&shown(), &dark))?;
	// The printed page has the stored colours, the page on screen the lighter ones again.
	let got = std::rc::Rc::new(std::cell::RefCell::new(None));
	let (g, t2) = (got.clone(), t.clone());
	glib::spawn_future_local(async move {
		*g.borrow_mut() = Some(nspire_desktop::ui::print::sheets(&t2).await);
	});
	c.wait("sheets", || got.borrow().is_some())?;
	let sheets = got.borrow_mut().take().unwrap_or_default();
	let sheet = sheets.first().ok_or("no sheet")?;
	let count = |s: &nspire_link::Screenshot, colour: [f64; 3]| {
		let near = |p: &&[u8; 3]| {
			p.iter()
				.zip(colour)
				.all(|(v, w)| (f64::from(*v) / 255.0 - w).abs() < 0.03)
		};
		s.rgb.as_chunks::<3>().0.iter().filter(near).count()
	};
	// The edges of navy letters on white paper have a few pixels of the lighter colour.
	check(count(&sheet.1, rgb(navy)) > 10 * count(&sheet.1, lighter), || {
		format!(
			"printed: {} navy, {} lighter",
			count(&sheet.1, rgb(navy)),
			count(&sheet.1, lighter)
		)
	})?;
	c.wait("the colours of a dark page again", || same(&shown(), &dark))?;
	c.h.pump(200);
	let live = t.capture_page().ok_or("no picture")?;
	check(count(&live, lighter) > 500, || {
		format!("{} lighter", count(&live, lighter))
	})?;
	settings.set_gtk_application_prefer_dark_theme(false);
	c.wait("the stored colours", || same(&shown(), &light))
		.map_err(|e| format!("{e}: {:?}", shown()))?;
	t.notes_view().ok_or("notes")?.flush();
	check(stored_notes(&t)? == stored, || "the stored text changed".into())?;
	settings.set_gtk_application_prefer_dark_theme(was_dark);
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
