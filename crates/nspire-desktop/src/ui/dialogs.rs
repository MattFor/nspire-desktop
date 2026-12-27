//! TI-style message dialogs (title `Warning`, `Error` or `Information`, a message, a row of buttons) and the
//! progress dialog of transfers, deletes and OS installs.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gtk::prelude::*;
use gtk::{glib, pango};

/// Title of warnings (questions).
pub const WARNING: &str = "Warning";
/// Title of errors.
pub const ERROR: &str = "Error";
/// Title of information.
pub const INFORMATION: &str = "Information";

fn icon_for(title: &str) -> &'static str {
	match title {
		WARNING | "Save Document" | "Delete Page" | "Delete all" => "dialog-warning",
		ERROR => "dialog-error",
		_ => "dialog-information",
	}
}

fn message_label(text: &str) -> gtk::Label {
	let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
	gtk::Label::builder()
		.label(text)
		.wrap(true)
		.wrap_mode(pango::WrapMode::WordChar)
		// The dialog gets the least width of its text: a short message asks for one line.
		.width_chars(longest.clamp(28, 60) as i32)
		.max_width_chars(60)
		.xalign(0.0)
		.selectable(true)
		.build()
}

/// Ask with `buttons` (left to right); `default` is focused and answers Enter. Resolves to the clicked index,
/// or `None` when the dialog is closed. The message stays selectable, so fixes (udev commands) can be copied.
pub async fn ask(
	parent: &impl IsA<gtk::Window>,
	title: &str,
	message: &str,
	buttons: &[&str],
	default: usize,
) -> Option<usize> {
	let (tx, rx) = async_channel::bounded::<Option<usize>>(1);
	let win = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
	body.set_margin_top(18);
	body.set_margin_bottom(12);
	body.set_margin_start(18);
	body.set_margin_end(18);
	let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
	let icon = gtk::Image::from_icon_name(icon_for(title));
	icon.set_pixel_size(32);
	icon.set_valign(gtk::Align::Start);
	row.append(&icon);
	row.append(&message_label(message));
	body.append(&row);
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_halign(gtk::Align::End);
	for (i, label) in buttons.iter().enumerate() {
		let b = gtk::Button::with_label(label);
		let tx = tx.clone();
		b.connect_clicked(move |b| {
			let _ = tx.try_send(Some(i));
			close_window(b);
		});
		bar.append(&b);
		if i == default {
			win.set_default_widget(Some(&b));
		}
	}
	body.append(&bar);
	win.set_child(Some(&body));
	// Else the selectable message takes the focus and shows all its text selected.
	GtkWindowExt::set_focus(&win, GtkWindowExt::default_widget(&win).as_ref());
	let close_tx = tx.clone();
	win.connect_close_request(move |_| {
		let _ = close_tx.try_send(None);
		glib::Propagation::Proceed
	});
	add_escape(&win);
	win.present();
	rx.recv().await.ok().flatten()
}

/// Close the window `w` is in. Handlers inside a dialog close it through this, never through a clone of the
/// dialog: a dialog held by a handler of its own child is a cycle that keeps it in memory after it closes.
pub fn close_window(w: &impl IsA<gtk::Widget>) {
	if let Some(win) = w.root().and_downcast::<gtk::Window>() {
		win.close();
	}
}

/// Escape closes `win`.
pub fn add_escape(win: &gtk::Window) {
	let keys = super::keypad::controller();
	let w = win.downgrade();
	keys.connect_key_pressed(move |_, key, _, _| {
		if key == gtk::gdk::Key::Escape {
			if let Some(w) = w.upgrade() {
				w.close();
			}
			glib::Propagation::Stop
		} else {
			glib::Propagation::Proceed
		}
	});
	win.add_controller(keys);
}

/// Yes / No question; `true` for Yes.
pub async fn yes_no(parent: &impl IsA<gtk::Window>, message: &str) -> bool {
	ask(parent, WARNING, message, &["Yes", "No"], 0).await == Some(0)
}

/// An error with OK.
pub async fn error(parent: &impl IsA<gtk::Window>, message: &str) {
	ask(parent, ERROR, message, &["OK"], 0).await;
}

/// Information with OK.
pub async fn info(parent: &impl IsA<gtk::Window>, message: &str) {
	ask(parent, INFORMATION, message, &["OK"], 0).await;
}

/// Show an error without waiting for it.
pub fn show_error(parent: &gtk::Window, message: String) {
	let parent = parent.clone();
	glib::spawn_future_local(async move { error(&parent, &message).await });
}

/// TI's question before an action that loses data: whether the user goes on.
pub async fn proceed(parent: &impl IsA<gtk::Window>, title: &str, message: &str) -> bool {
	ask(parent, title, message, &["OK", "Cancel"], 0).await == Some(0)
}

/// A modal progress dialog: a title, a heading, a detail line, a bar and optionally Cancel.
#[derive(Clone, Debug)]
pub struct Progress {
	/// The dialog.
	pub window: gtk::Window,
	heading: gtk::Label,
	detail: gtk::Label,
	bar: gtk::ProgressBar,
	cancelled: Arc<AtomicBool>,
	/// See [`Progress::finishes_file`].
	finishes: Rc<Cell<bool>>,
}

/// What the dialog adds when Cancel waits for the file in transfer.
pub const FINISHED_FIRST: &str = "This file is finished first.";

impl Progress {
	/// Open a progress dialog.
	pub fn new(parent: &impl IsA<gtk::Window>, title: &str, cancellable: bool) -> Progress {
		let window = gtk::Window::builder()
			.title(title)
			.transient_for(parent)
			.modal(true)
			.deletable(false)
			.resizable(false)
			.default_width(420)
			.build();
		let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
		body.set_margin_top(16);
		body.set_margin_bottom(12);
		body.set_margin_start(16);
		body.set_margin_end(16);
		let heading = gtk::Label::builder().xalign(0.0).wrap(true).max_width_chars(60).build();
		heading.add_css_class("heading");
		let detail = message_label("");
		detail.set_selectable(false);
		let bar = gtk::ProgressBar::new();
		body.append(&heading);
		body.append(&detail);
		body.append(&bar);
		let cancelled = Arc::new(AtomicBool::new(false));
		let finishes = Rc::new(Cell::new(false));
		if cancellable {
			let b = gtk::Button::with_label("Cancel");
			b.set_halign(gtk::Align::End);
			let (c, finishes, detail) = (cancelled.clone(), finishes.clone(), detail.clone());
			b.connect_clicked(move |b| {
				c.store(true, Ordering::Relaxed);
				b.set_label("Canceling");
				b.set_sensitive(false);
				if finishes.get() {
					detail.set_label(format!("{}\n{FINISHED_FIRST}", detail.label()).trim_start());
					detail.set_visible(true);
				}
			});
			body.append(&b);
		}
		window.set_child(Some(&body));
		window.present();
		Progress {
			window,
			heading,
			detail,
			bar,
			cancelled,
			finishes,
		}
	}

	/// Change the title.
	pub fn set_title(&self, title: &str) {
		self.window.set_title(Some(title));
	}

	/// Set the heading and detail lines.
	pub fn set_text(&self, heading: &str, detail: &str) {
		self.heading.set_label(heading);
		self.detail.set_label(detail);
		self.detail.set_visible(!detail.is_empty());
	}

	/// Whether Cancel now waits for the end of the file in transfer; the dialog then says so.
	pub fn finishes_file(&self, yes: bool) {
		self.finishes.set(yes);
	}

	/// Set the bar (0.0-1.0).
	pub fn set_fraction(&self, f: f64) {
		self.bar.set_fraction(f.clamp(0.0, 1.0));
	}

	/// Escape is Cancel, too: for work that loses nothing.
	pub fn escape_cancels(&self) {
		let keys = super::keypad::controller();
		let cancelled = self.cancelled.clone();
		keys.connect_key_pressed(move |_, key, _, _| {
			if key != gtk::gdk::Key::Escape {
				return glib::Propagation::Proceed;
			}
			cancelled.store(true, Ordering::Relaxed);
			glib::Propagation::Stop
		});
		self.window.add_controller(keys);
	}

	/// Whether Cancel was pressed.
	pub fn cancelled(&self) -> bool {
		self.cancelled.load(Ordering::Relaxed)
	}

	/// A check for [`nspire_link::Calculator::set_cancel`]: Cancel stops a request on the handheld, also inside a
	/// file that it sends. A file sent to it is finished first.
	pub fn stop_check(&self) -> nspire_link::Cancel {
		let c = self.cancelled.clone();
		Arc::new(move |_| c.load(Ordering::Relaxed))
	}

	/// Close the dialog. It takes `self`: a closed dialog the caller still held would stay in memory.
	pub fn close(self) {
		self.window.destroy();
	}
}
