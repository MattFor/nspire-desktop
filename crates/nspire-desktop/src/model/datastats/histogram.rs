//! A histogram's bars, scales and normal curve.

use nspire_doc::apps::{DataStats, HistogramScale, NormalPdf};

use super::{Column, MAX_BINS, counts, equal_bins, find, pairs, summary, whole};

/// A bar: its edges and its cases.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bin {
	/// The left edge, a part of the bar.
	pub lo: f64,
	/// The right edge, where the next bar starts.
	pub hi: f64,
	/// How many values lie in it, or the sum of the page's summary list over them.
	pub cases: f64,
}

/// Bars of `width` from `edge` to the last one with data.
pub fn equal(values: &[f64], [width, edge, _]: [f64; 3]) -> Vec<Bin> {
	let at = |b: usize| edge + b as f64 * width;
	counts(values, width, edge)
		.into_iter()
		.enumerate()
		.map(|(b, cases)| Bin {
			lo: at(b),
			hi: at(b + 1),
			cases: cases as f64,
		})
		.collect()
}

/// Bars between the boundaries `edges` (Variable Bin Width), or what TI says of a list that does not fit (strings 86
/// and 87): the lowest boundary is at or below all data and the highest above them (0x180c8bf60 **[TI]**).
pub fn variable(values: &[f64], edges: &[f64]) -> Result<Vec<Bin>, &'static str> {
	let ends = |v: &[f64]| {
		v.iter()
			.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)))
	};
	let ((lo, hi), (first, last)) = (ends(values), ends(edges));
	if !(first <= lo && hi < last) || edges.len() > MAX_BINS {
		return Err("Data/Bin location mismatch.");
	}
	if !edges.windows(2).all(|w| w[0] < w[1]) {
		return Err("Bin listing is not ascending.");
	}
	let mut bins: Vec<Bin> = edges
		.windows(2)
		.map(|w| Bin {
			lo: w[0],
			hi: w[1],
			cases: 0.0,
		})
		.collect();
	for v in values {
		bins[edges.partition_point(|e| e <= v) - 1].cases += 1.0;
	}
	Ok(bins)
}

/// The bars of the page as sums of its summary list, if it has one: a bar's cases become the list's values beside them.
pub fn sums(mut bins: Vec<Bin>, columns: &[Column], page: &DataStats) -> Vec<Bin> {
	let (Some(x), Some(list)) = (find(columns, page.binned()), summary(columns, page)) else {
		return bins;
	};
	bins.iter_mut().for_each(|b| b.cases = 0.0);
	for (v, amount) in pairs(x, list) {
		// A value on an edge belongs to the bar it starts, also after rounding.
		let bin = bins.partition_point(|b| b.lo <= v + 1e-9 * (b.hi - b.lo));
		if let Some(b) = bin.checked_sub(1).and_then(|i| bins.get_mut(i)) {
			b.cases += amount;
		}
	}
	bins
}

/// The bars of the page's histogram of `x`: by its list of boundaries, else equal ones of its stored width.
pub fn of_page(columns: &[Column], page: &DataStats, x: &Column) -> Result<Vec<Bin>, &'static str> {
	let values: Vec<f64> = x.numbers().collect();
	let plot = page.plots.first();
	if let Some(list) = plot.and_then(|p| p.bin_list.as_deref()) {
		let edges: Vec<f64> = find(columns, Some(list)).map_or(Vec::new(), |c| c.numbers().collect());
		return variable(&values, &edges).map(|bins| sums(bins, columns, page));
	}
	let bins = match plot.and_then(|p| p.bins) {
		Some([width, _, alignment]) => equal_bins(&values, width, alignment),
		None => super::bins(&values),
	};
	let bars = bins.map_or(Vec::new(), |b| equal(&values, b));
	Ok(sums(bars, columns, page))
}

/// The window `[bars, counts]` for the axes of `page`: a lying histogram counts on the horizontal axis.
pub fn on_axes<T>(page: &DataStats, [bars, counts]: [T; 2]) -> [T; 2] {
	if page.lying() { [counts, bars] } else { [bars, counts] }
}

/// How high the axis `scale` draws `bin`, one of bars that hold `total` cases.
pub fn height(scale: HistogramScale, bin: &Bin, total: f64) -> f64 {
	let part = if total == 0.0 { 0.0 } else { bin.cases / total };
	match scale {
		HistogramScale::Frequency => bin.cases,
		HistogramScale::Percent => 100.0 * part,
		HistogramScale::Density => part / (bin.hi - bin.lo),
	}
}

/// All cases of `bins`.
pub fn total(bins: &[Bin]) -> f64 {
	bins.iter().map(|b| b.cases).sum()
}

/// The window of `bins` (0x180bff780 **[TI]**): half a width before the multiple of the width at or below the first
/// edge, and a width and a half past the one at or below the last edge; 1.15 times the highest bar. The width is the
/// narrowest bar's.
pub fn window(bins: &[Bin], scale: HistogramScale) -> Option<([f64; 2], [f64; 2])> {
	let (first, last) = (bins.first()?, bins.last()?);
	let width = bins.iter().map(|b| b.hi - b.lo).fold(f64::INFINITY, f64::min);
	let n = total(bins);
	let highest = bins.iter().map(|b| height(scale, b, n)).fold(0.0, f64::max);
	let bars = [0.0, 1.15 * if highest > 0.0 { highest } else { 1.0 }];
	Some((
		[
			(whole(first.lo / width) - 0.5) * width,
			(whole(last.hi / width) + 1.5) * width,
		],
		bars,
	))
}

/// The vertical window of a bar chart of sums: the sums and zero, and a tenth of that range at each end **[TI]**.
pub fn around(sums: &[f64]) -> [f64; 2] {
	let (lo, hi) = sums
		.iter()
		.fold((0.0, 0.0), |(a, b), &v| (f64::min(a, v), f64::max(b, v)));
	let room = if hi > lo { (hi - lo) / 10.0 } else { 1.0 };
	[lo - room, hi + room]
}

/// The height of the normal curve `[mean, sd, factor]` at `v`.
pub fn bell([mean, sd, factor]: [f64; 3], v: f64) -> f64 {
	let z = (v - mean) / sd;
	factor * (-0.5 * z * z).exp() / (sd * std::f64::consts::TAU.sqrt())
}

/// The normal curve over bars of `width`, and the factor its density is drawn with (0x180c88340 **[TI]**): cases ×
/// width for frequency, 100 × width for percent. `None` for data without a deviation.
pub fn normal(values: &[f64], width: f64, scale: HistogramScale) -> Option<(NormalPdf, f64)> {
	let n = values.len() as f64;
	let mean = values.iter().sum::<f64>() / n;
	let sd = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
	let times = |v: f64| match v {
		1.0 => String::new(),
		v if v.fract() == 0.0 => format!("{v:.0}*"),
		v => format!("{v:.2}*"),
	};
	let (factor, text) = match scale {
		HistogramScale::Frequency => (n * width, times(n * width)),
		HistogramScale::Percent => (100.0 * width, format!("100*{}", times(width))),
		HistogramScale::Density => (1.0, String::new()),
	};
	let usable = values.len() > 1 && mean.is_finite() && sd.is_finite() && sd > 0.0 && factor.is_finite();
	usable.then_some((NormalPdf { mean, sd, factor: text }, factor))
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The histogram of run 9 on its three scales and with the boundaries 0, 2, 3, 6, 12.
	#[test]
	fn bars_are_tis() {
		let data = [1.0, 2.0, 2.0, 3.0, 3.0, 3.0, 4.0, 5.0, 10.0];
		let near = |a: ([f64; 2], [f64; 2]), b: [f64; 4]| {
			let a = [a.0[0], a.0[1], a.1[0], a.1[1]];
			assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3), "{a:?} {b:?}");
		};
		let bins = equal(&data, [1.0, 1.0, 0.0]);
		near(
			window(&bins, HistogramScale::Frequency).expect("window"),
			[0.5, 12.5, 0.0, 3.45],
		);
		near(
			window(&bins, HistogramScale::Percent).expect("window"),
			[0.5, 12.5, 0.0, 38.333],
		);
		near(
			window(&bins, HistogramScale::Density).expect("window"),
			[0.5, 12.5, 0.0, 0.38333],
		);
		let bins = variable(&data, &[0.0, 2.0, 3.0, 6.0, 12.0]).expect("bins");
		assert_eq!(bins.iter().map(|b| b.cases).collect::<Vec<_>>(), [1.0, 2.0, 5.0, 1.0]);
		near(
			window(&bins, HistogramScale::Frequency).expect("window"),
			[-0.5, 13.5, 0.0, 5.75],
		);
		// The last boundary is above the data, the first may be the lowest value.
		assert!(variable(&data, &[1.0, 11.0]).is_ok());
		for edges in [&[0.0, 10.0][..], &[2.0, 12.0], &[]] {
			assert_eq!(variable(&data, edges), Err("Data/Bin location mismatch."));
		}
		assert_eq!(
			variable(&data, &[0.0, 3.0, 3.0, 12.0]),
			Err("Bin listing is not ascending.")
		);
		assert!(window(&[], HistogramScale::Frequency).is_none());
	}

	#[test]
	fn normal_curve_is_tis() {
		let data = [1.0, 2.0, 2.0, 3.0, 3.0, 3.0, 4.0, 5.0, 10.0];
		let label = |w, s| normal(&data, w, s).expect("curve").0.label();
		assert_eq!(label(1.0, HistogramScale::Frequency), "9*normPdf(x,3.66667,2.64575)");
		assert_eq!(
			label(0.25, HistogramScale::Frequency),
			"2.25*normPdf(x,3.66667,2.64575)"
		);
		assert_eq!(label(1.0, HistogramScale::Percent), "100*normPdf(x,3.66667,2.64575)");
		assert_eq!(label(2.0, HistogramScale::Percent), "100*2*normPdf(x,3.66667,2.64575)");
		assert_eq!(label(2.0, HistogramScale::Density), "normPdf(x,3.66667,2.64575)");
		for flat in [&[][..], &[3.0], &[3.0, 3.0]] {
			assert!(normal(flat, 1.0, HistogramScale::Density).is_none());
		}
	}
}
