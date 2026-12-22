//! Inequalities. The roots of a polynomial or a fraction divide the line, and the entry is tried in each part: that
//! finds an answer the engine does not have, and a wrong one. For other functions the answer must hold at many points.

use super::calculus::{DEPTH, holds};
use super::periodic::{compared, count_in, equal_to, truth, unsolved};
use super::*;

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
		let mut relations = Vec::new();
		let shape = shape(&whole, v, &mut relations);
		// An equation of a function with a condition inside is an equation.
		if shape.is_some() && relations.iter().all(|r| r.op == BinaryOp::Eq) {
			return Ok(None);
		}
		let letters: Vec<String> = free_names(&whole).into_iter().filter(|f| *f != name_key(v)).collect();
		if !letters.is_empty() {
			let answer = match self.engine_answer_unchecked(n, s) {
				Err(e) if e.code() == 180 => return Err(e),
				answer => answer,
			};
			let right = answer
				.ok()
				.filter(|r| self.holds_for_letters(&whole, r, v, &letters, s));
			return Ok(Some(right.unwrap_or_else(|| unsolved(n))));
		}
		let Some(shape) = shape else { return Ok(None) };
		// x≠−2 and x≠2, not the parts of the line.
		let unequal = relations.iter().any(|r| r.op == BinaryOp::Ne);
		let answer = self
			.engine_answer_unchecked(n, s)
			.and_then(|r| self.decimal_ends(&r, s));
		if matches!(&answer, Err(e) if e.code() == 180) {
			return answer.map(Some);
		}
		if relations.iter().any(|r| !r.fraction) {
			let env = self.env();
			let known = truth(&whole, v, &env, s.angle).is_some();
			let sides = relations.iter().map(|r| (r.op, r.side.clone())).collect::<Vec<_>>();
			let holds = |me: &Self, r: &MathNode| {
				me.same_truth(&whole, r, v, (-60.0, 60.0), s) && me.right_at_its_ends(r, &shape, &sides, v, s)
			};
			if !known || answer.as_ref().is_ok_and(|r| holds(self, r)) {
				return answer.map(Some);
			}
			let found = match self.critical_points(&mut relations, x, None, s)? {
				Some(roots) => self
					.parts(&shape, &relations, &roots, v, s)
					.map(|parts| written(&parts, &roots, x, unequal)),
				None => None,
			};
			let found = found.filter(|r| holds(self, r));
			return Ok(Some(found.unwrap_or_else(|| unsolved(n))));
		}
		let Some(roots) = self.critical_points(&mut relations, x, None, s)? else {
			return answer.map(Some);
		};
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

	/// Whether the answer `r` holds where the entry does, with numbers for the other names: a*x>1 is not x>1/a.
	fn holds_for_letters(
		&self,
		entry: &MathNode,
		r: &MathNode,
		x: &str,
		letters: &[String],
		s: &DisplaySettings,
	) -> bool {
		// Samples of x do not meet the one place that ≠ leaves out.
		let unequal = |n: &MathNode| holds(n, &|c| matches!(c, MathNode::Binary { op: BinaryOp::Ne, .. }));
		if unequal(entry) && !unequal(r) && !matches!(r, MathNode::Constant(_)) {
			return false;
		}
		let mut conditions = Vec::new();
		split_and(entry, &mut conditions);
		conditions.retain(|c| !free_names(c).contains(&name_key(x)));
		let env = self.env();
		[[2.3, 1.7, 0.6], [-1.3, 0.7, 2.9], [0.45, -2.1, -3.4], [-2.6, -0.8, 1.2]]
			.iter()
			.all(|numbers| {
				let with = |n: &MathNode| {
					letters.iter().enumerate().fold(n.clone(), |n, (k, name)| {
						// A unit is positive: 1 is enough to compare.
						let value = if units::is_base(name) {
							1.0
						} else {
							numbers[k % 3] + (k / 3) as f64
						};
						substitute(&n, name, &commands::float(value))
					})
				};
				let outside = |c: &&MathNode| truth(&with(c), x, &env, s.angle).is_some_and(|t| !t(0.0));
				conditions.iter().any(outside) || self.same_truth(&with(entry), &with(r), x, (-60.0, 60.0), s)
			})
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
					let found = match self.engine_answer(&MathNode::call("solve", vec![zero, x.clone()]), s) {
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
							match pole {
								Some(false) => r.zeros.push(value),
								Some(true) => r.poles.push(value),
								None => {}
							}
							if !all.iter().any(|(_, o)| same(*o, value)) {
								all.push((at, value));
							}
						}
					}
				}
				continue;
			}
			let sides = if is_polynomial(&r.side, v) {
				vec![(r.side.clone(), false)]
			} else {
				vec![
					(MathNode::call("getNum", vec![r.side.clone()]), false),
					(MathNode::call("getDenom", vec![r.side.clone()]), true),
				]
			};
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
					let at = self.decimal_ends(&at, s)?;
					match all.iter_mut().find(|(_, o)| same(*o, value)) {
						// An exact form is better than decimals.
						Some(known) if contains_float(&known.0) && !contains_float(&at) => known.0 = at,
						Some(_) => {}
						None => all.push((at, value)),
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
			.map(|r| nspire_math::eval::compile(&r.side, x, &env, s.angle).ok())
			.collect::<Option<Vec<_>>>()?;
		let holds = |t: f64| {
			shape.holds(&|k| {
				let r = &relations[k];
				let zero = r.zeros.iter().any(|z| same(*z, t));
				// All that does not solve the equation, as TI does: √(x)≠2 is x≠4, also where √(x) is not real.
				if r.op == BinaryOp::Ne {
					return !zero && sides[k].eval(t) != 0.0;
				}
				if r.poles.iter().any(|p| same(*p, t)) {
					return false;
				}
				let value = if zero { 0.0 } else { sides[k].eval(t) };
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
			out.push(holds(between(roots, k)));
			if let Some(r) = roots.get(k) {
				out.push(holds(r.1));
			}
		}
		Some(out)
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
		let compile = |f| nspire_math::eval::compile(f, x, &env, s.angle).ok();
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
		ends.into_iter().all(|t| {
			let holds = |k: usize| {
				let (op, f) = (sides[k].0, &functions[k]);
				let value = f.eval(t);
				// A root: the value is small beside those a little further on.
				let step = 1e-8 * (1.0 + t.abs());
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

fn same(a: f64, b: f64) -> bool {
	(a - b).abs() <= 1e-9 * (1.0 + a.abs())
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
