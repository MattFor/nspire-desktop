//! Edits on documents from other tools and on hostile pages: the user's work saves, reopens and undoes.

#![allow(clippy::unwrap_used)]

use nspire_doc::apps::{App, CalculatorEdit, GraphsEdit, HistoryEntry, ImageRef, Inline, NotesEdit, Paragraph};
use nspire_doc::image::Image;
use nspire_doc::xml::Element;
use nspire_doc::{Document, Edit, NewApp, PageId, PaneId};

const P0: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn inputs(doc: &Document) -> Vec<String> {
	match doc.pane(P0).unwrap().app().unwrap() {
		App::Calculator(c) => c.entries.iter().map(|e| e.input.clone()).collect(),
		other => panic!("{other:?}"),
	}
}

fn push(doc: &mut Document, text: &str) {
	doc.apply(Edit::Calculator {
		pane: P0,
		edit: CalculatorEdit::Push(HistoryEntry::new(text, "2")),
	})
	.unwrap();
}

/// A plain (method 8) `Problem1.xml` that TIXC cannot carry: edited, saved, reopened, edited and saved again, every
/// entry is there; undo of the second edit gives back the first save byte for byte.
#[test]
fn plain_entry_edits_again_after_reopen() {
	for (what, from, to) in [
		("two spaces", "<prob ", "<prob  "),
		("a line break", "<prob ", "<prob\n"),
		("single quotes", "ver=\"1.0\"", "ver='1.0'"),
	] {
		let doc = Document::new(NewApp::Calculator);
		let mut pkg = nspire_tns::Package::read(&doc.save().unwrap()).unwrap();
		let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
		let xml = e.xml().unwrap();
		assert!(xml.contains(from), "{what}: {xml}");
		*e = nspire_tns::RawEntry::new_file("Problem1.xml", xml.replacen(from, to, 1).as_bytes()).unwrap();
		let bytes = pkg.write().unwrap();

		let mut doc = Document::open(&bytes).unwrap();
		push(&mut doc, "1+1");
		let first = doc.save().unwrap_or_else(|e| panic!("{what}: first save: {e}"));
		let mut doc = Document::open(&first).unwrap_or_else(|e| panic!("{what}: reopen: {e}"));
		assert_eq!(inputs(&doc), ["1+1"], "{what}");
		doc.begin("second");
		push(&mut doc, "2+2");
		doc.commit();
		let second = doc.save().unwrap_or_else(|e| panic!("{what}: second save: {e}"));
		let back = Document::open(&second).unwrap_or_else(|e| panic!("{what}: second reopen: {e}"));
		assert_eq!(inputs(&back), ["1+1", "2+2"], "{what}");
		assert!(doc.undo().is_some(), "{what}: undo");
		assert_eq!(doc.save().unwrap(), first, "{what}: undo gives back the first save");
	}
}

fn image(shade: u8) -> Image {
	Image {
		width: 4,
		height: 4,
		rgba: (0..16).flat_map(|_| [shade, 0, 0, 255]).collect(),
	}
}

/// A Notes document whose page shows `img` under the attachment name `name`.
fn notes_with(name: &str, img: &Image) -> Document {
	let mut doc = Document::new(NewApp::Notes);
	doc.apply(Edit::SetFile {
		name: name.into(),
		data: Some(img.to_bmp().unwrap()),
	})
	.unwrap();
	doc.apply(Edit::Notes {
		pane: P0,
		edit: NotesEdit::SetParagraph {
			index: 0,
			paragraph: Paragraph::new(vec![Inline::Image(ImageRef::new(name, 4, 4))]),
		},
	})
	.unwrap();
	doc
}

/// A page pasted from another document that names a different image under a name this document already uses is
/// refused whole: neither picture changes.
#[test]
fn paste_with_a_clashing_image_name_keeps_both_pictures() {
	let name = "0123456789ABCDEF0123456789ABCDEF.BMP";
	let (red, blue) = (image(200), image(10));
	let from = notes_with(name, &red);
	let mut to = notes_with(name, &blue);
	let before = to.save().unwrap();
	let clip = from.copy_page(PageId { problem: 0, page: 0 }).unwrap();
	let r = to.apply(Edit::PastePage {
		at: PageId { problem: 0, page: 1 },
		page: clip,
	});
	let after = to.save().unwrap();
	let shown = to.file(name).map(|f| f.data.clone());
	assert!(
		r.is_err() && after == before || shown == Some(blue.to_bmp().unwrap()) && r.is_ok(),
		"paste: {r:?}; the target's picture is now {}",
		if shown == Some(red.to_bmp().unwrap()) {
			"the pasted one"
		} else {
			"kept"
		}
	);
}

fn count(e: &Element, local: &str) -> usize {
	usize::from(e.local_name() == local) + e.elements().map(|c| count(c, local)).sum::<usize>()
}

fn corpus(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
	let Ok(entries) = std::fs::read_dir(dir) else { return };
	for p in entries.filter_map(|e| e.ok().map(|e| e.path())) {
		if p.is_dir() {
			corpus(&p, out);
		} else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("tns")) {
			out.push(p);
		}
	}
}

/// Actions ▸ Delete all on every Graphs page of the corpus (`NSPIRE_DOC_CORPUS`) keeps the page's axes, grid and
/// window, and the document saves and opens again.
#[test]
fn graphs_delete_all_keeps_the_page_of_every_corpus_document() {
	let Some(dirs) = std::env::var_os("NSPIRE_DOC_CORPUS") else {
		eprintln!("skipped: set NSPIRE_DOC_CORPUS");
		return;
	};
	let mut files = Vec::new();
	for d in std::env::split_paths(&dirs) {
		corpus(&d, &mut files);
	}
	let (mut pages, mut bad) = (0, Vec::new());
	for f in files {
		let Ok(doc) = Document::open(&std::fs::read(&f).unwrap()) else {
			continue;
		};
		let panes: Vec<PaneId> = doc
			.problems()
			.flat_map(|p| p.pages().collect::<Vec<_>>())
			.flat_map(|p| p.panes().collect::<Vec<_>>())
			.filter(|p| matches!(p.app(), Ok(App::Graphs(g)) if !matches!(g.mode.as_deref(), Some("2" | "0"))))
			.map(|p| p.id())
			.collect();
		for pane in panes {
			pages += 1;
			let mut d = Document::open(&std::fs::read(&f).unwrap()).unwrap();
			let kinds = ["axes_system", "grid", "window", "axisval", "axistic"];
			let before = kinds.map(|k| count(d.pane(pane).unwrap().element(), k));
			let r = d.apply(Edit::Graphs {
				pane,
				edit: GraphsEdit::DeleteAll,
			});
			let after = kinds.map(|k| count(d.pane(pane).unwrap().element(), k));
			let reopened = d
				.save()
				.map_err(|e| e.to_string())
				.and_then(|b| Document::open(&b).map_err(|e| e.to_string()));
			if r.is_err() || before != after || reopened.is_err() {
				bad.push(format!(
					"{} {pane:?}: {r:?}, {kinds:?} {before:?} -> {after:?}, reopen {:?}",
					f.display(),
					reopened.err()
				));
			}
		}
	}
	eprintln!("{pages} Graphs pages");
	assert!(bad.is_empty(), "Delete all lost page objects:\n{}", bad.join("\n"));
}

/// A Lists & Spreadsheet page from another tool with columns A to C only (7 in C1, 8 in A1): Insert Column at A
/// and Delete Column at A keep every other column's data, undo gives back the bytes, and the edit saves and reopens.
#[test]
fn lists_column_edits_on_a_short_page_keep_data() {
	use nspire_doc::apps::{Cell, ListsEdit};
	let mut doc = Document::new(NewApp::Lists);
	for (column, v) in [(2, "7"), (0, "8")] {
		let cell = Cell {
			row: 1,
			formula: v.into(),
			data: v.into(),
		};
		doc.apply(Edit::Lists {
			pane: P0,
			edit: ListsEdit::SetCell { column, cell },
		})
		.unwrap();
	}
	let mut pkg = nspire_tns::Package::read(&doc.save().unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
	let xml = e.xml().unwrap();
	let starts: Vec<usize> = xml
		.match_indices("column type=")
		.map(|(i, _)| xml[..i].rfind('<').unwrap())
		.collect();
	let end = starts[3] + xml[starts[3]..].find("</tb:columns>").unwrap();
	let cut = format!("{}{}", &xml[..starts[3]], &xml[end..]);
	e.set_xml(&cut, None).unwrap();
	let bytes = pkg.write().unwrap();
	let data = |doc: &Document| match doc.pane(P0).unwrap().app().unwrap() {
		App::Lists(s) => s
			.columns
			.iter()
			.map(|c| c.cells.iter().map(|x| x.data.clone()).collect::<Vec<_>>().join(","))
			.collect::<Vec<_>>(),
		other => panic!("{other:?}"),
	};
	for (edit, want) in [
		(ListsEdit::InsertColumn { at: 0 }, vec!["", "8", "", "7"]),
		(ListsEdit::DeleteColumn { at: 0 }, vec!["", "7"]),
	] {
		let mut doc = Document::open(&bytes).unwrap();
		assert_eq!(data(&doc), ["8", "", "7"]);
		doc.begin("column");
		doc.apply(Edit::Lists {
			pane: P0,
			edit: edit.clone(),
		})
		.unwrap();
		doc.commit();
		assert_eq!(data(&doc), want, "{edit:?}");
		let back = Document::open(&doc.save().unwrap()).unwrap();
		assert_eq!(data(&back), want, "{edit:?} reopened");
		doc.undo().unwrap();
		assert_eq!(doc.save().unwrap(), bytes, "{edit:?} undone");
	}
}

/// Numbers a document can hand to the display formatter: the ends of f64, subnormals, infinities and NaN.
#[test]
fn hostile_numbers_format_without_panic() {
	let settings = nspire_math::format::DisplaySettings::default();
	let mut bad = Vec::new();
	for v in [
		f64::MAX,
		-f64::MAX,
		f64::MIN_POSITIVE,
		5e-324,
		-5e-324,
		4.4e-323,
		1e-310,
		f64::INFINITY,
		f64::NEG_INFINITY,
		f64::NAN,
		-0.0,
		1e308 * 10.0 - 1e308,
		9.999_999_999_999_999e307,
	] {
		if std::panic::catch_unwind(|| nspire_math::to_linear(&nspire_math::format::format_float(v, &settings)))
			.is_err()
		{
			bad.push(v);
		}
	}
	assert!(bad.is_empty(), "format_float panics on {bad:?}");
}

/// TI's own split-screen tables (`_study` graphs s5 and s7): a Graphs edit that leaves the graphs as they are, here
/// the grid set to what it is, leaves the table's XML as TI wrote it.
#[test]
fn ti_tables_survive_an_edit_that_keeps_the_graphs() {
	let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../_study/graphs");
	let mut seen = 0;
	for f in ["s5/docs/out-table.tns", "s7/docs/graphs-table.tns"] {
		let Ok(bytes) = std::fs::read(root.join(f)) else {
			eprintln!("skipped {f}");
			continue;
		};
		let mut doc = Document::open(&bytes).unwrap();
		let panes: Vec<(PaneId, bool)> = doc
			.problems()
			.flat_map(|p| p.pages().collect::<Vec<_>>())
			.flat_map(|p| p.panes().collect::<Vec<_>>())
			.map(|p| (p.id(), nspire_doc::apps::function_table(p.element()).is_some()))
			.collect();
		let Some(&(table, _)) = panes.iter().find(|(_, t)| *t) else {
			panic!("{f}: no table");
		};
		let graphs = panes
			.iter()
			.map(|(p, _)| *p)
			.find(|p| p.problem == table.problem && p.page == table.page && *p != table)
			.unwrap();
		let grid = match doc.pane(graphs).unwrap().app().unwrap() {
			App::Graphs(g) => g.grid,
			other => panic!("{f}: {other:?}"),
		};
		let before = doc.pane(table).unwrap().element().to_xml();
		let cols = nspire_doc::apps::function_table(doc.pane(table).unwrap().element())
			.unwrap()
			.columns;
		doc.apply(Edit::Graphs {
			pane: graphs,
			edit: GraphsEdit::SetGrid(grid),
		})
		.unwrap();
		let after = doc.pane(table).unwrap().element().to_xml();
		seen += 1;
		assert!(
			before == after,
			"{f}: the table was rewritten; its columns were {cols:?}\nbefore {before}\nafter  {after}"
		);
	}
	eprintln!("{seen} TI tables");
}

/// Every View and Actions edit of the Graphs and Geometry pages (axes, end values, grid, Delete all, the analytic
/// window), on every such page of the corpus (`NSPIRE_DOC_CORPUS`): the edit saves and reopens with its value, and
/// Undo gives back the document byte for byte.
#[test]
fn view_edits_save_reopen_and_undo_on_every_corpus_page() {
	use nspire_doc::apps::{Geometry, GeometryEdit};
	let Some(dirs) = std::env::var_os("NSPIRE_DOC_CORPUS") else {
		eprintln!("skipped: set NSPIRE_DOC_CORPUS");
		return;
	};
	let mut files = Vec::new();
	for d in std::env::split_paths(&dirs) {
		corpus(&d, &mut files);
	}
	let (mut runs, mut bad) = (0, Vec::new());
	for f in files {
		let bytes = std::fs::read(&f).unwrap();
		let Ok(doc) = Document::open(&bytes) else { continue };
		if doc.read_only() {
			continue;
		}
		let panes: Vec<(PaneId, nspire_doc::apps::Graphs)> = doc
			.problems()
			.flat_map(|p| p.pages().collect::<Vec<_>>())
			.flat_map(|p| p.panes().collect::<Vec<_>>())
			.filter_map(|p| match p.app() {
				Ok(App::Graphs(g)) => Some((p.id(), g)),
				_ => None,
			})
			.collect();
		for (pane, g) in panes {
			let geometry = matches!(g.mode.as_deref(), Some("2" | "0"));
			let mut edits = vec![Edit::Graphs {
				pane,
				edit: GraphsEdit::DeleteAll,
			}];
			if geometry {
				let shown = Geometry::of(&doc.pane(pane).unwrap()).is_ok_and(|p| p.analytic);
				edits.push(Edit::Geometry {
					pane,
					edit: GeometryEdit::AnalyticWindow(!shown),
				});
			} else {
				edits.extend(
					[
						GraphsEdit::SetAxes(!g.axes),
						GraphsEdit::SetEndValues(!g.end_values),
						GraphsEdit::SetGrid((g.grid + 1) % 3),
					]
					.map(|edit| Edit::Graphs { pane, edit }),
				);
			}
			for edit in edits {
				runs += 1;
				let what = format!("{} {pane:?} {edit:?}", f.display());
				let mut d = Document::open(&bytes).unwrap();
				let before = d.save().unwrap();
				if let Err(e) = d.apply(edit) {
					bad.push(format!("{what}: refused, {e}"));
					continue;
				}
				let edited = d.pane(pane).unwrap().element().to_xml();
				match d
					.save()
					.map_err(|e| e.to_string())
					.and_then(|b| Document::open(&b).map_err(|e| e.to_string()))
				{
					Ok(back) if back.pane(pane).is_ok_and(|p| p.element().to_xml() == edited) => {}
					Ok(_) => bad.push(format!("{what}: reopened with another page")),
					Err(e) => bad.push(format!("{what}: does not save and reopen, {e}")),
				}
				d.undo();
				if d.save().unwrap() != before {
					bad.push(format!("{what}: Undo does not give back the bytes"));
				}
			}
		}
	}
	eprintln!("{runs} edits");
	assert!(
		bad.is_empty(),
		"{} of {runs} edits failed:\n{}",
		bad.len(),
		bad.join("\n")
	);
}

/// Shapes ▸ Ellipse and Shapes ▸ Parabola (both forms) on a new Geometry page: each is one undo step that gives back
/// the document byte for byte, and Redo builds the same page again.
#[test]
fn conics_undo_and_redo_to_the_same_bytes() {
	use nspire_doc::apps::{Construct, Geometry, GeometryEdit};
	let mut doc = Document::new(NewApp::Geometry);
	let add = |doc: &mut Document, edit: GeometryEdit| {
		doc.apply(Edit::Geometry { pane: P0, edit }).unwrap();
		Geometry::of(&doc.pane(P0).unwrap())
			.unwrap()
			.objects
			.iter()
			.map(|o| o.id)
			.max()
			.unwrap()
	};
	let a = add(&mut doc, GeometryEdit::AddPoint { at: [40.0, 30.0] });
	let b = add(&mut doc, GeometryEdit::AddPoint { at: [48.0, 30.0] });
	let c = add(&mut doc, GeometryEdit::AddPoint { at: [44.0, 36.0] });
	let s = add(
		&mut doc,
		GeometryEdit::Add {
			kind: Construct::Segment,
			parents: vec![a, b],
		},
	);
	for (kind, parents) in [
		(Construct::Ellipse, vec![a, b, c]),
		(Construct::Parabola, vec![c, a]),
		(Construct::ParabolaLine, vec![c, s]),
	] {
		let before = doc.save().unwrap();
		add(&mut doc, GeometryEdit::Add { kind, parents });
		let after = doc.save().unwrap();
		assert!(doc.undo().is_some(), "{kind:?}: no undo step");
		assert!(
			doc.save().unwrap() == before,
			"{kind:?}: Undo does not give back the bytes"
		);
		assert!(doc.redo().is_some(), "{kind:?}: no redo step");
		assert!(doc.save().unwrap() == after, "{kind:?}: Redo builds another page");
	}
}
