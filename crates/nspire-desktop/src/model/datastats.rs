//! Data & Statistics without widgets: the problem's lists as the page plots them.

use nspire_cas::commands::distributions::inv_phi;
use nspire_cas::commands::stats;
use nspire_doc::apps::{AxisVar, CATEGORY_COLOURS, DataStats, PlotKind, PlotSpec};
use nspire_doc::sym::{VarKind, Variable};
use nspire_math::eval::{NoEnvironment, Value};
use nspire_math::format::DisplaySettings;

/// One case of a list.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
	/// A number.
	Num(f64),
	/// A category (a string, or anything that is not a number).
	Cat(String),
	/// `_`.
	Void,
}

/// A list the page can plot.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
	/// The variable's name as stored.
	pub name: String,
	/// Its cases in order.
	pub items: Vec<Item>,
}

impl Column {
	/// Numeric data: at least one number and no category (TI plots the rest as categories).
	pub fn is_numeric(&self) -> bool {
		self.items.iter().any(|i| matches!(i, Item::Num(_))) && !self.items.iter().any(|i| matches!(i, Item::Cat(_)))
	}

	/// The numbers, voids left out.
	fn numbers(&self) -> impl Iterator<Item = f64> + '_ {
		self.items
			.iter()
			.filter_map(|i| if let Item::Num(v) = i { Some(*v) } else { None })
	}

	/// Case `i` as text: a category, a number as TI shows it, empty for a void.
	fn text(&self, i: usize) -> Option<String> {
		Some(match self.items.get(i)? {
			Item::Cat(s) => s.clone(),
			Item::Num(v) => nspire_plot::number(*v, 6),
			Item::Void => String::new(),
		})
	}

	/// The categories in order of first appearance.
	pub fn categories(&self) -> Vec<String> {
		let mut seen = std::collections::HashSet::new();
		(0..self.items.len())
			.filter_map(|i| self.text(i))
			.filter(|t| !t.is_empty() && seen.insert(t.clone()))
			.collect()
	}

	fn axis_var(&self) -> AxisVar {
		AxisVar {
			name: self.name.clone(),
			categories: if self.is_numeric() {
				Vec::new()
			} else {
				self.categories()
			},
		}
	}
}

fn item(v: &Value) -> Item {
	match v {
		Value::Number(n) => {
			let x = n.to_f64();
			if x.is_finite() { Item::Num(x) } else { Item::Void }
		}
		Value::Str(s) => Item::Cat(s.clone()),
		Value::Void => Item::Void,
		other => Item::Cat(format!("{other:?}")),
	}
}

/// The list of a stored value (`{1,2,−3.5}`, `{"a","b"}`), if it evaluates to one.
pub fn items(value: &str) -> Option<Vec<Item>> {
	let node = nspire_math::parse(value).ok()?;
	match nspire_math::eval::evaluate(&node, &NoEnvironment, &DisplaySettings::default()).ok()? {
		Value::List(v) => Some(v.iter().map(item).collect()),
		_ => None,
	}
}

/// The problem's lists, sorted by name as the variable list on an axis shows them. Hidden variables are left out.
pub fn columns(vars: &[Variable]) -> Vec<Column> {
	let mut out: Vec<Column> = vars
		.iter()
		.filter(|v| v.kind == VarKind::List && !v.is_hidden())
		.filter_map(|v| {
			Some(Column {
				name: v.name.clone(),
				items: items(&v.value)?,
			})
		})
		.collect();
	out.sort_by_key(|c| c.name.to_lowercase());
	out
}

fn find<'c>(columns: &'c [Column], name: Option<&str>) -> Option<&'c Column> {
	let name = name?;
	columns.iter().find(|c| nspire_doc::sym::same_name(&c.name, name))
}

/// TI's prompt on an axis without a variable.
pub const ADD_VARIABLE: &str = "Click to add variable";
/// TI's message when the problem has no list.
pub const NO_LISTS: &str = "No lists in this problem";
/// The first row of an axis's variable list once the axis has a variable: takes it off.
pub const NONE: &str = "<none>";
/// The handheld page in pixels; the plot sits above and right of the axis bands.
const PAGE: (f64, f64) = (318.0, 212.0);
/// An axis band without a variable, and the horizontal band with one (TI's 20 and 42 px).
const BAND: f64 = 20.0;
const BAND_X: f64 = 42.0;
/// The vertical band beside rows of categories.
const BAND_SPLIT: f64 = 41.0;
/// The vertical band beside the value labels of a scatter plot (TI's 48 for two-digit labels).
const BAND_SCATTER: f64 = 48.0;
/// TI's dot radius for a few cases, in handheld pixels.
const RADIUS: f64 = 6.0;
/// The case plot labels its dots only up to this many cases.
// ponytail: TI's behaviour with many cases is not observed; a label per case past this is unreadable anyway.
const MAX_NOTES: usize = 200;

/// The cases where both lists hold a number, in list order (a longer list's extra cases are left out).
fn pairs(x: &Column, y: &Column) -> Vec<(f64, f64)> {
	x.items
		.iter()
		.zip(&y.items)
		.filter_map(|p| match p {
			(Item::Num(a), Item::Num(b)) => Some((*a, *b)),
			_ => None,
		})
		.collect()
}

/// The value range of a numeric axis with TI's margin around the data: a tenth of the range at each end.
pub fn data_range(values: impl IntoIterator<Item = f64>) -> Option<(f64, f64)> {
	let (lo, hi) = values
		.into_iter()
		.filter(|v| v.is_finite())
		.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
	if lo > hi {
		return None;
	}
	// ponytail: one distinct value pads by a tenth of its size; TI's rule for it is not observed yet.
	let pad = if hi > lo {
		(hi - lo) / 10.0
	} else {
		lo.abs().max(1.0) / 10.0
	};
	Some((lo - pad, hi + pad))
}

/// Histogram bins as TI chooses them: width, first edge and the number of bins that hold data.
pub fn bins(values: &[f64]) -> Option<(f64, f64, usize)> {
	let (lo, hi) = values
		.iter()
		.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
	if lo > hi {
		return None;
	}
	// ponytail: a 1-2-5 width near a sixth of the data range fits TI's one observed case (1 to 7: width 1, edge 1);
	// replace with TI's rule once run 3 shows more data.
	let width = if hi > lo {
		nspire_plot::tick_step(hi - lo, 8.5 * 6.0)
	} else {
		1.0
	};
	let edge = lo;
	let count = ((hi - edge) / width).floor() as usize + 1;
	Some((width, edge, count))
}

/// The plot of type `kind` for these variables, as the edit writes it: the case plot without variables, else a
/// one-variable plot of a numeric x (a dot plot for the case plot's kind), split by a string list on y, or a
/// scatter or X-Y line plot of two numeric lists. `None` for what the page cannot draw yet: a string list on x, a
/// split histogram or normal probability plot, a normal probability plot of fewer than two different values, a
/// one-variable plot type for two numeric lists.
pub fn spec(columns: &[Column], x: Option<&str>, y: Option<&str>, kind: PlotKind) -> Option<PlotSpec> {
	let mut s = PlotSpec {
		x: None,
		y: None,
		kind: PlotKind::Case,
		x_range: None,
		y_range: None,
		bins: None,
		normal: None,
	};
	let (x, y) = (find(columns, x), find(columns, y));
	let Some(x) = x else {
		return y.is_none().then_some(s);
	};
	if !x.is_numeric() {
		return None;
	}
	s.x = Some(x.axis_var());
	s.y = y.map(Column::axis_var);
	if let Some(y) = y.filter(|c| c.is_numeric()) {
		// Two numeric lists: TI's quick plot is a scatter plot.
		s.kind = match kind {
			PlotKind::Case | PlotKind::Dot | PlotKind::Scatter => PlotKind::Scatter,
			PlotKind::XyLine => PlotKind::XyLine,
			_ => return None,
		};
		let p = pairs(x, y);
		let (xlo, xhi) = data_range(p.iter().map(|p| p.0))?;
		let (ylo, yhi) = data_range(p.iter().map(|p| p.1))?;
		s.x_range = Some([xlo, xhi]);
		s.y_range = Some([ylo, yhi]);
		return Some(s);
	}
	let values: Vec<f64> = x.numbers().collect();
	let (lo, hi) = data_range(values.iter().copied())?;
	s.kind = if kind == PlotKind::Case || kind.two_lists() {
		PlotKind::Dot
	} else {
		kind
	};
	s.x_range = Some([lo, hi]);
	match s.kind {
		PlotKind::Histogram if y.is_none() => {
			let (width, edge, count) = bins(&values)?;
			let highest = (0..count)
				.map(|b| values.iter().filter(|&&v| bin_of(v, width, edge) == b).count())
				.max()
				.unwrap_or(0);
			// The bins with one empty bin after them, half a bin of margin at each end.
			s.x_range = Some([edge - width / 2.0, edge + (count as f64 + 1.5) * width]);
			s.y_range = Some([0.0, highest as f64 * 1.15]);
			s.bins = Some([width, edge, 0.0]);
		}
		PlotKind::NormalProbability if y.is_none() => {
			let n = values.len() as f64;
			let weighted: Vec<(f64, f64)> = values.iter().map(|&v| (v, 1.0)).collect();
			let mean = stats::mean(&weighted);
			// TI fits the line with the sample standard deviation (sx).
			let sd = stats::sample_sd(&weighted);
			if sd.is_nan() || sd <= 0.0 {
				return None;
			}
			let z = -inv_phi(0.5 / n);
			s.y_range = Some([-1.2 * z, 1.2 * z]);
			s.normal = Some([mean, sd]);
		}
		PlotKind::Histogram | PlotKind::NormalProbability => return None,
		_ => {}
	}
	Some(s)
}

/// A number to six significant digits, as TI labels a fitted line (`2.03101`), minus as U+2212.
fn significant(v: f64) -> String {
	if v == 0.0 || !v.is_finite() {
		return "0".into();
	}
	let decimals = (5 - v.abs().log10().floor() as i32).max(0) as usize;
	nspire_plot::number(v, decimals)
}

fn bin_of(v: f64, width: f64, edge: f64) -> usize {
	((v - edge) / width).floor().max(0.0) as usize
}

/// What the page draws, in pixels of the drawing area.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
	/// The axis bands: `(x, y, width, height)`.
	pub bands: Vec<(f64, f64, f64, f64)>,
	/// Grid lines at the ticks: `(x0, y0, x1, y1)`.
	pub grid: Vec<(f64, f64, f64, f64)>,
	/// Axis lines, tick marks and whiskers.
	pub lines: Vec<(f64, f64, f64, f64)>,
	/// Fitted lines, drawn thick.
	pub fits: Vec<(f64, f64, f64, f64)>,
	/// Boxes and bars: `(x, y, width, height)` and the fill colour.
	pub rects: Vec<(f64, f64, f64, f64, u32)>,
	/// Data points with their fill colour.
	pub dots: Vec<(f64, f64, u32)>,
	/// Their radius.
	pub radius: f64,
	/// Tick labels of the horizontal axis: text and the top centre where it goes.
	pub texts: Vec<(String, f64, f64)>,
	/// Tick labels of the vertical axis: text and the right middle where it goes.
	pub y_texts: Vec<(String, f64, f64)>,
	/// Case labels: text and its left middle.
	pub notes: Vec<(String, f64, f64)>,
	/// Category names of the rows, read bottom to top: text and its centre.
	pub rows: Vec<(String, f64, f64)>,
	/// The variable on each axis, `None` for TI's prompt.
	pub x_caption: Option<String>,
	/// The vertical axis's, or its title (`Frequency`).
	pub y_caption: Option<String>,
	/// The case plot's caption list (`Caption: NAME`).
	pub caption: Option<String>,
	/// The problem has no list.
	pub empty: bool,
}

/// A spread of the cases over the plot, the same on every redraw (TI places them at random).
fn spread(i: usize, k: u64) -> f64 {
	let mut z = (i as u64)
		.wrapping_mul(2)
		.wrapping_add(k)
		.wrapping_mul(0x9E37_79B9_7F4A_7C15);
	z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
	z ^= z >> 31;
	(z % 10_000) as f64 / 10_000.0
}

/// TI's marks stand at least about 30 handheld px apart (step 1 for 7.2 over 298 px and for 9 over 278).
fn step(span: f64, length: f64) -> f64 {
	nspire_plot::tick_step(span, length * 8.5 / 30.0)
}

/// The page's plot for an area of `width` x `height` pixels: the case plot without variables, else a dot plot,
/// box plot, histogram or normal probability plot of a numeric list on x, in rows by a string list on y.
pub fn layout(columns: &[Column], page: Option<&DataStats>, width: f64, height: f64) -> Scene {
	let unit = (width / PAGE.0).min(height / PAGE.1).max(0.1);
	let x = find(columns, page.and_then(|p| p.x.as_deref()));
	let y = find(columns, page.and_then(|p| p.y.as_deref()));
	let split = y.filter(|c| !c.is_numeric());
	let kind = page.and_then(DataStats::kind).unwrap_or(PlotKind::Case);
	let mut s = Scene {
		radius: RADIUS * unit,
		x_caption: x.map(|c| c.name.clone()),
		y_caption: y.map(|c| c.name.clone()),
		empty: columns.is_empty(),
		..Scene::default()
	};
	let spec = spec(columns, x.map(|c| c.name.as_str()), y.map(|c| c.name.as_str()), kind);
	let band = match spec.as_ref().map(|s| s.kind) {
		Some(PlotKind::Histogram) => 40.0,
		Some(PlotKind::NormalProbability) => 61.0,
		Some(PlotKind::Scatter | PlotKind::XyLine) => BAND_SCATTER,
		_ if split.is_some() => BAND_SPLIT,
		_ => BAND,
	};
	let left = band * unit;
	let bottom = height - if x.is_some() { BAND_X } else { BAND } * unit;
	s.bands.push((0.0, 0.0, left, bottom));
	s.bands.push((0.0, bottom, width, height - bottom));
	if x.is_none() && y.is_none() {
		// The case plot: a dot per case, labelled with its value in the caption list.
		let caption = find(columns, page.and_then(DataStats::caption)).or(columns.first());
		s.caption = caption.map(|c| c.name.clone());
		let n = columns.iter().map(|c| c.items.len()).max().unwrap_or(0);
		let r = s.radius;
		let labelled = caption.filter(|_| n <= MAX_NOTES);
		for i in 0..n {
			let px = left + r + spread(i, 1) * (width - left - 4.0 * r - 12.0 * unit);
			let py = 16.0 * unit + r + spread(i, 2) * (bottom - 18.0 * unit - 2.0 * r);
			s.dots.push((px, py, CATEGORY_COLOURS[0]));
			if let Some(t) = labelled.and_then(|c| c.text(i)).filter(|t| !t.is_empty()) {
				s.notes.push((t, px + r + 2.0 * unit, py));
			}
		}
		return s;
	}
	let (Some(spec), Some(x)) = (spec, x) else {
		return s;
	};
	let Some([lo, hi]) = spec.x_range else {
		return s;
	};
	let px = |v: f64| left + (v - lo) / (hi - lo) * (width - left);
	s.lines.push((left, bottom + 0.5, width, bottom + 0.5));
	let step_x = match spec.bins {
		// Histogram marks fall on bin edges.
		Some([w, ..]) => w * (step(hi - lo, (width - left) / unit) / w).ceil().max(1.0),
		None => step(hi - lo, (width - left) / unit),
	};
	let two = spec.kind.two_lists();
	// ponytail: whole-number data of one list gets marks between the values (TI's 0.5, 1.5, … for 1 to 7); other
	// data is not observed yet and gets marks on multiples of the step.
	let shift = if !two && spec.bins.is_none() && step_x >= 1.0 && x.numbers().all(|v| v.fract() == 0.0) {
		step_x / 2.0
	} else {
		0.0
	};
	for t in nspire_plot::ticks(lo - shift, hi - shift, step_x)
		.into_iter()
		.map(|t| t + shift)
	{
		let x = px(t).round() + 0.5;
		s.grid.push((x, 0.0, x, bottom));
		s.lines.push((x, bottom, x, bottom + 3.0 * unit));
		s.texts.push((nspire_plot::number(t, 6), x, bottom + 3.0 * unit));
	}
	// The vertical scale of a histogram, normal probability plot or scatter plot.
	let [vlo, vhi] = spec.y_range.unwrap_or([0.0, 1.0]);
	let py = |v: f64| bottom - (v - vlo) / (vhi - vlo) * bottom;
	if matches!(spec.kind, PlotKind::Histogram | PlotKind::NormalProbability) || two {
		match spec.kind {
			PlotKind::Histogram => s.y_caption = Some("Frequency".into()),
			PlotKind::NormalProbability => s.y_caption = Some("Expected z".into()),
			_ => {}
		}
		s.lines.push((left - 0.5, 0.0, left - 0.5, bottom));
		// ponytail: 1-2-5 steps; TI's scatter plot of 0.7 to 16.3 marks 2, 5, 8, 11, 14 and its normal plot steps
		// 0.8 (its tick rule is not read yet).
		let mut step_y = step(vhi - vlo, bottom / unit);
		if spec.kind == PlotKind::Histogram {
			// Counts are whole numbers.
			step_y = step_y.max(1.0);
		}
		for t in nspire_plot::ticks(vlo, vhi, step_y) {
			let y = py(t).round() + 0.5;
			s.grid.push((left, y, width, y));
			s.lines.push((left - 3.0 * unit, y, left, y));
			s.y_texts.push((nspire_plot::number(t, 6), left - 4.0 * unit, y));
		}
	}
	let values: Vec<f64> = x.numbers().collect();
	match spec.kind {
		PlotKind::Scatter | PlotKind::XyLine => {
			let Some(y) = y else {
				return s;
			};
			let p = pairs(x, y);
			// ponytail: X-Y line plots join the cases in list order; TI's order for unsorted x is not observed.
			if spec.kind == PlotKind::XyLine {
				for w in p.windows(2) {
					s.lines.push((px(w[0].0), py(w[0].1), px(w[1].0), py(w[1].1)));
				}
			}
			s.dots
				.extend(p.iter().map(|&(a, b)| (px(a), py(b), CATEGORY_COLOURS[0])));
			return s;
		}
		PlotKind::Histogram => {
			let Some([w, edge, _]) = spec.bins else {
				return s;
			};
			let count = values.iter().map(|&v| bin_of(v, w, edge)).max().map_or(0, |b| b + 1);
			for b in 0..count {
				let n = values.iter().filter(|&&v| bin_of(v, w, edge) == b).count();
				if n > 0 {
					let (x0, x1) = (px(edge + b as f64 * w), px(edge + (b + 1) as f64 * w));
					s.rects
						.push((x0, py(n as f64), x1 - x0, bottom - py(n as f64), CATEGORY_COLOURS[0]));
				}
			}
			return s;
		}
		PlotKind::NormalProbability => {
			let Some([mean, sd]) = spec.normal else {
				return s;
			};
			let mut sorted = values;
			sorted.sort_by(f64::total_cmp);
			let n = sorted.len() as f64;
			for (i, v) in sorted.iter().enumerate() {
				s.dots
					.push((px(*v), py(inv_phi((i as f64 + 0.5) / n)), CATEGORY_COLOURS[0]));
			}
			let zero = py(0.0).round() + 0.5;
			s.grid.push((left, zero, width, zero));
			s.fits
				.push((px(lo), py((lo - mean) / sd), px(hi), py((hi - mean) / sd)));
			// TI's label of the line, in its text box (TextLeft 189, TextTop 93 to TextBottom 139).
			let label = format!("y = (x\u{2212}{})/{}", significant(mean), significant(sd));
			s.notes
				.push((label.replace("\u{2212}\u{2212}", "+"), 189.0 * unit, 116.0 * unit));
			return s;
		}
		_ => {}
	}
	// One row per category of the split list, the first at the top; names only where a row is high enough.
	let names = split.map(Column::categories).unwrap_or_default();
	let row_h = bottom / names.len().max(1) as f64;
	if row_h >= 8.0 * unit {
		for (r, name) in names.iter().enumerate() {
			s.rows.push((name.clone(), left * 0.72, row_h * (r as f64 + 0.5)));
		}
	}
	let row_of: std::collections::HashMap<&str, usize> =
		names.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
	let mut cases: Vec<(usize, f64)> = x
		.items
		.iter()
		.enumerate()
		.filter_map(|(i, it)| {
			let Item::Num(v) = it else {
				return None;
			};
			let row = match split {
				Some(c) => *row_of.get(c.text(i)?.as_str())?,
				None => 0,
			};
			Some((row, *v))
		})
		.collect();
	cases.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
	let colour = |row: usize| {
		if split.is_some() {
			CATEGORY_COLOURS[row % CATEGORY_COLOURS.len()]
		} else {
			CATEGORY_COLOURS[0]
		}
	};
	if spec.kind == PlotKind::Box {
		// A modified box plot: whiskers to the last values within 1.5 IQR of the box, the rest as dots.
		let mut rows: Vec<Vec<(f64, f64)>> = vec![Vec::new(); names.len().max(1)];
		for c in &cases {
			rows[c.0].push((c.1, 1.0));
		}
		for (row, v) in rows.iter().enumerate() {
			if v.is_empty() {
				continue;
			}
			let (_, q1, med, q3, _) = stats::quartiles(v);
			let fence = 1.5 * (q3 - q1);
			let inside: Vec<f64> = v
				.iter()
				.map(|p| p.0)
				.filter(|&x| x >= q1 - fence && x <= q3 + fence)
				.collect();
			let (wlo, whi) = inside
				.iter()
				.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
			let top = row_h * row as f64;
			let (y0, y1, mid) = (
				top + 0.26 * row_h,
				top + 0.76 * row_h,
				(top + 0.51 * row_h).round() + 0.5,
			);
			s.rects.push((px(q1), y0, px(q3) - px(q1), y1 - y0, colour(row)));
			s.lines.push((px(med), y0, px(med), y1));
			s.lines.push((px(wlo), mid, px(q1), mid));
			s.lines.push((px(q3), mid, px(whi), mid));
			for p in v.iter().filter(|p| p.0 < q1 - fence || p.0 > q3 + fence) {
				s.dots.push((px(p.0), mid, colour(row)));
			}
		}
		s.radius = s.radius.min(3.0 * unit);
		return s;
	}
	// A dot plot: equal values stack upwards.
	let mut levels = Vec::with_capacity(cases.len());
	for (i, c) in cases.iter().enumerate() {
		levels.push(if i > 0 && cases[i - 1] == *c {
			levels[i - 1] + 1
		} else {
			0
		});
	}
	// ponytail: dots shrink so the highest stack fits its row; TI's own rule for many cases is not observed yet.
	let highest = levels.iter().max().map_or(1.0, |&l| f64::from(l + 1));
	s.radius = s.radius.min((row_h - 4.0 * unit) / (2.0 * highest)).max(unit);
	for (&(row, v), &level) in cases.iter().zip(&levels) {
		let base = row_h * (row as f64 + 1.0);
		let y = base - s.radius - 2.0 * unit - f64::from(level) * 2.0 * s.radius;
		s.dots.push((px(v), y, colour(row)));
	}
	s
}

#[cfg(test)]
mod tests {
	use super::*;

	fn lists() -> Vec<Column> {
		columns(&[
			Variable::new("num2", VarKind::List, "{2,3,1,4,5,3,6,7}"),
			Variable::new(
				"zcat",
				VarKind::List,
				"{\"a\",\"b\",\"a\",\"c\",\"b\",\"a\",\"c\",\"a\"}",
			),
		])
	}

	#[test]
	fn lists_read_as_numbers_categories_and_voids() {
		let vars = [
			Variable::new("num", VarKind::List, "{1,2.,\u{2212}3.5,1/2,_}"),
			Variable::new("cat", VarKind::List, "{\"a\",\"b\"}"),
			Variable::new("a", VarKind::Number, "3"),
			Variable::new("empty", VarKind::List, "{}"),
		];
		let cols = columns(&vars);
		let names: Vec<&str> = cols.iter().map(|c| c.name.as_str()).collect();
		assert_eq!(names, ["cat", "empty", "num"]);
		assert_eq!(
			cols[2].items,
			[
				Item::Num(1.0),
				Item::Num(2.0),
				Item::Num(-3.5),
				Item::Num(0.5),
				Item::Void
			]
		);
		assert!(cols[2].is_numeric() && !cols[0].is_numeric() && !cols[1].is_numeric());
		assert_eq!(cols[0].categories(), ["a", "b"]);
	}

	/// TI's quick plot of run 1 (tns-format 7.8): data 1 to 7 spans 0.4 to 7.6; zcat splits into a, b, c.
	#[test]
	fn quick_plot_is_tis() {
		let cols = lists();
		let s = spec(&cols, Some("num2"), None, PlotKind::Case).expect("dot plot");
		assert_eq!((s.kind, s.x_range), (PlotKind::Dot, Some([0.4, 7.6])));
		let s = spec(&cols, Some("NUM2"), Some("zcat"), PlotKind::Case).expect("split");
		assert_eq!(
			s.y.map(|y| y.categories),
			Some(vec!["a".into(), "b".into(), "c".into()])
		);
		assert_eq!(
			spec(&cols, None, None, PlotKind::Case).map(|s| s.kind),
			Some(PlotKind::Case)
		);
		assert!(
			spec(&cols, Some("zcat"), None, PlotKind::Case).is_none(),
			"categorical x is not drawn yet"
		);
	}

	/// TI's scatter plot of run 3 (a1 against b1): both axes span the data with a tenth of its range added at each
	/// end; Plot Type ▸ XY Line Plot keeps the ranges.
	#[test]
	fn scatter_and_xy_line_are_tis() {
		let cols = columns(&[
			Variable::new("a1", VarKind::List, "{1,2,2,3,3,3,4,5,10}"),
			Variable::new("b1", VarKind::List, "{2,4,4,6,8,9,12,13,15}"),
			Variable::new("c", VarKind::List, "{\"x\",\"y\"}"),
		]);
		let s = spec(&cols, Some("a1"), Some("b1"), PlotKind::Dot).expect("scatter");
		assert_eq!(s.kind, PlotKind::Scatter);
		let [x0, x1] = s.x_range.expect("x");
		let [y0, y1] = s.y_range.expect("y");
		for (got, want) in [(x0, 0.1), (x1, 10.9), (y0, 0.7), (y1, 16.3)] {
			assert!((got - want).abs() < 1e-12, "{got} {want}");
		}
		let s = spec(&cols, Some("a1"), Some("b1"), PlotKind::XyLine).expect("X-Y line");
		assert_eq!((s.kind, s.y_range), (PlotKind::XyLine, Some([y0, y1])));
		for kind in [PlotKind::Box, PlotKind::Histogram, PlotKind::NormalProbability] {
			assert!(spec(&cols, Some("a1"), Some("b1"), kind).is_none(), "{kind:?}");
		}
		// Without y, or with a string list on y, a scatter plot falls back to a dot plot.
		let one = spec(&cols, Some("a1"), None, PlotKind::Scatter).map(|s| s.kind);
		let split = spec(&cols, Some("a1"), Some("c"), PlotKind::XyLine).map(|s| s.kind);
		assert_eq!((one, split), (Some(PlotKind::Dot), Some(PlotKind::Dot)));
	}

	/// Lists of different lengths pair case by case; a void on either side leaves the case out.
	#[test]
	fn scatter_pairs_cases() {
		let cols = columns(&[
			Variable::new("u", VarKind::List, "{1,2,_,4,5}"),
			Variable::new("v", VarKind::List, "{10,20,30,_}"),
		]);
		let page = |plot_type: u32| DataStats {
			x: Some("u".into()),
			y: Some("v".into()),
			plots: vec![nspire_doc::apps::Plot {
				kind: None,
				plot_type: Some(plot_type),
				caption: None,
				expressions: Vec::new(),
				world: None,
				lines: false,
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
		};
		let s = spec(&cols, Some("u"), Some("v"), PlotKind::Scatter).expect("scatter");
		assert_eq!(
			s.x_range.map(|r| r.map(|v| (v * 10.0).round() / 10.0)),
			Some([0.9, 2.1])
		);
		let scatter = layout(&cols, Some(&page(0)), 636.0, 424.0);
		assert_eq!(scatter.dots.len(), 2);
		assert_eq!(scatter.y_caption.as_deref(), Some("v"));
		assert!(!scatter.y_texts.is_empty(), "the vertical axis has a scale");
		let mut line = page(0);
		line.plots[0].lines = true;
		let joined = layout(&cols, Some(&line), 636.0, 424.0);
		assert_eq!(
			joined.lines.len(),
			scatter.lines.len() + 1,
			"one segment joins the two cases"
		);
	}

	/// A document is foreign input: 50,000 cases or 2,500 categories must lay out at once, without a label per case.
	#[test]
	fn long_lists_lay_out() {
		let n: u32 = 50_000;
		let cols = vec![
			Column {
				name: "big".into(),
				items: (0..n).map(|i| Item::Num(f64::from(i % 977))).collect(),
			},
			Column {
				name: "cat".into(),
				items: (0..n).map(|i| Item::Cat(format!("c{}", i % 2500))).collect(),
			},
		];
		let page = |x: Option<&str>, y: Option<&str>, plot_type: u32| DataStats {
			x: x.map(Into::into),
			y: y.map(Into::into),
			plots: vec![nspire_doc::apps::Plot {
				kind: None,
				plot_type: Some(plot_type),
				caption: None,
				expressions: Vec::new(),
				world: None,
				lines: false,
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
		};
		let start = std::time::Instant::now();
		let case = layout(&cols, Some(&page(None, None, 5)), 636.0, 424.0);
		assert_eq!((case.dots.len(), case.notes.len()), (n as usize, 0));
		let split = layout(&cols, Some(&page(Some("big"), Some("cat"), 1)), 636.0, 424.0);
		assert_eq!(
			(split.dots.len(), split.rows.len()),
			(n as usize, 0),
			"rows too thin for names"
		);
		let boxes = layout(&cols, Some(&page(Some("big"), Some("cat"), 3)), 636.0, 424.0);
		assert_eq!(boxes.rects.len(), 2500);
		assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
	}

	/// TI's histogram and normal probability plot of 1 to 7 (run 1): bins of 1 from 1, 0.5 to 9.5 by 0 to 2.3;
	/// mean 3.875, σ 2.03100960116, z to ±1.840944653897490.
	#[test]
	fn one_variable_plots_are_tis() {
		let cols = lists();
		let s = spec(&cols, Some("num2"), None, PlotKind::Histogram).expect("histogram");
		assert_eq!(s.bins, Some([1.0, 1.0, 0.0]));
		assert_eq!((s.x_range, s.y_range), (Some([0.5, 9.5]), Some([0.0, 2.3])));
		let s = spec(&cols, Some("num2"), None, PlotKind::NormalProbability).expect("normal");
		let [mean, sd] = s.normal.expect("fit");
		assert_eq!(mean, 3.875);
		assert!((sd - 2.031_009_601_16).abs() < 1e-10);
		let [lo, hi] = s.y_range.expect("z range");
		// TI's invNorm is an approximation: its 1.840944653897490 is 7e-10 above the exact value.
		assert!((hi - 1.840_944_653_897_49).abs() < 1e-9 && lo == -hi, "{lo} {hi}");
		assert!(spec(&cols, Some("num2"), Some("zcat"), PlotKind::Histogram).is_none());
		let s = spec(&cols, Some("num2"), Some("zcat"), PlotKind::Box).expect("split box plot");
		assert_eq!(s.kind, PlotKind::Box);
	}

	#[test]
	fn box_plot_and_histogram_shapes() {
		let cols = lists();
		let page = |kind: u32| DataStats {
			x: Some("num2".into()),
			y: None,
			plots: vec![nspire_doc::apps::Plot {
				kind: None,
				plot_type: Some(kind),
				caption: None,
				expressions: Vec::new(),
				world: None,
				lines: false,
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
		};
		let s = layout(&cols, Some(&page(3)), 636.0, 424.0);
		assert_eq!((s.rects.len(), s.dots.len()), (1, 0), "one box, no outliers");
		let s = layout(&cols, Some(&page(2)), 636.0, 424.0);
		assert_eq!(s.rects.len(), 7, "seven bins from 1, the third holding both 3s");
		assert_eq!(s.y_caption.as_deref(), Some("Frequency"));
		let ticks: Vec<&str> = s.texts.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(ticks, ["1", "2", "3", "4", "5", "6", "7", "8", "9"]);
		let counts: Vec<&str> = s.y_texts.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(counts, ["0", "1", "2"]);
		let s = layout(&cols, Some(&page(6)), 636.0, 424.0);
		assert_eq!(s.dots.len(), 8);
		assert_eq!(s.y_caption.as_deref(), Some("Expected z"));
		assert_eq!(
			s.notes.first().map(|n| n.0.as_str()),
			Some("y = (x\u{2212}3.875)/2.03101")
		);
	}

	#[test]
	fn dot_plot_stacks_equal_values_and_splits_rows() {
		let cols = lists();
		let page = |x: Option<&str>, y: Option<&str>| DataStats {
			x: x.map(Into::into),
			y: y.map(Into::into),
			plots: Vec::new(),
			attributes: Vec::new(),
			axes: Vec::new(),
		};
		let s = layout(&cols, Some(&page(Some("num2"), None)), 636.0, 424.0);
		assert_eq!(s.dots.len(), 8);
		let at3: Vec<f64> = s.dots.iter().filter(|d| d.0 == s.dots[3].0).map(|d| d.1).collect();
		assert_eq!(at3.len(), 2, "the two 3s stack");
		assert!(at3[0] != at3[1]);
		let ticks: Vec<&str> = s.texts.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(
			ticks,
			["0.5", "1.5", "2.5", "3.5", "4.5", "5.5", "6.5", "7.5"],
			"TI's ticks for 1 to 7"
		);
		let s = layout(&cols, Some(&page(Some("num2"), Some("zcat"))), 636.0, 424.0);
		let rows: Vec<&str> = s.rows.iter().map(|r| r.0.as_str()).collect();
		assert_eq!(rows, ["a", "b", "c"]);
		let fills: std::collections::BTreeSet<u32> = s.dots.iter().map(|d| d.2).collect();
		assert_eq!(fills.len(), 3);
		let s = layout(&cols, Some(&page(None, None)), 636.0, 424.0);
		assert_eq!(
			(s.dots.len(), s.notes.len(), s.caption.as_deref()),
			(8, 8, Some("num2"))
		);
	}
}
