//! `nSolve`: the real root nearest to a guess, searched on our own compiled function.

use super::{Host, arity, float, num_arg};
use crate::error::CasError;
use nspire_math::eval::Value;
use nspire_math::{BinaryOp, MathNode};

/// `nSolve(equation, x[=guess][, low[, high]])`. `None` when the equation does not compile: the engine searches then.
pub(super) fn nsolve(host: &mut dyn Host, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let ([eq, var] | [eq, var, _] | [eq, var, _, _]) = args else {
		return Err(arity(args, 2));
	};
	let (name, guess) = match var {
		MathNode::Symbol(x) => (x, None),
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => match lhs.as_ref() {
			MathNode::Symbol(x) => (x, Some(num_arg(host, rhs)?)),
			_ => return Err(CasError::ti(140)),
		},
		_ => return Err(CasError::ti(140)),
	};
	let eq = match eq {
		MathNode::Symbol(n) => host.recall(n).unwrap_or_else(|| eq.clone()),
		_ => eq.clone(),
	};
	let f = match eq {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => MathNode::binary(BinaryOp::Sub, *lhs, *rhs),
		// A function of the document can hold the equation.
		MathNode::Call { .. } => return Ok(None),
		_ => return Err(CasError::ti(310)),
	};
	// A factorial has values at whole numbers.
	if crate::engine::holds_factorial(&f, name) {
		let bound = |host: &mut dyn Host, i: usize, all: f64| args.get(i).map_or(Ok(all), |a| num_arg(host, a));
		let (low, high) = (bound(host, 2, -60.0)?, bound(host, 3, 170.0)?);
		for k in (0i64..=170)
			.chain((1..=60).map(|k| -k))
			.filter(|k| (low..=high).contains(&(*k as f64)))
		{
			let at = crate::engine::substitute(&f, name, &super::integer(k));
			if matches!(host.concrete(&at), Ok(Value::Number(v)) if v.to_f64() == 0.0) {
				return Ok(Some(float(k as f64)));
			}
		}
		return Ok(Some(MathNode::Str("No solution found".into())));
	}
	let Some(compiled) = host.compiled(&f, name) else {
		let unknown =
			|n: &String| !nspire_math::same_name(n, name) && host.recall(n).is_none() && host.type_of(n) == "NONE";
		return match crate::engine::open_names(&f).iter().any(unknown) {
			true => Err(CasError::ti(310)),
			false => Ok(None),
		};
	};
	let mut bound = |i: usize, all: f64| args.get(i).map_or(Ok(all), |a| num_arg(host, a));
	let (low, high) = (bound(2, -1e15)?.max(-1e15), bound(3, 1e15)?.min(1e15));
	// The equation of a large function takes long: Break leaves it without a value.
	let f = |x| {
		if host.go_on().is_ok() {
			compiled.eval(x)
		} else {
			f64::NAN
		}
	};
	let root = nearest_root(&f, guess, low, high);
	host.go_on()?;
	Ok(Some(
		root.map_or_else(|| MathNode::Str("No solution found".into()), float),
	))
}

/// The root of `f` between `low` and `high` nearest to `guess` (0); of two as near, the larger one.
fn nearest_root(f: &dyn Fn(f64) -> f64, guess: Option<f64>, low: f64, high: f64) -> Option<f64> {
	let start = guess.unwrap_or(0.0).max(low).min(high);
	if !start.is_finite() || low > high {
		return None;
	}
	if f(start) == 0.0 {
		return Some(start);
	}
	// shortcut: steps of 0.1 that grow with the distance; two roots closer than a step far from the guess are missed.
	let mut offsets = Vec::new();
	let mut d: f64 = 0.0;
	while start + d < high || start - d > low {
		d += (d * 0.05).max(0.1);
		offsets.push(d);
	}
	let mut xs: Vec<f64> = offsets.iter().rev().map(|d| (start - d).max(low)).collect();
	xs.push(start);
	xs.extend(offsets.iter().map(|d| (start + d).min(high)));
	xs.dedup();
	let distance = |x: f64| (x - start).abs();
	let mut best: Option<f64> = None;
	roots_among(f, &xs, &mut |x| {
		let nearer = best.is_none_or(|b| {
			let tie = (distance(x) - distance(b)).abs() <= 1e-9 * distance(b).max(1e-3);
			if tie { x > b } else { distance(x) < distance(b) }
		});
		if (low..=high).contains(&x) && nearer {
			best = Some(x);
		}
	});
	best
}

/// How the waves of a function turn: one radian of angle is `turn`, the fastest wave turns about once in it.
#[derive(Clone, Copy)]
pub(crate) struct Waves {
	pub turn: f64,
	/// The steps for waves that are all slow, and how far the slowest one reaches, against `turn`.
	pub step: f64,
	pub long: f64,
}

/// All roots of `f` between the bounds in ascending order, and whether there can be more: a function that turns round
/// and round can have them without end, then those near 0, or near the bound next to it. `None` where it is 0 in whole
/// ranges.
pub(crate) fn all_roots(
	f: &dyn Fn(f64) -> f64,
	waves: Option<Waves>,
	(low, high): (f64, f64),
) -> Option<(Vec<f64>, bool)> {
	// Beyond NEAR a wave has shown whether its roots end; TI lists about the same ones of an endless row.
	const FAR: f64 = 200.0;
	const NEAR: f64 = 22.0;
	const STEP: f64 = 0.025;
	const STEPS: f64 = 400_000.0;
	const MOST: usize = 1000;
	if low > high {
		return Some((Vec::new(), false));
	}
	let start = 0f64.max(low).min(high);
	// Two roots can lie side by side near 0: √(x)=10*sin(x).
	let mut offsets: Vec<f64> = (0..18).map(|k| 1e-6 * 2f64.powi(k)).collect();
	let mut far = f64::INFINITY;
	match waves {
		Some(w) => {
			offsets.extend((1..=8000).map(|k| f64::from(k) * STEP * w.turn));
			let width = (high - start).max(start - low);
			let step = STEP * w.step * w.turn;
			let whole = if width.is_finite() {
				width
			} else {
				FAR * w.long * w.turn
			};
			far = whole.min(FAR * w.turn + STEPS * step).max(FAR * w.turn);
			let more = ((far - FAR * w.turn) / step).ceil() as u32;
			offsets.extend((1..=more).map(|k| (FAR * w.turn + f64::from(k) * step).min(far)));
			far = if far < width { far } else { f64::INFINITY };
		}
		// shortcut: steps that grow with the distance; two roots closer than a step far from 0 are missed.
		None => {
			let mut d: f64 = 0.0;
			while d < 1e15 {
				d += (d * 0.05).max(0.05);
				offsets.push(d);
			}
		}
	}
	offsets.sort_by(f64::total_cmp);
	let mut xs: Vec<f64> = offsets.iter().rev().map(|d| (start - d).max(low)).collect();
	xs.push(start);
	xs.extend(offsets.iter().map(|d| (start + d).min(high)));
	xs.dedup();
	let flat = |w: &[f64]| w.iter().all(|x| f(*x) == 0.0);
	if xs.windows(3).any(|w| flat(w) && (w[2] - w[0]) > 0.01) {
		return None;
	}
	let mut out = Vec::new();
	roots_among(f, &xs, &mut |x| out.push(x + 0.0));
	let nothing = out.is_empty();
	if nothing && far < f64::INFINITY {
		// sin(x)=x^2-10^6 has its roots at 1000.
		let beyond: Vec<f64> = (0..600).map(|k| far * 1.05f64.powi(k)).collect();
		let below: Vec<f64> = beyond.iter().rev().map(|d| (start - d).max(low)).collect();
		let above: Vec<f64> = beyond.iter().map(|d| (start + d).min(high)).collect();
		for xs in [below, above] {
			roots_among(f, &xs, &mut |x| out.push(x + 0.0));
		}
	}
	out.sort_by(f64::total_cmp);
	out.dedup_by(|b, a| (*b - *a).abs() <= 1e-9 * a.abs().max(1e-3));
	let distance = |x: &f64| (x - start).abs();
	let more = out.iter().any(|x| distance(x) > 0.95 * far) || waves.is_some() && out.len() > MOST;
	if let Some(w) = waves
		&& more
		&& !nothing
	{
		let near = NEAR * w.long.min(far / (FAR * w.turn)).max(1.0) * w.turn;
		out.retain(|x| distance(x) <= near);
		out.truncate(MOST);
	}
	Some((out, more))
}

/// The roots of `f` at and between the places `xs`.
fn roots_among(f: &dyn Fn(f64) -> f64, xs: &[f64], offer: &mut dyn FnMut(f64)) {
	let ys: Vec<f64> = xs.iter().map(|x| f(*x)).collect();
	// ℯ^x is 0 far down: a 0 beside the smallest numbers there are is no root.
	let tiny = |y: Option<&f64>| y.is_some_and(|y| *y != 0.0 && y.abs() < 1e-250);
	let mut k = 0;
	for run in ys.chunk_by(|a, b| (*a == 0.0) == (*b == 0.0)) {
		let end = k + run.len();
		if run[0] == 0.0 && !tiny(ys[..k].last()) && !tiny(ys.get(end)) {
			xs[k..end].iter().for_each(|x| offer(*x));
		}
		k = end;
	}
	for k in 1..xs.len() {
		if let Some(x) = crossing(f, xs[k - 1], xs[k]) {
			offer(x);
		}
		// Two roots or one double root between three points.
		if let (Some(y), Some(x)) = (ys.get(k + 1), xs.get(k + 1))
			&& ys[k].is_finite()
			&& ys[k] != 0.0
			&& ys[k - 1].signum() == ys[k].signum()
			&& ys[k].signum() == y.signum()
			&& ys[k].abs() <= ys[k - 1].abs()
			&& ys[k].abs() <= y.abs()
		{
			for r in touching(f, xs[k - 1], *x) {
				offer(r);
			}
		}
	}
}

/// The root between `a` and `b` where `f` changes its sign, or at the edge of the part where `f` has a value.
fn crossing(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> Option<f64> {
	let halve = |mut a: f64, mut b: f64, same: &dyn Fn(f64) -> bool| {
		// `same` holds at a and not at b.
		loop {
			let m = a + (b - a) / 2.0;
			if m == a || m == b {
				return (a, b);
			}
			if same(m) { a = m } else { b = m }
		}
	};
	if f(a).is_nan() != f(b).is_nan() {
		let none = f(a).is_nan();
		let (p, q) = halve(a, b, &|x| f(x).is_nan() == none);
		(a, b) = if none { (q, b) } else { (a, p) };
		let (edge, other) = if none { (a, b) } else { (b, a) };
		if f(other).is_finite() && f(edge).abs() <= 1e-6 * f(other).abs() {
			return Some(edge);
		}
	}
	let (fa, fb) = (f(a), f(b));
	if fa.is_nan() || fb.is_nan() || fa == 0.0 || fb == 0.0 || (fa < 0.0) == (fb < 0.0) {
		return None;
	}
	// (1−(1+r)^−12)/r has no value at 0, only beside it.
	let beside = |x: f64| if f(x).is_nan() { f(x + 1e-6 * (b - a)) } else { f(x) };
	let (p, q) = halve(a, b, &|x| (beside(x) < 0.0) == (fa < 0.0));
	let (u, v) = halve(a, b, &|x| (beside(x) > 0.0) == (fa > 0.0));
	// With 14 digits sin(x) is 0 all around π: the middle of that.
	let (left, right) = if fa < 0.0 { (q, u) } else { (v, p) };
	let r = if f(left) == 0.0 && f(right) == 0.0 {
		left + (right - left) / 2.0
	} else if f(p).abs() < f(q).abs() {
		p
	} else {
		q
	};
	// A pole or a jump changes the sign too.
	let size = [fa, fb]
		.map(f64::abs)
		.into_iter()
		.filter(|y| y.is_finite())
		.fold(0.0, f64::max);
	(f(r).abs() <= 1e-9 * size).then(|| neat(f, r))
}

/// The roots near the least `|f|` between `a` and `b`, where the ends have the same sign.
fn touching(f: &dyn Fn(f64) -> f64, a: f64, b: f64) -> Vec<f64> {
	let size = [a, a + (b - a) / 2.0, b]
		.map(|x| f(x).abs())
		.into_iter()
		.filter(|y| y.is_finite())
		.fold(0.0, f64::max);
	let g = (5f64.sqrt() - 1.0) / 2.0;
	let (mut p, mut q) = (a, b);
	for _ in 0..80 {
		let (u, v) = (q - g * (q - p), p + g * (q - p));
		for m in [u, v] {
			// A value of exactly 0 can be the rounded top of sin(x)−1.
			if f(m) != 0.0 && (f(m) < 0.0) != (f(a) < 0.0) {
				return crossing(f, a, m).into_iter().chain(crossing(f, m, b)).collect();
			}
		}
		if f(u).abs() <= f(v).abs() { q = v } else { p = u }
	}
	let m = p + (q - p) / 2.0;
	// Near the top of sin(x)−1 the rounding is large beside the values between a and b.
	let around = f(m - 1.0).abs().min(f(m + 1.0).abs());
	let least = (1e-13 * size).max(1e-14 * if around.is_finite() { around } else { 0.0 });
	if f(m).abs() > least {
		return Vec::new();
	}
	// The least value is flat to 8 digits only; its slope is 0 to more.
	let h = 1e-4 * m.abs().max(1.0);
	// The wider pair takes the bend of the curve out.
	let slope = |x: f64| 8.0 * (f(x + h) - f(x - h)) - (f(x + 2.0 * h) - f(x - 2.0 * h));
	let (mut p, mut q) = (m - h / 10.0, m + h / 10.0);
	if (slope(p) < 0.0) != (slope(q) < 0.0) {
		let falls = slope(p) < 0.0;
		for _ in 0..60 {
			let m = p + (q - p) / 2.0;
			if (slope(m) < 0.0) == falls { p = m } else { q = m }
		}
		if f(p).abs() <= least {
			// 4*π is known to more digits than the 11 of the short number, which is as good a root.
			let short = neat(f, p);
			let same = (short - p).abs() <= 1e-11 * p.abs().max(1.0);
			return vec![if same { short } else { p }];
		}
	}
	vec![neat(f, m)]
}

/// `x`, or its nearest number of 11 digits when that is as good a root.
fn neat(f: &dyn Fn(f64) -> f64, x: f64) -> f64 {
	let short = format!("{x:.10e}").parse().unwrap_or(x);
	if f(short).abs() <= f(x).abs() { short } else { x }
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_root_nearest_to_the_guess() {
		let near = |f: &dyn Fn(f64) -> f64, guess: f64| nearest_root(f, Some(guess), -1e15, 1e15);
		let square = |x: f64| x * x - 9.0;
		assert_eq!(near(&square, 0.0), Some(3.0));
		assert_eq!(near(&square, -0.1), Some(-3.0));
		assert_eq!(near(&square, 100.0), Some(3.0));
		assert_eq!(nearest_root(&square, None, -5.0, 1.0), Some(-3.0));
		assert_eq!(nearest_root(&square, None, 5.0, 10.0), None);
		// Double roots, two in one step, poles, jumps and the edge of a square root.
		assert_eq!(near(&|x| (x + 2.0) * (x + 2.0), 0.0), Some(-2.0));
		assert_eq!(near(&|x| (x - 0.01) * (x - 0.02), 0.0), Some(0.01));
		assert_eq!(near(&|x| 1.0 / x, 0.0), None);
		assert_eq!(near(&|x: f64| x.signum() - 0.5, 1.0), None);
		assert_eq!(near(&|x| (x - 3.05).sqrt(), 0.0), Some(3.05));
		assert_eq!(near(&|x| x * x + 1e-9, 0.0), None);
		let top = near(&|x: f64| x.sin() - 1.0, 0.0).expect("a root");
		assert!((top - std::f64::consts::FRAC_PI_2).abs() < 1e-11, "{top}");
		assert_eq!(near(&|x: f64| x.ln() - 1e2f64.ln(), 0.0), Some(100.0));
		for sign in [1.0, -1.0] {
			let flat = |x: f64| {
				if (x - 3.05).abs() < 1e-3 {
					0.0
				} else {
					sign * (x - 3.05)
				}
			};
			let middle = near(&flat, 0.0).expect("a root");
			assert!((middle - 3.05).abs() < 1e-12, "{middle}");
		}
		assert_eq!(near(&|x| 2.0 - x * 1e-12, 0.0), Some(2e12));
		// The bounds themselves count.
		assert_eq!(nearest_root(&square, None, -3.0, 1.0), Some(-3.0));
		assert_eq!(nearest_root(&square, Some(4.0), 3.0, 4.0), Some(3.0));
		// Past the range of a double, and below it.
		assert_eq!(near(&|x: f64| x.exp() + 1.0, 0.0), None);
		assert_eq!(near(&|x: f64| x.cosh() - 0.5, 0.0), None);
		assert_eq!(near(&|x: f64| x.powi(100) + 1.0, 0.0), None);
		assert_eq!(near(&|x: f64| x.exp(), 0.0), None);
		assert_eq!(near(&|x: f64| (-x * x).exp(), 0.0), None);
		// 0/0 in the middle of a step.
		let rate = near(&|r: f64| 100.0 * (1.0 - (1.0 + r).powi(-12)) / r - 1000.0, 0.05).expect("a root");
		assert!((rate - 0.029228540769).abs() < 1e-11, "{rate}");
	}
}
