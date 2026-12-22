//! Inequalities with trigonometric functions. The engine answers them for one period from 0 on: the answer here holds
//! for all, with an arbitrary integer as TI writes it, after a comparison with the entry at many points.

use super::calculus::{AngleUse, angle_use, half_turn, holds, to_radians};
use super::*;

/// An interval of solutions, or a single one.
struct Span {
	lo: End,
	hi: End,
}

/// An end of an interval, and whether it is a solution itself.
struct End {
	at: MathNode,
	value: f64,
	closed: bool,
}

/// How often an entry is compared with its answer.
const SAMPLES: u32 = 400;

impl GiacCas {
	/// The answer to `solve(inequality,x)`, `solve(…≠…,x)` and `zeros(f,x)` with sin, cos or tan of `x`; `None` for
	/// other entries.
	pub(super) fn trigonometric(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let (body, conds) = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => {
				let mut conds = Vec::new();
				split_and(rhs, &mut conds);
				(lhs.as_ref(), conds)
			}
			_ => (n, Vec::new()),
		};
		let MathNode::Call { name, args } = body else {
			return Ok(None);
		};
		let [what, x @ MathNode::Symbol(v)] = args.as_slice() else {
			return Ok(None);
		};
		let of_x = |n: &MathNode| holds(n, &|c| matches!(c, MathNode::Symbol(o) if name_key(o) == name_key(v)));
		let trig = |c: &MathNode| {
			matches!(c, MathNode::Call { name, args } if args.iter().any(of_x)
			&& matches!(angle_use(name), Some(AngleUse::Argument)))
		};
		if self.find(v).is_some() || !holds(what, &trig) {
			return Ok(None);
		}
		if conds.is_empty() && matches!(name.to_lowercase().as_str(), "fmin" | "fmax") {
			return self.wave_extremum(what, x, name.eq_ignore_ascii_case("fmax"), s);
		}
		if conds.is_empty() && is_equation(what) && name.eq_ignore_ascii_case("solve") && s.angle == AngleMode::Degree {
			return self.degree_equation(what, x, s).map(Some);
		}
		let (lower, upper) = bounds_of(&conds, v);
		if name.eq_ignore_ascii_case("zeros") {
			if lower.is_some() && upper.is_some() || matches!(what, MathNode::List(_)) {
				return Ok(None);
			}
			let zero = MathNode::binary(BinaryOp::Eq, what.clone(), MathNode::int(0));
			let Ok(r) = self.engine_answer(&MathNode::call("solve", vec![zero, x.clone()]), s) else {
				return Ok(None);
			};
			let mut alts = Vec::new();
			split_or(&r, &mut alts);
			return Ok(counted(&r).then(|| MathNode::List(alts.into_iter().filter_map(|a| equal_to(a, x)).collect())));
		}
		let unequal = |c: &MathNode| {
			matches!(
				c,
				MathNode::Binary {
					op: BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::Ne,
					..
				}
			)
		};
		if !name.eq_ignore_ascii_case("solve") || !holds(what, &unequal) {
			return Ok(None);
		}
		if let MathNode::Binary {
			op: BinaryOp::Ne,
			lhs,
			rhs,
		} = what
		{
			let equal = MathNode::binary(BinaryOp::Eq, lhs.as_ref().clone(), rhs.as_ref().clone());
			let r = self.engine_answer(&MathNode::call("solve", vec![equal, x.clone()]), s)?;
			return Ok(negated(&r, x));
		}
		let period = self.period(what, v, s);
		if let Some(period) = &period
			&& let Some(spans) = self.one_period(what, x, period, s)
		{
			return Ok(Some(self.general(spans, x, period, (lower, upper), s)?));
		}
		if !conds.is_empty() || !free_names(what).iter().all(|f| *f == name_key(v)) {
			return Ok(None);
		}
		// Not periodic: the engine's answer if it is one, else the inequality as typed.
		match self.engine_answer_unchecked(body, s) {
			Err(e) if e.code() == 180 => Err(e),
			Ok(r) if self.same_truth(what, &r, v, (-60.0, 60.0), s) => Ok(Some(r)),
			_ => Ok(Some(what.clone())),
		}
	}

	/// An equation in Degree mode. The engine knows no period of sin(x)+cos(x) there, and lists a few solutions.
	fn degree_equation(&mut self, eq: &MathNode, x: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let solve = |eq: &MathNode| MathNode::call("solve", vec![eq.clone(), x.clone()]);
		let answer = self.engine_answer_unchecked(&solve(eq), s);
		let done = match &answer {
			Ok(r) => counted(r) || *r == MathNode::Constant(Constant::False),
			Err(e) => e.code() == 180,
		};
		if done {
			return answer;
		}
		match self.through_radian_unknown(eq, x, s) {
			Some(r) => Ok(r),
			None => answer,
		}
	}

	/// The solutions of a periodic equation, found in radians.
	fn through_radian_unknown(&mut self, eq: &MathNode, x: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let MathNode::Symbol(v) = x else { return None };
		self.period(eq, v, s)?;
		let mut radian = *s;
		radian.angle = AngleMode::Radian;
		let turned = self.with_radian_unknown(eq, v, s, &radian)?;
		let r = self
			.engine_answer_unchecked(&MathNode::call("solve", vec![turned, x.clone()]), &radian)
			.ok()?;
		let mut alts = Vec::new();
		split_or(&r, &mut alts);
		let mut parts = Vec::new();
		for a in alts {
			let units = MathNode::binary(BinaryOp::Div, half_turn(s.angle), MathNode::Constant(Constant::Pi));
			let at = MathNode::binary(BinaryOp::Mul, equal_to(a, x)?, units);
			let at = self
				.engine_answer_unchecked(&MathNode::call("factor", vec![at]), &radian)
				.ok()?;
			parts.push(MathNode::binary(BinaryOp::Eq, x.clone(), at));
		}
		parts.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
	}

	/// `n` with its unknown in radians.
	fn with_radian_unknown(
		&mut self,
		n: &MathNode,
		x: &str,
		s: &DisplaySettings,
		radian: &DisplaySettings,
	) -> Option<MathNode> {
		let units = MathNode::binary(BinaryOp::Div, half_turn(s.angle), MathNode::Constant(Constant::Pi));
		let turned = substitute(n, x, &MathNode::binary(BinaryOp::Mul, MathNode::sym(x), units));
		self.plain_angles(&to_radians(&turned, &half_turn(s.angle)), radian)
	}

	/// Where a periodic `f` is least or greatest, for every period; `None` when `f` is not periodic, or its slope is
	/// not zero there.
	fn wave_extremum(
		&mut self,
		f: &MathNode,
		x: &MathNode,
		max: bool,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let Some((period, turn)) = self.period(f, v, s) else {
			return Ok(None);
		};
		let slope = MathNode::call(nspire_math::DERIVATIVE, vec![f.clone(), x.clone()]);
		let flat = MathNode::binary(BinaryOp::Eq, slope, MathNode::int(0));
		let Ok(r) = self.engine_answer(&MathNode::call("solve", vec![flat, x.clone()]), s) else {
			return Ok(None);
		};
		let Some(places) = self.best_places(f, v, max, &r, turn, s) else {
			return Ok(None);
		};
		let count = self.fresh_count();
		let mut parts = Vec::new();
		for at in places {
			let turns = MathNode::binary(BinaryOp::Mul, period.clone(), count.clone());
			let at = self.engine_answer(&MathNode::binary(BinaryOp::Add, turns, at), s)?;
			parts.push(MathNode::binary(BinaryOp::Eq, x.clone(), at));
		}
		Ok(parts.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b)))
	}

	/// Of the solutions `flat` within half a period of 0, those where `f` is greatest or least.
	fn best_places(
		&self,
		f: &MathNode,
		x: &str,
		max: bool,
		flat: &MathNode,
		turn: f64,
		s: &DisplaySettings,
	) -> Option<Vec<MathNode>> {
		let env = self.env();
		let g = nspire_math::eval::compile(f, x, &env, s.angle).ok()?;
		let g = |t: f64| if max { g.eval(t) } else { -g.eval(t) };
		let mut alts = Vec::new();
		split_or(flat, &mut alts);
		let mut places: Vec<(MathNode, f64)> = Vec::new();
		for a in alts {
			let at = equal_to(a, &MathNode::sym(x))?;
			let mut count = None;
			visit(&at, &mut |c| {
				if let MathNode::Symbol(c) = c
					&& c.starts_with(nspire_math::chars::ARB_INT)
				{
					count = Some(c.clone());
				}
			});
			let count = count?;
			for k in 0..=24 {
				let at = substitute(
					&at,
					&count,
					&MathNode::binary(BinaryOp::Sub, MathNode::int(k), MathNode::int(12)),
				);
				let place = self.number(&at, s)?;
				let near = 1e-9 * turn;
				// Half a period before 0 is the same place as half a period after it.
				if place > near - 0.5 * turn
					&& place < 0.5 * turn + near
					&& !places.iter().any(|(_, p)| (p - place).abs() < near)
				{
					places.push((at, place));
				}
			}
		}
		let best = places.iter().map(|p| g(p.1)).fold(f64::NEG_INFINITY, f64::max);
		let least = best - 1e-9 * (1.0 + best.abs());
		let sampled = (0..SAMPLES).map(|k| g(turn * f64::from(k) / f64::from(SAMPLES)));
		if !best.is_finite() || sampled.fold(f64::NEG_INFINITY, f64::max) > best + 1e-9 * (1.0 + best.abs()) {
			return None;
		}
		places.retain(|p| g(p.1) >= least);
		places.sort_by(|a, b| a.1.total_cmp(&b.1));
		Some(places.into_iter().map(|p| p.0).collect())
	}

	/// A new arbitrary integer.
	fn fresh_count(&mut self) -> MathNode {
		self.constants.1 += 1;
		MathNode::Symbol(format!("{}{}", nspire_math::chars::ARB_INT, self.constants.1))
	}

	/// The period of `n` in `x`, which stands in trigonometric functions alone: its node and its value.
	fn period(&mut self, n: &MathNode, x: &str, s: &DisplaySettings) -> Option<(MathNode, f64)> {
		let mut rates: Vec<(MathNode, f64)> = Vec::new();
		if !self.rates(n, x, s, &mut rates) {
			return None;
		}
		// The greatest rate that all are multiples of, as a fraction of the first.
		let (first, value) = rates.first()?.clone();
		let (mut p, mut q) = (1u64, 1u64);
		for (_, r) in &rates {
			let (a, b) = small_ratio(r / value)?;
			// gcd(p/q, a/b) = gcd(p·b, a·q)/(q·b)
			let (mut g, mut h) = (p * b, a * q);
			while h != 0 {
				(g, h) = (h, g % h);
			}
			(p, q) = (g, q * b);
			let (mut c, mut d) = (p, q);
			while d != 0 {
				(c, d) = (d, c % d);
			}
			(p, q) = (p / c, q / c);
		}
		let turn = MathNode::binary(BinaryOp::Mul, MathNode::int(2 * q), half_turn(s.angle));
		let rate = MathNode::binary(BinaryOp::Mul, MathNode::int(p), first);
		let period = self
			.engine_answer(&MathNode::binary(BinaryOp::Div, turn, rate), s)
			.ok()?;
		let value = self.number(&period, s).filter(|v| *v > 0.0)?;
		Some((period, value))
	}

	/// The rates of the trigonometric functions of `x` in `n`, that of tan twice as high; false where `x` stands
	/// elsewhere, or not linear.
	fn rates(&mut self, n: &MathNode, x: &str, s: &DisplaySettings, out: &mut Vec<(MathNode, f64)>) -> bool {
		if let MathNode::Symbol(v) = n {
			return name_key(v) != name_key(x);
		}
		if let MathNode::Call { name, args } = n
			&& let (Some(AngleUse::Argument), [arg]) = (angle_use(name), args.as_slice())
		{
			let env = self.env();
			let Ok(f) = nspire_math::eval::compile(arg, x, &env, s.angle) else {
				return false;
			};
			let rate = f.eval(1.0) - f.eval(0.0);
			if [2.0, -1.5, 7.25].iter().any(|t| {
				let line = f.eval(0.0) + rate * t;
				(f.eval(*t) - line).abs() > 1e-9 * (1.0 + line.abs()) || !line.is_finite()
			}) {
				return false;
			}
			if rate.abs() < 1e-9 {
				return true;
			}
			let (f1, f0) = (
				substitute(arg, x, &MathNode::int(1)),
				substitute(arg, x, &MathNode::int(0)),
			);
			let (f1, f0) = if rate < 0.0 { (f0, f1) } else { (f1, f0) };
			let double = matches!(name.to_lowercase().as_str(), "tan" | "cot");
			let rate = rate.abs() * if double { 2.0 } else { 1.0 };
			let mut node = MathNode::binary(BinaryOp::Sub, f1, f0);
			if double {
				node = MathNode::binary(BinaryOp::Mul, MathNode::int(2), node);
			}
			out.push((node, rate));
			return true;
		}
		let mut fine = true;
		let _ = map_children(n, |c| {
			fine = fine && self.rates(c, x, s, out);
			Ok(c.clone())
		});
		fine
	}

	/// The solutions from 0 to one period on.
	fn one_period(
		&mut self,
		what: &MathNode,
		x: &MathNode,
		period: &(MathNode, f64),
		s: &DisplaySettings,
	) -> Option<Vec<Span>> {
		let MathNode::Symbol(v) = x else { return None };
		// The engine solves in radians only, and sin(x) but not sin(π*x/180): the unknown goes into radians too.
		let mut radian = *s;
		radian.angle = AngleMode::Radian;
		let units = MathNode::binary(BinaryOp::Div, half_turn(s.angle), MathNode::Constant(Constant::Pi));
		let entry = if s.angle == AngleMode::Radian {
			what.clone()
		} else {
			self.with_radian_unknown(what, v, s, &radian)?
		};
		let answer = self
			.engine_answer_unchecked(&MathNode::call("solve", vec![entry, x.clone()]), &radian)
			.ok()?;
		let mut alts = Vec::new();
		split_or(&answer, &mut alts);
		let mut spans = Vec::new();
		for a in alts {
			if a == MathNode::Constant(Constant::False) {
				continue;
			}
			let (lo, hi) = span(a, x, period.0.clone())?;
			let mut end = |(at, closed): (MathNode, bool)| {
				let at = if s.angle == AngleMode::Radian || at == period.0 {
					at
				} else {
					let there = MathNode::binary(BinaryOp::Mul, at, units.clone());
					self.engine_answer_unchecked(&there, &radian).ok()?
				};
				let value = self.number(&at, s)?;
				Some(End { at, value, closed })
			};
			spans.push(Span {
				lo: end(lo)?,
				hi: end(hi)?,
			});
		}
		let env = self.env();
		let truth = truth(what, v, &env, s.angle)?;
		let inside = |t: f64| {
			let t = t.rem_euclid(period.1);
			spans.iter().any(|p| p.lo.value <= t && t <= p.hi.value)
		};
		let near = |t: f64| {
			let t = t.rem_euclid(period.1);
			spans
				.iter()
				.flat_map(|p| [p.lo.value, p.hi.value])
				.any(|e| (e - t).abs() < 1e-6 * period.1)
		};
		(0..SAMPLES)
			.map(|k| period.1 * (f64::from(k) * 2.0 / f64::from(SAMPLES) * 1.618_034 - 1.0))
			.all(|t| near(t) || inside(t) == truth(t))
			.then_some(spans)
	}

	/// The angles of an entry whose unknown went into radians, without π/180 and 180/π.
	fn plain_angles(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		if let MathNode::Call { name, args } = n
			&& let (Some(AngleUse::Argument), [arg]) = (angle_use(name), args.as_slice())
		{
			let code = format!("normal({})", Translator::new(s).expr(arg).ok()?);
			let tree = self.giac(&code, s).ok()?;
			return Some(MathNode::call(name, vec![self.read_tree(&tree, s)?]));
		}
		map_children(n, |c| self.plain_angles(c, s).ok_or_else(|| CasError::ti(40))).ok()
	}

	/// The spans of one period for all periods.
	fn general(
		&mut self,
		mut spans: Vec<Span>,
		x: &MathNode,
		period: &(MathNode, f64),
		(lower, upper): (Option<MathNode>, Option<MathNode>),
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		spans.sort_by(|a, b| a.lo.value.total_cmp(&b.lo.value));
		// Neighbours that share a solution are one.
		let mut joined: Vec<Span> = Vec::new();
		for p in spans {
			match joined.last_mut() {
				Some(last)
					if (p.lo.value - last.hi.value).abs() < 1e-9 * period.1 && (p.lo.closed || last.hi.closed)
						|| p.lo.value < last.hi.value =>
				{
					if p.hi.value >= last.hi.value {
						last.hi = p.hi;
					}
				}
				_ => joined.push(p),
			}
		}
		let (Some(first), Some(last)) = (joined.first(), joined.last()) else {
			return Ok(MathNode::Constant(Constant::False));
		};
		let full = |v: f64| (v - period.1).abs() < 1e-9 * period.1;
		let turns = first.lo.value.abs() < 1e-9 * period.1 && first.lo.closed && full(last.hi.value);
		if turns && joined.len() == 1 {
			return Ok(MathNode::Constant(Constant::True));
		}
		if turns {
			// What ends the period goes on into the next one.
			if let Some(mut last) = joined.pop() {
				last.lo.at = MathNode::binary(BinaryOp::Sub, last.lo.at, period.0.clone());
				last.lo.value -= period.1;
				let first = joined.remove(0);
				last.hi = first.hi;
				joined.insert(0, last);
			}
		}
		let count = self.fresh_count();
		let shift = MathNode::binary(BinaryOp::Mul, period.0.clone(), count);
		let at = |me: &mut Self, end: &MathNode| {
			let sum = MathNode::binary(BinaryOp::Add, shift.clone(), end.clone());
			let sum = if s.angle == AngleMode::Radian {
				sum
			} else {
				MathNode::call("factor", vec![sum])
			};
			me.engine_answer(&sum, s)
		};
		// All but single points: x≠…
		let gaps = joined
			.iter()
			.zip(
				joined
					.iter()
					.skip(1)
					.map(|p| p.lo.value)
					.chain([joined[0].lo.value + period.1]),
			)
			.all(|(p, next)| (next - p.hi.value).abs() < 1e-9 * period.1);
		let mut parts = Vec::new();
		for p in &joined {
			if gaps {
				let hole = at(self, &p.hi.at)?;
				parts.push(MathNode::binary(BinaryOp::Ne, x.clone(), hole));
				continue;
			}
			let mut lo = at(self, &p.lo.at)?;
			if (p.hi.value - p.lo.value).abs() < 1e-9 * period.1 {
				parts.push(MathNode::binary(BinaryOp::Eq, x.clone(), lo));
				continue;
			}
			let mut hi = at(self, &p.hi.at)?;
			if let Some(b) = &lower {
				lo = MathNode::call("max", vec![b.clone(), lo]);
			}
			if let Some(b) = &upper {
				hi = MathNode::call("min", vec![b.clone(), hi]);
			}
			let op = |closed: bool| if closed { BinaryOp::Le } else { BinaryOp::Lt };
			let from = MathNode::binary(op(p.lo.closed), lo, x.clone());
			parts.push(MathNode::binary(op(p.hi.closed), from, hi));
		}
		let join = if gaps { BinaryOp::And } else { BinaryOp::Or };
		Ok(parts
			.into_iter()
			.reduce(|a, b| MathNode::binary(join, a, b))
			.unwrap_or(MathNode::Constant(Constant::False)))
	}

	/// Whether two relations of `x` hold at the same points of a range.
	fn same_truth(&self, a: &MathNode, b: &MathNode, x: &str, (lo, hi): (f64, f64), s: &DisplaySettings) -> bool {
		let env = self.env();
		// x=@n1*π for the integers in the range.
		let mut counts = Vec::new();
		visit(b, &mut |c| {
			if let MathNode::Symbol(v) = c
				&& v.starts_with(nspire_math::chars::ARB_INT)
				&& !counts.contains(v)
			{
				counts.push(v.clone());
			}
		});
		let b = &counts.iter().fold(b.clone(), |b, v| {
			let each = (0..=80).map(|k| {
				let at = MathNode::binary(BinaryOp::Sub, MathNode::int(k), MathNode::int(40));
				substitute(&b, v, &at)
			});
			each.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.unwrap_or(b.clone())
		});
		let (Some(a), Some(b)) = (truth(a, x, &env, s.angle), truth(b, x, &env, s.angle)) else {
			return false;
		};
		let unit = if s.angle == AngleMode::Radian { 1.0 } else { 57.0 };
		let differ = (0..SAMPLES)
			.map(|k| unit * (lo + (hi - lo) * (f64::from(k) * 0.618_034).fract()))
			.filter(|t| a(*t) != b(*t))
			.count();
		differ == 0
	}
}

/// Whether an arbitrary integer stands in `n`.
fn counted(n: &MathNode) -> bool {
	holds(
		n,
		&|c| matches!(c, MathNode::Symbol(v) if v.starts_with(nspire_math::chars::ARB_INT)),
	)
}

type Truth = Box<dyn Fn(f64) -> bool>;

/// A combination of relations as a function of `x`; false where a side has no real value.
fn truth(n: &MathNode, x: &str, env: &Env<'_>, angle: AngleMode) -> Option<Truth> {
	match n {
		MathNode::Constant(Constant::True) => Some(Box::new(|_| true)),
		MathNode::Constant(Constant::False) => Some(Box::new(|_| false)),
		MathNode::Binary { op, lhs, rhs } => {
			// (a<x)<b
			if let MathNode::Binary {
				op: inner, rhs: middle, ..
			} = lhs.as_ref()
				&& is_relation(*inner)
				&& is_relation(*op)
			{
				let left = truth(lhs, x, env, angle)?;
				let right = truth(
					&MathNode::binary(*op, middle.as_ref().clone(), rhs.as_ref().clone()),
					x,
					env,
					angle,
				)?;
				return Some(Box::new(move |t| left(t) && right(t)));
			}
			if matches!(op, BinaryOp::And | BinaryOp::Or) {
				let (l, r) = (truth(lhs, x, env, angle)?, truth(rhs, x, env, angle)?);
				return Some(if *op == BinaryOp::And {
					Box::new(move |t| l(t) && r(t))
				} else {
					Box::new(move |t| l(t) || r(t))
				});
			}
			let side = |n: &MathNode| nspire_math::eval::compile(n, x, env, angle).ok();
			let (l, r) = (side(lhs)?, side(rhs)?);
			let holds: fn(f64, f64) -> bool = match op {
				BinaryOp::Eq => |a, b| a == b,
				BinaryOp::Ne => |a, b| a != b && !a.is_nan() && !b.is_nan(),
				BinaryOp::Lt => |a, b| a < b,
				BinaryOp::Le => |a, b| a <= b,
				BinaryOp::Gt => |a, b| a > b,
				BinaryOp::Ge => |a, b| a >= b,
				_ => return None,
			};
			Some(Box::new(move |t| holds(l.eval(t), r.eval(t))))
		}
		_ => None,
	}
}

/// The ends of `a<x≤b`, `x=c`, `x≥a` and `x<b` within a period from 0 on.
fn span(n: MathNode, x: &MathNode, period: MathNode) -> Option<((MathNode, bool), (MathNode, bool))> {
	let start = (MathNode::int(0), true);
	if n == MathNode::Constant(Constant::True) {
		return Some((start, (period, false)));
	}
	let MathNode::Binary { op, lhs, rhs } = n else {
		return None;
	};
	let closed = matches!(op, BinaryOp::Le | BinaryOp::Ge);
	if let MathNode::Binary {
		op: BinaryOp::Lt | BinaryOp::Le,
		lhs: lo,
		rhs: middle,
	} = lhs.as_ref()
	{
		let lo_closed = matches!(lhs.as_ref(), MathNode::Binary { op: BinaryOp::Le, .. });
		return (**middle == *x && matches!(op, BinaryOp::Lt | BinaryOp::Le))
			.then(|| ((lo.as_ref().clone(), lo_closed), (*rhs, closed)));
	}
	if *lhs != *x {
		return None;
	}
	match op {
		BinaryOp::Eq => Some(((rhs.as_ref().clone(), true), (*rhs, true))),
		BinaryOp::Gt | BinaryOp::Ge => Some(((*rhs, closed), (period, false))),
		BinaryOp::Lt | BinaryOp::Le => Some((start, (*rhs, closed))),
		_ => None,
	}
}

fn equal_to(n: MathNode, x: &MathNode) -> Option<MathNode> {
	match n {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if *lhs == *x => Some(*rhs),
		_ => None,
	}
}

/// `x=a or x=b` as `x≠a and x≠b`.
fn negated(n: &MathNode, x: &MathNode) -> Option<MathNode> {
	match n {
		MathNode::Constant(Constant::False) => return Some(MathNode::Constant(Constant::True)),
		MathNode::Constant(Constant::True) => return Some(MathNode::Constant(Constant::False)),
		_ => {}
	}
	let mut alts = Vec::new();
	split_or(n, &mut alts);
	alts.into_iter()
		.map(|a| equal_to(a, x).map(|v| MathNode::binary(BinaryOp::Ne, x.clone(), v)))
		.collect::<Option<Vec<_>>>()?
		.into_iter()
		.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
}

/// `r` as a fraction with small numbers.
fn small_ratio(r: f64) -> Option<(u64, u64)> {
	(1..=60u64).find_map(|q| {
		let p = r * q as f64;
		((p - p.round()).abs() < 1e-9 * p.max(1.0) && p.round() >= 1.0 && p < 1e6).then(|| (p.round() as u64, q))
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn ratios_of_rates() {
		assert_eq!(small_ratio(1.5), Some((3, 2)));
		assert_eq!(small_ratio(1.0 / 3.0), Some((1, 3)));
		assert_eq!(small_ratio(std::f64::consts::SQRT_2), None);
	}
}
