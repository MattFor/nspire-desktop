//! Data & Statistics without widgets: the problem's lists as the page plots them.

pub mod histogram;
mod shade;
mod trace;

use nspire_cas::commands::distributions::inv_phi;
use nspire_cas::commands::stats;
use nspire_cas::{Cas, Definition};
use nspire_doc::apps::{
	AxisVar, CATEGORY_COLOURS, Coloured, DataStats, DataStatsEdit, HistogramScale, Movable, PlotKind, PlotSpec,
	Plotted, Regression, ResidualTarget, ShadeTarget, Sort, StatCurve, squares_text,
};
use nspire_doc::sym::{VarKind, Variable};
use nspire_math::MathNode;
use nspire_math::chars::to_unicode;
use nspire_math::eval::{CompiledFunction, NoEnvironment, Value, decimal_value};
use nspire_math::format::{AngleMode, DisplaySettings};
pub use shade::{Shading, curve_at, inside, shade, shade_target};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
pub use trace::{Mark, Stop, cases_at, lit, stops};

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
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Column {
	/// The variable's name as stored.
	pub name: String,
	/// Its cases in order.
	pub items: Vec<Item>,
	/// The colours the page stores for its categories, and without a name for its numbers.
	pub colours: HashMap<String, u32>,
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

	/// The categories in TI's order: sorted (run 4: d b a c e f g plots as a to g).
	// TI's order for upper and lower case or numbers among strings is not observed; byte order here.
	pub fn categories(&self) -> Vec<String> {
		(0..self.items.len())
			.filter_map(|i| self.text(i))
			.filter(|t| !t.is_empty())
			.collect::<std::collections::BTreeSet<_>>()
			.into_iter()
			.collect()
	}

	/// The colour of its numbers.
	fn colour(&self) -> u32 {
		self.colours.get("").copied().unwrap_or(CATEGORY_COLOURS[0])
	}

	/// The colours of its categories `names`, in alphabetical order.
	fn category_colours(&self, names: &[String]) -> Vec<u32> {
		let tis = CATEGORY_COLOURS.iter().cycle();
		let own = names.iter().map(|n| self.colours.get(n));
		own.zip(tis).map(|(own, ti)| *own.unwrap_or(ti)).collect()
	}

	/// The categories and the cases in each, or the sums of the list `amounts` over them.
	fn tally(&self, amounts: Option<&Column>) -> (Vec<String>, Vec<f64>) {
		let names = self.categories();
		let index: std::collections::HashMap<&str, usize> =
			names.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
		let mut counts = vec![0.0; names.len()];
		for (row, t) in (0..self.items.len()).filter_map(|i| Some((i, self.text(i)?))) {
			if let Some(&i) = index.get(t.as_str()) {
				counts[i] += match amounts.map(|l| l.items.get(row)) {
					None => 1.0,
					Some(Some(Item::Num(v))) => *v,
					Some(_) => 0.0,
				};
			}
		}
		(names, counts)
	}

	/// The categories, as places in alphabetical order, in the order `sort` draws them: by their cases or by the sums of
	/// `amounts`.
	pub fn order(&self, sort: Sort, amounts: Option<&Column>) -> Vec<usize> {
		let (names, counts) = self.tally(amounts);
		let mut order: Vec<usize> = (0..names.len()).collect();
		match sort {
			Sort::Alpha => {}
			Sort::Value => order.sort_by(|&a, &b| counts[b].total_cmp(&counts[a])),
			Sort::List => {
				let mut first = vec![usize::MAX; names.len()];
				for t in (0..self.items.len()).rev() {
					if let Some(i) = self.text(t).and_then(|n| names.binary_search(&n).ok()) {
						first[i] = t;
					}
				}
				order.sort_by_key(|&i| first[i]);
			}
		}
		order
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
pub fn items(value: &str, angle: AngleMode) -> Option<Vec<Item>> {
	if let Some(Value::List(v)) = approximate(value, angle) {
		return Some(v.iter().map(item).collect());
	}
	// An item without a value is a void, the others stay.
	let texts = nspire_doc::apps::list_items(value)?;
	let values: Vec<_> = texts.iter().map(|t| approximate(t, angle)).collect();
	let item = |v: &Option<Value>| v.as_ref().map_or(Item::Void, item);
	values
		.iter()
		.any(Option::is_some)
		.then(|| values.iter().map(item).collect())
}

/// A stored value as decimals: `√(2)` and `π/6` have a place on an axis too.
fn approximate(text: &str, angle: AngleMode) -> Option<Value> {
	let settings = DisplaySettings {
		angle,
		..DisplaySettings::default()
	};
	decimal_value(&nspire_math::parse(text).ok()?, &settings).ok()
}

/// The problem's lists, sorted by name as the variable list on an axis shows them. Hidden variables are left out.
/// `angle` is the document's unit, for an exact `sin(1)` in one.
pub fn columns_in(vars: &[Variable], angle: AngleMode) -> Vec<Column> {
	let mut out: Vec<Column> = vars
		.iter()
		.filter(|v| v.kind == VarKind::List && !v.is_hidden())
		.filter_map(|v| {
			Some(Column {
				name: v.name.clone(),
				items: items(&v.value, angle)?,
				..Column::default()
			})
		})
		.collect();
	out.sort_by_key(|c| c.name.to_lowercase());
	out
}

/// [`columns_in`] radians.
#[cfg(test)]
pub fn columns(vars: &[Variable]) -> Vec<Column> {
	columns_in(vars, AngleMode::Radian)
}

/// The lists as `page` reads them: in its colours, and the numbers of one it takes as categories are names.
pub fn as_read(mut columns: Vec<Column>, page: &DataStats) -> Vec<Column> {
	for (name, colours) in page.plots.first().iter().flat_map(|p| &p.list_colours) {
		if let Some(c) = columns.iter_mut().find(|c| nspire_doc::sym::same_name(&c.name, name)) {
			c.colours = colours.iter().cloned().collect();
		}
	}
	for (name, _) in [&page.x, &page.y].into_iter().zip(page.nominal).filter(|a| a.1) {
		let same = |c: &&mut Column| name.as_deref().is_some_and(|n| nspire_doc::sym::same_name(&c.name, n));
		if let Some(c) = columns.iter_mut().find(same) {
			for i in 0..c.items.len() {
				if let (Item::Num(_), Some(t)) = (&c.items[i], c.text(i)) {
					c.items[i] = Item::Cat(t);
				}
			}
		}
	}
	// A case without a value in the split list is not drawn.
	if let Some(by) = find(&columns, page.split.as_deref()).cloned() {
		let same = |c: &&mut Column| {
			let names = page.x.as_deref().or(page.y.as_deref());
			names.is_some_and(|n| nspire_doc::sym::same_name(&c.name, n))
		};
		if let Some(names) = columns.iter_mut().find(same) {
			for (i, item) in names.items.iter_mut().enumerate() {
				if by.text(i).is_none() {
					*item = Item::Void;
				}
			}
		}
	}
	columns
}

/// The cases that fall in category `x` (alphabetical) and category `by`; pairs without a case are left out, as two
/// long lists have millions of them.
fn cells(x: &Column, by: &Column) -> BTreeMap<(usize, usize), Vec<usize>> {
	let (names, parts) = (x.categories(), by.categories());
	let mut out: BTreeMap<_, Vec<usize>> = BTreeMap::new();
	for i in 0..x.items.len() {
		let at = |c: &Column, among: &[String]| among.binary_search(&c.text(i)?).ok();
		if let (Some(n), Some(p)) = (at(x, &names), at(by, &parts)) {
			out.entry((n, p)).or_default().push(i);
		}
	}
	out
}

/// Split Categories by Variable: `by` as TI writes it, and the top of a bar chart's axis: 1.1 of the highest bar.
/// None when no case has a value in both lists.
pub fn split(columns: &[Column], page: &DataStats, by: Option<&str>) -> Option<(Option<AxisVar>, f64)> {
	let page = DataStats {
		split: by.map(str::to_owned),
		..page.clone()
	};
	let columns = as_read(columns.to_vec(), &page);
	let x = find(&columns, page.x.as_deref().or(page.y.as_deref()))?;
	let by = match by {
		Some(n) => Some(find(&columns, Some(n))?),
		None => None,
	};
	let highest = match by {
		Some(by) => cells(x, by).values().map(|c| c.len() as f64).max_by(f64::total_cmp),
		None => x.tally(None).1.into_iter().max_by(f64::total_cmp),
	};
	let var = by.map(|by| AxisVar {
		name: by.name.clone(),
		categories: by.categories(),
	});
	Some((var, 1.1 * highest.filter(|&n| n > 0.0)?))
}

/// What Fill Color colours on the page: the list of its points and bars or, where each category has a colour of its
/// own, that of case `row`. The points of a scatter plot have the colour of the list on y **[TI]**. The case plot has no
/// colours.
pub fn painted(columns: &[Column], page: &DataStats, row: Option<usize>) -> Option<Coloured> {
	let list = |name: &Option<String>| find(columns, name.as_deref());
	let (x, y) = (list(&page.x), list(&page.y));
	let names = list(&page.split).or([x, y].into_iter().flatten().find(|c| !c.is_numeric()));
	match names {
		Some(c) => {
			let category = c.text(row?).filter(|t| !t.is_empty())?;
			Some(Coloured::List(c.name.clone(), Some(category)))
		}
		None => Some(Coloured::List(y.or(x)?.name.clone(), None)),
	}
}

fn find<'c>(columns: &'c [Column], name: Option<&str>) -> Option<&'c Column> {
	let name = name?;
	columns.iter().find(|c| nspire_doc::sym::same_name(&c.name, name))
}

/// The page's summary list, if it has one of numbers: its bars are the list's sums.
pub fn summary<'c>(columns: &'c [Column], page: &DataStats) -> Option<&'c Column> {
	find(columns, page.plots.first()?.summary.as_deref()).filter(|c| c.is_numeric())
}

/// TI's prompt on an axis without a variable.
pub const ADD_VARIABLE: &str = "Click to add variable";
/// TI's message when the problem has no list.
pub const NO_LISTS: &str = "No lists in this problem";
/// The first row of an axis's variable list once the axis has a variable: takes it off.
pub const NONE: &str = "<none>";
/// The handheld page in pixels; the plot sits above and right of the axis bands.
pub const PAGE: (f64, f64) = (318.0, 212.0);
/// An axis band without a variable, and the horizontal band with a numeric list or with categories (TI's 20, 42
/// and 41 px).
const BAND: f64 = 20.0;
const BAND_X: f64 = 42.0;
const BAND_CATEGORIES: f64 = 41.0;
/// The vertical band beside rows of categories.
const BAND_SPLIT: f64 = 41.0;
/// The vertical band beside a residual plot, whose labels have a decimal.
const BAND_RESIDUAL: f64 = 52.0;
/// The share of the height above the horizontal band of a scatter plot over its residual plot (TI's 101 of 170 px).
const RESIDUAL_SPLIT: f64 = 101.0 / 170.0;
/// TI's dot radius for a few cases, in handheld pixels.
const RADIUS: f64 = 6.0;
/// The case plot labels its dots only up to this many cases.
// TI's behaviour with many cases is not observed; a label per case past this is unreadable anyway.
const MAX_NOTES: usize = 200;

/// Residual squares drawn at most, over all lines and fits of a page.
// TI's limit is not known; this one keeps a page of many lines and cases fast to draw.
const MAX_SQUARES: usize = 20_000;

/// The cases where both lists hold a number, in list order (a longer list's extra cases are left out).
pub fn pairs(x: &Column, y: &Column) -> Vec<(f64, f64)> {
	x.items
		.iter()
		.zip(&y.items)
		.filter_map(|p| match p {
			(Item::Num(a), Item::Num(b)) => Some((*a, *b)),
			_ => None,
		})
		.collect()
}

/// The sum of the squared residuals of lists `x` and `y` about the line `m*x+b`: what Show Residual Squares labels.
pub fn line_squares(columns: &[Column], x: &str, y: &str, m: f64, b: f64) -> f64 {
	let (Some(x), Some(y)) = (find(columns, Some(x)), find(columns, Some(y))) else {
		return 0.0;
	};
	residual_sum(&pairs(x, y), m, b)
}

fn residual_sum(points: &[(f64, f64)], m: f64, b: f64) -> f64 {
	points.iter().map(|&(a, c)| (c - (m * a + b)).powi(2)).sum()
}

/// The sum of the squared residuals of lists `x` and `y` about the curve of `fit`.
pub fn fit_squares(columns: &[Column], x: &str, y: &str, fit: &Fit) -> f64 {
	let (Some(x), Some(y)) = (find(columns, Some(x)), find(columns, Some(y))) else {
		return 0.0;
	};
	fit_sum(&pairs(x, y), fit)
}

fn fit_sum(points: &[(f64, f64)], fit: &Fit) -> f64 {
	points.iter().map(|&(a, c)| (c - fit.curve.eval(a)).powi(2)).sum()
}

/// A fit as the page shows it: its curve and TI's label lines.
#[derive(Debug)]
pub struct Fit {
	/// Which fit.
	pub fit: Regression,
	/// The fitted function of x (`stat.RegEqn`).
	pub curve: CompiledFunction,
	/// What `curve` was compiled from.
	pub source: (MathNode, AngleMode),
	/// `1.47024*x+2.72024`, in the display digits it was fitted with.
	pub equation: String,
	/// `r² = 0.743142`, `R²` for the polynomial fits; `None` for fits without one (Median-Median, Sinusoidal,
	/// Logistic).
	pub r2: Option<String>,
}

impl PartialEq for Fit {
	/// The same curve and label.
	fn eq(&self, other: &Fit) -> bool {
		let parts = |f: &Fit| (f.fit, f.source.clone(), f.equation.clone(), f.r2.clone());
		parts(self) == parts(other)
	}
}

/// The engine's `stat.` variables.
pub type StatVars = Vec<(String, Definition)>;

/// The line or fit last added, shown or dragged: TI draws it thick with its label.
#[derive(Debug, Clone, PartialEq)]
pub enum Selected {
	/// A movable line, by its function's name.
	Line(String),
	/// A fit.
	Fit(Regression),
	/// A plotted value or function, by its variable's name.
	Plotted(String),
	/// The normal curve of a histogram.
	NormalPdf,
	/// A text, by its number.
	Text(u32),
	/// The shaded region under a curve.
	Region(ShadeTarget),
}

/// Whose label shows: the selected one's, else that of the fit, value, function or normal curve added last **[TI]**.
fn labelled(page: Option<&DataStats>, selected: Option<&Selected>) -> Option<Selected> {
	selected
		.cloned()
		.or_else(|| match page?.plots.first()?.newest.clone()? {
			Coloured::Fit(f) => Some(Selected::Fit(f)),
			Coloured::Plotted(n) => Some(Selected::Plotted(n)),
			Coloured::NormalPdf => Some(Selected::NormalPdf),
			_ => None,
		})
}

/// A plotted value or function as the page draws it, worked out for the problem's variables now.
#[derive(Debug)]
pub struct Overlay {
	/// The variable: `v1`, `f1`.
	pub name: String,
	/// TI's label: `v1:=3.`, `f1(x):=x+1`.
	pub label: String,
	/// What is drawn.
	pub draw: Drawn,
}

/// What Plot Value or Plot Function draws.
#[derive(Debug)]
pub enum Drawn {
	/// A vertical line at this x.
	Value(f64),
	/// The graph of this function of x.
	Function(CompiledFunction),
}

/// `text` read as math, or what is wrong with it in TI's words: `Syntax error`, `Missing )`.
fn typed(text: &str) -> Result<MathNode, String> {
	nspire_math::parse(text).map_err(|e| e.message.split(": ").next().unwrap_or_default().to_owned())
}

/// Plot Value: `text` evaluated as a number, as TI stores it in the problem (`3.`), and as its label shows it.
pub fn value_of(cas: &mut impl Cas, text: &str, settings: &DisplaySettings) -> Result<(MathNode, String), String> {
	let entry = typed(text)?;
	let approx = DisplaySettings {
		calculation: nspire_math::format::CalculationMode::Approximate,
		..*settings
	};
	let value = cas.evaluate(&entry, &approx).map_err(|e| e.to_string())?.value;
	let number = nspire_math::eval::compile(&value, "x", &NoEnvironment, settings.angle)
		.ok()
		.map(|f| f.eval(0.0));
	if !number.is_some_and(f64::is_finite) {
		return Err("Invalid data type".into());
	}
	let shown = nspire_math::to_linear(&nspire_math::format::format_result(&value, &approx));
	Ok((value, shown))
}

/// Plot Function: `text` as the body of a function of x, as TI stores it (`x+1`).
pub fn function_body(text: &str) -> Result<String, String> {
	let mut body = typed(text)?;
	nspire_math::eval::domains_to_pieces(&mut body);
	Ok(nspire_math::to_linear(&body))
}

/// The element Plot Value or Plot Function writes for `name` and what was entered.
pub fn plotted(name: &str, expression: &str, shown: &str, function: bool) -> Plotted {
	Plotted {
		name: name.to_owned(),
		// A function's domain is in what it shows.
		expression: if function { shown } else { expression.trim() }.to_owned(),
		shown: shown.to_owned(),
		function,
	}
}

/// Draws the plotted values and functions over a plot of a numeric list, `width` x `height`: a value as a vertical
/// line, a function as its graph; the selected one thick. A label stands where TI first placed it (run 6).
pub fn overlay(s: &mut Scene, items: &[Overlay], page: Option<&DataStats>, selected: Option<&Selected>, width: f64) {
	let Some([lo, hi, vlo, vhi, left, right, bottom]) = s.frame else {
		return;
	};
	if !(hi > lo && vhi > vlo && right > left && bottom > 0.0) {
		return;
	}
	let unit = s.unit;
	let px = |v: f64| left + (v - lo) / (hi - lo) * (right - left);
	let py = |v: f64| bottom - (v - vlo) / (vhi - vlo) * bottom;
	let window = nspire_plot::Window {
		xmin: lo,
		xmax: hi,
		ymin: vlo,
		ymax: vhi,
	};
	let columns = ((right - left) as usize).clamp(2, 4000);
	let labelled = labelled(page, selected);
	// With nothing selected the last value has its label too, beside that of a function or fit **[TI]**.
	let value = |o: &&Overlay| matches!(o.draw, Drawn::Value(_));
	let value = items.iter().rev().find(value).filter(|_| {
		let newest = |n: &str| {
			items
				.iter()
				.filter(value)
				.any(|o| nspire_doc::sym::same_name(&o.name, n))
		};
		selected.is_none() && !matches!(&labelled, Some(Selected::Plotted(n)) if newest(n))
	});
	for o in items {
		let is =
			|s: Option<&Selected>| matches!(s, Some(Selected::Plotted(n)) if nspire_doc::sym::same_name(n, &o.name));
		let (pieces, at) = match &o.draw {
			Drawn::Value(v) if s.on_y => (
				if (vlo..=vhi).contains(v) {
					vec![(left, py(*v), right, py(*v))]
				} else {
					Vec::new()
				},
				(
					(left + right) / 2.0 - 25.0 * unit,
					(py(*v) + 5.0 * unit).clamp(0.0, bottom - 16.0 * unit),
				),
			),
			Drawn::Value(v) => (
				if (lo..=hi).contains(v) {
					vec![(px(*v), 0.0, px(*v), bottom)]
				} else {
					Vec::new()
				},
				(px(*v) + 12.0 * unit, 40.0 * unit),
			),
			Drawn::Function(f) => (
				nspire_plot::sample(|t| f.eval(t), &window, columns)
					.iter()
					.flat_map(|seg| seg.windows(2).map(|w| (px(w[0].0), py(w[0].1), px(w[1].0), py(w[1].1))))
					.collect::<Vec<_>>(),
				(width * 185.0 / PAGE.0, 80.0 * unit),
			),
		};
		let of = Coloured::Plotted(o.name.clone());
		s.line(is(selected), page, &of, pieces);
		if is(labelled.as_ref()) || value.is_some_and(|v| std::ptr::eq(v, o)) {
			s.label(page, &of, (shown(&o.label), at.0, at.1, 0.0, 0.0));
		}
	}
}

/// The residuals of lists `x` and `y` about the line, fit or function `target`: a point per case. A fit or function the
/// engine has not worked out gives none.
pub fn residuals(
	columns: &[Column],
	page: &DataStats,
	fits: &[Fit],
	overlays: &[Overlay],
	target: &ResidualTarget,
) -> Vec<(f64, f64)> {
	let (Some(x), Some(y)) = (find(columns, page.x.as_deref()), find(columns, page.y.as_deref())) else {
		return Vec::new();
	};
	let line = |n: &str| {
		let lines = &page.plots.first()?.movables;
		lines.iter().find(|l| nspire_doc::sym::same_name(&l.name, n))
	};
	let at: Box<dyn Fn(f64) -> f64> = match target {
		ResidualTarget::Line(n) => match line(n) {
			Some(l) => Box::new(|x| l.m * x + l.b),
			None => return Vec::new(),
		},
		ResidualTarget::Fit(f) => match fits.iter().find(|x| x.fit == *f) {
			Some(f) => Box::new(|x| f.curve.eval(x)),
			None => return Vec::new(),
		},
		ResidualTarget::Function(n) => {
			let found = overlays
				.iter()
				.find(|o| nspire_doc::sym::same_name(&o.name, n))
				.and_then(|o| match &o.draw {
					Drawn::Function(f) => Some(f),
					Drawn::Value(_) => None,
				});
			match found {
				Some(f) => Box::new(|x| f.eval(x)),
				None => return Vec::new(),
			}
		}
	};
	pairs(x, y)
		.into_iter()
		.filter_map(|(a, c)| {
			let r = c - at(a);
			// What rounding leaves of a point on the line is no residual.
			let r = if r.abs() <= 1e-12 * c.abs().max(1.0) { 0.0 } else { r };
			r.is_finite().then_some((a, r))
		})
		.collect()
}

/// Draws the residual plot under a scatter plot: `points` (x, residual) over the same x axis, with a scale of their own
/// (runs 6 and 7).
pub fn residual_plot(s: &mut Scene, points: &[(f64, f64)], width: f64, height: f64) {
	let Some([lo, hi, _, _, left, right, bottom]) = s.frame else {
		return;
	};
	let unit = s.unit;
	let top = bottom + BAND_X * unit;
	s.side = Some(("Residual".into(), (top + height) / 2.0));
	let Some((rlo, rhi)) = data_range(points.iter().map(|p| p.1)).filter(|_| height > top) else {
		return;
	};
	vertical_axis(s, [rlo, rhi], left, width, [top, height], unit, None);
	// A label the page's foot would cut is left out (run 7: no −3.0).
	s.y_texts.retain(|t| t.2 <= height - 6.0 * unit);
	let py = |v: f64| height - (v - rlo) / (rhi - rlo) * (height - top);
	if rlo < 0.0 && rhi > 0.0 {
		let zero = py(0.0).round() + 0.5;
		s.axes.push((left, zero, width, zero));
	}
	s.small.extend(
		points
			.iter()
			.filter(|p| (lo..=hi).contains(&p.0))
			.map(|p| (left + (p.0 - lo) / (hi - lo) * (right - left), py(p.1))),
	);
}

/// How a drag takes a movable line: by the middle it moves, by an outer part it turns (run 6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grip {
	/// Moves the line: the slope stays.
	Move,
	/// Turns the line about its far visible end (about the origin while its intercept is locked).
	Turn,
}

/// The movable line (index into `lines`) a press at pixel `(x, y)` takes, and how; none within 6 px.
// TI's zones are not read; the middle third moves (run 6: 0.37 of the line moved it, 0.92 turned it).
pub fn grip(scene: &Scene, lines: &[Movable], x: f64, y: f64) -> Option<(usize, Grip)> {
	lines.iter().enumerate().rev().find_map(|(i, l)| {
		let [x0, y0, x1, y1] = segment(scene, l)?;
		let (dx, dy) = (x1 - x0, y1 - y0);
		let len2 = dx * dx + dy * dy;
		if len2 <= 0.0 {
			return None;
		}
		let t = (((x - x0) * dx + (y - y0) * dy) / len2).clamp(0.0, 1.0);
		let near = (x0 + t * dx - x).hypot(y0 + t * dy - y) <= 6.0;
		let middle = l.vertical || (1.0 / 3.0..=2.0 / 3.0).contains(&t) && !l.locked;
		near.then_some((i, if middle { Grip::Move } else { Grip::Turn }))
	})
}

/// The visible part of `line` in pixels: `[x0, y0, x1, y1]`.
pub fn segment(scene: &Scene, line: &Movable) -> Option<[f64; 4]> {
	let [lo, hi, vlo, vhi, left, right, bottom] = scene.frame?;
	let px = |v: f64| left + (v - lo) / (hi - lo) * (right - left);
	let py = |v: f64| bottom - (v - vlo) / (vhi - vlo) * bottom;
	if line.on_y {
		return (vlo..=vhi)
			.contains(&line.m)
			.then(|| [left, py(line.m), right, py(line.m)]);
	}
	if line.vertical {
		return (lo..=hi)
			.contains(&line.m)
			.then(|| [px(line.m), bottom, px(line.m), 0.0]);
	}
	let [a, c, d, e] = clip(line.m, line.b, [lo, hi], [vlo, vhi])?;
	Some([px(a), py(c), px(d), py(e)])
}

/// The point of the plot at pixel `(x, y)`.
pub fn world(scene: &Scene, x: f64, y: f64) -> Option<(f64, f64)> {
	let [lo, hi, vlo, vhi, left, right, bottom] = scene.frame?;
	(right > left && bottom > 0.0).then_some((
		lo + (x - left) / (right - left) * (hi - lo),
		vlo + (bottom - y) / bottom * (vhi - vlo),
	))
}

/// The case (row from 0) of the plot's point within 6 px of pixel `(x, y)`, the nearest one; `xs` and `ys` are the
/// scatter plot's lists.
pub fn point_at(scene: &Scene, xs: &Column, ys: &Column, x: f64, y: f64) -> Option<usize> {
	let [lo, hi, vlo, vhi, left, right, bottom] = scene.frame?;
	xs.items
		.iter()
		.zip(&ys.items)
		.enumerate()
		.filter_map(|(row, p)| match p {
			(Item::Num(a), Item::Num(b)) => {
				let px = left + (a - lo) / (hi - lo) * (right - left);
				let py = bottom - (b - vlo) / (vhi - vlo) * bottom;
				Some((row, (px - x).hypot(py - y)))
			}
			_ => None,
		})
		.filter(|&(_, d)| d <= 6.0)
		.min_by(|a, b| a.1.total_cmp(&b.1))
		.map(|(row, _)| row)
}

/// A dragged point's coordinate as list text, to the decimal place of one pixel (`per_pixel` in the plot's units):
/// the pointer cannot place more digits.
// TI's rounding of a dragged point is not observed.
pub fn dragged_value(v: f64, per_pixel: f64) -> String {
	let decimals = (-per_pixel.abs().log10().floor()).clamp(0.0, 12.0) as usize;
	let text = format!("{v:.decimals$}");
	let text = if text.contains('.') {
		text.trim_end_matches('0').trim_end_matches('.')
	} else {
		&text
	};
	if text == "-0" { "0".into() } else { text.into() }
}

/// The slope and intercept of `line` dragged from `from` to `to` (world points) with `grip`, in the window
/// `[xmin, xmax, ymin, ymax]`; none when the drag gives no line.
pub fn dragged(line: &Movable, grip: Grip, from: (f64, f64), to: (f64, f64), window: [f64; 4]) -> Option<[f64; 2]> {
	let out = match grip {
		_ if line.on_y => [line.m + to.1 - from.1, 0.0],
		_ if line.vertical => [line.m + to.0 - from.0, 0.0],
		Grip::Move => [line.m, line.b + (to.1 - from.1) - line.m * (to.0 - from.0)],
		Grip::Turn => {
			let pivot = if line.locked {
				(0.0, 0.0)
			} else {
				let [a, c, d, e] = clip(line.m, line.b, [window[0], window[1]], [window[2], window[3]])?;
				// The end farther from where the drag began stays.
				if (a - from.0).hypot(c - from.1) >= (d - from.0).hypot(e - from.1) {
					(a, c)
				} else {
					(d, e)
				}
			};
			let m = (to.1 - pivot.1) / (to.0 - pivot.0);
			[m, if line.locked { 0.0 } else { pivot.1 - m * pivot.0 }]
		}
	};
	out.iter().all(|v| v.is_finite()).then_some(out)
}

fn stat_vars(cas: &impl Cas) -> StatVars {
	cas.definitions()
		.into_iter()
		.filter(|(n, _)| n.starts_with("stat."))
		.collect()
}

/// Analyze ▸ Regression ▸ Show: runs TI's command of `fit` (`LinRegMx a1,b1`) on the problem's engine, so its
/// `stat.` variables are those of TI's command. The fit, and the `stat.` variables before and after (the
/// document stores the difference); TI's error message when the command fails.
pub fn run_fit(
	cas: &mut impl Cas,
	fit: Regression,
	x: &str,
	y: &str,
	settings: &DisplaySettings,
) -> Result<(Fit, StatVars, StatVars), String> {
	if !(nspire_doc::sym::valid_name(x) && nspire_doc::sym::valid_name(y)) {
		return Err("Invalid list name".into());
	}
	let before = stat_vars(cas);
	match fit_now(cas, fit, x, y, settings) {
		Ok(f) => {
			let after = stat_vars(cas);
			Ok((f, before, after))
		}
		Err(e) => {
			restore_stats(cas, &before, settings);
			Err(e)
		}
	}
}

/// Puts the engine's `stat.` variables back to `saved` (a result the document will not take).
pub fn restore_stats(cas: &mut impl Cas, saved: &StatVars, settings: &DisplaySettings) {
	for (n, _) in stat_vars(cas) {
		let _ = cas.delete(&n);
	}
	for (n, d) in saved {
		let _ = cas.define(n, d.clone(), settings);
	}
}

/// [`run_fit`] without the bookkeeping.
fn fit_now(cas: &mut impl Cas, fit: Regression, x: &str, y: &str, settings: &DisplaySettings) -> Result<Fit, String> {
	let entry = nspire_math::parse(&format!("{} {x},{y}", fit.command())).map_err(|e| e.to_string())?;
	cas.evaluate(&entry, settings).map_err(|e| e.to_string())?;
	let curve = match cas.definition("stat.regeqn") {
		Some(Definition::Function { body, .. }) => body.clone(),
		_ => return Err("Invalid data type".into()),
	};
	let equation = fill(fit.template(), cas, settings).ok_or_else(|| "Invalid data type".to_owned())?;
	let compiled =
		nspire_math::eval::compile(&curve, "x", &NoEnvironment, settings.angle).map_err(|e| e.to_string())?;
	// TI's second label line (run 5): R² for the polynomials, r² where the command stores it, else none.
	let polynomial = matches!(fit, Regression::Quadratic | Regression::Cubic | Regression::Quartic);
	let r2 = fill(
		if polynomial {
			"R\u{B2} = {r\u{B2}}"
		} else {
			"r\u{B2} = {r\u{B2}}"
		},
		cas,
		settings,
	);
	Ok(Fit {
		fit,
		curve: compiled,
		source: (curve, settings.angle),
		equation,
		r2,
	})
}

/// TI's equation text of a fit: each `{a}` of `template` is the value of `stat.a` as TI shows a number (`3.`,
/// `−1.66667`), `{-b}` the negation of `stat.b`.
fn fill(template: &str, cas: &impl Cas, settings: &DisplaySettings) -> Option<String> {
	let mut out = String::new();
	let mut rest = template;
	while let Some(i) = rest.find('{') {
		out.push_str(&rest[..i]);
		let end = i + rest[i..].find('}')?;
		let key = &rest[i + 1..end];
		let (negate, name) = key.strip_prefix('-').map_or((false, key), |n| (true, n));
		let Some(Definition::Value(v)) = cas.definition(&format!("stat.{name}")) else {
			return None;
		};
		let v = if negate { MathNode::negate(v.clone()) } else { v.clone() };
		out.push_str(&nspire_math::to_linear(&nspire_math::format::format_result(
			&v, settings,
		)));
		rest = &rest[end + 1..];
	}
	out.push_str(rest);
	Some(out)
}

/// The fits for a redraw (the lists may have changed): each as [`run_fit`], a fit that fails left out; then the
/// engine's `stat.` variables go back to what the document holds, so drawing changes no variable.
// TI also stores the new stat. results when it fits again (run 5); the app stores them only on Show.
pub fn redraw_fits(cas: &mut impl Cas, fits: &[Regression], x: &str, y: &str, settings: &DisplaySettings) -> Vec<Fit> {
	let saved = stat_vars(cas);
	let out = fits
		.iter()
		.filter_map(|&f| run_fit(cas, f, x, y, settings).ok().map(|r| r.0))
		.collect();
	restore_stats(cas, &saved, settings);
	out
}

/// Add Movable Line: TI's first line through the middle of the window, 1.25 times as steep as its diagonal.
// one observed page (run 3: 1.8056, −1.4306 in 0.1 to 10.9 by 0.7 to 16.3); TI's rule is not read.
pub fn movable_line([x0, x1]: [f64; 2], [y0, y1]: [f64; 2]) -> [f64; 2] {
	let m = 1.25 * (y1 - y0) / (x1 - x0);
	[m, (y0 + y1) / 2.0 - m * (x0 + x1) / 2.0]
}

/// The movable lines of a plot of one list, over the drawing: the selected one thick with its value beside it.
// TI's side for the value of a line near the right edge or the foot is not observed; the other side here.
pub fn vertical_lines(s: &mut Scene, page: &DataStats, selected: Option<&Selected>, width: f64, unit: f64) {
	let lines = page.plots.first().map_or(&[][..], |p| &p.movables);
	for l in lines.iter().filter(|l| l.vertical) {
		let Some([x0, y0, x1, y1]) = segment(s, l) else {
			continue;
		};
		let chosen = matches!(selected, Some(Selected::Line(n)) if nspire_doc::sym::same_name(n, &l.name));
		let of = Coloured::Line(l.name.clone());
		s.line(chosen, Some(page), &of, [(x0, y0, x1, y1)]);
		if chosen {
			if l.on_y {
				let foot = s.frame.map_or(y0, |f| f[6]);
				let (y, side) = if y0 + 30.0 * unit < foot {
					(y0 + 11.5 * unit, 0.0)
				} else {
					(y0 - 2.0 * unit, 1.0)
				};
				let label = (shown(&l.label()), (x0 + x1) / 2.0 - 29.0 * unit, y, 0.5, side);
				s.label(Some(page), &of, label);
				continue;
			}
			let (x, side) = if x0 < width - 60.0 * unit {
				(x0 + 12.0 * unit, 0.0)
			} else {
				(x0 - 12.0 * unit, 1.0)
			};
			s.label(Some(page), &of, (shown(&l.label()), x, 95.5 * unit, side, 0.5));
		}
	}
}

/// The part of the line `m*x+b` inside the window, as its two ends.
fn clip(m: f64, b: f64, [x0, x1]: [f64; 2], [y0, y1]: [f64; 2]) -> Option<[f64; 4]> {
	let (mut lo, mut hi) = (x0, x1);
	if m != 0.0 {
		let (a, c) = ((y0 - b) / m, (y1 - b) / m);
		lo = lo.max(a.min(c));
		hi = hi.min(a.max(c));
	} else if b < y0 || b > y1 {
		return None;
	}
	(lo < hi).then_some([lo, m * lo + b, hi, m * hi + b])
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
	// one distinct value pads by a tenth of its size; TI's rule for it is not observed yet.
	let pad = if hi > lo {
		(hi - lo) / 10.0
	} else {
		lo.abs().max(1.0) / 10.0
	};
	Some((lo - pad, hi + pad))
}

/// More bins than this are not drawn.
const MAX_BINS: usize = 10_000;

/// `v` rounded down to 1, 2 or 5 × 10ⁿ; 0 gives 1 (TI's rule, tns-format 7.8). A `v` so small that 10ⁿ underflows
/// gives 0, which callers refuse.
fn nice_floor(v: f64) -> f64 {
	if v == 0.0 {
		return 1.0;
	}
	let p = 10f64.powf(v.log10().floor());
	if !(p > 0.0 && p.is_finite()) {
		return 0.0;
	}
	let m = v / p;
	// A hair of slack: 2 × 10ⁿ must not read as 1.999… × 10ⁿ.
	let lead = if m >= 5.0 - 1e-9 {
		5.0
	} else if m >= 2.0 - 1e-9 {
		2.0
	} else {
		1.0
	};
	lead * p
}

/// TI's default histogram bins (tns-format 7.8): width, first edge and alignment. The width is a tenth of the data
/// range (floored first for whole numbers) rounded down to 1, 2 or 5 × 10ⁿ, and the bins start at the lowest
/// value; one distinct value gets one bin centred on it. `None` without data or with more than `MAX_BINS` bins.
pub fn bins(values: &[f64]) -> Option<[f64; 3]> {
	let (lo, hi) = values
		.iter()
		.filter(|v| v.is_finite())
		.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
	if lo > hi {
		return None;
	}
	// TI's per-value test behind this flag is not identified; whole numbers fit its observed pages.
	let whole = values.iter().all(|v| v.fract() == 0.0);
	let (a, b, parts) = if hi > lo {
		(lo, hi, 10.0)
	} else {
		let pad = if lo.abs() >= 50.0 {
			lo.abs() * 0.05
		} else if lo.fract() == 0.0 {
			0.5
		} else {
			5.0
		};
		(lo - pad, hi + pad, 1.0)
	};
	let raw = (b - a) / parts;
	let width = nice_floor(if whole { raw.floor() } else { raw });
	if !(width > 0.0 && width.is_finite()) || (b - a) / width > MAX_BINS as f64 {
		return None;
	}
	if hi == lo {
		let edge = (a + b) * 0.5 - width * 0.5;
		return Some([width, edge, edge]);
	}
	let mut align = lo - width;
	if lo >= 0.0 && align < 0.0 && !(whole && width == 1.0) {
		align = 0.0;
	}
	equal_bins(values, width, align)
}

/// Bins of `width` aligned on `alignment`, as Equal Bin Width sets them: the first edge is the last alignment + k ×
/// width at or below the lowest value (tns-format 7.8). `None` without data, for a width not above 0 or for more than
/// `MAX_BINS` bins.
pub fn equal_bins(values: &[f64], width: f64, alignment: f64) -> Option<[f64; 3]> {
	let (lo, hi) = values
		.iter()
		.filter(|v| v.is_finite())
		.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
	if lo > hi || !(width > 0.0 && width.is_finite() && alignment.is_finite()) || (hi - lo) / width > MAX_BINS as f64 {
		return None;
	}
	// TI steps to the edge one width at a time; the floor gets there at once, then corrects its rounding.
	let mut edge = alignment + ((lo - alignment) / width).floor() * width;
	if edge + width <= lo {
		edge += width;
	} else if lo < edge {
		edge -= width;
	}
	edge.is_finite().then_some([width, edge, alignment])
}

/// `v` rounded down; a hair under a whole number, which rounding leaves, reads as that number.
fn whole(v: f64) -> f64 {
	(v + 1e-9).floor()
}

/// The numbers of list `name`, voids left out.
pub fn values(columns: &[Column], name: &str) -> Vec<f64> {
	find(columns, Some(name))
		.map(|c| c.numbers().collect())
		.unwrap_or_default()
}

/// The bin of `v`, if it is one of the first `MAX_BINS` from `edge`.
fn bin_of(v: f64, width: f64, edge: f64) -> Option<usize> {
	// A value on an edge belongs to the bin it starts, also after rounding (4.1 − 0.5 is 17.999… widths of 0.2).
	let b = ((v - edge) / width + 1e-9).floor();
	(b >= 0.0 && b < MAX_BINS as f64).then_some(b as usize)
}

/// Cases per bin, from `edge` to the last bin with data.
fn counts(values: &[f64], width: f64, edge: f64) -> Vec<usize> {
	let mut out = Vec::new();
	for b in values.iter().filter_map(|&v| bin_of(v, width, edge)) {
		if b >= out.len() {
			out.resize(b + 1, 0);
		}
		out[b] += 1;
	}
	out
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
	// The histogram and the normal probability plot of a list on y alone are those of the list on x with the axes
	// changed over.
	if let (PlotKind::Histogram | PlotKind::NormalProbability, None, Some(y)) = (kind, x, y.filter(|y| y.is_numeric()))
	{
		let mut s = spec(columns, Some(&y.name), None, kind)?;
		(s.x, s.y) = (s.y, s.x);
		(s.x_range, s.y_range) = (s.y_range, s.x_range);
		return Some(s);
	}
	// Numbers on y without numbers on x: a dot plot or box plot upright, one for each category.
	if let Some(y) = y.filter(|y| y.is_numeric())
		&& x.is_none_or(|x| !x.is_numeric())
	{
		let (lo, hi) = data_range(split_cases(y, x, &[]).iter().map(|c| c.1))?;
		s.x = x.map(Column::axis_var);
		s.y = Some(y.axis_var());
		s.y_range = Some([lo, hi]);
		s.kind = if kind == PlotKind::Box { kind } else { PlotKind::Dot };
		return Some(s);
	}
	if let Some(list) = x.or(y).filter(|c| !c.is_numeric()) {
		// A string list: TI's quick plot is a dot chart. On y alone its chart lies.
		let (names, counts) = list.tally(None);
		if names.is_empty() || x.is_some() && y.is_some() {
			return None;
		}
		s.kind = match kind {
			PlotKind::BarChart | PlotKind::PieChart => kind,
			_ => PlotKind::DotChart,
		};
		let range = (s.kind == PlotKind::BarChart).then(|| [0.0, 1.1 * counts.into_iter().fold(1.0, f64::max)]);
		let list = Some(list.axis_var());
		if x.is_some() {
			(s.x, s.y_range) = (list, range);
		} else {
			(s.y, s.x_range) = (list, range);
		}
		return Some(s);
	}
	let Some(x) = x else {
		return Some(s);
	};
	s.x = Some(x.axis_var());
	s.y = y.map(Column::axis_var);
	if let Some(y) = y.filter(|c| c.is_numeric()) {
		// Two numeric lists: TI's quick plot is a scatter plot.
		s.kind = match kind {
			PlotKind::XyLine => PlotKind::XyLine,
			_ => PlotKind::Scatter,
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
	s.kind = if kind == PlotKind::Case || kind.two_lists() || kind.chart() {
		PlotKind::Dot
	} else {
		kind
	};
	s.x_range = Some([lo, hi]);
	match s.kind {
		PlotKind::Histogram if y.is_none() => {
			let b = bins(&values)?;
			let (xr, yr) = histogram::window(&histogram::equal(&values, b), HistogramScale::Frequency)?;
			s.x_range = Some(xr);
			s.y_range = Some(yr);
			s.bins = Some(b);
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

/// The numbers of `values` with the place in `order` (alphabetical when empty) of their category in `split`, sorted by
/// place, then value. Without `split` all are in place 0.
fn split_cases(values: &Column, split: Option<&Column>, order: &[usize]) -> Vec<(usize, f64, usize)> {
	let names = split.map(Column::categories).unwrap_or_default();
	let mut place: Vec<usize> = (0..names.len()).collect();
	for (slot, &i) in order.iter().enumerate() {
		if let Some(p) = place.get_mut(i) {
			*p = slot;
		}
	}
	let mut out: Vec<(usize, f64, usize)> = values
		.items
		.iter()
		.enumerate()
		.filter_map(|(i, it)| {
			let Item::Num(v) = it else {
				return None;
			};
			let row = match split {
				Some(c) => place[names.binary_search(&c.text(i)?).ok()?],
				None => 0,
			};
			Some((row, *v, i))
		})
		.collect();
	out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
	out
}

/// A fit's equation for reading: `3.*x−1.66667` where TI writes, and the document stores, `3.*x+−1.66667`.
fn signed(equation: &str) -> String {
	equation.replace("+\u{2212}", "\u{2212}")
}

/// An equation as TI shows it on the page: `·` for `*`, U+2212 for minus, `ᴇ` for the exponent sign.
fn shown(text: &str) -> String {
	// TI sets every power raised (run 5); the label raises only the polynomial's x², x³, x⁴.
	let text = text
		.replace('*', "\u{B7}")
		.replace('-', "\u{2212}")
		.replace(nspire_math::chars::EULER, "e")
		.replace("x^2", "x\u{B2}")
		.replace("x^3", "x\u{B3}")
		.replace("x^4", "x\u{2074}");
	to_unicode(&text)
}

/// A number to six significant digits, as TI labels a fitted line (`2.03101`), minus as U+2212.
fn significant(v: f64) -> String {
	if v == 0.0 || !v.is_finite() {
		return "0".into();
	}
	let decimals = (5 - v.abs().log10().floor() as i32).max(0) as usize;
	nspire_plot::number(v, decimals.min(MAX_DECIMALS))
}

/// More decimals than a label of the smallest f64 needs are never formatted (`format!` refuses past u16::MAX).
const MAX_DECIMALS: usize = 330;

/// What the page draws, in pixels of the drawing area.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
	/// The pixels of a handheld pixel.
	pub unit: f64,
	/// The axis bands: `(x, y, width, height)`.
	pub bands: Vec<(f64, f64, f64, f64)>,
	/// Grid lines at the ticks: `(x0, y0, x1, y1)`.
	pub grid: Vec<(f64, f64, f64, f64)>,
	/// The line at 0 of each axis that has it inside its range.
	pub zeros: Vec<(f64, f64, f64, f64)>,
	/// Axis lines and tick marks.
	pub axes: Vec<(f64, f64, f64, f64)>,
	/// Whiskers, joins and thin fitted lines.
	pub lines: Vec<(f64, f64, f64, f64)>,
	/// Fitted lines, drawn thick.
	pub fits: Vec<(f64, f64, f64, f64)>,
	/// The stored colours of lines: whether they are among the thick ones, which, and the colour.
	pub tints: Vec<(bool, Range<usize>, u32)>,
	/// Residual squares, drawn as outlines: `(x, y, width, height)`.
	pub squares: Vec<(f64, f64, f64, f64)>,
	/// Boxes and bars: `(x, y, width, height)` and the fill colour.
	pub rects: Vec<(f64, f64, f64, f64, u32)>,
	/// Pie slices: centre, radius, start and end angle (radians clockwise from 3 o'clock) and the fill colour.
	pub wedges: Vec<(f64, f64, f64, f64, f64, u32)>,
	/// Texts placed by a point: text, the point, and where the point lies on the text as fractions of its width
	/// and height (0, 0: its top left).
	pub anchored: Vec<Anchored>,
	/// The labels among them that have the colour of their line: which, and the colour.
	pub inked: Vec<(usize, u32)>,
	/// Shaded regions under a curve, filled in TI's grey without an outline.
	pub areas: Vec<Vec<(f64, f64)>>,
	/// The curve and both edges of each region of Shade Under Function, in the order of `areas`.
	pub shaded: Vec<(ShadeTarget, [f64; 2])>,
	/// The dotted line of a region being drawn: its place and lower end.
	pub dotted: Option<(f64, f64)>,
	/// The box that takes a region to the end of the numbers: the edge it gives, and `(x, y, width, height)`.
	pub endless: Option<(f64, [f64; 4])>,
	/// Mean, deviation and factor of a histogram's normal curve.
	pub normal: Option<[f64; 3]>,
	/// Data points with their fill colour.
	pub dots: Vec<(f64, f64, u32)>,
	/// Their radius.
	pub radius: f64,
	/// The points of a residual plot, smaller than the data points.
	pub small: Vec<(f64, f64)>,
	/// Tick labels of the horizontal axis: text and the top centre where it goes.
	pub texts: Vec<(String, f64, f64)>,
	/// The width of a category's place when `texts` are names: those that do not fit side by side stand upright.
	pub slot: Option<f64>,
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
	/// The box being dragged: `(x, y, width, height)`.
	pub rubber: Option<(f64, f64, f64, f64)>,
	/// Labels that read bottom to top over the plot: the middle of their line, a height, and the share of the label
	/// above it.
	pub turned: Vec<(String, f64, f64, f64)>,
	/// The shape of each dot (circle, square, triangle, diamond, and again); empty when all are circles.
	pub shapes: Vec<usize>,
	/// The strokes under the stacks of a split dot chart, `[x0, y0, x1, y1]`, and their colour.
	pub feet: Vec<([f64; 4], u32)>,
	/// The legend of a split.
	pub legend: Option<Legend>,
	/// The cases behind the dots, bars and slices.
	pub cases: trace::Cases,
	/// Each case's place on a box plot, drawn while it is selected.
	pub spots: Vec<(f64, f64, u32)>,
	/// Graph Trace's stops on box plots.
	pub quartiles: Vec<Stop>,
	/// The parts with selected cases, and the share of their cases that is selected.
	pub lit: Vec<(Mark, f64)>,
	/// The residual plot's title beside its axis and the height of its centre.
	pub side: Option<(String, f64)>,
	/// The case plot's caption list (`Caption: NAME`), `<none>` without one.
	pub caption: Option<String>,
	/// The problem has no list.
	pub empty: bool,
	/// The window `[xmin, xmax, ymin, ymax]` of a plot of a numeric list and where it lies: left, right and bottom
	/// in pixels (top 0). A plot without a vertical scale has 0 to 1.
	pub frame: Option<[f64; 7]>,
	/// The page's one list is on y: lines and values lie across the plot.
	pub on_y: bool,
}

/// A text, the point it is placed by, and where that lies on the text.
type Anchored = (String, f64, f64, f64, f64);

impl Scene {
	/// Adds the label of the line `of` in the line's colour, as in TI's software.
	fn label(&mut self, page: Option<&DataStats>, of: &Coloured, label: Anchored) {
		if let Some(colour) = page.and_then(|p| p.plots.first()?.colour(of)) {
			self.inked.push((self.anchored.len(), colour));
		}
		self.anchored.push(label);
	}

	/// Adds the pieces of the line `of` in the colour that `page` has for it, thick when it is selected.
	fn line(
		&mut self,
		thick: bool,
		page: Option<&DataStats>,
		of: &Coloured,
		pieces: impl IntoIterator<Item = (f64, f64, f64, f64)>,
	) {
		let list = if thick { &mut self.fits } else { &mut self.lines };
		let from = list.len();
		list.extend(pieces);
		let range = from..list.len();
		if let Some(colour) = page.and_then(|p| p.plots.first()?.colour(of)) {
			self.tints.push((thick, range, colour));
		}
	}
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

/// TI's height of an axis label, and its width of a digit and of a point, in handheld pixels (fit to its pages).
const LABEL_HEIGHT: f64 = 20.0;
const DIGIT: f64 = 8.0;
const POINT: f64 = 4.0;

/// `v` with `decimals` decimals, minus as U+2212, as TI labels an axis (`0.0`, `−0.8`).
fn fixed(v: f64, decimals: usize) -> String {
	let s = format!("{:.*}", decimals.min(MAX_DECIMALS), v);
	match s.trim_start_matches('-').trim_matches(|c| c == '0' || c == '.') {
		"" => s.trim_start_matches('-').to_owned(),
		_ => s.replace('-', "\u{2212}"),
	}
}

/// TI's marks on an axis from `lo` to `hi`, `length` handheld pixels long (tns-format 7.8): a mark every eighth of
/// the span rounded down to 1, 2 or 5 × 10ⁿ (on a frequency axis a whole number), a label on every `skip + 1`-th
/// mark so labels do not overlap. Labels count from 0 when the axis shows it. Each mark's value and its label
/// (empty for an unlabelled mark).
fn marks(lo: f64, hi: f64, length: f64, horizontal: bool, whole: bool) -> Vec<(f64, String)> {
	let span = hi - lo;
	if !(span > 0.0 && span.is_finite() && length > 0.0) {
		return Vec::new();
	}
	let raw = span / 8.0;
	let minor = nice_floor(if whole { raw.floor() } else { raw });
	// A span near the bottom of f64 gives no step; such an axis gets no marks.
	if !(minor > 0.0 && minor.is_finite()) {
		return Vec::new();
	}
	let decimals = if minor < 1.0 {
		((-minor.log10()).ceil() as usize).min(MAX_DECIMALS)
	} else {
		0
	};
	// shortcut: TI's own form of such numbers was not seen, take it over when it is.
	let far = lo.abs().max(hi.abs()) >= 1e10;
	let text = |v: f64| {
		if !far || v == 0.0 {
			return fixed(v, decimals);
		}
		let digits = (v.abs().log10().floor() - minor.log10().floor()).clamp(0.0, 14.0);
		let (m, e) = format!("{v:.*e}", digits as usize)
			.split_once('e')
			.map(|(m, e)| (m.to_owned(), e.to_owned()))
			.unwrap_or_default();
		let m = if m.contains('.') {
			m.trim_end_matches('0').trim_end_matches('.')
		} else {
			&m
		};
		format!("{m}ᴇ{e}").replace('-', "\u{2212}")
	};
	let px = (length * minor / span).floor().max(1.0);
	let skip = if (length / px).floor() < 3.0 {
		0.0
	} else if horizontal {
		let width = |v: f64| {
			text(v)
				.chars()
				.map(|c| if c == '.' { POINT } else { DIGIT })
				.sum::<f64>()
		};
		((width(lo).max(width(hi)).max(1.0) * 1.25 / px).ceil() - 1.0).max(0.0)
	} else {
		(LABEL_HEIGHT / px).ceil()
	};
	let every = skip as i64 + 1;
	let first = (lo / minor).ceil() as i64;
	let last = (hi / minor + 1e-9).floor() as i64;
	// Off the origin TI starts counting at the first mark, so its first label is mark skip − 1.
	let phase = if lo <= 0.0 && hi >= 0.0 {
		0
	} else {
		first.saturating_add((skip as i64 - 1).max(0))
	};
	(first..=last)
		.take(1000)
		.map(|k| {
			let v = k as f64 * minor;
			let labelled = k.saturating_sub(phase).rem_euclid(every) == 0;
			(v, if labelled { text(v) } else { String::new() })
		})
		.collect()
}

/// The edit that plots the list on x with the sums of the numeric list `list` for bars: a histogram of numbers **[TI]**,
/// a bar chart of strings, or their pie chart when `kind` asks for one. Numbers on y alone give a lying histogram.
pub fn summary_plot(columns: &[Column], on: [Option<&str>; 2], list: &str, kind: PlotKind) -> Option<DataStatsEdit> {
	let on = if on[0].is_some() { [on[0], None] } else { on };
	let kind = match find(columns, on[0].or(on[1]))?.is_numeric() {
		true => PlotKind::Histogram,
		false if kind == PlotKind::PieChart => kind,
		false => PlotKind::BarChart,
	};
	let [x, y] = on.map(|n| n.map(str::to_owned));
	let page = DataStats {
		x,
		y,
		plots: vec![nspire_doc::apps::Plot {
			plot_type: Some(kind.galileo()),
			summary: Some(list.to_owned()),
			..Default::default()
		}],
		nominal: [false; 2],
		split: None,
		attributes: Vec::new(),
		axes: Vec::new(),
		images: Vec::new(),
	};
	let list = summary(columns, &page)?.name.clone();
	let plot = page_spec(columns, &page)?;
	Some(DataStatsEdit::Summary { plot, list })
}

/// What the page plots of its lists as they are now, in the window that shows all of them.
pub fn page_spec(columns: &[Column], page: &DataStats) -> Option<PlotSpec> {
	let kind = page.kind().unwrap_or(PlotKind::Case);
	let x = find(columns, page.x.as_deref());
	let y = find(columns, page.y.as_deref());
	let mut s = spec(columns, x.map(|c| c.name.as_str()), y.map(|c| c.name.as_str()), kind)?;
	// TI picks bins once (when the plot has none) and keeps their width and alignment; the first edge and the
	// window follow the data.
	if let (Some(list), PlotKind::Histogram) = (find(columns, page.binned()), s.kind) {
		if let Some([width, _, alignment]) = page.plots.first().and_then(|p| p.bins) {
			s.bins = equal_bins(&list.numbers().collect::<Vec<_>>(), width, alignment).or(s.bins);
		}
		// Boundaries that do not fit the data leave the window of TI's own bins.
		let bars = histogram::of_page(columns, page, list).unwrap_or_default();
		if let Some((values, counts)) = histogram::window(&bars, page.scale()) {
			[s.x_range, s.y_range] = histogram::on_axes(page, [values, counts]).map(Some);
		}
	}
	if let (Some(names), PlotKind::BarChart, Some(list)) = (x.or(y), s.kind, summary(columns, page)) {
		let around = Some(histogram::around(&names.tally(Some(list)).1));
		if x.is_some() {
			s.y_range = around;
		} else {
			s.x_range = around;
		}
	}
	Some(s)
}

/// The edit that shows all data of the page (Window / Zoom ▸ Zoom - Data).
pub fn zoom_data(columns: &[Column], page: &DataStats) -> Option<DataStatsEdit> {
	let s = page_spec(columns, page)?;
	// Setting equal bins would take a list of boundaries off.
	let listed = page.plots.first().is_some_and(|p| p.bin_list.is_some());
	match (s.bins.filter(|_| !listed), s.x_range, s.y_range) {
		(Some(bins), Some(x_range), Some(y_range)) => Some(DataStatsEdit::Bins { bins, x_range, y_range }),
		(_, None, None) => None,
		(_, x, y) => Some(DataStatsEdit::Window([x, y])),
	}
}

/// Where a page's plot can be zoomed: the plot itself or one axis band.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
	Plot,
	Horizontal,
	Vertical,
}

/// The window after Zoom - In (`closer`) or Zoom - Out with a press at `from` and a release at `to`, `None` for an axis
/// that keeps its own. As TI's (0x180be4550, 0x180c12e80 **[TI]**): a click halves or doubles the window and leaves the
/// value under the pointer where it is; a drag zooms in to its box or shrinks the window into it; a click on an axis
/// band zooms that axis alone. An axis of counts (the horizontal one of a `lying` histogram) keeps its foot at 0; a bar
/// chart's zooms from its band only.
pub fn zoomed(
	scene: &Scene,
	(kind, lying): (PlotKind, bool),
	from: (f64, f64),
	to: (f64, f64),
	closer: bool,
) -> [Option<[f64; 2]>; 2] {
	let Some([lo, hi, vlo, vhi, left, right, bottom]) = scene.frame else {
		return [None, None];
	};
	let place = if from.0 < left {
		Place::Vertical
	} else if from.1 > bottom {
		Place::Horizontal
	} else {
		Place::Plot
	};
	let counted = matches!(kind, PlotKind::Histogram | PlotKind::BarChart);
	let scaled = counted || kind.two_lists() || kind == PlotKind::NormalProbability;
	// A bar chart has one scale, and only its band zooms it.
	let (across, up) = if kind == PlotKind::BarChart {
		(lying && place == Place::Horizontal, !lying && place == Place::Vertical)
	} else {
		(place != Place::Vertical, scaled && place != Place::Horizontal)
	};
	// The new ends of an axis from `lo` at pixel `p0` to `hi` at `p1`; `a` and `b` are the drag's ends in pixels.
	let axis = |[lo, hi]: [f64; 2], [p0, p1]: [f64; 2], [a, b]: [f64; 2], fixed: bool| {
		let at = |p: f64| lo + (p - p0) / (p1 - p0) * (hi - lo);
		let (first, last) = (at(a).min(at(b)), at(a).max(at(b)));
		if place != Place::Plot || from == to {
			let f = if closer { 0.5 } else { 2.0 };
			return if fixed {
				[0.0, hi * f]
			} else {
				[(lo - first) * f + first, (hi - first) * f + first]
			};
		}
		if closer {
			return [if fixed { 0.0 } else { first }, last];
		}
		let part = (last - first) / (hi - lo);
		let (mid, span) = ((first + last) / 2.0, (hi - lo) / part);
		let foot = if fixed {
			0.0
		} else {
			mid - (mid - lo) / (hi - lo) * span
		};
		[foot, foot + span]
	};
	let to = (to.0.clamp(left, right), to.1.clamp(0.0, bottom));
	let usable = |r: &[f64; 2]| r[0] < r[1] && r.iter().all(|v| v.is_finite());
	[
		across
			.then(|| axis([lo, hi], [left, right], [from.0, to.0], lying))
			.filter(usable),
		up.then(|| axis([vlo, vhi], [bottom, 0.0], [from.1, to.1], counted && !lying))
			.filter(usable),
	]
}

/// The page's plot for an area of `width` x `height` pixels: the case plot without variables, else a dot plot,
/// box plot, histogram or normal probability plot of a numeric list on x, in rows by a string list on y.
pub fn layout(
	columns: &[Column],
	page: Option<&DataStats>,
	fits: &[Fit],
	selected: Option<&Selected>,
	width: f64,
	height: f64,
) -> Scene {
	layout_scaled(columns, page, fits, selected, width, height, scale(width, height))
}

/// The scale of a plot that fills `width` x `height` as TI's fills the handheld's page.
pub fn scale(width: f64, height: f64) -> f64 {
	(width / PAGE.0).min(height / PAGE.1).max(0.1)
}

/// [`layout`] with `unit` pixels for a handheld pixel: a small pane needs more than its own scale for its texts.
pub fn layout_scaled(
	columns: &[Column],
	page: Option<&DataStats>,
	fits: &[Fit],
	selected: Option<&Selected>,
	width: f64,
	height: f64,
	unit: f64,
) -> Scene {
	let x = find(columns, page.and_then(|p| p.x.as_deref()));
	let y = find(columns, page.and_then(|p| p.y.as_deref()));
	let split = y.filter(|c| !c.is_numeric());
	let upright = x.is_none_or(|c| !c.is_numeric()) && y.is_some_and(Column::is_numeric);
	let sort = page.and_then(|p| p.plots.first()).map(|p| p.sort).unwrap_or_default();
	let mut s = Scene {
		unit,
		radius: RADIUS * unit,
		x_caption: x.map(|c| c.name.clone()),
		y_caption: y.map(|c| c.name.clone()),
		empty: columns.is_empty(),
		on_y: x.is_none() && upright,
		..Scene::default()
	};
	let mut spec = match page {
		Some(page) => page_spec(columns, page),
		None => spec(columns, None, None, PlotKind::Case),
	};
	let kept = |horizontal| {
		let range = page.and_then(|p| p.range(horizontal));
		range.filter(|[lo, hi]| lo < hi && (hi - lo).is_finite())
	};
	// The page keeps its window; data outside it is cut off.
	if let Some(s) = spec.as_mut() {
		for (shown, horizontal) in [(&mut s.x_range, true), (&mut s.y_range, false)] {
			if let (Some(shown), Some(range)) = (shown, kept(horizontal)) {
				*shown = range;
			}
		}
	}
	// Lists without a value: only the axes of the page's window.
	let bare = |c: Option<&Column>| c.is_none_or(|c| c.items.iter().all(|i| *i == Item::Void));
	let bare = spec.is_none() && x.or(y).is_some() && bare(x) && bare(y);
	let kind = spec.as_ref().map(|s| s.kind);
	let residual = kind.is_some_and(PlotKind::two_lists)
		&& page.and_then(|p| p.plots.first()).is_some_and(|p| p.residual.is_some());
	let lying = page.is_some_and(DataStats::lying);
	let foot = match (x, kind) {
		(None, Some(PlotKind::NormalProbability | PlotKind::BarChart)) => BAND_X,
		(None, _) if lying => BAND_X,
		(None, _) | (_, Some(PlotKind::PieChart)) => BAND,
		(_, Some(k)) if k.chart() || upright => BAND_CATEGORIES,
		_ => BAND_X,
	};
	let bottom = height - foot * unit;
	let sums = page.and_then(|p| summary(columns, p));
	// What an axis of cases counts; sums need no whole marks.
	let scale = match kind {
		Some(PlotKind::Histogram) => Some(page.map(DataStats::scale).unwrap_or_default()),
		Some(PlotKind::BarChart) => Some(HistogramScale::Frequency),
		_ => None,
	}
	.filter(|s| sums.is_none() || *s != HistogramScale::Frequency);
	let band = match kind {
		Some(PlotKind::Scatter | PlotKind::XyLine) if residual => BAND_RESIDUAL,
		Some(PlotKind::BarChart) if split.is_some() => BAND_SPLIT,
		Some(
			PlotKind::Histogram
			| PlotKind::BarChart
			| PlotKind::NormalProbability
			| PlotKind::Scatter
			| PlotKind::XyLine,
		) => spec
			.as_ref()
			.and_then(|s| s.y_range)
			.map_or(BAND, |range| label_band(range, bottom / unit, scale.filter(|_| !lying))),
		_ if upright => spec
			.as_ref()
			.and_then(|s| s.y_range)
			.map_or(BAND, |range| label_band(range, bottom / unit, None)),
		Some(PlotKind::PieChart) => BAND,
		_ if bare => y
			.and(kept(false))
			.map_or(BAND, |range| label_band(range, bottom / unit, None)),
		_ if split.is_some() => BAND_SPLIT,
		_ => BAND,
	};
	let left = band * unit;
	// The residual plot takes the page's foot, under the horizontal axis.
	let bottom = if residual {
		(bottom * RESIDUAL_SPLIT).round()
	} else {
		bottom
	};
	s.bands.push((0.0, 0.0, left, if residual { height } else { bottom }));
	s.bands
		.push((0.0, bottom, width, if residual { foot * unit } else { height - bottom }));
	if x.is_none() && y.is_none() {
		// The case plot: a dot per case, labelled with its value in the caption list.
		// Without a list of its own TI takes the first of words, never one of numbers.
		let words = columns
			.iter()
			.filter(|c| c.items.iter().any(|i| matches!(i, Item::Cat(_))));
		let caption =
			find(columns, page.and_then(DataStats::caption)).or_else(|| words.min_by_key(|c| c.name.to_lowercase()));
		s.caption = Some(caption.map_or_else(|| "<none>".into(), |c| c.name.clone()));
		let n = columns.iter().map(|c| c.items.len()).max().unwrap_or(0);
		let r = s.radius;
		let labelled = caption.filter(|_| n <= MAX_NOTES);
		for i in 0..n {
			let px = left + r + spread(i, 1) * (width - left - 4.0 * r - 12.0 * unit);
			let py = 16.0 * unit + r + spread(i, 2) * (bottom - 18.0 * unit - 2.0 * r);
			s.dots.push((px, py, CATEGORY_COLOURS[0]));
			s.cases.dots.push(i);
			if let Some(t) = labelled.and_then(|c| c.text(i)).filter(|t| !t.is_empty()) {
				s.notes.push((t, px + r + 2.0 * unit, py));
			}
		}
		return s;
	}
	if bare {
		if let Some(range) = x.and(kept(true)) {
			horizontal_axis(&mut s, range, left, width, bottom, unit, None);
		}
		if let Some(range) = y.and(kept(false)) {
			vertical_axis(&mut s, range, left, width, [0.0, bottom], unit, None);
		}
		s.anchored
			.push((NO_NUMBERS.into(), (left + width) / 2.0, bottom / 2.0, 0.5, 0.5));
		return s;
	}
	let Some(spec) = spec else {
		return s;
	};
	let counted = |s: HistogramScale| s.name().to_owned();
	let counted = scale.map(counted).or(sums.map(|l| l.name.clone()));
	if let (Some(page), Some(y), Some([lo, hi]), Some([vlo, vhi])) =
		(page.filter(|_| lying), y, spec.x_range, spec.y_range)
	{
		horizontal_axis(&mut s, [lo, hi], left, width, bottom, unit, scale);
		vertical_axis(&mut s, [vlo, vhi], left, width, [0.0, bottom], unit, None);
		s.x_caption = counted;
		s.frame = Some([lo, hi, vlo, vhi, left, width, bottom]);
		let px = |v: f64| left + (v - lo) / (hi - lo) * (width - left);
		let py = |v: f64| bottom - (v - vlo) / (vhi - vlo) * bottom;
		let middle = ((left + width) / 2.0, bottom / 2.0);
		histogram_bars(&mut s, columns, page, y, middle, |b, cases| {
			let foot = px(0.0).max(left);
			[foot, py(b.hi), (px(cases) - foot).max(0.0), py(b.lo) - py(b.hi)]
		});
		return s;
	}
	if let (true, Some(y), Some([mean, sd]), Some([lo, hi]), Some([vlo, vhi])) =
		(s.on_y, y, spec.normal, spec.x_range, spec.y_range)
	{
		horizontal_axis(&mut s, [lo, hi], left, width, bottom, unit, None);
		vertical_axis(&mut s, [vlo, vhi], left, width, [0.0, bottom], unit, None);
		s.x_caption = Some(EXPECTED_Z.into());
		s.frame = Some([lo, hi, vlo, vhi, left, width, bottom]);
		let px = |z: f64| left + (z - lo) / (hi - lo) * (width - left);
		let py = |v: f64| bottom - (v - vlo) / (vhi - vlo) * bottom;
		quantiles(&mut s, y, &|v, z| (px(z), py(v)));
		s.fits.push((px(lo), py(mean + sd * lo), px(hi), py(mean + sd * hi)));
		// TI's text box is 164 to 318 by 125 to 146.
		let label = format!("y = {}\u{B7}x+{}", significant(sd), significant(mean)).replace("+\u{2212}", "\u{2212}");
		s.anchored.push((label, width - 2.0 * unit, 135.5 * unit, 1.0, 0.5));
		return s;
	}
	let extended = page.and_then(|p| p.plots.first()).is_some_and(|p| p.extended);
	let boxes = (spec.kind == PlotKind::Box).then_some(extended);
	if let (true, Some(y), Some([lo, hi])) = (upright, y, spec.y_range) {
		vertical_axis(&mut s, [lo, hi], left, width, [0.0, bottom], unit, None);
		s.frame = Some([0.0, 1.0, lo, hi, left, width, bottom]);
		// Without a list on x every number is in one place that has no name.
		let (names, order) = x.map_or((vec![String::new()], vec![0]), |x| {
			(x.categories(), x.order(sort, None))
		});
		let slot = (width - left) / names.len().max(1) as f64;
		if slot >= 8.0 * unit && x.is_some() {
			s.slot = Some(slot);
			for (i, &c) in order.iter().enumerate() {
				s.texts
					.push((names[c].clone(), left + slot * (i as f64 + 0.5), bottom + 3.0 * unit));
			}
		}
		// The stacks grow to the right from the left edge of their category.
		let at = |row: usize, v: f64, up: f64| (left + slot * row as f64 + up, bottom - (v - lo) / (hi - lo) * bottom);
		let cases = split_cases(y, x, &order);
		let colours = x.map_or(vec![y.colour()], |x| x.category_colours(&names));
		rows(&mut s, &cases, (&order, &colours), slot, boxes, unit, &at);
		return s;
	}
	if let (true, Some(names)) = (spec.kind.chart(), x.or(y)) {
		let order = names.order(sort, sums);
		let labels = page.and_then(|p| p.plots.first()).is_some_and(|p| p.all_labels);
		let by = page
			.and_then(|p| find(columns, p.split.as_deref()))
			.filter(|_| sums.is_none() && spec.kind != PlotKind::PieChart);
		if spec.kind == PlotKind::PieChart && names.tally(sums).1.iter().any(|&n| n < 0.0) {
			s.anchored
				.push((INVALID_SUMS.into(), (left + width) / 2.0, bottom / 2.0, 0.5, 0.5));
			return s;
		}
		let draw = |s: Scene, spec: &PlotSpec, area: [f64; 4]| match by {
			Some(by) => split_chart(s, [names, by], &order, spec, labels, area),
			None => {
				let mut s = chart(s, names, sums, &order, spec, area[0], area[1], area[2], unit);
				if labels {
					count_labels(&mut s, names, sums, &order, unit);
				}
				s
			}
		};
		if spec.kind == PlotKind::PieChart
			&& let Some(l) = sums
		{
			let free = if x.is_some() {
				&mut s.y_caption
			} else {
				&mut s.x_caption
			};
			*free = Some(l.name.clone());
		}
		if x.is_some() || spec.kind == PlotKind::PieChart {
			return draw(s, &spec, [left, bottom, width, unit]);
		}
		// Names on y: the chart of names on x, drawn on its side.
		let radius = s.radius;
		let upright = PlotSpec {
			y_range: spec.x_range,
			..spec.clone()
		};
		let blank = Scene {
			radius,
			..Scene::default()
		};
		let chart = draw(blank, &upright, [0.0, width - left, bottom, unit]);
		lay(&mut s, chart, [left, bottom, width, unit]);
		if let Some([lo, hi]) = spec.x_range {
			horizontal_axis(&mut s, [lo, hi], left, width, bottom, unit, scale);
			s.frame = Some([lo, hi, 0.0, 1.0, left, width, bottom]);
		}
		return s;
	}
	let Some(x) = x else {
		return s;
	};
	let Some([lo, hi]) = spec.x_range else {
		return s;
	};
	let px = |v: f64| left + (v - lo) / (hi - lo) * (width - left);
	horizontal_axis(&mut s, [lo, hi], left, width, bottom, unit, None);
	let two = spec.kind.two_lists();
	// The vertical scale of a histogram, normal probability plot or scatter plot.
	let [vlo, vhi] = spec.y_range.unwrap_or([0.0, 1.0]);
	let py = |v: f64| bottom - (v - vlo) / (vhi - vlo) * bottom;
	if matches!(spec.kind, PlotKind::Histogram | PlotKind::NormalProbability) || two {
		match spec.kind {
			PlotKind::Histogram => s.y_caption = counted,
			PlotKind::NormalProbability => s.y_caption = Some(EXPECTED_Z.into()),
			_ => {}
		}
		vertical_axis(&mut s, [vlo, vhi], left, width, [0.0, bottom], unit, scale);
	}
	s.frame = Some([lo, hi, vlo, vhi, left, width, bottom]);
	let values: Vec<f64> = x.numbers().collect();
	match spec.kind {
		PlotKind::Scatter | PlotKind::XyLine => {
			let Some(y) = y else {
				return s;
			};
			let p = pairs(x, y);
			// TI joins the cases in list order, also for unsorted x (run 4).
			if spec.kind == PlotKind::XyLine {
				for w in p.windows(2) {
					s.lines.push((px(w[0].0), py(w[0].1), px(w[1].0), py(w[1].1)));
				}
			}
			s.dots.extend(p.iter().map(|&(a, b)| (px(a), py(b), y.colour())));
			s.cases.dots = trace::paired(x, y);
			// Analyze, as runs 3 and 5 showed it: the selected line or fit thick with its label flush right in TI's
			// text box, the others thin with their labels off the page. With nothing selected (a page just opened)
			// every line is thin.
			let lines = page
				.and_then(|p| p.plots.first())
				.map_or(&[][..], |p| p.movables.as_slice());
			let sloped: Vec<&Movable> = lines.iter().filter(|l| !l.vertical).collect();
			let ends =
				|m: f64, b: f64| clip(m, b, [lo, hi], [vlo, vhi]).map(|[a, c, d, e]| (px(a), py(c), px(d), py(e)));
			let is_line = |n: &str| matches!(selected, Some(Selected::Line(s)) if nspire_doc::sym::same_name(s, n));
			let is_fit = |f: Regression| matches!(selected, Some(Selected::Fit(s)) if *s == f);
			// Run 6: a square from point (a, c) to the curve's value `at` there, on the side where it stays clear of
			// the curve (`slope` there), cut to the plot.
			let square = |a: f64, c: f64, at: f64, slope: f64| {
				let (x0, y0, y1) = (px(a), py(c), py(at));
				let side = (y1 - y0).abs();
				let x1 = if (c - at) * slope <= 0.0 { x0 + side } else { x0 - side };
				let [x0, x1] = [x0.min(x1).max(left), x0.max(x1).min(width)];
				let [y0, y1] = [y0.min(y1).max(0.0), y0.max(y1).min(bottom)];
				(x1 > x0 && y1 > y0 && side.is_finite()).then_some((x0, y0, x1 - x0, y1 - y0))
			};
			for l in &sloped {
				s.line(is_line(&l.name), page, &Coloured::Line(l.name.clone()), ends(l.m, l.b));
				if l.squares.is_some() {
					let room = MAX_SQUARES.saturating_sub(s.squares.len());
					s.squares.extend(
						p.iter()
							.take(room)
							.filter_map(|&(a, c)| square(a, c, l.m * a + l.b, l.m)),
					);
				}
			}
			let squared = |f: Regression| {
				page.and_then(|p| p.plots.first())
					.is_some_and(|p| p.fit_squares.contains(&f))
			};
			let window = nspire_plot::Window {
				xmin: lo,
				xmax: hi,
				ymin: vlo,
				ymax: vhi,
			};
			let columns = ((width - left) as usize).clamp(2, 4000);
			for f in fits {
				let segments = nspire_plot::sample(|t| f.curve.eval(t), &window, columns);
				let pieces = segments
					.iter()
					.flat_map(|seg| seg.windows(2).map(|w| (px(w[0].0), py(w[0].1), px(w[1].0), py(w[1].1))));
				s.line(is_fit(f.fit), page, &Coloured::Fit(f.fit), pieces);
				if squared(f.fit) {
					let h = ((hi - lo) * 1e-6).max(1e-12);
					let room = MAX_SQUARES.saturating_sub(s.squares.len());
					s.squares.extend(p.iter().take(room).filter_map(|&(a, c)| {
						let slope = (f.curve.eval(a + h) - f.curve.eval(a - h)) / (2.0 * h);
						square(a, c, f.curve.eval(a), slope)
					}));
				}
			}
			let labelled = match labelled(page, selected) {
				Some(Selected::Fit(f)) => fits.iter().find(|x| x.fit == f).map(Ok),
				Some(Selected::Line(n)) => {
					let found = sloped.iter().find(|l| nspire_doc::sym::same_name(&l.name, &n));
					found.copied().map(Err)
				}
				_ => None,
			};
			let right = width - 2.0 * unit;
			// Over a residual plot TI's labels sit higher (run 7: 47 and 71 for 71 and 105).
			let down = unit * if residual { 0.7 } else { 1.0 };
			match labelled {
				// TI's r² line sits right under the equation, both flush left (run 5).
				// Run 7: while squares show, the sum takes r²'s place.
				Some(Ok(f)) => {
					let mut text = format!("y = {}", signed(&f.equation));
					if squared(f.fit) {
						text = format!("{text}\n{}", squares_text(fit_sum(&p, f)));
					} else if let Some(r2) = &f.r2 {
						text = format!("{text}\n{r2}");
					}
					let first = 0.5 / text.lines().count() as f64;
					let label = (shown(&text), right, 81.5 * down, 1.0, first);
					s.label(page, &Coloured::Fit(f.fit), label);
				}
				Some(Err(l)) => {
					let (text, first) = match l.squares {
						Some(_) => (
							format!("{}\n{}", l.label(), squares_text(residual_sum(&p, l.m, l.b))),
							0.25,
						),
						None => (l.label(), 0.5),
					};
					let label = (shown(&text), right, 115.5 * down, 1.0, first);
					s.label(page, &Coloured::Line(l.name.clone()), label);
				}
				None => {}
			}
			return s;
		}
		PlotKind::Histogram => {
			let Some(page) = page else {
				return s;
			};
			let scale = page.scale();
			let middle = ((left + width) / 2.0, bottom / 2.0);
			let drawn = histogram_bars(&mut s, columns, page, x, middle, |b, cases| {
				let (top, foot) = (py(cases), py(0.0).min(bottom));
				[px(b.lo), top.min(foot), px(b.hi) - px(b.lo), (foot - top).abs()]
			});
			if !drawn {
				return s;
			}
			let plot = page.plots.first();
			let curve = plot
				.filter(|p| p.normal_pdf.is_some())
				.and_then(|p| histogram::normal(&values, p.bins?[0], scale));
			if let Some((pdf, factor)) = curve {
				let bell = [pdf.mean, pdf.sd, factor];
				s.normal = Some(bell);
				let at = |v: f64| histogram::bell(bell, v);
				let steps = ((width - left) as usize).clamp(2, 4000);
				let points: Vec<(f64, f64)> = (0..=steps)
					.map(|i| lo + (hi - lo) * i as f64 / steps as f64)
					.map(|v| (px(v), py(at(v))))
					.collect();
				let pieces = points.windows(2).map(|w| (w[0].0, w[0].1, w[1].0, w[1].1));
				let chosen = selected == Some(&Selected::NormalPdf);
				s.line(chosen, Some(page), &Coloured::NormalPdf, pieces);
				if labelled(Some(page), selected) == Some(Selected::NormalPdf) {
					// TI's text box: 125 to 146, up to the page's right edge.
					let right = width - 2.0 * unit;
					let label = (shown(&pdf.label()), right, 135.5 * unit, 1.0, 0.5);
					s.label(Some(page), &Coloured::NormalPdf, label);
				}
			}
			return s;
		}
		PlotKind::NormalProbability => {
			let Some([mean, sd]) = spec.normal else {
				return s;
			};
			quantiles(&mut s, x, &|v, z| (px(v), py(z)));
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
	let order = split.map_or(vec![0], |c| c.order(sort, None));
	let row_h = bottom / names.len().max(1) as f64;
	if row_h >= 8.0 * unit {
		for (r, name) in order.iter().filter_map(|&i| names.get(i)).enumerate() {
			s.rows.push((name.clone(), left * 0.72, row_h * (r as f64 + 0.5)));
		}
	}
	let cases = split_cases(x, split, &order);
	let at = |row: usize, v: f64, up: f64| (px(v), row_h * (row as f64 + 1.0) - up);
	let colours = split.map_or(vec![x.colour()], |c| c.category_colours(&names));
	rows(&mut s, &cases, (&order, &colours), row_h, boxes, unit, &at);
	s
}

/// Draws `chart`, one of names on x in a plot that starts at 0, on its side: the names run down the vertical axis, and
/// what stood on them starts at it.
fn lay(s: &mut Scene, chart: Scene, [left, bottom, width, unit]: [f64; 4]) {
	let x = |y: f64| width - y;
	s.rows
		.extend(chart.texts.into_iter().map(|(t, at, _)| (t, left * 0.72, at)));
	s.dots.extend(chart.dots.into_iter().map(|(a, b, rgb)| (x(b), a, rgb)));
	s.rects.extend(
		chart
			.rects
			.into_iter()
			.map(|(a, b, w, h, rgb)| (x(b + h), a, h, w, rgb)),
	);
	s.feet.extend(
		chart
			.feet
			.into_iter()
			.map(|([a, b, c, d], rgb)| ([x(b), a, x(d), c], rgb)),
	);
	// A label over a bar goes beside its end, one inside it stays inside.
	s.anchored.extend(
		chart
			.turned
			.into_iter()
			.map(|(t, a, b, above)| (t, x(b), a, 1.0 - above, 0.5)),
	);
	(s.radius, s.cases, s.shapes) = (chart.radius, chart.cases, chart.shapes);
	if chart.y_caption.is_some() {
		s.x_caption = chart.y_caption;
	}
	// The legend of a split stands upright.
	if let Some(mut legend) = chart.legend {
		s.y_caption = chart.x_caption;
		let fits = |y: f64| y + LEGEND_ROW * unit / 2.0 <= bottom;
		legend.symbols.retain(|l| fits(l.1));
		legend.area[0] += left;
		legend.area[3] = legend.area[3].min(LEGEND_ROW * unit * (legend.symbols.len() + 1) as f64);
		for l in &mut legend.symbols {
			l.0 += left;
		}
		let [_, _, w, h] = legend.area;
		s.anchored.retain(|t| t.1 > left + w || t.2 > h);
		s.anchored.extend(
			chart
				.anchored
				.into_iter()
				.filter(|t| fits(t.2))
				.map(|(t, a, b, c, d)| (t, a + left, b, c, d)),
		);
		s.legend = Some(legend);
	}
}

/// The title of the axis of a normal probability plot that has no list.
const EXPECTED_Z: &str = "Expected z";

/// The dots of a normal probability plot; `at` gives the point for a case's value and the z expected for it.
fn quantiles(s: &mut Scene, list: &Column, at: &dyn Fn(f64, f64) -> (f64, f64)) {
	let sorted = split_cases(list, None, &[]);
	let n = sorted.len() as f64;
	for (i, &(_, v, row)) in sorted.iter().enumerate() {
		let (x, y) = at(v, inv_phi((i as f64 + 0.5) / n));
		s.dots.push((x, y, list.colour()));
		s.cases.dots.push(row);
	}
}

/// Draws `cases` (place and value, sorted) as box plots (`boxes`: with extended whiskers) or stacked dots. A place is
/// `size` pixels across; `at` gives the point for a place, a value and a height above the place's base. `order` holds
/// the category of each place, and `colours` those of the categories.
fn rows(
	s: &mut Scene,
	cases: &[(usize, f64, usize)],
	(order, colours): (&[usize], &[u32]),
	size: f64,
	boxes: Option<bool>,
	unit: f64,
	at: &dyn Fn(usize, f64, f64) -> (f64, f64),
) {
	let colour = |row: usize| {
		let own = order.get(row).and_then(|&c| colours.get(c));
		own.copied().unwrap_or(CATEGORY_COLOURS[0])
	};
	if let Some(extended) = boxes {
		// A modified box plot: whiskers to the last values within 1.5 IQR of the box, the rest as dots; extended ones
		// reach every value.
		let mut rows: Vec<Vec<(f64, f64)>> = vec![Vec::new(); order.len().max(1)];
		let mid = (0.49 * size).round();
		for &(place, v, row) in cases {
			rows[place].push((v, 1.0));
			let (x, y) = at(place, v, mid);
			s.spots.push((x, y, colour(place)));
			s.cases.spots.push(row);
		}
		for (row, v) in rows.iter().enumerate() {
			if v.is_empty() {
				continue;
			}
			let (_, q1, med, q3, _) = stats::quartiles(v);
			let fence = if extended { f64::INFINITY } else { 1.5 * (q3 - q1) };
			let inside: Vec<f64> = v
				.iter()
				.map(|p| p.0)
				.filter(|&x| x >= q1 - fence && x <= q3 + fence)
				.collect();
			let (wlo, whi) = inside
				.iter()
				.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
			let [low, high] = [0.24, 0.74].map(|part| (part * size).round());
			let line = |a: (f64, f64), b: (f64, f64)| (a.0, a.1, b.0, b.1);
			let (a, b) = (at(row, q1, high), at(row, q3, low));
			s.rects.push((
				a.0.min(b.0),
				a.1.min(b.1),
				(b.0 - a.0).abs(),
				(b.1 - a.1).abs(),
				colour(row),
			));
			s.lines.push(line(at(row, med, high), at(row, med, low)));
			s.lines.push(line(at(row, wlo, mid), at(row, q1, mid)));
			s.lines.push(line(at(row, q3, mid), at(row, whi, mid)));
			let mut stops = vec![
				(wlo, significant(wlo)),
				(q1, format!("Q\u{2081}: {}", significant(q1))),
				(med, format!("Median: {}", significant(med))),
				(q3, format!("Q\u{2083}: {}", significant(q3))),
				(whi, significant(whi)),
			];
			for p in v.iter().filter(|p| p.0 < q1 - fence || p.0 > q3 + fence) {
				let (x, y) = at(row, p.0, mid);
				s.dots.push((x, y, colour(row)));
				stops.push((p.0, significant(p.0)));
			}
			stops.sort_by(|a, b| a.0.total_cmp(&b.0));
			s.quartiles.extend(stops.into_iter().map(|(v, label)| {
				let ((x, y), beside) = (at(row, v, mid), at(row, v, high));
				Stop {
					mark: Mark::Cross(x, y, false),
					label,
					// Above a box that lies, beside one that stands.
					at: if beside.1 < y {
						(x, beside.1 - 10.0 * unit)
					} else {
						(beside.0 + 4.0 * unit, y)
					},
					card: false,
				}
			}));
		}
		s.radius = s.radius.min(3.0 * unit);
		return;
	}
	// A dot plot: equal values stack upwards.
	let mut levels = Vec::with_capacity(cases.len());
	for (i, c) in cases.iter().enumerate() {
		levels.push(if i > 0 && (cases[i - 1].0, cases[i - 1].1) == (c.0, c.1) {
			levels[i - 1] + 1
		} else {
			0
		});
	}
	// dots shrink so the highest stack fits its row; TI's own rule for many cases is not observed yet.
	let highest = levels.iter().max().map_or(1.0, |&l| f64::from(l + 1));
	// Each dot has a pixel of room around it (run 9: 14 apart, the first 9 above the base).
	s.radius = s.radius.min((size - 4.0 * unit) / (2.0 * highest) - unit).max(unit);
	s.cases.dots = cases.iter().map(|c| c.2).collect();
	for (&(row, v, _), &level) in cases.iter().zip(&levels) {
		let step = 2.0 * (s.radius + unit);
		let (x, y) = at(row, v, step / 2.0 + 2.0 * unit + f64::from(level) * step);
		s.dots.push((x, y, colour(row)));
	}
}

/// The horizontal axis: its line, grid lines and long marks at the labels, short marks between them (`scale`: what an
/// axis of cases counts).
fn horizontal_axis(
	s: &mut Scene,
	[lo, hi]: [f64; 2],
	left: f64,
	width: f64,
	bottom: f64,
	unit: f64,
	scale: Option<HistogramScale>,
) {
	s.axes.push((left, bottom + 0.5, width, bottom + 0.5));
	let px = |t: f64| (left + (t - lo) / (hi - lo) * (width - left)).round() + 0.5;
	if lo < 0.0 && hi > 0.0 {
		s.zeros.push((px(0.0), 0.0, px(0.0), bottom));
	}
	for (t, text) in scale_marks([lo, hi], (width - left) / unit, true, scale) {
		let x = px(t);
		let long = !text.is_empty();
		if long {
			s.grid.push((x, 0.0, x, bottom));
			s.texts.push((text, x, bottom + 3.0 * unit));
		}
		s.axes
			.push((x, bottom, x, bottom + if long { 3.0 } else { 1.5 } * unit));
	}
}

/// The marks of an axis `length` handheld pixels long: whole numbers for `scale`'s cases, `%` for its percent.
fn scale_marks([lo, hi]: [f64; 2], length: f64, horizontal: bool, scale: Option<HistogramScale>) -> Vec<(f64, String)> {
	let mut out = marks(lo, hi, length, horizontal, scale == Some(HistogramScale::Frequency));
	if scale == Some(HistogramScale::Percent) {
		for (_, text) in out.iter_mut().filter(|m| !m.1.is_empty()) {
			text.push('%');
		}
	}
	out
}

/// The width of a label in TI's font, in handheld pixels (fit to its pages).
fn label_width(text: &str) -> f64 {
	text.chars()
		.map(|c| match c {
			'.' | ' ' => POINT,
			'(' | ')' => 5.0,
			'%' => 13.0,
			'\u{2212}' => 9.0,
			_ => DIGIT,
		})
		.sum()
}

/// TI's band beside a vertical axis: 32 handheld pixels and its widest label.
fn label_band(range: [f64; 2], length: f64, scale: Option<HistogramScale>) -> f64 {
	// Labels that would push the plot off the page are cut.
	let widest = scale_marks(range, length, false, scale)
		.iter()
		.map(|m| label_width(&m.1))
		.fold(DIGIT, f64::max);
	32.0 + widest.min(80.0)
}

/// The vertical axis from `lo` at `bottom` to `hi` at `top`: its line, TI's marks, grid lines and labels (`scale`:
/// what an axis of cases counts).
fn vertical_axis(
	s: &mut Scene,
	[lo, hi]: [f64; 2],
	left: f64,
	width: f64,
	[top, bottom]: [f64; 2],
	unit: f64,
	scale: Option<HistogramScale>,
) {
	s.axes.push((left - 0.5, top, left - 0.5, bottom));
	let py = |t: f64| (bottom - (t - lo) / (hi - lo) * (bottom - top)).round() + 0.5;
	if lo < 0.0 && hi > 0.0 {
		s.zeros.push((left, py(0.0), width, py(0.0)));
	}
	for (t, text) in scale_marks([lo, hi], (bottom - top) / unit, false, scale) {
		let y = py(t);
		let long = !text.is_empty();
		if long {
			s.grid.push((left, y, width, y));
			s.y_texts.push((text, left - 4.0 * unit, y));
		}
		s.axes.push((left - if long { 3.0 } else { 1.5 } * unit, y, left, y));
	}
}

/// A distribution curve of the page (Lists & Spreadsheet's Draw) with the values of its parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
	/// `FunctionSubType`: 14 normal, 15 t, 16 χ², 17 F.
	pub subtype: u32,
	/// The parameters in the command's order: μ and σ, df, or both dfs.
	pub params: Vec<f64>,
	/// The shaded regions' bounds.
	pub shade: Vec<[f64; 2]>,
	/// A test: its two lines stand at the top left and give the area.
	pub test: bool,
	/// `[xmin, xmax, ymin, ymax]`.
	pub window: [f64; 4],
	/// TI's label: `normPdf(x, 0, 1)`.
	pub label: String,
}

/// TI's vertical axis band beside a curve, in handheld pixels (run 8).
const BAND_CURVE: f64 = 60.0;

/// The density of curve `subtype` at `x`; none for parameters it does not take.
pub fn density(subtype: u32, params: &[f64], x: f64) -> Option<f64> {
	use nspire_cas::commands::distributions as d;
	Some(match (subtype, params) {
		(14, &[mu, sigma]) if sigma > 0.0 => d::norm_pdf(x, mu, sigma),
		(15, &[df]) if df > 0.0 => d::t_pdf(x, df),
		(16, &[df]) if df > 0.0 => d::chi2_pdf(x, df),
		(17, &[a, b]) if a > 0.0 && b > 0.0 => d::f_pdf(x, a, b),
		_ => return None,
	})
}

/// The area under curve `subtype` from `a` to `b`.
fn area(subtype: u32, params: &[f64], [a, b]: [f64; 2]) -> Option<f64> {
	use nspire_cas::commands::distributions as d;
	density(subtype, params, 0.0)?;
	// As the commands: a file can hold 1E300 degrees of freedom, and the area would take minutes.
	let freedom = match (subtype, params) {
		(15, &[df]) => df + 1.0,
		(16, &[df]) => df,
		(17, &[x, y]) => x + y,
		_ => 0.0,
	};
	d::check_freedom(freedom).ok()?;
	Some(match (subtype, params) {
		(14, &[mu, sigma]) => d::norm_cdf(a, b, mu, sigma),
		(15, &[df]) => d::t_cdf(a, b, df),
		(16, &[df]) => d::chi2_cdf(a, b, df),
		(17, &[x, y]) => d::f_cdf(a, b, x, y),
		_ => return None,
	})
}

/// TI's window for a new curve: μ ± 3.5σ for the normal, −5 to 5 for t, 0 to the mode and 6σ for χ² and F, up to 1.2
/// times the curve's top. With degrees of freedom that give no mode or no σ, χ² ends at 12 and F at 10.
pub fn curve_window(subtype: u32, params: &[f64]) -> Option<[f64; 4]> {
	let top = |mode: f64| Some(1.2 * density(subtype, params, mode)?);
	let [lo, hi, top] = match (subtype, params) {
		(14, &[mu, sigma]) => [mu - 3.5 * sigma, mu + 3.5 * sigma, top(mu)?],
		(15, _) => [-5.0, 5.0, top(0.0)?],
		(16, &[df]) if df > 2.0 => [0.0, df - 2.0 + 6.0 * (2.0 * df).sqrt(), top(df - 2.0)?],
		// The curve starts at 0.5 with 2 degrees; with fewer it has no top.
		(16, &[df]) => [0.0, 12.0, if df < 2.0 { 1.2 } else { top(0.0)? }],
		(17, &[a, b]) if a > 2.0 => {
			let mode = (a - 2.0) / a * b / (b + 2.0);
			let variance = 2.0 * b * b * (a + b - 2.0) / (a * (b - 2.0).powi(2) * (b - 4.0));
			let end = if b > 4.0 { mode + 6.0 * variance.sqrt() } else { 10.0 };
			[0.0, end, top(mode)?]
		}
		(17, _) => [0.0, 10.0, 1.0],
		_ => return None,
	};
	density(subtype, params, 0.0)?;
	(hi > lo && top > 0.0 && top.is_finite()).then_some([lo, hi, 0.0, top])
}

/// A value of the problem as a number (`2`, `0.5`, `-∞`).
pub fn number(text: &str) -> Option<f64> {
	match text.trim().replace('−', "-").as_str() {
		"∞" => return Some(f64::INFINITY),
		"-∞" => return Some(f64::NEG_INFINITY),
		_ => {}
	}
	match approximate(text, AngleMode::Radian)? {
		Value::Number(n) => Some(n.to_f64()),
		_ => None,
	}
}

/// The page's distribution curve, its parameters read from the problem's variables (`zzz_p3`); a bound whose
/// variable is gone stays where TI stored it.
pub fn curve(page: &DataStats, vars: &[Variable]) -> Option<Curve> {
	let c = page.plots.first()?.curves.first()?;
	let held = |name: &str| vars.iter().find(|v| nspire_doc::sym::same_name(&v.name, name));
	if c.is_test() {
		// An argument left out stays empty; one whose variable is gone is no value.
		let text = |p: &String| match p.is_empty() {
			true => Some(String::new()),
			false => held(p).map(|v| v.value.clone()),
		};
		let args = c.params.iter().map(text).collect::<Option<Vec<_>>>()?;
		let t = super::testcurve::test(c.subtype, &args)?;
		return Some(Curve {
			subtype: t.curve,
			params: t.params,
			shade: t.shade,
			test: true,
			window: match (page.range(true), page.range(false)) {
				(Some([a, b]), Some([c, d])) => [a, b, c, d],
				_ => t.window,
			},
			label: t.label,
		});
	}
	let value = |name: &str| held(name).and_then(|v| number(&v.value));
	let params = c.params.iter().map(|p| value(p)).collect::<Option<Vec<f64>>>()?;
	let shade = c
		.shade
		.as_ref()
		.map(|(names, edges)| [0, 1].map(|i| value(&names[i]).unwrap_or(edges[i])));
	let window = match (page.range(true), page.range(false)) {
		(Some([a, b]), Some([c, d])) => [a, b, c, d],
		_ => curve_window(c.subtype, &params)?,
	};
	Some(Curve {
		subtype: c.subtype,
		params,
		shade: shade.into_iter().collect(),
		test: false,
		window,
		label: c.label.clone(),
	})
}

/// TI's `Area:` text: six significant digits without the 0 before the point (`Area: .539788`, run 8).
pub fn area_text(v: f64) -> String {
	let s = significant(v);
	format!("Area: {}", s.strip_prefix("0.").map_or(s.clone(), |r| format!(".{r}")))
}

/// A curve's page for an area of `width` x `height` pixels: the axes of its window, the density drawn thick, the
/// shaded region in grey with its area, and the label where TI first places it.
pub fn curve_layout(c: &Curve, width: f64, height: f64, unit: f64) -> Scene {
	let left = BAND_CURVE * unit;
	let bottom = height - BAND_X * unit;
	// A z test's axis reads z, a normal density's x.
	let caption = match (c.test, c.subtype) {
		(true, 14) => Some("z".to_owned()),
		_ => StatCurve::names(c.subtype).map(|n| to_unicode(n.4)),
	};
	let mut s = Scene {
		unit,
		x_caption: caption,
		y_caption: Some("Density".into()),
		..Scene::default()
	};
	s.bands.push((0.0, 0.0, left, bottom));
	s.bands.push((0.0, bottom, width, height - bottom));
	let [lo, hi, vlo, vhi] = c.window;
	if !(hi > lo && vhi > vlo && width > left && bottom > 0.0) {
		return s;
	}
	horizontal_axis(&mut s, [lo, hi], left, width, bottom, unit, None);
	vertical_axis(&mut s, [vlo, vhi], left, width, [0.0, bottom], unit, None);
	let px = |x: f64| left + (x - lo) / (hi - lo) * (width - left);
	let py = |y: f64| (bottom - (y - vlo) / (vhi - vlo) * bottom).clamp(0.0, bottom);
	let at = |x: f64| {
		density(c.subtype, &c.params, x)
			.filter(|y| !y.is_nan())
			.map(|y| (px(x), py(y)))
	};
	// A point a pixel.
	let steps = ((width - left).ceil() as usize).max(1);
	let xs = |a: f64, b: f64| (0..=steps).map(move |i| a + (b - a) * i as f64 / steps as f64);
	let points: Vec<(f64, f64)> = xs(lo, hi).filter_map(at).collect();
	s.fits
		.extend(points.windows(2).map(|p| (p[0].0, p[0].1, p[1].0, p[1].1)));
	for &bounds in &c.shade {
		let [a, b] = bounds;
		let (a, b) = (a.max(lo), b.min(hi));
		if a < b {
			let mut region = vec![(px(a), bottom)];
			region.extend(xs(a, b).filter_map(at));
			region.push((px(b), bottom));
			// The bounds as lines down to the axis, as TI draws them.
			for (x, y) in [region[1], region[region.len() - 2]] {
				s.lines.push((x, y, x, bottom));
			}
			// The area between the bounds, also where they lie outside the window; TI starts it on the curve
			// over the region's middle.
			let mid = (a + b) / 2.0;
			if !c.test
				&& let (Some(v), Some((x, y))) = (area(c.subtype, &c.params, bounds), at(mid))
			{
				s.anchored.push((area_text(v), x, y, 0.0, 0.0));
			}
			s.areas.push(region);
		}
	}
	let place = if c.test {
		(left + 4.0 * unit, 0.0)
	} else {
		(width * 189.0 / PAGE.0, height * 97.0 / PAGE.1)
	};
	s.anchored.push((to_unicode(&c.label), place.0, place.1, 0.0, 0.0));
	s
}

/// Puts `text` along bar `i`: over it or, without the room, inside its top.
fn bar_label(s: &mut Scene, i: usize, text: String, unit: f64) {
	let (x, top, w, ..) = s.rects[i];
	let gap = 2.0 * unit;
	let (y, above) = if top < label_width(&text) * unit + 2.0 * gap {
		(top + gap, 0.0)
	} else {
		(top - gap, 1.0)
	};
	s.turned.push((text, x + w / 2.0, y, above));
}

/// A dot chart or bar chart of `x` split by a second list (run 9): each category's slot holds a bar or a stack per
/// split value, in that value's colour, with a legend in the plot's top left corner.
fn split_chart(
	mut s: Scene,
	[x, by]: [&Column; 2],
	order: &[usize],
	spec: &PlotSpec,
	labels: bool,
	[left, bottom, width, unit]: [f64; 4],
) -> Scene {
	let (names, parts, cells) = (x.categories(), by.categories(), cells(x, by));
	let colours = by.category_colours(&parts);
	let bars = spec.kind == PlotKind::BarChart;
	let highest = cells.values().map(Vec::len).max().unwrap_or(1).max(1) as f64;
	let slot = (width - left) / order.len().max(1) as f64;
	// The room left free beside a category's bars or stacks, fit to TI's pages.
	let margin = if bars { 0.14 } else { 0.066 } * slot;
	let part = (slot - 2.0 * margin) / parts.len().max(1) as f64;
	let [lo, hi] = spec.y_range.unwrap_or([0.0, 1.1 * highest]);
	s.axes.push((left, bottom + 0.5, width, bottom + 0.5));
	if bars {
		s.y_caption = Some("Frequency".into());
		let scale = Some(HistogramScale::Frequency);
		vertical_axis(&mut s, [lo, hi], left, width, [0.0, bottom], unit, scale);
		s.frame = Some([0.0, 1.0, lo, hi, left, width, bottom]);
	}
	let r = s.radius.min((bottom - 4.0 * unit) / (2.0 * highest)).max(unit);
	s.radius = r;
	let rows = ((bottom / unit / LEGEND_ROW) as usize)
		.saturating_sub(1)
		.min(parts.len());
	let widest = parts
		.iter()
		.chain([&by.name])
		.map(|t| label_width(t))
		.fold(0.0, f64::max);
	let area = [(26.0 + widest) * unit, LEGEND_ROW * unit * (rows + 1) as f64];
	s.slot = Some(slot);
	for (i, &c) in order.iter().enumerate() {
		let from = left + slot * i as f64;
		if slot >= 8.0 * unit {
			s.texts.push((names[c].clone(), from + slot / 2.0, bottom + 3.0 * unit));
		}
		let here = || {
			cells
				.range((c, 0)..(c + 1, 0))
				.map(|(&(_, p), rows)| (p, rows.as_slice()))
		};
		let all = here().map(|(_, rows)| rows.len()).sum::<usize>().max(1);
		// A pair without a case shows its place on the axis where that is a pixel wide.
		let shown: Vec<(usize, &[usize])> = if part >= 1.0 {
			let rows = |p| cells.get(&(c, p)).map_or(&[][..], Vec::as_slice);
			(0..parts.len()).map(|p| (p, rows(p))).collect()
		} else {
			here().collect()
		};
		for (p, rows) in shown {
			let n = rows.len();
			let colour = colours[p];
			let at = from + margin + part * p as f64;
			if bars {
				let top = bottom - n as f64 / (hi - lo) * bottom;
				s.rects.push((at, top, part, bottom - top, colour));
				s.cases.bars.push(rows.to_vec());
				if labels && part >= LABEL_ROOM * unit {
					let percent = 100.0 * n as f64 / all as f64;
					let bar = s.rects.len() - 1;
					bar_label(&mut s, bar, format!("({n}/{all}) {percent:.1}%"), unit);
					// The legend covers the labels under it.
					s.turned.pop_if(|t| t.1 < left + area[0] && t.2 < area[1]);
				}
				continue;
			}
			s.feet.push(([at, bottom - 0.5, at + part, bottom - 0.5], colour));
			let y = |level: usize| bottom - r - unit - level as f64 * 2.0 * r;
			for (level, &row) in rows.iter().enumerate().take_while(|&(l, _)| y(l) > -r) {
				s.dots.push((at + part / 2.0, y(level), colour));
				s.cases.dots.push(row);
				s.shapes.push(p);
			}
		}
	}
	let row = LEGEND_ROW * unit;
	let line = |i: usize| row * (i as f64 + 0.5);
	s.x_caption = Some(format!("{} / {}", x.name, by.name));
	s.anchored.push((by.name.clone(), left + 4.0 * unit, line(0), 0.0, 0.5));
	for (p, name) in parts.into_iter().take(rows).enumerate() {
		s.anchored.push((name, left + 22.0 * unit, line(p + 1), 0.0, 0.5));
	}
	s.legend = Some(Legend {
		area: [left, 0.0, area[0], area[1]],
		radius: RADIUS * unit,
		symbols: (0..rows)
			.map(|p| {
				let shape = if bars { 1 } else { p };
				(left + 10.0 * unit, line(p + 1), colours[p], shape)
			})
			.collect(),
	});
	s
}

/// Bars and slices narrower than this many handheld pixels show no label: it would cover its neighbours.
const LABEL_ROOM: f64 = 4.0;

/// The height of a legend's row, in handheld pixels.
const LEGEND_ROW: f64 = 21.0;

/// The box that names the values of a split; its texts are among the scene's `anchored` ones.
#[derive(Debug, Clone, PartialEq)]
pub struct Legend {
	/// Left, top, width and height.
	pub area: [f64; 4],
	/// The symbol of each value: its centre, colour and shape.
	pub symbols: Vec<(f64, f64, u32, usize)>,
	/// Half the size of a symbol.
	pub radius: f64,
}

/// What a page says of lists that have no value **[TI]**.
const NO_NUMBERS: &str = "No numeric data";

/// What a pie and a histogram of sums say when a sum is below zero **[TI]**.
const INVALID_SUMS: &str = "Invalid Summary Plot data";

/// What the shares of `counts` are parts of: their total, sums below zero too **[TI]**.
fn whole_of(counts: &[f64]) -> f64 {
	let all: f64 = counts.iter().sum();
	if all == 0.0 { 1.0 } else { all }
}

/// `58.8%`, the share `n` has of `all`.
fn share(n: f64, all: f64) -> String {
	format!("{:.1}%", 100.0 * n / all).replace('-', "\u{2212}")
}

/// Show All Labels (run 9): `3 (30.0%)` along each bar, over it or, without the room, inside its top; `30.0%` inside
/// each slice, upright in a narrow one at the top or bottom.
fn count_labels(s: &mut Scene, x: &Column, sums: Option<&Column>, order: &[usize], unit: f64) {
	let (_, counts) = x.tally(sums);
	let total = whole_of(&counts);
	let label = |slot: usize| {
		let n = order.get(slot).map_or(0.0, |&i| counts[i]);
		(nspire_plot::number(n, 6), share(n, total))
	};
	for slot in 0..s.rects.len() {
		if s.rects[slot].2 < LABEL_ROOM * unit {
			break;
		}
		let (n, percent) = label(slot);
		bar_label(s, slot, format!("{n} ({percent})"), unit);
	}
	for (slot, &(cx, cy, r, a0, a1, _)) in s.wedges.iter().enumerate() {
		let (_, percent) = label(slot);
		let a = (a0 + a1) / 2.0;
		let (x, y) = (cx + 0.65 * r * a.cos(), cy + 0.65 * r * a.sin());
		let room = 1.3 * r * ((a1 - a0) / 2.0).min(std::f64::consts::FRAC_PI_2).sin();
		if room < LABEL_ROOM * unit {
			continue;
		}
		if room < label_width(&percent) * unit && a.cos().abs() < 0.3 {
			s.turned.push((percent, x, y, 0.5));
		} else {
			s.anchored.push((percent, x, y, 0.5, 0.5));
		}
	}
}

/// The bars of the page's histogram of `list`, each where `place` puts one of that height, or in the plot's `middle`
/// TI's reason why there are none. Whether they are drawn.
fn histogram_bars(
	s: &mut Scene,
	columns: &[Column],
	page: &DataStats,
	list: &Column,
	middle: (f64, f64),
	place: impl Fn(&histogram::Bin, f64) -> [f64; 4],
) -> bool {
	let sums = summary(columns, page).is_some();
	let bars = match histogram::of_page(columns, page, list) {
		Ok(bars) if !sums || bars.iter().all(|b| b.cases >= 0.0) => bars,
		refused => {
			let why = refused.err().unwrap_or(INVALID_SUMS);
			s.anchored.push((why.into(), middle.0, middle.1, 0.5, 0.5));
			return false;
		}
	};
	let total = histogram::total(&bars);
	for b in bars.iter().filter(|b| b.cases != 0.0) {
		let [x, y, w, h] = place(b, histogram::height(page.scale(), b, total));
		s.rects.push((x, y, w, h, list.colour()));
		let inside = |it: &Item| matches!(it, Item::Num(v) if (b.lo..b.hi).contains(v));
		let rows = list.items.iter().enumerate().filter(|c| inside(c.1));
		s.cases.bars.push(rows.map(|c| c.0).collect());
	}
	true
}

/// A string list on x (run 4): a dot chart stacks a dot per case over its category, a bar chart draws the counts,
/// a pie chart their shares. Categories in TI's order and colours, each in an equal slot across the plot.
#[allow(clippy::too_many_arguments)]
fn chart(
	mut s: Scene,
	x: &Column,
	sums: Option<&Column>,
	order: &[usize],
	spec: &PlotSpec,
	left: f64,
	bottom: f64,
	width: f64,
	unit: f64,
) -> Scene {
	let (names, counts) = x.tally(sums);
	let total = whole_of(&counts);
	let mut rows = vec![Vec::new(); names.len()];
	for i in 0..x.items.len() {
		if let Some(c) = x.text(i).and_then(|t| names.binary_search(&t).ok()) {
			rows[c].push(i);
		}
	}
	let rows: Vec<Vec<usize>> = order.iter().map(|&i| std::mem::take(&mut rows[i])).collect();
	let colours = x.category_colours(&names);
	let names: Vec<&String> = order.iter().map(|&i| &names[i]).collect();
	let counts: Vec<f64> = order.iter().map(|&i| counts[i]).collect();
	// A category keeps its colour wherever it is sorted to.
	let colour = |slot: usize| colours[order[slot]];
	if spec.kind == PlotKind::PieChart {
		let (cx, cy) = ((left + width) / 2.0, bottom / 2.0);
		// TI's radius: 0.35 of the plot's shorter side, in whole handheld pixels (phoenix.dll).
		let r = (0.35 * ((width - left) / unit).min(bottom / unit)).trunc() * unit;
		// Slices run clockwise from 3 o'clock; a name sits just outside the middle of its slice.
		let mut a = 0.0;
		for (i, &n) in counts.iter().enumerate() {
			let sweep = std::f64::consts::TAU * n.max(0.0) / total;
			s.wedges.push((cx, cy, r, a, a + sweep, colour(i)));
			let (c, sn) = ((a + sweep / 2.0).cos(), (a + sweep / 2.0).sin());
			// names of slices thinner than a line of text are left out (TI's rule is not observed).
			if sweep * r >= 8.0 * unit {
				let d = r + 6.0 * unit;
				s.anchored.push((
					names[i].to_string(),
					cx + d * c,
					cy + d * sn,
					(1.0 - c) / 2.0,
					(1.0 - sn) / 2.0,
				));
			}
			a += sweep;
		}
		s.cases.slices = rows;
		return s;
	}
	let slot = (width - left) / names.len().max(1) as f64;
	let mid = |i: usize| left + slot * (i as f64 + 0.5);
	s.axes.push((left, bottom + 0.5, width, bottom + 0.5));
	if slot >= 8.0 * unit {
		s.slot = Some(slot);
		for (i, name) in names.iter().enumerate() {
			s.texts.push((name.to_string(), mid(i), bottom + 3.0 * unit));
		}
	}
	if spec.kind == PlotKind::BarChart {
		let Some([lo, hi]) = spec.y_range else {
			return s;
		};
		let scale = sums.is_none().then_some(HistogramScale::Frequency);
		s.y_caption = Some(sums.map_or("Frequency".into(), |l| l.name.clone()));
		vertical_axis(&mut s, [lo, hi], left, width, [0.0, bottom], unit, scale);
		s.frame = Some([0.0, 1.0, lo, hi, left, width, bottom]);
		// 0.8 of the slot, at most 200 handheld px, fits TI's bars for 7 categories and for 1.
		let w = (0.8 * slot).min(200.0 * unit);
		let py = |v: f64| bottom - (v - lo) / (hi - lo) * bottom;
		for (i, &n) in counts.iter().enumerate() {
			let (top, foot) = (py(n.max(0.0)), py(n.min(0.0)));
			s.rects.push((mid(i) - w / 2.0, top, w, foot - top, colour(i)));
		}
		s.cases.bars = rows;
		return s;
	}
	// The dot chart: dots shrink so the highest stack fits; a stack stops at the top of the plot.
	let highest = counts.iter().copied().fold(1.0, f64::max);
	let r = s.radius.min((bottom - 4.0 * unit) / (2.0 * highest)).max(unit);
	s.radius = r;
	for (i, rows) in rows.into_iter().enumerate() {
		let y = |level: usize| bottom - r - unit - level as f64 * 2.0 * r;
		for (level, row) in rows.into_iter().enumerate().take_while(|&(l, _)| y(l) > -r) {
			s.dots.push((mid(i), y(level), colour(i)));
			s.cases.dots.push(row);
		}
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

	/// Exact values (`√(2)`, `π/6`, `sin(1)`), as the Calculator stores them, are numbers for a plot.
	#[test]
	fn exact_lists_follow_the_angle() {
		use std::f64::consts::{FRAC_PI_6, PI, SQRT_2};
		let vars = [
			Variable::new("angle", VarKind::List, "{0,π/6,π}"),
			Variable::new("mixed", VarKind::List, "{√(2),\"a\",_}"),
			Variable::new("root", VarKind::List, "{1,√(2),1/4}"),
			Variable::new("sine", VarKind::List, "{sin(30),0}"),
		];
		let numbers =
			|angle| -> Vec<Vec<f64>> { columns_in(&vars, angle).iter().map(|c| c.numbers().collect()).collect() };
		let near = |got: &[f64], want: &[f64]| {
			got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-12)
		};
		let all = numbers(AngleMode::Degree);
		assert_eq!(all.len(), 4);
		assert!(near(&all[0], &[0.0, FRAC_PI_6, PI]), "{all:?}");
		assert!(near(&all[1], &[SQRT_2]), "{all:?}");
		assert!(near(&all[2], &[1.0, SQRT_2, 0.25]), "{all:?}");
		assert!(near(&all[3], &[0.5, 0.0]), "{all:?}");
		assert!(near(&numbers(AngleMode::Radian)[3], &[-0.98803162409286, 0.0]));
		assert_eq!(number("√(2)/2").map(|v| (v * 1e6).round()), Some(707_107.0));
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

	/// A press takes the nearest point within 6 px; its new value keeps the digits one pixel can place.
	#[test]
	fn points_are_taken_and_placed_to_a_pixel() {
		let col = |name: &str, v: &[f64]| Column {
			name: name.into(),
			items: v.iter().map(|&n| Item::Num(n)).collect(),
			..Column::default()
		};
		let (xs, ys) = (col("xs", &[1.0, 5.0, 5.2]), col("ys", &[1.0, 5.0, 9.0]));
		let s = Scene {
			frame: Some([0.0, 10.0, 0.0, 10.0, 0.0, 100.0, 100.0]),
			..Scene::default()
		};
		assert_eq!(point_at(&s, &xs, &ys, 52.0, 49.0), Some(1));
		assert_eq!(point_at(&s, &xs, &ys, 80.0, 80.0), None);
		assert_eq!(point_at(&Scene::default(), &xs, &ys, 50.0, 50.0), None);
		assert_eq!(dragged_value(6.2349, 0.05), "6.23");
		assert_eq!(dragged_value(7.0004, 0.05), "7");
		assert_eq!(dragged_value(-0.001, 0.05), "0");
		assert_eq!(dragged_value(-123.4, 2.0), "-123");
		// The bin dialog shows TI's minus and reads it back.
		assert_eq!(number(&nspire_doc::apps::ti_number(-0.5)), Some(-0.5));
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
		assert_eq!(
			spec(&cols, Some("zcat"), None, PlotKind::Case).map(|s| s.kind),
			Some(PlotKind::DotChart)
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
			let both = spec(&cols, Some("a1"), Some("b1"), kind).map(|s| s.kind);
			assert_eq!(both, Some(PlotKind::Scatter), "{kind:?}");
		}
		// Without y, or with a string list on y, a scatter plot falls back to a dot plot.
		let one = spec(&cols, Some("a1"), None, PlotKind::Scatter).map(|s| s.kind);
		let split = spec(&cols, Some("a1"), Some("c"), PlotKind::XyLine).map(|s| s.kind);
		assert_eq!((one, split), (Some(PlotKind::Dot), Some(PlotKind::Dot)));
	}

	/// Each axis of numbers has a line at 0 inside its range; one that starts at 0, as the cases do, has none.
	#[test]
	fn zero_has_a_line() {
		let cols = columns(&[
			Variable::new("a1", VarKind::List, "{\u{2212}2,0,3}"),
			Variable::new("b1", VarKind::List, "{1,2,3}"),
		]);
		let zeros = |x: &str, y: Option<&str>, kind: PlotKind| {
			let page = DataStats {
				x: Some(x.into()),
				y: y.map(str::to_owned),
				plots: vec![nspire_doc::apps::Plot {
					plot_type: Some(kind.galileo()),
					..Default::default()
				}],
				nominal: [false; 2],
				split: None,
				attributes: Vec::new(),
				axes: Vec::new(),
				images: Vec::new(),
			};
			let s = layout(&cols, Some(&page), &[], None, 318.0, 212.0);
			s.zeros.iter().map(|l| (l.0 == l.2, l.1 == l.3)).collect::<Vec<_>>()
		};
		let (across, up) = ((false, true), (true, false));
		assert_eq!(zeros("b1", Some("a1"), PlotKind::Scatter), [across]);
		assert_eq!(zeros("a1", Some("a1"), PlotKind::Scatter), [up, across]);
		assert_eq!(zeros("a1", None, PlotKind::Dot), [up]);
		assert_eq!(zeros("a1", None, PlotKind::Histogram), [up]);
		assert_eq!(zeros("b1", None, PlotKind::NormalProbability), [across]);
		assert!(zeros("b1", None, PlotKind::Histogram).is_empty());
	}

	/// TI draws the axes of the page's window for lists without a value, and says that there is none.
	#[test]
	fn empty_lists_keep_the_axes() {
		let cols = columns(&[
			Variable::new("run1.x", VarKind::List, "{}"),
			Variable::new("run1.y", VarKind::List, "{}"),
		]);
		let axis = |orientation: &str, range| nspire_doc::apps::Axis {
			orientation: orientation.into(),
			range,
		};
		let shown = |range: Option<[f64; 2]>| {
			let page = DataStats {
				x: Some("run1.x".into()),
				y: Some("run1.y".into()),
				plots: Vec::new(),
				nominal: [false; 2],
				split: None,
				attributes: Vec::new(),
				axes: vec![axis("horizontal", range), axis("vertical", range)],
				images: Vec::new(),
			};
			let s = layout(&cols, Some(&page), &[], None, 318.0, 212.0);
			let said: Vec<String> = s.anchored.iter().map(|t| t.0.clone()).collect();
			(said, s.axes.len(), s.dots.len())
		};
		let (said, lines, points) = shown(Some([0.0, 5.0]));
		assert_eq!((said, points), (vec![NO_NUMBERS.to_owned()], 0));
		assert!(lines > shown(None).1, "ticks on both axes");
		assert_eq!(shown(None).0, [NO_NUMBERS]);
	}

	/// A page just opened shows the label of what was added last, thin; a selected line takes its place.
	#[test]
	fn the_newest_keeps_its_label() {
		let cols = columns(&[Variable::new("a1", VarKind::List, "{1,2,2,3,3,3,4,5,10}")]);
		let mut page = DataStats {
			x: Some("a1".into()),
			y: None,
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(PlotKind::Histogram.galileo()),
				bins: Some([1.0, 1.0, 0.0]),
				normal_pdf: Some(String::new()),
				..Default::default()
			}],
			nominal: [false; 2],
			split: None,
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let items = ["v1", "v2"].map(|n| Overlay {
			name: n.into(),
			label: format!("{n}:=3."),
			draw: Drawn::Value(3.0),
		});
		let labels = |page: &DataStats, selected: Option<Selected>| {
			let mut s = layout(&cols, Some(page), &[], selected.as_ref(), 318.0, 212.0);
			overlay(&mut s, &items, Some(page), selected.as_ref(), 318.0);
			assert_eq!(s.fits.is_empty(), selected.is_none());
			s.anchored.into_iter().map(|a| a.0).collect::<Vec<_>>()
		};
		page.plots[0].newest = Some(Coloured::Plotted("V2".into()));
		assert_eq!(labels(&page, None), ["v2:=3."]);
		assert_eq!(labels(&page, Some(Selected::Plotted("v1".into()))), ["v1:=3."]);
		// TI's page with a value and a function has both labels.
		page.plots[0].newest = Some(Coloured::NormalPdf);
		let label = labels(&page, None);
		assert!(
			label.len() == 2 && label[0].contains("normPdf") && label[1] == "v2:=3.",
			"{label:?}"
		);
	}

	/// Lists of different lengths pair case by case; a void on either side leaves the case out.
	#[test]
	fn scatter_pairs_cases() {
		let cols = columns(&[
			Variable::new("u", VarKind::List, "{1,2,_,4,5}"),
			Variable::new("v", VarKind::List, "{10,20,30,_}"),
		]);
		let page = |plot_type: u32| DataStats {
			nominal: [false; 2],
			split: None,
			x: Some("u".into()),
			y: Some("v".into()),
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(plot_type),
				..nspire_doc::apps::Plot::default()
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let s = spec(&cols, Some("u"), Some("v"), PlotKind::Scatter).expect("scatter");
		assert_eq!(
			s.x_range.map(|r| r.map(|v| (v * 10.0).round() / 10.0)),
			Some([0.9, 2.1])
		);
		let scatter = layout(&cols, Some(&page(0)), &[], None, 636.0, 424.0);
		assert_eq!(scatter.dots.len(), 2);
		assert_eq!(scatter.y_caption.as_deref(), Some("v"));
		assert!(!scatter.y_texts.is_empty(), "the vertical axis has a scale");
		let mut line = page(0);
		line.plots[0].lines = true;
		let joined = layout(&cols, Some(&line), &[], None, 636.0, 424.0);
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
				..Column::default()
			},
			Column {
				name: "cat".into(),
				items: (0..n).map(|i| Item::Cat(format!("c{}", i % 2500))).collect(),
				..Column::default()
			},
		];
		let page = |x: Option<&str>, y: Option<&str>, plot_type: u32| DataStats {
			nominal: [false; 2],
			split: None,
			x: x.map(Into::into),
			y: y.map(Into::into),
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(plot_type),
				..nspire_doc::apps::Plot::default()
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let start = nspire_test::CpuInstant::now();
		let case = layout(&cols, Some(&page(None, None, 5)), &[], None, 636.0, 424.0);
		assert_eq!((case.dots.len(), case.notes.len()), (n as usize, 0));
		let split = layout(&cols, Some(&page(Some("big"), Some("cat"), 1)), &[], None, 636.0, 424.0);
		assert_eq!(
			(split.dots.len(), split.rows.len()),
			(n as usize, 0),
			"rows too thin for names"
		);
		let boxes = layout(&cols, Some(&page(Some("big"), Some("cat"), 3)), &[], None, 636.0, 424.0);
		assert_eq!(boxes.rects.len(), 2500);
		let dots = layout(&cols, Some(&page(Some("cat"), None, 7)), &[], None, 636.0, 424.0);
		assert_eq!((dots.dots.len(), dots.texts.len()), (n as usize, 0));
		let bars = layout(&cols, Some(&page(Some("cat"), None, 8)), &[], None, 636.0, 424.0);
		assert_eq!((bars.rects.len(), bars.texts.len()), (2500, 0));
		let pie = layout(&cols, Some(&page(Some("cat"), None, 9)), &[], None, 636.0, 424.0);
		assert_eq!((pie.wedges.len(), pie.anchored.len()), (2500, 0));
		// 99 movable lines with residual squares over 50,000 cases draw at most MAX_SQUARES.
		let mut scatter = page(Some("big"), Some("big"), 0);
		scatter.plots[0].movables = (1..=99)
			.map(|i| Movable {
				name: format!("m{i}"),
				m: 0.5,
				b: f64::from(i),
				squares: Some(0.0),
				..Movable::default()
			})
			.collect();
		let squares = layout(&cols, Some(&scatter), &[], None, 636.0, 424.0).squares;
		assert!((1..=MAX_SQUARES).contains(&squares.len()), "{}", squares.len());
		assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
	}

	/// Run 4: a string list of 7 categories (d b a d c b d e f g) on x. Categories sort, each takes an equal slot
	/// and its colour; the bar chart's axis reaches 1.1 times the highest count; the pie's radius is 0.35 of the
	/// plot's height, its slices run clockwise from 3 o'clock.
	/// Run 3: a1 and b1, its scatter window, Add Movable Line and Show Linear (mx+b).
	#[test]
	fn analyses_are_tis() {
		let cols = columns(&[
			Variable::new("a1", VarKind::List, "{1,2,2,3,3,3,4,5,10}"),
			Variable::new("b1", VarKind::List, "{2,4,4,6,8,9,12,13,15}"),
		]);
		let s = spec(&cols, Some("a1"), Some("b1"), PlotKind::Scatter).expect("scatter");
		let [m, b] = movable_line(s.x_range.expect("x"), s.y_range.expect("y"));
		assert_eq!(
			nspire_doc::apps::line_text(m, b, 11, " "),
			"1.8055555556*x -1.4305555556"
		);
		// A line that misses the window is not drawn; a flat one inside it spans it.
		assert_eq!(clip(0.0, 20.0, [0.0, 1.0], [0.0, 1.0]), None);
		assert_eq!(clip(0.0, 0.5, [0.0, 1.0], [0.0, 1.0]), Some([0.0, 0.5, 1.0, 0.5]));
		assert_eq!(clip(2.0, 0.0, [0.0, 1.0], [0.0, 1.0]), Some([0.0, 0.0, 0.5, 1.0]));
	}

	/// A list on y alone: the charts of names lie with the first name on top, and the axes of a normal probability plot
	/// change places.
	#[test]
	fn a_list_on_y_alone_lies() {
		let vars = [
			Variable::new("c1", VarKind::List, "{\"a\",\"b\",\"a\",\"c\"}"),
			Variable::new("n1", VarKind::List, "{1,2,3}"),
		];
		let cols = columns(&vars);
		let page = |y: &str, kind: PlotKind| DataStats {
			x: None,
			y: Some(y.into()),
			nominal: [false, y == "c1"],
			split: None,
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(kind.galileo()),
				..Default::default()
			}],
		};
		let draw = |page: &DataStats| layout(&cols, Some(page), &[], None, 318.0, 212.0);

		let bars = draw(&page("c1", PlotKind::BarChart));
		let names: Vec<_> = bars.rows.iter().map(|r| r.0.as_str()).collect();
		assert_eq!(names, ["a", "b", "c"]);
		assert!(bars.rows.is_sorted_by(|a, b| a.2 < b.2));
		let (left, top, width, _, _) = bars.rects[0];
		assert!(bars.rects[1].1 > top && (bars.rects[1].2 * 2.0 - width).abs() < 1e-9);
		assert!(bars.rects.iter().all(|r| (r.0 - left).abs() < 1e-9));
		assert_eq!(bars.x_caption.as_deref(), Some("Frequency"));
		assert_eq!(bars.frame.map(|f| [f[0], f[1]]), Some([0.0, 2.2]));

		let dots = draw(&page("c1", PlotKind::DotChart)).dots;
		assert!(dots[0].1 == dots[1].1 && dots[0].0 < dots[1].0 && dots[2].1 > dots[0].1);
		let mut split = page("c1", PlotKind::BarChart);
		split.split = Some("c1".into());
		assert!(draw(&split).legend.is_some());
		assert!(draw(&page("c1", PlotKind::PieChart)).rects.is_empty());

		let normal = draw(&page("n1", PlotKind::NormalProbability));
		assert_eq!(normal.x_caption.as_deref(), Some(EXPECTED_Z));
		assert!(normal.dots.is_sorted_by(|a, b| a.0 < b.0 && a.1 > b.1));
		assert!(
			normal.anchored.iter().any(|t| t.0 == "y = 1\u{B7}x+2"),
			"{:?}",
			normal.anchored
		);
		// The middle case stands at z = 0 on the fitted line.
		let (x0, y0, x1, y1) = normal.fits[0];
		let on_line = y0 + (normal.dots[1].0 - x0) / (x1 - x0) * (y1 - y0);
		assert!((on_line - normal.dots[1].1).abs() < 1e-9);
	}

	/// Lists, categories and lines are drawn in the colours that the page stores.
	#[test]
	fn plots_have_the_stored_colours() {
		let mut page = DataStats {
			x: Some("c1".into()),
			y: None,
			nominal: [true, false],
			split: None,
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(PlotKind::BarChart.galileo()),
				list_colours: vec![
					("C1".into(), vec![("b".into(), 0x12_3456)]),
					("n1".into(), vec![(String::new(), 7)]),
				],
				movables: vec![Movable {
					name: "m1".into(),
					m: 2.0,
					vertical: true,
					..Movable::default()
				}],
				colours: vec![(Coloured::Line("m1".into()), 0xFE_0000)],
				..Default::default()
			}],
		};
		let vars = [
			Variable::new("c1", VarKind::List, "{\"a\",\"b\",\"a\"}"),
			Variable::new("n1", VarKind::List, "{1,2,3}"),
		];
		let cols = as_read(columns(&vars), &page);
		let bars = layout(&cols, Some(&page), &[], None, 318.0, 212.0);
		assert_eq!(
			bars.rects.iter().map(|r| r.4).collect::<Vec<_>>(),
			[CATEGORY_COLOURS[0], 0x12_3456]
		);
		let of = |c: &str, n: Option<&str>| Some(Coloured::List(c.into(), n.map(str::to_owned)));
		assert_eq!(painted(&cols, &page, Some(1)), of("c1", Some("b")));
		assert_eq!(painted(&cols, &page, None), None);

		(page.x, page.nominal) = (Some("n1".into()), [false; 2]);
		page.plots[0].plot_type = Some(PlotKind::Dot.galileo());
		let mut dots = layout(&cols, Some(&page), &[], None, 318.0, 212.0);
		assert!(dots.dots.iter().all(|d| d.2 == 7));
		assert_eq!(painted(&cols, &page, None), of("n1", None));
		for (selected, thick) in [(None, false), (Some(Selected::Line("m1".into())), true)] {
			vertical_lines(&mut dots, &page, selected.as_ref(), 318.0, 1.0);
			assert_eq!(dots.tints.last(), Some(&(thick, 0..1, 0xFE_0000)));
		}
		// Two lists of numbers: the one on y has the colour.
		(page.x, page.y) = (Some("n2".into()), Some("n1".into()));
		page.plots[0].plot_type = Some(PlotKind::Scatter.galileo());
		let two = [vars[1].clone(), Variable::new("n2", VarKind::List, "{4,5,6}")];
		let cols = as_read(columns(&two), &page);
		let points = layout(&cols, Some(&page), &[], None, 318.0, 212.0).dots;
		assert!(points.len() == 3 && points.iter().all(|d| d.2 == 7));
		assert_eq!(painted(&cols, &page, None), of("n1", None));
		page.y = None;
		page.x = None;
		assert_eq!(painted(&cols, &page, Some(0)), None);
	}

	/// Run 6: page 1.3 (x3, y3 in 0.6..5.4 by 1.3..9.7). The middle of m2 moves it; its right end turns it about
	/// its left visible end (TI: −1.5x + 8.82118 became −1.25119x + 8.67189, both through x = 0.6).
	#[test]
	fn movable_lines_drag_as_tis() {
		let cols = columns(&[
			Variable::new("x3", VarKind::List, "{1,2,3,4,5}"),
			Variable::new("y3", VarKind::List, "{9,7,6,4,2}"),
		]);
		let spec = spec(&cols, Some("x3"), Some("y3"), PlotKind::Scatter).expect("scatter");
		let line = |name: &str, m, b, locked| Movable {
			name: name.into(),
			m,
			b,
			locked,
			..Movable::default()
		};
		let mut page = DataStats {
			nominal: [false; 2],
			split: None,
			x: Some("x3".into()),
			y: Some("y3".into()),
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(PlotKind::Scatter.code()),
				movables: vec![line("m1", 1.0, 2.0, false), line("m2", -1.5, 8.82118, false)],
				..nspire_doc::apps::Plot::default()
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		page.axes = vec![
			nspire_doc::apps::Axis {
				orientation: "horizontal".into(),
				range: spec.x_range,
			},
			nspire_doc::apps::Axis {
				orientation: "vertical".into(),
				range: spec.y_range,
			},
		];
		let selected = Selected::Line("m2".into());
		let s = layout(&cols, Some(&page), &[], Some(&selected), 636.0, 424.0);
		let window = [0.6, 5.4, 1.3, 9.7];
		// The selected line is thick with its label; the other thin without one.
		assert_eq!(
			(s.fits.len(), s.lines.iter().filter(|l| l.0 > 0.0).count() > 0),
			(1, true)
		);
		assert!(
			s.anchored.iter().any(|a| a.0 == "m2(x):=\u{2212}1.5\u{B7}x+8.82118"),
			"{:?}",
			s.anchored
		);
		let lines = &page.plots[0].movables;
		let [x0, y0, x1, y1] = segment(&s, &lines[1]).expect("visible");
		let at = |t: f64| (x0 + t * (x1 - x0), y0 + t * (y1 - y0));
		let (mx, my) = at(0.37);
		assert_eq!(grip(&s, lines, mx, my + 3.0), Some((1, Grip::Move)));
		assert_eq!(grip(&s, lines, mx, my + 40.0), None);
		let (ex, ey) = at(0.92);
		assert_eq!(grip(&s, lines, ex, ey), Some((1, Grip::Turn)));
		// A move keeps the slope; a turn keeps the left visible end.
		let from = world(&s, ex, ey).expect("world");
		let moved = dragged(&lines[1], Grip::Move, from, (from.0, from.1 + 0.5), window).expect("moved");
		assert!(
			(moved[0] + 1.5).abs() < 1e-12 && (moved[1] - 9.32118).abs() < 1e-9,
			"{moved:?}"
		);
		let turned = dragged(&lines[1], Grip::Turn, from, (from.0, from.1 + 0.5), window).expect("turned");
		let y_at = |l: [f64; 2], x: f64| l[0] * x + l[1];
		assert!(
			(y_at(turned, 0.6) - y_at([-1.5, 8.82118], 0.6)).abs() < 1e-9,
			"{turned:?}"
		);
		assert!(turned[0] > -1.5);
		// A locked line turns about the origin and keeps intercept 0.
		let locked = line("m3", 2.0, 0.0, true);
		assert_eq!(
			dragged(&locked, Grip::Turn, (1.0, 2.0), (2.0, 2.0), window),
			Some([1.0, 0.0])
		);
		assert_eq!(dragged(&locked, Grip::Turn, (1.0, 2.0), (0.0, 2.0), window), None);
		// With nothing selected every line is thin, without a label (runs 5 and 6: a page with one line, opened).
		let s = layout(&cols, Some(&page), &[], None, 636.0, 424.0);
		assert!(s.fits.is_empty() && s.anchored.is_empty(), "{:?}", s.anchored);
		// Run 6: Show Residual Squares on m2 after the turn: TI's sum, a square per point; above the falling line
		// the square lies right of the point, below it left.
		let (m, b) = (-1.251_190_150_478_795, 8.671_890_560_875_51);
		let sum = line_squares(&cols, "x3", "y3", m, b);
		assert_eq!(squares_text(sum), "Sum of squares = 4.63774");
		page.plots[0].movables[1] = Movable {
			squares: Some(sum),
			..line("m2", m, b, false)
		};
		let s = layout(&cols, Some(&page), &[], Some(&selected), 636.0, 424.0);
		assert_eq!(s.squares.len(), 5, "{:?}", s.squares);
		let dot = s.dots[0];
		assert!((s.squares[0].0 - dot.0).abs() < 1e-9 && (s.squares[0].1 - dot.1).abs() < 1e-9);
		let last = s.squares[4];
		assert!((last.0 + last.2 - s.dots[4].0).abs() < 1e-9, "{last:?}");
		assert!((s.squares[0].2 - s.squares[0].3).abs() < 1e-9);
		assert!(
			s.anchored
				.iter()
				.any(|a| a.0 == "m2(x):=\u{2212}1.25119\u{B7}x+8.67189\nSum of squares = 4.63774"),
			"{:?}",
			s.anchored
		);
		// Hostile values: a line far off the page draws only what lies on the plot; huge values give no NaN square.
		page.plots[0].movables[1] = Movable {
			squares: Some(0.0),
			..line("m2", 0.0, 1e300, false)
		};
		let s = layout(&cols, Some(&page), &[], Some(&selected), 636.0, 424.0);
		assert!(
			s.squares
				.iter()
				.all(|r| r.0.is_finite() && r.1 >= 0.0 && r.1 + r.3 <= 424.0)
		);
		assert!(line_squares(&cols, "x3", "y3", 0.0, 1e300).is_infinite());
		assert_eq!(line_squares(&cols, "x3", "nope", 1.0, 0.0), 0.0);
	}

	/// Run 5: each fit as TI's command stores it and TI's label shows it (a1, b1 of run 3).
	#[test]
	fn fits_are_tis_commands() {
		let mut cas = nspire_cas::GiacCas::with_program(None);
		let s = DisplaySettings::default();
		for entry in ["a1:={1,2,2,3,3,3,4,5,10}", "b1:={2,4,4,6,8,9,12,13,15}"] {
			cas.evaluate(&nspire_math::parse(entry).expect("parse"), &s)
				.expect("define");
		}
		let label = |cas: &mut nspire_cas::GiacCas, fit| {
			let (f, before, after) = run_fit(cas, fit, "a1", "b1", &s).expect("fit");
			(f.equation, f.r2, before.len(), after.len())
		};
		let (eq, r2, before, after) = label(&mut cas, Regression::LinearMx);
		assert_eq!(eq, "1.47024*x+2.72024");
		assert_eq!(r2.as_deref(), Some("r\u{B2} = 0.743142"));
		assert_eq!(before, 0);
		// stat.m, b, r, r², regeqn, resid, results, values, xreg, yreg, freqreg.
		assert_eq!(after, 11);
		let cases: [(Regression, &str, Option<&str>); 10] = [
			(
				Regression::Cubic,
				"\u{2212}0.044435*x^3+0.401573*x^2+2.00357*x+\u{2212}0.778766",
				Some("R\u{B2} = 0.955636"),
			),
			(
				Regression::Quartic,
				"0.047443*x^4+\u{2212}0.930099*x^3+5.5539*x^2+\u{2212}9.1252*x+6.53475",
				Some("R\u{B2} = 0.968538"),
			),
			(
				Regression::Logistic,
				"14.911/(1.+22.7545*\u{F03F}^(\u{2212}1.07071*x))",
				None,
			),
			(
				Regression::LogisticD,
				"13.9741/(1.+36.483*\u{F03F}^(\u{2212}1.19364*x))+0.798836",
				None,
			),
			// Not SinReg: TI gives 9.77829*sin(−0.372737*x+−1.92743)+8.60763, the engine another local fit.
			(Regression::MedianMedian, "3.*x+\u{2212}1.66667", None),
			(
				Regression::Quadratic,
				"\u{2212}0.283973*x^2+4.70551*x+\u{2212}3.5576",
				Some("R\u{B2} = 0.944811"),
			),
			(Regression::Power, "2.33493*x^(0.967916)", Some("r\u{B2} = 0.878372")),
			(
				Regression::Exponential,
				"3.34907*(1.21453)^x",
				Some("r\u{B2} = 0.595965"),
			),
			(
				Regression::Logarithmic,
				"0.794574+6.59778*ln(x)",
				Some("r\u{B2} = 0.889394"),
			),
			(Regression::LinearBx, "2.72024+1.47024*x", Some("r\u{B2} = 0.743142")),
		];
		for &(fit, eq, r2) in &cases {
			let (e, r, _, _) = label(&mut cas, fit);
			assert_eq!((e.as_str(), r.as_deref()), (eq, r2), "{fit:?}");
		}
		assert_eq!(
			shown(&signed(cases[0].1)),
			"\u{2212}0.044435\u{B7}x\u{B3}+0.401573\u{B7}x\u{B2}+2.00357\u{B7}x\u{2212}0.778766"
		);
		assert_eq!(
			shown("1.*x+\u{2212}1.24695\u{F000}\u{2212}29"),
			"1.\u{B7}x+\u{2212}1.24695ᴇ\u{2212}29"
		);
		// The fit drawn for a redraw leaves the engine's stat. variables as they were.
		let kept = stat_vars(&cas);
		let fits = redraw_fits(&mut cas, &[Regression::LinearMx, Regression::Cubic], "a1", "b1", &s);
		assert_eq!(fits.len(), 2);
		assert_eq!(stat_vars(&cas), kept);
		// The page is drawn again only when the curve is another one, also below the digits of its label.
		let again = |cas: &mut nspire_cas::GiacCas, s: &_| redraw_fits(cas, &[Regression::LinearMx], "a1", "b1", s);
		let first = again(&mut cas, &s);
		assert!(first == again(&mut cas, &s) && first[0] == fits[0] && first != fits);
		cas.evaluate(&nspire_math::parse("b1[1]:=2.0000001").expect("parse"), &s)
			.expect("store");
		let moved = again(&mut cas, &s);
		assert_eq!(moved[0].equation, first[0].equation);
		assert!(moved != first);
		cas.evaluate(&nspire_math::parse("b1[1]:=2").expect("parse"), &s)
			.expect("store");
		assert!((fits[0].curve.eval(10.0) - 17.4226190476).abs() < 1e-6);
		assert!(run_fit(&mut cas, Regression::LinearMx, "a1", "a9", &s).is_err());
		// Residual squares on the linear fit (run 7): a square per point, the sum in r²'s place.
		let cols = columns(&[
			Variable::new("a1", VarKind::List, "{1,2,2,3,3,3,4,5,10}"),
			Variable::new("b1", VarKind::List, "{2,4,4,6,8,9,12,13,15}"),
		]);
		let sum = fit_squares(&cols, "a1", "b1", &fits[0]);
		let by_hand: f64 = [
			(1.0, 2.0),
			(2.0, 4.0),
			(2.0, 4.0),
			(3.0, 6.0),
			(3.0, 8.0),
			(3.0, 9.0),
			(4.0, 12.0),
		]
		.into_iter()
		.chain([(5.0, 13.0), (10.0, 15.0)])
		.map(|(x, y): (f64, f64)| (y - (1.470_238_095_238_095 * x + 2.720_238_095_238_095)).powi(2))
		.sum();
		assert!((sum - by_hand).abs() < 1e-6, "{sum} {by_hand}");
		let spec = spec(&cols, Some("a1"), Some("b1"), PlotKind::Scatter).expect("scatter");
		let page = DataStats {
			nominal: [false; 2],
			split: None,
			x: Some("a1".into()),
			y: Some("b1".into()),
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(PlotKind::Scatter.code()),
				regressions: vec![Regression::LinearMx],
				fit_squares: vec![Regression::LinearMx],
				..nspire_doc::apps::Plot::default()
			}],
			attributes: Vec::new(),
			axes: vec![
				nspire_doc::apps::Axis {
					orientation: "horizontal".into(),
					range: spec.x_range,
				},
				nspire_doc::apps::Axis {
					orientation: "vertical".into(),
					range: spec.y_range,
				},
			],
			images: Vec::new(),
		};
		let fit = Selected::Fit(Regression::LinearMx);
		let scene = layout(&cols, Some(&page), &fits[..1], Some(&fit), 636.0, 424.0);
		assert_eq!(scene.squares.len(), 9, "{:?}", scene.squares);
		assert_eq!(squares_text(sum), "Sum of squares = 41.8393");
		let want = format!("y = 1.47024\u{B7}x+2.72024\n{}", squares_text(sum));
		assert!(scene.anchored.iter().any(|a| a.0 == want), "{:?}", scene.anchored);
		// The fit's residual plot (run 7) on the handheld page: the scatter plot ends at 101, the residuals' axis runs
		// from −3.00476 at the foot to 3.98095 at 143.
		let mut page = page;
		page.plots[0].residual = Some(ResidualTarget::Fit(Regression::LinearMx));
		let mut scene = layout(&cols, Some(&page), &fits[..1], None, 318.0, 212.0);
		let frame = scene.frame.expect("a window");
		assert_eq!((frame[4], frame[6]), (52.0, 101.0));
		let points = residuals(&cols, &page, &fits, &[], &ResidualTarget::Fit(Regression::LinearMx));
		let (lo, hi) = data_range(points.iter().map(|p| p.1)).expect("range");
		assert!(
			(lo + 3.004_761_904).abs() < 1e-6 && (hi - 3.980_952_380).abs() < 1e-6,
			"{lo} {hi}"
		);
		assert!(scene.anchored.is_empty(), "{:?}", scene.anchored);
		page.plots[0].newest = Some(Coloured::Fit(Regression::LinearMx));
		let opened = layout(&cols, Some(&page), &fits[..1], None, 318.0, 212.0);
		assert_eq!((opened.anchored.len(), opened.inked.len()), (1, 0));
		page.plots[0].colours = vec![(Coloured::Fit(Regression::LinearMx), 0xFF_0000)];
		let red = layout(&cols, Some(&page), &fits[..1], None, 318.0, 212.0);
		assert_eq!(red.inked, [(0, 0xFF_0000)]);
		residual_plot(&mut scene, &points, 318.0, 212.0);
		let below: Vec<&str> = scene
			.y_texts
			.iter()
			.filter(|t| t.2 > 143.0)
			.map(|t| t.0.as_str())
			.collect();
		assert_eq!((scene.small.len(), below), (9, vec!["0.0", "3.0"]));
		assert!(
			scene.small.iter().all(|p| p.1 > 143.0 && p.1 < 212.0),
			"{:?}",
			scene.small
		);
		// Points on their line leave no residual, whatever rounding makes of them.
		let exact = columns(&[
			Variable::new("u", VarKind::List, "{0.1,0.2,0.3}"),
			Variable::new("v", VarKind::List, "{0.3,0.6,0.9}"),
		]);
		let line = Movable {
			name: "m1".into(),
			m: 3.0,
			b: 0.0,
			locked: false,
			..Movable::default()
		};
		let on = DataStats {
			nominal: [false; 2],
			split: None,
			x: Some("u".into()),
			y: Some("v".into()),
			plots: vec![nspire_doc::apps::Plot {
				movables: vec![line],
				..nspire_doc::apps::Plot::default()
			}],
			..page
		};
		let points = residuals(&exact, &on, &[], &[], &ResidualTarget::Line("m1".into()));
		assert!(points.iter().all(|p| p.1 == 0.0) && points.len() == 3, "{points:?}");
	}

	#[test]
	fn charts_are_tis() {
		let cols = columns(&[
			Variable::new(
				"e1",
				VarKind::List,
				"{\"d\",\"b\",\"a\",\"d\",\"c\",\"b\",\"d\",\"e\",\"f\",\"g\"}",
			),
			Variable::new("n1", VarKind::List, "{1,2,3,4,5,6,7,8,9,10}"),
		]);
		let s = spec(&cols, Some("e1"), None, PlotKind::Case).expect("dot chart");
		assert_eq!(s.kind, PlotKind::DotChart);
		assert_eq!(s.x.map(|x| x.categories.concat()).as_deref(), Some("abcdefg"));
		let bar = spec(&cols, Some("e1"), None, PlotKind::BarChart).expect("bar chart");
		assert_eq!((bar.kind, bar.y_range), (PlotKind::BarChart, Some([0.0, 1.1 * 3.0])));
		assert_eq!(
			spec(&cols, Some("e1"), None, PlotKind::Histogram).map(|s| s.kind),
			Some(PlotKind::DotChart)
		);
		assert_eq!(
			spec(&cols, Some("n1"), None, PlotKind::PieChart).map(|s| s.kind),
			Some(PlotKind::Dot)
		);
		let upright = spec(&cols, Some("e1"), Some("n1"), PlotKind::Case).expect("numbers over categories");
		assert_eq!((upright.kind, upright.x_range), (PlotKind::Dot, None));
		assert!(upright.y_range.is_some_and(|[lo, hi]| lo < 1.0 && hi > 10.0));
		let page = |galileo: u32| DataStats {
			nominal: [false; 2],
			split: None,
			x: Some("e1".into()),
			y: None,
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(galileo),
				..nspire_doc::apps::Plot::default()
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		// The handheld page: 1 px a handheld pixel; the plot is 20 to 318 by 0 to 171.
		let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
		let dots = layout(&cols, Some(&page(7)), &[], None, 318.0, 212.0);
		let slot = 298.0 / 7.0;
		assert_eq!(dots.dots.len(), 10);
		assert!(near(dots.dots[0].0, 20.0 + slot / 2.0) && dots.dots[0].2 == CATEGORY_COLOURS[0]);
		let d: Vec<_> = dots.dots.iter().filter(|p| p.2 == CATEGORY_COLOURS[3]).collect();
		assert!(
			d.len() == 3 && near(d[0].0, 20.0 + 3.5 * slot) && near(d[0].1 - d[1].1, 12.0),
			"{d:?}"
		);
		let names: Vec<&str> = dots.texts.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(names, ["a", "b", "c", "d", "e", "f", "g"]);
		let bars = layout(&cols, Some(&page(8)), &[], None, 318.0, 212.0);
		let slot = 278.0 / 7.0;
		let r = bars.rects[3];
		assert!(near(r.2, 0.8 * slot) && near(r.0 + r.2 / 2.0, 40.0 + 3.5 * slot) && near(r.3, 171.0 / 1.1));
		assert_eq!(bars.y_caption.as_deref(), Some("Frequency"));
		let pie = layout(&cols, Some(&page(9)), &[], None, 318.0, 212.0);
		assert_eq!(pie.wedges.len(), 7);
		let (cx, cy, r, a0, a1, rgb) = pie.wedges[0];
		assert!(near(cx, 169.0) && near(cy, 96.0) && near(r, 67.0) && near(a0, 0.0));
		assert!(near(a1, std::f64::consts::TAU / 10.0) && rgb == CATEGORY_COLOURS[0]);
		assert_eq!(pie.anchored.len(), 7);
	}

	/// TI's page of `a1` on y alone: the bars of its histogram lie, the horizontal axis counts, and Add X Summary List
	/// makes them sums.
	#[test]
	fn the_histogram_of_a_list_on_y_lies() {
		let list = |name: &str, value: &str| Variable::new(name, VarKind::List, value);
		let cols = columns(&[list("a1", "{1,2,2,3,3,3,4,5,10}"), list("b1", "{2,4,4,6,8,9,12,13,15}")]);
		let bins = Some([1.0, 1.0, 0.0]);
		let plan = spec(&cols, None, Some("a1"), PlotKind::Histogram).expect("a histogram");
		assert!(plan.x.is_none() && plan.y.is_some() && plan.bins == bins);
		let counts = Some([0.0, 1.15 * 3.0]);
		assert_eq!((plan.x_range, plan.y_range), (counts, Some([0.5, 12.5])));
		let mut page = DataStats {
			x: None,
			y: Some("a1".into()),
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(PlotKind::Histogram.galileo()),
				bins,
				..nspire_doc::apps::Plot::default()
			}],
			nominal: [false; 2],
			split: None,
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let draw = |page: &DataStats| layout(&cols, Some(page), &[], None, 318.0, 212.0);
		let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
		let s = draw(&page);
		assert_eq!(s.x_caption.as_deref(), Some("Frequency"));
		assert_eq!(s.y_caption.as_deref(), Some("a1"));
		let marks: Vec<&str> = s.texts.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(marks, ["0", "1", "2", "3"]);
		let marks: Vec<&str> = s.y_texts.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(marks, ["2", "5", "8", "11"]);
		// From 1 up: one case, two, three; 170 pixels for 12, and 270 for 3.45 from the axis at 48.
		let bar = |n: f64, cases: f64| {
			(
				48.0,
				170.0 - (n + 0.5) / 12.0 * 170.0,
				cases / 3.45 * 270.0,
				170.0 / 12.0,
			)
		};
		assert_eq!(s.rects.len(), 6);
		for (r, (n, cases)) in s.rects.iter().zip([(1.0, 1.0), (2.0, 2.0), (3.0, 3.0)]) {
			let want = bar(n, cases);
			assert!(
				near(r.0, want.0) && near(r.1, want.1) && near(r.2, want.2) && near(r.3, want.3),
				"{r:?} {want:?}"
			);
		}
		assert_eq!(s.cases.bars[2], [3, 4, 5]);
		// Percent and Zoom - Data turn the same axes round.
		page.plots[0].scale = HistogramScale::Percent;
		let s = draw(&page);
		assert_eq!(s.x_caption.as_deref(), Some("Percent"));
		assert!(s.texts.iter().all(|t| t.0.ends_with('%')) && !s.y_texts.iter().any(|t| t.0.contains('%')));
		let edit = zoom_data(&cols, &page);
		let Some(DataStatsEdit::Bins { x_range, y_range, .. }) = edit else {
			panic!("{edit:?}");
		};
		assert!(near(x_range[1], 115.0 / 3.0) && y_range == [0.5, 12.5]);
		page.plots[0].scale = HistogramScale::Frequency;
		// The sums of b1.
		let edit = summary_plot(&cols, [None, Some("a1")], "b1", PlotKind::Dot);
		let Some(DataStatsEdit::Summary { plot, list }) = edit else {
			panic!("{edit:?}");
		};
		assert_eq!((plot.kind, list.as_str()), (PlotKind::Histogram, "b1"));
		assert_eq!(
			(plot.x_range, plot.y_range),
			(Some([0.0, 1.15 * 23.0]), Some([0.5, 12.5]))
		);
		page.plots[0].summary = Some("b1".into());
		let s = draw(&page);
		assert_eq!(s.x_caption.as_deref(), Some("b1"));
		assert!(near(s.rects[2].2, 23.0 / 26.45 * 270.0));
		assert_eq!(stops(&s, &cols, &page, 1.0).0[2].label, "[3.000, 4.000) b1 = 23");
	}

	#[test]
	fn a_wrong_entry_is_named_in_tis_words() {
		assert_eq!(function_body("2x+"), Err("Syntax error".to_owned()));
		assert_eq!(function_body("abs(x"), Err("Missing )".to_owned()));
	}

	/// Summary plots: the histogram of TI's page (`a1` by `b1`: sums in bars of 1, up to 23), bars and slices of
	/// strings, and sums below zero.
	#[test]
	fn summary_plots_draw_sums() {
		let list = |name: &str, value: &str| Variable::new(name, VarKind::List, value);
		let cols = columns(&[
			list("a1", "{1,2,2,3,3,3,4,5,10}"),
			list("b1", "{3,5,4,7,8,8,6,_,15}"),
			list("cats", "{\"a\",\"b\",\"a\",\"c\"}"),
			list("down", "{1.5,−2,2.5}"),
			list("low", "{1,−2}"),
			list("five", "{\"a\",\"b\",\"c\",\"d\",\"e\"}"),
			list("ones", "{1,2,3,4,5}"),
			list("counts", "{3,5,2,2.5,−4}"),
		]);
		let plot = |x: &str, l: &str, kind| match summary_plot(&cols, [Some(x), None], l, kind) {
			Some(DataStatsEdit::Summary { plot, list }) => Some((plot, list)),
			_ => None,
		};
		let (hist, name) = plot("a1", "B1", PlotKind::Case).expect("histogram");
		assert_eq!((hist.kind, name.as_str()), (PlotKind::Histogram, "b1"));
		assert_eq!(
			(hist.x_range, hist.y_range),
			(Some([0.5, 12.5]), Some([0.0, 1.15 * 23.0]))
		);
		let (bars, _) = plot("cats", "down", PlotKind::Case).expect("bar chart");
		assert_eq!((bars.kind, bars.y_range), (PlotKind::BarChart, Some([-2.6, 4.6])));
		let (bars, _) = plot("five", "counts", PlotKind::Case).expect("bar chart");
		assert_eq!(bars.y_range, Some([-4.9, 5.9]), "TI's window");
		assert_eq!(
			plot("cats", "down", PlotKind::PieChart).map(|p| p.0.kind),
			Some(PlotKind::PieChart)
		);
		assert!(plot("a1", "cats", PlotKind::Case).is_none(), "strings have no sums");
		let page = |x: &str, l: &str, galileo: u32| DataStats {
			nominal: [false; 2],
			split: None,
			x: Some(x.into()),
			y: None,
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(galileo),
				summary: Some(l.into()),
				bins: Some([1.0, 1.0, 0.0]),
				..nspire_doc::apps::Plot::default()
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
		let s = layout(&cols, Some(&page("a1", "b1", 2)), &[], None, 318.0, 212.0);
		let heights: Vec<f64> = s.rects.iter().map(|r| r.3 / 170.0 * 1.15 * 23.0).collect();
		assert_eq!(s.y_caption.as_deref(), Some("b1"));
		// The case beside a void adds nothing: no bar at 5.
		assert!(
			heights.len() == 5
				&& heights
					.iter()
					.zip([3.0, 9.0, 23.0, 6.0, 15.0])
					.all(|(a, b)| near(*a, b))
		);
		let s = layout(&cols, Some(&page("cats", "down", 8)), &[], None, 318.0, 212.0);
		// a: 1.5 + 2.5, b hangs from the zero line, c has no value beside it.
		let zero = s.rects[0].1 + s.rects[0].3;
		assert!(near(s.rects[0].3, 4.0 / 7.2 * 171.0) && near(s.rects[1].1, zero) && near(s.rects[2].3, 0.0));
		assert_eq!(s.y_caption.as_deref(), Some("down"));
		// Graph Trace stops once at each drawn bar, those below zero too; TI's shares are of the signed total.
		let labels = |p: &DataStats| -> Vec<String> {
			let s = layout(&cols, Some(p), &[], None, 318.0, 212.0);
			stops(&s, &cols, p, 1.0).0.into_iter().map(|t| t.label).collect()
		};
		assert_eq!(
			labels(&page("five", "counts", 8))[1..3],
			["b\n5 (58.8%)", "c\n2 (23.5%)"]
		);
		assert_eq!(labels(&page("five", "counts", 8))[4], "e\n\u{2212}4 (\u{2212}47.1%)");
		assert_eq!(labels(&page("a1", "b1", 2)).len(), 5);
		assert_eq!(labels(&page("a1", "b1", 2))[1], "[2.000, 3.000) b1 = 9");
		let s = layout(&cols, Some(&page("cats", "b1", 9)), &[], None, 318.0, 212.0);
		assert!(!s.wedges.is_empty() && s.y_caption.as_deref() == Some("b1"));
		// A pie and a histogram draw nothing when a sum is below zero.
		for (x, l, galileo) in [("a1", "low", 2), ("ones", "counts", 2), ("five", "counts", 9)] {
			let page = page(x, l, galileo);
			let s = layout(&cols, Some(&page), &[], None, 318.0, 212.0);
			assert!(s.rects.is_empty() && s.wedges.is_empty(), "{x} {l}");
			assert_eq!(s.anchored[0].0, "Invalid Summary Plot data");
			assert!(labels(&page).is_empty());
		}
	}
	/// Run 9: a1 read as categories under b1, its dots to the right from the left edge of each category; sorted charts.
	#[test]
	fn categories_are_tis() {
		let list = |n: &str, v: &str| Variable::new(n, VarKind::List, v);
		let mut page = DataStats {
			nominal: [true, false],
			split: None,
			x: Some("a1".into()),
			y: Some("b1".into()),
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(1),
				..Default::default()
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let lists = columns(&[
			list("a1", "{1,2,2,3,3,3,4,5,10}"),
			list("b1", "{2,4,4,6,8,9,12,13,15}"),
			list("e1", "{\"d\",\"b\",\"a\",\"d\",\"c\",\"b\",\"d\",\"e\",\"f\",\"g\"}"),
		]);
		let read = as_read(lists.clone(), &page);
		assert!(lists[0].is_numeric() && !read[0].is_numeric() && read[1].is_numeric());
		let s = layout(&read, Some(&page), &[], None, 318.0, 212.0);
		let names: Vec<&str> = s.texts.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(names, ["1", "10", "2", "3", "4", "5"]);
		// TI: 1 at 57.8, the two cases 2, 4 at 147.4 and 161.6.
		let at: Vec<f64> = s.dots.iter().map(|d| d.0).collect();
		assert!((at[0] - 57.8).abs() < 1.5, "{at:?}");
		assert!((at[2] - 147.4).abs() < 1.5 && (at[3] - 161.6).abs() < 1.5, "{at:?}");
		assert!(s.dots[2].1 == s.dots[3].1 && s.dots[2].2 == CATEGORY_COLOURS[2]);
		page.plots[0].plot_type = Some(3);
		let s = layout(&read, Some(&page), &[], None, 318.0, 212.0);
		assert_eq!(s.rects.len(), 6, "a box per category");
		let e1 = &lists[2];
		assert_eq!(e1.order(Sort::List, None), [3, 1, 0, 2, 4, 5, 6]);
		assert_eq!(e1.order(Sort::Value, None), [3, 1, 0, 2, 4, 5, 6]);
		assert_eq!(e1.order(Sort::Alpha, None), [0, 1, 2, 3, 4, 5, 6]);
		// The tallest bar comes first and keeps its colour; its label goes inside, the others stand over theirs.
		(page.x, page.y, page.nominal) = (Some("e1".into()), None, [true, false]);
		page.plots[0] = nspire_doc::apps::Plot {
			plot_type: Some(8),
			all_labels: true,
			sort: Sort::Value,
			..Default::default()
		};
		let s = layout(&lists, Some(&page), &[], None, 318.0, 212.0);
		assert_eq!(s.rects[0].4, CATEGORY_COLOURS[3]);
		let labels: Vec<&str> = s.turned.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(labels[..3], ["3 (30.0%)", "2 (20.0%)", "1 (10.0%)"]);
		assert!(s.turned[0].3 == 0.0 && s.turned[0].2 > s.rects[0].1);
		assert!(s.turned[1].3 == 1.0 && s.turned[1].2 < s.rects[1].1);

		// Split by a1: the case `g` has no value there and goes; the others stand in their part of each slot.
		page.split = Some("a1".into());
		page.plots[0].sort = Sort::Alpha;
		let (by, top) = split(&lists, &page, Some("a1")).expect("a split");
		assert_eq!(by.map(|v| v.categories.len()), Some(6));
		assert!((top - 1.1).abs() < 1e-12);
		assert!(split(&lists, &page, None).is_some_and(|(by, top)| by.is_none() && (top - 3.3).abs() < 1e-12));
		let read = as_read(lists.clone(), &page);
		let s = layout(&read, Some(&page), &[], None, 318.0, 212.0);
		assert_eq!((s.rects.len(), s.x_caption.as_deref()), (36, Some("e1 / a1")));
		assert!(
			s.turned.iter().any(|t| t.0 == "(1/2) 50.0%") && s.turned.iter().any(|t| t.0 == "(0/1) 0.0%"),
			"{:?}",
			s.turned
		);
		page.plots[0].plot_type = Some(7);
		let s = layout(&read, Some(&page), &[], None, 318.0, 212.0);
		// TI's first dots: a at 43.0 in the shape of 2, b at 93.4 and 99.5.
		assert_eq!(s.shapes, [2, 2, 3, 3, 0, 3, 4, 5, 1]);
		for (got, want) in s.dots.iter().zip([43.0, 91.5, 99.5]) {
			assert!((got.0 - want).abs() < 2.5, "{got:?} {want}");
		}
		let legend = s.legend.expect("a legend");
		assert_eq!((legend.symbols.len(), legend.area[2], legend.area[3]), (6, 42.0, 147.0));
	}

	/// Roots, π and functions have a place on an axis; an item without a value is a void and the others stay.
	#[test]
	fn exact_lists_are_numbers() {
		let list = |v: &str| items(v, AngleMode::Radian).expect(v);
		assert!(matches!(list("{1,√(2),2}")[1], Item::Num(v) if (v - 2f64.sqrt()).abs() < 1e-9));
		assert!(matches!(list("{0,π/6}")[1], Item::Num(v) if (v - std::f64::consts::FRAC_PI_6).abs() < 1e-9));
		assert!(matches!(list("{sin(1),0}")[0], Item::Num(_)));
		assert_eq!(list("{1,nothere,3}"), [Item::Num(1.0), Item::Void, Item::Num(3.0)]);
		assert_eq!(items("{nothere}", AngleMode::Radian), None);
		assert!(number("√(4)/3").is_some_and(|v| (v - 2.0 / 3.0).abs() < 1e-9));
	}

	/// Two lists with 2500 different names have 6.25 million pairs: only those with a case are drawn.
	#[test]
	fn long_split_charts_stay_small() {
		let names = |c: char| Column {
			name: c.into(),
			items: (0..2500).map(|i| Item::Cat(format!("{c}{i}"))).collect(),
			..Column::default()
		};
		let lists = [names('a'), names('b')];
		let mut page = DataStats {
			nominal: [false; 2],
			split: Some("b".into()),
			x: Some("a".into()),
			y: None,
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(8),
				all_labels: true,
				..Default::default()
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let s = layout(&lists, Some(&page), &[], None, 1000.0, 700.0);
		assert_eq!((s.rects.len(), s.turned.len()), (2500, 0));
		page.split = None;
		let s = layout(&lists, Some(&page), &[], None, 1000.0, 700.0);
		assert_eq!((s.rects.len(), s.turned.len()), (2500, 0));
	}

	/// Run 9: Graph Trace's labels on each plot type, lowest first, and the cases a click takes.
	#[test]
	fn traces_and_cases_are_tis() {
		let list = |n: &str, v: &str| Variable::new(n, VarKind::List, v);
		let mut lists = columns(&[
			list("a1", "{3,1,2,2,3,10,3,4,5}"),
			list("b1", "{9,2,4,4,6,15,8,12,13}"),
			list("e1", "{\"d\",\"b\",\"a\",\"d\",\"c\",\"b\",\"d\",\"e\",\"f\",\"g\"}"),
		]);
		let page = |x: &str, y: Option<&str>, plot_type: u32| DataStats {
			nominal: [x == "e1", false],
			split: None,
			x: Some(x.into()),
			y: y.map(String::from),
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(plot_type),
				bins: Some([1.0, 0.0, 0.0]),
				..Default::default()
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let drawn = |lists: &[Column], p: &DataStats| {
			let s = layout(lists, Some(p), &[], None, 318.0, 212.0);
			let (stops, first) = stops(&s, lists, p, 1.0);
			(s, stops, first)
		};
		let labels = |stops: &[Stop]| stops.iter().map(|s| s.label.clone()).collect::<Vec<_>>();
		let (s, t, _) = drawn(&lists, &page("a1", Some("b1"), 0));
		assert_eq!(labels(&t)[..3], ["(1, 2)", "(2, 4)", "(2, 4)"]);
		assert_eq!(s.cases.dots, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
		assert_eq!(cases_at(&s, s.dots[5].0 + 2.0, s.dots[5].1), [5]);
		assert!(cases_at(&s, 0.0, 0.0).is_empty());
		let (s, t, _) = drawn(&lists, &page("a1", None, 1));
		assert_eq!(labels(&t)[..4], ["1", "2", "2", "3"]);
		assert_eq!(s.cases.dots, [1, 2, 3, 0, 4, 6, 7, 8, 5]);
		let (s, t, _) = drawn(&lists, &page("a1", None, 2));
		assert_eq!(labels(&t)[1], "[2.000, 3.000) 2 points");
		assert_eq!(s.cases.bars[2], [0, 4, 6]);
		let share = lit(&s, &[0, 1].into());
		assert_eq!((share.len(), share[1].0), (2, Mark::Bar(2)));
		assert!((share[1].1 - 1.0 / 3.0).abs() < 1e-12);
		let (_, t, _) = drawn(&lists, &page("a1", None, 3));
		assert_eq!(
			labels(&t),
			["1", "Q\u{2081}: 2", "Median: 3", "Q\u{2083}: 4.5", "5", "10"]
		);
		let (_, t, first) = drawn(&lists, &page("a1", None, 6));
		assert!(first > 0 && matches!(t[first].mark, Mark::Cross(_, _, true)), "{first}");
		let (s, t, _) = drawn(&lists, &page("e1", None, 8));
		assert_eq!(labels(&t)[..2], ["a\n1 case (10.0%)", "b\n2 cases (20.0%)"]);
		assert_eq!(s.cases.bars[3], [0, 3, 6]);
		let (s, t, _) = drawn(&lists, &page("e1", None, 9));
		assert_eq!((t.len(), s.cases.slices[1].as_slice()), (7, &[1, 5][..]));
		// A list that shrinks under a selection leaves nothing to light.
		lists[0].items.truncate(2);
		let (s, ..) = drawn(&lists, &page("a1", None, 1));
		assert!(lit(&s, &[5].into()).is_empty());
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

	/// TI's default bins (read from its code, checked against its four pages): width, first edge, alignment, and the
	/// histogram's horizontal range.
	#[test]
	fn bins_are_tis() {
		let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
		for (list, want, range) in [
			("{2,3,1,4,5,3,6,7}", [1.0, 1.0, 0.0], [0.5, 9.5]),
			("{1,2,2,3,3,3,4,5,10}", [1.0, 1.0, 0.0], [0.5, 12.5]),
			("{0.5,1.7,2.2,3.9,4.1}", [0.2, 0.5, 0.3], [0.3, 4.5]),
			("{12,15,22,37,41,48,55,61,77,80}", [5.0, 12.0, 7.0], [7.5, 87.5]),
		] {
			let cols = columns(&[Variable::new("h", VarKind::List, list)]);
			let s = spec(&cols, Some("h"), None, PlotKind::Histogram).expect(list);
			let [w, e, a] = s.bins.expect("bins");
			assert!(
				near([w, e], [want[0], want[1]]) && (a - want[2]).abs() < 1e-9,
				"{list}: {w} {e} {a}"
			);
			assert!(near(s.x_range.expect("range"), range), "{list}: {:?}", s.x_range);
		}
		// One value: one bin centred on it.
		assert_eq!(bins(&[3.0, 3.0]), Some([1.0, 2.5, 2.5]));
		assert_eq!(bins(&[100.0]), Some([10.0, 95.0, 95.0]));
		assert_eq!(bins(&[]), None);
		// Foreign data: no width of zero, no endless bins.
		assert!(bins(&[0.0, 1e-320]).is_none_or(|[w, ..]| w > 0.0));
		assert!(bins(&[-1e308, 1e308]).is_none_or(|[w, ..]| w.is_finite()));
	}

	/// TI's pages of Zoom - In and Zoom - Out by a click at 170, 85 on a histogram 0..14 by 0..3.45, and what its code does
	/// with a box and with a click on an axis.
	#[test]
	fn zooms_are_tis() {
		let scene = Scene {
			frame: Some([0.0, 14.0, 0.0, 3.0, 40.0, 320.0, 170.0]),
			..Scene::default()
		};
		let zoom = |from, to, closer| zoomed(&scene, (PlotKind::Histogram, false), from, to, closer);
		assert_eq!(
			zoom((180.0, 85.0), (180.0, 85.0), true),
			[Some([3.5, 10.5]), Some([0.0, 1.5])]
		);
		assert_eq!(
			zoom((180.0, 85.0), (180.0, 85.0), false),
			[Some([-7.0, 21.0]), Some([0.0, 6.0])]
		);
		assert_eq!(zoom((60.0, 200.0), (60.0, 200.0), true), [Some([0.5, 7.5]), None]);
		assert_eq!(zoom((10.0, 85.0), (10.0, 85.0), true), [None, Some([0.0, 1.5])]);
		// The horizontal axis of a lying one counts.
		let at = (180.0, 85.0);
		let lying = zoomed(&scene, (PlotKind::Histogram, true), at, at, true);
		assert_eq!(lying, [Some([0.0, 7.0]), Some([0.75, 2.25])]);
		let points = |from, to, closer| zoomed(&scene, (PlotKind::Scatter, false), from, to, closer);
		assert_eq!(
			points((60.0, 170.0), (180.0, 85.0), true),
			[Some([1.0, 7.0]), Some([0.0, 1.5])]
		);
		assert_eq!(
			points((110.0, 127.5), (250.0, 42.5), false),
			[Some([-7.0, 21.0]), Some([-1.5, 4.5])]
		);
		// A box without a width leaves its axis; a page without a scale does nothing.
		assert_eq!(points((60.0, 170.0), (60.0, 85.0), true), [None, Some([0.0, 1.5])]);
		assert_eq!(
			zoomed(
				&Scene::default(),
				(PlotKind::Scatter, false),
				(0.0, 0.0),
				(0.0, 0.0),
				true
			),
			[None, None]
		);
	}

	/// A list with 0 and a value near the smallest f64 plots: its mark step underflowed to 0, the decimals became
	/// usize::MAX and `format!` panicked in the draw callback.
	#[test]
	fn datastats_tiny_span_does_not_panic() {
		let stored = ["{0,3.5E-323}", "{0,4E-323}", "{0,2.5\u{F000}-323}", "{0,7*5E-324}"]
			.map(|v| items(v, AngleMode::Radian).unwrap_or_default());
		let direct = [3.5e-323, 4e-323, 2.5e-323, f64::MIN_POSITIVE].map(|v| vec![Item::Num(0.0), Item::Num(v)]);
		for read in stored.into_iter().chain(direct) {
			let columns = [Column {
				name: "a".into(),
				items: read.clone(),
				..Column::default()
			}];
			for plot_type in [None, Some(1), Some(2), Some(3), Some(6)] {
				let page = DataStats {
					nominal: [false; 2],
					split: None,
					x: Some("a".into()),
					y: None,
					plots: plot_type
						.map(|t| nspire_doc::apps::Plot {
							plot_type: Some(t),
							..nspire_doc::apps::Plot::default()
						})
						.into_iter()
						.collect(),
					attributes: Vec::new(),
					axes: Vec::new(),
					images: Vec::new(),
				};
				let s = layout(&columns, Some(&page), &[], None, 640.0, 436.0);
				assert!(s.texts.iter().all(|t| t.0.len() < 400), "{read:?} {plot_type:?}");
			}
		}
		assert!(marks(0.0, 4.4e-323, 300.0, true, false).is_empty());
		assert_eq!(fixed(1.0, usize::MAX).len(), 2 + MAX_DECIMALS);
	}

	/// TI's axis labels (rule read from its code): 0.4 to 7.6 over 298 px, 0.1 to 10.9 over 270, 0.7 to 16.3 and
	/// ±1.84 over 170 upright, 7.5 to 87.5 over 278, counts 0 to 2.3.
	#[test]
	fn marks_are_tis() {
		let labels = |lo: f64, hi: f64, length: f64, horizontal: bool, whole: bool| -> Vec<String> {
			marks(lo, hi, length, horizontal, whole)
				.into_iter()
				.map(|m| m.1)
				.filter(|t| !t.is_empty())
				.collect()
		};
		assert_eq!(
			labels(0.4, 7.6, 298.0, true, false),
			["0.5", "1.5", "2.5", "3.5", "4.5", "5.5", "6.5", "7.5"]
		);
		assert_eq!(
			labels(0.1, 10.9, 270.0, true, false),
			["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]
		);
		assert_eq!(labels(0.7, 16.3, 170.0, false, false), ["2", "5", "8", "11", "14"]);
		assert_eq!(
			labels(-1.840_944_653_897_49, 1.840_944_653_897_49, 170.0, false, false),
			["\u{2212}1.6", "\u{2212}0.8", "0.0", "0.8", "1.6"]
		);
		assert_eq!(
			labels(7.5, 87.5, 278.0, true, false),
			["10", "20", "30", "40", "50", "60", "70", "80"]
		);
		assert_eq!(labels(0.0, 2.3, 170.0, false, true), ["0", "1", "2"]);
		// Unlabelled marks lie between: the scatter plot's y has one every 1.
		assert_eq!(marks(0.7, 16.3, 170.0, false, false).len(), 16);
		// Run 4's X-Y line of 1 to 4 (axes 0.7 to 4.3, its band 52 px): every second mark labelled.
		assert_eq!(
			labels(0.7, 4.3, 266.0, true, false),
			["0.8", "1.2", "1.6", "2.0", "2.4", "2.8", "3.2", "3.6", "4.0"]
		);
		assert_eq!(labels(0.7, 4.3, 170.0, false, false), ["1.2", "2.0", "2.8", "3.6"]);
		// Runs 6 and 7: the lower scatter plot over a residual plot, and the residuals' own axis, 69 px high.
		assert_eq!(labels(1.3, 9.7, 101.0, false, false), ["3", "6", "9"]);
		assert_eq!(labels(0.7, 16.3, 101.0, false, false), ["4", "9", "14"]);
		assert_eq!(
			labels(-3.004_761_904_761_959, 3.980_952_380_952_36, 69.0, false, false),
			["\u{2212}3.0", "0.0", "3.0"]
		);
		assert_eq!(
			labels(-6.154_637_482_900_139e-1, 1.778_823_529_411_766, 69.0, false, false),
			["0.0", "1.0"]
		);
		// More digits than an axis has room for.
		assert_eq!(
			labels(5.3392e26, 6.0208e26, 170.0, false, false),
			["5.4ᴇ26", "5.55ᴇ26", "5.7ᴇ26", "5.85ᴇ26", "6ᴇ26"]
		);
		assert_eq!(
			labels(-2e10, 2e10, 278.0, true, false),
			["\u{2212}2ᴇ10", "\u{2212}1ᴇ10", "0", "1ᴇ10", "2ᴇ10"]
		);
		assert!(marks(0.0, f64::INFINITY, 170.0, false, false).is_empty());
		assert!(marks(1e300, 1e300 + 1e290, 170.0, true, false).len() <= 1000);
	}

	#[test]
	fn box_plot_and_histogram_shapes() {
		let cols = lists();
		let page = |kind: u32| DataStats {
			nominal: [false; 2],
			split: None,
			x: Some("num2".into()),
			y: None,
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(kind),
				..nspire_doc::apps::Plot::default()
			}],
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let s = layout(&cols, Some(&page(3)), &[], None, 636.0, 424.0);
		assert_eq!((s.rects.len(), s.dots.len()), (1, 0), "one box, no outliers");
		let s = layout(&cols, Some(&page(2)), &[], None, 636.0, 424.0);
		assert_eq!(s.rects.len(), 7, "seven bins from 1, the third holding both 3s");
		assert_eq!(s.y_caption.as_deref(), Some("Frequency"));
		let ticks: Vec<&str> = s.texts.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(ticks, ["1", "2", "3", "4", "5", "6", "7", "8", "9"]);
		let counts: Vec<&str> = s.y_texts.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(counts, ["0", "1", "2"]);
		let s = layout(&cols, Some(&page(6)), &[], None, 636.0, 424.0);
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
			nominal: [false; 2],
			split: None,
			x: x.map(Into::into),
			y: y.map(Into::into),
			plots: Vec::new(),
			attributes: Vec::new(),
			axes: Vec::new(),
			images: Vec::new(),
		};
		let s = layout(&cols, Some(&page(Some("num2"), None)), &[], None, 636.0, 424.0);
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
		let s = layout(&cols, Some(&page(Some("num2"), Some("zcat"))), &[], None, 636.0, 424.0);
		let rows: Vec<&str> = s.rows.iter().map(|r| r.0.as_str()).collect();
		assert_eq!(rows, ["a", "b", "c"]);
		let fills: std::collections::BTreeSet<u32> = s.dots.iter().map(|d| d.2).collect();
		assert_eq!(fills.len(), 3);
		let s = layout(&cols, Some(&page(None, None)), &[], None, 636.0, 424.0);
		assert_eq!(
			(s.dots.len(), s.notes.len(), s.caption.as_deref()),
			(8, 8, Some("zcat"))
		);
		let numbers = &cols[..1];
		let s = layout(numbers, Some(&page(None, None)), &[], None, 636.0, 424.0);
		assert_eq!(
			(s.dots.len(), s.notes.len(), s.caption.as_deref()),
			(8, 0, Some("<none>"))
		);
	}

	/// TI run 8's windows: normal μ ± 3.5σ, t −5 to 5, χ² to 15.6969 (df 3), each up to 1.2 times the top.
	#[test]
	fn curve_windows_are_ti_s() {
		let close = |a: [f64; 4], b: [f64; 4], tol: f64| a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol);
		let cases = [
			(14, vec![0.0, 1.0], [-3.5, 3.5, 0.0, 0.478_730_736_481_716], 1e-12),
			(14, vec![2.0, 0.5], [0.25, 3.75, 0.0, 0.957_461_472_963_443_8], 1e-12),
			(15, vec![3.0], [-5.0, 5.0, 0.0, 0.441_063_116_337_432_1], 1e-12),
			(
				16,
				vec![3.0],
				[0.0, 15.696_938_456_699_06, 0.0, 0.290_364_869_422_968],
				1e-12,
			),
			(16, vec![1.0], [0.0, 12.0, 0.0, 1.2], 1e-12),
			(16, vec![1.5], [0.0, 12.0, 0.0, 1.2], 1e-12),
			(16, vec![2.0], [0.0, 12.0, 0.0, 0.6], 1e-12),
			(
				17,
				vec![10.0, 20.0],
				[0.0, 4.671_325_916_005_804, 0.0, 1.001_788_274_330_627],
				1e-12,
			),
			(17, vec![1.0, 7.0], [0.0, 10.0, 0.0, 1.0], 1e-12),
			(
				17,
				vec![5.0, 7.0],
				[0.0, 10.166_151_189_052_38, 0.0, 0.797_457_866_592_252],
				1e-12,
			),
			(17, vec![5.0, 3.0], [0.0, 10.0, 0.0, 0.722_348_957_884_584], 1e-12),
			(17, vec![2.0, 7.0], [0.0, 10.0, 0.0, 1.0], 1e-12),
		];
		for (subtype, params, ti, tol) in cases {
			let got = curve_window(subtype, &params).expect("window");
			assert!(close(got, ti, tol), "{subtype} {params:?}: {got:?}");
		}
		assert!(curve_window(14, &[0.0, 0.0]).is_none());
		assert!(curve_window(13, &[0.0, 1.0]).is_none());
		assert_eq!(area_text(0.539_787_825_328_8), "Area: .539788");
	}

	/// A curve page reads its parameters and bounds from the problem's functions and draws the shaded region.
	#[test]
	fn curves_follow_their_variables() {
		let page = DataStats {
			nominal: [false; 2],
			split: None,
			x: None,
			y: None,
			plots: vec![nspire_doc::apps::Plot {
				plot_type: Some(4),
				curves: vec![StatCurve {
					subtype: 14,
					params: vec!["zzz_p3".into(), "zzz_p4".into()],
					label: "normPdf(x,\u{2009}0,\u{2009}1)".into(),
					shade: Some((["zzz_p1".into(), "zzz_p2".into()], [0.0, 1.0])),
				}],
				..nspire_doc::apps::Plot::default()
			}],
			attributes: Vec::new(),
			axes: vec![
				nspire_doc::apps::Axis {
					orientation: "horizontal".into(),
					range: Some([-3.5, 3.5]),
				},
				nspire_doc::apps::Axis {
					orientation: "vertical".into(),
					range: Some([0.0, 0.5]),
				},
			],
			images: Vec::new(),
		};
		let f = |n: &str, v: &str| Variable::new(n, VarKind::Function, v);
		let vars = [f("zzz_p1", "-∞"), f("zzz_p3", "0"), f("zzz_p4", "1")];
		let c = curve(&page, &vars).expect("curve");
		assert_eq!(c.params, vec![0.0, 1.0]);
		// zzz_p2 is gone: its bound stays where TI stored it.
		assert_eq!(c.shade, [[f64::NEG_INFINITY, 1.0]]);
		assert_eq!(c.window, [-3.5, 3.5, 0.0, 0.5]);
		assert!(curve(&page, &vars[..2]).is_none());
		let s = curve_layout(&c, 318.0, 212.0, 1.0);
		assert_eq!(s.x_caption.as_deref(), Some("x"));
		assert_eq!(s.y_caption.as_deref(), Some("Density"));
		assert!(s.fits.len() > 200);
		assert_eq!(s.areas.len(), 1);
		// The region runs from the window's left end to the bound 1: −3.5 to 1 of −3.5 to 3.5.
		let xs: Vec<f64> = s.areas[0].iter().map(|p| p.0).collect();
		let (a, b) = (xs[0], xs[xs.len() - 1]);
		assert!(
			(a - 60.0).abs() < 1e-9 && (b - (60.0 + 4.5 / 7.0 * 258.0)).abs() < 1e-9,
			"{a} {b}"
		);
		let texts: Vec<&str> = s.anchored.iter().map(|t| t.0.as_str()).collect();
		assert_eq!(texts, ["Area: .841345", "normPdf(x,\u{2009}0,\u{2009}1)"]);
	}
}
