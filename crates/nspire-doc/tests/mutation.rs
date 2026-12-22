//! Hostile documents: a well-formed container whose XML was damaged on purpose (elements deleted, duplicated,
//! moved or renamed, values swapped for huge, negative or empty ones, also inside the nested r2dtotree of a Notes
//! page). Opening gives a document or an error, never a panic or a hang; every view a page shows reads without a
//! panic; edits on what opened undo to identical bytes.

// Helpers outside #[test] functions unwrap too.
#![allow(clippy::unwrap_used)]

mod common;
mod mutate;

use common::random_edit;
use nspire_doc::apps::{Inline, chem_box, chem_text};
use nspire_doc::{App, Document};
use proptest::prelude::*;

/// Every read a page's view does, and the Notes reads behind it.
fn read_all(doc: &Document) {
	let _ = doc.settings();
	let _ = doc.display_settings();
	let _ = doc.properties();
	for p in doc.problems() {
		let _ = p.name();
		let _ = p.variables();
		let _ = p.dependencies();
		for g in p.pages() {
			let _ = g.layout();
			for w in g.panes() {
				match w.app() {
					Ok(App::Notes(n)) => {
						let _ = n.plain_text();
						for para in n
							.paragraphs
							.iter()
							.chain(n.answer.iter().flat_map(|a| a.paragraphs.iter()))
						{
							let _ = para.plain_text();
							for i in &para.items {
								match i {
									Inline::Math(m) => {
										let _ = (m.expr(), m.error(), m.result(), m.full_result(), m.active());
										let one = nspire_math::parse("1").unwrap();
										let _ =
											(m.without_result(), m.with_result(&one, &one, true), m.with_text("y+1"));
									}
									Inline::Other(e) if chem_text(e).is_some() => {
										let _ = chem_box(Some(e), "CO\u{2082}");
									}
									_ => {}
								}
							}
						}
					}
					Ok(App::Graphs(g)) => {
						let _ = (&g.mode, &g.window, &g.objects, &g.images);
						for f in &g.functions {
							let _ = format!("{f:?}");
						}
					}
					Ok(App::Calculator(c)) => {
						let _ = c.entry_line_expr();
						for e in &c.entries {
							let _ = nspire_math::parse(&e.input);
							let _ = nspire_math::parse(&e.display);
							if let Some(t) = &e.output {
								let _ = nspire_math::r2d::from_xml(t);
							}
						}
					}
					_ => {}
				}
			}
		}
	}
}

/// Whether a page of `data` has no application: only there does saving add something, TI's placeholder.
fn has_bare_page(data: &[u8]) -> bool {
	let pkg = nspire_tns::Package::read(data).unwrap();
	pkg.entries.iter().filter(|e| e.name.starts_with("Problem")).any(|e| {
		let root = nspire_doc::xml::parse(&e.xml().unwrap()).unwrap().root;
		root.elements()
			.any(|c| c.local_name() == "card" && !c.elements().any(|w| w.local_name() == "wdgt"))
	})
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(256))]

	#[test]
	fn damaged_xml_never_panics(
		entry in any::<usize>(),
		ops in proptest::collection::vec((any::<u8>(), any::<usize>(), any::<usize>()), 1..6),
		edits in proptest::collection::vec((0u8..19, any::<u8>(), any::<u8>()), 0..6),
	) {
		let Some(data) = mutate::damaged(&mutate::seed(), entry, &ops) else { return Ok(()) };
		let Ok(mut doc) = Document::open(&data) else { return Ok(()) };
		let came = doc.save().unwrap();
		if has_bare_page(&data) {
			prop_assert!(!has_bare_page(&came), "each page has a placeholder");
			prop_assert_eq!(Document::open(&came).unwrap().save().unwrap(), came.clone(), "once is enough");
		} else {
			prop_assert_eq!(came.clone(), data, "an unedited damaged document saves as it came");
		}
		read_all(&doc);
		// Edits on what opened: each failed edit changes nothing, undo returns to the bytes that came.
		for (kind, a, b) in edits {
			match kind {
				17 => { doc.undo(); }
				18 => { doc.redo(); }
				_ => {
					let Some(edit) = random_edit(&doc, kind, a, b, "1+x") else { continue };
					let before = doc.save().unwrap();
					if doc.apply(edit).is_err() {
						prop_assert_eq!(doc.save().unwrap(), before, "a failed edit changed the document");
					}
				}
			}
			read_all(&doc);
		}
		while doc.redo().is_some() {}
		let last = doc.save().unwrap();
		while doc.undo().is_some() {}
		prop_assert_eq!(doc.save().unwrap(), came);
		while doc.redo().is_some() {}
		prop_assert_eq!(doc.save().unwrap(), last);
	}
}
