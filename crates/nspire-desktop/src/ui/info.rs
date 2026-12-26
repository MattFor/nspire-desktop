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

/// Help ▸ About Nspire Desktop. Not `gtk::AboutDialog`: its first page has room for one link.
pub fn about(parent: &impl IsA<gtk::Window>) -> gtk::Window {
	let win = gtk::Window::builder()
		.title(format!("About {}", super::NAME))
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(16);
	body.set_margin_bottom(12);
	body.set_margin_start(16);
	body.set_margin_end(16);
	let text = |s: &str| {
		gtk::Label::builder()
			.label(s)
			.xalign(0.0)
			.wrap(true)
			.max_width_chars(56)
			.build()
	};
	let head = gtk::Box::new(gtk::Orientation::Horizontal, 16);
	head.append(&gtk::Image::builder().icon_name(super::APP_ID).pixel_size(64).build());
	let names = gtk::Box::new(gtk::Orientation::Vertical, 2);
	names.set_valign(gtk::Align::Center);
	let name = text(super::NAME);
	name.add_css_class("title-2");
	names.append(&name);
	names.append(&text(&format!("Version {}", env!("CARGO_PKG_VERSION"))));
	names.append(&text("Made by MattFor"));
	head.append(&names);
	body.append(&head);
	body.append(&text(env!("CARGO_PKG_DESCRIPTION")));
	let links = gtk::Box::new(gtk::Orientation::Horizontal, 24);
	for (url, label) in [
		(super::HOME_URL, "Project page"),
		(super::SUPPORT_URL, "Support on Ko-fi"),
	] {
		let link = gtk::LinkButton::with_label(url, label);
		link.add_css_class("about-link");
		links.append(&link);
	}
	body.append(&links);
	body.append(&text(
		"TI-Nspire is a trademark of Texas Instruments. This project is not affiliated with or endorsed by Texas \
		 Instruments.",
	));
	body.append(&text(
		"Computer algebra: Giac, licensed under the GNU GPL 3. Nspire Desktop runs the giac program installed on this \
		 computer as a separate process and does not link it.",
	));
	body.append(&text(
		"Python: MicroPython 1.29.0, \u{a9} 2013-2026 Damien P. George, released under the MIT licence.",
	));
	body.append(&text(
		"Lua scripts: Lua 5.1.5, \u{a9} 1994-2012 Lua.org, PUC-Rio, released under the MIT licence.",
	));
	body.append(&text(
		"Physics in Lua scripts: a port of Chipmunk 5.3.4, \u{a9} 2007 Scott Lembcke and Howling Moon Software, \
		 released under the MIT licence.",
	));
	// The file's lines are shorter than the window: each paragraph wraps as one.
	let terms = include_str!("../../../../LICENSE").trim_end();
	let terms: Vec<String> = terms.split("\n\n").map(|p| p.replace('\n', " ")).collect();
	let terms = text(&terms.join("\n\n"));
	terms.set_margin_top(6);
	terms.set_margin_end(12);
	let scroller = gtk::ScrolledWindow::builder()
		.hscrollbar_policy(gtk::PolicyType::Never)
		.overlay_scrolling(false)
		.min_content_height(200)
		.child(&terms)
		.build();
	let licence = gtk::Expander::builder()
		.label("\u{a9} 2026 MattFor, MIT licence")
		.child(&scroller)
		.build();
	body.append(&licence);
	let close = gtk::Button::with_label("Close");
	close.set_halign(gtk::Align::End);
	close.connect_clicked(super::dialogs::close_window);
	body.append(&close);
	win.set_child(Some(&body));
	win.set_default_widget(Some(&close));
	GtkWindowExt::set_focus(&win, Some(&close));
	super::dialogs::add_escape(&win);
	win.present();
	win
}
