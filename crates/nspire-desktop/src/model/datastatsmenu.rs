//! The Data & Statistics application menu (ui-reference 12.18; labels and order as TI 6.3 shows them). Items the page
//! has run `win.datastats-menu` with their command; the rest are shown insensitive.

use nspire_doc::apps::PlotKind;

use super::calcmenu::Item::{self, Insert, Separator, Sub};
use super::datastats::Selected;

const DOT: Item = Insert("Dot Plot", "dot-plot");
const BOX: Item = Insert("Box Plot", "box-plot");
const HISTOGRAM: Item = Insert("Histogram", "histogram");
const NORMAL: Item = Insert("Normal Probability Plot", "normal-probability");
const SCATTER: Item = Insert("Scatter Plot", "scatter");
const XY_LINE: Item = Insert("XY Line Plot", "xy-line");
const DOT_CHART: Item = Insert("Dot Chart", "dot-chart");
const BAR_CHART: Item = Insert("Bar Chart", "bar-chart");
const PIE_CHART: Item = Insert("Pie Chart", "pie-chart");
const WHISKERS: Item = Insert("Extend Box Plot Whiskers", "whiskers");
const ALL_LABELS: Item = Insert("Show All Labels", "all-labels");
const REMOVE: Item = Insert("Remove", "remove");
const LOCK: Item = Insert("Lock Intercept at Zero", "lock-intercept");
const SHADE: Item = Insert("Shade Under Function", "shade");

/// `scale-N` is the N-th of nspire_doc's `HistogramScale::ALL`.
const SCALES: &[Item] = &[
	Insert("Frequency", "scale-0"),
	Insert("Percent", "scale-1"),
	Insert("Density", "scale-2"),
];

const BINS: &[Item] = &[
	Insert("Equal Bin Width", "bin-equal"),
	Insert("Variable Bin Width", "bin-list"),
];

const SORT: Item = Sub(
	"Sort",
	&[
		Insert("List Order", "sort-list"),
		Insert("Value Order", "sort-value"),
		Insert("Alpha Order", "sort-alpha"),
	],
);

/// `regression-N` is the N-th of nspire_doc's `Regression::ALL`; a fit shown reads `Hide …`.
const REGRESSION: Item = Sub(
	"Regression",
	&[
		Insert("Show Linear (mx+b)", "regression-0"),
		Insert("Show Linear (a+bx)", "regression-1"),
		Insert("Show Median-Median", "regression-2"),
		Insert("Show Quadratic", "regression-3"),
		Insert("Show Cubic", "regression-4"),
		Insert("Show Quartic", "regression-5"),
		Insert("Show Power", "regression-6"),
		Insert("Show Exponential", "regression-7"),
		Insert("Show Logarithmic", "regression-8"),
		Insert("Show Sinusoidal", "regression-9"),
		Insert("Show Logistic (d=0)", "regression-10"),
		Insert("Show Logistic (d≠0)", "regression-11"),
	],
);

const WINDOW: &[Item] = &[
	Insert("Window Settings...", "window-settings"),
	Insert("Zoom – Data", "zoom-data"),
	Insert("Zoom – In", "zoom-in"),
	Insert("Zoom – Out", "zoom-out"),
];

const ZOOM: Item = Sub("Zoom", WINDOW);

const TRACE: Item = Insert("Graph Trace", "graph-trace");
const SQUARES: Item = Insert("Show Residual Squares", "residual-squares");
const RESIDUAL_PLOT: Item = Insert("Show Residual Plot", "residual-plot");
const CONNECT: Item = Insert("Connect Data Points", "connect-points");
const ADD_X: Item = Insert("Add X Variable", "add-x");
const ADD_Y: Item = Insert("Add Y Variable", "add-y");
const ADD_X_SUMS: Item = Insert("Add X Summary List", "add-x-summary");
const ADD_SUMS: Item = Insert("Add Y Summary List", "add-y-summary");
const REMOVE_X: Item = Insert("Remove X Variable", "remove-x");
const REMOVE_Y: Item = Insert("Remove Y Variable", "remove-y");
/// The app relabels these for what the page reads its lists as.
const FORCE_X: Item = Insert("Force Categorical X", "force-x");
const FORCE_Y: Item = Insert("Force Numeric Y", "force-y");
const SPLIT: Item = Insert("Split Categories by Variable", "split");
const UNSPLIT: Item = Insert("Remove Split Variable", "unsplit");

/// The menu of a right click beside everything the page draws over its plot, as TI's code builds it. The app leaves
/// out what the page has no use for.
pub const fn context(kind: PlotKind) -> &'static [Item] {
	match kind {
		PlotKind::Dot => &[BOX, HISTOGRAM, NORMAL, ZOOM],
		PlotKind::Box => &[DOT, HISTOGRAM, NORMAL, WHISKERS, ZOOM],
		PlotKind::Histogram => &[DOT, BOX, NORMAL, Sub("Scale", SCALES), Sub("Bin Settings", BINS), ZOOM],
		PlotKind::NormalProbability => &[DOT, BOX, HISTOGRAM, ZOOM],
		PlotKind::Scatter | PlotKind::XyLine => &[ZOOM, CONNECT],
		PlotKind::DotChart => &[BAR_CHART, PIE_CHART, SORT],
		PlotKind::BarChart => &[DOT_CHART, PIE_CHART, Separator, ALL_LABELS, SORT],
		PlotKind::PieChart => &[DOT_CHART, BAR_CHART, Separator, ALL_LABELS, SORT],
		PlotKind::Case => &[
			ADD_X,
			ADD_Y,
			Insert("Add X Variable with Summary List", "sums-of-x"),
			Insert("Add Y Variable with Summary List", "sums-of-y"),
			Insert("Set Caption", "set-caption"),
		],
	}
}

/// The menu of a right click on something the page draws over its plot; TI has none on a text.
pub const fn object(selected: &Selected) -> &'static [Item] {
	match selected {
		Selected::Line(_) => &[REMOVE, SQUARES, RESIDUAL_PLOT, TRACE],
		Selected::Fit(_) => &[
			Insert("Remove Regression", "remove-selected"),
			SHADE,
			SQUARES,
			RESIDUAL_PLOT,
			TRACE,
		],
		Selected::Plotted(_) | Selected::NormalPdf => &[REMOVE, SHADE, RESIDUAL_PLOT, TRACE],
		Selected::Text(_) => &[REMOVE, Insert("Hide Text", "hide-text")],
		Selected::Region(_) => &[REMOVE, ZOOM],
	}
}

/// The menu of a right click on a plotted value.
pub const VALUE: &[Item] = &[REMOVE];

/// The menu of a right click on an axis with a list.
pub const fn axis(horizontal: bool) -> &'static [Item] {
	if horizontal {
		&[FORCE_X, ADD_X, REMOVE_X, SPLIT, UNSPLIT, ZOOM]
	} else {
		&[ADD_Y, FORCE_Y, REMOVE_Y, SPLIT, UNSPLIT, ZOOM]
	}
}

/// The menu of a right click on an axis without one.
pub const fn empty_axis(horizontal: bool) -> &'static [Item] {
	if horizontal {
		&[
			Insert("Add Variable", "pick-x"),
			Insert("Add Summary List", "pick-x-summary"),
		]
	} else {
		&[
			Insert("Add Variable", "pick-y"),
			Insert("Add Summary List", "pick-y-summary"),
		]
	}
}

/// TI's Data & Statistics menu.
pub const MENU: &[Item] = &[
	Sub(
		"Plot Type",
		&[
			DOT, BOX, HISTOGRAM, NORMAL, Separator, SCATTER, XY_LINE, Separator, DOT_CHART, BAR_CHART, PIE_CHART,
		],
	),
	Sub(
		"Plot Properties",
		&[
			CONNECT,
			Sub(
				"Histogram Properties",
				&[Sub("Histogram Scale", SCALES), Sub("Bin Settings", BINS)],
			),
			WHISKERS,
			ALL_LABELS,
			Separator,
			ADD_X,
			ADD_X_SUMS,
			REMOVE_X,
			ADD_Y,
			ADD_SUMS,
			REMOVE_Y,
			Separator,
			FORCE_X,
			FORCE_Y,
			SPLIT,
			UNSPLIT,
			Separator,
			Insert("Clear All", "clear-all"),
		],
	),
	Sub(
		"Actions",
		&[
			// TI's Actions ▸ Remove is Analyze ▸ Remove (both command 0x12d).
			REMOVE,
			Insert("Hide Text", "hide-text"),
			Insert("Insert Text", "insert-text"),
			Insert("Insert Slider", "insert-slider"),
			Insert("Select All Points", "select-all"),
			Insert("Select Image", "select-image"),
			SORT,
		],
	),
	Sub(
		"Analyze",
		&[
			// The app relabels and greys these for the page (ui::datastats::menu_of).
			REMOVE,
			Separator,
			Insert("Add Movable Line", "movable-line"),
			LOCK,
			Insert("Plot Function", "plot-function"),
			SHADE,
			REGRESSION,
			Sub("Residuals", &[SQUARES, RESIDUAL_PLOT]),
			Separator,
			Insert("Plot Value", "plot-value"),
			Insert("Show Normal PDF", "normal-pdf"),
			TRACE,
		],
	),
	Sub("Window/Zoom", WINDOW),
	Sub("Settings...", &[Insert("Settings...", "settings")]),
];
