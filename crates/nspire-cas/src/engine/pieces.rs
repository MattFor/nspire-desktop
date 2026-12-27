//! solve, limits, integrals and derivatives of functions with pieces: the engine works on each piece where its
//! condition holds.

use super::*;
use crate::giac::conditions::{Pieces, joined, negated};
use num_traits::ToPrimitive;

impl GiacCas {
	/// `solve(f(x)=c,x)`, `zeros(f(x),x)`, `limit(f(x),x,a)`, `∫(f(x),x)`, `∫(f(x),x,a,b)` and `d(f(x),x)` for an `f`
	/// with a `when` or `piecewise` in it; `None` where that does not fit.
	pub(super) fn with_pieces(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let MathNode::Call { name, args } = n else {
			return Ok(None);
		};
		let [body, MathNode::Symbol(x), rest @ ..] = args.as_slice() else {
			return Ok(None);
		};
		let equation = match name.to_lowercase().as_str() {
			"solve" => rest.is_empty() && matches!(body, MathNode::Binary { op: BinaryOp::Eq, .. }),
			"zeros" => rest.is_empty(),
			_ => false,
		};
		if self.points.is_none() && !equation {
			return Ok(None);
		}
		if matches!(self.find(x), Some(Definition::Value(_))) {
			// The variable is free here, whatever it holds; an antiderivative and a derivative then take its value.
			let old = self.swap(&name_key(x), None, s);
			let r = self.with_pieces(n, s);
			self.swap(&name_key(x), old, s);
			let at_value = name == nspire_math::DERIVATIVE || name == nspire_math::INTEGRAL && rest.is_empty();
			return match r? {
				Some(r) if at_value => self.expression(&r, s).map(Some),
				r => Ok(r),
			};
		}
		if self.points.is_none() && !has_stretches(&self.with_definitions(body, calculus::DEPTH), x) {
			return Ok(None);
		}
		// Here the points count.
		let held = self.points.replace(String::new());
		let r = match (name.to_lowercase().as_str(), rest) {
			// The engine has only an error for these: solve(floor(x)=c,x).
			("solve", []) if held.is_none() && has_steps(body, x) => {
				self.solve_pieces(body, x, s).map(|r| r.or_else(|| Some(body.clone())))
			}
			("solve", []) => self.solve_pieces(body, x, s),
			("zeros", []) => {
				let eq = MathNode::binary(BinaryOp::Eq, body.clone(), MathNode::int(0));
				// No list holds the numbers of a stretch: the entry stays as typed.
				let typed = || held.is_none().then(|| n.clone());
				self.solve_pieces(&eq, x, s).map(|r| match r? {
					// Any number: `x` itself is in the list.
					MathNode::Constant(Constant::True) => Some(MathNode::List(vec![MathNode::sym(x)])),
					r => solution_values(&r, x).or_else(typed),
				})
			}
			("limit" | "lim", [at, side @ ..]) if side.len() < 2 => self.limit_pieces(body, x, at, side.first(), s),
			(_, bounds) if name == nspire_math::INTEGRAL && matches!(bounds.len(), 0 | 2) => {
				self.integral_pieces(body, x, bounds, s)
			}
			(_, []) if name == nspire_math::DERIVATIVE => self.derivative_pieces(body, x, s),
			(_, [MathNode::Number(nspire_math::Number::Integer(order))]) if name == nspire_math::DERIVATIVE => {
				match (self.pieces(body, x, s), order.to_u32()) {
					(Ok(Some(_)), Some(order @ 1..=10)) => (0..order)
						.try_fold(body.clone(), |f, _| {
							self.expression(&MathNode::call(name, vec![f, MathNode::sym(x)]), s)
						})
						.map(Some),
					(Ok(None), _) => {
						let f = self.with_open_pieces(body, x, s);
						f.map(|f| f.map(|f| MathNode::call(name, vec![f, MathNode::sym(x), rest[0].clone()])))
					}
					(Err(e), _) => Err(e),
					_ => Ok(None),
				}
			}
			_ => Ok(None),
		};
		self.points = held;
		r
	}

	/// nInt with a derivative in it: of the worked-out function, or the exact integral where a derivative stays, as
	/// that of `max(x,1)`. The engine's own answer is a pair of numbers or an error.
	pub(super) fn sum_of_slopes(
		&mut self,
		n: &MathNode,
		args: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let [f, MathNode::Symbol(x), a, b] = args else {
			return Ok(None);
		};
		let slope = |n: &MathNode| calculus::holds(n, &|c| limits::derivative_of(c).is_some());
		if !slope(f) {
			return Ok(None);
		}
		let old = self.swap(&name_key(x), None, s);
		let worked = self.expression(f, s);
		self.swap(&name_key(x), old, s);
		let worked = worked?;
		let of = |name: &str, f: MathNode| MathNode::call(name, vec![f, MathNode::sym(x), a.clone(), b.clone()]);
		if !slope(&worked) {
			return self.expression(&of("nInt", worked), s).map(Some);
		}
		if self.summing {
			return Ok(Some(n.clone()));
		}
		let whole = self.expression(&of(nspire_math::INTEGRAL, f.clone()), s)?;
		Ok(Some(match solve::value_of(&whole, s) {
			Some(_) => self.decimals(&whole, s)?,
			None => n.clone(),
		}))
	}

	/// The exact value of ∫(d(f(x),x),x,a,b) with pieces in f, where `r` has it as a decimal: f(b)−f(a), if that is
	/// the same number.
	pub(super) fn between_ends(&mut self, n: &MathNode, r: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let MathNode::Call { name, args } = n else { return None };
		let [slope, MathNode::Symbol(x), a, b] = args.as_slice() else {
			return None;
		};
		if name != nspire_math::INTEGRAL || !contains_float(r) || contains_float(n) {
			return None;
		}
		let MathNode::Call { args: of, .. } = slope else {
			return None;
		};
		let (f, _) = limits::derivative_of(slope).filter(|(_, v)| of.len() == 2 && name_key(v) == name_key(x))?;
		let gap = MathNode::binary(BinaryOp::Sub, substitute(f, x, b), substitute(f, x, a));
		let gap = self.expression(&gap, s).ok()?;
		let (exact, decimal) = (solve::value_of(&gap, s)?, solve::value_of(r, s)?);
		((exact - decimal).abs() < 1e-8 * (1.0 + exact.abs())).then_some(gap)
	}

	/// `f` worked out, its first `piecewise` and the pieces of that along `x`.
	fn pieces(
		&mut self,
		f: &MathNode,
		x: &str,
		s: &DisplaySettings,
	) -> Result<Option<(MathNode, MathNode, Pieces)>, CasError> {
		let opened = self.with_definitions(f, calculus::DEPTH);
		let undecided = |c: &MathNode| matches!(c, MathNode::Call { name, args } if name.eq_ignore_ascii_case("when") && args.len() == 4);
		let f = if calculus::holds(&opened, &undecided) {
			self.expression(&decided(&opened), s)?
		} else {
			self.expression(f, s)?
		};
		let Some(node) = first_piecewise(&f) else {
			return Ok(None);
		};
		if let Some(p) = Pieces::of(&node, x) {
			return Ok(Some((f, node, p)));
		}
		// x^2>0 is x≠0
		let solved = self.solved_conditions(&node, x, s)?;
		let f = replaced(&f, &node, &solved);
		Ok(Pieces::of(&solved, x).map(|p| (f, solved, p)))
	}

	/// A `piecewise` with its conditions on `x` alone solved for it.
	fn solved_conditions(&mut self, node: &MathNode, x: &str, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let MathNode::Call { name, args } = node else {
			return Ok(node.clone());
		};
		let mut parts = args.clone();
		for [_, c] in parts.as_chunks_mut::<2>().0 {
			let names = free_names(c);
			if !names.is_empty() && names.iter().all(|v| *v == name_key(x)) {
				*c = self.expression(&MathNode::call("solve", vec![c.clone(), MathNode::sym(x)]), s)?;
			}
		}
		Ok(MathNode::call(name, parts))
	}

	/// Whether two values are equal at `x=point`, or go to the same value there: sin(x)/x and 1 at 0.
	fn meet(&mut self, a: &MathNode, b: &MathNode, x: &str, point: &MathNode, s: &DisplaySettings) -> bool {
		let mut at = |f: &MathNode| {
			let value = substitute(f, x, point);
			if solve::value_of(&value, s).is_some() {
				return Ok(value);
			}
			let limit = vec![f.clone(), MathNode::sym(x), point.clone()];
			self.expression(&MathNode::call("limit", limit), s)
		};
		let (Ok(a), Ok(b)) = (at(a), at(b)) else { return false };
		self.expression(&MathNode::binary(BinaryOp::Eq, a, b), s) == Ok(MathNode::Constant(Constant::True))
	}

	/// `floor(u)=k`, and other equations with `x` only inside one `floor`, `int` or `ceiling`: a stretch for each value.
	fn solve_steps(&mut self, eq: &MathNode, x: &str, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let step = |n: &MathNode| match n {
			MathNode::Call { name, args } if args.len() == 1 && holds_name(n, x) => {
				match name.to_lowercase().as_str() {
					"floor" | "int" => Some((n.clone(), args[0].clone(), true)),
					"ceiling" => Some((n.clone(), args[0].clone(), false)),
					_ => None,
				}
			}
			_ => None,
		};
		let mut found = None;
		visit(eq, &mut |c| found = found.take().or_else(|| step(c)));
		let Some((node, inner, down)) = found else {
			return Ok(None);
		};
		// No typed name holds this character.
		let level = "\u{1}k";
		let open = replaced(eq, &node, &MathNode::sym(level));
		if holds_name(&open, x) {
			return Ok(None);
		}
		let levels = self.expression(&MathNode::call("solve", vec![open, MathNode::sym(level)]), s)?;
		let mut terms = Vec::new();
		split_or(&levels, &mut terms);
		let mut all = MathNode::Constant(Constant::False);
		for term in terms {
			if term == MathNode::Constant(Constant::False) {
				continue;
			}
			let Some(k) = equal_to(&term, level) else {
				return Ok(None);
			};
			match solve::value_of(k, s) {
				Some(v) if v.fract() == 0.0 => {}
				Some(_) => continue,
				None => return Ok(None),
			}
			let next = |op| MathNode::binary(op, k.clone(), MathNode::int(1));
			let (low, high) = if down {
				let low = MathNode::binary(BinaryOp::Ge, inner.clone(), k.clone());
				(low, MathNode::binary(BinaryOp::Lt, inner.clone(), next(BinaryOp::Add)))
			} else {
				let low = MathNode::binary(BinaryOp::Gt, inner.clone(), next(BinaryOp::Sub));
				(low, MathNode::binary(BinaryOp::Le, inner.clone(), k.clone()))
			};
			let stretch = MathNode::binary(BinaryOp::And, low, high);
			let stretch = self.expression(&MathNode::call("solve", vec![stretch, MathNode::sym(x)]), s)?;
			all = match all {
				MathNode::Constant(Constant::False) => stretch,
				all => MathNode::binary(BinaryOp::Or, all, stretch),
			};
		}
		Ok(Some(sort_solutions(merge_bounds(all), s)))
	}

	fn solve_pieces(&mut self, entry: &MathNode, x: &str, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let mut eq = self.expression(entry, s)?;
		// floor(x)=floor(x)
		if matches!(eq, MathNode::Constant(Constant::True | Constant::False)) {
			return Ok(Some(eq));
		}
		let mut stretches = false;
		if first_piecewise(&eq).is_none() && matches!(eq, MathNode::Binary { op: BinaryOp::Eq, .. }) {
			if let Some(r) = self.solve_steps(&eq, x, s)? {
				return Ok(Some(r));
			}
			if !has_waves(&eq, x) {
				eq = in_pieces(&eq, x);
			}
			stretches = true;
		}
		let Some(node) = first_piecewise(&eq) else {
			return Ok(None);
		};
		let MathNode::Call { args, .. } = &node else {
			return Ok(None);
		};
		let truth = |n: MathNode| match n {
			MathNode::Constant(Constant::True) => Some(true),
			MathNode::Constant(Constant::False) => Some(false),
			_ => None,
		};
		let and = |a, b| MathNode::binary(BinaryOp::And, a, b);
		// Conditions on x alone exclude each other already; of others the first that holds counts.
		let exclusive = Pieces::of(&node, x).is_some();
		let mut not_before: Option<MathNode> = None;
		let mut found = Vec::new();
		for [value, condition] in args.as_chunks::<2>().0 {
			let part = replaced(&eq, &node, value);
			let mut condition = condition.clone();
			if !exclusive {
				let own = condition.clone();
				if let Some(not) = &not_before {
					condition = and(not.clone(), condition);
				}
				let not = negated(&own);
				not_before = Some(match not_before {
					Some(before) => and(before, not),
					None => not,
				});
				if free_names(&condition).iter().all(|v| *v == name_key(x)) {
					condition = self.expression(&MathNode::call("solve", vec![condition, MathNode::sym(x)]), s)?;
				}
			}
			let condition = &condition;
			if let Some(value) = equal_to(condition, x) {
				let equal = self.expression(&substitute(&part, x, value), s)?;
				match truth(equal.clone()) {
					Some(true) => found.push(condition.clone()),
					Some(false) => {}
					// x=1 and a=5
					None => found.push(and(condition.clone(), equal)),
				}
				continue;
			}
			let solution = self.expression(&MathNode::call("solve", vec![part, MathNode::sym(x)]), s)?;
			// mod(x,2)*piecewise(…)=0: the entry says more than the floor(x/2) of its pieces.
			if calculus::holds(&solution, &|c| is_equation(c) && integrals::steps_in(c, x)) {
				return Ok(Some(entry.clone()));
			}
			let mut terms = Vec::new();
			split_or(&solution, &mut terms);
			for term in terms {
				let holds = match equal_to(&term, x) {
					Some(value) => truth(self.expression(&substitute(condition, x, value), s)?),
					None => None,
				};
				match (holds, truth(term.clone())) {
					(Some(true), _) => found.push(term),
					(Some(false), _) | (_, Some(false)) => {}
					(_, Some(true)) => found.push(condition.clone()),
					_ => found.extend(joined(&and(term, condition.clone()))),
				}
			}
		}
		let all = found
			.into_iter()
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or(MathNode::Constant(Constant::False));
		// x=1 or 0≤x<1 is 0≤x≤1.
		let mut points = Vec::new();
		split_or(&all, &mut points);
		let all = match joined(&all) {
			Some(short) if stretches && points.iter().any(|p| equal_to(p, x).is_none()) => short,
			_ => all,
		};
		Ok(Some(sort_solutions(merge_bounds(all), s)))
	}

	fn limit_pieces(
		&mut self,
		f: &MathNode,
		x: &str,
		at: &MathNode,
		side: Option<&MathNode>,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let (Some((f, node, pieces)), Some(value)) = (self.pieces(f, x, s)?, solve::value_of(at, s)) else {
			return Ok(None);
		};
		let left = pieces.points.iter().take_while(|p| p.0 < value).count();
		let right = pieces.points.iter().take_while(|p| p.0 <= value).count();
		let mut limit = |i: usize| match &pieces.values[2 * i] {
			Some(v) => {
				let mut args = vec![replaced(&f, &node, v), MathNode::sym(x), at.clone()];
				args.extend(side.cloned());
				self.expression(&MathNode::call("limit", args), s)
			}
			None => Ok(MathNode::Constant(Constant::Undef)),
		};
		match side.map(|d| solve::value_of(d, s)) {
			None | Some(Some(0.0)) => {
				let (a, b) = (limit(left)?, limit(right)?);
				let same = a == b || self.meet(&a, &b, x, at, s);
				Ok(Some(if same { a } else { MathNode::Constant(Constant::Undef) }))
			}
			Some(Some(d)) => limit(if d < 0.0 { left } else { right }).map(Some),
			Some(None) => Ok(None),
		}
	}

	/// Between two points where pieces meet the function has one formula. The parts of an antiderivative meet there.
	fn integral_pieces(
		&mut self,
		f: &MathNode,
		x: &str,
		bounds: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let Some((f, node, pieces)) = self.pieces(f, x, s)? else {
			return Ok(None);
		};
		// One formula on both sides of a point is one stretch.
		let (mut points, mut values) = (Vec::new(), Vec::new());
		for (i, v) in pieces.values.into_iter().step_by(2).enumerate() {
			// A place without a value: undef between bounds.
			let v = match v {
				Some(v) => v,
				None if bounds.is_empty() => return Ok(None),
				None => MathNode::Constant(Constant::Undef),
			};
			if values.last() == Some(&v) {
				continue;
			}
			if i > 0 {
				points.push(pieces.points[i - 1].clone());
			}
			values.push(v);
		}
		let part = |v: &MathNode| replaced(&f, &node, v);
		let integral = |args: Vec<MathNode>| MathNode::call(nspire_math::INTEGRAL, args);
		if let [a, b] = bounds {
			let (Some(from), Some(to)) = (solve::value_of(a, s), solve::value_of(b, s)) else {
				return Ok(None);
			};
			if from > to {
				let turned = integral(vec![f.clone(), MathNode::sym(x), b.clone(), a.clone()]);
				let value = self.expression(&turned, s)?;
				return self.expression(&MathNode::negate(value), s).map(Some);
			}
			let mut terms = Vec::new();
			let mut low = a.clone();
			for (i, v) in values.iter().enumerate() {
				let end = points.get(i).filter(|p| p.0 < to);
				if end.is_some_and(|p| p.0 <= from) {
					continue;
				}
				if *v == MathNode::Constant(Constant::Undef) {
					return Ok(Some(v.clone()));
				}
				let high = end.map_or(b, |p| &p.1).clone();
				terms.push(integral(vec![part(v), MathNode::sym(x), low, high.clone()]));
				low = high;
				if end.is_none() {
					break;
				}
			}
			let sum = terms.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Add, a, b));
			return sum.map(|sum| self.expression(&sum, s)).transpose();
		}
		let mut parts: Vec<MathNode> = Vec::new();
		let mut ends = Vec::new();
		for (i, v) in values.iter().enumerate() {
			let mut whole = self.expression(&integral(vec![part(v), MathNode::sym(x)]), s)?;
			if let Some(before) = parts.last() {
				let at = &points[i - 1].1;
				let gap = MathNode::binary(BinaryOp::Sub, substitute(before, x, at), substitute(&whole, x, at));
				let gap = self.expression(&gap, s)?;
				// ln(x) has no value at 0: x<0 and x>0.
				let mut meets = true;
				visit(&gap, &mut |c| {
					meets &= !matches!(c, MathNode::Constant(Constant::Undef | Constant::Infinity));
				});
				ends.push(if meets { BinaryOp::Le } else { BinaryOp::Lt });
				if meets {
					whole = self.expression(&MathNode::binary(BinaryOp::Add, whole, gap), s)?;
				}
			}
			parts.push(whole);
		}
		let relation = |op, i: usize| MathNode::binary(op, MathNode::sym(x), points[i].1.clone());
		let conditions = (0..parts.len()).map(|i| {
			let low = (i > 0).then(|| relation(BinaryOp::Gt, i - 1));
			let high = ends.get(i).map(|op| relation(*op, i));
			(low.into_iter().chain(high))
				.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
				.unwrap_or(MathNode::Constant(Constant::True))
		});
		let conditions: Vec<_> = conditions.collect();
		let pairs = parts.into_iter().zip(conditions).collect();
		Ok(Some(crate::giac::conditions::piecewise(pairs, None)))
	}

	/// `f` worked out when whether its pieces meet stays open: sin(x)>0, x>a.
	fn with_open_pieces(&mut self, f: &MathNode, x: &str, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let f = self.expression(f, s)?;
		let open = first_piecewise(&f).is_some_and(|p| match p {
			MathNode::Call { args, .. } => {
				(args.iter().skip(1).step_by(2)).any(|c| free_names(c).contains(&name_key(x)))
			}
			_ => false,
		});
		Ok(open.then_some(f))
	}

	/// `f` without the places where its pieces do not meet.
	pub(super) fn without_jumps(&mut self, f: &MathNode, x: &str, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let Some((f, node, pieces)) = self.pieces(f, x, s)? else {
			return Ok(f.clone());
		};
		let mut left = node.clone();
		for (i, (_, point)) in pieces.points.iter().enumerate() {
			let part = |k: usize| pieces.values[k].as_ref().map(|v| replaced(&f, &node, v));
			let meets = match (part(2 * i), part(2 * i + 1), part(2 * i + 2)) {
				(Some(a), Some(at), Some(b)) => self.meet(&a, &at, x, point, s) && self.meet(&at, &b, x, point, s),
				_ => false,
			};
			left = without_point(&left, &MathNode::sym(x), point, !meets);
		}
		Ok(replaced(&f, &node, &left))
	}

	/// No derivative where two pieces do not meet, or meet at an angle.
	fn derivative_pieces(&mut self, f: &MathNode, x: &str, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let derivative = |v: &MathNode| MathNode::call(nspire_math::DERIVATIVE, vec![v.clone(), MathNode::sym(x)]);
		let Some((f, node, pieces)) = self.pieces(f, x, s)? else {
			let f = self.with_open_pieces(f, x, s)?;
			return Ok(f.map(|f| derivative(&f)));
		};
		let mut left = node.clone();
		for (i, (_, point)) in pieces.points.iter().enumerate() {
			let part = |k: usize| pieces.values[k].as_ref().map(|v| replaced(&f, &node, v));
			let smooth = match (part(2 * i), part(2 * i + 1), part(2 * i + 2)) {
				(Some(a), Some(at), Some(b)) => {
					self.meet(&a, &at, x, point, s) && self.meet(&at, &b, x, point, s) && {
						let (a, b) = (
							self.expression(&derivative(&a), s)?,
							self.expression(&derivative(&b), s)?,
						);
						self.meet(&a, &b, x, point, s)
					}
				}
				_ => false,
			};
			left = without_point(&left, &MathNode::sym(x), point, !smooth);
		}
		let MathNode::Call { name, args } = &left else {
			return self.expression(&derivative(&replaced(&f, &node, &left)), s).map(Some);
		};
		if name != "piecewise" {
			return self.expression(&derivative(&replaced(&f, &node, &left)), s).map(Some);
		}
		let mut parts = Vec::new();
		for [v, c] in args.as_chunks::<2>().0 {
			parts.push(self.expression(&derivative(&replaced(&f, &node, v)), s)?);
			parts.push(c.clone());
		}
		Ok(Some(MathNode::call("piecewise", parts)))
	}
}

/// `n` without the value of a `when` for a condition that stays open: along x every condition is true or false.
fn decided(n: &MathNode) -> MathNode {
	match map_children(n, |c| Ok(decided(c))).unwrap_or_else(|_| n.clone()) {
		MathNode::Call { name, mut args } if name.eq_ignore_ascii_case("when") && args.len() == 4 => {
			args.pop();
			MathNode::Call { name, args }
		}
		n => n,
	}
}

/// The outermost `piecewise` of an expression.
fn first_piecewise(n: &MathNode) -> Option<MathNode> {
	let mut found = None;
	visit(n, &mut |c| {
		if found.is_none() && matches!(c, MathNode::Call { name, .. } if name == "piecewise") {
			found = Some(c.clone());
		}
	});
	found
}

fn holds_name(n: &MathNode, x: &str) -> bool {
	free_names(n).contains(&name_key(x))
}

/// Whether `n` is one of these functions of `x`.
fn is_of(n: &MathNode, names: &[&str], x: &str) -> bool {
	matches!(n, MathNode::Call { name, .. } if names.contains(&name.to_lowercase().as_str())) && holds_name(n, x)
}

/// Whether an equation with `n` can hold on a whole stretch of `x` where the engine finds its ends only, or nothing.
fn has_stretches(n: &MathNode, x: &str) -> bool {
	let mut roots = 0;
	visit(n, &mut |c| {
		roots += usize::from(is_of(c, &["abs", nspire_math::SQRT], x))
	});
	has_steps(n, x) || roots > 1 && !has_waves(n, x)
}

fn has_steps(n: &MathNode, x: &str) -> bool {
	let mut steps = false;
	visit(n, &mut |c| {
		steps |= is_of(c, &["max", "min", "floor", "int", "ceiling"], x)
	});
	steps
}

/// Whether the pieces of `n` have no end.
fn has_waves(n: &MathNode, x: &str) -> bool {
	let mut waves = false;
	visit(n, &mut |c| {
		waves |= is_of(c, &["sin", "cos", "tan", "sec", "csc", "cot"], x)
	});
	waves
}

/// `eq` with `max`, `min` and, when there are two or more, `abs` of `x` as pieces: abs(x-1)+abs(x)=1 is 0≤x≤1.
fn in_pieces(eq: &MathNode, x: &str) -> MathNode {
	let of_x = |n: &MathNode, names: &[&str]| is_of(n, names, x);
	let mut abs = 0;
	visit(eq, &mut |c| abs += usize::from(of_x(c, &["abs"])));
	fn written(n: &MathNode, taken: &dyn Fn(&MathNode) -> bool) -> MathNode {
		let inner = map_children(n, |c| Ok(written(c, taken))).unwrap_or_else(|_| n.clone());
		let MathNode::Call { name, args } = &inner else {
			return inner;
		};
		if !taken(n) {
			return inner;
		}
		let zero = MathNode::int(0);
		let (first, second, a, b) = match (name.to_lowercase().as_str(), args.as_slice()) {
			("abs", [u]) => (u.clone(), MathNode::negate(u.clone()), u, &zero),
			("max", [a, b]) => (a.clone(), b.clone(), a, b),
			("min", [a, b]) => (b.clone(), a.clone(), a, b),
			_ => return inner,
		};
		let when = |op| MathNode::binary(op, a.clone(), b.clone());
		MathNode::call("piecewise", vec![first, when(BinaryOp::Ge), second, when(BinaryOp::Lt)])
	}
	written(eq, &|n| of_x(n, &["max", "min"]) || abs > 1 && of_x(n, &["abs"]))
}

pub(super) fn replaced(n: &MathNode, node: &MathNode, value: &MathNode) -> MathNode {
	if n == node {
		return value.clone();
	}
	map_children(n, |c| Ok(replaced(c, node, value))).unwrap_or_else(|_| n.clone())
}

/// The value of `x=value`.
fn equal_to<'n>(n: &'n MathNode, x: &str) -> Option<&'n MathNode> {
	match n {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if matches!(lhs.as_ref(), MathNode::Symbol(v) if name_key(v) == name_key(x)) => Some(rhs),
		_ => None,
	}
}

/// `x=a or x=b` as `{a,b}`.
fn solution_values(n: &MathNode, x: &str) -> Option<MathNode> {
	if *n == MathNode::Constant(Constant::False) {
		return Some(MathNode::List(Vec::new()));
	}
	let mut terms = Vec::new();
	split_or(n, &mut terms);
	let values = terms.iter().map(|t| equal_to(t, x).cloned()).collect::<Option<_>>()?;
	Some(MathNode::List(values))
}
