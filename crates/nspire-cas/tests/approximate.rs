//! Approximate mode gives the decimal value of the exact answer, not the answer to another question.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::format::{CalculationMode, ComplexFormat, DisplaySettings};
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

/// As TI's software 6.3. A value whose bits turn has to be a whole number without a point.
#[test]
fn a_count_may_have_a_point() {
	if locate_giac().is_none() {
		return;
	}
	let mut cas = GiacCas::new();
	let mut wrong = Vec::new();
	let (approximate, auto) = (CalculationMode::Approximate, CalculationMode::Auto);
	for (calculation, entry, right) in [
		(approximate, "rotate({2,19,−1,0,6},1)", "{19.,−1.,0.,6.,2.}"),
		(approximate, "rotate({2,19,−1,0,6},−2)", "{0.,6.,2.,19.,−1.}"),
		(approximate, "shift({2,19,−1,0,6},1)", "{19.,−1.,0.,6.,undef}"),
		(approximate, "rotate(\"abcd\",1)", "\"bcda\""),
		(approximate, "shift(\"abcd\",2)", "\"cd  \""),
		(approximate, "rotate({1,2,3},1.5)", "Error: Domain error"),
		(approximate, "rotate(256,1)", "Error: Invalid Data type"),
		(approximate, "mRow(3,[[1,2][3,4]],1)", "[[3.,6.][3.,4.]]"),
		(approximate, "d(x^3,x,2)", "6.*x"),
		(auto, "rotate({2,19,−1,0,6},1.)", "{19,−1,0,6,2}"),
		(auto, "shift({2,19,−1,0,6},−1.)", "{undef,2,19,−1,0}"),
		(auto, "rotate(\"abcd\",1.)", "\"bcda\""),
		(auto, "rotate(\"abcd\",1.5)", "Error: Domain error"),
		(auto, "rotate(\"abcd\",x)", "Error: Domain error"),
		(auto, "rotate(256,1.)", "512"),
		(auto, "rotate(256.,1)", "Error: Invalid Data type"),
		(auto, "shift(0b1011,1.)", "22"),
	] {
		let s = DisplaySettings {
			calculation,
			..DisplaySettings::default()
		};
		let got = cas
			.evaluate(&parse(entry).unwrap(), &s)
			.map_or_else(|e| e.display(), |o| to_linear(&o.display));
		if got != right {
			wrong.push(format!("{calculation:?} {entry}: {got}, not {right}"));
		}
	}
	assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Also beside a name, in a matrix and as a principal value, where the engine works out the power.
#[test]
fn a_root_is_right_to_its_last_digit() {
	if locate_giac().is_none() {
		return;
	}
	let mut cas = GiacCas::new();
	let mut wrong = Vec::new();
	let (approximate, auto) = (CalculationMode::Approximate, CalculationMode::Auto);
	let (real, rectangular) = (ComplexFormat::Real, ComplexFormat::Rectangular);
	for (calculation, complex, entry, right) in [
		(approximate, real, "y*64^(1/3)", "4.*y"),
		(approximate, real, "y+1000^(1/3)", "y+10."),
		(approximate, real, "y*(−64)^(1/3)", "−4.*y"),
		(approximate, real, "{y,216^(1/3)}", "{y,6.}"),
		(approximate, real, "[[64,0][0,1000]]^(1/3)", "[[4.,0.][0.,10.]]"),
		(approximate, real, "[[64,0][0,1000]]^(2/3)", "[[16.,0.][0.,100.]]"),
		(auto, real, "y*(−64.)^(2/3)+x", "x+16.*y"),
		(auto, real, "[y,64.^(1/3)]", "[[y,4.]]"),
		(auto, real, "approx({64,216,1000}^(1/3))", "{4.,6.,10.}"),
		(auto, real, "[[216.,0][0,125]]^(1/3)", "[[6.,0.][0.,5.]]"),
		(auto, real, "y*64^(1/3)", "4*y"),
		(auto, rectangular, "(−64.)^(1/3)-(2+2*√(3)*𝒊)", "0."),
		(auto, rectangular, "(−4.)^(3/2)", "−8.*\u{F02F}"),
		(auto, rectangular, "(−64)^(1/3)", "2+2*√(3)*\u{F02F}"),
		(approximate, rectangular, "(−1000)^(1/3)-(5+5*√(3)*𝒊)", "0."),
		(auto, real, "nSolve((x-0.25)^2*(@e^(x)+1)=0,x)", "0.25"),
		(auto, real, "nSolve((x-3.2)^2*@e^(x)=0,x)", "3.2"),
		(
			auto,
			real,
			"solve(1-sin(x)=(x-π/2)^2*@e^(x),x)|1<x<2",
			"x=1.5707963267949",
		),
	] {
		let s = DisplaySettings {
			calculation,
			complex,
			..DisplaySettings::default()
		};
		// 14 digits, where the display shows 6.
		let got = match cas.evaluate(&parse(entry).unwrap(), &s) {
			Ok(o) => to_linear(&o.value),
			Err(e) => e.display(),
		};
		if got != right {
			wrong.push(format!("{entry} gives {got}, not {right}"));
		}
	}
	assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
