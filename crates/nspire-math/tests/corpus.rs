//! Every math expression in real TI documents: parse, print back, round-trip, and decode every r2dtotree math row.
//!
//! The documents are TI's and users', so they stay out of the repository. Point `NSPIRE_MATH_CORPUS` at a folder
//! holding decoded documents (`Document.xml` / `ProblemN.xml` as expanded by `nspire-tns`, searched
//! recursively); without it the test only says it was skipped. `NSPIRE_MATH_REPORT=<file>` writes every text that
//! did not print back identically.

use nspire_math::format::{DisplaySettings, format_result};
use nspire_math::{parse, r2d, to_linear};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Tally {
	total: usize,
	parsed: usize,
	identical: usize,
	round_trip_failures: Vec<String>,
	parse_failures: Vec<String>,
}

fn problem_files(dir: &Path, out: &mut Vec<PathBuf>) {
	let Ok(entries) = std::fs::read_dir(dir) else { return };
	let mut paths: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
	paths.sort();
	for p in paths {
		if p.is_dir() {
			problem_files(&p, out);
		} else if p
			.file_name()
			.and_then(|n| n.to_str())
			.is_some_and(|n| n.starts_with("Problem") && n.ends_with(".xml"))
		{
			out.push(p);
		}
	}
}

/// TI-written linear text in the document: (category, text).
fn linear_texts(doc: &roxmltree::Document) -> Vec<(String, String)> {
	let mut out = Vec::new();
	for e in doc.descendants().filter(|n| n.is_element()) {
		let name = e.tag_name().name();
		let text = || e.text().unwrap_or_default().to_owned();
		match name {
			"e" if e.attribute("t").is_some() => {
				let value = e
					.children()
					.find(|c| c.tag_name().name() == "v")
					.and_then(|v| v.text())
					.unwrap_or_default();
				if !value.is_empty() {
					out.push((
						format!("sym t={}", e.attribute("t").unwrap_or_default()),
						value.to_owned(),
					));
				}
			}
			"entr" | "exct" | "disp" | "full" if e.tag_name().namespace() == Some("urn:TI.Scratchpad") => {
				out.push((format!("calc {name}"), text()));
			}
			"formula" if e.tag_name().namespace() == Some("urn:tabulator") => {
				let t = text();
				out.push((
					"spreadsheet formula".into(),
					t.strip_prefix('=').unwrap_or(&t).to_owned(),
				));
			}
			"data" if e.tag_name().namespace() == Some("urn:tabulator") => {
				let t = text();
				if !t.is_empty() {
					out.push(("spreadsheet data".into(), t));
				}
			}
			"laststoredexpr" => out.push(("program stored".into(), text())),
			_ => {}
		}
	}
	out
}

#[test]
fn corpus_math() {
	let Some(dir) = std::env::var_os("NSPIRE_MATH_CORPUS").map(PathBuf::from) else {
		eprintln!("skipped: set NSPIRE_MATH_CORPUS to a folder of decoded .tns documents");
		return;
	};
	let mut files = Vec::new();
	problem_files(&dir, &mut files);
	assert!(!files.is_empty(), "no ProblemN.xml under {}", dir.display());
	let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
	let mut report = String::new();
	// r2dtotree rows: total, empty, decoded, agree with their text, encode round-trip failures.
	let (mut rows, mut empty, mut decoded, mut agree) = (0, 0, 0, 0);
	// Calculator rows whose full-precision result, formatted under the document settings, gives TI's display.
	let (mut displays, mut displays_identical) = (0, 0);
	let mut display_failures = Vec::new();
	let mut r2d_failures = Vec::new();
	let mut r2d_round_trip = Vec::new();
	let mut disagreements = Vec::new();
	for file in &files {
		let xml = std::fs::read_to_string(file).expect("readable XML");
		let doc = roxmltree::Document::parse(&xml).expect("well-formed XML");
		let where_ = file.strip_prefix(&dir).unwrap_or(file).display().to_string();
		for (category, text) in linear_texts(&doc).into_iter().filter(|(_, t)| !t.is_empty()) {
			let t = tallies.entry(category.clone()).or_default();
			t.total += 1;
			match parse(&text) {
				Ok(node) => {
					t.parsed += 1;
					let printed = to_linear(&node);
					if printed == text {
						t.identical += 1;
					} else {
						let _ = writeln!(report, "{category}\t{where_}\t{text:?}\t{printed:?}");
					}
					if parse(&printed).as_ref() != Ok(&node) {
						t.round_trip_failures.push(format!("{where_}: {text:?} -> {printed:?}"));
					}
				}
				Err(e) => t.parse_failures.push(format!("{where_}: {text:?}: {e}")),
			}
		}
		let settings = document_settings(file);
		for row in doc.descendants().filter(|n| n.tag_name().name() == "rslt") {
			let child = |name: &str| {
				row.children()
					.find(|c| c.tag_name().name() == name)
					.and_then(|c| c.text())
			};
			let (Some(full), Some(disp)) = (child("full"), child("disp")) else {
				continue;
			};
			let Ok(node) = parse(full) else { continue };
			displays += 1;
			let shown = to_linear(&format_result(&node, &settings));
			if shown == disp {
				displays_identical += 1;
			} else {
				display_failures.push(format!("{where_}: {full:?} shown {shown:?}, TI {disp:?}"));
			}
		}
		for e in doc.descendants().filter(|n| n.is_element()) {
			// `qn:rsft` wraps a tree in `text("…")`; only bare trees are math rows.
			let Some(text) = e.text().filter(|t| t.starts_with("<r2dtotree")) else {
				continue;
			};
			let boxes = r2d::math_boxes(text).expect("TI's r2dtotree is well-formed");
			// A Program Editor tree is checked against the definition TI stored beside it, unless it has unsaved
			// edits; its row text is not linear text.
			let sibling = |name: &str| {
				e.parent()?
					.children()
					.find(|c| c.tag_name().name() == name)
					.and_then(|c| c.text())
			};
			let editor = e.tag_name().name() == "editor";
			if editor && sibling("dirty") != Some("0") {
				continue;
			}
			let stored = if editor { sibling("laststoredexpr") } else { None };
			for b in boxes {
				rows += 1;
				match b.node {
					Ok(None) => empty += 1,
					Ok(Some(node)) => {
						decoded += 1;
						let expected = stored.unwrap_or(&b.text);
						match parse(expected) {
							Ok(linear) if linear == node => agree += 1,
							other => disagreements.push(format!("{where_}: {expected:?}: {node:?} vs {other:?}")),
						}
						let back = r2d::from_xml(&r2d::to_r2dtotree(&node));
						if back.as_ref() != Ok(&Some(node.clone())) {
							r2d_round_trip.push(format!("{where_}: {:?} -> {back:?}", b.text));
						}
					}
					Err(e) => r2d_failures.push(format!("{where_} {}: {:?}: {e}", e_name(&e), b.text)),
				}
			}
		}
	}
	let mut summary = format!("corpus: {} problem files\n", files.len());
	let mut all = Tally::default();
	for (category, t) in &tallies {
		let _ = writeln!(
			summary,
			"{category:22} {:5} texts, {:5} parsed, {:5} printed identically, {} round-trip failures",
			t.total,
			t.parsed,
			t.identical,
			t.round_trip_failures.len()
		);
		all.total += t.total;
		all.parsed += t.parsed;
		all.identical += t.identical;
	}
	let _ = writeln!(
		summary,
		"{:22} {:5} texts, {:5} parsed, {:5} printed identically",
		"all linear text", all.total, all.parsed, all.identical
	);
	let _ = writeln!(
		summary,
		"r2dtotree math rows: {rows}, empty {empty}, decoded {decoded}, agree with their linear text {agree}, \
		 undecodable {}, encode/decode round-trip failures {}",
		r2d_failures.len(),
		r2d_round_trip.len()
	);
	let _ = writeln!(
		summary,
		"display formatter: {displays} Calculator results, {displays_identical} formatted from sp:full exactly as TI's sp:disp"
	);
	eprint!("{summary}");
	for f in &display_failures {
		eprintln!("  display: {f}");
	}
	for t in tallies.values() {
		for f in t.parse_failures.iter().chain(&t.round_trip_failures) {
			eprintln!("  {f}");
		}
	}
	for f in r2d_failures.iter().chain(&disagreements).chain(&r2d_round_trip) {
		eprintln!("  r2d: {f}");
	}
	if let Some(path) = std::env::var_os("NSPIRE_MATH_REPORT") {
		std::fs::write(path, format!("{summary}{report}")).expect("report written");
	}
	for t in tallies.values() {
		assert!(
			t.round_trip_failures.is_empty(),
			"round trip failed: {:#?}",
			t.round_trip_failures
		);
		assert!(
			t.parse_failures.is_empty(),
			"TI-written text failed to parse: {:#?}",
			t.parse_failures
		);
	}
	assert!(r2d_round_trip.is_empty(), "r2dtotree encode/decode round trip failed");
	assert!(
		display_failures.is_empty(),
		"formatted results differ from TI's display"
	);
	assert!(disagreements.is_empty(), "decoded rows disagree with their linear text");
}

/// The display settings of the document a problem file belongs to (`Document.xml` beside it).
fn document_settings(problem: &Path) -> DisplaySettings {
	let Some(text) = problem
		.parent()
		.and_then(|d| std::fs::read_to_string(d.join("Document.xml")).ok())
	else {
		return DisplaySettings::default();
	};
	let Ok(doc) = roxmltree::Document::parse(&text) else {
		return DisplaySettings::default();
	};
	let pairs: Vec<(String, String)> = doc
		.descendants()
		.find(|n| n.tag_name().name() == "settings")
		.map(|s| {
			s.children()
				.filter(|c| c.is_element())
				.map(|c| (c.tag_name().name().to_owned(), c.text().unwrap_or_default().to_owned()))
				.collect()
		})
		.unwrap_or_default();
	DisplaySettings::from_document(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
}

fn e_name(e: &r2d::R2dError) -> &'static str {
	match e {
		r2d::R2dError::Xml(_) => "xml",
		r2d::R2dError::Structure(_) => "structure",
		r2d::R2dError::Parse(_) => "parse",
	}
}
