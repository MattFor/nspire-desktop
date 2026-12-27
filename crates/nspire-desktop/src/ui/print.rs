//! File ▸ Print...: GTK's print dialog, one page of the document on each sheet, drawn as the work area shows it
//! but on white paper with dark text, whatever the theme.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{cairo, gio, glib};
use nspire_doc::PageId;

use super::dialogs::Progress;
use super::editor::DocTab;
use super::window::Window;

/// Call `f` after each painted frame of `w` until it returns true, at most ten frames. Only then is the layout
/// of a page just shown sure to be done: a widget waiting for its layout draws nothing.
pub fn after_paint(w: &gtk::Widget, f: impl FnMut() -> bool + 'static) {
	let Some(clock) = w.frame_clock() else { return };
	let (f, left, widget) = (RefCell::new(f), Cell::new(10), w.clone());
	let id = Rc::new(Cell::new(None));
	let handler = id.clone();
	id.set(Some(clock.connect_after_paint(move |clock| {
		left.set(left.get() - 1);
		if (f.borrow_mut())() || left.get() == 0 {
			if let Some(h) = handler.take() {
				clock.disconnect(h);
			}
		} else {
			widget.queue_draw();
		}
	})));
	w.queue_draw();
}

/// How long a page, and all of them, may take before a dialog with Cancel shows.
const DIALOG_AFTER: [Duration; 2] = [Duration::from_millis(300), Duration::from_secs(1)];

/// Wait until the page `t` shows has its results, with `dialog` when that or the work since `start` takes long. False
/// after Cancel, or when the page is gone.
async fn results(t: &DocTab, dialog: &mut Option<Progress>, start: Instant, page: usize, of: usize) -> bool {
	let since = Instant::now();
	let mut frames = 0;
	// Views place some children after their first layout, in an idle (Graphs' axis marks), and a result can start the
	// next evaluation: all has to rest for three frames.
	while frames < 3 {
		if dialog.is_none() && (since.elapsed() > DIALOG_AFTER[0] || start.elapsed() > DIALOG_AFTER[1]) {
			*dialog = t.window().map(|w| Progress::new(&w.win, "Print", true));
			dialog.iter().for_each(Progress::escape_cancels);
		}
		if let Some(d) = dialog {
			if d.cancelled() {
				return false;
			}
			d.set_text("Preparing the pages", &format!("Page {page} of {of}"));
			d.set_fraction(page as f64 / of as f64);
		}
		let (tx, rx) = async_channel::bounded(1);
		after_paint(t.root.upcast_ref(), move || tx.try_send(()).is_ok());
		// A minimised window paints nothing; Cancel must work there too.
		match glib::future_with_timeout(Duration::from_millis(200), rx.recv()).await {
			Ok(Ok(())) if t.settled() => frames += 1,
			Ok(Err(_)) => return false,
			_ => frames = 0,
		}
	}
	true
}

/// The page `t` shows, as Capture Page takes it.
async fn shown_page(t: &DocTab) -> Option<nspire_link::Screenshot> {
	let (tx, rx) = async_channel::bounded(1);
	let tab = t.clone();
	after_paint(t.root.upcast_ref(), move || {
		tab.capture_page().is_some_and(|shot| tx.try_send(shot).is_ok())
	});
	rx.recv().await.ok()
}

/// Each page of `t` as Print draws it: white paper, dark text; a DataQuest page gives a sheet for each view its
/// Print All Settings name; none after Cancel. The tab is back on its page afterwards.
pub async fn sheets(t: &DocTab) -> Vec<(PageId, nspire_link::Screenshot)> {
	// Ctrl+P again while the pages are being taken.
	if t.content.has_css_class("paper") {
		return Vec::new();
	}
	let back = t.page();
	let pages = crate::model::doc::pages(&t.doc.borrow());
	if let Some(w) = t.window() {
		w.hide_toast();
	}
	// Pictures taken on paper must not reach the Page Sorter.
	let kept = t.thumbs.borrow().clone();
	t.content.add_css_class("paper");
	let win = t.root.root();
	let focus = win.as_ref().and_then(RootExt::focus);
	let mut sheets = Vec::new();
	let (mut dialog, start) = (None, Instant::now());
	// A page has widgets to draw only while it is shown, so each one is shown in turn.
	for (&p, page) in pages.iter().zip(1..) {
		t.go_to(p);
		// No caret or focus ring on paper.
		if let Some(w) = &win {
			w.set_focus(None::<&gtk::Widget>);
		}
		let mut ready = results(t, &mut dialog, start, page, pages.len()).await;
		let data = t.dataquest_view();
		let views = data.as_ref().map(|v| v.printed_views()).unwrap_or_default();
		if let Some(v) = data.filter(|_| ready && !views.is_empty()) {
			let shown = v.view();
			for view in views {
				v.show(view);
				ready = results(t, &mut dialog, start, page, pages.len()).await;
				if !ready {
					break;
				}
				sheets.extend(shown_page(t).await.map(|s| (p, s)));
			}
			v.show(shown);
		} else if ready {
			sheets.extend(shown_page(t).await.map(|s| (p, s)));
		}
		if !ready {
			sheets.clear();
			break;
		}
	}
	if let Some(d) = dialog {
		d.close();
	}
	t.go_to(back);
	t.content.remove_css_class("paper");
	*t.thumbs.borrow_mut() = kept;
	match focus.filter(|f| f.root().is_some()) {
		Some(f) => _ = f.grab_focus(),
		None => t.focus_page(),
	}
	sheets
}

/// Preview in the dialog of `op`: a PDF that `open` shows, [`in_viewer`] in the app. GTK's own preview frees its
/// surface twice from 4.20 on (GTK's issue 8640), which ends the app, and finds no viewer on macOS.
pub fn preview_as_pdf(
	op: &gtk::PrintOperation,
	win: &gtk::Window,
	open: impl Fn(&gtk::Window, &gio::File) + Clone + 'static,
) {
	let win = win.downgrade();
	op.connect_preview(move |_, preview, ctx, _| {
		let Some((file, pdf)) = gio::File::new_tmp(Some("preview-XXXXXX.pdf"))
			.ok()
			.and_then(|(file, _)| Some((file.clone(), cairo::PdfSurface::new(1.0, 1.0, file.path()?).ok()?)))
		else {
			return false;
		};
		let Ok(cr) = cairo::Context::new(&pdf) else {
			return false;
		};
		ctx.set_cairo_context(&cr, 72.0, 72.0);
		let sized = pdf.clone();
		preview.connect_got_page_size(move |_, _, page| {
			let unit = gtk::Unit::Points;
			let _ = sized.set_size(page.paper_width(unit), page.paper_height(unit));
		});
		let (win, open) = (win.clone(), open.clone());
		preview.connect_ready(move |preview, _| {
			let (preview, pdf, file) = (preview.clone(), pdf.clone(), file.clone());
			let (win, open) = (win.clone(), open.clone());
			// GTK still uses the operation while it says that it is ready.
			glib::idle_add_local_once(move || {
				let pages = preview
					.downcast_ref::<gtk::PrintOperation>()
					.map_or(0, |op| op.n_pages());
				for n in (0..pages).filter(|n| preview.is_selected(*n)) {
					preview.render_page(n);
				}
				preview.end_preview();
				pdf.finish();
				if let Some(win) = win.upgrade() {
					open(&win, &file);
				}
			});
		});
		true
	});
}

/// Open a preview in the user's PDF viewer.
pub fn in_viewer(win: &gtk::Window, file: &gio::File) {
	let on = win.clone();
	gtk::FileLauncher::new(Some(file)).launch(Some(win), None::<&gio::Cancellable>, move |r| {
		if let Err(e) = r
			&& !e.matches(gtk::DialogError::Dismissed)
		{
			super::dialogs::show_error(&on, format!("The preview could not be opened: {e}"));
		}
	});
}

/// Print the document of `t`; with `pdf`, into that file without the dialog. Gives the number of sheets drawn by
/// the time the dialog closes (the GUI tests).
pub async fn print(w: Window, t: DocTab, pdf: Option<PathBuf>) -> usize {
	let back = t.page();
	let (pages, sheets): (Vec<_>, Vec<_>) = sheets(&t)
		.await
		.iter()
		.filter_map(|(p, s)| Some((*p, surface(s)?)))
		.unzip();
	if sheets.is_empty() {
		return 0;
	}
	let drawn = Rc::new(Cell::new(0));
	let count = drawn.clone();
	let op = gtk::PrintOperation::new();
	preview_as_pdf(&op, w.win.upcast_ref(), in_viewer);
	op.set_job_name(&t.display_name());
	op.set_n_pages(i32::try_from(sheets.len()).unwrap_or(i32::MAX));
	if let Some(i) = pages
		.iter()
		.position(|p| *p == back)
		.and_then(|i| i32::try_from(i).ok())
	{
		op.set_current_page(i);
	}
	op.connect_draw_page(move |_, ctx, n| {
		let Some(img) = usize::try_from(n).ok().and_then(|n| sheets.get(n)) else {
			return;
		};
		let cr = ctx.cairo_context();
		let k = (ctx.width() / f64::from(img.width())).min(ctx.height() / f64::from(img.height()));
		cr.scale(k, k);
		if cr.set_source_surface(img, 0.0, 0.0).is_ok() && cr.paint().is_ok() {
			count.set(count.get() + 1);
		}
	});
	let action = match pdf {
		Some(path) => {
			op.set_export_filename(path);
			gtk::PrintOperationAction::Export
		}
		None => {
			op.set_allow_async(true);
			gtk::PrintOperationAction::PrintDialog
		}
	};
	if let Err(e) = op.run(action, Some(&w.win)) {
		super::dialogs::show_error(w.win.upcast_ref(), format!("The document could not be printed: {e}"));
	}
	drawn.get()
}

fn surface(s: &nspire_link::Screenshot) -> Option<cairo::ImageSurface> {
	let t = super::capture::texture(s);
	let mut img = cairo::ImageSurface::create(cairo::Format::ARgb32, t.width(), t.height()).ok()?;
	let stride = usize::try_from(img.stride()).ok()?;
	// gdk's download format is cairo's ARGB32.
	t.download(&mut img.data().ok()?, stride);
	Some(img)
}
