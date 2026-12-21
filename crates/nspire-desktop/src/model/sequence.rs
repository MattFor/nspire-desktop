//! The terms of the Graphs page's sequences `u1(n)=…`, worked out numerically: a term may use earlier terms of
//! its own sequence and the terms of the page's other sequences.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use nspire_math::MathNode;
use nspire_math::eval::{CompiledFunction, Environment, Num, UserFunction, Value, compile};
use nspire_math::format::AngleMode;

/// Terms worked out for one page: a document's range can be anything.
const MAX_TERMS: usize = 50_000;
/// How deep a term may ask for others it is built on.
const MAX_DEPTH: u32 = 64;
/// Marks the name that stands for a term inside a body.
const TERM: char = '\u{E0F0}';

/// One sequence of the page.
pub struct Rule<'a> {
	/// `u1`.
	pub name: &'a str,
	/// The body in `n`.
	pub body: &'a MathNode,
	/// The first terms, from `range[0]` on.
	pub initial: &'a [f64],
	/// nmin, nmax and nstep.
	pub range: [i64; 3],
}

/// A body whose calls of sequences are names, with the sequence and index each name stands for.
struct Prepared {
	body: MathNode,
	terms: Vec<(usize, MathNode)>,
}

fn prepare(rules: &[Rule], node: &MathNode, terms: &mut Vec<(usize, MathNode)>) -> MathNode {
	let mut each = |n: &MathNode| prepare(rules, n, terms);
	match node {
		MathNode::Call { name, args } => {
			let mut args: Vec<MathNode> = args.iter().map(each).collect();
			match rules.iter().position(|r| r.name.eq_ignore_ascii_case(name)) {
				Some(i) if args.len() == 1 => {
					terms.push((i, args.remove(0)));
					MathNode::Symbol(format!("{TERM}{}", terms.len() - 1))
				}
				_ => MathNode::Call {
					name: name.clone(),
					args,
				},
			}
		}
		MathNode::Prefix { op, arg } => MathNode::prefix(*op, each(arg)),
		MathNode::Postfix { op, arg } => MathNode::postfix(*op, each(arg)),
		MathNode::Binary { op, lhs, rhs } => {
			let lhs = each(lhs);
			MathNode::binary(*op, lhs, each(rhs))
		}
		MathNode::List(items) => MathNode::List(items.iter().map(each).collect()),
		_ => node.clone(),
	}
}

/// The problem's definitions and the terms a body asks for.
struct WithTerms<'a>(&'a dyn Environment, &'a [f64]);

impl Environment for WithTerms<'_> {
	fn variable(&self, name: &str) -> Option<Value> {
		match name.strip_prefix(TERM) {
			Some(i) => Some(Value::Number(Num::Approx(*self.1.get(i.parse::<usize>().ok()?)?))),
			None => self.0.variable(name),
		}
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		self.0.function(name)
	}
}

/// The page's sequences ready to work out.
pub struct Sequences<'a> {
	rules: &'a [Rule<'a>],
	bodies: Vec<Prepared>,
	env: &'a dyn Environment,
	angle: AngleMode,
	known: RefCell<HashMap<(usize, i64), f64>>,
	left: Cell<usize>,
}

impl<'a> Sequences<'a> {
	/// The sequences `rules` with the problem's definitions `env`.
	pub fn new(rules: &'a [Rule<'a>], env: &'a dyn Environment, angle: AngleMode) -> Sequences<'a> {
		let bodies = rules
			.iter()
			.map(|r| {
				let mut terms = Vec::new();
				let body = prepare(rules, r.body, &mut terms);
				Prepared { body, terms }
			})
			.collect();
		Sequences {
			rules,
			bodies,
			env,
			angle,
			known: RefCell::default(),
			left: Cell::new(MAX_TERMS),
		}
	}

	fn compile(&self, node: &MathNode, terms: &[f64]) -> Option<CompiledFunction> {
		compile(node, "n", &WithTerms(self.env, terms), self.angle).ok()
	}

	/// Term `n` of sequence `i`; NaN where it has none.
	fn term(&self, i: usize, n: i64, depth: u32) -> f64 {
		let rule = &self.rules[i];
		let Some(at) = n.checked_sub(rule.range[0]).and_then(|k| usize::try_from(k).ok()) else {
			return f64::NAN;
		};
		if let Some(v) = rule.initial.get(at) {
			return *v;
		}
		if let Some(v) = self.known.borrow().get(&(i, n)) {
			return *v;
		}
		if depth > MAX_DEPTH || self.left.get() == 0 {
			return f64::NAN;
		}
		self.left.set(self.left.get() - 1);
		let Prepared { body, terms } = &self.bodies[i];
		let mut values = Vec::with_capacity(terms.len());
		for (j, index) in terms {
			let m = self.compile(index, &values).map_or(f64::NAN, |f| f.eval(n as f64));
			let whole = m.fract() == 0.0 && m.abs() < 1e15;
			values.push(if whole {
				self.term(*j, m as i64, depth + 1)
			} else {
				f64::NAN
			});
		}
		let v = self.compile(body, &values).map_or(f64::NAN, |f| f.eval(n as f64));
		self.known.borrow_mut().insert((i, n), v);
		v
	}

	/// Each sequence's terms `(n, u(n))` from nmin to nmax by nstep, those that are no number left out.
	pub fn terms(&self) -> Vec<Vec<(f64, f64)>> {
		// One n after the other over all sequences, so each term finds the earlier ones ready.
		let next = |n: i64| {
			let ranges = self.rules.iter().map(|r| r.range);
			ranges.filter(|r| n.max(r[0]) <= r[1]).map(|r| n.max(r[0])).min()
		};
		let mut out = vec![Vec::new(); self.rules.len()];
		let mut at = next(i64::MIN);
		while let Some(n) = at.filter(|_| self.left.get() > 0) {
			at = n.checked_add(1).and_then(next);
			for (i, r) in self.rules.iter().enumerate() {
				let [lo, hi, step] = r.range;
				if !(lo..=hi).contains(&n) {
					continue;
				}
				let v = self.term(i, n, 0);
				if v.is_finite() && step > 0 && (n - lo) % step == 0 {
					out[i].push((n as f64, v));
				}
			}
		}
		out
	}

	/// Custom: each n of `range` where both sequences of `pair` have a term, with the two terms.
	pub fn pairs(&self, pair: &[String; 2], [lo, hi, step]: [i64; 3]) -> Vec<(f64, (f64, f64))> {
		let named = |name: &String| self.rules.iter().position(|r| r.name.eq_ignore_ascii_case(name));
		let (Some(x), Some(y)) = (named(&pair[0]), named(&pair[1])) else {
			return Vec::new();
		};
		let step = usize::try_from(step).unwrap_or(1).max(1);
		(lo..=hi)
			.step_by(step)
			.take(MAX_TERMS)
			.map(|n| (n as f64, (self.term(x, n, 0), self.term(y, n, 0))))
			.filter(|(_, (x, y))| x.is_finite() && y.is_finite())
			.collect()
	}

	/// Whether sequence `i` asks for a term of its own before the first one: TI's `Too few initial terms`.
	pub fn too_few_initial(&self, i: usize) -> bool {
		let r = &self.rules[i];
		let n = r.range[0].saturating_add_unsigned(r.initial.len() as u64);
		n <= r.range[1]
			&& self.bodies[i].terms.iter().filter(|t| t.0 == i).any(|(_, index)| {
				self.compile(index, &[])
					.is_some_and(|f| f.eval(n as f64) < r.range[0] as f64)
			})
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_math::eval::NoEnvironment;

	fn terms(list: &[(&str, &str, &[f64], [i64; 3])]) -> Vec<Vec<(f64, f64)>> {
		let bodies: Vec<MathNode> = list.iter().map(|l| nspire_math::parse(l.1).expect("a body")).collect();
		let rules: Vec<Rule> = list
			.iter()
			.zip(&bodies)
			.map(|(l, body)| Rule {
				name: l.0,
				body,
				initial: l.2,
				range: l.3,
			})
			.collect();
		Sequences::new(&rules, &NoEnvironment, AngleMode::Radian).terms()
	}

	/// TI's Custom: a dot per n where both sequences have a term; an unknown sequence or a huge range ends at once.
	#[test]
	fn custom_pairs_the_terms_of_two_sequences() {
		let bodies = ["u1(n-1)+u1(n-2)", "n/2"].map(|t| nspire_math::parse(t).expect("a body"));
		let first = [1.0, 1.0];
		let rules = [
			Rule {
				name: "u1",
				body: &bodies[0],
				initial: &first,
				range: [1, 99, 1],
			},
			Rule {
				name: "u2",
				body: &bodies[1],
				initial: &[],
				range: [2, 99, 1],
			},
		];
		let all = Sequences::new(&rules, &NoEnvironment, AngleMode::Radian);
		let pair = |x: &str, y: &str| [x.to_owned(), y.to_owned()];
		let want = [(3.0, (2.0, 1.5)), (5.0, (5.0, 2.5))];
		assert_eq!(all.pairs(&pair("U1", "u2"), [1, 5, 2]), want);
		assert_eq!(all.pairs(&pair("u1", "u3"), [1, 5, 1]), []);
		assert!(
			all.pairs(&pair("u1", "u2"), [-1_000_000_000, 1_000_000_000, 1])
				.is_empty()
		);
	}

	#[test]
	fn recursive_and_plain_sequences() {
		let t = terms(&[
			("u1", "0.5*u1(n-1)+3", &[1.0], [1, 4, 1]),
			("u2", "u2(n-1)+u2(n-2)", &[1.0, 1.0], [1, 99, 1]),
			("u3", "n^2", &[], [0, 6, 3]),
			("u4", "u1(n)+u2(n)", &[], [1, 3, 1]),
		]);
		assert_eq!(t[0], [(1.0, 1.0), (2.0, 3.5), (3.0, 4.75), (4.0, 5.375)]);
		assert_eq!(t[1][9], (10.0, 55.0));
		assert_eq!(t[1].len(), 99);
		assert_eq!(t[2], [(0.0, 0.0), (3.0, 9.0), (6.0, 36.0)]);
		assert_eq!(t[3], [(1.0, 2.0), (2.0, 4.5), (3.0, 6.75)]);
	}

	#[test]
	fn sequences_without_a_value_end() {
		// A missing first term, a term built on itself or on later ones, an endless range.
		assert!(terms(&[("u1", "u1(n-1)+1", &[], [1, 50, 1])])[0].is_empty());
		assert!(terms(&[("u1", "u1(n)+1", &[], [1, 50, 1])])[0].is_empty());
		assert!(terms(&[("u1", "u1(n+1)", &[], [1, 50, 1])])[0].is_empty());
		let long = terms(&[("u1", "u1(n-1)", &[2.0], [1, i64::MAX, 1])]);
		assert_eq!(long[0].len(), MAX_TERMS + 1);
		// A wide gap between two ranges.
		let far = terms(&[
			("u1", "n", &[], [1, 2, 1]),
			("u2", "n", &[], [1 << 50, (1 << 50) + 1, 1]),
		]);
		assert_eq!([far[0].len(), far[1].len()], [2, 2]);
	}

	#[test]
	fn too_few_initial_terms_are_seen() {
		let body = nspire_math::parse("u1(n-1)+u1(n-2)").expect("a body");
		for (initial, few) in [(&[1.0][..], true), (&[1.0, 1.0], false)] {
			let rules = [Rule {
				name: "u1",
				body: &body,
				initial,
				range: [1, 9, 1],
			}];
			let s = Sequences::new(&rules, &NoEnvironment, AngleMode::Radian);
			assert_eq!(s.too_few_initial(0), few, "{initial:?}");
		}
	}
}
