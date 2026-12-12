//! The Geometry application menu (ui-reference 12.21; labels, order and separators as TI 6.3 shows them). Items the
//! page has run `win.graphs-menu` with their command; the rest are shown insensitive.

use super::calcmenu::Item::{self, Insert, Off, Separator, Sub};

/// TI's Geometry menu.
pub const MENU: &[Item] = &[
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
			Insert("Calculate", "calculate"),
			Off("Redefine"),
			Off("Insert Slider"),
			Separator,
			Off("MathDraw"),
		],
	),
	Sub(
		"View",
		&[
			Off("Graphing"),
			Off("Plane Geometry"),
			Off("3D Graphing"),
			Separator,
			// ponytail: the label stays; TI's reads "Hide Analytic Window" while the window shows.
			Insert("Show Analytic Window", "analytic-window"),
			// ponytail: the label stays "Hide Scale"; TI shows "Show Scale" while the bar is hidden.
			Insert("Hide Scale", "scale"),
			Separator,
			Off("Hide Object Selection Guides"),
		],
	),
	Sub(
		"Trace",
		&[
			Sub(
				"Path Plot",
				&[Off("Function"), Off("Parametric"), Off("Polar"), Off("Path Setup...")],
			),
			Insert("Geometry Trace", "geometry-trace"),
			// ponytail: always on; TI greys it out until a trace exists.
			Insert("Erase Geometry Trace", "erase-trace"),
		],
	),
	Sub(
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
	),
	Sub(
		"Shapes",
		&[
			Insert("Circle", "circle"),
			Insert("Triangle", "triangle"),
			Insert("Rectangle", "rectangle"),
			Insert("Polygon", "polygon"),
			Insert("Regular Polygon", "regular-polygon"),
			Insert("Ellipse", "ellipse"),
			Insert("Parabola", "parabola"),
			Off("Hyperbola"),
			Off("Conic by Five Points"),
		],
	),
	Sub(
		"Measurement",
		&[
			Insert("Length", "length"),
			Insert("Area", "area"),
			Insert("Slope", "slope"),
			Insert("Angle", "angle"),
			Insert("Directed Angle", "directed-angle"),
		],
	),
	Sub(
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
	),
	Sub(
		"Transformation",
		&[
			Insert("Symmetry", "symmetry"),
			Insert("Reflection", "reflection"),
			Insert("Translation", "translation"),
			Insert("Rotation", "rotation"),
			Insert("Dilation", "dilation"),
		],
	),
	Sub("Settings...", &[Insert("Settings...", "settings")]),
];
