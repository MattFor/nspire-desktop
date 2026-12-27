//! Python: the editor page (modest syntax colours, Run with Ctrl+R) and the Shell page, driven by
//! `nspire-python`'s sandboxed MicroPython. Run starts a fresh interpreter, as TI's does; the transcript belongs
//! to the document and is not saved, as on TI. Programs are stored in the document when typing pauses.
//!
//! A program that draws (`ti_draw`, `ti_plotlib`, `ti_image`) replaces the Shell with the handheld's 318 x 212
//! drawing screen, which takes the keys and the pointer for `get_key` and `get_mouse`. When the program has ended,
//! the next key brings the Shell back, as on the handheld.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{cairo, gdk, gio, glib, graphene, pango};
use nspire_cas::Cas;
use nspire_doc::apps::{App, AppKind, NewApp, PythonEdit, PythonEditor};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Edit, PageId, PaneId};
use nspire_math::eval::{Value as TiValue, decimal_value};
use nspire_math::format::DisplaySettings;
use nspire_python::{
	Canvas, Config, DrawOp, Event, HostError, HostErrorKind, PenStyle, ProgramError, Request, SCREEN_HEIGHT,
	SCREEN_WIDTH, Session, Shape, Value,
};

use super::editor::{DocTab, WeakTab};
use super::window::Window;
use crate::model::doc::{self as model, Token};
use crate::model::errors::{self, Op};
use crate::model::transfer::{Item, Place};

/// Typing is stored after this pause, and by each command before it runs; not when the focus leaves (see `notes.rs`).
const FLUSH_DELAY: Duration = Duration::from_millis(600);

/// The New dialog's program types and the text a program of each type starts with (ui-reference 12.11).
const TEMPLATES: &[(&str, &str)] = &[
	("Blank Program", ""),
	(
		"Math Calculations",
		"# Math Calculations\n#================================\nfrom math import *\n#================================\n",
	),
	(
		"Random Simulations",
		"# Random Simulations\n#================================\nfrom math import *\nfrom random import *\n\
		 #================================\n",
	),
	(
		"Geometry Graphics",
		"# Geometry Graphics\n#================================\nfrom ti_draw import *\n#================================\n",
	),
	(
		"Image Processing",
		"# Image Processing\n#================================\nfrom ti_image import *\n\
		 from ti_draw import get_screen_dim\n#================================\n",
	),
	(
		"Plotting (x,\u{2009}y) & Text",
		"# Plotting (x,y) & Text\n#================================\nimport ti_plotlib as plt\n\
		 #================================\nplt.window(\u{E046},\u{E047},\u{E044},\u{E045})\nplt.grid(1,1,\"dotted\")\n\
		 plt.axes(\"on\")\n",
	),
	(
		"Data Sharing",
		"# Data Sharing\n#================================\nfrom ti_system import *\n#================================\n",
	),
	(
		"Hub Project",
		"# Hub Project\n#================================\nfrom ti_hub import *\nfrom math import *\n\
		 from time import sleep\nfrom ti_plotlib import text_at,cls\nfrom ti_system import get_key\n\
		 #================================\n",
	),
	(
		"Rover Coding",
		"# Rover Coding\n#================================\nimport ti_rover as rv\nfrom math import *\n\
		 import ti_plotlib as plt\nfrom ti_system import *\nfrom time import *\n#================================\n",
	),
];

/// The Python session of a document.
#[derive(Default)]
pub struct PythonState {
	session: RefCell<Option<Session>>,
	log: RefCell<String>,
	waiting: Cell<bool>,
	running: Cell<bool>,
	generation: Cell<u64>,
	canvas: RefCell<Canvas>,
	/// The drawing screen replaces the Shell.
	drawing: Cell<bool>,
	/// The program Run last ran, for Rerun Last Program.
	last: RefCell<Option<String>>,
	/// The caret of a Python editor whose page is drawn again (Undo), for the new view.
	caret: Cell<Option<(PaneId, i32)>>,
	/// The Shell's global names after the last command, for Variables ▸ Vars: All.
	globals: RefCell<Vec<String>>,
	/// The global names when the last program run ended, for Variables ▸ Vars: Last Run Program.
	run_globals: RefCell<Vec<String>>,
	/// The command running is a program run.
	from_run: Cell<bool>,
	inputs: RefCell<Recall>,
	/// The Shell lines of a block typed so far (`for …:` up to an empty line).
	block: RefCell<Vec<String>>,
	/// The lines of a Shell snippet still to come, one per continuation line.
	queued: RefCell<std::collections::VecDeque<String>>,
	/// The More Modules entry that the editor's menu used last.
	module: Cell<Option<usize>>,
}

/// Whether `code` ends inside a triple-quoted string.
// Counts the quotes, blind to escapes and to quotes inside other strings.
fn in_string(code: &str) -> bool {
	(code.matches("\"\"\"").count() + code.matches("'''").count()) % 2 == 1
}

/// The Shell's earlier commands, recalled with Up and Down in the input line.
#[derive(Default)]
struct Recall {
	items: Vec<String>,
	at: usize,
}

impl Recall {
	fn push(&mut self, line: &str) {
		if !line.trim().is_empty() && self.items.last().map(String::as_str) != Some(line) {
			self.items.push(line.to_owned());
		}
		self.at = self.items.len();
	}

	/// The command before the one shown; the first stays.
	fn older(&mut self) -> Option<&str> {
		self.at = self.at.saturating_sub(1);
		self.items.get(self.at).map(String::as_str)
	}

	/// The command after the one shown; past the last, an empty line.
	fn newer(&mut self) -> &str {
		self.at = (self.at + 1).min(self.items.len());
		self.items.get(self.at).map_or("", String::as_str)
	}
}

impl PythonState {
	/// The Shell transcript.
	pub fn transcript(&self) -> String {
		self.log.borrow().clone()
	}

	/// Whether a program or Shell command is running.
	pub fn running(&self) -> bool {
		self.running.get()
	}

	/// What the last command drew.
	pub fn canvas(&self) -> Canvas {
		self.canvas.borrow().clone()
	}

	/// Whether the Shell pages show the drawing screen.
	pub fn drawing(&self) -> bool {
		self.drawing.get()
	}

	/// The Shell's global names after the last command (Variables ▸ Vars: All).
	pub fn globals(&self) -> Vec<String> {
		self.globals.borrow().clone()
	}

	/// The global names when the last program run ended (Variables ▸ Vars: Last Run Program).
	pub fn run_globals(&self) -> Vec<String> {
		self.run_globals.borrow().clone()
	}

	/// The More Modules entry that the editor's menu used last.
	pub fn module(&self) -> Option<usize> {
		self.module.get()
	}
}

/// New global names: the Variables menu in Document Tools follows them.
fn set_globals(tab: &DocTab, names: Vec<String>) {
	if *tab.python.globals.borrow() == names {
		return;
	}
	*tab.python.globals.borrow_mut() = names;
	if let Some(w) = tab.window() {
		w.document_changed(tab);
	}
}

/// Most Shell text kept: a program that prints without end neither grows memory nor slows the text view.
const MAX_LOG: usize = 1 << 20;

/// Drops the older half of a transcript over `MAX_LOG`, from a line start where one follows; true if it did.
fn trim_log(log: &mut String) -> bool {
	if log.len() <= MAX_LOG {
		return false;
	}
	let mut cut = log.len() - MAX_LOG / 2;
	while !log.is_char_boundary(cut) {
		cut += 1;
	}
	if let Some(n) = log[cut..].find('\n').filter(|n| cut + n + 1 < log.len()) {
		cut += n + 1;
	}
	log.drain(..cut);
	true
}

fn append(tab: &DocTab, text: &str) {
	let trimmed = {
		let mut log = tab.python.log.borrow_mut();
		log.push_str(text);
		trim_log(&mut log).then(|| log.clone())
	};
	for v in tab.shell_views() {
		match &trimmed {
			Some(all) => {
				v.buffer.set_text("");
				v.append(all);
			}
			None => v.append(text),
		}
	}
}

/// Switch the Shell pages between the text Shell and the drawing screen.
fn show_screen(tab: &DocTab, on: bool) {
	tab.python.drawing.set(on);
	for v in tab.shell_views() {
		v.show_screen(on);
	}
}

/// A new command starts on a blank drawing screen, with the Shell showing until it draws.
fn reset_screen(tab: &DocTab) {
	*tab.python.canvas.borrow_mut() = Canvas::new();
	show_screen(tab, false);
}

/// Start a fresh interpreter for the document; reports failures in the Shell.
fn start(tab: &DocTab) -> bool {
	tab.python.session.borrow_mut().take();
	let generation = tab.python.generation.get() + 1;
	tab.python.generation.set(generation);
	tab.python.running.set(false);
	tab.python.waiting.set(false);
	let modules: BTreeMap<String, String> = tab
		.doc
		.borrow()
		.files()
		.iter()
		.filter_map(|f| {
			let stem = f.name.strip_suffix(".py")?;
			Some((stem.to_owned(), String::from_utf8_lossy(&f.data).into_owned()))
		})
		.collect();
	let config = Config {
		modules,
		..Config::default()
	};
	let (session, events) = match Session::start(config) {
		Ok(s) => s,
		Err(e) => {
			append(tab, &format!("{e}\n"));
			return false;
		}
	};
	*tab.python.session.borrow_mut() = Some(session);
	let (tx, rx) = async_channel::unbounded();
	let forwarded = std::thread::Builder::new().name("nspire-python".into()).spawn(move || {
		for ev in events {
			if tx.send_blocking(ev).is_err() {
				break;
			}
		}
	});
	if let Err(e) = forwarded {
		append(tab, &format!("{e}\n"));
		return false;
	}
	let weak = tab.downgrade();
	glib::spawn_future_local(async move {
		while let Ok(ev) = rx.recv().await {
			let Some(tab) = weak.upgrade() else { break };
			if tab.python.generation.get() != generation {
				break;
			}
			handle(&tab, ev);
		}
	});
	true
}

/// Run a program in a fresh Shell, as TI's Run does.
pub fn run(tab: &DocTab, stem: &str, source: &str) {
	if !start(tab) {
		return;
	}
	reset_screen(tab);
	*tab.python.last.borrow_mut() = Some(stem.to_owned());
	tab.python.from_run.set(true);
	append(tab, &format!(">>>#Running {stem}.py\n>>>from {stem} import *\n"));
	let ok = tab.python.session.borrow().as_ref().map(|s| s.run(stem, source));
	match ok {
		Some(Ok(())) => tab.python.running.set(true),
		Some(Err(e)) => append(tab, &format!("{e}\n")),
		None => {}
	}
}

/// A line typed in the Shell: the answer to `input()`, or a command.
pub fn submit(tab: &DocTab, line: &str) {
	if tab.python.waiting.get() {
		append(tab, &format!("{line}\n"));
		tab.python.waiting.set(false);
		if let Some(s) = tab.python.session.borrow().as_ref() {
			let _ = s.reply(Ok(Value::from(line)));
		}
		return;
	}
	if tab.python.running.get() {
		return;
	}
	// A line ending in `:` or inside `"""` opens a block; an empty line runs it, as in a Python REPL.
	let block = {
		let mut block = tab.python.block.borrow_mut();
		let open = !block.is_empty() || line.trim_end().ends_with(':') || in_string(line);
		if open && (!line.trim().is_empty() || in_string(&block.join("\n"))) {
			append(
				tab,
				&format!("{}{line}\n", if block.is_empty() { ">>>" } else { "..." }),
			);
			tab.python.inputs.borrow_mut().push(line);
			block.push(line.to_owned());
			return;
		}
		(!block.is_empty()).then(|| std::mem::take(&mut *block).join("\n"))
	};
	tab.python.queued.borrow_mut().clear();
	let echo = if block.is_some() {
		"...".to_owned()
	} else {
		tab.python.inputs.borrow_mut().push(line);
		format!(">>>{line}")
	};
	let code = block.unwrap_or_else(|| line.to_owned());
	if tab.python.session.borrow().is_none() && !start(tab) {
		return;
	}
	reset_screen(tab);
	tab.python.from_run.set(false);
	append(tab, &format!("{echo}\n"));
	let ok = tab.python.session.borrow().as_ref().map(|s| s.exec(&code));
	match ok {
		Some(Ok(())) => tab.python.running.set(true),
		Some(Err(e)) => append(tab, &format!("{e}\n")),
		None => {}
	}
}

/// The Shell's input line set to `text`, its first empty snippet field selected, else the caret at the end.
fn fill(entry: &gtk::Entry, text: &str) {
	entry.set_text(text);
	match text.chars().position(crate::model::pymenu::is_field) {
		Some(i) => {
			let i = i32::try_from(i).unwrap_or(0);
			entry.select_region(i, i + 1);
		}
		None => entry.set_position(-1),
	}
}

/// Tools ▸ Reinitialize Shell: a new interpreter on the next command, an empty transcript.
pub fn reinitialize(tab: &DocTab) {
	tab.python.session.borrow_mut().take();
	tab.python.generation.set(tab.python.generation.get() + 1);
	tab.python.running.set(false);
	tab.python.waiting.set(false);
	tab.python.block.borrow_mut().clear();
	tab.python.queued.borrow_mut().clear();
	for v in tab.shell_views() {
		v.prompt.set_text(">>>");
	}
	clear_history(tab);
	reset_screen(tab);
	tab.python.run_globals.borrow_mut().clear();
	set_globals(tab, Vec::new());
}

/// Tools ▸ Clear History: an empty transcript; the Shell keeps its variables.
pub fn clear_history(tab: &DocTab) {
	tab.python.log.borrow_mut().clear();
	for v in tab.shell_views() {
		v.buffer.set_text("");
	}
}

/// Tools ▸ Rerun Last Program: the program Run last ran in this document, as it is stored now.
pub fn rerun(tab: &DocTab) {
	let Some(stem) = tab.python.last.borrow().clone() else {
		return;
	};
	tab.flush();
	let source = tab
		.doc
		.borrow()
		.file(&format!("{stem}.py"))
		.map(|f| String::from_utf8_lossy(&f.data).into_owned());
	if let Some(source) = source {
		run(tab, &stem, &source);
	}
}

/// [`insert_snippet`] from More Modules of the editor's menu, whose last item is then the same entry.
pub fn insert_module(tab: &DocTab, template: &str) {
	tab.python.module.set(crate::model::pymenu::module(template));
	insert_snippet(tab, template);
}

/// A snippet from the Python menus (`model::pymenu`) at the cursor of the Python editor or the Shell's input line.
pub fn insert_snippet(tab: &DocTab, template: &str) {
	if let Some(v) = tab.python_view() {
		v.insert_snippet(template);
	} else if let Some(s) = tab.shell_view() {
		s.insert_snippet(tab, template);
	}
}

/// Edit ▸ Indent, Dedent, Comment/Uncomment and Go to Next Line in the Python editor; Indent, Dedent,
/// Comment/Uncomment, Beginning and End of Line, Jump to Top and Bottom in the Shell (`model::pymenu`). `false` when
/// the view has no such item.
pub fn edit(tab: &DocTab, what: &str) -> bool {
	if let Some(s) = tab.shell_view() {
		match what {
			"dir" => {
				s.insert_snippet(tab, "dir()");
				return true;
			}
			"go-editor" => return go_to_editor(tab),
			"run" | "import" => {
				pick_program(tab, &s, what == "run");
				return true;
			}
			_ => {}
		}
	}
	if let Some(v) = tab.python_view() {
		match what {
			"open" => open_list(tab),
			"close" => v.close(),
			_ => return v.edit(what),
		}
		true
	} else if let Some(s) = tab.shell_view() {
		s.edit(what)
	} else {
		false
	}
}

/// TI's message for a program name its New, Rename and Create Copy forms refuse (pyed 1, 9, 8).
fn name_error(tab: &DocTab, name: &str) -> Option<&'static str> {
	let stem = name.strip_suffix(".py").unwrap_or(name);
	if !nspire_doc::apps::valid_python_name(name) {
		Some(
			"Invalid name.\n\nMake sure that the name:\n\u{25c6}  does not begin with a digit\n\u{25c6}  does not \
			 contain spaces or special characters\n\u{25c6}  does not use period in invalid manner\n\u{25c6}  does not \
			 exceed 256 characters including path and extension",
		)
	} else if stem.chars().count() > 32 {
		Some("Name cannot be longer than 32 characters.")
	} else if programs(tab).iter().any(|p| p == stem) {
		Some("Name already in use. Choose a different name.")
	} else {
		None
	}
}

/// The program `stem` of the document, with what is typed so far.
fn program_source(tab: &DocTab, stem: &str) -> Option<String> {
	tab.flush();
	let doc = tab.doc.borrow();
	doc.file(&format!("{stem}.py"))
		.map(|f| String::from_utf8_lossy(&f.data).into_owned())
}

/// The document's programs, by stem, sorted.
fn programs(tab: &DocTab) -> Vec<String> {
	let mut stems: Vec<String> = tab
		.doc
		.borrow()
		.files()
		.iter()
		.filter_map(|f| f.name.strip_suffix(".py").map(str::to_owned))
		.collect();
	stems.sort();
	stems
}

/// Tools ▸ Run... and From PROGRAM import *...: TI lists the document's programs at the input line **[TI]**; Run runs
/// the one picked, import puts `from NAME import *` in the input line.
fn pick_program(tab: &DocTab, shell: &ShellView, run_it: bool) {
	let pop = program_list(tab, &shell.entry, move |tab, stem| {
		if run_it {
			if let Some(source) = program_source(tab, stem) {
				run(tab, stem, &source);
			}
		} else if let Some(s) = tab.shell_view() {
			s.insert_snippet(tab, &format!("from {stem} import *"));
		}
	});
	pop.popup();
}

/// Actions ▸ Open... and Insert ▸ Python ▸ Open...: the document's programs over the middle of the page. The one picked shows in its editor, or
/// in a new one on the program **\[TI\]**.
pub fn open_list(tab: &DocTab) {
	let pop = program_list(tab, &tab.content, |tab, stem| {
		let file = format!("{stem}.py");
		let editor = {
			let doc = tab.doc.borrow();
			let problem = tab.page().problem;
			let pages = doc.problem(problem).map_or(0, |p| p.page_count());
			(0..pages)
				.flat_map(|page| {
					let panes = doc
						.problem(problem)
						.and_then(|p| p.page(page))
						.map_or(0, |p| p.pane_count());
					(0..panes).map(move |pane| PaneId { problem, page, pane })
				})
				.find(|&at| matches!(doc.pane(at).and_then(|p| p.app()), Ok(App::PythonEditor(e)) if e.name == file))
		};
		if let Some(at) = editor {
			tab.go_to(at.page_id());
			tab.set_active(at.pane);
		} else {
			tab.insert_app(NewApp::PythonFile { name: file });
		}
		tab.focus_page();
	});
	let (w, h) = (tab.content.width(), tab.content.height());
	pop.set_pointing_to(Some(&gdk::Rectangle::new(w / 2, h / 3, 1, 1)));
	pop.popup();
}

/// A list of the document's programs over `parent`; `picked` gets the tab and the program picked.
fn program_list(
	tab: &DocTab,
	parent: &impl IsA<gtk::Widget>,
	picked: impl Fn(&DocTab, &str) + 'static,
) -> gtk::Popover {
	let items: Vec<_> = programs(tab)
		.into_iter()
		.map(|stem| (format!("{stem}.py"), stem))
		.collect();
	let weak = tab.downgrade();
	list_over(parent, "Programs", &items, move |stem| {
		if let Some(tab) = weak.upgrade() {
			picked(&tab, stem);
		}
	})
}

/// A list called `name` over `parent`: `items` are the text of each row and what `picked` gets for it.
fn list_over(
	parent: &impl IsA<gtk::Widget>,
	name: &str,
	items: &[(String, String)],
	picked: impl Fn(&str) + 'static,
) -> gtk::Popover {
	let list = gtk::ListBox::new();
	list.update_property(&[gtk::accessible::Property::Label(name)]);
	for (text, value) in items {
		let row = gtk::Label::builder().label(text).xalign(0.0).build();
		row.set_widget_name(value);
		list.append(&row);
	}
	let scroll = gtk::ScrolledWindow::builder()
		.child(&list)
		.hscrollbar_policy(gtk::PolicyType::Never)
		.propagate_natural_height(true)
		.max_content_height(300)
		.build();
	let pop = gtk::Popover::builder().child(&scroll).has_arrow(false).build();
	pop.set_parent(parent);
	// Tab closes the list and leaves the field as it is, as Escape does.
	let keys = gtk::EventControllerKey::new();
	keys.set_propagation_phase(gtk::PropagationPhase::Capture);
	keys.connect_key_pressed(|k, key, _, _| {
		let pop = k.widget().and_downcast::<gtk::Popover>();
		match (pop, key) {
			(Some(p), gdk::Key::Tab | gdk::Key::ISO_Left_Tab) => {
				p.popdown();
				glib::Propagation::Stop
			}
			_ => glib::Propagation::Proceed,
		}
	});
	pop.add_controller(keys);
	list.connect_row_activated(move |l, row| {
		let value = row.child().map(|c| c.widget_name().to_string()).unwrap_or_default();
		if let Some(p) = l.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>() {
			p.popdown();
		}
		picked(&value);
	});
	pop.connect_closed(|p| {
		let p = p.clone();
		glib::idle_add_local_once(move || super::take_off(&p));
	});
	pop.connect_map(move |_| {
		if let Some(first) = list.row_at_index(0) {
			list.select_row(Some(&first));
			first.grab_focus();
		}
	});
	pop
}

/// Select the next field with `select`, after the text took the place of a selection (`replaced`). GTK reports a lost
/// selection late, and takes that for another program's claim on what is selected by then: the field would lose its
/// selection, and typing would go beside it.
fn select_next(w: &impl IsA<gtk::Widget>, replaced: bool, select: impl FnOnce() + 'static) {
	if !replaced {
		return select();
	}
	w.display().sync();
	glib::idle_add_local_once(select);
}

/// The list of values TI offers for the snippet field `ch` over `parent`; `None` for a field to type in.
fn choice_list(parent: &impl IsA<gtk::Widget>, ch: char, picked: impl Fn(&str) + 'static) -> Option<gtk::Popover> {
	let choices = crate::model::pychoices::of(ch);
	let name = crate::model::pymenu::hint(ch).unwrap_or_default();
	(!choices.is_empty()).then(|| list_over(parent, name, &choices, picked))
}

/// The text sizes TI's Settings... offers for Python pages **\[TI\]**; 11, its default, is the app's own text size.
const TEXT_SIZES: [i32; 5] = [7, 9, 10, 11, 12];

/// Show the text sizes of `config` on every Python page.
pub fn show_text_sizes(config: &crate::config::Config) {
	thread_local!(static STYLE: gtk::CssProvider = {
		let p = gtk::CssProvider::new();
		if let Some(d) = gdk::Display::default() {
			gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
		}
		p
	});
	let em = |handheld| f64::from(config.python_text_size(handheld)) / 11.0;
	let css = format!(
		".python-text {{ font-size: {:.3}em; }}\n.handheld-view .python-text {{ font-size: {:.3}em; }}",
		em(false),
		em(true)
	);
	STYLE.with(|p| p.load_from_string(&css));
}

/// Tools ▸ Go to Python Editor: the page of the program Run ran last, else the nearest editor page before the
/// Shell's, in its problem.
fn go_to_editor(tab: &DocTab) -> bool {
	let here = tab.page();
	let target = {
		let doc = tab.doc.borrow();
		let Ok(problem) = doc.problem(here.problem) else {
			return false;
		};
		let last = tab.python.last.borrow().as_ref().map(|s| format!("{s}.py"));
		let editor = |page: usize| {
			problem.page(page).ok()?.panes().find_map(|p| match p.app() {
				Ok(App::PythonEditor(e)) => Some(e.name),
				_ => None,
			})
		};
		let pages: Vec<(usize, String)> = (0..problem.page_count())
			.filter_map(|n| editor(n).map(|e| (n, e)))
			.collect();
		pages
			.iter()
			.find(|(_, name)| Some(name) == last.as_ref())
			.or_else(|| pages.iter().rev().find(|(n, _)| *n < here.page))
			.or(pages.first())
			.map(|(n, _)| *n)
	};
	let Some(page) = target else { return false };
	tab.go_to(PageId {
		problem: here.problem,
		page,
	});
	true
}

/// The Edit item of a key [TI labels]: Tab, Shift+Tab, Ctrl+T, Ctrl+Enter, Ctrl+8, Ctrl+2, Ctrl+7, Ctrl+1.
fn edit_key(key: gdk::Key, state: gdk::ModifierType) -> Option<&'static str> {
	use gdk::{Key as K, ModifierType as M};
	if state.intersects(M::ALT_MASK | M::SUPER_MASK) {
		return None;
	}
	let ctrl = state.contains(M::CONTROL_MASK);
	match key {
		K::ISO_Left_Tab if !ctrl => Some("dedent"),
		K::Tab | K::KP_Tab if !ctrl => Some(if state.contains(M::SHIFT_MASK) { "dedent" } else { "tab" }),
		K::t | K::T if ctrl => Some("comment"),
		K::f | K::F if ctrl => Some("find"),
		K::h | K::H if ctrl => Some("replace"),
		K::g | K::G if ctrl => Some("goto"),
		K::Return | K::KP_Enter if ctrl => Some("next-line"),
		K::_8 | K::KP_8 if ctrl => Some("line-start"),
		K::_2 | K::KP_2 if ctrl => Some("line-end"),
		K::_7 | K::KP_7 if ctrl => Some("top"),
		K::_1 | K::KP_1 if ctrl => Some("bottom"),
		_ => None,
	}
}

/// The spaces that start the line after `line`: its own, and two more after a colon, a comment behind it or not.
fn next_indent(line: &str) -> String {
	let own = line.chars().take_while(|&c| c == ' ').count();
	let comment = model::python_tokens(line).into_iter().find(|t| t.2 == Token::Comment);
	let code: String = line.chars().take(comment.map_or(usize::MAX, |t| t.0)).collect();
	let more = if code.trim_end().ends_with(':') { 2 } else { 0 };
	" ".repeat(own + more)
}

/// Variables: a name at the cursor of the Python editor, or of the Shell's input line.
pub fn insert_name(tab: &DocTab, name: &str) {
	if let Some(v) = tab.python_view() {
		v.buffer.insert_at_cursor(name);
		v.view.grab_focus();
	} else if let Some(s) = tab.shell_views().first() {
		let mut at = s.entry.position();
		s.entry.insert_text(name, &mut at);
		s.entry.grab_focus();
		s.entry.set_position(at);
	}
}

/// Compiles `source` in an interpreter of its own: `None` when it compiles, else the error.
fn check(stem: &str, source: &str) -> Result<Option<ProgramError>, String> {
	let (session, events) = Session::start(Config::default()).map_err(|e| e.to_string())?;
	session.check(stem, source).map_err(|e| e.to_string())?;
	for ev in events {
		match ev {
			Event::Finished { .. } => return Ok(None),
			Event::Error(e) => return Ok(Some(e)),
			Event::Exited(_) => break,
			_ => {}
		}
	}
	Err(nspire_python::SessionError::Exited.to_string())
}

/// What the compiler says about `source`: the line of its error and a message; `None` when it compiles.
async fn syntax_error(stem: &str, source: &str) -> Option<(Option<i32>, String)> {
	let (stem, source) = (stem.to_owned(), source.to_owned());
	let e = match gio::spawn_blocking(move || check(&stem, &source)).await {
		Ok(Ok(None)) => return None,
		Ok(Ok(Some(e))) => e,
		Ok(Err(e)) => return Some((None, e)),
		Err(_) => return Some((None, "The program could not be checked.".into())),
	};
	let what = if e.message.is_empty() {
		e.kind
	} else {
		format!("{}: {}", e.kind, e.message)
	};
	let line = e.line.and_then(|l| i32::try_from(l).ok());
	Some((line, line.map_or(what.clone(), |l| format!("Line {l}: {what}"))))
}

/// Break (F12, or Esc in a program that reads no keys).
pub fn interrupt(tab: &DocTab) {
	if let Some(s) = tab.python.session.borrow().as_ref() {
		s.interrupt();
	}
}

/// TI's name of a key for `get_key()`; `None` for shortcuts and keys a program does not get.
fn ti_key(key: gdk::Key, state: gdk::ModifierType) -> Option<String> {
	use gdk::Key as K;
	if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
		return None;
	}
	let name = match key {
		K::Escape => "esc",
		K::Return | K::KP_Enter | K::ISO_Enter => "enter",
		K::Up | K::KP_Up => "up",
		K::Down | K::KP_Down => "down",
		K::Left | K::KP_Left => "left",
		K::Right | K::KP_Right => "right",
		K::Tab | K::ISO_Left_Tab => "tab",
		K::BackSpace | K::Delete => "del",
		_ => return key.to_unicode().filter(|c| !c.is_control()).map(String::from),
	};
	Some(name.to_owned())
}

/// A key while a program runs: Break, or a key for `get_key()`. `Proceed` leaves it to the widget.
fn program_key(tab: &DocTab, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
	let reads_keys = tab.python.session.borrow().as_ref().is_some_and(Session::reads_keys);
	if key == gdk::Key::F12 || key == gdk::Key::Escape && !reads_keys {
		interrupt(tab);
		return glib::Propagation::Stop;
	}
	match ti_key(key, state) {
		Some(name) => {
			if let Some(s) = tab.python.session.borrow().as_ref() {
				s.press_key(&name);
			}
			glib::Propagation::Stop
		}
		None => glib::Propagation::Proceed,
	}
}

fn handle(tab: &DocTab, ev: Event) {
	match ev {
		Event::Output(text) => append(tab, &text),
		Event::Request(r) => request(tab, r),
		Event::Finished { globals } => {
			tab.python.running.set(false);
			if tab.python.from_run.replace(false) {
				tab.python.run_globals.borrow_mut().clone_from(&globals);
			}
			set_globals(tab, globals);
		}
		Event::Error(e) => {
			tab.python.running.set(false);
			tab.python.waiting.set(false);
			let text = if e.traceback.is_empty() {
				format!("{}: {}\n", e.kind, e.message)
			} else {
				e.traceback.clone()
			};
			append(tab, &text);
			if !text.ends_with('\n') {
				append(tab, "\n");
			}
		}
		Event::Exited(reason) => {
			tab.python.running.set(false);
			tab.python.waiting.set(false);
			tab.python.session.borrow_mut().take();
			if let nspire_python::ExitReason::Crashed { .. } = reason {
				append(tab, "The Python interpreter stopped.\n");
			}
		}
		Event::ClearHistory => clear_history(tab),
		Event::Draw(ops) => {
			draw(&mut tab.python.canvas.borrow_mut(), &ops);
			if !tab.python.drawing.get() && tab.python.canvas.borrow().is_used() {
				show_screen(tab, true);
			}
			for v in tab.shell_views() {
				v.screen.queue_draw();
			}
		}
	}
}

/// A TI number as a Python value; an exact one (`1/4`, `√(2)`) as its decimal.
fn number(text: &str, settings: &DisplaySettings) -> Option<Value> {
	let t: String = text
		.chars()
		.map(|c| match c {
			'\u{2212}' => '-',
			'\u{F000}' | '\u{1D07}' | 'E' => 'e',
			c => c,
		})
		.collect();
	t.parse::<i64>()
		.map(Value::Int)
		.ok()
		.or_else(|| t.parse::<f64>().ok().map(Value::Float))
		.or_else(|| match decimal_value(&nspire_math::parse(text).ok()?, settings) {
			Ok(TiValue::Number(n)) => Some(Value::Float(n.to_f64())),
			_ => None,
		})
}

/// The items of a TI list as Python values.
fn numbers(text: &str, settings: &DisplaySettings) -> Option<Vec<Value>> {
	match nspire_math::parse(text).ok()? {
		nspire_math::MathNode::List(items) => items
			.iter()
			.map(|i| number(&nspire_math::to_linear(i), settings))
			.collect(),
		_ => None,
	}
}

/// Most digits of an int a program stores or passes to `eval_function`.
const MAX_DIGITS: usize = 10_000;

/// A Python number as TI linear text.
fn ti_number(v: &Value) -> Option<String> {
	let s = match v {
		Value::Int(i) => i.to_string(),
		// The digits go through quadratic parsing on the app's thread: bound them.
		Value::BigInt(s) if s.len() <= MAX_DIGITS => s.clone(),
		// `1e-7` is 1·e−7 to TI: its exponent sign is U+F000.
		Value::Float(f) if f.is_finite() => format!("{f:?}").replace('e', "\u{F000}"),
		Value::Bool(b) => i32::from(*b).to_string(),
		_ => return None,
	};
	Some(nspire_math::parse(&s).map_or(s, |n| nspire_math::to_linear(&n)))
}

fn variable(tab: &DocTab, name: &str) -> Option<Variable> {
	tab.doc.borrow().problem(tab.page().problem).ok()?.variable(name)
}

/// The error of `recall_value` and `recall_list`, spelt as TI's: no such variable, or not `wanted`.
fn no_recall(tab: &DocTab, name: &str, wanted: &str) -> HostError {
	HostError {
		kind: HostErrorKind::Type,
		message: match variable(tab, name) {
			Some(_) => format!("Variable must be a {wanted}"),
			None => "Variable does not exist".into(),
		},
	}
}

fn missing(name: &str) -> HostError {
	HostError {
		kind: HostErrorKind::Name,
		message: format!("{name} is not defined"),
	}
}

fn request(tab: &DocTab, r: Request) {
	let reply = |v: Result<Value, HostError>| {
		if let Some(s) = tab.python.session.borrow().as_ref() {
			let _ = s.reply(v);
		}
	};
	let problem = tab.page().problem;
	let settings = tab.doc.borrow().display_settings();
	match r {
		Request::Input { prompt } => {
			append(tab, &prompt);
			tab.python.waiting.set(true);
			for v in tab.shell_views() {
				v.entry.grab_focus();
			}
		}
		Request::Recall { name } => reply(
			variable(tab, &name)
				.and_then(|v| number(&v.value, &settings))
				.ok_or_else(|| no_recall(tab, &name, "number")),
		),
		Request::RecallList { name } => {
			let list = variable(tab, &name)
				.filter(|v| v.kind == VarKind::List)
				.and_then(|v| numbers(&v.value, &settings));
			reply(list.map(Value::List).ok_or_else(|| no_recall(tab, &name, "list")));
		}
		Request::Store { name, value } => {
			let stored = ti_number(&value).is_some_and(|text| {
				tab.apply(Edit::SetVariable {
					problem,
					variable: Variable::new(&name, VarKind::Number, &text),
				})
			});
			reply(if stored {
				Ok(Value::None)
			} else {
				Err(HostError {
					kind: HostErrorKind::Value,
					message: format!("{name} cannot be stored"),
				})
			});
		}
		Request::StoreList { name, values } => {
			let items: Option<Vec<String>> = values.iter().map(ti_number).collect();
			let stored = items.is_some_and(|items| {
				tab.apply(Edit::SetVariable {
					problem,
					variable: Variable::new(&name, VarKind::List, &format!("{{{}}}", items.join(","))),
				})
			});
			reply(if stored {
				Ok(Value::None)
			} else {
				Err(HostError {
					kind: HostErrorKind::Value,
					message: format!("{name} cannot be stored"),
				})
			});
		}
		Request::EvalFunction { name, arg } => {
			// A name only (`f`, `lib\f`): other text would run as a whole expression (`Define`, `DelVar`).
			let named = name.split('\\').all(nspire_doc::sym::valid_name) && name.matches('\\').count() <= 1;
			let node = ti_number(&arg).and_then(|a| nspire_math::parse(&format!("{name}({a})")).ok());
			let Some(node) = node.filter(|_| named) else {
				reply(Err(missing(&name)));
				return;
			};
			let mut settings = settings;
			settings.calculation = nspire_math::format::CalculationMode::Approximate;
			let cas = tab.cas(problem);
			let weak = tab.downgrade();
			glib::spawn_future_local(async move {
				let s = settings;
				let out = cas.call(move |c| c.evaluate(&node, &s)).await;
				let Some(tab) = weak.upgrade() else { return };
				let v = match out {
					Some(Ok(o)) => number(&nspire_math::to_linear(&o.full), &settings),
					_ => None,
				};
				if let Some(s) = tab.python.session.borrow().as_ref() {
					let _ = s.reply(v.ok_or_else(|| missing(&name)));
				}
			});
		}
	}
}

/// Actions ▸ Install as Python module: check the program's syntax, then save it as a module document,
/// `/PyLib/<name>.tns`, on the handheld on `port` (the folder is created when missing), through the usual transfer
/// with its progress and replace prompt. The Shell's item lists the document's programs first, as its Run... does.
pub async fn install_module(w: Window, tab: DocTab, port: String) {
	if let Some(v) = tab.python_view() {
		if v.checked().await {
			install(w, v.stem(), v.source(), port).await;
		}
		return;
	}
	let Some(shell) = tab.shell_view() else { return };
	let pop = program_list(&tab, &shell.entry, move |tab, stem| {
		let Some(source) = program_source(tab, stem) else {
			return;
		};
		let (stem, port) = (stem.to_owned(), port.clone());
		w.spawn(|w| async move {
			match syntax_error(&stem, &source).await {
				None => install(w, stem, source, port).await,
				Some((_, message)) => super::dialogs::error(&w.win, &message).await,
			}
		});
	});
	pop.popup();
}

/// Saves the program `stem` as a module on the handheld on `port`.
async fn install(w: Window, stem: String, source: String, port: String) {
	let bytes = match nspire_tns::python_module(&stem, &source) {
		Ok(b) => b,
		Err(e) => {
			super::dialogs::error(&w.win, &e.to_string()).await;
			return;
		}
	};
	// The transfer copies folders: a private PyLib folder holding the document lands as /PyLib.
	let base = glib::user_runtime_dir()
		.join("nspire-desktop")
		.join("pylib")
		.join(&stem);
	let folder = base.join("PyLib");
	let _ = std::fs::remove_dir_all(&base);
	let written =
		std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(folder.join(format!("{stem}.tns")), bytes));
	if let Err(e) = written {
		super::dialogs::error(&w.win, &errors::computer(Op::Send, &e)).await;
		return;
	}
	let item = Item {
		place: Place::Computer(folder),
		is_dir: true,
	};
	super::ops::transfer(w, vec![item], Place::Handheld { port, path: "/".into() }, false).await;
	let _ = std::fs::remove_dir_all(&base);
}

/// Insert ▸ Python ▸ New...: TI's dialog asks for the program name and type; the type's imports start the
/// program.
pub async fn new_program(tab: DocTab) {
	let Some(w) = tab.window() else { return };
	let (tx, rx) = async_channel::bounded::<Option<(String, u32)>>(1);
	let dlg = gtk::Window::builder()
		.title("New")
		.transient_for(&w.win)
		.modal(true)
		.resizable(false)
		.build();
	let name = gtk::Entry::builder().hexpand(true).activates_default(true).build();
	let kinds: Vec<&str> = TEMPLATES.iter().map(|(label, _)| *label).collect();
	let kind = gtk::DropDown::from_strings(&kinds);
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(8).build();
	for (i, (label, widget)) in [
		("Name:", name.upcast_ref::<gtk::Widget>()),
		("Type:", kind.upcast_ref()),
	]
	.into_iter()
	.enumerate()
	{
		let l = gtk::Label::builder().label(label).xalign(0.0).build();
		let i = i32::try_from(i).unwrap_or(0);
		grid.attach(&l, 0, i, 1, 1);
		grid.attach(widget, 1, i, 1, 1);
	}
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_halign(gtk::Align::End);
	bar.append(&ok);
	bar.append(&cancel);
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(&grid);
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.set_default_widget(Some(&ok));
	let (t, n) = (tx.clone(), name.clone());
	ok.connect_clicked(move |b| {
		let _ = t.try_send(Some((n.text().trim().to_owned(), kind.selected())));
		super::dialogs::close_window(b);
	});
	let t = tx.clone();
	cancel.connect_clicked(move |b| {
		let _ = t.try_send(None);
		super::dialogs::close_window(b);
	});
	dlg.connect_close_request(move |_| {
		let _ = tx.try_send(None);
		glib::Propagation::Proceed
	});
	super::dialogs::add_escape(&dlg);
	dlg.present();
	name.grab_focus();
	let Some(Some((name, kind))) = rx.recv().await.ok() else {
		return;
	};
	if name.is_empty() {
		return;
	}
	if let Some(e) = name_error(&tab, &name) {
		super::dialogs::error(&w.win, e).await;
		return;
	}
	let source = TEMPLATES.get(kind as usize).map_or("", |(_, s)| *s).to_owned();
	tab.insert_app(NewApp::PythonEditor { name, source });
	if let Some(v) = tab.python_view() {
		v.buffer.place_cursor(&v.buffer.end_iter());
	}
}

fn monospace_view(buffer: &gtk::TextBuffer) -> gtk::TextView {
	gtk::TextView::builder()
		.buffer(buffer)
		.monospace(true)
		.top_margin(6)
		.left_margin(6)
		.build()
}

/// A Python editor pane. Clones share it.
#[derive(Clone)]
pub struct EditorView(Rc<EditorInner>);

/// Its widgets and state.
pub struct EditorInner {
	/// The pane's widget.
	pub root: gtk::Box,
	/// The program's name, or that it was saved.
	header: gtk::Label,
	/// The program text.
	pub view: gtk::TextView,
	buffer: gtk::TextBuffer,
	tab: WeakTab,
	pane: PaneId,
	name: String,
	timer: RefCell<Option<glib::SourceId>>,
	detached: Cell<bool>,
	last_search: RefCell<super::textsearch::Search>,
}

impl std::ops::Deref for EditorView {
	type Target = EditorInner;

	fn deref(&self) -> &EditorInner {
		&self.0
	}
}

/// Tag, colour on a light page, colour on a dark page: all easy to read there.
const COLOURS: [(&str, &str, &str); 4] = [
	("py-keyword", "#3465a4", "#729fcf"),
	("py-string", "#3d7a00", "#73c04a"),
	("py-comment", "#6b6b6b", "#9a9996"),
	("py-number", "#865e00", "#c4a000"),
];

pub(super) fn colour_tags(view: &gtk::TextView) {
	let table = view.buffer().tag_table();
	for (name, ..) in COLOURS {
		let tag = gtk::TextTag::new(Some(name));
		match name {
			"py-keyword" => tag.set_weight(700),
			"py-comment" => tag.set_style(pango::Style::Italic),
			_ => {}
		}
		table.add(&tag);
	}
	view.connect_map(tint);
}

/// The syntax colours for the page as it looks now.
fn tint(view: &gtk::TextView) {
	let (table, dark) = (view.buffer().tag_table(), super::graphs::is_dark(&view.color()));
	for (name, on_light, on_dark) in COLOURS {
		if let Some(tag) = table.lookup(name) {
			tag.set_foreground(Some(if dark { on_dark } else { on_light }));
		}
	}
}

/// Colours the text by the `tokens` of its language.
pub(super) fn colour(view: &gtk::TextView, tokens: fn(&str) -> Vec<(usize, usize, Token)>) {
	tint(view);
	let buffer = view.buffer();
	let (start, end) = buffer.bounds();
	for (name, ..) in COLOURS {
		buffer.remove_tag_by_name(name, &start, &end);
	}
	// The slice holds a character for each field, so its offsets are the buffer's.
	let text = buffer.slice(&start, &end, true);
	for (s, e, tok) in tokens(&text) {
		let name = match tok {
			Token::Keyword => "py-keyword",
			Token::String => "py-string",
			Token::Comment => "py-comment",
			Token::Number => "py-number",
		};
		let (a, b) = (
			buffer.iter_at_offset(i32::try_from(s).unwrap_or(i32::MAX)),
			buffer.iter_at_offset(i32::try_from(e).unwrap_or(i32::MAX)),
		);
		buffer.apply_tag_by_name(name, &a, &b);
	}
}

mod imp {
	use super::*;

	/// An empty snippet field: TI's grey hint word, standing for the field's character.
	#[derive(Default)]
	pub struct Field {
		pub ch: Cell<char>,
		pub layout: RefCell<Option<pango::Layout>>,
		pub colour: Cell<Option<gdk::RGBA>>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for Field {
		const NAME: &'static str = "NspirePythonField";
		type Type = super::Field;
		type Interfaces = (gdk::Paintable,);
	}

	impl ObjectImpl for Field {}

	impl gdk::subclass::paintable::PaintableImpl for Field {
		fn flags(&self) -> gdk::PaintableFlags {
			gdk::PaintableFlags::STATIC_SIZE | gdk::PaintableFlags::STATIC_CONTENTS
		}

		fn intrinsic_width(&self) -> i32 {
			self.layout.borrow().as_ref().map_or(1, |l| l.pixel_size().0.max(1))
		}

		// The text view puts a paintable on the baseline: the word's ascent, its descent drawn below.
		fn intrinsic_height(&self) -> i32 {
			self.layout
				.borrow()
				.as_ref()
				.map_or(1, |l| (l.baseline() / pango::SCALE).max(1))
		}

		fn snapshot(&self, snapshot: &gdk::Snapshot, _width: f64, _height: f64) {
			if let (Some(s), Some(l), Some(c)) = (
				snapshot.downcast_ref::<gtk::Snapshot>(),
				self.layout.borrow().as_ref(),
				self.colour.get(),
			) {
				s.append_layout(l, &c);
			}
		}
	}

	/// The editor's text view: a grey diamond on each leading space, as TI draws indentation.
	#[derive(Default)]
	pub struct ProgramText;

	#[glib::object_subclass]
	impl ObjectSubclass for ProgramText {
		const NAME: &'static str = "NspirePythonText";
		type Type = super::ProgramText;
		type ParentType = gtk::TextView;
	}

	impl ObjectImpl for ProgramText {}

	impl WidgetImpl for ProgramText {}

	impl TextViewImpl for ProgramText {
		fn snapshot_layer(&self, layer: gtk::TextViewLayer, snapshot: gtk::Snapshot) {
			if layer == gtk::TextViewLayer::AboveText {
				super::draw_indent(self.obj().upcast_ref(), &snapshot);
			}
			self.parent_snapshot_layer(layer, snapshot);
		}
	}
}

glib::wrapper! {
	/// An empty snippet field as the editor shows it.
	pub struct Field(ObjectSubclass<imp::Field>) @implements gdk::Paintable;
}

glib::wrapper! {
	/// The Python editor's text view.
	pub struct ProgramText(ObjectSubclass<imp::ProgramText>)
		@extends gtk::TextView, gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl Field {
	/// The field `ch` in the font and a faint colour of `view`.
	fn new(view: &gtk::TextView, ch: char) -> Field {
		let f: Field = glib::Object::new();
		let imp = f.imp();
		imp.ch.set(ch);
		imp.layout
			.replace(Some(view.create_pango_layout(crate::model::pymenu::hint(ch))));
		imp.colour.set(Some(faint(view)));
		f
	}
}

/// `entry` with the hint word drawn over each empty snippet field: an entry holds no paintables, so its text leaves
/// the word's room.
fn hinted(entry: &gtk::Entry) -> gtk::Overlay {
	/// Of each field its place in characters and in bytes, and its word.
	fn words(entry: &gtk::Entry) -> Vec<(usize, std::ops::Range<usize>, pango::Layout)> {
		(entry.text().char_indices().enumerate())
			.filter_map(|(i, (byte, c))| {
				let word = crate::model::pymenu::hint(c)?;
				Some((i, byte..byte + c.len_utf8(), entry.create_pango_layout(Some(word))))
			})
			.collect()
	}
	let area = gtk::DrawingArea::builder().can_target(false).build();
	let weak = entry.downgrade();
	area.set_draw_func(move |area, cr, _, _| {
		let Some(entry) = weak.upgrade() else { return };
		let Some(text) = entry.delegate().and_downcast::<gtk::Text>() else {
			return;
		};
		cr.set_source_color(&faint(&entry));
		for (i, _, word) in words(&entry) {
			let at = text.compute_cursor_extents(i).0;
			if let Some(p) = text.compute_point(area, &graphene::Point::new(at.x(), at.y())) {
				cr.move_to(f64::from(p.x()), f64::from(p.y()));
				pangocairo::functions::show_layout(cr, &word);
			}
		}
	});
	let weak = area.downgrade();
	entry.connect_changed(move |entry| {
		let room = pango::AttrList::new();
		for (_, bytes, word) in words(entry) {
			let (ink, logical) = word.extents();
			let base = word.baseline();
			let up = |r: pango::Rectangle| pango::Rectangle::new(r.x(), r.y() - base, r.width(), r.height());
			let mut shape = pango::AttrShape::new(&up(ink), &up(logical));
			shape.set_start_index(bytes.start as u32);
			shape.set_end_index(bytes.end as u32);
			room.insert(shape);
		}
		entry.set_attributes(&room);
		if let Some(area) = weak.upgrade() {
			area.queue_draw();
		}
	});
	if let Some(text) = entry.delegate().and_downcast::<gtk::Text>() {
		let weak = area.downgrade();
		text.connect_scroll_offset_notify(move |_| {
			if let Some(area) = weak.upgrade() {
				area.queue_draw();
			}
		});
	}
	let both = gtk::Overlay::builder().child(entry).hexpand(true).build();
	both.add_overlay(&area);
	both
}

/// The grey of TI's hint words and indentation marks: the text colour of `view`, faint.
fn faint(view: &impl IsA<gtk::Widget>) -> gdk::RGBA {
	let c = view.color();
	gdk::RGBA::new(c.red(), c.green(), c.blue(), c.alpha() * 0.45)
}

/// `text` at `at` in the editor of `view`, each empty snippet field as its hint word. Other private-use characters
/// stay text.
fn insert_program(view: &gtk::TextView, at: &mut gtk::TextIter, text: &str) {
	let b = view.buffer();
	let mut rest = text;
	while let Some((i, ch)) = rest
		.char_indices()
		.find(|&(_, c)| crate::model::pymenu::hint(c).is_some())
	{
		b.insert(at, &rest[..i]);
		b.insert_paintable(at, &Field::new(view, ch));
		rest = &rest[i + ch.len_utf8()..];
	}
	b.insert(at, rest);
}

/// TI's indentation marks: a grey diamond in each leading space of the lines in view.
fn draw_indent(view: &gtk::TextView, snapshot: &gtk::Snapshot) {
	let r = view.visible_rect();
	let (mut line, _) = view.line_at_y(r.y());
	let (end, _) = view.line_at_y(r.y() + r.height());
	let grey = faint(view);
	line.set_line_offset(0);
	loop {
		let mut it = line;
		while it.char() == ' ' {
			let cell = view.iter_location(&it);
			let (w, h) = (cell.width() as f32, cell.height() as f32);
			let d = w * 0.45;
			snapshot.save();
			snapshot.translate(&graphene::Point::new(
				cell.x() as f32 + w / 2.0,
				cell.y() as f32 + h * 0.55,
			));
			snapshot.rotate(45.0);
			snapshot.append_color(&grey, &graphene::Rect::new(-d / 2.0, -d / 2.0, d, d));
			snapshot.restore();
			it.forward_char();
		}
		if line.line() >= end.line() || !line.forward_line() {
			break;
		}
	}
}

impl EditorView {
	/// After Undo and Redo: the caret goes behind what the step changed. The page had `old` before and has `new` now.
	pub(super) fn show_change(&self, old: &PythonEditor, new: &PythonEditor) {
		let text = |p: &PythonEditor| p.source.clone().unwrap_or_default();
		super::program::caret_to_change(&self.view, &text(old), &text(new));
	}

	/// The view of `py` on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId, py: &PythonEditor) -> EditorView {
		let buffer = gtk::TextBuffer::new(None);
		let view: gtk::TextView = glib::Object::builder::<ProgramText>()
			.property("buffer", &buffer)
			.property("monospace", true)
			.property("top-margin", 6)
			.property("left-margin", 6)
			.build()
			.upcast();
		colour_tags(&view);
		insert_program(&view, &mut buffer.start_iter(), py.source.as_deref().unwrap_or(""));
		buffer.set_enable_undo(false);
		colour(&view, model::python_tokens);
		// Drawn again (Undo): the caret stays where it was.
		let caret = tab
			.python
			.caret
			.take()
			.filter(|&(p, _)| p == pane)
			.map_or(0, |(_, c)| c);
		buffer.place_cursor(&buffer.iter_at_offset(caret));
		if caret > 0 {
			let v = view.downgrade();
			glib::idle_add_local_once(move || {
				if let Some(v) = v.upgrade() {
					v.scroll_mark_onscreen(&v.buffer().get_insert());
				}
			});
		}
		view.add_css_class("python-editor");
		view.add_css_class("python-text");
		view.update_property(&[gtk::accessible::Property::Label(&format!("Python Editor: {}", py.name))]);
		let header = gtk::Label::builder().label(&py.name).xalign(0.0).build();
		header.add_css_class("python-name");
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.append(&header);
		root.append(&gtk::ScrolledWindow::builder().child(&view).vexpand(true).build());
		let v = EditorView(Rc::new(EditorInner {
			root,
			header,
			view,
			buffer,
			tab: tab.downgrade(),
			pane,
			name: py.name.clone(),
			timer: RefCell::new(None),
			detached: Cell::new(false),
			last_search: RefCell::default(),
		}));
		super::notes::keep_xml_chars(&v.buffer);
		let weak = Rc::downgrade(&v.0);
		let pause: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
		let view = v.view.downgrade();
		v.buffer.connect_changed(move |_| {
			// Colour once typing pauses: tagging a long program at every key made typing lag.
			if let Some(id) = pause.take() {
				id.remove();
			}
			let (view, p) = (view.clone(), pause.clone());
			*pause.borrow_mut() = Some(glib::timeout_add_local_once(Duration::from_millis(150), move || {
				p.take();
				if let Some(v) = view.upgrade() {
					colour(&v, model::python_tokens);
				}
			}));
			if let Some(v) = weak.upgrade().map(EditorView) {
				v.header.set_label(&v.name);
				v.schedule_flush();
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.buffer.connect_cursor_position_notify(move |_| {
			if let Some(v) = weak.upgrade().filter(|v| v.header.label() != v.name) {
				v.header.set_label(&v.name);
			}
		});
		// An input method that composes a word takes Enter and Tab itself.
		let composing = super::im::composing(&v.view);
		// Before the text view, which would put a tab character in.
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&v.0);
		keys.connect_key_pressed(move |_, key, _, state| {
			if composing.get() {
				return glib::Propagation::Proceed;
			}
			let what = match key {
				gdk::Key::Return | gdk::Key::KP_Enter
					if !state.intersects(
						gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK,
					) =>
				{
					Some("new-line")
				}
				_ => edit_key(key, state),
			};
			match (weak.upgrade().map(EditorView), what) {
				(Some(v), Some(what)) if v.edit(what) => glib::Propagation::Stop,
				_ => glib::Propagation::Proceed,
			}
		});
		v.view.add_controller(keys);
		v
	}

	/// Tab selects the next empty snippet field after the caret, as in TI's editor **[TI]**.
	fn next_field(&self) -> bool {
		let b = &self.buffer;
		let mut at = b
			.selection_bounds()
			.map_or_else(|| b.iter_at_mark(&b.get_insert()), |(_, e)| e);
		while !at.is_end() {
			if at.paintable().and_downcast::<Field>().is_some() {
				let mut z = at;
				z.forward_char();
				b.select_range(&at, &z);
				self.view.scroll_to_mark(&b.get_insert(), 0.0, false, 0.0, 0.0);
				self.offer();
				return true;
			}
			at.forward_char();
		}
		false
	}

	/// The list of values for the selected snippet field, where TI has one: the value picked takes its place, and the
	/// next field is selected.
	fn offer(&self) {
		let Some((at, _)) = self.buffer.selection_bounds() else {
			return;
		};
		let Some(field) = at.paintable().and_downcast::<Field>() else {
			return;
		};
		let weak = Rc::downgrade(&self.0);
		let Some(pop) = choice_list(&self.root, field.imp().ch.get(), move |value| {
			let Some(v) = weak.upgrade().map(EditorView) else {
				return;
			};
			let replaced = v.buffer.delete_selection(true, true);
			v.buffer.insert_at_cursor(value);
			v.view.grab_focus();
			select_next(&v.view.clone(), replaced, move || {
				v.next_field();
			});
		}) else {
			return;
		};
		let v = self.clone();
		// Once the text is laid out: the field has its place then.
		glib::idle_add_local_once(move || {
			let r = v.view.iter_location(&v.buffer.iter_at_mark(&v.buffer.get_insert()));
			let (x, y) = v
				.view
				.buffer_to_window_coords(gtk::TextWindowType::Widget, r.x(), r.y());
			let at = graphene::Point::new(x as f32, y as f32);
			if let Some(at) = v.view.compute_point(&v.root, &at) {
				let (x, y) = (at.x() as i32, at.y() as i32);
				pop.set_pointing_to(Some(&gdk::Rectangle::new(x, y, r.width().max(1), r.height())));
			}
			pop.popup();
		});
	}

	/// Edit ▸ Find, Replace and Go to Line (TI's forms), Insert Line Above and Paste Line Below.
	fn edit_later(&self, what: &str) -> bool {
		let Some(win) = self
			.tab
			.upgrade()
			.and_then(|t| t.window())
			.map(|w| w.win.clone().upcast::<gtk::Window>())
		else {
			return false;
		};
		let v = self.clone();
		let what = what.to_owned();
		glib::spawn_future_local(async move {
			match what.as_str() {
				"goto" => super::textsearch::go_to_line(&win, &v.view).await,
				"paste-below" => {
					let Ok(Some(text)) = v.view.clipboard().read_text_future().await else {
						return;
					};
					if !text.is_empty() {
						v.flush();
						let b = &v.buffer;
						let mut at = b.iter_at_mark(&b.get_insert());
						if !at.ends_line() {
							at.forward_to_line_end();
						}
						b.insert(&mut at, &format!("\n{}", text.trim_end_matches('\n')));
						b.place_cursor(&at);
						v.view.grab_focus();
						v.flush();
					}
				}
				"rename" | "copy" => v.name_as(&win, what == "rename").await,
				"settings" => v.settings(&win).await,
				_ => v.search(&win, what == "replace").await,
			}
		});
		true
	}

	/// Actions ▸ Close: the editor goes, with its page if it stands there alone, and its program stays in the document
	/// for Open... The app stores a program as it is typed, so TI's question about unsaved changes has nothing to ask.
	fn close(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		self.flush();
		let file = tab.doc.borrow().file(&self.name).map(|f| f.data.clone());
		let keep = file.map(|data| Edit::SetFile {
			name: self.name.clone(),
			data: Some(data),
		});
		tab.remove_app("Close Program", keep);
		tab.focus_page();
	}

	/// Actions ▸ Settings...: the text size of Python pages in the view shown; the Handheld and the Computer view
	/// each have their own **\[TI\]**.
	async fn settings(&self, win: &gtk::Window) {
		let Some((tab, w)) = self.tab.upgrade().and_then(|t| Some((t.clone(), t.window()?))) else {
			return;
		};
		let handheld = tab.preview() == nspire_doc::PageSize::Handheld;
		let labels = TEXT_SIZES.map(|n| n.to_string());
		let sizes = gtk::DropDown::from_strings(&labels.each_ref().map(String::as_str));
		let now = w.config.borrow().python_text_size(handheld);
		let at = TEXT_SIZES.iter().position(|&n| n == now).unwrap_or(3);
		sizes.set_selected(u32::try_from(at).unwrap_or(3));
		if super::textsearch::form(win, "Settings", &[("Font Size", sizes.clone().upcast())], &[]).await
			&& let Some(&size) = TEXT_SIZES.get(sizes.selected() as usize)
		{
			w.config.borrow_mut().set_python_text_size(handheld, size);
			show_text_sizes(&w.config.borrow());
		}
	}

	/// Actions ▸ Rename... and Create Copy...: a name form (pyed 6), checked with TI's messages (pyed 8); the copy
	/// is a new editor page. The forms' titles are inferred from the menu items.
	async fn name_as(&self, win: &gtk::Window, rename: bool) {
		let Some(tab) = self.tab.upgrade() else { return };
		let stem = self.stem();
		let entry = gtk::Entry::builder().text(&stem).activates_default(true).build();
		let title = if rename { "Rename" } else { "Create Copy" };
		if !super::textsearch::form(win, title, &[("Name:", entry.clone().upcast())], &[]).await {
			return;
		}
		let text = entry.text();
		let name = text.trim().trim_end_matches(".py").to_owned();
		if name.is_empty() || rename && name == stem {
			return;
		}
		if let Some(e) = name_error(&tab, &name) {
			super::dialogs::error(win, e).await;
			return;
		}
		self.flush();
		if rename {
			tab.apply(Edit::Python {
				pane: self.pane,
				edit: PythonEdit::Rename(name),
			});
		} else {
			tab.insert_app(NewApp::PythonEditor {
				name,
				source: self.source(),
			});
		}
	}

	/// Find or Replace from the caret.
	async fn search(&self, win: &gtk::Window, replace: bool) {
		self.flush();
		if super::textsearch::run(win, &self.view, &self.last_search, replace).await {
			self.flush();
		}
	}

	/// Edit ▸ Indent, Dedent and Comment/Uncomment on the lines of the selection, else the caret's line; Go to Next
	/// Line: a new line under the caret's, at its indent; Insert Line Above: an empty line over the caret's
	/// **[TI]**; Enter (`new-line`), which indents. One undo step each.
	pub fn edit(&self, what: &str) -> bool {
		if !self.view.is_editable() {
			return false;
		}
		// TI greys Find and Replace, and Insert Line Above inserts nothing, in an empty program (ui-reference 12.11).
		if self.buffer.char_count() == 0 && matches!(what, "find" | "replace" | "line-above") {
			return true;
		}
		if matches!(
			what,
			"find" | "replace" | "goto" | "paste-below" | "rename" | "copy" | "settings"
		) {
			return self.edit_later(what);
		}
		if what == "tab" {
			return self.next_field() || self.edit("indent");
		}
		// Typing before it is a step of its own.
		self.flush();
		let b = &self.buffer;
		let caret = b.iter_at_mark(&b.get_insert());
		let (start, end) = b.selection_bounds().unwrap_or((caret, caret));
		let line = |n: i32| {
			let s = b.iter_at_line(n)?;
			let mut e = s;
			if !e.ends_line() {
				e.forward_to_line_end();
			}
			Some(b.slice(&s, &e, true).to_string())
		};
		if what == "new-line" {
			b.delete_selection(true, true);
			let mut at = b.iter_at_mark(&b.get_insert());
			let mut start = at;
			start.set_line_offset(0);
			let indent = next_indent(&b.slice(&start, &at, true));
			b.insert(&mut at, &format!("\n{indent}"));
		} else if what == "next-line" {
			let indent: String = line(caret.line())
				.unwrap_or_default()
				.chars()
				.take_while(|&c| c == ' ')
				.collect();
			let mut at = caret;
			if !at.ends_line() {
				at.forward_to_line_end();
			}
			b.insert(&mut at, &format!("\n{indent}"));
			b.place_cursor(&at);
		} else if what == "line-above" {
			let mut at = caret;
			at.set_line_offset(0);
			b.insert(&mut at, "\n");
			at.backward_char();
			b.place_cursor(&at);
		} else {
			let first = start.line();
			let last = if end.line() > first && end.starts_line() {
				end.line() - 1
			} else {
				end.line()
			};
			let lines: Vec<String> = (first..=last).filter_map(line).collect();
			let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
			let edits = crate::model::pymenu::line_edits(&lines, what);
			if edits.iter().all(Option::is_none) {
				return matches!(what, "indent" | "dedent" | "comment");
			}
			for (n, e) in (first..).zip(edits) {
				let Some((at, gone, put)) = e else { continue };
				let Some(mut a) = b.iter_at_line_offset(n, i32::try_from(at).unwrap_or(0)) else {
					continue;
				};
				let mut z = a;
				z.forward_chars(i32::try_from(gone).unwrap_or(0));
				b.delete(&mut a, &mut z);
				b.insert(&mut a, put);
			}
		}
		self.view.grab_focus();
		// A view not laid out yet would lose its first line.
		if self.view.height() > 0 {
			self.view.scroll_mark_onscreen(&b.get_insert());
		}
		self.flush();
		true
	}

	fn schedule_flush(&self) {
		if let Some(t) = self.timer.borrow_mut().take() {
			t.remove();
		}
		let weak = Rc::downgrade(&self.0);
		let id = glib::timeout_add_local_once(FLUSH_DELAY, move || {
			if let Some(v) = weak.upgrade() {
				v.timer.borrow_mut().take();
				EditorView(v.clone()).flush();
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

	/// The program text, each field as its character.
	pub fn source(&self) -> String {
		let (mut it, end) = self.buffer.bounds();
		let mut out = String::new();
		for c in self.buffer.slice(&it, &end, true).chars() {
			out.push(it.paintable().and_downcast::<Field>().map_or(c, |f| f.imp().ch.get()));
			it.forward_char();
		}
		out
	}

	/// Whether a change of the document's `file` that this view did not make (`origin`) leaves it out of date.
	pub fn stale(&self, file: &str, origin: Option<PaneId>) -> bool {
		self.name == file && origin != Some(self.pane)
	}

	/// The page is re-rendered: this view never stores again; a new view of its pane takes its caret.
	pub fn detach(&self) {
		self.detached.set(true);
		if let Some(tab) = self.tab.upgrade() {
			let b = &self.buffer;
			tab.python
				.caret
				.set(Some((self.pane, b.iter_at_mark(&b.get_insert()).offset())));
		}
		if let Some(t) = self.timer.borrow_mut().take() {
			t.remove();
		}
	}

	/// Store the program in the document when it changed.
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
		let text = self.source();
		let stored = match tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			Ok(App::PythonEditor(p)) => p.source.unwrap_or_default(),
			_ => return,
		};
		if stored != text {
			tab.apply_from(
				Edit::Python {
					pane: self.pane,
					edit: PythonEdit::SetSource(text),
				},
				Some(self.pane),
			);
		}
	}

	/// A snippet (`model::pymenu`) in place of the selection, its first field selected.
	pub fn insert_snippet(&self, template: &str) {
		if !self.view.is_editable() {
			return;
		}
		let b = &self.buffer;
		let replaced = b.delete_selection(true, true);
		let mut at = b.iter_at_mark(&b.get_insert());
		let mut line = at;
		line.set_line_offset(0);
		let indent: String = b.text(&line, &at, false).chars().take_while(|&c| c == ' ').collect();
		let (text, a, z) = crate::model::pymenu::snippet(template, &indent);
		let offset = at.offset();
		insert_program(&self.view, &mut at, &text);
		self.view.grab_focus();
		let v = self.clone();
		select_next(&self.view, replaced, move || {
			let b = &v.buffer;
			let iter = |n: usize| b.iter_at_offset(offset + i32::try_from(n).unwrap_or(0));
			b.select_range(&iter(a), &iter(z));
			// A view not laid out yet shows its top; scrolled before that it kept the first line out of view.
			if v.view.height() > 0 {
				v.view.scroll_to_mark(&b.get_insert(), 0.0, false, 0.0, 0.0);
			}
			v.offer();
		});
	}

	/// The program buffer (tests type through it).
	pub fn buffer(&self) -> gtk::TextBuffer {
		self.buffer.clone()
	}

	fn stem(&self) -> String {
		self.name.strip_suffix(".py").unwrap_or(&self.name).to_owned()
	}

	/// Run (Ctrl+R): store the program, go to the Shell page after it (adding one when there is none) and run it
	/// in a fresh interpreter.
	pub fn run(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		self.flush();
		if self.go_to_shell() {
			run(&tab, &self.stem(), &self.source());
		}
	}

	/// Run ▸ Check Syntax & Save (Ctrl+B): store the program and compile it without running it. The header says that it
	/// is saved until the text changes or the cursor moves; a syntax error is reported with its line, and the cursor goes to that line.
	pub fn check_syntax(&self) {
		let v = self.clone();
		glib::spawn_future_local(async move {
			let text = v.source();
			if v.checked().await && v.source() == text {
				v.header.set_label(&format!("{} saved successfully", v.name));
			}
		});
	}

	/// Store the program and compile it in an interpreter of its own; a syntax error is shown with its line and
	/// the cursor goes there. `true` when the program compiles.
	async fn checked(&self) -> bool {
		self.flush();
		let error = syntax_error(&self.stem(), &self.source()).await;
		let Some(w) = self.tab.upgrade().and_then(|t| t.window()) else {
			return false;
		};
		let Some((line, message)) = error else { return true };
		if let Some(at) = line {
			if let Some(it) = self.buffer.iter_at_line(at - 1) {
				self.buffer.place_cursor(&it);
				self.view
					.scroll_to_mark(&self.buffer.get_insert(), 0.0, false, 0.0, 0.0);
			}
			self.view.grab_focus();
		}
		super::dialogs::error(&w.win, &message).await;
		false
	}

	/// Run ▸ Go to Shell: the Shell page after the program, added when there is none. `false` when it cannot be
	/// added.
	pub fn go_to_shell(&self) -> bool {
		let Some(tab) = self.tab.upgrade() else { return false };
		self.flush();
		let next = PageId {
			problem: self.pane.problem,
			page: self.pane.page + 1,
		};
		let has_shell = tab
			.doc
			.borrow()
			.problem(next.problem)
			.and_then(|p| p.page(next.page))
			.is_ok_and(|pg| pg.kind() == Some(AppKind::PythonShell));
		if !has_shell
			&& !tab.apply(Edit::AddPage {
				at: next,
				app: Some(NewApp::PythonShell),
			}) {
			return false;
		}
		tab.go_to(next);
		true
	}
}

fn rgb(cr: &cairo::Context, c: nspire_python::Rgb) {
	cr.set_source_rgb(f64::from(c.r) / 255.0, f64::from(c.g) / 255.0, f64::from(c.b) / 255.0);
}

/// Strokes the path with `dashes`. Cairo works a dashed line through dash by dash, off the screen too, so of a path
/// that goes far outside only the pieces that show are stroked, each at its place in the pattern.
fn stroke(cr: &cairo::Context, dashes: &[f64]) -> Result<(), cairo::Error> {
	const FAR: f64 = 2000.0;
	let (x1, y1, x2, y2) = cr.path_extents()?;
	if dashes.is_empty() || (x1.min(y1) > -FAR && x2.max(y2) < FAR) {
		cr.set_dash(dashes, 0.0);
		return cr.stroke();
	}
	let path = cr.copy_path_flat()?;
	cr.new_path();
	let period: f64 = dashes.iter().sum();
	let (mut at, mut start, mut along) = ((0.0, 0.0), (0.0, 0.0), 0.0);
	for s in path.iter() {
		let to = match s {
			cairo::PathSegment::MoveTo(p) => {
				(at, start, along) = (p, p, 0.0);
				continue;
			}
			cairo::PathSegment::LineTo(p) => p,
			cairo::PathSegment::ClosePath => start,
			cairo::PathSegment::CurveTo(..) => continue,
		};
		let d: (f64, f64) = (to.0 - at.0, to.1 - at.1);
		let length = d.0.hypot(d.1);
		if let Some((a, b)) = on_screen(at, d) {
			cr.set_dash(dashes, (along + a * length) % period);
			cr.move_to(at.0 + a * d.0, at.1 + a * d.1);
			cr.line_to(at.0 + b * d.0, at.1 + b * d.1);
			cr.stroke()?;
		}
		along += length;
		at = to;
	}
	Ok(())
}

/// The part of the line from `at` along `d` that is on the drawing screen or just beside it, as fractions of `d`.
fn on_screen(at: (f64, f64), d: (f64, f64)) -> Option<(f64, f64)> {
	const MARGIN: f64 = 16.0;
	let (mut a, mut b) = (0.0_f64, 1.0_f64);
	for (at, d, size) in [(at.0, d.0, SCREEN_WIDTH), (at.1, d.1, SCREEN_HEIGHT)] {
		let (low, high) = (-MARGIN - at, f64::from(size) + MARGIN - at);
		if d == 0.0 {
			if low > 0.0 || high < 0.0 {
				return None;
			}
			continue;
		}
		let (t, u) = (low / d, high / d);
		a = a.max(t.min(u));
		b = b.min(t.max(u));
	}
	(a <= b).then_some((a, b))
}

fn paint(cr: &cairo::Context, shapes: &[Shape]) -> Result<(), cairo::Error> {
	let f = f64::from;
	// Outlines run through pixel centres.
	let p = |v: i32| f64::from(v) + 0.5;
	rgb(cr, nspire_python::Rgb::WHITE);
	cr.paint()?;
	cr.set_antialias(cairo::Antialias::None);
	cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
	cr.set_font_size(11.0);
	for s in shapes {
		rgb(cr, s.color);
		let width = f64::from(s.pen.0.pixels());
		cr.set_line_width(width);
		let dashes: &[f64] = match s.pen.1 {
			PenStyle::Solid => &[],
			PenStyle::Dotted => &[width, 2.0 * width],
			PenStyle::Dashed => &[3.0 * width, 2.0 * width],
		};
		// TI's lines end flat at the centres of their end pixels; a square cap makes a thin one cover both.
		cr.set_line_cap(if dashes.is_empty() && s.pen.0 == nspire_python::PenSize::Thin {
			cairo::LineCap::Square
		} else {
			cairo::LineCap::Butt
		});
		match &s.op {
			DrawOp::Line { x1, y1, x2, y2 } => {
				cr.move_to(p(*x1), p(*y1));
				cr.line_to(p(*x2), p(*y2));
				stroke(cr, dashes)?;
			}
			DrawOp::Rect { x, y, w, h } => {
				cr.rectangle(p(*x), p(*y), f(*w), f(*h));
				stroke(cr, dashes)?;
			}
			DrawOp::FillRect { x, y, w, h } => {
				cr.rectangle(f(*x), f(*y), f(*w), f(*h));
				cr.fill()?;
			}
			DrawOp::Circle { x, y, r } | DrawOp::FillCircle { x, y, r } => {
				cr.new_sub_path();
				cr.arc(p(*x), p(*y), f(*r), 0.0, std::f64::consts::TAU);
				if matches!(s.op, DrawOp::FillCircle { .. }) {
					cr.fill()?;
				} else {
					stroke(cr, dashes)?;
				}
			}
			DrawOp::Arc {
				x,
				y,
				w,
				h,
				start,
				span,
			}
			| DrawOp::FillArc {
				x,
				y,
				w,
				h,
				start,
				span,
			} => {
				if *w <= 0 || *h <= 0 {
					continue;
				}
				let fill = matches!(s.op, DrawOp::FillArc { .. });
				cr.save()?;
				cr.translate(f(*x) + f(*w) / 2.0, f(*y) + f(*h) / 2.0);
				cr.scale(f(*w) / 2.0, f(*h) / 2.0);
				cr.new_sub_path();
				if fill {
					cr.move_to(0.0, 0.0);
				}
				// Degrees count anticlockwise from 3 o'clock; the screen's y axis points down. One turn shows all
				// there is, and Cairo slows down with the square of the turns.
				let span = span.clamp(-360.0, 360.0);
				let (a, b) = (-start.to_radians(), -(start + span).to_radians());
				if span >= 0.0 {
					cr.arc_negative(0.0, 0.0, 1.0, a, b);
				} else {
					cr.arc(0.0, 0.0, 1.0, a, b);
				}
				if fill {
					cr.close_path();
				}
				cr.restore()?;
				if fill {
					cr.fill()?;
				} else {
					stroke(cr, dashes)?;
				}
			}
			DrawOp::Poly(points) | DrawOp::FillPoly(points) => {
				for (i, (x, y)) in points.iter().enumerate() {
					if i == 0 {
						cr.move_to(p(*x), p(*y));
					} else {
						cr.line_to(p(*x), p(*y));
					}
				}
				// An outline ends at its last point, as TI's does: a program repeats the first one to close it.
				if matches!(s.op, DrawOp::FillPoly(_)) {
					cr.fill()?;
				} else {
					stroke(cr, dashes)?;
				}
			}
			DrawOp::Text { x, y, text } => {
				cr.move_to(f(*x), f(*y));
				cr.show_text(text)?;
			}
			DrawOp::PlotXY { x, y, shape } => {
				for (dx, dy) in symbol(*shape) {
					cr.rectangle(f(*x) + f(dx), f(*y) + f(dy), 1.0, 1.0);
				}
				cr.fill()?;
			}
			DrawOp::Image {
				x,
				y,
				width,
				height,
				rgb,
			} => {
				let (Ok(w), Ok(h)) = (i32::try_from(*width), i32::try_from(*height)) else {
					continue;
				};
				if w == 0 || h == 0 {
					continue;
				}
				let stride = cairo::Format::Rgb24.stride_for_width(*width)?;
				let row_bytes = usize::try_from(stride).unwrap_or(0);
				let mut data = vec![0u8; row_bytes * *height as usize];
				for (row, src) in rgb.chunks(*width as usize * 3).enumerate() {
					for (col, px) in src.chunks(3).enumerate() {
						let at = row * row_bytes + col * 4;
						// Cairo's RGB24 pixel is a native-endian 0x00RRGGBB word.
						data[at..at + 4].copy_from_slice(&u32::from_be_bytes([0, px[0], px[1], px[2]]).to_ne_bytes());
					}
				}
				let image = cairo::ImageSurface::create_for_data(data, cairo::Format::Rgb24, w, h, stride)?;
				cr.set_source_surface(&image, f(*x), f(*y))?;
				cr.paint()?;
			}
			DrawOp::Clear(_) | DrawOp::SetColor(_) | DrawOp::SetPen(..) | DrawOp::UseBuffer | DrawOp::PaintBuffer => {}
		}
	}
	Ok(())
}

/// Most shapes the drawing screen keeps, and most bytes they may hold (images, long polygons); more are flattened
/// into one picture, so a program that draws without end neither slows down painting nor grows memory.
const MAX_SHAPES: usize = 4096;
const MAX_SHAPE_BYTES: usize = 16 << 20;

/// A batch of drawing applied to the screen.
pub fn draw(canvas: &mut Canvas, ops: &[DrawOp]) {
	canvas.apply(ops);
	canvas.compact(MAX_SHAPES, MAX_SHAPE_BYTES, picture);
}

/// The pixels of a `plot_xy` symbol around its centre, as TI draws them.
fn symbol(shape: u8) -> Vec<(i32, i32)> {
	// Half the width of the rows, from the middle one down.
	let half: &[i32] = match shape {
		1 | 2 | 5 | 6 => &[2, 2, 1],
		3 | 4 => &[1, 1],
		7 => &[0],
		8 | 9 => &[3, 3, 3, 2],
		10 | 11 => &[5, 5, 5, 4, 3, 2],
		_ => &[7, 7, 7, 7, 6, 6, 5, 3],
	};
	let inside = |x: i32, y: i32| half.get(y.unsigned_abs() as usize).is_some_and(|w| x.abs() <= *w);
	let shown = |x: i32, y: i32| match shape {
		5 => x.abs() == y.abs(),
		6 => x == 0 || y == 0,
		2 | 4 | 9 | 11 | 13 => {
			let edge = [(1, 0), (-1, 0), (0, 1), (0, -1)]
				.iter()
				.any(|(i, j)| !inside(x + i, y + j));
			edge && inside(x, y)
		}
		_ => inside(x, y),
	};
	let size = half[0];
	(-size..=size)
		.flat_map(|y| (-size..=size).map(move |x| (x, y)))
		.filter(|&(x, y)| shown(x, y))
		.collect()
}

/// Shapes as one screen-sized image.
fn picture(shapes: &[Shape]) -> Option<Shape> {
	let mut image = surface(shapes)?;
	let (w, h) = (SCREEN_WIDTH as usize, SCREEN_HEIGHT as usize);
	let stride = usize::try_from(image.stride()).ok()?;
	let data = image.data().ok()?;
	let mut rgb = Vec::with_capacity(w * h * 3);
	for row in data.chunks(stride).take(h) {
		for px in row.get(..w * 4)?.as_chunks::<4>().0 {
			let [_, r, g, b] = u32::from_ne_bytes(*px).to_be_bytes();
			rgb.extend([r, g, b]);
		}
	}
	Some(Shape {
		op: DrawOp::Image {
			x: 0,
			y: 0,
			width: SCREEN_WIDTH,
			height: SCREEN_HEIGHT,
			rgb: rgb.into(),
		},
		color: nspire_python::Rgb::BLACK,
		pen: (nspire_python::PenSize::Thin, PenStyle::Solid),
	})
}

/// The drawing screen as a 318 x 212 image.
pub fn render(canvas: &Canvas) -> Option<cairo::ImageSurface> {
	surface(canvas.shapes())
}

fn surface(shapes: &[Shape]) -> Option<cairo::ImageSurface> {
	let (w, h) = (SCREEN_WIDTH as i32, SCREEN_HEIGHT as i32);
	let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).ok()?;
	{
		let cr = cairo::Context::new(&surface).ok()?;
		// A cairo error stops painting; what was painted so far stays.
		let _ = paint(&cr, shapes);
	}
	surface.flush();
	Some(surface)
}

/// Where the screen sits in a `width` x `height` area: left, top and scale, centred at the handheld's proportions.
fn fit(width: i32, height: i32) -> (f64, f64, f64) {
	let (sw, sh) = (f64::from(SCREEN_WIDTH), f64::from(SCREEN_HEIGHT));
	let scale = (f64::from(width) / sw)
		.min(f64::from(height) / sh)
		.max(f64::MIN_POSITIVE);
	(
		(f64::from(width) - sw * scale) / 2.0,
		(f64::from(height) - sh * scale) / 2.0,
		scale,
	)
}

/// The screen pixel under a point of the area, `None` outside the screen.
fn to_screen(width: i32, height: i32, x: f64, y: f64) -> Option<(i32, i32)> {
	if width <= 0 || height <= 0 {
		return None;
	}
	let (left, top, scale) = fit(width, height);
	let (px, py) = (((x - left) / scale).floor(), ((y - top) / scale).floor());
	(px >= 0.0 && py >= 0.0 && px < f64::from(SCREEN_WIDTH) && py < f64::from(SCREEN_HEIGHT))
		.then_some((px as i32, py as i32))
}

/// A Python Shell pane. Clones share it.
#[derive(Clone)]
pub struct ShellView(Rc<ShellInner>);

/// Its widgets.
pub struct ShellInner {
	/// The pane's widget.
	pub root: gtk::Box,
	/// The input line.
	pub entry: gtk::Entry,
	/// `>>>` before the input line, `...` while a block is open.
	pub prompt: gtk::Label,
	/// The drawing screen, shown instead of the Shell while a program draws.
	pub screen: gtk::DrawingArea,
	stack: gtk::Stack,
	buffer: gtk::TextBuffer,
	view: gtk::TextView,
	scroll: gtk::ScrolledWindow,
}

impl std::ops::Deref for ShellView {
	type Target = ShellInner;

	fn deref(&self) -> &ShellInner {
		&self.0
	}
}

impl ShellView {
	/// The Shell of `tab` on `pane`.
	pub fn new(tab: &DocTab, _pane: PaneId) -> ShellView {
		let buffer = gtk::TextBuffer::new(None);
		let view = monospace_view(&buffer);
		view.set_editable(false);
		view.set_cursor_visible(false);
		// The end of a long error line is in sight, as on the handheld.
		view.set_wrap_mode(gtk::WrapMode::Char);
		view.add_css_class("python-shell");
		view.add_css_class("python-text");
		view.update_property(&[gtk::accessible::Property::Label("Python Shell")]);
		let scroll = gtk::ScrolledWindow::builder().child(&view).vexpand(true).build();
		let entry = gtk::Entry::builder().hexpand(true).has_frame(false).build();
		entry.add_css_class("monospace");
		entry.add_css_class("python-text");
		entry.update_property(&[gtk::accessible::Property::Label("Python Shell")]);
		let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		let prompt = gtk::Label::new(Some(">>>"));
		prompt.add_css_class("monospace");
		prompt.add_css_class("python-text");
		line.append(&prompt);
		line.append(&hinted(&entry));
		let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
		shell.append(&scroll);
		shell.append(&line);
		let screen = gtk::DrawingArea::builder()
			.focusable(true)
			.hexpand(true)
			.vexpand(true)
			.build();
		screen.update_property(&[gtk::accessible::Property::Label("Python drawing screen")]);
		let stack = gtk::Stack::new();
		stack.add_named(&shell, Some("shell"));
		stack.add_named(&screen, Some("screen"));
		stack.set_visible_child_name(if tab.python.drawing() { "screen" } else { "shell" });
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.append(&stack);
		let v = ShellView(Rc::new(ShellInner {
			root,
			entry,
			prompt,
			screen,
			stack,
			buffer,
			view,
			scroll,
		}));
		v.append(&tab.python.transcript());
		v.setup_screen(tab);
		let (weak, prompt) = (tab.downgrade(), v.prompt.downgrade());
		v.entry.connect_activate(move |e| {
			let (Some(tab), Some(prompt)) = (weak.upgrade(), prompt.upgrade()) else {
				return;
			};
			let line = e.text().to_string();
			e.set_text("");
			submit(&tab, &line);
			let open = !tab.python.block.borrow().is_empty();
			prompt.set_text(if open { "..." } else { ">>>" });
			if open {
				// The snippet's next line, else the indent the block goes on with.
				let queued = tab.python.queued.borrow_mut().pop_front();
				let next = queued.unwrap_or_else(|| next_indent(&line));
				fill(e, &next);
			}
		});
		// Capture phase: the entry's text field would take the keys a running program reads.
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let (weak, entry, shell) = (tab.downgrade(), v.entry.downgrade(), Rc::downgrade(&v.0));
		let composing = super::im::composing(&v.entry);
		keys.connect_key_pressed(move |_, key, _, state| {
			let (Some(tab), Some(entry), false) = (weak.upgrade(), entry.upgrade(), composing.get()) else {
				return glib::Propagation::Proceed;
			};
			if tab.python.running() {
				return if !tab.python.waiting.get() {
					program_key(&tab, key, state)
				} else if key == gdk::Key::F12 || key == gdk::Key::Escape {
					interrupt(&tab);
					glib::Propagation::Stop
				} else {
					glib::Propagation::Proceed
				};
			}
			let line = match key {
				gdk::Key::Up | gdk::Key::KP_Up => tab.python.inputs.borrow_mut().older().map(str::to_owned),
				gdk::Key::Down | gdk::Key::KP_Down => Some(tab.python.inputs.borrow_mut().newer().to_owned()),
				_ => {
					return match (shell.upgrade().map(ShellView), edit_key(key, state)) {
						(Some(s), Some(what)) if s.edit(what) => glib::Propagation::Stop,
						_ => glib::Propagation::Proceed,
					};
				}
			};
			if let Some(line) = line {
				entry.set_text(&line);
				entry.set_position(-1);
			}
			glib::Propagation::Stop
		});
		v.entry.add_controller(keys);
		v.setup_transcript(tab);
		v
	}

	/// The text above the input line is there to read and copy: what is typed after a click in it goes to the program
	/// that runs, else to the input line.
	fn setup_transcript(&self, tab: &DocTab) {
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let (weak, shell) = (tab.downgrade(), Rc::downgrade(&self.0));
		keys.connect_key_pressed(move |keys, key, _, state| {
			let (Some(tab), Some(s)) = (weak.upgrade(), shell.upgrade()) else {
				return glib::Propagation::Proceed;
			};
			if tab.python.running() && !tab.python.waiting.get() {
				return program_key(&tab, key, state);
			}
			let with = state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK);
			let ours = match key {
				gdk::Key::v | gdk::Key::V => !state.contains(gdk::ModifierType::ALT_MASK),
				gdk::Key::BackSpace | gdk::Key::Delete | gdk::Key::Return | gdk::Key::KP_Enter => !with,
				gdk::Key::Escape | gdk::Key::F12 => tab.python.running(),
				_ => !with && super::im::typed(key).is_some(),
			};
			if !ours {
				return glib::Propagation::Proceed;
			}
			s.entry.grab_focus_without_selecting();
			let field = s.entry.delegate().and_upcast::<gtk::Widget>();
			let typed = !with && super::im::typed(key).is_some() && keys.current_event().is_some();
			if !(typed && field.is_some_and(|f| keys.forward(&f)))
				&& let Some(win) = s.entry.root().and_downcast::<gtk::Window>()
			{
				super::keypad::press(&win, key, state);
			}
			glib::Propagation::Stop
		});
		self.view.add_controller(keys);
	}

	fn setup_screen(&self, tab: &DocTab) {
		let weak = tab.downgrade();
		self.screen.set_draw_func(move |_, cr, width, height| {
			let Some(image) = weak.upgrade().and_then(|t| render(&t.python.canvas.borrow())) else {
				return;
			};
			let (left, top, scale) = fit(width, height);
			cr.translate(left, top);
			cr.scale(scale, scale);
			if cr.set_source_surface(&image, 0.0, 0.0).is_ok() {
				cr.source().set_filter(cairo::Filter::Nearest);
				let _ = cr.paint();
			}
		});
		let keys = super::keypad::controller();
		let weak = tab.downgrade();
		keys.connect_key_pressed(move |_, key, _, state| {
			let Some(tab) = weak.upgrade() else {
				return glib::Propagation::Proceed;
			};
			if tab.python.running() {
				return program_key(&tab, key, state);
			}
			// The program has ended: a key brings the Shell back.
			if ti_key(key, state).is_some() {
				show_screen(&tab, false);
				return glib::Propagation::Stop;
			}
			glib::Propagation::Proceed
		});
		self.screen.add_controller(keys);
		let click = gtk::GestureClick::new();
		let area = self.screen.downgrade();
		click.connect_pressed(move |_, _, _, _| {
			if let Some(a) = area.upgrade() {
				a.grab_focus();
			}
		});
		self.screen.add_controller(click);
		let motion = gtk::EventControllerMotion::new();
		let (weak, area) = (tab.downgrade(), self.screen.downgrade());
		motion.connect_motion(move |_, x, y| {
			let (Some(tab), Some(a)) = (weak.upgrade(), area.upgrade()) else {
				return;
			};
			if let Some(s) = tab.python.session.borrow().as_ref() {
				s.set_mouse(to_screen(a.width(), a.height(), x, y));
			}
		});
		let weak = tab.downgrade();
		motion.connect_leave(move |_| {
			let Some(tab) = weak.upgrade() else { return };
			if let Some(s) = tab.python.session.borrow().as_ref() {
				s.set_mouse(None);
			}
		});
		self.screen.add_controller(motion);
	}

	/// Show the drawing screen (`on`) or the Shell, keeping the keyboard in the pane.
	fn show_screen(&self, on: bool) {
		let focused = self.root.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);
		self.stack.set_visible_child_name(if on { "screen" } else { "shell" });
		self.screen.queue_draw();
		if focused {
			self.focus();
		}
	}

	/// A snippet (`model::pymenu`) in place of the input line's selection, its first field selected. Its final
	/// line break is left out: Enter ends the line. Of a snippet of several lines the input line takes the first;
	/// Enter brings each next one, as the Shell takes a block line by line.
	pub fn insert_snippet(&self, tab: &DocTab, template: &str) {
		if !self.entry.is_editable() {
			return;
		}
		let indent: String = self.entry.text().chars().take_while(|&c| c == ' ').collect();
		let template = template.trim_end_matches(['\r', '\n']).replace("\r\n", "\r");
		let mut lines = template.split('\r');
		let (text, a, z) = crate::model::pymenu::snippet(lines.next().unwrap_or_default(), "");
		*tab.python.queued.borrow_mut() = lines
			.map(|l| format!("{indent}{}", crate::model::pymenu::snippet(l, "").0))
			.collect();
		let replaced = self.entry.selection_bounds().is_some();
		self.entry.delete_selection();
		let start = self.entry.position();
		let mut at = start;
		self.entry.insert_text(&text, &mut at);
		self.entry.grab_focus();
		let v = self.clone();
		select_next(&self.entry, replaced, move || {
			let n = |i: usize| start + i32::try_from(i).unwrap_or(0);
			v.entry.select_region(n(a), n(z));
			if a == z {
				v.entry.set_position(n(a));
			}
			v.offer();
		});
	}

	/// The list of values for the selected snippet field, as in the editor.
	fn offer(&self) {
		let e = &self.entry;
		let Some((a, z)) = e.selection_bounds() else { return };
		let Some(ch) = e
			.text()
			.chars()
			.nth(usize::try_from(a).unwrap_or(0))
			.filter(|_| z == a + 1)
		else {
			return;
		};
		let weak = Rc::downgrade(&self.0);
		let Some(pop) = choice_list(e, ch, move |value| {
			let Some(v) = weak.upgrade().map(ShellView) else { return };
			let mut at = a;
			v.entry.delete_text(a, a + 1);
			v.entry.insert_text(value, &mut at);
			v.entry.grab_focus_without_selecting();
			v.entry.set_position(at);
			select_next(&v.entry.clone(), true, move || {
				v.next_field();
			});
		}) else {
			return;
		};
		// The line gets the keys back with all of it selected: a field left without a value is selected again.
		let weak = Rc::downgrade(&self.0);
		pop.connect_closed(move |_| {
			let weak = weak.clone();
			glib::idle_add_local_once(move || {
				let Some(v) = weak.upgrade().map(ShellView) else { return };
				if v.entry.text().chars().nth(usize::try_from(a).unwrap_or(0)) == Some(ch) {
					v.entry.select_region(a, z);
				}
			});
		});
		let Some(text) = e.delegate().and_downcast::<gtk::Text>() else {
			return;
		};
		let (at, _) = text.compute_cursor_extents(usize::try_from(z).unwrap_or(0));
		pop.set_pointing_to(Some(&gdk::Rectangle::new(
			at.x() as i32,
			at.y() as i32,
			1,
			at.height() as i32,
		)));
		pop.popup();
	}

	/// Tab selects the next empty snippet field after the caret.
	fn next_field(&self) -> bool {
		let e = &self.entry;
		let from = e.selection_bounds().map_or_else(|| e.position(), |(_, z)| z);
		let field = e
			.text()
			.chars()
			.skip(usize::try_from(from).unwrap_or(0))
			.position(crate::model::pymenu::is_field);
		let Some(i) = field else { return false };
		let at = from + i32::try_from(i).unwrap_or(0);
		e.select_region(at, at + 1);
		self.offer();
		true
	}

	/// Edit ▸ Indent, Dedent and Comment/Uncomment on the input line; Beginning and End of Line; Jump to Top and
	/// Bottom of the transcript. `false` for an item the Shell does not have.
	pub fn edit(&self, what: &str) -> bool {
		let e = &self.entry;
		match what {
			"line-start" | "line-end" => {
				e.grab_focus_without_selecting();
				e.set_position(if what == "line-start" { 0 } else { -1 });
			}
			"top" => self.scroll.vadjustment().set_value(0.0),
			"bottom" => self.scroll_to_end(),
			"tab" => return self.next_field() || self.edit("indent"),
			"indent" | "dedent" | "comment" => {
				if !e.is_editable() {
					return false;
				}
				let text = e.text();
				if let Some(Some((at, gone, put))) = crate::model::pymenu::line_edits(&[&text], what).pop() {
					let caret = e.position();
					let (at, gone) = (i32::try_from(at).unwrap_or(0), i32::try_from(gone).unwrap_or(0));
					e.delete_text(at, at + gone);
					let mut end = at;
					e.insert_text(put, &mut end);
					e.grab_focus_without_selecting();
					e.set_position(if caret >= at + gone {
						caret - gone + (end - at)
					} else {
						end
					});
				}
			}
			_ => return false,
		}
		true
	}

	/// Give the keyboard to the input line, or to the drawing screen while it shows.
	pub fn focus(&self) {
		if self.stack.visible_child_name().as_deref() == Some("screen") {
			self.screen.grab_focus();
		} else {
			self.entry.grab_focus();
		}
	}

	/// Whether the drawing screen is showing.
	pub fn showing_screen(&self) -> bool {
		self.stack.visible_child_name().as_deref() == Some("screen")
	}

	fn append(&self, text: &str) {
		let start = self.buffer.char_count();
		insert_program(&self.view, &mut self.buffer.end_iter(), text);
		// A line that wraps gets no hyphen: the program did not print one.
		let plain = self
			.buffer
			.tag_table()
			.lookup("output")
			.or_else(|| self.buffer.create_tag(Some("output"), &[("insert-hyphens", &false)]));
		if let Some(t) = plain {
			let start = self.buffer.iter_at_offset(start);
			self.buffer.apply_tag(&t, &start, &self.buffer.end_iter());
		}
		self.scroll_to_end();
	}

	fn scroll_to_end(&self) {
		let adj = self.scroll.vadjustment();
		glib::idle_add_local_once(move || adj.set_value(adj.upper()));
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_python::Rgb;

	#[test]
	fn a_new_line_keeps_the_indent_and_a_colon_adds_to_it() {
		let of = |line| next_indent(line).len();
		assert_eq!([of(""), of("a=1"), of("def f(v):"), of("  for i in v: ")], [0, 0, 2, 4]);
		assert_eq!([of("    x+=1"), of("  "), of("d={1:2}")], [4, 2, 0]);
		assert_eq!([of("if é: # each"), of("x='a:#'"), of("a=1 # b:")], [2, 0, 0]);
	}

	fn pixel(image: &mut cairo::ImageSurface, x: usize, y: usize) -> (u8, u8, u8) {
		let stride = usize::try_from(image.stride()).unwrap();
		let data = image.data().unwrap();
		let word = u32::from_ne_bytes(data[y * stride + x * 4..y * stride + x * 4 + 4].try_into().unwrap());
		let [_, r, g, b] = word.to_be_bytes();
		(r, g, b)
	}

	#[test]
	fn syntax_colours_are_easy_to_read_on_light_and_dark_pages() {
		let light = |hex: &str| {
			let c = gdk::RGBA::parse(hex).unwrap();
			let part = |v: f32| {
				if v <= 0.03928 {
					v / 12.92
				} else {
					((v + 0.055) / 1.055).powf(2.4)
				}
			};
			0.2126 * part(c.red()) + 0.7152 * part(c.green()) + 0.0722 * part(c.blue())
		};
		for (name, on_light, on_dark) in COLOURS {
			let on_paper = 1.05 / (light(on_light) + 0.05);
			let at_night = (light(on_dark) + 0.05) / (light("#2d2d2d") + 0.05);
			assert!(on_paper >= 4.5 && at_night >= 4.5, "{name}: {on_paper} {at_night}");
		}
	}

	#[test]
	fn renders_shapes_at_screen_pixels() {
		let mut canvas = Canvas::new();
		canvas.apply(&[
			DrawOp::SetColor(Rgb { r: 255, g: 0, b: 0 }),
			DrawOp::FillRect {
				x: 10,
				y: 20,
				w: 5,
				h: 4,
			},
			DrawOp::SetColor(Rgb { r: 0, g: 0, b: 255 }),
			DrawOp::Line {
				x1: 0,
				y1: 211,
				x2: 317,
				y2: 211,
			},
			DrawOp::Image {
				x: 100,
				y: 100,
				width: 2,
				height: 1,
				rgb: vec![1, 2, 3, 40, 50, 60].into(),
			},
			DrawOp::FillArc {
				x: 200,
				y: 0,
				w: 0,
				h: 10,
				start: 0.0,
				span: 90.0,
			},
		]);
		let mut image = render(&canvas).unwrap();
		assert_eq!((image.width(), image.height()), (318, 212));
		assert_eq!(pixel(&mut image, 10, 20), (255, 0, 0));
		assert_eq!(pixel(&mut image, 14, 23), (255, 0, 0));
		assert_eq!(pixel(&mut image, 15, 23), (255, 255, 255));
		assert_eq!(pixel(&mut image, 317, 211), (0, 0, 255));
		assert_eq!(pixel(&mut image, 101, 100), (40, 50, 60));
		assert_eq!(pixel(&mut image, 0, 0), (255, 255, 255));
	}

	/// The rows of `w` x `h` pixels from (x, y), `#` where one is painted.
	fn picture(ops: &[DrawOp], (x, y): (usize, usize), (w, h): (usize, usize)) -> Vec<String> {
		let mut canvas = Canvas::new();
		canvas.apply(ops);
		let mut image = render(&canvas).unwrap();
		let mut row = |y| {
			(x..x + w)
				.map(|x| {
					if pixel(&mut image, x, y) == (255, 255, 255) {
						'.'
					} else {
						'#'
					}
				})
				.collect()
		};
		(y..y + h).map(&mut row).collect()
	}

	#[test]
	fn a_polygon_outline_ends_at_its_last_point() {
		let points = vec![(10, 10), (30, 10), (30, 30)];
		let row = |op| picture(&[op], (10, 20), (21, 1)).concat();
		assert_eq!(row(DrawOp::Poly(points.clone())), "....................#");
		assert_eq!(row(DrawOp::FillPoly(points)).matches('#').count(), 10);
	}

	/// Pens are 1, 3 and 5 pixels wide; dots are as long as the pen is wide, dashes three times that, gaps twice.
	#[test]
	fn pens_have_the_widths_and_dashes_of_the_handheld() {
		use nspire_python::PenSize;
		let line = |size, style| {
			let line = DrawOp::Line {
				x1: 10,
				y1: 20,
				x2: 60,
				y2: 20,
			};
			picture(&[DrawOp::SetPen(size, style), line], (10, 16), (30, 9))
		};
		for (size, width) in [(PenSize::Thin, 1), (PenSize::Medium, 3), (PenSize::Thick, 5)] {
			for (style, on, off) in [
				(PenStyle::Solid, 30, 0),
				(PenStyle::Dotted, width, 2 * width),
				(PenStyle::Dashed, 3 * width, 2 * width),
			] {
				let rows = line(size, style);
				let painted: Vec<_> = rows.iter().filter(|r| r.contains('#')).collect();
				assert_eq!(painted.len(), width, "{size:?} {style:?}: {rows:#?}");
				let period = format!("{}{}", "#".repeat(on), ".".repeat(off));
				let want: String = period.chars().cycle().take(30).collect();
				// Which of its two end pixels a flat line paints is a rounding.
				assert!(
					painted.iter().all(|r| **r == want || r[1..] == want[..29]),
					"{size:?} {style:?}: {rows:#?}"
				);
			}
		}
	}

	#[test]
	fn arcs_turn_anticlockwise_from_three_o_clock() {
		let mut canvas = Canvas::new();
		canvas.apply(&[DrawOp::FillArc {
			x: 0,
			y: 0,
			w: 100,
			h: 100,
			start: 0.0,
			span: 90.0,
		}]);
		let mut image = render(&canvas).unwrap();
		assert_eq!(pixel(&mut image, 75, 25), (0, 0, 0), "upper right quarter");
		assert_eq!(pixel(&mut image, 75, 75), (255, 255, 255));
		assert_eq!(pixel(&mut image, 25, 25), (255, 255, 255));
	}

	#[test]
	fn arcs_past_a_full_turn_paint_one_ellipse() {
		// Cairo's time grows with the square of the turns: a span of 1e9 degrees kept the screen busy for minutes.
		let arcs = |span: f64| {
			let mut canvas = Canvas::new();
			canvas.apply(&[
				DrawOp::Arc {
					x: 10,
					y: 10,
					w: 100,
					h: 60,
					start: 30.0,
					span,
				},
				DrawOp::FillArc {
					x: 150,
					y: 10,
					w: 100,
					h: 60,
					start: 30.0,
					span: -span,
				},
			]);
			let mut image = render(&canvas).unwrap();
			let stride = usize::try_from(image.stride()).unwrap();
			image.data().unwrap()[..stride * 212].to_vec()
		};
		let start = nspire_test::CpuInstant::now();
		let many = arcs(3.6e6);
		assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
		assert!(many == arcs(360.0), "the same pixels as one turn");
	}

	#[test]
	fn dashes_off_the_screen_cost_nothing() {
		let image = |op: DrawOp, n: usize| {
			let mut canvas = Canvas::new();
			canvas.apply(&[DrawOp::SetPen(nspire_python::PenSize::Thin, PenStyle::Dashed)]);
			canvas.apply(&vec![op; n]);
			render(&canvas).unwrap()
		};
		let line = |x1: i32, x2: i32| DrawOp::Line { x1, y1: 50, x2, y2: 50 };
		let (mut far, mut near) = (image(line(-7000, 7000), 1), image(line(0, 700), 1));
		let row = |i: &mut cairo::ImageSurface| (0..318).map(|x| pixel(i, x, 50)).collect::<Vec<_>>();
		assert_eq!(row(&mut far), row(&mut near), "the dashes keep their places");
		// A circle this large took 1.4 s, on each paint.
		let start = nspire_test::CpuInstant::now();
		let circle = DrawOp::Circle {
			x: 8_000_159,
			y: 106,
			r: 8_000_000,
		};
		let mut edge = image(circle, 20);
		assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
		let black = (0..212).filter(|&y| pixel(&mut edge, 159, y) == (0, 0, 0)).count();
		assert!((90..=150).contains(&black), "{black} of 212 pixels of a dashed edge");
	}

	#[test]
	fn endless_drawing_keeps_a_bounded_screen() {
		// A program that never clears (erasing by drawing over) would otherwise make every repaint slower.
		let dot = |i: i32| DrawOp::FillRect {
			x: i % 318,
			y: i / 318 % 212,
			w: 1,
			h: 1,
		};
		let mut canvas = Canvas::new();
		draw(&mut canvas, &[DrawOp::SetColor(Rgb { r: 0, g: 128, b: 0 })]);
		for batch in 0..30 {
			let ops: Vec<DrawOp> = (batch * 1000..batch * 1000 + 1000).map(dot).collect();
			draw(&mut canvas, &ops);
		}
		draw(&mut canvas, &[DrawOp::UseBuffer]);
		for batch in 0..10 {
			draw(
				&mut canvas,
				&(batch * 1000..batch * 1000 + 1000)
					.map(|i| dot(i + 40_000))
					.collect::<Vec<_>>(),
			);
		}
		assert!(canvas.shapes().len() <= MAX_SHAPES, "{} shapes", canvas.shapes().len());
		let mut image = render(&canvas).unwrap();
		assert_eq!(pixel(&mut image, 0, 0), (0, 128, 0), "the first dot");
		assert_eq!(pixel(&mut image, 29_999 % 318, 29_999 / 318), (0, 128, 0), "the last");
		assert_eq!(pixel(&mut image, 30_000 % 318, 30_000 / 318), (255, 255, 255));
		draw(&mut canvas, &[DrawOp::PaintBuffer]);
		assert!(canvas.shapes().len() <= MAX_SHAPES + 1, "the buffer is bounded too");
		let mut image = render(&canvas).unwrap();
		assert_eq!(pixel(&mut image, 49_999 % 318, 49_999 / 318), (0, 128, 0));
	}

	#[test]
	fn pointer_maps_to_screen_pixels() {
		// 636 x 424 is the screen at twice its size; 100 px of margin left and right.
		assert_eq!(to_screen(636, 424, 0.0, 0.0), Some((0, 0)));
		assert_eq!(to_screen(636, 424, 635.9, 423.9), Some((317, 211)));
		assert_eq!(to_screen(636, 424, 636.0, 10.0), None);
		assert_eq!(to_screen(836, 424, 99.0, 10.0), None);
		assert_eq!(to_screen(836, 424, 102.0, 10.0), Some((1, 5)));
		assert_eq!(to_screen(0, 0, 0.0, 0.0), None);
	}

	#[test]
	fn shell_recall_walks_earlier_commands() {
		let mut r = Recall::default();
		assert_eq!(r.older(), None);
		assert_eq!(r.newer(), "");
		for line in ["a = 1", "a = 1", "  ", "print(a)"] {
			r.push(line);
		}
		assert_eq!(r.older(), Some("print(a)"));
		assert_eq!(r.older(), Some("a = 1"));
		assert_eq!(r.older(), Some("a = 1"), "the first stays");
		assert_eq!(r.newer(), "print(a)");
		assert_eq!(r.newer(), "");
		assert_eq!(r.newer(), "");
		r.push("b");
		assert_eq!(r.older(), Some("b"));
	}

	#[test]
	fn host_values_from_a_program_are_bounded() {
		let mut log = "ab\n".repeat(MAX_LOG / 3);
		assert!(!trim_log(&mut log));
		log.push_str("ab\nab\n");
		assert!(trim_log(&mut log));
		assert!(
			log.len() <= MAX_LOG / 2 && log.starts_with("ab\n"),
			"a line start: {:?}",
			&log[..4]
		);
		let mut long = "é".repeat(MAX_LOG);
		assert!(trim_log(&mut long) && long.starts_with('é'));
		assert_eq!(
			ti_number(&Value::BigInt("9".repeat(MAX_DIGITS))).map(|s| s.len()),
			Some(MAX_DIGITS)
		);
		assert_eq!(ti_number(&Value::BigInt("9".repeat(MAX_DIGITS + 1))), None);
		// Wire coordinates at the ends of i32 paint without overflow.
		let mut c = Canvas::new();
		draw(
			&mut c,
			&[DrawOp::PlotXY {
				x: i32::MIN,
				y: i32::MAX,
				shape: 1,
			}],
		);
		assert!(render(&c).is_some());
	}

	/// A float of a program reaches the document as the same number, and back.
	#[test]
	fn floats_keep_their_value_in_the_document() {
		let s = DisplaySettings::default();
		for f in [
			0.0,
			0.5,
			-2.0,
			1e-5,
			9.9e-6,
			1e-7,
			-1e-7,
			2.5e-6,
			1e15,
			1e16,
			-1.5e16,
			6.022e23,
			1.23456789e-10,
			1e300,
			-3e-300,
		] {
			let text = ti_number(&Value::Float(f)).expect("a number");
			let node = nspire_math::parse(&text).expect("TI's own text");
			let Ok(TiValue::Number(n)) = decimal_value(&node, &s) else {
				panic!("{text} is no number")
			};
			assert_eq!(n.to_f64(), f, "{text}");
			assert_eq!(number(&text, &s), Some(Value::Float(f)), "{text}");
		}
		assert_eq!(ti_number(&Value::Float(1e-7)).as_deref(), Some("1.\u{F000}\u{2212}7"));
		assert_eq!(ti_number(&Value::Float(f64::INFINITY)), None);
		assert_eq!(ti_number(&Value::Float(f64::NAN)), None);
	}

	#[test]
	fn exact_values_are_recalled_as_decimals() {
		let s = DisplaySettings::default();
		assert_eq!(number("5", &s), Some(Value::Int(5)));
		assert_eq!(number("\u{2212}5/2", &s), Some(Value::Float(-2.5)));
		assert_eq!(
			numbers("{1/2,3,root(8,3)}", &s),
			Some(vec![Value::Float(0.5), Value::Int(3), Value::Float(2.0)])
		);
		assert_eq!(numbers("{}", &s), Some(Vec::new()));
		assert_eq!(numbers("{1,\"a\"}", &s), None);
		assert_eq!(number("x+1", &s), None);
	}

	#[test]
	fn plot_symbols_are_tis() {
		// Sampled from TI's screen: 1 filled and 2 open circle, 4 open square, 5 ×, 6 +, 11 a wider circle.
		let rows = |shape| {
			let p = symbol(shape);
			let n = p.iter().map(|(x, _)| *x).max().unwrap();
			let row = |y| {
				(-n..=n)
					.map(|x| if p.contains(&(x, y)) { '#' } else { '.' })
					.collect::<String>()
			};
			(-n..=n).map(row).collect::<Vec<_>>()
		};
		assert_eq!(rows(1), [".###.", "#####", "#####", "#####", ".###."]);
		assert_eq!(rows(2), [".###.", "#...#", "#...#", "#...#", ".###."]);
		assert_eq!(rows(4), ["###", "#.#", "###"]);
		assert_eq!(rows(5), ["#...#", ".#.#.", "..#..", ".#.#.", "#...#"]);
		assert_eq!(rows(6), ["..#..", "..#..", "#####", "..#..", "..#.."]);
		assert_eq!(rows(7), ["#"]);
		assert_eq!(rows(11)[0], "...#####...");
		assert_eq!(rows(11)[5], "#.........#");
		assert_eq!(symbol(12).len(), 7 * 15 + 4 * 13 + 2 * 11 + 2 * 7);
	}

	#[test]
	fn keys_get_ti_names() {
		let none = gdk::ModifierType::empty();
		assert_eq!(ti_key(gdk::Key::Escape, none).as_deref(), Some("esc"));
		assert_eq!(ti_key(gdk::Key::Return, none).as_deref(), Some("enter"));
		assert_eq!(ti_key(gdk::Key::Left, none).as_deref(), Some("left"));
		assert_eq!(ti_key(gdk::Key::_5, none).as_deref(), Some("5"));
		assert_eq!(ti_key(gdk::Key::A, gdk::ModifierType::SHIFT_MASK).as_deref(), Some("A"));
		assert_eq!(ti_key(gdk::Key::r, gdk::ModifierType::CONTROL_MASK), None);
		assert_eq!(ti_key(gdk::Key::Shift_L, none), None);
		assert_eq!(ti_key(gdk::Key::F12, none), None);
	}
}
