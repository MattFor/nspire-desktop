//! The TI compatibility mode in both states. It is one switch for the whole process, so this file holds one test and
//! no other test turns it on.

use nspire_cas::{Cas, GiacCas, compat};
use nspire_math::{format::DisplaySettings, parse, to_linear};

/// Entry, the right answer, the mode's answer: TI 6.3's (its math server, 2026-12-22) where no line says otherwise.
const ROWS: &[(&str, f64, f64)] = &[
	("χ²Cdf(0,1000000,1000000)", 0.500_188_063, 0.330_055_255),
	("χ²Cdf(1000000,2000000,1000000)", 0.499_811_937, 0.669_944_745),
	("χ²Cdf(0,100000,100000)", 0.500_594_708, 0.498_346_863),
	("χ²Cdf(0,999000,1000000)", 0.239_823_268, 0.239_822_941),
	("FCdf(0,1,1000000,1000000)", 0.5, 0.517_370_326),
	("FCdf(0,0.999,1000000,1000000)", 0.308_449_516, 0.308_450_233),
	("FCdf(1,2,1000000,1000000)", 0.5, 0.482_629_674),
	("FCdf(0,1,200000,1000000)", 0.500_307_106, 0.500_491_225),
	("binomCdf(999999,0.5,0,499999)", 0.5, 0.482_629_674),
	// TI's probability is below zero here.
	("binomCdf(999999,0.5,499990,500010)", 0.016_754_343, -0.005_869_122_5),
	("poissCdf(100000,0,99999)", 0.499_579_8, 0.513_161_55),
	("poissCdf(100000,99990,100010)", 0.026_488, 0.019_353_735),
	("poissCdf(100,0,100)", 0.526_562_203, 0.526_562_203),
	("invχ²(0.5,1000000)", 999_999.333, 1_000_110.13),
	("invBinom(0.5,32767,0.5)", 16383.0, 16384.0),
	("invBinom(0.5,100001,0.5)", 50000.0, 50001.0),
	// The mode is wrong here too, but not as TI (0.999913 and 399.341).
	("invF(0.5,1000000,1000000)", 1.0, 1.000_051_483),
	("10^6*tCdf(0,0.001,1999999)", 398.942_28, 398.959_797),
	// Everyday ones are the same in both.
	("χ²Cdf(0,3.84,1)", 0.949_956_5, 0.949_956_5),
	("tCdf(0,2,1000)", 0.477_114_827, 0.477_114_831),
	("binomCdf(20,0.3,2,5)", 0.408_733_7, 0.408_733_7),
];

#[test]
fn both_states() {
	let mut cas = GiacCas::new();
	let mut answer = |entry: &str| {
		let node = parse(&entry.replace("FCdf", "\u{f021}Cdf").replace("invF", "inv\u{f021}")).unwrap();
		let value = cas.evaluate(&node, &DisplaySettings::default()).unwrap().value;
		to_linear(&value).replace('\u{2212}', "-").parse::<f64>().unwrap()
	};
	let mut wrong = Vec::new();
	for ti in [false, true, false] {
		compat::set(ti);
		for &(entry, right, theirs) in ROWS {
			let (got, want) = (answer(entry), if ti { theirs } else { right });
			if (got - want).abs() > 1e-6 * want.abs().max(1.0) {
				wrong.push(format!("{entry} (mode {ti}): {got}, not {want}"));
			}
		}
	}
	assert!(wrong.is_empty(), "{}", wrong.join("\n"));
	// Absurd degrees of freedom end soon, whatever they give.
	let start = std::time::Instant::now();
	for entry in ["χ²Cdf(0,5ᴇ17,1ᴇ18)", "χ²Cdf(0,1,1ᴇ300)", "\u{f021}Cdf(0,1,1ᴇ300,1ᴇ300)"] {
		let _ = cas.evaluate(&parse(entry).unwrap(), &DisplaySettings::default());
	}
	assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
