//! solve() and its relatives where the engine alone is not enough: equations with decimals, polynomials whose roots
//! have no short form, and equations solved factor by factor, as TI does.

use super::*;

impl GiacCas {
	/// An equation with a decimal, or any equation in Approximate mode: solved with each decimal as a fraction, then
	/// the values become decimals. The engine's own approximate search loses roots and keeps values outside the
	/// domain. `None` for another command, a search from a guess, or an equation without an exact answer.
	pub(super) fn solve_in_decimals(
		&mut self,
		cmd: &str,
		n: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		if !["solve", "zeros", "csolve", "czeros", "polyroots", "cpolyroots"].contains(&cmd)
			|| s.calculation == CalculationMode::Exact
			|| (s.calculation == CalculationMode::Auto && !contains_float(n))
		{
			return Ok(None);
		}
		if let MathNode::Call { args, .. } = n
			&& let Some(vars) = args.get(1)
			&& (is_equation(vars) || matches!(vars, MathNode::List(l) if l.iter().any(is_equation)))
		{
			return Ok(None);
		}
		let Some(exact) = fractions(n) else { return Ok(None) };
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		match self.symbolic(&exact, &auto) {
			Ok(r) => self.decimals(&r, s).map(Some),
			Err(e) if e.code() == 180 => Err(e),
			Err(_) => Ok(None),
		}
	}

	/// `n` with the values in its relations, lists and conditions as decimals.
	fn decimals(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		match n {
			MathNode::Symbol(_) | MathNode::Constant(_) => Ok(n.clone()),
			MathNode::List(_) | MathNode::Matrix(_) => map_children(n, |c| self.decimals(c, s)),
			MathNode::Call { name, .. } if name == "piecewise" => map_children(n, |c| self.decimals(c, s)),
			MathNode::Binary {
				op:
					BinaryOp::And
					| BinaryOp::Or
					| BinaryOp::Eq
					| BinaryOp::Ne
					| BinaryOp::Lt
					| BinaryOp::Le
					| BinaryOp::Gt
					| BinaryOp::Ge,
				..
			} => map_children(n, |c| self.decimals(c, s)),
			value => {
				let mut approx = *s;
				approx.calculation = CalculationMode::Approximate;
				match evaluate(value, &nspire_math::eval::NoEnvironment, &approx) {
					Ok(v) => Ok(v.to_node()),
					Err(_) => self
						.engine_answer(&MathNode::call("approx", vec![value.clone()]), s)
						.map(|v| plain_powers(&v)),
				}
			}
		}
	}

	/// The answer `whole` of `cmd` for the polynomial `f`, unless a root is missing, double or wrong in it: then the
	/// roots of each factor, as decimals where they have no short form.
	pub(super) fn all_roots(
		&mut self,
		cmd: &str,
		f: &MathNode,
		x: &MathNode,
		whole: Result<MathNode, CasError>,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		// An equation that holds for every value has no list of roots.
		match &whole {
			Err(e) if e.code() == 180 => return whole,
			Ok(MathNode::Constant(Constant::True)) => return whole,
			Ok(MathNode::List(l)) if l.first() == Some(x) => return whole,
			_ => {}
		}
		let complex = cmd.starts_with('c');
		let list = MathNode::call(
			if complex { "cPolyRoots" } else { "polyRoots" },
			vec![f.clone(), x.clone()],
		);
		let Ok(MathNode::List(mut roots)) = self.engine_answer(&list, s) else {
			return whole;
		};
		roots.dedup();
		if let Ok(r) = &whole {
			let mut found = Vec::new();
			match r {
				MathNode::List(items) => found.clone_from(items),
				r => split_or(r, &mut found),
			}
			found.retain(|a| *a != MathNode::Constant(Constant::False));
			for a in &mut found {
				if let MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} = a
					&& lhs.as_ref() == x
				{
					*a = rhs.as_ref().clone();
				}
			}
			let same = |(a, b): (&MathNode, &MathNode)| match (value_of(a, s), value_of(b, s)) {
				(Some(a), Some(b)) => (a - b).abs() <= 1e-6 * (1.0 + b.abs()),
				(a, b) => complex && a.is_none() && b.is_none(),
			};
			let mut different = found.clone();
			different.dedup();
			if found.len() == roots.len() && different.len() == roots.len() {
				let by_value = |l: &mut Vec<MathNode>| {
					l.sort_by(|a, b| {
						let k = |n| value_of(n, s).unwrap_or(f64::NEG_INFINITY);
						k(a).total_cmp(&k(b))
					});
				};
				let mut expected = roots.clone();
				by_value(&mut found);
				by_value(&mut expected);
				if found.iter().zip(&expected).all(same) {
					return whole;
				}
			}
		}
		if cmd.ends_with("zeros") {
			return Ok(MathNode::List(roots));
		}
		Ok(roots
			.into_iter()
			.map(|r| MathNode::binary(BinaryOp::Eq, x.clone(), r))
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or(MathNode::Constant(Constant::False)))
	}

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
		let polynomial = high_polynomial(eq, v).is_some();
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
			} else if !single || (!polynomial && high_polynomial(&f, v).is_some()) {
				self.symbolic(&MathNode::call("solve", vec![zero(f), x.clone()]), s)?
			} else if polynomial && cmd == "zeros" {
				return Ok(Some(MathNode::call(cmd, vec![eq.clone(), x.clone()])));
			} else if polynomial || s.calculation == CalculationMode::Exact {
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

/// The solutions of a system in which an unknown stays free: `y=y` becomes a constant, as TI has it (x=3-@c1 and
/// y=@c1; {3-@c1,@c1} from linSolve).
pub(super) fn free_unknowns(result: MathNode, unknowns: &[MathNode]) -> MathNode {
	let unknowns = match unknowns {
		[MathNode::List(l)] => l.as_slice(),
		l if l.len() > 1 => l,
		_ => return result,
	};
	// A guess stands with its unknown: {x,y=1}.
	let name = |u: &MathNode| match u {
		MathNode::Symbol(v) => Some(v.clone()),
		MathNode::Binary { lhs, .. } => match lhs.as_ref() {
			MathNode::Symbol(v) => Some(v.clone()),
			_ => None,
		},
		_ => None,
	};
	let names: Vec<String> = unknowns.iter().filter_map(name).collect();
	let put = |v: MathNode, free: &[&String]| {
		free.iter().enumerate().fold(v, |v, (k, n)| {
			let c = format!("{}{}{k}", nspire_math::chars::ARB_REAL, crate::giac::back::FRESH);
			substitute(&v, n, &MathNode::Symbol(c))
		})
	};
	let is = |n: &MathNode, name: &str| matches!(n, MathNode::Symbol(v) if name_key(v) == name_key(name));
	if let MathNode::List(values) = result {
		let free: Vec<&String> = values
			.iter()
			.zip(&names)
			.filter(|(v, n)| is(v, n))
			.map(|(_, n)| n)
			.collect();
		return MathNode::List(values.into_iter().map(|v| put(v, &free)).collect());
	}
	let mut alternatives = Vec::new();
	split_or(&result, &mut alternatives);
	let mut closed = Vec::new();
	for a in alternatives {
		let mut parts = Vec::new();
		split_and(&a, &mut parts);
		let free: Vec<&String> = (names.iter())
			.filter(|n| {
				parts
					.iter()
					.any(|p| matches!(p, MathNode::Binary { op: BinaryOp::Eq, lhs, rhs } if is(lhs, n) && is(rhs, n)))
			})
			.collect();
		let part = |p: MathNode| match p {
			MathNode::Binary { op, lhs, rhs } => MathNode::binary(op, *lhs, put(*rhs, &free)),
			p => p,
		};
		closed.extend(if free.is_empty() {
			Some(a.clone())
		} else {
			parts
				.into_iter()
				.cloned()
				.map(part)
				.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
		});
	}
	closed
		.into_iter()
		.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
		.unwrap_or(result)
}

/// `n` with `u^0.5` as √(u) and `u^3.` as u^3.
fn plain_powers(n: &MathNode) -> MathNode {
	let n = map_children(n, |c| Ok(plain_powers(c))).unwrap_or_else(|_| n.clone());
	if let MathNode::Binary {
		op: BinaryOp::Pow,
		lhs,
		rhs,
	} = &n
		&& let MathNode::Number(nspire_math::Number::Float(d)) = rhs.as_ref()
	{
		let k = d.to_f64();
		if k == 0.5 {
			return MathNode::call(nspire_math::SQRT, vec![lhs.as_ref().clone()]);
		}
		if k.fract() == 0.0 && (0.0..1e9).contains(&k) {
			return MathNode::binary(BinaryOp::Pow, lhs.as_ref().clone(), MathNode::int(k as u64));
		}
	}
	n
}

/// The number `n` is, when it is real.
pub(super) fn value_of(n: &MathNode, s: &DisplaySettings) -> Option<f64> {
	let mut approx = *s;
	approx.calculation = CalculationMode::Approximate;
	match evaluate(n, &nspire_math::eval::NoEnvironment, &approx) {
		Ok(Value::Number(v)) => Some(v.to_f64()),
		_ => None,
	}
}

/// `n` with each decimal as a fraction; `None` when a decimal is too large or too small for that.
fn fractions(n: &MathNode) -> Option<MathNode> {
	map_children(n, |c| fractions(c).ok_or(CasError::ti(40)))
		.ok()
		.and_then(|n| match n {
			MathNode::Number(nspire_math::Number::Float(d)) => {
				let power = |k: i64| {
					let k = u32::try_from(k).ok().filter(|k| *k <= 60)?;
					Some(num_bigint::BigUint::from(10u32).pow(k))
				};
				let int = |v| MathNode::Number(nspire_math::Number::Integer(v));
				if d.exponent >= 0 {
					return Some(int(d.digits * power(d.exponent)?));
				}
				let ten = power(-d.exponent)?;
				let r = num_rational::Ratio::new(d.digits, ten);
				Some(if r.is_integer() {
					int(r.numer().clone())
				} else {
					MathNode::binary(BinaryOp::Div, int(r.numer().clone()), int(r.denom().clone()))
				})
			}
			n => Some(n),
		})
}

/// The left side minus the right side of an equation in `x`, or an expression, when it is a polynomial of degree 3
/// or more as typed.
pub(super) fn high_polynomial(eq: &MathNode, x: &str) -> Option<MathNode> {
	fn degree(n: &MathNode, x: &str) -> u64 {
		match n {
			MathNode::Symbol(s) => u64::from(name_key(s) == name_key(x)),
			MathNode::Binary { op, lhs, rhs } => match (op, rhs.as_ref()) {
				(BinaryOp::Mul, _) => degree(lhs, x).saturating_add(degree(rhs, x)),
				(BinaryOp::Pow, MathNode::Number(nspire_math::Number::Integer(k))) => {
					degree(lhs, x).saturating_mul(k.to_string().parse().unwrap_or(u64::MAX))
				}
				_ => degree(lhs, x).max(degree(rhs, x)),
			},
			MathNode::Prefix { arg, .. } => degree(arg, x),
			_ => 0,
		}
	}
	if !is_polynomial_equation(eq, x) || degree(eq, x) < 3 {
		return None;
	}
	Some(match eq {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if **rhs == MathNode::int(0) => lhs.as_ref().clone(),
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
		f => f.clone(),
	})
}

fn is_polynomial_equation(eq: &MathNode, x: &str) -> bool {
	match eq {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => is_polynomial(lhs, x) && is_polynomial(rhs, x),
		f => is_polynomial(f, x),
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
