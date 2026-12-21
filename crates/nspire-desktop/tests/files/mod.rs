//! The user's files stay whole: copies through links to folders, one tab for each file.

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("files_copy_through_a_link", files_copy_through_a_link),
	("files_one_tab_each", files_one_tab_each),
];

/// A new document with a Notes page that holds `text`, saved in the documents folder.
fn note(c: &Ctx, name: &str, text: &str) -> Result<PathBuf, String> {
	let mut doc = Document::new(NewApp::Notes);
	let pane = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	let edit = nspire_doc::apps::NotesEdit::SetText(text.into());
	doc.apply(Edit::Notes { pane, edit }).map_err(|e| e.to_string())?;
	let path = c.docs.join(name);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	Ok(path)
}

/// Whether the document at `path` holds `text` on its first page.
fn holds(path: &Path, text: &str) -> bool {
	let pane = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	std::fs::read(path)
		.ok()
		.and_then(|b| Document::open(&b).ok())
		.and_then(|d| d.pane(pane).ok()?.app().ok())
		.is_some_and(|a| format!("{a:?}").contains(text))
}

/// Opens `path` in a tab of its own and waits for its Notes page.
fn open_note(c: &Ctx, path: &Path) -> Result<nspire_desktop::ui::editor::DocTab, String> {
	let open = c.w.tabs().len();
	c.w.open_computer_document(path.to_owned());
	c.wait("a new tab", || c.w.tabs().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("its Notes page", || t.notes_view().is_some())?;
	Ok(t)
}

fn close_all(c: &Ctx, open: usize) -> Result<(), String> {
	while c.w.tabs().len() > open {
		let n = c.w.tabs().len();
		let dirty = tab(c)?.dirty();
		c.w.activate("close-document");
		if dirty {
			c.h.answer("Save Document", "No")?;
		}
		c.wait("closed", || c.w.tabs().len() == n - 1)?;
	}
	Ok(())
}

/// A file has one tab: a fast second open, an open through a link, and a Save As onto a file that is open do not
/// make another one, which would write over the first one's work.
fn files_one_tab_each(c: &Ctx) -> Result<(), String> {
	let start = c.w.tabs().len();
	let (first, second) = (note(c, "files-first.tns", "one")?, note(c, "files-second.tns", "two")?);
	let link = c.docs.join("files-first-link.tns");
	std::os::unix::fs::symlink(&first, &link).map_err(|e| e.to_string())?;
	for p in [&first, &first, &link] {
		c.w.open_computer_document(p.clone());
	}
	c.wait("the document", || c.w.tabs().len() > start)?;
	c.h.pump(1500);
	check(c.w.tabs().len() == start + 1, || {
		format!("{} tabs of one file", c.w.tabs().len() - start)
	})?;
	let a = tab(c)?;
	let b = open_note(c, &second)?;
	b.notes_view().ok_or("notes")?.buffer().insert_at_cursor("more ");
	for p in [&first, &link] {
		let saved = c.w.save_tab_to(&b, p);
		check(
			saved.as_ref().is_err_and(|e| e.starts_with("Cannot give a document the same name")),
			|| format!("Save As onto {p:?}: {saved:?}"),
		)?;
	}
	check(holds(&first, "one") && b.dirty() && b.path().as_deref() == Some(&*second), || {
		"a refused Save As changed something".into()
	})?;
	// Its own name is no other document's.
	c.w.save_tab_to(&b, &second)?;
	check(holds(&second, "more two") && !b.dirty(), || "not saved".into())?;
	drop((a, b));
	close_all(c, start)?;
	for p in [&first, &second, &link] {
		let _ = std::fs::remove_file(p);
	}
	Ok(())
}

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
