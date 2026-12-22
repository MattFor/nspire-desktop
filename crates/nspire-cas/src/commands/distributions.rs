//! Probability distributions (reference guide: `normPdf` … `geomCdf`), in double precision.
//!
//! The special functions are the classical ones: Lanczos log-gamma, the regularized incomplete gamma function by
//! series and continued fraction, the regularized incomplete beta function by Lentz's continued fraction, and
//! Acklam's inverse normal refined by Halley steps. Inverses of the other continuous distributions are found by
//! bisection on the CDF, so they are as accurate as the CDF.

use crate::compat;
use std::f64::consts::{PI, SQRT_2};

/// `ln Γ(x)` for `x > 0` (Lanczos, g = 7, about 15 significant digits).
pub fn ln_gamma(x: f64) -> f64 {
	const C: [f64; 9] = [
		0.999_999_999_999_809_9,
		676.520_368_121_885_1,
		-1_259.139_216_722_402_8,
		771.323_428_777_653_1,
		-176.615_029_162_140_6,
		12.507_343_278_686_905,
		-0.138_571_095_265_720_12,
		9.984_369_578_019_572e-6,
		1.505_632_735_149_311_6e-7,
	];
	if x < 0.5 {
		// Reflection.
		return (PI / (PI * x).sin()).abs().ln() - ln_gamma(1.0 - x);
	}
	let x = x - 1.0;
	let mut a = C[0];
	let t = x + 7.5;
	for (k, c) in C.iter().enumerate().skip(1) {
		a += c / (x + k as f64);
	}
	0.5 * (2.0 * PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// Most steps of a series or continued fraction with the parameter `a`: near the mean it needs up to `9·√a`. The
/// limit keeps an absurd parameter from running for minutes.
fn steps(a: f64) -> u64 {
	3000 + (10.0 * a.min(1e12).sqrt()) as u64
}

/// Regularized lower incomplete gamma function `P(a, x)`.
pub fn gamma_p(a: f64, x: f64) -> f64 {
	if x <= 0.0 || a <= 0.0 {
		return 0.0;
	}
	if compat::on() && x >= a {
		return 1.0 - compat::gamma_q(a, x);
	}
	if x < a + 1.0 {
		let (mut sum, mut term, mut n) = (1.0 / a, 1.0 / a, a);
		for _ in 0..steps(a) {
			n += 1.0;
			term *= x / n;
			sum += term;
			if term.abs() < sum.abs() * 1e-17 {
				break;
			}
		}
		(sum.ln() - x + a * x.ln() - ln_gamma(a)).exp()
	} else {
		1.0 - gamma_q_cf(a, x)
	}
}

/// `Q(a, x) = 1 − P(a, x)` by continued fraction (for `x ≥ a + 1`).
fn gamma_q_cf(a: f64, x: f64) -> f64 {
	let tiny = 1e-300;
	let mut b = x + 1.0 - a;
	let mut c = 1.0 / tiny;
	let mut d = 1.0 / b;
	let mut h = d;
	for i in 1..steps(a) {
		let an = -(i as f64) * (i as f64 - a);
		b += 2.0;
		d = an * d + b;
		if d.abs() < tiny {
			d = tiny;
		}
		c = b + an / c;
		if c.abs() < tiny {
			c = tiny;
		}
		d = 1.0 / d;
		let delta = d * c;
		h *= delta;
		if (delta - 1.0).abs() < 1e-16 {
			break;
		}
	}
	(-x + a * x.ln() - ln_gamma(a)).exp() * h
}

/// Regularized incomplete beta function `I_x(a, b)`.
pub fn beta_i(a: f64, b: f64, x: f64) -> f64 {
	if x <= 0.0 {
		return 0.0;
	}
	if x >= 1.0 {
		return 1.0;
	}
	if compat::on() {
		return compat::beta_i(a, b, x);
	}
	let front = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
	if x < (a + 1.0) / (a + b + 2.0) {
		front * beta_cf(a, b, x) / a
	} else {
		1.0 - front * beta_cf(b, a, 1.0 - x) / b
	}
}

fn beta_cf(a: f64, b: f64, x: f64) -> f64 {
	let tiny = 1e-300;
	let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
	let mut c = 1.0;
	let mut d = 1.0 - qab * x / qap;
	if d.abs() < tiny {
		d = tiny;
	}
	d = 1.0 / d;
	let mut h = d;
	for m in 1..steps(a.max(b)) {
		let m = m as f64;
		let m2 = 2.0 * m;
		let aa = m * (b - m) * x / ((qam + m2) * (a + m2));
		d = 1.0 + aa * d;
		if d.abs() < tiny {
			d = tiny;
		}
		c = 1.0 + aa / c;
		if c.abs() < tiny {
			c = tiny;
		}
		d = 1.0 / d;
		h *= d * c;
		let aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2));
		d = 1.0 + aa * d;
		if d.abs() < tiny {
			d = tiny;
		}
		c = 1.0 + aa / c;
		if c.abs() < tiny {
			c = tiny;
		}
		d = 1.0 / d;
		let delta = d * c;
		h *= delta;
		if (delta - 1.0).abs() < 1e-16 {
			break;
		}
	}
	h
}

/// `erf(x)`.
pub fn erf(x: f64) -> f64 {
	let p = gamma_p(0.5, x * x);
	if x < 0.0 { -p } else { p }
}

/// Standard normal CDF `Φ(z)`, accurate in both tails.
pub fn phi(z: f64) -> f64 {
	if z.is_infinite() {
		return if z > 0.0 { 1.0 } else { 0.0 };
	}
	let x = z / SQRT_2;
	if z < -1.0 {
		0.5 * gamma_q(0.5, x * x)
	} else if z > 1.0 {
		1.0 - 0.5 * gamma_q(0.5, x * x)
	} else {
		0.5 * (1.0 + erf(x))
	}
}

fn gamma_q(a: f64, x: f64) -> f64 {
	if x < a + 1.0 || compat::on() {
		1.0 - gamma_p(a, x)
	} else {
		gamma_q_cf(a, x)
	}
}

/// `normPdf(x, μ, σ)`.
pub fn norm_pdf(x: f64, mu: f64, sigma: f64) -> f64 {
	let z = (x - mu) / sigma;
	(-0.5 * z * z).exp() / (sigma * (2.0 * PI).sqrt())
}

/// `normCdf(lower, upper, μ, σ)`.
pub fn norm_cdf(lo: f64, hi: f64, mu: f64, sigma: f64) -> f64 {
	between(phi, (lo - mu) / sigma, (hi - mu) / sigma)
}

/// `P(lo < X < hi)` of a distribution symmetric around 0: above 0 from the lower tail, which keeps its digits.
fn between(cdf: impl Fn(f64) -> f64, lo: f64, hi: f64) -> f64 {
	if lo > 0.0 {
		cdf(-lo) - cdf(-hi)
	} else {
		cdf(hi) - cdf(lo)
	}
}

/// The standard normal quantile `Φ⁻¹(p)` (Acklam, refined by two Halley steps).
pub fn inv_phi(p: f64) -> f64 {
	if p <= 0.0 {
		return f64::NEG_INFINITY;
	}
	if p >= 1.0 {
		return f64::INFINITY;
	}
	const A: [f64; 6] = [
		-3.969_683_028_665_376e1,
		2.209_460_984_245_205e2,
		-2.759_285_104_469_687e2,
		1.383_577_518_672_69e2,
		-3.066_479_806_614_716e1,
		2.506_628_277_459_239,
	];
	const B: [f64; 5] = [
		-5.447_609_879_822_406e1,
		1.615_858_368_580_409e2,
		-1.556_989_798_598_866e2,
		6.680_131_188_771_972e1,
		-1.328_068_155_288_572e1,
	];
	const C: [f64; 6] = [
		-7.784_894_002_430_293e-3,
		-3.223_964_580_411_365e-1,
		-2.400_758_277_161_838,
		-2.549_732_539_343_734,
		4.374_664_141_464_968,
		2.938_163_982_698_783,
	];
	const D: [f64; 4] = [
		7.784_695_709_041_462e-3,
		3.224_671_290_700_398e-1,
		2.445_134_137_142_996,
		3.754_408_661_907_416,
	];
	let low = 0.02425;
	let mut x = if p < low {
		let q = (-2.0 * p.ln()).sqrt();
		(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
			/ ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
	} else if p <= 1.0 - low {
		let q = p - 0.5;
		let r = q * q;
		(((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
			/ (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
	} else {
		let q = (-2.0 * (1.0 - p).ln()).sqrt();
		-(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
			/ ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
	};
	for _ in 0..2 {
		let e = phi(x) - p;
		let u = e * (2.0 * PI).sqrt() * (x * x / 2.0).exp();
		x -= u / (1.0 + x * u / 2.0);
	}
	x
}

/// `invNorm(area, μ, σ)`.
pub fn inv_norm(area: f64, mu: f64, sigma: f64) -> f64 {
	mu + sigma * inv_phi(area)
}

/// Student's t CDF at `t` with `df` degrees of freedom.
pub fn t_cdf_at(t: f64, df: f64) -> f64 {
	if t.is_infinite() {
		return if t > 0.0 { 1.0 } else { 0.0 };
	}
	let x = df / (df + t * t);
	let tail = 0.5 * beta_i(df / 2.0, 0.5, x);
	if t > 0.0 { 1.0 - tail } else { tail }
}

/// `tPdf(x, df)`.
pub fn t_pdf(x: f64, df: f64) -> f64 {
	(ln_gamma((df + 1.0) / 2.0) - ln_gamma(df / 2.0)).exp() / (df * PI).sqrt()
		* (1.0 + x * x / df).powf(-(df + 1.0) / 2.0)
}

/// `tCdf(lower, upper, df)`.
pub fn t_cdf(lo: f64, hi: f64, df: f64) -> f64 {
	between(|t| t_cdf_at(t, df), lo, hi)
}

/// `invt(area, df)`.
pub fn inv_t(area: f64, df: f64) -> f64 {
	invert(|x| t_cdf_at(x, df), area, -1e3, 1e3)
}

/// χ² CDF at `x`.
pub fn chi2_cdf_at(x: f64, df: f64) -> f64 {
	if x <= 0.0 {
		0.0
	} else if x.is_infinite() {
		1.0
	} else {
		gamma_p(df / 2.0, x / 2.0)
	}
}

/// `P(X > x)` for the χ² distribution, with all its digits.
pub fn chi2_upper(x: f64, df: f64) -> f64 {
	if x <= 0.0 {
		1.0
	} else if x.is_infinite() {
		0.0
	} else {
		gamma_q(df / 2.0, x / 2.0)
	}
}

/// `χ²Pdf(x, df)`.
pub fn chi2_pdf(x: f64, df: f64) -> f64 {
	if x < 0.0 {
		return 0.0;
	}
	if x == 0.0 {
		return if df == 2.0 {
			0.5
		} else if df < 2.0 {
			f64::INFINITY
		} else {
			0.0
		};
	}
	((df / 2.0 - 1.0) * x.ln() - x / 2.0 - (df / 2.0) * 2f64.ln() - ln_gamma(df / 2.0)).exp()
}

/// `χ²Cdf(lower, upper, df)`.
pub fn chi2_cdf(lo: f64, hi: f64, df: f64) -> f64 {
	if lo > df {
		chi2_upper(lo, df) - chi2_upper(hi, df)
	} else {
		chi2_cdf_at(hi, df) - chi2_cdf_at(lo, df)
	}
}

/// `invχ²(area, df)`.
pub fn inv_chi2(area: f64, df: f64) -> f64 {
	invert(|x| chi2_cdf_at(x, df), area, 0.0, 1e5)
}

/// F CDF at `x`.
pub fn f_cdf_at(x: f64, d1: f64, d2: f64) -> f64 {
	if x <= 0.0 {
		0.0
	} else if x.is_infinite() {
		1.0
	} else if compat::on() {
		// TI takes it from the upper tail, which shows where the fraction has not settled.
		1.0 - f_upper(x, d1, d2)
	} else {
		beta_i(d1 / 2.0, d2 / 2.0, d1 * x / (d1 * x + d2))
	}
}

/// `P(X > x)` for the F distribution, with all its digits.
pub fn f_upper(x: f64, d1: f64, d2: f64) -> f64 {
	if x <= 0.0 {
		1.0
	} else {
		beta_i(d2 / 2.0, d1 / 2.0, d2 / (d2 + d1 * x))
	}
}

/// `FPdf(x, dfNumer, dfDenom)`.
pub fn f_pdf(x: f64, d1: f64, d2: f64) -> f64 {
	if x <= 0.0 {
		return 0.0;
	}
	let ln = 0.5 * (d1 * (d1 * x).ln() + d2 * d2.ln() - (d1 + d2) * (d1 * x + d2).ln())
		- x.ln()
		- (ln_gamma(d1 / 2.0) + ln_gamma(d2 / 2.0) - ln_gamma((d1 + d2) / 2.0));
	ln.exp()
}

/// `FCdf(lower, upper, dfNumer, dfDenom)`.
pub fn f_cdf(lo: f64, hi: f64, d1: f64, d2: f64) -> f64 {
	if lo > 1.0 {
		f_upper(lo, d1, d2) - f_upper(hi, d1, d2)
	} else {
		f_cdf_at(hi, d1, d2) - f_cdf_at(lo, d1, d2)
	}
}

/// `invF(area, dfNumer, dfDenom)`.
pub fn inv_f(area: f64, d1: f64, d2: f64) -> f64 {
	invert(|x| f_cdf_at(x, d1, d2), area, 0.0, 1e6)
}

/// Bisection for `cdf(x) = p` on `[lo, hi]` (the bracket widens if needed).
fn invert(cdf: impl Fn(f64) -> f64, p: f64, mut lo: f64, mut hi: f64) -> f64 {
	if !(0.0..=1.0).contains(&p) {
		return f64::NAN;
	}
	while cdf(hi) < p && hi < 1e300 {
		hi *= 10.0;
	}
	while lo < 0.0 && cdf(lo) > p && lo > -1e300 {
		lo *= 10.0;
	}
	for _ in 0..400 {
		let mid = 0.5 * (lo + hi);
		if cdf(mid) < p {
			lo = mid;
		} else {
			hi = mid;
		}
		if hi - lo <= 1e-15 * mid.abs().max(1e-300) {
			break;
		}
	}
	0.5 * (lo + hi)
}

/// `binomPdf(n, p, x)`.
pub fn binom_pdf(n: u64, p: f64, x: u64) -> f64 {
	if x > n {
		return 0.0;
	}
	if p == 0.0 {
		return if x == 0 { 1.0 } else { 0.0 };
	}
	if p == 1.0 {
		return if x == n { 1.0 } else { 0.0 };
	}
	let (n, x) = (n as f64, x as f64);
	(ln_gamma(n + 1.0) - ln_gamma(x + 1.0) - ln_gamma(n - x + 1.0) + x * p.ln() + (n - x) * (1.0 - p).ln()).exp()
}

/// `binomCdf(n, p, lower, upper)` over the integers in `[lower, upper]`.
pub fn binom_cdf(n: u64, p: f64, lo: f64, hi: f64) -> f64 {
	let lo = lo.ceil().max(0.0);
	let hi = hi.floor().min(n as f64);
	if hi < lo {
		return 0.0;
	}
	if hi - lo > 1e4 || compat::on() {
		// shortcut: ln_gamma loses digits over 1ᴇ8 trials, use a saddle-point form when somebody needs them.
		let n = n as f64;
		let upto = |k: f64| {
			if k < 0.0 {
				0.0
			} else if k >= n {
				1.0
			} else {
				beta_i(n - k, k + 1.0, 1.0 - p)
			}
		};
		return upto(hi) - upto(lo - 1.0);
	}
	(lo as u64..=hi as u64)
		.map(|k| binom_pdf(n, p, k))
		.sum::<f64>()
		.min(1.0)
}

/// `poissPdf(λ, x)`.
pub fn poiss_pdf(lambda: f64, x: u64) -> f64 {
	if lambda == 0.0 {
		return if x == 0 { 1.0 } else { 0.0 };
	}
	let x = x as f64;
	(x * lambda.ln() - lambda - ln_gamma(x + 1.0)).exp()
}

/// `poissCdf(λ, lower, upper)`.
pub fn poiss_cdf(lambda: f64, lo: f64, hi: f64) -> f64 {
	let lo = lo.ceil().max(0.0);
	if hi < lo {
		return 0.0;
	}
	if compat::on() && hi.is_finite() && lambda > 0.0 {
		let below = |k: f64| if k > 0.0 { gamma_q(k, lambda) } else { 0.0 };
		return below(hi.floor() + 1.0) - below(lo);
	}
	if hi.is_infinite() || hi > 1e7 {
		let below = if lo > 0.0 {
			poiss_cdf(lambda, 0.0, lo - 1.0)
		} else {
			0.0
		};
		return 1.0 - below;
	}
	(lo as u64..=hi.floor() as u64)
		.map(|k| poiss_pdf(lambda, k))
		.sum::<f64>()
		.min(1.0)
}

/// `geomPdf(p, x)`: first success on trial `x` (≥ 1).
pub fn geom_pdf(p: f64, x: u64) -> f64 {
	if x == 0 {
		return 0.0;
	}
	(1.0 - p).powf(x as f64 - 1.0) * p
}

/// `geomCdf(p, lower, upper)`.
pub fn geom_cdf(p: f64, lo: f64, hi: f64) -> f64 {
	let lo = lo.ceil().max(1.0);
	let hi = hi.floor();
	if hi < lo {
		return 0.0;
	}
	// P(X ≤ k) = 1 − (1 − p)^k
	let upto = |k: f64| 1.0 - (1.0 - p).powf(k);
	upto(hi) - upto(lo - 1.0)
}

/// `invBinom(area, n, p)`: the smallest `k` with `binomCdf(n, p, 0, k) ≥ area`.
pub fn inv_binom(area: f64, n: u64, p: f64) -> u64 {
	first(0, n, |k| binom_cdf(n, p, 0.0, k as f64) >= area * (1.0 - 1e-14))
}

/// The first number of `lo..=hi` that `test` holds for (it holds for all after it); `hi` when for none.
fn first(mut lo: u64, mut hi: u64, test: impl Fn(u64) -> bool) -> u64 {
	while lo < hi {
		let mid = lo + (hi - lo) / 2;
		if test(mid) {
			hi = mid;
		} else {
			lo = mid + 1;
		}
	}
	lo
}

/// `invBinomN(area, p, x)`: the smallest number of trials `n` with `binomCdf(n, p, 0, x) ≤ area`.
pub fn inv_binom_n(area: f64, p: f64, x: u64) -> Option<u64> {
	let small = |n: u64| binom_cdf(n, p, 0.0, x as f64) <= area;
	let n = first(x, x.saturating_mul(1000).max(100_000), small);
	small(n).then_some(n)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn close(a: f64, b: f64, tol: f64) -> bool {
		(a - b).abs() <= tol * b.abs().max(1e-300)
	}

	// Reference values computed independently with Giac (normal_cdf, student_cdf, chisquare_cdf, fisher_cdf,
	// binomial_cdf, poisson_cdf and their inverses, 15 digits).
	#[test]
	fn normal() {
		assert!(close(norm_cdf(-1.0, 1.0, 0.0, 1.0), 0.682_689_492_137_086, 1e-13));
		assert!(close(
			norm_cdf(f64::NEG_INFINITY, 1.96, 0.0, 1.0),
			0.975_002_104_851_780,
			1e-13
		));
		assert!(close(phi(-10.0), 7.619_853_024_160_527e-24, 1e-9));
		assert!(close(norm_pdf(0.0, 0.0, 1.0), 0.398_942_280_401_433, 1e-14));
		assert!(close(inv_norm(0.975, 0.0, 1.0), 1.959_963_984_540_054, 1e-13));
		assert!(close(inv_norm(0.9, 10.0, 2.0), 12.563_103_131_089_2, 1e-12));
		assert!(close(inv_phi(1e-10), -6.361_340_902_404_056, 1e-11));
	}

	#[test]
	fn student_chi2_f() {
		assert!(close(t_cdf(f64::NEG_INFINITY, 2.0, 5.0), 0.949_030_260_585_070, 1e-12));
		assert!(close(t_pdf(0.0, 3.0), 0.367_552_596_947_861, 1e-12));
		assert!(close(inv_t(0.975, 10.0), 2.228_138_851_986_27, 1e-11));
		assert!(close(chi2_cdf(0.0, 3.84146, 1.0), 0.950_000_035_166, 1e-9));
		assert!(close(chi2_pdf(2.0, 4.0), 0.183_939_720_585_721, 1e-12));
		assert!(close(inv_chi2(0.95, 2.0), 5.991_464_547_107_98, 1e-11));
		assert!(close(f_cdf(0.0, 3.0, 4.0, 10.0), 0.927_676_777_712, 1e-9));
		assert!(close(f_pdf(1.0, 5.0, 2.0), 0.308_000_821_694_066, 1e-11));
		assert!(close(inv_f(0.95, 4.0, 10.0), 3.478_049_690_765_09, 1e-10));
	}

	#[test]
	fn discrete() {
		assert!(close(binom_pdf(5, 0.5, 2), 0.3125, 1e-14));
		assert!(close(binom_cdf(10, 0.3, 0.0, 3.0), 0.649_610_718_4, 1e-9));
		assert!(close(poiss_pdf(4.0, 2), 0.146_525_111_109_873, 1e-12));
		assert!(close(poiss_cdf(4.0, 0.0, 2.0), 0.238_103_305_553_544, 1e-12));
		assert!(close(geom_pdf(0.25, 3), 0.140_625, 1e-14));
		assert!(close(geom_cdf(0.25, 1.0, 3.0), 0.578_125, 1e-14));
		// The reference guide's invBinom/invBinomN examples.
		assert_eq!(inv_binom(0.77, 30, 1.0 / 6.0), 6);
		assert!(close(binom_cdf(30, 1.0 / 6.0, 0.0, 6.0), 0.776_537, 1e-6));
		assert_eq!(inv_binom_n(0.01, 0.7, 49), Some(86));
		assert!(close(binom_cdf(85, 0.7, 0.0, 49.0), 0.010_451, 1e-4));
	}

	#[test]
	fn special_functions() {
		assert!(close(ln_gamma(10.0), 12.801_827_480_081_469, 1e-14));
		assert!(close(ln_gamma(0.5), 0.572_364_942_924_700, 1e-13));
		assert!(close(erf(0.5), 0.520_499_877_813_047, 1e-13));
		assert!(close(beta_i(2.0, 3.0, 0.4), 0.5248, 1e-13));
	}
}
