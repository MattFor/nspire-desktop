//! The Geometry application menu (ui-reference 12.21; labels, order and separators as TI 6.3 shows them). Items the
//! page has run `win.geometry-menu` with their command; the rest are shown insensitive. While the analytic window
//! shows, TI shows the Graphs menu with Geometry's menus 4 to 8 under its 8:Geometry (facts run 11).

use super::calcmenu::Item::{self, Insert, Off, Separator, Sub};

const ACTIONS: Item = Sub(
	"Actions",
	&[
		Insert("Pointer", "pointer"),
		Sub("Select", &[Off("Region"), Off("Image"), Off("Grid")]),
		Insert("Hide/Show", "hide-show"),
		Separator,
		Insert("Attributes", "attributes"),
		Off("Set Conditions"),
		Insert("Delete all", "delete-all"),
		Separator,
		Insert("Text", "text"),
		Insert("Calculate", "calculate"),
		Off("Redefine"),
		Off("Insert Slider"),
		Separator,
		Off("MathDraw"),
	],
);

/// View with the scale bar shown, and with it hidden: TI names the item after what it does.
const VIEW: [Item; 2] = [
	Sub(
		"View",
		&[
			Off("Graphing"),
			Off("Plane Geometry"),
			Off("3D Graphing"),
			Separator,
			Insert("Show Analytic Window", "analytic-window"),
			Insert("Hide Scale", "scale"),
			Separator,
			Off("Hide Object Selection Guides"),
		],
	),
	Sub(
		"View",
		&[
			Off("Graphing"),
			Off("Plane Geometry"),
			Off("3D Graphing"),
			Separator,
			Insert("Show Analytic Window", "analytic-window"),
			Insert("Show Scale", "scale"),
			Separator,
			Off("Hide Object Selection Guides"),
		],
	),
];

const PATH_PLOT: Item = Sub(
	"Path Plot",
	&[Off("Function"), Off("Parametric"), Off("Polar"), Off("Path Setup...")],
);

const TRACE: Item = Sub(
	"Trace",
	&[
		PATH_PLOT,
		Insert("Geometry Trace", "geometry-trace"),
		// Always on; TI greys it out until a trace exists.
		Insert("Erase Geometry Trace", "erase-trace"),
	],
);

const POINTS: Item = Sub(
	"Points & Lines",
	&[
		Insert("Point", "point"),
		Insert("Point On", "point-on"),
		Insert("Intersection Point(s)", "intersection"),
		Separator,
		Insert("Line", "line"),
		Insert("Segment", "segment"),
		Insert("Ray", "ray"),
		Insert("Tangent", "tangent"),
		Insert("Vector", "vector"),
		Insert("Circle arc", "circle-arc"),
	],
);

/// Shapes, the same on a Geometry and on a Graphs page.
pub const SHAPES: Item = Sub(
	"Shapes",
	&[
		Insert("Circle", "circle"),
		Insert("Triangle", "triangle"),
		Insert("Rectangle", "rectangle"),
		Insert("Polygon", "polygon"),
		Insert("Regular Polygon", "regular-polygon"),
		Insert("Ellipse", "ellipse"),
		Insert("Parabola", "parabola"),
		Insert("Hyperbola", "hyperbola"),
		Insert("Conic by Five Points", "conic-five-points"),
	],
);

/// Measurement, the same on both.
pub const MEASUREMENT: Item = Sub(
	"Measurement",
	&[
		Insert("Length", "length"),
		Insert("Area", "area"),
		Insert("Slope", "slope"),
		Insert("Angle", "angle"),
		Insert("Directed Angle", "directed-angle"),
	],
);

/// Construction, the same on both.
pub const CONSTRUCTION: Item = Sub(
	"Construction",
	&[
		Insert("Perpendicular", "perpendicular"),
		Insert("Parallel", "parallel"),
		Insert("Perpendicular Bisector", "perpendicular-bisector"),
		Insert("Angle Bisector", "angle-bisector"),
		Insert("Midpoint", "midpoint"),
		Separator,
		Insert("Locus", "locus"),
		Insert("Compass", "compass"),
		Insert("Measurement transfer", "measurement-transfer"),
	],
);

/// Transformation, the same on both.
pub const TRANSFORMATION: Item = Sub(
	"Transformation",
	&[
		Insert("Symmetry", "symmetry"),
		Insert("Reflection", "reflection"),
		Insert("Translation", "translation"),
		Insert("Rotation", "rotation"),
		Insert("Dilation", "dilation"),
	],
);

const SETTINGS: Item = Sub("Settings...", &[Insert("Settings...", "settings")]);

/// TI's Geometry menu, the scale bar shown.
const MENU: &[Item] = &[
	ACTIONS,
	VIEW[0],
	TRACE,
	POINTS,
	SHAPES,
	MEASUREMENT,
	CONSTRUCTION,
	TRANSFORMATION,
	SETTINGS,
];

/// The Graphs menu TI shows while the analytic window does (run 11). Graphs items that act on the window run here;
/// the others stay insensitive.
const WINDOW: &[Item] = &[
	Sub(
		"Actions",
		&[
			Insert("Pointer", "pointer"),
			Sub("Select", &[Off("Region"), Off("Image"), Off("Grid")]),
			Insert("Hide/Show", "hide-show"),
			Separator,
			Insert("Attributes", "attributes"),
			Off("Set Conditions"),
			Insert("Delete all", "delete-all"),
			Separator,
			Insert("Text", "text"),
			Off("Coordinates and Equations"),
			Insert("Calculate", "calculate"),
			Off("Redefine"),
			Off("Insert Slider"),
			Separator,
			Off("MathDraw"),
		],
	),
	WINDOW_VIEW[0],
	Sub(
		"Graph Entry/Edit",
		&[
			Insert("Function", "function"),
			Off("Relation"),
			Off("Equation Templates"),
			Off("Parametric"),
			Off("Polar"),
			Off("Scatter Plot"),
			Sub("Sequence", &[Off("Sequence"), Off("Custom")]),
			Off("Diff Eq"),
		],
	),
	Sub(
		"Window / Zoom",
		&[
			Off("Window Settings..."),
			Off("Zoom – Box"),
			Off("Zoom – In"),
			Off("Zoom – Out"),
			Off("Zoom – Standard"),
			Off("Zoom – Quadrant 1"),
			Off("Zoom – User"),
			Off("Zoom – Trig"),
			Off("Zoom – Data"),
			Off("Zoom – Fit"),
			Off("Zoom – Square"),
			Off("Zoom – Decimal"),
		],
	),
	Sub(
		"Trace",
		&[
			Off("Graph Trace"),
			Off("Trace All"),
			Off("Trace Step..."),
			PATH_PLOT,
			Insert("Geometry Trace", "geometry-trace"),
			Insert("Erase Geometry Trace", "erase-trace"),
		],
	),
	Sub(
		"Analyze Graph",
		&[
			Off("Zero"),
			Off("Minimum"),
			Off("Maximum"),
			Off("Intersection"),
			Off("Inflection"),
			Off("dy/dx"),
			Off("Integral"),
			Off("Bounded Area"),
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
	Sub("Table", &[Off("Split-screen Table"), Off("Remove Table")]),
	Sub("Geometry", &[POINTS, SHAPES, MEASUREMENT, CONSTRUCTION, TRANSFORMATION]),
	SETTINGS,
];

const GRID: Item = Sub(
	"Grid",
	&[
		Insert("No Grid", "grid-none"),
		Insert("Dot Grid", "grid-dots"),
		Insert("Lined Grid", "grid-lines"),
	],
);

/// View while the analytic window shows, with the entry line shown and with it hidden.
const WINDOW_VIEW: [Item; 2] = [
	Sub(
		"View",
		&[
			Off("Graphing"),
			Off("Plane Geometry"),
			Off("3D Graphing"),
			Separator,
			Insert("Hide Analytic Window", "analytic-window"),
			Insert("Hide Axes", "hide-axes"),
			GRID,
			Insert("Hide Entry Line", "entry-line"),
			Insert("Hide Axes End Values", "hide-end-values"),
			Separator,
			Off("Hide Object Selection Guides"),
		],
	),
	Sub(
		"View",
		&[
			Off("Graphing"),
			Off("Plane Geometry"),
			Off("3D Graphing"),
			Separator,
			Insert("Hide Analytic Window", "analytic-window"),
			Insert("Hide Axes", "hide-axes"),
			GRID,
			Insert("Show Entry Line", "entry-line"),
			Insert("Hide Axes End Values", "hide-end-values"),
			Separator,
			Off("Hide Object Selection Guides"),
		],
	),
];

/// The menu of a Geometry page: Geometry's own, or the Graphs menu while the analytic window shows.
pub fn menu(analytic: bool, scale_bar: bool, entry_line: bool) -> Vec<Item> {
	if analytic {
		let mut m = WINDOW.to_vec();
		m[1] = WINDOW_VIEW[usize::from(!entry_line)];
		return m;
	}
	let mut m = MENU.to_vec();
	m[1] = VIEW[usize::from(!scale_bar)];
	m
}
