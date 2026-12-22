//! Definite integrals with numbers as bounds. The engine takes F(b)−F(a), also across a pole (∫(1/x,x,−1,1) as 0),
//! so the integrand decides whether there is a value.

use super::calculus::{holds, is_integral};
use super::*;

/// Points of the search for poles.
const GRID: usize = 720;

impl GiacCas {
	/// `n` with ∞, −∞ or undef for each definite integral that has no value.
	pub(super) fn checked_integrals(&self, n: &MathNode, s: &DisplaySettings) -> MathNode {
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
			let checked = self.checked_integrals(&given, s);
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
		map_children(n, |c| Ok(self.checked_integrals(c, s))).unwrap_or_else(|_| n.clone())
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
	fn divergence_for_all(
		&self,
		f: &MathNode,
		x: &str,
		a: &MathNode,
		b: &MathNode,
		s: &DisplaySettings,
	) -> Option<MathNode> {
		const NUMBERS: [f64; 5] = [0.73, -1.31, 2.17, -0.58, 1.94];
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
	fn divergence(&self, f: &MathNode, x: &str, a: &MathNode, b: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let env = self.env();
		let compiled = |n: &MathNode| nspire_math::eval::compile(n, x, &env, s.angle).ok();
		let mut zeros = Vec::new();
		singular_terms(f, &mut zeros);
		// 1/(x-1)^2 has a value at 1+10^(−12), which is 1 in floating point as far as a pole goes.
		let regular = |bound: &MathNode| {
			let mut s = *s;
			if !contains_float(bound) {
				s.calculation = CalculationMode::Exact;
			}
			let value = |z| evaluate(&substitute(z, x, bound), &env, &s).ok().map(|v| v.to_node());
			let not_zero = |v: MathNode| !contains_float(&v) || contains_float(bound);
			!zeros.is_empty()
				&& zeros
					.iter()
					.all(|z| value(z).is_some_and(|v| self.number(&v, &s).is_some_and(|at| at != 0.0) && not_zero(v)))
		};
		let (from, to) = (regular(a), regular(b));
		let (a, b, g) = (self.number(a, s)?, self.number(b, s)?, compiled(f)?);
		if a == b {
			return None;
		}
		let (lo, hi, up) = if a < b { (a, b, true) } else { (b, a, false) };
		let (from, to) = if up { (from, to) } else { (to, from) };
		let mut cuts = Vec::new();
		for z in zeros.iter().filter_map(compiled) {
			cuts.extend(
				near_zeros(&|x| z.eval(x), lo, hi)
					.into_iter()
					.map(|at| (at, Place::Found)),
			);
		}
		// A place that is a bound but for the rounding.
		let same = |a: f64, b: f64| (a - b).abs() <= 1e-12 * a.abs().max(b.abs()) || (a - b).abs() <= 1e-30;
		cuts.retain(|(at, _)| !same(*at, lo) && !same(*at, hi));
		cuts.extend([(lo, Place::Bound), (hi, Place::Bound)]);
		cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
		cuts.dedup_by(|b, a| a.0.is_finite() && same(a.0, b.0));
		let g = |x: f64| g.eval(x);
		let mut signs = Vec::new();
		for (k, w) in cuts.windows(2).enumerate() {
			let (l, r) = (w[0].0, w[1].0);
			// (x+1)^(−3/2) is not real before −1: the engine says so.
			if l.is_finite() && r.is_finite() && [0.137, 0.381, 0.619].iter().all(|t| g(l + (r - l) * t).is_nan()) {
				return None;
			}
			let scale = (r - l).min(1.0) * 0.1;
			if k > 0 || !from {
				signs.extend(growth(&g, l, w[0].1, scale, true));
			}
			if k + 2 < cuts.len() || !to {
				signs.extend(growth(&g, r, w[1].1, scale, false));
			}
		}
		let first = *signs.first()?;
		Some(if signs.iter().any(|v| *v != first) {
			MathNode::Constant(Constant::Undef)
		} else {
			commands::float(if first == up { f64::INFINITY } else { f64::NEG_INFINITY })
		})
	}
}

fn steps(name: &str) -> bool {
	let name = name.to_lowercase();
	[
		"floor", "int", "ipart", "fpart", "ceiling", "round", "mod", "remain", "intdiv",
	]
	.contains(&name.as_str())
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
		} => out.push(rhs.as_ref().clone()),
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
	let mut found = Vec::new();
	for w in points.windows(3) {
		let [(a, za), (m, zm), (b, zb)] = [w[0], w[1], w[2]];
		if zm == 0.0 {
			found.push(m);
		} else if za * zm < 0.0 {
			let (mut l, mut r) = (a, m);
			for _ in 0..200 {
				let c = f64::midpoint(l, r);
				if c <= l || c >= r {
					break;
				}
				if z(c) * za > 0.0 {
					l = c;
				} else {
					r = c;
				}
			}
			found.push(if z(l).abs() < z(r).abs() { l } else { r });
		} else if zm.abs() < za.abs() && zm.abs() <= zb.abs() && za * zb > 0.0 {
			let (mut l, mut r) = (a, b);
			for _ in 0..200 {
				let third = (r - l) / 3.0;
				if z(l + third).abs() < z(r - third).abs() {
					r -= third;
				} else {
					l += third;
				}
			}
			found.push(f64::midpoint(l, r));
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

/// The sign of `g` where its integral up to `at` grows without bound: as 1/|x−at| or faster, or as 1/x or slower at ∞.
/// It looks closer and closer: 1/r^2 has a value at the bound 10^(−6), although it grows like a pole up to there.
fn growth(g: &dyn Fn(f64) -> f64, at: f64, place: Place, scale: f64, right: bool) -> Option<bool> {
	let side = if right { 1.0 } else { -1.0 };
	let finite = at.is_finite();
	// Closer than this the place itself is not exact.
	let closest = match place {
		Place::Bound if at == 0.0 => 1e-90,
		Place::Bound => (1e-11 * at.abs()).min(1e-5 * scale),
		Place::Found => (1e-11 * at.abs()).max(1e-30 * scale).min(1e-5 * scale),
	};
	let steps: Vec<f64> = if finite {
		std::iter::successors(Some(0.01 * scale), |d| Some(d / 10.0))
			.take_while(|d| *d >= closest)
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
	let (mut last, mut run, mut pole) = (value(steps[0]), 0, false);
	if !last.is_finite() || last == 0.0 {
		return None;
	}
	let sign = last > 0.0;
	for (k, d) in steps.iter().enumerate().skip(1) {
		let v = value(*d);
		if v.is_finite() && v.abs() < 1e250 && v != 0.0 && (v > 0.0) == sign {
			let power = (v / last).abs().log10();
			// 1/(ℯ^(x)-1) loses its digits close to 0, but keeps on growing until the denominator is 0.
			pole = power > 0.9 && (pole || run >= 3);
			if power > least {
				run += 1;
				last = v;
				continue;
			}
			// Beside a double zero as in 1/(x^2-2*x+1) the rounded denominator is 0 here and there.
			let beside = |j: i32| value(d * f64::from(j) / 4.0);
			let noise = finite && at != 0.0 && *d < 1e-6 * at.abs() && (1..=160).any(|j| !beside(j).is_finite());
			if noise && run >= 3 {
				return Some(sign);
			}
			(last, run) = (v, 0);
			continue;
		}
		let noise = finite && steps[k..].iter().any(|d| !value(*d).is_finite());
		let grows = run >= 3 && (v.abs() >= 1e250 || v.is_nan() || noise);
		return (grows || pole && v.is_infinite()).then_some(sign);
	}
	(run >= 3).then_some(sign)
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
