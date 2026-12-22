//! The Finance Solver (ui-reference 12.10): its eight fields, the solve, and the `tvm.*` variables every solve
//! stores in the problem (tns-format 6.2).

use nspire_cas::commands::finance::Tvm;
use nspire_doc::Edit;
use nspire_doc::sym::{self, VarKind, Variable};
use nspire_math::format::AngleMode;

/// One field of the dialog.
pub struct Field {
	/// Its label (`N:`).
	pub label: &'static str,
	/// The variable it is stored in.
	pub variable: &'static str,
	/// The status lines while it has the keyboard.
	pub status: &'static str,
	/// The status line while a value is typed.
	pub editing: &'static str,
	/// The value of a new dialog.
	pub default: &'static str,
}

/// The fields in dialog order; the first five are solved by Enter, `PmtAt:` holds `0` (END) or `1` (BEGIN).
pub const FIELDS: [Field; 8] = [
	solved("N:", "tvm.n", "Number of Payments, N", "Edit Number of Payments, N"),
	solved("I(%):", "tvm.i", "Interest Rate, I(%)", "Edit Interest Rate, I(%)"),
	solved("PV:", "tvm.pv", "Present Value, PV", "Edit Present Value, PV"),
	solved("Pmt:", "tvm.pmt", "Payment, Pmt", "Edit Payment, Pmt"),
	solved("FV:", "tvm.fv", "Future Value, FV", "Edit Future Value, FV"),
	Field {
		label: "PpY:",
		variable: "tvm.ppy",
		status: "Edit Payments / Yr, PpY",
		editing: "Edit Payments / Yr, PpY",
		default: "1",
	},
	Field {
		label: "CpY:",
		variable: "tvm.cpy",
		status: "Edit Compound Periods / Yr, CpY",
		editing: "Edit Compound Periods / Yr, CpY",
		default: "1",
	},
	Field {
		label: "PmtAt:",
		variable: "tvm.pmtat",
		status: "Set Annuity, PmtAt",
		editing: "Set Annuity, PmtAt",
		default: "0",
	},
];

const fn solved(label: &'static str, variable: &'static str, status: &'static str, editing: &'static str) -> Field {
	Field {
		label,
		variable,
		status,
		editing,
		default: "0.",
	}
}

/// The status after a solve, two lines.
pub const STORED: &str = "Finance Solver info stored into\ntvm.n, tvm.i, tvm.pv, tvm.pmt, ...";

/// TI's errors when no value fits the others, for each of the five fields that Enter calculates.
pub const NO_SOLUTION: [&str; 5] = [
	"Domain error\n\nAn argument must be in a specified domain.",
	"No sign change.",
	"No solution found",
	"No solution found",
	"No solution found",
];

/// The values of a new dialog.
pub fn defaults() -> [String; 8] {
	FIELDS.map(|f| f.default.to_owned())
}

/// The values stored in a problem, defaults for the ones it lacks.
pub fn from_variables(vars: &[Variable]) -> [String; 8] {
	FIELDS.map(|f| {
		vars.iter()
			.find(|v| sym::same_name(&v.name, f.variable))
			.map_or_else(|| f.default.to_owned(), |v| v.value.clone())
	})
}

/// A field's text as a number: a typed one or an exact value (`1/3`, `√(2)`), but no variable.
pub fn number(text: &str) -> Option<f64> {
	use nspire_math::eval::{NoEnvironment, compile};
	decimal(text).or_else(|| {
		let value = nspire_math::parse(text).ok()?;
		let value = compile(&value, "", &NoEnvironment, AngleMode::Radian).ok()?;
		Some(value.eval(0.0)).filter(|x| x.is_finite())
	})
}

/// A typed number: TI's `−`, `ᴇ` (U+F000) and a trailing `.` are read.
pub fn decimal(text: &str) -> Option<f64> {
	text.trim()
		.replace(['\u{2212}', '-'], "-")
		.replace(['\u{F000}', 'E'], "e")
		.parse::<f64>()
		.ok()
		.filter(|x| x.is_finite())
}

/// Field `field` (0-4: N, I(%), PV, Pmt, FV) calculated from the others, in the form TI stores it; `None` when a
/// value does not read as a number or there is no solution.
pub fn solve(values: &[String; 8], field: usize) -> Option<String> {
	let n = |i: usize| if i == field { Some(0.0) } else { number(&values[i]) };
	let tvm = Tvm {
		n: n(0)?,
		i: n(1)?,
		pv: n(2)?,
		pmt: n(3)?,
		fv: n(4)?,
		ppy: n(5)?,
		cpy: n(6)?,
		begin: n(7)? != 0.0,
	};
	let x = match field {
		0 => tvm.periods(),
		// Without money every rate fits, and TI says that none does.
		1 if [tvm.pv, tvm.pmt, tvm.fv] == [0.0; 3] => return None,
		1 => tvm.interest()?,
		2 => tvm.present_value(),
		3 => tvm.payment(),
		4 => tvm.future_value(),
		_ => return None,
	};
	x.is_finite().then(|| full(x))
}

/// TI's full-precision form: 14 significant digits, `−` for minus, a trailing `.` on whole numbers, `ᴇ` beyond.
pub fn full(x: f64) -> String {
	if x == 0.0 {
		return "0.".to_owned();
	}
	let sign = if x < 0.0 { "\u{2212}" } else { "" };
	let s = format!("{:.13e}", x.abs());
	let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
	let exp: i32 = exp.parse().unwrap_or(0);
	let digits = mantissa.replace('.', "");
	let digits = digits.trim_end_matches('0');
	let body = match usize::try_from(exp) {
		Ok(e) if e < 14 => {
			let int: String = digits.chars().chain(std::iter::repeat('0')).take(e + 1).collect();
			format!("{int}.{}", digits.get(e + 1..).unwrap_or(""))
		}
		Err(_) if exp > -5 => format!("0.{}{digits}", "0".repeat((-exp - 1) as usize)),
		_ => format!("{}.{}\u{F000}{exp}", &digits[..1], &digits[1..]),
	};
	format!("{sign}{body}")
}

/// The eight `SetVariable` edits a solve makes, in name order (`sym` appends, and TI keeps them sorted).
pub fn edits(problem: usize, values: &[String; 8]) -> Vec<Edit> {
	let mut vars: Vec<Variable> = FIELDS
		.iter()
		.zip(values)
		.map(|(f, v)| {
			let mut v = v.trim().to_owned();
			// `decimal` also reads `-` and `e`, which TI's linear form spells `−` and `ᴇ`.
			if decimal(&v).is_some() {
				v = v.replace('-', "\u{2212}").replace(['e', 'E'], "\u{F000}");
			}
			let kind = if super::lists::is_number(&v) {
				VarKind::Number
			} else {
				VarKind::Expression
			};
			Variable::new(f.variable, kind, &v)
		})
		.collect();
	vars.sort_by(|a, b| a.name.cmp(&b.name));
	vars.into_iter()
		.map(|variable| Edit::SetVariable { problem, variable })
		.collect()
}

#[cfg(test)]
mod tests {
	use nspire_doc::{Document, NewApp};

	use super::*;

	/// 12.10's example: N 60, I(%) 5, PV 20000, Enter in Pmt.
	fn example() -> [String; 8] {
		let mut v = defaults();
		v[0] = "60".into();
		v[1] = "5".into();
		v[2] = "20000".into();
		v
	}

	#[test]
	fn solves_like_ti() {
		let v = example();
		assert_eq!(solve(&v, 3).as_deref(), Some("\u{2212}1056.5636905448"));
		let mut paid = v.clone();
		paid[3] = "\u{2212}1056.5636905448".into();
		assert_eq!(solve(&paid, 0).and_then(|s| number(&s)).map(f64::round), Some(60.0));
		assert_eq!(
			solve(&paid, 1).and_then(|s| number(&s)).map(|x| (x * 1e6).round()),
			Some(5e6)
		);
		assert_eq!(solve(&v, 7), None);
		assert_eq!(solve(&defaults(), 1), None);
		let mut none = defaults();
		(none[1], none[2]) = ("5".into(), "100".into());
		assert_eq!((solve(&none, 0), solve(&none, 3)), (None, None));
		let mut bad = v;
		bad[2] = "x".into();
		assert_eq!(solve(&bad, 3), None);
	}

	/// A value read with `-` or `e` is stored in TI's linear form, so the Calculator reads the number that was solved.
	#[test]
	fn typed_values_stored_in_ti_form() {
		let mut v = example();
		v[0] = " 6e1 ".into();
		v[2] = "-2E4".into();
		let stored: Vec<(String, String)> = edits(0, &v)
			.into_iter()
			.filter_map(|e| match e {
				Edit::SetVariable { variable, .. } => Some((variable.name, variable.value)),
				_ => None,
			})
			.collect();
		let get = |n: &str| stored.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
		assert_eq!(get("tvm.n"), Some("6\u{F000}1"));
		assert_eq!(get("tvm.pv"), Some("\u{2212}2\u{F000}4"));
		assert_eq!(get("tvm.i"), Some("5"));
	}

	#[test]
	fn exact_values_count_as_numbers() {
		assert_eq!(number("\u{2212}1/4"), Some(-0.25));
		assert_eq!(number("√(2)"), Some(2f64.sqrt()));
		for no in ["", "abc", "3+\u{F02F}", "{1,2}", "1/0"] {
			assert_eq!(number(no), None, "{no}");
		}
		for (typed, value, kind) in [
			("√(2)", "√(2)", VarKind::Expression),
			("e^(2)", "e^(2)", VarKind::Expression),
			("1/3", "1/3", VarKind::Number),
			("-2E4", "\u{2212}2\u{F000}4", VarKind::Number),
			("0.", "0.", VarKind::Number),
		] {
			let mut v = example();
			v[2] = typed.into();
			let stored = edits(0, &v).into_iter().find_map(|e| match e {
				Edit::SetVariable { variable, .. } if variable.name == "tvm.pv" => {
					Some((variable.value, variable.kind))
				}
				_ => None,
			});
			assert_eq!(stored, Some((value.to_owned(), kind)), "{typed}");
		}
	}

	#[test]
	fn full_precision_form() {
		assert_eq!(full(60.0), "60.");
		assert_eq!(full(0.05), "0.05");
		assert_eq!(full(-2.5), "\u{2212}2.5");
		assert_eq!(full(1.0 / 3.0), "0.33333333333333");
		assert_eq!(full(1.5e20), "1.5\u{F000}20");
		assert_eq!(number("0."), Some(0.0));
		assert_eq!(number("\u{2212}1.5\u{F000}2"), Some(-150.0));
	}

	#[test]
	fn stores_reloads_and_undoes() {
		let mut doc = Document::new(NewApp::Calculator);
		doc.clear_history();
		let mut v = example();
		v[3] = solve(&v, 3).expect("solved");
		doc.begin("Finance Solver");
		for e in edits(0, &v) {
			doc.apply(e).expect("stored");
		}
		doc.commit();
		let xml = doc
			.problem(0)
			.expect("problem")
			.element()
			.child("sym")
			.expect("sym")
			.to_xml();
		let e = |n: &str, val: &str| format!("<e t=\"3\" f=\"0\" c=\"0\"><n>{n}</n><v>{val}</v></e>");
		let want = format!(
			"<sym>{}{}{}{}{}{}{}{}</sym>",
			e("tvm.cpy", "1"),
			e("tvm.fv", "0."),
			e("tvm.i", "5"),
			e("tvm.n", "60"),
			e("tvm.pmt", "\u{2212}1056.5636905448"),
			e("tvm.pmtat", "0"),
			e("tvm.ppy", "1"),
			e("tvm.pv", "20000"),
		);
		assert_eq!(xml, want);
		assert_eq!(from_variables(&doc.problem(0).expect("problem").variables()), v);
		doc.undo().expect("undo");
		assert_eq!(
			from_variables(&doc.problem(0).expect("problem").variables()),
			defaults()
		);
		assert!(doc.problem(0).expect("problem").variable("tvm.n").is_none());
	}
}
