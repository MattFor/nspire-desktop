//! Document editing without widgets: names and page numbers, page navigation, the unsaved-changes tracker,
//! Calculator history entries from CAS results and `Ans`, problem variables to and from CAS definitions, Notes
//! paragraphs from styled pieces, images for Notes pages, and Python syntax colouring.

use nspire_cas::{CasError, Definition, Outcome};
use nspire_doc::apps::{
	HistoryEntry, Inline, MathBox, Notes, Paragraph, TextFormat, TextRun, new_format_id, shape, shape_runs,
};
use nspire_doc::image::Image;
use nspire_doc::sym::{self, VarKind, Variable};
use nspire_doc::{Change, Document, Edit, Layout, PageId, PaneId};
use nspire_math::{BlockKind, MathNode, to_linear};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// TI's name for the n-th new document (`untitledDocument` + n).
pub fn untitled(n: usize) -> String {
	format!("Document{n}")
}

/// TI's page number, `problem.page` counted from 1.
pub fn page_label(p: PageId) -> String {
	format!("{}.{}", p.problem + 1, p.page + 1)
}

/// Every page in order.
pub fn pages(doc: &Document) -> Vec<PageId> {
	doc.problems()
		.flat_map(|p| {
			let problem = p.index();
			(0..p.page_count()).map(move |page| PageId { problem, page })
		})
		.collect()
}

/// The page `delta` pages away from `from` (across problems), if there is one.
pub fn step(doc: &Document, from: PageId, delta: isize) -> Option<PageId> {
	let all = pages(doc);
	let at = all.iter().position(|p| *p == from)?;
	all.get(at.checked_add_signed(delta)?).copied()
}

/// `p` if it exists, else the nearest page that does (after pages or problems were removed).
pub fn clamp(doc: &Document, p: PageId) -> PageId {
	let problem = p.problem.min(doc.problem_count().saturating_sub(1));
	let count = doc.problem(problem).map_or(1, |pr| pr.page_count());
	PageId {
		problem,
		page: p.page.min(count.saturating_sub(1)),
	}
}

/// Where application `i` of a page with `total` slots sits on a 2 × 2 grid: (column, row, width, height). TI
/// places a three- or four-pane page's applications clockwise from the top left pane, and leaves the slots of
/// missing ones empty (TI 6.3, codes 3 to 7). A page with more applications than its code has slots gets rows
/// of two.
pub fn layout_cell(code: u32, total: usize, i: usize) -> (i32, i32, i32, i32) {
	let cells: &[(i32, i32, i32, i32)] = match code {
		3 => &[(0, 0, 2, 1), (1, 1, 1, 1), (0, 1, 1, 1)],
		4 => &[(0, 0, 1, 1), (1, 0, 1, 1), (0, 1, 2, 1)],
		5 => &[(0, 0, 1, 1), (1, 0, 1, 2), (0, 1, 1, 1)],
		6 => &[(0, 0, 1, 2), (1, 0, 1, 1), (1, 1, 1, 1)],
		7 => &[(0, 0, 1, 1), (1, 0, 1, 1), (1, 1, 1, 1), (0, 1, 1, 1)],
		_ => &[],
	};
	let n = i32::try_from(i).unwrap_or(0);
	match cells.get(i).copied().filter(|_| total <= cells.len()) {
		Some(cell) => cell,
		None if code == 2 && total <= 2 => (0, n, 1, 1),
		None if total <= 2 => (n, 0, 1, 1),
		None => (n % 2, n / 2, 1, 1),
	}
}

/// The pane for the next application of a page whose applications stand in the panes `places`: `wanted` when it is
/// free, else the first free one. Also its place among the applications, which stay in the order of the panes.
pub fn free_place(places: &[usize], wanted: Option<usize>) -> (usize, usize) {
	let free = |s: &usize| !places.contains(s);
	let slot = wanted.filter(free).or_else(|| (0..).find(free)).unwrap_or(0);
	(slot, places.iter().filter(|&&p| p < slot).count())
}

/// The layout of a page after application `gone` of its `panes` is deleted, and the application that takes the
/// keys. On a full page the neighbour gets the free place, as in TI.
pub fn layout_after_delete(layout: Layout, panes: usize, gone: usize) -> (Layout, usize) {
	let full = layout.slots() == Some(panes);
	match (layout.code, gone) {
		(3, 0) | (5, 2) if full => (Layout::LEFT_RIGHT, 0),
		(5, 0) | (6, 1 | 2) if full => (Layout::LEFT_RIGHT, 1),
		(3, 1 | 2) if full => (Layout::TOP_BOTTOM, 1),
		(4, 2) if full => (Layout::LEFT_RIGHT, 0),
		(4, 0 | 1) | (5, 1) | (6, 0) if full => (Layout::TOP_BOTTOM, 0),
		(7, 0 | 1) if full => (Layout::WIDE_TOP, 0),
		(7, _) if full => (Layout::WIDE_BOTTOM, 2),
		_ => match panes.saturating_sub(1) {
			0 | 1 => (Layout::SINGLE, 0),
			2 if layout.slots() != Some(2) => (Layout::LEFT_RIGHT, 0),
			_ => (layout, 0),
		},
	}
}

/// Tracks whether a document differs from its saved state across undo and redo: each applied step gets an id,
/// and the document is clean when the newest step that is not undone is the one it was saved at.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Steps {
	undo: Vec<u64>,
	redo: Vec<u64>,
	next: u64,
	saved: Option<u64>,
	/// Changed outside the undo steps.
	touched: bool,
	places: Places,
	/// The places after each step, and first those before all steps.
	after: HashMap<Option<u64>, Places>,
	/// The application where each step was made, by step.
	makers: HashMap<u64, u64>,
	/// The newest number of an application.
	apps: u64,
}

/// The number of each application, by problem, page and pane.
pub type Places = Rc<Vec<Vec<Vec<u64>>>>;

impl Steps {
	/// The steps of `doc`, just opened.
	pub fn of(doc: &Document) -> Steps {
		let mut steps = Steps::default();
		steps.place(Places::default(), doc, false);
		steps
	}

	/// A number that stays with the application on `pane` when pages move, also through Undo and Redo. No other
	/// application of the document gets it.
	pub fn app(&self, pane: PaneId) -> Option<u64> {
		let page = self.places.get(pane.problem)?.get(pane.page)?;
		page.get(pane.pane).copied()
	}

	/// Where the application with the number `app` is now; `None` once it is gone.
	pub fn pane_of(&self, app: u64) -> Option<PaneId> {
		self.places.iter().enumerate().find_map(|(problem, pages)| {
			pages.iter().enumerate().find_map(|(page, apps)| {
				let pane = apps.iter().position(|a| *a == app)?;
				Some(PaneId { problem, page, pane })
			})
		})
	}

	/// Where the applications are.
	pub fn places(&self) -> Places {
		self.places.clone()
	}

	/// The applications of `doc` went to `places` ([`follow`]): in a new step (`recorded`), or without one when equal
	/// pages changed places. What has no number there gets one.
	pub fn place(&mut self, mut places: Places, doc: &Document, recorded: bool) {
		let all = Rc::make_mut(&mut places);
		all.resize(doc.problem_count(), Vec::new());
		for (pages, problem) in all.iter_mut().zip(doc.problems()) {
			if pages.len() != problem.page_count() {
				*pages = vec![Vec::new(); problem.page_count()];
			}
			for (apps, page) in pages.iter_mut().zip(problem.pages()) {
				if apps.len() != page.pane_count() {
					*apps = vec![0; page.pane_count()];
				}
				for app in apps.iter_mut().filter(|a| **a == 0) {
					self.apps += 1;
					*app = self.apps;
				}
			}
		}
		self.places = places;
		if recorded {
			self.did();
		} else {
			self.after.insert(self.newest(), self.places.clone());
		}
	}

	/// A new undo step was recorded (the redo list is gone).
	pub fn did(&mut self) {
		self.next += 1;
		self.undo.push(self.next);
		self.redo.clear();
		self.after.insert(self.newest(), self.places.clone());
	}

	/// The newest step was made in the application with the number `app`.
	pub fn made_in(&mut self, app: Option<u64>) {
		self.makers.extend(self.newest().zip(app));
	}

	/// The application where step `id` was made.
	pub fn maker(&self, id: Option<u64>) -> Option<u64> {
		self.makers.get(&id?).copied()
	}

	/// Whether step `id` was done and is not undone.
	pub fn stands(&self, id: u64) -> bool {
		self.undo.contains(&id)
	}

	/// Whether step `id` can stand again.
	pub fn knows(&self, id: u64) -> bool {
		self.stands(id) || self.redo.contains(&id)
	}

	/// Whether the newest step follows step `with`; the two are then one, under the newest id.
	pub fn join(&mut self, with: Option<u64>) -> bool {
		let before = self.undo.len().checked_sub(2);
		let at = before.filter(|i| with.is_some_and(|w| self.undo[*i] == w));
		// The first is the one that the user made.
		let Some(first) = at.map(|i| self.undo.remove(i)) else {
			return false;
		};
		self.made_in(self.maker(Some(first)));
		true
	}

	/// The newest step got more edits; its id is new, as the document is not the one saved at it.
	pub fn amended(&mut self) {
		self.next += 1;
		let maker = self.maker(self.newest());
		if let Some(id) = self.undo.last_mut() {
			*id = self.next;
		}
		self.made_in(maker);
		self.after.insert(self.newest(), self.places.clone());
	}

	/// Something changed that Undo does not take back.
	pub fn touch(&mut self) {
		self.touched = true;
	}

	/// The step before the newest one.
	pub fn before_newest(&self) -> Option<u64> {
		self.undo.iter().rev().nth(1).copied()
	}

	/// The newest step was undone: its id.
	pub fn undid(&mut self) -> Option<u64> {
		let step = self.undo.pop();
		self.redo.extend(step);
		self.stepped();
		step
	}

	/// The newest undone step was redone: its id.
	pub fn redid(&mut self) -> Option<u64> {
		let step = self.redo.pop();
		self.undo.extend(step);
		self.stepped();
		step
	}

	fn stepped(&mut self) {
		self.places = self.after.get(&self.newest()).cloned().unwrap_or_default();
	}

	/// The undo history was cleared.
	pub fn cleared(&mut self) {
		self.undo.clear();
		self.redo.clear();
		self.saved = Some(u64::MAX);
		self.after = HashMap::from([(None, self.places.clone())]);
		self.makers.clear();
	}

	/// The document was written.
	pub fn saved(&mut self) {
		self.saved = self.undo.last().copied();
		self.touched = false;
	}

	/// The newest step that is not undone.
	pub fn newest(&self) -> Option<u64> {
		self.undo.last().copied()
	}

	/// Whether the step `id` is not undone, also when it became one with a newer step.
	pub fn stands_or_joined(&self, id: u64) -> bool {
		self.undo.last().is_some_and(|&newest| newest >= id)
	}

	/// Whether there are unsaved changes.
	pub fn dirty(&self) -> bool {
		self.touched || self.newest() != self.saved
	}
}

/// The application to show after Undo or Redo made `changes` and took the applications from `before` to `after`: one
/// that is back, else the one where the step was made (`maker`) or one that changed, `shown` or another on its page
/// first. A page that `undo` took away was inserted after the one to show. `None` leaves the page as it is.
pub fn place_of_step(
	undo: bool,
	(before, after): (&Places, &Places),
	changes: &[Change],
	maker: Option<u64>,
	shown: PaneId,
) -> Option<PaneId> {
	// Each page with the numbers of its applications.
	let pages = |places: &Places| -> Vec<(PageId, Vec<u64>)> {
		let all = places.iter().enumerate();
		all.flat_map(|(problem, pages)| {
			let pages = pages.iter().enumerate();
			pages.map(move |(page, apps)| (PageId { problem, page }, apps.clone()))
		})
		.collect()
	};
	let (old, new) = (pages(before), pages(after));
	let find = |wanted: &dyn Fn(u64) -> bool| {
		new.iter().find_map(|(p, apps)| {
			let pane = apps.iter().position(|n| wanted(*n))?;
			let PageId { problem, page } = *p;
			Some(PaneId { problem, page, pane })
		})
	};
	let maker = maker.and_then(|m| find(&|n| n == m));
	let page = shown.page_id();
	if before != after {
		let had: HashSet<u64> = old.iter().flat_map(|p| p.1.iter().copied()).collect();
		// An empty page has no number: it is where the pages differ first.
		let empty = || {
			let at = (0..new.len()).find(|i| old.get(*i).map(|p| &p.1) != Some(&new[*i].1));
			let PageId { problem, page } = new[at.filter(|_| new.len() > old.len())?].0;
			Some(PaneId { problem, page, pane: 0 })
		};
		let back = find(&|n| !had.contains(&n)).or_else(empty);
		// What drew itself a new application keeps the keyboard.
		let by = maker.filter(|m| back.is_some_and(|b| b.page_id() == m.page_id()));
		let own = old.iter().find(|p| p.0 == page);
		let own = own.and_then(|p| p.1.get(shown.pane).copied());
		let previous = || {
			let gone = old.len().checked_sub(new.len()).filter(|n| undo && *n > 0)?;
			let at = (0..old.len()).find(|i| new.get(*i).map(|p| &p.1) != Some(&old[*i].1))?;
			let i = old.iter().position(|p| p.0 == page).filter(|i| *i >= at)?;
			let i = if i < at + gone { at.checked_sub(1)? } else { i - gone };
			let PageId { problem, page } = new.get(i)?.0;
			Some(PaneId { problem, page, pane: 0 })
		};
		return by.or(back).or_else(|| find(&|n| Some(n) == own)).or_else(previous);
	}
	let changed = changes.iter().filter_map(|c| match c {
		Change::Pane(p) => Some(*p),
		Change::Page(p) => Some(PaneId {
			problem: p.problem,
			page: p.page,
			pane: if *p == page { shown.pane } else { 0 },
		}),
		_ => None,
	});
	let places: Vec<PaneId> = maker.into_iter().chain(changed).collect();
	let near = |p: &&PaneId| p.page_id() == page;
	let place = places.iter().find(|p| **p == shown);
	place.or_else(|| places.iter().find(near)).or(places.first()).copied()
}

/// Moves the numbers of the applications as `edit` moves the applications: new ones are 0. `None` when the edit does
/// not fit.
pub fn follow(places: &mut Places, edit: &Edit) -> Option<()> {
	fn take<T>(list: &mut Vec<T>, at: usize) -> Option<T> {
		(at < list.len()).then(|| list.remove(at))
	}
	fn put<T>(list: &mut Vec<T>, at: usize, item: T) -> Option<()> {
		(at <= list.len()).then(|| list.insert(at, item))
	}
	let all = Rc::make_mut(places);
	match *edit {
		Edit::AddProblem { at, .. } | Edit::PasteProblem { at, .. } => put(all, at, Vec::new()),
		Edit::DeleteProblem { problem } => take(all, problem).map(drop),
		Edit::MoveProblem { from, to } => {
			let problem = take(all, from)?;
			put(all, to, problem)
		}
		Edit::AddPage { at, .. } | Edit::PastePage { at, .. } => put(all.get_mut(at.problem)?, at.page, Vec::new()),
		Edit::DeletePage { page } => take(all.get_mut(page.problem)?, page.page).map(drop),
		Edit::MovePage { page, to } => {
			let apps = take(all.get_mut(page.problem)?, page.page)?;
			put(all.get_mut(to.problem)?, to.page, apps)
		}
		Edit::GroupPages { page } => {
			let pages = all.get_mut(page.problem)?;
			let next = take(pages, page.page + 1)?;
			pages.get_mut(page.page)?.extend(next);
			Some(())
		}
		Edit::UngroupPage { page } => {
			let pages = all.get_mut(page.problem)?;
			let apps = take(pages, page.page)?;
			(page.page..)
				.zip(apps)
				.try_for_each(|(at, app)| put(pages, at, vec![app]))
		}
		Edit::SwapApps { page, a, b } => {
			let apps = all.get_mut(page.problem)?.get_mut(page.page)?;
			(a.max(b) < apps.len()).then(|| apps.swap(a, b))
		}
		Edit::InsertApp { pane, .. } | Edit::PasteApp { pane, .. } => {
			put(all.get_mut(pane.problem)?.get_mut(pane.page)?, pane.pane, 0)
		}
		Edit::RemoveApp { pane } => take(all.get_mut(pane.problem)?.get_mut(pane.page)?, pane.pane).map(drop),
		_ => Some(()),
	}
}

/// What one Calculator entry adds to the history. `input` is the entry as typed; a parse error is shown in
/// TI's words in the result column.
pub fn history_entry(input: &str, parsed: Option<&MathNode>, result: &Result<Outcome, String>) -> HistoryEntry {
	let text = parsed.map_or_else(|| input.to_owned(), to_linear);
	match result {
		Ok(out) => {
			let display = to_linear(&out.display);
			let mut e = HistoryEntry::new(&text, &display);
			// TI leaves sp:full out for Done.
			if display != "Done" {
				e = e.with_full(&to_linear(&out.full));
			}
			e.warnings = out.warnings.iter().map(|w| u32::from(*w)).collect();
			e
		}
		Err(msg) => HistoryEntry::new(&text, msg),
	}
}

/// The words of an entry's warnings (`Questionable accuracy`), empty without one.
pub fn warning_text(codes: &[u32]) -> String {
	let words = codes.iter().filter_map(|c| {
		let known = nspire_cas::error::WARNINGS.iter().find(|(k, _)| u32::from(*k) == *c)?;
		Some(known.1.trim_end_matches('.'))
	});
	words.collect::<Vec<_>>().join(". ")
}

/// A Calculator's `Ans`: the result of its newest entry that did not fail (full precision when stored); `None`
/// when that result does not parse, rather than an older one.
pub fn last_answer(entries: &[HistoryEntry]) -> Option<MathNode> {
	let e = entries.iter().rev().find(|e| !e.display.starts_with("Error"))?;
	nspire_math::parse(e.full.as_deref().unwrap_or(&e.display)).ok()
}

/// The history text of a CAS failure (`Error: …`).
pub fn error_text(e: &CasError) -> String {
	e.display()
}

/// The `sym` entry for a CAS definition; keeps the name as the document wrote it when it already exists.
pub fn variable_of(name: &str, def: &Definition, existing: Option<&Variable>) -> Variable {
	let name = existing.map_or(name, |v| v.name.as_str());
	let mut v = match def {
		Definition::Value(node) => {
			let kind = match nspire_cas::commands::type_name(node) {
				"LIST" => VarKind::List,
				"MAT" => VarKind::Matrix,
				"STR" => VarKind::String,
				"NUM" => VarKind::Number,
				_ => VarKind::Expression,
			};
			Variable::new(name, kind, &to_linear(node))
		}
		Definition::Function { params, body } => {
			let mut v = Variable::new(name, VarKind::Function, &to_linear(body));
			v.params = Some(params.join(","));
			v
		}
		Definition::Program { kind, params, lines } => {
			let k = match kind {
				BlockKind::Func => VarKind::Function,
				BlockKind::Prgm => VarKind::Program,
			};
			let mut v = Variable::new(name, k, &sym::block_value(*kind, lines));
			v.params = Some(params.join(","));
			v
		}
	};
	if let Some(e) = existing {
		v.flags = e.flags;
	}
	v
}

/// The CAS definition of a stored variable; `None` for values the parser does not read.
pub fn definition_of(v: &Variable) -> Option<Definition> {
	let expr = v.expr().ok()?;
	let params = v.param_names();
	Some(match (v.kind, expr) {
		(_, MathNode::Block { kind, lines, .. }) => Definition::Program { kind, params, lines },
		(VarKind::Function, body) => Definition::Function { params, body },
		(_, value) => Definition::Value(value),
	})
}

/// The `sym` edits that bring a problem's variables from `before` to `after` (the engine's), keeping the names of
/// variables the document already has, and their flags but for the library access and the lock.
pub fn variable_edits(
	problem: usize,
	existing: &[Variable],
	before: &[nspire_cas::Variable],
	after: &[nspire_cas::Variable],
) -> Vec<Edit> {
	let find = |n: &str| existing.iter().find(|v| sym::same_name(&v.name, n));
	let lock = |name: &str, locked| Edit::LockVariable {
		problem,
		name: name.to_owned(),
		locked,
	};
	let mut edits = Vec::new();
	for now in after {
		if before.contains(now) {
			continue;
		}
		let (name, def, access, locked) = now;
		let old = find(name);
		let was_locked = old.is_some_and(Variable::is_locked);
		// The document has no variable for a library's own.
		let same = before.iter().any(|(n, d, a, _)| (n, d, a) == (name, def, access));
		if same && old.is_none() {
			continue;
		}
		// The document takes no change to a locked variable.
		if was_locked && !(same && *locked) {
			edits.push(lock(name, false));
		}
		if !same {
			let mut variable = variable_of(name, def, old);
			variable.flags = sym::with_access(variable.flags & !sym::FLAG_LOCKED, *access);
			edits.push(Edit::SetVariable { problem, variable });
		}
		if *locked && !(same && was_locked) {
			edits.push(lock(name, true));
		}
	}
	for (name, ..) in before {
		if !after.iter().any(|(n, ..)| n == name)
			&& let Some(v) = find(name)
		{
			if v.is_locked() {
				edits.push(lock(name, false));
			}
			edits.push(Edit::DeleteVariable {
				problem,
				name: v.name.clone(),
			});
		}
	}
	edits
}

/// Text of one format in a shape, and the format entry it came with.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeRun {
	/// The characters.
	pub text: String,
	/// Their format.
	pub format: TextFormat,
	/// The entry it came with (kept while the format is unchanged).
	pub id: Option<u32>,
}

/// Part of a Notes paragraph as the editor holds it.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
	/// Text in one format.
	Text {
		/// The characters.
		text: String,
		/// Bold, italic, underline, strikethrough, subscript, superscript.
		format: TextFormat,
		/// The format entry the text came with (kept while its format is unchanged).
		id: Option<u32>,
	},
	/// A math box: its linear text and the box it came from.
	Math {
		/// Linear text.
		text: String,
		/// The box as loaded, kept while the text is unchanged.
		original: Option<MathBox>,
		/// Evaluated (TI's Activate), or not (Deactivate).
		active: bool,
	},
	/// A shape (Insert ▸ Shape): its kind (index in `SHAPES`), its text and the leaf it came from.
	Shape {
		/// Index in `SHAPES`.
		kind: usize,
		/// The text typed in it, run by run of one format.
		runs: Vec<ShapeRun>,
		/// The leaf as loaded, kept while the text and its formats are unchanged.
		original: Option<nspire_doc::xml::Element>,
	},
	/// Content the editor shows but does not change (images, chemistry boxes).
	Keep(Inline),
}

/// A paragraph as pieces.
pub fn pieces_of(notes: &Notes, p: &Paragraph) -> Vec<Piece> {
	p.items
		.iter()
		.map(|i| match i {
			Inline::Text(r) => Piece::Text {
				text: r.text.clone(),
				format: notes.format_of(r.format),
				id: r.format,
			},
			Inline::Math(m) => Piece::Math {
				text: m.text().to_owned(),
				original: Some(m.clone()),
				active: m.active(),
			},
			Inline::Other(e) => match shape_runs(e) {
				Some((kind, runs)) => Piece::Shape {
					kind,
					runs: runs
						.into_iter()
						.map(|(id, text)| ShapeRun {
							text,
							format: notes.format_of(id),
							id,
						})
						.collect(),
					original: Some(e.clone()),
				},
				None => Piece::Keep(i.clone()),
			},
			other => Piece::Keep(other.clone()),
		})
		.collect()
}

/// Whether two paragraphs look the same (text, formats, math text and activation).
pub fn same_pieces(a: &[Piece], b: &[Piece]) -> bool {
	#[derive(PartialEq)]
	enum Key<'a> {
		Text(String, TextFormat),
		Math(&'a str, bool),
		Shape(usize, Vec<(String, TextFormat)>),
		Keep(&'a Inline),
	}
	fn key(ps: &[Piece]) -> Vec<Key<'_>> {
		let mut out = Vec::new();
		for p in ps {
			match p {
				Piece::Text { text, format, .. } if !text.is_empty() => match out.last_mut() {
					Some(Key::Text(t, f)) if f == format => t.push_str(text),
					_ => out.push(Key::Text(text.clone(), *format)),
				},
				Piece::Text { .. } => {}
				Piece::Math { text, active, .. } => out.push(Key::Math(text, *active)),
				Piece::Shape { kind, runs, .. } => {
					let mut own: Vec<(String, TextFormat)> = Vec::new();
					for r in runs.iter().filter(|r| !r.text.is_empty()) {
						match own.last_mut() {
							Some((t, f)) if *f == r.format => t.push_str(&r.text),
							_ => own.push((r.text.clone(), r.format)),
						}
					}
					out.push(Key::Shape(*kind, own));
				}
				Piece::Keep(i) => out.push(Key::Keep(i)),
			}
		}
		out
	}
	key(a) == key(b)
}

/// The first place where `new` differs from `old`: from which character to which, as a text view counts them, with
/// a line break after each paragraph and one character for a box or an image. `None` when they are the same.
pub fn changed_part(old: &Notes, new: &Notes) -> Option<(usize, usize)> {
	#[derive(PartialEq)]
	enum Unit {
		Text(char, TextFormat),
		Other(Box<Piece>),
		End,
	}
	let units = |notes: &Notes| -> Vec<Unit> {
		let mut out = Vec::new();
		for p in &notes.paragraphs {
			for piece in pieces_of(notes, p) {
				match piece {
					Piece::Text { text, format, .. } => out.extend(text.chars().map(|c| Unit::Text(c, format))),
					other => out.push(Unit::Other(Box::new(other))),
				}
			}
			out.push(Unit::End);
		}
		out
	};
	changed_range(&units(old), &units(new))
}

/// The first place where `new` differs from `old`, from which item to which; `None` when they are the same.
pub fn changed_range<T: PartialEq>(old: &[T], new: &[T]) -> Option<(usize, usize)> {
	let same = |i: &usize| old.get(*i) == new.get(*i);
	let start = (0..old.len().max(new.len())).find(|i| !same(i))?;
	let end = if old.len() == new.len() {
		// A box and those that follow it change in one step: the first of them.
		(start..new.len()).find(same).unwrap_or(new.len())
	} else {
		let most = old.len().min(new.len()) - start;
		let tail = old.iter().rev().zip(new.iter().rev()).take(most);
		new.len() - tail.take_while(|(a, b)| a == b).count()
	};
	Some((start, end))
}

/// Builds a paragraph from pieces. Formats the note does not have yet get new ids and are added to `added`
/// (to be created with `NotesEdit::AddFormat` before the paragraph is stored). With `explicit`, text in the
/// default format names the first format entry, as TI writes every run once a note has a `formatManager`.
pub fn paragraph_of(pieces: &[Piece], notes: &Notes, added: &mut Vec<(u32, TextFormat)>, explicit: bool) -> Paragraph {
	let default_id = explicit.then(|| notes.formats.first().map_or(0, |f| f.id));
	let mut entry_of = |format: &TextFormat, id: Option<u32>| {
		if id.is_some_and(|i| notes.format_of(Some(i)) == *format) {
			id
		} else if notes.format_of(None) == *format {
			default_id
		} else if let Some(f) = notes.formats.iter().find(|f| f.plain && f.format == *format) {
			Some(f.id)
		} else if let Some((i, _)) = added.iter().find(|(_, f)| f == format) {
			Some(*i)
		} else {
			let ids: Vec<u32> = notes
				.formats
				.iter()
				.map(|f| f.id)
				.chain(added.iter().map(|(i, _)| *i))
				.collect();
			let next = new_format_id(&ids).unwrap_or(1);
			added.push((next, *format));
			Some(next)
		}
	};
	let mut items = Vec::new();
	for p in pieces {
		match p {
			Piece::Text { text, .. } if text.is_empty() => {}
			Piece::Text { text, format, id } => {
				items.push(Inline::Text(TextRun {
					text: text.clone(),
					format: entry_of(format, *id),
				}));
			}
			Piece::Math { text, original, active } => items.push(Inline::Math(
				match original {
					Some(m) if m.text() == text => m.clone(),
					Some(m) => m.with_text(text),
					None => MathBox::from_text(text),
				}
				.with_active(*active),
			)),
			// An empty one too: TI keeps it as a self-closed leaf.
			Piece::Shape { kind, runs, original } => {
				// The leaf of a page without formats names none, whatever other text on the page has now.
				let loaded = original.as_ref().and_then(shape_runs).map(|(_, r)| r);
				let same = loaded.is_some_and(|l| {
					let l: Vec<_> = l.iter().map(|(id, t)| (t.as_str(), notes.format_of(*id))).collect();
					l == runs.iter().map(|r| (r.text.as_str(), r.format)).collect::<Vec<_>>()
				});
				if let Some(e) = original
					&& same
				{
					items.push(Inline::Other(e.clone()));
					continue;
				}
				// A new shape names the default format entry, as TI's do.
				let mut own: Vec<_> = runs
					.iter()
					.map(|r| (entry_of(&r.format, r.id), r.text.clone()))
					.collect();
				if own.is_empty() {
					own.push((default_id, String::new()));
				}
				items.push(shape(original.as_ref(), *kind, &own));
			}
			Piece::Keep(i) => items.push(i.clone()),
		}
	}
	Paragraph::new(items)
}

/// The size an image of `width` × `height` pixels gets in a document: at most 845 wide, then at most 573 high, as
/// TI's software stores it. A photo at its own size makes a document that no handheld holds.
pub fn stored_image_size(width: u32, height: u32) -> (u32, u32) {
	const MAX: (u64, u64) = (845, 573);
	let (mut w, mut h) = (u64::from(width), u64::from(height));
	if w > MAX.0 {
		(w, h) = (MAX.0, h * MAX.0 / w);
	}
	if h > MAX.1 {
		(w, h) = (w * MAX.1 / h, MAX.1);
	}
	(w.max(1) as u32, h.max(1) as u32)
}

/// An image for a Notes page from 8-bit RGBA rows of `stride` bytes, laid on white: TI's page images have no
/// transparency (RGB565).
pub fn image_on_white(width: u32, height: u32, stride: usize, rgba: &[u8]) -> Option<Image> {
	let row = usize::try_from(width).ok()?.checked_mul(4)?;
	let rows = usize::try_from(height).ok()?;
	if width == 0 || height == 0 || stride < row {
		return None;
	}
	let mut out = Vec::with_capacity(row.checked_mul(rows)?);
	for y in 0..rows {
		let line = rgba.get(y * stride..y * stride + row)?;
		for px in line.as_chunks::<4>().0 {
			let a = u16::from(px[3]);
			for &c in &px[..3] {
				out.push(((u16::from(c) * a + 255 * (255 - a) + 127) / 255) as u8);
			}
			out.push(255);
		}
	}
	Some(Image {
		width,
		height,
		rgba: out,
	})
}

/// A coloured span of Python or Lua source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
	/// A keyword.
	Keyword,
	/// A string literal.
	String,
	/// A comment.
	Comment,
	/// A number.
	Number,
}

const PYTHON_KEYWORDS: [&str; 33] = [
	"False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
	"elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal",
	"not", "or", "pass", "raise", "return", "try", "while",
];

/// Spans to colour in Python source, as character offsets `(start, end, token)`.
pub fn python_tokens(src: &str) -> Vec<(usize, usize, Token)> {
	let chars: Vec<char> = src.chars().collect();
	let mut out = Vec::new();
	let mut i = 0;
	while i < chars.len() {
		let c = chars[i];
		if c == '#' {
			let end = chars[i..]
				.iter()
				.position(|&c| c == '\n')
				.map_or(chars.len(), |n| i + n);
			out.push((i, end, Token::Comment));
			i = end;
		} else if c == '"' || c == '\'' {
			let triple = chars.get(i + 1) == Some(&c) && chars.get(i + 2) == Some(&c);
			let mut j = i + if triple { 3 } else { 1 };
			while j < chars.len() {
				if chars[j] == '\\' {
					j += 2;
					continue;
				}
				if !triple && chars[j] == '\n' {
					break;
				}
				if chars[j] == c && (!triple || (chars.get(j + 1) == Some(&c) && chars.get(j + 2) == Some(&c))) {
					j += if triple { 3 } else { 1 };
					break;
				}
				j += 1;
			}
			let end = j.min(chars.len());
			out.push((i, end, Token::String));
			i = end;
		} else if c.is_ascii_digit() {
			let end = chars[i..]
				.iter()
				.position(|c| !(c.is_ascii_alphanumeric() || *c == '.' || *c == '_'))
				.map_or(chars.len(), |n| i + n);
			out.push((i, end, Token::Number));
			i = end;
		} else if c.is_alphabetic() || c == '_' {
			let end = chars[i..]
				.iter()
				.position(|c| !(c.is_alphanumeric() || *c == '_'))
				.map_or(chars.len(), |n| i + n);
			let word: String = chars[i..end].iter().collect();
			if PYTHON_KEYWORDS.contains(&word.as_str()) {
				out.push((i, end, Token::Keyword));
			}
			i = end;
		} else {
			i += 1;
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_doc::NewApp;

	#[test]
	fn names_and_pages() {
		assert_eq!(untitled(1), "Document1");
		assert_eq!(page_label(PageId { problem: 1, page: 2 }), "2.3");
		let mut doc = Document::new(NewApp::Calculator);
		doc.apply(Edit::AddPage {
			at: PageId { problem: 0, page: 1 },
			app: None,
		})
		.unwrap();
		doc.apply(Edit::AddProblem { at: 1, app: None }).unwrap();
		let all = pages(&doc);
		assert_eq!(all.len(), 3);
		assert_eq!(step(&doc, all[1], 1), Some(PageId { problem: 1, page: 0 }));
		assert_eq!(step(&doc, all[0], -1), None);
		assert_eq!(step(&doc, all[2], 1), None);
		assert_eq!(
			clamp(&doc, PageId { problem: 4, page: 9 }),
			PageId { problem: 1, page: 0 }
		);
	}

	#[test]
	fn layouts() {
		// Each three- and four-pane code covers the 2 × 2 grid once.
		for code in 3..=7 {
			let n = if code == 7 { 4 } else { 3 };
			let mut cover = [[0; 2]; 2];
			for i in 0..n {
				let (c, r, w, h) = layout_cell(code, n, i);
				for y in r..r + h {
					for x in c..c + w {
						cover[y as usize][x as usize] += 1;
					}
				}
			}
			assert_eq!(cover, [[1; 2]; 2], "clay {code}");
		}
		// Clockwise, as TI drew them: the second application of a wide-top page is bottom right.
		assert_eq!(layout_cell(3, 3, 0), (0, 0, 2, 1));
		assert_eq!(layout_cell(3, 3, 1), (1, 1, 1, 1));
		assert_eq!(layout_cell(6, 3, 0), (0, 0, 1, 2));
		assert_eq!(layout_cell(6, 3, 1), (1, 0, 1, 1));
		assert_eq!(
			(0..4).map(|i| layout_cell(7, 4, i)).collect::<Vec<_>>(),
			[(0, 0, 1, 1), (1, 0, 1, 1), (1, 1, 1, 1), (0, 1, 1, 1)]
		);
		// Fewer applications than slots keep their places, as TI draws them (the bottom left slot stays empty).
		assert_eq!(layout_cell(7, 3, 2), (1, 1, 1, 1));
		// More applications than slots are rows of two.
		assert_eq!(layout_cell(3, 4, 3), (1, 1, 1, 1));
		assert_eq!(layout_cell(3, 4, 2), (0, 1, 1, 1));
		assert_eq!(layout_cell(2, 2, 1), (0, 1, 1, 1));
		assert_eq!(layout_cell(1, 2, 1), (1, 0, 1, 1));
		assert_eq!(layout_cell(3, 2, 1), (1, 1, 1, 1));
		// Two applications at the top, the lower left pane chosen, then the lower right one.
		assert_eq!(free_place(&[0, 1], Some(3)), (3, 2));
		assert_eq!(free_place(&[0, 1, 3], None), (2, 2));
		assert_eq!(free_place(&[0, 1, 3], Some(3)), (2, 2));
		assert_eq!(free_place(&[], None), (0, 0));
		let after = |layout: Layout, panes| -> Vec<(u32, usize)> {
			let all = (0..panes).map(|i| layout_after_delete(layout, panes, i));
			all.map(|(l, active)| (l.code, active)).collect()
		};
		assert_eq!(after(Layout::SINGLE, 1), [(0, 0)]);
		assert_eq!(after(Layout::TOP_BOTTOM, 2), [(0, 0); 2]);
		assert_eq!(after(Layout::WIDE_TOP, 3), [(1, 0), (2, 1), (2, 1)]);
		assert_eq!(after(Layout::WIDE_BOTTOM, 3), [(2, 0), (2, 0), (1, 0)]);
		assert_eq!(after(Layout::TALL_RIGHT, 3), [(1, 1), (2, 0), (1, 0)]);
		assert_eq!(after(Layout::TALL_LEFT, 3), [(2, 0), (1, 1), (1, 1)]);
		assert_eq!(after(Layout::FOUR, 4), [(3, 0), (3, 0), (4, 2), (4, 2)]);
		// A page with a free pane.
		assert_eq!(after(Layout::FOUR, 3), [(1, 0); 3]);
		assert_eq!(after(Layout::WIDE_BOTTOM, 2), [(0, 0); 2]);
	}

	#[test]
	fn numbers_stay_with_their_applications() {
		use nspire_doc::apps::{NewApp, NotesEdit};
		let at = |problem, page| PageId { problem, page };
		let on = |problem, page, pane| PaneId { problem, page, pane };
		let mut doc = Document::new(NewApp::Notes);
		let mut steps = Steps::of(&doc);
		let mut names: HashMap<u64, String> = HashMap::new();
		// Each Notes page holds its name, and new ones get one.
		let mut look = |doc: &mut Document, steps: &Steps, what: &str| {
			let panes: Vec<_> = doc
				.problems()
				.flat_map(|p| {
					p.pages()
						.flat_map(|p| p.panes().map(|p| p.id()).collect::<Vec<_>>())
						.collect::<Vec<_>>()
				})
				.collect();
			for pane in panes {
				let number = steps
					.app(pane)
					.unwrap_or_else(|| panic!("{what}: no number for {pane:?}"));
				let text = match doc.pane(pane).unwrap().app().unwrap() {
					nspire_doc::apps::App::Notes(n) => n.plain_text(),
					app => panic!("{app:?}"),
				};
				match names.get(&number) {
					Some(name) => assert_eq!(text.trim(), name, "{what}: {pane:?}"),
					None => {
						let name = format!("n{}", names.len());
						assert!(
							text.trim().is_empty() || what == "paste",
							"{what}: {pane:?} has a new number"
						);
						let edit = NotesEdit::SetParagraph {
							index: 0,
							paragraph: Paragraph::text(&name),
						};
						doc.apply(Edit::Notes { pane, edit }).unwrap();
						doc.join_steps();
						names.insert(number, name);
					}
				}
			}
		};
		look(&mut doc, &steps, "open");
		let app = Some(NewApp::Notes);
		let clips = (
			doc.copy_page(at(0, 0)).unwrap(),
			doc.copy_problem(0).unwrap(),
			doc.copy_app(on(0, 0, 0)).unwrap(),
		);
		let edits = [
			Edit::AddPage {
				at: at(0, 1),
				app: app.clone(),
			},
			Edit::AddPage {
				at: at(0, 0),
				app: app.clone(),
			},
			Edit::InsertApp {
				pane: on(0, 1, 0),
				app: NewApp::Notes,
			},
			Edit::SwapApps {
				page: at(0, 1),
				a: 0,
				b: 1,
			},
			Edit::GroupPages { page: at(0, 0) },
			Edit::UngroupPage { page: at(0, 0) },
			Edit::MovePage {
				page: at(0, 0),
				to: at(0, 3),
			},
			Edit::AddProblem { at: 0, app },
			Edit::MoveProblem { from: 0, to: 1 },
			Edit::MovePage {
				page: at(0, 1),
				to: at(1, 0),
			},
			Edit::PastePage {
				at: at(0, 1),
				page: clips.0,
			},
			Edit::PasteProblem {
				at: 1,
				problem: clips.1,
			},
			Edit::PasteApp {
				pane: on(0, 0, 1),
				app: clips.2,
			},
			Edit::RemoveApp { pane: on(0, 0, 0) },
			Edit::DeletePage { page: at(0, 1) },
			Edit::DeleteProblem { problem: 0 },
		];
		let count = edits.len();
		for edit in edits {
			let what = edit.label();
			let what = if what == "Paste" { "paste" } else { what };
			let mut places = steps.places();
			follow(&mut places, &edit).unwrap();
			doc.apply(edit).unwrap();
			steps.place(places, &doc, true);
			look(&mut doc, &steps, what);
		}
		for _ in 0..count {
			doc.undo().unwrap();
			steps.undid();
			look(&mut doc, &steps, "undo");
		}
		for _ in 0..count {
			doc.redo().unwrap();
			steps.redid();
			look(&mut doc, &steps, "redo");
		}
		// What Undo took back has its number for itself: a new page gets another.
		for _ in 0..count {
			doc.undo().unwrap();
			steps.undid();
		}
		let add = Edit::AddPage {
			at: at(0, 1),
			app: Some(NewApp::Notes),
		};
		let mut places = steps.places();
		assert!(follow(&mut places.clone(), &Edit::DeletePage { page: at(0, 40) }).is_none());
		follow(&mut places, &add).unwrap();
		doc.apply(add).unwrap();
		steps.place(places, &doc, true);
		look(&mut doc, &steps, "add after undo");
	}

	#[test]
	fn a_joined_step_stands_until_it_is_undone() {
		let mut s = Steps::default();
		s.did();
		let first = s.newest().unwrap();
		s.did();
		assert!(s.join(Some(first)) && s.stands_or_joined(first));
		s.undid();
		assert!(!s.stands_or_joined(first));
	}

	#[test]
	fn a_step_shows_where_it_was_made() {
		let at = |page, pane| PaneId { problem: 0, page, pane };
		let places = |pages: &[&[u64]]| Rc::new(vec![pages.iter().map(|p| p.to_vec()).collect()]);
		let now: Places = places(&[&[1, 2], &[3]]);
		let show = |changes: &[Change], maker, shown| place_of_step(true, (&now, &now), changes, maker, shown);
		let sheet = [Change::Pane(at(1, 0))];
		assert_eq!(
			show(&sheet, Some(1), at(0, 0)),
			Some(at(0, 0)),
			"a plot moved the sheet"
		);
		assert_eq!(
			show(&sheet, Some(1), at(0, 1)),
			Some(at(0, 0)),
			"the other half of its page"
		);
		assert_eq!(show(&sheet, Some(1), at(1, 0)), Some(at(1, 0)), "the sheet itself");
		assert_eq!(show(&sheet, None, at(0, 1)), Some(at(1, 0)));
		assert_eq!(show(&[Change::Settings], None, at(0, 1)), None);
		let less = places(&[&[1, 2]]);
		let gone = |undo, shown| place_of_step(undo, (&now, &less), &[], None, shown);
		assert_eq!(gone(true, at(1, 0)), Some(at(0, 0)), "the page before the inserted one");
		assert_eq!(gone(true, at(0, 1)), Some(at(0, 1)));
		assert_eq!(gone(false, at(1, 0)), None, "deleted again");
		let empty = places(&[&[1, 2], &[], &[3]]);
		let gone = |shown| place_of_step(true, (&empty, &now), &[], None, shown);
		assert_eq!(gone(at(1, 0)), Some(at(0, 0)));
		assert_eq!(gone(at(2, 0)), Some(at(1, 0)), "the same page");
		let back = |maker, shown| place_of_step(true, (&less, &now), &[], maker, shown);
		assert_eq!(back(None, at(0, 1)), Some(at(1, 0)), "a page that is back");
		assert_eq!(back(Some(1), at(0, 1)), Some(at(1, 0)), "made from another page");
		let one = places(&[&[1], &[3]]);
		let drawn = |maker| place_of_step(true, (&one, &now), &[], maker, at(0, 0));
		assert_eq!(drawn(Some(1)), Some(at(0, 0)), "it drew the other one");
		assert_eq!(drawn(None), Some(at(0, 1)));

		// The step that follows from another one is the user's.
		let mut s = Steps::default();
		s.did();
		s.made_in(Some(7));
		let first = s.newest();
		s.did();
		s.made_in(Some(8));
		assert!(s.join(first));
		assert_eq!(s.maker(s.newest()), Some(7));
		s.amended();
		assert_eq!(s.maker(s.newest()), Some(7));
		// An older step that got more edits has a newer id than the one that Redo brings back.
		s.did();
		s.made_in(Some(9));
		s.undid();
		s.amended();
		let redone = s.redid();
		assert_eq!(s.maker(redone), Some(9));
		let undone = s.undid();
		assert_eq!(s.maker(undone), Some(9));
	}

	#[test]
	fn steps_track_the_saved_state() {
		let mut s = Steps::default();
		assert!(!s.dirty());
		s.did();
		assert!(s.dirty());
		s.saved();
		assert!(!s.dirty());
		s.undid();
		assert!(s.dirty());
		s.redid();
		assert!(!s.dirty());
		s.undid();
		s.did();
		assert!(s.dirty(), "a different step at the same depth is not the saved state");
		s.saved();
		let cause = s.newest();
		s.did();
		assert!(!s.join(None) && !s.join(s.newest()));
		assert!(s.join(cause) && s.dirty(), "the joined step changed what was saved");
		s.saved();
		s.did();
		s.undid();
		s.amended();
		assert!(s.dirty(), "so did the amended one");
		s.undid();
		s.redid();
		s.redid();
		assert!(s.dirty());
		s.undid();
		s.undid();
		assert_eq!(s.newest(), None);
		s.cleared();
		assert!(s.dirty());
	}

	#[test]
	fn variables_round_trip() {
		let f = Definition::Function {
			params: vec!["x".into()],
			body: nspire_math::parse("x^2+1").unwrap(),
		};
		let v = variable_of("f", &f, None);
		assert_eq!(
			(v.kind, v.params.as_deref(), v.value.as_str()),
			(VarKind::Function, Some("x"), "x^2+1")
		);
		assert_eq!(definition_of(&v), Some(f.clone()));
		let list = Definition::Value(nspire_math::parse("{1,2}").unwrap());
		assert_eq!(variable_of("l", &list, None).kind, VarKind::List);
		// An own unit, as TI's software writes it.
		let unit = Definition::Value(nspire_math::parse("201.168*_m").unwrap());
		let v = variable_of("_fur", &unit, None);
		assert_eq!((v.kind, v.value.as_str()), (VarKind::Expression, "201.168*_m"));
		assert_eq!(definition_of(&v), Some(unit));
		for (value, kind) in [
			("−1/3", VarKind::Number),
			("0.5", VarKind::Number),
			("√(2)", VarKind::Expression),
			("π", VarKind::Expression),
			("x+1", VarKind::Expression),
		] {
			let v = variable_of("a", &Definition::Value(nspire_math::parse(value).unwrap()), None);
			assert_eq!(v.kind, kind, "{value}");
		}
		let existing = vec![Variable::new("A", VarKind::Number, "1")];
		let one = Definition::Value(nspire_math::parse("1").unwrap());
		let before = vec![("a".to_owned(), one, None, false)];
		let after = vec![("f".to_owned(), f, None, false)];
		let edits = variable_edits(0, &existing, &before, &after);
		assert!(matches!(&edits[0], Edit::SetVariable { variable, .. } if variable.name == "f"));
		assert!(matches!(&edits[1], Edit::DeleteVariable { name, .. } if name == "A"));
	}

	/// Only integers, decimals and fractions are numbers in TI's files; its dialogs list these.
	#[test]
	fn expressions_have_their_own_type() {
		let kind = |value: &str| variable_of("a", &Definition::Value(nspire_math::parse(value).unwrap()), None).kind;
		for number in ["12", "1/3", "−1/3", "2.5", "−7", "1.5\u{F000}20", "1.5\u{F000}−7"] {
			assert_eq!(kind(number), VarKind::Number, "{number}");
		}
		for other in [
			"x+1",
			"x",
			"√(2)",
			"π",
			"\u{F02F}+3",
			"y=2*x",
			"true",
			"3.*_m",
			"∞",
			"undef",
		] {
			assert_eq!(kind(other), VarKind::Expression, "{other}");
		}
		assert_eq!(VarKind::from_code(VarKind::Expression.code()), VarKind::Expression);
	}

	#[test]
	fn library_access_is_stored() {
		use nspire_math::LibraryAccess::{Private, Public};
		let f = |body: &str, access| {
			let body = nspire_math::parse(body).unwrap();
			let params = vec!["x".into()];
			vec![("f".to_owned(), Definition::Function { params, body }, access, false)]
		};
		let mut stored = Variable::new("f", VarKind::Function, "x");
		stored.flags = sym::with_access(sym::FLAG_DATAQUEST, Some(Public));
		let flags =
			|existing: &[Variable], before: &[_], after: &[_]| match &variable_edits(0, existing, before, after)[..] {
				[] => None,
				[Edit::SetVariable { variable, .. }] => Some(variable.flags),
				e => panic!("{e:?}"),
			};
		assert_eq!(flags(&[], &[], &f("x", Some(Public))), Some(sym::FLAG_LIB_PUBLIC));
		let stored = [stored];
		let public = f("x", Some(Public));
		assert_eq!(flags(&stored, &public, &public), None);
		// The same text with another access is a change; the other flags stay.
		let private = sym::FLAG_DATAQUEST | sym::FLAG_LIB_PRIVATE;
		assert_eq!(flags(&stored, &public, &f("x", Some(Private))), Some(private));
		// A plain Define takes the access away, as TI does.
		assert_eq!(flags(&stored, &public, &f("x+1", None)), Some(sym::FLAG_DATAQUEST));
	}

	/// Each run of the engine leaves the document with the value and the lock that the engine has.
	#[test]
	fn locks_are_stored() {
		let mut doc = Document::new(NewApp::Calculator);
		let vars = |list: &[(&str, bool)]| -> Vec<nspire_cas::Variable> {
			let value = |v: &str| Definition::Value(nspire_math::parse(v).unwrap());
			let one = |(v, locked): &(&str, bool)| ("a".to_owned(), value(v), None, *locked);
			list.iter().map(one).collect()
		};
		let runs: [&[(&str, bool)]; 9] = [
			&[("1", false)],
			&[("1", true)],
			&[("1", false)],
			&[("2", true)],
			// UnLock a:a:=3:Lock a
			&[("3", true)],
			&[("4", false)],
			&[("4", true)],
			// UnLock a:DelVar a
			&[],
			&[("5", true)],
		];
		let mut before = vars(&[]);
		for run in runs {
			let after = vars(run);
			let existing = doc.problem(0).unwrap().variables();
			for e in variable_edits(0, &existing, &before, &after) {
				doc.apply(e).unwrap();
			}
			let have = doc.problem(0).unwrap().variables();
			let have: Vec<_> = have.iter().map(|v| (v.value.as_str(), v.is_locked())).collect();
			assert_eq!(have, run);
			before = after;
		}
		// A name of a library is not the document's.
		let library = |locked| vec![("lib\\f".to_owned(), before[0].1.clone(), None, locked)];
		assert!(variable_edits(0, &[], &library(false), &library(true)).is_empty());
	}

	/// The document keeps apart what the engine keeps apart, and finds TI's `stat.\u{F021}` under the engine's name.
	#[test]
	fn statistics_results_keep_their_places() {
		let mut doc = Document::new(NewApp::Calculator);
		let defs = |list: &[(&str, &str)]| -> Vec<nspire_cas::Variable> {
			let value = |v: &str| Definition::Value(nspire_math::parse(v).unwrap());
			list.iter()
				.map(|(n, v)| ((*n).to_owned(), value(v), None, false))
				.collect()
		};
		let mut run = |before: &[(&str, &str)], after: &[(&str, &str)]| {
			let existing = doc.problem(0).unwrap().variables();
			for e in variable_edits(0, &existing, &defs(before), &defs(after)) {
				doc.apply(e).unwrap();
			}
			let vars = doc.problem(0).unwrap().variables();
			vars.into_iter().map(|v| (v.name, v.value)).collect::<Vec<_>>()
		};
		let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
			list.iter().map(|(n, v)| ((*n).to_owned(), (*v).to_owned())).collect()
		};
		let one = [("stat.Σx", "19."), ("stat.σx", "2.5"), ("stat.Σx²", "95.")];
		assert_eq!(run(&[], &one), pairs(&one));
		let two = [("stat.Σx", "7."), ("stat.σx", "2.5")];
		assert_eq!(run(&one, &two), pairs(&two));
		let f = Variable::new("stat.\u{F021}", VarKind::Number, "1.");
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: f,
		})
		.unwrap();
		let existing = doc.problem(0).unwrap().variables();
		let edits = variable_edits(0, &existing, &defs(&[("stat.f", "1.")]), &defs(&[("stat.f", "2.")]));
		assert!(matches!(&edits[..], [Edit::SetVariable { variable, .. }] if variable.name == "stat.\u{F021}"));
	}

	#[test]
	fn history_entries() {
		let parsed = nspire_math::parse("1/3").unwrap();
		let out = Outcome {
			value: parsed.clone(),
			display: nspire_math::parse("1/3").unwrap(),
			full: nspire_math::parse("1/3").unwrap(),
			warnings: vec![10_003, 10_000],
		};
		let e = history_entry("1/3", Some(&parsed), &Ok(out));
		assert_eq!(
			warning_text(&e.warnings),
			"Questionable accuracy. Operation might introduce false solutions"
		);
		assert_eq!(warning_text(&[2]), "");
		assert_eq!(
			(e.input.as_str(), e.display.as_str(), e.full.as_deref()),
			("1/3", "1/3", Some("1/3"))
		);
		let e = history_entry("2+", None, &Err("Error: Syntax error".into()));
		assert_eq!(
			(e.input.as_str(), e.display.as_str(), e.full),
			("2+", "Error: Syntax error", None)
		);
	}

	#[test]
	fn answers_skip_errors() {
		let p = |s: &str| nspire_math::parse(s).unwrap();
		assert_eq!(last_answer(&[]), None);
		let entries = [
			HistoryEntry::new("√(8.)", "2.82843").with_full("2.8284271247462"),
			HistoryEntry::new("ln(−3)", "Error: Non-real result"),
		];
		assert_eq!(last_answer(&entries), Some(p("2.8284271247462")));
		let done = [HistoryEntry::new("Define f(x)=x", "Done")];
		assert_eq!(last_answer(&done), Some(p("Done")));
		let unreadable = [HistoryEntry::new("1", "1"), HistoryEntry::new("x", "2+")];
		assert_eq!(last_answer(&unreadable), None, "never an older answer");
	}

	#[test]
	fn paragraphs_from_pieces() {
		let notes = Notes {
			paragraphs: Vec::new(),
			legacy: false,
			formats: Vec::new(),
			answer: None,
			template: Default::default(),
			answer_hidden: false,
		};
		let bold = TextFormat {
			bold: true,
			..TextFormat::default()
		};
		let text = |t: &str, f: TextFormat| Piece::Text {
			text: t.into(),
			format: f,
			id: None,
		};
		let mut added = Vec::new();
		let pieces = [text("a ", TextFormat::default()), text("b", bold), text("c", bold)];
		let p = paragraph_of(&pieces, &notes, &mut added, false);
		assert_eq!(added, [(1, bold)]);
		assert!(matches!(&p.items[0], Inline::Text(r) if r.format.is_none()));
		assert!(matches!(&p.items[1], Inline::Text(r) if r.format == Some(1)));
		assert!(matches!(&p.items[2], Inline::Text(r) if r.format == Some(1)));
		let p = paragraph_of(&pieces, &notes, &mut added, true);
		assert!(matches!(&p.items[0], Inline::Text(r) if r.format == Some(0)));
		// A foreign note whose only entry id is u32::MAX: the new format takes the lowest free id.
		let foreign = Notes {
			formats: vec![nspire_doc::apps::FormatEntry {
				id: u32::MAX,
				format: TextFormat::default(),
				plain: true,
			}],
			..notes.clone()
		};
		let mut more = Vec::new();
		paragraph_of(&[text("b", bold)], &foreign, &mut more, false);
		assert_eq!(more, [(0, bold)]);
		// Bold on red text of another font and size keeps all three.
		let red = TextFormat {
			color: 16_711_681,
			size: 16,
			font: nspire_doc::apps::Font::Math,
			..TextFormat::default()
		};
		let own = Notes {
			formats: [(0, TextFormat::default()), (4, red)]
				.map(|(id, format)| nspire_doc::apps::FormatEntry {
					id,
					format,
					plain: true,
				})
				.to_vec(),
			..notes.clone()
		};
		let piece = Piece::Text {
			text: "r".into(),
			format: TextFormat { bold: true, ..red },
			id: Some(4),
		};
		let mut more = Vec::new();
		paragraph_of(&[piece], &own, &mut more, true);
		assert_eq!(more, [(5, TextFormat { bold: true, ..red })]);
		// An empty Triangle is kept, as TI keeps it.
		let empty = [Piece::Shape {
			kind: 1,
			runs: Vec::new(),
			original: None,
		}];
		let p = paragraph_of(&empty, &notes, &mut added, true);
		assert!(matches!(&p.items[..], [Inline::Other(e)] if e.attr("name").as_deref() == Some("1tri")));
		assert!(!same_pieces(&empty, &[]));
		let a = [text("ab", bold), text("", TextFormat::default())];
		let b = [text("a", bold), text("b", bold)];
		assert!(same_pieces(&a, &b));
		assert!(!same_pieces(&a, &[text("ab", TextFormat::default())]));
		let sup = TextFormat {
			superscript: true,
			..TextFormat::default()
		};
		assert!(!same_pieces(&b, &[text("ab", sup)]));
		let math = |t: &str, active: bool| Piece::Math {
			text: t.into(),
			original: None,
			active,
		};
		assert!(
			!same_pieces(&[math("x", true)], &[math("x", false)]),
			"Deactivate is a change"
		);
		// A deactivated box stays deactivated when its text is edited.
		let p = paragraph_of(&[math("x+1", false)], &notes, &mut added, false);
		assert!(matches!(&p.items[0], Inline::Math(m) if !m.active() && m.text() == "x+1"));
		let loaded = MathBox::from_text("y");
		let p = paragraph_of(
			&[Piece::Math {
				text: "y".into(),
				original: Some(loaded.clone()),
				active: false,
			}],
			&notes,
			&mut added,
			false,
		);
		assert_eq!(p.items[0], Inline::Math(loaded.clone().with_active(false)));
		// Edited text keeps the box's attributes.
		let hidden = loaded.with_setting("iomode", "3");
		let p = paragraph_of(
			&[Piece::Math {
				text: "y+1".into(),
				original: Some(hidden),
				active: true,
			}],
			&notes,
			&mut added,
			false,
		);
		assert!(matches!(&p.items[0], Inline::Math(m) if m.text() == "y+1" && m.setting("iomode") == Some("3")));
	}

	#[test]
	fn the_part_of_a_page_that_changed() {
		let page = |lines: &[&str]| Notes {
			paragraphs: lines
				.iter()
				.map(|l| {
					Paragraph::new(match l.strip_prefix('=') {
						Some(math) => vec![Inline::Math(MathBox::from_text(math))],
						None => vec![Inline::Text(TextRun {
							text: (*l).to_owned(),
							format: None,
						})],
					})
				})
				.collect(),
			legacy: false,
			formats: Vec::new(),
			answer: None,
			template: nspire_doc::apps::Template::Default,
			answer_hidden: false,
		};
		let part = |old: &[&str], new: &[&str]| changed_part(&page(old), &page(new));
		assert_eq!(part(&["ab", "=1"], &["ab", "=1"]), None);
		// Typed at the end of a line, and taken back.
		assert_eq!(part(&["ab", "c"], &["abxy", "c"]), Some((2, 4)));
		assert_eq!(part(&["abxy", "c"], &["ab", "c"]), Some((2, 2)));
		// A line that went, and one that came back.
		assert_eq!(part(&["a", "b", "c"], &["a", "c"]), Some((2, 2)));
		assert_eq!(part(&["a", "c"], &["a", "b", "c"]), Some((2, 4)));
		// Of two boxes that changed, the first.
		assert_eq!(part(&["a", "=1", "=2"], &["a", "=3", "=4"]), Some((2, 3)));
	}

	#[test]
	fn images_on_white() {
		// One opaque red pixel, one transparent pixel, one half-transparent black pixel; rows padded to 16 bytes.
		let rgba = [255, 0, 0, 255, 9, 9, 9, 0, 0, 0, 0, 128, 0, 0, 0, 0];
		assert_eq!(stored_image_size(845, 573), (845, 573));
		assert_eq!(stored_image_size(40, 30), (40, 30));
		assert_eq!(stored_image_size(4000, 3000), (764, 573));
		assert_eq!(stored_image_size(4000, 1000), (845, 211));
		assert_eq!(stored_image_size(100, 5000), (11, 573));
		assert_eq!(stored_image_size(60_000, 2), (845, 1));
		let img = image_on_white(3, 1, 16, &rgba).unwrap();
		assert_eq!(img.rgba, [255, 0, 0, 255, 255, 255, 255, 255, 127, 127, 127, 255]);
		assert!(image_on_white(3, 2, 16, &rgba).is_none(), "short data");
		assert!(image_on_white(0, 1, 16, &rgba).is_none());
		assert!(image_on_white(5, 1, 16, &rgba).is_none(), "stride shorter than a row");
	}

	#[test]
	fn python_colours() {
		let src = "def f(x):  # one\n    return 'a#b' + \"\"\"q\nq\"\"\" + 12\n";
		let t = python_tokens(src);
		let words: Vec<(String, Token)> = t
			.iter()
			.map(|(s, e, k)| (src.chars().skip(*s).take(e - s).collect(), *k))
			.collect();
		assert_eq!(
			words,
			[
				("def".to_owned(), Token::Keyword),
				("# one".to_owned(), Token::Comment),
				("return".to_owned(), Token::Keyword),
				("'a#b'".to_owned(), Token::String),
				("\"\"\"q\nq\"\"\"".to_owned(), Token::String),
				("12".to_owned(), Token::Number),
			]
		);
	}
}
