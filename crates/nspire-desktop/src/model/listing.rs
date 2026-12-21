//! Rows of the Content Explorer lists: what a row is, its icon, TI's sort orders and the content filter.

use std::cmp::Ordering;

/// OS image extensions, every model (ui-reference 5.3; `.tlo` is the Lab Cradle).
pub const OS_EXTENSIONS: &[&str] = &["tno", "tnc", "tco", "tcc", "tmo", "tmc", "tco2", "tcc2", "tct2", "tlo"];

/// What a row stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
	/// A folder.
	Folder,
	/// A `.tns` document.
	Document,
	/// A handheld OS image.
	OsImage,
	/// Any other file.
	File,
	/// A connected handheld (top level of the handheld pane).
	Handheld,
}

/// One row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
	/// Name as shown (file name, or the handheld's label).
	pub name: String,
	/// Kind.
	pub kind: Kind,
	/// Size in bytes; folders and handhelds have none.
	pub size: Option<u64>,
	/// Last change, where the handheld reports one.
	pub modified: Option<std::time::SystemTime>,
}

impl Entry {
	/// A file or folder row, its kind taken from the name.
	pub fn file(name: &str, is_dir: bool, size: u64) -> Entry {
		let kind = if is_dir { Kind::Folder } else { kind_of(name) };
		Entry {
			name: name.to_owned(),
			kind,
			size: (!is_dir).then_some(size),
			modified: None,
		}
	}

	/// A folder or handheld: something that can be entered.
	pub fn is_container(&self) -> bool {
		matches!(self.kind, Kind::Folder | Kind::Handheld)
	}
}

/// Lower-case extension without the dot.
pub fn extension(name: &str) -> Option<String> {
	let (stem, ext) = name.rsplit_once('.')?;
	(!stem.is_empty() && !ext.is_empty()).then(|| ext.to_ascii_lowercase())
}

/// Kind of a file by its name.
pub fn kind_of(name: &str) -> Kind {
	match extension(name).as_deref() {
		Some("tns") => Kind::Document,
		Some(e) if OS_EXTENSIONS.contains(&e) => Kind::OsImage,
		_ => Kind::File,
	}
}

/// Whether a file is TI-Nspire content for `Show TI-Nspire™ content only`: documents, lesson bundles and OS
/// images. TI's exact set was not verified (ui-reference 2.2).
pub fn is_ti_content(name: &str) -> bool {
	matches!(kind_of(name), Kind::Document | Kind::OsImage) || extension(name).as_deref() == Some("tilb")
}

/// Whether a row shows under the filter (folders and handhelds always do).
pub fn visible(e: &Entry, ti_only: bool) -> bool {
	!ti_only || e.is_container() || is_ti_content(&e.name)
}

/// Sort column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
	/// Name.
	Name,
	/// Size.
	Size,
	/// Type (Save to Handheld).
	Type,
	/// Date Modified (Save to Handheld).
	Modified,
}

/// The Type column of TI's handheld file table: `Folder` or `File` (`PXFile.getTypeString`); none for a handheld.
pub fn type_text(e: &Entry) -> &'static str {
	match e.kind {
		Kind::Folder => "Folder",
		Kind::Handheld => "",
		_ => "File",
	}
}

/// TI's ascending order: folders and files mixed, names ignoring case (then by case so the order is total),
/// sizes with folders (no size) first, equal sizes by name.
pub fn compare(a: &Entry, b: &Entry, column: Column) -> Ordering {
	let by_name = || {
		a.name
			.to_lowercase()
			.cmp(&b.name.to_lowercase())
			.then_with(|| a.name.cmp(&b.name))
	};
	match column {
		Column::Name => by_name(),
		Column::Size => a.size.cmp(&b.size).then_with(by_name),
		Column::Type => type_text(a).cmp(type_text(b)).then_with(by_name),
		Column::Modified => a.modified.cmp(&b.modified).then_with(by_name),
	}
}

/// Icon of a row, from the app's own set.
pub fn icon_name(kind: Kind) -> &'static str {
	match kind {
		Kind::Folder => "nspire-folder-symbolic",
		Kind::Document => "nspire-document-symbolic",
		Kind::OsImage => "nspire-os-image-symbolic",
		Kind::File => "nspire-file-symbolic",
		Kind::Handheld => "nspire-handheld-symbolic",
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn e(name: &str, dir: bool, size: u64) -> Entry {
		Entry::file(name, dir, size)
	}

	#[test]
	fn kinds() {
		assert_eq!(kind_of("Getting Started.tns"), Kind::Document);
		assert_eq!(kind_of("A.TNS"), Kind::Document);
		assert_eq!(kind_of("TI-Nspire.tcc2"), Kind::OsImage);
		assert_eq!(kind_of("os.tct2"), Kind::OsImage);
		assert_eq!(kind_of("notes.txt"), Kind::File);
		assert_eq!(kind_of(".tns"), Kind::File);
		assert_eq!(kind_of("tns"), Kind::File);
		assert_eq!(kind_of("x."), Kind::File);
		assert_eq!(e("d", true, 4096).kind, Kind::Folder);
		assert_eq!(e("d", true, 4096).size, None);
		assert_eq!(e("f.tns", false, 7).size, Some(7));
	}

	#[test]
	fn filter_keeps_ti_content_and_folders() {
		let rows = [
			e("a.tns", false, 1),
			e("b.tcc2", false, 1),
			e("c.tilb", false, 1),
			e("d.png", false, 1),
			e("folder", true, 0),
		];
		let shown: Vec<&str> = rows
			.iter()
			.filter(|r| visible(r, true))
			.map(|r| r.name.as_str())
			.collect();
		assert_eq!(shown, ["a.tns", "b.tcc2", "c.tilb", "folder"]);
		assert!(rows.iter().all(|r| visible(r, false)));
		let hh = Entry {
			name: "CX II".into(),
			kind: Kind::Handheld,
			size: None,
			modified: None,
		};
		assert!(visible(&hh, true));
		assert_eq!(
			[
				type_text(&hh),
				type_text(&e("a", true, 0)),
				type_text(&e("a.tns", false, 1))
			],
			["", "Folder", "File"]
		);
	}

	#[test]
	fn sorting_matches_ti() {
		let mut rows = [
			e("Getting Started.tns", false, 105_543),
			e("examples", true, 0),
			e("Getting Started Python.tns", false, 329_000),
			e("apple", true, 0),
			e("Zeta.tns", false, 10),
		];
		rows.sort_by(|a, b| compare(a, b, Column::Name));
		let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
		assert_eq!(
			names,
			[
				"apple",
				"examples",
				"Getting Started Python.tns",
				"Getting Started.tns",
				"Zeta.tns"
			]
		);
		rows.sort_by(|a, b| compare(a, b, Column::Size));
		let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
		assert_eq!(
			names,
			[
				"apple",
				"examples",
				"Zeta.tns",
				"Getting Started.tns",
				"Getting Started Python.tns"
			]
		);
		// Descending is the reverse (GTK flips the sorter), as in TI's Size ▼ screenshot.
		rows.sort_by(|a, b| compare(b, a, Column::Size));
		assert_eq!(rows[0].name, "Getting Started Python.tns");
	}

	#[test]
	fn name_order_is_total() {
		let a = e("a.tns", false, 1);
		let b = e("A.tns", false, 1);
		assert_ne!(compare(&a, &b, Column::Name), Ordering::Equal);
		assert_eq!(compare(&a, &b, Column::Name), compare(&b, &a, Column::Name).reverse());
	}
}
