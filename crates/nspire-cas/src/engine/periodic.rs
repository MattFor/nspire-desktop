//! Inequalities with trigonometric functions. The engine answers them for one period from 0 on: the answer here holds
//! for all, with an arbitrary integer as TI writes it, after a comparison with the entry at many points.

use super::calculus::{AngleUse, DEPTH, angle_use, angular, half_turn, holds, is_integral, to_radians};
use super::places::{Places, far_out};
use super::ranged::Ranged;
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

/// A bound of the unknown, and whether it is a solution itself.
type Bound = (bool, MathNode);

/// How often an entry is compared with its answer.
const SAMPLES: u32 = 400;

impl GiacCas {
	/// The answer to `solve(inequality,x)`, `solve(…≠…,x)` and `zeros(f,x)` with sin, cos or tan of `x`; `None` for
	/// other entries.
	pub(super) fn trigonometric(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let found = self.periodic_answer(n, s)?;
		if found.is_some() || s.angle == AngleMode::Radian {
			return Ok(found);
		}
		// Giac must not see the entry in Degree mode: 1.9 crashes on every trigonometric equation there.
		let body = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				..
			} => lhs,
			_ => n,
		};
		let asks = self.asks_for_angles(body);
		Ok(asks.then(|| self.searched_between(n, s).unwrap_or_else(|| unsolved(n))))
	}

	/// Whether `n` is a solve or zeros call with a trigonometric function of an unknown.
	pub(super) fn asks_for_angles(&self, n: &MathNode) -> bool {
		let MathNode::Call { name, args } = n else { return false };
		let [what, unknowns] = args.as_slice() else {
			return false;
		};
		let of = |n: &MathNode| {
			holds(n, &|c| {
				matches!(c, MathNode::Symbol(_))
					&& (c == unknowns || matches!(unknowns, MathNode::List(l) if l.contains(c)))
			})
		};
		matches!(name.to_lowercase().as_str(), "solve" | "csolve" | "zeros" | "czeros")
			&& holds(&self.with_definitions(what, DEPTH), &|c| {
				matches!(c, MathNode::Call { name, args } if args.iter().any(of)
						&& matches!(angle_use(name), Some(AngleUse::Argument)))
			})
	}

	fn periodic_answer(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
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
		if let [what, MathNode::List(unknowns)] = args.as_slice() {
			let mut inner = Vec::new();
			split_and(what, &mut inner);
			let (equations, beside): (Vec<_>, Vec<_>) =
				inner.into_iter().partition(|p| !is_comparison(p) || is_equation(p));
			if beside.is_empty() && conds.is_empty() {
				return self.trigonometric_system(name, what, unknowns, s);
			}
			let equations = equations.into_iter().cloned();
			let Some(what) = equations.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) else {
				return Ok(None);
			};
			let conds: Vec<_> = conds.into_iter().chain(beside).collect();
			return self.system_between(name, &what, unknowns, &conds, s);
		}
		let [what, x @ MathNode::Symbol(v)] = args.as_slice() else {
			return Ok(None);
		};
		let of_x = |n: &MathNode| holds(n, &|c| matches!(c, MathNode::Symbol(o) if name_key(o) == name_key(v)));
		let trig = |c: &MathNode| {
			matches!(c, MathNode::Call { name, args } if args.iter().any(of_x)
			&& matches!(angle_use(name), Some(AngleUse::Argument)))
		};
		if self.find(v).is_some() {
			return Ok(None);
		}
		let what = self.with_definitions(what, DEPTH);
		if !holds(&what, &trig) {
			return Ok(None);
		}
		// solve(d(sin(x),x)=0,x): the derivative itself. solve(sin(x)=0 and x>1,x): the bound beside the equation.
		let whole = &self.with_calculus_done(&what, v, s)?;
		let what_typed = what;
		let mut bounds = Vec::new();
		let mut angled = Vec::new();
		let mut all = Vec::new();
		split_and(whole, &mut all);
		for p in all {
			if !lone_bounds(p, v, &mut bounds) {
				angled.push(p);
			}
		}
		let bare = conds.is_empty();
		let mut conds = conds;
		conds.extend(bounds.iter());
		let parts = angled;
		let Some(what) = parts
			.iter()
			.map(|p| (*p).clone())
			.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
		else {
			return Ok(None);
		};
		let what = &what;
		if conds.is_empty() && matches!(name.to_lowercase().as_str(), "fmin" | "fmax") {
			return self.periodic_extremum(what, x, name.eq_ignore_ascii_case("fmax"), s);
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
		let angled = || parts.iter().filter(|p| holds(p, &trig));
		let lower_name = name.to_lowercase();
		let zeros = matches!(lower_name.as_str(), "zeros" | "czeros");
		let command = match lower_name.as_str() {
			"zeros" | "solve" => "solve",
			"czeros" | "csolve" => "cSolve",
			_ => return Ok(None),
		};
		if s.angle != AngleMode::Radian
			&& !matches!(what, MathNode::List(_))
			&& (zeros || angled().all(|p| !holds(p, &unequal)))
		{
			let entry = if zeros {
				MathNode::binary(BinaryOp::Eq, what.clone(), MathNode::int(0))
			} else {
				what.clone()
			};
			let found = self.through_radian_unknown(command, &entry, &conds, x, s)?;
			return Ok(if zeros {
				found.and_then(|r| values_of(&r, x))
			} else {
				found
			});
		}
		let (lower, upper) = bounds_of(&conds, v);
		// Between two numbers the engine lists the solutions, but for a letter beside x.
		let plain = |n: &MathNode| free_names(n).iter().all(|k| *k == name_key(v));
		let listed =
			lower.is_some() && upper.is_some() && plain(what) && conds.iter().filter(|c| of_x(c)).all(|c| plain(c));
		if zeros {
			if listed || matches!(what, MathNode::List(_)) {
				return Ok(None);
			}
			let zero = MathNode::binary(BinaryOp::Eq, what.clone(), MathNode::int(0));
			let mut entry = MathNode::call(command, vec![zero, x.clone()]);
			let all = conds.iter().map(|c| (*c).clone());
			if let Some(all) = all.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) {
				entry = MathNode::binary(BinaryOp::With, entry, all);
			}
			let Ok(r) = self.engine_answer(&entry, s) else {
				return Ok(None);
			};
			return Ok(if r == MathNode::Constant(Constant::False) {
				None
			} else if r == unsolved(&entry) {
				Some(n.clone())
			} else {
				values_of(&r, x)
			});
		}
		if command != "solve" {
			return Ok(None);
		}
		if parts.len() > 1 && parts.iter().any(|p| is_equation(p)) {
			return match self.common_solutions(&parts, x, s)? {
				Some(r) if !conds.is_empty() && counted(&r) => self.within(&r, x, &conds, s),
				r => Ok(r),
			};
		}
		if !angled().any(|p| holds(p, &unequal)) {
			if conds.is_empty()
				&& self.assumed.is_empty()
				&& let Some(r) = self.abs_of_waves(what, x, s)?
			{
				return Ok(Some(r));
			}
			let beside = conds
				.iter()
				.any(|c| matches!(c, MathNode::Binary { op: BinaryOp::Ne, .. }));
			if listed || lower.is_none() && upper.is_none() && !beside {
				return if bare && *whole != what_typed {
					self.symbolic(&MathNode::call(name, vec![whole.clone(), x.clone()]), s)
						.map(Some)
				} else {
					Ok(None)
				};
			}
			let Ok(r) = self.engine_answer(&MathNode::call("solve", vec![what.clone(), x.clone()]), s) else {
				return Ok(None);
			};
			if !counted(&r) {
				return Ok(None);
			}
			return match self.within(&r, x, &conds, s)? {
				Some(r) => self.with_free_factors(r, what, v, &conds, s).map(Some),
				None => Ok(None),
			};
		}
		if let MathNode::Binary {
			op: BinaryOp::Ne,
			lhs,
			rhs,
		} = what
		{
			let equal = MathNode::binary(BinaryOp::Eq, lhs.as_ref().clone(), rhs.as_ref().clone());
			let mut r = self.engine_answer(&MathNode::call("solve", vec![equal, x.clone()]), s)?;
			if let Ok(apart) = nspire_math::eval::compile(
				&MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
				v,
				&self.env(),
				s.angle,
			) {
				r = with_valueless(&r, x, &|at| {
					self.number(at, s).is_some_and(|t| !apart.eval(t).is_finite())
				});
			}
			return Ok(negated(&r, x).map(|r| {
				conds
					.iter()
					.fold(r, |r, c| MathNode::binary(BinaryOp::And, r, (*c).clone()))
			}));
		}
		let period = self.period(what, v, s);
		if let Some(period) = &period
			&& let Some(spans) = self.one_period(what, x, period, s)
		{
			let closed = |b: &MathNode| {
				conds.iter().any(|c| {
					matches!(c, MathNode::Binary { op: BinaryOp::Le | BinaryOp::Ge, lhs, rhs }
						if lhs.as_ref() == b || rhs.as_ref() == b)
				})
			};
			let bound = |b: Option<MathNode>| b.map(|b| (closed(&b), b));
			let r = self.general(spans, x, period, (bound(lower), bound(upper)), s)?;
			let all = conds.iter().map(|c| (*c).clone());
			// cos(x)<3 holds wherever the bounds do.
			return match all.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) {
				Some(all) if r == MathNode::Constant(Constant::True) => self
					.expression(&MathNode::call(name, vec![all, x.clone()]), s)
					.map(Some),
				_ => Ok(Some(r)),
			};
		}
		if s.angle != AngleMode::Radian {
			return self.through_radian_unknown(command, what, &conds, x, s);
		}
		if !bare || !free_names(whole).iter().all(|f| *f == name_key(v)) {
			return Ok(None);
		}
		// Not periodic: the engine's answer if it is one, else the inequality as typed.
		match self.engine_answer_unchecked(body, s) {
			Err(e) if e.code() == 180 => Err(e),
			// x+sin(x)>0 stays: its end 0 would come as 2.6ᴇ−27.
			Ok(r)
				if (contains_float(whole) || !contains_float(&r))
					&& self.same_truth(whole, &r, v, (-60.0, 60.0), &[], s) =>
			{
				Ok(Some(r))
			}
			_ => Ok(Some(whole.clone())),
		}
	}

	/// `n` with its derivatives, limits, integrals and sums over `x` worked out.
	pub(super) fn with_calculus_done(
		&mut self,
		n: &MathNode,
		x: &str,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		if binder(n) && integrals::over(n, x) {
			return match self.engine_answer(n, s) {
				Err(e) if e.code() == 180 => Err(e),
				r => Ok(r.unwrap_or_else(|_| n.clone())),
			};
		}
		map_children(n, |c| self.with_calculus_done(c, x, s))
	}

	/// The solutions of an equation in Degree or Gradian mode, found in radians: the engine loses solutions in its
	/// degree mode, and Giac 1.9 crashes there. `None` when it has no answer in radians.
	fn through_radian_unknown(
		&mut self,
		command: &str,
		eq: &MathNode,
		conds: &[&MathNode],
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let mut radian = *s;
		radian.angle = AngleMode::Radian;
		let Some(turned) = self.with_radian_bounds(eq, v, s, &radian) else {
			return Ok(None);
		};
		let mut entry = MathNode::call(command, vec![turned, x.clone()]);
		let mut all: Option<MathNode> = None;
		for c in conds {
			let Some(c) = self.with_radian_bounds(c, v, s, &radian) else {
				return Ok(None);
			};
			all = Some(match all {
				Some(a) => MathNode::binary(BinaryOp::And, a, c),
				None => c,
			});
		}
		if let Some(all) = all {
			entry = MathNode::binary(BinaryOp::With, entry, all);
		}
		match self.symbolic(&entry, &radian) {
			Err(e) if e.code() == 180 => Err(e),
			Err(_) => Ok(None),
			Ok(r) => {
				let r = self.solutions_in_units(&r, std::slice::from_ref(x), s, &radian)?;
				let entry = MathNode::call(command, vec![eq.clone(), x.clone()]);
				Ok(r.map(|r| self.with_plain_numbers(&entry, distinct(&r), s)))
			}
		}
	}

	/// The solutions of an entry whose unknowns were in radians.
	pub(super) fn solutions_in_units(
		&mut self,
		n: &MathNode,
		unknowns: &[MathNode],
		s: &DisplaySettings,
		radian: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let MathNode::Binary { op, lhs, rhs } = n else {
			return Ok(matches!(n, MathNode::Constant(Constant::True | Constant::False)).then(|| n.clone()));
		};
		if matches!(op, BinaryOp::And | BinaryOp::Or) {
			let a = self.solutions_in_units(lhs, unknowns, s, radian)?;
			let b = self.solutions_in_units(rhs, unknowns, s, radian)?;
			return Ok(a.zip(b).map(|(a, b)| MathNode::binary(*op, a, b)));
		}
		let unknown = |n: &MathNode| holds(n, &|c| unknowns.contains(c));
		if !unknown(n) {
			return Ok(Some(n.clone()));
		}
		if !unknowns.contains(lhs) || unknown(rhs) {
			return Ok(None);
		}
		let unit = half_turn(s.angle);
		let per_pi = MathNode::binary(BinaryOp::Div, unit.clone(), MathNode::Constant(Constant::Pi));
		let mut at = MathNode::binary(BinaryOp::Mul, rhs.as_ref().clone(), per_pi);
		let angles = holds(&at, &angular);
		if !angles {
			at = MathNode::call("factor", vec![at]);
		}
		let mut at = self.engine_answer_unchecked(&at, radian)?;
		if angles {
			at = self.in_units(&at, &unit, radian)?;
		}
		Ok(Some(MathNode::binary(*op, lhs.as_ref().clone(), at)))
	}

	/// As `with_radian_unknown`, with bounds of the unknown itself (0≤x≤360) as bounds in radians.
	fn with_radian_bounds(
		&mut self,
		n: &MathNode,
		x: &str,
		s: &DisplaySettings,
		radian: &DisplaySettings,
	) -> Option<MathNode> {
		let is_x = |n: &MathNode| matches!(n, MathNode::Symbol(v) if name_key(v) == name_key(x));
		let of_x = |n: &MathNode| holds(n, &is_x);
		if let MathNode::Binary { op, lhs, rhs } = n {
			if matches!(op, BinaryOp::And | BinaryOp::Or) {
				let a = self.with_radian_bounds(lhs, x, s, radian)?;
				return Some(MathNode::binary(*op, a, self.with_radian_bounds(rhs, x, s, radian)?));
			}
			let bound = |me: &mut Self, b: &MathNode| {
				let turns = MathNode::binary(BinaryOp::Div, MathNode::Constant(Constant::Pi), half_turn(s.angle));
				let b = to_radians(&MathNode::binary(BinaryOp::Mul, b.clone(), turns), &half_turn(s.angle));
				me.engine_answer_unchecked(&b, radian).ok()
			};
			if is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
				if is_x(lhs) && !of_x(rhs) {
					let b = bound(self, rhs)?;
					return Some(MathNode::binary(*op, lhs.as_ref().clone(), b));
				}
				if is_x(rhs) && !of_x(lhs) {
					let b = bound(self, lhs)?;
					return Some(MathNode::binary(*op, b, rhs.as_ref().clone()));
				}
				// (0≤x)≤360
				if let MathNode::Binary {
					op: first, rhs: middle, ..
				} = lhs.as_ref()
					&& is_relation(*first)
					&& is_x(middle)
					&& !of_x(rhs)
				{
					let first = self.with_radian_bounds(lhs, x, s, radian)?;
					let b = bound(self, rhs)?;
					return Some(MathNode::binary(*op, first, b));
				}
			}
		}
		self.with_radian_unknown(n, x, s, radian)
	}

	/// `n` with its unknown in radians.
	fn with_radian_unknown(
		&mut self,
		n: &MathNode,
		x: &str,
		s: &DisplaySettings,
		radian: &DisplaySettings,
	) -> Option<MathNode> {
		self.with_radian_unknowns(n, &[&x.to_owned()], s, radian)
	}

	pub(super) fn with_radian_unknowns(
		&mut self,
		n: &MathNode,
		unknowns: &[&String],
		s: &DisplaySettings,
		radian: &DisplaySettings,
	) -> Option<MathNode> {
		let units = MathNode::binary(BinaryOp::Div, half_turn(s.angle), MathNode::Constant(Constant::Pi));
		let turned = unknowns.iter().fold(n.clone(), |n, x| {
			let there = MathNode::binary(BinaryOp::Mul, MathNode::sym(x.as_str()), units.clone());
			substitute(&n, x, &there)
		});
		self.plain_angles(&to_radians(&turned, &half_turn(s.angle)), radian)
	}

	/// Where a periodic `f` is least or greatest, for every period; `None` when `f` is not periodic, or its slope is
	/// not zero there.
	fn periodic_extremum(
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
		self.every_period(places, &period, x, s).map(Some)
	}

	/// The answer `r` of a trigonometric equation without the solutions at which the entry has no value or another one,
	/// as x=2*@n1*π+π of sin(x)+√(cos(x))=1. The entry as typed in place of `false` where it has a solution.
	pub(super) fn checked_waves(
		&mut self,
		n: &MathNode,
		r: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let (body, given) = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => (lhs.as_ref(), Some(rhs.as_ref())),
			n => (n, None),
		};
		let MathNode::Call { name, args } = body else {
			return Ok(None);
		};
		let [what, x @ MathNode::Symbol(v)] = args.as_slice() else {
			return Ok(None);
		};
		let none = *r == MathNode::Constant(Constant::False);
		let complex = name.eq_ignore_ascii_case("csolve");
		if !(name.eq_ignore_ascii_case("solve") || complex && counted(r))
			|| !self.assumed.is_empty()
			|| none && given.is_some()
			|| *r == unsolved(n)
			|| !self.asks_for_angles(body)
		{
			return Ok(None);
		}
		let what = self.with_definitions(what, DEPTH);
		let MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} = &what
		else {
			return Ok(None);
		};
		if none {
			if free_names(&what).iter().any(|f| *f != name_key(v)) {
				return Ok(None);
			}
			let env = self.env();
			let side = |n: &MathNode| nspire_math::eval::compile(n, v, &env, s.angle).ok();
			let (Some(left), Some(right), Some(half)) = (side(lhs), side(rhs), self.number(&half_turn(s.angle), s))
			else {
				return Ok(None);
			};
			// How far the sides are apart, beside their size.
			let apart = |t: f64| {
				let (a, b) = (left.eval(t), right.eval(t));
				(a - b) / (1.0 + a.abs().max(b.abs()))
			};
			return Ok(has_root(&apart, -4.0 * half, 4.0 * half).then(|| unsolved(n)));
		}
		if !counted(r) && given.is_none() {
			// sin(x)/cos(x/2)=0 with x=0 alone: what holds once holds in each period.
			let once = equal_to(r.clone(), x).is_some() && self.period(&what, v, s).is_some();
			return Ok(once.then(|| unsolved(n)));
		}
		let mut alts = Vec::new();
		split_or(r, &mut alts);
		let Some(kept) = self.only_solutions(alts.clone(), x, &what, complex, s)? else {
			return Ok(Some(unsolved(n)));
		};
		let same = kept == alts;
		let left = kept.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
		let Some(left) = left else {
			return Ok(Some(unsolved(n)));
		};
		// x>0 beside the solution: the bounds are in it.
		let bounded = |c: &MathNode| {
			matches!(c, MathNode::Binary { op, .. } if is_relation(*op) || *op == BinaryOp::Ne)
				&& free_names(c).contains(&name_key(v))
		};
		if let Some(given) = given
			&& holds(&left, &|c| equal_to(c.clone(), x).is_some_and(|at| counted(&at)))
			&& !holds(&left, &bounded)
		{
			let mut conds = Vec::new();
			split_and(given, &mut conds);
			return self.within(&left, x, &conds, s);
		}
		Ok((!same).then(|| sort_solutions(left, s)))
	}

	/// abs(sin(x))=1: the engine says false. Each choice of signs is an equation without `abs`; the places are those of
	/// one period at which the entry holds. An entry with a choice that has no such answer stays as typed.
	fn abs_of_waves(
		&mut self,
		what: &MathNode,
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(None) };
		// √((sin(x))^2) is an abs too.
		let root = |c: &MathNode| matches!(c, MathNode::Call { name, .. } if name == nspire_math::SQRT);
		let what = &if holds(what, &root) {
			match self.engine_answer(what, s) {
				// √(cos(x)-1)
				Err(e) if e.code() == 800 => {
					let MathNode::Binary { lhs, rhs, .. } = what else {
						return Ok(None);
					};
					let MathNode::Call { args, .. } = lhs.as_ref() else {
						return Ok(None);
					};
					if !root(lhs) || **rhs != MathNode::int(0) {
						return Ok(None);
					}
					let zero = MathNode::binary(BinaryOp::Eq, args[0].clone(), MathNode::int(0));
					let r = self.engine_answer(&MathNode::call("solve", vec![zero, x.clone()]), s);
					return r.map(Some);
				}
				r => r?,
			}
		} else {
			what.clone()
		};
		let abs = |c: &MathNode| match c {
			MathNode::Call { name, args } if name.eq_ignore_ascii_case("abs") && args.len() == 1 => {
				free_names(&args[0]).contains(&name_key(v)).then(|| args[0].clone())
			}
			_ => None,
		};
		let mut inner: Vec<(MathNode, MathNode)> = Vec::new();
		visit(what, &mut |c| {
			if let Some(u) = abs(c)
				&& !inner.iter().any(|(_, o)| *o == u)
			{
				inner.push((c.clone(), u));
			}
		});
		if inner.is_empty() || !is_equation(what) {
			return Ok(None);
		}
		let typed = unsolved(&MathNode::call("solve", vec![what.clone(), x.clone()]));
		if inner.len() > 4 {
			return Ok(Some(typed));
		}
		// sin(abs(x))=1: the places x≥0 of sin(x)=1, and the same below 0.
		if let [(node, u)] = &inner[..]
			&& u == x
			&& !free_names(&pieces::replaced(what, node, &MathNode::int(0))).contains(&name_key(v))
		{
			let part = pieces::replaced(what, node, x);
			let r = self.engine_answer(&MathNode::call("solve", vec![part, x.clone()]), s)?;
			let right = MathNode::binary(BinaryOp::Ge, x.clone(), MathNode::int(0));
			if counted(&r)
				&& let Some(r) = self.within(&r, x, &[&right], s)?
			{
				let mut alts = Vec::new();
				split_or(&r, &mut alts);
				for a in alts.clone() {
					let (eq, cond) = match a {
						MathNode::Binary {
							op: BinaryOp::And,
							lhs,
							rhs,
						} => (*lhs, Some(*rhs)),
						a => (a, None),
					};
					let Some(at) = equal_to(eq, x) else {
						return Ok(Some(typed));
					};
					let at = self.engine_answer(&MathNode::negate(at), s)?;
					let eq = MathNode::binary(BinaryOp::Eq, x.clone(), at);
					alts.push(match cond {
						Some(c) => MathNode::binary(BinaryOp::And, eq, c),
						None => eq,
					});
				}
				return Ok(alts.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b)));
			}
		}
		let numbered = self.constants;
		let whole = self.period(what, v, s);
		let turn = whole.as_ref().map_or(0.0, |p| p.1);
		let mut found = Vec::new();
		let mut places: Vec<(MathNode, f64)> = Vec::new();
		let mut everywhere = Vec::new();
		let near_equal = |a: f64, b: f64| (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()));
		let insides = (inner.iter())
			.map(|(_, u)| nspire_math::eval::compile(u, v, &self.env(), s.angle).ok())
			.collect::<Option<Vec<_>>>();
		let Some(insides) = insides else {
			return Ok(Some(typed));
		};
		// ℯ^(x)-10^9 is not 0 in doubles at ln(10^9): a root counts where each abs has the sign of its case, but for the
		// rounding of the root.
		let is_root = |signs: u32, at: f64| {
			insides.iter().enumerate().all(|(k, u)| {
				let sign = if signs >> k & 1 == 0 { 1.0 } else { -1.0 };
				[0.0, -8.0, 8.0]
					.iter()
					.any(|d| sign * u.eval(at + d * f64::EPSILON * at.abs()) >= 0.0)
			})
		};
		for signs in 0..1u32 << inner.len() {
			let signed = |k: usize, u: &MathNode| match signs >> k & 1 {
				0 => u.clone(),
				_ => MathNode::negate(u.clone()),
			};
			let mut part = what.clone();
			for (k, (node, u)) in inner.iter().enumerate() {
				part = pieces::replaced(&part, node, &signed(k, u));
			}
			let r = self.engine_answer(&MathNode::call("solve", vec![part, x.clone()]), s)?;
			match r {
				MathNode::Constant(Constant::False) => {}
				MathNode::Constant(Constant::True) => everywhere.push(signs),
				r if whole.is_none() => {
					let mut more = Vec::new();
					split_or(&r, &mut more);
					more.retain(|a| {
						let at = equal_to(a.clone(), x).filter(|at| count_in(at).is_none());
						at.and_then(|at| self.number(&at, s))
							.is_none_or(|at| is_root(signs, at))
					});
					found.extend(more);
				}
				r => match self.places(v, &r, turn, s) {
					Some(more) => places.extend(more.into_iter().filter(|(_, at)| is_root(signs, *at))),
					None => return Ok(Some(typed)),
				},
			}
		}
		self.constants = numbered;
		let Some((period, _)) = whole else {
			let general = found.iter().any(counted);
			if !general {
				return Ok(None);
			}
			// A case of abs(x) knows its own places without a value only: the whole entry tells all.
			let bare = found.into_iter().map(|a| {
				let mut own = Vec::new();
				split_and(&a, &mut own);
				let read = count_in(own[0]).is_some_and(|k| families::Counts::read(&own[1..], &k).is_some());
				if read { own[0].clone() } else { a }
			});
			let found = self.only_solutions(bare.collect(), x, what, false, s)?;
			let common = found.and_then(|f| self.common_form(f, x, s));
			return Ok(Some(common.unwrap_or(typed)));
		};
		places.sort_by(|a, b| a.1.total_cmp(&b.1));
		places.dedup_by(|a, b| (a.1 - b.1).abs() < 1e-9 * turn);
		// abs(sin(x))=sin(x) holds where sin(x)≥0.
		if let [signs] = everywhere[..]
			&& let [(_, u)] = &inner[..]
		{
			let op = if signs == 0 { BinaryOp::Ge } else { BinaryOp::Le };
			let stretch = MathNode::binary(op, u.clone(), MathNode::int(0));
			let Some(within) = compared(&stretch, v, &self.env(), s.angle, near_equal) else {
				return Ok(Some(typed));
			};
			if places.iter().all(|p| within(p.1)) {
				return self
					.engine_answer(&MathNode::call("solve", vec![stretch, x.clone()]), s)
					.map(Some);
			}
		}
		if !everywhere.is_empty() {
			return Ok(Some(typed));
		}
		// ±π/2 beside 2*@n1*π are π/2 beside @n1*π.
		let near = 1e-9 * turn;
		let repeats = |m: usize| {
			places.iter().all(|(_, p)| {
				let next = p + turn / m as f64;
				places.iter().any(|(_, q)| {
					let d = (next - q).rem_euclid(turn);
					d < near || turn - d < near
				})
			})
		};
		let shorter = (2..=places.len())
			.rev()
			.find(|m| places.len().is_multiple_of(*m) && repeats(*m))
			.unwrap_or(1);
		let half = 0.5 * turn / shorter as f64;
		places.retain(|(_, p)| *p > near - half && *p < half + near);
		let period = MathNode::binary(BinaryOp::Div, period, MathNode::int(shorter as u64));
		let period = self.engine_answer(&period, s)?;
		self.every_period(places.into_iter().map(|p| p.0).collect(), &period, x, s)
			.map(Some)
	}

	/// The solutions `found` of an equation without a period, abs(sin(x))*(x-1)=0, each one time.
	fn common_form(&self, found: Vec<MathNode>, x: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let mut kept: Vec<(MathNode, Vec<f64>, Vec<MathNode>)> = Vec::new();
		for a in found {
			let mut own = Vec::new();
			split_and(&a, &mut own);
			let at = equal_to(own[0].clone(), x)?;
			let (values, conds): (Vec<f64>, Vec<MathNode>) = match count_in(&at) {
				None => (vec![self.number(&at, s)?], Vec::new()),
				Some(count) => {
					let place = |k| {
						let k = MathNode::binary(BinaryOp::Sub, MathNode::int(k), MathNode::int(3));
						self.number(&substitute(&at, &count, &k), s)
					};
					let conds = own[1..].iter().map(|c| substitute(c, &count, &MathNode::sym("n")));
					((0..7).map(place).collect::<Option<_>>()?, conds.collect())
				}
			};
			let known = |(_, o, c): &(MathNode, Vec<f64>, Vec<MathNode>)| {
				let near = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-9 * (1.0 + a.abs());
				o.len() == values.len() && *c == conds && o.iter().zip(&values).all(near)
			};
			if !kept.iter().any(known) {
				kept.push((a, values, conds));
			}
		}
		let all = kept.into_iter().map(|k| k.0);
		let all = all.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
		Some(all.unwrap_or(MathNode::Constant(Constant::False)))
	}

	/// `x=at` for each place, and a whole number of periods beside it.
	fn every_period(
		&mut self,
		places: Vec<MathNode>,
		period: &MathNode,
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let count = self.fresh_count();
		let mut parts = Vec::new();
		for at in places {
			let turns = MathNode::binary(BinaryOp::Mul, period.clone(), count.clone());
			let mut sum = MathNode::binary(BinaryOp::Add, turns, at);
			if s.angle != AngleMode::Radian && !holds(&sum, &angular) {
				sum = MathNode::call("factor", vec![sum]);
			}
			let at = self.engine_answer(&sum, s)?;
			parts.push(MathNode::binary(BinaryOp::Eq, x.clone(), at));
		}
		Ok(parts
			.into_iter()
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or(MathNode::Constant(Constant::False)))
	}

	/// The solutions of sin(x)=0 and cos(x)=1: those of the first equation at which the other parts hold too. The
	/// engine compares the general solutions as texts, and finds none in common.
	fn common_solutions(
		&mut self,
		parts: &[&MathNode],
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let whole = parts.iter().skip(1).fold(parts[0].clone(), |a, b| {
			MathNode::binary(BinaryOp::And, a, (*b).clone())
		});
		let Some((period, turn)) = self.period(&whole, v, s) else {
			return Ok(None);
		};
		let Some(k) = parts.iter().position(|p| is_equation(p)) else {
			return Ok(None);
		};
		let Ok(r) = self.engine_answer(&MathNode::call("solve", vec![parts[k].clone(), x.clone()]), s) else {
			return Ok(None);
		};
		if r == MathNode::Constant(Constant::False) {
			return Ok(Some(r));
		}
		let Some(mut places) = self.places(v, &r, turn, s) else {
			return Ok(None);
		};
		let env = self.env();
		for p in parts.iter().enumerate().filter(|(j, _)| *j != k).map(|p| p.1) {
			let MathNode::Binary { op, lhs, rhs } = p else {
				return Ok(None);
			};
			let side = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
			let Ok(side) = nspire_math::eval::compile(&side, v, &env, s.angle) else {
				return Ok(None);
			};
			if !is_relation(*op) && !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
				return Ok(None);
			}
			places.retain(|(_, at)| {
				let d = side.eval(*at);
				let d = if d.abs() < 1e-9 { 0.0 } else { d };
				match op {
					BinaryOp::Eq => d == 0.0,
					BinaryOp::Ne => d != 0.0,
					BinaryOp::Lt => d < 0.0,
					BinaryOp::Le => d <= 0.0,
					BinaryOp::Gt => d > 0.0,
					_ => d >= 0.0,
				}
			});
		}
		let places = places.into_iter().map(|p| p.0).collect();
		self.every_period(places, &period, x, s).map(Some)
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
		let mut places = self.places(x, flat, turn, s)?;
		let best = places.iter().map(|p| g(p.1)).fold(f64::NEG_INFINITY, f64::max);
		let least = best - 1e-9 * (1.0 + best.abs());
		let sampled = (0..SAMPLES).map(|k| g(turn * f64::from(k) / f64::from(SAMPLES)));
		if !best.is_finite() || sampled.fold(f64::NEG_INFINITY, f64::max) > best + 1e-9 * (1.0 + best.abs()) {
			return None;
		}
		places.retain(|p| g(p.1) >= least);
		Some(places.into_iter().map(|p| p.0).collect())
	}

	/// The solutions within half a period of 0, in ascending order.
	fn places(&self, x: &str, solutions: &MathNode, turn: f64, s: &DisplaySettings) -> Option<Vec<(MathNode, f64)>> {
		let mut alts = Vec::new();
		split_or(solutions, &mut alts);
		let mut places: Vec<(MathNode, f64)> = Vec::new();
		for a in alts {
			let at = equal_to(a, &MathNode::sym(x))?;
			let count = count_in(&at)?;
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
		places.sort_by(|a, b| a.1.total_cmp(&b.1));
		Some(places)
	}

	/// A new arbitrary integer.
	pub(super) fn fresh_count(&mut self) -> MathNode {
		self.constants.1 += 1;
		MathNode::Symbol(format!("{}{}", nspire_math::chars::ARB_INT, self.constants.1))
	}

	/// The period of `n` in `x`, which stands in trigonometric functions alone: its node and its value.
	pub(super) fn period(&mut self, n: &MathNode, x: &str, s: &DisplaySettings) -> Option<(MathNode, f64)> {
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
		if !free_names(n).contains(&name_key(x)) {
			return true;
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
		if let Some(spans) = self.engine_period(what, x, period, s)
			&& self.fits(&spans, what, v, period.1, s)
		{
			return Some(spans);
		}
		// Of an equation with a condition inside, when(sin(x)>0,1,0)=1, the places are the question itself.
		if is_equation(what) {
			return None;
		}
		// Giac 1.9 has no answer for an inequality, but for its equation.
		let mut relations = Vec::new();
		let shape = inequalities::shape(what, v, &mut relations)?;
		let mut roots = self.critical_points(&mut relations, x, Some(period.1), s).ok()??;
		if roots.first().is_none_or(|r| r.1 > 1e-9 * period.1) {
			roots.insert(0, (MathNode::int(0), 0.0));
		}
		roots.push(period.clone());
		let parts = self.parts(&shape, &relations, &roots, v, s)?;
		let mut spans = Vec::new();
		for (k, pair) in roots.windows(2).enumerate() {
			let end = |r: &(MathNode, f64), closed: bool| End {
				at: r.0.clone(),
				value: r.1,
				closed,
			};
			let next = k + 2 < roots.len() && parts[2 * k + 3];
			if parts[2 * k + 2] {
				spans.push(Span {
					lo: end(&pair[0], parts[2 * k + 1]),
					hi: end(&pair[1], next),
				});
			} else if parts[2 * k + 1] {
				spans.push(Span {
					lo: end(&pair[0], true),
					hi: end(&pair[0], true),
				});
			}
		}
		self.fits(&spans, what, v, period.1, s).then_some(spans)
	}

	/// The engine's solutions from 0 to one period on.
	fn engine_period(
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
		Some(spans)
	}

	/// Whether `what` holds in the spans of a period and nowhere else.
	fn fits(&self, spans: &[Span], what: &MathNode, x: &str, period: f64, s: &DisplaySettings) -> bool {
		let env = self.env();
		let Some(truth) = truth(what, x, &env, s.angle) else {
			return false;
		};
		let inside = |t: f64| {
			let t = t.rem_euclid(period);
			spans.iter().any(|p| p.lo.value <= t && t <= p.hi.value)
		};
		let near = |t: f64| {
			let t = t.rem_euclid(period);
			spans
				.iter()
				.flat_map(|p| [p.lo.value, p.hi.value])
				.any(|e| ((e - t) / period + 1e-6).rem_euclid(1.0) < 2e-6)
		};
		(0..SAMPLES)
			.map(|k| period * (f64::from(k) * 2.0 / f64::from(SAMPLES) * 1.618_034 - 1.0))
			.all(|t| near(t) || inside(t) == truth(t))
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
		(lower, upper): (Option<Bound>, Option<Bound>),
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
		// As TI: the interval that ends within half a period of 0.
		for p in &mut joined {
			if p.hi.value > 0.5 * period.1 * (1.0 + 1e-9) {
				for end in [&mut p.lo, &mut p.hi] {
					end.at = MathNode::binary(BinaryOp::Sub, end.at.clone(), period.0.clone());
					end.value -= period.1;
				}
			}
		}
		// A bound goes into the end of the interval when both are open or both closed, else it stands beside it.
		let beside = |lo: bool, hi: bool| {
			let lo = lower.as_ref().filter(|_| lo);
			let hi = upper.as_ref().filter(|_| hi);
			let op = |closed: bool| if closed { BinaryOp::Le } else { BinaryOp::Lt };
			match (lo, hi) {
				(Some((a, lo)), Some((b, hi))) => {
					let from = MathNode::binary(op(*a), lo.clone(), x.clone());
					Some(MathNode::binary(op(*b), from, hi.clone()))
				}
				(Some((a, lo)), None) => {
					let op = if *a { BinaryOp::Ge } else { BinaryOp::Gt };
					Some(MathNode::binary(op, x.clone(), lo.clone()))
				}
				(None, Some((b, hi))) => Some(MathNode::binary(op(*b), x.clone(), hi.clone())),
				(None, None) => None,
			}
		};
		let with = |part: MathNode, bounds: Option<MathNode>| match bounds {
			Some(b) => MathNode::binary(BinaryOp::And, part, b),
			None => part,
		};
		let mut parts = Vec::new();
		for p in &joined {
			if gaps {
				let hole = at(self, &p.hi.at)?;
				parts.push(MathNode::binary(BinaryOp::Ne, x.clone(), hole));
				continue;
			}
			let mut lo = at(self, &p.lo.at)?;
			if (p.hi.value - p.lo.value).abs() < 1e-9 * period.1 {
				parts.push(with(MathNode::binary(BinaryOp::Eq, x.clone(), lo), beside(true, true)));
				continue;
			}
			let mut hi = at(self, &p.hi.at)?;
			let (mut lo_beside, mut hi_beside) = (true, true);
			if let Some((closed, b)) = &lower
				&& *closed == p.lo.closed
			{
				lo = MathNode::call("max", vec![b.clone(), lo]);
				lo_beside = false;
			}
			if let Some((closed, b)) = &upper
				&& *closed == p.hi.closed
			{
				hi = MathNode::call("min", vec![b.clone(), hi]);
				hi_beside = false;
			}
			let op = |closed: bool| if closed { BinaryOp::Le } else { BinaryOp::Lt };
			let from = MathNode::binary(op(p.lo.closed), lo, x.clone());
			let part = MathNode::binary(op(p.hi.closed), from, hi);
			parts.push(with(part, beside(lo_beside, hi_beside)));
		}
		let join = if gaps { BinaryOp::And } else { BinaryOp::Or };
		let all = parts.into_iter().reduce(|a, b| MathNode::binary(join, a, b));
		let all = all.unwrap_or(MathNode::Constant(Constant::False));
		Ok(if gaps { with(all, beside(true, true)) } else { all })
	}

	/// Whether two relations of `x` hold at the same places: many in a range, and those by the ends that they and `marks`
	/// have. With an empty range these alone, and what rounding hides is no difference.
	pub(super) fn same_truth(
		&self,
		a: &MathNode,
		b: &MathNode,
		x: &str,
		(lo, hi): (f64, f64),
		marks: &[MathNode],
		s: &DisplaySettings,
	) -> bool {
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
		let (entry, answer) = (a, b);
		let (Some(a), Some(b)) = (truth(a, x, &env, s.angle), truth(b, x, &env, s.angle)) else {
			return false;
		};
		let unit = if s.angle == AngleMode::Radian { 1.0 } else { 57.0 };
		// An answer with some of its integers tells nothing past the range.
		let known = if counts.is_empty() { f64::INFINITY } else { unit * hi };
		let samples = if lo < hi { SAMPLES } else { 0 };
		let mut places = (0..samples).map(|k| unit * (lo + (hi - lo) * (f64::from(k) * 0.618_034).fract()));
		if places.any(|t| a(t) != b(t)) {
			return false;
		}
		// √(x^2-1)*x≥0 holds at −1 too, a*abs(x+2)>0 not at −2, and floor(x) jumps at whole numbers.
		// shortcut: such a single place at x=1/3 is missed; the zeros of each side would find it.
		let quarters = (-240..=240)
			.map(|k| f64::from(k) / 4.0)
			.filter(|t| (lo..=hi).contains(t));
		let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1.0 + a.abs());
		let near = |n| compared(n, x, &env, s.angle, close);
		let (Some(near_a), Some(near_b)) = (near(entry), near(answer)) else {
			return false;
		};
		let mut sides = Vec::new();
		visit(entry, &mut |c| {
			if let MathNode::Binary { op, lhs, rhs } = c
				&& (is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne))
			{
				sides.extend([lhs, rhs].into_iter().filter_map(|n| Ranged::of(n, x, &env, s.angle)));
			}
		});
		// Its places without a value are taken out later.
		let has_value = |t: f64| sides.iter().all(|f| f.eval(t).is_finite());
		let differs = |t: f64| a(t) != b(t) && near_a(t) != near_b(t) && (a(t) || has_value(t));
		if quarters.flat_map(|q| [q - 1e-5, q, q + 1e-5]).any(differs) {
			return false;
		}
		// The end a+100 of x>a+100 can be anywhere.
		let (own, others) = (self.relations_of(entry, x, s), self.relations_of(answer, x, s));
		let unsure = |t: f64| own.iter().chain(&others).any(|d| d.unsure(t));
		let nodes = [entry, answer].into_iter().chain(marks);
		let mut ends = self.ends_in(&nodes.collect::<Vec<_>>(), x, s);
		// Around 0, where ℯ^(2*x)-2*ℯ^(x)+1 touches 0, rounding makes ends of its own.
		let exact = self.ends_in(&[answer].into_iter().chain(marks).collect::<Vec<_>>(), x, s);
		ends.retain(|e| {
			exact.iter().all(|a| {
				let (gap, size) = ((a - e).abs(), 1.0 + a.abs());
				let touches = b(a - 1e-5 * size) == b(a + 1e-5 * size);
				let hidden = gap <= size * if touches { 1e-6 } else { 1e-9 };
				!hidden || !unsure(a + 0.381_966 * (e - a))
			})
		});
		ends.extend(exact);
		ends.sort_by(f64::total_cmp);
		ends.dedup();
		ends.retain(|e| {
			let step = 1e-5 * (1.0 + e.abs());
			e.abs() <= known && !unsure(e - step) && !unsure(e + step)
		});
		// Beside a=293 the end 0 of abs(x-a)>a comes out as −1ᴇ−14 too, and nothing between the two is a place.
		let size = ends.iter().fold(1.0, |size: f64, e| size.max(e.abs()));
		let apart = |t: f64| samples > 0 || t == 0.0 || t.abs() > 1e-12 * size;
		let places = Places::of(ends);
		// At its end x=a+b^2 can fail by rounding alone, where the entry is sure. An end at 1ᴇ−17 is one at 0.
		let tight = |a: f64, b: f64| (a - b).abs() <= 1e-14 * (a.abs() + b.abs());
		let Some(tight_b) = compared(answer, x, &env, s.angle, tight) else {
			return false;
		};
		let sure = |t: f64| {
			let clear = (t == 0.0 || t.abs() > 1e-12) && has_value(t) && !own.iter().any(|d| d.unsure(t));
			clear && a(t) == near_a(t) && a(t) != near_b(t) && a(t) != tight_b(t)
		};
		let far = far_out().flat_map(|t| [t, -t]);
		let mut beside = places.beside.into_iter().chain(far).filter(|t| t.abs() <= known);
		!places.at.into_iter().any(|t| samples > 0 && differs(t) || sure(t))
			&& !beside.any(|t| a(t) != b(t) && !unsure(t) && apart(t))
			// What rounding hides here is not proved.
			&& !(places.inside.into_iter().filter(|t| t.abs() <= known && apart(*t))).any(|t| if unsure(t) { samples > 0 } else { a(t) != b(t) })
	}
}

/// An entry without an answer: solve gives its equation back, zeros stays.
pub(super) fn unsolved(n: &MathNode) -> MathNode {
	let (body, conds) = match n {
		MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} => (lhs.as_ref(), Some(rhs.as_ref().clone())),
		_ => (n, None),
	};
	match body {
		MathNode::Call { name, args } if matches!(name.to_lowercase().as_str(), "solve" | "csolve") => {
			let equations = match &args[0] {
				MathNode::List(l) => l.clone(),
				other => vec![other.clone()],
			};
			let all = equations.into_iter().chain(conds);
			all.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
				.unwrap_or_else(|| n.clone())
		}
		_ => n.clone(),
	}
}

/// Whether `n` is a call with a variable of its own.
pub(super) fn binder(n: &MathNode) -> bool {
	matches!(n, MathNode::Call { name, .. } if name == nspire_math::DERIVATIVE
		|| is_integral(name)
		|| sums::sum_or_product(name).is_some()
		|| matches!(name.to_lowercase().as_str(), "derivative" | "limit" | "lim"))
}

/// Puts the bounds of `x` that `n` is (x>1, 0≤x≤9) into `out`; false when it is something else.
pub(super) fn lone_bounds(n: &MathNode, x: &str, out: &mut Vec<MathNode>) -> bool {
	let is_x = |n: &MathNode| matches!(n, MathNode::Symbol(v) if name_key(v) == name_key(x));
	let free = |n: &MathNode| !free_names(n).contains(&name_key(x));
	let MathNode::Binary { op, lhs, rhs } = n else {
		return false;
	};
	if !is_relation(*op) {
		return false;
	}
	if is_x(lhs) && free(rhs) || is_x(rhs) && free(lhs) {
		out.push(n.clone());
		return true;
	}
	if let MathNode::Binary {
		op: first,
		lhs: lo,
		rhs: middle,
	} = lhs.as_ref()
		&& is_relation(*first)
		&& is_x(middle)
		&& free(lo)
		&& free(rhs)
	{
		out.push(lhs.as_ref().clone());
		out.push(MathNode::binary(*op, middle.as_ref().clone(), rhs.as_ref().clone()));
		return true;
	}
	false
}

/// The solutions `x=…` as a list, `x=@n1*π and @n1≥1` as piecewise(@n1*π,@n1≥1).
pub(super) fn values_of(solutions: &MathNode, x: &MathNode) -> Option<MathNode> {
	if *solutions == MathNode::Constant(Constant::False) {
		return Some(MathNode::List(Vec::new()));
	}
	let mut alts = Vec::new();
	split_or(solutions, &mut alts);
	// a=0 of a*sin(x)=0 is no value of x.
	let of_x = |a: &&MathNode| holds(a, &|c| c == x);
	if alts.iter().any(|a| of_x(&a)) {
		alts.retain(|a| of_x(&a));
	}
	let values = alts.into_iter().map(|a| {
		let mut own = Vec::new();
		split_and(&a, &mut own);
		let value = equal_to(own[0].clone(), x)?;
		let conds = own.into_iter().skip(1);
		// x>0 beside x=sin⁻¹(a)
		let conds = conds.map(|c| match x {
			MathNode::Symbol(v) => substitute(c, v, &value),
			_ => c.clone(),
		});
		Some(match conds.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) {
			Some(conds) => MathNode::call("piecewise", vec![value, conds]),
			None => value,
		})
	});
	values.collect::<Option<Vec<_>>>().map(MathNode::List)
}

/// The alternatives that differ in more than the name of their arbitrary integer.
fn distinct(n: &MathNode) -> MathNode {
	let mut alts = Vec::new();
	split_or(n, &mut alts);
	let mut seen = Vec::new();
	alts.retain(|a| {
		let plain = count_in(a).map_or(a.clone(), |c| substitute(a, &c, &MathNode::sym("n")));
		!seen.contains(&plain) && {
			seen.push(plain);
			true
		}
	});
	alts.into_iter()
		.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
		.unwrap_or_else(|| n.clone())
}

/// Whether an arbitrary integer stands in `n`.
pub(super) fn counted(n: &MathNode) -> bool {
	holds(
		n,
		&|c| matches!(c, MathNode::Symbol(v) if v.starts_with(nspire_math::chars::ARB_INT)),
	)
}

/// The arbitrary integer in `n`.
pub(super) fn count_in(n: &MathNode) -> Option<String> {
	let mut count = None;
	visit(n, &mut |c| {
		if let MathNode::Symbol(c) = c
			&& c.starts_with(nspire_math::chars::ARB_INT)
		{
			count = Some(c.clone());
		}
	});
	count
}

pub(super) type Truth = Box<dyn Fn(f64) -> bool>;

/// A combination of relations as a function of `x`; false where a side has no real value.
pub(super) fn truth(n: &MathNode, x: &str, env: &Env<'_>, angle: AngleMode) -> Option<Truth> {
	compared(n, x, env, angle, |a, b| a == b)
}

/// [`truth`] where two values count as equal when `same` says so.
pub(super) fn compared(
	n: &MathNode,
	x: &str,
	env: &Env<'_>,
	angle: AngleMode,
	same: impl Fn(f64, f64) -> bool + Copy + 'static,
) -> Option<Truth> {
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
				let left = compared(lhs, x, env, angle, same)?;
				let right = compared(
					&MathNode::binary(*op, middle.as_ref().clone(), rhs.as_ref().clone()),
					x,
					env,
					angle,
					same,
				)?;
				return Some(Box::new(move |t| left(t) && right(t)));
			}
			if matches!(op, BinaryOp::And | BinaryOp::Or) {
				let (l, r) = (compared(lhs, x, env, angle, same)?, compared(rhs, x, env, angle, same)?);
				return Some(if *op == BinaryOp::And {
					Box::new(move |t| l(t) && r(t))
				} else {
					Box::new(move |t| l(t) || r(t))
				});
			}
			let side = |n: &MathNode| Ranged::of(n, x, env, angle);
			let (l, r) = (side(lhs)?, side(rhs)?);
			let holds: fn(f64, f64, bool) -> bool = match op {
				BinaryOp::Eq => |_, _, same| same,
				BinaryOp::Ne => |_, _, same| !same,
				BinaryOp::Lt => |a, b, same| a < b && !same,
				BinaryOp::Le => |a, b, same| a < b || same,
				BinaryOp::Gt => |a, b, same| a > b && !same,
				BinaryOp::Ge => |a, b, same| a > b || same,
				_ => return None,
			};
			Some(Box::new(move |t| {
				let (a, b) = Ranged::pair(&l, &r, t);
				holds(a, b, same(a, b))
			}))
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

pub(super) fn equal_to(n: MathNode, x: &MathNode) -> Option<MathNode> {
	match n {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if *lhs == *x => Some(*rhs),
		_ => None,
	}
}

/// `x=@n1*π and @n1≠0` without its condition, where the entry has no value at 0: sin(x)/x≠0 does not hold there either.
fn with_valueless(n: &MathNode, x: &MathNode, valueless: &dyn Fn(&MathNode) -> bool) -> MathNode {
	let mut alts = Vec::new();
	split_or(n, &mut alts);
	let all = alts.into_iter().map(|a| {
		let mut own = Vec::new();
		split_and(&a, &mut own);
		let (Some(at), Some(count)) = (equal_to(own[0].clone(), x), count_in(own[0])) else {
			return a;
		};
		let Some(counts) = families::Counts::read(&own[1..], &count) else {
			return a;
		};
		let member = |k: i64| substitute(&at, &count, &commands::float(k as f64));
		let left_out = (-50..=50).filter(|k| !counts.contain(*k));
		if left_out.map(member).all(|m| valueless(&m)) {
			own[0].clone()
		} else {
			a
		}
	});
	let all = all.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
	all.unwrap_or_else(|| n.clone())
}

/// `x=a or x=b` as `x≠a and x≠b`.
fn negated(n: &MathNode, x: &MathNode) -> Option<MathNode> {
	match n {
		MathNode::Constant(Constant::False) => return Some(MathNode::Constant(Constant::True)),
		MathNode::Constant(Constant::True) => return Some(MathNode::Constant(Constant::False)),
		_ => {}
	}
	let mut alts = Vec::new();
	split_or(&distinct(n), &mut alts);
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

/// Whether `f` crosses or touches 0 between `a` and `b`.
fn has_root(f: &dyn Fn(f64) -> f64, a: f64, b: f64) -> bool {
	const STEPS: u32 = 2000;
	let at = |k: u32| a + (b - a) * (f64::from(k) + 0.37) / f64::from(STEPS);
	(1..STEPS - 1).any(|k| {
		let (mut lo, mut hi) = (at(k - 1), at(k + 1));
		let (l, m, h) = (f(lo), f(at(k)), f(hi));
		if !(l.is_finite() && m.is_finite() && h.is_finite()) {
			return false;
		}
		if l * m <= 0.0 {
			hi = at(k);
			for _ in 0..80 {
				let mid = 0.5 * (lo + hi);
				if f(mid) * l > 0.0 { lo = mid } else { hi = mid }
			}
		} else if m.abs() <= l.abs() && m.abs() <= h.abs() {
			for _ in 0..120 {
				let (p, q) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
				if f(p).abs() < f(q).abs() { hi = q } else { lo = p }
			}
		} else {
			return false;
		}
		f(lo).abs().min(f(hi).abs()) < 1e-12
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
