//! General solutions as x=@n1*π: the whole numbers for which the entry has a value there and holds.

use super::calculus::{AngleUse, angle_use, holds};
use super::inverse::letter_value;
use super::periodic::{Truth, compared, count_in, equal_to};
use super::*;
use crate::giac::conditions::isolated;

/// The members on each side of 0 that are looked at one by one, and some far ones.
const NEAR: i64 = 1000;
const FAR: [i64; 4] = [3_000, 10_000, 100_000, 1_000_000];
/// So many solutions are listed; more stand as a range.
const LISTED: i64 = 10;

type Curve = nspire_math::eval::CompiledFunction;

/// An equation at a number: whether it holds there. `None`: the number tells nothing, as 0·ℯ^(1000).
pub(super) struct Test {
	left: Curve,
	right: Curve,
	/// The terms of the sides, each without its sign.
	size: Curve,
	/// What a value of the entry divides by.
	never_zero: Vec<Curve>,
	/// Where the pieces of the entry end.
	ends: Vec<f64>,
	/// Whether the sides may be complex: only a division by 0 tells then.
	complex: bool,
}

impl Test {
	pub(super) fn difference(&self, t: f64) -> f64 {
		self.left.eval(t) - self.right.eval(t)
	}

	/// Whether the sides are equal at `t` but for rounding; `None` where one has no value.
	pub(super) fn equal(&self, t: f64) -> Option<bool> {
		let (a, b) = (self.left.eval(t), self.right.eval(t));
		(a.is_finite() && b.is_finite()).then(|| (a - b).abs() <= 1e-12 * a.abs().max(b.abs()))
	}

	/// Whether the sides are far from equal at `t`: 1/√(x)=−2*10^(−13) squared has the root 2.5*10^25.
	pub(super) fn is_no_root(&self, t: f64) -> bool {
		let apart = |t: f64| Some(self.difference(t)).filter(|d| d.abs() > 0.5 * self.size.eval(t));
		let around = [t - 1e-14 * t.abs(), t, t + 1e-14 * t.abs()].map(apart);
		around.iter().all(|d| d.is_some_and(|d| d > 0.0)) || around.iter().all(|d| d.is_some_and(|d| d < 0.0))
	}

	/// Whether the sides only come to each other at the open end of a piece: 2*x-x^2 for x<1 does not reach 1.
	pub(super) fn is_open_end(&self, t: f64) -> bool {
		// Rounding changes the sign of 2*x-x^2-1 beside 1.
		let sign = |t: f64| Some(self.difference(t)).filter(|d| d.abs() > 1e-13 * self.size.eval(t));
		self.ends.iter().any(|end| {
			let beside = (t - end).abs();
			let signs = (sign(t - 0.5 * beside), sign(t + 0.5 * beside));
			let crosses = matches!(signs, (Some(a), Some(b)) if a * b < 0.0);
			beside <= 1e-6 * (1.0 + end.abs()) && !crosses && self.difference(*end).abs() > 1e-6 * self.size.eval(*end)
		})
	}

	/// `near`: a distance that is small beside that to the next solution.
	pub(super) fn holds(&self, t: f64, near: f64) -> Option<bool> {
		if self.is_hole(t, near) {
			return Some(false);
		}
		if self.complex {
			return Some(true);
		}
		// cos(x) is lost beside x^50.
		let rounded = |t: f64| self.difference(t).abs() < 1e-12 * self.left.eval(t).abs().max(self.right.eval(t).abs());
		if rounded(t - near) || rounded(t + near) {
			return None;
		}
		Test::zero(&|t| self.difference(t), t, near)
	}

	/// Whether the entry has no value at `t`: cos(x)/tan(x) at π/2.
	pub(super) fn is_hole(&self, t: f64, near: f64) -> bool {
		(self.never_zero.iter()).any(|f| {
			// x-10^12-1 is −1 at 10^12, which is small beside its values around it but no rounding of 10^12. A place that a
			// search found is less exact.
			let step = 1e-8 + 1e-14 * t.abs();
			let change = [-step, step].map(|d| (f.eval(t + d) - f.eval(t)).abs());
			let change = change.into_iter().fold(f64::NAN, f64::max);
			let rounded = change.is_nan() || f.eval(t).abs() <= 8.0 * change;
			rounded && Test::zero(&|t| f.eval(t), t, near) == Some(true) && !self.meets_beside(t, f, step)
		})
	}

	/// Whether the sides meet at `t` and part before the next zero of the divisor `f`: 1/x=2*10^12 has the solution
	/// 5*10^(−13), which is not 0.
	fn meets_beside(&self, t: f64, f: &Curve, step: f64) -> bool {
		let at = f.eval(t);
		let close = |d: f64| [t - d, t + d].iter().all(|t| (f.eval(*t) - at).abs() <= 0.5 * at.abs());
		let mut steps = std::iter::successors(Some(step), |d| Some(d / 2.0)).take_while(|d| *d > 1e-13 * t.abs());
		let Some(d) = steps.find(|d| close(*d)) else {
			return false;
		};
		// (√(x)-1)/(x-1)-1/2 is only rounding beside 1.
		let rounding = (-3..=3).map(|k| self.difference(t + f64::from(k) * 5e-3 * d).abs());
		let rounding = rounding.fold(0.0, f64::max);
		[t - d, t + d]
			.iter()
			.all(|t| self.difference(*t).abs() > 10.0 * rounding)
	}

	/// Whether `f` is 0 at `t`, as its values at the distance `near` tell.
	fn zero(f: &dyn Fn(f64) -> f64, t: f64, near: f64) -> Option<bool> {
		let (before, at, after) = (f(t - near).abs(), f(t).abs(), f(t + near).abs());
		let beside = before.max(after);
		// ℯ^(ℯ^(x)) only grows fast.
		if before.min(after) > 0.0 && at > before.min(after) && at < 1e-2 * beside {
			return Some(false);
		}
		match (at.is_finite(), beside) {
			(false, b) if b.is_infinite() => None,
			(false, _) => Some(false),
			// √(cos(x)-1) has a value at its zeros alone.
			(true, b) if b.is_nan() => Some(at < 1e-9),
			(true, b) if b == 0.0 || b.is_infinite() => None,
			(true, b) if at < 1e-6 * b => Some(true),
			(true, b) if at > 1e-2 * b => Some(false),
			_ => None,
		}
	}
}

/// The whole numbers of a family: from … to, without some.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Counts {
	from: Option<i64>,
	to: Option<i64>,
	without: Vec<i64>,
}

impl Counts {
	/// Those of both.
	fn and(mut self, other: Counts) -> Counts {
		self.from = self.from.max(other.from);
		self.to = match (self.to, other.to) {
			(Some(a), Some(b)) => Some(a.min(b)),
			(a, b) => a.or(b),
		};
		self.without.extend(other.without);
		while let Some(k) = self.from.filter(|k| self.without.contains(k)) {
			self.from = Some(k + 1);
		}
		while let Some(k) = self.to.filter(|k| self.without.contains(k)) {
			self.to = Some(k - 1);
		}
		let (from, to) = (self.from, self.to);
		(self.without).retain(|k| from.is_none_or(|f| *k > f) && to.is_none_or(|t| *k < t));
		self.without.sort_unstable();
		self.without.dedup();
		self
	}

	pub(super) fn contain(&self, k: i64) -> bool {
		self.from.is_none_or(|f| k >= f) && self.to.is_none_or(|t| k <= t) && !self.without.contains(&k)
	}

	/// The conditions `@n1≥1`, `@n1≤5` and `@n1≠3`; `None` for others.
	pub(super) fn read(conds: &[&MathNode], count: &str) -> Option<Counts> {
		let mut all = Counts::default();
		for c in conds {
			let MathNode::Binary { op, lhs, rhs } = c else {
				return None;
			};
			let value = match rhs.as_ref() {
				MathNode::Prefix { op: PrefixOp::Neg, arg } => -whole(arg)?,
				k => whole(k)?,
			};
			if **lhs != MathNode::sym(count) {
				return None;
			}
			let mut one = Counts::default();
			match op {
				BinaryOp::Ge => one.from = Some(value),
				BinaryOp::Le => one.to = Some(value),
				BinaryOp::Ne => one.without.push(value),
				_ => return None,
			}
			all = all.and(one);
		}
		Some(all)
	}
}

/// Every `step`-th member from `first` on, of which `counts` hold.
#[derive(Debug, PartialEq)]
struct Members {
	step: i64,
	first: i64,
	counts: Counts,
}

/// How far apart two numbers of this size can be that are one: 10^9 is not 10^9+1, and 10^(−10) is not 0. `least`: a
/// smaller size counts as this one, as 0 can come out as 10^(−17).
fn rounding(size: f64, least: f64) -> f64 {
	1e-9 * size.clamp(least, 1.0) + 2e-15 * size
}

/// The `least` of [`rounding`] between these bounds.
fn least_size(bounds: impl Iterator<Item = f64>) -> f64 {
	let most = bounds.map(f64::abs).fold(0.0, f64::max);
	if most > 0.0 { most.min(1e-6) } else { 1e-6 }
}

fn whole(n: &MathNode) -> Option<i64> {
	match n {
		MathNode::Number(nspire_math::Number::Integer(k)) => i64::try_from(k.clone()).ok(),
		_ => None,
	}
}

fn integer(k: i64) -> MathNode {
	let size = MathNode::int(k.unsigned_abs());
	if k < 0 { MathNode::negate(size) } else { size }
}

/// The members that hold, when `known` (in ascending order) has a pattern that says it for all.
fn pattern(known: &[(i64, bool)]) -> Option<Vec<Members>> {
	let one = |counts| Members {
		step: 1,
		first: 0,
		counts,
	};
	let holding = || known.iter().filter(|k| k.1).map(|k| k.0);
	let failing = || known.iter().filter(|k| !k.1).map(|k| k.0);
	let (Some(first), Some(last)) = (holding().next(), holding().next_back()) else {
		return Some(Vec::new());
	};
	// All without a few, or every so many-th.
	let regular = |from: Option<i64>, to: Option<i64>| {
		let inside = |k: i64| from.is_none_or(|f| k >= f) && to.is_none_or(|t| k <= t);
		let without: Vec<i64> = failing().filter(|k| inside(*k)).collect();
		let listed = matches!((from, to), (Some(_), Some(_))) && holding().count() as i64 <= LISTED;
		if (without.len() <= 3 || listed) && without.iter().all(|k| k.abs() <= NEAR) {
			return Some(vec![one(Counts { from, to, without })]);
		}
		(2..=12).find_map(|step| {
			let holds = |r: &i64| holding().any(|k| (k - r).rem_euclid(step) == 0);
			let firsts: Vec<i64> = (0..step).filter(holds).collect();
			let fits = |(k, holds): &(i64, bool)| !inside(*k) || firsts.contains(&k.rem_euclid(step)) == *holds;
			(firsts.len() <= 4 && known.iter().all(fits)).then(|| {
				(firsts.iter())
					.map(|r| if 2 * r > step { r - step } else { *r })
					.map(|r| Members {
						step,
						first: r,
						counts: Counts {
							from: from.map(|k| -(r - k).div_euclid(step)),
							to: to.map(|k| (k - r).div_euclid(step)),
							without: Vec::new(),
						},
					})
					.collect()
			})
		})
	};
	if let Some(all) = regular(None, None) {
		return Some(all);
	}
	let fails = |k: i64| failing().any(|f| f == k);
	let from = failing().any(|k| k < first).then_some(first);
	let to = failing().any(|k| k > last).then_some(last);
	if from.is_none() && to.is_none() {
		let without: Vec<i64> = failing().collect();
		let (low, high) = (without[0], without[without.len() - 1]);
		if high - low + 1 != without.len() as i64 {
			return None;
		}
		let (mut below, mut above) = (Counts::default(), Counts::default());
		below.to = Some(low - 1);
		above.from = Some(high + 1);
		return Some(vec![one(below), one(above)]);
	}
	let sharp = from.is_none_or(|k| fails(k - 1)) && to.is_none_or(|k| fails(k + 1));
	if sharp { regular(from, to) } else { None }
}

impl GiacCas {
	/// Whether `n` divides by nothing that is 0 at the exact place `at`: -3+10^(−24) is no zero of x+3. False with
	/// decimals, which end somewhere.
	pub(super) fn divides_at(&mut self, n: &MathNode, x: &str, at: &MathNode, s: &DisplaySettings) -> bool {
		if contains_float(n) || contains_float(at) {
			return false;
		}
		let mut divisors = Vec::new();
		visit(n, &mut |c| divisors.extend(divisor(c)));
		divisors.retain(|d| free_names(d).contains(&name_key(x)));
		divisors.into_iter().all(|d| {
			let there = Translator::new(s).expr(&substitute(&d, x, at));
			// With as many digits as it needs; 0 is only what stays 0.
			let value = there.and_then(|n| self.giac(&format!("ap__({n})"), s));
			let value = value.ok().and_then(|v| self.read_tree(&v, s));
			value.is_some_and(|v| self.number(&v, s).is_some_and(|v| v != 0.0))
		})
	}

	/// The equation `what` as a test of numbers for `x`.
	pub(super) fn test_of(&self, what: &MathNode, x: &str, complex: bool, s: &DisplaySettings) -> Option<Test> {
		let MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} = what
		else {
			return None;
		};
		let env = self.env();
		let curve =
			|n: &MathNode| nspire_math::eval::compile(&in_range(&rounded_roots(n), x, &env), x, &env, s.angle).ok();
		let mut divisors = Vec::new();
		visit(what, &mut |c| divisors.extend(divisor(c)));
		divisors.retain(|d| free_names(d).contains(&name_key(x)));
		let mut ends = Vec::new();
		let mut end_of = |c: &MathNode| match c {
			MathNode::Binary { op, lhs, rhs }
				if (is_relation(*op) || *op == BinaryOp::Ne) && **lhs == MathNode::sym(x) =>
			{
				ends.extend(value_of(rhs, s));
			}
			_ => {}
		};
		visit(what, &mut |c| match c {
			MathNode::Call { name, args } if matches!(name.to_lowercase().as_str(), "piecewise" | "when") => {
				args.iter().for_each(|a| visit(&isolated(a), &mut end_of));
			}
			_ => {}
		});
		Some(Test {
			ends,
			size: curve(&MathNode::binary(BinaryOp::Add, size_of(lhs), size_of(rhs)))?,
			left: curve(lhs)?,
			right: curve(rhs)?,
			never_zero: divisors.iter().map(curve).collect::<Option<_>>()?,
			complex,
		})
	}

	/// The members of the solution `x=at` at which `holds` is true, `at` with the arbitrary integer `count`; `None`
	/// without a pattern. Empty: no member holds. `holds` gets a number, and a distance that is small beside that to
	/// the next member.
	fn members(
		&self,
		at: &MathNode,
		count: &str,
		holds: &dyn Fn(f64, f64) -> Option<bool>,
		s: &DisplaySettings,
	) -> Option<Vec<Members>> {
		let env = self.env();
		let place = nspire_math::eval::compile(at, count, &env, s.angle).ok()?;
		let place = |k: i64| place.eval(k as f64);
		let far = FAR.iter().flat_map(|k| [-k, *k]);
		let mut all: Vec<i64> = (-NEAR..=NEAR).chain(far).collect();
		all.sort_unstable();
		let mut known = Vec::new();
		for k in all {
			let (before, t, after) = (place(k - 1), place(k), place(k + 1));
			let gap = (t - before).abs().min((after - t).abs());
			let one = if t.is_nan() {
				Some(false)
			} else if t.is_infinite() {
				(before.is_finite() && after.is_finite()).then_some(false)
			} else if gap > 1e-7 * t.abs() && gap.is_finite() && (t == 0.0 || t.abs() > 1e-290) {
				holds(t, 0.01 * gap)
			} else {
				None
			};
			known.extend(one.map(|h| (k, h)));
		}
		if known.is_empty() {
			known.push((0, true));
		}
		pattern(&known)
	}

	/// The solutions `alts` of the equation `what` without the members of a family that do not solve it. `None` where
	/// that has no short form.
	pub(super) fn only_solutions(
		&mut self,
		alts: Vec<MathNode>,
		x: &MathNode,
		what: &MathNode,
		complex: bool,
		s: &DisplaySettings,
	) -> Result<Option<Vec<MathNode>>, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let mut letters = free_names(what);
		letters.retain(|k| *k != name_key(v));
		// With a letter the family has to look the same for some numbers in its place.
		let tries: &[f64] = if letters.is_empty() {
			&[0.0]
		} else {
			&[0.31, -0.62, 1.73, -2.38]
		};
		let mut all = Vec::new();
		for a in alts.iter().cloned() {
			let Some(at) = equal_to(a.clone(), x) else {
				all.push(a);
				continue;
			};
			let Some(count) = count_in(&a) else {
				let value = if letters.is_empty() { self.number(&at, s) } else { None };
				let hole = |t: f64| {
					self.test_of(what, v, complex, s)
						.is_some_and(|test| test.is_hole(t, 1e-5))
				};
				if !value.is_some_and(hole) {
					all.push(a);
				}
				continue;
			};
			if complex && has_imaginary(&at) {
				all.push(a);
				continue;
			}
			let mut found: Vec<Option<Vec<Members>>> = Vec::new();
			for number in tries {
				let put = |n: &MathNode| {
					(letters.iter().zip(1..)).fold(n.clone(), |n, (k, j)| {
						substitute(&n, k, &commands::float(number * f64::from(j)))
					})
				};
				// d(sin(x),x)=0: no number tells.
				let Some(test) = self.test_of(&put(what), v, complex, s) else {
					return Ok(Some(alts));
				};
				found.push(self.members(&put(&at), &count, &|t, near| test.holds(t, near), s));
			}
			if !letters.is_empty() {
				// cos⁻¹(a) has no value for a=2.
				found.retain(|m| m.as_ref().is_none_or(|m| !m.is_empty()));
				let same = found.len() > 1 && found.windows(2).all(|p| p[0] == p[1]);
				let holes =
					|m: &[Members]| matches!(m, [m] if m.step == 1 && m.counts.from.is_none() && m.counts.to.is_none());
				if !same || !matches!(&found[0], Some(m) if holes(m)) {
					all.push(a);
					continue;
				}
			}
			let Some(Some(members)) = found.pop() else {
				return Ok(None);
			};
			for m in members {
				for one in self.listed(x, &at, &count, m, s)? {
					if !all.contains(&one) {
						all.push(one);
					}
				}
			}
		}
		Ok(Some(all))
	}

	/// `x=at` for the members, one by one when they are few.
	fn listed(
		&mut self,
		x: &MathNode,
		at: &MathNode,
		count: &str,
		m: Members,
		s: &DisplaySettings,
	) -> Result<Vec<MathNode>, CasError> {
		let equal = |at| MathNode::binary(BinaryOp::Eq, x.clone(), at);
		let c = m.counts;
		let nth = |k: MathNode| {
			let steps = MathNode::binary(BinaryOp::Mul, integer(m.step), k);
			substitute(at, count, &MathNode::binary(BinaryOp::Add, steps, integer(m.first)))
		};
		if let (Some(from), Some(to)) = (c.from, c.to)
			&& to - from < LISTED + c.without.len() as i64
		{
			return (from..=to)
				.filter(|k| !c.without.contains(k))
				.map(|k| self.engine_answer(&nth(integer(k)), s).map(equal))
				.collect();
		}
		let at = match m.step {
			1 => at.clone(),
			_ => self.engine_answer(&nth(MathNode::sym(count)), s)?,
		};
		Ok(vec![with_counts(equal(at), count, &c)])
	}

	/// The solutions of cos(x)=cos(a), for which the engine finds none: those of cos(x)=k, and then cos(a) for k. Its
	/// angle cos⁻¹(k) is any angle with that cosine, so a, when no condition chooses one.
	pub(super) fn with_named_angles(
		&mut self,
		n: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let (body, conds) = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => (lhs.as_ref(), Some(rhs)),
			n => (n, None),
		};
		let MathNode::Call { name, args } = body else {
			return Ok(None);
		};
		let [what, x @ MathNode::Symbol(v)] = args.as_slice() else {
			return Ok(None);
		};
		if !matches!(name.to_lowercase().as_str(), "solve" | "zeros") {
			return Ok(None);
		}
		let mut what = self.with_definitions(what, calculus::DEPTH);
		let of_letters = |n: &MathNode| {
			matches!(n, MathNode::Call { name, args } if args.len() == 1
				&& matches!(angle_use(name), Some(AngleUse::Argument))
				&& !free_names(n).is_empty()
				&& !free_names(n).contains(&name_key(v)))
		};
		let mut named: Vec<(String, MathNode)> = Vec::new();
		while let Some(angle) = first_of(&what, &of_letters) {
			// No typed name holds this character.
			let k = format!("\u{1}k{}", named.len());
			what = pieces::replaced(&what, &angle, &MathNode::sym(&k));
			named.push((k, angle));
		}
		if named.is_empty() {
			return Ok(None);
		}
		let mut entry = MathNode::call(name, vec![what, x.clone()]);
		if let Some(conds) = conds {
			entry = MathNode::binary(BinaryOp::With, entry, conds.as_ref().clone());
		}
		let mut r = self.engine_answer(&entry, s)?;
		if r == periodic::unsolved(&entry)
			|| r == MathNode::Constant(Constant::False)
			|| r == MathNode::List(Vec::new())
		{
			return Ok(None);
		}
		let inverse = |c: &MathNode| {
			matches!(c, MathNode::Call { name, .. }
			if name.ends_with(nspire_math::chars::INVERSE) || name.ends_with("⁻¹"))
		};
		let free = conds.is_none()
			&& self.assumed.is_empty()
			&& !calculus::holds(&entry, &inverse)
			&& !calculus::holds(
				&r,
				&|c| matches!(c, MathNode::Binary { op, .. } if is_relation(*op) || *op == BinaryOp::Ne),
			);
		let quarter = MathNode::binary(BinaryOp::Div, calculus::half_turn(s.angle), MathNode::int(2));
		let mut turned = false;
		for (k, angle) in &named {
			let MathNode::Call { name, args } = angle else { continue };
			let other = |u: &MathNode| MathNode::binary(BinaryOp::Sub, quarter.clone(), u.clone());
			let inverses = match name.to_lowercase().as_str() {
				"sin" => [("sin", args[0].clone()), ("cos", other(&args[0]))],
				"cos" => [("cos", args[0].clone()), ("sin", other(&args[0]))],
				"tan" => [("tan", args[0].clone()), ("cot", other(&args[0]))],
				_ => continue,
			};
			for (inverse, u) in inverses.iter().filter(|_| free) {
				let call = MathNode::call(
					&format!("{inverse}{}", nspire_math::chars::INVERSE),
					vec![MathNode::sym(k)],
				);
				let put = pieces::replaced(&r, &call, u);
				turned |= put != r;
				r = put;
			}
		}
		if turned {
			r = self.simplified_solutions(&r, x, s)?;
		}
		r = (named.iter()).fold(r, |r, (k, angle)| pieces::replaced(&r, &MathNode::sym(k), angle));
		// cos(x)=cos(a)+5 has no solution for any number a.
		let values = match &r {
			MathNode::List(l) => l.clone(),
			r => match periodic::values_of(r, x) {
				Some(MathNode::List(l)) => l,
				_ => return Ok(Some(r.clone())),
			},
		};
		let real = values.iter().any(|value| {
			let first = count_in(value).map_or(value.clone(), |k| substitute(value, &k, &MathNode::int(1)));
			[0.31, -0.62, 1.73, -2.38].iter().any(|number| {
				let put = |n: MathNode, k: &String| substitute(&n, k, &commands::float(*number));
				let at = free_names(&first).iter().fold(first.clone(), put);
				self.number(&at, s).is_some()
			})
		});
		Ok(real.then_some(r))
	}

	/// `r` with the value of each solution worked out.
	fn simplified_solutions(&mut self, r: &MathNode, x: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		match r {
			MathNode::Binary {
				op: op @ (BinaryOp::And | BinaryOp::Or),
				lhs,
				rhs,
			} => {
				let lhs = self.simplified_solutions(lhs, x, s)?;
				Ok(MathNode::binary(*op, lhs, self.simplified_solutions(rhs, x, s)?))
			}
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} if **lhs == *x => Ok(MathNode::binary(BinaryOp::Eq, x.clone(), self.engine_answer(rhs, s)?)),
			MathNode::List(l) => {
				let l: Result<_, _> = l.iter().map(|v| self.engine_answer(v, s)).collect();
				Ok(MathNode::List(l?))
			}
			r => Ok(r.clone()),
		}
	}

	/// The answer to a system of periodic equations with conditions on its unknowns; `None` for another entry.
	pub(super) fn system_between(
		&mut self,
		name: &str,
		what: &MathNode,
		unknowns: &[MathNode],
		conds: &[&MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let zeros = name.eq_ignore_ascii_case("zeros");
		let of_unknowns = |n: &MathNode| holds(n, &|c| unknowns.contains(c));
		let turns = |c: &MathNode| {
			matches!(c, MathNode::Call { name, args } if matches!(angle_use(name), Some(AngleUse::Argument))
				&& args.iter().any(of_unknowns))
		};
		if !zeros && !name.eq_ignore_ascii_case("solve")
			|| !holds(&self.with_definitions(what, calculus::DEPTH), &turns)
		{
			return Ok(None);
		}
		let meet = match systems::equations_of(zeros, what) {
			Some(equations) => self.waves_that_meet(&equations, unknowns, conds, s)?,
			None => None,
		};
		let r = if let Some(rows) = meet {
			systems::alternatives(rows, unknowns)
		} else {
			let r = match self.trigonometric_system(name, what, unknowns, s)? {
				Some(r) => r,
				None => {
					let body = MathNode::call(name, vec![what.clone(), MathNode::List(unknowns.to_vec())]);
					self.engine_answer(&body, s)?
				}
			};
			if !periodic::counted(&r) {
				return Ok(None);
			}
			r
		};
		let mut call = MathNode::call(name, vec![what.clone(), MathNode::List(unknowns.to_vec())]);
		if let Some(all) = (conds.iter().map(|c| (*c).clone())).reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) {
			call = MathNode::binary(BinaryOp::With, call, all);
		}
		let typed = Ok(Some(call));
		// The values of the unknowns, and what else holds.
		let mut rows: Vec<(Vec<MathNode>, Vec<MathNode>)> = Vec::new();
		match &r {
			MathNode::Constant(Constant::False) => {}
			MathNode::Matrix(all) => rows.extend(all.iter().map(|row| (row.clone(), Vec::new()))),
			r => {
				let mut alts = Vec::new();
				split_or(r, &mut alts);
				for a in alts {
					let mut parts = Vec::new();
					split_and(&a, &mut parts);
					let mut parts: Vec<_> = parts.into_iter().cloned().collect();
					let mut row = Vec::new();
					for u in unknowns {
						let Some(k) = parts.iter().position(|p| equal_to(p.clone(), u).is_some()) else {
							return typed;
						};
						row.extend(equal_to(parts.remove(k), u));
					}
					rows.push((row, parts));
				}
			}
		}
		let env = self.env();
		// The numbers on the sides of a condition.
		let numbers = |c: &MathNode| {
			let mut all = Vec::new();
			visit(c, &mut |c| {
				if let MathNode::Binary { op, lhs, rhs } = c
					&& (is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne))
				{
					all.extend([lhs, rhs].into_iter().filter_map(|n| self.number(n, s)));
				}
			});
			all
		};
		let least = least_size(conds.iter().flat_map(|c| numbers(c)));
		let near = move |a: f64, b: f64| (a - b).abs() < rounding(a.abs().max(b.abs()), least);
		let mut kept: Vec<(Vec<MathNode>, Vec<MathNode>)> = Vec::new();
		for (row, own) in rows {
			let mut asked: Vec<(String, Vec<Truth>)> = Vec::new();
			for v in row.iter().filter_map(count_in) {
				if !asked.iter().any(|(k, _)| *k == v) {
					asked.push((v, Vec::new()));
				}
			}
			let (mut beside, mut meets) = (Vec::new(), true);
			// a=0 beside a>0 is no solution.
			let fixed: Vec<(String, MathNode)> = own.iter().filter_map(letter_value).collect();
			let with = |c: &MathNode| fixed.iter().fold(c.clone(), |c, (k, v)| substitute(&c, k, v));
			let given = conds.iter().map(|c| (with(c), true));
			for (c, bound) in own.into_iter().map(|c| (c, false)).chain(given) {
				let put = (unknowns.iter().zip(&row)).fold(c.clone(), |c, (u, at)| match u {
					MathNode::Symbol(u) => substitute(&c, u, at),
					_ => c,
				});
				let mut counts = free_names(&put);
				counts.retain(|k| asked.iter().any(|(c, _)| name_key(c) == *k));
				let letters = free_names(&put).len() > counts.len();
				match counts.as_slice() {
					_ if letters => beside.push(c),
					[] => {
						let holds = compared(&put, "\u{1}", &env, s.angle, near);
						match holds {
							Some(holds) => meets &= holds(0.0),
							None if bound => return typed,
							None => beside.push(c),
						}
					}
					[k] => {
						// The members of x=@n1*π/10^9 stand close to each other.
						let members = [0, 1].map(|j| numbers(&substitute(&put, k, &MathNode::int(j))));
						let size = members.concat().into_iter().map(f64::abs).fold(0.0, f64::max).min(1.0);
						let near = move |a: f64, b: f64| (a - b).abs() <= 1e-9 * size + 2e-15 * a.abs().max(b.abs());
						let Some(holds) = compared(&put, k, &env, s.angle, near) else {
							return typed;
						};
						let of_k = asked.iter_mut().find(|(c, _)| name_key(c) == *k);
						if let Some((_, all)) = of_k {
							all.push(holds);
						}
					}
					_ => return typed,
				}
			}
			if !meets {
				continue;
			}
			let mut these = vec![(row, beside)];
			for (count, holds) in asked.iter().filter(|(_, holds)| !holds.is_empty()) {
				let far = FAR.iter().flat_map(|k| [-k, *k]);
				let mut all: Vec<i64> = (-NEAR..=NEAR).chain(far).collect();
				all.sort_unstable();
				let known: Vec<_> = all
					.into_iter()
					.map(|k| (k, holds.iter().all(|h| h(k as f64))))
					.collect();
				let Some(members) = pattern(&known) else { return typed };
				let mut next = Vec::new();
				for (row, beside) in &these {
					for m in &members {
						let nth = |k: MathNode| {
							let steps = MathNode::binary(BinaryOp::Mul, integer(m.step), k);
							let k = MathNode::binary(BinaryOp::Add, steps, integer(m.first));
							row.iter().map(|at| substitute(at, count, &k)).collect::<Vec<_>>()
						};
						if let (Some(from), Some(to)) = (m.counts.from, m.counts.to)
							&& to - from < LISTED + m.counts.without.len() as i64
						{
							let each = (from..=to).filter(|k| !m.counts.without.contains(k));
							next.extend(each.map(|k| (nth(integer(k)), beside.clone())));
							continue;
						}
						let mut beside = beside.clone();
						let mut parts = Vec::new();
						let counted = with_counts(MathNode::int(0), count, &m.counts);
						split_and(&counted, &mut parts);
						beside.extend(parts.into_iter().skip(1).cloned());
						let row = if m.step == 1 {
							row.clone()
						} else {
							nth(MathNode::sym(count))
						};
						next.push((row, beside));
					}
				}
				these = next;
			}
			kept.extend(these);
		}
		let mut solved = Vec::new();
		for (row, beside) in kept {
			let row = row
				.iter()
				.map(|at| self.engine_answer(at, s))
				.collect::<Result<Vec<_>, _>>()?;
			solved.push((row, beside));
		}
		if zeros {
			// A matrix has no place for a condition.
			if solved.iter().any(|(_, beside)| !beside.is_empty()) {
				return typed;
			}
			let mut rows: Vec<_> = solved.into_iter().map(|(row, _)| row).collect();
			let at = |row: &[MathNode]| self.number(&row[0], s).unwrap_or(f64::NAN);
			rows.sort_by(|a, b| at(a).total_cmp(&at(b)));
			return Ok(Some(if rows.is_empty() {
				MathNode::List(Vec::new())
			} else {
				MathNode::Matrix(rows)
			}));
		}
		let alts = solved.into_iter().filter_map(|(row, beside)| {
			let equal = |(u, at): (&MathNode, MathNode)| MathNode::binary(BinaryOp::Eq, u.clone(), at);
			let parts = unknowns.iter().zip(row).map(equal).chain(beside);
			parts.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
		});
		let all = alts.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
		Ok(Some(
			all.map_or(MathNode::Constant(Constant::False), |r| sort_solutions(r, s)),
		))
	}

	/// Of the solutions `r` of an equation, those that meet the bounds: `x=@n1*π and @n1≥1`. A bound that no number
	/// decides stands beside the solution: `x=sin⁻¹(a)+2*@n1*π and x>0`.
	pub(super) fn within(
		&mut self,
		r: &MathNode,
		x: &MathNode,
		conds: &[&MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		// Each bound, whether the solutions are above it, and whether it is none itself; the numbers of x≠….
		let (mut bounds, mut without, mut open) = (Vec::new(), Vec::new(), false);
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let conds: Vec<_> = conds.iter().filter(|c| free_names(c).contains(&name_key(v))).collect();
		for c in &conds {
			let MathNode::Binary { op, lhs, rhs } = c else {
				return Ok(None);
			};
			let (bound, above) = if lhs.as_ref() == x {
				(rhs, matches!(op, BinaryOp::Gt | BinaryOp::Ge))
			} else {
				(lhs, matches!(op, BinaryOp::Lt | BinaryOp::Le))
			};
			match (self.number(bound, s), op) {
				(Some(bound), BinaryOp::Ne) => without.push(bound),
				(Some(bound), op) if is_relation(*op) => {
					bounds.push((bound, above, matches!(op, BinaryOp::Lt | BinaryOp::Gt)));
				}
				_ => open = true,
			}
		}
		let beside = |a: &MathNode| {
			conds.iter().fold(a.clone(), |a, c| {
				let c = match c {
					MathNode::Binary { op, lhs, rhs } if rhs.as_ref() == x => {
						MathNode::binary(mirrored(*op), x.clone(), lhs.as_ref().clone())
					}
					c => (**c).clone(),
				};
				MathNode::binary(BinaryOp::And, a, c)
			})
		};
		let least = least_size(bounds.iter().map(|b| b.0).chain(without.iter().copied()));
		let near = |t: f64, bound: f64| (t - bound).abs() < rounding(bound.abs().max(t.abs()), least);
		let meets = |t: f64| {
			let on_its_side = |(bound, above, strict): &(f64, bool, bool)| {
				if near(t, *bound) {
					!strict
				} else {
					(t > *bound) == *above
				}
			};
			bounds.iter().all(on_its_side) && !without.iter().any(|w| near(t, *w))
		};
		let mut alts = Vec::new();
		split_or(r, &mut alts);
		let mut parts = Vec::new();
		for a in alts {
			let mut own = Vec::new();
			split_and(&a, &mut own);
			let Some(at) = equal_to(own[0].clone(), x) else {
				return Ok(None);
			};
			let Some(count) = count_in(own[0]) else {
				match self.number(&at, s) {
					Some(value) if own.len() == 1 && !open => parts.extend(meets(value).then(|| a.clone())),
					_ => parts.push(beside(&a)),
				}
				continue;
			};
			if open || free_names(&at).len() > 1 {
				parts.push(beside(&a));
				continue;
			}
			let Some(mut counts) = Counts::read(&own[1..], &count) else {
				return Ok(None);
			};
			let place = |k: u64| self.number(&substitute(&at, &count, &MathNode::int(k)), s);
			let line = match (place(0), place(1), place(2)) {
				(Some(p0), Some(p1), Some(p2)) => {
					let step = p1 - p0;
					((p2 - p1 - step).abs() < 1e-9 * step.abs() && step.abs() > 1e-9 * p0.abs()).then_some((p0, step))
				}
				_ => None,
			};
			let Some((p0, step)) = line else {
				// √(@n1*π)
				let all = self.members(&at, &count, &|t, _| Some(meets(t)), s);
				let Some(all) = all.filter(|all| all.iter().all(|m| m.step == 1)) else {
					parts.push(beside(&a));
					continue;
				};
				for mut m in all {
					m.counts = m.counts.and(counts.clone());
					parts.extend(self.listed(x, &at, &count, m, s)?);
				}
				continue;
			};
			for w in &without {
				let k = (w - p0) / step;
				if (k - k.round()).abs() < 1e-9 {
					let mut hole = Counts::default();
					hole.without.push(k.round() as i64);
					counts = counts.and(hole);
				}
			}
			for (bound, above, strict) in &bounds {
				// The first whole number on the side of the bound.
				let from = (bound - p0) / step;
				let whole = (from - from.round()).abs() < 1e-9;
				let up = *above == (step > 0.0);
				let first = match (whole, up) {
					(true, _) if !strict => from.round(),
					(true, true) => from.round() + 1.0,
					(true, false) => from.round() - 1.0,
					(false, true) => from.ceil(),
					(false, false) => from.floor(),
				};
				let mut side = Counts::default();
				*(if up { &mut side.from } else { &mut side.to }) = Some(first as i64);
				counts = counts.and(side);
			}
			if matches!((counts.from, counts.to), (Some(a), Some(b)) if a > b) {
				continue;
			}
			let few = Members {
				step: 1,
				first: 0,
				counts,
			};
			parts.extend(self.listed(x, &at, &count, few, s)?);
		}
		let all = parts.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
		Ok(Some(all.unwrap_or(MathNode::Constant(Constant::False))))
	}
}

/// `solution and @n1≥1 and @n1≠3`.
fn with_counts(solution: MathNode, count: &str, c: &Counts) -> MathNode {
	let from = c.from.map(|k| (BinaryOp::Ge, k));
	let to = c.to.map(|k| (BinaryOp::Le, k));
	let without = c.without.iter().map(|k| (BinaryOp::Ne, *k));
	from.into_iter()
		.chain(to)
		.chain(without)
		.fold(solution, |all, (op, k)| {
			let part = MathNode::binary(op, MathNode::sym(count), integer(k));
			MathNode::binary(BinaryOp::And, all, part)
		})
}

/// What `n` itself cannot be 0 in: the divisor of a fraction, the angle of tan as cos(u), u of ln(u).
fn divisor(n: &MathNode) -> Option<MathNode> {
	match n {
		MathNode::Binary {
			op: BinaryOp::Div, rhs, ..
		} => Some(rhs.as_ref().clone()),
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} if matches!(rhs.as_ref(), MathNode::Prefix { op: PrefixOp::Neg, .. }) => Some(lhs.as_ref().clone()),
		MathNode::Call { name, args } => {
			let u = args.first()?.clone();
			match name.to_lowercase().as_str() {
				"tan" | "sec" => Some(MathNode::call("cos", vec![u])),
				"cot" | "csc" => Some(MathNode::call("sin", vec![u])),
				"ln" | "log" => Some(u),
				_ => None,
			}
		}
		_ => None,
	}
}

/// What `n` would be with each of its terms positive: its rounding is a part of that.
pub(super) fn size_of(n: &MathNode) -> MathNode {
	use BinaryOp::{Add, Div, Mul, Pow, Sub};
	let abs = |n: &MathNode| MathNode::call("abs", vec![n.clone()]);
	match n {
		MathNode::Binary {
			op: Add | Sub,
			lhs,
			rhs,
		} => MathNode::binary(Add, size_of(lhs), size_of(rhs)),
		MathNode::Binary { op: Mul, lhs, rhs } => MathNode::binary(Mul, size_of(lhs), size_of(rhs)),
		MathNode::Binary { op: Div, lhs, rhs } => MathNode::binary(Div, size_of(lhs), abs(rhs)),
		MathNode::Binary { op: Pow, lhs, rhs } if free_names(rhs).is_empty() => match rhs.as_ref() {
			MathNode::Prefix { op: PrefixOp::Neg, .. } => abs(n),
			_ => MathNode::binary(Pow, size_of(lhs), rhs.as_ref().clone()),
		},
		MathNode::Call { name, args } if name == nspire_math::SQRT && args.len() == 1 => {
			MathNode::call(name, vec![size_of(&args[0])])
		}
		MathNode::Prefix { op: PrefixOp::Neg, arg } => size_of(arg),
		MathNode::Number(_) | MathNode::Symbol(_) | MathNode::Constant(_) => abs(n),
		n => MathNode::binary(Add, MathNode::int(1), abs(n)),
	}
}

/// `n` where the root of a value next to 0 is 0, beside its terms: 1-cos(2*π) can come out as −2ᴇ−17.
fn rounded_roots(n: &MathNode) -> MathNode {
	let n = map_children(n, |c| Ok(rounded_roots(c))).unwrap_or_else(|_| n.clone());
	match n {
		MathNode::Call { name, args } if name == nspire_math::SQRT && args.len() == 1 => {
			// A far member of a family makes cos(x) less exact.
			let part = if holds(&args[0], &|c| matches!(c, MathNode::Call { .. })) {
				1e-8
			} else {
				1e-12
			};
			let limit = MathNode::binary(BinaryOp::Mul, commands::float(part), size_of(&args[0]));
			let small = MathNode::binary(BinaryOp::Le, MathNode::call("abs", args.clone()), limit);
			let u = MathNode::call("when", vec![small, MathNode::int(0), args[0].clone()]);
			MathNode::call(&name, vec![u])
		}
		n => n,
	}
}

/// `n` with powers that numbers can hold: ℯ^(−1000) would be 0 and ℯ^(1000) infinite, and each has a sign.
pub(super) fn in_range(n: &MathNode, x: &str, env: &Env<'_>) -> MathNode {
	const MOST: f64 = 700.0;
	let key = name_key(x);
	if !free_names(n).contains(&key) {
		return n.clone();
	}
	let n = map_children(n, |c| Ok(in_range(c, x, env))).unwrap_or_else(|_| n.clone());
	let MathNode::Binary {
		op: BinaryOp::Pow,
		lhs,
		rhs,
	} = &n
	else {
		return n;
	};
	let base = nspire_math::eval::compile(lhs, "\u{1}", env, AngleMode::Radian);
	let size = base.map_or(f64::NAN, |b| b.eval(0.0)).ln().abs();
	if !size.is_normal() || !free_names(rhs).contains(&key) {
		return n;
	}
	let end = commands::float(MOST / size);
	let when = |op, end: MathNode, other| {
		let past = MathNode::binary(op, rhs.as_ref().clone(), end.clone());
		MathNode::call("when", vec![past, end, other])
	};
	let below = when(BinaryOp::Lt, MathNode::negate(end.clone()), rhs.as_ref().clone());
	MathNode::binary(BinaryOp::Pow, lhs.as_ref().clone(), when(BinaryOp::Gt, end, below))
}

/// The first part of `n` that is `wanted`, the outer one before those in it.
fn first_of(n: &MathNode, wanted: &dyn Fn(&MathNode) -> bool) -> Option<MathNode> {
	let mut found = None;
	visit(n, &mut |c| {
		if found.is_none() && wanted(c) {
			found = Some(c.clone());
		}
	});
	found
}

#[cfg(test)]
mod tests {
	use super::*;

	fn of(holds: fn(i64) -> bool) -> Option<Vec<Members>> {
		let known: Vec<(i64, bool)> = (-50..=50).map(|k| (k, holds(k))).collect();
		pattern(&known)
	}

	fn members(step: i64, first: i64, from: Option<i64>, to: Option<i64>, without: &[i64]) -> Members {
		let without = without.to_vec();
		Members {
			step,
			first,
			counts: Counts { from, to, without },
		}
	}

	#[test]
	fn patterns_of_members() {
		assert_eq!(of(|_| true), Some(vec![members(1, 0, None, None, &[])]));
		assert_eq!(of(|_| false), Some(Vec::new()));
		assert_eq!(of(|k| k != 0), Some(vec![members(1, 0, None, None, &[0])]));
		assert_eq!(of(|k| k >= 10), Some(vec![members(1, 0, Some(10), None, &[])]));
		assert_eq!(of(|k| k * k < 9), Some(vec![members(1, 0, Some(-2), Some(2), &[])]));
		assert_eq!(
			of(|k| k * k > 9),
			Some(vec![
				members(1, 0, None, Some(-4), &[]),
				members(1, 0, Some(4), None, &[])
			])
		);
		assert_eq!(of(|k| k % 2 == 0), Some(vec![members(2, 0, None, None, &[])]));
		assert_eq!(
			of(|k| k == 3 || k == 9),
			Some(vec![members(1, 0, Some(3), Some(9), &[4, 5, 6, 7, 8])])
		);
		assert_eq!(
			of(|k| k > 0 && k % 3 != 0),
			Some(vec![
				members(3, 1, Some(0), None, &[]),
				members(3, -1, Some(1), None, &[])
			])
		);
		assert_eq!(of(|k| k == 0 || k * k * k % 7 == 1 && k > 5), None);
	}

	#[test]
	fn counts_of_both() {
		let some = |from, to, without: &[i64]| members(1, 0, from, to, without).counts;
		assert_eq!(
			some(None, None, &[0]).and(some(Some(0), None, &[])),
			some(Some(1), None, &[])
		);
		assert_eq!(
			some(None, None, &[0]).and(some(Some(-3), None, &[])),
			some(Some(-3), None, &[0])
		);
		assert_eq!(
			some(Some(2), None, &[]).and(some(Some(1), Some(5), &[])),
			some(Some(2), Some(5), &[])
		);
	}
}
