//! Documents built by this crate: new documents, every edit, undo/redo, change notifications, limits, images,
//! variables, libraries and dependencies, plus property tests over random edit sequences and malformed input.

// Helpers outside #[test] functions unwrap too.
#![allow(clippy::unwrap_used)]

mod common;

use common::{panes_of, random_edit, sample_document};
use nspire_doc::apps::{
	CalculatorEdit, Cell, GraphsEdit, HistoryEntry, ImageRef, Inline, ListsEdit, LuaEdit, MathBox, NotesEdit,
	Paragraph, ProgramEdit, PythonEdit, StatLink,
};
use nspire_doc::deps::Dependent;
use nspire_doc::image::Image;
use nspire_doc::sym::{FLAG_LIB_PUBLIC, LibraryIndex, VarKind, Variable};
use nspire_doc::{App, AppKind, Change, Document, Edit, Error, Layout, NewApp, PageId, PageSize, PaneId};
use nspire_math::{BlockKind, LibraryAccess};
use proptest::prelude::*;

const P0: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn app(doc: &Document, id: PaneId) -> App {
	doc.pane(id).unwrap().app().unwrap()
}

fn reopen(doc: &Document) -> Document {
	let bytes = doc.save().unwrap();
	let back = Document::open(&bytes).unwrap();
	assert_eq!(back.save().unwrap(), bytes, "a reopened document saves identically");
	back
}

/// A list question as TI's software saves it: its sheet follows the answer, Undo and Redo give the same bytes back,
/// and a copy of the page has its own answer.
#[test]
fn a_list_answer_in_the_sheet_undoes_and_copies() {
	use nspire_doc::apps::{Answer, QuestionEdit};
	let column =
		"<tb:column type=\"cell-column\"><tb:columnWidth>140</tb:columnWidth><tb:cells></tb:cells></tb:column>";
	let xml = format!(
		"<?xml version=\"1.0\" encoding=\"UTF-8\" ?><prob xmlns=\"urn:TI.Problem\" ver=\"1.0\" pbname=\"\"><sym></sym>\
		 <card clay=\"0\"><wdgt xmlns:qn=\"urn:TI.QuestionApp\" type=\"TI.QuestionApp\" ver=\"1.0\"><qn:guid>\
		 33F7C25075CC47B2A03B3C86D18DDF8A</qn:guid><qn:ques tmpl=\"17\" vers=\"2.0\"><qn:list nlst=\"1\"></qn:list>\
		 <qn:srsp><qn:frsp>list({{}},\"Organ\")</qn:frsp></qn:srsp><qn:wdgt xmlns:tb=\"urn:tabulator\" type=\"tabulator\" \
		 ver=\"1.0\"><tb:guid>709F50A7BD2E49F190F62F3DFD66FEE4</tb:guid><tb:table><tb:columns>{column}</tb:columns></tb:table></qn:wdgt></qn:ques></wdgt></card></prob>"
	);
	let mut pkg = nspire_tns::Package::read(&Document::new(NewApp::Notes).save().unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
	let header = e.cipher_header();
	e.set_xml(&xml, header).unwrap();
	let mut doc = Document::open(&pkg.write().unwrap()).unwrap();
	let page = PageId { problem: 0, page: 0 };
	let answer = |page: usize, text: &str| Edit::Question {
		pane: PaneId { page, ..P0 },
		edit: QuestionEdit::Answer(Answer::Fields(vec![text.into()])),
	};
	let empty = doc.save().unwrap();
	doc.apply(answer(0, "1,\"two\"")).unwrap();
	let first = doc.save().unwrap();
	doc.apply(Edit::Question {
		pane: P0,
		edit: QuestionEdit::Clear,
	})
	.unwrap();
	doc.undo().unwrap();
	assert_eq!(doc.save().unwrap(), first);
	doc.undo().unwrap();
	assert_eq!(doc.save().unwrap(), empty);
	doc.redo().unwrap();
	assert_eq!(doc.save().unwrap(), first);

	let clip = doc.copy_page(page).unwrap();
	doc.apply(Edit::PastePage {
		at: PageId { problem: 0, page: 1 },
		page: clip,
	})
	.unwrap();
	doc.apply(answer(1, "3")).unwrap();
	let doc = reopen(&doc);
	let held = |page: usize| match app(&doc, PaneId { page, ..P0 }) {
		App::Question(q) => (q.answer(), q.variable.unwrap()),
		other => panic!("{other:?}"),
	};
	for (page, text, value) in [(0, "1,\"two\"", "{1,\"two\"}"), (1, "3", "{3}")] {
		let (answer, name) = held(page);
		assert_eq!(answer, Some(Answer::Fields(vec![text.into()])));
		assert_eq!(doc.problem(0).unwrap().variable(&name).unwrap().value, value);
	}
	let pkg = nspire_tns::Package::read(&doc.save().unwrap()).unwrap();
	let xml = pkg
		.entries
		.iter()
		.find(|e| e.name == "Problem1.xml")
		.unwrap()
		.xml()
		.unwrap();
	assert_eq!(xml.matches("<tb:rowId>1</tb:rowId>").count(), 2);
	assert_eq!(xml.matches("<tb:guid>").count(), 2);
	assert_eq!(
		xml.matches("709F50A7BD2E49F190F62F3DFD66FEE4").count(),
		1,
		"one sheet, one GUID"
	);
	assert_eq!(xml.matches("<tb:data>&quot;two&quot;</tb:data>").count(), 1, "{xml}");
}

/// A document of `n` files of 30 MiB each, as inserted photos make it.
fn with_files(n: usize) -> Document {
	let mut doc = Document::new(NewApp::Notes);
	for i in 0..n {
		doc.apply(Edit::SetFile {
			name: format!("{i}.BMP"),
			data: Some(vec![i as u8; 30 << 20]),
		})
		.unwrap();
	}
	doc
}

#[test]
fn a_document_past_128_mib_opens_again() {
	let bytes = with_files(5).save().unwrap();
	let mut back = Document::open(&bytes).unwrap();
	assert!(back.file("4.BMP").unwrap().data.iter().all(|b| *b == 4));
	assert_eq!(back.save().unwrap(), bytes);
	// An attachment that changes, and one put back by Undo, are written as they are now.
	back.apply(Edit::SetFile {
		name: "4.BMP".into(),
		data: Some(vec![9; 100]),
	})
	.unwrap();
	let edited = Document::open(&back.save().unwrap()).unwrap();
	assert_eq!(edited.file("4.BMP").unwrap().data, [9; 100]);
	back.undo().unwrap();
	assert_eq!(back.save().unwrap(), bytes);
}

#[test]
fn a_document_that_could_not_open_again_is_not_saved() {
	let doc = with_files((nspire_tns::MAX_TOTAL / (30 << 20)) + 1);
	assert!(matches!(doc.save(), Err(Error::TooLarge)));
}

/// Pages of one problem with every cell of their spreadsheets filled.
fn full_sheets(n: usize) -> Document {
	let mut doc = Document::new(NewApp::Lists);
	for _ in 1..n {
		doc.apply(Edit::AddPage {
			at: PageId { problem: 0, page: 1 },
			app: Some(NewApp::Lists),
		})
		.unwrap();
	}
	for page in 0..n {
		let cell = |column, row| ListsEdit::SetCell {
			column,
			cell: Cell {
				row,
				formula: "=a1+1".into(),
				data: "1234.5678".into(),
			},
		};
		let all = (0..26).flat_map(|c| (1..=2500).map(move |r| cell(c, r)));
		doc.apply(Edit::Lists {
			pane: PaneId {
				problem: 0,
				page,
				pane: 0,
			},
			edit: ListsEdit::Batch(all.collect()),
		})
		.unwrap();
	}
	doc
}

#[test]
fn an_edit_costs_its_page_not_the_whole_problem() {
	let mut doc = full_sheets(1);
	let at = PageId { problem: 0, page: 1 };
	let app = Some(NewApp::Notes);
	doc.apply(Edit::AddPage { at, app }).unwrap();
	let start = nspire_test::CpuInstant::now();
	doc.apply(Edit::Notes {
		pane: PaneId {
			problem: 0,
			page: 1,
			pane: 0,
		},
		edit: NotesEdit::SetText("short".into()),
	})
	.unwrap();
	let notes = start.elapsed();
	let start = nspire_test::CpuInstant::now();
	let sheet = doc.problem(0).unwrap().element().clone();
	assert!(
		notes * 4 < start.elapsed(),
		"{notes:?} beside {} items",
		sheet.children.len()
	);
}

#[test]
fn a_problem_of_full_spreadsheets_opens_again_or_is_not_saved() {
	let mut doc = full_sheets(3);
	let bytes = doc.save().unwrap();
	assert_eq!(Document::open(&bytes).unwrap().save().unwrap(), bytes);
	// One problem is one entry of at most 32 MiB.
	doc.apply(Edit::Lists {
		pane: P0,
		edit: ListsEdit::SetCell {
			column: 0,
			cell: Cell {
				row: 1,
				formula: String::new(),
				data: "1".repeat(nspire_tns::MAX_ENTRY),
			},
		},
	})
	.unwrap();
	assert!(matches!(doc.save(), Err(Error::TooLarge)));
}

#[test]
fn new_documents_open_as_created() {
	let apps = [
		NewApp::Notes,
		NewApp::Calculator,
		NewApp::Lists,
		NewApp::PythonEditor {
			name: "hello".into(),
			source: "print('hi')\r\n".into(),
		},
		NewApp::PythonShell,
		NewApp::Program {
			name: "f".into(),
			kind: BlockKind::Func,
		},
		NewApp::Lua { source: "x = 1".into() },
	];
	for a in apps {
		let doc = Document::new(a.clone());
		assert!(!doc.can_undo());
		let bytes = doc.save().unwrap();
		assert_eq!(Document::new(a.clone()).save().unwrap(), bytes, "deterministic");
		let want = if matches!(a, NewApp::PythonEditor { .. }) {
			*b"0901"
		} else {
			*b"0601"
		};
		assert_eq!(&bytes[..10], [b"*TIMLP".as_slice(), &want].concat());
		let back = reopen(&doc);
		assert_eq!(back.problem(0).unwrap().page(0).unwrap().kind(), Some(a.kind()));
		assert_eq!(back.page_size(), Some((320, 217)));
		assert_eq!(back.setting("casAndExactMode").as_deref(), Some("1"));
		// TI's new document: Boldness 150 %.
		assert_eq!(back.setting("boldnessFactor").as_deref(), Some("150"));
		assert!(back.properties().is_none());
		// nspire-tns's own previewer reads it too.
		let preview = nspire_tns::Document::read(&bytes).unwrap();
		assert_eq!(preview.problems[0].pages.len(), 1);
	}
	let py = Document::new(NewApp::PythonEditor {
		name: "hello.py".into(),
		source: "print('hi')\r\n".into(),
	});
	assert_eq!(py.file("hello.py").unwrap().data, b"print('hi')\n");
	let App::PythonEditor(p) = app(&py, P0) else { panic!() };
	assert_eq!(
		(p.name.as_str(), p.dirf, p.source.as_deref()),
		("hello.py", 0, Some("print('hi')\n"))
	);
	let empty = Document::empty();
	assert_eq!(empty.problem(0).unwrap().page(0).unwrap().kind(), None);
	reopen(&empty);
}

#[test]
fn read_only_documents_take_edits_and_lose_the_mark_without_a_step() {
	let mut source = Document::new(NewApp::Notes);
	source.set_read_only(true);
	let bytes = source.save().unwrap();
	let mut doc = Document::open(&bytes).unwrap();
	assert!(doc.read_only());
	assert_eq!(doc.save().unwrap(), bytes);
	let text = |d: &Document| d.pane(P0).unwrap().element().to_xml();
	let old = text(&doc);
	doc.apply(Edit::Notes {
		pane: P0,
		edit: NotesEdit::SetText("changed".into()),
	})
	.unwrap();
	assert!(doc.read_only());
	doc.set_read_only(false);
	let copy = reopen(&doc);
	assert!(!copy.read_only());
	assert!(text(&copy).contains("changed"));
	doc.undo().unwrap();
	assert_eq!(text(&doc), old);
	assert!(!doc.read_only() && !doc.can_undo());
}

#[test]
fn every_application_edits_and_reads_back() {
	let mut doc = sample_document();
	let pane = |k: AppKind| panes_of(&doc, &k)[0];
	let notes = pane(AppKind::Notes);
	let calc = pane(AppKind::Calculator);
	let lists = pane(AppKind::Lists);
	let python = pane(AppKind::PythonEditor);
	let program = pane(AppKind::ProgramEditor);
	let lua = pane(AppKind::Lua);
	doc.apply(Edit::Notes {
		pane: notes,
		edit: NotesEdit::SetText("Title line\n\nx < y & \"z\"".into()),
	})
	.unwrap();
	doc.apply(Edit::Notes {
		pane: notes,
		edit: NotesEdit::InsertParagraph {
			index: 1,
			paragraph: Paragraph::new(vec![Inline::Math(MathBox::new(
				&nspire_math::parse("√(a)+1/2").unwrap(),
			))]),
		},
	})
	.unwrap();
	doc.apply(Edit::Calculator {
		pane: calc,
		edit: CalculatorEdit::Push(HistoryEntry::new("solve(x^2=2,x)", "x=−√(2) or x=√(2)")),
	})
	.unwrap();
	doc.apply(Edit::Lists {
		pane: lists,
		edit: ListsEdit::SetColumnName {
			column: 0,
			name: Some("xs".into()),
		},
	})
	.unwrap();
	doc.apply(Edit::Python {
		pane: python,
		edit: PythonEdit::Rename("renamed".into()),
	})
	.unwrap();
	doc.apply(Edit::Python {
		pane: python,
		edit: PythonEdit::SetSource("import math\nprint(math.pi)\n".into()),
	})
	.unwrap();
	doc.apply(Edit::Program {
		pane: program,
		edit: ProgramEdit::SetBody {
			params: "n".into(),
			body: vec!["Disp n^2".into()],
		},
	})
	.unwrap();
	doc.apply(Edit::Program {
		pane: program,
		edit: ProgramEdit::Store,
	})
	.unwrap();
	doc.apply(Edit::Lua {
		pane: lua,
		edit: nspire_doc::apps::LuaEdit::SetSource("print(1)".into()),
	})
	.unwrap();
	let back = reopen(&doc);
	let App::Notes(n) = app(&back, notes) else { panic!() };
	assert_eq!(n.plain_text(), "Title line\n√(a)+1/2\n\nx < y & \"z\"");
	let App::Calculator(c) = app(&back, calc) else { panic!() };
	assert_eq!(c.entries[0].display, "x=−√(2) or x=√(2)");
	assert_eq!(c.entries[0].context.unwrap().angle, 1);
	let App::Lists(s) = app(&back, lists) else { panic!() };
	assert_eq!(s.columns[0].name.as_deref(), Some("xs"));
	let App::PythonEditor(p) = app(&back, python) else {
		panic!()
	};
	assert_eq!(p.name, "renamed.py");
	assert_eq!(p.source.as_deref(), Some("import math\nprint(math.pi)\n"));
	assert!(back.file("prog.py").is_none());
	let App::Program(g) = app(&back, program) else { panic!() };
	assert!(!g.dirty);
	// TI's split: the editor's text in the stored definition, the normal form in the variable.
	assert_eq!(
		g.stored.as_deref(),
		Some("Define greet(n)=\nPrgm\r:Disp n^(2)\r:EndPrgm")
	);
	let var = back.problem(0).unwrap().variable("greet").unwrap();
	assert_eq!(var.value, "Prgm\r:Disp n^2\r:EndPrgm");
	assert_eq!((var.kind, var.params.as_deref()), (VarKind::Program, Some("n")));
	let App::Lua(l) = app(&back, lua) else { panic!() };
	assert_eq!(l.source, "print(1)");
	// Edits addressed to the wrong kind of pane are refused.
	let wrong = doc.apply(Edit::Lua {
		pane: notes,
		edit: nspire_doc::apps::LuaEdit::SetSource("x".into()),
	});
	assert!(matches!(wrong, Err(Error::InvalidEdit(_))));
}

#[test]
fn an_amended_step_keeps_redo() {
	let mut doc = Document::new(NewApp::Notes);
	let set = |name: &str, value: &str| Edit::SetVariable {
		problem: 0,
		variable: Variable::new(name, VarKind::Number, value),
	};
	let show = |result: u64| {
		let r = nspire_math::MathNode::int(result);
		let math = MathBox::from_text("b:=a").with_result(&r, &r, false);
		let paragraph = Paragraph::new(vec![Inline::Math(math)]);
		let edit = NotesEdit::SetParagraph { index: 0, paragraph };
		Edit::Notes { pane: P0, edit }
	};
	assert!(doc.amend(&[set("a", "1")]).is_none(), "there is no step yet");
	doc.apply(set("b", "1")).unwrap();
	doc.apply(show(1)).unwrap();
	doc.apply(set("a", "2")).unwrap();
	let changed = doc.save().unwrap();
	doc.apply(set("c", "7")).unwrap();
	let later = doc.save().unwrap();
	doc.undo().unwrap();
	// A new variable would move the nodes that Redo addresses.
	assert!(doc.amend(&[set("b", "2"), set("d", "4")]).is_none() && doc.can_redo());
	assert_eq!(doc.save().unwrap(), changed);
	assert!(doc.amend(&[set("b", "2"), show(2)]).is_some());
	let amended = doc.save().unwrap();
	assert!(amended != changed && doc.can_redo());
	doc.redo().unwrap();
	assert_eq!(doc.problem(0).unwrap().variable("c").unwrap().value, "7");
	assert_eq!(doc.problem(0).unwrap().variable("b").unwrap().value, "2");
	assert_ne!(doc.save().unwrap(), later);
	doc.undo().unwrap();
	assert_eq!(doc.save().unwrap(), amended);
	// The change and what it brought go together.
	doc.undo().unwrap();
	assert!(doc.problem(0).unwrap().variable("a").is_none());
	assert_eq!(doc.problem(0).unwrap().variable("b").unwrap().value, "1");
	doc.redo().unwrap();
	assert_eq!(doc.save().unwrap(), amended);
}

#[test]
fn joined_steps_undo_and_redo_together() {
	let mut doc = Document::new(NewApp::Notes);
	let set = |value: &str| Edit::SetVariable {
		problem: 0,
		variable: Variable::new("a", VarKind::Number, value),
	};
	let value = |d: &Document| d.problem(0).unwrap().variables().first().map(|v| v.value.clone());
	doc.apply(set("1")).unwrap();
	assert!(!doc.join_steps() && doc.can_undo(), "one step has nothing to join");
	doc.apply(set("2")).unwrap();
	doc.apply(set("3")).unwrap();
	assert!(doc.join_steps());
	doc.undo().unwrap();
	assert_eq!(value(&doc).as_deref(), Some("1"));
	doc.redo().unwrap();
	assert_eq!(value(&doc).as_deref(), Some("3"));
	doc.undo().unwrap();
	doc.undo().unwrap();
	assert_eq!((value(&doc), doc.can_undo()), (None, false));
}

#[test]
fn undo_redo_and_changes() {
	let mut doc = Document::new(NewApp::Calculator);
	let original = doc.save().unwrap();
	let changes = doc
		.apply(Edit::Calculator {
			pane: P0,
			edit: CalculatorEdit::Push(HistoryEntry::new("1+1", "2")),
		})
		.unwrap();
	assert_eq!(changes, [Change::Pane(P0)]);
	let after = doc.save().unwrap();
	assert_eq!(doc.undo_label(), Some("Calculate"));
	assert_eq!(doc.undo().unwrap(), [Change::Pane(P0)]);
	assert_eq!(doc.save().unwrap(), original);
	assert!(doc.undo().is_none());
	assert_eq!(doc.redo().unwrap(), [Change::Pane(P0)]);
	assert_eq!(doc.save().unwrap(), after);
	assert!(doc.redo().is_none());

	let c = doc
		.apply(Edit::AddPage {
			at: PageId { problem: 0, page: 1 },
			app: Some(NewApp::Notes),
		})
		.unwrap();
	assert!(c.contains(&Change::Pages(0)) && c.contains(&Change::Page(PageId { problem: 0, page: 1 })));
	let c = doc
		.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new("a", VarKind::Number, "5"),
		})
		.unwrap();
	assert_eq!(
		c,
		[Change::Variables {
			problem: 0,
			names: vec!["a".into()]
		}]
	);
	assert_eq!(
		doc.apply(Edit::SetSetting {
			name: "angf".into(),
			value: "2".into()
		})
		.unwrap(),
		[Change::Settings]
	);
	assert_eq!(doc.display_settings().angle, nspire_math::format::AngleMode::Degree);
	let c = doc.apply(Edit::AddProblem { at: 1, app: None }).unwrap();
	assert!(c.contains(&Change::Problems) && c.contains(&Change::Settings));
	// A new edit clears the redo history.
	doc.undo().unwrap();
	assert!(doc.can_redo());
	doc.apply(Edit::RenameProblem {
		problem: 0,
		name: "P".into(),
	})
	.unwrap();
	assert!(!doc.can_redo());
	while doc.undo().is_some() {}
	assert_eq!(doc.save().unwrap(), original);
}

#[test]
fn math_box_attributes_undo_in_one_step() {
	let mut doc = sample_document();
	let notes = panes_of(&doc, &AppKind::Notes)[0];
	let para = |m: MathBox| NotesEdit::SetParagraph {
		index: 0,
		paragraph: Paragraph::new(vec![Inline::Math(m)]),
	};
	doc.apply(Edit::Notes {
		pane: notes,
		edit: para(MathBox::from_text("1+1")),
	})
	.unwrap();
	let first_box = |doc: &Document| match app(doc, notes) {
		App::Notes(n) => match &n.paragraphs[0].items[0] {
			Inline::Math(m) => m.clone(),
			other => panic!("{other:?}"),
		},
		other => panic!("{other:?}"),
	};
	let m = first_box(&doc);
	doc.begin("Math Box Attributes");
	doc.apply(Edit::Notes {
		pane: notes,
		edit: para(m.with_setting("iomode", "3").with_setting("symbol", "2")),
	})
	.unwrap();
	doc.commit();
	let m = first_box(&reopen(&doc));
	assert_eq!((m.setting("iomode"), m.setting("symbol")), (Some("3"), Some("2")));
	doc.undo().unwrap();
	let m = first_box(&doc);
	assert_eq!((m.setting("iomode"), m.setting("symbol")), (Some("1"), Some("1")));
}

#[test]
fn transactions_group_and_roll_back() {
	let mut doc = Document::new(NewApp::Calculator);
	let original = doc.save().unwrap();
	doc.begin("Paste");
	for i in 0..3 {
		doc.apply(Edit::Calculator {
			pane: P0,
			edit: CalculatorEdit::Push(HistoryEntry::new(&i.to_string(), &i.to_string())),
		})
		.unwrap();
	}
	doc.commit();
	assert_eq!(doc.undo_label(), Some("Paste"));
	doc.undo().unwrap();
	assert_eq!(doc.save().unwrap(), original);
	doc.begin("Abandoned");
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: None,
	})
	.unwrap();
	let c = doc.rollback();
	assert!(c.contains(&Change::Pages(0)));
	assert_eq!(doc.save().unwrap(), original);
	// A failing edit leaves nothing behind, even in the middle of a multi-step edit.
	let before = doc.save().unwrap();
	let bad = doc.apply(Edit::AddProblem {
		at: 1,
		app: Some(NewApp::PythonEditor {
			name: "bad name".into(),
			source: String::new(),
		}),
	});
	assert!(matches!(bad, Err(Error::InvalidEdit(_))));
	assert_eq!(doc.save().unwrap(), before);
	assert_eq!(doc.problem_count(), 1);
}

#[test]
fn limits_and_refusals() {
	let mut doc = Document::new(NewApp::Notes);
	assert!(doc.apply(Edit::DeleteProblem { problem: 0 }).is_err());
	assert!(
		doc.apply(Edit::DeletePage {
			page: PageId { problem: 0, page: 0 }
		})
		.is_err()
	);
	for i in 1..4 {
		doc.apply(Edit::InsertApp {
			pane: PaneId { pane: i, ..P0 },
			app: NewApp::Calculator,
		})
		.unwrap();
	}
	assert!(
		doc.apply(Edit::InsertApp {
			pane: PaneId { pane: 4, ..P0 },
			app: NewApp::Calculator
		})
		.is_err()
	);
	for _ in 1..30 {
		doc.apply(Edit::AddProblem { at: 0, app: None }).unwrap();
	}
	assert!(doc.apply(Edit::AddProblem { at: 0, app: None }).is_err());
	assert_eq!(doc.document_xml().child("nps").unwrap().text(), "30");
	assert!(doc.apply(Edit::AddProblem { at: 99, app: None }).is_err());
	assert!(doc.problem(30).is_err());
	assert!(
		doc.pane(PaneId {
			problem: 29,
			page: 0,
			pane: 9
		})
		.is_err()
	);
	let big = Edit::SetFile {
		name: "big.bin".into(),
		data: Some(vec![0; (32 << 20) + 1]),
	};
	assert!(doc.apply(big).is_err(), "an attachment the reader would refuse");
	for bad in ["Problem2.xml", "Document.xml", "a/b", "..", ""] {
		assert!(
			doc.apply(Edit::SetFile {
				name: bad.into(),
				data: Some(vec![1])
			})
			.is_err()
		);
	}
	let python = NewApp::PythonEditor {
		name: "dup".into(),
		source: String::new(),
	};
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(python.clone()),
	})
	.unwrap();
	assert!(
		doc.apply(Edit::AddPage {
			at: PageId { problem: 0, page: 1 },
			app: Some(python)
		})
		.is_err()
	);
}

#[test]
fn locked_variables() {
	let mut doc = Document::new(NewApp::Calculator);
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("a", VarKind::Number, "5"),
	})
	.unwrap();
	assert!(doc.can_undo());
	doc.apply(Edit::LockVariable {
		problem: 0,
		name: "A".into(),
		locked: true,
	})
	.unwrap();
	assert!(!doc.can_undo(), "locking clears the history");
	assert!(doc.problem(0).unwrap().variable("a").unwrap().is_locked());
	let store = Edit::SetVariable {
		problem: 0,
		variable: Variable::new("a", VarKind::Number, "6"),
	};
	assert!(doc.apply(store.clone()).is_err());
	assert!(
		doc.apply(Edit::DeleteVariable {
			problem: 0,
			name: "a".into()
		})
		.is_err()
	);
	doc.apply(Edit::LockVariable {
		problem: 0,
		name: "a".into(),
		locked: false,
	})
	.unwrap();
	doc.apply(store).unwrap();
	assert_eq!(reopen(&doc).problem(0).unwrap().variable("a").unwrap().value, "6");
	// The same in a transaction; one that is given up keeps the history.
	let lock = Edit::LockVariable {
		problem: 0,
		name: "a".into(),
		locked: true,
	};
	doc.begin("Calculate");
	doc.apply(lock.clone()).unwrap();
	doc.rollback();
	assert!(doc.can_undo());
	assert!(doc.amend(std::slice::from_ref(&lock)).is_none() && doc.can_undo());
	doc.begin("Calculate");
	doc.apply(lock).unwrap();
	doc.commit();
	assert!(!doc.can_undo());
	assert!(doc.problem(0).unwrap().variable("a").unwrap().is_locked());
}

#[test]
fn deleting_pages_drops_their_attachments() {
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(NewApp::PythonEditor {
			name: "gone".into(),
			source: "1\n".into(),
		}),
	})
	.unwrap();
	doc.apply(Edit::SetFile {
		name: "gone.pyt".into(),
		data: Some(b"2\n".to_vec()),
	})
	.unwrap();
	doc.apply(Edit::DeletePage {
		page: PageId { problem: 0, page: 1 },
	})
	.unwrap();
	assert!(doc.files().is_empty());
	doc.undo().unwrap();
	assert_eq!(doc.files().len(), 2);
	// Attachments the deleted page did not name stay.
	doc.apply(Edit::SetFile {
		name: "other.pyt".into(),
		data: Some(b"3\n".to_vec()),
	})
	.unwrap();
	doc.apply(Edit::DeletePage {
		page: PageId { problem: 0, page: 0 },
	})
	.unwrap();
	assert_eq!(doc.files().len(), 3);
}

#[test]
fn images_attach_and_show_in_notes() {
	let mut doc = Document::new(NewApp::Notes);
	let image = Image {
		width: 2,
		height: 2,
		rgba: vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255],
	};
	let predicted = doc.next_image_name(&image).unwrap();
	let changes = doc.apply(Edit::AddImage { image: image.clone() }).unwrap();
	let [Change::File(name)] = changes.as_slice() else {
		panic!("{changes:?}")
	};
	assert_eq!(name, &predicted);
	assert_ne!(
		doc.next_image_name(&image).unwrap(),
		predicted,
		"a second copy gets its own name"
	);
	assert_eq!(name.len(), 36);
	assert!(name.ends_with(".BMP") && name[..32].bytes().all(|b| b.is_ascii_hexdigit()));
	doc.apply(Edit::Notes {
		pane: P0,
		edit: NotesEdit::InsertParagraph {
			index: 1,
			paragraph: Paragraph::new(vec![Inline::Image(ImageRef::new(name, 2, 2))]),
		},
	})
	.unwrap();
	let back = reopen(&doc);
	assert_eq!(Image::from_bmp(&back.file(name).unwrap().data).unwrap(), image);
	let App::Notes(n) = app(&back, P0) else { panic!() };
	assert!(matches!(&n.paragraphs[1].items[0], Inline::Image(i) if &i.name == name && i.width == 2));
	// The image goes with the page that showed it, unless another page still does.
	let preview = nspire_tns::Document::read(&back.save().unwrap()).unwrap();
	assert!(preview.attachment(name).is_some());
}

#[test]
fn deleting_an_image_from_notes_drops_its_attachment() {
	let image = Image {
		width: 2,
		height: 1,
		rgba: vec![1, 2, 3, 255, 4, 5, 6, 255],
	};
	let mut doc = Document::new(NewApp::Notes);
	let Change::File(name) = doc.apply(Edit::AddImage { image }).unwrap().remove(0) else {
		panic!()
	};
	let notes = |edit| Edit::Notes { pane: P0, edit };
	let picture = || Inline::Image(ImageRef::new(&name, 2, 1));
	let text = |t: &str| Paragraph::text(t);
	doc.apply(notes(NotesEdit::SetParagraph {
		index: 0,
		paragraph: Paragraph::new(vec![text("A").items.remove(0), picture()]),
	}))
	.unwrap();
	let shown = doc.save().unwrap();
	let bmp = doc.file(&name).unwrap().data.clone();
	// Splitting the paragraph takes the image out of the text for a moment: it must stay.
	doc.begin("Split");
	doc.apply(notes(NotesEdit::SetParagraph {
		index: 0,
		paragraph: text("A"),
	}))
	.unwrap();
	assert!(doc.file(&name).is_some());
	doc.apply(notes(NotesEdit::InsertParagraph {
		index: 1,
		paragraph: Paragraph::new(vec![picture()]),
	}))
	.unwrap();
	doc.commit();
	assert!(doc.file(&name).is_some(), "still shown after the split");
	// Deleting it drops the attachment with the same undo step; undo and redo give back the exact bytes.
	doc.apply(notes(NotesEdit::RemoveParagraph(1))).unwrap();
	assert!(doc.file(&name).is_none());
	let hidden = doc.save().unwrap();
	assert!(doc.undo().is_some());
	assert!(doc.file(&name).is_some());
	assert_eq!(doc.file(&name).unwrap().data, bmp);
	doc.redo().unwrap();
	assert_eq!(doc.save().unwrap(), hidden);
	doc.undo().unwrap();
	doc.undo().unwrap();
	assert_eq!(doc.save().unwrap(), shown);
	// Another page or a later edit of the same step that shows it again keeps it.
	doc.begin("Replace");
	doc.apply(notes(NotesEdit::SetText("gone".into()))).unwrap();
	doc.apply(notes(NotesEdit::InsertParagraph {
		index: 0,
		paragraph: Paragraph::new(vec![picture()]),
	}))
	.unwrap();
	doc.commit();
	assert!(doc.file(&name).is_some());
}

#[test]
fn deleting_a_page_keeps_attachments_that_only_contain_its_name() {
	let python = |name: &str| NewApp::PythonEditor {
		name: name.into(),
		source: format!("# {name}\n"),
	};
	let mut doc = Document::new(python("data"));
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(python("a")),
	})
	.unwrap();
	// "data.py" contains "a.py": only a.py goes with its page.
	doc.apply(Edit::DeletePage {
		page: PageId { problem: 0, page: 1 },
	})
	.unwrap();
	assert!(doc.file("a.py").is_none());
	assert!(doc.file("data.py").is_some());
	let mut doc = Document::new(python("a"));
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(python("data")),
	})
	.unwrap();
	doc.apply(Edit::DeletePage {
		page: PageId { problem: 0, page: 0 },
	})
	.unwrap();
	assert!(doc.file("a.py").is_none(), "data.py does not name a.py");
	assert!(doc.file("data.py").is_some());
}

#[test]
fn an_editor_opens_a_program_the_document_holds() {
	let mut doc = Document::new(NewApp::Notes);
	let at = |page| PageId { problem: 0, page };
	let open = |page| Edit::AddPage {
		at: at(page),
		app: Some(NewApp::PythonFile { name: "kept".into() }),
	};
	assert!(doc.apply(open(1)).is_err(), "no such program");
	doc.apply(Edit::SetFile {
		name: "kept.py".into(),
		data: Some(b"print(1)\n".to_vec()),
	})
	.unwrap();
	doc.apply(open(1)).unwrap();
	let back = reopen(&doc);
	let App::PythonEditor(e) = back
		.problem(0)
		.unwrap()
		.page(1)
		.unwrap()
		.pane(0)
		.unwrap()
		.app()
		.unwrap()
	else {
		panic!("not an editor");
	};
	assert_eq!((e.name.as_str(), e.source.as_deref()), ("kept.py", Some("print(1)\n")));
}

#[test]
fn grouping_with_an_empty_page_keeps_the_layout() {
	let page = |page| PageId { problem: 0, page };
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::InsertApp {
		pane: PaneId {
			problem: 0,
			page: 0,
			pane: 1,
		},
		app: NewApp::Lists,
	})
	.unwrap();
	// TI drops an application that the page's layout does not show.
	assert_eq!(doc.problem(0).unwrap().page(0).unwrap().layout(), Layout::LEFT_RIGHT);
	doc.apply(Edit::SetLayout {
		page: page(0),
		layout: Layout::TOP_BOTTOM,
	})
	.unwrap();
	doc.apply(Edit::AddPage { at: page(1), app: None }).unwrap();
	doc.apply(Edit::GroupPages { page: page(0) }).unwrap();
	let grouped = doc.problem(0).unwrap().page(0).unwrap();
	assert_eq!(grouped.layout(), Layout::TOP_BOTTOM);
	assert_eq!(grouped.pane_count(), 2);
}

#[test]
fn group_joins_up_to_four_applications() {
	use AppKind::{Calculator, Graphs, Lists, Notes};
	let page = |page| PageId { problem: 0, page };
	let mut doc = Document::new(NewApp::Calculator);
	for (at, app) in [NewApp::Notes, NewApp::Lists, NewApp::Graphs, NewApp::Notes]
		.into_iter()
		.enumerate()
	{
		doc.apply(Edit::AddPage {
			at: page(at + 1),
			app: Some(app),
		})
		.unwrap();
	}
	let original = doc.save().unwrap();
	let order = [Calculator, Notes, Lists, Graphs];
	for (n, layout) in [Layout::LEFT_RIGHT, Layout::TALL_LEFT, Layout::FOUR]
		.into_iter()
		.enumerate()
	{
		doc.apply(Edit::GroupPages { page: page(0) }).unwrap();
		let first = doc.problem(0).unwrap().page(0).unwrap();
		assert_eq!(first.layout(), layout);
		assert_eq!(first.panes().map(|w| w.kind()).collect::<Vec<_>>(), order[..n + 2]);
	}
	assert!(
		doc.apply(Edit::GroupPages { page: page(0) }).is_err(),
		"five applications"
	);
	doc.apply(Edit::UngroupPage { page: page(0) }).unwrap();
	assert_eq!(doc.problem(0).unwrap().page_count(), 5);
	for _ in 0..4 {
		doc.undo().unwrap();
	}
	assert_eq!(doc.save().unwrap(), original);
}

#[test]
fn a_dataquest_page_brings_an_empty_run() {
	let page = |page| PageId { problem: 0, page };
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("meter.x", VarKind::Number, "7."),
	})
	.unwrap();
	let original = doc.save().unwrap();
	for at in 1..3 {
		doc.apply(Edit::AddPage {
			at: page(at),
			app: Some(NewApp::DataQuest),
		})
		.unwrap();
	}
	let back = reopen(&doc);
	let problem = back.problem(0).unwrap();
	let world = nspire_doc::apps::data_world(problem.element());
	assert_eq!(world.runs.len(), 1, "both pages show the same data");
	let columns: Vec<_> = world.runs[0].columns.iter().map(|c| (c.name.as_str(), c.id)).collect();
	assert_eq!((columns[0].0, columns[1].0, columns.len()), ("x", "y", 2));
	for at in 1..3 {
		let app = problem.page(at).unwrap().panes().next().unwrap().app().unwrap();
		let App::Vernier(v) = app else { panic!("{app:?}") };
		assert_eq!(
			(v.base, v.graphs[0].traces.first().copied()),
			(columns[0].1, columns[1].1)
		);
	}
	let xml = problem.element().to_xml();
	let mut stamps: Vec<&str> = xml.split("<vst:stamp>").skip(1).collect();
	let all = stamps.len();
	stamps.sort_unstable();
	stamps.dedup_by_key(|s| s.split('<').next().unwrap());
	assert_eq!(stamps.len(), all, "every object has a stamp of its own");
	let vars = problem.variables();
	let value = |n: &str| vars.iter().find(|v| v.name == n).map(|v| v.value.as_str());
	assert_eq!((value("meter.x"), value("run1.y")), (Some("7."), Some("{}")));
	while doc.save().unwrap() != original {
		doc.undo().unwrap();
	}
}

#[test]
fn a_copied_dataquest_page_brings_its_runs() {
	use nspire_doc::apps::{ColumnSpec, DataWorld, Run, VernierEdit, data_world};
	let page = |problem: usize, page: usize| PageId { problem, page };
	let pane = |at: PageId, pane: usize| PaneId {
		problem: at.problem,
		page: at.page,
		pane,
	};
	let world = |d: &Document, p: usize| -> DataWorld { data_world(d.problem(p).unwrap().element()) };
	let type_run = |d: &mut Document, problem: usize, xs: &[f64], ys: &[f64]| {
		let ids: Vec<u32> = world(d, problem).runs[0].columns.iter().filter_map(|c| c.id).collect();
		for (column, values) in ids.into_iter().zip([xs, ys]) {
			let values = values.iter().copied().map(Some).collect();
			let edit = VernierEdit::SetCells { column, row: 0, values };
			let pane = pane(page(problem, 0), 0);
			d.apply(Edit::Vernier { pane, edit }).unwrap();
		}
	};
	// What a run holds, whatever its stamps are.
	let shown = |r: &Run| {
		let columns = r.columns.iter().map(|c| (c.name.clone(), c.values.clone()));
		(r.name.clone(), columns.collect::<Vec<_>>())
	};
	let value = |d: &Document, p: usize, n: &str| {
		let vars = d.problem(p).unwrap().variables();
		vars.into_iter().find(|v| v.name == n).map(|v| v.value)
	};
	// The run and the column that graph 1 of a page shows.
	let traced = |d: &Document, at: PageId| {
		let App::Vernier(v) = d.pane(pane(at, 0)).unwrap().app().unwrap() else {
			panic!("no DataQuest page")
		};
		let world = world(d, at.problem);
		let name = |id: u32| world.column(id).map(|(r, c)| (r.name.clone(), c.name.clone()));
		(name(v.base.unwrap()).unwrap(), name(v.graphs[0].traces[0]).unwrap())
	};
	let on = |run: &str| ((run.to_owned(), "x".to_owned()), (run.to_owned(), "y".to_owned()));

	let mut doc = Document::new(NewApp::DataQuest);
	for (at, app) in [(1, NewApp::Notes), (2, NewApp::DataQuest)] {
		doc.apply(Edit::AddProblem { at, app: Some(app) }).unwrap();
	}
	type_run(&mut doc, 0, &[1.0, 2.0, 3.0], &[1.0 / 3.0, 5.0, 6.0]);
	let spec = ColumnSpec {
		name: "T".into(),
		..ColumnSpec::default()
	};
	let values = vec![Some(7.0)];
	let edit = VernierEdit::AddColumn { spec, values };
	doc.apply(Edit::Vernier { pane: P0, edit }).unwrap();
	type_run(&mut doc, 2, &[9.0], &[8.0]);
	// TI's lists hold more digits than the cells.
	let variable = Variable::new("run1.y", VarKind::List, "{0.3333333333333,5.,6.}");
	doc.apply(Edit::SetVariable { problem: 0, variable }).unwrap();
	let source = shown(&world(&doc, 0).runs[0]);
	let start = doc.save().unwrap();

	// Into a problem without data, there again, into its own problem and into one with another run1.
	let clip = doc.copy_page(page(0, 0)).unwrap();
	for at in [page(1, 1), page(1, 2), page(0, 1), page(2, 1)] {
		doc.apply(Edit::PastePage { at, page: clip.clone() }).unwrap();
	}
	let doc_after = reopen(&doc);
	for (problem, pages) in [(0, 0..2), (1, 1..3)] {
		let runs = world(&doc_after, problem).runs;
		assert_eq!(runs.len(), 1, "problem {problem}");
		assert_eq!(shown(&runs[0]), source, "problem {problem}");
		for at in pages {
			assert_eq!(traced(&doc_after, page(problem, at)), on("run1"));
		}
	}
	assert_eq!(value(&doc_after, 1, "run1.y"), value(&doc, 0, "run1.y"));
	let runs = world(&doc_after, 2).runs;
	let own = |name: &str, v: &[f64]| (name.to_owned(), v.iter().copied().map(Some).collect::<Vec<_>>());
	let columns = vec![own("x", &[9.0]), own("y", &[8.0]), own("T", &[])];
	assert_eq!(shown(&runs[0]), ("run1".into(), columns));
	assert_eq!(shown(&runs[1]), ("run2".into(), source.1.clone()));
	assert_eq!(
		(
			runs.len(),
			traced(&doc_after, page(2, 0)),
			traced(&doc_after, page(2, 1))
		),
		(2, on("run1"), on("run2"))
	);
	let list = value(&doc_after, 2, "run2.y").unwrap();
	assert!(
		list.starts_with("{0.3333333333333"),
		"the list keeps its digits: {list}"
	);
	assert_eq!(value(&doc_after, 2, "run1.t").as_deref(), Some("{}"));
	let xml = doc_after.problem(2).unwrap().element().to_xml();
	let mut stamps: Vec<&str> = xml
		.split("<vst:stamp>")
		.skip(1)
		.filter_map(|s| s.split('<').next())
		.collect();
	let all = stamps.len();
	stamps.sort_unstable();
	stamps.dedup();
	assert_eq!(stamps.len(), all, "every object has a stamp of its own");

	while doc.save().unwrap() != start {
		doc.undo().unwrap();
	}
	// A page alone in its problem cannot move, so the source gets a second one.
	doc.apply(Edit::PastePage {
		at: page(0, 1),
		page: clip,
	})
	.unwrap();
	let (from, to) = (page(0, 0), page(1, 0));
	doc.apply(Edit::MovePage { page: from, to }).unwrap();
	assert_eq!(traced(&doc, to), on("run1"));
	assert_eq!(shown(&world(&doc, 1).runs[0]), source);
	assert_eq!(shown(&world(&doc, 0).runs[0]), source, "the old problem keeps its data");
	let app = doc.copy_app(pane(to, 0)).unwrap();
	doc.apply(Edit::PasteApp {
		pane: pane(page(2, 0), 1),
		app,
	})
	.unwrap();
	assert_eq!(world(&doc, 2).runs.len(), 2);
}

#[test]
fn dependencies_follow_variables() {
	let mut doc = Document::new(NewApp::Notes);
	for v in [
		Variable::new("a", VarKind::Number, "2"),
		Variable {
			params: Some("x".into()),
			..Variable::new("f", VarKind::Function, "Func\r:Return a*x\r:EndFunc")
		},
		Variable::new("b", VarKind::Number, "f(3)"),
	] {
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: v,
		})
		.unwrap();
	}
	doc.apply(Edit::Notes {
		pane: P0,
		edit: NotesEdit::SetParagraph {
			index: 0,
			paragraph: Paragraph::new(vec![Inline::Math(MathBox::from_text("b+1"))]),
		},
	})
	.unwrap();
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(NewApp::Lists),
	})
	.unwrap();
	let sheet = PaneId { page: 1, ..P0 };
	doc.apply(Edit::Lists {
		pane: sheet,
		edit: ListsEdit::SetColumnFormula {
			column: 1,
			formula: Some("='a*2".into()),
		},
	})
	.unwrap();
	let graph = doc.problem(0).unwrap().dependencies();
	assert_eq!(
		graph.dependents("x"),
		Vec::<&Dependent>::new(),
		"parameters are not dependencies"
	);
	let affected = graph.affected(&["A"]);
	assert_eq!(
		affected,
		[
			Dependent::Variable("f".into()),
			Dependent::Column { pane: sheet, column: 1 },
			Dependent::Variable("b".into()),
			Dependent::MathBox { pane: P0, index: 0 },
		]
	);
	// A box in the answer of a Q&A page counts after those of the question.
	let boxed = |text: &str| NotesEdit::SetParagraph {
		index: 0,
		paragraph: Paragraph::new(vec![Inline::Math(MathBox::from_text(text))]),
	};
	for edit in [
		NotesEdit::Template(nspire_doc::apps::Template::Qa),
		boxed("1+1"),
		NotesEdit::Answer(Box::new(boxed("b*3"))),
	] {
		doc.apply(Edit::Notes { pane: P0, edit }).unwrap();
	}
	let graph = doc.problem(0).unwrap().dependencies();
	assert_eq!(graph.dependents("b"), [&Dependent::MathBox { pane: P0, index: 1 }]);
}

#[test]
fn library_index_lists_public_definitions() {
	let mut doc = Document::new(NewApp::Program {
		name: "hello".into(),
		kind: BlockKind::Prgm,
	});
	for edit in [
		ProgramEdit::SetBody {
			params: "n".into(),
			body: vec!["©Greets n times".into(), "Disp n".into()],
		},
		ProgramEdit::SetAccess(Some(LibraryAccess::Public)),
		ProgramEdit::Store,
	] {
		doc.apply(Edit::Program { pane: P0, edit }).unwrap();
	}
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable {
			flags: 0x3_0000,
			..Variable::new("secret", VarKind::Number, "1")
		},
	})
	.unwrap();
	let dir = std::env::temp_dir().join(format!("nspire-doc-lib-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("mylib.tns"), doc.save().unwrap()).unwrap();
	std::fs::write(dir.join("broken.tns"), b"not a document").unwrap();
	let index = LibraryIndex::scan(&dir);
	std::fs::remove_dir_all(&dir).unwrap();
	assert_eq!(index.errors.len(), 1);
	let hello = index.find("MYLIB\\Hello").unwrap();
	assert_eq!(hello.qualified_name(), "mylib\\hello");
	assert_eq!(hello.help.as_deref(), Some("Greets n times"));
	assert_eq!(hello.variable.flags, FLAG_LIB_PUBLIC);
	assert_eq!(index.public().count(), 1);
	assert_eq!(index.objects.len(), 2);
}

#[test]
fn one_page_reads_as_in_the_whole_file() {
	let mut doc = Document::new(NewApp::Notes);
	let at = |page| PageId { problem: 0, page };
	doc.apply(Edit::AddPage {
		at: at(1),
		app: Some(NewApp::PythonEditor {
			name: "avg".into(),
			source: "print(1)".into(),
		}),
	})
	.unwrap();
	doc.apply(Edit::AddPage {
		at: at(2),
		app: Some(NewApp::Calculator),
	})
	.unwrap();
	doc.apply(Edit::AddProblem {
		at: 1,
		app: Some(NewApp::Lists),
	})
	.unwrap();
	let whole = nspire_tns::Document::read(&doc.save().unwrap()).unwrap();
	for (problem, p) in whole.problems.iter().enumerate() {
		for (page, want) in p.pages.iter().enumerate() {
			let one = doc.saved_page(PageId { problem, page }).unwrap();
			assert_eq!(format!("{one:?}"), format!("{want:?}"));
		}
	}
	assert!(doc.saved_page(at(3)).is_err());
}

#[test]
fn layouts_and_moves() {
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::SetLayout {
		page: PageId { problem: 0, page: 0 },
		layout: Layout::TOP_BOTTOM,
	})
	.unwrap();
	doc.apply(Edit::InsertApp {
		pane: PaneId { pane: 0, ..P0 },
		app: NewApp::Calculator,
	})
	.unwrap();
	doc.apply(Edit::AddProblem {
		at: 1,
		app: Some(NewApp::Lists),
	})
	.unwrap();
	doc.apply(Edit::AddPage {
		at: PageId { problem: 1, page: 1 },
		app: Some(NewApp::PythonShell),
	})
	.unwrap();
	doc.apply(Edit::MovePage {
		page: PageId { problem: 1, page: 0 },
		to: PageId { problem: 0, page: 0 },
	})
	.unwrap();
	doc.apply(Edit::MoveProblem { from: 1, to: 0 }).unwrap();
	let back = reopen(&doc);
	let kinds = |p: usize| -> Vec<Option<AppKind>> { back.problem(p).unwrap().pages().map(|g| g.kind()).collect() };
	assert_eq!(kinds(0), [Some(AppKind::PythonShell)]);
	assert_eq!(kinds(1), [Some(AppKind::Lists), Some(AppKind::Calculator)]);
	let split = back.problem(1).unwrap().page(1).unwrap();
	assert_eq!(split.layout(), Layout::TOP_BOTTOM);
	assert_eq!(
		split.panes().map(|p| p.kind()).collect::<Vec<_>>(),
		[AppKind::Calculator, AppKind::Notes]
	);
}

#[test]
fn copied_pages_bring_only_their_own_attachments() {
	let page = |page| PageId { problem: 0, page };
	let python = |name: &str| NewApp::PythonEditor {
		name: name.into(),
		source: format!("# {name}\n"),
	};
	let mut doc = Document::new(python("a"));
	doc.apply(Edit::AddPage {
		at: page(1),
		app: Some(python("data")),
	})
	.unwrap();
	// "data.py" contains "a.py", which is another page's program.
	let clip = doc.copy_page(page(1)).unwrap();
	let mut other = Document::new(python("a"));
	other
		.apply(Edit::PastePage {
			at: page(1),
			page: clip.clone(),
		})
		.unwrap();
	assert_eq!(reopen(&other).file("a.py").unwrap().data, b"# a\n");
	// Cut and Paste in one document.
	doc.apply(Edit::DeletePage { page: page(1) }).unwrap();
	assert!(doc.file("data.py").is_none());
	doc.apply(Edit::PastePage {
		at: page(1),
		page: clip,
	})
	.unwrap();
	assert_eq!(reopen(&doc).file("data.py").unwrap().data, b"# data\n");
}

#[test]
fn a_copied_python_page_gets_a_program_of_its_own() {
	let page = |page| PageId { problem: 0, page };
	let mut doc = Document::new(NewApp::PythonEditor {
		name: "aa".into(),
		source: "x=1\n".into(),
	});
	let clip = doc.copy_page(page(0)).unwrap();
	for at in [1, 2] {
		doc.apply(Edit::PastePage {
			at: page(at),
			page: clip.clone(),
		})
		.unwrap();
	}
	let editor = |doc: &Document, at: usize| match doc
		.pane(PaneId {
			problem: 0,
			page: at,
			pane: 0,
		})
		.unwrap()
		.app()
	{
		Ok(App::PythonEditor(e)) => (e.name, e.source),
		other => panic!("{other:?}"),
	};
	let names = |doc: &Document| [0, 1, 2].map(|at| editor(doc, at).0);
	assert_eq!(names(&doc), ["aa.py", "aa1.py", "aa2.py"]);
	// The copy is not the original: an edit changes one of them.
	let pane = PaneId {
		problem: 0,
		page: 1,
		pane: 0,
	};
	doc.apply(Edit::Python {
		pane,
		edit: PythonEdit::SetSource("x=2\n".into()),
	})
	.unwrap();
	let back = reopen(&doc);
	assert_eq!(names(&back), ["aa.py", "aa1.py", "aa2.py"]);
	assert_eq!(
		[0, 1, 2].map(|at| editor(&back, at).1.unwrap()),
		["x=1\n", "x=2\n", "x=1\n"]
	);
	// One step back takes a copy and its file.
	doc.undo().unwrap();
	doc.undo().unwrap();
	assert!(doc.file("aa2.py").is_none() && doc.file("aa1.py").is_some());
	// The copies of two programs keep apart from each other too, each with its own source.
	doc.apply(Edit::Python {
		pane,
		edit: PythonEdit::SetSource("x=2\n".into()),
	})
	.unwrap();
	let mut one = Document::new(NewApp::PythonEditor {
		name: "aa".into(),
		source: "y=1\n".into(),
	});
	one.apply(Edit::PasteProblem {
		at: 1,
		problem: doc.copy_problem(0).unwrap(),
	})
	.unwrap();
	let copies: Vec<_> = [0, 1]
		.map(|page| {
			match one
				.pane(PaneId {
					problem: 1,
					page,
					pane: 0,
				})
				.unwrap()
				.app()
			{
				Ok(App::PythonEditor(e)) => (e.name, e.source.unwrap()),
				other => panic!("{other:?}"),
			}
		})
		.into();
	assert_eq!(
		copies,
		[("aa2.py".into(), "x=1\n".into()), ("aa1.py".into(), "x=2\n".into())]
	);
	// A page that only names the program in its text brings none.
	let mut notes = Document::new(NewApp::Notes);
	notes
		.apply(Edit::Notes {
			pane: PaneId {
				problem: 0,
				page: 0,
				pane: 0,
			},
			edit: NotesEdit::SetText("see aa.py".into()),
		})
		.unwrap();
	let text = notes.copy_page(page(0)).unwrap();
	doc.apply(Edit::PastePage {
		at: page(1),
		page: text,
	})
	.unwrap();
	assert_eq!(doc.file("aa.py").unwrap().data, b"x=1\n");
}

/// F Pdf and F Cdf with Draw as version 1.0.1 saved them (places 49 and 50 of TI's menu): TI's software ends on such a
/// document, so it is corrected at open and stays so when saved. Another command with place 49 keeps it.
#[test]
fn f_distributions_of_1_0_1_get_the_place_that_ti_knows() {
	let xml = |doc: &Document| {
		let pkg = nspire_tns::Package::read(&doc.save().unwrap()).unwrap();
		let problem = pkg.entries.iter().find(|e| e.name == "Problem1.xml").unwrap();
		String::from_utf8(problem.decode().unwrap()).unwrap()
	};
	let mut doc = Document::new(NewApp::Lists);
	let cells = [("\u{F021}Pdf", 49), ("\u{F021}Cdf", 50), ("normCdf", 49)];
	for (row, (function, stat_index)) in (1..).zip(cells) {
		let cell = Cell {
			row,
			formula: format!("={function}(1,5,7)"),
			data: "0.5".into(),
		};
		let link = StatLink {
			function: function.into(),
			symbols: vec!["zzz_p1".into()],
			values: vec!["5".into()],
			stat_index,
			stats: false,
		};
		let edit = ListsEdit::Batch(vec![
			ListsEdit::SetCell { column: 0, cell },
			ListsEdit::SetLink {
				column: 0,
				row,
				link: Some(link),
			},
		]);
		doc.apply(Edit::Lists { pane: P0, edit }).unwrap();
	}
	let old = xml(&doc);
	let [pdf, cdf] = [49, 50].map(|n| format!("<tb:statIndex>{n}</tb:statIndex>"));
	assert_eq!((old.matches(&pdf).count(), old.matches(&cdf).count()), (2, 1));
	let want = old
		.replacen(&pdf, "<tb:statIndex>44</tb:statIndex>", 1)
		.replace(&cdf, "<tb:statIndex>45</tb:statIndex>");
	assert_eq!(xml(&reopen(&Document::open(&doc.save().unwrap()).unwrap())), want);
}

#[test]
fn a_scripts_images_go_where_its_page_goes() {
	let script = || Document::new(NewApp::Lua { source: "x = 1".into() });
	let mut doc = script();
	let image = Image {
		width: 2,
		height: 1,
		rgba: vec![255; 8],
	};
	let file = doc.next_image_name(&image).unwrap();
	let images = |list: &[(&str, &str)]| Edit::Lua {
		pane: P0,
		edit: LuaEdit::SetImages(list.iter().map(|(n, f)| ((*n).into(), (*f).into())).collect()),
	};
	assert!(doc.apply(images(&[("cat", &file)])).is_err(), "no such attachment");
	doc.begin("Insert Image");
	doc.apply(Edit::AddImage { image }).unwrap();
	doc.apply(images(&[("cat", &file), ("dog", &file)])).unwrap();
	doc.commit();
	let App::Lua(s) = app(&reopen(&doc), P0) else {
		panic!("no script")
	};
	let named = |n: &str| (n.to_owned(), file.clone());
	assert_eq!(s.resources, [named("cat"), named("dog")]);

	// The attachment goes along to another document.
	let page = PageId { problem: 0, page: 0 };
	let clip = doc.copy_page(page).unwrap();
	let mut other = script();
	other.apply(Edit::PastePage { at: page, page: clip }).unwrap();
	assert!(reopen(&other).file(&file).is_some());

	// It stays while one name is left, and Undo brings it back.
	doc.apply(images(&[("dog", &file)])).unwrap();
	assert!(doc.file(&file).is_some());
	doc.apply(images(&[])).unwrap();
	assert!(doc.file(&file).is_none());
	doc.undo();
	assert!(doc.file(&file).is_some());
}

#[test]
fn copied_problems_paste_with_pages_variables_and_attachments() {
	let page = |page| PageId { problem: 0, page };
	let mut doc = Document::new(NewApp::Lists);
	doc.apply(Edit::AddPage {
		at: page(1),
		app: Some(NewApp::PythonEditor {
			name: "prog".into(),
			source: "1\n".into(),
		}),
	})
	.unwrap();
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("a", VarKind::Number, "5"),
	})
	.unwrap();
	doc.apply(Edit::RenameProblem {
		problem: 0,
		name: "first".into(),
	})
	.unwrap();
	let clip = doc.copy_problem(0).unwrap();
	assert!(doc.copy_problem(1).is_err());
	// Into another document: pages, variables, name and program come along; one undo step takes it all back.
	// Its own problem keeps its variable of the same name: each problem has its own.
	let mut other = Document::new(NewApp::Notes);
	other
		.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new("a", VarKind::Number, "7"),
		})
		.unwrap();
	let empty = other.save().unwrap();
	assert!(
		other
			.apply(Edit::PasteProblem {
				at: 2,
				problem: clip.clone(),
			})
			.is_err()
	);
	other
		.apply(Edit::PasteProblem {
			at: 1,
			problem: clip.clone(),
		})
		.unwrap();
	assert_eq!(other.undo_label(), Some("Paste"));
	let back = reopen(&other);
	assert_eq!(back.problem_count(), 2);
	let p = back.problem(1).unwrap();
	assert_eq!((p.page_count(), p.name()), (2, "first".to_owned()));
	assert_eq!(p.variable("a").map(|v| v.value), Some("5".into()));
	assert_eq!(
		back.problem(0).unwrap().variable("a").map(|v| v.value),
		Some("7".into())
	);
	assert_eq!(back.file("prog.py").unwrap().data, b"1\n");
	other.undo().unwrap();
	assert_eq!(other.save().unwrap(), empty);
	// Into the same document: the program's file name is taken, so the copy gets one of its own.
	let before = doc.save().unwrap();
	doc.apply(Edit::PasteProblem { at: 1, problem: clip }).unwrap();
	assert_eq!(reopen(&doc).file("prog1.py").unwrap().data, b"1\n");
	doc.undo().unwrap();
	assert_eq!(doc.save().unwrap(), before);
	// Without a program: the copy's application gets a fresh GUID.
	doc.apply(Edit::DeletePage { page: page(1) }).unwrap();
	let clip = doc.copy_problem(0).unwrap();
	doc.apply(Edit::PasteProblem { at: 0, problem: clip }).unwrap();
	let widget = |d: &Document, problem| d.pane(PaneId { problem, ..P0 }).unwrap().element().to_xml();
	assert_ne!(widget(&doc, 0), widget(&doc, 1));
	assert_eq!(widget(&doc, 0).len(), widget(&doc, 1).len());
	assert_eq!(reopen(&doc).problem_count(), 2);
	// A document keeps its last problem.
	doc.apply(Edit::DeleteProblem { problem: 1 }).unwrap();
	assert!(doc.apply(Edit::DeleteProblem { problem: 0 }).is_err());
}

#[test]
fn copy_paste_group_and_page_size() {
	let page = |page| PageId { problem: 0, page };
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::Notes {
		pane: P0,
		edit: NotesEdit::SetText("first".into()),
	})
	.unwrap();
	doc.apply(Edit::AddPage {
		at: page(1),
		app: Some(NewApp::Lists),
	})
	.unwrap();
	doc.apply(Edit::AddPage {
		at: page(2),
		app: Some(NewApp::PythonEditor {
			name: "prog".into(),
			source: "1\n".into(),
		}),
	})
	.unwrap();
	let original = doc.save().unwrap();
	let notes = doc.copy_page(page(0)).unwrap();
	let lists = doc.copy_page(page(1)).unwrap();
	let python = doc.copy_page(page(2)).unwrap();
	assert!(doc.copy_page(page(3)).is_err());
	// Same document: the Lists copy gets a fresh GUID; a second program under the same file name is refused.
	doc.apply(Edit::PastePage {
		at: page(3),
		page: notes.clone(),
	})
	.unwrap();
	doc.apply(Edit::PastePage {
		at: page(4),
		page: lists,
	})
	.unwrap();
	let widget = |d: &Document, p| d.pane(PaneId { page: p, ..P0 }).unwrap().element().to_xml();
	assert_ne!(widget(&doc, 1), widget(&doc, 4));
	assert_eq!(widget(&doc, 1).len(), widget(&doc, 4).len());
	let App::Notes(n) = app(&doc, PaneId { page: 3, ..P0 }) else {
		panic!()
	};
	assert_eq!(n.plain_text(), "first");
	doc.undo().unwrap();
	doc.undo().unwrap();
	assert_eq!(doc.save().unwrap(), original);
	// Another document: the program brings its source and the format version Python needs.
	let mut other = Document::empty();
	other
		.apply(Edit::PastePage {
			at: page(1),
			page: python,
		})
		.unwrap();
	other
		.apply(Edit::PastePage {
			at: page(0),
			page: notes,
		})
		.unwrap();
	assert_eq!(other.version(), Some(*b"0901"));
	let back = reopen(&other);
	assert_eq!(back.file("prog.py").unwrap().data, b"1\n");
	let kinds: Vec<_> = back.problem(0).unwrap().pages().map(|g| g.kind()).collect();
	assert_eq!(kinds, [Some(AppKind::Notes), None, Some(AppKind::PythonEditor)]);
	while other.undo().is_some() {}
	assert_eq!(other.save().unwrap(), Document::empty().save().unwrap());

	// Group the Notes and Lists pages, swap them, ungroup again.
	doc.apply(Edit::GroupPages { page: page(0) }).unwrap();
	let kinds = |d: &Document, p| -> Vec<AppKind> {
		d.problem(0)
			.unwrap()
			.page(p)
			.unwrap()
			.panes()
			.map(|w| w.kind())
			.collect()
	};
	assert_eq!(doc.problem(0).unwrap().page_count(), 2);
	assert_eq!(doc.problem(0).unwrap().page(0).unwrap().layout(), Layout::LEFT_RIGHT);
	assert_eq!(kinds(&doc, 0), [AppKind::Notes, AppKind::Lists]);
	assert!(doc.apply(Edit::GroupPages { page: page(1) }).is_err(), "no next page");
	doc.apply(Edit::SwapApps {
		page: page(0),
		a: 0,
		b: 1,
	})
	.unwrap();
	assert_eq!(kinds(&reopen(&doc), 0), [AppKind::Lists, AppKind::Notes]);
	doc.apply(Edit::UngroupPage { page: page(0) }).unwrap();
	let back = reopen(&doc);
	assert_eq!(back.problem(0).unwrap().page_count(), 3);
	assert_eq!(kinds(&back, 0), [AppKind::Lists]);
	assert_eq!(kinds(&back, 1), [AppKind::Notes]);
	assert_eq!(back.problem(0).unwrap().page(1).unwrap().layout(), Layout::SINGLE);
	assert!(doc.apply(Edit::UngroupPage { page: page(0) }).is_err());
	for _ in 0..3 {
		doc.undo().unwrap();
	}
	assert_eq!(doc.save().unwrap(), original);

	// Convert to computer page size and back.
	assert_eq!(doc.page_size_kind(), PageSize::Handheld);
	let changes = doc
		.apply(Edit::SetPageSize {
			size: PageSize::Computer,
		})
		.unwrap();
	assert_eq!(changes, [Change::Settings]);
	let back = reopen(&doc);
	assert_eq!(
		(back.page_size(), back.page_size_kind()),
		(Some((640, 434)), PageSize::Computer)
	);
	assert!(
		back.document_xml()
			.to_xml()
			.contains("<cardIntendedDensity>131.958755</cardIntendedDensity>")
	);
	doc.undo().unwrap();
	assert_eq!(doc.save().unwrap(), original);
	// A Document.xml without cardIntendedData gets one after the settings.
	let mut pkg = nspire_tns::Package::read(&original).unwrap();
	let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?><doc ver=\"1.0\"><settings><ddig>7</ddig></settings><nps>1</nps></doc>";
	pkg.entries[0] = nspire_tns::RawEntry::new_xml("Document.xml", xml, None).unwrap();
	let mut bare = Document::open(&pkg.write().unwrap()).unwrap();
	assert_eq!((bare.page_size(), bare.page_size_kind()), (None, PageSize::Handheld));
	bare.apply(Edit::SetPageSize {
		size: PageSize::Handheld,
	})
	.unwrap();
	assert_eq!(bare.page_size(), Some((320, 217)));
	assert!(
		bare.document_xml()
			.to_xml()
			.contains("</settings><cardIntendedData><cardIntendedWidth>320</cardIntendedWidth>")
	);
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(96))]

	/// Random edit sequences mixed with undo and redo: undoing everything gives back the original bytes, redoing
	/// everything the final bytes; failed edits change nothing; every state saves and reopens identically.
	#[test]
	fn random_edits_undo_to_identical_bytes(
		steps in proptest::collection::vec((0u8..20, any::<u8>(), any::<u8>(), "[a-z0-9 <>&\"'+*/^()=,.é∑\u{1}]{0,10}"), 1..24),
	) {
		let mut doc = sample_document();
		let original = doc.save().unwrap();
		for (kind, a, b, text) in steps {
			match kind {
				17 => { doc.undo(); }
				18 => { doc.redo(); }
				_ => {
					let Some(edit) = random_edit(&doc, kind, a, b, &text) else { continue };
					let before = doc.save().unwrap();
					if doc.apply(edit).is_err() {
						prop_assert_eq!(doc.save().unwrap(), before, "a failed edit changed the document");
					}
				}
			}
		}
		// Pending redo steps first, so that "redo everything" below ends where this state is.
		while doc.redo().is_some() {}
		let last = doc.save().unwrap();
		let back = Document::open(&last).unwrap();
		prop_assert_eq!(back.save().unwrap(), last.clone());
		for p in back.problems() {
			for g in p.pages() {
				for w in g.panes() {
					prop_assert!(w.app().is_ok());
				}
			}
		}
		while doc.undo().is_some() {}
		prop_assert_eq!(doc.save().unwrap(), original);
		while doc.redo().is_some() {}
		prop_assert_eq!(doc.save().unwrap(), last);
	}

	/// Damaged files are refused, never a panic.
	#[test]
	fn malformed_documents_never_panic(flips in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..8), cut in any::<usize>()) {
		let good = sample_document().save().unwrap();
		let mut bad = good.clone();
		for (at, v) in flips {
			let i = at % bad.len();
			bad[i] ^= v | 1;
		}
		let _ = Document::open(&bad);
		let _ = Document::open(&good[..cut % good.len()]);
	}

	/// Problem XML that nspire-tns accepts but is not shaped as TI's: a clean error, never a panic.
	#[test]
	fn odd_problem_xml_never_panics(body in "(<[a-z:]{1,6}( [a-z]{1,3}=\"[a-z&;<]{0,3}\")?>|</[a-z:]{1,6}>|<card>|<wdgt type=\"TI.Notepad\" xmlns:np=\"urn:TI.Notepad\">|<np:fmtxt>|[a-z&;<]{1,4}){0,12}") {
		let xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" ?><prob xmlns=\"urn:TI.Problem\">{body}</prob>");
		let Ok(entry) = nspire_tns::RawEntry::new_xml("Problem1.xml", &xml, None) else { return Ok(()) };
		let mut pkg = nspire_tns::Package::read(&Document::new(NewApp::Notes).save().unwrap()).unwrap();
		pkg.entries[1] = entry;
		let Ok(data) = pkg.write() else { return Ok(()) };
		if let Ok(doc) = Document::open(&data) {
			prop_assert_eq!(doc.save().unwrap(), data);
			for p in doc.problems() {
				let _ = p.variables();
				let _ = p.dependencies();
				for g in p.pages() {
					for w in g.panes() {
						let _ = w.app();
					}
				}
			}
		}
	}
}

/// Writes documents built from scratch to `$NSPIRE_DOC_SAMPLES_OUT` (for opening in TI's software); does nothing
/// without the variable.
#[test]
fn write_samples() {
	let Some(dir) = std::env::var_os("NSPIRE_DOC_SAMPLES_OUT").map(std::path::PathBuf::from) else {
		return;
	};
	std::fs::create_dir_all(&dir).unwrap();
	let write = |name: &str, doc: &Document| std::fs::write(dir.join(name), doc.save().unwrap()).unwrap();

	let mut notes = Document::new(NewApp::Notes);
	let image = Image {
		width: 64,
		height: 32,
		rgba: (0..64 * 32)
			.flat_map(|i| [(i % 64 * 4) as u8, (i / 64 * 8) as u8, 128, 255])
			.collect(),
	};
	let changes = notes.apply(Edit::AddImage { image }).unwrap();
	let [Change::File(img)] = changes.as_slice() else {
		panic!()
	};
	notes
		.apply(Edit::Notes {
			pane: P0,
			edit: NotesEdit::SetText("nspire-doc Notes test\nzażółć gęślą jaźń ∑ <&> \"quotes\"\n".into()),
		})
		.unwrap();
	notes
		.apply(Edit::Notes {
			pane: P0,
			edit: NotesEdit::InsertParagraph {
				index: 2,
				paragraph: Paragraph::new(vec![
					Inline::Text(nspire_doc::apps::TextRun {
						text: "Math: ".into(),
						format: None,
					}),
					Inline::Math(MathBox::from_text("√(x^2+1)/2")),
				]),
			},
		})
		.unwrap();
	notes
		.apply(Edit::Notes {
			pane: P0,
			edit: NotesEdit::InsertParagraph {
				index: 3,
				paragraph: Paragraph::new(vec![Inline::Image(ImageRef::new(img, 64, 32))]),
			},
		})
		.unwrap();
	write("nd-notes.tns", &notes);

	let mut calc = Document::new(NewApp::Calculator);
	for (i, d) in [("1+1", "2"), ("Define f(x)=x^2", "Done"), ("f(3)", "9")] {
		calc.apply(Edit::Calculator {
			pane: P0,
			edit: CalculatorEdit::Push(HistoryEntry::new(i, d).with_full(d)),
		})
		.unwrap();
	}
	calc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable {
			params: Some("x".into()),
			..Variable::new("f", VarKind::Function, "Func\r:x^2\r:EndFunc")
		},
	})
	.unwrap();
	write("nd-calculator.tns", &calc);

	let mut lists = Document::new(NewApp::Lists);
	let pane = P0;
	lists
		.apply(Edit::Lists {
			pane,
			edit: ListsEdit::SetColumnName {
				column: 0,
				name: Some("xs".into()),
			},
		})
		.unwrap();
	for row in 1..=3u32 {
		lists
			.apply(Edit::Lists {
				pane,
				edit: ListsEdit::SetCell {
					column: 0,
					cell: nspire_doc::apps::Cell {
						row,
						formula: format!("={row}"),
						data: row.to_string(),
					},
				},
			})
			.unwrap();
	}
	lists
		.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new("xs", VarKind::List, "{1,2,3}"),
		})
		.unwrap();
	write("nd-lists.tns", &lists);

	// TI 6.3's forms: a named column with a gap, a formula column, typed and formula cells, a width, an insert.
	let mut sheet = Document::new(NewApp::Lists);
	let mut edit = |edit: ListsEdit| sheet.apply(Edit::Lists { pane, edit }).unwrap();
	let cell = |column, row, formula: &str, data: &str| ListsEdit::SetCell {
		column,
		cell: nspire_doc::apps::Cell {
			row,
			formula: formula.into(),
			data: data.into(),
		},
	};
	for (row, v) in [(1, "1"), (2, "2"), (3, "_"), (4, "4")] {
		edit(cell(0, row, v, v));
	}
	edit(ListsEdit::SetColumnName {
		column: 0,
		name: Some("xs".into()),
	});
	edit(ListsEdit::SetColumnFormula {
		column: 2,
		formula: Some("=xs*2".into()),
	});
	edit(ListsEdit::SetColumnValues {
		column: 2,
		values: ["2", "4", "_", "8"].map(String::from).to_vec(),
	});
	for (row, f, d) in [
		(1, "=a1*2", "2"),
		(2, "2+3", "2+3"),
		(3, "\"abc\"", "\"abc\""),
		(4, "−5", "−5"),
	] {
		edit(cell(3, row, f, d));
	}
	edit(ListsEdit::SetColumnWidth { column: 3, width: 100 });
	edit(ListsEdit::InsertColumn { at: 1 });
	write("nd-lists-forms.tns", &sheet);

	let mut py = Document::new(NewApp::PythonEditor {
		name: "hello".into(),
		source: "print('Hello from nspire-doc')\nfor i in range(3):\n  print(i)\n".into(),
	});
	py.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(NewApp::PythonShell),
	})
	.unwrap();
	write("nd-python.tns", &py);

	let mut prog = Document::new(NewApp::Program {
		name: "squares".into(),
		kind: BlockKind::Prgm,
	});
	for edit in [
		ProgramEdit::SetBody {
			params: "n".into(),
			body: vec!["For i,1,n".into(), "Disp i^2".into(), "EndFor".into()],
		},
		ProgramEdit::Store,
	] {
		prog.apply(Edit::Program { pane: P0, edit }).unwrap();
	}
	write("nd-program.tns", &prog);
	let mut noexp = Document::new(NewApp::Program {
		name: "squares".into(),
		kind: BlockKind::Prgm,
	});
	for edit in [
		ProgramEdit::SetBody {
			params: "n".into(),
			body: vec!["For i,1,n".into(), "Disp i*i".into(), "EndFor".into()],
		},
		ProgramEdit::Store,
	] {
		noexp.apply(Edit::Program { pane: P0, edit }).unwrap();
	}
	write("nd-program-noexp.tns", &noexp);
	let mut unstored = Document::new(NewApp::Program {
		name: "cubes".into(),
		kind: BlockKind::Prgm,
	});
	unstored
		.apply(Edit::Program {
			pane: P0,
			edit: ProgramEdit::SetBody {
				params: "n".into(),
				body: vec!["Disp n*n*n".into()],
			},
		})
		.unwrap();
	write("nd-program-unstored.tns", &unstored);
	for edit in [ProgramEdit::SetAccess(Some(LibraryAccess::Public)), ProgramEdit::Store] {
		unstored.apply(Edit::Program { pane: P0, edit }).unwrap();
	}
	write("nd-program-libpub.tns", &unstored);

	let lua = Document::new(NewApp::Lua {
		source: "function on.paint(gc)\n  gc:drawString(\"nspire-doc ]]> <&>\", 10, 30)\nend\n".into(),
	});
	write("nd-lua.tns", &lua);

	let mut multi = Document::new(NewApp::Notes);
	multi
		.apply(Edit::SetLayout {
			page: PageId { problem: 0, page: 0 },
			layout: Layout::LEFT_RIGHT,
		})
		.unwrap();
	multi
		.apply(Edit::InsertApp {
			pane: PaneId { pane: 1, ..P0 },
			app: NewApp::Calculator,
		})
		.unwrap();
	multi
		.apply(Edit::AddProblem {
			at: 1,
			app: Some(NewApp::Calculator),
		})
		.unwrap();
	multi
		.apply(Edit::AddPage {
			at: PageId { problem: 1, page: 1 },
			app: Some(NewApp::Lists),
		})
		.unwrap();
	multi
		.apply(Edit::AddProblem {
			at: 2,
			app: Some(NewApp::Notes),
		})
		.unwrap();
	multi
		.apply(Edit::RenameProblem {
			problem: 1,
			name: "Second".into(),
		})
		.unwrap();
	write("nd-multi.tns", &multi);
}

/// A named column is a list variable: cells store it, naming a column after a list shows the list, and a
/// variable stored elsewhere (the Calculator) rewrites the bound columns, all in the edit's own undo step.
#[test]
fn named_columns_are_list_variables() {
	use nspire_doc::apps::Cell;
	let mut doc = Document::new(NewApp::Lists);
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(NewApp::Lists),
	})
	.unwrap();
	let other = PaneId { page: 1, ..P0 };
	let lists = |doc: &mut Document, pane, edit| doc.apply(Edit::Lists { pane, edit }).unwrap();
	let cell = |row: u32, v: &str| Cell {
		row,
		formula: format!("={v}"),
		data: v.into(),
	};
	for (row, v) in [(1, "1"), (3, "3")] {
		lists(
			&mut doc,
			P0,
			ListsEdit::SetCell {
				column: 0,
				cell: cell(row, v),
			},
		);
	}
	let var = |doc: &Document| doc.problem(0).unwrap().variable("xs").map(|v| v.value);
	assert_eq!(var(&doc), None);
	lists(
		&mut doc,
		P0,
		ListsEdit::SetColumnName {
			column: 0,
			name: Some("xs".into()),
		},
	);
	assert_eq!(var(&doc).as_deref(), Some("{1,_,3}"));
	lists(
		&mut doc,
		P0,
		ListsEdit::SetCell {
			column: 0,
			cell: cell(2, "2"),
		},
	);
	assert_eq!(var(&doc).as_deref(), Some("{1,2,3}"));
	// An empty column named after the list shows it.
	lists(
		&mut doc,
		other,
		ListsEdit::SetColumnName {
			column: 1,
			name: Some("XS".into()),
		},
	);
	let App::Lists(s) = app(&doc, other) else { panic!() };
	assert_eq!(s.columns[1].list_text(), "{1,2,3}");
	// One page binds a list to one column only (TI's Link Error).
	let twice = doc.apply(Edit::Lists {
		pane: P0,
		edit: ListsEdit::SetColumnName {
			column: 2,
			name: Some("Xs".into()),
		},
	});
	assert!(twice.unwrap_err().to_string().contains(nspire_doc::apps::LINKED_TWICE));
	// The Calculator stores the list: both columns follow in the same step.
	doc.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("xs", VarKind::List, "{7,−8}"),
	})
	.unwrap();
	let back = reopen(&doc);
	for (pane, col) in [(P0, 0), (other, 1)] {
		let App::Lists(s) = app(&back, pane) else { panic!() };
		assert_eq!(s.columns[col].cells, [cell(1, "7"), cell(2, "−8")]);
	}
	doc.undo();
	let App::Lists(s) = app(&doc, P0) else { panic!() };
	assert_eq!(s.columns[0].list_text(), "{1,2,3}");
	// A cell with a formula in the source column keeps it: the column already holds the stored value.
	lists(
		&mut doc,
		P0,
		ListsEdit::SetCell {
			column: 0,
			cell: Cell {
				row: 4,
				formula: "=a1*4".into(),
				data: "4".into(),
			},
		},
	);
	assert_eq!(var(&doc).as_deref(), Some("{1,2,3,4}"));
	let App::Lists(s) = app(&doc, P0) else { panic!() };
	assert_eq!(s.columns[0].cell(4).unwrap().formula, "=a1*4");
}

/// Link To of a cell: the cell and the number follow each other, in TI's form.
#[test]
fn a_linked_cell_and_its_variable_follow_each_other() {
	use nspire_doc::apps::Cell;
	let mut doc = Document::new(NewApp::Lists);
	let lists = |doc: &mut Document, edit| doc.apply(Edit::Lists { pane: P0, edit }).map(|_| ());
	let set = |doc: &mut Document, name: &str, kind, value: &str| {
		let variable = Variable::new(name, kind, value);
		doc.apply(Edit::SetVariable { problem: 0, variable }).unwrap();
	};
	let link = |column, row, name: Option<&str>| ListsEdit::LinkCell {
		column,
		row,
		name: name.map(str::to_owned),
	};
	let type_in = |column, formula: &str, data: &str| ListsEdit::SetCell {
		column,
		cell: Cell {
			row: 2,
			formula: formula.into(),
			data: data.into(),
		},
	};
	let var = |doc: &Document| doc.problem(0).unwrap().variable("a").map(|v| v.value);
	let shown = |doc: &Document| {
		let App::Lists(s) = app(doc, P0) else { panic!() };
		s.columns[1].cell(2).map(|c| (c.formula.clone(), c.data.clone()))
	};
	let both = |s: &str| Some((s.to_owned(), s.to_owned()));
	set(&mut doc, "a", VarKind::Number, "2.");
	set(&mut doc, "l", VarKind::List, "{1,2}");
	lists(&mut doc, link(1, 2, Some("A"))).unwrap();
	assert_eq!(shown(&doc), both("2."));
	let raw = doc
		.problem(0)
		.unwrap()
		.page(0)
		.unwrap()
		.pane(0)
		.unwrap()
		.element()
		.to_xml();
	let want = "<tb:formula>2.</tb:formula><tb:data>2.</tb:data><tb:globalName>a</tb:globalName></tb:cell>";
	assert!(raw.contains(want), "{raw}");
	// A list, a name the problem lacks and a second cell are refused.
	for bad in [link(0, 1, Some("l")), link(0, 1, Some("zz")), link(0, 1, Some("a"))] {
		assert!(lists(&mut doc, bad).is_err());
	}
	// A value typed into the cell goes to the variable, with the link in place.
	lists(&mut doc, type_in(1, "=4*2", "8")).unwrap();
	assert_eq!(var(&doc).as_deref(), Some("8"));
	// The variable's value goes to the cell, also in a saved document, and one step takes both back.
	let mut back = reopen(&doc);
	set(&mut back, "a", VarKind::Number, "−3");
	assert_eq!(shown(&back), both("−3"));
	back.undo();
	assert_eq!(
		(var(&back).as_deref(), shown(&back).unwrap().1.as_str()),
		(Some("8"), "8")
	);
	// An error leaves the variable. Without the link the cell is alone.
	lists(&mut doc, type_in(1, "=1/0", "Error: x")).unwrap();
	assert_eq!(var(&doc).as_deref(), Some("8"));
	lists(&mut doc, link(1, 2, None)).unwrap();
	lists(&mut doc, type_in(1, "5", "5")).unwrap();
	assert_eq!(var(&doc).as_deref(), Some("8"));
}

/// Clearing the last cell of a named column empties its list; a named formula column stores its values.
#[test]
fn cleared_columns_stay_empty() {
	use nspire_doc::apps::Cell;
	let mut doc = Document::new(NewApp::Lists);
	let lists = |doc: &mut Document, edit| doc.apply(Edit::Lists { pane: P0, edit }).unwrap();
	let cell = Cell {
		row: 1,
		formula: "=4".into(),
		data: "4".into(),
	};
	lists(&mut doc, ListsEdit::SetCell { column: 0, cell });
	lists(
		&mut doc,
		ListsEdit::SetColumnName {
			column: 0,
			name: Some("xs".into()),
		},
	);
	lists(&mut doc, ListsEdit::ClearCell { column: 0, row: 1 });
	let var = |doc: &Document, n: &str| doc.problem(0).unwrap().variable(n).map(|v| v.value);
	assert_eq!(var(&doc, "xs").as_deref(), Some("{}"));
	let App::Lists(s) = app(&doc, P0) else { panic!() };
	assert!(s.columns[0].cells.is_empty());
	lists(
		&mut doc,
		ListsEdit::SetColumnName {
			column: 1,
			name: Some("ys".into()),
		},
	);
	lists(
		&mut doc,
		ListsEdit::SetColumnFormula {
			column: 1,
			formula: Some("=xs*2".into()),
		},
	);
	lists(
		&mut doc,
		ListsEdit::SetColumnValues {
			column: 1,
			values: vec!["2".into(), "4".into()],
		},
	);
	assert_eq!(var(&doc, "ys").as_deref(), Some("{2,4}"));
}

#[test]
fn copy_and_paste_one_application() {
	let pane = |page, pane| PaneId { problem: 0, page, pane };
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::Notes {
		pane: P0,
		edit: NotesEdit::SetText("first".into()),
	})
	.unwrap();
	doc.apply(Edit::InsertApp {
		pane: pane(0, 1),
		app: NewApp::Lists,
	})
	.unwrap();
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: Some(NewApp::PythonEditor {
			name: "prog".into(),
			source: "1\n".into(),
		}),
	})
	.unwrap();
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 2 },
		app: None,
	})
	.unwrap();
	let original = doc.save().unwrap();
	let notes = doc.copy_app(pane(0, 0)).unwrap();
	let lists = doc.copy_app(pane(0, 1)).unwrap();
	let python = doc.copy_app(pane(1, 0)).unwrap();
	assert!(doc.copy_app(pane(0, 2)).is_err());
	assert!(doc.copy_app(pane(2, 0)).is_err());
	// Same document: onto the empty page, then beside it; the Lists copy gets a fresh GUID.
	doc.apply(Edit::PasteApp {
		pane: pane(2, 0),
		app: notes.clone(),
	})
	.unwrap();
	doc.apply(Edit::PasteApp {
		pane: pane(2, 1),
		app: lists.clone(),
	})
	.unwrap();
	let widget = |d: &Document, page, p| d.pane(pane(page, p)).unwrap().element().to_xml();
	assert_eq!(widget(&doc, 0, 0), widget(&doc, 2, 0));
	assert_ne!(widget(&doc, 0, 1), widget(&doc, 2, 1));
	assert_eq!(widget(&doc, 0, 1).len(), widget(&doc, 2, 1).len());
	let App::Notes(n) = app(&reopen(&doc), pane(2, 0)) else {
		panic!()
	};
	assert_eq!(n.plain_text(), "first");
	// A position past the last is refused.
	let before = doc.save().unwrap();
	let (at, clip) = (pane(2, 3), notes.clone());
	assert!(doc.apply(Edit::PasteApp { pane: at, app: clip }).is_err());
	assert_eq!(doc.save().unwrap(), before);
	doc.undo().unwrap();
	doc.undo().unwrap();
	assert_eq!(doc.save().unwrap(), original);
	// Another document: the program brings its source and the format version Python needs.
	let mut other = Document::new(NewApp::Calculator);
	let fresh = other.save().unwrap();
	other
		.apply(Edit::PasteApp {
			pane: PaneId { pane: 1, ..P0 },
			app: python,
		})
		.unwrap();
	other.apply(Edit::PasteApp { pane: P0, app: lists }).unwrap();
	assert_eq!(other.version(), Some(*b"0901"));
	let back = reopen(&other);
	assert_eq!(back.file("prog.py").unwrap().data, b"1\n");
	let kinds: Vec<_> = back
		.problem(0)
		.unwrap()
		.page(0)
		.unwrap()
		.panes()
		.map(|w| w.kind())
		.collect();
	assert_eq!(kinds, [AppKind::Lists, AppKind::Calculator, AppKind::PythonEditor]);
	while other.undo().is_some() {}
	assert_eq!(other.save().unwrap(), fresh);
}

#[test]
fn rights_records() {
	let new = Document::new(NewApp::Notes);
	assert!(new.rights().is_empty());
	let mut pkg = nspire_tns::Package::read(&new.save().unwrap()).unwrap();
	let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?><doc ver=\"1.0\"><settings><ddig>7</ddig></settings>\
		<rights><copyright><author>A. Teacher</author><year>2024</year><owner>School</owner><comments>For class</comments>\
		</copyright><publicdomain><author>B. Writer</author><comments></comments></publicdomain></rights><nps>1</nps></doc>";
	pkg.entries[0] = nspire_tns::RawEntry::new_xml("Document.xml", xml, None).unwrap();
	let doc = Document::open(&pkg.write().unwrap()).unwrap();
	let r = doc.rights();
	assert_eq!(r.len(), 2);
	assert_eq!(
		r[0],
		nspire_doc::Rights {
			public_domain: false,
			author: "A. Teacher".into(),
			year: "2024".into(),
			owner: "School".into(),
			comments: "For class".into(),
		}
	);
	assert!(r[1].public_domain && r[1].author == "B. Writer" && r[1].year.is_empty());
}

/// A Lists & Spreadsheet page from another tool may store fewer than TI's 26 `column` elements (the reader takes any
/// number). Insert Column and Delete Column keep every other column's data there.
#[test]
fn lists_insert_column_keeps_data_with_few_columns() {
	use nspire_doc::apps::Cell;
	let mut doc = Document::new(NewApp::Lists);
	let cell = Cell {
		row: 1,
		formula: "7".into(),
		data: "7".into(),
	};
	doc.apply(Edit::Lists {
		pane: P0,
		edit: ListsEdit::SetCell { column: 2, cell },
	})
	.unwrap();
	let mut pkg = nspire_tns::Package::read(&doc.save().unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
	let xml = e.xml().unwrap();
	// Keep columns A to C: cut from the fourth column's start tag to the end of the last column.
	let starts: Vec<usize> = xml
		.match_indices("column type=")
		.map(|(i, _)| xml[..i].rfind('<').unwrap())
		.collect();
	assert!(starts.len() >= 26, "{} columns written", starts.len());
	let end = starts[3] + xml[starts[3]..].find("</tb:columns>").unwrap();
	let cut = format!("{}{}", &xml[..starts[3]], &xml[end..]);
	e.set_xml(&cut, None).unwrap();
	let mut doc = Document::open(&pkg.write().unwrap()).unwrap();
	let cells = |doc: &Document| match doc.pane(P0).unwrap().app().unwrap() {
		App::Lists(s) => (s.columns.len(), s.columns.iter().map(|c| c.cells.len()).sum::<usize>()),
		_ => panic!("not Lists"),
	};
	assert_eq!(cells(&doc), (3, 1), "the cut page");
	doc.apply(Edit::Lists {
		pane: P0,
		edit: ListsEdit::InsertColumn { at: 0 },
	})
	.unwrap();
	assert_eq!(cells(&doc), (4, 1), "Insert Column at A on a 3-column page");
	doc.apply(Edit::Lists {
		pane: P0,
		edit: ListsEdit::DeleteColumn { at: 0 },
	})
	.unwrap();
	assert_eq!(cells(&doc), (3, 1), "Delete Column at A on a 4-column page");
	doc.save().unwrap();
}

#[test]
fn a_program_editor_opens_a_stored_program() {
	use nspire_doc::sym::{FLAG_LOCKED, block_value};
	let mut doc = Document::new(NewApp::Calculator);
	let lines = ["Disp a^2".to_owned(), "Disp b".to_owned()];
	for v in [
		Variable {
			params: Some("a,b".into()),
			flags: FLAG_LIB_PUBLIC | FLAG_LOCKED,
			..Variable::new("two", VarKind::Program, &block_value(BlockKind::Prgm, &lines))
		},
		Variable {
			params: Some("x".into()),
			..Variable::new("f", VarKind::Function, "x^2+1")
		},
	] {
		doc.apply(Edit::SetVariable {
			problem: 0,
			variable: v,
		})
		.unwrap();
	}
	let open = |doc: &mut Document, page: usize, name: &str| {
		let at = PageId { problem: 0, page };
		let app = NewApp::Program {
			name: name.into(),
			kind: BlockKind::Prgm,
		};
		doc.apply(Edit::AddPage { at, app: Some(app) }).unwrap();
		let pane = PaneId {
			problem: 0,
			page,
			pane: 0,
		};
		doc.apply(Edit::Program {
			pane,
			edit: ProgramEdit::Load,
		})
		.unwrap();
		let Ok(App::Program(p)) = doc.pane(pane).unwrap().app() else {
			panic!("a program")
		};
		(p, pane)
	};
	let (p, two) = open(&mut doc, 1, "two");
	assert_eq!(
		(p.params.as_str(), p.body.as_slice(), p.dirty),
		("a,b", &lines[..], false)
	);
	assert_eq!(p.access, Some(LibraryAccess::Public));
	// A function of one expression keeps that form, until it has a second line.
	let (p, f) = open(&mut doc, 2, "f");
	assert_eq!(
		(p.kind, p.expression, p.body, p.dirty),
		(BlockKind::Func, true, vec!["x^2+1".into()], false)
	);
	assert_eq!(p.stored.as_deref(), Some("Define f(x)=\nx^(2)+1"));
	let body = ["If x=0", "x^3"];
	for lines in [&body[1..], &body[..]] {
		let body = lines.iter().map(|l| (*l).to_owned()).collect();
		let params = "x".into();
		for edit in [ProgramEdit::SetBody { params, body }, ProgramEdit::Store] {
			doc.apply(Edit::Program { pane: f, edit }).unwrap();
		}
		let v = doc.problem(0).unwrap().variable("f").unwrap();
		let block = "Func\r:If x=0\r:x^3\r:EndFunc";
		assert_eq!(v.value, if lines.len() == 1 { "x^3" } else { block });
	}
	// The editor of a locked program cannot store, and its variable stays as it was.
	let before = doc.problem(0).unwrap().variable("two");
	let refused = doc.apply(Edit::Program {
		pane: two,
		edit: ProgramEdit::Store,
	});
	assert!(refused.is_err());
	assert_eq!(doc.problem(0).unwrap().variable("two"), before);
}

/// A page or an application brings the variables it uses. One that the problem has with another value refuses the
/// copy, as in TI's software: two graphs of one f1 would show two formulas.
#[test]
fn copies_bring_their_variables() {
	let expr = |t: &str| nspire_math::parse(t).unwrap();
	let set = |problem, name: &str, value: &str| Edit::SetVariable {
		problem,
		variable: Variable::new(name, VarKind::Number, value),
	};
	let graph = |problem, name: &str, body: &str| Edit::Graphs {
		pane: PaneId { problem, ..P0 },
		edit: GraphsEdit::SetFunction {
			name: name.into(),
			expr: expr(body),
		},
	};
	let new = |a: &str, f1: &str| {
		let mut d = Document::new(NewApp::Graphs);
		for e in [
			set(0, "a", a),
			set(0, "b", "3"),
			graph(0, "f1", f1),
			graph(0, "f2", "x+a"),
		] {
			d.apply(e).unwrap();
		}
		d
	};
	let names = |d: &Document, p| {
		let mut n: Vec<String> = d.problem(p).unwrap().variables().into_iter().map(|v| v.name).collect();
		n.sort();
		n
	};
	let source = new("5", "2*x");
	let page = source.copy_page(PageId { problem: 0, page: 0 }).unwrap();
	let app = source.copy_app(P0).unwrap();
	let at = PageId { problem: 0, page: 1 };
	let paste = |page: &nspire_doc::PageClip| Edit::PastePage { at, page: page.clone() };

	// A problem without them gets f1, f2 and the `a` that f2 reads, not `b`.
	let mut empty = Document::new(NewApp::Calculator);
	let before = empty.save().unwrap();
	empty.apply(paste(&page)).unwrap();
	assert_eq!(names(&reopen(&empty), 0), ["a", "f1", "f2"]);
	empty.undo().unwrap();
	assert_eq!(empty.save().unwrap(), before);
	let beside = Edit::PasteApp {
		pane: PaneId { pane: 1, ..P0 },
		app: app.clone(),
	};
	empty.apply(beside.clone()).unwrap();
	assert_eq!(names(&reopen(&empty), 0), ["a", "f1", "f2"]);
	assert_eq!(empty.problem(0).unwrap().page(0).unwrap().pane_count(), 2);

	// The same values: a copy inside its own problem.
	let mut same = new("5", "2*x");
	same.apply(paste(&page)).unwrap();
	assert_eq!(same.problem(0).unwrap().page_count(), 2);

	// A page moved to another problem brings them too, and leaves them in its old one.
	let to = |page| PageId { problem: 1, page };
	same.apply(Edit::AddProblem {
		at: 1,
		app: Some(NewApp::Calculator),
	})
	.unwrap();
	let mut moved = same.clone();
	moved.apply(Edit::MovePage { page: at, to: to(1) }).unwrap();
	assert_eq!(names(&moved, 0), ["a", "b", "f1", "f2"]);
	assert_eq!(names(&moved, 1), ["a", "f1", "f2"]);
	same.apply(set(1, "a", "1")).unwrap();
	let before = same.save().unwrap();
	assert!(same.apply(Edit::MovePage { page: at, to: to(1) }).is_err());
	assert_eq!(same.save().unwrap(), before);

	// Another f1, or another `a` below f2: nothing changes, and the message names it.
	for (mut other, name) in [(new("5", "x^2"), "f1"), (new("1", "2*x"), "a")] {
		let before = other.save().unwrap();
		for e in [paste(&page), beside.clone()] {
			let error = other.apply(e).unwrap_err();
			assert!(
				matches!(&error, nspire_doc::Error::NameTaken(n) if n == name),
				"{error}"
			);
		}
		assert_eq!(other.save().unwrap(), before);
	}
}

/// TI's software ends at a page without any `wdgt`. Its own empty page has a `TI.Placeholder`, which is no application.
#[test]
fn an_empty_page_is_saved_as_ti_writes_it() {
	const EMPTY: &str = "<flag>0</flag><wdgt xmlns:ph=\"urn:TI.Placeholder\" type=\"TI.Placeholder\"><ph:mFlags>16</ph:mFlags></wdgt></card>";
	let at = |pane| PaneId {
		problem: 0,
		page: 1,
		pane,
	};
	let panes = |doc: &Document| doc.problem(0).unwrap().page(1).unwrap().pane_count();
	let xml = |doc: &Document| {
		let saved = nspire_tns::Package::read(&doc.save().unwrap()).unwrap();
		saved
			.entries
			.iter()
			.find(|e| e.name == "Problem1.xml")
			.unwrap()
			.xml()
			.unwrap()
	};
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::AddPage {
		at: at(0).page_id(),
		app: None,
	})
	.unwrap();
	assert_eq!(xml(&doc).matches(EMPTY).count(), 1, "{}", xml(&doc));

	let mut doc = Document::open(&doc.save().unwrap()).unwrap();
	assert_eq!(panes(&doc), 0);
	let untouched = doc.save().unwrap();
	assert_eq!(Document::open(&untouched).unwrap().save().unwrap(), untouched);
	doc.apply(Edit::InsertApp {
		pane: at(0),
		app: NewApp::Calculator,
	})
	.unwrap();
	assert_eq!(panes(&doc), 1);
	assert!(!xml(&doc).contains("Placeholder"), "{}", xml(&doc));
	doc.apply(Edit::RemoveApp { pane: at(0) }).unwrap();
	assert_eq!(xml(&doc).matches(EMPTY).count(), 1);
	assert!(doc.saved_page(at(0).page_id()).unwrap().panes.is_empty());

	// Grouped with the page before it, the empty page leaves nothing behind.
	doc.apply(Edit::GroupPages {
		page: PageId { problem: 0, page: 0 },
	})
	.unwrap();
	assert!(!xml(&doc).contains("Placeholder"));
}

/// A page whose first place is free has TI's placeholder there: its application stays in the second one until the
/// layout has none, and a new application goes into the free place.
#[test]
fn applications_keep_their_places() {
	let page = PageId { problem: 0, page: 0 };
	let at = |pane| PaneId {
		problem: 0,
		page: 0,
		pane,
	};
	let xml = |doc: &Document| {
		let saved = nspire_tns::Package::read(&doc.save().unwrap()).unwrap();
		let problem = saved.entries.iter().find(|e| e.name == "Problem1.xml");
		problem.unwrap().xml().unwrap()
	};
	let state = |doc: &Document| {
		let doc = Document::open(&doc.save().unwrap()).unwrap();
		let g = doc.problem(0).unwrap().page(0).unwrap();
		(g.panes().map(|p| p.kind()).collect::<Vec<_>>(), g.places(g.layout()))
	};
	let insert = |pane, app| Edit::InsertApp { pane: at(pane), app };
	let layout = |layout| Edit::SetLayout { page, layout };
	let places = |places: &[usize]| Edit::SetPlaces {
		page,
		places: places.to_vec(),
	};
	assert_eq!(
		[0, 1, 2, 3, 6, 7, 8].map(|code| Layout { code, ..Layout::SINGLE }.slots()),
		[Some(1), Some(2), Some(2), Some(3), Some(3), Some(4), None]
	);

	let mut doc = Document::new(NewApp::Notes);
	doc.apply(layout(Layout::LEFT_RIGHT)).unwrap();
	doc.apply(places(&[1])).unwrap();
	let (free, notes) = (xml(&doc).find("\"TI.Placeholder\""), xml(&doc).find("\"TI.Notepad\""));
	assert!(free.is_some() && free < notes, "{}", xml(&doc));
	let right = Document::open(&doc.save().unwrap()).unwrap();
	assert_eq!(state(&right), (vec![AppKind::Notes], vec![1]));

	let mut doc = right.clone();
	doc.apply(insert(0, NewApp::Calculator)).unwrap();
	assert_eq!(state(&doc), (vec![AppKind::Calculator, AppKind::Notes], vec![0, 1]));
	assert!(!xml(&doc).contains("Placeholder"));

	// There is no third place.
	let mut doc = right.clone();
	doc.apply(insert(1, NewApp::Calculator)).unwrap();
	assert_eq!(state(&doc), (vec![AppKind::Notes, AppKind::Calculator], vec![0, 1]));

	let mut doc = right.clone();
	doc.apply(layout(Layout::TOP_BOTTOM)).unwrap();
	assert_eq!(state(&doc).1, [1]);
	doc.apply(Edit::AddPage {
		at: PageId { problem: 0, page: 1 },
		app: None,
	})
	.unwrap();
	doc.apply(Edit::GroupPages { page }).unwrap();
	assert_eq!(state(&doc).1, [1], "grouped with an empty page");
	doc.apply(layout(Layout::FOUR)).unwrap();
	doc.apply(insert(1, NewApp::Calculator)).unwrap();
	doc.apply(places(&[1, 3])).unwrap();
	assert_eq!(state(&doc), (vec![AppKind::Notes, AppKind::Calculator], vec![1, 3]));
	doc.apply(insert(1, NewApp::Graphs)).unwrap();
	let three = vec![AppKind::Notes, AppKind::Graphs, AppKind::Calculator];
	assert_eq!(state(&doc), (three, vec![1, 2, 3]));
	doc.apply(Edit::SwapApps { page, a: 0, b: 1 }).unwrap();
	doc.apply(Edit::RemoveApp { pane: at(1) }).unwrap();
	assert_eq!(state(&doc), (vec![AppKind::Graphs, AppKind::Calculator], vec![1, 3]));
	doc.undo().unwrap();
	doc.apply(Edit::RemoveApp { pane: at(2) }).unwrap();
	assert_eq!(state(&doc), (vec![AppKind::Graphs, AppKind::Notes], vec![1, 2]));
	for bad in [&[0][..], &[2, 1], &[1, 1], &[1, 4]] {
		assert!(doc.apply(places(bad)).is_err(), "{bad:?}");
	}
	doc.apply(layout(Layout::LEFT_RIGHT)).unwrap();
	assert_eq!(state(&doc).1, [0, 1]);
	assert!(!xml(&doc).contains("Placeholder"));
	doc.undo().unwrap();
	assert_eq!(state(&doc).1, [1, 2]);
}

#[test]
fn a_saved_file_never_comes_back_with_older_contents() {
	const NAME: &str = "A.BMP";
	let mut doc = Document::new(NewApp::Notes);
	let set = |doc: &mut Document, name: &str, byte: Option<u8>| {
		let edit = Edit::SetFile {
			name: name.into(),
			data: byte.map(|b| vec![b; 5000]),
		};
		doc.apply(edit).unwrap();
	};
	// The first byte of the file that a reader of the saved document finds; a second save writes the same bytes.
	let saved = |doc: &Document, name: &str| {
		let bytes = doc.save().unwrap();
		assert_eq!(doc.save().unwrap(), bytes);
		let file = Document::open(&bytes).unwrap().file(name).map(|f| f.data.clone());
		file.map(|d| {
			assert_eq!(d.len(), 5000);
			d[0]
		})
	};
	set(&mut doc, NAME, Some(1));
	assert_eq!(saved(&doc, NAME), Some(1));
	set(&mut doc, NAME, Some(2));
	assert_eq!(saved(&doc, NAME), Some(2));
	doc.undo();
	assert_eq!(saved(&doc, NAME), Some(1));
	doc.redo();
	assert_eq!(saved(&doc, NAME), Some(2));
	set(&mut doc, "B.BMP", Some(3));
	assert_eq!((saved(&doc, NAME), saved(&doc, "B.BMP")), (Some(2), Some(3)));
	set(&mut doc, NAME, None);
	assert_eq!((saved(&doc, NAME), saved(&doc, "B.BMP")), (None, Some(3)));
	set(&mut doc, NAME, Some(4));
	// A file of an opened document, changed there.
	let mut back = Document::open(&doc.save().unwrap()).unwrap();
	set(&mut back, NAME, Some(5));
	assert_eq!((saved(&back, NAME), saved(&back, "B.BMP")), (Some(5), Some(3)));
	assert_eq!(saved(&doc, NAME), Some(4));
}
