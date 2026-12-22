//! The Geometry application menu (ui-reference 12.21; labels, order and separators as TI 6.3 shows them). Items the
//! page has run `win.geometry-menu` with their command; the rest are shown insensitive. While the analytic window
//! shows, TI shows the Graphs menu with Geometry's menus 4 to 8 under its 8:Geometry (facts run 11).

use super::calcmenu::Item::{self, Action, Insert, Off, Separator, Sub};

const SELECT: Item = Sub(
	"Select",
	&[
		Insert("Region", "select-region"),
		Insert("Image", "select-image"),
		Insert("Grid", "select-grid"),
	],
);

const ACTIONS: Item = Sub(
	"Actions",
	&[
		Insert("Pointer", "pointer"),
		SELECT,
		Insert("Hide/Show", "hide-show"),
		Separator,
		Insert("Attributes", "attributes"),
		Insert("Set Conditions", "set-conditions"),
		Insert("Delete all", "delete-all"),
		Separator,
		Insert("Text", "text"),
		Insert("Calculate", "calculate"),
		Insert("Redefine", "redefine"),
		Insert("Insert Slider", "insert-slider"),
		Separator,
		Insert("MathDraw", "mathdraw"),
	],
);

/// View with the scale bar shown, and with it hidden: TI names the item after what it does.
const VIEW: [Item; 2] = [
	Sub(
		"View",
		&[
			Insert("Graphing", "graphing"),
			Off("Plane Geometry"),
			Action("3D Graphing", "threed-menu::open"),
			Separator,
			Insert("Show Analytic Window", "analytic-window"),
			Insert("Hide Scale", "scale"),
			Separator,
			Insert("Hide Object Selection Guides", "selection-guides"),
		],
	),
	Sub(
		"View",
		&[
			Insert("Graphing", "graphing"),
			Off("Plane Geometry"),
			Action("3D Graphing", "threed-menu::open"),
			Separator,
			Insert("Show Analytic Window", "analytic-window"),
			Insert("Show Scale", "scale"),
			Separator,
			Insert("Hide Object Selection Guides", "selection-guides"),
		],
	),
];

/// TI greys Path Setup here: Plane Geometry draws no graph.
const PATH_PLOT: Item = Sub(
	"Path Plot",
	&[
		Insert("Function", "path-function"),
		Insert("Parametric", "path-parametric"),
		Insert("Polar", "path-polar"),
		Off("Path Setup..."),
	],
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

/// Actions while the analytic window shows.
const WINDOW_ACTIONS: Item = Sub(
	"Actions",
	&[
		Insert("Pointer", "pointer"),
		SELECT,
		Insert("Hide/Show", "hide-show"),
		Separator,
		Insert("Attributes", "attributes"),
		Insert("Set Conditions", "set-conditions"),
		Insert("Delete all", "delete-all"),
		Separator,
		Insert("Text", "text"),
		Insert("Coordinates and Equations", "coordinates"),
		Insert("Calculate", "calculate"),
		Insert("Redefine", "redefine"),
		Insert("Insert Slider", "insert-slider"),
		Separator,
		Insert("MathDraw", "mathdraw"),
	],
);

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
			Insert("Graphing", "graphing"),
			Off("Plane Geometry"),
			Action("3D Graphing", "threed-menu::open"),
			Separator,
			Insert("Hide Analytic Window", "analytic-window"),
			Insert("Hide Axes", "hide-axes"),
			GRID,
			Insert("Hide Entry Line", "entry-line"),
			Insert("Hide Axes End Values", "hide-end-values"),
			Separator,
			Insert("Hide Object Selection Guides", "selection-guides"),
		],
	),
	Sub(
		"View",
		&[
			Insert("Graphing", "graphing"),
			Off("Plane Geometry"),
			Action("3D Graphing", "threed-menu::open"),
			Separator,
			Insert("Hide Analytic Window", "analytic-window"),
			Insert("Hide Axes", "hide-axes"),
			GRID,
			Insert("Show Entry Line", "entry-line"),
			Insert("Hide Axes End Values", "hide-end-values"),
			Separator,
			Insert("Hide Object Selection Guides", "selection-guides"),
		],
	),
];

/// The menu of an object (a right click on it) in TI's order, below Recent. A `picked-` command is about that object.
pub const OBJECT_CONTEXT: &[Item] = &[
	Insert("Label", "picked-label"),
	Insert("Attributes", "picked-attributes"),
	Insert("Hide", "picked-hide"),
	Insert("Delete", "picked-delete"),
	Insert("Redefine", "picked-redefine"),
	Insert("Coordinates and Equations", "picked-coordinates"),
	Sub(
		"Measurement",
		&[Insert("Length", "picked-length"), Insert("Area", "picked-area")],
	),
	Insert("Geometry Trace", "picked-geometry-trace"),
	Insert("Pin", "picked-pin"),
	COLOR,
	Insert("Conditions...", "picked-conditions"),
];

/// The menu of a text or a name, below Recent.
pub const TEXT_CONTEXT: &[Item] = &[
	Insert("Hide", "picked-hide"),
	Insert("Delete", "picked-delete"),
	Insert("Calculate", "picked-calculate"),
	Insert("Convert to geometric", "picked-convert"),
	Insert("Pin", "picked-pin"),
	Insert("Attach", "picked-attach"),
	Insert("Detach", "picked-detach"),
	Insert("Conditions...", "picked-conditions"),
];

/// What a number does with the variables of the problem; the view puts their names under Link To.
pub const VARIABLES: &[Item] = &[
	Insert("Store Var...", "picked-store-var"),
	Insert("Unlink", "picked-unlink"),
	Off("Link To"),
];

/// The menu of the text of a number, below Recent.
pub const NUMBER_CONTEXT: &[Item] = &[
	Insert("Attributes", "picked-attributes"),
	Insert("Hide", "picked-hide"),
	Insert("Delete", "picked-delete"),
	Off("Store"),
	Sub("Variables", VARIABLES),
	Insert("Pin", "picked-pin"),
	Insert("Attach", "picked-attach"),
	Insert("Detach", "picked-detach"),
	Insert("Conditions...", "picked-conditions"),
];

/// Color in a right-click menu, where TI puts the line first.
pub const COLOR: Item = Sub(
	"Color",
	&[
		Sub("Line Color", super::mathbox::LINE_COLORS),
		Sub("Fill Color", super::mathbox::FILL_COLORS),
		Sub("Text Color", super::mathbox::TEXT_COLORS),
	],
);

/// The menu of the empty page, below Recent.
pub const PAGE_CONTEXT: &[Item] = &[
	Insert("Hide/Show", "hide-show"),
	SELECT,
	super::graphsmenu::ZOOM,
	Insert("Text", "text"),
	Insert("Delete all", "delete-all"),
	Insert("Erase Geometry Trace", "erase-trace"),
	Insert("Pin", "pin"),
];

/// Pin reads Unpin on what is pinned.
pub fn unpin(items: &mut [Item]) {
	for i in items {
		if let Insert(label @ "Pin", _) = i {
			*label = "Unpin";
		}
	}
}

/// A text that stays on the page is converted back.
pub fn to_analytic(items: &mut [Item]) {
	for i in items {
		if let Insert(label @ "Convert to geometric", _) = i {
			*label = "Convert to analytic";
		}
	}
}

/// The action that runs `command`: Select ▸ Image and Grid have those of a Graphs page, grey without one.
pub fn action(command: &str) -> String {
	match command {
		"select-image" | "select-grid" => super::graphsmenu::action(command),
		_ => "geometry-menu".into(),
	}
}

/// The menu of a Geometry page: Geometry's own, or while the analytic window shows the Graphs menu (run 11).
pub fn menu(analytic: bool, scale_bar: bool, entry_line: bool) -> Vec<Item> {
	if analytic {
		let mut m = super::graphsmenu::MENU.to_vec();
		m[0] = WINDOW_ACTIONS;
		m[1] = WINDOW_VIEW[usize::from(!entry_line)];
		m[8] = SETTINGS;
		return m;
	}
	let mut m = MENU.to_vec();
	m[1] = VIEW[usize::from(!scale_bar)];
	m
}
