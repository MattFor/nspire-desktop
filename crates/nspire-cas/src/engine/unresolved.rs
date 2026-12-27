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
		if let MathNode::Call { name, args } = n
			&& name.eq_ignore_ascii_case("simult")
			&& let Some(matrix) = args.first()
			&& self
				.engine_answer_unchecked(&MathNode::call("det", vec![matrix.clone()]), s)
				.is_ok_and(|d| self.number(&d, s) == Some(0.0))
		{
			return Err(CasError::ti(890));
		}
		// A size that is not a number: `identity(x)`, `newMat({1},2)`.
		if error.code() != 180
			&& matches!(n, MathNode::Call { name, .. } if ["identity", "newmat"].contains(&name.to_lowercase().as_str()))
		{
			return Err(CasError::ti(210));
		}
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

	/// Whether the answer `r` is made of the ∞ and undef that the engine gives for the inverse of a singular matrix
	/// with decimals: `[[1.,2][2,4]]^(−1)`.
	pub(super) fn inverts_a_singular_matrix(&self, n: &MathNode, r: &MathNode) -> bool {
		let lost = |c: &MathNode| {
			holds(c, &|c| {
				matches!(c, MathNode::Constant(Constant::Infinity | Constant::Undef))
			})
		};
		matches!(r, MathNode::Matrix(rows) if rows.iter().flatten().any(lost)) && !lost(n) && self.inverts(n)
	}

	fn inverts(&self, n: &MathNode) -> bool {
		let matrix = |n: &MathNode| match n {
			MathNode::Symbol(v) => matches!(self.find(v), Some(Definition::Value(MathNode::Matrix(_)))),
			n => matches!(n, MathNode::Matrix(_)),
		};
		match n {
			MathNode::Binary { op, lhs, rhs } => {
				let negative = |n: &MathNode| matches!(n, MathNode::Prefix { op: PrefixOp::Neg, .. });
				*op == BinaryOp::Pow && matrix(lhs) && negative(rhs) || self.inverts(lhs) || self.inverts(rhs)
			}
			MathNode::Prefix { arg, .. } => self.inverts(arg),
			_ => false,
		}
	}

	/// The solutions `r` of `n` with each decimal one worked out: ℯ^(0.158594−2) is a number, and a root that the
	/// search ends at 2.6ᴇ−27 is 0.
	pub(super) fn with_plain_numbers(&self, n: &MathNode, r: MathNode, s: &DisplaySettings) -> MathNode {
		let MathNode::Call { name, args } = n else { return r };
		let [entry, x @ MathNode::Symbol(v)] = args.as_slice() else {
			return r;
		};
		if !matches!(name.to_lowercase().as_str(), "solve" | "zeros") || !contains_float(&r) {
			return r;
		}
		let side = match entry {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
			other => other.clone(),
		};
		let env = self.env();
		let curve = nspire_math::eval::compile(&side, v, &env, s.angle).ok();
		// 3.5ᴇ−12 is a root beside 0 when the values between them are not as small.
		let is_zero = |t: f64| {
			curve.as_ref().is_some_and(|f| {
				let [start, half, end] = [0.0, 0.5 * t, t].map(|t| f.eval(t).abs());
				t.abs() < 1e-9 && start == 0.0 && end >= 1e-3 * half
			})
		};
		// 7.1999999999998° comes from radians, and 7.2 solves the equation. A double root has 8 digits.
		let short = |t: f64| {
			let solves = |t: &f64| curve.as_ref().is_some_and(|f| f.eval(*t).abs() < 1e-15);
			let rounded = [7, 11].map(|digits| format!("{t:.digits$e}").parse().unwrap_or(t));
			(rounded.into_iter()).find(|r| s.angle != AngleMode::Radian && *r != t && solves(r))
		};
		let plain = |at: &MathNode| match self.number(at, s) {
			Some(value) if contains_float(at) && is_zero(value) => commands::float(0.0),
			Some(value) if contains_float(at) && short(value).is_some() => {
				commands::float(short(value).unwrap_or(value))
			}
			Some(value) if contains_float(at) && !matches!(at, MathNode::Number(_) | MathNode::Prefix { .. }) => {
				commands::float(value)
			}
			_ => at.clone(),
		};
		if let MathNode::List(items) = &r {
			return MathNode::List(items.iter().map(plain).collect());
		}
		let mut alts = Vec::new();
		split_or(&r, &mut alts);
		let alts = alts.into_iter().map(|a| match periodic::equal_to(a.clone(), x) {
			Some(at) => MathNode::binary(BinaryOp::Eq, x.clone(), plain(&at)),
			None => a,
		});
		alts.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b)).unwrap_or(r)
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
			Ok(slope) if derivative => return Ok(slope),
			Ok(value) if contains_float(&value) && s.calculation != CalculationMode::Exact => return Ok(value),
			Ok(typed) if typed == n || contains_float(&typed) => {
				return Ok(MathNode::call(
					&format!("{}{HELD}", nspire_math::INTEGRAL),
					args.clone(),
				));
			}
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
				if let Some(value) = self.over_odd_roots(f, &args[1], a, b, s)? {
					return Ok(value);
				}
				if let (Some(lo), Some(hi)) = (self.number(a, s), self.number(b, s)) {
					let env = self.env();
					let real = nspire_math::eval::compile(f, x, &env, s.angle).is_ok_and(|g| {
						let (lo, hi) = (lo.clamp(-1e3, 1e3), hi.clamp(-1e3, 1e3));
						(1..64).all(|k| !g.eval(lo + (hi - lo) * f64::from(k) / 64.0).is_nan())
					});
					if !real {
						// The slope of a function that is not known: ∫(d(f(x),x),x,0,2).
						let slope = |c: &MathNode| matches!(c, MathNode::Call { name, .. } if name.trim_end_matches(HELD) == nspire_math::DERIVATIVE);
						return Ok(if holds(f, &slope) { held } else { n });
					}
					let sum = MathNode::call("nInt", args.clone());
					// nInt itself then asks for the exact integral, which is this one.
					if matches!(evaluate(&sum, &self.env(), s), Ok(Value::Undef)) {
						return Ok(held);
					}
					let value = self.expression(&sum, s);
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
