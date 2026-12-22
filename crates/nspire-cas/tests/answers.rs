//! Entries that were typed into TI's software 6.3, with its answers in six digits: `data/answers.txt` has an entry, a tab
//! and the answer on each line. The number of an arbitrary constant is left out. The rows below `# Rectangular` are in that
//! complex format.
#![allow(missing_docs)]

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::format::{ComplexFormat, DisplaySettings};
use nspire_math::{chars, parse, to_linear};

fn plain(text: &str) -> String {
	let mut out = String::new();
	let mut constant = false;
	for c in text.chars() {
		constant = c == chars::ARB_INT || c == chars::ARB_REAL || constant && c.is_ascii_digit();
		if !(constant && c.is_ascii_digit()) {
			out.push(c);
		}
	}
	out
}

#[test]
fn answers_of_ti() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	cas.set_timeout(std::time::Duration::from_secs(300));
	let mut settings = DisplaySettings::default();
	let mut failures = Vec::new();
	for line in include_str!("data/answers.txt").lines() {
		if line == "# Rectangular" {
			settings.complex = ComplexFormat::Rectangular;
			continue;
		}
		let (entry, want) = line.split_once('\t').expect("an entry and its answer");
		let got = match cas.evaluate(&parse(entry).expect(entry), &settings) {
			Ok(o) => plain(&to_linear(&o.display)),
			Err(e) => format!("Error {}", e.code()),
		};
		if got != want {
			failures.push(format!("{entry}\n  got  {got}\n  want {want}"));
		}
	}
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}
