//! Settings kept between runs, in `$XDG_CONFIG_HOME/nspire-desktop/settings.ini` (GLib key file).

use std::path::{Path, PathBuf};

use gtk::glib;
use nspire_doc::PageSize;

use crate::model::capture::Format;

const GROUP: &str = "nspire-desktop";
/// Document Settings ▸ Make Default, by the names a document stores them under.
const DOCUMENT_GROUP: &str = "document-settings";
/// Recent Documents keeps this many entries, as TI does.
pub const RECENT_MAX: usize = 10;

/// The settings.
#[derive(Debug)]
pub struct Config {
	file: glib::KeyFile,
	path: PathBuf,
}

fn python_text_key(handheld: bool) -> &'static str {
	if handheld {
		"python-text-handheld"
	} else {
		"python-text-computer"
	}
}

fn special(dir: glib::UserDirectory) -> PathBuf {
	glib::user_special_dir(dir).unwrap_or_else(glib::home_dir)
}

impl Config {
	/// Load the settings (defaults when the file is missing or unreadable).
	pub fn load() -> Config {
		let path = glib::user_config_dir().join("nspire-desktop").join("settings.ini");
		let file = glib::KeyFile::new();
		let _ = file.load_from_file(&path, glib::KeyFileFlags::NONE);
		Config { file, path }
	}

	/// Write the settings; failures are reported on stderr only (nothing depends on them).
	pub fn save(&self) {
		let res = self
			.path
			.parent()
			.map_or(Ok(()), std::fs::create_dir_all)
			.map_err(|e| e.to_string())
			.and_then(|()| self.file.save_to_file(&self.path).map_err(|e| e.to_string()));
		if let Err(e) = res {
			eprintln!("nspire-desktop: cannot save {}: {e}", self.path.display());
		}
	}

	fn string(&self, key: &str) -> Option<String> {
		self.file.string(GROUP, key).ok().map(Into::into)
	}

	fn folder(&self, key: &str, default: glib::UserDirectory) -> PathBuf {
		self.string(key)
			.map(PathBuf::from)
			.filter(|p| p.is_dir())
			.unwrap_or_else(|| special(default))
	}

	fn set_folder(&mut self, key: &str, p: &Path) {
		self.file.set_string(GROUP, key, &p.to_string_lossy());
		self.save();
	}

	fn int(&self, key: &str, default: i32) -> i32 {
		self.file.integer(GROUP, key).unwrap_or(default)
	}

	/// `View > Filter by`: show TI-Nspire content only.
	pub fn ti_only(&self) -> bool {
		self.file.boolean(GROUP, "ti-content-only").unwrap_or(false)
	}

	/// Set the content filter.
	pub fn set_ti_only(&mut self, on: bool) {
		self.file.set_boolean(GROUP, "ti-content-only", on);
		self.save();
	}

	/// The Keypad tab's faceplate: `dark` (TI's default), `light` or `outline`.
	pub fn keypad_faceplate(&self) -> String {
		self.string("keypad-faceplate").unwrap_or_else(|| "dark".to_owned())
	}

	/// Set the keypad's faceplate.
	pub fn set_keypad_faceplate(&mut self, id: &str) {
		self.file.set_string(GROUP, "keypad-faceplate", id);
		self.save();
	}

	/// Preferences ▸ Math Templates fields: `true` draws them as faint outlines the size of a glyph, `false`
	/// (the default) as TI's heavy boxes.
	pub fn faint_template_fields(&self) -> bool {
		self.file.boolean(GROUP, "faint-template-fields").unwrap_or(false)
	}

	/// Set the look of the Math Templates fields.
	pub fn set_faint_template_fields(&mut self, on: bool) {
		self.file.set_boolean(GROUP, "faint-template-fields", on);
		self.save();
	}

	/// Preferences ▸ TI compatibility mode: repeat known errors of TI's software. Off by default.
	pub fn ti_compatibility(&self) -> bool {
		self.file.boolean(GROUP, "ti-compatibility").unwrap_or(false)
	}

	/// Set the TI compatibility mode.
	pub fn set_ti_compatibility(&mut self, on: bool) {
		self.file.set_boolean(GROUP, "ti-compatibility", on);
		self.save();
	}

	/// View ▸ Zoom in percent; `None` is Fit, TI's default.
	pub fn zoom(&self) -> Option<u32> {
		self.string("zoom").and_then(|z| z.parse().ok())
	}

	/// The text size of Python pages in the Handheld or the Computer view: one of `python::TEXT_SIZES`.
	pub fn python_text_size(&self, handheld: bool) -> i32 {
		let size = self.int(python_text_key(handheld), 11);
		if (7..=12).contains(&size) { size } else { 11 }
	}

	/// Set it.
	pub fn set_python_text_size(&mut self, handheld: bool, size: i32) {
		self.file.set_integer(GROUP, python_text_key(handheld), size);
		self.save();
	}

	/// Set the zoom (`None`: Fit).
	pub fn set_zoom(&mut self, percent: Option<u32>) {
		let v = percent.map_or_else(|| "fit".to_owned(), |p| p.to_string());
		self.file.set_string(GROUP, "zoom", &v);
		self.save();
	}

	/// Preview Settings: the preview documents open in; `None` is TI's Document Default Setting (the preview of
	/// the document's page size).
	pub fn open_preview(&self) -> Option<PageSize> {
		match self.string("open-preview").as_deref() {
			Some("handheld") => Some(PageSize::Handheld),
			Some("computer") => Some(PageSize::Computer),
			_ => None,
		}
	}

	/// Set the preview documents open in.
	pub fn set_open_preview(&mut self, preview: Option<PageSize>) {
		let v = match preview {
			Some(PageSize::Handheld) => "handheld",
			Some(PageSize::Computer) => "computer",
			None => "default",
		};
		self.file.set_string(GROUP, "open-preview", v);
		self.save();
	}

	/// Page size Settings: the page size of new documents (Handheld by default).
	pub fn new_page_size(&self) -> PageSize {
		match self.string("new-page-size").as_deref() {
			Some("computer") => PageSize::Computer,
			_ => PageSize::Handheld,
		}
	}

	/// Set the page size of new documents.
	pub fn set_new_page_size(&mut self, size: PageSize) {
		let v = if size == PageSize::Computer {
			"computer"
		} else {
			"handheld"
		};
		self.file.set_string(GROUP, "new-page-size", v);
		self.save();
	}

	/// The setting `name` of new documents, once Make Default stored it.
	pub fn document_setting(&self, name: &str) -> Option<u8> {
		self.file.string(DOCUMENT_GROUP, name).ok()?.parse().ok()
	}

	/// Document Settings ▸ Make Default: the settings of new documents.
	pub fn set_document_settings(&mut self, settings: &[(&str, u8)]) {
		for (name, value) in settings {
			self.file.set_string(DOCUMENT_GROUP, name, &value.to_string());
		}
		self.save();
	}

	/// Folder the Computer pane starts in (XDG Documents by default).
	pub fn computer_folder(&self) -> PathBuf {
		self.folder("computer-folder", glib::UserDirectory::Documents)
	}

	/// Set the Computer pane's start folder.
	pub fn set_computer_folder(&mut self, p: &Path) {
		self.set_folder("computer-folder", p);
	}

	/// Where screen captures are saved (XDG Pictures by default).
	pub fn capture_folder(&self) -> PathBuf {
		self.folder("capture-folder", glib::UserDirectory::Pictures)
	}

	/// Set the capture folder.
	pub fn set_capture_folder(&mut self, p: &Path) {
		self.set_folder("capture-folder", p);
	}

	/// Format of saved captures (PNG by default).
	pub fn capture_format(&self) -> Format {
		Format::from_setting(&self.string("capture-format").unwrap_or_default())
	}

	/// Set the capture format.
	pub fn set_capture_format(&mut self, f: Format) {
		self.file.set_string(GROUP, "capture-format", f.setting());
		self.save();
	}

	/// Where Install OS looks for OS images (XDG Downloads by default).
	pub fn os_folder(&self) -> PathBuf {
		self.folder("os-folder", glib::UserDirectory::Downloads)
	}

	/// Set the OS image folder.
	pub fn set_os_folder(&mut self, p: &Path) {
		self.set_folder("os-folder", p);
	}

	/// The library folder (MyLib): `TI-Nspire/MyLib` in the documents folder by default, where TI's software
	/// keeps it; a folder that no longer exists falls back to that.
	pub fn library_folder(&self) -> PathBuf {
		self.string("library-folder")
			.map(PathBuf::from)
			.filter(|p| p.is_dir())
			.unwrap_or_else(|| special(glib::UserDirectory::Documents).join("TI-Nspire").join("MyLib"))
	}

	/// Set the library folder.
	pub fn set_library_folder(&mut self, p: &Path) {
		self.set_folder("library-folder", p);
	}

	/// Where Open Document starts: the last folder a document was opened from, else the Computer pane's folder.
	pub fn open_folder(&self) -> PathBuf {
		self.string("open-folder")
			.map(PathBuf::from)
			.filter(|p| p.is_dir())
			.unwrap_or_else(|| self.computer_folder())
	}

	/// Remember where a document was opened from.
	pub fn set_open_folder(&mut self, p: &Path) {
		self.set_folder("open-folder", p);
	}

	/// Recent Documents, newest first.
	pub fn recent(&self) -> Vec<PathBuf> {
		(0..RECENT_MAX)
			.filter_map(|i| self.string(&format!("recent-{i}")).map(PathBuf::from))
			.collect()
	}

	/// Put a document at the top of Recent Documents.
	pub fn add_recent(&mut self, p: &Path) {
		let mut list = self.recent();
		list.retain(|q| q != p);
		list.insert(0, p.to_owned());
		list.truncate(RECENT_MAX);
		for i in 0..RECENT_MAX {
			let key = format!("recent-{i}");
			match list.get(i) {
				Some(p) => self.file.set_string(GROUP, &key, &p.to_string_lossy()),
				None => {
					let _ = self.file.remove_key(GROUP, &key);
				}
			}
		}
		self.save();
	}

	/// The Script Editor's View settings; empty before the first change.
	pub fn script_editor(&self) -> Vec<i32> {
		self.file.integer_list(GROUP, "script-editor").unwrap_or_default()
	}

	/// Remember the Script Editor's View settings.
	pub fn set_script_editor(&mut self, settings: &[i32]) {
		let list: String = settings.iter().map(|n| format!("{n};")).collect();
		self.file.set_string(GROUP, "script-editor", &list);
		self.save();
	}

	/// Window size (TI's first-launch client size by default).
	pub fn window_size(&self) -> (i32, i32) {
		(self.int("width", 1006), self.int("height", 704))
	}

	/// Sidebar width (TI's 300 px by default).
	pub fn sidebar_width(&self) -> i32 {
		self.int("sidebar-width", 300)
	}

	/// Remember the window layout.
	pub fn set_layout(&mut self, width: i32, height: i32, sidebar: i32) {
		self.file.set_integer(GROUP, "width", width);
		self.file.set_integer(GROUP, "height", height);
		self.file.set_integer(GROUP, "sidebar-width", sidebar);
		self.save();
	}
}
