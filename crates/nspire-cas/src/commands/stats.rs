//! Statistics commands that write TI's `stat.*` variables: `OneVar`, `TwoVar`, `FiveNumSummary`, the regressions
//! (also `SinReg`, `Logistic`, `LogisticD`, `MultReg`), the z/t/χ²/F tests and intervals, the regression tests and
//! intervals, and `ANOVA`/`ANOVA2way`; also `corrMat`. Every command also writes `stat.results` (a matrix of names
//! and values) and `stat.values`.
//!
//! Data rules (reference guide p. 253): a row is left out when its X or Y element is void, its frequency is 0 or
//! void, or its category is not in the include list. Per-row result lists (`stat.XReg`, `stat.Resid`, …) keep a
//! void in the rows that were left out.

use super::distributions as d;
use super::{Host, done, float, num_arg};
use crate::error::CasError;
use nspire_math::eval::Value;
use nspire_math::{BinaryOp, Constant, MathNode, Notation, PrintOptions};

/// TI's x̄ and ȳ characters.
const XBAR: &str = "\u{F003}";
const YBAR: &str = "\u{F004}";
/// TI's F of the F statistic (also in `stat.F` and the F test's title).
const F: &str = "\u{F021}";
/// ŷ.
const YHAT: &str = "\u{177}";
/// TI's subscript n (in `sx := sₙ₋₁x`).
const SUB_N: &str = "\u{F043}";
/// TI's p̂.
const PHAT: &str = "\u{F044}";

/// `stat.results` label of the sample standard deviation.
fn sx_label() -> String {
	format!("sx\u{A0}:= s{SUB_N}\u{208B}\u{2081}x")
}

/// The "Alternate Hyp" row of a test: `μ ≠ μ0`, `μ < μ0`, `μ > μ0` (or `p1 > p2` …).
fn alternative(r: &mut Report, left: &str, right: &str, hyp: f64) {
	let op = if hyp > 0.0 {
		">"
	} else if hyp < 0.0 {
		"<"
	} else {
		"\u{2260}"
	};
	r.rows.push((
		Some("Alternate Hyp".into()),
		None,
		MathNode::Str(format!("{left} {op} {right}")),
	));
}

/// One row of the data after the inclusion rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
	/// X value.
	pub x: f64,
	/// Y value (unused by one-variable statistics).
	pub y: f64,
	/// Frequency (weight).
	pub w: f64,
}

/// Weighted mean.
pub fn mean(xs: &[(f64, f64)]) -> f64 {
	let n: f64 = xs.iter().map(|p| p.1).sum();
	xs.iter().map(|p| p.0 * p.1).sum::<f64>() / n
}

/// Weighted sample standard deviation sx (n − 1 in the denominator).
pub fn sample_sd(xs: &[(f64, f64)]) -> f64 {
	let n: f64 = xs.iter().map(|p| p.1).sum();
	let m = mean(xs);
	(xs.iter().map(|p| p.1 * (p.0 - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt()
}

/// A frequency as a count of copies: rounded, negative as 0, a huge one saturated (never expanded into copies).
fn count(w: f64) -> u128 {
	w.round().max(0.0) as u128
}

/// Values sorted with their counts, as if each value were repeated count times.
struct Ranked(Vec<(f64, u128)>);

impl Ranked {
	fn new(mut v: Vec<(f64, u128)>) -> Self {
		v.retain(|&(_, c)| c > 0);
		v.sort_by(|a, b| a.0.total_cmp(&b.0));
		Ranked(v)
	}

	fn len(&self) -> u128 {
		self.0.iter().fold(0u128, |n, &(_, c)| n.saturating_add(c))
	}

	/// The value at 0-based rank `k` of the repeated list.
	fn at(&self, k: u128) -> f64 {
		let mut end = 0u128;
		for &(x, c) in &self.0 {
			end = end.saturating_add(c);
			if k < end {
				return x;
			}
		}
		f64::NAN
	}

	/// The median of ranks `lo..hi`.
	fn median(&self, lo: u128, hi: u128) -> f64 {
		let n = hi.saturating_sub(lo);
		if n == 0 {
			return f64::NAN;
		}
		let m = lo + n / 2;
		if n % 2 == 1 {
			self.at(m)
		} else {
			(self.at(m - 1) + self.at(m)) / 2.0
		}
	}
}

/// Five-number summary pieces with TI's rule: Q1 and Q3 are the medians of the lower and upper halves, the median
/// itself excluded when the count is odd. Integer frequencies count as copies of their value.
pub fn quartiles(values: &[(f64, f64)]) -> (f64, f64, f64, f64, f64) {
	let v = Ranked::new(values.iter().map(|&(x, w)| (x, count(w))).collect());
	let n = v.len();
	if n == 0 {
		return (f64::NAN, f64::NAN, f64::NAN, f64::NAN, f64::NAN);
	}
	let half = n / 2;
	let (q1, q3) = if n == 1 {
		(v.at(0), v.at(0))
	} else {
		(v.median(0, half), v.median(n - half, n))
	};
	(v.at(0), q1, v.median(0, n), q3, v.at(n - 1))
}

/// Weighted least squares for `y = Σ cₖ·fₖ(x)`; coefficients in the order of `basis`.
pub fn least_squares(points: &[Point], basis: &[&dyn Fn(f64) -> f64]) -> Option<Vec<f64>> {
	solve_wide(normal_equations(points.iter().map(|p| {
		let row: Vec<f64> = basis.iter().map(|b| b(p.x)).collect();
		(p.w, row, p.y)
	})))
}

/// A polynomial fit: the coefficients, and the same around `middle`, where a value keeps its digits. The basis and the
/// coefficients start with the highest power. `middle` is 0 unless the points are far from 0 for their distance, as
/// times in seconds are.
struct Polynomial {
	coefficients: Vec<f64>,
	near: Vec<f64>,
	middle: f64,
}

fn polynomial(points: &[Point], basis: &[&dyn Fn(f64) -> f64]) -> Option<Polynomial> {
	let (low, high) = points
		.iter()
		.fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p.x), h.max(p.x)));
	let middle = (low / 2.0 + high / 2.0).round();
	let middle = if middle.abs() > 100.0 * (high - low) {
		middle
	} else {
		0.0
	};
	let shifted: Vec<Point> = points.iter().map(|p| Point { x: p.x - middle, ..*p }).collect();
	// A coefficient within the rounding of a short decimal is that decimal: 2.5000000000000004 is 2.5.
	let short = |v: f64| {
		let r = format!("{v:.12e}").parse().unwrap_or(v);
		if (v - r).abs() <= 4.0 * f64::EPSILON * v.abs() {
			r
		} else {
			v
		}
	};
	let near: Vec<f64> = least_squares(&shifted, basis)?.into_iter().map(short).collect();
	// Horner's scheme, once for each power; as fractions, since the terms are far larger than their sum.
	let exact = |v: f64| num_rational::BigRational::from_float(v);
	let mut c = near.iter().map(|v| exact(*v)).collect::<Option<Vec<_>>>()?;
	for last in (1..c.len()).rev() {
		for k in 1..=last {
			let part = &c[k - 1] * exact(middle)?;
			c[k] -= part;
		}
	}
	let c: Vec<f64> = c.iter().filter_map(num_traits::ToPrimitive::to_f64).collect();
	c.iter().all(|v| v.is_finite()).then_some(Polynomial {
		coefficients: c,
		near,
		middle,
	})
}

/// A number as the sum of two doubles, about 32 digits: x⁸ of a year times the count leaves none of a double's 16.
#[derive(Clone, Copy)]
struct Wide(f64, f64);

impl Wide {
	/// a+b with its rounding error, for |a| ≥ |b|.
	fn joined(a: f64, b: f64) -> Wide {
		let s = a + b;
		Wide(s, b - (s - a))
	}
	fn sum(a: f64, b: f64) -> Wide {
		let s = a + b;
		let t = s - a;
		Wide(s, (a - (s - t)) + (b - t))
	}
	fn plus(self, o: Wide) -> Wide {
		let (high, low) = (Wide::sum(self.0, o.0), Wide::sum(self.1, o.1));
		let r = Wide::joined(high.0, high.1 + low.0);
		Wide::joined(r.0, r.1 + low.1)
	}
	fn times(self, o: Wide) -> Wide {
		let p = self.0 * o.0;
		Wide::joined(p, self.0.mul_add(o.0, -p) + (self.0 * o.1 + self.1 * o.0))
	}
	fn minus_product(self, a: Wide, b: Wide) -> Wide {
		let p = a.times(b);
		self.plus(Wide(-p.0, -p.1))
	}
	fn over(self, o: Wide) -> Wide {
		let mut rest = self;
		let mut q = Wide(0.0, 0.0);
		for _ in 0..3 {
			let part = Wide(rest.0 / o.0, 0.0);
			rest = rest.minus_product(part, o);
			q = q.plus(part);
		}
		q
	}
}

/// The augmented matrix of the normal equations of rows (weight, values, y).
fn normal_equations(rows: impl Iterator<Item = (f64, Vec<f64>, f64)>) -> Vec<Vec<Wide>> {
	let mut a: Vec<Vec<Wide>> = Vec::new();
	for (w, row, y) in rows {
		a.resize_with(row.len(), || vec![Wide(0.0, 0.0); row.len() + 1]);
		for (sums, f) in a.iter_mut().zip(&row) {
			let weighted = Wide(w, 0.0).times(Wide(*f, 0.0));
			for (sum, g) in sums.iter_mut().zip(row.iter().chain([&y])) {
				*sum = sum.plus(weighted.times(Wide(*g, 0.0)));
			}
		}
	}
	a
}

/// The solution of a linear system given as its augmented matrix (k rows of k+1); `None` if it is singular.
pub fn solve(a: Vec<Vec<f64>>) -> Option<Vec<f64>> {
	solve_wide(
		a.into_iter()
			.map(|r| r.into_iter().map(|v| Wide(v, 0.0)).collect())
			.collect(),
	)
}

/// Gauss-Jordan elimination with partial pivoting, each unknown scaled by its place on the diagonal. A pivot that
/// leaves less than six right digits counts as singular.
fn solve_wide(mut a: Vec<Vec<Wide>>) -> Option<Vec<f64>> {
	let k = a.len();
	let scale: Vec<f64> = (0..k)
		.map(|i| a[i][i].0.abs().sqrt().recip())
		.map(|s| if s.is_finite() { s } else { 1.0 })
		.collect();
	for (row, s) in a.iter_mut().zip(&scale) {
		for (v, t) in row.iter_mut().zip(scale.iter().chain([&1.0])) {
			*v = v.times(Wide(*s, 0.0)).times(Wide(*t, 0.0));
		}
	}
	for col in 0..k {
		let pivot = (col..k).max_by(|&i, &j| a[i][col].0.abs().total_cmp(&a[j][col].0.abs()))?;
		if a[pivot][col].0.abs() < 1e-25 {
			return None;
		}
		a.swap(col, pivot);
		for row in 0..k {
			if row != col {
				let factor = a[row][col].over(a[col][col]);
				for c in col..=k {
					a[row][c] = a[row][c].minus_product(factor, a[col][c]);
				}
			}
		}
	}
	Some((0..k).map(|i| a[i][k].over(a[i][i]).0 * scale[i]).collect())
}

/// Pearson correlation of weighted points.
pub fn correlation(points: &[Point]) -> f64 {
	let xs: Vec<(f64, f64)> = points.iter().map(|p| (p.x, p.w)).collect();
	let ys: Vec<(f64, f64)> = points.iter().map(|p| (p.y, p.w)).collect();
	let (mx, my) = (mean(&xs), mean(&ys));
	let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
	for p in points {
		sxy += p.w * (p.x - mx) * (p.y - my);
		sxx += p.w * (p.x - mx).powi(2);
		syy += p.w * (p.y - my).powi(2);
	}
	sxy / (sxx * syy).sqrt()
}

/// The median-median line `(m, b)`; `None` with fewer than three groups. Points with the same x stay together, as in
/// TI: such points on a border go where most of them are, and into the outer group if there are as many on each side.
pub fn med_med(points: &[Point]) -> Option<(f64, f64)> {
	let mut v: Vec<(f64, f64, u128)> = points
		.iter()
		.map(|p| (p.x, p.y, count(p.w.floor())))
		.filter(|p| p.2 > 0)
		.collect();
	v.sort_by(|a, b| a.0.total_cmp(&b.0));
	let n = v.iter().fold(0u128, |n, p| n.saturating_add(p.2));
	if n < 3 {
		return None;
	}
	// Group sizes: n mod 3 = 1 puts the extra point in the middle group, 2 puts one in each outer group.
	let (g1, g2) = match n % 3 {
		0 => (n / 3, n / 3),
		1 => (n / 3, n / 3 + 1),
		_ => (n / 3 + 1, n / 3),
	};
	let mut end = 0u128;
	let edges: Vec<u128> = v
		.windows(2)
		.filter_map(|w| {
			end = end.saturating_add(w[0].2);
			(w[0].0 != w[1].0).then_some(end)
		})
		.collect();
	let low = edges.iter().copied().min_by_key(|e| (e.abs_diff(g1), u128::MAX - e))?;
	let high = edges.iter().copied().min_by_key(|e| (e.abs_diff(g1 + g2), *e))?;
	if low >= high {
		return None;
	}
	// The points of ranks lo..hi of the x-sorted repeated list, each with the copies that fall in the range.
	let group = |lo: u128, hi: u128| {
		let (mut xs, mut ys, mut start) = (Vec::new(), Vec::new(), 0u128);
		for &(x, y, c) in &v {
			let end = start.saturating_add(c);
			let inside = end.min(hi).saturating_sub(start.max(lo));
			if inside > 0 {
				xs.push((x, inside));
				ys.push((y, inside));
			}
			start = end;
		}
		let (xs, ys) = (Ranked::new(xs), Ranked::new(ys));
		(xs.median(0, xs.len()), ys.median(0, ys.len()))
	};
	let (a, b, c) = (group(0, low), group(low, high), group(high, n));
	let m = (c.1 - a.1) / (c.0 - a.0);
	let intercept = (a.1 + b.1 + c.1 - m * (a.0 + b.0 + c.0)) / 3.0;
	Some((m, intercept))
}

/// The inverse of the square part of a matrix; `None` if it is singular.
fn invert(m: &[Vec<Wide>]) -> Option<Vec<Vec<f64>>> {
	let k = m.len();
	let columns: Vec<Vec<f64>> = (0..k)
		.map(|j| {
			let aug = m
				.iter()
				.enumerate()
				.map(|(i, row)| {
					let one = Wide(f64::from(u8::from(i == j)), 0.0);
					row[..k].iter().copied().chain([one]).collect()
				})
				.collect();
			solve_wide(aug)
		})
		.collect::<Option<_>>()?;
	Some((0..k).map(|i| columns.iter().map(|c| c[i]).collect()).collect())
}

/// Weighted nonlinear least squares `y ≈ model(p, x)` by Levenberg-Marquardt from `start` (numeric Jacobian),
/// run until a step no longer lowers the sum of squares; `None` if the model is not finite at the start.
pub fn levenberg_marquardt(points: &[Point], start: &[f64], model: &dyn Fn(&[f64], f64) -> f64) -> Option<Vec<f64>> {
	let k = start.len();
	let sse = |p: &[f64]| -> f64 { points.iter().map(|q| q.w * (q.y - model(p, q.x)).powi(2)).sum() };
	let mut p = start.to_vec();
	let mut cost = sse(&p);
	if !cost.is_finite() {
		return None;
	}
	let mut lambda = 1e-3;
	for _ in 0..2000 {
		if cost == 0.0 {
			break;
		}
		let mut a = vec![vec![0.0; k + 1]; k];
		for q in points {
			let grad: Vec<f64> = (0..k)
				.map(|j| {
					let h = 1e-6 * p[j].abs().max(1e-6);
					let (mut hi, mut lo) = (p.clone(), p.clone());
					hi[j] += h;
					lo[j] -= h;
					(model(&hi, q.x) - model(&lo, q.x)) / (2.0 * h)
				})
				.collect();
			let r = q.y - model(&p, q.x);
			for i in 0..k {
				for j in 0..k {
					a[i][j] += q.w * grad[i] * grad[j];
				}
				a[i][k] += q.w * grad[i] * r;
			}
		}
		let step = loop {
			let mut damped = a.clone();
			for i in 0..k {
				damped[i][i] += lambda * a[i][i].max(1e-30);
			}
			let trial = solve(damped).map(|d| p.iter().zip(&d).map(|(x, s)| x + s).collect::<Vec<f64>>());
			match trial.map(|t| (sse(&t), t)) {
				Some((c, t)) if c <= cost => break Some((c, t)),
				_ if lambda < 1e20 => lambda *= 10.0,
				_ => break None,
			}
		};
		let Some((c, t)) = step else { break };
		let settled = cost - c <= 1e-15 * cost || p.iter().zip(&t).all(|(a, b)| (a - b).abs() <= 1e-14 * a.abs());
		(p, cost, lambda) = (t, c, (lambda / 10.0).max(1e-20));
		if settled {
			break;
		}
	}
	Some(p)
}

/// `y = a·sin(b·x+c)+d` (SinReg): `b` from the best linear fit over a scan of frequencies up to the Nyquist
/// limit of equally spaced `x` (or from `period`), then all four refined; `a > 0` and `c` in (−π, π].
pub fn sin_fit(points: &[Point], period: Option<f64>) -> Option<[f64; 4]> {
	use std::f64::consts::PI;
	let (lo, hi) = points
		.iter()
		.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p.x), h.max(p.x)));
	let candidates: Vec<f64> = match period {
		Some(t) => vec![2.0 * PI / t],
		None => {
			let steps = 64 * points.len();
			let nyquist = PI * (points.len() as f64 - 1.0) / (hi - lo);
			(1..=steps).map(|k| nyquist * k as f64 / steps as f64).collect()
		}
	};
	let mut best: Option<(f64, [f64; 4])> = None;
	for b in candidates {
		let Some(c) = least_squares(points, &[&|x| (b * x).sin(), &|x| (b * x).cos(), &|_| 1.0]) else {
			continue;
		};
		let e: f64 = points
			.iter()
			.map(|p| p.w * (p.y - c[0] * (b * p.x).sin() - c[1] * (b * p.x).cos() - c[2]).powi(2))
			.sum();
		if e.is_finite() && best.is_none_or(|(be, _)| e < be) {
			best = Some((e, [c[0].hypot(c[1]), b, c[1].atan2(c[0]), c[2]]));
		}
	}
	let start = best?.1;
	let p = levenberg_marquardt(points, &start, &|p, x| p[0] * (p[1] * x + p[2]).sin() + p[3])?;
	let [mut a, mut b, mut c, d] = [p[0], p[1], p[2], p[3]];
	if b < 0.0 {
		(a, b, c) = (-a, -b, -c);
	}
	if a < 0.0 {
		(a, c) = (-a, c + PI);
	}
	c = c.rem_euclid(2.0 * PI);
	if c > PI {
		c -= 2.0 * PI;
	}
	Some([a, b, c, d])
}

/// `y = c/(1+a·ℯ^(−b·x))` (Logistic), with `+d` when `with_d` (LogisticD): a start from the linearized fit
/// `ln(c/y−1) = ln(a)−b·x` over a scan of `c`, refined by Levenberg-Marquardt; LogisticD starts from Logistic's fit.
pub fn logistic_fit(points: &[Point], with_d: bool) -> Option<Vec<f64>> {
	let (first, mut fit) = logistic_from_first(points, with_d)?;
	fit[0] *= (fit[1] * first).exp();
	Some(fit)
}

/// The first x and the fit for the distance from it: with years, a is near ℯ^(2000*b) and no step moves it.
fn logistic_from_first(points: &[Point], with_d: bool) -> Option<(f64, Vec<f64>)> {
	let first = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
	let moved: Vec<Point> = points.iter().map(|p| Point { x: p.x - first, ..*p }).collect();
	logistic_search(&moved, with_d).map(|fit| (first, fit))
}

fn logistic_search(points: &[Point], with_d: bool) -> Option<Vec<f64>> {
	let top = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
	let model = |p: &[f64], x: f64| p[2] / (1.0 + p[0] * (-p[1] * x).exp());
	let sse = |p: &[f64]| -> f64 { points.iter().map(|q| q.w * (q.y - model(p, q.x)).powi(2)).sum() };
	let mut start: Option<(f64, Vec<f64>)> = None;
	for scale in [1.001, 1.01, 1.05, 1.1, 1.25, 1.5, 2.0, 3.0, 5.0, 10.0] {
		let c = top.abs() * scale;
		let t: Vec<Point> = points
			.iter()
			.filter(|p| p.y > 0.0 && p.y < c)
			.map(|p| Point {
				x: p.x,
				y: (c / p.y - 1.0).ln(),
				w: p.w,
			})
			.collect();
		let Some(lin) = least_squares(&t, &[&|_| 1.0, &|x| x]) else {
			continue;
		};
		let p = vec![lin[0].exp(), -lin[1], c];
		let e = sse(&p);
		if e.is_finite() && start.as_ref().is_none_or(|(be, _)| e < *be) {
			start = Some((e, p));
		}
	}
	let fit = levenberg_marquardt(points, &start?.1, &model)?;
	if !with_d {
		return Some(fit);
	}
	let start = [fit[0], fit[1], fit[2], 0.0];
	levenberg_marquardt(points, &start, &|p, x| model(p, x) + p[3])
}

/// Results under construction: the name `stat.results` shows (none: not shown), the variable (none: not
/// stored) and the value.
struct Report {
	title: &'static str,
	rows: Vec<(Option<String>, Option<String>, MathNode)>,
	/// Parameters of the `stat.RegEqn` function.
	params: Vec<String>,
	/// The reports of the lists before the last one (`OneVar 2,a,b`): a column each. The variables hold the last.
	before: Vec<Report>,
}

impl Report {
	fn new(title: &'static str) -> Self {
		Report {
			title,
			rows: Vec::new(),
			params: vec!["x".into()],
			before: Vec::new(),
		}
	}

	fn num(&mut self, shown: &str, var: &str, v: f64) {
		self.node(shown, var, float(v));
	}

	fn node(&mut self, shown: &str, var: &str, v: MathNode) {
		self.rows.push((Some(shown.into()), Some(var.into()), v));
	}

	/// A value `stat.results` shows without a variable (σ of a z test).
	fn shown(&mut self, label: &str, v: f64) {
		self.rows.push((Some(label.into()), None, float(v)));
	}

	/// A variable `stat.results` does not show.
	fn hidden(&mut self, var: &str, v: MathNode) {
		self.rows.push((None, Some(var.into()), v));
	}

	/// `stat.RegEqn` holds the fitted equation; `stat.results` shows the template.
	fn equation(&mut self, fitted: MathNode, template: &str) {
		self.rows.push((None, Some("RegEqn".into()), fitted));
		self.rows
			.push((Some("RegEqn".into()), None, MathNode::Str(template.into())));
	}

	/// Store every variable plus `stat.results` and `stat.values`.
	fn store(self, host: &mut dyn Host) -> Result<MathNode, CasError> {
		let s = *host.settings();
		let shown_text = |n: &MathNode| {
			let f = nspire_math::format::format_full(n, &s);
			nspire_math::to_linear_with(
				&f,
				&PrintOptions {
					notation: Notation::Ti,
					explicit_fractions: false,
				},
			)
		};
		// A statistics command replaces every earlier stat.* variable.
		host.delete_prefixed("stat.")?;
		let more = self.before.iter().map(|_| MathNode::Str("_____".into()));
		let title: Vec<MathNode> = std::iter::once(MathNode::Str(self.title.into())).chain(more).collect();
		let named = |name: &str, row: Vec<MathNode>| [vec![MathNode::Str(name.into())], row].concat();
		let mut results = vec![named("Title", title.clone())];
		let mut values = vec![title];
		for (k, (shown, var, v)) in self.rows.iter().enumerate() {
			match var.as_deref() {
				// TI's stat.RegEqn is a function of x: stat.RegEqn(10) evaluates the fit.
				Some("RegEqn") => {
					let params: Vec<&str> = self.params.iter().map(String::as_str).collect();
					host.store_function("stat.RegEqn", &params, v.clone())?
				}
				Some(var) => host.store(&format!("stat.{var}"), v.clone())?,
				None => {}
			}
			let Some(shown) = shown else { continue };
			let (in_results, in_values) = match v {
				MathNode::List(_) => (MathNode::Str("{...}".into()), MathNode::Str(shown_text(v))),
				MathNode::Matrix(_) => (MathNode::Str("[...]".into()), MathNode::Str(shown_text(v))),
				other => (other.clone(), other.clone()),
			};
			let row = |last| self.before.iter().map(|r| r.rows[k].2.clone()).chain([last]).collect();
			results.push(named(shown, row(in_results)));
			values.push(row(in_values));
		}
		host.store("stat.results", MathNode::Matrix(results))?;
		host.store("stat.values", MathNode::Matrix(values))?;
		Ok(done())
	}
}

fn floats(v: Vec<f64>) -> MathNode {
	MathNode::List(
		v.into_iter()
			.map(|x| if x.is_nan() { MathNode::Void } else { float(x) })
			.collect(),
	)
}

/// One value per data row, void where the row was left out.
fn column(rows: &[Option<Point>], f: &dyn Fn(&Point) -> f64) -> MathNode {
	floats(rows.iter().map(|p| p.as_ref().map_or(f64::NAN, f)).collect())
}

/// Residuals per data row; those below the data's rounding noise are zero, as TI's 14-digit arithmetic gives.
fn residuals(rows: &[Option<Point>], predict: &dyn Fn(f64) -> f64) -> MathNode {
	let scale = rows.iter().flatten().map(|p| p.y.abs()).fold(0.0, f64::max).max(1e-300);
	column(rows, &|p| {
		let e = p.y - predict(p.x);
		if e.abs() < 1e-12 * scale { 0.0 } else { e }
	})
}

/// `stat.MinX` … `stat.MaxX` (or `…Y`).
fn five_numbers(r: &mut Report, values: &[(f64, f64)], axis: &str) {
	let (min, q1, med, q3, max) = quartiles(values);
	for (name, v) in [
		("Min", min),
		("Q\u{2081}", q1),
		("Median", med),
		("Q\u{2083}", q3),
		("Max", max),
	] {
		let name = format!("{name}{axis}");
		r.num(&name, &name, v);
	}
}

/// The numbers of a data list. TI says so if it is no list, and gives its domain error for a text in it.
fn column_of(host: &mut dyn Host, n: &MathNode) -> Result<Vec<f64>, CasError> {
	match host.concrete(n)? {
		Value::Number(_) => Err(CasError::ti(90)),
		Value::List(v) if v.iter().any(|v| matches!(v, Value::Str(_))) => Err(CasError::ti(260)),
		v => super::values_to_f64(&v),
	}
}

/// Read X[, Y][, Freq][, Category, Include] into rows (with `None` for excluded ones).
fn data(host: &mut dyn Host, args: &[MathNode], two: bool) -> Result<(Vec<Option<Point>>, usize), CasError> {
	let need = if two { 2 } else { 1 };
	if args.len() < need {
		return Err(CasError::ti(930));
	}
	let xs = column_of(host, &args[0])?;
	let ys = if two {
		column_of(host, &args[1])?
	} else {
		vec![0.0; xs.len()]
	};
	if ys.len() != xs.len() {
		return Err(CasError::ti(240));
	}
	let rest = &args[need..];
	let freq = match rest.first() {
		None | Some(MathNode::Missing) => vec![1.0; xs.len()],
		Some(f) => match host.concrete(f)? {
			Value::Number(n) => vec![n.to_f64(); xs.len()],
			other => super::values_to_f64(&other)?,
		},
	};
	if freq.len() != xs.len() {
		return Err(CasError::ti(240));
	}
	let include = match (rest.get(1), rest.get(2)) {
		(Some(MathNode::Missing), Some(_)) => return Err(CasError::ti(90)),
		(Some(cat), Some(inc)) => {
			// Categories are numbers or strings.
			let items = |v: Value| match v {
				Value::List(items) => items,
				other => vec![other],
			};
			let cats = items(host.concrete(cat)?);
			let inc = items(host.concrete(inc)?);
			if cats.len() != xs.len() {
				return Err(CasError::ti(240));
			}
			let same = |a: &Value, b: &Value| match (a, b) {
				(Value::Number(x), Value::Number(y)) => x.to_f64() == y.to_f64(),
				_ => a == b,
			};
			cats.iter().map(|c| inc.iter().any(|i| same(c, i))).collect()
		}
		_ => vec![true; xs.len()],
	};
	let mut rows = Vec::with_capacity(xs.len());
	let mut n = 0;
	for k in 0..xs.len() {
		let (x, y, w) = (xs[k], ys[k], freq[k]);
		if w < 0.0 {
			return Err(CasError::ti(260));
		}
		if x.is_nan() || y.is_nan() || w.is_nan() || w == 0.0 || !include[k] {
			rows.push(None);
		} else {
			n += 1;
			rows.push(Some(Point { x, y, w }));
		}
	}
	if n == 0 {
		return Err(CasError::ti(235));
	}
	Ok((rows, n))
}

fn summary(r: &mut Report, values: &[(f64, f64)], axis: &str, bar: &str) {
	let n: f64 = values.iter().map(|p| p.1).sum();
	let sum: f64 = values.iter().map(|p| p.0 * p.1).sum();
	let sum2: f64 = values.iter().map(|p| p.0 * p.0 * p.1).sum();
	let m = sum / n;
	let ss: f64 = values.iter().map(|p| p.1 * (p.0 - m).powi(2)).sum();
	r.num(bar, bar, m);
	r.num(&format!("\u{3A3}{axis}"), &format!("\u{3A3}{axis}"), sum);
	r.num(&format!("\u{3A3}{axis}\u{B2}"), &format!("\u{3A3}{axis}\u{B2}"), sum2);
	r.num(
		&format!("s{axis}\u{A0}:= s{SUB_N}\u{208B}\u{2081}{axis}"),
		&format!("s{axis}"),
		(ss / (n - 1.0)).sqrt(),
	);
	r.num(
		&format!("\u{3C3}{axis}\u{A0}:= \u{3C3}{SUB_N}{axis}"),
		&format!("\u{3C3}{axis}"),
		(ss / n).sqrt(),
	);
}

/// `OneVar` with one list and its frequencies, categories and included ones.
fn one_variable(host: &mut dyn Host, args: &[MathNode]) -> Result<Report, CasError> {
	let (rows, _) = data(host, args, false)?;
	let v: Vec<(f64, f64)> = rows.iter().flatten().map(|p| (p.x, p.w)).collect();
	let mut r = Report::new("One-Variable Statistics");
	summary(&mut r, &v, "x", XBAR);
	let n: f64 = v.iter().map(|p| p.1).sum();
	r.num("n", "n", n);
	five_numbers(&mut r, &v, "X");
	let m = mean(&v);
	r.num(
		&format!("SSX\u{A0}:= \u{3A3}(x-{XBAR})\u{B2}"),
		"SSX",
		v.iter().map(|p| p.1 * (p.0 - m).powi(2)).sum(),
	);
	Ok(r)
}

/// `OneVar [1,]X[,Freq,Category,Include]` or `OneVar n,X1,…,Xn`. TI works out each list by itself, also lists of
/// different lengths, although its guide forbids them.
fn one_var(host: &mut dyn Host, args: &[MathNode]) -> Result<Report, CasError> {
	let (first, lists) = args.split_first().ok_or(CasError::ti(930))?;
	let count = match host.concrete(first)? {
		Value::Number(n) => n.to_f64(),
		// Its value: random numbers would be others the second time.
		list => return one_variable(host, &[&[list.to_node()], lists].concat()),
	};
	if count < 1.0 || count.fract() != 0.0 {
		return Err(CasError::ti(260));
	}
	if lists.is_empty() || (lists.len() as f64) < count {
		return Err(CasError::ti(930));
	}
	if count == 1.0 {
		return one_variable(host, lists);
	}
	if lists.len() as f64 > count || lists.len() > 20 {
		return Err(CasError::ti(940));
	}
	let mut reports: Vec<Report> = (lists.iter())
		.map(|l| one_variable(host, std::slice::from_ref(l)))
		.collect::<Result<_, _>>()?;
	let mut last = reports.pop().ok_or(CasError::ti(930))?;
	last.before = reports;
	Ok(last)
}

/// A command statement; `None` if it is not a statistics command.
pub(crate) fn command(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let result = match lower {
		"onevar" => one_var(host, args)?,
		"twovar" => {
			let (rows, _) = data(host, args, true)?;
			let pts: Vec<Point> = rows.iter().flatten().copied().collect();
			let xs: Vec<(f64, f64)> = pts.iter().map(|p| (p.x, p.w)).collect();
			let ys: Vec<(f64, f64)> = pts.iter().map(|p| (p.y, p.w)).collect();
			let mut r = Report::new("Two-Variable Statistics");
			summary(&mut r, &xs, "x", XBAR);
			r.num("n", "n", xs.iter().map(|p| p.1).sum());
			summary(&mut r, &ys, "y", YBAR);
			r.num("\u{3A3}xy", "\u{3A3}xy", pts.iter().map(|p| p.w * p.x * p.y).sum());
			r.num("r", "r", correlation(&pts));
			five_numbers(&mut r, &xs, "X");
			five_numbers(&mut r, &ys, "Y");
			let (mx, my) = (mean(&xs), mean(&ys));
			r.num(
				&format!("SSX\u{A0}:= \u{3A3}(x-{XBAR})\u{B2}"),
				"SSX",
				xs.iter().map(|p| p.1 * (p.0 - mx).powi(2)).sum(),
			);
			r.num(
				&format!("SSY\u{A0}:= \u{3A3}(y-{YBAR})\u{B2}"),
				"SSY",
				ys.iter().map(|p| p.1 * (p.0 - my).powi(2)).sum(),
			);
			r
		}
		"fivenumsummary" => {
			let (rows, _) = data(host, args, false)?;
			let v: Vec<(f64, f64)> = rows.iter().flatten().map(|p| (p.x, p.w)).collect();
			let mut r = Report::new("Five-Number Summary");
			five_numbers(&mut r, &v, "X");
			r
		}
		"linregmx" | "linregbx" | "quadreg" | "cubicreg" | "quartreg" | "expreg" | "lnreg" | "powerreg" | "medmed"
		| "sinreg" | "logistic" | "logisticd" => regression(host, lower, args)?,
		"linregttest" | "linregtintervals" => linear_t(host, lower, args)?,
		"multreg" | "multregtests" | "multregintervals" => multiple(host, lower, args)?,
		"anova" => anova(host, args)?,
		"anova2way" => anova_two_way(host, args)?,
		"ftest_2samp" => f_test(host, args)?,
		"ztest" | "ttest" | "zinterval" | "tinterval" => one_sample(host, lower, args)?,
		"ztest_2samp" | "ttest_2samp" | "zinterval_2samp" | "tinterval_2samp" => two_sample(host, lower, args)?,
		"ztest_1prop" | "ztest_2prop" | "zinterval_1prop" | "zinterval_2prop" => proportions(host, lower, args)?,
		"\u{3C7}\u{B2}gof" | "\u{3C7}2gof" => chi2_gof(host, args)?,
		"\u{3C7}\u{B2}2way" | "\u{3C7}22way" => chi2_two_way(host, args)?,
		_ => return Ok(None),
	};
	result.store(host).map(Some)
}

type Residual = Box<dyn Fn(&Point) -> f64>;

/// TI's errors for points that do not determine the curve.
fn enough(lower: &str, pts: &[Point]) -> Result<(), CasError> {
	let mut xs: Vec<f64> = pts.iter().map(|p| p.x).collect();
	xs.sort_by(f64::total_cmp);
	xs.dedup();
	let flat = pts.iter().all(|p| p.y == pts[0].y);
	let (n, places) = (pts.len(), xs.len());
	let code = match lower {
		"medmed" if n < 3 => 235,
		"medmed" if places < 2 => 900,
		"quadreg" if n < 3 => 235,
		"cubicreg" if n < 4 => 235,
		"quartreg" if n < 5 => 235,
		"quadreg" if places < 3 => 890,
		"cubicreg" if places < 4 => 890,
		"quartreg" if places < 5 => 890,
		"sinreg" if n < 2 => 235,
		"sinreg" if n < 4 || places < 2 || flat => 890,
		"logistic" if n < 3 => 235,
		"logistic" if pts.iter().any(|p| p.y <= 0.0) => 260,
		"logistic" if places < 2 || flat => 250,
		"logisticd" if n < 4 => 235,
		"logisticd" if places < 2 => 830,
		_ if n > 1 && places < 2 => 260,
		_ => return Ok(()),
	};
	Err(CasError::ti(code))
}

fn regression(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Report, CasError> {
	// shortcut: Iterations (LogisticD, SinReg) is ignored; the fits run until they settle.
	let mut period = None;
	let args: Vec<MathNode> = match lower {
		"logisticd" => args.iter().take(2).chain(args.iter().skip(3)).cloned().collect(),
		"sinreg" => {
			period = Some(super::opt_num(host, args.get(3), f64::NAN)?).filter(|t| !t.is_nan());
			let rest = args.iter().skip(4).cloned();
			args.iter()
				.take(2)
				.cloned()
				.chain([MathNode::Missing])
				.chain(rest)
				.collect()
		}
		_ => args.to_vec(),
	};
	let (rows, _) = data(host, &args, true)?;
	let pts: Vec<Point> = rows.iter().flatten().copied().collect();
	enough(lower, &pts)?;
	let x = MathNode::sym("x");
	let var = |c: f64| float(c);
	let mul = |a, b| MathNode::binary(BinaryOp::Mul, a, b);
	let add = |a, b| MathNode::binary(BinaryOp::Add, a, b);
	let pow = |a, b: u64| MathNode::binary(BinaryOp::Pow, a, MathNode::int(b));
	let ln = |a| MathNode::call("ln", vec![a]);
	let transform = |f: &dyn Fn(&Point) -> Point| -> Vec<Point> { pts.iter().map(f).collect() };
	let positive = |v: &[Point], xs: bool, ys: bool| v.iter().all(|p| (!xs || p.x > 0.0) && (!ys || p.y > 0.0));
	let fail = || CasError::ti(40);
	// shortcut: a steep curve over years has a=ℯ^802, a number for TI and past the range of a double.
	let held = |a: f64| if a.is_normal() { Ok(a) } else { Err(CasError::ti(830)) };
	let mut r;
	let predict: Box<dyn Fn(f64) -> f64>;
	// Residual of the transformed (linear) fit, for the regressions TI fits after a logarithm.
	let mut linearized: Option<Residual> = None;
	match lower {
		"linregmx" | "linregbx" | "medmed" => {
			let (m, b) = if lower == "medmed" {
				med_med(&pts).ok_or(CasError::ti(900))?
			} else {
				let c = least_squares(&pts, &[&|x| x, &|_| 1.0]).ok_or_else(fail)?;
				(c[0], c[1])
			};
			let rr = correlation(&pts);
			if lower == "linregbx" {
				r = Report::new("Linear Regression (a+bx)");
				r.equation(add(var(b), mul(var(m), x.clone())), "a+b*x");
				r.num("a", "a", b);
				r.num("b", "b", m);
			} else {
				r = Report::new(if lower == "medmed" {
					"Median-Median Line"
				} else {
					"Linear Regression (mx+b)"
				});
				r.equation(add(mul(var(m), x.clone()), var(b)), "m*x+b");
				r.num("m", "m", m);
				r.num("b", "b", b);
			}
			if lower != "medmed" {
				r.num("r\u{B2}", "r\u{B2}", rr * rr);
				r.num("r", "r", rr);
			}
			predict = Box::new(move |t| m * t + b);
		}
		"quadreg" | "cubicreg" | "quartreg" => {
			let deg = match lower {
				"quadreg" => 2,
				"cubicreg" => 3,
				_ => 4,
			};
			let basis: Vec<Box<dyn Fn(f64) -> f64>> = (0..=deg)
				.rev()
				.map(|k| Box::new(move |t: f64| t.powi(k as i32)) as Box<dyn Fn(f64) -> f64>)
				.collect();
			let refs: Vec<&dyn Fn(f64) -> f64> = basis.iter().map(|b| b.as_ref()).collect();
			let Polynomial {
				coefficients: c,
				near,
				middle,
			} = polynomial(&pts, &refs).ok_or_else(fail)?;
			let names = ["a", "b", "c", "d", "e"];
			r = Report::new(match deg {
				2 => "Quadratic Regression",
				3 => "Cubic Regression",
				_ => "Quartic Regression",
			});
			let mut eq: Option<MathNode> = None;
			let mut template = String::new();
			for (k, coef) in c.iter().enumerate() {
				let p = deg - k;
				let term = match p {
					0 => var(*coef),
					1 => mul(var(*coef), x.clone()),
					_ => mul(var(*coef), pow(x.clone(), p as u64)),
				};
				eq = Some(match eq {
					None => term,
					Some(e) => add(e, term),
				});
				if !template.is_empty() {
					template.push('+');
				}
				template.push_str(&match p {
					0 => names[k].to_string(),
					1 => format!("{}*x", names[k]),
					_ => format!("{}*x^{p}", names[k]),
				});
			}
			r.equation(eq.unwrap_or(MathNode::int(0)), &template);
			for (k, coef) in c.iter().enumerate() {
				r.num(names[k], names[k], *coef);
			}
			predict = Box::new(move |t| near.iter().fold(0.0, |acc, k| acc * (t - middle) + k));
			let ys: Vec<(f64, f64)> = pts.iter().map(|p| (p.y, p.w)).collect();
			let my = mean(&ys);
			let sst: f64 = pts.iter().map(|p| p.w * (p.y - my).powi(2)).sum();
			let sse: f64 = pts.iter().map(|p| p.w * (p.y - predict(p.x)).powi(2)).sum();
			r.num("R\u{B2}", "R\u{B2}", 1.0 - sse / sst);
		}
		"expreg" | "lnreg" | "powerreg" => {
			let (lx, ly) = match lower {
				"expreg" => (false, true),
				"lnreg" => (true, false),
				_ => (true, true),
			};
			if !positive(&pts, lx, ly) {
				return Err(CasError::ti(260));
			}
			let t = transform(&|p| Point {
				x: if lx { p.x.ln() } else { p.x },
				y: if ly { p.y.ln() } else { p.y },
				w: p.w,
			});
			let c = least_squares(&t, &[&|_| 1.0, &|x| x]).ok_or_else(fail)?;
			let rr = correlation(&t);
			let (a, b) = match lower {
				"expreg" => (held(c[0].exp())?, c[1].exp()),
				"lnreg" => (c[0], c[1]),
				_ => (c[0].exp(), c[1]),
			};
			let (title, eq, template): (&'static str, MathNode, &str) = match lower {
				"expreg" => (
					"Exponential Regression",
					mul(var(a), MathNode::binary(BinaryOp::Pow, var(b), x.clone())),
					"a*b^x",
				),
				"lnreg" => (
					"Logarithmic Regression",
					add(var(a), mul(var(b), ln(x.clone()))),
					"a+b*ln(x)",
				),
				_ => (
					"Power Regression",
					mul(var(a), MathNode::binary(BinaryOp::Pow, x.clone(), var(b))),
					"a*x^b",
				),
			};
			r = Report::new(title);
			r.equation(eq, template);
			r.num("a", "a", a);
			r.num("b", "b", b);
			r.num("r\u{B2}", "r\u{B2}", rr * rr);
			r.num("r", "r", rr);
			let (c0, c1) = (c[0], c[1]);
			linearized = Some(Box::new(move |p: &Point| {
				let (tx, ty) = (if lx { p.x.ln() } else { p.x }, if ly { p.y.ln() } else { p.y });
				ty - (c0 + c1 * tx)
			}));
			predict = Box::new(move |t| match (lx, ly) {
				(false, true) => a * b.powf(t),
				(true, false) => a + b * t.ln(),
				_ => a * t.powf(b),
			});
		}
		"sinreg" => {
			let [a, b, c, d] = sin_fit(&pts, period).ok_or_else(fail)?;
			r = Report::new("Sinusoidal Regression");
			let inner = add(mul(var(b), x.clone()), var(c));
			r.equation(
				add(mul(var(a), MathNode::call("sin", vec![inner])), var(d)),
				"a*sin(b*x+c)+d",
			);
			for (name, v) in [("a", a), ("b", b), ("c", c), ("d", d)] {
				r.num(name, name, v);
			}
			predict = Box::new(move |t| a * (b * t + c).sin() + d);
		}
		"logistic" | "logisticd" => {
			let with_d = lower == "logisticd";
			let (first, p) = logistic_from_first(&pts, with_d).ok_or_else(fail)?;
			let (near, b, c, d) = (p[0], p[1], p[2], p.get(3).copied().unwrap_or(0.0));
			let e_to = |n| MathNode::binary(BinaryOp::Pow, MathNode::Constant(Constant::E), n);
			let bx = mul(var(b), x.clone());
			let (a, ln_a) = (near * (b * first).exp(), near.abs().ln() + b * first);
			// A steep curve over years has a=ℯ^802, past the range of a double: ℯ^(802-b*x) has a value at each year.
			let past = !a.is_normal();
			if past && !ln_a.is_finite() {
				return Err(CasError::ti(830));
			}
			let signed = |n| if near < 0.0 { MathNode::negate(n) } else { n };
			let decay = if past {
				signed(e_to(MathNode::binary(BinaryOp::Sub, var(ln_a), bx)))
			} else {
				mul(var(a), e_to(MathNode::negate(bx)))
			};
			let curve = MathNode::binary(BinaryOp::Div, var(c), add(MathNode::int(1), decay));
			let e = nspire_math::chars::EULER;
			if with_d {
				r = Report::new("Logistic Regression (d\u{2260}0)");
				r.equation(add(curve, var(d)), &format!("c/(1+a*{e}^(-b*x))+d"));
			} else {
				r = Report::new("Logistic Regression (d=0)");
				r.equation(curve, &format!("c/(1+a*{e}^(-b*x))"));
			}
			if past {
				// shortcut: `stat.a` is ℯ^802.4 and its value is Overflow, `stat.results` has it as a text; a number of
				// TI's range needs an own type.
				r.hidden("a", signed(e_to(var(ln_a))));
				let power = (ln_a / std::f64::consts::LN_10).floor();
				let digits = near.signum() * (ln_a - power * std::f64::consts::LN_10).exp();
				let text = format!("{digits:.5}{}{power}", nspire_math::chars::EE).replace('-', "\u{2212}");
				r.rows.push((Some("a".into()), None, MathNode::Str(text)));
			} else {
				r.num("a", "a", a);
			}
			for (name, v) in [("b", b), ("c", c), ("d", d)]
				.into_iter()
				.take(if with_d { 3 } else { 2 })
			{
				r.num(name, name, v);
			}
			predict = Box::new(move |t| c / (1.0 + near * (-b * (t - first)).exp()) + d);
		}
		_ => return Err(CasError::ti(410)),
	}
	let col = |f: &dyn Fn(&Point) -> f64| column(&rows, f);
	r.node("Resid", "Resid", residuals(&rows, predict.as_ref()));
	if let Some(t) = &linearized {
		r.node("ResidTrans", "ResidTrans", col(&|p| t(p)));
	}
	r.hidden("XReg", col(&|p| p.x));
	r.hidden("YReg", col(&|p| p.y));
	r.hidden("FreqReg", col(&|p| p.w));
	Ok(r)
}

/// Weighted sample statistics: (x̄, sx, n).
fn sample(host: &mut dyn Host, list: &MathNode, freq: Option<&MathNode>) -> Result<(f64, f64, f64), CasError> {
	let mut args = vec![list.clone()];
	if let Some(f) = freq {
		args.push(f.clone());
	}
	let (rows, _) = data(host, &args, false)?;
	let v: Vec<(f64, f64)> = rows.iter().flatten().map(|p| (p.x, p.w)).collect();
	let n: f64 = v.iter().map(|p| p.1).sum();
	in_domain(n >= 2.0)?;
	Ok((mean(&v), sample_sd(&v), n))
}

/// TI's `Domain error` where a test or an interval has no answer.
fn in_domain(holds: bool) -> Result<(), CasError> {
	if holds { Ok(()) } else { Err(CasError::ti(260)) }
}

/// The confidence level: 95 is 0.95.
fn confidence(level: f64) -> Result<f64, CasError> {
	let level = if level > 1.0 { level / 100.0 } else { level };
	in_domain(level > 0.0 && level < 1.0)?;
	Ok(level)
}

fn is_list(host: &mut dyn Host, n: &MathNode) -> bool {
	matches!(host.concrete(n), Ok(Value::List(_)))
}

/// P-value of a z or t statistic for the alternative `hyp` (<0, 0 two-sided, >0).
fn p_value(stat: f64, hyp: f64, cdf: &dyn Fn(f64) -> f64) -> f64 {
	// The upper tail is the lower one of −stat: 1−cdf would lose its digits.
	if hyp > 0.0 {
		cdf(-stat)
	} else if hyp < 0.0 {
		cdf(stat)
	} else {
		2.0 * cdf(-stat.abs())
	}
}

fn one_sample(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Report, CasError> {
	let opt = |host: &mut dyn Host, k: usize, def: f64| super::opt_num(host, args.get(k), def);
	match lower {
		"ztest" => {
			let mu0 = num_arg(host, args.first().ok_or_else(|| CasError::ti(930))?)?;
			let sigma = num_arg(host, args.get(1).ok_or_else(|| CasError::ti(930))?)?;
			let third = args.get(2).ok_or_else(|| CasError::ti(930))?;
			let (m, sx, n, hyp) = if is_list(host, third) {
				let (m, sx, n) = sample(host, third, args.get(3).filter(|a| **a != MathNode::Missing))?;
				(m, Some(sx), n, opt(host, 4, 0.0)?)
			} else {
				(num_arg(host, third)?, None, opt(host, 3, f64::NAN)?, opt(host, 4, 0.0)?)
			};
			in_domain(sigma > 0.0 && n >= 1.0)?;
			let z = (m - mu0) / (sigma / n.sqrt());
			let mut r = Report::new("z Test");
			alternative(&mut r, "\u{3BC}", "\u{3BC}0", hyp);
			r.num("z", "z", z);
			r.num("PVal", "PVal", p_value(z, hyp, &d::phi));
			r.num(XBAR, XBAR, m);
			if let Some(sx) = sx {
				r.num(&sx_label(), "sx", sx);
			}
			r.num("n", "n", n);
			r.shown("\u{3C3}", sigma);
			Ok(r)
		}
		"ttest" => {
			let mu0 = num_arg(host, args.first().ok_or_else(|| CasError::ti(930))?)?;
			let second = args.get(1).ok_or_else(|| CasError::ti(930))?;
			let (m, sx, n, hyp) = if is_list(host, second) {
				let (m, sx, n) = sample(host, second, args.get(2).filter(|a| **a != MathNode::Missing))?;
				(m, sx, n, opt(host, 3, 0.0)?)
			} else {
				(
					num_arg(host, second)?,
					opt(host, 2, f64::NAN)?,
					opt(host, 3, f64::NAN)?,
					opt(host, 4, 0.0)?,
				)
			};
			in_domain(sx >= 0.0 && n > 1.0)?;
			// Equal data have no t.
			if sx == 0.0 {
				return Err(CasError::ti(250));
			}
			d::check_freedom(n)?;
			let df = n - 1.0;
			let t = (m - mu0) / (sx / n.sqrt());
			let mut r = Report::new("t Test");
			alternative(&mut r, "\u{3BC}", "\u{3BC}0", hyp);
			r.num("t", "t", t);
			r.num("PVal", "PVal", p_value(t, hyp, &|x| d::t_cdf_at(x, df)));
			r.num("df", "df", df);
			r.num(XBAR, XBAR, m);
			r.num(&sx_label(), "sx", sx);
			r.num("n", "n", n);
			Ok(r)
		}
		"zinterval" => {
			let sigma = num_arg(host, args.first().ok_or_else(|| CasError::ti(930))?)?;
			let second = args.get(1).ok_or_else(|| CasError::ti(930))?;
			let (m, sx, n, c) = if is_list(host, second) {
				let (m, sx, n) = sample(host, second, args.get(2).filter(|a| **a != MathNode::Missing))?;
				(m, Some(sx), n, opt(host, 3, 0.95)?)
			} else {
				(
					num_arg(host, second)?,
					None,
					opt(host, 2, f64::NAN)?,
					opt(host, 3, 0.95)?,
				)
			};
			in_domain(sigma > 0.0 && n >= 1.0)?;
			let me = d::inv_phi(0.5 + confidence(c)? / 2.0) * sigma / n.sqrt();
			let mut r = Report::new("z Interval");
			r.num("CLower", "CLower", m - me);
			r.num("CUpper", "CUpper", m + me);
			r.num(XBAR, XBAR, m);
			r.num("ME", "ME", me);
			if let Some(sx) = sx {
				r.num(&sx_label(), "sx", sx);
			}
			r.num("n", "n", n);
			r.shown("\u{3C3}", sigma);
			Ok(r)
		}
		_ => {
			let first = args.first().ok_or_else(|| CasError::ti(930))?;
			let (m, sx, n, c) = if is_list(host, first) {
				let (m, sx, n) = sample(host, first, args.get(1).filter(|a| **a != MathNode::Missing))?;
				(m, sx, n, opt(host, 2, 0.95)?)
			} else {
				(
					num_arg(host, first)?,
					opt(host, 1, f64::NAN)?,
					opt(host, 2, f64::NAN)?,
					opt(host, 3, 0.95)?,
				)
			};
			in_domain(sx >= 0.0 && n > 1.0)?;
			d::check_freedom(n)?;
			let df = n - 1.0;
			let me = d::inv_t(0.5 + confidence(c)? / 2.0, df) * sx / n.sqrt();
			let mut r = Report::new("t Interval");
			r.num("CLower", "CLower", m - me);
			r.num("CUpper", "CUpper", m + me);
			r.num(XBAR, XBAR, m);
			r.num("ME", "ME", me);
			r.num("df", "df", df);
			r.num(&sx_label(), "sx", sx);
			r.num("n", "n", n);
			Ok(r)
		}
	}
}

fn two_sample(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Report, CasError> {
	let z = lower.starts_with('z');
	let interval = lower.contains("interval");
	let (s1, s2, rest) = if z {
		match args {
			[a, b, rest @ ..] => (num_arg(host, a)?, num_arg(host, b)?, rest),
			_ => return Err(CasError::ti(930)),
		}
	} else {
		(f64::NAN, f64::NAN, args)
	};
	let opt = |host: &mut dyn Host, k: usize, def: f64| super::opt_num(host, rest.get(k), def);
	let present = |k: usize| rest.get(k).filter(|a| **a != MathNode::Missing);
	let first = rest.first().ok_or_else(|| CasError::ti(930))?;
	let (m1, sx1, n1, m2, sx2, n2, k) = if is_list(host, first) {
		let second = rest.get(1).ok_or_else(|| CasError::ti(930))?;
		let (m1, sx1, n1) = sample(host, first, present(2))?;
		let (m2, sx2, n2) = sample(host, second, present(3))?;
		(m1, sx1, n1, m2, sx2, n2, 4)
	} else if z {
		let v: Vec<f64> = (0..4).map(|k| opt(host, k, f64::NAN)).collect::<Result<_, _>>()?;
		(v[0], f64::NAN, v[1], v[2], f64::NAN, v[3], 4)
	} else {
		let v: Vec<f64> = (0..6).map(|k| opt(host, k, f64::NAN)).collect::<Result<_, _>>()?;
		(v[0], v[1], v[2], v[3], v[4], v[5], 6)
	};
	let mut level_or_hyp = opt(host, k, if interval { 0.95 } else { 0.0 })?;
	if interval {
		level_or_hyp = confidence(level_or_hyp)?;
	}
	in_domain(if z {
		s1 > 0.0 && s2 > 0.0 && n1 >= 1.0 && n2 >= 1.0
	} else {
		sx1 >= 0.0 && sx2 >= 0.0 && n1 > 1.0 && n2 > 1.0
	})?;
	let pooled = opt(host, k + 1, 0.0)? == 1.0;
	let (se, df, sp) = if z {
		((s1 * s1 / n1 + s2 * s2 / n2).sqrt(), f64::NAN, f64::NAN)
	} else if pooled {
		let sp = (((n1 - 1.0) * sx1 * sx1 + (n2 - 1.0) * sx2 * sx2) / (n1 + n2 - 2.0)).sqrt();
		(sp * (1.0 / n1 + 1.0 / n2).sqrt(), n1 + n2 - 2.0, sp)
	} else {
		let (a, b) = (sx1 * sx1 / n1, sx2 * sx2 / n2);
		let df = (a + b).powi(2) / (a * a / (n1 - 1.0) + b * b / (n2 - 1.0));
		((a + b).sqrt(), df, f64::NAN)
	};
	let diff = m1 - m2;
	let mut r = Report::new(match lower {
		"ztest_2samp" => "2-Sample z Test",
		"ttest_2samp" => "2-Sample t Test",
		"zinterval_2samp" => "2-Sample z Interval",
		_ => "2-Sample t Interval",
	});
	if !z {
		d::check_freedom(df + 1.0)?;
	}
	if interval {
		let crit = if z {
			d::inv_phi(0.5 + level_or_hyp / 2.0)
		} else {
			d::inv_t(0.5 + level_or_hyp / 2.0, df)
		};
		let me = crit * se;
		r.num("CLower", "CLower", diff - me);
		r.num("CUpper", "CUpper", diff + me);
		r.num(&format!("{XBAR}Diff"), &format!("{XBAR}Diff"), diff);
		r.num("ME", "ME", me);
	} else {
		let stat = diff / se;
		let cdf: Box<dyn Fn(f64) -> f64> = if z {
			Box::new(d::phi)
		} else {
			Box::new(move |x| d::t_cdf_at(x, df))
		};
		alternative(&mut r, "\u{3BC}1", "\u{3BC}2", level_or_hyp);
		r.num(if z { "z" } else { "t" }, if z { "z" } else { "t" }, stat);
		r.num("PVal", "PVal", p_value(stat, level_or_hyp, cdf.as_ref()));
	}
	if !z {
		r.num("df", "df", df);
	}
	r.num(&format!("{XBAR}1"), &format!("{XBAR}1"), m1);
	r.num(&format!("{XBAR}2"), &format!("{XBAR}2"), m2);
	if !sx1.is_nan() {
		r.num("sx1", "sx1", sx1);
		r.num("sx2", "sx2", sx2);
	}
	if pooled {
		r.num("sp", "sp", sp);
	}
	r.num("n1", "n1", n1);
	r.num("n2", "n2", n2);
	if z {
		r.shown("\u{3C3}1", s1);
		r.shown("\u{3C3}2", s2);
	}
	Ok(r)
}

fn proportions(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Report, CasError> {
	let v: Vec<f64> = args.iter().map(|a| num_arg(host, a)).collect::<Result<_, _>>()?;
	let get = |k: usize, def: f64| v.get(k).copied().unwrap_or(def);
	let phat = PHAT;
	let mut r;
	let share = |x: f64, n: f64| in_domain(x.fract() == 0.0 && n >= 1.0 && (0.0..=n).contains(&x));
	match lower {
		"ztest_1prop" => {
			let (p0, x, n) = (get(0, f64::NAN), get(1, f64::NAN), get(2, f64::NAN));
			share(x, n)?;
			in_domain(p0 > 0.0 && p0 < 1.0)?;
			let p = x / n;
			let z = (p - p0) / (p0 * (1.0 - p0) / n).sqrt();
			r = Report::new("1-Prop z Test");
			alternative(&mut r, "prop", "p0", get(3, 0.0));
			r.num("z", "z", z);
			r.num("PVal", "PVal", p_value(z, get(3, 0.0), &d::phi));
			r.num(phat, "\u{F044}", p);
			r.num("n", "n", n);
		}
		"zinterval_1prop" => {
			let (x, n, c) = (get(0, f64::NAN), get(1, f64::NAN), get(2, 0.95));
			share(x, n)?;
			let p = x / n;
			let me = d::inv_phi(0.5 + confidence(c)? / 2.0) * (p * (1.0 - p) / n).sqrt();
			r = Report::new("1-Prop z Interval");
			r.num("CLower", "CLower", p - me);
			r.num("CUpper", "CUpper", p + me);
			r.num(phat, "\u{F044}", p);
			r.num("ME", "ME", me);
			r.num("n", "n", n);
		}
		_ => {
			let (x1, n1, x2, n2) = (get(0, f64::NAN), get(1, f64::NAN), get(2, f64::NAN), get(3, f64::NAN));
			share(x1, n1)?;
			share(x2, n2)?;
			let (p1, p2) = (x1 / n1, x2 / n2);
			if lower == "ztest_2prop" {
				let p = (x1 + x2) / (n1 + n2);
				let z = (p1 - p2) / (p * (1.0 - p) * (1.0 / n1 + 1.0 / n2)).sqrt();
				r = Report::new("2-Prop z Test");
				alternative(&mut r, "p1", "p2", get(4, 0.0));
				r.num("z", "z", z);
				r.num("PVal", "PVal", p_value(z, get(4, 0.0), &d::phi));
				r.num(&format!("{phat}1"), "\u{F044}1", p1);
				r.num(&format!("{phat}2"), "\u{F044}2", p2);
				r.num(phat, "\u{F044}", p);
			} else {
				let level = confidence(get(4, 0.95))?;
				let me = d::inv_phi(0.5 + level / 2.0) * (p1 * (1.0 - p1) / n1 + p2 * (1.0 - p2) / n2).sqrt();
				r = Report::new("2-Prop z Interval");
				r.num("CLower", "CLower", p1 - p2 - me);
				r.num("CUpper", "CUpper", p1 - p2 + me);
				r.num(&format!("{phat}Diff"), "\u{F044}Diff", p1 - p2);
				r.num("ME", "ME", me);
				r.num(&format!("{phat}1"), "\u{F044}1", p1);
				r.num(&format!("{phat}2"), "\u{F044}2", p2);
			}
			r.num("n1", "n1", n1);
			r.num("n2", "n2", n2);
		}
	}
	Ok(r)
}

fn chi2_gof(host: &mut dyn Host, args: &[MathNode]) -> Result<Report, CasError> {
	let [obs, exp, df] = args else {
		return Err(super::arity(args, 3));
	};
	let (o, e) = (super::num_list(host, obs)?, super::num_list(host, exp)?);
	if o.len() != e.len() {
		return Err(CasError::ti(240));
	}
	in_domain(e.iter().all(|e| *e > 0.0))?;
	let df = num_arg(host, df)?;
	in_domain(df > 0.0 && df.fract() == 0.0)?;
	d::check_freedom(df)?;
	let comp: Vec<f64> = o.iter().zip(&e).map(|(o, e)| (o - e).powi(2) / e).collect();
	let chi: f64 = comp.iter().sum();
	let mut r = Report::new("\u{3C7}\u{B2} GOF");
	r.num("\u{3C7}\u{B2}", "\u{3C7}\u{B2}", chi);
	r.num("PVal", "PVal", d::chi2_upper(chi, df));
	r.num("df", "df", df);
	r.node("CompList", "CompList", floats(comp));
	Ok(r)
}

fn chi2_two_way(host: &mut dyn Host, args: &[MathNode]) -> Result<Report, CasError> {
	let [m] = args else { return Err(super::arity(args, 1)) };
	let Value::Matrix(rows) = host.concrete(m)? else {
		return Err(CasError::ti(100));
	};
	let o: Vec<Vec<f64>> = rows
		.iter()
		.map(|r| super::values_to_f64(&Value::List(r.clone())))
		.collect::<Result<_, _>>()?;
	let (nr, nc) = (o.len(), o.first().map_or(0, Vec::len));
	if nr < 2 || nc < 2 {
		return Err(CasError::ti(230));
	}
	let total: f64 = o.iter().flatten().sum();
	let row_sum: Vec<f64> = o.iter().map(|r| r.iter().sum()).collect();
	let col_sum: Vec<f64> = (0..nc).map(|j| o.iter().map(|r| r[j]).sum()).collect();
	in_domain(row_sum.iter().chain(&col_sum).all(|s| *s > 0.0))?;
	let exp: Vec<Vec<f64>> = (0..nr)
		.map(|i| (0..nc).map(|j| row_sum[i] * col_sum[j] / total).collect())
		.collect();
	let comp: Vec<Vec<f64>> = (0..nr)
		.map(|i| (0..nc).map(|j| (o[i][j] - exp[i][j]).powi(2) / exp[i][j]).collect())
		.collect();
	let chi: f64 = comp.iter().flatten().sum();
	let df = ((nr - 1) * (nc - 1)) as f64;
	let matrix =
		|m: Vec<Vec<f64>>| MathNode::Matrix(m.into_iter().map(|r| r.into_iter().map(float).collect()).collect());
	let mut r = Report::new("\u{3C7}\u{B2} 2-way Test");
	r.num("\u{3C7}\u{B2}", "\u{3C7}\u{B2}", chi);
	r.num("PVal", "PVal", d::chi2_upper(chi, df));
	r.num("df", "df", df);
	r.node("ExpMatrix", "ExpMatrix", matrix(exp));
	r.node("CompMatrix", "CompMatrix", matrix(comp));
	Ok(r)
}

/// `LinRegtTest` (t test on the slope of `a+b·x`) and `LinRegtIntervals` (interval for the slope, or for the mean
/// response at Xval with a prediction interval).
fn linear_t(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Report, CasError> {
	let (rows, _) = data(host, &args[..args.len().min(3)], true)?;
	let pts: Vec<Point> = rows.iter().flatten().copied().collect();
	let n: f64 = pts.iter().map(|p| p.w).sum();
	let df = n - 2.0;
	if df <= 0.0 {
		return Err(CasError::ti(235));
	}
	enough(lower, &pts)?;
	let c = least_squares(&pts, &[&|_| 1.0, &|x| x]).ok_or_else(|| CasError::ti(40))?;
	let (a, b) = (c[0], c[1]);
	let mx = mean(&pts.iter().map(|p| (p.x, p.w)).collect::<Vec<_>>());
	let sxx: f64 = pts.iter().map(|p| p.w * (p.x - mx).powi(2)).sum();
	let s = (pts.iter().map(|p| p.w * (p.y - a - b * p.x).powi(2)).sum::<f64>() / df).sqrt();
	let se_slope = s / sxx.sqrt();
	let opt = |host: &mut dyn Host, k: usize, def: f64| super::opt_num(host, args.get(k), def);
	let fitted = MathNode::binary(
		BinaryOp::Add,
		float(a),
		MathNode::binary(BinaryOp::Mul, float(b), MathNode::sym("x")),
	);
	let mut xval = None;
	let mut r;
	if lower == "linregttest" {
		let hyp = opt(host, 3, 0.0)?;
		let t = if b == 0.0 { 0.0 } else { b / se_slope };
		r = Report::new("Linear Reg t Test");
		alternative(&mut r, "\u{3B2} & \u{3C1}", "0", hyp);
		r.equation(fitted, "a+b*x");
		r.num("t", "t", t);
		r.num("PVal", "PVal", p_value(t, hyp, &|x| d::t_cdf_at(x, df)));
		r.num("df", "df", df);
		r.num("a", "a", a);
		r.num("b", "b", b);
		r.num("s", "s", s);
		r.num("SESlope", "SESlope", se_slope);
	} else if opt(host, 3, 0.0)? != 0.0 {
		let x0 = num_arg(host, args.get(4).ok_or_else(|| CasError::ti(930))?)?;
		let crit = d::inv_t(0.5 + confidence(opt(host, 5, 0.95)?)? / 2.0, df);
		let y0 = a + b * x0;
		let lever = 1.0 / n + (x0 - mx).powi(2) / sxx;
		let (se, se_pred) = (s * lever.sqrt(), s * (1.0 + lever).sqrt());
		r = Report::new("Linear Reg t Interval");
		r.equation(fitted, "a+b*x");
		r.num(YHAT, YHAT, y0);
		r.num("df", "df", df);
		r.num("CLower", "CLower", y0 - crit * se);
		r.num("CUpper", "CUpper", y0 + crit * se);
		r.num("ME", "ME", crit * se);
		r.num("SE", "SE", se);
		r.num("LowerPred", "LowerPred", y0 - crit * se_pred);
		r.num("UpperPred", "UpperPred", y0 + crit * se_pred);
		r.num("MEPred", "MEPred", crit * se_pred);
		r.num("SEPred", "SEPred", se_pred);
		r.num("a", "a", a);
		r.num("b", "b", b);
		xval = Some(x0);
	} else {
		let me = d::inv_t(0.5 + confidence(opt(host, 4, 0.95)?)? / 2.0, df) * se_slope;
		r = Report::new("Linear Reg t Interval");
		r.equation(fitted, "a+b*x");
		r.num("CLower", "CLower", b - me);
		r.num("CUpper", "CUpper", b + me);
		r.num("b", "b", b);
		r.num("ME", "ME", me);
		r.num("df", "df", df);
		r.num("s", "s", s);
		r.num("SESlope", "SESlope", se_slope);
		r.num("a", "a", a);
	}
	let rr = correlation(&pts);
	r.num("r\u{B2}", "r\u{B2}", rr * rr);
	r.num("r", "r", rr);
	r.node("Resid", "Resid", residuals(&rows, &|t| a + b * t));
	if let Some(x0) = xval {
		r.num("xval", "xval", x0);
	}
	Ok(r)
}

/// `MultReg`, `MultRegTests`, `MultRegIntervals`: least squares of Y on X1…Xk with a constant term. A row with a
/// void in any list is left out.
fn multiple(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Report, CasError> {
	// MultRegIntervals ends with XValList[, CLevel].
	let (lists, x0, level) = if lower == "multregintervals" {
		let level_given = args.last().is_some_and(|a| !is_list(host, a));
		match (args, level_given) {
			([lists @ .., x0, c], true) => (lists, Some(x0), num_arg(host, c)?),
			([lists @ .., x0], false) => (lists, Some(x0), 0.95),
			_ => return Err(CasError::ti(930)),
		}
	} else {
		(args, None, 0.95)
	};
	if lists.len() < 2 {
		return Err(CasError::ti(930));
	}
	let cols: Vec<Vec<f64>> = lists
		.iter()
		.map(|l| super::num_list(host, l))
		.collect::<Result<_, _>>()?;
	let len = cols[0].len();
	if cols.iter().any(|c| c.len() != len) {
		return Err(CasError::ti(240));
	}
	let p = cols.len();
	let used: Vec<bool> = (0..len).map(|i| cols.iter().all(|c| !c[i].is_nan())).collect();
	let kept: Vec<usize> = (0..len).filter(|&i| used[i]).collect();
	let design: Vec<Vec<f64>> = kept
		.iter()
		.map(|&i| std::iter::once(1.0).chain(cols[1..].iter().map(|c| c[i])).collect())
		.collect();
	let y: Vec<f64> = kept.iter().map(|&i| cols[0][i]).collect();
	if y.len() <= p {
		return Err(CasError::ti(235));
	}
	let aug = normal_equations(design.iter().zip(&y).map(|(row, yi)| (1.0, row.clone(), *yi)));
	let singular = || CasError::ti(40);
	let cov = invert(&aug).ok_or_else(singular)?;
	let b = solve_wide(aug).ok_or_else(singular)?;
	let dot = |u: &[f64], v: &[f64]| u.iter().zip(v).map(|(a, b)| a * b).sum::<f64>();
	let quad = |v: &[f64]| dot(v, &cov.iter().map(|row| dot(row, v)).collect::<Vec<_>>());
	let fit: Vec<f64> = design.iter().map(|row| dot(row, &b)).collect();
	let scale = y.iter().map(|v| v.abs()).fold(0.0, f64::max);
	let resid: Vec<f64> = y
		.iter()
		.zip(&fit)
		.map(|(y, f)| if (y - f).abs() < 1e-12 * scale { 0.0 } else { y - f })
		.collect();
	let n = y.len() as f64;
	let my = y.iter().sum::<f64>() / n;
	let sst: f64 = y.iter().map(|v| (v - my).powi(2)).sum();
	let sse: f64 = resid.iter().map(|e| e * e).sum();
	let df_error = n - p as f64;
	let mse = sse / df_error;
	let s = mse.sqrt();
	let r2 = 1.0 - sse / sst;
	// Per-row lists keep a void where a row was left out.
	let per_row = |v: &[f64]| {
		let mut it = v.iter();
		floats(
			used.iter()
				.map(|&u| if u { *it.next().unwrap_or(&f64::NAN) } else { f64::NAN })
				.collect(),
		)
	};
	let names: Vec<String> = (1..p).map(|j| format!("x{j}")).collect();
	let fitted = names.iter().zip(&b[1..]).fold(float(b[0]), |acc, (x, c)| {
		MathNode::binary(
			BinaryOp::Add,
			acc,
			MathNode::binary(BinaryOp::Mul, float(*c), MathNode::sym(x)),
		)
	});
	let template = "b0+b1*x1+b2*x2+...";
	let mut r;
	match lower {
		"multreg" => {
			r = Report::new("Multiple Linear Regression");
			r.equation(fitted, template);
			for (j, c) in b.iter().enumerate() {
				r.num(&format!("b{j}"), &format!("b{j}"), *c);
			}
			r.node(&format!("{YHAT}List"), &format!("{YHAT}List"), per_row(&fit));
			r.node("Resid", "Resid", per_row(&resid));
			r.num("R\u{B2}", "R\u{B2}", r2);
		}
		"multregtests" => {
			let df_reg = (p - 1) as f64;
			let ss_reg = sst - sse;
			let f = (ss_reg / df_reg) / mse;
			let se: Vec<f64> = (0..p).map(|j| s * cov[j][j].sqrt()).collect();
			let t: Vec<f64> = b.iter().zip(&se).map(|(b, se)| b / se).collect();
			let lever: Vec<f64> = design.iter().map(|row| quad(row)).collect();
			let dw = resid.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f64>() / sse;
			r = Report::new("Multiple Reg Test");
			r.equation(fitted, template);
			r.num(F, F, f);
			r.num("PVal", "PVal", d::f_upper(f, df_reg, df_error));
			r.num("R\u{B2}", "R\u{B2}", r2);
			r.num("adjR\u{B2}", "adjR\u{B2}", 1.0 - (1.0 - r2) * (n - 1.0) / df_error);
			r.num("s", "s", s);
			r.num("DW", "DW", dw);
			r.num("dfReg", "dfReg", df_reg);
			r.num("SSReg", "SSReg", ss_reg);
			r.num("MSReg", "MSReg", ss_reg / df_reg);
			r.num("dfError", "dfError", df_error);
			r.num("SSError", "SSError", sse);
			r.num("MSError", "MSError", mse);
			r.node("bList", "bList", floats(b.clone()));
			r.node("tList", "tList", floats(t.clone()));
			let pv = t.iter().map(|t| 2.0 * d::t_cdf_at(-t.abs(), df_error)).collect();
			r.node("PList", "PList", floats(pv));
			r.node("SEList", "SEList", floats(se));
			r.node(&format!("{YHAT}List"), &format!("{YHAT}List"), per_row(&fit));
			r.node("Resid", "Resid", per_row(&resid));
			let sresid: Vec<f64> = resid
				.iter()
				.zip(&lever)
				.map(|(e, h)| e / (s * (1.0 - h).sqrt()))
				.collect();
			let cook: Vec<f64> = resid
				.iter()
				.zip(&lever)
				.map(|(e, h)| e * e * h / (p as f64 * mse * (1.0 - h).powi(2)))
				.collect();
			r.node("sResid", "sResid", per_row(&sresid));
			r.node("CookDist", "CookDist", per_row(&cook));
			r.node("Leverage", "Leverage", per_row(&lever));
		}
		_ => {
			let xv = super::num_list(host, x0.ok_or_else(|| CasError::ti(930))?)?;
			if xv.len() != p - 1 {
				return Err(CasError::ti(240));
			}
			let point: Vec<f64> = std::iter::once(1.0).chain(xv).collect();
			let y0 = dot(&point, &b);
			let lever = quad(&point);
			let (se, se_pred) = (s * lever.sqrt(), s * (1.0 + lever).sqrt());
			let crit = d::inv_t(0.5 + confidence(level)? / 2.0, df_error);
			r = Report::new("Multiple Reg Intervals");
			r.equation(fitted, template);
			r.num(YHAT, YHAT, y0);
			r.num("dfError", "dfError", df_error);
			r.num("CLower", "CLower", y0 - crit * se);
			r.num("CUpper", "CUpper", y0 + crit * se);
			r.num("ME", "ME", crit * se);
			r.num("SE", "SE", se);
			r.num("LowerPred", "LowerPred", y0 - crit * se_pred);
			r.num("UpperPred", "UpperPred", y0 + crit * se_pred);
			r.num("MEPred", "MEPred", crit * se_pred);
			r.num("SEPred", "SEPred", se_pred);
			r.node("bList", "bList", floats(b.clone()));
			r.node("Resid", "Resid", per_row(&resid));
		}
	}
	r.params = names;
	Ok(r)
}

/// The lists of an ANOVA command and its trailing number (`Flag`, `levRow`), 0 when there is none.
fn lists_and_flag<'a>(host: &mut dyn Host, args: &'a [MathNode]) -> Result<(&'a [MathNode], f64), CasError> {
	let (lists, flag) = match args.split_last() {
		Some((last, rest)) if !is_list(host, last) => (rest, num_arg(host, last)?),
		_ => (args, 0.0),
	};
	if lists.len() < 2 {
		return Err(CasError::ti(930));
	}
	Ok((lists, flag))
}

/// `ANOVA`: one-way analysis of variance of 2 to 20 samples (Flag 1: each list is {n, x̄, sx}), with a 95 %
/// interval for each mean from the pooled standard deviation.
fn anova(host: &mut dyn Host, args: &[MathNode]) -> Result<Report, CasError> {
	if !is_list(host, args.first().ok_or_else(|| CasError::ti(930))?) {
		return Err(CasError::ti(90));
	}
	let (lists, flag) = lists_and_flag(host, args)?;
	// (n, mean, sum of squares about the mean) per sample.
	let groups: Vec<(f64, f64, f64)> = lists
		.iter()
		.map(|l| {
			let v = super::num_list(host, l)?;
			if flag == 1.0 {
				let [n, m, sx] = v[..] else {
					return Err(CasError::ti(40));
				};
				return Ok((n, m, sx * sx * (n - 1.0)));
			}
			let v: Vec<f64> = v.into_iter().filter(|x| !x.is_nan()).collect();
			let n = v.len() as f64;
			let m = v.iter().sum::<f64>() / n;
			Ok((n, m, v.iter().map(|x| (x - m).powi(2)).sum()))
		})
		.collect::<Result<_, _>>()?;
	let total: f64 = groups.iter().map(|g| g.0).sum();
	let grand = groups.iter().map(|g| g.0 * g.1).sum::<f64>() / total;
	let ss: f64 = groups.iter().map(|g| g.0 * (g.1 - grand).powi(2)).sum();
	let sse: f64 = groups.iter().map(|g| g.2).sum();
	let df = groups.len() as f64 - 1.0;
	let df_error = total - groups.len() as f64;
	if df_error <= 0.0 {
		return Err(CasError::ti(235));
	}
	in_domain(sse > 0.0)?;
	let mse = sse / df_error;
	let f = ss / df / mse;
	let sp = mse.sqrt();
	let crit = d::inv_t(0.975, df_error);
	let mut r = Report::new("ANOVA");
	r.num(F, F, f);
	r.num("PVal", "PVal", d::f_upper(f, df, df_error));
	r.num("df", "df", df);
	r.num("SS", "SS", ss);
	r.num("MS", "MS", ss / df);
	r.num("dfError", "dfError", df_error);
	r.num("SSError", "SSError", sse);
	r.num("MSError", "MSError", mse);
	r.num("sp", "sp", sp);
	let me = |g: &(f64, f64, f64)| crit * sp / g.0.sqrt();
	r.node(
		"CLowerList",
		"CLowerList",
		floats(groups.iter().map(|g| g.1 - me(g)).collect()),
	);
	r.node(
		"CUpperList",
		"CUpperList",
		floats(groups.iter().map(|g| g.1 + me(g)).collect()),
	);
	r.node(
		&format!("{XBAR}List"),
		&format!("{XBAR}List"),
		floats(groups.iter().map(|g| g.1).collect()),
	);
	Ok(r)
}

/// `ANOVA2way`: two-way analysis of variance, one list per level of the column factor. levRow 0 is a block design
/// (each row a block); levRow L splits every list into L row levels of equal replicates.
fn anova_two_way(host: &mut dyn Host, args: &[MathNode]) -> Result<Report, CasError> {
	let (lists, lev) = lists_and_flag(host, args)?;
	let cols: Vec<Vec<f64>> = lists
		.iter()
		.map(|l| super::num_list(host, l))
		.collect::<Result<_, _>>()?;
	let len = cols[0].len();
	if cols.iter().any(|c| c.len() != len) {
		return Err(CasError::ti(240));
	}
	let k = cols.len() as f64;
	let mean_of = |v: &mut dyn Iterator<Item = f64>| {
		let (s, n) = v.fold((0.0, 0.0), |(s, n), x| (s + x, n + 1.0));
		s / n
	};
	let grand = mean_of(&mut cols.iter().flatten().copied());
	let sst: f64 = cols.iter().flatten().map(|x| (x - grand).powi(2)).sum();
	let col_means: Vec<f64> = cols.iter().map(|c| mean_of(&mut c.iter().copied())).collect();
	let ss_col = len as f64 * col_means.iter().map(|m| (m - grand).powi(2)).sum::<f64>();
	let df_col = k - 1.0;
	let mut r = Report::new("ANOVA 2-Way");
	let effect = |r: &mut Report, suffix: &str, ss: f64, df: f64, mse: f64, df_error: f64, var_f: &str| {
		let f = ss / df / mse;
		r.num(var_f, var_f, f);
		r.num(
			&format!("PVal{suffix}"),
			&format!("PVal{suffix}"),
			d::f_upper(f, df, df_error),
		);
		r.num(&format!("df{suffix}"), &format!("df{suffix}"), df);
		r.num(&format!("SS{suffix}"), &format!("SS{suffix}"), ss);
		r.num(&format!("MS{suffix}"), &format!("MS{suffix}"), ss / df);
	};
	let (sse, df_error) = if lev == 0.0 {
		let rows = len as f64;
		let row_means: Vec<f64> = (0..len).map(|i| mean_of(&mut cols.iter().map(|c| c[i]))).collect();
		let ss_block = k * row_means.iter().map(|m| (m - grand).powi(2)).sum::<f64>();
		let df_block = rows - 1.0;
		let (sse, df_error) = (sst - ss_col - ss_block, df_col * df_block);
		let mse = sse / df_error;
		effect(&mut r, "", ss_col, df_col, mse, df_error, F);
		effect(&mut r, "Block", ss_block, df_block, mse, df_error, &format!("{F}Block"));
		(sse, df_error)
	} else {
		let levels = lev as usize;
		if lev.fract() != 0.0 || levels < 2 || !len.is_multiple_of(levels) || len / levels < 2 {
			return Err(CasError::ti(40));
		}
		let reps = len / levels;
		let cell = |j: usize, i: usize| mean_of(&mut cols[j][i * reps..(i + 1) * reps].iter().copied());
		let row_means: Vec<f64> = (0..levels)
			.map(|i| mean_of(&mut cols.iter().flat_map(|c| c[i * reps..(i + 1) * reps].iter().copied())))
			.collect();
		let ss_row = k * reps as f64 * row_means.iter().map(|m| (m - grand).powi(2)).sum::<f64>();
		let ss_cells = reps as f64
			* (0..cols.len())
				.flat_map(|j| (0..levels).map(move |i| (j, i)))
				.map(|(j, i)| (cell(j, i) - grand).powi(2))
				.sum::<f64>();
		let df_row = levels as f64 - 1.0;
		let (sse, df_error) = (sst - ss_cells, k * levels as f64 * (reps as f64 - 1.0));
		let mse = sse / df_error;
		effect(&mut r, "Col", ss_col, df_col, mse, df_error, &format!("{F}Col"));
		effect(&mut r, "Row", ss_row, df_row, mse, df_error, &format!("{F}Row"));
		let ss_int = ss_cells - ss_col - ss_row;
		effect(
			&mut r,
			"Interact",
			ss_int,
			df_col * df_row,
			mse,
			df_error,
			&format!("{F}Interact"),
		);
		(sse, df_error)
	};
	r.num("dfError", "dfError", df_error);
	r.num("SSError", "SSError", sse);
	r.num("MSError", "MSError", sse / df_error);
	r.num("s", "s", (sse / df_error).sqrt());
	Ok(r)
}

/// `FTest_2Samp`: F test of two variances from data lists (with frequencies) or from sx1, n1, sx2, n2.
fn f_test(host: &mut dyn Host, args: &[MathNode]) -> Result<Report, CasError> {
	let first = args.first().ok_or_else(|| CasError::ti(930))?;
	let present = |k: usize| args.get(k).filter(|a| **a != MathNode::Missing);
	let (means, sx1, n1, sx2, n2, hyp) = if is_list(host, first) {
		let second = args.get(1).ok_or_else(|| CasError::ti(930))?;
		let (m1, sx1, n1) = sample(host, first, present(2))?;
		let (m2, sx2, n2) = sample(host, second, present(3))?;
		(
			Some((m1, m2)),
			sx1,
			n1,
			sx2,
			n2,
			super::opt_num(host, args.get(4), 0.0)?,
		)
	} else {
		let v: Vec<f64> = (0..5)
			.map(|k| super::opt_num(host, args.get(k), if k == 4 { 0.0 } else { f64::NAN }))
			.collect::<Result<_, _>>()?;
		(None, v[0], v[1], v[2], v[3], v[4])
	};
	in_domain(sx1 > 0.0 && sx2 > 0.0 && n1 > 1.0 && n2 > 1.0)?;
	let (d1, d2) = (n1 - 1.0, n2 - 1.0);
	d::check_freedom(d1 + d2)?;
	let f = (sx1 * sx1) / (sx2 * sx2);
	let (below, above) = (d::f_cdf_at(f, d1, d2), d::f_upper(f, d1, d2));
	let pval = if hyp > 0.0 {
		above
	} else if hyp < 0.0 {
		below
	} else {
		2.0 * below.min(above)
	};
	let mut r = Report::new("2-Sample \u{F021} Test");
	alternative(&mut r, "\u{3C3}1", "\u{3C3}2", hyp);
	r.num(F, F, f);
	r.num("PVal", "PVal", pval);
	r.num("dfNumer", "dfNumer", d1);
	r.num("dfDenom", "dfDenom", d2);
	r.num("sx1", "sx1", sx1);
	r.num("sx2", "sx2", sx2);
	if let Some((m1, m2)) = means {
		r.num(&format!("{XBAR}1"), &format!("{XBAR}1"), m1);
		r.num(&format!("{XBAR}2"), &format!("{XBAR}2"), m2);
	}
	r.num("n1", "n1", n1);
	r.num("n2", "n2", n2);
	Ok(r)
}

/// `corrMat(list1, list2, …)`: the matrix of correlation coefficients of every pair of lists.
pub(crate) fn corr_mat(host: &mut dyn Host, args: &[MathNode]) -> Result<MathNode, CasError> {
	if args.len() < 2 {
		return Err(CasError::ti(930));
	}
	let cols: Vec<Vec<f64>> = args
		.iter()
		.map(|l| super::num_list(host, l))
		.collect::<Result<_, _>>()?;
	if cols.iter().any(|c| c.len() != cols[0].len()) {
		return Err(CasError::ti(240));
	}
	let pair = |a: &[f64], b: &[f64]| -> f64 {
		let pts: Vec<Point> = a.iter().zip(b).map(|(&x, &y)| Point { x, y, w: 1.0 }).collect();
		correlation(&pts)
	};
	Ok(MathNode::Matrix(
		cols.iter()
			.map(|a| cols.iter().map(|b| float(pair(a, b))).collect())
			.collect(),
	))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn pts(x: &[f64], y: &[f64]) -> Vec<Point> {
		x.iter().zip(y).map(|(&x, &y)| Point { x, y, w: 1.0 }).collect()
	}

	#[test]
	fn quartiles_follow_ti() {
		let v: Vec<(f64, f64)> = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0].iter().map(|&x| (x, 1.0)).collect();
		assert_eq!(quartiles(&v), (1.0, 2.0, 4.0, 6.0, 7.0));
		let v: Vec<(f64, f64)> = [1.0, 2.0, 3.0, 4.0].iter().map(|&x| (x, 1.0)).collect();
		assert_eq!(quartiles(&v), (1.0, 1.5, 2.5, 3.5, 4.0));
		assert_eq!(quartiles(&[(5.0, 3.0)]), (5.0, 5.0, 5.0, 5.0, 5.0));
	}

	/// The old way: every value copied as often as its frequency.
	fn expanded(values: &[(f64, f64)]) -> Vec<f64> {
		let mut v: Vec<f64> = Vec::new();
		for &(x, w) in values {
			v.extend(std::iter::repeat_n(x, w.round().max(0.0) as usize));
		}
		v
	}

	#[test]
	fn frequencies_count_without_copies() {
		// Small frequencies, a fractional and a negative one: as many copies would give.
		let sets: [&[(f64, f64)]; 4] = [
			&[(3.0, 2.0), (1.0, 3.0), (7.0, 1.0), (2.0, 4.0)],
			&[(1.0, 2.4), (5.0, 0.6), (9.0, 1.5), (4.0, -2.0)],
			&[(2.0, 1.0), (8.0, 0.0), (6.0, 5.0)],
			&[(4.0, 1.0), (4.0, 2.0), (-1.0, 3.0), (10.0, 2.0)],
		];
		for values in sets {
			let mut copies: Vec<(f64, f64)> = expanded(values).into_iter().map(|x| (x, 1.0)).collect();
			copies.sort_by(|a, b| a.0.total_cmp(&b.0));
			assert_eq!(quartiles(values), quartiles(&copies), "{values:?}");
			let points: Vec<Point> = values.iter().map(|&(x, w)| Point { x, y: x * x - w, w }).collect();
			let mut one_each = Vec::new();
			for p in &points {
				for _ in 0..p.w.floor().max(0.0) as usize {
					one_each.push(Point { w: 1.0, ..*p });
				}
			}
			assert_eq!(med_med(&points), med_med(&one_each), "{values:?}");
		}
		// Frequencies of 1E12 and 1E20 need no memory (OneVar {1,2},{1E12,1} used to ask for 8 TB).
		assert_eq!(quartiles(&[(1.0, 1e12), (2.0, 1.0)]), (1.0, 1.0, 1.0, 1.0, 2.0));
		assert_eq!(quartiles(&[(1.0, 1.0), (2.0, 1e20)]), (1.0, 2.0, 2.0, 2.0, 2.0));
		assert_eq!(quartiles(&[(1.0, f64::INFINITY), (3.0, 1.0)]).0, 1.0);
		let line = med_med(&[
			Point {
				x: 1.0,
				y: 2.0,
				w: 1e20,
			},
			Point {
				x: 2.0,
				y: 4.0,
				w: 1e20,
			},
			Point {
				x: 3.0,
				y: 6.0,
				w: 1e20,
			},
		]);
		assert_eq!(line, Some((2.0, 0.0)));
	}

	#[test]
	fn linear_regression_matches_the_guide() {
		// The guide's stat.results example: xlist {1,…,5}, ylist {4,8,11,14,17}.
		let p = pts(&[1.0, 2.0, 3.0, 4.0, 5.0], &[4.0, 8.0, 11.0, 14.0, 17.0]);
		let c = least_squares(&p, &[&|x| x, &|_| 1.0]).expect("fit");
		assert!((c[0] - 3.2).abs() < 1e-12 && (c[1] - 1.2).abs() < 1e-12);
		let r = correlation(&p);
		assert!((r - 0.998_053).abs() < 1e-6);
		assert!((r * r - 0.996_109).abs() < 1e-6);
	}

	/// TI's own lines. Each has the same x on a border between two groups, or on none.
	#[test]
	fn points_with_the_same_x_stay_in_one_group() {
		let y = [3.0, 1.0, 6.0, 5.0, 9.0, 14.0, 10.0, 17.0, 30.0];
		let one = [1.0; 9];
		let apart = [1.0, 2.0, 4.0, 5.0, 7.0, 8.0, 11.0, 12.0, 15.0];
		for (x, w, line) in [
			(apart, one, (1.4, -0.133_333_333_333_33)),
			(
				[1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 5.0, 5.0, 6.0],
				one,
				(4.666_666_666_666_7, -5.888_888_888_888_9),
			),
			(
				[1.0, 2.0, 3.0, 3.0, 3.0, 4.0, 5.0, 5.0, 6.0],
				one,
				(4.285_714_285_714_3, -4.738_095_238_095_2),
			),
			([1.0, 2.0, 3.0, 3.0, 4.0, 4.0, 5.0, 5.0, 6.0], one, (5.2, -9.1)),
			(
				apart,
				[5.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
				(1.190_476_190_476_2, 1.253_968_253_968_3),
			),
			(
				apart,
				[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 5.0],
				(2.166_666_666_666_7, -4.527_777_777_777_8),
			),
			(
				apart,
				[1.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
				(1.4, -0.133_333_333_333_33),
			),
		] {
			let points: Vec<Point> = (0..9)
				.map(|k| Point {
					x: x[k],
					y: y[k],
					w: w[k],
				})
				.collect();
			let (m, b) = med_med(&points).expect("line");
			assert!(
				(m - line.0).abs() < 1e-12 && (b - line.1).abs() < 1e-12,
				"{x:?} {w:?}: {m} {b}"
			);
		}
		for x in [
			&[1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 3.0][..],
			&[1.0, 1.0, 2.0],
			&[1.0, 2.0, 2.0],
		] {
			assert_eq!(med_med(&pts(x, &y[..x.len()])), None, "{x:?}");
		}
	}

	#[test]
	fn polynomial_and_median_median() {
		let x = [0.0, 1.0, 2.0, 3.0, 4.0];
		let y: Vec<f64> = x.iter().map(|t| 2.0 * t * t - 3.0 * t + 1.0).collect();
		let c = least_squares(&pts(&x, &y), &[&|t| t * t, &|t| t, &|_| 1.0]).expect("fit");
		assert!((c[0] - 2.0).abs() < 1e-9 && (c[1] + 3.0).abs() < 1e-9 && (c[2] - 1.0).abs() < 1e-9);
		let (m, b) = med_med(&pts(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &[2.0, 4.0, 6.0, 8.0, 10.0, 12.0])).expect("line");
		assert!((m - 2.0).abs() < 1e-12 && b.abs() < 1e-12);
	}

	#[test]
	fn inverse_and_fits_with_a_given_period() {
		let wide = |m: [[f64; 2]; 2]| m.map(|r| r.map(|v| Wide(v, 0.0)).to_vec());
		let inv = invert(&wide([[2.0, 1.0], [1.0, 1.0]])).expect("regular");
		assert_eq!(inv, vec![vec![1.0, -1.0], vec![-1.0, 2.0]]);
		assert!(invert(&wide([[1.0, 2.0], [2.0, 4.0]])).is_none());
		// Unequally spaced x with Period 12: y = −3·sin(x·π/6+2)−2 is 3·sin(x·π/6+2−π)−2 with a > 0.
		let x = [0.0, 1.0, 2.5, 4.0, 7.0, 8.5, 11.0];
		let y: Vec<f64> = x
			.iter()
			.map(|t| -3.0 * (t * std::f64::consts::PI / 6.0 + 2.0).sin() - 2.0)
			.collect();
		let [a, b, c, d] = sin_fit(&pts(&x, &y), Some(12.0)).expect("fit");
		assert!((a - 3.0).abs() < 1e-9 && (b - std::f64::consts::PI / 6.0).abs() < 1e-9);
		assert!((c - (2.0 - std::f64::consts::PI)).abs() < 1e-9 && (d + 2.0).abs() < 1e-9);
	}
}
