//! Random edits for the property tests, shaped by the document they apply to.
#![allow(dead_code)] // each test binary uses part of it

use nspire_doc::apps::{
	CalculatorEdit, Cell, HistoryEntry, Inline, ListsEdit, LuaEdit, MathBox, NotesEdit, Paragraph, ProgramEdit,
	PythonEdit,
};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{AppKind, Document, Edit, Layout, NewApp, PageId, PaneId};
use nspire_math::LibraryAccess;

/// Every pane of a kind.
pub fn panes_of(doc: &Document, kind: &AppKind) -> Vec<PaneId> {
	doc.problems()
		.flat_map(|p| {
			p.pages()
				.flat_map(|g| {
					g.panes()
						.filter(|w| &w.kind() == kind)
						.map(|w| w.id())
						.collect::<Vec<_>>()
				})
				.collect::<Vec<_>>()
		})
		.collect()
}

fn pick<T: Copy>(items: &[T], a: u8) -> Option<T> {
	(!items.is_empty()).then(|| items[usize::from(a) % items.len()])
}

/// A document with one pane of every editable kind, over two problems.
pub fn sample_document() -> Document {
	let mut d = Document::new(NewApp::Notes);
	let apps = [
		NewApp::Calculator,
		NewApp::Lists,
		NewApp::PythonEditor {
			name: "prog".into(),
			source: "print('hi')\n".into(),
		},
		NewApp::Program {
			name: "greet".into(),
			kind: nspire_math::BlockKind::Prgm,
		},
		NewApp::Lua {
			source: "function on.paint(gc) gc:drawString(\"hi\", 10, 10) end".into(),
		},
	];
	for (i, app) in apps.into_iter().enumerate() {
		d.apply(Edit::AddPage {
			at: PageId {
				problem: 0,
				page: i + 1,
			},
			app: Some(app),
		})
		.expect("sample page");
	}
	d.apply(Edit::AddProblem {
		at: 1,
		app: Some(NewApp::Notes),
	})
	.expect("sample problem");
	d.clear_history();
	d
}

/// An edit chosen by `kind` with parameters `a`, `b` and `text`; `None` when the document has nothing to edit.
pub fn random_edit(doc: &Document, kind: u8, a: u8, b: u8, text: &str) -> Option<Edit> {
	let problems = doc.problem_count();
	// A damaged document can open with no problem or a problem without pages.
	let problem = usize::from(a).checked_rem(problems)?;
	let pages = doc.problem(problem).ok()?.page_count();
	let page = PageId {
		problem,
		page: usize::from(b).checked_rem(pages)?,
	};
	let new_app = |n: u8| match n % 3 {
		0 => NewApp::Notes,
		1 => NewApp::Calculator,
		_ => NewApp::Lists,
	};
	Some(match kind % 17 {
		0 => Edit::SetSetting {
			name: "ddig".into(),
			value: (a % 13 + 1).to_string(),
		},
		1 => Edit::AddPage {
			at: PageId {
				problem,
				page: usize::from(b) % (pages + 1),
			},
			app: Some(new_app(a / 3)),
		},
		2 => Edit::DeletePage { page },
		3 => Edit::MovePage {
			page,
			to: PageId {
				problem: usize::from(b) % problems,
				page: usize::from(a / 2) % pages,
			},
		},
		4 => Edit::AddProblem {
			at: usize::from(b) % (problems + 1),
			app: Some(new_app(b)),
		},
		5 => Edit::DeleteProblem { problem },
		6 => Edit::MoveProblem {
			from: problem,
			to: usize::from(b) % problems,
		},
		7 => Edit::SetVariable {
			problem,
			variable: Variable::new(&format!("v{}", b % 4), VarKind::String, &format!("\"{text}\"")),
		},
		8 => Edit::DeleteVariable {
			problem,
			name: format!("V{}", b % 4),
		},
		9 => {
			let pane = pick(&panes_of(doc, &AppKind::Notes), a)?;
			Edit::Notes {
				pane,
				edit: match b % 4 {
					0 => NotesEdit::InsertParagraph {
						index: 0,
						paragraph: Paragraph::new(vec![
							Inline::Math(MathBox::from_text(text)),
							Inline::Text(nspire_doc::apps::TextRun {
								text: text.into(),
								style: nspire_doc::apps::TextStyle::Keyword,
								format: Some(0),
							}),
						]),
					},
					1 => NotesEdit::SetText(text.into()),
					2 => NotesEdit::RemoveParagraph(usize::from(a % 3)),
					_ => NotesEdit::SetParagraph {
						index: usize::from(a % 2),
						paragraph: Paragraph::text(text),
					},
				},
			}
		}
		10 => {
			let pane = pick(&panes_of(doc, &AppKind::Calculator), a)?;
			Edit::Calculator {
				pane,
				edit: match b % 4 {
					0 | 1 => CalculatorEdit::Push(HistoryEntry::new(text, "1").with_full(text)),
					2 => CalculatorEdit::Remove(usize::from(a % 3)),
					_ => CalculatorEdit::Clear,
				},
			}
		}
		11 => {
			let pane = pick(&panes_of(doc, &AppKind::Lists), a)?;
			let column = usize::from(b % 27);
			Edit::Lists {
				pane,
				edit: match a % 8 {
					0 => ListsEdit::SetCell {
						column,
						cell: Cell {
							row: u32::from(b % 5) + 1,
							formula: format!("={text}"),
							data: text.into(),
						},
					},
					1 => ListsEdit::ClearCell {
						column,
						row: u32::from(b % 5) + 1,
					},
					2 => ListsEdit::SetColumnName {
						column,
						name: b.is_multiple_of(2).then(|| format!("l{}", b % 3)),
					},
					3 => ListsEdit::InsertRows {
						column: b.is_multiple_of(2).then_some(column),
						at: u32::from(b % 4) + 1,
						count: u32::from(a % 3) + 1,
					},
					4 => ListsEdit::DeleteRows {
						column: b.is_multiple_of(2).then_some(column),
						at: u32::from(b % 4) + 1,
						count: u32::from(a % 3) + 1,
					},
					5 => ListsEdit::InsertColumn { at: column },
					6 => ListsEdit::DeleteColumn { at: column },
					_ => ListsEdit::SetColumnWidth {
						column,
						width: u32::from(b) + 20,
					},
				},
			}
		}
		12 => {
			let pane = pick(&panes_of(doc, &AppKind::PythonEditor), a)?;
			Edit::Python {
				pane,
				edit: if b.is_multiple_of(2) {
					PythonEdit::SetSource(text.into())
				} else {
					PythonEdit::Rename(format!("p{}", a % 3))
				},
			}
		}
		13 => {
			let pane = pick(&panes_of(doc, &AppKind::ProgramEditor), a)?;
			Edit::Program {
				pane,
				edit: match b % 3 {
					0 => ProgramEdit::SetBody {
						params: "x".into(),
						body: vec![format!("Disp {text:?}"), "Disp x".into()],
					},
					1 => ProgramEdit::Store,
					_ => ProgramEdit::SetAccess(if a.is_multiple_of(2) {
						Some(LibraryAccess::Public)
					} else {
						None
					}),
				},
			}
		}
		14 => {
			let pane = pick(&panes_of(doc, &AppKind::Lua), a)?;
			Edit::Lua {
				pane,
				edit: LuaEdit::SetSource(text.into()),
			}
		}
		15 => match b % 6 {
			0 => Edit::GroupPages { page },
			1 => Edit::UngroupPage { page },
			2 => Edit::SwapApps { page, a: 0, b: 1 },
			3 => Edit::PastePage {
				at: PageId {
					problem: usize::from(a / 2) % problems,
					page: 0,
				},
				page: doc.copy_page(page).ok()?,
			},
			_ => Edit::SetLayout {
				page,
				layout: if a.is_multiple_of(2) {
					Layout::LEFT_RIGHT
				} else {
					Layout::SINGLE
				},
			},
		},
		_ => match a % 2 {
			0 => Edit::InsertApp {
				pane: PaneId {
					problem,
					page: page.page,
					pane: 0,
				},
				app: new_app(b),
			},
			_ => Edit::RemoveApp {
				pane: PaneId {
					problem,
					page: page.page,
					pane: usize::from(b % 2),
				},
			},
		},
	})
}
