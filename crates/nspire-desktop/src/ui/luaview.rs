//! A Lua page running its script (editor-design 7.9.1): `on.paint` draws on a white page, timers, keys and the mouse
//! reach the script's `on.*` handlers, and TI's error page takes the page's place when the script fails. The script
//! runs in a confined `nspire-lua-host` on a thread of its own (`crate::lua`), so nothing here waits for it; the page
//! going away stops it.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_cas::{Cas, Definition};
use nspire_doc::apps::{LuaEdit, LuaScript};
use nspire_doc::sym::{Variable, same_name, valid_name};
use nspire_doc::{Document, Edit, PageSize, PaneId};
use nspire_math::format::CalculationMode;

use super::editor::{DocTab, WeakTab};
use super::luaeditor::Editors;
use crate::cas::CasWorker;
use crate::lua::{Out, Script, Size, Worker};
use crate::model::doc as model;

/// The app's pixels of one of TI's: a page is laid out at the 150 % look (see `zoom`).
pub(super) const UNIT: f64 = 1.5;
/// How long Save waits for a script's `on.save`.
const SAVE_WAIT: Duration = Duration::from_millis(500);
/// How long one `math.eval` may take on the engine.
const EVAL_WAIT: Duration = Duration::from_secs(10);
/// Bytes of all variables of a problem once a script stores into it.
const MAX_VARIABLES: usize = 4 << 20;
/// Characters of the clipboard a script gets, and puts there.
const MAX_CLIP: usize = 1 << 16;

mod imp {
	use std::cell::{Cell, RefCell};

	use gtk::subclass::prelude::*;
	use gtk::{gdk, glib, graphene, prelude::*};

	/// The page's picture: the last frame at the top left on white.
	#[derive(Default)]
	pub struct Screen {
		pub frame: RefCell<Option<gdk::MemoryTexture>>,
		/// The frame's size in this widget's pixels.
		pub size: Cell<(f32, f32)>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for Screen {
		const NAME: &'static str = "NspireLuaScreen";
		type Type = super::Screen;
		type ParentType = gtk::DrawingArea;
	}

	impl ObjectImpl for Screen {}

	impl WidgetImpl for Screen {
		fn snapshot(&self, snapshot: &gtk::Snapshot) {
			let w = self.obj();
			let page = graphene::Rect::new(0.0, 0.0, w.width() as f32, w.height() as f32);
			snapshot.append_color(&gdk::RGBA::WHITE, &page);
			if let Some(t) = self.frame.borrow().as_ref() {
				let (width, height) = self.size.get();
				snapshot.append_texture(t, &graphene::Rect::new(0.0, 0.0, width, height));
			}
		}
	}

	impl DrawingAreaImpl for Screen {}
}

glib::wrapper! {
	/// The picture of a Lua page.
	pub struct Screen(ObjectSubclass<imp::Screen>)
		@extends gtk::DrawingArea, gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// One entry of a `toolpalette`.
enum Tool {
	Box(String),
	Line,
	/// An item and whether it is enabled.
	Item(String, bool),
}

struct State {
	host: PathBuf,
	/// What the page held when the script started.
	script: LuaScript,
	tab: WeakTab,
	pane: Cell<PaneId>,
	/// Runs once the page has a size, until the script fails.
	worker: RefCell<Option<Worker>>,
	/// Serves what the script asks; ends with the worker, which may wait for an answer.
	serving: RefCell<Option<glib::JoinHandle<()>>>,
	started: Cell<bool>,
	screen: glib::WeakRef<Screen>,
	error: glib::WeakRef<gtk::Label>,
	/// Its `D2Editor`s.
	editors: OnceCell<Rc<Editors>>,
	/// The Handheld preview, whose page is TI's 318 × 212.
	handheld: bool,
	tools: RefCell<Vec<Tool>>,
	/// `toolpalette.enableCut`, `enableCopy` and `enablePaste`.
	clipping: Cell<[bool; 3]>,
	/// The variables of `var.monitor` as the script knows them, and what they were before.
	monitored: RefCell<Vec<Monitored>>,
	/// Who waits for `on.save`.
	saving: RefCell<Option<async_channel::Sender<String>>>,
	/// Debug ▸ Suspend Script.
	suspended: Cell<bool>,
	/// The script stands at a breakpoint until the Script Editor answers.
	stopped: RefCell<Option<async_channel::Sender<Vec<String>>>>,
	failed: Cell<bool>,
}

/// What a script does, as the Script Editor's status bar says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
	/// It runs.
	Running,
	/// Suspended.
	Paused,
	/// It stands at a line.
	Stepping,
	/// An error stopped it.
	Error,
}

/// What the Script Editor hears of its script.
pub enum Note<'a> {
	/// `print`, line by line, or an error's text.
	Print(&'a str),
	/// It stands at a line.
	Stopped {
		line: usize,
		callers: &'a str,
		/// Name, type and value of each; `None` for a script that started with breakpoints disabled.
		locals: Option<&'a [String]>,
		/// Name, type and value of each.
		globals: &'a [String],
	},
	/// Its [`Status`] changed.
	Status,
}

struct Monitored {
	name: String,
	now: Option<Variable>,
	before: Option<Variable>,
}

impl State {
	/// Stops the script, whatever it waits for.
	fn stop(&self) {
		self.stopped.take();
		self.worker.take();
		if let Some(s) = self.serving.take() {
			s.abort();
		}
	}
}

impl Drop for State {
	fn drop(&mut self) {
		self.stop();
	}
}

impl State {
	/// The page in TI's pixels, and the device pixels of one.
	fn size(&self, screen: &Screen) -> Size {
		let magnified = screen
			.root()
			.and_then(|r| screen.compute_transform(&r))
			.map_or(1.0, |m| f64::from(m.value(0, 0)));
		let (w, h) = (f64::from(screen.width()) / UNIT, f64::from(screen.height()) / UNIT);
		// The frame around a page takes one pixel of ours on each side, one of TI's there, and TI keeps three more
		// rows at the bottom.
		let (w, h) = if self.handheld { (w - 0.67, h - 3.67) } else { (w, h) };
		Size {
			width: w.max(1.0).round() as u32,
			height: h.max(1.0).round() as u32,
			scale: (UNIT * magnified * f64::from(screen.scale_factor())).clamp(0.25, 16.0),
		}
	}

	/// Starts the script with the page's first size, or tells it the new one.
	fn resized(self: &Rc<Self>) {
		let Some(screen) = self.screen.upgrade() else { return };
		let size = self.size(&screen);
		if self.started.replace(true) {
			if let Some(w) = self.worker.borrow().as_ref() {
				w.resize(size);
			}
			return;
		}
		let images = self.tab.upgrade().map(|t| images(&t, &self.script)).unwrap_or_default();
		let script = Script {
			source: self.script.source.clone(),
			api: self.script.default_api().into(),
			handheld: self.handheld,
			state: self.script.state.clone().unwrap_or_default(),
			images,
			breakpoints: super::scripteditor::breakpoints(&self.tab, self.pane.get()),
		};
		let worker = Worker::spawn(self.host.clone(), script, size);
		if screen.has_focus() {
			worker.event("getFocus", Vec::new());
		}
		let out = worker.out.clone();
		*self.worker.borrow_mut() = Some(worker);
		let (weak, tab) = (Rc::downgrade(self), self.tab.clone());
		let serve = async move {
			let mut spent = Duration::ZERO;
			while let Ok(o) = out.recv().await {
				let t = Instant::now();
				let Some(st) = weak.upgrade() else { return };
				match o {
					Out::Ask(q, reply) if q.first().is_some_and(|n| n == "pause") => st.stand(&q, reply),
					Out::Ask(q, reply) => {
						let pane = st.pane.get();
						drop(st);
						let _ = reply.try_send(answer(&tab, pane, &q).await);
						// The CAS works in a process of its own.
						if !q.first().is_some_and(|n| n.starts_with("eval")) {
							share(&mut spent, t).await;
						}
						continue;
					}
					Out::Frame(f, size) => st.show(f, size),
					Out::Calls(calls) => {
						let printed: Vec<&str> = (calls.iter().filter(|c| c[0] == "print"))
							.map(|c| c[1].as_str())
							.collect();
						if !printed.is_empty() {
							st.tell(&Note::Print(&printed.join("\n")));
						}
						drop(st);
						for c in &calls {
							let t = Instant::now();
							let Some(st) = weak.upgrade() else { return };
							st.call(&c.iter().map(String::as_str).collect::<Vec<_>>());
							spent += st.editors.get().map_or(Duration::ZERO, |e| e.owed());
							drop(st);
							share(&mut spent, t).await;
						}
						continue;
					}
					Out::Failed(m) => return st.fail(&m),
				}
				drop(st);
				share(&mut spent, t).await;
			}
		};
		*self.serving.borrow_mut() =
			Some(glib::MainContext::default().spawn_local_with_priority(glib::Priority::DEFAULT_IDLE, serve));
	}

	/// The script stands at a line.
	fn stand(&self, q: &[String], reply: async_channel::Sender<Vec<String>>) {
		let [_, line, callers, count, rest @ ..] = q else {
			return;
		};
		let locals = count
			.parse::<usize>()
			.ok()
			.and_then(|n| rest.split_at_checked(n.saturating_mul(3)));
		let (locals, globals) = locals.map_or((None, rest), |(l, g)| (Some(l), g));
		*self.stopped.borrow_mut() = Some(reply);
		self.rest();
		self.tell(&Note::Stopped {
			line: line.parse().unwrap_or(0),
			callers,
			locals,
			globals,
		});
		self.tell(&Note::Status);
	}

	fn tell(&self, note: &Note) {
		super::scripteditor::tell(&self.tab, self.pane.get(), note);
	}

	/// A script that is hidden, suspended or at a line gets no events.
	fn rest(&self) {
		let hidden = self.screen.upgrade().is_none_or(|s| !s.is_mapped());
		if let Some(w) = self.worker.borrow().as_ref() {
			w.pause(hidden || self.suspended.get() || self.stopped.borrow().is_some());
		}
	}

	/// Does what the script asked, without an answer.
	fn call(&self, c: &[&str]) {
		match c {
			["cursor", name] => {
				if let Some(s) = self.screen.upgrade() {
					s.set_cursor_from_name(Some(cursor(name)));
				}
			}
			["clip", text] => {
				let ours = in_use(&self.tab, self.pane.get());
				if let Some(s) = self.screen.upgrade().filter(|_| ours) {
					s.clipboard().set_text(&text.chars().take(MAX_CLIP).collect::<String>());
				}
			}
			["changed"] => {
				if let Some(t) = self.tab.upgrade() {
					t.touch();
				}
			}
			// The keyboard goes from an editor to the page, never away from the rest of the window.
			["focus", "1"] => {
				self.editors(|e| {
					e.focus_out();
					if let Some(s) = self.screen.upgrade().filter(|_| e.have_focus()) {
						s.grab_focus();
					}
				});
			}
			["ed", id, what, args @ ..] => self.editors(|e| e.call(id, what, args)),
			["menu", items @ ..] => {
				*self.tools.borrow_mut() = items
					.iter()
					.map(|i| match i.split_at_checked(1) {
						Some(("b", name)) => Tool::Box(short(name, 50)),
						Some(("i", name)) => Tool::Item(short(name, 50), true),
						_ => Tool::Line,
					})
					.collect();
				self.tools_changed();
			}
			["menuitem", n, on] => {
				let n: usize = n.parse().unwrap_or(0);
				let changed = {
					let mut tools = self.tools.borrow_mut();
					let item = tools.iter_mut().filter_map(|t| match t {
						Tool::Item(_, enabled) => Some(enabled),
						_ => None,
					});
					let was = item
						.skip(n.saturating_sub(1))
						.map(|e| std::mem::replace(e, *on == "1"))
						.next();
					was.is_some_and(|w| w != (*on == "1"))
				};
				if changed {
					self.tools_changed();
				}
			}
			["edit", what, on] => {
				let mut c = self.clipping.get();
				if let Some(i) = ["cut", "copy", "paste"].iter().position(|w| w == what) {
					c[i] = *on == "1";
				}
				self.clipping.set(c);
			}
			["monitor", name, on] => {
				let now = self.tab.upgrade().and_then(|t| variable(&t, self.pane.get(), name));
				let mut m = self.monitored.borrow_mut();
				m.retain(|v| !same_name(&v.name, name));
				if *on == "1" && m.len() < 200 {
					m.push(Monitored {
						name: (*name).to_owned(),
						now,
						before: None,
					});
				}
			}
			["veto", _, names @ ..] => self.veto(names),
			["state", text] => {
				if let Some(s) = self.saving.take() {
					let _ = s.try_send((*text).to_owned());
				}
			}
			_ => {}
		}
	}

	fn editors(&self, f: impl FnOnce(&Rc<Editors>)) {
		if let Some(e) = self.editors.get() {
			f(e);
		}
	}

	fn tools_changed(&self) {
		if let Some(t) = self.tab.upgrade().filter(|t| t.active_pane() == self.pane.get())
			&& let Some(w) = t.window()
		{
			w.document_edited(&t, false);
		}
	}

	/// `on.varChange` refused new values: the old ones come back.
	fn veto(&self, names: &[&str]) {
		let Some(tab) = self.tab.upgrade() else { return };
		let pane = self.pane.get();
		let names: HashSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
		let old = |m: &Monitored| m.before.clone().filter(|_| names.contains(&m.name.to_lowercase()));
		let edits = (self.monitored.borrow().iter())
			.filter_map(old)
			.map(|variable| Edit::SetVariable {
				problem: pane.problem,
				variable,
			})
			.collect();
		tab.script_step(edits, pane);
	}

	/// Tells the script which of the variables it monitors changed, unless it changed them itself.
	fn variables_changed(&self, own: bool) {
		let Some(tab) = self.tab.upgrade().filter(|_| !self.monitored.borrow().is_empty()) else {
			return;
		};
		let mut all = HashMap::new();
		for v in (tab.doc.borrow().problem(self.pane.get().problem)).map_or_else(|_| Vec::new(), |p| p.variables()) {
			all.entry(v.name.to_lowercase()).or_insert(v);
		}
		let mut names = Vec::new();
		for m in self.monitored.borrow_mut().iter_mut() {
			let now = all.remove(&m.name.to_lowercase());
			if now != m.now {
				m.before = std::mem::replace(&mut m.now, now);
				names.push(m.name.clone());
			}
		}
		if !own && !names.is_empty() {
			self.handler("varChange", names);
		}
	}

	fn show(&self, frame: gdk::MemoryTexture, size: Size) {
		use gtk::subclass::prelude::ObjectSubclassIsExt;
		let Some(screen) = self.screen.upgrade() else { return };
		let ours = |v: u32| (f64::from(v) * UNIT) as f32;
		screen.imp().size.set((ours(size.width), ours(size.height)));
		*screen.imp().frame.borrow_mut() = Some(frame);
		screen.queue_draw();
	}

	/// Stops the script and puts TI's error page in place of the page **[TI]**.
	fn fail(&self, message: &str) {
		let message = &short(message, 1000);
		self.stop();
		self.failed.set(true);
		self.tell(&Note::Print(message));
		self.tell(&Note::Status);
		self.tools.borrow_mut().clear();
		self.tools_changed();
		let page = format!("{}.{}", self.pane.get().problem + 1, self.pane.get().page + 1);
		self.editors(|e| e.clear());
		if let Some(p) = self.screen.upgrade().and_then(|s| s.parent()) {
			p.set_visible(false);
		}
		if let Some(l) = self.error.upgrade() {
			l.set_text(&error_page(&page, message, self.script.lines_before()));
			l.set_visible(true);
		}
	}

	fn handler(&self, name: &'static str, args: Vec<String>) {
		if let Some(w) = self.worker.borrow().as_ref() {
			w.event(name, args);
		}
	}

	fn mouse(&self, name: &'static str, x: f64, y: f64) {
		let at = |v: f64| (v / UNIT).floor().to_string();
		self.handler(name, vec![at(x), at(y)]);
	}
}

/// Below input and drawing, and for a quarter of the main loop's time at most, whatever a script sends: waits after 4 ms
/// of work, the last of it since `t`.
async fn share(spent: &mut Duration, t: Instant) {
	*spent += t.elapsed();
	if *spent > Duration::from_millis(4) {
		glib::timeout_future_with_priority(glib::Priority::DEFAULT_IDLE, *spent * 3).await;
		*spent = Duration::ZERO;
	}
}

/// GTK's cursor for TI's.
fn cursor(ti: &str) -> &'static str {
	match ti {
		"animate" => "progress",
		"crosshair" | "pencil" => "crosshair",
		"diag resize" => "nwse-resize",
		"dilation" => "all-scroll",
		"drag grab" | "hand closed" => "grabbing",
		"excel plus" => "cell",
		"hand open" => "grab",
		"hand pointer" | "link select" => "pointer",
		"hide" => "none",
		"interrogation" => "help",
		"mod label" | "text" | "writing" => "text",
		"resize column" => "col-resize",
		"resize row" => "row-resize",
		"rotation" => "alias",
		"translation" => "move",
		"unavailable" => "not-allowed",
		"wait busy" => "wait",
		"zoom box" | "zoom in" => "zoom-in",
		"zoom out" => "zoom-out",
		_ => "default",
	}
}

fn variable(tab: &DocTab, pane: PaneId, name: &str) -> Option<Variable> {
	tab.doc.borrow().problem(pane.problem).ok()?.variable(name)
}

/// The images of `_R.IMG`: the attachments the page names.
fn images(tab: &DocTab, script: &LuaScript) -> Vec<(String, nspire_doc::image::Image)> {
	let doc = tab.doc.borrow();
	let image = |file: &str| nspire_doc::image::Image::from_bmp(&doc.file(file)?.data).ok();
	let named = |(name, file): &(String, String)| Some((name.clone(), image(file)?));
	script.resources.iter().filter_map(named).collect()
}

/// Whether TI linear text is a number, a string, or a list or matrix of them, which Lua has values for.
fn plain(text: &str) -> bool {
	text.starts_with(['"', '{', '[']) && text.contains('"')
		|| matches!(text, "true" | "false")
		|| text
			.chars()
			.all(|c| c.is_ascii_digit() || " .,-{}[]\u{2212}\u{F000}\u{1D07}E".contains(c))
}

/// Whether `pane` is the one the user works in: only its script reaches the clipboard, which may hold a secret.
fn in_use(tab: &WeakTab, pane: PaneId) -> bool {
	(tab.upgrade())
		.is_some_and(|t| t.active_pane() == pane && t.window().is_some_and(|w| w.current_tab().as_ref() == Some(&t)))
}

/// Answers what a script asked (`nspire_lua::protocol`); only values pass.
async fn answer(weak: &WeakTab, pane: PaneId, q: &[String]) -> Vec<String> {
	let Some(tab) = weak.upgrade() else { return Vec::new() };
	let q: Vec<&str> = q.iter().map(String::as_str).collect();
	match q[..] {
		["clip"] if !in_use(weak, pane) => vec![String::new()],
		["clip"] => {
			let Some(w) = tab.window() else { return Vec::new() };
			let text = w.win.clipboard().read_text_future().await;
			let text = text.ok().flatten().unwrap_or_default();
			vec![text.chars().take(MAX_CLIP).collect()]
		}
		["list"] => {
			let doc = tab.doc.borrow();
			let all = doc.problem(pane.problem).map(|p| p.variables()).unwrap_or_default();
			all.into_iter().filter(|v| !v.is_hidden()).map(|v| v.name).collect()
		}
		["recall", name] => match variable(&tab, pane, name) {
			// TI gives a number for 1/3 and √(2).
			Some(v) if v.params.is_none() && !plain(&v.value) => {
				match evaluate(&tab, pane, v.name.clone(), false, None).await {
					Some(Ok(text)) => vec![text],
					_ => vec![v.value],
				}
			}
			v => v.map(|v| v.value).into_iter().collect(),
		},
		["recallstr", name] => variable(&tab, pane, name).map(|v| v.value).into_iter().collect(),
		["store", name, value] => {
			let stored = store(&tab, pane, name, value).await;
			vec![if stored { "ok" } else { "refused" }.into()]
		}
		["settings"] => {
			let s = tab.doc.borrow().display_settings();
			(1..=8).filter_map(|m| s.mode(m)).map(|v| v.to_string()).collect()
		}
		[how @ ("eval" | "evalstr"), text, ref modes @ ..] => {
			let modes = modes.iter().map(|m| m.parse().unwrap_or(0)).collect();
			match evaluate(&tab, pane, text.to_owned(), how == "evalstr", Some(modes)).await {
				Some(Ok(text)) => vec!["value".into(), text],
				Some(Err(code)) => vec!["error".into(), code.to_string()],
				None => vec!["error".into()],
			}
		}
		_ => Vec::new(),
	}
}

/// `math.eval` (approximate, in full) or `math.evalStr` (`shown`: as the document displays it) under the settings
/// `modes`; TI's error number when it fails.
async fn evaluate(
	tab: &DocTab,
	pane: PaneId,
	text: String,
	shown: bool,
	modes: Option<Vec<u8>>,
) -> Option<Result<String, u16>> {
	let mut settings = tab.doc.borrow().display_settings();
	for (mode, v) in (1..).zip(modes.unwrap_or_default()) {
		settings.set_mode(mode, v);
	}
	if !shown {
		settings.calculation = CalculationMode::Approximate;
	}
	let cas = tab.cas(pane.problem);
	let waiting = Waiting {
		cas: cas.clone(),
		runs: Arc::default(),
		gone: Arc::default(),
	};
	let (runs, gone) = (waiting.runs.clone(), waiting.gone.clone());
	// A program's dialogs have no place here: with nobody to show them, it stops.
	let (dialogs, _) = async_channel::unbounded();
	let mut io = super::program::ProgramIo::new(dialogs, &cas, gone.clone(), None);
	let call = cas.call(move |c| {
		runs.store(true, Ordering::SeqCst);
		let out = (!gone.load(Ordering::SeqCst)).then(|| {
			let before = c.variables();
			// TI: Syntax
			let r = nspire_math::parse(&text)
				.map_err(|_| 910)
				.and_then(|n| nspire_basic::run_entry(c, &n, &settings, &mut io).map_err(|e| e.error.code()));
			(r, before, c.variables())
		});
		runs.store(false, Ordering::SeqCst);
		out
	});
	let mut call = std::pin::pin!(call);
	let mut ran = Duration::ZERO;
	let (result, before, after) = loop {
		const TURN: Duration = Duration::from_millis(500);
		match glib::future_with_timeout(TURN, call.as_mut()).await {
			Ok(out) => break out??,
			Err(_) if ran >= EVAL_WAIT => return None,
			// Not the engine's start, nor what runs there before this.
			Err(_) if waiting.runs.load(Ordering::SeqCst) => ran += TURN,
			Err(_) => {}
		}
	};
	drop(waiting);
	if before != after && !tab.is_read_only() {
		let vars = tab
			.doc
			.borrow()
			.problem(pane.problem)
			.map(|p| p.variables())
			.unwrap_or_default();
		let edits = model::variable_edits(pane.problem, &vars, &before, &after);
		tab.script_step(edits, pane);
		tab.follow_cas(pane.problem, &cas);
	}
	Some(result.map(|o| nspire_math::to_linear(if shown { &o.display } else { &o.full })))
}

/// Breaks a script's evaluation that nobody waits for any more: the whole problem uses the engine.
struct Waiting {
	cas: CasWorker,
	runs: Arc<AtomicBool>,
	gone: Arc<AtomicBool>,
}

impl Drop for Waiting {
	fn drop(&mut self) {
		self.gone.store(true, Ordering::SeqCst);
		if self.runs.load(Ordering::SeqCst) {
			self.cas.interrupt();
		}
	}
}

/// `var.store`: whether the document took the value.
async fn store(tab: &DocTab, pane: PaneId, name: &str, value: &str) -> bool {
	let bad = |c: char| c.is_control() && c != '\n' && c != '\t' || matches!(c, '\u{FFFE}' | '\u{FFFF}');
	if tab.is_read_only() || !valid_name(name) || value.contains(bad) {
		return false;
	}
	let Ok(node) = nspire_math::parse(value) else {
		return false;
	};
	let old = variable(tab, pane, name);
	if old.as_ref().is_some_and(Variable::is_locked) {
		return false;
	}
	let def = Definition::Value(node);
	let new = model::variable_of(name, &def, old.as_ref());
	if old.as_ref() == Some(&new) {
		return true;
	}
	let held: usize = {
		let doc = tab.doc.borrow();
		let all = doc.problem(pane.problem).map(|p| p.variables()).unwrap_or_default();
		all.iter().map(|v| v.name.len() + v.value.len() + 100).sum()
	};
	held + value.len() < MAX_VARIABLES && store_variable(tab, pane, new) && {
		// The engine that runs already keeps up with the document.
		let name = name.to_lowercase();
		if let Some(cas) = tab.running_cas(pane.problem) {
			let settings = tab.doc.borrow().display_settings();
			cas.call(move |c| c.define(&name, def, &settings)).await;
		}
		true
	}
}

fn store_variable(tab: &DocTab, pane: PaneId, variable: Variable) -> bool {
	let edit = Edit::SetVariable {
		problem: pane.problem,
		variable,
	};
	tab.script_step(vec![edit], pane)
}

/// What a script puts in a label, which takes no NUL and stops the window when it lays out megabytes.
fn short(text: &str, max: usize) -> String {
	text.chars().filter(|c| *c != '\0').take(max).collect()
}

/// TI's text for a script error on page `page`: `Line N:` and Lua's message, or TI's memory notice.
pub fn error_page(page: &str, message: &str, before: u32) -> String {
	if message == "not enough memory" {
		return "Insufficient Memory\n\nThis application was stopped because of insufficient available memory.".into();
	}
	let detail = message
		.strip_prefix("script:")
		.and_then(|m| m.split_once(": "))
		.and_then(|(line, m)| Some((line.parse::<u32>().ok()?, m)))
		.map_or_else(
			|| message.to_owned(),
			|(line, m)| format!("Line {}:\n{m}", line.saturating_add(before)),
		);
	format!(
		"Error\n\nPage {page} has encountered an error.\nPlease contact the author with the following information.\n\n{detail}"
	)
}

/// A page that runs a script.
#[derive(Clone)]
pub struct LuaView {
	pub root: gtk::Widget,
	/// `None` without the host program.
	state: Option<Rc<State>>,
}

impl LuaView {
	/// Whether the script has drawn its page or failed.
	pub fn drawn(&self) -> bool {
		use gtk::subclass::prelude::ObjectSubclassIsExt;
		let Some(state) = &self.state else { return true };
		let failed = state.started.get() && state.worker.borrow().is_none();
		failed || state.screen.upgrade().is_none_or(|s| s.imp().frame.borrow().is_some())
	}

	/// The page for `script` on `pane`.
	pub fn new(tab: &DocTab, script: &LuaScript, pane: PaneId) -> LuaView {
		let Some(host) = nspire_lua::locate_host() else {
			let l = gtk::Label::new(Some(
				"This page runs a Lua script, which needs nspire-lua-host. It comes with Nspire Desktop but was not \
				 found. Install the app again, or see docs/install.md to build it.",
			));
			l.set_wrap(true);
			return LuaView {
				root: l.upcast(),
				state: None,
			};
		};
		let screen = glib::Object::new::<Screen>();
		screen.set_hexpand(true);
		screen.set_vexpand(true);
		screen.set_focusable(true);
		screen.update_property(&[gtk::accessible::Property::Label("Lua page")]);
		let error = gtk::Label::new(None);
		error.set_xalign(0.0);
		error.set_yalign(0.0);
		error.set_wrap(true);
		error.set_selectable(true);
		error.set_visible(false);
		error.set_vexpand(true);
		error.add_css_class("lua-error");
		let over = gtk::Overlay::builder()
			.child(&screen)
			.overflow(gtk::Overflow::Hidden)
			.build();
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.append(&over);
		root.append(&error);
		let st = Rc::new(State {
			host,
			script: script.clone(),
			tab: tab.downgrade(),
			pane: Cell::new(pane),
			worker: RefCell::default(),
			serving: RefCell::default(),
			started: Cell::default(),
			screen: screen.downgrade(),
			error: error.downgrade(),
			editors: OnceCell::new(),
			handheld: tab.preview() == PageSize::Handheld,
			tools: RefCell::default(),
			clipping: Cell::default(),
			monitored: RefCell::default(),
			saving: RefCell::default(),
			suspended: Cell::default(),
			stopped: RefCell::default(),
			failed: Cell::default(),
		});
		let weak = Rc::downgrade(&st);
		screen.connect_resize(move |_, _, _| {
			if let Some(s) = weak.upgrade() {
				s.resized();
			}
		});
		// A page that does not show rests: no timer, no repaint, no varChange until it comes back.
		let weak = Rc::downgrade(&st);
		screen.connect_map(move |_| {
			let Some(s) = weak.upgrade() else { return };
			s.rest();
			s.handler("activate", Vec::new());
			s.variables_changed(false);
		});
		let weak = Rc::downgrade(&st);
		screen.connect_unmap(move |_| {
			let Some(s) = weak.upgrade() else { return };
			s.handler("deactivate", Vec::new());
			s.rest();
		});
		let weak = Rc::downgrade(&st);
		let send = move |name, args| {
			if let Some(s) = weak.upgrade() {
				s.handler(name, args);
			}
		};
		let _ = st.editors.set(Editors::new(&over, st.handheld, Box::new(send)));
		connect_input(&st, &screen, &over);
		LuaView {
			root: root.upcast(),
			state: Some(st),
		}
	}

	/// Whether this page runs `script` in the preview that shows now, so that it can go on where it was.
	pub fn runs(&self, tab: &DocTab, script: &LuaScript) -> bool {
		self.state.as_ref().is_some_and(|s| {
			let same = LuaScript {
				state: s.script.state.clone(),
				access: s.script.access,
				password: s.script.password.clone(),
				..script.clone()
			};
			s.script == same && s.handheld == (tab.preview() == PageSize::Handheld) && s.worker.borrow().is_some()
		})
	}

	/// Pages moved: goes on with its page, unless that is gone (`None`).
	pub fn follow(&self, doc: &Document) -> Option<PaneId> {
		let s = self.state.as_ref()?;
		let now = super::scripteditor::find_script(doc, s.script.guid.as_deref(), &s.script.source, s.pane.get())?;
		s.pane.set(now);
		Some(now)
	}

	/// What the script does now.
	pub fn status(&self) -> Status {
		match &self.state {
			Some(s) if s.stopped.borrow().is_some() => Status::Stepping,
			Some(s) if s.suspended.get() => Status::Paused,
			Some(s) if !s.failed.get() => Status::Running,
			_ => Status::Error,
		}
	}

	/// Debug ▸ Suspend Script and Resume Script.
	pub fn suspend(&self, on: bool) {
		if let Some(s) = &self.state {
			s.suspended.set(on);
			s.rest();
			s.tell(&Note::Status);
		}
	}

	/// Sets the breakpoints. A script that stands at a line goes on as `how` says (`run`, `into` or `over`), and
	/// gets them then.
	pub fn debug(&self, how: Option<&str>, mut lines: Vec<String>) {
		let Some(s) = &self.state else { return };
		if s.stopped.borrow().is_none() {
			if let Some(w) = s.worker.borrow().as_ref() {
				w.debug(lines);
			}
		} else if let Some(how) = how {
			lines.insert(0, how.to_owned());
			if let Some(reply) = s.stopped.take() {
				let _ = reply.try_send(lines);
			}
			s.rest();
			s.tell(&Note::Status);
		}
	}

	/// View ▸ Title in Document View: `title` stands over the page.
	pub fn show_title(&self, title: Option<String>) {
		let Some(root) = self.root.downcast_ref::<gtk::Box>() else {
			return;
		};
		let old = root.first_child().and_downcast::<gtk::Label>();
		match (title, old) {
			(Some(title), Some(label)) => label.set_text(&title),
			(Some(title), None) => root.prepend(&gtk::Label::new(Some(&title))),
			(None, Some(label)) => root.remove(&label),
			(None, None) => {}
		}
	}

	/// The keyboard goes to the script.
	pub fn focus(&self) {
		let Some(st) = &self.state else { return };
		if !st.editors.get().is_some_and(|e| e.focus_in())
			&& let Some(s) = st.screen.upgrade()
		{
			s.grab_focus();
		}
	}

	/// Undo, or Redo with `again`, in the text editor with the keyboard; `false` when it has nothing.
	pub fn step(&self, again: bool) -> bool {
		let editors = self.state.as_ref().and_then(|s| s.editors.get());
		editors.is_some_and(|e| e.step(again))
	}

	/// The document's variables changed; `own`: the script changed them.
	pub fn variables_changed(&self, own: bool) {
		if let Some(s) = &self.state {
			s.variables_changed(own);
		}
	}

	/// The script's `toolpalette` for Document Tools.
	pub fn tools_menu(&self) -> Option<gio::Menu> {
		let tools = self.state.as_ref()?.tools.borrow();
		if tools.is_empty() {
			return None;
		}
		let menu = gio::Menu::new();
		let (mut boxed, mut section) = (gio::Menu::new(), gio::Menu::new());
		let mut n = 0;
		for t in tools.iter() {
			match t {
				Tool::Box(name) => {
					boxed = gio::Menu::new();
					section = gio::Menu::new();
					boxed.append_section(None, &section);
					menu.append_submenu(Some(name), &boxed);
				}
				Tool::Line => {
					section = gio::Menu::new();
					boxed.append_section(None, &section);
				}
				Tool::Item(name, enabled) => {
					n += 1;
					let i = gio::MenuItem::new(Some(name), None);
					if *enabled {
						i.set_action_and_target_value(Some("win.lua-menu"), Some(&n.to_string().to_variant()));
					} else {
						i.set_action_and_target_value(Some("win.unavailable"), None);
					}
					section.append_item(&i);
				}
			}
		}
		Some(menu)
	}

	/// The user chose item `n` of that menu.
	pub fn choose(&self, n: &str) {
		if let Some(s) = &self.state {
			s.handler("menu", vec![n.to_owned()]);
		}
	}

	/// The document is about to be saved: stores what `on.save` gives now in it, or leaves the last one when the
	/// script does not answer in time.
	pub async fn save(&self) {
		let Some(s) = &self.state else { return };
		let (tx, rx) = async_channel::bounded(1);
		{
			let worker = s.worker.borrow();
			let Some(w) = worker.as_ref() else { return };
			*s.saving.borrow_mut() = Some(tx);
			w.event("save", Vec::new());
		}
		let Ok(Ok(state)) = glib::future_with_timeout(SAVE_WAIT, rx.recv()).await else {
			return;
		};
		if let Some(tab) = s.tab.upgrade().filter(|t| !t.is_read_only()) {
			tab.keep_state(Edit::Lua {
				pane: s.pane.get(),
				edit: LuaEdit::SetState(state),
			});
		}
	}

	/// The magnification changed: a sharp picture needs a new one.
	pub fn rescale(&self) {
		if let Some(st) = &self.state
			&& st.started.get()
		{
			st.resized();
		}
	}
}

fn connect_input(st: &Rc<State>, screen: &Screen, over: &gtk::Overlay) {
	let keys = gtk::EventControllerKey::new();
	let s = st.clone();
	let im = super::im::Im::new(screen, &keys, None);
	keys.connect_key_pressed(move |k, key, _, mods| {
		let typed = !mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK);
		if typed && im.takes(k) {
			return glib::Propagation::Stop;
		}
		let Some((name, args)) = key_event(key, mods, s.clipping.get()) else {
			return glib::Propagation::Proceed;
		};
		s.handler(name, args);
		glib::Propagation::Stop
	});
	screen.add_controller(keys);
	for (button, down, up) in [
		(gdk::BUTTON_PRIMARY, "mouseDown", "mouseUp"),
		(gdk::BUTTON_SECONDARY, "rightMouseDown", "rightMouseUp"),
	] {
		let click = gtk::GestureClick::builder().button(button).build();
		let s = st.clone();
		click.connect_pressed(move |g, _, x, y| {
			s.editors(|e| e.focus_out());
			if let Some(w) = g.widget() {
				w.grab_focus();
			}
			s.mouse(down, x, y);
		});
		let s = st.clone();
		click.connect_released(move |_, _, x, y| s.mouse(up, x, y));
		screen.add_controller(click);
	}
	let motion = gtk::EventControllerMotion::new();
	let (s, last) = (st.clone(), Cell::new((-1.0, -1.0)));
	motion.connect_motion(move |_, x, y| {
		let at = ((x / UNIT).floor(), (y / UNIT).floor());
		if last.replace(at) != at {
			s.mouse("mouseMove", x, y);
		}
	});
	screen.add_controller(motion);
	let focus = gtk::EventControllerFocus::new();
	let s = st.clone();
	focus.connect_enter(move |_| {
		s.handler("getFocus", Vec::new());
		s.editors(|e| _ = e.focus_in());
	});
	let s = st.clone();
	focus.connect_leave(move |_| s.handler("loseFocus", Vec::new()));
	over.add_controller(focus);
}

/// TI's event for a key; `None` leaves the key to the app. `clipping`: which of cut, copy and paste the script takes.
pub(super) fn key_event(
	key: gdk::Key,
	mods: gdk::ModifierType,
	clipping: [bool; 3],
) -> Option<(&'static str, Vec<String>)> {
	use gdk::Key;
	let event = |name| Some((name, Vec::new()));
	if mods.contains(gdk::ModifierType::ALT_MASK) {
		return None;
	}
	if mods.contains(gdk::ModifierType::CONTROL_MASK) {
		return match key {
			Key::x | Key::X if clipping[0] => event("cut"),
			Key::c | Key::C if clipping[1] => event("copy"),
			Key::v | Key::V if clipping[2] => event("paste"),
			Key::Delete | Key::KP_Delete => event("clearKey"),
			Key::Menu => event("contextMenu"),
			_ => None,
		};
	}
	let arrow = |d: &str| Some(("arrowKey", vec![d.to_owned()]));
	match key {
		// TI's software sends Enter for both; `returnKey` is a key of the handheld.
		Key::Return | Key::KP_Enter => event("enterKey"),
		Key::Escape => event("escapeKey"),
		Key::Tab | Key::KP_Tab => event("tabKey"),
		Key::ISO_Left_Tab => event("backtabKey"),
		Key::BackSpace => event("backspaceKey"),
		Key::Delete | Key::KP_Delete => event("deleteKey"),
		Key::Menu => event("contextMenu"),
		Key::F1 => event("help"),
		Key::Up | Key::KP_Up => arrow("up"),
		Key::Down | Key::KP_Down => arrow("down"),
		Key::Left | Key::KP_Left => arrow("left"),
		Key::Right | Key::KP_Right => arrow("right"),
		k => {
			let c = k.to_unicode().filter(|c| !c.is_control())?;
			Some(("charIn", vec![c.to_string()]))
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn keys_as_ti_names_them() {
		let none = gdk::ModifierType::empty();
		let ctrl = gdk::ModifierType::CONTROL_MASK;
		let name = |k, m, c| key_event(k, m, c).map(|(n, a)| format!("{n} {}", a.join(" ")));
		assert_eq!(name(gdk::Key::Return, none, [false; 3]).as_deref(), Some("enterKey "));
		assert_eq!(name(gdk::Key::a, none, [false; 3]).as_deref(), Some("charIn a"));
		assert_eq!(name(gdk::Key::Up, none, [false; 3]).as_deref(), Some("arrowKey up"));
		assert_eq!(name(gdk::Key::Delete, ctrl, [false; 3]).as_deref(), Some("clearKey "));
		// Ctrl+C stays the app's until the script takes it; Ctrl+S always is.
		assert_eq!(name(gdk::Key::c, ctrl, [false; 3]), None);
		assert_eq!(name(gdk::Key::c, ctrl, [false, true, false]).as_deref(), Some("copy "));
		assert_eq!(name(gdk::Key::s, ctrl, [true; 3]), None);
	}

	#[test]
	fn values_that_lua_has() {
		for text in [
			"1",
			"\u{2212}1.5\u{F000}\u{2212}3",
			"{1,2.}",
			"[[1,2][3,4]]",
			"{\"a\",1}",
			"\"x+1\"",
			"true",
		] {
			assert!(plain(text), "{text}");
		}
		for text in ["1/3", "\u{221a}(2)", "{a,1}", "\u{3c0}", "x+1"] {
			assert!(!plain(text), "{text}");
		}
	}

	#[test]
	fn error_page_as_ti_shows_it() {
		let head = "Error\n\nPage 2.3 has encountered an error.\nPlease contact the author with the following information.\n\n";
		assert_eq!(
			error_page("2.3", "script:4: attempt to index local 't' (a nil value)", 1),
			format!("{head}Line 5:\nattempt to index local 't' (a nil value)")
		);
		assert_eq!(
			error_page("2.3", "the script ran too long", 1),
			format!("{head}the script ran too long")
		);
		assert!(error_page("1.1", "not enough memory", 0).starts_with("Insufficient Memory\n\n"));
		assert_eq!(short("a\0bcd", 3), "abc");
	}
}
