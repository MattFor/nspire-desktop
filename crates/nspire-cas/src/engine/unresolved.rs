//! Entries for which the engine has an error although TI has an answer: integrals and derivatives without a closed
//! form stay as typed, or become a number, and a constant is its own expansion.

use super::calculus::{holds, is_integral};
use super::*;

impl GiacCas {
	/// The answer to `n`, which the engine ended with `error`, with its integrals and derivatives one by one.
	pub(super) fn without_closed_form(
		&mut self,
		n: &MathNode,
		error: CasError,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		if error.code() == 180
			|| !holds(
				n,
				&|c| matches!(c, MathNode::Call { name, .. } if is_integral(name) || name == nspire_math::DERIVATIVE),
			) {
			return Err(error);
		}
		let parts = self.resolved_parts(n, s)?;
		if parts == *n {
			return Err(error);
		}
		match self.engine_answer_unchecked(&parts, s) {
			Err(e) if e.code() == 180 => Err(e),
			r => r.map_err(|_| error),
		}
	}

	fn resolved_parts(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		// Under a condition the parts have no value yet.
		if matches!(n, MathNode::Binary { op: BinaryOp::With, .. }) {
			return Ok(n.clone());
		}
		let n = map_children(n, |c| self.resolved_parts(c, s))?;
		let MathNode::Call { name, args } = &n else {
			return Ok(n);
		};
		let derivative = name == nspire_math::DERIVATIVE;
		if !derivative && !is_integral(name) {
			return Ok(n);
		}
		let error = match self.engine_answer_unchecked(&n, s) {
			Ok(_) => return Ok(n),
			Err(e) if e.code() == 180 => return Err(e),
			Err(e) => e,
		};
		if derivative && !matches!(error, CasError::Unsupported(_)) {
			return Ok(n);
		}
		let sign = if derivative { name } else { nspire_math::INTEGRAL };
		let held = MathNode::call(&format!("{sign}{HELD}"), args.clone());
		match args.as_slice() {
			_ if derivative => Ok(held),
			[
				MathNode::Binary {
					op: op @ (BinaryOp::Add | BinaryOp::Sub),
					lhs,
					rhs,
				},
				x,
			] => {
				let of = |f: &MathNode| MathNode::call(name, vec![f.clone(), x.clone()]);
				let a = self.resolved_parts(&of(lhs), s)?;
				Ok(MathNode::binary(*op, a, self.resolved_parts(&of(rhs), s)?))
			}
			[_, MathNode::Symbol(_)] => Ok(held),
			[f, MathNode::Symbol(x), a, b] => {
				if let (Some(lo), Some(hi)) = (self.number(a, s), self.number(b, s)) {
					let env = Env { vars: &self.vars };
					let real = nspire_math::eval::compile(f, x, &env, s.angle).is_ok_and(|g| {
						let (lo, hi) = (lo.clamp(-1e3, 1e3), hi.clamp(-1e3, 1e3));
						(1..64).all(|k| !g.eval(lo + (hi - lo) * f64::from(k) / 64.0).is_nan())
					});
					if !real {
						return Ok(n);
					}
					let value = self.expression(&MathNode::call("nInt", args.clone()), s);
					return Ok(match value {
						Err(e) if e.code() == 180 => return Err(e),
						Ok(v @ (MathNode::Number(_) | MathNode::Prefix { .. }))
							if s.calculation != CalculationMode::Exact =>
						{
							v
						}
						_ => held,
					});
				}
				Ok(held)
			}
			_ => Ok(n),
		}
	}
}

/// expand(1/3,x) is 1/3: the engine wants an expression with the variable in it.
pub(super) fn constant_expansions(n: &MathNode) -> MathNode {
	let n = map_children(n, |c| Ok(constant_expansions(c))).unwrap_or_else(|_| n.clone());
	let MathNode::Call { name, args } = &n else { return n };
	let [f, MathNode::Symbol(_), ..] = args.as_slice() else {
		return n;
	};
	if !free_names(f).is_empty()
		|| holds(f, &|c| {
			matches!(c, MathNode::Call { .. } | MathNode::List(_) | MathNode::Matrix(_))
		}) {
		return n;
	}
	match name.to_lowercase().as_str() {
		"expand" | "propfrac" | "taylor" | "series" => f.clone(),
		"polycoeffs" => MathNode::List(vec![f.clone()]),
		_ => n,
	}
}
