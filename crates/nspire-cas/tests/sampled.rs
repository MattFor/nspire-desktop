//! Everyday entries made by chance, each answer compared with the entry at many places: a solution solves the equation,
//! an inequality holds where its answer does, a change of sign has a zero beside it, no sampled value lies below
//! `fMin`, an integral is near a sum. An entry that comes back as typed, and an error, is no fault.
//!
//! `NSPIRE_SAMPLED=4000 NSPIRE_SAMPLED_SEED=7 NSPIRE_SAMPLED_OUT=faults.txt cargo test -p nspire-cas --test sampled`
//! asks more of them; the numbers of each kind and the faults go to the file.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::eval::{Environment, Num, Value, compile};
use nspire_math::format::{AngleMode, DisplaySettings};
use nspire_math::{BinaryOp, Constant, MathNode, PrefixOp, chars, parse, to_linear};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Values of the letters and of the arbitrary constants.
#[derive(Clone, Default)]
struct Put(Vec<(String, f64)>);

impl Environment for Put {
	fn variable(&self, name: &str) -> Option<Value> {
		let value = self.0.iter().find(|(k, _)| *k == name)?.1;
		Some(Value::Number(Num::Approx(value)))
	}
}

impl Put {
	fn with(&self, name: &str, value: f64) -> Self {
		let mut next = self.clone();
		next.0.push((name.to_owned(), value));
		next
	}
}

type F = Box<dyn Fn(f64) -> f64>;

/// `n` as a function of `x`; infinite for ±∞, not a number where it has no value.
fn function(n: &MathNode, x: &str, put: &Put) -> Option<F> {
	match n {
		MathNode::Constant(Constant::Infinity) => return Some(Box::new(|_| f64::INFINITY)),
		MathNode::Prefix { op: PrefixOp::Neg, arg } if **arg == MathNode::Constant(Constant::Infinity) => {
			return Some(Box::new(|_| f64::NEG_INFINITY));
		}
		_ => {}
	}
	let f = compile(n, x, put, AngleMode::Radian).ok()?;
	Some(Box::new(move |t| f.eval(t)))
}

fn value(n: &MathNode, put: &Put) -> Option<f64> {
	Some(function(n, "\u{1}", put)?(0.0)).filter(|v| !v.is_nan())
}

fn same(a: f64, b: f64) -> bool {
	a == b || (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

fn is_relation(op: BinaryOp) -> bool {
	matches!(op, BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge)
}

type Truth = Box<dyn Fn(f64) -> bool>;

/// Where a combination of relations holds; false where a side has no value.
fn truth(n: &MathNode, x: &str, put: &Put) -> Option<Truth> {
	match n {
		MathNode::Constant(Constant::True) => Some(Box::new(|_| true)),
		MathNode::Constant(Constant::False) => Some(Box::new(|_| false)),
		MathNode::Binary {
			op: op @ (BinaryOp::And | BinaryOp::Or),
			lhs,
			rhs,
		} => {
			let (a, b, and) = (truth(lhs, x, put)?, truth(rhs, x, put)?, *op == BinaryOp::And);
			Some(Box::new(move |t| if and { a(t) && b(t) } else { a(t) || b(t) }))
		}
		MathNode::Binary { op, lhs, rhs } => {
			let (op, before) = (*op, chain(lhs));
			let left = match before {
				Some(middle) if is_relation(op) => function(middle, x, put)?,
				_ => function(lhs, x, put)?,
			};
			let first = match before {
				Some(_) if is_relation(op) => Some(truth(lhs, x, put)?),
				_ => None,
			};
			let right = function(rhs, x, put)?;
			if !is_relation(op) && !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
				return None;
			}
			Some(Box::new(move |t| {
				let (a, b) = (left(t), right(t));
				// x≠√(a) says nothing for a<0.
				if op == BinaryOp::Ne && (a.is_nan() || b.is_nan()) {
					return true;
				}
				if a.is_nan() || b.is_nan() || first.as_ref().is_some_and(|f| !f(t)) {
					return false;
				}
				let same = same(a, b);
				match op {
					BinaryOp::Lt => a < b && !same,
					BinaryOp::Le => a < b || same,
					BinaryOp::Gt => a > b && !same,
					BinaryOp::Ge => a > b || same,
					BinaryOp::Eq => same,
					_ => !same,
				}
			}))
		}
		_ => None,
	}
}

/// b in (a<b)<c
fn chain(n: &MathNode) -> Option<&MathNode> {
	match n {
		MathNode::Binary { op, rhs, .. } if is_relation(*op) => Some(rhs),
		_ => None,
	}
}

fn split<'n>(n: &'n MathNode, by: BinaryOp, out: &mut Vec<&'n MathNode>) {
	match n {
		MathNode::Binary { op, lhs, rhs } if *op == by => {
			split(lhs, by, out);
			split(rhs, by, out);
		}
		n => out.push(n),
	}
}

fn parts(n: &MathNode, by: BinaryOp) -> Vec<&MathNode> {
	let mut out = Vec::new();
	split(n, by, &mut out);
	out
}

fn names(n: &MathNode) -> Vec<String> {
	let text = to_linear(n);
	let mut out = Vec::new();
	let special = |c: char| c.to_string().starts_with(chars::ARB_REAL) || c.to_string().starts_with(chars::ARB_INT);
	let mut all = text.chars().peekable();
	while let Some(c) = all.next() {
		if !c.is_alphabetic() && !special(c) {
			continue;
		}
		let mut word = c.to_string();
		while let Some(d) = all.next_if(|d| d.is_alphanumeric()) {
			word.push(d);
		}
		if all.peek() != Some(&'(') && !["and", "or", "true", "false", "ℯ", "π", "ᴇ"].contains(&word.as_str()) {
			out.push(word);
		}
	}
	out.sort();
	out.dedup();
	out
}

fn has(n: &MathNode, x: &str) -> bool {
	names(n).iter().any(|v| v == x)
}

/// Whether an answer says what the unknown is: x stands alone on a side of each relation.
fn is_solved(n: &MathNode, unknowns: &[&str]) -> bool {
	parts(n, BinaryOp::Or).iter().all(|a| {
		parts(a, BinaryOp::And).iter().all(|p| {
			let MathNode::Binary { op, lhs, rhs } = p else {
				return matches!(p, MathNode::Constant(Constant::True | Constant::False));
			};
			let alone = |n: &MathNode| matches!(n, MathNode::Symbol(v) if unknowns.contains(&v.as_str()));
			let without = |n: &MathNode| !unknowns.iter().any(|x| has(n, x));
			match lhs.as_ref() {
				MathNode::Binary {
					op: inner,
					lhs: a,
					rhs: b,
				} if is_relation(*inner) && is_relation(*op) => without(a) && alone(b) && without(rhs),
				l => without(rhs) && (alone(l) || without(l)),
			}
		})
	})
}

/// Numbers by chance, the same for each seed.
struct Dice(u64);

impl Dice {
	fn roll(&mut self, sides: u64) -> u64 {
		self.0 ^= self.0 << 13;
		self.0 ^= self.0 >> 7;
		self.0 ^= self.0 << 17;
		(self.0 >> 11) % sides
	}
	fn from<'t>(&mut self, of: &[&'t str]) -> &'t str {
		of[self.roll(of.len() as u64) as usize]
	}
	fn number(&mut self, low: i64, high: i64) -> i64 {
		low + self.roll((high - low + 1) as u64) as i64
	}
	/// 0 up to 1
	fn part(&mut self) -> f64 {
		self.roll(1 << 40) as f64 / (1u64 << 40) as f64
	}
}

/// `x+3`, `x-3` or `x`.
fn shifted(x: &str, by: i64) -> String {
	match by {
		0 => x.to_owned(),
		b if b < 0 => format!("{x}-{}", -b),
		b => format!("{x}+{b}"),
	}
}

/// A function of `x`, sometimes with the letter `a` in it.
fn term(d: &mut Dice, letter: bool) -> String {
	let (r, q, k) = (d.number(-3, 3), d.number(-3, 3), d.number(2, 4));
	let (p, o) = (shifted("x", r), shifted("x", q));
	if letter {
		return match d.roll(16) {
			0 => "a*x".into(),
			1 => format!("a*x+{k}"),
			2 => "x^2-a*x".into(),
			3 => "x^2-a".into(),
			4 => format!("({p})*(x-a)"),
			5 => format!("({p})*(x-a)/(x-a)"),
			6 => format!("(x-a)/({p})"),
			7 => format!("({p})/(x-a)"),
			8 => format!("a*({p})/({p})"),
			9 => "abs(x-a)".into(),
			10 => "a*x^2".into(),
			11 => format!("{k}*x^2-a"),
			12 => format!("a*abs({p})"),
			13 => "√(x-a)".into(),
			14 => "x^3-a*x".into(),
			_ => format!("a/({p})"),
		};
	}
	match d.roll(28) {
		0 => format!("{k}*x"),
		1 => p,
		2 => format!("x^2-{}", d.number(1, 5)),
		3 => format!("({p})*({o})"),
		4 => format!("({p})*({o})/({o})"),
		5 => format!(
			"(x^2-{})/({})",
			k * k,
			shifted("x", d.from(&["-1", "1"]).parse::<i64>().unwrap_or(1) * k)
		),
		6 => format!("({p})/({o})"),
		7 => format!("({p})/(({p})*({o}))"),
		8 => format!("{k}/({p})"),
		9 => format!("abs({p})"),
		10 => format!("abs({p})/({p})"),
		11 => format!("abs({k}*x-{})", d.number(1, 5)),
		12 => format!("√({p})"),
		13 => format!("√({k}-x)"),
		14 => format!("√(x^2-{})", d.number(1, 5)),
		15 => format!("x^3-{k}*x"),
		16 => format!("{}(x)", d.from(&["floor", "int", "ceiling", "iPart"])),
		17 => format!("floor(x/{k})"),
		18 => format!("mod(x,{k})"),
		19 => format!("piecewise({p},x<{q},{}-x,x≥{q})", d.number(-2, 4)),
		20 => format!("piecewise(x^2,x<{q},{p})"),
		21 => format!("when(x>{q},{p},{k}*x)"),
		22 => format!("sign({p})"),
		23 => format!("ln({p})"),
		24 => "ℯ^(x)".into(),
		25 => format!("max(x,{o})"),
		26 => format!("({p})^2"),
		_ => format!("1/x-1/({p})"),
	}
}

fn sum(d: &mut Dice, letter: bool) -> String {
	let first = term(d, letter);
	let plain = |t: &str| !t.starts_with('-');
	match d.roll(6) {
		0 | 1 => format!("{first}{}{}", d.from(&["+", "-"]), {
			let mut t = term(d, false);
			if !plain(&t) || t.contains(['+', '-']) {
				t = format!("({t})");
			}
			t
		}),
		2 => format!("({first})*({})", term(d, false)),
		_ => first,
	}
}

/// Bounds of the unknown: `x≥0 and x≤2`, `0≤x≤2`, one of them, or none.
fn bounds(d: &mut Dice) -> String {
	let (a, b) = (d.number(-3, 1), d.number(2, 5));
	match d.roll(8) {
		0 | 1 => format!("|{a}≤x≤{b}"),
		2 => format!("|x≥{a} and x≤{b}"),
		3 => format!("|x>{a}"),
		4 => format!("|x<{b}"),
		_ => String::new(),
	}
}

enum Kind {
	/// An equation or an inequality in x, with its conditions: `None` for zeros.
	Solve {
		body: String,
		given: String,
	},
	System {
		equations: Vec<String>,
	},
	/// y=f and y=g
	Meet {
		f: String,
		g: String,
		given: String,
	},
	Least {
		f: String,
		range: (i64, i64),
		max: bool,
	},
	Area {
		f: String,
		range: (i64, i64),
	},
}

struct Entry {
	text: String,
	letter: bool,
	kind: Kind,
}

/// A condition after `|`, or beside the equation.
fn asked(d: &mut Dice, body: &str, given: &str) -> String {
	match given.strip_prefix('|') {
		Some(c) if d.roll(3) == 0 => format!("solve({body} and {c},x)"),
		_ => format!("solve({body},x){given}"),
	}
}

fn entry(d: &mut Dice) -> Entry {
	let letter = d.roll(3) == 0;
	match d.roll(14) {
		12 => {
			let waves = [
				"sin(x)", "cos(x)", "tan(x)", "sin(2*x)", "cos(2*x)", "2*sin(x)", "sin(x)+1", "sin(x)^2", "√(x)",
				"ln(x)", "x", "x^2-2", "1/2", "abs(x)", "1",
			];
			let (f, mut g) = (d.from(&waves[..10]), d.from(&waves));
			if f == g {
				g = "cos(x)";
			}
			let given = d
				.from(&["|0≤x≤2*π", "|x>0", "|x≥0 and x<5", "|y>0", "|−3≤x≤3 and y≥0", "", ""])
				.replace('−', "-");
			let text = match (d.roll(3), given.strip_prefix('|')) {
				(0, Some(c)) => format!("solve(y={f} and y={g} and {c},{{x,y}})"),
				(1, _) => format!("zeros({{y-({f}),y-({g})}},{{x,y}}){given}"),
				_ => format!("solve({{y={f},y={g}}},{{x,y}}){given}"),
			};
			let kind = Kind::Meet {
				f: f.into(),
				g: g.into(),
				given,
			};
			Entry {
				text,
				letter: false,
				kind,
			}
		}
		13 => {
			let (p, k) = (shifted("x", d.number(-3, 3)), d.number(2, 4));
			let left = d.from(&[
				"abs(P)", "abs(K*x)", "(P)^2", "√(P)", "abs(P)/K", "x^2", "ℯ^(x)", "abs(P)+x",
			]);
			let body = format!(
				"{}={}",
				left.replace('P', &p).replace('K', &k.to_string()),
				d.from(&["a", "a^2", "a+1", "K*a", "abs(a)"])
			)
			.replace('K', &k.to_string());
			let c = d.number(-2, 2);
			let given = match d.roll(6) {
				0 => format!("|x>{c}"),
				1 => format!("|x<{c}"),
				2 => format!("|x>{c} and a>0"),
				3 => "|a>0".into(),
				4 => format!("|x≥{c} and a<{k}"),
				_ => bounds(d),
			};
			let text = asked(d, &body, &given);
			Entry {
				text,
				letter: true,
				kind: Kind::Solve { body, given },
			}
		}
		0..=3 => {
			let op = d.from(&["<", "≤", ">", "≥", ">", "≠"]);
			let right = match d.roll(4) {
				0 => d.number(-2, 4).to_string(),
				1 => term(d, false),
				_ => "0".into(),
			};
			let body = format!("{}{op}{right}", sum(d, letter));
			let given = match d.roll(4) {
				0 if letter => "|a>0".into(),
				0 | 1 => bounds(d),
				_ => String::new(),
			};
			let text = asked(d, &body, &given);
			let kind = Kind::Solve { body, given };
			Entry { text, letter, kind }
		}
		4 | 5 => {
			let right = match d.roll(4) {
				0 => d.number(-2, 4).to_string(),
				1 => term(d, false),
				_ => "0".into(),
			};
			let body = format!("{}={right}", sum(d, letter));
			let given = bounds(d);
			let text = asked(d, &body, &given);
			let kind = Kind::Solve { body, given };
			Entry { text, letter, kind }
		}
		6 => {
			let f = sum(d, letter);
			let given = bounds(d);
			let text = format!("zeros({f},x){given}");
			let kind = Kind::Solve {
				body: format!("{f}=0"),
				given,
			};
			Entry { text, letter, kind }
		}
		7 | 8 => {
			let mut side = || {
				let (p, k) = (d.number(-2, 2), d.number(1, 3));
				match d.roll(18) {
					0 => "x+y=a".into(),
					1 => format!("x-y={p}"),
					2 => "x*y=a".into(),
					3 => format!("x*y={p}"),
					4 => "x/y=a".into(),
					5 => format!("y/x={k}"),
					6 => "y/x=a".into(),
					7 => format!("x={k}*y"),
					8 => "x=a*y".into(),
					9 => format!("(x-{k})/y=a"),
					10 => format!("y*(x-{k})=0"),
					11 => format!("x^2+y^2={}", k * k),
					12 => "x^2=y^2".into(),
					13 => format!("x={p}"),
					14 => "a*x+y=1".into(),
					15 => format!("x^2-y={p}"),
					16 => "a*x=y".into(),
					_ => format!("x+{k}*y={p}"),
				}
			};
			let equations = vec![side(), side()];
			let letter = equations.iter().any(|e: &String| e.contains('a'));
			let text = match d.roll(3) {
				0 => format!("solve({{{}}},{{x,y}})", equations.join(",")),
				_ => format!("solve({},{{x,y}})", equations.join(" and ")),
			};
			let kind = Kind::System { equations };
			Entry { text, letter, kind }
		}
		9 | 10 => {
			let (max, f) = (d.roll(2) == 0, sum(d, letter));
			let range = (d.number(-3, 1), d.number(2, 5));
			let name = if max { "fMax" } else { "fMin" };
			let text = match d.roll(4) {
				0 => format!("{name}({f},x)|{}≤x≤{}", range.0, range.1),
				_ => format!("{name}({f},x,{},{})", range.0, range.1),
			};
			let kind = Kind::Least { f, range, max };
			Entry { text, letter, kind }
		}
		_ => {
			let f = sum(d, letter);
			let range = (d.number(-3, 1), d.number(2, 5));
			let text = format!("∫({f},x,{},{})", range.0, range.1);
			let kind = Kind::Area { f, range };
			Entry { text, letter, kind }
		}
	}
}

/// `form` with a line for L, a quadratic for Q, a whole number for N and one from 1 to 6 for K.
fn filled(d: &mut Dice, form: &str) -> String {
	let term = |k: i64, x: &str| match k {
		1 => x.to_owned(),
		-1 => format!("-{x}"),
		k => format!("{k}*{x}"),
	};
	let mut out = String::new();
	for c in form.chars() {
		match c {
			'L' => {
				let k = [1, 1, 1, 2, 3, -1, -2][d.roll(7) as usize];
				out += &shifted(&term(k, "x"), d.number(-6, 6));
			}
			'Q' => {
				let (a, b) = (d.number(-6, 6), d.number(-6, 6));
				let middle = match -(a + b) {
					0 => String::new(),
					k if k > 0 => format!("+{}", term(k, "x")),
					k => term(k, "x"),
				};
				out += &shifted(&format!("x^2{middle}"), a * b);
			}
			'N' => out += &d.number(-6, 6).to_string(),
			'K' => out += &d.number(1, 6).to_string(),
			c => out.push(c),
		}
	}
	out
}

/// Equations, inequalities and pairs of curves of a school book, with bounds after `|` or beside the equations.
fn school(d: &mut Dice) -> Entry {
	const FORMS: [&str; 30] = [
		"Q=N",
		"Q=L",
		"x^3-K*x=0",
		"(L)/(L)=N",
		"(L)/(L)=L",
		"K/(L)=L",
		"(Q)/(L)=N",
		"(L)/(Q)=N",
		"(L)/(L)=(L)/(L)",
		"1/(L)+1/(L)=N",
		"√(L)=N",
		"√(L)=L",
		"√(Q)=K",
		"√(L)=√(L)",
		"√(L)+√(L)=K",
		"abs(L)=K",
		"abs(L)=L",
		"abs(Q)=K",
		"abs(L)=abs(L)",
		"2^(L)=8",
		"2^(abs(x))=K",
		"ℯ^(L)=K",
		"ℯ^(2*x)-K*ℯ^(x)+K=0",
		"ln(L)=N",
		"ln(Q)=ln(L)",
		"log(L,2)=3",
		"x*ℯ^(-x)=2*x",
		"(L)*ln(x)=0",
		"(L)*√(x+3)=0",
		"(L)*abs(x)=0",
	];
	const CURVES: [&str; 14] = [
		"L", "L", "Q", "Q", "√(L)", "abs(L)", "K/x", "x^2", "x^3", "N", "√(x)", "ln(x)", "ℯ^(x)", "1/x^2",
	];
	let (a, b) = (d.number(-6, 2), d.number(3, 6));
	let given = match d.roll(12) {
		0 => format!("|x>{a}"),
		1 => format!("|x≥{a}"),
		2 => format!("|x<{b}"),
		3 => format!("|x≤{b}"),
		4 => format!("|{a}≤x≤{b}"),
		5 => format!("|{a}<x<{b}"),
		6 => format!("|x≥{a} and x≤{b}"),
		7 => format!("|x≠{a}"),
		8 => format!("|x>{a} and x≠{b}"),
		_ => String::new(),
	};
	let (text, kind) = if d.roll(3) == 0 {
		let form = d.from(&CURVES);
		let f = filled(d, form);
		let form = d.from(&CURVES);
		let mut g = filled(d, form);
		if f == g {
			g += "+1";
		}
		let text = match (d.roll(2), given.strip_prefix('|')) {
			(0, Some(c)) => format!("solve(y={f} and y={g} and {c},{{x,y}})"),
			_ => format!("solve({{y={f},y={g}}},{{x,y}}){given}"),
		};
		(text, Kind::Meet { f, g, given })
	} else {
		let form = d.from(&FORMS);
		let body = filled(d, form).replace('=', d.from(&["=", "=", "=", "<", "≤", ">", "≥"]));
		(asked(d, &body, &given), Kind::Solve { body, given })
	};
	Entry {
		text,
		letter: false,
		kind,
	}
}

/// The last ones are special in many an entry: TI has the general answer there too.
const LETTERS: [f64; 10] = [2.37, -1.61, 0.43, -3.29, 5.71, 0.0, 1.0, -1.0, 2.0, 4.0];
const GENERAL: usize = 5;

fn letters(letter: bool) -> Vec<Put> {
	if letter {
		LETTERS.iter().map(|a| Put::default().with("a", *a)).collect()
	} else {
		vec![Put::default()]
	}
}

/// The arbitrary constants of an answer with a few values each.
fn constants(n: &MathNode, put: &Put) -> Vec<Put> {
	let mut all = vec![put.clone()];
	for v in names(n) {
		let of: &[f64] = if v.starts_with(chars::ARB_INT) {
			&[-4.0, -3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0, 4.0]
		} else if v.starts_with(chars::ARB_REAL) {
			&[0.37, -1.83, 2.61]
		} else {
			continue;
		};
		all = all.iter().flat_map(|p| of.iter().map(|c| p.with(&v, *c))).collect();
	}
	all
}

enum Verdict {
	Right,
	Typed,
	/// The answer or the entry says more than this test reads.
	Open,
	/// Right but for one value of the letter, as a=0.
	Special(String),
	Wrong(String),
}

impl Verdict {
	/// With a root or a logarithm the answer holds for the letters for which it is real, and does not say so.
	fn wrong_root(put: &Put, rooted: bool, why: String) -> Self {
		match Verdict::wrong(put, why) {
			Verdict::Wrong(why) if rooted && !put.0.is_empty() => Verdict::Special(why),
			v => v,
		}
	}

	fn wrong(put: &Put, why: String) -> Self {
		let a = put.0.iter().find(|(k, _)| k == "a").map(|(_, v)| *v);
		match a {
			Some(a) if !LETTERS[..GENERAL].contains(&a) => Verdict::Special(format!("{why} with {:?}", put.0)),
			Some(_) => Verdict::Wrong(format!("{why} with {:?}", put.0)),
			None => Verdict::Wrong(why),
		}
	}
}

/// Whether the function is 0 at `t` as far as rounding tells: small beside its values a little further on.
fn is_root(f: &F, t: f64) -> bool {
	// √(x^2-3) has no value just before √(3), where the number for it can lie.
	let v = [0.0, 1e-15, -1e-15].map(|d| f(t + d * (1.0 + t.abs())));
	let Some(v) = v
		.into_iter()
		.filter(|v| !v.is_nan())
		.min_by(|a, b| a.abs().total_cmp(&b.abs()))
	else {
		return false;
	};
	let step = 1e-5 * (1.0 + t.abs());
	let around = [t - step, t + step].map(|t| f(t).abs());
	let near = around.into_iter().filter(|v| v.is_finite()).fold(0.0, f64::max);
	// x for x<0 and 1-x from 0 on: it comes to 0 and does not reach it.
	let least = around.into_iter().fold(f64::INFINITY, f64::min);
	if v != 0.0 && near > 0.1 && least < 1e-3 {
		return false;
	}
	v.abs() <= 1e-9 * (1.0 + near) || v.abs() < 1e-3 * near && near < 1.0
}

fn places(d: &mut Dice) -> Vec<f64> {
	let mut at: Vec<f64> = (-24..=24).map(|k| f64::from(k) / 4.0).collect();
	at.extend((0..160).map(|_| 24.0 * d.part() - 12.0));
	at.extend((0..20).map(|_| 400.0 * d.part() - 200.0));
	at.sort_by(f64::total_cmp);
	at
}

fn sides(body: &str) -> Option<(MathNode, bool)> {
	match parse(body).ok()? {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => Some((MathNode::binary(BinaryOp::Sub, *lhs, *rhs), true)),
		n => Some((n, false)),
	}
}

fn check_solve(body: &str, given: &str, letter: bool, answer: &MathNode, d: &mut Dice) -> Verdict {
	let Some((what, equation)) = sides(body) else {
		return Verdict::Open;
	};
	let given = match given.strip_prefix('|') {
		Some(g) => parse(g).ok(),
		None => None,
	};
	// zeros as an answer to solve
	let answer = match answer {
		MathNode::List(l) => {
			let mut all = MathNode::Constant(Constant::False);
			for v in l {
				let v = match v {
					MathNode::Call { name, args } if name.eq_ignore_ascii_case("piecewise") && args.len() == 2 => {
						let at = MathNode::binary(BinaryOp::Eq, MathNode::sym("x"), args[0].clone());
						MathNode::binary(BinaryOp::And, at, args[1].clone())
					}
					v => MathNode::binary(BinaryOp::Eq, MathNode::sym("x"), v.clone()),
				};
				all = if all == MathNode::Constant(Constant::False) {
					v
				} else {
					MathNode::binary(BinaryOp::Or, all, v)
				};
			}
			all
		}
		n => n.clone(),
	};
	if !is_solved(&answer, &["x"]) {
		return Verdict::Typed;
	}
	let mut read = false;
	for put in letters(letter) {
		let within = match &given {
			Some(g) => truth(g, "x", &put),
			None => Some(Box::new(|_| true) as Truth),
		};
		let Some(within) = within else { return Verdict::Open };
		if equation {
			let Some(f) = function(&what, "x", &put) else {
				return Verdict::Open;
			};
			// Each solution is one.
			let mut listed = Vec::new();
			for alternative in parts(&answer, BinaryOp::Or) {
				for put in constants(alternative, &put) {
					let mut at = None;
					let mut met = true;
					for p in parts(alternative, BinaryOp::And) {
						match p {
							MathNode::Binary {
								op: BinaryOp::Eq,
								lhs,
								rhs,
							} if **lhs == MathNode::sym("x") => at = Some(value(rhs, &put)),
							_ => {}
						}
					}
					let Some(at) = at else { continue };
					let Some(at) = at.filter(|v| v.is_finite()) else {
						continue;
					};
					for p in parts(alternative, BinaryOp::And) {
						met &= truth(p, "x", &put).is_some_and(|t| t(at));
					}
					// The bounds stay beside x=a: the user has them.
					if !met || letter && !within(at) {
						continue;
					}
					if !is_root(&f, at) {
						// sign(0) is ±1.
						if body.contains("sign(") {
							return Verdict::Open;
						}
						let rooted = body.contains('√') || body.contains("ln(");
						return Verdict::wrong_root(&put, rooted, format!("x={at} is no solution"));
					}
					if !within(at) {
						return Verdict::Wrong(format!("x={at} is outside of the bounds"));
					}
					listed.push(at);
				}
			}
			let Some(holds) = truth(&answer, "x", &put) else {
				return Verdict::Open;
			};
			let periodic = names(&answer).iter().any(|v| v.starts_with(chars::ARB_INT));
			let known = |t: f64| holds(t) || listed.iter().any(|l| (l - t).abs() <= 1e-5 * (1.0 + t.abs()));
			// Each change of sign is listed.
			let mut at: Vec<f64> = (0..=1600).map(|k| f64::from(k) / 64.0 - 12.5).collect();
			at.extend((-30..30).map(|k| f64::from(k) / 12.0));
			at.extend((0..60).map(|k| f64::from(17 * k - 510) / 10.0));
			at.sort_by(f64::total_cmp);
			for w in at.windows(2) {
				let (mut lo, mut hi) = (w[0], w[1]);
				if f(lo) == 0.0 && within(lo) && !known(lo) && !(periodic && lo.abs() > 6.0) {
					return Verdict::wrong(&put, format!("x={lo} is missing"));
				}
				if f(lo) * f(hi) >= 0.0 || f(lo).is_nan() || f(hi).is_nan() {
					continue;
				}
				for _ in 0..70 {
					let m = f64::midpoint(lo, hi);
					if f(m) * f(lo) > 0.0 { lo = m } else { hi = m }
				}
				// floor(x) jumps at 0 and not just before it.
				let neat = |t: f64| if t.abs() < 1e-12 { 0.0 } else { t };
				let near = [lo, hi]
					.into_iter()
					.map(neat)
					.find(|t| f(*t).abs() < 1e-9 && is_root(&f, *t));
				if let Some(t) = near
					&& within(t)
					&& !known(t)
					&& !(periodic && t.abs() > 6.0)
				{
					return Verdict::wrong(&put, format!("x={t} is missing"));
				}
			}
			read = true;
			continue;
		}
		let (Some(entry), Some(holds)) = (truth(&what, "x", &put), truth(&answer, "x", &put)) else {
			return Verdict::Open;
		};
		let about_a = |n: &MathNode| -> bool {
			parts(n, BinaryOp::And)
				.iter()
				.filter(|p| !has(p, "x"))
				.all(|p| truth(p, "x", &put).is_some_and(|t| t(0.0)))
		};
		if given.as_ref().is_some_and(|g| !about_a(g)) {
			continue;
		}
		// x≠2 is all that does not solve the equation, also where that has no value.
		let unequal = matches!(&what, MathNode::Binary { op: BinaryOp::Ne, .. });
		// sign(0) is ±1.
		let signs = body.contains("sign(");
		let sides = match &what {
			MathNode::Binary { lhs, rhs, .. } => (function(lhs, "x", &put), function(rhs, "x", &put)),
			_ => (None, None),
		};
		let (Some(left), Some(right)) = sides else {
			return Verdict::Open;
		};
		let mut at = places(d);
		let mut rooted = false;
		// Close to each end of the answer, and at it.
		for p in parts(&answer, BinaryOp::Or)
			.into_iter()
			.flat_map(|a| parts(a, BinaryOp::And))
		{
			let mut ends = Vec::new();
			if let MathNode::Binary { lhs, rhs, .. } = p {
				ends.push(rhs.as_ref());
				if let MathNode::Binary { lhs, .. } = lhs.as_ref()
					&& chain(p).is_some()
				{
					ends.push(lhs);
				}
			}
			for e in ends.into_iter().filter(|e| !has(e, "x")) {
				rooted |= value(e, &put).is_none();
				if let Some(e) = value(e, &put).filter(|v| v.abs() < 1e6) {
					at.extend([e - 1e-4, e + 1e-4, e - 0.03, e + 0.03]);
					// √(3) as a number lies beside √(3).
					at.extend(Some(e).filter(|e| (e * 48.0).fract() == 0.0));
				}
			}
		}
		for t in at {
			let (l, r) = (left(t), right(t));
			let nothing = l.is_nan() || r.is_nan() || l.is_infinite() || r.is_infinite();
			// An end that is no exact number: which side it falls to is rounding.
			let gap = (l - r).abs();
			if !nothing && gap > 0.0 && gap < 1e-7 * (1.0 + l.abs()) || (unequal || signs) && nothing {
				continue;
			}
			let want = !nothing && entry(t) && within(t);
			if want != holds(t) {
				let word = if want { "missing" } else { "no solution" };
				return Verdict::wrong_root(&put, rooted, format!("x={t} is {word}"));
			}
			read = true;
		}
	}
	if read { Verdict::Right } else { Verdict::Open }
}

fn check_system(equations: &[String], letter: bool, answer: &MathNode) -> Verdict {
	if !is_solved(answer, &["x", "y"]) {
		return Verdict::Typed;
	}
	let equations: Vec<MathNode> = equations.iter().filter_map(|e| parse(e).ok()).collect();
	let holds = |put: &Put| equations.iter().all(|e| truth(e, "\u{1}", put).is_some_and(|t| t(0.0)));
	let alternatives = parts(answer, BinaryOp::Or);
	let of = |a: &MathNode, x: &str| {
		parts(a, BinaryOp::And).into_iter().find_map(|p| match p {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} if **lhs == MathNode::sym(x) => Some(rhs.as_ref().clone()),
			_ => None,
		})
	};
	let met = |a: &MathNode, put: &Put| {
		let conditions = parts(a, BinaryOp::And)
			.into_iter()
			.filter(|p| !has(p, "x") && !has(p, "y"));
		conditions
			.into_iter()
			.all(|p| truth(p, "\u{1}", put).is_some_and(|t| t(0.0)))
	};
	let mut read = false;
	let (nothing, letter_there) = (*answer == MathNode::Constant(Constant::False), letter);
	for a in alternatives.iter().filter(|_| !nothing) {
		let (Some(x), Some(y)) = (of(a, "x"), of(a, "y")) else {
			return Verdict::Open;
		};
		// The letter as the conditions ask: a=0, a=−1 are among its values.
		for put in letters(letter).iter().flat_map(|p| constants(a, p)) {
			if !met(a, &put) {
				continue;
			}
			let (Some(x), Some(y)) = (value(&x, &put), value(&y, &put)) else {
				continue;
			};
			if !x.is_finite() || !y.is_finite() {
				continue;
			}
			read = true;
			if !holds(&put.with("x", x).with("y", y)) {
				return Verdict::wrong(&put, format!("x={x}, y={y} is no solution"));
			}
		}
	}
	// The points of a small grid that solve it.
	const GRID: [f64; 9] = [-2.0, -1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.0, 4.0];
	for letter in if letter { &GRID[..] } else { &GRID[..1] } {
		for (x, y) in GRID.iter().flat_map(|x| GRID.iter().map(move |y| (*x, *y))) {
			let put = Put::default().with("a", *letter);
			if !holds(&put.with("x", x).with("y", y)) {
				continue;
			}
			read = true;
			let there = alternatives.iter().filter(|_| !nothing).any(|a| {
				let (Some(nx), Some(ny)) = (of(a, "x"), of(a, "y")) else {
					return false;
				};
				// The constant that is an unknown itself has its value; others are looked for.
				let free: Vec<String> = (names(a).into_iter())
					.filter(|v| v.starts_with(chars::ARB_REAL))
					.collect();
				let mut puts = vec![put.clone()];
				for v in free {
					let mut tries: Vec<f64> = GRID.to_vec();
					tries.extend([
						x,
						y,
						1.0 / x,
						1.0 / y,
						-x,
						-y,
						x / letter,
						y / letter,
						letter - x,
						letter - y,
					]);
					tries.extend((-16..=16).map(|k| f64::from(k) / 4.0));
					tries.retain(|t| t.is_finite());
					puts = puts.iter().flat_map(|p| tries.iter().map(|t| p.with(&v, *t))).collect();
				}
				puts.iter().any(|p| {
					met(a, p) && value(&nx, p).is_some_and(|v| same(v, x)) && value(&ny, p).is_some_and(|v| same(v, y))
				})
			});
			if !there {
				let why = format!("x={x}, y={y} is missing with a={letter}");
				return if nothing || !letter_there {
					Verdict::Wrong(why)
				} else {
					Verdict::Special(why)
				};
			}
		}
	}
	if read { Verdict::Right } else { Verdict::Open }
}

fn check_meeting(f: &str, g: &str, given: &str, answer: &MathNode) -> Verdict {
	let empty = matches!(answer, MathNode::List(l) if l.is_empty()) || *answer == MathNode::Constant(Constant::False);
	let mut rows: Vec<(MathNode, MathNode, Vec<MathNode>)> = Vec::new();
	match answer {
		_ if empty => {}
		MathNode::Matrix(all) => rows.extend(all.iter().map(|r| (r[0].clone(), r[1].clone(), Vec::new()))),
		answer if !is_solved(answer, &["x", "y"]) => return Verdict::Typed,
		answer => {
			for a in parts(answer, BinaryOp::Or) {
				let (mut at, mut others) = ([None, None], Vec::new());
				for p in parts(a, BinaryOp::And) {
					match p {
						MathNode::Binary {
							op: BinaryOp::Eq,
							lhs,
							rhs,
						} if **lhs == MathNode::sym("x") => at[0] = Some(rhs.as_ref().clone()),
						MathNode::Binary {
							op: BinaryOp::Eq,
							lhs,
							rhs,
						} if **lhs == MathNode::sym("y") => at[1] = Some(rhs.as_ref().clone()),
						p => others.push(p.clone()),
					}
				}
				let [Some(x), Some(y)] = at else { return Verdict::Open };
				rows.push((x, y, others));
			}
		}
	}
	let given = given.strip_prefix('|').and_then(|g| parse(g).ok());
	let within = |x: f64, y: f64| {
		let put = Put::default().with("y", y);
		given.as_ref().is_none_or(|g| truth(g, "x", &put).is_some_and(|t| t(x)))
	};
	let (Ok(f), Ok(g)) = (parse(f), parse(g)) else {
		return Verdict::Open;
	};
	let (Some(f), Some(g)) = (function(&f, "x", &Put::default()), function(&g, "x", &Put::default())) else {
		return Verdict::Open;
	};
	let mut listed = Vec::new();
	for (x, y, others) in &rows {
		let both = MathNode::binary(BinaryOp::Eq, x.clone(), y.clone());
		let all = others
			.iter()
			.fold(both, |a, b| MathNode::binary(BinaryOp::And, a, b.clone()));
		for put in constants(&all, &Put::default()) {
			if !others.iter().all(|p| truth(p, "\u{1}", &put).is_some_and(|t| t(0.0))) {
				continue;
			}
			let (Some(x), Some(y)) = (value(x, &put), value(y, &put)) else {
				return Verdict::Wrong("a row is not real".into());
			};
			let near = |v: f64| (v - y).abs() < 1e-6 * (1.0 + y.abs());
			if !near(f(x)) || !near(g(x)) || !within(x, y) {
				return Verdict::Wrong(format!("x={x}, y={y} is no solution"));
			}
			listed.push(x);
		}
	}
	let gap = |t: f64| f(t) - g(t);
	for k in -1400..1400 {
		let (mut a, mut b) = (f64::from(k) * 0.005 + 0.0013, f64::from(k + 1) * 0.005 + 0.0013);
		if gap(a) * gap(b) >= 0.0 || !gap(a).is_finite() || !gap(b).is_finite() {
			continue;
		}
		for _ in 0..60 {
			let m = f64::midpoint(a, b);
			if gap(a) * gap(m) <= 0.0 { b = m } else { a = m }
		}
		// A pole changes the sign too.
		if gap(a).abs() < 1e-6
			&& within(a - 1e-6, f(a) - 1e-6)
			&& within(a + 1e-6, f(a) + 1e-6)
			// x≠1 leaves out 0.9999999999999999.
			&& within((a * 1e9).round() / 1e9, f(a))
			&& !listed.iter().any(|x| (x - a).abs() < 1e-6)
		{
			return Verdict::Wrong(format!("x={a} is missing"));
		}
	}
	Verdict::Right
}

fn check_least(f: &str, (lo, hi): (i64, i64), max: bool, letter: bool, answer: &MathNode) -> Verdict {
	if !is_solved(answer, &["x"]) {
		return Verdict::Typed;
	}
	let (lo, hi) = (lo as f64, hi as f64);
	let Ok(f) = parse(f) else { return Verdict::Open };
	let mut read = false;
	for put in letters(letter) {
		let Some(f) = function(&f, "x", &put) else {
			return Verdict::Open;
		};
		let g = |t: f64| {
			let v = if max { -f(t) } else { f(t) };
			if v.is_nan() { f64::INFINITY } else { v }
		};
		let mut least = (f64::INFINITY, 0.0);
		for k in 0..=6000 {
			let t = lo + (hi - lo) * f64::from(k) / 6000.0;
			if g(t) < least.0 {
				least = (g(t), t);
			}
		}
		if least.0 == f64::INFINITY {
			continue;
		}
		let mut best = f64::INFINITY;
		for a in parts(answer, BinaryOp::Or) {
			let mut at = Vec::new();
			let mut met = true;
			for p in parts(a, BinaryOp::And) {
				match p {
					MathNode::Binary { op, lhs, rhs } if has(p, "x") => {
						at.push(value(rhs, &put));
						if is_relation(*op) && chain(lhs).is_some() {
							let MathNode::Binary { lhs, .. } = lhs.as_ref() else {
								continue;
							};
							at.push(value(lhs, &put));
							if let [Some(b), Some(a)] = at[..] {
								at.push(Some(f64::midpoint(a, b)));
							}
						}
					}
					p => met &= truth(p, "x", &put).is_some_and(|t| t(0.0)),
				}
			}
			if !met {
				continue;
			}
			for t in at.into_iter().flatten() {
				if !letter && (t < lo - 1e-9 || t > hi + 1e-9) {
					return Verdict::Wrong(format!("x={t} is outside of the bounds"));
				}
				// A pole or a jump is reached from beside it.
				let there = [t, t - 1e-7, t + 1e-7]
					.into_iter()
					.filter(|t| *t >= lo - 1e-12 && *t <= hi + 1e-12)
					.map(g)
					.fold(f64::INFINITY, f64::min);
				// ln(x) comes to −∞ too slowly for a number near 0.
				if g(t) == f64::NEG_INFINITY || g(t) == f64::INFINITY && !letter {
					return Verdict::Open;
				}
				if !letter && least.0.is_finite() && there > least.0 + 1e-5 * (1.0 + least.0.abs()) {
					return Verdict::Wrong(format!("x={t} has {there}, x={} has {}", least.1, least.0));
				}
				best = best.min(there);
				read = true;
			}
		}
		if best > least.0 + 1e-4 * (1.0 + least.0.abs()) {
			return Verdict::wrong(&put, format!("x={} has {}, the answer {best}", least.1, least.0));
		}
	}
	if read { Verdict::Right } else { Verdict::Open }
}

fn check_area(f: &str, (lo, hi): (i64, i64), letter: bool, answer: &MathNode) -> Verdict {
	if to_linear(answer).contains('∫') {
		return Verdict::Typed;
	}
	let (lo, hi) = (lo as f64, hi as f64);
	let Ok(f) = parse(f) else { return Verdict::Open };
	let undef = *answer == MathNode::Constant(Constant::Undef);
	let mut read = false;
	for put in letters(letter) {
		let Some(f) = function(&f, "x", &put) else {
			return Verdict::Open;
		};
		let sum = |n: u32, power: bool| {
			let h = (hi - lo) / f64::from(n);
			let each = (0..n).map(|k| f(lo + h * (f64::from(k) + 0.5)));
			each.map(|v| if power { v.abs() } else { v }).sum::<f64>() * h
		};
		let (a, b) = (sum(4096, false), sum(65536, false));
		// The size grows without end where the integral has no value, and depends on how near a place comes to a pole.
		let (small, large) = (sum(4096, true), sum(65536, true));
		let level = |v: f64| (v - small).abs() < 0.02 * (1.0 + small.abs());
		let there = level(large) && [5003, 6007, 20011].into_iter().all(|n| level(sum(n, true)));
		let got = value(answer, &put).filter(|v| v.is_finite());
		if !letter && a.is_nan() && got.is_some() {
			return Verdict::Wrong("the function has no real value in a part".into());
		}
		if a.is_nan() || b.is_nan() {
			continue;
		}
		let slack = 8.0 * (a - b).abs() + 1e-4 * (1.0 + large.abs());
		match got {
			Some(v) if there => {
				read = true;
				if (v - b).abs() > slack {
					return Verdict::wrong(&put, format!("{v}, a sum gives {b}"));
				}
			}
			None if there && undef => {
				return Verdict::wrong(&put, format!("undef, a sum gives {b}"));
			}
			_ => {}
		}
	}
	if read { Verdict::Right } else { Verdict::Open }
}

/// Giac 2.0 has rows with a sign that is right for a<0 alone, Giac 1.9 has all four points.
#[test]
fn a_circle_and_a_hyperbola_meet_in_points_or_stay_as_typed() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	cas.set_timeout(std::time::Duration::from_secs(300));
	let entry = parse("solve(x^2+y^2=1 and x*y=a,{x,y})").unwrap();
	let answer = cas.evaluate(&entry, &DisplaySettings::default()).unwrap().value;
	let verdict = check_system(&["x^2+y^2=1".into(), "x*y=a".into()], true, &answer);
	assert!(!matches!(verdict, Verdict::Wrong(_)), "{}", to_linear(&answer));
}

#[test]
fn answers_agree_with_their_entries_at_many_places() {
	judge(entry, AngleMode::Radian, "");
}

/// In Degree: no entry has an angle in it.
#[test]
fn answers_of_a_school_book_agree_with_their_entries() {
	judge(school, AngleMode::Degree, "-school");
}

fn judge(make: fn(&mut Dice) -> Entry, angle: AngleMode, name: &str) {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let set = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
	let (count, seed) = (
		set("NSPIRE_SAMPLED").unwrap_or(200),
		set("NSPIRE_SAMPLED_SEED").unwrap_or(1),
	);
	let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
	for _ in 0..8 {
		dice.roll(2);
	}
	let mut cas = GiacCas::new();
	cas.set_timeout(std::time::Duration::from_secs(60));
	let settings = DisplaySettings {
		angle,
		..DisplaySettings::default()
	};
	let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
	let mut faults = Vec::new();
	let mut log = String::new();
	for _ in 0..count {
		let e = make(&mut dice);
		let node = parse(&e.text).unwrap_or_else(|error| panic!("{} does not parse: {error}", e.text));
		let started = std::time::Instant::now();
		let answer = cas.evaluate(&node, &settings).map(|o| o.value);
		let took = started.elapsed().as_millis();
		let verdict = match &answer {
			Err(_) => None,
			Ok(answer) => Some(match &e.kind {
				// Numbers of its own: the next entries do not depend on the answer.
				Kind::Solve { body, given } => check_solve(body, given, e.letter, answer, &mut Dice(seed | 1)),
				Kind::System { equations } => check_system(equations, e.letter, answer),
				Kind::Meet { f, g, given } => check_meeting(f, g, given, answer),
				Kind::Least { f, range, max } => check_least(f, *range, *max, e.letter, answer),
				Kind::Area { f, range } => check_area(f, *range, e.letter, answer),
			}),
		};
		let shown = match &answer {
			Ok(a) => to_linear(a),
			Err(error) => format!("Error {}", error.code()),
		};
		let (word, why) = match verdict {
			None => ("error", String::new()),
			Some(Verdict::Right) => ("right", String::new()),
			Some(Verdict::Typed) => ("typed", String::new()),
			Some(Verdict::Open) => ("open", String::new()),
			Some(Verdict::Special(why)) => ("special", why),
			Some(Verdict::Wrong(why)) => ("wrong", why),
		};
		*counts.entry(word).or_default() += 1;
		let _ = writeln!(log, "{word}\t{took}\t{}\t{shown}\t{why}", e.text);
		if word == "wrong" {
			faults.push(format!("{}\n  got {shown}\n  but {why}", e.text));
		}
	}
	println!("{counts:?}");
	if let Some(mut path) = std::env::var_os("NSPIRE_SAMPLED_OUT") {
		path.push(name);
		let written = std::fs::write(path, log);
		assert!(written.is_ok(), "{written:?}");
		return;
	}
	assert!(faults.is_empty(), "{}", faults.join("\n"));
}
