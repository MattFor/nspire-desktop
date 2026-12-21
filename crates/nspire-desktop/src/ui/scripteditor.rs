//! The Script Editor (TI 6.3, ui-reference 12.27): Insert ▸ Script Editor ▸ Insert Script names a new Lua page
//! and opens it here; Edit Script opens the active Lua page. The window edits the script's text; File ▸ Set
//! Script stores it in the document. Running scripts is not built yet, so Debug and the tool panels are grey.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use nspire_doc::apps::{App, LuaEdit, MAX_TITLE, NewApp};
use nspire_doc::{Edit, PaneId};

use super::dialogs;
use super::editor::{DocTab, WeakTab};

/// TI's messages **[TI]** (`strings.properties`).
pub const TITLE_PROMPT: &str = "Enter title for this script.";
/// See [`TITLE_PROMPT`].
pub const TITLE_TOO_LONG: &str = "The script name must not exceed 32 characters.";

/// The editor's menu bar **[TI]** (`LuaIdeMenuBar`): label and action; `None` is shown insensitive.
type Entry = (&'static str, Option<&'static str>);

const FILE: &[Entry] = &[
	("Close", Some("close")),
	("Set Script", Some("set-script")),
	("Print", None),
	("Focus Script", Some("focus-script")),
	("Set Minimum API", None),
	("Set Permissions", None),
	("Exit", Some("close")),
];
const EDIT: &[Entry] = &[
	("Undo", Some("undo")),
	("Redo", Some("redo")),
	("Cut", Some("cut")),
	("Copy", Some("copy")),
	("Paste", Some("paste")),
	("Find", None),
	("Replace", None),
	("Goto Line", None),
	("Set Script Title", Some("set-title")),
];
const DEBUG: &[Entry] = &[
	("Suspend Script", None),
	("Resume Script", None),
	("Enable Breakpoints", None),
	("Disable Breakpoints", None),
	("Step Into", None),
	("Step Over", None),
];
const VIEW: &[Entry] = &[
	("Restore Editor to Defaults", None),
	("Title in Document View", None),
	("Toolbar Text Labels", None),
];
const ZOOM: &[Entry] = &[
	("Zoom In", None),
	("Zoom Out", None),
	("Restore Zoom to Defaults", None),
];
const TOOLS: &[Entry] = &[
	("Show Tools Panel", None),
	("Callstack", None),
	("Globals", None),
	("Console", None),
	("Locals", None),
	("Resources", None),
];
const HELP: &[Entry] = &[("TI-Nspire\u{2122} Script Editor API", None)];

/// TI's shortcuts **[TI]**.
const KEYS: &[(&str, &str)] = &[
	("<Control>w", "close"),
	("<Control>s", "set-script"),
	("<Control>z", "undo"),
	("<Control>y", "redo"),
];

fn section(entries: &[Entry]) -> gio::Menu {
	let m = gio::Menu::new();
	for (label, action) in entries {
		m.append(Some(label), Some(&format!("script.{}", action.unwrap_or("off"))));
	}
	m
}

fn menubar() -> gio::Menu {
	let bar = gio::Menu::new();
	bar.append_submenu(Some("File"), &section(FILE));
	bar.append_submenu(Some("Edit"), &section(EDIT));
	bar.append_submenu(Some("Debug"), &section(DEBUG));
	let view = section(VIEW);
	view.insert_submenu(1, Some("Zoom"), &section(ZOOM));
	view.append_submenu(Some("Tools"), &section(TOOLS));
	bar.append_submenu(Some("View"), &view);
	bar.append_submenu(Some("Help"), &section(HELP));
	bar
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
	title: RefCell<String>,
	/// The text the document holds.
	saved: RefCell<String>,
	tab: WeakTab,
	/// Where the page was last seen; pages inserted, deleted or moved since shift it.
	pane: Cell<PaneId>,
	/// The page's `sc:guid`; pages without one are found by the text the document holds.
	guid: Option<String>,
}

/// Script text compared as the document stores it.
fn stored_form(s: &str) -> String {
	s.replace("\r\n", "\n").replace('\r', "\n")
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
		self.win
			.set_title(Some(&format!("Script Editor - {}", self.title.borrow())));
	}

	/// The editor's page now: the same GUID, or without one the same stored text, at the last place first. `None`
	/// when it is gone or two pages match.
	fn locate(&self, tab: &DocTab) -> Option<PaneId> {
		let doc = tab.doc.borrow();
		let saved = stored_form(&self.saved.borrow());
		let ours = |p: nspire_doc::PaneRef| match p.app() {
			Ok(App::Lua(s)) => match &self.guid {
				Some(g) => s.guid.as_ref() == Some(g),
				None => s.guid.is_none() && stored_form(&s.source) == saved,
			},
			_ => false,
		};
		let last = self.pane.get();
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
		self.pane.set(one);
		Some(one)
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

	/// File ▸ Set Script: stores the text in the page.
	pub fn set_script(&self) -> bool {
		let Some(tab) = self.tab.upgrade() else { return false };
		let Some(pane) = self.target(&tab) else { return false };
		let text = self.text();
		let ok = tab.apply(Edit::Lua {
			pane,
			edit: LuaEdit::SetSource(text.clone()),
		});
		if ok {
			*self.saved.borrow_mut() = text;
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
		}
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
}

thread_local! {
	/// The open editors, for their question when the document closes.
	static OPEN: RefCell<Vec<std::rc::Weak<Inner>>> = const { RefCell::new(Vec::new()) };
}

/// The open Script Editors of `tab`.
fn editors(tab: &DocTab) -> Vec<ScriptEditor> {
	OPEN.with_borrow_mut(|v| {
		v.retain(|e| e.strong_count() > 0);
		let open = v.iter().filter_map(std::rc::Weak::upgrade).map(ScriptEditor);
		open.filter(|e| e.tab.upgrade().is_some_and(|t| &t == tab)).collect()
	})
}

/// Whether a Script Editor of `tab` holds text the document does not have.
pub fn dirty(tab: &DocTab) -> bool {
	editors(tab).iter().any(ScriptEditor::dirty)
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
		let title = title_dialog(parent, current).await?.trim().to_owned();
		if !title.is_empty() && title.chars().count() <= MAX_TITLE {
			return Some(title);
		}
		dialogs::error(parent, TITLE_TOO_LONG).await;
	}
}

async fn title_dialog(parent: &gtk::Window, current: &str) -> Option<String> {
	{
		let (tx, rx) = async_channel::bounded::<Option<String>>(1);
		let win = gtk::Window::builder()
			.title("Script Title")
			.transient_for(parent)
			.modal(true)
			.resizable(false)
			.build();
		let input = gtk::Entry::builder()
			.text(current)
			.activates_default(true)
			.width_chars(32)
			.build();
		super::notes::keep_xml_chars_in(&input);
		let ok = gtk::Button::with_label("OK");
		let cancel = gtk::Button::with_label("Cancel");
		let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		bar.set_halign(gtk::Align::End);
		bar.append(&ok);
		bar.append(&cancel);
		let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
		body.set_margin_top(12);
		body.set_margin_bottom(12);
		body.set_margin_start(12);
		body.set_margin_end(12);
		body.append(&gtk::Label::builder().label(TITLE_PROMPT).xalign(0.0).build());
		body.append(&input);
		body.append(&bar);
		win.set_child(Some(&body));
		win.set_default_widget(Some(&ok));
		let (t, i) = (tx.clone(), input.clone());
		ok.connect_clicked(move |b| {
			let _ = t.try_send(Some(i.text().to_string()));
			dialogs::close_window(b);
		});
		let t = tx.clone();
		cancel.connect_clicked(move |b| {
			let _ = t.try_send(None);
			dialogs::close_window(b);
		});
		win.connect_close_request(move |_| {
			let _ = tx.try_send(None);
			glib::Propagation::Proceed
		});
		dialogs::add_escape(&win);
		win.present();
		input.grab_focus();
		rx.recv().await.ok().flatten()
	}
}

/// Opens the Script Editor on the Lua page `pane`.
pub fn open(tab: &DocTab, pane: PaneId) -> Option<ScriptEditor> {
	let script = match tab.doc.borrow().pane(pane).and_then(|p| p.app()) {
		Ok(App::Lua(s)) => s,
		_ => return None,
	};
	let parent = tab.window()?;
	let view = gtk::TextView::builder()
		.monospace(true)
		.wrap_mode(gtk::WrapMode::None)
		.left_margin(6)
		.top_margin(4)
		.build();
	view.buffer().set_text(&script.source);
	view.buffer().set_enable_undo(true);
	view.update_property(&[gtk::accessible::Property::Label("Script")]);
	super::notes::keep_xml_chars(&view.buffer());
	let scroll = gtk::ScrolledWindow::builder().child(&view).vexpand(true).build();
	let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
	body.append(&gtk::PopoverMenuBar::from_model(Some(&menubar())));
	body.append(&scroll);
	let win = gtk::Window::builder()
		.transient_for(&parent.win)
		.default_width(720)
		.default_height(520)
		.child(&body)
		.build();
	let ed = ScriptEditor(Rc::new(Inner {
		win,
		view,
		title: RefCell::new(script.title.clone().unwrap_or_default()),
		saved: RefCell::new(script.source.clone()),
		tab: tab.downgrade(),
		pane: Cell::new(pane),
		guid: script.guid.clone(),
	}));
	ed.retitle();
	let weak = Rc::downgrade(&ed.0);
	ed.view.buffer().connect_changed(move |_| {
		if let Some(e) = weak.upgrade() {
			ScriptEditor(e).hold_session();
		}
	});
	let group = gio::SimpleActionGroup::new();
	let add = |name: &str, f: Box<dyn Fn(&ScriptEditor)>| {
		let a = gio::SimpleAction::new(name, None);
		let weak = Rc::downgrade(&ed.0);
		a.connect_activate(move |_, _| {
			if let Some(e) = weak.upgrade() {
				f(&ScriptEditor(e));
			}
		});
		group.add_action(&a);
	};
	add(
		"close",
		Box::new(|e| {
			let e = e.clone();
			glib::spawn_future_local(async move {
				e.close().await;
			});
		}),
	);
	add("set-script", Box::new(|e| _ = e.set_script()));
	add(
		"set-title",
		Box::new(|e| {
			let e = e.clone();
			glib::spawn_future_local(async move { e.set_title().await });
		}),
	);
	add(
		"focus-script",
		Box::new(|e| {
			if let Some(t) = e.tab.upgrade() {
				let Some(pane) = e.target(&t) else { return };
				t.go_to(nspire_doc::PageId {
					problem: pane.problem,
					page: pane.page,
				});
				if let Some(w) = t.window() {
					w.win.present();
				}
			}
		}),
	);
	add("undo", Box::new(|e| e.view.buffer().undo()));
	add("redo", Box::new(|e| e.view.buffer().redo()));
	add(
		"cut",
		Box::new(|e| e.view.buffer().cut_clipboard(&e.view.clipboard(), true)),
	);
	add(
		"copy",
		Box::new(|e| e.view.buffer().copy_clipboard(&e.view.clipboard())),
	);
	add(
		"paste",
		Box::new(|e| e.view.buffer().paste_clipboard(&e.view.clipboard(), None, true)),
	);
	let off = gio::SimpleAction::new("off", None);
	off.set_enabled(false);
	group.add_action(&off);
	ed.win.insert_action_group("script", Some(&group));
	let keys = gtk::ShortcutController::new();
	keys.set_scope(gtk::ShortcutScope::Managed);
	for (accel, action) in KEYS {
		keys.add_shortcut(gtk::Shortcut::new(
			gtk::ShortcutTrigger::parse_string(accel),
			Some(gtk::NamedAction::new(&format!("script.{action}"))),
		));
	}
	ed.win.add_controller(keys);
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
		drop(keep.borrow_mut().take());
		glib::Propagation::Proceed
	});
	OPEN.with_borrow_mut(|v| v.push(Rc::downgrade(&ed.0)));
	ed.win.present();
	ed.view.grab_focus();
	Some(ed)
}

/// Insert ▸ Script Editor ▸ Insert Script: asks for the title, adds an empty Lua page and opens it here.
pub async fn insert_script(tab: DocTab) -> Option<ScriptEditor> {
	if tab.is_read_only() {
		return None;
	}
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
