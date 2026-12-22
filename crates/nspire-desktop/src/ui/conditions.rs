//! Actions ▸ Set Conditions: TI's Conditional Attributes for one object, and its map of colour numbers.

use gtk::prelude::*;
use nspire_doc::apps::{CONDITION_COLOURS, Conditions, GeometryEdit};
use nspire_doc::{Edit, PaneId};

use super::editor::DocTab;

/// Ask for the conditions of object `id` of `pane` that has `now`, and store them; `after` runs when they changed.
pub fn edit(tab: &DocTab, pane: PaneId, id: u32, now: &Conditions, after: impl Fn() + 'static) {
	let Some(w) = tab.window() else { return };
	let weak = tab.downgrade();
	show(w.win.upcast_ref(), now, move |conditions| {
		let Some(tab) = weak.upgrade() else { return true };
		let edit = GeometryEdit::Conditions { id, conditions };
		let ok = tab.transaction("Set Conditions", vec![Edit::Geometry { pane, edit }], Some(pane), true);
		after();
		ok
	});
}

/// Hide/Show on an object whose condition decides: TI offers to change that. `edit` asks for the conditions.
pub fn offer(tab: &DocTab, edit: impl Fn() + 'static) {
	let Some(w) = tab.window() else { return };
	gtk::glib::spawn_future_local(async move {
		let answer = super::dialogs::ask(
			&w.win,
			"Object Has Conditions",
			"Visibility conditions are set for this object.\nWould you like to modify them now?",
			&["Modify Conditions", "Cancel"],
			0,
		);
		if answer.await == Some(0) {
			edit();
		}
	});
}

/// Ask for the conditions of an object that has `now`; `set` stores them and says whether they could be read.
pub fn show(parent: &gtk::Window, now: &Conditions, set: impl Fn(Conditions) -> bool + 'static) {
	let dlg = gtk::Window::builder()
		.title("Conditional Attributes")
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
	let row = |r: i32, label: &str, name: &str, hint: &str, text: &str| {
		let l = gtk::Label::builder().label(label).xalign(1.0).build();
		let e = gtk::Entry::builder()
			.text(text)
			.placeholder_text(hint)
			.width_chars(24)
			.activates_default(true)
			.build();
		e.set_widget_name(name);
		e.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
		grid.attach(&l, 0, r, 1, 1);
		grid.attach(&e, 1, r, 1, 1);
		e
	};
	let when = row(0, "Show When:", "show-when", "<Enter condition>", &now.show_when);
	let line = row(1, "Line Color:", "line-color", "<Enter expression>", &now.line);
	let fill = row(2, "Fill Color:", "fill-color", "<Enter expression>", &now.fill);
	let colours = gtk::Button::with_label("Colors...");
	colours.connect_clicked(|b| {
		if let Some(w) = b.root().and_downcast::<gtk::Window>() {
			colour_map(&w);
		}
	});
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_homogeneous(true);
	bar.set_halign(gtk::Align::End);
	bar.append(&colours);
	bar.append(&ok);
	bar.append(&cancel);
	dlg.set_child(Some(&body(&[grid.upcast_ref(), bar.upcast_ref()])));
	dlg.set_default_widget(Some(&ok));
	ok.connect_clicked(move |b| {
		let text = |e: &gtk::Entry| e.text().trim().to_owned();
		let chosen = Conditions {
			show_when: text(&when),
			line: text(&line),
			fill: text(&fill),
		};
		if set(chosen) {
			super::dialogs::close_window(b);
		}
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}

/// Colors...: what the numbers 1 to 15 mean.
fn colour_map(parent: &gtk::Window) {
	let dlg = gtk::Window::builder()
		.title("Conditional Color")
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(4).column_spacing(4).build();
	for (i, rgb) in CONDITION_COLOURS.into_iter().enumerate() {
		let swatch = gtk::DrawingArea::builder().content_width(24).content_height(24).build();
		swatch.set_draw_func(move |area, cr, w, h| {
			let part = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
			cr.set_source_rgb(part(16), part(8), part(0));
			let _ = cr.paint();
			let fg = area.color();
			cr.set_source_rgba(f64::from(fg.red()), f64::from(fg.green()), f64::from(fg.blue()), 0.5);
			cr.set_line_width(1.0);
			cr.rectangle(0.5, 0.5, f64::from(w) - 1.0, f64::from(h) - 1.0);
			let _ = cr.stroke();
		});
		grid.attach(&swatch, i as i32, 0, 1, 1);
		grid.attach(&gtk::Label::new(Some(&(i + 1).to_string())), i as i32, 1, 1, 1);
	}
	let text = gtk::Label::new(Some("The value of the expression determines the object color."));
	let ok = gtk::Button::with_label("OK");
	ok.set_halign(gtk::Align::End);
	ok.connect_clicked(super::dialogs::close_window);
	dlg.set_child(Some(&body(&[text.upcast_ref(), grid.upcast_ref(), ok.upcast_ref()])));
	super::dialogs::add_escape(&dlg);
	dlg.present();
}

fn body(rows: &[&gtk::Widget]) -> gtk::Box {
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	for r in rows {
		body.append(*r);
	}
	body
}
