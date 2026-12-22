//! The DataQuest menu **[TI]**: labels, order, and which items are grey.

use gtk::gio;
use gtk::prelude::*;
use nspire_doc::apps::{EVENTS_WITH_ENTRY, HelperKind, SELECTED_EVENTS, Sensor, TIME_BASED};

use super::graph::Tool;
use super::{DataQuestView, analysis};
use crate::model::calcmenu::Item::{self, Insert, Off, Separator, Sub};
use crate::model::calcmenu::key;

/// The action the items run, with the command as its target.
const ACTION: &str = "win.dataquest-menu";

/// TI's menu. An empty submenu is filled from the page ([`listed`]). An `Off` item needs a digital sensor on a Lab
/// Cradle, which this app does not read.
pub const MENU: &[Item] = &[
	Sub(
		"Experiment",
		&[
			Insert("New Experiment", "new-experiment"),
			Insert("Start Collection", "collect"),
			Insert("Store Data Set", "store"),
			Insert("Keep Current Reading", "keep"),
			Insert("Extend Collection", "extend"),
			Sub(
				"Replay",
				&[
					Insert("Start Playback", "replay-start"),
					Insert("Pause/Resume", "replay-pause"),
					Insert("Advance One", "replay-step"),
					Insert("Playback Rate...", "replay-rate"),
					Insert("Advanced Settings...", "replay-advanced"),
				],
			),
			Sub(
				"Collection Mode",
				&[
					Insert("Time Based", "mode-time"),
					Insert("Events With Entry", "mode-entry"),
					Insert("Selected Events", "mode-selected"),
					Off("Photogate Timing"),
					Off("Drop Counting"),
				],
			),
			Insert("Collection Setup", "collection-setup"),
			Insert("Set Up Sensors (experimental)", "sensors"),
			Sub(
				"Advanced Setup",
				&[
					Sub(
						"Triggering",
						&[
							Insert("Set Up...", "trigger-setup"),
							Insert("Enabled", "trigger-on"),
							Insert("Disabled", "trigger-off"),
						],
					),
					Sub("Configure Sensor", &[]),
				],
			),
			Sub("Calibrate", &[]),
		],
	),
	Sub(
		"Data",
		&[
			Sub("Column Options", &[]),
			Insert("New Manual Column...", "new-manual"),
			Insert("New Calculated Column...", "new-calculated"),
			Insert("New Data Set", "new-run"),
			Sub(
				"Strike Data",
				&[
					Insert("In Selected Region", "strike-in"),
					Insert("Outside Selected Region", "strike-outside"),
				],
			),
			Sub(
				"Restore Data",
				&[
					Insert("In Selected Region", "restore-in"),
					Insert("Outside Selected Region", "restore-outside"),
					Insert("All Data", "restore-all"),
				],
			),
		],
	),
	Sub(
		"Graph",
		&[
			Sub(
				"Show Graph",
				&[
					Insert("Graph 1", "show-graph-1"),
					Insert("Graph 2", "show-graph-2"),
					Insert("Both", "show-graph-both"),
				],
			),
			Insert("Graph Title", "graph-title"),
			Sub("Select X-axis Variable", &[]),
			Sub("Select Y-axis Variables", &[]),
			Sub("Select Data Set", &[]),
			Insert("Window Settings...", "window-settings"),
			Insert("Autoscale Now", "autoscale"),
			Insert("Zoom In", "zoom-in"),
			Insert("Zoom Out", "zoom-out"),
		],
	),
	Sub(
		"Analyze",
		&[
			Insert("Interpolate", "interpolate"),
			Insert("Tangent", "tangent"),
			Insert("Examine Settings...", "examine-settings"),
			Insert("Integral", "integral"),
			Insert("Statistics", "statistics"),
			Sub("Curve Fit", &[]),
			Insert("Model", "model"),
			Sub("Remove", &[]),
			Sub(
				"Draw Prediction",
				&[Insert("Draw", "prediction-draw"), Insert("Clear", "prediction-clear")],
			),
			Sub(
				"Motion Match",
				&[
					Insert("Remove Match", "match-remove"),
					Insert("New Position Match", "match-position"),
					Insert("New Velocity Match", "match-velocity"),
				],
			),
		],
	),
	Sub(
		"View",
		&[
			Insert("Meter", "meter"),
			Insert("Graph", "graph"),
			Insert("Table", "table"),
		],
	),
	Sub(
		"Options",
		&[
			Insert("Point Options...", "point-options"),
			Insert("Autoscale Settings...", "autoscale-settings"),
			Insert("Derivative Settings...", "derivative-settings"),
			Sub(
				"Print All Settings...",
				&[
					Insert("Print Current View", "print-current"),
					Insert("Print All Views", "print-all"),
					Separator,
					Insert("More...", "print-more"),
				],
			),
			Insert("Show/Hide Meters...", "meters"),
			Insert("Hide Details", "details"),
			Insert("Hide Tick Labels", "tick-labels"),
		],
	),
	Sub(
		"Send To",
		&[
			Insert("Lists & Spreadsheet", "send-lists"),
			Insert("Data & Statistics", "send-datastats"),
			Insert("Graphs", "send-graphs"),
		],
	),
];

/// An item of a submenu filled from the page: label, command, and whether it is the current choice.
type Listed = (String, String, bool);

/// The items of the submenu `label`.
fn listed(v: &DataQuestView, label: &str) -> Vec<Listed> {
	let (page, world) = (v.page(), v.world());
	let graph = v.shown_graphs()[0];
	let traces = v.traces(graph);
	let names = v.column_names();
	match label {
		"Column Options" => {
			let item = |(name, id): (String, u32)| (name, format!("column:{id}"), false);
			v.listed_columns().into_iter().map(item).collect()
		}
		"Select X-axis Variable" => {
			let now = traces.first().map(|t| t.x().name.clone());
			let item = |n: &String| (n.clone(), format!("x:{n}"), Some(n) == now.as_ref());
			names.iter().map(item).collect()
		}
		"Select Y-axis Variables" => {
			let on = |n: &String| traces.iter().any(|t| t.y().name == *n);
			let mut out: Vec<Listed> = names.iter().map(|n| (n.clone(), format!("y:{n}"), on(n))).collect();
			out.push(("More...".into(), "y-more".into(), false));
			out
		}
		"Select Data Set" => {
			let on = |n: &str| traces.iter().any(|t| t.run().name == n);
			let runs = world.runs.iter();
			let mut out: Vec<Listed> = runs
				.map(|r| (r.name.clone(), format!("run:{}", r.name), on(&r.name)))
				.collect();
			out.push(("All".into(), "run-all".into(), false));
			out.push(("More...".into(), "run-more".into(), false));
			out
		}
		"Configure Sensor" => {
			let item = |p: &&mut super::sensors::Probe| (p.name(), format!("configure:{}", p.id), false);
			let mut out: Vec<Listed> = super::sensors::ready(|all| all.iter().map(item).collect());
			let offline = |(at, s): (usize, Sensor)| (format!("Offline:{}", s.sensor), format!("offline:{at}"), false);
			out.extend(v.offline().into_iter().map(offline));
			out.push(("Add Offline Sensor".into(), "offline-add".into(), false));
			out
		}
		"Curve Fit" => {
			let item = |c: &analysis::Curve| (c.name.to_owned(), c.command.to_owned(), false);
			analysis::CURVES.iter().map(item).collect()
		}
		"Remove" => {
			let helpers = page.graphs.iter().flat_map(|g| g.helpers.iter());
			let titled = super::numbered(helpers.map(|h| &h.kind));
			let mut out: Vec<Listed> = titled
				.into_iter()
				.enumerate()
				.map(|(i, t)| {
					let t = t.trim_end_matches(':').replacen("Fit:", "Fit1:", 1);
					(t, format!("remove:{i}"), false)
				})
				.collect();
			if !out.is_empty() {
				out.push(("Remove All".into(), "remove-all".into(), false));
			}
			out
		}
		_ => Vec::new(),
	}
}

/// Whether TI's software would let the command run on this page now.
pub fn enabled(v: &DataQuestView, command: &str) -> bool {
	if let Some(on) = v.sensor_command(command) {
		return on;
	}
	let page = v.page();
	let graph = v.shown_graphs()[0];
	let drawn = page.graphs.get(graph);
	match command {
		"strike-in" | "strike-outside" | "restore-in" | "restore-outside" => v.region().is_some(),
		"restore-all" => v
			.world()
			.runs
			.iter()
			.flat_map(|r| &r.columns)
			.any(|c| c.struck.contains(&true)),
		"new-manual" | "new-calculated" | "new-run" => !v.world().runs.is_empty(),
		"store" | "collection-setup" | "replay-advanced" if v.is_playing() => false,
		// It keeps the newest run and starts the next one.
		"store" => {
			let world = v.world();
			world
				.runs
				.last()
				.is_some_and(|r| r.columns.iter().any(|c| !c.values.is_empty()))
		}
		"replay-start" => v.is_playing() || v.can_play(),
		"replay-pause" => v.is_playing(),
		"replay-step" => v.is_paused(),
		"replay-rate" | "replay-advanced" => v.can_play(),
		"collection-setup" => v.world().mode.unwrap_or(TIME_BASED) <= SELECTED_EVENTS,
		"send-lists" => !v.world().runs.is_empty(),
		"send-datastats" | "send-graphs" => v.has_data(),
		"prediction-clear" => drawn.is_some_and(|g| !g.prediction.is_empty()),
		"match-remove" => drawn.is_some_and(|g| !g.motion.is_empty()),
		"show-graph-2" | "show-graph-both" => page.graphs.len() > 1,
		"integral" | "statistics" | "model" | "autoscale" => v.has_data(),
		c if c.starts_with("fit-") => v.has_data(),
		_ => true,
	}
}

/// The label for the state the page is in.
fn label(v: &DataQuestView, item: &'static str, command: &str) -> String {
	let page = v.page();
	let on = match command {
		"collect" if v.is_collecting() => return "Stop Collection".into(),
		"details" if !v.details_shown() => return "Show Details".into(),
		"tick-labels" if !page.tick_labels => return "Show Tick Labels".into(),
		"replay-start" if v.is_playing() => return "Stop Playback".into(),
		"replay-pause" if v.is_playing() => {
			return if v.is_paused() { "Resume" } else { "Pause" }.into();
		}
		"mode-time" => v.world().mode == Some(TIME_BASED),
		"mode-entry" => v.world().mode == Some(EVENTS_WITH_ENTRY),
		"mode-selected" => v.world().mode == Some(SELECTED_EVENTS),
		"trigger-on" | "trigger-off" => {
			let world = v.world();
			let on = world.trigger.as_ref().map(|t| t.enabled);
			v.trigger_sensor().is_some() && on == Some(command == "trigger-on")
		}
		"print-current" => page.print & 1 != 0,
		"print-all" => page.print == 14,
		"print-more" => !matches!(page.print, 1 | 14),
		"interpolate" => page.interpolate,
		"tangent" => page.tangent,
		"show-graph-1" => v.shown_graphs() == [0],
		"show-graph-2" => v.shown_graphs() == [1],
		"show-graph-both" => v.shown_graphs().len() == 2,
		"prediction-draw" => v.tool() != Tool::Region,
		_ => false,
	};
	mark(item, on)
}

/// The current choice of a list carries a bullet, as in TI's menus.
fn mark(label: &str, on: bool) -> String {
	if on { format!("• {label}") } else { label.to_owned() }
}

fn build(v: Option<&DataQuestView>, items: &[Item]) -> gio::Menu {
	let menu = gio::Menu::new();
	let mut section = gio::Menu::new();
	let mut n = 0;
	let mut add = |section: &gio::Menu, item: gio::MenuItem| {
		item.set_attribute_value("key", Some(&key(n).to_string().to_variant()));
		n += 1;
		section.append_item(&item);
	};
	let run = |label: &str, command: &str, on: bool| {
		let item = gio::MenuItem::new(Some(label), None);
		let action = if on { ACTION } else { "win.unavailable" };
		item.set_action_and_target_value(Some(action), on.then(|| command.to_variant()).as_ref());
		item
	};
	for i in items {
		match i {
			Sub(name @ "Calibrate", []) => {
				let sub = gio::Menu::new();
				for (at, (sensor, ways)) in v
					.map(DataQuestView::calibrations)
					.unwrap_or_default()
					.iter()
					.enumerate()
				{
					let of = gio::Menu::new();
					for (at, (way, command)) in ways.iter().enumerate() {
						let item = run(way, command, v.is_some_and(|v| enabled(v, command)));
						item.set_attribute_value("key", Some(&key(at).to_string().to_variant()));
						of.append_item(&item);
					}
					let item = gio::MenuItem::new_submenu(Some(sensor), &of);
					item.set_attribute_value("key", Some(&key(at).to_string().to_variant()));
					sub.append_item(&item);
				}
				let item = if sub.n_items() == 0 {
					run(name, "", false)
				} else {
					gio::MenuItem::new_submenu(Some(name), &sub)
				};
				add(&section, item);
			}
			Separator => {
				menu.append_section(None, &section);
				section = gio::Menu::new();
			}
			Sub(name, []) => {
				let sub = gio::Menu::new();
				for (at, (text, command, on)) in v.map(|v| listed(v, name)).unwrap_or_default().iter().enumerate() {
					let item = run(&mark(text, *on), command, v.is_some_and(|v| enabled(v, command)));
					item.set_attribute_value("key", Some(&key(at).to_string().to_variant()));
					sub.append_item(&item);
				}
				let item = if sub.n_items() == 0 {
					run(name, "", false)
				} else {
					gio::MenuItem::new_submenu(Some(name), &sub)
				};
				add(&section, item);
			}
			Sub(name, sub) => add(&section, gio::MenuItem::new_submenu(Some(name), &build(v, sub))),
			Insert(name, command) => {
				let text = v.map_or_else(|| (*name).to_owned(), |v| label(v, name, command));
				add(&section, run(&text, command, v.is_some_and(|v| enabled(v, command))));
			}
			Item::Action(name, _) | Off(name) => add(&section, run(name, "", false)),
		}
	}
	menu.append_section(None, &section);
	menu
}

/// The Document Tools menu of a DataQuest page.
pub fn tools_menu(view: Option<&DataQuestView>) -> gio::Menu {
	build(view, MENU)
}

/// Whether the figures of an analysis belong to a curve drawn over the points.
pub(super) fn is_curve(kind: &HelperKind) -> bool {
	matches!(kind, HelperKind::Fit { .. } | HelperKind::Model { .. })
}
