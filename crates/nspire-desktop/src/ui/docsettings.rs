//! File ▸ Settings ▸ Document Settings...: TI's nine General Settings, stored in the document (`Document.xml`
//! `settings`) as one undo step.

use gtk::prelude::*;
use nspire_doc::Edit;

use super::dialogs::ask;
use super::editor::DocTab;
use crate::config::Config;

/// A setting: its name, TI's label and the choices as (text, stored value).
type Field = (&'static str, &'static str, Vec<(String, u8)>);

/// The settings in TI's order; the first choice is TI's default except for Display Digits (Float6).
fn fields() -> Vec<Field> {
	let digits = std::iter::once(("Float".to_owned(), 1))
		.chain((1..=12).map(|n| (format!("Float{n}"), n + 1)))
		.chain((0..=12).map(|n| (format!("Fix{n}"), n + 14)))
		.collect();
	let list = |items: &[(&str, u8)]| items.iter().map(|(t, v)| ((*t).to_owned(), *v)).collect::<Vec<_>>();
	vec![
		("ddig", "Display Digits:", digits),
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
	if name == "ddig" { 7 } else { 1 }
}

/// What Make Default stored, for a new document.
pub fn defaults(config: &Config) -> Vec<Edit> {
	fields()
		.into_iter()
		.filter_map(|(name, _, choices)| {
			let v = config.document_setting(name)?;
			(v != factory(name) && choices.iter().any(|(_, c)| *c == v)).then(|| Edit::SetSetting {
				name: name.to_owned(),
				value: v.to_string(),
			})
		})
		.collect()
}

/// Show the dialog for `tab`'s document.
pub fn show(tab: &DocTab) {
	let Some(w) = tab.window() else { return };
	let dlg = gtk::Window::builder()
		.title("Document Settings")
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
	let mut combos = Vec::new();
	for (row, (name, label, choices)) in (0i32..).zip(fields()) {
		let l = gtk::Label::builder().label(label).xalign(1.0).build();
		let texts: Vec<&str> = choices.iter().map(|(t, _)| t.as_str()).collect();
		let combo = gtk::DropDown::from_strings(&texts);
		combo.set_widget_name(name);
		combo.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
		let current = tab
			.doc
			.borrow()
			.setting(name)
			.and_then(|v| v.trim().parse::<u8>().ok())
			.unwrap_or_else(|| factory(name));
		let pos = choices.iter().position(|(_, v)| *v == current).unwrap_or(0);
		combo.set_selected(u32::try_from(pos).unwrap_or(0));
		grid.attach(&l, 0, row, 1, 1);
		grid.attach(&combo, 1, row, 1, 1);
		combos.push((name, combo, choices, current));
	}
	let frame = gtk::Frame::builder().label("General Settings").child(&grid).build();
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
	let c = combos.clone();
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
			for (name, combo, choices, _) in &c {
				let pos = choices.iter().position(|(_, v)| *v == factory(name)).unwrap_or(0);
				combo.set_selected(u32::try_from(pos).unwrap_or(0));
			}
		});
	});
	// Stores what the fields show; the values, for Make Default.
	let weak = tab.downgrade();
	let apply = std::rc::Rc::new(move || -> Vec<(&'static str, u8)> {
		let mut edits = Vec::new();
		let mut values = Vec::new();
		for (name, combo, choices, current) in &combos {
			let Some((_, v)) = usize::try_from(combo.selected()).ok().and_then(|i| choices.get(i)) else {
				continue;
			};
			values.push((*name, *v));
			if v != current {
				edits.push(Edit::SetSetting {
					name: (*name).to_owned(),
					value: v.to_string(),
				});
			}
		}
		if let Some(t) = weak.upgrade() {
			t.transaction("Change Settings", edits, None, false);
		}
		values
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
