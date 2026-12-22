//! The Script Editor's Resources panel: the images that a script gets as `_R.IMG`.

use std::path::Path;

use gtk::gio;
use gtk::prelude::*;
use nspire_doc::apps::{App, LuaEdit};
use nspire_doc::image::Image;
use nspire_doc::{Edit, PaneId};

use super::super::editor::DocTab;
use super::super::{dialogs, notes, popup_menu};
use super::imagelist::{self, Listed};
use super::{Act, ScriptEditor, prompt, spawn, weakly};

/// Name and attachment of each image.
type List = Vec<(String, String)>;

/// TI's limits **[TI]**.
const MAX_NAME: usize = 32;
pub(super) const MAX_PIXELS: u32 = 3_145_728;
/// The side of the thumbnail.
const THUMBNAIL: i32 = 150;

const BAD_FILE: &str = "Error encountered reading the image file. Please verify the file integrity and if it meets \
	one of the supported formats.";

const GONE: &str = "The page of this script is no longer in the document.";

/// The panel's widgets.
pub struct Images {
	pub(super) root: gtk::Box,
	/// Shows only the names that hold its text.
	pub search: gtk::SearchEntry,
	/// The names.
	pub list: gtk::ListBox,
	thumbnail: gtk::Picture,
}

fn name_of(row: &gtk::ListBoxRow) -> Option<String> {
	Some(row.child()?.downcast::<gtk::Label>().ok()?.label().into())
}

/// An image file and what a document stores of it.
pub(super) fn load(path: &Path) -> Result<(Image, Vec<u8>), String> {
	let image = notes::load_image(path).map_err(|_| BAD_FILE)?;
	if image.width.saturating_mul(image.height) > MAX_PIXELS {
		return Err(format!("Image size cannot exceed {MAX_PIXELS} pixels."));
	}
	let data = image.to_bmp().map_err(|e| e.to_string())?;
	Ok((image, data))
}

/// The name of the script's image that is stored as `data`.
fn same_image(tab: &DocTab, list: &[(String, String)], data: &[u8]) -> Option<String> {
	let doc = tab.doc.borrow();
	let same = |(_, f): &&(String, String)| doc.file(f).is_some_and(|f| f.data == data);
	list.iter().find(same).map(|(n, _)| n.clone())
}

/// The attachment of an image, and the image if the document has yet to get it: a picture that another page shows is
/// stored once.
fn stored(tab: &DocTab, image: Image, data: &[u8]) -> Result<(String, Option<Image>), String> {
	let doc = tab.doc.borrow();
	let held = doc.files().iter().find(|f| f.name.ends_with(".BMP") && f.data == data);
	if let Some(f) = held {
		return Ok((f.name.clone(), None));
	}
	let name = doc.next_image_name(&image).map_err(|e| e.to_string())?;
	Ok((name, Some(image)))
}

/// Why `name` cannot be the name of a new image beside `others`.
pub(super) fn name_error(name: &str, others: &[(String, String)]) -> Option<&'static str> {
	if name.chars().count() > MAX_NAME {
		Some("An image name must not exceed 32 characters in length.")
	} else if name.is_empty() || !name.chars().all(in_name) {
		Some("The image name may only contain letters, numbers, and underscores.")
	} else if others.iter().any(|(n, _)| n == name) {
		Some("That name already exists. Please choose a different name.")
	} else {
		None
	}
}

fn in_name(c: char) -> bool {
	c.is_ascii_alphanumeric() || c == '_'
}

fn size(image: &Image) -> String {
	format!("{} by {} image", image.width, image.height)
}

impl Images {
	pub(super) fn new() -> Images {
		let search = gtk::SearchEntry::builder()
			.placeholder_text("Search")
			.hexpand(true)
			.build();
		let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		bar.append(&search);
		for (label, tip, action) in [
			(
				"Insert Image...",
				"Insert an image into the current script.",
				"image-add",
			),
			("Remove", "Remove selected images.", "image-remove"),
		] {
			let b = gtk::Button::builder()
				.label(label)
				.tooltip_text(tip)
				.action_name(format!("script.{action}"))
				.build();
			bar.append(&b);
		}
		let list = gtk::ListBox::builder()
			.selection_mode(gtk::SelectionMode::Multiple)
			.activate_on_single_click(false)
			.build();
		list.update_property(&[gtk::accessible::Property::Label("Image Name")]);
		let thumbnail = gtk::Picture::builder()
			.content_fit(gtk::ContentFit::ScaleDown)
			.width_request(THUMBNAIL)
			.height_request(THUMBNAIL)
			.build();
		let body = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		body.append(&gtk::ScrolledWindow::builder().child(&list).hexpand(true).build());
		body.append(&thumbnail);
		body.set_vexpand(true);
		let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
		root.append(&bar);
		root.append(&body);
		for (side, n) in [("top", 6), ("bottom", 6), ("start", 6), ("end", 6)] {
			root.set_property(&format!("margin-{side}"), n);
		}
		let wanted = search.clone();
		list.set_filter_func(move |row| name_of(row).is_some_and(|n| n.contains(wanted.text().as_str())));
		let shown = list.clone();
		search.connect_search_changed(move |_| shown.invalidate_filter());
		Images {
			root,
			search,
			list,
			thumbnail,
		}
	}

	/// The names selected and shown.
	pub(super) fn selected(&self) -> Vec<String> {
		let rows = self.list.selected_rows();
		rows.iter()
			.filter(|r| r.is_child_visible())
			.filter_map(name_of)
			.collect()
	}

	fn select(&self, name: &str) {
		self.list.unselect_all();
		let row = (0..)
			.map_while(|i| self.list.row_at_index(i))
			.find(|r| name_of(r).as_deref() == Some(name));
		self.list.select_row(row.as_ref());
	}
}

pub(super) fn connect(ed: &ScriptEditor) {
	let chosen = weakly(ed, |e| {
		e.show_thumbnail();
		e.refresh();
	});
	ed.images.list.connect_selected_rows_changed(move |_| chosen());
	let menu = gio::Menu::new();
	for (label, action) in [
		("Rename", "image-rename"),
		("Copy Name", "image-copy-name"),
		("Preview", "image-preview"),
		("Remove", "image-remove"),
	] {
		menu.append(Some(label), Some(&format!("script.{action}")));
	}
	let click = gtk::GestureClick::builder().button(3).build();
	let list = ed.images.list.downgrade();
	click.connect_pressed(move |_, _, x, y| {
		let Some(list) = list.upgrade() else { return };
		let Some(row) = list.row_at_y(y as i32) else { return };
		if !row.is_selected() {
			list.unselect_all();
			list.select_row(Some(&row));
		}
		popup_menu(list.upcast_ref(), &menu, x, y);
	});
	ed.images.list.add_controller(click);
	// The document may have changed since: Undo, another window.
	let back = weakly(ed, ScriptEditor::show_images);
	ed.win.connect_is_active_notify(move |_| back());
	ed.show_images();
}

impl ScriptEditor {
	/// The script's page and its images: name and attachment.
	fn images_now(&self) -> Option<(DocTab, PaneId, List)> {
		let tab = self.tab.upgrade()?;
		let pane = self.locate(&tab)?;
		let list = match tab.doc.borrow().pane(pane).ok()?.app() {
			Ok(App::Lua(s)) => s.resources,
			_ => return None,
		};
		Some((tab, pane, list))
	}

	fn show_images(&self) {
		let mut names: Vec<String> = (self.images_now().into_iter())
			.flat_map(|(.., list)| list)
			.map(|(name, _)| name)
			.collect();
		names.sort();
		let list = &self.images.list;
		let old: Vec<String> = (0..)
			.map_while(|i| list.row_at_index(i))
			.filter_map(|r| name_of(&r))
			.collect();
		if old == names {
			return;
		}
		list.remove_all();
		for n in &names {
			list.append(&gtk::Label::builder().label(n).xalign(0.0).build());
		}
	}

	fn image(&self, name: &str) -> Option<Image> {
		let (tab, _, list) = self.images_now()?;
		let (_, file) = list.into_iter().find(|(n, _)| n == name)?;
		let doc = tab.doc.borrow();
		Image::from_bmp(&doc.file(&file)?.data).ok()
	}

	fn show_thumbnail(&self) {
		let image = match &self.images.selected()[..] {
			[one] => self.image(one),
			_ => None,
		};
		let picture = &self.images.thumbnail;
		picture.set_paintable(image.as_ref().map(notes::texture).as_ref());
		let about = image.as_ref().map(size);
		picture.set_tooltip_text(about.as_deref());
		picture.set_alternative_text(about.as_deref());
	}

	fn set_images(&self, label: &str, tab: &DocTab, pane: PaneId, list: List, new: Vec<Image>) -> bool {
		let mut edits: Vec<Edit> = new.into_iter().map(|image| Edit::AddImage { image }).collect();
		edits.push(Edit::Lua {
			pane,
			edit: LuaEdit::SetImages(list),
		});
		let ok = tab.transaction(label, edits, None, true);
		self.show_images();
		ok
	}

	/// Asks for a name until one fits.
	async fn image_name(&self, title: &str, mut name: String) -> Option<String> {
		loop {
			let old = name.clone();
			name = prompt(&self.win, title, "Image Name", &name).await?.trim().to_owned();
			let (.., list) = self.images_now()?;
			match name_error(&name, &list) {
				_ if name == old && list.iter().any(|(n, _)| *n == old) => return None,
				Some(error) => dialogs::error(&self.win, error).await,
				None => return Some(name),
			}
		}
	}

	async fn add_image(&self) {
		let Some(path) = notes::choose_image(&self.win, &["png", "jpg", "jpeg", "bmp", "csv"]).await else {
			return;
		};
		if let Err(message) = self.add_image_file(&path).await {
			dialogs::error(&self.win, &message).await;
		}
	}

	/// Puts an image file (PNG, JPEG, BMP) among the script's images, under a name that the user gives, or the images
	/// of a list (CSV).
	///
	/// # Errors
	/// A message when the file is no image, is too large, or is there already, or when a row of the list is wrong.
	pub async fn add_image_file(&self, path: &Path) -> Result<(), String> {
		if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
			return self.add_image_list(path).await;
		}
		let file = path.to_owned();
		let loaded = gio::spawn_blocking(move || load(&file)).await;
		let (image, data) = loaded.map_err(|_| BAD_FILE)??;
		{
			let (tab, _, list) = self.images_now().ok_or(GONE)?;
			if let Some(name) = same_image(&tab, &list, &data) {
				self.images.select(&name);
				return Err(format!("Image already exists as \"{name}\""));
			}
		}
		let stem = path.file_stem().unwrap_or_default().to_string_lossy();
		let stem = stem.chars().filter(|c| in_name(*c)).take(MAX_NAME).collect();
		let Some(name) = self.image_name("Insert Image", stem).await else {
			return Ok(());
		};
		let (tab, pane, mut list) = self.images_now().ok_or(GONE)?;
		let (file, new) = stored(&tab, image, &data)?;
		list.push((name.clone(), file));
		if self.set_images("Insert Image", &tab, pane, list, new.into_iter().collect()) {
			self.images.select(&name);
		}
		Ok(())
	}

	/// All images of a list in one undo step. What the script has already is left out **[TI]**.
	async fn add_image_list(&self, path: &Path) -> Result<(), String> {
		let (.., held) = self.images_now().ok_or(GONE)?;
		let path = path.to_owned();
		let read = gio::spawn_blocking(move || imagelist::read(&path, &held)).await;
		let (images, mut skipped) = read.map_err(|_| BAD_FILE)??;
		let (tab, pane, mut list) = self.images_now().ok_or(GONE)?;
		let (mut new, mut first) = (Vec::new(), None);
		let mut added: Vec<(String, Vec<u8>)> = Vec::new();
		for Listed { name, image, data } in images {
			let twin = added.iter().find(|(_, d)| *d == data).map(|(n, _)| n.clone());
			if let Some(twin) = twin.or_else(|| same_image(&tab, &list, &data)) {
				skipped.push(format!("\"{name}\": Image already exists as \"{twin}\""));
				continue;
			}
			let (file, image) = stored(&tab, image, &data)?;
			new.extend(image);
			first.get_or_insert_with(|| name.clone());
			list.push((name.clone(), file));
			added.push((name, data));
		}
		if let Some(first) = first
			&& self.set_images("Insert Images", &tab, pane, list, new)
		{
			self.images.select(&first);
		}
		if !skipped.is_empty() {
			let text = format!("These images were left out:\n{}", imagelist::lines(&skipped));
			dialogs::info(&self.win, &text).await;
		}
		Ok(())
	}

	async fn rename_image(&self) {
		let [old] = &self.images.selected()[..] else { return };
		let Some(name) = self.image_name("Rename Image", old.clone()).await else {
			return;
		};
		let Some((tab, pane, mut list)) = self.images_now() else {
			return;
		};
		for (n, _) in list.iter_mut().filter(|(n, _)| n == old) {
			n.clone_from(&name);
		}
		if self.set_images("Rename Image", &tab, pane, list, Vec::new()) {
			self.images.select(&name);
		}
	}

	fn remove_images(&self) {
		let gone = self.images.selected();
		if let Some((tab, pane, mut list)) = self.images_now() {
			list.retain(|(n, _)| !gone.contains(n));
			self.set_images("Remove Image", &tab, pane, list, Vec::new());
		}
	}

	fn preview_image(&self) {
		let [name] = &self.images.selected()[..] else { return };
		let Some(image) = self.image(name) else { return };
		let picture = gtk::Picture::for_paintable(&notes::texture(&image));
		picture.set_content_fit(gtk::ContentFit::ScaleDown);
		picture.set_alternative_text(Some(name));
		let win = gtk::Window::builder()
			.transient_for(&self.win)
			.modal(true)
			.title(size(&image))
			.child(&picture)
			.build();
		dialogs::add_escape(&win);
		win.present();
	}
}

/// The panel's actions.
pub(super) const ACTIONS: &[(&str, Act)] = &[
	("image-add", |e| spawn(e, |e| async move { e.add_image().await })),
	("image-rename", |e| spawn(e, |e| async move { e.rename_image().await })),
	("image-copy-name", |e| {
		if let [name] = &e.images.selected()[..] {
			e.win.clipboard().set_text(name);
		}
	}),
	("image-preview", |e| e.preview_image()),
	("image-remove", |e| e.remove_images()),
];

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn image_names_as_ti_takes_them() {
		let others = [("cat".to_owned(), "A.BMP".to_owned())];
		for (name, ok) in [
			("dog_2", true),
			("cat", false),
			("", false),
			("a b", false),
			("é", false),
			(&"x".repeat(32), true),
			(&"x".repeat(33), false),
		] {
			assert_eq!(name_error(name, &others).is_none(), ok, "{name}");
		}
	}
}
