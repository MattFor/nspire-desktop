//! GUI cases of the frame: View ▸ Zoom, the File ▸ Settings dialogs, the Refresh Libraries hook, the pane
//! dividers, Page Sorter pictures, Capture Page and Print.

use super::*;

/// The page content's width on screen, magnification included.
fn page_width(t: &DocTab) -> Option<f32> {
	let zoom = find_type(t.root.upcast_ref(), "NspireZoom")?;
	let content = zoom.first_child()?;
	Some(content.compute_bounds(&t.root)?.width())
}

/// The page content's size on screen, in whole pixels.
fn page_bounds(t: &DocTab) -> Option<(i32, i32)> {
	let zoom = find_type(t.root.upcast_ref(), "NspireZoom")?;
	let b = zoom.first_child()?.compute_bounds(&t.root)?;
	Some((b.width().round() as i32, b.height().round() as i32))
}

pub(super) fn find_type(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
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
	// Document Tools: the Calculator's menus, in the user's theme too.
	w.activate("show-tools");
	c.h.shot("frame-document-tools.png")?;
	w.activate("show-sorter");
	// TI greys Zoom in the Computer preview.
	WidgetExt::activate_action(&w.win, "win.preview", Some(&"computer".to_variant())).map_err(|e| e.to_string())?;
	c.wait("Computer preview", || {
		!w.action_enabled("zoom") && t.zoom_shown().is_none()
	})?;
	// Refresh Libraries reads the MyLib folder.
	check(w.action_enabled("refresh-libraries"), || {
		"refresh-libraries disabled".into()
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
	// Keypad Options: the faceplate the Keypad tab's ▾ also sets.
	w.activate("keypad-options");
	settings_choice(c, "Keypad Options", "Outline", "OK")?;
	check(w.config.borrow().keypad_faceplate() == "outline", || {
		"faceplate stored".into()
	})?;
	w.activate("keypad-options");
	settings_choice(c, "Keypad Options", "Dark", "OK")?;
	check(w.config.borrow().keypad_faceplate() == "dark", || {
		"faceplate back to Dark".into()
	})?;
	for left in (open..open + 3).rev() {
		w.activate("close-document");
		c.wait("closed", || w.document_titles().len() == left)?;
	}
	Ok(())
}

/// Drag divider `index` of the current page with the mouse by `(fx, fy)` of the page's size, in small steps as a
/// hand does.
fn drag_divider(c: &Ctx, t: &DocTab, index: usize, fx: f32, fy: f32) -> Result<(), String> {
	let mut found = Vec::new();
	collect_named(t.root.upcast_ref(), "divider", &mut found);
	let d = found
		.get(index)
		.ok_or_else(|| format!("no divider {index} of {}", found.len()))?;
	// A page just rendered is laid out on the next frame.
	c.wait("divider laid out", || d.is_mapped() && d.width() > 0 && d.height() > 0)?;
	c.h.pump(100);
	let page = d
		.parent()
		.and_then(|p| p.compute_bounds(&c.w.win))
		.ok_or("page bounds")?;
	let (dx, dy) = ((page.width() * fx).round() as i32, (page.height() * fy).round() as i32);
	let (dw, dh) = (d.width() as f32, d.height() as f32);
	let pt = d
		.compute_point(&c.w.win, &gtk::graphene::Point::new(dw / 2.0, dh / 2.0))
		.ok_or("divider position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
	c.h.pump(150);
	c.h.xdotool(&["mousedown", "1"])?;
	c.h.pump(150);
	for i in 1..=10 {
		let (nx, ny) = (x + dx * i / 10, y + dy * i / 10);
		c.h.xdotool(&["mousemove", &nx.to_string(), &ny.to_string()])?;
		c.h.pump(30);
	}
	c.h.pump(100);
	c.h.xdotool(&["mouseup", "1"])?;
	c.h.pump(200);
	Ok(())
}

fn collect_named(w: &gtk::Widget, name: &str, out: &mut Vec<gtk::Widget>) {
	if w.widget_name() == name {
		out.push(w.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		collect_named(&ch, name, out);
		c = ch.next_sibling();
	}
}

pub(super) fn frame_dividers(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	// Calculators: a Notes pane cannot be narrower than its format bar.
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	w.activate("layout-left-right");
	w.activate("insert-calculator");
	c.wait("two applications", || t.pane_count() == 2 && t.calc_view().is_some())?;
	check(t.layout_info().0 == nspire_doc::Layout::LEFT_RIGHT, || {
		format!("{:?}", t.layout_info())
	})?;
	// Typing on the entry line that is not entered yet survives the drag.
	let entry = t.calc_view().ok_or("Calculator")?.entry.clone();
	entry.set_text("1+2");
	let page = find_type(t.root.upcast_ref(), "NspirePanes").ok_or("panes")?;
	drag_divider(c, &t, 0, -1.0 / 6.0, 0.0)?;
	c.wait("divider stored", || t.layout_info().0 != nspire_doc::Layout::LEFT_RIGHT)?;
	let l = t.layout_info().0;
	// TI writes the dragged divider in w1 and again in w2, and 9500 for the heights (ui-reference 12.12).
	check(
		l.code == 1 && (3000..=3700).contains(&l.w1) && l.w2 == l.w1 && (l.h1, l.h2) == (9500, 9500),
		|| format!("{l:?}"),
	)?;
	check(
		t.calc_view()
			.is_some_and(|v| v.entry == entry && v.entry.text() == "1+2"),
		|| "the drag rebuilt the page".into(),
	)?;
	let (left, width) = (page.first_child().ok_or("left pane")?.width(), page.width().max(1));
	check((left * 10_000 / width - l.w1 as i32).abs() < 300, || {
		format!("left pane {left} of {width}")
	})?;
	c.h.shot("frame-divider-left-right.png")?;
	w.activate("undo");
	c.wait("drag undone", || t.layout_info().0 == nspire_doc::Layout::LEFT_RIGHT)?;
	// Three panes: the divider inside the bottom row of clay 3.
	w.activate("insert-page");
	c.wait("page 1.2", || t.page().page == 1)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	w.activate("layout-wide-top");
	w.activate("insert-calculator");
	c.wait("second application", || t.pane_count() == 2)?;
	w.activate("insert-calculator");
	c.wait("third application", || t.pane_count() == 3)?;
	drag_divider(c, &t, 1, 0.2, 0.0)?;
	c.wait("bottom divider stored", || {
		t.layout_info().0 != nspire_doc::Layout::WIDE_TOP
	})?;
	let l = t.layout_info().0;
	// TI writes 9500 for the top row, which has no divider of its own.
	check(l.code == 3 && l.w2 > 6000 && l.w1 == 9500 && l.h1 == 5000, || {
		format!("{l:?}")
	})?;
	c.h.shot("frame-divider-wide-top.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// The picture in Page Sorter row `name`: the paintable it shows, or `None` for a read-only rendering.
fn thumb(c: &Ctx, name: &str) -> Result<(gtk::Widget, Option<gtk::gdk::Paintable>), String> {
	let row = find_named(c.w.sorter.upcast_ref(), name).ok_or_else(|| format!("no sorter row {name}"))?;
	let frame = find_named(&row, "thumb").ok_or_else(|| format!("no picture in {name}"))?;
	let zoom = find_type(&frame, "NspireZoom").ok_or("no zoom")?;
	let picture = zoom
		.first_child()
		.and_downcast::<gtk::Picture>()
		.and_then(|p| p.paintable());
	Ok((frame, picture))
}

pub(super) fn frame_thumbnails(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	let (_, r) = calc_type(c, "2+3", false)?;
	check(r == "5", || r.clone())?;
	// The page keeps a picture of what is drawn, so its result must be on screen.
	c.wait("the result drawn", || {
		let now = gtk::Snapshot::new();
		let page = gtk::WidgetPaintable::new(Some(&t.content));
		page.snapshot(&now, 100.0, 100.0);
		now.to_node().is_some()
	})?;
	w.activate("insert-page");
	c.wait("page 1.2", || t.page().page == 1)?;
	w.activate("insert-notes");
	c.wait("Notes", || t.notes_view().is_some())?;
	w.show_toolbox("sorter");
	c.h.pump(300);
	// The page shown is drawn live; the page left keeps its picture.
	let (_, live) = thumb(c, "page:0:1")?;
	check(live.is_some_and(|p| p.is::<gtk::WidgetPaintable>()), || {
		"page 1.2 not live".into()
	})?;
	let (_, kept) = thumb(c, "page:0:0")?;
	check(
		kept.is_some_and(|p| !p.is::<gtk::WidgetPaintable>() && p.intrinsic_width() > 0),
		|| "page 1.1 kept no picture".into(),
	)?;
	// Another page keeps the pictures of the others.
	w.activate("insert-page");
	c.wait("page 1.3", || t.page().page == 2)?;
	c.h.pump(300);
	check(
		thumb(c, "page:0:0")?.1.is_some_and(|p| !p.is::<gtk::WidgetPaintable>()),
		|| "page 1.1 lost its picture".into(),
	)?;
	check(
		thumb(c, "page:0:1")?.1.is_some_and(|p| !p.is::<gtk::WidgetPaintable>()),
		|| "page 1.2 kept no picture".into(),
	)?;
	c.h.shot("frame-page-sorter.png")?;
	// A right-click on a page: TI's menu, Cut, Copy, Paste | Page, Problem | Delete.
	focus_main(c)?;
	let row = find_named(w.sorter.upcast_ref(), "page:0:0").ok_or("no row 1.1")?;
	let pt = row
		.compute_point(&w.win, &gtk::graphene::Point::new(40.0, 8.0))
		.ok_or("row position")?;
	c.h.xdotool(&[
		"mousemove",
		&pt.x().round().to_string(),
		&pt.y().round().to_string(),
		"click",
		"3",
	])?;
	let items = || {
		find_named(w.sorter.upcast_ref(), "page:0:0")
			.and_then(|r| find_type(&r, "GtkPopoverMenu"))
			.filter(gtk::Widget::is_visible)
			.map(|p| texts(&p))
			.unwrap_or_default()
	};
	c.wait("the page menu", || !items().is_empty())?;
	c.h.shot("frame-page-sorter-menu.png")?;
	let shown: Vec<String> = items().into_iter().filter(|s| !s.starts_with("Ctrl")).collect();
	check(shown == ["Cut", "Copy", "Paste", "Page", "Problem", "Delete"], || {
		format!("{shown:?}")
	})?;
	c.h.xdotool(&["key", "Escape"])?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

pub(super) fn frame_capture_page(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let before = w.captures.count();
	w.activate("new-handheld");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	let zoom =
		|z: &str| WidgetExt::activate_action(&w.win, "win.zoom", Some(&z.to_variant())).map_err(|e| e.to_string());
	zoom("100")?;
	c.h.pump(300);
	// Ctrl+J captures the page, as TI does, at the zoom shown: the handheld's 320 × 217 page at 100 %, in the
	// Screen Capture window's border.
	let b = i32::from(nspire_desktop::model::capture::BORDER) * 2;
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+j"])?;
	c.wait("a capture of the page", || w.captures.count() == before + 1)?;
	check(w.toast_visible(), || "no toast".into())?;
	// A capture taken while the toast shows does not hold it. In the Computer preview the page fills the work
	// area, so the toast is over it.
	w.activate_with("preview", "computer");
	c.h.pump(300);
	let toast = find_class(w.win.upcast_ref(), "toast").ok_or("toast")?;
	let over = toast
		.compute_bounds(&t.content)
		.ok_or("toast bounds")?
		.intersection(&t.content.compute_bounds(&t.content).ok_or("page bounds")?)
		.ok_or("the toast is not over the page")?;
	w.activate("capture-page");
	c.wait("a capture under the toast", || w.captures.count() == before + 2)?;
	check(w.toast_visible(), || "no toast for the new capture".into())?;
	w.activate("hide-toast");
	c.h.pump(300);
	let without = t.capture_page().ok_or("no picture")?;
	let with = w.captures.texture(before + 1).ok_or("no capture")?;
	let stride = with.width() as usize * 4;
	let mut argb = vec![0; stride * with.height() as usize];
	with.download(&mut argb, stride);
	let bd = usize::from(nspire_desktop::model::capture::BORDER);
	let (x0, y0) = (over.x().max(0.0) as usize, over.y().max(0.0) as usize);
	let (x1, y1) = ((over.x() + over.width()) as usize, (over.y() + over.height()) as usize);
	let differ = (y0..y1.min(usize::from(without.height)))
		.flat_map(|y| (x0..x1.min(usize::from(without.width))).map(move |x| (x, y)))
		.filter(|&(x, y)| {
			let a = (y + bd) * stride + (x + bd) * 4;
			let b = (y * usize::from(without.width) + x) * 3;
			// gdk's download format is cairo's ARGB32: B, G, R, A in memory.
			[argb[a + 2], argb[a + 1], argb[a]] != without.rgb[b..b + 3]
		})
		.count();
	check(differ == 0, || format!("{differ} pixels of the toast in the capture"))?;
	w.activate_with("preview", "handheld");
	c.h.pump(300);
	let texture = w.win.clipboard().formats();
	check(texture.contains_type(gtk::gdk::Texture::static_type()), || {
		format!("clipboard {texture}")
	})?;
	let img = w.captures.texture(before).ok_or("no capture")?;
	check((img.width(), img.height()) == (320 + b, 217 + b), || {
		format!("{} × {}, page {:?}", img.width(), img.height(), page_bounds(&t))
	})?;
	zoom("fit")?;
	calc_type(c, "6*7", false)?;
	// Straight after typing, before the page is laid out again.
	w.activate("capture-page");
	c.wait("third capture", || w.captures.count() == before + 3)
		.map_err(|e| {
			format!(
				"{e}: count {} of {before}, picture {}, page {:?}, mapped {}",
				w.captures.count(),
				t.capture_page().is_some(),
				page_bounds(&t),
				t.root.is_mapped()
			)
		})?;
	let img = w.captures.texture(before + 2).ok_or("no capture")?;
	let page = page_bounds(&t).ok_or("page bounds")?;
	check(
		(img.width() - b - page.0).abs() <= 1 && (img.height() - b - page.1).abs() <= 1,
		|| format!("{} × {} for a page of {page:?}", img.width(), img.height()),
	)?;
	img.save_to_png(c.h.shots.join("frame-capture-page.png"))
		.map_err(|e| e.to_string())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	check(open > 0 || !w.action_enabled("capture-page"), || {
		"Capture Page without a document".into()
	})?;
	Ok(())
}

pub(super) fn frame_print(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "6*7", false)?;
	w.activate("insert-page");
	c.wait("page 1.2", || t.page().page == 1)?;
	w.activate("insert-notes");
	c.wait("Notes page", || t.notes_view().is_some())?;
	// Typed straight before Insert ▸ Page, inside the Notes view's store delay: kept.
	t.notes_view().ok_or("notes")?.buffer().insert_at_cursor("Paper");
	w.activate("insert-page");
	c.wait("page 1.3", || t.page().page == 2)?;
	let notes = |t: &DocTab| {
		t.notes_view().map(|v| {
			let b = v.buffer();
			b.text(&b.start_iter(), &b.end_iter(), false).to_string()
		})
	};
	w.activate("prev-page");
	c.wait("page 1.2", || t.page().page == 1)?;
	check(notes(&t).as_deref() == Some("Paper"), || {
		format!("Notes {:?}", notes(&t))
	})?;
	w.activate("next-page");
	c.wait("page 1.3", || t.page().page == 2)?;
	w.activate("insert-graphs");
	w.activate("insert-page");
	c.wait("page 1.4", || t.page().page == 3)?;
	w.activate("insert-python");
	let (dlg, _) = c.h.dialog("New", 10)?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("ink");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("Python editor", || t.python_view().is_some())?;
	t.python_view()
		.ok_or("python")?
		.buffer()
		.set_text("print('ink', 2 * 3)\n");
	for _ in 0..3 {
		w.activate("prev-page");
	}
	c.wait("page 1.1", || t.page().page == 0)?;
	check(w.action_enabled("print"), || "Print disabled".into())?;
	// White paper and dark text in a dark theme too.
	let settings = gtk::Settings::default().ok_or("no settings")?;
	let light = !settings.is_gtk_application_prefer_dark_theme();
	settings.set_gtk_application_prefer_dark_theme(true);
	// The capture popup lies over the page; Print hides it first.
	w.activate("capture-page");
	c.wait("the capture popup", || w.toast_visible())?;
	let got = std::rc::Rc::new(std::cell::RefCell::new(None));
	let (g, t2) = (got.clone(), t.clone());
	glib::spawn_future_local(async move {
		let sheets = nspire_desktop::ui::print::sheets(&t2).await;
		*g.borrow_mut() = Some(sheets.into_iter().map(|(_, s)| s).collect::<Vec<_>>());
	});
	c.wait("sheets", || got.borrow().is_some())?;
	check(!w.toast_visible(), || "the capture popup over the printed pages".into())?;
	let sheets = got.borrow_mut().take().unwrap_or_default();
	// The page on screen follows the theme again.
	c.h.pump(300);
	let live = t.capture_page();
	settings.set_gtk_application_prefer_dark_theme(!light);
	let luma = |s: &nspire_link::Screenshot, x: usize, y: usize| {
		let i = (y * usize::from(s.width) + x) * 3;
		s.rgb[i..i + 3].iter().map(|&v| u32::from(v)).sum::<u32>() / 3
	};
	for (n, s) in sheets.iter().enumerate() {
		let png = gtk::gdk::MemoryTexture::new(
			i32::from(s.width),
			i32::from(s.height),
			gtk::gdk::MemoryFormat::R8g8b8,
			&glib::Bytes::from(&s.rgb),
			usize::from(s.width) * 3,
		);
		png.save_to_png(c.h.shots.join(format!("frame-print-sheet-{n}.png")))
			.map_err(|e| e.to_string())?;
	}
	let ink = |s: &nspire_link::Screenshot| {
		(0..usize::from(s.height))
			.flat_map(|y| (0..usize::from(s.width)).map(move |x| (x, y)))
			.filter(|&(x, y)| luma(s, x, y) < 100)
			.count()
	};
	// Graphs places its axis marks after the first layout: none is left in the top left corner.
	let corner = sheets.get(2).map(|s| {
		(0..8)
			.flat_map(|y| (0..8).map(move |x| (x, y)))
			.filter(|&(x, y)| luma(s, x + 4, y + 4) < 100)
			.count()
	});
	check(corner == Some(0), || {
		format!("{corner:?} dark pixels in the Graphs sheet's corner")
	})?;
	// Share of the pixels in percent whose luma passes `f`.
	let share = |s: &nspire_link::Screenshot, f: &dyn Fn(u32) -> bool| {
		let all = usize::from(s.width) * usize::from(s.height);
		let n = (0..usize::from(s.height))
			.flat_map(|y| (0..usize::from(s.width)).map(move |x| (x, y)))
			.filter(|&(x, y)| f(luma(s, x, y)))
			.count();
		n * 100 / all.max(1)
	};
	// Mostly paper; 42, the Notes text, the axes and the program: dark ink.
	let seen: Vec<_> = sheets.iter().map(|s| (share(s, &|l| l > 245), ink(s))).collect();
	check(
		seen.len() == 4 && seen.iter().all(|&(paper, dark)| paper > 50 && dark > 20),
		|| format!("paper % and dark pixels of each sheet: {seen:?}"),
	)?;
	check(t.page().page == 0, || format!("left on {:?}", t.page()))?;
	let live = live.ok_or("no picture of the page")?;
	let dark = share(&live, &|l| l < 128);
	check(dark > 50, || format!("page on screen {dark} % dark"))?;
	// The dialog's Print to File, without the dialog: one sheet per page, back on the page shown before.
	let pdf = c.h.shots.join("frame-print.pdf");
	let _ = std::fs::remove_file(&pdf);
	let done = std::rc::Rc::new(std::cell::Cell::new(None));
	let (d, w2, t2, p) = (done.clone(), w.clone(), t.clone(), pdf.clone());
	glib::spawn_future_local(async move {
		d.set(Some(nspire_desktop::ui::print::print(w2, t2, Some(p)).await));
	});
	c.wait("printed", || done.get().is_some())?;
	check(done.get() == Some(4), || format!("{:?} sheets", done.get()))?;
	check(t.page().page == 0, || format!("left on {:?}", t.page()))?;
	let size = std::fs::metadata(&pdf).map_err(|e| e.to_string())?.len();
	check(size > 1000, || format!("PDF of {size} bytes"))?;
	// Its Preview, with a stand-in for the viewer: a PDF of the pages that are asked for, and the app goes on.
	let op = gtk::PrintOperation::new();
	op.set_n_pages(4);
	let settings = gtk::PrintSettings::new();
	settings.set_print_pages(gtk::PrintPages::Ranges);
	settings.set_page_ranges(&[gtk::PageRange::new(1, 2)]);
	op.set_print_settings(Some(&settings));
	let drawn = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
	let d = drawn.clone();
	op.connect_draw_page(move |_, ctx, n| {
		d.borrow_mut().push(n);
		let _ = ctx.cairo_context().paint();
	});
	let shown = std::rc::Rc::new(std::cell::Cell::new(None));
	let s = shown.clone();
	nspire_desktop::ui::print::preview_as_pdf(&op, w.win.upcast_ref(), move |_, file| {
		let pdf = file.path().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
		s.set(Some(
			pdf.starts_with(b"%PDF") && pdf.trim_ascii_end().ends_with(b"%%EOF"),
		));
		let _ = file.delete(None::<&gio::Cancellable>);
	});
	op.run(gtk::PrintOperationAction::Preview, Some(&w.win))
		.map_err(|e| e.to_string())?;
	c.wait("the preview", || shown.get().is_some())?;
	check(shown.get() == Some(true) && *drawn.borrow() == [1, 2], || {
		format!("a whole PDF: {:?}, pages {drawn:?}", shown.get())
	})?;
	// The dialog itself is not opened: GTK 4.22 shows it through the desktop portal, outside the test display.
	check(
		w.win
			.application()
			.is_some_and(|a| a.accels_for_action("win.print") == ["<Control>p"]),
		|| "Print is not on Ctrl+P".into(),
	)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	check(open > 0 || !w.action_enabled("print"), || {
		"Print without a document".into()
	})?;
	Ok(())
}

/// The label of the menu bar item that runs `action`.
fn menu_label(c: &Ctx, action: &str) -> Option<String> {
	fn find(m: &gio::MenuModel, action: &str) -> Option<String> {
		let text = |i, key| {
			m.item_attribute_value(i, key, Some(glib::VariantTy::STRING))
				.and_then(|v| v.get::<String>())
		};
		(0..m.n_items()).find_map(|i| {
			if text(i, "action").as_deref() == Some(action) {
				return text(i, "label");
			}
			["section", "submenu"]
				.iter()
				.find_map(|link| m.item_link(i, link).and_then(|l| find(&l, action)))
		})
	}
	let bar = find_type(c.w.win.upcast_ref(), "GtkPopoverMenuBar")?
		.downcast::<gtk::PopoverMenuBar>()
		.ok()?;
	find(&bar.menu_model()?, action)
}

/// The widget of type `T` with tooltip `tip` below `w`.
fn find_tooltip<T: IsA<gtk::Widget>>(w: &gtk::Widget, tip: &str) -> Option<T> {
	if let Some(b) = w.downcast_ref::<T>()
		&& b.tooltip_text().as_deref() == Some(tip)
	{
		return Some(b.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(b) = find_tooltip(&ch, tip) {
			return Some(b);
		}
		c = ch.next_sibling();
	}
	None
}

/// The item labels of the menu a toolbar or tab strip button with tooltip `tip` opens, sections flattened.
fn button_menu(c: &Ctx, tip: &str) -> Vec<String> {
	fn labels(m: &gio::MenuModel, out: &mut Vec<String>) {
		for i in 0..m.n_items() {
			match m.item_link(i, "section") {
				Some(s) => labels(&s, out),
				None => out.extend(
					m.item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
						.and_then(|v| v.get::<String>()),
				),
			}
		}
	}
	let mut out = Vec::new();
	if let Some(m) = find_tooltip::<gtk::MenuButton>(c.w.win.upcast_ref(), tip).and_then(|b| b.menu_model()) {
		labels(&m, &mut out);
	}
	out
}

pub(super) fn frame_tiles(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	// The toolbar's New and Document Preview drop-downs, as TI's.
	let new = button_menu(c, "New document");
	check(
		new.len() == 2 && new.iter().all(|l| l.starts_with("New TI-Nspire")),
		|| format!("{new:?}"),
	)?;
	let preview = button_menu(c, "Select document preview.");
	check(preview == ["Handheld", "Computer"], || format!("{preview:?}"))?;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("first document", || w.document_titles().len() == open + 1)?;
	let first = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || first.calc_view().is_some())?;
	w.activate("new-handheld");
	c.wait("second document", || w.document_titles().len() == open + 2)?;
	let second = tab(c)?;
	w.activate("insert-notes");
	c.wait("Notes", || second.notes_view().is_some())?;
	// The ≡ at the right end of the document tabs lists the open documents.
	let list = button_menu(c, "Show List");
	check(list.len() == w.document_titles().len(), || format!("{list:?}"))?;
	let label = || menu_label(c, "win.tiles");
	check(label().as_deref() == Some("Show Documents in Tiles"), || {
		format!("{:?}", label())
	})?;
	// Window ▸ Show Documents in Tiles: each document live in a tile, the current one framed; Zoom greyed.
	w.activate("tiles");
	c.wait("tiles", || {
		w.tiled() && first.root.is_mapped() && second.root.is_mapped()
	})?;
	check(label().as_deref() == Some("Show Documents in Tabs"), || {
		format!("{:?}", label())
	})?;
	check(!w.action_enabled("zoom"), || "Zoom enabled in tiles".into())?;
	let framed = |t: &DocTab| t.root.parent().is_some_and(|p| p.has_css_class("current"));
	check(framed(&second) && !framed(&first), || {
		"the second tile is not the framed one".into()
	})?;
	c.h.pump(300);
	c.h.shot("frame-tiles.png")?;
	// A click in the first tile makes its document current; typing and Insert ▸ Page go there.
	focus_main(c)?;
	let entry = first.calc_view().ok_or("no Calculator")?.entry.clone();
	let pt = entry
		.compute_point(&w.win, &gtk::graphene::Point::new(10.0, 5.0))
		.ok_or("entry position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"])?;
	c.wait("first current", || {
		w.current_tab().as_ref() == Some(&first) && framed(&first)
	})?;
	c.h.xdotool(&["type", "--delay", "20", "2+3"])?;
	c.wait("typed into the first", || entry.text() == "2+3")?;
	w.activate("insert-page");
	c.wait("page 1.2 of the first", || first.page().page == 1)?;
	check(second.page().page == 0, || format!("second on {:?}", second.page()))?;
	// A tile's × closes its document, asking about the change first.
	let tile = second.root.parent().ok_or("no tile")?;
	find_tooltip::<gtk::Button>(&tile, "Close")
		.ok_or("no Close")?
		.emit_clicked();
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open + 1)?;
	check(w.tiled(), || "the tiles went with the document".into())?;
	// Back to tabs on the current document, its page in its tab.
	w.activate("tiles");
	c.wait("tabs", || !w.tiled())?;
	check(
		w.current_tab().as_ref() == Some(&first) && first.root.parent().as_ref() == Some(first.holder.upcast_ref()),
		|| "the first document is not back in its tab".into(),
	)?;
	check(w.action_enabled("zoom"), || "Zoom disabled in tabs".into())?;
	check(label().as_deref() == Some("Show Documents in Tiles"), || {
		format!("{:?}", label())
	})?;
	// Closing the last tile goes back to the tabs, where the Handheld page is.
	w.activate("tiles");
	c.wait("tiles again", || w.tiled())?;
	let tile = first.root.parent().ok_or("no tile")?;
	find_tooltip::<gtk::Button>(&tile, "Close")
		.ok_or("no Close")?
		.emit_clicked();
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	if open == 0 {
		check(!w.tiled() && !w.action_enabled("tiles"), || {
			"tiles with no document".into()
		})?;
	}
	w.set_tiles(false);
	Ok(())
}

pub(super) fn frame_select_app(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "6*7", false)?;
	focus_main(c)?;
	check(w.action_enabled("select-app"), || "Select Application disabled".into())?;
	// Ctrl+K marks the application; a key other than Ctrl+C ends that.
	c.h.xdotool(&["key", "ctrl+k"])?;
	c.wait("selected", || t.app_selected())?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("unselected", || !t.app_selected())?;
	// Ctrl+Tab moves to another application, so the mark goes.
	c.h.xdotool(&["key", "ctrl+k"])?;
	c.wait("selected", || t.app_selected())?;
	c.h.xdotool(&["key", "ctrl+Tab"])?;
	c.wait("unselected by Ctrl+Tab", || !t.app_selected())?;
	c.h.xdotool(&["key", "ctrl+k"])?;
	c.wait("selected again", || t.app_selected())?;
	c.h.pump(200);
	c.h.shot("frame-select-app.png")?;
	c.h.xdotool(&["key", "ctrl+c"])?;
	c.h.pump(200);
	// Ctrl+I, then Ctrl+V on the empty page: the same Calculator, history included.
	c.h.xdotool(&["key", "ctrl+i"])?;
	c.wait("page 1.2", || t.page().page == 1 && t.pane_count() == 0)?;
	c.h.xdotool(&["key", "ctrl+v"])?;
	c.wait("pasted", || t.calc_view().is_some())?;
	let xml = |page| {
		t.doc
			.borrow()
			.pane(nspire_doc::PaneId {
				problem: 0,
				page,
				pane: 0,
			})
			.map(|p| p.element().to_xml())
			.unwrap_or_default()
	};
	check(xml(1).contains("6*7") && xml(1) == xml(0), || {
		format!("{} vs {}", xml(1), xml(0))
	})?;
	// Ctrl+V on a page with an application is the view's own paste.
	c.h.xdotool(&["key", "ctrl+v"])?;
	c.h.pump(200);
	check(t.pane_count() == 1, || format!("{} applications", t.pane_count()))?;
	w.activate("undo");
	c.wait("paste undone", || t.pane_count() == 0)?;
	// Edit ▸ Copy and Paste do the same as the keys.
	w.activate("prev-page");
	c.wait("page 1.1", || t.page().page == 0)?;
	t.select_app();
	check(w.action_enabled("copy"), || {
		"Copy disabled after Select Application".into()
	})?;
	w.activate("copy");
	w.activate("next-page");
	c.wait("page 1.2 again", || t.page().page == 1)?;
	check(w.action_enabled("paste"), || "Paste disabled on the empty page".into())?;
	w.activate("paste");
	c.wait("pasted from the menu", || t.pane_count() == 1 && xml(1) == xml(0))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// The smallest main window fits half of a 1920 px screen: the status bar's empty part under the sidebar gives way.
pub(super) fn frame_narrow_window(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("document", || w.document_titles().len() == open + 1)?;
	let before = (w.win.default_width(), w.win.default_height());
	w.win.set_default_size(1, 1);
	c.h.pump(400);
	let width = w.win.width();
	c.h.shot("frame-narrow-window.png")?;
	w.win.set_default_size(before.0, before.1);
	c.h.pump(200);
	check(width <= 960, || format!("the smallest window is {width} px wide"))?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

pub(super) fn frame_copyright(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	// A document with one copyright entry, as TI writes them.
	let new = nspire_doc::Document::new(nspire_doc::NewApp::Notes);
	let mut pkg = nspire_tns::Package::read(&new.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?><doc ver=\"1.0\"><settings><ddig>7</ddig></settings>\
		<rights><copyright><author>A. Teacher</author><year>2024</year><owner></owner><comments></comments>\
		</copyright></rights><nps>1</nps></doc>";
	pkg.entries[0] = nspire_tns::RawEntry::new_xml("Document.xml", xml, None).map_err(|e| e.to_string())?;
	let path = c.docs.join("frame-rights.tns");
	std::fs::write(&path, pkg.write().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	w.activate("copyright");
	let (_, text) = c.h.dialog("Copyright Information", 20)?;
	c.h.shot("frame-copyright.png")?;
	for want in ["A. Teacher", "2024"] {
		check(text.contains(want), || format!("no {want:?} in {text}"))?;
	}
	check(!text.contains("Owner"), || "an empty field shows".into())?;
	c.h.answer("Copyright Information", "Close")?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())?;
	// Without a record the item is grey.
	w.activate("new-handheld");
	c.wait("new", || w.document_titles().len() == open + 1)?;
	let on = || w.win.lookup_action("copyright").is_some_and(|a| a.is_enabled());
	c.wait("the item grey", || !on())?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

pub(super) fn frame_status_zoom(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let state = |name: &str| {
		w.win
			.lookup_action(name)
			.and_then(|a| a.state())
			.map(|s| s.print(false).to_string())
			.unwrap_or_default()
	};
	w.activate_with("zoom", "fit");
	c.h.pump(300);
	let fit = t.zoom_shown().ok_or("no zoom")?;
	check(state("zoom-fit") == "true", || state("zoom-fit"))?;
	// − from Fit: the multiple of 10 below; + again from there.
	w.activate("zoom-out");
	c.wait("zoom out", || t.zoom_shown() == Some((fit - 1) / 10 * 10))?;
	check(state("zoom-fit") == "false", || state("zoom-fit"))?;
	w.activate("zoom-in");
	c.wait("zoom in", || t.zoom_shown() == Some((fit - 1) / 10 * 10 + 10))?;
	// The fit toggle: back to Fit, then off again at the zoom shown.
	w.activate("zoom-fit");
	c.wait("fit", || state("zoom") == "'fit'")?;
	c.h.pump(300);
	let shown = t.zoom_shown().ok_or("no zoom")?;
	w.activate("zoom-fit");
	c.wait("fixed", || state("zoom") == format!("'{shown}'"))?;
	// The Zoom field takes a typed percent on Enter, kept within the list's range; other text changes nothing.
	let field = tip_entry(w.win.upcast_ref(), "Zoom").ok_or("Zoom field")?;
	for (typed, zoom) in [("333%", "333"), (" 9000 ", "500"), ("big", "500")] {
		field.set_text(typed);
		field.emit_activate();
		c.wait(&format!("zoom typed {typed:?}"), || {
			state("zoom") == format!("'{zoom}'") && field.text() == format!("{zoom}%")
		})?;
	}
	// The same with the keyboard: click into the field, type, Return.
	focus_main(c)?;
	let pt = field
		.compute_point(&w.win, &gtk::graphene::Point::new(10.0, 5.0))
		.ok_or("Zoom field position")?;
	c.h.xdotool(&[
		"mousemove",
		&pt.x().round().to_string(),
		&pt.y().round().to_string(),
		"click",
		"1",
	])?;
	c.wait("the Zoom field focused", || field.focus_child().is_some())?;
	c.h.xdotool(&["key", "ctrl+a"])?;
	c.h.xdotool(&["type", "--delay", "30", "250"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("zoom typed with keys", || {
		state("zoom") == "'250'" && field.text() == "250%"
	})?;
	w.activate_with("zoom", "fit");
	// The status bar's Settings opens the document settings on a double-click only, as TI's.
	focus_main(c)?;
	let settings = find_named(w.win.upcast_ref(), "status-settings").ok_or("Settings")?;
	let pt = settings
		.compute_point(&w.win, &gtk::graphene::Point::new(5.0, 5.0))
		.ok_or("Settings position")?;
	let (x, y) = (pt.x().round().to_string(), pt.y().round().to_string());
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	c.h.pump(600);
	check(c.h.window("Document Settings").is_none(), || {
		"one click opened the settings".into()
	})?;
	c.h.xdotool(&["mousemove", &x, &y, "click", "--repeat", "2", "--delay", "80", "1"])?;
	c.h.pump(300);
	c.h.shot("frame-status-settings.png")?;
	c.h.answer("Document Settings", "Cancel")?;
	// Boldness: Computer preview only, stored in the document.
	check(!w.action_enabled("boldness-up"), || {
		"Boldness enabled in the Handheld preview".into()
	})?;
	w.activate_with("preview", "computer");
	c.wait("computer", || w.action_enabled("boldness-up"))?;
	check(!w.action_enabled("zoom-in"), || {
		"Zoom enabled in the Computer preview".into()
	})?;
	let before = t.boldness();
	w.activate("boldness-up");
	c.wait("bolder", || t.boldness() == step(before))?;
	c.h.pump(200);
	c.h.shot("frame-status-boldness.png")?;
	w.activate("undo");
	c.wait("undone", || t.boldness() == before)?;
	let field = tip_entry(w.win.upcast_ref(), "Boldness").ok_or("Boldness field")?;
	field.set_text("175");
	field.emit_activate();
	c.wait("typed boldness", || t.boldness() == 175 && field.text() == "175%")?;
	// The handheld's keys: Ctrl+Esc undoes, Shift+Esc redoes.
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+Escape"])?;
	c.wait("Ctrl+Esc undid", || t.boldness() == before)?;
	c.h.xdotool(&["key", "shift+Escape"])?;
	c.wait("Shift+Esc redid", || t.boldness() == 175)?;
	w.activate("undo");
	c.wait("undone", || t.boldness() == before)?;
	w.activate_with("preview", "handheld");
	w.activate("close-document");
	if c.h.window("Save Document").is_some() {
		c.h.answer("Save Document", "No")?;
	}
	c.wait("closed", || w.document_titles().len() == open)
}

fn step(b: u32) -> u32 {
	(b / 10 + 1) * 10
}

/// Ctrl+V in the free pane of a split page pastes the copied application there.
pub(super) fn frame_paste_app_in_pane(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	t.select_app();
	w.activate("copy");
	w.activate("layout-left-right");
	c.h.pump(300);
	check(t.pane_count() == 1, || format!("{} applications", t.pane_count()))?;
	// The free pane's first button takes the focus, as a click into it gives.
	fn add_app(w: &gtk::Widget) -> Option<gtk::Widget> {
		if w.has_css_class("add-app") {
			return Some(w.clone());
		}
		let mut c = w.first_child();
		while let Some(ch) = c {
			if let Some(b) = add_app(&ch) {
				return Some(b);
			}
			c = ch.next_sibling();
		}
		None
	}
	let free = add_app(t.root.upcast_ref()).ok_or("no free pane")?;
	focus_main(c)?;
	free.grab_focus();
	c.h.xdotool(&["key", "ctrl+v"])?;
	c.wait("pasted into the free pane", || t.pane_count() == 2)?;
	let kinds: Vec<_> = {
		let d = t.doc.borrow();
		d.problem(0)
			.and_then(|p| p.page(0))
			.map(|g| g.panes().map(|p| p.kind()).collect())
			.unwrap_or_default()
	};
	check(
		kinds == [nspire_doc::AppKind::Calculator, nspire_doc::AppKind::Calculator],
		|| format!("{kinds:?}"),
	)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

fn find_class(w: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
	if w.has_css_class(class) {
		return Some(w.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(f) = find_class(&ch, class) {
			return Some(f);
		}
		c = ch.next_sibling();
	}
	None
}

/// Unplug the handheld while a row of its list has the focus. GTK 4.22 freed the row, then the pane's selectable
/// "No handheld" text took the focus and read the freed row: a crash.
pub fn frame_unplug_focused_row(c: &Ctx) -> Result<(), String> {
	let (w, p) = (&c.w, &c.w.handheld);
	if w.selected_handheld().is_none() {
		c.connect()?;
	}
	w.show_toolbox("explorer");
	c.go(p, c.handheld_root())?;
	w.set_active(Side::Handheld);
	p.view.grab_focus();
	let focused = || {
		p.view
			.root()
			.and_then(|r| r.focus())
			.is_some_and(|f| f.is_ancestor(&p.view))
	};
	c.wait("a handheld row with the focus", focused)?;
	c.backend.detach(PORT);
	c.wait("unplugged", || w.selected_handheld().is_none())?;
	c.h.pump(500);
	check(p.empty_text().is_some(), || "no text in the empty pane".into())?;
	// Replugged, the list leaves the focus where the user put it meanwhile.
	let other = &w.computer;
	c.go(other, Location::Folder(Place::Computer(c.docs.clone())))?;
	other.view.grab_focus();
	c.connect()?;
	c.wait("the handheld list", || !p.rows().is_empty())?;
	c.h.pump(300);
	let focus_in = |v: &gtk::ColumnView| v.root().and_then(|r| r.focus()).is_some_and(|f| f.is_ancestor(v));
	check(focus_in(&other.view), || "the replugged list took the focus".into())?;
	// The content filter drops a focused row too.
	let mut row = find_label(other.view.upcast_ref(), "notes.txt").ok_or("notes.txt")?;
	while row.type_().name() != "GtkColumnViewRowWidget" {
		row = row.parent().ok_or("no row around notes.txt")?;
	}
	row.grab_focus();
	c.wait("notes.txt focused", || {
		row.root()
			.and_then(|r| r.focus())
			.is_some_and(|f| f == row || f.is_ancestor(&row))
	})?;
	let filter =
		|v: &str| WidgetExt::activate_action(&w.win, "win.filter", Some(&v.to_variant())).map_err(|e| e.to_string());
	filter("ti")?;
	c.h.pump(500);
	filter("all")?;
	c.wait("notes.txt back", || {
		other.rows().iter().any(|r| r.entry.name == "notes.txt")
	})
}

/// The entry under `w` whose tooltip is `tip`.
fn tip_entry(w: &gtk::Widget, tip: &str) -> Option<gtk::Entry> {
	if let Some(e) = w
		.downcast_ref::<gtk::Entry>()
		.filter(|e| e.tooltip_text().as_deref() == Some(tip))
	{
		return Some(e.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(e) = tip_entry(&ch, tip) {
			return Some(e);
		}
		c = ch.next_sibling();
	}
	None
}

/// A foreign document's image shown at 4 000 000 000 pixels (`baseWidth`, `baseHeight`): GTK allocated it a
/// negative size and drew nothing. It shows at the Notes view's cap, four text areas (1272 page units).
pub fn frame_notes_huge_image(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::{Inline, NotesEdit, Paragraph};
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let png = c.docs.join("huge.png");
	gdk::MemoryTexture::new(8, 8, gdk::MemoryFormat::R8g8b8a8, &glib::Bytes::from(&[90u8; 256]), 32)
		.save_to_png(&png)
		.map_err(|e| e.to_string())?;
	check(v.insert_image(nspire_desktop::ui::notes::load_image(&png)?), || {
		"image not inserted".into()
	})?;
	c.wait("picture", || v.pictures().len() == 1)?;
	v.flush();
	let pane = t.active_pane();
	let notes = stored_notes(&t)?;
	// The file another program wrote.
	let mut doc = Document::open(&t.doc.borrow().save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	let is_image = |i: &Inline| matches!(i, Inline::Image(_));
	let index = notes
		.paragraphs
		.iter()
		.position(|p| p.items.iter().any(is_image))
		.ok_or("no image paragraph")?;
	let mut items = notes.paragraphs[index].items.clone();
	for i in &mut items {
		if let Inline::Image(r) = i {
			*r = r.with_size(4_000_000_000, 4_000_000_000, 305.0);
		}
	}
	let paragraph = Paragraph::new(items);
	doc.apply(Edit::Notes {
		pane,
		edit: NotesEdit::SetParagraph { index, paragraph },
	})
	.map_err(|e| e.to_string())?;
	let path = c.docs.join("huge-image.tns");
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let size = || {
		t.notes_view()
			.and_then(|v| v.pictures().pop())
			.map(|p| (p.width(), p.height()))
	};
	c.wait("drawn at the cap", || size() == Some((1272, 1272)))
		.map_err(|e| format!("{e}: {:?}", size()))?;
	c.h.shot("notes-huge-image.png")?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// The Handheld page is filled again (fresh information after a transfer) while one of its buttons has the
/// keyboard focus: GTK 4.22 moved the focus to the new page's first selectable text, which read the freed button (a
/// crash).
pub fn frame_dropped_focus(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if w.selected_handheld().is_none() {
		c.connect()?;
	}
	let port = w.selected_handheld().ok_or("no handheld")?;
	let info = w.handheld_info(&port).ok_or("no handheld information")?;
	let notebook = find_type(w.win.upcast_ref(), "GtkNotebook")
		.and_downcast::<gtk::Notebook>()
		.ok_or("no work area")?;
	let shown = notebook.current_page();
	notebook.set_current_page(Some(0));
	// Only a weak reference: the old page must be freed, as it is for a user.
	let button = {
		let b = find_button(w.win.upcast_ref(), "Check for OS Update").ok_or("no button")?;
		b.grab_focus();
		b.downgrade()
	};
	let focused = || {
		let b = button.upgrade();
		GtkWindowExt::focus(&w.win).is_some_and(|f| b.is_some_and(|b| f == *b.upcast_ref::<gtk::Widget>()))
	};
	c.wait("a button of the Handheld page with the focus", focused)?;
	w.set_handheld_info(&port, info);
	c.wait("the page filled again", || button.upgrade().is_none())?;
	c.h.pump(500);
	notebook.set_current_page(shown);
	check(GtkWindowExt::focus(&w.win).is_some(), || "no focus".into())
}

/// Boldness draws the Computer preview at boldness ÷ 150, as TI lays the page out at the view's size ÷ boldness
/// and magnifies it: a new document has 150 %, the app's own size. Undo takes the drawing back too.
pub fn frame_boldness(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "12+3", false)?;
	check(t.boldness() == 150, || format!("new document at {} %", t.boldness()))?;
	w.activate_with("preview", "computer");
	// On-screen width over laid-out width: the magnification.
	let scale = || {
		let content = find_type(t.root.upcast_ref(), "NspireZoom")?.first_child()?;
		let b = content.compute_bounds(&t.root)?;
		Some(f64::from(b.width()) / f64::from(content.width()))
	};
	let at = |want: f64| move || scale().is_some_and(|s| (s - want).abs() < 0.01);
	c.wait("150 % at the app's size", at(1.0))
		.map_err(|e| format!("{e}: {:?}", scale()))?;
	c.h.shot("frame-boldness-150.png")?;
	w.activate_with("boldness", "200");
	c.wait("200 %", at(4.0 / 3.0))
		.map_err(|e| format!("{e}: {:?}", scale()))?;
	c.h.shot("frame-boldness-200.png")?;
	w.activate_with("boldness", "100");
	c.wait("100 %", at(2.0 / 3.0))
		.map_err(|e| format!("{e}: {:?}", scale()))?;
	c.h.shot("frame-boldness-100.png")?;
	w.activate("undo");
	c.wait("undone to 200 %", at(4.0 / 3.0))
		.map_err(|e| format!("{e}: {:?}", scale()))?;
	// The Handheld preview has no Boldness: Zoom draws it.
	w.activate_with("preview", "handheld");
	c.wait("Handheld preview", || t.zoom_shown().is_some())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Help ▸ Visit education.ti.com sits where TI has it, under the help items (the browser is not started here).
pub fn frame_help_menu(c: &Ctx) -> Result<(), String> {
	fn labels(m: &gio::MenuModel, out: &mut Vec<String>) {
		for i in 0..m.n_items() {
			match m.item_link(i, "section") {
				Some(s) => labels(&s, out),
				None => out.extend(
					m.item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
						.and_then(|v| v.get::<String>()),
				),
			}
		}
	}
	let bar = find_type(c.w.win.upcast_ref(), "GtkPopoverMenuBar")
		.and_then(|b| b.downcast::<gtk::PopoverMenuBar>().ok())
		.and_then(|b| b.menu_model())
		.ok_or("menu bar")?;
	let help = (0..bar.n_items())
		.find(|&i| {
			bar.item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
				.and_then(|v| v.get::<String>())
				.as_deref()
				== Some("_Help")
		})
		.and_then(|i| bar.item_link(i, "submenu"))
		.ok_or("Help menu")?;
	let mut items = Vec::new();
	labels(&help, &mut items);
	check(
		items
			.iter()
			.take(3)
			.eq(["Nspire Desktop Help", "Keyboard Shortcuts", "Visit education.ti.com"].iter()),
		|| format!("{items:?}"),
	)?;
	check(menu_label(c, "win.visit-ti").is_some(), || {
		"no win.visit-ti item".into()
	})?;
	check(c.w.action_enabled("visit-ti"), || {
		"Visit education.ti.com is off".into()
	})
}

/// The Page Sorter's problem menu as TI's (`ProblemTreeMenu`): Cut, Copy and Paste move a whole problem with its
/// variables; Delete is one undo step; a document keeps its last problem.
pub fn frame_problem_menu(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	let (_, r) = calc_type(c, "a:=5", false)?;
	check(r == "5", || r.clone())?;
	w.show_toolbox("sorter");
	c.h.pump(300);
	let problems = || t.doc.borrow().problem_count();
	check(
		w.action_enabled("copy-problem") && !w.action_enabled("cut-problem") && !w.action_enabled("delete-problem"),
		|| "one problem: Copy only".into(),
	)?;
	focus_main(c)?;
	let row = find_named(w.sorter.upcast_ref(), "problem:0").ok_or("no problem row")?;
	let pt = row
		.compute_point(&w.win, &gtk::graphene::Point::new(40.0, 8.0))
		.ok_or("row position")?;
	c.h.xdotool(&[
		"mousemove",
		&pt.x().round().to_string(),
		&pt.y().round().to_string(),
		"click",
		"3",
	])?;
	let items = || {
		find_named(w.sorter.upcast_ref(), "problem:0")
			.and_then(|r| find_type(&r, "GtkPopoverMenu"))
			.filter(gtk::Widget::is_visible)
			.map(|p| texts(&p))
			.unwrap_or_default()
	};
	c.wait("the problem menu", || !items().is_empty())?;
	c.h.shot("frame-problem-menu.png")?;
	let shown: Vec<String> = items().into_iter().filter(|s| !s.starts_with("Ctrl")).collect();
	check(
		shown == ["Cut", "Copy", "Paste", "Page", "Problem", "Rename", "Delete"],
		|| format!("{shown:?}"),
	)?;
	// Copy from the menu; the menu leaves its row once closed (no row finalized with a menu inside).
	let copy = find_named(w.sorter.upcast_ref(), "problem:0")
		.and_then(|r| find_type(&r, "GtkPopoverMenu"))
		.and_then(|p| super::find_label(&p, "Copy"))
		.and_then(|l| l.ancestor(glib::Type::from_name("GtkModelButton")?))
		.ok_or("no Copy item")?;
	check(copy.activate(), || "Copy does not activate".into())?;
	c.wait("copied", || w.action_enabled("paste-page"))?;
	c.wait("menu gone", || {
		find_named(w.sorter.upcast_ref(), "problem:0").is_some_and(|r| find_type(&r, "GtkPopoverMenu").is_none())
	})?;
	// Paste: problem 2 after problem 1, with its page and variable.
	w.activate("paste-page");
	c.wait("problem 2", || problems() == 2 && t.page().problem == 1)?;
	check(
		t.doc
			.borrow()
			.problem(1)
			.is_ok_and(|p| p.page_count() == 1 && p.variable("a").is_some()),
		|| "problem 2 lacks its page or variable a".into(),
	)?;
	c.wait("its row", || find_named(w.sorter.upcast_ref(), "problem:1").is_some())?;
	check(w.action_enabled("delete-problem"), || {
		"Delete off with two problems".into()
	})?;
	// Cut keeps the problem for Paste.
	w.activate("cut-problem");
	c.wait("cut", || problems() == 1)?;
	w.activate("paste-page");
	c.wait("pasted again", || problems() == 2)?;
	w.activate("delete-problem");
	c.wait("deleted", || problems() == 1)?;
	w.activate("undo");
	c.wait("undone", || problems() == 2)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Save to Handheld lists a handheld's folder with TI's four columns: Name, Size, Type (`Folder` or `File`) and
/// Date Modified as TI writes it.
pub fn frame_save_to_handheld_columns(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if w.selected_handheld().is_none() {
		c.connect()?;
	}
	// A handheld whose clock was set: its files carry calendar dates (2026-12-12, 19:35:12 UTC).
	c.sim().set_timestamps(nspire_sim::Timestamps::Calendar(1_797_104_112));
	c.sim()
		.add_file("/frame-dates/dated.tns", b"x")
		.map_err(|e| format!("add_file: {e}"))?;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	w.activate("insert-notes");
	c.wait("Notes", || tab(c).is_ok_and(|t| t.notes_view().is_some()))?;
	w.activate("save-to-handheld");
	let (dlg, _) = c.h.dialog("Save to Handheld", 10)?;
	let view = find_type(dlg.upcast_ref(), "GtkColumnView")
		.and_downcast::<gtk::ColumnView>()
		.ok_or("no file list")?;
	let columns = view.columns();
	let titles: Vec<String> = (0..columns.n_items())
		.filter_map(|i| columns.item(i).and_downcast::<gtk::ColumnViewColumn>())
		.filter(gtk::ColumnViewColumn::is_visible)
		.filter_map(|c| c.title().map(String::from))
		.collect();
	check(titles == ["Name", "Size", "Type", "Date Modified"], || {
		format!("{titles:?}")
	})?;
	c.wait("the handheld", || view.model().is_some_and(|m| m.n_items() == 1))?;
	// Into the handheld, then into its School folder (double-clicks).
	let open_row = |name: &str| -> Result<(), String> {
		let mut at = None;
		c.wait(&format!("row {name}"), || {
			at = view.model().and_then(|m| {
				(0..m.n_items()).find(|&i| {
					m.item(i)
						.and_downcast::<glib::BoxedAnyObject>()
						.is_some_and(|b| b.borrow::<nspire_desktop::ui::Row>().entry.name == name)
				})
			});
			at.is_some()
		})?;
		view.emit_by_name::<()>("activate", &[&at.ok_or("row")?]);
		Ok(())
	};
	open_row("TI-Nspire CX II CAS")?;
	let shown = || texts(view.upcast_ref());
	c.wait("its folders", || shown().iter().any(|t| t == "Folder"))?;
	open_row("frame-dates")?;
	c.wait("its files", || shown().iter().any(|t| t == "File"))?;
	c.h.shot("frame-save-to-handheld.png")?;
	let all = shown();
	check(
		all.iter()
			.any(|t| t.contains(", 20") && (t.ends_with("\u{202f}AM") || t.ends_with("\u{202f}PM"))),
		|| format!("no date: {all:?}"),
	)?;
	find_button(dlg.upcast_ref(), "Cancel").ok_or("Cancel")?.emit_clicked();
	c.wait("dialog closed", || c.h.window("Save to Handheld").is_none())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Cancel inside a file on a slow handheld. A receive stops there, since the driver checks Cancel whenever the
/// handheld stays silent for a quarter second. A send is finished first, and the dialog says so.
pub fn frame_cancel_inside_file(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if w.selected_handheld().is_none() {
		c.connect()?;
	}
	let big: Vec<u8> = (0..96 * 1024u32).map(|i| (i * 7 % 251) as u8).collect();
	std::fs::write(c.docs.join("frame-big.tns"), &big).map_err(|e| e.to_string())?;
	let sim = c.sim();
	sim.add_file("/School/frame-big-hh.tns", &big)
		.map_err(|e| format!("add_file: {e}"))?;
	c.go(&w.handheld, c.handheld_at("/School"))?;
	c.go(&w.computer, Location::Folder(Place::Computer(c.docs.clone())))?;
	// Send: a slow handheld whose every acknowledgement comes 0.6 s late, until a while after Cancel.
	let sent = stop_inside(
		c,
		&w.computer,
		"frame-big.tns",
		Side::Handheld,
		nspire_sim::Fault::DelayAcks {
			delay: Duration::from_millis(600),
			count: 1_000_000,
		},
	);
	let kept = sim.file("/School/frame-big.tns").map(|d| d.len());
	let listed = w.handheld.generation();
	// Receive: a slow handheld whose file replies come 0.6 s late. Nothing is written on the computer.
	let received = sent.and_then(|()| {
		stop_inside(
			c,
			&w.handheld,
			"frame-big-hh.tns",
			Side::Computer,
			nspire_sim::Fault::SlowReplies {
				service: 0x4060,
				delay: Duration::from_millis(600),
				count: 1_000_000,
			},
		)
	});
	c.h.pump(300);
	// The handheld did not change, and a daemon may still be finishing the stopped read: no new listing.
	let relisted = w.handheld.generation() != listed;
	let local = c.docs.join("frame-big-hh.tns").exists();
	let _ = std::fs::remove_file(c.docs.join("frame-big.tns"));
	let _ = std::fs::remove_file(c.docs.join("frame-big-hh.tns"));
	received?;
	check(kept == Some(big.len()), || {
		format!("the handheld kept {kept:?} bytes of a canceled send")
	})?;
	check(!local, || "a stopped receive left a file on the computer".into())?;
	check(!relisted, || {
		"a stopped receive listed the handheld folder again".into()
	})
}

/// Copy `name` from `from` to the other side under `fault`, press Cancel once the file is under way, and check
/// that the transfer ends within 3 s (a send: once the handheld is fast again), a receive with TI's message.
fn stop_inside(c: &Ctx, from: &Pane, name: &str, to: Side, fault: nspire_sim::Fault) -> Result<(), String> {
	let w = &c.w;
	c.select(from, &[name])?;
	w.activate("copy");
	let sim = c.sim();
	sim.set_real_time(true);
	sim.inject(fault);
	w.set_active(to);
	w.activate("paste");
	let started = || {
		c.h.window("Copying 1 of 1")
			.and_then(|d| find_type(d.upcast_ref(), "GtkProgressBar"))
			.and_downcast::<gtk::ProgressBar>()
			.is_some_and(|b| b.fraction() > 0.0)
	};
	let r = c.wait("the file under way", started).and_then(|()| {
		let dlg = c.h.window("Copying 1 of 1").ok_or("no progress")?;
		find_button(dlg.upcast_ref(), "Cancel")
			.ok_or("no Cancel")?
			.emit_clicked();
		let mut at = std::time::Instant::now();
		let sending = to == Side::Handheld;
		let says = texts(dlg.upcast_ref()).join("\n");
		check(says.contains("This file is finished first.") == sending, || {
			says.clone()
		})?;
		if sending {
			c.h.shot("send-canceled.png")?;
			c.h.pump(600);
			sim.clear_faults();
			at = std::time::Instant::now();
		}
		c.h.wait("the transfer stopped", 5, || c.h.window("Copying 1 of 1").is_none())?;
		let took = at.elapsed();
		if !sending {
			let text = c.h.answer("Information", "OK")?;
			check(text.contains(transfer::CANCELED), || text.clone())?;
		}
		check(took < Duration::from_secs(3), || format!("stopped after {took:?}"))
	});
	sim.clear_faults();
	sim.set_real_time(false);
	r.map_err(|e| format!("{name}: {e}"))
}

/// Cancel never stops a file halfway when it replaces one: a cut-off write on the handheld would lose the old file
/// and the new one. A receive still stops inside, since the computer's file is written only after a whole read.
pub fn frame_cancel_replacing(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if w.selected_handheld().is_none() {
		c.connect()?;
	}
	let old = vec![0x11u8; 4096];
	let new: Vec<u8> = (0..48 * 1024u32).map(|i| (i * 13 % 251) as u8).collect();
	let sim = c.sim();
	std::fs::write(c.docs.join("frame-swap.tns"), &new).map_err(|e| e.to_string())?;
	sim.add_file("/School/frame-swap.tns", &old)
		.map_err(|e| format!("add_file: {e}"))?;
	std::fs::write(c.docs.join("frame-swap-hh.tns"), &old).map_err(|e| e.to_string())?;
	sim.add_file("/School/frame-swap-hh.tns", &new)
		.map_err(|e| format!("add_file: {e}"))?;
	c.go(&w.handheld, c.handheld_at("/School"))?;
	c.go(&w.computer, Location::Folder(Place::Computer(c.docs.clone())))?;
	let sent = replace_and_stop(
		c,
		&w.computer,
		"frame-swap.tns",
		Side::Handheld,
		nspire_sim::Fault::DelayAcks {
			delay: Duration::from_millis(600),
			count: 1_000_000,
		},
	);
	let on_handheld = sim.file("/School/frame-swap.tns");
	let received = sent.and_then(|()| {
		replace_and_stop(
			c,
			&w.handheld,
			"frame-swap-hh.tns",
			Side::Computer,
			nspire_sim::Fault::SlowReplies {
				service: 0x4060,
				delay: Duration::from_millis(600),
				count: 1_000_000,
			},
		)
	});
	let local = std::fs::read(c.docs.join("frame-swap-hh.tns")).ok();
	let _ = std::fs::remove_file(c.docs.join("frame-swap.tns"));
	let _ = std::fs::remove_file(c.docs.join("frame-swap-hh.tns"));
	received?;
	check(on_handheld.as_deref() == Some(&new[..]), || {
		format!(
			"the handheld holds {:?} bytes, not the whole new file",
			on_handheld.map(|d| d.len())
		)
	})?;
	check(local.as_deref() == Some(&old[..]), || {
		format!(
			"a stopped receive changed the computer's file: {:?} bytes",
			local.map(|d| d.len())
		)
	})
}

/// Copy `name` from `from` over a file of that name on the other side under `fault`, answer Yes to Replace, press
/// Cancel once the file is under way, then let the link run fast and wait for the transfer to end.
fn replace_and_stop(c: &Ctx, from: &Pane, name: &str, to: Side, fault: nspire_sim::Fault) -> Result<(), String> {
	let w = &c.w;
	c.select(from, &[name])?;
	w.activate("copy");
	let sim = c.sim();
	sim.set_real_time(true);
	w.set_active(to);
	w.activate("paste");
	let started = || {
		c.h.window("Copying 1 of 1")
			.and_then(|d| find_type(d.upcast_ref(), "GtkProgressBar"))
			.and_downcast::<gtk::ProgressBar>()
			.is_some_and(|b| b.fraction() > 0.0)
	};
	// The fault slows only the file itself, not the listing and the question before it.
	let asked = c.h.wait("the Replace question", 30, || c.h.window("Warning").is_some());
	let r = asked.and_then(|()| {
		sim.inject(fault);
		c.h.answer("Warning", "Yes")
	});
	let r = r.and_then(|q| {
		check(q.contains(&transfer::replace_question(name)), || q.clone())?;
		c.wait("the file under way", started)?;
		let dlg = c.h.window("Copying 1 of 1").ok_or("no progress")?;
		find_button(dlg.upcast_ref(), "Cancel")
			.ok_or("no Cancel")?
			.emit_clicked();
		drop(dlg);
		// Past the driver's quarter-second check, so a stoppable write would have stopped by now.
		c.h.pump(1000);
		sim.clear_faults();
		c.h.wait("the transfer ended", 60, || c.h.window("Copying 1 of 1").is_none())?;
		c.h.pump(200);
		if c.h.window("Information").is_some() {
			c.h.answer("Information", "OK")?;
		}
		Ok(())
	});
	sim.clear_faults();
	sim.set_real_time(false);
	r.map_err(|e| format!("{name}: {e}"))
}

/// Press the mouse on `d` a quarter along its length (the middle of a page's main divider is where another one
/// meets it) and move it by `(dx, dy)` pixels in ten steps, as a hand does.
fn drag_by(c: &Ctx, d: &gtk::Widget, dx: i32, dy: i32) -> Result<(), String> {
	let (w, h) = (d.width() as f32, d.height() as f32);
	let grip = if h > w {
		gtk::graphene::Point::new(w / 2.0, h / 4.0)
	} else {
		gtk::graphene::Point::new(w / 4.0, h / 2.0)
	};
	let pt = d.compute_point(&c.w.win, &grip).ok_or("divider position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
	c.h.pump(30);
	c.h.xdotool(&["mousedown", "1"])?;
	c.h.pump(30);
	for i in 1..=10 {
		let (nx, ny) = (x + dx * i / 10, y + dy * i / 10);
		c.h.xdotool(&["mousemove", &nx.to_string(), &ny.to_string()])?;
		c.h.pump(16);
	}
	c.h.pump(30);
	c.h.xdotool(&["mouseup", "1"])?;
	c.h.pump(100);
	Ok(())
}

/// Drag the divider `find` gives by `by` pixels and back. `None` when it went out and came back; otherwise what
/// went wrong. `find` runs again after each drag, since a drag may rebuild the page.
fn out_and_back(c: &Ctx, find: &dyn Fn() -> Option<gtk::Widget>, by: i32) -> Result<Option<String>, String> {
	let d = find().ok_or("no divider")?;
	let across = d.height() > d.width();
	let at = |d: &gtk::Widget| {
		d.compute_bounds(&c.w.win)
			.map_or(f32::NAN, |b| if across { b.x() } else { b.y() })
	};
	let step = |by: i32| if across { (by, 0) } else { (0, by) };
	let start = at(&d);
	let (dx, dy) = step(by);
	drag_by(c, &d, dx, dy)?;
	let d = find().ok_or("divider gone after the drag out")?;
	let out = at(&d);
	let (dx, dy) = step(-by);
	drag_by(c, &d, dx, dy)?;
	let back = at(&find().ok_or("divider gone after the drag back")?);
	let moved = (out - start).abs() > by.unsigned_abs() as f32 / 2.0;
	Ok((!moved || (back - start).abs() > 3.0).then(|| format!("{start} -> {out} -> {back}")))
}

/// The handle of the window's sidebar divider.
fn sidebar_handle(c: &Ctx) -> Option<gtk::Widget> {
	let mut ch = find_type(c.w.win.upcast_ref(), "GtkPaned")?.first_child();
	while let Some(w) = ch {
		if w.css_name() == "separator" {
			return Some(w);
		}
		ch = w.next_sibling();
	}
	None
}

/// A divider dragged out by the mouse comes back with the same drag in the other direction: the sidebar beside
/// each Documents Toolbox tab, and every divider of every split page layout, in both Document Preview sizes.
pub(super) fn frame_dividers_return(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new-handheld");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	w.activate("insert-calculator");
	c.wait("Calculator", || t.calc_view().is_some())?;
	let mut stuck = Vec::new();
	for toolbox in ["explorer", "tools", "sorter", "keypad", "utilities"] {
		w.show_toolbox(toolbox);
		c.h.pump(300);
		if let Some(e) = out_and_back(c, &|| sidebar_handle(c), 200)? {
			stuck.push(format!("sidebar beside {toolbox}: {e}"));
		}
	}
	w.show_toolbox("explorer");
	c.h.pump(300);
	// The Name column of each Content Explorer list made wider, as a drag of its edge does, and then as narrow as
	// before: the column comes back, and the sidebar never grows (the user could not drag it back).
	for (name, pane) in [("Computer", &w.computer), ("Connected Handhelds", &w.handheld)] {
		let sidebar = || sidebar_handle(c).and_then(|h| h.compute_bounds(&w.win)).map(|b| b.x());
		let edge = || {
			find_type(pane.view.upcast_ref(), "GtkColumnViewTitle")
				.and_then(|t| t.compute_bounds(&w.win))
				.map_or(f32::NAN, |b| b.x() + b.width())
		};
		let (before, start) = (sidebar(), edge());
		let fixed = pane.name_col.fixed_width();
		pane.name_col.set_fixed_width(start as i32 + 200);
		c.h.pump(300);
		let (wide, out) = (sidebar(), edge());
		pane.name_col.set_fixed_width(fixed);
		c.h.pump(300);
		let (after, back) = (sidebar(), edge());
		if (out - start).abs() < 100.0 || (back - start).abs() > 3.0 || wide != before || after != before {
			stuck.push(format!(
				"{name} Name column: {start} -> {out} -> {back}, sidebar {before:?} -> {wide:?} -> {after:?}"
			));
		}
	}
	let layouts = [
		("layout-left-right", 2),
		("layout-top-bottom", 2),
		("layout-wide-top", 3),
		("layout-wide-bottom", 3),
		("layout-tall-left", 3),
		("layout-tall-right", 3),
		("layout-four", 4),
	];
	for preview in ["handheld", "computer"] {
		w.activate_with("preview", preview);
		for (layout, panes) in layouts {
			let page = t.page().page;
			w.activate("insert-page");
			c.wait("new page", || t.page().page == page + 1)?;
			w.activate("insert-calculator");
			c.wait("Calculator", || t.pane_count() == 1)?;
			w.activate(layout);
			for n in 2..=panes {
				w.activate("insert-calculator");
				c.wait("another Calculator", || t.pane_count() == n)?;
			}
			c.h.pump(300);
			let dividers = || {
				let mut found = Vec::new();
				collect_named(t.root.upcast_ref(), "divider", &mut found);
				found
			};
			for i in 0..dividers().len() {
				let find = || dividers().get(i).cloned();
				// A quarter of the page each way: from TI's even split, both stay inside the page.
				let size = find().and_then(|d| d.parent()).map_or(0, |p| {
					if find().is_some_and(|d| d.height() > d.width()) {
						p.width()
					} else {
						p.height()
					}
				});
				for by in [size / 4, -size / 4] {
					if let Some(e) = out_and_back(c, &find, by)? {
						stuck.push(format!("{preview} {layout} divider {i} by {by}: {e}"));
					}
				}
			}
		}
	}
	w.activate_with("preview", "handheld");
	c.h.shot("frame-dividers-return.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	check(stuck.is_empty(), || {
		format!("dividers that did not come back:\n{}", stuck.join("\n"))
	})
}
