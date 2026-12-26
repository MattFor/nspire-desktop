//! Relations that hold for every value of their names, or for none: x=x+1 is false, (x+1)^2=x^2+2*x+1 is true.

use super::*;

impl GiacCas {
	/// The truth of the relation `r` when its sides differ by the same number everywhere; `None` for another one.
	pub(super) fn always(&mut self, r: &MathNode, s: &DisplaySettings) -> Result<Option<bool>, CasError> {
		let MathNode::Binary { op, lhs, rhs } = r else {
			return Ok(None);
		};
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		if !is_comparison(r) || free_names(r).is_empty() || !same_distance(lhs, rhs, &auto) {
			return Ok(None);
		}
		let difference = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
		let simplify = format!("{}simplify", crate::giac::translate::INTERNAL);
		let d = match self.engine_answer_unchecked(&MathNode::call(&simplify, vec![difference]), &auto) {
			Err(e) if e.code() == 180 => return Err(e),
			Err(_) => return Ok(None),
			Ok(d) => d,
		};
		let Some(d) = value_of(&d, &auto).filter(|_| free_names(&d).is_empty()) else {
			return Ok(None);
		};
		let d = if d.abs() < 1e-12 { 0.0 } else { d };
		Ok(Some(match op {
			BinaryOp::Eq => d == 0.0,
			BinaryOp::Ne => d != 0.0,
			BinaryOp::Lt => d < 0.0,
			BinaryOp::Le => d <= 0.0,
			BinaryOp::Gt => d > 0.0,
			_ => d >= 0.0,
		}))
	}
}

impl GiacCas {
	/// `solve` without the parts that hold for every value or for none: x=x and y>0 is y>0. `None` where each part says
	/// something of its names.
	pub(super) fn without_identities(
		&mut self,
		cmd: &str,
		args: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let ("solve" | "csolve", [what, unknown]) = (cmd, args) else {
			return Ok(None);
		};
		if matches!(what, MathNode::Constant(Constant::True | Constant::False)) {
			return Ok(Some(what.clone()));
		}
		let mut parts = Vec::new();
		let op = match what {
			MathNode::Binary { op: BinaryOp::And, .. } => {
				let mut all = Vec::new();
				split_and(what, &mut all);
				parts.extend(all.into_iter().cloned());
				BinaryOp::And
			}
			MathNode::Binary { op: BinaryOp::Or, .. } => {
				split_or(what, &mut parts);
				BinaryOp::Or
			}
			_ => return Ok(None),
		};
		let and = op == BinaryOp::And;
		let all = parts.len();
		let mut left = Vec::new();
		for p in parts {
			match self.sure(&p, s)? {
				Some(holds) if holds == and => {}
				Some(holds) => return Ok(Some(truth_node(holds))),
				None => left.push(p),
			}
		}
		if left.len() == all {
			return Ok(None);
		}
		let Some(left) = left.into_iter().reduce(|a, b| MathNode::binary(op, a, b)) else {
			return Ok(Some(truth_node(and)));
		};
		let unknowns = free_names(unknown);
		if free_names(&left).iter().any(|k| unknowns.contains(k)) {
			return self
				.symbolic(&MathNode::call(cmd, vec![left, unknown.clone()]), s)
				.map(Some);
		}
		self.expression(&left, s).map(Some)
	}

	fn sure(&mut self, p: &MathNode, s: &DisplaySettings) -> Result<Option<bool>, CasError> {
		Ok(match p {
			MathNode::Constant(Constant::True) => Some(true),
			MathNode::Constant(Constant::False) => Some(false),
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} if lhs == rhs => Some(true),
			p => self.always(p, s)?,
		})
	}
}

pub(super) fn truth_node(holds: bool) -> MathNode {
	MathNode::Constant(if holds { Constant::True } else { Constant::False })
}

/// Whether two expressions are as far from each other for each of a few values of their names.
fn same_distance(lhs: &MathNode, rhs: &MathNode, s: &DisplaySettings) -> bool {
	let mut names = free_names(lhs);
	names.extend(free_names(rhs));
	names.sort_unstable();
	names.dedup();
	let mut found = Vec::new();
	for start in [0.731, 1.377, -0.613] {
		let at = |side: &MathNode| {
			let side = names.iter().zip(0u8..).fold(side.clone(), |n, (name, i)| {
				substitute(&n, name, &commands::float(start * (1.0 + 0.37 * f64::from(i))))
			});
			value_of(&side, s)
		};
		match (at(lhs), at(rhs)) {
			(Some(a), Some(b)) => found.push(a - b),
			(None, None) => {}
			// ln(x^2) has a value where 2*ln(x) has none.
			_ => return false,
		}
	}
	// 0.99999999999999*y is not y.
	let near = if contains_float(lhs) || contains_float(rhs) {
		2e-15
	} else {
		1e-9
	};
	// f(x)+1>f(x) of an undefined f has no value anywhere.
	(found.len() > 1 || found.is_empty())
		&& found
			.iter()
			.all(|v| (v - found[0]).abs() <= near * (1.0 + found[0].abs()))
}
