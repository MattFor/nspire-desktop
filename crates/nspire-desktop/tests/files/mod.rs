//! The user's files stay whole: copies through links to folders, one tab for each file, Save through a link and Save
//! that fails.

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("files_copy_through_a_link", files_copy_through_a_link),
	("files_one_tab_each", files_one_tab_each),
	("files_save_through_a_link", files_save_through_a_link),
	("files_save_that_fails", files_save_that_fails),
	("files_changed_by_another_program", files_changed_by_another_program),
	("files_send_name", files_send_name),
	("files_save_while_calculating", files_save_while_calculating),
	("files_close_over_script", files_close_over_script),
	("files_paste_keeps_one_formula", files_paste_keeps_one_formula),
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
fn open_note(c: &Ctx, path: &Path) -> Result<DocTab, String> {
	let open = c.w.tabs().len();
	c.w.open_computer_document(path.to_owned());
	c.wait("a new tab", || c.w.tabs().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("its Notes page", || t.notes_view().is_some())?;
	Ok(t)
}

fn type_note(t: &DocTab, text: &str) -> Result<(), String> {
	t.notes_view().ok_or("notes")?.buffer().insert_at_cursor(text);
	t.flush();
	check(t.dirty(), || format!("{text:?} is no unsaved change"))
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

fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
	use std::os::unix::fs::PermissionsExt;
	std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())
}

/// Save through a link writes the file that the link names, with the permissions it had.
fn files_save_through_a_link(c: &Ctx) -> Result<(), String> {
	use std::os::unix::fs::MetadataExt;
	let start = c.w.tabs().len();
	let real = note(c, "files-target.tns", "old")?;
	set_mode(&real, 0o640)?;
	let link = c.docs.join("files-target-link.tns");
	std::os::unix::fs::symlink("files-target.tns", &link).map_err(|e| e.to_string())?;
	let t = open_note(c, &link)?;
	type_note(&t, "changed ")?;
	c.w.activate("save");
	c.wait("saved", || !t.dirty())?;
	let is_link = std::fs::symlink_metadata(&link).is_ok_and(|m| m.is_symlink());
	let mode = std::fs::metadata(&real).map_err(|e| e.to_string())?.mode() & 0o777;
	check(is_link && holds(&real, "changed old") && mode == 0o640, || {
		format!("a link still: {is_link}, mode {mode:o}")
	})?;
	check(t.path().as_deref() == Some(&*link), || format!("{:?}", t.path()))?;
	drop(t);
	close_all(c, start)?;
	for p in [&link, &real] {
		let _ = std::fs::remove_file(p);
	}
	Ok(())
}

/// A Save that fails says why, leaves the file and the folder as they were, and the document unsaved with its undo
/// steps. The next Save to a good place works.
fn files_save_that_fails(c: &Ctx) -> Result<(), String> {
	let start = c.w.tabs().len();
	let file = note(c, "files-locked.tns", "old")?;
	let before = std::fs::read(&file).map_err(|e| e.to_string())?;
	let t = open_note(c, &file)?;
	type_note(&t, "typed ")?;
	let folder = c.docs.join("files-folder");
	std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
	set_mode(&file, 0o444)?;
	set_mode(&folder, 0o555)?;
	let mut bad = vec![(c.docs.join("no/such/folder.tns"), "The document could not be saved.")];
	// Root writes everywhere.
	if nspire_desktop::model::files::write_protected(&file) {
		bad.push((file.clone(), "This file is read only: files-locked.tns."));
		bad.push((
			folder.join("new.tns"),
			"This document cannot be saved because the folder is read-only:",
		));
	}
	for (path, why) in bad {
		let saved = c.w.save_tab_to(&t, &path);
		check(saved.as_ref().is_err_and(|e| e.starts_with(why)), || {
			format!("Save to {path:?}: {saved:?}")
		})?;
		check(t.dirty() && t.path().as_deref() == Some(&*file), || {
			format!("after {path:?}: dirty {}, {:?}", t.dirty(), t.path())
		})?;
	}
	check(std::fs::read(&file).is_ok_and(|b| b == before), || {
		"the file changed".into()
	})?;
	let in_folder = std::fs::read_dir(&folder).map_err(|e| e.to_string())?.count();
	check(in_folder == 0, || format!("{in_folder} files left behind"))?;
	c.w.activate("undo");
	c.wait("typing undone", || {
		t.notes_view().is_some_and(|v| !v.text().contains("typed"))
	})?;
	c.w.activate("redo");
	c.wait("typing back", || {
		t.notes_view().is_some_and(|v| v.text().contains("typed"))
	})?;
	set_mode(&folder, 0o755)?;
	// A long name, and one with a line break, quotes and a character outside the BMP.
	for name in [
		format!("{}.tns", "x".repeat(251)),
		"a\nb \"c\" 'd' \u{1F600}.tns".into(),
	] {
		let path = folder.join(&name);
		c.w.save_tab_to(&t, &path).map_err(|e| format!("{name:?}: {e}"))?;
		check(holds(&path, "typed old"), || format!("{name:?} not written"))?;
	}
	drop(t);
	close_all(c, start)?;
	set_mode(&file, 0o644)?;
	let _ = std::fs::remove_file(&file);
	let _ = std::fs::remove_dir_all(&folder);
	Ok(())
}

/// Save asks before it replaces what another program (a file synchroniser) wrote since the document was opened or
/// last saved, and only then.
fn files_changed_by_another_program(c: &Ctx) -> Result<(), String> {
	let start = c.w.tabs().len();
	let file = note(c, "files-synced.tns", "mine")?;
	let other = std::fs::read(note(c, "files-other.tns", "theirs")?).map_err(|e| e.to_string())?;
	let t = open_note(c, &file)?;
	let typed = |text: &str| -> Result<(), String> {
		type_note(&t, text)?;
		c.w.activate("save");
		Ok(())
	};
	typed("first ")?;
	c.wait("saved without a question", || !t.dirty())?;
	std::fs::write(&file, &other).map_err(|e| e.to_string())?;
	typed("second ")?;
	let text = c.h.answer("Warning", "Cancel")?;
	check(text.contains("files-synced.tns was changed by another program"), || {
		text.clone()
	})?;
	check(t.dirty() && std::fs::read(&file).is_ok_and(|b| b == other), || {
		"Cancel did not keep the other program's file".into()
	})?;
	c.w.activate("save");
	c.h.answer("Warning", "Replace")?;
	c.wait("replaced", || !t.dirty())?;
	check(holds(&file, "first second mine"), || "not replaced".into())?;
	typed("third ")?;
	c.wait("saved again without a question", || !t.dirty())?;
	drop(t);
	close_all(c, start)
}

/// The document name typed in Save to Handheld names nothing on the computer.
fn files_send_name(c: &Ctx) -> Result<(), String> {
	let start = c.w.tabs().len();
	let kept = c.docs.join("files-kept.tns");
	std::fs::write(&kept, "the user's").map_err(|e| e.to_string())?;
	if c.w.selected_handheld().is_none() {
		c.connect()?;
	}
	c.w.new_document();
	c.w.activate("save-to-handheld");
	let (dlg, _) = c.h.dialog("Save to Handheld", 10)?;
	c.h.wait("the handheld in the dialog", 10, || {
		texts(dlg.upcast_ref()).iter().any(|t| t == "TI-Nspire CX II CAS")
	})?;
	frame::find_type(dlg.upcast_ref(), "GtkEntry")
		.and_downcast::<gtk::Entry>()
		.ok_or("no name field")?
		.set_text(&kept.to_string_lossy());
	common::find_button(dlg.upcast_ref(), "Save")
		.ok_or("Save button")?
		.emit_clicked();
	drop(dlg);
	c.h.pump(1500);
	if c.h.window("Error").is_some() {
		c.h.answer("Error", "OK")?;
	}
	check(std::fs::read(&kept).is_ok_and(|b| b == b"the user's"), || {
		"the file of that name on the computer is gone or changed".into()
	})?;
	let _ = std::fs::remove_file(&kept);
	close_all(c, start)
}

/// A Save while an entry runs keeps that entry, and the result still arrives in the document as an unsaved change.
fn files_save_while_calculating(c: &Ctx) -> Result<(), String> {
	let start = c.w.tabs().len();
	let t = c.w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("no Calculator")?;
	let (gate, open) = mpsc::channel::<()>();
	let cas = t.cas(0);
	// The engine is held up until the file is written.
	glib::spawn_future_local(async move {
		cas.call(move |_| {
			let _ = open.recv_timeout(Duration::from_secs(20));
		})
		.await;
	});
	c.h.pump(100);
	v.entry.set_text("123+4");
	v.evaluate("123+4", false);
	check(v.busy(), || "not running".into())?;
	let path = c.docs.join("files-running.tns");
	c.w.save_tab_to(&t, &path)?;
	let first = |p: &Path| -> Result<String, String> {
		let doc = Document::open(&std::fs::read(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
		let app = doc.pane(t.active_pane()).and_then(|p| p.app());
		Ok(format!("{:?}", app.map_err(|e| e.to_string())?))
	};
	check(v.busy() && first(&path)?.contains("123"), || {
		format!("the running entry is not in the file: {:?}", first(&path))
	})?;
	// With other text in the line the file has both.
	v.entry.set_text("55+6");
	c.w.save_tab_to(&t, &path)?;
	let both = first(&path)?;
	check(
		v.busy() && v.rows().is_empty() && ["123", "Error: Break", "55"].iter().all(|s| both.contains(s)),
		|| format!("the running entry and the typed line are not in the file: {both}"),
	)?;
	gate.send(()).map_err(|e| e.to_string())?;
	c.wait("the result", || v.rows().len() == 1)?;
	check(t.dirty(), || "the result is no unsaved change".into())?;
	c.w.save_tab_to(&t, &path)?;
	let done = first(&path)?;
	check(
		done.contains("127") && done.contains("55") && !done.contains("Break"),
		|| format!("no result in the file, or the typed line is gone: {done}"),
	)?;
	drop((v, t));
	close_all(c, start)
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
	type_note(&b, "more ")?;
	for p in [&first, &link] {
		let saved = c.w.save_tab_to(&b, p);
		check(
			saved
				.as_ref()
				.is_err_and(|e| e.starts_with("Cannot give a document the same name")),
			|| format!("Save As onto {p:?}: {saved:?}"),
		)?;
	}
	check(
		holds(&first, "one") && b.dirty() && b.path().as_deref() == Some(&*second),
		|| "a refused Save As changed something".into(),
	)?;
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

/// Text in a Script Editor that is not in the document yet counts as unsaved when the window closes.
fn files_close_over_script(c: &Ctx) -> Result<(), String> {
	fn text_view(w: &gtk::Widget) -> Option<gtk::TextView> {
		if let Some(t) = w.downcast_ref::<gtk::TextView>() {
			return Some(t.clone());
		}
		std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| text_view(&c))
	}
	let open = c.w.tabs().len();
	let t = c.w.new_document();
	c.w.activate("insert-script");
	let (d, _) = c.h.dialog("Script Title", 20)?;
	find_entry(d.upcast_ref())
		.ok_or("no title field")?
		.set_text("Stopwatch");
	drop(d);
	c.h.answer("Script Title", "OK")?;
	c.wait("the editor", || c.h.window("Script Editor - Stopwatch").is_some())?;
	c.w.save_tab_to(&t, &c.docs.join("script.tns"))?;
	let ed = c.h.window("Script Editor - Stopwatch").ok_or("no editor")?;
	text_view(ed.upcast_ref())
		.ok_or("no script text")?
		.buffer()
		.insert_at_cursor("-- an hour of work\n");
	check(!t.dirty(), || "the document itself is unsaved".into())?;
	drop(ed);
	c.w.win.close();
	c.h.answer("Save Script", "Cancel")?;
	check(c.w.win.is_visible(), || "closed after Cancel".into())?;
	c.w.activate("close-document");
	c.h.answer("Save Script", "No")?;
	c.wait("closed", || c.w.tabs().len() == open)
}

/// A page with an f1 of its own does not go into a problem with another f1; a problem without one gets it.
fn files_paste_keeps_one_formula(c: &Ctx) -> Result<(), String> {
	let t = print::graphs(c, "formulas.tns")?;
	let pages = |problem| t.doc.borrow().problem(problem).map_or(0, |p| p.page_count());
	let clip = t.copy_page().ok_or("no page")?;
	t.go_to(PageId { problem: 1, page: 0 });
	t.paste_page(clip.clone());
	let (d, text) = c.h.dialog("Error", 20)?;
	check(text.contains("already has another f1"), || text.clone())?;
	c.h.shot("files-paste-refused.png")?;
	drop(d);
	c.h.answer("Error", "OK")?;
	check(pages(1) == 1 && !t.dirty(), || {
		"a refused paste changed the document".into()
	})?;
	t.go_to(PageId { problem: 0, page: 0 });
	t.paste_page(clip);
	check(pages(0) == 2, || "no copy inside its own problem".into())?;
	c.w.activate("undo");
	c.wait("the paste undone", || pages(0) == 1)?;
	print::close(c)
}
