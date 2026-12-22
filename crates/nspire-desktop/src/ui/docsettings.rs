//! File ▸ Settings ▸ Document Settings...: TI's nine General Settings, and the Settings of Graphs & Geometry and Data &
//! Statistics pages; stored in the document (`Document.xml` `settings`) as one undo step.

use gtk::prelude::*;
use nspire_doc::apps::{Geometry, GeometryEdit, GraphsEdit, measurement_settings};
use nspire_doc::{App, Edit};

use super::dialogs::ask;
use super::editor::DocTab;
use crate::config::Config;

/// A setting: its name, TI's label and the choices as (text, stored value); without choices a check box.
type Field = (&'static str, &'static str, Vec<(String, u8)>);

fn list(items: &[(&str, u8)]) -> Vec<(String, u8)> {
	items.iter().map(|(t, v)| ((*t).to_owned(), *v)).collect()
}

/// Display Digits' choices, `space` between the word and the number.
fn digits(space: &str) -> Vec<(String, u8)> {
	std::iter::once(("Float".to_owned(), 1))
		.chain((1..=12).map(|n| (format!("Float{space}{n}"), n + 1)))
		.chain((0..=12).map(|n| (format!("Fix{space}{n}"), n + 14)))
		.collect()
}

/// Display Digits of the pages: Auto comes first.
fn page_digits() -> Vec<(String, u8)> {
	let mut digits = digits(" ");
	digits.insert(0, ("Auto".to_owned(), 0));
	digits
}

/// The Data & Statistics Settings.
fn stats_fields() -> Vec<Field> {
	vec![
		("ds_dispdig", "Display Digits:", page_digits()),
		("ds_diagnostics", "Diagnostics", Vec::new()),
	]
}

/// The Graphs & Geometry Settings in TI's order.
fn graph_fields() -> Vec<Field> {
	let angles = || list(&[("Auto", 0), ("Radian", 1), ("Degree", 2), ("Gradian", 3)]);
	vec![
		("gg_ddig", "Display Digits:", page_digits()),
		("gg_graphang", "Graphing Angle:", angles()),
		("gg_geomang", "Geometry Angle:", angles()),
		(
			"gg_grid",
			"Grid:",
			list(&[("No Grid", 0), ("Dot Grid", 1), ("Lined Grid", 2)]),
		),
		("gg_hideplotlabels", "Automatically hide plot labels", Vec::new()),
		("gg_axisendv", "Show axes end values", Vec::new()),
		(
			"gg_tooltipfunman",
			"Show tool tips for function manipulation",
			Vec::new(),
		),
		("gg_autopoi", "Automatically find points of interest", Vec::new()),
		(
			"gg_integerangles",
			"Force geometric triangle angles to integers",
			Vec::new(),
		),
		("gg_autolabeling", "Automatically label points", Vec::new()),
	]
}

/// The settings in TI's order; the first choice is TI's default except for Display Digits (Float6).
fn fields() -> Vec<Field> {
	vec![
		("ddig", "Display Digits:", digits("")),
		("angf", "Angle:", list(&[("Radian", 1), ("Degree", 2), ("Gradian", 3)])),
		(
			"expf",
			"Exponential Format:",
			list(&[("Normal", 1), ("Scientific", 2), ("Engineering", 3)]),
		),
		(
			"cplxf",
			"Real or Complex Format:",
			list(&[("Real", 1), ("Rectangular", 2), ("Polar", 3)]),
		),
		(
			"exapp",
			"Calculation Mode:",
			list(&[("Auto", 1), ("Exact", 3), ("Approximate", 2)]),
		),
		(
			"casAndExactMode",
			"CAS Mode:",
			list(&[("On", 1), ("Exact Arithmetic", 2), ("Off", 3)]),
		),
		(
			"vectf",
			"Vector Format:",
			list(&[("Rectangular", 1), ("Cylindrical", 2), ("Spherical", 3)]),
		),
		("base", "Base:", list(&[("Decimal", 1), ("Hex", 2), ("Binary", 3)])),
		("unit", "Unit System:", list(&[("SI", 1), ("Eng/US", 2)])),
	]
}

/// TI's factory value of a setting.
fn factory(name: &str) -> u8 {
	match name {
		"ddig" => 7,
		"gg_ddig" => 5,
		"gg_geomang" => 2,
		"gg_graphang" | "gg_grid" | "gg_hideplotlabels" | "gg_tooltipfunman" | "gg_integerangles"
		| "gg_autolabeling" | "ds_dispdig" | "ds_diagnostics" => 0,
		_ => 1,
	}
}

/// What Make Default stored, for a new document.
pub fn defaults(config: &Config) -> Vec<Edit> {
	fields()
		.into_iter()
		.chain(graph_fields())
		.chain(stats_fields())
		.filter_map(|(name, _, choices)| {
			let v = config.document_setting(name)?;
			let valid = if choices.is_empty() {
				v <= 1
			} else {
				choices.iter().any(|(_, c)| *c == v)
			};
			(v != factory(name) && valid).then(|| Edit::SetSetting {
				name: name.to_owned(),
				value: v.to_string(),
			})
		})
		.collect()
}

/// Document Settings for `tab`'s document.
pub fn show(tab: &DocTab) {
	dialog(tab, ("Document Settings", "General Settings"), fields(), |_, _| {
		Vec::new()
	});
}

/// Settings ▸ Settings... of a Graphs or Geometry page. What it changes reaches the pages too: every measurement's
/// digits and unit, each Graphs page's grid and end values.
pub fn show_graphs(tab: &DocTab) {
	let title = "Graphs & Geometry Settings";
	dialog(tab, (title, "Graphs & Geometry"), graph_fields(), page_edits);
}

/// Settings ▸ Settings... of a Data & Statistics page.
pub fn show_stats(tab: &DocTab) {
	let title = "Data & Statistics Settings";
	dialog(tab, (title, "Data & Statistics"), stats_fields(), |_, _| Vec::new());
}

/// The pages' part of changed Graphs & Geometry Settings, before the document's own: measurements are converted from
/// the unit the document still holds.
fn page_edits(tab: &DocTab, changed: &[(&str, u8)]) -> Vec<Edit> {
	let new = |name: &str| changed.iter().find(|c| c.0 == name).map(|c| c.1);
	let doc = tab.doc.borrow();
	let (digits, angle) = measurement_settings(&doc, new("gg_ddig"), new("gg_geomang"));
	let measures = new("gg_ddig").is_some() || new("gg_geomang").is_some();
	let mut edits = Vec::new();
	for page in doc.problems().flat_map(|p| p.pages().collect::<Vec<_>>()) {
		for pane in page.panes() {
			if measures && Geometry::of(&pane).is_ok() {
				edits.push(Edit::Geometry {
					pane: pane.id(),
					edit: GeometryEdit::Settings { digits, angle },
				});
			}
			if let Ok(App::Graphs(_)) = pane.app() {
				let grid = new("gg_grid").map(GraphsEdit::SetGrid);
				let ends = new("gg_axisendv").map(|v| GraphsEdit::SetEndValues(v != 0));
				edits.extend(
					[grid, ends]
						.into_iter()
						.flatten()
						.map(|edit| Edit::Graphs { pane: pane.id(), edit }),
				);
			}
		}
	}
	edits
}

/// A setting's control.
#[derive(Clone)]
enum Control {
	List(gtk::DropDown, Vec<(String, u8)>),
	Check(gtk::CheckButton),
}

impl Control {
	fn set(&self, value: u8) {
		match self {
			Control::List(list, choices) => {
				let at = choices.iter().position(|(_, v)| *v == value).unwrap_or(0);
				list.set_selected(u32::try_from(at).unwrap_or(0));
			}
			Control::Check(check) => check.set_active(value != 0),
		}
	}

	fn value(&self) -> Option<u8> {
		match self {
			Control::List(list, choices) => Some(choices.get(usize::try_from(list.selected()).ok()?)?.1),
			Control::Check(check) => Some(check.is_active().into()),
		}
	}
}

/// A dialog of settings; `extra` adds the edits that go before the changed settings, in the same undo step.
fn dialog(
	tab: &DocTab,
	(title, group): (&str, &str),
	fields: Vec<Field>,
	extra: impl Fn(&DocTab, &[(&str, u8)]) -> Vec<Edit> + 'static,
) {
	let Some(w) = tab.window() else { return };
	let dlg = gtk::Window::builder()
		.title(title)
		.transient_for(&w.win)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder()
		.row_spacing(6)
		.column_spacing(10)
		.margin_top(8)
		.margin_bottom(8)
		.margin_start(12)
		.margin_end(12)
		.build();
	let mut controls = Vec::new();
	for (row, (name, label, choices)) in (0i32..).zip(fields) {
		let current = tab
			.doc
			.borrow()
			.setting(name)
			.and_then(|v| v.trim().parse::<u8>().ok())
			.unwrap_or_else(|| factory(name));
		let control = if choices.is_empty() {
			let check = gtk::CheckButton::with_label(label);
			check.set_widget_name(name);
			grid.attach(&check, 0, row, 2, 1);
			Control::Check(check)
		} else {
			let l = gtk::Label::builder().label(label).xalign(1.0).build();
			let texts: Vec<&str> = choices.iter().map(|(t, _)| t.as_str()).collect();
			let combo = gtk::DropDown::from_strings(&texts);
			combo.set_widget_name(name);
			combo.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
			grid.attach(&l, 0, row, 1, 1);
			grid.attach(&combo, 1, row, 1, 1);
			Control::List(combo, choices)
		};
		control.set(current);
		controls.push((name, control, current));
	}
	let frame = gtk::Frame::builder().label(group).child(&grid).build();
	let make_default = gtk::Button::with_label("Make Default");
	let restore = gtk::Button::with_label("Restore");
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_homogeneous(true);
	bar.append(&make_default);
	bar.append(&restore);
	bar.append(&ok);
	bar.append(&cancel);
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(&frame);
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.set_default_widget(Some(&ok));
	let c = controls.clone();
	let (win, d) = (w.downgrade(), dlg.downgrade());
	restore.connect_clicked(move |_| {
		let (Some(w), d, c) = (win.upgrade(), d.clone(), c.clone()) else {
			return;
		};
		w.spawn(|_| async move {
			let Some(d) = d.upgrade() else { return };
			let message = "Restore settings to factory defaults?";
			if ask(&d, "Restore Defaults", message, &["OK", "Cancel"], 0).await != Some(0) {
				return;
			}
			for (name, control, _) in &c {
				control.set(factory(name));
			}
		});
	});
	// Stores what the fields show; the values, for Make Default.
	let weak = tab.downgrade();
	let apply = std::rc::Rc::new(move || -> Vec<(&'static str, u8)> {
		let values: Vec<(&'static str, u8, u8)> = controls
			.iter()
			.filter_map(|(name, control, current)| Some((*name, control.value()?, *current)))
			.collect();
		let changed: Vec<(&str, u8)> = values.iter().filter(|v| v.1 != v.2).map(|v| (v.0, v.1)).collect();
		if let Some(t) = weak.upgrade()
			&& !changed.is_empty()
		{
			let mut edits = extra(&t, &changed);
			edits.extend(changed.iter().map(|(name, value)| Edit::SetSetting {
				name: (*name).to_owned(),
				value: value.to_string(),
			}));
			t.transaction("Change Settings", edits, None, false);
		}
		values.iter().map(|v| (v.0, v.1)).collect()
	});
	let a = apply.clone();
	ok.connect_clicked(move |b| {
		a();
		super::dialogs::close_window(b);
	});
	let (win, d) = (w.downgrade(), dlg.downgrade());
	make_default.connect_clicked(move |_| {
		let (Some(w), d, apply) = (win.upgrade(), d.clone(), apply.clone()) else {
			return;
		};
		w.spawn(|w| async move {
			let Some(d) = d.upgrade() else { return };
			let message = "Apply your settings and save them as defaults for new documents?";
			if ask(&d, "Apply and Save as Default", message, &["OK", "Cancel"], 0).await == Some(0) {
				let values = apply();
				w.config.borrow_mut().set_document_settings(&values);
				d.close();
			}
		});
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}
