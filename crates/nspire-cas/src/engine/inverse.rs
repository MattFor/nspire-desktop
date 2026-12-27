//! solve() and zeros() for an equation with a parameter: what stands around the unknown is undone from the outside,
//! and each step keeps its condition, as TI does (`x=1-a and a≥0 or x=a+1 and a≥0` for |x−1|=a). The engine alone
//! finds no solution there, or gives one without its condition.

use super::units::letters;
use super::*;

/// A value of the unknown, and the expressions that must be positive (`true`) or not negative (`false`) for it.
type Branch = (MathNode, Vec<(MathNode, bool)>);

impl GiacCas {
	/// `None` for an equation without a parameter, with the unknown more than once, or without a condition, and for a
	/// polynomial, which has its own conditions.
	pub(super) fn solve_by_inverses(
		&mut self,
		cmd: &str,
		eq: &MathNode,
		x: &str,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let mut eq = eq.clone();
		for name in free_names(&eq) {
			if let Some(Definition::Value(v)) = self.find(&name) {
				eq = substitute(&eq, &name, v);
			}
		}
		let zero = MathNode::int(0);
		let (f, g) = match &eq {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} if mentions(lhs, x) => (lhs.as_ref(), rhs.as_ref()),
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => (rhs.as_ref(), lhs.as_ref()),
			f if cmd == "zeros" => (f, &zero),
			_ => return Ok(None),
		};
		let mut branches = Vec::new();
		if !has_parameter(&eq, x)
			|| mentions(g, x)
			|| is_polynomial(f, x)
			|| undo(f, g.clone(), x, s, Vec::new(), &mut branches).is_none()
			|| branches.iter().all(|(_, conditions)| conditions.is_empty())
		{
			return Ok(None);
		}
		let mut found = Vec::new();
		'branch: for (value, conditions) in branches {
			let mut kept: Vec<MathNode> = Vec::new();
			for (g, strict) in conditions {
				let g = self.symbolic(&g, s)?;
				if let Some(v) = value_of(&g, s) {
					if v < 0.0 || (strict && v == 0.0) {
						continue 'branch;
					}
					continue;
				}
				let square = matches!(&g, MathNode::Binary { op: BinaryOp::Pow, rhs, .. }
					if ratio(rhs).is_some_and(|(p, _)| p % 2 == 0));
				let condition = sign_condition(g, strict);
				if (strict || !square) && !kept.contains(&condition) {
					kept.push(condition);
				}
			}
			let value = self.symbolic(&value, s)?;
			let and = |a: MathNode, b: MathNode| MathNode::binary(BinaryOp::And, a, b);
			found.push(if cmd == "zeros" {
				match kept.into_iter().reduce(and) {
					Some(c) => MathNode::call("piecewise", vec![value, c]),
					None => value,
				}
			} else {
				let root = MathNode::binary(BinaryOp::Eq, MathNode::Symbol(x.to_owned()), value);
				kept.into_iter().fold(root, and)
			});
		}
		Ok(Some(if cmd == "zeros" {
			MathNode::List(found)
		} else {
			found
				.into_iter()
				.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.unwrap_or(MathNode::Constant(Constant::False))
		}))
	}

	/// `solution` of `eq`, or each factor of the equation without the unknown is 0: `x=0 or a=0` for a*x=0. One that
	/// stands on both sides is divided out: m*g*h=1/2*m*v^2 is h=v^2/(2*g).
	pub(super) fn with_free_factors(
		&mut self,
		solution: MathNode,
		eq: &MathNode,
		x: &str,
		conds: &[&MathNode],
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} = eq
		else {
			return Ok(solution);
		};
		if !has_parameter(eq, x) {
			return Ok(solution);
		}
		let difference = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
		let factored = match self.symbolic(&MathNode::call("factor", vec![difference]), s) {
			Ok(f) => f,
			Err(e) if e.code() == 180 => return Err(e),
			Err(_) => return Ok(solution),
		};
		let mut all = Vec::new();
		split_or(&solution, &mut all);
		all.retain(|r| *r != MathNode::Constant(Constant::False));
		let mut factors = Vec::new();
		quotient_factors(&factored, false, &mut factors);
		factors.retain(|(below, f)| {
			let polynomial = || free_names(f).iter().all(|k| is_polynomial(f, k));
			!below && !letters(f).is_empty() && !mentions(f, x) && polynomial()
		});
		let mut factors: Vec<MathNode> = factors.into_iter().map(|(_, f)| base_of(f)).collect();
		let zero = MathNode::int(0);
		// The factor of a*(x-1)=2*a*(x+3) comes from all on one side.
		let apart = mentions(lhs, x) != mentions(rhs, x);
		if !factors.is_empty() && apart && **lhs != zero && **rhs != zero {
			let mut sides = Vec::new();
			for side in [lhs, rhs] {
				let mut own = Vec::new();
				match self.symbolic(&MathNode::call("factor", vec![side.as_ref().clone()]), s) {
					Ok(f) => quotient_factors(&f, false, &mut own),
					Err(e) if e.code() == 180 => return Err(e),
					Err(_) => {}
				}
				sides.push(own.into_iter().map(|(_, f)| base_of(f)).collect::<Vec<_>>());
			}
			factors.retain(|f| !sides.iter().all(|own| own.contains(f)));
		}
		for f in factors {
			let none = MathNode::binary(BinaryOp::Eq, f.clone(), zero.clone());
			// a-1=0 is a=1, a^2+1=0 is no part.
			let none = match free_names(&f).as_slice() {
				[letter] => {
					let call = MathNode::call("solve", vec![none.clone(), MathNode::Symbol(letter.clone())]);
					match self.symbolic(&call, s) {
						Ok(MathNode::Constant(Constant::False)) => continue,
						Ok(r) if !calculus::holds(&r, &contains_float) => r,
						Err(e) if e.code() == 180 => return Err(e),
						_ => none,
					}
				}
				_ if super::letters::always_positive(&f) => continue,
				_ => none,
			};
			let env = self.env();
			let excluded = |p: &MathNode| {
				let Some((k, v)) = letter_value(p) else { return false };
				(conds.iter().map(|c| substitute(c, &k, &v))).any(|c| {
					periodic::truth(&c, "\u{1}", &env, s.angle).is_some_and(|t| free_names(&c).is_empty() && !t(0.0))
				})
			};
			let mut parts = Vec::new();
			split_or(&none, &mut parts);
			for p in parts {
				if !all.contains(&p) && !excluded(&p) {
					all.push(p);
				}
			}
		}
		Ok(all
			.into_iter()
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or(MathNode::Constant(Constant::False)))
	}
}

/// The letter and the value of a=0.
pub(super) fn letter_value(n: &MathNode) -> Option<(String, MathNode)> {
	match n {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => match lhs.as_ref() {
			MathNode::Symbol(k) => Some((name_key(k), rhs.as_ref().clone())),
			_ => None,
		},
		_ => None,
	}
}

/// The a of a^2.
fn base_of(f: MathNode) -> MathNode {
	match f {
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} if matches!(*rhs, MathNode::Number(_)) => *lhs,
		f => f,
	}
}

fn mentions(n: &MathNode, x: &str) -> bool {
	free_names(n).contains(&name_key(x))
}

fn has_parameter(eq: &MathNode, x: &str) -> bool {
	letters(eq).iter().any(|k| *k != name_key(x))
}

/// `g≥0` (`g>0` when strict) without a number in front: `t≥0` for 3t/2, `a≤0` for −a.
fn sign_condition(g: MathNode, strict: bool) -> MathNode {
	let (mut g, mut positive) = (g, true);
	loop {
		g = match g {
			MathNode::Prefix { op: PrefixOp::Neg, arg } => {
				positive = !positive;
				*arg
			}
			MathNode::Binary {
				op: BinaryOp::Mul,
				lhs,
				rhs,
			} if matches!(*lhs, MathNode::Number(_)) => *rhs,
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} if matches!(*rhs, MathNode::Number(_)) => *lhs,
			_ => break,
		};
	}
	let op = match (positive, strict) {
		(true, false) => BinaryOp::Ge,
		(true, true) => BinaryOp::Gt,
		(false, false) => BinaryOp::Le,
		(false, true) => BinaryOp::Lt,
	};
	MathNode::binary(op, g, MathNode::int(0))
}

/// The exponent `p/q` of a power, in lowest terms: x^(2/4) is √(x), not a square.
fn ratio(n: &MathNode) -> Option<(u64, u64)> {
	let whole = |n: &MathNode| match n {
		MathNode::Number(nspire_math::Number::Integer(k)) => k.to_string().parse().ok().filter(|k| *k > 0),
		_ => None,
	};
	match n {
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => {
			let r = num_rational::Ratio::new(whole(lhs)?, whole(rhs)?);
			Some((*r.numer(), *r.denom()))
		}
		n => Some((whole(n)?, 1)),
	}
}

/// Solves `f=g` for `x`, which stands in `f` once and not in `g`. `None` for a function that is not undone here.
fn undo(
	f: &MathNode,
	g: MathNode,
	x: &str,
	s: &DisplaySettings,
	mut conditions: Vec<(MathNode, bool)>,
	out: &mut Vec<Branch>,
) -> Option<()> {
	let both = |u: &MathNode, g: MathNode, conditions: Vec<(MathNode, bool)>, out: &mut Vec<Branch>| {
		undo(u, MathNode::negate(g.clone()), x, s, conditions.clone(), out)?;
		undo(u, g, x, s, conditions, out)
	};
	match f {
		MathNode::Symbol(name) if name_key(name) == name_key(x) => {
			out.push((g, conditions));
			Some(())
		}
		MathNode::Prefix { op: PrefixOp::Neg, arg } => undo(arg, MathNode::negate(g), x, s, conditions, out),
		MathNode::Binary { op, lhs, rhs } => {
			let (l, r) = (lhs.as_ref(), rhs.as_ref());
			match (op, mentions(l, x), mentions(r, x)) {
				(BinaryOp::Add, true, false) => {
					undo(l, MathNode::binary(BinaryOp::Sub, g, r.clone()), x, s, conditions, out)
				}
				(BinaryOp::Add, false, true) => {
					undo(r, MathNode::binary(BinaryOp::Sub, g, l.clone()), x, s, conditions, out)
				}
				(BinaryOp::Sub, true, false) => {
					undo(l, MathNode::binary(BinaryOp::Add, g, r.clone()), x, s, conditions, out)
				}
				(BinaryOp::Sub, false, true) => {
					undo(r, MathNode::binary(BinaryOp::Sub, l.clone(), g), x, s, conditions, out)
				}
				(BinaryOp::Mul, true, false) => {
					undo(l, MathNode::binary(BinaryOp::Div, g, r.clone()), x, s, conditions, out)
				}
				(BinaryOp::Mul, false, true) => {
					undo(r, MathNode::binary(BinaryOp::Div, g, l.clone()), x, s, conditions, out)
				}
				(BinaryOp::Div, true, false) => {
					undo(l, MathNode::binary(BinaryOp::Mul, g, r.clone()), x, s, conditions, out)
				}
				(BinaryOp::Pow, true, false) => {
					let (p, q) = ratio(r)?;
					if p % 2 == 0 || q % 2 == 0 {
						conditions.push((g.clone(), false));
					}
					let back = MathNode::binary(BinaryOp::Div, MathNode::int(q), MathNode::int(p));
					let root = MathNode::binary(BinaryOp::Pow, g, back);
					if p % 2 == 0 {
						both(l, root, conditions, out)
					} else {
						undo(l, root, x, s, conditions, out)
					}
				}
				(BinaryOp::Pow, false, true) => {
					// 1^x and (−2)^x have no inverse.
					if value_of(l, s).is_some_and(|b| b <= 0.0 || b == 1.0) {
						return None;
					}
					conditions.push((g.clone(), true));
					let ln = |u: MathNode| MathNode::call("ln", vec![u]);
					let exponent = match l {
						MathNode::Constant(Constant::E) => ln(g),
						base => MathNode::binary(BinaryOp::Div, ln(g), ln(base.clone())),
					};
					undo(r, exponent, x, s, conditions, out)
				}
				_ => None,
			}
		}
		MathNode::Call { name, args } => match (name.to_lowercase().as_str(), args.as_slice()) {
			("abs", [u]) => {
				conditions.push((g.clone(), false));
				both(u, g, conditions, out)
			}
			("√", [u]) => {
				conditions.push((g.clone(), false));
				undo(
					u,
					MathNode::binary(BinaryOp::Pow, g, MathNode::int(2)),
					x,
					s,
					conditions,
					out,
				)
			}
			("ln", [u]) => {
				let power = MathNode::binary(BinaryOp::Pow, MathNode::Constant(Constant::E), g);
				undo(u, power, x, s, conditions, out)
			}
			_ => None,
		},
		_ => None,
	}
}
