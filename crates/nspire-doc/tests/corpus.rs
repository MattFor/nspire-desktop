//! Real documents: every `.tns` below the folders in `NSPIRE_DOC_CORPUS` (a path list, searched recursively).
//!
//! The documents are TI's and users', so they stay out of the repository; without the variable the tests only
//! say they were skipped. For each document:
//!
//! - it opens, every pane's typed view reads, and saving it unedited gives back the file byte for byte;
//! - for every editable pane, a representative edit saves, reopens with the edit in place, leaves every other
//!   entry byte-identical and every other page and pane DOM-identical, and undoing it gives back the original
//!   bytes again;
//! - a sequence of structural edits (pages, problems, settings, variables) undone step by step returns to the
//!   original bytes;
//! - every paragraph written again keeps the look of its text.

use nspire_doc::apps::{
	CalculatorEdit, GraphsEdit, HistoryEntry, Inline, ListsEdit, LuaEdit, MAX_ROWS, MathBox, Notes, NotesEdit,
	Paragraph, ProgramEdit, PythonEdit, TextFormat, TextRun,
};
mod common;

use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{App, AppKind, Document, Edit, NewApp, PageId, PaneId};
use nspire_tns::Package;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn tns_files(dir: &Path, out: &mut Vec<PathBuf>) {
	let Ok(entries) = std::fs::read_dir(dir) else { return };
	let mut paths: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
	paths.sort();
	for p in paths {
		if p.is_dir() {
			tns_files(&p, out);
		} else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("tns")) {
			out.push(p);
		}
	}
}

fn corpus() -> Option<Vec<(String, Vec<u8>)>> {
	let Some(dirs) = std::env::var_os("NSPIRE_DOC_CORPUS") else {
		eprintln!("skipped: set NSPIRE_DOC_CORPUS to folders of .tns documents");
		return None;
	};
	let mut files = Vec::new();
	for d in std::env::split_paths(&dirs) {
		tns_files(&d, &mut files);
	}
	assert!(!files.is_empty(), "NSPIRE_DOC_CORPUS holds no .tns documents");
	Some(
		files
			.into_iter()
			.map(|p| (p.display().to_string(), std::fs::read(&p).expect("readable document")))
			.collect(),
	)
}

/// Entry name → stored entry, for byte-level comparison.
fn entries(data: &[u8]) -> BTreeMap<String, nspire_tns::RawEntry> {
	Package::read(data)
		.expect("readable package")
		.entries
		.into_iter()
		.map(|e| (e.name.clone(), e))
		.collect()
}

/// The XML of every card of every problem, and of every pane, for DOM-level comparison.
fn cards(doc: &Document) -> Vec<Vec<(String, Vec<String>)>> {
	doc.problems()
		.map(|p| {
			p.pages()
				.map(|g| (g.element().to_xml(), g.panes().map(|w| w.element().to_xml()).collect()))
				.collect()
		})
		.collect()
}

/// A representative edit for a pane, and a check that the reopened document holds it.
type Check = Box<dyn Fn(&Document) -> Result<(), String>>;

fn edit_for(doc: &Document, id: PaneId) -> Option<(Edit, Vec<String>, Check)> {
	let pane = doc.pane(id).ok()?;
	let app = pane.app().ok()?;
	let problem_entry = format!("Problem{}.xml", id.problem + 1);
	let app_of = move |d: &Document| d.pane(id).and_then(|p| p.app()).map_err(|e| e.to_string());
	match app {
		App::Notes(n) if !n.legacy => {
			let count = n.paragraphs.len();
			let before = n.paragraphs.clone();
			let para = Paragraph::new(vec![
				Inline::Text(TextRun {
					text: "Edited by nspire-doc: zażółć ∑ <&> ".into(),
					format: None,
				}),
				Inline::Math(MathBox::from_text("x^2+1")),
			]);
			let edit = Edit::Notes {
				pane: id,
				edit: NotesEdit::InsertParagraph {
					index: count,
					paragraph: para,
				},
			};
			let check: Check = Box::new(move |d| match app_of(d)? {
				App::Notes(n) if n.paragraphs.len() == count + 1 && n.paragraphs[..count] == before[..] => {
					let text = n.paragraphs[count].plain_text();
					(text == "Edited by nspire-doc: zażółć ∑ <&> x^2+1")
						.then_some(())
						.ok_or(format!("paragraph reads back as {text:?}"))
				}
				_ => Err("Notes paragraphs not as edited".into()),
			});
			Some((edit, vec![problem_entry], check))
		}
		App::Lists(s) => {
			// A whole row above row 1: every cell moves down one row.
			let want: Vec<Vec<(u32, String)>> = s
				.columns
				.iter()
				.map(|c| {
					c.cells
						.iter()
						.filter(|x| x.row < MAX_ROWS)
						.map(|x| (x.row + 1, x.data.clone()))
						.collect()
				})
				.collect();
			let edit = Edit::Lists {
				pane: id,
				edit: ListsEdit::InsertRows {
					column: None,
					at: 1,
					count: 1,
				},
			};
			let check: Check = Box::new(move |d| match app_of(d)? {
				App::Lists(s) => {
					let have: Vec<Vec<(u32, String)>> = s
						.columns
						.iter()
						.map(|c| c.cells.iter().map(|x| (x.row, x.data.clone())).collect())
						.collect();
					(have == want)
						.then_some(())
						.ok_or_else(|| format!("cells after a row insert: {have:?}"))
				}
				_ => Err("not a Lists page".into()),
			});
			Some((edit, vec![problem_entry], check))
		}
		App::Calculator(c) => {
			let n = c.entries.len();
			let edit = Edit::Calculator {
				pane: id,
				edit: CalculatorEdit::Push(HistoryEntry::new("2+3", "5").with_full("5")),
			};
			let check: Check = Box::new(move |d| match app_of(d)? {
				App::Calculator(c) if c.entries.len() == n + 1 && c.entries[n].display == "5" => Ok(()),
				_ => Err("history entry missing".into()),
			});
			Some((edit, vec![problem_entry], check))
		}
		App::PythonEditor(py) => {
			let source = format!("{}\n# edited by nspire-doc\n", py.source.clone().unwrap_or_default());
			let want = source.replace("\r\n", "\n");
			let edit = Edit::Python {
				pane: id,
				edit: PythonEdit::SetSource(source),
			};
			let changed = vec![problem_entry, py.name.clone(), format!("{}t", py.name)];
			let check: Check = Box::new(move |d| match app_of(d)? {
				App::PythonEditor(p) if p.source.as_deref() == Some(want.as_str()) && p.dirf == 0 => Ok(()),
				_ => Err("Python source not as edited".into()),
			});
			Some((edit, changed, check))
		}
		App::Program(p) => {
			let mut body = p.body.clone();
			body.push("Disp \"edited\"".into());
			let edit = Edit::Program {
				pane: id,
				edit: ProgramEdit::SetBody {
					params: p.params.clone(),
					body: body.clone(),
				},
			};
			let name = p.name.clone();
			let check: Check = Box::new(move |d| match app_of(d)? {
				App::Program(q) if q.body == body && q.dirty => {
					let var = d.problem(id.problem).ok().and_then(|pr| pr.variable(&name));
					// Not stored yet: the variable keeps its old definition.
					match var.and_then(|v| v.body_lines()) {
						Some(lines) if lines == body => Err("stored before Store".into()),
						_ => Ok(()),
					}
				}
				_ => Err("program body not as edited".into()),
			});
			Some((edit, vec![problem_entry], check))
		}
		App::Lua(l) => {
			let source = format!("{}\n-- edited by nspire-doc ]]> <&>\n", l.source);
			let want = source.replace("\r\n", "\n").replace('\r', "\n");
			let edit = Edit::Lua {
				pane: id,
				edit: LuaEdit::SetSource(source),
			};
			let check: Check = Box::new(move |d| match app_of(d)? {
				App::Lua(l) if l.source == want => Ok(()),
				_ => Err("Lua source not as edited".into()),
			});
			Some((edit, vec![problem_entry], check))
		}
		App::Graphs(g) if g.window.is_some() => {
			let n = g.functions.len();
			let edit = Edit::Graphs {
				pane: id,
				edit: GraphsEdit::SetFunction {
					name: "f99".into(),
					expr: nspire_math::parse("x^2/4-1").expect("parses"),
				},
			};
			let check: Check = Box::new(move |d| match app_of(d)? {
				App::Graphs(g) if g.functions.len() == n + 1 && g.functions[n].expr == "((x^(2))/(4))-1" => {
					let var = d.problem(id.problem).ok().and_then(|p| p.variable("f99"));
					(var.map(|v| v.value) == Some("x^2/4-1".into()))
						.then_some(())
						.ok_or("f99 not stored as a variable".into())
				}
				_ => Err("graph f99 missing".into()),
			});
			Some((edit, vec![problem_entry], check))
		}
		_ => None,
	}
}

#[test]
fn corpus_round_trips_and_edits() {
	let Some(docs) = corpus() else { return };
	let mut failures = Vec::new();
	let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
	let mut edited: BTreeMap<String, usize> = BTreeMap::new();
	let (mut identical, mut opened) = (0, 0);
	for (name, data) in &docs {
		let doc = match Document::open(data) {
			Ok(d) => d,
			Err(e) => {
				failures.push(format!("{name}: does not open: {e}"));
				continue;
			}
		};
		opened += 1;
		match doc.save() {
			Ok(out) if &out == data => identical += 1,
			Ok(_) => failures.push(format!("{name}: unedited save differs")),
			Err(e) => failures.push(format!("{name}: unedited save fails: {e}")),
		}
		let original_cards = cards(&doc);
		let original_entries = entries(data);
		let panes: Vec<PaneId> = doc
			.problems()
			.flat_map(|p| {
				p.pages()
					.flat_map(|g| g.panes().map(|w| w.id()).collect::<Vec<_>>())
					.collect::<Vec<_>>()
			})
			.collect();
		for &id in &panes {
			let pane = doc.pane(id).expect("listed pane");
			*kinds.entry(format!("{:?}", pane.kind())).or_default() += 1;
			if let Err(e) = pane.app() {
				failures.push(format!("{name}: pane {id:?} ({:?}) does not read: {e}", pane.kind()));
			}
			// Select Application, Copy, then Paste on the empty page of a new document: the application arrives unchanged.
			let first = PaneId {
				problem: 0,
				page: 0,
				pane: 0,
			};
			let mut other = Document::empty();
			let pasted = doc
				.copy_app(id)
				.and_then(|app| other.apply(Edit::PasteApp { pane: first, app }))
				.and_then(|_| other.save())
				.and_then(|out| Document::open(&out));
			match pasted {
				Ok(back) if back.pane(first).is_ok_and(|w| w.element() == pane.element()) => {}
				Ok(_) => failures.push(format!("{name}: pane {id:?} ({:?}) pastes changed", pane.kind())),
				Err(e) => failures.push(format!(
					"{name}: pane {id:?} ({:?}) does not copy and paste: {e}",
					pane.kind()
				)),
			}
			let Some((edit, changed, check)) = edit_for(&doc, id) else {
				continue;
			};
			let label = format!("{name}: {:?} {id:?}", pane.kind());
			let mut d = doc.clone();
			if let Err(e) = d.apply(edit.clone()) {
				failures.push(format!("{label}: edit refused: {e}"));
				continue;
			}
			let out = match d.save() {
				Ok(o) => o,
				Err(e) => {
					failures.push(format!("{label}: save fails: {e}"));
					continue;
				}
			};
			let back = match Document::open(&out) {
				Ok(b) => b,
				Err(e) => {
					failures.push(format!("{label}: edited document does not open: {e}"));
					continue;
				}
			};
			if let Err(e) = check(&back) {
				failures.push(format!("{label}: {e}"));
			}
			if back.save().ok().as_deref() != Some(&out[..]) {
				failures.push(format!("{label}: reopened edited document does not save identically"));
			}
			for (entry, raw) in entries(&out) {
				if !changed.contains(&entry) && original_entries.get(&entry) != Some(&raw) {
					failures.push(format!("{label}: entry {entry} changed"));
				}
			}
			let after = cards(&back);
			for (p, (old, new)) in original_cards.iter().zip(&after).enumerate() {
				for (g, (o, n)) in old.iter().zip(new).enumerate() {
					let same_page = p == id.problem && g == id.page;
					if !same_page && o != n {
						failures.push(format!("{label}: page {}.{} changed", p + 1, g + 1));
					}
					if same_page {
						for (k, (ow, nw)) in o.1.iter().zip(&n.1).enumerate() {
							if k != id.pane && ow != nw {
								failures.push(format!("{label}: another pane on the page changed"));
							}
						}
					}
				}
			}
			d.undo();
			if d.save().ok().as_deref() != Some(&data[..]) {
				failures.push(format!("{label}: undo does not restore the original bytes"));
			}
			d.redo();
			if d.save().ok().as_deref() != Some(&out[..]) {
				failures.push(format!("{label}: redo does not restore the edited bytes"));
			}
			*edited.entry(format!("{:?}", pane.kind())).or_default() += 1;
		}
		if let Some(dir) = std::env::var_os("NSPIRE_DOC_SAMPLES_OUT") {
			write_edited(Path::new(&dir), name, &doc, &panes);
		}
		if let Err(e) = structural_edits(&doc, data) {
			failures.push(format!("{name}: {e}"));
		}
	}
	eprintln!(
		"{opened}/{} documents open; {identical} save back byte-identical\npanes read: {kinds:?}\nedited and verified: {edited:?}",
		docs.len()
	);
	assert!(failures.is_empty(), "{failures:#?}");
}

/// Each character of a Notes page with its look; what is no text with none.
fn looks(notes: &Notes) -> Vec<Vec<(char, Option<TextFormat>)>> {
	let line = |p: &Paragraph| {
		p.items
			.iter()
			.flat_map(|i| match i {
				Inline::Text(r) => {
					let look = Some(notes.format_of(r.format));
					r.text.chars().map(|c| (c, look)).collect()
				}
				Inline::Math(m) => m.text().chars().map(|c| (c, None)).collect(),
				_ => vec![('\0', None)],
			})
			.collect()
	};
	notes.paragraphs.iter().map(line).collect()
}

/// A paragraph of a Notes page that is written again keeps the look of each word, and so does the rest of the page.
#[test]
fn corpus_notes_keep_their_looks() {
	let Some(docs) = corpus() else { return };
	let mut failures = Vec::new();
	let mut written = 0;
	for (name, data) in &docs {
		let Ok(mut doc) = Document::open(data) else { continue };
		let own = doc.save().ok();
		let panes = |g| nspire_doc::PageRef::panes(&g).map(|w| w.id()).collect::<Vec<_>>();
		let panes: Vec<_> = doc
			.problems()
			.flat_map(|p| p.pages().flat_map(panes).collect::<Vec<_>>())
			.collect();
		for pane in panes {
			let notes = |d: &Document| match d.pane(pane).and_then(|p| p.app()) {
				Ok(App::Notes(n)) if !n.legacy => Some(n),
				_ => None,
			};
			let Some(before) = notes(&doc) else { continue };
			let edit = |answer: bool, n: &Notes| -> Vec<Edit> {
				let of = |(index, p): (usize, &Paragraph)| {
					let paragraph = Paragraph::new(p.items.clone());
					let edit = NotesEdit::SetParagraph { index, paragraph };
					let edit = if answer {
						NotesEdit::Answer(Box::new(edit))
					} else {
						edit
					};
					Edit::Notes { pane, edit }
				};
				n.paragraphs.iter().enumerate().map(of).collect()
			};
			let mut edits = edit(false, &before);
			edits.extend(before.answer.iter().flat_map(|a| edit(true, a)));
			written += edits.len();
			if let Err(e) = doc.apply_all(edits) {
				failures.push(format!("{name} {pane:?}: {e}"));
			}
			let same = doc
				.save()
				.ok()
				.and_then(|s| Document::open(&s).ok())
				.and_then(|d| notes(&d))
				.is_some_and(|after| {
					looks(&after) == looks(&before)
						&& after.answer.as_deref().map(looks) == before.answer.as_deref().map(looks)
				});
			if !same {
				failures.push(format!("{name} {pane:?}: the text looks different"));
			}
		}
		while doc.undo().is_some() {}
		if doc.save().ok() != own {
			failures.push(format!("{name}: Undo leaves another document"));
		}
	}
	eprintln!("{written} paragraphs written again");
	assert!(failures.is_empty(), "{failures:#?}");
}

/// Structural edits, each undone in reverse order, must return to the original bytes; all of them must save and
/// reopen with the expected shape.
fn structural_edits(doc: &Document, data: &[u8]) -> Result<(), String> {
	let mut d = doc.clone();
	let problems = d.problem_count();
	let pages = d.problem(0).map_err(|e| e.to_string())?.page_count();
	let steps = [
		Edit::AddPage {
			at: PageId {
				problem: 0,
				page: pages,
			},
			app: Some(NewApp::Calculator),
		},
		Edit::AddPage {
			at: PageId { problem: 0, page: 0 },
			app: Some(NewApp::Notes),
		},
		Edit::MovePage {
			page: PageId { problem: 0, page: 0 },
			to: PageId {
				problem: 0,
				page: pages + 1,
			},
		},
		Edit::AddProblem {
			at: problems,
			app: Some(NewApp::PythonEditor {
				name: "nspire_doc_probe".into(),
				source: "print(1)\n".into(),
			}),
		},
		Edit::SetVariable {
			problem: 0,
			variable: Variable::new("zzdocprobe", VarKind::List, "{1,2,3}"),
		},
		Edit::SetSetting {
			name: "ddig".into(),
			value: "13".into(),
		},
		Edit::RenameProblem {
			problem: 0,
			name: "Renamed".into(),
		},
		Edit::DeletePage {
			page: PageId {
				problem: 0,
				page: pages + 1,
			},
		},
	];
	let n = steps.len();
	for e in steps {
		d.apply(e.clone())
			.map_err(|err| format!("structural edit {e:?} refused: {err}"))?;
	}
	let out = d.save().map_err(|e| e.to_string())?;
	let back = Document::open(&out).map_err(|e| format!("structurally edited document does not open: {e}"))?;
	let p0 = back.problem(0).map_err(|e| e.to_string())?;
	if back.problem_count() != problems + 1 || p0.page_count() != pages + 1 || p0.name() != "Renamed" {
		return Err("structural edits not as expected after reopening".into());
	}
	if p0.variable("ZZDOCPROBE").is_none() || back.setting("ddig").as_deref() != Some("13") {
		return Err("variable or setting missing after reopening".into());
	}
	let last = back
		.problem(problems)
		.map_err(|e| e.to_string())?
		.page(0)
		.map_err(|e| e.to_string())?;
	if last.kind() != Some(AppKind::PythonEditor) || back.file("nspire_doc_probe.py").is_none() {
		return Err("new problem's Python page missing".into());
	}
	if back.document_xml().child("nps").map(|e| e.text()) != Some((problems + 1).to_string()) {
		return Err("nps not updated".into());
	}
	// An edit that changes nothing (a setting already at that value) records no step.
	let mut undone = 0;
	while d.undo().is_some() {
		undone += 1;
	}
	if undone == 0 || undone > n {
		return Err(format!("{undone} undo steps for {n} edits"));
	}
	if d.save().ok().as_deref() != Some(data) {
		return Err("undoing the structural edits does not restore the original bytes".into());
	}
	Ok(())
}

/// Every Program Editor page: storing an edited body writes `pe:laststoredexpr` and the variable, keeping its
/// library flags; the reopened document holds both.
#[test]
fn corpus_programs_store() {
	let Some(docs) = corpus() else { return };
	let mut failures = Vec::new();
	let mut stored = 0;
	for (name, data) in &docs {
		let Ok(doc) = Document::open(data) else { continue };
		for id in common::panes_of(&doc, &AppKind::ProgramEditor) {
			let App::Program(p) = doc.pane(id).and_then(|p| p.app()).expect("program view") else {
				continue;
			};
			let flags = doc
				.problem(id.problem)
				.ok()
				.and_then(|pr| pr.variable(&p.name))
				.map(|v| v.flags);
			let mut body = p.body.clone();
			body.insert(0, "©stored by nspire-doc".into());
			let mut d = doc.clone();
			let edits = [
				ProgramEdit::SetBody {
					params: p.params.clone(),
					body: body.clone(),
				},
				ProgramEdit::Store,
			];
			for edit in edits {
				if let Err(e) = d.apply(Edit::Program { pane: id, edit }) {
					failures.push(format!("{name}: {id:?}: {e}"));
				}
			}
			let Ok(back) = d
				.save()
				.map_err(|e| e.to_string())
				.and_then(|b| Document::open(&b).map_err(|e| e.to_string()))
			else {
				failures.push(format!("{name}: {id:?}: stored document does not reopen"));
				continue;
			};
			let var = back.problem(id.problem).ok().and_then(|pr| pr.variable(&p.name));
			let ok = matches!(back.pane(id).and_then(|w| w.app()), Ok(App::Program(q)) if !q.dirty
				&& q.stored.as_deref().is_some_and(|s| s.contains("\r:©stored by nspire-doc\r:")))
				&& var.as_ref().and_then(|v| v.body_lines()).as_deref() == Some(&body[..])
				&& var.as_ref().map(|v| v.flags) == Some(nspire_doc::sym::with_access(flags.unwrap_or(0), p.access));
			if !ok {
				failures.push(format!("{name}: {id:?}: store not as expected ({var:?})"));
			}
			stored += 1;
		}
	}
	eprintln!("{stored} programs stored and verified");
	assert!(failures.is_empty(), "{failures:#?}");
}

/// Seeded random edit sequences on every document: each state saves and reopens identically, and undoing
/// everything returns the original bytes.
#[test]
fn corpus_random_edits_undo_to_original() {
	let Some(docs) = corpus() else { return };
	let mut failures = Vec::new();
	let texts = ["", "x+1", "<&>\"'", "zażółć ∑", "1/(3.)", "\u{1}"];
	let mut applied = 0;
	for (name, data) in &docs {
		let Ok(doc) = Document::open(data) else { continue };
		for seed in 1..=3u64 {
			let mut d = doc.clone();
			let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
			let mut next = || {
				x ^= x << 13;
				x ^= x >> 7;
				x ^= x << 17;
				x
			};
			for _ in 0..30 {
				let r = next();
				let (kind, a, b) = (r as u8 % 17, (r >> 8) as u8, (r >> 16) as u8);
				let text = texts[(r >> 24) as usize % texts.len()];
				let Some(edit) = common::random_edit(&d, kind, a, b, text) else {
					continue;
				};
				if d.apply(edit).is_ok() {
					applied += 1;
				}
			}
			let out = match d.save() {
				Ok(o) => o,
				Err(e) => {
					failures.push(format!("{name} seed {seed}: save fails: {e}"));
					continue;
				}
			};
			match Document::open(&out) {
				Ok(back) if back.save().ok().as_deref() == Some(&out[..]) => {}
				Ok(_) => failures.push(format!("{name} seed {seed}: reopened document saves differently")),
				Err(e) => failures.push(format!("{name} seed {seed}: edited document does not open: {e}")),
			}
			while d.undo().is_some() {}
			if d.save().ok().as_deref() != Some(&data[..]) {
				failures.push(format!(
					"{name} seed {seed}: undoing everything does not restore the original bytes"
				));
			}
		}
	}
	eprintln!("{applied} random edits applied and undone");
	assert!(failures.is_empty(), "{failures:#?}");
}

/// Writes the document with every representative edit applied to `dir` (for opening in TI's software).
fn write_edited(dir: &Path, name: &str, doc: &Document, panes: &[PaneId]) {
	let mut d = doc.clone();
	for &id in panes {
		if let Some((edit, _, _)) = edit_for(&d, id) {
			d.apply(edit).expect("edit applies");
		}
		if let Ok(App::Program(_)) = d.pane(id).and_then(|p| p.app()) {
			d.apply(Edit::Program {
				pane: id,
				edit: ProgramEdit::Store,
			})
			.expect("store applies");
		}
	}
	let stem = Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or("doc");
	std::fs::create_dir_all(dir).expect("output folder");
	std::fs::write(dir.join(format!("ed-{stem}.tns")), d.save().expect("save")).expect("write");
}
