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
			Off("Scatter Plot"),
			Off("XY Line Plot"),
			Separator,
			Off("Dot Chart"),
			Off("Bar Chart"),
			Off("Pie Chart"),
		],
	),
	Sub(
		"Plot Properties",
		&[
			Off("Connect Data Points"),
			Sub("Histogram Properties", &[Off("Histogram Scale"), Off("Bin Settings")]),
			Off("Extend Box Plot Whiskers"),
			Off("Show All Labels"),
			Separator,
			Off("Add X Variable"),
			Off("Add X Summary List"),
			Off("Remove X Variable"),
			Off("Add Y Variable"),
			Off("Add Y Summary List"),
			Off("Remove Y Variable"),
			Separator,
			Off("Force Categorical X"),
			Off("Force Numeric Y"),
			Off("Split Categories by Variable"),
			Off("Remove Split Variable"),
			Separator,
			Off("Clear All"),
		],
	),
	Sub(
		"Actions",
		&[
			Off("Remove"),
			Off("Hide Text"),
			Off("Insert Text"),
			Off("Insert Slider"),
			Off("Select All Points"),
			Off("Select Image"),
			Off("Sort"),
		],
	),
	Sub(
		"Analyze",
		&[
			Off("Remove"),
			Separator,
			Off("Add Movable Line"),
			Off("Lock Intercept at Zero"),
			Off("Plot Function"),
			Off("Shade Under Function"),
			Off("Regression"),
			Off("Residuals"),
			Separator,
			Off("Plot Value"),
			Off("Show Normal PDF"),
			Off("Graph Trace"),
		],
	),
	Sub(
		"Window/Zoom",
		&[
			Off("Window Settings..."),
			Off("Zoom – Data"),
			Off("Zoom – In"),
			Off("Zoom – Out"),
		],
	),
	Sub("Settings...", &[Off("Settings...")]),
];
