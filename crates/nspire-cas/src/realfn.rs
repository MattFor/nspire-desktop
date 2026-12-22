//! The probability functions as plain functions of numbers, for graphs and `nInt`: `normPdf(x,0,1)` has no formula
//! that they could work out.

use crate::commands::distributions as d;
use nspire_math::eval::RealFunction;

type Numbers = fn(&[f64]) -> f64;

/// The function `name` (in lower case) for `n` arguments; `None` for a name or a number of arguments it does not
/// know. A value outside the domain is no value (`NaN`).
pub fn real(name: &str, n: usize) -> Option<RealFunction> {
	let (least, most, f): (usize, usize, Numbers) = match name {
		"normpdf" => (1, 3, |v| {
			ok(or(v, 2, 1.0) > 0.0, || d::norm_pdf(v[0], or(v, 1, 0.0), or(v, 2, 1.0)))
		}),
		"normcdf" => (2, 4, |v| {
			ok(or(v, 3, 1.0) > 0.0, || {
				d::norm_cdf(v[0], v[1], or(v, 2, 0.0), or(v, 3, 1.0))
			})
		}),
		"invnorm" => (1, 3, |v| {
			ok(share(v[0]) && or(v, 2, 1.0) > 0.0, || {
				d::inv_norm(v[0], or(v, 1, 0.0), or(v, 2, 1.0))
			})
		}),
		"tpdf" => (2, 2, |v| ok(v[1] > 0.0, || d::t_pdf(v[0], v[1]))),
		"tcdf" => (3, 3, |v| ok(v[2] > 0.0, || d::t_cdf(v[0], v[1], v[2]))),
		"invt" => (2, 2, |v| ok(share(v[0]) && v[1] > 0.0, || d::inv_t(v[0], v[1]))),
		"χ²pdf" => (2, 2, |v| ok(v[1] > 0.0, || d::chi2_pdf(v[0], v[1]))),
		"χ²cdf" => (3, 3, |v| ok(v[2] > 0.0, || d::chi2_cdf(v[0], v[1], v[2]))),
		"invχ²" => (2, 2, |v| ok(share(v[0]) && v[1] > 0.0, || d::inv_chi2(v[0], v[1]))),
		"fpdf" => (3, 3, |v| ok(v[1] > 0.0 && v[2] > 0.0, || d::f_pdf(v[0], v[1], v[2]))),
		"fcdf" => (4, 4, |v| {
			ok(v[2] > 0.0 && v[3] > 0.0, || d::f_cdf(v[0], v[1], v[2], v[3]))
		}),
		"invf" => (3, 3, |v| {
			ok(share(v[0]) && v[1] > 0.0 && v[2] > 0.0, || d::inv_f(v[0], v[1], v[2]))
		}),
		"binompdf" => (3, 3, |v| {
			ok(whole(v[0]) && share(v[1]), || {
				at(v[2], 0.0, |x| d::binom_pdf(v[0] as u64, v[1], x))
			})
		}),
		"binomcdf" => (3, 4, |v| {
			let (lo, hi) = if v.len() == 3 { (0.0, v[2]) } else { (v[2], v[3]) };
			ok(whole(v[0]) && share(v[1]), || {
				between(lo, hi, |k| binom_to(v[0], v[1], k))
			})
		}),
		"poisspdf" => (2, 2, |v| ok(v[0] > 0.0, || at(v[1], 0.0, |x| d::poiss_pdf(v[0], x)))),
		"poisscdf" => (2, 3, |v| {
			let (lo, hi) = if v.len() == 2 { (0.0, v[1]) } else { (v[1], v[2]) };
			ok(v[0] > 0.0, || between(lo, hi, |k| 1.0 - d::gamma_p(k + 1.0, v[0])))
		}),
		"geompdf" => (2, 2, |v| ok(share(v[0]), || at(v[1], 1.0, |x| d::geom_pdf(v[0], x)))),
		"geomcdf" => (2, 3, |v| {
			let (lo, hi) = if v.len() == 2 { (1.0, v[1]) } else { (v[1], v[2]) };
			ok(share(v[0]), || d::geom_cdf(v[0], lo, hi))
		}),
		_ => return None,
	};
	(least..=most).contains(&n).then(|| -> RealFunction {
		std::sync::Arc::new(move |v| if v.iter().any(|x| x.is_nan()) { f64::NAN } else { f(v) })
	})
}

/// Argument `i`, or its default.
fn or(v: &[f64], i: usize, default: f64) -> f64 {
	v.get(i).copied().unwrap_or(default)
}

fn ok(valid: bool, f: impl FnOnce() -> f64) -> f64 {
	if valid { f() } else { f64::NAN }
}

/// A probability.
fn share(p: f64) -> bool {
	(0.0..=1.0).contains(&p)
}

/// A number of trials.
fn whole(n: f64) -> bool {
	n.fract() == 0.0 && (0.0..1e15).contains(&n)
}

/// The probability of the whole numbers from `lo` to `hi`, from the one of 0 to k: a sum over them would be slow at
/// each point of a graph.
fn between(lo: f64, hi: f64, to: impl Fn(f64) -> f64) -> f64 {
	let (lo, hi) = (lo.ceil().max(0.0), hi.floor());
	if hi < lo {
		return 0.0;
	}
	(if hi.is_infinite() { 1.0 } else { to(hi) }) - if lo > 0.0 { to(lo - 1.0) } else { 0.0 }
}

/// `binomCdf(n,p,0,k)` by the incomplete beta function.
fn binom_to(n: f64, p: f64, k: f64) -> f64 {
	if k >= n {
		1.0
	} else {
		d::beta_i(n - k, k + 1.0, 1.0 - p, p)
	}
}

/// The probability of the whole number `x`, 0 between the whole numbers and below `least`.
fn at(x: f64, least: f64, f: impl FnOnce(u64) -> f64) -> f64 {
	if x.fract() == 0.0 && x >= least && x < 1e15 {
		f(x as u64)
	} else {
		0.0
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Values from mpmath, and none outside the domain.
	#[test]
	fn values_of_the_probability_functions() {
		let at = |name: &str, v: &[f64]| real(name, v.len()).expect(name)(v);
		for (name, v, want) in [
			("normpdf", &[1.0][..], 0.24197072451914334),
			("normpdf", &[1.0, 2.0, 3.0], 0.12579440923099772),
			("normcdf", &[-1.0, 2.0], 0.8185946141203637),
			("normcdf", &[f64::NEG_INFINITY, 2.0, 1.0, 3.0], 0.6305586598182363),
			("invnorm", &[0.975], 1.9599639845400543),
			("tpdf", &[1.5, 4.0], 0.12288),
			("tcdf", &[-1.0, 2.0, 5.0], 0.7674215267605095),
			("χ²pdf", &[2.5, 3.0], 0.18072239266818127),
			("χ²cdf", &[0.0, 4.0, 3.0], 0.7385358700508894),
			("fpdf", &[1.5, 3.0, 7.0], 0.2339761241306171),
			("fcdf", &[0.5, 2.0, 3.0, 7.0], 0.4913427450821628),
			("binompdf", &[10.0, 0.3, 4.0], 0.200120949),
			("binompdf", &[10.0, 0.3, 4.5], 0.0),
			("binomcdf", &[10.0, 0.3, 4.0], 0.8497316674),
			("binomcdf", &[10.0, 0.3, 2.5, 6.0], 0.6066251352),
			("binomcdf", &[10.0, 0.3, 12.0], 1.0),
			("poisspdf", &[2.5, 3.0], 0.21376301724973645),
			("poisscdf", &[2.5, 3.0], 0.7575761331330659),
			("poisscdf", &[2.5, 2.0, 5.5], 0.6706814666210481),
			("geompdf", &[0.3, 3.0], 0.147),
			("geomcdf", &[0.3, 4.0], 0.7599),
		] {
			assert!(
				(at(name, v) - want).abs() < 1e-11,
				"{name}{v:?}: {}, not {want}",
				at(name, v)
			);
		}
		for (name, v) in [
			("normpdf", &[0.0, 0.0, -1.0][..]),
			("invnorm", &[1.5]),
			("tpdf", &[0.0, 0.0]),
			("binompdf", &[2.5, 0.5, 1.0]),
			("normpdf", &[f64::NAN]),
		] {
			assert!(at(name, v).is_nan(), "{name}{v:?}");
		}
		assert!(real("normpdf", 4).is_none() && real("normcdf", 1).is_none() && real("sin", 1).is_none());
	}
}
