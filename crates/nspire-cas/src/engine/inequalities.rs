//! Inequalities. The roots of a polynomial or a fraction divide the line, and the entry is tried in each part: that
//! finds an answer the engine does not have, and a wrong one. For other functions the answer must hold at many points.

use super::calculus::{DEPTH, holds};
use super::periodic::{compared, count_in, equal_to, lone_bounds, truth, unsolved};
use super::ranged::Ranged;
use super::*;
use num_traits::Signed;

/// Giac 2.1 does not finish a few inequalities of fractions, (1-5*x)/(x^3+x+1)≤2. The parts of the line have the answer
/// then.
const FRACTIONS: Duration = Duration::from_secs(5);

/// A relation in an entry: its left side minus its right side, and where that is zero or has no value.
pub(super) struct Relation {
	op: BinaryOp,
	side: MathNode,
	fraction: bool,
	zeros: Vec<f64>,
	poles: Vec<f64>,
}

/// An entry with its relations by number.
pub(super) enum Shape {
	Relation(usize),
	Both(Box<Shape>, Box<Shape>),
	Either(Box<Shape>, Box<Shape>),
}

impl GiacCas {
	/// `n` under the conditions `given`, with the answer of each operation in it that can end in a plain expression:
	/// x^2+x+1 for Σ(x^k,k,0,2), 2*x for limit(((x+h)^2-x^2)/h,h,0). `None` where there is none.
	fn worked_out(
		&mut self,
		n: &MathNode,
		given: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		if is_operation(n) {
			let names = free_names(n);
			let about = given.iter().filter(|c| free_names(c).iter().all(|k| names.contains(k)));
			let about = about.cloned().reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
			let asked = about.map_or(n.clone(), |c| MathNode::binary(BinaryOp::With, n.clone(), c));
			let open = |c: &MathNode| is_operation(c) || *c == MathNode::Constant(Constant::Undef);
			return match self.expression(&asked, s) {
				Ok(answer) => Ok(Some(answer).filter(|a| !holds(a, &open))),
				Err(e) if e.code() == 180 => Err(e),
				Err(_) => Ok(None),
			};
		}
		let mut changed = false;
		let n = map_children(n, |c| {
			let new = self.worked_out(c, given, s)?;
			changed |= new.is_some();
			Ok(new.unwrap_or_else(|| c.clone()))
		})?;
		Ok(changed.then_some(n))
	}

	/// The answer to `solve(inequality,x)`, with bounds or other relations beside it or not; `None` for other entries.
	pub(super) fn inequality(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let (body, conds) = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => (lhs.as_ref(), Some(rhs.as_ref())),
			_ => (n, None),
		};
		let MathNode::Call { name, args } = body else {
			return Ok(None);
		};
		let [what, x @ MathNode::Symbol(v)] = args.as_slice() else {
			return Ok(None);
		};
		// not(√(x)=2) is √(x)≠2.
		let unequal = if let MathNode::Prefix { op: PrefixOp::Not, arg } = what
			&& let MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} = arg.as_ref()
		{
			Some(MathNode::binary(
				BinaryOp::Ne,
				lhs.as_ref().clone(),
				rhs.as_ref().clone(),
			))
		} else {
			None
		};
		let what = unequal.as_ref().unwrap_or(what);
		if !name.eq_ignore_ascii_case("solve")
			|| self.find(v).is_some()
			|| !holds(
				what,
				&|c| matches!(c, MathNode::Binary { op, .. } if is_relation(*op) || *op == BinaryOp::Ne),
			) {
			return Ok(None);
		}
		let whole = conds.map_or(what.clone(), |c| {
			MathNode::binary(BinaryOp::And, what.clone(), c.clone())
		});
		let whole = self.with_definitions(&whole, DEPTH);
		if holds(&whole, &is_operation) {
			let mut given = self.conditions_on(&whole, v, &free_names(&whole));
			given.retain(|c| !holds(c, &is_operation));
			let side = self.worked_out(&self.with_definitions(what, DEPTH), &given, s)?;
			let bounds = match conds {
				Some(c) => self.worked_out(&self.with_definitions(c, DEPTH), &given, s)?,
				None => None,
			};
			if side.is_some() || bounds.is_some() {
				let solve = MathNode::call(name, vec![side.unwrap_or_else(|| what.clone()), x.clone()]);
				let n = match bounds.as_ref().or(conds) {
					Some(c) => MathNode::binary(BinaryOp::With, solve, c.clone()),
					None => solve,
				};
				return self.expression(&n, s).map(Some);
			}
		}
		// x<1.ᴇ400 has no end among the numbers of a machine, nor has x<10^(−400).
		let past = |c: &MathNode| match c {
			MathNode::Number(_) => value_of(c, s).is_none(),
			MathNode::Binary {
				op: BinaryOp::Pow, lhs, ..
			} if free_names(c).is_empty() => {
				value_of(c, s).is_none_or(|v| v == 0.0) && value_of(lhs, s).is_some_and(|b| b > 0.0)
			}
			_ => false,
		};
		if holds(&whole, &past) {
			return Ok(Some(unsolved(n)));
		}
		let mut relations = Vec::new();
		let shape = shape(&whole, v, &mut relations);
		// An equation of a function with a condition inside is an equation.
		if shape.is_some() && relations.iter().all(|r| r.op == BinaryOp::Eq) {
			return Ok(None);
		}
		let letters: Vec<String> = free_names(&whole).into_iter().filter(|f| *f != name_key(v)).collect();
		if !letters.is_empty() {
			let answer = self.inequality_in_letters(n, (what, conds), &whole, x, &letters, s)?;
			let answer = self.without_holes(answer, n, &whole, x, &letters, s)?;
			// solve(2*x=a and 1≤x≤4,x) is solve(2*x=a,x)|1≤x≤4.
			let mut parts = Vec::new();
			split_and(what, &mut parts);
			let (equations, beside): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| is_equation(p));
			if let [one] = equations.as_slice()
				&& free_names(one).contains(&name_key(v))
				&& holds(&answer, &|c| c == *one)
				&& (beside.iter())
					.all(|c| matches!(c, MathNode::Binary { op, .. } if is_relation(*op) && *op != BinaryOp::Eq))
				&& let Some(bounds) =
					(beside.into_iter().chain(conds).cloned()).reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
				&& *what != **one
			{
				let alone = MathNode::call(name, vec![(*one).clone(), x.clone()]);
				// x+a>3 is no bound that `|` takes.
				match self.symbolic(&MathNode::binary(BinaryOp::With, alone, bounds), s) {
					Err(e) if e.code() != 180 => {}
					r => return r.map(Some),
				}
			}
			return Ok(Some(answer));
		}
		let Some(shape) = shape else { return Ok(None) };
		// x≠−2 and x≠2, not the parts of the line.
		let unequal = relations.iter().any(|r| r.op == BinaryOp::Ne);
		let fractions = relations.iter().all(|r| r.fraction);
		let roots = if fractions {
			self.critical_points(&mut relations, x, None, s)?
		} else {
			None
		};
		// Between 10^16+√(2) and 10^16+√(5) a machine has no number to try.
		let hidden = |w: &[(MathNode, f64)]| w[1].1 - w[0].1 <= 16.0 * f64::EPSILON * w[1].1.abs();
		if roots.as_ref().is_some_and(|r| r.windows(2).any(hidden)) {
			return Ok(Some(unsolved(n)));
		}
		// (x-1)^2<2 is 1-√(2)<x<√(2)+1; x^2-2*x<1 has the ends −(√(2)-1) and √(2)+1, as its equation has.
		if let Some(roots) = &roots
			&& !isolated(what, v)
			&& (s.calculation != CalculationMode::Exact || !roots.iter().any(|r| contains_float(&r.0)))
			&& let Some(parts) = self.parts(&shape, &relations, roots, v, s)
		{
			return Ok(Some(written(&parts, roots, x, unequal)));
		}
		let env = self.env();
		let known = truth(&whole, v, &env, s.angle).is_some();
		let sides = relations.iter().map(|r| (r.op, r.side.clone())).collect::<Vec<_>>();
		let holds_there = |me: &Self, r: &MathNode, marks: &[MathNode]| {
			!is_rough(&whole, r, v)
				&& me.same_truth(&whole, r, v, (-60.0, 60.0), marks, s)
				// (x-1000)*ℯ^(−x)>0, of which the engine finds none.
				&& me.same_truth(&whole, r, v, (-4000.0, 4000.0), marks, s)
				&& me.right_at_its_ends(r, &shape, &sides, v, s)
		};
		let mut by_roots = |me: &mut Self| -> Result<Option<MathNode>, CasError> {
			let Some(roots) = me.critical_points(&mut relations, x, None, s)? else {
				return Ok(None);
			};
			let parts = me.parts(&shape, &relations, &roots, v, s);
			let found = parts.map(|parts| written(&parts, &roots, x, unequal));
			let marks = roots
				.iter()
				.map(|r| MathNode::binary(BinaryOp::Eq, x.clone(), r.0.clone()));
			let marks: Vec<_> = marks.collect();
			Ok(found.filter(|r| holds_there(me, r, &marks)))
		};
		// The ends of 2^(x^2-1)>8 are −2 and 2 in its equation, and quotients of logarithms to the engine.
		let in_exponent = |c: &MathNode| matches!(c, MathNode::Binary { op: BinaryOp::Pow, rhs, .. } if free_names(rhs).contains(&name_key(v)));
		let powers = holds(&whole, &in_exponent);
		if powers
			&& known
			&& let Some(r) = by_roots(self)?
		{
			return Ok(Some(r));
		}
		let limit = self.timeout;
		if fractions {
			self.timeout = limit.min(FRACTIONS);
		}
		let answer = self
			.engine_answer_unchecked(n, s)
			.and_then(|r| self.decimal_ends(&r, s));
		self.timeout = limit;
		if matches!(&answer, Err(e) if e.code() == 180 && !(fractions && matches!(e, CasError::Timeout))) {
			return answer.map(Some);
		}
		if !fractions {
			let mut cut = None;
			match &answer {
				Ok(r) if known && holds_there(self, r, &[]) => {
					let all = self.without_holes(r.clone(), n, &whole, x, &[], s)?;
					if all == *r {
						return Ok(Some(all));
					}
					cut = Some(all);
				}
				_ if !known => return answer.map(Some),
				_ => {}
			}
			let found = if powers { None } else { by_roots(self)? }.or(cut);
			let found = found.or_else(|| self.searched_between(n, s));
			return Ok(Some(found.unwrap_or_else(|| unsolved(n))));
		}
		let Some(roots) = roots else { return answer.map(Some) };
		if !unequal
			&& let Ok(r) = &answer
			&& self.holds_where(r, &shape, &relations, &roots, v, s)
		{
			return answer.map(Some);
		}
		if s.calculation == CalculationMode::Exact && roots.iter().any(|r| contains_float(&r.0)) {
			return Ok(Some(unsolved(n)));
		}
		let Some(parts) = self.parts(&shape, &relations, &roots, v, s) else {
			return answer.map(Some);
		};
		Ok(Some(written(&parts, &roots, x, unequal)))
	}

	/// The answer to an inequality in `x` with `letters`: `what` under `conds`, or the entry as typed.
	fn inequality_in_letters(
		&mut self,
		n: &MathNode,
		(what, conds): (&MathNode, Option<&MathNode>),
		whole: &MathNode,
		x: &MathNode,
		letters: &[String],
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(unsolved(n)) };
		let mut opened = self.with_definitions(what, DEPTH);
		let mut given = conds.map(|c| self.with_definitions(c, DEPTH));
		// solve(a*x<b and a<0,x): what says nothing of x is a condition.
		let mut parts = Vec::new();
		split_and(&opened, &mut parts);
		let (about, others): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| free_names(p).contains(&name_key(v)));
		if let ([one], false) = (about.as_slice(), others.is_empty()) {
			let all = given.into_iter().chain(others.into_iter().cloned());
			given = all.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
			opened = (*one).clone();
		}
		if let Some(given) = &given
			&& let Some(r) = self.by_cases_of_letters(&opened, Some(given), x, letters, s)?
		{
			return Ok(r);
		}
		let answer = match self.engine_answer_unchecked(n, s) {
			Err(e) if e.code() == 180 => return Err(e),
			answer => answer,
		};
		let answer = answer.ok();
		let right = (answer.clone()).filter(|r| self.holds_for_letters(whole, r, &[], (v, letters), s));
		if right.is_none()
			&& given.is_none()
			&& let Some(r) = self.by_cases_of_letters(&opened, None, x, letters, s)?
		{
			return Ok(r);
		}
		// a*x≤100 with a≥0 has no case for a<0.
		let has_cases = |r: &MathNode| holds(r, &|c| is_comparison(c) && !free_names(c).contains(&name_key(v)));
		if right.as_ref().is_none_or(|r| given.is_some() && has_cases(r)) {
			let mut parts = Vec::new();
			if let Some(c) = &given {
				split_and(c, &mut parts);
			}
			let given: Vec<_> = parts.into_iter().cloned().collect();
			if let Some(r) = self.letter_cases(&opened, &given, x, s)? {
				return Ok(r);
			}
		}
		// The engine asks solve(1/x<a,x)|a>0 as solve(1/x<a,x), with the condition kept aside.
		let right = right.or_else(|| {
			let conds = self.conditions_on(whole, v, letters);
			let kept = (conds.into_iter()).fold(whole.clone(), |a, c| MathNode::binary(BinaryOp::And, a, c));
			answer.filter(|r| kept != *whole && self.holds_for_letters(&kept, r, &[], (v, letters), s))
		});
		Ok(right.unwrap_or_else(|| unsolved(n)))
	}

	/// What an entry asks of its letters alone, also in the bounds of an outer one.
	fn conditions_on(&self, whole: &MathNode, x: &str, letters: &[String]) -> Vec<MathNode> {
		let mut all = Vec::new();
		split_and(whole, &mut all);
		all.extend(&self.bounds);
		all.retain(|c| {
			let names = free_names(c);
			is_comparison(c) && names.iter().all(|k| *k != name_key(x) && letters.contains(k))
		});
		all.into_iter().cloned().collect()
	}

	/// The answer `r` to `n` with ranges that meet as one: t<−1 or 1<t<2 or t≥2 is t<−1 or t>1. `None` for another one.
	pub(super) fn with_pieces_joined(&self, n: &MathNode, r: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let call = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				..
			} => lhs,
			n => n,
		};
		let MathNode::Call { name, args } = call else {
			return None;
		};
		let [_, x @ MathNode::Symbol(v)] = args.as_slice() else {
			return None;
		};
		let mut alts = Vec::new();
		split_or(r, &mut alts);
		if alts.len() < 2 || !name.eq_ignore_ascii_case("solve") || free_names(r) != [name_key(v)] {
			return None;
		}
		let mut bounds = Vec::new();
		for alt in &alts {
			let mut parts = Vec::new();
			split_and(alt, &mut parts);
			for p in parts {
				match equal_to(p.clone(), x) {
					Some(_) => bounds.push(p.clone()),
					None if lone_bounds(p, v, &mut bounds) => {}
					None => return None,
				}
			}
		}
		let mut ends: Vec<(MathNode, f64)> = Vec::new();
		for b in &bounds {
			let MathNode::Binary { lhs, rhs, .. } = b else { continue };
			let end = if **lhs == *x { rhs } else { lhs };
			let at = self.number(end, s).filter(|t| t.is_finite())?;
			if !ends.iter().any(|(known, _)| *known == **end) {
				ends.push((end.as_ref().clone(), at));
			}
		}
		// Each end is in one place of the answer alone.
		if ends.len() == bounds.len() {
			return None;
		}
		ends.sort_by(|a, b| a.1.total_cmp(&b.1));
		let close = |a: f64, b: f64| (a - b).abs() <= 1e-12 * a.abs().max(b.abs());
		if ends.windows(2).any(|w| close(w[0].1, w[1].1)) {
			return None;
		}
		let holds = compared(r, v, &self.env(), s.angle, close)?;
		let mut parts = Vec::new();
		for k in 0..=ends.len() {
			parts.push(holds(
				match (k.checked_sub(1).map(|k| ends[k].1), ends.get(k).map(|e| e.1)) {
					(Some(a), Some(b)) => f64::midpoint(a, b),
					(Some(a), None) => a + 1.0 + a.abs(),
					(None, b) => b? - 1.0 - b?.abs(),
				},
			));
			parts.extend(ends.get(k).map(|e| holds(e.1)));
		}
		let joined = written(&parts, &ends, x, false);
		let mut fewer = Vec::new();
		split_or(&joined, &mut fewer);
		(fewer.len() < alts.len()).then_some(joined)
	}

	/// `r` without the places where a denominator of the entry is 0: x>0 and x≠a for x*(x-a)/(x-a)>0.
	fn without_holes(
		&mut self,
		r: MathNode,
		n: &MathNode,
		whole: &MathNode,
		x: &MathNode,
		letters: &[String],
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(r) };
		if r == MathNode::Constant(Constant::False) || r == unsolved(n) {
			return Ok(r);
		}
		let mut below = Vec::new();
		visit(whole, &mut |c| {
			if let MathNode::Binary {
				op: BinaryOp::Div, rhs, ..
			} = c
				&& free_names(rhs).contains(&name_key(v))
				&& !below.contains(rhs)
			{
				below.push(rhs.clone());
			}
		});
		let mut holes = Vec::new();
		for d in below {
			let zero = MathNode::binary(BinaryOp::Eq, *d, MathNode::int(0));
			let mut found = Vec::new();
			split_or(
				&self.symbolic(&MathNode::call("solve", vec![zero, x.clone()]), s)?,
				&mut found,
			);
			found.retain(|a| *a != MathNode::Constant(Constant::False));
			for a in found {
				let mut parts = Vec::new();
				split_and(&a, &mut parts);
				let Some(at) = parts.into_iter().find_map(|p| equal_to(p.clone(), x)) else {
					return Ok(unsolved(n));
				};
				if !holes.contains(&at) {
					holes.push(at);
				}
			}
		}
		let mut parts = Vec::new();
		split_or(&r, &mut parts);
		let conds = self.conditions_on(whole, v, letters);
		for at in holes {
			for p in &mut parts {
				if !self.takes_in(p, &conds, (v, &at), letters, s) {
					continue;
				}
				let hole = MathNode::binary(BinaryOp::Ne, x.clone(), at.clone());
				*p = match &*p {
					MathNode::Constant(_) => hole,
					p => MathNode::binary(BinaryOp::And, p.clone(), hole),
				};
			}
		}
		let all = parts.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
		Ok(all.unwrap_or(r))
	}

	/// Whether the answer `r` holds at `x`=`at` for some numbers in the place of the letters that meet `conds`.
	fn takes_in(
		&self,
		r: &MathNode,
		conds: &[MathNode],
		(x, at): (&str, &MathNode),
		letters: &[String],
		s: &DisplaySettings,
	) -> bool {
		let env = self.env();
		let mut own = Vec::new();
		split_and(r, &mut own);
		own.retain(|c| !free_names(c).contains(&name_key(x)));
		own.extend(conds);
		let around = [0.2, -0.2, 0.7, -0.7, 2.3, -2.3, 5.9, -5.9].map(|start| {
			let numbers = (0..letters.len()).map(|k| start * (1.0 + 0.37 * k as f64));
			numbers.collect::<Vec<_>>()
		});
		let given = self.numbers_for(letters, &own, r, s);
		around.iter().chain(&given).any(|numbers| {
			let put = |n: &MathNode| {
				(letters.iter().zip(numbers)).fold(n.clone(), |n, (name, v)| substitute(&n, name, &commands::float(*v)))
			};
			if (own.iter()).any(|c| truth(&put(c), x, &env, s.angle).is_some_and(|holds| !holds(0.0))) {
				return false;
			}
			let holds = compared(&put(r), x, &env, s.angle, same);
			value_of(&put(at), s).is_some_and(|t| holds.is_some_and(|h| h(t)))
		})
	}

	/// `a*x>1` with a condition on `a`: the sides of the roots that hold for each `a` in it, as `x>1/a and a>0`. Without a
	/// condition, the cases of a letter that multiplies `x`.
	fn by_cases_of_letters(
		&mut self,
		what: &MathNode,
		conds: Option<&MathNode>,
		x: &MathNode,
		letters: &[String],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let (MathNode::Binary { op, lhs, rhs }, MathNode::Symbol(v)) = (what, x) else {
			return Ok(None);
		};
		let chain = matches!(lhs.as_ref(), MathNode::Binary { op, .. } if is_relation(*op));
		if !is_relation(*op) || chain {
			return Ok(None);
		}
		let and = |a: MathNode, b: &MathNode| {
			let mut parts = Vec::new();
			split_and(b, &mut parts);
			(parts.into_iter()).fold(a, |a, b| MathNode::binary(BinaryOp::And, a, b.clone()))
		};
		let or = |a, b| MathNode::binary(BinaryOp::Or, a, b);
		let Some(conds) = conds else {
			let mut factor = None;
			visit(lhs, &mut |c| {
				if let MathNode::Binary {
					op: BinaryOp::Mul,
					lhs: a,
					rhs: b,
				} = c
					&& let (MathNode::Symbol(a), true) = (a.as_ref(), **b == *x)
				{
					factor = Some(a.clone());
				}
			});
			let Some(a) = factor else { return Ok(None) };
			let mut all = None;
			for sign in [BinaryOp::Gt, BinaryOp::Lt] {
				let case = MathNode::binary(sign, MathNode::Symbol(a.clone()), MathNode::int(0));
				let Some(r) = self.by_cases_of_letters(what, Some(&case), x, letters, s)? else {
					return Ok(None);
				};
				all = Some(all.map_or(r.clone(), |all| or(all, r)));
			}
			// 0 belongs to neither case.
			let zero = substitute(what, &a, &MathNode::int(0));
			let none = matches!(self.symbolic(&zero, s), Ok(MathNode::Constant(Constant::False)));
			return Ok(all.filter(|_| none));
		};
		let mut given = Vec::new();
		split_and(conds, &mut given);
		let ordered = |c: &&MathNode| matches!(c, MathNode::Binary { op, .. } if is_relation(*op));
		if free_names(conds).contains(&name_key(v)) || !given.iter().all(ordered) {
			return Ok(None);
		}
		let equation = MathNode::binary(BinaryOp::Eq, lhs.as_ref().clone(), rhs.as_ref().clone());
		let roots = match self.symbolic(&MathNode::call("solve", vec![equation, x.clone()]), s) {
			Err(e) if e.code() == 180 => return Err(e),
			Err(_) => return Ok(None),
			Ok(roots) => roots,
		};
		let mut ends = Vec::new();
		let mut alternatives = Vec::new();
		split_or(&roots, &mut alternatives);
		for a in alternatives {
			let mut parts = Vec::new();
			split_and(&a, &mut parts);
			ends.extend(parts.into_iter().find_map(|p| equal_to(p.clone(), x)));
		}
		let closed = matches!(op, BinaryOp::Le | BinaryOp::Ge);
		let (above, below) = match closed {
			true => (BinaryOp::Ge, BinaryOp::Le),
			false => (BinaryOp::Gt, BinaryOp::Lt),
		};
		let side = |op, end: &MathNode| MathNode::binary(op, x.clone(), end.clone());
		let mut candidates: Vec<Vec<MathNode>> = Vec::new();
		match ends.as_slice() {
			[] if roots == MathNode::Constant(Constant::False) => {}
			[a] => candidates.extend([vec![side(above, a)], vec![side(below, a)]]),
			[a, b] => {
				for (a, b) in [(a, b), (b, a)] {
					candidates.push(vec![side(below, a), side(above, b)]);
					let from = MathNode::binary(below, a.clone(), x.clone());
					candidates.push(vec![MathNode::binary(below, from, b.clone())]);
				}
			}
			_ => return Ok(None),
		}
		let whole = and(what.clone(), conds);
		let marks: Vec<_> = ends.iter().map(|end| side(BinaryOp::Eq, end)).collect();
		// Nowhere, as with a root that is not real, or everywhere.
		for r in [MathNode::Constant(Constant::False), conds.clone()] {
			if self.holds_for_letters(&whole, &r, &marks, (v, letters), s) {
				return Ok(Some(r));
			}
		}
		for parts in candidates {
			let Some(r) = parts.into_iter().map(|p| and(p, conds)).reduce(or) else {
				continue;
			};
			if self.holds_for_letters(&whole, &r, &marks, (v, letters), s) {
				return Ok(Some(r));
			}
		}
		Ok(None)
	}

	/// Whether the answer `r` holds where the entry does, with numbers for the other names: a*x>1 is not x>1/a.
	/// `marks`: x=1/a, where the entry can have an end that `r` does not have.
	fn holds_for_letters(
		&self,
		entry: &MathNode,
		r: &MathNode,
		marks: &[MathNode],
		(x, letters): (&str, &[String]),
		s: &DisplaySettings,
	) -> bool {
		// Samples of x do not meet the one place that ≠ leaves out.
		let unequal = |n: &MathNode| {
			let of_x = |c: &MathNode| free_names(c).contains(&name_key(x));
			holds(n, &|c| {
				matches!(c, MathNode::Binary { op: BinaryOp::Ne, .. }) && of_x(c)
			})
		};
		if unequal(entry) && !unequal(r) && !matches!(r, MathNode::Constant(_)) || is_rough(entry, r, x) {
			return false;
		}
		let mut conditions = Vec::new();
		split_and(entry, &mut conditions);
		conditions.retain(|c| !free_names(c).contains(&name_key(x)));
		let env = self.env();
		let first = [[2.3, 1.7, 0.6], [-1.3, 0.7, 2.9], [0.45, -2.1, -3.4], [-2.6, -0.8, 1.2]];
		// Others for a condition like a>5.
		const MORE: [f64; 12] = [0.3, -0.4, 1.1, -1.6, 3.7, -4.2, 7.3, -8.1, 13.0, -14.5, 31.0, -37.0];
		let more = (0..24).map(|i| [MORE[i % 12], MORE[(5 * i + 3) % 12], MORE[(7 * i + 5 + i / 12) % 12]]);
		let samples = (first.into_iter().chain(more)).map(|numbers| {
			// A unit is positive: 1 is enough to compare.
			let value = |(k, name): (usize, &String)| match units::is_base(name) {
				true => 1.0,
				false => numbers[k % 3] + (k / 3) as f64,
			};
			letters.iter().enumerate().map(value).collect()
		});
		let (given, spread) = match letters.iter().any(|name| units::is_base(name)) {
			true => (Vec::new(), Vec::new()),
			false => (
				self.numbers_for(letters, &conditions, entry, s),
				self.spread_for(letters, &conditions, entry, s),
			),
		};
		let whole = |numbers: Vec<f64>| (numbers, (-60.0, 60.0));
		let ends_alone = |numbers: Vec<f64>| (numbers, (0.0, 0.0));
		let rows = given.into_iter().chain(samples).map(whole);
		let mut inside = false;
		for (numbers, range) in rows.chain(spread.into_iter().map(ends_alone)) {
			let with = |n: &MathNode| {
				(letters.iter().zip(&numbers))
					.fold(n.clone(), |n, (name, v)| substitute(&n, name, &commands::float(*v)))
			};
			let outside = |c: &&MathNode| truth(&with(c), x, &env, s.angle).is_some_and(|t| !t(0.0));
			if conditions.iter().any(outside) {
				continue;
			}
			let marks: Vec<_> = marks.iter().map(with).collect();
			if !self.same_truth(&with(entry), &with(r), x, range, &marks, s) {
				return false;
			}
			// Each of them counts: abs(x-a)<x-4 has solutions for a>4 alone, and x<a is no answer to x<a and x≤5.
			inside = true;
		}
		inside
	}

	/// The zeros and poles of all relations in ascending order; `None` when the engine does not find them.
	/// Of periodic relations, those from 0 to the end of the first `period`.
	pub(super) fn critical_points(
		&mut self,
		relations: &mut [Relation],
		x: &MathNode,
		period: Option<f64>,
		s: &DisplaySettings,
	) -> Result<Option<Vec<(MathNode, f64)>>, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let mut all: Vec<(MathNode, f64)> = Vec::new();
		for r in relations {
			if !r.fraction {
				let mut poles = Vec::new();
				integrals::singular_terms(&r.side, &mut poles);
				let mut roots = Vec::new();
				visit(&r.side, &mut |c| {
					if let MathNode::Call { name, args } = c
						&& name == nspire_math::SQRT
					{
						roots.extend(args.first().cloned());
					}
				});
				let zero = vec![(r.side.clone(), Some(false))];
				let poles = poles.into_iter().map(|t| (t, Some(true)));
				let terms = zero
					.into_iter()
					.chain(poles)
					.chain(roots.into_iter().map(|t| (t, None)));
				for (term, pole) in terms {
					if !free_names(&term).contains(&name_key(v)) {
						continue;
					}
					let zero = MathNode::binary(BinaryOp::Eq, term, MathNode::int(0));
					let equation = MathNode::call("solve", vec![zero, x.clone()]);
					let mut found = self.engine_answer(&equation, s);
					// With the solutions that the engine loses: (3*x-1)*(x+3)*(4*x-3)=3^(x+3) has two.
					if period.is_none() && found == Ok(MathNode::Constant(Constant::False)) {
						found = self.expression(&equation, s);
					}
					let found = match found {
						Err(e) if e.code() == 180 => return Err(e),
						Err(_) => return Ok(None),
						Ok(found) => found,
					};
					let mut alts = Vec::new();
					split_or(&found, &mut alts);
					alts.retain(|a| *a != MathNode::Constant(Constant::False));
					for a in alts {
						let Some(at) = equal_to(a, x) else { return Ok(None) };
						let places = match period {
							Some(period) => self.in_one_period(&at, period, s),
							None => self.number(&at, s).map(|value| vec![(at, value)]),
						};
						let Some(places) = places else { return Ok(None) };
						for (at, value) in places {
							// ℯ^(−1000) is 0 to a number, ℯ^(1000) infinite.
							if !value.is_finite() || value == 0.0 && !matches!(at, MathNode::Number(_)) {
								return Ok(None);
							}
							match pole {
								Some(false) => r.zeros.push(value),
								Some(true) => r.poles.push(value),
								None => {}
							}
							let found = (at, value);
							if self.place_of_root(&all, &found, s).is_none() {
								all.push(found);
							}
						}
					}
				}
				continue;
			}
			let mut sides = Vec::new();
			factors_of(&r.side, &mut sides);
			if !is_polynomial(&r.side, v) {
				let top = |n: &MathNode| MathNode::call("getNum", vec![n.clone()]);
				sides = vec![(top(&r.side), false)];
				// Each denominator as typed: x*(x-3)/(x-3) has no value at 3.
				visit(&r.side, &mut |c| {
					if let MathNode::Binary {
						op: BinaryOp::Div, rhs, ..
					} = c
						&& !sides.iter().any(|(d, _)| *d == top(rhs))
					{
						sides.push((top(rhs), true));
					}
				});
			}
			for (side, pole) in sides {
				let side = match self.engine_answer_unchecked(&MathNode::call("expand", vec![side]), s) {
					Err(e) if e.code() == 180 => return Err(e),
					Err(_) => return Ok(None),
					Ok(side) => side,
				};
				if !free_names(&side).contains(&name_key(v)) {
					continue;
				}
				let list = MathNode::call("polyRoots", vec![side, x.clone()]);
				let roots = match self.engine_answer_unchecked(&list, s) {
					Err(e) if e.code() == 180 => return Err(e),
					Ok(MathNode::List(roots)) => roots,
					_ => return Ok(None),
				};
				for at in roots {
					let Some(value) = self.number(&at, s) else {
						return Ok(None);
					};
					if pole { &mut r.poles } else { &mut r.zeros }.push(value);
					let found = (self.decimal_ends(&at, s)?, value);
					match self.place_of_root(&all, &found, s).map(|k| &mut all[k]) {
						// An exact form is better than decimals.
						Some(known) if contains_float(&known.0) && !contains_float(&found.0) => known.0 = found.0,
						Some(_) => {}
						None => all.push(found),
					}
				}
			}
		}
		all.sort_by(|a, b| a.1.total_cmp(&b.1));
		Ok(Some(all))
	}

	/// The values of 2*@n1*π from 0 to the end of the first period; `None` for one without an arbitrary integer.
	fn in_one_period(&mut self, at: &MathNode, period: f64, s: &DisplaySettings) -> Option<Vec<(MathNode, f64)>> {
		let count = count_in(at)?;
		let place = |k: f64| {
			let whole = MathNode::int(k.abs() as u64);
			substitute(at, &count, &if k < 0.0 { MathNode::negate(whole) } else { whole })
		};
		let (first, second) = (self.number(&place(0.0), s)?, self.number(&place(1.0), s)?);
		let step = second - first;
		let ends = [-first / step, (period - first) / step];
		if !ends.iter().all(|e| e.abs() < 1e4) {
			return None;
		}
		let mut found = Vec::new();
		let mut k = ends[0].min(ends[1]).floor();
		while k <= ends[0].max(ends[1]).ceil() {
			let value = first + k * step;
			if value > -1e-9 * period && value < period * (1.0 - 1e-9) {
				found.push((self.engine_answer(&place(k), s).ok()?, value.max(0.0)));
			}
			k += 1.0;
		}
		Some(found)
	}

	/// Whether the entry holds in each part of the line and at each root: before the first root, at it, after it…
	pub(super) fn parts(
		&self,
		shape: &Shape,
		relations: &[Relation],
		roots: &[(MathNode, f64)],
		x: &str,
		s: &DisplaySettings,
	) -> Option<Vec<bool>> {
		let env = self.env();
		let sides = relations
			.iter()
			.map(|r| Ranged::of(&r.side, x, &env, s.angle))
			.collect::<Option<Vec<_>>>()?;
		let whole = (relations.iter())
			.map(|r| r.fraction.then(|| fractions(&r.side)).flatten())
			.collect::<Vec<_>>();
		// The terms of x^2-200000001*x+10000000100000000 leave no digit of their sum between its zeros.
		let unsure = std::cell::Cell::new(false);
		let value_at = |k: usize, t: f64, at_root: bool| {
			let exact = whole[k].as_ref().zip(exactly(t));
			if let Some(v) = exact.and_then(|(f, t)| self.exact_number(&substitute(f, x, &t), s)) {
				return f64::from(i8::from(v.is_positive()) - i8::from(v.is_negative()));
			}
			let value = sides[k].eval(t);
			let sign = |v: f64| if v.is_finite() { v.partial_cmp(&0.0) } else { None };
			let beside = [-8.0, -4.0, 4.0, 8.0].map(|d| sides[k].eval(t + d * f64::EPSILON * t.abs()));
			// At a root √(x-2) has no value to its left.
			unsure.set(unsure.get() || !at_root && beside.into_iter().any(|v| sign(v) != sign(value)));
			value
		};
		let holds = |t: f64, root: Option<usize>| {
			// Of two roots beside each other, a place belongs to the nearer one.
			let among = |places: &[f64]| {
				let far = |k: usize, z: f64| (roots[k].1 - z).abs();
				let nearest = |z: f64| (0..roots.len()).min_by(|a, b| far(*a, z).total_cmp(&far(*b, z)));
				root.is_some() && places.iter().any(|z| same(*z, t) && nearest(*z) == root)
			};
			shape.holds(&|k| {
				let r = &relations[k];
				// ln(x) has no value at the zero −5/2 of (2*x+5)*ln(x), nor beside it.
				let step = 1e-9 * (1.0 + t.abs());
				let real = |t: &f64| sides[k].eval(*t).is_finite();
				let zero = among(&r.zeros) && [t, t - step, t + step].iter().any(real);
				// All that does not solve the equation, as TI does: √(x)≠2 is x≠4, also where √(x) is not real.
				if r.op == BinaryOp::Ne {
					return !zero && value_at(k, t, root.is_some()) != 0.0;
				}
				if among(&r.poles) {
					return false;
				}
				let value = if zero { 0.0 } else { value_at(k, t, root.is_some()) };
				if !value.is_finite() {
					return false;
				}
				match r.op {
					BinaryOp::Eq => value == 0.0,
					BinaryOp::Lt => value < 0.0,
					BinaryOp::Le => value <= 0.0,
					BinaryOp::Gt => value > 0.0,
					_ => value >= 0.0,
				}
			})
		};
		let mut out = Vec::new();
		for k in 0..=roots.len() {
			out.push(holds(between(roots, k), None));
			if let Some(r) = roots.get(k) {
				out.push(holds(r.1, Some(k)));
			}
		}
		(!unsure.get()).then_some(out)
	}

	/// The number that `n` is without rounding.
	fn exact_number(&self, n: &MathNode, s: &DisplaySettings) -> Option<num_rational::BigRational> {
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		match evaluate(n, &self.env(), &auto) {
			Ok(Value::Number(Num::Exact(v))) => Some(v),
			_ => None,
		}
	}

	/// Which of the roots `all` with their values is `b`; 10^12+√(2) and 10^12+√(5) are two.
	fn place_of_root(&mut self, all: &[(MathNode, f64)], b: &(MathNode, f64), s: &DisplaySettings) -> Option<usize> {
		(0..all.len()).find(|k| {
			let a = &all[*k];
			if a.0 == b.0 || !same(a.1, b.1) {
				return a.0 == b.0;
			}
			match self.exact_number(&a.0, s).zip(self.exact_number(&b.0, s)) {
				Some((a, b)) => a == b,
				None if contains_float(&a.0) || contains_float(&b.0) => true,
				None => !self.differ(&a.0, &b.0, s),
			}
		})
	}

	/// Whether two numbers differ, worked out with 80 digits.
	fn differ(&mut self, a: &MathNode, b: &MathNode, s: &DisplaySettings) -> bool {
		let mut exact = *s;
		exact.calculation = CalculationMode::Exact;
		let Ok(code) = Translator::new(&exact).expr(&MathNode::binary(BinaryOp::Sub, a.clone(), b.clone())) else {
			return false;
		};
		let back = Back {
			settings: &exact,
			flat_is_vector: false,
			keep_ln: false,
			keep_order: false,
		};
		let gap = self.giac(&format!("ts__(abs(evalf({code},80)))"), &exact);
		let gap = gap.and_then(|tree| back.node(&tree));
		gap.is_ok_and(|v| self.number(&v, &exact).is_some_and(|v| v > 1e-50))
	}

	/// `r` with one number for each end that has a decimal in it: `0.158594-2` is `−1.84141`.
	fn decimal_ends(&mut self, r: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		match r {
			MathNode::Binary { op, .. }
				if is_relation(*op) || matches!(op, BinaryOp::And | BinaryOp::Or | BinaryOp::Eq | BinaryOp::Ne) =>
			{
				map_children(r, |c| self.decimal_ends(c, s))
			}
			end if contains_float(end) => self.decimals(end, s),
			end => Ok(end.clone()),
		}
	}

	/// Whether the answer `r` takes in each of its ends that solves the entry, and no other: the engine tests an end with
	/// rounded numbers. `sides`: the relations of the entry, each against 0.
	fn right_at_its_ends(
		&self,
		r: &MathNode,
		shape: &Shape,
		sides: &[(BinaryOp, MathNode)],
		x: &str,
		s: &DisplaySettings,
	) -> bool {
		let env = self.env();
		let compile = |f| Ranged::of(f, x, &env, s.angle);
		let functions = sides.iter().map(|(_, f)| compile(f)).collect::<Option<Vec<_>>>();
		let (Some(functions), Some(answer)) = (functions, compared(r, x, &env, s.angle, same)) else {
			return true;
		};
		let mut ends = Vec::new();
		visit(r, &mut |c| {
			if let MathNode::Binary { op, .. } = c
				&& !matches!(op, BinaryOp::And | BinaryOp::Or)
				&& let MathNode::Binary { lhs, rhs, .. } = c
			{
				ends.extend([lhs, rhs].into_iter().filter_map(|e| value_of(e, s)));
			}
		});
		ends.iter().all(|&t| {
			// √(x-10^8)<1 holds from 10^8 to 10^8+1.
			let others = ends.iter().map(|e| (e - t).abs()).filter(|gap| *gap > 0.0);
			let step = others.map(|gap| gap / 4.0).fold(1e-8 * (1.0 + t.abs()), f64::min);
			let holds = |k: usize| {
				let (op, f) = (sides[k].0, &functions[k]);
				let mut value = f.eval(t);
				// A root: the value is small beside those a little further on.
				// Rounding puts the end −2/3 of √(3*x+2) in its domain or out of it. ln has no value there.
				let beside = |d: f64| [t - d, t + d].map(|t| f.eval(t));
				let edge = step.min(4e-3);
				let (far, middle, near) = (beside(edge), beside(edge * 3e-3), beside(edge * 1e-5));
				if far[0].is_nan() != far[1].is_nan() {
					let inside = usize::from(far[0].is_nan());
					// √(10^8*x) grows fast too, but less and less towards 0.
					let grows = (middle[inside] - near[inside]).abs() > 0.75 * (far[inside] - middle[inside]).abs();
					if grows && (far[inside] - near[inside]).abs() > 0.1 {
						value = f64::NAN;
					// x*ln(x) comes to 0 at 0 and has no value there.
					} else if value.is_nan() && !["ln", "log"].iter().any(|c| mentions_call(&sides[k].1, c)) {
						value = near[inside];
					}
				}
				// The pole −4/3 of 1/(3*x+4) is beside −1.3333333333333.
				if [t - step, t + step]
					.iter()
					.all(|t| value.abs() > 1e2 * f.eval(*t).abs())
				{
					value = f64::NAN;
				}
				let zero = value == 0.0
					|| [t - step, t + step]
						.iter()
						.any(|t| value.abs() < 1e-2 * f.eval(*t).abs());
				match op {
					BinaryOp::Eq => zero,
					BinaryOp::Ne => !zero,
					BinaryOp::Lt => value < 0.0 && !zero,
					BinaryOp::Le => value < 0.0 || zero,
					BinaryOp::Gt => value > 0.0 && !zero,
					_ => value > 0.0 || zero,
				}
			};
			answer(t) == shape.holds(&holds)
		})
	}

	/// Whether the engine's answer `r` holds where the entry does: in each part, also close to its ends, and at them.
	/// An entry with a single point that holds or does not has no right answer here.
	fn holds_where(
		&self,
		r: &MathNode,
		shape: &Shape,
		relations: &[Relation],
		roots: &[(MathNode, f64)],
		x: &str,
		s: &DisplaySettings,
	) -> bool {
		let env = self.env();
		let (Some(answer), Some(at_end), Some(parts)) = (
			truth(r, x, &env, s.angle),
			compared(r, x, &env, s.angle, same),
			self.parts(shape, relations, roots, x, s),
		) else {
			return false;
		};
		let single = (0..roots.len()).any(|k| parts[2 * k] == parts[2 * k + 2] && parts[2 * k + 1] != parts[2 * k]);
		!single
			&& (roots.iter().enumerate()).all(|(k, root)| at_end(root.1) == parts[2 * k + 1])
			&& (0..=roots.len()).all(|k| {
				let inside = between(roots, k);
				let close = |to: f64| to + (inside - to) * 1e-5;
				let left = k.checked_sub(1).map(|k| close(roots[k].1));
				let right = roots.get(k).map(|r| close(r.1));
				[Some(inside), left, right]
					.into_iter()
					.flatten()
					.all(|t| answer(t) == parts[2 * k])
			})
	}
}

impl Shape {
	fn holds(&self, relation: &dyn Fn(usize) -> bool) -> bool {
		match self {
			Shape::Relation(k) => relation(*k),
			Shape::Both(a, b) => a.holds(relation) && b.holds(relation),
			Shape::Either(a, b) => a.holds(relation) || b.holds(relation),
		}
	}
}

/// A sum, a product, a limit, a slope, a value at a place or a number of a list with one of them in it.
fn is_operation(n: &MathNode) -> bool {
	let MathNode::Call { name, args } = n else {
		return matches!(n, MathNode::Binary { op: BinaryOp::With, .. });
	};
	let over = |names: &[&str]| {
		let named =
			|c: &MathNode| matches!(c, MathNode::Call { name, .. } if names.contains(&name.to_lowercase().as_str()));
		args.iter().any(|a| holds(a, &named))
	};
	match name.to_lowercase().as_str() {
		"limit" | "lim" | "d" | "derivative" | nspire_math::DERIVATIVE => true,
		"sum" | "product" => over(&["seq"]),
		"max" | "min" | "mean" => over(&["seq", "zeros"]),
		_ => sums::sum_or_product(name).is_some(),
	}
}

/// The relations of `n`, joined by and/or; `None` for other entries.
pub(super) fn shape(n: &MathNode, x: &str, relations: &mut Vec<Relation>) -> Option<Shape> {
	let MathNode::Binary { op, lhs, rhs } = n else {
		return None;
	};
	if matches!(op, BinaryOp::And | BinaryOp::Or) {
		let (a, b) = (shape(lhs, x, relations)?, shape(rhs, x, relations)?);
		let (a, b) = (Box::new(a), Box::new(b));
		return Some(if *op == BinaryOp::And {
			Shape::Both(a, b)
		} else {
			Shape::Either(a, b)
		});
	}
	if !is_relation(*op) && !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
		return None;
	}
	// (0<x)<5
	if let MathNode::Binary {
		op: inner, rhs: middle, ..
	} = lhs.as_ref()
		&& is_relation(*inner)
	{
		let first = shape(lhs, x, relations)?;
		let second = shape(
			&MathNode::binary(*op, middle.as_ref().clone(), rhs.as_ref().clone()),
			x,
			relations,
		)?;
		return Some(Shape::Both(Box::new(first), Box::new(second)));
	}
	relations.push(Relation {
		op: *op,
		fraction: is_fraction(lhs, x) && is_fraction(rhs, x),
		side: MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
		zeros: Vec::new(),
		poles: Vec::new(),
	});
	Some(Shape::Relation(relations.len() - 1))
}

/// The factors of a side of 0, none of them a pole: the roots of (x-10^8-√(2))*(x-10^8-√(3)) are lost in its sum.
fn factors_of(n: &MathNode, all: &mut Vec<(MathNode, bool)>) {
	match n {
		MathNode::Binary {
			op: BinaryOp::Sub,
			lhs,
			rhs,
		} if **rhs == MathNode::int(0) => factors_of(lhs, all),
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => {
			factors_of(lhs, all);
			factors_of(rhs, all);
		}
		n => all.push((n.clone(), false)),
	}
}

fn is_fraction(n: &MathNode, x: &str) -> bool {
	match n {
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div,
			lhs,
			rhs,
		} => is_fraction(lhs, x) && is_fraction(rhs, x),
		MathNode::Prefix { arg, .. } => is_fraction(arg, x),
		other => is_polynomial(other, x),
	}
}

/// Whether the answer `r` to an entry with a step function has the decimals of a search: floor(x)+x comes near 4
/// before 3 and does not reach it.
fn is_rough(entry: &MathNode, r: &MathNode, x: &str) -> bool {
	contains_float(r) && !contains_float(entry) && integrals::steps_in(entry, x)
}

/// Whether two ends are one: what is left of numbers that cancel is above 1e-17, and 1.6e-19 is a number.
fn same(a: f64, b: f64) -> bool {
	let (gap, size) = ((a - b).abs(), a.abs().max(b.abs()));
	gap <= 1e-12 * size || size > 1e-17 && gap <= 1e-15
}

/// `t` as a fraction of whole numbers, all its digits.
fn exactly(t: f64) -> Option<MathNode> {
	let r = num_rational::BigRational::from_float(t)?;
	let int = |v: &num_bigint::BigInt| MathNode::Number(nspire_math::Number::Integer(v.magnitude().clone()));
	let size = MathNode::binary(BinaryOp::Div, int(r.numer()), int(r.denom()));
	Some(if t < 0.0 { MathNode::negate(size) } else { size })
}

/// A point of the part before root `k`.
fn between(roots: &[(MathNode, f64)], k: usize) -> f64 {
	match (k.checked_sub(1).map(|k| roots[k].1), roots.get(k).map(|r| r.1)) {
		(Some(a), Some(b)) => f64::midpoint(a, b),
		(Some(a), None) => a + 1.0 + a.abs(),
		(None, Some(b)) => b - 1.0 - b.abs(),
		(None, None) => 0.5,
	}
}

/// Whether `x` stands once in a relation, in a line or in a power without a term beside it: `2*(x-1)^2<3`.
fn isolated(n: &MathNode, x: &str) -> bool {
	let has_x = |n: &MathNode| free_names(n).contains(&name_key(x));
	let mut count = 0;
	visit(n, &mut |c| {
		count += u32::from(matches!(c, MathNode::Symbol(_)) && has_x(c))
	});
	let MathNode::Binary { lhs, rhs, .. } = n else {
		return false;
	};
	let beside = [lhs, rhs].into_iter().any(|side| {
		let mut power = false;
		visit(side, &mut |c| {
			power |= matches!(c, MathNode::Binary { op: BinaryOp::Pow, .. }) && has_x(c);
		});
		let sum = |op: &BinaryOp| matches!(op, BinaryOp::Add | BinaryOp::Sub);
		power && matches!(side.as_ref(), MathNode::Binary { op, .. } if sum(op))
	});
	count == 1 && !beside
}

/// The parts where an entry holds as TI writes them: intervals with two ends first.
fn written(parts: &[bool], roots: &[(MathNode, f64)], x: &MathNode, unequal: bool) -> MathNode {
	let join = |parts: Vec<MathNode>, op: BinaryOp| parts.into_iter().reduce(|a, b| MathNode::binary(op, a, b));
	let everywhere = parts.iter().step_by(2).all(|p| *p);
	if unequal && !everywhere {
		// x>−3 and x≠4, not −3<x<4 or x>4.
		let hole = |k: usize| parts[2 * k] && !parts[2 * k + 1] && parts[2 * k + 2];
		let mut whole = parts.to_vec();
		(0..roots.len())
			.filter(|k| hole(*k))
			.for_each(|k| whole[2 * k + 1] = true);
		let whole = written(&whole, roots, x, false);
		if !matches!(whole, MathNode::Binary { op: BinaryOp::Or, .. }) {
			return (0..roots.len())
				.filter(|k| hole(*k))
				.map(|k| MathNode::binary(BinaryOp::Ne, x.clone(), roots[k].0.clone()))
				.fold(whole, |all, h| MathNode::binary(BinaryOp::And, all, h));
		}
	}
	if everywhere {
		let holes = roots.iter().enumerate().filter(|(k, _)| !parts[2 * k + 1]);
		let holes = holes.map(|(_, r)| MathNode::binary(BinaryOp::Ne, x.clone(), r.0.clone()));
		return join(holes.collect(), BinaryOp::And).unwrap_or(MathNode::Constant(Constant::True));
	}
	let (mut inner, mut outer) = (Vec::new(), Vec::new());
	let mut k = 0;
	while k < parts.len() {
		if !parts[k] {
			k += 1;
			continue;
		}
		let start = k;
		while k + 1 < parts.len() && parts[k + 1] {
			k += 1;
		}
		// An odd place is a root, an even one the part before a root.
		let root = |k: usize| roots[k].0.clone();
		let lo = (start > 0).then(|| (root((start - 1) / 2), start % 2 == 1));
		let hi = (k + 1 < parts.len()).then(|| (root(k / 2), k % 2 == 1));
		let op = |closed: bool, strict: BinaryOp, or_equal: BinaryOp| if closed { or_equal } else { strict };
		match (lo, hi) {
			_ if start == k && k % 2 == 1 => inner.push(MathNode::binary(BinaryOp::Eq, x.clone(), root(k / 2))),
			(Some((lo, a)), Some((hi, b))) => {
				let from = MathNode::binary(op(a, BinaryOp::Lt, BinaryOp::Le), lo, x.clone());
				inner.push(MathNode::binary(op(b, BinaryOp::Lt, BinaryOp::Le), from, hi));
			}
			(Some((lo, a)), None) => {
				outer.push(MathNode::binary(op(a, BinaryOp::Gt, BinaryOp::Ge), x.clone(), lo));
			}
			(None, Some((hi, b))) => {
				outer.push(MathNode::binary(op(b, BinaryOp::Lt, BinaryOp::Le), x.clone(), hi));
			}
			(None, None) => {}
		}
		k += 1;
	}
	inner.append(&mut outer);
	join(inner, BinaryOp::Or).unwrap_or(MathNode::Constant(Constant::False))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parts_become_intervals() {
		let x = MathNode::sym("x");
		let roots: Vec<_> = [1u64, 2, 3].iter().map(|r| (MathNode::int(*r), *r as f64)).collect();
		let text = |parts: [bool; 7]| nspire_math::to_linear(&written(&parts, &roots, &x, false));
		let (t, f) = (true, false);
		assert_eq!(text([t, f, f, f, t, f, f]), "2<x<3 or x<1");
		assert_eq!(text([f, t, t, t, f, t, f]), "1≤x≤2 or x=3");
		assert_eq!(text([f, f, t, f, t, t, t]), "1<x<2 or x>2");
		assert_eq!(text([t, t, t, f, t, t, t]), "x≠2");
		assert_eq!(text([f; 7]), "false");
		assert_eq!(text([t; 7]), "true");
	}
}
