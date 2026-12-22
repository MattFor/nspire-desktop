//! TI's Scratchpad: a Calculator page and a Graphs page outside every document, for the keypad's `scratch` key and
//! home popup (ui-reference 12.4.1). It is a document tab that never asks to be saved: closing the tab keeps its
//! contents until the app ends. Save copies them to a document.

use gtk::prelude::*;
use nspire_doc::{Document, Edit, NewApp, PageId, PaneId, ProblemClip};

use super::editor::DocTab;
use super::window::Window;
use super::wizards::{CHECKED, Input, choice, form};

/// Its name, and what its document tab shows.
pub const NAME: &str = "Scratchpad";

/// Its two pages, as TI's home screen names them.
pub const PAGES: [&str; 2] = ["Calculate", "Graph"];

impl Window {
	/// Whether `tab` is the Scratchpad.
	pub fn is_scratchpad(&self, tab: &DocTab) -> bool {
		self.scratchpad.borrow().as_ref() == Some(tab)
	}

	/// Save in the Scratchpad, TI's `Save to Document...`: the pages chosen go to a new document or to the one shown
	/// last. There they are a problem of their own, so no variable of that document changes. The Scratchpad keeps
	/// its contents. `false` when it is cancelled.
	pub async fn save_scratchpad(&self, tab: &DocTab) -> bool {
		let current = self.last_document().filter(|t| !t.is_read_only());
		let mut places = vec!["New Document".to_owned()];
		places.extend(current.iter().map(|_| "Current Document".to_owned()));
		let last = places.len() - 1;
		let page = |label: &str| {
			let c = gtk::CheckButton::builder().active(true).build();
			(label.to_owned(), Input::Check(c))
		};
		let rows = vec![
			page(PAGES[0]),
			page(PAGES[1]),
			("Save to:".to_owned(), Input::Pick(choice(places, last), vec![0, 1])),
		];
		let check = |v: &[String]| match v {
			[a, b, _] if a != CHECKED && b != CHECKED => {
				Err(("Save to Document", "Choose Calculate, Graph or both.".into()))
			}
			_ => Ok(()),
		};
		let Some(v) = form(self.win.upcast_ref(), "Save to Document", rows, check).await else {
			return false;
		};
		let clip = match scratch_problem(tab, [v[0] == CHECKED, v[1] == CHECKED]) {
			Ok(c) => c,
			Err(e) => {
				super::dialogs::error(&self.win, &e).await;
				return false;
			}
		};
		if let Some(t) = current.filter(|_| v[2] == "1") {
			t.paste_problem(clip);
			self.show_tab(&t);
		} else {
			let t = self.new_document_sized(tab.doc.borrow().page_size_kind());
			t.transaction("Save to Document", only(clip), None, false);
		}
		true
	}

	/// Show the Scratchpad at `page` of [`PAGES`], or at the page it was left at.
	pub fn show_scratchpad(&self, page: Option<usize>) {
		let kept = self.scratchpad.borrow().clone();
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

	/// `Clear Scratchpad`: both pages empty again, without a question as in TI. Undo brings them back.
	pub fn clear_scratchpad(&self) {
		let Some(tab) = self.scratchpad.borrow().clone() else {
			return;
		};
		if let Ok(clip) = self.scratch_pages().copy_problem(0) {
			tab.transaction("Clear Scratchpad", only(clip), None, false);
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

/// The edits that put `problem` in place of a document's one problem.
fn only(problem: ProblemClip) -> Vec<Edit> {
	vec![
		Edit::PasteProblem { at: 1, problem },
		Edit::DeleteProblem { problem: 0 },
	]
}

/// The Scratchpad's problem with the pages `keep` names.
fn scratch_problem(tab: &DocTab, keep: [bool; 2]) -> Result<ProblemClip, String> {
	let mut doc = Document::open(&tab.bytes()?).map_err(|e| e.to_string())?;
	for page in [1, 0] {
		if !keep[page] {
			let page = PageId { problem: 0, page };
			doc.apply(Edit::DeletePage { page }).map_err(|e| e.to_string())?;
		}
	}
	doc.copy_problem(0).map_err(|e| e.to_string())
}
