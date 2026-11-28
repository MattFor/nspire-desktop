//! Names: `Copy of …` for same-folder pastes, `Folder` for New Folder, rename validation and handheld paths.

use nspire_link::path::{FORBIDDEN, MAX_PATH};

/// TI's message for a name clash on rename or new folder.
pub const NAME_EXISTS: &str = "A document or folder with the same name already exists.\nPlease modify the name.";
/// TI's message for characters the target refuses.
pub const BAD_CHARS: &str = "The file or folder cannot be renamed because the name contains unsupported characters.";
/// TI's message for a handheld path over the limit.
pub const PATH_TOO_LONG: &str = "The file or folder cannot be renamed because the file path is too long.";

/// The name a paste into the same folder gets: `Copy of <name>`, then `Copy (2) of <name>`, … (TI's
/// `DuplicateFileName` strings).
pub fn copy_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
	let first = format!("Copy of {name}");
	if !taken(&first) {
		return first;
	}
	(2u32..)
		.map(|n| format!("Copy ({n}) of {name}"))
		.find(|c| !taken(c))
		.unwrap_or(first)
}

/// The name New Folder creates: `Folder`, then `Folder1`, `Folder2`, … (TI appends a number; its exact
/// pattern was not observed).
pub fn new_folder_name(taken: impl Fn(&str) -> bool) -> String {
	if !taken("Folder") {
		return "Folder".to_owned();
	}
	(1u32..)
		.map(|n| format!("Folder{n}"))
		.find(|c| !taken(c))
		.unwrap_or_else(|| "Folder".to_owned())
}

/// Check a new name typed for a rename or a new folder. `Ok(None)`: nothing to do (empty or unchanged).
pub fn check_rename(
	old: &str,
	new: &str,
	on_handheld: bool,
	dir: &str,
	taken: impl Fn(&str) -> bool,
) -> Result<Option<String>, &'static str> {
	let mut new = new.trim().to_owned();
	if new.is_empty() || new == old {
		return Ok(None);
	}
	if new == "." || new == ".." || new.contains('/') || new.contains('\0') {
		return Err(BAD_CHARS);
	}
	if on_handheld {
		if new.chars().any(|c| FORBIDDEN.contains(&c) || c.is_control()) {
			return Err(BAD_CHARS);
		}
		// Handhelds store only documents: a renamed document keeps its extension.
		if super::listing::extension(old).as_deref() == Some("tns") && super::listing::extension(&new).is_none() {
			new.push_str(".tns");
		}
		if join(dir, &new).len() > MAX_PATH {
			return Err(PATH_TOO_LONG);
		}
	}
	if new == old {
		return Ok(None);
	}
	if taken(&new) && !new.eq_ignore_ascii_case(old) {
		return Err(NAME_EXISTS);
	}
	Ok(Some(new))
}

/// A handheld path below `dir`.
pub fn join(dir: &str, name: &str) -> String {
	if dir == "/" {
		format!("/{name}")
	} else {
		format!("{dir}/{name}")
	}
}

/// The folder of a handheld path (`None` for `/`).
pub fn parent(path: &str) -> Option<&str> {
	if path == "/" {
		return None;
	}
	match path.rfind('/') {
		Some(0) => Some("/"),
		Some(i) => Some(&path[..i]),
		None => None,
	}
}

/// The last component of a handheld path (`""` for `/`).
pub fn base(path: &str) -> &str {
	path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn copies() {
		assert_eq!(copy_name("a.tns", |_| false), "Copy of a.tns");
		let taken = ["Copy of a.tns", "Copy (2) of a.tns"];
		assert_eq!(copy_name("a.tns", |n| taken.contains(&n)), "Copy (3) of a.tns");
	}

	#[test]
	fn folders() {
		assert_eq!(new_folder_name(|_| false), "Folder");
		let taken = ["Folder", "Folder1"];
		assert_eq!(new_folder_name(|n| taken.contains(&n)), "Folder2");
	}

	#[test]
	fn renames() {
		let none = |_: &str| false;
		assert_eq!(check_rename("a.tns", "", true, "/", none), Ok(None));
		assert_eq!(check_rename("a.tns", " a.tns ", true, "/", none), Ok(None));
		assert_eq!(check_rename("a.tns", "b", true, "/", none), Ok(Some("b.tns".into())));
		assert_eq!(
			check_rename("a.tns", "b.tns", true, "/", none),
			Ok(Some("b.tns".into()))
		);
		assert_eq!(check_rename("a", "a.tns", true, "/", none), Ok(Some("a.tns".into())));
		assert_eq!(check_rename("dir", "new", true, "/", none), Ok(Some("new".into())));
		assert_eq!(check_rename("a.tns", "b:c", true, "/", none), Err(BAD_CHARS));
		assert_eq!(check_rename("a.tns", "b?", true, "/", none), Err(BAD_CHARS));
		assert_eq!(check_rename("a.tns", "b/c", false, "/home", none), Err(BAD_CHARS));
		assert_eq!(
			check_rename("a.txt", "b:c", false, "/home", none),
			Ok(Some("b:c".into()))
		);
		assert_eq!(check_rename("a.tns", "..", false, "/home", none), Err(BAD_CHARS));
		let long = "x".repeat(MAX_PATH);
		assert_eq!(check_rename("a.tns", &long, true, "/", none), Err(PATH_TOO_LONG));
		let taken = |n: &str| n == "b.tns";
		assert_eq!(check_rename("a.tns", "b", true, "/", taken), Err(NAME_EXISTS));
		// A case-only rename is not a clash with itself.
		let taken = |n: &str| n.eq_ignore_ascii_case("a.tns");
		assert_eq!(
			check_rename("a.tns", "A.tns", false, "/x", taken),
			Ok(Some("A.tns".into()))
		);
	}

	#[test]
	fn paths() {
		assert_eq!(join("/", "a"), "/a");
		assert_eq!(join("/x", "a"), "/x/a");
		assert_eq!(parent("/x/a"), Some("/x"));
		assert_eq!(parent("/a"), Some("/"));
		assert_eq!(parent("/"), None);
		assert_eq!(base("/x/a.tns"), "a.tns");
		assert_eq!(base("/"), "");
	}
}
