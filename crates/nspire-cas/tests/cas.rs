//! The `Cas` API end to end: sessions of entries with the display TI shows, written for this crate (no reference
//! guide text). Tests that need Giac print a message and pass when `giac` is not installed.

use nspire_cas::{Cas, CasError, Definition, GiacCas, locate_giac};
use nspire_math::format::{AngleMode, Base, CalculationMode, ComplexFormat, DisplaySettings, UnitSystem};
use nspire_math::{MathNode, Notation, PrintOptions, parse, to_linear_with};
use num_bigint::BigUint;
use std::time::{Duration, Instant};

fn plain(n: &MathNode) -> String {
	to_linear_with(
		n,
		&PrintOptions {
			notation: Notation::Plain,
			explicit_fractions: true,
		},
	)
}

/// What the history shows for an entry: the display, or the error text.
fn show(cas: &mut GiacCas, s: &DisplaySettings, input: &str) -> String {
	let entry = parse(input).unwrap_or_else(|e| panic!("{input:?} does not parse: {e}"));
	match cas.evaluate(&entry, s) {
		Ok(o) => plain(&o.display),
		Err(e) => e.display(),
	}
}

/// An engine that has time enough on a busy machine, where the default limit answers Break.
fn engine() -> GiacCas {
	let mut cas = GiacCas::new();
	cas.set_timeout(Duration::from_secs(300));
	cas
}

/// Run entries in one session and compare each display with TI's (written in the same plain notation). Without
/// Giac it only says it was skipped.
fn session(s: &DisplaySettings, rows: &[(&str, &str)]) {
	if !giac() {
		return;
	}
	let mut cas = engine();
	let mut failures = Vec::new();
	for (input, want) in rows {
		let got = show(&mut cas, s, input);
		let want = if want.starts_with("Error:") {
			(*want).to_owned()
		} else {
			parse(want).map(|n| plain(&n)).unwrap_or_else(|_| (*want).to_owned())
		};
		if got != want {
			failures.push(format!("{input}: got {got}, want {want}"));
		}
	}
	assert!(failures.is_empty(), "{failures:#?}");
}

fn giac() -> bool {
	let found = locate_giac().is_some();
	if !found {
		eprintln!("skipped: giac is not installed");
	}
	found
}

fn degrees() -> DisplaySettings {
	DisplaySettings {
		angle: AngleMode::Degree,
		..DisplaySettings::default()
	}
}

#[test]
fn numeric_entries_need_no_engine() {
	// No engine at all: the fast path and our own commands still answer.
	let mut cas = GiacCas::with_program(None);
	let s = DisplaySettings::default();
	assert_eq!(show(&mut cas, &s, "2+3*4"), "14");
	assert_eq!(show(&mut cas, &s, "1/3+1/6"), "1/2");
	assert_eq!(show(&mut cas, &s, "{1,2,3}*2"), "{2,4,6}");
	assert_eq!(show(&mut cas, &s, "normCdf(-1,1)"), "0.682689");
	assert_eq!(show(&mut cas, &s, "tvmPmt(36,6,15000,0,12,12)"), "-456.329");
	assert_eq!(show(&mut cas, &s, "dbd(1.0120,3.0120)"), "60");
	assert_eq!(show(&mut cas, &s, "√(-4)"), "Error: Non-real result");
	assert!(!cas.engine_running());
	// Symbolic work reports the missing engine instead of guessing.
	let e = cas.evaluate(&parse("factor(x^2-1)").expect("parses"), &s);
	assert!(matches!(e, Err(CasError::Engine(_))), "{e:?}");
}

#[test]
fn ans_can_be_replaced() {
	// Each Calculator brings its own Ans to the problem's shared engine.
	let mut cas = GiacCas::with_program(None);
	let s = DisplaySettings::default();
	assert_eq!(show(&mut cas, &s, "2+3"), "5");
	cas.set_ans(Some(parse("10").expect("parses")));
	assert_eq!(show(&mut cas, &s, "Ans+1"), "11");
	cas.set_ans(None);
	assert_eq!(show(&mut cas, &s, "Ans"), "Error: Undefined Ans");
}

#[test]
fn strings_never_spell_out_engine_names() {
	// The property test once got "list[tZx]s""q": Giac's + joins a string with anything, engine names included.
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("{x}.+\"s\"\"q\"", "Error: Invalid Data type"),
			("x-\"a\"", "Error: Invalid Data type"),
			("string(x)+y", "Error: Invalid Data type"),
			("x&\"a\"", "Error: Invalid Data type"),
			("string(x)&y", "Error: Invalid Data type"),
			("\"hi\"→s", "\"hi\""),
			("s&\"a\"", "\"hia\""),
			("string(x)&\"a\"", "\"xa\""),
			("s+x", "Error: Invalid Data type"),
			("x+y|y=\"a\"", "Error: Invalid Data type"),
			("{x}&{1}", "{x,1}"),
			// The prefix typed by the user comes back.
			("\"tZq\"→t", "\"tZq\""),
			("t&\"a\"", "\"tZqa\""),
		],
	);
}

#[test]
fn angles_outside_a_polar_vector_are_refused() {
	// These once recursed until the stack overflowed (the evaluator handed them back to itself).
	let mut cas = GiacCas::with_program(None);
	let s = DisplaySettings::default();
	for input in ["[[1,∠2][1,∠2]]", "[[∠1,2]]", "[[[[1][1]],∠2][[[1][1]],∠2]]"] {
		assert_eq!(show(&mut cas, &s, input), "Error: Invalid vector syntax", "{input}");
	}
}

#[test]
fn algebra_in_ti_forms() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("solve(x^2=9,x)", "x=-3 or x=3"),
			("solve(x^2=-4,x)", "false"),
			("factor(x^2-5*x+6)", "(x-3)*(x-2)"),
			("expand((x+2)^2)", "x^2+4*x+4"),
			("expand((x+3/2)^2)", "x^2+3*x+9/4"),
			("expand((x+1.5)^2)", "x^2+3.*x+2.25"),
			("expand((a+b)/2)", "a/2+b/2"),
			("d(x^4,x)", "4*x^3"),
			("∫(2*x,x)", "x^2"),
			("∫(x,x,0,2)", "2"),
			("limit(sin(x)/x,x,0)", "1"),
			("x+x+y", "2*x+y"),
			("√(8)", "2*√(2)"),
			("π/6+π/3", "π/2"),
			("@e^0", "1"),
			("x^2|x=3", "9"),
			("d(x^3,x,2)|x=1", "6"),
			("solve(x^2=1,x)|x>0", "x=1"),
		],
	);
}

#[test]
fn definitions_and_answers() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("Define f(x)=x^2+1", "Done"),
			("f(3)", "10"),
			("f(a)", "a^2+1"),
			("5→b", "5"),
			("B*2", "10"),
			("Ans+1", "11"),
			("{3,1,2}→l", "{3,1,2}"),
			("l[2]", "1"),
			("SortA l", "Done"),
			("l", "{1,2,3}"),
			("DelVar b", "Done"),
			("b+1", "b+1"),
			("g(x):=2*x", "Done"),
			("g(f(1))", "4"),
		],
	);
}

#[test]
fn modes_change_results() {
	if !giac() {
		return;
	}
	session(
		&degrees(),
		&[("sin(30)", "1/2"), ("cos((π/3)@r)", "1/2"), ("sin⁻¹(1)", "90")],
	);
	let grads = DisplaySettings {
		angle: AngleMode::Gradian,
		..DisplaySettings::default()
	};
	session(&grads, &[("cos(100)", "0"), ("tan⁻¹(1)", "50")]);
	let approx = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	session(&approx, &[("1/3", "0.333333"), ("√(2)", "1.41421")]);
	let rect = DisplaySettings {
		complex: ComplexFormat::Rectangular,
		..DisplaySettings::default()
	};
	session(&rect, &[("√(-4)", "2*@i"), ("(1+@i)^2", "2*@i"), ("ln(-1)", "π*@i")]);
	let hex = DisplaySettings {
		base: Base::Hex,
		..DisplaySettings::default()
	};
	session(
		&hex,
		&[("0hF0 and 0h3C", "0h30"), ("0hF0 xor 0hFF", "0hF"), ("255", "0hFF")],
	);
}

#[test]
fn ti_errors() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("ln(-2)", "Error: Non-real result"),
			("{1,2}+{1,2,3}", "Error: Dimension mismatch"),
			("Ans", "Error: Undefined Ans"),
			("normCdf(0,1,0,-1)", "Error: Domain error"),
			("#\"1x\"", "Error: Indirection string is not a valid variable name"),
		],
	);
}

#[test]
fn own_commands_through_the_api() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("binomPdf(4,0.5,2)", "0.375"),
			("invNorm(0.5)", "0."),
			("eff(12,4)", "12.5509"),
			("256▶Base16", "0h100"),
			("0b1010▶Base10", "10"),
			("shift(0b1011,1)", "22"),
			("rotate({1,2,3})", "{3,1,2}"),
			("countIf({1,5,7,2},?>3)", "2"),
			("frequency({1,2,3,4,5},{2,4})", "{2,2,1}"),
			("delVoid({1,_,2})", "{1,2}"),
			("tmpCnv(10*_°C,_°F)", "50.*_°F"),
			("2*_km▶_m", "2000.*_m"),
			("(1.25°)▶DMS", "1°15'"),
			("sign(0)", "±1"),
			("expr(\"2+3\")", "5"),
			("seqn(u(n-1)*2,{1},4)", "{1,2,4,8}"),
		],
	);
}

#[test]
fn statistics_write_stat_variables() {
	if !giac() {
		return;
	}
	let s = DisplaySettings::default();
	session(
		&s,
		&[
			("LinRegMx {1,2,3,4},{3,5,7,9}", "Done"),
			("stat.m", "2."),
			("stat.b", "1."),
			("stat.r", "1."),
			("stat.Resid", "{0.,0.,0.,0.}"),
			("OneVar {2,4,4,4,5,5,7,9}", "Done"),
			("stat.n", "8."),
			("stat.MedianX", "4.5"),
			("stat.σx", "2."),
			("LinRegMx {1,2,3,4},{2,_,6,8}", "Done"),
			("stat.XReg", "{1.,_,3.,4.}"),
		],
	);
	let mut cas = engine();
	cas.evaluate(&parse("TwoVar {1,2,3},{2,4,7}").expect("parses"), &s)
		.expect("TwoVar");
	let Some(Definition::Value(MathNode::Matrix(rows))) = cas.definition("stat.results") else {
		panic!("stat.results is a matrix");
	};
	assert_eq!(rows[0][1], MathNode::Str("Two-Variable Statistics".into()));
}

#[test]
fn locked_variables_as_in_ti() {
	let locked = "Error: Variable is locked.";
	session(
		&DisplaySettings::default(),
		&[
			("a:=5", "5"),
			("b:=6", "6"),
			("aa:=7", "7"),
			("é:=8", "8"),
			("f(x):=x+1", "Done"),
			("Lock a", "Done"),
			("6→a", locked),
			("Define a=6", locked),
			("(a+1)|a=1", "2"),
			("a", "5"),
			// What is not locked goes.
			("DelVar b,a,aa", locked),
			("{b,a,aa}", "{b,5,aa}"),
			// ClearAZ takes functions along, and no letter but a to z.
			("b:=6", "6"),
			("ClearAZ", locked),
			("{b,a,é,f(1)}", "{b,5,8,f(1)}"),
			("UnLock a", "Done"),
			("ClearAZ", "Done"),
			("a", "a"),
			("UnLock a,xx.", "Done"),
			("OneVar {1,2,3}", "Done"),
			("Lock stat.", "Error: System variable cannot be locked."),
			("UnLock stat.n", "Error: System variable cannot be locked."),
		],
	);
}

/// A name that ends in a point stands for each variable of the group.
#[test]
fn groups_of_variables_as_in_ti() {
	let locked = "Error: Variable is locked.";
	session(
		&DisplaySettings::default(),
		&[
			("OneVar {1,2,3}", "Done"),
			("CopyVar stat.,ab.", "Done"),
			("ab.Σx", "6."),
			("ab.zz:=5", "5"),
			("OneVar {1,2,3,4}", "Done"),
			("CopyVar Stat.,Ab.", "Done"),
			("ab.n", "4."),
			("ab.zz", "5"),
			("Lock ab.n", "Done"),
			("CopyVar stat.,ab.", locked),
			// What is not locked goes.
			("DelVar ab.", locked),
			("ab.zz", "ab.zz"),
			("ab.n", "4."),
			("UnLock ab.", "Done"),
			("DelVar ab.", "Done"),
			("ab.n", "ab.n"),
			("CopyVar xx.,yy.", "Error: Variable is not defined"),
			("CopyVar stat.,q", "Error: Argument mismatch"),
			("CopyVar stat.n,ef.m", "Done"),
			("Lock ef.", "Done"),
			("ef.m:=3", locked),
			("UnLock ef.", "Done"),
			("ef.m:=3", "3"),
			("DelVar nothere.", "Done"),
		],
	);
}

#[test]
fn deviations_of_a_list_in_a_variable() {
	session(
		&DisplaySettings::default(),
		&[
			("xs:={1,2,4}", "{1,2,4}"),
			("stDevSamp(xs)", "√(21)/3"),
			("varSamp(xs)", "7/3"),
			("stDevPop(xs)", "√(14)/3"),
			("varPop(xs)", "14/9"),
			("varPop(seq(n,n,1,5))", "2"),
			("ys:={1.,2,4}", "{1.,2,4}"),
			("stDevSamp(ys)", "1.52753"),
			("a:=2", "2"),
			("varSamp({a,3})", "1/2"),
		],
	);
}

#[test]
fn locals_shadow_and_restore() {
	if !giac() {
		return;
	}
	let s = DisplaySettings::default();
	let mut cas = engine();
	cas.define("a", Definition::Value(MathNode::int(2)), &s)
		.expect("define");
	let entry = parse("a*x").expect("parses");
	let out = cas
		.evaluate_with_locals(&entry, &s, &[("a".into(), MathNode::int(5))])
		.expect("evaluates");
	assert_eq!(plain(&out.display), "5*x");
	assert_eq!(cas.definition("A"), Some(&Definition::Value(MathNode::int(2))));
	let out = cas
		.evaluate_with_locals(&entry, &s, &[("x".into(), MathNode::int(3))])
		.expect("evaluates");
	assert_eq!(plain(&out.display), "6");
	assert_eq!(cas.definition("x"), None);
}

#[test]
fn programs_are_left_to_the_interpreter() {
	if !giac() {
		return;
	}
	let s = DisplaySettings::default();
	let mut cas = engine();
	let def = parse("Define p(x)=Prgm\nDisp x\nEndPrgm").expect("parses");
	cas.evaluate(&def, &s).expect("defines");
	assert!(matches!(cas.definition("p"), Some(Definition::Program { .. })));
	let e = cas.evaluate(&parse("p(1)+1").expect("parses"), &s);
	assert_eq!(e.map_err(|e| e.code()), Err(580));
}

#[test]
fn break_timeout_and_crash_recover_with_definitions() {
	if !giac() {
		return;
	}
	let s = DisplaySettings::default();
	let mut cas = engine();
	session_step(&mut cas, &s, "Define h(x)=3*x", "Done");
	session_step(&mut cas, &s, "k:=7", "7");
	// Break from another thread stops a long evaluation quickly.
	let brk = cas.break_handle();
	let t = std::thread::spawn(move || {
		std::thread::sleep(Duration::from_millis(300));
		brk.trigger();
	});
	let start = Instant::now();
	let slow = parse("nInt(nInt(nInt(h(x)/√(x^2-y^2),y,-x,x),x,0,z),z,0,1)").expect("parses");
	let r = cas.evaluate(&slow, &s);
	let _ = t.join();
	assert_eq!(r.map_err(|e| e.code()), Err(180));
	assert!(start.elapsed() < Duration::from_secs(10));
	// The restarted engine has the definitions again.
	session_step(&mut cas, &s, "h(k)+y", "y+21");
	// A timeout behaves the same way.
	cas.set_timeout(Duration::from_millis(300));
	assert_eq!(cas.evaluate(&slow, &s), Err(CasError::Timeout));
	cas.set_timeout(Duration::from_secs(30));
	session_step(&mut cas, &s, "h(y)", "3*y");
	cas.reset();
	session_step(&mut cas, &s, "k", "k");
	// Break reaches a definition too (a program's store): it was taken as a value Giac cannot hold.
	cas.break_handle().trigger();
	let r = cas.define("k", Definition::Value(parse("7").expect("parses")), &s);
	assert_eq!(r.map_err(|e| e.code()), Err(180));
}

#[test]
fn an_engine_that_never_starts_obeys_the_time_limit_and_break() {
	let s = DisplaySettings::default();
	// tail reads on and prints at the end of its input: an engine that never answers.
	let mut cas = GiacCas::with_program(Some("tail".into()));
	let entry = parse("factor(x^2-1)").expect("parses");
	cas.set_timeout(Duration::from_millis(300));
	let start = Instant::now();
	assert_eq!(cas.evaluate(&entry, &s), Err(CasError::Timeout));
	assert!(start.elapsed() < Duration::from_secs(5));
	cas.set_timeout(Duration::from_secs(30));
	let brk = cas.break_handle();
	let t = std::thread::spawn(move || {
		std::thread::sleep(Duration::from_millis(300));
		brk.trigger();
	});
	let start = Instant::now();
	assert_eq!(cas.evaluate(&entry, &s).map_err(|e| e.code()), Err(180));
	assert!(start.elapsed() < Duration::from_secs(5));
	let _ = t.join();
}

fn session_step(cas: &mut GiacCas, s: &DisplaySettings, input: &str, want: &str) {
	let want = parse(want).map(|n| plain(&n)).unwrap_or_else(|_| want.to_owned());
	assert_eq!(show(cas, s, input), want, "{input}");
}

#[test]
fn forms_confirmed_by_the_oracle() {
	if !giac() {
		return;
	}
	// Each row was entered in TI-Nspire CX CAS Student Software 6.3; these are its displays.
	session(
		&DisplaySettings::default(),
		&[
			// Bounds on one variable merge; a lower and an upper bound read as one chain.
			("x≥3 or x≥4", "x≥3"),
			("x≥3 and x≤4", "3≤x≤4"),
			("x>3 and x≥3", "x>3"),
			("x<3 or x≤3", "x≤3"),
			("(log(x,10))▶ln", "ln(x)/(ln(10))"),
			("log(10,3)-log(5,5)▶logbase(5)", "log(10/3,5)/(log(3,5))"),
			("taylor(@e^(√(x)),x,2)", "taylor(@e^(√(x)),x,2,0)"),
			// TI's own order of factors and terms.
			("r*cos(θ)", "cos(θ)*r"),
			("b*sin(a)", "sin(a)*b"),
			("sin(x)*@e^x", "@e^x*sin(x)"),
			("cos(x)+√(3)", "cos(x)+√(3)"),
			("x+y^2", "x+y^2"),
			("sin(y)+cos(x)", "cos(x)+sin(y)"),
			("x*y+x^2", "x^2+x*y"),
			("mid({9,8,7,6},1,0)", "{}"),
			// Arbitrary constants are numbered on through the problem.
			("deSolve(y''+2*y'+y=x^2,x,y)", "y=(@c1*x+@c2)*@e^(-x)+x^2-4*x+6"),
			("deSolve(y'=x*y,x,y)", "y=@c3*@e^(x^2/2)"),
			("solve(sin(x)=0,x)", "x=@n1*π"),
			// Lock of an undefined name is accepted and locks nothing.
			("Lock a", "Done"),
			("a:=2", "2"),
			("Lock a", "Done"),
			("a:=75", "Error: Variable is locked."),
			("ln({-3,1.2,5})", "Error: Non-real result"),
		],
	);
}

/// deSolve of a separable equation in TI's forms, the constants numbered on (TI 6.3 session X, in its order).
#[test]
fn separable_equations_in_ti_forms() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("deSolve(y'=x/y,x,y)", "y^2=x^2+@c1"),
			("deSolve(y'=x*y,x,y)", "y=@c2*@e^(x^2/2)"),
			("deSolve(y'=y^2,x,y)", "y=−1/(x+@c3)"),
			("deSolve(y'=x^2/y^2,x,y)", "y=(x^3+@c4)^(1/3)"),
			("deSolve(y'=(cos(y))^2*x,x,y)", "tan(y)=x^2/2+@c5"),
			("deSolve(y'=x*@e^(−y),x,y)", "@e^y=x^2/2+@c6"),
			("deSolve(y'=−x/y,x,y)", "y^2=@c7-x^2"),
			("deSolve(y'=y*(1-y),x,y)", "y=@e^x/(@e^x+@c8)"),
			("deSolve(y'=sin(x)/(cos(y)),x,y)", "sin(y)=@c9-cos(x)"),
			("deSolve(y'=(x+1)/y^2,x,y)", "y=2^(2/3)*(3*x^2+6*x+2*@c10)^(1/3)/2"),
			("deSolve(y'=x/(y+1),x,y)", "y^2/2+y=x^2/2+@c11"),
			("deSolve(y'=y/x,x,y)", "y=@c12*x"),
			("deSolve(y'=1/y,x,y)", "y^2=2*x+@c13"),
			("deSolve(y'=x*y^2,x,y)", "y=−2/(x^2+2*@c14)"),
		],
	);
}

/// Conditions joined by `and` keep each `≠` (the engine takes x≠−3 as true), and a solve() among them has the
/// others solved for its variable (TI 6.3 session W).
#[test]
fn conditions_with_unequal_and_solve() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("2*x-1≤1 and solve(x^2≠9,x)", "x≠−3 and x≤1"),
			("x≠−3 and x≠3 and x≤1", "x≠−3 and x≤1"),
			("x≠2 and x>5", "x>5"),
			("x≠2 or x>5", "x≠2 or x>5"),
			("3≠4 and 2<3", "true"),
		],
	);
}

/// Answers that Giac 2.0 and 2.1 give in different forms or orders; each must come out in TI's form whatever the
/// engine's version (reference guide: ▶exp, QR of a singular matrix and of a symbolic one).
#[test]
fn answers_in_ti_form_on_every_giac_version() {
	session(
		&DisplaySettings::default(),
		&[
			("2*sinh(x)▶exp", "@e^x-@e^(-x)"),
			("[[1,2,3][4,5,6][7,8,9.]]→m1", "[[1,2,3][4,5,6][7,8,9.]]"),
			("QR m1,qm,rm", "Done"),
			(
				"qm",
				"[[0.123091,0.904534,0.408248][0.492366,0.301511,-0.816497][0.86164,-0.301511,0.408248]]",
			),
			("rm", "[[8.12404,9.60114,11.0782][0.,0.904534,1.80907][0.,0.,0.]]"),
			("[[m,n][o,p]]→m1", "[[m,n][o,p]]"),
			("QR m1,qm,rm", "Done"),
			("qm[1,1]", "m/(√(m^2+o^2))"),
			("rm[1,1]", "√(m^2+o^2)"),
			("rm[2,1]", "0"),
		],
	);
}

/// expand splits a rational function into partial fractions: over the rationals in every variable without one
/// (x^2-2 stays whole), at the real roots in the given variable with the rest factored (reference guide).
#[test]
fn expand_rational_functions_as_ti() {
	session(
		&DisplaySettings::default(),
		&[
			("expand((x^3+x^2-2)/(x^2-2))", "(2*x)/(x^2-2)+x+1"),
			("expand(Ans,x)", "1/(x-√(2))+1/(x+√(2))+x+1"),
			(
				"expand((x^2-x+y^2-y)/(x^2*y^2-x^2*y-x*y^2+x*y))",
				"1/(x-1)-1/x+1/(y-1)-1/y",
			),
			(
				"expand((x^2-x+y^2-y)/(x^2*y^2-x^2*y-x*y^2+x*y),y)",
				"1/(y-1)-1/y+1/(x*(x-1))",
			),
			("expand(Ans,x)", "1/(x-1)-1/x+1/(y*(y-1))"),
			("expand((taylor(x/(x*(x-1)),x,4))/x,x)", "-x^3-x^2-x-1/x-1"),
			("expand((x+y+1)^2)", "x^2+2*x*y+2*x+y^2+2*y+1"),
		],
	);
}

/// A function deleted and defined again, by hand or by the next regression.
#[test]
fn a_function_defined_again_after_delvar_works() {
	session(
		&DisplaySettings::default(),
		&[
			("f(x):=x^2+1", "Done"),
			("DelVar f", "Done"),
			("f(x):=x^2+1", "Done"),
			("f(3)+a", "a+10"),
			("g(x,y):=x+y", "Done"),
			("DelVar g", "Done"),
			("g(x,y):=x-y", "Done"),
			("g(a,3)", "a-3"),
			("h():=a+5", "Done"),
			("DelVar h", "Done"),
			("h():=a+6", "Done"),
			("h()", "a+6"),
			("LinRegMx {1,2,3},{2,4,6}", "Done"),
			(
				"QuadReg {1,1},{2,2}",
				"Error: Dimension Error. Not enough elements in the lists",
			),
			("LinRegMx {1,2,3},{2,4,6}", "Done"),
			("stat.RegEqn(4)", "8."),
			("stat.RegEqn(4)+a", "a+8."),
		],
	);
}

/// A function follows the names in its body when they change later, in the engine as in our own evaluator.
#[test]
fn a_function_follows_the_names_in_its_body() {
	session(
		&DisplaySettings::default(),
		&[
			("a:=3", "3"),
			("q(x):=a*x^2-6*x", "Done"),
			("a:=5", "5"),
			("solve(q(x)=0,x)", "x=0 or x=6/5"),
			("factor(q(x))", "x*(5*x-6)"),
			("nSolve(q(x)=0,x,0.5,9)", "1.2"),
			("DelVar a", "Done"),
			("polyCoeffs(q(x),x)", "{a,−6,0}"),
			("f(x):=x^2", "Done"),
			("g(x):=f(x)+1", "Done"),
			("f(x):=x^3", "Done"),
			("expand(g(x))", "x^3+1"),
			("solve(g(x)=28,x)", "x=3"),
			("r(n):=when(n>0,n*r(n-1),1)", "Done"),
			("r(4)+b", "b+24"),
			("r(n):=when(n>0,n+r(n-1),1)", "Done"),
			("r(4)+b", "b+11"),
		],
	);
}

/// Capital and small Greek and accented letters are one name, but `stat.Σx` and `stat.σx` are two (TI 6.3).
#[test]
fn greek_names_fold_as_in_ti() {
	session(
		&DisplaySettings::default(),
		&[
			("σa:=1", "1"),
			("Σa:=2", "2"),
			("σa", "2"),
			("é:=1", "1"),
			("É", "1"),
			("Define g(δ,z)=δ-Δ", "Done"),
			("g(5,2)", "0"),
			("OneVar {1,2,7,4,5}", "Done"),
			("stat.Σx", "19."),
			("stat.σx", "2.13542"),
			("ab.Σy:=3", "3"),
			("ab.σy:=4", "4"),
			("ab.ΣY", "3"),
		],
	);
}

#[test]
fn guide_style_extras() {
	if !giac() {
		return;
	}
	let s = DisplaySettings::default();
	session(
		&s,
		&[
			("fMax(1-(x-a)^2-(x-b)^2,x)", "x=(a+b)/2"),
			("fMax(0.5*x^3-x-2,x)", "x=∞"),
			("fMin(0.5*x^3-x-2,x)|x≥1", "x=1"),
			("nSolve(x^2+5*x-25=9,x)|x<0", "-8.84429"),
			("nSolve(x^2=-1,x)", "\"No solution found\""),
			("dominantTerm(tan(sin(x))-sin(tan(x)),x)", "x^7/30"),
			("exp▶list(solve(x^2-x-2=0,x),x)", "{-1,2}"),
			("polyEval({1,2,3,4},{2,-7})", "{26,-262}"),
			("tangentLine(x^(1/3),x=0)", "x=0"),
			("normalLine(x^2,x,0)", "x=0"),
			("max([[1,-3,7][-4,0,0.3]])", "[1,0,7]"),
			("lcm({1/3,-14,16},{2/15,7,5})", "{2/3,14,80}"),
			(
				"ref([[-2,-2,0,-6][1,-1,9,-9][-5,2,4,-4]])",
				"[[1,-2/5,-4/5,4/5][0,1,4/7,11/7][0,0,1,-62/71]]",
			),
			("x .+[[c,4][5,d]]", "[[x+c,x+4][x+5,x+d]]"),
			(
				"euler(system(-y1+0.1*y1*y2,3*y2-y1*y2),t,{y1,y2},{0,5},{2,5},1)",
				"[[0.,1.,2.,3.,4.,5.][2.,1.,1.,3.,27.,243.][5.,10.,30.,90.,90.,-2070.]]",
			),
			("@e^{1,1.,0.5}", "{@e,2.71828,1.64872}"),
			(
				"amortTbl(1,60,10,5000,,12,12)",
				"[[0,0.,0.,5000.][1,-39.87,-65.46,4934.54]]",
			),
		],
	);
}

#[test]
fn inverse_hyperbolic_functions() {
	if !giac() {
		return;
	}
	// TI keeps sinh⁻¹ and cosh⁻¹ of an exact number, writes csch⁻¹ and sech⁻¹ through them, and gives each list
	// element its own exactness and branch.
	session(
		&DisplaySettings::default(),
		&[
			("sinh⁻¹(3)", "sinh⁻¹(3)"),
			("csch⁻¹(1)", "sinh⁻¹(1)"),
			("sinh⁻¹({0,1.5,2})", "{0,1.19476,sinh⁻¹(2)}"),
			("cosh⁻¹({1,2.5,4})", "{0,1.5668,cosh⁻¹(4)}"),
			("csch⁻¹({2,0.5})", "{sinh⁻¹(1/2),1.44364}"),
			("coth⁻¹({-3,5})", "{(-ln(2))/2,(ln(3/2))/2}"),
			("approx(sinh⁻¹(3))", "1.81845"),
			("sinh⁻¹(3)*2.", "3.63689"),
			("cosh⁻¹(1/2)", "Error: Non-real result"),
		],
	);
	session(
		&DisplaySettings {
			complex: ComplexFormat::Rectangular,
			..DisplaySettings::default()
		},
		&[
			("tanh⁻¹({1,3})", "{undef,(ln(2))/2-π/2*@i}"),
			("sech⁻¹(-2)", "(2*π)/3*@i"),
		],
	);
}

#[test]
fn domain_guesses_and_tolerances() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			// domain: one-sided bounds with ∞, excluded numbers as ≠, one excluded expression as two intervals.
			("domain(1/(x-a),x)", "-∞<x<a or a<x<∞"),
			("domain(x/(x^2-1),x)", "x≠-1 and x≠1"),
			("domain(√(x-2),x)", "2≤x<∞"),
			("domain(ln(x+1)+√(3-x),x)", "-1<x≤3"),
			("domain(x^2,x)", "-∞<x<∞"),
			// A variable given as v=guess asks for a numeric search.
			("solve(x^2+y^2=4 and y=x^3,{x=1,y})", "x=1.17422 and y=1.61901"),
			("zeros({x^2+y^2-4,y-x^3},{x=1,y})", "[1.17422,1.61901]"),
			("solve(x^3=x+1,x=1)", "x=1.32472"),
			// det sets elements under the tolerance to 0 when the matrix has a decimal; a 0 after that is exact.
			("det([[1.E15,1][0,1]],0.1)", "1.E15"),
			("det([[1.E15,1][0,1]])", "0"),
			("g.a:=1", "1"),
			("g.b:=2", "2"),
			("h:=3", "3"),
			("DelVar g.", "Done"),
			("getVarInfo()", "[h,\"NUM\",\"\",0]"),
			("completeSquare(x^4+6*x^2+1,x^2)", "(x^2+3)^2-8"),
			("ifFn({1,\"b\"}>0,{1,2},{3,4},\"none\")", "{1,\"none\"}"),
			("arcLen(g(t),t,0,1)", "∫(√((d(g(t),t))^2+1),t,0,1)"),
			("arcLen({x,2*x},x,0,1)", "{√(2),√(5)}"),
			// Giac 1.9 kept an assumption on the integration variable, and the cubic lost a root.
			("∫(1/x,x,1,2)", "ln(2)"),
			("polyRoots(x^3-6*x^2+11*x-6,x)", "{1,2,3}"),
		],
	);
}

#[test]
fn series_order_eigenvectors_and_platform() {
	if !giac() {
		return;
	}
	// TI's answers to these inputs (oracle sessions of 2026-12-05).
	session(
		&DisplaySettings::default(),
		&[
			// Series in ascending powers, a positive term first, coefficients factored.
			("series(@e^x,x,3)", "1+x+x^2/2+x^3/6"),
			("series(ln(1+x),x,4,0)", "x-x^2/2+x^3/3-x^4/4"),
			("taylor(cos(x),x,4)", "1-x^2/2+x^4/24"),
			("series(√(x),x,2,1)", "1+(x-1)/2-(x-1)^2/8"),
			("series(1/(x*(x+1)),x,2)", "1/x-1+x-x^2"),
			("domain(1/x,x)", "x≠0"),
			("domain(√(x)/(x-4),x)", "x≠4 and 0≤x<∞"),
			("domain(ln(x^2),x)", "x≠0"),
			("domain(√(x^2-1),x)", "-∞<x≤-1 or 1≤x<∞"),
			("sinh⁻¹(x)", "sinh⁻¹(x)"),
			("sinh(sinh⁻¹(3))", "3"),
			("sinh⁻¹(-3)", "-sinh⁻¹(3)"),
			("tanh⁻¹(1/2)", "ln(3)/2"),
			("solve(x^(1/3)=-2,x)", "x=-8"),
			// eigVl in ascending order; eigVc's signs and order follow LAPACK's 2×2 Schur rotation.
			("eigVl([[1,2][3,4]])", "{-0.372281,5.37228}"),
			("eigVc([[1,2][3,4]])", "[[-0.824565,-0.415974][0.565767,-0.909377]]"),
			("eigVc([[-1,2][5,-4]])", "[[0.707107,-0.371391][0.707107,0.928477]]"),
			("eigVl([[1,2][-2,1]])", "Error: Non-real result"),
			("interpolate(1.5,{1,2,3},{2,4,6},{2,2,2})", "3."),
			("interpolate({1.5,2.5},{1,2,3},{1,4,9},{2,4,6})", "{2.25,6.25}"),
			("getPlatform()", "\"dt\""),
			("warnCodes(1/3,w2)", "1/3"),
			("w2", "{}"),
			// TI 6.3 has no comden.
			("comden(1/x+1/y)", "comden(1/x+1/y)"),
		],
	);
}

#[test]
fn undefined_calls_and_expr_in_functions() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			// An undefined function stays a call, whatever its arguments.
			("f(1,2)", "f(1,2)"),
			("f({\"q\"},42)", "f({\"q\"},42)"),
			// expr() in a function reads its text as TI syntax; when() takes only the branch it picks.
			("Define g(s)=expr(s)", "Done"),
			("g(\"1+2\")", "3"),
			("g(\"x^2+x\")+1", "x^2+x+1"),
			("Define r(n)=when(n<1,expr(\"1\"),r(n-1))", "Done"),
			("r(2)", "1"),
			// Endless or doubly recursive: TI's memory error, quickly.
			("r(x)", "Error: Low Memory"),
			("Define fb(n)=when(n<2,expr(\"1\"),fb(n-1)+fb(n-2))", "Done"),
			("fb(40)", "Error: Low Memory"),
			("fb(5)", "8"),
		],
	);
}

/// What TI's software 6.3 answers for the parts of texts, lists and relations, and for arguments that have no parts.
#[test]
fn parts_of_texts_lists_and_relations() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("left(\"abc\",2)", "\"ab\""),
			("right({x,y,z},2)", "{y,z}"),
			("mid(\"abc\",2,9)", "\"bc\""),
			("mid({1,2,3},5)", "{}"),
			("left(5,2)", "Error: Argument error"),
			("right(1,1)", "Error: Argument error"),
			("mid(1,1,1)", "Error: Argument error"),
			("left(true)", "Error: Argument error"),
			("left(√(2),1)", "Error: Argument error"),
			("right([1,2],1)", "Error: Argument error"),
			("left(5,x)", "Error: Domain error"),
			("left(\"abc\",-1)", "Error: Domain error"),
			("mid(\"abc\",0)", "Error: Domain error"),
			("mid(\"abc\",1,1.5)", "Error: Domain error"),
			("mid(\"abc\")", "Error: Too few arguments"),
			// Without a value there is nothing to cut.
			("left(x,2)", "left(x,2)"),
			("right(x+1)+1", "right(x+1)+1"),
			("left(x=y,1)", "x"),
			("right(3<x)", "x"),
			("left(1<2)", "Error: Argument error"),
			("right(solve(2.*x=5,x))", "2.5"),
			("e1:=2*x=5", "2*x=5"),
			("left(e1)", "2*x"),
			("inString(\"abcabc\",\"c\",4)", "6"),
			("inString(\"abc\",\"a\",0)", "0"),
			("inString(1,2)", "inString(1,2)"),
			("inString(\"abc\",x)", "inString(\"abc\",x)"),
			("ord({\"a\",\"b\"})", "{97,98}"),
			("ord(\"\")", "0"),
			("ord(x)", "Error: Argument must be a string"),
			("char(65)", "\"A\""),
			("char(70000)", "Error: Domain error"),
			("char(\"a\")", "Error: Domain error"),
			("dim({a,b})", "2"),
			("dim([[a,b][c,d]])", "{2,2}"),
			("dim(x)", "Error: Invalid Data type"),
			("dim(\"abc\",1)", "Error: Too many arguments"),
			("shift(\"abcd\",x)", "Error: Domain error"),
			("rotate(5.5)", "Error: Invalid Data type"),
			("expr(\"\")", "Done"),
			("expr(5)", "Error: Argument must be a string"),
			("format(2.675,\"f2\")", "\"2.68\""),
			("format(1/3)", "\"0.333333\""),
			("format(5,\"\")", "\"5.\""),
			("format(x,\"f2\")", "Error: Argument must be a decimal number"),
			("format(1.5,2)", "Error: Argument must be a string"),
			("format(1.5,\"f13\")", "Error: Domain error"),
		],
	);
}

/// What TI's software 6.3 answers for elements, truth values and whole numbers in the wrong place.
#[test]
fn arguments_of_the_wrong_type() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("l:={4,5,6}", "{4,5,6}"),
			("m:=[[1,2][3,4]]", "[[1,2][3,4]]"),
			("l[2.]", "5"),
			("l[1.5]", "Error: Dimension"),
			("l[{1,2}]", "Error: Dimension"),
			("l[[1]]", "Error: Invalid Data type"),
			("m[[1]]", "Error: Dimension"),
			("m[{1,2}]", "Error: Dimension"),
			("l[x]", "{4,5,6}[x]"),
			("q[1]+q[k+1]", "q[k+1]+q[1]"),
			("l[x]:=9", "Error: Index out of range"),
			("l[7]:=9", "Error: Dimension"),
			("l[[1]]:=9", "Error: Invalid variable or function name"),
			("m[1]:=[5,6]", "[[5,6]]"),
			("m[2]:=[5,6,7]", "Error: Dimension"),
			("m", "[[5,6][3,4]]"),
			("true+1", "Error: Argument must be an expression"),
			("√(true)", "Error: Argument must be an expression"),
			("true and 5", "Error: Argument must be a Boolean expression or integer"),
			("x and 5", "Error: Argument must be a Boolean expression or integer"),
			("x>1 and 5", "Error: Argument must be a Boolean expression or integer"),
			("x or true", "true"),
			("5 and 3", "1"),
			("{1,2} and {1,3}", "{1,2}"),
			("isPrime(1.5)", "false"),
			("isPrime(\"a\")", "Error: Domain error"),
			("log(2,0)", "undef"),
			("RandSeed 1,2", "Error: Too many arguments"),
			("RandSeed x", "Error: Invalid Data type"),
		],
	);
}

/// A function of a square matrix is the matrix function, not the function of each element.
#[test]
fn functions_of_square_matrices() {
	let rows = [
		("sin([[1,2][3,1]])", "[[-0.647853,0.281526][0.42229,-0.647853]]"),
		("cos([[4,1][1,3]])", "[[-0.268585,0.282137][0.282137,-0.550723]]"),
		("tan([[4,1][1,3]])", "[[7.38371,5.15036][5.15036,2.23335]]"),
		(
			"sin⁻¹([[0.1,0.2][0.3,0.1]])",
			"[[0.103362,0.203163][0.304745,0.103362]]",
		),
		("sinh([[1,2][3,1]])", "[[6.85658,7.24208][10.8631,6.85658]]"),
		("cot([[1,2][3,1]])", "[[1.51132,1.33353][2.00029,1.51132]]"),
		("ln([[4,1][1,3]])", "[[1.34698,0.296075][0.296075,1.05091]]"),
		("log([[4,1][1,3]],2)", "[[1.94329,0.427145][0.427145,1.51614]]"),
		("√([[4,1][1,3]])", "[[1.98158,0.270832][0.270832,1.71075]]"),
		("ℯ^([[1,2][3,1]])", "[[15.8595,12.7576][19.1364,15.8595]]"),
		("2^([[1,2][3,1]])", "[[5.6453,4.31041][6.46562,5.6453]]"),
		("[[2,1][1,2]]^(1/2)", "[[1.36603,0.366025][0.366025,1.36603]]"),
		("[[2,1][1,2]]^(-1)", "[[2/3,-1/3][-1/3,2/3]]"),
		("[[2,1][1,2]]^3.", "[[14,13][13,14]]"),
		("[2]^0", "[[1]]"),
		("[2]^(-2)", "[[1/4]]"),
		("[0]^(-1)", "Error: Singular matrix"),
		("[x+1]^2", "[[(x+1)^2]]"),
		("[𝒊]^2", "[[-1]]"),
		("sin([[0.5]])", "[[0.479426]]"),
		("ln([[1,0][0,0]])", "[[undef,undef][undef,undef]]"),
		("ln([[1,2][3,4]])", "Error: Non-real result"),
		("sin([[a,1][0,1]])", "Error: Invalid Data type"),
		("sin([1,2])", "Error: Dimension error. The matrix must be square"),
		(
			"[[1,2,3][4,5,6]]^2",
			"Error: Dimension error. The matrix must be square",
		),
		("sin([[1,1][0,1]])", "Error: Matrix not diagonalizable"),
		("x^([[2,1][1,2]])", "Error: Domain error"),
		("[[2,1][1,2]]^x", "Error: Invalid Data type"),
		("2/[[1,2][3,4]]", "Error: Invalid Data type"),
	];
	session(&DisplaySettings::default(), &rows);
}

/// A matrix with a determinant that is zero to 14 digits has no inverse.
#[test]
fn singular_matrices() {
	let rows = [
		("[[1,2][2,4]]^(-1)", "Error: Singular matrix"),
		("[[0.1,0.2][0.3,0.6]]^(-1)", "Error: Singular matrix"),
		("[[a,b][2*a,2*b]]^(-1)", "Error: Singular matrix"),
		("[[1.,2][2,4]]^(-2)", "Error: Singular matrix"),
		("[[1.,2][2,4.0000000001]]^(-1)", "[[4.E10,-2.E10][-2.E10,1.E10]]"),
		("simult([[1,2][2,4]],[[1][2]])", "Error: Singular matrix"),
		("simult([[1,2][3,4]],[[1][2]])", "[[0][1/2]]"),
		("det([[0.1,0.2][0.3,0.6]])", "0"),
		("det([[5]])", "5"),
		("det([1,2,3])", "Error: Dimension error. The matrix must be square"),
		("det(5)", "Error: Invalid Data type"),
	];
	session(&DisplaySettings::default(), &rows);
}

/// A function that gives a list or a matrix has an answer for each element, and the variable stays free.
#[test]
fn commands_on_functions_that_give_a_list() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("f(t):={t,t^2}", "Done"),
			("m(t):=[[t,1][1,t]]", "Done"),
			("p(t):=normPdf(t,0,1)", "Done"),
			("expand(f(x+1))", "{x+1,x^2+2*x+1}"),
			("comDenom(1/x+f(x))", "{(x^2+1)/x,(x^3+1)/x}"),
			("expand(m(x)*(x+1))", "[[x^2+x,x+1][x+1,x^2+x]]"),
			("x:=3", "3"),
			("nDerivative(f(x),x=2)", "{1,4}"),
			("∫(f(x),x,0,1)", "{1/2,1/3}"),
			("expand(f(x+1))", "{4,16}"),
			("nDerivative(p(x),x=1)", "-0.241971"),
			("∫(p(x),x,-1,1)", "0.682689"),
		],
	);
}

/// Roots of a cubic have no short form; the unknown that stands alone follows from each of them.
#[test]
fn systems_with_a_cubic() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("solve(x^3+x+1=0 and y=x^2,{x,y})", "x=-0.682328 and y=0.465571"),
			("solve({x^2=y,x^3+x+1=0},{y,x})", "y=0.465571 and x=-0.682328"),
			(
				"solve(x^3-3*x+1=0 and y=x^2,{x,y})",
				"x=-1.87939 and y=3.53209 or x=0.347296 and y=0.120615 or x=1.53209 and y=2.3473",
			),
			(
				"solve(x^3+x+1=0 and y=x^2 and z=y+1,{x,y,z})",
				"x=-0.682328 and y=0.465571 and z=1.46557",
			),
		],
	);
}

/// The value of a counter or an argument goes into the body before a command such as `string` works on it.
#[test]
fn commands_in_sequences_sums_and_functions() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("seq(string(k),k,1,3)", "{\"1\",\"2\",\"3\"}"),
			("seq(\"a\"&string(n),n,3,1,-1)", "{\"a3\",\"a2\",\"a1\"}"),
			("seq(string(k/2+x),k,1,2)", "{\"x+1/2\",\"x+1\"}"),
			("seq(binomPdf(5,0.5,k),k,0,2)", "{0.03125,0.15625,0.3125}"),
			("seq(k\u{25B6}Base16,k,9,10)", "{0h9,0hA}"),
			("seq(expr(\"k^2\"),k,1,3)", "{1,4,9}"),
			("seq(seq(string(k),k,1,2),k,5,6)", "[[\"1\",\"2\"][\"1\",\"2\"]]"),
			("seq(string(k),k,1,n)", "Error: Argument error"),
			("Σ(dim(string(k)),k,9,11)", "5"),
			("Σ(dim(string(k)),k,12,8)", "-5"),
			("Σ(dim(string(k)),k,3,2)", "0"),
			("∏(dim(string(k)),k,9,11)", "4"),
			(
				"constructMat(string(i)&string(j),i,j,2,2)",
				"[[\"11\",\"12\"][\"21\",\"22\"]]",
			),
			// A stored value of the counter does not count.
			("k:=7", "7"),
			("seq(string(k),k,1,3)", "{\"1\",\"2\",\"3\"}"),
			("p(x):=binomPdf(5,0.5,x)", "Done"),
			("p(2)", "0.3125"),
			("p({0,1})", "{0.03125,0.15625}"),
			("sum(seq(p(k),k,0,5))", "1."),
			("f(x):=string(x)", "Done"),
			("f({1,2})", "\"{1,2}\""),
			("f(x^2)", "\"x^2\""),
			("m(l,n):=rotate(l,n)", "Done"),
			("m({1,2,3},1)", "{2,3,1}"),
			// The variable of a command in the body is not the t of the argument.
			("i(x):=nInt(x*t,t,0,1)", "Done"),
			("i(2)", "1."),
			// Only the branch that counts is worked out, so this one ends.
			("g(n):=when(n=0,\"\",g(n-1)&string(n))", "Done"),
			("g(0)", "\"\""),
			("dim(g(40))", "71"),
			("h(x):=piecewise(eff(5,x),x>0,0)", "Done"),
			("h(-1)", "0"),
			// Arguments go in by value: as expressions they would double with each call.
			("e(a,b):=when(b=0,string(a),e(b,mod(a,b)))", "Done"),
			("e(17711,10946)", "\"1\""),
			("dim(string(x)|x=12)", "2"),
			// The variable of the command is free in the body, whatever is stored in it.
			("x:=3", "3"),
			("∫(normPdf(x,0,1),x,-1,1)", "0.682689"),
			("nDerivative(normPdf(x,0,1),x=1)", "-0.241971"),
			("solve(sign(x)*x=4,x)", "x=-4 or x=4"),
			("x", "3"),
		],
	);
}

#[test]
fn factor_substitution_and_permutations() {
	if !giac() {
		return;
	}
	// TI's answers (reference guide and oracle session of 2026-12-05).
	session(
		&DisplaySettings::default(),
		&[
			// factor without a variable stays over the rationals; a whole number gives its primes.
			("factor(x^2-3)", "x^2-3"),
			("factor(x^2-4)", "(x-2)*(x+2)"),
			("factor(152417172689)", "123457*1234577"),
			// nCr and nPr of a whole k multiply out, factors of one variable by their constant.
			("nCr(z,3)", "(z*(z-2)*(z-1))/6"),
			("nPr(z,3)", "z*(z-2)*(z-1)"),
			("nPr(z,-3)", "1/((z+1)*(z+2)*(z+3))"),
			("factor(x^3-x^2-4*x+4)", "(x-2)*(x-1)*(x+2)"),
			// A substitution is simplified.
			("x^3-2*x+7→f(x)", "Done"),
			("f(x)|x=√(3)", "√(3)+7"),
			// At ∞ series stops at 1/x^order.
			("series(1/(1-x),x,3,∞)", "-1/x-1/x^2-1/x^3"),
			("series(@e^(1/x),x,2,∞)", "1+1/x+1/(2*x^2)"),
			// zeros of a system lists the rows in the reverse of solve's order.
			("zeros({x^2-1,y-x},{x,y})", "[[1,1][-1,-1]]"),
			(
				"zeros({x^2+y^2-r^2,x-y},{x,y})",
				"[[-√(2)*r/2,-√(2)*r/2][√(2)*r/2,√(2)*r/2]]",
			),
			(
				"solve(x^2+y^2=r^2 and x=y,{x,y})",
				"x=√(2)*r/2 and y=√(2)*r/2 or x=-√(2)*r/2 and y=-√(2)*r/2",
			),
		],
	);
}

#[test]
fn send_without_a_hub() {
	// No hub: Send answers Done and keeps the text it would send, eval(…) parts filled in.
	let mut cas = GiacCas::with_program(None);
	let s = DisplaySettings::default();
	session_step(&mut cas, &s, "n:=50", "50");
	session_step(&mut cas, &s, "Send \"SET SOUND eval(n*4)\"", "Done");
	session_step(&mut cas, &s, "iostr.SendAns", "\"SET SOUND 200\"");
}

/// Functions that call themselves twice, beside a variable with a unit and with units of their own; one that doubles
/// at each level ends at the time limit and at Break.
#[test]
fn functions_with_units_come_to_an_end() {
	let s = DisplaySettings::default();
	let mut cas = GiacCas::with_program(None);
	cas.set_timeout(Duration::from_secs(300));
	let start = Instant::now();
	for (entry, want) in [
		("v1:=5*_m", "5.*_m"),
		("fib(n):=when(n<2,n,fib(n-1)+fib(n-2))", "Done"),
		("fib(10)", "55"),
		("g(n):=when(n<2,n*_m,g(n-1)+g(n-2))", "Done"),
		("g(10)", "55.*_m"),
		("p(n):=piecewise(v1,n≤0,p(n-1)+v1)", "Done"),
		("p(20)", "105.*_m"),
		("f1(x):=x*_m", "Done"),
	] {
		session_step(&mut cas, &s, entry, want);
	}
	// No end is in sight while `z` has no value.
	assert_eq!(show(&mut cas, &s, "g(z)"), "Error: Low Memory");
	assert!(start.elapsed() < Duration::from_secs(20));
	for k in 2..=30 {
		session_step(&mut cas, &s, &format!("f{k}(x):=f{0}(x)+f{0}(x)", k - 1), "Done");
	}
	let slow = parse("f30(1)").expect("parses");
	cas.set_timeout(Duration::from_millis(300));
	let start = Instant::now();
	assert_eq!(cas.evaluate(&slow, &s), Err(CasError::Timeout));
	cas.set_timeout(Duration::from_secs(300));
	let brk = cas.break_handle();
	let t = std::thread::spawn(move || {
		std::thread::sleep(Duration::from_millis(300));
		brk.trigger();
	});
	assert_eq!(cas.evaluate(&slow, &s).map_err(|e| e.code()), Err(180));
	let _ = t.join();
	assert!(start.elapsed() < Duration::from_secs(10));
	session_step(&mut cas, &s, "f4(1)", "8.*_m");
}

#[test]
fn units_as_in_ti() {
	session(
		&DisplaySettings::default(),
		&[
			("2*_km+300*_m", "2300.*_m"),
			("4*_N*3*_m", "12.*_J"),
			("3*_m/(2*_s)", "1.5*(_m/_s)"),
			("(1*_m+50*_cm)▶_cm", "150.*_cm"),
			// A product of units after ▶, typed in a line or as a fraction.
			("36*_km/_hr▶_m/_s", "10.*(_m/_s)"),
			("36*_km/_hr▶(_m/_s)", "10.*(_m/_s)"),
			("9.8*_m/_s^2▶_ft/_s^2", "32.1522*(_ft/_s^2)"),
			("2*_m^2▶_cm^2", "20000.*_cm^2"),
			("1*_atm▶_N/_m^2", "101325.*(_N/_m^2)"),
			("5*_m▶_m*_s", "Error: Inconsistent units"),
			("5*_m▶2", "Error: Inconsistent units"),
			// The unit of the result, in TI's order.
			("5*_kg*3*_m/_s^2", "15.*_N"),
			("100*_m/(5*_s)*2*_kg", "40.*(_kg*_m/_s)"),
			("1/_m", "1.*(1/_m)"),
			("5/_s", "5.*_Hz"),
			("12*_V/(480*_ohm)", "0.025*_A"),
			("5*_m-5*_m", "0."),
			// Names have no case, and an unknown one is a unit of its own.
			("1*_KM", "1000.*_m"),
			("5*_foo*_m", "5.*_foo*_m"),
			("1*_foo▶_m", "Error: Inconsistent units"),
			("5*_m+3*_s", "Error: Inconsistent units"),
			("5*_m+3", "Error: Inconsistent units"),
			("5*_m=500*_cm", "true"),
			// Temperatures have zero points, and each scale is its own dimension.
			("100*_°C▶_°F", "212.*_°F"),
			("{0,100}*_°C▶_°F", "{32.*_°F,212.*_°F}"),
			("tmpCnv(x*_°C,_°F)", "(1.8*x+32.)*_°F"),
			("ΔtmpCnv({5,10}*_°C,_°F)", "{9.*_°F,18.*_°F}"),
			("tmpCnv(100,_°F)", "Error: Inconsistent units"),
			("20*_°C+5*_°C", "25.*_°C"),
			("20*_°C+5*_°F", "Error: Inconsistent units"),
			// Lists, matrices and functions.
			("{1*_m,2*_ft}▶_cm", "{100.*_cm,60.96*_cm}"),
			("{1,2}*{3*_m,4*_s}", "{3.*_m,8.*_s}"),
			("sum({1,2,3}*_km)", "6000.*_m"),
			("varSamp({1,2,3}*_m)", "1.*_m^2"),
			("[1,2]*_m", "[1.*_m,2.*_m]"),
			("dotP([1,2]*_m,[3,4]*_N)", "11.*_J"),
			("√(9*_m^2)", "3.*_m"),
			("sin(30*_°C)", "Error: Invalid use of units"),
			// A unit inside the function after ▶ ended the stack.
			("5▶sin(_m)", "Error: Syntax error"),
			("5*_m▶sin(_m)", "Error: Syntax error"),
			("5▶abs(_m)", "Error: Inconsistent units"),
			("5*_m▶f(_m)", "Error: Inconsistent units"),
			("1+335▶expand(_m,_)", "Error: Inconsistent units"),
			("string(36*_km/_hr)", "\"10.*(_m/_s)\""),
			// Variables and functions that hold units.
			("v:=20*_m/_s", "20.*(_m/_s)"),
			("t:=3*_s", "3.*_s"),
			("v*t", "60.*_m"),
			("v*t+1/2*_g*t^2▶_ft", "341.634*_ft"),
			("f(a):=a*_kg", "Done"),
			("0.5*f(70)*v^2", "14000.*_J"),
			("w(m,a):=m*a", "Done"),
			("w(5*_kg,_g)", "49.0333*_N"),
			("x*_m|x=3", "3.*_m"),
			("DelVar t", "Done"),
			("solve(v=x/(3*_s),x)", "x=60.*_m"),
			("solve(x^2=9*_m^2,x)", "x=−3.*_m or x=3.*_m"),
			("solve(1/2*_g*t^2=20*_m,t)", "t=−2.01962*_s or t=2.01962*_s"),
			// A letter can be 0 or negative, a unit and a constant cannot.
			("solve(a*q=5*_m,q)", "q=5./a*_m"),
			("solve(a*x*_m=0,x)", "x=0. or a=0."),
			("solve(x*_m=0,x)", "x=0."),
			("solve(a*(x-2*_m)=0,x)", "a=0. or x=2.*_m"),
			("solve((x-a)*(x-2*_m)=0,x)", "x=a or x=2.*_m"),
			(
				"solve(x^2=a*_m^2,x)",
				"x=−√(a)*_m and a*_m^2≥0. or x=√(a)*_m and a*_m^2≥0.",
			),
			("solve(abs(x)=a*_m,x)", "x=−a*_m and a*_m≥0. or x=a*_m and a*_m≥0."),
			("solve(abs(x-1*_m)=3*_m,x)", "x=−2.*_m or x=4.*_m"),
			("solve(ℯ^(x/(2*_s))=a,x)", "x=2.*ln(a)*_s and a>0."),
			("solve(a*x=_c,x)", "x=2.99792ᴇ8/a*(_m/_s)"),
			("zeros(x^2-9*_m^2,x)", "{−3.*_m,3.*_m}"),
			("zeros(x^2-4*_m^2,x)", "{−2.*_m,2.*_m}"),
			(
				"deSolve(y'=_g and y(0)=2*_m/_s,t,y)",
				"y=9.80665*t*(_m/_s^2)+2.*(_m/_s)",
			),
			("x+2*y|x=y and y=3*_m", "9.*_m"),
			("x*_m|x=2 and x=2", "2.*_m"),
			("x*_m|x=2 and x=3", "Error: Invalid constraint"),
			("x|x=x*_m", "Error: Invalid constraint"),
			("speed(t):=len/t", "Done"),
			("speed(2*_s)|len=6*_m", "3.*(_m/_s)"),
			("DelVar speed", "Done"),
			// A condition counts before the stored value, in stored expressions and functions too.
			("qq:=5*zz", "5*zz"),
			("fz(t):=t*zz", "Done"),
			("zz:=2*_m", "2.*_m"),
			("qq|zz=3*_m", "15.*_m"),
			("qq|zz=3", "15"),
			("fz(2)|zz=3*_m", "6.*_m"),
			("zz:=2", "2"),
			("qq|zz=3*_m", "15.*_m"),
			("DelVar qq,zz,fz", "Done"),
			("tmpCnv(32*_°F,_°C)", "0.*_°C"),
			("solve(x>3*_m,x)", "x>3.*_m"),
			("solve(2*_m*x>3*_m,x)", "x>1.5"),
			("zeros(x*_m,x)", "{0.}"),
			("zeros(a*x-5*_m,x)", "{5./a*_m}"),
			("cSolve(x^2=−4*_m^2,x)", "x=−2.*@i*_m or x=2.*@i*_m"),
			("cSolve(a*x=5*_m,x)", "x=5./a*_m"),
			("cZeros(a*x-5*_m,x)", "{5./a*_m}"),
			("linSolve({x+y=3*_m,x-y=1*_m},{x,y})", "{2.*_m,1.*_m}"),
			("linSolve({x*_m=6*_m},{x})", "{6.}"),
			("solve(x+y=3*_m and x-y=1*_m,{x,y})", "x=2.*_m and y=1.*_m"),
			("deSolve(y'=k*y and y(0)=5*_m,q,y)", "y=5.*ℯ^(k*q)*_m"),
			("when(x=3*_m,1,2)", "piecewise(1,x=3.*_m,2,x≠3.*_m)"),
			("when(q=3,1*_m,2*_m)", "piecewise(1.*_m,q=3,2.*_m,q≠3)"),
			("when(q>3,1*_m,2*_m)", "piecewise(1.*_m,q>3,2.*_m,q≤3)"),
			("when(q=3,a*_m,b*_m)", "piecewise(a*_m,q=3,b*_m,q≠3)"),
			("when(q>3,a*_m,b*_m)", "piecewise(a,q>3,b,q≤3)*_m"),
			("2*@i*_m", "2.*@i*_m"),
			("∫(3*_m/_s,x,0*_s,5*_s)", "15.*_m"),
			// The Greek letter and the ohm sign: TI writes the sign, but the letter where it stands after ▶.
			("1*_k\u{3a9}▶_\u{3a9}", "1000.*_\u{3a9}"),
			("1*_k\u{3a9}▶_\u{2126}", "1000.*_\u{2126}"),
			("5*_\u{3a9}", "5.*_\u{2126}"),
			("1*_\u{3a9}/_s▶_\u{3a9}/_min", "60.*(_\u{3a9}/_min)"),
			// Two values in one condition.
			("a/b|a=10*_m and b=2*_s", "5.*(_m/_s)"),
			("a*b|a=2 and b=3*_m", "6.*_m"),
			("a*b|a=2*_m and b=3", "6.*_m"),
			("a+b|a=2*_m and b=3*_m", "5.*_m"),
			("a*b*c|a=2*_m and b=3*_m and c=4", "24.*_m^2"),
			("1/2*m*u^2|m=2*_kg and u=3*_m/_s", "9.*_J"),
			("g(x):=k*x", "Done"),
			("g(b)|k=3*_m/_s and b=2*_s", "6.*_m"),
			(
				"solve(e=1/2*m*u^2,u)|m=2*_kg and e=16*_J",
				"u=−4.*(_m/_s) or u=4.*(_m/_s)",
			),
			("solve(p=3*_kg*a,a)|p=6*_N", "a=2.*(_m/_s^2)"),
			("solve(a*q=6*_m,q)|a=2*_m/_s", "q=3.*_s"),
			("solve(_c=l*p,p)|l=500*_nm", "p=5.99585ᴇ14*_Hz"),
			// Own units.
			("_fur:=201.168*_m", "201.168*_m"),
			("8*_fur▶_mi", "1.*_mi"),
			("1*_km▶_fur", "4.97097*_fur"),
			("getType(_fur)", "\"EXPR\""),
			("DelVar _fur", "Done"),
			("8*_fur", "8.*_fur"),
			("Define _yard=3*_ft", "Done"),
			("2*_yard", "1.8288*_m"),
			("_m:=5", "Error: Reserved name or system variable"),
		],
	);
	let us = DisplaySettings {
		unit_system: UnitSystem::EngUs,
		..DisplaySettings::default()
	};
	session(
		&us,
		&[
			("1*_m", "3.28084*_ft"),
			("5*_kg*3*_m/_s^2", "3.37213*_lbf"),
			("70*_kg", "154.324*_lb"),
			("36*_km/_hr▶_m/_s", "10.*(_m/_s)"),
		],
	);
	let exact = DisplaySettings {
		calculation: CalculationMode::Exact,
		..DisplaySettings::default()
	};
	session(
		&exact,
		&[
			("9.8*_m/_s^2▶_ft/_s^2", "12250/381*(_ft/_s^2)"),
			("5*_km/_hr", "1.38889*(_m/_s)"),
			("√(8*_m^2)", "2.*√(2)*_m"),
			("tmpCnv(72*_°F,_°C)", "22.2222*_°C"),
		],
	);
}

#[test]
fn units_relations_and_systems() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("x≠3", "x≠3"),
			("x+1≠x+2", "true"),
			("system(x+2*y=4,x=y)", "{x+2*y=4,x=y}"),
			("solve(system(x+2*y=4,x=y),{x,y})", "x=4/3 and y=4/3"),
			// Non-real solutions first, the real part leading.
			("cSolve(x^2+2*x+5=0,x)", "x=−1+2*@i or x=−1-2*@i"),
			("cSolve(x^3=8,x)", "x=−1+√(3)*@i or x=−1-√(3)*@i or x=2"),
		],
	);
}

/// `Define sin()=Prgm…` would take `sin` away from every page of the problem.
#[test]
fn define_takes_no_built_in_name() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("Define sin(x)=x", "Error: Invalid variable or function name"),
			("Define sin()=Prgm:Disp 5:EndPrgm", "Error: Too few arguments"),
			("Define disp=2", "Error: Syntax error"),
			("Define e(x)=x+1", "Done"),
			("sin(0)", "0"),
		],
	);
}

#[test]
fn large_primes_do_not_end_the_engine() {
	if !giac() {
		return;
	}
	// The proof for a prime over 151 digits overflows the thread stack of PARI in Giac 2.0 and 2.1.
	let p = (BigUint::from(1_u8) << 521_u32) - 1_u8;
	session(
		&DisplaySettings::default(),
		&[
			("isPrime(2^521-1)", "true"),
			("isPrime({7,2^607-1,2^523-1})", "{true,true,false}"),
			// Both sides of the size where the test without a proof takes over.
			("isPrime(10^99+289)", "true"),
			("isPrime(10^100+267)", "true"),
			("factor(2^521-1)", &format!("{p}")),
			("factor((2^521-1)*6)", &format!("2*3*{p}")),
			("factor((2^521-1)^2*1000000007)", &format!("1000000007*{p}^2")),
			("factor({12,2^521-1})", &format!("{{2^2*3,{p}}}")),
			("factor(2^400)", "2^400"),
		],
	);
}

#[test]
fn stored_variables_complex_names_and_primes() {
	if !giac() {
		return;
	}
	// TI's answers (reference guide: d() steps, tangentLine, real, imag, root, deSolve; oracle: domain).
	session(
		&DisplaySettings::default(),
		&[
			// d(), tangentLine and normalLine differentiate with the variable free, then put its value in.
			("a:=x^2", "x^2"),
			("x:=3", "3"),
			("x:=3: tangentLine(x^2,x,1)", "5"),
			("tangentLine(x^2,x=1)", "5"),
			("normalLine(x^2,x,1)", "0"),
			("derivative(a,x)", "6"),
			("x", "3"),
			("DelVar x,a", "Done"),
			// Names that end in _ are complex.
			("real(z_)", "real(z_)"),
			("imag(z_)", "imag(z_)"),
			("root({8,27,b},3)", "{2,3,b^(1/3)}"),
			("factor(12)", "2^2*3"),
			// y' stays a name; a stored ODE still solves.
			("sin(y)=(y*@e^x+cos(y))*y'→ode", "sin(y)=(@e^x*y+cos(y))*y'"),
			("y'=y→ode2", "y'=y"),
			("deSolve(ode2,x,y)", "y=@c1*@e^x"),
			("domain(tan(x),x)", "x≠(2*@n1-1)*π/2"),
			// A polynomial in one variable keeps its highest power first, even when it is negative.
			("charPoly([[1,0,0][0,2,0][0,0,3]],x)", "-x^3+6*x^2-11*x+6"),
			("-(x-y)", "y-x"),
			// Oracle: sin before cos in tExpand's products; sin²+cos² is 1.
			("tExpand(sin(2*x))", "2*sin(x)*cos(x)"),
			("tExpand(sin(3*x))", "4*sin(x)*(cos(x))^2-sin(x)"),
			("(sin(x))^2+(cos(x))^2", "1"),
			("1-(cos(x))^2", "1-(cos(x))^2"),
			// Guide: a matrix keeps each element's (each column's) exactness.
			("ceiling([[0,-3.2*@i][1.3,4]])", "[[0,-3.*@i][2.,4]]"),
			("varSamp([[1,2,5][-3,0,1][.5,.7,3]])", "[4.75,1.03,4]"),
			// Guide: a numerator that leads with a minus in TI's order is negated as a whole.
			(
				"solve(x+@e^z*y=1 and x-y=sin(z),{x,y})",
				"x=(@e^z*sin(z)+1)/(@e^z+1) and y=(-(sin(z)-1))/(@e^z+1)",
			),
			// Guide: csc keeps a rational denominator, a sum to n comes factored, a sum that is 0 is 0.
			("csc({1,π/2,π/3})", "{1/(sin(1)),1,(2*√(3))/3}"),
			("Σ(k^2,k,1,n)", "(n*(n+1)*(2*n+1))/6"),
			("(c*x+d)*@e^(-x)-(c*x+d)*@e^(-x)", "0"),
		],
	);
	// Guide: angle() in Degree mode is exact.
	session(&degrees(), &[("angle(0+2*@i)", "90"), ("angle(2.+2*@i)", "45.")]);
}

#[test]
fn strings_where_a_variable_belongs() {
	if !giac() {
		return;
	}
	// TI oracle (session X): a string as the variable is an error; elsewhere a string stays as it is, and a
	// substituted when() shows as piecewise. Each answers at once (Giac's own error once stalled for 30 s).
	let start = std::time::Instant::now();
	session(
		&DisplaySettings::default(),
		&[
			("solve(x=1,\"a\")", "Error: Argument must be a variable name."),
			("d(x^2,\"a\")", "Error: Argument must be a variable name."),
			("zeros(x^2-1,\"a\")", "Error: Argument must be a variable name."),
			// A number there too (Giac's linsolve answered an engine result we could not read).
			("solve(x=1,2)", "Error: Argument must be a variable name."),
			("solve({x+y=2,x-y=0},{1,2})", "Error: Argument must be a variable name."),
			(
				"linSolve({x+y=2,x-y=0},{x,2})",
				"Error: Argument must be a variable name.",
			),
			// Giac read an equation under and as false; TI keeps it.
			("x=2 and y=2", "x=2 and y=2"),
			("x=2 or y=2", "x=2 or y=2"),
			("x=2 and 1=2", "false"),
			("x=2 and 1=1", "x=2"),
			("approx(\"a\")", "\"a\""),
			("piecewise(x,x>0)|x=\"a\"", "piecewise(\"a\",\"a\">0)"),
			("when(x>0,x,0)|x=\"a\"", "piecewise(\"a\",\"a\">0,0,\"a\"≤0)"),
			("when(x>0,x,0)|x=2", "2"),
			// Two arguments: the guide's when(x<0,x+3)|x=5 is undef; alone it was Giac's Argument error.
			("when(x<0,x+3)", "piecewise(x+3,x<0)"),
			("when(x<0,x+3)|x=5", "undef"),
			("when(x<0,x+3)|x=-1", "2"),
		],
	);
	assert!(
		start.elapsed() < std::time::Duration::from_secs(25),
		"{:?}",
		start.elapsed()
	);
}

/// TI has no list of lists: a list of equal lists is a matrix, entered or computed (TI 6.3, session X;
/// `numtheory\divisors` builds `{base,ex}` and takes its `colDim`).
#[test]
fn equal_lists_make_a_matrix() {
	if !giac() {
		return;
	}
	let mut cas = engine();
	let s = DisplaySettings::default();
	for (input, want) in [
		("colDim({{1,2},{3,4}})", "2"),
		("a:={1,2}", "{1,2}"),
		("colDim({a,{3,4}})", "2"),
		("{a,{3,4}}[2]", "[[3,4]]"),
		("b:={t,2}", "{t,2}"),
		("{b,{3,4}}", "[[t,2][3,4]]"),
		("seq({k,k^2},k,1,3)", "[[1,1][2,4][3,9]]"),
	] {
		let out = cas.evaluate(&nspire_math::parse(input).unwrap(), &s).unwrap();
		assert_eq!(nspire_math::to_linear(&out.display), want, "{input}");
	}
	// TI refuses a list with a list inside (session Y); nothing is stored.
	for input in ["{1,{2,3}}", "{c,{3,4}}", "{{1,2},{3}}", "l:={1,{2,3}}", "[1,{2,3}]"] {
		let got = cas.evaluate(&nspire_math::parse(input).unwrap(), &s).map(|o| o.display);
		assert_eq!(got.map_err(|e| e.code()), Err(510), "{input}");
	}
	let l = cas.evaluate(&nspire_math::parse("l").unwrap(), &s).unwrap();
	assert_eq!(nspire_math::to_linear(&l.display), "l");
}

/// TI 6.3, oracle session W: after x:=3 the calculus commands take x free; d(), the indefinite ∫, series and
/// taylor put 3 back into their result, zeros and arcLen do not. `%` stays exact.
#[test]
fn stored_variable_and_percent_as_ti() {
	if !giac() {
		return;
	}
	let mut cas = engine();
	let s = DisplaySettings::default();
	for (input, want) in [
		("x%", "x/100"),
		("50%*x", "x/2"),
		("(1/3)%", "1/300"),
		("x:=3", "3"),
		("∫(x^2,x)", "9"),
		("series(sin(x),x,3)", "−3/2"),
		("taylor(sin(x),x,3)", "−3/2"),
		("zeros(x^2-4,x)", "{−2,2}"),
		("solve(x^2=4,x)", "x=−2 or x=2"),
		("x", "3"),
		("DelVar x", "Done"),
		// Conjugate factors: (x-1) first, but (x+√(3)) first.
		("factor(x^2-1)", "(x-1)*(x+1)"),
		("factor(x^2-3,x)", "(x+√(3))*(x-√(3))"),
		("factor(x^2-2*x-1,x)", "(x+√(2)-1)*(x-√(2)-1)"),
	] {
		let out = cas.evaluate(&parse(input).unwrap(), &s).unwrap();
		assert_eq!(nspire_math::to_linear(&out.display), want, "{input}");
	}
}

/// angle() of a string failed while Giac worked in radians, and later trig entries stayed in
/// radians. The mode goes to Giac again after any failed request.
#[test]
fn points_bounds_and_orders_as_ti() {
	let s = DisplaySettings::default();
	session(
		&s,
		&[
			("dbd_MDY({1,1,2024},{3,1,2024})", "60"),
			("dbd_DMY({1,1,2024},{1,3,2024})", "60"),
			("dbd_DMY({1,1,2024},{31,2,2024})", "Error: Domain error"),
			("nfMin(0.5*x^3-x-2,x)|-5≤x≤5", "-5."),
			("avgRC(x^2,x=3,0.1)", "6.1"),
			("centralDiff(x^3,x=2)", "12."),
			("derivative(x^2,x,-1)", "x^3/3"),
			("impDif(x^2+y^2=100,x,y,2)", "-x^2/y^3-1/y"),
			("ceiling({-1.5,2.1,x})", "{-1.,3.,-floor(-x)}"),
			("\"a\">0", "\"a\">0"),
			("\"a\"=0", "false"),
			("\"a\"≠1", "true"),
			("\"a\"<\"b\"", "true"),
			("\"a\"+1", "\"a\"+1"),
			("2*\"a\"", "2*\"a\""),
			("txt:=\"a\"", "\"a\""),
			("txt=0", "false"),
			("txt+1", "\"a\"+1"),
			("getType(1.5)", "Error: Argument must be a variable name."),
			("nn:=−1/3", "−1/3"),
			("getType(nn)", "\"NUM\""),
			("nn:=−π", "−π"),
			("getType(nn)", "\"EXPR\""),
			("getVarInfo(\"tmp3\")", "Error: Library document not found"),
			("libShortcut(\"linalg2\",\"la\")", "Error: Library document not found"),
			("Get lightval", "Done"),
			("lightval", "lightval"),
		],
	);
}

#[test]
fn results_factored_and_signed_as_ti() {
	let s = DisplaySettings::default();
	session(
		&s,
		&[
			("det([[1,x][x,1]])", "-(x-1)*(x+1)"),
			("avgRC(x^2-x+2,x)", "2.*(x-0.4995)"),
			("avgRC(f(x),x,h)", "(f(x+h)-f(x))/h"),
			("centralDiff(cos(x),x,h)", "(-(cos(x-h)-cos(x+h)))/(2*h)"),
			("polyQuotient((x-y)*(y-z),x+y+z,z)", "-(x-y)"),
			("polyRemainder((x-y)*(y-z),x+y+z,x)", "-(y-z)*(2*y+z)"),
			("polyRemainder((x-y)*(y-z),x+y+z,y)", "-2*x^2-5*x*z-2*z^2"),
			("stDevPop({a,b,c})", "(√(2*(a^2-a*(b+c)+b^2-b*c+c^2)))/3"),
			("stDevPop({1,2,5})", "(√(26))/3"),
			("comDenom((x+1)/(y+2)+x,x)", "(x*(y+3)+1)/(y+2)"),
			("cFactor(x^2+3)", "x^2+3"),
			("factor(a*x^2-a,x)", "a*(x-1)*(x+1)"),
			("[[1,2][a,4]]^(-1)", "[[-2/(a-2),1/(a-2)][a/(2*(a-2)),-1/(2*(a-2))]]"),
			("angle(x+@i*y)", "(π*sign(y))/2-tan⁻¹(x/y)"),
			("angle(1+2*@i)", "π/2-tan⁻¹(1/2)"),
			("angle(3+2*@i)", "tan⁻¹(2/3)"),
			("(1-x)/(1+x)", "(-(x-1))/(x+1)"),
			("cos(h-x)+sin(1-x)", "cos(x-h)-sin(x-1)"),
			("3-2*x-x^2", "-x^2-2*x+3"),
			("(@e^x+@e^(-x))/2", "cosh(x)"),
			("2*sinh(x)▶exp", "@e^x-@e^(-x)"),
			("√(x/4)", "(√(x))/2"),
			("√(3)/√(2)", "(√(6))/2"),
			("1/√(2)", "(√(2))/2"),
			("√(x)/x", "1/(√(x))"),
			("ln(2*x*y)+√(2*x*y)", "ln(2*x*y)+√(2*x*y)"),
			("sign(x*y)+abs(x*y)", "sign(x*y)+abs(x*y)"),
			("ln(3)+ln(2)", "ln(6)"),
			("log(10,3)-log(5,3)", "log(2,3)"),
			("log(2)+log(5)", "1"),
			("propFrac((x^2+x+1)/(x+1)+(y^2+y+1)/(y+1))", "1/(x+1)+x+1/(y+1)+y"),
			("cos(π/12)", "((√(3)+1)*√(2))/4"),
			("x^(1/3)+x^2+√(x)+x^(3/2)+x", "x^2+x^(3/2)+x+√(x)+x^(1/3)"),
		],
	);
}

#[test]
fn rk23_takes_the_steps_of_ti() {
	let s = DisplaySettings::default();
	session(
		&s,
		&[
			("rk23(t+y,t,y,{0,1},1,0.5)", "[[0.,0.5,1.][1.,1.79717,3.43548]]"),
			// The tolerance is 0.001 at most.
			("rk23(t+y,t,y,{0,1},1,1,0.1)", "[[0.,1.][1.,3.43548]]"),
			("rk23(t+y,t,y,{0,1},1,1,0.00001)", "[[0.,1.][1.,3.43654]]"),
			(
				"rk23({y2,-y1},t,{y1,y2},{0,1},{0,1},0.5)",
				"[[0.,0.5,1.][0.,0.479393,0.841298][1.,0.877493,0.540149]]",
			),
			("rk23(y,t,y,{0,1},1)", "Error: Too few arguments"),
			// Step 0 gives the steps of the method.
			("dim(rk23(t^3,t,y,{0,1},0,0))", "{2,10}"),
			(
				"rk23(t^3,t,y,{0,1},0,0)[1]",
				"[0.,0.01,0.03,0.07,0.15,0.31,0.51,0.71,0.897807,1.]",
			),
			("rk23(1/t,t,y,{0,1},0,0.5)", "[[0.,0.5,1.][0.,undef,undef]]"),
			("(rk23(y^2,t,y,{0,2},1,0.1)[2])[1,11]", "789.953"),
			("(rk23(y^2,t,y,{0,2},1,0.1)[2])[1,12]", "undef"),
			("rk23(t^3,t,y,{0,1},0,-0.1)", "Error: Domain error"),
			("dim(rk23(1,t,y,{0,1},0,0.0005))", "{2,2001}"),
			("dim(rk23(1,t,y,{0,1},0,0.0001))", "Error: Resource exhaustion"),
			(
				"euler(y,t,y,{1,0},1,-0.25)",
				"[[1.,0.75,0.5,0.25,0.][1.,0.75,0.5625,0.421875,0.316406]]",
			),
			(
				"euler(1/t,t,y,{0,1},1,0.25)",
				"[[0.,0.25,0.5,0.75,1.][1.,undef,undef,undef,undef]]",
			),
			("euler(y,t,y,{0,1},1,0.25,2.5)", "Error: Domain error"),
			("euler(y,t,y,{0,1},1,0)", "Error: Domain error"),
			("euler(y,t,y,{0,1},1,-0.25)", "Error: Domain error"),
		],
	);
}

#[test]
fn equations_solved_by_factor_and_implicitly() {
	let s = DisplaySettings::default();
	session(
		&s,
		&[
			("solve(sign(x)=1,x)", "x>0"),
			("exact(solve(cos(x)=x,x))", "cos(x)-x=0"),
			("exact(zeros(a*(@e^x+x)*(sign(x)-1),x))", "{}"),
			("zeros(a*(@e^x+x)*(sign(x)-1),x)", "{-0.567143}"),
			("deSolve(y''=y^(-1/2) and y(0)=0 and y'(0)=0,t,y)", "2*y^(3/4)/3=t"),
			("deSolve(y'=@e^(x+y),x,y)", "−@e^(−y)=@e^x+@c1"),
			// y=1/(1-x), 1/(1+x) and -1/(1+x).
			("deSolve(y''=2*y^3 and y(0)=1 and y'(0)=1,x,y)", "1-1/y=x"),
			("deSolve(y''=2*y^3 and y(0)=1 and y'(0)=-1,x,y)", "1/y-1=x"),
			("deSolve(y''=2*y^3 and y(0)=-1 and y'(0)=1,x,y)", "-1/y-1=x"),
			("soln:=deSolve(sin(y)=(y*@e^x+cos(y))*y' and y(0)=0,x,y)", {
				"-sin(y)-y^2/2=@e^(-x)*sin(y)-sin(y)"
			}),
			("soln|x=0 and y=0", "true"),
			("(sin(y)=(y*@e^x+cos(y))*y')|y'=impDif(soln,x,y)", "true"),
			("x=1|x=2", "false"),
			("nInt(nInt(1/√(x^2-y^2),y,-x,x),x,0,1)", "3.14159"),
		],
	);
}

#[test]
fn degree_mode_survives_a_failed_angle() {
	session(
		&degrees(),
		&[
			("sin(90)", "1"),
			("angle(\"a\")", "Error: Argument error"),
			("sin(90)", "1"),
			("angle(-1)", "180"),
		],
	);
}

/// In Real mode an odd root of a negative decimal, or of a number put in with |, is real as in TI.
#[test]
fn odd_roots_of_numbers_are_real() {
	session(
		&DisplaySettings::default(),
		&[
			("(-8.)^(1/3)", "−2."),
			("b^(1/3)|b=-8", "−2"),
			("root(b,3)|b=-8", "−2"),
			("(x^(1/3))^3", "x"),
			// A stored odd root too.
			("root(b,3)→r", "b^(1/3)"),
			("r|b=-8", "−2"),
			("(r+1)|b=-27", "−2"),
		],
	);
}

/// A string of 512 K characters goes to the engine and back in a few seconds: its coding was quadratic and ran
/// into the 30 s timeout (a program that doubles a string 18 times).
#[test]
fn long_strings_reach_the_engine_quickly() {
	if !giac() {
		return;
	}
	let s = DisplaySettings::default();
	let mut cas = engine();
	let big = "ab".repeat(1 << 18);
	let start = Instant::now();
	cas.define("s", Definition::Value(MathNode::Str(big)), &s)
		.expect("defines");
	session_step(&mut cas, &s, "dim(s)", "524288");
	session_step(&mut cas, &s, "left(s,3)", "\"aba\"");
	// part() is the engine's: the string goes there and comes back.
	cas.evaluate(&parse("part(s)").expect("parses"), &s).expect("part");
	assert!(start.elapsed() < Duration::from_secs(25), "{:?}", start.elapsed());
}

/// A program that doubles a string 31 times ends in Low Memory at once with the engine too (each
/// store sent the string to Giac and back: Break after about 43 s).
#[test]
fn long_values_wait_for_the_engine() {
	if !giac() {
		return;
	}
	let s = DisplaySettings::default();
	let mut cas = engine();
	session_step(&mut cas, &s, "\"ab\"→t", "\"ab\"");
	let start = Instant::now();
	for _ in 0..20 {
		cas.evaluate(&parse("t&t→t").expect("parses"), &s).expect("doubles");
	}
	assert!(start.elapsed() < Duration::from_secs(25), "{:?}", start.elapsed());
	session_step(&mut cas, &s, "dim(t)", "2097152");
	// The engine gets the long values before it evaluates (a list of 49152 numbers): stale ones gave x=4/3.
	session_step(&mut cas, &s, "seq(k,k,1,3)→l", "{1,2,3}");
	for _ in 0..14 {
		cas.evaluate(&parse("augment(l,l)→l").expect("parses"), &s)
			.expect("augments");
	}
	session_step(&mut cas, &s, "factor(x^2-l[4])", "(x-1)*(x+1)");
	session_step(&mut cas, &s, "expand((x+l[2])^2)", "x^2+4*x+4");
	session_step(&mut cas, &s, "solve(x*dim(l)=dim(t),x)", "x=128/3");
}

/// TI 6.3 (oracle T and W): the real roots of x^n=R (n even) carry the condition R≥0; solve of ≠ lists the
/// excluded roots; values put into an `or` of equations go into each equation; a stored x goes back into
/// dominantTerm; system rows sort by every column.
#[test]
fn parameters_conditions_and_substitution_as_ti() {
	session(
		&DisplaySettings::default(),
		&[
			("solve(x^2=a,x)", "x=−√(a) and a≥0 or x=√(a) and a≥0"),
			("solve(a*x^2=1,x)", "x=−1/(√(a)) and 1/a≥0 or x=1/(√(a)) and 1/a≥0"),
			("zeros(x^2-a,x)", "{piecewise(−√(a),a≥0),piecewise(√(a),a≥0)}"),
			("zeros(x^2-4*a,x)", "{piecewise(2*√(a),a≥0),piecewise(−2*√(a),a≥0)}"),
			("zeros(x^3-a,x)", "{a^(1/3)}"),
			("cSolve(x^2=a,x)", "x=−√(a) or x=√(a)"),
			("solve(x^2≠9,x)", "x≠−3 and x≠3"),
			("solve(x^2=b,x)|b=4", "x=−2 or x=2"),
			("solve(x^2=b,x)|b=-4", "false"),
			("(x=a or x=b)|a=1", "x=1 or x=b"),
			("(x=1 or x=2)|x=1", "true"),
			(
				"solve(a*x^2+b*x+c=0,x)",
				"x=(√(b^2-4*a*c)-b)/(2*a) or x=(-(√(b^2-4*a*c)+b))/(2*a)",
			),
			("Ans|a=1 and b=1 and c=1", "Error: Non-real result"),
			("zeros({x^2-1,y^2-4},{x,y})", "[[1,2][1,−2][−1,2][−1,−2]]"),
			("x:=3", "3"),
			("dominantTerm(sin(x),x)", "3"),
			("x", "3"),
		],
	);
}

/// TI 6.3 (oracle W): TI has no erf, Si or Ei. A term with no elementary antiderivative keeps its ∫; a definite
/// one is a number, or stays when a name is left.
#[test]
fn integrals_without_elementary_antiderivative_stay() {
	session(
		&DisplaySettings::default(),
		&[
			("∫(@e^(-x^2),x)", "∫(@e^(-x^2),x)"),
			("∫(sin(x)/x,x)", "∫(sin(x)/x,x)"),
			("∫(b*@e^(-x^2)+a/(x^2+a^2),x)", "b*∫(@e^(-x^2),x)+tan⁻¹(x/a)"),
			("∫(@e^(-x^2),x,0,1)", "0.746824"),
			("∫(@e^(-x^2),x,0,a)", "∫(@e^(-x^2),x,0,a)"),
			("∫(x^2,x)", "(x^3)/3"),
		],
	);
}

/// Powers as TI keeps them (oracle sessions R and W, session Y).
#[test]
fn powers_and_factors_as_ti() {
	session(
		&DisplaySettings::default(),
		&[
			("x^(1/2)*x", "x^(3/2)"),
			("x*√(x)", "x^(3/2)"),
			("1/(x*√(x))", "1/x^(3/2)"),
			("√(2)*2", "2*√(2)"),
			("2^(2/3)", "2^(2/3)"),
			("factor(x^2-a,x)", "(x+√(a))*(x-√(a))"),
			("factor(x^2-3,x)", "(x+√(3))*(x-√(3))"),
			("factor(x^2+1,x)", "x^2+1"),
			("factor(x^3-2,x)", "(x-2^(1/3))*(x^2+2^(1/3)*x+2^(2/3))"),
			(
				"factor(x^5+4*x^4+5*x^3-6*x-3,x)",
				"(x-0.964673)*(x+0.611649)*(x+2.12543)*(x^2+2.22759*x+2.39217)",
			),
			("Define LibPub f(x)=x^2", "Done"),
			("Define LibPriv g(x)=x", "Done"),
			("v:=5", "5"),
			(
				"getVarInfo()",
				"[[f,\"FUNC\",\"LibPub \",0][g,\"FUNC\",\"LibPriv \",0][v,\"NUM\",\"\",0]]",
			),
			("Define f(x)=x^3", "Done"),
			(
				"getVarInfo()",
				"[[f,\"FUNC\",\"\",0][g,\"FUNC\",\"LibPriv \",0][v,\"NUM\",\"\",0]]",
			),
			("getVarInfo(w)", "Error: Argument must be a string"),
		],
	);
}

#[test]
fn roots_of_numbers_as_ti() {
	session(
		&DisplaySettings::default(),
		&[
			("3*√(3)-2*√(3)", "√(3)"),
			("√(2)^3+√(2)", "3*√(2)"),
			("{√(8)+√(2),1/√(2)+√(2)}", "{3*√(2),3*√(2)/2}"),
			("16^(1/3)+2^(1/3)", "3*2^(1/3)"),
			("√(2)*x+3*√(2)*x+x", "(4*√(2)+1)*x"),
			("√(2)+√(3)+√(5)", "√(5)+√(3)+√(2)"),
			("√(6)+√(3)+√(2)", "(√(2)+1)*√(3)+√(2)"),
			("√(6)+√(2)", "√(6)+√(2)"),
			("√(2)+ln(2)", "ln(2)+√(2)"),
			("1-√(5)+√(3)", "−√(5)+√(3)+1"),
			("(1+√(2))^3", "5*√(2)+7"),
			("(1-√(2))^2", "3-2*√(2)"),
			("(2+√(3))*(2-√(3))", "1"),
			("(1+√(2))*(1+√(3))", "(√(3)+1)*(√(2)+1)"),
			("1/(1+√(2))", "√(2)-1"),
			("1/(2+√(3))", "−(√(3)-2)"),
			("√(2)/(1+√(3))", "(√(3)-1)*√(2)/2"),
			("(4-√(12))/2", "−(√(3)-2)"),
			("(1-√(2))*x", "(1-√(2))*x"),
			("x/(1+√(2))", "(√(2)-1)*x"),
			("(1+√(2))/2+(1+√(3))/3", "√(3)/3+√(2)/2+5/6"),
			("cos(π/5)+cos(2*π/5)", "√(5)/2"),
			("mean({√(2),√(8),1})", "(3*√(2)+1)/3"),
			("solve(x^2-2*x-1=0,x)", "x=−(√(2)-1) or x=√(2)+1"),
			("solve((x-1)^2=2,x)", "x=1-√(2) or x=√(2)+1"),
			("expand((1+√(2))*(1+√(3)))", "√(3)*√(2)+√(3)+√(2)+1"),
			("expand(x*(1+√(2)))", "√(2)*x+x"),
			("factor(√(6)+√(2))", "(√(3)+1)*√(2)"),
			("propFrac(17/5)", "3+2/5"),
			("x:=√(3)", "√(3)"),
			("x^3-2*x+7", "√(3)+7"),
			("1/(x-1)", "(√(3)+1)/2"),
		],
	);
}

#[test]
fn numeric_engine_evaluates_long_sums() {
	let handle = std::thread::Builder::new()
		.stack_size(8 << 20)
		.spawn(|| {
			let mut cas = GiacCas::with_program(None);
			let s = DisplaySettings {
				cas: nspire_math::format::CasMode::Off,
				..DisplaySettings::default()
			};
			let sum = parse(&vec!["1"; 900].join("+")).expect("parses");
			let out = cas.evaluate(&sum, &s).expect("evaluates without Giac");
			assert_eq!(nspire_math::to_linear(&out.display), "900");
			let with_ans = parse(&format!("Ans+{}", vec!["1"; 899].join("+"))).expect("parses");
			let out = cas.evaluate(&with_ans, &s).expect("evaluates Ans chain");
			assert_eq!(nspire_math::to_linear(&out.display), "1799");
			let with_call = parse(&format!("abs(-1)+{}", vec!["1"; 899].join("+"))).expect("parses");
			let out = cas.evaluate(&with_call, &s).expect("evaluates call chain");
			assert_eq!(nspire_math::to_linear(&out.display), "900");
		})
		.expect("thread");
	handle.join().expect("no stack overflow");
}

/// Terms that share a factor ℯ^u are collected, tCollect answers over one denominator and sin("a") stays (oracle
/// sessions D and X, guide tCollect()). format past 12 digits is an argument error, not a panic.
#[test]
fn shared_exponentials_and_tcollect_as_ti() {
	session(
		&DisplaySettings::default(),
		&[
			("∫(x*@e^x,x)", "(x-1)*@e^x"),
			("x^2*@e^x+x*@e^x", "(x^2+x)*@e^x"),
			("x*@e^x+sin(x)", "sin(x)+x*@e^x"),
			("@e^x-@e^(-x)", "2*sinh(x)"),
			("sin(@e^x)*@e^x+x*@e^x", "@e^x*sin(@e^x)+x*@e^x"),
			("tCollect((cos(x))^2)", "(cos(2*x)+1)/2"),
			("tCollect((sin(x))^2)", "−(cos(2*x)-1)/2"),
			("sin(\"a\")", "sin(\"a\")"),
			("format(1.5,\"F70000\")", "Error: Domain error"),
			("1+1", "2"),
		],
	);
}

#[test]
fn a_stored_expression_follows_its_names() {
	// TI 6.3's answers, in this order in one problem.
	session(
		&DisplaySettings::default(),
		&[
			("za:=zb+1", "zb+1"),
			("zb:=4", "4"),
			("za", "5"),
			("za+zc", "zc+5"),
			("{za,zb}", "{5,4}"),
			("za^2|zb=2", "9"),
			("zf(x):=za*x", "Done"),
			("zf(2)", "10"),
			("zb:=5", "5"),
			("zd:=za", "6"),
			("zb:=6", "6"),
			("zd", "6"),
			("za", "7"),
			("zb:=za+zb", "13"),
			("DelVar zb", "Done"),
			("za", "zb+1"),
			("zb:=za", "Error: Circular definition"),
			("za:=za+1", "zb+2"),
			("DelVar za", "Done"),
			("za:=za+1", "Error: Circular definition"),
			("zl:={zb,2}", "{zb,2}"),
			("zb:=3", "3"),
			("zl", "{3,2}"),
			("zl[1]", "3"),
			("sum(zl)", "5"),
			("zm:=[[zb,zn]]", "[[3,zn]]"),
			("zn:=1", "1"),
			("zm", "[[3,1]]"),
			("zm[1,2]", "1"),
			("zy:=x^2", "x^2"),
			("x:=3", "3"),
			("zy", "9"),
			("d(zy,x)", "6"),
			("∫(zy,x)", "9"),
			("solve(zy=4,x)", "x=-2 or x=2"),
			("DelVar x", "Done"),
			("zy", "x^2"),
			("d(zy,x)", "2*x"),
			("zy|x=3", "9"),
		],
	);
}

#[test]
fn conditions_one_after_the_other() {
	// TI 6.3's answers, in this order in one problem.
	session(
		&DisplaySettings::default(),
		&[
			("x+2*y|x=y and y=z", "3*z"),
			("x+2*y|y=z and x=y", "3*z"),
			("x+2*y|y=x and x=a", "3*a"),
			("x+2*y|x=y+1 and y=x", "Error: Invalid constraint"),
			("x+2*y+3*z|x=y and y=z and z=x", "6*x"),
			("x+2*y|x=y and y=x", "3*x"),
			("x+2*y|y=x and x=y", "3*y"),
			("x|x=x^2", "Error: Invalid constraint"),
			("x|x=x", "Error: Invalid constraint"),
			("x^2|x=5 and x=5", "25"),
			("x^2|x=a and x=b", "a^2"),
			("x^2|x=5 and x=a", "25"),
			("x=y|x=a", "a=y"),
			("x=y|x=5", "5=y"),
			("x=√(2)|x=√(2)", "true"),
			("x=√(2)|x=√(3)", "false"),
			("x:=5", "5"),
			("x=y+1", "5=y+1"),
			("{x=y,x=z}", "{5=y,5=z}"),
			("solve(x=y,y)", "y=5"),
			("x=z|x=7", "7=z"),
			("DelVar x", "Done"),
			("e1:=x=y", "x=y"),
			("e1|x=5", "5=y"),
			("x:=5", "5"),
			("e1", "5=y"),
			("DelVar x", "Done"),
			("e1", "x=y"),
			// The formula of b comes back after the condition, not its value.
			("b:=a+1", "a+1"),
			("a:=4", "4"),
			("b|a=6 and b=2", "2"),
			("a:=9", "9"),
			("b*t", "10*t"),
			("DelVar a", "Done"),
			("b", "a+1"),
			("l:={a,a^2}", "{a,a^2}"),
			("a:=2", "2"),
			("l|a=5", "{5,25}"),
			("l|l=3", "3"),
			("DelVar a", "Done"),
			("l", "{a,a^2}"),
			("m:=[[a,1][1,a]]", "[[a,1][1,a]]"),
			("a:=2", "2"),
			("det(m)", "3"),
			("DelVar a", "Done"),
			("m", "[[a,1][1,a]]"),
			("m[1,1]", "a"),
			// The variable of seq is its own, also in a formula of a formula.
			("a:=x^2+1", "x^2+1"),
			("b:=a+c", "x^2+c+1"),
			("x:=10", "10"),
			("seq(a,x,1,3)", "{2,5,10}"),
			("seq(b,x,1,3)", "{c+2,c+5,c+10}"),
			("seq(a+k,k,1,2)", "{102,103}"),
			("polyRoots(a-5,x)", "{-2,2}"),
			("polyRoots(x^2-4,x)", "{-2,2}"),
			("cPolyRoots(x^2-4,x)", "{-2,2}"),
			// A stored form stays as it is.
			("DelVar m", "Done"),
			("q:=(m*n+o*p)/(√(m^2+o^2))", "(m*n+o*p)/(√(m^2+o^2))"),
			("q", "(m*n+o*p)/(√(m^2+o^2))"),
			("Define z=t+t", "Done"),
			("z", "2*t"),
		],
	);
}

#[test]
fn a_function_may_have_an_equation_as_its_body() {
	// TI 6.3's answers, in this order in one problem; the engine never gives y a value.
	session(
		&DisplaySettings::default(),
		&[
			("g(x):=y=x^2", "Done"),
			("g(3)", "y=9"),
			("2*y*t", "2*t*y"),
			("solve(g(3),y)", "y=9"),
			("right(g(3))", "9"),
			("e(x):=x=y", "Done"),
			("e(5)", "5=y"),
			("q(x,y):=x=y", "Done"),
			("q(y,5)", "y=5"),
			("h(x):=when(x>0,y=x,y=-x)", "Done"),
			("h(2)", "y=2"),
			("2*y*t", "2*t*y"),
			("j(x):=left(g(x))+x", "Done"),
			("j(3)", "y+3"),
			("fac(n):=when(n=0,1,n*fac(n-1))", "Done"),
			("fac(40)", "815915283247897734345611269596115894272000000000"),
			("y:=9", "9"),
			("g(3)", "true"),
			("g(4)", "false"),
			("DelVar y", "Done"),
			("w(x):=y=Σ(k*x,k,1,3)", "Done"),
			("w(k)", "y=6*k"),
			("u(x):=x=1 or x=2", "Done"),
			("u(w)", "w=1 or w=2"),
			("when(x>0,y=2,y=3)|x=1", "y=2"),
			("y+1", "y+1"),
		],
	);
}

#[test]
fn a_command_finds_its_variable_in_formulas_of_formulas() {
	session(
		&DisplaySettings::default(),
		&[
			("y:=x^2", "x^2"),
			("x:=t+1", "t+1"),
			("d(y,t)", "2*(t+1)"),
			("∫(y,t)", "(t+1)^3/3"),
			("t:=2", "2"),
			("d(y,t)", "6"),
			("∫(y,t)", "9"),
			("∫(y,t,0,1)", "7/3"),
			("Σ(y,t,1,3)", "29"),
			("seq(y,t,1,3)", "{4,9,16}"),
			("limit(y,t,5)", "36"),
			("solve(y=9,t)", "t=-4 or t=2"),
			("y|t=5", "36"),
			("f(z):=y+z", "Done"),
			("f(1)", "10"),
			("d(f(1),t)", "6"),
			("nInt(y,t,0,1)", "2.33333"),
			("taylor(y,t,1)", "5"),
			("zeros(y-9,t)", "{-4,2}"),
			("x|t=5", "6"),
			("d(x,t)", "1"),
			("DelVar t", "Done"),
			("d(y,t)", "2*(t+1)"),
			("Σ(x,t,1,3)", "9"),
		],
	);
}

#[test]
fn a_sum_too_long_for_the_stack_is_an_error() {
	// What a program that calls itself leaves of the app's engine thread. 5456 terms.
	let run = || {
		session(
			&DisplaySettings::default(),
			&[("expand((a+b+c+d)^30)", "Error: Resource exhaustion"), ("x+x", "2*x")],
		);
	};
	let thread = std::thread::Builder::new().stack_size(40 << 20).spawn(run).unwrap();
	thread.join().expect("no stack overflow");
}

#[test]
fn stored_equations_that_double_each_other_end_quickly() {
	if !giac() {
		return;
	}
	// A document holds what no entry could store. 200 names in each value, and equations 900 deep.
	let wide = |v: &str| vec![format!("{v}={v}"); 100].join(" and ");
	let list = |v: &str| format!("{{{}}}=1", [v; 40].join(","));
	let deep = |v: &str| format!("{}{v}={v}{}", "(".repeat(900), "+1)".repeat(900));
	let run = move || {
		let s = DisplaySettings::default();
		let mut cas = GiacCas::new();
		// Giac opens the names that are left itself, up to its time limit.
		cas.set_timeout(Duration::from_secs(2));
		for (name, value) in [
			("a", wide("b")),
			("b", wide("c")),
			("c", wide("d")),
			("d", wide("k")),
			("p", deep("q")),
			("q", deep("r")),
			("r", deep("t")),
			("u", list("u")),
			("v", list("w")),
			("w", list("v")),
			("y", "z+z^2".to_owned()),
			("z", "y+y^2".to_owned()),
		] {
			if let Ok(value) = parse(&value) {
				cas.define(name, Definition::Value(value), &s).unwrap();
			}
		}
		let (long, circle) = ("Error: Resource exhaustion", "Error: Circular definition");
		for (entry, want) in [
			("a", long),
			("a=a", long),
			("{a,a,a,a,a,a,a,a}", long),
			("a|k=2", long),
			("u", circle),
			("u=1", circle),
			("v", circle),
			("v|u=2", circle),
			("y", circle),
			("p", ""),
			("p=p", "true"),
			("p|t=2", ""),
		] {
			let start = std::time::Instant::now();
			let got = show(&mut cas, &s, entry);
			assert!(want.is_empty() || got == want, "{entry}: {got}");
			assert!(start.elapsed().as_secs() < 60, "{entry}");
		}
	};
	// The app gives the engine 32 MiB.
	let thread = std::thread::Builder::new().stack_size(16 << 20).spawn(run).unwrap();
	thread.join().expect("no stack overflow");
}

#[test]
fn a_document_may_hold_a_formula_after_its_names() {
	if !giac() {
		return;
	}
	let s = DisplaySettings::default();
	let mut cas = engine();
	for (name, value) in [("a", "4"), ("b", "a+1")] {
		cas.define(name, Definition::Value(parse(value).unwrap()), &s).unwrap();
	}
	assert_eq!(show(&mut cas, &s, "b*t"), "5*t");
	assert_eq!(show(&mut cas, &s, "a:=9"), "9");
	assert_eq!(show(&mut cas, &s, "b*t"), "10*t");
}

#[test]
fn a_stored_answer_is_not_changed_by_asking_for_it() {
	// TI 6.3's answers, in this order in one problem.
	session(
		&DisplaySettings::default(),
		&[
			("sol:=solve(x^2=4,x)", "x=-2 or x=2"),
			("sol", "x=-2 or x=2"),
			("x:=3", "3"),
			("sol", "false"),
			("DelVar x", "Done"),
			("sol", "x=-2 or x=2"),
			("sol|x=2", "true"),
			("getType(sol)", "\"EXPR\""),
			("getLockInfo(sol)", "0"),
			("sol|sol=5", "5"),
			("string(sol)", "\"x=−2 or x=2\""),
			("x^2|e0", "Error: Invalid constraint"),
			("e0:=x=5", "x=5"),
			("solve(e0,x)", "x=5"),
			("x^2|e0", "25"),
			("DelVar e0", "Done"),
			("e1:=y=2*x+1", "y=2*x+1"),
			("x:=4", "4"),
			("e1", "y=9"),
			("solve(e1,y)", "y=9"),
			("DelVar x", "Done"),
			("solve(e1,x)", "x=(y-1)/2"),
			("b1:=x=1 and y=2", "x=1 and y=2"),
			("x+y|b1", "3"),
			("x:=1", "1"),
			("b1", "y=2"),
			("DelVar x", "Done"),
			("b1", "x=1 and y=2"),
			("c:=∫(@e^(-x^2)*sin(x^3),x)", "∫(@e^(-x^2)*sin(x^3),x)"),
			("x:=2", "2"),
			("c", "∫(@e^(-x^2)*sin(x^3),x)"),
			("c+1", "∫(@e^(-x^2)*sin(x^3),x)+1"),
			("c+x", "∫(@e^(-x^2)*sin(x^3),x)+2"),
			("∫(@e^(-x^2)*sin(x^3),x)", "∫(@e^(-x^2)*sin(x^3),x)"),
			("∫(x^2,x)", "8/3"),
			("DelVar x", "Done"),
			("c", "∫(@e^(-x^2)*sin(x^3),x)"),
			("x:=3", "3"),
			("∫(x^2,x)", "9"),
		],
	);
}

#[test]
fn conditions_count_in_place_of_stored_values() {
	// TI 6.3's answers, in this order in one problem.
	session(
		&DisplaySettings::default(),
		&[
			("zq:=2", "2"),
			("zq^2|zq=5", "25"),
			("zq+1|zq=zq+3", "6"),
			("zq^2|zq>0", "4"),
			("when(zq>3,1,2)|zq=5", "1"),
			("abs(zq)|zq=-7", "7"),
			("zq*zw|zq=5 and zw=zq", "10"),
			("zu+zq|zu=zq and zq=7", "9"),
			("zf(x):=x+zq", "Done"),
			("zf(1)|zq=10", "11"),
			("zf(zq)|zq=10", "20"),
			("zi(t):=zf(t)*zq", "Done"),
			("zi(1)|zq=10", "110"),
			("{zq,1}|zq=5", "{5,1}"),
			("solve(zq*x=10,x)|zq=5", "x=2"),
			("solve(x^2=zq,x)|x>0 and zq=9", "x=3"),
			("solve(zq*x=10,x)|zq=5 and x>0", "x=2"),
			("solve(zu*x=10,x)|zu=5 and x>0", "x=2"),
			("d(zq^2,zq)|zq=4", "8"),
			("∫(zq^2,zq)|zq=3", "9"),
			("∫(zq*x,x,0,1)|zq=3", "3/2"),
			("limit(zq*x,x,2)|zq=3", "6"),
			("nSolve(x=zq,x)|zq=5", "5."),
			("zq|zq=5", "5"),
			("zq|zq=undef", "undef"),
			("zq|zq≥2", "2"),
			("zq|zq≠2", "undef"),
			("zq|zq<0", "undef"),
			// The value goes in before the function runs.
			("factor(t^2-zu)|zu=4", "(t-2)*(t+2)"),
			("factor(t^2-zq)|zq=4", "(t-2)*(t+2)"),
			("string(zu)|zu=8", "\"8\""),
			("expand((t+zq)^2)|zq=3", "t^2+6*t+9"),
			("polyRoots(t^2-zu,t)|zu=4", "{-2,2}"),
			("getNum(zu/6)|zu=4", "2"),
			("comDenom(1/t+zu)|zu=2", "(2*t+1)/t"),
			("left({1,2,3},zq)|zq=1", "{1}"),
			("seq(k,k,1,zu)|zu=3", "{1,2,3}"),
			("gcd(zu,12)|zu=8", "4"),
			("when(zu=5,1,2)|zu=5", "1"),
			("zu≠5|zu=5", "false"),
			("ifFn({zu,2}=5,1,2)|zu=5", "{1,2}"),
			("fMin((t-zu)^2,t)|zu=4", "t=4"),
			("zq^2|zq=5 and zq>9", "Error: Invalid constraint"),
			("zu^2|zu=5 and zu>0", "25"),
			("zu^2|zu<9 and zu=5", "25"),
			("zq^2|zq=5 and zq≠0", "25"),
			("abs(zu*zv)|zu=5 and zv<0", "-5*zv"),
			("zu*t|zu=5 and t=zu", "25"),
			("zu^2|0<zu<3", "zu^2"),
			("zu|zu=1 or zu=5", "zu"),
			("solve(t^2=4,t)|t=2", "t=-2 or t=2"),
			// A value with a root goes in first too.
			("solve(zu*t>1,t)|zu=√(2)", "t>(√(2))/2"),
			("solve(abs(t)=zu,t)|zu=√(2)", "t=-√(2) or t=√(2)"),
			("countIf({1,2,3},?>zu)|zu=√(2)", "2"),
			("string(zu)|zu=√(2)+1", "\"√(2)+1\""),
			("zu>1|zu=ln(3)", "true"),
			("zu^3-2*zu|zu=√(3)", "√(3)"),
			("zu^2|zu=√(3) and zu>0", "3"),
			("zu^2|zu=√(3) and zu<0", "Error: Invalid constraint"),
			("zu^2|zu=zv and zv=zu and zu>0", "Error: Invalid constraint"),
			("zu|zu=2 and zu=3", "Error: Invalid constraint"),
			("zq^2|true", "4"),
			("zu|false", "undef"),
			// The variable of solve is its own.
			("solve(zq^2=4,zq)|zq>0", "zq=2"),
			("solve(zq^2=4,zq)|zq>0 and zq<9", "zq=2"),
			("zq", "2"),
			// Inside an expression, and under a variable of a call.
			("2*(zq^2|zq=5)", "50"),
			("zq+(zq^2|zq=5)", "27"),
			("{zq|zq=1,zq|zq=7,zq}", "{1,7,2}"),
			("zk:=9", "9"),
			("seq(zq^2|zq=zk,zk,1,3)", "{1,4,9}"),
			("sum(seq(zq*zk|zq=3,zk,1,3))", "18"),
			("Σ(zq*zk|zq=3,zk,1,3)", "18"),
			("∫(zq*x|zq=3,x,0,1)", "3/2"),
			("d(x^2*zq|zq=3,x)", "6*x"),
			("solve(zq*x=10|zq=5,x)", "x=2"),
			// In the body of a function.
			("zg(x):=x^2|x=5", "Done"),
			("zg(2)", "25"),
			("zh(x):=x+zq|zq=4", "Done"),
			("zh(zq)", "6"),
			("zp(x):=x^2|x>0", "Done"),
			("zp(2)", "4"),
			("zp(-2)", "undef"),
			("x:=-3", "-3"),
			("zp(2)", "4"),
			("zp(x)", "undef"),
			("x^2|x>0", "undef"),
			("x", "-3"),
			("DelVar x", "Done"),
			("zp(x)", "piecewise(x^2,x>0)"),
			("zp(x)|x=3", "9"),
			("zr(x):=x^2|0<x<3", "Done"),
			("zr(2)", "4"),
			("zr(5)", "undef"),
			// Lists, matrices and strings.
			("zl:={1,2}", "{1,2}"),
			("zl+1|zl=4", "5"),
			("sum(zl)|zl={4,5}", "9"),
			("mean(zl)|zl={4,6}", "5"),
			("dim(zl)|zl={4,6,7}", "3"),
			("zq^2|zq={1,2,3}", "{1,4,9}"),
			("sum(zy)|zy={4,5}", "9"),
			("zm:=[[1,2][3,4]]", "[[1,2][3,4]]"),
			("det(zm)|zm=[[2,0][0,2]]", "4"),
			("zs:=\"a\"", "\"a\""),
			("zs&\"b\"|zs=\"c\"", "\"cb\""),
			// A lock does not matter, and nothing changes for good.
			("Lock zq", "Done"),
			("zq|zq=5", "5"),
			("zq", "2"),
			("zl", "{1,2}"),
			("zs", "\"a\""),
		],
	);
}

/// A condition with a name that has no value picks no branch; two constants that differ are not equal.
#[test]
fn undecided_conditions_and_unequal_constants() {
	session(
		&DisplaySettings::default(),
		&[
			("when(uu=1,\"y\",\"n\",\"u\")", "\"u\""),
			("when(uu=1,2,3)", "piecewise(2,uu=1,3,uu≠1)"),
			("when(uu>1,2,3,4)", "4"),
			("when(uu=1,uu,3,4)|uu=1", "1"),
			("when(uu=1,uu,3,4)|uu=2", "3"),
			("uu:=1", "1"),
			("when(uu=1,2,3,4)", "2"),
			("π=3", "false"),
			("√(2)-1=0", "false"),
			("sin(1)≠0", "true"),
			("√(4)=2", "true"),
			("a=b", "a=b"),
		],
	);
}

/// piecewise and when leave `x=2` and `x≠2` open while x has no value.
#[test]
fn conditions_of_names_without_a_value_stay_open() {
	session(
		&DisplaySettings::default(),
		&[
			("piecewise(x,x≠2)", "piecewise(x,x≠2)"),
			("piecewise(x+1,x≠2)", "piecewise(x+1,x≠2)"),
			("piecewise(1,x=1,2,x=2,3)", "piecewise(1,x=1,2,x=2,3,x≠1 and x≠2)"),
			("piecewise(1,x=1,2)*3", "3*piecewise(1,x=1,2,x≠1)"),
			("when(x=1,1,2)|x=1", "1"),
			("when((√(2)+1)^2=3+2*√(2),1,2)", "1"),
			("h(x):=x|x≠2", "Done"),
			("h(x)", "piecewise(x,x≠2)"),
			("h(3)", "3"),
			("h(2)", "undef"),
			("k(x):=piecewise(x^2,x≠2,5)", "Done"),
			("k(a)", "piecewise(a^2,a≠2,5,a=2)"),
			("{k(1),k(2),k(3)}", "{1,5,9}"),
			("limit(k(x),x,2)", "4"),
			("∫(k(x),x)", "x^3/3"),
			("sum(seq(when(i=2,1,0),i,1,3))", "1"),
			("g(x):=piecewise(0,x=0,sin(x)/x)", "Done"),
			("g(0)", "0"),
			("Σ(k(i),i,0,3)", "15"),
			("when(x=1,1,2,3)+1", "4"),
			("m(n):=when(n=0,1,n*m(n-1),7)", "Done"),
			("m(4)", "24"),
			("r(n):=when(n=0,1,n*r(n-1))", "Done"),
			("r(5)", "120"),
			("r(b)", "Error: Recursion too deep"),
			("fMin(k(x),x)", "x=0"),
			("when(x=1,1,2)|x>1", "2"),
			("when(x=1,1,2)|x≠1", "2"),
			("when(x^2=−1,1,2)", "piecewise(1,x^2=−1,2,x^2≠−1)"),
			("piecewise(undef,x=2,x)", "piecewise(undef,x=2,x,x≠2)"),
			("q(x):=piecewise(x^2,x<1,2*x,1≤x<3,6)", "Done"),
			("q(x)", "piecewise(x^2,x<1,2*x,1≤x<3,6,x≥3)"),
			("{q(1),q(2),q(3)}", "{2,4,6}"),
			("w(x):=when(x>0,x^2,when(x=0,5,−x))", "Done"),
			("w(x)", "piecewise(x^2,x>0,5,x=0,−x,x<0)"),
			("when(sin(x)^2+cos(x)^2=1,1,0)", "1"),
			("abs(x-7)", "abs(x-7)"),
		],
	);
}

/// solve, limits, integrals and derivatives of functions with pieces.
#[test]
fn calculus_of_functions_with_pieces() {
	session(
		&DisplaySettings::default(),
		&[
			("f(x):=when(x>0,x^2,when(x=0,5,−x))", "Done"),
			("solve(f(x)=5,x)", "x=−5 or x=0 or x=√(5)"),
			("solve(f(x)=4,x)", "x=−4 or x=2"),
			("solve(when(x>0,x^2,3*x)>4,x)", "x>2"),
			("solve(when(x>2,x^2,3*x)=3,x)", "x=1"),
			("zeros(when(x>0,x^2-4,3*x+3),x)", "{−1,2}"),
			("zeros(when(x=2,0,x-1),x)", "{1,2}"),
			("d(f(x),x)", "piecewise(2*x,x>0,−1,x<0)"),
			("k(x):=piecewise(x^2,x≠2,5)", "Done"),
			("solve(k(x)=4,x)", "x=−2"),
			("solve(k(x)=5,x)", "x=−√(5) or x=2 or x=√(5)"),
			("solve(k(x)=9,x)", "x=−3 or x=3"),
			("solve(piecewise(0,x^2>4,1,x>0)=1,x)", "0<x≤2"),
			("solve(piecewise(x,x^2>4,2*x)=6,x)", "x=6"),
			("solve(when(x=1,a,x)=5,x)", "x=1 and a=5 or x=5"),
			("solve(when(a>0,x-1,x-2)=0,x)", "a>0 and x=1 or a≤0 and x=2"),
			("∫(when(x>1,a*x,0),x)", "piecewise(0,x≤1,(a*x^2)/2-a/2,x>1)"),
			("limit(k(x),x,2)", "4"),
			("d(k(x),x)", "piecewise(2*x,x≠2)"),
			("∫(k(x),x)", "x^3/3"),
			("g(x):=piecewise(x^2,x<1,2*x,1≤x<3,6)", "Done"),
			("solve(g(x)=2,x)", "x=−√(2) or x=1"),
			("∫(g(x),x)", "piecewise(x^3/3,x≤1,x^2-2/3,1<x≤3,6*x-29/3,x>3)"),
			("∫(g(x),x,0,4)", "43/3"),
			("∫(g(x),x,4,0)", "−43/3"),
			("d(g(x),x)", "piecewise(2*x,x<1,2,1<x<3,0,x>3)"),
			("s(x):=when(x=0,1,sin(x)/x)", "Done"),
			("d(s(x),x)", "(x*cos(x)-sin(x))/x^2"),
			("∫(when(x>0,1/x,1),x)", "piecewise(x,x<0,ln(abs(x)),x>0)"),
			("∫(when(x>0,cos(x),1),x)", "piecewise(x,x≤0,sin(x),x>0)"),
			("limit(g(x),x,1)", "undef"),
			("limit(g(x),x,1,0)", "undef"),
			("limit(g(x),x,1,1)", "2"),
			("limit(g(x),x,1,−1)", "1"),
			("limit(g(x),x,3)", "6"),
			("limit(g(x),x,0)", "0"),
			("d(when(x>0,x^2,x^3),x)", "piecewise(2*x,x>0,3*x^2,x≤0)"),
			("d(when(x>2,x^2,3*x),x)", "piecewise(2*x,x>2,3,x<2)"),
			("d(when(x=1,1,x^2),x)", "2*x"),
			("d(when(x>0,x^2,x^3),x,2)", "piecewise(2,x>0,6*x,x<0)"),
			("x:=3", "3"),
			("solve(when(x>0,x^2,x)=4,x)", "x=2"),
			("solve(g(x)=2,x)", "x=−√(2) or x=1"),
			("∫(when(x>0,x^2,x),x)", "9"),
			("d(when(x>0,x^2,x),x)", "6"),
			("x", "3"),
			("DelVar x", "Done"),
			("d(piecewise(x^2,x<2,3*x,x≥2),x)|x=2", "undef"),
		],
	);
}

/// `or`, `xor` and the like with a side that is decided leave the other one.
#[test]
fn logic_with_a_decided_side() {
	session(
		&DisplaySettings::default(),
		&[
			("false or y>2", "y>2"),
			("b or false", "b"),
			("true or b", "true"),
			("x>5 or y>2|x=2", "y>2"),
			("not(x>5 or y>2)|x=2", "y≤2"),
			("f(x,y):=x>5 or y>2", "Done"),
			("f(2,y)", "y>2"),
			("f(6,y)", "true"),
			("when(x>5 or y>2,1,0)|x=2", "piecewise(1,y>2,0,y≤2)"),
			("when(x=1 or y=2,1,0)|x=2", "piecewise(1,y=2,0,y≠2)"),
			("piecewise(1,x=1 or y=2,3,x=5,4)|x=5", "piecewise(1,y=2,3,y≠2)"),
			("b xor true", "not b"),
			("false xor y>2", "y>2"),
			("y>2 xor z>3", "y>2 and z≤3 or y≤2 and z>3"),
			("y>2 nor false", "y≤2"),
			("true ⇒ b", "b"),
			("a ⇔ b", "not a and not b or a and b"),
			("not(y=2)", "y≠2"),
			("g(x,y):=x>5 xor y=2", "Done"),
			("g(2,y)", "y=2"),
			("g(6,y)", "y≠2"),
			("{true,false} xor {true,true}", "{false,true}"),
			("x≥5 xor x≥3", "3≤x<5"),
			("b or not b", "true"),
			("x=1 and x≠1", "false"),
			("solve(x^2=4 and x≠2,x)", "x=−2"),
			("solve(x^2=2 and x≠√(2),x)", "x=−√(2)"),
			("solve(x^2=2,x)|x≠√(2)", "x=−√(2)"),
			("solve(a*x=1 and a≠0,x)", "x=1/a and a≠0"),
			("solve(x>2 and x≠3,x)", "x>2 and x≠3"),
			("solve(√(x)≠2,x)", "x≠4"),
		],
	);
}

/// Exact numbers that are equal count as equal: √(2)*√(8) is 4, though its decimals are 3.99….
#[test]
fn exact_numbers_that_are_equal() {
	session(
		&DisplaySettings::default(),
		&[
			("when(√(2)*√(3)=√(6),1,2)", "1"),
			("when(1/√(2)=√(2)/2,1,2)", "1"),
			("when(sin(1)^2+cos(1)^2=1,1,2)", "1"),
			("when({√(2)*√(3)}={√(6)},1,2)", "1"),
			("√(2)*√(3)≠√(6)", "false"),
			("√(10^30+1)=10^15", "false"),
			("ln(8)=3*ln(2)", "true"),
			("{√(2)*√(8),4}={4,4}", "{true,true}"),
			("g(x):=when(x*√(2)=2,1,0)", "Done"),
			("g(√(2))", "1"),
			("floor(√(2)*√(8))", "4"),
			("iPart(√(3)*√(12))", "6"),
			("fPart(√(2)*√(8))", "0"),
			("ceiling(1/(√(2)-1)-√(2))", "1"),
			("floor(sin(1)^2+cos(1)^2)", "1"),
			("floor(10^20*√(2))", "141421356237309504880"),
			("iPart(−√(10))", "−3"),
			("mod(√(2)*√(8),4)", "0"),
			("mod(ln(8),ln(2))", "0"),
			("remain(√(10),2)", "√(10)-2"),
			("k(x):=floor(x)", "Done"),
			("k(ln(8)/ln(2))", "3"),
			("Σ(k,k,1,√(2)*√(8))", "10"),
			("seq(k,k,1,√(2)*√(8))", "{1,2,3,4}"),
			("isPrime(√(2)*√(2))", "true"),
		],
	);
}

/// Commands with roots, logarithms and powers of ℯ.
#[test]
fn commands_with_irrational_numbers() {
	session(
		&DisplaySettings::default(),
		&[
			("ln(4)", "2*ln(2)"),
			("ln(4/9)", "2*ln(2/3)"),
			("solve(@e^x=4,x)", "x=2*ln(2)"),
			("@e^(2*ln(3))", "9"),
			("@e^(ln(2)/2)", "√(2)"),
			("@e^(x*ln(2))", "2^x"),
			("@e^(ln(2)/3+x)", "2^(1/3)*@e^x"),
			("@e^(2*ln(x))", "x^2"),
			("log(12,2)", "log(12,2)"),
			("log(√(2),2)", "1/2"),
			("gcd(√(2),2)", "gcd(√(2),2)"),
			("gcd(x,2)", "gcd(x,2)"),
			("gcd(√(2)*√(18),4)", "2"),
			("gcd({6,8},{4,12})", "{2,4}"),
			("gcd({x,8},{4})", "Error: Dimension mismatch"),
			("lcm(1/2,1/3)", "1"),
			("isPrime(2.5)", "false"),
			("isPrime(√(2))", "Error: Domain error"),
			("isPrime(x)", "isPrime(x)"),
			("sign(√(2)-1)", "1"),
			("sign({√(2),−2,1.5})", "{1,−1,1.}"),
			("seq(k,k,1,√(10))", "{1,2,3}"),
			("seq(k,k,√(2),4)", "{√(2),√(2)+1,√(2)+2}"),
			("seq(k,k,1/2,3)", "{1/2,3/2,5/2}"),
			("Σ(√(2)^k,k,0,∞)", "∞"),
			("Σ(1/k,k,1,∞)", "Σ(1/k,k,1,∞)"),
			("Σ((1/2)^k,k,0,∞)", "2"),
			("nSolve(t^2=4,t)", "2."),
			("nSolve(t^2=4,t)|t<0", "−2."),
			("nSolve(cos(t)=0,t)", "1.5708"),
			("nSolve(t^4-5*t^2+4=0,t)", "1."),
			("nSolve(t^3-t=0,t)", "0."),
			("nSolve(1/(t-1)=2,t)", "1.5"),
			("nSolve(t^2-t-6=0,t)", "−2."),
			("sortA({3,1,2})", "Error: Argument must be a variable name."),
			("randSeed(5)", "Done"),
			("b:={3,1,2}", "{3,1,2}"),
			("sortA(b)", "Done"),
			("b", "{1,2,3}"),
		],
	);
}

/// A name with a number in it gives the answer of the number typed in.
#[test]
fn stored_numbers_answer_as_typed_ones() {
	session(
		&DisplaySettings::default(),
		&[
			("u:=8", "8"),
			("log(u,2)", "3"),
			("ln(u)", "3*ln(2)"),
			("log(2,u)", "1/3"),
			("solve(u=2,u)", "u=2"),
			("Σ(u,u,1,3)", "6"),
			("seqGen(u(n-1)^2/n,n,u,{1,5},{2})", "{2,2,4/3,4/9,16/405}"),
			("seqn(u(n-1)+2,{3},5)", "{3,5,7,9,11}"),
			("f(x):=log(x,2)", "Done"),
			("f(u)", "3"),
			("u:=0", "0"),
			("ln(u)", "undef"),
			("u:=5+2@i", "5+2*@i"),
			("conj(u)", "5-2*@i"),
			("u^2", "21+20*@i"),
			("u:=[[1,2][3,4]]", "[[1,2][3,4]]"),
			("2^u", "[[10.4827,14.1519][21.2278,31.7106]]"),
			("{√(2),1.5}", "{√(2),1.5}"),
		],
	);
}

/// An element of a list without a value keeps its index.
#[test]
fn elements_of_unknown_lists() {
	session(
		&DisplaySettings::default(),
		&[
			("a[1]+1", "a[1]+1"),
			("a[k]", "a[k]"),
			("a[2*k+1]", "a[2*k+1]"),
			("m[1,2]+m[2,1]", "m[2,1]+m[1,2]"),
			("solve(a[1]*x=2,x)", "x=2/(a[1])"),
			("when(a[1]=2,1,0)", "piecewise(1,a[1]=2,0,a[1]≠2)"),
			("a:={5,7}", "{5,7}"),
			("a[1]+1", "6"),
		],
	);
}

/// solve and zeros give real solutions in every complex format; cSolve gives the others.
#[test]
fn solve_is_real_in_every_complex_format() {
	session(
		&DisplaySettings {
			complex: ComplexFormat::Rectangular,
			..DisplaySettings::default()
		},
		&[
			("solve(x^2=-1,x)", "false"),
			("solve(x^2+2*x+5=0,x)", "false"),
			("zeros(x^2+1,x)", "{}"),
			("solve(x^2=4,x)", "x=−2 or x=2"),
			("solve(x=2*@i,x)", "x=2*@i"),
			("cSolve(x^2=-1,x)", "x=@i or x=−@i"),
		],
	);
}

/// An unknown that a system leaves free is an arbitrary constant.
#[test]
fn a_free_unknown_of_a_system_is_a_constant() {
	session(
		&DisplaySettings::default(),
		&[
			("solve(x+y=3 and 2*x+2*y=6,{x,y})", "x=3-@c1 and y=@c1"),
			("linSolve({x+y=3,2*x+2*y=6},{x,y})", "{3-@c2,@c2}"),
			("linSolve({x+y=3,x+y=4},{x,y})", "\"No solution found\""),
			("linSolve({x+y=3,x-y=1},{x,y})", "{2,1}"),
			("solve(x+y=3 and x-y=1,{x,y})", "x=2 and y=1"),
		],
	);
}

/// What stands around the unknown is undone with TI's conditions, and a factor without the unknown may be 0 too.
#[test]
fn equations_with_a_parameter_keep_their_conditions() {
	session(
		&DisplaySettings::default(),
		&[
			("solve(abs(x-1)=a,x)", "x=1-a and a≥0 or x=a+1 and a≥0"),
			("solve(y^(3/4)=t,y)", "y=t^(4/3) and t≥0"),
			("solve(y^(2/3)=t,y)", "y=−t^(3/2) and t≥0 or y=t^(3/2) and t≥0"),
			("solve(x^(2/4)=a,x)", "x=a^2 and a≥0"),
			("solve(√(x+1)=a,x)", "x=a^2-1 and a≥0"),
			("solve(@e^x=a,x)", "x=ln(a) and a>0"),
			("solve(a*x=0,x)", "x=0 or a=0"),
			("solve(a*x=b*x,x)", "x=0 or a-b=0"),
			("solve(a*(x-1)*(x-2)=0,x)", "x=1 or x=2 or a=0"),
			("solve(a*(@e^x+x)=0,x)", "x=−0.567143 or a=0"),
			("solve(-abs(x)=a,x)", "x=a and a≤0 or x=−a and a≤0"),
			("solve(a*abs(x)=a,x)", "x=−1 or x=1 or a=0"),
			("solve(abs(x)=a^2,x)", "x=−a^2 or x=a^2"),
			("solve(√(√(x)+1)=a,x)", "x=(a^2-1)^2 and a≥0 and a^2-1≥0"),
			("zeros(abs(x)-a,x)", "{piecewise(−a,a≥0),piecewise(a,a≥0)}"),
			("a:=2", "2"),
			("solve(abs(x)=a,x)", "x=−2 or x=2"),
			("a:=-2", "−2"),
			("solve(abs(x)=a,x)", "false"),
		],
	);
}

/// approx() has all its digits where large terms cancel.
#[test]
fn approx_keeps_its_digits() {
	session(
		&DisplaySettings::default(),
		&[
			("approx(∫(x^20*@e^(-x),x,0,1))", "0.01835"),
			("approx(∫(x^15*sin(x),x,0,1))", "0.05044"),
			("approx(∫(x^40,x,0,√(2)-1))", "4.93643E-18"),
			("approx(∑((√(2)-1)^k,k,30,40))", "5.61001E-12"),
			("approx(∑(1/k,k,1,1000))", "7.48547"),
			("approx(solve(x^2-10^9*x+1=0,x))", "x=1.E-9 or x=1.E9"),
			("approx(√(2)*x+x^3/3)", "0.333333*x^3+1.41421*x"),
			("approx(∫(x^50*sin(x),x,0,1))", "0.01629"),
			("approx(∫(x^120*@e^(-x),x,0,1))", "0.003065"),
			// Roots far below and above 1 are not taken for 0 or for one another.
			("factor(x^2+1.E-20)", "x^2+1.E-20"),
			("factor(x^2-1.E-20)", "(x-1.E-10)*(x+1.E-10)"),
			("factor(x^2-2.E-10*x+1.E-20)", "(x-1.E-10)^2"),
			("factor(x^2-1000000000.*x+1)", "(x-1.E-9)*(x-1.E9)"),
			("factor((x-1.1)^3*(x+2))", "(x+2.)*(x-1.1)^3"),
			("polyRoots({1.,-2.E-10,1.E-20})", "{1.E-10,1.E-10}"),
			("polyRoots({1,0,1.E-20})", "{}"),
			("∫({1,2,3}*x,x,0,1)", "{1/2,1,3/2}"),
			("∫({x,x^2}*2,x,0,1)", "{1,2/3}"),
			("solve(x^2+100000000.*x+1=0,x)", "x=-1.E8 or x=-1.E-8"),
			("zeros(x^2+100000000.*x+1,x)", "{-1.E8,-1.E-8}"),
			("expand((x+1)*(x+1.E-20))", "x^2+x+1.E-20"),
			("propFrac((x^2+1.E-20)/x)", "x+1.E-20/x"),
			("comDenom(1/x+1.E-20/x^2)", "(x+1.E-20)/x^2"),
			("comDenom(1.5/(x+1)+2/x)", "(3.5*x+2.)/(x^2+x)"),
			("comDenom(1/(x+0.5)+1)", "(x+1.5)/(x+0.5)"),
			("propFrac(2.5)", "2.+0.5"),
			("propFrac((2.5*x^2+0.5*x+1)/(x+1))", "3./(x+1)+2.5*x-2."),
			("polyRemainder(x^2+1.E-20,x)", "1.E-20"),
			("taylor(1.E-20*sin(x),x,1)", "1.E-20*x"),
			("taylor(sin(0.5*x),x,3)", "0.5*x-0.020833*x^3"),
			("taylor(1/(x*(x-0.5)),x,3)", "taylor(1/(x*(x-0.5)),x,3,0)"),
		],
	);
}

/// TI's answers for commands on lists, matrices and relations.
#[test]
fn expression_commands_answer_each_element() {
	let rows = [
		("expand({(x+1)^2,(x+2)^2})", "{x^2+2*x+1,x^2+4*x+4}"),
		("expand({(x+1)^2,(x+2)^2},x)", "{x^2+2*x+1,x^2+4*x+4}"),
		("expand([[(x+1)^2,1][2,(x+2)^2]])", "[[x^2+2*x+1,1][2,x^2+4*x+4]]"),
		("expand(sin({x+y,2*x}))", "{sin(x+y),sin(2*x)}"),
		("expand({x*(x+1),\"a\"})", "{x^2+x,\"a\"}"),
		("expand({})", "{}"),
		("factor(expand({(x+1)^2,(x+2)^2}))", "{(x+1)^2,(x+2)^2}"),
		("factor(x^2-1<0)", "(x-1)*(x+1)<0"),
		("cFactor([[x^2+1,x^2+4]])", "[[(x-@i)*(x+@i),(x-2*@i)*(x+2*@i)]]"),
		("comDenom({1/x+1,1/x+2})", "{(x+1)/x,(2*x+1)/x}"),
		("comDenom(1/x+1=2)", "(x+1)/x=2"),
		("comDenom([[1/x+1,1/x][1,2]])", "[[(x+1)/x,1/x][1,2]]"),
		("propFrac({(x+1)/x,(x+2)/x})", "{1/x+1,2/x+1}"),
		("propFrac({7/3,8/3})", "{2+1/3,2+2/3}"),
		("propFrac((x+1)/x=2)", "1/x+1=2"),
		("propFrac((x^3+x+1)/x^2)", "x+1/x+1/x^2"),
		("tExpand([[sin(2*x),cos(2*x)]])", "[[2*sin(x)*cos(x),2*(cos(x))^2-1]]"),
		("tCollect({sin(x)^2,cos(x)^2})", "{-(cos(2*x)-1)/2,(cos(2*x)+1)/2}"),
		("taylor({sin(x),cos(x)},x,3)", "{x-x^3/6,1-x^2/2}"),
		("dominantTerm({sin(x),cos(x)},x)", "{x,1}"),
		("nDerivative({x^2,x^3},x=1)", "{2,3}"),
		("∫([[x,x^2]],x,0,1)", "[[1/2,1/3]]"),
		("polyGcd({x^2-1},x-1)", "Error: Argument cannot be a list or matrix"),
		(
			"polyDegree({x^2-1,x^3-x},x)",
			"Error: Argument cannot be a list or matrix",
		),
		("fMin({x^2,x^2+x},x)", "Error: Argument must be an expression"),
	];
	session(&DisplaySettings::default(), &rows);
	if !giac() {
		return;
	}
	let (mut cas, s) = (engine(), DisplaySettings::default());
	show(&mut cas, &s, "l:={(x+1)^2,x^2+x}");
	session_step(&mut cas, &s, "expand(l)", "{x^2+2*x+1,x^2+x}");
	session_step(&mut cas, &s, "∫(l,x,0,1)", "{7/3,5/6}");
	session_step(&mut cas, &s, "expand(seq((x+k)^2,k,1,2))", "{x^2+2*x+1,x^2+4*x+4}");
}

/// A fraction of numbers with over 300 digits is divided before it becomes a decimal.
#[test]
fn long_fractions_have_a_decimal_value() {
	if !giac() {
		return;
	}
	let (mut cas, s) = (engine(), DisplaySettings::default());
	show(&mut cas, &s, "h:=∑(1/k,k,1,1000)");
	for (input, want) in [
		("∑(1/k,k,1,1000)*1.", "7.48547"),
		("ln(10^(-400))*1.", "-921.034"),
		("∫(h*x,x,0,1)*1.", "3.74274"),
		("∫(h*x,x,0,1.)", "3.74274"),
		("d(h*x^2,x)|x=1.", "14.9709"),
		("nSolve(h*x=1,x)", "0.133592"),
		("solve(h*x=1.,x)", "x=0.133592"),
		// h is the variable of the sum, not its value.
		("∑(h*1.,h,1,3)", "6."),
		("1/0.", "undef"),
		("{1/0.,1/3}", "{undef,1/3}"),
	] {
		session_step(&mut cas, &s, input, want);
	}
}

/// Approximate mode gives the decimal value of the exact answer; whole exponents stay whole.
#[test]
fn approximate_mode_is_the_value_of_the_exact_answer() {
	session(
		&DisplaySettings {
			calculation: CalculationMode::Approximate,
			..DisplaySettings::default()
		},
		&[
			("√(x^2)", "abs(x)"),
			("√(x^2)|x=-3", "3."),
			("(x^2)^(1/2)+x|x=-5", "0."),
			("(x^4)^(1/4)|x=-2", "2."),
			("d(√(x^2),x)|x=-2", "-1."),
			("polyRemainder(x^3+1,x-2)", "9."),
			("polyCoeffs(3*x^2-2*x+1,x)", "{3.,-2.,1.}"),
			("∫(x^2,x)", "0.333333*x^3"),
			("d(1/x,x)", "(-1.)/(x^2)"),
			("expand((x+1.5)^2)", "x^2+3.*x+2.25"),
			("factor(x^2-2.25)", "(x-1.5)*(x+1.5)"),
			("limit(x*sin(π/x),x,∞)", "3.14159"),
			("dominantTerm(@e^(-1/z),z)", "dominantTerm(@e^((-1.)/z),z,0.)"),
			("tan⁻¹(tan(x))|x=1", "1."),
			("sin⁻¹(sin(x))|x=3", "0.141593"),
			("Σ(1/k^2,k,1,∞)", "1.64493"),
			("Σ(1/k^2,k,1,1000)", "1.64393"),
			("Σ(√(k),k,1,1000)", "21097.5"),
			("∏(√(k),k,1,30)", "1.62866ᴇ16"),
			("∫(x^20*@e^(-x),x,0,1)", "0.01835"),
			("∫(√(x^2),x,-1,1)", "1."),
			("propFrac(7/3)", "2.+0.333333"),
			("polyDegree(x^3+1,x)", "3."),
			("exact(0.333)", "333/1000"),
			("solve(x^2=2,x)", "x=-1.41421 or x=1.41421"),
			("solve(x^2-10^9*x+1=0,x)", "x=1.E-9 or x=1.E9"),
			("∏(1+1/k^2,k,1,300)", "3.66387"),
			("∏(k/(k+1),k,1,1000)", "0.000999"),
			("factor(x^3-1.5*x^2)", "x^2*(x-1.5)"),
			("factor(x^2-2.25,y)", "x^2-2.25"),
			("0.75▶approxFraction(0.00001)", "3/4"),
			("factor(x^2+x/4+5)", "x^2+0.25*x+5."),
			("factor(x^4-3)", "(x-1.31607)*(x+1.31607)*(x^2+1.73205)"),
		],
	);
}

#[test]
fn a_function_or_a_list_that_names_a_formula_answers_as_the_formula() {
	if !giac() {
		return;
	}
	let (mut cas, s) = (engine(), DisplaySettings::default());
	for formula in [
		"x=-2 or x=2",
		"x=-2 and y=2",
		"x=2 xor y=2",
		"x=2 nor y=2",
		"x=2 nand y=2",
		"x=2 ⇒ y=2",
		"x=2 ⇔ y=2",
		"not (x=2 or y=2)",
		"x<1 or x>5",
		"x>1 xor x<5",
		"x>1 ⇒ y<5",
		"{x=1 or x=5,2}",
		"[[x,1][y=2,x>1 or y>1]]",
		"when(x<1 or x>5,1,2)",
		"floor(x/2)",
		"iPart(x/2)",
		"mod(x,3)",
		"gcd(x,4)",
		"log(x,2)",
		"ln(x^2)",
		"isPrime(x)",
		"solve(y^2=x,y)",
		"cSolve(y^2=x,y)",
	] {
		for x in ["DelVar x", "x:=3"] {
			let mut get = |entry: &str| show(&mut cas, &s, entry);
			get("DelVar x");
			get(&format!("v:={formula}"));
			for define in ["f(t):=v", "g(t):={v,t}", "h(t):=when(t>0,v,0)", "p(t):=f(t)"] {
				assert_eq!(get(define), "Done", "{formula}");
			}
			get(x);
			// A list or a matrix in a list is TI's error.
			let (want, list) = (get("v"), get("{v,1}"));
			let bad = |text: &str| text.contains("__") || text.contains("Unsupported");
			assert!(
				!bad(&want) && !want.contains("Error") && !bad(&list),
				"{formula}: {want}, {list}"
			);
			get("m:=f(1)");
			for (entry, want) in [
				("f(1)", &want),
				("h(1)", &want),
				("p(1)", &want),
				("m", &want),
				("g(1)", &list),
			] {
				assert_eq!(&get(entry), want, "{entry} with v:={formula}, {x}");
			}
		}
	}
}

#[test]
fn a_function_may_name_a_formula_with_a_variable_of_its_own() {
	session(
		&DisplaySettings::default(),
		&[
			("sol:=solve(x^2=4,x)", "x=-2 or x=2"),
			("f(t):=sol|x=t", "Done"),
			("f(2)", "true"),
			("f(3)", "false"),
			("f(t):=string(sol)", "Done"),
			("f(1)", "\"x=−2 or x=2\""),
			// A function that calls itself.
			("f(n):=when(n=0,sol,f(n-1))", "Done"),
			("f(3)", "x=-2 or x=2"),
			("f(n):=when(n=0,y=1,f(n-1))", "Done"),
			("f(3)", "y=1"),
			("v:=mod(x,3)", "-3*floor(x/3)+x"),
			("f(n):=when(n<2,v,f(n-1)+f(n-2))", "Done"),
			("f(5)", "-24*floor(x/3)+8*x"),
			("c:=x^2", "x^2"),
			("f(z):=c|x=z", "Done"),
			("f(3)", "9"),
			("f(z):=d(c,x)|x=z", "Done"),
			("f(3)", "6"),
			("f(z):=c+z|x=z", "Done"),
			("f(x+1)", "x^2+3*x+2"),
		],
	);
}

#[test]
fn a_condition_in_a_list_or_a_branch_stays() {
	session(
		&DisplaySettings::default(),
		&[
			("{x=1 and y=5,2}", "{x=1 and y=5,2}"),
			("when(1>0,x=2 and y≠2 or x≠2 and y=2,0)", "x=2 and y≠2 or x≠2 and y=2"),
			("right({x=1 or x=5,2})", "{x=1 or x=5,2}"),
			("x:=3", "3"),
			("{x=1 and y=5,2}", "{false,2}"),
			("{x=3 and y=5,x=3 or y=5}", "{y=5,true}"),
			("when(1>0,x=3 and y=2,0)", "y=2"),
		],
	);
}

#[test]
fn a_list_as_a_bound_of_a_sum() {
	session(
		&DisplaySettings::default(),
		&[
			("Σ(k,k,1,{2,3})", "{3,6}"),
			("Σ(k,k,{1,2},3)", "{6,5}"),
			("Σ(k,k,{1,2},{3,4})", "{6,9}"),
			("Π(k,k,{1,2},4)", "{24,24}"),
			("b:={2,3}", "{2,3}"),
			("Σ(k,k,1,2*b)", "{10,21}"),
		],
	);
}

/// `sum:=3` would take `sum` away from every page of the problem. TI's errors, by their codes.
#[test]
fn a_store_takes_no_built_in_name() {
	if !giac() {
		return;
	}
	let mut cas = engine();
	let s = DisplaySettings::default();
	let code = |cas: &mut GiacCas, entry: &str| {
		let n = parse(entry).unwrap_or_else(|e| panic!("{entry}: {e:?}"));
		cas.evaluate(&n, &s).map_or_else(|e| e.code(), |_| 0)
	};
	let seventeen = "a".repeat(17);
	for (entry, want) in [
		("sin:=5", 680),
		("5→sum", 680),
		("{1}→mean", 680),
		("sum[1]:=5", 680),
		("nCr:=2", 680),
		("disp:=2", 910),
		("if:=2", 910),
		("π:=3", 620),
		("true:=1", 620),
		("undef:=1", 620),
		("sin(x):=x", 620),
		("ans:=4", 1080),
		("_a:=1", 870),
		(&format!("{seventeen}:=1"), 990),
		(&format!("Define {seventeen}=1"), 990),
		(&format!("{}:=1", "a".repeat(16)), 0),
		("stat:=3", 0),
		("tvm.n:=3", 0),
		("e:=3", 0),
		("i:=3", 0),
		("inf:=2", 0),
		("time:=2", 0),
		("xmin:=3", 0),
	] {
		assert_eq!(code(&mut cas, entry), want, "{entry}");
	}
	assert_eq!(show(&mut cas, &s, "sum({1,2})"), "3");
	// A document of an older version that has such a name keeps working with it.
	let value = |v: &str| nspire_cas::Definition::Value(parse(v).unwrap());
	for name in ["mean", &seventeen] {
		cas.define(name, value("4"), &s).unwrap();
		session_step(&mut cas, &s, &format!("{name}:={name}+1"), "5");
	}
}

/// Giac takes a vector for a polynomial, so that vector+5 changes its last element only.
#[test]
fn a_number_goes_to_each_element_of_a_list_that_a_function_gives() {
	if !giac() {
		return;
	}
	session(
		&DisplaySettings::default(),
		&[
			("seq(y^i,i,1,3)+5", "{y+5,y^2+5,y^3+5}"),
			("5-seq(y^i,i,1,3)", "{5-y,5-y^2,5-y^3}"),
			("seq(y^i,i,1,3)^2", "{y^2,y^4,y^6}"),
			("2/seq(y^i,i,1,3)", "{2/y,2/y^2,2/y^3}"),
			("zeros(x^2-a,x)+y", "{y+√(a),y-√(a)}"),
			("polyRoots(x^2-3*x+2,x)+y", "{y+1,y+2}"),
			("newList(3)+y", "{y,y,y}"),
			("ΔList({y,2,5})+1", "{3-y,4}"),
			("∫({x^2,x},x)+1", "{x^3/3+1,x^2/2+1}"),
			("factor({y^2-1,2})+1", "{(y-1)*(y+1)+1,3}"),
			("w(t):=seq(t^i,i,1,3)", "Done"),
			("w(y)+5", "{y+5,y^2+5,y^3+5}"),
			("g(t):=t+1", "Done"),
			("g(w(y))", "{y+1,y^2+1,y^3+1}"),
			("g(seq(y^i,i,1,2))", "{y+1,y^2+1}"),
			("seq(seq(i*j*y,i,1,2),j,1,2)+1", "[[y+1,2*y][2*y,4*y+1]]"),
			// A number goes to the diagonal of a square matrix and to no other matrix.
			("[[x,1][1,x]]-1", "[[x-1,1][1,x-1]]"),
			("[[x,x+1]]+1", "Error: Dimension mismatch"),
			("1-[[x][1]]", "Error: Dimension mismatch"),
			("q:=[[1,x]]", "[[1,x]]"),
			("2*q+1", "Error: Dimension mismatch"),
			("2*q-[[x,1]]", "[[2-x,2*x-1]]"),
		],
	);
}
