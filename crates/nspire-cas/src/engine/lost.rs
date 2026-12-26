//! Answers to an equation with a letter beside its unknown, tried with numbers for the letter: the engine calls
//! sin(x)=cos(a)*x false, and x=0 solves it. An answer that leaves out a solution, or has a place where the entry has
//! no value, is not given.

use super::periodic::{count_in, equal_to, truth, unsolved};
use super::*;
use crate::commands::root;

/// Numbers for the letters, the first of them for the first letter.
const NUMBERS: [[f64; 3]; 8] = [
	[2.3, 1.7, 0.6],
	[-1.3, 0.7, 2.9],
	[0.45, -2.1, -3.4],
	[-2.6, -0.8, 1.2],
	// For a condition like a>5.
	[7.3, 0.3, -4.2],
	[-8.1, 3.7, 1.1],
	[13.0, -1.6, 0.4],
	[-37.0, 14.5, 7.7],
];
/// So many of them that meet the conditions are enough.
const ENOUGH: usize = 4;
/// Solutions are looked for up to here on each side of 0.
const WIDE: f64 = 40.0;

/// An equation with its bounds, and the answer to it.
struct Entry<'a> {
	f: MathNode,
	conds: Vec<&'a MathNode>,
	letters: Vec<String>,
	x: &'a str,
	unequal: bool,
	answer: &'a MathNode,
}

/// `n` with numbers for the letters, but for one.
fn put(n: &MathNode, letters: &[String], numbers: &[f64], but: Option<usize>) -> MathNode {
	let all = letters.iter().zip(numbers).enumerate();
	all.filter(|(k, _)| Some(*k) != but)
		.fold(n.clone(), |n, (_, (name, value))| {
			substitute(&n, name, &commands::float(*value))
		})
}

impl GiacCas {
	/// The answer `r` of solve or zeros, or the entry as typed where `r` is wrong.
	pub(super) fn unless_solutions_lost(&self, n: &MathNode, r: MathNode, s: &DisplaySettings) -> MathNode {
		if self.loses_a_solution(n, &r, s) == Some(true) {
			unsolved(n)
		} else {
			r
		}
	}

	/// `None`: `r` tells nothing about solutions.
	fn loses_a_solution(&self, n: &MathNode, r: &MathNode, s: &DisplaySettings) -> Option<bool> {
		let (body, given) = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => (lhs.as_ref(), Some(rhs.as_ref())),
			n => (n, None),
		};
		let MathNode::Call { name, args } = body else {
			return None;
		};
		let [what, MathNode::Symbol(v)] = args.as_slice() else {
			return None;
		};
		let zeros = match name.to_lowercase().as_str() {
			"solve" | "csolve" => false,
			"zeros" | "czeros" => true,
			_ => return None,
		};
		let x = name_key(v);
		if free_names(what).iter().all(|k| *k == x) || *r == unsolved(n) {
			return None;
		}
		let what = self.with_definitions_but(what, calculus::DEPTH, &x);
		let mut parts = Vec::new();
		if !zeros {
			split_and(&what, &mut parts);
		}
		let (mut equations, mut conds): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| {
			matches!(
				p,
				MathNode::Binary {
					op: BinaryOp::Eq | BinaryOp::Ne,
					..
				}
			)
		});
		let as_equation = MathNode::binary(BinaryOp::Eq, what.clone(), MathNode::int(0));
		if zeros {
			equations.push(&as_equation);
		}
		let [MathNode::Binary { op, lhs, rhs }] = equations.as_slice() else {
			return None;
		};
		if let Some(given) = given {
			split_and(given, &mut conds);
		}
		let f = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
		let mut letters = free_names(&f);
		letters.extend(conds.iter().flat_map(|c| free_names(c)));
		letters.sort();
		letters.dedup();
		letters.retain(|k| *k != x);
		// A unit, an arbitrary number.
		let named = |k: &String| k.starts_with(|c: char| c.is_alphabetic()) && self.find(k).is_none();
		if letters.is_empty() || !letters.iter().all(named) {
			return None;
		}
		let entry = Entry {
			f,
			conds,
			letters,
			x: v,
			unequal: *op == BinaryOp::Ne,
			answer: r,
		};
		let mut tried = 0;
		for numbers in NUMBERS {
			let numbers: Vec<f64> = (0..entry.letters.len())
				.map(|k| numbers[k % 3] + (k / 3) as f64)
				.collect();
			let Some(lost) = self.loses_with(&entry, &numbers, None, s)? else {
				continue;
			};
			if lost {
				return Some(true);
			}
			tried += 1;
			if tried == ENOUGH {
				break;
			}
		}
		// x^2+ℯ^(x)=a*x has solutions for some a alone: the a of a given x.
		let mut numbers: Vec<f64> = (0..entry.letters.len()).map(|k| 1.7 + 0.6 * k as f64).collect();
		let env = self.env();
		let bounds: Vec<_> = (entry.conds.iter())
			.filter(|c| free_names(c) == [x.clone()])
			.map(|c| truth(c, v, &env, s.angle))
			.collect::<Option<_>>()?;
		let places = (0..400).map(|k| 12.0 * (f64::from(k) * 0.618_034 + 0.53).fract() - 6.0);
		for x in places.filter(|x| bounds.iter().all(|b| b(*x))).take(2 * ENOUGH) {
			let of_letters = substitute(&entry.f, v, &commands::float(x));
			for (k, letter) in entry.letters.iter().enumerate() {
				let of_one = put(&of_letters, &entry.letters, &numbers, Some(k));
				let Ok(curve) = nspire_math::eval::compile(&of_one, letter, &env, s.angle) else {
					return None;
				};
				let was = numbers[k];
				for a in root::all_roots(&|a| curve.eval(a), None, (-WIDE, WIDE)).unwrap_or_default() {
					numbers[k] = a;
					if self.loses_with(&entry, &numbers, Some(x), s)? == Some(true) {
						return Some(true);
					}
				}
				numbers[k] = was;
			}
		}
		Some(false)
	}

	/// Whether the answer leaves out a solution, or the solution `at`, with these numbers for the letters, or has a
	/// place without a value. Inside:
	/// `None` where the conditions leave nothing.
	fn loses_with(&self, e: &Entry, numbers: &[f64], at: Option<f64>, s: &DisplaySettings) -> Option<Option<bool>> {
		let env = self.env();
		let put = |n: &MathNode| put(n, &e.letters, numbers, None);
		let conds: Vec<_> = (e.conds.iter())
			.map(|c| truth(&put(c), e.x, &env, s.angle))
			.collect::<Option<_>>()?;
		let meets = |t: f64| conds.iter().all(|c| c(t));
		let some = at.map_or_else(|| (-400..=400).any(|k| meets(f64::from(k) * 0.1003)), meets);
		if !some {
			return Some(None);
		}
		let test = self.test_of(
			&MathNode::binary(BinaryOp::Eq, put(&e.f), MathNode::int(0)),
			e.x,
			false,
			s,
		)?;
		let solutions = match at {
			Some(t) => vec![t],
			None => root::all_roots(&|t| test.difference(t), None, (-WIDE, WIDE))?,
		};
		let answer = put(e.answer);
		// −1 is no zero of a*x*(x+1)/((x+1)*(x-3)).
		let hole = |at: &MathNode| {
			count_in(at).is_none()
				&& (self.number(at, s)).is_some_and(|t| meets(t) && test.is_hole(t, 1e-5 * (1.0 + t.abs())))
		};
		let wrong = match &answer {
			MathNode::List(l) => l.iter().any(hole),
			r => {
				let mut alts = Vec::new();
				split_or(r, &mut alts);
				alts.into_iter()
					.any(|a| equal_to(a, &MathNode::sym(e.x)).is_some_and(|at| hole(&at)))
			}
		};
		// With the a of a solution x^2/(x+a) can lose its value at 0.
		if wrong && at.is_none() {
			return Some(Some(true));
		}
		// Of an identity as x^2/(x+0)=x there is only rounding, as large far from t as near it.
		let grows = |t: f64, near: f64| {
			let beside = |d: f64| test.difference(t - d).abs().max(test.difference(t + d).abs());
			beside(100.0 * near) > 1e-12 + 5.0 * beside(near)
		};
		Some(Some(solutions.into_iter().any(|t| {
			let near = 1e-5 * (1.0 + t.abs());
			// Not at the end of a bound, nor beside a place without a value.
			[t - near, t, t + near].into_iter().all(meets)
				&& test.holds(t, near) == Some(true)
				&& grows(t, near)
				&& !self.gives(&answer, e.x, t, e.unequal, s)
		})))
	}

	/// Whether the answer `r` has the solution `t`, of ≠ the place `t` that it leaves out. What cannot be read has it.
	fn gives(&self, r: &MathNode, v: &str, t: f64, unequal: bool, s: &DisplaySettings) -> bool {
		let env = self.env();
		let is_x = |n: &MathNode| matches!(n, MathNode::Symbol(u) if name_key(u) == name_key(v));
		let near = |at: &MathNode| {
			let count = count_in(at);
			let variable = count.as_deref().unwrap_or("\u{1}");
			let Ok(at) = nspire_math::eval::compile(at, variable, &env, s.angle) else {
				return true;
			};
			let hits = |k: i32| {
				let at = at.eval(f64::from(k));
				// A real root can come through a complex number.
				at.is_nan() || (at - t).abs() < 1e-6 * (1.0 + t.abs())
			};
			if count.is_some() {
				(-100..=100).any(hits)
			} else {
				hits(0)
			}
		};
		let mut parts = Vec::new();
		match r {
			MathNode::Constant(c @ (Constant::True | Constant::False)) => return (*c == Constant::False) == unequal,
			MathNode::List(l) => return l.iter().any(near),
			r if unequal => split_and(r, &mut parts),
			r => {
				let mut alts = Vec::new();
				split_or(r, &mut alts);
				return alts.iter().any(|a| {
					let mut own = Vec::new();
					split_and(a, &mut own);
					let all_of = |p: &&MathNode| match p {
						MathNode::Binary {
							op: BinaryOp::Eq,
							lhs,
							rhs,
						} if is_x(lhs) => near(rhs),
						p if is_comparison(p) && !is_equation(p) && !periodic::counted(p) => {
							truth(p, v, &env, s.angle).is_none_or(|holds| holds(t))
						}
						_ => true,
					};
					own.iter().all(all_of)
				});
			}
		}
		parts.iter().any(|p| match p {
			MathNode::Binary {
				op: BinaryOp::Ne,
				lhs,
				rhs,
			} if is_x(lhs) => near(rhs),
			_ => true,
		})
	}
}
