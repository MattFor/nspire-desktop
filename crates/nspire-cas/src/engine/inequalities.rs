//! Inequalities of polynomials and fractions of them. The roots divide the line, and the entry is tried in each part:
//! that finds an answer the engine does not have, and a wrong one.

use super::calculus::{DEPTH, holds};
use super::periodic::truth;
use super::*;

/// A relation in an entry: its left side minus its right side, and where that is zero or has no value.
struct Relation {
	op: BinaryOp,
	side: MathNode,
	zeros: Vec<f64>,
	poles: Vec<f64>,
}

/// An entry with its relations by number.
enum Shape {
	Relation(usize),
	Both(Box<Shape>, Box<Shape>),
	Either(Box<Shape>, Box<Shape>),
}

impl GiacCas {
	/// The answer to `solve(inequality,x)`, with bounds or other relations beside it or not; `None` for other entries.
	pub(super) fn rational_inequality(
		&mut self,
		n: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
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
		if !name.eq_ignore_ascii_case("solve")
			|| self.find(v).is_some()
			|| !holds(
				what,
				&|c| matches!(c, MathNode::Binary { op, .. } if is_relation(*op) && *op != BinaryOp::Eq),
			) {
			return Ok(None);
		}
		let whole = conds.map_or(what.clone(), |c| {
			MathNode::binary(BinaryOp::And, what.clone(), c.clone())
		});
		let whole = self.with_definitions(&whole, DEPTH);
		let mut relations = Vec::new();
		if free_names(&whole).iter().any(|f| *f != name_key(v)) {
			return Ok(None);
		}
		let Some(shape) = shape(&whole, v, &mut relations) else {
			return Ok(None);
		};
		let answer = self.engine_answer_unchecked(n, s);
		if matches!(&answer, Err(e) if e.code() == 180) {
			return answer.map(Some);
		}
		let Some(roots) = self.critical_points(&mut relations, x, s)? else {
			return answer.map(Some);
		};
		if let Ok(r) = &answer
			&& self.holds_where(r, &shape, &relations, &roots, v, s)
		{
			return answer.map(Some);
		}
		if s.calculation == CalculationMode::Exact && roots.iter().any(|r| contains_float(&r.0)) {
			return Ok(Some(what.clone()));
		}
		let Some(parts) = self.parts(&shape, &relations, &roots, v, s) else {
			return answer.map(Some);
		};
		Ok(Some(written(&parts, &roots, x)))
	}

	/// The zeros and poles of all relations in ascending order; `None` when the engine does not find them.
	fn critical_points(
		&mut self,
		relations: &mut [Relation],
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<Vec<(MathNode, f64)>>, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let mut all: Vec<(MathNode, f64)> = Vec::new();
		for r in relations {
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

	/// Whether the entry holds in each part of the line and at each root: before the first root, at it, after it…
	fn parts(
		&self,
		shape: &Shape,
		relations: &[Relation],
		roots: &[(MathNode, f64)],
		x: &str,
		s: &DisplaySettings,
	) -> Option<Vec<bool>> {
		let env = Env { vars: &self.vars };
		let sides = relations
			.iter()
			.map(|r| nspire_math::eval::compile(&r.side, x, &env, s.angle).ok())
			.collect::<Option<Vec<_>>>()?;
		let holds = |t: f64| {
			shape.holds(&|k| {
				let r = &relations[k];
				if r.poles.iter().any(|p| same(*p, t)) {
					return false;
				}
				let value = if r.zeros.iter().any(|z| same(*z, t)) {
					0.0
				} else {
					sides[k].eval(t)
				};
				match r.op {
					BinaryOp::Eq => value == 0.0,
					BinaryOp::Ne => value != 0.0 && !value.is_nan(),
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

	/// Whether the engine's answer `r` holds where the entry does: in each part, also close to its ends. Single points
	/// that hold or do not are not compared, so such an entry has no right answer here.
	fn holds_where(
		&self,
		r: &MathNode,
		shape: &Shape,
		relations: &[Relation],
		roots: &[(MathNode, f64)],
		x: &str,
		s: &DisplaySettings,
	) -> bool {
		let env = Env { vars: &self.vars };
		let (Some(answer), Some(parts)) = (truth(r, x, &env, s.angle), self.parts(shape, relations, roots, x, s))
		else {
			return false;
		};
		let single = (0..roots.len()).any(|k| parts[2 * k] == parts[2 * k + 2] && parts[2 * k + 1] != parts[2 * k]);
		!single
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

/// The relations of `n`, joined by and/or; `None` when a side is not a fraction of polynomials in `x`.
fn shape(n: &MathNode, x: &str, relations: &mut Vec<Relation>) -> Option<Shape> {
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
	if !is_fraction(lhs, x) || !is_fraction(rhs, x) {
		return None;
	}
	relations.push(Relation {
		op: *op,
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
fn written(parts: &[bool], roots: &[(MathNode, f64)], x: &MathNode) -> MathNode {
	let join = |parts: Vec<MathNode>, op: BinaryOp| parts.into_iter().reduce(|a, b| MathNode::binary(op, a, b));
	if parts.iter().step_by(2).all(|p| *p) {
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
		let text = |parts: [bool; 7]| nspire_math::to_linear(&written(&parts, &roots, &x));
		let (t, f) = (true, false);
		assert_eq!(text([t, f, f, f, t, f, f]), "2<x<3 or x<1");
		assert_eq!(text([f, t, t, t, f, t, f]), "1≤x≤2 or x=3");
		assert_eq!(text([f, f, t, f, t, t, t]), "1<x<2 or x>2");
		assert_eq!(text([t, t, t, f, t, t, t]), "x≠2");
		assert_eq!(text([f; 7]), "false");
		assert_eq!(text([t; 7]), "true");
	}
}
