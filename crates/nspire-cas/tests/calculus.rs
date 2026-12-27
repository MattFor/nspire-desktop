//! Sums, products, integrals, limits and trigonometric inequalities, compared with numbers: a closed form with the
//! sum itself, an integral with a quadrature, an antiderivative with its slope, a solution set with the relation at
//! many points. The entries are random, the same in each run. Without Giac the tests pass.

use nspire_cas::{Cas, CasError, GiacCas, locate_giac};
use nspire_math::eval::{CompiledFunction, Environment, NoEnvironment, Value, compile, evaluate};
use nspire_math::format::{AngleMode, CalculationMode, DisplaySettings};
use nspire_math::{BinaryOp, Constant, MathNode, parse, to_linear};

const ANGLES: [AngleMode; 3] = [AngleMode::Radian, AngleMode::Degree, AngleMode::Gradian];

/// Starts the name of an arbitrary integer.
const COUNT: char = '\u{F042}';

struct Random(u64);

impl Random {
	fn below(&mut self, n: u64) -> u64 {
		self.0 = self
			.0
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1_442_695_040_888_963_407);
		(self.0 >> 33) % n
	}
	fn from(&mut self, lo: i64, hi: i64) -> i64 {
		lo + self.below((hi - lo + 1) as u64) as i64
	}
	fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
		of[self.below(of.len() as u64) as usize]
	}
}

/// A session in which n is a number.
struct Count(i64);

impl Environment for Count {
	fn variable(&self, name: &str) -> Option<Value> {
		let count = MathNode::int(self.0.unsigned_abs());
		let value = evaluate(&count, &NoEnvironment, &DisplaySettings::default());
		value.ok().filter(|_| name == "n")
	}
}

struct Session {
	cas: GiacCas,
	settings: DisplaySettings,
}

impl Session {
	fn new(angle: AngleMode) -> Option<Self> {
		locate_giac()?;
		Some(Session {
			cas: GiacCas::new(),
			settings: DisplaySettings {
				angle,
				..DisplaySettings::default()
			},
		})
	}
	fn ask(&mut self, entry: &str) -> Result<MathNode, CasError> {
		let node = parse(entry).unwrap_or_else(|e| panic!("{entry}: {e}"));
		self.cas.evaluate(&node, &self.settings).map(|o| o.value)
	}
	fn text(&mut self, entry: &str) -> String {
		match self.ask(entry) {
			Ok(v) => to_linear(&v),
			Err(e) => e.display(),
		}
	}
	fn function(&self, n: &MathNode, x: &str) -> Option<CompiledFunction> {
		compile(n, x, &NoEnvironment, self.settings.angle).ok()
	}
}

fn close(a: f64, b: f64, tolerance: f64) -> bool {
	(a - b).abs() <= tolerance * (1.0 + a.abs().max(b.abs()))
}

/// An answer with an arbitrary integer in it, for the integers from −9 to 9.
fn periods(text: &str) -> Vec<MathNode> {
	let mut pieces = text.split(COUNT);
	let first = pieces.next().unwrap_or_default();
	let rest: Vec<&str> = pieces
		.map(|p| p.trim_start_matches(|c: char| c.is_ascii_digit()))
		.collect();
	let range = if rest.is_empty() { 0..=0 } else { -9..=9 };
	range
		.map(|v| {
			let one = rest.iter().fold(first.to_owned(), |t, p| format!("{t}({v}){p}"));
			parse(&one).expect("an answer")
		})
		.collect()
}

/// Whether `n` holds a call of a function whose name starts so.
fn calls(n: &MathNode, name: &str) -> bool {
	to_linear(n).contains(name)
}

#[test]
fn closed_forms_equal_their_sums() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	let mut r = Random(20_261);
	let mut closed = 0;
	for case in 0..90 {
		let (a, b, c) = (r.from(-4, 4), r.from(1, 5), r.from(-6, 6));
		let term = match r.below(9) {
			0 => format!("{a}*k+{c}"),
			1 => format!("(k+{b})-(k+{a})"),
			2 => format!("{a}*k^2-k*(k+{c})"),
			3 => format!("1/(k+{b})-1/(k+{})", b + 1),
			4 => format!("{b}^k"),
			5 => format!("k*{b}^k+{c}"),
			6 => format!("1/(k+{b})"),
			7 => format!("(k+1)^2-(k+{c})^2"),
			_ => format!("{c}-(k+{a})"),
		}
		.replace("+-", "-")
		.replace("--", "+");
		let product = r.below(3) == 0;
		let low = r.from(0, 3);
		let sign = if product { "∏" } else { "Σ" };
		let entry = format!("{sign}({term},k,{low},n)");
		let answer = session
			.ask(&entry)
			.unwrap_or_else(|e| panic!("{entry}: {}", e.display()));
		if calls(&answer, "∑(") || calls(&answer, "∏(") || calls(&answer, "Π(") {
			continue;
		}
		let f = session
			.function(&parse(&term).expect("a term"), "k")
			.expect("a function");
		closed += 1;
		// A product with a zero further on is that zero, as in TI.
		if product && (low..1000).any(|k| f.eval(k as f64) == 0.0) {
			continue;
		}
		for n in low..low + 6 {
			let terms = (low..=n).map(|k| f.eval(k as f64));
			let direct = if product { terms.product::<f64>() } else { terms.sum() };
			let got = match evaluate(&answer, &Count(n), &session.settings) {
				Ok(Value::Number(v)) => v.to_f64(),
				// (n+1/3)! is the engine's.
				_ => {
					let text = session.text(&format!("approx(({})|n={n})", to_linear(&answer)));
					let number = parse(&text).ok().and_then(|t| session.function(&t, "k"));
					number
						.unwrap_or_else(|| panic!("{entry} is {} at n={n}: {text}", to_linear(&answer)))
						.eval(0.0)
				}
			};
			let close = |a: f64, b: f64, by: f64| close(a, b, if calls(&answer, "!") { 1e-4 } else { by });
			assert!(
				close(got, direct, 1e-9),
				"case {case}: {entry} is {} at n={n}: {got} for {direct}",
				to_linear(&answer)
			);
		}
	}
	assert!(closed > 40, "only {closed} closed forms");
}

/// A random integrand of `x` with functions of angles.
fn integrand(r: &mut Random) -> String {
	let (a, b) = (r.from(1, 3), r.from(-3, 3));
	let f = r.pick(&["sin", "cos", "tan", "sec", "csc", "cot"]);
	let g = r.pick(&["sin", "cos"]);
	match r.below(10) {
		0 => format!("{a}*{f}(x)"),
		8 => format!("1/({a}+1+{g}(x))"),
		9 => format!("1/(1+{a}*{g}(x)^2)"),
		1 => format!("{f}({a}*x)"),
		2 => format!("{f}(x)^2"),
		3 => format!("x*{g}({a}*x)+({b})"),
		4 => format!("sin(x)^{a}*cos(x)"),
		5 => format!("1/(x^2+{a})"),
		6 => format!("{g}(x)+({b})*x^{a}"),
		_ => format!("@e^(x)*{g}(x)"),
	}
}

#[test]
fn antiderivatives_have_the_integrand_as_slope() {
	for angle in ANGLES {
		let Some(mut session) = Session::new(angle) else { return };
		let mut r = Random(7);
		// x stays where e^x and the angle units keep their digits.
		let (unit, h) = if angle == AngleMode::Radian {
			(1.0, 1e-4)
		} else {
			(9.0, 1e-3)
		};
		for _ in 0..50 {
			let f = integrand(&mut r);
			let entry = format!("∫({f},x)");
			let answer = session
				.ask(&entry)
				.unwrap_or_else(|e| panic!("{entry}: {}", e.display()));
			let (Some(f), Some(g)) = (
				session.function(&parse(&f).expect("an integrand"), "x"),
				session.function(&answer, "x"),
			) else {
				panic!("{entry} {angle:?}: {}", to_linear(&answer));
			};
			for x in [0.31, 0.77, 1.19] {
				let x = x * unit;
				let slope = (g.eval(x + h) - g.eval(x - h)) / (2.0 * h);
				assert!(
					close(slope, f.eval(x), 1e-4),
					"{entry} {angle:?} is {}: slope {slope} for {} at {x}",
					to_linear(&answer),
					f.eval(x)
				);
			}
		}
	}
}

#[test]
fn integrals_over_a_pole_have_no_value() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for (entry, value) in [
		("∫(1/x,x,−1,1)", "undef"),
		("∫(1/x^2,x,−1,1)", "∞"),
		("∫(−1/x^2,x,−1,1)", "−∞"),
		("∫(1/x^2,x,1,−1)", "−∞"),
		("∫(1/(x-1),x,0,2)", "undef"),
		("∫(1/(x-1)^2,x,0,2)", "∞"),
		("∫(1/(x-1)^3,x,0,2)", "undef"),
		("∫(tan(x),x,0,π)", "undef"),
		("∫(1/x,x,0,1)", "∞"),
		("∫(1/x,x,1,∞)", "∞"),
		("∫(x/(x^2+1),x,−∞,∞)", "undef"),
		("∫(1/√(x),x,0,1)", "2"),
		("∫(1/(x^2+1),x,−∞,∞)", "π"),
		("∫(ln(x),x,0,1)", "−1"),
		("2+∫(1/x,x,−1,1)", "undef"),
		("∫(x^(−99/100),x,0,1)", "100"),
		("∫(1/x,x,−a,a)", "undef"),
		("∫(1/(x-a),x,0,2)|a=1", "undef"),
		("∫((@e^(x)-1)/x^2,x,−0.7,2.1)", "undef"),
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
	// Neither a function that is steep beside 0 nor one with a gap has a pole.
	for (entry, value) in [
		("∫((1-@e^(−10^6*x))/x,x,0,1)", 14.392_726_2),
		("∫(−sin(x)/x,x,−1.3,1.3)", -2.367_916_0),
		("∫(sin(x-2)^2/(x-2)^2,x,1,3)", 1.794_679_1),
		("∫(tan((x+0.3)/2)/(x+0.3),x,−0.4,−0.2)", 0.100_027_8),
	] {
		let answer = session.ask(entry).expect(entry);
		let answer = session.function(&answer, "x").expect(entry).eval(0.0);
		assert!(close(answer, value, 1e-6), "{entry} is {answer}");
	}
	let Some(mut session) = Session::new(AngleMode::Degree) else {
		return;
	};
	assert_eq!(session.text("∫(tan(x),x,0,180)"), "undef");
	assert_eq!(session.text("∫(sin(x),x,0,180)"), "360/π");
}

#[test]
fn an_integral_that_starts_beside_a_pole_has_its_value() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for mode in [CalculationMode::Exact, CalculationMode::Auto] {
		session.settings.calculation = mode;
		for k in 3..=12 {
			let e = 10_f64.powi(-k);
			for (entry, value) in [
				(format!("∫(1/r,r,10^(−{k}),1)"), -e.ln()),
				(format!("∫(1/r^2,r,10^(−{k}),1)"), 1.0 / e - 1.0),
				(format!("∫(1/r^2,r,1,10^(−{k}))"), 1.0 - 1.0 / e),
				(format!("∫(1/√(r),r,10^(−{k}),1)"), 2.0 - 2.0 * e.sqrt()),
				(format!("∫(ln(r),r,10^(−{k}),1)"), e - 1.0 - e * e.ln()),
				(format!("∫(1/r^(3/2),r,10^(−{k}),1)"), 2.0 / e.sqrt() - 2.0),
				(format!("∫(1/(r-1)^2,r,1+10^(−{k}),3)"), 1.0 / e - 0.5),
				(format!("∫(1/(r+10^(−{k}))^2,r,0,1)"), 1.0 / e - 1.0 / (1.0 + e)),
				(format!("∫(1/(r-10^(−{k}))^2,r,0,1)"), f64::INFINITY),
				(format!("∫(1/(1+r/10^{k})^2,r,0,∞)"), 1.0 / e),
				(format!("∫(1/r^2,r,10^{k},∞)"), e),
				(format!("∫(1/r,r,10^{k},∞)"), f64::INFINITY),
			] {
				let answer = session.ask(&entry).unwrap_or_else(|e| panic!("{entry}: {e}"));
				let got = match &answer {
					MathNode::Constant(Constant::Infinity) => f64::INFINITY,
					n => compile(n, "x", &NoEnvironment, AngleMode::Radian).map_or(f64::NAN, |f| f.eval(0.0)),
				};
				assert!(
					got == value || (got - value).abs() <= 1e-9 * value.abs(),
					"{entry} is {}, not {value}",
					to_linear(&answer)
				);
			}
		}
	}
	// The energy of two charges, from the radius of an atom to a metre.
	let energy = session.text("∫(8.99*10^9*(1.6*10^(−19))^2/r^2,r,5.3*10^(−11),1)");
	assert_eq!(energy, "0.000000000000000004342339622411");
}

/// Powers of 1/(x−c) between places at a distance from c: the value of the antiderivative, or what the pole does.
#[test]
fn a_pole_is_told_from_a_place_close_to_it() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	let mut random = Random(23);
	for round in 0..160 {
		let c = random.pick(&["2", "1/3", "π", "√(2)", "−3", "10^6", "100"]);
		let order = random.from(1, 3) as i32;
		let mut end = |near: bool| {
			let (k, j) = (random.from(4, 12), random.from(1, 5));
			let sign = if random.below(2) == 0 { 1.0 } else { -1.0 };
			let (size, text) = if near {
				(j as f64 * 10_f64.powi(-k as i32), format!("{j}*10^(−{k})"))
			} else {
				(j as f64, format!("{j}"))
			};
			(sign * size, format!("{c}{}{text}", if sign > 0.0 { "+" } else { "-" }))
		};
		let (near, near_text) = if round % 8 == 0 { (0.0, c.to_owned()) } else { end(true) };
		let (far, far_text) = if round % 5 == 0 {
			(f64::INFINITY, "∞".to_owned())
		} else {
			end(false)
		};
		let primitive = |t: f64| match order {
			_ if t.is_infinite() && order > 1 => 0.0,
			1 => t.abs().ln(),
			2 => -1.0 / t,
			_ => -0.5 / (t * t),
		};
		// The pole counts from the side of `far`; from both sides only an even power keeps its sign.
		let value = if near * far > 0.0 || near == 0.0 && order == 1 && far.is_infinite() {
			primitive(far) - primitive(near)
		} else if near != 0.0 && order != 2 {
			f64::NAN
		} else {
			let up = if order == 2 { 1.0 } else { far.signum() };
			up * far.signum() * f64::INFINITY
		};
		let entry = format!("∫(1/(x-({c}))^{order},x,{near_text},{far_text})");
		let answer = match session.ask(&entry).unwrap_or_else(|e| panic!("{entry}: {e}")) {
			// The engine's answer and its own estimate, where they are not close.
			MathNode::List(mut both) if both.len() == 2 => both.remove(0),
			answer => answer,
		};
		let got = match to_linear(&answer).as_str() {
			"∞" => f64::INFINITY,
			"−∞" => f64::NEG_INFINITY,
			"undef" => f64::NAN,
			_ => compile(&answer, "x", &NoEnvironment, AngleMode::Radian).map_or(f64::NAN, |f| f.eval(0.0)),
		};
		assert!(
			got == value || got.is_nan() && value.is_nan() || (got - value).abs() <= 1e-3 * value.abs(),
			"{entry} is {}, not {value}",
			to_linear(&answer)
		);
	}
	for (entry, value) in [
		("∫(1/(x-2)^2,x,1,∞)", "∞"),
		("∫(1/(x-2)^2,x,−∞,∞)", "∞"),
		("∫(1/(x-2)^2,x,3,∞)", "1"),
		("∫(1/(x^2-4*x+4),x,1,∞)", "∞"),
		("∫(1/x-1000,x,0,1)", "∞"),
		("∫(1/sin(x),x,π-1,π+10^(−7))", "undef"),
		("∫(1/((x-10^6)*(x-10^6+1)),x,10^6-2,10^6)", "undef"),
		("∫(1/(1-sin(x)),x,0,2)", "∞"),
		("∫(1/(x-√(2))^2,x,√(2)+10^(−10),√(2)+1)", "9999999999"),
		("∫(3/(x+3)^2,x,−3+10^(−11),−2)", "299999999997"),
		("∫(1/(x-2)^3,x,2-10^(−11),1)", "9999999999999999999999/2"),
		("∫(1/(x-2)^2,x,2+10^(−14),3)", "99999999999999"),
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
	assert_eq!(session.text("∫(1/(2+cos(x)),x,0,2*π)"), "2*π*√(3)/3");
	for entry in [
		"∫(1/cos(x)^2,x,π/2-1,π/2-10^(−10))",
		"∫(1/sin(x)^2,x,π+10^(−12),π+1)",
		"∫(1/(x*ln(x)^2),x,1/2,1-10^(−10))",
		"∫(1/(x-100)^(3/2),x,100+10^(−11),100+5)",
		"∫(1/((x-10^6)^2+10^(−12)),x,10^6-10^(−4),10^6+2)",
	] {
		assert!(!["∞", "undef"].contains(&session.text(entry).as_str()), "{entry}");
	}
}

#[test]
fn a_condition_with_an_end_counts_at_that_end() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for given in ["<", ">", "≤", "≥"] {
		for asked in ["<", ">", "≤", "≥", "=", "≠"] {
			for c in -1..=1 {
				let (condition, relation) = (format!("x{given}0"), format!("x{asked}{c}"));
				let answer = session
					.ask(&format!("{relation}|{condition}"))
					.unwrap_or_else(|e| panic!("{relation}|{condition}: {}", e.display()));
				let holds = |n: &MathNode, at: f64| truth(n, at, AngleMode::Radian);
				let (condition, entry) = (parse(&condition).expect("parses"), parse(&relation).expect("parses"));
				for at in (-4..=4).map(|k| f64::from(k) / 2.0).filter(|at| holds(&condition, *at)) {
					assert_eq!(
						holds(&answer, at),
						holds(&entry, at),
						"{relation}|x{given}0 is {}, at {at}",
						to_linear(&answer)
					);
				}
			}
		}
	}
	for (entry, value) in [
		("when(x>1,1,2)|x≥1", "piecewise(1,x>1,2,x≤1)"),
		("when(x≥1,1,2)|x>1", "1"),
		("when(x>1,1,2)|x≥2", "1"),
		("when(x=1,1,2)|x≥1", "piecewise(1,x=1,2,x≠1)"),
		("when(x>1,1,2)|x≥1 and x≤3", "piecewise(1,x>1,2,x≤1)"),
		("when(x>1,x,x^2)|x≥1", "x"),
		("sign(x)|x≥0", "sign(x)"),
		("√(x^2)|x≥0", "x"),
		("abs(x)/x|x≥0", "1"),
		("solve(x^2=4 and x>1,x)|x≥0", "x=2"),
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
}

/// The sums and products are exact, so each bound of the list is compared with its own sum.
#[test]
fn bounds_in_a_list_give_a_list_of_sums() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for call in ["Σ", "Π"] {
		for f in ["k", "1/k", "2^k", "x*k", "k^2-3"] {
			for (a, b) in [("1", "{2,3}"), ("{1,2}", "3"), ("{1,2}", "{4,3}"), ("1", "{2,3,5}")] {
				let bounds = |list: &str| {
					list.trim_matches(['{', '}'])
						.split(',')
						.map(str::to_owned)
						.collect::<Vec<_>>()
				};
				let (from, to) = (bounds(a), bounds(b));
				let each: Vec<String> = (0..from.len().max(to.len()))
					.map(|j| format!("{call}({f},k,{},{})", from[j % from.len()], to[j % to.len()]))
					.map(|entry| session.text(&entry))
					.collect();
				let entry = format!("{call}({f},k,{a},{b})");
				assert_eq!(session.text(&entry), format!("{{{}}}", each.join(",")), "{entry}");
			}
		}
	}
	for (entry, value) in [
		("Σ(k,k,1,{2,3})", "{3,6}"),
		("Σ(k,k,1,{n,3})", "{n*(n+1)/2,6}"),
		("Σ(k,k,{1,2},{3,4,5})", "Error: Dimension"),
		("h(m):=Σ(1/k,k,1,m)", "Done"),
		("h({1,2,3})", "{1,3/2,11/6}"),
		("b:={2,3}", "{2,3}"),
		("Π(k,k,1,b)", "{2,6}"),
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
}

/// Two bounds in a list are two integrals, not the engine's two values for one.
#[test]
fn integrals_with_a_list_and_stored_ones_have_their_values() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for (entry, value) in [
		("∫(t,t,0,{1,2})", "{1/2,2}"),
		("∫(t,t,{0,1},2)", "{2,3/2}"),
		("∫({t,2*t},t,0,1)", "{1/2,1}"),
		("∫(ℯ^(−t^2),t,0,{1.,2.})", "{0.74682413281242,0.88208139076242}"),
		("q(x):=∫(t,t,0,x)", "Done"),
		("q({1,2})", "{1/2,2}"),
		("q({1,2,3})", "{1/2,2,9/2}"),
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
	for (formula, x, value) in [
		("∫(ℯ^(−t^2),t,0,x)", "1.", "0.74682413281"),
		("∫(1/ln(t),t,2,x)", "10.", "5.12043572466"),
		("ln(x)+log(x,2)", "1", "0"),
		("log(x)", "1000", "3"),
	] {
		session.text(&format!("s:={formula}"));
		let given = session.text(&format!("s|x={x}"));
		session.text(&format!("x:={x}"));
		// The engines differ in the last digits.
		for answer in [given, session.text("s")] {
			assert!(answer.starts_with(value), "{formula} is {answer}");
		}
		session.text("DelVar x");
	}
}

#[test]
fn a_function_that_calls_itself_is_answered_or_stopped() {
	let run = std::thread::Builder::new().stack_size(nspire_cas::STACK);
	run.spawn(calls_itself).expect("a thread").join().expect("passes");
}

fn calls_itself() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	session.text("tri(n):=when(n<3,n,tri(n-1)+tri(n-2)+tri(n-3))");
	for angle in ANGLES {
		session.settings.angle = angle;
		for (entry, answer) in [
			("expand(tri(5)*(x+1)^2)", "11*x^2+22*x+11"),
			("tri(5)*∫(x,x)", "11*x^2/2"),
			("solve(tri(5)*x>1,x)", "x>1/11"),
		] {
			assert_eq!(session.text(entry), answer, "{entry} {angle:?}");
		}
	}
	session.settings.angle = AngleMode::Radian;
	session.cas.set_timeout(std::time::Duration::from_secs(2));
	let start = std::time::Instant::now();
	for entry in ["solve(tri(x)>0,x)", "∫(tri(x),x,0,2)", "solve(when(x<1,x,x^2)=4,x)"] {
		let _ = session.ask(entry);
	}
	assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

#[test]
fn a_derivative_at_the_end_of_a_domain_has_its_value() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for (entry, value) in [
		("d(x^(3/2),x)|x=0", "0"),
		("d(x*√(x),x)|x=0", "0"),
		("d(x^(4/3),x)|x=0", "0"),
		("d((x-1)^(5/2),x)|x=1", "0"),
		("d((1-x^2)^(3/2),x)|x=1", "0"),
		("d(x^(5/2),x,2)|x=0", "0"),
		("nDerivative(x^(3/2),x)|x=0", "0"),
		("nDerivative((x-1)^(5/2),x=1)", "0"),
		("d(√(x),x)|x=0", "undef"),
		("d(x^(1/3),x)|x=0", "undef"),
		("d(√(x^2),x)|x=0", "undef"),
		("d(abs(x),x)|x=0", "undef"),
		("d(ln(x),x)|x=0", "undef"),
		// The slope of the one side that is there; TI has undef for this one, but 0 for x^(3/2).
		("d(√(x^3),x)|x=0", "0"),
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
}

#[test]
fn a_function_with_conditions_has_no_derivative_where_its_sides_do_not_meet() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for (entry, value) in [
		("d(when(x<0,1,x^2),x)|x=0", "undef"),
		("d(when(x<0,0,x),x)|x=0", "undef"),
		("d(when(x<1,x,x^2),x)|x=1", "undef"),
		("nDerivative(when(x<1,x,x^2),x)|x=1", "undef"),
		("d(when(x<1,x,x^2),x)|x=2", "4"),
		("d(when(x<0,x^2,x^3),x)|x=0", "0"),
		("d(floor(x),x)|x=1", "undef"),
		("d(abs(x)*x,x)|x=0", "0"),
		("d(abs(x),x)|x=−3", "−1"),
		("d(max(x,1),x)|x=2", "1"),
		("d(max(x,1),x)|x=0", "0"),
		("d(max(x,1),x)|x=1", "undef"),
		("d(min(x,x^2),x)|x=3", "1"),
		("d(x*min(x,2),x)|x=1", "2"),
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
}

#[test]
fn extrema_of_a_periodic_function_come_back_in_every_period() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	let mut check = |f: &str, max: bool, value: f64| {
		let entry = format!("{}({f},x)", if max { "fMax" } else { "fMin" });
		let answer = session
			.ask(&entry)
			.unwrap_or_else(|e| panic!("{entry}: {}", e.display()));
		let MathNode::Binary {
			op: BinaryOp::Eq, rhs, ..
		} = &answer
		else {
			panic!("{entry} is {}", to_linear(&answer));
		};
		let text = to_linear(rhs);
		let Some(k) = text.find(COUNT) else {
			panic!("{entry} is {text}");
		};
		let name: String = text[k..].chars().skip(1).take_while(char::is_ascii_digit).collect();
		for n in -2..=2 {
			let x = parse(&text.replace(&format!("{COUNT}{name}"), &format!("({n})"))).expect("a place");
			let x = session.function(&x, "x").expect("a number").eval(0.0);
			let angled = session
				.function(&parse(f).expect("a function"), "x")
				.expect("a function");
			assert!(
				close(angled.eval(x), value, 1e-9),
				"{entry} is {text}: {} at {x}",
				angled.eval(x)
			);
		}
	};
	check("sin(x)", false, -1.0);
	check("sin(x)", true, 1.0);
	check("cos(x)", true, 1.0);
	check("cos(2*x)+3", false, 2.0);
	check("sin(x)+cos(x)", true, std::f64::consts::SQRT_2);
}

#[test]
fn limits_keep_their_sides() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for (entry, value) in [
		("limit(abs(x)/x,x,0)", "undef"),
		("limit(abs(x)/x,x,0,1)", "1"),
		("limit(sign(x),x,0)", "undef"),
		("limit(floor(x),x,1)", "undef"),
		("limit(floor(x),x,1/2)", "0"),
		("limit(sin(1/x),x,0)", "undef"),
		("limit(sin(x),x,∞)", "undef"),
		("limit(1/x,x,0)", "undef"),
		("limit(1/x^2,x,0)", "∞"),
		("limit(@e^(1/x),x,0)", "undef"),
		("limit(sin(x)/x,x,0)", "1"),
		("limit((1-cos(x))/x^2,x,0)", "1/2"),
		("1+limit(abs(x)/x,x,0,1)", "2"),
		("limit(tan⁻¹(1000000*x),x,0)", "0"),
		("limit(1/(1+@e^(−20*(x-2005))),x,2005)", "1/2"),
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
	let Some(mut session) = Session::new(AngleMode::Degree) else {
		return;
	};
	assert_eq!(session.text("limit(sin(x)/x,x,0)"), "π/180");
}

#[test]
fn derivatives_of_functions_without_a_definition() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for (entry, value) in [
		("d(f(x^2),x)", "d(f(x^2),x)"),
		("d(f(2*x),x)", "d(f(2*x),x)"),
		("d(f(x,y),x)", "d(f(x,y),x)"),
		("d(x*f(x^2),x)", "x*d(f(x^2),x)+f(x^2)"),
		("d(f(y),x)", "0"),
		("d(f(x),x)", "d(f(x),x)"),
	] {
		let value = parse(value).expect("a derivative");
		assert_eq!(session.text(entry), to_linear(&value), "{entry}");
	}
}

/// Whether a combination of relations holds at `x`.
fn truth(n: &MathNode, x: f64, angle: AngleMode) -> bool {
	let value = |n: &MathNode| compile(n, "x", &NoEnvironment, angle).map_or(f64::NAN, |f| f.eval(x));
	match n {
		MathNode::Constant(c) => *c == Constant::True,
		MathNode::Binary { op, lhs, rhs } => {
			if let MathNode::Binary {
				op: BinaryOp::Lt | BinaryOp::Le,
				rhs: middle,
				..
			} = lhs.as_ref()
				&& matches!(op, BinaryOp::Lt | BinaryOp::Le)
			{
				let right = MathNode::binary(*op, middle.as_ref().clone(), rhs.as_ref().clone());
				return truth(lhs, x, angle) && truth(&right, x, angle);
			}
			let (a, b) = (value(lhs), value(rhs));
			match op {
				BinaryOp::And => truth(lhs, x, angle) && truth(rhs, x, angle),
				BinaryOp::Or => truth(lhs, x, angle) || truth(rhs, x, angle),
				BinaryOp::Lt => a < b,
				BinaryOp::Le => a <= b,
				BinaryOp::Gt => a > b,
				BinaryOp::Ge => a >= b,
				// All that does not solve the equation: TI solves √(x)≠2 to x≠4 and 1/x≠2 to x≠1/2.
				BinaryOp::Ne => a != b,
				BinaryOp::Eq => (a - b).abs() < 1e-9,
				_ => panic!("{}", to_linear(n)),
			}
		}
		other => panic!("{}", to_linear(other)),
	}
}

#[test]
fn trigonometric_inequalities_hold_for_every_period() {
	for angle in ANGLES {
		let Some(mut session) = Session::new(angle) else { return };
		let turn = match angle {
			AngleMode::Radian => std::f64::consts::TAU,
			AngleMode::Degree => 360.0,
			AngleMode::Gradian => 400.0,
		};
		let mut r = Random(5);
		for _ in 0..30 {
			let f = r.pick(&["sin", "cos", "tan"]);
			let (a, op) = (r.from(1, 3), r.pick(&["<", ">", "≤", "≥"]));
			let c = r.pick(&["0", "1/2", "1", "−1/2", "2"]);
			let entry = match r.below(3) {
				0 => format!("{f}(x){op}{c}"),
				1 => format!("{f}({a}*x){op}{c}"),
				_ => format!("{f}(x)^2{op}{c}"),
			};
			let relation = parse(&entry).expect("a relation");
			let answer = session
				.ask(&format!("solve({entry},x)"))
				.unwrap_or_else(|e| panic!("{entry}: {}", e.display()));
			let text = to_linear(&answer);
			// The answer for the integers that reach the sample points.
			let periods = periods(&text);
			for k in 0..60 {
				let x = turn * (f64::from(k) * 0.061_803_4 - 1.8);
				let all = text.contains('≠');
				let got = if all {
					periods.iter().all(|p| truth(p, x, angle))
				} else {
					periods.iter().any(|p| truth(p, x, angle))
				};
				assert_eq!(got, truth(&relation, x, angle), "{entry} {angle:?} is {text}, at {x}");
			}
		}
	}
}

/// The values of the alternatives `x=…` in `n`.
fn solutions(n: &MathNode, session: &Session, out: &mut Vec<f64>) {
	match n {
		MathNode::Binary {
			op: BinaryOp::Or,
			lhs,
			rhs,
		} => {
			solutions(lhs, session, out);
			solutions(rhs, session, out);
		}
		MathNode::Binary {
			op: BinaryOp::Eq, rhs, ..
		} => out.push(session.function(rhs, "x").expect("a number").eval(0.0)),
		MathNode::List(items) => out.extend(
			items
				.iter()
				.map(|i| session.function(i, "x").expect("a number").eval(0.0)),
		),
		MathNode::Constant(Constant::False) => {}
		other => panic!("not solutions: {}", to_linear(other)),
	}
}

#[test]
fn trigonometric_equations_lose_no_solution() {
	for angle in ANGLES {
		let Some(mut session) = Session::new(angle) else { return };
		let turn = match angle {
			AngleMode::Radian => std::f64::consts::TAU,
			AngleMode::Degree => 360.0,
			AngleMode::Gradian => 400.0,
		};
		let mut r = Random(77);
		for _ in 0..40 {
			let (a, b) = (r.from(1, 3), r.from(1, 3));
			let c = r.pick(&["0", "1/2", "1", "−1/2", "1/3", "0.3", "0.25"]);
			let (lhs, rhs) = match r.below(8) {
				0 if a != b => (format!("sin({a}*x)"), format!("sin({b}*x)")),
				1 => (format!("sin({a}*x)"), format!("cos({b}*x)")),
				2 => ("2*cos(x)^2-sin(x)".to_owned(), "1".to_owned()),
				3 => ("sin(x)+cos(x)".to_owned(), r.pick(&["0", "1"]).to_owned()),
				4 => (format!("tan({a}*x)"), c.to_owned()),
				5 => ("2.*sin(x)+cos(x)".to_owned(), "1.2".to_owned()),
				6 => ("tan(x)".to_owned(), "1.5".to_owned()),
				_ => (format!("{}({a}*x)", r.pick(&["sin", "cos"])), c.to_owned()),
			};
			let f = parse(&format!("{lhs}-({rhs})")).expect("a function");
			let f = session.function(&f, "x").expect("a function");
			let end = turn as i64;
			let entry = match r.below(3) {
				0 => format!("zeros({lhs}-({rhs}),x)"),
				1 => format!("solve({lhs}={rhs},x)|0≤x≤{end}"),
				_ => format!("solve({lhs}={rhs},x)"),
			};
			let answer = session
				.ask(&entry)
				.unwrap_or_else(|e| panic!("{entry} {angle:?}: {}", e.display()));
			let text = to_linear(&answer);
			let mut found = Vec::new();
			for p in periods(&text) {
				solutions(&p, &session, &mut found);
			}
			let close = if text.contains('.') { 1e-3 } else { 1e-5 };
			for x in &found {
				assert!(f.eval(*x).abs() < close, "{entry} {angle:?} is {text}: not zero at {x}");
			}
			// Every change of sign up to the end of the range, but not at a pole.
			let at = |k: u32| f64::from(end as u32) * (f64::from(k) + 0.37) / 700.0;
			for k in 0..699 {
				let (mut lo, mut hi) = (at(k), at(k + 1));
				if f.eval(lo) * f.eval(hi) >= 0.0 {
					continue;
				}
				for _ in 0..60 {
					let middle = f64::midpoint(lo, hi);
					if f.eval(middle) * f.eval(lo) > 0.0 {
						lo = middle
					} else {
						hi = middle
					}
				}
				assert!(
					f.eval(lo).abs() > 1e-3 || found.iter().any(|x| (x - lo).abs() < 1e-5 * turn),
					"{entry} {angle:?} is {text}, without {lo}"
				);
			}
		}
	}
}

#[test]
fn the_unknown_may_stand_last_in_an_equation_with_angles() {
	for angle in [AngleMode::Degree, AngleMode::Gradian] {
		let Some(mut session) = Session::new(angle) else { return };
		for (f, value, solved) in [
			("sin(x)+x", "5.", true),
			("sin(x)-x", "-0.5", true),
			("sin(x)*x", "0.5", true),
			("sin(x)/x", "0.012", true),
			("cos(x)/x", "0.2", true),
			("tan(x)/x", "0.02", true),
			("sin(x)^2/x", "0.005", true),
			("cos(0)*2^x", "8", true),
			("sin(x)/x", "0.5", false),
		] {
			let left = parse(f).expect("a side");
			let f_of = session.function(&left, "x").expect("a function");
			for entry in [
				format!("solve({f}={value},x)|0<x<99"),
				format!("solve({value}={f},x)|0<x<99"),
			] {
				let answer = session.ask(&entry).expect("an answer");
				let mut found = Vec::new();
				solutions(&answer, &session, &mut found);
				assert_eq!(!found.is_empty(), solved, "{entry} {angle:?} is {}", to_linear(&answer));
				let value: f64 = value.parse().expect("a number");
				for x in found {
					assert!(
						close(f_of.eval(x), value, 1e-5),
						"{entry} {angle:?} is {}",
						to_linear(&answer)
					);
				}
			}
		}
	}
}

#[test]
fn bounds_and_second_equations_choose_solutions() {
	let Some(mut session) = Session::new(AngleMode::Degree) else {
		return;
	};
	// 30, 90, 150 and 270 for the first; 0, 45, 135, 180, 225, 315 and 360 for the second.
	for (entry, count) in [
		("solve(sin(2*x)=cos(x),x)|0≤x≤360", 4),
		("solve(sin(3*x)=sin(x),x)|0≤x≤360", 7),
		("solve(sin(3*x)=sin(x),x)|0≤x≤3600", 61),
	] {
		let answer = session
			.ask(entry)
			.unwrap_or_else(|e| panic!("{entry}: {}", e.display()));
		let mut found = Vec::new();
		solutions(&answer, &session, &mut found);
		assert_eq!(found.len(), count, "{entry} is {}", to_linear(&answer));
	}
	for angle in ANGLES {
		let Some(mut session) = Session::new(angle) else { return };
		let turn = match angle {
			AngleMode::Radian => std::f64::consts::TAU,
			AngleMode::Degree => 360.0,
			AngleMode::Gradian => 400.0,
		};
		let answer = session.ask("solve(sin(x)=0 and cos(x)=1,x)").expect("an answer");
		let mut found = Vec::new();
		for p in periods(&to_linear(&answer)) {
			solutions(&p, &session, &mut found);
		}
		assert_eq!(found.len(), 19, "{}", to_linear(&answer));
		assert!(found.iter().all(|x| close((x / turn).fract(), 0.0, 1e-9)), "{found:?}");
		// The ends of the range are solutions.
		let entry = "solve(cos(x)>0,x)|0≤x≤1";
		let text = session.text(entry);
		for (x, inside) in [(0.0, true), (1.0, true), (0.5, true), (-0.1, false), (1.1, false)] {
			let holds = periods(&text).iter().any(|p| truth(p, x, angle));
			assert_eq!(holds, inside, "{entry} {angle:?} is {text}, at {x}");
		}
	}
}

#[test]
fn systems_with_angles_have_every_period() {
	for (angle, turn) in [(AngleMode::Radian, "2*π"), (AngleMode::Degree, "360")] {
		let Some(mut session) = Session::new(angle) else { return };
		for (equations, places) in [
			(["sin(x)-1/2", "cos(y)"], 4),
			(["sin(2*x)-cos(x)", "y-1"], 4),
			(["tan(x)-1", "sin(y)"], 2),
			(["sin(x)", "y-x"], 2),
		] {
			let [f, g] = equations;
			let answer = session.ask(&format!("zeros({{{f},{g}}},{{x,y}})")).expect("an answer");
			let text = to_linear(&answer);
			let mut found: Vec<(f64, f64)> = Vec::new();
			let turn = parse(turn).expect("a period");
			let turn = session.function(&turn, "x").expect("a number").eval(0.0);
			for p in periods(&text) {
				let MathNode::Matrix(rows) = p else { panic!("{text}") };
				for row in &rows {
					let [x, y] = [0, 1].map(|k| session.function(&row[k], "x").expect("a number").eval(0.0));
					for e in [f, g] {
						let e = e
							.replace('x', &format!("({x:.12})"))
							.replace('y', &format!("({y:.12})"));
						let value = session
							.function(&parse(&e).expect("an equation"), "x")
							.expect("a number");
						assert!(value.eval(0.0).abs() < 1e-6, "{f}, {g} is {text}: {x}, {y}");
					}
					let turns = |v: f64| (v / turn + 1e-7).rem_euclid(1.0);
					if !found
						.iter()
						.any(|(a, b)| close(*a, turns(x), 1e-6) && close(*b, turns(y), 1e-6))
					{
						found.push((turns(x), turns(y)));
					}
				}
			}
			assert!(text.contains(COUNT) && found.len() >= places, "{f}, {g} is {text}");
		}
	}
}

#[test]
fn inequalities_of_polynomials_hold_where_they_say() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	let mut r = Random(909);
	for case in 0..120 {
		let mut polynomial = |degree: u32| match case {
			// Giac 1.9 finds no solution of the first two.
			4 => "x^3+2*x^2-6*x+6".to_owned(),
			10 => "x^3-2*x+7".to_owned(),
			16 => "x^3-3*x+1".to_owned(),
			22 => "x^3-2*x-5".to_owned(),
			_ => (0..=degree).fold(String::from("0"), |t, k| format!("{t}+({})*x^{k}", r.from(-6, 6))),
		};
		let (p, q) = (polynomial(3 + case % 2), polynomial(1));
		let op = r.pick(&["<", ">", "≤", "≥"]);
		let relation = match case % 6 {
			0 => format!("{p}{op}{q}"),
			1 => format!("({q})/(x^3+x+1){op}2"),
			2 => format!("{p}{op}0 and x>−1"),
			3 => format!("{p}{op}0 or x>5"),
			_ => format!("{p}{op}0"),
		};
		let answer = session
			.ask(&format!("solve({relation},x)"))
			.unwrap_or_else(|e| panic!("{relation}: {}", e.display()));
		let entry = parse(&relation).expect("a relation");
		for k in 0..160 {
			let x = f64::from(k) * 0.1 - 7.987_654;
			assert_eq!(
				truth(&answer, x, AngleMode::Radian),
				truth(&entry, x, AngleMode::Radian),
				"{relation} is {}, at {x}",
				to_linear(&answer)
			);
		}
	}
	session.text("Define f(x)=x^3-3*x+1");
	let text = session.text("solve(f(x)>0,x)");
	assert_eq!(text, session.text("solve(x^3-3*x+1>0,x)"));
	assert!(text.contains(" or "), "{text}");
	assert_eq!(session.text("solve(x^3≥2*x^2,x)"), "x=0 or x≥2");
}

/// Each answer is TI's.
#[test]
fn an_inequation_leaves_out_the_solutions_of_its_equation() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for (entry, value) in [
		("√(x)≠2", "x≠4"),
		("√(x)≠−1", "true"),
		("ln(x)≠0", "x≠1"),
		("1/x≠2", "x≠1/2"),
		("1/x≠0", "true"),
		("√(x-1)≠x-3", "x≠5"),
		("not(√(x)=2)", "x≠4"),
		("√(x)≠2 and x>−3", "x>−3 and x≠4"),
		("1/√(x)≠2", "x≠1/4"),
		("√(x)≠x", "x≠0 and x≠1"),
		("x^2/x≠1", "x≠1"),
		("(x^2-1)/(x-1)≠2", "x≠1"),
	] {
		assert_eq!(session.text(&format!("solve({entry},x)")), value, "{entry}");
	}
	assert_eq!(session.text("solve(√(x)≠2,x)|x>−3"), "x>−3 and x≠4");
}

#[test]
fn inequalities_of_other_functions_hold_where_they_say() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	let mut r = Random(4711);
	let mut solved = 0;
	for _ in 0..60 {
		let (a, b, c) = (r.from(1, 4), r.from(-3, 3), r.from(1, 7));
		let side = match r.below(9) {
			0 => format!("ℯ^({a}*x^2)-{c}"),
			1 => format!("ln(x+({b}))-{a}"),
			2 => format!("√(x+({b}))-{c}"),
			3 => format!("abs(x+({b}))-{c}"),
			4 => format!("{a}*2^x-{c}"),
			5 => format!("x*ℯ^x-{c}"),
			6 => format!("abs(x^2-{c})-{a}"),
			7 => format!("√(x^2+{a})-x-{c}"),
			_ => format!("ln(x)-x+{c}"),
		};
		let entry = format!("{side}{}0", r.pick(&["<", ">", "≤", "≥", "≠"]));
		let answer = session
			.ask(&format!("solve({entry},x)"))
			.unwrap_or_else(|e| panic!("{entry}: {}", e.display()));
		let typed = parse(&entry).expect("an inequality");
		solved += u32::from(!to_linear(&answer).contains('('));
		for k in 0..160 {
			let x = f64::from(k) * 0.1 - 7.987_654;
			assert_eq!(
				truth(&answer, x, AngleMode::Radian),
				truth(&typed, x, AngleMode::Radian),
				"{entry} is {}, at {x}",
				to_linear(&answer)
			);
		}
	}
	assert!(solved > 15, "only {solved} answers");
}

#[test]
fn an_inequality_with_a_letter_is_right_for_each_number() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for entry in [
		"a*x>1",
		"x/a>1",
		"x^2>a",
		"a*x≤b",
		"x+a<b",
		"2*x-a≥3*b",
		"a*x^2<4",
		"x^2≠a",
		"abs(x-a)<1",
		"a/x>2",
		"x>1 and a*x<5",
	] {
		let answer = to_linear(&session.ask(&format!("solve({entry},x)")).expect("an answer"));
		for (a, b) in [("3", "2"), ("(−2)", "1"), ("(1/2)", "(−5)"), ("(−1/3)", "(−4)")] {
			let with = |t: &str| {
				let t: String = t
					.split_inclusive(|c: char| !c.is_alphabetic())
					.map(|word| match word.trim_end_matches(|c: char| !c.is_alphabetic()) {
						"a" => word.replacen('a', a, 1),
						"b" => word.replacen('b', b, 1),
						_ => word.to_owned(),
					})
					.collect();
				parse(&t).expect("a relation")
			};
			for k in 0..200 {
				let x = f64::from(k) * 0.13 - 12.987_654;
				assert_eq!(
					truth(&with(&answer), x, AngleMode::Radian),
					truth(&with(entry), x, AngleMode::Radian),
					"{entry} is {answer}, at a={a}, b={b}, x={x}"
				);
			}
		}
	}
	let text = session.text("solve(a*x>1,x)|a>0").replace(' ', "");
	assert_eq!(text, "x>1/aanda>0");
	session.settings.calculation = CalculationMode::Exact;
	let text = session.text("solve(x^3-3*x+1>0,x)|x>0");
	assert!(text.contains("x>0") || !text.contains("x^3"), "{text}");
}

#[test]
fn an_equation_without_an_answer_in_degrees_comes_back() {
	for angle in [AngleMode::Degree, AngleMode::Gradian] {
		let Some(mut session) = Session::new(angle) else { return };
		for (entry, answer) in [
			("solve(sin(x)+x^2>cos(y),x)", "x^2+sin(x)>cos(y)"),
			("solve({sin(x)=y*x,cos(y)=x*y},{x,y})", "sin(x)=x*y and cos(y)=x*y"),
		] {
			let text = session.text(entry);
			assert!(!text.contains("rror"), "{entry} is {text}");
			let sorted = |t: &str| {
				let mut c: Vec<char> = t.chars().collect();
				c.sort_unstable();
				c
			};
			assert_eq!(sorted(&text), sorted(answer), "{entry} is {text}");
		}
	}
}

#[test]
fn bounds_leave_no_assumption_on_their_variable() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for entry in [
		"arcLen(x^2,x,0,1)",
		"Σ(x,x,1,n)",
		"∏(x,x,1,n)",
		"∫(x^2,x,0,1)",
		"Σ(x^2,x,1,9)",
		"fMin(x^2,x,1,3)",
	] {
		session.text(entry);
		for left in ["abs(x-7)", "abs(x+7)", "√(x^2)"] {
			let free = session.text(&left.replace('x', "y")).replace('y', "x");
			assert_eq!(session.text(left), free, "after {entry}");
		}
		assert_eq!(session.text("Σ(1/x^2,x,1,∞)"), "π^2/6", "after {entry}");
	}
	session.text("x:=5");
	session.text("arcLen(x^2,x,0,1)");
	assert_eq!(session.text("x"), "5");
}

#[test]
fn a_named_derivative_takes_a_number() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for definition in [
		"f(x)=x^3-2*x",
		"g(x)=d(f(x),x)",
		"h(x)=∫(f(x),x)",
		"u(a)=limit(f(x)/a,x,a)",
	] {
		assert_eq!(session.text(&format!("Define {definition}")), "Done");
	}
	for (entry, value) in [
		("g(2)", "10"),
		("g(x)", "3*x^2-2"),
		("g(1)+g(3)", "26"),
		("seq(g(n),n,1,3)", "{1,10,25}"),
		("g({1,2})", "{1,10}"),
		("h(2)", "0"),
		("u(2)", "2"),
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
}

#[test]
fn a_numeric_minimum_reads_the_defined_names() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	session.text("a:=3");
	session.text("Define g(x)=x^2-4*x");
	for (entry, value) in [
		("nfMin(x^2-a*x,x)", 1.5),
		("nfMin(g(x),x)", 2.0),
		("nfMax(−g(x),x,0,5)", 2.0),
	] {
		let got = session
			.ask(entry)
			.map(|v| session.function(&v, "x").map(|v| v.eval(0.0)));
		assert!(matches!(got, Ok(Some(v)) if close(v, value, 1e-6)), "{entry}: {got:?}");
	}
}

/// Peaks c·ℯ^(−k·(x−m)^2) on a wide range, where few of a quadrature's samples fall: the value is known, c·√(π/k).
#[test]
fn decimals_do_not_change_an_integral() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	let mut random = Random(41);
	for calculation in [CalculationMode::Auto, CalculationMode::Approximate] {
		session.settings.calculation = calculation;
		for _ in 0..12 {
			let (c, k, m) = (random.from(1, 9), random.from(1, 200), random.from(-20, 20));
			let entry = format!("∫({c}.*ℯ^(−{k}*(x-({m}))^2),x,−{0},{0})", random.from(100, 1000));
			let value = c as f64 * (std::f64::consts::PI / k as f64).sqrt();
			let answer = session
				.ask(&entry)
				.unwrap_or_else(|e| panic!("{entry}: {}", e.display()));
			let got = session.function(&answer, "x").map_or(f64::NAN, |f| f.eval(0.0));
			assert!(
				close(got, value, 1e-6),
				"{entry} is {}, not {value}",
				to_linear(&answer)
			);
		}
		for entry in [
			"∫(1/(ℯ^(x)-1),x,0.,1)",
			"∫(1/ln(1+x),x,0.,1)",
			"∫(1/√(1-cos(x)),x,0.,1)",
			"∫(1/x^2,x,−1.,1)",
		] {
			assert_eq!(session.text(entry), "∞", "{entry}");
		}
		assert_eq!(session.text("∫(1/x,x,−1.,1)"), "undef");
		assert_eq!(session.text("∫(1/(ℯ^(x)-1),x,2.,0)"), "−∞");
		for (entry, value) in [
			("∫(1/√(x),x,0.,1)", 2.0),
			("∫(ln(x),x,0.,1)", -1.0),
			("∫(1/x,x,1.,10^(−6))", 1e-6_f64.ln()),
			("∫(0.5*x,x,0,3)", 2.25),
			("∫(1.*sin(x),x,0,2*π)", 0.0),
		] {
			let answer = session
				.ask(entry)
				.unwrap_or_else(|e| panic!("{entry}: {}", e.display()));
			let got = session.function(&answer, "x").map_or(f64::NAN, |f| f.eval(0.0));
			assert!(
				close(got, value, 1e-9),
				"{entry} is {}, not {value}",
				to_linear(&answer)
			);
		}
	}
}

/// Most are TI's own answers; at an open end TI has a number beside it (1.9999999999992).
#[test]
fn extrema_at_ends_corners_poles_and_far_out() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for (entry, answer) in [
		("fMin(cos(x)+sin(x),x,0,2*π)", "x=5*π/4"),
		("fMax(sin(x),x,0,10)", "x=π/2 or x=5*π/2"),
		("fMin(1/(1+x^2),x)", "x=−∞ or x=∞"),
		("fMin(x^4-2*x^2,x)", "x=−1 or x=1"),
		("fMax(1/x,x,0,3)", "x=0"),
		("fMin(1/(x^2-1),x)", "x=−1 or x=1"),
		("fMax(tan(x),x,0,2)", "x=π/2"),
		("fMin(√(4-x^2),x,−5,5)", "x=−2 or x=2"),
		("fMax(ln(x),x)", "x=∞"),
		("fMax(tan⁻¹(x),x)", "x=∞"),
		("fMin(1/x,x,1,∞)", "x=∞"),
		("fMin(abs(x-1)+abs(x-3),x)", "1≤x≤3"),
		("fMax(−abs(x),x,−1,2)", "x=0"),
		("fMin(max(x,1-x),x,0,1)", "x=1/2"),
		("fMax(5,x,0,2)", "0≤x≤2"),
		("fMax(piecewise(x^2,x>0),x,0,3)", "x=3"),
		("fMax(piecewise(x,x<2,5-2*x,x>2),x,0,3)", "x=2"),
		("fMin(piecewise(x^2,x<1,x-3,x≥1),x)", "x=1"),
		("fMax(a*x^2,x)", "x=0 and a<0"),
		("fMin(abs(x-a),x)", "x=a"),
		("fMax(x^2+y^2,x,0,1)", "x=1"),
		("fMin(1-(x-a)^2-(x-b)^2,x)", "x=−∞ or x=∞"),
		("fMax(x^2,x,0,b)", "fMax(x^2,x,0,b)"),
		("fMax(ℯ^(−x),x,0,3)", "x=0"),
		("fMax(x*sin(x),x)", "fMax(x*sin(x),x)"),
	] {
		assert_eq!(session.text(entry), answer, "{entry}");
	}
	assert!(session.ask("fMax(x^2,x,3,1)").is_err_and(|e| e.code() == 1110));
}

/// `x+1|x>0` as the body of a function is `piecewise(x+1,x>0)`, as TI keeps it.
#[test]
fn a_domain_in_a_definition_stays_with_the_function() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for entry in [
		"g(x):=x+1|x>0",
		"h(x):=x*b|b=3",
		"k(x):=x+1|x>0 or x<−5",
		"Define v(x)=x^(2|x>0)",
	] {
		assert_eq!(session.text(entry), "Done", "{entry}");
	}
	for (entry, answer) in [
		("g(x)", "piecewise(x+1,x>0)"),
		("g(−1)", "undef"),
		("h(x)", "3*x"),
		("d(g(x),x)", "piecewise(1,x>0)"),
		("∫(g(x),x,−1,2)", "undef"),
		("k(−1)", "undef"),
		("k(−6)", "−5"),
		("v(x)", "x^(piecewise(2,x>0))"),
	] {
		assert_eq!(session.text(entry), answer, "{entry}");
	}
}

/// The bounds go into the function: no closed form is needed, and an integral without a value has no slope.
#[test]
fn slopes_of_integrals_follow_from_their_bounds() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for (entry, value) in [
		("d(∫(sin(t^2),t,0,x),x)", "sin(x^2)"),
		("d(∫(sin(t^2),t,x,0),x)", "−sin(x^2)"),
		("d(∫(sin(t^2),t,x,x^2),x)", "2*x*sin(x^4)-sin(x^2)"),
		("d(∫(@e^(−t^2),t,x,∞),x)", "−@e^(−x^2)"),
		("d(∫(√(1+t^4),t,0,x),x)", "√(x^4+1)"),
		("d(∫(sin(t^2),t,0,x),x,2)", "2*x*cos(x^2)"),
		("d(∫(sin(t^2),t,0,x),x)|x=2", "sin(4)"),
		("d(x*∫(sin(t^2),t,0,x),x)", "∫(sin(t^2),t,0,x)+x*sin(x^2)"),
		("d(∫(sin(x*t^2),t,0,1),x)", "∫(t^2*cos(t^2*x),t,0,1)"),
		("d(∫(1/t,t,−1,x),x)|x=−2", "−1/2"),
		("d(∫(1/t,t,−1,x),x)|x=2", "undef"),
		("d(∫(1/ln(t),t,2,x),x)|x=1/2", "undef"),
		("d(∫(1/t,t,0,x),x)", "undef"),
		("d(∫(@e^(t^2),t,−∞,x),x)", "undef"),
		("d(∫(sin(t),t,x,∞),x)", "undef"),
		("d(∫(sign(t),t,−1,x),x)|x=0", "undef"),
		("d(∫(sign(t),t,−1,x),x)|x=3", "1"),
		("d(∫(abs(t),t,−1,x),x)|x=0", "0"),
		("d(∫(floor(t),t,0,x),x)|x=5/2", "2"),
		("d(∫(floor(t),t,0,x),x)|x=2", "undef"),
		("d(∫(piecewise(t,t<0,t^2+1,t<2,3),t,1,x^2),x)|x=2", "12"),
		("tangentLine(∫(@e^(−t^2),t,0,x),x,0)", "x"),
		("g(x):=∫(sin(t^2),t,0,x)", "Done"),
		("d(g(x),x)", "sin(x^2)"),
		("d(g(x^2),x)", "2*x*sin(x^4)"),
		("d(g(x),x)|x=1", "sin(1)"),
		("solve(d(g(x),x)=0,x)|0≤x≤2", "x=0 or x=√(π)"),
	] {
		let value = parse(value).expect("a slope");
		assert_eq!(session.text(entry), to_linear(&value), "{entry}");
	}
	let mut session = Session::new(AngleMode::Degree).expect("Giac");
	assert_eq!(session.text("d(∫(sin(t),t,0,x),x)"), "sin(x)");
	assert_eq!(session.text("d(∫(sin(t^2),t,0,x),x)|x=30"), "0");
}

#[test]
fn integrals_without_a_closed_form_stay_as_typed() {
	let Some(mut session) = Session::new(AngleMode::Radian) else {
		return;
	};
	for entry in ["∫(sin(x*t^2),t,0,1)", "∫(@e^(−t^2),t,0,x)+x"] {
		let value = parse(entry).expect("an integral");
		assert_eq!(session.text(entry), to_linear(&value), "{entry}");
	}
	assert_eq!(session.text("∫(sin(t)/t,t,0,0)"), "0");
	assert_eq!(
		session.text("piecewise(1,x^2<0,x,x^2<4,3)"),
		"piecewise(x,x^2<4,3,x^2≥4)"
	);
}
