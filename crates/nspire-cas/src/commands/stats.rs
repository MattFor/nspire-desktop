//! Statistics commands that write TI's `stat.*` variables: `OneVar`, `TwoVar`, the regressions, and the z/t/χ²
//! tests and intervals. Every command also writes `stat.results` (a matrix of names and values) and `stat.values`.
//!
//! Data rules (reference guide p. 253): a row is left out when its X or Y element is void, its frequency is 0 or
//! void, or its category is not in the include list. Per-row result lists (`stat.XReg`, `stat.Resid`, …) keep a
//! void in the rows that were left out.

use super::distributions as d;
use super::{Host, done, float, num_arg};
use crate::error::CasError;
use nspire_math::eval::Value;
use nspire_math::{BinaryOp, MathNode, Notation, PrintOptions};

/// TI's x̄ and ȳ characters.
const XBAR: &str = "\u{F003}";
const YBAR: &str = "\u{F004}";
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

/// Five-number summary pieces with TI's rule: Q1 and Q3 are the medians of the lower and upper halves, the median
/// itself excluded when the count is odd. Integer frequencies repeat values.
pub fn quartiles(values: &[(f64, f64)]) -> (f64, f64, f64, f64, f64) {
	let mut v: Vec<f64> = Vec::new();
	for &(x, w) in values {
		v.extend(std::iter::repeat_n(x, w.round().max(0.0) as usize));
	}
	v.sort_by(f64::total_cmp);
	let med = |s: &[f64]| -> f64 {
		if s.is_empty() {
			return f64::NAN;
		}
		let m = s.len() / 2;
		if s.len() % 2 == 1 {
			s[m]
		} else {
			(s[m - 1] + s[m]) / 2.0
		}
	};
	let n = v.len();
	if n == 0 {
		return (f64::NAN, f64::NAN, f64::NAN, f64::NAN, f64::NAN);
	}
	let half = n / 2;
	let lower = &v[..half];
	let upper = &v[n - half..];
	let (q1, q3) = if n == 1 { (v[0], v[0]) } else { (med(lower), med(upper)) };
	(v[0], q1, med(&v), q3, v[n - 1])
}

/// Weighted least squares for `y = Σ cₖ·fₖ(x)`; coefficients in the order of `basis`.
pub fn least_squares(points: &[Point], basis: &[&dyn Fn(f64) -> f64]) -> Option<Vec<f64>> {
	let k = basis.len();
	let mut a = vec![vec![0.0; k + 1]; k];
	for p in points {
		let f: Vec<f64> = basis.iter().map(|b| b(p.x)).collect();
		for i in 0..k {
			for j in 0..k {
				a[i][j] += p.w * f[i] * f[j];
			}
			a[i][k] += p.w * f[i] * p.y;
		}
	}
	// Gaussian elimination with partial pivoting.
	for col in 0..k {
		let pivot = (col..k).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
		if a[pivot][col].abs() < 1e-300 {
			return None;
		}
		a.swap(col, pivot);
		for row in 0..k {
			if row != col {
				let factor = a[row][col] / a[col][col];
				for c in col..=k {
					a[row][c] -= factor * a[col][c];
				}
			}
		}
	}
	Some((0..k).map(|i| a[i][k] / a[i][i]).collect())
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

/// The median-median line `(m, b)`.
pub fn med_med(points: &[Point]) -> Option<(f64, f64)> {
	let mut v: Vec<(f64, f64)> = Vec::new();
	for p in points {
		v.extend(std::iter::repeat_n((p.x, p.y), p.w.round().max(0.0) as usize));
	}
	v.sort_by(|a, b| a.0.total_cmp(&b.0));
	let n = v.len();
	if n < 3 {
		return None;
	}
	// Group sizes: n mod 3 = 1 puts the extra point in the middle group, 2 puts one in each outer group.
	let (g1, g2) = match n % 3 {
		0 => (n / 3, n / 3),
		1 => (n / 3, n / 3 + 1),
		_ => (n / 3 + 1, n / 3),
	};
	let med = |s: &[f64]| -> f64 {
		let mut s = s.to_vec();
		s.sort_by(f64::total_cmp);
		let m = s.len() / 2;
		if s.len() % 2 == 1 {
			s[m]
		} else {
			(s[m - 1] + s[m]) / 2.0
		}
	};
	let group = |r: std::ops::Range<usize>| {
		let xs: Vec<f64> = v[r.clone()].iter().map(|p| p.0).collect();
		let ys: Vec<f64> = v[r].iter().map(|p| p.1).collect();
		(med(&xs), med(&ys))
	};
	let (a, b, c) = (group(0..g1), group(g1..g1 + g2), group(g1 + g2..n));
	let m = (c.1 - a.1) / (c.0 - a.0);
	let intercept = (a.1 + b.1 + c.1 - m * (a.0 + b.0 + c.0)) / 3.0;
	Some((m, intercept))
}

/// Results under construction: the name `stat.results` shows (none: not shown), the variable (none: not
/// stored) and the value.
struct Report {
	title: &'static str,
	rows: Vec<(Option<String>, Option<String>, MathNode)>,
}

impl Report {
	fn new(title: &'static str) -> Self {
		Report {
			title,
			rows: Vec::new(),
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
		let mut results = vec![vec![MathNode::Str("Title".into()), MathNode::Str(self.title.into())]];
		let mut values = vec![vec![MathNode::Str(self.title.into())]];
		for (shown, var, v) in &self.rows {
			match var.as_deref() {
				// TI's stat.RegEqn is a function of x: stat.RegEqn(10) evaluates the fit.
				Some("RegEqn") => host.store_function("stat.RegEqn", &["x"], v.clone())?,
				Some(var) => host.store(&format!("stat.{var}"), v.clone())?,
				None => {}
			}
			let Some(shown) = shown else { continue };
			let (in_results, in_values) = match v {
				MathNode::List(_) => (MathNode::Str("{...}".into()), MathNode::Str(shown_text(v))),
				MathNode::Matrix(_) => (MathNode::Str("[...]".into()), MathNode::Str(shown_text(v))),
				other => (other.clone(), other.clone()),
			};
			results.push(vec![MathNode::Str(shown.clone()), in_results]);
			values.push(vec![in_values]);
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

/// Read X[, Y][, Freq][, Category, Include] into rows (with `None` for excluded ones).
fn data(host: &mut dyn Host, args: &[MathNode], two: bool) -> Result<(Vec<Option<Point>>, usize), CasError> {
	let need = if two { 2 } else { 1 };
	if args.len() < need {
		return Err(CasError::ti(930));
	}
	let xs = super::num_list(host, &args[0])?;
	let ys = if two {
		super::num_list(host, &args[1])?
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

/// A command statement; `None` if it is not a statistics command.
pub(crate) fn command(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let result = match lower {
		"onevar" => {
			let args = if args.len() > 1 && args[0] == MathNode::int(1) {
				&args[1..]
			} else {
				args
			};
			let (rows, _) = data(host, args, false)?;
			let v: Vec<(f64, f64)> = rows.iter().flatten().map(|p| (p.x, p.w)).collect();
			let mut r = Report::new("One-Variable Statistics");
			summary(&mut r, &v, "x", XBAR);
			let n: f64 = v.iter().map(|p| p.1).sum();
			r.num("n", "n", n);
			let (min, q1, med, q3, max) = quartiles(&v);
			r.num("MinX", "MinX", min);
			r.num("Q\u{2081}X", "Q\u{2081}X", q1);
			r.num("MedianX", "MedianX", med);
			r.num("Q\u{2083}X", "Q\u{2083}X", q3);
			r.num("MaxX", "MaxX", max);
			let m = mean(&v);
			r.num(
				&format!("SSX\u{A0}:= \u{3A3}(x-{XBAR})\u{B2}"),
				"SSX",
				v.iter().map(|p| p.1 * (p.0 - m).powi(2)).sum(),
			);
			r
		}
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
			let (a, b, c, e, f) = quartiles(&xs);
			r.num("MinX", "MinX", a);
			r.num("Q\u{2081}X", "Q\u{2081}X", b);
			r.num("MedianX", "MedianX", c);
			r.num("Q\u{2083}X", "Q\u{2083}X", e);
			r.num("MaxX", "MaxX", f);
			let (a, b, c, e, f) = quartiles(&ys);
			r.num("MinY", "MinY", a);
			r.num("Q\u{2081}Y", "Q\u{2081}Y", b);
			r.num("MedianY", "MedianY", c);
			r.num("Q\u{2083}Y", "Q\u{2083}Y", e);
			r.num("MaxY", "MaxY", f);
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
		"linregmx" | "linregbx" | "quadreg" | "cubicreg" | "quartreg" | "expreg" | "lnreg" | "powerreg" | "medmed" => {
			regression(host, lower, args)?
		}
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

fn regression(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Report, CasError> {
	let (rows, _) = data(host, args, true)?;
	let pts: Vec<Point> = rows.iter().flatten().copied().collect();
	let x = MathNode::sym("x");
	let var = |c: f64| float(c);
	let mul = |a, b| MathNode::binary(BinaryOp::Mul, a, b);
	let add = |a, b| MathNode::binary(BinaryOp::Add, a, b);
	let pow = |a, b: u64| MathNode::binary(BinaryOp::Pow, a, MathNode::int(b));
	let ln = |a| MathNode::call("ln", vec![a]);
	let transform = |f: &dyn Fn(&Point) -> Point| -> Vec<Point> { pts.iter().map(f).collect() };
	let positive = |v: &[Point], xs: bool, ys: bool| v.iter().all(|p| (!xs || p.x > 0.0) && (!ys || p.y > 0.0));
	let fail = || CasError::ti(40);
	let mut r;
	let predict: Box<dyn Fn(f64) -> f64>;
	// Residual of the transformed (linear) fit, for the regressions TI fits after a logarithm.
	let mut linearized: Option<Residual> = None;
	match lower {
		"linregmx" | "linregbx" | "medmed" => {
			let (m, b) = if lower == "medmed" {
				med_med(&pts).ok_or_else(fail)?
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
			if pts.len() <= deg {
				return Err(CasError::ti(235));
			}
			let basis: Vec<Box<dyn Fn(f64) -> f64>> = (0..=deg)
				.rev()
				.map(|k| Box::new(move |t: f64| t.powi(k as i32)) as Box<dyn Fn(f64) -> f64>)
				.collect();
			let refs: Vec<&dyn Fn(f64) -> f64> = basis.iter().map(|b| b.as_ref()).collect();
			let c = least_squares(&pts, &refs).ok_or_else(fail)?;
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
			let cc = c.clone();
			predict = Box::new(move |t| cc.iter().fold(0.0, |acc, k| acc * t + k));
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
				"expreg" => (c[0].exp(), c[1].exp()),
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
		_ => return Err(CasError::ti(410)),
	}
	let col = |f: &dyn Fn(&Point) -> f64| -> MathNode {
		floats(rows.iter().map(|p| p.as_ref().map_or(f64::NAN, f)).collect())
	};
	// Residuals below the data's rounding noise are zero, as TI's 14-digit arithmetic gives.
	let scale = pts.iter().map(|p| p.y.abs()).fold(0.0, f64::max).max(1e-300);
	r.node(
		"Resid",
		"Resid",
		col(&|p| {
			let e = p.y - predict(p.x);
			if e.abs() < 1e-12 * scale { 0.0 } else { e }
		}),
	);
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
	let m = mean(&v);
	let ss: f64 = v.iter().map(|p| p.1 * (p.0 - m).powi(2)).sum();
	Ok((m, (ss / (n - 1.0)).sqrt(), n))
}

fn is_list(host: &mut dyn Host, n: &MathNode) -> bool {
	matches!(host.concrete(n), Ok(Value::List(_)))
}

/// P-value of a z or t statistic for the alternative `hyp` (<0, 0 two-sided, >0).
fn p_value(stat: f64, hyp: f64, cdf: &dyn Fn(f64) -> f64) -> f64 {
	if hyp > 0.0 {
		1.0 - cdf(stat)
	} else if hyp < 0.0 {
		cdf(stat)
	} else {
		2.0 * (1.0 - cdf(stat.abs()))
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
			let me = d::inv_phi(0.5 + c / 2.0) * sigma / n.sqrt();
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
			let df = n - 1.0;
			let me = d::inv_t(0.5 + c / 2.0, df) * sx / n.sqrt();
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
	let level_or_hyp = opt(host, k, if interval { 0.95 } else { 0.0 })?;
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
	match lower {
		"ztest_1prop" => {
			let (p0, x, n) = (get(0, f64::NAN), get(1, f64::NAN), get(2, f64::NAN));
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
			let p = x / n;
			let me = d::inv_phi(0.5 + c / 2.0) * (p * (1.0 - p) / n).sqrt();
			r = Report::new("1-Prop z Interval");
			r.num("CLower", "CLower", p - me);
			r.num("CUpper", "CUpper", p + me);
			r.num(phat, "\u{F044}", p);
			r.num("ME", "ME", me);
			r.num("n", "n", n);
		}
		_ => {
			let (x1, n1, x2, n2) = (get(0, f64::NAN), get(1, f64::NAN), get(2, f64::NAN), get(3, f64::NAN));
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
				let me = d::inv_phi(0.5 + get(4, 0.95) / 2.0) * (p1 * (1.0 - p1) / n1 + p2 * (1.0 - p2) / n2).sqrt();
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
	let df = num_arg(host, df)?;
	let comp: Vec<f64> = o.iter().zip(&e).map(|(o, e)| (o - e).powi(2) / e).collect();
	let chi: f64 = comp.iter().sum();
	let mut r = Report::new("\u{3C7}\u{B2} GOF");
	r.num("\u{3C7}\u{B2}", "\u{3C7}\u{B2}", chi);
	r.num("PVal", "PVal", 1.0 - d::chi2_cdf_at(chi, df));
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
	r.num("PVal", "PVal", 1.0 - d::chi2_cdf_at(chi, df));
	r.num("df", "df", df);
	r.node("ExpMatrix", "ExpMatrix", matrix(exp));
	r.node("CompMatrix", "CompMatrix", matrix(comp));
	Ok(r)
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

	#[test]
	fn polynomial_and_median_median() {
		let x = [0.0, 1.0, 2.0, 3.0, 4.0];
		let y: Vec<f64> = x.iter().map(|t| 2.0 * t * t - 3.0 * t + 1.0).collect();
		let c = least_squares(&pts(&x, &y), &[&|t| t * t, &|t| t, &|_| 1.0]).expect("fit");
		assert!((c[0] - 2.0).abs() < 1e-9 && (c[1] + 3.0).abs() < 1e-9 && (c[2] - 1.0).abs() < 1e-9);
		let (m, b) = med_med(&pts(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &[2.0, 4.0, 6.0, 8.0, 10.0, 12.0])).expect("line");
		assert!((m - 2.0).abs() < 1e-12 && b.abs() < 1e-12);
	}
}
