//! Hardware test against the real handheld, skipped unless `NSPIRE_HW=1`. It runs the app on a private Xvfb
//! display under `flock $NSPIRE_HW_LOCK` (default `$XDG_RUNTIME_DIR/nspire-hw.lock`) and only reads from the
//! handheld: list its files, copy one document to a scratch folder on the computer, capture the screen. The
//! driver dismisses the "Document Sent" dialog, so the handheld stays on its screen.
//!
//! Run: `NSPIRE_HW=1 cargo test -p nspire-desktop --test hardware`.

// A test binary without the libtest harness: clippy.toml's allow-unwrap-in-tests does not reach it.
#![allow(clippy::unwrap_used)]

mod common;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use common::{Harness, check};
use gtk::glib;
use gtk::prelude::*;
use nspire_desktop::backend::{Backend, Events};
use nspire_desktop::model::listing::Kind;
use nspire_desktop::model::transfer::{Item, Place};
use nspire_desktop::ui::Location;
use nspire_link::Calculator;
use nspired::{ConnectError, DeviceSummary, Selector};

/// `nspired` with the daemon socket of the real session (the test child's runtime dir is a scratch folder).
struct Hardware {
	socket: Option<PathBuf>,
}

impl Backend for Hardware {
	fn watch(&self) -> Result<Events, ConnectError> {
		let socket = self.socket.as_deref().ok_or(ConnectError::NoDaemon)?;
		Ok(Box::new(nspired::watch_via(socket)?))
	}

	fn list(&self) -> Result<Vec<DeviceSummary>, ConnectError> {
		nspired::list_devices_via(self.socket.as_deref())
	}

	fn open(&self, port: &str) -> Result<Box<dyn Calculator>, ConnectError> {
		nspired::connect_via(self.socket.as_deref(), &Selector::Port(port.to_owned()))
	}
}

fn run(h: &Harness) -> Result<(), String> {
	let started = Instant::now();
	let socket = std::env::var_os("NSPIRE_REAL_RUNTIME").map(|d| PathBuf::from(d).join(nspired::SOCKET_NAME));
	let w = nspire_desktop::ui::new_window(&h.app, Arc::new(Hardware { socket }));
	w.present();
	h.wait("the handheld", 60, || w.selected_handheld().is_some())?;
	let port = w.selected_handheld().ok_or("no handheld")?;
	let info = w.handheld_info(&port).ok_or("no device info")?;
	println!("handheld: {} ({}), OS {:?}", info.name, info.model, info.os_version);
	let root = Location::Folder(Place::Handheld {
		port: port.clone(),
		path: "/".into(),
	});
	w.navigate(&w.handheld, root.clone());
	h.wait("the handheld's root listing", 30, || !w.handheld.rows().is_empty())?;
	let mut doc = w.handheld.rows().into_iter().find(|r| r.entry.kind == Kind::Document);
	if doc.is_none() {
		// Documents usually live one folder down.
		for folder in w.handheld.rows().into_iter().filter(|r| r.entry.kind == Kind::Folder) {
			w.navigate(&w.handheld, Location::Folder(folder.place.clone()));
			h.wait("a folder listing", 30, || {
				w.handheld.location() == Location::Folder(folder.place.clone())
			})?;
			h.pump(1500);
			doc = w.handheld.rows().into_iter().find(|r| r.entry.kind == Kind::Document);
			if doc.is_some() {
				break;
			}
		}
	}
	h.shot("hw-01-handheld-listing.png")?;
	let doc = doc.ok_or("no document on the handheld to copy")?;
	println!("copying {:?} ({:?} bytes)", doc.place, doc.entry.size);
	let dest = h.home.join("documents/hw-copy");
	std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
	let item = Item {
		place: doc.place.clone(),
		is_dir: false,
	};
	check(w.drop_items(vec![item], Place::Computer(dest.clone())), || {
		"drop to the computer".into()
	})?;
	let file = dest.join(&doc.entry.name);
	h.wait("the copy on the computer", 60, || {
		file.metadata().is_ok_and(|m| Some(m.len()) == doc.entry.size)
	})?;
	w.activate("capture");
	h.wait("a screen capture", 30, || w.captures.count() == 1)?;
	let png = h.home.join("pictures/hw-capture");
	check(
		glib::MainContext::default().block_on(w.captures.save_one_to(0, &png)),
		|| "capture saved".into(),
	)?;
	let saved = h.shots.join("hw-capture.png");
	std::fs::copy(png.with_extension("png"), &saved).map_err(|e| e.to_string())?;
	println!("capture saved to {}", saved.display());
	h.shot("hw-02-after-capture.png")?;
	// Check for OS Update against TI's live feed: two small requests to TI; the handheld is only read.
	w.activate("check-os-update");
	let (dlg, text) = h.dialog("Check for OS Update", 60)?;
	println!("check for OS update: {}", text.replace('\n', " "));
	h.shot("hw-03-os-update.png")?;
	if let Some(b) = common::find_button(gtk::prelude::Cast::upcast_ref(&dlg), "OK") {
		b.emit_clicked();
	}
	check(text.contains("operating system is up to date"), || text.clone())?;
	w.captures.window().destroy();
	w.win.destroy();
	h.pump(500);
	println!("hardware run took {:.1} s", started.elapsed().as_secs_f64());
	Ok(())
}

fn tests(h: &Harness) -> Vec<(&'static str, Result<(), String>)> {
	vec![("hardware_list_copy_capture", run(h))]
}

fn main() -> ExitCode {
	if std::env::var_os("NSPIRE_HW").is_none() {
		println!("hardware: skipped (set NSPIRE_HW=1 to run against the real handheld)");
		return ExitCode::SUCCESS;
	}
	let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
	let lock = std::env::var_os("NSPIRE_HW_LOCK")
		.map(PathBuf::from)
		.or_else(|| runtime.as_ref().map(|r| r.join("nspire-hw.lock")))
		.unwrap_or_else(|| std::env::temp_dir().join("nspire-hw.lock"));
	if std::env::var_os("NSPIRE_REAL_RUNTIME").is_none()
		&& let Some(r) = runtime
	{
		// Passed on to the child, which gets a scratch runtime dir.
		return common::run_with(
			"hardware",
			&["flock".into(), lock.display().to_string()],
			&[("NSPIRE_REAL_RUNTIME", r.display().to_string())],
			tests,
		);
	}
	common::run("hardware", &["flock".into(), lock.display().to_string()], tests)
}
