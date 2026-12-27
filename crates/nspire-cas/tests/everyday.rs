//! Equations with decimals and with roots that have no short form, and what the engine answers after them.

use nspire_cas::{Cas, GiacCas};
use nspire_math::format::DisplaySettings;
use nspire_math::{parse, to_linear};

/// Each entry with the numbers its answer must show, as the first six digits.
fn check(session: &[(&str, &str)]) {
	if nspire_cas::locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	let s = DisplaySettings::default();
	let mut wrong = Vec::new();
	for (entry, want) in session {
		let got = match cas.evaluate(&parse(entry).expect("parses"), &s) {
			Ok(o) => to_linear(&o.display),
			Err(e) => e.display(),
		};
		let got = got
			.replace('−', "-")
			.replace('\u{F03F}', "@e")
			.replace('\u{F041}', "@c")
			.replace('\u{F000}', "E");
		if got != *want {
			wrong.push(format!("{entry} gives {got}, not {want}"));
		}
	}
	assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn equations_with_decimals_have_solutions() {
	check(&[
		("solve(x^2=2.25,x)", "x=-1.5 or x=1.5"),
		("solve(2.*x+1=5,x)", "x=2."),
		("solve(x/2.5=4,x)", "x=10."),
		("solve(1.5*x^2-3*x+1=0,x)", "x=0.42265 or x=1.57735"),
		("approx(solve(x^2=2,x))", "x=-1.41421 or x=1.41421"),
	]);
}

#[test]
fn a_cubic_without_rational_roots_has_its_real_roots() {
	check(&[
		("solve(x^3+x+1=0,x)", "x=-0.682328"),
		("solve(x^3-2*x-5=0,x)", "x=2.09455"),
		("solve(x^3-3*x+1=0,x)", "x=-1.87939 or x=0.347296 or x=1.53209"),
		("zeros(x^3+x+1,x)", "{-0.682328}"),
		("polyRoots(x^3+x+1,x)", "{-0.682328}"),
	]);
}

/// The answer to an entry does not depend on an equation before it.
#[test]
fn numeric_answers_stay_right_after_a_cubic() {
	check(&[
		("nInt(x^2,x,0,1)", "0.333333"),
		("nSolve(x^3+x=4,x)", "1.3788"),
		("solve(x^3+x+1=0,x)", "x=-0.682328"),
		("nInt(x^2,x,0,1)", "0.333333"),
		("nSolve(x^3+x=4,x)", "1.3788"),
		("solve(x^3=x+1,x=1)", "x=1.32472"),
	]);
}

#[test]
fn a_numeric_integral_is_one_number() {
	check(&[("nInt(√(x),x,0,1)", "0.666667")]);
}

#[test]
fn the_four_roots_of_a_number_are_different() {
	if nspire_cas::locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	let s = DisplaySettings::default();
	let got = cas
		.evaluate(&parse("cSolve(x^4=5,x)").expect("parses"), &s)
		.expect("solved");
	let text = to_linear(&got.display);
	let mut roots: Vec<_> = text.split(" or ").collect();
	roots.sort_unstable();
	roots.dedup();
	assert_eq!(roots.len(), 4, "{text}");
}

#[test]
fn powers_of_a_negative_base_lose_their_sign() {
	check(&[
		("(-x)^2", "x^2"),
		("(-x)^4+(-x)^3", "x^4-x^3"),
		("(-a*b)^2", "a^2*b^2"),
		("(-k)^3+3*k^3", "2*k^3"),
		("{(-x)^2,sin((-x)^3)}", "{x^2,-sin(x^3)}"),
		("(-x)^(1/3)", "-x^(1/3)"),
		("(-x)^n", "(-x)^n"),
		("f(x):=x^4-2*x^2", "Done"),
		("f(-x)", "x^4-2*x^2"),
		("h(x):=x^3-2*x", "Done"),
		("h(-x)", "2*x-x^3"),
		("x-x^2", "x-x^2"),
		("∫(x-x^2,x)", "x^2/2-x^3/3"),
		("-x^2-2*x+3", "-x^2-2*x+3"),
		("g(k,x):=x^3-3*k^2*x+2", "Done"),
		("g(k,-k)", "2*k^3+2"),
	]);
}
