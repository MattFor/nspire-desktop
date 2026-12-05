//! Data & Statistics without widgets: the problem's lists as the page plots them.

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
		let mut out: Vec<String> = Vec::new();
		for i in 0..self.items.len() {
			match self.text(i) {
				Some(t) if !t.is_empty() && !out.contains(&t) => out.push(t),
				_ => {}
			}
		}
		out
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
/// TI's dot radius for a few cases, in handheld pixels.
const RADIUS: f64 = 6.0;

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

/// The plot TI draws for these variables (quick plot), as the edit writes it. `None` for one the page cannot
/// draw yet: a string list on the horizontal axis, a numeric one on the vertical axis.
pub fn spec(columns: &[Column], x: Option<&str>, y: Option<&str>) -> Option<PlotSpec> {
	let mut s = PlotSpec {
		x: None,
		y: None,
		kind: PlotKind::Case,
		x_range: None,
		y_range: None,
		bins: None,
		normal: None,
	};
	match (find(columns, x), find(columns, y)) {
		(None, None) => {}
		(Some(x), y) if x.is_numeric() && y.is_none_or(|y| !y.is_numeric()) => {
			let (lo, hi) = data_range(x.numbers())?;
			s.x = Some(x.axis_var());
			s.y = y.map(Column::axis_var);
			s.kind = PlotKind::Dot;
			s.x_range = Some([lo, hi]);
		}
		_ => return None,
	}
	Some(s)
}

/// What the page draws, in pixels of the drawing area.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
	/// The axis bands: `(x, y, width, height)`.
	pub bands: Vec<(f64, f64, f64, f64)>,
	/// Grid lines at the ticks: `(x0, y0, x1, y1)`.
	pub grid: Vec<(f64, f64, f64, f64)>,
	/// Axis lines and tick marks.
	pub lines: Vec<(f64, f64, f64, f64)>,
	/// Data points with their fill colour.
	pub dots: Vec<(f64, f64, u32)>,
	/// Their radius.
	pub radius: f64,
	/// Tick labels: text and the top centre where it goes.
	pub texts: Vec<(String, f64, f64)>,
	/// Case labels: text and its left middle.
	pub notes: Vec<(String, f64, f64)>,
	/// Category names of the rows, read bottom to top: text and its centre.
	pub rows: Vec<(String, f64, f64)>,
	/// The variable on each axis, `None` for TI's prompt.
	pub x_caption: Option<String>,
	/// The vertical axis's.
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

/// The page's plot for an area of `width` x `height` pixels: the case plot without variables, a dot plot of a
/// numeric list on x, in rows by a string list on y.
pub fn layout(columns: &[Column], page: Option<&DataStats>, width: f64, height: f64) -> Scene {
	let unit = (width / PAGE.0).min(height / PAGE.1).max(0.1);
	let x = find(columns, page.and_then(|p| p.x.as_deref()));
	let y = find(columns, page.and_then(|p| p.y.as_deref()));
	let split = y.filter(|c| !c.is_numeric());
	let mut s = Scene {
		radius: RADIUS * unit,
		x_caption: x.map(|c| c.name.clone()),
		y_caption: y.map(|c| c.name.clone()),
		empty: columns.is_empty(),
		..Scene::default()
	};
	let left = if split.is_some() { BAND_SPLIT } else { BAND } * unit;
	let bottom = height - if x.is_some() { BAND_X } else { BAND } * unit;
	s.bands.push((0.0, 0.0, left, bottom));
	s.bands.push((0.0, bottom, width, height - bottom));
	if x.is_none() && y.is_none() {
		// The case plot: a dot per case, labelled with its value in the caption list.
		let caption = find(columns, page.and_then(DataStats::caption)).or(columns.first());
		s.caption = caption.map(|c| c.name.clone());
		let n = columns.iter().map(|c| c.items.len()).max().unwrap_or(0);
		let r = s.radius;
		for i in 0..n {
			let px = left + r + spread(i, 1) * (width - left - 4.0 * r - 12.0 * unit);
			let py = 16.0 * unit + r + spread(i, 2) * (bottom - 18.0 * unit - 2.0 * r);
			s.dots.push((px, py, CATEGORY_COLOURS[0]));
			if let Some(t) = caption.and_then(|c| c.text(i)).filter(|t| !t.is_empty()) {
				s.notes.push((t, px + r + 2.0 * unit, py));
			}
		}
		return s;
	}
	let Some(x) = x.filter(|c| c.is_numeric()) else {
		return s;
	};
	let Some((lo, hi)) = data_range(x.numbers()) else {
		return s;
	};
	let px = |v: f64| left + (v - lo) / (hi - lo) * (width - left);
	s.lines.push((left, bottom + 0.5, width, bottom + 0.5));
	// TI's marks here stand at least about 30 handheld px apart (step 1 for 7.2 over 298 px and for 9 over 278).
	let step = nspire_plot::tick_step(hi - lo, (width - left) / unit * 8.5 / 30.0);
	// ponytail: whole-number data gets ticks between the values (TI's 0.5, 1.5, … for 1 to 7); other data is not
	// observed yet and gets ticks on multiples of the step.
	let shift = if step >= 1.0 && x.numbers().all(|v| v.fract() == 0.0) {
		step / 2.0
	} else {
		0.0
	};
	for t in nspire_plot::ticks(lo - shift, hi - shift, step)
		.into_iter()
		.map(|t| t + shift)
	{
		let x = px(t).round() + 0.5;
		s.grid.push((x, 0.0, x, bottom));
		s.lines.push((x, bottom, x, bottom + 3.0 * unit));
		s.texts.push((nspire_plot::number(t, 6), x, bottom + 3.0 * unit));
	}
	// One row per category of the split list, the first at the top; equal values stack upwards.
	let names = split.map(Column::categories).unwrap_or_default();
	let row_h = bottom / names.len().max(1) as f64;
	for (r, name) in names.iter().enumerate() {
		s.rows.push((name.clone(), left * 0.72, row_h * (r as f64 + 0.5)));
	}
	let mut cases: Vec<(usize, f64)> = x
		.items
		.iter()
		.enumerate()
		.filter_map(|(i, it)| {
			let Item::Num(v) = it else {
				return None;
			};
			let row = match split {
				Some(c) => names.iter().position(|n| Some(n) == c.text(i).as_ref())?,
				None => 0,
			};
			Some((row, *v))
		})
		.collect();
	cases.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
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
		let colour = if split.is_some() {
			CATEGORY_COLOURS[row % CATEGORY_COLOURS.len()]
		} else {
			CATEGORY_COLOURS[0]
		};
		s.dots.push((px(v), y, colour));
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
		let s = spec(&cols, Some("num2"), None).expect("dot plot");
		assert_eq!((s.kind, s.x_range), (PlotKind::Dot, Some([0.4, 7.6])));
		let s = spec(&cols, Some("NUM2"), Some("zcat")).expect("split");
		assert_eq!(
			s.y.map(|y| y.categories),
			Some(vec!["a".into(), "b".into(), "c".into()])
		);
		assert_eq!(spec(&cols, None, None).map(|s| s.kind), Some(PlotKind::Case));
		assert!(
			spec(&cols, Some("zcat"), None).is_none(),
			"categorical x is not drawn yet"
		);
		assert!(
			spec(&cols, Some("num2"), Some("num2")).is_none(),
			"scatter is not drawn yet"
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
