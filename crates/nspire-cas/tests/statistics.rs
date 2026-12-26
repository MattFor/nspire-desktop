//! Statistics and distributions through the `Cas` API, checked against TI-Nspire CX CAS Student Software 6.3.
//!
//! Every expected display below was produced by TI's own software (the oracle runs of `docs/editor-design.md`
//! §9.2) for inputs written for these tests: the distributions, `OneVar`/`TwoVar`, the regressions with
//! `stat.results`, every z/t test and interval, the proportion tests, χ² and the category/include rules, and
//! `getVarInfo()` with TI's internal `stat.stat` function. The exceptions are the `…_by_hand` tests, whose values were worked out from the textbook
//! formulas, and `iterative_fits_recover_exact_data`, whose values are the parameters of exact data.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::format::DisplaySettings;
use nspire_math::{MathNode, Notation, PrintOptions, parse, to_linear_with};

fn plain(n: &MathNode) -> String {
	to_linear_with(
		n,
		&PrintOptions {
			notation: Notation::Plain,
			explicit_fractions: true,
		},
	)
}

/// Run entries in one problem and compare each display with TI's.
fn session(cas: &mut GiacCas, rows: &[(&str, &str)]) {
	let s = DisplaySettings::default();
	let mut failures = Vec::new();
	for (input, want) in rows {
		let entry = parse(input).unwrap_or_else(|e| panic!("{input:?} does not parse: {e}"));
		let got = match cas.evaluate(&entry, &s) {
			Ok(o) => plain(&o.display),
			Err(e) => e.display(),
		};
		let want = if want.starts_with("Error:") {
			(*want).to_owned()
		} else {
			parse(want).map(|n| plain(&n)).unwrap_or_else(|_| (*want).to_owned())
		};
		if got != want {
			failures.push(format!("{input}\n  got  {got}\n  want {want}"));
		}
	}
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn with_giac() -> Option<GiacCas> {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return None;
	}
	let mut cas = GiacCas::new();
	// A busy machine must not turn an answer into Break.
	cas.set_timeout(std::time::Duration::from_secs(300));
	Some(cas)
}

#[test]
fn distributions_need_no_engine() {
	session(
		&mut GiacCas::with_program(None),
		&[
			("normPdf({0,1,2})", "{0.398942,0.241971,0.053991}"),
			("normCdf(−1,1)", "0.682689"),
			("normCdf(−∞,1.96)", "0.975002"),
			("normCdf(0,2,1,2)", "0.382925"),
			("invNorm(0.975)", "1.95996"),
			("invNorm(0.3,10,2)", "8.9512"),
			("tPdf(1,5)", "0.21968"),
			("tCdf(−2,2,10)", "0.926612"),
			("invt(0.95,7)", "1.89458"),
			("χ²Pdf(2,3)", "0.207554"),
			("χ²Cdf(0,3.84,1)", "0.949956"),
			("invχ²(0.95,2)", "5.99146"),
			("\u{F021}Pdf(1.5,3,10)", "0.243388"),
			("\u{F021}Cdf(0,2,3,10)", "0.821993"),
			("inv\u{F021}(0.95,3,10)", "3.70826"),
			("binomPdf(10,0.3,4)", "0.200121"),
			("binomPdf(4,0.5)", "{0.0625,0.25,0.375,0.25,0.0625}"),
			("binomCdf(10,0.3,2,5)", "0.803343"),
			("binomCdf(10,0.3,4)", "0.849732"),
			("binomCdf(3,0.5)", "{0.125,0.5,0.875,1.}"),
			("invBinom(0.6,10,0.3)", "3"),
			("invBinomN(0.6,0.3,3)", "11"),
			("poissPdf(3.2,2)", "0.208702"),
			("poissCdf(3.2,1,4)", "0.73985"),
			("poissCdf(3.2,3)", "0.60252"),
			("geomPdf(0.2,3)", "0.128"),
			("geomCdf(0.2,2,5)", "0.47232"),
			("geomCdf(0.2,4)", "0.5904"),
			("normPdf(1/2)", "0.352065"),
			("binomPdf(4,1/2,2)", "0.375"),
		],
	);
}

/// `OneVar n,X1,…,Xn`: a column for each list. TI's variables hold the last list, and it takes lists of different
/// lengths.
#[test]
fn one_variable_statistics_of_several_lists() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("a:={1,2,3,4,5}", "{1,2,3,4,5}"),
			("b:={4,5,9,2,6}", "{4,5,9,2,6}"),
			("c:={1,1,2,1,1}", "{1,1,2,1,1}"),
			("OneVar 2,a,b", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"One-Variable Statistics\",\"_____\"][\"\u{F003}\",3.,5.2][\"Σx\",15.,26.][\"Σx²\",55.,162.][\"sx\u{A0}:= s\u{F043}₋₁x\",1.58114,2.58844][\"σx\u{A0}:= σ\u{F043}x\",1.41421,2.31517][\"n\",5.,5.][\"MinX\",1.,2.][\"Q₁X\",1.5,3.][\"MedianX\",3.,5.][\"Q₃X\",4.5,7.5][\"MaxX\",5.,9.][\"SSX\u{A0}:= Σ(x-\u{F003})²\",10.,26.8]]",
			),
			(
				"stat.values",
				"[[\"One-Variable Statistics\",\"_____\"][3.,5.2][15.,26.][55.,162.][1.58114,2.58844][1.41421,2.31517][5.,5.][1.,2.][1.5,3.][3.,5.][4.5,7.5][5.,9.][10.,26.8]]",
			),
			("{stat.\u{F003},stat.Σx,stat.sx,stat.MedianX}", "{5.2,26.,2.58844,5.}"),
			("OneVar 1+1,a,{4,5,_,2}", "Done"),
			("stat.n", "3."),
			("OneVar 20,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,b", "Done"),
			("dim(stat.results)", "{13,21}"),
			("OneVar 3,{1,2,3},{4,5,9},{1}", "Done"),
			("stat.results[2]", "[[\"\u{F003}\",2.,6.,1.]]"),
			("stat.sx", "undef"),
			// Without a number, or with 1, the second list has the frequencies.
			("OneVar a,b", "Done"),
			("stat.n", "26."),
			("OneVar 1,a,b", "Done"),
			("stat.n", "26."),
			("OneVar 1,a,,c,{1}", "Done"),
			("stat.n", "4."),
			("OneVar 2,a", "Error: Too few arguments"),
			("OneVar 3,a,b", "Error: Too few arguments"),
			("OneVar 2,a,b,a", "Error: Too many arguments"),
			(
				"OneVar 21,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a,a",
				"Error: Too many arguments",
			),
			("OneVar 0,a", "Error: Domain error"),
			("OneVar 1.5,a,b", "Error: Domain error"),
			("OneVar −1,a", "Error: Domain error"),
			("OneVar 2,a,3", "Error: Argument must be a list"),
			("OneVar 2,a,{\"p\"}", "Error: Domain error"),
			(
				"OneVar 2,a,{}",
				"Error: Dimension Error. Not enough elements in the lists",
			),
		],
	);
}

/// The place of the frequencies stays empty where categories follow.
#[test]
fn an_empty_place_before_the_categories() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("a:={1,2,3,4,5}", "{1,2,3,4,5}"),
			("b:={2,3,4,5,6}", "{2,3,4,5,6}"),
			("c:={1,1,2,1,1}", "{1,1,2,1,1}"),
			("OneVar {1,2,3},,{1,1,2},{1}", "Done"),
			("{stat.n,stat.Σx}", "{2.,3.}"),
			("OneVar a,,c", "Done"),
			("stat.n", "5."),
			("FiveNumSummary a,,c,{1}", "Done"),
			("{stat.Q₁X,stat.MaxX}", "{1.5,5.}"),
			("TwoVar a,b,,c,{1}", "Done"),
			("{stat.n,stat.Σxy}", "{4.,58.}"),
			("LinRegMx a,b,,c,{1}", "Done"),
			("{stat.m,stat.b}", "{1.,1.}"),
			("MedMed a,b,,c,{1}", "Done"),
			("stat.m", "1."),
			("OneVar a,,,{1}", "Error: Argument must be a list"),
			("OneVar a,", "Error: Too few arguments"),
			("TwoVar a,b,", "Error: Too few arguments"),
			("TwoVar 3,4", "Error: Argument must be a list"),
			("FiveNumSummary 3", "Error: Argument must be a list"),
			("MedMed {1,1,2},{3,1,6}", "Error: Argument error"),
			("ANOVA2way {1,2,3,4},{2,4,1,5},2", "Done"),
			("stat.results[2,1]", "\"\u{F021}Col\""),
		],
	);
}

/// Frequencies of a billion and more cost no memory: `OneVar {1,2},{1E12,1}` is no list of 10¹² numbers.
#[test]
fn huge_frequencies() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("OneVar {1,2},{1E12,1}", "Done"),
			("stat.MedianX", "1."),
			("stat.MaxX", "2."),
			("FiveNumSummary {1,2},{1,1E20}", "Done"),
			("stat.Q₁X", "2."),
			("TwoVar {1,2},{3,4},{1E9,1}", "Done"),
			("stat.MedianY", "3."),
			("MedMed {1,2,3},{2,4,6},{1E20,1E20,1E20}", "Done"),
			("stat.m", "2."),
			("freqTable▶list({1,2},{2,1})", "{1,1,2}"),
			("freqTable▶list({1},{1E5})", "Error: Resource exhaustion"),
			("freqTable▶list({1},{1E20})", "Error: Resource exhaustion"),
			("freqTable▶list({1},{1.5})", "Error: Domain error"),
			("freqTable▶list({1},{-1})", "Error: Domain error"),
			("npv(10,-100,{50,60},{2,1E12})", "Error: Domain error"),
		],
	);
}

#[test]
fn one_and_two_variable_statistics() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("OneVar {1,2,3,4,5,6,7}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"One-Variable Statistics\"][\"\u{F003}\",4.][\"Σx\",28.][\"Σx²\",140.][\"sx\u{A0}:= s\u{F043}₋₁x\",2.16025][\"σx\u{A0}:= σ\u{F043}x\",2.][\"n\",7.][\"MinX\",1.][\"Q₁X\",2.][\"MedianX\",4.][\"Q₃X\",6.][\"MaxX\",7.][\"SSX\u{A0}:= Σ(x-\u{F003})²\",28.]]",
			),
			("OneVar {2,4,4,5,7,9},{1,2,1,1,3,1}", "Done"),
			(
				"stat.values",
				"[[\"One-Variable Statistics\"][5.44444][49.][305.][2.18581][2.0608][9.][2.][4.][5.][7.][9.][38.2222]]",
			),
			("TwoVar {1,2,3,4,5},{2,4,5,4,5}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Two-Variable Statistics\"][\"\u{F003}\",3.][\"Σx\",15.][\"Σx²\",55.][\"sx\u{A0}:= s\u{F043}₋₁x\",1.58114][\"σx\u{A0}:= σ\u{F043}x\",1.41421][\"n\",5.][\"\u{F004}\",4.][\"Σy\",20.][\"Σy²\",86.][\"sy\u{A0}:= s\u{F043}₋₁y\",1.22474][\"σy\u{A0}:= σ\u{F043}y\",1.09545][\"Σxy\",66.][\"r\",0.774597][\"MinX\",1.][\"Q₁X\",1.5][\"MedianX\",3.][\"Q₃X\",4.5][\"MaxX\",5.][\"MinY\",2.][\"Q₁Y\",3.][\"MedianY\",4.][\"Q₃Y\",5.][\"MaxY\",5.][\"SSX\u{A0}:= Σ(x-\u{F003})²\",10.][\"SSY\u{A0}:= Σ(y-\u{F004})²\",6.]]",
			),
			("OneVar {1,2,3,4,5,6,7}", "Done"),
			(
				"getVarInfo()",
				"[[stat.MaxX,\"NUM\",\"\",0][stat.MedianX,\"NUM\",\"\",0][stat.MinX,\"NUM\",\"\",0][stat.n,\"NUM\",\"\",0][stat.Q₁X,\"NUM\",\"\",0][stat.Q₃X,\"NUM\",\"\",0][stat.results,\"MAT\",\"\",0][stat.SSX,\"NUM\",\"\",0][stat.stat,\"FUNC\",\"\",0][stat.sx,\"NUM\",\"\",0][stat.values,\"MAT\",\"\",0][stat.Σx,\"NUM\",\"\",0][stat.Σx²,\"NUM\",\"\",0][stat.σx,\"NUM\",\"\",0][stat.\u{F003},\"NUM\",\"\",0]]",
			),
			("TwoVar {1,2,3,4,5},{2,4,5,4,5}", "Done"),
			(
				"getVarInfo()",
				"[[stat.MaxX,\"NUM\",\"\",0][stat.MaxY,\"NUM\",\"\",0][stat.MedianX,\"NUM\",\"\",0][stat.MedianY,\"NUM\",\"\",0][stat.MinX,\"NUM\",\"\",0][stat.MinY,\"NUM\",\"\",0][stat.n,\"NUM\",\"\",0][stat.Q₁X,\"NUM\",\"\",0][stat.Q₁Y,\"NUM\",\"\",0][stat.Q₃X,\"NUM\",\"\",0][stat.Q₃Y,\"NUM\",\"\",0][stat.r,\"NUM\",\"\",0][stat.results,\"MAT\",\"\",0][stat.SSX,\"NUM\",\"\",0][stat.SSY,\"NUM\",\"\",0][stat.stat,\"FUNC\",\"\",0][stat.sx,\"NUM\",\"\",0][stat.sy,\"NUM\",\"\",0][stat.values,\"MAT\",\"\",0][stat.Σx,\"NUM\",\"\",0][stat.Σxy,\"NUM\",\"\",0][stat.Σx²,\"NUM\",\"\",0][stat.Σy,\"NUM\",\"\",0][stat.Σy²,\"NUM\",\"\",0][stat.σx,\"NUM\",\"\",0][stat.σy,\"NUM\",\"\",0][stat.\u{F003},\"NUM\",\"\",0][stat.\u{F004},\"NUM\",\"\",0]]",
			),
		],
	);
}

#[test]
fn regressions_and_their_equation() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("LinRegMx {1,2,3,4,5},{4,8,11,14,17},1", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Linear Regression (mx+b)\"][\"RegEqn\",\"m*x+b\"][\"m\",3.2][\"b\",1.2][\"r²\",0.996109][\"r\",0.998053][\"Resid\",\"{...}\"]]",
			),
			("stat.RegEqn(10)", "33.2"),
			("LinRegBx {1,2,3,4,5},{4,8,11,14,17}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Linear Regression (a+bx)\"][\"RegEqn\",\"a+b*x\"][\"a\",1.2][\"b\",3.2][\"r²\",0.996109][\"r\",0.998053][\"Resid\",\"{...}\"]]",
			),
			("QuadReg {1,2,3,4,5},{1,4,10,15,26}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Quadratic Regression\"][\"RegEqn\",\"a*x^2+b*x+c\"][\"a\",1.07143][\"b\",−0.328571][\"c\",0.4][\"R²\",0.993274][\"Resid\",\"{...}\"]]",
			),
			("ExpReg {1,2,3,4,5},{2,4,9,15,33}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Exponential Regression\"][\"RegEqn\",\"a*b^x\"][\"a\",1.01786][\"b\",1.9994][\"r²\",0.996353][\"r\",0.998175][\"Resid\",\"{...}\"][\"ResidTrans\",\"{...}\"]]",
			),
			("LnReg {1,2,3,4,5},{2,4,5,6,6.5}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Logarithmic Regression\"][\"RegEqn\",\"a+b*ln(x)\"][\"a\",2.00704][\"b\",2.81249][\"r²\",0.998337][\"r\",0.999168][\"Resid\",\"{...}\"][\"ResidTrans\",\"{...}\"]]",
			),
			("PowerReg {1,2,3,4,5},{2,5,9,15,21}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Power Regression\"][\"RegEqn\",\"a*x^b\"][\"a\",1.91091][\"b\",1.46517][\"r²\",0.996858][\"r\",0.998428][\"Resid\",\"{...}\"][\"ResidTrans\",\"{...}\"]]",
			),
			("MedMed {1,2,3,4,5,6,7},{2,3,5,4,7,8,8}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Median-Median Line\"][\"RegEqn\",\"m*x+b\"][\"m\",1.1][\"b\",0.766667][\"Resid\",\"{...}\"]]",
			),
			("CubicReg {1,2,3,4,5,6},{1,3,2,5,7,6}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Cubic Regression\"][\"RegEqn\",\"a*x^3+b*x^2+c*x+d\"][\"a\",−0.138889][\"b\",1.40476][\"c\",−2.88492][\"d\",3.][\"R²\",0.864796][\"Resid\",\"{...}\"]]",
			),
			("QuartReg {1,2,3,4,5,6,7},{1,3,2,5,7,6,9}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Quartic Regression\"][\"RegEqn\",\"a*x^4+b*x^3+c*x^2+d*x+e\"][\"a\",0.022727][\"b\",−0.363636][\"c\",2.][\"d\",−3.11364][\"e\",2.71429][\"R²\",0.892013][\"Resid\",\"{...}\"]]",
			),
			("ExpReg {1,2,3,4,5},{2,4,9,15,33}", "Done"),
			("stat.ResidTrans", "{−0.017402,−0.017103,0.10098,−0.081042,0.014567}"),
			("PowerReg {1,2,3,4,5},{2,5,9,15,21}", "Done"),
			("stat.ResidTrans", "{0.045565,−0.05372,−0.060007,0.029316,0.038846}"),
			("LnReg {1,2,3,4,5},{2,4,5,6,6.5}", "Done"),
			("stat.ResidTrans", "{−0.007043,0.043486,−0.096882,0.094014,−0.033576}"),
		],
	);
}

#[test]
fn one_sample_tests_and_intervals() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("zTest 0,1,{1.2,0.5,−0.3,0.8,1.1,0.9},1,0", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"z Test\"][\"Alternate Hyp\",\"μ ≠ μ0\"][\"z\",1.71464][\"PVal\",0.086411][\"\u{F003}\",0.7][\"sx\u{A0}:= s\u{F043}₋₁x\",0.547723][\"n\",6.][\"σ\",1.]]",
			),
			(
				"getVarInfo()",
				"[[stat.n,\"NUM\",\"\",0][stat.PVal,\"NUM\",\"\",0][stat.results,\"MAT\",\"\",0][stat.stat,\"FUNC\",\"\",0][stat.sx,\"NUM\",\"\",0][stat.values,\"MAT\",\"\",0][stat.z,\"NUM\",\"\",0][stat.\u{F003},\"NUM\",\"\",0]]",
			),
			("zTest 0.5,1,0.7,20,1", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"z Test\"][\"Alternate Hyp\",\"μ > μ0\"][\"z\",0.894427][\"PVal\",0.185547][\"\u{F003}\",0.7][\"n\",20.][\"σ\",1.]]",
			),
			("tTest 0,{1.2,0.5,−0.3,0.8,1.1,0.9},1,0", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"t Test\"][\"Alternate Hyp\",\"μ ≠ μ0\"][\"t\",3.1305][\"PVal\",0.025943][\"df\",5.][\"\u{F003}\",0.7][\"sx\u{A0}:= s\u{F043}₋₁x\",0.547723][\"n\",6.]]",
			),
			("tTest 0.5,0.7,0.4,20,−1", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"t Test\"][\"Alternate Hyp\",\"μ < μ0\"][\"t\",2.23607][\"PVal\",0.98123][\"df\",19.][\"\u{F003}\",0.7][\"sx\u{A0}:= s\u{F043}₋₁x\",0.4][\"n\",20.]]",
			),
			("zInterval 1,{1.2,0.5,−0.3,0.8,1.1,0.9},1,0.95", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"z Interval\"][\"CLower\",−0.100152][\"CUpper\",1.50015][\"\u{F003}\",0.7][\"ME\",0.800152][\"sx\u{A0}:= s\u{F043}₋₁x\",0.547723][\"n\",6.][\"σ\",1.]]",
			),
			("tInterval {1.2,0.5,−0.3,0.8,1.1,0.9},1,0.9", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"t Interval\"][\"CLower\",0.249421][\"CUpper\",1.15058][\"\u{F003}\",0.7][\"ME\",0.450579][\"df\",5.][\"sx\u{A0}:= s\u{F043}₋₁x\",0.547723][\"n\",6.]]",
			),
			(
				"getVarInfo()",
				"[[stat.CLower,\"NUM\",\"\",0][stat.CUpper,\"NUM\",\"\",0][stat.df,\"NUM\",\"\",0][stat.ME,\"NUM\",\"\",0][stat.n,\"NUM\",\"\",0][stat.results,\"MAT\",\"\",0][stat.stat,\"FUNC\",\"\",0][stat.sx,\"NUM\",\"\",0][stat.values,\"MAT\",\"\",0][stat.\u{F003},\"NUM\",\"\",0]]",
			),
		],
	);
}

#[test]
fn two_sample_tests_and_intervals() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			(
				"zTest_2Samp 1,1.5,{1.2,0.5,−0.3,0.8,1.1,0.9},{0.4,0.1,0.6,−0.2,0.3},1,1,0",
				"Done",
			),
			(
				"stat.results",
				"[[\"Title\",\"2-Sample z Test\"][\"Alternate Hyp\",\"μ1 ≠ μ2\"][\"z\",0.585777][\"PVal\",0.558025][\"\u{F003}1\",0.7][\"\u{F003}2\",0.24][\"sx1\",0.547723][\"sx2\",0.304959][\"n1\",6.][\"n2\",5.][\"σ1\",1.][\"σ2\",1.5]]",
			),
			(
				"tTest_2Samp {1.2,0.5,−0.3,0.8,1.1,0.9},{0.4,0.1,0.6,−0.2,0.3},1,1,0,0",
				"Done",
			),
			(
				"stat.results",
				"[[\"Title\",\"2-Sample t Test\"][\"Alternate Hyp\",\"μ1 ≠ μ2\"][\"t\",1.75629][\"PVal\",0.116995][\"df\",8.02394][\"\u{F003}1\",0.7][\"\u{F003}2\",0.24][\"sx1\",0.547723][\"sx2\",0.304959][\"n1\",6.][\"n2\",5.]]",
			),
			(
				"tTest_2Samp {1.2,0.5,−0.3,0.8,1.1,0.9},{0.4,0.1,0.6,−0.2,0.3},1,1,0,1",
				"Done",
			),
			(
				"stat.results",
				"[[\"Title\",\"2-Sample t Test\"][\"Alternate Hyp\",\"μ1 ≠ μ2\"][\"t\",1.66568][\"PVal\",0.130131][\"df\",9.][\"\u{F003}1\",0.7][\"\u{F003}2\",0.24][\"sx1\",0.547723][\"sx2\",0.304959][\"sp\",0.45607][\"n1\",6.][\"n2\",5.]]",
			),
			(
				"zInterval_2Samp 1,1.5,{1.2,0.5,−0.3,0.8,1.1,0.9},{0.4,0.1,0.6,−0.2,0.3}",
				"Done",
			),
			(
				"stat.results",
				"[[\"Title\",\"2-Sample z Interval\"][\"CLower\",−1.07912][\"CUpper\",1.99912][\"\u{F003}Diff\",0.46][\"ME\",1.53912][\"\u{F003}1\",0.7][\"\u{F003}2\",0.24][\"sx1\",0.547723][\"sx2\",0.304959][\"n1\",6.][\"n2\",5.][\"σ1\",1.][\"σ2\",1.5]]",
			),
			(
				"tInterval_2Samp {1.2,0.5,−0.3,0.8,1.1,0.9},{0.4,0.1,0.6,−0.2,0.3}",
				"Done",
			),
			(
				"stat.results",
				"[[\"Title\",\"2-Sample t Interval\"][\"CLower\",−0.143666][\"CUpper\",1.06367][\"\u{F003}Diff\",0.46][\"ME\",0.603666][\"df\",8.02394][\"\u{F003}1\",0.7][\"\u{F003}2\",0.24][\"sx1\",0.547723][\"sx2\",0.304959][\"n1\",6.][\"n2\",5.]]",
			),
			(
				"tInterval_2Samp {1.2,0.5,−0.3,0.8,1.1,0.9},{0.4,0.1,0.6,−0.2,0.3},1,1,0.95,1",
				"Done",
			),
			(
				"stat.results",
				"[[\"Title\",\"2-Sample t Interval\"][\"CLower\",−0.164727][\"CUpper\",1.08473][\"\u{F003}Diff\",0.46][\"ME\",0.624727][\"df\",9.][\"\u{F003}1\",0.7][\"\u{F003}2\",0.24][\"sx1\",0.547723][\"sx2\",0.304959][\"sp\",0.45607][\"n1\",6.][\"n2\",5.]]",
			),
		],
	);
}

#[test]
fn proportion_tests_and_intervals() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("zInterval_1Prop 12,40", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"1-Prop z Interval\"][\"CLower\",0.157987][\"CUpper\",0.442013][\"\u{F044}\",0.3][\"ME\",0.142013][\"n\",40.]]",
			),
			("zInterval_2Prop 12,40,20,50", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"2-Prop z Interval\"][\"CLower\",−0.296486][\"CUpper\",0.096486][\"\u{F044}Diff\",−0.1][\"ME\",0.196486][\"\u{F044}1\",0.3][\"\u{F044}2\",0.4][\"n1\",40.][\"n2\",50.]]",
			),
			("zTest_1Prop 0.5,12,40,0", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"1-Prop z Test\"][\"Alternate Hyp\",\"prop ≠ p0\"][\"z\",−2.52982][\"PVal\",0.011412][\"\u{F044}\",0.3][\"n\",40.]]",
			),
			("zTest_2Prop 12,40,20,50,0", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"2-Prop z Test\"][\"Alternate Hyp\",\"p1 ≠ p2\"][\"z\",−0.984798][\"PVal\",0.324723][\"\u{F044}1\",0.3][\"\u{F044}2\",0.4][\"\u{F044}\",0.355556][\"n1\",40.][\"n2\",50.]]",
			),
			(
				"getVarInfo()",
				"[[stat.n1,\"NUM\",\"\",0][stat.n2,\"NUM\",\"\",0][stat.PVal,\"NUM\",\"\",0][stat.results,\"MAT\",\"\",0][stat.stat,\"FUNC\",\"\",0][stat.values,\"MAT\",\"\",0][stat.z,\"NUM\",\"\",0][stat.\u{F044},\"NUM\",\"\",0][stat.\u{F044}1,\"NUM\",\"\",0][stat.\u{F044}2,\"NUM\",\"\",0]]",
			),
		],
	);
}

#[test]
fn chi_square_tests() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("χ²GOF {10,12,8,15},{11,11,11,12},3", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"χ² GOF\"][\"χ²\",1.75][\"PVal\",0.625875][\"df\",3.][\"CompList\",\"{...}\"]]",
			),
			("χ²2way [[10,20][30,25]]", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"χ² 2-way Test\"][\"χ²\",3.50589][\"PVal\",0.061151][\"df\",1.][\"ExpMatrix\",\"[...]\"][\"CompMatrix\",\"[...]\"]]",
			),
		],
	);
}

/// Pairs of entries in one problem that must show the same display.
fn agree(cas: &mut GiacCas, pairs: &[(&str, &str)]) {
	let s = DisplaySettings::default();
	let mut show = |input: &str| {
		let entry = parse(input).unwrap_or_else(|e| panic!("{input:?} does not parse: {e}"));
		cas.evaluate(&entry, &s)
			.map(|o| plain(&o.display))
			.unwrap_or_else(|e| e.display())
	};
	for (a, b) in pairs {
		let (x, y) = (show(a), show(b));
		assert_eq!(x, y, "{a} and {b}");
	}
}

#[test]
fn anova_and_the_f_test_by_hand() {
	let mut cas = GiacCas::with_program(None);
	session(
		&mut cas,
		&[
			// Means 2, 4, 7 (grand mean 4.4): SS = 2·2.4²+0.4²+2·2.6², SSError = 2+0+2; F(2,2) has P(F>f) = 1/(1+f).
			("ANOVA {1,3},{4},{6,8}", "Done"),
			("stat.SS", "25.2"),
			("stat.SSError", "4."),
			("stat.F", "6.3"),
			("stat.PVal", "0.136986"),
			("stat.sp", "1.41421"),
			// Flag 1: the samples {1,2,3} and {4,5,6} as {n, x̄, sx}; F = 13.5/1.
			("ANOVA {3,2,1},{3,5,1},1", "Done"),
			("stat.F", "13.5"),
			("stat.dfError", "4."),
			// Block design: column means 1.5, 3.5, 7, block means 3 and 5, grand mean 4, total SS 40.
			("ANOVA2way {1,2},{3,4},{5,9}", "Done"),
			("stat.SS", "31."),
			("stat.SSBlock", "6."),
			("stat.SSError", "3."),
			("stat.F", "10.3333"),
			("stat.PVal", "0.088235"),
			("stat.FBlock", "4."),
			("stat.s", "1.22474"),
			// Two factors (levRow 2), two replicates per cell: cell means 1.5, 3.5, 5.5, 8.
			("ANOVA2way {1,2,3,4},{5,6,7,9},2", "Done"),
			("stat.SSCol", "36.125"),
			("stat.SSRow", "10.125"),
			("stat.SSInteract", "0.125"),
			("stat.SSError", "3.5"),
			("stat.dfError", "4."),
			("stat.FRow", "11.5714"),
			// sx 1 and 2, F = 1/4 on (2,2) degrees of freedom: P(F<f) = f/(1+f) = 0.2.
			("FTest_2Samp {1,2,3},{1,3,5}", "Done"),
			("stat.F", "0.25"),
			("stat.PVal", "0.4"),
			("stat.sx2", "2."),
			("\u{F021}Test_2Samp 2,5,1,3", "Done"),
			("stat.F", "4."),
			("stat.dfNumer", "4."),
			("stat.dfDenom", "2."),
			("FiveNumSummary {5,1,4,2,3}", "Done"),
			(
				"stat.results",
				"[[\"Title\",\"Five-Number Summary\"][\"MinX\",1.][\"Q₁X\",1.5][\"MedianX\",3.][\"Q₃X\",4.5][\"MaxX\",5.]]",
			),
			// Pairs of lists: r = 5/√(2·114/9).
			(
				"corrMat({1,2,3},{2,4,7},{3,2,1})",
				"[[1.,0.993399,−1.][0.993399,1.,−0.993399][−1.,−0.993399,1.]]",
			),
		],
	);
}

#[test]
fn regression_tests_and_intervals_by_hand() {
	let mut cas = GiacCas::with_program(None);
	// y = 1+1.9x, residuals 0.1, 0.2, −0.7, 0.4: s = √0.35, SESlope = s/√5; with df 2, P(|T|>t) = 1−t/√(t²+2).
	session(
		&mut cas,
		&[
			("LinRegtTest {1,2,3,4},{3,5,6,9}", "Done"),
			("stat.a", "1."),
			("stat.b", "1.9"),
			("stat.s", "0.591608"),
			("stat.SESlope", "0.264575"),
			("stat.t", "7.18132"),
			("stat.PVal", "0.018844"),
			("stat.Resid", "{0.1,0.2,−0.7,0.4}"),
			("LinRegtIntervals {1,2,3,4},{3,5,6,9}", "Done"),
			("stat.ME", "1.13837"),
			("LinRegtIntervals {1,2,3,4},{3,5,6,9},1,1,2.5", "Done"),
			("stat.ŷ", "5.75"),
			("stat.SE", "0.295804"),
			("stat.SEPred", "0.661438"),
			// One X list: MultRegTests is the same line; leverage 1/4+(x−2.5)²/5.
			("MultRegTests {3,5,6,9},{1,2,3,4}", "Done"),
			("stat.F", "51.5714"),
			("stat.PVal", "0.018844"),
			("stat.R²", "0.962667"),
			("stat.adjR²", "0.944"),
			("stat.DW", "2.9"),
			("stat.SEList", "{0.724569,0.264575}"),
			("stat.Leverage", "{0.7,0.3,0.3,0.7}"),
			("stat.sResid", "{0.308607,0.404061,−1.41421,1.23443}"),
			("stat.CookDist", "{0.111111,0.034985,0.428571,1.77778}"),
			("MultRegIntervals {3,5,6,9},{1,2,3,4},{2.5}", "Done"),
			("stat.ŷ", "5.75"),
			("stat.SE", "0.295804"),
			// An exact plane y = 1+2·x1+3·x2.
			("MultReg {4,3,8,13},{0,1,2,3},{1,0,1,2}", "Done"),
			("stat.b0", "1."),
			("stat.b1", "2."),
			("stat.b2", "3."),
			("stat.R²", "1."),
			("stat.RegEqn(1,1)", "6."),
		],
	);
	agree(
		&mut cas,
		&[("LinRegtTest {1,2,3,4},{3,5,6,9}: stat.PVal", "2*tCdf(1.9/√(0.07),∞,2)")],
	);
}

#[test]
fn iterative_fits_recover_exact_data() {
	let mut cas = GiacCas::with_program(None);
	for entry in [
		"l1:=seq(k,k,0,9)",
		"l2:=2*sin(0.5*l1+0.3)+1",
		"l3:=10/(1+5*ℯ^(−1.*l1))",
		"l4:=l3+2",
	] {
		let n = parse(entry).unwrap_or_else(|e| panic!("{entry:?} does not parse: {e}"));
		cas.evaluate(&n, &DisplaySettings::default())
			.unwrap_or_else(|e| panic!("{entry}: {}", e.display()));
	}
	session(
		&mut cas,
		&[
			("SinReg l1,l2", "Done"),
			("stat.a", "2."),
			("stat.b", "0.5"),
			("stat.c", "0.3"),
			("stat.d", "1."),
			("Logistic l1,l3", "Done"),
			("stat.a", "5."),
			("stat.b", "1."),
			("stat.c", "10."),
			("LogisticD l1,l4", "Done"),
			("stat.a", "5."),
			("stat.c", "10."),
			("stat.d", "2."),
		],
	);
}

/// Tails against exact values: the lower tail on the other side, and ℯ^(−40)·41 for χ².
#[test]
fn small_tails_keep_their_digits() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("normCdf(8,∞)", "6.22096ᴇ−16"),
			("normCdf(−∞,−8)", "6.22096ᴇ−16"),
			("χ²Cdf(80,∞,4)/(41*ℯ^(−40.))", "1."),
			("zTest 0,1,9,1,1", "Done"),
			("stat.PVal", "1.12859ᴇ−19"),
			("χ²GOF {100,20,30},{50,50,50},2", "Done"),
			("stat.PVal/ℯ^(−38.)", "1."),
			("dbd(6.1500,7.1500)", "30"),
			("dbd(12.3199,1.0100)", "1"),
			("dbd(1506.00,1507.00)", "30"),
			("countIf({1,2,3.},3)", "1"),
			("countIf({0.5,1/2,1,x},0.5)", "2"),
			("countIf({x,y,x},x)", "2"),
			("sumIf({1,2.,2},2,{10,20,30})", "50"),
			("eigVc([[1,1][0,1]])", "[[1.,−1.][0.,2.22045ᴇ−16]]"),
			("eigVc([[2,0][0,2]])", "[[1.,0.][0.,1.]]"),
		],
	);
}

/// Counts from the entry line do not run for minutes or fill the memory.
#[test]
fn large_counts_answer_at_once() {
	let Some(mut cas) = with_giac() else { return };
	let start = std::time::Instant::now();
	session(
		&mut cas,
		&[
			("binomCdf(20000,0.5,10000,20000)", "0.502821"),
			("binomCdf(20000,0.5,0,20000)", "1."),
			("binomCdf(999999,0.5,0,999999)", "1."),
			("binomCdf(10^12,0.5,0,10^12)", "Error: Domain error"),
			("invBinom(0.3,20,0.4)", "7"),
			("binomCdf(20,0.4,0,6)", "0.250011"),
			("binomCdf(20,0.4,0,7)", "0.415893"),
			("invBinomN(0.01,0.1,3)", "97"),
			("binomPdf(2*10^6,0.5)", "Error: Resource exhaustion"),
			("amortTbl(10^9,60,10,5000,,,12,12)", "Error: Resource exhaustion"),
		],
	);
	for text in ["invBinom(0.5,10^12,0.5)", "invBinomN(0.01,0.000001,10^6)"] {
		let _ = cas.evaluate(&parse(text).unwrap(), &DisplaySettings::default());
	}
	assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

#[test]
fn categories_include_and_voids() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("l1:={1,3,4,5}: l2:={2,3,5,6.6}", "{2,3,5,6.6}"),
			("cat:={\"M\",\"M\",\"F\",\"F\"}: incl:={\"F\"}", "{\"F\"}"),
			("LinRegMx l1,l2,1,cat,incl", "Done"),
			("stat.Resid", "{_,_,0.,0.}"),
			("stat.XReg", "{_,_,4.,5.}"),
			(
				"stat.values",
				"[[\"Linear Regression (mx+b)\"][\"m*x+b\"][1.6][−1.4][1.][1.][\"{_,_,0.,0.}\"]]",
			),
		],
	);
}

/// Years as x, the US population as y: the fit is that of the same data with x from 0. The exact values come from
/// fractions.
#[test]
fn regressions_over_years_keep_their_digits() {
	let Some(mut cas) = with_giac() else { return };
	session(
		&mut cas,
		&[
			("zs:=seq(n,n,0,20): xs:=zs+2000: us:=zs+1000000000: 0", "0"),
			(
				"ys:={282.2,285,287.6,290.1,292.8,295.5,298.4,301.2,304.1,306.8,309.3,311.6,313.9,316.1,318.4,320.7,\
				 323.1,325.1,326.8,328.3,331.5}: 0",
				"0",
			),
			("CubicReg xs,ys", "Done"),
			("{stat.a*1000,stat.b,stat.c}", "{−0.802842,4.81562,−9625.6}"),
			("QuartReg xs,ys", "Done"),
			("{stat.a*1000,stat.b}", "{0.208112,−1.67402}"),
			("MultReg ys,xs,xs^2,xs^3", "Done"),
			("{stat.b0,stat.b1,stat.b2}", "{6.41173ᴇ6,−9625.6,4.81562}"),
			("LinRegMx us,ys", "Done"),
			("stat.m", "2.46519"),
			("QuadReg zs,ys", "Done"),
			("qa:=stat.a", "−0.025513"),
			("QuadReg us,ys", "Done"),
			("round(stat.a-qa,9)", "0."),
			("Logistic zs,ys", "Done"),
			("{stat.b,stat.c,stat.RegEqn(10)}", "{0.036751,394.679,308.956}"),
			("Logistic xs,ys", "Done"),
			("{stat.b,stat.c,stat.RegEqn(2010)}", "{0.036751,394.679,308.956}"),
			// a is ℯ^802, 0 for the falling one: the curve has its values all the same.
			("Logistic xs,approx(100/(1+@e^(−0.4*(xs-2005))))", "Done"),
			("{stat.b,stat.c,stat.RegEqn(2005)}", "{0.4,100.,50.}"),
			("stat.results[3]", "[\"a\",\"2.01453\u{F000}348\"]"),
			("sum(abs(stat.resid))<10^(−9)", "true"),
			("stat.a", "2.01453\u{F000}348"),
			("Logistic xs-4000,approx(100/(1+@e^(−0.4*(xs-2005))))", "Done"),
			("stat.RegEqn(−1995)", "50."),
			("ExpReg xs,approx(@e^(0.4*(xs-2005)))", "Error: Overflow"),
		],
	);
}
