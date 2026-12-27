//! The Content Explorer's operations, each an async task on the main loop whose device and disk work runs on
//! worker threads: transfers (copy/paste, drag and drop, Save to Computer, Save to Handheld), delete, rename,
//! new folder, open, screen capture.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};
use nspire_link::{Calculator, EntryKind, Error as LinkError, Progress};

use super::dialogs::{self, Progress as ProgressDialog};
use super::editor::DocTab;
use super::pane::{Location, Pane, Side};
use super::window::Window;
use crate::model::errors::{self, Op};
use crate::model::files;
use crate::model::listing::Kind;
use crate::model::mathbox;
use crate::model::names;
use crate::model::transfer::{self, Answer, Item, Place, Replace, Step, Verdict, Walked};

/// Run blocking computer I/O on a thread.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> io::Result<T> + Send + 'static) -> io::Result<T> {
	gio::spawn_blocking(f)
		.await
		.unwrap_or_else(|_| Err(io::Error::other("worker thread panicked")))
}

/// Run a job on a handheld; `Err` is TI's message.
async fn on_handheld<T: Send + 'static>(
	w: &Window,
	port: &str,
	op: Op,
	f: impl FnOnce(&mut dyn Calculator) -> Result<T, LinkError> + Send + 'static,
) -> Result<T, String> {
	let worker = w.worker(port).ok_or_else(|| errors::NOT_RESPONDING.to_owned())?;
	match worker.call(f).await {
		Some(Ok(v)) => Ok(v),
		Some(Err(e)) => Err(errors::handheld(op, &e)),
		None => Err(errors::NOT_RESPONDING.to_owned()),
	}
}

/// [`on_handheld`] that Cancel in `dialog` stops within about a quarter second, also inside a file; with no
/// dialog the request runs to its end.
async fn on_handheld_until<T: Send + 'static>(
	w: &Window,
	port: &str,
	op: Op,
	dialog: Option<&ProgressDialog>,
	f: impl FnOnce(&mut dyn Calculator) -> Result<T, LinkError> + Send + 'static,
) -> Result<T, String> {
	let stop = dialog.map(ProgressDialog::stop_check);
	on_handheld(w, port, op, move |c| {
		let Some(stop) = stop else { return f(c) };
		c.set_cancel(Some(stop));
		let r = f(c);
		c.set_cancel(None);
		r
	})
	.await
}

fn walk_computer(top: &Path, rel: &str, out: &mut Vec<Walked>, depth: u32) -> io::Result<()> {
	let meta = std::fs::metadata(top)?;
	out.push(Walked {
		from: Place::Computer(top.to_owned()),
		rel: rel.to_owned(),
		is_dir: meta.is_dir(),
		size: meta.len(),
	});
	// A symlink loop ends here instead of recursing forever.
	if meta.is_dir() && depth < 32 {
		let mut children: Vec<_> = std::fs::read_dir(top)?.filter_map(Result::ok).collect();
		children.sort_by_key(std::fs::DirEntry::file_name);
		for c in children {
			let name = c.file_name().to_string_lossy().into_owned();
			walk_computer(&c.path(), &format!("{rel}/{name}"), out, depth + 1)?;
		}
	}
	Ok(())
}

fn walk_handheld(
	c: &mut dyn Calculator,
	port: &str,
	path: &str,
	rel: &str,
	out: &mut Vec<Walked>,
) -> Result<(), LinkError> {
	let e = c.stat(path)?;
	let is_dir = e.kind == EntryKind::Directory;
	out.push(Walked {
		from: Place::Handheld {
			port: port.to_owned(),
			path: path.to_owned(),
		},
		rel: rel.to_owned(),
		is_dir,
		size: e.size,
	});
	if is_dir {
		for child in c.list_dir(path)? {
			walk_handheld(
				c,
				port,
				&names::join(path, &child.name),
				&format!("{rel}/{}", child.name),
				out,
			)?;
		}
	}
	Ok(())
}

async fn walk(w: &Window, item: &Item, top: String) -> Result<Vec<Walked>, String> {
	match &item.place {
		Place::Computer(p) => {
			let p = p.clone();
			blocking(move || {
				let mut out = Vec::new();
				walk_computer(&p, &top, &mut out, 0)?;
				Ok(out)
			})
			.await
			.map_err(|e| errors::computer(Op::Copy, &e))
		}
		Place::Handheld { port, path } => {
			let (port2, path) = (port.clone(), path.clone());
			on_handheld(w, port, Op::Receive, move |c| {
				let mut out = Vec::new();
				walk_handheld(c, &port2, &path, &top, &mut out)?;
				Ok(out)
			})
			.await
		}
	}
}

/// Names in a folder (for `Copy of` names).
async fn names_in(w: &Window, dir: &Place) -> HashSet<String> {
	match dir {
		Place::Computer(p) => {
			let p = p.clone();
			blocking(move || {
				Ok(std::fs::read_dir(p)?
					.filter_map(Result::ok)
					.map(|e| e.file_name().to_string_lossy().into_owned())
					.collect())
			})
			.await
			.unwrap_or_default()
		}
		Place::Handheld { port, path } => {
			let path = path.clone();
			on_handheld(w, port, Op::List, move |c| {
				Ok(c.list_dir(&path)?.into_iter().map(|e| e.name).collect())
			})
			.await
			.unwrap_or_default()
		}
	}
}

/// Whether something has the name `p`. A failed check is an error: a copy after it could replace the file unasked.
async fn exists(w: &Window, p: &Place) -> Result<bool, String> {
	match p {
		Place::Computer(path) => {
			let path = path.clone();
			blocking(move || path.try_exists())
				.await
				.map_err(|e| errors::computer(Op::Copy, &e))
		}
		Place::Handheld { port, path } => {
			let path = path.clone();
			on_handheld(w, port, Op::Send, move |c| match c.stat(&path) {
				Ok(_) => Ok(true),
				Err(LinkError::NotFound(_)) => Ok(false),
				Err(e) => Err(e),
			})
			.await
		}
	}
}

/// Whether both places are one file on the computer: a copy onto itself, for which there is nothing to ask or do.
async fn one_file(a: &Place, b: &Place) -> bool {
	let (Place::Computer(a), Place::Computer(b)) = (a.clone(), b.clone()) else {
		return false;
	};
	blocking(move || Ok(files::same(&a, &b))).await.unwrap_or(false)
}

async fn make_dir(w: &Window, p: &Place) -> Result<(), String> {
	match p {
		Place::Computer(path) => {
			let path = path.clone();
			blocking(move || std::fs::create_dir_all(path))
				.await
				.map_err(|e| errors::computer(Op::MakeDir, &e))
		}
		Place::Handheld { port, path } => {
			let path = path.clone();
			on_handheld(w, port, Op::MakeDir, move |c| match c.create_dir(&path) {
				Err(LinkError::AlreadyExists(_)) => Ok(()),
				r => r,
			})
			.await
		}
	}
}

/// Copy one file; progress goes to the dialog. `Ok(false)`: cancelled, before the file or inside it. The driver
/// finishes a file that it has begun to send, unless the handheld falls silent; with `replacing` (`to` exists) a
/// write on the handheld is not stopped then either.
async fn copy_one(
	w: &Window,
	from: &Place,
	to: &Place,
	dialog: &ProgressDialog,
	replacing: bool,
) -> Result<bool, String> {
	let write_stop = (!replacing).then_some(dialog);
	let (ptx, prx) = async_channel::unbounded::<Progress>();
	let bar = dialog.clone();
	glib::spawn_future_local(async move {
		while let Ok(p) = prx.recv().await {
			bar.set_fraction(p.done as f64 / p.total.max(1) as f64);
		}
	});
	let report = move |p: Progress| {
		let _ = ptx.try_send(p);
	};
	match (from, to) {
		(Place::Computer(a), Place::Computer(b)) => {
			let (a, b) = (a.clone(), b.clone());
			blocking(move || files::copy(&a, &b))
				.await
				.map_err(|e| errors::computer(Op::Copy, &e))?;
		}
		(Place::Computer(a), Place::Handheld { port, path }) => {
			let a = a.clone();
			let data = blocking(move || std::fs::read(a))
				.await
				.map_err(|e| errors::computer(Op::Send, &e))?;
			let path = path.clone();
			let mut report = report;
			dialog.finishes_file(true);
			let r = on_handheld_until(w, port, Op::Send, write_stop, move |c| {
				c.write_file(&path, &data, &mut report)
			})
			.await;
			dialog.finishes_file(false);
			if r.as_ref().is_err_and(|m| m == transfer::CANCELED) {
				return Ok(false);
			}
			r?;
		}
		(Place::Handheld { port, path }, Place::Computer(b)) => {
			let path = path.clone();
			let mut report = report;
			let r = on_handheld_until(w, port, Op::Receive, Some(dialog), move |c| {
				c.read_file(&path, &mut report)
			})
			.await;
			if dialog.cancelled() {
				return Ok(false);
			}
			let data = r?;
			let b = b.clone();
			blocking(move || files::write(&b, &data))
				.await
				.map_err(|e| errors::computer(Op::Receive, &e))?;
		}
		(Place::Handheld { port: pa, path: a }, Place::Handheld { port: pb, path: b }) if pa == pb => {
			let (a, b) = (a.clone(), b.clone());
			let r = on_handheld_until(w, pa, Op::Copy, write_stop, move |c| c.copy_file(&a, &b, true)).await;
			if r.is_err() && dialog.cancelled() {
				return Ok(false);
			}
			r?;
		}
		(Place::Handheld { port: pa, path: a }, Place::Handheld { port: pb, path: b }) => {
			let a = a.clone();
			let mut report1 = report.clone();
			let r = on_handheld_until(w, pa, Op::Receive, Some(dialog), move |c| c.read_file(&a, &mut report1)).await;
			if dialog.cancelled() {
				return Ok(false);
			}
			let data = r?;
			let b = b.clone();
			let mut report = report;
			dialog.finishes_file(true);
			let r = on_handheld_until(w, pb, Op::Send, write_stop, move |c| {
				c.write_file(&b, &data, &mut report)
			})
			.await;
			dialog.finishes_file(false);
			if r.as_ref().is_err_and(|m| m == transfer::CANCELED) {
				return Ok(false);
			}
			r?;
		}
	}
	Ok(true)
}

fn folder_text(w: &Window, p: &Place) -> String {
	p.parent().map_or_else(|| w.place_text(p), |d| w.place_text(&d))
}

/// Copy `items` into the folder `target` with TI's progress, replace prompt and Cancel. With `duplicate`, items
/// already in `target` are copied as `Copy of <name>` (a paste into the same folder). `true` when every file
/// was copied.
pub async fn transfer(w: Window, items: Vec<Item>, target: Place, duplicate: bool) -> bool {
	let dialog = ProgressDialog::new(&w.win, "Preparing to Transfer", true);
	dialog.set_text("Preparing to Transfer", "");
	let mut taken = if duplicate {
		names_in(&w, &target).await
	} else {
		HashSet::new()
	};
	let mut walked = Vec::new();
	for item in &items {
		let name = item.place.name();
		let top = if duplicate && item.place.is_in(&target) {
			let n = names::copy_name(&name, |c| taken.contains(c));
			taken.insert(n.clone());
			n
		} else {
			name
		};
		match walk(&w, item, top).await {
			Ok(mut v) => walked.append(&mut v),
			Err(msg) => {
				dialog.close();
				dialogs::error(&w.win, &msg).await;
				return false;
			}
		}
	}
	let (steps, skipped) = transfer::plan(&walked, &target);
	let total = transfer::file_count(&steps);
	let mut replace = Replace::default();
	let mut done = 0;
	let mut canceled = false;
	let mut failure = None;
	for step in &steps {
		if dialog.cancelled() {
			canceled = true;
			break;
		}
		match step {
			Step::MakeDir(p) => {
				if let Err(msg) = make_dir(&w, p).await {
					failure = Some(msg);
					break;
				}
			}
			Step::Copy { from, to, .. } => {
				done += 1;
				if one_file(from, to).await {
					continue;
				}
				dialog.set_title(&format!("Copying {done} of {total}"));
				dialog.set_text(
					&format!("Copying {}", from.name()),
					&format!("From {} to {}", folder_text(&w, from), folder_text(&w, to)),
				);
				dialog.set_fraction(0.0);
				let present = match exists(&w, to).await {
					Ok(p) => p,
					Err(msg) => {
						failure = Some(msg);
						break;
					}
				};
				if replace.must_ask(present) {
					let q = transfer::replace_question(&to.name());
					let a = match dialogs::ask(
						&dialog.window,
						dialogs::WARNING,
						&q,
						&["Yes", "Yes to All", "No", "Cancel"],
						0,
					)
					.await
					{
						Some(0) => Answer::Yes,
						Some(1) => Answer::YesToAll,
						Some(2) => Answer::No,
						_ => Answer::Cancel,
					};
					match replace.answer(a) {
						Verdict::Write => {}
						Verdict::Skip => continue,
						Verdict::Stop => {
							canceled = true;
							break;
						}
					}
				}
				match copy_one(&w, from, to, &dialog, present).await {
					Ok(true) => {}
					Ok(false) => {
						canceled = true;
						break;
					}
					Err(msg) => {
						failure = Some(msg);
						break;
					}
				}
			}
		}
	}
	dialog.close();
	if canceled && matches!(target, Place::Computer(_)) {
		// A stopped download leaves the handheld as it was; it may still be finishing the transfer.
		w.reload(&w.computer);
	} else {
		after_change(&w, &target, items.first().map(|i| &i.place));
	}
	if let Some(msg) = &failure {
		dialogs::error(&w.win, msg).await;
	} else if canceled {
		dialogs::info(&w.win, transfer::CANCELED).await;
	} else if skipped {
		dialogs::error(&w.win, transfer::UNSUPPORTED_SKIPPED).await;
	}
	failure.is_none() && !canceled
}

/// Reload what shows `changed` (and the source's pane) and refresh handheld storage.
fn after_change(w: &Window, changed: &Place, source: Option<&Place>) {
	for pane in [&w.computer, &w.handheld] {
		w.reload(pane);
	}
	for p in [Some(changed), source].into_iter().flatten() {
		if let Place::Handheld { port, .. } = p {
			w.refresh_info(port);
		}
	}
}

/// Paste: copy what Copy took into the active pane's folder.
pub async fn paste(w: Window) {
	let pane = w.active_pane();
	let items = w.clipboard_items();
	let Some(target) = w.drop_target(&pane) else { return };
	if items.is_empty() {
		return;
	}
	if let transfer::Drop::Refuse(msg) = transfer::decide_drop(&items, &target) {
		dialogs::error(&w.win, msg).await;
		return;
	}
	if items.iter().any(|i| i.is_dir && target.is_within(&i.place)) {
		return;
	}
	transfer(w, items, target, true).await;
}

/// Save to Computer: copy the selected handheld files into a folder chosen in a dialog.
pub async fn save_to_computer(w: Window) {
	let rows = w.handheld.selected();
	if rows.is_empty() {
		return;
	}
	let start = match w.computer.location() {
		Location::Folder(Place::Computer(p)) => p,
		_ => w.config.borrow().computer_folder(),
	};
	let dialog = gtk::FileDialog::builder()
		.title("Save Selected Files")
		.accept_label("Save")
		.modal(true)
		.initial_folder(&gio::File::for_path(start))
		.build();
	let Ok(folder) = dialog.select_folder_future(Some(&w.win)).await else {
		return;
	};
	let Some(dir) = folder.path() else { return };
	let items = rows
		.into_iter()
		.map(|r| Item {
			is_dir: r.entry.kind == Kind::Folder,
			place: r.place,
		})
		.collect();
	transfer(w, items, Place::Computer(dir), false).await;
}

/// Delete the active pane's selection: computer files go to the trash, handheld files are deleted for good.
pub async fn delete(w: Window) {
	let pane = w.active_pane();
	let rows: Vec<_> = pane
		.selected()
		.into_iter()
		.filter(|r| r.entry.kind != Kind::Handheld)
		.collect();
	if rows.is_empty() || !matches!(pane.location(), Location::Folder(_)) {
		return;
	}
	let permanent = pane.side == Side::Handheld;
	let question = match (permanent, rows.as_slice()) {
		(true, [one]) => format!("Are you sure you want to PERMANENTLY delete \"{}\"?", one.entry.name),
		(true, _) => "Are you sure you want to PERMANENTLY delete these files?".to_owned(),
		(false, [one]) => format!("Are you sure you want to delete \"{}\"?", one.entry.name),
		(false, _) => "Are you sure you want to delete these files?".to_owned(),
	};
	if !dialogs::yes_no(&w.win, &question).await {
		return;
	}
	let dialog = ProgressDialog::new(&w.win, "Deleting Files", false);
	let mut failure = None;
	for (i, row) in rows.iter().enumerate() {
		dialog.set_text(&format!("Deleting {}", row.entry.name), "");
		dialog.set_fraction(i as f64 / rows.len() as f64);
		let is_dir = row.entry.kind == Kind::Folder;
		let res = match &row.place {
			Place::Computer(p) => gio::File::for_path(p)
				.trash_future(glib::Priority::DEFAULT)
				.await
				.map_err(|_| errors::computer(Op::Delete(is_dir), &io::Error::from(io::ErrorKind::PermissionDenied))),
			Place::Handheld { port, path } => {
				let path = path.clone();
				on_handheld(&w, port, Op::Delete(is_dir), move |c| delete_handheld(c, &path, is_dir)).await
			}
		};
		if let Err(msg) = res {
			failure = Some(msg);
			break;
		}
	}
	dialog.close();
	if let Location::Folder(dir) = pane.location() {
		after_change(&w, &dir, None);
	}
	if let Some(msg) = failure {
		dialogs::error(&w.win, &msg).await;
	}
}

/// Delete a handheld file or a whole folder (the protocol removes only empty folders).
fn delete_handheld(c: &mut dyn Calculator, path: &str, is_dir: bool) -> Result<(), LinkError> {
	if !is_dir {
		return c.delete_file(path);
	}
	for e in c.list_dir(path)? {
		delete_handheld(c, &names::join(path, &e.name), e.kind == EntryKind::Directory)?;
	}
	c.delete_dir(path)
}

/// Commit an inline rename.
pub async fn rename(w: Window, pane: Pane, old: String, typed: String) {
	let Location::Folder(dir) = pane.location() else { return };
	let names: Vec<String> = pane.all_rows().into_iter().map(|r| r.entry.name).collect();
	let dir_path = match &dir {
		Place::Handheld { path, .. } => path.clone(),
		Place::Computer(p) => p.display().to_string(),
	};
	let new = match names::check_rename(&old, &typed, dir.on_handheld(), &dir_path, |n| {
		names.iter().any(|x| x == n)
	}) {
		Ok(Some(n)) => n,
		Ok(None) => return,
		Err(msg) => {
			dialogs::error(&w.win, msg).await;
			return;
		}
	};
	let res = match &dir {
		Place::Computer(d) => {
			let (from, to) = (d.join(&old), d.join(&new));
			blocking(move || files::rename(&from, &to))
				.await
				.map_err(|e| errors::computer(Op::Rename, &e))
		}
		Place::Handheld { port, path } => {
			let (from, to) = (names::join(path, &old), names::join(path, &new));
			on_handheld(&w, port, Op::Rename, move |c| c.rename(&from, &to)).await
		}
	};
	if let Err(msg) = res {
		dialogs::error(&w.win, &msg).await;
		return;
	}
	select_new(&w, &pane, &new).await;
}

/// List the folder `pane` shows again and select the entry `name`, which was just made there. A refresh may overtake
/// the listing, so its rows do not count: list again, a few times at most.
async fn select_new(w: &Window, pane: &Pane, name: &str) {
	let loc = pane.location();
	for _ in 0..3 {
		if w.load(pane).await || pane.location() != loc {
			break;
		}
	}
	pane.select_names(&[name]);
}

/// New Folder: create `Folder` (numbered when taken) and start renaming it.
pub async fn new_folder(w: Window) {
	let pane = w.active_pane();
	let Location::Folder(dir) = pane.location() else { return };
	let names: HashSet<String> = pane.all_rows().into_iter().map(|r| r.entry.name).collect();
	let name = names::new_folder_name(|n| names.contains(n));
	let res = match &dir {
		Place::Computer(d) => {
			let p = d.join(&name);
			blocking(move || std::fs::create_dir(p))
				.await
				.map_err(|e| errors::computer(Op::MakeDir, &e))
		}
		Place::Handheld { port, path } => {
			let p = names::join(path, &name);
			on_handheld(&w, port, Op::MakeDir, move |c| c.create_dir(&p)).await
		}
	};
	if let Err(msg) = res {
		dialogs::error(&w.win, &msg).await;
		return;
	}
	select_new(&w, &pane, &name).await;
	pane.start_rename(&name);
}

/// Capture Selected Handheld.
pub async fn capture(w: Window) {
	let Some(port) = w.selected_handheld() else { return };
	match on_handheld(&w, &port, Op::Capture, |c| c.screenshot()).await {
		Ok(shot) => w.add_capture(shot),
		Err(msg) => dialogs::error(&w.win, &msg).await,
	}
}

/// File ▸ Open Document...: a `.tns` chooser.
pub async fn open_dialog(w: Window) {
	let filter = gtk::FileFilter::new();
	filter.set_name(Some("TI-Nspire\u{2122} Documents (*.tns)"));
	filter.add_suffix("tns");
	let filters = gio::ListStore::new::<gtk::FileFilter>();
	filters.append(&filter);
	let start = w.config.borrow().open_folder();
	let dialog = gtk::FileDialog::builder()
		.title("Open")
		.modal(true)
		.filters(&filters)
		.default_filter(&filter)
		.initial_folder(&gio::File::for_path(start))
		.build();
	if let Ok(file) = dialog.open_future(Some(&w.win)).await
		&& let Some(p) = file.path()
	{
		open_document(w, Place::Computer(p)).await;
	}
}

/// The largest `.tns` read: a document of incompressible pictures and its container. A larger file is not read into
/// memory whole (a FIFO or `/dev/zero` behind a `.tns` name never ends).
const MAX_DOCUMENT: u64 = nspire_tns::MAX_TOTAL as u64 + (16 << 20);

/// Read and parse a `.tns` and open it in a document tab (or show its tab when it is open already).
pub async fn open_document(w: Window, place: Place) {
	if let Place::Computer(p) = &place
		&& let Some(t) = w.tab_for_path(p)
	{
		w.show_tab(&t);
		return;
	}
	let data = match &place {
		Place::Computer(p) => {
			let p = p.clone();
			blocking(move || {
				use std::io::Read;
				let too_large = || {
					io::Error::new(
						io::ErrorKind::FileTooLarge,
						"The file is larger than any TI-Nspire document.",
					)
				};
				let f = std::fs::File::open(p)?;
				let meta = f.metadata()?;
				if meta.len() > MAX_DOCUMENT {
					return Err(too_large());
				}
				let mut data = Vec::new();
				f.take(MAX_DOCUMENT + 1).read_to_end(&mut data)?;
				if data.len() as u64 > MAX_DOCUMENT {
					return Err(too_large());
				}
				Ok((Some(files::Seen::new(&meta, &data)), data))
			})
			.await
			.map_err(|e| match e.kind() {
				io::ErrorKind::FileTooLarge => format!("The document could not be opened.\n{e}"),
				_ => errors::computer(Op::Send, &e),
			})
		}
		Place::Handheld { port, path } => {
			let path = path.clone();
			on_handheld(&w, port, Op::Receive, move |c| c.read_file(&path, &mut |_| {}))
				.await
				.map(|d| (None, d))
		}
	};
	let (seen, data) = match data {
		Ok(d) => d,
		Err(msg) => {
			dialogs::error(&w.win, &msg).await;
			return;
		}
	};
	let parsed = gio::spawn_blocking(move || {
		let doc = nspire_doc::Document::open(&data).map_err(|e| errors::document(&e))?;
		let runs = doc.problems().map(|p| mathbox::at_open(&p)).enumerate();
		let runs: Vec<_> = runs.filter(|(_, boxes)| !boxes.is_empty()).collect();
		Ok::<_, String>((doc, runs))
	})
	.await;
	// A second open of the file may have been faster.
	if let Place::Computer(p) = &place
		&& let Some(t) = w.tab_for_path(p)
	{
		w.show_tab(&t);
		return;
	}
	match parsed {
		Ok(Ok((doc, runs))) => {
			let path = match &place {
				Place::Computer(p) => Some(p.clone()),
				Place::Handheld { .. } => None,
			};
			let file = place.name();
			let name = file.strip_suffix(".tns").unwrap_or(&file).to_owned();
			let tab = DocTab::new(&w, doc, &name, path);
			if let Some(s) = seen {
				tab.set_seen(s);
			}
			super::notes::opened(&tab, runs);
			w.add_tab(&tab);
		}
		Ok(Err(msg)) => dialogs::error(&w.win, &msg).await,
		Err(_) => dialogs::error(&w.win, "The document could not be opened.").await,
	}
}

/// File ▸ Save to Handheld...: send the current document, as it is now, to a folder chosen on a handheld.
pub async fn save_to_handheld(w: Window) {
	let Some(tab) = w.current_tab() else { return };
	let file = format!("{}.tns", tab.name());
	let Some((target, name)) = choose_handheld_folder(&w, Path::new(&file)).await else {
		return;
	};
	tab.save_scripts().await;
	let bytes = match tab.bytes() {
		Ok(b) => b,
		Err(e) => {
			dialogs::error(&w.win, &e).await;
			return;
		}
	};
	// The driver sends files, so the document goes through a private copy. The typed name may hold a path: it names
	// the document on the handheld only.
	let dir = glib::user_runtime_dir().join("nspire-desktop").join("send");
	let path = dir.join("document.tns");
	if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, bytes)) {
		dialogs::error(&w.win, &errors::computer(Op::Send, &e)).await;
		return;
	}
	send_renamed(w, path.clone(), target.child(&name)).await;
	let _ = std::fs::remove_file(&path);
}

/// The title of the Save As dialog.
const SAVE_TITLE: &str = "Save TI-Nspire\u{2122} Document";

/// Save As to a file that exists.
const NAME_TAKEN: &str =
	"This File name already exists. Do you want to replace the contents of the existing file with this new file?";

/// The Save As dialog; `None` when cancelled. Adds `.tns` when missing. It starts with `last`, a name that could not be
/// taken, else with the document's own.
async fn choose_save_path(w: &Window, tab: &DocTab, last: Option<&Path>) -> Option<PathBuf> {
	let filter = gtk::FileFilter::new();
	filter.set_name(Some("TI-Nspire\u{2122} Documents (*.tns)"));
	filter.add_suffix("tns");
	let filters = gio::ListStore::new::<gtk::FileFilter>();
	filters.append(&filter);
	let own = tab.path();
	let folder = last
		.or(own.as_deref())
		.and_then(|p| p.parent().map(Path::to_path_buf))
		.unwrap_or_else(|| w.config.borrow().open_folder());
	let name = last.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
	let dialog = gtk::FileDialog::builder()
		.title(SAVE_TITLE)
		.modal(true)
		.filters(&filters)
		.default_filter(&filter)
		.initial_folder(&gio::File::for_path(folder))
		.initial_name(name.unwrap_or_else(|| format!("{}.tns", tab.name())))
		.build();
	loop {
		let mut path = dialog.save_future(Some(&w.win)).await.ok()?.path()?;
		if crate::model::listing::extension(&path.to_string_lossy()).as_deref() == Some("tns") {
			return Some(path);
		}
		let mut name = path.file_name()?.to_os_string();
		name.push(".tns");
		path.set_file_name(name);
		// The dialog asked about the name without `.tns`.
		if !path.exists() || dialogs::yes_no(&w.win, NAME_TAKEN).await {
			return Some(path);
		}
	}
}

/// File ▸ Save Document (Save As... with `ask`, or when the document is read-only, has no file or its file is gone).
/// `true` once saved. A name that cannot be taken is explained and asked for again, as in TI's software.
pub async fn save(w: Window, tab: DocTab, ask: bool) -> bool {
	if w.is_scratchpad(&tab) {
		return w.save_scratchpad(&tab).await;
	}
	let mut own = tab.path().filter(|p| !ask && !tab.is_read_only() && p.exists());
	let mut last: Option<PathBuf> = None;
	loop {
		let asked = own.is_none();
		let path = match own.take() {
			Some(p) => p,
			None => match choose_save_path(&w, &tab, last.as_deref()).await {
				Some(p) => p,
				None => return false,
			},
		};
		last = Some(path.clone());
		if w.open_elsewhere(&tab, &path) {
			dialogs::ask(&w.win, dialogs::WARNING, errors::OPEN_NAME, &["OK"], 0).await;
			continue;
		}
		if files::write_protected(&path) || (tab.is_read_only() && tab.is_file(&path)) {
			dialogs::ask(&w.win, SAVE_TITLE, &errors::read_only_file(&path), &["OK"], 0).await;
			continue;
		}
		if tab.changed_outside(&path) {
			let msg = format!(
				"{} was changed by another program after it was opened here.\nDo you want to replace it with this document?",
				path.file_name().unwrap_or_default().to_string_lossy()
			);
			match dialogs::ask(&w.win, dialogs::WARNING, &msg, &["Replace", "Save As...", "Cancel"], 1).await {
				Some(0) => {}
				Some(1) => continue,
				_ => return false,
			}
		}
		tab.save_scripts().await;
		match w.save_tab_to(&tab, &path) {
			Ok(()) => return true,
			Err(msg) => dialogs::error(&w.win, &msg).await,
		}
		if !asked {
			return false;
		}
	}
}

/// TI's question before a document with unsaved content closes, with Cancel if `can_cancel`. `false` when it is still
/// unsaved and the user did not give it up.
pub async fn confirm_close(w: &Window, tab: &DocTab, can_cancel: bool) -> bool {
	if !super::scripteditor::close_all(tab).await {
		return false;
	}
	tab.flush_all();
	while tab.asking.get() {
		if can_cancel {
			return false;
		}
		glib::timeout_future(std::time::Duration::from_millis(100)).await;
	}
	if !tab.dirty() {
		return true;
	}
	w.show_tab(tab);
	let msg = format!(
		"You have unsaved content in {}. Do you want to save before this document is closed?",
		tab.name()
	);
	let buttons = &["Yes", "No", "Cancel"][..if can_cancel { 3 } else { 2 }];
	match dialogs::ask(&w.win, "Save Document", &msg, buttons, 0).await {
		Some(0) => save(w.clone(), tab.clone(), false).await,
		Some(1) => true,
		_ => false,
	}
}

/// TI's Save to Handheld dialog: `Look in` and the handheld's folders with Name, Size, Type and Date Modified,
/// `Document name:`, Save / Cancel.
async fn choose_handheld_folder(w: &Window, path: &Path) -> Option<(Place, String)> {
	let (tx, rx) = async_channel::bounded::<Option<(Place, String)>>(1);
	let dlg = gtk::Window::builder()
		.title("Save to Handheld")
		.transient_for(&w.win)
		.modal(true)
		// TI's 530 px cuts its Date Modified column short; 600 shows a whole date.
		.default_width(600)
		.default_height(400)
		.build();
	let pane = Pane::new(Side::Handheld, "Connected Handhelds", &gio::Menu::new());
	if let Some(header) = pane.title.parent() {
		header.set_visible(false);
	}
	pane.gear.set_visible(false);
	pane.type_col.set_visible(true);
	pane.date_col.set_visible(true);
	let file_name = path
		.file_name()
		.map(|n| n.to_string_lossy().into_owned())
		.unwrap_or_default();
	let name = gtk::Entry::builder().text(file_name).hexpand(true).build();
	let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	row.set_margin_start(6);
	row.set_margin_end(6);
	row.append(&gtk::Label::new(Some("Document name:")));
	row.append(&name);
	let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	buttons.set_halign(gtk::Align::End);
	buttons.set_margin_end(6);
	buttons.set_margin_bottom(6);
	let save = gtk::Button::with_label("Save");
	let cancel = gtk::Button::with_label("Cancel");
	buttons.append(&save);
	buttons.append(&cancel);
	let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
	body.append(&pane.root);
	body.append(&row);
	body.append(&buttons);
	dlg.set_child(Some(&body));
	let (weak, p) = (w.downgrade(), pane.downgrade());
	pane.view.connect_activate(move |view, pos| {
		let (Some(w), Some(p)) = (weak.upgrade(), p.upgrade()) else {
			return;
		};
		let row = view
			.model()
			.and_then(|m| m.item(pos))
			.and_downcast::<glib::BoxedAnyObject>();
		if let Some(r) = row
			.map(|b| b.borrow::<super::Row>().clone())
			.filter(|r| r.entry.is_container())
		{
			w.navigate(&p, Location::Folder(r.place));
		}
	});
	let (weak, p) = (w.downgrade(), pane.downgrade());
	pane.look_in.connect_selected_notify(move |_| {
		let (Some(w), Some(p)) = (weak.upgrade(), p.upgrade()) else {
			return;
		};
		if let Some(loc) = p.picked_look_in().filter(|l| *l != p.location()) {
			w.navigate(&p, loc);
		}
	});
	let (weak, p, t) = (w.downgrade(), pane.downgrade(), tx.clone());
	save.connect_clicked(move |_| {
		let (Some(w), Some(p)) = (weak.upgrade(), p.upgrade()) else {
			return;
		};
		let Some(target) = w.drop_target(&p) else { return };
		let mut n = name.text().trim().to_owned();
		if n.is_empty() {
			return;
		}
		if crate::model::listing::extension(&n).as_deref() != Some("tns") {
			n.push_str(".tns");
		}
		let _ = t.try_send(Some((target, n)));
	});
	let t = tx.clone();
	cancel.connect_clicked(move |_| {
		let _ = t.try_send(None);
	});
	dlg.connect_close_request(move |_| {
		let _ = tx.try_send(None);
		glib::Propagation::Proceed
	});
	w.navigate(&pane, Location::Handhelds);
	dialogs::add_escape(&dlg);
	dlg.present();
	let r = rx.recv().await.ok().flatten();
	dlg.destroy();
	r
}

async fn send_renamed(w: Window, from: PathBuf, to: Place) {
	let dialog = ProgressDialog::new(&w.win, "Copying 1 of 1", true);
	dialog.set_text(&format!("Copying {}", to.name()), "");
	let present = match exists(&w, &to).await {
		Ok(p) => p,
		Err(msg) => {
			dialog.close();
			dialogs::error(&w.win, &msg).await;
			return;
		}
	};
	if present {
		let q = transfer::replace_question(&to.name());
		if !dialogs::yes_no(&dialog.window, &q).await {
			dialog.close();
			return;
		}
	}
	let res = copy_one(&w, &Place::Computer(from), &to, &dialog, present).await;
	dialog.close();
	after_change(&w, &to, None);
	if let Err(msg) = res {
		dialogs::error(&w.win, &msg).await;
	}
}
