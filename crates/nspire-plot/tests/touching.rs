//! A curve that only touches the axis or another curve has a zero or an intersection there.

use nspire_plot::{Interest, locate};

fn near(got: Option<f64>, want: f64) -> bool {
	got.is_some_and(|x| (x - want).abs() < 1e-5)
}

#[test]
fn a_double_root_is_a_zero() {
	let mut failures = Vec::new();
	let mut check = |name: &str, f: &dyn Fn(f64) -> f64, lo: f64, hi: f64, want: f64| {
		let got = locate(Interest::Zero, f, None, lo, hi);
		if !near(got, want) {
			failures.push(format!("{name} from {lo} to {hi}: {got:?}, not {want}"));
		}
	};
	let square = |x: f64| (x - 2.0).powi(2);
	check("(x-2)^2", &square, 1.0, 3.0, 2.0);
	check("(x-2)^2", &square, 1.0, 3.3, 2.0);
	check("(x-2)^2", &square, 0.7, 4.1, 2.0);
	check("x^3-3x-2", &|x| x.powi(3) - 3.0 * x - 2.0, -1.7, 0.4, -1.0);
	check("1+cos(x)", &|x| 1.0 + x.cos(), 2.0, 4.0, std::f64::consts::PI);
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_tangent_meets_its_curve() {
	let (parabola, tangent) = (|x: f64| x * x, |x: f64| 2.0 * x - 1.0);
	let got = locate(Interest::Intersection, &parabola, Some(&tangent), 0.3, 2.0);
	assert!(near(got, 1.0), "{got:?}");
}

#[test]
fn a_curve_that_stays_above_the_axis_has_none() {
	assert_eq!(
		locate(Interest::Zero, &|x| (x - 2.0).powi(2) + 1e-6, None, 1.0, 3.3),
		None
	);
	assert_eq!(locate(Interest::Zero, &|x| 1.0 / x.abs(), None, -1.0, 1.3), None);
}

#[test]
fn a_zero_at_the_end_of_the_domain_is_a_zero() {
	let half_circle = |x: f64| (4.0 - x * x).sqrt();
	let got = locate(Interest::Zero, &half_circle, None, 1.3, 2.7);
	assert!(near(got, 2.0), "√(4-x^2) from 1.3 to 2.7: {got:?}");
	let got = locate(Interest::Zero, &|x: f64| (x - 2.0).sqrt(), None, 1.0, 3.0);
	assert!(near(got, 2.0), "√(x-2) from 1 to 3: {got:?}");
	assert_eq!(locate(Interest::Zero, &|x: f64| 1.0 + x.sqrt(), None, -1.0, 1.0), None);
}
