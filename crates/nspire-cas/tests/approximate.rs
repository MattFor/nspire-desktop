//! Approximate mode gives the decimal value of the exact answer, not the answer to another question.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::format::{CalculationMode, DisplaySettings};
use nspire_math::{parse, to_linear};

#[test]
fn approximate_mode_keeps_the_answer() {
	if locate_giac().is_none() {
		return;
	}
	let s = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	let mut cas = GiacCas::new();
	let mut wrong = Vec::new();
	for (entry, right) in [
		("√(x^2)|x=−3", "3."),
		("(x^2)^(1/2)+x|x=−5", "0."),
		("(x^4)^(1/4)|x=−2", "2."),
		("d(√(x^2),x)|x=−2", "−1."),
		("∫(undef^2,x)", "undef"),
		("polyRemainder(x^3+1,x-2)", "9."),
		("polyDegree(x^3+1,x)", "3."),
		("polyCoeffs(3*x^2-2*x+1,x)", "{3.,−2.,1.}"),
	] {
		let got = match cas.evaluate(&parse(entry).unwrap(), &s) {
			Ok(o) => to_linear(&o.display),
			Err(e) => e.display(),
		};
		if got != right {
			wrong.push(format!("{entry} gives {got}, not {right}"));
		}
	}
	assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_matrix_to_a_whole_power_ends() {
	if locate_giac().is_none() {
		return;
	}
	let mut cas = GiacCas::new();
	let mut wrong = Vec::new();
	for (calculation, entries) in [
		(
			CalculationMode::Approximate,
			[
				("[2]^2", "[[4.]]"),
				("[−3]^3", "[[−27.]]"),
				("[[1,2][3,4]]^2", "[[7.,10.][15.,22.]]"),
				("[[1,2][3,4]]^2.", "[[7.,10.][15.,22.]]"),
				("[[1,1][0,1]]^30", "[[1.,30.][0.,1.]]"),
				("[[1,2][3,4]]^0", "[[1.,0.][0.,1.]]"),
				("[[1,2][3,4]]^(−1)", "[[−2.,1.][1.5,−0.5]]"),
				("[[4,0][0,9]]^0.5", "[[2.,0.][0.,3.]]"),
				("[[a,1][0,1]]^2", "[[a^2,a+1.][0.,1.]]"),
				("[[𝒊,0][0,1]]^2", "[[−1.,0.][0.,1.]]"),
				("[[1,0,2][0,1,0][0,0,1]]^(1+1)", "[[1.,0.,4.][0.,1.,0.][0.,0.,1.]]"),
			],
		),
		(
			CalculationMode::Exact,
			[
				("[2]^2", "[[4]]"),
				("[−3]^3", "[[−27]]"),
				("[[1,2][3,4]]^2", "[[7,10][15,22]]"),
				("[[1,2][3,4]]^2.", "[[7,10][15,22]]"),
				("[[1,1][0,1]]^30", "[[1,30][0,1]]"),
				("[[1,2][3,4]]^0", "[[1,0][0,1]]"),
				("[[1,2][3,4]]^(−1)", "[[−2,1][3/2,−1/2]]"),
				("[[4,0][0,9]]^0.5", "[[2.,0.][0.,3.]]"),
				("[[a,1][0,1]]^2", "[[a^2,a+1][0,1]]"),
				("[[𝒊,0][0,1]]^2", "[[−1,0][0,1]]"),
				("[[1,0,2][0,1,0][0,0,1]]^(1+1)", "[[1,0,4][0,1,0][0,0,1]]"),
			],
		),
	] {
		let s = DisplaySettings {
			calculation,
			..DisplaySettings::default()
		};
		for (entry, right) in entries {
			let got = match cas.evaluate(&parse(entry).unwrap(), &s) {
				Ok(o) => to_linear(&o.display),
				Err(e) => e.display(),
			};
			if got != right {
				wrong.push(format!("{entry} gives {got}, not {right}"));
			}
		}
	}
	assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
