//! Limits from both sides, where the engine only knows the one-sided ones, and derivatives of functions without a
//! definition, which it takes for zero unless they stand as f(x).

use super::calculus::{holds, is_integral};
use super::*;

/// A function without a definition, by the name under which the engine sees it: its variable and what it stands for.
type Alias = (String, String, MathNode);

impl GiacCas {
	/// `n` with each limit whose sides differ, or that oscillates, as undef.
	pub(super) fn checked_limits(
		&mut self,
		n: &MathNode,
		s: &DisplaySettings,
		root: bool,
	) -> Result<MathNode, CasError> {
		let limit = |n: &MathNode| matches!(n, MathNode::Call { name, .. } if matches!(name.to_lowercase().as_str(), "limit" | "lim"));
		if matches!(n, MathNode::Binary { op: BinaryOp::With, .. }) || !holds(n, &limit) {
			return Ok(n.clone());
		}
		let n = map_children(n, |c| self.checked_limits(c, s, false))?;
		let MathNode::Call { name, args } = &n else {
			return Ok(n);
		};
		if !limit(&n) || !(3..=4).contains(&args.len()) {
			return Ok(n);
		}
		let undef = MathNode::Constant(Constant::Undef);
		// limit(f(x),x,0) of an f without a definition is not f(0).
		if holds(&args[0], &|c| self.undefined_call(c, s)) {
			return Ok(MathNode::call(&format!("limit{HELD}"), args.clone()));
		}
		if self.nowhere_real(args, s) {
			return Err(CasError::ti(800));
		}
		if args.len() == 3 && self.sides_differ(&args[0], &args[1], &args[2], s) {
			// Steep but continuous, as tan⁻¹(1000000*x), has one value on both sides.
			return match (
				self.one_sided(name, args, false, s),
				self.one_sided(name, args, true, s),
			) {
				(Err(e), _) | (_, Err(e)) if e.code() == 180 => Err(e),
				(Ok(l), Ok(r)) if l == r => Ok(l),
				_ => Ok(undef),
			};
		}
		let oscillates = |e: &CasError| matches!(e, CasError::Unsupported(what) if what.ends_with("bounded_function"));
		let error = match self.engine_answer_unchecked(&n, s) {
			// The answer is not asked for twice at the root.
			Ok(r) if !root => return Ok(r),
			Ok(_) => return Ok(n),
			Err(e) if e.code() == 180 => return Err(e),
			Err(e) => e,
		};
		if oscillates(&error) {
			return Ok(undef);
		}
		// limit(tan(x),x,∞)
		if let (Some(_), MathNode::Symbol(x)) = (sums::infinite(&args[2]), &args[1])
			&& self.period(&args[0], x, s).is_some()
		{
			return Ok(undef);
		}
		// limit((f(x+h)-f(x))/h,h,0) stays as typed.
		if self.of_other_names(&args[0], &args[1], s) {
			return Ok(MathNode::call(&format!("limit{HELD}"), args.clone()));
		}
		if args.len() == 4 || error.code() == 800 {
			return Ok(n);
		}
		Ok(
			match (
				self.one_sided(name, args, false, s),
				self.one_sided(name, args, true, s),
			) {
				(Ok(l), Ok(r)) if l == r => l,
				(Ok(_), Ok(_)) => undef,
				(Err(e), _) | (_, Err(e)) if e.code() == 180 => return Err(e),
				(l, r) if [&l, &r].iter().any(|e| e.as_ref().is_err_and(oscillates)) => undef,
				_ => n,
			},
		)
	}

	/// Whether a limit from one side runs where its function has no real value: limit(ln(x),x,0,−1).
	fn nowhere_real(&self, args: &[MathNode], s: &DisplaySettings) -> bool {
		let [f, MathNode::Symbol(x), at, side] = args else {
			return false;
		};
		let (Some(at), Some(side)) = (self.number(at, s).filter(|a| a.is_finite()), self.number(side, s)) else {
			return false;
		};
		let env = Env { vars: &self.vars };
		s.complex == ComplexFormat::Real
			&& side != 0.0
			&& nspire_math::eval::compile(f, x, &env, s.angle)
				.is_ok_and(|g| (1..7).all(|k| g.eval(at + side.signum() * 10f64.powi(-k) * at.abs().max(1.0)).is_nan()))
	}

	fn one_sided(
		&mut self,
		name: &str,
		args: &[MathNode],
		right: bool,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let one = MathNode::int(1);
		let mut args = args.to_vec();
		args.push(if right { one } else { MathNode::negate(one) });
		self.engine_answer_unchecked(&MathNode::call(name, args), s)
	}

	fn of_other_names(&self, f: &MathNode, x: &MathNode, s: &DisplaySettings) -> bool {
		let MathNode::Symbol(x) = x else { return false };
		free_names(f).iter().any(|v| *v != name_key(x)) || holds(f, &|c| self.undefined_call(c, s))
	}

	/// Whether `f` goes to different numbers on the two sides of a number.
	fn sides_differ(&self, f: &MathNode, x: &MathNode, at: &MathNode, s: &DisplaySettings) -> bool {
		let (MathNode::Symbol(x), Some(at)) = (x, self.number(at, s).filter(|a| a.is_finite())) else {
			return false;
		};
		let env = self.env();
		let Ok(g) = nspire_math::eval::compile(f, x, &env, s.angle) else {
			return false;
		};
		let scale = at.abs().max(1.0);
		let near = |side: f64| [1e-3, 1e-4].map(|d| g.eval(at + side * d * scale));
		let ([l1, l2], [r1, r2]) = (near(-1.0), near(1.0));
		[l1, l2, r1, r2].iter().all(|v| v.is_finite())
			&& (l2 - r2).abs() > 20.0 * ((l1 - l2).abs() + (r1 - r2).abs()) + 1e-9
	}

	/// Whether `n` calls a function that is neither TI's nor defined.
	pub(super) fn undefined_call(&self, n: &MathNode, s: &DisplaySettings) -> bool {
		matches!(n, MathNode::Call { name, args } if self.find(name).is_none()
			&& Translator::new(s)
				.call(name, args)
				.is_ok_and(|g| g.starts_with(crate::giac::translate::PREFIX)))
	}

	/// The answer to an entry with a derivative of `f(x^2)`, `f(x,y)` and the like: the engine gets `F(x)` for each.
	pub(super) fn with_unknown_functions(
		&mut self,
		n: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		if !holds(n, &|c| derivative_of(c).is_some()) || !holds(n, &|c| self.undefined_call(c, s)) {
			return Ok(None);
		}
		// d(f(x),x)|x=1 is a number that has no name but this one.
		if let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = n
		{
			let mut conds = Vec::new();
			split_and(rhs, &mut conds);
			let given = |x: &str| {
				conds.iter().any(|c| {
					matches!(c, MathNode::Binary { op: BinaryOp::Eq, lhs, .. }
						if matches!(lhs.as_ref(), MathNode::Symbol(v) if name_key(v) == name_key(x)))
				})
			};
			let value = self.engine_answer(lhs, s)?;
			return Ok(holds(&value, &|c| {
				derivative_of(c).is_some_and(|(body, x)| given(x) && holds(body, &|c| self.undefined_call(c, s)))
			})
			.then(|| MathNode::binary(BinaryOp::With, value, rhs.as_ref().clone())));
		}
		let mut aliases = Vec::new();
		let named = self.aliased(n, s, &mut aliases);
		if aliases.is_empty() {
			return Ok(None);
		}
		let answer = self.engine_answer(&named, s)?;
		Ok(Some(unaliased(&answer, &aliases)))
	}

	fn aliased(&self, n: &MathNode, s: &DisplaySettings, aliases: &mut Vec<Alias>) -> MathNode {
		let n = map_children(n, |c| Ok(self.aliased(c, s, aliases))).unwrap_or_else(|_| n.clone());
		let (Some((body, x)), MathNode::Call { name, args }) = (derivative_of(&n), &n) else {
			return n;
		};
		let mut args = args.clone();
		args[0] = self.with_aliases(body, x, s, aliases);
		MathNode::call(name, args)
	}

	fn with_aliases(&self, n: &MathNode, x: &str, s: &DisplaySettings, aliases: &mut Vec<Alias>) -> MathNode {
		let of_x = |n: &MathNode| holds(n, &|c| matches!(c, MathNode::Symbol(v) if name_key(v) == name_key(x)));
		let unknown = |c: &MathNode| self.undefined_call(c, s) && of_x(c);
		if let MathNode::Call { args, .. } = n {
			let plain = matches!(args.as_slice(), [MathNode::Symbol(v)] if name_key(v) == name_key(x));
			let other_variable = matches!(args.get(1), Some(MathNode::Symbol(v)) if name_key(v) != name_key(x))
				&& (binder(n) || derivative_of(n).is_some());
			if unknown(n) && !plain || other_variable && holds(n, &unknown) {
				let known = aliases
					.iter()
					.find(|(_, v, what)| name_key(v) == name_key(x) && what == n);
				let name = known.map_or_else(|| format!("{HELD}{}", aliases.len()), |(name, ..)| name.clone());
				if known.is_none() {
					aliases.push((name.clone(), x.to_owned(), n.clone()));
				}
				return MathNode::call(&name, vec![MathNode::sym(x)]);
			}
		}
		map_children(n, |c| Ok(self.with_aliases(c, x, s, aliases))).unwrap_or_else(|_| n.clone())
	}
}

fn unaliased(n: &MathNode, aliases: &[Alias]) -> MathNode {
	let n = map_children(n, |c| Ok(unaliased(c, aliases))).unwrap_or_else(|_| n.clone());
	if let MathNode::Call { name, args } = &n
		&& let Some((_, x, what)) = aliases.iter().find(|(alias, ..)| alias == name)
		&& let [arg] = args.as_slice()
	{
		// What stands for itself may hold others.
		return unaliased(&substitute(what, x, arg), aliases);
	}
	n
}

/// The body and the variable of a derivative.
fn derivative_of(n: &MathNode) -> Option<(&MathNode, &str)> {
	match n {
		MathNode::Call { name, args }
			if name == nspire_math::DERIVATIVE || matches!(name.to_lowercase().as_str(), "derivative" | "d") =>
		{
			match args.as_slice() {
				[body, MathNode::Symbol(x), ..] => Some((body, x)),
				_ => None,
			}
		}
		_ => None,
	}
}

/// Whether the second argument is a variable of the call alone.
fn binder(n: &MathNode) -> bool {
	matches!(n, MathNode::Call { name, .. } if is_integral(name) || sums::sum_or_product(name.trim_end_matches(HELD)).is_some()
		|| matches!(name.to_lowercase().as_str(), "limit" | "lim"))
}
