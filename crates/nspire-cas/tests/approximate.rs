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
