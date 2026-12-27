//! Everyday entries with the answers of TI-Nspire CX CAS Student Software 6.3: relations of lists and texts, `format`,
//! elements, `nSolve`, `nDerivative`, Exact mode, statistics of lists, and the errors of tests and regressions.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::format::{AngleMode, CalculationMode, ComplexFormat, DisplaySettings};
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

/// Run entries in one problem and compare each display with TI's. A ` ∥ ` stands between right forms that differ
/// with the version of Giac.
fn session(s: &DisplaySettings, rows: &[(&str, &str)]) {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	// A busy machine must not turn an answer into Break.
	cas.set_timeout(std::time::Duration::from_secs(300));
	let mut failures = Vec::new();
	for (input, want) in rows {
		let entry = parse(input).unwrap_or_else(|e| panic!("{input:?} does not parse: {e}"));
		let got = match cas.evaluate(&entry, s) {
			Ok(o) => plain(&o.display),
			Err(e) => format!("Error {}", e.code()),
		};
		let form = |want: &str| {
			if want.starts_with("Error ") {
				want.to_owned()
			} else {
				parse(want).map(|n| plain(&n)).unwrap_or_else(|_| want.to_owned())
			}
		};
		if !want.split(" ∥ ").any(|w| got == form(w)) {
			failures.push(format!("{input}\n  got  {got}\n  want {}", form(want)));
		}
	}
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn auto(rows: &[(&str, &str)]) {
	session(&DisplaySettings::default(), rows);
}

#[test]
fn relations_of_lists_and_texts() {
	auto(&[
		("{1,2,3}>2", "false"),
		("{1,2}≠5", "true"),
		("{1,2}={1,3}", "{true,false}"),
		("{1,2}={1,2,3}", "false"),
		("[1,2]≠[1,2]", "[[false,false]]"),
		("{1,2}=x", "{1,2}=x"),
		("\"a\"<\"B\"", "true"),
		("\"a\"<\"A\"", "true"),
		("\"10\"<\"9\"", "true"),
		("\"é\"<\"f\"", "true"),
		("\"a\"=1", "false"),
		("\"a\"&1", "Error 210"),
		("{1,2}&{3}", "Error 210"),
		("\"a\"+1", "\"a\"+1"),
		("ifFn({1,2,3}>2,5,6)", "{6,6,5}"),
	]);
}

/// A relation keeps its sides where TI does.
#[test]
fn relations_stay_as_typed() {
	auto(&[
		("a≤b", "a≤b"),
		("3≥x", "3≥x"),
		("x+x<4", "2*x<4"),
		("x^2≥0", "x^2≥0"),
		("x<x+1", "true"),
		("2<x and x<4", "2<x<4"),
		("a≤b|a=1", "1≤b"),
		("v:=a≤b", "a≤b"),
		("left(v)", "a"),
		("left(2*a+a≤b)", "3*a"),
		("solve(3>x,x)", "x<3"),
	]);
}

/// Conditions with an equation: the engine alone takes `u=1` for false.
#[test]
fn branches_with_an_equation() {
	auto(&[
		("piecewise(2,u=1,3,u=2)", "piecewise(2,u=1,3,u=2)"),
		("piecewise(2,u=1,3,u=2)|u=2", "3"),
		("piecewise(2,u=1,3,u=2)|u=5", "undef"),
		("piecewise(1,x=3,2,true)", "piecewise(1,x=3,2,x≠3)"),
		("piecewise(1,2=3,2,x=3)", "piecewise(2,x=3)"),
		("2*piecewise(2,u=1,3)", "2*(piecewise(2,u=1,3,u≠1))"),
		("when(u=1,1,2,3)+1", "4"),
		("p(x):=piecewise(x,x<0,x^2)", "Done"),
		("{p(2),p(−2)}", "{4,−2}"),
		("p(t)", "piecewise(t,t<0,t^2,t≥0)"),
	]);
}

/// A function that gives a list or a matrix is answered element by element, as a list written out is.
#[test]
fn commands_on_a_function_of_a_list() {
	auto(&[
		("f(t):={t,t^2}", "Done"),
		("g(t):=f(t+1)", "Done"),
		("expand(f(x+1))", "{x+1,x^2+2*x+1}"),
		("expand(g(x))", "{x+1,x^2+2*x+1}"),
		("propFrac(f(x)/(x+1))", "{−(1/(x+1))+1,1/(x+1)+x-1}"),
		("comDenom(1/x+f(x))", "{(x^2+1)/x,(x^3+1)/x}"),
		("tCollect(sin(f(x))^2)", "{−(cos(2*x)-1)/2,−(cos(2*x^2)-1)/2}"),
		("nDerivative(f(x),x=2)", "{1,4}"),
		("expand(sum(f(x))*x)", "x^3+x^2"),
		("∫(sum({x,x^2}),x,0,1)", "5/6"),
		("s(t):=sum({t,t^2})", "Done"),
		("∫(s(x)*x,x,0,1)", "7/12"),
		("m(t):=[[t,1][1,t]]", "Done"),
		("expand(m(x)*(x+1))", "[[x^2+x,x+1][x+1,x^2+x]]"),
	]);
}

/// The inverse of a singular matrix is an error with decimals too.
#[test]
fn a_singular_matrix_with_decimals() {
	auto(&[
		("[[1.,2][2,4]]^(−1)", "Error 890"),
		("a:=[[1.,2][2,4]]", "[[1.,2][2,4]]"),
		("2*a^(−1)+a", "Error 890"),
		("[[1.,2][2,5]]^(−1)", "[[5.,−2.][−2.,1.]]"),
	]);
	let approximate = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	session(&approximate, &[("[[1,1/3][3,1]]^(−1)", "Error 890")]);
}

/// The size of a matrix is a number, or the error is Invalid Data type; a number that is no size is Domain error.
#[test]
fn sizes_of_matrices() {
	auto(&[
		("identity(true)", "Error 210"),
		("identity(x)", "Error 210"),
		("identity({1,2})", "Error 210"),
		("newMat(x,2)", "Error 210"),
		("randMat(2,x)", "Error 210"),
		("identity(2.5)", "Error 260"),
		("identity(n)|n=2", "[[1,0][0,1]]"),
	]);
}

/// A system in which one equation has one unknown is solved equation by equation when the engine has no closed form.
#[test]
fn systems_with_a_cubic() {
	auto(&[
		("solve(x^3+x+1=0 and y=x^2,{x,y})", "x=−0.682328 and y=0.465571"),
		("solve(x^3+x+1=0 and y=1/x,{x,y})", "x=−0.682328 and y=−1.46557"),
		("solve(x^3+x+1=0 and y=abs(x),{x,y})", "x=−0.682328 and y=0.682328"),
		(
			"solve(x^3-3*x+1=0 and x*y=1,{x,y})",
			"x=−1.87939 and y=−0.532089 or x=0.347296 and y=2.87939 or x=1.53209 and y=0.652704",
		),
		(
			"solve(x^3+x+1=0 and y=x and z=1/y,{x,y,z})",
			"x=−0.682328 and y=−0.682328 and z=−1.46557",
		),
		("zeros({x^3+x+1,y-1/x},{x,y})", "[[−0.682328,−1.46557]]"),
		("solve(x^3+a=0 and y=x^2,{x,y})", "x=−a^(1/3) and y=a^(2/3)"),
		("solve(x^3+x+1=0 and y^2=x,{x,y})", "false"),
		("solve(x^3+x+1=0 and y=a/x,{x,y})", "x=−0.682328 and y=−1.46557*a"),
		(
			"solve(x^3+x+1=0 and x^2+y^2=1,{x,y})",
			"x=−0.682328 and y=−0.731046 or x=−0.682328 and y=0.731046",
		),
	]);
}

/// A condition holds for each unknown of a system.
#[test]
fn systems_with_a_condition() {
	auto(&[
		(
			"solve(x^3-3*x+1=0 and y=1/x,{x,y})|x>0",
			"x=0.347296 and y=2.87939 or x=1.53209 and y=0.652704",
		),
		("solve(x^3-3*x+1=0 and y=1/x,{x,y})|x<0", "x=−1.87939 and y=−0.532089"),
		(
			"solve(x^3-3*x+1=0 and y=1/x,{x,y})|x>0 and y>1",
			"x=0.347296 and y=2.87939",
		),
		("solve(x^3-3*x+1=0 and y=x+1,{x,y})|0<x<1", "x=0.347296 and y=1.3473"),
		("solve(x^3+x+1=0 and y=1/x,{x,y})|x>0", "false"),
		("solve(x^2=2 and y=1/x,{x,y})|x>0", "x=√(2) and y=√(2)/2"),
		(
			"zeros({x^3-3*x+1,y-1/x},{x,y})|x>0",
			"[[0.347296,2.87939][1.53209,0.652704]]",
		),
		("zeros({x^2-4,y-x},{x,y})|x>5", "{}"),
		("zeros(x^3-3*x+1,x)|x>0", "{0.347296,1.53209}"),
		(
			"cSolve(x^3-3*x+1=0 and y=1/x,{x,y})|x>0",
			"x=0.347296 and y=2.87939 or x=1.53209 and y=0.652704",
		),
		// The unknown is the command's own: a value for it counts for nothing, as in TI.
		("solve(x^2=4 and y=x,{x,y})|x=2", "x=−2 and y=−2 or x=2 and y=2"),
	]);
}

/// Functions of numbers wait for the value of a name.
#[test]
fn functions_wait_for_their_numbers() {
	auto(&[
		("normPdf(a)", "normPdf(a)"),
		("eff(a,12)", "eff(a,12)"),
		("gcd(6,x)", "gcd(6,x)"),
		("2*gcd(6,x)", "2*gcd(6,x)"),
		("gcd(6,x)|x=4", "2"),
		("polyGcd(x^2-1,x-1)", "x-1"),
		(
			"seq(binomPdf(5,0.5,k),k,0,5)",
			"{0.03125,0.15625,0.3125,0.3125,0.15625,0.03125}",
		),
		("sum(seq(binomPdf(5,0.5,k),k,0,5))", "1."),
		("normPdf(x)|x=1", "0.241971"),
		("f(x):=normPdf(x)", "Done"),
		("f(1)", "0.241971"),
		("f(1)+f(a)", "normPdf(a)+0.241971"),
		("phi(n):=sum(seq(when(gcd(k,n)=1,1,0),k,1,n))", "Done"),
		("phi(12)", "4"),
	]);
}

#[test]
fn sides_and_parts() {
	auto(&[
		("left(x=2)", "x"),
		("right(x≥3)", "3"),
		("left(x=2 or x=3)", "left(x=2 or x=3)"),
		("left({x=2,y=3})", "{x=2,y=3}"),
		("left(5)", "Error 40"),
		("left(\"abc\",2)", "\"ab\""),
		("left({1,3},-1)", "Error 260"),
		("mid({9,8,7,6},0,2)", "Error 260"),
		("seq(mid(\"abcd\",k,1),k,1,3)", "{\"a\",\"b\",\"c\"}"),
		("when(1.5,1,2,3)", "3"),
		("when(1.5,1,2)", "Error 40"),
		("list▶mat({})", "Error 230"),
		("dotP({1,2},{1})", "Error 210"),
	]);
}

#[test]
fn format_as_ti() {
	auto(&[
		("format(12345.678,\"f2\")", "\"12345.68\""),
		("format(12345.678,\"f\")", "\"12345.678\""),
		("format(12345.678)", "\"12345.7\""),
		("format(1/3,\"f3\")", "\"0.333\""),
		("format(0.125,\"f2\")", "\"0.13\""),
		("format(2.5,\"f0\")", "\"3.\""),
		("format(12345.678,\"g2\")", "\"12,345.68\""),
		("format(12345.678,\"f2r,\")", "\"12345,68\""),
		("format(1234567.8,\"g3 r,\")", "\"1 234 567,800\""),
		("format(12345.678,\"s2\")", "\"1.23\u{F000}4\""),
		("format(12345.678,\"e2\")", "\"12.3\u{F000}3\""),
		("format(-0.00012345,\"e2\")", "\"−123.\u{F000}−6\""),
		("format(0.001,\"f2\")", "\"1.00\u{F000}−3\""),
		("format(1ᴇ20,\"f2\")", "\"1.00\u{F000}20\""),
		("format(12345.678,\"g2c,\")", "Error 260"),
		("format(1,\"f13\")", "Error 260"),
		("format(x,\"f3\")", "Error 70"),
		("format(1,2)", "Error 130"),
		("format(1,\"f2\",3)", "Error 940"),
	]);
}

#[test]
fn elements_of_lists_and_matrices() {
	auto(&[
		("l:={10,20,30}", "{10,20,30}"),
		("l[2.]", "20"),
		("l[2.5]", "Error 230"),
		("l[0]", "Error 230"),
		("l[4]:=5", "5"),
		("l", "{10,20,30,5}"),
		("l[6]:=5", "Error 230"),
		("l[0]:=1", "Error 350"),
		("nol[1]:=5", "5"),
		("nol", "{5}"),
		("nol2[2]:=5", "Error 230"),
		("m:=[[1,2][3,4]]", "[[1,2][3,4]]"),
		("m[1]:=[7,8]", "[[7,8]]"),
		("m", "[[7,8][3,4]]"),
		("m[1]:=[7,8,9]", "Error 230"),
		("m[1,2,3]", "Error 950"),
		("nom[1,1]:=4", "Error 680"),
		("k:=5", "5"),
		("k[1]:=2", "Error 230"),
	]);
}

#[test]
fn nsolve_finds_the_root_nearest_to_the_guess() {
	auto(&[
		("nSolve(t^2=9,t)", "3."),
		("nSolve(t^2=9,t=−1)", "−3."),
		("nSolve(x^2=9,x,−10,0)", "−3."),
		("nSolve(x^2=9,x,5,10)", "\"No solution found\""),
		("nSolve((x-1)*(x-2)*(x-3)=0,x)", "1."),
		("nSolve((x-1)^2=0,x)", "1."),
		("nSolve(x^2=2*x+15,x)", "−3."),
		("nSolve(x^2=10000,x)", "100."),
		("nSolve(√(x)=3,x)", "9."),
		("nSolve(sin(x)=1,x)", "1.5708"),
		("round((nSolve(sin(x)=0,x,2,4)-π)*10^12,1)", "0."),
		("nSolve(log(x)=2,x)", "100."),
		("nSolve(1/x=0,x)", "\"No solution found\""),
		("nSolve(@e^x=−1,x)", "\"No solution found\""),
		("nSolve(√(x-4)=−1,x)", "\"No solution found\""),
		("nSolve(1000=100*(1-(1+r)^(−12))/r,r=0.05)", "0.029229"),
		("nSolve(x^2=4,x,−2,1)", "−2."),
		("nSolve(x^2=4,x=3,2,3)", "2."),
		("nSolve(x=x,x=4)", "4."),
		("nSolve(x^2=9,x)|x<0", "−3."),
		("nSolve(x^2=9,x=1)|x<0", "−3."),
		("nSolve(x+1,x)", "Error 310"),
		("nSolve(x+y=3,x)", "Error 310"),
		("nSolve(x=1,2)", "Error 140"),
		("nSolve(x=1)", "Error 930"),
	]);
}

#[test]
fn numeric_derivatives() {
	auto(&[
		("(nDeriv(x^3,x=3)-27)*10^6", "1."),
		("centralDiff(x^3,x=3,0.1)", "27.01"),
		("avgRC(x^3,x=3)", "27.009"),
		("avgRC(x^2,x,h)", "2*x+h"),
		("nDerivative(x^3,x=3)", "27"),
		("nDerivative(x^3,x=3,2)", "18"),
		("nDerivative(@e^(20*x),x=1)", "20*@e^20"),
		("nDerivative(abs(x),x=0)", "undef"),
		("nDerivative(x^3,x=3,3)", "Error 1270"),
	]);
}

#[test]
fn roots_in_the_order_of_ti() {
	auto(&[
		("zeros((x-3)*(x-2)*(x-√(2)),x)", "{√(2),2,3}"),
		("zeros((x-b)*(x-a),x)", "{a,b}"),
		("zeros(x*(x-1)*(x+a),x)", "{−a,0,1}"),
		("cZeros(x^2+1,x)", "{@i,−@i}"),
		("piecewise(2,u=1,3)", "piecewise(2,u=1,3,u≠1)"),
		("x^0.5", "√(x)"),
		("x^2.", "x^2"),
	]);
}

#[test]
fn exact_mode_keeps_stored_decimals() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let exact = DisplaySettings {
		calculation: CalculationMode::Exact,
		..DisplaySettings::default()
	};
	let mut cas = GiacCas::new();
	for (name, value) in [("stat.m", "3."), ("stat.resid", "{0.,0.5}"), ("n", "3")] {
		let value = nspire_cas::Definition::Value(parse(value).expect(value));
		cas.restore((name.into(), value, None, false), &DisplaySettings::default())
			.expect(name);
	}
	let before = cas.variables();
	let half = cas.evaluate(&parse("1.5+n").expect("parses"), &exact).expect("answers");
	assert_eq!(half.display.to_string(), "9/2");
	assert_eq!(cas.variables(), before);
	// What is stored in Exact mode is exact for good, as in TI's software; approx gives a decimal in each mode.
	for entry in ["a:=0.5", "l:={0.5,2.}", "0.25→b", "d:=approx(0.5)"] {
		cas.evaluate(&parse(entry).expect(entry), &exact).expect(entry);
	}
	let auto = DisplaySettings::default();
	for (entry, shown) in [
		("a+1", "3/2"),
		("l", "{1/2,2}"),
		("b", "1/4"),
		("d", "0.5"),
		("stat.resid", "{0.,0.5}"),
	] {
		let answer = cas.evaluate(&parse(entry).expect(entry), &auto).expect(entry);
		assert_eq!(answer.display.to_string(), shown, "{entry}");
	}
	let stored = cas.variables();
	let a = stored.iter().find(|v| v.0 == "a").map(|v| v.1.clone());
	assert_eq!(a, Some(nspire_cas::Definition::Value(parse("1/2").expect("parses"))));
}

#[test]
fn decimals_are_fractions_in_exact_mode() {
	let exact = DisplaySettings {
		calculation: CalculationMode::Exact,
		..DisplaySettings::default()
	};
	session(
		&exact,
		&[
			("0.1+0.2", "3/10"),
			("sin(0.5)", "sin(1/2)"),
			("1.5*x", "3*x/2"),
			("√(2.)", "√(2)"),
			("{0.5,1.25}", "{1/2,5/4}"),
			("solve(2.5*x=1,x)", "x=2/5"),
			("approx(0.5)", "0.5"),
			("round(0.555,2)", "14/25"),
			("mean({1.5,2.5})", "2"),
			("stDevSamp({1.,2.,4.})", "√(21)/3"),
			("a:=0.5", "1/2"),
			("a", "1/2"),
			("nSolve(x^2=2,x)", "1.41421"),
			("string(0.5)", "\"1/2\""),
			("5.5%", "11/200"),
			("gcd(0.5,0.25)", "1/4"),
			("mod(5.5,2)", "3/2"),
			("intDiv(5.5,2)", "2"),
			("npv(10,−100,{50,60})", "−4.95868"),
		],
	);
}

#[test]
fn statistics_of_lists() {
	auto(&[
		("mean({})", "undef"),
		("median({})", "Error 230"),
		("max({})", "−∞"),
		("min({_})", "∞"),
		("median({1,2,3},{1,2,3})", "5/2"),
		("median({1/2,1/3})", "5/12"),
		("median([[1,2][3,4]])", "[[2,3]]"),
		("median({a,b})", "Error 260"),
		("median({1,_,3})", "2"),
		("mean({1,2,3},{1,2,3})", "7/3"),
		("mean([[1,2][3,4]],[[1,1][2,3]])", "[[7/3,7/2]]"),
		("mean({a,b})", "(a+b)/2"),
		("stDevSamp({1000000000.,1000000001.,1000000002.})", "1."),
		("stDevSamp({1,2,3,4})", "√(15)/3"),
		("stDevSamp({5})", "Error 230"),
		("stDevSamp({1,2,3},{0.5,0.5,1})", "Error 260"),
		("varPop({5,10,15,20,25,30})", "875/12"),
		("varSamp({1,3,5},{4,6,2})", "68/33"),
		("varSamp({a,b,c})", "(a^2-a*(b+c)+b^2-b*c+c^2)/3"),
		("sum({1,3,5,7,9},3)", "21"),
		("sum({1,3,5,7,9},4,2)", "Error 260"),
		("sum({1,3,5,7,9},3,10)", "Error 260"),
		("product({4,5,8,9},2,3)", "40"),
		("sum([[1,2,3][4,5,6][7,8,9]],2,3)", "[[11,13,15]]"),
		("ΔList({1,_,3})", "{_,_}"),
		("ΔList({5})", "Error 230"),
		("countIf({1/3,0.33333333333333},1/3)", "2"),
		("l:={3,\"b\",1,\"a\"}", "{3,\"b\",1,\"a\"}"),
		("SortA l", "Done"),
		("l", "{1,3,\"a\",\"b\"}"),
		("nCr(5.5,2)", "12.375"),
		("nCr(−3,2)", "6"),
		("nPr(10,−1)", "1/11"),
		("mod(−7/2,2)", "1/2"),
		("mod(3/4,1/3)", "1/12"),
		("remain(−7/2,2)", "−3/2"),
		("intDiv(7/2,1/3)", "10"),
		("dotP({1,_},{1,2})", "_"),
		("ifFn({1,_,3}>2,1,0)", "{0,_,1}"),
		("freqTable▶list({1,_},{2,1})", "{1,1}"),
		("OneVar 5", "Error 930"),
		(
			"QuadReg {1000000001,1000000002,1000000003,1000000004},{1,4,9,17}",
			"Done",
		),
		("round(stat.r²,4)", "0.9997"),
		("round(stat.resid,12)", "{−0.05,0.15,−0.15,0.05}"),
		("QuadReg {1000000,1000001,1000002,1000003},{1,4,9,17}", "Done"),
		("round(stat.c-1249998450001,0)", "0."),
		(
			"QuadReg {1000000000,1000000001,1000000002,1000000003},{1,2,5,10}",
			"Done",
		),
		("stat.a", "1."),
		("gcd(3/4,9/8)", "3/8"),
		("lcm(3/4,9/8)", "9/4"),
	]);
}

#[test]
fn finance_errors_and_dates() {
	auto(&[
		("tvmN(5,1000,−1,0,12,12)", "Error 260"),
		("tvmPV(12,−1200,100,0,12,12)", "Error 260"),
		("tvmPmt(0,4,1000,0,12,12)", "Error 780"),
		("npv(−100,−8000,{3000})", "Error 260"),
		("nom(−150,12)", "Error 260"),
		("eff({5,6},{12,4})", "{5.11619,6.13636}"),
		("nom({5,6},{12,4,2})", "Error 240"),
		("(tvmFV(10,0.0000001,−1000,−10)-1100)*10^5", "1.045"),
		("bal(5,6,5.75,5000,,12,12,,4)", "Error 260"),
		("dbd(1.0100,12.3199)", "−1"),
		("dbd(2.2800,3.0100)", "2"),
		("dbd({1.0107,2.0107},{6.0107,7.0107})", "{151,150}"),
	]);
}

#[test]
fn distributions_outside_their_domain() {
	auto(&[
		("normCdf(60,50,55,5)", "Error 260"),
		("normCdf(0,{1,2,3})", "Error 50"),
		("normCdf({0,1},{1,2,3})", "Error 240"),
		("normCdf(−∞,∞)", "1."),
		("tCdf(1,∞,5)", "0.181609"),
		("normPdf({0,_})", "{0.398942,_}"),
		("binomCdf(5,0.5,{0,_},{1,2})", "{0.1875,_}"),
		("invt(0.5,5)", "0."),
		("invt(0,5)", "−∞"),
		("invt(1,5)", "∞"),
		("invχ²(1,5)", "∞"),
		("χ²Pdf(0,1)", "Error 260"),
		("χ²Cdf(3,1,2)", "Error 260"),
		("χ²Cdf(0,3,2.5)", "Error 260"),
		("FPdf(0,2,5)", "1."),
		("binomCdf(5,0.5,6,5)", "Error 260"),
		("binomPdf(5,0.5,1.5)", "Error 260"),
		("invBinom(1,50,0.02)", "50"),
		("invBinom(0.5,5,0.5,1)", "[[2,0.5]]"),
		("poissPdf(3,2.5)", "Error 260"),
		("poissCdf(3,5,2)", "Error 260"),
		("geomPdf(0.5,2.5)", "Error 260"),
		("geomCdf(0.5,10,3)", "Error 260"),
	]);
}

#[test]
fn tests_and_intervals_outside_their_domain() {
	auto(&[
		("zInterval 0,100,25", "Error 260"),
		("zInterval 15,{5}", "Error 260"),
		("tInterval {5}", "Error 260"),
		("zInterval_1Prop 101,100", "Error 260"),
		("zInterval_1Prop 4.5,10", "Error 260"),
		("zTest 100,0,105,36", "Error 260"),
		("tTest 100,105,15,1", "Error 260"),
		("tTest 2,{2,2,2}", "Error 250"),
		("zTest_1Prop 0,60,100", "Error 260"),
		("χ²GOF {10,20},{15,0},1", "Error 260"),
		("χ²2way [[0,0][2,4]]", "Error 260"),
		("FTest_2Samp {5,5},{1,2}", "Error 260"),
		("ANOVA {1,1},{1,1}", "Error 260"),
		("ANOVA 0,{3,5,4},{2,1,1.5}", "Error 90"),
		("ANOVA {5},{6}", "Error 235"),
		// 95 is 0.95.
		("zInterval 15,100,25,95", "Done"),
		("stat.CLower", "94.1201"),
	]);
}

#[test]
fn points_that_do_not_make_a_curve() {
	auto(&[
		("MedMed {3,3,3,3},{1,2,3,4}", "Error 900"),
		("QuadReg {3,3,3,3},{1,2,3,4}", "Error 890"),
		("QuartReg {1,1,2,2,3,3,4,4},{2,3,3,5,5,6,8,7}", "Error 890"),
		("LinRegMx {3,3,3,3},{1,2,3,4}", "Error 260"),
		("SinReg {1,2,4},{3,7,1}", "Error 890"),
		("Logistic {1,2},{3,7}", "Error 235"),
		("Logistic {−3,−1,0,2,5},{9,1,0,4,25}", "Error 260"),
		("LogisticD {1,2,4},{3,7,1}", "Error 235"),
		("LinRegtTest {1,2},{3,7}", "Error 235"),
		("LinRegtTest {1,2,3,4},{5,5,5,5}", "Done"),
		("{stat.t,stat.PVal}", "{0.,1.}"),
		("LinRegtIntervals {1,2,3,4,5},{2,4,5,4,5},1,0.95", "Error 930"),
	]);
}

/// Text that the engine's own reader would change comes back as it was.
#[test]
fn texts_keep_their_signs_in_the_engine() {
	auto(&[(
		"{\"a..b\",\"x²\",\"μ ≠ μ0\",\"\\\",d(x^2,x)}",
		"{\"a..b\",\"x²\",\"μ ≠ μ0\",\"\\\",2*x}",
	)]);
}

#[test]
fn conditions_that_fail_at_single_points() {
	auto(&[
		("when(abs(x-1)>0,1,2)", "piecewise(1,abs(x-1)≠0,2,abs(x-1)=0)"),
		("when(x^2>0,1,2)", "piecewise(1,x^2≠0,2,x^2=0)"),
		("when(abs(x)≤0,1,2)", "piecewise(1,abs(x)=0,2,abs(x)≠0)"),
		("h(x):=when(abs(x-1)>0,1,2)", "Done"),
		("h(1)", "2"),
		("h(3)", "1"),
		("when(x^2+1>0,1,2)", "1"),
		("when(ℯ^(x)>0,1,2)", "1"),
		("when(x^2≥0,1,2)", "1"),
	]);
}

#[test]
fn zeros_leave_out_the_poles() {
	auto(&[
		("zeros((x^2-4)/(x-2),x)", "{−2}"),
		("zeros((x^2-4)/(x-2),{x})", "[[−2]]"),
		("czeros((x^2-4)/(x-2),x)", "{−2}"),
		("zeros((x^2-a^2)/(x-a),x)", "{−a}"),
		("zeros(x*ln(x),x)", "{1}"),
		("zeros(1/x-1/x^2,x)", "{1}"),
		("p(x):=(x^2-4)/(x-2)", "Done"),
		("zeros(p(x),x)", "{−2}"),
	]);
}

#[test]
fn systems_with_a_letter_are_not_false_without_a_proof() {
	auto(&[
		("solve(x^3+a*x+1=0 and y=x,{x,y})", "x^3+a*x+1=0 and y=x"),
		("solve(x^3+x+a=0 and x>0,x)", "x^3+x+a=0 and x>0"),
		("solve(x^2+y=a and y^2+x=1,{x,y})", "x^2+y=a and y^2+x=1"),
		("cSolve(x^3+a*x+1=0,x)", "x^3+a*x+1=0"),
		("zeros({x^3+a*x+1,y-x},{x,y})", "zeros({x^3+a*x+1,y-x},{x,y})"),
		("solve(x+y=a and x+y=a+1,{x,y})", "false"),
		("solve(x^2+y^2=−a^2-1 and y=x,{x,y})", "false"),
	]);
}

#[test]
fn counters_and_variables_of_commands_are_free_of_their_values() {
	auto(&[
		("x:=5", "5"),
		("constructMat(x*y,x,y,2,2)", "[[1,2][2,4]]"),
		("constructMat(x*y,x,y,x-3,2)", "[[1,2][2,4]]"),
		("c(n):=constructMat(x*y+n,x,y,2,2)", "Done"),
		("c(1)", "[[2,3][3,5]]"),
		("x:=3", "3"),
		("f(t):={t,t^2}", "Done"),
		("taylor(f(x),x,2)", "{3,9}"),
		("nDerivative(f(x),x=2)", "{1,4}"),
		("∫(f(x),x,0,x)", "{9/2,9}"),
	]);
}

#[test]
fn strict_inequalities_leave_out_their_ends() {
	auto(&[
		("solve(√(x)>x^3-2,x)", "0≤x<1.47589"),
		("solve(√(x)≥x^3-2,x)", "0≤x≤1.47589"),
		("solve(x^4-5*x+1>0,x)", "x<0.200322 or x>1.63731"),
		("solve(x^2-1000*x<1,x)", "−(53*√(89)-500)<x<53*√(89)+500"),
		("solve(x^2-2*x≥1,x)", "x≤−(√(2)-1) or x≥√(2)+1"),
		("solve((x-1)^2<2,x)", "1-√(2)<x<√(2)+1"),
		("solve((x-1)^2+x<2,x)", "−(√(5)-1)/2<x<(√(5)+1)/2"),
		("solve(x+√(2)<1,x)", "x<1-√(2)"),
		("solve(x-1/x<2,x)", "0<x<√(2)+1 or x<−(√(2)-1)"),
		("solve(x^2-1000*x≥1,x)", "x≤−(53*√(89)-500) or x≥53*√(89)+500"),
		("solve(1/(x^2-3)>50,x)", "−√(302)/10<x<−√(3) or √(3)<x<√(302)/10"),
		("solve(ℯ^(x)>x+2,x)", "x<−1.84141 or x>1.14619"),
		("solve((x-1)^2*(x-2)≥0,x)", "x=1 or x≥2"),
	]);
}

#[test]
fn slopes_at_breaks_and_steps() {
	auto(&[
		("tangentLine(when(x<1,x,x^2),x,1)", "undef"),
		("tangentLine(when(x<1,x,x^2),x,2)", "4*x-4"),
		("tangentLine(when(x<1,x^2,2*x-1),x=1)", "2*x-1"),
		("f1(x):=when(x<1,x,x^2)", "Done"),
		("normalLine(f1(x),x=1)", "undef"),
		("d(floor(x),x)", "d(floor(x),x)"),
		("d(sign(x),x)", "d(sign(x),x)"),
		("d(sign(x),x)|x=2", "0"),
		("d(sign(x),x)|x=0", "undef"),
	]);
}

#[test]
fn dominant_terms_are_whole() {
	auto(&[
		("dominantTerm(ln(2*x),x)", "ln(2*x)"),
		("dominantTerm(ln(x^x-1),x)", "ln(x*ln(x))"),
		("dominantTerm(ln(x+x^2),x)", "ln(x)"),
		("dominantTerm(ln(x+2),x)", "ln(2)"),
		("dominantTerm(ln(x),x,1)", "x-1"),
		("dominantTerm(x^2-1,x,1)", "2*(x-1)"),
		("dominantTerm(a+b+x,x)", "a+b"),
		("dominantTerm(x^3+x^2,x,∞)", "x^3"),
	]);
}

#[test]
fn inverse_hyperbolic_functions_have_the_main_value() {
	let rectangular = DisplaySettings {
		complex: ComplexFormat::Rectangular,
		..DisplaySettings::default()
	};
	session(
		&rectangular,
		&[
			("sech⁻¹(−2.)", "2.0944*𝒊"),
			("cosh⁻¹(−2.)", "1.31696+3.14159*𝒊"),
			("cosh⁻¹(0.5)", "1.0472*𝒊"),
			("sech⁻¹(0.5)", "1.31696"),
		],
	);
}

#[test]
fn roots_of_opposite_sides_stay_apart() {
	auto(&[
		("√(x)*√(1/x)", "√(x)*√(1/x)"),
		("√(x+1)*√(1/(x+1))", "√(x+1)*√(1/(x+1))"),
		("√(x)*√(1/x)|x>0", "1"),
		("√(x)*√(1/x)|x=4", "1"),
		("√(1/x)*√(1/x)", "1/x"),
		("f(t):=√(t)*√(1/t)", "Done"),
		("f(y)", "√(y)*√(1/y)"),
		("f(4)", "1"),
	]);
}

#[test]
fn minus_infinity_keeps_its_sign_as_a_decimal() {
	auto(&[
		("approx(−∞)", "−∞"),
		("−∞*1.", "−∞"),
		("−2.*∞", "−∞"),
		("a:=−∞", "−∞"),
		("approx({a,∞,1})", "{−∞,∞,1.}"),
		("limit(1./x,x,0,−1)", "−∞"),
		("approx(sinh⁻¹(2))", "1.44364"),
	]);
}

#[test]
fn inequalities_with_a_condition_on_a_letter() {
	auto(&[
		("solve(a*x>1,x)", "x>1/a and a>0 or x<1/a and a<0"),
		("solve(a*x>1,x)|a>0", "x>1/a and a>0"),
		("solve(a*x>1,x)|a<−3", "x<1/a and a<−3"),
		("solve(x^2>a,x)|a>5", "x<−√(a) and a>5 or x>√(a) and a>5"),
		("solve(x^2>a,x)|a<−5", "a<−5"),
		("solve(a*x^2>1,x)|a<−10", "false"),
		("solve(ℯ^(x)>a,x)|a>5", "x>ln(a) and a>5"),
		("solve(a*x≤b,x)|a>0 and b>0", "x≤b/a and a>0 and b>0"),
		("solve(a*x≤b,x)", "x≥b/a and a<0 or x≤b/a and a>0 or a=0 and b≥0"),
	]);
}

#[test]
fn pieces_with_a_value_for_open_conditions() {
	auto(&[
		("d(when(x>2,x^2,3*x,0),x)", "piecewise(2*x,x>2,3,x<2)"),
		("q(x):=when(x>2,x^2,3*x,0)", "Done"),
		("d(q(x),x)|x=2", "undef"),
		("p(x):=piecewise(x,x<0)", "Done"),
		("∫(p(x),x,−1,1)", "undef"),
		("∫(p(x),x,−1,0)", "−1/2"),
	]);
}

#[test]
fn small_forms_of_elements_bounds_and_units() {
	auto(&[
		("b[1/2]", "b[1/2]"),
		("b[2.5]", "b[2.5]"),
		("b[i+1]", "b[i+1]"),
		("Σ(k,k,1,[2,3])", "[[3,6]]"),
		("0*_m=0", "true"),
		("0*_m=5*_s", "Error 345"),
		("t:=2", "2"),
		("expand((t+1)^2,t)", "9"),
		("expand((y+1)^2,t)", "y^2+2*y+1"),
	]);
}

#[test]
fn an_interval_stays_one_chain_beside_another_condition() {
	auto(&[
		("1<x<5 and x=3", "x=3"),
		("1<x<5 and x≠3", "1<x<5 and x≠3"),
		("1<x and y>2", "x>1 and y>2"),
		("an:=x>1 and x<5", "1<x<5"),
		("an and x=3", "x=3"),
		("x=3 and an", "x=3"),
	]);
}

#[test]
fn complex_roots_eigenvectors_and_counts_that_were_refused() {
	auto(&[
		(
			"cSolve((2*x+1)^4=3,x)",
			"x=−1/2+3^(1/4)/2*𝒊 or x=−1/2-3^(1/4)/2*𝒊 or x=−3^(1/4)/2-1/2 or x=3^(1/4)/2-1/2",
		),
		("cSolve(x^4=5 and real(x)=0,x)", "x=5^(1/4)*𝒊 or x=−5^(1/4)*𝒊"),
		("cSolve(x^2=−4 and imag(x)>0,x)", "x=2*𝒊"),
		("eigVc([[3,−1][1,1]])", "[[0.707107,0.707107][0.707107,0.707107]]"),
		("eigVc([[1,1,0][0,1,1][0,0,1]])", "[[1.,1.,1.][0.,0.,0.][0.,0.,0.]]"),
		("eigVc([[2,0,0][0,2,0][0,0,5]])", "[[1.,0.,0.][0.,1.,0.][0.,0.,1.]]"),
		("deSolve(y''=2*y*y' and y(0)=1 and y'(0)=1,x,y)", "1-1/y=x"),
		("countIf({π,3.1415926535898,3.14159},π)", "2"),
		("√(1000003*2)*√(1000003)", "1000003*√(2)"),
	]);
}

#[test]
fn slopes_inside_entries_and_of_stored_places() {
	auto(&[
		("g1(x):=d(floor(x),x)", "Done"),
		("g1(2)", "undef"),
		("g1(5/2)", "0"),
		("g1(t)", "d(floor(t),t)"),
		("2*g1(2)+1", "undef"),
		("2*g1(5/2)+1", "1"),
		("g1({1,2,5/2})", "{undef,undef,0}"),
		("seq(g1(k/2),k,1,3)", "{0,undef,0}"),
		("g2(x):=g1(x)+1", "Done"),
		("g2(2)", "undef"),
		("g2(3/2)", "1"),
		("2+d(sign(x),x)", "d(sign(x),x)+2"),
		("(2+d(sign(x),x))|x=0", "undef"),
		("(2+d(sign(x),x))|x=1", "2"),
		("d(floor(x),x,2)|x=2", "undef"),
		("d(d(floor(x),x),x)|x=2", "undef"),
		("d(d(floor(x),x),x)|x=5/2", "0"),
		("d(floor(x*z),x)|x=2", "d(floor(x*z),x)|x=2"),
		("d(floor(x*z),x)|x=2 and z=3", "undef"),
		("d(floor(x*z),x)|x=2 and z=1/3", "0"),
		("h(x):=2+d(when(x>2,1,2),x)", "Done"),
		("h({1,2,3})", "{2,undef,2}"),
		("m(x):=d(max(x,2),x)", "Done"),
		("m({1,2,3})", "{0,undef,1}"),
		("r(x):=d(mod(x,2),x)", "Done"),
		("r({1,2})", "{1,undef}"),
		("x:=2", "2"),
		("d(floor(x),x)", "undef"),
		("d(max(x,2),x)", "undef"),
		("2+d(when(x>2,1,2),x)", "undef"),
		("x:=5/2", "5/2"),
		("d(floor(x),x)", "0"),
		("d(max(x,2),x)", "1"),
		("2+d(when(x>2,1,2),x)", "2"),
	]);
}

#[test]
fn conditions_that_fail_at_points_keep_them_in_a_derivative() {
	auto(&[
		("d(when(x^2>0,x,2),x)", "piecewise(1,x≠0)"),
		("d(when(x^2>0,x,2),x)|x=0", "undef"),
		("d(when(x^2>0,x,2),x)|x=1", "1"),
		("d(when(x^2>0,x,0),x)", "1"),
		("d(when((x-1)^2>0,x,2),x)", "piecewise(1,x≠1)"),
		("d(when(x^2≤0,2,x),x)", "piecewise(1,x≠0)"),
		("d(when(x^4>0,x^2,2),x)", "piecewise(2*x,x≠0)"),
		("d(when(x^2>2,x,2),x)", "piecewise(1,x<−√(2) or x>√(2),0,−√(2)<x<√(2))"),
	]);
}

#[test]
fn numbers_below_the_range_of_the_engine_are_not_0() {
	auto(&[
		("approx(ℯ^(−1000)=0)", "false"),
		("approx(sign(−10^(−400)))", "−1."),
		("sign({−1.ᴇ−400,0,2.})", "{−1.,±1,1.}"),
		("v:=10.^(−400)", "1.ᴇ−400"),
		("v>0", "true"),
		("ln(v)", "−921.034"),
		("v*x+1", "1.ᴇ−400*x+1"),
		("2.^(−1100)*x", "7.36215ᴇ−332*x"),
		("x=v", "x=1.ᴇ−400"),
		("f(x):=x*2.^(−1100)", "Done"),
		("f(t)", "7.36215ᴇ−332*t"),
		("x/10.^400", "x/1.ᴇ400"),
		("∫(1/x^2,x,1,9ᴇ999)", "1."),
		("fMin(x^2,x)|x>−9ᴇ999", "x=0"),
		("approx(mod(10^400,7))", "4."),
		("normCdf(−9ᴇ999,1)", "0.841345"),
		("nDerivative(ℯ^(x),x=800)", "ℯ^800"),
		("mean({10.^400,1.})", "Error 830"),
	]);
}

#[test]
fn commands_over_a_derivative_with_steps_stay_as_typed() {
	auto(&[
		("solve(d(floor(x),x)=0,x)", "d(floor(x),x)=0"),
		("solve(d(sign(x),x)=0 and x>1,x)", "d(sign(x),x)=0 and x>1"),
		("solve(d(x*floor(x),x)=1,x)", "d(x*floor(x),x)=1"),
		("solve(d(floor(x),x)=y,y)", "y=d(floor(x),x)"),
		("zeros(d(floor(x),x),x)", "zeros(d(floor(x),x),x)"),
		("∫(d(floor(x),x),x,0,2)", "∫(d(floor(x),x),x,0,2)"),
		("∫(d(floor(x),x),x)", "∫(d(floor(x),x),x)"),
		("limit(d(floor(x),x),x,1)", "0"),
		("f(x):=d(floor(x),x)", "Done"),
		("solve(f(x)=0,x)", "d(floor(x),x)=0"),
		("solve(d(abs(x),x)=1,x)", "x>0"),
		("∫(d(abs(x),x),x,−1,2)", "1"),
	]);
}

#[test]
fn derivatives_of_pieces_with_open_conditions() {
	auto(&[
		(
			"d(when(sin(x)^2>0,x,2),x)",
			"d(piecewise(x,(sin(x))^2≠0,2,(sin(x))^2=0),x)",
		),
		("d(when(sin(x)^2>0,x,2),x)|x=0", "undef"),
		("d(when(sin(x)^2>0,x,2),x)|x=1", "1"),
		("d(when(sin(x)>0,x,2),x)|x=0", "undef"),
		(
			"x^2+d(when(sin(x)>0,x,2),x)",
			"d(piecewise(x,sin(x)>0,2,sin(x)≤0),x)+x^2",
		),
		(
			"d(when(sin(x)>0,x^2,2),x,2)",
			"d(piecewise(x^2,sin(x)>0,2,sin(x)≤0),x,2)",
		),
		("d(when(x>a,x,2),x)", "d(piecewise(x,x>a,2,x≤a),x)"),
		("d(when(x>a,x,2),x)|x=3", "d(when(x>a,x,2),x)|x=3"),
		("d(when(x>a,x,2),x)|x=3 and a=3", "undef"),
		("d(when(x>a,x,2),x)|x=3 and a=2", "1"),
		("d(when(a>0,x,2),x)", "piecewise(1,a>0,0,a≤0)"),
		("d(when(x^2-3*x>0,x,2),x)", "piecewise(1,x<0 or x>3,0,0<x<3)"),
		("d(when(x^2-3*x>0,x,2),x)|x=3", "undef"),
	]);
}

#[test]
fn equations_with_a_periodic_condition_inside_end() {
	if locate_giac().is_none() {
		return;
	}
	let r = |entry: &str| {
		let mut cas = GiacCas::new();
		plain(
			&cas.evaluate(&parse(entry).unwrap(), &DisplaySettings::default())
				.unwrap()
				.full,
		)
	};
	for (entry, want) in [
		("solve(when(sin(x)>0,1,0)=1,x)", "<x<"),
		("solve(when(sin(x)>0,3,2)=2,x)", "≤x≤"),
	] {
		assert!(r(entry).contains(want), "{entry}: {}", r(entry));
	}
}

#[test]
fn rows_of_the_zeros_of_a_system() {
	auto(&[
		("zeros({x+y-3,x-y-1},{x,y})[1]", "[[2,1]]"),
		("zeros({x+y-3,x-y-1},{x,y})[1,1]", "2"),
		("zeros({x*y-1,ln(x)-y},{x,y})[1]", "[[1.76322,0.567143]]"),
		("zeros({x*y-1,ln(x)-y},{x,y})[1,2]", "0.567143"),
		("2*zeros({x*y-1,ln(x)-y},{x,y})", "[[3.52645,1.13429]]"),
		("zeros({x^2-4,x+y},{x,y})", "[[2,−2][−2,2]]"),
		("zeros({x^2-4,x+y},{x,y})[2]", "[[−2,2]]"),
		("zeros({x^2-4,x+y},{x,y})[2,2]", "2"),
		("zeros({x+y-3,x-y-1},{x,y})[3]", "Error 230"),
		("rowDim(zeros({x+y-3,x-y-1},{x,y}))", "1"),
		("q(a):=zeros({x^2-a,x+y},{x,y})[1]", "Done"),
		("q(4)", "[[2,−2]]"),
		("zeros({x*y,x*(x-1)*(y+x)},{x,y})", "[[1,0][0,@c1]]"),
		("zeros({x*y,x*(x-1)*(y+x)},{x,y})[2,1]", "0"),
	]);
}

/// In seq, Σ and Π an operation over the counter comes first, then the values go into its answer (TI's software).
#[test]
fn operations_over_the_counter() {
	auto(&[
		("seq(taylor(ℯ^(x),x,2)-1,x,2,4)", "{4,15/2,12}"),
		("Σ(taylor(ℯ^(x),x,2)-1,x,2,4)", "47/2"),
		("Π(taylor(ℯ^(x),x,2)-1,x,2,3)", "30"),
		("seq(d(x^3,x,2),x,1,3)", "{6,12,18}"),
		("Σ(d(x^3,x,2),x,1,3)", "36"),
		("seq(d(sin(x),x,2),x,0,2)", "{0,−sin(1),−sin(2)}"),
		("seq(d(d(x^4,x),x),x,1,3)", "{12,48,108}"),
		("seq(d(x^3,x)|x=5,x,1,3)", "{75,75,75}"),
		("seq(∫(2*x+1,x),x,2,4)", "{6,12,20}"),
		("Σ(∫(2*x+1,x),x,2,4)", "38"),
		("seq(tangentLine(x^2,x,1),x,2,4)", "{3,5,7}"),
		("seq(normalLine(x^2,x,1),x,2,4)", "{1/2,0,−1/2}"),
		("seq(completeSquare(x^2-6*x+5,x),x,2,4)", "{−3,−4,−3}"),
		("seq(series(ℯ^(x),x,2),x,1,3)", "{5/2,5,17/2}"),
		("seq(dominantTerm(x+x^2,x),x,1,3)", "{1,2,3}"),
		("seq(impDif(x^2+y^2=1,x,y),x,1,3)", "{−1/y,−2/y,−3/y}"),
		("seq(polyRemainder(x^3,x-1,x),x,1,3)", "{1,1,1}"),
		("seq(polyQuotient(x^3,x-1,x),x,1,3)", "{3,7,13}"),
		("seq(centralDiff(x^2,x),x,1,3)", "{2.,4.,6.}"),
		("constructMat(d(x^2*y,x,2),x,y,2,2)", "[[2,4][2,4]]"),
		// The counter in the other arguments: its value goes in there first.
		("seq(d(x^3,x,x),x,1,3)", "{3,12,6}"),
		("seq(tangentLine(x^2,x,x),x,2,4)", "{4,9,16}"),
		("seq(limit(x^2,x,x),x,2,4)", "{4,9,16}"),
		("seq(nDerivative(x^2,x=x),x,1,3)", "{2,4,6}"),
		("seq(∫(2*x+1,x,0,x),x,2,4)", "{6,12,20}"),
		("seq(Σ(x,x,1,x),x,1,4)", "{1,3,6,10}"),
		// A variable of its own.
		("seq(nDerivative(x^2,x=3),x,1,3)", "{6,6,6}"),
		("seq(Σ(x,x,1,3),x,1,4)", "{6,6,6,6}"),
		("seq(zeros(x^2-4,x)[1],x,2,4)", "{−2,−2,−2}"),
		("seq(zeros(x^2-4,x),x,2,4)", "[[−2,2][−2,2][−2,2]]"),
		("seq(solve(x^2=4,x),x,2,3)", "{x=−2 or x=2,x=−2 or x=2}"),
		("seq(fMin(x^2,x),x,1,3)", "{x=0,x=0,x=0}"),
		("seq(domain(√(x),x),x,1,2)", "{0≤x<∞,0≤x<∞}"),
		("seq(cos(x)|x=2,x,1,3)", "{cos(2),cos(2),cos(2)}"),
		("Σ(x^2|x=5,x,1,3)", "75"),
		("seq(x^2|x=2*x,x,1,3)", "{4,16,36}"),
		// Functions, and a stored counter.
		("f(x):=x^3", "Done"),
		("seq(d(f(x),x,2),x,1,3)", "{6,12,18}"),
		("seq(∫(f(x),x),x,2,4)", "{4,81/4,64}"),
		("seq(taylor(f(x),x,2),x,2,4)", "{0,0,0}"),
		("x:=5", "5"),
		("seq(d(x^3,x,2),x,1,3)", "{6,12,18}"),
		("seq(taylor(ℯ^(x),x,2),x,1,3)", "{5/2,5,17/2}"),
		("seq(∫(2*x+1,x),x,2,4)", "{6,12,20}"),
		("DelVar x", "Done"),
	]);
}

/// A function with an operation over its parameter: the argument goes into the answer, not into x^2 and x.
#[test]
fn operations_over_a_parameter() {
	auto(&[
		("t(x):=tangentLine(x^2,x,1)", "Done"),
		("t(3)", "5"),
		("t(x)", "2*x-1"),
		("t(1.5)", "2."),
		("t({1,2,3})", "{1,3,5}"),
		("seq(t(k),k,1,3)", "{1,3,5}"),
		("solve(t(x)=5,x)", "x=3"),
		("u(a,x):=tangentLine(x^2,x,a)", "Done"),
		("u(1,3)", "5"),
		("u(2,x)", "4*x-4"),
		("n(x):=normalLine(x^2,x,1)", "Done"),
		("n(3)", "0"),
		("c(x):=completeSquare(x^2-4*x+1,x)", "Done"),
		("c(5)", "6"),
		("c(x)", "(x-2)^2-3"),
		("q(x):=polyQuotient(x^3,x-1,x)", "Done"),
		("q(2)", "7"),
		("r(x):=polyRemainder(x^3,x^2-1,x)", "Done"),
		("r(2)", "2"),
		("i(x,y):=impDif(x^2+y^2=1,x,y)", "Done"),
		("i(1,2)", "−1/2"),
		("x:=7", "7"),
		("t(3)", "5"),
		("t(x)", "13"),
	]);
}

/// Σ of a power has factors over the rationals, and Π of a constant is one power.
#[test]
fn sums_and_products_up_to_a_letter() {
	auto(&[
		("Σ(k^4,k,1,n)", "n*(n+1)*(2*n+1)*(3*n^2+3*n-1)/30"),
		("Σ((2*k-1)^4,k,1,n)", "n*(2*n-1)*(2*n+1)*(12*n^2-7)/15"),
		("Π(2,k,1,n)", "2^n"),
		("Π(2,k,3,n)", "2^(n-2)"),
		("Π(a,k,1,n)", "a^n"),
		("Π(2*k,k,1,n)", "2^n*n!"),
	]);
}

/// Both sides of 4^x>2^x leave the numbers of a machine far from 0, and the check of the answer keeps their order. The
/// ends are those of the equation: −2 and 2 for 2^(x^2-1)>8.
#[test]
fn inequalities_with_two_powers() {
	auto(&[
		("solve(@e^(2*x)-3*@e^(x)+2<0,x)", "0<x<ln(2)"),
		("solve(@e^(2*x)-3*@e^(x)+2≥0,x)", "x≤0 or x≥ln(2)"),
		("solve(@e^(2*x)-3*@e^(x)+2≠0,x)", "x≠0 and x≠ln(2)"),
		("solve(@e^(2*x)-3*@e^(x)+2<0,x)|x>1/2", "1/2<x<ln(2)"),
		("solve(@e^(2*x)>@e^(x),x)", "x>0"),
		("solve(@e^(−2*x)-@e^(−x)<0,x)", "x>0"),
		("solve(@e^(x)+@e^(−x)>2,x)", "x≠0"),
		("solve(@e^(x)+@e^(−x)≥2,x)", "true"),
		("solve(@e^(2*x)-2*@e^(x)+1≤0,x)", "x=0"),
		("solve(@e^(2*x)>2*@e*@e^(x)-@e^(2),x)", "x≠1"),
		("solve(1<@e^(2*x)-@e^(x)<6,x)", "ln((√(5)+1)/2)<x<ln(3)"),
		("solve(4^(x)-2^(x)>0,x)", "x>0"),
		("solve(4^(x)-2^(x)>0 and x<3,x)", "0<x<3"),
		("solve(9^(x)-4*3^(x)+3≤0,x)", "0≤x≤1"),
		("solve(2^(2*x)-6*2^(x)+8>0,x)", "x<1 or x>2"),
		("solve(4^(x)>2^(x+3),x)", "x>3"),
		("solve(9^(x-1)<27^(x),x)", "x>−2"),
		("solve(8^(x)≤4^(x+1),x)", "x≤2"),
		("solve(3^(x+2)-3^(x)<72,x)", "x<2"),
		("solve((2/3)^(x)>9/4,x)", "x<−2"),
		("solve(2^(x^2)>2^(3*x-2),x)", "x<1 or x>2"),
		("solve(2^(x^2-1)>8,x)", "x<−2 or x>2"),
		("solve(3^(x^2)<81,x)", "−2<x<2"),
		("solve(2^(x^2-3*x)≤1/4,x)", "1≤x≤2"),
		("solve(3^(x)+3^(1-x)>4,x)", "x<0 or x>1"),
		("solve(5^(x)+5^(1-x)<6,x)", "0<x<1"),
		("solve(2^(x)+2^(−x)<5/2,x)", "−1<x<1"),
		("solve(x^2*@e^(x)-x*@e^(x)>0,x)", "x<0 or x>1"),
		("solve(@e^(−0.1*t)-@e^(−0.4*t)>0,t)", "t>0."),
		("solve(1000*1.05^(t)>1500*1.02^(t),t)", "t>13.9876"),
		("solve(500*1.03^(n)>400*1.05^(n),n)", "n<11.6031"),
		("solve(1.0001^(x)>1.0002^(x-100),x)", "x<200.01"),
		("solve(√(4^(x)-2^(x))<√(2),x)", "0≤x<1"),
		("solve(ln(@e^(2*x)-3*@e^(x)+3)>0,x)", "x<0 or x>ln(2)"),
		("solve(@e^(2*x)>a*@e^(x),x)|a>0", "x>ln(a) and a>0"),
		("solve(@e^(k*x)>@e^(x),x)|k>1", "x>0 and k>1"),
		("f(x):=@e^(2*x)-2*@e^(x)", "Done"),
		("f1(x):=d(f(x),x)", "Done"),
		("solve(f(x)>0,x)", "x>ln(2)"),
		("solve(f1(x)>0,x)", "x>0"),
		("solve(f1(x)<0,x)", "x<0"),
	]);
}

#[test]
fn inequalities_with_a_power_beside_other_functions() {
	auto(&[
		("solve(@e^(x)>x+2,x)", "x<−1.84141 or x>1.14619"),
		("solve(5*@e^(x)≥2*x+5,x)|−5≤x≤1", "−5≤x≤−2.23161 or 0.≤x≤1"),
		("solve((3*x-4)*@e^(x)≥3^(x+1),x)|x>0", "2.62934≤x≤35.9389"),
		("solve((4*x+5)/(3*x+4)<(1/2)^(x+1),x)", "−4/3<x<−1. or x<−1.70611"),
		("solve((3*x^2-3*x-9)/(−3*x+1)<4^(x+3),x)|x>0", "0<x<1/3 or x>0.363825"),
		("solve((3*x-1)*(−x-3)*(−4*x+3)>3^(x+3),x)", "−2.99326<x<−0.268662"),
		("solve(4^(2*x)-4^(x)<(1/2)^(x+3),x)", "x<0.073511"),
		("solve(x*ln(x)<10^(x-2),x)|x>0", "0<x<1.12604 or x>2.26952"),
		("solve((2*x+5)*ln(x)≤0,x)", "0<x≤1"),
		("solve((−2*x-3)*ln(x)≤0,x)", "x≥1"),
		("solve(x*√(x-2)≥0,x)", "x≥2"),
		("solve((x-1000)*(@e^(−x)-@e^(−2*x))>0,x)", "x<0 or x>1000"),
	]);
}

#[test]
fn domains_with_two_powers() {
	auto(&[
		("domain(√(4^(x)-2^(x)),x)", "0≤x<∞"),
		("domain(ln(@e^(2*x)-@e^(x)),x)", "0<x<∞"),
		("domain(√(9^(x)-4*3^(x)+3),x)", "−∞<x≤0 or 1≤x<∞"),
		("domain(ln(2^(x)-3^(x)),x)", "−∞<x<0"),
		("domain(√(@e^(x)+@e^(−x)-2),x)", "−∞<x<∞"),
		("domain(√(2^(x^2)-16),x)", "−∞<x≤−2 or 2≤x<∞"),
		("domain(1/√(@e^(2*x)-3*@e^(x)+2),x)", "−∞<x<0 or ln(2)<x<∞"),
	]);
}

/// cos(x)<3 holds everywhere, and between bounds there alone.
#[test]
fn a_wave_that_always_holds_keeps_its_bounds() {
	auto(&[
		("solve(cos(x)<3,x)", "true"),
		("solve(cos(x)<3,x)|0≤x≤5", "0≤x≤5"),
		("solve(cos(x)<3 and x>1,x)", "x>1"),
		("solve(sin(x)+2>0,x)|0≤x≤2*π", "0≤x≤2*π"),
		("solve(2*sin(x)^2-2*sin(x)+1>0,x)|0≤x<2*π", "0≤x<2*π"),
		("solve(cos(x)<3,x)|0≤x≤5 and x≠2", "0≤x≤5 and x≠2"),
		("f(x):=x+sin(x)", "Done"),
		("solve(d(f(x),x)≥0,x)|0≤x≤2*π", "0≤x≤2*π"),
	]);
	let degree = DisplaySettings {
		angle: AngleMode::Degree,
		..DisplaySettings::default()
	};
	session(&degree, &[("solve(sin(x)<2,x)|0≤x≤360", "0≤x≤360")]);
}

/// An inequality works out the sums, limits and derivatives in it, then solves what comes out (TI's software).
#[test]
fn inequalities_with_sums_and_limits() {
	auto(&[
		("solve(Σ(2*3^(k-1),k,1,n)>1000,n)", "n>log(1001,3)"),
		("solve(Σ(k,k,1,n)>1000,n)", "n<−(3*√(889)+1)/2 or n>(3*√(889)-1)/2"),
		("solve(Σ(k,k,1,n)>1000,n)|n>0", "n>(3*√(889)-1)/2"),
		("solve(Σ(k,k,1,n)≤100,n)|n≥1", "1≤n≤(3*√(89)-1)/2"),
		("solve(Σ(k,k,1,n)≠55,n)|n>0", "n>0 and n≠10"),
		("solve(Σ((1/2)^k,k,0,n)>1.9,n)", "n>3.32193"),
		("solve(100*Σ(1.05^k,k,0,n-1)≥2000,n)", "n≥14.2067"),
		("s(n):=Σ(100*1.05^(k-1),k,1,n)", "Done"),
		("solve(s(n)>2000,n)", "n>14.2067"),
		("solve(Σ(k*x,k,1,3)>12,x)|x>0", "x>2"),
		("solve(Σ(k*x,k,1,3)>12 and limit(x+h,h,0)<9,x)", "2<x<9"),
		("solve(Σ(x^k,k,0,2)>0,x)", "true"),
		("solve(Σ(x^k,k,0,2)<0,x)", "false"),
		("solve(Σ(x^k,k,0,3)≥0,x)|x<2", "−1≤x<2"),
		("solve(sum(seq(x^k,k,0,2))>3,x)", "x<−2 or x>1"),
		("solve(Π(x+k,k,0,2)>0,x)", "−2<x<−1 or x>0"),
		("solve(limit((x+h)^2,h,0)>4,x)|x>0", "x>2"),
		("solve(limit((x+h)^2,h,0)≠4,x)", "x≠−2 and x≠2"),
		("f(x):=x^2-4*x", "Done"),
		("m(x):=limit((f(x+h)-f(x))/h,h,0)", "Done"),
		("solve(m(x)>0,x)|x<9", "2<x<9"),
		("g(t):=d(i^3,i)|i=t", "Done"),
		("solve(g(t)>8,t)|t>0", "t>2*√(6)/3"),
		("q(t):=max(zeros(i^2-5*i+6,i))*t", "Done"),
		("solve(q(t)>9,t)|t>0", "t>3"),
		("l(t):=limit((1+t/i)^i,i,∞)", "Done"),
		("solve(l(t)>8,t)", "t>3*ln(2)"),
		("solve(Σ(k^2,k,1,n)>100,n)|n>0", "n>6.20678"),
		("solve(x^2>1,x)|x>Σ(k,k,1,2)", "x>3"),
		("solve(x^2>4,x)|x<Σ(k,k,1,2) and x>0", "2<x<3"),
		("solve(limit(@e^(−a*t),t,∞)<x,x)|a>0", "x>0 and a>0"),
		("w(a):=solve(limit(x+h,h,0)>a,x)|x<10", "Done"),
		("w(2)", "2<x<10"),
		("w(20)", "false"),
		// Without a closed form the entry stays.
		("solve(Σ(1/k,k,1,n)>3,n)", "∑(1/k,k,1,n)>3"),
		("solve(limit(sin(n),n,∞)<x,x)", "limit(sin(n),n,∞)<x"),
	]);
}

/// zeros( ) has the order of its answer inside an expression too, and a list of a command after `|` is one list.
#[test]
fn zeros_in_an_expression() {
	auto(&[
		("zeros(x^2-4,x)[1]", "−2"),
		("zeros(x^3-6*x^2+11*x-6,x)[1]", "1"),
		("zeros(x^2-4,x)-{1,2}", "{−3,0}"),
		("sum(zeros(x^2-4,x)*{1,2})", "2"),
		("mid(zeros(x^3-6*x^2+11*x-6,x),2)", "{2,3}"),
		("augment(zeros(x^2-4,x),{1})", "{−2,2,1}"),
		("Δlist(zeros(x^2-4,x))", "{4}"),
		("cumulativeSum(zeros(x^2-4,x))", "{−2,0}"),
		("abs(zeros(x^2-2*x-3,x))", "{1,3}"),
		("√(zeros(x^2-5*x+4,x))", "{1,2}"),
		("cZeros(x^3-x^2+x-1,x)[3]", "1"),
		("zeros(x^2-4,x)[1]|x>0", "2"),
		("zeros(x^2-4,x)+zeros(x-9,x)", "Error 240"),
		// The letters keep the order that they have alone.
		("zeros(x^2-a^2,x)", "{a,−a}"),
		("zeros(x^2-a^2,x)[1]", "a"),
		("zeros(x^2-a*x,x)[1]", "a"),
		// A counter, and a function: the order of each number.
		("seq(zeros(x^2-k*x,x)[1],k,−2,2)", "{−2,−1,0,0,0}"),
		("seq(zeros(x^2-4,x)[k],k,1,2)", "{−2,2}"),
		("Σ(zeros(x^2-k^2,x)[1],k,1,3)", "−6"),
		("f(x):=x^3-3*x", "Done"),
		("{zeros(d(f(x),x),x),f(zeros(d(f(x),x),x))}", "[[−1,1][2,−2]]"),
		("d(f(x),x,2)|x=zeros(d(f(x),x),x)[1]", "−6"),
		("f(x)|x=zeros(d(f(x),x),x)", "{2,−2}"),
		("g(p):=zeros(p,x)[1]", "Done"),
		("g(x^2-4)", "−2"),
		("q(u):=zeros(t^2-u,t)[2]", "Done"),
		("q(4)", "2"),
		("q(x)", "√(x)"),
		("d(q(x),x)|x=4", "1/4"),
		// x+1 was {−2,3}: the engine added 1 to the last element.
		("x+1|x=zeros(x^2-4,x)", "{−1,3}"),
		("x^2-3*x+1|x=zeros(x^2-4,x)", "{11,−1}"),
		("x+1|x=seq(k,k,1,3)", "{2,3,4}"),
		("x+1|x=polyCoeffs(t^2+√(2)*t+3,t)", "{2,√(2)+1,4}"),
		("x+1|x=newList(3)", "{1,1,1}"),
		("h(t):=x^2-3*x+1|x=zeros(x^2-t,x)", "Done"),
		("h(4)", "{11,−1}"),
	]);
}

#[test]
fn systems_with_real_points_among_complex_solutions() {
	auto(&[
		("solve(x^2+y^2=0 and x*(x^2+y^2)=0,{x,y})", "x=0 and y=0"),
		("solve(x^2+y^2=0,{x,y})", "x=0 and y=0"),
		("solve(x^2+y^2=0,{x,y})|x≥0", "x=0 and y=0"),
		("solve(x^2+y^2=0,{x,y})|x>0", "false"),
		("solve(x^3+x+1=0 and y=1/x,{x,y})|y>0", "false"),
		("solve((x-1)^2+(y-2)^2=0,{x,y})", "x=1 and y=2"),
		("solve(x^2+y^2+z^2=1 and x=1,{x,y,z})", "x=1 and y=0 and z=0"),
		(
			"solve((x^2+y^2)*(x-1)=0 and (x^2+y^2)*(y-1)=0,{x,y})",
			"x=1 and y=1 or x=0 and y=0",
		),
		("solve((x^2+y^2)*(x+y-2)=0,{x,y})", "x=2-@c1 and y=@c1 or x=0 and y=0"),
		("zeros({x^2+y^2},{x,y})", "[[0,0]]"),
		("solve(x^2+y^2=−1,{x,y})", "false"),
		("solve(x*y=0 and x*(x-1)*(y+x)=0,{x,y})", "x=0 and y=@c2 or x=1 and y=0"),
		(
			"solve(x*sin(y)=0 and x*(x-1)=0,{x,y})",
			"x=0 and y=@c3 or x=1 and y=@n1*π",
		),
	]);
}

#[test]
fn systems_that_the_engine_answers_with_wrong_or_single_points_stay_as_typed() {
	for entry in [
		"solve(sin(x)-sin(y)=0 and cos(x)-cos(y)=0,{x,y})",
		"solve(sin(x)+sin(y)=1 and cos(x)+cos(y)=0,{x,y})",
		"solve(sin(x-y)=0 and cos(x-y)=1,{x,y})",
		"solve(sin(x)=sin(y),{x,y})",
		"zeros({sin(x)-sin(y),cos(x)-cos(y)},{x,y})",
		"solve(abs(x)+abs(y)=1 and x+y=1,{x,y})",
	] {
		auto(&[(entry, entry)]);
	}
	auto(&[
		(
			"solve(sin(x)+cos(y)=2 and sin(x)=1,{x,y})",
			"x=2*@n2*π+π/2 and y=2*@n3*π",
		),
		("solve(sin(x)=2 and y=x,{x,y})", "false"),
		("solve(abs(x)=1 and abs(y)=x,{x,y})", "x=1 and y=1 or x=1 and y=−1"),
	]);
}

#[test]
fn relations_joined_with_or_and_open_integrals() {
	auto(&[
		("x>1 or x<0", "x<0 or x>1"),
		("x>1 or x<0 or x=1/2", "x<0 or x=1/2 or x>1"),
		("x=3 or x<1", "x<1 or x=3"),
		("x>1 xor x<5", "x≤1 or x≥5"),
		("s:=solve(x^2=4,x)", "x=−2 or x=2"),
		("s and x>0", "x=2"),
		("s and x>5", "false"),
		("s and x<5", "x=−2 or x=2"),
		("x^2|s", "4"),
		("x^3|s", "x^3"),
		("√(x)|x=−1 or x=−2", "√(x)"),
		("c:=∫(sin(t^t),t)", "∫(sin(t^t),t)"),
		("d(c,t)", "sin(t^t)"),
		("t:=5", "5"),
		("d(c,t)", "sin(3125)"),
	]);
}

#[test]
fn logarithms_of_numbers_in_a_sum() {
	auto(&[
		("ln(10^30)", "30*ln(10)"),
		("3*ln(2)+ln(5)", "ln(40)"),
		("ln(5)+2*ln(10)", "ln(500)"),
		("ln(100)-ln(8)", "ln(25/2)"),
		("2*ln(2)-3*ln(3)", "ln(4/27)"),
		("ln(50)-ln(2)", "2*ln(5)"),
		("ln(50)+ln(20)", "3*ln(10)"),
		("ln(5)-ln(10)", "−ln(2)"),
		("ln(1/2500)", "−2*ln(50)"),
		("−2*ln(5)-2*ln(500)", "−4*ln(50)"),
		("ln(7)+7*ln(6)", "7*ln(6)+ln(7)"),
		("ln(6)+x", "x+ln(6)"),
		("ln(8)+x+ln(5)", "x+ln(40)"),
	]);
}

#[test]
fn piecewise_in_the_last_value_of_a_piecewise() {
	let nested = |levels: u32| (0..levels).fold("0".to_owned(), |rest, k| format!("piecewise({k},x={k},{rest})"));
	auto(&[
		(
			"piecewise(1,x=1,piecewise(2,x=2,3))",
			"piecewise(1,x=1,2,x=2,3,x≠1 and x≠2)",
		),
		("piecewise(1,x=1,piecewise(2,x=2))", "piecewise(1,x=1,2,x=2)"),
		("piecewise(1,x>0,piecewise(2,x>−1,3))|x=−5", "3"),
		(&format!("{}|x=17", nested(30)), "17"),
		(&format!("{}|x=40", nested(30)), "0"),
	]);
}

#[test]
fn elements_of_a_matrix_of_one_row() {
	auto(&[
		("[[a,b]][1]", "[[a,b]]"),
		("[[a,b]][1,2]", "b"),
		("[[a,b]][2]", "Error 230"),
		("[[a,b]][1,3]", "Error 230"),
		("[[a,b]][k]", "[[a,b]][k]"),
		("[[1,2]][1]", "[[1,2]]"),
	]);
}

#[test]
fn undef_in_a_list_leaves_the_other_elements() {
	auto(&[
		("{undef,x}", "{undef,x}"),
		("{undef,x}+1", "{undef,x+1}"),
		("{undef,x}|x=3", "{undef,3}"),
		("{limit(sin(1/x),x,0),y}", "{undef,y}"),
	]);
}

#[test]
fn systems_where_each_equation_has_all_unknowns() {
	auto(&[
		("solve(x*y=a and x+y^2=1,{x,y})|a=−3", "x=−1.79458 and y=1.6717"),
		("solve(x^3+y=−3 and x+y=1,{x,y})", "x=−1.79632 and y=2.79632"),
		("zeros({x*y+3,x+y^2-1},{x,y})", "[[−1.79458,1.6717]]"),
		// x^3+x^2+3*x+1 has a root: this one was false.
		(
			"solve(x+y+z=−3 and x*y=1 and z=x^2,{x,y,z})",
			"x=−0.361103 and y=−2.76929 and z=0.130395",
		),
		(
			"solve(x^2+y^2=1 and y=x^3+a,{x,y})|a=1",
			"x=−1 and y=0 or x=−0.543689 and y=0.839287 or x=0 and y=1",
		),
		("solve(1/x+1/y=1 and x^2+y=5,{x,y})", "x=−2.0796 and y=0.675282"),
		("solve(x^2+y^2=1 and x*y=2,{x,y})", "false"),
		("solve({x*y=6,x^3+y^3=9},{x,y})|x≠1", "false"),
		("solve({x*y=6,x^3+y^3=9},{x,y})|x>1", "false"),
		("zeros({x*y-6,x^3+y^3-9},{x,y})|x≠1", "{}"),
		("solve(x*y=a and x+y^2=1,{x,y})", "x*y=a and x+y^2=1"),
	]);
}

#[test]
fn systems_with_one_unknown_given_by_the_others() {
	auto(&[
		("solve(x*y=1 and ln(x)=y,{x,y})", "x=1.76322 and y=0.567143"),
		("zeros({x*y-1,ln(x)-y},{x,y})", "[[1.76322,0.567143]]"),
		(
			"zeros({ℯ^(z)*y-1,−y-sin(z)},{y,z})",
			"[[0.041458,3.18306][0.001871,6.28131][0.000081,9.42486][0.000003,12.5664][1.50702ᴇ−7,15.708][6.51284ᴇ−9,18.8496][2.81413ᴇ−10,21.9911]]",
		),
		(
			"solve(x*y=1 and ln(x)=y and z=x+y,{x,y,z})",
			"x=1.76322 and y=0.567143 and z=2.33037",
		),
		("solve(y=ℯ^(x) and y=−x^2-1,{x,y})", "false"),
		("solve(x*y=0 and y=x-1,{x,y})", "x=0 and y=−1 or x=1 and y=0"),
	]);
}

#[test]
fn a_whole_power_goes_to_the_factors() {
	auto(&[
		("(1/x)^3", "1/x^3"),
		("(x/y)^2", "x^2/y^2"),
		("(2*x)^3", "8*x^3"),
		("(x*y)^2", "x^2*y^2"),
		("(−2*y)^4", "16*y^4"),
		("{1/x,2}^2", "{1/x^2,4}"),
		("f(x):=(1/x)^3", "Done"),
		("f(t)", "1/t^3"),
		("f(2)", "1/8"),
		("(a/b)^n", "(a/b)^n"),
		// Matrices do not commute.
		("a:=[1,2;3,4]", "[[1,2][3,4]]"),
		("b:=[1,1;0,1]", "[[1,1][0,1]]"),
		("(a*b)^2-a*b*a*b", "[[0,0][0,0]]"),
	]);
}

#[test]
fn a_chain_of_squares_takes_no_time() {
	let mut rows = vec![("b0:=c0+1".to_owned(), "c0+1".to_owned())];
	for i in 1..=8 {
		let last = rows[i - 1].1.clone();
		rows.push((format!("b{i}:=b{0}*b{0}+c{i}", i - 1), format!("({last})^2+c{i}")));
	}
	let rows: Vec<(&str, &str)> = rows.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
	let start = std::time::Instant::now();
	auto(&rows);
	assert!(start.elapsed().as_secs() < 60);
}

#[test]
fn functions_with_a_unit_in_each_branch() {
	auto(&[
		("fa(x):=when(x>0,x*_m,−x*_m)", "Done"),
		("fa(−3)", "3.*_m"),
		("fa(q)", "piecewise(q,q>0,−q,q≤0)*_m"),
		("h(n):=when(n<1,0*_m,h(n-1)+1*_m)", "Done"),
		("h(60)", "60.*_m"),
	]);
}

/// TI's Domain error for more degrees of freedom, trials or events than it takes; right values up to there.
#[test]
fn large_parameters() {
	auto(&[
		("tCdf(0,1,1999999)", "0.341345"),
		("tCdf(0,1,2000000)", "Error 260"),
		("invt(0.6,1ᴇ16)", "Error 260"),
		("FCdf(0,1,1000000,1000000)", "0.5"),
		("FCdf(0,1,3,1999997)", "0.608375"),
		("FCdf(0,1,3,1999998)", "Error 260"),
		("invF(0.5,1ᴇ30,1ᴇ30)", "Error 260"),
		("χ²Cdf(0,2000000,2000000)", "0.500133"),
		("χ²Cdf(0,3,2000001)", "Error 260"),
		("binomPdf(999999,0.5,500000)", "0.000798"),
		("binomPdf(1000000,0.5,500000)", "Error 260"),
		("poissCdf(999999,0,999999)", "0.500266"),
		("poissCdf(1000000,0,1000000)", "Error 260"),
		("poissCdf(3,10,∞)", "0.001102"),
		("tTest 100,100.01,15,1ᴇ7", "Error 260"),
		("tInterval 100,15,1ᴇ7", "Error 260"),
		("tTest_2Samp 20,3,1ᴇ7,20.01,4,1ᴇ7", "Error 260"),
		("FTest_2Samp 3,1ᴇ7,3.001,1ᴇ7", "Error 260"),
		("χ²GOF {10,20},{15,15},2000000", "Done"),
		("χ²GOF {10,20},{15,15},2000001", "Error 260"),
		("χ²GOF {10,20},{15,15},1.5", "Error 260"),
		("invBinomN(0.5,0.3,1000000)", "Error 780"),
	]);
}

/// A condition with `or`: the answer when it is the same for each value, else the condition is left out, as in TI. But
/// it counts for the unknown of solve and zeros.
#[test]
fn a_condition_that_fails_leaves_the_next_entry_alone() {
	auto(&[
		("solve(x^2=4,x)|x>0 and y+1>2", "Error 200"),
		("solve(x^2=4,x)", "x=−2 or x=2"),
		("√(x^2)", "abs(x)"),
	]);
}

#[test]
fn a_condition_with_or() {
	auto(&[
		("sol:=solve(x^2=4,x)", "x=−2 or x=2"),
		("x^2|sol", "4"),
		("x|sol", "x"),
		("x^2|x=−2 or x=2", "4"),
		("x^2*y|x=−2 or x=2", "4*y"),
		("x^2|x=−a or x=a", "a^2"),
		("x^2+y|(x=−1 or x=1) and y=3", "4"),
		("x^2+y^2|(x=1 and y=2) or (x=2 and y=1)", "5"),
		("sin(x)|x=0 or x=π", "0"),
		("x^2=4|sol", "true"),
		("x+1|x=1 or x=2", "x+1"),
		("1/x|x=0 or x=1", "1/x"),
		("x^2|x=1 or x=2 and y=1", "x^2"),
		("x|x>0 or x<−1", "x"),
		("solve(x^2=4,x)|x=2 or x=5", "x=−2 or x=2"),
		("solve(x^2=4,x)|x<−3 or x>1", "x=2"),
		("solve(x^2=4,x)|x<5 or x>1", "x=−2 or x=2"),
		("solve(x^2=4,x)|(x<−3 or x>1) and x<2", "false"),
		("solve(x^2>4,x)|x<−3 or x>5", "x<−3 or x>5"),
		("solve(floor(x)=2,x)|x<5/2 or x>10", "2≤x<5/2"),
		("zeros(x^3-x,x)|x<−1/2 or x>1/2", "{−1,1}"),
		("cZeros(x^2-4,x)|x<−3 or x>1", "{2}"),
		("fMin(x^2,x)|x<−3 or x>1", "Error 200"),
		("nSolve(x^2=4,x)|x<−3 or x>1", "Error 200"),
		("x:=7", "7"),
		("x^2|x=−2 or x=2", "4"),
		("x+1|x=1 or x=2", "8"),
		("x", "7"),
	]);
}

#[test]
fn the_integral_of_an_equation() {
	auto(&[
		("∫(x=2,x,0,1)", "1/2=2"),
		("∫(2*y=4,y,0,2)", "4=8"),
		("∫(x=2,x,0,a)", "a^2/2=2*a"),
		("∫(x^2=1/x,x,1,2)", "7/3=ln(2)"),
		// Not a number.
		("∫(x<2,x,0,1)", "∫(x<2,x,0,1)"),
	]);
}

#[test]
fn infinity_beside_a_number() {
	auto(&[
		("∞=π", "false"),
		("−∞=1", "false"),
		("∞≠π", "true"),
		("∞=−∞", "false"),
		("∞≠−∞", "true"),
		("∞=∞", "true"),
		("∞=x", "∞=x"),
		("{∞,x}={∞,1}", "{true,x=1}"),
		("when(∞=π,1,2)", "2"),
	]);
}

#[test]
fn integrals_that_begin_beside_a_pole() {
	auto(&[
		("(∫(1/(x-1)^2,x,1.000001,2)-999999)*10^6", "0."),
		("(∫(1/(x-2)^2,x,2.000001,3)-999999)*10^6", "0."),
		("(∫(1/(x-1)^2,x,1.0001,2)-9999)*10^6", "0."),
	]);
}

#[test]
fn one_equation_in_a_list() {
	auto(&[
		("zeros({x^3-x-3},x)", "{1.6717}"),
		("solve({x^3-x-3=0},x)", "x=1.6717"),
		("zeros({x^2-3},x)", "{−√(3),√(3)}"),
		("zeros({x^2-3},{x})", "[[√(3)][−√(3)]]"),
		("cSolve({x^2=−1},x)", "x=@i or x=−@i"),
		("l:={x^3-x-3}", "{x^3-x-3}"),
		("zeros(l,x)", "{1.6717}"),
	]);
}

/// TI's answers: a matrix with one row is a matrix also with names in it.
#[test]
fn matrices_with_one_row() {
	auto(&[
		("n(t):=[[t,t+1]]", "Done"),
		("n(x)", "[[x,x+1]]"),
		("2*n(x)", "[[2*x,2*(x+1)]]"),
		("n(x)+n(y)", "[[x+y,x+y+2]]"),
		("n(x)[1]", "[[x,x+1]]"),
		("n(x)[1,2]", "x+1"),
		("2*n(x)[1,2]", "2*(x+1)"),
		("n(x)[1,3]", "Error 230"),
		("n(x)*n(x)", "Error 230"),
		("n(x)^2", "Error 232"),
		("sum(n(x))", "[[x,x+1]]"),
		("sum([[1,2][3,4]])", "[[4,6]]"),
		("Σ(n(i),i,1,3)", "[[6,9]]"),
		("∏(n(i),i,1,3)", "Error 230"),
		("∏([[k,1][1,k]],k,1,2)", "[[3,3][3,3]]"),
		("d(n(x),x)", "[[1,1]]"),
		("solve(n(x)[1,2]=4,x)", "x=3"),
		("p(t):=when(t>0,[[t,1]],[[1,t]])", "Done"),
		("p(x)", "piecewise([[x,1]],x>0,[[1,x]],x≤0)"),
		("g(t):=mat▶list([[t,1]])", "Done"),
		("g(x)", "{x,1}"),
		("u(t):={t,det([[t,1][1,t]])}", "Done"),
		("u(x)", "{x,x^2-1}"),
		("det(n(x))", "Error 232"),
		("det([1,2,3])", "Error 232"),
		("det([[1,2][3,4]])", "−2"),
	]);
}

/// TI's answers in the formats Rectangular and Polar: the principal value; `solve` keeps to real numbers.
#[test]
fn odd_roots_of_negative_numbers_in_a_complex_format() {
	for complex in [ComplexFormat::Rectangular, ComplexFormat::Polar] {
		let s = DisplaySettings {
			complex,
			..DisplaySettings::default()
		};
		session(
			&s,
			&[
				("abs((−8)^(1/3)-(1+√(3)*@i))", "0"),
				("x:=−8", "−8"),
				("abs(x^(1/3)-(1+√(3)*@i))", "0"),
				("abs(root(x,3)-(1+√(3)*@i))", "0"),
				("real((−8)^(2/3))", "−2"),
				("−8^(1/3)", "−2"),
				("solve(y^3=−8,y)", "y=−2"),
			],
		);
	}
	auto(&[("(−8)^(1/3)", "−2"), ("root(−8,3)", "−2"), ("(−8)^(2/3)", "4")]);
}

/// Giac 1.9 took each of these conditions for true, and kept its own bound on the variable for later entries.
#[test]
fn a_root_that_is_positive_but_at_one_point() {
	auto(&[
		("when(√(x)>0,1,2)", "piecewise(1,√(x)≠0,2,√(x)=0)"),
		("when(√(t-3)>0,1,2)", "piecewise(1,√(t-3)≠0,2,√(t-3)=0)"),
		("when(√(x)≤0,1,2)", "piecewise(1,√(x)=0,2,√(x)≠0)"),
		("when(√(x)>−1,1,2)", "1"),
		("when(x=y,1,2)|x>y", "2"),
		("h(y):=when(√(y)>0,1,2)", "Done"),
		("h(0)", "2"),
		("h(z)", "piecewise(1,√(z)≠0,2,√(z)=0)"),
		("√(z^2)", "abs(z)"),
		("√(x^2)", "abs(x)"),
	]);
}

/// Giac 1.9 left π/(2*π)^2 in these.
#[test]
fn integrals_in_degrees_have_their_pi_cancelled() {
	let degrees = DisplaySettings {
		angle: AngleMode::Degree,
		..DisplaySettings::default()
	};
	session(
		&degrees,
		&[
			("∫((sin(x))^2,x)", "x/2-45*sin(2*x)/π"),
			("∫((cos(2*x))^2,x)", "45*sin(4*x)/(2*π)+x/2"),
			("∫((sin(a*x))^2,x)", "x/2-45*sin(2*a*x)/(π*a)"),
		],
	);
}

/// TI's answers. A sum in which nothing cancels stays as it is here.
#[test]
fn powers_of_sums_that_cancel() {
	auto(&[
		("(x+√(2))^2-x^2", "2*√(2)*x+2"),
		("(x+1)^2-x^2", "2*x+1"),
		("(x+1)^2-(x-1)^2", "4*x"),
		("(x+1)*(x-1)-x^2", "−1"),
		("(x+1/2)^2-x^2", "x+1/4"),
		("(x+1.5)^2-x^2", "3.*x+2.25"),
		("(x+√(2))^4-x^4", "4*√(2)*x^3+12*x^2+8*√(2)*x+4"),
		("(x-3)^2+2", "x^2-6*x+11"),
		("f(x):=x^2", "Done"),
		("f(x+1)-f(x)", "2*x+1"),
		("(x+1)^2-y", "(x+1)^2-y"),
		("1/(x+1)^2-1/x^2", "1/(x+1)^2-1/x^2"),
		("completeSquare(x^2-6*x+11,x)", "(x-3)^2+2"),
	]);
}

/// Giac says true, also at 0.
#[test]
fn squares_and_roots_under_a_bound_with_zero_in_it() {
	auto(&[
		("when(x^2>0,1,2)|x>−1", "piecewise(1,x^2≠0,2,x^2=0)"),
		("when(√(x)≤0,1,2)|x>−1", "piecewise(1,√(x)=0,2,√(x)≠0)"),
		("when(x^2>0,1,2)|x>0", "1"),
		("when(x^2>0,1,2)|x<−1", "1"),
		("x^2>0|x>−1", "x^2≠0"),
		("x^2≤0|x>−1", "x^2=0"),
		("x^2>0|x>0", "true"),
		("x^2≥0|x>−1", "true"),
		("x=2|x>2", "false"),
	]);
}

#[test]
fn decimals_that_differ_in_the_last_digit() {
	auto(&[
		("ln(8.)=3*ln(2.)", "true"),
		("1/3.*3=1", "true"),
		("ln(8.)<3*ln(2.)", "false"),
		("ln(8.)≠3*ln(2.)", "false"),
		("when(ln(8.)=3*ln(2.),1,2)", "1"),
		("{ln(8.),1}={3*ln(2.),2}", "{true,false}"),
		("1.0000000000001=1", "false"),
		("ln(8.)+0.0000000001=3*ln(2.)", "false"),
	]);
	let approximate = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	session(
		&approximate,
		&[
			("ln(8)=3*ln(2)", "true"),
			("1/3*3=1", "true"),
			("tan(π/8)=√(2)-1", "true"),
			("1.0000000000001=1", "false"),
			("√(2)=1.4142135623731", "true"),
		],
	);
}

#[test]
fn gcd_and_lcm_of_decimals() {
	auto(&[
		("gcd(2.5,5)", "2.5"),
		("lcm(2.5,5)", "5."),
		("gcd({0.1,2.5},{0.3,1/2})", "{0.1,0.5}"),
		("lcm(0.2,0.3)", "0.6"),
		("gcd(1/3.,2)", "1."),
	]);
}

#[test]
fn systems_have_the_cases_of_their_letters() {
	auto(&[
		(
			"solve(x*y=a and x*y*(x-1)=0,{x,y})",
			"x=1 and y=a or x=0 and y=@c1 and a=0 or x=@c2 and y=0 and a=0",
		),
		(
			"solve(x*y=a and x*(y-1)=0,{x,y})",
			"x=a and y=1 or x=0 and y=@c3 and a=0",
		),
		("solve(x*y=a and x=0,{x,y})", "x=0 and y=@c4 and a=0"),
		(
			"solve(x*(a-x-y)=0 and y*(b-x-y)=0,{x,y})",
			"x=0 and y=0 or x=0 and y=b or x=a and y=0 or x=b-@c5 and y=@c5 and a=b",
		),
		("solve(x+y=1 and x+y=a,{x,y})", "x=1-@c6 and y=@c6 and a=1"),
		("solve(a*x=a and y=x,{x,y})", "x=1 and y=1 or x=@c7 and y=@c7 and a=0"),
		("solve(X*Y=A and X=0,{X,Y})", "x=0 and y=@c8 and a=0"),
		("solve(x*(x-1)=0 and x=a,x)", "x=0 and a=0 or x=1 and a=1"),
		("zeros({x*(x-1),x-a},x)", "{piecewise(0,a=0),piecewise(1,a=1)}"),
		("solve(x*y=a and x*y*(x-1)=0,{x,y})|a>0", "x=1 and y=a"),
		// A line that the general answer leaves out, as it divides by its constant.
		("solve(x*y=a,{x,y})", "x=@c9 and y=a/@c9 or x=0 and y=@c10 and a=0"),
		(
			"solve(a*x+b*y=c,{x,y})",
			"x=−(b*@c11-c)/a and y=@c11 or x=@c12 and y=c/b and a=0 or x=@c13 and y=@c14 and a=0 and b=0 and c=0",
		),
	]);
	// TI has the general answer only.
	auto(&[
		("solve(a*x+y=1 and x+a*y=1,{x,y})", "x=1/(a+1) and y=1/(a+1)"),
		("solve(a*x+y=0 and x+a*y=0,{x,y})", "x=0 and y=0"),
		("solve(x^2+y^2=r^2 and x+y=r,{x,y})", "x=r and y=0 or x=0 and y=r"),
		(
			"solve(m*v+n*w=m*u and m*v^2+n*w^2=m*u^2,{v,w})",
			"v=u and w=0 or v=(m*u-n*u)/(m+n) and w=2*m*u/(m+n)",
		),
		("solve(x*y=a^2+b^2 and x*y=0,{x,y})", "x*y=a^2+b^2 and x*y=0"),
	]);
}

#[test]
fn systems_of_products_have_a_solution_for_each_factor() {
	auto(&[
		("solve(sin(x)*y=0 and x*y=0,{x,y})", "x=@c1 and y=0 or x=0 and y=@c2"),
		("solve(abs(x)*y=0 and x*y=0,{x,y})", "x=@c3 and y=0 or x=0 and y=@c4"),
		("solve(√(x)*y=0 and x*y=0,{x,y})", "x=@c5 and y=0 or x=0 and y=@c6"),
		("solve(ln(x)*y=0 and x*y=0,{x,y})", "x=@c7 and y=0"),
		(
			"solve(sin(x)*y=0 and x+y=0,{x,y})",
			"x=0 and y=0 or x=−@n1*π and y=@n1*π",
		),
		("solve(sin(x)*y=0 and x*y=1,{x,y})", "x=@n2*π and y=1/(@n2*π)"),
		("solve(sin(x)=sin(y) and x+y=0,{x,y})", "x=−@n3*π and y=@n3*π"),
		("zeros({abs(x)*y,x*y},{x,y})", "[[@c8,0][0,@c9]]"),
		(
			"solve(sin(x)*y=a and x*y=0,{x,y})",
			"x=@c10 and y=0 and a=0 or x=0 and y=@c11 and a=0",
		),
	]);
}

#[test]
fn integrals_of_slopes_with_max_and_of_unknown_functions() {
	auto(&[
		("∫(d(max(x,1),x),x,0,2)", "1"),
		("∫(d(min(x,1),x),x,2,0)", "−1"),
		("∫(x*d(max(x,1),x),x,0,2)", "3/2"),
		("∫(d(max(x,x^2),x),x,0,2)", "4"),
		("∫(d(max(sin(x),0),x),x,0,2*π)", "0"),
		("∫(d(g(x),x),x,0,2)", "∫(d(g(x),x),x,0,2)"),
		("∫(d(max(x,a),x),x,0,2)", "∫(d(max(x,a),x),x,0,2)"),
		("2*∫(d(g(x),x),x,0,2)+1", "2*∫(d(g(x),x),x,0,2)+1"),
		("nInt(d(g(x),x),x,0,2)", "nInt(d(g(x),x),x,0,2)"),
		("nInt(nInt(d(g(x),x),x,0,t),t,0,1)", "nInt(nInt(d(g(x),x),x,0,t),t,0,1)"),
	]);
}

#[test]
fn open_integrals_keep_their_functions_beside_other_terms() {
	auto(&[
		("∫(sin(t^t)+t,t)", "∫(sin(t^t),t)+t^2/2"),
		("∫(2*t^t,t)", "2*∫(t^t,t)"),
		("∫(sin((t+1)^t)*2+t^2,t)", "2*∫(sin((t+1)^t),t)+t^3/3"),
		("∫(x^x*(ln(x)+1)+x,x)", "x^x+x^2/2"),
		("∫(sin(t^t),t)-t", "∫(sin(t^t),t)-t"),
		("d(∫(sin(t^t),t),t,2)-d(sin(t^t),t)", "0"),
		("d(∫(x^3,x),x,3)", "6*x"),
		("t:=5", "5"),
		("∫(sin(t^t)+t,t)", "∫(sin(t^t),t)+25/2"),
	]);
}

#[test]
fn nested_first_values_of_a_piecewise_take_no_longer_than_one() {
	let mut entry = "x".to_owned();
	for k in 1..=30 {
		entry = format!("piecewise({entry},y>{k},{k})");
	}
	let started = std::time::Instant::now();
	auto(&[
		(&entry, "piecewise(x,y>30,30,y≤30)"),
		(
			"piecewise(piecewise(x,y>0),x>1,3*x,x<0)",
			"piecewise(piecewise(x,y>0),x>1,3*x,x<0)",
		),
	]);
	assert!(started.elapsed().as_secs() < 60);
}

#[test]
fn equations_that_hold_on_a_stretch() {
	auto(&[
		("solve(abs(x-1)+abs(x)=1,x)", "0≤x≤1"),
		("solve(abs(x)-abs(x-1)=1,x)", "x≥1"),
		("solve(√((x-1)^2)+√(x^2)=1,x)", "0≤x≤1"),
		("zeros(abs(x-1)+abs(x)-1,x)", "zeros(abs(x-1)+abs(x)-1,x)"),
		("solve(abs(x-1)+abs(x-2)+abs(x-3)=5,x)", "x=1/3 or x=11/3"),
		("solve(abs(x^2-1)+abs(x)=1,x)", "x=−1 or x=0 or x=1"),
		("solve(max(x,1)=1,x)", "x≤1"),
		("solve(min(x,1)=1,x)", "x≥1"),
		("solve(max(x^2,x)=x^2,x)", "x≤0 or x≥1"),
		("zeros(max(x^2-1,0)-3,x)", "{−2,2}"),
		("solve(floor(x)=1,x)", "1≤x<2"),
		("solve(ceiling(x)=2,x)", "1<x≤2"),
		("solve(floor(x)^2=4,x)", "−2≤x<−1 or 2≤x<3"),
		("solve(floor(x)=1/2,x)", "false"),
		("solve(floor(x)=c,x)", "floor(x)=c"),
		("solve(max(sin(x),0)=0,x)", "max(sin(x),0)=0"),
		("f(t):=abs(t-1)+abs(t)", "Done"),
		("x:=7", "7"),
		("solve(f(x)=1,x)", "0≤x≤1"),
		("x", "7"),
	]);
}

#[test]
fn nint_of_a_derivative() {
	auto(&[
		("nInt(d(abs(x),x),x,−1,2)", "1."),
		("nInt(d(max(x,1),x),x,0,2)", "1."),
		("nInt(d(max(x,1),x)*x,x,0,2)", "1.5"),
		("nInt(d(sin(x),x),x,0,1)", "0.841471"),
		("x:=7", "7"),
		("nInt(d(abs(x),x),x,−1,2)", "1."),
		("x", "7"),
	]);
}

#[test]
fn arguments_of_another_kind() {
	auto(&[
		// Worked out without end before.
		("∫(varSamp(x),x,0,1)", "undef"),
		("∫(varSamp({x,1}),x,0,1)", "1/6"),
		("norm(2)", "Error 40"),
		("norm(x)", "Error 40"),
		("trace(x)", "Error 40"),
		("series(2.5)", "Error 930"),
		("solve(x^2)", "Error 930"),
		("limit(x^2,x)", "Error 930"),
		("newMat(5)", "Error 930"),
		("getLangInfo(1)", "Error 940"),
		// TI's Catalog has these spellings too.
		("chi2Cdf(0,5,2)", "0.917915"),
		("invChi2(.5,2)", "1.38629"),
		("chi22way [1,2;3,4]", "Done"),
		("stat.df", "1."),
		("CHI2GOF {1,2,3},{2,2,2},2", "Done"),
		("stat.df", "2."),
		("sin(1,2)", "Error 940"),
		("identity(2,3)", "Error 940"),
		("sum({1,2,3},1,2,3)", "Error 940"),
		("Σ(k,k,1,3,4)", "Error 940"),
		("2*when(true,1,2,3,4)", "Error 940"),
		("sum({1,2,3},1,2)", "3"),
		("poissCdf(1,10^30)", "1."),
		("norm({3,4})", "5"),
		("m:=[1,2;3,4]", "[[1,2][3,4]]"),
		("norm(m)", "√(30)"),
		("trace(m)", "5"),
	]);
}

#[test]
fn impdif_takes_two_names() {
	auto(&[
		("impDif(x,x,x)", "Error 40"),
		("impDif(x*y,x,x^2)", "Error 40"),
		("impDif({},{},{})", "Error 40"),
		("product(2,2,2)", "Error 90"),
		("product({1,2,3},2,3)", "6"),
		// Stored values go into the answer, as in d(x^2,x).
		("x:=3", "3"),
		("impDif(x^2+y^2=1,x,y)", "-3/y"),
		("impDif(x^2+y^2=1,x,y,2)", "-1/y-9/y^3"),
		("y:=4", "4"),
		("impDif(x^2+y^2=1,x,y)", "-3/4"),
	]);
}

#[test]
fn exponentials_of_a_logarithm_are_powers() {
	auto(&[
		("ℯ^(t*ln(t))", "t^t"),
		("ℯ^(a*b*ln(x))", "x^(a*b)"),
		("ℯ^(t*ln(t+1))", "(t+1)^t"),
		("ℯ^(ln(x)/2)", "√(x)"),
		("ℯ^(−t*ln(t))", "1/t^t"),
		("ℯ^(2*t*ln(t)/3)", "t^(2*t/3)"),
		("ℯ^(t*ln(2))", "2^t"),
		("ℯ^(t*ln(t))|t=2", "4"),
		("ℯ^(ln(x)*ln(y))", "ℯ^(ln(x)*ln(y))"),
		("d(2*∫(sin(t^t),t),t,2)", "2*t^t*cos(t^t)+2*t^t*cos(t^t)*ln(t)"),
	]);
}

#[test]
fn zeros_whatever_the_variable_holds() {
	auto(&[
		("x:=3", "3"),
		("zeros((x^2-4)/(x-2),x)", "{−2}"),
		("zeros(x^3-x,x)", "{−1,0,1}"),
		("x", "3"),
	]);
}

#[test]
fn decimal_integrals_with_letters() {
	let approximate = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	session(
		&approximate,
		&[
			("∫(a*x+b,x,0,2)", "2.*a+2.*b"),
			("∫(a*sin(x),x,0,π)", "2.*a"),
			("∫(1/(x+a),x,0,1)", "ln(abs(a+1.))-ln(abs(a))"),
			("∫(g(x),x,0,1)", "∫(g(x),x,0.,1.)"),
		],
	);
}

/// `n` in an answer here is an arbitrary integer.
#[test]
fn equations_with_abs_of_a_wave() {
	let rows = [
		("solve(abs(sin(x))=1,x)", "x=n1*π+π/2"),
		("solve(abs(sin(x))+abs(cos(x))=1,x)", "x=n2*π/2"),
		("solve(abs(cos(π*x))=1,x)", "x=n3"),
		("solve(abs(sin(x))=1/2,x)", "x=n4*π-π/6 or x=n4*π+π/6"),
		("solve(abs(sin(x))=2,x)", "false"),
		("solve(abs(sin(x))=1,x)|0≤x≤4", "x=π/2"),
		("zeros(abs(sin(x))-1,x)|0≤x≤4", "{π/2}"),
		("zeros(abs(sin(x))-1,x)", "{n6*π+π/2}"),
		("solve(√((sin(x))^2)=1,x)", "x=n7*π+π/2"),
		("solve(abs(sin(x))*(x-1)=0,x)", "x=n8*π or x=1"),
		// Known in part only: as typed, never false.
		("solve(abs(sin(x))=a,x)", "abs(sin(x))=a"),
		(
			"solve(sin(abs(x))=1,x)",
			"x=2*n9*π+π/2 and n9≥0 or x=−2*n9*π-π/2 and n9≥0",
		),
		// √(cos(x)) is not real at π.
		("solve(sin(x)+√(cos(x))=1,x)", "x=2*n10*π or x=(4*n11*π+π)/2"),
	];
	let named = |t: &str| {
		let mut out = String::new();
		let mut chars = t.chars().peekable();
		while let Some(c) = chars.next() {
			let count = c == 'n' && chars.peek().is_some_and(char::is_ascii_digit);
			out.push(if count { nspire_math::chars::ARB_INT } else { c });
		}
		out
	};
	let rows: Vec<_> = rows.iter().map(|(e, w)| (*e, named(w))).collect();
	auto(&rows.iter().map(|(e, w)| (*e, w.as_str())).collect::<Vec<_>>());
	// How many numbers an inequality takes depends on the version of Giac.
	auto(&[("inString(string(solve(abs(sin(x))=sin(x),x)),\"≤x≤\")>0", "true")]);
	let degree = DisplaySettings {
		angle: nspire_math::format::AngleMode::Degree,
		..DisplaySettings::default()
	};
	session(&degree, &[("solve(abs(sin(x))=1,x)|0≤x≤360", "x=90 or x=270")]);
}

#[test]
fn a_place_without_a_value_is_no_solution() {
	auto(&[
		("solve(x*(x-3)/(x-3)>0,x)", "0<x<3 or x>3"),
		("solve(x*(x-3)/(x-3)≥0,x)", "0≤x<3 or x>3"),
		("solve((x^2-4)/(x-2)>0,x)", "−2<x<2 or x>2"),
		("solve((x^2-4)/(x-2)>0,x)|x<10", "−2<x<2 or 2<x<10"),
		("solve((x^2-4)/(x-2)>0 and x<10,x)", "−2<x<2 or 2<x<10"),
		("solve((x^2-x)/x<0,x)", "0<x<1 or x<0"),
		("solve((x-1)/(x^2-1)>0,x)", "−1<x<1 or x>1"),
		("solve((x^2-1)/(x-1)>0,x)", "−1<x<1 or x>1"),
		("solve((x^2-1)/(x-1)≥0,x)", "−1≤x<1 or x>1"),
		("solve(1/(1/x+1)>0,x)", "x<−1 or x>0"),
		("solve(abs(x)*(x-3)/(x-3)>0,x)", "x≠0 and x≠3"),
		("solve(√(x)*(x-3)/(x-3)>0,x)", "0<x<3 or x>3"),
		("solve(x*(x-a)/(x-a)>0,x)", "x>0 and x≠a"),
		("solve(a*x*(x-1)/(x-1)>0,x)|a>0", "x>0 and a>0 and x≠1"),
		("solve(x/x>0,x)", "x≠0"),
		("solve((x^2-4)/(x-2)=4,x)", "false"),
	]);
}

#[test]
fn systems_with_quotients_have_the_cases_of_their_letters() {
	auto(&[
		("solve(x/y=a and x+y=0,{x,y})", "x=−@c1 and y=@c1 and a=−1 and @c1≠0"),
		("solve(x/y=a and x=0,{x,y})", "x=0 and y=@c2 and a=0 and @c2≠0"),
		("solve(x/y=a and x*y=0,{x,y})", "x=0 and y=@c3 and a=0 and @c3≠0"),
		("solve(x/y=a and x=2*y*a,{x,y})", "x=0 and y=@c4 and a=0 and @c4≠0"),
		("solve(y/x=a and x*y=0,{x,y})", "x=@c5 and y=0 and a=0 and @c5≠0"),
		(
			"solve((x-1)/y=a and y*(x-1)=0,{x,y})",
			"x=1 and y=@c6 and a=0 and @c6≠0",
		),
		(
			"zeros({x/y-a,x*y},{x,y})",
			"[[piecewise(0,a=0 and @c7≠0),piecewise(@c7,a=0 and @c7≠0)]]",
		),
		("solve(x/y=a and x=a*y+1,{x,y})", "false"),
		("solve(x/y=a and x+y=b,{x,y})", "x=a*b/(a+1) and y=b/(a+1)"),
	]);
}

#[test]
fn solutions_with_a_letter_between_two_bounds() {
	auto(&[
		("solve(x^2=a,x)|x≥0 and x≤1", "x=√(a) and a≥0"),
		("solve(x^2=a,x)|0≤x≤1", "x=√(a) and a≥0"),
		("zeros(3*x^2-a,x)|x≥0 and x≤1", "{piecewise(√(3*a)/3,a≥0)}"),
		("zeros(x^3-a*x,x)|x≥0 and x≤1", "{√(a),0}"),
		("solve(x^2=4,x)|x≥0 and x≤1", "false"),
		// The least value is between the ends for some a.
		("fMin(x^3-a*x,x,0,1)", "fMin(x^3-a*x,x,0,1)"),
		("fMax(a*x-x^3,x,0,2)", "fMax(a*x-x^3,x,0,2)"),
		("fMin(x^4+a*x^2,x,−2,2)", "fMin(x^4+a*x^2,x,−2,2)"),
		("fMin(x^3-a*x,x,0,1)|a=1.5", "x=0.707107"),
		("fMax(x^2,x,0,∞)", "x=∞"),
		("fMax(x^3,x)|x>1", "x=∞"),
	]);
}

#[test]
fn step_functions_list_no_false_solutions() {
	auto(&[
		("solve(floor(x)=x,x)", "floor(x)=x"),
		("solve(round(x,0)=x,x)", "round(x,0)=x"),
		("solve(mod(x,3)=1,x)", "mod(x,3)=1"),
		("zeros(x-floor(x),x)", "zeros(x-floor(x),x)"),
		("solve(round(x,1)=2,x)", "round(x,1)=2"),
		(
			"solve(floor(x)=x,x)|−3<x and x<3",
			"x=−2. or x=−1. or x=0. or x=1. or x=2.",
		),
		("solve(mod(x,3)=1,x)|0≤x≤10", "x=1. or x=4. or x=7. or x=10."),
		// 2 is where floor(x) leaves x/2 behind.
		("solve(floor(x)=x/2,x)|−5<x<5", "x=0."),
		("fMax(x-floor(x),x,0,3)", "fMax(x-floor(x),x,0,3)"),
		("fMin(mod(x,2),x,0,3)", "fMin(mod(x,2),x,0,3)"),
	]);
}

#[test]
fn decimals_keep_their_last_digits() {
	auto(&[
		("round(det([[1.,2][2,4.0000000001]])*10^10,3)", "1."),
		("det([[0.1,0.2][0.3,0.6]])", "0"),
		("(x*0.99999999999999|x=1)=1", "false"),
		("0.001*x", "0.001*x"),
		("exact(4.0000000001)", "40000000001/10000000000"),
		("exact(123456.789)", "123456789/1000"),
		("exact(0.33333333333333)", "1/3"),
		("exact(12.345*x)", "2469*x/200"),
		("solve(x<1.ᴇ400,x)", "x<1.ᴇ400"),
		("fMax(ℯ^(−x^2)+2*ℯ^(−(x-150)^2),x)", "x=150."),
	]);
}

#[test]
fn many_conditions_with_or_take_no_time() {
	let started = std::time::Instant::now();
	let all: Vec<String> = (0..14).map(|k| format!("(v{k}=1 or v{k}=−1)")).collect();
	auto(&[(&format!("x|{}", all.join(" and ")), "x")]);
	assert!(started.elapsed().as_secs() < 20);
}

/// Rows whose arbitrary integers are all written @n1.
fn families(s: &DisplaySettings, rows: &[(&str, &str)]) {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	cas.set_timeout(std::time::Duration::from_secs(300));
	let mut failures = Vec::new();
	for (input, want) in rows {
		let got = match cas.evaluate(&parse(input).expect(input), s) {
			Ok(o) => plain(&o.display),
			Err(e) => format!("Error {}", e.code()),
		};
		let mut parts = got.split("@n");
		let first = parts.next().unwrap_or_default().to_owned();
		let got = parts.fold(first, |all, p| {
			all + "@n1" + p.trim_start_matches(|c: char| c.is_ascii_digit())
		});
		let want = parse(want).map(|n| plain(&n)).expect(want);
		if got != want {
			failures.push(format!("{input}\n  got  {got}\n  want {want}"));
		}
	}
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn periodic_solutions_start_where_the_entry_has_a_value() {
	families(
		&DisplaySettings::default(),
		&[
			("solve(sin(x)*√(x-30)=0,x)", "x=30 or x=@n1*π and @n1≥10"),
			("solve(sin(x)*√(−x-30)=0,x)", "x=−30 or x=@n1*π and @n1≤−10"),
			("solve(sin(x)*ln(x-20)=0,x)", "x=21 or x=@n1*π and @n1≥7"),
			("solve(abs(cos(x))*√(x-30)=0,x)", "x=30 or x=(2*@n1*π+π)/2 and @n1≥10"),
			("solve(abs(cos(x))*ln(x)=0,x)", "x=1 or x=(2*@n1*π+π)/2 and @n1≥0"),
			("solve(sin(x)/x=0,x)", "x=@n1*π and @n1≠0"),
			("zeros(sin(x)/x,x)", "{piecewise(@n1*π,@n1≠0)}"),
			("solve(cos(x)/(2*x-π)=0,x)", "x=(2*@n1*π+π)/2 and @n1≠0"),
			("solve(sin(x)*ln(x)=0,x)", "x=1 or x=@n1*π and @n1≥1"),
			("solve(sin(x)*√(9-x^2)=0,x)", "x=−3 or x=0 or x=3"),
			("zeros(sin(x)*√(9-x^2),x)", "{−3,0,3}"),
			("solve(sin(x^2)=0,x)", "x=√(@n1*π) and @n1≥0 or x=−√(@n1*π) and @n1≥0"),
			("solve(sin(ln(x))=0,x)", "x=ℯ^(@n1*π)"),
			("solve(sin(x)*√(x-1000)=0,x)", "x=1000 or x=@n1*π and @n1≥319"),
			("solve(sin(x)/x≠0,x)", "x≠@n1*π"),
			("solve(sin(x)*√(x-30)≠0,x)", "x≠30 and x≠@n1*π"),
			("solve(sin(x)+√(cos(x))=1,x)", "x=2*@n1*π or x=(4*@n1*π+π)/2"),
			("solve(√(cos(x)-1)=0,x)", "x=2*@n1*π"),
			("solve(a*sin(x)/x=0,x)", "x=@n1*π and @n1≠0 or a=0"),
			("cSolve(sin(x)/x=0,x)", "x=@n1*π and @n1≠0"),
			("cSolve(sin(x)*√(x-30)=0,x)", "x=@n1*π or x=30"),
		],
	);
	let degree = DisplaySettings {
		angle: AngleMode::Degree,
		..DisplaySettings::default()
	};
	families(
		&degree,
		&[
			("solve(sin(x)/x=0,x)", "x=180*@n1 and @n1≠0"),
			("solve(sin(x)*√(400-x)=0,x)", "x=400 or x=180*@n1 and @n1≤2"),
			("solve(cos(x)=cos(a),x)", "x=a+360*@n1 or x=360*@n1-a"),
		],
	);
}

#[test]
fn periodic_solutions_beside_bounds() {
	families(
		&DisplaySettings::default(),
		&[
			("solve(sin(x)*(x-1)=0,x)|x>0", "x=@n1*π and @n1≥1 or x=1"),
			("solve(sin(x)*√(x-30)=0,x)|x>40", "x=@n1*π and @n1≥13"),
			("solve(sin(x)=0,x)|x>−5 and x≠0", "x=@n1*π and @n1≥−1 and @n1≠0"),
			("solve(sin(x)=0,x)|x≠0", "x=@n1*π and @n1≠0"),
			("solve(sin(x^2)=0,x)|x>0", "x=√(@n1*π) and @n1≥1"),
			("solve(sin(1/x)=0,x)|x>0.1", "x=1/π or x=1/(2*π) or x=1/(3*π)"),
			("solve(sin(x)=0,x)|x>a", "x=@n1*π and x>a"),
			(
				"solve(sin(x)=a,x)|x>0",
				"x=sin⁻¹(a)+2*@n1*π and x>0 or x=−sin⁻¹(a)+2*@n1*π+π and x>0",
			),
			(
				"solve(cos(x)=cos(a),x)|0≤x≤1",
				"x=a+2*@n1*π and x≥0 and x≤1 or x=2*@n1*π-a and x≥0 and x≤1",
			),
			("solve(tan(x)=a and x>0 and x<3,x)", "x=tan⁻¹(a)+@n1*π and x>0 and x<3"),
			(
				"zeros(sin(x+a),x)|0≤x≤3",
				"{piecewise(@n1*π-a,@n1*π-a≥0 and @n1*π-a≤3)}",
			),
			("solve(sin(x)=0,x)|0≤x≤a", "x=@n1*π and x≥0 and x≤a"),
			("solve(a*sin(x)=0,x)|0≤x≤4", "x=0 or x=π or a=0"),
			("solve(a*sin(x)=0,x)|x≥0", "x=@n1*π and @n1≥0 or a=0"),
			("solve(sin(x)=1/2,x)|0≤x≤3", "x=π/6 or x=5*π/6"),
			("fMax(sin(x),x)", "x=2*@n1*π+π/2"),
		],
	);
}

#[test]
fn places_without_a_value_of_tan_are_no_solutions() {
	auto(&[
		("solve(cos(x)/tan(x)=0,x)", "cos(x)/(tan(x))=0"),
		("solve(cos(x)/tan(x)=0,x)|x>0", "cos(x)/(tan(x))=0 and x>0"),
		("solve(cos(x)/tan(x)=0,x)|0≤x≤7", "cos(x)/(tan(x))=0 and (0≤x and x≤7)"),
		("zeros(cos(x)/tan(x),x)", "zeros(cos(x)/(tan(x)),x)"),
		("solve(sin(2*x)/tan(x)=0,x)", "sin(2*x)/(tan(x))=0"),
	]);
}

#[test]
fn an_equation_with_a_letter_is_not_false_without_proof() {
	auto(&[
		("solve(a*x^2=√(x+3),x)", "a*x^2=√(x+3)"),
		("solve(sin(x)=cos(a)*x,x)", "sin(x)=cos(a)*x"),
		("solve(a*x=sin(x),x)|0≤x≤3", "a*x=sin(x) and (0≤x and x≤3)"),
		("zeros(a/(x+3)+ln(x),x)", "zeros(a/(x+3)+ln(x),x)"),
		// Only a large a has a solution between the bounds.
		(
			"solve(x^2-a*x+ℯ^(x)=1/(x+3),x)|1≤x≤3",
			"x^2-a*x+ℯ^(x)=1/(x+3) and (1≤x and x≤3)",
		),
		("solve(a*abs(x-2)≠3,x)", "a*abs(x-2)≠3"),
		// One of two solutions is not the answer.
		("solve(3*x^2-a=abs(x-3),x)", "3*x^2-a=abs(x-3)"),
		("cSolve(ℯ^(x)=a*x,x)", "ℯ^(x)=a*x"),
		// −1 is a hole.
		("zeros((a*x)*((x+1)/((x+1)*(x-3))),x)", "{0}"),
		("solve(abs(x)=a,x)", "x=−a and a≥0 or x=a and a≥0"),
		("solve(x^2/(x+a)=x,x)", "x=0 or a=0"),
		("solve(x^2=a and x>0,x)", "x=√(a)"),
		("solve(√(x+a)=x,x)", "x=(√(4*a+1)+1)/2 or x=−(√(4*a+1)-1)/2"),
		("solve(a*(sin(x)-2)=0,x)|x≥0", "a=0"),
	]);
}

#[test]
fn no_solution_is_lost_or_made_up() {
	auto(&[
		// The engine calls these false.
		(
			"solve(1/x-abs(2*x-2)=(x+2)^2,x)",
			"x=0.157721 ∥ solve(1/x-abs(2*x-2)=(x+2)^2,x)",
		),
		("solve(√(x^2-4)≤4/(x+2),x)|x≥0 and x≤2", "x=2"),
		("zeros(d(x^3-a*x-1/(x+2),x),x)", "zeros(d(x^3-a*x-1/(x+2),x),x)"),
		("solve(abs(x-a)+√(x-3)<x-4,x)", "abs(x-a)+√(x-3)<x-4"),
		// One place is missing.
		(
			"solve(√(x^2-1)*(1/x-1/(x+3))≥0,x)",
			"x=−1 or x<−3 or x≥1 ∥ x<−3 or x≥1 or x=−1",
		),
		("solve((x-a)/(x-1)+abs(4*x-5)=0,x)", "(x-a)/(x-1)+abs(4*x-5)=0"),
		("solve(3*x^2-a-(x+3)=abs(x),x)", "3*x^2-a-(x+3)=abs(x)"),
		// One place too many.
		("solve(a*(x+2)^2>0,x)|a>0", "x>−2 and a>0 or x<−2 and a>0"),
		("solve(abs(x+3)*(x+3)/(x+3)=0,x)", "false"),
		// A bound or a case of the letter is missing.
		("solve(x<a,x)|x≤5", "x<a and x≤5"),
		(
			"solve(4*x^2-a>3,x)",
			"x>√(a+3)/2 and a≥−3 or x<−√(a+3)/2 and a≥−3 or a<−3",
		),
		("zeros(1/x-1/x,x)|x>1", "zeros(1/x-1/x,x)|x>1"),
	]);
}

#[test]
fn places_that_are_not_real_are_no_solutions() {
	auto(&[
		("solve((x^2-a*x)*√(x^2-4)=0,x)|x<2", "x=a or x=−2"),
		("solve((x^2-3*x)*√(x^2-4)=0,x)", "x=−2 or x=2 or x=3"),
		("zeros((x-1)*ln(x)*(x+1),x)", "{1}"),
		("zeros(√(x^2-2)*ln(x-2),x)", "{3}"),
		("solve(√(x-3)=√(1-x),x)", "false"),
		("cSolve((x^2-3*x)*√(x^2-4)=0,x)", "x=−2 or x=0 or x=2 or x=3"),
		// These are real.
		("solve(√(−(x-√(2))^2)=0,x)", "x=√(2)"),
		("solve(x*(x-8)^(1/3)=0,x)", "x=0 or x=8"),
		("solve(√(x)=√(−x),x)", "x=0"),
		// The letter decides.
		("solve(x*√(x-a)=0,x)", "x=0 or x=a"),
	]);
}

#[test]
fn step_functions_have_all_solutions_or_stay() {
	auto(&[
		(
			"solve(mod(x,2)*piecewise(x^2,x<2,x+1)=0,x)",
			"mod(x,2)*piecewise(x^2,x<2,x+1)=0",
		),
		("zeros(√(x-a)*ceiling(x),x)|x>−1", "zeros(√(x-a)*ceiling(x),x)|x>−1"),
		("solve(a*abs(x)*mod(x,4)=0,x)", "a*abs(x)*mod(x,4)=0"),
		(
			"solve(mod(x,4)*√(x^2-3)=0,x)|−3≤x≤4",
			"mod(x,4)*√(x^2-3)=0 and (−3≤x and x≤4)",
		),
		("solve(x-4+mod(x,4)=0,x)|−3≤x≤3", "x=2."),
		("solve(4*x+mod(x,2)>0,x)", "4*x+mod(x,2)>0"),
		("solve(floor(x/3)<iPart(x),x)", "floor(x/3)<iPart(x)"),
		("solve(floor(x)=2,x)", "2≤x<3"),
		("solve(when(x>−3,x+2,3*x)≠mod(x,2),x)", "when(x>−3,x+2,3*x)≠mod(x,2)"),
	]);
}

#[test]
fn both_places_without_a_value_beside_abs() {
	families(
		&DisplaySettings::default(),
		&[
			("solve(cos(x)/(abs(x)-π/2)=0,x)", "x=(2*@n1*π+π)/2 and @n1≠−1 and @n1≠0"),
			("solve(sin(x)/(abs(x)-π)=0,x)", "x=@n1*π and @n1≠−1 and @n1≠1"),
		],
	);
}

#[test]
fn powers_beyond_the_numbers_of_a_machine() {
	families(
		&DisplaySettings::default(),
		&[
			("solve(sin(x)/ℯ^(x)=0,x)", "x=@n1*π"),
			("solve(cos(x)/ℯ^(−x)=0,x)", "x=(2*@n1*π+π)/2"),
			("solve(cos(x)/ℯ^(x)=0,x)|x>0", "x=(2*@n1*π+π)/2 and @n1≥0"),
			("zeros(sin(x)/ℯ^(x),x)", "{@n1*π}"),
			("solve(sin(x)/(x*ℯ^(x))=0,x)", "x=@n1*π and @n1≠0"),
			("solve(ℯ^(x)*sin(x)=ℯ^(x)*cos(x),x)", "x=(4*@n1*π+π)/4"),
			("solve(sin(x)/ℯ^(ℯ^(x))=0,x)", "x=@n1*π"),
			("solve(sin(1/x)/ℯ^(1/x)=0,x)", "x=1/(@n1*π) and @n1≠0"),
			("solve(ℯ^(x)+sin(x)=ℯ^(x),x)", "x=@n1*π"),
		],
	);
	auto(&[
		("zeros(x*ℯ^(−x^2),x)", "{0}"),
		("solve(d(x*ℯ^(−x^2),x)=0,x)", "x=−√(2)/2 or x=√(2)/2"),
		("solve(ℯ^(−x^2)=0,x)", "false"),
		("solve(ℯ^(x)+1=ℯ^(x),x)", "false"),
		("solve(ℯ^(−x^2)>0,x)", "true"),
		("solve((x-1000)*ℯ^(−x)>0,x)", "x>1000"),
		("solve((x-100)*ℯ^(−x^2)>0,x)", "x>100"),
		("solve(ℯ^(x)>10^400,x)", "ℯ^(x)>10^400"),
		("solve(ln(x)<−1000,x)", "ln(x)<−1000"),
		("fMin(ℯ^(−x^2),x)", "x=−∞ or x=∞"),
		("fMin(x/ℯ^(x),x)", "x=−∞"),
		("fMax((x-1000)*ℯ^(−x),x)", "fMax((x-1000)*ℯ^(−x),x)"),
		("fMax(x*ℯ^(−x^2),x)", "x=√(2)/2"),
	]);
}

#[test]
fn systems_with_a_letter_keep_to_their_conditions() {
	auto(&[
		("solve(a*x*y=1 and x=y,{x,y})|x>0", "x=1/√(a) and y=1/√(a)"),
		("solve(x^2=a and y=1,{x,y})|x>0", "x=√(a) and y=1"),
		("solve(x^2+y^2=a and x=y,{x,y})|x<0", "x=−√(2*a)/2 and y=−√(2*a)/2"),
		("solve(x*y=a and x+y=0,{x,y})|a>0", "false"),
		("solve(x*y=a and x=y,{x,y})|a<0", "false"),
		(
			"zeros({x^2+y^2-a,y-m*x},{x,y})|x>0",
			"[[√(a*m^2+a)/(m^2+1),√(a*m^2+a)*m/(m^2+1)]]",
		),
	]);
}

#[test]
fn systems_of_waves_have_all_points_between_their_bounds() {
	auto(&[
		(
			"solve({y=sin(x),y=cos(x)},{x,y})|0≤x≤2*π",
			"x=π/4 and y=√(2)/2 or x=5*π/4 and y=−√(2)/2",
		),
		(
			"solve(y=sin(x) and y=cos(x) and x≥0 and x≤2*π,{x,y})",
			"x=π/4 and y=√(2)/2 or x=5*π/4 and y=−√(2)/2",
		),
		(
			"solve({y=sin(2*x),y=cos(x)},{x,y})|0≤x≤2*π",
			"x=π/6 and y=√(3)/2 or x=π/2 and y=0 or x=5*π/6 and y=−√(3)/2 or x=3*π/2 and y=0",
		),
		(
			"zeros({y-sin(x),y-cos(x)},{x,y})|0≤x≤2*π",
			"[[π/4,√(2)/2][5*π/4,−√(2)/2]]",
		),
		(
			"solve({x+y=π/2,sin(x)+sin(y)=1},{x,y})|0≤x≤2*π",
			"x=0 and y=π/2 or x=π/2 and y=0 or x=2*π and y=−3*π/2",
		),
		("solve(sin(x)+y=1 and x+y=1,{x,y})", "x=0. and y=1."),
		("solve(x+1-sin(x)=1,x)", "x=0."),
		(
			"solve({y=tan(x),y=cos(x)},{x,y})|0≤x≤2*π",
			"x=0.666239 and y=0.786151 or x=2.47535 and y=−0.786151",
		),
		("solve({y=sin(2*x)-cos(x),y=−1},{x,y})|0<x<3*π/2", "false"),
		("solve({y=sin(2*x)-cos(x),y=−1},{x,y})|0≤x<3*π/2", "x=0 and y=−1"),
		("solve({y=1+sin(x),y=sin(2*x)},{x,y})|0≤x≤3", "false"),
		// The curve has its x more than once.
		(
			"solve({y=sin(x)*(1-cos(x)),y=sin(x)},{x,y})|0≤x≤2*π",
			"x=0 and y=0 or x=π/2 and y=1 or x=π and y=0 or x=3*π/2 and y=−1 or x=2*π and y=0",
		),
		(
			"solve({y=(sin(x)+cos(x))*cos(x),y=cos(2*x)},{x,y})|0≤x≤2*π",
			"x=0 and y=1 or x=3*π/4 and y=0 or x=π and y=1 or x=7*π/4 and y=0 or x=2*π and y=1",
		),
	]);
	families(
		&DisplaySettings::default(),
		&[
			(
				"solve({y=sin(x),y=1/2},{x,y})|x>0",
				"x=2*@n1*π+π/6 and y=1/2 and @n1≥0 or x=2*@n1*π+5*π/6 and y=1/2 and @n1≥0",
			),
			(
				"solve({y=cos(2*x),y=sin(x)},{x,y})",
				"x=2*@n1*π-π/2 and y=−1 or x=2*@n1*π+π/6 and y=1/2 or x=2*@n1*π+5*π/6 and y=1/2",
			),
			(
				"solve({y=(1-2*cos(x))*sin(x),y=sin(x)},{x,y})",
				"x=2*@n1*π-π/2 and y=−1 or x=@n1*π and y=0 or x=2*@n1*π+π/2 and y=1",
			),
		],
	);
	let degree = DisplaySettings {
		angle: AngleMode::Degree,
		..Default::default()
	};
	families(
		&degree,
		&[
			(
				"solve({y=sin(x),y=1/2},{x,y})|0≤x≤360",
				"x=30 and y=1/2 or x=150 and y=1/2",
			),
			(
				"solve({y=sin(x),y=cos(x)},{x,y})|0≤x≤360",
				"x=45 and y=√(2)/2 or x=225 and y=−√(2)/2",
			),
		],
	);
}

#[test]
fn a_condition_leaves_out_a_solution_with_a_letter() {
	auto(&[
		("solve(abs(x)=a,x)|x>0", "x=a and a≥0"),
		("solve(abs(x)=a,x)|x>0 and a>0", "x=a and a≥0"),
		("solve(abs(x)=a,x)|x<0", "x=−a and a≥0"),
		("solve(abs(x-1)=a,x)|x>1 and a>0", "x=a+1 and a≥0"),
		("solve(√(x)=a,x)|x<0", "false"),
		("solve(x^2=a,x)|x>1000", "x=√(a) and a≥0"),
		("solve(x^2=ln(x)+a and x≠2,x)", "x^2=ln(x)+a and x≠2"),
		// a=0 is not all: x=1.2876 for each other a.
		("solve(a*(√(x)-x^3+1)=0,x)", "a*(√(x)-x^3+1)=0"),
	]);
}

#[test]
fn inequalities_with_an_end_of_the_domain_that_is_no_decimal() {
	auto(&[
		("solve(√(3*x+2)<5,x)", "−2/3≤x<23/3"),
		("solve(√(7*x-1)<4,x)", "1/7≤x<17/7"),
		("solve(ln(3*x-2)<1,x)", "2/3<x<(ℯ+2)/3"),
		("solve(√(3*x+2)>x-2,x)", "−2/3≤x<(√(41)+7)/2"),
		("solve(√(3*x+2)≥0,x)", "x≥−2/3"),
		("solve(√(3*x+2)>0,x)", "x>−2/3"),
		("solve(1/√(3*x-1)>1/2,x)", "1/3<x<5/3"),
		("solve(x*ln(x)≤0,x)", "0<x≤1"),
		// A bound at an end of the solutions.
		("solve(√(x)≤2,x)|x>0", "0<x≤4"),
		("solve(√(x)≤2,x)|x<4", "0≤x<4"),
		("solve(ln(x)≥0,x)|x>1", "x>1"),
		("solve(ℯ^(x)≥1,x)|x>0", "x>0"),
		("solve(√(x-1)≤1,x)|−4≤x<2", "1≤x<2"),
	]);
}

#[test]
fn systems_with_abs_take_the_branch_of_their_bounds() {
	auto(&[
		("solve({y=abs(x-5),y=x^2-5*x+4},{x,y})|x>6", "false"),
		("zeros({y-abs(x-5),y-x^2+5*x-4},{x,y})|x>6", "{}"),
		("solve({y=abs(x+1),y=x+5},{x,y})|−2≤x≤−1", "false"),
		("solve({y=abs(3*x-3),y=ℯ^(x)},{x,y})|1<x<6", "false"),
		("solve({y=abs(x-5),y=x/2+4},{x,y})|x>6", "x=18 and y=13"),
		("solve({y=abs(3*x-3),x+y=5},{x,y})|x<0", "x=−1 and y=6"),
		(
			"solve({abs(x-5)+y=a,y=x},{x,y})|x>6",
			"solve({abs(x-5)+y=a,y=x},{x,y})|x>6",
		),
	]);
}

/// Of these the engine leaves out points, has a point where ln(0) has no value, or ends with an error.
#[test]
fn two_curves_meet_in_all_their_points() {
	auto(&[
		(
			"solve({y=√(x),y=x^2-x},{x,y})",
			"x=0. and y=0. or x=1.75488 and y=1.32472",
		),
		("solve({y=√(x),y=x^2-x},{x,y})|x>0", "x=1.75488 and y=1.32472"),
		("solve({y=√(x),y=x^2-2},{x,y})|x>0", "x=1.83118 and y=1.35321"),
		("zeros({y-√(x),y-x^2+2},{x,y})|x>0", "[[1.83118,1.35321]]"),
		("solve({y=√(x),y=x^2-2},{x,y})|x>2", "false"),
		(
			"solve({y=2*x^2-3*x,y=√(x+2)},{x,y})",
			"x=−0.34781 and y=1.28538 or x=2. and y=2.",
		),
		(
			"solve({y=3*x^3-3*x^2+3*x-1,y=ln(x+3)},{x,y})",
			"x=0.878784 and y=1.35552",
		),
		(
			"solve({y=abs(x-2),y=4*x^3-4*x^2+x+4},{x,y})|−2≤x≤3",
			"x=−0.44062 and y=2.44062",
		),
		("solve({s=√(t),s=t^2-2},{s,t})", "s=1.35321 and t=1.83118"),
		(
			"solve({y=x^2,y=√(2-x)},{x,y})",
			"x=−1.35321 and y=1.83118 or x=1. and y=1.",
		),
		(
			"solve({y=x^2+5*x,y=√(x)},{x,y})",
			"x=0. and y=0. or x=0.039377 and y=0.198437",
		),
		(
			"solve({y=abs(2*x+1),y=1/x^2},{x,y})",
			"x=−1. and y=1. or x=0.657298 and y=2.3146",
		),
		("solve({y=2/x,y=√(3*x+3)},{x,y})", "x=0.849148 and y=2.3553"),
		("solve({y=√(x),x^2+y^2=2},{x,y})|−4≤x≤0", "false"),
		("solve(y=√(x) and x^2+y^2=2 and −4≤x≤0,{x,y})", "false"),
		// The engine has an error here, and no solution for the next one, which has a point: neither proves false.
		("solve({y=√(x),y=ℯ^(x)},{x,y})", "solve({y=√(x),y=ℯ^(x)},{x,y})"),
		("solve(y=√(x) and y=cos(x) and x>0,{x,y})", "x=0.641714 and y=0.801071"),
		// x=0 as 3ᴇ−17
		("solve({y=2^x,y=ℯ^(−x)},{x,y})|0<x<2", "false"),
		// A whole range is no point.
		("solve({y=abs(x),y=x},{x,y})|x<3", "solve({y=abs(x),y=x},{x,y})|x<3"),
		("solve({y=√(x),y=x^2-1},{x,y})|x>3", "false"),
		("solve({x+y=1,x-y=1},{x,y})|x>3", "false"),
		("solve(√(x)=x^2-x,x)", "x=0. or x=1.75488"),
		("solve(√(x)=x^2-x,x)|x>0", "x=1.75488"),
	]);
}

/// The equation holds from 5 to 10, up to rounding.
#[test]
fn a_whole_range_is_not_one_solution() {
	auto(&[
		(
			"solve(√(x+3-4*√(x-1))+√(x+8-6*√(x-1))=1,x)",
			"solve(√(x+3-4*√(x-1))+√(x+8-6*√(x-1))=1,x)",
		),
		(
			"solve(√(x+3-4*√(x-1))+√(x+8-6*√(x-1))=1,x)|x<7",
			"√(x+3-4*√(x-1))+√(x+8-6*√(x-1))=1 and x<7",
		),
		(
			"zeros(√(x+3-4*√(x-1))+√(x+8-6*√(x-1))-1,x)",
			"zeros(√(x+3-4*√(x-1))+√(x+8-6*√(x-1))-1,x)",
		),
		("solve(1.6ᴇ−19*(√(x)-cos(x))=0,x)", "x=0.641714"),
	]);
}

#[test]
fn rows_of_a_system_are_real() {
	auto(&[
		("solve({y=√(x),x^2+y^2=1},{x,y})", "x=(√(5)-1)/2 and y=√((√(5)-1)/2)"),
		("solve({y=ln(x),x^2-2=0},{x,y})", "x=√(2) and y=ln(2)/2"),
		("solve({y=√(x-2),x^2-2=0},{x,y})", "false"),
		("zeros({y-√(x),x^2+y^2-1},{x,y})", "[[(√(5)-1)/2,√((√(5)-1)/2)]]"),
	]);
}

#[test]
fn integrals_of_steps_and_with_letters() {
	auto(&[
		("∫(iPart(x),x,−2,5)", "9"),
		("∫(a*x*iPart(x),x,−2,2)", "3*a"),
		("∫(remain(x,3),x,−2,5)", "9/2"),
		("∫(intDiv(x,2),x,−2,5)", "4"),
		// How many jumps there are is open.
		("∫(floor(x),x,0,a)", "∫(floor(x),x,0,a)"),
		("∫(floor(a*x),x,0,3)", "∫(floor(a*x),x,0,3)"),
		("∫(a*floor(x),x,0,3)", "3*a"),
		// a>5 lies outside of the bounds.
		("∫(x/(x-a),x,−2,4)|a>5", "a*ln(a-4)-a*ln(a+2)+6"),
		("∫(1/x,x,−a,a)", "undef"),
		// The antiderivative jumps at √(a).
		("∫(abs(x^2-a),x,0,3)", "∫(abs(x^2-a),x,0,3)"),
		("∫(sign(x-a),x,0,3)", "a*sign(a-3)-3*sign(a-3)-a*sign(a)"),
		// Not real between −1 and 1.
		("∫(2*x*√(x^2-1),x,−3,4)", "Error 800"),
	]);
}

#[test]
fn an_extremum_that_a_letter_decides() {
	auto(&[
		("fMin(x^3-a*x-1/(x+2),x,−1,3)", "fMin(x^3-a*x-1/(x+2),x,−1,3)"),
		(
			"fMin(x^2-a+piecewise(x,x<−1,2-x,x≥−1),x,−2,3)",
			"fMin(x^2-a+piecewise(x,x<−1,2-x,x≥−1),x,−2,3)",
		),
		("fMin(abs(x-a),x)", "x=a"),
	]);
}

#[test]
fn systems_with_very_small_numbers() {
	auto(&[
		("solve({1.6ᴇ−19*x+1.6ᴇ−19*y=3.2ᴇ−19,x-y=0},{x,y})", "x=1. and y=1."),
		("solve({x*1.6ᴇ−19=3.2ᴇ−19,y=2*x},{x,y})", "x=2. and y=4."),
		("solve({16/10^20*x=32/10^20,y=2*x},{x,y})", "x=2 and y=4"),
		("solve({8.85ᴇ−12*x=1.77ᴇ−11,y=2*x},{x,y})", "x=2. and y=4."),
		(
			"solve({1.6ᴇ−19*x*y=3.2ᴇ−19,x+y=3},{x,y})",
			"x=1. and y=2. or x=2. and y=1.",
		),
		("zeros({1.6ᴇ−19*x-3.2ᴇ−19,y-2*x},{x,y})", "[[2.,4.]]"),
		("solve({1.6ᴇ−19*x+1.6ᴇ−19*y=3.2ᴇ−19,x+y=2},{x,y})", "x=2.-@c1 and y=@c1"),
		(
			"solve({1.6ᴇ−19*x+1.6ᴇ−19*y+z=3.2ᴇ−19,x-y=0,z=0},{x,y,z})",
			"solve({1.6ᴇ−19*x+1.6ᴇ−19*y+z=3.2ᴇ−19,x-y=0,z=0},{x,y,z})",
		),
	]);
}

#[test]
fn inequalities_with_ends_that_are_close_together() {
	auto(&[
		("solve(x*(x-10^(−9))<0,x)", "0<x<1/1000000000"),
		("solve(x^2<10^(−26),x)", "−1/10000000000000<x<1/10000000000000"),
		("solve((x-10^9)*(x-10^9-1)<0,x)", "1000000000<x<1000000001"),
		("solve(x*(x-1.6ᴇ−19)<0,x)", "0.<x<1.6ᴇ−19"),
		("solve(x/(x-10^(−10))<0,x)", "0<x<1/10000000000"),
	]);
}

#[test]
fn inequalities_with_a_power_of_the_base() {
	auto(&[
		("solve(2^x≥8,x)", "x≥3"),
		("solve(3^x<27,x)", "x<3"),
		("solve(10^x>1000,x)", "x>3"),
		("solve(4^x>8,x)", "x>3/2"),
		("solve(3^x<27 and x>0,x)", "0<x<3"),
		("solve(2^x>7,x)", "x>log(7,2)"),
	]);
}

#[test]
fn numbers_beyond_the_range_of_doubles_are_equal_only_to_themselves() {
	auto(&[
		("ℯ^(1000)=ℯ^(1001)", "false"),
		("ℯ^(1000)≠ℯ^(1001)", "true"),
		("ℯ^(1000)*ℯ=ℯ^(1001)", "true"),
		("ℯ^(−1000)=0", "false"),
		("sin(ℯ^(−1000))=0", "false"),
		("√(2)*ℯ^(−1000)=√(8)/2*ℯ^(−1000)", "true"),
		("ℯ^(−800)*(√(5+2*√(6))-√(2)-√(3))=0", "true"),
		("ℯ^(10^10)=ℯ^(10^10+1)", "false"),
	]);
}

#[test]
fn numbers_beyond_the_range_of_doubles_have_an_order() {
	auto(&[
		("ℯ^(1000)<ℯ^(1001)", "true"),
		("ℯ^(1000)≥ℯ^(1001)", "false"),
		("ℯ^(1000)>10^400", "true"),
		("ℯ^(−1000)>0", "true"),
		("−ℯ^(−1000)≥0", "false"),
		("√(2)*ℯ^(−1000)<√(8)/2*ℯ^(−1000)", "false"),
		("√(2)*ℯ^(−1000)≤√(8)/2*ℯ^(−1000)", "true"),
		("∞>ℯ^(1000)", "true"),
		("not(ℯ^(−1000)>0)", "false"),
		("when(ℯ^(−800)>0,1,2)", "1"),
		("piecewise(1,ℯ^(−800)>0,2)", "1"),
		("ifFn({ℯ^(−1000),−1}>0,1,2)", "{1,2}"),
		("a:=1000", "1000"),
		("ℯ^(a)<ℯ^(a+1)", "true"),
		("when(ℯ^(−a)>0,1,2)", "1"),
	]);
}

#[test]
fn equal_sizes_are_solved_between_bounds() {
	auto(&[
		("solve(abs(x^2-4)=abs(x-1),x)|0<x<4", "x=(√(21)-1)/2 or x=(√(13)+1)/2"),
		("zeros(abs(x^2-4)-abs(x-1),x)|2<x<4", "{(√(13)+1)/2}"),
		("solve(abs(x-a)=abs(x+a),x)", "x=0 or a=0"),
	]);
}

#[test]
fn waves_keep_their_solutions_without_a_form() {
	auto(&[
		("solve(sin(2*x)=1-cos(x),x)|0≤x≤π", "x=0 or x=1.21556"),
		("solve(sin(2*x)=1-cos(x) and 0<x≤2*π,x)", "x=1.21556 or x=2*π"),
		("zeros(1+cos(x)-tan(x),x)|0<x<2*π", "{0.99597,π}"),
		("solve(tan(x)=1-cos(x),x)|−1≤x≤4", "x=0"),
		("solve(1-cos(x)=0,x)|0<x<2*π", "false"),
		(
			"solve(1-cos(2*x)=cos(2*x) and 7*π/6≤x≤13*π/6,x)",
			"x=7*π/6 or x=11*π/6 or x=13*π/6",
		),
		("solve(1-cos(2*x)=cos(2*x) and 7*π/6<x<13*π/6,x)", "x=11*π/6"),
		(
			"solve(2*cos(x)*sin(x)=sin(2*x),x)|0≤x≤5",
			"0≤x≤5 ∥ 2*cos(x)*sin(x)=sin(2*x) and (0≤x and x≤5)",
		),
	]);
	let degree = DisplaySettings {
		angle: AngleMode::Degree,
		..DisplaySettings::default()
	};
	session(
		&degree,
		&[
			("solve(sin(2*x)=1-cos(x),x)|0≤x≤180", "x=0 or x=69.6466"),
			(
				"solve({y=1-cos(x),y=sin(2*x)},{x,y})|0≤x≤180",
				"x=0 and y=0 or x=69.6466 and y=0.65219",
			),
		],
	);
	let exact = DisplaySettings {
		calculation: CalculationMode::Exact,
		..DisplaySettings::default()
	};
	session(
		&exact,
		&[
			(
				"solve(sin(2*x)=1-cos(x),x)|0≤x≤π",
				"sin(2*x)=1-cos(x) and (0≤x and x≤π)",
			),
			("solve(1-cos(2*x)=cos(2*x) and 7*π/6≤x≤2*π,x)", "x=7*π/6 or x=11*π/6"),
		],
	);
}

#[test]
fn stored_functions_with_small_decimals_are_solved() {
	auto(&[
		("g(r):=2.3ᴇ−28/r^2", "Done"),
		("solve(g(r)=1ᴇ−8,r)", "r=−1.51658ᴇ−10 or r=1.51658ᴇ−10"),
		("zeros(g(x)-1ᴇ−8,x)", "{−1.51658ᴇ−10,1.51658ᴇ−10}"),
		("k:=8.99ᴇ9", "8.99ᴇ9"),
		("c(r):=k*1.6ᴇ−19*1.6ᴇ−19/r^2", "Done"),
		("solve(c(r)=1ᴇ−8,r)|r>0", "r=1.51705ᴇ−10"),
		("f(x):=0.5*x^2-3*x+1.2", "Done"),
		(
			"solve({y=f(x),y=2},{x,y})",
			"x=−0.255764 and y=2. or x=6.25576 and y=2.",
		),
	]);
}

#[test]
fn equations_joined_inside_a_list_are_a_system() {
	auto(&[
		("solve({x+y=3 and x*y=2},{x,y})", "x=1 and y=2 or x=2 and y=1"),
		("solve({x+y=3 and x*y=2,x>1},{x,y})", "x=2 and y=1"),
		("solve({x+y=3 and y=0.5*x},{x,y})", "x=2. and y=1."),
		(
			"solve({x+y=3 or x-y=1,x*y=2},{x,y})",
			"x=−1 and y=−2 or x=1 and y=2 or x=2 and y=1",
		),
	]);
}

#[test]
fn powers_of_related_bases() {
	auto(&[
		("solve(3^(2*x)=9^(x+1),x)", "false"),
		("solve(4^x=2^(2*x+1),x)", "false"),
		("solve(4^x=2^(2*x)+1,x)", "false"),
		("solve(2^(2*x)=4^x,x)", "true"),
		("solve(8^x=2^(3*x),x)", "true"),
		("solve(4^x=2^(3*x+1),x)", "x=−1"),
		("solve(9^x=3^(2*x+a),x)", "9^x=3^(2*x+a)"),
		("solve(2^x=a*2^x,x)", "a=1"),
	]);
}

#[test]
fn poles_without_end_leave_no_limit() {
	auto(&[
		("limit(tan(3*x)/(5*x),x,∞)", "undef"),
		("limit(cot(x)/x^2,x,−∞)", "undef"),
		("limit(tan(x)/x+1,x,∞)", "undef"),
		("limit(tan(x)*cos(x)/x,x,∞)", "0"),
		("limit(tan(1/x),x,∞)", "0"),
	]);
}

#[test]
fn waves_of_every_speed_keep_their_solutions() {
	let four = "x=0. or x=3.14159ᴇ−10 or x=6.28319ᴇ−10 or x=9.42478ᴇ−10";
	auto(&[
		(
			"solve(sin(2*π*50*t)=t,t)|0≤t≤0.05",
			"t=0. or t=0.009968 or t=0.020064 or t=0.029905 or t=0.040128 or t=0.049841",
		),
		("solve(sin(10^10*x)=x,x)|0≤x<10^(−9)", four),
		("solve(sin(1ᴇ10*x)=x,x)|0≤x<1ᴇ−9", four),
		(
			"solve(sin(1000*x)=x/2,x)|0≤x≤1/50",
			"x=0. or x=0.00314 or x=0.006286 or x=0.00942 or x=0.012573 or x=0.0157 or x=0.018859",
		),
		(
			"solve(sin(x)=x/2000,x)|990≤x≤1000",
			"x=993.263 or x=995.364 or x=999.55",
		),
		("solve(sin(10^6*x^2)=x,x)|1/400≤x≤1/300", "x=0.002507 or x=0.003069"),
		("solve(sin(x/1000)=x/2000,x)", "x=−1895.49 or x=0. or x=1895.49"),
		("solve(cos(x/100)=1-sin(x/200),x)|500≤x≤700", "x=523.599 or x=628.319"),
		("solve(sin(x)=x^2-10^6,x)", "x=−1000. or x=1000."),
		(
			"solve(sin(10^6*x)=1/2,x)",
			"x=(12*@n1*π+π)/6000000 or x=(12*@n1*π+5*π)/6000000",
		),
		(
			"solve({y=sin(1ᴇ10*x),y=x},{x,y})|0<x<7ᴇ−10",
			"x=3.14159ᴇ−10 and y=3.14159ᴇ−10 or x=6.28319ᴇ−10 and y=6.28319ᴇ−10",
		),
		("solve(1-cos(x)=(sin(x/2))*(1-cos(x)),x)|−10<x<−7", "x=−9.42478"),
	]);
	let degree = DisplaySettings {
		angle: AngleMode::Degree,
		..DisplaySettings::default()
	};
	session(
		&degree,
		&[
			(
				"solve(sin(200*x)=1-cos(100*x),x)|1≤x≤8",
				"x=3.6 or x=4.29647 or x=7.2 or x=7.89647",
			),
			("solve(sin(x)=0.5,x)|0≤x≤400", "x=30. or x=150. or x=390."),
			("solve(1-2*cos(x)=cos(x/2),x)|300≤x≤400", "x=360."),
			("solve(sin(x/100)=x/20000,x)", "x=−13683.1 or x=0. or x=13683.1"),
		],
	);
}

/// The engine has the solutions at 0 and 360 alone, in degrees and gradians without a word on the others.
#[test]
fn systems_in_degrees_keep_to_the_entry_when_a_solution_has_no_form() {
	for angle in [AngleMode::Degree, AngleMode::Gradian] {
		let exact = DisplaySettings {
			calculation: CalculationMode::Exact,
			angle,
			..DisplaySettings::default()
		};
		let open = [
			"solve({y=1-cos(x),y=tan(x)},{x,y})",
			"solve({y=1-cos(x),y=tan(x)},{x,y})|0<x<400",
			"zeros({y-(1-cos(x)),y-tan(x)},{x,y})|0<x<360",
			"solve({y=sin(2*x),y=1-cos(x)},{x,y})|0≤x≤180",
			"solve({y=cos(2*x),y=tan(x)},{x,y})",
		];
		session(&exact, &open.map(|e| (e, e)));
	}
	let exact = DisplaySettings {
		calculation: CalculationMode::Exact,
		angle: AngleMode::Degree,
		..DisplaySettings::default()
	};
	session(
		&exact,
		&[
			("solve(sin(x)=1/2,x)|0≤x≤360", "x=30 or x=150"),
			(
				"solve({y=1-cos(x),y=cos(x)},{x,y})|0≤x≤360",
				"x=60 and y=1/2 or x=300 and y=1/2",
			),
		],
	);
}

#[test]
fn a_solution_at_an_open_end_is_none() {
	auto(&[
		("solve(sin(2*x-π/6)=−√(3)/2,x)|π/2<x<3*π/4", "false"),
		("solve(sin(2*x-π/6)=−√(3)/2,x)|π/2<x≤3*π/4", "x=3*π/4"),
	]);
	let degree = DisplaySettings {
		angle: AngleMode::Degree,
		..DisplaySettings::default()
	};
	session(&degree, &[("solve(sin(2*x-30)=−√(3)/2,x)|90<x<135", "false")]);
}

#[test]
fn powers_beyond_the_range_of_doubles_have_an_exponent() {
	auto(&[
		("solve(2^x=10^309,x)", "x=(309*ln(2)+309*ln(5))/ln(2)"),
		("solve(1.5^x=10^400,x)", "x=2271.55"),
		("solve(10^400=10^x,x)", "x=400"),
		("solve((1/2)^x=2^2000,x)", "x=−2000"),
		("solve(ℯ^(2*x)=10^400,x)", "x=200*ln(10)"),
		("solve(2^x=10^400,x)|x<0", "false"),
		("solve(2^x=−10^400,x)", "false"),
		("solve(3*2^x=10^400,x)", "3*2^x=10^400"),
	]);
}

#[test]
fn systems_keep_every_solution() {
	auto(&[
		(
			"solve({y=abs(2*x-1),y=1/x^2},{x,y})",
			"x=−0.657298 and y=2.3146 or x=1. and y=1.",
		),
		("solve({y=abs(x),y=1/x^2},{x,y})", "x=−1 and y=1 or x=1 and y=1"),
		// No solution, and one that ℯ^(−x^2) only comes near.
		("solve({y=ℯ^(−x^2)*(x-1),y=0},{x,y})", "x=1 and y=0"),
		("solve({y=1/2,y=0},{x,y})", "false"),
		("zeros({y-1/2,y},{x,y})", "{}"),
		// The engine has x=1 alone.
		(
			"solve({y=√(2*x-1),y=x^2},{x,y})|x≤4",
			"x=0.543689 and y=0.295598 or x=1. and y=1.",
		),
		(
			"solve({y=√(−2*x-1),y=x^2},{x,y})|−3≤x≤3",
			"x=−1. and y=1. or x=−0.543689 and y=0.295598",
		),
		("solve({y=3/x,y=√(x+2)},{x,y})", "x=1.58454 and y=1.89329"),
	]);
	let degree = DisplaySettings {
		angle: AngleMode::Degree,
		..DisplaySettings::default()
	};
	session(
		&degree,
		&[("solve({y=x^3,x^2+y=−3},{x,y})", "x=−1.86371 and y=−6.4734")],
	);
}

#[test]
fn sums_of_many_roots() {
	auto(&[
		(
			"sum(seq(√(k),k,1,14))",
			"√(13)+√(11)+(√(2)+1)*√(7)+(√(2)+1)*√(5)+(√(2)+3)*√(3)+3*√(2)+6",
		),
		(
			"sum(√({2,3,5,7,11,13,17,19,23,29}))",
			"√(29)+√(23)+√(19)+√(17)+√(13)+√(11)+√(7)+√(5)+√(3)+√(2)",
		),
		(
			"mean(√({2,3,5,7,11,13,17}))",
			"(√(17)+√(13)+√(11)+√(7)+√(5)+√(3)+√(2))/7",
		),
		("norm(√({2,3,5,7,11,13,17,19,23,29}))", "√(129)"),
		("product(√({2,3,5,7,11,13,17,19,23,29}))", "√(6469693230)"),
		(
			"x*(√(2)+√(3)+√(5)+√(7)+√(11)+√(13))",
			"(√(13)+√(11)+√(7)+√(5)+√(3)+√(2))*x",
		),
		(
			"sin(√(2)+√(3)+√(5)+√(7)+√(11)+√(13))",
			"sin(√(13)+√(11)+√(7)+√(5)+√(3)+√(2))",
		),
		// Eight roots of products of five primes took more than a minute with Giac 2.0.
		(
			"√(2)+√(6)+√(30)+√(42)+√(14)+√(10)+√(110)+√(33)",
			"(√(10)+√(3))*√(11)+(√(3)+1)*√(7)*√(2)+(√(3)+1)*√(5)*√(2)+√(6)+√(2)",
		),
		(
			"x*Σ(√(k*(k+2)),k,1,9)",
			"(3*√(11)+(√(5)+3)*√(7)+(√(3)+4)*√(5)+(2*√(2)+5)*√(3)+2*√(2))*x",
		),
		("√(6)*√(35)-√(210)+√(33)-√(3)*√(11)", "0"),
		(
			"solve(x-√(2)-√(3)-√(5)-√(7)-√(11)-√(13)=0,x)",
			"x=√(13)+√(11)+√(7)+√(5)+√(3)+√(2)",
		),
		("Σ(1/(√(k)+√(k+1)),k,1,80)", "8"),
		("Σ(√(k),k,1,100)-Σ(√(k),k,1,98)", "3*√(11)+10"),
		("approx(Σ(1/√(k),k,1,100))", "18.5896"),
	]);
}

#[test]
fn equal_sines_of_a_letter() {
	families(
		&DisplaySettings::default(),
		&[
			("solve(cos(x)=cos(a),x)", "x=a+2*@n1*π or x=2*@n1*π-a"),
			("solve(sin(x)-sin(a)=0,x)", "x=a+2*@n1*π or x=−a+2*@n1*π+π"),
			("solve(tan(x)=tan(a),x)", "x=a+@n1*π"),
			("solve(cos(2*x)=cos(a),x)", "x=(a+2*@n1*π)/2 or x=−(a-2*@n1*π)/2"),
			("solve(sin(x)=cos(a),x)", "x=−a+2*@n1*π+π/2 or x=a+2*@n1*π+π/2"),
			("zeros(cos(x)-cos(a),x)", "{a+2*@n1*π,2*@n1*π-a}"),
			("solve(cos(x)=cos(a)+5,x)", "false"),
		],
	);
}

#[test]
fn identities_with_steps_hold_everywhere() {
	auto(&[
		("solve(floor(x)=floor(x),x)", "true"),
		("solve(floor(x)-floor(x)=0,x)", "true"),
		("solve(max(x,1)=max(x,1),x)", "true"),
		("solve(0*floor(x)=0,x)", "true"),
		("solve(floor(x)=floor(x)+1,x)", "false"),
		("zeros(0*floor(x),x)", "{@c1}"),
	]);
}

#[test]
fn systems_leave_out_what_is_not_real() {
	auto(&[
		("solve(y=√(x) and x^2=1,{x,y})", "x=1 and y=1"),
		("solve(y=ln(x) and x^2=4,{x,y})", "x=2 and y=ln(2)"),
		("zeros({y-√(x),x^2-1},{x,y})", "[[1,1]]"),
		("solve(y=x^2 and y/x=0,{x,y})", "false"),
	]);
}

#[test]
fn roots_of_the_zero_polynomial_are_an_error() {
	auto(&[
		("polyRoots(0,x)", "Error 1290"),
		("cPolyRoots(0,x)", "Error 1290"),
		("polyRoots({0,0})", "Error 1290"),
		("polyRoots(0.*x,x)", "Error 1290"),
		("polyRoots(3,x)", "{}"),
		("factor(0.*x,x)", "0."),
	]);
}

#[test]
fn a_call_of_an_undefined_function_without_arguments_stays() {
	auto(&[
		("zq0()", "zq0()"),
		("zq0()+1", "zq0()+1"),
		("{zq0(),1}", "{zq0(),1}"),
		("sin(zq0())", "sin(zq0())"),
		("zq2(x):=zq0()+x", "Done"),
		("zq2(1)", "zq0()+1"),
		("zq0():=3", "Done"),
		("zq2(1)", "4"),
	]);
}

#[test]
fn factors_stay_factors_in_the_polar_format() {
	let polar = DisplaySettings {
		complex: ComplexFormat::Polar,
		..DisplaySettings::default()
	};
	session(
		&polar,
		&[
			("factor(x^2-4*x+6,x)", "(x-2+√(2)*𝒊)*(x-2-√(2)*𝒊)"),
			("factor(x^2+a,x)|a=1", "(x-𝒊)*(x+𝒊)"),
			("cFactor(x^2+1)", "(x-𝒊)*(x+𝒊)"),
			("cFactor(x^2+1)|x=2", "5"),
		],
	);
}

#[test]
fn an_equation_that_stays_as_typed_keeps_its_bounds() {
	let exact = DisplaySettings {
		calculation: CalculationMode::Exact,
		..DisplaySettings::default()
	};
	session(
		&exact,
		&[
			("solve(ℯ^x=3*x,x)|x>1/2", "ℯ^x-3*x=0 and x>1/2"),
			("solve((ℯ^x-3*x)*(x-1)=0,x)|x>0", "ℯ^x-3*x=0 and x>0 or x=1"),
			("solve(x^x=2 and x≠3,x)", "x^x-2=0 and x≠3"),
		],
	);
}

#[test]
fn an_exact_answer_needs_no_exact_form_on_the_way_to_it() {
	let exact = DisplaySettings {
		calculation: CalculationMode::Exact,
		..DisplaySettings::default()
	};
	session(
		&exact,
		&[
			("solve(x^4+1=0,x)", "false"),
			("solve(x^4+x+1=0,x)|x>0", "false"),
			("zeros(x^4-8*x^2+17,x)", "{}"),
			("solve(x^3+6*x^2+12*x+8=0,x)|0≤x≤5", "false"),
			("solve((x-3)/(−2*x-1)>(x-6)/(x^2-7*x+10),x)|1<x<3", "1<x<2"),
			("solve(y=−x-1 and y=ℯ^(x) and −4≤x<−2,{x,y})", "false"),
			("solve(x^5-x+1=0,x)", "x^5-x+1=0"),
			("solve(0.5*x=1,x)", "x=2"),
		],
	);
}

/// Auto mode leaves a factor of each of these as typed, Exact mode does not.
#[test]
fn an_exact_answer_is_not_the_half_solved_one_of_auto_mode() {
	auto(&[("exact(solve(a*(e^x+x)*(sign(x)-1)=0,x))", "e^x+x=0 or x>0 or a=0")]);
	let exact = DisplaySettings {
		calculation: CalculationMode::Exact,
		..DisplaySettings::default()
	};
	session(&exact, &[("solve(a*(e^x+x)*(sign(x)-1)=0,x)", "e^x+x=0 or x>0 or a=0")]);
}

/// The width of a peak is a thousandth of the range: few samples meet it.
#[test]
fn integrals_in_a_list_or_a_sum_have_their_narrow_peaks() {
	let approximate = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	for settings in [approximate, DisplaySettings::default()] {
		session(
			&settings,
			&[
				(
					"seq(∫(9.*ℯ^(−152*(x+k)^2),x,−530,530),k,4,8)",
					"{1.29388,1.29388,1.29388,1.29388,1.29388}",
				),
				("Σ(∫(9.*ℯ^(−152*(x+k)^2),x,−530,530),k,4,8)", "6.46942"),
				("sum(seq(∫(9.*ℯ^(−152*(x+k)^2),x,−530,530),k,4,8))", "6.46942"),
			],
		);
	}
}

#[test]
fn solve_takes_its_bounds_in_every_setting() {
	for complex in [ComplexFormat::Rectangular, ComplexFormat::Polar] {
		let settings = DisplaySettings {
			complex,
			..DisplaySettings::default()
		};
		session(
			&settings,
			&[
				("solve(abs(2*x-1)≤1 and −6<x<1,x)", "0≤x<1"),
				("solve(abs(x^2-1)<6 and x≥−2,x)", "−2≤x<√(7)"),
				("solve(y=√(x) and y=√(2*x+4) and x≠−1,{x,y})", "false"),
			],
		);
	}
	let approximate = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	session(
		&approximate,
		&[
			("solve(abs(2*x-1)≤1 and −6<x<1,x)", "0.≤x<1."),
			("solve(ln(3*x)>0,x)|−1<x<0", "false"),
			("solve(√(−2*x)≥4,x)|1<x<4", "false"),
		],
	);
}

/// No sample of the letter lies between the bounds.
#[test]
fn a_solution_with_a_letter_stays_where_bounds_are_far_from_zero() {
	let entries = [
		("solve(x=a,x)|x>8 and x<9", "x=a"),
		("zeros(x-a,x)|x>8 and x<9", "{a}"),
		("solve(x+a=5,x)|x>100 and x<101", "x=5-a"),
		("solve(x^2=a^2,x)|8<x<9", "x=a or x=−a"),
		("solve(a*x=1,x)|0<x<0.001", "x=1/a"),
		("solve(x^3=a,x)|50<x<51", "x=a^(1/3)"),
		("solve(x=a+b,x)|x>100 and x<101", "x=a+b"),
		// No letter brings these between the bounds.
		("solve(x=−a^2,x)|x>8 and x<9", "false"),
		("solve(x=a,x)|x>8 and x<9 and a>10", "false"),
	];
	auto(&entries);
	let exact = DisplaySettings {
		calculation: CalculationMode::Exact,
		..DisplaySettings::default()
	};
	session(&exact, &entries[..4]);
}

/// The sum of the terms has no digit left between the roots.
#[test]
fn inequalities_with_large_roots_beside_each_other() {
	auto(&[
		("solve(x^2-200000001*x+10000000100000000<0,x)", "100000000<x<100000001"),
		("solve(x^2-200000001*x+10000000100000000≤0,x)", "100000000≤x≤100000001"),
		(
			"solve(x^2-200000001*x+10000000100000000>0,x)",
			"x<100000000 or x>100000001",
		),
		(
			"solve(x^2-200000001*x+10000000100000000≥0,x)",
			"x≤100000000 or x≥100000001",
		),
		("solve((x-10^12)*(x-10^12-1)<0,x)", "1000000000000<x<1000000000001"),
		("solve(x^2-2*10^8*x+10^16-2<0,x)", "−(√(2)-100000000)<x<√(2)+100000000"),
	]);
}

#[test]
fn an_equation_with_a_letter_and_bounds_in_one_entry_is_solved() {
	auto(&[
		("solve(2*x=a and 1≤x≤4,x)", "x=a/2"),
		("solve(x/6+a=21 and x>100 and x<101,x)", "x=126-6*a"),
		("solve(x^2=a and x>0,x)", "x=√(a)"),
		("solve(x+a>3 and x=2,x)", "x+a>3 and x=2"),
	]);
}

/// The left side is not 0 in doubles at these roots, and almost 0 where x=−3 is no root.
#[test]
fn a_large_root_beside_a_wave_with_abs_stays() {
	auto(&[
		(
			"solve(abs(sin(x))*(x^2-3*10^10)=0,x)",
			"x=@n1*π or x=100000*√(3) or x=−100000*√(3)",
		),
		("solve(abs(cos(x))*(abs(x-3)-2*x)/10^12=0,x)", "x=(2*@n1*π+π)/2 or x=1"),
	]);
	let entry = "solve(abs(sin(x))*(ℯ^(x)-10^9)=0,x)";
	auto(&[(entry, "x=9*ln(10) or x=@n1*π")]);
}

/// The polynomials are rounded to 0 between their roots.
#[test]
fn integrals_of_a_sign_between_large_roots() {
	auto(&[
		("∫(sign(x^2-200000001*x+10000000100000000),x,10^8-1,10^8+2)", "1"),
		("∫(sign(x^2-2*10^8*x+10^16-2),x,10^8-3,10^8+3)", "6-4*√(2)"),
		("∫(sign(√(x-5)-1),x,0,10)", "Error 800"),
	]);
}

#[test]
fn a_root_beside_a_bound_or_a_pole_at_large_places() {
	auto(&[
		("solve((x-10^12)/(x-10^12-1)=0,x)", "x=1000000000000"),
		("solve(1/(x-10^12)=1/2,x)", "x=1000000000002"),
		("zeros((x-10^12)/(x-10^12-1),x)", "{1000000000000}"),
		("solve((x-10^12)*(x-5)/(x-10^12)=0,x)", "x=5"),
		("solve((x-1/3)*(x-5)/(x-1/3)=0,x)", "x=5"),
	]);
	auto(&[("solve(sin(x)*(x-10^9)=0,x)|x≠10^9+1", "x=@n1*π or x=1000000000")]);
	auto(&[("solve(sin(x)*(x-10^9)=0,x)|x≠10^9", "x=@n1*π")]);
	auto(&[(
		"solve(sin(x)*(x-10^9)=0,x)|x<10^9+1",
		"x=@n1*π and @n1≤318309886 or x=1000000000",
	)]);
}

#[test]
fn corners_and_extrema_beside_each_other_at_large_places() {
	auto(&[
		("d(abs(x-10^9),x)|x=10^9+1", "1"),
		("d(max(x,10^9),x)|x=10^9+1", "1"),
		("d(abs(x-10^9),x)|x=10^9", "undef"),
		("d(10^4*x+abs(x-5),x)|x=5", "undef"),
		("fMin((x-10^9)^2*(x-10^9-1)^2,x)", "x=1000000000 or x=1000000001"),
		("fMin((x-10^9)^2,x)|x≥10^9+1", "x=1000000001"),
		("fMax((x-10^9)^2,x)|10^9-1≤x≤10^9+2", "x=1000000002"),
		("fMax(2*x,x)|10^12≤x≤10^12+1", "x=1000000000001"),
		("fMax(abs(x-1)-abs(x+1),x)|x≤5", "x≤−1"),
	]);
}

#[test]
fn systems_with_large_roots_beside_each_other() {
	auto(&[
		(
			"solve({y=x^2-2*10^12*x+(10^12)^2-1,y=0},{x,y})",
			"x=999999999999 and y=0 or x=1000000000001 and y=0",
		),
		(
			"solve({x*y=(10^10)^2-1,x+y=2*10^10},{x,y})",
			"x=9999999999 and y=10000000001 or x=10000000001 and y=9999999999",
		),
		(
			"solve({x*y=10000000100000000,x+y=200000001},{x,y})",
			"x=100000000 and y=100000001 or x=100000001 and y=100000000",
		),
	]);
}

/// The ends are far outside the places where most entries have theirs.
#[test]
fn inequalities_with_a_letter_and_an_end_far_from_0() {
	auto(&[
		("solve(x>a+100,x)|a>0", "x>a+100 and a>0"),
		("solve(x>a-1000,x)|a>0", "x>a-1000 and a>0"),
		("solve(x<a+1000 and a>0,x)", "x<a+1000 and a>0"),
		("solve(a*x<1000,x)|a>0 and a<2", "x<1000/a and a>0 and a<2"),
		("solve(2*x-a>300,x)|0<a<1", "x>(a+300)/2 and 0<a and a<1"),
		("solve(x+a+b>1000,x)|a>0 and b>0", "x>−a-b+1000 and a>0 and b>0"),
		("solve(ln(x)>a,x)|a>10", "x>ℯ^a and a>10"),
		("solve((x-a)*(x-a-1)<0,x)|a>10^10", "a<x<a+1 and a>10^10"),
		("solve(1/(x-a)>1,x)|a>10^6", "x>a and x<a+1"),
		("solve(abs(x-a)<x-400,x)", "abs(x-a)<x-400"),
	]);
	auto(&[(
		"solve((x-a)*(x-7)>0,x)|a>5",
		"x>(abs(a-7)+a+7)/2 or x<(−(abs(a-7)-a-7))/2",
	)]);
}

#[test]
fn the_condition_on_a_letter_chooses_its_numbers() {
	auto(&[
		("solve(x*(x-a)/(x-a)>0,x)|a>100", "x>0 and a>100 and x≠a"),
		("solve(a*x≤100,x)|a≥0", "x≤100/a and a>0 or a=0"),
	]);
}

#[test]
fn ends_far_from_0_beside_each_other() {
	auto(&[
		(
			"solve((x-10^8-√(2))*(x-10^8-√(3))<0,x)",
			"√(2)+100000000<x<√(3)+100000000",
		),
		(
			"solve((x-10^8-√(2))*(x-10^8-√(3))≥0,x)",
			"x≤√(2)+100000000 or x≥√(3)+100000000",
		),
		("solve(√(x-10^8)<1,x)", "100000000≤x<100000001"),
		("solve(√(x-10^8)≤100,x)", "100000000≤x≤100010000"),
		("solve(floor(x)=10^4,x)|x<10^4", "false"),
		("solve(floor(x)=10^4,x)|x≤10^4", "x=10000"),
	]);
	auto(&[("solve(ℯ^(x)>10^300,x)", "x>300*ln(10)")]);
}

/// The engine sees such an entry without its condition.
#[test]
fn a_fraction_under_a_condition_on_its_letter() {
	auto(&[
		("solve(1/x<a,x)|a>0", "x<0 or x>1/a"),
		("solve(1/x≥a,x)|a>1", "x>0 and x≤1/a"),
		("solve((x-a)/(x-3)≤0,x)|a>5", "x>3 and x≤a"),
		("solve(√(x-a)≥2,x)|a>5 and a≠8", "x≥a+4"),
		("solve(1/x<a,x)", "1/x<a"),
	]);
}

/// The answer with a letter is compared at numbers that meet the condition.
#[test]
fn integrals_of_abs_under_a_condition_on_a_letter() {
	auto(&[
		("∫(abs(x-a),x,0,1)|a>1", "(2*a-1)/2"),
		("∫(abs(x-a),x,0,1)|a>1000", "(2*a-1)/2"),
		("∫(sign(x-a),x,0,1)|a<−1000", "1"),
		("∫(abs(x-a)+abs(x-b),x,0,1)|a>1 and b<0", "a-b"),
		("∫(abs(x^2-a),x,0,1)|a>1", "(3*a-1)/3"),
		("∫(abs(x^2-a),x,0,1)|a>0 and a<1", "∫(abs(x^2-a),x,0,1)"),
		("∫(abs(x^2-a^2),x,0,2*a)|a>0", "∫(abs(x^2-a^2),x,0,2*a)"),
	]);
}

/// a=3 says nothing of x: it is no equation to solve.
#[test]
fn an_equation_of_a_letter_beside_an_inequality() {
	auto(&[
		("solve(x<a and a=3,x)", "x<a and a=3"),
		("solve(√(x-9)<a and a=18,x)", "√(x-9)<a and a=18"),
	]);
}

/// The numbers for the letters have both signs and each order, and put a corner between the bounds.
#[test]
fn integrals_with_a_corner_between_the_bounds() {
	let open = [
		"∫(abs(x^2-a^2),x,2,5)|a<0",
		"∫(abs(x^2-a^2),x,2,5)|a<1",
		// 1.0.1's value is right for a≥5 alone.
		"∫(abs(x^2-a^2),x,2,5)|a>4",
		"∫(abs(x^2-a^2),x,3,4)|a<0",
		"∫(abs(x^2-a^2),x,a,−1)|0<a<3",
		"∫(abs(x^2-a^2),x,−1,a)|a≥0",
		"∫(max(x,a),x,−a,a)|a>−3",
		"∫(min(x,a),x,0,a)|a>−3",
		"∫(min(x,a),x,1,a)|0<a<2",
		"∫(min(x,a),x,1,a)|a≥−3",
		"∫(min(x,a),x,−1,a)|a<2",
		"∫(min(x,a),x,−a,a)|a<5",
		"∫(min(x,a),x,−a,a)|a>−1",
		"∫(min(x,a),x,−a,a)|a>−3",
		"∫(abs(x^2-4),x,0,a)|a>0",
		"∫(sign(x^2-4),x,0,a)|a>0",
		"∫(√(x^4-8*x^2+16),x,0,a)|a>0",
		"∫(√(x^4-2*a^2*x^2+a^4),x,0,3)|a>0",
		"∫(√(x^6-2*x^4+x^2),x,0,a)|a>0",
	];
	for entry in open {
		auto(&[(entry, entry.split('|').next().unwrap())]);
	}
	auto(&[
		("∫(when(x<a,0,1),x,2,a)|−2<a<4", "∫(piecewise(0,a>x,1,a≤x),x,2,a)"),
		("∫(abs(x^2-a^2),x,2,5)|a>5", "(15*a^2-125)/3-(6*a^2-8)/3"),
		(
			"∫(√(x^2-4*x+4),x,0,a)|a>0",
			"(a^2*sign(a-2)-4*a*sign(a-2)+4*sign(a-2))/2+2",
		),
		("∫(√(a^2-x^2),x,0,a)|a>0", "π*a^2/4"),
		("∫(max(x,a),x,0,a)|a<−1", "a^2/2"),
		("∫(min(x,a),x,−a,a)|a<0", "2*a^2"),
		("∫(sign(x),x,−a,a)|a>0", "0"),
		(
			"∫(abs(x-a)+x,x,a,b)|a>−1 and b>5 and a≥b",
			"−a^2*sign(a-b)/2+a*sign(a-b)*b-sign(a-b)*b^2/2-a^2/2+b^2/2",
		),
	]);
}

/// An answer that holds in one order of the letters alone is none.
#[test]
fn inequalities_with_two_letters_hold_in_each_order() {
	let ends = "(−(abs(a-b)-a-b))/2<x<(abs(a-b)+a+b)/2 and (a-b)^2>0";
	auto(&[
		("solve((x-a)*(x-b)<0,x)|a>0 and b>0", &format!("{ends} and a>0 and b>0")),
		("solve((x-a)*(x-b)<0,x)|a>0 and b>5", &format!("{ends} and a>0 and b>5")),
		("solve((x-a)*(x-b)<0,x)|a>b", "b<x<a and a>b"),
		("solve((x-a)*(x-b)<0,x)|a>10 and b<5", "b<x<a and a>10 and b<5"),
		("solve(abs(x-a)<abs(x-b),x)|a≤0", "abs(x-a)<abs(x-b)"),
		(
			"solve(a*x≤b*x+c and a≥5 and b>0 and c<0,x)",
			"x≥c/(a-b) and a-b<0 and a≥5 and b>0 and c<0 or x≤c/(a-b) and a-b>0 and a≥5 and b>0 and c<0",
		),
	]);
}

/// Their values are equal in 12 digits.
#[test]
fn irrational_ends_beside_each_other_at_large_places() {
	auto(&[
		(
			"solve((x-10^12-√(2))*(x-10^12-√(5))<0,x)",
			"√(2)+1000000000000<x<√(5)+1000000000000",
		),
		(
			"solve((x-10^12-√(2))*(x-10^12-√(5))≥0,x)",
			"x≤√(2)+1000000000000 or x≥√(5)+1000000000000",
		),
		(
			"solve((x+10^12-√(3))*(x+10^12-√(7))>0,x)",
			"x<√(3)-1000000000000 or x>√(7)-1000000000000",
		),
		(
			"solve((x-10^16-√(2))*(x-10^16-√(5))<0,x)",
			"(x-10^16-√(2))*(x-10^16-√(5))<0",
		),
	]);
}

/// A step in x that changes y by less than 1ᴇ−11 is not a line of solutions.
#[test]
fn systems_with_very_small_and_very_large_numbers() {
	auto(&[
		("solve({f*l=3ᴇ8,l=6.5ᴇ−7},{f,l})", "f=4.61538ᴇ14 and l=0.000001"),
		(
			"solve({t=r*c,t=0.001,c=1ᴇ−7},{t,r,c})",
			"t=0.001 and r=10000. and c=1.ᴇ−7",
		),
		("solve({x*y=5,y=22/10^7},{x,y})", "x=25000000/11 and y=11/5000000"),
		("solve({x*y=5,y=2.2ᴇ−12},{x,y})", "x=2.27273ᴇ12 and y=2.2ᴇ−12"),
		("solve({x*y=5ᴇ12,y=2.2},{x,y})", "x=2.27273ᴇ12 and y=2.2"),
		("zeros({x*y-5,y-3.2*10^(−7)},{x,y})", "[[1.5625ᴇ7,3.2ᴇ−7]]"),
	]);
}

/// 9*10^(−16) is small, but not 0.
#[test]
fn small_constants_with_letters() {
	auto(&[
		("(3ᴇ−8+2ᴇ−8*a)^2", "(2.ᴇ−8*a+3.ᴇ−8)^2"),
		("(1ᴇ−7*x+1ᴇ−7)^2/1ᴇ−14", "1.ᴇ14*(1.ᴇ−7*x+1.ᴇ−7)^2"),
		("comDenom(1ᴇ−14/x+1ᴇ−14/y)", "(1.ᴇ−14*x+1.ᴇ−14*y)/(x*y)"),
		("8.99ᴇ9*(1.6ᴇ−19)^2/r^2", "2.30144ᴇ−28/r^2"),
		("0.1*a+0.2*a-0.3*a", "0"),
		("1ᴇ−14*a+2ᴇ−14*a-3ᴇ−14*a", "0"),
	]);
}

/// The corner is small beside the slope, or small itself.
#[test]
fn small_corners_have_no_slope() {
	auto(&[
		("d(3*10^8*t+abs(t-2),t)|t=2", "undef"),
		("d(abs(x)+10^7*x,x)|x=0", "undef"),
		("d(abs(x)/10^7,x)|x=0", "undef"),
		("d(abs(x-2.5)*10^(−9),x)|x=2.5", "undef"),
		("d(max(x,1)*10^(−9),x)|x=1", "undef"),
		("d(3*10^8*t+abs(t-2),t)|t=3", "300000001"),
		("d(3*10^8*t+abs(t-2),t)|t=2.0001", "3.ᴇ8"),
		("d(3*10^8*x+abs(x-5),x)|x=5+10^(−6)", "300000001"),
		("d(ln(10^5*(x+30))+abs(x+50),x)|x=0", "31/30"),
		("d(sin(x)+abs(x+50),x)|x=10^6", "cos(1000000)+1"),
		("d(when(x>2,x^2,4*x-4),x)|x=2", "4"),
		("d(when(x>2,x^2,2*x),x)|x=2", "undef"),
		("d(abs(x-10^12),x)|x=10^12+2", "1"),
		("d(abs(x)*x*10^7,x)|x=0", "0"),
		("d(abs(x+40)+3*10^8*x^2,x)|x=1", "600000001"),
	]);
}

/// The part without a closed form has the digits of a double only.
#[test]
fn approx_of_integrals_with_a_part_without_a_form() {
	auto(&[
		("approx(∫(sin(x^2+x)+ℯ^(sin(x)),x,0,1))", "2.24619"),
		("approx(∫(sin(x^2+x)+√(sin(x)+2),x,0,1))", "2.18065"),
		("approx(∫(sin(x^2+x)+sin(sin(x)),x,0,1))", "1.04493"),
		("approx(∫(sin(x^2+x)+tan(x^2),x,0,1))", "1.01274"),
		("approx(∫(sin(x^2+x)+1/ln(x+2),x,0,1))", "1.73275"),
		("approx(1+∫(sin(x^2+x)+ℯ^(sin(x)),x,0,1))", "3.24619"),
		("approx(2*∫(sin(x^2+x)+ℯ^(sin(x)),x,0,1))", "4.49238"),
		("f(b):=∫(sin(x^2+x)+ℯ^(sin(x)),x,0,b)", "Done"),
		("approx(f(1))", "2.24619"),
		("approx(∫(sin(−3*x^2-2*x-2)+√((3-2*x^2)^2+1),x,0,1))", "2.65074"),
		("approx(∫(sin(sin(x)),x,−1,1))", "0."),
		("approx(√(2)*√(3)-√(6))", "0."),
	]);
}

/// 1.6*10^(−19)*𝒊 is a value; 4*10^(−14)*𝒊 beside 4 is a rest of rounding.
#[test]
fn small_complex_numbers() {
	let rectangular = DisplaySettings {
		complex: ComplexFormat::Rectangular,
		..DisplaySettings::default()
	};
	session(
		&rectangular,
		&[
			("1.6ᴇ−19*𝒊", "1.6ᴇ−19*𝒊"),
			("√(−4ᴇ−30)", "2.ᴇ−15*𝒊"),
			("1/(2*π*50*1ᴇ15*𝒊)", "−3.1831ᴇ−18*𝒊"),
			("(−64.)^(1/3)-(2+2*√(3)*𝒊)", "0."),
			("(0.1+0.7*𝒊)^2+0.48-0.14*𝒊", "0."),
		],
	);
}

/// The search ends at 10^(−14) in place of 0, and finds the double root of x*cos(x)=x twice.
#[test]
fn rows_of_a_system_at_zero() {
	auto(&[
		(
			"solve({y=ln(x+1),y=0.5*x},{x,y})",
			"x=0. and y=0. or x=2.51286 and y=1.25643",
		),
		("solve({y=ln(x+1),y=0.5*x},{x,y})|0<x<7", "x=2.51286 and y=1.25643"),
		("solve({y=ℯ^(x)-1,y=0.1*x},{x,y})|−1≤x≤1", "x=0. and y=0."),
		("zeros({y-ln(x+1),y-0.5*x},{x,y})", "[[2.51286,1.25643][0.,0.]]"),
		("solve({y=x*cos(x),y=x},{x,y})|−4<x<4", "x=0 and y=0"),
		// Small, but no rest.
		(
			"solve({y=x^2,y=2ᴇ−15*x},{x,y})",
			"x=0. and y=0. or x=2.ᴇ−15 and y=4.ᴇ−30",
		),
		(
			"solve({x*y=0.,x+y=2ᴇ−10},{x,y})",
			"x=0. and y=2.ᴇ−10 or x=2.ᴇ−10 and y=0.",
		),
	]);
}

/// The places of fast waves stand close to each other and to 0.
#[test]
fn waves_and_roots_at_very_small_places() {
	auto(&[
		(
			"solve({y=sin(10^9*x),y=1/2},{x,y})|0<x<3*10^(−9)",
			"x=π/6000000000 and y=1/2 or x=π/1200000000 and y=1/2",
		),
		(
			"solve({y=sin(3.2ᴇ15*x),y=0.5},{x,y})|0<x<1ᴇ−15",
			"x=1.63625ᴇ−16 and y=0.5 or x=8.18123ᴇ−16 and y=0.5",
		),
		("solve(2^(10^12*x)=3*(10^12*x)+1,x)", "x=0. or x=3.53767ᴇ−12"),
		("solve(tan(x)-sin(x)=0,x)|−1≤x≤1", "x=0"),
		("solve(√(10^9*x)<2,x)", "0≤x<1/250000000"),
		("solve(√(10^9*x-1)<2,x)", "1/1000000000≤x<1/200000000"),
		("nfMin((10^9*x-1)^2,x,0,3ᴇ−9)", "1.ᴇ−9"),
		("nfMin((x-2)^2,x,0,5)", "2."),
	]);
	auto(&[("solve({y=sin(2*x),y=0},{x,y})|x≠0", "x=(@n1*π)/2 and y=0 and @n1≠0")]);
	auto(&[(
		"solve(sin(10^10*x)=1/2,x)|x>0",
		"x=(12*@n1*π+π)/60000000000 and @n1≥0 or x=(12*@n1*π+5*π)/60000000000 and @n1≥0",
	)]);
}

/// 6*10^(−14) is not 0, where the logarithm has no value.
#[test]
fn roots_next_to_a_place_without_a_value() {
	auto(&[
		("solve(−log(x,10)=13.2,x)", "x=6.30957ᴇ−14"),
		("solve(ln(x)=−30,x)", "x=@e^(−30)"),
		("solve(1/x=2*10^12,x)", "x=1/2000000000000"),
		("solve(4ᴇ−12/x=0.5,x)", "x=8.ᴇ−12"),
		("solve(1/x^2=4ᴇ24,x)", "x=−5.ᴇ−13 or x=5.ᴇ−13"),
		("solve(1/(x-1)=2ᴇ12,x)", "x=1."),
		("zeros(1/x-2ᴇ12,x)", "{5.ᴇ−13}"),
		(
			"solve(1/x^2=10^40,x)",
			"x=−1/100000000000000000000 or x=1/100000000000000000000",
		),
		("solve(1/√(x)=2*10^12,x)", "x=1/4000000000000000000000000"),
		("solve(1/(2*π*√(0.097*x))=9.4ᴇ8,x)", "x=2.95538ᴇ−19"),
		("solve(1/√(x)=10000,x)", "x=1/100000000"),
		("solve(1/√(x-2)=10^5,x)", "x=20000000001/10000000000"),
		("solve(3/√(x)=10^5,x)", "x=9/10000000000"),
		("solve(1/(x*√(x))=10^12,x)", "x=1/100000000"),
		("solve(1/(x-1)=10^15,x)", "x=1000000000000001/1000000000000000"),
		("zeros(1/√(x)-10^6,x)", "{1/1000000000000}"),
		("solve(f=1/(2*π*√(l*c)),c)|f=50000 and l=0.01", "c=1.01321ᴇ−9"),
		("solve(1/x^3=8*10^60,x)", "x=1/200000000000000000000"),
		(
			"solve(1/(x+x^2)=10^20,x)",
			"x=−(√(25000000000000000001)+5000000000)/10000000000 or x=(√(25000000000000000001)-5000000000)/10000000000",
		),
		("solve(1/(x-3)=2*10^15,x)", "x=6000000000000001/2000000000000000"),
		(
			"solve(5/(x-2)^3=10^40,x)",
			"x=(1/2000000000000000000000000000000000000000)^(1/3)+2",
		),
		("solve(3/(x+1/2)=7.7ᴇ11,x)", "x=−0.5"),
		// These solve the squares alone.
		("solve(√(x)=−2ᴇ−13,x)", "false"),
		("solve(1/√(x)=−2/10^13,x)", "false"),
		("solve(10^(−30)/√(x)=−10^(−15),x)", "false"),
		("solve(39ᴇ−21/x^(3/2)=−2ᴇ−15,x)", "false"),
		("solve(10^(−15)*√(x+1)=10^(−15)*(x-1),x)", "x=3"),
		// Holes stay holes.
		("solve((√(x)-1)/(x-1)=1/2,x)", "false"),
		("solve((x^2-2)/(x-√(2))=2*√(2),x)", "false"),
		("solve(sin(x)/x=1,x)", "false"),
		("solve(x^2/x=0,x)", "false"),
		("solve(abs(x+3)*(x+3)/(x+3)=0,x)", "false"),
		("solve((x^2-4)/(x-2)=4,x)", "false"),
	]);
	let approximate = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	session(
		&approximate,
		&[
			("solve(1/(2*π*√(0.00859*x))=439000,x)", "x=1.53009ᴇ−11"),
			("solve(1/√(x-2)=10^5,x)", "x=2."),
			("solve(x^2/x=0,x)", "false"),
		],
	);
}

/// Large numbers for the letter hide an end at 0 by rounding.
#[test]
fn ends_at_zero_beside_large_letters() {
	auto(&[
		("solve(abs(x-a)>a,x)|a>0", "x<0 and a>0 or x>2*a and a>0"),
		("solve(abs(x-a)≤a,x)|a>0", "0≤x≤2*a and a>0"),
		("solve(abs(x-a)>a and a>0,x)", "x<0 and a>0 or x>2*a and a>0"),
		("solve(abs(x-a)≤a,x)|a≥0", "0≤x≤2*a and a≥0"),
		// With a=1.7, b=5.4 and c=0.38 there are solutions; for a<0 the ends change places.
		(
			"solve(a<b*x and x<c and b>0 and c<1 and c<a,x)",
			"a<b*x and x<c and b>0 and c<1 and c<a",
		),
		("solve(abs(a*x-b)<c,x)|b<1 and a>b", "abs(a*x-b)<c"),
	]);
}

/// The unknowns are free: a value stored in x does not go into the equations.
#[test]
fn solutions_for_a_stored_variable() {
	auto(&[
		("x:=7", "7"),
		(
			"solve({y=1/2,y=sin(x)},{x,y})",
			"x=2*@n1*π+π/6 and y=1/2 or x=2*@n1*π+5*π/6 and y=1/2",
		),
		("solve({y=x^2+4*x+5,x+y=−5},{x,y})", "false"),
		("solve({√(x+y)=4,√(x-y)=0},{y,x})", "y=8 and x=8"),
		("solve(√(−2*x+2)=x,x)", "x=√(3)-1"),
		(
			"solve((x^2+3*x+2)/(2*x+6)>x+5,x)",
			"−3<x<(√(57)-13)/2 or x<−(√(57)+13)/2",
		),
		("solve(x^2=4,x)|x>0", "x=2"),
		("solve(x^2=a and x>0,x)|a>0", "x=√(a)"),
		("zeros(x^2-4,x)|x>0", "{2}"),
		("fMax(√(4-x^2),x,−5,5)", "x=0"),
		("deSolve(y'=3*y and y(0)=8,x,y)", "y=8*@e^(3*x)"),
		("avgRC(x^2,x,h)", "h+14"),
		("x", "7"),
	]);
}

/// The variable of a definite integral or a limit is its own: a value stored in x is for the x outside.
#[test]
fn integrals_and_limits_over_a_stored_variable() {
	auto(&[
		("x:=7", "7"),
		("∫(x^2,x,0,b)", "b^3/3"),
		("∫(sin(x)^x,x,0,b)", "∫((sin(x))^x,x,0,b)"),
		("∫(abs(x^2-4),x,0,b)", "∫(abs(x^2-4),x,0,b)"),
		("∫(abs(x^2-4),x,0,b)|b>0", "∫(abs(x^2-4),x,0,b)"),
		("∫(abs(x^2-c^2),x,1,3)|c>0", "∫(abs(x^2-c^2),x,1,3)"),
		("∫(x^2,x,0,x)", "343/3"),
		("∫(sin(x)^x,x,c,x)", "∫((sin(x))^x,x,c,7)"),
		("x*∫(sin(x)^x,x,0,c)", "7*∫((sin(x))^x,x,0,c)"),
		("{∫(sin(x)^x,x,0,b),x}", "{∫((sin(x))^x,x,0,b),7}"),
		("[∫(x^2,x,0,b),x]", "[[b^3/3,7]]"),
		("∫(∫(x*y,x,0,1),y,0,x)", "49/4"),
		("∫(∫(x*y,x,0,y),y,0,b)", "b^4/8"),
		("solve(∫(2*x,x,0,t)=4,t)", "t=−2 or t=2"),
		("seq(∫(x^k,x,0,b),k,1,3)", "{b^2/2,b^3/3,b^4/4}"),
		("limit(f(x),x,2)", "limit(f(x),x,2)"),
		("limit(x*c,x,x)", "7*c"),
		("g(t):=∫(sin(x)^x,x,0,t)", "Done"),
		("1+g(2*b)", "∫((sin(x))^x,x,0,2*b)+1"),
		("w:=g(b)", "∫((sin(x))^x,x,0,b)"),
		("w+1", "∫((sin(x))^x,x,0,b)+1"),
		("d(w,b)", "(sin(b))^b"),
		("f(x):=∫(abs(x^2-4),x,0,b)", "Done"),
		("f(2)", "∫(abs(x^2-4),x,0,b)"),
		("h(x):=∫(x^2,x,0,x)", "Done"),
		("h(2)", "8/3"),
		("string(∫(sin(x)^x,x,0,b))", "\"∫((sin(x))^x,x,0,b)\""),
		("dim(string(∫(sin(x)^x,x,0,b)))", "19"),
		("1+dim(string(∫(sin(x)^x,x,0,b)))", "20"),
		("string(g(b))&\"!\"", "\"∫((sin(x))^x,x,0,b)!\""),
		("string(limit(p(x),x,2))", "\"limit(p(x),x,2)\""),
		("expr(string(∫(sin(x)^x,x,0,b)))", "∫((sin(x))^x,x,0,b)"),
		("∫(sin(x)^x,x,0,b)→q", "∫((sin(x))^x,x,0,b)"),
		("q|b=1", "0.748669"),
		("string(q)", "\"∫((sin(x))^x,x,0,b)\""),
		("{q,x}", "{∫((sin(x))^x,x,0,b),7}"),
		("sum({q,q})", "2*∫((sin(x))^x,x,0,b)"),
		("a:=3", "3"),
		("∫(a*x,x,0,b)", "3*b^2/2"),
		("x", "7"),
	]);
}

/// The variable of a sum or a sequence is its own, whatever is stored in it.
#[test]
fn sums_and_sequences_over_a_stored_variable() {
	let stored = [
		("x:=7", "7"),
		("x:={1,2}", "{1,2}"),
		("x:=[1,2;3,4]", "[[1,2][3,4]]"),
		("x:=\"ab\"", "\"ab\""),
		("x(t):=t^2", "Done"),
		("x:=c+1", "c+1"),
	];
	for store in stored {
		auto(&[
			store,
			("seq(∫(t^x,t,0,1),x,1,3)", "{1/2,1/3,1/4}"),
			("seq(limit(t^x,t,2),x,1,3)", "{2,4,8}"),
			("Σ(∫(t*x,t,0,1),x,1,n)", "n*(n+1)/4"),
			("Σ(x^2,x,1,10)", "385"),
		]);
	}
	auto(&[
		("Σ(x*b,x,1,n)|b=x", "n*(n+1)*x/2"),
		("x:=7", "7"),
		("Σ(x*b,x,1,n)|b=x", "7*n*(n+1)/2"),
		("Π(x*b,x,1,2)|b=x", "98"),
		("Σ(x,x,1,x)|x=3", "6"),
		("g(x):=Σ(x^2,x,1,x)+x", "Done"),
		("g(n)", "n^3/3+n^2/2+7*n/6"),
		("Σ(f(x),x,1,n)", "∑(f(x),x,1,n)"),
	]);
}

/// The solutions name the unknown, whatever is stored in it.
#[test]
fn solutions_for_a_stored_variable_in_commands_and_functions() {
	auto(&[
		("f(t):=solve(x^2=t,x)|x>0", "Done"),
		("g(t):=zeros(x^2-t,x)|x<0", "Done"),
		("h(x):=x^2|x>0", "Done"),
		("f(4)", "x=2"),
		("f({1,4})", "f({1,4})"),
		("g({1,4})", "g({1,4})"),
		("f([1,4])", "f([1,4])"),
		("x:=7", "7"),
		("f({1,4})", "f({1,4})"),
		("f(4)", "x=2"),
		("right(f(4))", "2"),
		("g(4)", "{−2}"),
		("h(−1)", "undef"),
		("h(3)", "9"),
		("exp▶list(solve(x^2=4,x),x)", "{−2,2}"),
		// The guess is the stored x.
		("nSolve(cos(x)=x,x=x)", "0.739085"),
	]);
}

/// A function of the document keeps the variable of the command and its own inner one apart from the stored values.
#[test]
fn functions_with_inner_variables_after_stored_names() {
	auto(&[
		("h(x):=Σ(k*x,k,1,3)", "Done"),
		("g(x):=∫(x^2,x,0,x)", "Done"),
		("l(x):=limit(k^2+k,k,x)", "Done"),
		("e(x):=2*h(x)", "Done"),
		("k:=5", "5"),
		("x:=2", "2"),
		("d(h(x),x)", "6"),
		("d(h(x),x)|x=3", "6"),
		("∫(h(x),x)", "12"),
		("∫(h(x),x,0,b)", "3*b^2"),
		("nDerivative(h(x),x=3)", "6"),
		("centralDiff(h(x),x=3)", "6."),
		("nInt(h(x),x,0,1)", "3."),
		("nSolve(h(x)=12,x=1)", "2."),
		("solve(h(x)=12,x)", "x=2"),
		("fMin(h(x)^2,x)", "x=0"),
		("d(e(x),x)", "12"),
		("d(g(x),x)", "4"),
		("arcLen(g(x),x,0,1)", "1.08943"),
		("taylor(g(x),x,3,1)", "8/3"),
		("d(l(x),x)", "5"),
		("tangentLine(l(x),x,1)", "5"),
		("normalLine(l(x),x,1)", "5/3"),
		("dominantTerm(l(x),x)", "2"),
		("impDif(l(x)+y^2=1,x,y)", "−5/(2*y)"),
		("nDerivative(l(x),x=3)", "7"),
		("nInt(l(x),x,0,1)", "0.833333"),
		("limit(l(x),x,3)", "12"),
		("x:={1,2}", "{1,2}"),
		("d(g(x)*x,x)", "{4/3,32/3}"),
		("x+d(∫(k^2,k,0,x)*x,x)", "{7/3,38/3}"),
	]);
}

/// A name that the engine makes for itself is in no answer, no stored value and no text.
#[test]
fn own_names_of_the_engine_stay_inside() {
	let mut cas = GiacCas::new();
	let entries = [
		"f(x):=∫(p(x)/x,x,0,x)",
		"g(x):=Σ(1/x,x,1,x)",
		"r(x):=∫(sin(x)/x,x,0,x)",
		"h(t):=∫(p(x)*t,x,0,1)",
		"x:=2",
		"solve(f(x)=3,x)",
		"solve(f(x)=3,x)→q",
		"q",
		"string(solve(f(x)=3,x))",
		"∫(f(x),x,0,b)",
		"zeros(f(x)-3,x)",
		"cSolve(f(x)=3,x)",
		"string(solve(r(x)=3,x))",
		"∫(r(x),x,0,b)",
		"fMin(r(x)*a,x)",
		"solve(g(x)=3,x)",
		"zeros(g(x)-3,x)",
		"solve(Σ(p(x),x,1,x)=1,x)",
		"string(solve(Σ(p(x),x,1,x)=1,x))",
		"solve(∫(p(x)*x,x,0,x)=a,x)",
		"h(b)→w",
		"w",
		"{h(b)}",
	];
	for entry in entries {
		let node = nspire_math::parse(entry).expect(entry);
		let shown = match cas.evaluate(&node, &DisplaySettings::default()) {
			Ok(r) => format!("{:?} {:?} {:?}", r.value, r.display, r.full),
			Err(e) => e.display(),
		};
		let inside = ["\\u{1}", "\\u{2}", "\\u{f8ff}", "\u{1}", "\u{2}", "\u{F8FF}"];
		assert!(!inside.iter().any(|c| shown.contains(c)), "{entry}: {shown}");
	}
}

/// The variable of a sum, a limit or `zeros` inside needs no value.
#[test]
fn numeric_commands_over_sums_and_limits() {
	auto(&[
		("nInt(Σ(k*x,k,1,3),x,0,1)", "3."),
		("nInt(limit(k*x,k,2),x,0,1)", "1."),
		("nInt(k*Σ(k*x,k,1,3),x,0,1)", "nInt(k*∑(k*x,k,1,3),x,0,1)"),
		("nSolve(limit(k*x,k,2)=14,x=2)", "7."),
		("nDerivative(limit(x^2*t,t,2),x=3)", "12"),
		("nDerivative(x+max(zeros(k^2-4,k)),x=3)", "1"),
	]);
}

/// A sum that has no form for n has its limit; one that the engine cannot tell leaves the entry as typed.
#[test]
fn limits_of_sums() {
	let rows = [
		("limit(Σ(1/k^2,k,1,n),n,∞)", "π^2/6"),
		("limit(Σ(1/k,k,1,n),n,∞)", "∞"),
		("limit(Σ(1/k,k,1,n)/n,n,∞)", "0"),
		("limit(n*Σ(1/k^2,k,n,2*n),n,∞)", "1/2"),
		("limit(n*Σ(1/k^2,k,n,∞),n,∞)", "1"),
		("limit({Σ(1/k^2,k,1,n),1/n},n,∞)", "{π^2/6,0}"),
		("limit(Σ(ln(a)/k^2,k,1,n),n,∞)", "π^2*ln(a)/6"),
		("limit(Σ(1/k^2,k,1,n),n,3)", "49/36"),
		("limit(Σ(1/k!,k,0,n),n,∞)", "limit(∑(1/k!,k,0,n),n,∞)"),
		("limit(Σ(x^k/k,k,1,n),n,∞)", "limit(∑(x^k/k,k,1,n),n,∞)"),
		("limit(Σ(1/(k^2+1),k,1,n),n,∞)", "limit(∑(1/(k^2+1),k,1,n),n,∞)"),
	];
	auto(&rows);
	auto(&[&[("k:=5", "5"), ("n:=3", "3")], &rows[..]].concat());
}

/// A derivative and an integral without bounds have the value at the stored x.
#[test]
fn slopes_of_limits_and_integrals_at_a_stored_variable() {
	auto(&[
		("x:=7", "7"),
		("d(x^2,x)", "14"),
		("∫(x^2,x)", "343/3"),
		("d(limit(x^2*t,t,2),x)", "28"),
		("tangentLine(limit(x^2*t,t,2),x,1)", "26"),
		("normalLine(limit(x*t,t,2),x,1)", "−1"),
		("dominantTerm(limit(x*t+1/x,t,2),x)", "1/7"),
		("arcLen(limit(x*t,t,2),x,0,1)", "√(5)"),
		("impDif(limit(x*t,t,2)=y^2,x,y)", "1/y"),
		("centralDiff(∫(ℯ^(−t^2/2),t,−∞,x),x=3)", "0.011109"),
		("1+x*d(limit(x*t,t,2),x)", "15"),
		("∫(limit(x*t,t,2),x)", "49"),
		("x:={1,2}", "{1,2}"),
		("d(∫(x^2*t,t,0,1),x)", "{1,2}"),
		("d(∫(x*t,t,0,1),x)", "1/2"),
	]);
}

/// An integral of integrals comes at once with decimals, and has the number of the exact one.
#[test]
fn integrals_of_integrals_with_decimals() {
	let s = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	let mut cas = GiacCas::new();
	let since = std::time::Instant::now();
	for (entry, want) in [
		("∫(∫(√(x*y+1),x,0,1),y,0,1)", "1.11395"),
		("∫(∫(1/(x+y+1),x,0,1),y,0,1)", "0.523248"),
		("∫(x*∫(√(t*x+1),t,0,1),x,0,1)", "0.575161"),
		("∫(∫(∫(x*y*z,x,0,1),y,0,1),z,0,1)", "0.125"),
		("∫(∫(abs(x-y),x,0,1),y,0,1)", "0.333333"),
	] {
		let r = cas.evaluate(&nspire_math::parse(entry).expect(entry), &s).expect(entry);
		assert_eq!(nspire_math::to_linear(&r.display), want, "{entry}");
	}
	assert!(since.elapsed().as_secs() < 25, "{:?}", since.elapsed());
}

#[test]
fn distributions_from_minus_infinity_in_equations() {
	auto(&[
		("solve(normCdf(−∞,x,0,1)=0.95,x)", "x=1.64485"),
		("nSolve(normCdf(x,∞,100,15)=0.05,x=100)", "124.673"),
		("solve(tCdf(−∞,x,10)=0.95,x)", "x=1.81246"),
		("nInt(normCdf(−∞,x,0,1),x,0,1)", "0.684373"),
		("limit(normPdf(x,0,1),x,∞)", "limit(normPdf(x,0,1),x,∞)"),
	]);
}

/// The top of a piece at its open end is no solution.
#[test]
fn a_piece_does_not_reach_its_open_end() {
	auto(&[
		("solve(piecewise(2*x-x^2,x<1,−x)=1,x)", "false"),
		("solve(piecewise(2*x-x^2,x<1,x-9)=1,x)", "x=10"),
		("solve(piecewise(2*x-x^2,x>1,x+3)=1,x)", "x=−2"),
		("zeros(piecewise(−x^2+4*x,x<2,−9)-4,x)", "{}"),
		("solve(piecewise(2*x-x^2,x≤1,−x)=1,x)", "x=1"),
		("solve(piecewise(2*x-x^2,x<1,x^2)=1,x)", "x=1"),
		("solve(piecewise(x-0.9999999,x<1,9)=0,x)", "x=1."),
		("solve(piecewise(x^2+6*x+7,x<−3,2*x^2-1)=−2,x)", "false"),
		("solve(piecewise(x^2-3*x+5/4,2*x<3,3*x-7)=−1,x)", "x=2"),
		("zeros(piecewise(−x^2-6*x-9,x<−3,−2*x^2+x+3),x)", "{−1,3/2}"),
		("solve(piecewise(−x^2-3,x≠0,2*x+6)=−3,x)", "false"),
		("solve(6*x-x^2=9,x)|x≠3", "false"),
	]);
}

/// Giac keeps (1+9*𝒊)/9 as one fraction, and gave the wrong branch, coth in place of tanh, or an error.
#[test]
fn functions_of_complex_fractions() {
	let rectangular = DisplaySettings {
		complex: ComplexFormat::Rectangular,
		..DisplaySettings::default()
	};
	session(
		&rectangular,
		&[
			("approx(tanh(3-3/4*𝒊))", "0.999637-0.004943*𝒊"),
			("approx((−3-𝒊/4)^(3-3/5*𝒊))", "−3.99019+1.7429*𝒊"),
			("approx(((1/9)+𝒊)^(1/2))", "0.747417+0.66897*𝒊"),
			("approx((1/2-𝒊/3)^(2/3))", "0.658094-0.272054*𝒊"),
			("(3+4*𝒊)^(3/2)", "2+11*𝒊"),
			("{(3/4)+𝒊,4}^(1/2)", "{1+1/2*𝒊,2}"),
			("sin(1/2+𝒊/3)", "sin(1/2)*cosh(1/3)+cos(1/2)*sinh(1/3)*𝒊"),
			("2^𝒊", "cos(ln(2))+sin(ln(2))*𝒊"),
		],
	);
}

/// √ and powers of ℯ^(𝒊*x), and inverse functions of sin and cos, are the principal value.
#[test]
fn complex_roots_and_inverse_functions_have_the_main_value() {
	let rectangular = DisplaySettings {
		complex: ComplexFormat::Rectangular,
		..DisplaySettings::default()
	};
	session(
		&rectangular,
		&[
			("(ℯ^(𝒊*π/3))^(1/2)", "√(3)/2+1/2*𝒊"),
			("√(4*ℯ^(𝒊*π/3))", "√(3)+𝒊"),
			("√(ℯ^(4*𝒊))", "−cos(2)-sin(2)*𝒊"),
			("√(ℯ^(𝒊))", "cos(1/2)+sin(1/2)*𝒊"),
			("tan⁻¹(2*𝒊)", "π/2+ln(3)/2*𝒊"),
			("tan⁻¹(−2*𝒊)", "−π/2-ln(3)/2*𝒊"),
			("tan⁻¹(𝒊/2)", "ln(3)/2*𝒊"),
			("approx(sin⁻¹(sin(2+𝒊)))", "1.14159-𝒊"),
			("approx(cos⁻¹(sin(−1-2*𝒊)))", "2.5708+2.*𝒊"),
		],
	);
}

/// TI has no functions of complex numbers in degrees and gradians, only roots, powers and angles.
#[test]
fn degrees_have_no_functions_of_complex_numbers() {
	for (angle, right) in [(AngleMode::Degree, "45"), (AngleMode::Gradian, "50")] {
		for complex in [ComplexFormat::Real, ComplexFormat::Rectangular, ComplexFormat::Polar] {
			let settings = DisplaySettings {
				angle,
				complex,
				..DisplaySettings::default()
			};
			let rows: Vec<_> = [
				"ln(−3)",
				"ln(−3.)",
				"ln(𝒊)",
				"log(−4+2*𝒊,10)",
				"(1+𝒊)^𝒊",
				"(1.+𝒊)^𝒊",
				"2^𝒊",
				"x^𝒊",
				"ℯ^(𝒊*π)",
				"ℯ^(0.75*𝒊)",
				"ℯ^(𝒊*x)",
				"4*ℯ^(𝒊*π/3)▶Polar",
				"sin(1+𝒊)",
				"sin(1.+𝒊)",
				"sin(x+𝒊)",
				"sinh(1+𝒊)",
				"sin⁻¹(2)",
				"tanh⁻¹(2)",
				"cosh⁻¹(0.5)",
				"tan⁻¹(2*𝒊)",
				"{1,ln(𝒊)}",
				"[[ln(𝒊),1]]",
				"ln(x)|x=−3",
				"ln(ln(1/2))",
				"∫(ℯ^(𝒊*x),x,0,1)",
			]
			.map(|entry| (entry, "Error 260"))
			.into_iter()
			.chain([("angle(1+𝒊)", right), ("sin(x)", "sin(x)"), ("sinh(2)", "sinh(2)")])
			.collect();
			session(&settings, &rows);
		}
	}
	let rectangular = DisplaySettings {
		angle: AngleMode::Degree,
		complex: ComplexFormat::Rectangular,
		..DisplaySettings::default()
	};
	session(
		&rectangular,
		&[
			("(−8)^(1/3)", "1+√(3)*𝒊"),
			("(1+𝒊)^(1/3)", "√(3)*2^(2/3)/4+2^(2/3)/4+(√(3)*2^(2/3)-2^(2/3))/4*𝒊"),
			("(2∠30)^(1/2)", "√(3)/2+1/2+(√(3)-1)/2*𝒊"),
			("√(sin(200.))", "0.584825*𝒊"),
			("cos⁻¹(3/5)+sin⁻¹(3/5)", "90"),
			("d(ln(x),x)|x=𝒊", "−𝒊"),
			("cSolve(ln(x)=𝒊,x)", "x=cos(180/π)+sin(180/π)*𝒊"),
			("∫(1/x,x,−2,−1)", "−ln(2)"),
			("f(t):=ln(t)", "Done"),
			("f(3)", "ln(3)"),
			("f(−3)", "Error 260"),
			("z:=1+𝒊", "1+𝒊"),
			("angle(z)", "45"),
			("sin(z)", "Error 260"),
		],
	);
}

/// A value for a letter in a stored matrix counts before the command does, as for the matrix typed there: TI 6.3.
#[test]
fn a_stored_matrix_is_as_typed() {
	for (matrix, rows) in [
		(
			"[[1,2,k][2,4,6]]",
			&[("rref(M)", "[[1,2,0][0,0,1]]"), ("rref(M)|k=3", "[[1,2,3][0,0,0]]")][..],
		),
		(
			"[[k,1][1,k]]",
			&[
				("rref(M)", "[[1,0][0,1]]"),
				("rref(M)|k=1", "[[1,1][0,0]]"),
				("ref(M)|k=1", "[[1,1][0,0]]"),
				("M^−1|k=1", "Error 890"),
				("M^(−1)|k=2", "[[2/3,−1/3][−1/3,2/3]]"),
				("simult(M,[[1][1]])|k=1", "Error 890"),
				("simult(M,[[1][1]])|k=2", "[[1/3][1/3]]"),
				("det(M)|k=0", "−1"),
				("det(M)|k=0.", "−1."),
				("det(M)|k=1", "0"),
				("(det(M)|k=0)+1", "0"),
				("det(2*M)|k=0", "−4"),
				("rowNorm(M)|k=0", "1"),
				("norm(M)+w|k=0", "w+√(2)"),
				("charPoly(M,t)|k=0", "t^2-1"),
				("abs(M)|k=−2", "[[2,1][1,2]]"),
				("rref(M)|k=x and x=1", "[[1,1][0,0]]"),
			],
		),
		("[[k,x][1,1]]", &[("rref(M)|k=x", "[[1,1][0,0]]")]),
		(
			"[[cos(t),−sin(t)][sin(t),cos(t)]]",
			&[("det(M)|t=π/2", "1"), ("M|t=0", "[[1,0][0,1]]")],
		),
		("[[6*x,−3][−3,6*y]]", &[("det(M)|x=0 and y=0", "−9")]),
		("[[x,1,0][1,y,1][0,1,z]]", &[("det(M)|x=0 and y=0 and z=0", "0")]),
		("[[x]]", &[("det(M)|x=0", "0"), ("M^−1|x=0", "Error 890")]),
		(
			"[[x,1,0,0,0][1,x,1,0,0][0,1,x,1,0][0,0,1,x,1][0,0,0,1,x]]",
			&[("det(M)|x=0", "0"), ("det(M)|x=1", "0"), ("colNorm(M)|x=0", "2")],
		),
		(
			"[[y,2,sin(1)][2,3,2][sin(1),1/2,2]]",
			&[
				("det(M)", "5*y-3*(sin(1))^2+5*sin(1)-8"),
				("abs(M)", "[[abs(y),2,sin(1)][2,3,2][sin(1),1/2,2]]"),
			],
		),
	] {
		let (typed, stored) = (matrix, format!("m:={matrix}"));
		let done = (stored.as_str(), typed);
		for name in ["m", typed] {
			let entries: Vec<_> = rows.iter().map(|(e, want)| (e.replace('M', name), *want)).collect();
			let mut all = vec![done];
			all.extend(entries.iter().map(|(e, want)| (e.as_str(), *want)));
			auto(&all);
		}
	}
	auto(&[
		("m:=[[k,1][1,k]]", "[[k,1][1,k]]"),
		("k:=1", "1"),
		("rref(m)", "[[1,1][0,0]]"),
		("m^−1", "Error 890"),
		("k:=0", "0"),
		("det(m)", "−1"),
		("DelVar k", "Done"),
		("ma(k):=[[k,1][1,k]]", "Done"),
		("rref(ma(1))", "[[1,1][0,0]]"),
		("ma(1)^−1", "Error 890"),
		("det(ma(0))", "−1"),
		("abs(ma(−2))", "[[2,1][1,2]]"),
		("abs(ma(y))", "[[abs(y),1][1,abs(y)]]"),
		("rref(ma(a))|a=1", "[[1,1][0,0]]"),
	]);
}

/// A formula with a name whose value is 0: abs() of one ends Giac 1.9 and 2.0.
#[test]
fn a_stored_formula_with_a_zero_in_it() {
	auto(&[
		("f:=2*x*z", "2*x*z"),
		("abs(f)+y|x=0", "y"),
		("abs(f)+y|x=0.", "y"),
		("abs(f)+y|x=1/10^20 and z=1", "y+1/50000000000000000000"),
		("x:=0", "0"),
		("abs(f)+y", "y"),
		("solve(abs(f)=y,y)", "y=0"),
	]);
}

/// A row as the second factor: a matrix, not a list to the engine.
#[test]
fn a_column_times_a_row() {
	auto(&[
		("[[x][y]]*[[a,b]]", "[[a*x,b*x][a*y,b*y]]"),
		("[[1][2]]*[[a,b]]", "[[a,b][2*a,2*b]]"),
		("[[x][y]]*[[1,2]]", "[[x,2*x][y,2*y]]"),
		("[[x][y]]*[[a]]", "[[a*x][a*y]]"),
		("[[a]]*[[x,y]]", "[[a*x,a*y]]"),
		("[[a,b]]ᵀ*[[x,y]]", "[[a*x,a*y][b*x,b*y]]"),
		(
			"[[x,y][1,u]]*[[a][4]]*[[b,3]]",
			"[[(a*x+4*y)*b,3*(a*x+4*y)][(4*u+a)*b,3*(4*u+a)]]",
		),
		("[[√(2)][1]]*[[√(3),ln(2)]]", "[[√(6),√(2)*ln(2)][√(3),ln(2)]]"),
		("[[1][2.]]*[[3,4]]", "[[3,4][6.,8.]]"),
		("p:=[[x][y]]", "[[x][y]]"),
		("q:=[[a,b]]", "[[a,b]]"),
		("p*q", "[[a*x,b*x][a*y,b*y]]"),
		("q*p", "[[a*x+b*y]]"),
		("p*[[1,2,3]]", "[[x,2*x,3*x][y,2*y,3*y]]"),
		("p*p", "Error 230"),
		("trace([[y]])", "y"),
	]);
}

/// With the counter in the matrix. The sum of a norm ended Giac up to 2.0.
#[test]
fn matrix_functions_with_a_counter() {
	auto(&[
		("Σ(norm([x,3]),x,2,4)", "√(13)+3*√(2)+5"),
		("Σ(norm([x,a]),x,2,4)", "√(a^2+4)+√(a^2+9)+√(a^2+16)"),
		("Σ(norm(x*[1,2]),x,1,3)", "6*√(5)"),
		("Σ(norm([[x,1][2,x]]),x,1,3)", "√(23)+√(13)+√(7)"),
		("Σ(norm([x,3]),x,1,n)", "Σ(√(x^2+9),x,1,n)"),
		("approx(Σ(norm([x,3]),x,1,1200))", "720631."),
		("Π(norm([x,3]),x,2,4)", "15*√(26)"),
		("Σ(det([[x,1][3,x]]),x,2,4)", "20"),
		("seq(norm([x,3]),x,2,4)", "{√(13),3*√(2),5}"),
		("seq(trace([[x,a][1,x]]),x,2,4)", "{4,6,8}"),
		("seq(colNorm([[x,3][1,2]]),x,2,4)", "{5,5,5}"),
		("m:=[x,3]", "[[x,3]]"),
		("Σ(norm(m),x,2,4)", "√(13)+3*√(2)+5"),
		("seq(norm(m),x,2,4)", "{√(13),3*√(2),5}"),
		("list▶mat(seq(norm(m),x,2,4),3)", "[[√(13),3*√(2),5]]"),
	]);
}

#[test]
fn a_factor_of_both_sides_is_divided_out() {
	session(
		&DisplaySettings::default(),
		&[
			("solve(m*g*h=1/2*m*v^2,h)", "h=v^2/(2*g)"),
			("solve(a*x=a,x)", "x=1"),
			("solve(a=2*a*x,x)", "x=1/2"),
			("solve(a^2*x=a,x)", "x=1/a"),
			("solve(a^2*x=a^3,x)", "x=a"),
			("solve((a+b)*x=2*a+2*b,x)", "x=2"),
			("solve(a*ℯ^(x)=2*a,x)", "x=ln(2)"),
			("solve(a*sin(x)=a/2,x)|0≤x≤3", "x=π/6 or x=5*π/6"),
			("solve(q*v*b=m*v^2/r,r)", "r=m*v/(b*q)"),
			// The factor of a product that is 0, and of an equation with x on both sides, stays.
			("solve(a*x=0,x)", "x=0 or a=0"),
			("solve(a*x-a=0,x)", "x=1 or a=0"),
			("solve(a*(x-1)=2*a*(x+3),x)", "x=−7 or a=0"),
			("solve(k*x=k*x^2,x)", "x=0 or x=1 or k=0"),
			("solve(q*v*b=m*v^2/r,v)", "v=0 or v=b*q*r/m"),
			("solve((a-1)*x=0,x)", "x=0 or a=1"),
			("solve(a^2*x=0,x)", "x=0 or a=0"),
			// Parts that never hold.
			("solve((a^2+1)*x=2*(a^2+1),x)", "x=2"),
			("solve((a^2+1)*x=0,x)", "x=0"),
			("solve((a^2+b^2+1)*x=0,x)", "x=0"),
			("solve(a*sin(x)=0,x)|a>0 and 0<x<9", "x=π or x=2*π"),
			(
				"solve({a*cos(x)=0,a*sin(x)=y},{x,y})|a>0 and 0<x<2",
				"x=π/2 and y=a and a>0",
			),
		],
	);
}

#[test]
fn ranges_that_meet_are_one() {
	session(
		&DisplaySettings::default(),
		&[
			("h(t):=piecewise(t^2,t<2,4*t-4,t≥2)", "Done"),
			("solve(h(t)>1,t)", "t<−1 or t>1"),
			("solve(h(t)≥1,t)", "t≤−1 or t≥1"),
			("k(t):=when(t>2,t-1,3-t)", "Done"),
			("solve(k(t)<2,t)", "1<t<3"),
			("p(x):=piecewise(x,x<0,0,x=0,−x,x>0)", "Done"),
			("solve(p(x)≥−1,x)", "−1≤x≤1"),
			// No side has a value at 1.
			("q(x):=piecewise(x,x<1,x,x>1)", "Done"),
			("solve(q(x)<3,x)", "x<1 or 1<x<3"),
			("solve(x^2=1,x)", "x=−1 or x=1"),
		],
	);
}
