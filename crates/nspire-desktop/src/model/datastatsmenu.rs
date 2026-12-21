//! The Data & Statistics application menu (ui-reference 12.18; labels and order as TI 6.3 shows them). Items the page
//! has run `win.datastats-menu` with their command; the rest are shown insensitive.

use super::calcmenu::Item::{self, Insert, Off, Separator, Sub};

/// TI's Data & Statistics menu.
pub const MENU: &[Item] = &[
	Sub(
		"Plot Type",
		&[
			Insert("Dot Plot", "dot-plot"),
			Insert("Box Plot", "box-plot"),
			Insert("Histogram", "histogram"),
			Insert("Normal Probability Plot", "normal-probability"),
			Separator,
			Insert("Scatter Plot", "scatter"),
			Insert("XY Line Plot", "xy-line"),
			Separator,
			Insert("Dot Chart", "dot-chart"),
			Insert("Bar Chart", "bar-chart"),
			Insert("Pie Chart", "pie-chart"),
		],
	),
	Sub(
		"Plot Properties",
		&[
			Insert("Connect Data Points", "connect-points"),
			Sub(
				"Histogram Properties",
				&[
					// `scale-N` is the N-th of nspire_doc's `HistogramScale::ALL`.
					Sub(
						"Histogram Scale",
						&[
							Insert("Frequency", "scale-0"),
							Insert("Percent", "scale-1"),
							Insert("Density", "scale-2"),
						],
					),
					Sub(
						"Bin Settings",
						&[
							Insert("Equal Bin Width", "bin-equal"),
							Insert("Variable Bin Width", "bin-list"),
						],
					),
				],
			),
			Insert("Extend Box Plot Whiskers", "whiskers"),
			Insert("Show All Labels", "all-labels"),
			Separator,
			Insert("Add X Variable", "add-x"),
			Off("Add X Summary List"),
			Insert("Remove X Variable", "remove-x"),
			Insert("Add Y Variable", "add-y"),
			Off("Add Y Summary List"),
			Insert("Remove Y Variable", "remove-y"),
			Separator,
			// The app relabels these for what the page reads its lists as.
			Insert("Force Categorical X", "force-x"),
			Insert("Force Numeric Y", "force-y"),
			Insert("Split Categories by Variable", "split"),
			Insert("Remove Split Variable", "unsplit"),
			Separator,
			Insert("Clear All", "clear-all"),
		],
	),
	Sub(
		"Actions",
		&[
			// TI's Actions ▸ Remove is Analyze ▸ Remove (both command 0x12d).
			Insert("Remove", "remove"),
			Insert("Hide Text", "hide-text"),
			Insert("Insert Text", "insert-text"),
			Insert("Insert Slider", "insert-slider"),
			Insert("Select All Points", "select-all"),
			Off("Select Image"),
			Sub(
				"Sort",
				&[
					Insert("List Order", "sort-list"),
					Insert("Value Order", "sort-value"),
					Insert("Alpha Order", "sort-alpha"),
				],
			),
		],
	),
	Sub(
		"Analyze",
		&[
			// The app relabels and greys these for the page (ui::datastats::tools_menu).
			Insert("Remove", "remove"),
			Separator,
			Insert("Add Movable Line", "movable-line"),
			Insert("Lock Intercept at Zero", "lock-intercept"),
			Insert("Plot Function", "plot-function"),
			Insert("Shade Under Function", "shade"),
			Sub(
				"Regression",
				// `regression-N` is the N-th of nspire_doc's `Regression::ALL`; a fit shown reads `Hide …`.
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
			),
			Sub(
				"Residuals",
				&[
					Insert("Show Residual Squares", "residual-squares"),
					Insert("Show Residual Plot", "residual-plot"),
				],
			),
			Separator,
			Insert("Plot Value", "plot-value"),
			Insert("Show Normal PDF", "normal-pdf"),
			Insert("Graph Trace", "graph-trace"),
		],
	),
	Sub(
		"Window/Zoom",
		&[
			Insert("Window Settings...", "window-settings"),
			Insert("Zoom – Data", "zoom-data"),
			Insert("Zoom – In", "zoom-in"),
			Insert("Zoom – Out", "zoom-out"),
		],
	),
	Sub("Settings...", &[Off("Settings...")]),
];
