//! Inequalities with a letter beside the unknown, case by case: a*x>1 is x>1/a for a>0 and x<1/a for a<0.

use super::periodic::{equal_to, truth};
use super::*;

/// The conditions of one case, joined by `and`; `None` where it never holds.
type When = Option<Vec<MathNode>>;

impl GiacCas {
	/// The solutions of an inequality of the first or second degree in `x` with letters, under `conds`; `None` for
	/// other entries.
	pub(super) fn letter_cases(
		&mut self,
		what: &MathNode,
		conds: &[MathNode],
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let (MathNode::Binary { op, lhs, rhs }, MathNode::Symbol(v)) = (what, x) else {
			return Ok(None);
		};
		if !is_relation(*op) && *op != BinaryOp::Ne || conds.iter().any(|c| free_names(c).contains(&name_key(v))) {
			return Ok(None);
		}
		if let Some(r) = self.inverse_cases(*op, lhs, rhs, conds, x, s)? {
			return Ok(Some(r));
		}
		let side = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
		let list = MathNode::call("polyCoeffs", vec![side, x.clone()]);
		let mut coefficients = match self.engine_answer(&list, s) {
			Err(e) if e.code() == 180 => return Err(e),
			Ok(MathNode::List(l)) if !l.iter().any(|c| free_names(c).contains(&name_key(v))) => l,
			_ => return Ok(None),
		};
		let mut op = *op;
		if coefficients.len() == 3 {
			let negative = match self.number(&coefficients[0], s) {
				Some(first) => first < 0.0,
				None if conds
					.iter()
					.any(|c| self.sign_given(c, &coefficients[0]) == Some(false)) =>
				{
					true
				}
				None if conds.iter().any(|c| self.sign_given(c, &coefficients[0]) == Some(true)) => false,
				None => return self.both_signs(what, &coefficients[0], conds, x, s),
			};
			if negative {
				op = turned(op);
				for c in &mut coefficients {
					*c = self.engine_answer(&MathNode::negate(c.clone()), s)?;
				}
			}
		}
		let of = |op: BinaryOp, a: &MathNode, b: &MathNode| MathNode::binary(op, a.clone(), b.clone());
		let and = |a: MathNode, b: MathNode| MathNode::binary(BinaryOp::And, a, b);
		let closed = matches!(op, BinaryOp::Ge | BinaryOp::Le);
		let greater = matches!(op, BinaryOp::Gt | BinaryOp::Ge);
		let (above, below) = if closed {
			(BinaryOp::Ge, BinaryOp::Le)
		} else {
			(BinaryOp::Gt, BinaryOp::Lt)
		};
		let mut cases: Vec<(MathNode, When)> = Vec::new();
		match coefficients.as_slice() {
			[p, q] => {
				let root = MathNode::negate(MathNode::binary(BinaryOp::Div, q.clone(), p.clone()));
				let root = self.engine_answer(&root, s)?;
				let signs: &[_] = match op {
					BinaryOp::Ne => &[(op, op)],
					_ if greater => &[(above, BinaryOp::Gt), (below, BinaryOp::Lt)],
					_ => &[(above, BinaryOp::Lt), (below, BinaryOp::Gt)],
				};
				for (relation, sign) in signs {
					let when = self.when(*sign, p, conds, s)?;
					cases.push((of(*relation, x, &root), when));
				}
				// Where p is 0, q alone decides.
				let names = free_names(p);
				let none = MathNode::binary(BinaryOp::Eq, p.clone(), MathNode::int(0));
				if let [name] = names.as_slice() {
					let letter = MathNode::Symbol(name.clone());
					let none = MathNode::call("solve", vec![none, letter.clone()]);
					let mut alts = Vec::new();
					split_or(&self.engine_answer(&none, s)?, &mut alts);
					alts.retain(|a| *a != MathNode::Constant(Constant::False));
					for a in alts {
						let Some(at) = equal_to(a.clone(), &letter) else {
							return Ok(None);
						};
						let left: Vec<MathNode> = conds.iter().map(|c| substitute(c, name, &at)).collect();
						let when = self.when(op, &substitute(q, name, &at), &left, s)?;
						cases.push((a, when));
					}
				} else if !names.is_empty() {
					let when = self.when(op, q, conds, s)?;
					cases.push((none, when));
				}
			}
			[p, q, c] => {
				let square = MathNode::binary(BinaryOp::Pow, q.clone(), MathNode::int(2));
				let four = MathNode::binary(BinaryOp::Mul, MathNode::int(4), of(BinaryOp::Mul, p, c));
				let d = MathNode::call("factor", vec![MathNode::binary(BinaryOp::Sub, square, four)]);
				let d = self.engine_answer(&d, s)?;
				let root = MathNode::call(nspire_math::SQRT, vec![d.clone()]);
				let twice = MathNode::binary(BinaryOp::Mul, MathNode::int(2), p.clone());
				let mut end = |op: BinaryOp| {
					let top = MathNode::binary(op, MathNode::negate(q.clone()), root.clone());
					self.engine_answer(&MathNode::binary(BinaryOp::Div, top, twice.clone()), s)
				};
				let (r1, r2) = (end(BinaryOp::Sub)?, end(BinaryOp::Add)?);
				let none = self.when(BinaryOp::Lt, &d, conds, s)?;
				if op == BinaryOp::Ne {
					cases.push((and(of(op, x, &r1), of(op, x, &r2)), Some(conds.to_vec())));
				} else if greater {
					let real = self.when(BinaryOp::Ge, &d, conds, s)?;
					cases.push((of(above, x, &r2), real.clone()));
					cases.push((of(below, x, &r1), real));
				} else {
					let real = self.when(if closed { BinaryOp::Ge } else { BinaryOp::Gt }, &d, conds, s)?;
					cases.push((MathNode::binary(below, of(below, &r1, x), r2), real));
				}
				// Without a root the parabola stays above 0.
				if op == BinaryOp::Ne || greater {
					cases.push((MathNode::Constant(Constant::True), none));
				}
			}
			_ => return Ok(None),
		}
		Ok(Some(joined(cases)))
	}

	/// Whether the condition `c` says that `p` is positive or negative.
	fn sign_given(&self, c: &MathNode, p: &MathNode) -> Option<bool> {
		match c {
			MathNode::Binary { op, lhs, rhs } if **lhs == *p && **rhs == MathNode::int(0) => match op {
				BinaryOp::Gt => Some(true),
				BinaryOp::Lt => Some(false),
				_ => None,
			},
			_ => None,
		}
	}

	/// a*x^2<1 for a>0, for a<0 and for a=0.
	fn both_signs(
		&mut self,
		what: &MathNode,
		p: &MathNode,
		conds: &[MathNode],
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let MathNode::Symbol(name) = p else { return Ok(None) };
		let zero = MathNode::int(0);
		let mut found = Vec::new();
		for sign in [BinaryOp::Gt, BinaryOp::Lt] {
			let mut given = conds.to_vec();
			given.push(MathNode::binary(sign, p.clone(), zero.clone()));
			match self.letter_cases(what, &given, x, s)? {
				Some(MathNode::Constant(Constant::False)) => {}
				Some(r) => split_or(&r, &mut found),
				None => return Ok(None),
			}
		}
		let without = MathNode::call("solve", vec![substitute(what, name, &zero), x.clone()]);
		let none = MathNode::binary(BinaryOp::Eq, p.clone(), zero.clone());
		let when = self.when(BinaryOp::Eq, p, conds, s)?;
		if when.is_some() {
			match self.symbolic(&without, s)? {
				MathNode::Constant(Constant::False) => {}
				MathNode::Constant(Constant::True) => found.push(none),
				r => found.push(MathNode::binary(BinaryOp::And, r, none)),
			}
		}
		// a<0 or a=0
		let below = MathNode::binary(BinaryOp::Lt, p.clone(), zero.clone());
		let at = MathNode::binary(BinaryOp::Eq, p.clone(), zero.clone());
		if found.contains(&below) && found.contains(&at) {
			found.retain(|f| *f != below && *f != at);
			found.push(MathNode::binary(BinaryOp::Le, p.clone(), zero));
		}
		let all = found.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
		Ok(Some(all.unwrap_or(MathNode::Constant(Constant::False))))
	}

	/// abs(x)<a, √(x)<a, ℯ^x>a and ln(x)<a, where `a` is without `x`.
	fn inverse_cases(
		&mut self,
		op: BinaryOp,
		lhs: &MathNode,
		rhs: &MathNode,
		conds: &[MathNode],
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let has = |n: &MathNode| free_names(n).contains(&name_key(v));
		let (op, f, a) = match (has(lhs), has(rhs)) {
			(true, false) => (op, lhs, rhs),
			(false, true) => (turned(op), rhs, lhs),
			_ => return Ok(None),
		};
		let name = match f {
			MathNode::Call { name, args } if args.as_slice() == std::slice::from_ref(x) => name.to_lowercase(),
			MathNode::Binary {
				op: BinaryOp::Pow,
				lhs,
				rhs,
			} if **lhs == MathNode::Constant(Constant::E) && **rhs == *x => "exp".to_owned(),
			_ => return Ok(None),
		};
		let of = |op: BinaryOp, a: &MathNode, b: &MathNode| MathNode::binary(op, a.clone(), b.clone());
		let closed = matches!(op, BinaryOp::Ge | BinaryOp::Le);
		let greater = matches!(op, BinaryOp::Gt | BinaryOp::Ge);
		let (below, some) = if closed {
			(BinaryOp::Le, BinaryOp::Ge)
		} else {
			(BinaryOp::Lt, BinaryOp::Gt)
		};
		let zero = MathNode::int(0);
		let all = MathNode::Constant(Constant::True);
		let square = MathNode::binary(BinaryOp::Pow, a.clone(), MathNode::int(2));
		let logarithm = MathNode::call("ln", vec![a.clone()]);
		let power = MathNode::binary(BinaryOp::Pow, MathNode::Constant(Constant::E), a.clone());
		// Each solution with the sign that it asks of `a`.
		let cases: Vec<(MathNode, Option<BinaryOp>)> = match (name.as_str(), greater) {
			_ if !is_relation(op) => return Ok(None),
			("abs", false) => vec![(
				MathNode::binary(below, of(below, &MathNode::negate(a.clone()), x), a.clone()),
				Some(some),
			)],
			("abs", true) => vec![
				(of(op, x, a), Some(BinaryOp::Ge)),
				(of(below, x, &MathNode::negate(a.clone())), Some(BinaryOp::Ge)),
				(all, Some(BinaryOp::Lt)),
			],
			(nspire_math::SQRT, false) => {
				vec![(MathNode::binary(below, of(BinaryOp::Le, &zero, x), square), Some(some))]
			}
			(nspire_math::SQRT, true) => vec![
				(of(op, x, &square), Some(BinaryOp::Ge)),
				(of(BinaryOp::Ge, x, &zero), Some(BinaryOp::Lt)),
			],
			("exp", false) => vec![(of(op, x, &logarithm), Some(BinaryOp::Gt))],
			("exp", true) => vec![(of(op, x, &logarithm), Some(BinaryOp::Gt)), (all, Some(BinaryOp::Le))],
			("ln", false) => vec![(MathNode::binary(below, of(BinaryOp::Lt, &zero, x), power), None)],
			("ln", true) => vec![(of(op, x, &power), None)],
			_ => return Ok(None),
		};
		let mut found = Vec::new();
		for (solution, sign) in cases {
			let when = match sign {
				Some(sign) => self.when(sign, a, conds, s)?,
				None => Some(conds.to_vec()),
			};
			found.push((solution, when));
		}
		Ok(Some(joined(found)))
	}

	/// When `side` stands in the relation `op` to 0 and `conds` hold too. A relation of one letter is solved for it,
	/// one of more letters stays.
	fn when(
		&mut self,
		op: BinaryOp,
		side: &MathNode,
		conds: &[MathNode],
		s: &DisplaySettings,
	) -> Result<When, CasError> {
		let relation = MathNode::binary(op, side.clone(), MathNode::int(0));
		let known = |me: &Self, n: &MathNode| {
			let env = me.env();
			free_names(n)
				.is_empty()
				.then(|| truth(n, "\u{1}", &env, s.angle).map(|t| t(0.0)))
				.flatten()
		};
		if conds.iter().any(|c| known(self, c) == Some(false)) || known(self, &relation) == Some(false) {
			return Ok(None);
		}
		let mut left: Vec<MathNode> = conds.iter().filter(|c| known(self, c) != Some(true)).cloned().collect();
		if known(self, &relation) == Some(true) || op == BinaryOp::Ge && never_negative(side) {
			return Ok(Some(left));
		}
		if op == BinaryOp::Lt && never_negative(side) {
			return Ok(None);
		}
		let letters = free_names(side);
		let mut holds = relation.clone();
		if let [letter] = letters.as_slice() {
			let (own, others): (Vec<_>, Vec<_>) = left.iter().cloned().partition(|c| free_names(c) == letters);
			let all = own
				.into_iter()
				.fold(relation, |a, b| MathNode::binary(BinaryOp::And, a, b));
			let solved = MathNode::call("solve", vec![all, MathNode::Symbol(letter.clone())]);
			match self.engine_answer(&solved, s) {
				Err(e) if e.code() == 180 => return Err(e),
				Ok(MathNode::Constant(Constant::False)) => return Ok(None),
				Ok(MathNode::Constant(Constant::True)) => return Ok(Some(others)),
				Ok(r) if !matches!(r, MathNode::Binary { op: BinaryOp::Or, .. }) => (holds, left) = (r, others),
				_ => {}
			}
		}
		left.insert(0, holds);
		Ok(Some(left))
	}
}

/// The cases that can hold, as `x>1/a and a>0 or …`.
fn joined(cases: Vec<(MathNode, When)>) -> MathNode {
	let and = |a, b| MathNode::binary(BinaryOp::And, a, b);
	let cases = cases.into_iter().filter_map(|(solution, when)| {
		let mut parts = when?;
		if solution != MathNode::Constant(Constant::True) || parts.is_empty() {
			parts.insert(0, solution);
		}
		parts.into_iter().reduce(and)
	});
	cases
		.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
		.unwrap_or(MathNode::Constant(Constant::False))
}

/// Whether the form of `n` alone shows that it is more than 0: a^2+b^2+1.
pub(super) fn always_positive(n: &MathNode) -> bool {
	match n {
		MathNode::Number(_) => *n != MathNode::int(0),
		MathNode::Binary {
			op: BinaryOp::Add,
			lhs,
			rhs,
		} => {
			let one = |a: &MathNode, b: &MathNode| always_positive(a) && never_negative(b);
			one(lhs, rhs) || one(rhs, lhs)
		}
		_ => false,
	}
}

/// Whether the form of `n` alone shows that it is 0 or more: (a-b)^2.
fn never_negative(n: &MathNode) -> bool {
	match n {
		MathNode::Number(_) => true,
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Mul,
			lhs,
			rhs,
		} => never_negative(lhs) && never_negative(rhs),
		MathNode::Binary {
			op: BinaryOp::Pow, rhs, ..
		} => **rhs == MathNode::int(2),
		_ => false,
	}
}

/// The relation of the negated sides.
fn turned(op: BinaryOp) -> BinaryOp {
	match op {
		BinaryOp::Lt => BinaryOp::Gt,
		BinaryOp::Le => BinaryOp::Ge,
		BinaryOp::Gt => BinaryOp::Lt,
		BinaryOp::Ge => BinaryOp::Le,
		other => other,
	}
}
