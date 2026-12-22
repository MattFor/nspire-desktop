//! Finance functions (reference guide: `tvmN` … `tvmFV`, `amortTbl`, `bal`, `ΣInt`, `ΣPrn`, `npv`, `irr`, `mirr`,
//! `eff`, `nom`, `dbd`).
//!
//! The time-value-of-money equation, with `i` the interest rate per payment period:
//!
//! ```text
//! i = (1 + I/(100·CpY))^(CpY/PpY) − 1
//! PV·(1+i)^N + Pmt·(1+i·G)·((1+i)^N − 1)/i + FV = 0        (G = 1 for payments at the beginning)
//! PV + Pmt·N + FV = 0                                         (i = 0)
//! ```

/// The arguments every TVM function shares.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tvm {
	/// Number of payments.
	pub n: f64,
	/// Annual interest rate in percent.
	pub i: f64,
	/// Present value.
	pub pv: f64,
	/// Payment.
	pub pmt: f64,
	/// Future value.
	pub fv: f64,
	/// Payments per year.
	pub ppy: f64,
	/// Compounding periods per year.
	pub cpy: f64,
	/// Payments at the beginning of a period.
	pub begin: bool,
}

impl Tvm {
	/// Interest rate per payment period.
	pub fn rate(&self) -> f64 {
		periodic_rate(self.i, self.ppy, self.cpy)
	}

	fn g(&self) -> f64 {
		if self.begin { 1.0 } else { 0.0 }
	}

	/// The left side of the TVM equation (zero when the values are consistent).
	fn residual(&self, i: f64) -> f64 {
		if i == 0.0 {
			return self.pv + self.pmt * self.n + self.fv;
		}
		let gain = grown(i, self.n);
		self.pv * (1.0 + gain) + self.pmt * (1.0 + i * self.g()) * gain / i + self.fv
	}

	/// `tvmFV`.
	pub fn future_value(&self) -> f64 {
		self.fv - self.residual(self.rate())
	}

	/// `tvmPV`.
	pub fn present_value(&self) -> f64 {
		let i = self.rate();
		if i == 0.0 {
			return -(self.pmt * self.n + self.fv);
		}
		let gain = grown(i, self.n);
		-(self.pmt * (1.0 + i * self.g()) * gain / i + self.fv) / (1.0 + gain)
	}

	/// `tvmPmt`.
	pub fn payment(&self) -> f64 {
		let i = self.rate();
		if i == 0.0 {
			return -(self.pv + self.fv) / self.n;
		}
		let gain = grown(i, self.n);
		-(self.pv * (1.0 + gain) + self.fv) * i / ((1.0 + i * self.g()) * gain)
	}

	/// `tvmN`.
	pub fn periods(&self) -> f64 {
		let i = self.rate();
		if i == 0.0 {
			return -(self.pv + self.fv) / self.pmt;
		}
		let a = self.pmt * (1.0 + i * self.g());
		// ln((a−FV·i)/(a+PV·i)), with its digits for a small rate.
		let share = -(self.fv + self.pv) * i / (a + self.pv * i);
		share.ln_1p() / i.ln_1p()
	}

	/// `tvmI`: the annual rate in percent that solves the equation (`None` if there is none).
	pub fn interest(&self) -> Option<f64> {
		let f = |annual: f64| Tvm { i: annual, ..*self }.residual(periodic_rate(annual, self.ppy, self.cpy));
		solve_rate(f, -99.999_999, 1e5)
	}
}

/// (1+rate)ⁿ−1, with all its digits for a small rate.
fn grown(rate: f64, n: f64) -> f64 {
	(n * rate.ln_1p()).exp_m1()
}

/// Interest rate per payment period for an annual percentage rate.
pub fn periodic_rate(annual_percent: f64, ppy: f64, cpy: f64) -> f64 {
	grown(annual_percent / 100.0 / cpy, cpy / ppy)
}

/// A root of `f` in `[lo, hi]`: a scan for a sign change, then bisection.
fn solve_rate(f: impl Fn(f64) -> f64, lo: f64, hi: f64) -> Option<f64> {
	// Scan outwards from 0 % so the root nearest to ordinary rates wins.
	let mut grid = vec![0.0];
	let mut step: f64 = 0.01;
	while step < hi {
		grid.push(step);
		if -step > lo {
			grid.push(-step);
		}
		step *= 1.3;
	}
	grid.push(lo);
	grid.push(hi);
	let mut points: Vec<f64> = grid;
	points.sort_by(f64::total_cmp);
	let zero = points.iter().position(|&x| x == 0.0).unwrap_or(0);
	let mut pairs: Vec<(f64, f64)> = points.windows(2).map(|w| (w[0], w[1])).collect();
	pairs.sort_by(|a, b| {
		let da = (a.0 - points[zero]).abs().min((a.1 - points[zero]).abs());
		let db = (b.0 - points[zero]).abs().min((b.1 - points[zero]).abs());
		da.total_cmp(&db)
	});
	for (a, b) in pairs {
		let (fa, fb) = (f(a), f(b));
		if !(fa.is_finite() && fb.is_finite()) {
			continue;
		}
		if fa == 0.0 {
			return Some(a);
		}
		if fa.signum() != fb.signum() {
			let (mut a, mut b, mut fa) = (a, b, fa);
			for _ in 0..200 {
				let m = 0.5 * (a + b);
				let fm = f(m);
				if fm == 0.0 || (b - a).abs() < 1e-14 * m.abs().max(1e-12) {
					return Some(m);
				}
				if fm.signum() == fa.signum() {
					a = m;
					fa = fm;
				} else {
					b = m;
				}
			}
			return Some(0.5 * (a + b));
		}
	}
	None
}

/// Round half away from zero to `digits` decimal places, as TI's `round`.
pub fn round_to(x: f64, digits: i32) -> f64 {
	let scale = 10f64.powi(digits);
	let y = (x * scale).abs();
	// Guard against representation error (2.675 → 2.68).
	let r = (y + 1e-9 * y.max(1.0) * f64::EPSILON * 1e6).round();
	(r / scale).copysign(x)
}

/// One row of an amortization table: payment number, interest, principal, balance.
pub type AmortRow = (u64, f64, f64, f64);

/// `amortTbl`: rows 0 … `npmt` of the amortization of `tvm` (its payment already set), rounded to `round`
/// decimal places at every step, as TI does.
pub fn amortization(npmt: u64, tvm: &Tvm, round: i32) -> Vec<AmortRow> {
	let i = tvm.rate();
	let pmt = round_to(tvm.pmt, round);
	let mut bal = round_to(tvm.pv, round);
	let mut rows = vec![(0, 0.0, 0.0, bal)];
	for k in 1..=npmt {
		let interest = if tvm.begin && k == 1 {
			0.0
		} else {
			round_to(-bal * i, round)
		};
		let principal = round_to(pmt - interest, round);
		bal = round_to(bal + principal, round);
		rows.push((k, interest, principal, bal));
	}
	rows
}

/// `npv(rate, CF0, CFList, CFFreq)`.
pub fn npv(rate_percent: f64, cf0: f64, flows: &[(f64, u64)]) -> f64 {
	let i = rate_percent / 100.0;
	let mut t = 0u64;
	let mut sum = cf0;
	for &(cf, freq) in flows {
		for _ in 0..freq {
			t += 1;
			sum += cf / (1.0 + i).powf(t as f64);
		}
	}
	sum
}

/// `irr(CF0, CFList, CFFreq)` in percent.
pub fn irr(cf0: f64, flows: &[(f64, u64)]) -> Option<f64> {
	solve_rate(|r| npv(r, cf0, flows), -99.999_999, 1e5)
}

/// `mirr(financeRate, reinvestRate, CF0, CFList, CFFreq)` in percent.
pub fn mirr(finance_percent: f64, reinvest_percent: f64, cf0: f64, flows: &[(f64, u64)]) -> Option<f64> {
	let (fr, rr) = (finance_percent / 100.0, reinvest_percent / 100.0);
	let mut all = vec![cf0];
	for &(cf, freq) in flows {
		all.extend(std::iter::repeat_n(cf, freq as usize));
	}
	let n = (all.len() - 1) as f64;
	let mut pv_neg = 0.0;
	let mut fv_pos = 0.0;
	for (t, &cf) in all.iter().enumerate() {
		let t = t as f64;
		if cf < 0.0 {
			pv_neg += cf / (1.0 + fr).powf(t);
		} else {
			fv_pos += cf * (1.0 + rr).powf(n - t);
		}
	}
	if pv_neg == 0.0 || n == 0.0 {
		return None;
	}
	Some(100.0 * ((fv_pos / -pv_neg).powf(1.0 / n) - 1.0))
}

/// `eff(nominalRate, CpY)`.
pub fn eff(nominal_percent: f64, cpy: f64) -> f64 {
	100.0 * grown(nominal_percent / 100.0 / cpy, cpy)
}

/// `nom(effectiveRate, CpY)`.
pub fn nom(effective_percent: f64, cpy: f64) -> f64 {
	100.0 * cpy * grown(effective_percent / 100.0, 1.0 / cpy)
}

/// A `dbd` date: `MM.DDYY` (US) or, with two decimals, `DDMM.YY` (Europe). Years 1950-2049.
pub fn parse_date(x: f64) -> Option<(i64, i64, i64)> {
	let text = format!("{x:.6}");
	let (int, frac) = text.split_once('.')?;
	let frac = frac.trim_end_matches('0');
	let int: i64 = int.parse().ok()?;
	// A whole part up to 12 is a month: 6.1500 has the decimals .15 only.
	let (day, month, yy) = if int > 12 {
		let yy: i64 = format!("{frac:0<2}").parse().ok()?;
		(int / 100, int % 100, yy)
	} else {
		let digits = format!("{frac:0<4}");
		let dd: i64 = digits[..2].parse().ok()?;
		let yy: i64 = digits[2..4].parse().ok()?;
		(dd, int, yy)
	};
	date(if yy < 50 { 2000 + yy } else { 1900 + yy }, month, day)
}

/// The date, when the calendar has it.
fn date(year: i64, month: i64, day: i64) -> Option<(i64, i64, i64)> {
	let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
	let days_in = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
	if !(1..=12).contains(&month) || day < 1 || day > days_in[(month - 1) as usize] {
		return None;
	}
	Some((year, month, day))
}

/// Days from 0000-03-01 (a proleptic Gregorian day number).
fn day_number((y, m, d): (i64, i64, i64)) -> i64 {
	let (y, m) = if m <= 2 { (y - 1, m + 12) } else { (y, m) };
	365 * y + y / 4 - y / 100 + y / 400 + (153 * (m - 3) + 2) / 5 + d
}

/// `dbd(date1, date2)`: days from `date1` to `date2`.
pub fn dbd(d1: f64, d2: f64) -> Option<i64> {
	Some(day_number(parse_date(d2)?) - day_number(parse_date(d1)?))
}

/// `dbd_MDY({m,d,y},{m,d,y})`, `dbd_DMY({d,m,y},{d,m,y})`.
pub fn dbd_lists(d1: &[f64], d2: &[f64], day_first: bool) -> Option<i64> {
	let days = |v: &[f64]| {
		let [a, b, y] = v else { return None };
		let (m, d) = if day_first { (*b, *a) } else { (*a, *b) };
		let whole = |x: f64| (x.fract() == 0.0 && (1.0..=9999.0).contains(&x)).then_some(x as i64);
		Some(day_number(date(whole(*y)?, whole(m)?, whole(d)?)?))
	};
	Some(days(d2)? - days(d1)?)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn tvm(n: f64, i: f64, pv: f64, pmt: f64, fv: f64, ppy: f64) -> Tvm {
		Tvm {
			n,
			i,
			pv,
			pmt,
			fv,
			ppy,
			cpy: ppy,
			begin: false,
		}
	}

	fn close(a: f64, b: f64, tol: f64) -> bool {
		(a - b).abs() <= tol * b.abs().max(1.0)
	}

	// The reference guide's examples (values as TI displays them, Float 6).
	#[test]
	fn tvm_examples() {
		assert!(close(
			tvm(120.0, 5.0, 0.0, -500.0, 0.0, 12.0).future_value(),
			77_641.1,
			1e-6
		));
		assert!(close(
			tvm(240.0, 0.0, 100_000.0, -1000.0, 0.0, 12.0).interest().unwrap_or(0.0),
			10.5241,
			1e-5
		));
		assert!(close(tvm(0.0, 5.0, 0.0, -500.0, 77_641.0, 12.0).periods(), 120.0, 1e-4));
		assert!(close(
			tvm(60.0, 4.0, 30_000.0, 0.0, 0.0, 12.0).payment(),
			-552.496,
			1e-6
		));
		assert!(close(
			tvm(48.0, 4.0, 0.0, -500.0, 30_000.0, 12.0).present_value(),
			-3426.7,
			1e-5
		));
		// Consistency: solving for each variable gives back the others.
		let t = tvm(36.0, 6.5, 20_000.0, 0.0, -5000.0, 12.0);
		let t = Tvm { pmt: t.payment(), ..t };
		assert!(close(t.future_value(), -5000.0, 1e-9));
		assert!(close(t.present_value(), 20_000.0, 1e-9));
		assert!(close(t.periods(), 36.0, 1e-9));
		assert!(close(t.interest().unwrap_or(0.0), 6.5, 1e-9));
		let begin = Tvm { begin: true, ..t };
		let begin = Tvm {
			pmt: begin.payment(),
			..begin
		};
		assert!(close(begin.future_value(), -5000.0, 1e-9));
	}

	#[test]
	fn amortization_example() {
		let t = tvm(60.0, 10.0, 5000.0, 0.0, 0.0, 12.0);
		let t = Tvm { pmt: t.payment(), ..t };
		let rows = amortization(12, &t, 2);
		assert_eq!(rows[0], (0, 0.0, 0.0, 5000.0));
		assert_eq!(rows[1], (1, -41.67, -64.57, 4935.43));
		assert_eq!(rows[12], (12, -35.49, -70.75, 4188.6));
		let t = tvm(12.0, 4.75, 20_000.0, 0.0, 0.0, 12.0);
		let t = Tvm { pmt: t.payment(), ..t };
		let rows = amortization(12, &t, 2);
		assert_eq!(rows[12], (12, -6.74, -1703.12, -0.01));
	}

	#[test]
	fn cash_flows() {
		let flows = [(6000.0, 2), (-8000.0, 2), (2000.0, 2), (-3000.0, 1)];
		assert!(close(npv(10.0, 5000.0, &flows), 4769.91, 1e-6));
		assert!(close(irr(5000.0, &flows).unwrap_or(0.0), -4.64484, 1e-5));
		assert!(close(
			mirr(4.65, 12.0, 5000.0, &flows).unwrap_or(0.0),
			13.41608607,
			1e-8
		));
		assert!(close(eff(5.75, 12.0), 5.90398, 1e-6));
		assert!(close(nom(5.90398, 12.0), 5.75, 1e-5));
	}

	#[test]
	fn dates() {
		assert_eq!(dbd(12.3103, 1.0104), Some(1));
		assert_eq!(dbd(1.0107, 6.0107), Some(151));
		assert_eq!(dbd(3112.03, 101.04), Some(1));
		assert_eq!(dbd(101.07, 106.07), Some(151));
		assert_eq!(dbd(2.3003, 1.0104), None);
		assert_eq!(round_to(2.675, 2), 2.68);
		assert_eq!(round_to(-41.665, 2), -41.67);
	}
}
