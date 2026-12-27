//! Limits from both sides, where the engine only knows the one-sided ones, and derivatives of functions without a
//! definition, which it takes for zero unless they stand as f(x).

use super::calculus::{DEPTH, holds, is_integral};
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
		if holds(&args[0], &sums::is_held) {
			return self.limit_of_sums(args, s);
		}
		// limit(f(x),x,0) of an f without a definition is not f(0).
		if holds(&args[0], &|c| self.undefined_call(c, s)) {
			return Ok(held_limit(args));
		}
		// The engine does not know limit(normPdf(x,0,1),x,∞).
		let known = |c: &MathNode| matches!(c, MathNode::Call { name, args } if crate::realfn::real(&name.to_lowercase(), args.len()).is_some());
		if sums::infinite(&args[2]).is_some() && holds(&self.with_definitions(&args[0], DEPTH), &known) {
			return Ok(held_limit(args));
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
		// limit(tan(x),x,∞) and limit(tan(x)/x,x,∞)
		if let (Some(up), MathNode::Symbol(x)) = (sums::infinite(&args[2]), &args[1])
			&& (self.period(&args[0], x, s).is_some() || self.has_poles_without_end(&args[0], x, up, s))
		{
			return Ok(undef);
		}
		// limit((f(x+h)-f(x))/h,h,0) stays as typed.
		if self.of_other_names(&args[0], &args[1], s) {
			return Ok(held_limit(args));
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

	/// Whether tan, sec, cot or csc in `f` takes it from −∞ to ∞ at places as far out as one likes.
	fn has_poles_without_end(&self, f: &MathNode, x: &str, up: bool, s: &DisplaySettings) -> bool {
		let env = self.env();
		let compile = |n: &MathNode| nspire_math::eval::compile(n, x, &env, s.angle).ok();
		let Some(g) = compile(f) else { return false };
		let half = match s.angle {
			AngleMode::Radian => std::f64::consts::PI,
			AngleMode::Degree => 180.0,
			AngleMode::Gradian => 200.0,
		};
		holds(f, &|c| {
			let MathNode::Call { name, args } = c else { return false };
			let first = match name.to_lowercase().as_str() {
				"tan" | "sec" => 0.5,
				"cot" | "csc" => 0.0,
				_ => return false,
			};
			let Some(angle) = args.first().and_then(compile) else {
				return false;
			};
			let [a, b, c] = [1.0, 2.0, 3.0].map(|t| angle.eval(t));
			let rate = b - a;
			let bend = (c - b - rate).abs();
			if rate == 0.0 || bend.is_nan() || bend > 1e-9 * (a.abs() + rate.abs()) {
				return false;
			}
			[41.0, 400.0, 4001.0].iter().all(|k| {
				let turns = if up == (rate > 0.0) { k + first } else { first - k };
				let pole = 1.0 + (turns * half - a) / rate;
				let beside = |d: f64| g.eval(pole + d * half / rate.abs());
				let (left, right) = (beside(-1e-7), beside(1e-7));
				left * right < 0.0 && left.abs().min(right.abs()) > 5.0 * beside(1e-5).abs()
			})
		})
	}

	/// Whether a limit from one side runs where its function has no real value: limit(ln(x),x,0,−1).
	fn nowhere_real(&self, args: &[MathNode], s: &DisplaySettings) -> bool {
		let [f, MathNode::Symbol(x), at, side] = args else {
			return false;
		};
		let (Some(at), Some(side)) = (self.number(at, s).filter(|a| a.is_finite()), self.number(side, s)) else {
			return false;
		};
		let env = self.env();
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

	/// The limit of a sum that has no form in TI's syntax: limit(Σ(1/k^2,k,1,n),n,∞) is π²/6. The engine's answer
	/// counts where the sum goes there; without one the entry stays as typed.
	fn limit_of_sums(&mut self, args: &[MathNode], s: &DisplaySettings) -> Result<MathNode, CasError> {
		if matches!(&args[0], MathNode::List(_) | MathNode::Matrix(_)) || is_equation(&args[0]) {
			let of = |f: &MathNode| MathNode::call("limit", [std::slice::from_ref(f), &args[1..]].concat());
			return map_children(&args[0], |f| self.checked_limits(&of(f), s, false));
		}
		let plain: Vec<MathNode> = args.iter().map(sums::released).collect();
		let typed = held_limit(args);
		let answer = match self.engine_answer_unchecked(&MathNode::call("limit", plain.clone()), s) {
			Err(e) if e.code() == 180 => return Err(e),
			Err(_) => return Ok(typed),
			Ok(r) => r,
		};
		let MathNode::Symbol(x) = &plain[1] else {
			return Ok(typed);
		};
		// The engine makes a fraction of a decimal: 698741/648981 for the limit of Σ(1/(k^2+1),k,1,n).
		let mut long = 0;
		visit(&answer, &mut |n| {
			long +=
				usize::from(matches!(n, MathNode::Number(nspire_math::Number::Integer(i)) if i.to_string().len() > 4));
		});
		if long > 1 {
			return Ok(typed);
		}
		let mut letters = open_names(&MathNode::List(vec![plain[0].clone(), answer.clone()]));
		letters.retain(|v| *v != name_key(x) && self.find(v).is_none());
		let values: &[f64] = if letters.is_empty() {
			&[1.0]
		} else {
			&[0.731_058, 2.414_213, -1.370_812]
		};
		let mut seen = false;
		for value in values {
			let put = |n: &MathNode| {
				let each = |n, v: &String| substitute(&n, v, &commands::float(*value));
				letters.iter().fold(n.clone(), each)
			};
			let (f, there) = (put(&plain[0]), put(&answer));
			let (end, l) = (sums::infinite(&there), self.number(&there, s).filter(|l| l.is_finite()));
			let mut at = |n: &MathNode| self.sum_number(&substitute(&f, x, n), s);
			let goes = match sums::infinite(&plain[2]) {
				None => at(&plain[2]).map(|v| l.is_some_and(|l| (v - l).abs() <= 1e-9 * l.abs().max(1.0))),
				Some(true) => at(&MathNode::int(40)).map(|near| {
					at(&MathNode::int(400)).is_some_and(|next| match (l, end) {
						(Some(l), _) => {
							let (near, next) = ((near - l).abs(), (next - l).abs());
							next <= 1e-9 * l.abs().max(1.0) || next < 0.9 * near
						}
						(None, Some(up)) => (if up { next - near } else { near - next }) > 1e-3,
						_ => false,
					})
				}),
				Some(false) => return Ok(typed),
			};
			match goes {
				Some(false) => return Ok(typed),
				goes => seen |= goes.is_some(),
			}
		}
		Ok(if seen { answer } else { typed })
	}

	/// The number that `n` with Σ or ∏ in it is, from its terms or from the engine.
	fn sum_number(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<f64> {
		let n = sums::with_bounds(n, s);
		let number = self.number(&n, s).or_else(|| {
			let answer = self
				.engine_answer_unchecked(&MathNode::call("approx", vec![n]), s)
				.ok()?;
			self.number(&answer, s)
		});
		number.filter(|v| v.is_finite())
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
				.is_ok_and(|g| g.starts_with(crate::giac::translate::PREFIX) || g.starts_with("zc__(")))
	}

	/// Whether `n` calls a function that has no value at all: `normPdf` is unknown to the engine, but not to us.
	pub(super) fn valueless_call(&self, n: &MathNode, s: &DisplaySettings) -> bool {
		self.undefined_call(n, s) && !matches!(n, MathNode::Call { name, .. } if commands::is_own(&name.to_lowercase()))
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

/// The entry with such a derivative in it stays as typed.
pub(super) const OPEN_PLACE: &str = "a derivative at an open place";

impl GiacCas {
	/// The derivative at a place where the engine finds none: it puts 0 into x/(2*√(x))+√(x), and only the simplified
	/// 3*√(x)/2 has a value there. `None` unless the slopes from the place to its sides come to that value.
	pub(super) fn slope_at_a_place(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let MathNode::Binary {
			op: BinaryOp::With,
			lhs: whole,
			rhs: condition,
		} = n
		else {
			return Ok(None);
		};
		let (Some((f, x)), MathNode::Call { args, .. }) = (derivative_of(whole), whole.as_ref()) else {
			return Ok(None);
		};
		let to = match condition.as_ref() {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} if matches!(lhs.as_ref(), MathNode::Symbol(v) if name_key(v) == name_key(x)) => rhs.as_ref(),
			_ => return Ok(None),
		};
		let order = args.get(2).map_or(Some(1.0), |n| self.number(n, s));
		let (Some(at), Some(order @ (1.0 | 2.0))) = (self.number(to, s).filter(|v| v.is_finite()), order) else {
			return Ok(None);
		};
		let mut answer = |n: &MathNode| match self.engine_answer(n, s) {
			Err(e) if e.code() == 180 => Err(e),
			answer => Ok(answer.ok()),
		};
		let d = |f: &MathNode| MathNode::call(nspire_math::DERIVATIVE, vec![f.clone(), MathNode::sym(x)]);
		let mut f = f.clone();
		if order > 1.0 {
			let Some(first) = answer(&d(&f))? else { return Ok(None) };
			f = first;
		}
		let Some(slope) = answer(&d(&f))? else { return Ok(None) };
		let from = |side: MathNode| {
			let args = vec![slope.clone(), MathNode::sym(x), to.clone(), side];
			MathNode::call("limit", args)
		};
		let there = MathNode::binary(BinaryOp::With, slope.clone(), condition.as_ref().clone());
		// x^(1/3)+x/(3*x^(2/3)) has no value at 0, only a limit.
		let mut value = None;
		for entry in [there, from(MathNode::int(1)), from(MathNode::negate(MathNode::int(1)))] {
			value = answer(&entry)?.filter(|v| !holds(v, &|c| matches!(c, MathNode::Constant(Constant::Undef))));
			if value.is_some() {
				break;
			}
		}
		let Some(value) = value else { return Ok(None) };
		let v = self.number(&value, s).filter(|v| v.is_finite());
		Ok(v.filter(|v| self.slopes_agree(&f, x, at, Some(*v), s) == Some(true))
			.map(|_| value))
	}

	/// Whether the function of a derivative at a place has a condition or a corner in it and breaks at that place: the
	/// engine takes the slope of one side.
	pub(super) fn breaks_at_the_place(&self, n: &MathNode, s: &DisplaySettings) -> bool {
		const CORNERS: [&str; 13] = [
			"when",
			"piecewise",
			"abs",
			"sign",
			"min",
			"max",
			"floor",
			"int",
			"ceiling",
			"ipart",
			"fpart",
			"round",
			"mod",
		];
		let Some((f, x, to)) = slope_asked(n) else {
			return false;
		};
		let f = self.along(f, x);
		let Some(at) = self.number(to, s).filter(|at| at.is_finite()) else {
			return false;
		};
		// Of a derivative in a derivative, the inner function breaks.
		let mut asked = vec![&f];
		while let Some((inner, _)) = asked.last().and_then(|f| derivative_of(f)) {
			asked.push(inner);
		}
		asked.into_iter().any(|f| {
			holds(
				f,
				&|c| matches!(c, MathNode::Call { name, .. } if CORNERS.contains(&name.to_lowercase().as_str())),
			) && self.can_break(f, x, at, s)
				&& self.slopes_agree(f, x, at, None, s) == Some(false)
		})
	}

	/// Whether something in `f` changes at the place: abs(x+50) does not at 0.
	fn can_break(&self, f: &MathNode, x: &str, at: f64, s: &DisplaySettings) -> bool {
		let zero = |u: &MathNode| {
			let there = |n: &MathNode| Some(nspire_math::eval::compile(n, x, &self.env(), s.angle).ok()?.eval(at));
			let (value, size) = (there(u), there(&families::size_of(u)));
			// In doubt it can.
			value
				.zip(size)
				.is_none_or(|(v, size)| v.is_nan() || size.is_nan() || v.abs() <= 1e-14 * size)
		};
		let less = |a: &MathNode, b: &MathNode| MathNode::binary(BinaryOp::Sub, a.clone(), b.clone());
		holds(f, &|c| match c {
			MathNode::Call { name, args } => match (name.to_lowercase().as_str(), args.as_slice()) {
				("abs" | "sign", [u]) => zero(u),
				("max" | "min", [a, b]) => zero(&less(a, b)),
				(
					"max" | "min" | "abs" | "sign" | "floor" | "int" | "ceiling" | "ipart" | "fpart" | "round" | "mod",
					_,
				) => true,
				_ => false,
			},
			MathNode::Binary { op, lhs, rhs } if is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne) => {
				zero(&less(lhs, rhs))
			}
			_ => false,
		})
	}

	/// `f` with the definitions in it, but for a value of its variable `x`.
	fn along(&self, f: &MathNode, x: &str) -> MathNode {
		self.with_definitions_but(f, DEPTH, x)
	}

	/// Whether `n` is the derivative of a function with steps. TI leaves it as typed; the engine says 0, also at a step.
	pub(super) fn has_steps(&self, n: &MathNode) -> bool {
		const STEPS: [&str; 6] = ["floor", "int", "ipart", "ceiling", "round", "sign"];
		derivative_of(n).is_some_and(|(f, x)| {
			holds(&self.along(f, x), &|c| match c {
				MathNode::Call { name, args } => {
					STEPS.contains(&name.to_lowercase().as_str())
						&& args.iter().any(|a| free_names(a).contains(&name_key(x)))
				}
				_ => false,
			})
		})
	}

	/// Whether a command in `n` asks for the places or the area of a derivative with steps, which the engine takes as 0
	/// everywhere: solve(d(floor(x),x)=0,x).
	pub(super) fn searches_steps(&self, n: &MathNode) -> bool {
		const EACH: [&str; 7] = ["limit", "lim", "seq", "sumseq", "prodseq", "nsolve", "nderiv"];
		holds(n, &|c| {
			let MathNode::Call { name, args } = c else { return false };
			let lower = name.to_lowercase();
			let count =
				if ["∑", "∏"].contains(&lower.as_str()) || EACH.contains(&lower.as_str()) || derivative_of(c).is_some()
				{
					0
				} else {
					variable_arguments(&lower)
				};
			let vars: Vec<String> = args.iter().skip(1).take(count).flat_map(free_names).collect();
			let over = |c: &MathNode| derivative_of(c).is_some_and(|(_, x)| vars.contains(&name_key(x)));
			!vars.is_empty()
				&& args
					.first()
					.is_some_and(|f| holds(f, &|c| over(c) && self.has_steps(c)))
		})
	}

	/// Whether `n` is the derivative of a function with steps or pieces: the engine loses where it has no value.
	pub(super) fn breaks_somewhere(&self, n: &MathNode) -> bool {
		const PIECES: [&str; 8] = ["when", "piecewise", "max", "min", "fpart", "mod", "remain", "intdiv"];
		self.has_steps(n)
			|| derivative_of(n).is_some_and(|(f, x)| {
				holds(
					&self.along(f, x),
					&|c| matches!(c, MathNode::Call { name, .. } if PIECES.contains(&name.to_lowercase().as_str())),
				)
			})
	}

	/// Whether `n` is a derivative with steps or pieces at a place where other names decide whether it is on a step:
	/// `d(floor(x*y),x)|x=2`, `d(when(x>a,x,2),x)|x=2`.
	pub(super) fn at_an_open_place(&self, n: &MathNode) -> bool {
		let (Some((f, x, _)), MathNode::Binary { lhs, .. }) = (slope_asked(n), n) else {
			return false;
		};
		let f = self.along(f, x);
		let others = |c: &MathNode| free_names(c).iter().any(|v| *v != name_key(x));
		self.has_steps(lhs) && others(&f)
			|| holds(&f, &|c| match c {
				MathNode::Call { name, args } => {
					let conditions: Vec<_> = match name.to_lowercase().as_str() {
						"when" => args.iter().take(1).collect(),
						"piecewise" => args.iter().skip(1).step_by(2).collect(),
						_ => return false,
					};
					(conditions.into_iter()).any(|c| others(c) && free_names(c).contains(&name_key(x)))
				}
				_ => false,
			})
	}

	/// `n` with each such derivative in it answered apart: at a place its value there, else by its pieces or as typed.
	/// `at` holds the values of the conditions around it.
	pub(super) fn checked_slopes(
		&mut self,
		n: &MathNode,
		at: &[(String, MathNode)],
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		if !holds(n, &|c| derivative_of(c).is_some()) {
			return Ok(n.clone());
		}
		if let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = n
		{
			let mut conds = Vec::new();
			split_and(rhs, &mut conds);
			let values = conds.iter().filter_map(|c| condition(c));
			let mut all: Vec<_> = values
				.map(|(v, value)| {
					let put = at.iter().fold(value.clone(), |n, (k, value)| substitute(&n, k, value));
					(name_key(v), put)
				})
				.collect();
			all.extend_from_slice(at);
			let left = self.checked_slopes(lhs, &all, s)?;
			return Ok(if left == MathNode::Constant(Constant::Undef) {
				left
			} else {
				MathNode::binary(BinaryOp::With, left, rhs.as_ref().clone())
			});
		}
		let MathNode::Call { name, args } = n else {
			return map_children(n, |c| self.checked_slopes(c, at, s));
		};
		if let Some((_, x)) = derivative_of(n)
			&& self.breaks_somewhere(n)
		{
			let key = name_key(x);
			let place = match at.iter().find(|(v, _)| *v == key) {
				Some((_, value)) => Some(value.clone()),
				None => match self.find(x) {
					Some(Definition::Value(value)) => Some(value.clone()),
					_ => None,
				},
			};
			if let Some(place) = place.filter(|p| self.number(p, s).is_some()) {
				let mut parts = args.clone();
				parts[0] =
					(at.iter().filter(|(v, _)| *v != key)).fold(args[0].clone(), |f, (v, a)| substitute(&f, v, a));
				let there = MathNode::binary(BinaryOp::Eq, args[1].clone(), place);
				let there = MathNode::binary(BinaryOp::With, MathNode::call(name, parts), there);
				if self.at_an_open_place(&there) {
					return Err(CasError::Unsupported(OPEN_PLACE.into()));
				}
				let old = self.swap(&key, None, s);
				let value = self.expression(&there, s);
				self.swap(&key, old, s);
				return value;
			}
			match self.with_pieces(n, s)? {
				Some(MathNode::Call { name, args }) if name == nspire_math::DERIVATIVE => {
					return Ok(MathNode::call(&format!("{name}{HELD}"), args));
				}
				Some(pieces) => return Ok(pieces),
				None => {}
			}
			if self.has_steps(n) {
				return Ok(MathNode::call(
					&format!("{}{HELD}", nspire_math::DERIVATIVE),
					args.clone(),
				));
			}
			return Ok(n.clone());
		}
		// The variable of a limit or an integral has no place.
		let vars: Vec<String> = args
			.iter()
			.skip(1)
			.take(variable_arguments(name))
			.flat_map(free_names)
			.collect();
		let over = |c: &MathNode| derivative_of(c).is_some_and(|(_, x)| vars.contains(&name_key(x)));
		if vars.is_empty() || at.is_empty() && holds(n, &|c| self.has_steps(c)) && !holds(n, &over) {
			map_children(n, |c| self.checked_slopes(c, at, s))
		} else {
			Ok(n.clone())
		}
	}

	/// Whether the slopes from a place to both of its sides come to `v`, or without one to each other. At the end of a
	/// domain one side decides. `None` when there is nothing to compare.
	fn slopes_agree(&self, f: &MathNode, x: &str, at: f64, v: Option<f64>, s: &DisplaySettings) -> Option<bool> {
		let g = nspire_math::eval::compile(f, x, &self.env(), s.angle).ok()?;
		let mid = g.eval(at);
		if !mid.is_finite() {
			return Some(false);
		}
		let unit = if at == 0.0 { 1e-6 } else { at.abs().max(1.0) };
		let slope = |h: f64| (g.eval(at + h * unit) - mid) / (h * unit);
		// A corner has the same gap at each distance, also where it is small beside the slope: 3*10^8*t+abs(t-2).
		let size = nspire_math::eval::compile(&families::size_of(f), x, &self.env(), s.angle).ok()?;
		let size = size.eval(at) / unit;
		let gap = |h: f64| (slope(h) - slope(-h)).abs();
		let corner = |h: f64| {
			let near = gap(h);
			near > 1e-14 * size / h && [10.0, 100.0].iter().all(|k| (gap(k * h) - near).abs() < 0.05 * near)
		};
		if [1e-4, 1e-5, 1e-6, 1e-7].into_iter().any(corner) {
			return Some(false);
		}
		let sides = [1.0, -1.0].map(|side| (slope(side * 1e-4), slope(side * 1e-8)));
		let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * (1.0 + b.abs());
		let comes_to = |(far, close): (f64, f64), v: f64| near(close, v) || (close - v).abs() < 0.5 * (far - v).abs();
		let known: Vec<_> = sides
			.into_iter()
			.filter(|(far, close)| !far.is_nan() || !close.is_nan())
			.collect();
		match (v, known.as_slice()) {
			(_, []) | (None, [_]) => None,
			(Some(v), known) => Some(known.iter().all(|side| comes_to(*side, v))),
			(None, [(a, right), (b, left), ..]) => {
				let gap = (right - left).abs();
				// The corner of abs(x-10^9) is nearer to 10^9+1 than those places.
				let closer = || {
					let (right, left) = (slope(1e-12), slope(-1e-12));
					let rounding = 1e-3 * (mid.abs() / unit + right.abs() + left.abs());
					(right - left).abs() + rounding < 0.5 * gap
				};
				let rounding = 1e-14 * size / 1e-8;
				Some(near(*right, *left) || gap < 0.5 * (a - b).abs() || gap < rounding || closer())
			}
		}
	}
}

impl GiacCas {
	/// The place of a condition x≥a at whose end the answer is another one: to the engine it is x>a, and
	/// when(x>1,1,2)|x≥1 is not 1.
	pub(super) fn other_end(
		&mut self,
		body: &MathNode,
		answer: &MathNode,
		conds: &[&MathNode],
		s: &DisplaySettings,
	) -> Option<usize> {
		const JUMPS: [&str; 3] = ["when", "piecewise", "sign"];
		const SOLVERS: [&str; 9] = [
			"solve", "zeros", "csolve", "czeros", "nsolve", "desolve", "linsolve", "fmin", "fmax",
		];
		let calls = |n: &MathNode, names: &[&str]| {
			holds(
				n,
				&|c| matches!(c, MathNode::Call { name, .. } if names.contains(&name.to_lowercase().as_str())),
			)
		};
		let relation = |c: &MathNode| matches!(c, MathNode::Binary { op, .. } if is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne));
		let whole = self.with_definitions(body, DEPTH);
		if calls(&whole, &SOLVERS) || !calls(&whole, &JUMPS) && !holds(&whole, &relation) {
			return None;
		}
		conds.iter().position(|c| {
			let MathNode::Binary {
				op: BinaryOp::Ge | BinaryOp::Le,
				lhs,
				rhs,
			} = c
			else {
				return false;
			};
			let ((x @ MathNode::Symbol(v), end) | (end, x @ MathNode::Symbol(v))) = (lhs.as_ref(), rhs.as_ref()) else {
				return false;
			};
			if holds(&whole, &|c| integrals::over(c, v)) {
				return false;
			}
			let mut there = |n: &MathNode| {
				let place = MathNode::binary(BinaryOp::Eq, x.clone(), end.clone());
				self.expression(&MathNode::binary(BinaryOp::With, n.clone(), place), s)
			};
			matches!((there(body), there(answer)), (Ok(a), Ok(b)) if a != b)
		})
	}
}

/// `d(max(x,1),x)|x=2` with when(x≥1,x,1): the engine puts the 2 in for the variable of a derivative that it cannot
/// work out, and has no value for ∫(d(max(x,1),x),x,0,2).
pub(super) fn with_cases(n: &MathNode) -> MathNode {
	fn slopes_in_integrals(n: &MathNode, inside: bool) -> MathNode {
		if inside
			&& let Some((_, x)) = derivative_of(n)
			&& free_names(n).iter().all(|v| *v == name_key(x))
		{
			return in_cases(n);
		}
		let inside = inside || matches!(n, MathNode::Call { name, args } if is_integral(name) && args.len() == 4);
		map_children(n, |c| Ok(slopes_in_integrals(c, inside))).unwrap_or_else(|_| n.clone())
	}
	fn in_cases(n: &MathNode) -> MathNode {
		let n = map_children(n, |c| Ok(in_cases(c))).unwrap_or_else(|_| n.clone());
		let MathNode::Call { name, args } = &n else { return n };
		let op = match name.to_lowercase().as_str() {
			"max" => BinaryOp::Ge,
			"min" => BinaryOp::Le,
			_ => return n,
		};
		let items = match args.as_slice() {
			[MathNode::List(items)] => items,
			[_, _] => args,
			_ => return n,
		};
		let larger = |a: MathNode, b: MathNode| {
			let first = MathNode::binary(op, a.clone(), b.clone());
			MathNode::call("when", vec![first, a, b])
		};
		items.iter().cloned().reduce(larger).unwrap_or(n)
	}
	match n {
		MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} if derivative_of(lhs).is_some() => MathNode::binary(BinaryOp::With, in_cases(lhs), rhs.as_ref().clone()),
		n => slopes_in_integrals(n, false),
	}
}

/// The function, the variable and the place of `d(f,x)|x=a`, `tangentLine(f,x,a)`, `normalLine(f,x=a)`.
pub(super) fn slope_asked(n: &MathNode) -> Option<(&MathNode, &str, &MathNode)> {
	let place = |n: &MathNode| matches!(n, MathNode::Binary { op: BinaryOp::Eq, .. });
	match n {
		MathNode::Binary {
			op: BinaryOp::With,
			lhs: whole,
			rhs: condition,
		} => {
			let (f, x) = derivative_of(whole)?;
			let MathNode::Binary { lhs, rhs, .. } = condition.as_ref() else {
				return None;
			};
			let here = place(condition) && matches!(lhs.as_ref(), MathNode::Symbol(v) if name_key(v) == name_key(x));
			here.then_some((f, x, rhs))
		}
		MathNode::Call { name, args } if matches!(name.to_lowercase().as_str(), "tangentline" | "normalline") => {
			match args.as_slice() {
				[f, MathNode::Symbol(x), to] => Some((f, x, to)),
				[f, at @ MathNode::Binary { lhs, rhs, .. }] if place(at) => match lhs.as_ref() {
					MathNode::Symbol(x) => Some((f, x, rhs)),
					_ => None,
				},
				_ => None,
			}
		}
		_ => None,
	}
}

/// The body and the variable of a derivative.
pub(super) fn derivative_of(n: &MathNode) -> Option<(&MathNode, &str)> {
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

/// The limit as typed, for the engine a function that it does not know.
fn held_limit(args: &[MathNode]) -> MathNode {
	MathNode::call(&format!("limit{HELD}"), args.iter().map(sums::named).collect())
}

/// Whether the second argument is a variable of the call alone.
fn binder(n: &MathNode) -> bool {
	matches!(n, MathNode::Call { name, .. } if is_integral(name) || sums::sum_or_product(name.trim_end_matches(HELD)).is_some()
		|| matches!(name.to_lowercase().as_str(), "limit" | "lim"))
}
