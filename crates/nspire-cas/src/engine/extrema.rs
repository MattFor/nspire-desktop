//! `fMin` and `fMax`: the greatest value of a function among its ends, corners, poles and flat places.

use super::calculus::holds;
use super::*;
use crate::giac::conditions::joined;
use nspire_math::eval::CompiledFunction;
use nspire_math::{DERIVATIVE, chars};

/// Zeros asked for in one entry, for the corners.
const MAX_CORNERS: usize = 12;

/// A place where the function may be greatest.
struct Place {
	at: MathNode,
	x: f64,
	value: f64,
	/// The function has the value there and does not only come near it.
	reached: bool,
}

/// What the answer is looked for in.
struct Search<'a> {
	/// The function, with its sign changed for `fMin`.
	g: MathNode,
	x: &'a str,
	lo: Option<MathNode>,
	hi: Option<MathNode>,
	/// The bounds as numbers, infinite without one.
	range: (f64, f64),
}

impl Search<'_> {
	fn variable(&self) -> MathNode {
		MathNode::sym(self.x)
	}

	fn within(&self, v: f64) -> bool {
		let near = room(v);
		v >= self.range.0 - near && v <= self.range.1 + near
	}

	/// `x=at`.
	fn at(&self, at: MathNode) -> MathNode {
		MathNode::binary(BinaryOp::Eq, self.variable(), at)
	}

	/// `from≤x≤to`, one bound of it, or `true`.
	fn between(&self, from: Option<MathNode>, to: Option<MathNode>) -> MathNode {
		let from = from.map(|v| MathNode::binary(BinaryOp::Ge, self.variable(), v));
		let to = to.map(|v| MathNode::binary(BinaryOp::Le, self.variable(), v));
		let both = from
			.into_iter()
			.chain(to)
			.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
		both.map_or(MathNode::Constant(Constant::True), |c| joined(&c).unwrap_or(c))
	}
}

impl GiacCas {
	/// `fMax`/`fMin` of `f` in `x` on [lo, hi] (no end where `None` or infinite): `x=…` at the extremum, a range where
	/// the function stays at it, `x=∞` or `x=−∞` where it is reached only far out.
	pub(super) fn extremum(
		&mut self,
		f: &MathNode,
		x: &str,
		lo: Option<MathNode>,
		hi: Option<MathNode>,
		max: bool,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let mut bounds = [lo, hi];
		for b in bounds.iter_mut().flatten() {
			*b = self.expression(b, s)?;
		}
		let key = name_key(x);
		if matches!(self.find(&key), Some(Definition::Value(_))) {
			// The variable is free here, whatever it holds, but for the bounds.
			let [lo, hi] = bounds;
			let old = self.swap(&key, None, s);
			let r = self.extremum(f, x, lo, hi, max, s);
			self.swap(&key, old, s);
			return r;
		}
		let entry = || {
			let mut args = vec![f.clone(), MathNode::sym(x)];
			args.extend(bounds.iter().flatten().cloned());
			MathNode::call(if max { "fMax" } else { "fMin" }, args)
		};
		// −9ᴇ999 is past every number too.
		let far = |b: &MathNode| self.number(&MathNode::binary(BinaryOp::Div, MathNode::int(1), b.clone()), s);
		let finite = |b: &Option<MathNode>| b.clone().filter(|b| sums::infinite(b).is_none() && far(b) != Some(0.0));
		let g = self.with_definitions(f, calculus::DEPTH);
		let mut search = Search {
			g: if max { g } else { MathNode::negate(g) },
			x,
			lo: finite(&bounds[0]),
			hi: finite(&bounds[1]),
			range: (f64::NEG_INFINITY, f64::INFINITY),
		};
		let number = |b: &Option<MathNode>, far: f64| b.as_ref().map_or(Some(far), |b| self.number(b, s));
		let ends = number(&search.lo, f64::NEG_INFINITY).zip(number(&search.hi, f64::INFINITY));
		if ends.is_some_and(|(a, b)| a > b) {
			return Err(CasError::ti(1110));
		}
		search.range = ends.unwrap_or(search.range);
		if !free_names(&search.g).contains(&key) {
			return Ok(search.between(search.lo.clone(), search.hi.clone()));
		}
		// The jumps of floor(x) are not among the corners.
		if integrals::steps_in(&search.g, &key) {
			return Ok(entry());
		}
		let curve = nspire_math::eval::compile(&search.g, x, &self.env(), s.angle).ok();
		let curve = curve.filter(|_| ends.is_some());
		let found = match &curve {
			Some(curve) => self.greatest(&search, curve, s)?,
			None => self.greatest_in_letters(&search, s)?,
		};
		Ok(found.unwrap_or_else(entry))
	}

	/// The answer for a function that has a number at every place.
	fn greatest(
		&mut self,
		search: &Search,
		curve: &CompiledFunction,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let env = self.env();
		let ranged = families::in_range(&search.g, search.x, &env);
		let Ok(ranged) = nspire_math::eval::compile(&ranged, search.x, &env, s.angle) else {
			return Ok(None);
		};
		let mut places: Vec<Place> = Vec::new();
		let add = |places: &mut Vec<Place>, p: Place| {
			// 10^9 and 10^9+1 are two.
			if !places.iter().any(|q| q.x == p.x || (q.x - p.x).abs() <= room(p.x)) {
				places.push(p);
			}
		};
		for (end, far) in [(&search.lo, -1.0), (&search.hi, 1.0)] {
			if end.is_some() || [1e3, 1e5, 1e7].iter().all(|t| ranged.eval(far * t).is_nan()) {
				continue;
			}
			let at = far_end(far > 0.0);
			// Without a limit, as x*sin(x), it may be greatest anywhere.
			let Some(value) = self.limit_at(search, &at, None, s)? else {
				return Ok(None);
			};
			let x = far * f64::INFINITY;
			let reached = false;
			add(&mut places, Place { at, x, value, reached });
		}
		let mut corners: Vec<MathNode> = search.lo.iter().chain(&search.hi).cloned().collect();
		for zero_of in corners_of(&search.g, search.x) {
			corners.extend(self.zeros_within(search, zero_of, s)?.unwrap_or_default());
		}
		for at in corners {
			// The poles of tan(x), one for each integer.
			if let Some(count) = periodic::count_in(&at) {
				let near = |k: u64| substitute(&at, &count, &MathNode::int(k));
				let tops = [
					self.top(search, curve, &near(0), s)?,
					self.top(search, curve, &near(1), s)?,
				];
				if let [Some((x, value, _)), Some((_, other, _))] = tops
					&& value == f64::INFINITY
					&& other == value
				{
					add(
						&mut places,
						Place {
							at,
							x,
							value,
							reached: false,
						},
					);
				}
				continue;
			}
			if let Some((x, value, reached)) = self.top(search, curve, &at, s)? {
				add(&mut places, Place { at, x, value, reached });
			}
		}
		let slope = MathNode::call(DERIVATIVE, vec![search.g.clone(), search.variable()]);
		for at in self.zeros_within(search, slope, s)?.unwrap_or_default() {
			if let Some(x) = self.number(&at, s).filter(|v| search.within(*v)) {
				let value = curve.eval(x);
				if !value.is_nan() {
					add(
						&mut places,
						Place {
							at,
							x,
							value,
							reached: true,
						},
					);
				}
			}
		}
		let best = places.iter().map(|p| p.value).fold(f64::NEG_INFINITY, f64::max);
		// (x-1000)*ℯ^(−x) is 0 to a number at 1001.
		let lost = |p: &Place| p.x.is_finite() && ranged.eval(p.x) >= best && differ(curve.eval(p.x), ranged.eval(p.x));
		if best < f64::INFINITY && places.iter().any(lost) {
			return Ok(None);
		}
		// ℯ^(−13^2) is not 0.
		let tiny = |v: f64| v != 0.0 && v.abs() < 1e-30;
		// 10^12 and 10^12+1 are two values of 2*x.
		let near = |v: f64| v == best || close(v, best, 1e-13) && !tiny(v) && !tiny(best);
		// A place that none of these is.
		if best < f64::INFINITY
			&& let Some((x, value)) = scanned(curve, search.range)
			&& (best == f64::NEG_INFINITY || value > best + 1e-7 * (1.0 + best.abs()))
		{
			return Ok(Some(search.at(commands::float(x))));
		}
		if best == f64::NEG_INFINITY {
			return Ok(None);
		}
		places.retain(|p| near(p.value));
		places.sort_by(|a, b| a.x.total_cmp(&b.x));
		let flat = |a: f64, b: f64| {
			let between = |part: f64| match (a.is_finite(), b.is_finite()) {
				(true, true) => a + (b - a) * part,
				(true, false) => a + 100.0 * part,
				(false, true) => b - 100.0 * part,
				(false, false) => 200.0 * part - 100.0,
			};
			best.is_finite() && [0.13, 0.37, 0.61, 0.89].iter().all(|p| near(curve.eval(between(*p))))
		};
		let reached = places.iter().any(|p| p.reached);
		let mut parts = Vec::new();
		let mut i = 0;
		while i < places.len() {
			let mut j = i;
			while j + 1 < places.len() && flat(places[j].x, places[j + 1].x) {
				j += 1;
			}
			if j > i {
				let end = |p: &Place| p.x.is_finite().then(|| p.at.clone());
				parts.push(search.between(end(&places[i]), end(&places[j])));
			} else if places[i].reached || !reached {
				parts.push(search.at(places[i].at.clone()));
			}
			i = j + 1;
		}
		Ok(parts.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b)))
	}

	/// The answer for a function with letters: the one flat place, or the best bound where the letters fall out of the
	/// difference.
	fn greatest_in_letters(&mut self, search: &Search, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		// Beside the place where two pieces meet it can be greater than at it.
		if holds(
			&search.g,
			&|c| matches!(c, MathNode::Call { name, .. } if name.eq_ignore_ascii_case("piecewise")),
		) {
			return Ok(None);
		}
		let mut far = Vec::new();
		for (end, right) in [(&search.lo, false), (&search.hi, true)] {
			if end.is_none() && self.limit_at(search, &far_end(right), None, s)? == Some(f64::INFINITY) {
				far.push(search.at(far_end(right)));
			}
		}
		if let Some(far) = far.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b)) {
			return Ok(Some(far));
		}
		let slope = MathNode::call(DERIVATIVE, vec![search.g.clone(), search.variable()]);
		let slope = match self.expression(&slope, s) {
			Err(CasError::Timeout) => return Err(CasError::Timeout),
			Err(_) => return Ok(None),
			Ok(slope) => slope,
		};
		let Some(mut places) = self.zeros_within(search, slope, s)? else {
			return Ok(None);
		};
		let flat = !places.is_empty();
		for zero_of in corners_of(&search.g, search.x) {
			let Some(corners) = self.zeros_within(search, zero_of, s)? else {
				return Ok(None);
			};
			places.extend(corners);
		}
		let bounds = [&search.lo, &search.hi].into_iter().flatten().cloned();
		places.extend(bounds);
		let mut distinct: Vec<MathNode> = Vec::new();
		for p in places {
			if !distinct.contains(&p) {
				distinct.push(p);
			}
		}
		match distinct.as_slice() {
			[] => return Ok(None),
			[only] => return self.only_place(search, only, flat, s),
			_ => {}
		}
		if distinct.iter().any(|p| self.number(p, s).is_none()) || (search.lo.is_none() && search.hi.is_none()) {
			return Ok(None);
		}
		let value = |at: &MathNode| substitute(&search.g, search.x, at);
		let first = value(&distinct[0]);
		let mut best: Vec<(f64, MathNode)> = Vec::new();
		for at in &distinct {
			let more = MathNode::binary(BinaryOp::Sub, value(at), first.clone());
			let more = self.expression(&more, s)?;
			let Some(v) = self.number(&more, s) else {
				// It depends on the letters: TI names every place.
				best = distinct.iter().map(|p| (0.0, p.clone())).collect();
				break;
			};
			match best.first().map(|b| b.0) {
				Some(b) if close(v, b, 1e-10) => best.push((v, at.clone())),
				Some(b) if v < b => {}
				_ => best = vec![(v, at.clone())],
			}
		}
		let parts = best.into_iter().map(|(_, at)| search.at(at));
		Ok(parts.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b)))
	}

	/// `x=at` where the function is greater there than beside it, with what that asks of its letters: a*x^2 is greatest
	/// at 0 for a<0. `flat`: the slope is 0 there.
	fn only_place(
		&mut self,
		search: &Search,
		at: &MathNode,
		flat: bool,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let here = search.at(at.clone());
		let below = |n: MathNode| MathNode::binary(BinaryOp::Lt, n, MathNode::int(0));
		let args = vec![search.g.clone(), search.variable(), MathNode::int(2)];
		let bent = MathNode::binary(BinaryOp::With, MathNode::call(DERIVATIVE, args), here.clone());
		let bent = if flat { self.expression(&bent, s).ok() } else { None };
		let asked = if let Some(bent) =
			bent.filter(|b| !matches!(b, MathNode::Constant(_)) && self.number(b, s) != Some(0.0))
		{
			below(bent)
		} else {
			// A corner, or x^4: the values beside it.
			let beside = |op| substitute(&search.g, search.x, &MathNode::binary(op, at.clone(), MathNode::int(1)));
			let less = |n| below(MathNode::binary(BinaryOp::Sub, n, substitute(&search.g, search.x, at)));
			MathNode::binary(BinaryOp::And, less(beside(BinaryOp::Sub)), less(beside(BinaryOp::Add)))
		};
		let mut asked = self.expression(&asked, s)?;
		if let [letter] = free_names(&asked).as_slice() {
			asked = self.expression(&MathNode::call("solve", vec![asked, MathNode::sym(letter)]), s)?;
		}
		Ok(match asked {
			MathNode::Constant(Constant::True) => Some(here),
			MathNode::Constant(Constant::False) => None,
			asked
				if holds(
					&asked,
					&|n| matches!(n, MathNode::Binary { op, .. } if is_relation(*op)),
				) =>
			{
				Some(MathNode::binary(BinaryOp::And, here, asked))
			}
			_ => None,
		})
	}

	/// The place `at` as a number, with the greatest value at it or beside it, and whether that is the value there.
	fn top(
		&mut self,
		search: &Search,
		curve: &CompiledFunction,
		at: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<(f64, f64, bool)>, CasError> {
		let Some(x) = self.number(at, s).filter(|v| search.within(*v)) else {
			return Ok(None);
		};
		let here = Some(curve.eval(x)).filter(|v| v.is_finite());
		let mut top = here;
		let step = room(x);
		for (right, open) in [(false, x > search.range.0 + step), (true, x < search.range.1 - step)] {
			let beside = curve.eval(if right { x + step } else { x - step });
			let smooth = here.is_some_and(|v| close(beside, v, 1e-6));
			if !open || beside.is_nan() || smooth {
				continue;
			}
			if let Some(v) = self.limit_at(search, at, Some(right), s)? {
				top = Some(top.map_or(v, |t| t.max(v)));
			}
		}
		Ok(top.map(|t| (x, t, here.is_some_and(|v| close(v, t, 1e-10)))))
	}

	/// The limit of the function at a place, from the right or the left of it where `right` says; infinite too.
	fn limit_at(
		&mut self,
		search: &Search,
		at: &MathNode,
		right: Option<bool>,
		s: &DisplaySettings,
	) -> Result<Option<f64>, CasError> {
		let mut args = vec![search.g.clone(), search.variable(), at.clone()];
		let one = |right| {
			if right {
				MathNode::int(1)
			} else {
				MathNode::negate(MathNode::int(1))
			}
		};
		args.extend(right.map(one));
		match self.expression(&MathNode::call("limit", args), s) {
			Ok(v) => Ok(self.number(&v, s)),
			Err(CasError::Timeout) => Err(CasError::Timeout),
			Err(_) => Ok(None),
		}
	}

	/// The zeros of `u` between the bounds; `None` where the engine does not find them.
	fn zeros_within(
		&mut self,
		search: &Search,
		u: MathNode,
		s: &DisplaySettings,
	) -> Result<Option<Vec<MathNode>>, CasError> {
		let mut ask = MathNode::call("zeros", vec![u, search.variable()]);
		if let (Some(a), Some(b)) = (&search.lo, &search.hi) {
			let from = MathNode::binary(BinaryOp::Ge, search.variable(), a.clone());
			let to = MathNode::binary(BinaryOp::Le, search.variable(), b.clone());
			ask = MathNode::binary(BinaryOp::With, ask, MathNode::binary(BinaryOp::And, from, to));
		}
		match self.expression(&ask, s) {
			Ok(MathNode::List(items)) => Ok(Some(items)),
			Err(CasError::Timeout) => Err(CasError::Timeout),
			_ => Ok(None),
		}
	}
}

/// ∞ or −∞.
fn far_end(right: bool) -> MathNode {
	let infinity = MathNode::Constant(Constant::Infinity);
	if right { infinity } else { MathNode::negate(infinity) }
}

/// Whether two readings of one value are not the same.
fn differ(a: f64, b: f64) -> bool {
	a != b && !(a.is_nan() && b.is_nan())
}

/// How far from the place `x` a rounded one can be: 10^9 is not 10^9+1.
fn room(x: f64) -> f64 {
	1e-9 + 1e-13 * x.abs().min(f64::MAX)
}

/// Whether `v` is `to` up to a part of it; an infinite one is near itself alone.
fn close(v: f64, to: f64, part: f64) -> bool {
	v == to || to.is_finite() && (v - to).abs() <= part * (1.0 + to.abs())
}

/// What is zero where `f` has a corner, a pole, a jump or an end of its own.
fn corners_of(f: &MathNode, x: &str) -> Vec<MathNode> {
	let mut out: Vec<MathNode> = Vec::new();
	let key = name_key(x);
	let mut add = |u: MathNode| {
		if out.len() < MAX_CORNERS && !out.contains(&u) && free_names(&u).contains(&key) {
			out.push(u);
		}
	};
	let less = |a: &MathNode, b: &MathNode| MathNode::binary(BinaryOp::Sub, a.clone(), b.clone());
	visit(f, &mut |n| match n {
		MathNode::Binary {
			op: BinaryOp::Div, rhs, ..
		} => add((**rhs).clone()),
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} if !matches!(**rhs, MathNode::Number(nspire_math::Number::Integer(_))) => add((**lhs).clone()),
		MathNode::Binary { op, lhs, rhs } if is_relation(*op) => {
			// 0<x<3 is (0<x)<3.
			let left = match &**lhs {
				MathNode::Binary { op, rhs, .. } if is_relation(*op) => rhs,
				_ => lhs,
			};
			add(less(left, rhs));
		}
		MathNode::Call { name, args } if !args.is_empty() => {
			let u = &args[0];
			let lower = name.to_lowercase();
			let inverse = |f: &str| lower == format!("{f}{}", chars::INVERSE);
			match lower.as_str() {
				"abs" | "√" | "ln" | "log" | "sign" | "root" => add(u.clone()),
				"tan" | "sec" => add(MathNode::call("cos", vec![u.clone()])),
				"cot" | "csc" => add(MathNode::call("sin", vec![u.clone()])),
				"max" | "min" => {
					let items = match u {
						MathNode::List(items) if args.len() == 1 => items,
						_ => args,
					};
					for (i, a) in items.iter().enumerate() {
						items[i + 1..].iter().for_each(|b| add(less(a, b)));
					}
				}
				_ if inverse("sin") || inverse("cos") => {
					add(less(u, &MathNode::int(1)));
					add(MathNode::binary(BinaryOp::Add, u.clone(), MathNode::int(1)));
				}
				_ => {}
			}
		}
		_ => {}
	});
	out
}

/// The greatest value that a look at many places finds, and where: a check on the exact places.
fn scanned(curve: &CompiledFunction, range: (f64, f64)) -> Option<(f64, f64)> {
	const STEPS: u32 = 4000;
	let within = |far: f64| match (range.0.is_finite(), range.1.is_finite()) {
		(true, true) => range,
		(true, false) => (range.0, range.0 + far),
		(false, true) => (range.1 - far, range.1),
		(false, false) => (-far, far),
	};
	let g = |x: f64| Some(curve.eval(x)).filter(|v| !v.is_nan()).unwrap_or(f64::NEG_INFINITY);
	let look = |far: f64| {
		let (a, b) = within(far);
		let step = (b - a) / f64::from(STEPS);
		let places = (0..=STEPS).map(|k| a + step * f64::from(k));
		let top = places.map(|x| (x, g(x))).max_by(|p, q| p.1.total_cmp(&q.1))?;
		Some((top, step, (a, b)))
	};
	// For a peak far out, then closer by.
	let looks = [1000.0, 100.0].into_iter().filter_map(look);
	let (top, step, (a, b)) = looks.max_by(|p, q| p.0.1.total_cmp(&q.0.1))?;
	if top.1 == f64::NEG_INFINITY {
		return None;
	}
	let (mut from, mut to) = ((top.0 - step).max(a), (top.0 + step).min(b));
	let ratio = (5f64.sqrt() - 1.0) / 2.0;
	for _ in 0..80 {
		let (c, d) = (to - ratio * (to - from), from + ratio * (to - from));
		if g(c) > g(d) {
			to = d;
		} else {
			from = c;
		}
	}
	let x = 0.5 * (from + to);
	Some(if g(x) > top.1 { (x, g(x)) } else { top })
}
