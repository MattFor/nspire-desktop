//! Regressions over years, P values far out in a tail and dates, against values worked out exactly.

use nspire_cas::{Cas, GiacCas};
use nspire_math::eval::{NoEnvironment, Value, evaluate};
use nspire_math::format::{CalculationMode, DisplaySettings};
use nspire_math::parse;

/// The number each expression of `shown` has after the entries `first`.
fn numbers(first: &[&str], shown: &[&str]) -> Vec<f64> {
	let mut cas = GiacCas::new();
	let s = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	let mut run = |text: &str| {
		let entry = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
		cas.evaluate(&entry, &s)
			.unwrap_or_else(|e| panic!("{text}: {}", e.display()))
	};
	for text in first {
		run(text);
	}
	let number = |text: &&str| {
		let v = evaluate(&run(text).full, &NoEnvironment, &s).unwrap_or_else(|e| panic!("{text}: {e:?}"));
		match v {
			Value::Number(n) => n.to_f64(),
			_ => f64::NAN,
		}
	};
	shown.iter().map(number).collect()
}

fn check(name: &str, got: &[f64], want: &[f64], failures: &mut Vec<String>) {
	if got.iter().zip(want).any(|(g, w)| (g - w).abs() > 1e-5 * w.abs()) {
		failures.push(format!("{name}: got {got:?}, exact {want:?}"));
	}
}

#[test]
fn polynomials_over_years_fit_the_data() {
	let data = [
		"xs:=seq(n,n,2000,2020)",
		"ys:={282.2,285,287.6,290.1,292.8,295.5,298.4,301.2,304.1,306.8,309.3,311.6,313.9,316.1,318.4,320.7,323.1,325.1,\
		 326.8,328.3,331.5}",
	];
	let mut failures = Vec::new();
	for (command, shown, want) in [
		(
			"QuadReg xs,ys",
			&["stat.a", "stat.b"][..],
			&[-0.025_513_388_2, 105.029_015][..],
		),
		(
			"CubicReg xs,ys",
			&["stat.a", "stat.b", "stat.c"],
			&[-0.000_802_841_5, 4.815_621, -9_625.598],
		),
		("QuartReg xs,ys", &["stat.a", "stat.b"], &[0.000_208_111_5, -1.674_020]),
	] {
		let entries: Vec<&str> = data.into_iter().chain([command]).collect();
		check(command, &numbers(&entries, shown), want, &mut failures);
	}
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn small_tails_keep_their_digits() {
	let mut failures = Vec::new();
	for (first, shown, want) in [
		(&[][..], "normCdf(8,\u{221E})", 6.220_961e-16),
		(&[], "\u{3C7}\u{B2}Cdf(80,\u{221E},4)", 1.741_825e-16),
		(
			&["\u{3C7}\u{B2}GOF {100,20,30},{50,50,50},2"],
			"stat.PVal",
			3.139_133e-17,
		),
		(&["zTest 0,1,9,1,1"], "stat.PVal", 1.128_588e-19),
	] {
		let name = first.first().copied().unwrap_or(shown);
		check(name, &numbers(first, &[shown]), &[want], &mut failures);
	}
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn us_dates_in_the_year_2000_count_days() {
	let mut failures = Vec::new();
	for (entry, want) in [
		("dbd(1.0100,1.0200)", 1.0),
		("dbd(6.1500,7.1500)", 30.0),
		("dbd(12.3199,1.0100)", 1.0),
	] {
		match std::panic::catch_unwind(|| numbers(&[], &[entry])) {
			Ok(got) => check(entry, &got, &[want], &mut failures),
			Err(_) => failures.push(format!("{entry}: an error, not {want}")),
		}
	}
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn equal_numbers_count_whatever_their_form() {
	let shown = [
		"countIf({1,2,3.},3)",
		"countIf({3,3,2},3.)",
		"countIf({0.5,1/2,1},0.5)",
		"sumIf({1,2.,2},2,{10,20,30})",
	];
	assert_eq!(numbers(&[], &shown), [1.0, 2.0, 2.0, 50.0]);
}
