//! File ▸ Settings ▸ Preferences...: the folders TI keeps under `Documents\TI-Nspire CX` (start folder,
//! screen captures, OS files) and the capture image format. Changes apply at once.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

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
	let (start, captures, os) = (c.computer_folder(), c.capture_folder(), c.os_folder());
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
	let l = gtk::Label::builder()
		.label("Screen capture format:")
		.xalign(1.0)
		.build();
	let formats = gtk::DropDown::from_strings(&["PNG (*.png)", "JPEG (*.jpg)"]);
	formats.set_selected(u32::from(format == Format::Jpeg));
	formats.set_halign(gtk::Align::Start);
	let weak = w.downgrade();
	formats.connect_selected_notify(move |d| {
		if let Some(w) = weak.upgrade() {
			let f = if d.selected() == 1 { Format::Jpeg } else { Format::Png };
			w.config.borrow_mut().set_capture_format(f);
		}
	});
	grid.attach(&l, 0, 3, 1, 1);
	grid.attach(&formats, 1, 3, 2, 1);
	let close = gtk::Button::with_label("Close");
	close.set_halign(gtk::Align::End);
	let wc = win.clone();
	close.connect_clicked(move |_| wc.close());
	grid.attach(&close, 2, 4, 1, 1);
	win.set_child(Some(&grid));
	win.present();
	win
}
