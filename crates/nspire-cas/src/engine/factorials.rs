//! Equations with a factorial of the unknown. TI gives the whole numbers that fulfil them: `solve(n!=24,n)` is `n=4.`

use super::calculus::holds;
use super::*;

impl GiacCas {
	/// The answer of `solve` or `zeros`; `None` when no factorial of `x` is left in the equation.
	pub(super) fn factorial_roots(
		&mut self,
		solve: bool,
		eq: &MathNode,
		x: &str,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let of_x = |n: &MathNode| holds_factorial(n, x);
		if !of_x(eq) {
			return Ok(None);
		}
		let typed = MathNode::call(
			if solve { "solve" } else { "zeros" },
			vec![eq.clone(), MathNode::sym(x)],
		);
		let left = match eq {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} if solve => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
			MathNode::Binary { .. } | MathNode::Postfix { .. } if !solve => eq.clone(),
			MathNode::Binary { op, .. } if is_relation(*op) => return Ok(Some(eq.clone())),
			_ => return Ok(Some(typed)),
		};
		let left = self.expression(&left, s)?;
		if !of_x(&left) {
			return Ok(None);
		}
		let mut roots = Vec::new();
		// shortcut: only roots from -60 to 170 (171! is no decimal), look further if an equation needs it.
		let alone = free_names(&left).iter().all(|n| *n == name_key(x));
		for k in if alone { -60i64..=170 } else { -5..=30 } {
			let at = crate::commands::integer(k);
			let value = substitute(&left, x, &at);
			let env = self.env();
			let value = match evaluate(&value, &env, s) {
				Ok(v) => v.to_node(),
				Err(_) if alone => continue,
				Err(_) => self
					.expression(&value, s)
					.unwrap_or(MathNode::Constant(Constant::Undef)),
			};
			if number_text(&value) == Some(0.0) {
				roots.push(crate::commands::float(k as f64));
			}
		}
		Ok(Some(if !solve {
			MathNode::List(roots)
		} else {
			let equal = |r| MathNode::binary(BinaryOp::Eq, MathNode::sym(x), r);
			roots
				.into_iter()
				.map(equal)
				.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.unwrap_or_else(|| eq.clone())
		}))
	}
}

/// Whether a factorial of `x` is part of `n`.
pub(crate) fn holds_factorial(n: &MathNode, x: &str) -> bool {
	holds(
		n,
		&|c| matches!(c, MathNode::Postfix { op: PostfixOp::Factorial, arg } if free_names(arg).contains(&name_key(x))),
	)
}

/// The value of a plain number.
fn number_text(n: &MathNode) -> Option<f64> {
	match n {
		MathNode::Number(nspire_math::Number::Integer(v)) => v.to_string().parse().ok(),
		MathNode::Number(nspire_math::Number::Float(d)) => Some(d.to_f64()),
		_ => None,
	}
}
