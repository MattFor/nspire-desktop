//! Fixes of wave 2 (2026-12-12), with the reviewer's proofs as regression tests.

#![allow(clippy::unwrap_used)]

use nspire_doc::apps::{App, CalculatorEdit, HistoryEntry};
use nspire_doc::{Document, Edit, NewApp, PaneId};

const P0: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// A Calculator document whose `Problem1.xml` is a plain deflated entry (method 8) with `xml` as its text.
fn plain_problem(edit: impl Fn(&str) -> String) -> Vec<u8> {
	let doc = Document::new(NewApp::Calculator);
	let mut pkg = nspire_tns::Package::read(&doc.save().unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
	let xml = edit(&e.xml().unwrap());
	*e = nspire_tns::RawEntry::new_file("Problem1.xml", xml.as_bytes()).unwrap();
	pkg.write().unwrap()
}

/// Free tag spacing in another tool's plain entry (two spaces before an attribute, a line break inside a tag) still
/// saves after an edit (defect row 86): the entry stays plain, where TIXC refused its own output.
#[test]
fn edited_problem_with_free_spacing_still_saves() {
	for (what, from, to) in [
		("two spaces", "<prob ", "<prob  "),
		("a line break", "<prob ", "<prob\n"),
	] {
		let bytes = plain_problem(|xml| xml.replacen(from, to, 1));
		let mut doc = Document::open(&bytes).unwrap();
		assert_eq!(
			doc.save().unwrap(),
			bytes,
			"{what}: an unedited document saves unchanged"
		);
		doc.apply(Edit::Calculator {
			pane: P0,
			edit: CalculatorEdit::Push(HistoryEntry::new("1+1", "2")),
		})
		.unwrap();
		let saved = doc.save();
		assert!(
			saved.is_ok(),
			"{what}: the edited document cannot be saved: {:?}",
			saved.err()
		);
		let back = Document::open(&saved.unwrap()).unwrap();
		match back.pane(P0).unwrap().app().unwrap() {
			App::Calculator(c) => assert_eq!(c.entries.len(), 1, "{what}"),
			other => panic!("{what}: {other:?}"),
		}
		let pkg = nspire_tns::Package::read(&back.save().unwrap()).unwrap();
		let e = pkg.entries.iter().find(|e| e.name == "Problem1.xml").unwrap();
		assert_eq!(e.method, nspire_tns::METHOD_DEFLATE, "{what}: the entry stays plain");
	}
}
