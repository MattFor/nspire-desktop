//! GUI tests: the whole app on a private Xvfb display against simulated handhelds (`nspire-sim` calculators
//! behind a test [`Backend`]), driven through its widgets and actions and, for real input, xdotool.
//! Screenshots go to `$NSPIRE_SHOTS` (default `<target>/tmp/gui-shots`).
//!
//! Run: `cargo test -p nspire-desktop --test gui`.

// A test binary without the libtest harness: clippy.toml's allow-unwrap-in-tests does not reach it.
#![allow(clippy::unwrap_used)]

mod apps;
mod calculator;
mod common;
mod compat;
mod compose;
mod dataquest;
mod datastats;
mod draw;
mod edge;
mod explorer;
mod files;
mod focus;
mod frame;
mod geometry;
mod graphs;
mod graphs3d;
mod hostile;
mod kept;
mod keyboard;
mod large;
mod limits;
mod lists;
mod lua;
mod notes;
mod numbers;
mod older;
mod physics;
mod print;
mod program;
mod pyeditor;
mod qa;
mod question;
mod session;
mod sheet;
mod slider;
mod statvars;
mod undo;
mod utilities;
mod ux;
mod walk;
mod window;
mod wizards;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use common::{Harness, check, find_button, giac, texts};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_desktop::backend::{Backend, Events};
use nspire_desktop::model::transfer::{Item, Place};
use nspire_desktop::model::{errors, names, osupdate, transfer};
use nspire_desktop::ui::editor::DocTab;
use nspire_desktop::ui::python;
use nspire_desktop::ui::{Location, Pane, Side, Window};
use nspire_doc::{Document, Edit, NewApp, PageId, PaneId};
use nspire_link::{Calculator, Device, Version};
use nspire_sim::{Model, SimCalculator};
use nspire_test::CpuInstant;
use nspire_update::test_server::{Route, Server};
use nspire_update::version_string;
use nspired::{ConnectError, DeviceEvent, DeviceState, DeviceSummary};

/// Simulated handhelds on made-up USB ports. In watch mode the hotplug stream comes from a channel and polling
/// finds nothing, as with the daemon running.
#[derive(Default)]
struct SimBackend {
	sims: Mutex<Vec<(String, SimCalculator, DeviceState)>>,
	watch: Mutex<Option<mpsc::Receiver<DeviceEvent>>>,
	watch_mode: bool,
	/// The OS update feed (a local test server).
	feed: Mutex<String>,
}

impl SimBackend {
	fn attach(&self, port: &str, sim: &SimCalculator) {
		self.attach_state(port, sim, DeviceState::Available);
	}

	fn attach_state(&self, port: &str, sim: &SimCalculator, state: DeviceState) {
		self.sims.lock().unwrap().push((port.into(), sim.clone(), state));
	}

	fn detach(&self, port: &str) {
		self.sims.lock().unwrap().retain(|(p, _, _)| p != port);
	}

	fn summary(port: &str, sim: &SimCalculator, state: DeviceState) -> DeviceSummary {
		let profile = sim.profile();
		DeviceSummary {
			id: None,
			port: port.into(),
			name: profile.usb_product_string.clone(),
			model: None,
			os_version: None,
			state,
			message: (state == DeviceState::PermissionDenied).then(|| nspired::permission_fix(port)),
			mount: None,
			product_id: profile.usb_product_id,
		}
	}
}

impl Backend for SimBackend {
	fn watch(&self) -> Result<Events, ConnectError> {
		match self.watch.lock().unwrap().take() {
			Some(rx) if self.watch_mode => Ok(Box::new(rx.into_iter().map(Ok))),
			_ => Err(ConnectError::NoDaemon),
		}
	}

	fn list(&self) -> Result<Vec<DeviceSummary>, ConnectError> {
		if self.watch_mode {
			return Ok(Vec::new());
		}
		Ok(self
			.sims
			.lock()
			.unwrap()
			.iter()
			.map(|(p, s, st)| Self::summary(p, s, *st))
			.collect())
	}

	fn open(&self, port: &str) -> Result<Box<dyn Calculator>, ConnectError> {
		let sim = self
			.sims
			.lock()
			.unwrap()
			.iter()
			.find(|(p, _, _)| p == port)
			.map(|(_, s, _)| s.clone())
			.ok_or(ConnectError::NoDevice)?;
		let t = sim.reopen().map_err(|e| ConnectError::Link(e.into()))?;
		Ok(Box::new(Device::connect(t)?))
	}

	fn poll_interval(&self) -> Duration {
		Duration::from_millis(100)
	}

	fn os_updates(&self) -> nspire_update::Client {
		nspire_update::Client::with_feed(&self.feed.lock().unwrap(), Duration::from_secs(5))
	}
}

struct Ctx<'a> {
	h: &'a Harness,
	w: Window,
	backend: Arc<SimBackend>,
	docs: PathBuf,
	sim: std::cell::RefCell<SimCalculator>,
	feed: Server,
}

const PORT: &str = "usb:1-9";

fn notes_doc() -> Vec<u8> {
	nspire_tns::notes("Getting Started", "Welcome to Nspire Desktop.").unwrap()
}

/// A Q&A Notes page as TI writes it: the question in `np:fmqatq`, the answer in `np:fmqata` (no `np:fmtxt`), shown
/// (`qah="0"`; `1` is Hide Answer).
fn qa_doc() -> Vec<u8> {
	let mut pkg = nspire_tns::Package::read(&nspire_tns::notes("", "Why?").unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
	let answer = "&lt;r2dtotree&gt;&lt;node name=&quot;1doc&quot;&gt;&lt;node name=&quot;1para&quot;&gt;&lt;node \
	              name=&quot;1rtline&quot;&gt;&lt;leaf name=&quot;1word&quot;&gt;Because.&lt;/leaf&gt;&lt;/node&gt;\
	              &lt;/node&gt;&lt;/node&gt;&lt;/r2dtotree&gt;";
	let xml = e.xml().unwrap().replace("np:fmtxt>", "np:fmqatq>").replace(
		"</np:fmqatq>",
		&format!("</np:fmqatq><np:fmqata qah=\"0\">{answer}</np:fmqata>"),
	);
	let header = e.cipher_header();
	e.set_xml(&xml, header).unwrap();
	pkg.write().unwrap()
}

fn read_only_doc() -> Vec<u8> {
	let mut doc = Document::new(NewApp::Calculator);
	for (page, app) in [
		(1, NewApp::Notes),
		(
			2,
			NewApp::PythonEditor {
				name: "locked.py".into(),
				source: "x = 1\n".into(),
			},
		),
		(3, NewApp::PythonShell),
	] {
		doc.apply(Edit::AddPage {
			at: PageId { problem: 0, page },
			app: Some(app),
		})
		.unwrap();
	}
	doc.apply(Edit::SetSetting {
		name: "readOnlyMode".into(),
		value: "1".into(),
	})
	.unwrap();
	doc.save().unwrap()
}

fn new_sim() -> SimCalculator {
	let sim = SimCalculator::new(Model::NspireCx2TCas.profile());
	sim.add_file("/School/hw.tns", &notes_doc()).unwrap();
	sim.add_file("/School/old.tns", b"old document").unwrap();
	sim.with_fs(|fs| fs.add_dir("/Physics", 0)).unwrap();
	sim
}

fn setup_files(docs: &Path) {
	std::fs::write(docs.join("Getting Started.tns"), notes_doc()).unwrap();
	std::fs::write(
		docs.join("Python Demo.tns"),
		nspire_tns::python_program("demo", "for i in range(3):\n    print(i)\n").unwrap(),
	)
	.unwrap();
	// TI's own size examples (ui-reference 2.2): 105543 B is 104 KB, 14534018 B is 14,194 KB.
	std::fs::write(docs.join("Lesson 1.tns"), vec![0u8; 105_543]).unwrap();
	std::fs::write(docs.join("Lesson 2.tns"), vec![0u8; 14_534_018]).unwrap();
	std::fs::write(docs.join("notes.txt"), b"plain text").unwrap();
	std::fs::create_dir_all(docs.join("examples/inner")).unwrap();
	std::fs::write(docs.join("examples/inner/deep.tns"), notes_doc()).unwrap();
}

fn names_of(p: &Pane) -> Vec<String> {
	p.rows().into_iter().map(|r| r.entry.name).collect()
}

fn computer_dir(p: &Pane) -> Option<PathBuf> {
	match p.location() {
		Location::Folder(Place::Computer(d)) => Some(d),
		_ => None,
	}
}

fn sizes(p: &Pane) -> Vec<(String, String)> {
	p.rows()
		.into_iter()
		.map(|r| {
			(
				r.entry.name,
				r.entry
					.size
					.map(nspire_desktop::model::format::size_kb)
					.unwrap_or_default(),
			)
		})
		.collect()
}

fn look_in_labels(p: &Pane) -> Vec<String> {
	let m = p.look_in.model().unwrap();
	(0..m.n_items())
		.filter_map(|i| {
			m.item(i)
				.and_downcast::<gtk::StringObject>()
				.map(|s| s.string().to_string())
		})
		.collect()
}

impl Ctx<'_> {
	fn sim(&self) -> SimCalculator {
		self.sim.borrow().clone()
	}

	/// Waits until `cond` holds, and then until the open page has its first layout: before it a page has no size,
	/// and every place in it the same window coordinates.
	fn wait(&self, what: &str, cond: impl FnMut() -> bool) -> Result<(), String> {
		self.h.wait(what, 20, cond)?;
		let laid_out = || {
			let tab = self.w.current_tab();
			tab.is_none_or(|t| !t.content.is_mapped() || t.content.height() > 0)
		};
		if laid_out() {
			return Ok(());
		}
		self.h.wait("the layout of the page", 20, laid_out)
	}

	fn go(&self, pane: &Pane, loc: Location) -> Result<(), String> {
		self.w.navigate(pane, loc.clone());
		self.wait("navigation", || pane.location() == loc)?;
		self.h.pump(200);
		Ok(())
	}

	fn select(&self, pane: &Pane, names: &[&str]) -> Result<(), String> {
		self.wait(&format!("rows {names:?}"), || {
			let rows = names_of(pane);
			names.iter().all(|n| rows.iter().any(|r| r == n))
		})?;
		pane.select_names(names);
		self.w.set_active(pane.side);
		check(pane.selected().len() == names.len(), || {
			format!("selected {:?}", pane.selected())
		})
	}

	fn connect(&self) -> Result<(), String> {
		self.backend.attach(PORT, &self.sim());
		self.wait("the handheld row", || self.w.selected_handheld().is_some())
	}

	fn handheld_root(&self) -> Location {
		Location::Folder(Place::Handheld {
			port: PORT.into(),
			path: "/".into(),
		})
	}

	fn handheld_at(&self, path: &str) -> Location {
		Location::Folder(Place::Handheld {
			port: PORT.into(),
			path: path.into(),
		})
	}
}

fn startup_layout(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	check(w.win.title().as_deref() == Some("Nspire Desktop"), || {
		format!("title {:?}", w.win.title())
	})?;
	check((w.win.default_width(), w.win.default_height()) == (1006, 704), || {
		"default size".into()
	})?;
	c.wait("computer rows", || names_of(&w.computer).len() >= 6)?;
	check(computer_dir(&w.computer).as_deref() == Some(c.docs.as_path()), || {
		"starts in XDG Documents".into()
	})?;
	let s = sizes(&w.computer);
	for (name, size) in [
		("Lesson 1.tns", "104 KB"),
		("Lesson 2.tns", "14,194 KB"),
		("examples", ""),
	] {
		check(s.iter().any(|(n, z)| n == name && z == size), || {
			format!("{name} {size} in {s:?}")
		})?;
	}
	check(names_of(&w.computer)[0] == "examples", || {
		"Name ▲: folders and files mixed, by name".into()
	})?;
	check(w.handheld.empty_text().as_deref() == Some(errors::NO_HANDHELD), || {
		format!("{:?}", w.handheld.empty_text())
	})?;
	check(
		!w.handheld.look_in.is_sensitive() && !w.handheld.gear.is_sensitive(),
		|| "handheld controls disabled".into(),
	)?;
	check(look_in_labels(&w.handheld) == ["No handheld selected"], || {
		format!("{:?}", look_in_labels(&w.handheld))
	})?;
	check(look_in_labels(&w.computer)[0] == "documents", || {
		format!("{:?}", look_in_labels(&w.computer))
	})?;
	check(!w.action_enabled("capture") && !w.action_enabled("install-os"), || {
		"handheld actions off".into()
	})?;
	c.h.shot("01-startup.png")?;
	Ok(())
}

fn sorting_and_filter(c: &Ctx) -> Result<(), String> {
	let p = &c.w.computer;
	p.view.sort_by_column(Some(&p.size_col), gtk::SortType::Ascending);
	c.h.pump(100);
	let n = names_of(p);
	check(
		n[0] == "examples" && n.last().map(String::as_str) == Some("Lesson 2.tns"),
		|| format!("size ▲ {n:?}"),
	)?;
	p.view.sort_by_column(Some(&p.size_col), gtk::SortType::Descending);
	c.h.pump(100);
	check(names_of(p)[0] == "Lesson 2.tns", || format!("size ▼ {:?}", names_of(p)))?;
	c.h.shot("02-sort-size-desc.png")?;
	p.view.sort_by_column(Some(&p.name_col), gtk::SortType::Ascending);
	WidgetExt::activate_action(&c.w.win, "win.filter", Some(&"ti".to_variant())).map_err(|e| e.to_string())?;
	c.h.pump(100);
	check(!names_of(p).contains(&"notes.txt".to_owned()), || {
		"TI content only hides notes.txt".into()
	})?;
	check(c.w.config.borrow().ti_only(), || "filter saved".into())?;
	WidgetExt::activate_action(&c.w.win, "win.filter", Some(&"all".to_variant())).map_err(|e| e.to_string())?;
	c.h.pump(100);
	check(names_of(p).contains(&"notes.txt".to_owned()), || {
		"all content shows notes.txt".into()
	})
}

fn navigation(c: &Ctx) -> Result<(), String> {
	let p = &c.w.computer;
	let row = p
		.rows()
		.into_iter()
		.find(|r| r.entry.name == "examples")
		.ok_or("examples")?;
	c.w.open_row(p, &row);
	c.wait("entering examples", || computer_dir(p) == Some(c.docs.join("examples")))?;
	c.wait("rows of examples", || names_of(p) == ["inner"])?;
	let li = look_in_labels(p);
	check(li[..2] == ["examples", "documents"], || format!("Look in chain {li:?}"))?;
	check(li.iter().any(|l| l == "Home") && li.iter().any(|l| l == "/"), || {
		format!("places {li:?}")
	})?;
	c.w.set_active(Side::Computer);
	c.w.activate("up");
	c.wait("up a level", || computer_dir(p).as_deref() == Some(c.docs.as_path()))?;
	c.go(p, Location::Folder(Place::Computer(c.docs.join("examples/inner"))))?;
	p.look_in.set_selected(2);
	c.wait("Look in pick", || computer_dir(p).as_deref() == Some(c.docs.as_path()))
}

fn new_folder_and_rename(c: &Ctx) -> Result<(), String> {
	let p = &c.w.computer;
	c.w.set_active(Side::Computer);
	c.w.activate("new-folder");
	c.wait("inline rename of the new folder", || p.rename_entry().is_some())?;
	check(c.docs.join("Folder").is_dir(), || "Folder created".into())?;
	let e = p.rename_entry().ok_or("entry")?;
	check(e.text() == "Folder", || format!("entry {:?}", e.text()))?;
	e.set_text("Lab");
	e.emit_activate();
	c.wait("rename to Lab", || {
		c.docs.join("Lab").is_dir() && names_of(p).contains(&"Lab".to_owned())
	})?;
	check(!c.docs.join("Folder").exists(), || "old name gone".into())?;
	// A refresh neither loses the rename of a new folder nor ends it with a half-typed name.
	c.w.activate("new-folder");
	let made = c.docs.join("Folder");
	c.wait("a second folder", || {
		if made.exists() {
			c.w.activate("refresh");
		}
		made.exists()
	})?;
	c.wait("inline rename after a refresh", || p.rename_entry().is_some())?;
	c.h.pump(200);
	p.rename_entry().ok_or("no rename after the refresh")?.set_text("La");
	c.w.activate("refresh");
	c.h.pump(300);
	c.wait("the rename goes on", || {
		p.rename_entry().is_some_and(|e| e.text() == "La")
	})?;
	check(made.is_dir() && !c.docs.join("La").exists(), || {
		"renamed by a refresh".into()
	})?;
	let e = p.rename_entry().ok_or("entry")?;
	e.set_text("Lab2");
	e.emit_activate();
	c.wait("rename to Lab2", || c.docs.join("Lab2").is_dir())?;
	std::fs::remove_dir(c.docs.join("Lab2")).map_err(|e| e.to_string())?;
	c.w.activate("refresh");
	c.wait("rows", || !names_of(p).contains(&"Lab2".to_owned()))
}

/// A refresh in the middle of a rename far down a long list keeps the entry in view, with its text.
fn rename_in_a_long_list(c: &Ctx) -> Result<(), String> {
	let p = &c.w.computer;
	let (home, dir) = (p.location(), c.docs.join("long"));
	std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
	for i in 10..90 {
		std::fs::write(dir.join(format!("f{i}.tns")), notes_doc()).map_err(|e| e.to_string())?;
	}
	c.go(p, Location::Folder(Place::Computer(dir.clone())))?;
	c.wait("rows", || names_of(p).len() == 80)?;
	c.select(p, &["f85.tns"])?;
	c.w.activate("rename");
	c.wait("rename entry", || p.rename_entry().is_some())?;
	p.rename_entry().ok_or("entry")?.set_text("half");
	c.w.activate("refresh");
	c.h.pump(300);
	c.wait("the rename goes on", || {
		p.rename_entry().is_some_and(|e| e.text() == "half" && e.is_mapped())
	})?;
	let e = p.rename_entry().ok_or("entry")?;
	e.set_text("whole.tns");
	e.emit_activate();
	c.wait("renamed", || {
		dir.join("whole.tns").is_file() && !dir.join("f85.tns").exists()
	})?;
	c.go(p, home)?;
	std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
	c.w.activate("refresh");
	c.wait("rows", || !names_of(p).contains(&"long".to_owned()))
}

fn copy_paste_same_folder(c: &Ctx) -> Result<(), String> {
	let p = &c.w.computer;
	c.select(p, &["Getting Started.tns"])?;
	c.w.activate("copy");
	check(c.w.action_enabled("paste"), || "paste enabled after copy".into())?;
	c.w.activate("paste");
	c.wait("Copy of …", || c.docs.join("Copy of Getting Started.tns").exists())?;
	c.w.activate("paste");
	c.wait("Copy (2) of …", || {
		c.docs.join("Copy (2) of Getting Started.tns").exists()
	})?;
	c.wait("rows", || {
		names_of(p).contains(&"Copy (2) of Getting Started.tns".to_owned())
	})
}

fn rename_clash(c: &Ctx) -> Result<(), String> {
	let p = &c.w.computer;
	c.select(p, &["Copy (2) of Getting Started.tns"])?;
	c.w.activate("rename");
	c.wait("rename entry", || p.rename_entry().is_some())?;
	let e = p.rename_entry().ok_or("entry")?;
	e.set_text("Getting Started.tns");
	e.emit_activate();
	let text = c.h.answer("Error", "OK")?;
	check(text.contains(names::NAME_EXISTS), || text.clone())
}

fn delete_to_trash(c: &Ctx) -> Result<(), String> {
	let p = &c.w.computer;
	c.select(p, &["Copy (2) of Getting Started.tns"])?;
	c.w.activate("delete");
	let text = c.h.answer("Warning", "Yes")?;
	check(
		text.contains("Are you sure you want to delete \"Copy (2) of Getting Started.tns\"?"),
		|| text.clone(),
	)?;
	c.wait("file gone", || !c.docs.join("Copy (2) of Getting Started.tns").exists())?;
	let trash =
		c.h.home
			.join(".local/share/Trash/files/Copy (2) of Getting Started.tns");
	check(trash.exists(), || format!("in the trash: {}", trash.display()))
}

fn hotplug_and_browse(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	c.connect()?;
	c.wait("handheld row", || w.handheld_labels() == ["TI-Nspire CX II CAS"])?;
	check(w.handheld.empty_text().is_none(), || {
		"no empty text with a handheld".into()
	})?;
	check(look_in_labels(&w.handheld) == ["Connected Handhelds"], || {
		format!("{:?}", look_in_labels(&w.handheld))
	})?;
	check(w.action_enabled("capture") && w.action_enabled("install-os"), || {
		"handheld actions on".into()
	})?;
	c.h.shot("03-handheld-connected.png")?;
	let row = w.handheld.rows().into_iter().next().ok_or("row")?;
	w.open_row(&w.handheld, &row);
	c.wait("handheld root", || w.handheld.location() == c.handheld_root())?;
	c.wait("root rows", || names_of(&w.handheld) == ["Physics", "School"])?;
	c.go(&w.handheld, c.handheld_at("/School"))?;
	c.wait("School rows", || names_of(&w.handheld) == ["hw.tns", "old.tns"])?;
	let s = sizes(&w.handheld);
	check(s.iter().any(|(n, z)| n == "old.tns" && z == "1 KB"), || {
		format!("{s:?}")
	})?;
	check(
		look_in_labels(&w.handheld) == ["School", "TI-Nspire CX II CAS", "Connected Handhelds"],
		|| format!("{:?}", look_in_labels(&w.handheld)),
	)?;
	c.h.shot("04-handheld-folder.png")?;
	w.set_active(Side::Handheld);
	w.activate("up");
	c.wait("up to the root", || w.handheld.location() == c.handheld_root())?;
	w.activate("up");
	c.wait("up to the handheld list", || {
		w.handheld.location() == Location::Handhelds
	})?;
	c.backend.detach(PORT);
	c.wait("unplug", || {
		w.handheld.empty_text().as_deref() == Some(errors::NO_HANDHELD)
	})?;
	check(w.selected_handheld().is_none(), || {
		"nothing selected after unplug".into()
	})?;
	c.connect()
}

fn send_and_replace(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	c.go(&w.handheld, c.handheld_at("/School"))?;
	c.select(&w.computer, &["Getting Started.tns"])?;
	w.activate("copy");
	w.set_active(Side::Handheld);
	w.activate("paste");
	let want = notes_doc();
	c.wait("sent to the handheld", || {
		c.sim().file("/School/Getting Started.tns").as_deref() == Some(&want[..])
	})?;
	c.wait("handheld rows", || {
		names_of(&w.handheld).contains(&"Getting Started.tns".to_owned())
	})?;
	w.set_active(Side::Handheld);
	w.activate("paste");
	let text = c.h.answer("Warning", "Yes")?;
	check(
		text.contains(&transfer::replace_question("Getting Started.tns")),
		|| text.clone(),
	)?;
	c.wait("transfer done", || {
		c.h.window("Copying 1 of 1").is_none() && c.h.window("Preparing to Transfer").is_none()
	})?;
	// Cancel at the replace prompt ends with TI's message.
	w.activate("paste");
	c.h.answer("Warning", "Cancel")?;
	let text = c.h.answer("Information", "OK")?;
	check(text.contains(transfer::CANCELED), || text.clone())
}

fn unsupported_skipped(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	c.select(&w.computer, &["notes.txt"])?;
	w.activate("copy");
	w.set_active(Side::Handheld);
	w.activate("paste");
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("Only TI-Nspire\u{2122} (.tns) files may be sent"), || {
		text.clone()
	})?;
	check(c.sim().file("/School/notes.txt").is_none(), || "not sent".into())
}

/// A document named like the one that ends Press-to-Test is never sent: the driver's `Device` refuses it.
fn exit_test_mode_refused(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	std::fs::write(c.docs.join("Exit Test Mode.tns"), notes_doc()).unwrap();
	w.set_active(Side::Computer);
	w.activate("refresh");
	c.select(&w.computer, &["Exit Test Mode.tns"])?;
	w.activate("copy");
	w.set_active(Side::Handheld);
	w.activate("paste");
	c.h.dialog("Error", 20)?;
	c.h.shot("05-exit-test-mode-refused.png")?;
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("Press-to-Test"), || text.clone())?;
	std::fs::remove_file(c.docs.join("Exit Test Mode.tns")).unwrap();
	check(c.sim().file("/School/Exit Test Mode.tns").is_none(), || {
		"not sent".into()
	})
}

fn receive_from_handheld(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	c.select(&w.handheld, &["hw.tns"])?;
	w.activate("copy");
	w.set_active(Side::Computer);
	w.activate("paste");
	c.wait("received", || {
		std::fs::read(c.docs.join("hw.tns")).ok() == Some(notes_doc())
	})?;
	// A folder: walked, created and filled on the computer.
	c.go(&w.handheld, c.handheld_root())?;
	c.select(&w.handheld, &["School"])?;
	w.activate("copy");
	w.set_active(Side::Computer);
	w.activate("paste");
	// The file exists before its bytes are all written.
	c.wait("folder received", || {
		std::fs::read(c.docs.join("School/old.tns")).ok().as_deref() == Some(&b"old document"[..])
	})
}

fn drops(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let doc = Item {
		place: Place::Computer(c.docs.join("Python Demo.tns")),
		is_dir: false,
	};
	let physics = Place::Handheld {
		port: PORT.into(),
		path: "/Physics".into(),
	};
	check(w.drop_items(vec![doc.clone()], physics), || "drop accepted".into())?;
	c.wait("dropped onto a folder", || {
		c.sim().file("/Physics/Python Demo.tns").is_some()
	})?;
	let os = Item {
		place: Place::Computer(c.h.home.join("downloads/os.tcc2")),
		is_dir: false,
	};
	check(
		!w.drop_items(
			vec![os, doc.clone()],
			Place::Handheld {
				port: PORT.into(),
				path: "/".into(),
			},
		),
		|| "refused".into(),
	)?;
	let text = c.h.answer("Error", "OK")?;
	check(text.contains(transfer::OS_ALONE), || text.clone())?;
	// Dropping where the items already are does nothing.
	check(!w.drop_items(vec![doc], Place::Computer(c.docs.clone())), || {
		"ignored".into()
	})?;
	// Files from the file manager arrive as a GdkFileList.
	let list = gdk::FileList::from_array(&[gtk::gio::File::for_path(c.docs.join("Getting Started.tns"))]);
	let target = Place::Handheld {
		port: PORT.into(),
		path: "/Physics".into(),
	};
	check(w.drop_value(&list.to_value(), target), || "file list drop".into())?;
	c.wait("file-manager drop", || {
		c.sim().file("/Physics/Getting Started.tns").is_some()
	})
}

fn handheld_file_ops(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let p = &w.handheld;
	c.go(p, c.handheld_at("/School"))?;
	w.set_active(Side::Handheld);
	w.activate("new-folder");
	c.wait("inline rename on the handheld", || p.rename_entry().is_some())?;
	let e = p.rename_entry().ok_or("entry")?;
	e.set_text("Unit1");
	e.emit_activate();
	c.wait("folder on the handheld", || {
		c.sim().with_fs(|fs| fs.exists("/School/Unit1"))
	})?;
	// The rename's reload has landed (and selected Unit1) before the next selection.
	c.wait("rows", || names_of(p).contains(&"Unit1".to_owned()))?;
	c.select(p, &["old.tns"])?;
	w.activate("rename");
	c.wait("rename entry", || p.rename_entry().is_some())?;
	let e = p.rename_entry().ok_or("entry")?;
	e.set_text("older");
	e.emit_activate();
	c.wait("renamed with .tns kept", || c.sim().file("/School/older.tns").is_some())?;
	c.wait("rows", || names_of(p).contains(&"older.tns".to_owned()))?;
	c.select(p, &["older.tns", "Unit1"])?;
	w.activate("delete");
	let text = c.h.answer("Warning", "Yes")?;
	check(
		text.contains("Are you sure you want to PERMANENTLY delete these files?"),
		|| text.clone(),
	)?;
	c.wait("deleted on the handheld", || {
		c.sim().file("/School/older.tns").is_none() && !c.sim().with_fs(|fs| fs.exists("/School/Unit1"))
	})?;
	// Copy within the handheld: a paste into the same folder makes a copy.
	c.wait("rows", || names_of(p).contains(&"hw.tns".to_owned()))?;
	c.select(p, &["hw.tns"])?;
	w.activate("copy");
	w.activate("paste");
	c.wait("copy on the handheld", || {
		c.sim().file("/School/Copy of hw.tns").is_some()
	})
}

fn capture(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	// Ctrl+J is TI's Capture Page; handheld capture has no key, as in TI.
	check(
		w.win
			.application()
			.is_some_and(|a| a.accels_for_action("win.capture").is_empty()),
		|| "a key for Capture Selected Handheld".into(),
	)?;
	w.activate("capture");
	c.wait("a capture of the handheld", || w.captures.count() == 1)?;
	check(w.toast_visible(), || "Screen Capture taken. View it.".into())?;
	let caption = &w.captures.captions()[0];
	check(caption.ends_with(" Image001") && caption.len() == 19, || {
		caption.clone()
	})?;
	let formats = w.win.clipboard().formats();
	check(formats.contains_type(gdk::Texture::static_type()), || {
		format!("clipboard {formats}")
	})?;
	c.h.shot("05-capture-toast.png")?;
	w.activate("capture");
	c.wait("second capture", || w.captures.count() == 2)?;
	w.activate("capture-window");
	c.wait("capture window", || w.captures.window().is_visible())?;
	check(!w.toast_visible(), || "View it. hides the popup".into())?;
	check(w.captures.counter_text() == "2 of 2", || w.captures.counter_text())?;
	c.h.shot("06-capture-window.png")?;
	let cap = w.captures.window().clone();
	cap.activate_action("cap.prev", None).map_err(|e| e.to_string())?;
	check(w.captures.counter_text() == "1 of 2", || w.captures.counter_text())?;
	cap.activate_action("cap.single", None).map_err(|e| e.to_string())?;
	check(w.captures.single_view(), || "single view".into())?;
	c.h.shot("07-capture-single.png")?;
	cap.activate_action("cap.border", None).map_err(|e| e.to_string())?;
	check(w.captures.current_has_border() == Some(false), || {
		"border removed".into()
	})?;
	cap.activate_action("cap.thumbs", None).map_err(|e| e.to_string())?;
	let out = c.h.home.join("pictures");
	let (caps, one) = (w.captures.clone(), out.join("one"));
	let saved = save_capture(c, async move { caps.save_one_to(0, &one).await })?;
	check(saved, || "saved one".into())?;
	let png = std::fs::read(out.join("one.png")).map_err(|e| e.to_string())?;
	check(&png[1..4] == b"PNG", || "PNG by default".into())?;
	// Remove Border applies to saved images: 320 × 240 instead of 330 × 250.
	check(u32::from_be_bytes([png[16], png[17], png[18], png[19]]) == 320, || {
		"unbordered width".into()
	})?;
	// The name gets its extension after the dialog, so the file of the whole name is asked about here.
	let (caps, again) = (w.captures.clone(), out.join("one"));
	std::fs::write(out.join("one.png"), "the user's").map_err(|e| e.to_string())?;
	glib::spawn_future_local(async move {
		caps.save_one_to(0, &again).await;
	});
	let text = c.h.answer("Warning", "No")?;
	let kept = std::fs::read(out.join("one.png")).is_ok_and(|b| b == b"the user's");
	check(kept && text.contains("File \"one.png\" already present."), || {
		format!("kept: {kept}; {text}")
	})?;
	let folder = out.join("11-17-2026 Image");
	let (caps, f1) = (w.captures.clone(), folder.clone());
	let ok = save_capture(c, async move { caps.save_into(&f1, &[0, 1]).await })?;
	check(ok, || "saved into a folder".into())?;
	for f in ["11-17-2026 Image 001.png", "11-17-2026 Image 002.png"] {
		check(folder.join(f).exists(), || format!("{f} saved"))?;
	}
	// Saving again asks to replace: Replace All.
	let caps = w.captures.clone();
	let f2 = folder.clone();
	glib::spawn_future_local(async move {
		caps.save_into(&f2, &[0, 1]).await;
	});
	let text = c.h.answer("Warning", "Replace All")?;
	check(
		text.contains("File \"11-17-2026 Image 001.png\" already present.  Do you wish to replace it?"),
		|| text.clone(),
	)?;
	w.config
		.borrow_mut()
		.set_capture_format(nspire_desktop::model::capture::Format::Jpeg);
	let (caps, two) = (w.captures.clone(), out.join("two"));
	let ok = save_capture(c, async move { caps.save_one_to(1, &two).await })?;
	check(
		ok && std::fs::read(out.join("two.jpg")).is_ok_and(|b| b[..2] == [0xFF, 0xD8]),
		|| "JPEG".into(),
	)?;
	let (caps, gif) = (w.captures.clone(), out.join("two.gif"));
	let ok = save_capture(c, async move { caps.save_one_to(1, &gif).await })?;
	check(
		ok && std::fs::read(out.join("two.gif")).is_ok_and(|b| b.starts_with(b"GIF89a")),
		|| "GIF by its extension".into(),
	)?;
	w.config
		.borrow_mut()
		.set_capture_format(nspire_desktop::model::capture::Format::Png);
	let text_err = {
		let caps = w.captures.clone();
		let bad = out.join("x.bmp");
		glib::spawn_future_local(async move {
			caps.save_one_to(0, &bad).await;
		});
		c.h.answer("Error Saving ScreenShot(s)", "OK")?
	};
	check(text_err.contains(".bmp is not supported."), || text_err.clone())?;
	cap.activate_action("cap.close", None).map_err(|e| e.to_string())?;
	c.wait("capture window hidden", || !cap.is_visible())?;
	check(w.captures.count() == 2, || "captures stay after Close".into())
}

/// Runs a capture save. A failed save waits on an error dialog: close it and fail with its text at once.
fn save_capture(c: &Ctx, save: impl std::future::Future<Output = bool> + 'static) -> Result<bool, String> {
	const ERROR: &str = "Error Saving ScreenShot(s)";
	let done = std::rc::Rc::new(std::cell::Cell::new(None));
	let d = done.clone();
	glib::spawn_future_local(async move { d.set(Some(save.await)) });
	c.wait("the save", || done.get().is_some() || c.h.window(ERROR).is_some())?;
	match done.get() {
		Some(ok) => Ok(ok),
		None => Err(format!("{ERROR}: {}", c.h.answer(ERROR, "OK")?)),
	}
}

fn os_install(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let ext = c.sim().profile().os_extension;
	let installed = c.sim().os_version();
	let newer = Version {
		build: installed.build + 1,
		..installed
	};
	let dl = c.h.home.join("downloads");
	let wrong_ext = if ext == ".tcc2" { ".tco2" } else { ".tcc2" };
	std::fs::write(
		dl.join(format!("wrong{wrong_ext}")),
		nspire_sim::os_image(wrong_ext, newer, 64),
	)
	.unwrap();
	let root = Place::Handheld {
		port: PORT.into(),
		path: "/".into(),
	};
	let os_item = |name: &str| Item {
		place: Place::Computer(dl.join(name)),
		is_dir: false,
	};
	check(
		w.drop_items(vec![os_item(&format!("wrong{wrong_ext}"))], root.clone()),
		|| "drop".into(),
	)?;
	let text = c.h.answer("Error", "OK")?;
	check(text.contains(osupdate::WRONG_TYPE), || text.clone())?;
	// Offline Check for OS Update finds the newer image in the OS folder.
	std::fs::write(dl.join(format!("new{ext}")), nspire_sim::os_image(&ext, newer, 4096)).unwrap();
	w.set_active(Side::Handheld);
	w.activate("check-os-update");
	let text = c.h.answer("Check for OS Update", "Continue")?;
	check(text.contains("A newer version of the OS"), || text.clone())?;
	let text = c.h.answer("Warning", "Yes")?;
	check(
		text.contains("You are about to upgrade your handheld operating system."),
		|| text.clone(),
	)?;
	let text = c.h.answer("Information", "OK")?;
	check(text.contains("successfully transferred"), || text.clone())?;
	check(c.sim().installed_os_images().len() == 1, || "image installed".into())?;
	// The handheld reboots: replug a fresh one for the remaining tests.
	c.backend.detach(PORT);
	c.wait("gone", || w.selected_handheld().is_none())?;
	*c.sim.borrow_mut() = new_sim();
	Ok(())
}

fn info_and_about(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	c.connect()?;
	w.activate("handheld-info");
	let (dlg, text) = c.h.dialog("Handheld Information", 10)?;
	for field in [
		"Device Type",
		"Device ID",
		"OS Version",
		"Boot1 Version",
		"Storage Capacity",
		"Battery Status",
		"OS File Type",
	] {
		check(text.contains(field), || format!("{field} missing: {text}"))?;
	}
	c.h.shot("08-handheld-info.png")?;
	dlg.close();
	let status = texts(w.win.upcast_ref()).join("|");
	check(
		status.contains("Handheld: TI-Nspire CX II CAS") && status.contains("Battery: "),
		|| status.clone(),
	)?;
	about(c)?;
	w.activate("preferences");
	let (prefs, text) = c.h.dialog("Preferences", 10)?;
	check(text.contains("Screen capture format:"), || text.clone())?;
	c.h.shot("10-preferences.png")?;
	prefs.close();
	Ok(())
}

/// Help ▸ About names the author, links the project and Ko-fi without a click, has the licence, and closes with
/// Escape.
fn about(c: &Ctx) -> Result<(), String> {
	fn links(w: &gtk::Widget, out: &mut Vec<(String, String)>) {
		if let Some(l) = w.downcast_ref::<gtk::LinkButton>()
			&& l.is_mapped()
		{
			out.push((l.label().unwrap_or_default().into(), l.uri().into()));
		}
		let mut c = w.first_child();
		while let Some(ch) = c {
			links(&ch, out);
			c = ch.next_sibling();
		}
	}
	c.w.activate("about");
	let (dlg, text) = c.h.dialog("About Nspire Desktop", 10)?;
	for want in [
		"Made by MattFor",
		env!("CARGO_PKG_VERSION"),
		"MIT licence",
		"Lua 5.1.5",
		"Chipmunk 5.3.4",
		"not affiliated with or endorsed by Texas Instruments",
		"Giac",
		"MicroPython",
	] {
		check(text.contains(want), || format!("no {want:?} in {text}"))?;
	}
	let mut found = Vec::new();
	links(dlg.upcast_ref(), &mut found);
	let want = [
		("Project page", "https://github.com/MattFor/nspire-desktop"),
		("Support on Ko-fi", "https://ko-fi.com/mattfor"),
	]
	.map(|(l, u)| (l.to_owned(), u.to_owned()));
	check(found == want, || format!("{found:?}"))?;
	c.h.shot("09-about.png")?;
	let licence = frame::find_type(dlg.upcast_ref(), "GtkExpander").and_downcast::<gtk::Expander>();
	licence.ok_or("no licence")?.set_expanded(true);
	c.wait("the licence", || {
		texts(dlg.upcast_ref())
			.join("\n")
			.contains("Permission is hereby granted")
	})?;
	c.h.shot("09-about-licence.png")?;
	c.h.focus(&dlg)?;
	c.h.pump(100);
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("About closed", || c.h.window("About Nspire Desktop").is_none())
}

fn preview(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let p = &w.computer;
	c.go(p, Location::Folder(Place::Computer(c.docs.clone())))?;
	let row = p
		.rows()
		.into_iter()
		.find(|r| r.entry.name == "Python Demo.tns")
		.ok_or("doc row")?;
	w.open_row(p, &row);
	c.wait("document tab", || w.document_titles() == ["Python Demo"])?;
	check(w.win.title().as_deref() == Some("Python Demo - Nspire Desktop"), || {
		format!("{:?}", w.win.title())
	})?;
	// A hidden Page Sorter is filled when it shows.
	w.show_toolbox("sorter");
	let all = texts(w.win.upcast_ref()).join("\n");
	w.show_toolbox("explorer");
	check(all.contains("1.1  Python"), || "Page Sorter".into())?;
	let src = w
		.current_tab()
		.and_then(|t| t.python_view())
		.map(|v| v.source())
		.unwrap_or_default();
	check(src.contains("for i in range(3):"), || src.clone())?;
	c.h.shot("11-open-python.png")?;
	check(w.action_enabled("save-to-handheld"), || {
		"Save to Handheld enabled".into()
	})?;
	// File ▸ Save to Handheld...: TI's dialog, the only handheld preselected, Save sends the document.
	w.activate("save-to-handheld");
	let (dlg, text) = c.h.dialog("Save to Handheld", 10)?;
	check(text.contains("Document name:"), || text.clone())?;
	c.h.wait("the handheld in the dialog", 10, || {
		texts(dlg.upcast_ref()).iter().any(|t| t == "TI-Nspire CX II CAS")
	})?;
	c.h.shot("15-save-to-handheld.png")?;
	common::find_button(dlg.upcast_ref(), "Save")
		.ok_or("Save button")?
		.emit_clicked();
	c.wait("saved to the handheld", || c.sim().file("/Python Demo.tns").is_some())?;
	w.activate("close-document");
	c.wait("tab closed", || w.document_titles().is_empty())?;
	check(w.win.title().as_deref() == Some("Nspire Desktop"), || {
		"title back".into()
	})?;
	// From the handheld (double-click on a handheld document).
	c.go(&w.handheld, c.handheld_at("/School"))?;
	c.wait("rows", || names_of(&w.handheld).contains(&"hw.tns".to_owned()))?;
	let row = w
		.handheld
		.rows()
		.into_iter()
		.find(|r| r.entry.name == "hw.tns")
		.ok_or("hw row")?;
	w.open_row(&w.handheld, &row);
	c.wait("document from the handheld", || w.document_titles() == ["hw"])?;
	let text = w
		.current_tab()
		.and_then(|t| t.notes_view())
		.map(|v| v.text())
		.unwrap_or_default();
	check(text.contains("Welcome to Nspire Desktop."), || text.clone())?;
	c.h.shot("12-open-notes.png")?;
	w.activate("close-document");
	check(
		c.w.config
			.borrow()
			.recent()
			.first()
			.is_some_and(|r| r.ends_with("Python Demo.tns")),
		|| "recent".into(),
	)
}

fn real_input(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let p = &w.computer;
	c.go(p, Location::Folder(Place::Computer(c.docs.clone())))?;
	c.wait("rows", || names_of(p).contains(&"examples".to_owned()))?;
	// Double-click the "examples" row with the pointer.
	let label = find_label(p.view.upcast_ref(), "examples").ok_or("examples label")?;
	let pt = label
		.compute_point(&w.win, &gtk::graphene::Point::new(10.0, 5.0))
		.ok_or("label position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&[
		"mousemove",
		&x.to_string(),
		&y.to_string(),
		"click",
		"--repeat",
		"2",
		"--delay",
		"80",
		"1",
	])?;
	c.wait("double-click enters the folder", || {
		computer_dir(p) == Some(c.docs.join("examples"))
	})?;
	// Keys go to the X input focus, which a closed dialog may have taken away.
	c.h.focus(&c.w.win)?;
	// F2 on the explorer starts a rename; Escape cancels it.
	c.wait("rows", || names_of(p) == ["inner"])?;
	// Click the row, as a user selects it before pressing F2.
	c.h.pump(200);
	let label = find_label(p.view.upcast_ref(), "inner").ok_or("inner label")?;
	let pt = label
		.compute_point(&w.win, &gtk::graphene::Point::new(10.0, 5.0))
		.ok_or("label position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"])?;
	c.wait("click selects the row", || p.selected().len() == 1)?;
	c.h.xdotool(&["key", "F2"])?;
	c.wait("F2 rename", || p.rename_entry().is_some())?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("Escape cancels", || p.rename_entry().is_none())?;
	check(c.docs.join("examples/inner").is_dir(), || "unchanged".into())?;
	let menu = ux::key_open_menu(c)?;
	c.h.shot("13-menu-file.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("Escape closes the menu", || !menu.is_visible())
}

fn find_check(w: &gtk::Widget, text: &str) -> Option<gtk::CheckButton> {
	if let Some(b) = w
		.downcast_ref::<gtk::CheckButton>()
		.filter(|b| b.label().as_deref() == Some(text))
	{
		return Some(b.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(f) = find_check(&ch, text) {
			return Some(f);
		}
		c = ch.next_sibling();
	}
	None
}

fn os_update_online(c: &Ctx) -> Result<(), String> {
	let (w, s) = (&c.w, &c.feed);
	let installed = c.sim().os_version();
	let name = |v: Version| format!("TI-NspireCXIICAS-{}.tcc2", version_string(v));
	let serve = |v: Version| {
		let json = format!("{{\"tcc2\": \"{}\"}}", version_string(v));
		s.route("/version", Route::file(json.into_bytes(), Some("version.json")));
		s.route(
			"/tcc2",
			Route::file(nspire_sim::os_image(".tcc2", v, 4096), Some(&name(v))),
		);
	};
	serve(installed);
	w.set_active(Side::Handheld);
	w.activate("check-os-update");
	let text = c.h.answer("Check for OS Update", "OK")?;
	check(
		text.contains("Your TI-Nspire CX II CAS operating system is up to date."),
		|| text.clone(),
	)?;
	// A newer OS: TI's licence first; Cancel downloads nothing and records nothing.
	let newer = Version {
		patch: installed.patch + 1,
		build: 10,
		..installed
	};
	serve(newer);
	w.activate("check-os-update");
	let text = c.h.answer("Check for OS Update", "Continue")?;
	check(
		text.contains(&format!(
			"A newer version of the OS ({}) is available.",
			version_string(newer)
		)),
		|| text.clone(),
	)?;
	let (lic, text) = c.h.dialog("License Agreement", 10)?;
	let terms = nspire_update::CX_II_LICENSE;
	for part in [terms.name, terms.summary, &name(newer)] {
		check(text.contains(part), || format!("{part:?} missing: {text}"))?;
	}
	let cont = common::find_button(lic.upcast_ref(), "Continue").ok_or("Continue")?;
	check(!cont.is_sensitive(), || "Continue waits for an explicit accept".into())?;
	common::find_button(lic.upcast_ref(), "Cancel")
		.ok_or("Cancel")?
		.emit_clicked();
	c.h.pump(300);
	let accepted = c.h.home.join(".config/nspire/ti-licenses-accepted");
	check(!s.requests().iter().any(|r| r.starts_with("GET /tcc2")), || {
		format!("{:?}", s.requests())
	})?;
	check(!accepted.exists(), || "no acceptance recorded".into())?;
	// Accept: download, then the install flow and its checks.
	w.activate("check-os-update");
	c.h.answer("Check for OS Update", "Continue")?;
	let (lic, _) = c.h.dialog("License Agreement", 10)?;
	find_check(lic.upcast_ref(), "I accept the terms of the license agreement.")
		.ok_or("accept")?
		.set_active(true);
	c.h.shot("16-license.png")?;
	common::find_button(lic.upcast_ref(), "Continue")
		.ok_or("Continue")?
		.emit_clicked();
	let text = c.h.answer("Warning", "Yes")?;
	check(text.contains("You are about to upgrade"), || text.clone())?;
	c.h.answer("Information", "OK")?;
	check(c.sim().installed_os_images().len() == 1, || "installed".into())?;
	let recorded = std::fs::read_to_string(&accepted).unwrap_or_default();
	check(recorded.lines().any(|l| l == terms.id), || recorded.clone())?;
	check(c.h.home.join(".cache/nspire/os").join(name(newer)).exists(), || {
		"kept in the cache".into()
	})?;
	c.backend.detach(PORT);
	c.wait("rebooted", || w.selected_handheld().is_none())?;
	*c.sim.borrow_mut() = new_sim();
	c.connect()?;
	// Cancel while the download hangs: the dialog goes at once (the licence is not asked again).
	let newest = Version { build: 11, ..newer };
	serve(newest);
	w.activate("check-os-update");
	let (offer, _) = c.h.dialog("Check for OS Update", 20)?;
	s.route("/tcc2", Route::Stall);
	common::find_button(offer.upcast_ref(), "Continue")
		.ok_or("Continue")?
		.emit_clicked();
	c.h.answer("Downloading OS Update", "Cancel")?;
	let text = c.h.answer("Information", "OK")?;
	check(text.contains(transfer::CANCELED), || text.clone())?;
	check(c.sim().installed_os_images().is_empty(), || "nothing installed".into())?;
	// No feed: the newest local image (the cached download) is offered; with none, TI's Connection Error.
	*c.backend.feed.lock().unwrap() = "http://127.0.0.1:9/".into();
	w.activate("check-os-update");
	let text = c.h.answer("Check for OS Update", "Close")?;
	check(text.contains(&version_string(newer)), || text.clone())?;
	std::fs::remove_file(c.h.home.join(".cache/nspire/os").join(name(newer))).map_err(|e| e.to_string())?;
	std::fs::remove_file(c.h.home.join("downloads/new.tcc2")).map_err(|e| e.to_string())?;
	w.activate("check-os-update");
	let text = c.h.answer("Connection Error", "Close")?;
	check(text.contains("Cannot connect to the update web site."), || text.clone())?;
	*c.backend.feed.lock().unwrap() = s.url();
	Ok(())
}

fn drag_out(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	c.go(&w.handheld, c.handheld_root())?;
	c.select(&w.handheld, &["School"])?;
	let content = w.drag_content(&w.handheld.selected()).ok_or("no drag content")?;
	check(content.formats().contain_mime_type("text/uri-list"), || {
		format!("{}", content.formats())
	})?;
	// What a file manager's drop asks for: the files are copied from the handheld only now.
	let out = gio::MemoryOutputStream::new_resizable();
	glib::MainContext::default()
		.block_on(content.write_mime_type_future("text/uri-list", &out, glib::Priority::DEFAULT))
		.map_err(|e| e.to_string())?;
	out.close(None::<&gio::Cancellable>).map_err(|e| e.to_string())?;
	let text = String::from_utf8(out.steal_as_bytes().to_vec()).map_err(|e| e.to_string())?;
	let paths: Vec<PathBuf> = text.lines().filter_map(|u| gio::File::for_uri(u).path()).collect();
	check(
		paths.len() == 1 && paths[0].starts_with(c.h.home.join("runtime")),
		|| text.clone(),
	)?;
	check(
		std::fs::read(paths[0].join("hw.tns")).ok() == c.sim().file("/School/hw.tns"),
		|| "hw.tns copied".into(),
	)
}

fn find_label(w: &gtk::Widget, text: &str) -> Option<gtk::Widget> {
	if w.downcast_ref::<gtk::Label>().is_some_and(|l| l.label() == text) {
		return Some(w.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(f) = find_label(&ch, text) {
			return Some(f);
		}
		c = ch.next_sibling();
	}
	None
}

fn permission_denied(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	c.backend.detach(PORT);
	c.wait("gone", || w.selected_handheld().is_none())?;
	let sim = new_sim();
	c.backend.attach_state("usb:3-1", &sim, DeviceState::PermissionDenied);
	c.wait("udev fix shown", || {
		w.handheld
			.empty_text()
			.is_some_and(|t| t.contains("udev") && t.contains("usb:3-1"))
	})?;
	let page = texts(w.win.upcast_ref()).join("\n");
	check(page.contains("sudo udevadm control --reload-rules"), || {
		format!("the full fix on the Handheld page: {page}")
	})?;
	c.h.shot("14-permission-denied.png")?;
	c.backend.detach("usb:3-1");
	c.wait("empty again", || {
		w.handheld.empty_text().as_deref() == Some(errors::NO_HANDHELD)
	})
}

fn watch_stream(c: &Ctx) -> Result<(), String> {
	let (tx, rx) = mpsc::channel();
	let backend = Arc::new(SimBackend {
		watch: Mutex::new(Some(rx)),
		watch_mode: true,
		..SimBackend::default()
	});
	let sim = new_sim();
	backend.attach("usb:2-4", &sim);
	let w2 = nspire_desktop::ui::new_window(&c.h.app, backend.clone());
	let mut s = SimBackend::summary("usb:2-4", &sim, DeviceState::Ready);
	s.name = "Class Set 7".into();
	tx.send(DeviceEvent::Added(s.clone())).unwrap();
	c.h.wait("watched handheld", 20, || w2.selected_handheld().is_some())?;
	check(w2.handheld_labels() == ["TI-Nspire CX II CAS"], || {
		format!("{:?}", w2.handheld_labels())
	})?;
	tx.send(DeviceEvent::Removed(s)).unwrap();
	c.h.wait("watched removal", 20, || w2.selected_handheld().is_none())?;
	drop(tx);
	w2.win.destroy();
	Ok(())
}

fn close_with_unsaved_captures(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	// Capture once more so at least one capture is unsaved.
	c.connect()?;
	w.activate("capture");
	c.wait("capture", || w.captures.unsaved())?;
	// Earlier cases may leave documents open: each would ask to be saved first.
	close_documents(c, &[]);
	check(w.document_titles().is_empty(), || {
		format!("documents still open: {:?}", w.document_titles())
	})?;
	w.win.close();
	let text = c.h.answer("Warning", "Cancel").map_err(|e| {
		let shown: Vec<String> = gtk::Window::list_toplevels()
			.into_iter()
			.filter_map(|t| t.downcast::<gtk::Window>().ok())
			.filter(|t| t.is_visible())
			.map(|t| t.title().unwrap_or_default().to_string())
			.collect();
		format!("{e}; windows shown: {shown:?}")
	})?;
	check(
		text.contains("Screens that have been added have not been saved."),
		|| text.clone(),
	)?;
	check(w.win.is_visible(), || "Cancel keeps the window".into())?;
	w.win.close();
	c.h.answer("Warning", "No")?;
	c.wait("window closed", || !w.win.is_visible())
}

fn tab(c: &Ctx) -> Result<DocTab, String> {
	c.w.current_tab().ok_or_else(|| "no document tab".to_owned())
}

/// Focus the main window for xdotool keys.
fn focus_main(c: &Ctx) -> Result<(), String> {
	c.h.focus(&c.w.win)?;
	c.h.pump(100);
	Ok(())
}

/// Text behind the last math box: Enter in it then opens no new box, and it keeps the keyboard.
fn text_behind(v: &nspire_desktop::ui::notes::NotesView) {
	let b = v.buffer();
	b.insert(&mut b.end_iter(), " ");
}

fn find_entry(w: &gtk::Widget) -> Option<gtk::Entry> {
	if let Some(e) = w.downcast_ref::<gtk::Entry>() {
		return Some(e.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(e) = find_entry(&ch) {
			return Some(e);
		}
		c = ch.next_sibling();
	}
	None
}

fn find_named(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
	if w.widget_name() == name {
		return Some(w.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(e) = find_named(&ch, name) {
			return Some(e);
		}
		c = ch.next_sibling();
	}
	None
}

fn calc_rows(c: &Ctx) -> Vec<(String, String)> {
	c.w.current_tab()
		.and_then(|t| t.calc_view())
		.map(|v| v.rows())
		.unwrap_or_default()
}

/// Type an entry on the Calculator's entry line with real keys and wait for its history row.
fn calc_type(c: &Ctx, text: &str, approx: bool) -> Result<(String, String), String> {
	let before = calc_rows(c).len();
	let v = tab(c)?.calc_view().ok_or("no Calculator")?;
	v.entry.grab_focus();
	focus_main(c)?;
	if text.is_ascii() && !text.contains(['/', '^']) {
		c.h.xdotool(&["type", "--delay", "20", text])?;
	} else {
		// xdotool cannot type TI's symbols on Xvfb's keymap; `/` and `^` typed would open templates.
		v.entry.set_text(text);
		v.entry.set_position(-1);
	}
	c.h.xdotool(&["key", if approx { "ctrl+Return" } else { "Return" }])?;
	c.h.wait(&format!("result of {text}"), 40, || calc_rows(c).len() == before + 1)?;
	calc_rows(c).pop().ok_or_else(|| "no row".into())
}

fn editor_calculator(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	w.activate("new");
	c.wait("Document1", || w.document_titles() == ["Document1"])?;
	check(w.win.title().as_deref() == Some("Document1 - Nspire Desktop"), || {
		format!("{:?}", w.win.title())
	})?;
	let all = texts(w.win.upcast_ref()).join("\n");
	check(all.contains("Add Calculator") && all.contains("Add Notes"), || {
		all.clone()
	})?;
	check(!w.action_enabled("undo") && w.action_enabled("save"), || {
		"fresh document".into()
	})?;
	c.h.shot("20-new-document.png")?;
	// "1" on TI's application list adds a Calculator.
	focus_main(c)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Calculator", || tab(c).is_ok_and(|t| t.calc_view().is_some()))?;
	check(w.action_enabled("undo"), || "Add Calculator is an undo step".into())?;
	let (input, result) = calc_type(c, "1/3+2^10", false)?;
	check(input == "1/3+2^10" && result == "3073/3", || {
		format!("{input} = {result}")
	})?;
	let (_, r) = calc_type(c, "Define f(x)=x^2-2", false)?;
	check(r == "Done", || r.clone())?;
	let cas = giac("editor_calculator");
	let (_, r) = calc_type(c, "solve(f(x)=0,x)", false)?;
	check(!cas || r == "x=\u{2212}\u{221a}(2) or x=\u{221a}(2)", || r.clone())?;
	let (_, r) = calc_type(c, "sqrt(8)", true)?;
	check(r == "2.82843", || r.clone())?;
	let (_, r) = calc_type(c, "Ans*2", false)?;
	check(r == "5.65685", || r.clone())?;
	let (_, r) = calc_type(c, "ln(-3)", false)?;
	check(!cas || r == "Error: Non-real result", || r.clone())?;
	let (_, r) = calc_type(c, "5\u{2192}a", false)?;
	check(r == "5", || r.clone())?;
	let t = tab(c)?;
	let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
	check(
		vars.iter()
			.any(|v| v.name == "f" && v.value == "x^2-2" && v.params.as_deref() == Some("x"))
			&& vars.iter().any(|v| v.name == "a" && v.value == "5"),
		|| format!("{vars:?}"),
	)?;
	check(t.dirty(), || "edited".into())?;
	c.h.shot("21-calculator.png")?;
	// Undo takes back the last entry and its variable; Redo brings both back.
	w.activate("undo");
	c.wait("undone", || calc_rows(c).len() == 6)?;
	check(
		t.doc.borrow().problem(0).is_ok_and(|p| p.variable("a").is_none()),
		|| "a undone".into(),
	)?;
	w.activate("redo");
	c.wait("redone", || calc_rows(c).len() == 7)?;
	// The engine sees the variables the document has after undo and redo.
	let (_, r) = calc_type(c, "a+f(3)", false)?;
	check(r == "12", || r.clone())?;
	// A row too long for the pane is cut off at its own right edge: it must not widen the page, which shrank the
	// page's zoom to fit (or cut every result at the right edge).
	let v = tab(c)?.calc_view().ok_or("no Calculator")?;
	let before = calc_rows(c).len();
	let long = (1..=80).map(|k| format!("b{k}")).collect::<Vec<_>>().join("+");
	v.evaluate(&long, false);
	c.wait("long row", || calc_rows(c).len() == before + 1)?;
	c.h.pump(300);
	let (min, _, _, _) = v.root.measure(gtk::Orientation::Horizontal, -1);
	check(min <= 400, || format!("the Calculator needs {min} px"))?;
	c.h.shot("21b-calculator-long-row.png")?;
	// The cases after this one read the document's history.
	w.activate("undo");
	c.wait("long row undone", || calc_rows(c).len() == before)?;
	Ok(())
}

fn calc_inputs(t: &DocTab, pane: PaneId) -> Vec<String> {
	match t.doc.borrow().pane(pane).and_then(|p| p.app()) {
		Ok(nspire_doc::apps::App::Calculator(c)) => c.entries.iter().map(|e| e.input.clone()).collect(),
		_ => Vec::new(),
	}
}

/// Press keys on the focused Calculator's entry line.
fn calc_keys(c: &Ctx, v: &nspire_desktop::ui::CalcView, keys: &[&str]) -> Result<(), String> {
	v.entry.grab_focus_without_selecting();
	focus_main(c)?;
	let mut args = vec!["key"];
	args.extend_from_slice(keys);
	c.h.xdotool(&args)?;
	c.h.pump(100);
	Ok(())
}

fn editor_calculator_history(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	calc_type(c, "2+3", false)?;
	calc_type(c, "6*7", false)?;
	// Ans belongs to each Calculator, not to the problem's engine.
	t.insert_page();
	t.insert_app(NewApp::Calculator);
	c.wait("page 1.2", || {
		t.page() == PageId { problem: 0, page: 1 } && t.calc_view().is_some()
	})?;
	let (_, r) = calc_type(c, "10", false)?;
	check(r == "10", || r.clone())?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("page 1.1", || t.calc_view().is_some_and(|v| v.rows().len() == 2))?;
	let (_, r) = calc_type(c, "Ans+1", false)?;
	check(r == "43", || format!("Ans of page 1.1: {r}"))?;
	// Up selects the newest result, then its entry, then the result before; Enter copies without evaluating.
	let v = t.calc_view().ok_or("calculator")?;
	calc_keys(c, &v, &["Up"])?;
	c.wait("newest result", || v.selected() == Some(5))?;
	calc_keys(c, &v, &["Up", "Up"])?;
	c.wait("result of 6*7", || v.selected() == Some(3))?;
	c.h.shot("28-calculator-selection.png")?;
	calc_keys(c, &v, &["Return"])?;
	c.wait("copied", || v.entry.text() == "42")?;
	check(v.selected().is_none() && v.rows().len() == 3, || {
		"Enter on a selected item evaluated".into()
	})?;
	calc_keys(c, &v, &["Up"])?;
	c.wait("selected", || v.selected() == Some(5))?;
	calc_keys(c, &v, &["Down"])?;
	c.wait("back on the entry line", || v.selected().is_none())?;
	// Delete removes the selected pair as one undo step.
	calc_keys(c, &v, &["Up", "Up", "Up"])?;
	c.wait("result of 6*7", || v.selected() == Some(3))?;
	calc_keys(c, &v, &["Delete"])?;
	c.wait("pair removed", || v.rows().len() == 2)?;
	check(calc_inputs(&t, pane(0, 0, 0)) == ["2+3", "Ans+1"], || {
		format!("{:?}", calc_inputs(&t, pane(0, 0, 0)))
	})?;
	check(v.entry.text() == "42", || v.entry.text().to_string())?;
	calc_keys(c, &v, &["Escape"])?;
	c.wait("nothing selected", || v.selected().is_none())?;
	// Undo takes back the deletion, not the entry line's text; typing before Redo keeps the redo step.
	w.activate("undo");
	c.wait("pair back", || t.calc_view().is_some_and(|v| v.rows().len() == 3))?;
	t.calc_view().ok_or("calculator")?.entry.set_text("7*6");
	w.activate("redo");
	c.wait("deleted again", || t.calc_view().is_some_and(|v| v.rows().len() == 2))?;
	// Clear History keeps what the entry line holds.
	let v = t.calc_view().ok_or("calculator")?;
	v.entry.set_text("1+");
	w.activate("calc-clear-history");
	c.wait("cleared", || v.rows().is_empty())?;
	check(v.entry.text() == "1+", || v.entry.text().to_string())?;
	// Utilities ▸ Unit Conversions inserts a unit at the cursor; ► converts.
	section(c, "Unit Conversions")?;
	v.entry.set_text("3_m\u{25ba}");
	v.entry.set_position(-1);
	let ft = find_named(w.win.upcast_ref(), "_ft")
		.and_then(|r| r.downcast::<gtk::ListBoxRow>().ok())
		.ok_or("no _ft row")?;
	c.h.shot("30-unit-conversions.png")?;
	ft.activate();
	check(v.entry.text() == "3_m\u{25ba}_ft", || v.entry.text().to_string())?;
	v.evaluate(&v.entry.text(), false);
	c.wait("converted", || v.rows().len() == 1)?;
	let r = v.rows().pop().map(|r| r.1).unwrap_or_default();
	check(r == "9.84252*_ft", || r.clone())?;
	w.show_toolbox("sorter");
	// The Variables menu (Ctrl+L) lists the problem's variables and inserts the chosen one.
	calc_type(c, "5\u{2192}a", false)?;
	check(w.action_enabled("variables"), || "variables is disabled".into())?;
	calc_keys(c, &v, &["ctrl+l"])?;
	c.wait("Variables menu", || v.vars.is_visible())?;
	let model = v.vars.menu_model().ok_or("no menu")?;
	let labels: Vec<String> = (0..model.n_items())
		.filter_map(|i| {
			model
				.item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
				.and_then(|l| l.get::<String>())
		})
		.collect();
	check(labels == ["a"], || format!("{labels:?}"))?;
	c.h.shot("29-calculator-variables.png")?;
	v.vars.popdown();
	WidgetExt::activate_action(&w.win, "win.calc-insert", Some(&"a".to_variant())).map_err(|e| e.to_string())?;
	check(v.entry.text() == "a", || v.entry.text().to_string())?;
	// The entry line is saved with the document and comes back on open; Ans comes from the history.
	v.entry.set_text("a+1");
	let path = c.h.home.join("calc-history.tns");
	w.save_tab_to(&t, &path)?;
	check(!t.dirty(), || "saved".into())?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let v = t.calc_view().ok_or("calculator")?;
	check(v.entry.text() == "a+1", || v.entry.text().to_string())?;
	v.entry.set_text("");
	let (_, r) = calc_type(c, "Ans*2", false)?;
	check(r == "10", || format!("Ans after reopening: {r}"))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Show the Toolbox's Utilities with the section `title` open (one is open at a time) and give its bar.
fn section(c: &Ctx, title: &str) -> Result<gtk::Expander, String> {
	c.w.show_toolbox("utilities");
	let bar = find_label(c.w.win.upcast_ref(), title)
		.and_then(|l| l.ancestor(gtk::Expander::static_type()))
		.and_downcast::<gtk::Expander>()
		.ok_or_else(|| format!("no {title} bar"))?;
	bar.set_expanded(true);
	c.h.pump(200);
	Ok(bar)
}

/// Open every expander below `w` (GTK keeps a closed expander's child out of the widget tree).
fn expand_all(w: &gtk::Widget) {
	if let Some(e) = w.downcast_ref::<gtk::Expander>() {
		e.set_expanded(true);
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		expand_all(&ch);
		c = ch.next_sibling();
	}
}

/// Activate `win.<name>` with a string target.
fn activate_with(c: &Ctx, name: &str, target: &str) -> Result<(), String> {
	WidgetExt::activate_action(&c.w.win, &format!("win.{name}"), Some(&target.to_variant())).map_err(|e| e.to_string())
}

fn editor_calculator_menu(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("calculator")?;
	// Document Tools shows TI's tree with TI's keys; dialogs the app lacks are insensitive.
	w.show_toolbox("tools");
	let root = w.win.upcast_ref::<gtk::Widget>();
	c.h.shot("31-calculator-menu.png")?;
	expand_all(root);
	for label in [
		"1:Actions",
		"8:Finance",
		"9:Functions & Programs",
		"K:Poisson Cdf...",
		"Q:Fix12",
	] {
		find_label(root, label).ok_or_else(|| format!("no {label}"))?;
	}
	// Refresh Libraries reads MyLib again; Program Editor ▸ New... opens TI's New dialog (insert-program).
	let refresh = find_label(root, "1:Refresh Libraries").ok_or("no Refresh Libraries")?;
	check(refresh.is_sensitive(), || "Refresh Libraries is insensitive".into())?;
	let new = find_label(root, "1:New...").ok_or("no Program Editor New...")?;
	check(new.is_sensitive(), || "Program Editor New... is insensitive".into())?;
	// Number ▸ Factor inserts `factor()` with the caret inside the bracket.
	let factor = find_label(root, "3:Factor")
		.and_then(|l| l.parent())
		.and_then(|b| b.downcast::<gtk::Button>().ok())
		.ok_or("no Factor button")?;
	check(factor.is_sensitive(), || "Factor is insensitive".into())?;
	factor.emit_clicked();
	check(v.entry.text() == "factor()", || v.entry.text())?;
	check(v.entry.editor().caret().path.len() == 1, || {
		format!("{:?}", v.entry.editor().caret())
	})?;
	focus_main(c)?;
	type_keys(c, "12")?;
	check(v.entry.text() == "factor(12)", || v.entry.text())?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("factor(12)", || v.rows().len() == 1)?;
	let r = v.rows().pop().map(|r| r.1).unwrap_or_default();
	check(!giac("editor_calculator_menu") || !r.starts_with("Error"), || r.clone())?;
	// A postfix item on an empty line works on Ans, on a filled one only adds its operator.
	activate_with(c, "calc-menu", "Ans▶Decimal▮")?;
	check(v.entry.text() == "Ans▶Decimal", || v.entry.text())?;
	v.entry.set_text("5");
	v.entry.set_position(-1);
	activate_with(c, "calc-menu", "Ans!▮")?;
	check(v.entry.text() == "5!", || v.entry.text())?;
	// The integral starts in its lower limit.
	v.entry.set_text("");
	activate_with(c, "calc-menu", "∫(,,▮,)")?;
	check(v.entry.editor().caret().path == [(0, 2)], || {
		format!("{:?}", v.entry.editor().caret())
	})?;
	// Recall Definition without variables shows a grey `<none>`.
	w.activate("variables");
	c.wait("Recall Definition list", || v.vars.is_visible())?;
	let model = v.vars.menu_model().ok_or("no menu")?;
	let none = model
		.item_attribute_value(0, "label", Some(glib::VariantTy::STRING))
		.and_then(|l| l.get::<String>());
	check(
		none.as_deref() == Some("<none>") && !w.action_enabled("unavailable"),
		|| format!("{none:?}"),
	)?;
	v.vars.popdown();
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

fn editor_catalog(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("calculator")?;
	let root = w.win.upcast_ref::<gtk::Widget>();
	let row = |name: &str| {
		find_named(root, name)
			.and_then(|r| r.downcast::<gtk::ListBoxRow>().ok())
			.ok_or_else(|| format!("no {name} row"))
	};
	// Nothing in Utilities is wider than the pane: the template grid wraps, long descriptions end in ….
	let fits = |w: &gtk::Widget| {
		let scroll = w
			.ancestor(gtk::ScrolledWindow::static_type())
			.ok_or("no scrolled pane")?;
		check(w.width() <= scroll.width(), || {
			format!(
				"{} is {} px wide in a {} px pane",
				w.widget_name(),
				w.width(),
				scroll.width()
			)
		})
	};
	section(c, "Math Templates")?;
	fits(
		&find_named(root, "template-2")
			.and_then(|t| t.parent())
			.ok_or("template grid")?,
	)?;
	// Catalog: TI's list in its order, the syntax as a tooltip; double-click inserts with the caret in the bracket.
	section(c, "Catalog")?;
	let abs = row("catalog-abs(")?;
	check(abs.index() == 0, || format!("abs( at {}", abs.index()))?;
	check(abs.tooltip_text().is_some_and(|s| s.starts_with("abs(Expr)")), || {
		format!("{:?}", abs.tooltip_text())
	})?;
	c.h.shot("32-catalog.png")?;
	fits(&abs.parent().ok_or("catalog list")?)?;
	abs.activate();
	check(v.entry.text() == "abs()", || v.entry.text())?;
	focus_main(c)?;
	type_keys(c, "7")?;
	check(v.entry.text() == "abs(7)", || v.entry.text())?;
	// A command keeps its space.
	v.entry.set_text("");
	row("catalog-ANOVA")?.activate();
	check(v.entry.text() == "ANOVA ", || format!("{:?}", v.entry.text()))?;
	// Math Operators: entries under TI's categories.
	section(c, "Math Operators")?;
	find_label(root, "Fraction Tools").ok_or("no Fraction Tools heading")?;
	v.entry.set_text("");
	row("math-Least Common Multiple")?.activate();
	check(v.entry.text() == "lcm()", || v.entry.text())?;
	// Unit Conversions: TI's units; the selected one's description shows in the box below.
	section(c, "Unit Conversions")?;
	let c_row = row("_c")?;
	c_row
		.parent()
		.and_downcast::<gtk::ListBox>()
		.ok_or("units list")?
		.select_row(Some(&c_row));
	let help = find_named(root, "units-help")
		.and_downcast::<gtk::Label>()
		.ok_or("units box")?;
	check(help.text().starts_with("speed of light"), || help.text().to_string())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

fn finance_dialog(c: &Ctx) -> Result<gtk::Window, String> {
	c.h.wait("Finance Solver", 10, || {
		gtk::Window::list_toplevels()
			.into_iter()
			.filter_map(|w| w.downcast::<gtk::Window>().ok())
			.any(|w| w.is_visible() && w.title().as_deref() == Some("Finance Solver"))
	})?;
	gtk::Window::list_toplevels()
		.into_iter()
		.filter_map(|w| w.downcast::<gtk::Window>().ok())
		.find(|w| w.is_visible() && w.title().as_deref() == Some("Finance Solver"))
		.ok_or_else(|| "no Finance Solver".into())
}

fn editor_finance_solver(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	check(w.action_enabled("finance-solver"), || {
		"finance-solver is disabled".into()
	})?;
	w.activate("finance-solver");
	let dlg = finance_dialog(c)?;
	let field = |d: &gtk::Window, name: &str| {
		find_named(d.upcast_ref(), name)
			.and_then(|e| e.downcast::<gtk::Entry>().ok())
			.ok_or_else(|| format!("no {name}"))
	};
	check(field(&dlg, "tvm.n")?.text() == "0.", || "N default".into())?;
	// 12.10's example: Enter in Pmt solves it and stores all eight values.
	field(&dlg, "tvm.n")?.set_text("60");
	let status = || {
		find_named(dlg.upcast_ref(), "finance-status")
			.and_then(|l| l.downcast::<gtk::Label>().ok())
			.map(|l| l.label().trim_end().to_owned())
			.unwrap_or_default()
	};
	check(status() == "Edit Number of Payments, N", status)?;
	field(&dlg, "tvm.i")?.set_text("5");
	field(&dlg, "tvm.pv")?.set_text("20000");
	let pmt = field(&dlg, "tvm.pmt")?;
	pmt.grab_focus();
	pmt.emit_activate();
	c.wait("the payment", || pmt.text() == "\u{2212}1056.5636905448")?;
	check(status().starts_with("Finance Solver info stored into"), status)?;
	c.h.shot("33-finance-solver.png")?;
	let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
	let tvm: Vec<(String, String)> = vars
		.iter()
		.filter(|v| v.name.starts_with("tvm."))
		.map(|v| (v.name.clone(), v.value.clone()))
		.collect();
	check(
		tvm.len() == 8 && tvm.contains(&("tvm.pmt".into(), "\u{2212}1056.5636905448".into())),
		|| format!("{tvm:?}"),
	)?;
	keep_sample(&t, "finance-tvm")?;
	dlg.close();
	// The engine knows the stored values.
	let (_, r) = calc_type(c, "tvm.n+1", false)?;
	check(r == "61", || r.clone())?;
	// Opening it again shows the stored values.
	w.activate("finance-solver");
	let dlg = finance_dialog(c)?;
	check(
		field(&dlg, "tvm.n")?.text() == "60" && field(&dlg, "tvm.pmt")?.text() == "\u{2212}1056.5636905448",
		|| "stored values not shown".into(),
	)?;
	// The fields go with the dialog: their handlers must not hold them.
	let entry = field(&dlg, "tvm.n")?.downgrade();
	dlg.close();
	drop(dlg);
	c.wait("finance fields freed", || entry.upgrade().is_none())?;
	// The store is one undo step.
	w.activate("undo");
	w.activate("undo");
	c.wait("tvm undone", || {
		t.doc.borrow().problem(0).is_ok_and(|p| p.variable("tvm.n").is_none())
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Type on the focused window's keyboard.
fn type_keys(c: &Ctx, text: &str) -> Result<(), String> {
	c.h.xdotool(&["type", "--delay", "20", text])?;
	c.h.pump(50);
	Ok(())
}

fn editor_math_input(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("calculator")?;
	v.entry.grab_focus();
	focus_main(c)?;
	// `/` makes a fraction of the operand before it and `^` an exponent; Right leaves them, as on TI.
	type_keys(c, "1/3")?;
	calc_keys(c, &v, &["Right"])?;
	type_keys(c, "+2^10")?;
	calc_keys(c, &v, &["Right"])?;
	check(v.entry.text() == "1/3+2^10", || v.entry.text())?;
	c.h.shot("31-structural-entry.png")?;
	calc_keys(c, &v, &["Return"])?;
	c.wait("fraction evaluated", || v.rows().len() == 1)?;
	check(v.rows()[0] == ("1/3+2^10".into(), "3073/3".into()), || {
		format!("{:?}", v.rows())
	})?;
	// Up from a denominator goes to the numerator and leaves the history alone.
	type_keys(c, "x/y")?;
	calc_keys(c, &v, &["Up"])?;
	type_keys(c, "2")?;
	check(v.entry.text() == "x2/y" && v.selected().is_none(), || {
		format!("{} {:?}", v.entry.text(), v.selected())
	})?;
	// Backspace at the start of the denominator dissolves the fraction.
	calc_keys(c, &v, &["Down", "Left", "BackSpace"])?;
	check(v.entry.text() == "x2y", || v.entry.text())?;
	// `(` brings its closing bracket, which `)` types over.
	v.entry.set_text("");
	type_keys(c, "(1+2)*3")?;
	check(v.entry.text() == "(1+2)*3", || v.entry.text())?;
	calc_keys(c, &v, &["Return"])?;
	c.wait("brackets evaluated", || v.rows().len() == 2)?;
	check(v.rows()[1].1 == "9", || format!("{:?}", v.rows()))?;
	// Shift+Left selects, Ctrl+X cuts and Ctrl+V pastes linear text back as 2D.
	type_keys(c, "a+b/c")?;
	calc_keys(c, &v, &["Right", "shift+Left", "shift+Left", "ctrl+x"])?;
	check(v.entry.text() == "a", || v.entry.text())?;
	calc_keys(c, &v, &["ctrl+v"])?;
	c.wait("pasted", || v.entry.text() == "a+b/c")?;
	check(v.entry.editor().row().len() == 3, || {
		format!("{:?}", v.entry.editor().row())
	})?;
	// Utilities ▸ Math Templates inserts into the entry line with the caret in the first field.
	v.entry.set_text("");
	section(c, "Math Templates")?;
	let sqrt = find_named(w.win.upcast_ref(), "template-2")
		.and_then(|r| r.downcast::<gtk::FlowBoxChild>().ok())
		.ok_or("no square root template")?;
	sqrt.activate();
	check(!v.entry.editor().caret().path.is_empty(), || {
		"caret not in the template".into()
	})?;
	c.h.shot("32-math-templates.png")?;
	focus_main(c)?;
	type_keys(c, "16")?;
	check(v.entry.text() == "\u{221a}(16)", || v.entry.text())?;
	calc_keys(c, &v, &["Return"])?;
	c.wait("root evaluated", || v.rows().len() == 3)?;
	check(v.rows()[2].1 == "4", || format!("{:?}", v.rows()))?;
	// Ctrl+/ is an empty fraction; Tab walks its fields and leaves it.
	calc_keys(c, &v, &["ctrl+slash", "1", "Tab", "4", "Tab", "plus", "1"])?;
	check(v.entry.text() == "1/4+1", || v.entry.text())?;
	let template = |i: usize| {
		find_named(w.win.upcast_ref(), &format!("template-{i}"))
			.and_then(|r| r.downcast::<gtk::FlowBoxChild>().ok())
			.ok_or_else(|| format!("no template {i}"))
	};
	// TI's start fields: the derivative's variable; an exponent on an empty line takes `Ans`.
	v.entry.set_text("");
	template(18)?.activate();
	check(v.entry.editor().caret().path == [(0, 1)], || {
		format!("{:?}", v.entry.editor().caret())
	})?;
	v.entry.set_text("");
	template(1)?.activate();
	check(v.entry.text().starts_with("Ans^"), || v.entry.text())?;
	// The n-piece piecewise function asks for its number of pieces.
	v.entry.set_text("");
	template(7)?.activate();
	c.h.answer("Create Piecewise Function", "OK")?;
	c.wait("piecewise inserted", || !v.entry.editor().is_empty())?;
	check(
		matches!(v.entry.editor().row().first(), Some(nspire_math::edit::Elem::Tpl(t)) if t.slots.len() == 6),
		|| format!("{:?}", v.entry.editor().row()),
	)?;
	// In a matrix Shift+Enter adds a column and Alt+Enter a row.
	v.entry.set_text("");
	find_named(w.win.upcast_ref(), "template-12")
		.and_then(|r| r.downcast::<gtk::FlowBoxChild>().ok())
		.ok_or("no 2 x 2 matrix template")?
		.activate();
	calc_keys(c, &v, &["1", "shift+Return", "alt+Return"])?;
	let cells = |e: &nspire_math::edit::Editor| match e.row().first() {
		Some(nspire_math::edit::Elem::Tpl(t)) => (t.kind.clone(), t.slots.len()),
		other => (nspire_math::edit::Kind::Fraction, usize::from(other.is_some())),
	};
	check(
		cells(&v.entry.editor()) == (nspire_math::edit::Kind::Matrix { cols: 3 }, 9) && v.rows().len() == 3,
		|| format!("{:?}", v.entry.editor().row()),
	)?;
	// The m x n matrix asks for its size.
	v.entry.set_text("");
	template(15)?.activate();
	c.h.answer("Create a Matrix", "OK")?;
	c.wait("matrix inserted", || !v.entry.editor().is_empty())?;
	check(
		cells(&v.entry.editor()) == (nspire_math::edit::Kind::Matrix { cols: 3 }, 9),
		|| format!("{:?}", v.entry.editor().row()),
	)?;
	// Enter in the number field takes the typed number and presses OK.
	v.entry.set_text("");
	template(15)?.activate();
	let (size, _) = c.h.dialog("Create a Matrix", 10)?;
	c.h.focus(&size)?;
	c.h.xdotool(&["key", "2", "Return"])?;
	c.wait("a matrix of two rows", || {
		cells(&v.entry.editor()) == (nspire_math::edit::Kind::Matrix { cols: 3 }, 6)
	})
	.map_err(|e| format!("{e}: {:?}", v.entry.editor().row()))?;
	// Moving the caret keeps the text a field was opened with, so unedited documents save as they were.
	v.entry.set_text("((a)/(b))");
	v.entry.set_position(0);
	check(v.entry.text() == "((a)/(b))", || v.entry.text())?;
	v.entry.set_text("");
	w.show_toolbox("sorter");
	// A Notes math box takes the same keys and stores linear text.
	t.insert_page();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let n = t.notes_view().ok_or("notes")?;
	w.activate("notes-math-box");
	focus_main(c)?;
	type_keys(c, "1/2")?;
	c.h.xdotool(&["key", "Right"])?;
	type_keys(c, "+1/4")?;
	c.h.xdotool(&["key", "Right", "Return"])?;
	c.wait("math box result", || n.results() == ["3/4"])?;
	n.flush();
	check(notes_text(&t, t.active_pane()) == "1/2+1/4\n", || {
		notes_text(&t, t.active_pane())
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// With `NSPIRE_TI_SAMPLES=DIR`, keep the document as it would be saved now, to open it in TI's software.
fn keep_sample(t: &DocTab, name: &str) -> Result<(), String> {
	let Some(dir) = std::env::var_os("NSPIRE_TI_SAMPLES") else {
		return Ok(());
	};
	std::fs::write(Path::new(&dir).join(format!("{name}.tns")), t.bytes()?).map_err(|e| e.to_string())
}

fn stored_notes(t: &DocTab) -> Result<nspire_doc::apps::Notes, String> {
	match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::App::Notes(n)) => Ok(n),
		other => Err(format!("{other:?}")),
	}
}

/// Text formats, math box actions, images and a Q&A page.
fn editor_notes_tools(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::{Inline, TextFormat};
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	// Superscript and subscript exclude each other; strikethrough is a format of its own.
	let b = v.buffer();
	b.insert_at_cursor("x2 H2O no");
	b.select_range(&b.iter_at_offset(1), &b.iter_at_offset(2));
	w.activate("notes-superscript");
	b.select_range(&b.iter_at_offset(4), &b.iter_at_offset(5));
	w.activate("notes-superscript");
	w.activate("notes-subscript");
	b.select_range(&b.iter_at_offset(7), &b.iter_at_offset(9));
	w.activate("notes-strike");
	v.flush();
	let n = stored_notes(&t)?;
	let runs: Vec<(String, TextFormat)> = n.paragraphs[0]
		.items
		.iter()
		.filter_map(|i| match i {
			Inline::Text(r) => Some((r.text.clone(), n.format_of(r.format))),
			_ => None,
		})
		.collect();
	let marked = |f: fn(&TextFormat) -> bool| -> Vec<&str> {
		runs.iter().filter(|(_, x)| f(x)).map(|(t, _)| t.as_str()).collect()
	};
	check(
		marked(|f| f.superscript) == ["2"] && marked(|f| f.subscript) == ["2"] && marked(|f| f.strike) == ["no"],
		|| format!("{runs:?}"),
	)?;
	// Evaluate Selection replaces the selected part of a math box with its result.
	b.place_cursor(&b.end_iter());
	b.insert_at_cursor(" ");
	w.activate("notes-math-box");
	text_behind(&v);
	focus_main(c)?;
	type_keys(c, "2*3+1")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("math box result", || v.results() == ["7"])?;
	let m = v.math_boxes().pop().ok_or("no math box")?;
	c.h.xdotool(&["key", "Left", "Left", "shift+Left", "shift+Left", "shift+Left"])?;
	c.h.pump(100);
	w.activate("notes-evaluate-selection");
	c.wait("selection evaluated", || m.text() == "6+1")?;
	// A deactivated box is stored as such and keeps its result until its input changes, as in TI.
	w.activate("notes-evaluate");
	c.wait("the changed box evaluated", || v.results() == ["7"])?;
	w.activate("notes-deactivate");
	check(v.results() == ["7"], || format!("deactivated: {:?}", v.results()))?;
	let boxes = |n: &nspire_doc::apps::Notes| -> Vec<(String, bool)> {
		n.paragraphs
			.iter()
			.flat_map(|p| p.items.iter())
			.filter_map(|i| match i {
				Inline::Math(m) => Some((m.text().to_owned(), m.active())),
				_ => None,
			})
			.collect()
	};
	check(boxes(&stored_notes(&t)?) == [("6+1".to_owned(), false)], || {
		format!("{:?}", stored_notes(&t).map(|n| boxes(&n)))
	})?;
	focus_main(c)?;
	c.h.xdotool(&["key", "End", "BackSpace", "4"])?;
	c.wait("the input changed", || m.text() == "6+4")?;
	check(v.results().is_empty(), || format!("typed: {:?}", v.results()))?;
	// Enter runs it, and it stays deactivated.
	c.h.xdotool(&["key", "Return"])?;
	c.wait("a deactivated box evaluated", || v.results() == ["10"])?;
	check(boxes(&stored_notes(&t)?) == [("6+4".to_owned(), false)], || {
		format!("{:?}", stored_notes(&t).map(|n| boxes(&n)))
	})?;
	c.h.xdotool(&["key", "End", "BackSpace", "5"])?;
	c.wait("the input changed again", || {
		m.text() == "6+5" && v.results().is_empty()
	})?;
	w.activate("notes-activate");
	c.wait("activated box evaluated", || v.results() == ["11"])?;
	check(boxes(&stored_notes(&t)?) == [("6+5".to_owned(), true)], || {
		format!("{:?}", stored_notes(&t).map(|n| boxes(&n)))
	})?;
	c.h.shot("33-notes-tools.png")?;
	// Insert ▸ Image: the attachment and its place in the text are one undo step.
	let png = c.docs.join("dot.png");
	let rgba: Vec<u8> = (0..4 * 2).flat_map(|i| [200, (i * 30) as u8, 40, 255]).collect();
	gdk::MemoryTexture::new(4, 2, gdk::MemoryFormat::R8g8b8a8, &glib::Bytes::from(&rgba), 16)
		.save_to_png(&png)
		.map_err(|e| e.to_string())?;
	let image = nspire_desktop::ui::notes::load_image(&png)?;
	check((image.width, image.height) == (4, 2), || {
		format!("{}x{}", image.width, image.height)
	})?;
	b.place_cursor(&b.end_iter());
	check(v.insert_image(image), || "image not inserted".into())?;
	let images = |t: &DocTab| -> Vec<(String, u32, bool)> {
		let n = stored_notes(t).unwrap_or_else(|_| nspire_doc::apps::Notes {
			paragraphs: Vec::new(),
			legacy: true,
			formats: Vec::new(),
			answer: None,
			template: Default::default(),
			answer_hidden: false,
		});
		n.paragraphs
			.iter()
			.flat_map(|p| p.items.iter())
			.filter_map(|i| match i {
				Inline::Image(r) => Some((r.name.clone(), r.width, t.doc.borrow().file(&r.name).is_some())),
				_ => None,
			})
			.collect()
	};
	let stored = images(&t);
	check(stored.len() == 1 && stored[0].1 == 4 && stored[0].2, || {
		format!("{stored:?}")
	})?;
	check(v.pictures().len() == 1, || format!("{} pictures", v.pictures().len()))?;
	w.activate("undo");
	c.wait("image undone", || images(&t).is_empty())?;
	check(t.doc.borrow().file(&stored[0].0).is_none(), || {
		"the attachment outlived its undo".into()
	})?;
	w.activate("redo");
	c.wait("image redone", || {
		images(&t) == stored && t.notes_view().is_some_and(|v| v.pictures().len() == 1)
	})?;
	// Deleting the image from the text drops its attachment with the same undo step.
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	let text = b.slice(&b.start_iter(), &b.end_iter(), true);
	// The image was inserted last, after the math box.
	let at = text
		.chars()
		.enumerate()
		.filter(|(_, ch)| *ch == '\u{fffc}')
		.last()
		.ok_or("no image in the text")?
		.0 as i32;
	b.delete(&mut b.iter_at_offset(at), &mut b.iter_at_offset(at + 1));
	v.flush();
	check(
		images(&t).is_empty() && t.doc.borrow().file(&stored[0].0).is_none(),
		|| format!("{:?} {}", images(&t), t.doc.borrow().file(&stored[0].0).is_some()),
	)?;
	w.activate("undo");
	c.wait("image back", || {
		images(&t) == stored && t.notes_view().is_some_and(|v| v.pictures().len() == 1)
	})?;
	// JPEG and BMP files load too.
	let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_file(&png).map_err(|e| e.to_string())?;
	for (ext, kind) in [("jpg", "jpeg"), ("bmp", "bmp")] {
		let path = c.docs.join(format!("dot.{ext}"));
		pixbuf.savev(&path, kind, &[]).map_err(|e| e.to_string())?;
		let img = nspire_desktop::ui::notes::load_image(&path)?;
		check((img.width, img.height) == (4, 2), || {
			format!("{ext}: {}x{}", img.width, img.height)
		})?;
	}
	// A photo is stored no larger than TI's software stores it.
	let photo = c.docs.join("photo.png");
	pixbuf
		.scale_simple(4000, 3000, gtk::gdk_pixbuf::InterpType::Nearest)
		.ok_or("no photo")?
		.savev(&photo, "png", &[])
		.map_err(|e| e.to_string())?;
	let small = nspire_desktop::ui::notes::load_image(&photo)?;
	let bytes = small.to_bmp().map_err(|e| e.to_string())?.len();
	check((small.width, small.height) == (764, 573) && bytes < 1 << 20, || {
		format!("{}x{}, {bytes} bytes", small.width, small.height)
	})?;
	// The left edge of the picture keeps its color.
	let at = |img: &nspire_doc::image::Image| img.rgba[..3].to_vec();
	let dot = nspire_desktop::ui::notes::load_image(&png)?;
	check(at(&small) == at(&dot), || format!("{:?} {:?}", at(&small), at(&dot)))?;
	// An image too large for a document is refused and leaves the text as it was.
	let v = t.notes_view().ok_or("notes")?;
	let before = v.text();
	let huge = nspire_doc::image::Image {
		width: 4200,
		height: 4100,
		rgba: vec![255; 4200 * 4100 * 4],
	};
	check(!v.insert_image(huge), || "a 4200 x 4100 image was accepted".into())?;
	c.h.answer("Error", "OK")?;
	check(
		images(&t) == stored && v.pictures().len() == 1 && v.text() == before,
		|| format!("{:?} {} {:?}", images(&t), v.pictures().len(), v.text()),
	)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	// A Q&A page shows its question and its answer; both are edited.
	let path = c.docs.join("Question.tns");
	std::fs::write(&path, qa_doc()).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("Q&A document opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let a = v.answer().ok_or("no answer view")?;
	check(v.text() == "Why?" && a.text() == "Because.", || {
		format!("{:?} / {:?}", v.text(), a.text())
	})?;
	focus_main(c)?;
	a.view.grab_focus();
	c.h.pump(100);
	let ab = a.buffer();
	ab.place_cursor(&ab.end_iter());
	ab.insert_at_cursor(" Yes");
	ab.select_range(&ab.iter_at_offset(9), &ab.iter_at_offset(12));
	w.activate("notes-bold");
	v.flush();
	let n = stored_notes(&t)?;
	let answer = n.answer.as_deref().ok_or("answer lost")?;
	let bold: Vec<&str> = answer.paragraphs[0]
		.items
		.iter()
		.filter_map(|i| match i {
			Inline::Text(r) if answer.format_of(r.format).bold => Some(r.text.as_str()),
			_ => None,
		})
		.collect();
	check(
		n.plain_text() == "Why?" && answer.plain_text() == "Because. Yes" && bold == ["Yes"],
		|| format!("{:?} / {:?} {bold:?}", n.plain_text(), answer.plain_text()),
	)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Math Box Options ▸ Math Box Attributes...: the dialog, the stored attributes, the display and Undo.
fn editor_notes_math_box(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::Inline;
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	v.view.grab_focus();
	c.h.pump(50);
	check(!w.action_enabled("notes-math-attributes"), || {
		"Math Box Attributes enabled in text".into()
	})?;
	w.activate("notes-math-box");
	let m = v.math_boxes().pop().ok_or("no math box")?;
	m.set_text("2/3.");
	text_behind(&v);
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("math box result", || v.results() == ["0.666667"])?;
	let enabled = || {
		c.wait("Math Box Attributes enabled", || {
			w.action_enabled("notes-math-attributes")
		})
	};
	enabled()?;
	v.view.grab_focus();
	focus_main(c)?;
	c.wait("Math Box Attributes disabled in text", || {
		!w.action_enabled("notes-math-attributes")
	})?;
	m.grab_focus();
	focus_main(c)?;
	enabled()?;
	check(!w.action_enabled("notes-show-error"), || {
		"Show Error... without an error".into()
	})?;
	m.set_text("1/");
	c.h.xdotool(&["key", "Return"])?;
	c.wait("Show Error... for a box with an error", || {
		w.action_enabled("notes-show-error")
	})?;
	w.activate("notes-show-error");
	c.h.answer("Error", "OK")?;
	m.grab_focus();
	focus_main(c)?;
	m.set_text("2/3.");
	c.h.xdotool(&["key", "Return"])?;
	c.wait("no error left", || !w.action_enabled("notes-show-error"))?;
	let attrs = |t: &DocTab| -> Vec<(String, String)> {
		stored_notes(t)
			.ok()
			.and_then(|n| {
				n.paragraphs.iter().flat_map(|p| p.items.iter()).find_map(|i| match i {
					Inline::Math(m) => Some(m.settings().to_vec()),
					_ => None,
				})
			})
			.unwrap_or_default()
	};
	let attr = |t: &DocTab, k: &str| attrs(t).into_iter().find(|(n, _)| n == k).map(|(_, v)| v);
	let set = |name: &str, pos: u32| -> Result<(), String> {
		let (dlg, _) = c.h.dialog("Math Box Attributes (Current)", 10)?;
		find_named(dlg.upcast_ref(), name)
			.and_then(|d| d.downcast::<gtk::DropDown>().ok())
			.ok_or_else(|| format!("no {name}"))?
			.set_selected(pos);
		Ok(())
	};
	// Fix 2 and `=`: one undo step, the page drawn again with them.
	w.activate("notes-math-attributes");
	{
		let (dlg, _) = c.h.dialog("Math Box Attributes (Current)", 10)?;
		let digits = find_named(dlg.upcast_ref(), "digits")
			.and_then(|d| d.downcast::<gtk::DropDown>().ok())
			.ok_or("no digits")?;
		check(digits.selected() == 0, || format!("digits at {}", digits.selected()))?;
	}
	set("digits", 16)?;
	set("symbol", 2)?;
	// Wrap and the warning indicator are TI's check boxes, both on; wrap is turned off.
	{
		let (dlg, _) = c.h.dialog("Math Box Attributes (Current)", 10)?;
		let boxes: Vec<gtk::CheckButton> = ["wrap", "warn"]
			.iter()
			.filter_map(|n| find_named(dlg.upcast_ref(), n).and_then(|d| d.downcast::<gtk::CheckButton>().ok()))
			.collect();
		let labels: Vec<String> = boxes
			.iter()
			.map(|b| b.label().unwrap_or_default().to_string())
			.collect();
		check(
			labels == ["Wrap expressions", "Show warning indicator"] && boxes.iter().all(CheckButtonExt::is_active),
			|| format!("{labels:?}"),
		)?;
		boxes[0].set_active(false);
	}
	c.h.shot("34-math-box-attributes.png")?;
	c.h.answer("Math Box Attributes (Current)", "OK")?;
	c.wait("Fix 2", || t.notes_view().is_some_and(|v| v.results() == ["0.67"]))?;
	c.h.shot("34-math-box-fix-2.png")?;
	// The result is stored with the new digits: the handheld shows it too (round trip notes-attributes).
	check(
		attr(&t, "comp").as_deref() == Some("2")
			&& attr(&t, "digits").as_deref() == Some("16")
			&& attr(&t, "symbol").as_deref() == Some("2")
			&& attr(&t, "wrap").as_deref() == Some("false"),
		|| format!("{:?}", attrs(&t)),
	)?;
	let v = t.notes_view().ok_or("notes")?;
	find_label(v.root.upcast_ref(), "=").ok_or("no = before the result")?;
	keep_sample(&t, "notes-attributes")?;
	// Hide Output keeps the input and hides the result.
	v.math_boxes()[0].grab_focus();
	focus_main(c)?;
	enabled()?;
	w.activate("notes-math-attributes");
	set("iomode", 2)?;
	c.h.answer("Math Box Attributes (Current)", "OK")?;
	c.wait("output hidden", || {
		attr(&t, "iomode").as_deref() == Some("3") && t.notes_view().is_some_and(|v| v.results().is_empty())
	})?;
	check(t.notes_view().is_some_and(|v| v.text() == "2/(3.) "), || {
		format!("input lost: {:?}", t.notes_view().map(|v| v.text()))
	})?;
	keep_sample(&t, "notes-hide-output")?;
	// Cancel changes nothing; Undo takes back one dialog.
	t.notes_view().ok_or("notes")?.math_boxes()[0].grab_focus();
	focus_main(c)?;
	enabled()?;
	w.activate("notes-math-attributes");
	set("iomode", 3)?;
	c.h.answer("Math Box Attributes (Current)", "Cancel")?;
	check(attr(&t, "iomode").as_deref() == Some("3"), || {
		format!("{:?}", attrs(&t))
	})?;
	w.activate("undo");
	c.wait("Hide Output undone", || {
		attr(&t, "iomode").as_deref() == Some("1") && attr(&t, "digits").as_deref() == Some("16")
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// An evaluated box stores its result; reopened, a deactivated box shows it without being evaluated.
fn editor_notes_stored_result(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::{Inline, MathBox};
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	w.activate("notes-math-box");
	let m = v.math_boxes().pop().ok_or("no math box")?;
	m.set_text("2+3");
	text_behind(&v);
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	let first = |t: &DocTab| -> Option<MathBox> {
		stored_notes(t)
			.ok()?
			.paragraphs
			.iter()
			.flat_map(|p| p.items.iter())
			.find_map(|i| match i {
				Inline::Math(m) => Some(m.clone()),
				_ => None,
			})
	};
	let five = nspire_math::parse("5").map_err(|e| e.message)?;
	c.wait("result stored", || {
		first(&t).is_some_and(|m| m.result() == Some(Ok(five.clone())) && m.setting("comp") == Some("2"))
	})?;
	check(v.results() == ["5"], || format!("{:?}", v.results()))?;
	w.activate("notes-deactivate");
	check(first(&t).is_some_and(|m| !m.active() && m.result().is_some()), || {
		format!("{:?}", first(&t))
	})?;
	let path = c.h.home.join("stored-result.tns");
	keep_sample(&t, "notes-stored-result")?;
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path.clone());
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	check(v.results() == ["5"], || {
		format!("deactivated box shows {:?}", v.results())
	})?;
	check(first(&t).is_some_and(|m| !m.active()), || format!("{:?}", first(&t)))?;
	let copy = c.h.home.join("stored-result-copy.tns");
	w.save_tab_to(&t, &copy)?;
	check(std::fs::read(&copy).ok() == std::fs::read(&path).ok(), || {
		"a stored result changed on an unedited save".into()
	})?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// A stored result gives way to the current value once a variable changed: back on the page, an active box shows
/// what it evaluates to now, not the result stored before the change.
fn editor_notes_result_follows_variables(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	w.activate("notes-math-box");
	let m = v.math_boxes().pop().ok_or("no math box")?;
	m.set_text("a+1");
	text_behind(&v);
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	// Only Giac answers a+1, before and after a has a value.
	let cas = giac("editor_notes_result_follows_variables");
	if cas {
		c.wait("result stored", || {
			stored_notes(&t).is_ok_and(|n| {
				n.paragraphs
					.iter()
					.flat_map(|p| p.items.iter())
					.any(|i| matches!(i, nspire_doc::apps::Inline::Math(m) if m.result().is_some()))
			})
		})?;
		// Undo takes the stored result away and Redo brings back exactly what was stored.
		let stored = format!("{:?}", stored_notes(&t)?);
		w.activate("undo");
		c.wait("result undone", || {
			stored_notes(&t).is_ok_and(|n| {
				!n.paragraphs
					.iter()
					.flat_map(|p| p.items.iter())
					.any(|i| matches!(i, nspire_doc::apps::Inline::Math(m) if m.result().is_some()))
			})
		})?;
		w.activate("redo");
		c.wait("result redone", || {
			stored_notes(&t).is_ok_and(|n| format!("{n:?}") == stored)
		})?;
	}
	t.insert_page();
	t.insert_app(NewApp::Calculator);
	c.wait("page 1.2", || {
		t.page() == PageId { problem: 0, page: 1 } && t.calc_view().is_some()
	})?;
	calc_type(c, "a:=5", false)?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Notes page again", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	c.wait("the box shows the new value", || {
		!cas || v.results().first().is_some_and(|r| r == "6")
	})
	.map_err(|e| format!("{e}: {:?}", v.results()))?;
	keep_sample(&t, "notes-variables")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The Actions menu: disabled states in text, Approximate (Ctrl+Enter), Evaluate, Deactivate All and Activate All.
fn editor_notes_actions(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::Inline;
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	v.view.grab_focus();
	focus_main(c)?;
	c.h.pump(50);
	for (action, on) in [
		("notes-evaluate", false),
		("notes-approximate", false),
		("notes-deactivate", false),
		("notes-activate", false),
		("notes-deactivate-all", true),
		("notes-activate-all", true),
		("calc-menu", false),
	] {
		check(w.action_enabled(action) == on, || format!("{action} in text"))?;
	}
	// (text, active, comp, stored result) of each box.
	let boxes = |t: &DocTab| -> Vec<(String, bool, String, String)> {
		stored_notes(t)
			.map(|n| {
				n.paragraphs
					.iter()
					.flat_map(|p| p.items.iter())
					.filter_map(|i| match i {
						Inline::Math(m) => Some((
							m.text().to_owned(),
							m.active(),
							m.setting("comp").unwrap_or_default().to_owned(),
							match m.result() {
								Some(Ok(n)) => nspire_math::to_linear(&n),
								_ => String::new(),
							},
						)),
						_ => None,
					})
					.collect()
			})
			.unwrap_or_default()
	};
	let row = |text: &str, active: bool, comp: &str, result: &str| {
		(text.to_owned(), active, comp.to_owned(), result.to_owned())
	};
	w.activate("notes-math-box");
	let m = v.math_boxes().pop().ok_or("no math box")?;
	m.set_text("1/3");
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+Return"])?;
	c.wait("approximated and stored", || {
		boxes(&t) == [row("1/3", true, "3", "0.333333")]
	})
	.map_err(|e| format!("{e}: {:?}", boxes(&t)))?;
	c.wait("Approximate enabled in a box", || w.action_enabled("notes-approximate"))?;
	let b = v.buffer();
	b.place_cursor(&b.end_iter());
	w.activate("notes-math-box");
	let m2 = v.math_boxes().pop().ok_or("no second box")?;
	m2.set_text("2+3");
	c.wait("Evaluate enabled", || w.action_enabled("notes-evaluate"))?;
	w.activate("notes-evaluate");
	c.wait("evaluated and stored", || {
		boxes(&t) == [row("1/3", true, "3", "0.333333"), row("2+3", true, "2", "5")]
	})
	.map_err(|e| format!("{e}: {:?}", boxes(&t)))?;
	w.activate("notes-deactivate-all");
	check(
		boxes(&t) == [row("1/3", false, "3", "0.333333"), row("2+3", false, "2", "5")],
		|| format!("{:?}", boxes(&t)),
	)?;
	w.activate("undo");
	c.wait("Deactivate All undone in one step", || {
		boxes(&t).iter().all(|(_, active, _, _)| *active)
	})?;
	w.activate("notes-deactivate-all");
	w.activate("notes-activate-all");
	c.wait("Activate All", || {
		boxes(&t).iter().all(|(_, active, _, _)| *active)
			&& t.notes_view().is_some_and(|v| v.results() == ["0.333333", "5"])
	})
	.map_err(|e| format!("{e}: {:?}", t.notes_view().map(|v| v.results())))?;
	// Calculations inserts into the box with the keyboard; a box has no `Ans`.
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	b.place_cursor(&b.end_iter());
	w.activate("notes-math-box");
	let m3 = v.math_boxes().pop().ok_or("no third box")?;
	c.wait("Calculations enabled in a box", || w.action_enabled("calc-menu"))?;
	w.show_toolbox("tools");
	let root = w.win.upcast_ref::<gtk::Widget>();
	expand_all(root);
	find_label(root, "6:Calculations").ok_or("no Calculations")?;
	find_label(root, "1:Define Variables").ok_or("no Define Variables")?;
	let click = |label: &str| -> Result<(), String> {
		find_label(root, label)
			.and_then(|l| l.parent())
			.and_then(|b| b.downcast::<gtk::Button>().ok())
			.ok_or_else(|| format!("no {label} button"))?
			.emit_clicked();
		Ok(())
	};
	click("1:Convert to Decimal")?;
	check(m3.text() == "\u{25b6}Decimal", || m3.text())?;
	m3.set_text("");
	click("3:Factor")?;
	check(m3.text() == "factor()", || m3.text())?;
	c.h.shot("36-notes-calculations.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Insert ▸ Chem Box with Ctrl+E: typed text shown as TI shows it, stored with `flags="32"`, never evaluated.
fn editor_notes_chem_box(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::Inline;
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	v.view.grab_focus();
	focus_main(c)?;
	c.wait("Chem Box enabled", || w.action_enabled("notes-chem-box"))?;
	c.h.xdotool(&["key", "ctrl+e"])?;
	c.wait("chem box", || v.chem_boxes().len() == 1)?;
	let e = v.chem_boxes().pop().ok_or("no chem box")?;
	type_keys(c, "H2O+O2")?;
	c.wait("chem text", || e.text() == "H\u{2082}O + O\u{2082}")
		.map_err(|err| format!("{err}: {:?}", e.text()))?;
	c.h.shot("35-chem-box.png")?;
	v.flush();
	let stored: Vec<String> = stored_notes(&t)?
		.paragraphs
		.iter()
		.flat_map(|p| p.items.iter())
		.filter_map(|i| match i {
			Inline::Other(e) => Some(e.to_xml()),
			_ => None,
		})
		.collect();
	check(
		stored
			== [
				"<node name=\"0el\" flags=\"32\"><node name=\"0el\"><leaf name=\"0text\">H\u{2082}O + O\u{2082}</leaf>\
			     </node></node>",
			],
		|| format!("{stored:?}"),
	)?;
	check(v.results().is_empty() && v.math_boxes().is_empty(), || {
		format!("evaluated: {:?}", v.results())
	})?;
	keep_sample(&t, "notes-chem-box")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

fn editor_settings(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = tab(c)?;
	w.activate("document-settings");
	let (dlg, text) = c.h.dialog("Document Settings", 10)?;
	for label in ["Display Digits:", "Angle:", "Calculation Mode:", "General Settings"] {
		check(text.contains(label), || text.clone())?;
	}
	c.h.shot("22-document-settings.png")?;
	let combo = |name: &str| {
		find_named(dlg.upcast_ref(), name)
			.and_then(|w| w.downcast::<gtk::DropDown>().ok())
			.ok_or_else(|| format!("no {name}"))
	};
	check(combo("ddig")?.selected() == 6, || "Float6".into())?;
	combo("angf")?.set_selected(1);
	combo("ddig")?.set_selected(3);
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("settings stored", || {
		t.doc.borrow().setting("angf").as_deref() == Some("2")
	})?;
	check(t.doc.borrow().setting("ddig").as_deref() == Some("4"), || {
		"Float3".into()
	})?;
	let all = texts(w.win.upcast_ref()).join("\n");
	check(all.contains("DEG"), || "angle mode in the page frame".into())?;
	let (_, r) = calc_type(c, "sin(30)", false)?;
	check(!giac("editor_settings") || r == "1/2", || r.clone())?;
	let (_, r) = calc_type(c, "1/7", true)?;
	check(r == "0.143", || r.clone())?;
	Ok(())
}

fn editor_pages(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = tab(c)?;
	w.activate("insert-page");
	c.wait("page 1.2", || t.page() == PageId { problem: 0, page: 1 })?;
	w.activate("insert-problem");
	c.wait("page 2.1", || t.page() == PageId { problem: 1, page: 0 })?;
	// A hidden Page Sorter is filled when it shows.
	w.show_toolbox("sorter");
	let all = texts(w.win.upcast_ref()).join("\n");
	check(all.contains("Problem 2") && all.contains("2.1"), || all.clone())?;
	c.h.shot("23-page-sorter.png")?;
	w.activate("prev-page");
	c.wait("back to 1.2", || t.page() == PageId { problem: 0, page: 1 })?;
	// Page Sorter selection navigates.
	let row = find_named(w.sorter.upcast_ref(), "page:0:0")
		.and_then(|r| r.downcast::<gtk::ListBoxRow>().ok())
		.ok_or("sorter row 1.1")?;
	w.sorter.select_row(Some(&row));
	c.wait("sorter goes to 1.1", || t.page() == PageId { problem: 0, page: 0 })?;
	// Drag 1.1 behind the empty page, then undo.
	t.move_page(PageId { problem: 0, page: 0 }, PageId { problem: 0, page: 1 });
	c.wait("moved", || {
		t.doc
			.borrow()
			.problem(0)
			.and_then(|p| p.page(1))
			.is_ok_and(|p| p.pane_count() == 1)
	})?;
	w.activate("undo");
	c.wait("move undone", || {
		t.doc
			.borrow()
			.problem(0)
			.and_then(|p| p.page(0))
			.is_ok_and(|p| p.pane_count() == 1)
	})?;
	// Delete the empty page 1.2 and problem 2 (its last page: TI asks).
	t.go_to(PageId { problem: 0, page: 1 });
	w.activate("delete-page");
	c.wait("page deleted", || {
		t.doc.borrow().problem(0).is_ok_and(|p| p.page_count() == 1)
	})?;
	t.go_to(PageId { problem: 1, page: 0 });
	w.activate("delete-page");
	let text = c.h.answer("Delete Page", "Yes")?;
	check(text.contains("Would you like to delete last page?"), || text.clone())?;
	c.wait("problem deleted", || t.doc.borrow().problem_count() == 1)?;
	w.show_toolbox("explorer");
	Ok(())
}

fn editor_notes(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = tab(c)?;
	w.activate("insert-notes");
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	b.insert_at_cursor("Hello world");
	b.select_range(&b.iter_at_offset(6), &b.iter_at_offset(11));
	w.activate("notes-bold");
	b.place_cursor(&b.end_iter());
	b.insert_at_cursor("\nSum: ");
	w.activate("notes-math-box");
	focus_main(c)?;
	c.h.xdotool(&["type", "--delay", "20", "2+3*a"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("math box result", || v.results() == ["17"])?;
	v.flush();
	let notes = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::App::Notes(n)) => n,
		other => return Err(format!("{other:?}")),
	};
	// Enter opened an empty box in a new line.
	check(notes.plain_text() == "Hello world\nSum: 2+3*a\n", || notes.plain_text())?;
	let bold: Vec<String> = notes.paragraphs[0]
		.items
		.iter()
		.filter_map(|i| match i {
			nspire_doc::apps::Inline::Text(r) if notes.format_of(r.format).bold => Some(r.text.clone()),
			_ => None,
		})
		.collect();
	check(bold == ["world"], || format!("{bold:?}"))?;
	c.h.shot("24-notes.png")?;
	// Italic while typing, then Undo of the whole typing burst.
	b.place_cursor(&b.end_iter());
	w.activate("notes-italic");
	b.insert_at_cursor(" done");
	v.flush();
	check(v.text().ends_with("2+3*a\n done"), || v.text())?;
	let stored = match t.doc.borrow().pane(t.active_pane()).and_then(|p| p.app()) {
		Ok(nspire_doc::App::Notes(n)) => n.plain_text(),
		other => format!("{other:?}"),
	};
	check(stored.ends_with("2+3*a\n done"), || format!("stored: {stored:?}"))?;
	w.activate("undo");
	c.wait("typing undone", || {
		t.notes_view().is_some_and(|v| v.text() == "Hello world\nSum: 2+3*a\n")
	})
	.map_err(|e| format!("{e}: {:?}", t.notes_view().map(|v| v.text())))?;
	Ok(())
}

fn editor_python(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = tab(c)?;
	w.activate("insert-python");
	let (dlg, _) = c.h.dialog("New", 10)?;
	c.h.wait("the dialog in front", 10, || dlg.is_active())?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("Escape closes the dialog", || !dlg.is_visible())?;
	w.activate("insert-python");
	let (dlg, text) = c.h.dialog("New", 10)?;
	check(text.contains("Name:"), || text.clone())?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("hello");
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("Python editor", || t.python_view().is_some())?;
	let v = t.python_view().ok_or("python")?;
	v.buffer()
		.set_text("n = int(input('n? '))\nfor i in range(2):\n    print('Hello', n * 2 + i)\n");
	c.h.shot("25-python-editor.png")?;
	w.activate("python-run");
	c.wait("Shell page", || !t.shell_views().is_empty())?;
	c.h.wait("input prompt", 20, || t.python.transcript().contains("n? "))?;
	let shell = t.shell_views().first().cloned().ok_or("shell")?;
	shell.entry.set_text("20");
	shell.entry.emit_activate();
	c.h.wait("program output", 20, || t.python.transcript().contains("Hello 41"))?;
	c.h.wait("finished", 10, || !t.python.running())?;
	shell.entry.set_text("n + 1");
	shell.entry.emit_activate();
	c.h.wait("shell expression", 20, || {
		t.python.transcript().ends_with("21\n") && !t.python.running()
	})?;
	shell.entry.set_text("undefined_name");
	shell.entry.emit_activate();
	c.h.wait("error shown", 20, || t.python.transcript().contains("NameError"))?;
	c.h.shot("26-python-shell.png")?;
	let src = t
		.doc
		.borrow()
		.file("hello.py")
		.map(|f| String::from_utf8_lossy(&f.data).into_owned());
	check(
		src.as_deref().is_some_and(|s| s.contains("print('Hello', n * 2 + i)")),
		|| format!("{src:?}"),
	)?;
	Ok(())
}

/// Red, green, blue of a pixel of the Python drawing screen.
fn screen_pixel(t: &DocTab, x: usize, y: usize) -> Option<(u8, u8, u8)> {
	let mut image = python::render(&t.python.canvas())?;
	let stride = usize::try_from(image.stride()).ok()?;
	let data = image.data().ok()?;
	let word = u32::from_ne_bytes(data.get(y * stride + x * 4..y * stride + x * 4 + 4)?.try_into().ok()?);
	let [_, r, g, b] = word.to_be_bytes();
	Some((r, g, b))
}

/// A program that draws takes over the Shell page with the drawing screen; keys and the pointer reach
/// `get_key` and `get_mouse`; a key after the end brings the Shell back. F12 breaks, Esc goes to `get_key`.
fn editor_python_screen(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "draw".into(),
		source: String::new(),
	});
	let v = t.python_view().ok_or("python")?;
	v.buffer().set_text(
		"from ti_draw import *\nfrom ti_system import get_key, get_mouse\nset_color(255, 0, 0)\n\
		 fill_rect(10, 20, 30, 40)\nk = get_key(1)\nprint('key', k, get_mouse())\n",
	);
	w.activate("python-run");
	c.wait("Shell page", || !t.shell_views().is_empty())?;
	let shell = t.shell_views().first().cloned().ok_or("shell")?;
	c.wait("drawing screen", || t.python.drawing() && shell.showing_screen())?;
	c.wait("red rectangle", || screen_pixel(&t, 20, 30) == Some((255, 0, 0)))?;
	check(screen_pixel(&t, 50, 30) == Some((255, 255, 255)), || {
		format!("{:?}", screen_pixel(&t, 50, 30))
	})?;
	c.h.shot("28-python-screen.png")?;
	focus_main(c)?;
	let area = &shell.screen;
	let pt = area
		.compute_point(
			&w.win,
			&gtk::graphene::Point::new(area.width() as f32 / 2.0, area.height() as f32 / 2.0),
		)
		.ok_or("screen position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
	c.h.pump(200);
	check(area.has_focus(), || "the drawing screen has no keyboard focus".into())?;
	c.h.xdotool(&["key", "Return"])?;
	c.h.wait("program ended", 20, || !t.python.running())?;
	let log = t.python.transcript();
	let mouse = log
		.lines()
		.find_map(|l| l.strip_prefix("key enter ("))
		.and_then(|r| r.strip_suffix(')'))
		.and_then(|r| r.split_once(", "))
		.and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?)));
	check(
		mouse.is_some_and(|(x, y)| (157..=160).contains(&x) && (104..=107).contains(&y)),
		|| log.clone(),
	)?;
	check(shell.showing_screen(), || "the drawing stays until a key".into())?;
	c.h.xdotool(&["key", "space"])?;
	c.wait("Shell back", || !t.python.drawing() && !shell.showing_screen())?;
	c.wait("input line focused", || {
		shell.entry.has_focus() || shell.entry.focus_child().is_some()
	})?;
	// Text mode: Esc reaches a program that reads keys, F12 breaks one that does not.
	shell.entry.set_text("from ti_system import get_key");
	shell.entry.emit_activate();
	c.h.wait("import", 20, || !t.python.running())?;
	shell.entry.set_text("while get_key() != 'esc': pass");
	shell.entry.emit_activate();
	c.h.wait("loop running", 20, || t.python.running())?;
	c.h.pump(200);
	c.h.xdotool(&["key", "Escape"])?;
	c.h.wait("Esc ends the loop", 20, || !t.python.running())?;
	check(!t.python.transcript().contains("KeyboardInterrupt"), || {
		t.python.transcript()
	})?;
	shell.entry.set_text("while True: pass");
	shell.entry.emit_activate();
	c.h.wait("loop running", 20, || t.python.running())?;
	c.h.pump(200);
	c.h.xdotool(&["key", "F12"])?;
	c.h.wait("F12 breaks", 20, || !t.python.running())?;
	check(t.python.transcript().contains("KeyboardInterrupt"), || {
		t.python.transcript()
	})?;
	// F12 also breaks a program waiting at input(); the next line is a command again.
	python::clear_history(&t);
	shell.entry.set_text("input('q? ')");
	shell.entry.emit_activate();
	c.h.wait("input prompt", 20, || t.python.transcript().contains("q? "))?;
	c.h.xdotool(&["key", "F12"])?;
	c.h.wait("F12 breaks input()", 20, || {
		!t.python.running() && t.python.transcript().contains("KeyboardInterrupt")
	})?;
	shell.entry.set_text("6 * 7");
	shell.entry.emit_activate();
	c.h.wait("a command after the Break", 20, || {
		t.python.transcript().ends_with("42\n")
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The editor's Run menu (Check Syntax & Save with Ctrl+B, Go to Shell), the Shell's Tools menu (Rerun Last
/// Program, Clear History), the Variables menu and the Shell's command recall.
fn editor_python_tools(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	// With a handheld, Install as Python module is there.
	c.backend.detach(PORT);
	c.wait("no handheld", || w.handheld_labels().is_empty())?;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "tools".into(),
		source: String::new(),
	});
	let v = t.python_view().ok_or("python")?;
	v.buffer().set_text("x = 1\nif x\n    pass\n");
	focus_main(c)?;
	v.view.grab_focus();
	c.h.xdotool(&["key", "ctrl+b"])?;
	let text = c.h.answer("Error", "OK")?;
	check(text.contains("Line 2: SyntaxError"), || text.clone())?;
	let b = v.buffer();
	check(b.iter_at_mark(&b.get_insert()).line() == 1, || {
		"cursor not on line 2".into()
	})?;
	check(
		t.doc
			.borrow()
			.file("tools.py")
			.is_some_and(|f| f.data.starts_with(b"x = 1\nif x")),
		|| "Check Syntax & Save stores the program".into(),
	)?;
	b.set_text("x = 41\ndef f():\n    return x + 1\n");
	// The header says that a valid program is saved, until the text changes.
	let header = || v.root.first_child().and_downcast::<gtk::Label>().map(|l| l.label());
	let named = header();
	w.activate("python-check");
	c.wait("saved", || header().as_deref() == Some("tools.py saved successfully"))
		.map_err(|e| format!("{e}: {:?}", header()))?;
	check(c.h.window("Error").is_none(), || {
		"a valid program reported an error".into()
	})?;
	b.place_cursor(&b.start_iter());
	check(header() == named, || format!("after the cursor moved: {:?}", header()))?;
	b.place_cursor(&b.end_iter());
	w.activate("python-check");
	c.wait("saved again", || {
		header().as_deref() == Some("tools.py saved successfully")
	})?;
	b.insert_at_cursor("\n");
	check(header() == named, || format!("{:?}", header()))?;
	w.activate("python-go-shell");
	c.wait("Shell page", || {
		t.active_kind() == Some(nspire_doc::AppKind::PythonShell)
	})?;
	check(t.python.transcript().is_empty(), || "Go to Shell does not run".into())?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("editor", || t.python_view().is_some())?;
	w.activate("python-run");
	c.wait("Shell page", || !t.shell_views().is_empty())?;
	c.h.wait("finished", 20, || {
		!t.python.running() && t.python.globals().iter().any(|n| n == "f")
	})?;
	check(t.python.globals() == ["f", "x"], || format!("{:?}", t.python.globals()))?;
	check(w.action_enabled("python-var"), || "python-var is disabled".into())?;
	let shell = t.shell_views().first().cloned().ok_or("shell")?;
	// The Shell's menu: TI's Tools, Edit and Variables; items the app lacks are insensitive.
	check(t.python.run_globals() == ["f", "x"], || {
		format!("{:?}", t.python.run_globals())
	})?;
	w.show_toolbox("tools");
	let root = w.win.upcast_ref::<gtk::Widget>();
	expand_all(root);
	for label in [
		"1:Rerun Last Program  (Ctrl+R)",
		"7:Jump to Bottom (Ctrl+1)",
		"9:More Modules",
		"A:Variables",
		"1:Vars: Last Run Program",
		"2:Vars: All",
	] {
		find_label(root, label).ok_or_else(|| format!("no {label}"))?;
	}
	let editor_item = find_label(root, "2:Go to Python Editor").ok_or("no Go to Python Editor")?;
	check(editor_item.is_sensitive(), || {
		"Go to Python Editor is insensitive".into()
	})?;
	// TI greys it in the Shell too.
	let install = find_label(root, "8:Install as Python module").ok_or("no Install")?;
	check(!install.is_sensitive(), || "Install is sensitive".into())?;
	activate_with(c, "python-menu", "len(\u{E007})")?;
	check(
		shell.entry.text() == "len(\u{E007})" && shell.entry.selection_bounds() == Some((4, 5)),
		|| format!("{:?} {:?}", shell.entry.text(), shell.entry.selection_bounds()),
	)?;
	shell.entry.set_text("");
	activate_with(c, "python-menu", "print( )\r")?;
	check(
		shell.entry.text() == "print( )" && shell.entry.selection_bounds() == Some((6, 7)),
		|| format!("{:?} {:?}", shell.entry.text(), shell.entry.selection_bounds()),
	)?;
	shell.entry.set_text("");
	WidgetExt::activate_action(&w.win, "win.python-var", Some(&"x".to_variant())).map_err(|e| e.to_string())?;
	check(shell.entry.text() == "x", || shell.entry.text().to_string())?;
	shell.entry.set_text("f()");
	shell.entry.emit_activate();
	c.h.wait("f()", 20, || {
		t.python.transcript().ends_with("42\n") && !t.python.running()
	})?;
	focus_main(c)?;
	shell.entry.grab_focus();
	c.h.xdotool(&["key", "Up"])?;
	c.wait("recall", || shell.entry.text() == "f()")?;
	let root = w.win.upcast_ref::<gtk::Widget>();
	find_label(root, "4:Clear History")
		.and_then(|l| l.parent())
		.and_downcast::<gtk::Button>()
		.ok_or("no Clear History button")?
		.emit_clicked();
	check(t.python.transcript().is_empty(), || t.python.transcript())?;
	shell.entry.set_text("x");
	shell.entry.emit_activate();
	c.h.wait("variables survive Clear History", 20, || {
		t.python.transcript().ends_with("41\n")
	})?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("editor", || t.python_view().is_some())?;
	t.python_view().ok_or("python")?.buffer().set_text("print('again')\n");
	w.activate("python-go-shell");
	c.wait("Shell page", || {
		t.active_kind() == Some(nspire_doc::AppKind::PythonShell)
	})?;
	let again = ">>>#Running tools.py\n>>>from tools import *\nagain\n";
	let reran = |n: usize| !t.python.running() && t.python.transcript().matches(again).count() == n;
	w.activate("python-rerun");
	c.h.wait("rerun", 20, || reran(1))
		.map_err(|e| format!("{e}: {:?}", t.python.transcript()))?;
	// The key that its menu shows.
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+r"])?;
	c.h.wait("Ctrl+R in the Shell", 20, || reran(2))
		.map_err(|e| format!("{e}: {:?}", t.python.transcript()))?;
	// The Shell's variables are in the Python pages' tools only.
	shell.entry.set_text("y = 1");
	shell.entry.emit_activate();
	c.h.wait("y", 20, || t.python.globals() == ["y"])?;
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator page", || {
		t.active_kind() == Some(nspire_doc::AppKind::Calculator)
	})?;
	let menu = t.tools_menu().ok_or("tools")?;
	let headings: Vec<String> = (0..menu.n_items())
		.filter_map(|s| menu.item_link(s, "section"))
		.filter_map(|s| {
			s.item_attribute_value(0, "label", Some(glib::VariantTy::STRING))?
				.get::<String>()
		})
		.collect();
	check(headings == ["Actions"], || format!("{headings:?}"))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The Python editor's menu in Document Tools: TI's tree and keys, a snippet clicked into an empty program with its
/// first field selected and replaced by a typed key, the fields stored in the program.
fn editor_python_menu(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "snip".into(),
		source: String::new(),
	});
	let v = t.python_view().ok_or("python")?;
	w.show_toolbox("tools");
	let root = w.win.upcast_ref::<gtk::Widget>();
	expand_all(root);
	for label in [
		"1:Actions",
		"7:Install as Python module",
		"2:Check Syntax & Save (Ctrl+B)",
		"A:More Modules",
		"B:TI Draw",
		"H:I2C",
	] {
		find_label(root, label).ok_or_else(|| format!("no {label}"))?;
	}
	check(find_label(root, "A:Variables").is_none(), || {
		"the editor has a Variables item".into()
	})?;
	let open_item = find_label(root, "2:Open...").ok_or("no Open...")?;
	check(open_item.is_sensitive(), || "Open... is insensitive".into())?;
	let item = find_label(root, "4:for index in range(size):").ok_or("no for")?;
	item.parent()
		.and_downcast::<gtk::Button>()
		.ok_or("no for button")?
		.emit_clicked();
	let b = v.buffer();
	check(v.source() == "for \u{E008} in range(\u{E003}):\n  \u{E001}", || {
		format!("{:?}", v.source())
	})?;
	check(
		b.selection_bounds().map(|(s, e)| (s.offset(), e.offset())) == Some((4, 5)),
		|| "the first field is not selected".into(),
	)?;
	focus_main(c)?;
	v.view.grab_focus();
	type_keys(c, "i")?;
	let want = "for i in range(\u{E003}):\n  \u{E001}";
	check(v.source() == want, || format!("{:?}", v.source()))?;
	c.wait("program stored", || {
		t.doc
			.borrow()
			.file("snip.py")
			.is_some_and(|f| f.data == want.as_bytes())
	})?;
	check(item.is_mapped(), || "storing rebuilt Document Tools".into())?;
	keep_sample(&t, "python-snippet")?;
	// The last item is the module used last. A snippet that Math has too does not change it from there.
	expand_all(root);
	activate_with(c, "python-menu", "exp( )")?;
	c.h.pump(100);
	check(find_label(root, "B:TI Draw").is_some(), || {
		"Math changed the last item".into()
	})?;
	find_label(root, "4:.real")
		.ok_or("no .real")?
		.parent()
		.and_downcast::<gtk::Button>()
		.ok_or("no .real button")?
		.emit_clicked();
	c.wait("the last item is Complex Math", || {
		find_label(root, "B:Complex Math").is_some() && find_label(root, "B:TI Draw").is_none()
	})?;
	check(v.source().contains(".real"), || format!("{:?}", v.source()))?;
	c.h.shot("python-last-module.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

fn find_dropdown(w: &gtk::Widget) -> Option<gtk::DropDown> {
	if let Some(d) = w.downcast_ref::<gtk::DropDown>() {
		return Some(d.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(d) = find_dropdown(&ch) {
			return Some(d);
		}
		c = ch.next_sibling();
	}
	None
}

/// The New dialog's program types, and Actions ▸ Install as Python Module into a simulated handheld's `/PyLib`.
fn editor_python_module(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let attached = c.backend.sims.lock().unwrap().iter().any(|(p, _, _)| p == PORT);
	if !attached {
		c.connect()?;
	}
	let t = w.new_document();
	w.activate("insert-python");
	let (dlg, text) = c.h.dialog("New", 10)?;
	check(text.contains("Type:"), || text.clone())?;
	find_entry(dlg.upcast_ref()).ok_or("name entry")?.set_text("mymod");
	let kind = find_dropdown(dlg.upcast_ref()).ok_or("type")?;
	check(kind.model().is_some_and(|m| m.n_items() == 9), || "nine types".into())?;
	kind.set_selected(5);
	check(
		kind.selected_item()
			.and_downcast::<gtk::StringObject>()
			.is_some_and(|s| s.string() == "Plotting (x,\u{2009}y) & Text"),
		|| "type list".into(),
	)?;
	common::find_button(dlg.upcast_ref(), "OK").ok_or("OK")?.emit_clicked();
	c.wait("Python editor", || t.python_view().is_some())?;
	let v = t.python_view().ok_or("python")?;
	check(
		v.source().starts_with("# Plotting (x,y) & Text\n#====")
			&& v.source().ends_with(
				"plt.window(\u{E046},\u{E047},\u{E044},\u{E045})\nplt.grid(1,1,\"dotted\")\nplt.axes(\"on\")\n",
			),
		|| v.source(),
	)?;
	// The caret waits on the empty line after the text, as in TI.
	let b = v.buffer();
	check(b.iter_at_mark(&b.get_insert()).is_end(), || {
		"caret not at the end".into()
	})?;
	c.wait("install enabled", || w.action_enabled("python-install"))?;
	// A syntax error stops the install.
	v.buffer().set_text("def value(:\n");
	w.activate("python-install");
	c.h.answer("Error", "OK")?;
	c.h.pump(300);
	check(c.sim().file("/PyLib/mymod.tns").is_none(), || {
		"installed with an error".into()
	})?;
	v.buffer().set_text("def value():\n    return 42\n");
	w.activate("python-install");
	c.wait("module on the handheld", || c.sim().file("/PyLib/mymod.tns").is_some())?;
	let bytes = c.sim().file("/PyLib/mymod.tns").ok_or("module")?;
	let doc = Document::open(&bytes).map_err(|e| e.to_string())?;
	let src = doc
		.file("mymod.py")
		.map(|f| String::from_utf8_lossy(&f.data).into_owned());
	check(src.as_deref() == Some("def value():\n    return 42\n"), || {
		format!("{src:?}")
	})?;
	// The Shell's item lists the document's programs first.
	t.insert_app(NewApp::PythonEditor {
		name: "second".into(),
		source: "two = 2\n".into(),
	});
	t.insert_app(NewApp::PythonShell);
	c.wait("Shell", || t.shell_view().is_some())?;
	focus_main(c)?;
	c.wait("install enabled in the Shell", || w.action_enabled("python-install"))?;
	w.activate("python-install");
	c.h.pump(400);
	c.h.xdotool(&["key", "Down", "Return"])?;
	c.wait("the second module", || c.sim().file("/PyLib/second.tns").is_some())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	if !attached {
		c.backend.detach(PORT);
		c.wait("handheld gone", || w.selected_handheld().is_none())?;
	}
	Ok(())
}

fn editor_save_reopen(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let t = tab(c)?;
	let path = c.docs.join("Editor Test.tns");
	w.save_tab_to(&t, &path)?;
	check(!t.dirty() && w.document_titles() == ["Editor Test"], || {
		format!("{:?}", w.document_titles())
	})?;
	check(w.win.title().as_deref() == Some("Editor Test - Nspire Desktop"), || {
		format!("{:?}", w.win.title())
	})?;
	if let Some(out) = std::env::var_os("NSPIRE_EDITOR_OUT") {
		std::fs::copy(&path, PathBuf::from(out).join("editor-test.tns")).map_err(|e| e.to_string())?;
	}
	w.activate("close-document");
	c.wait("closed", || w.document_titles().is_empty())?;
	w.open_computer_document(path.clone());
	c.wait("reopened", || w.document_titles() == ["Editor Test"])?;
	let t = tab(c)?;
	let rows = calc_rows(c);
	let cas = giac("editor_save_reopen");
	check(
		rows.len() == 10 && (!cas || rows[2].1 == "x=\u{2212}\u{221a}(2) or x=\u{221a}(2)"),
		|| format!("{rows:?}"),
	)?;
	let (_, r) = calc_type(c, "f(a)", false)?;
	check(r == "23", || format!("variables survive saving: {r}"))?;
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("notes", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	check(v.text() == "Hello world\nSum: 2+3*a\n", || v.text())?;
	c.wait("math box evaluated", || v.results() == ["17"])?;
	let b = v.buffer();
	let bold = b.tag_table().lookup("bold").ok_or("bold tag")?;
	check(
		b.iter_at_offset(7).has_tag(&bold) && !b.iter_at_offset(2).has_tag(&bold),
		|| "bold survives saving".into(),
	)?;
	t.go_to(PageId { problem: 0, page: 2 });
	c.wait("python", || t.python_view().is_some())?;
	let src = t.python_view().map(|v| v.source()).unwrap_or_default();
	check(src.contains("input('n? ')"), || src.clone())?;
	c.h.shot("27-reopened.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().is_empty())?;
	// Saving without edits writes the document back byte for byte.
	for name in ["Getting Started.tns", "Python Demo.tns"] {
		let original = std::fs::read(c.docs.join(name)).map_err(|e| e.to_string())?;
		w.open_computer_document(c.docs.join(name));
		let stem = name.trim_end_matches(".tns").to_owned();
		c.wait("opened", || w.document_titles() == [stem.clone()])?;
		let copy = c.h.home.join(format!("copy-{name}"));
		w.save_tab_to(&tab(c)?, &copy)?;
		let saved = std::fs::read(&copy).map_err(|e| e.to_string())?;
		check(saved == original, || format!("{name} changed on an unedited save"))?;
		w.activate("close-document");
		c.wait("closed", || w.document_titles().is_empty())?;
	}
	Ok(())
}

fn editor_read_only(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let path = c.docs.join("Locked Lesson.tns");
	std::fs::write(&path, read_only_doc()).map_err(|e| e.to_string())?;
	let original = std::fs::read(&path).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("read-only document opened", || w.document_titles() == ["Locked Lesson"])?;
	let t = tab(c)?;
	check(t.is_read_only(), || "readOnlyMode was not detected".into())?;
	check(t.display_name() == "Locked Lesson (Read Only)", || t.display_name())?;
	check(t.tab_label.label().contains("(Read Only)"), || {
		t.tab_label.label().to_string()
	})?;
	check(w.win.title().is_some_and(|s| s.contains("(Read Only)")), || {
		format!("{:?}", w.win.title())
	})?;
	check(texts(t.root.upcast_ref()).join("\n").contains("(Read Only)"), || {
		"page header has no read-only marker".into()
	})?;
	check(t.bytes().map_err(|e| e.to_string())? == original, || {
		"viewing the document changed its bytes".into()
	})?;
	// Each page takes changes; Save keeps the file and wants another name.
	for action in [
		"document-settings",
		"insert-page",
		"delete-page",
		"calc-menu",
		"convert-computer",
		"save",
	] {
		check(w.action_enabled(action), || format!("{action} is off"))?;
	}
	// A click in the Page Sorter shows the page and changes nothing.
	w.show_toolbox("sorter");
	focus_main(c)?;
	for page in [2, 1] {
		let row = sorter_row(c, &format!("page:0:{page}"))?;
		c.wait("the row", || row.height() > 50)?;
		let p = gtk::graphene::Point::new(30.0, 30.0);
		let p = row.compute_point(&w.win, &p).ok_or("no place")?;
		c.h.xdotool(&["mousemove", &p.x().to_string(), &p.y().to_string(), "click", "1"])?;
		c.wait("the clicked page", || t.page().page == page)?;
		c.h.pump(300);
		check(!t.dirty() && t.bytes().is_ok_and(|b| b == original), || {
			format!("a click on page {page} changed the document")
		})?;
	}
	w.show_toolbox("explorer");
	c.wait("Notes page", || t.notes_view().is_some())?;
	t.notes_view().ok_or("notes")?.buffer().insert_at_cursor("my answer ");
	t.flush();
	check(t.dirty(), || "typing in Notes is no change".into())?;
	let refused = w.save_tab_to(&t, &path);
	check(
		refused
			.as_ref()
			.is_err_and(|e| e.starts_with("This file is read only: Locked Lesson.tns.")),
		|| format!("{refused:?}"),
	)?;
	check(t.dirty() && std::fs::read(&path).is_ok_and(|b| b == original), || {
		"the read-only file changed".into()
	})?;
	check(
		w.save_tab_to(&t, &c.docs.join("no/such/copy.tns")).is_err() && t.is_read_only(),
		|| "a failed save took the mark away".into(),
	)?;
	// The copy is a normal document: Save works without a question.
	let copy = c.docs.join("My Lesson.tns");
	w.save_tab_to(&t, &copy)?;
	check(!t.dirty() && t.display_name() == "My Lesson", || t.display_name())?;
	check(w.win.title().is_some_and(|s| !s.contains("(Read Only)")), || {
		format!("{:?}", w.win.title())
	})?;
	t.notes_view().ok_or("notes")?.buffer().insert_at_cursor("and more ");
	t.flush();
	w.activate("save");
	c.wait("saved", || !t.dirty())?;
	let saved = std::fs::read(&copy).map_err(|e| e.to_string())?;
	let saved = nspire_doc::Document::open(&saved).map_err(|e| e.to_string())?;
	let notes = saved
		.pane(t.active_pane())
		.and_then(|p| p.app())
		.map_err(|e| e.to_string())?;
	let notes = format!("{notes:?}");
	check(!saved.read_only() && notes.contains("my answer and more"), || {
		notes.clone()
	})?;
	w.activate("close-document");
	c.wait("read-only document closed", || w.document_titles().is_empty())?;
	Ok(())
}

fn editor_unsaved_prompt(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(nspire_doc::NewApp::Notes);
	check(t.dirty(), || "edited".into())?;
	w.activate("close-document");
	let text = c.h.answer("Save Document", "Cancel")?;
	check(
		text.contains(&format!(
			"You have unsaved content in {}. Do you want to save before this document is closed?",
			t.name()
		)),
		|| text.clone(),
	)?;
	check(w.document_titles().len() == open + 1, || "Cancel keeps it".into())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	// Documents for the hardware check: one Notes and one Python document written by the app.
	if let Some(out) = std::env::var_os("NSPIRE_EDITOR_OUT").map(PathBuf::from) {
		let n = w.new_document();
		n.insert_app(nspire_doc::NewApp::Notes);
		let v = n.notes_view().ok_or("notes")?;
		let b = v.buffer();
		b.insert_at_cursor("Written by Nspire Desktop");
		b.select_range(&b.iter_at_offset(11), &b.iter_at_offset(25));
		w.activate("notes-bold");
		b.place_cursor(&b.end_iter());
		w.activate("notes-bold");
		b.insert_at_cursor("\nTwo plus three: ");
		v.insert_math_box();
		focus_main(c)?;
		c.h.xdotool(&["type", "2+3"])?;
		c.h.xdotool(&["key", "Return"])?;
		c.wait("math box result", || v.results() == ["5"])?;
		w.save_tab_to(&n, &out.join("nsdnotes.tns"))?;
		w.activate("close-document");
		c.wait("closed", || w.document_titles().is_empty())?;
		let p = w.new_document();
		p.insert_app(nspire_doc::NewApp::PythonEditor {
			name: "nsdhello".into(),
			source: String::new(),
		});
		let v = p.python_view().ok_or("python")?;
		v.buffer().set_text("for i in range(3):\n    print('Hello', i)\n");
		w.save_tab_to(&p, &out.join("nsdpython.tns"))?;
		w.activate("close-document");
		c.wait("closed", || w.document_titles().is_empty())?;
	}
	Ok(())
}

fn sorter_row(c: &Ctx, name: &str) -> Result<gtk::ListBoxRow, String> {
	find_named(c.w.sorter.upcast_ref(), name)
		.and_then(|r| r.downcast::<gtk::ListBoxRow>().ok())
		.ok_or_else(|| format!("no sorter row {name}"))
}

fn notes_text(t: &DocTab, pane: PaneId) -> String {
	match t.doc.borrow().pane(pane).and_then(|p| p.app()) {
		Ok(nspire_doc::App::Notes(n)) => n.plain_text(),
		other => format!("{other:?}"),
	}
}

fn page_count(t: &DocTab, problem: usize) -> usize {
	t.doc.borrow().problem(problem).map_or(0, |p| p.page_count())
}

fn pane(problem: usize, page: usize, pane: usize) -> PaneId {
	PaneId { problem, page, pane }
}

fn in_sorter(c: &Ctx) -> bool {
	gtk::prelude::GtkWindowExt::focus(&c.w.win).is_some_and(|f| f.is_ancestor(&c.w.sorter))
}

fn editor_page_ops(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let a = w.new_document();
	a.insert_app(NewApp::Notes);
	let v = a.notes_view().ok_or("notes")?;
	v.buffer().insert_at_cursor("first page");
	v.flush();
	w.show_toolbox("sorter");
	// Copy and paste with the Page Sorter's own keys; the keyboard stays there.
	focus_main(c)?;
	sorter_row(c, "page:0:0")?.grab_focus();
	c.h.xdotool(&["key", "ctrl+c"])?;
	c.h.xdotool(&["key", "ctrl+v"])?;
	c.wait("pasted page", || page_count(&a, 0) == 2)?;
	check(notes_text(&a, pane(0, 1, 0)) == "first page", || {
		notes_text(&a, pane(0, 1, 0))
	})?;
	check(a.page() == PageId { problem: 0, page: 1 } && in_sorter(c), || {
		format!("{:?}, sorter focused: {}", a.page(), in_sorter(c))
	})?;
	c.h.shot("28-page-sorter-paste.png")?;
	// Into another open document, and undo there.
	let b = w.new_document();
	sorter_row(c, "page:0:0")?.grab_focus();
	w.activate("paste");
	c.wait("pasted into the other document", || page_count(&b, 0) == 2)?;
	check(notes_text(&b, pane(0, 1, 0)) == "first page", || {
		notes_text(&b, pane(0, 1, 0))
	})?;
	w.activate("undo");
	c.wait("paste undone", || page_count(&b, 0) == 1)?;
	// Cut moves a page from one document to the other.
	w.show_tab(&a);
	for page in [0, 1] {
		w.sorter.select_row(Some(&sorter_row(c, &format!("page:0:{page}"))?));
		c.wait("page shown", || a.page() == PageId { problem: 0, page })?;
	}
	check(in_sorter(c), || {
		"selecting a page keeps the keyboard in the sorter".into()
	})?;
	w.activate("cut");
	c.wait("cut", || page_count(&a, 0) == 1)?;
	w.show_tab(&b);
	sorter_row(c, "page:0:0")?.grab_focus();
	w.activate("paste");
	c.wait("cut page pasted", || page_count(&b, 0) == 2)?;
	// Rename the problem in its row.
	w.activate("rename");
	let entry = find_named(w.sorter.upcast_ref(), "problem-name")
		.and_then(|e| e.downcast::<gtk::Entry>().ok())
		.ok_or("problem name entry")?;
	check(entry.is_mapped(), || "the name is not being edited".into())?;
	entry.set_text("Intro");
	entry.emit_activate();
	c.wait("renamed", || {
		b.doc.borrow().problem(0).is_ok_and(|p| p.name() == "Intro")
	})?;
	check(texts(w.sorter.upcast_ref()).iter().any(|s| s == "Intro"), || {
		texts(w.sorter.upcast_ref()).join("\n")
	})?;
	// A name typed without Enter stays when a page is clicked, and Escape gives it up.
	for (typed, key, want) in [("Part one", None, "Part one"), ("Lost", Some("Escape"), "Part one")] {
		w.activate("rename-problem");
		let entry = find_named(w.sorter.upcast_ref(), "problem-name")
			.and_then(|e| e.downcast::<gtk::Entry>().ok())
			.ok_or("problem name entry")?;
		entry.set_text(typed);
		match key {
			Some(k) => drop(c.h.xdotool(&["key", k])?),
			None => assert!(sorter_row(c, "page:0:1")?.grab_focus()),
		}
		c.h.pump(300);
		let name = b.doc.borrow().problem(0).map(|p| p.name()).unwrap_or_default();
		check(name == want && !entry.is_mapped(), || {
			format!("{typed}: the name is {name:?}")
		})?;
	}
	// Enter on an unchanged name stores nothing and closes the editor (an empty edit would leave it open).
	w.activate("rename-problem");
	let entry = find_named(w.sorter.upcast_ref(), "problem-name")
		.and_then(|e| e.downcast::<gtk::Entry>().ok())
		.ok_or("problem name entry")?;
	entry.emit_activate();
	check(!entry.is_mapped(), || "the name editor stayed open".into())?;
	// A page moves into a new problem; Delete in the sorter deletes it.
	w.activate("insert-problem");
	c.wait("problem 2", || b.doc.borrow().problem_count() == 2)?;
	b.move_page(PageId { problem: 0, page: 1 }, PageId { problem: 1, page: 0 });
	c.wait("moved to problem 2", || page_count(&b, 1) == 2)?;
	check(notes_text(&b, pane(1, 0, 0)) == "first page", || {
		notes_text(&b, pane(1, 0, 0))
	})?;
	w.sorter.select_row(Some(&sorter_row(c, "page:1:0")?));
	c.wait("2.1 shown", || b.page() == PageId { problem: 1, page: 0 })?;
	focus_main(c)?;
	w.focus_sorter();
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("deleted with the Delete key", || page_count(&b, 1) == 1)?;
	for t in [&a, &b] {
		w.show_tab(t);
		w.activate("close-document");
		c.h.answer("Save Document", "No")?;
	}
	c.wait("closed", || w.document_titles().len() == open)?;
	w.show_toolbox("explorer");
	Ok(())
}

fn has_aspect_frame(w: &gtk::Widget) -> bool {
	if w.is::<gtk::AspectFrame>() {
		return true;
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if has_aspect_frame(&ch) {
			return true;
		}
		c = ch.next_sibling();
	}
	false
}

/// Soak: rounds of documents, keypad typing, popups and menus in one process. Rounds 3 and 4 track every widget
/// they show; a closed document must leave none of them alive (a handler holding its own widget keeps it). With
/// `NSPIRE_GUI_SOAK=N` it runs N rounds and memory must level off once warm.
fn editor_soak(c: &Ctx) -> Result<(), String> {
	use glib::translate::ToGlibPtr;
	let long = std::env::var("NSPIRE_GUI_SOAK")
		.ok()
		.and_then(|s| s.parse::<usize>().ok());
	let n = long.unwrap_or(4).max(4);
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("show-keypad");
	let kp = &w.keypad;
	let key = |id: &str| kp.key(id).ok_or_else(|| format!("key {id}"));
	// Resident memory in KB (statm counts 4 KB pages).
	let rss = || {
		std::fs::read_to_string("/proc/self/statm")
			.ok()
			.and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
			.unwrap_or(0)
			* 4
	};
	// Widgets shown in the tracked rounds: index by address, a weak reference and the type name. A freed widget's
	// address can come back as a new widget, which is then tracked too.
	type Seen = (HashMap<usize, usize>, Vec<(glib::WeakRef<gtk::Widget>, String)>);
	let seen = RefCell::new(Seen::default());
	fn walk(w: &gtk::Widget, seen: &mut Seen) {
		let p: *mut gtk::ffi::GtkWidget = w.to_glib_none().0;
		if seen
			.0
			.get(&(p as usize))
			.is_none_or(|&i| seen.1[i].0.upgrade().is_none())
		{
			seen.0.insert(p as usize, seen.1.len());
			seen.1.push((w.downgrade(), w.type_().name().to_owned()));
		}
		let mut c = w.first_child();
		while let Some(x) = c {
			walk(&x, seen);
			c = x.next_sibling();
		}
	}
	let lost = || -> Vec<String> {
		let s = seen.borrow();
		let mut v: Vec<String> =
			s.1.iter()
				.filter(|(r, _)| r.upgrade().is_some_and(|x| x.root().is_none()))
				.map(|(_, t)| t.clone())
				.collect();
		v.sort();
		v
	};
	let (mut warm, mut lost3, start) = ((0, 0), Vec::new(), std::time::Instant::now());
	for round in 1..=n {
		let tracked = round == 3 || round == 4;
		let click = |ids: &[&str]| {
			ids.iter().try_for_each(|id| {
				key(id)?.emit_clicked();
				if tracked {
					gtk::Window::list_toplevels()
						.iter()
						.for_each(|t| walk(t, &mut seen.borrow_mut()));
				}
				Ok::<(), String>(())
			})
		};
		let t = w.new_document();
		if round == 1 {
			let tab = t.tab_label.parent().and_then(|b| b.parent()).ok_or("no tab widget")?;
			check(
				gtk::test_accessible_has_relation(&tab, gtk::AccessibleRelation::LabelledBy),
				|| "the document tab has no accessible name".into(),
			)?;
		}
		w.activate("insert-calculator");
		c.wait("calculator", || t.calc_view().is_some())?;
		let v = t.calc_view().ok_or("calculator")?;
		click(&["two", "plus", "three", "enter"])?;
		c.wait("evaluated", || v.rows().len() == 1)?;
		drop(v);
		click(&[
			"trigpopup",
			"right",
			"enter",
			"menu",
			"one",
			"esc",
			"esc",
			"catalog",
			"esc",
			"doc",
			"esc",
		])?;
		click(&["ctrl", "catalog", "down", "enter", "var", "esc"])?;
		w.activate("insert-notes");
		click(&["lch", "lci", "return", "shift", "lca"])?;
		drop(t);
		w.activate("close-document");
		c.h.answer("Save Document", "No")?;
		c.wait("closed", || w.document_titles().len() == open)?;
		c.h.pump(20);
		if round == 3 {
			lost3 = lost();
		} else if round == 4 {
			let lost4 = lost();
			check(lost4.len() <= lost3.len(), || {
				format!("a closed document left widgets alive: {lost4:?} (round 3: {lost3:?})")
			})?;
		}
		if round == (n * 3 / 10).max(1) {
			warm = (round, rss());
		}
		if long.is_some() && round % (n / 10).max(1) == 0 {
			eprintln!(
				"soak: round {round}/{n}, {} KB, {:.0} s",
				rss(),
				start.elapsed().as_secs_f64()
			);
		}
	}
	// shortcut: RSS is noisy in steps of a few hundred KB; below 100 rounds only the widget check counts.
	let per_round = rss().saturating_sub(warm.1) / u64::try_from(n - warm.0).unwrap_or(1).max(1);
	check(long.is_none_or(|n| n < 100) || per_round <= 16, || {
		format!("memory grows {per_round} KB a round after round {}", warm.0)
	})
}

/// The Keypad tab: keys drive the field with the keyboard and never take it; popups follow the keys.
fn editor_keypad(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	w.activate("show-keypad");
	c.wait("keypad tab", || w.toolbox_page().as_deref() == Some("keypad"))?;
	let kp = &w.keypad;
	let key = |id: &str| kp.key(id).ok_or_else(|| format!("key {id}"));
	// A user gtk.css restyles every button and box at user priority; the keypad keeps its faceplate.
	let hostile = gtk::CssProvider::new();
	hostile.load_from_string("button, box, grid { color: rgb(1, 2, 3); background-color: rgb(1, 2, 3); }");
	let display = gtk::prelude::WidgetExt::display(&w.win);
	gtk::style_context_add_provider_for_display(&display, &hostile, gtk::STYLE_PROVIDER_PRIORITY_USER);
	c.h.pump(100);
	let ink = key("esc")?.color();
	gtk::style_context_remove_provider_for_display(&display, &hostile);
	check((ink.red() - 0x14 as f32 / 255.0).abs() < 0.01, || {
		format!("esc text under a user gtk.css: {ink:?}")
	})?;
	// 1 on the new document's empty page picks the Calculator, as the page's numbered list says.
	key("one")?.emit_clicked();
	c.wait("1 inserts a Calculator", || t.calc_view().is_some())?;
	let v = t.calc_view().ok_or("calculator")?;
	let focus_is_entry = || GtkWindowExt::focus(&w.win).is_some_and(|f| &f == v.entry.upcast_ref::<gtk::Widget>());
	c.wait("entry has the keyboard", focus_is_entry)?;
	// A real click on a key types into the entry line, which keeps the keyboard.
	c.h.pump(200);
	c.h.focus(&w.win)?;
	let two = key("two")?;
	let pt = two
		.compute_point(&w.win, &gtk::graphene::Point::new(6.0, 6.0))
		.ok_or("key position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"])?;
	c.wait("click types 2", || v.entry.text() == "2")?;
	check(focus_is_entry(), || "the click took the keyboard".into())?;
	for id in ["plus", "three", "enter"] {
		key(id)?.emit_clicked();
	}
	c.wait("2+3 evaluated", || {
		v.rows().first().is_some_and(|(i, r)| i == "2+3" && r == "5")
	})?;
	// An operator on an empty line starts with Ans, as in TI; ctrl del clears the line.
	key("plus")?.emit_clicked();
	c.wait("Ans+", || v.entry.text() == "Ans+")?;
	key("ctrl")?.emit_clicked();
	check(key("ctrl")?.has_css_class("latched"), || "ctrl latched".into())?;
	key("backspace")?.emit_clicked();
	c.wait("cleared", || v.entry.text().is_empty())?;
	check(!key("ctrl")?.has_css_class("latched"), || "ctrl released".into())?;
	// Up selects the last result (the Calculator's capture-phase key), enter copies it.
	key("up")?.emit_clicked();
	key("enter")?.emit_clicked();
	c.wait("history copied", || v.entry.text() == "5")?;
	key("ctrl")?.emit_clicked();
	key("backspace")?.emit_clicked();
	// ctrl n reaches the window's shortcut, Ctrl+N.
	key("ctrl")?.emit_clicked();
	key("lcn")?.emit_clicked();
	c.wait("ctrl n opens a document", || w.document_titles().len() == open + 2)?;
	w.activate("close-document");
	c.wait("the new document closed", || w.document_titles().len() == open + 1)?;
	w.show_tab(&t);
	// trig opens TI's grid; the arrows choose and enter types the function.
	key("trigpopup")?.emit_clicked();
	let items = kp.popup_items().ok_or("trig popup")?;
	check(items.0.len() == 12 && items.0[0] == "sin(" && items.1 == 0, || {
		format!("{items:?}")
	})?;
	key("right")?.emit_clicked();
	check(kp.popup_items().is_some_and(|(_, s)| s == 1), || "right moves".into())?;
	c.h.shot("40-keypad-trig.png")?;
	key("enter")?.emit_clicked();
	c.wait("cos( typed", || v.entry.text().starts_with("cos("))?;
	check(kp.popup_items().is_none(), || "popup closed".into())?;
	// A real click on a popup entry takes it (the popup is a surface of its own).
	key("ctrl")?.emit_clicked();
	key("backspace")?.emit_clicked();
	key("trigpopup")?.emit_clicked();
	c.h.pump(300);
	let entry = kp.popup_entry(2).ok_or("tan( entry")?;
	let pop = entry
		.ancestor(gtk::Popover::static_type())
		.and_downcast::<gtk::Popover>()
		.ok_or("popover")?;
	let p = entry
		.compute_point(&pop, &gtk::graphene::Point::new(8.0, 8.0))
		.ok_or("entry position")?;
	let surface = pop.surface().and_downcast::<gtk::gdk::Popup>().ok_or("popup surface")?;
	let (sx, sy) = pop.surface_transform();
	let x = (f64::from(surface.position_x()) + sx + f64::from(p.x())).round() as i32;
	let y = (f64::from(surface.position_y()) + sy + f64::from(p.y())).round() as i32;
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"])?;
	c.wait("click takes tan(", || v.entry.text().starts_with("tan("))?;
	check(kp.popup_items().is_none(), || "popup closed after the click".into())?;
	// menu opens the application's menu; a digit opens a submenu, esc goes back, esc again closes.
	key("ctrl")?.emit_clicked();
	key("backspace")?.emit_clicked();
	key("menu")?.emit_clicked();
	let (labels, _) = kp.popup_items().ok_or("menu popup")?;
	check(labels.first().is_some_and(|l| l == "Actions"), || format!("{labels:?}"))?;
	key("one")?.emit_clicked();
	let (inner, _) = kp.popup_items().ok_or("Actions submenu")?;
	check(inner != labels, || "submenu".into())?;
	key("esc")?.emit_clicked();
	check(kp.popup_items().is_some_and(|(l, _)| l == labels), || {
		"back to the menu".into()
	})?;
	key("esc")?.emit_clicked();
	check(kp.popup_items().is_none(), || "closed".into())?;
	// ctrl template types :=; ctrl esc undoes.
	key("ctrl")?.emit_clicked();
	key("template")?.emit_clicked();
	c.wait(":=", || v.entry.text() == ":=")?;
	// ctrl × in the Calculator types a pair of quotes with the caret inside, as TI does.
	key("ctrl")?.emit_clicked();
	key("backspace")?.emit_clicked();
	key("ctrl")?.emit_clicked();
	key("multiply")?.emit_clicked();
	key("lca")?.emit_clicked();
	c.wait("\"a\"", || v.entry.text() == "\"a\"")?;
	// ↵ leaves a Calculator line alone.
	let rows = v.rows().len();
	key("return")?.emit_clicked();
	c.h.pump(100);
	check(v.entry.text() == "\"a\"" && v.rows().len() == rows, || {
		"↵ evaluated".into()
	})?;
	// Notes: letters, shift, the new-line key; ctrl × types a quote, ctrl enter `approx(`, ctrl del clears the line.
	w.activate("insert-notes");
	let n = t.notes_view().ok_or("notes")?;
	c.wait("notes has the keyboard", || {
		GtkWindowExt::focus(&w.win).is_some_and(|f| f.is_ancestor(&n.root) || &f == n.root.upcast_ref::<gtk::Widget>())
	})?;
	for id in ["lch", "lci", "return", "shift", "lca"] {
		key(id)?.emit_clicked();
	}
	let text = || {
		let b = n.buffer();
		b.text(&b.start_iter(), &b.end_iter(), false).to_string()
	};
	c.wait("notes typed", || text().starts_with("hi\nA"))?;
	key("ctrl")?.emit_clicked();
	key("multiply")?.emit_clicked();
	key("ctrl")?.emit_clicked();
	key("enter")?.emit_clicked();
	c.wait("quote and approx(", || text() == "hi\nA\"approx(")?;
	key("ctrl")?.emit_clicked();
	key("backspace")?.emit_clicked();
	c.wait("line cleared", || text() == "hi\n")?;
	key("ctrl")?.emit_clicked();
	key("backspace")?.emit_clicked();
	c.h.pump(100);
	check(text() == "hi\n", || format!("an empty line stays: {:?}", text()))?;
	// Letters reach a Python editor.
	t.insert_app(NewApp::PythonEditor {
		name: "kp".into(),
		source: String::new(),
	});
	let py = t.python_view().ok_or("python")?;
	for id in ["lcp", "lcr"] {
		key(id)?.emit_clicked();
	}
	c.wait("python typed", || {
		let b = py.buffer();
		b.text(&b.start_iter(), &b.end_iter(), false) == "pr"
	})?;
	// Faceplates.
	WidgetExt::activate_action(&w.win, "win.keypad-faceplate", Some(&"light".to_variant()))
		.map_err(|e| e.to_string())?;
	c.wait("light", || {
		kp.root
			.first_child()
			.and_then(|b| b.next_sibling())
			.is_some_and(|c| c.has_css_class("keypad-light"))
	})?;
	c.h.shot("41-keypad-light.png")?;
	WidgetExt::activate_action(&w.win, "win.keypad-faceplate", Some(&"outline".to_variant()))
		.map_err(|e| e.to_string())?;
	c.h.shot("43-keypad-outline.png")?;
	WidgetExt::activate_action(&w.win, "win.keypad-faceplate", Some(&"dark".to_variant()))
		.map_err(|e| e.to_string())?;
	c.h.shot("42-keypad-dark.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

fn editor_layouts(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	for text in ["left", "right"] {
		t.insert_app(NewApp::Notes);
		let v = t.notes_view().ok_or("notes")?;
		v.buffer().insert_at_cursor(text);
		v.flush();
	}
	t.go_to(PageId { problem: 0, page: 0 });
	check(w.action_enabled("group") && !w.action_enabled("ungroup"), || {
		"Group needs a next page".into()
	})?;
	w.activate("group");
	c.wait("grouped", || t.pane_count() == 2)?;
	check(
		t.layout_info().0 == nspire_doc::Layout::LEFT_RIGHT && page_count(&t, 0) == 1,
		|| format!("{:?}", t.layout_info()),
	)?;
	// Ctrl+Tab from inside the first application makes the second the active one, marked.
	focus_main(c)?;
	t.focus_page();
	c.h.xdotool(&["key", "ctrl+Tab"])?;
	c.wait("second application active", || t.active_pane().pane == 1)?;
	check(t.pane_marked(1) && !t.pane_marked(0), || {
		"active frame not marked".into()
	})?;
	c.h.shot("29-layout-left-right.png")?;
	keep_sample(&t, "layout-left-right")?;
	w.activate("layout-top-bottom");
	c.wait("top and bottom", || t.layout_info().0 == nspire_doc::Layout::TOP_BOTTOM)?;
	keep_sample(&t, "layout-top-bottom")?;
	w.activate("swap-app");
	c.wait("swapped", || notes_text(&t, pane(0, 0, 0)) == "right")?;
	check(t.active_pane().pane == 0, || {
		"the active application moves with the swap".into()
	})?;
	w.activate("ungroup");
	c.wait("ungrouped", || page_count(&t, 0) == 2)?;
	w.activate("undo");
	c.wait("ungroup undone", || page_count(&t, 0) == 1 && t.pane_count() == 2)?;
	w.activate("delete-app");
	c.wait("application deleted", || t.pane_count() == 1)?;
	check(
		t.layout_info().0 == nspire_doc::Layout::SINGLE && notes_text(&t, pane(0, 0, 0)) == "left",
		|| format!("{:?} {}", t.layout_info(), notes_text(&t, pane(0, 0, 0))),
	)?;
	// A two-slot layout on a page with one application waits for the second one.
	w.activate("layout-left-right");
	check(texts(t.root.upcast_ref()).iter().any(|s| s == "Add Notes"), || {
		"no empty slot".into()
	})?;
	check(t.layout_info().0 == nspire_doc::Layout::SINGLE, || {
		"stored too early".into()
	})?;
	w.activate("insert-notes");
	c.wait("second application", || t.pane_count() == 2)?;
	check(t.layout_info().0 == nspire_doc::Layout::LEFT_RIGHT, || {
		format!("{:?}", t.layout_info())
	})?;
	w.activate("undo");
	c.wait("one undo step", || {
		t.pane_count() == 1 && t.layout_info().0 == nspire_doc::Layout::SINGLE
	})?;
	// Three and four panes: new applications fill the empty slots, the page's own stays in the first.
	w.activate("layout-wide-top");
	check(t.layout_info().0 == nspire_doc::Layout::SINGLE, || {
		"stored too early".into()
	})?;
	w.activate("insert-calculator");
	// Stored with the first new application: TI drops applications a card's layout has no slot for.
	c.wait("second application, layout stored", || {
		t.pane_count() == 2 && t.layout_info().0 == nspire_doc::Layout::WIDE_TOP
	})?;
	keep_sample(&t, "layout-partial-two")?;
	w.activate("insert-notes");
	c.wait("three applications", || {
		t.pane_count() == 3 && t.layout_info().0 == nspire_doc::Layout::WIDE_TOP
	})?;
	check(notes_text(&t, pane(0, 0, 0)) == "left", || {
		notes_text(&t, pane(0, 0, 0))
	})?;
	check(
		!w.action_enabled("layout-wide-top")
			&& w.action_enabled("layout-tall-left")
			&& w.action_enabled("layout-four")
			&& !w.action_enabled("layout-left-right"),
		|| "three-pane layout states".into(),
	)?;
	c.h.shot("29b-layout-wide-top.png")?;
	keep_sample(&t, "layout-wide-top")?;
	w.activate("layout-tall-left");
	c.wait("tall left", || t.layout_info().0 == nspire_doc::Layout::TALL_LEFT)?;
	keep_sample(&t, "layout-tall-left")?;
	for (name, layout) in [
		("layout-wide-bottom", nspire_doc::Layout::WIDE_BOTTOM),
		("layout-tall-right", nspire_doc::Layout::TALL_RIGHT),
	] {
		w.activate(name);
		c.wait(name, || t.layout_info().0 == layout)?;
		keep_sample(&t, name)?;
	}
	w.activate("layout-four");
	w.activate("insert-calculator");
	c.wait("four applications", || {
		t.pane_count() == 4 && t.layout_info().0 == nspire_doc::Layout::FOUR
	})?;
	c.h.shot("29c-layout-four.png")?;
	keep_sample(&t, "layout-four")?;
	w.activate("delete-app");
	c.wait("three left", || t.pane_count() == 3)?;
	keep_sample(&t, "layout-four-minus-one")?;
	c.h.shot("29d-layout-four-minus-one.png")?;
	// The neighbour has the free place and the keys.
	let (now, active) = (t.layout_info().0, t.active_pane().pane);
	check(now == nspire_doc::Layout::WIDE_BOTTOM && active == 2, || {
		format!("{now:?}, application {active}")
	})?;
	// The free pane of a layout takes the next application, on the same page.
	let page = t.page();
	w.activate("layout-four");
	w.activate("insert-notes");
	c.wait("free pane filled", || t.pane_count() == 4 && t.page() == page)?;
	w.activate("undo");
	w.activate("undo");
	c.wait("delete undone", || t.pane_count() == 4)?;
	for _ in 0..6 {
		w.activate("undo");
	}
	c.wait("layouts undone", || {
		t.pane_count() == 1 && t.layout_info().0 == nspire_doc::Layout::SINGLE
	})?;
	// Page size and Document Preview.
	let status = || texts(w.win.upcast_ref()).join("\n");
	check(
		t.preview() == nspire_doc::PageSize::Handheld && has_aspect_frame(t.root.upcast_ref()),
		|| "handheld preview".into(),
	)?;
	check(status().contains("Page Size: Handheld"), status)?;
	w.activate("convert-computer");
	c.wait("computer page size", || {
		t.doc.borrow().page_size_kind() == nspire_doc::PageSize::Computer
	})?;
	check(status().contains("Page Size: Computer"), status)?;
	check(!has_aspect_frame(t.root.upcast_ref()), || "computer preview".into())?;
	check(
		!w.action_enabled("convert-computer") && w.action_enabled("convert-handheld"),
		|| "Convert to the current size".into(),
	)?;
	w.activate("undo");
	c.wait("conversion undone", || t.doc.borrow().page_size() == Some((320, 217)))?;
	let before = t.bytes()?;
	WidgetExt::activate_action(&w.win, "win.preview", Some(&"handheld".to_variant())).map_err(|e| e.to_string())?;
	check(
		t.preview() == nspire_doc::PageSize::Handheld && has_aspect_frame(t.root.upcast_ref()),
		|| "Handheld preview".into(),
	)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "alt+shift+c"])?;
	c.wait("Computer preview by key", || {
		t.preview() == nspire_doc::PageSize::Computer
	})?;
	check(t.bytes()? == before, || "the preview changed the document".into())?;
	w.activate("new-computer");
	c.wait("computer page size document", || w.document_titles().len() == open + 2)?;
	let n = tab(c)?;
	check(
		n.doc.borrow().page_size_kind() == nspire_doc::PageSize::Computer
			&& n.preview() == nspire_doc::PageSize::Computer
			&& !n.dirty(),
		|| "new computer page size document".into(),
	)?;
	w.activate("close-document");
	c.wait("closed without asking", || w.document_titles().len() == open + 1)?;
	w.show_tab(&t);
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	Ok(())
}

/// With `NSPIRE_DOC_CORPUS` set (folders of `.tns` documents), opens each one, shows every page, and checks
/// that showing pages changes nothing and an unedited save is byte-identical.
fn editor_corpus(c: &Ctx) -> Result<(), String> {
	let Some(dirs) = std::env::var_os("NSPIRE_DOC_CORPUS") else {
		eprintln!("editor_corpus: skipped (NSPIRE_DOC_CORPUS unset)");
		return Ok(());
	};
	fn walk(d: &Path, out: &mut Vec<PathBuf>) {
		for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
			let p = e.path();
			if p.is_dir() {
				walk(&p, out);
			} else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("tns")) {
				out.push(p);
			}
		}
	}
	let mut files = Vec::new();
	for d in std::env::split_paths(&dirs) {
		walk(&d, &mut files);
	}
	let w = &c.w;
	let mut checked = 0;
	for (i, f) in files.iter().enumerate() {
		let original = std::fs::read(f).map_err(|e| e.to_string())?;
		if nspire_doc::Document::open(&original).is_err() {
			continue;
		}
		// A private copy, so the corpus is never written and names never clash with open tabs.
		let copy = c.h.home.join(format!("corpus-{i}.tns"));
		std::fs::write(&copy, &original).map_err(|e| e.to_string())?;
		w.open_computer_document(copy.clone());
		let name = format!("corpus-{i}");
		c.wait(&format!("{} opened", f.display()), || {
			w.document_titles() == [name.clone()]
		})?;
		let t = tab(c)?;
		let pages = nspire_desktop::model::doc::pages(&t.doc.borrow());
		for p in pages {
			t.go_to(p);
			c.h.pump(30);
			// A Notes page stores what its drawing holds when it loses the keyboard: that must be what it read.
			if let Some(v) = t.notes_view() {
				v.flush();
			}
		}
		t.go_to(PageId { problem: 0, page: 0 });
		c.h.pump(700);
		check(!t.dirty(), || format!("{}: showing its pages edited it", f.display()))?;
		let out = c.h.home.join(format!("corpus-{i}-saved.tns"));
		w.save_tab_to(&t, &out)?;
		let saved = std::fs::read(&out).map_err(|e| e.to_string())?;
		check(saved == original, || {
			format!("{}: an unedited save changed it", f.display())
		})?;
		w.activate("close-document");
		c.wait("closed", || w.document_titles().is_empty())?;
		checked += 1;
	}
	eprintln!("editor_corpus: {checked} documents");
	check(checked > 0, || "no readable corpus documents".into())
}

type Test = fn(&Ctx) -> Result<(), String>;

/// Cases that start a new group; the ones after them share its app. The first group is a chain: each case uses the
/// files, the handheld and the document that the ones before it left.
const GROUP_STARTS: &[&str] = &[
	"editor_calculator_menu",
	"editor_lists",
	"editor_program",
	"editor_graphs",
	"editor_datastats",
	"editor_question",
	"frame_dividers",
	"frame_thumbnails",
	"frame_cancel_inside_file",
];

/// Cases that share the files of the Explorer and one simulated handheld: one of them brings those before it along.
const EXPLORER_CHAIN: &[&str] = &[
	"startup_layout",
	"sorting_and_filter",
	"navigation",
	"new_folder_and_rename",
	"copy_paste_same_folder",
	"rename_clash",
	"delete_to_trash",
	"hotplug_and_browse",
	"send_and_replace",
	"unsupported_skipped",
	"exit_test_mode_refused",
	"receive_from_handheld",
	"drops",
	"handheld_file_ops",
	"capture",
	"preview",
	"os_install",
	"info_and_about",
	"os_update_online",
	"drag_out",
];

/// Cases that share one document: each uses what the ones before it left there, so that one of them brings those along.
/// Before any other case every document is closed.
const DOCUMENT_CHAIN: &[&str] = &[
	"editor_calculator",
	"editor_settings",
	"editor_pages",
	"editor_notes",
	"editor_python",
	"editor_save_reopen",
];

/// Every case, in groups. A whole run gives each group an app, a display and a home of its own, so what a case finds
/// depends on its group alone.
fn groups() -> Vec<Vec<(&'static str, Test)>> {
	let list: &[(&'static str, Test)] = &[
		("startup_layout", startup_layout),
		("critical_messages_are_seen", critical_messages_are_seen),
		("sorting_and_filter", sorting_and_filter),
		("navigation", navigation),
		("new_folder_and_rename", new_folder_and_rename),
		("rename_in_a_long_list", rename_in_a_long_list),
		("copy_paste_same_folder", copy_paste_same_folder),
		("rename_clash", rename_clash),
		("delete_to_trash", delete_to_trash),
		("hotplug_and_browse", hotplug_and_browse),
		("send_and_replace", send_and_replace),
		("unsupported_skipped", unsupported_skipped),
		("exit_test_mode_refused", exit_test_mode_refused),
		("receive_from_handheld", receive_from_handheld),
		("drops", drops),
		("handheld_file_ops", handheld_file_ops),
		("capture", capture),
		("preview", preview),
		("os_install", os_install),
		("info_and_about", info_and_about),
		("os_update_online", os_update_online),
		("drag_out", drag_out),
		("real_input", real_input),
		("permission_denied", permission_denied),
		("editor_calculator", editor_calculator),
		("editor_settings", editor_settings),
		("editor_pages", editor_pages),
		("editor_notes", editor_notes),
		("editor_python", editor_python),
		("editor_save_reopen", editor_save_reopen),
		("editor_read_only", editor_read_only),
		("editor_unsaved_prompt", editor_unsaved_prompt),
		("editor_page_ops", editor_page_ops),
		("editor_layouts", editor_layouts),
		("editor_keypad", editor_keypad),
		("editor_soak", editor_soak),
		("editor_python_screen", editor_python_screen),
		("editor_python_tools", editor_python_tools),
		("editor_python_module", editor_python_module),
		("editor_python_menu", editor_python_menu),
		("editor_calculator_history", editor_calculator_history),
		("editor_calculator_menu", editor_calculator_menu),
		("editor_catalog", editor_catalog),
		("editor_finance_solver", editor_finance_solver),
		("editor_calc_dialogs", wizards::editor_calc_dialogs),
		("editor_math_input", editor_math_input),
		("editor_notes_tools", editor_notes_tools),
		("editor_notes_math_box", editor_notes_math_box),
		("editor_notes_stored_result", editor_notes_stored_result),
		(
			"editor_notes_result_follows_variables",
			editor_notes_result_follows_variables,
		),
		("editor_notes_chem_box", editor_notes_chem_box),
		("editor_notes_actions", editor_notes_actions),
		("editor_lists", lists::editor_lists),
		("editor_lists_variables", lists::editor_lists_variables),
		("editor_lists_linked_cells", lists::editor_lists_linked_cells),
		("editor_lists_typed_meanwhile", lists::editor_lists_typed_meanwhile),
		("editor_lists_waiting_columns", lists::editor_lists_waiting_columns),
		("editor_lists_waiting_move", lists::editor_lists_waiting_move),
		("editor_lists_waiting_variable", lists::editor_lists_waiting_variable),
		("editor_lists_waiting_undo", lists::editor_lists_waiting_undo),
		("editor_lists_waiting_late", lists::editor_lists_waiting_late),
		("editor_lists_undo_follows", lists::editor_lists_undo_follows),
		("editor_lists_waiting_empty", lists::editor_lists_waiting_empty),
		("editor_lists_waiting_view", lists::editor_lists_waiting_view),
		("editor_lists_late_statistics", lists::editor_lists_late_statistics),
		("editor_lists_late_page_moves", lists::editor_lists_late_page_moves),
		("editor_lists_formulas", lists::editor_lists_formulas),
		("editor_lists_menus", lists::editor_lists_menus),
		("editor_lists_sort", lists::editor_lists_sort),
		("editor_lists_statistics", lists::editor_lists_statistics),
		("editor_lists_quick_graph", lists::editor_lists_quick_graph),
		("editor_lists_fill_page", lists::editor_lists_fill_page),
		("editor_lists_resize", lists::editor_lists_resize),
		("editor_lists_capture", lists::editor_lists_capture),
		("editor_lists_greying", lists::editor_lists_greying),
		("editor_lists_distributions", lists::editor_lists_distributions),
		("editor_corpus", editor_corpus),
		("editor_program", program::editor_program),
		("editor_program_library", program::editor_program_library),
		("editor_program_keys", program::editor_program_keys),
		("editor_program_live", program::editor_program_live),
		("editor_program_in_sight", program::editor_program_in_sight),
		("editor_program_actions", program::editor_program_actions),
		("editor_program_draw", program::editor_program_draw),
		("editor_program_errors", program::editor_program_errors),
		("editor_program_files", program::editor_program_files),
		("qa_ti_characters", qa::ti_characters),
		("utilities_math_templates", utilities::utilities_math_templates),
		("utilities_catalog", utilities::utilities_catalog),
		("utilities_libraries", utilities::utilities_libraries),
		("utilities_symbols", utilities::utilities_symbols),
		("utilities_categories", utilities::utilities_categories),
		("utilities_accordion", utilities::utilities_accordion),
		("utilities_template_fields", utilities::utilities_template_fields),
		("frame_zoom", frame::frame_zoom),
		("editor_graphs", graphs::editor_graphs),
		("editor_graphs_analyze", graphs::editor_graphs_analyze),
		("editor_graphs_curves", graphs::editor_graphs_curves),
		("editor_graphs_scatter", graphs::editor_graphs_scatter),
		("editor_graphs_table_scroll", graphs::editor_graphs_table_scroll),
		("editor_graphs_relation", graphs::editor_graphs_relation),
		("editor_graphs_analyze_follow", graphs::editor_graphs_analyze_follow),
		("editor_graphs_sequence", graphs::editor_graphs_sequence),
		("editor_graphs_diff_eq", graphs::editor_graphs_diff_eq),
		("editor_graphs_conics", graphs::editor_graphs_conics),
		("editor_graphs_image", graphs::editor_graphs_image),
		("editor_geometry_image", graphs::editor_geometry_image),
		("editor_graphs_delete", graphs::editor_graphs_delete),
		("editor_graphs_slow", graphs::editor_graphs_slow),
		("editor_graphs_pages", graphs::editor_graphs_pages),
		("editor_graphs_settings", graphs::editor_graphs_settings),
		("editor_graphs_zoom_user", graphs::editor_graphs_zoom_user),
		("editor_graphs_template", graphs::editor_graphs_template),
		("editor_graphs_table", graphs::editor_graphs_table),
		("editor_graphs_view", graphs::editor_graphs_view),
		("editor_graphs_trace_all", graphs::editor_graphs_trace_all),
		("editor_datastats", datastats::editor_datastats),
		("editor_datastats_plotted", datastats::editor_datastats_plotted),
		("editor_datastats_bins", datastats::editor_datastats_bins),
		("editor_datastats_point_drag", datastats::editor_datastats_point_drag),
		("editor_datastats_curve", draw::editor_datastats_curve),
		("editor_lists_draw", draw::editor_lists_draw),
		("editor_lists_hostile_widths", sheet::editor_lists_hostile_widths),
		("editor_lists_wide_column", sheet::editor_lists_wide_column),
		("editor_lists_switch_table", sheet::editor_lists_switch_table),
		(
			"editor_lists_insert_cell_in_formula_column",
			sheet::editor_lists_insert_cell_in_formula_column,
		),
		("editor_question", apps::editor_question),
		("editor_dataquest", apps::editor_dataquest),
		("editor_script", apps::editor_script),
		("editor_widget", apps::editor_widget),
		("qa_hostile_documents", qa::hostile_documents),
		("qa_shell_blocks", qa::shell_blocks),
		("qa_window_sizes", qa::window_sizes),
		("frame_dividers", frame::frame_dividers),
		("frame_dividers_return", frame::frame_dividers_return),
		("frame_thumbnails", frame::frame_thumbnails),
		("frame_capture_page", frame::frame_capture_page),
		("frame_print", frame::frame_print),
		("frame_tiles", frame::frame_tiles),
		("frame_select_app", frame::frame_select_app),
		("frame_narrow_window", frame::frame_narrow_window),
		("frame_copyright", frame::frame_copyright),
		("frame_status_zoom", frame::frame_status_zoom),
		("frame_unplug_focused_row", frame::frame_unplug_focused_row),
		("frame_paste_app_in_pane", frame::frame_paste_app_in_pane),
		("frame_notes_huge_image", frame::frame_notes_huge_image),
		("frame_dropped_focus", frame::frame_dropped_focus),
		("frame_boldness", frame::frame_boldness),
		("frame_help_menu", frame::frame_help_menu),
		("frame_problem_menu", frame::frame_problem_menu),
		("frame_save_to_handheld_columns", frame::frame_save_to_handheld_columns),
		("frame_cancel_inside_file", frame::frame_cancel_inside_file),
		("frame_cancel_replacing", frame::frame_cancel_replacing),
	];
	let mut groups = vec![Vec::new()];
	for case in list {
		if GROUP_STARTS.contains(&case.0) {
			groups.push(Vec::new());
		}
		groups.last_mut().unwrap().push(*case);
	}
	assert_eq!(
		groups.len(),
		GROUP_STARTS.len() + 1,
		"GROUP_STARTS names a case that is gone"
	);
	groups.extend(
		[
			notes::TESTS,
			files::TESTS,
			geometry::TESTS,
			dataquest::TESTS,
			dataquest::events::TESTS,
			dataquest::sensors::TESTS,
			dataquest::setup::TESTS,
			question::TESTS,
			datastats::plots::TESTS,
			hostile::TESTS,
			edge::TESTS,
			limits::TESTS,
			older::TESTS,
			walk::TESTS,
			kept::TESTS,
			compose::TESTS,
			undo::TESTS,
			keyboard::TESTS,
			large::TESTS,
			lua::TESTS,
			numbers::TESTS,
			pyeditor::TESTS,
			print::TESTS,
			session::TESTS,
			calculator::TESTS,
			sheet::TESTS,
			statvars::TESTS,
			ux::TESTS,
			window::TESTS,
			explorer::TESTS,
			focus::TESTS,
			slider::TESTS,
			graphs3d::TESTS,
			compat::TESTS,
			graphs::TESTS,
			physics::TESTS,
			// The last one closes the window.
			&[
				("watch_stream", watch_stream),
				("close_with_unsaved_captures", close_with_unsaved_captures),
			],
		]
		.map(<[_]>::to_vec),
	);
	groups
}

/// A critical message fails the case that caused it: this one writes its own and must find it.
fn critical_messages_are_seen(_: &Ctx) -> Result<(), String> {
	common::criticals()?;
	glib::g_critical!("Test", "written on purpose");
	let seen = common::criticals();
	check(
		seen.as_ref().is_err_and(|e| e.contains("Test: written on purpose")),
		|| format!("the harness missed the message: {seen:?}"),
	)
}

/// Cases of nothing but Giac's answers, or of a window without the note that Giac is missing: left out without it.
const NEEDS_GIAC: &[&str] = &[
	"calculator_finance_values",
	"calculator_left_entry",
	"calculator_long_entry",
	"calculator_undo_entry",
	"editor_graphs_view",
	"editor_lists_linked_cells",
	"editor_program_keys",
	"limits_equations_with_decimals",
	"limits_function_follows_a_new_value",
	"limits_graph_of_integrals_and_programs",
	"numbers_graphs_without_formula",
	"question_boxes",
	"utilities_accordion",
];

fn tests(h: &Harness) -> Vec<(&'static str, Result<(), String>)> {
	let docs = h.home.join("documents");
	setup_files(&docs);
	let backend = Arc::new(SimBackend::default());
	let feed = Server::start().unwrap();
	*backend.feed.lock().unwrap() = feed.url();
	let w = nspire_desktop::ui::new_window(&h.app, backend.clone());
	w.present();
	let c = Ctx {
		h,
		w,
		backend,
		docs,
		sim: std::cell::RefCell::new(new_sim()),
		feed,
	};
	// NSPIRE_GUI_ONLY=a,b runs only those tests (in order).
	let only = std::env::var(common::ONLY).ok();
	let named = |n: &str| only.as_deref().is_none_or(|o| o.split(',').any(|x| x == n));
	let link = |chain: &[&str], n: &str| chain.iter().position(|x| *x == n);
	let wanted = |n: &str| {
		named(n)
			|| ([EXPLORER_CHAIN, DOCUMENT_CHAIN].iter())
				.any(|chain| link(chain, n).is_some_and(|i| chain[i..].iter().any(|x| named(x))))
	};
	// Every window a test opens must be freed once it closes; a handler holding its own window keeps it.
	let toplevels = gtk::Window::toplevels();
	let opened: std::rc::Rc<RefCell<Vec<glib::WeakRef<gtk::Window>>>> = std::rc::Rc::default();
	let o = opened.clone();
	toplevels.connect_items_changed(move |m, pos, _, added| {
		for i in pos..pos + added {
			if let Some(w) = m.item(i).and_downcast::<gtk::Window>() {
				o.borrow_mut().push(w.downgrade());
			}
		}
	});
	let kept = || {
		let hidden = || -> Vec<String> {
			opened
				.borrow()
				.iter()
				.filter_map(glib::WeakRef::upgrade)
				// The main window lives as long as the app (ui::run), so a destroyed one is not a leak.
				.filter(|w| !w.is_visible() && !w.hides_on_close() && !w.is::<gtk::ApplicationWindow>())
				.map(|w| w.title().unwrap_or_default().to_string())
				.collect()
		};
		// Timers and futures of a closed dialog may still hold it for a moment.
		let _ = c.h.wait("closed windows freed", 2, || hidden().is_empty());
		let kept = hidden();
		let mut open = opened.borrow_mut();
		open.retain(|w| w.upgrade().is_some_and(|w| w.is_visible()));
		check(kept.is_empty(), || format!("closed windows still in memory: {kept:?}"))
	};
	// The cases of a new file join the array in `groups` (`foo::TESTS`), not a chain here.
	groups()
		.iter()
		.flatten()
		.filter(|(name, _)| wanted(name))
		.map(|(name, f)| {
			if NEEDS_GIAC.contains(name) && !common::giac(name) {
				return (*name, Ok(()));
			}
			eprintln!("running {name}");
			common::case_started();
			if link(DOCUMENT_CHAIN, name).is_none_or(|i| i == 0) {
				close_documents(&c, &[]);
			}
			let docs: Vec<gtk::Box> = c.w.tabs().iter().map(|t| t.root.clone()).collect();
			let lib = nspire_desktop::libraries::folder();
			let libs = files_in(&lib);
			let r = f(&c).and_then(|()| kept());
			if let Err(e) = &r {
				let _ = c.h.shot(&format!("FAILED-{name}.png"));
				eprintln!("{name}: {e}");
				// A failed case stops before its own clean-up. Undo what it may have left (documents, MyLib files,
				// another library folder), so the cases after it start as after a pass.
				close_documents(&c, &docs);
				c.w.config.borrow_mut().set_library_folder(&lib);
				for f in files_in(&lib).iter().filter(|f| !libs.contains(f)) {
					let _ = std::fs::remove_file(f);
				}
				c.w.activate("refresh-libraries");
			}
			// A failed test may leave a dialog open; close it so the next test starts clean.
			close_dialogs(&c);
			let quiet = common::criticals().inspect_err(|e| eprintln!("{name}: {e}"));
			(*name, r.and(quiet))
		})
		.collect()
}

/// Writes `bytes` to the test folder and opens them; the CPU time the GTK thread took until `ready` holds and the
/// page is laid out.
fn open_timed(c: &Ctx, name: &str, bytes: &[u8], ready: impl Fn(&DocTab) -> bool) -> Result<Duration, String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join(name);
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	let start = CpuInstant::now();
	w.open_computer_document(path);
	c.h.wait("opened", 300, || {
		w.document_titles().len() == open + 1
			&& w.current_tab()
				.is_some_and(|t| ready(&t) && t.content.is_mapped() && t.content.height() > 0)
	})?;
	Ok(start.elapsed())
}

/// The files in `dir`, none when it is missing.
fn files_in(dir: &Path) -> Vec<PathBuf> {
	std::fs::read_dir(dir)
		.map(|d| d.flatten().map(|e| e.path()).collect())
		.unwrap_or_default()
}

/// Close every open document but those in `keep`, unsaved.
fn close_documents(c: &Ctx, keep: &[gtk::Box]) {
	for t in c.w.tabs().into_iter().filter(|t| !keep.contains(&t.root)) {
		c.w.show_tab(&t);
		c.w.activate("close-document");
		let asked = c.h.wait("document closed or Save Document", 20, || {
			c.h.window("Save Document").is_some() || !c.w.tabs().iter().any(|o| o.root == t.root)
		});
		if asked.is_ok() && c.h.window("Save Document").is_some() {
			let _ = c.h.answer("Save Document", "No");
		}
		close_dialogs(c);
	}
}

fn close_dialogs(c: &Ctx) {
	for t in gtk::Window::list_toplevels() {
		if let Ok(win) = t.downcast::<gtk::Window>() {
			let title = win.title().map(|s| s.to_string()).unwrap_or_default();
			if win.is_visible() && win.is_modal() && !title.is_empty() {
				// close, not destroy: the dialog's close handler ends the future that waits on it.
				win.close();
				if win.is_visible() {
					win.destroy();
				}
			}
		}
	}
	c.h.pump(50);
}

fn main() -> ExitCode {
	// The Python pages run our MicroPython build from the source tree.
	let python = std::env::var("NSPIRE_PYTHON_INTERPRETER").unwrap_or_else(|_| {
		concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/../nspire-python/micropython/out/nspire-micropython"
		)
		.to_owned()
	});
	// NSPIRE_GUI_WRAP="gdb -batch -ex run -ex bt --args" runs the GTK child under a debugger.
	let wrap: Vec<String> = std::env::var("NSPIRE_GUI_WRAP")
		.map(|w| w.split_whitespace().map(str::to_owned).collect())
		.unwrap_or_default();
	// The Lua pages run nspire-lua-host from the same target directory: this binary is in debug/deps (cargo 1.92)
	// or debug/build/*/*/out (newer cargo), so take the first folder up that holds the host.
	let lua = std::env::var("NSPIRE_LUA_HOST").unwrap_or_else(|_| {
		let exe = std::env::current_exe().unwrap_or_default();
		exe.ancestors()
			.map(|d| d.join(nspire_lua::HOST_NAME))
			.find(|p| p.is_file())
			.unwrap_or_default()
			.display()
			.to_string()
	});
	let names: Vec<Vec<&str>> = groups()
		.iter()
		.map(|g| g.iter().map(|(name, _)| *name).collect())
		.collect();
	common::run_groups(
		"gui",
		&wrap,
		&[("NSPIRE_PYTHON_INTERPRETER", python), ("NSPIRE_LUA_HOST", lua)],
		&names,
		tests,
	)
}
