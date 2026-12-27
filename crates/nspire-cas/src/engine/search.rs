//! Equations that the engine cannot isolate, as √(x)=cos(x): their real solutions as decimals, from a look along the
//! line.

use super::*;
use crate::commands::root::{self, Waves};

/// Functions that turn round and round: an equation of them can have solutions without end.
const WAVES: &[&str] = &["sin", "cos", "tan", "sec", "csc", "cot"];

pub(super) const EVERYWHERE: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);

impl GiacCas {
	/// The solutions of `solve(f=g,x)`, `cSolve(f=g,x)`, `zeros(f,x)` or `cZeros(f,x)` for a function of `x` alone.
	/// `None` for another entry, where nothing is found, and where whole ranges solve it.
	pub(super) fn searched(&self, n: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let (zeros, f, x) = equation_of(n)?;
		if s.calculation == CalculationMode::Exact {
			return None;
		}
		let f = self.with_definitions_but(&f, calculus::DEPTH, &name_key(&x));
		if free_names(&f).iter().any(|k| *k != name_key(&x)) {
			return None;
		}
		let env = self.env();
		let curve = nspire_math::eval::compile(&families::in_range(&f, &x, &env), &x, &env, s.angle).ok()?;
		// sin(10^10*x) is looked at along 10^10*x.
		let rates = self.rates_of_waves(&f, &x, s);
		let (unit, waves) = rates.map_or((1.0, None), |(slow, fast)| {
			let (unit, waves) = scaled(slow, fast, radian(s.angle));
			(unit, Some(waves))
		});
		let turn = radian(s.angle);
		let steps = integrals::steps_in(&f, &x);
		// shortcut: floor(x)=x can have solutions without end; beyond 100 a solution between two places is missed.
		if steps && self.range.1 - self.range.0 > 100.0 {
			return None;
		}
		let still = Waves {
			turn,
			step: 1.0,
			long: 1.0,
		};
		let range = (self.range.0 * unit, self.range.1 * unit);
		let curve = |v: f64| curve.eval(v / unit);
		let (mut roots, more) = root::all_roots(&curve, waves.or_else(|| steps.then_some(still)), range)?;
		// Beside a power that is held in range x^50 comes to it.
		let plain = nspire_math::eval::compile(&f, &x, &env, s.angle).ok()?;
		roots.retain(|r| !plain.eval(*r / unit).is_infinite());
		if steps {
			// x*floor(x)=2 comes near 2 at −1 and does not reach it.
			let reached = |v: f64| curve(v).abs() <= 1e-9;
			// Nor does x-4+mod(x,4) reach 0 at 0, only just before it.
			roots.iter_mut().filter(|r| neat(**r) == 0.0).for_each(|r| *r = 0.0);
			roots.retain(|r| reached(neat(*r)));
			roots.iter_mut().filter(|r| !reached(**r)).for_each(|r| *r = neat(*r));
		}
		// x+1-sin(x)-1 is 0 up to rounding all around 0.
		roots.sort_by(f64::total_cmp);
		roots.dedup_by(|b, a| {
			let one = !steps && *b - *a < 1e-2 && curve(f64::midpoint(*a, *b)).abs() < 1e-14;
			if one && b.abs() < a.abs() {
				*a = *b;
			}
			one
		});
		// √(x+3-4*√(x-1))+√(x+8-6*√(x-1))=1 holds from 5 to 10, up to rounding.
		let stretch = |r: f64| {
			let size = (-8..=8).map(|k| curve(r + f64::from(k)).abs());
			let small = 1e-12 * size.fold(0.0, f64::max).min(1.0 + r.abs());
			let zero = |t: f64| range.0 <= t && t <= range.1 && curve(t).abs() <= small;
			[-0.03, 0.03]
				.iter()
				.any(|d| (1..=3).all(|k| zero(r + d * f64::from(k))))
		};
		if roots.iter().any(|r| stretch(*r)) {
			return None;
		}
		// sin(x)/x^2 comes to 0 beside its place without a value, and tan(x)-sin(x) rounded beside 0.
		let at_zero = |r: f64| r.abs() < 1e-50 || r.abs() < 1e-9 && curve(0.0) == 0.0 && curve(r) != 0.0;
		roots.iter_mut().filter(|r| at_zero(**r)).for_each(|r| *r = 0.0);
		roots.iter_mut().for_each(|r| *r /= unit);
		// Nor has cos(x)/tan(x) one at π/2, where it comes to 0 too.
		let zero = MathNode::binary(BinaryOp::Eq, f.clone(), MathNode::int(0));
		if let Some(test) = self.test_of(&zero, &x, false, s) {
			roots.retain(|r| !test.is_hole(*r, 0.05 * turn / unit) && !test.is_open_end(*r));
		}
		// A root at 3*π/4 is found beside it, and x<3*π/4 would keep it.
		for end in [self.range.0, self.range.1] {
			let at_end = |r: f64| end.is_finite() && (r - end).abs() <= 1e-12 * end.abs();
			roots.iter_mut().filter(|r| at_end(**r)).for_each(|r| *r = end);
		}
		// 0^0 has no value.
		roots.retain(|r| {
			let at = substitute(&f, &x, &commands::float(*r));
			!matches!(evaluate(&at, &self.env(), s), Ok(v) if !matches!(v, Value::Number(_)))
		});
		// tan(x)=x has solutions without end.
		let endless = self.range.0.is_infinite() || self.range.1.is_infinite();
		let endless = more || waves.is_some() && endless && !calculus::holds(n, &contains_float);
		if endless && !roots.is_empty() {
			env.warn(10007);
		}
		let values = roots.into_iter().map(commands::float);
		if zeros {
			return Some(MathNode::List(values.collect())).filter(|l| *l != MathNode::List(Vec::new()));
		}
		values
			.map(|v| MathNode::binary(BinaryOp::Eq, MathNode::Symbol(x.clone()), v))
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
	}

	/// How fast the slowest and the fastest wave in `f` turn between the bounds, against the unknown `x`; `None`
	/// without a wave.
	fn rates_of_waves(&self, f: &MathNode, x: &str, s: &DisplaySettings) -> Option<(f64, f64)> {
		let (low, high) = self.range;
		let width = high - low;
		let mut rates: Option<(f64, f64)> = None;
		visit(f, &mut |c| {
			let MathNode::Call { name, args } = c else { return };
			let [arg, ..] = args.as_slice() else { return };
			if !WAVES.contains(&name.to_lowercase().as_str()) || !free_names(arg).contains(&name_key(x)) {
				return;
			}
			// shortcut: without bounds sin(10^6*x^2) is looked at as sin(x) is.
			let rate = nspire_math::eval::compile(arg, x, &self.env(), s.angle)
				.ok()
				.and_then(|arg| {
					let [a, b, c] = [1.0, 2.0, 3.0].map(|t| arg.eval(t));
					let rate = (c - a) / 2.0;
					if (b - a - rate).abs() <= 1e-9 * (a.abs() + rate.abs()) && rate != 0.0 {
						return Some(rate.abs());
					}
					if !width.is_finite() {
						return None;
					}
					let at = |k: u32| arg.eval(low + width * f64::from(k) / 64.0);
					let steps = (0..64).map(|k| 64.0 * (at(k + 1) - at(k)).abs() / width);
					Some(steps.filter(|r| r.is_finite()).fold(1.0, f64::max))
				});
			let rate = rate.unwrap_or(1.0);
			let (slow, fast) = rates.unwrap_or((rate, rate));
			rates = Some((slow.min(rate), fast.max(rate)));
		});
		rates
	}

	/// `solve(x^2=4 and x>0,x)` as `solve(x^2=4,x)|x>0`: the engine finds nothing where a bound stands among the
	/// equations. `None` for another entry, and for one with letters.
	pub(super) fn with_bounds_outside(&self, n: &MathNode) -> Option<MathNode> {
		let asked = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				..
			} => lhs.as_ref(),
			n => n,
		};
		let MathNode::Call { name, args } = asked else {
			return None;
		};
		let [whole @ MathNode::Binary { op: BinaryOp::And, .. }, x] = args.as_slice() else {
			return None;
		};
		let known = free_names(x);
		let letters = free_names(&self.with_definitions(whole, calculus::DEPTH));
		if !name.eq_ignore_ascii_case("solve") || letters.iter().any(|k| !known.contains(k)) {
			return None;
		}
		let (call, bounds) = match x {
			MathNode::List(_) => system_with_bounds(n, name, whole, x)?,
			_ => with_bounds(n).or_else(|| inequality_with_bounds(n, name, whole, x))?,
		};
		let all = bounds
			.into_iter()
			.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))?;
		Some(MathNode::binary(BinaryOp::With, call, all))
	}

	/// The same for an entry with bounds of the unknown too.
	pub(super) fn searched_between(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let Some((call, bounds)) = with_bounds(n) else {
			return self.searched(n, s);
		};
		let bounds: Vec<_> = bounds.iter().collect();
		let range = range_of(&call, &bounds, self.range, s);
		let wide = std::mem::replace(&mut self.range, range);
		let found = self.searched(&call, s);
		self.range = wide;
		found.map(|r| self.filter_solutions(r, &call, &bounds, s))
	}

	/// The answer `r` to an equation of waves with the solutions that it leaves out: the engine gives x=0 alone for
	/// sin(2*x)=1-cos(x) and 0≤x≤π. The entry as typed where there are no decimals, and where all places solve it.
	/// `None`: `r` can stay.
	pub(super) fn with_missing_waves(
		&mut self,
		n: &MathNode,
		f: &MathNode,
		conds: &[MathNode],
		r: &MathNode,
		s: &DisplaySettings,
	) -> Option<MathNode> {
		let call = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				..
			} => lhs,
			n => n,
		};
		let MathNode::Call { name, args } = call else {
			return None;
		};
		let [_, x @ MathNode::Symbol(v)] = args.as_slice() else {
			return None;
		};
		let zeros = name.eq_ignore_ascii_case("zeros");
		let places = |r: &MathNode| -> Option<Vec<MathNode>> {
			match r {
				MathNode::Constant(Constant::False) => Some(Vec::new()),
				MathNode::List(l) if zeros => Some(l.clone()),
				r => {
					let mut alts = Vec::new();
					split_or(r, &mut alts);
					alts.into_iter().map(|a| periodic::equal_to(a, x)).collect()
				}
			}
		};
		// x=−π/2+2*@n1*π alone for √(2)*cos(x)=2*sin(x)*(1+sin(x))
		let counted = periodic::counted(r);
		let known = if counted { Vec::new() } else { places(r)? };
		let mut at: Vec<f64> = known.iter().map(|k| self.number(k, s)).collect::<Option<_>>()?;
		let test = self.test_of(
			&MathNode::binary(BinaryOp::Eq, f.clone(), MathNode::int(0)),
			v,
			false,
			s,
		)?;
		let (low, high) = range_of(call, &conds.iter().collect::<Vec<_>>(), self.range, s);
		let (low, high) = (low.max(high.min(0.0) - 7.0), high.min(low.max(0.0) + 7.0));
		// 1+cos(x)=cos(x) has the same difference everywhere.
		let minus = |n: &MathNode| match n {
			MathNode::Binary {
				op: BinaryOp::Sub, lhs, ..
			} => Some(lhs.as_ref().clone()),
			_ => None,
		};
		let side = minus(f).map(|side| if zeros { minus(&side).unwrap_or(side) } else { side })?;
		let side = self.test_of(&MathNode::binary(BinaryOp::Eq, side, MathNode::int(0)), v, false, s)?;
		let some = || (1..8).map(|k| low + (high - low) * f64::from(k) * 0.123);
		let rounding = 1e-14 * some().map(|t| side.difference(t).abs()).fold(0.0, f64::max);
		let first = test.difference(low + (high - low) * 0.123);
		if low < high && some().all(|t| (test.difference(t) - first).abs() <= rounding) {
			return (first.abs() <= rounding).then(|| periodic::unsolved(n));
		}
		let told = self.warnings.borrow().clone();
		let decimals = DisplaySettings {
			calculation: CalculationMode::Auto,
			..*s
		};
		let (slow, fast) = self.rates_of_waves(f, v, s).unwrap_or((1.0, 1.0));
		let (unit, Waves { turn, long, .. }) = scaled(slow, fast, radian(s.angle));
		let turn = turn / unit;
		// Some turns show whether a family is left out.
		let some = (-13.0 * turn * long, 13.0 * turn * long);
		let wide = self.range;
		self.range = if counted { some } else { wide };
		let mut found = self
			.searched_between(n, &decimals)
			.and_then(|r| places(&r))
			.unwrap_or_default();
		self.range = wide;
		// The search comes only near a double root: not beside a known one, nor beside an end or a hole of the bounds.
		let near = 1e-3 * turn;
		let mut ends = Vec::new();
		for c in conds {
			let MathNode::Binary { lhs, rhs, .. } = c else { continue };
			let end = if **lhs == *x { rhs } else { lhs };
			let Some(t) = self.number(end, s).filter(|t| test.difference(*t).abs() < 1e-12) else {
				continue;
			};
			let same = |a: f64, b: f64| (a - b).abs() < 1e-9 * (1.0 + a.abs());
			let inside = conds
				.iter()
				.all(|c| periodic::compared(c, v, &self.env(), s.angle, same).is_some_and(|holds| holds(t)));
			if inside && !counted && test.holds(t, near) == Some(true) && at.iter().all(|k| (k - t).abs() > 10.0 * near)
			{
				ends.extend(self.engine_answer_unchecked(end, s).ok());
			}
			at.push(t);
		}
		let crosses = |t: f64| {
			let (before, after) = (test.difference(t - near), test.difference(t + near));
			before * after < 0.0 && before.abs().min(after.abs()) > 1e-6
		};
		let lost = |m: &MathNode| {
			self.number(m, s).is_some_and(|t| {
				at.iter().all(|k| (k - t).abs() > 10.0 * near)
					&& test.holds(t, near) == Some(true)
					&& (!counted || crosses(t) && !self.gives(r, v, t, false, s))
			})
		};
		let missing: Vec<MathNode> = found.iter().filter(|m| lost(m)).cloned().collect();
		if missing.is_empty() {
			self.warnings.replace(told);
			if ends.is_empty() {
				return None;
			}
		} else if s.calculation == CalculationMode::Exact {
			return Some(periodic::unsolved(n));
		}
		if counted {
			found = self.searched_between(n, s).and_then(|r| places(&r))?;
		}
		let mut all: Vec<_> = (known
			.into_iter()
			.chain(ends)
			.chain(if counted { found } else { missing }))
		.filter_map(|m| Some((self.number(&m, s)?, m)))
		.collect();
		all.sort_by(|a, b| a.0.total_cmp(&b.0));
		let all = all.into_iter().map(|(_, at)| at);
		if zeros {
			return Some(MathNode::List(all.collect()));
		}
		(all.map(|at| MathNode::binary(BinaryOp::Eq, x.clone(), at)))
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
	}
}

/// One radian in the unit of angles.
fn radian(angle: AngleMode) -> f64 {
	match angle {
		AngleMode::Radian => 1.0,
		AngleMode::Degree => 180.0 / std::f64::consts::PI,
		AngleMode::Gradian => 200.0 / std::f64::consts::PI,
	}
}

/// The factor by which the unknown is stretched so that the fastest wave turns about once in a `turn`, and what the
/// search has to know of them.
fn scaled(slow: f64, fast: f64, turn: f64) -> (f64, Waves) {
	let unit = if fast >= 10.0 {
		10f64.powf(fast.log10().floor())
	} else {
		1.0
	};
	let long = |rate: f64| if rate < 0.1 { 1.0 / rate } else { 1.0 };
	let (step, long) = (long(fast / unit), long(slow / unit));
	(unit, Waves { turn, step, long })
}

/// The number that a root found by steps stands for: 2 for 1.9999999999999.
pub(super) fn neat(v: f64) -> f64 {
	if v.abs() < 1e-12 {
		return 0.0;
	}
	format!("{v:.11e}").parse().unwrap_or(v)
}

/// The numbers between which the conditions keep the unknown of `call`.
pub(super) fn range_of(call: &MathNode, conds: &[&MathNode], wide: (f64, f64), s: &DisplaySettings) -> (f64, f64) {
	let MathNode::Call { args, .. } = call else { return wide };
	let Some(MathNode::Symbol(x)) = args.get(1) else {
		return wide;
	};
	let (lo, hi) = bounds_of(conds, x);
	let bound = |b: Option<MathNode>, far| b.and_then(|b| solve::value_of(&b, s)).unwrap_or(far);
	(bound(lo, wide.0), bound(hi, wide.1))
}

/// `solve(f=g and x>1 and x<9,x)` or `solve(f=g,x)|x>1 and x<9` as the equation alone and its bounds.
fn with_bounds(n: &MathNode) -> Option<(MathNode, Vec<MathNode>)> {
	let mut parts = Vec::new();
	let body = match n {
		MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} => {
			split_and(rhs, &mut parts);
			lhs.as_ref()
		}
		n => n,
	};
	let MathNode::Call { name, args } = body else {
		return None;
	};
	let [whole, x @ MathNode::Symbol(v)] = args.as_slice() else {
		return None;
	};
	if equation_of(body).is_some_and(|(zeros, ..)| zeros) {
		let bounded = parts.iter().all(|b| !matches!(bounds_of(&[b], v), (None, None)));
		return (bounded && !parts.is_empty()).then(|| (body.clone(), parts.into_iter().cloned().collect()));
	}
	split_and(whole, &mut parts);
	let (equations, bounds): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| is_equation(p));
	let ([equation], false) = (equations.as_slice(), bounds.is_empty()) else {
		return None;
	};
	let unequal = |b: &MathNode| matches!(b, MathNode::Binary { op: BinaryOp::Ne, lhs, .. } if **lhs == *x);
	if (bounds.iter()).any(|b| !unequal(b) && matches!(bounds_of(&[b], v), (None, None))) {
		return None;
	}
	let call = MathNode::call(name, vec![(*equation).clone(), x.clone()]);
	has_equation(&call).then(|| (call, bounds.into_iter().cloned().collect()))
}

/// Whether the entry is an equation, or a function to be zero, in one unknown: an error of the engine says only that it
/// has no way to solve it.
/// `solve(x^2>1 and x>0,x)` as `solve(x^2>1,x)` and its bounds.
fn inequality_with_bounds(
	n: &MathNode,
	name: &str,
	whole: &MathNode,
	x: &MathNode,
) -> Option<(MathNode, Vec<MathNode>)> {
	let mut parts = Vec::new();
	split_and(whole, &mut parts);
	let is_bound = |b: &&MathNode| {
		matches!(b, MathNode::Binary { op, lhs, rhs } if (is_relation(*op) || *op == BinaryOp::Ne)
			&& (**lhs == *x && free_names(rhs).is_empty() || **rhs == *x && free_names(lhs).is_empty()))
	};
	let (mut bounds, others): (Vec<_>, Vec<_>) = parts.into_iter().partition(is_bound);
	let ([one], false) = (others.as_slice(), bounds.is_empty()) else {
		return None;
	};
	if let MathNode::Binary {
		op: BinaryOp::With,
		rhs,
		..
	} = n
	{
		split_and(rhs, &mut bounds);
	}
	if !is_comparison(one) || is_equation(one) || !bounds.iter().all(is_bound) {
		return None;
	}
	let call = MathNode::call(name, vec![(*one).clone(), x.clone()]);
	Some((call, bounds.into_iter().cloned().collect()))
}

/// `solve(f=g and h=k and x>0,{x,y})` as `solve({f=g,h=k},{x,y})` and its bounds.
fn system_with_bounds(
	n: &MathNode,
	name: &str,
	whole: &MathNode,
	unknowns: &MathNode,
) -> Option<(MathNode, Vec<MathNode>)> {
	let mut parts = Vec::new();
	split_and(whole, &mut parts);
	let (equations, mut bounds): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| is_equation(p));
	if equations.is_empty() || bounds.is_empty() {
		return None;
	}
	if let MathNode::Binary {
		op: BinaryOp::With,
		rhs,
		..
	} = n
	{
		split_and(rhs, &mut bounds);
	}
	let of_one = |b: &&MathNode| {
		let MathNode::Binary { op, lhs, rhs } = b else {
			return false;
		};
		let one = |u: &MathNode| matches!(u, MathNode::Symbol(_));
		(is_relation(*op) || *op == BinaryOp::Ne) && (one(lhs) || one(rhs))
	};
	if !bounds.iter().all(of_one) {
		return None;
	}
	let system = MathNode::List(equations.into_iter().cloned().collect());
	let call = MathNode::call(name, vec![system, unknowns.clone()]);
	Some((call, bounds.into_iter().cloned().collect()))
}

pub(super) fn has_equation(n: &MathNode) -> bool {
	equation_of(n).is_some()
}

/// Whether the entry is such an equation of a step function of its unknown.
pub(super) fn has_steps(n: &MathNode) -> bool {
	equation_of(n).is_some_and(|(_, f, x)| integrals::steps_in(&f, &x))
}

/// Whether `n` asks for the solutions of one inequality.
pub(super) fn has_inequality(n: &MathNode) -> bool {
	matches!(n, MathNode::Call { name, args } if name.eq_ignore_ascii_case("solve")
		&& matches!(args.as_slice(), [f, MathNode::Symbol(_)] if is_comparison(f)))
}

/// Whether `r` is the equation of `n` still, or its `zeros` call.
pub(super) fn is_open(n: &MathNode, r: &MathNode) -> bool {
	let solved = matches!((r, equation_of(n)), (MathNode::Binary { op: BinaryOp::Eq, lhs, rhs }, Some((_, _, x)))
		if **lhs == MathNode::sym(&x) && !free_names(rhs).contains(&name_key(&x)));
	!solved && has_equation(n) && *r == periodic::unsolved(n)
}

/// Whether the answer `r` to the `solve` call `n` has an equation in it that is not solved for its unknowns.
pub(super) fn has_open_part(n: &MathNode, r: &MathNode) -> bool {
	let MathNode::Call { args, .. } = n else { return false };
	let unknowns = args.get(1).map(free_names).unwrap_or_default();
	calculus::holds(r, &|c| {
		matches!(c, MathNode::Binary { op: BinaryOp::Eq, lhs, .. }
			if !matches!(**lhs, MathNode::Symbol(_)) && free_names(lhs).iter().any(|k| unknowns.contains(k)))
	})
}

/// The answer `r` to `solve` between the bounds `c`: a part that is not solved keeps them, ℯ^x-3*x=0 and x>1/2.
pub(super) fn with_bounds_where_open(n: &MathNode, r: MathNode, c: &MathNode) -> MathNode {
	let Some((false, _, x)) = equation_of(n) else { return r };
	let unknown = MathNode::sym(&x);
	let mut parts = Vec::new();
	split_or(&r, &mut parts);
	let bounded = parts.into_iter().map(|p| match &p {
		MathNode::Binary {
			op: BinaryOp::Eq, lhs, ..
		} if **lhs != unknown && free_names(lhs).contains(&name_key(&x)) => MathNode::binary(BinaryOp::And, p, c.clone()),
		_ => p,
	});
	bounded.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b)).unwrap_or(r)
}

/// Whether `n` asks for zeros, the function that has to be 0, and the unknown.
fn equation_of(n: &MathNode) -> Option<(bool, MathNode, String)> {
	let MathNode::Call { name, args } = n else { return None };
	let [f, MathNode::Symbol(x)] = args.as_slice() else {
		return None;
	};
	let zeros = match name.to_lowercase().as_str() {
		"zeros" | "czeros" => true,
		"solve" | "csolve" => false,
		_ => return None,
	};
	let f = match f {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if !zeros => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
		f if zeros && !is_comparison(f) => f.clone(),
		_ => return None,
	};
	let mixed = |c: &MathNode| {
		matches!(
			c,
			MathNode::List(_)
				| MathNode::Matrix(_)
				| MathNode::Str(_)
				| MathNode::Constant(Constant::True | Constant::False)
		) || is_comparison(c)
	};
	(!calculus::holds(&f, &mixed)).then(|| (zeros, f, x.clone()))
}

/// How many decimal solutions an answer has; `None` when something else is in it.
pub(super) fn decimal_solutions(answer: &MathNode) -> Option<usize> {
	let mut parts = Vec::new();
	match answer {
		MathNode::List(l) => parts.clone_from(l),
		answer => split_or(answer, &mut parts),
	}
	let decimal = |p: &MathNode| {
		let v = match p {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} if matches!(lhs.as_ref(), MathNode::Symbol(_)) => rhs.as_ref(),
			p => p,
		};
		contains_float(v) && free_names(v).is_empty()
	};
	parts.iter().all(decimal).then_some(parts.len())
}
