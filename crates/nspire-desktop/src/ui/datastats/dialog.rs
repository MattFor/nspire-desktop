//! The settings dialogs of a Data & Statistics page.

use gtk::prelude::*;

use super::super::dialogs;

/// A row of a settings dialog.
pub enum Field {
	/// A typed value.
	Text(&'static str, String),
	/// One of some names, and the one chosen now.
	Choice(&'static str, Vec<String>, String),
}

/// Shows TI's dialog of `rows`, their labels left of their values. OK hands the values to `accept`; an error it
/// returns is shown and leaves the dialog open for a correction.
pub fn ask(
	parent: &gtk::Window,
	title: &str,
	rows: Vec<Field>,
	accept: impl Fn(Vec<String>) -> Result<(), String> + 'static,
) {
	let dlg = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
	let read: Vec<Box<dyn Fn() -> String>> = rows
		.into_iter()
		.zip(0..)
		.map(|(field, row)| {
			let place = |label: &str, w: &gtk::Widget| {
				let name = label.trim_end_matches(':');
				w.set_widget_name(&name.to_lowercase());
				w.update_property(&[gtk::accessible::Property::Label(name)]);
				let l = gtk::Label::builder().label(label).xalign(1.0).build();
				grid.attach(&l, 0, row, 1, 1);
				grid.attach(w, 1, row, 1, 1);
			};
			match field {
				Field::Text(label, text) => {
					let e = gtk::Entry::builder().text(text).activates_default(true).build();
					place(label, e.upcast_ref());
					Box::new(move || e.text().into()) as Box<dyn Fn() -> String>
				}
				Field::Choice(label, names, now) => {
					let list = gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
					list.set_selected(names.iter().position(|n| *n == now).unwrap_or(0) as u32);
					place(label, list.upcast_ref());
					Box::new(move || names.get(list.selected() as usize).cloned().unwrap_or_default())
				}
			}
		})
		.collect();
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
	dialogs::add_escape(&dlg);
	ok.connect_clicked(move |b| match accept(read.iter().map(|r| r()).collect()) {
		Ok(()) => dialogs::close_window(b),
		Err(msg) => {
			if let Some(p) = b.root().and_downcast::<gtk::Window>() {
				dialogs::show_error(&p, msg);
			}
		}
	});
	cancel.connect_clicked(dialogs::close_window);
	dlg.present();
}
