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
			Off("Hide/Show"),
			Separator,
			Off("Attributes"),
			Off("Set Conditions"),
			Off("Delete all"),
			Separator,
			Off("Text"),
			Off("Calculate"),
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
			Off("Show Analytic Window"),
			Off("Hide Scale"),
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
			Off("Geometry Trace"),
			Off("Erase Geometry Trace"),
		],
	),
	Sub(
		"Points & Lines",
		&[
			Insert("Point", "point"),
			Off("Point On"),
			Off("Intersection Point(s)"),
			Separator,
			Insert("Line", "line"),
			Insert("Segment", "segment"),
			Insert("Ray", "ray"),
			Off("Tangent"),
			Insert("Vector", "vector"),
			Off("Circle arc"),
		],
	),
	Sub(
		"Shapes",
		&[
			Insert("Circle", "circle"),
			Insert("Triangle", "triangle"),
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
			Insert("Length", "length"),
			Insert("Area", "area"),
			Insert("Slope", "slope"),
			Insert("Angle", "angle"),
			Off("Directed Angle"),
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
	Sub("Settings...", &[Off("Settings...")]),
];
