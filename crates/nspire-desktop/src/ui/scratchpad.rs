//! TI's Scratchpad: a Calculator page and a Graphs page outside every document, for the keypad's `scratch` key and
//! home popup (ui-reference 12.4.1). It is a document tab that never asks to be saved: closing the tab keeps its
//! contents until the app ends. Saved under a name, it becomes that document and the next Scratchpad is empty.

use nspire_doc::{Document, Edit, NewApp, PageId, PaneId};

use super::editor::DocTab;
use super::window::Window;

/// Its name, and what its document tab shows.
pub const NAME: &str = "Scratchpad";

/// Its two pages, as TI's home screen names them.
pub const PAGES: [&str; 2] = ["Calculate", "Graph"];

impl Window {
	/// Whether `tab` is the Scratchpad.
	pub fn is_scratchpad(&self, tab: &DocTab) -> bool {
		tab.path().is_none() && self.scratchpad.borrow().as_ref() == Some(tab)
	}

	/// Show the Scratchpad at `page` of [`PAGES`], or at the page it was left at.
	pub fn show_scratchpad(&self, page: Option<usize>) {
		let kept = self.scratchpad.borrow().clone().filter(|t| self.is_scratchpad(t));
		let tab = kept.unwrap_or_else(|| {
			let tab = DocTab::new(self, self.scratch_pages(), NAME, None);
			*self.scratchpad.borrow_mut() = Some(tab.clone());
			// Its page names, now that it is the Scratchpad.
			tab.refresh_window();
			tab
		});
		if self.tabs().contains(&tab) {
			self.show_tab(&tab);
		} else {
			self.add_tab(&tab);
		}
		if let Some(page) = page {
			tab.go_to(PageId { problem: 0, page });
		}
		tab.focus_page();
	}

	/// The `scratch` key: the Scratchpad, then its other page.
	pub fn toggle_scratchpad(&self) {
		let shown = self.current_tab().filter(|t| self.is_scratchpad(t));
		self.show_scratchpad(shown.map(|t| usize::from(t.page().page == 0)));
	}

	/// The document shown last, the Scratchpad left out.
	pub fn last_document(&self) -> Option<DocTab> {
		let open: Vec<DocTab> = self.tabs().into_iter().filter(|t| !self.is_scratchpad(t)).collect();
		let last = self.last_document.borrow().as_ref().and_then(|t| t.upgrade());
		last.filter(|t| open.contains(t)).or_else(|| open.last().cloned())
	}

	/// The home screen's `Current`: back to that document.
	pub fn show_last_document(&self) {
		if let Some(t) = self.last_document() {
			self.show_tab(&t);
			t.focus_page();
		}
	}

	fn scratch_pages(&self) -> Document {
		let mut doc = Document::empty();
		let pane = PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		};
		let graph = PageId { problem: 0, page: 1 };
		for edit in [
			Edit::SetPageSize {
				size: self.config.borrow().new_page_size(),
			},
			Edit::InsertApp {
				pane,
				app: NewApp::Calculator,
			},
			Edit::AddPage {
				at: graph,
				app: Some(NewApp::Graphs),
			},
		] {
			// None of these can fail on a new document; a page size it already has is refused.
			let _ = doc.apply(edit);
		}
		doc.clear_history();
		doc
	}
}
