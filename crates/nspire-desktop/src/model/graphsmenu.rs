//! The Graphs application menu (ui-reference 12.15; labels and order as TI 6.3 shows them). Items the page has run
//! `win.graphs-menu` with their command; the rest are shown insensitive.

use super::calcmenu::Item::{self, Insert, Off, Sub};

/// TI's Graphs menu.
pub const MENU: &[Item] = &[
	Sub(
		"Actions",
		&[
			Off("Pointer"),
			Sub("Select", &[Off("Region"), Off("Image"), Off("Grid")]),
			Insert("Hide/Show", "hide-show"),
			Insert("Attributes", "attributes"),
			Off("Set Conditions"),
			Insert("Delete all", "delete-all"),
			Off("Text"),
			Off("Coordinates and Equations"),
			Off("Calculate"),
			Off("Redefine"),
			Off("Insert Slider"),
			Off("MathDraw"),
		],
	),
	Sub(
		"View",
		&[
			Off("Graphing"),
			Off("Plane Geometry"),
			Off("3D Graphing"),
			Off("Hide Analytic Window"),
			Insert("Hide Axes", "hide-axes"),
			Sub(
				"Grid",
				&[
					Insert("No Grid", "grid-none"),
					Insert("Dot Grid", "grid-dots"),
					Insert("Lined Grid", "grid-lines"),
				],
			),
			Insert("Show Entry Line", "entry-line"),
			Insert("Hide Axes End Values", "hide-end-values"),
			Off("Hide Object Selection Guides"),
		],
	),
	Sub(
		"Graph Entry/Edit",
		&[
			Insert("Function", "function"),
			Insert("Relation", "relation"),
			Off("Equation Templates"),
			Insert("Parametric", "parametric"),
			Insert("Polar", "polar"),
			Insert("Scatter Plot", "scatter-plot"),
			Sub("Sequence", &[Off("Sequence"), Off("Custom")]),
			Off("Diff Eq"),
		],
	),
	Sub(
		"Window / Zoom",
		&[
			Insert("Window Settings...", "window-settings"),
			Insert("Zoom – Box", "zoom-box"),
			Insert("Zoom – In", "zoom-in"),
			Insert("Zoom – Out", "zoom-out"),
			Insert("Zoom – Standard", "zoom-standard"),
			Insert("Zoom – Quadrant 1", "zoom-quadrant-1"),
			Off("Zoom – User"),
			Insert("Zoom – Trig", "zoom-trig"),
			Insert("Zoom – Data", "zoom-data"),
			Insert("Zoom – Fit", "zoom-fit"),
			Insert("Zoom – Square", "zoom-square"),
			Insert("Zoom – Decimal", "zoom-decimal"),
		],
	),
	Sub(
		"Trace",
		&[
			Insert("Graph Trace", "graph-trace"),
			Insert("Trace All", "trace-all"),
			Insert("Trace Step...", "trace-step"),
			Sub(
				"Path Plot",
				&[Off("Function"), Off("Parametric"), Off("Polar"), Off("Path Setup...")],
			),
			Off("Geometry Trace"),
			Off("Erase Geometry Trace"),
		],
	),
	Sub(
		"Analyze Graph",
		&[
			Insert("Zero", "analyze-zero"),
			Insert("Minimum", "analyze-minimum"),
			Insert("Maximum", "analyze-maximum"),
			Insert("Intersection", "analyze-intersection"),
			Insert("Inflection", "analyze-inflection"),
			Insert("dy/dx", "analyze-dydx"),
			Insert("Integral", "analyze-integral"),
			Insert("Bounded Area", "analyze-bounded-area"),
			Sub(
				"Analyze Conics",
				&[
					Off("Center"),
					Off("Vertices"),
					Off("Foci"),
					Off("Axes of Symmetry"),
					Off("Directrix"),
					Off("Asymptotes"),
					Off("Radius"),
					Off("Eccentricity"),
					Off("Latus Rectum"),
				],
			),
		],
	),
	Sub(
		"Table",
		&[
			Insert("Split-screen Table", "split-table"),
			Insert("Remove Table", "remove-table"),
		],
	),
	Sub(
		"Geometry",
		&[
			Sub(
				"Points & Lines",
				&[
					Off("Point"),
					Off("Point On"),
					Off("Point by Coordinates"),
					Off("Intersection Point(s)"),
					Off("Line"),
					Off("Segment"),
					Off("Ray"),
					Off("Tangent"),
					Off("Vector"),
					Off("Circle arc"),
				],
			),
			Sub(
				"Shapes",
				&[
					Off("Circle"),
					Off("Triangle"),
					Off("Rectangle"),
					Off("Polygon"),
					Off("Regular Polygon"),
					Off("Ellipse"),
					Off("Parabola"),
					Off("Hyperbola"),
					Off("Conic by Five Points"),
				],
			),
			Sub(
				"Measurement",
				&[
					Off("Length"),
					Off("Area"),
					Off("Slope"),
					Off("Angle"),
					Off("Directed Angle"),
				],
			),
			Sub(
				"Construction",
				&[
					Off("Perpendicular"),
					Off("Parallel"),
					Off("Perpendicular Bisector"),
					Off("Angle Bisector"),
					Off("Midpoint"),
					Off("Locus"),
					Off("Compass"),
					Off("Measurement transfer"),
				],
			),
			Sub(
				"Transformation",
				&[
					Off("Symmetry"),
					Off("Reflection"),
					Off("Translation"),
					Off("Rotation"),
					Off("Dilation"),
				],
			),
		],
	),
	Sub("Settings...", &[Off("Settings...")]),
];

/// The menu of the split-screen table's pane, as TI 6.3 shows it for a table it split off itself (s8, K).
pub const TABLE: &[Item] = &[
	Sub(
		"Actions",
		&[Sub(
			"Resize",
			&[
				Off("Resize Column Width"),
				Off("Maximize Column Width"),
				Off("Minimize Column Width"),
				Off("Auto-size"),
			],
		)],
	),
	Sub(
		"Table",
		&[
			Insert("Remove Table", "remove-table"),
			Off("Delete Column"),
			Off("Choose..."),
			Off("Edit Expression"),
			Insert("Edit Table Settings...", "table-settings"),
		],
	),
];

/// The items greyed by the page's state, with the action of each, which the window enables: the current Grid item
/// (as TI, s7) and the table item that does not apply.
pub const STATEFUL: [(&str, &str); 5] = [
	("grid-none", "graphs-grid-none"),
	("grid-dots", "graphs-grid-dots"),
	("grid-lines", "graphs-grid-lines"),
	("split-table", "graphs-split-table"),
	("remove-table", "graphs-remove-table"),
];

/// The action that runs `command` from [`MENU`]: its own for the [`STATEFUL`] items, else `graphs-menu`.
pub fn action(command: &str) -> String {
	STATEFUL
		.iter()
		.find(|s| s.0 == command)
		.map_or("graphs-menu", |s| s.1)
		.into()
}
