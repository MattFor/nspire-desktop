//! A statistical test drawn on a Data & Statistics page (Shade P Value in Lists & Spreadsheet's test dialogs): the
//! curve of its statistic with the P value shaded.

use nspire_doc::apps::StatCurve;

/// A test's result on the curve of its statistic.
#[derive(Debug, Clone, PartialEq)]
pub struct Test {
	/// The curve: 14 normal, 15 t, 16 χ², 17 F.
	pub curve: u32,
	/// The curve's parameters (degrees of freedom; 0 and 1 for the normal).
	pub params: Vec<f64>,
	/// What the P value covers.
	pub shade: Vec<[f64; 2]>,
	/// TI's two lines: `t = 1.7321` and `PVal = 0.2254`.
	pub label: String,
	/// `[xmin, xmax, ymin, ymax]` of a new page.
	pub window: [f64; 4],
}

/// The test of `FunctionSubType` `subtype` (18 to 25) on plain values, one per argument of its command; none when
/// the command has no result for them.
pub fn test(subtype: u32, args: &[String]) -> Option<Test> {
	let (_, command, _, _, axis) = StatCurve::names(subtype).filter(|_| subtype >= 18)?;
	let results = nspire_cas::commands::plain::statistics(command, args)?;
	let get = |name: &str| {
		let found = results.iter().find(|(n, _)| n == name);
		found.map(|r| r.1).filter(|v| v.is_finite())
	};
	let (stat, p) = (get(axis)?, get("PVal")?);
	let (curve, params) = match axis {
		"z" => (14, vec![0.0, 1.0]),
		"t" => (15, vec![get("df")?]),
		"χ²" => (16, vec![get("df")?]),
		_ => (17, vec![get("dfNumer")?, get("dfDenom")?]),
	};
	let hypothesis = StatCurve {
		subtype,
		params: args.to_vec(),
		label: String::new(),
		shade: None,
	}
	.hypothesis()
	.and_then(super::datastats::number)
	.unwrap_or(0.0);
	let (below, above) = ([f64::NEG_INFINITY, stat], [stat, f64::INFINITY]);
	let shade = match curve {
		16 => vec![above],
		_ if hypothesis > 0.0 => vec![above],
		_ if hypothesis < 0.0 => vec![below],
		// Half of the P value on each side.
		17 => {
			use nspire_cas::commands::distributions::{f_cdf_at, inv_f};
			let (a, b) = (params[0], params[1]);
			let lower = f_cdf_at(stat, a, b);
			if lower < 0.5 {
				vec![below, [1.0 / inv_f(lower, b, a), f64::INFINITY]]
			} else {
				vec![[f64::NEG_INFINITY, inv_f(p / 2.0, a, b)], above]
			}
		}
		_ => vec![[f64::NEG_INFINITY, -stat.abs()], [stat.abs(), f64::INFINITY]],
	};
	super::datastats::density(curve, &params, 0.0)?;
	// TI's own windows, whatever the degrees of freedom are.
	let window = match curve {
		14 => [-3.0, 3.0, 0.0, 0.5],
		15 => [-5.0, 5.0, 0.0, 0.45],
		16 => [0.0, 15.0, 0.0, 0.5],
		_ => [0.0, 10.0, 0.0, 1.0],
	};
	let fixed = |v: f64| nspire_plot::number(v, 4);
	Some(Test {
		curve,
		params,
		shade,
		label: format!("{axis} = {}\nPVal = {}", fixed(stat), fixed(p)),
		window,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn run(subtype: u32, args: &[&str]) -> Test {
		let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
		test(subtype, &args).unwrap()
	}

	#[test]
	fn a_test_gives_ti_s_labels_window_and_shade() {
		// TI's own pages for these two.
		let t = run(19, &["1", "{1,2,3}", "1", "0"]);
		assert_eq!(t.label, "t = 1.7321\nPVal = 0.2254");
		assert_eq!(
			(t.curve, &t.params[..], t.window),
			(15, &[2.0][..], [-5.0, 5.0, 0.0, 0.45])
		);
		assert_eq!(t.shade.len(), 2);
		let z = run(18, &["2", "1", "{1,2,3,4,5}", "1", "0"]);
		assert_eq!(z.label, "z = 2.2361\nPVal = 0.0253");
		assert_eq!(z.window, [-3.0, 3.0, 0.0, 0.5]);
		let one = run(18, &["2", "1", "{1,2,3,4,5}", "1", "-1"]);
		assert_eq!(one.shade.len(), 1);
		assert_eq!(one.shade[0][0], f64::NEG_INFINITY);
		let gof = run(24, &["{16,25,22,8,10}", "{16.2,21.6,16.2,14.4,12.6}", "4"]);
		assert_eq!((gof.curve, &gof.params[..]), (16, &[4.0][..]));
		assert_eq!(gof.window, [0.0, 15.0, 0.0, 0.5]);
		assert!(gof.label.starts_with("χ² = "));
		let f = run(25, &["2", "5", "1", "9", "1"]);
		assert_eq!((f.curve, &f.params[..]), (17, &[4.0, 8.0][..]));
		assert_eq!(f.window, [0.0, 10.0, 0.0, 1.0]);
		// Two-sided: both tails, each with half of the P value. TI shades below 0.644 and above 1.5532 for these lists.
		let tails = |lists: [&str; 2]| {
			let f = run(25, &[lists[0], lists[1], "1", "1", "0"]);
			let cdf = |x| nspire_cas::commands::distributions::f_cdf_at(x, f.params[0], f.params[1]);
			let p: f64 = f.label.rsplit(' ').next().unwrap().parse().unwrap();
			let ([low, a], [b, high]) = (f.shade[0], f.shade[1]);
			assert_eq!((low, high), (f64::NEG_INFINITY, f64::INFINITY));
			assert!(
				(cdf(a) - p / 2.0).abs() < 1e-4 && (1.0 - cdf(b) - p / 2.0).abs() < 1e-4,
				"{f:?}"
			);
			(a, b)
		};
		let (one, two, long) = ("{1,3,4,6,8}", "{2,2,5,5,7}", "{1,2,3,4,5,6,7,9}");
		let (a, b) = tails([one, two]);
		assert!((a - 0.6438).abs() < 1e-3 && (b - 1.5532).abs() < 1e-3, "{a} {b}");
		tails([two, one]);
		tails([long, two]);
		tails([two, long]);
		// The pooled flag follows the hypothesis.
		let pooled = run(21, &["{1,2,3}", "{2,3,5}", "1", "1", "1", "1"]);
		assert_eq!((pooled.shade.len(), &pooled.params[..]), (1, &[4.0][..]));
		assert_eq!(test(19, &["1".into(), "xs".into()]), None);
		assert_eq!(test(14, &["0".into(), "1".into()]), None);
	}
}
