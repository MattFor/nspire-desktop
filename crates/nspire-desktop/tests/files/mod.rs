//! The user's files stay whole: copies through links to folders.

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[("files_copy_through_a_link", files_copy_through_a_link)];

/// A folder and a link to it show one file: a drop from one onto the other leaves it as it is and asks nothing, also
/// beside a file of another folder, and a paste makes a copy of it, as in the folder itself.
fn files_copy_through_a_link(c: &Ctx) -> Result<(), String> {
	let (real, link) = (c.docs.join("files-real"), c.docs.join("files-link"));
	std::fs::create_dir_all(&real).map_err(|e| e.to_string())?;
	std::os::unix::fs::symlink(&real, &link).map_err(|e| e.to_string())?;
	let file = real.join("keep.tns");
	std::fs::copy(c.docs.join("Getting Started.tns"), &file).map_err(|e| e.to_string())?;
	let before = std::fs::read(&file).map_err(|e| e.to_string())?;
	let whole = |when: &str| {
		let now = std::fs::read(&file).unwrap_or_default();
		check(!before.is_empty() && now == before, || {
			format!("the file held {} bytes, and {} after {when}", before.len(), now.len())
		})
	};
	let item = |path: PathBuf| Item {
		place: Place::Computer(path),
		is_dir: false,
	};
	let onto = Place::Computer(link.clone());
	check(!c.w.drop_items(vec![item(file.clone())], onto.clone()), || {
		"a drop onto the file's own folder starts a transfer".into()
	})?;
	let other = item(c.docs.join("Python Demo.tns"));
	check(c.w.drop_items(vec![item(file.clone()), other], onto.clone()), || {
		"refused".into()
	})?;
	c.wait("the other file", || real.join("Python Demo.tns").exists())?;
	c.h.pump(300);
	check(c.h.window("Warning").is_none(), || {
		"asks to replace a file by itself".into()
	})?;
	whole("a drop onto a link to its folder")?;
	let p = &c.w.computer;
	let start = p.location();
	c.go(p, Location::Folder(Place::Computer(real.clone())))?;
	c.select(p, &["keep.tns"])?;
	c.w.activate("copy");
	c.go(p, Location::Folder(onto))?;
	c.w.activate("paste");
	c.wait("Copy of keep.tns", || real.join("Copy of keep.tns").exists())?;
	whole("a paste through the link")?;
	c.go(p, start)?;
	let _ = std::fs::remove_file(&link);
	let _ = std::fs::remove_dir_all(&real);
	Ok(())
}
