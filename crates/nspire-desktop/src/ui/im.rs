//! Dead keys, Compose and input methods for widgets that read key presses themselves (GTK's text widgets have their
//! own). A key the input method leaves as it is goes the usual way; the text it makes from several keys arrives as
//! key presses, one for each character.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gdk;
use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;

/// The input method of one widget.
#[derive(Clone)]
pub struct Im(Rc<Inner>);

struct Inner {
	context: gtk::IMMulticontext,
	/// The text being composed; empty when none is.
	preedit: RefCell<String>,
	/// The character of the key the input method reads now.
	own: Cell<Option<char>>,
	/// The input method gave that key's own character back.
	plain: Cell<bool>,
	/// Made text is being delivered: its key presses are not for the input method again.
	delivers: Cell<bool>,
}

impl Im {
	/// An input method for `w`, whose key presses `keys` handles. `shown` runs when the text being composed changes;
	/// a widget that cannot draw that text gives `None`, and the input method then shows it in a window of its own.
	pub fn new(w: &impl IsA<gtk::Widget>, keys: &gtk::EventControllerKey, shown: Option<Box<dyn Fn()>>) -> Im {
		let im = Im(Rc::new(Inner {
			context: gtk::IMMulticontext::new(),
			preedit: RefCell::default(),
			own: Cell::new(None),
			plain: Cell::new(false),
			delivers: Cell::new(false),
		}));
		let context = &im.0.context;
		context.set_use_preedit(shown.is_some());
		let (weak, k) = (Rc::downgrade(&im.0), keys.downgrade());
		context.connect_commit(move |_, text| {
			let (Some(im), Some(k)) = (weak.upgrade(), k.upgrade()) else {
				return;
			};
			if im.own.get().is_some_and(|c| text.chars().eq([c])) {
				im.plain.set(true);
				return;
			}
			im.delivers.set(true);
			for c in text.chars() {
				let key = super::keypad::char_key(c).into_glib();
				k.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &gdk::ModifierType::empty()]);
			}
			im.delivers.set(false);
		});
		let weak = Rc::downgrade(&im.0);
		context.connect_preedit_changed(move |context| {
			let Some(im) = weak.upgrade() else { return };
			let text = context.preedit_string().0.to_string();
			if *im.preedit.borrow() != text {
				im.preedit.replace(text);
				if let Some(shown) = &shown {
					shown();
				}
			}
		});
		// The input method also follows the modifier keys, and those when they go up.
		let weak = Rc::downgrade(&im.0);
		keys.connect_key_released(move |k, _, _, _| {
			if let (Some(im), Some(e)) = (weak.upgrade(), k.current_event()) {
				im.context.filter_keypress(&e);
			}
		});
		let focus = gtk::EventControllerFocus::new();
		let (weak, client) = (Rc::downgrade(&im.0), w.as_ref().downgrade());
		focus.connect_enter(move |_| {
			if let Some(im) = weak.upgrade() {
				im.context.set_client_widget(client.upgrade().as_ref());
				im.context.focus_in();
			}
		});
		let weak = Rc::downgrade(&im.0);
		focus.connect_leave(move |_| {
			if let Some(im) = weak.upgrade() {
				// An input method may hand over what it has at this point.
				im.context.focus_out();
				im.context.reset();
				im.context.set_client_widget(None::<&gtk::Widget>);
			}
		});
		w.as_ref().add_controller(focus);
		im
	}

	/// Offer the key press that `keys` delivers; `true` when the input method took it.
	pub fn takes(&self, keys: &gtk::EventControllerKey) -> bool {
		let im = &self.0;
		let event = keys.current_event().and_then(|e| e.downcast::<gdk::KeyEvent>().ok());
		// A key of the on-screen keypad has no event.
		let Some(event) = event.filter(|_| !im.delivers.get()) else {
			return false;
		};
		im.own.set(event.keyval().to_unicode());
		im.plain.set(false);
		let taken = im.context.filter_keypress(&event);
		im.own.set(None);
		taken && !im.plain.get()
	}

	/// The text being composed, which is not in the widget yet.
	pub fn preedit(&self) -> String {
		self.0.preedit.borrow().clone()
	}

	/// Whether text is being composed: Enter, Escape and the arrows then belong to the input method.
	pub fn composes(&self) -> bool {
		!self.0.preedit.borrow().is_empty()
	}

	/// Give up the text being composed.
	pub fn reset(&self) {
		if self.composes() {
			self.0.context.reset();
		}
	}

	/// Where the text goes in the widget; an input method opens its list of words there.
	pub fn set_place(&self, x: f64, y: f64, height: f64) {
		self.0
			.context
			.set_cursor_location(&gdk::Rectangle::new(x as i32, y as i32, 1, height.ceil() as i32));
	}
}

/// What a key types into a text field it opens: its character, or nothing yet for a dead key and Compose, which wait
/// for the next key. `None` for every other key.
pub fn typed(key: gdk::Key) -> Option<String> {
	match key.to_unicode() {
		Some(c) => (!c.is_control()).then(|| c.to_string()),
		None => {
			let waits = key == gdk::Key::Multi_key || key.name().is_some_and(|n| n.starts_with("dead_"));
			waits.then(String::new)
		}
	}
}

/// `keys` opened `entry` with the text that `key` types ([`typed`]): give the key press itself to the entry instead,
/// so that its input method starts with it. A key of the on-screen keypad has no event and stays as it is.
pub fn hand_over(keys: &gtk::EventControllerKey, key: gdk::Key, entry: &gtk::Entry) {
	let (Some(text), Some(field), true) = (typed(key), entry.delegate(), keys.current_event().is_some()) else {
		return;
	};
	let end = entry.text().chars().count() as i32;
	entry.delete_text(end - text.chars().count() as i32, end);
	if !keys.forward(&field.upcast::<gtk::Widget>()) {
		let mut at = i32::from(entry.text_length());
		entry.insert_text(&text, &mut at);
		entry.set_position(at);
	}
}

/// Follows whether `w` (an entry, a text field or a text view) composes text, for handlers that see the keys first.
pub fn composing(w: &impl IsA<gtk::Widget>) -> Rc<Cell<bool>> {
	let composing = Rc::new(Cell::new(false));
	let c = composing.clone();
	let w: &gtk::Widget = w.as_ref();
	if let Some(view) = w.downcast_ref::<gtk::TextView>() {
		view.connect_preedit_changed(move |_, text| c.set(!text.is_empty()));
	} else if let Some(field) = w
		.downcast_ref::<gtk::Editable>()
		.and_then(|e| e.delegate())
		.and_downcast::<gtk::Text>()
	{
		field.connect_preedit_changed(move |_, text| c.set(!text.is_empty()));
	}
	composing
}
