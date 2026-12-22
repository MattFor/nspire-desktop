//! Actions ▸ Insert Text, Hide Text and Show Text: texts a user puts on a page.

use gtk::{gdk, glib, prelude::*};
use nspire_doc::apps::{DataStatsEdit, UserText, new_text_id};
use std::rc::Rc;

use super::{DataStatsView, model};

/// A text box being typed in.
pub(super) struct TextEntry {
	text: UserText,
	view: gtk::TextView,
}

/// A text being dragged: the text, the press, and how far it moved in pixels.
pub(super) struct TextDrag {
	text: UserText,
	from: (f64, f64),
	by: (f64, f64),
}

impl DataStatsView {
	/// The page's texts.
	fn texts(&self) -> Vec<UserText> {
		let s = self.state.borrow();
		let plot = s.page.as_ref().and_then(|p| p.plots.first());
		plot.map(|p| p.texts.clone()).unwrap_or_default()
	}

	/// The selected text.
	pub(super) fn selected_text(&self) -> Option<UserText> {
		let id = match self.state.borrow().selected {
			Some(model::Selected::Text(id)) => id,
			_ => return None,
		};
		self.texts().into_iter().find(|t| t.id == id)
	}

	/// The menu's second action: its label and whether it is on (strings 49 and 50).
	pub(super) fn hide_item(&self) -> (String, bool) {
		let selected = self.selected_text().is_some();
		let hidden = self.texts().iter().any(|t| !t.shown);
		let label = if hidden && !selected { "Show Text" } else { "Hide Text" };
		(label.to_owned(), selected || hidden)
	}

	/// Actions ▸ Hide Text on the selected text, or Show Text on the hidden ones.
	pub(super) fn hide_text(&self) {
		let (label, _) = self.hide_item();
		let show = label == "Show Text";
		let texts = match self.selected_text() {
			Some(t) => vec![t],
			None => self.texts().into_iter().filter(|t| !t.shown).collect(),
		};
		let edits = texts
			.into_iter()
			.map(|t| DataStatsEdit::Text(t.id, Some(UserText { shown: show, ..t })))
			.collect::<Vec<_>>();
		if !edits.is_empty() && self.step(&label, edits) {
			self.select(None);
		}
	}

	/// Handheld pixels to the page's.
	fn scale(&self) -> (f64, f64) {
		(
			f64::from(self.area.width().max(1)) / model::PAGE.0,
			f64::from(self.area.height().max(1)) / model::PAGE.1,
		)
	}

	/// Actions ▸ Insert Text: TI's empty box, 63 by 54 near the plot's middle, with the cursor in it.
	pub(super) fn insert_text(&self) {
		if self.tab.upgrade().is_none_or(|t| t.is_read_only()) {
			return;
		}
		let (sx, sy) = self.scale();
		let (left, bottom) = {
			let s = self.state.borrow();
			s.scene.bands.first().map_or((0.0, 170.0), |b| (b.2 / sx, b.3 / sy))
		};
		let (x, y) = ((left + model::PAGE.0) / 2.0 - 28.0, 0.4 * bottom);
		let texts = self.texts();
		self.edit_text(UserText {
			id: new_text_id(&texts),
			shown: true,
			area: [x, y, x + 63.0, y + 54.0],
			text: String::new(),
		});
	}

	/// Opens the box of a text for typing. Escape or a click elsewhere ends it.
	fn edit_text(&self, text: UserText) {
		self.end_text();
		let view = gtk::TextView::new();
		view.set_wrap_mode(gtk::WrapMode::WordChar);
		view.add_css_class("datastats-legend");
		view.add_css_class("datastats-mark");
		view.update_property(&[gtk::accessible::Property::Label("Text")]);
		view.buffer().set_text(&text.text);
		let (sx, sy) = self.scale();
		let [left, top, right, bottom] = text.area;
		view.set_size_request(((right - left) * sx) as i32, ((bottom - top) * sy) as i32);
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		let composing = super::super::im::composing(&view);
		keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
			Some(v) if key == gdk::Key::Escape && !composing.get() => {
				let v = DataStatsView(v);
				v.end_text();
				v.area.grab_focus();
				glib::Propagation::Stop
			}
			_ => glib::Propagation::Proceed,
		});
		view.add_controller(keys);
		let focus = gtk::EventControllerFocus::new();
		let weak = Rc::downgrade(&self.0);
		focus.connect_leave(move |_| {
			// After the event: taking the box away inside it upsets GTK's focus.
			let weak = weak.clone();
			glib::idle_add_local_once(move || {
				if let Some(v) = weak.upgrade().map(DataStatsView)
					&& v.text_entry().is_some_and(|e| !e.has_focus())
				{
					v.end_text();
				}
			});
		});
		view.add_controller(focus);
		self.marks.put(&view, left * sx, top * sy);
		*self.typing.borrow_mut() = Some(TextEntry {
			text,
			view: view.clone(),
		});
		self.relayout();
		view.grab_focus();
	}

	/// The open text box.
	pub fn text_entry(&self) -> Option<gtk::TextView> {
		self.typing.borrow().as_ref().map(|t| t.view.clone())
	}

	/// Ends typing: the text goes on the page as one undo step. An empty text goes away.
	pub(in crate::ui) fn end_text(&self) -> bool {
		let Some(TextEntry { text, view }) = self.typing.borrow_mut().take() else {
			return false;
		};
		let buffer = view.buffer();
		let typed = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).to_string();
		self.marks.remove(&view);
		let known = self.texts().iter().any(|t| t.id == text.id);
		let id = text.id;
		if typed.trim().is_empty() {
			if known {
				self.step("Remove Text", vec![DataStatsEdit::Text(id, None)]);
			}
		} else if typed != text.text {
			let label = if known { "Edit Text" } else { "Insert Text" };
			self.step(
				label,
				vec![DataStatsEdit::Text(id, Some(UserText { text: typed, ..text }))],
			);
		}
		self.relayout();
		true
	}

	/// Forgets what is being typed: the page goes away.
	pub(in crate::ui) fn drop_typing(&self) {
		self.typing.borrow_mut().take();
	}

	/// The text typed in now, which the page does not draw.
	pub(super) fn typed_id(&self) -> Option<u32> {
		self.typing.borrow().as_ref().map(|t| t.text.id)
	}

	/// A press at `(x, y)` takes the text there, if any (true), and selects it. A second press opens it for typing.
	pub(super) fn press_text(&self, x: f64, y: f64) -> bool {
		self.end_text();
		let Some(text) = self.text_at(x, y) else {
			return false;
		};
		let id = text.id;
		self.state.borrow_mut().text = Some(TextDrag {
			text,
			from: (x, y),
			by: (0.0, 0.0),
		});
		self.area.grab_focus();
		self.select(Some(model::Selected::Text(id)));
		true
	}

	/// The text at a place of the page.
	pub(super) fn text_at(&self, x: f64, y: f64) -> Option<UserText> {
		let (sx, sy) = self.scale();
		self.texts().into_iter().rev().find(|t| {
			let [left, top, right, bottom] = t.area;
			t.shown && (left * sx..=right * sx).contains(&x) && (top * sy..=bottom * sy).contains(&y)
		})
	}

	/// The pointer moves with a text.
	pub(super) fn drag_text(&self, x: f64, y: f64) -> bool {
		{
			let mut s = self.state.borrow_mut();
			let Some(d) = s.text.as_mut() else {
				return false;
			};
			d.by = (x - d.from.0, y - d.from.1);
		}
		self.relayout();
		true
	}

	/// The pointer lets a text go: a move is one undo step.
	pub(super) fn drop_text(&self) -> bool {
		let Some(d) = self.state.borrow_mut().text.take() else {
			return false;
		};
		if d.by.0.hypot(d.by.1) >= 3.0 {
			let area = self.moved(&d);
			let text = UserText { area, ..d.text };
			self.step("Move Text", vec![DataStatsEdit::Text(text.id, Some(text))]);
		} else {
			self.relayout();
		}
		true
	}

	/// The place of a dragged text, kept on the page.
	fn moved(&self, d: &TextDrag) -> [f64; 4] {
		let (sx, sy) = self.scale();
		let [left, top, right, bottom] = d.text.area;
		let (w, h) = (right - left, bottom - top);
		let x = (left + d.by.0 / sx).clamp(0.0, (model::PAGE.0 - w).max(0.0));
		let y = (top + d.by.1 / sy).clamp(0.0, (model::PAGE.1 - h).max(0.0));
		[x, y, x + w, y + h]
	}

	/// Opens the selected text for typing (Enter or a double click).
	pub(super) fn open_text(&self) -> bool {
		let Some(text) = self.selected_text().filter(|t| t.shown) else {
			return false;
		};
		self.state.borrow_mut().text = None;
		self.edit_text(text);
		true
	}

	/// The labels of the page's texts, placed.
	pub(super) fn text_labels(&self) -> Vec<gtk::Label> {
		let typed = self.typed_id();
		let selected = self.selected_text().map(|t| t.id);
		let (sx, sy) = self.scale();
		let texts = self.texts().into_iter().filter(|t| t.shown && Some(t.id) != typed);
		texts
			.map(|t| {
				let s = self.state.borrow();
				let dragged = s.text.as_ref().filter(|d| d.text.id == t.id);
				let [left, top, right, bottom] = dragged.map_or(t.area, |d| self.moved(d));
				let l = super::label(&t.text, "datastats-mark");
				l.add_css_class("datastats-halo");
				l.set_wrap(true);
				l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
				l.set_max_width_chars(1);
				l.set_xalign(0.0);
				l.set_yalign(0.0);
				l.set_size_request(((right - left) * sx) as i32, ((bottom - top) * sy) as i32);
				if Some(t.id) == selected {
					l.add_css_class("datastats-legend");
				}
				self.marks.put(&l, left * sx, top * sy);
				l
			})
			.collect()
	}
}
