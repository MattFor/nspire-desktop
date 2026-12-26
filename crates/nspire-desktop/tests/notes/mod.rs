//! GUI cases for Notes formats, templates, comments and shapes (ui-reference 12.13, tns-format 7.1).

mod bar;
mod clipboard;
mod dark;
mod defines;
pub mod focus;
mod long;
mod older_text;
mod scroll;
mod undo;
mod wrap;

use super::*;
use nspire_doc::apps::{BLACK, Font, Inline, NO_FILL, Notes, PALETTE, SHAPES, Template, TextFormat, shape_runs};

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("editor_notes_colors", editor_notes_colors),
	("editor_notes_dark_theme", dark::editor_notes_dark_theme),
	("editor_notes_fonts", editor_notes_fonts),
	("editor_notes_templates", editor_notes_templates),
	("editor_notes_comments", editor_notes_comments),
	("editor_notes_shapes", editor_notes_shapes),
	("editor_notes_shape_formats", editor_notes_shape_formats),
	("editor_notes_reopen_results", editor_notes_reopen_results),
	("editor_notes_image_resize", editor_notes_image_resize),
	("editor_notes_hide_answer", editor_notes_hide_answer),
	("editor_notes_format_text", editor_notes_format_text),
	("editor_notes_format_bar", bar::editor_notes_format_bar),
	("editor_notes_long_page", long::editor_notes_long_page),
	("editor_notes_clipboard", clipboard::editor_notes_clipboard),
	("editor_notes_box_defines", defines::editor_notes_box_defines),
	("editor_notes_box_and_graph", defines::editor_notes_box_and_graph),
	(
		"editor_notes_answer_of_older_text",
		defines::editor_notes_answer_of_older_text,
	),
	("editor_notes_error_box", defines::editor_notes_error_box),
	("editor_notes_box_in_sight", defines::editor_notes_box_in_sight),
	("editor_notes_click_half_box", scroll::editor_notes_click_half_box),
	(
		"editor_notes_press_ends_elsewhere",
		scroll::editor_notes_press_ends_elsewhere,
	),
	("editor_notes_reader_comes_back", scroll::editor_notes_reader_comes_back),
	("editor_notes_tall_box", scroll::editor_notes_tall_box),
	(
		"editor_notes_box_without_enter",
		defines::editor_notes_box_without_enter,
	),
	("editor_notes_box_keys", defines::editor_notes_box_keys),
	("editor_notes_endless_box", defines::editor_notes_endless_box),
	("editor_notes_slow_box", defines::editor_notes_slow_box),
	("editor_notes_many_followers", defines::editor_notes_many_followers),
	("editor_notes_late_results", defines::editor_notes_late_results),
	("editor_notes_changed_box", defines::editor_notes_changed_box),
	(
		"editor_notes_box_follows_python",
		defines::editor_notes_box_follows_python,
	),
	("editor_notes_answer_defines", defines::editor_notes_answer_defines),
	(
		"editor_notes_box_with_keyboard_goes",
		focus::editor_notes_box_with_keyboard_goes,
	),
	("editor_notes_tool_after_typing", focus::editor_notes_tool_after_typing),
	("editor_notes_click_in_box", focus::editor_notes_click_in_box),
	("editor_notes_one_caret", focus::editor_notes_one_caret),
	("editor_notes_box_enter", focus::editor_notes_box_enter),
	("editor_notes_undo_caret", undo::editor_notes_undo_caret),
	("editor_notes_wrap", wrap::editor_notes_wrap),
	("editor_notes_older_text", older_text::editor_notes_older_text),
];

/// Templates ▸ Hide Answer (Q&A) and the heading's chevron: the answer goes from the page, its text stays through
/// a save and a reopen (`qah="1"`), one undo step each; the item is disabled outside a Q&A page.
fn editor_notes_hide_answer(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	check(!w.action_enabled("notes-hide-answer"), || {
		"Hide Answer on a default page".into()
	})?;
	w.activate("notes-template-qa");
	c.wait("Q&A page", || t.notes_view().and_then(|v| v.answer()).is_some())?;
	let a = t.notes_view().and_then(|v| v.answer()).ok_or("answer")?;
	a.buffer().insert_at_cursor("Because.");
	a.flush();
	let answer = |t: &DocTab| {
		stored_notes(t)
			.ok()
			.map(|n| (n.answer_hidden, n.answer.map(|a| a.plain_text()).unwrap_or_default()))
	};
	c.wait("answer stored", || answer(&t) == Some((false, "Because.".into())))?;
	check(w.action_enabled("notes-hide-answer"), || {
		"Hide Answer disabled on a Q&A page".into()
	})?;
	w.activate("notes-hide-answer");
	c.wait("answer hidden", || {
		answer(&t) == Some((true, "Because.".into())) && t.notes_view().is_some_and(|v| v.answer().is_none())
	})?;
	c.h.shot("notes-hide-answer.png")?;
	let path = c.h.home.join("hide-answer.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = w.current_tab().ok_or("tab")?;
	c.wait("still hidden", || {
		answer(&t) == Some((true, "Because.".into())) && t.notes_view().is_some_and(|v| v.answer().is_none())
	})?;
	// The chevron shows it again; Undo hides it.
	let v = t.notes_view().ok_or("notes")?;
	let chevron = find_tip(v.root.upcast_ref(), "Show Answer").ok_or("no chevron")?;
	chevron.downcast::<gtk::Button>().map_err(|_| "chevron")?.emit_clicked();
	c.wait("answer shown", || {
		t.notes_view()
			.and_then(|v| v.answer())
			.is_some_and(|a| a.text() == "Because.")
	})?;
	// The Templates menu of Document Tools has the item, sensitive on a Q&A page.
	w.show_toolbox("tools");
	let root = w.win.upcast_ref::<gtk::Widget>();
	expand_all(root);
	let item = find_label(root, "4:Hide Answer (Q&A)").ok_or("no Hide Answer in Document Tools")?;
	check(item.parent().is_some_and(|b| b.is_sensitive()), || {
		"Hide Answer insensitive".into()
	})?;
	// The label follows the answer, as TI's does.
	w.activate("notes-hide-answer");
	c.wait("Show Answer in Document Tools", || {
		expand_all(root);
		find_label(root, "4:Show Answer (Q&A)").is_some() && find_label(root, "4:Hide Answer (Q&A)").is_none()
	})?;
	w.activate("undo");
	c.wait("Hide Answer in Document Tools", || {
		expand_all(root);
		find_label(root, "4:Hide Answer (Q&A)").is_some()
	})?;
	c.h.pump(100);
	c.h.shot("notes-show-answer.png")?;
	w.activate("undo");
	c.wait("hidden again", || t.notes_view().is_some_and(|v| v.answer().is_none()))?;
	let dirty = t.dirty();
	w.activate("close-document");
	if dirty {
		c.h.answer("Save Document", "No")?;
	}
	c.wait("closed", || w.document_titles().len() == open)
}

/// A real drag from a corner of an image resizes it, from its right edge only its width (ui-reference 12.13.1); one
/// undo step each, stored as TI's `baseWidth` and `baseHeight`.
fn editor_notes_image_resize(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let png = c.docs.join("resize.png");
	let rgba: Vec<u8> = (0..64 * 48).flat_map(|i| [40, (i % 256) as u8, 200, 255]).collect();
	gdk::MemoryTexture::new(64, 48, gdk::MemoryFormat::R8g8b8a8, &glib::Bytes::from(&rgba), 256)
		.save_to_png(&png)
		.map_err(|e| e.to_string())?;
	check(v.insert_image(nspire_desktop::ui::notes::load_image(&png)?), || {
		"image not inserted".into()
	})?;
	c.wait("picture", || v.pictures().len() == 1)?;
	let shown = |t: &DocTab| {
		stored_notes(t).ok().and_then(|n| {
			n.paragraphs.iter().flat_map(|p| p.items.iter()).find_map(|i| match i {
				Inline::Image(r) => Some(r.shown_size()),
				_ => None,
			})
		})
	};
	check(shown(&t) == Some((64, 48)), || format!("{:?}", shown(&t)))?;
	// The page is laid out at 150 % of the handheld: 64 × 48 pixels take 96 × 72.
	let p = v.pictures().pop().ok_or("picture")?;
	c.wait("laid out", || (p.width(), p.height()) == (96, 72))
		.map_err(|e| format!("{e}: {}x{}", p.width(), p.height()))?;
	let drag = |p: &gtk::Picture, (x0, y0): (f64, f64), (dx, dy): (f64, f64)| -> Result<(), String> {
		let at = |x: f64, y: f64| {
			p.compute_point(&c.w.win, &gtk::graphene::Point::new(x as f32, y as f32))
				.map(|q| (q.x().round() as i32, q.y().round() as i32))
				.ok_or("image position")
		};
		let (sx, sy) = at(x0, y0)?;
		let (ex, ey) = at(x0 + dx, y0 + dy)?;
		c.h.xdotool(&["mousemove", &sx.to_string(), &sy.to_string()])?;
		c.h.pump(150);
		c.h.xdotool(&["mousedown", "1"])?;
		c.h.pump(100);
		for i in 1..=10 {
			let (x, y) = (sx + (ex - sx) * i / 10, sy + (ey - sy) * i / 10);
			c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
			c.h.pump(30);
		}
		c.h.xdotool(&["mouseup", "1"])?;
		c.h.pump(150);
		Ok(())
	};
	// The corner, 30 × 18 page units: 20 × 12 handheld pixels.
	drag(&p, (94.0, 70.0), (30.0, 18.0))?;
	let near = |got: Option<(u32, u32)>, want: (u32, u32)| {
		got.is_some_and(|(a, b)| a.abs_diff(want.0) <= 1 && b.abs_diff(want.1) <= 1)
	};
	c.wait("corner drag stored", || near(shown(&t), (84, 60)))
		.map_err(|e| format!("{e}: {:?}", shown(&t)))?;
	c.h.shot("notes-image-resize.png")?;
	// The right edge: the height stays.
	let p = t.notes_view().and_then(|v| v.pictures().pop()).ok_or("picture")?;
	let (pw, ph) = (f64::from(p.width()), f64::from(p.height()));
	let before = shown(&t).ok_or("size")?;
	drag(&p, (pw - 2.0, ph / 2.0), (-30.0, 20.0))?;
	c.wait("edge drag stored", || near(shown(&t), (before.0 - 20, before.1)))
		.map_err(|e| format!("{e}: {:?}", shown(&t)))?;
	// Past the text's right edge and to nothing: the image stays inside the text, at least 4 page units.
	let p = t.notes_view().and_then(|v| v.pictures().pop()).ok_or("picture")?;
	let (pw, ph) = (f64::from(p.width()), f64::from(p.height()));
	drag(&p, (pw - 2.0, ph - 2.0), (900.0, -400.0))?;
	let v = t.notes_view().ok_or("notes")?;
	let room = v.view.width() - v.view.left_margin() - v.view.right_margin();
	let page = |px: u32| i32::try_from(px * 3 / 2).unwrap_or(i32::MAX);
	c.wait("clamped", || {
		shown(&t).is_some_and(|(w, h)| (page(w) - room).abs() <= 4 && page(h) <= 6)
	})
	.map_err(|e| format!("{e}: {:?}, room {room}", shown(&t)))?;
	let p = t.notes_view().and_then(|v| v.pictures().pop()).ok_or("picture")?;
	check(p.width() > 0 && p.width() <= room, || {
		format!("picture {}x{}, room {room}", p.width(), p.height())
	})?;
	c.h.shot("notes-image-resize-wide.png")?;
	w.activate("undo");
	c.wait("wide drag undone", || near(shown(&t), (before.0 - 20, before.1)))
		.map_err(|e| format!("{e}: {:?}", shown(&t)))?;
	// A drag inside the image changes nothing.
	let p = t.notes_view().and_then(|v| v.pictures().pop()).ok_or("picture")?;
	let after = shown(&t);
	drag(&p, (10.0, 10.0), (20.0, 20.0))?;
	check(shown(&t) == after, || format!("{:?}", shown(&t)))?;
	w.activate("undo");
	c.wait("edge drag undone", || shown(&t) == Some(before))
		.map_err(|e| format!("{e}: {:?}", shown(&t)))?;
	// In half of the page it keeps its share of the text's width, and its shape.
	let size = || {
		let p = t.notes_view().and_then(|v| v.pictures().pop());
		p.map(|p| (p.width(), p.height())).unwrap_or_default()
	};
	let whole = size();
	t.select_layout(nspire_doc::Layout::LEFT_RIGHT);
	c.wait("smaller in half of the page", || {
		let (w, h) = size();
		w > 0 && (w * 2 - whole.0).abs() <= whole.0 / 10 && (h * 2 - whole.1).abs() <= whole.1 / 10
	})
	.map_err(|e| format!("{e}: {whole:?} {:?}", size()))?;
	c.h.shot("notes-image-half-page.png")?;
	t.select_layout(nspire_doc::Layout::SINGLE);
	c.wait("as before on the whole page", || size() == whole)
		.map_err(|e| format!("{e}: {whole:?} {:?}", size()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The handheld's round trips notes-variables and notes-attributes: a box stored as `a+1` before `a:=5` on page 1.2
/// shows `6` once the document is opened again, and a box never evaluated (`comp="1"`) shows no result. What is
/// shown is not stored: the reopened document saves unchanged.
fn editor_notes_reopen_results(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	w.activate("notes-math-box");
	v.math_boxes().pop().ok_or("no math box")?.set_text("a+1");
	text_behind(&v);
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	// Without Giac no box has a result; the reopened document must still save unchanged.
	let cas = giac("editor_notes_reopen_results");
	c.wait("a+1 stored", || !cas || v.results() == ["a+1"])?;
	v.buffer().place_cursor(&v.buffer().end_iter());
	v.insert_math_box().ok_or("no second box")?.set_text("2/3.");
	v.flush();
	t.insert_page();
	t.insert_app(NewApp::Calculator);
	c.wait("page 1.2", || t.calc_view().is_some())?;
	calc_type(c, "a:=5", false)?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Notes page again", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	c.wait("the new value, no result for the box never evaluated", || {
		!cas || v.results() == ["6"]
	})
	.map_err(|e| format!("{e}: {:?}", v.results()))?;
	let path = c.h.home.join("reopen-results.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path.clone());
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	c.wait("a+1 evaluated again on open", || !cas || v.results() == ["6"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	let copy = c.h.home.join("reopen-results-copy.tns");
	w.save_tab_to(&t, &copy)?;
	check(std::fs::read(&copy).ok() == std::fs::read(&path).ok(), || {
		"a shown result was stored".into()
	})?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// The shapes of a note as stored, in order.
fn stored_shapes(n: &Notes) -> Vec<String> {
	n.paragraphs
		.iter()
		.flat_map(|p| &p.items)
		.filter_map(|i| match i {
			Inline::Other(e) if shape_runs(e).is_some() => Some(e.to_xml()),
			_ => None,
		})
		.collect()
}

/// Bold and the size on a part of the text in a shape, by keys and for a selection of the page; Undo; TI's file with
/// a bold part stays as it is and takes a change.
fn editor_notes_shape_formats(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	activate_with(c, "notes-shape", "Triangle")?;
	c.wait("the shape has the keyboard", || {
		v.shapes().first().is_some_and(|(_, e)| e.has_focus())
	})?;
	// C is selected, made bold, and what follows it is bold too; then plain again.
	let keys = |how: &str, what: &str| c.h.xdotool(&[how, what]).map(|_| c.h.pump(80));
	keys("type", "ABC")?;
	keys("key", "shift+Left")?;
	w.activate("notes-bold");
	keys("key", "End")?;
	keys("type", "D")?;
	w.activate("notes-bold");
	keys("type", "E")?;
	let now = || {
		v.flush();
		stored_notes(&t).map(|n| stored_shapes(&n)).unwrap_or_default()
	};
	c.wait("a bold part", || {
		now().first().is_some_and(|s| {
			s.contains("np=\"3\"") && s.contains("pp0=\"2\"") && s.contains("pp1=\"4\"") && s.contains(">ABCDE<")
		})
	})?;
	c.h.shot("notes-shape-bold.png")?;
	// The whole page: every character bold, then none.
	v.view.grab_focus();
	let b = v.buffer();
	b.select_range(&b.start_iter(), &b.end_iter());
	v.toggle("bold");
	c.wait("all bold", || now().first().is_some_and(|s| s.contains("np=\"1\"")))?;
	let bold = now();
	b.select_range(&b.start_iter(), &b.end_iter());
	v.toggle("bold");
	c.wait("none bold", || {
		now().first().is_some_and(|s| s.contains("np=\"1\"")) && now() != bold
	})?;
	w.activate("undo");
	c.wait("bold again", || {
		stored_notes(&t).is_ok_and(|n| stored_shapes(&n) == bold)
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	let ti_file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../_study/notes6/run/na-shapes.tns");
	if !ti_file.exists() {
		return Ok(());
	}
	w.open_computer_document(ti_file);
	c.wait("TI's file", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let mut page = 0;
	c.wait("TI's shapes", || {
		page = (page + 1) % 8;
		t.go_to(nspire_doc::PageId { problem: 0, page });
		t.notes_view().is_some_and(|v| !v.shapes().is_empty())
	})?;
	let v = t.notes_view().ok_or("notes")?;
	let before = stored_shapes(&stored_notes(&t)?);
	c.h.shot("notes-shape-ti.png")?;
	v.buffer().place_cursor(&v.buffer().end_iter());
	v.buffer().insert_at_cursor("!");
	v.flush();
	let after = stored_shapes(&stored_notes(&t)?);
	check(before == after && before.iter().any(|s| s.contains("np=\"2\"")), || {
		format!("{before:?} became {after:?}")
	})
}

/// Insert ▸ Shape (ui-reference 12.13.1): TI's keys for an Angle store TI's leaf and Right leaves the shape; all
/// seven marks; Undo, Redo and a reopened copy; TI's own shapes stay as they are when their paragraph changes.
fn editor_notes_shapes(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	// TI's run 6: "s1 ", Insert ▸ Shape ▸ Angle, "in", Right, " out".
	c.h.xdotool(&["type", "s1 "])?;
	c.h.pump(50);
	activate_with(c, "notes-shape", "Angle")?;
	c.wait("the shape has the keyboard", || {
		v.shapes().first().is_some_and(|(k, e)| *k == 0 && e.has_focus())
	})?;
	for (how, what) in [("type", "in"), ("key", "Right"), ("type", " out")] {
		c.h.xdotool(&[how, what])?;
		c.h.pump(50);
	}
	for kind in 1..SHAPES.len() {
		v.buffer().place_cursor(&v.buffer().end_iter());
		v.insert_shape(kind).ok_or("no shape")?.set_text("in");
	}
	v.flush();
	let n = stored_notes(&t)?;
	let shapes = stored_shapes(&n);
	// A page without a formatManager names no format, as its words do.
	let ours = "<leaf name=\"1angle\" ef=\"0\">in</leaf>";
	check(shapes.first().map(String::as_str) == Some(ours), || {
		format!("{shapes:?}")
	})?;
	check(
		shapes.len() == SHAPES.len()
			&& shapes
				.iter()
				.zip(SHAPES)
				.all(|(s, (leaf, _))| s.contains(&format!("name=\"{leaf}\""))),
		|| format!("{shapes:?}"),
	)?;
	let words: String = runs(&n).into_iter().map(|(s, _)| s).collect();
	check(words == "s1  out", || words.clone())?;
	c.h.pump(100);
	c.h.shot("notes-shapes.png")?;
	keep_sample(&t, "notes-shapes")?;
	w.activate("undo");
	c.wait("shapes undone", || {
		stored_notes(&t).is_ok_and(|n| stored_shapes(&n).len() < SHAPES.len())
	})?;
	w.activate("redo");
	c.wait("shapes redone", || {
		stored_notes(&t).is_ok_and(|n| stored_shapes(&n) == shapes)
	})?;
	let path = c.docs.join("Shapes.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("shapes shown", || {
		t.notes_view().is_some_and(|v| v.shapes().len() == SHAPES.len())
	})?;
	let v = t.notes_view().ok_or("notes")?;
	check(
		v.shapes()
			.iter()
			.enumerate()
			.all(|(i, (k, e))| *k == i && e.text() == "in"),
		|| "the shapes were not reopened".into(),
	)?;
	check(stored_notes(&t).is_ok_and(|n| stored_shapes(&n) == shapes), || {
		"the shapes were not saved".into()
	})?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	// TI's file of run 6 (page 1.2: "s1 ", an Angle holding "in", " out"), where it is on this machine.
	let ti_file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../_study/notes/docs/zzobs-notes6-2.tns");
	if !ti_file.exists() {
		return Ok(());
	}
	w.open_computer_document(ti_file);
	c.wait("TI's file", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	t.go_to(nspire_doc::PageId { problem: 0, page: 1 });
	c.wait("TI's Angle", || {
		t.notes_view()
			.is_some_and(|v| v.shapes().first().is_some_and(|(k, e)| *k == 0 && e.text() == "in"))
	})?;
	let mut before = stored_shapes(&stored_notes(&t)?);
	let v = t.notes_view().ok_or("notes")?;
	v.buffer().place_cursor(&v.buffer().end_iter());
	v.buffer().insert_at_cursor("!");
	// A new shape on TI's page is TI's leaf.
	v.insert_shape(0).ok_or("no shape")?.set_text("in");
	v.flush();
	before.push("<leaf name=\"1angle\" np=\"1\" id0=\"0\" pp0=\"2\" ef=\"0\">in</leaf>".into());
	let n = stored_notes(&t)?;
	check(stored_shapes(&n) == before && n.plain_text().contains('!'), || {
		format!("{:?} became {:?}", before, stored_shapes(&n))
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The first paragraph's text runs with their formats.
fn runs(n: &Notes) -> Vec<(String, TextFormat)> {
	n.paragraphs[0]
		.items
		.iter()
		.filter_map(|i| match i {
			Inline::Text(r) => Some((r.text.clone(), n.format_of(r.format))),
			_ => None,
		})
		.collect()
}

/// The widget below `w` whose tooltip is `tip`.
fn find_tip(w: &gtk::Widget, tip: &str) -> Option<gtk::Widget> {
	if w.tooltip_text().as_deref() == Some(tip) {
		return Some(w.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(f) = find_tip(&ch, tip) {
			return Some(f);
		}
		c = ch.next_sibling();
	}
	None
}

/// The state of `win.<name>` as a string.
fn state(c: &Ctx, name: &str) -> String {
	c.w.win
		.lookup_action(name)
		.and_then(|a| a.state())
		.and_then(|s| s.get::<String>())
		.unwrap_or_default()
}

/// Text and fill colours (TI's palette names) from the colour actions the format bar and Edit ▸ Color run: the
/// stored format entries, the drawing, the checked colour, a format added on top, Undo, Redo and a reopened copy.
fn editor_notes_colors(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	let b = v.buffer();
	b.insert_at_cursor("navy fill plain");
	v.flush();
	check(
		w.action_enabled("notes-text-color") && w.action_enabled("notes-fill-color"),
		|| "colours disabled on a Notes page".into(),
	)?;
	let navy = PALETTE[0].2;
	let yellow = PALETTE[8].1;
	b.select_range(&b.iter_at_offset(0), &b.iter_at_offset(4));
	activate_with(c, "notes-text-color", "Navy")?;
	b.select_range(&b.iter_at_offset(5), &b.iter_at_offset(9));
	activate_with(c, "notes-fill-color", "Yellow")?;
	// Black on default text is the default format: nothing to store.
	b.select_range(&b.iter_at_offset(10), &b.iter_at_offset(15));
	activate_with(c, "notes-text-color", "Black")?;
	// Bold on coloured text keeps the colour.
	b.select_range(&b.iter_at_offset(0), &b.iter_at_offset(2));
	w.activate("notes-bold");
	v.flush();
	let colored = |n: &Notes| -> Vec<(String, bool, u32, u32)> {
		runs(n).into_iter().map(|(s, f)| (s, f.bold, f.color, f.fill)).collect()
	};
	let want = vec![
		("na".to_owned(), true, navy, NO_FILL),
		("vy".to_owned(), false, navy, NO_FILL),
		(" ".to_owned(), false, BLACK, NO_FILL),
		("fill".to_owned(), false, BLACK, yellow),
		(" plain".to_owned(), false, BLACK, NO_FILL),
	];
	let n = stored_notes(&t)?;
	check(colored(&n) == want, || format!("{:?}", colored(&n)))?;
	check(n.formats.len() == 4, || format!("{} format entries", n.formats.len()))?;
	// The caret's colour is the checked one; colours are drawn, black keeps the theme's colour.
	b.place_cursor(&b.iter_at_offset(3));
	c.h.pump(50);
	check(
		state(c, "notes-text-color") == "Navy" && state(c, "notes-fill-color") == "None",
		|| format!("{} {}", state(c, "notes-text-color"), state(c, "notes-fill-color")),
	)?;
	b.place_cursor(&b.iter_at_offset(7));
	c.h.pump(50);
	check(state(c, "notes-fill-color") == "Yellow", || {
		state(c, "notes-fill-color")
	})?;
	let look = |at: i32, f: fn(&gtk::TextTag) -> Option<gdk::RGBA>| {
		b.iter_at_offset(at)
			.tags()
			.iter()
			.find_map(|t| f(t).filter(|_| t.name().is_some_and(|n| n.starts_with("look:"))))
	};
	let fg = |t: &gtk::TextTag| t.is_foreground_set().then(|| t.foreground_rgba()).flatten();
	let bg = |t: &gtk::TextTag| t.is_background_set().then(|| t.background_rgba()).flatten();
	let rgb = |c: gdk::RGBA| [c.red(), c.green(), c.blue()].map(|x| (x * 255.0).round() as u32);
	// tns-format 7.1: Navy `tc` 0x000081, Yellow `fc` 0xFFFE00.
	check(
		look(1, fg).map(rgb) == Some([0, 0, 129])
			&& look(6, bg).map(rgb) == Some([255, 254, 0])
			&& look(12, fg).is_none(),
		|| format!("{:?} {:?} {:?}", look(1, fg), look(6, bg), look(12, fg)),
	)?;
	// The format bar's text colour palette, the caret's colour framed.
	let button = find_tip(w.win.upcast_ref(), "Text Color")
		.and_downcast::<gtk::MenuButton>()
		.ok_or("no Text Color button")?;
	button.popup();
	c.h.pump(200);
	c.h.shot("notes-colors.png")?;
	button.popdown();
	keep_sample(&t, "notes-colors")?;
	// Undo takes the colours back and Redo brings them back.
	w.activate("undo");
	c.wait("colours undone", || {
		stored_notes(&t).is_ok_and(|n| runs(&n).iter().all(|(_, f)| f.color == BLACK && f.fill == NO_FILL))
	})?;
	w.activate("redo");
	c.wait("colours redone", || stored_notes(&t).is_ok_and(|n| colored(&n) == want))?;
	// Saved and opened again.
	let path = c.docs.join("Colors.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	check(stored_notes(&t).is_ok_and(|n| colored(&n) == want), || {
		format!("{:?}", stored_notes(&t).map(|n| colored(&n)))
	})?;
	let v = t.notes_view().ok_or("notes")?;
	v.flush();
	check(!t.dirty(), || "showing the colours edited the page".into())?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// Insert ▸ Comment ▸ Teacher and Reviewer (ui-reference 12.13, 12.13.1): TI's bold brackets around the caret,
/// typing between them in the plain format, Undo, Redo and a reopened copy.
fn editor_notes_comments(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	let b = v.buffer();
	b.insert_at_cursor("before ");
	activate_with(c, "notes-comment", "Teacher")?;
	b.insert_at_cursor("teacher note");
	// At the start, where the text after the caret is plain.
	b.place_cursor(&b.start_iter());
	activate_with(c, "notes-comment", "Reviewer")?;
	b.insert_at_cursor("ok");
	v.flush();
	let marked = |n: &Notes| -> Vec<(String, bool)> { runs(n).into_iter().map(|(s, f)| (s, f.bold)).collect() };
	let want: Vec<(String, bool)> = [
		("[Reviewer: ", true),
		("ok ", false),
		("] ", true),
		("before ", false),
		("[Teacher: ", true),
		("teacher note ", false),
		("] ", true),
	]
	.map(|(s, b)| (s.to_owned(), b))
	.into();
	let n = stored_notes(&t)?;
	check(marked(&n) == want, || format!("{:?}", marked(&n)))?;
	check(n.formats.len() == 2, || format!("{} format entries", n.formats.len()))?;
	c.h.pump(100);
	c.h.shot("notes-comments.png")?;
	keep_sample(&t, "notes-comments")?;
	w.activate("undo");
	c.wait("comments undone", || {
		stored_notes(&t).is_ok_and(|n| n.plain_text().is_empty())
	})?;
	w.activate("redo");
	c.wait("comments redone", || stored_notes(&t).is_ok_and(|n| marked(&n) == want))?;
	let path = c.docs.join("Comments.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	check(stored_notes(&t).is_ok_and(|n| marked(&n) == want), || {
		"the comments were not saved".into()
	})?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// Templates ▸ Q&A, Proof and Default (ui-reference 12.13, 12.13.1): TI's warning before text is erased, the Proof
/// columns with Tab between them, Default joining the two parts, the page's own template disabled, Undo and a
/// reopened copy.
fn editor_notes_templates(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	v.buffer().insert_at_cursor("erased");
	v.flush();
	w.update_actions();
	check(
		!w.action_enabled("notes-template-default") && w.action_enabled("notes-template-proof"),
		|| "Default is not the disabled template of a Default page".into(),
	)?;
	w.activate("notes-template-proof");
	let text = c.h.answer("Warning", "OK")?;
	check(
		text.contains("Changing templates will erase the text you have entered"),
		|| text.clone(),
	)?;
	c.wait("Proof page", || {
		t.notes_view().is_some_and(|v| v.template() == Template::Proof)
	})?;
	let v = t.notes_view().ok_or("notes")?;
	let root = v.root.upcast_ref::<gtk::Widget>();
	check(
		find_label(root, "Statements").is_some() && find_label(root, "Reasons").is_some(),
		|| "no Proof headings".into(),
	)?;
	// Tab moves to the end of the other column.
	focus_main(c)?;
	v.view.grab_focus();
	for (how, what) in [
		("type", "s1"),
		("key", "Tab"),
		("type", "r1"),
		("key", "Tab"),
		("type", "s2"),
	] {
		c.h.xdotool(&[how, what])?;
		c.h.pump(50);
	}
	v.flush();
	let proof = |n: &Notes| {
		(
			n.plain_text(),
			n.answer.as_ref().map(|a| a.plain_text()).unwrap_or_default(),
		)
	};
	let want = ("s1s2".to_owned(), "r1".to_owned());
	let n = stored_notes(&t)?;
	check(n.template == Template::Proof && proof(&n) == want, || {
		format!("{:?}", proof(&n))
	})?;
	c.h.shot("notes-proof.png")?;
	keep_sample(&t, "notes-proof")?;
	// Default asks nothing and keeps the statements, then the reasons; Undo brings the Proof back.
	w.activate("notes-template-default");
	c.wait("Default page", || {
		stored_notes(&t).is_ok_and(|n| n.template == Template::Default && n.plain_text() == "s1s2\nr1")
	})?;
	w.activate("undo");
	c.wait("Proof again", || {
		stored_notes(&t).is_ok_and(|n| n.template == Template::Proof && proof(&n) == want)
	})?;
	let path = c.docs.join("Proof.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Proof view", || {
		t.notes_view().is_some_and(|v| v.template() == Template::Proof)
	})?;
	check(stored_notes(&t).is_ok_and(|n| proof(&n) == want), || {
		"the Proof was not saved".into()
	})?;
	// Cancel keeps the page.
	w.activate("notes-template-qa");
	c.h.answer("Warning", "Cancel")?;
	c.h.pump(100);
	check(
		stored_notes(&t).is_ok_and(|n| n.template == Template::Proof) && !t.dirty(),
		|| "Cancel changed the page".into(),
	)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// Format ▸ Format text...: TI's palette applies the font, a size and each style to the selection at once.
fn editor_notes_format_text(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	v.view.grab_focus();
	let b = v.buffer();
	b.insert_at_cursor("abc");
	v.flush();
	b.select_range(&b.start_iter(), &b.end_iter());
	w.activate("notes-format-text");
	let (d, _) = c.h.dialog("Format Text", 10)?;
	c.h.shot("notes-format-text.png")?;
	let root = d.upcast_ref::<gtk::Widget>();
	find_tip(root, "Bold")
		.and_downcast::<gtk::Button>()
		.ok_or("no Bold")?
		.emit_clicked();
	find_tip(root, "Subscript")
		.and_downcast::<gtk::Button>()
		.ok_or("no Subscript")?
		.emit_clicked();
	find_tip(root, "Font")
		.and_downcast::<gtk::DropDown>()
		.ok_or("no Font")?
		.set_selected(1);
	let size = find_tip(root, "Font Size")
		.and_downcast::<gtk::MenuButton>()
		.ok_or("no Font Size")?;
	let list = size.popover().and_then(|p| p.child()).and_downcast::<gtk::ListBox>();
	list.and_then(|l| l.row_at_index(6)).ok_or("no size row")?.activate();
	v.flush();
	let format = || stored_notes(&t).ok().and_then(|n| runs(&n).into_iter().next());
	c.wait("formatted", || {
		format().is_some_and(|(s, f)| {
			s == "abc" && f.bold && f.subscript && !f.italic && f.font == Font::Math && f.size == 24
		})
	})
	.map_err(|e| format!("{e}: {:?}", format()))?;
	d.close();
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// TI's two fonts and seven sizes from the format bar's lists, A+ and A− (which stop at 24 and 7), the lists
/// following the caret, typing in a chosen size, Undo, Redo and a reopened copy.
fn editor_notes_fonts(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	let b = v.buffer();
	b.insert_at_cursor("sans math big small");
	v.flush();
	let root = w.win.upcast_ref::<gtk::Widget>();
	let font = find_tip(root, "Font")
		.and_downcast::<gtk::DropDown>()
		.ok_or("no font list")?;
	let size = find_tip(root, "Font Size")
		.and_downcast::<gtk::MenuButton>()
		.ok_or("no size box")?;
	// A size from the box's list; the signal alone, as a row's activation would take the keyboard from the page.
	let pick = |i: i32| -> Result<(), String> {
		let list = size
			.popover()
			.and_then(|p| p.child())
			.and_downcast::<gtk::ListBox>()
			.ok_or("no size list")?;
		let row = list.row_at_index(i).ok_or("no size row")?;
		list.emit_by_name::<()>("row-activated", &[&row]);
		Ok(())
	};
	let size_text = || {
		size.child()
			.and_downcast::<gtk::Label>()
			.map(|l| l.text().to_string())
			.unwrap_or_default()
	};
	let button = |tip: &str| -> Result<(), String> {
		find_tip(root, tip)
			.and_downcast::<gtk::Button>()
			.ok_or(format!("no {tip} button"))?
			.emit_clicked();
		Ok(())
	};
	let shown = |list: &gtk::DropDown| {
		list.selected_item()
			.and_downcast::<gtk::StringObject>()
			.map(|s| s.string().to_string())
			.unwrap_or_default()
	};
	b.select_range(&b.iter_at_offset(5), &b.iter_at_offset(9));
	font.set_selected(1);
	// A+ walks TI's list 11, 12, 16, 24 and stays at 24.
	b.select_range(&b.iter_at_offset(10), &b.iter_at_offset(13));
	for _ in 0..4 {
		button("Increase Font Size")?;
	}
	// 7 from the list, then A− stays at 7.
	b.select_range(&b.iter_at_offset(14), &b.iter_at_offset(19));
	pick(0)?;
	button("Decrease Font Size")?;
	// With no selection the size is that of what is typed next.
	b.place_cursor(&b.end_iter());
	pick(5)?;
	b.insert_at_cursor(" x");
	// On a selection of two sizes A+ changes nothing (ui-reference 12.13.1), and the size box is blank.
	b.select_range(&b.iter_at_offset(14), &b.iter_at_offset(21));
	button("Increase Font Size")?;
	check(size_text().is_empty(), || format!("size box shows {:?}", size_text()))?;
	// A new paragraph keeps the font of the text before it, at the default size.
	b.place_cursor(&b.end_iter());
	font.set_selected(1);
	for s in ["y", "\n", "z"] {
		b.insert_at_cursor(s);
	}
	v.flush();
	let sized =
		|n: &Notes| -> Vec<(String, Font, u16)> { runs(n).into_iter().map(|(s, f)| (s, f.font, f.size)).collect() };
	let want: Vec<(String, Font, u16)> = [
		("sans ", Font::Sans, 11),
		("math", Font::Math, 11),
		(" ", Font::Sans, 11),
		("big", Font::Sans, 24),
		(" ", Font::Sans, 11),
		("small", Font::Sans, 7),
		(" x", Font::Sans, 16),
		("y", Font::Math, 16),
	]
	.map(|(s, f, z)| (s.to_owned(), f, z))
	.into();
	let n = stored_notes(&t)?;
	check(sized(&n) == want, || format!("{:?}", sized(&n)))?;
	check(n.formats.len() == 6, || format!("{} format entries", n.formats.len()))?;
	let second = n.paragraphs.get(1).and_then(|p| match p.items.first() {
		Some(Inline::Text(r)) => Some((r.text.clone(), n.format_of(r.format))),
		_ => None,
	});
	check(
		second
			.as_ref()
			.is_some_and(|(s, f)| s == "z" && f.font == Font::Math && f.size == 11),
		|| format!("{second:?}"),
	)?;
	// The lists show the caret's font and size; the drawing scales the text and uses another family for TI-Nspire.
	b.place_cursor(&b.iter_at_offset(6));
	c.h.pump(50);
	check(shown(&font) == "TI-Nspire" && size_text() == "11", || {
		format!("{} {}", shown(&font), size_text())
	})?;
	b.place_cursor(&b.iter_at_offset(11));
	c.h.pump(50);
	check(shown(&font) == "TI-Nspire Sans" && size_text() == "24", || {
		format!("{} {}", shown(&font), size_text())
	})?;
	let look = |at: i32| {
		b.iter_at_offset(at)
			.tags()
			.into_iter()
			.find(|t| t.name().is_some_and(|n| n.starts_with("look:")))
	};
	check(
		look(11).is_some_and(|t| (t.scale() - 24.0 / 11.0).abs() < 1e-6)
			&& look(6).is_some_and(|t| t.is_family_set())
			&& look(1).is_none(),
		|| "fonts and sizes are not drawn".into(),
	)?;
	c.h.pump(100);
	c.h.shot("notes-fonts.png")?;
	keep_sample(&t, "notes-fonts")?;
	w.activate("undo");
	c.wait("sizes undone", || {
		stored_notes(&t).is_ok_and(|n| runs(&n).iter().all(|(_, f)| f.size == 11 && f.font == Font::Sans))
	})
	.map_err(|e| format!("{e}: {:?}", stored_notes(&t).map(|n| sized(&n))))?;
	w.activate("redo");
	c.wait("sizes redone", || stored_notes(&t).is_ok_and(|n| sized(&n) == want))?;
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	b.select_range(&b.iter_at_offset(14), &b.iter_at_offset(21));
	c.h.pump(100);
	c.h.shot("notes-fonts-mixed.png")?;
	let path = c.docs.join("Fonts.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	check(stored_notes(&t).is_ok_and(|n| sized(&n) == want), || {
		format!("{:?}", stored_notes(&t).map(|n| sized(&n)))
	})?;
	let v = t.notes_view().ok_or("notes")?;
	v.flush();
	check(!t.dirty(), || "showing the sizes edited the page".into())?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}
