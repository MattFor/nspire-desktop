//! File ▸ Settings ▸ Preferences...: the folders TI keeps under `Documents\TI-Nspire CX` (start folder,
//! screen captures, OS files), the library folder (MyLib), the capture image format, and under Advanced switches that
//! TI's software does not have. Changes apply at once.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};
use nspire_doc::PageSize;

use super::window::Window;
use crate::config::Config;
use crate::model::capture::Format;

type Setter = fn(&mut Config, &Path);

fn folder_row(w: &Window, grid: &gtk::Grid, row: i32, label: &str, current: PathBuf, set: Setter) {
	let l = gtk::Label::builder().label(label).xalign(1.0).build();
	let value = gtk::Label::builder()
		.label(current.display().to_string())
		.xalign(0.0)
		.hexpand(true)
		.ellipsize(gtk::pango::EllipsizeMode::Middle)
		.build();
	let browse = gtk::Button::with_label("Browse...");
	let (weak, v, title) = (w.downgrade(), value.clone(), label.trim_end_matches(':').to_owned());
	browse.connect_clicked(move |_| {
		let Some(w) = weak.upgrade() else { return };
		let (v, title) = (v.clone(), title.clone());
		glib::spawn_future_local(async move {
			let dialog = gtk::FileDialog::builder()
				.title(title)
				.modal(true)
				.initial_folder(&gio::File::for_path(v.label().as_str()))
				.build();
			if let Some(p) = dialog
				.select_folder_future(Some(&w.win))
				.await
				.ok()
				.and_then(|f| f.path())
			{
				set(&mut w.config.borrow_mut(), &p);
				v.set_label(&p.display().to_string());
			}
		});
	});
	grid.attach(&l, 0, row, 1, 1);
	grid.attach(&value, 1, row, 1, 1);
	grid.attach(&browse, 2, row, 1, 1);
}

/// TI's settings dialog of one choice: `prompt`, a radio button per choice, OK and Cancel. OK passes the choice
/// to `set`.
fn choice_dialog(w: &Window, title: &str, prompt: &str, choices: &[&str], current: usize, set: fn(&Window, usize)) {
	let dlg = gtk::Window::builder()
		.title(title)
		.transient_for(&w.win)
		.modal(true)
		.resizable(false)
		.build();
	let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(16);
	body.set_margin_end(16);
	body.append(&gtk::Label::builder().label(prompt).xalign(0.0).build());
	let mut radios: Vec<gtk::CheckButton> = Vec::new();
	for (i, c) in choices.iter().enumerate() {
		let r = gtk::CheckButton::with_label(c);
		r.set_margin_start(12);
		r.set_group(radios.first());
		r.set_active(i == current);
		body.append(&r);
		radios.push(r);
	}
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_homogeneous(true);
	bar.set_halign(gtk::Align::End);
	bar.set_margin_top(6);
	bar.append(&ok);
	bar.append(&cancel);
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.set_default_widget(Some(&ok));
	let weak = w.downgrade();
	ok.connect_clicked(move |b| {
		if let (Some(w), Some(i)) = (weak.upgrade(), radios.iter().position(gtk::CheckButton::is_active)) {
			set(&w, i);
		}
		super::dialogs::close_window(b);
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}

const PREVIEWS: [Option<PageSize>; 3] = [Some(PageSize::Handheld), Some(PageSize::Computer), None];

/// File ▸ Settings ▸ Preview Settings...: the preview documents open in.
pub fn preview_settings(w: &Window) {
	let current = w.config.borrow().open_preview();
	let at = PREVIEWS.iter().position(|p| *p == current).unwrap_or(2);
	choice_dialog(
		w,
		"Preview Settings",
		"Always open documents in:",
		&["Handheld Preview", "Computer Preview", "Document Default Setting"],
		at,
		|w, i| {
			w.config
				.borrow_mut()
				.set_open_preview(PREVIEWS.get(i).copied().flatten())
		},
	);
}

/// File ▸ Settings ▸ Keypad Options...: the keypad's faceplate. TI's `TI-SmartView Folder:` is left out: the keypad
/// is our own drawing.
pub fn keypad_options(w: &Window) {
	use super::keypad::FACEPLATES;
	let current = w.config.borrow().keypad_faceplate();
	let at = FACEPLATES.iter().position(|f| f.0 == current).unwrap_or(0);
	let labels: Vec<&str> = FACEPLATES.iter().map(|f| f.1).collect();
	choice_dialog(w, "Keypad Options", "Faceplate:", &labels, at, |w, i| {
		let id = FACEPLATES[i].0.to_variant();
		let _ = WidgetExt::activate_action(&w.win, "win.keypad-faceplate", Some(&id));
	});
}

/// File ▸ Settings ▸ Page size Settings...: the page size of new documents.
pub fn page_size_settings(w: &Window) {
	let at = usize::from(w.config.borrow().new_page_size() == PageSize::Computer);
	choice_dialog(
		w,
		"Default Page Size Settings",
		"Create all new documents in:",
		&["Handheld page size", "Computer page size"],
		at,
		|w, i| {
			let size = if i == 1 { PageSize::Computer } else { PageSize::Handheld };
			w.config.borrow_mut().set_new_page_size(size);
		},
	);
}

/// A switch under Advanced with the sentence that says what it does. A new one is one more call of this.
fn switch(w: &Window, list: &gtk::Box, (name, label, says): (&str, &str, &str), on: bool, set: fn(&Window, bool)) {
	let check = gtk::CheckButton::with_label(label);
	check.set_widget_name(name);
	check.set_active(on);
	let says = gtk::Label::builder()
		.label(says)
		.xalign(0.0)
		.wrap(true)
		.width_chars(60)
		.max_width_chars(60)
		.margin_start(28)
		.build();
	check.update_relation(&[gtk::accessible::Relation::DescribedBy(&[says.upcast_ref()])]);
	let weak = w.downgrade();
	check.connect_toggled(move |c| {
		if let Some(w) = weak.upgrade() {
			set(&w, c.is_active());
		}
	});
	list.append(&check);
	list.append(&says);
}

/// Show the dialog.
pub fn show(w: &Window) -> gtk::Window {
	let win = gtk::Window::builder()
		.title("Preferences")
		.transient_for(&w.win)
		.modal(true)
		.default_width(560)
		.build();
	let grid = gtk::Grid::builder()
		.column_spacing(12)
		.row_spacing(8)
		.margin_top(16)
		.margin_bottom(12)
		.margin_start(16)
		.margin_end(16)
		.build();
	let c = w.config.borrow();
	let (start, captures, os, lib) = (
		c.computer_folder(),
		c.capture_folder(),
		c.os_folder(),
		c.library_folder(),
	);
	let format = c.capture_format();
	drop(c);
	folder_row(
		w,
		&grid,
		0,
		"Computer pane start folder:",
		start,
		Config::set_computer_folder,
	);
	folder_row(
		w,
		&grid,
		1,
		"Screen capture folder:",
		captures,
		Config::set_capture_folder,
	);
	folder_row(w, &grid, 2, "OS file folder:", os, Config::set_os_folder);
	// New engines see the new folder's libraries at once.
	folder_row(w, &grid, 3, "Library folder (MyLib):", lib, |c, p| {
		c.set_library_folder(p);
		crate::libraries::refresh();
	});
	let l = gtk::Label::builder()
		.label("Screen capture format:")
		.xalign(1.0)
		.build();
	let labels = Format::ALL.map(Format::label);
	let formats = gtk::DropDown::from_strings(&labels.each_ref().map(String::as_str));
	formats.set_widget_name("capture-format");
	formats.set_selected(Format::ALL.iter().position(|f| *f == format).unwrap_or(0) as u32);
	formats.set_halign(gtk::Align::Start);
	let weak = w.downgrade();
	formats.connect_selected_notify(move |d| {
		if let Some(w) = weak.upgrade() {
			let f = Format::ALL.get(d.selected() as usize);
			w.config.borrow_mut().set_capture_format(*f.unwrap_or(&Format::Png));
		}
	});
	grid.attach(&l, 0, 4, 1, 1);
	grid.attach(&formats, 1, 4, 2, 1);
	let l = gtk::Label::builder()
		.label("Math Templates fields:")
		.xalign(1.0)
		.build();
	let fields = gtk::DropDown::from_strings(&["TI-Nspire boxes", "Faint outlines"]);
	fields.set_widget_name("template-fields");
	fields.set_selected(u32::from(w.config.borrow().faint_template_fields()));
	fields.set_halign(gtk::Align::Start);
	let weak = w.downgrade();
	fields.connect_selected_notify(move |d| {
		if let Some(w) = weak.upgrade() {
			w.config.borrow_mut().set_faint_template_fields(d.selected() == 1);
			super::mathview::set_faint_fields(d.selected() == 1);
		}
	});
	grid.attach(&l, 0, 5, 1, 1);
	grid.attach(&fields, 1, 5, 2, 1);
	let advanced = gtk::Box::new(gtk::Orientation::Vertical, 4);
	advanced.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
	let l = gtk::Label::builder().label("Advanced").xalign(0.0).build();
	l.add_css_class("heading");
	advanced.append(&l);
	let on = w.config.borrow().ti_compatibility();
	switch(
		w,
		&advanced,
		(
			"ti-compatibility",
			"TI compatibility mode",
			"Repeats known errors of the TI-Nspire software, so that answers match a handheld. Some answers are then \
			 wrong.",
		),
		on,
		Window::set_ti_compatibility,
	);
	grid.attach(&advanced, 0, 6, 3, 1);
	let close = gtk::Button::with_label("Close");
	close.set_halign(gtk::Align::End);
	close.connect_clicked(super::dialogs::close_window);
	grid.attach(&close, 2, 7, 1, 1);
	win.set_child(Some(&grid));
	super::dialogs::add_escape(&win);
	win.present();
	win
}
