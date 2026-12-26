//! Copy, cut and paste on Notes pages.

use super::*;
use nspire_doc::image::Image;
use std::rc::Rc;

/// A selection with a math box, an image and bold text keeps them on the same page, on another page and in another
/// document (which gets the attachment); every other program and field gets its text. Each paste is one undo step.
pub(super) fn editor_notes_clipboard(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	b.insert_at_cursor("one two\n");
	b.select_range(&b.iter_at_offset(0), &b.iter_at_offset(3));
	v.toggle("bold");
	b.place_cursor(&b.end_iter());
	v.insert_math_box().ok_or("no math box")?.set_text("1/2+1/4");
	b.place_cursor(&b.end_iter());
	let red = Image {
		width: 8,
		height: 6,
		rgba: [200, 30, 30, 255].repeat(48),
	};
	check(v.insert_image(red), || "image not inserted".into())?;
	v.flush();
	// Paragraphs as texts (bold in stars), boxes in brackets and image sizes.
	let look = |t: &DocTab| -> Result<Vec<String>, String> {
		let n = stored_notes(t)?;
		let item = |i: &Inline| match i {
			Inline::Text(r) if n.format_of(r.format).bold => format!("*{}*", r.text),
			Inline::Text(r) => r.text.clone(),
			Inline::Math(m) => format!("[{}]", m.text()),
			Inline::Image(i) => format!("({}x{} {})", i.width, i.height, t.doc.borrow().file(&i.name).is_some()),
			Inline::Other(e) => format!("{e:?}"),
		};
		Ok(n.paragraphs
			.iter()
			.map(|p| p.items.iter().map(item).collect())
			.collect())
	};
	let page = ["*one* two".to_owned(), "[1/2+1/4](8x6 true)".to_owned()];
	check(look(&t)? == page, || format!("{:?}", look(&t)))?;
	// Ctrl+C: the text for other programs, the page's own content for Notes.
	focus_main(c)?;
	v.view.grab_focus();
	b.select_range(&b.start_iter(), &b.end_iter());
	c.h.xdotool(&["key", "ctrl+c"])?;
	let text = Rc::new(RefCell::new(None));
	c.wait("clipboard text", || {
		let got = text.clone();
		let read = move |r: Result<Option<gtk::glib::GString>, _>| *got.borrow_mut() = r.ok().flatten();
		v.view.clipboard().read_text_async(None::<&gtk::gio::Cancellable>, read);
		text.borrow().as_deref() == Some("one two\n1/2+1/4")
	})
	.map_err(|e| format!("{e}: {text:?}"))?;
	// Pasted after itself: the first paragraph joins the last one.
	b.place_cursor(&b.end_iter());
	c.h.xdotool(&["key", "ctrl+v"])?;
	let twice = [page[0].clone(), format!("{}{}", page[1], page[0]), page[1].clone()];
	c.wait("pasted on the same page", || look(&t).is_ok_and(|l| l == twice))
		.map_err(|e| format!("{e}: {:?}", look(&t)))?;
	check(v.math_boxes().len() == 2 && v.pictures().len() == 2, || {
		format!("{} boxes, {} pictures", v.math_boxes().len(), v.pictures().len())
	})?;
	c.h.shot("notes-paste.png")?;
	w.activate("undo");
	c.wait("one step undone", || look(&t).is_ok_and(|l| l == page))
		.map_err(|e| format!("{e}: {:?}", look(&t)))?;
	// Cut takes the box out; Undo brings it back.
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	v.view.grab_focus();
	b.select_range(&b.iter_at_offset(8), &b.iter_at_offset(9));
	c.h.xdotool(&["key", "ctrl+x"])?;
	c.h.pump(100);
	v.flush();
	check(look(&t)?[1] == "(8x6 true)", || format!("{:?}", look(&t)))?;
	w.activate("undo");
	c.wait("cut undone", || look(&t).is_ok_and(|l| l == page))?;
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	v.view.grab_focus();
	b.select_range(&b.start_iter(), &b.end_iter());
	c.h.xdotool(&["key", "ctrl+c"])?;
	c.h.pump(100);
	// Dragging a selection moves text only, so one with boxes stays where it is.
	let at = |offset: i32, right: i32| -> Result<(i32, i32), String> {
		let r = v.view.iter_location(&b.iter_at_offset(offset));
		let widget = gtk::TextWindowType::Widget;
		let (x, y) = v
			.view
			.buffer_to_window_coords(widget, r.x() + right, r.y() + r.height() / 2);
		let p = gtk::graphene::Point::new(x as f32, y as f32);
		let q = v.view.compute_point(&w.win, &p).ok_or("text position")?;
		Ok((q.x() as i32, q.y() as i32))
	};
	let (from, to) = (at(1, 2)?, at(b.char_count(), 80)?);
	c.h.xdotool(&["mousemove", &from.0.to_string(), &from.1.to_string()])?;
	c.h.pump(100);
	c.h.xdotool(&["mousedown", "1"])?;
	for i in 1..=10 {
		let (x, y) = (from.0 + (to.0 - from.0) * i / 10, from.1 + (to.1 - from.1) * i / 10);
		c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
		c.h.pump(30);
	}
	c.h.xdotool(&["mouseup", "1"])?;
	c.h.pump(200);
	v.flush();
	check(look(&t)? == page, || format!("dragged: {:?}", look(&t)))?;
	// Another document gets the attachment too, in the same step.
	let other = w.new_document();
	other.insert_app(NewApp::Notes);
	c.wait("second Notes page", || other.notes_view().is_some())?;
	let v = other.notes_view().ok_or("notes")?;
	v.view.grab_focus();
	c.h.xdotool(&["key", "ctrl+v"])?;
	c.wait("pasted in another document", || look(&other).is_ok_and(|l| l == page))
		.map_err(|e| format!("{e}: {:?}", look(&other)))?;
	// A math box takes the text of what a Calculator or a box copies; Notes text takes it as text.
	let m = v.insert_math_box().ok_or("no math box")?;
	m.grab_focus();
	m.clipboard().set_text("x^2+1");
	c.h.xdotool(&["key", "ctrl+v"])?;
	c.wait("pasted in the box", || m.text() == "x^2+1")
		.map_err(|e| format!("{e}: {}", m.text()))?;
	// A picture from another program comes in at its size.
	let texture = gtk::gdk::MemoryTexture::new(
		5,
		3,
		gtk::gdk::MemoryFormat::R8g8b8a8,
		&gtk::glib::Bytes::from_owned([0, 90, 200, 255].repeat(15)),
		20,
	);
	v.view.grab_focus();
	v.buffer().place_cursor(&v.buffer().start_iter());
	v.view.clipboard().set_texture(&texture);
	c.h.xdotool(&["key", "ctrl+v"])?;
	c.wait("picture pasted", || {
		look(&other).is_ok_and(|l| l[0] == "(5x3 true)*one* two")
	})
	.map_err(|e| format!("{e}: {:?}", look(&other)))?;
	// The same from another process, where xclip is installed.
	let png = c.docs.join("pasted.png");
	texture.save_to_png(&png).map_err(|e| e.to_string())?;
	let clip = std::process::Command::new("xclip")
		.args(["-selection", "clipboard", "-t", "image/png", "-i"])
		.arg(&png)
		.env("DISPLAY", &c.h.display)
		.stdout(std::process::Stdio::null())
		.status();
	if clip.is_ok_and(|s| s.success()) {
		// Its formats come after the change of owner.
		c.wait("the other program's clipboard", || {
			let now = v.view.clipboard();
			!now.is_local() && now.formats().contain_mime_type("image/png")
		})?;
		c.h.xdotool(&["key", "ctrl+v"])?;
		c.wait("picture of another process pasted", || {
			look(&other).is_ok_and(|l| l[0] == "(5x3 true)(5x3 true)*one* two")
		})
		.map_err(|e| format!("{e}: {:?}", look(&other)))?;
	}
	for _ in 0..2 {
		w.activate("close-document");
		c.h.answer("Save Document", "No")?;
	}
	c.wait("closed", || w.document_titles().len() == open)
}
