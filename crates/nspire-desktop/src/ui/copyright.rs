//! File ▸ View Copyright Information: the document's own rights record. As in TI, a document without one has the
//! item grey.

use gtk::prelude::*;
use nspire_doc::Rights;

/// The dialog for a document with `rights`.
pub fn show(parent: &impl IsA<gtk::Window>, rights: &[Rights]) -> gtk::Window {
	let win = gtk::Window::builder()
		.title("Copyright Information")
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.default_width(460)
		.build();
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(16);
	body.set_margin_bottom(12);
	body.set_margin_start(16);
	body.set_margin_end(16);
	for r in rights {
		body.append(&record(r));
	}
	let close = gtk::Button::with_label("Close");
	close.set_halign(gtk::Align::End);
	close.connect_clicked(super::dialogs::close_window);
	body.append(&close);
	win.set_child(Some(&body));
	win.set_default_widget(Some(&close));
	// Not a selectable label: it would open with its text selected.
	GtkWindowExt::set_focus(&win, Some(&close));
	super::dialogs::add_escape(&win);
	win.present();
	win
}

fn record(r: &Rights) -> gtk::Grid {
	let g = gtk::Grid::builder().column_spacing(18).row_spacing(4).build();
	let kind = if r.public_domain { "Public domain" } else { "Copyright" };
	let rows = [
		("Type", kind),
		("Author", &r.author),
		("Year", &r.year),
		("Owner", &r.owner),
		("Comments", &r.comments),
	];
	for (row, (label, value)) in (0i32..).zip(rows.into_iter().filter(|(_, v)| !v.is_empty())) {
		let l = gtk::Label::builder().label(label).xalign(1.0).yalign(0.0).build();
		l.add_css_class("dim-label");
		g.attach(&l, 0, row, 1, 1);
		g.attach(&text(value), 1, row, 1, 1);
	}
	g
}

fn text(s: &str) -> gtk::Label {
	gtk::Label::builder()
		.label(s)
		.xalign(0.0)
		.wrap(true)
		.max_width_chars(60)
		.selectable(true)
		.build()
}
