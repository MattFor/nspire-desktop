//! Definite integrals with numbers as bounds. The engine takes F(b)−F(a), also across a pole (∫(1/x,x,−1,1) as 0),
//! so the integrand decides whether there is a value.

use super::calculus::{holds, is_integral};
use super::*;

/// Points of the search for poles.
const GRID: usize = 720;

/// Whether `n` is a power with `x` below and above: x^x.
pub(super) fn own_power(n: &MathNode, x: &str) -> bool {
	let of_x = |n: &MathNode| free_names(n).contains(&name_key(x));
	matches!(n, MathNode::Binary { op: BinaryOp::Pow, lhs, rhs } if of_x(lhs) && of_x(rhs))
}

/// `n` with its open integrals hidden from the engine.
pub(super) fn held(n: &MathNode) -> MathNode {
	match n {
		MathNode::Call { name, args } if is_integral(name) => {
			MathNode::call(&format!("{}{HELD}", nspire_math::INTEGRAL), args.clone())
		}
		n => map_children(n, |c| Ok(held(c))).unwrap_or_else(|_| n.clone()),
	}
}

pub(super) fn released(n: &MathNode) -> MathNode {
	match map_children(n, |c| Ok(released(c))).unwrap_or_else(|_| n.clone()) {
		MathNode::Call { name, args } if is_integral(name.trim_end_matches(HELD)) => {
			MathNode::call(nspire_math::INTEGRAL, args)
		}
		n => n,
	}
}

/// Whether `n` is an integral from one number to another whose answer is a decimal.
fn decimal_integral(n: &MathNode, s: &DisplaySettings) -> bool {
	let decimal =
		s.calculation == CalculationMode::Approximate || s.calculation == CalculationMode::Auto && contains_float(n);
	decimal
		&& matches!(n, MathNode::Call { name, args } if is_integral(name) && args.len() == 4)
		&& free_names(n).is_empty()
}

/// `n` with the numbers of `row` for the letters.
fn put(n: &MathNode, names: &[String], row: &[f64]) -> MathNode {
	(names.iter().zip(row)).fold(n.clone(), |n, (v, at)| substitute(&n, v, &commands::float(*at)))
}

/// The place that is `part` of the way from `a` to `b`.
fn part_way(a: &MathNode, b: &MathNode, part: f64) -> MathNode {
	let width = MathNode::binary(BinaryOp::Sub, b.clone(), a.clone());
	let width = MathNode::binary(BinaryOp::Mul, width, commands::float(part));
	MathNode::binary(BinaryOp::Add, a.clone(), width)
}

/// What is 0 at the corners and jumps of `f`: x-a for abs(x-a), √((x-a)^2), max(x,a) and when(x<a,0,1). `slope` is
/// that of a written-out square.
fn corners_in(f: &MathNode, x: &str, slope: impl Fn(&MathNode) -> Option<MathNode>) -> Vec<MathNode> {
	let mut all = Vec::new();
	let apart = |u: &MathNode, v: &MathNode| MathNode::binary(BinaryOp::Sub, u.clone(), v.clone());
	let under_root = |v: &MathNode| match v {
		MathNode::Binary {
			op: BinaryOp::Pow, lhs, ..
		} => Some(lhs.as_ref().clone()),
		_ => slope(v),
	};
	visit(f, &mut |c| match c {
		MathNode::Call { name, args } => match (name.to_lowercase().as_str(), args.as_slice()) {
			("abs" | "sign", [u]) => all.push(u.clone()),
			("max" | "min", [u, v]) => all.push(apart(u, v)),
			(nspire_math::SQRT, [v]) => all.extend(under_root(v)),
			_ => {}
		},
		// ((x-a)^2)^(1/2)
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} if !matches!(rhs.as_ref(), MathNode::Number(_)) => all.extend(under_root(lhs)),
		MathNode::Binary { op, lhs, rhs } if is_relation(*op) => all.push(match lhs.as_ref() {
			MathNode::Binary { op, rhs: middle, .. } if is_relation(*op) => apart(middle, rhs),
			_ => apart(lhs, rhs),
		}),
		_ => {}
	});
	all.retain(|u| free_names(u).contains(&name_key(x)));
	all
}

impl GiacCas {
	/// `n` with ∞, −∞ or undef for each definite integral that has no value.
	pub(super) fn checked_integrals(&mut self, n: &MathNode, s: &DisplaySettings) -> MathNode {
		// ∫(1/(x-a),x,0,2)|a=1: the value decides whether there is a pole.
		if let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = n
		{
			let mut conds = Vec::new();
			split_and(rhs, &mut conds);
			let given = conds.iter().fold(lhs.as_ref().clone(), |n, c| match c {
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} => match lhs.as_ref() {
					MathNode::Symbol(v) if !holds(&n, &|c| over(c, v)) => substitute(&n, v, rhs),
					_ => n,
				},
				_ => n,
			});
			let outer = self.bounds.clone();
			self.bounds.extend(conds.iter().map(|c| (*c).clone()));
			// ∫(max(x,a),x,0,a) is a^2/2 for a<0 alone.
			conds.retain(|c| !is_equation(c));
			let mut assumed = Vec::new();
			let possible = self.assume(&conds, false, &mut assumed, s).is_ok();
			let checked = if possible {
				self.checked_integrals(&given, s)
			} else {
				given.clone()
			};
			self.forget(&assumed);
			self.bounds = outer;
			let lhs = if checked == given {
				lhs.as_ref().clone()
			} else {
				checked
			};
			return MathNode::binary(BinaryOp::With, lhs, rhs.as_ref().clone());
		}
		if let MathNode::Call { name, args } = n
			&& is_integral(name)
			&& let [f, MathNode::Symbol(x), a, b] = args.as_slice()
			&& let Some(value) = self.divergence_for_all(f, x, a, b, s)
		{
			return value;
		}
		if let Some(value) = self.measured(n, s) {
			return value;
		}
		if let Some(value) = self.with_letters(n, s) {
			return value;
		}
		// Beside other terms the engine writes t^t as ℯ^(t*ln(t)) in an integral that stays open.
		if let MathNode::Call { name, args } = n
			&& name == nspire_math::INTEGRAL
			&& let [f, x @ MathNode::Symbol(v)] = args.as_slice()
			&& holds(f, &|c| own_power(c, v))
			&& self.find(v).is_none()
			&& let Ok(r) = self.integral_terms(f, x, v, s)
		{
			return held(&r);
		}
		// The engine's x*floor(x) jumps, and F(b)−F(a) of it is wrong. TI shows this integral as typed.
		if let MathNode::Call { name, args } = n
			&& is_integral(name)
			&& let [f, MathNode::Symbol(x)] = args.as_slice()
			&& holds(
				f,
				&|c| matches!(c, MathNode::Call { name, args } if steps(name) && args.iter().any(|a| free_names(a).contains(&name_key(x)))),
			) {
			return MathNode::call(&format!("{}{HELD}", nspire_math::INTEGRAL), args.clone());
		}
		// Nor does it know where floor(a*x) jumps, or how many jumps there are up to x=a.
		if let MathNode::Call { name, args } = n
			&& is_integral(name)
			&& let [f, MathNode::Symbol(x), a, b] = args.as_slice()
			&& steps_in(f, x)
		{
			let letter = |n: &MathNode, but: &str| free_names(n).iter().any(|k| k != but && self.find(k).is_none());
			let key = name_key(x);
			if [a, b].into_iter().any(|n| letter(n, ""))
				|| holds(
					f,
					&|c| matches!(c, MathNode::Call { name, .. } if steps(name) && steps_in(c, x) && letter(c, &key)),
				) {
				return held(n);
			}
			let g = with_floors(f);
			if g != *f {
				let args = vec![g, MathNode::sym(x), a.clone(), b.clone()];
				return self
					.expression(&MathNode::call(name, args), s)
					.unwrap_or_else(|_| held(n));
			}
		}
		if self.is_partly_not_real(n, s) {
			// It ends in TI's error for such a number, as ∫(√(x),x,−1,1) does.
			return MathNode::call(nspire_math::SQRT, vec![MathNode::negate(MathNode::int(1))]);
		}
		if self.is_misvalued(n, s) {
			return held(n);
		}
		// The engine needs the integral itself for the slope of 2*∫(t^t,t).
		let open = |c: &MathNode| {
			matches!(c, MathNode::Call { name, args } if name == nspire_math::INTEGRAL
				&& matches!(args.as_slice(), [f, MathNode::Symbol(v)] if holds(f, &|c| own_power(c, v))))
		};
		if limits::derivative_of(n).is_some_and(|(body, _)| holds(body, &open)) {
			return n.clone();
		}
		map_children(n, |c| Ok(self.checked_integrals(c, s))).unwrap_or_else(|_| n.clone())
	}

	/// Whether the function of a definite integral is not real on a stretch: 2*x*√(x^2-1) between −1 and 1. The engine
	/// has a value for it all the same.
	pub(super) fn is_partly_not_real(&self, n: &MathNode, s: &DisplaySettings) -> bool {
		let MathNode::Call { name, args } = n else { return false };
		let [f, MathNode::Symbol(x), a, b] = args.as_slice() else {
			return false;
		};
		// A place without a value is another thing.
		let undef = |c: &MathNode| match c {
			MathNode::Constant(Constant::Undef) => true,
			MathNode::Call { name, .. } => ["when", "piecewise"].contains(&name.to_lowercase().as_str()),
			_ => false,
		};
		if !is_integral(name)
			|| s.complex != ComplexFormat::Real
			|| holds(&self.with_definitions(f, calculus::DEPTH), &undef)
		{
			return false;
		}
		let (Some(low), Some(high), Some(g)) = (self.number(a, s), self.number(b, s), self.sampled(f, x, s)) else {
			return false;
		};
		// x^2-200000001*x+10000000100000000 is rounded to 0 around 10^8, where sign and ln have no value.
		let nothing = |k: i32| {
			g.eval(low + (high - low) * (f64::from(k) + 0.5) / 32.0).is_nan() && {
				let part = MathNode::binary(
					BinaryOp::Div,
					commands::integer(i64::from(2 * k + 1)),
					MathNode::int(64),
				);
				let width = MathNode::binary(BinaryOp::Sub, b.clone(), a.clone());
				let at = MathNode::binary(BinaryOp::Mul, width, part);
				let at = MathNode::binary(BinaryOp::Add, a.clone(), at);
				let exact = self.with_exact_parts(&self.with_definitions(f, calculus::DEPTH), x, &at, s);
				self.number(&exact, s).is_none()
			}
		};
		(high - low).is_finite() && high != low && (0..31).any(|k| nothing(k) && nothing(k + 1))
	}

	/// Whether a definite integral with letters has a real function for some of their numbers.
	pub(super) fn is_real_somewhere(
		&self,
		f: &MathNode,
		x: &MathNode,
		a: &MathNode,
		b: &MathNode,
		s: &DisplaySettings,
	) -> bool {
		let whole = MathNode::List(vec![f.clone(), a.clone(), b.clone()]);
		let MathNode::Symbol(t) = x else { return false };
		let mut names = free_names(&whole);
		names.retain(|v| *v != name_key(t) && self.find(v).is_none());
		!names.is_empty()
			&& [0.73, -1.31, 2.17].into_iter().any(|at| {
				let row: Vec<f64> = (0..names.len()).map(|k| at + 0.1 * k as f64).collect();
				let [f, a, b] = [f, a, b].map(|n| put(n, &names, &row));
				let there = |part| self.number(&substitute(&f, t, &part_way(&a, &b, part)), s).is_some();
				[0.137, 0.381, 0.619].into_iter().all(there)
			})
	}

	/// `f` at x=`at`, its polynomials and fractions worked out without rounding.
	fn with_exact_parts(&self, f: &MathNode, x: &str, at: &MathNode, s: &DisplaySettings) -> MathNode {
		if let Some(part) = solve::fractions(f).filter(|p| systems::rational_in(p, &[MathNode::sym(x)])) {
			let mut auto = *s;
			auto.calculation = CalculationMode::Auto;
			let value = evaluate(&substitute(&part, x, at), &self.env(), &auto);
			return value.map_or_else(|_| substitute(f, x, at), |v| v.to_node());
		}
		map_children(f, |c| Ok(self.with_exact_parts(c, x, at, s))).unwrap_or_else(|_| substitute(f, x, at))
	}

	/// Whether the engine has a wrong value for a definite integral with a letter, or one that no numbers for the
	/// letters show to be right: it lets the antiderivative of abs(x^2-a) jump at √(a).
	fn is_misvalued(&mut self, n: &MathNode, s: &DisplaySettings) -> bool {
		let MathNode::Call { name, args } = n else { return false };
		let [f, MathNode::Symbol(x), a, b] = args.as_slice() else {
			return false;
		};
		let mut names: Vec<String> = [f, a, b].into_iter().flat_map(free_names).collect();
		names.sort();
		names.dedup();
		names.retain(|v| *v != name_key(x) && self.find(v).is_none());
		if !is_integral(name) || names.is_empty() {
			return false;
		}
		let corners = corners_in(f, x, |v| self.slope_of_square(v, x, s));
		if corners.is_empty() {
			return false;
		}
		let r = match self.engine_answer_unchecked(n, s) {
			Ok(r) => r,
			// Another try could be in time, and nothing would check it.
			Err(e) => return e.code() == 180,
		};
		let before = self.warnings.borrow().clone();
		// (2*a-1)/2 is right for ∫(abs(x-a),x,0,1)|a>1 alone.
		let equal: Vec<_> = (self.bounds.iter())
			.filter_map(|c| match c {
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} => match lhs.as_ref() {
					MathNode::Symbol(v) => Some((v.clone(), rhs.as_ref().clone())),
					_ => None,
				},
				_ => None,
			})
			.collect();
		let conds = self.bounds.iter().filter(|c| !is_equation(c));
		let mut conds: Vec<_> = conds
			.map(|c| equal.iter().fold(c.clone(), |c, (v, value)| substitute(&c, v, value)))
			.collect();
		conds.retain(|c| {
			let own = free_names(c);
			!own.is_empty() && own.iter().all(|v| names.contains(v))
		});
		let sum = |f: &MathNode, a: &MathNode, b: &MathNode| {
			let args = vec![f.clone(), args[1].clone(), a.clone(), b.clone()];
			match evaluate(&MathNode::call("nInt", args), &self.env(), s) {
				Ok(v @ Value::Number(_)) => self.number(&v.to_node(), s),
				_ => None,
			}
		};
		let signed = holds(
			&r,
			&|c| matches!(c, MathNode::Call { name, .. } if name.eq_ignore_ascii_case("sign")),
		);
		let mut met = false;
		let rows = self.numbers_by_corners(&corners, args, &names, &conds, s);
		let wrong = rows.iter().any(|row| {
			let [f, a, b, value] = [f, a, b, &r].map(|n| put(n, &names, row));
			// sign(x) has no value at 0, the first sample between −a and a.
			let whole = sum(&f, &a, &b).or_else(|| {
				let middle = part_way(&a, &b, 0.414);
				Some(sum(&f, &a, &middle)? + sum(&f, &middle, &b)?)
			});
			whole.is_some_and(|v| match self.number(&value, s) {
				Some(r) => {
					met = true;
					(v - r).abs() > 1e-4 * (1.0 + v.abs())
				}
				// sign(abs(a)-a) has no value for any a>0, sign(a-1) only at 1.
				None => {
					let near = row
						.iter()
						.zip(1..)
						.map(|(v, k)| v + 1e-3 * f64::from(k) * (1.0 + v.abs()));
					let near: Vec<_> = near.collect();
					signed && self.number(&put(&r, &names, &near), s).is_none()
				}
			})
		});
		self.warnings.replace(before);
		wrong || !met
	}

	/// What is 0 where the root of `v` has corners, if `v` is a square times a number: x^4-8*x^2+16 is (x^2-4)^2.
	fn slope_of_square(&self, v: &MathNode, x: &str, s: &DisplaySettings) -> Option<MathNode> {
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		let v = solve::fractions(v).filter(|v| free_names(v).contains(&name_key(x)))?;
		let at = |place: i64| {
			let letters = (free_names(&v).into_iter()).filter(|n| *n == name_key(x) || self.find(n).is_none());
			let v = letters.zip(0..).fold(v.clone(), |v, (name, k)| {
				let value = if name == name_key(x) { place } else { 101 + 110 * k };
				substitute(&v, &name, &commands::integer(value))
			});
			match evaluate(&v, &self.env(), &auto) {
				Ok(Value::Number(Num::Exact(v))) if *v.numer() > 0.into() => Some(v),
				_ => None,
			}
		};
		// Between values of another polynomial the ratios are no squares.
		let square = |n: &num_bigint::BigInt| n.sqrt().pow(2) == *n;
		let first = at(1009)?;
		for place in [2003, 3001, 4001] {
			let ratio = at(place)? / &first;
			(square(ratio.numer()) && square(ratio.denom())).then_some(())?;
		}
		let beside = |step: f64| {
			let to = MathNode::binary(BinaryOp::Add, MathNode::sym(x), commands::float(step));
			substitute(&v, x, &to)
		};
		Some(MathNode::binary(BinaryOp::Sub, beside(1e-4), beside(-1e-4)))
	}

	/// Numbers for the letters of the integral with these `args` that meet `conds`: by the ends of these, of both signs
	/// and in each order, and those that put a corner of its function between its bounds.
	fn numbers_by_corners(
		&self,
		corners: &[MathNode],
		args: &[MathNode],
		names: &[String],
		conds: &[MathNode],
		s: &DisplaySettings,
	) -> Vec<Vec<f64>> {
		const STEPS: [f64; 3] = [0.618_034, 0.754_878, 0.569_840];
		const MOST: usize = 24;
		let [f, MathNode::Symbol(x), a, b] = args else {
			return Vec::new();
		};
		let meets = |row: &Vec<f64>| {
			conds.iter().all(|c| {
				let holds = periodic::truth(&put(c, names, row), x, &self.env(), s.angle);
				holds.is_none_or(|holds| holds(0.0))
			})
		};
		let part = |i: u32, k: usize| (f64::from(i) * STEPS[k % 3] + 0.21 * (k / 3) as f64).fract();
		let ends = [a, b].into_iter().filter_map(|e| self.number(e, s));
		let ends: Vec<_> = ends.filter(|e| e.is_finite()).collect();
		let far = 1.0 + 1.3 * ends.iter().fold(0.0, |far: f64, e| far.max(e.abs()));
		let mut all = Vec::new();
		if !conds.is_empty() {
			all = self.numbers_for(names, &conds.iter().collect::<Vec<_>>(), f, s);
			all.truncate(8);
			// For a>−1 and b>5 and a≥b both have to be past 5.
			let mut by = ends;
			by.push(0.0);
			conds.iter().for_each(|c| {
				visit(c, &mut |c| {
					if matches!(c, MathNode::Number(_)) {
						by.extend(self.number(c, s));
					}
				})
			});
			let by: Vec<_> = by.iter().flat_map(|v| [*v, -v]).collect();
			let by: Vec<_> = (by.iter())
				.flat_map(|v| [0.37, -0.41, 1.9, -2.3, 7.0 + v.abs(), -8.0 - v.abs()].map(|d| v + d))
				.collect();
			let pick = |i: u32, k: usize| by[(part(i, k) * by.len() as f64) as usize];
			let picked = (1..=400).map(|i| (0..names.len()).map(|k| pick(i, k)).collect::<Vec<_>>());
			all.extend(picked.filter(&meets).take(12));
		}
		all.extend((1..=12).map(|i| {
			(0..names.len())
				.map(|k| far * (2.0 * part(i, k) - 1.0))
				.collect::<Vec<_>>()
		}));
		all.retain(&meets);
		if all.is_empty() {
			return all;
		}
		let mut found = Vec::new();
		// The numbers of the other letters do not matter where there is one.
		let others = if names.len() == 1 { 1 } else { all.len() };
		for row in &all[..others] {
			for ((k, name), part) in names
				.iter()
				.enumerate()
				.flat_map(|n| [0.29, 0.54, 0.83].map(|part| (n, part)))
			{
				let at = part_way(a, b, part);
				for u in corners {
					let own = (names.iter().zip(row)).filter(|(v, _)| *v != name);
					let u = own.fold(substitute(u, x, &at), |u, (v, at)| {
						substitute(&u, v, &commands::float(*at))
					});
					let zero = MathNode::binary(BinaryOp::Eq, u, MathNode::int(0));
					found.extend(self.ends_in(&[&zero], name, s).into_iter().map(|v| {
						let mut row = row.clone();
						row[k] = v;
						row
					}));
				}
			}
		}
		found.retain(&meets);
		let step = found.len().div_ceil(MOST).max(1);
		all.extend(found.into_iter().step_by(step));
		all
	}

	/// ∫(a*x,x,0,1) in Approximate mode: the engine would add up samples with the letter in them. The decimals of the
	/// exact integral.
	fn with_letters(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let MathNode::Call { name, args } = n else { return None };
		let [f, MathNode::Symbol(x), _, _] = args.as_slice() else {
			return None;
		};
		let letter = |k: &String| *k != name_key(x) && self.find(k).is_none();
		let open = free_names(f).iter().any(letter) || holds(f, &|c| self.valueless_call(c, s));
		if s.calculation != CalculationMode::Approximate || !is_integral(name) || !open {
			return None;
		}
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		let whole = fractions(n)?;
		if self.is_misvalued(&whole, &auto) {
			return Some(held(n));
		}
		let exact = match self.engine_answer_unchecked(&whole, &auto) {
			Err(e) if e.code() == 180 => return None,
			Err(_) => return Some(held(n)),
			Ok(exact) => exact,
		};
		let open = holds(
			&exact,
			&|c| matches!(c, MathNode::Call { name, .. } if is_integral(name)),
		);
		if open {
			return Some(held(n));
		}
		self.decimals(&exact, &auto).ok()
	}

	/// `result`, an answer to `n`, with the number of each integral with decimals in it that `n` does not have itself.
	pub(super) fn with_measured(&mut self, result: &MathNode, n: &MathNode, s: &DisplaySettings) -> MathNode {
		if holds(n, &|c| c == result) || matches!(n, MathNode::Call { name, .. } if is_integral(name)) {
			return result.clone();
		}
		if decimal_integral(result, s)
			&& let MathNode::Call { args, .. } = result
		{
			let before = self.warnings.borrow().clone();
			let own = evaluate(&MathNode::call("nInt", args.clone()), &self.env(), s);
			let doubtful = self.warnings.replace(before.clone()) != before;
			if let Ok(v @ Value::Number(_)) = own
				&& !doubtful
			{
				return v.to_node();
			}
			return self.measured(result, s).unwrap_or_else(|| result.clone());
		}
		map_children(result, |c| Ok(self.with_measured(c, n, s))).unwrap_or_else(|_| result.clone())
	}

	/// The number of a definite integral with decimals where the engine's is wrong: its samples miss a narrow peak, so
	/// ∫(ℯ^(−x^2),x,−1000,1000) comes out as half, and beside a pole they are far off. The exact integral counts then,
	/// or the one of `nInt` where there is none.
	fn measured(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let MathNode::Call { args, .. } = n else { return None };
		let [f, x, a, b] = args.as_slice() else { return None };
		if !decimal_integral(n, s) {
			return None;
		}
		let engine = self.engine_answer_unchecked(n, s).ok()?;
		let engine = self.number(&engine, s)?;
		let before = self.warnings.borrow().clone();
		let sum = |f: &MathNode| {
			let args = vec![f.clone(), x.clone(), a.clone(), b.clone()];
			match evaluate(&MathNode::call("nInt", args), &self.env(), s) {
				Ok(v @ Value::Number(_)) => Some(v.to_node()),
				_ => None,
			}
		};
		let own = sum(f);
		let near = own.as_ref().and_then(|own| self.number(own, s));
		// Parts that cancel leave no more digits than their size gives.
		let same = near.is_some_and(|value| {
			let apart = (engine - value).abs();
			apart <= 1e-5 * value.abs()
				|| sum(&MathNode::call("abs", vec![f.clone()]))
					.and_then(|size| self.number(&size, s))
					.is_none_or(|size| apart <= 1e-8 * size.abs())
		});
		let settled = *self.warnings.borrow() == before;
		if !settled {
			self.warnings.replace(before);
		}
		// Beside a pole both have some digits only: ∫(1/(x-1)^2,x,1.000001,2) is 999999.
		let close = near.is_some_and(|value| (engine - value).abs() <= 1e-12 * value.abs());
		if settled && same && close {
			return None;
		}
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		let exact = fractions(n)
			.and_then(|n| self.engine_answer_unchecked(&n, &auto).ok())
			.filter(|r| !contains_float(r))
			.and_then(|r| match sums::infinite(&r) {
				Some(_) => Some(r),
				None => self.decimals(&r, &auto).ok(),
			})
			.filter(|r| self.number(r, s).is_some_and(|v| v.is_finite() || own.is_none()));
		if settled && same {
			let value = exact.as_ref().and_then(|r| self.number(r, s))?;
			return exact.filter(|_| (engine - value).abs() <= 1e-5 * value.abs());
		}
		exact.or(own.filter(|_| settled))
	}

	/// ∫(x^(1/3),x,−1,1) in parts where the root is of a positive number: the engine has complex numbers for the odd
	/// root of a negative one. `None` without such a root.
	pub(super) fn over_odd_roots(
		&mut self,
		f: &MathNode,
		x: &MathNode,
		a: &MathNode,
		b: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let (Some(from), Some(to)) = (self.number(a, s), self.number(b, s)) else {
			return Ok(None);
		};
		let mut bases = Vec::new();
		visit(f, &mut |c| {
			if let MathNode::Binary {
				op: BinaryOp::Pow,
				lhs,
				rhs,
			} = c
				&& odd_root(rhs).is_some()
				&& free_names(lhs).contains(&name_key(v))
			{
				bases.push(lhs.as_ref().clone());
			}
		});
		if bases.is_empty() {
			return Ok(None);
		}
		let mut ends = vec![(a.clone(), from), (b.clone(), to)];
		for base in bases {
			let zero = MathNode::binary(BinaryOp::Eq, base, MathNode::int(0));
			let Ok(found) = self.engine_answer(&MathNode::call("solve", vec![zero, x.clone()]), s) else {
				return Ok(None);
			};
			let mut alts = Vec::new();
			split_or(&found, &mut alts);
			alts.retain(|a| *a != MathNode::Constant(Constant::False));
			for a in alts {
				let Some(at) = periodic::equal_to(a, x) else {
					return Ok(None);
				};
				let Some(value) = self.number(&at, s) else {
					return Ok(None);
				};
				if from.min(to) < value && value < from.max(to) {
					ends.push((at, value));
				}
			}
		}
		ends.sort_by(|a, b| a.1.total_cmp(&b.1));
		ends.dedup_by(|b, a| a.1 == b.1);
		if from > to {
			ends.reverse();
		}
		let mut sum = MathNode::int(0);
		for w in ends.windows(2) {
			let middle = match (w[0].1, w[1].1) {
				(l, r) if l.is_finite() && r.is_finite() => f64::midpoint(l, r),
				(l, r) if l.is_finite() => l + r.signum(),
				(l, r) if r.is_finite() => r + l.signum(),
				_ => 0.0,
			};
			let part = self.with_positive_bases(f, v, middle, s);
			let args = vec![part, x.clone(), w[0].0.clone(), w[1].0.clone()];
			match self.engine_answer(&MathNode::call(nspire_math::INTEGRAL, args.clone()), s) {
				Err(e) if e.code() == 180 => return Err(e),
				Err(_) => return Ok(None),
				// Giac 1.9 finds no value of 1/(1-x^2)^(1/3) up to its pole at 1.
				Ok(MathNode::Constant(Constant::Undef)) => {
					let n = MathNode::call("nInt", args);
					let Ok(v @ Value::Number(_)) = evaluate(&n, &self.env(), s) else {
						return Ok(None);
					};
					sum = MathNode::binary(BinaryOp::Add, sum, v.to_node());
				}
				Ok(part) => sum = MathNode::binary(BinaryOp::Add, sum, part),
			}
		}
		Ok(Some(sum))
	}

	/// `f` with −(−x)^(1/3) for x^(1/3) and (−x)^(2/3) for x^(2/3) where x is negative at `at`.
	fn with_positive_bases(&self, f: &MathNode, x: &str, at: f64, s: &DisplaySettings) -> MathNode {
		let n = map_children(f, |c| Ok(self.with_positive_bases(c, x, at, s))).unwrap_or_else(|_| f.clone());
		let MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} = &n
		else {
			return n;
		};
		let env = self.env();
		let Some(odd) = odd_root(rhs) else { return n };
		if !nspire_math::eval::compile(lhs, x, &env, s.angle).is_ok_and(|g| g.eval(at) < 0.0) {
			return n;
		}
		let power = MathNode::binary(
			BinaryOp::Pow,
			MathNode::negate(lhs.as_ref().clone()),
			rhs.as_ref().clone(),
		);
		if odd { MathNode::negate(power) } else { power }
	}

	/// The real value of a node without free names.
	pub(super) fn number(&self, n: &MathNode, s: &DisplaySettings) -> Option<f64> {
		if let Some(up) = sums::infinite(n) {
			return Some(if up { f64::INFINITY } else { f64::NEG_INFINITY });
		}
		let env = self.env();
		let f = nspire_math::eval::compile(n, "\u{1}", &env, s.angle).ok()?;
		Some(f.eval(0.0)).filter(|v| v.is_finite())
	}

	/// As `divergence`, with numbers for the names without a value: ∫(1/x,x,−a,a) has none for every a.
	pub(super) fn divergence_for_all(
		&mut self,
		f: &MathNode,
		x: &str,
		a: &MathNode,
		b: &MathNode,
		s: &DisplaySettings,
	) -> Option<MathNode> {
		// The last ones: ∫(1/(x-a),x,−2,4) has a value for them.
		const NUMBERS: [f64; 7] = [0.73, -1.31, 2.17, -0.58, 1.94, 57.3, -83.1];
		let mut names: Vec<String> = [f, a, b].into_iter().flat_map(free_names).collect();
		names.sort();
		names.dedup();
		names.retain(|v| *v != name_key(x) && self.find(v).is_none());
		if names.is_empty() {
			return self.divergence(f, x, a, b, s);
		}
		let mut values = (0..NUMBERS.len()).map(|j| {
			let put = |n: &MathNode| {
				names.iter().enumerate().fold(n.clone(), |n, (k, v)| {
					substitute(&n, v, &commands::float(NUMBERS[(j + k) % NUMBERS.len()]))
				})
			};
			self.divergence(&put(f), x, &put(a), &put(b), s)
		});
		let first = values.next()??;
		values.try_fold(first, |known, v| {
			v.map(|v| {
				if v == known {
					known
				} else {
					MathNode::Constant(Constant::Undef)
				}
			})
		})
	}

	/// ∞, −∞ or undef where the integral of `f` grows without bound; `None` where it does not, or where names in it
	/// leave that open.
	fn divergence(
		&mut self,
		f: &MathNode,
		x: &str,
		from: &MathNode,
		to: &MathNode,
		s: &DisplaySettings,
	) -> Option<MathNode> {
		let (a, b, g) = (self.number(from, s)?, self.number(to, s)?, self.sampled(f, x, s)?);
		if a == b {
			return None;
		}
		let up = a < b;
		let (lo, hi) = if up { (a, b) } else { (b, a) };
		let ends = if up { [from, to] } else { [to, from] };
		let mut terms = Vec::new();
		singular_terms(f, &mut terms);
		let mut inside = Vec::new();
		for z in terms.iter().filter_map(|z| self.sampled(z, x, s)) {
			inside.extend(near_zeros(&|x| z.eval(x), lo, hi));
		}
		inside.sort_by(f64::total_cmp);
		inside.dedup_by(|b, a| same_place(*a, *b));
		let g = |x: f64| g.eval(x);
		// 1/(x-1)^2 has a value at 1+10^(−12), which is 1 in floating point as far as a pole goes.
		let mut regular = [false; 2];
		for (k, (bound, end)) in [lo, hi].into_iter().zip(ends).enumerate() {
			if !bound.is_finite() {
				continue;
			}
			let away = |at: &&f64| !same_place(**at, bound);
			let room = inside.iter().filter(away).map(|at| (at - bound).abs());
			let room = room.fold(hi - lo, f64::min).min(1.0) * 0.1;
			regular[k] = (inside.iter().any(|at| same_place(*at, bound))
				|| growth(&g, bound, Place::Bound, room, k == 0).is_some())
				&& self.no_zero_at(&terms, x, end, s);
			inside.retain(|at| {
				if regular[k] {
					lo < *at && *at < hi
				} else {
					!same_place(*at, bound)
				}
			});
		}
		let mut cuts = vec![(lo, Place::Bound)];
		cuts.extend(inside.into_iter().map(|at| (at, Place::Found)));
		cuts.push((hi, Place::Bound));
		// At 10^6 floating point does not tell (x-10^6)^2+10^(−12) from a pole.
		cuts.retain(|(at, place)| {
			let whole = at.round();
			*place == Place::Bound
				|| (at - whole).abs() > 1e-9 * whole.abs()
				|| !self.no_zero_at(&terms, x, &commands::float(whole), s)
		});
		let mut signs = Vec::new();
		for (k, w) in cuts.windows(2).enumerate() {
			let ((l, left), (r, right)) = (w[0], w[1]);
			// (x+1)^(−3/2) is not real before −1: the engine says so.
			if l.is_finite() && r.is_finite() && [0.137, 0.381, 0.619].iter().all(|t| g(l + (r - l) * t).is_nan()) {
				return None;
			}
			// Beside a pole just inside a bound the function goes on past the bound.
			let room = |here: Place, there: Place| {
				let past = here == Place::Found && there == Place::Bound;
				(if past { hi - lo } else { r - l }).min(1.0) * 0.1
			};
			if k > 0 || !regular[0] {
				signs.extend(growth(&g, l, left, room(left, right), true));
			}
			if k + 2 < cuts.len() || !regular[1] {
				signs.extend(growth(&g, r, right, room(right, left), false));
			}
		}
		let first = *signs.first()?;
		Some(if signs.iter().any(|v| *v != first) {
			MathNode::Constant(Constant::Undef)
		} else {
			commands::float(if first == up { f64::INFINITY } else { f64::NEG_INFINITY })
		})
	}

	fn sampled(&self, n: &MathNode, x: &str, s: &DisplaySettings) -> Option<nspire_math::eval::CompiledFunction> {
		nspire_math::eval::compile(n, x, &self.env(), s.angle).ok()
	}

	/// Whether none of the terms is 0 at the bound of an integral, worked out exactly or with 80 digits.
	fn no_zero_at(&mut self, terms: &[MathNode], x: &str, bound: &MathNode, s: &DisplaySettings) -> bool {
		let mut exact = *s;
		if !contains_float(bound) {
			exact.calculation = CalculationMode::Exact;
		}
		!terms.is_empty()
			&& terms.iter().all(|z| {
				let there = substitute(z, x, bound);
				let known = evaluate(&there, &self.env(), &exact).ok().map(|v| v.to_node());
				let known = known.filter(|v| !contains_float(v) || contains_float(bound));
				if let Some(v) = known.and_then(|v| self.number(&v, &exact)) {
					return v != 0.0;
				}
				let Ok(code) = Translator::new(&exact).expr(&there) else {
					return false;
				};
				let code = format!("ts__(when(simplify({code})==0,0,abs(evalf({code},80))))");
				let back = Back {
					settings: &exact,
					flat_is_vector: false,
					keep_ln: false,
					keep_order: false,
				};
				let value = self.giac(&code, &exact).and_then(|tree| back.node(&tree));
				value.is_ok_and(|v| self.number(&v, &exact).is_some_and(|v| v > 1e-50))
			})
	}
}

/// Whether two places are the same but for the rounding.
fn same_place(a: f64, b: f64) -> bool {
	(a - b).abs() <= 1e-12 * a.abs().max(b.abs()) || (a - b).abs() <= 1e-30
}

/// Whether p is odd in an exponent p/q with an odd q above 1; `None` for other exponents.
fn odd_root(exponent: &MathNode) -> Option<bool> {
	let whole = |n: &MathNode| match n {
		MathNode::Number(_) => nspire_math::to_linear(n).parse::<u64>().ok(),
		_ => None,
	};
	match exponent {
		MathNode::Prefix { op: PrefixOp::Neg, arg } => odd_root(arg),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => {
			let lhs = match lhs.as_ref() {
				MathNode::Prefix { op: PrefixOp::Neg, arg } => arg,
				other => other,
			};
			let (mut p, mut q) = (whole(lhs)?, whole(rhs)?);
			while p % 2 == 0 && q % 2 == 0 && p > 0 {
				(p, q) = (p / 2, q / 2);
			}
			(q % 2 == 1 && q > 1 && p % q != 0).then_some(p % 2 == 1)
		}
		_ => None,
	}
}

/// `n` with iPart(u) as floor(u) for u≥0 and ceiling(u) below: the engine has no integral across the 0 of iPart.
fn with_floors(n: &MathNode) -> MathNode {
	let n = map_children(n, |c| Ok(with_floors(c))).unwrap_or_else(|_| n.clone());
	let MathNode::Call { name, args } = &n else { return n };
	let whole = |u: MathNode| {
		let up = MathNode::binary(BinaryOp::Ge, u.clone(), MathNode::int(0));
		let args = vec![
			up,
			MathNode::call("floor", vec![u.clone()]),
			MathNode::call("ceiling", vec![u]),
		];
		MathNode::call("when", args)
	};
	match (name.to_lowercase().as_str(), args.as_slice()) {
		("ipart", [u]) => whole(u.clone()),
		("intdiv", [a, b]) => whole(MathNode::binary(BinaryOp::Div, a.clone(), b.clone())),
		("remain", [a, b]) => {
			let times = whole(MathNode::binary(BinaryOp::Div, a.clone(), b.clone()));
			let taken = MathNode::binary(BinaryOp::Mul, b.clone(), times);
			MathNode::binary(BinaryOp::Sub, a.clone(), taken)
		}
		_ => n,
	}
}

fn steps(name: &str) -> bool {
	let name = name.to_lowercase();
	[
		"floor", "int", "ipart", "fpart", "ceiling", "round", "mod", "remain", "intdiv",
	]
	.contains(&name.as_str())
}

/// Whether a step function of `x` stands in `n`.
pub(super) fn steps_in(n: &MathNode, x: &str) -> bool {
	calculus::holds(
		n,
		&|c| matches!(c, MathNode::Call { name, .. } if steps(name) && free_names(c).contains(&name_key(x))),
	)
}

/// Whether `n` is a call that runs over the name `x`.
pub(super) fn over(n: &MathNode, x: &str) -> bool {
	matches!(n, MathNode::Call { args, .. } if args.len() >= 2
		&& matches!(&args[1], MathNode::Symbol(v) if name_key(v) == name_key(x)))
}

/// What can make `n` unbounded where it is zero: denominators, bases of powers, the arguments of logarithms.
pub(super) fn singular_terms(n: &MathNode, out: &mut Vec<MathNode>) {
	visit(n, &mut |c| match c {
		MathNode::Binary {
			op: BinaryOp::Div, rhs, ..
		} => factors(rhs, out),
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} if !matches!(rhs.as_ref(), MathNode::Number(_)) => out.push(lhs.as_ref().clone()),
		MathNode::Call { name, args } => {
			let of = |f: &str| MathNode::call(f, vec![args[0].clone()]);
			match (name.to_lowercase().as_str(), args.len()) {
				("tan" | "sec", 1) => out.push(of("cos")),
				("csc" | "cot", 1) => out.push(of("sin")),
				("ln" | "csch" | "coth", 1) | ("log", 1 | 2) => {
					out.push(args[0].clone());
				}
				("tanh\u{F005}", 1) => out.push(MathNode::binary(BinaryOp::Sub, MathNode::int(1), of("abs"))),
				_ => {}
			}
		}
		_ => {}
	});
}

/// A denominator and its factors: (x-2)^2 has no change of sign at 2, but x-2 has.
fn factors(n: &MathNode, out: &mut Vec<MathNode>) {
	out.push(n.clone());
	match n {
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => {
			factors(lhs, out);
			factors(rhs, out);
		}
		MathNode::Binary {
			op: BinaryOp::Pow, lhs, ..
		} => factors(lhs, out),
		_ => {}
	}
}

/// The zeros of `z` between two bounds, and the points where it comes nearest to zero.
fn near_zeros(z: &dyn Fn(f64) -> f64, lo: f64, hi: f64) -> Vec<f64> {
	let at = |k: usize| {
		let t = k as f64 / GRID as f64;
		match (lo.is_finite(), hi.is_finite()) {
			(true, true) => lo + (hi - lo) * t,
			(true, false) => lo + t / (1.0 - t),
			(false, true) => hi - (1.0 - t) / t,
			(false, false) => (2.0 * t - 1.0) / (t * (1.0 - t)),
		}
	};
	// The bounds too: 1/(x-0.0001) has its pole before the first point after 0.
	let points: Vec<(f64, f64)> = (0..=GRID)
		.map(at)
		.filter(|x| x.is_finite())
		.map(|x| (x, z(x)))
		.collect();
	let lowest = |mut l: f64, mut r: f64| {
		for _ in 0..200 {
			let third = (r - l) / 3.0;
			if z(l + third).abs() < z(r - third).abs() {
				r -= third;
			} else {
				l += third;
			}
		}
		f64::midpoint(l, r)
	};
	let mut found = Vec::new();
	for w in points.windows(2) {
		let [(a, za), (b, zb)] = [w[0], w[1]];
		if za * zb < 0.0 {
			// Where the sign of one side ends. Between the two the sine of a place beside π is rounded to 0.
			let end = |mut from: f64, mut to: f64, sign: f64| {
				for _ in 0..200 {
					let c = f64::midpoint(from, to);
					if c == from || c == to {
						break;
					}
					if z(c) * sign > 0.0 {
						from = c;
					} else {
						to = c;
					}
				}
				to
			};
			found.push(f64::midpoint(end(a, b, za), end(b, a, zb)));
		}
	}
	for w in points.windows(3) {
		let [(a, za), (m, zm), (b, zb)] = [w[0], w[1], w[2]];
		if zm == 0.0 {
			found.push(m);
		} else if zm.abs() < za.abs() && zm.abs() <= zb.abs() && za * zb > 0.0 {
			found.push(lowest(a, b));
		}
	}
	// A double zero close to a bound.
	for w in [points.first_chunk::<2>(), points.last_chunk::<2>()]
		.into_iter()
		.flatten()
	{
		let ((a, za), (b, zb)) = (w[0], w[1]);
		let at = lowest(a, b);
		if za * zb > 0.0 && z(at).abs() < za.abs().min(zb.abs()) {
			found.push(at);
		}
	}
	found
}

/// A bound of an integral, or a place inside it that the search for poles found.
#[derive(Clone, Copy, PartialEq)]
enum Place {
	Bound,
	Found,
}

/// From one distance to the next: half a decade.
const STEP: f64 = 3.162_277_660_168_38;

/// The sign of `g` where its integral up to `at` grows without bound: as 1/|x−at| or faster, or as 1/x or slower at ∞.
/// It looks closer and closer: 1/r^2 has a value at the bound 10^(−6), although it grows like a pole up to there.
fn growth(g: &dyn Fn(f64) -> f64, at: f64, place: Place, scale: f64, right: bool) -> Option<bool> {
	let side = if right { 1.0 } else { -1.0 };
	let finite = at.is_finite();
	// Closer than this the place itself is not exact.
	let closest = match place {
		Place::Bound if at == 0.0 => 1e-90,
		Place::Bound => (1e-11 * at.abs()).min(1e-4 * scale),
		Place::Found => (1e-11 * at.abs()).max(1e-30 * scale).min(1e-4 * scale),
	};
	let steps: Vec<f64> = if finite {
		std::iter::successors(Some(0.1 * scale), |d| Some(d / STEP))
			.take_while(|d| *d >= 0.999 * closest)
			.collect()
	} else {
		(3..80).map(|j| 10_f64.powi(j)).collect()
	};
	let value = |d: f64| if finite { g(at + side * d) } else { g(-side * d) };
	// x^(−0.99) has an integral from 0 on: the power itself shows.
	let least = match (finite, at == 0.0) {
		(true, true) => 1.0 - 1e-7,
		(true, false) => 0.9999,
		(false, _) => -1.0001,
	};
	let (enough, unit) = if finite { (4, STEP.log10()) } else { (3, 1.0) };
	let (mut last, mut run, mut pole) = (value(steps[0]), 0, false);
	if !last.is_finite() || last == 0.0 {
		return None;
	}
	let mut sign = last > 0.0;
	// The least |v|*d of a pole so far; 0 once the function has left it.
	let mut held = 0.0;
	for (k, d) in steps.iter().enumerate().skip(1) {
		let v = value(*d);
		// 1/x-1000 changes its sign on the way to the pole.
		if v.is_finite() && v != 0.0 && (v > 0.0) != sign {
			(last, run, pole, sign, held) = (v, 0, false, v > 0.0, 0.0);
			continue;
		}
		if v != 0.0 && v.abs() * d < held {
			held = 0.0;
		}
		if v.is_finite() && v.abs() < 1e250 && v != 0.0 {
			let power = (v / last).abs().log10() / unit;
			// 1/(ℯ^(x)-1) loses its digits close to 0, but keeps on growing until the denominator is 0.
			pole = power > 0.8 && (pole || run >= enough);
			// Farther out the rest of the function shows too: 1/(x*(x+1)).
			let least = if finite { least - 3.0 * d / scale } else { least };
			if power > least {
				run += 1;
				last = v;
				if finite && run >= enough {
					held = 0.2 * v.abs() * d;
				}
				continue;
			}
			// Beside a double zero as in 1/(x^2-2*x+1) the rounded denominator is 0 here and there.
			let beside = |j: i32| value(d * f64::from(j) / 4.0);
			let noise = finite && at != 0.0 && *d < 1e-6 * at.abs() && (1..=160).any(|j| !beside(j).is_finite());
			if noise && run >= enough {
				return Some(sign);
			}
			(last, run) = (v, 0);
			continue;
		}
		let noise = finite && steps[k..].iter().any(|d| !value(*d).is_finite());
		let grows = run >= enough && (v.abs() >= 1e250 || v.is_nan() || noise);
		// (ℯ^x-1)/x^2 is 0 where ℯ^x rounds to 1.
		let rounded = held > 0.0 && steps[k..].iter().all(|d| value(*d) == 0.0);
		return (grows || rounded || pole && v.is_infinite()).then_some(sign);
	}
	(run >= enough).then_some(sign)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn growth_tells_poles_from_corners() {
		let at = |g: &dyn Fn(f64) -> f64, at, right| growth(g, at, Place::Bound, 0.1, right);
		assert_eq!(at(&|x| 1.0 / x, 0.0, true), Some(true));
		assert_eq!(at(&|x| 1.0 / x, 0.0, false), Some(false));
		assert_eq!(at(&|x| 1.0 / x.abs().sqrt(), 0.0, true), None);
		assert_eq!(at(&|x| x.powf(-0.99), 0.0, true), None);
		assert_eq!(at(&|x| x.powf(-0.99999), 0.0, true), None);
		assert_eq!(at(&|x| x.powf(-1.001), f64::INFINITY, false), None);
		assert_eq!(at(&|x| 1.0 / x.sin(), 0.0, true), Some(true));
		assert_eq!(at(&|x| x.sin() / x, 0.0, true), None);
		assert_eq!(at(&|x| x / (x.exp() - 1.0), 0.0, true), None);
		assert_eq!(at(&|x| 1.0 / (x.exp() - 1.0), 0.0, true), Some(true));
		assert_eq!(at(&|x| 1.0 / (x * x - 2.0), 2f64.sqrt(), true), Some(true));
		assert_eq!(at(&|x| 1.0 / (x * x - 2.0 * x + 1.0), 1.0, true), Some(true));
		assert_eq!(at(&|x| 1.0 / x.sin(), std::f64::consts::PI, false), Some(true));
		assert_eq!(at(&|x| x / (x * x + 1.0), f64::INFINITY, false), Some(true));
		assert_eq!(at(&|x| 1.0 / (x * x), f64::INFINITY, false), None);
		assert_eq!(at(&|x: f64| (-x).exp(), f64::INFINITY, false), None);
	}

	#[test]
	fn a_place_beside_a_pole_is_not_one() {
		let at = |g: &dyn Fn(f64) -> f64, at, right| growth(g, at, Place::Bound, 0.1, right);
		for near in [1e-3, 1e-6, 1e-11, 5.3e-11, 1e-35] {
			assert_eq!(at(&|x| 1.0 / (x * x), near, true), None, "{near}");
			assert_eq!(at(&|x| 1.0 / (x + near), 0.0, true), None, "{near}");
			assert_eq!(at(&|x| (1.0 + x * near).powi(-2), f64::INFINITY, false), None, "{near}");
		}
		assert_eq!(at(&|x| (x - 1.0).powi(-2), 1.000_001, true), None);
		let found = |g: &dyn Fn(f64) -> f64, at| growth(g, at, Place::Found, 0.1, true);
		assert_eq!(found(&|x| 1.0 / x, 1e-62), Some(true));
		assert_eq!(found(&|x| 1.0 / (x * x - 2.0 * x + 1.0), 1.0 + 7e-9), Some(true));
		assert_eq!(found(&|x| 1.0 / ((x - 1.0).powi(2) + 1e-18), 1.0), None);
	}
}
