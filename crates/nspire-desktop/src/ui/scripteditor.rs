//! The Script Editor (TI 6.3, ui-reference 12.27): Insert ▸ Script Editor ▸ Insert Script names a new Lua page and
//! opens it here; Edit Script opens the active Lua page. Set Script stores the text in the document, which starts the
//! script anew. The panels below the text show what the script prints and, at a breakpoint, its callers and globals.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib, pango};
use nspire_doc::apps::{App, LuaEdit, LuaScript, MAX_TITLE, NewApp, ScriptAccess};
use nspire_doc::{Document, Edit, PageId, PaneId};

use images::Images;

use super::editor::{DocTab, WeakTab};
use super::gutter::Gutter;
use super::luaview::{LuaView, Note, Status};
use super::python::{colour, colour_tags};
use super::{dialogs, textsearch};
use crate::model::luasyntax;

mod imagelist;
mod images;
mod permissions;

/// TI's messages **[TI]** (`strings.properties`).
pub const TITLE_PROMPT: &str = "Enter title for this script.";
/// See [`TITLE_PROMPT`].
pub const TITLE_TOO_LONG: &str = "The script name must not exceed 32 characters.";
const API_PROMPT: &str =
	"Enter a Minimum API Level in the format:\n\n    [1-255].[0-255]\n\nAn empty value will default to 1.0.";
const API_FORMAT: &str = "The API Level must be provided in MAJOR.MINOR format.";
const API_HELP: &str = "https://education.ti.com/nspire/editorAPI";

/// Lines the Console keeps.
const MAX_CONSOLE: i32 = 5000;
const SIZE: (i32, i32) = (860, 640);

/// The editor's menu bar **[TI]** (`LuaIdeMenuBar`): label and action.
type Entry = (&'static str, &'static str);

const FILE: &[&[Entry]] = &[
	&[("Close", "close")],
	&[
		("Set Script", "set-script"),
		("Print...", "print"),
		("Focus Script", "focus-script"),
	],
	&[("Set Minimum API", "set-api"), ("Set Permissions", "set-access")],
	&[("Exit", "exit")],
];
const EDIT: &[&[Entry]] = &[
	&[("Undo", "undo"), ("Redo", "redo")],
	&[
		("Cut", "cut"),
		("Copy", "copy"),
		("Paste", "paste"),
		("Find", "find"),
		("Replace", "replace"),
	],
	&[("Goto Line", "goto")],
	&[("Set Script Title", "set-title")],
];
const DEBUG: &[&[Entry]] = &[
	&[("Suspend Script", "suspend"), ("Resume Script", "resume")],
	&[
		("Enable Breakpoints", "enable-breakpoints"),
		("Disable Breakpoints", "disable-breakpoints"),
	],
	&[("Step Into", "step-into"), ("Step Over", "step-over")],
];
const ZOOM: &[&[Entry]] = &[&[
	("Zoom In", "zoom-in"),
	("Zoom Out", "zoom-out"),
	("Restore Zoom to Defaults", "zoom-default"),
]];
const HELP: &[&[Entry]] = &[&[("TI-Nspire\u{2122} Script Editor API", "api-help")]];

/// The panels, in TI's order, and the action that shows or hides each.
const PANELS: [(&str, &str); 5] = [
	("Console", "console"),
	("Globals", "globals"),
	("Callstack", "callstack"),
	("Locals", "locals"),
	("Resources", "resources"),
];

/// Locals at a stop of a script that started with breakpoints disabled.
const NO_LOCALS: &str = "Choose Set Script with breakpoints enabled to see local variables.";

/// TI's toolbar: icon, label, action **[TI]** (`LuaActions`).
const TOOLBAR: &[(&str, &str, &str)] = &[
	("media-playback-pause-symbolic", "Suspend\nScript", "suspend"),
	("media-playback-start-symbolic", "Resume\nScript", "resume"),
	("document-save-symbolic", "Set\nScript", "set-script"),
	("nspire-focus-symbolic", "Focus\nScript", "focus-script"),
	("go-down-symbolic", "Step\nInto", "step-into"),
	("go-next-symbolic", "Step\nOver", "step-over"),
	("media-record-symbolic", "Enable\nBreakpoints", "enable-breakpoints"),
	(
		"nspire-breakpoint-off-symbolic",
		"Disable\nBreakpoints",
		"disable-breakpoints",
	),
];

/// TI's shortcuts **[TI]**.
const KEYS: &[(&str, &str)] = &[
	("<Control>w", "close"),
	("<Control>s", "set-script"),
	("<Control>p", "print"),
	("<Control>z", "undo"),
	("<Control>y", "redo"),
	("<Control>f", "find"),
	("<Control>r", "replace"),
	("<Control>g", "goto"),
	("<Alt>s", "suspend"),
	("<Alt>r", "resume"),
	("<Control>d", "enable-breakpoints"),
	("<Control><Shift>d", "disable-breakpoints"),
	("<Control>i", "step-into"),
	("<Control>o", "step-over"),
	("<Control>KP_Add|<Control>plus|<Control>equal", "zoom-in"),
	("<Control>KP_Subtract|<Control>minus", "zoom-out"),
	("<Control>0", "zoom-default"),
];

fn add_sections(menu: &gio::Menu, sections: &[&[Entry]]) {
	for entries in sections {
		let m = gio::Menu::new();
		for (label, action) in *entries {
			m.append(Some(label), Some(&format!("script.{action}")));
		}
		menu.append_section(None, &m);
	}
}

fn menubar() -> gio::Menu {
	let of = |sections| {
		let m = gio::Menu::new();
		add_sections(&m, sections);
		m
	};
	let view = of(&[&[("Restore Editor to Defaults", "defaults")]]);
	let zoom = gio::Menu::new();
	zoom.append_submenu(Some("Zoom"), &of(ZOOM));
	view.append_section(None, &zoom);
	add_sections(
		&view,
		&[
			&[("Title in Document View", "title-shown")],
			&[("Toolbar Text Labels", "labels")],
		],
	);
	let tools = of(&[&[("Show Tools Panel", "tools")], &PANELS]);
	let section = gio::Menu::new();
	section.append_submenu(Some("Tools"), &tools);
	view.append_section(None, &section);
	let bar = gio::Menu::new();
	for (label, menu) in [
		("_File", of(FILE)),
		("_Edit", of(EDIT)),
		("_Debug", of(DEBUG)),
		("_View", view),
		("_Help", of(HELP)),
	] {
		bar.append_submenu(Some(label), &menu);
	}
	bar
}

/// The View menu's settings, the same for every editor and kept between runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
	/// Size of the text in points.
	points: i32,
	/// Toolbar Text Labels.
	labels: bool,
	/// Show Tools Panel.
	tools: bool,
	/// Each of [`PANELS`].
	panels: [bool; 5],
}

impl Look {
	const DEFAULT: Look = Look {
		points: 10,
		labels: true,
		tools: true,
		panels: [true; 5],
	};

	fn from_list(list: &[i32]) -> Look {
		let [points, labels, tools, panels @ ..] = list else {
			return Look::DEFAULT;
		};
		Look {
			points: (*points).clamp(6, 40),
			labels: *labels != 0,
			tools: *tools != 0,
			panels: std::array::from_fn(|i| panels.get(i).is_none_or(|p| *p != 0)),
		}
	}

	fn list(&self) -> Vec<i32> {
		let flags = [self.labels, self.tools].into_iter().chain(self.panels);
		std::iter::once(self.points).chain(flags.map(i32::from)).collect()
	}
}

/// An open Script Editor window.
#[derive(Clone)]
pub struct ScriptEditor(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The window.
	pub win: gtk::Window,
	/// The script text.
	pub view: gtk::TextView,
	/// The panels' texts, by [`PANELS`]: Console, Globals, Callstack, Locals.
	pub panels: [gtk::TextView; 4],
	/// The panel Resources.
	pub images: Images,
	/// The line numbers and breakpoints.
	gutter: OnceCell<Gutter>,
	/// The panels' tabs.
	pub book: gtk::Notebook,
	split: gtk::Paned,
	/// `Running`, `Paused`, `Debugging`, `Stepping` or `Error`.
	pub status: gtk::Label,
	caret: gtk::Label,
	insert: gtk::Label,
	labels: Vec<gtk::Label>,
	actions: gio::SimpleActionGroup,
	title: RefCell<String>,
	/// The text the document holds.
	saved: RefCell<String>,
	tab: WeakTab,
	/// Where the page was last seen; pages inserted, deleted or moved since shift it.
	pane: Cell<PaneId>,
	/// The page's `sc:guid`; pages without one are found by the text the document holds.
	guid: Option<String>,
	/// Debug ▸ Enable Breakpoints.
	debug: Cell<bool>,
	last_search: RefCell<textsearch::Search>,
	colouring: RefCell<Option<glib::SourceId>>,
}

/// Script text compared as the document stores it.
fn stored_form(s: &str) -> String {
	s.replace("\r\n", "\n").replace('\r', "\n")
}

/// The page of a script: the same GUID, or without one the same stored text, at the last place first. `None` when it is
/// gone or two pages match.
pub(super) fn find_script(doc: &Document, guid: Option<&str>, source: &str, last: PaneId) -> Option<PaneId> {
	let source = stored_form(source);
	let ours = |p: nspire_doc::PaneRef| match p.app() {
		Ok(App::Lua(s)) => match guid {
			Some(g) => s.guid.as_deref() == Some(g),
			None => s.guid.is_none() && stored_form(&s.source) == source,
		},
		_ => false,
	};
	if doc.pane(last).is_ok_and(ours) {
		return Some(last);
	}
	let mut found = Vec::new();
	for problem in doc.problems() {
		for page in problem.pages() {
			found.extend(page.panes().filter(|p| ours(*p)).map(|p| p.id()));
		}
	}
	let [one] = found[..] else { return None };
	Some(one)
}

impl std::ops::Deref for ScriptEditor {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

impl ScriptEditor {
	/// The text in the editor.
	pub fn text(&self) -> String {
		let b = self.view.buffer();
		b.text(&b.start_iter(), &b.end_iter(), false).to_string()
	}

	/// Whether the editor holds text the document does not have.
	pub fn dirty(&self) -> bool {
		*self.saved.borrow() != self.text()
	}

	fn retitle(&self) {
		let mark = if self.dirty() { "*" } else { "" };
		self.win
			.set_title(Some(&format!("Script Editor - {}{mark}", self.title.borrow())));
	}

	/// The editor's page now, or `None` when it is gone.
	fn locate(&self, tab: &DocTab) -> Option<PaneId> {
		let now = find_script(
			&tab.doc.borrow(),
			self.guid.as_deref(),
			&self.saved.borrow(),
			self.pane.get(),
		)?;
		self.pane.set(now);
		Some(now)
	}

	/// The page for an edit, or a message when it is gone.
	fn target(&self, tab: &DocTab) -> Option<PaneId> {
		let pane = self.locate(tab);
		if pane.is_none() {
			let win = self.win.clone();
			glib::spawn_future_local(async move {
				dialogs::error(&win, "The page of this script is no longer in the document.").await
			});
		}
		pane
	}

	/// The running page of this script.
	fn script(&self) -> Option<LuaView> {
		let tab = self.tab.upgrade()?;
		tab.script_on(self.locate(&tab)?)
	}

	/// File ▸ Set Script: stores the text in the page.
	pub fn set_script(&self) -> bool {
		let Some(tab) = self.tab.upgrade() else { return false };
		let Some(pane) = self.target(&tab) else { return false };
		let text = self.text();
		self.set_stop(None);
		let old = tab.script_on(pane);
		let ok = tab.apply(Edit::Lua {
			pane,
			edit: LuaEdit::SetSource(text.clone()),
		});
		if ok {
			*self.saved.borrow_mut() = text;
			// The same text too starts anew.
			if let (Some(old), Some(now)) = (old, tab.script_on(pane))
				&& old.root == now.root
			{
				tab.restart_script(pane);
			}
			self.retitle();
			self.show_title();
			self.refresh();
		}
		ok
	}

	/// Edit ▸ Set Script Title.
	pub async fn set_title(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let current = self.title.borrow().clone();
		let Some(title) = ask_title(&self.win, &current).await else {
			return;
		};
		let Some(pane) = self.target(&tab) else { return };
		if tab.apply(Edit::Lua {
			pane,
			edit: LuaEdit::SetTitle(title.clone()),
		}) {
			*self.title.borrow_mut() = title;
			self.retitle();
			self.show_title();
		}
	}

	/// File ▸ Set Minimum API.
	pub async fn set_minimum_api(&self) {
		let level = |e: &ScriptEditor| {
			let tab = e.tab.upgrade()?;
			let pane = e.target(&tab)?;
			let app = tab.doc.borrow().pane(pane).and_then(|p| p.app());
			let Ok(App::Lua(s)) = app else { return None };
			Some((tab, pane, s.minimum_api))
		};
		let Some((_, _, now)) = level(self) else { return };
		let (major, minor) = now.unwrap_or((1, 0));
		let mut text = format!("{major}.{minor}");
		let new = loop {
			let Some(t) = prompt(&self.win, "Set Minimum API Level", API_PROMPT, &text).await else {
				return;
			};
			text = t.trim().to_owned();
			if text.is_empty() {
				break None;
			}
			if let Some(level) = api_level(&text) {
				break Some(level);
			}
			dialogs::error(&self.win, API_FORMAT).await;
		};
		let Some((tab, pane, now)) = level(self) else { return };
		if now != new {
			tab.apply(Edit::Lua {
				pane,
				edit: LuaEdit::SetMinimumApi(new),
			});
		}
	}

	/// File ▸ Print...: the text as it is, without colours; with `pdf`, into that file. Gives the number of pages.
	pub fn print(&self, pdf: Option<std::path::PathBuf>) -> i32 {
		let op = gtk::PrintOperation::new();
		super::print::preview_as_pdf(&op, self.win.upcast_ref(), super::print::in_viewer);
		op.set_job_name(&self.title.borrow());
		let text = self.text();
		let pages: Rc<RefCell<Vec<Vec<pango::LayoutLine>>>> = Rc::default();
		// Its lines are good only as long as the layout.
		let kept = Rc::new(RefCell::new(None));
		let (p, held, count) = (pages.clone(), kept.clone(), Rc::new(Cell::new(0)));
		let n = count.clone();
		op.connect_begin_print(move |op, ctx| {
			let layout = ctx.create_pango_layout();
			layout.set_font_description(Some(&pango::FontDescription::from_string("monospace 9")));
			layout.set_width((ctx.width() * f64::from(pango::SCALE)) as i32);
			layout.set_wrap(pango::WrapMode::WordChar);
			layout.set_text(&text);
			let lines = layout.lines_readonly();
			let height = f64::from(layout.pixel_size().1) / lines.len().max(1) as f64;
			let on_page = ((ctx.height() / height.max(1.0)) as usize).max(1);
			*p.borrow_mut() = lines.chunks(on_page).map(<[_]>::to_vec).collect();
			n.set(i32::try_from(p.borrow().len()).unwrap_or(i32::MAX));
			op.set_n_pages(n.get());
			*held.borrow_mut() = Some(layout);
		});
		op.connect_draw_page(move |_, ctx, page| {
			let (_layout, pages) = (kept.borrow(), pages.borrow());
			let Some(lines) = usize::try_from(page).ok().and_then(|p| pages.get(p)) else {
				return;
			};
			let cr = ctx.cairo_context();
			let mut y = 0.0;
			for l in lines {
				let (_, logical) = l.pixel_extents();
				cr.move_to(0.0, y - f64::from(logical.y()));
				pangocairo::functions::show_layout_line(&cr, l);
				y += f64::from(logical.height());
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
		if let Err(e) = op.run(action, Some(&self.win)) {
			dialogs::show_error(&self.win, format!("The script could not be printed: {e}"));
		}
		count.get()
	}

	/// File ▸ Close: asks to set the script first when it changed, as TI does. `false` when it stays open.
	pub async fn close(&self) -> bool {
		if self.dirty() {
			let message = format!(
				"You have unsaved content in {}. Do you want to save before this script is closed?",
				self.title.borrow()
			);
			match dialogs::ask(&self.win, "Save Script", &message, &["Yes", "No", "Cancel"], 0).await {
				Some(0) => {
					if !self.set_script() {
						return false;
					}
				}
				Some(1) => {}
				_ => return false,
			}
		}
		*self.saved.borrow_mut() = self.text();
		self.win.close();
		self.hold_session();
		true
	}

	fn hold_session(&self) {
		if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
			w.hold_session();
		}
	}

	/// The lines to stop at, as the script counts them.
	fn breakpoints(&self) -> Vec<String> {
		match self.gutter.get() {
			Some(g) if self.debug.get() => g.breakpoints().iter().map(|l| (l + 1).to_string()).collect(),
			_ => Vec::new(),
		}
	}

	/// Debug ▸ Enable and Disable Breakpoints.
	pub fn enable_breakpoints(&self, on: bool) {
		self.debug.set(on);
		if let Some(s) = self.script() {
			s.debug((!on).then_some("run"), self.breakpoints());
		}
		self.refresh();
	}

	/// Sets or removes the breakpoint of `line`, from 1.
	pub fn toggle_breakpoint(&self, line: i32) {
		if let Some(g) = self.gutter.get() {
			g.toggle(line - 1);
		}
		self.breakpoints_changed();
	}

	fn breakpoints_changed(&self) {
		if let Some(s) = self.script().filter(|_| self.debug.get()) {
			s.debug(None, self.breakpoints());
		}
	}

	/// Debug ▸ Suspend Script.
	pub fn suspend(&self) {
		if let Some(s) = self.script() {
			s.suspend(true);
		}
	}

	/// Debug ▸ Resume Script, Step Into and Step Over: `run`, `into` or `over` from the line where the script stands.
	pub fn go(&self, how: &str) {
		if let Some(s) = self.script() {
			s.suspend(false);
			s.debug(Some(how), self.breakpoints());
		}
	}

	/// The script says something.
	fn hear(&self, note: &Note) {
		match note {
			Note::Print(text) => {
				follow_end(&self.panels[0]);
				let b = self.panels[0].buffer();
				b.insert(&mut b.end_iter(), &format!("{}\n", text.replace('\0', "")));
				let over = b.line_count() - MAX_CONSOLE;
				if over > 0
					&& let Some(mut end) = b.iter_at_line(over)
				{
					b.delete(&mut b.start_iter(), &mut end);
				}
			}
			Note::Stopped {
				line,
				callers,
				locals,
				globals,
			} => {
				let line = i32::try_from(*line).unwrap_or(1) - 1;
				self.set_stop(Some(line));
				let text = |variables: &[String]| {
					let line = |[name, kind, value]: &[String; 3]| {
						let value = if value.is_empty() { kind } else { value };
						format!("{name}\t{}", value.replace(['\n', '\0'], " "))
					};
					let all: Vec<String> = variables.as_chunks().0.iter().map(line).collect();
					all.join("\n")
				};
				self.panels[1].buffer().set_text(&text(globals));
				self.panels[2].buffer().set_text(callers);
				self.panels[3]
					.buffer()
					.set_text(&locals.map_or_else(|| NO_LOCALS.into(), text));
			}
			Note::Status => self.refresh(),
		}
	}

	/// Marks and shows the line where the script stands, from 0, or that it runs.
	fn set_stop(&self, line: Option<i32>) {
		let b = self.view.buffer();
		b.remove_tag_by_name("stop", &b.start_iter(), &b.end_iter());
		if let Some(g) = self.gutter.get() {
			g.set_stop(line);
		}
		match line.and_then(|l| b.iter_at_line(l)) {
			Some(at) => {
				let mut end = at;
				end.forward_line();
				b.apply_tag_by_name("stop", &at, &end);
				textsearch::show_line(&self.view, at.line());
			}
			None => {
				for p in &self.panels[1..4] {
					p.buffer().set_text("");
				}
			}
		}
	}

	/// The status bar and which items are grey.
	fn refresh(&self) {
		let status = self.script().map(|s| s.status());
		if status != Some(Status::Stepping) {
			self.set_stop(None);
		}
		let debug = self.debug.get();
		self.status.set_text(match status {
			Some(Status::Error) => "Error",
			Some(Status::Paused) => "Paused",
			Some(Status::Stepping) => "Stepping",
			Some(Status::Running) if debug => "Debugging",
			Some(Status::Running) => "Running",
			None => "",
		});
		let b = self.view.buffer();
		let (text, editable) = (b.char_count() > 0, self.view.is_editable());
		let images = self.images.selected().len();
		for (name, on) in [
			("suspend", status == Some(Status::Running)),
			("resume", matches!(status, Some(Status::Paused | Status::Stepping))),
			("enable-breakpoints", !debug),
			("disable-breakpoints", debug),
			("step-into", status == Some(Status::Stepping)),
			("step-over", status == Some(Status::Stepping)),
			("set-script", editable),
			("set-api", editable),
			("set-access", editable),
			("set-title", editable),
			("cut", editable && b.has_selection()),
			("copy", b.has_selection()),
			("paste", editable),
			("undo", editable && b.can_undo()),
			("redo", editable && b.can_redo()),
			("find", text),
			("replace", text && editable),
			("print", text),
			("goto", b.line_count() > 1),
			("image-add", editable),
			("image-rename", editable && images == 1),
			("image-copy-name", images == 1),
			("image-preview", images == 1),
			("image-remove", editable && images > 0),
		] {
			if let Some(a) = self.actions.lookup_action(name).and_downcast::<gio::SimpleAction>() {
				a.set_enabled(on);
			}
		}
	}

	fn caret_moved(&self) {
		let b = self.view.buffer();
		let at = b.iter_at_mark(&b.get_insert());
		self.caret
			.set_text(&format!("{} : {}", at.line() + 1, at.line_offset() + 1));
	}

	/// Colours what changed, a moment after the last key.
	fn text_changed(&self) {
		self.hold_session();
		self.retitle();
		self.refresh();
		let weak = Rc::downgrade(&self.0);
		let later = glib::timeout_add_local_once(Duration::from_millis(100), move || {
			if let Some(e) = weak.upgrade() {
				e.colouring.take();
				colour(&e.view, luasyntax::tokens);
			}
		});
		if let Some(old) = self.colouring.replace(Some(later)) {
			old.remove();
		}
	}

	fn look(&self) -> Look {
		self.tab
			.upgrade()
			.and_then(|t| t.window())
			.map_or(Look::DEFAULT, |w| Look::from_list(&w.config.borrow().script_editor()))
	}

	/// Changes the View settings, in every open editor.
	fn set_look(&self, change: impl FnOnce(&mut Look)) {
		let mut look = self.look();
		change(&mut look);
		if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
			w.config.borrow_mut().set_script_editor(&look.list());
		}
		for e in open_editors() {
			e.show_look(look);
		}
	}

	fn show_look(&self, look: Look) {
		text_size(look.points);
		for l in &self.labels {
			l.set_visible(look.labels);
		}
		for (i, shown) in look.panels.into_iter().enumerate() {
			if let Some(p) = u32::try_from(i).ok().and_then(|i| self.book.nth_page(Some(i))) {
				p.set_visible(shown);
			}
			self.set_state(PANELS[i].1, shown);
		}
		self.book
			.set_visible(look.tools && look.panels.iter().any(|shown| *shown));
		self.set_state("tools", look.tools);
		self.set_state("labels", look.labels);
	}

	fn set_state(&self, action: &str, on: bool) {
		self.actions.change_action_state(action, &on.to_variant());
	}

	/// View ▸ Title in Document View.
	fn show_title(&self) {
		let on = self
			.actions
			.action_state("title-shown")
			.and_then(|s| s.get::<bool>())
			.unwrap_or(false);
		if let Some(s) = self.script() {
			s.show_title(on.then(|| self.title.borrow().clone()));
		}
	}

	/// The window closes: the script runs on without breakpoints.
	fn closed(&self) {
		if let Some(t) = self.colouring.take() {
			t.remove();
		}
		self.debug.set(false);
		self.go("run");
	}
}

/// `2.7` as TI's dialog takes it.
fn api_level(text: &str) -> Option<(u8, u8)> {
	let (major, minor) = text.split_once('.')?;
	let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
	let level = (major.parse().ok()?, minor.parse().ok()?);
	(digits(major) && digits(minor) && !major.starts_with('0')).then_some(level)
}

/// The size of the text in every editor.
fn text_size(points: i32) {
	thread_local! {
		static CSS: OnceCell<gtk::CssProvider> = const { OnceCell::new() };
	}
	CSS.with(|css| {
		let css = css.get_or_init(|| {
			let css = gtk::CssProvider::new();
			if let Some(display) = gtk::gdk::Display::default() {
				gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
			}
			css
		});
		css.load_from_string(&format!(".script-text {{ font-size: {points}pt; }}"));
	});
}

thread_local! {
	/// The open editors.
	static OPEN: RefCell<Vec<std::rc::Weak<Inner>>> = const { RefCell::new(Vec::new()) };
}

fn open_editors() -> Vec<ScriptEditor> {
	OPEN.with_borrow_mut(|v| {
		v.retain(|e| e.strong_count() > 0);
		v.iter().filter_map(std::rc::Weak::upgrade).map(ScriptEditor).collect()
	})
}

/// The open Script Editors of `tab`.
fn editors(tab: &DocTab) -> Vec<ScriptEditor> {
	let of = |e: &ScriptEditor| e.tab.upgrade().is_some_and(|t| &t == tab);
	open_editors().into_iter().filter(of).collect()
}

/// Whether a Script Editor of `tab` holds text the document does not have.
pub fn dirty(tab: &DocTab) -> bool {
	editors(tab).iter().any(ScriptEditor::dirty)
}

fn editor_of(tab: &WeakTab, pane: PaneId) -> Option<ScriptEditor> {
	let tab = tab.upgrade()?;
	editors(&tab).into_iter().find(|e| e.locate(&tab) == Some(pane))
}

/// The breakpoints of the script on `pane` for its start, when they are enabled.
pub(super) fn breakpoints(tab: &WeakTab, pane: PaneId) -> Option<Vec<String>> {
	let editor = editor_of(tab, pane).filter(|e| e.debug.get())?;
	Some(editor.breakpoints())
}

/// Tells the editor of the script on `pane` what it does; whether one is open.
pub(super) fn tell(tab: &WeakTab, pane: PaneId, note: &Note) -> bool {
	let editor = editor_of(tab, pane);
	if let Some(e) = &editor {
		e.hear(note);
	}
	editor.is_some()
}

/// Before `tab` is saved: each open editor sets its script, so that the file holds the text the user sees.
pub(super) fn set_scripts(tab: &DocTab) {
	for e in editors(tab) {
		if e.view.is_editable() && e.dirty() {
			e.set_script();
		}
	}
}

/// Before `tab` closes or the app quits: each Script Editor of the document asks about text not yet set, as its
/// Close does, and closes. `false` when the user cancelled.
pub async fn close_all(tab: &DocTab) -> bool {
	for e in editors(tab) {
		e.win.present();
		if !e.close().await {
			return false;
		}
	}
	true
}

/// The Script Title dialog: TI's prompt, an input line, OK and Cancel. `None` when cancelled.
async fn ask_title(parent: &gtk::Window, current: &str) -> Option<String> {
	loop {
		let title = prompt(parent, "Script Title", TITLE_PROMPT, current)
			.await?
			.trim()
			.to_owned();
		if !title.is_empty() && title.chars().count() <= MAX_TITLE {
			return Some(title);
		}
		dialogs::error(parent, TITLE_TOO_LONG).await;
	}
}

/// A text, an input line with `current`, OK and Cancel; `None` when cancelled.
pub(super) async fn prompt(parent: &gtk::Window, title: &str, text: &str, current: &str) -> Option<String> {
	let input = gtk::Entry::builder()
		.text(current)
		.activates_default(true)
		.width_chars(32)
		.build();
	super::notes::keep_xml_chars_in(&input);
	let label = gtk::Label::builder().label(text).xalign(0.0).build();
	input.update_relation(&[gtk::accessible::Relation::LabelledBy(&[label.upcast_ref()])]);
	textsearch::form(parent, title, &[], &[label.upcast(), input.clone().upcast()])
		.await
		.then(|| input.text().to_string())
}

fn toolbar() -> (gtk::Box, Vec<gtk::Label>) {
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
	let mut labels = Vec::new();
	for (icon, text, action) in TOOLBAR {
		let label = gtk::Label::builder()
			.label(*text)
			.justify(gtk::Justification::Center)
			.css_classes(["caption"])
			.build();
		let face = gtk::Box::new(gtk::Orientation::Vertical, 2);
		face.append(&gtk::Image::from_icon_name(icon));
		face.append(&label);
		let name = text.replace('\n', " ");
		let button = gtk::Button::builder()
			.child(&face)
			.tooltip_text(&name)
			.action_name(format!("script.{action}"))
			.css_classes(["flat"])
			.focus_on_click(false)
			.build();
		button.update_property(&[gtk::accessible::Property::Label(&name)]);
		bar.append(&button);
		labels.push(label);
	}
	(bar, labels)
}

fn text_view(name: &str, editable: bool) -> gtk::TextView {
	let v = gtk::TextView::builder()
		.monospace(true)
		.editable(editable)
		.wrap_mode(gtk::WrapMode::None)
		.left_margin(6)
		.top_margin(4)
		.build();
	v.add_css_class("script-text");
	v.update_property(&[gtk::accessible::Property::Label(name)]);
	v
}

fn script_of(tab: &DocTab, pane: PaneId) -> Option<LuaScript> {
	match tab.doc.borrow().pane(pane).and_then(|p| p.app()) {
		Ok(App::Lua(s)) => Some(s),
		_ => None,
	}
}

/// Opens the Script Editor on the Lua page `pane`, or shows the one that is open. A script with a password asks for it
/// first, and there is no editor yet.
pub fn open(tab: &DocTab, pane: PaneId) -> Option<ScriptEditor> {
	if let Some(e) = editor_of(&tab.downgrade(), pane) {
		e.win.present();
		return Some(e);
	}
	let script = script_of(tab, pane)?;
	match script.access {
		ScriptAccess::View | ScriptAccess::Run if script.password.is_some() => {
			glib::spawn_future_local(permissions::unlock(tab.clone(), pane));
			None
		}
		ScriptAccess::Run => {
			let message = "This script is protected. It runs, but it cannot be viewed or edited.";
			dialogs::show_error(tab.window()?.win.upcast_ref(), message.into());
			None
		}
		access => show(tab, pane, &script, access == ScriptAccess::All),
	}
}

/// Called before a line comes: keeps the end of `v` in sight if it is there now. GTK measures the lines a part at a
/// time, so the end moves for some frames.
fn follow_end(v: &gtk::TextView) {
	let at_end = |a: gtk::Adjustment| a.value() + a.page_size() >= a.upper() - 1.0;
	if v.has_css_class("follows") || !v.vadjustment().is_some_and(at_end) {
		return;
	}
	v.add_css_class("follows");
	let (last, still) = (Cell::new(f64::NAN), Cell::new(0));
	v.add_tick_callback(move |v, _| {
		let Some(a) = v.vadjustment() else {
			return glib::ControlFlow::Break;
		};
		let end = a.upper() - a.page_size();
		still.set(if last.replace(end) == end { still.get() + 1 } else { 0 });
		a.set_value(end);
		if still.get() < 5 {
			return glib::ControlFlow::Continue;
		}
		v.remove_css_class("follows");
		glib::ControlFlow::Break
	});
}

/// A new editor window; the author may change the script.
fn show(tab: &DocTab, pane: PaneId, script: &LuaScript, author: bool) -> Option<ScriptEditor> {
	let parent = tab.window()?;
	let view = text_view("Script", author);
	let buffer = view.buffer();
	buffer.set_enable_undo(false);
	buffer.set_text(&script.source);
	buffer.set_enable_undo(true);
	buffer.place_cursor(&buffer.start_iter());
	colour_tags(&view);
	buffer.tag_table().add(
		&gtk::TextTag::builder()
			.name("stop")
			.paragraph_background("#ffffd7")
			.foreground("#000000")
			.build(),
	);
	super::notes::keep_xml_chars(&buffer);
	let panels = std::array::from_fn(|i| text_view(PANELS[i].0, false));
	let images = Images::new();
	let book = gtk::Notebook::new();
	let scrolled = |v: &gtk::TextView| gtk::ScrolledWindow::builder().child(v).build().upcast();
	let pages = panels.iter().map(scrolled).chain([images.root.clone().upcast()]);
	for (page, (name, _)) in pages.zip(PANELS) {
		let page: gtk::Widget = page;
		book.append_page(&page, Some(&gtk::Label::new(Some(name))));
	}
	let mut tabs = pango::TabArray::new(1, true);
	tabs.set_tab(0, pango::TabAlign::Left, 200);
	panels[1].set_tabs(&tabs);
	panels[3].set_tabs(&tabs);
	let (bar, labels) = toolbar();
	let split = gtk::Paned::builder()
		.orientation(gtk::Orientation::Vertical)
		.start_child(&gtk::ScrolledWindow::builder().child(&view).vexpand(true).build())
		.end_child(&book)
		.shrink_start_child(false)
		// Cut at its end, the Console would hide its newest line.
		.shrink_end_child(false)
		.resize_end_child(false)
		.vexpand(true)
		.build();
	let foot = gtk::Box::new(gtk::Orientation::Horizontal, 18);
	foot.add_css_class("toolbar");
	let (status, caret, insert) = (
		gtk::Label::new(None),
		gtk::Label::new(None),
		gtk::Label::new(Some("INS")),
	);
	status.set_hexpand(true);
	status.set_xalign(0.0);
	for l in [&status, &caret, &insert] {
		foot.append(l);
	}
	let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
	body.append(&super::menubar::new(&menubar()));
	body.append(&bar);
	body.append(&split);
	body.append(&foot);
	let win = gtk::Window::builder()
		.transient_for(&parent.win)
		.default_width(SIZE.0)
		.default_height(SIZE.1)
		.child(&body)
		.build();
	let ed = ScriptEditor(Rc::new(Inner {
		win,
		view,
		panels,
		images,
		gutter: OnceCell::new(),
		book,
		split,
		status,
		caret,
		insert,
		labels,
		actions: gio::SimpleActionGroup::new(),
		title: RefCell::new(script.title.clone().unwrap_or_default()),
		saved: RefCell::new(script.source.clone()),
		tab: tab.downgrade(),
		pane: Cell::new(pane),
		guid: script.guid.clone(),
		debug: Cell::default(),
		last_search: RefCell::default(),
		colouring: RefCell::default(),
	}));
	connect(&ed);
	images::connect(&ed);
	OPEN.with_borrow_mut(|v| v.push(Rc::downgrade(&ed.0)));
	ed.show_look(ed.look());
	ed.split.set_position(SIZE.1 - 320);
	colour(&ed.view, luasyntax::tokens);
	ed.caret_moved();
	ed.retitle();
	ed.refresh();
	ed.win.present();
	ed.view.grab_focus();
	Some(ed)
}

type Act = fn(&ScriptEditor);

/// Each action and what it does.
const ACTIONS: &[(&str, Act)] = &[
	("close", |e| spawn(e, |e| async move { _ = e.close().await })),
	("exit", |_| {
		glib::spawn_future_local(async {
			for e in open_editors() {
				e.win.present();
				if !e.close().await {
					break;
				}
			}
		});
	}),
	("set-script", |e| _ = e.set_script()),
	("print", |e| _ = e.print(None)),
	("set-title", |e| spawn(e, |e| async move { e.set_title().await })),
	("set-api", |e| spawn(e, |e| async move { e.set_minimum_api().await })),
	("set-access", |e| spawn(e, |e| async move { e.set_permissions().await })),
	("focus-script", |e| {
		let Some(t) = e.tab.upgrade() else { return };
		let Some(pane) = e.target(&t) else { return };
		t.go_to(PageId {
			problem: pane.problem,
			page: pane.page,
		});
		if let Some(w) = t.window() {
			w.win.present();
		}
	}),
	("undo", |e| e.view.buffer().undo()),
	("redo", |e| e.view.buffer().redo()),
	("cut", |e| e.view.buffer().cut_clipboard(&e.view.clipboard(), true)),
	("copy", |e| e.view.buffer().copy_clipboard(&e.view.clipboard())),
	("paste", |e| {
		e.view.buffer().paste_clipboard(&e.view.clipboard(), None, true)
	}),
	("find", |e| {
		spawn(e, |e| async move {
			_ = textsearch::run(&e.win, &e.view, &e.last_search, false).await
		})
	}),
	("replace", |e| {
		spawn(e, |e| async move {
			_ = textsearch::run(&e.win, &e.view, &e.last_search, true).await
		})
	}),
	("goto", |e| {
		spawn(e, |e| async move { textsearch::go_to_line(&e.win, &e.view).await })
	}),
	("suspend", ScriptEditor::suspend),
	("resume", |e| e.go("run")),
	("step-into", |e| e.go("into")),
	("step-over", |e| e.go("over")),
	("enable-breakpoints", |e| e.enable_breakpoints(true)),
	("disable-breakpoints", |e| e.enable_breakpoints(false)),
	("defaults", |e| {
		e.set_look(|l| *l = Look::DEFAULT);
		e.win.set_default_size(SIZE.0, SIZE.1);
		e.split.set_position(SIZE.1 - 320);
	}),
	("zoom-in", |e| e.set_look(|l| l.points = (l.points + 2).min(40))),
	("zoom-out", |e| e.set_look(|l| l.points = (l.points - 2).max(6))),
	("zoom-default", |e| e.set_look(|l| l.points = Look::DEFAULT.points)),
	("api-help", |e| {
		gtk::UriLauncher::new(API_HELP).launch(Some(&e.win), None::<&gio::Cancellable>, |_| {});
	}),
];

type Change = fn(&mut Look);

/// Check items: the action and what a click changes.
const TOGGLES: &[(&str, Change)] = &[
	("labels", |l| l.labels = !l.labels),
	("tools", |l| l.tools = !l.tools),
	("console", |l| l.panels[0] = !l.panels[0]),
	("globals", |l| l.panels[1] = !l.panels[1]),
	("callstack", |l| l.panels[2] = !l.panels[2]),
	("locals", |l| l.panels[3] = !l.panels[3]),
	("resources", |l| l.panels[4] = !l.panels[4]),
];

fn spawn<F: Future<Output = ()> + 'static>(e: &ScriptEditor, f: impl FnOnce(ScriptEditor) -> F) {
	glib::spawn_future_local(f(e.clone()));
}

/// Calls `f` with the editor while it is open.
fn weakly(ed: &ScriptEditor, f: impl Fn(&ScriptEditor) + 'static) -> impl Fn() + 'static {
	let weak = Rc::downgrade(&ed.0);
	move || {
		if let Some(e) = weak.upgrade() {
			f(&ScriptEditor(e));
		}
	}
}

fn connect(ed: &ScriptEditor) {
	let toggled = weakly(ed, ScriptEditor::breakpoints_changed);
	let _ = ed.gutter.set(Gutter::attach(&ed.view, toggled));
	let add = |name: &str, state: Option<bool>, f: Box<dyn Fn()>| {
		let a = match state {
			Some(s) => gio::SimpleAction::new_stateful(name, None, &s.to_variant()),
			None => gio::SimpleAction::new(name, None),
		};
		a.connect_activate(move |_, _| f());
		ed.actions.add_action(&a);
	};
	for (name, act) in ACTIONS.iter().chain(images::ACTIONS) {
		add(name, None, Box::new(weakly(ed, act)));
	}
	for (name, change) in TOGGLES {
		add(name, Some(true), Box::new(weakly(ed, move |e| e.set_look(change))));
	}
	let title = weakly(ed, |e| {
		let on = e.actions.action_state("title-shown").and_then(|s| s.get::<bool>());
		e.set_state("title-shown", !on.unwrap_or(false));
		e.show_title();
	});
	add("title-shown", Some(false), Box::new(title));
	let off = gio::SimpleAction::new("off", None);
	off.set_enabled(false);
	ed.actions.add_action(&off);
	ed.win.insert_action_group("script", Some(&ed.actions));
	let keys = gtk::ShortcutController::new();
	keys.set_scope(gtk::ShortcutScope::Managed);
	for (accel, action) in KEYS {
		keys.add_shortcut(gtk::Shortcut::new(
			gtk::ShortcutTrigger::parse_string(accel),
			Some(gtk::NamedAction::new(&format!("script.{action}"))),
		));
	}
	ed.win.add_controller(keys);
	let changed = weakly(ed, ScriptEditor::text_changed);
	ed.view.buffer().connect_changed(move |_| changed());
	// An insertion moves the caret without a `mark-set`.
	let place = weakly(ed, ScriptEditor::caret_moved);
	ed.view.buffer().connect_cursor_position_notify(move |_| place());
	let moved = weakly(ed, ScriptEditor::refresh);
	ed.view.buffer().connect_mark_set(move |b, _, m| {
		if *m == b.get_insert() || *m == b.selection_bound() {
			moved();
		}
	});
	let mode = weakly(ed, |e| {
		e.insert.set_text(if e.view.overwrites() { "OVR" } else { "INS" })
	});
	ed.view.connect_overwrite_notify(move |_| mode());
	// The editor lives until its window closes. The close button asks too; a close after the question goes
	// through.
	let keep = RefCell::new(Some(ed.clone()));
	ed.win.connect_close_request(move |_| {
		let dirty = keep.borrow().as_ref().is_some_and(ScriptEditor::dirty);
		if dirty {
			let e = keep.borrow().clone();
			glib::spawn_future_local(async move {
				if let Some(e) = e {
					e.close().await;
				}
			});
			return glib::Propagation::Stop;
		}
		if let Some(e) = keep.borrow_mut().take() {
			e.closed();
		}
		glib::Propagation::Proceed
	});
}

/// Insert ▸ Script Editor ▸ Insert Script: asks for the title, adds an empty Lua page and opens it here.
pub async fn insert_script(tab: DocTab) -> Option<ScriptEditor> {
	let parent = tab.window()?.win.clone();
	let title = ask_title(parent.upcast_ref(), "").await?;
	tab.insert_app(NewApp::Lua { source: String::new() });
	let pane = PaneId {
		problem: tab.page().problem,
		page: tab.page().page,
		pane: tab.pane_count().checked_sub(1)?,
	};
	tab.apply(Edit::Lua {
		pane,
		edit: LuaEdit::SetTitle(title),
	});
	open(&tab, pane)
}

/// Insert ▸ Script Editor ▸ Edit Script: the active Lua page.
pub fn edit_script(tab: &DocTab) -> Option<ScriptEditor> {
	(tab.active_kind() == Some(nspire_doc::AppKind::Lua)).then(|| open(tab, tab.active_pane()))?
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn minimum_api_as_ti_takes_it() {
		assert_eq!(api_level("2.7"), Some((2, 7)));
		assert_eq!(api_level("255.255"), Some((255, 255)));
		for bad in ["", "2", "0.5", "256.0", "2.256", "2.", "+2.1", "2.3.1", "a.b", "02.1"] {
			assert_eq!(api_level(bad), None, "{bad}");
		}
	}

	#[test]
	fn view_settings_survive() {
		let look = Look {
			points: 14,
			labels: false,
			tools: true,
			panels: [true, false, true, false, true],
		};
		assert_eq!(Look::from_list(&look.list()), look);
		assert_eq!(Look::from_list(&[]), Look::DEFAULT);
		assert_eq!(Look::from_list(&[900, 1, 1]).points, 40);
	}
}
