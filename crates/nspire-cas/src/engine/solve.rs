//! solve() and zeros() of one variable where the engine has no exact answer: factor by factor, as TI does.

use super::*;

impl GiacCas {
	/// The alternatives of each factor of the equation in its order: `x>0` for sign(x)−1, `a=0` for a factor without
	/// `x`, and in Exact mode the equation itself where nothing solves it (`ℯ^x+x=0 or x=a`). zeros() keeps the values
	/// of `x`. `None` when a factor has no answer.
	pub(super) fn solve_factors(
		&mut self,
		cmd: &str,
		eq: &MathNode,
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let f = match eq {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
			other if cmd == "zeros" => other.clone(),
			_ => return Ok(None),
		};
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let factored = self.symbolic(&MathNode::call("factor", vec![f]), s)?;
		let mut factors = Vec::new();
		quotient_factors(&factored, false, &mut factors);
		factors.retain(|(below, f)| !below && !free_names(f).is_empty());
		let single = factors.len() == 1;
		let zero = |f: MathNode| MathNode::binary(BinaryOp::Eq, f, MathNode::int(0));
		let (mut found, mut free) = (Vec::new(), Vec::new());
		for (_, f) in factors {
			if !free_names(&f).contains(&name_key(v)) {
				free.push(zero(f));
				continue;
			}
			let r = if let Some((u, op)) = sign_factor(&f) {
				let bound = MathNode::binary(op, u, MathNode::int(0));
				self.symbolic(&MathNode::call("solve", vec![bound, x.clone()]), s)?
			} else if !single {
				self.symbolic(&MathNode::call("solve", vec![zero(f), x.clone()]), s)?
			} else if s.calculation == CalculationMode::Exact {
				zero(f)
			} else {
				return Ok(None);
			};
			split_or(&r, &mut found);
		}
		found.extend(free);
		found.retain(|a| *a != MathNode::Constant(Constant::False));
		// A factor that stays an equation leads: ℯ^x+x=0 or x=a.
		found.sort_by_key(|a| !matches!(a, MathNode::Binary { op: BinaryOp::Eq, lhs, rhs } if **lhs != *x && free_names(lhs).contains(&name_key(v)) && **rhs == MathNode::int(0)));
		if cmd == "zeros" {
			let value = |a: MathNode| match a {
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} if *lhs == *x => Some(*rhs),
				_ => None,
			};
			return Ok(Some(MathNode::List(found.into_iter().filter_map(value).collect())));
		}
		Ok(Some(
			found
				.into_iter()
				.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.unwrap_or(MathNode::Constant(Constant::False)),
		))
	}
}

/// `sign(u)−1` is zero for u>0, `sign(u)+1` for u<0.
fn sign_factor(f: &MathNode) -> Option<(MathNode, BinaryOp)> {
	let MathNode::Binary { op, lhs, rhs } = f else {
		return None;
	};
	let MathNode::Call { name, args } = lhs.as_ref() else {
		return None;
	};
	if name != "sign" || args.len() != 1 || **rhs != MathNode::int(1) {
		return None;
	}
	match op {
		BinaryOp::Sub => Some((args[0].clone(), BinaryOp::Gt)),
		BinaryOp::Add => Some((args[0].clone(), BinaryOp::Lt)),
		_ => None,
	}
}
