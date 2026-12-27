//! Numbers through the whole engine: TI's random sequence, integrals and infinite bounds.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::format::{CalculationMode, DisplaySettings};
use nspire_math::{parse, to_linear};

/// Runs `rows` in one session and compares the full form of each answer.
fn session(calculation: CalculationMode, rows: &[(&str, &str)]) {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	cas.set_timeout(std::time::Duration::from_secs(300));
	let s = DisplaySettings {
		calculation,
		..DisplaySettings::default()
	};
	let mut wrong = Vec::new();
	for (entry, want) in rows {
		let got = match cas.evaluate(&parse(entry).expect(entry), &s) {
			Ok(o) => to_linear(&o.full),
			Err(e) => e.display(),
		};
		let got = got.replace(['\u{F000}', '\u{F001}'], "").replace('\u{2212}', "-");
		if got != *want {
			wrong.push(format!("{entry}: {got}, not {want}"));
		}
	}
	assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The answers of TI's software to the same entries, one after the other.
#[test]
fn random_numbers_are_ti_s() {
	let rows = [
		("RandSeed 1147", "Done"),
		("rand()", "0.15820597140367"),
		("RandSeed 1", "Done"),
		("rand(3)", "{0.74556077277122,0.85590059710918,0.22536006168482}"),
		(
			"seq(rand(),k,1,3)",
			"{0.46922918798057,0.6866902136494,0.084924133635719}",
		),
		("{rand(),rand()}", "{0.62190791754173,0.08006306685751}"),
		("rand()-rand()", "-0.1374355535112"),
		("RandSeed 1", "Done"),
		("rand()", "0.74556077277122"),
		("randInt(1,6,4)", "{6,2,3,5}"),
		(
			"round(randNorm(0,1,3),11)",
			"{-0.93669603483,0.83348913904,2.09640925909}",
		),
		("randBin(10,0.5,3)", "{4,3,4}"),
		("randMat(2,2)", "[[8,0][3,-4]]"),
		("randPoly(x,2)", "-5*x^2+2*x-2"),
		("randSamp({1,2,3,4,5},3)", "{4,1,5}"),
		("randSamp({1,2,3,4,5},3,1)", "{4,5,1}"),
		("RandSeed 1", "Done"),
		("randInt(6,1,5)", "{5,6,2,3,5}"),
		("randInt(-3,3,5)", "{-3,-3,1,-3,-2}"),
		("rand(0)", "Error: Domain error"),
		("rand(x)", "Error: Domain error"),
		("rand(2)", "{0.79282963098095,0.94895928288262}"),
		(
			"randNorm(100,15,3)",
			"{95.051937075601,99.995645641741,93.102207340765}",
		),
		("randMat(2,3)", "[[0,-6,5][8,-8,6]]"),
		("randPoly(x,4)", "6*x^4+5*x^3+4*x^2+3*x+9"),
		("randPoly(x,4)", "9*x^4+7*x^3+9*x^2-8*x-5"),
		("randPoly(x,0)", "-6"),
		("randSamp({1,2,3},4)", "{2,2,3,2}"),
		("randSamp({\"a\",x,3},2)", "{3,x}"),
		("RandSeed -1", "Done"),
		("rand()", "0.74556077277122"),
		(
			"seq(rand(),k,1,3)",
			"{0.85590059710918,0.22536006168482,0.46922918798057}",
		),
		("∑(rand(),k,1,3)", "0.85167741414263"),
		("Define rr()=rand()", "Done"),
		("{rr(),rr()}", "{0.12721575514425,0.62190791754173}"),
	];
	session(CalculationMode::Auto, &rows);
	// The last value is worked out first.
	session(
		CalculationMode::Auto,
		&[
			("RandSeed 1", "Done"),
			("[rand(),rand()]", "[[0.85590059710918,0.74556077277122]]"),
			("RandSeed 1", "Done"),
			("max(rand(),0)-rand()", "-0.11033982433796"),
			("RandSeed 1", "Done"),
			("rand()/rand()", "0.87108336562606"),
			("RandSeed 1", "Done"),
			("round(rand(),1)+10*randInt(1,6)", "60.7"),
			("RandSeed 1", "Done"),
			("augment({rand()},{rand()})", "{0.85590059710918,0.74556077277122}"),
			("RandSeed 1", "Done"),
			(
				"[[rand(),rand()][rand(),rand()]]",
				"[[0.46922918798057,0.22536006168482][0.85590059710918,0.74556077277122]]",
			),
			("RandSeed 38", "Done"),
			("randPoly(x,1)", "x-3"),
			("rand()", "0.83070663290042"),
		],
	);
	session(
		CalculationMode::Exact,
		&[
			("RandSeed 1", "Done"),
			("rand()", "37278038638561/50000000000000"),
			("round(randNorm(0,1),11)", "-0.39849650424"),
			(
				"rand(2)",
				"{46922918798057/100000000000000,3433451068247/5000000000000}",
			),
		],
	);
	session(
		CalculationMode::Approximate,
		&[
			("RandSeed 1", "Done"),
			("rand()", "0.74556077277122"),
			("randInt(1,6,4)", "{6.,2.,3.,5.}"),
		],
	);
}

#[test]
fn a_typed_large_number_is_an_infinite_bound() {
	session(
		CalculationMode::Auto,
		&[
			("round(normCdf(−9\u{F000}999,1.2,0,1),6)", "0.88493"),
			("round(normCdf(1,9\u{F000}999),6)", "0.158655"),
			("round(tCdf(−9\u{F000}999,1.5,10),6)", "0.917746"),
			("round(χ²Cdf(3,9\u{F000}999,2),6)", "0.22313"),
			("round(FCdf(3,9\u{F000}999,2,8),6)", "0.106622"),
			("round(normCdf(−∞,1.2,0,1),6)", "0.88493"),
		],
	);
}

/// Exact values and mpmath's; TI gives the same six digits. An integral over a pole has no value.
#[test]
fn numeric_integrals_are_one_number() {
	for calculation in [
		CalculationMode::Auto,
		CalculationMode::Exact,
		CalculationMode::Approximate,
	] {
		session(
			calculation,
			&[
				("Define f2(x,y)=x*y", "Done"),
				(
					"a:=3",
					if calculation == CalculationMode::Approximate {
						"3."
					} else {
						"3"
					},
				),
				("round(nInt(x^2,x,0,1),9)", "0.333333333"),
				("round(nInt(1/√(x),x,0,1),9)", "2."),
				("round(nInt(√(4-x^2),x,−2,2),9)", "6.283185307"),
				("round(nInt(ln(x),x,0,1),9)", "-1."),
				("round(nInt(a*x,x,0,2),9)", "6."),
				("round(nInt(ℯ^(−x^2),x,−∞,∞),9)", "1.772453851"),
				("round(nInt(nInt(f2(x,y),y,0,1),x,0,1),9)", "0.25"),
				("round(nInt(nInt(abs(x-y),y,0,1),x,0,1),9)", "0.333333333"),
				("nInt(1/x,x,−1,1)", "undef"),
				("nInt(1/x,x,−1,2)", "undef"),
				("nInt(1/x,x,0,1)", "undef"),
				("nInt(1/(x-0.3)^2,x,0,1)", "undef"),
				("nInt(1/x,x,−1,1)+y", "undef"),
				("nInt(1/t,t,−1,x)|x=1", "undef"),
				("round(nInt(normPdf(x),x,−1,1),9)", "0.682689492"),
				("nInt(x,x,0)", "Error: Too few arguments"),
				("nInt(x,1,0,1)", "Error: Argument must be a variable name."),
				(
					"nInt(uu*x,x,0,1)",
					if calculation == CalculationMode::Approximate {
						"nInt(uu*x,x,0.,1.)"
					} else {
						"nInt(uu*x,x,0,1)"
					},
				),
			],
		);
	}
}

#[test]
fn a_list_of_decimals_that_ends_early_has_a_warning() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	cas.show_warnings(true);
	for (entry, warnings) in [
		("solve(tan(x)=x,x)", vec![10007]),
		("solve(tan(x)=x,x)|x>0", vec![10007]),
		("solve(sin(x)+ℯ^(x)=0,x)", vec![10007]),
		("solve(tan(x)=x,x)|0≤x≤10", vec![]),
		("solve(sin(x)=0,x)", vec![]),
	] {
		let o = cas
			.evaluate(&parse(entry).unwrap(), &DisplaySettings::default())
			.unwrap();
		assert_eq!(o.warnings, warnings, "{entry}");
	}
}

/// TI's warning for ln(x)-ln(x) and (x^2-1)/(x-1), none for the others.
#[test]
fn an_answer_with_values_at_more_places_has_a_warning() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	cas.show_warnings(true);
	for (entry, value, wide) in [
		("ln(x)-ln(x)", "0", true),
		("(x^2-1)/(x-1)", "x+1", true),
		("(x+1)*(x-1)/(x-1)+x-3", "2*x-2", true),
		("√(x)^2", "x", true),
		("(x^2-200*x+10000)/(x-100)^2", "1", true),
		("√(x^2)", "abs(x)", false),
		("(x^2+1)/(x^2+1)", "1", false),
		("1/(x*y)", "1/(x*y)", false),
		("a/b/c", "a/(b*c)", false),
		("(sin(x))^2+(cos(x))^2", "1", false),
		("k:=3", "3", false),
		("ln(k)-ln(k)", "0", false),
		("(k^2-1)/(k-1)", "4", false),
	] {
		let o = cas
			.evaluate(&parse(entry).unwrap(), &DisplaySettings::default())
			.unwrap();
		assert_eq!(to_linear(&o.display), value, "{entry}");
		assert_eq!(o.warnings, vec![10009; usize::from(wide)], "{entry}");
	}
}

/// The value of an integral that does not settle comes with TI's warning, or not at all. mpmath: 0.504067061906928.
#[test]
fn a_doubtful_integral_has_a_warning() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	let answer = |cas: &mut GiacCas, entry: &str| {
		let o = cas
			.evaluate(&parse(entry).expect(entry), &DisplaySettings::default())
			.expect(entry);
		(to_linear(&o.display), o.warnings)
	};
	let doubtful = "nInt(sin(1/x),x,0,1)";
	assert_eq!(answer(&mut cas, doubtful), ("0.504067".into(), vec![]));
	cas.show_warnings(true);
	for (entry, value, warnings) in [
		("round(nInt(sin(1/x),x,0,1),5)", "0.50407", vec![10_003]),
		("warnCodes(round(nInt(sin(1/x),x,0,1),5),w)", "0.50407", vec![10_003]),
		("w", "{10003}", vec![]),
		("nInt(x^2,x,0,1)", "0.333333", vec![]),
		("nInt(1/x,x,−1,1)", "undef", vec![]),
		("nInt(1/x,x,0,1)", "undef", vec![]),
		("nInt(1/x,x,1,∞)", "undef", vec![]),
		("nInt(sin(1000*x),x,0,100)", "0.001999", vec![]),
		("nInt(sin(x)/x,x,0,∞)", "1.5708", vec![]),
	] {
		assert_eq!(answer(&mut cas, entry), (value.to_owned(), warnings), "{entry}");
	}
}

/// A number may be past the range of an `f64` on the way to the answer. mpmath's values.
#[test]
fn long_numbers_inside_a_calculation_count() {
	for calculation in [CalculationMode::Auto, CalculationMode::Approximate] {
		session(
			calculation,
			&[
				("round(approx(10^400/10^399),9)", "10."),
				("round(approx(7^400/3^800)*10^44,9)", "2.19893418"),
				("round(approx(nCr(2000,1000)/2^2000),9)", "0.017839011"),
				// TI's 1000! is ∞ in Approximate mode.
				(
					"round(ln(1000!)*1.,6)",
					if calculation == CalculationMode::Auto {
						"5912.128178"
					} else {
						"∞"
					},
				),
				("round(approx(log(10^400)),9)", "400."),
				("Define s=sum(seq(1/k,k,1,1000))", "Done"),
				("round(nInt(s*x,x,0,1),9)", "3.74273543"),
				// 1.ᴇ400, less its ᴇ.
				("10^400*1.", "1.400"),
				("10^1000*1.", "Error: Overflow"),
			],
		);
	}
}

/// Numeric commands follow a name that holds an expression or an exact number, whatever the variable holds.
#[test]
fn numeric_commands_follow_stored_expressions() {
	session(
		CalculationMode::Auto,
		&[
			("a:=x^2+1", "x^2+1"),
			("b:=2*a", "2*(x^2+1)"),
			("k:=√(2)", "√(2)"),
			("nInt(a,x,0,3)", "12."),
			("nInt(b,x,0,3)", "24."),
			("nInt(k*x,x,0,k)", "1.4142135623731"),
			("nDerivative(a,x=2)", "4"),
			("round(nfMin(a,x,−2,2),4)", "0."),
			("x:=5", "5"),
			("nInt(a,x,0,3)", "12."),
			("nDerivative(a,x=2)", "4"),
		],
	);
}

/// TI's answers: 5.0000000000345 where the bound is 5, and 3, −3 inside.
#[test]
fn a_minimum_keeps_to_one_bound() {
	session(
		CalculationMode::Auto,
		&[
			("nfMin((z-4)^2,z)|z>5", "5."),
			("nfMin((z-x)^2,z)|x=4 and z>5", "5."),
			("nfMin((z-x)^2,z)|z>5 and x=4", "5."),
			("nfMax(-(z-x)^2,z)|x=4 and z>5", "5."),
			("nfMin((z-4)^2,z)|z<3", "3."),
			("nfMin((z-4)^2,z)|z>5 and z<9", "5."),
			("nfMin((z-2000)^2,z)|z>1500", "2000."),
			("nfMin((z-4)^2,z)", "4."),
			("x:=4", "4"),
			("nfMin((z-x)^2,z)|z>5", "5."),
		],
	);
}

/// `nDerivative` has every digit, as in TI (6 for x² at 3, π/180 for sin at 0°), also without a formula.
#[test]
fn temperatures_have_every_digit() {
	let rows = [
		("tmpCnv({29,95}*_°F,_°C)", "{-1.6666666666667*_°C,35.*_°C}"),
		("tmpCnv(26*_°F,_°K)", "269.81666666667*_°K"),
		("tmpCnv(273*_°K,_°C)", "-0.15*_°C"),
		("ΔtmpCnv(29*_°F,_°C)", "16.111111111111*_°C"),
		("a:=51", "51"),
		("tmpCnv(a*_°F,_°C)", "10.555555555556*_°C"),
		("a*_°F▶_°C", "10.555555555556*_°C"),
		("tmpCnv(x*_°C,_°F)", "(1.8*x+32.)*_°F"),
	];
	session(CalculationMode::Auto, &rows);
	let rows = [
		("tmpCnv(95*_°F,_°C)", "35.*_°C"),
		("tmpCnv(109*_°F,_°C)", "42.777777777778*_°C"),
	];
	session(CalculationMode::Approximate, &rows);
}

#[test]
fn numeric_derivatives_have_every_digit() {
	session(
		CalculationMode::Auto,
		&[
			("nDerivative(x^2,x=3)", "6"),
			("nDerivative(x^3,x=2)", "12"),
			("nDerivative(x^3,x=2,2)", "12"),
			("nDerivative(x^3,x)|x=2", "12"),
			("nDerivative(sin(1000*x),x=0.001)", "540.30230586814"),
			("nDerivative(abs(x),x=1)", "1"),
			("nDerivative(abs(x),x)|x=0", "undef"),
			("nDerivative(√(x-1),x)|x=1", "undef"),
			("nDerivative(x^(1/3),x=0)", "undef"),
			("nDerivative(x^3,x=2,3)", "Error: Argument Error"),
			// Another formula on each side: a value only where the slopes meet.
			("nDerivative(when(x<1,x,x^2),x=1)", "undef"),
			("nDerivative(when(x<1,x,x^2),x=1,2)", "undef"),
			("nDerivative(when(x<1,x,x+1),x=1)", "undef"),
			("nDerivative(piecewise(-x,x<0,x),x=0)", "undef"),
			("nDerivative(piecewise(x^2,x<1,2*x-1),x=1)", "2"),
			("nDerivative(when(x<1,x,x^2),x=3)", "6"),
			("nDerivative(abs(x),x=0,2)", "undef"),
			("nDerivative(floor(x),x=1)", "undef"),
			("nDerivative(floor(x),x=1.5)", "0."),
			("nDerivative(sign(x),x=0)", "undef"),
			("nDerivative(sign(x)*x,x=0)", "undef"),
			("nDerivative(ℯ^(x),x=800)", "\u{F03F}^800"),
			("nDerivative(d(x^3,x),x=2)", "12"),
			("nDerivative(x^2+yy,x=2)", "4"),
			("nDerivative(abs(x)+yy,x=0)", "undef"),
			("nDerivative(when(x<1,x,x^2)+yy,x=1)", "undef"),
			("nDerivative(nCr(5,x),x=2)", "10/3"),
			("nDerivative(1/x,x=0.000001)", "-1000000000000."),
			("nDerivative(x^2,x=0)", "0"),
			("nDerivative(sin(x),x=1000000)", "cos(1000000)"),
			("Define g(x)=x^3", "Done"),
			("nDerivative(g(x),x=2)", "12"),
			("round(nDerivative(x!,x=2),8)", "1.84556867"),
			("x:=5", "5"),
			("nDerivative(x^3,x=2)", "12"),
			("nDerivative(x^3,x)", "75"),
		],
	);
}

/// TI makes lists of 10,000 elements.
#[test]
fn long_lists_have_ti_s_limit() {
	session(
		CalculationMode::Auto,
		&[
			("sum(seq(k,k,1,10000))", "50005000"),
			("seq(k,k,1,65535)", "Error: Resource exhaustion"),
			("dim(newList(3000))", "3000"),
			("newList(100000)", "Error: Domain error"),
			("newMat(1000,100)", "Error: Resource exhaustion"),
		],
	);
}
