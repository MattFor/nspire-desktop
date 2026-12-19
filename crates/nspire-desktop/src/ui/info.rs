//! Handheld information (the work-area page and the dialog) and About.

use gtk::prelude::*;

use nspire_link::DeviceInfo;

use crate::model::errors;
use crate::model::format;

/// A two-column grid of every device-information field.
fn grid(info: &DeviceInfo) -> gtk::Grid {
	let g = gtk::Grid::builder().column_spacing(18).row_spacing(4).build();
	for (row, (label, value)) in (0i32..).zip(format::info_rows(info)) {
		let l = gtk::Label::builder().label(label).xalign(1.0).build();
		l.add_css_class("dim-label");
		let v = gtk::Label::builder().label(value).xalign(0.0).selectable(true).build();
		g.attach(&l, 0, row, 1, 1);
		g.attach(&v, 1, row, 1, 1);
	}
	g
}

/// Fill the work area's Handheld page: the selected handheld's information and its actions, or TI's empty
/// text.
pub fn fill_page(page: &gtk::Box, name: Option<&str>, info: Option<&DeviceInfo>) {
	clear(page);
	let (Some(name), Some(info)) = (name, info) else {
		let l = gtk::Label::new(Some(errors::NO_HANDHELD));
		l.add_css_class("dim-label");
		l.set_vexpand(true);
		page.append(&l);
		return;
	};
	let title = gtk::Label::builder().label(name).xalign(0.0).build();
	title.add_css_class("title-2");
	page.append(&title);
	let g = grid(info);
	g.set_halign(gtk::Align::Start);
	page.append(&g);
	let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	for (label, action) in [
		("Capture Selected Handheld", "win.capture"),
		("Install OS...", "win.install-os"),
		("Check for OS Update", "win.check-os-update"),
	] {
		buttons.append(&gtk::Button::builder().label(label).action_name(action).build());
	}
	page.append(&buttons);
}

/// The Handheld page's title when the only handheld cannot be used.
pub const CANNOT_USE: &str = "The handheld cannot be used";

/// The work area when no handheld can be used: why, and the fix, selectable. The indented lines of `problem` are
/// commands (the udev rule and its reload): Copy Command puts them on the clipboard.
pub fn fill_problem(page: &gtk::Box, title: &str, problem: &str) {
	clear(page);
	let title = gtk::Label::builder().label(title).xalign(0.0).wrap(true).build();
	title.add_css_class("title-2");
	page.append(&title);
	let text = gtk::Label::builder()
		.label(problem)
		.xalign(0.0)
		.wrap(true)
		.wrap_mode(gtk::pango::WrapMode::WordChar)
		.selectable(true)
		.build();
	text.add_css_class("fix-text");
	page.append(&text);
	let commands: Vec<&str> = problem.lines().filter(|l| l.starts_with("  ")).map(str::trim).collect();
	if !commands.is_empty() {
		let commands = commands.join("\n");
		let copy = gtk::Button::builder()
			.label("Copy Command")
			.halign(gtk::Align::Start)
			.build();
		copy.connect_clicked(move |b| b.clipboard().set_text(&commands));
		page.append(&copy);
	}
}

fn clear(page: &gtk::Box) {
	let mut child = page.first_child();
	while let Some(c) = child {
		child = c.next_sibling();
		page.remove(&c);
	}
	page.set_margin_top(24);
	page.set_margin_start(24);
	page.set_margin_end(24);
	page.set_margin_bottom(24);
}

/// Tools ▸ Handheld Information...: TI's Device Information dialog with every field.
pub fn dialog(parent: &impl IsA<gtk::Window>, info: &DeviceInfo) -> gtk::Window {
	let win = gtk::Window::builder()
		.title("Handheld Information")
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(16);
	body.set_margin_bottom(12);
	body.set_margin_start(16);
	body.set_margin_end(16);
	body.append(&grid(info));
	let close = gtk::Button::with_label("Close");
	close.set_halign(gtk::Align::End);
	close.connect_clicked(super::dialogs::close_window);
	body.append(&close);
	win.set_child(Some(&body));
	win.set_default_widget(Some(&close));
	win.present();
	win
}

/// Help ▸ About Nspire Desktop.
pub fn about(parent: &impl IsA<gtk::Window>) {
	gtk::AboutDialog::builder()
		.transient_for(parent)
		.modal(true)
		.program_name(super::NAME)
		.version(env!("CARGO_PKG_VERSION"))
		.logo_icon_name(super::APP_ID)
		.comments(
			"Desktop software for TI-Nspire\u{2122} handhelds on Linux: files, screen captures and OS updates.\n\n\
			 TI-Nspire is a trademark of Texas Instruments. This project is not affiliated with or endorsed by \
			 Texas Instruments.",
		)
		.website(super::HOME_URL)
		.website_label("Project page")
		.copyright("\u{a9} 2026 MattFor")
		.license_type(gtk::License::MitX11)
		.authors(["MattFor"])
		.build()
		.present();
}
