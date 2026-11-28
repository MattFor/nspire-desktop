//! Golden test over the transcribed example rows of TI's CAS Reference Guide.
//!
//! The transcriptions derive from TI's guide and are kept out of the repository (`docs/editor-design.md` §11).
//! Point `NSPIRE_MATH_TRANSCRIPTS` at the study's `transcripts/` folder (one `S*.jsonl` file per sheet, one JSON
//! object per example image: `{"id","entry","rows":[{"in","out"}],"note"}`) to run it; without it the test only
//! says it was skipped. `NSPIRE_MATH_REPORT=<file>` writes every row that did not print back identically.
//!
//! The transcriptions use the plain keyboard notation of `TRANSCRIBE.md` (`@i`, `-` for negation, `(num)/(den)`
//! for displayed fractions, but inputs were typed with TI's minimal brackets), so each row is printed back with
//! [`Notation::Plain`] in both bracket conventions; a row counts as identical when either matches exactly.

use nspire_math::{Notation, PrintOptions, parse, to_linear, to_linear_with};
use std::fmt::Write;
use std::path::PathBuf;

struct Row {
	id: String,
	text: String,
	note: String,
	output: bool,
}

fn rows(dir: &PathBuf) -> Vec<Row> {
	let mut files: Vec<_> = std::fs::read_dir(dir)
		.expect("transcripts folder")
		.filter_map(|e| e.ok().map(|e| e.path()))
		.filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
		.collect();
	files.sort();
	let mut out = Vec::new();
	for f in files {
		let text = std::fs::read_to_string(&f).expect("readable transcript");
		for line in text.lines().filter(|l| !l.trim().is_empty()) {
			let v: serde_json::Value = serde_json::from_str(line).expect("valid JSON line");
			let id = v["id"].as_str().unwrap_or_default().to_owned();
			let note = v["note"].as_str().unwrap_or_default().to_owned();
			for r in v["rows"].as_array().into_iter().flatten() {
				for (key, output) in [("in", false), ("out", true)] {
					let text = r[key].as_str().unwrap_or_default().to_owned();
					out.push(Row {
						id: id.clone(),
						text,
						note: note.clone(),
						output,
					});
				}
			}
		}
	}
	out
}

/// Rows that are not linear math: empty, error messages, program output, results cut off at the screen edge.
fn excluded(row: &Row) -> Option<&'static str> {
	let t = row.text.trim();
	if t.is_empty() {
		return Some("empty");
	}
	if t.starts_with("ERROR:") {
		return Some("error message");
	}
	if row.output && t.contains('\n') {
		return Some("program output");
	}
	None
}

fn squeeze(s: &str) -> String {
	s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[test]
fn reference_guide_rows() {
	let Some(dir) = std::env::var_os("NSPIRE_MATH_TRANSCRIPTS").map(PathBuf::from) else {
		eprintln!("skipped: set NSPIRE_MATH_TRANSCRIPTS to the reference-guide transcripts folder");
		return;
	};
	let explicit = PrintOptions {
		notation: Notation::Plain,
		explicit_fractions: true,
	};
	let minimal = PrintOptions {
		notation: Notation::Plain,
		explicit_fractions: false,
	};
	let rows = rows(&dir);
	let mut report = String::new();
	// [inputs, outputs] counters.
	let mut total = [0usize; 2];
	let mut skipped = [0usize; 2];
	let mut parsed = [0usize; 2];
	let mut identical = [0usize; 2];
	let mut spacing_only = [0usize; 2];
	let mut truncated_failures = 0usize;
	let mut round_trip_failures = Vec::new();
	let mut parse_failures = Vec::new();
	for row in &rows {
		let k = usize::from(row.output);
		total[k] += 1;
		if let Some(why) = excluded(row) {
			skipped[k] += 1;
			let _ = writeln!(report, "{}\t{}\tskipped ({why})", row.id, k);
			continue;
		}
		let node = match parse(&row.text) {
			Ok(n) => n,
			Err(e) => {
				if row.output && row.note.contains("truncated") {
					truncated_failures += 1;
				} else {
					parse_failures.push(format!("{} {:?}: {e}", row.id, row.text));
				}
				let _ = writeln!(report, "{}\t{}\tPARSE\t{:?}\t{e}", row.id, k, row.text);
				continue;
			}
		};
		parsed[k] += 1;
		// Round trip through TI's document form must give the same tree.
		let ti = to_linear(&node);
		if parse(&ti).as_ref() != Ok(&node) {
			round_trip_failures.push(format!("{} {:?} -> {ti:?}", row.id, row.text));
		}
		let back = to_linear_with(&node, &explicit);
		let back_minimal = to_linear_with(&node, &minimal);
		if back == row.text || back_minimal == row.text {
			identical[k] += 1;
		} else if squeeze(&back) == squeeze(&row.text) || squeeze(&back_minimal) == squeeze(&row.text) {
			spacing_only[k] += 1;
		} else {
			let _ = writeln!(report, "{}\t{}\tDIFF\t{:?}\t{:?}", row.id, k, row.text, back);
		}
	}
	let summary = format!(
		"reference guide: {} rows\n\
		 inputs:  {} total, {} skipped, {} parsed, {} identical, {} identical except spacing\n\
		 outputs: {} total, {} skipped, {} parsed, {} identical, {} identical except spacing, {} truncated rows unparsable\n\
		 round-trip failures: {}",
		rows.len(),
		total[0],
		skipped[0],
		parsed[0],
		identical[0],
		spacing_only[0],
		total[1],
		skipped[1],
		parsed[1],
		identical[1],
		spacing_only[1],
		truncated_failures,
		round_trip_failures.len()
	);
	eprintln!("{summary}");
	for f in &parse_failures {
		eprintln!("parse failure: {f}");
	}
	for f in &round_trip_failures {
		eprintln!("round trip: {f}");
	}
	if let Some(path) = std::env::var_os("NSPIRE_MATH_REPORT") {
		std::fs::write(path, format!("{summary}\n{report}")).expect("report written");
	}
	assert!(
		round_trip_failures.is_empty(),
		"round trip must hold for every parsed row"
	);
	// Rows TI itself would reject (transcription defects) are listed in KNOWN_UNPARSABLE.
	let unexpected: Vec<_> = parse_failures
		.iter()
		.filter(|f| !KNOWN_UNPARSABLE.iter().any(|k| f.starts_with(k)))
		.collect();
	assert!(unexpected.is_empty(), "unexpected parse failures: {unexpected:#?}");
}

/// Transcribed rows that are not valid TI input: Program Editor panes copied without the `=` of `Define`, and a
/// header cut off at the screen edge.
const KNOWN_UNPARSABLE: &[&str] = &["X159 ", "X160 ", "X225 "];
