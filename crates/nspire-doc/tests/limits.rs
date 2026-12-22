//! What the app can store, it must be able to open again.

use nspire_doc::apps::{ImageRef, Inline, NotesEdit, Paragraph};
use nspire_doc::image::Image;
use nspire_doc::{Document, Edit, NewApp, PaneId};

/// Six 12-megapixel photos on a Notes page: whatever `save` accepts, `open` reads back.
#[test]
fn saved_photos_open_again() {
	const PANE: PaneId = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	let mut doc = Document::new(NewApp::Notes);
	let mut items = Vec::new();
	for i in 0..6u8 {
		let image = Image {
			width: 4000,
			height: 3000,
			rgba: [i * 40, 90, 200, 255].repeat(4000 * 3000),
		};
		let name = doc.next_image_name(&image).expect("name");
		items.push(Inline::Image(ImageRef::new(&name, 4000, 3000)));
		doc.apply(Edit::AddImage { image }).expect("image added");
		doc.apply(Edit::Notes {
			pane: PANE,
			edit: NotesEdit::SetParagraph {
				index: 0,
				paragraph: Paragraph::new(items.clone()),
			},
		})
		.expect("image shown");
		let Ok(bytes) = doc.save() else {
			continue;
		};
		if let Err(e) = Document::open(&bytes) {
			panic!(
				"{} photos were saved ({} bytes) and cannot be opened: {e}",
				i + 1,
				bytes.len()
			);
		}
	}
}

const FIRST: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Every character of the Basic Multilingual Plane and some beyond it, one per line between two letters.
fn lines() -> Vec<String> {
	(0u32..0x1_0000)
		.chain(0x1_F600..0x1_F640)
		.chain([0x10_FFFF, 0x1_FFFE])
		.filter_map(char::from_u32)
		.filter(|c| !matches!(c, '\n' | '\r'))
		.map(|c| format!("x{c}y"))
		.collect()
}

/// Applies `edit` to a copy with each chunk of lines, drops the lines the document refuses, and reads the rest back
/// from the saved file with `read`.
fn comes_back(
	what: &str,
	app: NewApp,
	edit: impl Fn(&[String]) -> Edit,
	read: impl Fn(&Document) -> Vec<String>,
) -> Vec<String> {
	let mut bad = Vec::new();
	let new = || Document::new(app.clone());
	for chunk in lines().chunks(512) {
		let kept: Vec<String> = if new().apply(edit(chunk)).is_ok() {
			chunk.to_vec()
		} else {
			let mut probe = new();
			chunk
				.iter()
				.filter(|l| probe.apply(edit(std::slice::from_ref(l))).is_ok())
				.cloned()
				.collect()
		};
		if kept.is_empty() {
			continue;
		}
		let mut doc = new();
		doc.apply(edit(&kept)).expect("lines that were taken one by one");
		let back = match doc.save().map(|b| Document::open(&b)) {
			Ok(Ok(d)) => read(&d),
			Ok(Err(e)) => {
				bad.push(format!("{what} {:?}..: saved, then not opened: {e}", kept[0]));
				continue;
			}
			Err(e) => {
				bad.push(format!("{what} {:?}..: taken, then not saved: {e}", kept[0]));
				continue;
			}
		};
		for (i, l) in kept.iter().enumerate() {
			if back.get(i) != Some(l) {
				bad.push(format!("{what} {l:?} came back as {:?}", back.get(i)));
			}
		}
	}
	bad
}

/// Whatever character a page takes, the saved document gives back.
#[test]
fn every_character_a_page_takes_comes_back() {
	use nspire_doc::apps::{App, CalculatorEdit, HistoryEntry, ProgramEdit, PythonEdit};
	use nspire_doc::sym::{VarKind, Variable};
	let app = |d: &Document| d.pane(FIRST).expect("pane").app().expect("app");
	let mut bad = comes_back(
		"python",
		NewApp::PythonEditor {
			name: "a".into(),
			source: String::new(),
		},
		|l| Edit::Python {
			pane: FIRST,
			edit: PythonEdit::SetSource(l.join("\n")),
		},
		|d| match app(d) {
			App::PythonEditor(p) => p.source.unwrap_or_default().lines().map(str::to_owned).collect(),
			_ => Vec::new(),
		},
	);
	bad.extend(comes_back(
		"program",
		NewApp::Program {
			name: "p".into(),
			kind: nspire_math::BlockKind::Prgm,
		},
		|l| Edit::Program {
			pane: FIRST,
			edit: ProgramEdit::SetBody {
				params: String::new(),
				body: l.to_vec(),
			},
		},
		|d| match app(d) {
			App::Program(p) => p.body,
			_ => Vec::new(),
		},
	));
	bad.extend(comes_back(
		"notes",
		NewApp::Notes,
		|l| Edit::Notes {
			pane: FIRST,
			edit: NotesEdit::SetParagraph {
				index: 0,
				paragraph: Paragraph::text(&l.join(" | ")),
			},
		},
		|d| match app(d) {
			App::Notes(n) => n.paragraphs[0].plain_text().split(" | ").map(str::to_owned).collect(),
			_ => Vec::new(),
		},
	));
	bad.extend(comes_back(
		"calculator",
		NewApp::Calculator,
		|l| Edit::Calculator {
			pane: FIRST,
			edit: CalculatorEdit::Push(HistoryEntry::new(&l.join("@@"), "1")),
		},
		|d| match app(d) {
			App::Calculator(c) => c.entries[0].input.split("@@").map(str::to_owned).collect(),
			_ => Vec::new(),
		},
	));
	bad.extend(comes_back(
		"string variable",
		NewApp::Notes,
		|l| Edit::SetVariable {
			problem: 0,
			variable: Variable::new("s", VarKind::String, &format!("\"{}\"", l.join("@@"))),
		},
		|d| {
			d.problem(0)
				.ok()
				.and_then(|p| p.variable("s"))
				.map(|v| v.value.trim_matches('"').split("@@").map(str::to_owned).collect())
				.unwrap_or_default()
		},
	));
	assert!(
		bad.is_empty(),
		"{} characters lost:\n{}",
		bad.len(),
		bad[..bad.len().min(40)].join("\n")
	);
}
