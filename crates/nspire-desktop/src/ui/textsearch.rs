//! Find, Replace and Go to Line for the text editors (the Python editor; the Program and Script Editors can use it
//! too): TI's small forms and the search they run.

use std::cell::RefCell;

use gtk::glib;
use gtk::prelude::*;

/// TI's message when Find has no match (pged 32).
pub const NOT_FOUND: &str = "The text was not found";

/// Char offsets of the first match of `needle` at or after char `from`, else the first from the start. `case` is
/// Match case; `whole` is Find whole words only: no letter, digit or `_` on either side.
pub fn find(text: &str, needle: &str, from: usize, case: bool, whole: bool) -> Option<(usize, usize)> {
	let (t, n) = (chars(text), chars(needle));
	let from = from.min(t.len());
	(from..t.len())
		.chain(0..from)
		.find(|&i| hit(&t, &n, i, case, whole))
		.map(|i| (i, i + n.len()))
}

/// Every match of `needle`, left to right and not overlapping, as char ranges, in one pass (defect row 76).
pub fn find_all(text: &str, needle: &str, case: bool, whole: bool) -> Vec<(usize, usize)> {
	let (t, n) = (chars(text), chars(needle));
	let mut out = Vec::new();
	let mut i = 0;
	while i < t.len() {
		if hit(&t, &n, i, case, whole) {
			out.push((i, i + n.len()));
			i += n.len();
		} else {
			i += 1;
		}
	}
	out
}

fn chars(s: &str) -> Vec<char> {
	s.chars().collect()
}

/// Whether `n` (not empty) matches `t` at `i`.
fn hit(t: &[char], n: &[char], i: usize, case: bool, whole: bool) -> bool {
	let same = |a: char, b: char| a == b || !case && a.to_lowercase().eq(b.to_lowercase());
	let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
	!n.is_empty()
		&& t.len() - i >= n.len()
		&& n.iter().zip(&t[i..]).all(|(&a, &b)| same(a, b))
		&& (!whole || !word(i.checked_sub(1).and_then(|j| t.get(j))) && !word(t.get(i + n.len())))
}

/// TI's Find and Replace form: `Find:` (and `Replace:`), Match case, Find whole words only (and Replace All).
#[derive(Default)]
pub struct Search {
	/// The text to find.
	pub find: String,
	/// The replacement; `None` in Find.
	pub replace: Option<String>,
	/// Match case.
	pub case: bool,
	/// Find whole words only.
	pub whole: bool,
	/// Replace All.
	pub all: bool,
}

/// Find (`replace` is `None`) or Replace, filled with `last`; `None` on Cancel. Find's form is TI's **[TI session
/// r2]**; Replace's adds `Replace:` and Replace All **[inferred: pged 47, 48]**.
pub async fn search(parent: &impl IsA<gtk::Window>, last: &Search) -> Option<Search> {
	let entry = |text: &str| {
		gtk::Entry::builder()
			.text(text)
			.hexpand(true)
			.width_chars(24)
			.activates_default(true)
			.build()
	};
	let find = entry(&last.find);
	let replace = last.replace.as_deref().map(entry);
	let check = |label: &str, on: bool| gtk::CheckButton::builder().label(label).active(on).build();
	let (case, whole) = (
		check("Match case", last.case),
		check("Find whole words only", last.whole),
	);
	let all = replace.as_ref().map(|_| check("Replace All", last.all));
	let mut rows = vec![("Find:", find.clone().upcast::<gtk::Widget>())];
	if let Some(r) = &replace {
		rows.push(("Replace:", r.clone().upcast()));
	}
	let mut extra = vec![case.clone().upcast::<gtk::Widget>(), whole.clone().upcast()];
	extra.extend(all.clone().map(Cast::upcast));
	let title = if replace.is_some() { "Replace" } else { "Find" };
	form(parent, title, &rows, &extra).await.then(|| Search {
		find: find.text().to_string(),
		replace: replace.map(|r| r.text().to_string()),
		case: case.is_active(),
		whole: whole.is_active(),
		all: all.is_some_and(|a| a.is_active()),
	})
}

/// Find or Replace in `view` from the caret (after the selection), wrapping; TI keeps the form open over its error
/// when nothing is found. Whether text was replaced.
pub async fn run(win: &gtk::Window, view: &gtk::TextView, last: &RefCell<Search>, replace: bool) -> bool {
	let b = view.buffer();
	let picked = b.selection_bounds().map(|(s, e)| b.slice(&s, &e, true).to_string());
	let mut form = last.take();
	form.find = picked.filter(|p| !p.contains('\n')).unwrap_or(form.find);
	form.replace = replace.then(|| form.replace.clone().unwrap_or_default());
	let mut replaced = false;
	while let Some(s) = search(win, &form).await {
		let (start, end) = b.bounds();
		let text = b.slice(&start, &end, true).to_string();
		let caret = b
			.selection_bounds()
			.map_or_else(|| b.iter_at_mark(&b.get_insert()), |(_, e)| e)
			.offset();
		let at = |o: usize| b.iter_at_offset(i32::try_from(o).unwrap_or(i32::MAX));
		let found = if s.all {
			find_all(&text, &s.find, s.case, s.whole)
		} else {
			let from = usize::try_from(caret).unwrap_or(0);
			find(&text, &s.find, from, s.case, s.whole).into_iter().collect()
		};
		let Some(&(first, end)) = found.first() else {
			let empty = s.find.is_empty();
			let message = if empty {
				"Input Error. \"Find\" field is empty."
			} else {
				NOT_FOUND
			};
			super::dialogs::error(win, message).await;
			form = s;
			continue;
		};
		if let Some(with) = &s.replace {
			b.begin_user_action();
			for &(a, z) in found.iter().rev() {
				let (mut a, mut z) = (at(a), at(z));
				b.delete(&mut a, &mut z);
				b.insert(&mut a, with);
			}
			b.end_user_action();
			b.select_range(&at(first + with.chars().count()), &at(first));
			replaced = true;
		} else {
			b.select_range(&at(end), &at(first));
		}
		view.scroll_to_mark(&b.get_insert(), 0.1, false, 0.0, 0.0);
		view.grab_focus();
		form = s;
		break;
	}
	last.replace(form);
	replaced
}

/// Goto Line in `view`.
pub async fn go_to_line(win: &gtk::Window, view: &gtk::TextView) {
	let b = view.buffer();
	let line = b.iter_at_mark(&b.get_insert()).line();
	let n = |l: i32| u32::try_from(l + 1).unwrap_or(1);
	if let Some(to) = line_number(win, n(line), n(b.line_count() - 1)).await {
		show_line(view, i32::try_from(to).unwrap_or(1) - 1);
		view.grab_focus();
	}
}

/// Puts the caret at the start of `line` (from 0) and shows it.
pub fn show_line(view: &gtk::TextView, line: i32) {
	let b = view.buffer();
	let at = b.iter_at_line(line).unwrap_or_else(|| b.end_iter());
	b.place_cursor(&at);
	view.scroll_to_mark(&b.get_insert(), 0.1, false, 0.0, 0.0);
}

/// Go to Line: TI's form, a `Line Number:` spin button from 1 to `lines`, at `current` **[TI session r2]**.
pub async fn line_number(parent: &impl IsA<gtk::Window>, current: u32, lines: u32) -> Option<u32> {
	let spin = gtk::SpinButton::with_range(1.0, f64::from(lines.max(1)), 1.0);
	spin.set_value(f64::from(current));
	// SpinButton's activates-default needs GTK 4.14: Enter answers OK here.
	let keys = gtk::EventControllerKey::new();
	keys.set_propagation_phase(gtk::PropagationPhase::Capture);
	let s = spin.downgrade();
	keys.connect_key_pressed(move |_, key, _, _| {
		let Some(s) = s
			.upgrade()
			.filter(|_| matches!(key, gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter))
		else {
			return glib::Propagation::Proceed;
		};
		s.update();
		let _ = s.activate_action("default.activate", None);
		glib::Propagation::Stop
	});
	spin.add_controller(keys);
	let ok = form(parent, "Go to Line", &[("Line Number:", spin.clone().upcast())], &[]).await;
	spin.update();
	ok.then(|| u32::try_from(spin.value_as_int()).unwrap_or(1))
}

/// A form of labelled `rows` and `extra` widgets under them, with OK and Cancel; true on OK. The caller reads its
/// widgets afterwards.
pub async fn form(
	parent: &impl IsA<gtk::Window>,
	title: &str,
	rows: &[(&str, gtk::Widget)],
	extra: &[gtk::Widget],
) -> bool {
	let (tx, rx) = async_channel::bounded::<bool>(1);
	let dlg = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(8).build();
	for (row, (label, widget)) in (0..).zip(rows) {
		grid.attach(&gtk::Label::builder().label(*label).xalign(0.0).build(), 0, row, 1, 1);
		grid.attach(widget, 1, row, 1, 1);
	}
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_halign(gtk::Align::End);
	bar.append(&ok);
	bar.append(&cancel);
	let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(&grid);
	for w in extra {
		body.append(w);
	}
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.set_default_widget(Some(&ok));
	let t = tx.clone();
	ok.connect_clicked(move |b| {
		let _ = t.try_send(true);
		super::dialogs::close_window(b);
	});
	cancel.connect_clicked(super::dialogs::close_window);
	dlg.connect_close_request(move |_| {
		let _ = tx.try_send(false);
		glib::Propagation::Proceed
	});
	super::dialogs::add_escape(&dlg);
	dlg.present();
	if let Some((_, first)) = rows.first() {
		first.grab_focus();
		if let Some(e) = first.downcast_ref::<gtk::Editable>() {
			e.select_region(0, -1);
		}
	}
	let ok = rx.recv().await.unwrap_or(false);
	// The widgets outlive the dialog for the caller to read; the grid lets them go.
	for (_, w) in rows {
		grid.remove(w);
	}
	ok
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn find_wraps_and_honours_case_and_words() {
		let text = "abc=1\nAbc=2\nprint(abc+Abc)";
		assert_eq!(find(text, "abc", 0, false, false), Some((0, 3)));
		assert_eq!(find(text, "abc", 1, false, false), Some((6, 9)));
		assert_eq!(find(text, "abc", 1, true, false), Some((18, 21)));
		assert_eq!(find(text, "abc", 22, true, false), Some((0, 3)), "wraps to the start");
		assert_eq!(find(text, "ab", 0, false, true), None, "a part of a word");
		assert_eq!(find(text, "print", 3, false, true), Some((12, 17)));
		assert_eq!(find(text, "", 0, false, false), None);
		assert_eq!(find("é", "ÉÉ", 0, false, false), None);
		assert_eq!(find("xÉy", "é", 0, false, false), Some((1, 2)));
		assert_eq!(
			find_all(text, "abc", false, false),
			[(0, 3), (6, 9), (18, 21), (22, 25)]
		);
		assert_eq!(find_all("aaaa", "aa", false, false), [(0, 2), (2, 4)]);
		assert!(find_all(text, "zzz", false, false).is_empty());
		assert!(find_all(text, "", false, false).is_empty());
		// One pass: 300 000 characters with 30 000 matches took about 10^10 steps when each match rescanned.
		let big = "x".repeat(10).repeat(30_000);
		let start = nspire_test::CpuInstant::now();
		assert_eq!(find_all(&big, "xxxxxxxxxx", true, false).len(), 30_000);
		assert!(
			start.elapsed() < std::time::Duration::from_secs(2),
			"{:?}",
			start.elapsed()
		);
	}
}
