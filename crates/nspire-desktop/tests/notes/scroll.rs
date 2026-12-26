//! The page of a Notes page and the box with the keyboard.

use super::*;

fn text_view(v: &nspire_desktop::ui::notes::NotesView) -> gtk::TextView {
	v.view.clone().upcast()
}

fn at_window(c: &Ctx, w: &gtk::Widget, x: f32, y: f32) -> Result<(String, String), String> {
	let p = w
		.compute_point(&c.w.win, &gtk::graphene::Point::new(x, y))
		.ok_or("no place")?;
	Ok((p.x().round().to_string(), p.y().round().to_string()))
}

/// As [`click_half_box`], with a hand that moves a pixel while the button is down.
pub(super) fn editor_notes_click_half_box(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	b.set_text(&"\n".repeat(40));
	for line in 0..40 {
		b.place_cursor(&b.iter_at_line(line).ok_or("no line")?);
		let m = v.insert_math_box().ok_or("no box")?;
		m.set_text(if line == 20 { "[1,2,3;4,5,6;7,8,9]" } else { "1+2" });
	}
	v.flush();
	c.h.pump(800);
	let view = text_view(&v);
	let a = view.vadjustment().ok_or("no adjustment")?;
	let mut wrong = Vec::new();
	for hold in [20, 30, 40, 50, 80, 200] {
		view.grab_focus();
		c.h.pump(300);
		let e = v.math_boxes().into_iter().nth(20).ok_or("no box 20")?;
		e.set_text("[1,2,3;4,5,6;7,8,9]");
		a.set_value(a.upper() / 2.0);
		c.h.pump(500);
		let r = e.compute_bounds(&view).ok_or("no bounds")?;
		let page = f64::from(view.height());
		// A third of the box is in sight at the bottom.
		a.set_value(a.value() + f64::from(r.y()) - (page - f64::from(r.height()) / 3.0));
		c.h.pump(500);
		let r = e.compute_bounds(&view).ok_or("no bounds")?;
		let (x, y) = at_window(c, view.upcast_ref(), r.x() + r.width() * 0.5, r.y() + 8.0)?;
		let next = (x.parse::<i32>().unwrap_or(0) + 1).to_string();
		c.h.xdotool(&["mousemove", &x, &y])?;
		c.h.pump(200);
		c.h.xdotool(&["mousedown", "1"])?;
		c.h.pump(hold);
		c.h.xdotool(&["mousemove", &next, &y, "mouseup", "1"])?;
		c.h.pump(400);
		let picked = e.editor().copy().is_some();
		let was = e.text();
		c.h.xdotool(&["type", "5"])?;
		c.h.pump(400);
		if picked || e.text().len() <= was.len() {
			wrong.push(format!("held {hold} ms: {was} is now {}", e.text()));
		}
	}
	drop((a, view, b, v, t));
	close_documents(c, &[]);
	check(wrong.is_empty(), || wrong.join("; "))
}

/// A box at the top has the keyboard, the reader is further down, and the keyboard goes away and comes back.
pub(super) fn editor_notes_reader_comes_back(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	let text: Vec<String> = (0..80).map(|n| format!("line {n}")).collect();
	b.set_text(&text.join("\n"));
	b.place_cursor(&b.iter_at_line(2).ok_or("no line")?);
	let m = v.insert_math_box().ok_or("no box")?;
	m.set_text("1+2");
	m.grab_focus();
	v.flush();
	c.h.pump(500);
	let view = text_view(&v);
	let a = view.vadjustment().ok_or("no adjustment")?;
	let (x, y) = at_window(c, view.upcast_ref(), 150.0, 150.0)?;
	let mut wrong = Vec::new();
	for what in ["window", "menu", "page menu", "toolbox"] {
		m.grab_focus();
		c.h.pump(400);
		c.h.xdotool(&["mousemove", &x, &y])?;
		c.h.xdotool(&["click", "--repeat", "8", "--delay", "30", "5"])?;
		c.h.pump(900);
		let before = a.value();
		match what {
			"window" => {
				let other = gtk::Window::builder().title("Other").default_width(200).build();
				let e = gtk::Entry::new();
				other.set_child(Some(&e));
				other.present();
				c.wait("the other window", || other.is_mapped())?;
				c.h.focus(&other)?;
				c.h.pump(400);
				focus_main(c)?;
				other.destroy();
			}
			"menu" => {
				c.h.xdotool(&["key", "F10"])?;
				c.h.pump(500);
				c.h.xdotool(&["key", "Escape", "Escape"])?;
			}
			"page menu" => {
				c.h.xdotool(&["click", "3"])?;
				c.h.pump(500);
				c.h.xdotool(&["key", "Escape"])?;
			}
			_ => {
				c.w.show_toolbox("sorter");
				c.h.pump(400);
				c.w.show_toolbox("explorer");
			}
		}
		c.h.pump(800);
		if (a.value() - before).abs() > 1.0 {
			wrong.push(format!("{what}: {before} to {}", a.value()));
		}
	}
	drop((m, a, view, b, v, t));
	close_documents(c, &[]);
	check(wrong.is_empty(), || wrong.join("; "))
}

/// The caret in the last row of a box that is higher than the page.
pub(super) fn editor_notes_tall_box(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let m = v.insert_math_box().ok_or("no box")?;
	let rows: Vec<String> = (1..=30).map(|n| format!("[{n}]")).collect();
	m.set_text(&format!("[{}]", rows.concat()));
	m.grab_focus();
	c.h.pump(600);
	let view = text_view(&v);
	let a = view.vadjustment().ok_or("no adjustment")?;
	c.h.xdotool(&["key", "End", "Left"])?;
	c.h.pump(400);
	a.set_value(a.upper() - a.page_size());
	c.h.pump(400);
	let before = a.value();
	c.h.xdotool(&["type", "7"])?;
	c.h.pump(600);
	let after = a.value();
	drop((m, a, view, v, t));
	close_documents(c, &[]);
	check((after - before).abs() < 60.0, || format!("{before} to {after}"))
}
