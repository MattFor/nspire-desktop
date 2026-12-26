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

/// A new page with 40 lines, each with a box; each fourth one is higher.
fn full_page(c: &Ctx) -> Result<(DocTab, nspire_desktop::ui::notes::NotesView), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	b.set_text(&"\n".repeat(40));
	for line in 0..40 {
		b.place_cursor(&b.iter_at_line(line).ok_or("no line")?);
		// The last one is a Chem Box.
		if line == 39 {
			v.insert_chem_box().ok_or("no Chem Box")?.set_text("abc def ghi");
			continue;
		}
		let m = v.insert_math_box().ok_or("no box")?;
		m.set_text(if line % 4 == 0 { "[1,2,3;4,5,6;7,8,9]" } else { "1+2" });
	}
	v.flush();
	text_view(&v).grab_focus();
	c.h.pump(800);
	Ok((t, v))
}

/// Scrolls until the upper third of `e`, the box of `line`, is in sight at the bottom. Gives the middle of that part.
fn show_third(c: &Ctx, view: &gtk::TextView, line: i32, e: &gtk::Widget) -> Result<(String, String), String> {
	let a = view.vadjustment().ok_or("no adjustment")?;
	let at = view.buffer().iter_at_line(line).ok_or("no line")?;
	a.set_value(f64::from(view.iter_location(&at).y()) - a.page_size() / 2.0);
	c.h.pump(500);
	let r = e.compute_bounds(view).ok_or("no bounds")?;
	a.set_value(a.value() + f64::from(r.y() + r.height() / 3.0) - f64::from(view.height()));
	c.h.pump(500);
	let r = e.compute_bounds(view).ok_or("no bounds")?;
	at_window(c, view.upcast_ref(), r.x() + r.width() * 0.5, r.y() + r.height() / 6.0)
}

fn in_sight(view: &gtk::TextView, e: &impl IsA<gtk::Widget>) -> bool {
	e.compute_bounds(view)
		.is_some_and(|r| r.y() >= -1.0 && r.y() + r.height() <= view.height() as f32 + 1.0)
}

/// A click in a box that is half in sight, by a hand that moves a pixel while the button is down: the box keeps its text
/// and its place, and the first key brings it into sight.
pub(super) fn editor_notes_click_half_box(c: &Ctx) -> Result<(), String> {
	let (t, v) = full_page(c)?;
	let view = text_view(&v);
	let a = view.vadjustment().ok_or("no adjustment")?;
	let mut wrong = Vec::new();
	for (i, hold) in [20, 40, 60, 80, 120, 200, 400].into_iter().enumerate() {
		view.grab_focus();
		// A box that never had the keyboard: the page does not go to the same one again.
		let line = 8 + 4 * i;
		let e = v.math_boxes().into_iter().nth(line).ok_or("no box")?;
		let (x, y) = show_third(c, &view, line as i32, e.upcast_ref())?;
		let next = (x.parse::<i32>().unwrap_or(0) + 1).to_string();
		let before = a.value();
		c.h.xdotool(&["mousemove", &x, &y])?;
		c.h.pump(200);
		c.h.xdotool(&["mousedown", "1"])?;
		c.h.pump(hold);
		c.h.xdotool(&["mousemove", &next, &y, "mouseup", "1"])?;
		c.h.pump(400);
		let moved = a.value() - before;
		let picked = e.editor().copy().is_some();
		let was = e.text();
		c.h.xdotool(&["type", "5"])?;
		c.h.pump(400);
		if picked || moved != 0.0 || e.text().len() <= was.len() || !in_sight(&view, &e) {
			wrong.push(format!(
				"held {hold} ms: moved {moved}, {was} is now {}, in sight {}",
				e.text(),
				in_sight(&view, &e)
			));
		}
	}
	// A double-click takes the word below its first press.
	view.grab_focus();
	let e = v.chem_boxes().pop().ok_or("no Chem Box")?;
	let (x, y) = show_third(c, &view, 39, e.upcast_ref())?;
	let before = a.value();
	c.h.xdotool(&["mousemove", &x, &y, "click", "1"])?;
	c.h.pump(150);
	c.h.xdotool(&["click", "1"])?;
	c.h.pump(400);
	if e.selection_bounds() != Some((4, 7)) || a.value() != before {
		wrong.push(format!(
			"double-click: {:?}, {before} to {}",
			e.selection_bounds(),
			a.value()
		));
	}
	drop((e, a, view, v, t));
	close_documents(c, &[]);
	check(wrong.is_empty(), || wrong.join("; "))
}

/// The page goes to the next box that gets the keyboard, however the press before it ended.
pub(super) fn editor_notes_press_ends_elsewhere(c: &Ctx) -> Result<(), String> {
	let (t, v) = full_page(c)?;
	let view = text_view(&v);
	let a = view.vadjustment().ok_or("no adjustment")?;
	let mut wrong = Vec::new();
	for (i, what) in ["outside", "menu", "window", "drag"].into_iter().enumerate() {
		view.grab_focus();
		let line = 20 + 4 * i;
		let e = v.math_boxes().into_iter().nth(line).ok_or("no box")?;
		let (x, y) = show_third(c, &view, line as i32, e.upcast_ref())?;
		let before = a.value();
		c.h.xdotool(&["mousemove", &x, &y])?;
		c.h.pump(200);
		match what {
			"outside" => {
				c.h.xdotool(&["mousedown", "1"])?;
				c.h.pump(100);
				c.h.xdotool(&["mousemove", "2", "2"])?;
				c.h.pump(100);
				c.h.xdotool(&["mouseup", "1"])?;
			}
			"menu" => {
				c.h.xdotool(&["click", "3"])?;
				c.h.pump(500);
				c.h.shot("notes-press-menu.png")?;
				c.h.xdotool(&["key", "Escape"])?;
			}
			"window" => {
				c.h.xdotool(&["mousedown", "1"])?;
				c.h.pump(100);
				let other = gtk::Window::builder().title("Other").default_width(200).build();
				other.present();
				c.wait("the other window", || other.is_mapped())?;
				c.h.focus(&other)?;
				c.h.xdotool(&["mousemove", "2", "2", "mouseup", "1"])?;
				c.h.pump(300);
				focus_main(c)?;
				other.destroy();
			}
			_ => {
				// The selected line of text goes to another place on the page.
				let b = view.buffer();
				let at = b.iter_at_line(line as i32 - 2).ok_or("no line")?;
				let mut end = at;
				end.forward_to_line_end();
				b.select_range(&at, &end);
				c.h.pump(100);
				let r = view.iter_location(&at);
				let (_, top) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, r.x(), r.y());
				let (x, y) = at_window(c, view.upcast_ref(), 4.0, top as f32 + r.height() as f32 / 2.0)?;
				c.h.xdotool(&["mousemove", &x, &y, "mousedown", "1"])?;
				c.h.pump(100);
				for by in ["10", "20", "30"] {
					c.h.xdotool(&["mousemove_relative", by, "0"])?;
					c.h.pump(50);
				}
				// The drag keeps the release for itself: the page sees the button up with the next movement.
				c.h.xdotool(&["mouseup", "1"])?;
				c.h.pump(100);
				c.h.xdotool(&["mousemove_relative", "0", "3"])?;
			}
		}
		c.h.pump(500);
		if what != "drag" && a.value() != before {
			wrong.push(format!("{what}: {before} to {}", a.value()));
		}
		// Not the same box as in the round before.
		let far = v.math_boxes().into_iter().nth(i).ok_or("no box")?;
		check(!in_sight(&view, &far), || format!("{what}: the far box is in sight"))?;
		far.grab_focus();
		if c.wait("the far box", || in_sight(&view, &far)).is_err() {
			wrong.push(format!("{what}: the page did not go to the next box"));
		}
	}
	drop((a, view, v, t));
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
