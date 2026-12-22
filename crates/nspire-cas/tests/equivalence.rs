//! Results compared with their entry as numbers at points: a rewrite, derivative, integral, solution or sum must have
//! the value of what was asked. `EQ_SEED` and `EQ_CASES` widen the run, `EQ_ONLY` names one kind.

use std::ops::{Add, Div, Mul, Neg, Sub};
use std::time::Duration;

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::format::DisplaySettings;
use nspire_math::{BinaryOp, Constant, MathNode, Number, PrefixOp, parse, to_linear};

#[derive(Clone, Copy, Debug, PartialEq)]
struct C(f64, f64);

impl Add for C {
	type Output = C;
	fn add(self, o: C) -> C {
		C(self.0 + o.0, self.1 + o.1)
	}
}
impl Sub for C {
	type Output = C;
	fn sub(self, o: C) -> C {
		C(self.0 - o.0, self.1 - o.1)
	}
}
impl Mul for C {
	type Output = C;
	fn mul(self, o: C) -> C {
		C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
	}
}
impl Div for C {
	type Output = C;
	fn div(self, o: C) -> C {
		let d = o.0 * o.0 + o.1 * o.1;
		C((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
	}
}
impl Neg for C {
	type Output = C;
	fn neg(self) -> C {
		C(-self.0, -self.1)
	}
}

const I: C = C(0.0, 1.0);
const ONE: C = C(1.0, 0.0);

impl C {
	fn real(self) -> bool {
		self.1.abs() <= 1e-9 * (1.0 + self.0.abs())
	}
	fn abs(self) -> f64 {
		self.0.hypot(self.1)
	}
	fn exp(self) -> C {
		let r = self.0.exp();
		if self.1 == 0.0 {
			C(r, 0.0)
		} else {
			C(r * self.1.cos(), r * self.1.sin())
		}
	}
	fn ln(self) -> C {
		// -0.0 as an imaginary part is the same side of the cut as 0.0.
		C(self.abs().ln(), (self.1 + 0.0).atan2(self.0))
	}
	fn sqrt(self) -> C {
		if self.real() {
			return if self.0 >= 0.0 {
				C(self.0.sqrt(), 0.0)
			} else {
				C(0.0, (-self.0).sqrt())
			};
		}
		(self.ln() * C(0.5, 0.0)).exp()
	}
	fn sin(self) -> C {
		if self.1 == 0.0 {
			return C(self.0.sin(), 0.0);
		}
		((I * self).exp() - (-(I * self)).exp()) / C(0.0, 2.0)
	}
	fn cos(self) -> C {
		if self.1 == 0.0 {
			return C(self.0.cos(), 0.0);
		}
		((I * self).exp() + (-(I * self)).exp()) / C(2.0, 0.0)
	}
	fn atan(self) -> C {
		if self.1 == 0.0 {
			return C(self.0.atan(), 0.0);
		}
		C(0.0, 0.5) * ((ONE - I * self).ln() - (ONE + I * self).ln())
	}
	fn asin(self) -> C {
		if self.1 == 0.0 && self.0.abs() <= 1.0 {
			return C(self.0.asin(), 0.0);
		}
		-(I * (I * self + (ONE - self * self).sqrt()).ln())
	}
}

type Vars<'a> = &'a [(&'a str, f64)];

fn number(n: &Number) -> f64 {
	match n {
		Number::Integer(v) | Number::Based { value: v, .. } => v.to_string().parse().unwrap_or(f64::NAN),
		Number::Float(d) => d.to_f64(),
	}
}

/// The exponent `p/q` in lowest terms, when it is a rational literal.
fn ratio(n: &MathNode) -> Option<(f64, f64)> {
	match n {
		MathNode::Number(v) => {
			let v = number(v);
			(v.fract() == 0.0).then_some((v, 1.0))
		}
		MathNode::Prefix { op: PrefixOp::Neg, arg } => ratio(arg).map(|(p, q)| (-p, q)),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => {
			let ((a, b), (c, d)) = (ratio(lhs)?, ratio(rhs)?);
			let (p, q) = (a * d, b * c);
			let (mut m, mut n) = (p.abs(), q.abs());
			while n != 0.0 {
				(m, n) = (n, m % n);
			}
			(m != 0.0).then(|| (p / m * q.signum(), q.abs() / m))
		}
		_ => None,
	}
}

fn pow(base: C, exp: C, e: &MathNode) -> C {
	if base == C(0.0, 0.0) {
		return if exp.0 > 0.0 { C(0.0, 0.0) } else { C(f64::NAN, 0.0) };
	}
	if let Some((p, q)) = ratio(e)
		&& base.real()
		&& (base.0 > 0.0 || q % 2.0 == 1.0)
	{
		// TI's real branch: an odd root of a negative number is real.
		let r = base.0.abs().powf(p / q);
		return C(
			if base.0 < 0.0 && p.rem_euclid(2.0) == 1.0 {
				-r
			} else {
				r
			},
			0.0,
		);
	}
	if exp.real() && exp.0.fract() == 0.0 && base.real() {
		return C(base.0.powf(exp.0), 0.0);
	}
	(base.ln() * exp).exp()
}

/// The value of `n` with `vars`; `None` for what this evaluator does not know.
fn value(n: &MathNode, vars: Vars) -> Option<C> {
	Some(match n {
		MathNode::Number(v) => C(number(v), 0.0),
		MathNode::Symbol(s) => C(vars.iter().find(|(k, _)| k == s)?.1, 0.0),
		MathNode::Constant(Constant::Pi) => C(std::f64::consts::PI, 0.0),
		MathNode::Constant(Constant::E) => C(std::f64::consts::E, 0.0),
		MathNode::Constant(Constant::I) => I,
		MathNode::Constant(Constant::Infinity) => C(f64::INFINITY, 0.0),
		MathNode::Constant(Constant::Undef) => C(f64::NAN, 0.0),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => -value(arg, vars)?,
		MathNode::Binary { op, lhs, rhs } => {
			if *op == BinaryOp::With {
				return value(lhs, vars);
			}
			let (a, b) = (value(lhs, vars)?, value(rhs, vars)?);
			match op {
				BinaryOp::Add => a + b,
				BinaryOp::Sub => a - b,
				BinaryOp::Mul => a * b,
				BinaryOp::Div => a / b,
				BinaryOp::Pow => pow(a, b, rhs),
				_ => return None,
			}
		}
		MathNode::Call { name, args } => {
			if name == "when" || name == "piecewise" {
				let mut i = 0;
				if name == "when" {
					return value(if truth(&args[0], vars)? { &args[1] } else { args.get(2)? }, vars);
				}
				while i + 1 < args.len() {
					if truth(&args[i + 1], vars)? {
						return value(&args[i], vars);
					}
					i += 2;
				}
				return match args.get(i) {
					Some(a) => value(a, vars),
					None => Some(C(f64::NAN, 0.0)),
				};
			}
			let x = value(args.first()?, vars)?;
			let y = args.get(1).map(|a| value(a, vars));
			match (name.as_str(), y) {
				("√", None) => x.sqrt(),
				("abs", None) => C(x.abs(), 0.0),
				("ln", None) => x.ln(),
				("log", None) => x.ln() / C(10f64.ln(), 0.0),
				("log", Some(b)) => x.ln() / b?.ln(),
				("exp", None) => x.exp(),
				("root", Some(k)) => {
					let k = k?;
					if x.real() && x.0 < 0.0 && k.0 % 2.0 == 1.0 {
						C(-(-x.0).powf(1.0 / k.0), 0.0)
					} else {
						(x.ln() / k).exp()
					}
				}
				("sin", None) => x.sin(),
				("cos", None) => x.cos(),
				("tan", None) => x.sin() / x.cos(),
				("sec", None) => ONE / x.cos(),
				("csc", None) => ONE / x.sin(),
				("cot", None) => x.cos() / x.sin(),
				("sin⁻¹", None) => x.asin(),
				("cos⁻¹", None) => C(std::f64::consts::FRAC_PI_2, 0.0) - x.asin(),
				("tan⁻¹", None) => x.atan(),
				("sinh", None) => (x.exp() - (-x).exp()) / C(2.0, 0.0),
				("cosh", None) => (x.exp() + (-x).exp()) / C(2.0, 0.0),
				("tanh", None) => (x.exp() - (-x).exp()) / (x.exp() + (-x).exp()),
				("sinh⁻¹", None) => (x + (x * x + ONE).sqrt()).ln(),
				("cosh⁻¹", None) => (x + (x + ONE).sqrt() * (x - ONE).sqrt()).ln(),
				("tanh⁻¹", None) => ((ONE + x).ln() - (ONE - x).ln()) / C(2.0, 0.0),
				("sign", None) => C(x.0.signum(), 0.0),
				("floor" | "int", None) => C(x.0.floor(), 0.0),
				("mod", Some(m)) => {
					let m = m?.0;
					C(x.0 - m * (x.0 / m).floor(), 0.0)
				}
				("conj", None) => C(x.0, -x.1),
				("real", None) => C(x.0, 0.0),
				("imag", None) => C(x.1, 0.0),
				_ => return None,
			}
		}
		_ => return None,
	})
}

fn truth(n: &MathNode, vars: Vars) -> Option<bool> {
	match n {
		MathNode::Constant(Constant::True) => Some(true),
		MathNode::Constant(Constant::False) => Some(false),
		MathNode::Prefix { op: PrefixOp::Not, arg } => truth(arg, vars).map(|b| !b),
		MathNode::Binary { op, lhs, rhs } => match op {
			BinaryOp::And => Some(truth(lhs, vars)? && truth(rhs, vars)?),
			BinaryOp::Or => Some(truth(lhs, vars)? || truth(rhs, vars)?),
			BinaryOp::With => truth(lhs, vars),
			BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::Eq | BinaryOp::Ne => {
				// `a<x<b` is `(a<x)<b`.
				if let MathNode::Binary { op: o, rhs: mid, .. } = lhs.as_ref()
					&& matches!(o, BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge)
				{
					return Some(truth(lhs, vars)? && compare(*op, value(mid, vars)?, value(rhs, vars)?)?);
				}
				compare(*op, value(lhs, vars)?, value(rhs, vars)?)
			}
			_ => None,
		},
		_ => None,
	}
}

fn compare(op: BinaryOp, a: C, b: C) -> Option<bool> {
	let near = (a - b).abs() <= 1e-9 * (1.0 + a.abs());
	Some(match op {
		BinaryOp::Eq => near,
		BinaryOp::Ne => !near,
		_ if !a.real() || !b.real() => return None,
		BinaryOp::Lt => a.0 < b.0,
		BinaryOp::Le => a.0 <= b.0,
		BinaryOp::Gt => a.0 > b.0,
		_ => a.0 >= b.0,
	})
}

struct Rng(u64);
impl Rng {
	fn below(&mut self, n: u64) -> u64 {
		self.0 = self
			.0
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1_442_695_040_888_963_407);
		(self.0 >> 33) % n
	}
	fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
		of[self.below(of.len() as u64) as usize]
	}
	fn int(&mut self) -> String {
		self.pick(&["1", "2", "3", "4", "5", "6", "7", "9"]).to_owned()
	}
	/// A polynomial or rational piece.
	fn atom(&mut self, v: &str) -> String {
		match self.below(8) {
			0 => v.to_owned(),
			1 => format!("({v}+{})", self.int()),
			2 => format!("({}*{v}-{})", self.int(), self.int()),
			3 => format!("{v}^2"),
			4 => format!("({v}^2+{})", self.int()),
			5 => format!("({v}^2-{}*{v}+{})", self.int(), self.int()),
			6 => self.int(),
			_ => format!("({}-{v})", self.int()),
		}
	}
	fn poly(&mut self, v: &str) -> String {
		let mut s = self.atom(v);
		for _ in 0..self.below(3) {
			s = match self.below(3) {
				0 => format!("{s}*{}", self.atom(v)),
				1 => format!("({s}+{})", self.atom(v)),
				_ => format!("({s}-{})", self.atom(v)),
			};
		}
		s
	}
	fn expr(&mut self, v: &str, depth: u32) -> String {
		if depth == 0 {
			return self.atom(v);
		}
		let a = self.expr(v, depth - 1);
		match self.below(14) {
			0 | 1 => format!("({a}+{})", self.expr(v, depth - 1)),
			2 => format!("({a}-{})", self.expr(v, depth - 1)),
			3 | 4 => format!("{a}*{}", self.expr(v, depth - 1)),
			5 | 6 => format!("({a})/({})", self.expr(v, depth - 1)),
			7 => format!(
				"({a})^{}",
				self.pick(&["2", "3", "(1/2)", "(1/3)", "(-1)", "(3/2)", "(2/3)"])
			),
			8 => format!("√({a})"),
			9 => format!("{}({a})", self.pick(&["sin", "cos", "tan"])),
			10 => format!("ln({a})"),
			11 => format!("e^({a})"),
			12 => format!("{}({a})", self.pick(&["abs", "tan⁻¹", "sin⁻¹", "sinh", "cosh", "tanh"])),
			_ => format!("{}^({a})", self.pick(&["2", "3", "10"])),
		}
	}
}

struct Ask {
	cas: GiacCas,
	settings: DisplaySettings,
	bad: Vec<String>,
	seen: u32,
	unknown: u32,
	errors: u32,
}

impl Ask {
	/// The value of an entry's result; an error or a result left as asked gives `None`.
	fn get(&mut self, input: &str) -> Option<MathNode> {
		let n = parse(input).unwrap_or_else(|e| panic!("{input}: {e}"));
		match self.cas.evaluate(&n, &self.settings) {
			Ok(o) => Some(o.value),
			Err(e) => {
				self.errors += 1;
				if std::env::var_os("EQ_ERRORS").is_some() {
					println!("{input}: {}", e.display());
				}
				None
			}
		}
	}
	fn fault(&mut self, input: &str, got: &MathNode, why: String) {
		let line = format!("{input}  gives  {}  ({why})", to_linear(got));
		println!("{line}");
		self.bad.push(line);
	}
	/// `got` must have the value `want` says at each point.
	fn same(
		&mut self,
		input: &str,
		got: &MathNode,
		var: &str,
		points: &[f64],
		tol: f64,
		want: impl Fn(f64) -> Option<f64>,
	) {
		let mut compared = 0;
		for &p in points {
			let Some(w) = want(p).filter(|w| w.is_finite() && w.abs() < 1e9) else {
				continue;
			};
			let Some(g) = value(got, &[(var, p), ("a", 1.7)]) else {
				self.unknown += 1;
				return;
			};
			compared += 1;
			if g.0.is_nan() || (g - C(w, 0.0)).abs() > tol * (1.0 + w.abs()) {
				self.fault(input, got, format!("at {var}={p}: {w}, not {g:?}"));
				return;
			}
		}
		self.seen += u32::from(compared > 0);
	}
}

const POINTS: [f64; 9] = [0.37, 1.23, 2.71, 4.4, 7.9, -0.41, -1.37, -2.9, -6.3];

/// `e` at `p`, only where every part of it is real.
fn at(e: &MathNode, var: &str, p: f64) -> Option<f64> {
	fn all_real(n: &MathNode, vars: Vars) -> bool {
		let here = value(n, vars).is_none_or(|v| v.real() && v.0.abs() < 2e4);
		here && match n {
			MathNode::Binary { lhs, rhs, .. } => all_real(lhs, vars) && all_real(rhs, vars),
			MathNode::Prefix { arg, .. } => all_real(arg, vars),
			MathNode::Call { args, .. } => args.iter().all(|a| all_real(a, vars)),
			_ => true,
		}
	}
	let vars = [(var, p), ("a", 1.7)];
	if !all_real(e, &vars) {
		return None;
	}
	value(e, &vars).map(|v| v.0)
}

fn slope(f: impl Fn(f64) -> Option<f64>, p: f64) -> Option<f64> {
	let h = 1e-3 * (1.0 + p.abs());
	let d = |h: f64| Some((f(p + h)? - f(p - h)?) / (2.0 * h));
	let (a, b) = (d(h)?, d(h / 2.0)?);
	// Richardson, and only where the two agree.
	let r = (4.0 * b - a) / 3.0;
	((a - b).abs() < 1e-3 * (1.0 + r.abs())).then_some(r)
}

fn solutions(n: &MathNode, out: &mut Vec<MathNode>) -> bool {
	match n {
		MathNode::Binary {
			op: BinaryOp::Or,
			lhs,
			rhs,
		} => solutions(lhs, out) && solutions(rhs, out),
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if matches!(lhs.as_ref(), MathNode::Symbol(s) if s == "x") => {
			out.push(rhs.as_ref().clone());
			true
		}
		MathNode::Constant(Constant::False) => true,
		_ => false,
	}
}

#[test]
fn results_have_the_value_of_their_entry() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let env = |k: &str| std::env::var(k).ok();
	let number = |k: &str, d: u64| env(k).and_then(|v| v.parse().ok()).unwrap_or(d);
	let mut rng = Rng(number("EQ_SEED", 1));
	let only = env("EQ_ONLY").unwrap_or_default();
	let on = |k: &str| only.is_empty() || only.split(',').any(|o| o == k);
	let mut cas = GiacCas::new();
	cas.set_timeout(Duration::from_secs(6));
	let mut t = Ask {
		cas,
		settings: DisplaySettings::default(),
		bad: Vec::new(),
		seen: 0,
		unknown: 0,
		errors: 0,
	};
	for _ in 0..number("EQ_CASES", 40) {
		let depth = 1 + rng.below(2) as u32;
		let e = rng.expr("x", depth);
		let node = parse(&e).unwrap();
		let f = |p: f64| at(&node, "x", p);
		if on("same") {
			for w in [
				"#",
				"expand(#)",
				"expand(#,x)",
				"factor(#)",
				"factor(#,x)",
				"comDenom(#)",
				"propFrac(#)",
				"tExpand(#)",
				"tCollect(#)",
			] {
				let input = w.replace('#', &e);
				if let Some(got) = t.get(&input) {
					t.same(&input, &got, "x", &POINTS, 1e-6, f);
				}
			}
		}
		if on("diff") {
			let input = format!("\u{F008}({e},x)");
			if let Some(got) = t.get(&input) {
				t.same(&input, &got, "x", &POINTS, 1e-3, |p| slope(f, p));
			}
		}
		if on("int") {
			let small = if rng.below(2) == 0 {
				rng.expr("x", 1)
			} else {
				format!("({})/({})", rng.poly("x"), rng.poly("x"))
			};
			let sn = parse(&small).unwrap();
			let g = |p: f64| at(&sn, "x", p);
			let input = format!("∫({small},x)");
			if let Some(got) = t.get(&input) {
				for p in POINTS {
					let Some(w) = g(p).filter(|w| w.abs() < 1e4) else {
						continue;
					};
					let part = |q: f64| value(&got, &[("x", q), ("a", 1.7)]);
					if part(p).is_none() {
						t.unknown += 1;
						break;
					}
					let (Some(re), Some(im)) = (slope(|q| part(q).map(|v| v.0), p), slope(|q| part(q).map(|v| v.1), p))
					else {
						continue;
					};
					t.seen += 1;
					if (re - w).abs() > 1e-3 * (1.0 + w.abs()) || im.abs() > 1e-3 * (1.0 + w.abs()) {
						t.fault(&input, &got, format!("its derivative at {p} is {re}+{im}i, not {w}"));
						break;
					}
				}
			}
			let (lo, hi) = [(0.0, 1.0), (1.0, 3.0), (-2.0, 1.0), (-1.0, 4.0)][rng.below(4) as usize];
			let n = 4000;
			let ys: Option<Vec<f64>> = (0..=n)
				.map(|i| g(lo + (hi - lo) * f64::from(i) / f64::from(n)).filter(|y| y.abs() < 1e3))
				.collect();
			// A jump between neighbours is a pole or a step.
			let smooth = |ys: &Vec<f64>| ys.windows(2).all(|w| (w[0] - w[1]).abs() < 0.2 * (1.0 + w[0].abs()));
			if let Some(ys) = ys.filter(smooth) {
				let h = (hi - lo) / f64::from(n);
				let sum: f64 = ys
					.iter()
					.enumerate()
					.map(|(i, y)| {
						y * if i == 0 || i == n as usize {
							1.0
						} else if i % 2 == 1 {
							4.0
						} else {
							2.0
						}
					})
					.sum::<f64>()
					* h
					/ 3.0;
				let input = format!("∫({small},x,{},{})", lo as i32, hi as i32);
				if let Some(got) = t.get(&input) {
					t.same(&input, &got, "x", &[1.0], 1e-4, |_| Some(sum));
				}
			}
		}
		if on("solve") {
			let lhs = if rng.below(2) == 0 {
				rng.poly("x")
			} else {
				rng.expr("x", 1)
			};
			let c = rng.int();
			let en = parse(&format!("{lhs}-{c}")).unwrap();
			let g = |p: f64| at(&en, "x", p);
			let input = format!("solve({lhs}={c},x)");
			if let Some(got) = t.get(&input) {
				let mut found = Vec::new();
				if solutions(&got, &mut found) {
					let vals: Vec<Option<f64>> = found
						.iter()
						.map(|s| value(s, &[]).filter(|v| v.real()).map(|v| v.0))
						.collect();
					if vals.iter().all(Option::is_some) {
						t.seen += 1;
						let vals: Vec<f64> = vals.into_iter().flatten().collect();
						for &v in &vals {
							let near = [v, v + 1e-7, v - 1e-7]
								.iter()
								.filter_map(|&q| g(q))
								.any(|y| y.abs() < 1e-3);
							if !near {
								t.fault(&input, &got, format!("{v} is no solution: {:?}", g(v)));
								break;
							}
						}
						// Each sign change on [-10,10] is a solution.
						let mut prev: Option<(f64, f64)> = None;
						for i in 0..=2000 {
							let p = -10.0 + 0.010_003 * f64::from(i);
							let y = g(p);
							if let (Some((q, a)), Some(b)) = (prev, y)
								&& a * b < 0.0
								&& (a - b).abs() < 5.0
							{
								let (mut l, mut r, sign) = (q, p, a.signum());
								for _ in 0..60 {
									let m = (l + r) / 2.0;
									if g(m).is_some_and(|v| v.signum() == sign) {
										l = m
									} else {
										r = m
									}
								}
								if g(l).is_some_and(|v| v.abs() < 1e-6) && !vals.iter().any(|v| (v - l).abs() < 1e-5) {
									t.fault(&input, &got, format!("the solution {l} is missing"));
									break;
								}
							}
							prev = y.map(|y| (p, y));
						}
					}
				}
			}
			let op = rng.pick(&["<", ">", "≤", "≥"]);
			let input = format!("solve({lhs}{op}{c},x)");
			if let Some(got) = t.get(&input) {
				for p in POINTS.iter().copied().chain([3.3, 5.1, -4.2, -9.1, 0.05, 11.0]) {
					let Some(y) = g(p).filter(|y| y.abs() > 1e-6) else {
						continue;
					};
					let want = if op == "<" || op == "≤" { y < 0.0 } else { y > 0.0 };
					let Some(says) = truth(&got, &[("x", p)]) else {
						t.unknown += 1;
						break;
					};
					t.seen += 1;
					if says != want {
						t.fault(&input, &got, format!("at x={p} it is {want}"));
						break;
					}
				}
			}
		}
		if on("limit") {
			let p = rng.below(4) as i32;
			let input = format!("limit({e},x,{p})");
			let p = f64::from(p);
			let (l, r) = (
				[1e-3, 1e-4, 1e-5].map(|h| f(p - h)),
				[1e-3, 1e-4, 1e-5].map(|h| f(p + h)),
			);
			if let ([Some(a), Some(b), Some(c)], [Some(d), Some(g), Some(h)]) = (l, r)
				&& (c - h).abs() < 1e-3
				&& (b - c).abs() < 1e-3
				&& (g - h).abs() < 1e-3
				&& (a - b).abs() < 1e-2
				&& (d - g).abs() < 1e-2
				&& let Some(got) = t.get(&input)
			{
				t.same(&input, &got, "x", &[1.0], 1e-2, |_| Some((c + h) / 2.0));
			}
		}
		if on("sum") {
			let term = match rng.below(4) {
				0 => format!("{}^k", rng.int()),
				1 => format!("({})/(k^2+k)", rng.int()),
				2 => format!("k*{}^k", rng.int()),
				_ => rng.poly("k"),
			};
			let tn = parse(&term).unwrap();
			for (name, start) in [("∑", 0.0), ("∏", 1.0)] {
				let input = format!("{name}({term},k,1,n)");
				let total = |n: f64| {
					(1..=n as i32).try_fold(start, |acc, k| {
						let v = at(&tn, "k", f64::from(k))?;
						Some(if start == 0.0 { acc + v } else { acc * v })
					})
				};
				// Of a product with a zero factor TI gives the 0 of every n from there on.
				let zero = start == 1.0 && total(9.0) == Some(0.0);
				let ends: &[f64] = if zero { &[9.0] } else { &[1.0, 2.0, 5.0] };
				if let Some(got) = t.get(&input) {
					t.same(&input, &got, "n", ends, 1e-6, total);
				}
			}
		}
		if on("taylor") {
			let input = format!("taylor({e},x,3,1)");
			let h = 0.01;
			if let (Some(w), Some(near), Some(_)) = (f(1.0 + h), f(1.0), f(1.0 - h))
				&& w.abs() < 100.0
				&& (w - near).abs() < 0.5
				// sin(10^(x^2+3)) turns 70 times between 1 and 1.01.
				&& f(1.0 + h / 2.0).is_some_and(|m| (m - f64::midpoint(w, near)).abs() < 0.05)
				&& let Some(got) = t.get(&input)
			{
				t.same(&input, &got, "x", &[1.0 + h], 1e-4, |_| Some(w));
			}
		}
	}
	println!(
		"compared {}, not understood {}, errors {}, wrong {}",
		t.seen,
		t.unknown,
		t.errors,
		t.bad.len()
	);
	assert!(t.bad.is_empty(), "{:#?}", t.bad);
}
