//! TI-Basic programs in the editor: what a running program asks of the window (`Disp` lines, the `Request`,
//! `RequestStr` and `Text` dialogs, Break).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use nspire_doc::apps::{App, Program, ProgramEdit};
use nspire_doc::{Edit, PaneId};
use nspire_math::{BlockKind, LibraryAccess, MathNode};

use super::drawscreen::DrawScreen;
use super::editor::{DocTab, WeakTab};
use crate::cas::{CasWorker, Keys};
use crate::model::calcmenu::CARET;

/// What a running program shows. It waits on a dialog: the CAS thread blocks until `reply` answers.
pub enum Dialog {
	/// The first drawing command: the page shows this screen from now on.
	Draw(Arc<DrawScreen>),
	/// `Request` / `RequestStr`: the typed text, `None` for Cancel.
	Request {
		/// The prompt.
		prompt: String,
		/// The answer.
		reply: mpsc::Sender<Option<String>>,
		/// Break (F12 in the dialog): set, and the dialog cancels.
		stop: Arc<AtomicBool>,
	},
	/// `Text`: the message, answered when the user clicks OK.
	Text {
		/// The message.
		prompt: String,
		/// Sent when the dialog closes.
		reply: mpsc::Sender<()>,
		/// Break, as for `Request`.
		stop: Arc<AtomicBool>,
	},
}

/// The [`nspire_basic::Io`] of one run, on the CAS thread: `Disp` lines are collected for the history, which shows
/// them meanwhile, and dialogs go to the main loop.
pub struct ProgramIo {
	/// `Disp` lines in order, the newest kept.
	pub lines: Arc<Mutex<nspire_basic::Shown>>,
	dialogs: async_channel::Sender<Dialog>,
	stop: Arc<AtomicBool>,
	keys: Arc<Keys>,
	screen: Option<Arc<DrawScreen>>,
	drawing: bool,
}

impl ProgramIo {
	/// A run on `cas` that ends once `stop` is set, with its dialogs in `dialogs`; its keys start clear. Without a
	/// `screen` the drawing commands are refused.
	pub fn new(
		dialogs: async_channel::Sender<Dialog>,
		cas: &CasWorker,
		stop: Arc<AtomicBool>,
		screen: Option<Arc<DrawScreen>>,
	) -> ProgramIo {
		let keys = cas.keys();
		keys.asked.store(false, Ordering::Relaxed);
		if let Ok(mut q) = keys.queue.lock() {
			q.clear();
		}
		ProgramIo {
			lines: Arc::default(),
			dialogs,
			stop,
			keys,
			screen,
			drawing: false,
		}
	}
}

/// The lines of a run, also after its engine ended in a panic.
pub fn shown(lines: &Mutex<nspire_basic::Shown>) -> std::sync::MutexGuard<'_, nspire_basic::Shown> {
	lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Keys a program may hold unread; more are dropped.
const MAX_KEYS: usize = 64;

/// TI's `getKey()` name of a key on a computer (reference guide): Esc, Tab, Down and Enter by name, a character as
/// itself; `None` for the keys TI gives no name (function keys, the other arrows).
fn key_name(key: gdk::Key) -> Option<String> {
	use gdk::Key as K;
	let name = match key {
		K::Escape => "esc",
		K::Tab => "tab",
		K::Down | K::KP_Down => "down",
		K::Return | K::KP_Enter | K::ISO_Enter => "enter",
		_ => return key.to_unicode().filter(|c| !c.is_control()).map(String::from),
	};
	Some(name.to_owned())
}

/// A key in the Calculator while an entry runs: F12 is TI's Break on a computer, and Esc too until a program asks
/// for a key. Once it has, keys with a TI name go to `getKey()` and the others do nothing (an arrow would move the
/// focus away). `Proceed` leaves the rest to the Calculator: typing before that, shortcuts.
pub fn key(run: &super::calc::Run, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
	let keys = run.engine().keys();
	let asked = keys.asked.load(Ordering::Relaxed);
	if key == gdk::Key::F12 || key == gdk::Key::Escape && !asked {
		run.stop();
		return glib::Propagation::Stop;
	}
	if !asked || state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
		return glib::Propagation::Proceed;
	}
	if let Some(name) = key_name(key)
		&& let Ok(mut q) = keys.queue.lock()
		&& q.len() < MAX_KEYS
	{
		q.push_back(name);
	}
	glib::Propagation::Stop
}

impl nspire_basic::Io for ProgramIo {
	fn disp(&mut self, values: &[MathNode]) {
		shown(&self.lines).push(values);
	}

	fn disp_at(&mut self, line: usize, values: &[MathNode]) {
		shown(&self.lines).set(line, values);
	}

	fn echo(&mut self, words: &[String]) {
		shown(&self.lines).push_echo(words);
	}

	fn request(&mut self, prompt: &str, _string: bool) -> Option<String> {
		let (reply, rx) = mpsc::channel();
		let d = Dialog::Request {
			prompt: prompt.to_owned(),
			reply,
			stop: self.stop.clone(),
		};
		self.dialogs.send_blocking(d).ok()?;
		rx.recv().ok().flatten()
	}

	fn text(&mut self, prompt: &str) {
		let (reply, rx) = mpsc::channel();
		let d = Dialog::Text {
			prompt: prompt.to_owned(),
			reply,
			stop: self.stop.clone(),
		};
		if self.dialogs.send_blocking(d).is_ok() {
			let _ = rx.recv();
		}
	}

	fn draw(&mut self, what: nspire_basic::Draw) -> bool {
		let Some(screen) = &self.screen else { return false };
		screen.draw(what);
		if !std::mem::replace(&mut self.drawing, true) {
			let _ = self.dialogs.send_blocking(Dialog::Draw(screen.clone()));
		}
		true
	}

	fn interrupted(&self) -> bool {
		self.stop.load(Ordering::Relaxed)
	}

	fn key(&mut self, wait: bool) -> String {
		self.keys.asked.store(true, Ordering::Relaxed);
		loop {
			if let Some(k) = self.keys.queue.lock().ok().and_then(|mut q| q.pop_front()) {
				return k;
			}
			if !wait || self.interrupted() {
				return String::new();
			}
			std::thread::sleep(Duration::from_millis(20));
		}
	}
}

/// Shows the dialogs of a run over `parent` until the run drops its sender; `draw` gets its drawing screen.
pub fn serve_dialogs(
	parent: gtk::Window,
	rx: async_channel::Receiver<Dialog>,
	draw: impl Fn(Arc<DrawScreen>) + 'static,
) {
	glib::spawn_future_local(async move {
		while let Ok(d) = rx.recv().await {
			match d {
				Dialog::Draw(screen) => draw(screen),
				Dialog::Request { prompt, reply, stop } => {
					let _ = reply.send(dialog(&parent, "Request", &prompt, true, &stop).await);
				}
				Dialog::Text { prompt, reply, stop } => {
					dialog(&parent, "Text", &prompt, false, &stop).await;
					let _ = reply.send(());
				}
			}
		}
	});
}

/// The `Request` dialog (the prompt, an input line, OK and Cancel; the typed text) or the `Text` one (the message
/// and OK). F12, TI's Break on a computer, sets `stop` and cancels, so a dialog in an endless loop can be broken.
async fn dialog(
	parent: &gtk::Window,
	title: &str,
	prompt: &str,
	input: bool,
	stop: &Arc<AtomicBool>,
) -> Option<String> {
	let (tx, rx) = async_channel::bounded::<Option<String>>(1);
	let win = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let entry = gtk::Entry::builder().activates_default(true).width_chars(30).build();
	entry.set_visible(input);
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	cancel.set_visible(input);
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_halign(gtk::Align::End);
	bar.append(&ok);
	bar.append(&cancel);
	let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	// A program's string can be long: wrapped, scrolled past 400 px, and cut.
	body.append(
		&gtk::ScrolledWindow::builder()
			.child(
				&gtk::Label::builder()
					.label(nspire_basic::cut(prompt, PROMPT_CHARS))
					.wrap(true)
					.wrap_mode(gtk::pango::WrapMode::WordChar)
					.max_width_chars(60)
					.xalign(0.0)
					.build(),
			)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.propagate_natural_width(true)
			.propagate_natural_height(true)
			.max_content_height(400)
			.build(),
	);
	body.append(&entry);
	body.append(&bar);
	win.set_child(Some(&body));
	win.set_default_widget(Some(&ok));
	let keys = gtk::EventControllerKey::new();
	let (w, s) = (win.downgrade(), stop.clone());
	keys.connect_key_pressed(move |_, key, _, _| {
		if key != gdk::Key::F12 {
			return glib::Propagation::Proceed;
		}
		s.store(true, Ordering::Relaxed);
		if let Some(w) = w.upgrade() {
			w.close();
		}
		glib::Propagation::Stop
	});
	win.add_controller(keys);
	let (t, i) = (tx.clone(), entry.clone());
	ok.connect_clicked(move |b| {
		let _ = t.try_send(Some(i.text().to_string()));
		super::dialogs::close_window(b);
	});
	let t = tx.clone();
	cancel.connect_clicked(move |b| {
		let _ = t.try_send(None);
		super::dialogs::close_window(b);
	});
	win.connect_close_request(move |_| {
		let _ = tx.try_send(None);
		glib::Propagation::Proceed
	});
	super::dialogs::add_escape(&win);
	win.present();
	if input {
		entry.grab_focus();
	} else {
		ok.grab_focus();
	}
	rx.recv().await.ok().flatten()
}

/// TI's Library Access choices, in the order of its drop-down.
pub(super) const ACCESS: [&str; 3] = ["None", "LibPriv", "LibPub (Show in Catalog)"];

fn access_index(a: Option<LibraryAccess>) -> u32 {
	match a {
		None => 0,
		Some(LibraryAccess::Private) => 1,
		Some(LibraryAccess::Public) => 2,
	}
}

pub(super) fn access_of(i: u32) -> Option<LibraryAccess> {
	match i {
		1 => Some(LibraryAccess::Private),
		2 => Some(LibraryAccess::Public),
		_ => None,
	}
}

/// TI's message for a name it refuses in Rename (`pged` 306).
pub(super) const INVALID_NAME: &str = "Invalid name.\n\nMake sure that the name:\n◆  does not begin with a digit\n◆  does not \
	contain spaces or special characters\n◆  does not use underscore or period in invalid manner\n◆  does not exceed \
	the maximum length\n◆  is not a reserved name or a system variable \n\nSee the Calculator section in the \
	documentation for more details.";

/// TI's message for a change to a locked program.
const LOCKED: &str = "Variable is locked.\n\nLocked variables cannot be deleted or modified.";

/// Find ignores case, as TI-Basic names do **[inferred]**.
const SEARCH: gtk::TextSearchFlags = gtk::TextSearchFlags::CASE_INSENSITIVE.union(gtk::TextSearchFlags::TEXT_ONLY);

/// The Actions menu items that ask in a dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
	/// Find (Ctrl+F).
	Find,
	/// Find and Replace (Ctrl+H).
	Replace,
	/// Go to Line (Ctrl+G).
	Line,
	/// Change Library Access.
	Access,
	/// Rename.
	Rename,
	/// Create Copy.
	Copy,
	/// Close.
	Close,
}

/// A Program Editor dialog: a label and entry per field (the first `fixed` read-only), a `Library Access:` choice
/// when `access` is given, then `buttons` and `Cancel`. Resolves to the button clicked, the fields' texts and the
/// choice; `None` for Cancel or Esc.
async fn form(
	parent: &gtk::Window,
	title: &str,
	fields: &[(&str, &str)],
	fixed: usize,
	access: Option<u32>,
	buttons: &[&str],
) -> Option<(usize, Vec<String>, u32)> {
	let (tx, rx) = async_channel::bounded(1);
	let dlg = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(8).build();
	let label = |text: &str| gtk::Label::builder().label(text).xalign(0.0).build();
	let mut entries = Vec::new();
	for (row, (name, text)) in (0..).zip(fields) {
		let e = gtk::Entry::builder()
			.text(*text)
			.hexpand(true)
			.activates_default(true)
			.editable(entries.len() >= fixed)
			.can_focus(entries.len() >= fixed)
			.build();
		grid.attach(&label(name), 0, row, 1, 1);
		grid.attach(&e, 1, row, 1, 1);
		entries.push(e);
	}
	let choice = access.map(|a| {
		let d = gtk::DropDown::from_strings(&ACCESS);
		d.set_selected(a);
		let row = i32::try_from(fields.len()).unwrap_or(0);
		grid.attach(&label("Library Access:"), 0, row, 1, 1);
		grid.attach(&d, 1, row, 1, 1);
		d
	});
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_halign(gtk::Align::End);
	for (i, text) in buttons.iter().chain(&["Cancel"]).enumerate() {
		let b = gtk::Button::with_label(text);
		let (tx, entries, choice) = (tx.clone(), entries.clone(), choice.clone());
		let cancel = i == buttons.len();
		b.connect_clicked(move |b| {
			let texts = entries.iter().map(|e| e.text().to_string()).collect();
			let picked = choice.as_ref().map_or(0, gtk::DropDown::selected);
			let _ = tx.try_send((!cancel).then_some((i, texts, picked)));
			super::dialogs::close_window(b);
		});
		if i == 0 {
			dlg.set_default_widget(Some(&b));
		}
		bar.append(&b);
	}
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(&grid);
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.connect_close_request(move |_| {
		let _ = tx.try_send(None);
		glib::Propagation::Proceed
	});
	super::dialogs::add_escape(&dlg);
	dlg.present();
	if let Some(e) = entries.get(fixed) {
		e.grab_focus();
	}
	rx.recv().await.ok().flatten()
}

/// Words TI's editor shows in blue: control, input and output. Other built-in names are upright.
static BLUE_WORDS: std::sync::LazyLock<std::collections::HashSet<&str>> = std::sync::LazyLock::new(|| {
	"define local if then else elseif endif for endfor while endwhile loop endloop try endtry cycle exit goto lbl disp \
	 dispat request requeststr text getkey send get getstr refreshprobevars"
		.split_whitespace()
		.collect()
});

/// The built-in names in lowercase, from the Catalog.
static BUILT_IN: std::sync::LazyLock<std::collections::HashSet<String>> = std::sync::LazyLock::new(|| {
	let word = |r: crate::model::catalog::Row| {
		let name: String = r
			.name
			.chars()
			.take_while(|c| c.is_alphanumeric() || *c == '_')
			.collect();
		name.to_lowercase()
	};

	let catalog = crate::model::catalog::catalog().into_iter().map(word);
	catalog.filter(|w| w.len() > 1).collect()
});

/// Characters of a `Request` or `Text` prompt the dialog shows: a few screens.
const PROMPT_CHARS: usize = 4000;
/// Typing is stored after this pause.
const FLUSH_DELAY: Duration = Duration::from_millis(600);
/// One indent level of TI's CX II editor.
const INDENT: &str = "  ";

/// A Program Editor pane: the read-only `Define name(…)=` header with its parameters, `Prgm`/`Func`, the body and
/// the end word. Clones share it.
#[derive(Clone)]
pub struct ProgramView(Rc<ViewInner>);

/// Its widgets and state.
pub struct ViewInner {
	/// The pane's widget.
	pub root: gtk::Box,
	/// The body.
	pub view: gtk::TextView,
	params: gtk::Entry,
	buffer: gtk::TextBuffer,
	header: gtk::Label,
	lines: gtk::Label,
	tab: WeakTab,
	pane: PaneId,
	name: String,
	/// `Prgm` or `Func` and its end word.
	block: [gtk::Label; 2],
	timer: RefCell<Option<glib::SourceId>>,
	detached: Cell<bool>,
	/// The first and last line edited since the last colouring.
	edited: Cell<Option<(i32, i32)>>,
}

impl std::ops::Deref for ProgramView {
	type Target = ViewInner;

	fn deref(&self) -> &ViewInner {
		&self.0
	}
}

/// GTK scrolls to a line before `scroll` grows to the height of its text, and stays there: lines are out of sight
/// above while the page has room for them below.
fn keep_page_full(scroll: &gtk::ScrolledWindow) {
	let (weak, waits) = (scroll.downgrade(), Rc::new(Cell::new(false)));
	let look = move |a: &gtk::Adjustment| {
		let Some(scroll) = weak.upgrade().filter(|_| a.value() > 0.0 && !waits.replace(true)) else {
			return;
		};
		let waits = waits.clone();
		laid_out(&scroll, move |s| {
			waits.set(false);
			let (a, room) = (s.vadjustment(), f64::from(s.height()));
			let last = (a.upper() - room).max(0.0);
			if a.value() > last {
				a.set_page_size(room);
				a.set_value(last);
			}
		});
	};
	let a = scroll.vadjustment();
	a.connect_value_changed(look.clone());
	a.connect_changed(look);
}

/// Calls `f` when `w` has the height of its new text: GTK measures the text, then lays out, in the next frames.
pub(super) fn laid_out<W: IsA<gtk::Widget>>(w: &W, f: impl Fn(&W) + 'static) {
	let frames = Cell::new(0);
	w.add_tick_callback(move |w, _| {
		frames.set(frames.get() + 1);
		if frames.get() < 3 {
			return glib::ControlFlow::Continue;
		}
		f(w);
		glib::ControlFlow::Break
	});
}

/// Puts the caret of `view`, which holds `new`, behind the place where that differs from `old`.
pub(super) fn caret_to_change(view: &gtk::TextView, old: &str, new: &str) {
	let chars = |s: &str| s.chars().collect::<Vec<_>>();
	let Some((_, end)) = crate::model::doc::changed_range(&chars(old), &chars(new)) else {
		return;
	};
	let b = view.buffer();
	b.place_cursor(&b.iter_at_offset(i32::try_from(end).unwrap_or(i32::MAX)));
	view.grab_focus();
	show_caret(view);
}

/// Scrolls `view` to its caret. A new view waits for its first layout: scrolled before that, GTK takes the height of
/// its lines as zero, and the text stays out of sight.
pub(super) fn show_caret(view: &gtk::TextView) {
	let scroll = |v: &gtk::TextView| v.scroll_to_mark(&v.buffer().get_insert(), 0.1, false, 0.0, 0.0);
	if view.height() > 0 {
		scroll(view);
	}
	laid_out(view, scroll);
}

fn fixed_label(text: &str) -> gtk::Label {
	let l = gtk::Label::builder().label(text).xalign(0.0).build();
	l.add_css_class("monospace");
	l
}

fn access_word(access: Option<LibraryAccess>) -> &'static str {
	match access {
		Some(LibraryAccess::Public) => "LibPub ",
		Some(LibraryAccess::Private) => "LibPriv ",
		None => "",
	}
}

impl ProgramView {
	/// The view of `p` on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId, p: &Program) -> ProgramView {
		let block = match p.kind {
			BlockKind::Func => ["Func", "EndFunc"],
			BlockKind::Prgm => ["Prgm", "EndPrgm"],
		}
		.map(fixed_label);
		let header = gtk::Label::builder().xalign(0.0).build();
		header.add_css_class("python-name");
		let lines = gtk::Label::new(None);
		lines.add_css_class("python-name");
		let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		header.set_hexpand(true);
		top.append(&header);
		top.append(&lines);
		let params = gtk::Entry::builder().text(&p.params).has_frame(false).build();
		params.add_css_class("monospace");
		params.add_css_class("program-params");
		// As wide as its text, as TI's header field.
		let fit = |e: &gtk::Entry| {
			// An empty field is still wide enough to click.
			let n = i32::try_from(e.text().chars().count()).unwrap_or(0).max(3);
			e.set_width_chars(3);
			e.set_max_width_chars(n);
		};
		fit(&params);
		params.connect_changed(fit);
		params.update_property(&[gtk::accessible::Property::Label("Parameters")]);
		let define = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		let name = fixed_label("");
		name.set_markup(&format!(
			"Define {}<b>{}</b>(",
			access_word(p.access),
			glib::markup_escape_text(&p.name)
		));
		define.append(&name);
		define.append(&params);
		define.append(&fixed_label(")="));
		let buffer = gtk::TextBuffer::new(None);
		buffer.set_text(&p.body.join("\n"));
		buffer.set_enable_undo(false);
		buffer.place_cursor(&buffer.start_iter());
		let view = gtk::TextView::builder().buffer(&buffer).monospace(true).build();
		view.add_css_class("program-body");
		view.update_property(&[gtk::accessible::Property::Label("Program body")]);
		let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
		page.set_margin_start(6);
		page.set_margin_top(6);
		page.append(&define);
		page.append(&block[0]);
		// The view scrolls itself, so GTK draws only the lines in sight.
		let scroll = gtk::ScrolledWindow::builder()
			.child(&view)
			.propagate_natural_height(true)
			.build();
		keep_page_full(&scroll);
		page.append(&scroll);
		page.append(&block[1]);
		page.set_vexpand(true);
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.append(&top);
		root.append(&page);
		let v = ProgramView(Rc::new(ViewInner {
			root,
			view,
			params,
			buffer,
			header,
			lines,
			tab: tab.downgrade(),
			pane,
			name: p.name.clone(),
			block,
			timer: RefCell::new(None),
			detached: Cell::new(false),
			edited: Cell::new(None),
		}));
		v.show_program(tab, p);
		v.show_position();
		super::notes::keep_xml_chars(&v.buffer);
		super::notes::keep_xml_chars_in(&v.params);
		// Only the lines an edit touched are coloured again.
		let weak = Rc::downgrade(&v.0);
		v.buffer.connect_insert_text(move |_, at, text| {
			if let Some(v) = weak.upgrade() {
				let n = text.matches('\n').count() as i32;
				ProgramView(v).edited(at.line(), at.line() + n);
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.buffer.connect_delete_range(move |_, s, e| {
			if let Some(v) = weak.upgrade() {
				let l = s.line().min(e.line());
				ProgramView(v).edited(l, l);
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.buffer.connect_changed(move |_| {
			if let Some(v) = weak.upgrade().map(ProgramView) {
				v.show_position();
				if let Some((from, to)) = v.edited.take() {
					v.colour(from, to);
				}
				v.schedule_flush();
			}
		});
		// The theme's colours are known once the view is on screen.
		let weak = Rc::downgrade(&v.0);
		v.view.connect_map(move |_| {
			if let Some(v) = weak.upgrade().map(ProgramView) {
				v.colour(0, i32::MAX);
			}
		});
		// Not a focus controller: its signals come before the field has or loses the keyboard.
		if let Some(text) = v.params.delegate() {
			let weak = Rc::downgrade(&v.0);
			text.connect_has_focus_notify(move |_| {
				if let Some(v) = weak.upgrade().map(ProgramView) {
					v.show_position();
				}
			});
		}
		// A click under the last line goes on at the end of the program.
		let click = gtk::GestureClick::new();
		let weak = Rc::downgrade(&v.0);
		click.connect_pressed(move |g, _, x, y| {
			let (Some(v), Some(page)) = (weak.upgrade(), g.widget()) else {
				return;
			};
			let at = page.pick(x, y, gtk::PickFlags::DEFAULT);
			if at.is_some_and(|w| w == page || w == v.block[1]) {
				v.buffer.place_cursor(&v.buffer.end_iter());
				v.view.grab_focus();
			}
		});
		page.add_controller(click);
		let weak = Rc::downgrade(&v.0);
		v.buffer.connect_mark_set(move |_, _, mark| {
			if mark.name().as_deref() == Some("insert")
				&& let Some(v) = weak.upgrade().map(ProgramView)
			{
				v.show_position();
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.params.connect_changed(move |_| {
			if let Some(v) = weak.upgrade().map(ProgramView) {
				v.schedule_flush();
			}
		});
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&v.0);
		let composing = super::im::composing(&v.view);
		keys.connect_key_pressed(move |_, key, _, state| {
			let Some(v) = weak.upgrade().map(ProgramView).filter(|_| !composing.get()) else {
				return glib::Propagation::Proceed;
			};
			v.key(key, state)
		});
		v.root.add_controller(keys);
		let focus = gtk::EventControllerFocus::new();
		let weak = Rc::downgrade(&v.0);
		focus.connect_enter(move |_| {
			// A Calculator beside it may have locked the program.
			if let Some(v) = weak.upgrade() {
				ProgramView(v).refresh_header();
			}
		});
		v.root.add_controller(focus);
		super::on_leave(&v.root, Rc::downgrade(&v.0), |v| ProgramView(v).flush());
		v
	}

	fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		use gdk::Key;
		let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
		match key {
			Key::b | Key::B if ctrl => _ = self.check(true),
			Key::r | Key::R if ctrl => self.run(),
			Key::t | Key::T if ctrl => self.toggle_comment(),
			Key::f | Key::F if ctrl => self.ask(Ask::Find),
			Key::h | Key::H if ctrl => self.ask(Ask::Replace),
			Key::g | Key::G if ctrl => self.ask(Ask::Line),
			Key::Return | Key::KP_Enter if !ctrl && self.view.has_focus() && self.view.is_editable() => self.new_line(),
			_ => return glib::Propagation::Proceed,
		}
		glib::Propagation::Stop
	}

	/// The body lines, in the characters TI reads.
	pub fn body(&self) -> Vec<String> {
		let (s, e) = self.buffer.bounds();
		// An empty editor is one empty line, as TI stores it.
		let text = self.buffer.text(&s, &e, false);
		text.split('\n').map(nspire_math::ti_spelling).collect()
	}

	/// The program buffer (tests type through it).
	pub fn buffer(&self) -> gtk::TextBuffer {
		self.buffer.clone()
	}

	/// Widens the lines to colour again by `from..=to`.
	fn edited(&self, from: i32, to: i32) {
		let r = self.edited.get().map_or((from, to), |(a, b)| (a.min(from), b.max(to)));
		self.edited.set(Some(r));
	}

	fn colour(&self, from: i32, to: i32) {
		colour(&self.view, from, to);
	}

	/// TI's line counter: the caret's body line (`0` in the `Define` line) and the number of body lines.
	fn show_position(&self) {
		let at = if self.params.delegate().is_some_and(|text| text.has_focus()) {
			0
		} else {
			self.buffer.iter_at_mark(&self.buffer.get_insert()).line() + 1
		};
		self.lines.set_label(&format!("{at}/{}", self.buffer.line_count()));
	}

	/// Enter: a new line indented to its block's depth; an end word just typed moves back to its opening line.
	fn new_line(&self) {
		let b = &self.buffer;
		b.delete_selection(true, true);
		let at = b.iter_at_mark(&b.get_insert());
		let row = at.line();
		let mut lines = self.body();
		let row_u = usize::try_from(row).unwrap_or(0);
		if let Some(current) = lines.get(row_u).cloned() {
			// Text after the caret goes to the new line.
			let col = usize::try_from(at.line_offset()).unwrap_or(0);
			let head: String = current.chars().take(col).collect();
			lines[row_u] = head.trim_end().to_owned();
			lines.insert(row_u + 1, String::new());
		}
		let levels = nspire_basic::indent_levels(&lines);
		let level_of = |i: usize| levels.get(i).copied().unwrap_or(0);
		// Re-indent the finished line (an EndIf typed flush moves back) and indent the new one.
		let mut line_start = at;
		line_start.set_line_offset(0);
		let mut text_start = line_start;
		while text_start.char() == ' ' && text_start < at {
			text_start.forward_char();
		}
		let want = INDENT.repeat(level_of(row_u));
		let mut ls = line_start;
		b.delete(&mut ls, &mut text_start);
		let mut ls = b.iter_at_line(row).unwrap_or(ls);
		b.insert(&mut ls, &want);
		let mut caret = b.iter_at_mark(&b.get_insert());
		let rest_start = caret;
		let mut rest_end = caret;
		while rest_end.char() == ' ' {
			rest_end.forward_char();
		}
		if rest_start != rest_end {
			let (mut a, mut z) = (rest_start, rest_end);
			b.delete(&mut a, &mut z);
			caret = b.iter_at_mark(&b.get_insert());
		}
		b.insert(&mut caret, &format!("\n{}", INDENT.repeat(level_of(row_u + 1))));
		laid_out(&self.view, |v| v.scroll_mark_onscreen(&v.buffer().get_insert()));
	}

	/// Actions ▸ Comment/Uncomment (Ctrl+T): `©` before the caret's line, or taken away.
	pub fn toggle_comment(&self) {
		if !self.view.is_editable() {
			return;
		}
		let b = &self.buffer;
		let at = b.iter_at_mark(&b.get_insert());
		let Some(mut start) = b.iter_at_line(at.line()) else {
			return;
		};
		while start.char() == ' ' {
			start.forward_char();
		}
		if start.char() == '©' {
			let mut end = start;
			end.forward_char();
			b.delete(&mut start, &mut end);
		} else {
			b.insert(&mut start, "©");
		}
	}

	/// A menu item's text at the caret: lines after the first are indented as the caret's line is.
	pub fn insert(&self, text: &str) {
		if !self.view.is_editable() {
			return;
		}
		let b = &self.buffer;
		b.delete_selection(true, true);
		let mut at = b.iter_at_mark(&b.get_insert());
		let mut line = at;
		line.set_line_offset(0);
		let indent: String = b.text(&line, &at, false).chars().take_while(|&c| c == ' ').collect();
		let text = text.replace('\n', &format!("\n{indent}"));
		let caret = text.find(CARET);
		let clean = text.replace(CARET, "");
		let offset = at.offset();
		b.insert(&mut at, &clean);
		if let Some(c) = caret {
			let chars = i32::try_from(text[..c].chars().count()).unwrap_or(0);
			b.place_cursor(&b.iter_at_offset(offset + chars));
		}
		self.view.grab_focus();
	}

	fn schedule_flush(&self) {
		if let Some(t) = self.timer.borrow_mut().take() {
			t.remove();
		}
		let weak = Rc::downgrade(&self.0);
		let id = glib::timeout_add_local_once(FLUSH_DELAY, move || {
			if let Some(v) = weak.upgrade() {
				v.timer.borrow_mut().take();
				// GTK drops its scroll to the line that is typed when the text grows in the middle of it.
				if v.view.has_focus() {
					v.view.scroll_mark_onscreen(&v.buffer.get_insert());
				}
				ProgramView(v.clone()).flush();
				if let Some(t) = v.tab.upgrade() {
					t.undo_changed();
				}
			}
		});
		*self.timer.borrow_mut() = Some(id);
		if let Some(t) = self.tab.upgrade() {
			t.undo_changed();
		}
	}

	/// Whether something was typed that the document does not have yet.
	pub(super) fn is_typing(&self) -> bool {
		self.timer.borrow().is_some()
	}

	/// The page is re-rendered: this view never stores again.
	pub fn detach(&self) {
		self.detached.set(true);
		if let Some(t) = self.timer.borrow_mut().take() {
			t.remove();
		}
	}

	/// Stores the editor's text in the document when it changed; the page shows unstored changes until Check
	/// Syntax & Store.
	pub fn flush(&self) {
		if let Some(t) = self.timer.borrow_mut().take() {
			t.remove();
		}
		if self.detached.get() {
			return;
		}
		let Some(tab) = self.tab.upgrade() else { return };
		if !self.view.is_editable() {
			return;
		}
		let (params, body) = (self.params.text().trim().to_owned(), self.body());
		let app = tab.doc.borrow().pane(self.pane).and_then(|p| p.app());
		let Ok(App::Program(mut p)) = app else { return };
		if p.params != params || p.body != body {
			let edit = Edit::Program {
				pane: self.pane,
				edit: ProgramEdit::SetBody { params, body },
			};
			p.dirty |= tab.apply_from(edit, Some(self.pane));
			// More than one line makes a block of an expression.
			if p.expression {
				return self.refresh_header();
			}
		}
		self.show_program(&tab, &p);
	}

	fn refresh_header(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let app = tab.doc.borrow().pane(self.pane).and_then(|p| p.app());
		if let Ok(App::Program(p)) = app {
			self.show_program(&tab, &p);
		}
	}

	/// The parts of the view that follow the document: the header, the block's words, and no typing in a locked
	/// program.
	fn show_program(&self, tab: &DocTab, p: &Program) {
		let locked = super::progactions::is_locked(&tab.doc.borrow(), self.pane.problem, &p.name);
		self.header.set_label(&header_text(p, locked));
		self.block.iter().for_each(|l| l.set_visible(!p.expression));
		self.view.set_editable(!locked);
		self.params.set_editable(!locked);
	}

	/// Check Syntax & Store (Ctrl+B), or Check Syntax alone: TI's message with the cursor on the line, else the
	/// definition goes to the problem's variables. `true` when the program passed (and was stored).
	pub fn check(&self, store: bool) -> bool {
		let Some((tab, p)) = self.stored() else { return false };
		let Some(w) = tab.window() else { return false };
		match check_syntax(&p) {
			Err(e) => {
				if let Some(line) = e.line {
					self.go_to(line);
				}
				self.view.grab_focus();
				let message = e.error.display();
				let mut message = message.strip_prefix("Error: ").unwrap_or(&message).to_owned();
				// Not TI's: the arrow of the keyboard looks right and is no sign of TI-Basic.
				let outside_strings = |l: &String| l.split('"').step_by(2).any(|s| s.contains("->"));
				if e.line.and_then(|l| p.body.get(l)).is_some_and(outside_strings) {
					message += "\nTo store a value, type =: for the sign →.";
				}
				super::dialogs::show_error(w.win.upcast_ref(), message);
				false
			}
			Ok(_) if !store => {
				self.header.set_label(&format!("{}: No syntax errors found", self.name));
				true
			}
			Ok(_) => {
				if super::progactions::is_locked(&tab.doc.borrow(), self.pane.problem, &self.name) {
					// TI says nothing while there is nothing to store.
					if p.dirty {
						super::dialogs::show_error(w.win.upcast_ref(), LOCKED.to_owned());
					}
					return false;
				}
				let edit = Edit::Program {
					pane: self.pane,
					edit: ProgramEdit::Store,
				};
				let stored = tab.apply_from(edit, Some(self.pane));
				if stored {
					self.header.set_label(&format!("\"{}\" stored successfully", self.name));
				}
				stored
			}
		}
	}

	/// Run (Ctrl+R): stores the program, then puts `name()` on the entry line of the page's Calculator, or of a
	/// Calculator added on the next page.
	pub fn run(&self) {
		let Some((tab, p)) = self.stored() else { return };
		if p.dirty && !self.check(true) {
			return;
		}
		let calc = tab.program_view().1.or_else(|| {
			tab.insert_app(nspire_doc::NewApp::Calculator);
			tab.calc_view()
		});
		if let Some(c) = calc {
			// TI puts the caret between the brackets of a program with parameters.
			let caret = if self.params.text().trim().is_empty() {
				None
			} else {
				Some(CARET)
			};
			c.insert_item(&format!(
				"{}({})",
				self.name,
				caret.map(String::from).unwrap_or_default()
			));
			c.entry.grab_focus();
		}
	}

	/// Shows the dialog of an Actions menu item. TI's strings give its fields and messages, not its layout.
	pub fn ask(&self, what: Ask) {
		let v = self.clone();
		glib::spawn_future_local(async move {
			let Some(win) = v
				.tab
				.upgrade()
				.and_then(|t| t.window())
				.map(|w| w.win.clone().upcast::<gtk::Window>())
			else {
				return;
			};
			match what {
				Ask::Find | Ask::Replace => v.find_dialog(&win, what == Ask::Replace).await,
				Ask::Line => v.line_dialog(&win).await,
				Ask::Access => v.access_dialog(&win).await,
				Ask::Rename => v.rename_dialog(&win).await,
				Ask::Copy => return super::progactions::create_copy(v, &win).await,
				Ask::Close => return super::progactions::close(v, &win).await,
			}
			v.view.grab_focus();
		});
	}

	/// Find and Replace: from the caret on, then from the top; the search ignores case, as TI-Basic names do.
	async fn find_dialog(&self, win: &gtk::Window, replace: bool) {
		let b = &self.buffer;
		if replace && !self.view.is_editable() {
			return;
		}
		let selected = b
			.selection_bounds()
			.map(|(s, e)| b.text(&s, &e, false).to_string())
			.unwrap_or_default();
		let fields = [("Find:", selected.as_str()), ("Replace:", "")];
		let (title, fields, buttons): (&str, &[(&str, &str)], &[&str]) = if replace {
			("Find and Replace", &fields, &["Replace", "Replace All"])
		} else {
			("Find", &fields[..1], &["OK"])
		};
		let Some((button, texts, _)) = form(win, title, fields, 0, None, buttons).await else {
			return;
		};
		let what = texts.first().map_or("", String::as_str);
		let with = replace.then(|| texts.get(1).map_or("", String::as_str));
		if what.is_empty() {
			super::dialogs::ask(win, "Input Error", "Input Error. \"Find\" field is empty.", &["OK"], 0).await;
			return;
		}
		let found = match with {
			Some(with) if button == 1 => self.replace_all(what, with),
			_ => self.find_next(what, with),
		};
		if !found {
			super::dialogs::ask(win, "Error", "The text was not found", &["OK"], 0).await;
		}
	}

	/// Selects the next `what` from the caret, else from the top; with `with`, puts it in that place first (from the
	/// selection's start, so the text Find selected is the one replaced).
	fn find_next(&self, what: &str, with: Option<&str>) -> bool {
		let b = &self.buffer;
		let from = match (b.selection_bounds(), with) {
			(Some((s, _)), Some(_)) => s,
			(Some((_, e)), None) => e,
			(None, _) => b.iter_at_mark(&b.get_insert()),
		};
		let Some((mut s, mut e)) = from
			.forward_search(what, SEARCH, None)
			.or_else(|| b.start_iter().forward_search(what, SEARCH, None))
		else {
			return false;
		};
		if let Some(with) = with {
			let at = s.offset();
			b.begin_user_action();
			b.delete(&mut s, &mut e);
			b.insert(&mut s, with);
			b.end_user_action();
			(s, e) = (b.iter_at_offset(at), s);
		}
		b.select_range(&s, &e);
		self.view.scroll_to_iter(&mut s, 0.1, false, 0.0, 0.0);
		true
	}

	/// Replace All; `false` when `what` is nowhere.
	fn replace_all(&self, what: &str, with: &str) -> bool {
		let b = &self.buffer;
		let mut from = b.start_iter();
		let mut any = false;
		b.begin_user_action();
		while let Some((mut s, mut e)) = from.forward_search(what, SEARCH, None) {
			b.delete(&mut s, &mut e);
			b.insert(&mut s, with);
			// Go on after the new text: it is never searched again.
			from = s;
			any = true;
		}
		b.end_user_action();
		any
	}

	/// Go to Line: the caret to the start of a body line; past the end, the last line. Other text goes nowhere.
	async fn line_dialog(&self, win: &gtk::Window) {
		let Some((_, texts, _)) = form(win, "Go to Line", &[("Line Number:", "")], 0, None, &["OK"]).await else {
			return;
		};
		let line = texts.first().and_then(|t| t.trim().parse::<usize>().ok());
		if let Some(line) = line.and_then(|n| n.checked_sub(1)) {
			self.go_to(line);
		}
	}

	/// After Undo and Redo: the caret goes behind what the step changed. The page had `old` before and has `new` now.
	pub(super) fn show_change(&self, old: &Program, new: &Program) {
		caret_to_change(&self.view, &old.body.join("\n"), &new.body.join("\n"));
	}

	/// The caret to the start of a body line, counted from 0; past the end, to the last line.
	pub(super) fn go_to(&self, line: usize) {
		let b = &self.buffer;
		let line = i32::try_from(line).unwrap_or(i32::MAX).min(b.line_count() - 1);
		if let Some(it) = b.iter_at_line(line) {
			b.place_cursor(&it);
			show_caret(&self.view);
		}
	}

	/// The program as the document holds it, and its tab; `None` in a read-only document.
	pub(super) fn stored(&self) -> Option<(DocTab, Program)> {
		let tab = self.tab.upgrade()?;
		self.flush();
		let p = match tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			Ok(App::Program(p)) => p,
			_ => return None,
		};
		Some((tab, p))
	}

	/// Change Library Access: the program then has changes to store, as after an edit. The page is drawn again, so
	/// its `Define` line shows the new access.
	async fn access_dialog(&self, win: &gtk::Window) {
		let Some((tab, p)) = self.stored() else { return };
		let Some((_, _, picked)) = form(
			win,
			"Change Library Access",
			&[],
			0,
			Some(access_index(p.access)),
			&["OK"],
		)
		.await
		else {
			return;
		};
		if access_of(picked) != p.access {
			let edit = Edit::Program {
				pane: self.pane,
				edit: ProgramEdit::SetAccess(access_of(picked)),
			};
			tab.apply_from(edit, None);
		}
	}

	/// Rename: the program's variable takes the new name; the editor's text is stored under it.
	async fn rename_dialog(&self, win: &gtk::Window) {
		let Some((tab, p)) = self.stored() else { return };
		let problem = self.pane.problem;
		let taken = |n: &str| {
			tab.doc
				.borrow()
				.problem(problem)
				.is_ok_and(|pr| pr.variable(n).is_some())
		};
		if super::progactions::is_locked(&tab.doc.borrow(), problem, &p.name) {
			super::dialogs::ask(win, "Error", LOCKED, &["OK"], 0).await;
			return;
		}
		// The dialog comes back with what was typed until the name is good.
		let (mut name, mut picked) = (String::new(), access_index(p.access));
		loop {
			let fields = [("Name:", p.name.as_str()), ("Rename As:", name.as_str())];
			let Some((_, texts, access)) = form(win, "Rename", &fields, 1, Some(picked), &["OK"]).await else {
				return;
			};
			name = texts.get(1).map_or("", |t| t.trim()).to_owned();
			picked = access;
			let refusal = if name.is_empty() {
				"\"Rename As\" field is empty"
			} else if !nspire_doc::sym::free_name(&name) {
				INVALID_NAME
			} else if !nspire_doc::sym::same_name(&name, &p.name) && taken(&name) {
				"Renamed as name already in use."
			} else {
				break;
			};
			super::dialogs::ask(win, "Input Error", refusal, &["OK"], 0).await;
		}
		let name = name.as_str();
		// The store under the new name checks the text first, as Ctrl+B does.
		if taken(&p.name) && !self.check(false) {
			return;
		}
		let program = |edit| Edit::Program { pane: self.pane, edit };
		let mut edits = vec![
			program(ProgramEdit::Rename(name.to_owned())),
			program(ProgramEdit::SetAccess(access_of(picked))),
		];
		if taken(&p.name) {
			edits.push(program(ProgramEdit::Store));
			if !nspire_doc::sym::same_name(name, &p.name) {
				edits.push(Edit::DeleteVariable {
					problem,
					name: p.name.clone(),
				});
			}
		}
		if tab.transaction("Rename", edits, None, false) {
			super::progactions::renamed(&tab, problem, &p.name, name);
		}
	}
}

/// TI's colours on lines `from..=to` of a program: control and I/O words blue, operators red, strings green, comments
/// grey, the user's names italic. A dark theme gets lighter shades of the same colours.
pub(super) fn colour(view: &gtk::TextView, from: i32, to: i32) {
	let b = &view.buffer();
	let table = b.tag_table();
	let fg = view.color();
	let dark = fg.red() + fg.green() + fg.blue() > 1.5;
	let shade = |light, dark_shade| if dark { dark_shade } else { light };
	for (name, colour) in [
		("word", shade("#0000fe", "#7aa2ff")),
		("operator", shade("#ff0001", "#ff6b6b")),
		("string", shade("#008000", "#6fcf6f")),
		("comment", shade("#808080", "#9a9a9a")),
	] {
		let tag = table.lookup(name).unwrap_or_else(|| {
			let t = gtk::TextTag::new(Some(name));
			table.add(&t);
			t
		});
		tag.set_foreground(Some(colour));
	}
	if table.lookup("name").is_none() {
		table.add(
			&gtk::TextTag::builder()
				.name("name")
				.style(gtk::pango::Style::Italic)
				.build(),
		);
	}
	for line in from..=to.min(b.line_count() - 1) {
		let Some(start) = b.iter_at_line(line) else { break };
		let mut end = start;
		if !end.ends_line() {
			end.forward_to_line_end();
		}
		b.remove_all_tags(&start, &end);
		let chars: Vec<char> = b.text(&start, &end, false).chars().collect();
		let mut i = 0;
		while i < chars.len() {
			let c = chars[i];
			let (len, tag) = if c == '©' {
				(chars.len() - i, Some("comment"))
			} else if c == '"' {
				let close = chars[i + 1..].iter().position(|&c| c == '"');
				(close.map_or(chars.len() - i, |p| p + 2), Some("string"))
			} else if c.is_alphabetic() || c == '_' {
				let n = chars[i..]
					.iter()
					.take_while(|c| c.is_alphanumeric() || **c == '_')
					.count();
				let word = chars[i..i + n].iter().collect::<String>().to_lowercase();
				let tag = if BLUE_WORDS.contains(word.as_str()) {
					Some("word")
				} else {
					(!BUILT_IN.contains(&word)).then_some("name")
				};
				(n, tag)
			} else if "=<>≠≤≥→+-−*·/".contains(c) || (c == ':' && chars.get(i + 1) == Some(&'=')) {
				(1, Some("operator"))
			} else {
				(1, None)
			};
			let at = |o: usize| b.iter_at_line_offset(line, o as i32);
			if let (Some(tag), Some(s), Some(e)) = (tag, at(i), at(i + len)) {
				b.apply_tag_by_name(tag, &s, &e);
			}
			i += len;
		}
	}
}

/// TI's Check Syntax for what the editor holds.
pub(super) fn check_syntax(p: &Program) -> Result<(), nspire_basic::Error> {
	match p.body.as_slice() {
		[line] if p.expression => nspire_basic::check(p.kind, &[format!("Return {line}")]),
		body => nspire_basic::check(p.kind, body),
	}
}

/// The header above the editor: `*` while the editor holds changes not stored, TI's `(Locked)`, and the name.
fn header_text(p: &Program, locked: bool) -> String {
	let mark = if locked { "(Locked) " } else { "" };
	format!("{}{mark}{}", if p.dirty { "*" } else { "" }, p.name)
}
