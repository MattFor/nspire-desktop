//! Insert ▸ Widget (TI 6.3, ui-reference 12.28): TI's `Widgets` list names the documents in the MyWidgets
//! folder; Add puts page 1 of the chosen one after the current page, as TI does.

use std::path::PathBuf;

use gtk::glib;
use gtk::prelude::*;
use nspire_doc::{Document, PageId};

use super::dialogs;
use super::editor::DocTab;
use crate::model::errors;

/// The most widgets listed and the largest widget document read: far above a real MyWidgets folder.
const MAX_WIDGETS: usize = 1000;
const MAX_BYTES: u64 = 64 << 20;

/// The MyWidgets folder: beside the library folder (MyLib), as in TI's own document folder.
pub fn folder() -> PathBuf {
	crate::libraries::folder().with_file_name("MyWidgets")
}

/// The widgets: each `.tns` document in the folder by name, sorted as TI lists them.
pub fn list() -> Vec<(String, PathBuf)> {
	let Ok(dir) = std::fs::read_dir(folder()) else {
		return Vec::new();
	};
	let mut out: Vec<(String, PathBuf)> = dir
		.flatten()
		.map(|e| e.path())
		.filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("tns")))
		.filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
		.take(MAX_WIDGETS)
		.collect();
	out.sort_by_key(|(n, _)| n.to_lowercase());
	out
}

/// Page 1 of the widget document at `path` pasted after the current page.
pub fn add(tab: &DocTab, path: &std::path::Path) -> Result<(), String> {
	let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
	if size > MAX_BYTES {
		return Err(format!("{} is too large for a widget.", path.display()));
	}
	let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
	let doc = Document::open(&bytes).map_err(|e| errors::document(&e))?;
	let clip = doc
		.copy_page(PageId { problem: 0, page: 0 })
		.map_err(|e| e.to_string())?;
	tab.paste_page(clip);
	Ok(())
}

/// The `Widgets` dialog: the list, Add and Cancel. The first widget is chosen at the start.
pub async fn insert_widget(tab: DocTab) {
	if tab.is_read_only() {
		return;
	}
	let Some(parent) = tab.window().map(|w| w.win.clone()) else {
		return;
	};
	let widgets = list();
	let chosen = {
		let (tx, rx) = async_channel::bounded::<Option<usize>>(1);
		let win = gtk::Window::builder()
			.title("Widgets")
			.transient_for(&parent)
			.modal(true)
			.default_width(280)
			.default_height(320)
			.build();
		let rows = gtk::ListBox::new();
		rows.add_css_class("widget-list");
		rows.update_property(&[gtk::accessible::Property::Label("Widgets")]);
		for (name, _) in &widgets {
			let l = gtk::Label::new(Some(name));
			l.set_xalign(0.0);
			l.set_margin_top(4);
			l.set_margin_bottom(4);
			l.set_margin_start(6);
			rows.append(&l);
		}
		let none = gtk::Label::builder()
			.label(format!(
				"Put documents in this folder to list them here:\n{}",
				folder().display()
			))
			.wrap(true)
			.wrap_mode(gtk::pango::WrapMode::WordChar)
			.selectable(true)
			.xalign(0.0)
			.yalign(0.0)
			.margin_top(6)
			.margin_start(6)
			.margin_end(6)
			.build();
		rows.set_placeholder(Some(&none));
		rows.select_row(rows.row_at_index(0).as_ref());
		let add = gtk::Button::with_label("Add");
		add.set_sensitive(!widgets.is_empty());
		let cancel = gtk::Button::with_label("Cancel");
		let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		bar.set_halign(gtk::Align::End);
		bar.append(&add);
		bar.append(&cancel);
		let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
		body.set_margin_top(12);
		body.set_margin_bottom(12);
		body.set_margin_start(12);
		body.set_margin_end(12);
		body.append(&gtk::ScrolledWindow::builder().child(&rows).vexpand(true).build());
		body.append(&bar);
		win.set_child(Some(&body));
		win.set_default_widget(Some(&add));
		let (t, r) = (tx.clone(), rows.downgrade());
		add.connect_clicked(move |b| {
			let i = r.upgrade().and_then(|r| r.selected_row()).map(|row| row.index());
			let _ = t.try_send(i.and_then(|i| usize::try_from(i).ok()));
			dialogs::close_window(b);
		});
		let t = tx.clone();
		rows.connect_row_activated(move |rows, row| {
			let _ = t.try_send(usize::try_from(row.index()).ok());
			dialogs::close_window(rows);
		});
		let t = tx.clone();
		cancel.connect_clicked(move |b| {
			let _ = t.try_send(None);
			dialogs::close_window(b);
		});
		win.connect_close_request(move |_| {
			let _ = tx.try_send(None);
			glib::Propagation::Proceed
		});
		dialogs::add_escape(&win);
		win.present();
		rows.grab_focus();
		rx.recv().await.ok().flatten()
	};
	let Some((_, path)) = chosen.and_then(|i| widgets.get(i)) else {
		return;
	};
	if let Err(e) = add(&tab, path) {
		dialogs::error(&parent, &e).await;
	}
}
