//! What a function gives after something its body names has changed, and derivatives inside a function's body.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::{format::DisplaySettings, parse, to_linear};

/// Runs `entries` in one session; returns the answers of those that have a wanted one and differ.
fn wrong(entries: &[(&str, &str)]) -> Vec<String> {
	let mut cas = GiacCas::new();
	let s = DisplaySettings::default();
	let mut out = Vec::new();
	for (entry, want) in entries {
		let got = match cas.evaluate(&parse(entry).expect("parses"), &s) {
			Ok(o) => to_linear(&o.display),
			Err(e) => e.to_string(),
		};
		if !want.is_empty() && got != *want {
			out.push(format!("{entry} gives {got}, not {want}"));
		}
	}
	out
}

/// `a:=5` after `q(x):=a*x^2-6*x`: each answer about q is one with a = 5.
#[test]
fn a_function_follows_a_variable_that_changes_later() {
	if locate_giac().is_none() {
		return;
	}
	let bad = wrong(&[
		("a:=3", ""),
		("q(x):=a*x^2-6*x", ""),
		("a:=5", ""),
		("q(1)", "\u{2212}1"),
		("solve(q(x)=0,x)", "x=0 or x=6/5"),
		("\u{F008}(q(x),x)", "10*x-6"),
		("factor(q(x))", "x*(5*x-6)"),
		("limit(q(x),x,1)", "\u{2212}1"),
		("polyCoeffs(q(x),x)", "{5,\u{2212}6,0}"),
		("nSolve(q(x)=0,x,0.5,9)", "1.2"),
		("DelVar a", ""),
		("polyCoeffs(q(x),x)", "{a,\u{2212}6,0}"),
	]);
	assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The same for a function that calls another one.
#[test]
fn a_function_follows_a_function_that_changes_later() {
	if locate_giac().is_none() {
		return;
	}
	let bad = wrong(&[
		("f(x):=x^2", ""),
		("g(x):=f(x)+1", ""),
		("f(x):=x^3", ""),
		("g(3)", "28"),
		("expand(g(x))", "x^3+1"),
		("\u{F008}(g(x),x)", "3*x^2"),
		("nSolve(g(x)=28,x)", "3."),
	]);
	assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// `g(x):=d(f(x),x)`, the usual way to name a derivative, takes a number and a list.
#[test]
fn a_named_derivative_takes_a_number() {
	if locate_giac().is_none() {
		return;
	}
	let bad = wrong(&[
		("f(x):=x^3-2*x", ""),
		("g(x):=\u{F008}(f(x),x)", ""),
		("g(x)", "3*x^2-2"),
		("g(2)", "10"),
		("g(1)+g(3)", "26"),
		("seq(g(n),n,1,3)", "{1,10,25}"),
	]);
	assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The numeric extremum of an expression with a defined name in it.
#[test]
fn a_numeric_minimum_knows_the_defined_names() {
	let bad = wrong(&[
		("a:=3", ""),
		("nfMin(x^2-a*x,x)", "1.5"),
		("f(x):=x^2-4*x", ""),
		("nfMin(f(x),x)", "2."),
		("nfMax(\u{2212}f(x),x,0,5)", "2."),
	]);
	assert!(bad.is_empty(), "{}", bad.join("\n"));
}
