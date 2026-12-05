//! File ▸ View Copyright Information: the document's own rights record, when it has one, then the app's
//! licence and the notices of the programs it uses. The text is ours, not TI's.

use gtk::prelude::*;
use nspire_doc::Rights;

/// The app's notices, below the document's record.
pub const NOTICES: &str = "Nspire Desktop \u{a9} 2026 MattFor, released under the MIT licence.\n\n\
	TI-Nspire is a trademark of Texas Instruments. This project is not affiliated with or endorsed by Texas \
	Instruments.\n\n\
	Computer algebra: Giac, licensed under the GNU GPL 3. Nspire Desktop runs the giac program installed on this \
	computer as a separate process and does not link it.\n\n\
	Python: MicroPython 1.29.0, \u{a9} 2013-2026 Damien P. George, released under the MIT licence.";

/// The dialog for a document with `rights` (none for most documents).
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
	if rights.is_empty() {
		body.append(&text("This document has no copyright record."));
	}
	for r in rights {
		body.append(&record(r));
	}
	body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
	let notices = text(NOTICES);
	notices.add_css_class("dim-label");
	body.append(&notices);
	let close = gtk::Button::with_label("Close");
	close.set_halign(gtk::Align::End);
	close.connect_clicked(super::dialogs::close_window);
	body.append(&close);
	win.set_child(Some(&body));
	win.set_default_widget(Some(&close));
	// Not a selectable label: it would open with its text selected.
	GtkWindowExt::set_focus(&win, Some(&close));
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
