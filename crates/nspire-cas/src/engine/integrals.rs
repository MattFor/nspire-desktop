//! Definite integrals with numbers as bounds. The engine takes F(b)−F(a), also across a pole (∫(1/x,x,−1,1) as 0),
//! so the integrand decides whether there is a value.

use super::calculus::is_integral;
use super::*;

/// Points of the search for poles.
const GRID: usize = 720;

impl GiacCas {
	/// `n` with ∞, −∞ or undef for each definite integral that has no value.
	pub(super) fn checked_integrals(&self, n: &MathNode, s: &DisplaySettings) -> MathNode {
		if let MathNode::Call { name, args } = n
			&& is_integral(name)
			&& let [f, MathNode::Symbol(x), a, b] = args.as_slice()
			&& let Some(value) = self.divergence(f, x, a, b, s)
		{
			return value;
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

	/// ∞, −∞ or undef where the integral of `f` grows without bound; `None` where it does not, or where names in it
	/// leave that open.
	fn divergence(&self, f: &MathNode, x: &str, a: &MathNode, b: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let env = self.env();
		let compiled = |n: &MathNode| nspire_math::eval::compile(n, x, &env, s.angle).ok();
		let (a, b, g) = (self.number(a, s)?, self.number(b, s)?, compiled(f)?);
		if a == b {
			return None;
		}
		let (lo, hi, up) = if a < b { (a, b, true) } else { (b, a, false) };
		let mut zeros = Vec::new();
		singular_terms(f, &mut zeros);
		let mut cuts = vec![lo];
		for z in zeros.iter().filter_map(compiled) {
			cuts.extend(near_zeros(&|x| z.eval(x), lo, hi));
		}
		cuts.push(hi);
		cuts.sort_by(f64::total_cmp);
		cuts.dedup_by(|b, a| a.is_finite() && b.is_finite() && *b - *a <= 1e-9 * (1e-3 + a.abs()));
		let g = |x: f64| g.eval(x);
		let mut signs = Vec::new();
		for w in cuts.windows(2) {
			let scale = (w[1] - w[0]).min(1.0) * 0.1;
			signs.extend(growth(&g, w[0], scale, true));
			signs.extend(growth(&g, w[1], scale, false));
		}
		let first = *signs.first()?;
		Some(if signs.iter().any(|v| *v != first) {
			MathNode::Constant(Constant::Undef)
		} else {
			commands::float(if first == up { f64::INFINITY } else { f64::NEG_INFINITY })
		})
	}
}

/// What can make `n` unbounded where it is zero: denominators, bases of powers, the arguments of logarithms.
fn singular_terms(n: &MathNode, out: &mut Vec<MathNode>) {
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
	let points: Vec<(f64, f64)> = (1..GRID).map(|k| (at(k), z(at(k)))).collect();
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

/// The sign of `g` where its integral up to `at` grows without bound: as 1/|x−at| or faster, or as 1/x or slower at ∞.
fn growth(g: &dyn Fn(f64) -> f64, at: f64, scale: f64, right: bool) -> Option<bool> {
	let side = if right { 1.0 } else { -1.0 };
	let values: Vec<f64> = (3..7)
		.map(|j| {
			if at.is_finite() {
				g(at + side * scale * 10f64.powi(1 - j))
			} else {
				g(-side * 10f64.powi(j))
			}
		})
		.collect();
	let first = *values.first()?;
	if values.iter().any(|v| !v.is_finite() || *v == 0.0 || v * first < 0.0) {
		return None;
	}
	let grows = values.windows(2).all(|w| {
		let power = (w[1] / w[0]).log10();
		if at.is_finite() { power > 0.98 } else { power > -1.003 }
	});
	grows.then_some(first > 0.0)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn growth_tells_poles_from_corners() {
		let at = |g: &dyn Fn(f64) -> f64, at, right| growth(g, at, 0.1, right);
		assert_eq!(at(&|x| 1.0 / x, 0.0, true), Some(true));
		assert_eq!(at(&|x| 1.0 / x, 0.0, false), Some(false));
		assert_eq!(at(&|x| 1.0 / x.abs().sqrt(), 0.0, true), None);
		assert_eq!(at(&|x| x.sin() / x, 0.0, true), None);
		assert_eq!(at(&|x| x / (x * x + 1.0), f64::INFINITY, false), Some(true));
		assert_eq!(at(&|x| 1.0 / (x * x), f64::INFINITY, false), None);
		assert_eq!(at(&|x: f64| (-x).exp(), f64::INFINITY, false), None);
	}
}
