//! Math Box Options ▸ Math Box Attributes... on a Notes page (ui-reference 12.13): the attributes of the math box
//! that last had the keyboard, stored in its `mbox/attr` as one undo step.

use gtk::prelude::*;

use super::editor::DocTab;
use super::notes::NotesView;
use crate::model::mathbox;

/// Show the dialog for the current math box of `view`.
pub fn show(tab: &DocTab, view: &NotesView) {
	let Some(w) = tab.window() else { return };
	let Some((_, entry, current)) = view.current_box() else {
		return;
	};
	let dlg = gtk::Window::builder()
		.title("Math Box Attributes (Current)")
		.transient_for(&w.win)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
	let mut combos = Vec::new();
	let mut checks = Vec::new();
	for (row, (name, label, choices)) in (0i32..).zip(mathbox::fields()) {
		// TI shows the two switches as check boxes below the lists (ui-reference 12.13).
		let check = match name {
			"wrap" => Some("Wrap expressions"),
			"warn" => Some("Show warning indicator"),
			_ => None,
		};
		if let Some(text) = check {
			let on = current.setting(name).unwrap_or(mathbox::default(name)) == "true";
			let b = gtk::CheckButton::builder().label(text).active(on).build();
			b.set_widget_name(name);
			grid.attach(&b, 0, row, 2, 1);
			checks.push((name, b, on));
			continue;
		}
		let l = gtk::Label::builder().label(label).xalign(1.0).build();
		let texts: Vec<&str> = choices.iter().map(|(t, _)| t.as_str()).collect();
		let combo = gtk::DropDown::from_strings(&texts);
		combo.set_widget_name(name);
		combo.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
		let value = current.setting(name).unwrap_or(mathbox::default(name)).to_owned();
		// A stored value the dialog has no choice for is shown as the default and kept unless changed.
		let shown = choices
			.iter()
			.position(|(_, v)| *v == value)
			.or_else(|| choices.iter().position(|(_, v)| v == mathbox::default(name)))
			.unwrap_or(0);
		combo.set_selected(u32::try_from(shown).unwrap_or(0));
		grid.attach(&l, 0, row, 1, 1);
		grid.attach(&combo, 1, row, 1, 1);
		combos.push((name, combo, choices, shown));
	}
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_homogeneous(true);
	bar.set_halign(gtk::Align::End);
	bar.append(&ok);
	bar.append(&cancel);
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(&grid);
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.set_default_widget(Some(&ok));
	let v = view.clone();
	ok.connect_clicked(move |b| {
		let changes: Vec<(String, String)> = combos
			.iter()
			.filter_map(|(name, combo, choices, shown)| {
				let pos = usize::try_from(combo.selected()).ok()?;
				let value = &choices.get(pos)?.1;
				(pos != *shown).then(|| ((*name).to_owned(), value.clone()))
			})
			.chain(
				checks
					.iter()
					.filter(|(_, b, on)| b.is_active() != *on)
					.map(|(name, b, _)| ((*name).to_owned(), b.is_active().to_string())),
			)
			.collect();
		super::dialogs::close_window(b);
		v.set_attributes(&entry, &changes);
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}
