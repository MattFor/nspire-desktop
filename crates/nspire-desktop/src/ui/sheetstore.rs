//! Stores of a Lists & Spreadsheet page: the engine computes their values, then they go into the document as one step.

use std::cell::{self, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::cas::CasWorker;
use async_channel::{Receiver, TryRecvError};
use gtk::glib;
use gtk::prelude::*;
use nspire_cas::{GiacCas, Variable};
use nspire_doc::apps::{App, Cell, ListsEdit, Spreadsheet};
use nspire_doc::{Change, Edit, PageId, PaneId};

use super::dialogs;
use super::editor::DocTab;
use super::lists::{Inner, ListsView, commit, first_free, pane_edits};
use crate::model::lists::{self as model, DrawnTest};

/// How long Save, Close and Undo wait for the values of what was just typed.
const WAIT: Duration = Duration::from_secs(5);
/// How long an edit that moves cells waits for them.
const WAIT_MOVE: Duration = Duration::from_millis(500);

/// The undo step of the values a moving slider records.
const LIVE: &str = "Data Capture";

/// What the engine answers: the edits, the problem's variables before and after, and a drawn test's values.
struct Answer {
	result: Result<Vec<ListsEdit>, String>,
	before: Vec<Variable>,
	after: Vec<Variable>,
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
	/// See [`model::Run::follows`].
	follows: Option<u64>,
	/// The edits went into the document without the values.
	stored: Option<Vec<ListsEdit>>,
}

/// Values that a run computed, by column and row.
type Values = HashMap<(usize, u32), String>;

/// The values of a run under way, those of its cells that another run may read, what closes when it has ended, and
/// its engine.
type Earlier = (Arc<Mutex<Values>>, HashSet<(usize, u32)>, Receiver<()>, CasWorker);

/// Runs that follow the step `was`, which is the step `now` since it was joined with one after it.
pub(super) fn newest_was(tab: &DocTab, was: Option<u64>, now: Option<u64>) {
	for s in tab.stores.borrow().iter() {
		if let Some(w) = s.waiting.borrow_mut().as_mut()
			&& w.follows.is_some()
			&& w.follows == was
		{
			w.follows = now;
		}
	}
}

/// A store under way.
pub struct Pending {
	answer: Receiver<Answer>,
	/// Where its spreadsheet is, by the number `app`; `None` while that is gone.
	pane: cell::Cell<Option<PaneId>>,
	app: Option<u64>,
	view: Weak<Inner>,
	waiting: RefCell<Option<Waiting>>,
	/// The formulas it computes; row 0 is the column's.
	formulas: Vec<(usize, u32, String)>,
	/// Its values, once the engine has them: a run that started meanwhile reads them.
	values: Arc<Mutex<Values>>,
	/// Closes when it has ended.
	end: Receiver<()>,
	/// The engine that it runs on.
	cas: CasWorker,
}

/// What the runs of the page that are still under way compute for `sheet`: their values, and the cells (row 0: the
/// column) that hold the same formula still.
fn under_way(tab: &DocTab, pane: PaneId, sheet: &Spreadsheet) -> Vec<Earlier> {
	let mut own: HashMap<(usize, u32), &str> = HashMap::new();
	if !tab.stores.borrow().iter().any(|s| s.pane.get() == Some(pane)) {
		return Vec::new();
	}
	for (c, col) in sheet.columns.iter().enumerate() {
		own.extend(col.formula.iter().map(|f| ((c, 0), f.as_str())));
		own.extend(col.cells.iter().map(|x| ((c, x.row), x.formula.as_str())));
	}
	let holds = |c: usize, row: u32, formula: &str| own.get(&(c, row)) == Some(&formula);
	(tab.stores.borrow().iter().filter(|s| s.pane.get() == Some(pane)))
		.map(|s| {
			let same = s.formulas.iter().filter(|(c, row, f)| holds(*c, *row, f));
			(
				s.values.clone(),
				same.map(|(c, row, _)| (*c, *row)).collect(),
				s.end.clone(),
				s.cas.clone(),
			)
		})
		.collect()
}

/// Puts what was typed on `pane` and still computes in `sheet`, which the document gave: cells without a value.
pub(super) fn add_waiting(tab: &DocTab, pane: PaneId, sheet: &mut Spreadsheet) {
	let mut typed: BTreeMap<(usize, u32), Option<Cell>> = BTreeMap::new();
	for s in tab.stores.borrow().iter().filter(|s| s.pane.get() == Some(pane)) {
		let waiting = s.waiting.borrow();
		let Some(w) = waiting.as_ref().filter(|w| w.stored.is_none()) else {
			continue;
		};
		for e in &w.edits {
			match e {
				ListsEdit::SetCell { column, cell } => {
					typed.insert((*column, cell.row), Some(cell.clone()));
				}
				ListsEdit::ClearCell { column, row } => {
					typed.insert((*column, *row), None);
				}
				ListsEdit::SetColumnFormula { column, formula } => {
					if let Some(c) = sheet.columns.get_mut(*column) {
						c.formula.clone_from(formula);
					}
				}
				_ => {}
			}
		}
		let cells = w.cells.iter().map(|(c, cell)| ((*c, cell.row), Some(cell.clone())));
		typed.extend(cells);
	}
	if typed.is_empty() {
		return;
	}
	for (c, col) in sheet.columns.iter_mut().enumerate() {
		col.cells.retain(|x| match typed.get(&(c, x.row)) {
			None => true,
			// A formula that the page has keeps its value until the new one comes.
			Some(Some(new)) if new.data.is_empty() && new.formula == x.formula => {
				typed.remove(&(c, x.row));
				true
			}
			Some(_) => false,
		});
	}
	for ((c, _), cell) in typed {
		if let (Some(col), Some(cell)) = (sheet.columns.get_mut(c), cell) {
			col.cells.push(cell);
		}
	}
}

/// The values of `edits`, a run's result.
fn computed(edits: &[ListsEdit]) -> Values {
	let mut out = Values::new();
	for e in edits {
		match e {
			ListsEdit::SetCell { column, cell } => {
				out.insert((*column, cell.row), cell.data.clone());
			}
			ListsEdit::SetColumnValues { column, values } => {
				// The head says that the column was computed, also when it is empty now.
				out.insert((*column, 0), String::new());
				out.extend((1..).zip(values).map(|(row, v)| ((*column, row), v.clone())));
			}
			_ => {}
		}
	}
	out
}

/// Computes a run on the problem's engine; its results go into the document with its edits as one step, even when
/// the view is gone by then (page changed). Edits that change nothing are dropped.
pub(super) fn spawn(tab: &DocTab, pane: PaneId, view: Weak<Inner>, run: model::Run) {
	let settings = tab.doc.borrow().display_settings();
	let earlier = match view.upgrade() {
		_ if !tab.stores.borrow().iter().any(|s| s.pane.get() == Some(pane)) => Vec::new(),
		Some(v) => under_way(tab, pane, &v.sheet.borrow()),
		None => match tab.doc.borrow().pane(pane).and_then(|p| p.app()) {
			Ok(App::Lists(mut s)) => {
				add_waiting(tab, pane, &mut s);
				under_way(tab, pane, &s)
			}
			_ => Vec::new(),
		},
	};
	let model::Run {
		names,
		jobs,
		mut values,
		edits,
		test,
		live,
		follows,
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
		follows,
		edits,
		stored: None,
	};
	let formulas = jobs.iter().filter_map(|j| match j {
		model::Job::Cell(c, row, f) => Some((*c, *row, f.clone())),
		model::Job::Column(c, f) | model::Job::Results(c, f) | model::Job::Follow(c, f) => Some((*c, 0, f.clone())),
		_ => None,
	});
	let formulas = formulas.collect();
	let shared = Arc::new(Mutex::new(Values::new()));
	let done = shared.clone();
	let (ended, end) = async_channel::bounded::<()>(1);
	let cas = tab.cas(pane.problem);
	let own = cas.clone();
	let answer = cas.start(move |c| {
		let _ended = ended;
		// A changed variable gives the page another engine, while a run before this one can still wait on the old one.
		for (found, cells, end, old) in earlier {
			own.wait_for(&old, &end);
			let found = found.lock().unwrap_or_else(PoisonError::into_inner);
			values.retain(|k, _| !(cells.contains(&(k.0, 0)) && found.contains_key(&(k.0, 0))));
			let taken = found
				.iter()
				.filter(|(k, _)| k.1 > 0 && (cells.contains(k) || cells.contains(&(k.0, 0))));
			values.extend(taken.map(|(k, v)| (*k, v.clone())));
		}
		// A statistics column stores stat., its StatN. copy and the function of Save RegEqn to in the problem, as TI
		// does. The lists of the page go into the document with its cells.
		let own: Vec<String> = names.iter().map(|n| n.1.clone()).collect();
		let stored = |c: &GiacCas| -> Vec<_> {
			let list = |n: &str| own.iter().any(|o| nspire_doc::sym::same_name(o, n));
			c.variables().into_iter().filter(|(n, ..)| !list(n)).collect()
		};
		let before = stored(c);
		let test = test.map(|t| {
			let held = model::argument_values(c, &t.args, &values, &settings);
			(t, held)
		});
		let result = model::compute(c, &names, jobs, values, &settings);
		if let Ok(edits) = &result {
			*done.lock().unwrap_or_else(PoisonError::into_inner) = computed(edits);
		}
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
		pane: cell::Cell::new(Some(pane)),
		app: tab.app_number(pane),
		view,
		waiting: RefCell::new(Some(waiting)),
		formulas,
		values: shared,
		end,
		cas,
	});
	tab.stores.borrow_mut().push(store.clone());
	let tab = tab.downgrade();
	glib::spawn_future_local(async move {
		// An error: `settle` took the answer, or the engine ended.
		let answer = answer.recv().await;
		let Some(tab) = tab.upgrade() else { return };
		tab.stores.borrow_mut().retain(|s| !Rc::ptr_eq(s, &store));
		if let Ok(answer) = answer {
			store.finish(&tab, answer, false);
		}
	});
}

/// After Undo and Redo: computes the cells whose values came only after the step that brought them.
pub(super) fn fill_bare(tab: &DocTab, changes: &[Change]) {
	if !tab.bare_steps.get() {
		return;
	}
	for c in changes {
		let Change::Pane(pane) = c else { continue };
		let sheet = match tab.doc.borrow().pane(*pane).and_then(|p| p.app()) {
			Ok(App::Lists(s)) => s,
			_ => continue,
		};
		if tab.stores.borrow().iter().any(|s| s.pane.get() == Some(*pane)) {
			continue;
		}
		let empty = without_value(&sheet);
		let mut jobs = model::all_formulas(&sheet);
		jobs.retain(|j| match j {
			model::Job::Cell(c, row, _) => empty.contains(&(*c, *row)),
			model::Job::Column(c, _) | model::Job::Follow(c, _) => empty.contains(&(*c, 0)),
			_ => false,
		});
		if !jobs.is_empty() {
			let mut run = model::Run::new(&sheet, jobs, Vec::new());
			run.follows = tab.newest_step();
			spawn(tab, *pane, Weak::new(), run);
		}
	}
}

/// Before Save, Close, Undo and Redo: the stores under way go into the document, those they start too. One whose values
/// take longer than [`WAIT`] goes in without them; they follow later, and nothing waits for that one again.
pub(super) fn settle(tab: &DocTab) {
	take_all(tab, false, WAIT);
}

/// [`settle`] before cells move, with a short wait: values that come later follow their cells.
pub(super) fn settle_cells(tab: &DocTab) {
	take_all(tab, false, WAIT_MOVE);
}

/// The same before an edit that moves pages. A drawn test can add a page, which the edit does not count: it is for
/// [`Held::place`] after the edit.
pub(super) fn settle_pages(tab: &DocTab) -> Vec<Held> {
	take_all(tab, true, WAIT)
}

fn take_all(tab: &DocTab, hold: bool, wait: Duration) -> Vec<Held> {
	let end = Instant::now() + wait;
	let first = tab.stores.borrow().clone();
	let (mut held, mut next) = (Vec::new(), 0);
	loop {
		let store = tab.stores.borrow().get(next).cloned();
		let Some(store) = store else { return held };
		if Instant::now() >= end && !first.iter().any(|s| Rc::ptr_eq(s, &store)) {
			return held;
		}
		let bare = store.waiting.borrow().as_ref().is_some_and(|w| w.stored.is_some());
		loop {
			match store.answer.try_recv() {
				Ok(answer) => {
					tab.stores.borrow_mut().retain(|s| !Rc::ptr_eq(s, &store));
					held.extend(store.finish(tab, answer, hold));
				}
				Err(TryRecvError::Empty) if !bare && Instant::now() < end => {
					std::thread::sleep(Duration::from_millis(2));
					continue;
				}
				Err(TryRecvError::Empty) => {
					store.store_bare(tab);
					next += 1;
				}
				Err(TryRecvError::Closed) => next += 1,
			}
			break;
		}
	}
}

/// What Draw adds beside the cell of `test`, whose arguments are `values`; and the page to show when that is a new one.
fn drawing(tab: &DocTab, pane: PaneId, test: &DrawnTest, values: &[String]) -> (Vec<Edit>, Option<PageId>) {
	model::draw(test, values, first_free(tab, pane.problem))
		.map(|d| pane_edits(tab, pane, test.column, test.row, d))
		.unwrap_or_default()
}

/// A drawn test that waits for an edit of the pages.
pub(super) struct Held {
	/// The number of its spreadsheet.
	app: Option<u64>,
	test: DrawnTest,
	values: Vec<String>,
}

impl Held {
	/// Draws beside the spreadsheet, which can be on another page now, or be gone.
	pub(super) fn place(self, tab: &DocTab) {
		let Some(pane) = self.app.and_then(|a| tab.pane_of(a)) else {
			return;
		};
		let (later, show) = drawing(tab, pane, &self.test, &self.values);
		if commit(tab, pane, None, "Edit Spreadsheet", Vec::new(), Vec::new(), later)
			&& let Some(page) = show
		{
			tab.go_to(page);
		}
	}
}

/// The formulas of `sheet` that have no value (row 0: the column's): their cells moved before the answer came.
fn without_value(sheet: &Spreadsheet) -> Vec<(usize, u32)> {
	(sheet.columns.iter().enumerate())
		.flat_map(|(c, col)| {
			let head = (col.formula.is_some() && col.cells.is_empty()).then_some((c, 0));
			let cells = (col.cells.iter()).filter(|x| x.formula.starts_with('=') && x.data.is_empty());
			head.into_iter().chain(cells.map(move |x| (c, x.row)))
		})
		.collect()
}

/// Whether `formula` gives another value each time: it is computed again only where it has none.
fn is_random(formula: &str) -> bool {
	formula.to_lowercase().contains("rand")
}

/// Whether the page still holds what `edits` stored: Undo or a moved cell may have changed it.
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
	/// Pages of `tab` moved, or Undo and Redo took the spreadsheet away or brought it back.
	pub(super) fn follow(&self, tab: &DocTab) {
		self.pane.set(self.app.and_then(|a| tab.pane_of(a)));
	}

	fn view(&self) -> Option<ListsView> {
		let view = self.view.upgrade().map(ListsView);
		view.filter(|v| !v.is_detached())
	}

	/// Whether each formula that it computes is still in its cell.
	fn in_place(&self, sheet: &Spreadsheet) -> bool {
		self.formulas.iter().all(|(c, row, f)| {
			sheet.columns.get(*c).is_some_and(|col| match row {
				0 => col.formula.as_ref() == Some(f),
				_ => col.cell(*row).is_some_and(|x| x.formula == *f),
			})
		})
	}

	fn sheet(&self, tab: &DocTab) -> Option<Spreadsheet> {
		match tab.doc.borrow().pane(self.pane.get()?).and_then(|p| p.app()) {
			Ok(App::Lists(s)) => Some(s),
			_ => None,
		}
	}

	/// With `hold`, a drawn test comes back instead of its curve in the document.
	fn finish(&self, tab: &DocTab, answer: Answer, hold: bool) -> Option<Held> {
		let w = self.waiting.take()?;
		// The page can be gone since.
		let pane = self.pane.get()?;
		let now = self.sheet(tab)?;
		// The cells of a run that went in without its values can have moved, and Undo can have changed what they read.
		let old = |stored: &Vec<ListsEdit>| {
			!stands(&now, stored) || !self.in_place(&now) || !tab.is_engine(pane.problem, &self.cas)
		};
		if w.stored.as_ref().is_some_and(old) {
			// What the run stored there is not in the document.
			if answer.before != answer.after && tab.is_engine(pane.problem, &self.cas) {
				tab.reset_cas(pane.problem);
			}
			let empty = without_value(&now);
			let mut jobs = model::all_formulas(&now);
			jobs.retain(|j| match j {
				model::Job::Cell(c, row, f) => !is_random(f) || empty.contains(&(*c, *row)),
				model::Job::Column(c, f) | model::Job::Follow(c, f) => !is_random(f) || empty.contains(&(*c, 0)),
				_ => true,
			});
			if !jobs.is_empty() {
				let mut run = model::Run::new(&now, jobs, Vec::new());
				run.follows = tab.newest_step();
				spawn(tab, pane, self.view.clone(), run);
			}
			return None;
		}
		let (mut edits, mut later, mut show) = (w.edits, Vec::new(), None);
		let mut test = answer.test.filter(|_| answer.result.is_ok());
		if let Some((test, values)) = test.take_if(|_| !hold) {
			(later, show) = drawing(tab, pane, &test, &values);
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
				if w.captures {
					moved = model::place_captured(&now, &mut more);
				}
				edits.extend(more);
				model::drop_unchanged(&now, &mut edits);
				if edits.is_empty()
					&& later.is_empty()
					&& let Some(v) = &view
				{
					v.reload(tab);
				}
				let label = if w.live { LIVE } else { "Edit Spreadsheet" };
				// One undo takes a run of recorded values back.
				let run = w.live && tab.doc.borrow().undo_label() == Some(LIVE);
				let follows = w.follows.filter(|_| !w.captures);
				let before = tab.newest_step().filter(|s| run || follows == Some(*s));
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
		let (test, values) = test?;
		Some(Held {
			app: self.app,
			test,
			values,
		})
	}

	/// The typed text goes into the document now, its values later.
	fn store_bare(&self, tab: &DocTab) {
		let mut waiting = self.waiting.borrow_mut();
		let Some(w) = waiting.as_mut().filter(|w| w.stored.is_none()) else {
			return;
		};
		let Some(pane) = self.pane.get() else { return };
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
		let stored = commit(
			tab,
			pane,
			self.view().as_ref(),
			"Edit Spreadsheet",
			edits,
			Vec::new(),
			Vec::new(),
		);
		if stored && let Some(w) = self.waiting.borrow_mut().as_mut() {
			w.follows = tab.newest_step();
			tab.bare_steps.set(true);
		}
	}
}
