//! Cut, Copy and Paste of cells in the Lists & Spreadsheet grid.

use std::cell::RefCell;

use gtk::{gio, glib, prelude::*};

use super::{
	dialogs,
	lists::{ListsView, TOO_MANY_COLUMNS, TOO_MANY_ROWS},
};
use crate::model::{
	lists::{Pos, Selection},
	sheetclip::{Clip, copy, parse, paste},
};

/// TI's message when the copied cells and the selection differ in size.
const SIZES: &str = "The contents cannot be pasted because the copy and paste areas have incompatible sizes.";

thread_local! {
	/// The cells copied last: their formulas, for as long as the clipboard holds their text.
	static CLIP: RefCell<Option<Clip>> = const { RefCell::new(None) };
}

impl ListsView {
	fn editable(&self) -> bool {
		self.table().is_none() && self.tab.upgrade().is_some_and(|t| !t.is_read_only())
	}

	/// Put the selected cells on the clipboard; whether there were any.
	pub fn copy(&self) -> bool {
		if let Some(t) = self.table() {
			return t.copy();
		}
		let s = self.selection();
		let clip = copy(&self.sheet(), &s).or_else(|| {
			// A name or a column formula, as its text.
			let text = Some(self.cell_text(s.cursor)).filter(|t| s.anchor == s.cursor && !t.is_empty())?;
			Some(Clip {
				text: text.clone(),
				from: (s.cursor.column()?, 1),
				cells: vec![vec![text]],
			})
		});
		if let Some(c) = &clip {
			self.grid.clipboard().set_text(&c.text);
		}
		let copied = clip.is_some();
		if copied {
			CLIP.set(clip);
		}
		copied
	}

	/// Copy the selected cells and empty them.
	pub fn cut(&self) {
		if self.editable() && self.copy() {
			self.clear_selection();
		}
	}

	/// Store the clipboard's cells from the selection on, as one step.
	pub fn paste(&self) {
		if !self.editable() {
			return;
		}
		let weak = self.weak();
		self.grid
			.clipboard()
			.read_text_async(None::<&gio::Cancellable>, move |r| {
				if let (Some(v), Ok(Some(text))) = (weak.upgrade().map(ListsView), r) {
					v.paste_text(&text);
				}
			});
	}

	fn paste_text(&self, text: &str) {
		let s = self.selection();
		let own = CLIP.with_borrow(|c| {
			let c = c.as_ref().filter(|c| c.text == text)?;
			Some((c.cells.clone(), c.from))
		});
		let (cells, from) = own.map_or_else(|| (parse(text), None), |(cells, from)| (cells, Some(from)));
		if s.anchor == s.cursor
			&& s.cursor.row < 1
			&& !s.columns()
			&& let [row] = cells.as_slice()
			&& let [one] = row.as_slice()
		{
			self.store(s.cursor, one.trim_matches('"'));
			return;
		}
		let Some(win) = self.root.root().and_downcast::<gtk::Window>() else {
			return;
		};
		let Some(plan) = paste(&cells, from, &s) else {
			glib::spawn_future_local(async move {
				dialogs::ask(&win, "Cannot Paste", SIZES, &["OK"], 0).await;
			});
			return;
		};
		let weak = self.weak();
		glib::spawn_future_local(async move {
			for (over, (title, message)) in [(plan.past_z, TOO_MANY_COLUMNS), (plan.past_end, TOO_MANY_ROWS)] {
				if over && !dialogs::proceed(&win, title, message).await {
					return;
				}
			}
			let Some(v) = weak.upgrade().map(ListsView) else { return };
			let at = |e: Option<&(usize, u32, String)>| e.map(|&(c, r, _)| Pos::new(c as i32, r as i32));
			let area = at(plan.entries.first()).zip(at(plan.entries.last()));
			v.store_over(plan.entries, move |v| {
				// The pasted cells are the new selection, as in TI.
				if let Some((cursor, anchor)) = area {
					v.select(Selection { cursor, anchor });
				}
			});
		});
	}
}
