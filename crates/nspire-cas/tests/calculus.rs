//! Sums, products, integrals, limits and trigonometric inequalities, compared with numbers: a closed form with the
//! sum itself, an integral with a quadrature, an antiderivative with its slope, a solution set with the relation at
//! many points. The entries are random, the same in each run. Without Giac the tests pass.

use nspire_cas::{Cas, CasError, GiacCas, locate_giac};
use nspire_math::eval::{CompiledFunction, Environment, NoEnvironment, Num, Value, compile, evaluate};
use nspire_math::format::{AngleMode, DisplaySettings};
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
		(name == "n").then(|| Value::Number(Num::Approx(self.0 as f64)))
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
				other => panic!("{entry} is {} at n={n}: {other:?}", to_linear(&answer)),
			};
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
	match r.below(8) {
		0 => format!("{a}*{f}(x)"),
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
		for _ in 0..40 {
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
	] {
		assert_eq!(session.text(entry), value, "{entry}");
	}
	let Some(mut session) = Session::new(AngleMode::Degree) else {
		return;
	};
	assert_eq!(session.text("∫(tan(x),x,0,180)"), "undef");
	assert_eq!(session.text("∫(sin(x),x,0,180)"), "360/π");
}

#[test]
fn extrema_of_a_wave_come_back_in_every_period() {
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
			let wave = session.function(&parse(f).expect("a wave"), "x").expect("a function");
			assert!(
				close(wave.eval(x), value, 1e-9),
				"{entry} is {text}: {} at {x}",
				wave.eval(x)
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
			let periods: Vec<MathNode> = match text.find(COUNT) {
				Some(k) => {
					let rest = text[k..].chars().skip(1);
					let name: String = rest.take_while(char::is_ascii_digit).collect();
					let name = format!("{COUNT}{name}");
					(-9..=9)
						.map(|v| parse(&text.replace(&name, &format!("({v})"))).expect("an answer"))
						.collect()
				}
				None => vec![answer.clone()],
			};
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
