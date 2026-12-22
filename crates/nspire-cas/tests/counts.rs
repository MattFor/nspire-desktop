//! Commands that count up to an argument end soon, or at least on Break.

use std::sync::mpsc;
use std::time::Duration;

use nspire_cas::{Cas, GiacCas};
use nspire_math::format::DisplaySettings;
use nspire_math::{MathNode, parse, to_linear};

/// The answer of `text`: `None` when neither 5 s nor a Break 5 s before the end stop it.
fn answer(text: &str) -> Option<Result<MathNode, String>> {
	let entry = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
	let mut cas = GiacCas::with_program(None);
	let stop = cas.break_handle();
	let (tx, rx) = mpsc::channel();
	// The thread of an endless entry ends with the test's process.
	std::thread::spawn(move || {
		let r = cas.evaluate(&entry, &DisplaySettings::default());
		tx.send(r.map(|o| o.display).map_err(|e| e.display())).ok();
	});
	rx.recv_timeout(Duration::from_secs(5)).ok().or_else(|| {
		stop.trigger();
		rx.recv_timeout(Duration::from_secs(5)).ok()
	})
}

#[test]
fn large_counts_end_on_break() {
	let endless: Vec<&str> = [
		"binomCdf(10^12,0.5,0,10^12)",
		"binomCdf(10^12,0.5,10^11)",
		"invBinom(0.5,10^12,0.5)",
		"invBinomN(0.01,0.000001,10^6)",
		"isPrime(18446744073709551557)",
	]
	.into_iter()
	.filter(|t| answer(t).is_none())
	.collect();
	assert!(endless.is_empty(), "no answer and no Break: {endless:?}");
}

/// TI's lists have at most 2500 elements. Ten times as many trials take ten times the memory, without a limit.
#[test]
fn a_distribution_makes_no_huge_list() {
	for text in ["binomPdf(2*10^6,0.5)", "binomCdf(20000,0.5)"] {
		match answer(text) {
			Some(Ok(MathNode::List(items))) => panic!("{text}: {} elements", items.len()),
			Some(Ok(other)) => panic!("{text}: {}", to_linear(&other)),
			Some(Err(_)) => {}
			None => panic!("{text}: no answer and no Break"),
		}
	}
}
