//! Install OS (TI's file-based flow, ui-reference 5.3, plus our checks) and Check for OS Update (5.2): TI's
//! update feed through `nspire-update`, with the OS folder and the download cache as the offline fallback.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use nspire_link::Progress;

use super::dialogs::{self, Progress as ProgressDialog};
use super::window::Window;
use crate::model::errors::{self, Op};
use crate::model::{format, osupdate, transfer};

const TITLE: &str = "Check for OS Update";
const CONNECTION_ERROR: &str = "Cannot connect to the update web site. Check your Internet connection and try again.";

/// TI's `Select Handheld OS File` chooser, filtered to the handheld's OS extension.
async fn choose_image(w: &Window, ext: &str) -> Option<PathBuf> {
	let filter = gtk::FileFilter::new();
	filter.set_name(Some(&format!("Handheld OS File (*{ext})")));
	filter.add_suffix(ext.trim_start_matches('.'));
	let all = gtk::FileFilter::new();
	all.set_name(Some("All Files"));
	all.add_pattern("*");
	let filters = gio::ListStore::new::<gtk::FileFilter>();
	filters.append(&filter);
	filters.append(&all);
	let start = w.config.borrow().os_folder();
	let dialog = gtk::FileDialog::builder()
		.title("Select Handheld OS File")
		.accept_label("Install OS")
		.modal(true)
		.filters(&filters)
		.default_filter(&filter)
		.initial_folder(&gio::File::for_path(start))
		.build();
	dialog.open_future(Some(&w.win)).await.ok().and_then(|f| f.path())
}

/// Install OS on the handheld on `port`, from `file` or a file chosen now.
pub async fn install(w: Window, port: String, file: Option<PathBuf>) {
	let Some(info) = w.handheld_info(&port) else {
		dialogs::error(&w.win, "Please select a handheld.").await;
		return;
	};
	let file = match file {
		Some(f) => f,
		None => match choose_image(&w, &info.os_extension).await {
			Some(f) => {
				if let Some(dir) = f.parent() {
					w.config.borrow_mut().set_os_folder(dir);
				}
				f
			}
			None => return,
		},
	};
	let path = file.clone();
	let image = match gio::spawn_blocking(move || std::fs::read(path)).await {
		Ok(Ok(d)) => d,
		_ => {
			dialogs::error(&w.win, osupdate::CORRUPT).await;
			return;
		}
	};
	let name = file
		.file_name()
		.map(|n| n.to_string_lossy().into_owned())
		.unwrap_or_default();
	let verdict = match osupdate::check(&info, &name, &image) {
		Ok(v) => v,
		Err(msg) => {
			dialogs::error(&w.win, msg).await;
			return;
		}
	};
	if let Some(q) = osupdate::question(verdict, &info)
		&& !dialogs::yes_no(&w.win, &q).await
	{
		return;
	}
	if !dialogs::yes_no(&w.win, osupdate::CONFIRM).await {
		return;
	}
	let dialog = ProgressDialog::new(&w.win, "Installing OS", false);
	dialog.set_text("Copying OS file", "");
	let (ptx, prx) = async_channel::unbounded::<Progress>();
	let d = dialog.clone();
	glib::spawn_future_local(async move {
		while let Ok(p) = prx.recv().await {
			let f = p.done as f64 / p.total.max(1) as f64;
			d.set_fraction(f);
			if f >= 0.5 {
				d.set_text(
					"Installing OS...",
					"IMPORTANT! Do not disconnect during OS installation.",
				);
			}
		}
	});
	let extra_kb = osupdate::missing_kb(image.len() as u64, &info);
	let result = match w.worker(&port) {
		Some(worker) => {
			worker
				.call(move |c| {
					c.install_os(&image, &mut |p| {
						let _ = ptx.try_send(p);
					})
				})
				.await
		}
		None => None,
	};
	dialog.close();
	match result {
		Some(Ok(())) => dialogs::info(&w.win, osupdate::DONE).await,
		Some(Err(e)) => dialogs::error(&w.win, &errors::handheld(Op::InstallOs { extra_kb }, &e)).await,
		None => dialogs::error(&w.win, errors::NOT_RESPONDING).await,
	}
}

/// Help ▸ Check for OS Updates: the newest OS on TI's feed; the offline fallback when the feed cannot be used.
pub async fn check_for_update(w: Window, port: String) {
	let Some(info) = w.handheld_info(&port) else { return };
	let wait = ProgressDialog::new(&w.win, "Processing Request...", false);
	wait.set_text("Waiting for response", "");
	let (client, i) = (w.backend.os_updates(), info.clone());
	let latest = gio::spawn_blocking(move || client.latest_os(&i)).await;
	wait.close();
	let release = match latest {
		Ok(Ok(r)) => r,
		Ok(Err(e)) => return offline_update(w, port, Some(e)).await,
		Err(_) => return offline_update(w, port, None).await,
	};
	let current = format::version(info.os_version);
	if release.version <= info.os_version {
		let msg = format!("Your {} operating system is up to date.", info.model);
		dialogs::ask(&w.win, TITLE, &msg, &["OK"], 0).await;
		return;
	}
	let Some(install_now) = offer(&w, &format::version(release.version), &current).await else {
		return;
	};
	let license = release.product.license;
	let Some(config) = nspire_update::config_dir() else {
		return;
	};
	if !nspire_update::license_accepted(license, &config) {
		if !license_dialog(&w, &release).await {
			return;
		}
		if let Err(e) = nspire_update::accept_license(license, &config) {
			dialogs::error(&w.win, &e.to_string()).await;
			return;
		}
	}
	let Some(path) = download(&w, release).await else {
		return;
	};
	if install_now {
		install(w, port, Some(path)).await;
	} else {
		let name = path
			.file_name()
			.map(|n| n.to_string_lossy().into_owned())
			.unwrap_or_default();
		let dir = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
		dialogs::ask(&w.win, TITLE, &format!("{name} saved to {dir}."), &["OK"], 0).await;
	}
}

/// The newest image for this handheld in the OS folder or the download cache, when the feed failed with `problem`.
async fn offline_update(w: Window, port: String, problem: Option<nspire_update::Error>) {
	let Some(info) = w.handheld_info(&port) else { return };
	let dirs = [Some(w.config.borrow().os_folder()), nspire_update::cache_dir()];
	let i = info.clone();
	let images = gio::spawn_blocking(move || {
		let mut out = Vec::new();
		for e in dirs
			.iter()
			.flatten()
			.filter_map(|d| std::fs::read_dir(d).ok())
			.flatten()
			.flatten()
		{
			let p = e.path();
			if !osupdate::is_image_for(&i, &p) {
				continue;
			}
			let mut head = Vec::new();
			if std::fs::File::open(&p)
				.and_then(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, osupdate::HEAD_LEN), &mut head))
				.is_ok()
			{
				out.push((p, head));
			}
		}
		out
	})
	.await
	.unwrap_or_default();
	let Some((file, version)) = osupdate::pick_update(&info, &images) else {
		match problem {
			Some(nspire_update::Error::Network { .. }) | None => {
				dialogs::ask(&w.win, "Connection Error", CONNECTION_ERROR, &["Close"], 0).await;
			}
			Some(e) => {
				let msg = format!(
					"{e}\n\nNo updates found in download folder.\nNewer versions may be available at www.education.ti.com"
				);
				dialogs::ask(&w.win, TITLE, &msg, &["OK"], 0).await;
			}
		}
		return;
	};
	if offer(&w, &format::version(version), &format::version(info.os_version)).await == Some(true) {
		install(w, port, Some(file)).await;
	}
}

/// TI's `License Agreement` dialog with the licence's name, page and summary; `true` only for an explicit accept.
async fn license_dialog(w: &Window, release: &nspire_update::OsRelease) -> bool {
	let license = release.product.license;
	let (tx, rx) = async_channel::bounded::<bool>(1);
	let win = gtk::Window::builder()
		.title("License Agreement")
		.transient_for(&w.win)
		.modal(true)
		.resizable(false)
		.build();
	let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
	body.set_margin_top(16);
	body.set_margin_bottom(12);
	body.set_margin_start(16);
	body.set_margin_end(16);
	let label = |text: &str| {
		gtk::Label::builder()
			.label(text)
			.wrap(true)
			.max_width_chars(70)
			.xalign(0.0)
			.build()
	};
	body.append(&label("The license agreement applies to the following downloads:"));
	body.append(&label(&release.file_name));
	let name = label(license.name);
	name.add_css_class("heading");
	body.append(&name);
	body.append(&label(license.summary));
	let link = gtk::LinkButton::with_label(license.url, "Full license text (education.ti.com)");
	link.set_halign(gtk::Align::Start);
	body.append(&link);
	let accept = gtk::CheckButton::with_label("I accept the terms of the license agreement.");
	let refuse = gtk::CheckButton::with_label("I do not accept the terms of the license agreement.");
	accept.set_group(Some(&refuse));
	refuse.set_active(true);
	body.append(&accept);
	body.append(&refuse);
	let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	buttons.set_halign(gtk::Align::End);
	let cont = gtk::Button::with_label("Continue");
	let cancel = gtk::Button::with_label("Cancel");
	// Nothing is accepted by default: Continue waits for "I accept".
	cont.set_sensitive(false);
	accept.bind_property("active", &cont, "sensitive").build();
	buttons.append(&cont);
	buttons.append(&cancel);
	body.append(&buttons);
	win.set_child(Some(&body));
	let (t, a) = (tx.clone(), accept.clone());
	cont.connect_clicked(move |b| {
		let _ = t.try_send(a.is_active());
		super::dialogs::close_window(b);
	});
	cancel.connect_clicked(super::dialogs::close_window);
	win.connect_close_request(move |_| {
		let _ = tx.try_send(false);
		glib::Propagation::Proceed
	});
	dialogs::add_escape(&win);
	win.present();
	rx.recv().await.unwrap_or(false)
}

/// Unwinds the download thread out of `nspire_update` when Cancel is pressed.
struct Cancelled;

/// Download `release` into the cache with TI's progress dialog and Cancel; `None` when cancelled or failed.
async fn download(w: &Window, release: nspire_update::OsRelease) -> Option<PathBuf> {
	let Some(dir) = nspire_update::cache_dir() else {
		dialogs::error(&w.win, "No home folder to download into.").await;
		return None;
	};
	let dialog = ProgressDialog::new(&w.win, "Downloading OS Update", true);
	dialog.set_text("Downloading the latest OS. Please wait...", "Downloading...");
	let (ptx, prx) = async_channel::unbounded::<Progress>();
	// The result, or `None` from Cancel: a stalled download must not hold the dialog until its timeout.
	let (done_tx, done_rx) = async_channel::bounded(2);
	let stop = Arc::new(AtomicBool::new(false));
	// The bar is fed here, not by a future on `prx`: that would hold the dialog as long as a stalled download.
	let (d, t, s) = (dialog.clone(), done_tx.clone(), stop.clone());
	glib::timeout_add_local(Duration::from_millis(100), move || {
		while let Ok(p) = prx.try_recv() {
			d.set_fraction(p.done as f64 / p.total.max(1) as f64);
		}
		if d.cancelled() {
			s.store(true, Ordering::Relaxed);
			let _ = t.try_send(None);
		}
		if d.cancelled() || t.is_closed() {
			glib::ControlFlow::Break
		} else {
			glib::ControlFlow::Continue
		}
	});
	let client = w.backend.os_updates();
	glib::spawn_future_local(async move {
		let job = gio::spawn_blocking(move || {
			client.download(&release, &dir, &mut |p| {
				// shortcut: nspire-update has no cancel API; unwinding out of the progress callback (at most 64 KB
				// later) is the abort. Replace when the crate takes a cancel flag.
				if stop.load(Ordering::Relaxed) {
					std::panic::resume_unwind(Box::new(Cancelled));
				}
				let _ = ptx.try_send(p);
			})
		});
		let _ = done_tx.send(Some(job.await)).await;
	});
	let result = done_rx.recv().await.ok().flatten();
	let cancelled = dialog.cancelled();
	dialog.close();
	// The bar's timer holds the dialog until this channel closes.
	drop(done_rx);
	match result {
		Some(Ok(Ok(path))) if !cancelled => Some(path),
		Some(Ok(Err(nspire_update::Error::Network { .. }))) if !cancelled => {
			dialogs::ask(&w.win, "Connection Error", CONNECTION_ERROR, &["Close"], 0).await;
			None
		}
		Some(Ok(Err(e))) if !cancelled => {
			dialogs::error(&w.win, &e.to_string()).await;
			None
		}
		_ => {
			dialogs::info(&w.win, transfer::CANCELED).await;
			None
		}
	}
}

/// TI's "A newer version of the OS is available" dialog: `Some(install ticked)` for Continue, `None` for Close.
async fn offer(w: &Window, new: &str, current: &str) -> Option<bool> {
	let (tx, rx) = async_channel::bounded::<Option<bool>>(1);
	let win = gtk::Window::builder()
		.title(TITLE)
		.transient_for(&w.win)
		.modal(true)
		.resizable(false)
		.build();
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(16);
	body.set_margin_bottom(12);
	body.set_margin_start(16);
	body.set_margin_end(16);
	body.append(
		&gtk::Label::builder()
			.label(format!(
				"A newer version of the OS ({new}) is available. You are currently running {current}."
			))
			.wrap(true)
			.max_width_chars(50)
			.xalign(0.0)
			.build(),
	);
	let check = gtk::CheckButton::builder()
		.label("_Install OS on my handheld")
		.use_underline(true)
		.active(true)
		.build();
	body.append(&check);
	let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	buttons.set_halign(gtk::Align::End);
	let cont = gtk::Button::with_mnemonic("C_ontinue");
	let close = gtk::Button::with_mnemonic("_Close");
	buttons.append(&cont);
	buttons.append(&close);
	body.append(&buttons);
	win.set_child(Some(&body));
	let (t, c) = (tx.clone(), check.clone());
	cont.connect_clicked(move |b| {
		let _ = t.try_send(Some(c.is_active()));
		super::dialogs::close_window(b);
	});
	close.connect_clicked(super::dialogs::close_window);
	win.connect_close_request(move |_| {
		let _ = tx.try_send(None);
		glib::Propagation::Proceed
	});
	win.set_default_widget(Some(&cont));
	dialogs::add_escape(&win);
	win.present();
	rx.recv().await.ok().flatten()
}
