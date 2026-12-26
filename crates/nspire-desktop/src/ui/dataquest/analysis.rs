//! Vernier DataQuest's analyses **[TI]**: Integral, Statistics, Curve Fit and Model over a range of a run, and the
//! lines TI's boxes and details show for them.

use nspire_cas::commands::stats::{Point, logistic_fit, sin_fit};
use nspire_doc::apps::{
	App, AppKind, DataColumn, DataWorld, GraphHelper, HelperKind, Run, Vernier, VernierEdit, data_world,
};
use nspire_doc::{Document, Edit, PaneId};
use nspire_math::eval::{self, CompiledFunction};
use nspire_math::format::AngleMode;

/// A number as TI shows it in details and ranges: no trailing zeros.
pub fn plain(v: f64) -> String {
	let s = format!("{v:.6}");
	let s = s.trim_end_matches('0').trim_end_matches('.');
	if s == "-0" { "0".into() } else { s.into() }
}

/// A number in TI's boxes and details: `digits` decimals, U+2212 for minus.
fn fixed(v: f64, digits: usize) -> String {
	// "undef" is the CAS's word for a figure without a value (r of a constant run).
	if !v.is_finite() {
		return "undef".into();
	}
	format!("{v:.digits$}").replace('-', "\u{2212}")
}

/// r, r² and RMSE: `digits` significant digits, no trailing zeros.
fn significant(v: f64, digits: usize) -> String {
	if !v.is_finite() {
		return "undef".into();
	}
	nspire_doc::apps::significant(v, digits).replace('-', "\u{2212}")
}

/// Digits in a box, and in the details beside the graph.
pub const BOX: usize = 9;
/// See [`BOX`].
pub const DETAILS: usize = 3;

/// The points of a run that count in `range` of x, in the order of x.
pub fn points(x: &DataColumn, y: &DataColumn, range: (f64, f64)) -> Vec<(f64, f64)> {
	let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
	let rows = x.values.len().min(y.values.len());
	let mut p: Vec<(f64, f64)> = (0..rows)
		.filter_map(|r| Some((x.kept(r)?, y.kept(r)?)))
		.filter(|(x, _)| (lo..=hi).contains(x))
		.collect();
	p.sort_by(|a, b| a.0.total_cmp(&b.0));
	p
}

/// The column of `run` that a page plots against: its base column, or the one of the same name.
pub fn base_column(page: &Vernier, world: &DataWorld, run: &Run) -> usize {
	let own = run.columns.iter().position(|c| c.id.is_some() && c.id == page.base);
	own.or_else(|| {
		let (_, base) = world.column(page.base?)?;
		run.columns.iter().position(|c| c.name == base.name)
	})
	.unwrap_or(0)
}

/// Runs with more readings than this start a sinusoidal fit from its last period: the search for one takes seconds.
const SEARCHED: usize = 600;

/// The fits of the problem's DataQuest pages that `old`, the data before an edit, no longer gives, worked out again
/// **[TI]**. One that the readings do not fix keeps no figures and is not drawn.
pub fn refits(doc: &Document, problem: usize, old: &DataWorld) -> Vec<Edit> {
	let Ok(root) = doc.problem(problem) else {
		return Vec::new();
	};
	let new = data_world(root.element());
	let mut out = Vec::new();
	for (page, card) in root.pages().enumerate() {
		for (pane, app) in card.panes().enumerate().filter(|(_, p)| p.kind() == AppKind::Vernier) {
			let Ok(App::Vernier(v)) = app.app() else { continue };
			let read = |world: &DataWorld, h: &GraphHelper| {
				let (run, y) = world.column(h.trace)?;
				Some(points(&run.columns[base_column(&v, world, run)], y, h.range))
			};
			for (graph, g) in v.graphs.iter().enumerate() {
				let mut helpers = g.helpers.clone();
				for h in &mut helpers {
					let HelperKind::Fit { curve, coef, .. } = &h.kind else {
						continue;
					};
					let Some(p) = read(&new, h).filter(|p| read(old, h).as_ref() != Some(p)) else {
						continue;
					};
					let period = coef.get(1).map(|b| std::f64::consts::TAU / b.abs());
					let period = period.filter(|t| p.len() > SEARCHED && t.is_finite());
					h.kind = fit_from(*curve, &p, period).unwrap_or(HelperKind::Fit {
						curve: *curve,
						coef: Vec::new(),
						r: None,
						r2: None,
						rmse: None,
					});
				}
				if helpers != g.helpers {
					let pane = PaneId { problem, page, pane };
					let edit = VernierEdit::Helpers { graph, helpers };
					out.push(Edit::Vernier { pane, edit });
				}
			}
		}
	}
	out
}

/// The slope of the least squares line through `p`.
pub fn slope(p: &[(f64, f64)]) -> Option<f64> {
	line(p).map(|(m, _)| m)
}

/// A figure in the details beside the graph.
pub fn rounded(v: f64) -> String {
	fixed(v, DETAILS)
}

/// The trapezoid area under the points.
pub fn area(p: &[(f64, f64)]) -> f64 {
	// The sum of nothing is −0.
	p.windows(2)
		.map(|w| (w[1].0 - w[0].0) * (w[0].1 + w[1].1) / 2.0)
		.sum::<f64>()
		+ 0.0
}

/// Mean, smallest, largest and sample standard deviation (n − 1) of y.
pub fn summary(p: &[(f64, f64)]) -> [f64; 4] {
	let n = p.len() as f64;
	let mean = p.iter().map(|q| q.1).sum::<f64>() / n;
	let min = p.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
	let max = p.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
	let dev = match p.len() {
		0 => f64::NAN,
		1 => 0.0,
		_ => (p.iter().map(|q| (q.1 - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt(),
	};
	[mean, min, max, dev]
}

/// TI's curve fits in the order of the menu; the place is the number a document stores.
pub const CURVES: [Curve; 11] = [
	Curve::new("fit-linear", "Linear", "mx + b", &["m", "b"]),
	Curve::new("fit-quadratic", "Quadratic", "ax² + bx + c", &["a", "b", "c"]),
	Curve::new("fit-cubic", "Cubic", "ax³ + bx² + cx + d", &["a", "b", "c", "d"]),
	Curve::new(
		"fit-quartic",
		"Quartic",
		"ax⁴ + bx³ + cx² + dx + e",
		&["a", "b", "c", "d", "e"],
	),
	Curve::new("fit-power", "Power (ax^b)", "ax^b", &["a", "b"]),
	Curve::new("fit-exponential", "Exponential (ab^x)", "ab^x", &["a", "b"]),
	Curve::new("fit-logarithmic", "Logarithmic", "a + b*ln(x)", &["a", "b"]),
	Curve::new(
		"fit-sinusoidal",
		"Sinusoidal",
		"a * sin(bx + c) + d",
		&["a", "b", "c", "d"],
	),
	Curve::new(
		"fit-logistic",
		"Logistic (d ≠ 0)",
		"c / (1 + a*e^(\u{2212}bx)) + d",
		&["a", "b", "c", "d"],
	),
	Curve::new(
		"fit-natural",
		"Natural Exponential",
		"a * e ^ (\u{2212}c * x)",
		&["a", "c"],
	),
	Curve::new("fit-proportional", "Proportional", "a * x", &["a"]),
];

/// One of [`CURVES`].
pub struct Curve {
	/// The menu command.
	pub command: &'static str,
	/// TI's name.
	pub name: &'static str,
	/// The formula as TI writes it.
	form: &'static str,
	/// The names of the coefficients.
	coef: &'static [&'static str],
}

impl Curve {
	const fn new(
		command: &'static str,
		name: &'static str,
		form: &'static str,
		coef: &'static [&'static str],
	) -> Curve {
		Curve {
			command,
			name,
			form,
			coef,
		}
	}
}

/// Natural Exponential. It is stored as TI stores it, with `b = e^(−c)` as in `ab^x`, and shows `c` **[TI]**.
const NATURAL: u8 = 9;

/// The value at `x` of curve number `curve` with coefficients `c`.
pub fn curve_at(curve: u8, c: &[f64], x: f64) -> f64 {
	match (curve, c) {
		(0..=3, c) => c.iter().fold(0.0, |acc, k| acc * x + k),
		(4, [a, b]) => a * x.powf(*b),
		(5 | NATURAL, [a, b]) => a * b.powf(x),
		(6, [a, b]) => a + b * x.ln(),
		(7, [a, b, c, d]) => a * (b * x + c).sin() + d,
		(8, [a, b, c, d]) => c / (1.0 + a * (-b * x).exp()) + d,
		(10, [a]) => a * x,
		_ => f64::NAN,
	}
}

fn pearson(p: &[(f64, f64)]) -> f64 {
	let n = p.len() as f64;
	let (mx, my) = (
		p.iter().map(|q| q.0).sum::<f64>() / n,
		p.iter().map(|q| q.1).sum::<f64>() / n,
	);
	let sxy: f64 = p.iter().map(|q| (q.0 - mx) * (q.1 - my)).sum();
	let sxx: f64 = p.iter().map(|q| (q.0 - mx).powi(2)).sum();
	let syy: f64 = p.iter().map(|q| (q.1 - my).powi(2)).sum();
	sxy / (sxx * syy).sqrt()
}

fn line(p: &[(f64, f64)]) -> Option<(f64, f64)> {
	let n = p.len() as f64;
	let (mx, my) = (
		p.iter().map(|q| q.0).sum::<f64>() / n,
		p.iter().map(|q| q.1).sum::<f64>() / n,
	);
	let sxx: f64 = p.iter().map(|q| (q.0 - mx).powi(2)).sum();
	let sxy: f64 = p.iter().map(|q| (q.0 - mx) * (q.1 - my)).sum();
	(sxx > 0.0).then_some((sxy / sxx, my - sxy / sxx * mx))
}

/// Solves the augmented equations `a` by elimination with row exchanges.
fn solve(mut a: Vec<Vec<f64>>) -> Option<Vec<f64>> {
	let k = a.len();
	for col in 0..k {
		let piv = (col..k).max_by(|&r, &t| a[r][col].abs().total_cmp(&a[t][col].abs()))?;
		a.swap(col, piv);
		if a[col][col].abs() < 1e-300 {
			return None;
		}
		let top = a[col].clone();
		for row in &mut a[col + 1..] {
			let f = row[col] / top[col];
			for (v, t) in row[col..].iter_mut().zip(&top[col..]) {
				*v -= f * t;
			}
		}
	}
	let mut q = vec![0.0; k];
	for i in (0..k).rev() {
		let known: f64 = (i + 1..k).map(|j| a[i][j] * q[j]).sum();
		q[i] = (a[i][k] - known) / a[i][i];
	}
	Some(q)
}

/// Least squares polynomial of `degree`, highest power first. x is centred and scaled first so that the normal
/// equations stay well conditioned; TI's Quadratic, Cubic and Quartic figures come out to the last digit.
fn poly(p: &[(f64, f64)], degree: usize) -> Option<Vec<f64>> {
	let k = degree + 1;
	// Fewer distinct x than coefficients leave the fit open: any curve through them would do.
	let mut xs: Vec<f64> = p.iter().map(|q| q.0).collect();
	xs.sort_by(f64::total_cmp);
	xs.dedup();
	if xs.len() < k {
		return None;
	}
	let c = p.iter().map(|q| q.0).sum::<f64>() / p.len() as f64;
	let s = p.iter().map(|q| (q.0 - c).abs()).fold(0.0, f64::max);
	if s <= 0.0 {
		return None;
	}
	// The augmented normal equations in u = (x − c) / s.
	let mut a = vec![vec![0.0; k + 1]; k];
	for &(x, y) in p {
		let u = (x - c) / s;
		let pw: Vec<f64> = (0..2 * k).map(|i| u.powi(i as i32)).collect();
		for (i, row) in a.iter_mut().enumerate() {
			for (j, v) in row[..k].iter_mut().enumerate() {
				*v += pw[i + j];
			}
			row[k] += pw[i] * y;
		}
	}
	let q = solve(a)?;
	// Back to powers of x: Σ q_i ((x − c) / s)^i, expanded with binomial coefficients.
	let mut out = vec![0.0; k];
	for (i, qi) in q.iter().enumerate() {
		let mut binom = 1.0;
		for (j, o) in out.iter_mut().enumerate().take(i + 1) {
			if j > 0 {
				binom = binom * (i - j + 1) as f64 / j as f64;
			}
			*o += qi * binom * (-c).powi((i - j) as i32) / s.powi(i as i32);
		}
	}
	out.reverse();
	Some(out)
}

/// The points with ln taken of x and or y; `None` when one of those is not positive.
fn logs(p: &[(f64, f64)], ln_x: bool, ln_y: bool) -> Option<Vec<(f64, f64)>> {
	let ln = |v: f64, on: bool| {
		if !on {
			Some(v)
		} else if v > 0.0 {
			Some(v.ln())
		} else {
			None
		}
	};
	p.iter().map(|&(x, y)| Some((ln(x, ln_x)?, ln(y, ln_y)?))).collect()
}

/// The frequency of a sine through `p` on a grid fine enough for the fit to settle from it. The CAS's own scan is
/// finer and takes minutes on a full column.
fn sine_period(p: &[(f64, f64)]) -> Option<f64> {
	use std::f64::consts::PI;
	let (lo, hi) = (p.first()?.0, p.last()?.0);
	let steps = 8 * p.len();
	let nyquist = PI * (p.len() as f64 - 1.0) / (hi - lo);
	let mut best: Option<(f64, f64)> = None;
	for k in 1..=steps {
		let b = nyquist * k as f64 / steps as f64;
		// Normal equations of y = u·sin(bx) + v·cos(bx) + w.
		let mut a = [[0.0; 4]; 3];
		for &(x, y) in p {
			let (s, c) = (b * x).sin_cos();
			for (row, f) in a.iter_mut().zip([s, c, 1.0]) {
				for (v, g) in row.iter_mut().zip([s, c, 1.0, y]) {
					*v += f * g;
				}
			}
		}
		let rhs = [a[0][3], a[1][3], a[2][3]];
		let Some(q) = solve(a.iter().map(|r| r.to_vec()).collect()) else {
			continue;
		};
		// The part of Σy² the sine explains.
		let gain: f64 = q.iter().zip(rhs).map(|(q, r)| q * r).sum();
		if gain.is_finite() && best.is_none_or(|(g, _)| gain > g) {
			best = Some((gain, 2.0 * PI / b));
		}
	}
	best.map(|b| b.1)
}

/// Analyze ▸ Curve Fit: curve number `curve` through `p`, `None` when the points do not fix it.
pub fn fit(curve: u8, p: &[(f64, f64)]) -> Option<HelperKind> {
	fit_from(curve, p, None)
}

/// The same; a sinusoidal fit starts from `period` when there is one.
fn fit_from(curve: u8, p: &[(f64, f64)], period: Option<f64>) -> Option<HelperKind> {
	let weighed = || -> Vec<Point> { p.iter().map(|&(x, y)| Point { x, y, w: 1.0 }).collect() };
	let (mut r, mut r2, mut rmse) = (None, None, None);
	let coef = match curve {
		0 => {
			let (m, b) = line(p)?;
			r = Some(pearson(p));
			vec![m, b]
		}
		1..=3 => poly(p, usize::from(curve) + 1)?,
		4 | 5 | 6 | NATURAL => {
			let t = logs(p, matches!(curve, 4 | 6), curve != 6)?;
			let (slope, icpt) = line(&t)?;
			r = Some(pearson(&t));
			match curve {
				4 => vec![icpt.exp(), slope],
				6 => vec![icpt, slope],
				_ => vec![icpt.exp(), slope.exp()],
			}
		}
		7 if p.len() >= 4 => sin_fit(&weighed(), Some(period.or_else(|| sine_period(p))?))?.to_vec(),
		8 if p.len() >= 4 => logistic_fit(&weighed(), true)?,
		10 => {
			let xx: f64 = p.iter().map(|q| q.0 * q.0).sum();
			// TI asks for one point off the vertical axis.
			if !p.iter().any(|q| q.0.abs() >= 1e-10) {
				return None;
			}
			vec![p.iter().map(|q| q.0 * q.1).sum::<f64>() / xx]
		}
		_ => return None,
	};
	if !coef.iter().all(|c| c.is_finite()) {
		return None;
	}
	let sse: f64 = p.iter().map(|&(x, y)| (y - curve_at(curve, &coef, x)).powi(2)).sum();
	match curve {
		1..=3 => {
			let my = p.iter().map(|q| q.1).sum::<f64>() / p.len() as f64;
			let sst: f64 = p.iter().map(|q| (q.1 - my).powi(2)).sum();
			r2 = Some(1.0 - sse / sst);
		}
		// TI's RMSE is the root of the sum, not of the mean **[TI]**.
		7 | 8 | 10 => rmse = Some(sse.sqrt()),
		_ => r2 = r.map(|r| r * r),
	}
	Some(HelperKind::Fit {
		curve,
		coef,
		r,
		r2,
		rmse,
	})
}

/// The function of x typed for Model with its coefficients, following the document's angle mode.
pub fn function(body: &str, coef: &[(String, f64, f64)], angle: AngleMode) -> Option<CompiledFunction> {
	struct Env<'a>(&'a [(String, f64, f64)]);
	impl eval::Environment for Env<'_> {
		fn variable(&self, name: &str) -> Option<eval::Value> {
			let c = self.0.iter().find(|c| c.0.eq_ignore_ascii_case(name))?;
			Some(eval::Value::Number(eval::Num::Approx(c.1)))
		}
	}
	let node = nspire_math::parse(body).ok()?;
	eval::compile(&node, "x", &Env(coef), angle).ok()
}

/// The name of analysis number `number` of its kind: `Fit2: Linear`, `Integral:`.
pub fn title(kind: &HelperKind, number: usize) -> String {
	let n = if number > 1 { number.to_string() } else { String::new() };
	match kind {
		HelperKind::Integral => format!("Integral{n}:"),
		HelperKind::Statistics => format!("Stats{n}:"),
		HelperKind::Fit { curve, .. } => format!("Fit{n}: {}", CURVES[usize::from(*curve)].name),
		HelperKind::Model { .. } => format!("Model{n}"),
	}
}

/// The figures of an analysis: one line each, with `digits` ([`BOX`] or [`DETAILS`]).
pub fn figures(h: &GraphHelper, p: &[(f64, f64)], digits: usize) -> Vec<String> {
	let f = |v| fixed(v, digits);
	match &h.kind {
		HelperKind::Integral => vec![format!("Area: {}", f(area(p)))],
		HelperKind::Statistics => summary(p)
			.iter()
			.zip(["Mean", "Min", "Max", "Dev"])
			.map(|(v, l)| format!("{l}: {}", f(*v)))
			.collect(),
		HelperKind::Fit {
			curve,
			coef,
			r,
			r2,
			rmse,
		} => {
			let c = &CURVES[usize::from(*curve)];
			let mut out = vec![c.form.to_owned()];
			out.extend(c.coef.iter().zip(coef).map(|(l, v)| match (*curve, *l) {
				(NATURAL, "c") => format!("{l}: {}", f(v.recip().ln())),
				_ => format!("{l}: {}", f(*v)),
			}));
			for (l, v) in [("r", r), ("r²", r2), ("RMSE", rmse)] {
				out.extend(v.map(|v| format!("{l}: {}", significant(v, digits))));
			}
			out
		}
		HelperKind::Model { body, coef } => {
			let mut out = vec![body.clone()];
			out.extend(
				coef.iter()
					.map(|(l, v, _)| format!("{l}: {}", plain(*v).replace('-', "\u{2212}"))),
			);
			out
		}
	}
}

/// The lines of TI's box for an analysis of column `y` of `run`.
pub fn box_lines(h: &GraphHelper, number: usize, run: &str, y: &str, p: &[(f64, f64)]) -> Vec<String> {
	let n = if number > 1 { number.to_string() } else { String::new() };
	let range = format!("Range: [{}, {}]", plain(h.range.0), plain(h.range.1));
	let samples = format!("Samples: {}", p.len());
	let mut out = match &h.kind {
		HelperKind::Integral => vec![format!("Integral{n}: on {run}.{y}"), range, samples],
		HelperKind::Statistics => vec![format!("Stats{n}: on {run}.{y}"), range],
		HelperKind::Fit { curve, .. } => vec![
			format!("Curve Fit{n} on {run}.{y}"),
			CURVES[usize::from(*curve)].name.into(),
			range,
			samples,
		],
		HelperKind::Model { .. } => vec![format!("Model{n} on {run}.{y}"), range],
	};
	out.extend(figures(h, p, BOX));
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	fn col(name: &str, v: &[f64]) -> DataColumn {
		DataColumn {
			name: name.into(),
			values: v.iter().map(|v| Some(*v)).collect(),
			..DataColumn::default()
		}
	}

	fn number(command: &str) -> u8 {
		CURVES.iter().position(|c| c.command == command).unwrap_or(99) as u8
	}

	/// The box of analysis 2 over `p`.
	fn shown(kind: HelperKind, p: &[(f64, f64)], range: (f64, f64)) -> Vec<String> {
		let h = GraphHelper {
			kind,
			trace: 1,
			range,
			expanded: 2,
			drawn: true,
		};
		box_lines(&h, 1, "run2", "Temperature", p)
	}

	#[test]
	fn statistics_and_integral_as_ti_shows_them() {
		let x = col("Time", &[1.0, 2.0, 3.0, 4.0, 5.0]);
		let mut y = col("Temperature", &[2.0, 4.0, 4.0, 4.0, 50.0]);
		let range = (0.0, 4.0);
		let p = points(&x, &y, range);
		// Python: statistics.stdev([2, 4, 4, 4]) = 1.0
		assert_eq!(
			shown(HelperKind::Statistics, &p, range),
			[
				"Stats: on run2.Temperature",
				"Range: [0, 4]",
				"Mean: 3.500000000",
				"Min: 2.000000000",
				"Max: 4.000000000",
				"Dev: 1.000000000"
			]
		);
		// Trapezoids over x 1..4: (2+4)/2 + (4+4)/2 + (4+4)/2 = 11. TI gives 52171.265644940 on Getting Started's
		// run2, and so does this.
		assert_eq!(
			shown(HelperKind::Integral, &p, range),
			[
				"Integral: on run2.Temperature",
				"Range: [0, 4]",
				"Samples: 4",
				"Area: 11.000000000"
			]
		);
		assert_eq!(points(&x, &y, (10.0, 20.0)), []);
		assert_eq!(shown(HelperKind::Integral, &[], range)[3], "Area: 0.000000000");
		assert_eq!(shown(HelperKind::Statistics, &[], range)[5], "Dev: undef");
		// A struck reading leaves every analysis; the line runs straight over it.
		y.struck = vec![false, true];
		let p = points(&x, &y, range);
		assert_eq!(p, [(1.0, 2.0), (3.0, 4.0), (4.0, 4.0)]);
		assert_eq!(area(&p), 10.0);
		assert_eq!(
			(plain(600.0), plain(0.5), plain(-0.0)),
			("600".into(), "0.5".into(), "0".into())
		);
	}

	/// Exact data gives the coefficients back; TI's figures on Getting Started's run2 match to the last digit.
	#[test]
	fn fits_as_ti_shows_them() {
		let fit = |command: &str, from: i32, f: fn(f64) -> f64| {
			let p: Vec<(f64, f64)> = (from..from + 8).map(f64::from).map(|x| (x, f(x))).collect();
			let kind = fit(number(command), &p).unwrap();
			let HelperKind::Fit { curve, coef, .. } = kind.clone() else {
				panic!("{kind:?}");
			};
			(shown(kind, &p, (0.0, 9.0))[4..].to_vec(), move |x| {
				curve_at(curve, &coef, x)
			})
		};
		let (lines, at) = fit("fit-linear", 0, |x| 2.0 * x - 1.0);
		assert_eq!(
			lines,
			["mx + b", "m: 2.000000000", "b: \u{2212}1.000000000", "r: 1", "r²: 1"]
		);
		assert_eq!(at(10.0), 19.0);
		let (lines, at) = fit("fit-quadratic", 0, |x| x * x - 3.0 * x + 2.0);
		assert_eq!(
			lines[1..],
			["a: 1.000000000", "b: \u{2212}3.000000000", "c: 2.000000000", "r²: 1"]
		);
		assert!((at(5.0) - 12.0).abs() < 1e-9);
		let (lines, at) = fit("fit-exponential", 0, |x| 3.0 * 2f64.powf(x));
		assert_eq!(lines[1..], ["a: 3.000000000", "b: 2.000000000", "r: 1", "r²: 1"]);
		assert!((at(5.0) - 96.0).abs() < 1e-9);
		let (lines, at) = fit("fit-quartic", 0, |x| x.powi(4) - 2.0 * x.powi(3) + 0.5 * x - 7.0);
		assert_eq!(lines[0], "ax⁴ + bx³ + cx² + dx + e");
		assert!((at(6.0) - (1296.0 - 432.0 + 3.0 - 7.0)).abs() < 1e-6, "{}", at(6.0));
		let (lines, at) = fit("fit-power", 1, |x| 2.0 * x.powf(-0.5));
		assert_eq!(lines[..3], ["ax^b", "a: 2.000000000", "b: \u{2212}0.500000000"]);
		assert!((at(16.0) - 0.5).abs() < 1e-9);
		let (lines, at) = fit("fit-logarithmic", 1, |x| 4.0 - 3.0 * x.ln());
		assert_eq!(lines[..3], ["a + b*ln(x)", "a: 4.000000000", "b: \u{2212}3.000000000"]);
		assert!((at(1.0) - 4.0).abs() < 1e-9);
		let (lines, at) = fit("fit-natural", 1, |x| 5.0 * (-0.25 * x).exp());
		assert_eq!(
			lines,
			[
				"a * e ^ (\u{2212}c * x)",
				"a: 5.000000000",
				"c: 0.250000000",
				"r: \u{2212}1",
				"r²: 1"
			]
		);
		assert!((at(4.0) - 5.0 / std::f64::consts::E).abs() < 1e-9);
		// What TI 6.3 saved for this fit, and shows as c: 0.034.
		let kind = HelperKind::Fit {
			curve: NATURAL,
			coef: vec![125.046368018, 0.966995144],
			r: None,
			r2: None,
			rmse: None,
		};
		assert_eq!(shown(kind, &[], (0.0, 9.0))[6], "c: 0.033561805");
		let (lines, at) = fit("fit-sinusoidal", 0, |x| 2.0 * (1.5 * x + 0.3).sin() + 7.0);
		assert_eq!(lines[0], "a * sin(bx + c) + d");
		assert!((at(2.5) - (2.0 * 4.05f64.sin() + 7.0)).abs() < 1e-6, "{lines:?}");
		let (lines, at) = fit("fit-logistic", 0, |x| 8.0 / (1.0 + 20.0 * (-1.1 * x).exp()) + 3.0);
		assert_eq!(lines[0], "c / (1 + a*e^(\u{2212}bx)) + d");
		assert!(
			(at(3.0) - (8.0 / (1.0 + 20.0 * (-3.3f64).exp()) + 3.0)).abs() < 1e-5,
			"{lines:?}"
		);
		// RMSE is the root of the summed squares: y = x + 1 misses a·x by sums of squares, not by their mean.
		let (lines, _) = fit("fit-proportional", 1, |x| 4.0 * x);
		assert_eq!(lines, ["a * x", "a: 4.000000000", "RMSE: 0"]);
		let Some(HelperKind::Fit { rmse, .. }) = super::fit(10, &[(1.0, 1.0), (1.0, 3.0)]) else {
			panic!("no fit");
		};
		assert_eq!(rmse, Some(2f64.sqrt()));
	}

	#[test]
	fn data_that_fixes_no_curve() {
		// Power needs x above 0; two distinct x cannot fix a parabola; Proportional needs a point off the axis.
		assert_eq!(fit(number("fit-power"), &[(0.0, 1.0), (1.0, 2.0)]), None);
		let two = [(1.0, 1.0), (1.0, 2.0), (2.0, 3.0), (2.0, 4.0)];
		assert_eq!(fit(number("fit-quadratic"), &two), None);
		assert_eq!(fit(number("fit-proportional"), &[(0.0, 1.0), (0.0, 2.0)]), None);
		assert_eq!(fit(number("fit-sinusoidal"), &two[..3]), None);
		// A constant run has no r.
		let flat: Vec<(f64, f64)> = (1..6).map(|x| (f64::from(x), 3.0)).collect();
		let lines = shown(fit(0, &flat).unwrap(), &flat, (0.0, 5.0));
		assert_eq!(lines[7..], ["r: undef", "r²: undef"]);
	}

	#[test]
	fn models_take_their_coefficients() {
		let coef = [("a".to_owned(), 2.0, 1.0), ("k".to_owned(), 0.5, 0.1)];
		let f = function("a\u{b7}sin(x)+k", &coef, AngleMode::Radian).unwrap();
		assert_eq!(f.eval(0.0), 0.5);
		assert!(function("a\u{b7}(", &coef, AngleMode::Radian).is_none());
		assert_eq!(title(&fit(0, &[(0.0, 0.0), (1.0, 1.0)]).unwrap(), 2), "Fit2: Linear");
	}
}
