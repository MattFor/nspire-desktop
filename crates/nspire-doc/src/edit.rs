//! Every change the editor makes to a document, applied atomically and journaled for undo/redo.

use crate::apps::{
	self, App, AppKind, CalculatorEdit, DataStatsEdit, Edit3d, EvalContext, GeometryEdit, GraphsEdit, ListsEdit,
	LuaEdit, NewApp, NotesEdit, ProgramEdit, PythonEdit, QuestionEdit, VernierEdit,
};
use crate::deps::Dependent;
use crate::document::{
	AppClip, Change, Document, Layout, MAX_PAGES, MAX_PANES, MAX_PROBLEMS, PageClip, PageId, PageSize, PaneId,
	ProblemClip, drop_placeholders, fit_places, is_widget, new_card, new_problem, nth_named, nth_widget, places,
	set_places,
};
use crate::image::Image;
use crate::journal::Target;
use crate::sym::{self, FLAG_LOCKED, Variable};
use crate::xml::{Element, Node};
use crate::{Error, invalid, structure};

/// A change to a document. [`Document::apply`] runs it atomically (all or nothing) as one undo step.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Edit {
	/// Sets a document setting (`Document.xml/settings/<name>`), adding it when missing.
	SetSetting {
		/// Setting name, e.g. `ddig`.
		name: String,
		/// Value, e.g. `7`.
		value: String,
	},
	/// Inserts a problem before `at` with one page (holding `app`, or no application).
	AddProblem {
		/// Position (`problem_count` appends).
		at: usize,
		/// Application of its first page.
		app: Option<NewApp>,
	},
	/// Deletes a problem (not the last one), with attachments only it referenced.
	DeleteProblem {
		/// Problem index.
		problem: usize,
	},
	/// Moves a problem to index `to`.
	MoveProblem {
		/// Current index.
		from: usize,
		/// New index.
		to: usize,
	},
	/// Renames a problem (`pbname`).
	RenameProblem {
		/// Problem index.
		problem: usize,
		/// New name.
		name: String,
	},
	/// Inserts a page with the single-pane layout (holding `app`, or no application).
	AddPage {
		/// Position: problem and page index (`page_count` appends).
		at: PageId,
		/// Application of the page.
		app: Option<NewApp>,
	},
	/// Deletes a page (not the last of its problem), with attachments only it referenced.
	DeletePage {
		/// The page.
		page: PageId,
	},
	/// Moves a page, also into another problem, which gets the variables and the runs it uses as with
	/// [`Edit::PastePage`]; the old problem keeps them too.
	MovePage {
		/// The page.
		page: PageId,
		/// Where it ends up: problem and final page index.
		to: PageId,
	},
	/// Inserts a copied page (from this or another document) with the attachments it names. A same-named
	/// attachment is shared when identical, except Python sources, which belong to one page. Application GUIDs
	/// the document already has get fresh ones. The problem gets the variables the page uses; when it has one with
	/// another value, the edit ends with [`Error::NameTaken`]. A DataQuest page brings the runs of its problem.
	PastePage {
		/// Position: problem and page index (`page_count` appends).
		at: PageId,
		/// The page, from [`Document::copy_page`].
		page: PageClip,
	},
	/// Inserts a copied problem (from this or another document) with its variables and the attachments its pages
	/// name. Attachments and application GUIDs as with [`Edit::PastePage`].
	PasteProblem {
		/// Position (`problem_count` appends).
		at: usize,
		/// The problem, from [`Document::copy_problem`].
		problem: ProblemClip,
	},
	/// Changes a page's layout. The applications keep their places, or take the first ones when the layout does not
	/// have all of them.
	SetLayout {
		/// The page.
		page: PageId,
		/// The layout.
		layout: Layout,
	},
	/// Puts the applications of a page into places of its layout. TI's placeholder stands in a free place in front of
	/// an application.
	SetPlaces {
		/// The page.
		page: PageId,
		/// The place of each application, which rise: the applications keep their order.
		places: Vec<usize>,
	},
	/// Swaps two applications on a page.
	SwapApps {
		/// The page.
		page: PageId,
		/// One pane index.
		a: usize,
		/// The other pane index.
		b: usize,
	},
	/// Moves the applications of the next page of the same problem onto `page` and deletes that page. At most
	/// four applications result, in TI's layout for their number.
	GroupPages {
		/// The first of the two pages.
		page: PageId,
	},
	/// Puts every application of a page after the first on a page of its own, right after it.
	UngroupPage {
		/// The page.
		page: PageId,
	},
	/// Changes the page size the document is laid out for (`cardIntendedData`, TI's Convert to).
	SetPageSize {
		/// The size.
		size: PageSize,
	},
	/// Puts an application on a page at pane position `pane.pane`, into the free place there if the page has one.
	InsertApp {
		/// Page and position.
		pane: PaneId,
		/// The application.
		app: NewApp,
	},
	/// Puts a copied application (from this or another document) on a page at pane position `pane.pane`.
	/// Variables, runs, attachments and application GUIDs as with [`Edit::PastePage`].
	PasteApp {
		/// Page and position.
		pane: PaneId,
		/// The application, from [`Document::copy_app`].
		app: AppClip,
	},
	/// Removes an application from its page, with attachments only it referenced. The others keep their places.
	RemoveApp {
		/// The pane.
		pane: PaneId,
	},
	/// Stores a variable (replacing the one with the same name). Refused for a locked variable.
	SetVariable {
		/// Problem index.
		problem: usize,
		/// The variable.
		variable: Variable,
	},
	/// Deletes a variable. Refused for a locked variable.
	DeleteVariable {
		/// Problem index.
		problem: usize,
		/// Name.
		name: String,
	},
	/// Locks or unlocks a variable. Locking clears the undo history, as TI does (SS p. 114).
	LockVariable {
		/// Problem index.
		problem: usize,
		/// Name.
		name: String,
		/// Lock (`true`) or unlock.
		locked: bool,
	},
	/// Adds, replaces (`Some`) or removes (`None`) an attachment; refused past 32 MiB, which no reader accepts.
	SetFile {
		/// Entry name: flat, no path separators.
		name: String,
		/// Contents.
		data: Option<Vec<u8>>,
	},
	/// Adds an image as a BMP attachment with a fresh `<32 hex>.BMP` name (reported as [`Change::File`]); refused
	/// when the BMP is larger than 32 MiB (about 4000 × 4000 pixels).
	AddImage {
		/// The image.
		image: Image,
	},
	/// Changes a Notes page.
	Notes {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: NotesEdit,
	},
	/// Changes a Calculator page.
	Calculator {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: CalculatorEdit,
	},
	/// Changes a Python editor page.
	Python {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: PythonEdit,
	},
	/// Changes a Program Editor page.
	Program {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: ProgramEdit,
	},
	/// Changes a Lua page.
	Lua {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: LuaEdit,
	},
	/// Stores or clears the student's answer on a Question page (and its hidden variable).
	Question {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: QuestionEdit,
	},
	/// Changes a DataQuest page.
	Vernier {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: VernierEdit,
	},
	/// Changes a Lists & Spreadsheet page.
	Lists {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: ListsEdit,
	},
	/// Changes a Graphs page (and the problem's variable of a function it defines).
	Graphs {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: GraphsEdit,
	},
	/// Changes the figure of a Graphs & Geometry page.
	Geometry {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: GeometryEdit,
	},
	/// Changes the 3D view of a Graphs or Geometry page.
	Graphs3d {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: Edit3d,
	},
	/// Changes a Data & Statistics page.
	DataStats {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: DataStatsEdit,
	},
	/// Adds, changes or deletes a slider on a Graphs, Geometry or Data & Statistics page.
	Slider {
		/// The pane.
		pane: PaneId,
		/// The change.
		edit: apps::SliderEdit,
	},
}

impl Edit {
	/// A short description, used as the undo step's label.
	pub fn label(&self) -> &'static str {
		match self {
			Edit::SetSetting { .. } => "Change Settings",
			Edit::AddProblem { .. } => "Insert Problem",
			Edit::DeleteProblem { .. } => "Delete Problem",
			Edit::MoveProblem { .. } => "Move Problem",
			Edit::RenameProblem { .. } => "Rename Problem",
			Edit::AddPage { .. } => "Insert Page",
			Edit::DeletePage { .. } => "Delete Page",
			Edit::MovePage { .. } => "Move Page",
			Edit::PastePage { .. } | Edit::PasteProblem { .. } | Edit::PasteApp { .. } => "Paste",
			Edit::SetLayout { .. } | Edit::SetPlaces { .. } => "Page Layout",
			Edit::SwapApps { .. } => "Swap Application",
			Edit::GroupPages { .. } => "Group",
			Edit::UngroupPage { .. } => "Ungroup",
			Edit::SetPageSize { .. } => "Convert",
			Edit::InsertApp { .. } => "Add Application",
			Edit::RemoveApp { .. } => "Delete Application",
			Edit::SetVariable { .. } => "Store Variable",
			Edit::DeleteVariable { .. } => "Delete Variable",
			Edit::LockVariable { .. } => "Lock Variable",
			Edit::SetFile { .. } | Edit::AddImage { .. } => "Change Attachment",
			Edit::Notes { .. } => "Edit Notes",
			Edit::Calculator { .. } => "Calculate",
			Edit::Python { .. } => "Edit Program",
			Edit::Program { .. } => "Edit Program",
			Edit::Lua { .. } => "Edit Script",
			Edit::Question { .. } => "Answer",
			Edit::Vernier { edit, .. } => edit.label(),
			Edit::Lists { .. } => "Edit Spreadsheet",
			Edit::Graphs { .. } => "Graph",
			Edit::Geometry { .. } => "Geometry",
			Edit::Graphs3d { .. } => "3D Graph",
			Edit::DataStats { .. } => "Plot",
			Edit::Slider { .. } => "Slider",
		}
	}
}

impl Document {
	/// Applies an edit atomically and records it as one undo step (or part of the open transaction).
	///
	/// Returns what changed, for the UI. On error nothing changed.
	///
	/// # Errors
	/// [`Error::InvalidEdit`] for edits that do not fit the document (indices, TI's limits, names, values XML
	/// cannot carry, locked variables); [`Error::Structure`] when the addressed XML is not
	/// shaped as expected.
	pub fn apply(&mut self, edit: Edit) -> Result<Vec<Change>, Error> {
		let (_, changes) = self.transact(edit.label(), |d| d.run_edit(edit))?;
		Ok(changes)
	}

	/// [`Document::apply`] for many edits, as one. Variables of one problem that follow each other are set in one go,
	/// and so are the edits of one Notes page: each edit alone copies what it changes.
	///
	/// # Errors
	/// As [`Document::apply`]; then no edit has changed anything.
	pub fn apply_all(&mut self, edits: Vec<Edit>) -> Result<Vec<Change>, Error> {
		if edits.is_empty() {
			return Ok(Vec::new());
		}
		let label = edits.first().map_or("", Edit::label).to_owned();
		let mut edits = edits.into_iter().peekable();
		let (_, changes) = self.transact(&label, |d| {
			while let Some(edit) = edits.next() {
				match edit {
					Edit::SetVariable { problem, variable } => {
						let mut all = vec![variable];
						while let Some(Edit::SetVariable { variable, .. }) =
							edits.next_if(|e| matches!(e, Edit::SetVariable { problem: p, .. } if *p == problem))
						{
							all.push(variable);
						}
						d.journal.moves = 0;
						d.set_variables(problem, &all)?;
					}
					Edit::Notes { pane, edit } => {
						let mut all = vec![edit];
						while let Some(Edit::Notes { edit, .. }) =
							edits.next_if(|e| matches!(e, Edit::Notes { pane: p, .. } if *p == pane))
						{
							all.push(edit);
						}
						d.edit_notes(pane, all)?;
					}
					edit => d.run_edit(edit)?,
				}
			}
			Ok(())
		})?;
		Ok(changes)
	}

	fn set_variables(&mut self, problem: usize, all: &[Variable]) -> Result<(), Error> {
		let mut locked = self.problem(problem)?.variables();
		locked.retain(Variable::is_locked);
		if let Some(old) = (locked.iter()).find(|l| all.iter().any(|v| sym::same_name(&v.name, &l.name))) {
			return Err(invalid(format!("{} is locked", old.name)));
		}
		self.mutate_problem(problem, |root| {
			all.iter().try_for_each(|v| {
				sym::set(root, v)?;
				apps::redefine_function(root, v)
			})
		})?;
		all.iter().try_for_each(|v| self.follow_variable(problem, v))
	}

	fn edit_notes(&mut self, pane: PaneId, edits: Vec<NotesEdit>) -> Result<(), Error> {
		// An image may leave the text and come back (a split paragraph): judged at the end of the step.
		let named = self.files_named_in(self.pane(pane)?.element());
		self.journal.sweep.extend(named);
		self.edit_widget(pane, AppKind::Notes, |w, ns| apps::apply_notes(w, ns, edits))
	}

	fn run_edit(&mut self, edit: Edit) -> Result<(), Error> {
		self.journal.moves = 0;
		match edit {
			Edit::SetSetting { name, value } => {
				// `gg_hideplotlabels` is longer than a variable's name may be.
				let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
				if !plain || !name.starts_with(|c: char| c.is_ascii_alphabetic()) || name.len() > 32 {
					return Err(invalid(format!("{name:?} is not a setting name")));
				}
				apps::check_text(&value)?;
				self.mutate_document_xml(|root| {
					let found = root
						.indexed_elements()
						.find(|(_, e)| e.name == "settings")
						.map(|(i, _)| i);
					let si = match found {
						Some(i) => i,
						None => {
							let at = root
								.indexed_elements()
								.find(|(_, e)| e.name == "properties")
								.map_or(0, |(i, _)| i + 1);
							root.children.insert(at, Node::Element(Element::new("settings")));
							at
						}
					};
					let Some(settings) = root.children[si].as_element_mut() else {
						unreachable!("an element")
					};
					match settings
						.children
						.iter_mut()
						.filter_map(Node::as_element_mut)
						.find(|e| e.name == name)
					{
						Some(e) if e.text() == value => {}
						Some(e) => e.set_text(&value),
						None => {
							settings.self_closing = false;
							settings.children.push(Node::Element(Element::with_text(&name, &value)));
						}
					}
					Ok(())
				})
			}
			Edit::AddProblem { at, app } => {
				if at > self.problems.len() {
					return Err(invalid(format!("cannot insert a problem at {at}")));
				}
				if self.problems.len() >= MAX_PROBLEMS {
					return Err(invalid(format!("A document holds at most {MAX_PROBLEMS} problems")));
				}
				self.insert_problem(at, new_problem())?;
				self.update_problem_count()?;
				match app {
					Some(app) => self.insert_app(
						PaneId {
							problem: at,
							page: 0,
							pane: 0,
						},
						app,
					),
					None => Ok(()),
				}
			}
			Edit::DeleteProblem { problem } => {
				if self.problems.len() <= 1 {
					return Err(invalid("a document keeps at least one problem"));
				}
				let removed = self.take_problem(problem)?;
				self.update_problem_count()?;
				let names = self.files_named_in(&removed.dom.root);
				self.drop_unreferenced(&names)
			}
			Edit::MoveProblem { from, to } => {
				if to >= self.problems.len() {
					return Err(invalid(format!("no problem position {to}")));
				}
				let p = self.take_problem(from)?;
				self.put_problem(to, p)
			}
			Edit::RenameProblem { problem, name } => {
				apps::check_text(&name)?;
				self.mutate_problem(problem, |root| {
					root.set_attr("pbname", &name);
					Ok(())
				})
			}
			Edit::AddPage { at, app } => {
				let count = self.problem(at.problem)?.page_count();
				if at.page > count {
					return Err(invalid(format!("cannot insert a page at {}", at.page)));
				}
				if count >= MAX_PAGES {
					return Err(invalid(format!("A problem holds at most {MAX_PAGES} pages")));
				}
				self.mutate_problem(at.problem, |root| {
					let pos = page_insert_position(root, at.page);
					root.children.insert(pos, Node::Element(new_card(Layout::SINGLE)));
					Ok(())
				})?;
				match app {
					Some(app) => self.insert_app(
						PaneId {
							problem: at.problem,
							page: at.page,
							pane: 0,
						},
						app,
					),
					None => Ok(()),
				}
			}
			Edit::DeletePage { page } => {
				if self.problem(page.problem)?.page_count() <= 1 {
					return Err(invalid("a problem keeps at least one page; delete the problem instead"));
				}
				let ci = self.card_index(page)?;
				let card = self.problems[page.problem].dom.root.children[ci].clone();
				self.mutate_problem(page.problem, |root| {
					root.children.remove(ci);
					Ok(())
				})?;
				let names = card.as_element().map(|c| self.files_named_in(c)).unwrap_or_default();
				self.drop_unreferenced(&names)
			}
			Edit::MovePage { page, to } => {
				let ci = self.card_index(page)?;
				if to.problem == page.problem {
					let count = self.problem(page.problem)?.page_count();
					if to.page >= count {
						return Err(invalid(format!("no page position {}", to.page)));
					}
					return self.mutate_problem(page.problem, |root| {
						let card = root.children.remove(ci);
						let pos = page_insert_position(root, to.page);
						root.children.insert(pos, card);
						Ok(())
					});
				}
				let target = self.problem(to.problem)?.page_count();
				if to.page > target || target >= MAX_PAGES {
					return Err(invalid(format!(
						"cannot put a page at {}.{}",
						to.problem + 1,
						to.page + 1
					)));
				}
				if self.problem(page.problem)?.page_count() <= 1 {
					return Err(invalid("a problem keeps at least one page"));
				}
				let mut clip = self.copy_page(page)?;
				self.mutate_problem(page.problem, |root| {
					root.children.remove(ci);
					Ok(())
				})?;
				self.mutate_problem(to.problem, |root| {
					sym::bring(root, clip.variables)?;
					if let Some(data) = &clip.data {
						apps::paste_data(root, &mut clip.card, data)?;
					}
					let pos = page_insert_position(root, to.page);
					root.children.insert(pos, Node::Element(clip.card));
					Ok(())
				})
			}
			Edit::SetLayout { page, layout } => {
				let ci = self.card_index(page)?;
				self.mutate_problem(page.problem, |root| {
					let card = root.children[ci].as_element_mut().ok_or_else(|| structure("card"))?;
					fit_places(card, layout);
					layout.write(card);
					Ok(())
				})
			}
			Edit::SetPlaces { page, places } => {
				let ci = self.card_index(page)?;
				let panes = self.problem(page.problem)?.page(page.page)?.pane_count();
				let rise = places.is_sorted_by(|a, b| a < b) && places.last().is_none_or(|&p| p < MAX_PANES);
				if places.len() != panes || !rise {
					return Err(invalid(format!("no places {places:?} for {panes} applications")));
				}
				self.mutate_problem(page.problem, |root| {
					let card = root.children[ci].as_element_mut().ok_or_else(|| structure("card"))?;
					set_places(card, &places);
					Ok(())
				})
			}
			Edit::PastePage { at, page } => self.paste_page(at, page),
			Edit::PasteProblem { at, problem } => {
				if at > self.problems.len() {
					return Err(invalid(format!("cannot insert a problem at {at}")));
				}
				if self.problems.len() >= MAX_PROBLEMS {
					return Err(invalid(format!("A document holds at most {MAX_PROBLEMS} problems")));
				}
				let mut dom = problem.problem;
				dom.root = self.adopt(dom.root, &problem.files)?;
				self.insert_problem(at, dom)?;
				self.update_problem_count()
			}
			Edit::SwapApps { page, a, b } => {
				let ci = self.card_index(page)?;
				self.mutate_problem(page.problem, |root| {
					let card = root.children[ci].as_element_mut().ok_or_else(|| structure("card"))?;
					let (Some(x), Some(y)) = (nth_widget(card, a), nth_widget(card, b)) else {
						return Err(invalid(format!("no panes {a} and {b} on that page")));
					};
					card.children.swap(x, y);
					Ok(())
				})
			}
			Edit::GroupPages { page } => {
				let next = PageId {
					page: page.page + 1,
					..page
				};
				let (ci, ni) = (self.card_index(page)?, self.card_index(next)?);
				self.mutate_problem(page.problem, |root| {
					let moved: Vec<Node> = match root.children.remove(ni) {
						Node::Element(c) => c
							.children
							.into_iter()
							.filter(|n| n.as_element().is_some_and(is_widget))
							.collect(),
						_ => return Err(structure("card")),
					};
					// An empty next page leaves the page as it is.
					if moved.is_empty() {
						return Ok(());
					}
					let card = root.children[ci].as_element_mut().ok_or_else(|| structure("card"))?;
					drop_placeholders(card);
					let apps = card.elements().filter(|e| is_widget(e)).count() + moved.len();
					let layout = Layout::of_group(apps)
						.ok_or_else(|| invalid("pages with more than four applications in all cannot be grouped"))?;
					let pos = card
						.indexed_elements()
						.filter(|(_, e)| is_widget(e))
						.last()
						.map_or(card.children.len(), |(i, _)| i + 1);
					card.children.splice(pos..pos, moved);
					card.self_closing = false;
					layout.write(card);
					Ok(())
				})
			}
			Edit::UngroupPage { page } => {
				let pages = self.problem(page.problem)?.page_count();
				let ci = self.card_index(page)?;
				self.mutate_problem(page.problem, |root| {
					let card = root.children[ci].as_element_mut().ok_or_else(|| structure("card"))?;
					drop_placeholders(card);
					let at: Vec<usize> = card
						.indexed_elements()
						.filter(|(_, e)| is_widget(e))
						.map(|(i, _)| i)
						.collect();
					if at.len() < 2 {
						return Err(invalid("the page holds a single application"));
					}
					if pages + at.len() - 1 > MAX_PAGES {
						return Err(invalid(format!("A problem holds at most {MAX_PAGES} pages")));
					}
					let mut moved: Vec<Node> = at[1..].iter().rev().map(|&i| card.children.remove(i)).collect();
					moved.reverse();
					Layout::SINGLE.write(card);
					for (k, w) in moved.into_iter().enumerate() {
						let mut c = new_card(Layout::SINGLE);
						c.children.push(w);
						root.children.insert(ci + 1 + k, Node::Element(c));
					}
					Ok(())
				})
			}
			Edit::SetPageSize { size } => self.mutate_document_xml(|root| {
				let found = root
					.indexed_elements()
					.find(|(_, e)| e.name == "cardIntendedData")
					.map(|(i, _)| i);
				let at = match found {
					Some(i) => i,
					None => {
						let at = root
							.indexed_elements()
							.find(|(_, e)| e.name == "settings")
							.map_or(0, |(i, _)| i + 1);
						root.children
							.insert(at, Node::Element(Element::new("cardIntendedData")));
						at
					}
				};
				let data = root.children[at]
					.as_element_mut()
					.ok_or_else(|| structure("cardIntendedData"))?;
				data.self_closing = false;
				for (name, value) in size.values() {
					match data
						.children
						.iter_mut()
						.filter_map(Node::as_element_mut)
						.find(|e| e.name == name)
					{
						Some(e) if e.text() == value => {}
						Some(e) => e.set_text(value),
						None => data.children.push(Node::Element(Element::with_text(name, value))),
					}
				}
				Ok(())
			}),
			Edit::InsertApp { pane, app } => self.insert_app(pane, app),
			Edit::PasteApp { pane, app } => self.paste_app(pane, app),
			Edit::RemoveApp { pane } => {
				let [ci, wi] = self.pane_path(pane)?;
				let widget = self.problems[pane.problem].dom.root.children[ci]
					.as_element()
					.and_then(|c| c.children[wi].as_element())
					.cloned();
				self.mutate_problem(pane.problem, |root| {
					let card = root.children[ci].as_element_mut().ok_or_else(|| structure("card"))?;
					let mut kept = places(card);
					kept.remove(pane.pane);
					card.children.remove(wi);
					set_places(card, &kept);
					Ok(())
				})?;
				let names = widget.map(|w| self.files_named_in(&w)).unwrap_or_default();
				self.drop_unreferenced(&names)
			}
			Edit::SetVariable { problem, variable } => self.set_variables(problem, &[variable]),
			Edit::DeleteVariable { problem, name } => {
				let var = self
					.problem(problem)?
					.variable(&name)
					.ok_or_else(|| invalid(format!("no variable {name}")))?;
				if var.is_locked() {
					return Err(invalid(format!("{} is locked", var.name)));
				}
				self.mutate_problem(problem, |root| {
					sym::remove(root, &name);
					Ok(())
				})
			}
			Edit::LockVariable { problem, name, locked } => {
				let mut var = self
					.problem(problem)?
					.variable(&name)
					.ok_or_else(|| invalid(format!("no variable {name}")))?;
				let locks = locked && !var.is_locked();
				var.flags = if locked {
					var.flags | FLAG_LOCKED
				} else {
					var.flags & !FLAG_LOCKED
				};
				self.mutate_problem(problem, |root| sym::set(root, &var))?;
				self.journal.locked |= locks;
				Ok(())
			}
			Edit::SetFile { name, data } => {
				let bad = name.is_empty()
					|| name == "."
					|| name == ".."
					|| name.contains(['/', '\\', ':'])
					|| name.chars().any(char::is_control)
					|| name == "Document.xml"
					|| (name.starts_with("Problem") && name.ends_with(".xml"));
				if bad {
					return Err(invalid(format!("{name:?} cannot be an attachment name")));
				}
				self.set_file(&name, data)
			}
			Edit::AddImage { image } => {
				let data = image.to_bmp()?;
				if data.len() > crate::document::MAX_FILE {
					return Err(invalid(
						"the image is too large for a document (at most about 4000 × 4000 pixels)",
					));
				}
				let name = self.fresh_image_name(&data);
				self.set_file(&name, Some(data))
			}
			Edit::Notes { pane, edit } => self.edit_notes(pane, vec![edit]),
			Edit::Calculator { pane, edit } => {
				let ctx = self.eval_context();
				self.edit_widget(pane, AppKind::Calculator, |w, ns| {
					apps::apply_calculator(w, ns, edit, ctx)
				})
			}
			Edit::Lua { pane, edit } => {
				if let apps::LuaEdit::SetImages(images) = &edit {
					if let Some((_, f)) = images.iter().find(|(_, f)| self.file(f).is_none()) {
						return Err(invalid(format!("the document holds no {f}")));
					}
					let named = self.files_named_in(self.pane(pane)?.element());
					self.journal.sweep.extend(named);
				}
				self.edit_widget(pane, AppKind::Lua, |w, ns| apps::apply_lua(w, ns, edit))
			}
			Edit::Vernier { pane, edit } => {
				let path = self.pane_path(pane)?;
				let ns = self.widget_ns(pane, &AppKind::Vernier)?;
				let angle = self.display_settings().angle;
				self.mutate_problem(pane.problem, |root| apps::apply_vernier(root, &path, &ns, edit, angle))
			}
			Edit::Question { pane, edit } => {
				let path = self.pane_path(pane)?;
				let ns = self.widget_ns(pane, &AppKind::Question)?;
				let fresh = self.fresh_guid();
				self.mutate_problem(pane.problem, |root| {
					apps::apply_question(root, &path, &ns, edit, &fresh)
				})
			}
			Edit::Lists { pane, edit } => {
				// Which columns' lists the edit changes: `None` is every column.
				let naming = matches!(edit, ListsEdit::SetColumnName { .. });
				if let ListsEdit::SetColumnName {
					column,
					name: Some(name),
				} = &edit
					&& let apps::App::Lists(sheet) = self.pane(pane)?.app()?
					&& sheet
						.columns
						.iter()
						.enumerate()
						.any(|(i, c)| i != *column && c.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name)))
				{
					return Err(invalid(apps::LINKED_TWICE));
				}
				let edit = match edit {
					ListsEdit::LinkCell {
						column,
						row,
						name: Some(name),
					} => self.link_cell(pane, column, row, name)?,
					edit => edit,
				};
				let touched = match &edit {
					ListsEdit::SetCell { column, .. }
					| ListsEdit::ClearCell { column, .. }
					| ListsEdit::SetColumnValues { column, .. }
					| ListsEdit::SetColumnName { column, .. } => Some(Some(*column)),
					ListsEdit::InsertRows { column, .. } | ListsEdit::DeleteRows { column, .. } => Some(*column),
					ListsEdit::Batch(_) => Some(None),
					_ => None,
				};
				self.edit_widget(pane, AppKind::Lists, |w, ns| apps::apply_lists(w, ns, edit))?;
				match touched {
					Some(column) => self.store_lists(pane, column, naming),
					None => Ok(()),
				}
			}
			Edit::Program { pane, edit } => {
				let path = self.pane_path(pane)?;
				let ns = self.widget_ns(pane, &AppKind::ProgramEditor)?;
				self.mutate_problem(pane.problem, |root| apps::apply_program(root, path, &ns, edit))
			}
			Edit::Python { pane, edit } => self.edit_python(pane, edit),
			Edit::Graphs { pane, edit } => {
				let path = self.pane_path(pane)?;
				let ns = self.widget_ns(pane, &AppKind::Graphs)?;
				if matches!(edit, apps::GraphsEdit::RemoveImage(_)) {
					let named = self.files_named_in(self.pane(pane)?.element());
					self.journal.sweep.extend(named);
				}
				let settings = apps::geometry_settings(self);
				let mut stored = Vec::new();
				self.mutate_problem(pane.problem, |root| {
					apps::keep_attached(root, path, &ns, settings, |root| {
						apps::apply_graphs(root, path, &ns, edit)?;
						if let Some(w) = root.element_mut(&path) {
							apps::set_picture_place(w, &ns)?;
						}
						apps::follow_graphs(root, path, &ns, settings)
					})?;
					stored = apps::store_numbers(root, path, &ns, settings)?;
					Ok(())
				})?;
				stored.iter().try_for_each(|v| self.follow_variable(pane.problem, v))
			}
			Edit::Graphs3d { pane, edit } => {
				let path = self.pane_path(pane)?;
				let ns = self.widget_ns(pane, &AppKind::Graphs)?;
				let settings = apps::geometry_settings(self);
				self.mutate_problem(pane.problem, |root| apps::apply_3d(root, path, &ns, edit, settings))
			}
			Edit::Geometry { pane, edit } => {
				let path = self.pane_path(pane)?;
				let ns = self.widget_ns(pane, &AppKind::Graphs)?;
				let settings = apps::geometry_settings(self);
				let mut stored = Vec::new();
				self.mutate_problem(pane.problem, |root| {
					apps::apply_geometry(root, path, &ns, edit, settings)?;
					stored = apps::store_numbers(root, path, &ns, settings)?;
					Ok(())
				})?;
				stored.iter().try_for_each(|v| self.follow_variable(pane.problem, v))
			}
			Edit::Slider { pane, edit } => {
				let path = self.pane_path(pane)?;
				let kind = self.pane(pane)?.kind();
				if !matches!(kind, AppKind::Graphs | AppKind::DataStats) {
					return Err(invalid(format!("a {} pane holds no sliders", kind.widget_type())));
				}
				self.mutate_problem(pane.problem, |root| {
					apps::apply_slider(root.element_mut(&path).ok_or_else(|| structure("pane"))?, edit)
				})
			}
			Edit::DataStats { pane, edit } => {
				let path = self.pane_path(pane)?;
				let ns = self.widget_ns(pane, &AppKind::DataStats)?;
				if matches!(edit, DataStatsEdit::AddImage { .. } | DataStatsEdit::RemoveImage(_)) {
					let named = self.files_named_in(self.pane(pane)?.element());
					self.journal.sweep.extend(named);
				}
				self.mutate_problem(pane.problem, |root| {
					if let DataStatsEdit::Colour {
						of: apps::Coloured::List(list, category),
						name,
					} = &edit
					{
						return apps::colour_datastats_list(root, &ns, (list, category.as_deref()), name);
					}
					let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
					apps::apply_datastats(w, &ns, edit.clone())?;
					if let DataStatsEdit::Colour { of, name } = &edit {
						apps::colour_variable(root, of, name);
					}
					apps::share_datastats_sources(root, &ns);
					Ok(())
				})
			}
		}
	}

	/// Shows or hides a Graphs page's entry line outside the undo journal, as TI's Ctrl+G does: no undo step, the
	/// next save writes it. Only an existing `vis` text changes, so the journal's paths stay valid. `false` when it
	/// cannot be set so (no such `vis`): use [`apps::GraphsEdit::SetEntryLine`] then.
	pub fn set_entry_line_unrecorded(&mut self, pane: PaneId, shown: bool) -> bool {
		let (Ok(path), Ok(ns)) = (self.pane_path(pane), self.widget_ns(pane, &AppKind::Graphs)) else {
			return false;
		};
		self.problems[pane.problem]
			.dom
			.root
			.element_mut(&path)
			.is_some_and(|w| apps::set_vis_in_place(w, &ns, shown))
	}

	/// Marks the document read-only, or takes the mark away, outside the undo journal. Only an existing
	/// `readOnlyMode` text changes, so the journal's paths stay valid.
	pub fn set_read_only(&mut self, on: bool) {
		let mut inner = Some(&mut self.doc_xml.root);
		for name in ["settings", "readOnlyMode"] {
			let children = inner.into_iter().flat_map(|e| &mut e.children);
			inner = children.filter_map(Node::as_element_mut).find(|e| e.name == name);
		}
		if let Some(mode) = inner {
			mode.set_text(if on { "1" } else { "0" });
		}
	}

	fn widget_ns(&self, pane: PaneId, kind: &AppKind) -> Result<crate::xml::Ns, Error> {
		let p = self.pane(pane)?;
		if &p.kind() != kind {
			return Err(invalid(format!("pane is {:?}, not {kind:?}", p.kind())));
		}
		kind.ns(p.element())
	}

	/// The edit that links a cell to the number `name`: the cell takes its value.
	fn link_cell(&self, pane: PaneId, column: usize, row: u32, name: String) -> Result<ListsEdit, Error> {
		let var = self.problem(pane.problem)?.variable(&name);
		let var = var
			.filter(|v| {
				matches!(
					v.kind,
					sym::VarKind::Number | sym::VarKind::Expression | sym::VarKind::String
				)
			})
			.ok_or_else(|| invalid(format!("{name} is not a number of the problem")))?;
		if let apps::App::Lists(sheet) = self.pane(pane)?.app()? {
			let mut links = (sheet.columns.iter().enumerate()).flat_map(|(i, c)| c.linked.iter().map(move |l| (i, l)));
			if links.any(|(i, (r, n))| (i, *r) != (column, row) && sym::same_name(n, &name)) {
				return Err(invalid(apps::LINKED_TWICE));
			}
		}
		let cell = apps::Cell {
			row,
			formula: var.value.clone(),
			data: var.value,
		};
		let name = Some(var.name);
		Ok(ListsEdit::Batch(vec![
			ListsEdit::SetCell { column, cell },
			ListsEdit::LinkCell { column, row, name },
		]))
	}

	/// The variables of linked cells get what the cells show; an empty cell or an error leaves the variable as it is.
	/// A named column is a list variable of its problem: its values from row 1 to its last cell are stored under
	/// its name. An empty cell column just `naming` a list that exists takes the list's values instead.
	fn store_lists(&mut self, pane: PaneId, column: Option<usize>, naming: bool) -> Result<(), Error> {
		let apps::App::Lists(sheet) = self.pane(pane)?.app()? else {
			return Ok(());
		};
		for (_, c) in (sheet.columns.iter().enumerate()).filter(|(i, _)| column.is_none_or(|k| k == *i)) {
			for (row, name) in &c.linked {
				let data = c.cell(*row).map_or("", |c| &c.data);
				if data.is_empty() || data.starts_with(apps::CELL_ERROR) {
					continue;
				}
				let old = self.problem(pane.problem)?.variable(name);
				if old.as_ref().is_none_or(|v| v.value != data) {
					let name = old.map_or_else(|| name.clone(), |v| v.name);
					let variable = Variable::new(&name, sym::kind_of(data), data);
					self.set_variables(pane.problem, &[variable])?;
				}
			}
		}
		for (i, c) in sheet.columns.iter().enumerate() {
			let Some(name) = c.name.as_deref().filter(|_| column.is_none_or(|k| k == i)) else {
				continue;
			};
			let value = c.list_text();
			match self.problem(pane.problem)?.variable(name) {
				Some(v) if v.value == value => {}
				Some(v) if naming && v.kind == sym::VarKind::List && c.cells.is_empty() && c.formula.is_none() => {
					self.follow_variable(pane.problem, &v)?;
				}
				Some(v) if v.is_locked() => return Err(invalid(format!("{} is locked", v.name))),
				old => {
					let name = old.map_or_else(|| name.to_owned(), |v| v.name);
					let variable = Variable::new(&name, sym::VarKind::List, &value);
					self.mutate_problem(pane.problem, |root| sym::set(root, &variable))?;
					self.follow_variable(pane.problem, &variable)?;
				}
			}
		}
		Ok(())
	}

	/// Most pages whose numbers follow variables in one edit.
	const MAX_MOVES: u32 = 100;

	/// Cells and numbers of a figure linked to a variable and columns bound to a list show its new value (TI rewrites
	/// them). A cell or a column that already holds it, such as the one it came from, keeps its formulas.
	fn follow_variable(&mut self, problem: usize, var: &Variable) -> Result<(), Error> {
		let settings = apps::geometry_settings(self);
		let mut behind = Vec::new();
		for page in self.problem(problem)?.pages() {
			for pane in page.panes().filter(|p| p.kind() == AppKind::Graphs) {
				if AppKind::Graphs
					.ns(pane.element())
					.is_ok_and(|ns| apps::is_behind(pane.element(), &ns, var))
				{
					behind.push(pane.id());
				}
			}
		}
		for pane in behind {
			// Pages that each ask for another value would follow each other for ever.
			if self.journal.moves >= Self::MAX_MOVES {
				return Err(invalid(apps::IN_USE));
			}
			self.journal.moves += 1;
			let path = self.pane_path(pane)?;
			let ns = self.widget_ns(pane, &AppKind::Graphs)?;
			let mut stored = Vec::new();
			self.mutate_problem(problem, |root| {
				apps::keep_attached(root, path, &ns, settings, |root| {
					apps::set_value(root, path, &ns, var, settings)
				})?;
				stored = apps::store_numbers(root, path, &ns, settings)?;
				Ok(())
			})?;
			stored.iter().try_for_each(|v| self.follow_variable(problem, v))?;
		}
		let mut stale = Vec::new();
		for page in self.problem(problem)?.pages() {
			for pane in page.panes().filter(|p| p.kind() == AppKind::Lists) {
				let Ok(apps::App::Lists(sheet)) = pane.app() else {
					continue;
				};
				for (column, c) in sheet.columns.iter().enumerate() {
					for (&row, _) in c.linked.iter().filter(|(_, n)| sym::same_name(n, &var.name)) {
						if c.cell(row).is_some_and(|c| c.data != var.value) {
							stale.push((pane.id(), column, row));
						}
					}
				}
			}
		}
		for (pane, column, row) in stale {
			let cell = apps::Cell {
				row,
				formula: var.value.clone(),
				data: var.value.clone(),
			};
			self.edit_widget(pane, AppKind::Lists, |w, ns| {
				apps::apply_lists(w, ns, ListsEdit::SetCell { column, cell })
			})?;
			self.store_lists(pane, Some(column), false)?;
		}
		let Some(items) = (var.kind == sym::VarKind::List)
			.then(|| apps::list_items(&var.value))
			.flatten()
		else {
			return Ok(());
		};
		let want: Vec<&str> = items.iter().map(|s| s.trim()).collect();
		let mut targets = Vec::new();
		for page in self.problem(problem)?.pages() {
			for pane in page.panes() {
				let Ok(apps::App::Lists(sheet)) = pane.app() else {
					continue;
				};
				let bound = |c: &apps::Column| {
					c.formula.is_none() && c.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&var.name))
				};
				for (i, c) in sheet.columns.iter().enumerate().filter(|(_, c)| bound(c)) {
					let have = apps::list_items(&c.list_text()).unwrap_or_default();
					if have.iter().map(|s| s.trim()).ne(want.iter().copied()) {
						targets.push((pane.id(), i));
					}
				}
			}
		}
		for (pane, column) in targets {
			let values = items.clone();
			self.edit_widget(pane, AppKind::Lists, |w, ns| {
				apps::apply_lists(w, ns, ListsEdit::SetColumnValues { column, values })
			})?;
		}
		Ok(())
	}

	/// Runs `f` on a clone of the pane's widget and journals the difference.
	fn edit_widget(
		&mut self,
		pane: PaneId,
		kind: AppKind,
		f: impl FnOnce(&mut Element, &crate::xml::Ns) -> Result<(), Error>,
	) -> Result<(), Error> {
		let path = self.pane_path(pane)?;
		let ns = self.widget_ns(pane, &kind)?;
		// Not `mutate_problem`: that copies and compares every page of the problem.
		let old = self.problems[pane.problem].dom.root.element(&path);
		let mut new = old.ok_or_else(|| structure("pane"))?.clone();
		f(&mut new, &ns)?;
		self.exec_diff(Target::Problem(pane.problem), &path, &new)
	}

	fn edit_python(&mut self, pane: PaneId, edit: PythonEdit) -> Result<(), Error> {
		let ns = self.widget_ns(pane, &AppKind::PythonEditor)?;
		let apps::App::PythonEditor(py) = self.pane(pane)?.app()? else {
			return Err(structure("Python editor"));
		};
		match edit {
			PythonEdit::SetSource(text) => {
				let data = apps::normalise_source(&text).into_bytes();
				let name = if py.name.is_empty() {
					return Err(structure("Python editor without a file name"));
				} else {
					py.name
				};
				let pyt = format!("{name}t");
				if self.file(&pyt).is_some() {
					self.set_file(&pyt, Some(data.clone()))?;
				}
				self.set_file(&name, Some(data))?;
				self.edit_widget(pane, AppKind::PythonEditor, |w, _| apps::set_dirf(w, &ns, 0, None))
			}
			PythonEdit::Rename(new) => {
				let file = apps::python_file_name(&new)?;
				if file == py.name {
					return Ok(());
				}
				if self.file(&file).is_some() || self.file(&format!("{file}t")).is_some() {
					return Err(invalid(format!("the document already holds {file}")));
				}
				self.rename_file(&py.name, &file)?;
				self.rename_file(&format!("{}t", py.name), &format!("{file}t"))?;
				self.edit_widget(pane, AppKind::PythonEditor, |w, _| {
					apps::set_dirf(w, &ns, py.dirf, Some(&file))
				})
			}
		}
	}

	/// The card of the page `pane` is on, once sure that page has room for an application at `pane.pane`.
	fn app_room(&self, pane: PaneId) -> Result<usize, Error> {
		let ci = self.card_index(pane.page_id())?;
		let panes = self.problem(pane.problem)?.page(pane.page)?.pane_count();
		if panes >= MAX_PANES {
			return Err(invalid(format!("A page holds at most {MAX_PANES} applications")));
		}
		if pane.pane > panes {
			return Err(invalid(format!("no pane position {}", pane.pane)));
		}
		Ok(ci)
	}

	/// Put `widget` into card `ci` at pane position `pane.pane`.
	fn put_widget(&mut self, pane: PaneId, ci: usize, widget: Element) -> Result<(), Error> {
		self.mutate_problem(pane.problem, |root| {
			let card = root.children[ci].as_element_mut().ok_or_else(|| structure("card"))?;
			let mut taken = places(card);
			drop_placeholders(card);
			let pos = match nth_widget(card, pane.pane) {
				Some(i) => i,
				None => card
					.indexed_elements()
					.filter(|(_, e)| is_widget(e))
					.last()
					.map_or(card.children.len(), |(i, _)| i + 1),
			};
			card.self_closing = false;
			card.children.insert(pos, Node::Element(widget));
			// The place behind the application before it; the ones that follow move on when it is not free.
			let place = pane.pane.checked_sub(1).map_or(0, |i| taken[i] + 1);
			taken.insert(pane.pane, place);
			for i in pane.pane + 1..taken.len() {
				taken[i] = taken[i].max(taken[i - 1] + 1);
			}
			set_places(card, &taken);
			// TI drops what the page's layout does not show.
			if Layout::of(card).slots().is_some_and(|n| n < taken.len())
				&& let Some(layout) = Layout::of_group(taken.len())
			{
				layout.write(card);
			}
			fit_places(card, Layout::of(card));
			Ok(())
		})
	}

	fn insert_app(&mut self, pane: PaneId, app: NewApp) -> Result<(), Error> {
		let ci = self.app_room(pane)?;
		if app == NewApp::DataQuest {
			let widget = self.mutate_problem(pane.problem, apps::new_dataquest_page)?;
			// The data goes in front of the pages.
			let ci = self.card_index(pane.page_id())?;
			return self.put_widget(pane, ci, widget);
		}
		let guid = if matches!(app.kind(), AppKind::Lists | AppKind::Graphs) {
			self.fresh_guid()
		} else {
			String::new()
		};
		let widget = apps::new_widget(&app, &guid)?;
		if let NewApp::PythonEditor { name, source } = &app {
			let file = apps::python_file_name(name)?;
			if self.file(&file).is_some() {
				return Err(invalid(format!("the document already holds {file}")));
			}
			self.set_file(&file, Some(apps::normalise_source(source).into_bytes()))?;
			// Python needs a newer format than plain pages (spec section 2.4).
			if self.version().is_some_and(|v| version_number(v) < 0x0900) {
				self.set_version(Some(*b"0901"))?;
			}
		}
		if let NewApp::PythonFile { name } = &app {
			let file = apps::python_file_name(name)?;
			if self.file(&file).is_none() {
				return Err(invalid(format!("the document holds no {file}")));
			}
		}
		self.put_widget(pane, ci, widget)?;
		let grid = self.setting("gg_grid").and_then(|v| v.trim().parse().ok());
		if let (NewApp::Graphs, Some(style @ 1..=2)) = (&app, grid) {
			let (path, ns) = (self.pane_path(pane)?, self.widget_ns(pane, &AppKind::Graphs)?);
			self.mutate_problem(pane.problem, |root| {
				apps::apply_graphs(root, path, &ns, GraphsEdit::SetGrid(style))
			})?;
		}
		Ok(())
	}

	/// An application and the attachments it names, for [`Edit::PasteApp`] (also from read-only documents).
	///
	/// # Errors
	/// [`Error::InvalidEdit`] when the pane holds no application.
	pub fn copy_app(&self, pane: PaneId) -> Result<AppClip, Error> {
		let [ci, wi] = self.pane_path(pane)?;
		let widget = self.problems[pane.problem].dom.root.children[ci]
			.as_element()
			.and_then(|c| c.children[wi].as_element())
			.cloned()
			.ok_or_else(|| structure("wdgt"))?;
		let files = self.files_with_data(&widget);
		let variables = self.variables_of(pane.problem, |p| p == pane)?;
		let data = apps::copied_data(&self.problems[pane.problem].dom.root, &widget);
		Ok(AppClip {
			widget,
			variables,
			data,
			files,
		})
	}

	/// The variables that the applications `on` use, and what those read.
	fn variables_of(&self, problem: usize, on: impl Fn(PaneId) -> bool) -> Result<Vec<Element>, Error> {
		let p = self.problem(problem)?;
		let mut own = Vec::new();
		for pane in p
			.pages()
			.flat_map(|g| g.panes().collect::<Vec<_>>())
			.filter(|q| on(q.id()))
		{
			if let Ok(App::Graphs(g)) = pane.app() {
				own.extend(apps::graph_variables(
					pane.element(),
					&AppKind::Graphs.ns(pane.element())?,
				));
				own.extend(g.scatters.into_iter().flat_map(|s| [s.x, s.y]));
			}
		}
		let is_own = |n: &str| own.iter().any(|o| sym::same_name(o, n));
		let graph = p.dependencies();
		Ok(sym::entries(p.element(), |v| {
			is_own(&v.name)
				|| graph.affected(&[&v.name]).iter().any(|d| match d {
					Dependent::Variable(n) => is_own(n),
					Dependent::MathBox { pane, .. }
					| Dependent::Column { pane, .. }
					| Dependent::Cell { pane, .. }
					| Dependent::Pane(pane) => on(*pane),
				})
		}))
	}

	fn paste_app(&mut self, pane: PaneId, clip: AppClip) -> Result<(), Error> {
		let mut widget = self.adopt(clip.widget, &clip.files)?;
		// First: a new `sym` or `controller` element moves the cards.
		self.mutate_problem(pane.problem, |root| {
			sym::bring(root, clip.variables)?;
			clip.data.map_or(Ok(()), |d| apps::paste_data(root, &mut widget, &d))
		})?;
		let ci = self.app_room(pane)?;
		self.put_widget(pane, ci, widget)
	}

	/// A page and the attachments it names, for [`Edit::PastePage`] (also from read-only documents).
	///
	/// # Errors
	/// [`Error::InvalidEdit`] when the page does not exist.
	pub fn copy_page(&self, page: PageId) -> Result<PageClip, Error> {
		let ci = self.card_index(page)?;
		let card = self.problems[page.problem].dom.root.children[ci]
			.as_element()
			.cloned()
			.ok_or_else(|| structure("card"))?;
		let files = self.files_with_data(&card);
		let variables = self.variables_of(page.problem, |p| p.page == page.page)?;
		let data = apps::copied_data(&self.problems[page.problem].dom.root, &card);
		Ok(PageClip {
			card,
			variables,
			data,
			files,
		})
	}

	/// A problem with its variables and the attachments it names, for [`Edit::PasteProblem`] (also from read-only
	/// documents).
	///
	/// # Errors
	/// [`Error::InvalidEdit`] when the problem does not exist.
	pub fn copy_problem(&self, problem: usize) -> Result<ProblemClip, Error> {
		let p = self
			.problems
			.get(problem)
			.ok_or_else(|| invalid(format!("no problem {problem}")))?;
		Ok(ProblemClip {
			problem: p.dom.clone(),
			files: self.files_with_data(&p.dom.root),
		})
	}

	/// The attachments `e` names, with their contents.
	fn files_with_data(&self, e: &Element) -> Vec<(String, Vec<u8>)> {
		self.files_named_in(e)
			.into_iter()
			.filter_map(|n| self.file(&n).map(|f| (n, f.data.clone())))
			.collect()
	}

	fn paste_page(&mut self, at: PageId, clip: PageClip) -> Result<(), Error> {
		let count = self.problem(at.problem)?.page_count();
		if at.page > count {
			return Err(invalid(format!("cannot insert a page at {}", at.page)));
		}
		if count >= MAX_PAGES {
			return Err(invalid(format!("A problem holds at most {MAX_PAGES} pages")));
		}
		let mut card = self.adopt(clip.card, &clip.files)?;
		self.mutate_problem(at.problem, |root| {
			sym::bring(root, clip.variables)?;
			clip.data.map_or(Ok(()), |d| apps::paste_data(root, &mut card, &d))?;
			let pos = page_insert_position(root, at.page);
			root.children.insert(pos, Node::Element(card));
			Ok(())
		})
	}

	/// Take in a copied problem, card or `wdgt` and its attachments: a same-named attachment is shared when
	/// identical; a Python program whose name is taken gets another one; GUIDs the document already has get fresh
	/// ones; Python raises the format version.
	fn adopt(&mut self, mut card: Element, files: &[(String, Vec<u8>)]) -> Result<Element, Error> {
		let mut programs = Vec::new();
		apps::program_names(&card, &mut programs);
		let taken = |d: &Document, n: &str| d.file(n).is_some() || d.file(&format!("{n}t")).is_some();
		let mut renamed: Vec<(String, String)> = Vec::new();
		for name in &programs {
			if taken(self, name) && !renamed.iter().any(|(old, _)| old == name) {
				let stem = name.strip_suffix(".py").unwrap_or(name);
				// TI's names: aa1.py, aa2.py.
				let free = (1..).map(|n| format!("{stem}{n}.py")).find(|n| {
					!taken(self, n)
						&& !programs.contains(n)
						&& !renamed.iter().any(|(_, new)| new == n)
						&& !files.iter().any(|(f, _)| f == n)
				});
				renamed.extend(free.map(|new| (name.clone(), new)));
			}
		}
		for (old, new) in &renamed {
			apps::rename_program(&mut card, old, new)?;
		}
		for (name, data) in files {
			let new = renamed
				.iter()
				.find_map(|(old, new)| match name.strip_prefix(old.as_str()) {
					Some("") => Some(new.clone()),
					Some("t") => Some(format!("{new}t")),
					_ => None,
				});
			match self.file(new.as_deref().unwrap_or(name)) {
				// A text that only names a program leaves the document's own as it is.
				Some(f) if f.data == *data || name.ends_with(".py") || name.ends_with(".pyt") => {}
				Some(_) => return Err(invalid(format!("the document already holds {name}"))),
				None => self.set_file(new.as_deref().unwrap_or(name), Some(data.clone()))?,
			}
		}
		let widgets: Vec<&Element> = if is_widget(&card) {
			vec![&card]
		} else {
			// A problem's widgets are one level further down, in its cards.
			card.elements()
				.chain(
					card.elements()
						.filter(|e| e.local_name() == "card")
						.flat_map(Element::elements),
				)
				.filter(|e| is_widget(e))
				.collect()
		};
		let python = widgets.iter().any(|w| AppKind::of(w) == AppKind::PythonEditor);
		// The sheet, script or graph of a question is a widget in it.
		let questions = widgets.iter().flat_map(|w| w.elements());
		let questions = questions.filter(|e| e.local_name() == "ques");
		let inside: Vec<&Element> = questions.flat_map(Element::elements).filter(|e| is_widget(e)).collect();
		let taken: Vec<String> = widgets
			.into_iter()
			.chain(inside)
			.filter_map(|w| w.elements().find(|e| e.local_name() == "guid").map(Element::text))
			.filter(|g| !g.is_empty() && self.contains_text(g))
			.collect();
		if !taken.is_empty() {
			let mut xml = card.to_xml();
			for g in taken {
				let fresh = self.fresh_guid();
				xml = xml.replace(&g, &fresh);
			}
			card = crate::xml::parse(&xml)
				.map_err(|error| Error::Xml {
					entry: "card".into(),
					error,
				})?
				.root;
		}
		if python && self.version().is_some_and(|v| version_number(v) < 0x0900) {
			self.set_version(Some(*b"0901"))?;
		}
		Ok(card)
	}

	fn update_problem_count(&mut self) -> Result<(), Error> {
		let n = self.problems.len().to_string();
		self.mutate_document_xml(|root| {
			match root
				.children
				.iter_mut()
				.filter_map(Node::as_element_mut)
				.find(|e| e.name == "nps")
			{
				Some(e) => e.set_text(&n),
				None => root.children.push(Node::Element(Element::with_text("nps", &n))),
			}
			Ok(())
		})
	}

	/// Attachments a subtree names, plus the working copies of named `.py` files.
	pub(crate) fn files_named_in(&self, e: &Element) -> Vec<String> {
		let xml = e.to_xml();
		let mut names: Vec<String> = self
			.files
			.iter()
			.filter(|f| crate::document::names_file(&xml, &f.name))
			.map(|f| f.name.clone())
			.collect();
		let pyt: Vec<String> = names
			.iter()
			.filter(|n| n.ends_with(".py"))
			.map(|n| format!("{n}t"))
			.collect();
		names.extend(pyt);
		names
	}

	/// The document's modes as a Calculator context (`angf`, `cplxf`, `exapp`).
	fn eval_context(&self) -> EvalContext {
		let n = |k: &str| self.setting(k).and_then(|v| v.trim().parse().ok()).unwrap_or(1);
		EvalContext {
			angle: n("angf"),
			complex: n("cplxf"),
			calculation: n("exapp"),
		}
	}
}

/// Where a page lands so that it becomes page `page`: before the current page `page`, else after the last page.
fn page_insert_position(root: &Element, page: usize) -> usize {
	nth_named(root, "card", page).unwrap_or_else(|| {
		root.indexed_elements()
			.filter(|(_, e)| e.local_name() == "card" || e.local_name() == "sym")
			.last()
			.map_or(root.children.len(), |(i, _)| i + 1)
	})
}

/// The version stamp as a number (`0601` → 0x0601).
fn version_number(v: [u8; 4]) -> u32 {
	std::str::from_utf8(&v)
		.ok()
		.and_then(|s| u32::from_str_radix(s, 16).ok())
		.unwrap_or(0)
}
