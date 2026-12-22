//! Data & Statistics (`TI.DataGrapher`, tns-format 7.8): the variables on the axes, the plot type and the axis
//! ranges of a page, read from `dg:DG_WIDGET`, and the edit that plots variables the way TI 6.3 writes the page.
//! Elements the edit does not know keep their XML.

mod colour;
mod shade;
mod texts;

pub use colour::{Coloured, ListColours};
pub(crate) use colour::{set_list as colour_list, set_variable as colour_variable};
pub use shade::ShadeTarget;
pub use texts::{UserText, new_text_id};

use nspire_math::format::{DisplayDigits, DisplaySettings};

use super::check_text;
use super::graphs::{self, PageImage, object_colour};
use super::readonly::all_named;
use crate::xml::{self, Element, Node, Ns};
use crate::{Error, invalid, structure};

/// Data & Statistics (`TI.DataGrapher`).
#[derive(Debug, Clone, PartialEq)]
pub struct DataStats {
	/// The variable on the x axis.
	pub x: Option<String>,
	/// The variable on the y axis.
	pub y: Option<String>,
	/// The plots.
	pub plots: Vec<Plot>,
	/// Variables of the data source (`DG_DATASRC`).
	pub attributes: Vec<String>,
	/// The axes, horizontal first when both are there.
	pub axes: Vec<Axis>,
	/// Whether the list on x and the one on y are read as categories, whatever they hold.
	pub nominal: [bool; 2],
	/// The list that splits the categories of a dot chart or bar chart (`AddAttr`).
	pub split: Option<String>,
	/// The pictures behind the plot, the lowest first.
	pub images: Vec<PageImage>,
}

impl DataStats {
	/// The plot type of the first plot.
	pub fn kind(&self) -> Option<PlotKind> {
		let p = self.plots.first()?;
		match PlotKind::from_code(p.plot_type?)? {
			PlotKind::Scatter if p.lines => Some(PlotKind::XyLine),
			k => Some(k),
		}
	}

	/// The case plot's caption: the list whose values label the cases.
	pub fn caption(&self) -> Option<&str> {
		self.plots
			.first()
			.and_then(|p| p.caption.as_deref())
			.map(str::trim)
			.filter(|c| !c.is_empty())
	}

	/// Whether the page is a histogram or a chart of the list on y alone: its bars lie, and the horizontal axis counts
	/// **[TI]**.
	pub fn lying(&self) -> bool {
		let bars = |k: PlotKind| k == PlotKind::Histogram || k.chart();
		self.x.is_none() && self.y.is_some() && self.kind().is_some_and(bars)
	}

	/// The list a histogram counts.
	pub fn binned(&self) -> Option<&str> {
		if self.lying() {
			self.y.as_deref()
		} else {
			self.x.as_deref()
		}
	}

	/// What a histogram's axis of bars counts.
	pub fn scale(&self) -> HistogramScale {
		self.plots.first().map(|p| p.scale).unwrap_or_default()
	}

	/// The world range of the horizontal (`true`) or vertical axis.
	pub fn range(&self, horizontal: bool) -> Option<[f64; 2]> {
		let o = if horizontal { "horizontal" } else { "vertical" };
		self.axes.iter().find(|a| a.orientation == o).and_then(|a| a.range)
	}
}

/// One plot of a Data & Statistics page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plot {
	/// `PlotType`, as written.
	pub kind: Option<String>,
	/// The plot type's number: `galileoType` where TI writes it (it tells the charts of a string list apart), else
	/// `PlotType2`.
	pub plot_type: Option<u32>,
	/// `Caption`.
	pub caption: Option<String>,
	/// Expressions of overlaid functions (`LinRegMx  x,y`).
	pub expressions: Vec<String>,
	/// `MinWorldX`, `MaxWorldX`, `MinWorldY`, `MaxWorldY` (caches TI does not always refresh).
	pub world: Option<[f64; 4]>,
	/// `LineBetweenPoints`: a scatter plot drawn as an X-Y line plot.
	pub lines: bool,
	/// The movable lines (`PlotLine type="Movable"`), the newest last.
	pub movables: Vec<Movable>,
	/// The fits shown (`PlotElement`s of `FunctionType` 7, by `FunctionSubType`), the newest last.
	pub regressions: Vec<Regression>,
	/// The fits that show residual squares (`DrawSquares` 1).
	pub fit_squares: Vec<Regression>,
	/// The distribution curves Lists & Spreadsheet's Draw put here (`FunctionType` 8).
	pub curves: Vec<StatCurve>,
	/// Analyze ▸ Plot Value and Plot Function (`FunctionType` 4 and 6), in page order.
	pub plotted: Vec<Plotted>,
	/// A histogram's bins: `BinWidth`, `BinEdge` (the first bin's left edge) and `BinAlignment`.
	pub bins: Option<[f64; 3]>,
	/// Variable Bin Width: the list of the bins' boundaries (`BinRanges`).
	pub bin_list: Option<String>,
	/// What a histogram's or bar chart's vertical axis counts.
	pub scale: HistogramScale,
	/// The summary list (`FreqAttr`): the bars are its sums, not cases.
	pub summary: Option<String>,
	/// Extend Box Plot Whiskers (`WhiskerType` 0): the whiskers end at the extremes, without outliers.
	pub extended: bool,
	/// The order of the categories.
	pub sort: Sort,
	/// The texts on the page.
	pub texts: Vec<UserText>,
	/// The regions of Shade Under Function: the curve and the edges.
	pub shades: Vec<(ShadeTarget, [f64; 2])>,
	/// Analyze ▸ Show Normal PDF: the label's text.
	pub normal_pdf: Option<String>,
	/// A bar or pie chart's `allLabelsShowing`: Plot Properties ▸ Show All Labels.
	pub all_labels: bool,
	/// Analyze ▸ Residuals ▸ Show Residual Plot: whose residuals the plot under a scatter plot shows.
	pub residual: Option<ResidualTarget>,
	/// The fit, plotted value, plotted function or normal curve that was added last. Its label shows when the page
	/// opens; that of a movable line does not **[TI]**.
	pub newest: Option<Coloured>,
	/// The stored colours of the lines and regions.
	pub colours: Vec<(Coloured, u32)>,
	/// The stored colours of the lists that the page's data source names.
	pub list_colours: Vec<ListColours>,
}

/// Plot Properties ▸ Histogram Properties ▸ Histogram Scale: what the vertical axis counts (its `ScaleMode`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HistogramScale {
	/// Cases (0).
	#[default]
	Frequency,
	/// Percent of all cases (1).
	Percent,
	/// Part of all cases per unit of the bin's width (2).
	Density,
}

impl HistogramScale {
	/// All, in menu order: the place is TI's number.
	pub const ALL: [HistogramScale; 3] = [
		HistogramScale::Frequency,
		HistogramScale::Percent,
		HistogramScale::Density,
	];

	/// The menu item's name, which is also the axis's title.
	pub fn name(self) -> &'static str {
		["Frequency", "Percent", "Density"][self as usize]
	}
}

/// The line, fit or function whose residual plot a page shows (`ResidualTarget`, runs 6 and 7).
#[derive(Debug, Clone, PartialEq)]
pub enum ResidualTarget {
	/// A movable line, by its function's name.
	Line(String),
	/// A fit.
	Fit(Regression),
	/// A plotted function, by its name.
	Function(String),
}

/// Analyze ▸ Plot Value (`v1 := 3`) or Plot Function (`f1(x) := x+1`): a variable of the problem drawn on the page,
/// a `PlotElement` of `FunctionType` 4 (UserValue) or 6 (UserFunction) (run 6).
#[derive(Debug, Clone, PartialEq)]
pub struct Plotted {
	/// The variable: `v1`, `f1`.
	pub name: String,
	/// The right side as entered: `3`, `x+1`.
	pub expression: String,
	/// The label's right side: the value as TI shows it (`3.`) or the function's body (`x+1`).
	pub shown: String,
	/// Plot Function (a function of x), not Plot Value.
	pub function: bool,
}

impl Plotted {
	/// The left side: `v1` or `f1(x)`.
	fn lhs(&self) -> String {
		if self.function {
			format!("{}(x)", self.name)
		} else {
			self.name.clone()
		}
	}

	/// TI's label: `v1:=3.`, `f1(x):=x+1`.
	pub fn label(&self) -> String {
		format!("{}:={}", self.lhs(), self.shown)
	}

	/// `FunctionType`: 6 for a function, 4 for a value.
	fn function_type(&self) -> u32 {
		if self.function { 6 } else { 4 }
	}
}

/// What Draw in Lists & Spreadsheet's statistics dialogs puts on a page. Plot pdf and Shade area: a distribution's
/// density, a `PlotElement` of `FunctionType` 8 (StatFunction). Shade P Value: a test, of `FunctionType` 9
/// (TestFunction), from subtype 18 on. Its parameters are functions of the problem (`zzz_p3()`), so the curve
/// follows them (TI runs 7 to 9).
#[derive(Debug, Clone, PartialEq)]
pub struct StatCurve {
	/// `FunctionSubType`: 14 normal, 15 t, 16 χ², 17 F, 18 to 25 the tests ([`StatCurve::NAMES`]).
	pub subtype: u32,
	/// The functions that hold the parameters, in the command's order (`AutoLaunchVars`): `zzz_p3`, `zzz_p4`. A
	/// test's hold all its arguments, an empty name where one was left out.
	pub params: Vec<String>,
	/// The label, the parameters as typed after a comma and a thin space (U+2009): `normPdf(x, 0, 1)`; a test's two
	/// lines, `t = 1.7321` and `PVal = 0.2254`.
	pub label: String,
	/// Shade area: the functions that hold the bounds (`LowerBoundStr`, `UpperBoundStr`) and the bounds when drawn
	/// (`RegionEdge1`, `RegionEdge2`).
	pub shade: Option<([String; 2], [f64; 2])>,
}

impl StatCurve {
	/// Per `FunctionSubType` from 14: TI's name of it (phoenix.dll's table), the density's command, and the x axis's
	/// `LabelMode` value, text and label (run 8; F's label is inferred).
	pub const NAMES: [(&'static str, &'static str, u32, &'static str, &'static str); 12] = [
		("Auto_Normal_PDF", "normPdf", 2, "x", "x"),
		("Auto_t_PDF", "tPdf", 4, "t", "t"),
		("Auto_chi2_PDF", "χ²Pdf", 5, "Chi2", "χ²"),
		("Auto_F_PDF", "\u{F021}Pdf", 6, "F", "\u{F021}"),
		("zTest_1Sample", "zTest", 3, "z", "z"),
		("tTest_1Sample", "tTest", 4, "t", "t"),
		("zTest_2Sample", "zTest_2Samp", 3, "z", "z"),
		("tTest_2Sample", "tTest_2Samp", 4, "t", "t"),
		("zTest_1Proportion", "zTest_1Prop", 3, "z", "z"),
		("zTest_2Proportion", "zTest_2Prop", 3, "z", "z"),
		("chi2Test_GoodnessOfFit", "χ²GOF", 5, "Chi2", "χ²"),
		("FTest_2Sample", "\u{F021}Test_2Samp", 6, "F", "\u{F021}"),
	];

	/// The row of [`StatCurve::NAMES`] of a `FunctionSubType`.
	pub fn names(subtype: u32) -> Option<(&'static str, &'static str, u32, &'static str, &'static str)> {
		Self::NAMES
			.get(usize::try_from(subtype.checked_sub(14)?).ok()?)
			.copied()
	}

	/// Whether it shows a test (Shade P Value).
	pub fn is_test(&self) -> bool {
		self.subtype >= 18
	}

	/// The test's parameter that holds the alternate hypothesis; the χ² GOF test has none.
	pub fn hypothesis(&self) -> Option<&str> {
		let from_end = match self.subtype {
			24 => return None,
			// `Pooled:` follows it.
			21 => 2,
			18..=25 => 1,
			_ => return None,
		};
		let at = self.params.len().checked_sub(from_end)?;
		self.params.get(at).map(String::as_str)
	}

	/// TI's `Expression`: `normPdf(zzz_dummy,zzz_p3(),zzz_p4())`, `tTest zzz_p1(),zzz_p2(),zzz_p3(),zzz_p4()`.
	pub fn expression(&self) -> Option<String> {
		let (_, command, ..) = Self::names(self.subtype)?;
		let call = |p: &String| if p.is_empty() { String::new() } else { format!("{p}()") };
		let args: Vec<String> = self.params.iter().map(call).collect();
		let args = args.join(",");
		Some(if self.is_test() {
			format!("{command} {args}")
		} else {
			format!("{command}(zzz_dummy,{args})")
		})
	}
}

/// A movable line: the problem also stores it as the function `name` (TI's `m1`).
#[derive(Debug, Clone, PartialEq)]
pub struct Movable {
	/// The function's name.
	pub name: String,
	/// Slope; the value a vertical line stands at.
	pub m: f64,
	/// Intercept (0 while locked).
	pub b: f64,
	/// Analyze ▸ Lock Intercept at Zero (`LockIntercept`).
	pub locked: bool,
	/// Analyze ▸ Residuals ▸ Show Residual Squares (`DrawSquares` 1): the sum of squares its label shows.
	pub squares: Option<f64>,
	/// The line of a plot of one list (`UnivarX`): it stands at a value, and its variable is that number.
	pub vertical: bool,
	/// That list is on y (`UnivarY`): the line lies across the plot.
	pub on_y: bool,
	/// Display Digits of its label ([`stats_settings`]); a page alone reads as Float 6.
	pub digits: DisplayDigits,
}

impl Default for Movable {
	fn default() -> Self {
		Self {
			name: String::new(),
			m: 0.0,
			b: 0.0,
			locked: false,
			squares: None,
			vertical: false,
			on_y: false,
			digits: DisplayDigits::FloatN(6),
		}
	}
}

/// The settings the labels of fits, lines and values follow: the document's, with Display Digits of Data &
/// Statistics Settings unless that is Auto.
pub fn stats_settings(doc: &crate::Document) -> DisplaySettings {
	let mut s = doc.display_settings();
	let set = doc.setting("ds_dispdig").and_then(|v| v.trim().parse().ok());
	if let Some(n) = set.filter(|n| *n != 0) {
		let _ = s.set_mode(1, n);
	}
	s
}

impl Movable {
	/// The function's body as TI stores it (`1.8055555556*x-1.4305555556`, `1.8055555556*x` while locked).
	pub fn function(&self) -> String {
		if self.vertical {
			significant(self.m, 11)
		} else if self.locked {
			format!("{}*x", significant(self.m, 11))
		} else {
			line_text(self.m, self.b, 11, "")
		}
	}

	/// The label TI draws (`m1(x):=1.80556*x-1.43056`).
	pub fn label(&self) -> String {
		let n = |v| super::graphs::coordinate_text(v, self.digits);
		if self.vertical {
			return n(self.m);
		}
		let b = match self.b {
			_ if self.locked => String::new(),
			b if b < 0.0 => format!("-{}", n(-b)),
			b => format!("+{}", n(b)),
		};
		format!("{}(x):={}*x{b}", self.name, n(self.m))
	}
}

/// The label's second line while residual squares show (string 172).
// TI's text for a sum that overflows is not known; `undef` here.
pub fn squares_text(sum: f64) -> String {
	let v = if sum.is_finite() {
		significant(sum, 6)
	} else {
		"undef".into()
	};
	format!("Sum of squares = {v}")
}

/// A foreign page's movable lines read at most; TI's own limit is not observed.
const MAX_MOVABLES: usize = 99;

/// One axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
	/// `Orientation`: `horizontal` or `vertical`.
	pub orientation: String,
	/// `WorldMin`, `WorldMax`.
	pub range: Option<[f64; 2]>,
}

/// The plot types this crate writes, with TI's numbers (`PlotType2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotKind {
	/// The case plot of a page without variables (5).
	Case,
	/// Dot Plot (1).
	Dot,
	/// Histogram (2).
	Histogram,
	/// Box Plot (3).
	Box,
	/// Normal Probability Plot (6).
	NormalProbability,
	/// Scatter Plot (0).
	Scatter,
	/// X-Y Line Plot: a scatter plot with `LineBetweenPoints` 1.
	XyLine,
	/// Dot Chart of a string list (`galileoType` 7, `PlotType2` 1).
	DotChart,
	/// Bar Chart of a string list (8).
	BarChart,
	/// Pie Chart of a string list (9).
	PieChart,
}

impl PlotKind {
	/// TI's number (`PlotType2`).
	pub fn code(self) -> u32 {
		match self {
			PlotKind::Case => 5,
			PlotKind::Dot | PlotKind::DotChart | PlotKind::BarChart | PlotKind::PieChart => 1,
			PlotKind::Histogram => 2,
			PlotKind::Box => 3,
			PlotKind::NormalProbability => 6,
			PlotKind::Scatter | PlotKind::XyLine => 0,
		}
	}

	/// TI's number in `galileoType`: the charts' own, else `code`.
	pub fn galileo(self) -> u32 {
		match self {
			PlotKind::DotChart => 7,
			PlotKind::BarChart => 8,
			PlotKind::PieChart => 9,
			k => k.code(),
		}
	}

	/// Plots of two numeric lists.
	pub fn two_lists(self) -> bool {
		matches!(self, PlotKind::Scatter | PlotKind::XyLine)
	}

	/// Charts of a string list.
	pub fn chart(self) -> bool {
		matches!(self, PlotKind::DotChart | PlotKind::BarChart | PlotKind::PieChart)
	}

	/// The kind of a `galileoType` number.
	pub fn from_code(n: u32) -> Option<PlotKind> {
		[
			PlotKind::Case,
			PlotKind::Dot,
			PlotKind::Histogram,
			PlotKind::Box,
			PlotKind::NormalProbability,
			PlotKind::Scatter,
			PlotKind::DotChart,
			PlotKind::BarChart,
			PlotKind::PieChart,
		]
		.into_iter()
		.find(|k| k.galileo() == n)
	}

	/// `PlotType`'s text: the number after `>`, except 1 for the normal probability plot and the charts (as TI
	/// writes it).
	fn text(self) -> &'static str {
		match self {
			PlotKind::Case | PlotKind::Scatter | PlotKind::XyLine => ">0",
			PlotKind::Dot
			| PlotKind::NormalProbability
			| PlotKind::DotChart
			| PlotKind::BarChart
			| PlotKind::PieChart => ">1",
			PlotKind::Histogram => ">2",
			PlotKind::Box => ">3",
		}
	}

	/// The width of the vertical axis band (handheld pixels).
	fn band(self, split: bool) -> u32 {
		match self {
			PlotKind::Histogram | PlotKind::BarChart => 40,
			PlotKind::NormalProbability => 61,
			// TI sizes the band to the widest y label; 48 fits two-digit labels.
			PlotKind::Scatter | PlotKind::XyLine => 48,
			_ if split => 41,
			_ => 20,
		}
	}
}

/// Analyze ▸ Regression: TI's twelve fits, in menu order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regression {
	/// Linear (mx+b), `LinRegMx`.
	LinearMx,
	/// Linear (a+bx), `LinRegBx`.
	LinearBx,
	/// Median-Median, `MedMed`.
	MedianMedian,
	/// Quadratic, `QuadReg`.
	Quadratic,
	/// Cubic, `CubicReg`.
	Cubic,
	/// Quartic, `QuartReg`.
	Quartic,
	/// Power, `PowerReg`.
	Power,
	/// Exponential, `ExpReg`.
	Exponential,
	/// Logarithmic, `LnReg`.
	Logarithmic,
	/// Sinusoidal, `SinReg`.
	Sinusoidal,
	/// Logistic (d=0), `Logistic`.
	Logistic,
	/// Logistic (d≠0), `LogisticD`.
	LogisticD,
}

impl Regression {
	/// All, in menu order.
	pub const ALL: [Regression; 12] = [
		Regression::LinearMx,
		Regression::LinearBx,
		Regression::MedianMedian,
		Regression::Quadratic,
		Regression::Cubic,
		Regression::Quartic,
		Regression::Power,
		Regression::Exponential,
		Regression::Logarithmic,
		Regression::Sinusoidal,
		Regression::Logistic,
		Regression::LogisticD,
	];

	/// The name after Show and Hide in TI's menu.
	pub fn name(self) -> &'static str {
		[
			"Linear (mx+b)",
			"Linear (a+bx)",
			"Median-Median",
			"Quadratic",
			"Cubic",
			"Quartic",
			"Power",
			"Exponential",
			"Logarithmic",
			"Sinusoidal",
			"Logistic (d=0)",
			"Logistic (d\u{2260}0)",
		][self as usize]
	}

	/// TI's statistics command.
	pub fn command(self) -> &'static str {
		[
			"LinRegMx",
			"LinRegBx",
			"MedMed",
			"QuadReg",
			"CubicReg",
			"QuartReg",
			"PowerReg",
			"ExpReg",
			"LnReg",
			"SinReg",
			"Logistic",
			"LogisticD",
		][self as usize]
	}

	/// `FunctionSubType`: its value and text (phoenix.dll's table, tns-format 7.8).
	fn subtype(self) -> (u32, &'static str) {
		match self {
			Regression::LinearMx => (1, "LeastSquares_mx"),
			Regression::LinearBx => (2, "LeastSquares_bx"),
			Regression::MedianMedian => (3, "Median-Median"),
			Regression::Quadratic => (4, "Quadratic"),
			Regression::Cubic => (5, "Cubic"),
			Regression::Quartic => (6, "Quartic"),
			Regression::Power => (7, "Power"),
			Regression::Exponential => (8, "Exponential"),
			Regression::Logarithmic => (9, "Logarithmic"),
			Regression::Sinusoidal => (10, "Sinusoidal"),
			Regression::LogisticD => (11, "Logistic"),
			Regression::Logistic => (12, "Logistic_d0"),
		}
	}

	/// TI's equation text (`TextLine1` after `y = `, run 5): `{a}` is the `stat.a` value as TI shows a number
	/// (`3.`, `−1.66667`), `{-b}` its negation.
	pub fn template(self) -> &'static str {
		match self {
			Regression::LinearMx | Regression::MedianMedian => "{m}*x+{b}",
			Regression::LinearBx => "{a}+{b}*x",
			Regression::Quadratic => "{a}*x^2+{b}*x+{c}",
			Regression::Cubic => "{a}*x^3+{b}*x^2+{c}*x+{d}",
			Regression::Quartic => "{a}*x^4+{b}*x^3+{c}*x^2+{d}*x+{e}",
			Regression::Power => "{a}*x^({b})",
			Regression::Exponential => "{a}*({b})^x",
			Regression::Logarithmic => "{a}+{b}*ln(x)",
			Regression::Sinusoidal => "{a}*sin({b}*x+{c})+{d}",
			Regression::Logistic => "{c}/(1.+{a}*\u{F03F}^({-b}*x))",
			Regression::LogisticD => "{c}/(1.+{a}*\u{F03F}^({-b}*x))+{d}",
		}
	}

	/// The fit of a `FunctionSubType` value.
	pub fn from_subtype(value: u32) -> Option<Regression> {
		Regression::ALL.into_iter().find(|r| r.subtype().0 == value)
	}
}

/// A list on an axis.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisVar {
	/// The list's name.
	pub name: String,
	/// Its categories in TI's order (sorted); empty for a numeric list.
	pub categories: Vec<String>,
}

/// What a page plots, as the edit writes it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotSpec {
	/// The list on the x axis (`None`: the case plot): numeric, or a string list for a chart.
	pub x: Option<AxisVar>,
	/// The list on the y axis: a string list splits the plot by category, a numeric one makes a scatter plot.
	pub y: Option<AxisVar>,
	/// The plot type.
	pub kind: PlotKind,
	/// World range of the horizontal axis.
	pub x_range: Option<[f64; 2]>,
	/// World range of the vertical axis.
	pub y_range: Option<[f64; 2]>,
	/// Histogram bins: width, first edge, alignment.
	pub bins: Option<[f64; 3]>,
	/// Normal probability plot: mean and sample standard deviation of the data.
	pub normal: Option<[f64; 2]>,
}

/// Changes to a Data & Statistics page.
#[derive(Debug, Clone, PartialEq)]
pub enum DataStatsEdit {
	/// Plots lists: the variables on the axes, the plot type and the axis ranges, as TI writes them after a click on
	/// an axis or a Plot Type item. Takes off the movable lines and fits, except between a scatter plot and an X-Y
	/// line plot of the same lists, as TI.
	Plot(PlotSpec),
	/// Lists & Spreadsheet's Summary Plot: a histogram, bar chart or pie chart whose bars are the sums of a numeric
	/// list.
	Summary {
		/// The list on x, or for a lying histogram on y, with the bins and the window of the sums.
		plot: PlotSpec,
		/// The summary list.
		list: String,
	},
	/// Analyze ▸ Regression ▸ Show …: a fit of the scatter plot of `x` and `y`, with the equation and r² the
	/// statistics command gave. Fits add up, as in TI; the same fit again replaces its own.
	Regression {
		/// The fit.
		fit: Regression,
		/// The list on x.
		x: String,
		/// The list on y.
		y: String,
		/// The right side of the equation, six significant digits (`1.47024*x+2.72024`).
		equation: String,
		/// `r² = 0.743142` or `R² = …`, for the fits that have one.
		r2: Option<String>,
	},
	/// Analyze ▸ Regression ▸ Hide …: takes the fit off.
	HideRegression(Regression),
	/// Analyze ▸ Add Movable Line, a drag or Lock Intercept at Zero: the line of that name, else a new one after the
	/// others, as TI adds them (run 5).
	MovableLine(Movable),
	/// Analyze ▸ Remove Movable Line.
	RemoveMovableLine(String),
	/// Analyze ▸ Residuals ▸ Show Residual Squares (`Some`: the sum of squares) or Hide on a fit shown.
	FitSquares {
		/// The fit.
		fit: Regression,
		/// The sum its label shows, or none to hide the squares.
		sum: Option<f64>,
	},
	/// Analyze ▸ Plot Value or Plot Function on a plot of a numeric list: the element of that name, else a new one
	/// after the others (run 6).
	Plotted(Plotted),
	/// Analyze ▸ Remove Plotted Value or Remove Plotted Function (strings 35 and 36): the variable stays (run 6).
	RemovePlotted(String),
	/// Analyze ▸ Residuals ▸ Show Residual Plot (`Some`: whose residuals, and the range of its axis) or Hide Residual
	/// Plot on a scatter plot.
	ResidualPlot(Option<(ResidualTarget, [f64; 2])>),
	/// Plot Properties ▸ Show All Labels (true) or Hide All Labels (strings 214 and 215) on a bar or pie chart.
	AllLabels(bool),
	/// Plot Properties ▸ Extend Box Plot Whiskers (true) or Show Box Plot Outliers.
	ExtendWhiskers(bool),
	/// Plot Properties ▸ Histogram Properties ▸ Histogram Scale: what the vertical axis counts, and its top.
	Scale(HistogramScale, f64),
	/// Plot Properties ▸ Histogram Properties ▸ Bin Settings ▸ Variable Bin Width: the list of boundaries and the first
	/// of them. Takes the normal PDF off, as TI.
	BinList(String, f64),
	/// Analyze ▸ Show Normal PDF on a histogram (`Some`) or Hide Normal PDF.
	NormalPdf(Option<NormalPdf>),
	/// Analyze ▸ Shade Under Function between two edges, or Remove Shaded Region.
	Shade(ShadeTarget, Option<[f64; 2]>),
	/// Color ▸ Line Color or Fill Color: the palette's colour `name` for a line, a region or a list. A list has it on all
	/// pages of the problem.
	Colour {
		/// What is coloured.
		of: Coloured,
		/// The palette's name (`Navy` … `Black`).
		name: String,
	},
	/// Set Caption on the case plot: the list whose values label the cases.
	Caption(String),
	/// Puts a picture behind the plot, in place of the one there ([`crate::Edit::AddImage`] adds its attachment).
	AddImage {
		/// The attachment's name.
		name: String,
		/// Its width and height in pixels.
		size: (u32, u32),
		/// x, y, width and height as parts of the page.
		at: [f64; 4],
	},
	/// Moves or resizes a picture.
	PlaceImage {
		/// Its index in [`DataStats::images`].
		index: usize,
		/// x, y, width and height as parts of the page.
		at: [f64; 4],
	},
	/// Takes a picture off the page.
	RemoveImage(usize),
	/// Actions ▸ Insert Text, Hide Text and Show Text (`Some`), or Remove: the text with this number.
	Text(u32, Option<UserText>),
	/// Actions ▸ Sort: the order, and the categories in it as places in alphabetical order.
	Sort(Sort, Vec<usize>),
	/// Plot Properties ▸ Split Categories by Variable (`Some`) or Remove Split Variable on a dot chart or bar chart,
	/// and the top of a bar chart's axis with it. The categories go back to alphabetical order.
	Split(Option<AxisVar>, f64),
	/// Window / Zoom: the world range of the horizontal and of the vertical axis, `None` for one that keeps its own.
	Window([Option<[f64; 2]>; 2]),
	/// Plot Properties ▸ Histogram Properties ▸ Bin Settings ▸ Equal Bin Width: the histogram's bins and the window
	/// that shows them.
	Bins {
		/// Width, first edge and alignment.
		bins: [f64; 3],
		/// World range of the horizontal axis.
		x_range: [f64; 2],
		/// World range of the vertical (frequency) axis.
		y_range: [f64; 2],
	},
	/// Draw in a Lists & Spreadsheet statistics dialog: the page shows `curve` alone in `window` (`[xmin, xmax,
	/// ymin, ymax]`), as TI writes a new page for it (run 8).
	Curve {
		/// The curve.
		curve: StatCurve,
		/// The window.
		window: [f64; 4],
	},
}

/// Actions ▸ Sort: the order of the categories along their axis (`sortOrder`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
	/// Alpha Order (0).
	#[default]
	Alpha,
	/// List Order (1): as the list first names them.
	List,
	/// Value Order (3): the one with the most cases first.
	Value,
}

/// The normal density over a histogram: a `PlotElement` of `FunctionType` 8, `FunctionSubType` 13 (run 9).
#[derive(Debug, Clone, PartialEq)]
pub struct NormalPdf {
	/// The mean of the data.
	pub mean: f64,
	/// Their sample standard deviation.
	pub sd: f64,
	/// What the label multiplies the density by: `9*`, `100*`, or nothing.
	pub factor: String,
}

impl NormalPdf {
	/// TI's label: `9*normPdf(x,3.66667,2.64575)`.
	pub fn label(&self) -> String {
		format!(
			"{}normPdf(x,{},{})",
			self.factor,
			significant(self.mean, 6),
			significant(self.sd, 6)
		)
	}

	fn element(&self, ns: &Ns) -> Element {
		// Twelve digits and U+F000, TI's exponent sign.
		let number = |v: f64| {
			let s = format!("{v:.11e}");
			let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
			let sign = if e.starts_with('-') { "" } else { "+" };
			format!("{}\u{F000}{sign}{e}", m.trim_end_matches('0').trim_end_matches('.'))
		};
		let label = self.label();
		// TI's text box ends at the page's right edge.
		let left = (318 - label.chars().count() as i64 * 37 / 5).max(0).to_string();
		let kind = |local: &str, value: &str, text: &str| ns.text_element(local, text).attr_with("value", value);
		Element::new(&ns.name("PlotElement"))
			.attr_with("ElementType", "Function")
			.child_with(kind("FunctionType", "8", "StatFunction"))
			.child_with(kind("FunctionSubType", "13", "Normal_PDF"))
			.child_with(Element::new(&ns.name("Association")))
			.child_with(ns.text_element(
				"Expression",
				&format!("normPdf(x,{},{})", number(self.mean), number(self.sd)),
			))
			.child_with(ns.text_element("IndependentVar", "x"))
			.child_with(ns.text_element("Orientation", "horizontal"))
			.child_with(text_display(ns, [&left, "125", "318", "146"], &[("TextLine1", label)]))
			.child_with(ns.text_element("TextFixed", "1"))
			.child_with(ns.text_element("DrawSquares", "0"))
			.child_with(ns.text_element("ColorPlotLine", "65536"))
	}
}

/// TI's colours of categories, in their order (run 4); numeric lists take the first.
// TI's colour of an eighth category is not observed; the colours repeat here.
pub const CATEGORY_COLOURS: [u32; 7] = [0x1E91FF, 0xFF9A33, 0x008100, 0xFF0100, 0xFFFE00, 0xFF01FF, 0x0001FF];

/// A DataGrapher number: `0.00000`, `1.000000000000000E+00000`, minus as `-` or U+2212.
pub fn parse_number(s: &str) -> Option<f64> {
	s.trim().replace('\u{2212}', "-").parse().ok()
}

/// A number as DataGrapher writes it: `%.15E` with five exponent digits, zero as `0.00000`.
pub fn dg_number(v: f64) -> String {
	if v == 0.0 || !v.is_finite() {
		return "0.00000".into();
	}
	let s = format!("{v:.15e}");
	let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
	let exp: i32 = exp.parse().unwrap_or(0);
	let esign = if exp < 0 { '-' } else { '+' };
	format!("{mantissa}E{esign}{:05}", exp.abs())
}

/// A number with at most `digits` significant digits, trailing zeros dropped, U+2212 for minus.
pub fn significant(v: f64, digits: usize) -> String {
	if v == 0.0 || !v.is_finite() {
		return "0".into();
	}
	let decimals = (digits as i32 - 1 - v.abs().log10().floor() as i32).max(0) as usize;
	nspire_plot::number(v, decimals)
}

/// The fit of a `PlotElement`, if it is one (`FunctionType` 7).
fn fit_of(e: &Element, ns: &Ns) -> Option<Regression> {
	let value = |local: &str| -> Option<u32> { ns.child(e, local)?.attr("value")?.trim().parse().ok() };
	(value("FunctionType")? == 7)
		.then(|| value("FunctionSubType"))
		.flatten()
		.and_then(Regression::from_subtype)
}

/// The distribution curve of a `PlotElement`, if it is one (`FunctionType` 8).
fn curve_of(e: &Element, ns: &Ns) -> Option<StatCurve> {
	let value = |local: &str| -> Option<u32> { ns.child(e, local)?.attr("value")?.trim().parse().ok() };
	let line = |local: &str| ns.child(e, "TextDisplay").and_then(|d| ns.text(d, local));
	match value("FunctionType")? {
		8 if !is_normal_pdf(e, ns) => {}
		9 => {
			// A test's parameters are the calls after the command's name.
			let expression = ns.text(e, "Expression")?;
			let (_, args) = expression.trim().split_once(' ')?;
			return Some(StatCurve {
				subtype: value("FunctionSubType").filter(|s| (18..=25).contains(s))?,
				params: args
					.split(',')
					.map(|a| a.trim().trim_end_matches("()").to_owned())
					.collect(),
				label: [line("TextLine1"), line("TextLine2")]
					.into_iter()
					.flatten()
					.collect::<Vec<_>>()
					.join("\n"),
				shade: None,
			});
		}
		_ => return None,
	}
	let shade = ns.child(e, "ShadedRegion").and_then(|r| {
		let edge = |k: &str| ns.text(r, k).and_then(|t| parse_number(&t));
		let name = |k: &str| ns.text(r, k).map(|t| t.trim().to_owned());
		Some((
			[name("LowerBoundStr")?, name("UpperBoundStr")?],
			[edge("RegionEdge1")?, edge("RegionEdge2")?],
		))
	});
	Some(StatCurve {
		subtype: value("FunctionSubType")?,
		params: ns
			.text(e, "AutoLaunchVars")
			.unwrap_or_default()
			.split(',')
			.map(str::trim)
			.filter(|p| !p.is_empty())
			.map(str::to_owned)
			.collect(),
		label: line("TextLine1").unwrap_or_default(),
		shade,
	})
}

/// Show Normal PDF's `PlotElement`: `FunctionType` 8, `FunctionSubType` 13.
fn is_normal_pdf(e: &Element, ns: &Ns) -> bool {
	let is = |local: &str, v: &str| {
		ns.child(e, local)
			.and_then(|t| t.attr("value"))
			.as_deref()
			.map(str::trim)
			== Some(v)
	};
	is("FunctionType", "8") && is("FunctionSubType", "13")
}

/// The movable lines of a `DG_PLOT`, in page order.
fn movable_lines<'a>(p: &'a Element, ns: &'a Ns) -> impl Iterator<Item = &'a Element> {
	ns.children(p, "PlotLine")
		.filter(|l| matches!(l.attr("type").as_deref(), Some("Movable" | "UnivarX" | "UnivarY")))
}

/// Whose residuals a scatter plot's `ResidualTarget` names: `movableIndex` is a line's place, else `functionType` with
/// a fit's `functionSubType` or a function's `functionIndex`, its place among the plotted functions. Places count from
/// 1 (runs 6 and 7).
fn residual_of(p: &Element, ns: &Ns) -> Option<ResidualTarget> {
	let t = ns.child(ns.child(p, "PlotInstance")?, "ResidualTarget")?;
	let n = |k: &str| t.attr(k)?.trim().parse::<usize>().ok();
	if let Some(i) = n("movableIndex").filter(|i| *i > 0) {
		let line = movable_lines(p, ns).nth(i - 1)?;
		return ns
			.text(line, "SymName")
			.filter(|n| crate::sym::valid_name(n))
			.map(ResidualTarget::Line);
	}
	match n("functionType")? {
		7 => Regression::from_subtype(u32::try_from(n("functionSubType")?).ok()?).map(ResidualTarget::Fit),
		6 => plotted_in(p, ns)
			.into_iter()
			.filter(|q| q.function)
			.nth(n("functionIndex")?.checked_sub(1)?)
			.map(|q| ResidualTarget::Function(q.name)),
		_ => None,
	}
}

/// The attributes of `ResidualTarget` for `target`, if the plot shows it: `movableIndex`, `functionType`,
/// `functionSubType` and `functionIndex`.
fn residual_place(p: &Element, ns: &Ns, target: &ResidualTarget) -> Option<[usize; 4]> {
	match target {
		ResidualTarget::Line(name) => movable_lines(p, ns)
			.position(|l| ns.text(l, "SymName").is_some_and(|n| crate::sym::same_name(&n, name)))
			.map(|i| [i + 1, 0, 0, 0]),
		ResidualTarget::Fit(fit) => ns
			.children(p, "PlotElement")
			.any(|e| fit_of(e, ns) == Some(*fit))
			.then(|| [0, 7, fit.subtype().0 as usize, 1]),
		ResidualTarget::Function(name) => plotted_in(p, ns)
			.iter()
			.filter(|q| q.function)
			.position(|q| crate::sym::same_name(&q.name, name))
			.map(|i| [0, 6, 0, i + 1]),
	}
}

/// The line, fit or function added last, which TI's residual plot falls back to when its own goes (run 6).
fn newest_target(p: &Element, ns: &Ns) -> Option<ResidualTarget> {
	let function = |e: &Element| {
		let q = plotted_in(p, ns);
		let name = ns.text(e, "Expression")?;
		q.into_iter()
			.find(|q| q.function && name.starts_with(&q.lhs()))
			.map(|q| ResidualTarget::Function(q.name))
	};
	ns.children(p, "PlotElement")
		.filter_map(|e| fit_of(e, ns).map(ResidualTarget::Fit).or_else(|| function(e)))
		.last()
		.or_else(|| {
			movable_lines(p, ns)
				.filter_map(|l| ns.text(l, "SymName"))
				.last()
				.map(ResidualTarget::Line)
		})
}

/// The bands of a scatter plot with its residual plot (`true`) or without: the plot's bottom and left, and the
/// horizontal axis band, 42 high. TI gives the residual plot the page's foot (runs 6 and 7: 143 to 212).
fn residual_bands(graph: &mut Element, ns: &Ns, on: bool) -> Result<(), Error> {
	let [foot, left, top, bottom] = if on {
		["212", "52", "101", "143"]
	} else {
		["170", "48", "170", "212"]
	};
	let plot = need(graph, ns, "DG_PLOT")?;
	put(plot, ns, "bottom", foot, &["top"]);
	put(plot, ns, "left", left, &["bottom"]);
	let axes = graph
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.filter(|e| ns.is(e, "DG_AXIS"));
	for (i, axis) in axes.take(2).enumerate() {
		if i == 0 {
			put(axis, ns, "top", top, &["AXIS_DATA"]);
			put(axis, ns, "bottom", bottom, &["top"]);
			put(axis, ns, "left", left, &["bottom"]);
			put(axis, ns, "AxisMin", left, &["right"]);
		} else {
			put(axis, ns, "bottom", foot, &["top"]);
			put(axis, ns, "right", left, &["left"]);
			put(axis, ns, "AxisMax", foot, &["AxisMin"]);
		}
	}
	Ok(())
}

/// Shows the residual plot of `target` (keeping the axis range the page has when `range` is none) or takes it off.
fn set_residual(
	graph: &mut Element,
	ns: &Ns,
	target: Option<ResidualTarget>,
	range: Option<[f64; 2]>,
) -> Result<(), Error> {
	let plot = need(graph, ns, "DG_PLOT")?;
	let had = ns
		.child(plot, "PlotInstance")
		.is_some_and(|i| ns.child(i, "ResidualTarget").is_some());
	let place = target.map(|t| residual_place(plot, ns, &t).ok_or_else(|| invalid("the page does not show this line")));
	let place = place.transpose()?;
	let instance = need(plot, ns, "PlotInstance")?;
	match place {
		Some(place) => {
			let mut e = Element::new(&ns.name("ResidualTarget"));
			for (k, v) in ["movableIndex", "functionType", "functionSubType", "functionIndex"]
				.into_iter()
				.zip(place)
			{
				e = e.attr_with(k, &v.to_string());
			}
			remove(instance, ns, "ResidualTarget");
			insert(instance, ns, e.closed(), &["LegendHasDragged"]);
			if let Some([lo, hi]) = range {
				put(instance, ns, "ResidualAxisMin", &dg_number(lo), &["ResidualTarget"]);
				put(instance, ns, "ResidualAxisMax", &dg_number(hi), &["ResidualAxisMin"]);
			}
		}
		None => {
			for local in ["ResidualTarget", "ResidualAxisMin", "ResidualAxisMax"] {
				remove(instance, ns, local);
			}
		}
	}
	if had != place.is_some() {
		residual_bands(graph, ns, place.is_some())?;
	}
	Ok(())
}

/// The plotted values and functions of a `DG_PLOT`.
fn plotted_in(p: &Element, ns: &Ns) -> Vec<Plotted> {
	ns.children(p, "PlotElement")
		.filter_map(|e| {
			let ty: u32 = ns.child(e, "FunctionType")?.attr("value")?.trim().parse().ok()?;
			let function = match ty {
				4 => false,
				6 => true,
				_ => return None,
			};
			let expression = ns.text(e, "Expression")?;
			let (lhs, rhs) = expression.split_once(":=")?;
			let name = lhs.split('(').next()?.trim();
			let shown = ns
				.child(e, "TextDisplay")
				.and_then(|d| ns.text(d, "TextLine1"))
				.and_then(|t| t.split_once(":=").map(|(_, r)| r.to_owned()))
				.unwrap_or_else(|| rhs.trim().to_owned());
			crate::sym::valid_name(name).then(|| Plotted {
				name: name.to_owned(),
				expression: rhs.trim().to_owned(),
				shown,
				function,
			})
		})
		.collect()
}

/// A plotted value or function as TI writes it (run 6): its label box where TI first placed it, editable.
// TI places the label anew by the value's line (`TextPositioned` 0); the app writes run 6's first place.
fn plotted_element(ns: &Ns, p: &Plotted, on_y: bool) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let place = if p.function {
		["185", "80", "254", "101"]
	} else if on_y {
		["153", "102", "204", "123"]
	} else {
		["195", "40", "238", "61"]
	};
	let mut text = text_display(ns, place, &[("TextLine1", p.label())]);
	put(&mut text, ns, "TextEditable", "1", &[]);
	let (kind, ty) = if p.function {
		("Function", "UserFunction")
	} else {
		("value", "UserValue")
	};
	let mut e = Element::new(&ns.name("PlotElement"))
		.attr_with("ElementType", kind)
		.child_with(t("FunctionType", ty).attr_with("value", &p.function_type().to_string()))
		.child_with(Element::new(&ns.name("Association")))
		.child_with(t("Expression", &format!("{} := {}", p.lhs(), p.expression)));
	if p.function {
		e = e.child_with(t("IndependentVar", "x"));
	}
	e.child_with(t("Orientation", if on_y { "vertical" } else { "horizontal" }))
		.child_with(text)
		.child_with(t("TextFixed", "0"))
		.child_with(t("DrawSquares", "0"))
		.child_with(t("ColorPlotLine", "65536"))
}

/// A distribution curve as TI writes it (runs 7 and 8); its label box where TI first placed it on a full page.
fn curve_element(ns: &Ns, curve: &StatCurve) -> Result<Element, Error> {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let (Some((name, ..)), Some(expression)) = (StatCurve::names(curve.subtype), curve.expression()) else {
		return Err(invalid(format!("no distribution curve of subtype {}", curve.subtype)));
	};
	let test = curve.is_test();
	let names: Vec<&str> = curve
		.params
		.iter()
		.map(String::as_str)
		.filter(|p| !(test && p.is_empty()))
		.collect();
	let bounds: Vec<&str> = curve
		.shade
		.iter()
		.flat_map(|(b, _)| b.iter().map(String::as_str))
		.collect();
	if !names.iter().chain(&bounds).all(|n| crate::sym::valid_name(n)) {
		return Err(invalid("a curve's parameter is not a variable name"));
	}
	super::check_text(&curve.label)?;
	let lines: Vec<(&str, String)> = ["TextLine1", "TextLine2"]
		.into_iter()
		.zip(curve.label.lines().map(str::to_owned))
		.collect();
	let place = if test {
		["64", "0", "157", "48"]
	} else {
		["189", "97", "255", "118"]
	};
	let mut text = text_display(ns, place, &lines);
	put(&mut text, ns, "TextPersistent", "1", &[]);
	if test {
		put(&mut text, ns, "AutoPlacementDisabled", "1", &[]);
	}
	let (value, kind) = if test {
		("9", "TestFunction")
	} else {
		("8", "StatFunction")
	};
	let mut e = Element::new(&ns.name("PlotElement"))
		.attr_with("ElementType", "Function")
		.child_with(t("FunctionType", kind).attr_with("value", value))
		.child_with(t("FunctionSubType", name).attr_with("value", &curve.subtype.to_string()))
		.child_with(Element::new(&ns.name("Association")))
		.child_with(t("Expression", &expression));
	if !test {
		e = e
			.child_with(t("IndependentVar", "zzz_dummy"))
			.child_with(t("AutoLaunchVars", &names.join(",")));
	} else if let Some(h) = curve.hypothesis().filter(|h| !h.is_empty()) {
		e = e.child_with(t("Hypothesis", &format!("{h}()")));
	}
	let mut e = e
		.child_with(t("Orientation", "horizontal"))
		.child_with(text)
		.child_with(t("TextFixed", "1"))
		.child_with(t("DrawSquares", "0"))
		.child_with(t("ColorPlotLine", "65536"));
	if let Some((bounds, edges)) = &curve.shade {
		e = e.child_with(shade::region(ns, *edges, Some(bounds)));
	}
	Ok(e)
}

/// Shows `curve` alone on the page, as [`DataStatsEdit::Curve`]: TI's full-page sizes (it sizes a smaller pane anew
/// on opening), no lists on the axes.
fn curve_page(w: &mut Element, ns: &Ns, curve: &StatCurve, window: [f64; 4]) -> Result<(), Error> {
	let Some((_, _, mode, mode_text, label)) = StatCurve::names(curve.subtype) else {
		return Err(invalid(format!("no distribution curve of subtype {}", curve.subtype)));
	};
	if !window.iter().all(|v| v.is_finite()) || window[0] >= window[1] || window[2] >= window[3] {
		return Err(invalid("a curve's window is empty"));
	}
	let element = curve_element(ns, curve)?;
	let graph = need(need(w, ns, "DG_WIDGET")?, ns, "DG_GRAPH")?;
	remove(graph, ns, "XAttr");
	remove(graph, ns, "YAttr");
	let plot = need(graph, ns, "DG_PLOT")?;
	let ty = need(plot, ns, "PlotType")?;
	ty.set_attr("galileoType", "4");
	ty.children = vec![Node::Text(">4".into())];
	put(plot, ns, "PlotType2", "4", &["PlotType"]);
	put(plot, ns, "bottom", "170", &["top"]);
	put(plot, ns, "left", "60", &["bottom"]);
	for old in [
		"WhiskerType",
		"Histogram",
		"PlotElement",
		"PlotLine",
		"LineBetweenPoints",
		"allLabelsShowing",
		"PlotInstance",
	] {
		remove(plot, ns, old);
	}
	put(plot, ns, "ShowMoveableLine", "0", &["ShowLeastSquareLine"]);
	insert(plot, ns, element, &["ShowMoveableLine"]);
	let mut axes: Vec<&mut Element> = graph
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.filter(|e| ns.is(e, "DG_AXIS"))
		.collect();
	let [h, v] = axes.as_mut_slice() else {
		return Err(structure("Data & Statistics page without its two axes"));
	};
	put(h, ns, "top", "170", &["AXIS_DATA"]);
	put(h, ns, "left", "60", &["bottom"]);
	put(h, ns, "AxisMin", "60", &["right"]);
	put(v, ns, "bottom", "170", &["top"]);
	put(v, ns, "right", "60", &["left"]);
	put(v, ns, "AxisMax", "170", &["AxisMin"]);
	for (axis, [lo, hi], (mode, text, label)) in [
		(h, [window[0], window[1]], (mode, mode_text, label)),
		(v, [window[2], window[3]], (1, "Density", "Density")),
	] {
		put(axis, ns, "WorldMin", &dg_number(lo), &["AxisMax"]);
		put(axis, ns, "WorldMax", &dg_number(hi), &["WorldMin"]);
		put(axis, ns, "LockedZero", "0", &["WorldMax"]);
		put(axis, ns, "FrequencyAxis", "0", &["LockedZero"]);
		put(axis, ns, "TicsEnabled", "1", &["FrequencyAxis"]);
		put(axis, ns, "ScaleMode", "3", &["TicsEnabled"]);
		put(axis, ns, "ScaleMode2", "3", &["ScaleMode"]);
		put(axis, ns, "ScaleMode3", "5", &["ScaleMode2"]);
		put(axis, ns, "LabelMode", text, &["ScaleMode3"]);
		need(axis, ns, "LabelMode")?.set_attr("value", &mode.to_string());
		put(axis, ns, "Label", label, &["LabelMode"]);
	}
	Ok(())
}

pub(crate) fn read(w: &Element, ns: &Ns) -> DataStats {
	let root = ns.child(w, "DG_WIDGET");
	let graph = root.and_then(|r| ns.child(r, "DG_GRAPH"));
	let num = |e: &Element, k: &str| ns.text(e, k).and_then(|t| parse_number(&t));
	let mut plots = Vec::new();
	let mut axes = Vec::new();
	if let Some(g) = graph {
		for p in ns.children(g, "DG_PLOT") {
			let mut exprs = Vec::new();
			all_named(p, "Expression", &mut exprs);
			let world = (|| {
				Some([
					num(p, "MinWorldX")?,
					num(p, "MaxWorldX")?,
					num(p, "MinWorldY")?,
					num(p, "MaxWorldY")?,
				])
			})();
			plots.push(Plot {
				kind: ns.text(p, "PlotType"),
				plot_type: ns
					.child(p, "PlotType")
					.and_then(|t| t.attr("galileoType"))
					.and_then(|t| t.trim().parse().ok())
					.or_else(|| ns.text(p, "PlotType2").and_then(|t| t.trim().parse().ok())),
				caption: ns.text(p, "Caption"),
				expressions: exprs.into_iter().map(Element::text).collect(),
				world,
				lines: ns.text(p, "LineBetweenPoints").is_some_and(|t| t.trim() == "1"),
				movables: movable_lines(p, ns)
					.filter_map(|l| {
						Some(Movable {
							name: ns.text(l, "SymName").filter(|n| crate::sym::valid_name(n))?,
							m: num(l, "Slope").filter(|v| v.is_finite())?,
							b: num(l, "Intercept").filter(|v| v.is_finite())?,
							locked: ns.text(l, "LockIntercept").is_some_and(|t| t.trim() == "1"),
							squares: ns.text(l, "DrawSquares").is_some_and(|t| t.trim() == "1").then(|| {
								ns.child(l, "TextDisplay")
									.and_then(|d| ns.text(d, "TextLine2"))
									.and_then(|t| t.rsplit_once("= ").and_then(|(_, v)| parse_number(v)))
									.filter(|v| v.is_finite())
									.unwrap_or(0.0)
							}),
							vertical: matches!(l.attr("type").as_deref(), Some("UnivarX" | "UnivarY")),
							on_y: l.attr("type").as_deref() == Some("UnivarY"),
							..Movable::default()
						})
					})
					.take(MAX_MOVABLES)
					.collect(),
				fit_squares: ns
					.children(p, "PlotElement")
					.filter(|e| ns.text(e, "DrawSquares").is_some_and(|t| t.trim() == "1"))
					.filter_map(|e| fit_of(e, ns))
					.fold(Vec::new(), |mut v, f| {
						if !v.contains(&f) {
							v.push(f);
						}
						v
					}),
				// One entry per fit (at most 12), whatever a foreign page repeats.
				regressions: ns.children(p, "PlotElement").filter_map(|e| fit_of(e, ns)).fold(
					Vec::new(),
					|mut v, f| {
						if !v.contains(&f) {
							v.push(f);
						}
						v
					},
				),
				curves: ns.children(p, "PlotElement").filter_map(|e| curve_of(e, ns)).collect(),
				plotted: plotted_in(p, ns),
				bins: ns.child(p, "Histogram").and_then(|h| {
					Some([
						num(h, "BinWidth").filter(|w| *w > 0.0 && w.is_finite())?,
						num(h, "BinEdge").filter(|v| v.is_finite())?,
						num(h, "BinAlignment").filter(|v| v.is_finite())?,
					])
				}),
				bin_list: ns
					.child(p, "Histogram")
					.and_then(|h| ns.text(h, "BinRanges"))
					.map(|t| t.trim().to_owned())
					.filter(|t| crate::sym::valid_name(t)),
				scale: ns
					.children(g, "DG_AXIS")
					.find(|a| {
						let lies = ns.child(p, "Histogram").and_then(|h| ns.text(h, "Orientation"));
						let lies = lies.is_some_and(|t| t.trim() == "0");
						a.attr("Orientation").as_deref() == Some(if lies { "horizontal" } else { "vertical" })
					})
					.and_then(|a| ns.text(a, "ScaleMode"))
					.and_then(|t| HistogramScale::ALL.get(t.trim().parse::<usize>().ok()?).copied())
					.unwrap_or_default(),
				summary: ns
					.text(p, "FreqAttr")
					.map(|t| t.trim().to_owned())
					.filter(|t| crate::sym::valid_name(t)),
				extended: ns.text(p, "WhiskerType").is_some_and(|t| t.trim() == "0"),
				// TI also writes 1 on pages in alphabetical order; those have no cells.
				sort: match ns.text(p, "sortOrder").as_deref().map(str::trim) {
					_ if !ns.children(g, "DG_AXIS").any(|a| ns.child(a, "AxisCell").is_some()) => Sort::Alpha,
					Some("1") => Sort::List,
					Some("3") => Sort::Value,
					_ => Sort::Alpha,
				},
				normal_pdf: ns.children(p, "PlotElement").find(|e| is_normal_pdf(e, ns)).map(|e| {
					ns.child(e, "TextDisplay")
						.and_then(|d| ns.text(d, "TextLine1"))
						.unwrap_or_default()
				}),
				all_labels: ns.text(p, "allLabelsShowing").is_some_and(|t| t.trim() == "1"),
				residual: residual_of(p, ns),
				texts: texts::read(p, ns),
				shades: shade::read(p, ns),
				newest: ns.children(p, "PlotElement").last().and_then(|e| colour::drawn(e, ns)),
				colours: colour::read(p, ns),
				list_colours: root
					.and_then(|r| ns.child(r, "DG_DATASRC"))
					.map(|s| colour::lists(s, ns))
					.unwrap_or_default(),
			});
		}
		for a in ns.children(g, "DG_AXIS") {
			axes.push(Axis {
				orientation: a.attr("Orientation").map(|o| o.into_owned()).unwrap_or_default(),
				range: num(a, "WorldMin").zip(num(a, "WorldMax")).map(|(lo, hi)| [lo, hi]),
			});
		}
	}
	let mut attrs = Vec::new();
	if let Some(src) = root.and_then(|r| ns.child(r, "DG_DATASRC")) {
		all_named(src, "AttrName", &mut attrs);
	}
	DataStats {
		split: graph.and_then(|g| ns.text(g, "AddAttr")),
		// Roles 4 to 6: `PrimaryNominal`, `ScondaryNominal`, `SplitNominal`.
		nominal: ["XAttr", "YAttr"].map(|local| {
			graph
				.and_then(|g| ns.child(g, local))
				.and_then(|a| a.attr("intRole"))
				.is_some_and(|r| matches!(r.trim(), "4" | "5" | "6"))
		}),
		x: graph.and_then(|g| ns.text(g, "XAttr")),
		y: graph.and_then(|g| ns.text(g, "YAttr")),
		plots,
		attributes: attrs.into_iter().map(Element::text).collect(),
		axes,
		images: root
			.and_then(|r| ns.child(r, "Image"))
			.map_or(Vec::new(), |i| graphs::images_of(i, ns)),
	}
}

/// The element that holds the page's pictures, the last one of the plot **[TI]**.
fn pictures_of<'e>(w: &'e mut Element, ns: &Ns) -> Result<&'e mut Element, Error> {
	let root = child_mut(w, ns, "DG_WIDGET").ok_or_else(|| structure("DG_WIDGET"))?;
	if ns.child(root, "Image").is_none() {
		root.children.push(Node::Element(Element::new(&ns.name("Image"))));
	}
	child_mut(root, ns, "Image").ok_or_else(|| structure("Image"))
}

/// A new, empty Data & Statistics page in the form TI 6.3 writes it on a handheld page.
pub(crate) fn new_widget() -> Result<Element, Error> {
	xml::parse(include_str!("datastats-empty.xml"))
		.map(|d| d.root)
		.map_err(|error| Error::Xml {
			entry: "Data & Statistics".into(),
			error,
		})
}

fn child_mut<'e>(e: &'e mut Element, ns: &Ns, local: &str) -> Option<&'e mut Element> {
	let (i, _) = ns.find(e, local)?;
	e.children[i].as_element_mut()
}

fn need<'e>(e: &'e mut Element, ns: &Ns, local: &str) -> Result<&'e mut Element, Error> {
	child_mut(e, ns, local).ok_or_else(|| structure(format!("Data & Statistics page without dg:{local}")))
}

/// Sets the text of child `local`, creating it after the last of `after` that exists (else at the end).
fn put(e: &mut Element, ns: &Ns, local: &str, text: &str, after: &[&str]) {
	if let Some(c) = child_mut(e, ns, local) {
		if c.text() != text {
			c.set_text(text);
		}
		return;
	}
	insert(e, ns, ns.text_element(local, text), after);
}

/// Inserts `child` after the last child named in `after`, else at the end.
fn insert(e: &mut Element, ns: &Ns, child: Element, after: &[&str]) {
	let pos = e
		.indexed_elements()
		.filter(|(_, c)| after.iter().any(|a| ns.is(c, a)))
		.last()
		.map_or(e.children.len(), |(i, _)| i + 1);
	e.self_closing = false;
	e.children.insert(pos, Node::Element(child));
}

fn remove(e: &mut Element, ns: &Ns, local: &str) {
	e.children.retain(|c| c.as_element().is_none_or(|c| !ns.is(c, local)));
}

/// `XAttr` / `YAttr`: the list name with TI's place and role.
fn attr_element(ns: &Ns, local: &str, name: &str, place: (&str, &str), role: (&str, &str)) -> Element {
	ns.text_element(local, name)
		.attr_with("intPlace", place.0)
		.attr_with("place", place.1)
		.attr_with("intRole", role.0)
		.attr_with("role", role.1)
}

/// The data source entry of a list: its name and a colour per category (one for a numeric list).
fn source_entry(ns: &Ns, v: &AxisVar) -> Element {
	let mut e = Element::new(&ns.name("DG_ATTRIBUTE")).child_with(ns.text_element("AttrName", &v.name));
	if v.categories.is_empty() {
		e = e.child_with(Element::new(&ns.name("Color")).attr_with("value", &CATEGORY_COLOURS[0].to_string()));
	}
	for (i, c) in v.categories.iter().enumerate() {
		let colour = CATEGORY_COLOURS[i % CATEGORY_COLOURS.len()];
		e = e.child_with(ns.text_element("Color", c).attr_with("value", &colour.to_string()));
	}
	e
}

/// Gives the categories of a list the page knows their colours, as TI does when it reads numbers as categories.
fn colour_categories(src: &mut Element, ns: &Ns, v: &AxisVar) {
	let entry = src.children.iter_mut().filter_map(Node::as_element_mut).find(|a| {
		ns.child(a, "AttrName")
			.is_some_and(|n| crate::sym::same_name(&n.text(), &v.name))
	});
	let Some(entry) = entry else {
		return;
	};
	let known: std::collections::HashSet<String> = ns.children(entry, "Color").map(|c| c.text()).collect();
	for c in source_entry(ns, v).children {
		if c.as_element()
			.is_some_and(|c| ns.is(c, "Color") && !known.contains(&c.text()))
		{
			entry.children.push(c);
		}
	}
}

/// The line of a normal probability plot; `on_y` for a list on y, whose line gives the value for a z **[TI]**.
fn normal_line(ns: &Ns, mean: f64, sd: f64, on_y: bool) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let [short, long] = [6, 12].map(|digits| (significant(mean, digits), significant(sd, digits)));
	// TI marks each approximate number with U+F000.
	let (place, label, expression) = if on_y {
		(
			["164", "125", "318", "146"],
			format!("y = {}*x+{}", short.1, short.0).replace("+-", "-"),
			format!("{}\u{f000}+0*zzz_dummy+{}\u{f000}+0", long.1, long.0),
		)
	} else {
		(
			["189", "93", "273", "139"],
			format!("y = (x-{})/{}", short.0, short.1),
			format!("(zzz_dummy-{}\u{f000}+0)/{}\u{f000}+0", long.0, long.1),
		)
	};
	let text = Element::new(&ns.name("TextDisplay"))
		.child_with(t("TextLeft", place[0]))
		.child_with(t("TextTop", place[1]))
		.child_with(t("TextRight", place[2]))
		.child_with(t("TextBottom", place[3]))
		.child_with(t("TextLine1", &label))
		.child_with(t("AutoPlacementDisabled", "0"))
		.child_with(t("TextPositioned", "0"))
		.child_with(t("TextEditable", "0"))
		.child_with(t("TextPersistent", "0"));
	Element::new(&ns.name("PlotElement"))
		.attr_with("ElementType", "Function")
		.child_with(t("FunctionType", "QuantileFunction").attr_with("value", "11"))
		.child_with(t("FunctionSubType", "NormalQuantile").attr_with("value", "26"))
		.child_with(Element::new(&ns.name("Association")))
		.child_with(t("Expression", &expression))
		.child_with(t("IndependentVar", "zzz_dummy"))
		.child_with(t("Orientation", "horizontal"))
		.child_with(text)
		.child_with(t("TextFixed", "1"))
		.child_with(t("DrawSquares", "0"))
		.child_with(t("ColorPlotLine", "65536"))
}

/// TI's text box of a fitted line: its place (as TI first placed it on run 3's page) and lines.
fn text_display(ns: &Ns, place: [&str; 4], lines: &[(&str, String)]) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let mut e = Element::new(&ns.name("TextDisplay"));
	for (local, v) in ["TextLeft", "TextTop", "TextRight", "TextBottom"]
		.into_iter()
		.zip(place)
	{
		e = e.child_with(t(local, v));
	}
	for (local, v) in lines {
		e = e.child_with(t(local, v));
	}
	for local in [
		"AutoPlacementDisabled",
		"TextPositioned",
		"TextEditable",
		"TextPersistent",
	] {
		e = e.child_with(t(local, "0"));
	}
	e
}

/// A fit of a scatter plot, as TI writes it (runs 3 and 5).
// TI places each new label anew and pushes older ones aside; the app writes TI's first place (run 3).
fn regression_line(ns: &Ns, fit: Regression, x: &str, y: &str, equation: &str, r2: Option<&str>) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let mut lines = vec![("TextLine1", format!("y = {equation}"))];
	lines.extend(r2.map(|r| ("TextLine3", r.to_owned())));
	let text = text_display(ns, ["164", "71", "318", "92"], &lines);
	let (value, name) = fit.subtype();
	Element::new(&ns.name("PlotElement"))
		.attr_with("ElementType", "Function")
		// FunctionType and FunctionSubType numbers from phoenix.dll's tables (tns-format 7.8).
		.child_with(t("FunctionType", "RegressionFunction").attr_with("value", "7"))
		.child_with(t("FunctionSubType", name).attr_with("value", &value.to_string()))
		.child_with(Element::new(&ns.name("SubTypeHigh")).attr_with("value", "0").closed())
		.child_with(t("Association", y))
		.child_with(t("Expression", &format!("{}  {x},{y}", fit.command())))
		.child_with(t("Orientation", "horizontal"))
		.child_with(text)
		.child_with(t("TextFixed", "1"))
		.child_with(t("DrawSquares", "0"))
		.child_with(t("ColorPlotLine", "65536"))
}

/// `m*x+b` as TI's movable line shows it: `digits` significant digits, `+` or `-` before the intercept after
/// `gap`.
pub fn line_text(m: f64, b: f64, digits: usize, gap: &str) -> String {
	let sign = if b < 0.0 { "-" } else { "+" };
	format!(
		"{}*x{gap}{sign}{}",
		significant(m, digits),
		significant(b.abs(), digits)
	)
}

/// The movable line's `LineEquation` as TI writes it (strings 194 to 196, runs 3 and 5): ASCII minus,
/// `m*x + b`, `m*x -b`, or `m*x` while locked.
fn line_equation(line: &Movable) -> String {
	let n = |v: f64| significant(v, 11).replace('\u{2212}', "-");
	let (name, m, b) = (&line.name, line.m, line.b);
	if line.vertical {
		format!("{name} := {}", n(m))
	} else if line.locked {
		format!("{name}(x) := {}*x", n(m))
	} else if b < 0.0 {
		format!("{name}(x) := {}*x {}", n(m), n(b))
	} else {
		format!("{name}(x) := {}*x + {}", n(m), n(b))
	}
}

/// The movable line, as TI writes it (runs 3, 5 and 6).
fn movable_line(ns: &Ns, line: &Movable) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let mut lines = vec![("TextLine1", line.label())];
	lines.extend(line.squares.map(|s| ("TextLine2", squares_text(s))));
	// Run 6: the second line grows the box 20 up and 7 down.
	let place = if line.on_y {
		["139", "108", "161", "129"]
	} else if line.vertical {
		["181", "85", "203", "106"]
	} else if line.squares.is_some() {
		["138", "85", "318", "133"]
	} else {
		["138", "105", "318", "126"]
	};
	let text = text_display(ns, place, &lines);
	let name = &line.name;
	let kind = match (line.vertical, line.on_y) {
		(false, _) => "Movable",
		(true, false) => "UnivarX",
		(true, true) => "UnivarY",
	};
	Element::new(&ns.name("PlotLine"))
		.attr_with("type", kind)
		.child_with(t("SymName", name))
		.child_with(t("LineEquation", &line_equation(line)))
		.child_with(t("Slope", &dg_number(line.m)))
		.child_with(t("Intercept", &dg_number(line.b)))
		.child_with(t("ColorLine", "65536"))
		.child_with(t("LockIntercept", if line.locked { "1" } else { "0" }))
		.child_with(t("DrawSquares", if line.squares.is_some() { "1" } else { "0" }))
		.child_with(text)
}

/// Shows (`Some`) or takes off the label's sum of squares line of a `TextDisplay`, growing or shrinking the box as
/// TI does: `[top, bottom]` move by `grow` (a line's box 20 up and 7 down, run 6; a fit's 27 down, run 7).
fn squares_line(text: &mut Element, ns: &Ns, squares: Option<f64>, grow: [i64; 2]) {
	let had = ns.child(text, "TextLine2").is_some();
	let by = match (had, squares) {
		(false, Some(_)) => 1,
		(true, None) => -1,
		_ => 0,
	};
	for (local, step) in [("TextTop", grow[0]), ("TextBottom", grow[1])] {
		if let Some(v) = ns.text(text, local).and_then(|t| t.trim().parse::<i64>().ok()) {
			put(text, ns, local, &v.saturating_add(by * step).to_string(), &[]);
		}
	}
	match squares {
		Some(s) => put(text, ns, "TextLine2", &squares_text(s), &["TextLine1"]),
		None => remove(text, ns, "TextLine2"),
	}
}

/// Adds or takes off a line, fit, value or function. The residual plot follows: it shows the newest line, fit or
/// function, and goes back to the one before when its own is taken off (run 6).
fn analyze(w: &mut Element, ns: &Ns, edit: DataStatsEdit) -> Result<(), Error> {
	let graph = need(need(w, ns, "DG_WIDGET")?, ns, "DG_GRAPH")?;
	if let DataStatsEdit::ResidualPlot(shown) = edit {
		let (target, range) = shown.unzip();
		if range.is_some_and(|[lo, hi]| !(lo.is_finite() && hi.is_finite() && lo < hi)) {
			return Err(invalid("the residual axis is empty"));
		}
		return set_residual(graph, ns, target, range);
	}
	let shown = residual_of(need(graph, ns, "DG_PLOT")?, ns);
	let edited = match &edit {
		DataStatsEdit::Regression { fit, .. } => Some(ResidualTarget::Fit(*fit)),
		DataStatsEdit::MovableLine(l) => Some(ResidualTarget::Line(l.name.clone())),
		DataStatsEdit::Plotted(p) if p.function => Some(ResidualTarget::Function(p.name.clone())),
		_ => None,
	};
	change(graph, ns, edit)?;
	let Some(shown) = shown else {
		return Ok(());
	};
	let plot = need(graph, ns, "DG_PLOT")?;
	let kept = |t: &ResidualTarget| residual_place(plot, ns, t).is_some();
	let target = edited.or(Some(shown)).filter(kept).or_else(|| newest_target(plot, ns));
	set_residual(graph, ns, target, None)
}

/// One change of [`analyze`] on the page's plot.
fn change(graph: &mut Element, ns: &Ns, edit: DataStatsEdit) -> Result<(), Error> {
	let numbers_ok = |v: &[f64]| v.iter().all(|x| x.is_finite());
	let numeric = |axis: &str| {
		let attr = ns.child(graph, axis);
		attr.is_some_and(|a| a.attr("role").as_deref() == Some("PrimaryNumeric"))
	};
	let numeric_x = numeric("XAttr");
	// A list on y alone has its lines and values on the vertical axis.
	let numeric_y = numeric("YAttr") && ns.child(graph, "XAttr").is_none();
	let plot = need(graph, ns, "DG_PLOT")?;
	// The value or function of that name.
	let is_plotted = |c: &Node, name: &str| {
		c.as_element().is_some_and(|e| {
			let ty = ns.child(e, "FunctionType").and_then(|t| t.attr("value"));
			matches!(ty.as_deref().map(str::trim), Some("4" | "6"))
				&& ns.text(e, "Expression").is_some_and(|x| {
					x.split_once(":=")
						.and_then(|(l, _)| l.split('(').next())
						.is_some_and(|n| crate::sym::same_name(n.trim(), name))
				})
		})
	};
	let two = ns
		.text(plot, "PlotType2")
		.is_some_and(|t| t.trim() == PlotKind::Scatter.code().to_string());
	let names_ok = |n: &[&str]| n.iter().all(|n| crate::sym::valid_name(n));
	let text_ok = |t: &[&str]| t.iter().all(|t| super::check_text(t).is_ok());
	let is_fit = |c: &Node, fit: Regression| c.as_element().is_some_and(|e| fit_of(e, ns) == Some(fit));
	let is_line = |c: &Node, name: &str| {
		c.as_element().is_some_and(|e| {
			ns.is(e, "PlotLine") && ns.text(e, "SymName").is_some_and(|n| crate::sym::same_name(&n, name))
		})
	};
	match edit {
		DataStatsEdit::Regression {
			fit,
			x,
			y,
			equation,
			r2,
		} if two && names_ok(&[&x, &y]) && text_ok(&[&equation, r2.as_deref().unwrap_or("")]) => {
			plot.children.retain(|c| !is_fit(c, fit));
			let e = regression_line(ns, fit, &x, &y, &equation, r2.as_deref());
			insert(plot, ns, e, &["ShowMoveableLine", "PlotLine", "PlotElement"]);
		}
		DataStatsEdit::HideRegression(fit) => plot.children.retain(|c| !is_fit(c, fit)),
		DataStatsEdit::MovableLine(line)
			if (match (line.vertical, line.on_y) {
				(true, true) => numeric_y,
				(true, false) => numeric_x,
				_ => two,
			}) && numbers_ok(&[line.m, line.b])
				&& crate::sym::valid_name(&line.name) =>
		{
			let line = Movable {
				b: if line.locked || line.vertical { 0.0 } else { line.b },
				..line
			};
			put(plot, ns, "ShowMoveableLine", "1", &["ShowLeastSquareLine"]);
			let at = plot.children.iter().position(|c| is_line(c, &line.name));
			match at.and_then(|i| plot.children[i].as_element_mut()) {
				// A line already there keeps the rest (DrawSquares, its colour, its label's place).
				Some(e) => {
					let equation = line_equation(&line);
					let lock = if line.locked { "1" } else { "0" };
					put(e, ns, "LineEquation", &equation, &["SymName"]);
					// An unchanged number keeps TI's digits (its last one can differ from ours).
					for (local, v, after) in [("Slope", line.m, "LineEquation"), ("Intercept", line.b, "Slope")] {
						if ns.text(e, local).and_then(|t| parse_number(&t)) != Some(v) {
							put(e, ns, local, &dg_number(v), &[after]);
						}
					}
					put(e, ns, "LockIntercept", lock, &["ColorLine", "Intercept"]);
					let squares = if line.squares.is_some() { "1" } else { "0" };
					put(e, ns, "DrawSquares", squares, &["LockIntercept"]);
					match child_mut(e, ns, "TextDisplay") {
						Some(text) => {
							put(text, ns, "TextLine1", &line.label(), &["TextBottom"]);
							squares_line(text, ns, line.squares, [-20, 7]);
						}
						None => *e = movable_line(ns, &line),
					}
				}
				None => insert(plot, ns, movable_line(ns, &line), &["ShowMoveableLine", "PlotLine"]),
			}
		}
		// Run 7: DrawSquares 1 and TextLine2 between the equation and r².
		DataStatsEdit::FitSquares { fit, sum } => {
			let e = plot
				.children
				.iter_mut()
				.filter_map(Node::as_element_mut)
				.find(|e| fit_of(e, ns) == Some(fit))
				.ok_or_else(|| invalid("this fit is not shown"))?;
			put(
				e,
				ns,
				"DrawSquares",
				if sum.is_some() { "1" } else { "0" },
				&["TextFixed"],
			);
			if let Some(text) = child_mut(e, ns, "TextDisplay") {
				squares_line(text, ns, sum, [0, 27]);
			}
		}
		DataStatsEdit::Plotted(p)
			if (numeric_x || numeric_y && !p.function)
				&& crate::sym::valid_name(&p.name)
				&& text_ok(&[&p.expression, &p.shown])
				&& !p.expression.trim().is_empty() =>
		{
			let mut e = plotted_element(ns, &p, numeric_y);
			match plot.children.iter().position(|c| is_plotted(c, &p.name)) {
				Some(i) => {
					if let Some(old) = plot.children[i].as_element() {
						colour::keep(&mut e, old, ns);
					}
					plot.children[i] = Node::Element(e);
				}
				None => insert(plot, ns, e, &["ShowMoveableLine", "PlotLine", "PlotElement"]),
			}
		}
		DataStatsEdit::RemovePlotted(name) => plot.children.retain(|c| !is_plotted(c, &name)),
		DataStatsEdit::RemoveMovableLine(name) => {
			plot.children.retain(|c| !is_line(c, &name));
			if ns.child(plot, "PlotLine").is_none() {
				put(plot, ns, "ShowMoveableLine", "0", &["ShowLeastSquareLine"]);
			}
		}
		_ => return Err(invalid("this page has no scatter plot to analyze")),
	}
	Ok(())
}

fn histogram(ns: &Ns, [width, edge, alignment]: [f64; 3], lying: bool) -> Element {
	Element::new(&ns.name("Histogram"))
		.child_with(ns.text_element("Orientation", if lying { "0" } else { "1" }))
		.child_with(ns.text_element("BinWidth", &dg_number(width)))
		.child_with(ns.text_element("BinEdge", &dg_number(edge)))
		.child_with(ns.text_element("BinAlignment", &dg_number(alignment)))
		.child_with(Element::new(&ns.name("BinRanges")))
}

fn check(spec: &PlotSpec) -> Result<(), Error> {
	let numeric = |v: &Option<AxisVar>| v.as_ref().is_some_and(|v| v.categories.is_empty());
	let ok = match spec.kind {
		PlotKind::Case => spec.x.is_none() && spec.y.is_none(),
		// Numbers on one axis; categories on the other split them.
		PlotKind::Dot | PlotKind::Box => numeric(&spec.x) != numeric(&spec.y),
		PlotKind::Histogram => {
			let one = [(&spec.x, &spec.y), (&spec.y, &spec.x)];
			one.iter().any(|(list, other)| numeric(list) && other.is_none()) && spec.bins.is_some()
		}
		PlotKind::NormalProbability => {
			numeric(&spec.x) != numeric(&spec.y) && (spec.x.is_none() || spec.y.is_none()) && spec.normal.is_some()
		}
		PlotKind::Scatter | PlotKind::XyLine => numeric(&spec.x) && numeric(&spec.y),
		// The list of names alone, on either axis.
		PlotKind::DotChart | PlotKind::BarChart | PlotKind::PieChart => {
			let mut lists = [&spec.x, &spec.y].into_iter().flatten();
			lists.next().is_some_and(|v| !v.categories.is_empty()) && lists.next().is_none()
		}
	};
	let names_ok = [&spec.x, &spec.y]
		.into_iter()
		.flatten()
		.all(|v| crate::sym::valid_name(&v.name) && v.categories.iter().all(|c| super::check_text(c).is_ok()));
	if !ok || !names_ok {
		return Err(invalid("this plot cannot be written yet"));
	}
	Ok(())
}

/// The empty `D2EditorVtbl` children after `dg:value`: TI keeps 10 while a box plot, histogram, normal
/// probability plot, bar chart or pie chart is shown and 7 otherwise.
fn editor_states(w: &mut Element, ns: &Ns, kind: PlotKind) {
	let want = if matches!(
		kind,
		PlotKind::Box | PlotKind::Histogram | PlotKind::NormalProbability | PlotKind::BarChart | PlotKind::PieChart
	) {
		10
	} else {
		7
	};
	let is_state = |e: &Element| ns.is(e, "wdgt") && e.attr("type").as_deref() == Some("D2EditorVtbl");
	let at: Vec<usize> = w
		.indexed_elements()
		.filter(|(_, e)| is_state(e))
		.map(|(i, _)| i)
		.collect();
	let Some(&last) = at.last() else {
		return;
	};
	for &i in at.iter().skip(want).rev() {
		if w.children[i].as_element().is_some_and(|e| e.children.is_empty()) {
			w.children.remove(i);
		}
	}
	for k in at.len()..want {
		let e = Element::new(&ns.name("wdgt")).attr_with("type", "D2EditorVtbl");
		w.children.insert(last + 1 + (k - at.len()), Node::Element(e));
	}
}

fn is_page(e: &Element) -> bool {
	e.local_name() == "wdgt" && e.attr("type").as_deref() == Some("TI.DataGrapher")
}

/// TI keeps one data source per problem: every Data & Statistics page lists each list that any of them used, in
/// order of first use. Adds to each page the lists it lacks, after its own. TI also captions every page's plot with
/// the problem's first string list, plotted or not (runs 1, 3 and 4); a caption that names a list stays.
pub(crate) fn share_sources(root: &mut Element, ns: &Ns) {
	let mut lists = crate::sym::read(root);
	lists.retain(|v| v.kind == crate::sym::VarKind::List);
	// which of two string lists TI takes is not observed; the first by name here.
	let caption = lists
		.iter()
		.filter(|v| v.value.trim_start().starts_with("{\""))
		.map(|v| v.name.clone())
		.min_by_key(|n| n.to_lowercase());
	let named = |plot: &Element| {
		let list = ns.text(plot, "Caption").unwrap_or_default();
		lists.iter().any(|v| crate::sym::same_name(&v.name, list.trim()))
	};
	// Names compare case-insensitively (`sym::same_name`); sets keep a foreign problem of many pages linear.
	let name = |a: &Element| ns.child(a, "AttrName").map(|n| nspire_math::name_key(&n.text()));
	let mut all: Vec<(String, Element)> = Vec::new();
	let mut seen = std::collections::HashSet::new();
	for w in root.elements().flat_map(Element::elements).filter(|e| is_page(e)) {
		let Some(src) = ns.child(w, "DG_WIDGET").and_then(|r| ns.child(r, "DG_DATASRC")) else {
			continue;
		};
		for a in src.elements().filter(|a| ns.is(a, "DG_ATTRIBUTE")) {
			if let Some(n) = name(a).filter(|n| seen.insert(n.clone())) {
				all.push((n, a.clone()));
			}
		}
	}
	for card in root.children.iter_mut().filter_map(Node::as_element_mut) {
		for w in card
			.children
			.iter_mut()
			.filter_map(Node::as_element_mut)
			.filter(|e| is_page(e))
		{
			let Some(root) = child_mut(w, ns, "DG_WIDGET") else {
				continue;
			};
			if let (Some(c), Some(plot)) = (
				&caption,
				child_mut(root, ns, "DG_GRAPH").and_then(|g| child_mut(g, ns, "DG_PLOT")),
			) && !named(plot)
			{
				put(plot, ns, "Caption", c, &["MaxWorldY"]);
			}
			let Some(src) = child_mut(root, ns, "DG_DATASRC") else {
				continue;
			};
			let own: std::collections::HashSet<String> = src.elements().filter_map(name).collect();
			for (_, a) in all.iter().filter(|(n, _)| !own.contains(n)) {
				insert(src, ns, a.clone(), &["DG_ATTRIBUTE"]);
			}
		}
	}
}

pub(crate) fn apply(w: &mut Element, ns: &Ns, edit: DataStatsEdit) -> Result<(), Error> {
	let spec = match edit {
		DataStatsEdit::Plot(spec) => spec,
		DataStatsEdit::Summary { plot, list } => return summary_page(w, ns, plot, &list),
		DataStatsEdit::Curve { curve, window } => return curve_page(w, ns, &curve, window),
		DataStatsEdit::Bins { bins, x_range, y_range } => return set_bins(w, ns, bins, [x_range, y_range]),
		DataStatsEdit::Window(ranges) => return set_window(w, ns, ranges),
		DataStatsEdit::AllLabels(on) => return all_labels(w, ns, on),
		DataStatsEdit::ExtendWhiskers(on) => {
			let plot = plot_of(w, ns).filter(|p| ns.child(p, "WhiskerType").is_some());
			let plot = plot.ok_or_else(|| invalid("this page shows no box plot"))?;
			put(plot, ns, "WhiskerType", if on { "0" } else { "1" }, &[]);
			return Ok(());
		}
		DataStatsEdit::Scale(scale, top) => return set_scale(w, ns, scale, top),
		DataStatsEdit::BinList(list, edge) => return set_bin_list(w, ns, &list, edge),
		DataStatsEdit::NormalPdf(pdf) => return set_normal_pdf(w, ns, pdf.as_ref()),
		DataStatsEdit::Colour { of, name } => return colour::set(w, ns, &of, &name),
		DataStatsEdit::AddImage { name, size, at } => {
			// TI's software keeps one picture on a page: the last **[TI]**.
			let pictures = pictures_of(w, ns)?;
			pictures.children.clear();
			return graphs::add_image(pictures, ns, &name, size, at);
		}
		DataStatsEdit::PlaceImage { index, at } => {
			return graphs::place_image(pictures_of(w, ns)?, ns, index, at);
		}
		DataStatsEdit::RemoveImage(index) => {
			let pictures = pictures_of(w, ns)?;
			graphs::remove_image(pictures, ns, index)?;
			if pictures.elements().next().is_none() {
				let root = child_mut(w, ns, "DG_WIDGET").ok_or_else(|| structure("DG_WIDGET"))?;
				root.children
					.retain(|c| c.as_element().is_none_or(|e| !ns.is(e, "Image")));
			}
			return Ok(());
		}
		DataStatsEdit::Caption(list) => {
			if !crate::sym::valid_name(&list) {
				return Err(invalid("a caption is the name of a list"));
			}
			let plot = plot_of(w, ns).ok_or_else(|| invalid("this page shows no plot"))?;
			put(plot, ns, "Caption", &list, &["MaxWorldY"]);
			return Ok(());
		}
		DataStatsEdit::Text(id, text) => return texts::set(w, ns, id, text.as_ref()),
		DataStatsEdit::Shade(target, edges) => return shade::set(w, ns, &target, edges),
		DataStatsEdit::Sort(sort, places) => return set_sort(w, ns, sort, &places),
		DataStatsEdit::Split(split, top) => return set_split(w, ns, split.as_ref(), top),
		other => return analyze(w, ns, other),
	};
	let before = read(w, ns);
	let same = |a: &Option<String>, b: &Option<AxisVar>| {
		a.as_deref()
			.zip(b.as_ref())
			.is_some_and(|(a, b)| crate::sym::same_name(a, &b.name))
	};
	let keep = before.kind().is_some_and(PlotKind::two_lists)
		&& spec.kind.two_lists()
		&& same(&before.x, &spec.x)
		&& same(&before.y, &spec.y);
	// Scatter plot to X-Y line plot and back on the same lists: TI sets only `LineBetweenPoints` (runs 3, 5 and 7),
	// so lines, fits, plotted values and functions, the residual plot and the window stay.
	if let Some(plot) = keep.then(|| plot_of(w, ns)).flatten() {
		check(&spec)?;
		let lines = if spec.kind == PlotKind::XyLine { "1" } else { "0" };
		put(
			plot,
			ns,
			"LineBetweenPoints",
			lines,
			&["ShowMoveableLine", "PlotLine", "PlotElement"],
		);
		return Ok(());
	}
	plot_page(w, ns, spec)
}

/// Plot Properties ▸ Split Categories by Variable: the split list and, on a bar chart, the top of its axis.
fn set_split(w: &mut Element, ns: &Ns, split: Option<&AxisVar>, top: f64) -> Result<(), Error> {
	let widget = need(w, ns, "DG_WIDGET")?;
	if let (Some(v), Some(src)) = (split, child_mut(widget, ns, "DG_DATASRC")) {
		if ns.children(src, "DG_ATTRIBUTE").all(|a| {
			ns.text(a, "AttrName")
				.is_none_or(|n| !crate::sym::same_name(&n, &v.name))
		}) {
			insert(src, ns, source_entry(ns, v), &["DG_ATTRIBUTE"]);
		} else {
			colour_categories(src, ns, v);
		}
	}
	let graph = need(widget, ns, "DG_GRAPH")?;
	// Names on y alone: the axes change places.
	let lying = ns.child(graph, "XAttr").is_none();
	let of = if lying { "YAttr" } else { "XAttr" };
	let names = ns.text(graph, of).unwrap_or_default();
	remove(graph, ns, "AddAttr");
	if let Some(v) = split {
		let e = attr_element(ns, "AddAttr", &v.name, ("3", "Legend"), ("6", "SplitNominal"));
		insert(graph, ns, e, &[of]);
	}
	let plot = need(graph, ns, "DG_PLOT")?;
	let bars = match ns
		.child(plot, "PlotType")
		.and_then(|t| t.attr("galileoType"))
		.as_deref()
	{
		Some("7") => false,
		Some("8") => true,
		_ => return Err(invalid("this page shows no dot chart or bar chart")),
	};
	legend(plot, ns, split.is_some(), &["allLabelsShowing", "ShowMoveableLine"]);
	if let Some(inst) = child_mut(plot, ns, "PlotInstance") {
		legend(inst, ns, split.is_some(), &["allLabelsShowing"]);
	}
	let mut axes = graph
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.filter(|e| ns.is(e, "DG_AXIS"));
	let (first, second) = (axes.next(), axes.next());
	let (along, counts) = if lying { (second, first) } else { (first, second) };
	if let Some(h) = along {
		let label = split.map_or_else(|| names.clone(), |v| format!("{names} / {}", v.name));
		put(h, ns, "Label", &label, &["LabelMode"]);
		remove(h, ns, "AxisCell");
	}
	if let Some(v) = counts {
		if bars {
			put(v, ns, "WorldMax", &dg_number(top), &["WorldMin"]);
		} else {
			put(
				v,
				ns,
				"FrequencyAxis",
				if split.is_some() { "0" } else { "1" },
				&["LockedZero"],
			);
		}
	}
	Ok(())
}

/// Puts or takes TI's legend, in the plot's top left corner.
fn legend(e: &mut Element, ns: &Ns, on: bool, after: &[&str]) {
	remove(e, ns, "ShowLegend");
	remove(e, ns, "LegendLocation");
	if on {
		insert(e, ns, ns.text_element("ShowLegend", "1"), after);
		let mut at = ns
			.text_element("LegendLocation", "")
			.attr_with("x", "0")
			.attr_with("y", "0");
		at.children.clear();
		at.self_closing = true;
		insert(e, ns, at, &["ShowLegend"]);
	}
}

/// Sets a bar or pie chart's `allLabelsShowing`, in the plot and in its `PlotInstance` where TI writes both.
fn all_labels(w: &mut Element, ns: &Ns, on: bool) -> Result<(), Error> {
	let graph = need(need(w, ns, "DG_WIDGET")?, ns, "DG_GRAPH")?;
	let plot = need(graph, ns, "DG_PLOT")?;
	if ns.child(plot, "allLabelsShowing").is_none() {
		return Err(invalid("this page shows no bar or pie chart"));
	}
	let v = if on { "1" } else { "0" };
	put(plot, ns, "allLabelsShowing", v, &["ShowMoveableLine"]);
	if let Some(inst) = child_mut(plot, ns, "PlotInstance") {
		put(inst, ns, "allLabelsShowing", v, &[]);
	}
	Ok(())
}

/// Sets a histogram's bins and its axes' world ranges, as [`DataStatsEdit::Bins`]; everything else stays.
fn set_bins(w: &mut Element, ns: &Ns, bins: [f64; 3], ranges: [[f64; 2]; 2]) -> Result<(), Error> {
	if !(bins.iter().all(|v| v.is_finite()) && bins[0] > 0.0) {
		return Err(invalid("these bins cannot be written"));
	}
	let plot = plot_of(w, ns).ok_or_else(|| invalid("this page shows no plot"))?;
	if ns.child(plot, "Histogram").is_none() {
		return Err(invalid("this page shows no histogram"));
	}
	set_window(w, ns, ranges.map(Some))?;
	let h = plot_of(w, ns)
		.and_then(|p| child_mut(p, ns, "Histogram"))
		.ok_or_else(|| invalid("this page shows no histogram"))?;
	for (local, v, after) in [
		("BinWidth", bins[0], "Orientation"),
		("BinEdge", bins[1], "BinWidth"),
		("BinAlignment", bins[2], "BinEdge"),
	] {
		put(h, ns, local, &dg_number(v), &[after]);
	}
	if ns.text(h, "BinRanges").is_some_and(|t| !t.trim().is_empty()) {
		put(h, ns, "BinRanges", "", &[]);
	}
	Ok(())
}

/// The page's plot when it is a histogram.
fn histogram_of<'a>(w: &'a mut Element, ns: &Ns) -> Result<&'a mut Element, Error> {
	plot_of(w, ns)
		.filter(|p| ns.child(p, "Histogram").is_some())
		.ok_or_else(|| invalid("this page shows no histogram"))
}

/// The axis that counts the bars: the vertical one, or the horizontal one of a lying histogram.
fn count_axis<'a>(graph: &'a mut Element, ns: &Ns, lying: bool) -> Result<&'a mut Element, Error> {
	let side = if lying { "horizontal" } else { "vertical" };
	graph
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|e| ns.is(e, "DG_AXIS") && e.attr("Orientation").as_deref() == Some(side))
		.ok_or_else(|| structure("Data & Statistics page without its two axes"))
}

/// Histogram Scale: the `ScaleMode`s, title and range of the axis that counts (run 9).
fn set_scale(w: &mut Element, ns: &Ns, scale: HistogramScale, top: f64) -> Result<(), Error> {
	histogram_of(w, ns)?;
	let lying = read(w, ns).lying();
	let bars = Some([0.0, top]);
	set_window(w, ns, if lying { [bars, None] } else { [None, bars] })?;
	let graph = need(need(w, ns, "DG_WIDGET")?, ns, "DG_GRAPH")?;
	let axis = count_axis(graph, ns, lying)?;
	let mode = (scale as usize).to_string();
	put(axis, ns, "TicsEnabled", "1", &["FrequencyAxis"]);
	for (local, after) in [
		("ScaleMode", "TicsEnabled"),
		("ScaleMode2", "ScaleMode"),
		("ScaleMode3", "ScaleMode2"),
	] {
		put(axis, ns, local, &mode, &[after]);
	}
	put(axis, ns, "Label", scale.name(), &["LabelMode"]);
	Ok(())
}

/// Variable Bin Width: `BinRanges` names the list; the width and alignment of equal bins stay (run 9).
fn set_bin_list(w: &mut Element, ns: &Ns, list: &str, edge: f64) -> Result<(), Error> {
	if !crate::sym::valid_name(list) || !edge.is_finite() {
		return Err(invalid("these bins cannot be written"));
	}
	let plot = histogram_of(w, ns)?;
	plot.children
		.retain(|c| !c.as_element().is_some_and(|e| is_normal_pdf(e, ns)));
	let h = need(plot, ns, "Histogram")?;
	put(h, ns, "BinEdge", &dg_number(edge), &["BinWidth"]);
	put(h, ns, "BinRanges", list, &["BinAlignment"]);
	Ok(())
}

/// Show Normal PDF puts its element before `Histogram`, or refreshes it; Hide takes it off.
fn set_normal_pdf(w: &mut Element, ns: &Ns, pdf: Option<&NormalPdf>) -> Result<(), Error> {
	let plot = histogram_of(w, ns)?;
	if let Some(p) = pdf
		&& !(p.mean.is_finite() && p.sd.is_finite() && p.sd > 0.0 && super::check_text(&p.factor).is_ok())
	{
		return Err(invalid("the normal PDF cannot be computed"));
	}
	let is_pdf = |c: &Node| c.as_element().is_some_and(|e| is_normal_pdf(e, ns));
	let old = plot.children.iter().position(is_pdf).map(|i| plot.children.remove(i));
	if let Some(p) = pdf {
		let mut e = p.element(ns);
		if let Some(old) = old.as_ref().and_then(Node::as_element) {
			colour::keep(&mut e, old, ns);
		}
		insert(plot, ns, e, &["ShowMoveableLine", "PlotLine", "PlotElement"]);
	}
	Ok(())
}

/// Actions ▸ Sort: `sortOrder`, and an `AxisCell` per category at the end of the horizontal axis (none for
/// alphabetical order, run 9).
fn set_sort(w: &mut Element, ns: &Ns, sort: Sort, places: &[usize]) -> Result<(), Error> {
	let plot = plot_of(w, ns).ok_or_else(|| structure("Data & Statistics page without a plot"))?;
	let order = match sort {
		Sort::Alpha => "0",
		Sort::List => "1",
		Sort::Value => "3",
	};
	put(plot, ns, "sortOrder", order, &["right"]);
	let graph = need(need(w, ns, "DG_WIDGET")?, ns, "DG_GRAPH")?;
	let axis = need(graph, ns, "DG_AXIS")?;
	remove(axis, ns, "AxisCell");
	if sort != Sort::Alpha {
		for p in places {
			insert(
				axis,
				ns,
				ns.text_element("AxisCell", &p.to_string()),
				&["Label", "AxisCell"],
			);
		}
	}
	Ok(())
}

/// Sets the world ranges of the page's axes, the horizontal one first.
fn set_window(w: &mut Element, ns: &Ns, ranges: [Option<[f64; 2]>; 2]) -> Result<(), Error> {
	let ok = |[lo, hi]: &[f64; 2]| lo.is_finite() && hi.is_finite() && lo < hi;
	if !ranges.iter().flatten().all(ok) {
		return Err(invalid("this window is empty"));
	}
	let graph = need(need(w, ns, "DG_WIDGET")?, ns, "DG_GRAPH")?;
	let axes = graph
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.filter(|e| ns.is(e, "DG_AXIS"));
	for (axis, range) in axes.zip(ranges) {
		if let Some([lo, hi]) = range {
			put(axis, ns, "WorldMin", &dg_number(lo), &["AxisMax"]);
			put(axis, ns, "WorldMax", &dg_number(hi), &["WorldMin"]);
		}
	}
	Ok(())
}

/// The page's plot (`DG_PLOT`).
fn plot_of<'a>(w: &'a mut Element, ns: &Ns) -> Option<&'a mut Element> {
	let graph = need(need(w, ns, "DG_WIDGET").ok()?, ns, "DG_GRAPH").ok()?;
	need(graph, ns, "DG_PLOT").ok()
}

/// Adds a list to the data source, which keeps every list the page has used.
fn add_source(root: &mut Element, ns: &Ns, v: &AxisVar) -> Result<(), Error> {
	let src = need(root, ns, "DG_DATASRC")?;
	let known = src.elements().any(|a| {
		ns.child(a, "AttrName")
			.is_some_and(|n| crate::sym::same_name(&n.text(), &v.name))
	});
	if !known {
		insert(src, ns, source_entry(ns, v), &["DG_ATTRIBUTE"]);
	} else if !v.categories.is_empty() {
		colour_categories(src, ns, v);
	}
	Ok(())
}

/// Plots `plot` with the sums of `list` for bars, as [`DataStatsEdit::Summary`]: TI's plot of the list on one axis with
/// the summary list on the other.
fn summary_page(w: &mut Element, ns: &Ns, plot: PlotSpec, list: &str) -> Result<(), Error> {
	let (kind, lying) = (plot.kind, plot.x.is_none());
	if !matches!(kind, PlotKind::Histogram | PlotKind::BarChart | PlotKind::PieChart) || !crate::sym::valid_name(list) {
		return Err(invalid("a summary list needs a histogram, a bar chart or a pie chart"));
	}
	plot_page(w, ns, plot)?;
	let root = need(w, ns, "DG_WIDGET")?;
	let name = list.to_owned();
	let categories = Vec::new();
	add_source(root, ns, &AxisVar { name, categories })?;
	let graph = need(root, ns, "DG_GRAPH")?;
	let place = if lying { ("1", "XAxis") } else { ("2", "YAxis") };
	let attr = attr_element(ns, "AddFreqAttr", list, place, ("3", "FrequencyNumeric"));
	insert(graph, ns, attr, &["right", "XAttr", "YAttr"]);
	put(need(graph, ns, "DG_PLOT")?, ns, "FreqAttr", list, &["Caption"]);
	if kind == PlotKind::PieChart {
		return Ok(());
	}
	let axis = count_axis(graph, ns, lying)?;
	put(axis, ns, "ScaleMode", "3", &["TicsEnabled"]);
	put(axis, ns, "ScaleMode2", "3", &["ScaleMode"]);
	put(axis, ns, "ScaleMode3", "5", &["ScaleMode2"]);
	put(axis, ns, "Label", list, &["LabelMode"]);
	Ok(())
}

/// Plots lists on the page, as [`DataStatsEdit::Plot`].
fn plot_page(w: &mut Element, ns: &Ns, spec: PlotSpec) -> Result<(), Error> {
	check(&spec)?;
	let old = read(w, ns);
	editor_states(w, ns, spec.kind);
	let root = need(w, ns, "DG_WIDGET")?;
	for v in [&spec.x, &spec.y].into_iter().flatten() {
		add_source(root, ns, v)?;
	}
	let graph = need(root, ns, "DG_GRAPH")?;
	for old in ["XAttr", "YAttr", "AddAttr", "AddFreqAttr"] {
		remove(graph, ns, old);
	}
	let categorical = spec.x.as_ref().is_some_and(|x| !x.categories.is_empty());
	// A list of names on y alone.
	let named = spec.x.is_none() && spec.y.as_ref().is_some_and(|y| !y.categories.is_empty());
	let upright = (categorical || spec.x.is_none()) && spec.y.is_some() && !named;
	let alone = upright && !categorical;
	if let Some(x) = &spec.x {
		let role = if upright {
			("6", "SplitNominal")
		} else if categorical {
			("4", "PrimaryNominal")
		} else {
			("1", "PrimaryNumeric")
		};
		let e = attr_element(ns, "XAttr", &x.name, ("1", "XAxis"), role);
		insert(graph, ns, e, &["right"]);
	}
	if let Some(y) = &spec.y {
		let role = if upright {
			("1", "PrimaryNumeric")
		} else if named {
			("4", "PrimaryNominal")
		} else if y.categories.is_empty() {
			("2", "SecondaryNumeric")
		} else {
			("6", "SplitNominal")
		};
		let e = attr_element(ns, "YAttr", &y.name, ("2", "YAxis"), role);
		insert(graph, ns, e, &["right", "XAttr"]);
	}
	let kind = spec.kind;
	// The bars of the list on y: the horizontal axis counts them; that of a normal probability plot shows z.
	let lying = alone && kind == PlotKind::Histogram || named && kind == PlotKind::BarChart;
	let quantiles = alone && kind == PlotKind::NormalProbability;
	// TI's axis band is a pixel higher under category names.
	let bottom = match (&spec.x, categorical) {
		(None, _) if !lying && !quantiles => "192",
		(Some(_), true) => "171",
		_ => "170",
	};
	let band = match (upright, alone) {
		(_, true) if !lying => 40,
		(true, _) => 48,
		_ if named => 41,
		_ => kind.band(spec.y.is_some()),
	};
	let band = band.to_string();
	let x_range = spec.x_range.unwrap_or([0.0, 1.0]);
	let y_range = spec.y_range.unwrap_or([0.0, 1.0]);
	// The plot's world fields cache the axis ranges shown before (TI's own values carried over).
	let shown: Vec<[String; 2]> = ns
		.children(graph, "DG_AXIS")
		.map(|a| {
			[
				ns.text(a, "WorldMin").unwrap_or_default(),
				ns.text(a, "WorldMax").unwrap_or_default(),
			]
		})
		.collect();
	let plot = need(graph, ns, "DG_PLOT")?;
	if ns.text(plot, "FreqAttr").is_some_and(|t| !t.trim().is_empty()) {
		put(plot, ns, "FreqAttr", " ", &[]);
	}
	// TI leaves the plot's vertical range when a lying histogram gets a summary list.
	let lay = lying && ns.child(plot, "Histogram").is_some();
	let ty = need(plot, ns, "PlotType")?;
	ty.set_attr("galileoType", &kind.galileo().to_string());
	// TI leaves `>` unescaped here.
	ty.children = vec![Node::Text(kind.text().into())];
	put(plot, ns, "PlotType2", &kind.code().to_string(), &["PlotType"]);
	// A pie chart has no axes: its plot reaches the page's foot.
	let (plot_bottom, plot_left) = if kind == PlotKind::PieChart {
		("192", "20")
	} else {
		(bottom, band.as_str())
	};
	put(plot, ns, "bottom", plot_bottom, &["top"]);
	put(plot, ns, "left", plot_left, &["bottom"]);
	// TI sorts the rows of a split box plot (it writes 1 on saving one).
	let sorted = kind == PlotKind::Box && spec.y.is_some() && !alone;
	put(plot, ns, "sortOrder", if sorted { "1" } else { "0" }, &["right"]);
	// A scatter plot leaves them (TI keeps the new page's 0 to 1).
	if let (false, [h, v]) = (kind.two_lists() || (alone || named) && !lying, shown.as_slice()) {
		if matches!(kind, PlotKind::Histogram | PlotKind::NormalProbability) || spec.y.is_some() {
			put(plot, ns, "MinWorldX", &h[0], &["sortOrder"]);
			put(plot, ns, "MaxWorldX", &h[1], &["MinWorldX"]);
		}
		if spec.y.is_some() && !lay {
			put(plot, ns, "MinWorldY", &v[0], &["MaxWorldX"]);
			put(plot, ns, "MaxWorldY", &v[1], &["MinWorldY"]);
		}
	}
	for old in ["WhiskerType", "Histogram", "LineBetweenPoints", "allLabelsShowing"] {
		remove(plot, ns, old);
	}
	// Another plot of the same list keeps the vertical lines and the values on its axis **[TI]**.
	let same = |old: &Option<String>, new: &Option<AxisVar>| match (old, new) {
		(Some(a), Some(b)) => crate::sym::same_name(a, &b.name),
		(a, b) => a.is_none() && b.is_none(),
	};
	let same = same(&old.x, &spec.x) && same(&old.y, &spec.y) && !categorical && !kind.two_lists();
	let stays = |e: &Element| {
		matches!(e.attr("type").as_deref(), Some("UnivarX" | "UnivarY"))
			|| e.attr("ElementType").as_deref() == Some("value")
	};
	plot.children.retain(|c| {
		c.as_element().is_none_or(|e| {
			let drawn = ns.is(e, "PlotLine") || ns.is(e, "PlotElement");
			!drawn || same && stays(e)
		})
	});
	let lines = if ns.child(plot, "PlotLine").is_some() { "1" } else { "0" };
	put(plot, ns, "ShowMoveableLine", lines, &["ShowLeastSquareLine"]);
	// Bar and pie charts show category labels only on demand (Plot Properties > Show All Labels).
	let labels = matches!(kind, PlotKind::BarChart | PlotKind::PieChart);
	if labels {
		insert(
			plot,
			ns,
			ns.text_element("allLabelsShowing", "0"),
			&["ShowMoveableLine"],
		);
	}
	if kind.two_lists() {
		let lines = if kind == PlotKind::XyLine { "1" } else { "0" };
		insert(
			plot,
			ns,
			ns.text_element("LineBetweenPoints", lines),
			&["ShowMoveableLine", "PlotLine", "PlotElement"],
		);
	}
	let extra = match kind {
		PlotKind::Box => Some(ns.text_element("WhiskerType", "1")),
		PlotKind::Histogram => spec.bins.map(|b| histogram(ns, b, lying)),
		PlotKind::NormalProbability => spec.normal.map(|[m, s]| normal_line(ns, m, s, alone)),
		_ => None,
	};
	if let Some(e) = extra {
		insert(plot, ns, e, &["ShowMoveableLine", "PlotLine", "PlotElement"]);
	}
	let inst = need(plot, ns, "PlotInstance")?;
	inst.set_attr("type", &kind.galileo().to_string());
	inst.self_closing = false;
	inst.children = if labels {
		vec![Node::Element(ns.text_element("allLabelsShowing", "0"))]
	} else if kind.two_lists() {
		let flag = |local: &str| {
			Element::new(&ns.name(local))
				.attr_with("value", "0")
				.attr_with("name", "false")
				.closed()
		};
		let at = Element::new(&ns.name("LegendLocation"))
			.attr_with("x", "0")
			.attr_with("y", "0")
			.closed();
		[flag("ShowLegend"), at, flag("LegendHasDragged")]
			.map(Node::Element)
			.into()
	} else {
		Vec::new()
	};
	let mut axes: Vec<&mut Element> = graph
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.filter(|e| ns.is(e, "DG_AXIS"))
		.collect();
	let [h, v] = axes.as_mut_slice() else {
		return Err(structure("Data & Statistics page without its two axes"));
	};
	put(h, ns, "top", bottom, &["AXIS_DATA"]);
	// A residual plot had moved it up.
	put(h, ns, "bottom", "212", &["top"]);
	put(h, ns, "left", &band, &["bottom"]);
	put(h, ns, "AxisMin", &band, &["right"]);
	put(h, ns, "WorldMin", &dg_number(x_range[0]), &["AxisMax"]);
	put(h, ns, "WorldMax", &dg_number(x_range[1]), &["WorldMin"]);
	let numeric_x = spec.x.is_some() && !categorical;
	let flag = |on: bool| if on { "1" } else { "0" };
	put(
		h,
		ns,
		"TicsEnabled",
		flag(numeric_x || lying || quantiles),
		&["FrequencyAxis"],
	);
	let modes = match (numeric_x, lying) {
		(true, _) => ["3", "3", "5"],
		(_, true) => ["0", "0", "0"],
		_ if quantiles => ["3", "4", "4"],
		_ => ["3", "3", "3"],
	};
	put(h, ns, "ScaleMode", modes[0], &["TicsEnabled"]);
	put(h, ns, "ScaleMode2", modes[1], &["ScaleMode"]);
	put(h, ns, "ScaleMode3", modes[2], &["ScaleMode2"]);
	put(
		h,
		ns,
		"LockedZero",
		flag(lying || alone && kind == PlotKind::Box),
		&["WorldMax"],
	);
	put(
		h,
		ns,
		"FrequencyAxis",
		flag(lying || quantiles || upright && !alone),
		&["LockedZero"],
	);
	remove(h, ns, "AxisCell");
	match &spec.x {
		Some(x) => put(h, ns, "Label", &x.name, &["LabelMode"]),
		None if lying => put(h, ns, "Label", "Frequency", &["LabelMode"]),
		None => remove(h, ns, "Label"),
	}
	put(v, ns, "bottom", bottom, &["top"]);
	put(v, ns, "right", &band, &["left"]);
	put(v, ns, "AxisMax", bottom, &["AxisMin"]);
	put(v, ns, "WorldMin", &dg_number(y_range[0]), &["AxisMax"]);
	put(v, ns, "WorldMax", &dg_number(y_range[1]), &["WorldMin"]);
	let locked = !upright && !lying && matches!(kind, PlotKind::Box | PlotKind::Histogram | PlotKind::BarChart);
	put(v, ns, "LockedZero", if locked { "1" } else { "0" }, &["WorldMax"]);
	// A split dot plot stacks counts; a split box plot does not.
	let frequency = !alone
		&& !named
		&& matches!(
			kind,
			PlotKind::Histogram | PlotKind::NormalProbability | PlotKind::BarChart
		)
		|| (spec.y.is_some() && !upright && kind == PlotKind::Dot);
	put(
		v,
		ns,
		"FrequencyAxis",
		if frequency { "1" } else { "0" },
		&["LockedZero"],
	);
	let ticks = !named
		&& matches!(
			kind,
			PlotKind::Histogram | PlotKind::NormalProbability | PlotKind::BarChart
		)
		|| kind.two_lists()
		|| upright;
	put(v, ns, "TicsEnabled", if ticks { "1" } else { "0" }, &["FrequencyAxis"]);
	let modes = match kind {
		PlotKind::Histogram | PlotKind::BarChart if !lying => ["0", "0", "0"],
		PlotKind::NormalProbability if !alone => ["3", "4", "4"],
		PlotKind::Scatter | PlotKind::XyLine => ["3", "3", "5"],
		_ if upright => ["3", "3", "5"],
		_ => ["3", "3", "3"],
	};
	put(v, ns, "ScaleMode", modes[0], &["TicsEnabled"]);
	put(v, ns, "ScaleMode2", modes[1], &["ScaleMode"]);
	put(v, ns, "ScaleMode3", modes[2], &["ScaleMode2"]);
	let label = match (&spec.y, kind) {
		(_, PlotKind::Histogram | PlotKind::BarChart) if !lying => Some("Frequency"),
		(Some(y), _) => Some(y.name.as_str()),
		_ => None,
	};
	match label {
		Some(l) => put(v, ns, "Label", l, &["LabelMode"]),
		None => remove(v, ns, "Label"),
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	pub(super) fn widget(dg: &str) -> Element {
		let text = format!(
			"<wdgt xmlns:dg=\"urn:TI.DataGrapher\" type=\"TI.DataGrapher\" ver=\"1.0\">{}<dg:mFlags>3072</dg:mFlags></wdgt>",
			dg.trim_end()
		);
		xml::parse(&text).expect("parses").root
	}

	fn dg_widget(w: &Element) -> String {
		w.elements().next().expect("DG_WIDGET").to_xml()
	}

	fn num(name: &str) -> Option<AxisVar> {
		Some(AxisVar {
			name: name.into(),
			categories: Vec::new(),
		})
	}

	/// The lower ends of the axes of run 3's scatter plot, as TI wrote them.
	const TI_LOW: [&str; 2] = ["9.999999999999997E-00002", "6.999999999999999E-00001"];

	/// TI's page after each step of run 1 (tns-format 7.8): the edit on one step's page gives the next one.
	#[test]
	fn plots_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let ti = |n: u32| match n {
			11 => include_str!("../../tests/datastats/ti-11.xml"),
			12 => include_str!("../../tests/datastats/ti-12.xml"),
			13 => include_str!("../../tests/datastats/ti-13.xml"),
			14 => include_str!("../../tests/datastats/ti-14.xml"),
			_ => include_str!("../../tests/datastats/ti-15.xml"),
		};
		let dot = PlotSpec {
			x: num("num2"),
			y: None,
			kind: PlotKind::Dot,
			x_range: Some([0.4, 7.599_999_999_999_999]),
			y_range: None,
			bins: None,
			normal: None,
		};
		let steps = [
			(11, 12, dot.clone()),
			(
				12,
				13,
				PlotSpec {
					kind: PlotKind::Box,
					..dot.clone()
				},
			),
			(
				12,
				14,
				PlotSpec {
					kind: PlotKind::Histogram,
					x_range: Some([0.5, 9.5]),
					y_range: Some([0.0, 2.3]),
					bins: Some([1.0, 1.0, 0.0]),
					..dot.clone()
				},
			),
			(
				12,
				15,
				PlotSpec {
					kind: PlotKind::NormalProbability,
					y_range: Some([-1.840_944_653_897_49, 1.840_944_653_897_49]),
					normal: Some([3.875, 2.031_009_601_160_4]),
					..dot.clone()
				},
			),
		];
		for (from, to, spec) in steps {
			let mut w = widget(ti(from));
			apply(&mut w, &ns, DataStatsEdit::Plot(spec)).expect("applies");
			assert_eq!(dg_widget(&w), dg_widget(&widget(ti(to))), "{from} to {to}");
		}
		// Only a list on y: upright, and between dot plot and box plot.
		let alone = [
			include_str!("../../tests/datastats/ti-106.xml"),
			include_str!("../../tests/datastats/ti-107.xml"),
		];
		for (from, to, kind) in [(1, 0, PlotKind::Dot), (0, 1, PlotKind::Box)] {
			let mut w = widget(alone[from]);
			let page = read(&w, &ns);
			assert_eq!((page.x, page.y.as_deref()), (None, Some("a1")));
			let spec = PlotSpec {
				x: None,
				y: num("a1"),
				kind,
				x_range: None,
				y_range: Some([0.099_999_999_999_999_97, 10.9]),
				bins: None,
				normal: None,
			};
			apply(&mut w, &ns, DataStatsEdit::Plot(spec)).expect("applies");
			// No f64 prints TI's last digit here.
			let theirs = dg_widget(&widget(alone[to])).replace("9999997E-00002", "9999996E-00002");
			assert_eq!(dg_widget(&w), theirs);
		}
		// Its histogram lies, and Add X Summary List makes its bars sums; TI's 1.15 × 3 and 1.15 × 23 are a digit lower.
		let lying = |top: f64| PlotSpec {
			x: None,
			y: num("a1"),
			kind: PlotKind::Histogram,
			x_range: Some([0.0, top]),
			y_range: Some([0.5, 12.5]),
			bins: Some([1.0, 1.0, 0.0]),
			normal: None,
		};
		let theirs = |xml: &str| {
			dg_widget(&widget(xml))
				.replace("3.449999999999999E+00000", &dg_number(1.15 * 3.0))
				.replace("2.644999999999999E+00001", &dg_number(1.15 * 23.0))
		};
		let mut w = widget(alone[1]);
		apply(&mut w, &ns, DataStatsEdit::Plot(lying(1.15 * 3.0))).expect("lying histogram");
		assert_eq!(dg_widget(&w), theirs(include_str!("../../tests/datastats/ti-123.xml")));
		let page = read(&w, &ns);
		assert!(page.lying() && page.binned() == Some("a1"));
		let mut percent = w.clone();
		apply(&mut percent, &ns, DataStatsEdit::Scale(HistogramScale::Percent, 40.0)).expect("scale");
		let page = read(&percent, &ns);
		assert_eq!(
			(page.scale(), page.range(true)),
			(HistogramScale::Percent, Some([0.0, 40.0]))
		);
		assert_eq!(page.range(false), Some([0.5, 12.5]));
		let plot = lying(1.15 * 23.0);
		let list = "b1".to_owned();
		apply(&mut w, &ns, DataStatsEdit::Summary { plot, list }).expect("sums");
		assert_eq!(dg_widget(&w), theirs(include_str!("../../tests/datastats/ti-124.xml")));
		assert_eq!(read(&w, &ns).plots[0].summary.as_deref(), Some("b1"));
		// Its line and value lie too, and stay on the normal probability plot, whose axes change places. TI only moves
		// the labels.
		let mut w = widget(include_str!("../../tests/datastats/ti-125.xml"));
		let plot = &read(&w, &ns).plots[0];
		let (line, value) = (plot.movables[0].clone(), plot.plotted[0].clone());
		assert!(line.on_y && line.vertical && line.m == 5.5 && !value.function);
		let normal = PlotSpec {
			kind: PlotKind::NormalProbability,
			x_range: Some([-1.911_862_580_136_546, 1.911_862_580_136_546]),
			y_range: Some([0.099_999_999_999_999_97, 10.9]),
			bins: None,
			normal: Some([33.0 / 9.0, 7.0_f64.sqrt()]),
			..lying(1.0)
		};
		apply(&mut w, &ns, DataStatsEdit::Plot(normal)).expect("normal probability plot");
		let mut theirs = widget(include_str!("../../tests/datastats/ti-126.xml"));
		for w in [&mut w, &mut theirs] {
			assert_eq!(read(w, &ns).plots[0].plotted.len(), 1);
			apply(w, &ns, DataStatsEdit::RemovePlotted(value.name.clone())).expect("value off");
			apply(w, &ns, DataStatsEdit::RemoveMovableLine(line.name.clone())).expect("line off");
			assert!(read(w, &ns).plots[0].movables.is_empty());
			apply(w, &ns, DataStatsEdit::MovableLine(line.clone())).expect("line on");
		}
		let [xml, theirs] = [&w, &theirs].map(|w| dg_widget(w).replace("9999997E-00002", "9999996E-00002"));
		assert_eq!(xml, theirs);
		assert!(xml.contains("<dg:PlotLine type=\"UnivarY\"><dg:SymName>m1<"), "{xml}");
		// Another plot of the list stands again.
		let mut w = widget(include_str!("../../tests/datastats/ti-124.xml"));
		let dot = PlotSpec {
			kind: PlotKind::Dot,
			bins: None,
			x_range: None,
			..lying(1.0)
		};
		apply(&mut w, &ns, DataStatsEdit::Plot(dot)).expect("dot plot");
		let xml = dg_widget(&w);
		assert!(!xml.contains("AddFreqAttr") && !xml.contains(">Frequency<"), "{xml}");
		// Run 3: a scatter plot of a1 and b1 and the same plot as an X-Y line plot.
		let scatter = PlotSpec {
			x: num("a1"),
			y: num("b1"),
			kind: PlotKind::Scatter,
			x_range: parse_number(TI_LOW[0]).map(|lo| [lo, 10.9]),
			y_range: parse_number(TI_LOW[1]).map(|lo| [lo, 16.3]),
			bins: None,
			normal: None,
		};
		let line = PlotSpec {
			kind: PlotKind::XyLine,
			..scatter.clone()
		};
		let three = |n: u32| match n {
			31 => include_str!("../../tests/datastats/ti-31.xml"),
			_ => include_str!("../../tests/datastats/ti-32.xml"),
		};
		for (from, to, spec) in [(31, 32, line), (32, 31, scatter)] {
			let mut w = widget(three(from));
			apply(&mut w, &ns, DataStatsEdit::Plot(spec)).expect("applies");
			// Byte for byte: only `LineBetweenPoints` changes, the window keeps TI's digits.
			assert_eq!(dg_widget(&w), dg_widget(&widget(three(to))), "{from} to {to}");
			let kind = if to == 32 { PlotKind::XyLine } else { PlotKind::Scatter };
			assert_eq!(read(&w, &ns).kind(), Some(kind));
		}
		let page = read(&widget(ti(15)), &ns);
		assert_eq!(page.kind(), Some(PlotKind::NormalProbability));
		assert!(page.plots[0].curves.is_empty());
		assert_eq!(page.x.as_deref(), Some("num2"));
		assert_eq!(page.range(true), Some([0.4, 7.599_999_999_999_999]));
		assert_eq!(read(&widget(ti(11)), &ns).caption(), Some("zcat"));
	}

	/// TI, session 8: a vertical line and a plotted value stay through dot plot, box plot, histogram and back.
	#[test]
	fn another_plot_of_one_list_keeps_its_lines_and_values() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let mut w = widget(include_str!("../../tests/datastats/ti-12.xml"));
		let line = Movable {
			name: "m1".into(),
			m: 5.5,
			vertical: true,
			..Movable::default()
		};
		let value = Plotted {
			name: "v1".into(),
			expression: "4".into(),
			shown: "4.".into(),
			function: false,
		};
		apply(&mut w, &ns, DataStatsEdit::MovableLine(line.clone())).expect("line");
		apply(&mut w, &ns, DataStatsEdit::Plotted(value.clone())).expect("value");
		let dot = dg_widget(&w);
		let plot = |kind, x: &str, bins, normal| PlotSpec {
			x: num(x),
			y: None,
			kind,
			x_range: Some([0.4, 7.599_999_999_999_999]),
			y_range: None,
			bins,
			normal,
		};
		for (spec, order) in [
			(plot(PlotKind::Box, "num2", None, None), "WhiskerType"),
			(
				plot(PlotKind::Histogram, "num2", Some([1.0, 1.0, 0.0]), None),
				"Histogram>",
			),
			(
				plot(PlotKind::NormalProbability, "num2", None, Some([4.0, 2.0])),
				"QuantileFunction",
			),
		] {
			apply(&mut w, &ns, DataStatsEdit::Plot(spec)).expect("applies");
			let page = read(&w, &ns);
			assert_eq!(
				(&page.plots[0].movables[..], &page.plots[0].plotted[..]),
				(&[line.clone()][..], &[value.clone()][..])
			);
			// TI's order: the lines, the values, then what belongs to the plot type.
			let xml = dg_widget(&w);
			let at = [
				"<dg:ShowMoveableLine>1<",
				"<dg:PlotLine ",
				"ElementType=\"value\"",
				order,
				"<dg:PlotInstance",
			];
			let at = at.map(|t| xml.find(t).unwrap_or_else(|| panic!("{t}: {xml}")));
			assert!(at.is_sorted(), "{order}: {at:?}");
		}
		apply(
			&mut w,
			&ns,
			DataStatsEdit::Plot(plot(PlotKind::Dot, "num2", None, None)),
		)
		.expect("applies");
		let plot_of =
			|xml: &str| xml[xml.find("<dg:FreqType").expect("plot")..xml.find("</dg:DG_PLOT").expect("end")].to_owned();
		assert_eq!(plot_of(&dg_widget(&w)), plot_of(&dot));
		// Another list has other values: its plot starts empty.
		apply(
			&mut w,
			&ns,
			DataStatsEdit::Plot(plot(PlotKind::Dot, "num3", None, None)),
		)
		.expect("applies");
		let page = read(&w, &ns);
		assert!(page.plots[0].movables.is_empty() && page.plots[0].plotted.is_empty());
	}

	/// Run 6's page 1.3 holds a movable line, a plotted value, a plotted function and a residual plot: X-Y Line Plot
	/// and back change only `LineBetweenPoints`, as TI's Connect Data Points does (run 7).
	#[test]
	fn xy_line_switch_keeps_every_element_of_a_ti_page() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let ti = include_str!("../../tests/datastats/ti-66.xml");
		let scatter = PlotSpec {
			x: num("x3"),
			y: num("y3"),
			kind: PlotKind::Scatter,
			x_range: Some([0.0, 6.0]),
			y_range: Some([0.0, 10.0]),
			bins: None,
			normal: None,
		};
		let xy = PlotSpec {
			kind: PlotKind::XyLine,
			..scatter.clone()
		};
		let mut w = widget(ti);
		apply(&mut w, &ns, DataStatsEdit::Plot(xy)).expect("xy line");
		let joined = dg_widget(&widget(ti)).replace("<dg:LineBetweenPoints>0<", "<dg:LineBetweenPoints>1<");
		assert_eq!(dg_widget(&w), joined);
		assert_eq!(read(&w, &ns).kind(), Some(PlotKind::XyLine));
		apply(&mut w, &ns, DataStatsEdit::Plot(scatter)).expect("scatter");
		assert_eq!(dg_widget(&w), dg_widget(&widget(ti)));
	}

	/// Run 6, page 1.3: Plot Value `3`, then Plot Function `x+1`, then Remove of the function, as TI wrote them.
	#[test]
	fn plotted_values_and_functions_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let (s4, s5, s6) = (
			include_str!("../../tests/datastats/ti-64.xml"),
			include_str!("../../tests/datastats/ti-65.xml"),
			include_str!("../../tests/datastats/ti-66.xml"),
		);
		let value = Plotted {
			name: "v1".into(),
			expression: "3".into(),
			shown: "3.".into(),
			function: false,
		};
		let function = Plotted {
			name: "f1".into(),
			expression: "x+1".into(),
			shown: "x+1".into(),
			function: true,
		};
		let mut w = widget(s4);
		apply(&mut w, &ns, DataStatsEdit::Plotted(value.clone())).expect("plot value");
		assert_eq!(dg_widget(&w), dg_widget(&widget(s5)));
		assert_eq!(read(&w, &ns).plots[0].plotted, std::slice::from_ref(&value));
		// The residual plot moves to the new function.
		apply(&mut w, &ns, DataStatsEdit::Plotted(function.clone())).expect("plot function");
		assert_eq!(dg_widget(&w), dg_widget(&widget(s6)));
		// Run 6, s-07: Remove takes the function's element off and the residual plot goes back to the line; f1 stays a
		// variable of the problem.
		apply(&mut w, &ns, DataStatsEdit::RemovePlotted("f1".into())).expect("remove");
		assert_eq!(dg_widget(&w), dg_widget(&widget(s5)));
		// The same value again replaces its own element.
		apply(&mut w, &ns, DataStatsEdit::Plotted(value.clone())).expect("again");
		assert_eq!(dg_widget(&w), dg_widget(&widget(s5)));
		// TI's page with the residual plot on f1 reads back; without v1 the plot stays on f1.
		let mut w = widget(s6);
		assert_eq!(read(&w, &ns).plots[0].plotted, [value, function]);
		apply(&mut w, &ns, DataStatsEdit::RemovePlotted("v1".into())).expect("remove v1");
		let plot = read(&w, &ns).plots.remove(0);
		assert_eq!(
			(plot.plotted.len(), plot.residual),
			(1, Some(ResidualTarget::Function("f1".into())))
		);
		// A case plot has no numeric axis for a value.
		let mut empty = new_widget().expect("new page");
		let p = Plotted {
			name: "v1".into(),
			expression: "3".into(),
			shown: "3.".into(),
			function: false,
		};
		assert!(apply(&mut empty, &ns, DataStatsEdit::Plotted(p)).is_err());
	}

	/// Runs 6 and 7: Show Residual Plot on TI's pages, of a movable line and of a fit, gives TI's pages but for the
	/// places of the labels; Hide gives them back.
	#[test]
	fn residual_plots_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		// TI places the labels anew, and starts from its own band.
		let same = |xml: String| -> String {
			xml.split("<dg:Text")
				.map(|t| {
					t.split_once('>').map_or(t, |(k, r)| {
						if k.len() < 7 {
							r.trim_start_matches(char::is_numeric)
						} else {
							t
						}
					})
				})
				.collect()
		};
		let line = ResidualTarget::Line("m2".into());
		for (before, after, target, range) in [
			(
				include_str!("../../tests/datastats/ti-63.xml"),
				include_str!("../../tests/datastats/ti-64.xml"),
				line,
				[-6.154637482900139e-1, 1.778823529411766],
			),
			(
				include_str!("../../tests/datastats/ti-71.xml"),
				include_str!("../../tests/datastats/ti-72.xml"),
				ResidualTarget::Fit(Regression::LinearMx),
				[-3.004761904761959, 3.98095238095236],
			),
		] {
			let mut w = widget(before);
			assert_eq!(read(&w, &ns).plots[0].residual, None);
			apply(&mut w, &ns, DataStatsEdit::ResidualPlot(Some((target.clone(), range)))).expect("show");
			assert_eq!(same(dg_widget(&w)), same(dg_widget(&widget(after))));
			assert_eq!(read(&w, &ns).plots[0].residual, Some(target));
			apply(&mut w, &ns, DataStatsEdit::ResidualPlot(None)).expect("hide");
			let ti = dg_widget(&widget(before)).replace(">40</dg:", ">48</dg:");
			assert_eq!(dg_widget(&w), ti);
			let gone = ResidualTarget::Fit(Regression::Cubic);
			assert!(apply(&mut w, &ns, DataStatsEdit::ResidualPlot(Some((gone, range)))).is_err());
			assert_eq!(dg_widget(&w), ti);
		}
		// Without its last line the residual plot goes too.
		let mut w = widget(include_str!("../../tests/datastats/ti-64.xml"));
		apply(&mut w, &ns, DataStatsEdit::RemoveMovableLine("m2".into())).expect("remove");
		assert_eq!(read(&w, &ns).plots[0].residual, None);
		assert!(!dg_widget(&w).contains("Residual"));
	}

	/// Show All Labels on TI's bar chart sets `allLabelsShowing` in the plot and its `PlotInstance`; Hide
	/// gives TI's page back; a page that is not a bar or pie chart is refused.
	#[test]
	fn all_labels_switch_on_a_bar_chart() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let ti = include_str!("../../tests/datastats/ti-42.xml");
		let mut w = widget(ti);
		assert!(!read(&w, &ns).plots[0].all_labels);
		apply(&mut w, &ns, DataStatsEdit::AllLabels(true)).expect("show");
		let want = dg_widget(&widget(ti)).replace("<dg:allLabelsShowing>0<", "<dg:allLabelsShowing>1<");
		assert_eq!(dg_widget(&w), want);
		assert!(read(&w, &ns).plots[0].all_labels);
		apply(&mut w, &ns, DataStatsEdit::AllLabels(false)).expect("hide");
		assert_eq!(dg_widget(&w), dg_widget(&widget(ti)));
		let mut hist = widget(include_str!("../../tests/datastats/ti-14.xml"));
		assert!(apply(&mut hist, &ns, DataStatsEdit::AllLabels(true)).is_err());
	}

	/// Run 9: List Order and Value Order on a bar chart, then Alpha Order.
	#[test]
	fn sorting_is_written_as_ti_writes_it() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let mut w = widget(include_str!("../../tests/datastats/ti-99.xml"));
		let sort = |w: &Element| read(w, &ns).plots[0].sort;
		// TI wrote 1 here and drew a to g.
		assert_eq!(sort(&w), Sort::Alpha);
		let places = vec![3, 1, 0, 2, 4, 5, 6];
		apply(&mut w, &ns, DataStatsEdit::Sort(Sort::List, places.clone())).expect("list order");
		assert_eq!(sort(&w), Sort::List);
		apply(&mut w, &ns, DataStatsEdit::Sort(Sort::Value, places)).expect("value order");
		let ti = widget(include_str!("../../tests/datastats/ti-100.xml"));
		assert_eq!(dg_widget(&w), dg_widget(&ti));
		assert_eq!(sort(&w), Sort::Value);
		apply(&mut w, &ns, DataStatsEdit::Sort(Sort::Alpha, Vec::new())).expect("alpha order");
		assert_eq!(sort(&w), Sort::Alpha);
	}

	/// Run 9: Split Categories by Variable on a bar chart and on a dot chart, and Remove Split Variable.
	#[test]
	fn split_categories_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let by = AxisVar {
			name: "a1".into(),
			categories: ["1", "10", "2", "3", "4", "5"].map(String::from).to_vec(),
		};
		for (before, after, top) in [
			(
				include_str!("../../tests/datastats/ti-101.xml"),
				include_str!("../../tests/datastats/ti-102.xml"),
				[3.3, 1.1],
			),
			(
				include_str!("../../tests/datastats/ti-103.xml"),
				include_str!("../../tests/datastats/ti-104.xml"),
				[1.0, 1.0],
			),
		] {
			let mut w = widget(before);
			// TI goes back to an earlier list order on the bar chart, and colours the split list at a later save.
			let colours = source_entry(&ns, &by).children.split_off(1);
			let colours: String = colours
				.iter()
				.filter_map(Node::as_element)
				.map(|c| {
					let value = c.attr("value").unwrap_or_default().into_owned();
					format!("<dg:Color value=\"{value}\">{}</dg:Color>", c.text())
				})
				.collect();
			let ti = dg_widget(&widget(after));
			let (head, rest) = ti.split_once("<dg:AxisCell>").unwrap_or((&ti, ""));
			let ti = format!("{head}{}", rest.rsplit_once("</dg:AxisCell>").map_or(rest, |r| r.1));
			apply(&mut w, &ns, DataStatsEdit::Split(Some(by.clone()), top[1])).expect("split");
			assert_eq!(dg_widget(&w).replace(&colours, ""), ti.replace(&colours, ""));
			assert!(dg_widget(&w).contains(&colours));
			assert_eq!(read(&w, &ns).split.as_deref(), Some("a1"));
			apply(&mut w, &ns, DataStatsEdit::Split(None, top[0])).expect("remove the split");
			let gone = read(&w, &ns);
			assert!(gone.split.is_none() && gone.axes[1].range.is_some_and(|r| (r[1] - top[0]).abs() < 1e-9));
			assert!(!dg_widget(&w).contains("Legend"));
		}
		let mut pie = widget(include_str!("../../tests/datastats/ti-14.xml"));
		assert!(apply(&mut pie, &ns, DataStatsEdit::Split(Some(by), 1.0)).is_err());
	}

	/// Run 9: Force Categorical X on a scatter plot (its note stays) and on a dot plot.
	#[test]
	fn forced_categories_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let plain = |w: &Element| {
			let mut out = dg_widget(w);
			// TI's caches: the windows shown before.
			for local in [
				"MinWorldX",
				"MaxWorldX",
				"MinWorldY",
				"MaxWorldY",
				"WorldMin",
				"WorldMax",
			] {
				let (open, close) = (format!("<dg:{local}>"), format!("</dg:{local}>"));
				out = out
					.split(&open)
					.map(|p| p.split_once(&close).map_or(p, |(_, rest)| rest))
					.collect::<Vec<_>>()
					.join(&open);
			}
			out
		};
		let a1 = || AxisVar {
			name: "a1".into(),
			categories: ["1", "10", "2", "3", "4", "5"].map(String::from).to_vec(),
		};
		let b1 = AxisVar {
			name: "b1".into(),
			categories: Vec::new(),
		};
		for (before, after, y, kind) in [
			(
				include_str!("../../tests/datastats/ti-95.xml"),
				include_str!("../../tests/datastats/ti-96.xml"),
				Some(b1),
				PlotKind::Dot,
			),
			(
				include_str!("../../tests/datastats/ti-97.xml"),
				include_str!("../../tests/datastats/ti-98.xml"),
				None,
				PlotKind::DotChart,
			),
		] {
			let mut w = widget(before);
			let spec = PlotSpec {
				x: Some(a1()),
				y_range: y.is_some().then_some([0.7, 16.3]),
				y,
				kind,
				x_range: None,
				bins: None,
				normal: None,
			};
			apply(&mut w, &ns, DataStatsEdit::Plot(spec)).expect("force categories");
			assert_eq!(plain(&w), plain(&widget(after)));
			assert_eq!(read(&w, &ns).nominal, [true, false]);
		}
	}

	/// Run 9, a histogram of `a1`: Show Normal PDF on the density scale, Frequency, Variable Bin Width by `bb`.
	#[test]
	fn histogram_properties_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let [density, pdf, frequency, variable] = [
			include_str!("../../tests/datastats/ti-91.xml"),
			include_str!("../../tests/datastats/ti-92.xml"),
			include_str!("../../tests/datastats/ti-93.xml"),
			include_str!("../../tests/datastats/ti-94.xml"),
		];
		// The bands and the plot's world fields are TI's caches of the last drawing.
		let plain = |w: &Element| {
			let mut out = dg_widget(w);
			for local in ["left", "right", "AxisMin", "MinWorldY", "MaxWorldY", "TextLeft"] {
				let (open, close) = (format!("<dg:{local}>"), format!("</dg:{local}>"));
				out = out
					.split(&open)
					.map(|p| p.split_once(&close).map_or(p, |(_, rest)| rest))
					.collect::<Vec<_>>()
					.join(&open);
			}
			out.replace(&dg_number(3.45), "3.449999999999999E+00000")
		};
		let normal = |factor: &str| {
			DataStatsEdit::NormalPdf(Some(NormalPdf {
				mean: 33.0 / 9.0,
				sd: 7f64.sqrt(),
				factor: factor.into(),
			}))
		};
		let mut w = widget(density);
		let plot = |w: &Element| read(w, &ns).plots[0].clone();
		assert_eq!((plot(&w).scale, plot(&w).normal_pdf), (HistogramScale::Density, None));
		apply(&mut w, &ns, normal("")).expect("PDF");
		assert_eq!(plain(&w), plain(&widget(pdf)));
		assert!(plot(&w).curves.is_empty(), "not a distribution's page");
		apply(&mut w, &ns, DataStatsEdit::Scale(HistogramScale::Frequency, 3.45)).expect("scale");
		apply(&mut w, &ns, normal("9*")).expect("PDF again");
		assert_eq!(plain(&w), plain(&widget(frequency)));
		assert_eq!(plot(&w).normal_pdf.as_deref(), Some("9*normPdf(x,3.66667,2.64575)"));
		apply(&mut w, &ns, DataStatsEdit::BinList("bb".into(), 0.0)).expect("bins");
		assert_eq!(plain(&w), plain(&widget(variable)));
		assert_eq!(plot(&w).bin_list.as_deref(), Some("bb"));
		// Equal Bin Width takes the list off again.
		let equal = DataStatsEdit::Bins {
			bins: [1.0, 1.0, 0.0],
			x_range: [0.5, 12.5],
			y_range: [0.0, 3.45],
		};
		apply(&mut w, &ns, equal).expect("equal bins");
		assert_eq!(plot(&w).bin_list, None);
		// Refused: a page without a histogram, a deviation of 0, a name that is none.
		let mut dot = widget(include_str!("../../tests/datastats/ti-11.xml"));
		assert!(apply(&mut dot, &ns, DataStatsEdit::Scale(HistogramScale::Percent, 40.0)).is_err());
		assert!(apply(&mut dot, &ns, DataStatsEdit::ExtendWhiskers(true)).is_err());
		let flat = NormalPdf {
			mean: 1.0,
			sd: 0.0,
			factor: String::new(),
		};
		assert!(apply(&mut w, &ns, DataStatsEdit::NormalPdf(Some(flat))).is_err());
		assert!(apply(&mut w, &ns, DataStatsEdit::BinList("1+1".into(), 0.0)).is_err());
	}

	/// Equal Bin Width on TI's histogram of run 1 (data 1 to 7): only the three bin numbers and the two windows
	/// change; a page without a histogram and bins of no width are refused.
	#[test]
	fn bin_settings_change_only_the_bins_and_the_window() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let ti = include_str!("../../tests/datastats/ti-14.xml");
		let mut w = widget(ti);
		assert_eq!(read(&w, &ns).plots[0].bins, Some([1.0, 1.0, 0.0]));
		let edit = |bins: [f64; 3]| DataStatsEdit::Bins {
			bins,
			x_range: [-1.75, 9.25],
			y_range: [0.0, 3.45],
		};
		apply(&mut w, &ns, edit([2.0, 0.25, 0.25])).expect("bins");
		let want = dg_widget(&widget(ti))
			.replace(
				"<dg:BinWidth>1.000000000000000E+00000<",
				"<dg:BinWidth>2.000000000000000E+00000<",
			)
			.replace(
				"<dg:BinEdge>1.000000000000000E+00000<",
				"<dg:BinEdge>2.500000000000000E-00001<",
			)
			.replace(
				"<dg:BinAlignment>0.00000<",
				"<dg:BinAlignment>2.500000000000000E-00001<",
			)
			.replace(
				"<dg:WorldMin>5.000000000000000E-00001<",
				"<dg:WorldMin>-1.750000000000000E+00000<",
			)
			.replace(
				"<dg:WorldMax>9.500000000000000E+00000<",
				"<dg:WorldMax>9.250000000000000E+00000<",
			)
			.replace(
				"<dg:WorldMax>2.300000000000000E+00000<",
				"<dg:WorldMax>3.450000000000000E+00000<",
			);
		assert_eq!(dg_widget(&w), want);
		assert_eq!(read(&w, &ns).plots[0].bins, Some([2.0, 0.25, 0.25]));
		let before = dg_widget(&w);
		assert!(apply(&mut w, &ns, edit([0.0, 0.25, 0.25])).is_err());
		assert!(apply(&mut w, &ns, edit([f64::NAN, 0.25, 0.25])).is_err());
		assert_eq!(dg_widget(&w), before);
		let mut dot = widget(include_str!("../../tests/datastats/ti-11.xml"));
		assert!(apply(&mut dot, &ns, edit([2.0, 0.25, 0.25])).is_err());
	}

	/// Run 4: a string list of 7 categories on x of a new page gives TI's dot chart, bar chart and pie chart.
	#[test]
	fn charts_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let dot = PlotSpec {
			x: Some(AxisVar {
				name: "e1".into(),
				categories: ["a", "b", "c", "d", "e", "f", "g"].map(String::from).into(),
			}),
			y: None,
			kind: PlotKind::DotChart,
			x_range: None,
			y_range: None,
			bins: None,
			normal: None,
		};
		let bar = PlotSpec {
			kind: PlotKind::BarChart,
			y_range: Some([0.0, 3.3]),
			..dot.clone()
		};
		let pie = PlotSpec {
			kind: PlotKind::PieChart,
			..dot.clone()
		};
		for (spec, ti) in [
			(dot.clone(), include_str!("../../tests/datastats/ti-41.xml")),
			(bar.clone(), include_str!("../../tests/datastats/ti-42.xml")),
			(pie.clone(), include_str!("../../tests/datastats/ti-43.xml")),
		] {
			let kind = spec.kind;
			let mut w = new_widget().expect("new page");
			apply(&mut w, &ns, DataStatsEdit::Plot(spec)).expect("applies");
			// TI's 1.1 × 3 is one digit lower than ours: compare it as a number. The caption is the problem's
			// (`share_sources`).
			let want = dg_widget(&widget(ti))
				.replace("3.299999999999999E+00000", &dg_number(3.3))
				.replace("<dg:Caption>e1<", "<dg:Caption> <");
			assert_eq!(dg_widget(&w), want, "{kind:?}");
			assert_eq!(read(&w, &ns).kind(), Some(kind));
		}
		// The same list on y alone: the bars lie, their axis is the horizontal one.
		let mut w = widget(include_str!("../../tests/datastats/ti-127.xml"));
		let lying = |of: &PlotSpec| PlotSpec {
			x: None,
			y: of.x.clone(),
			x_range: of.y_range,
			y_range: None,
			..of.clone()
		};
		for (spec, ti) in [
			(lying(&dot), include_str!("../../tests/datastats/ti-127.xml")),
			(lying(&bar), include_str!("../../tests/datastats/ti-128.xml")),
			(lying(&pie), include_str!("../../tests/datastats/ti-129.xml")),
			(lying(&dot), include_str!("../../tests/datastats/ti-127.xml")),
		] {
			let kind = spec.kind;
			apply(&mut w, &ns, DataStatsEdit::Plot(spec)).expect("applies");
			// A pie chart shows no axis: TI leaves the range of the bars before it there.
			let top = if kind == PlotKind::BarChart { 3.3 } else { 1.0 };
			let want = dg_widget(&widget(ti)).replace("3.299999999999999E+00000", &dg_number(top));
			assert_eq!(dg_widget(&w), want, "{kind:?} on y");
			assert_eq!(read(&w, &ns).kind(), Some(kind));
		}
	}

	/// A dot plot of `a1`, then Add Y Summary List with `b1`: TI's histogram of the sums. Another plot takes it off.
	#[test]
	fn summary_plots_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let dot = include_str!("../../tests/datastats/ti-121.xml");
		let mut w = widget(dot);
		let sums = PlotSpec {
			x: num("a1"),
			y: None,
			kind: PlotKind::Histogram,
			x_range: Some([0.5, 12.5]),
			y_range: Some([0.0, 1.15 * 23.0]),
			bins: Some([1.0, 1.0, 0.0]),
			normal: None,
		};
		let edit = |plot: &PlotSpec, list: &str| DataStatsEdit::Summary {
			plot: plot.clone(),
			list: list.into(),
		};
		apply(&mut w, &ns, edit(&sums, "b1")).expect("applies");
		// TI's band fits the labels, and the page is laid out anew when it opens; TI's 1.15 × 23 is one digit lower.
		let want = dg_widget(&widget(include_str!("../../tests/datastats/ti-122.xml")))
			.replace(">48<", ">40<")
			.replace("2.644999999999999E+00001", &dg_number(1.15 * 23.0));
		assert_eq!(dg_widget(&w), want);
		assert_eq!(read(&w, &ns).plots[0].summary.as_deref(), Some("b1"));
		let plain = PlotSpec {
			kind: PlotKind::Dot,
			bins: None,
			..sums.clone()
		};
		assert!(apply(&mut w, &ns, edit(&plain, "b1")).is_err() && apply(&mut w, &ns, edit(&sums, "2b")).is_err());
		assert_eq!(dg_widget(&w), want);
		apply(&mut w, &ns, DataStatsEdit::Plot(plain)).expect("dot plot");
		assert_eq!(read(&w, &ns).plots[0].summary, None);
		assert!(!dg_widget(&w).contains("AddFreqAttr"));
		assert_eq!(read(&widget(dot), &ns).plots[0].summary, None);
	}

	/// Run 6: Residuals ▸ Show Residual Squares on m2 of page 1.3, then Hide; X-Y Line Plot keeps them.
	#[test]
	fn residual_squares_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let before = include_str!("../../tests/datastats/ti-62.xml");
		let after = include_str!("../../tests/datastats/ti-63.xml");
		let mut w = widget(before);
		let mut line = read(&w, &ns).plots[0].movables[0].clone();
		assert_eq!(line.squares, None);
		line.squares = Some(4.637_74);
		apply(&mut w, &ns, DataStatsEdit::MovableLine(line.clone())).expect("squares");
		assert_eq!(dg_widget(&w), dg_widget(&widget(after)));
		assert_eq!(read(&widget(after), &ns).plots[0].movables, [line.clone()]);
		let xy = PlotSpec {
			x: num("x3"),
			y: num("y3"),
			kind: PlotKind::XyLine,
			x_range: Some([0.6, 5.4]),
			y_range: Some([1.3, 9.7]),
			bins: None,
			normal: None,
		};
		let mut joined = w.clone();
		apply(&mut joined, &ns, DataStatsEdit::Plot(xy)).expect("xy line");
		assert_eq!(read(&joined, &ns).plots[0].movables, [line.clone()]);
		assert!(dg_widget(&joined).contains("<dg:TextLine2>Sum of squares = 4.63774</dg:TextLine2>"));
		line.squares = None;
		apply(&mut w, &ns, DataStatsEdit::MovableLine(line)).expect("hide");
		assert_eq!(dg_widget(&w), dg_widget(&widget(before)));
		assert_eq!(squares_text(f64::INFINITY), "Sum of squares = undef");
		assert_eq!(squares_text(0.0), "Sum of squares = 0");
		// On a fit (run 7): the sum goes between the equation and r², the box grows 27 down; Hide gives the page back.
		let mut w = widget(include_str!("../../tests/datastats/ti-31.xml"));
		let squares = |fit, sum| DataStatsEdit::FitSquares { fit, sum };
		assert!(apply(&mut w.clone(), &ns, squares(Regression::LinearMx, Some(1.0))).is_err());
		let linear = DataStatsEdit::Regression {
			fit: Regression::LinearMx,
			x: "a1".into(),
			y: "b1".into(),
			equation: "1.47024*x+2.72024".into(),
			r2: Some("r\u{B2} = 0.743142".into()),
		};
		apply(&mut w, &ns, linear).expect("fit");
		let shown = w.clone();
		apply(&mut w, &ns, squares(Regression::LinearMx, Some(41.839_3))).expect("squares");
		assert_eq!(read(&w, &ns).plots[0].fit_squares, [Regression::LinearMx]);
		let xml = dg_widget(&w);
		assert!(
			xml.contains(
				"<dg:TextTop>71</dg:TextTop><dg:TextRight>318</dg:TextRight><dg:TextBottom>119</dg:TextBottom><dg:TextLine1>y = 1.47024*x+2.72024</dg:TextLine1><dg:TextLine2>Sum of squares = 41.8393</dg:TextLine2><dg:TextLine3>r² = 0.743142</dg:TextLine3>"
			) && xml.contains("<dg:DrawSquares>1</dg:DrawSquares>"),
			"{xml}"
		);
		apply(&mut w, &ns, squares(Regression::LinearMx, None)).expect("hide");
		assert_eq!(dg_widget(&w), dg_widget(&shown));
		// TI's own page of run 7 reads back; a foreign box at the end of i64 does not overflow.
		let ti = widget(include_str!("../../tests/datastats/ti-71.xml"));
		assert_eq!(read(&ti, &ns).plots[0].fit_squares, [Regression::LinearMx]);
		let max = format!("<dg:TextBottom>{}</dg:TextBottom>", i64::MAX);
		let mut far = widget(&dg_widget(&shown).replacen("<dg:TextBottom>92</dg:TextBottom>", &max, 1));
		assert!(dg_widget(&far).contains(&max));
		apply(&mut far, &ns, squares(Regression::LinearMx, Some(1.0))).expect("show");
		assert!(dg_widget(&far).contains(&format!("<dg:TextBottom>{}</dg:TextBottom>", i64::MAX)));
	}

	/// Run 3: Analyze ▸ Add Movable Line on the scatter plot of a1 and b1, then Show Linear (mx+b).
	#[test]
	fn analyses_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let ti = |n: u32| match n {
			31 => include_str!("../../tests/datastats/ti-31.xml"),
			33 => include_str!("../../tests/datastats/ti-33.xml"),
			_ => include_str!("../../tests/datastats/ti-34.xml"),
		};
		let mut w = widget(ti(31));
		let (m, b) = (1.805_555_555_555_555, -1.430_555_555_555_556);
		let line = |name: &str, m, b, locked| Movable {
			name: name.into(),
			m,
			b,
			locked,
			..Movable::default()
		};
		apply(&mut w, &ns, DataStatsEdit::MovableLine(line("m1", m, b, false))).expect("movable line");
		assert_eq!(dg_widget(&w), dg_widget(&widget(ti(33))));
		assert_eq!(read(&w, &ns).plots[0].movables, [line("m1", m, b, false)]);
		// A plot of one list: the line stands at a value, `UnivarX`.
		let mut one = widget(include_str!("../../tests/datastats/ti-12.xml"));
		let at = Movable {
			name: "m2".into(),
			m: 5.5,
			vertical: true,
			..Movable::default()
		};
		assert!(apply(&mut one, &ns, DataStatsEdit::MovableLine(line("m1", m, b, false))).is_err());
		apply(&mut one, &ns, DataStatsEdit::MovableLine(at.clone())).expect("vertical line");
		assert_eq!(read(&one, &ns).plots[0].movables, [at]);
		assert!(dg_widget(&one).contains(
			"<dg:PlotLine type=\"UnivarX\"><dg:SymName>m2</dg:SymName><dg:LineEquation>m2 := 5.5</dg:LineEquation>\
			 <dg:Slope>5.500000000000000E+00000</dg:Slope><dg:Intercept>0.00000</dg:Intercept>"
		));
		// Run 5: another line goes after the first; Lock Intercept at Zero writes string 196's form.
		let mut two = w.clone();
		apply(&mut two, &ns, DataStatsEdit::MovableLine(line("m3", m, b, true))).expect("second line");
		let names: Vec<String> = read(&two, &ns).plots[0]
			.movables
			.iter()
			.map(|l| l.name.clone())
			.collect();
		assert_eq!(names, ["m1", "m3"]);
		let xml = dg_widget(&two);
		for want in [
			"<dg:LineEquation>m3(x) := 1.8055555556*x</dg:LineEquation>",
			"<dg:Intercept>0.00000</dg:Intercept>",
			"<dg:LockIntercept>1</dg:LockIntercept>",
			"<dg:TextLine1>m3(x):=1.80556*x</dg:TextLine1>",
		] {
			assert!(xml.contains(want), "{want}: {xml}");
		}
		assert_eq!(line("m3", m, 5.0, true).function(), "1.8055555556*x");
		// Remove takes off one line; the last one also clears ShowMoveableLine.
		apply(&mut two, &ns, DataStatsEdit::RemoveMovableLine("M1".into())).expect("remove");
		assert_eq!(read(&two, &ns).plots[0].movables, [line("m3", m, 0.0, true)]);
		apply(&mut two, &ns, DataStatsEdit::RemoveMovableLine("m3".into())).expect("remove");
		let xml = dg_widget(&two);
		assert!(
			xml.contains("<dg:ShowMoveableLine>0</dg:ShowMoveableLine>") && !xml.contains("PlotLine"),
			"{xml}"
		);
		let fit = |fit, equation: &str, r2: Option<&str>| DataStatsEdit::Regression {
			fit,
			x: "a1".into(),
			y: "b1".into(),
			equation: equation.into(),
			r2: r2.map(str::to_owned),
		};
		let linear = fit(Regression::LinearMx, "1.47024*x+2.72024", Some("r\u{B2} = 0.743142"));
		apply(&mut w, &ns, linear.clone()).expect("regression");
		// TI moves the movable line's label aside for the regression's; the app leaves it.
		let want = dg_widget(&widget(ti(34))).replace(
			"<dg:TextLeft>203</dg:TextLeft><dg:TextTop>105</dg:TextTop><dg:TextRight>383</dg:TextRight>",
			"<dg:TextLeft>138</dg:TextLeft><dg:TextTop>105</dg:TextTop><dg:TextRight>318</dg:TextRight>",
		);
		assert_eq!(dg_widget(&w), want);
		assert_eq!(read(&w, &ns).plots[0].expressions, ["LinRegMx  a1,b1"]);
		// Run 5: fits add up in the order shown; the same fit again replaces its own; Hide takes one off.
		apply(&mut w, &ns, fit(Regression::MedianMedian, "3.*x+\u{2212}1.66667", None)).expect("medmed");
		apply(&mut w, &ns, linear).expect("again");
		let page = read(&w, &ns);
		assert_eq!(
			page.plots[0].regressions,
			[Regression::MedianMedian, Regression::LinearMx]
		);
		assert_eq!(page.plots[0].expressions, ["MedMed  a1,b1", "LinRegMx  a1,b1"]);
		let xml = dg_widget(&w);
		assert!(
			xml.contains("<dg:FunctionSubType value=\"3\">Median-Median</dg:FunctionSubType>"),
			"{xml}"
		);
		let order = [
			"ShowMoveableLine>",
			"PlotLine type",
			"PlotElement",
			"LineBetweenPoints>",
		]
		.map(|t| xml.find(t));
		assert!(order.windows(2).all(|p| p[0] < p[1]), "{xml}");
		// A foreign page that repeats a fit reads it once.
		let one = xml.find("<dg:PlotElement").expect("fit");
		let end = one + xml[one..].find("</dg:PlotElement>").expect("end") + "</dg:PlotElement>".len();
		let many = format!("{}{}{}", &xml[..one], xml[one..end].repeat(2000), &xml[one..]);
		assert_eq!(read(&widget(&many), &ns).plots[0].regressions.len(), 2);
		apply(&mut w, &ns, DataStatsEdit::HideRegression(Regression::LinearMx)).expect("hide");
		assert_eq!(read(&w, &ns).plots[0].regressions, [Regression::MedianMedian]);
		apply(&mut w, &ns, DataStatsEdit::HideRegression(Regression::MedianMedian)).expect("hide");
		assert_eq!(dg_widget(&w), dg_widget(&widget(ti(33))));
		// Each fit's FunctionSubType reads back as the same fit.
		for f in Regression::ALL {
			assert_eq!(Regression::from_subtype(f.subtype().0), Some(f));
		}
		// A label that does not fit the document's text is refused.
		assert!(apply(&mut w, &ns, fit(Regression::Cubic, "x\u{0}", None)).is_err());
		// Neither fits another plot type.
		let mut dot = widget(include_str!("../../tests/datastats/ti-12.xml"));
		let fit = DataStatsEdit::MovableLine(line("m1", m, b, false));
		assert!(apply(&mut dot, &ns, fit).is_err());
		// Falling data: TI's negation sign (U+2212) on the slope, a minus between the terms. The same name replaces
		// its line (a drag).
		apply(&mut w, &ns, DataStatsEdit::MovableLine(line("m1", -2.5, -0.25, false))).expect("falling line");
		assert_eq!(read(&w, &ns).plots[0].movables.len(), 1);
		let xml = dg_widget(&w);
		assert!(
			xml.contains("<dg:LineEquation>m1(x) := -2.5*x -0.25</dg:LineEquation>"),
			"{xml}"
		);
		assert!(
			xml.contains("<dg:TextLine1>m1(x):=\u{2212}2.5*x-0.25</dg:TextLine1>"),
			"{xml}"
		);
		assert!(nspire_math::parse(&line_text(-2.5, -0.25, 11, "")).is_ok());
		// A drag with residual squares shown writes the new sum (run 6).
		let mut squares = widget(&xml);
		let moved = Movable {
			squares: Some(2.5),
			..line("m1", -2.0, 1.0, false)
		};
		apply(&mut squares, &ns, DataStatsEdit::MovableLine(moved)).expect("drag");
		let dragged = dg_widget(&squares);
		for want in [
			"<dg:DrawSquares>1</dg:DrawSquares>",
			"<dg:TextLine2>Sum of squares = 2.5</dg:TextLine2>",
			"<dg:LineEquation>m1(x) := -2*x + 1</dg:LineEquation>",
			"<dg:TextLine1>m1(x):=\u{2212}2*x+1</dg:TextLine1>",
		] {
			assert!(dragged.contains(want), "{want}: {dragged}");
		}
		// A foreign page's line that is not a number is not read.
		let bad = xml.replace(
			"<dg:Slope>-2.500000000000000E+00000</dg:Slope>",
			"<dg:Slope>NaN</dg:Slope>",
		);
		assert_ne!(bad, xml);
		assert_eq!(read(&widget(&bad), &ns).plots[0].movables, []);
		// A foreign page with very many lines reads a bounded number.
		let one = xml.find("<dg:PlotLine").expect("line");
		let end = one + xml[one..].find("</dg:PlotLine>").expect("end") + "</dg:PlotLine>".len();
		let many = format!("{}{}{}", &xml[..one], xml[one..end].repeat(5000), &xml[one..]);
		assert_eq!(read(&widget(&many), &ns).plots[0].movables.len(), MAX_MOVABLES);
	}

	#[test]
	fn numbers_are_written_as_ti_writes_them() {
		for (v, text) in [
			(0.4, "4.000000000000000E-00001"),
			(7.6, "7.600000000000000E+00000"),
			(1.0, "1.000000000000000E+00000"),
			(0.5, "5.000000000000000E-00001"),
			(9.5, "9.500000000000000E+00000"),
			(2.3, "2.300000000000000E+00000"),
			(-1.840_944_653_897_49, "-1.840944653897490E+00000"),
			(0.0, "0.00000"),
		] {
			assert_eq!(dg_number(v), text);
			assert_eq!(parse_number(text), Some(v));
		}
		// TI's own last digit can differ (it maps through pixels): read as written.
		assert_eq!(parse_number("7.599999999999999E+00000"), Some(7.599_999_999_999_999));
		assert_eq!(significant(2.031_009_601_160_4, 12), "2.03100960116");
		assert_eq!(significant(2.031_009_601_160_4, 6), "2.03101");
		assert_eq!(significant(3.875, 12), "3.875");
	}

	/// TI run 8: χ² Cdf 1 to 4 with df 3 and Shade area on a page of its own.
	#[test]
	fn a_curve_is_written_as_ti_writes_it() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let curve = StatCurve {
			subtype: 16,
			params: vec!["zzz_p12".into()],
			label: "χ²Pdf(x,\u{2009}3)".into(),
			shade: Some((["zzz_p10".into(), "zzz_p11".into()], [1.0, 4.0])),
		};
		let mut w = new_widget().expect("template");
		let window = [0.0, 15.696_938_456_699_06, 0.0, 0.290_364_869_422_968];
		let edit = DataStatsEdit::Curve {
			curve: curve.clone(),
			window,
		};
		apply(&mut w, &ns, edit).expect("applies");
		assert_eq!(
			dg_widget(&w),
			dg_widget(&widget(include_str!("../../tests/datastats/ti-81.xml")))
		);
		let page = read(&w, &ns);
		assert_eq!(page.plots[0].curves, vec![curve.clone()]);
		assert_eq!(page.kind(), None);
		assert_eq!(page.range(true), Some([window[0], window[1]]));
		assert_eq!(curve.expression().as_deref(), Some("χ²Pdf(zzz_dummy,zzz_p12())"));
		// A name that is not a variable, an unknown curve or an empty window changes nothing.
		for (subtype, param, window) in [
			(16, "1+x", window),
			(13, "zzz_p12", window),
			(16, "zzz_p12", [1.0, 1.0, 0.0, 1.0]),
		] {
			let bad = StatCurve {
				subtype,
				params: vec![param.into()],
				..curve.clone()
			};
			let mut w = new_widget().expect("template");
			let before = w.to_xml();
			assert!(apply(&mut w, &ns, DataStatsEdit::Curve { curve: bad, window }).is_err());
			assert_eq!(w.to_xml(), before);
		}
	}
}
