//! The menus of the 3D Graphing view (ui-reference, "3D Graphing"; labels, order and separators as TI 6.3 shows
//! them). Items the page has run `win.threed-menu` with their command; the rest are shown insensitive.

use nspire_doc::apps::Show;

use super::calcmenu::Item::{self, Insert, Off, Separator, Sub};

const ACTIONS: Item = Sub(
	"Actions",
	&[
		Insert("Pointer", "pointer"),
		Insert("Rotate (r)", "rotate"),
		Insert("Hide/Show", "hide-show"),
		Separator,
		Insert("Attributes", "pick-attributes"),
		Insert("Set Conditions", "pick-conditions"),
		Insert("Delete all", "delete-all"),
		Separator,
		Insert("Insert Slider", "insert-slider"),
		Separator,
		Insert("Auto Rotation (a)", "auto-rotation"),
	],
);

const RANGE: Item = Sub(
	"Range/Zoom",
	&[
		Insert("Range Settings...", "range-settings"),
		Insert("Aspect Ratio...", "aspect-ratio"),
		Separator,
		Insert("Shrink Box (÷ or <)", "shrink"),
		Insert("Magnify Box (× or >)", "magnify"),
		Separator,
		Insert("x-y-z Orientation (o)", "view-o"),
		Insert("x-y Orientation (z)", "view-z"),
		Insert("y-z Orientation (x)", "view-x"),
		Insert("x-z Orientation (y)", "view-y"),
	],
);

const TRACE: Item = Sub(
	"Trace",
	&[Insert("z Trace", "z-trace"), Insert("Trace Setup...", "trace-setup")],
);

const LABEL: [Item; 2] = [Insert("Show Label", "label"), Insert("Hide Label", "label")];

const COLOUR: Item = Sub(
	"Color",
	&[
		Insert("Line Color...", "colours"),
		Insert("Fill Color...", "colours"),
		Insert("Custom Plot Color...", "colours"),
	],
);

/// The menus after View.
pub const REST: [Item; 4] = [
	Sub(
		"3D Graph Entry/Edit",
		&[Insert("Function", "function"), Insert("Parametric", "parametric")],
	),
	RANGE,
	TRACE,
	Sub("Settings...", &[Insert("Settings...", "settings")]),
];

/// Actions, the menu before View.
pub const FIRST: [Item; 1] = [ACTIONS];

/// The View menu: TI names each item after what it does, and greys the projection in use.
pub fn view(show: Show, entry_line: bool, perspective: bool) -> Vec<Item> {
	let part = |shown: bool, hide: &'static str, reveal: &'static str, command: &'static str| {
		Insert(if shown { hide } else { reveal }, command)
	};
	let projection = |on: bool, label: &'static str| {
		if on { Off(label) } else { Insert(label, "projection") }
	};
	vec![
		Insert("Graphing", "graphing"),
		Insert("Plane Geometry", "plane-geometry"),
		Off("3D Graphing"),
		Separator,
		part(show.frame, "Hide Box", "Show Box", "box"),
		part(show.axes, "Hide Axes", "Show Axes", "axes"),
		part(show.legend, "Hide Legend", "Show Legend", "legend"),
		part(
			entry_line,
			"Hide Entry Line (Ctrl+G)",
			"Show Entry Line (Ctrl+G)",
			"entry-line",
		),
		part(show.ends, "Hide Box End Values", "Show Box End Values", "end-values"),
		Separator,
		projection(!perspective, "Orthographic Projection"),
		projection(perspective, "Perspective View"),
	]
}

/// The context menu of a graph.
pub fn graph(label: bool, parametric: bool) -> Vec<Item> {
	let mut items = vec![
		LABEL[usize::from(label)],
		Insert("Attributes", "attributes"),
		Insert("Hide", "hide"),
		Insert("Delete", "delete"),
		Insert("Edit Relation", "edit"),
	];
	if parametric {
		items.push(Insert("Edit Parameters...", "parameters"));
	}
	items.extend([TRACE, COLOUR, Insert("Conditions...", "conditions")]);
	items
}

/// The context menu of the page.
pub const PAGE: [Item; 6] = [
	Insert("Hide/Show", "hide-show"),
	Insert("Rotate", "rotate"),
	Insert("Auto Rotation", "auto-rotation"),
	RANGE,
	Insert("Delete all", "delete-all"),
	Insert("Background Color...", "background"),
];

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_view_menu_names_what_each_item_does() {
		let labels = |show, line, perspective| -> Vec<(&'static str, bool)> {
			let items = view(show, line, perspective);
			let items = items.iter().filter(|i| !matches!(i, Separator));
			items.map(|i| (i.label(), matches!(i, Insert(..)))).collect()
		};
		let all = Show {
			frame: true,
			axes: true,
			legend: true,
			ends: true,
			mark: true,
			arrows: true,
		};
		let shown = labels(all, false, false);
		assert_eq!(shown.len(), 10, "TI's items 1 to A");
		assert_eq!(shown[3], ("Hide Box", true));
		assert_eq!(shown[6], ("Show Entry Line (Ctrl+G)", true));
		assert_eq!(
			(shown[8], shown[9]),
			(("Orthographic Projection", false), ("Perspective View", true))
		);
		let hidden = labels(
			Show {
				frame: false,
				ends: false,
				..all
			},
			true,
			true,
		);
		assert_eq!((hidden[3].0, hidden[7].0), ("Show Box", "Show Box End Values"));
		assert_eq!((hidden[8].1, hidden[9].1), (true, false));
	}
}
