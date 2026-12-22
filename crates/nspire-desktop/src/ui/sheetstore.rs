//! Stores of a Lists & Spreadsheet page: the engine computes their values, then they go into the document as one step.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use async_channel::{Receiver, TryRecvError};
use gtk::glib;
use gtk::prelude::*;
use nspire_cas::Definition;
use nspire_doc::PaneId;
use nspire_doc::apps::{App, Cell, ListsEdit, Spreadsheet};

use super::dialogs;
use super::editor::DocTab;
use super::lists::{Inner, ListsView, commit, first_free, pane_edits};
use crate::model::lists::{self as model, DrawnTest};

/// How long Save, Close and Undo wait for the values of what was just typed.
const WAIT: Duration = Duration::from_secs(5);

/// The undo step of the values a moving slider records.
const LIVE: &str = "Data Capture";

/// What the engine answers: the edits, the problem's variables before and after, and a drawn test's values.
struct Answer {
	result: Result<Vec<ListsEdit>, String>,
	before: Vec<(String, Definition)>,
	after: Vec<(String, Definition)>,
	test: Option<(DrawnTest, Vec<String>)>,
}

/// What waits for the answer.
struct Waiting {
	edits: Vec<ListsEdit>,
	/// The cells the engine computes, without a value.
	cells: Vec<(usize, Cell)>,
	/// The run records values of Data Capture columns.
	captures: bool,
	/// See [`model::Run::live`].
	live: bool,
	/// The edits went into the document without the values.
	stored: Option<Vec<ListsEdit>>,
}

/// A store under way.
pub struct Pending {
	answer: Receiver<Answer>,
	pane: PaneId,
	view: Weak<Inner>,
	waiting: RefCell<Option<Waiting>>,
}

/// Computes a run on the problem's engine; its results go into the document with its edits as one step, even when
/// the view is gone by then (page changed). Edits that change nothing are dropped.
pub(super) fn spawn(tab: &DocTab, pane: PaneId, view: Weak<Inner>, run: model::Run) {
	let settings = tab.doc.borrow().display_settings();
	let model::Run {
		names,
		jobs,
		values,
		edits,
		test,
		live,
	} = run;
	let cells = jobs.iter().filter_map(|j| match j {
		model::Job::Cell(column, row, formula) => Some((
			*column,
			Cell {
				row: *row,
				formula: formula.clone(),
				data: String::new(),
			},
		)),
		_ => None,
	});
	let waiting = Waiting {
		cells: cells.collect(),
		captures: jobs.iter().any(|j| matches!(j, model::Job::Capture(..))),
		live,
		edits,
		stored: None,
	};
	let answer = tab.cas(pane.problem).start(move |c| {
		// A statistics column stores stat., its StatN. copy and the function of Save RegEqn to in the problem, as TI
		// does. The lists of the page go into the document with its cells.
		let own: Vec<String> = names.iter().map(|n| n.1.clone()).collect();
		let stored = |c: &mut _| -> Vec<_> {
			let all: Vec<(String, Definition)> = nspire_cas::Cas::definitions(c);
			let list = |n: &str| own.iter().any(|o| nspire_doc::sym::same_name(o, n));
			all.into_iter().filter(|(n, _)| !list(n)).collect()
		};
		let before = stored(c);
		let test = test.map(|t| {
			let held = model::argument_values(c, &t.args, &values, &settings);
			(t, held)
		});
		let result = model::compute(c, &names, jobs, values, &settings);
		Answer {
			result,
			before,
			after: stored(c),
			test,
		}
	});
	let Some(answer) = answer else { return };
	let store = Rc::new(Pending {
		answer: answer.clone(),
		pane,
		view,
		waiting: RefCell::new(Some(waiting)),
	});
	tab.stores.borrow_mut().push(store.clone());
	let tab = tab.downgrade();
	glib::spawn_future_local(async move {
		// An error: `settle` took the answer, or the engine ended.
		let answer = answer.recv().await;
		let Some(tab) = tab.upgrade() else { return };
		tab.stores.borrow_mut().retain(|s| !Rc::ptr_eq(s, &store));
		if let Ok(answer) = answer {
			store.finish(&tab, answer);
		}
	});
}

/// Before Save, Close, Undo and Redo: the stores under way go into the document. One whose values take longer than
/// [`WAIT`] goes in without them; they follow as a step of their own, and nothing waits for that one again.
pub(super) fn settle(tab: &DocTab) {
	let end = Instant::now() + WAIT;
	let stores = tab.stores.borrow().clone();
	for store in stores {
		let bare = store.waiting.borrow().as_ref().is_some_and(|w| w.stored.is_some());
		loop {
			match store.answer.try_recv() {
				Ok(answer) => store.finish(tab, answer),
				Err(TryRecvError::Empty) if !bare && Instant::now() < end => {
					std::thread::sleep(Duration::from_millis(2));
					continue;
				}
				Err(TryRecvError::Empty) => store.store_bare(tab),
				Err(TryRecvError::Closed) => {}
			}
			break;
		}
	}
}

/// Whether the page still holds what `edits` stored: Undo may have taken it back.
fn stands(sheet: &Spreadsheet, edits: &[ListsEdit]) -> bool {
	edits.iter().all(|e| match e {
		ListsEdit::SetCell { column, cell } => {
			let col = sheet.columns.get(*column);
			col.and_then(|c| c.cell(cell.row))
				.is_some_and(|c| c.formula == cell.formula)
		}
		ListsEdit::SetColumnFormula { column, formula } => {
			sheet.columns.get(*column).is_some_and(|c| c.formula == *formula)
		}
		_ => true,
	})
}

impl Pending {
	fn view(&self) -> Option<ListsView> {
		let view = self.view.upgrade().map(ListsView);
		view.filter(|v| !v.is_detached())
	}

	fn sheet(&self, tab: &DocTab) -> Option<Spreadsheet> {
		match tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			Ok(App::Lists(s)) => Some(s),
			_ => None,
		}
	}

	fn finish(&self, tab: &DocTab, answer: Answer) {
		let Some(w) = self.waiting.take() else { return };
		let pane = self.pane;
		let now = self.sheet(tab);
		if let (Some(stored), Some(now)) = (&w.stored, &now)
			&& !stands(now, stored)
		{
			return;
		}
		let (mut edits, mut later, mut show) = (w.edits, Vec::new(), None);
		if let (Some((t, held)), Ok(_)) = (answer.test, &answer.result) {
			let first = first_free(tab, pane.problem);
			if let Some(d) = model::draw(&t, &held, first) {
				(later, show) = pane_edits(tab, pane, t.column, t.row, d);
			}
		}
		let variables = {
			let doc = tab.doc.borrow();
			let vars = doc.problem(pane.problem).map(|p| p.variables()).unwrap_or_default();
			crate::model::doc::variable_edits(pane.problem, &vars, &answer.before, &answer.after)
		};
		let view = self.view();
		match answer.result {
			Ok(mut more) => {
				let mut moved = Vec::new();
				if let Some(now) = now.as_ref().filter(|_| w.captures) {
					moved = model::place_captured(now, &mut more);
				}
				edits.extend(more);
				if let Some(now) = &now {
					model::drop_unchanged(now, &mut edits);
				}
				if edits.is_empty()
					&& later.is_empty()
					&& let Some(v) = &view
				{
					v.reload(tab);
				}
				let label = if w.live { LIVE } else { "Edit Spreadsheet" };
				// One undo takes a run of recorded values back.
				let run = w.live && tab.doc.borrow().undo_label() == Some(LIVE);
				let before = tab.newest_step().filter(|_| run);
				if commit(tab, pane, view.as_ref(), label, edits, variables, later) {
					tab.join(before);
					if let Some(page) = show {
						tab.go_to(page);
					}
				}
				if let Some(sheet) = self.sheet(tab).filter(|_| !moved.is_empty()) {
					let jobs = model::dependents(&sheet, &moved);
					let mut run = model::Run::new(&sheet, jobs, Vec::new());
					run.live = w.live;
					spawn(tab, pane, self.view.clone(), run);
				}
			}
			Err(msg) => {
				if let Some(v) = &view {
					v.reload(tab);
				}
				if let Some(w) = tab.window() {
					dialogs::show_error(w.win.upcast_ref(), msg);
				}
			}
		}
	}

	/// The typed text goes into the document now, its values later.
	fn store_bare(&self, tab: &DocTab) {
		let mut waiting = self.waiting.borrow_mut();
		let Some(w) = waiting.as_mut().filter(|w| w.stored.is_none()) else {
			return;
		};
		let now = self.sheet(tab).unwrap_or_default();
		let mut edits = std::mem::take(&mut w.edits);
		// A formula the page holds already keeps its value until the new one comes.
		edits.extend(w.cells.iter().filter_map(|(column, cell)| {
			let held = now.columns.get(*column).and_then(|c| c.cell(cell.row));
			let new = held.is_none_or(|h| h.formula != cell.formula);
			new.then(|| ListsEdit::SetCell {
				column: *column,
				cell: cell.clone(),
			})
		}));
		w.stored = Some(edits.clone());
		drop(waiting);
		commit(
			tab,
			self.pane,
			self.view().as_ref(),
			"Edit Spreadsheet",
			edits,
			Vec::new(),
			Vec::new(),
		);
	}
}
