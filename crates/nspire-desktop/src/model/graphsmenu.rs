//! The Graphs application menu (ui-reference 12.15; labels and order as TI 6.3 shows them). Items the page has run
//! `win.graphs-menu` with their command; the rest are shown insensitive.

use super::calcmenu::Item::{self, Action, Insert, Off, Separator, Sub};
use super::geometrymenu::{CONSTRUCTION, MEASUREMENT, SHAPES, TRANSFORMATION};

/// Geometry ▸ Points & Lines: Geometry's, and Point by Coordinates.
const POINTS: Item = Sub(
	"Points & Lines",
	&[
		Insert("Point", "point"),
		Insert("Point On", "point-on"),
		Insert("Point by Coordinates", "point-by-coordinates"),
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

/// Window / Zoom.
pub const ZOOM: Item = Sub(
	"Window / Zoom",
	&[
		Insert("Window Settings...", "window-settings"),
		Insert("Zoom – Box", "zoom-box"),
		Insert("Zoom – In", "zoom-in"),
		Insert("Zoom – Out", "zoom-out"),
		Insert("Zoom – Standard", "zoom-standard"),
		Insert("Zoom – Quadrant 1", "zoom-quadrant-1"),
		Insert("Zoom – User", "zoom-user"),
		Insert("Zoom – Trig", "zoom-trig"),
		Insert("Zoom – Data", "zoom-data"),
		Insert("Zoom – Fit", "zoom-fit"),
		Insert("Zoom – Square", "zoom-square"),
		Insert("Zoom – Decimal", "zoom-decimal"),
	],
);

const TRACE: Item = Sub(
	"Trace",
	&[
		Insert("Graph Trace", "graph-trace"),
		Insert("Trace All", "trace-all"),
		Insert("Trace Step...", "trace-step"),
		Sub(
			"Path Plot",
			&[
				Insert("Function", "path-function"),
				Insert("Parametric", "path-parametric"),
				Insert("Polar", "path-polar"),
				Insert("Path Setup...", "path-setup"),
			],
		),
		Insert("Geometry Trace", "geometry-trace"),
		Insert("Erase Geometry Trace", "erase-trace"),
	],
);

const ANALYZE: Item = Sub(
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
				Insert("Center", "conic-center"),
				Insert("Vertices", "conic-vertices"),
				Insert("Foci", "conic-foci"),
				Insert("Axes of Symmetry", "conic-axes"),
				Insert("Directrix", "conic-directrix"),
				Insert("Asymptotes", "conic-asymptotes"),
				Insert("Radius", "conic-radius"),
				Insert("Eccentricity", "conic-eccentricity"),
				Insert("Latus Rectum", "conic-latus-rectum"),
			],
		),
	],
);

const TABLE: Item = Sub(
	"Table",
	&[
		Insert("Split-screen Table", "split-table"),
		Insert("Remove Table", "remove-table"),
	],
);

const SELECT: Item = Sub(
	"Select",
	&[
		Insert("Region", "select-region"),
		Insert("Image", "select-image"),
		Insert("Grid", "select-grid"),
	],
);

/// The menu of one graph (a right click on it). TI greys Label: a graph has one.
pub const GRAPH_CONTEXT: &[Item] = &[
	Off("Label"),
	Insert("Attributes", "picked-attributes"),
	Insert("Hide", "picked-hide"),
	Insert("Delete", "picked-delete"),
	Insert("Edit Relation", "picked-edit"),
	TRACE,
	ANALYZE,
	TABLE,
	Insert("Pin", "picked-pin"),
	super::geometrymenu::COLOR,
	Insert("Conditions...", "picked-conditions"),
];

/// The menu of a point or number of Analyze Graph.
pub const RESULT_CONTEXT: &[Item] = &[Insert("Delete", "picked-delete")];

/// The menu of the empty page.
pub const PAGE_CONTEXT: &[Item] = &[
	Insert("Hide/Show", "hide-show"),
	SELECT,
	ZOOM,
	Insert("Text", "text"),
	Insert("Delete all", "delete-all"),
	Insert("Erase Geometry Trace", "erase-trace"),
	Insert("Pin", "pin"),
];

/// TI's Graphs menu.
pub const MENU: &[Item] = &[
	Sub(
		"Actions",
		&[
			Insert("Pointer", "pointer"),
			SELECT,
			Insert("Hide/Show", "hide-show"),
			Insert("Attributes", "attributes"),
			Insert("Set Conditions", "set-conditions"),
			Insert("Delete all", "delete-all"),
			Insert("Text", "text"),
			Insert("Coordinates and Equations", "coordinates"),
			Insert("Calculate", "calculate"),
			Insert("Redefine", "redefine"),
			Insert("Insert Slider", "insert-slider"),
			Insert("MathDraw", "mathdraw"),
		],
	),
	Sub(
		"View",
		&[
			Off("Graphing"),
			Insert("Plane Geometry", "plane-geometry"),
			Action("3D Graphing", "threed-menu::open"),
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
			Insert("Hide Object Selection Guides", "selection-guides"),
		],
	),
	Sub(
		"Graph Entry/Edit",
		&[
			Insert("Function", "function"),
			Insert("Relation", "relation"),
			Sub(
				"Equation Templates",
				&[
					Sub(
						"Line",
						&[
							Insert("y=m·x+b", "template-line-slope"),
							Insert("x=c", "template-line-vertical"),
							Insert("a·x+b·y=c", "template-line-standard"),
						],
					),
					Sub(
						"Parabola",
						&[
							Insert("y=a·(x-h)²+k", "template-parabola-vertex-y"),
							Insert("y=a·x²+b·x+c", "template-parabola-standard-y"),
							Insert("x=a·(y-k)²+h", "template-parabola-vertex-x"),
							Insert("x=a·y²+b·y+c", "template-parabola-standard-x"),
						],
					),
					Sub(
						"Circle",
						&[
							Insert("(x-h)²+(y-k)²=r²", "template-circle-center"),
							Insert("a·x²+a·y²+b·x+c·y+d=0", "template-circle-standard"),
						],
					),
					Sub("Ellipse", &[Insert("(x-h)²/a²+(y-k)²/b²=1", "template-ellipse")]),
					Sub(
						"Hyperbola",
						&[
							Insert("(x-h)²/a²-(y-k)²/b²=1", "template-hyperbola-x"),
							Insert("(y-k)²/a²-(x-h)²/b²=1", "template-hyperbola-y"),
						],
					),
					Sub("Conic", &[Insert("a·x²+b·x·y+c·y²+d·x+e·y+f=0", "template-conic")]),
				],
			),
			Insert("Parametric", "parametric"),
			Insert("Polar", "polar"),
			Insert("Scatter Plot", "scatter-plot"),
			Sub(
				"Sequence",
				&[Insert("Sequence", "sequence"), Insert("Custom", "sequence-custom")],
			),
			Insert("Diff Eq", "diff-eq"),
		],
	),
	ZOOM,
	TRACE,
	ANALYZE,
	TABLE,
	Sub("Geometry", &[POINTS, SHAPES, MEASUREMENT, CONSTRUCTION, TRANSFORMATION]),
	Sub("Settings...", &[Insert("Settings...", "settings")]),
];

/// The items greyed by the page's state, with the action of each, which the window enables: the current Grid item
/// (as TI, s7), the table item that does not apply, and Select ▸ Image and Grid on a page without one.
pub const STATEFUL: [(&str, &str); 7] = [
	("select-image", "graphs-select-image"),
	("select-grid", "graphs-select-grid"),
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
