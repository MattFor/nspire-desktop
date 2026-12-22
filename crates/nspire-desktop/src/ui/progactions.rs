//! The Program Editor's Actions that reach other programs: New..., Open..., Import..., View..., Create Copy...,
//! Go Back and Close. The Calculator's menu and Insert ▸ Program Editor have the first four too. Fields, messages
//! and proposals are TI's (`phoenix/pged` strings and code).

use gtk::prelude::*;
use nspire_doc::apps::{App, AppKind, Program, ProgramEdit};
use nspire_doc::sym::{self, VarKind, Variable};
use nspire_doc::{Document, Edit, NewApp, PaneId};
use nspire_math::{BlockKind, LibraryAccess, name_key};

use super::dialogs;
use super::editor::DocTab;
use super::program::{self, ProgramView};

/// Where an editor was opened from, for Go Back: the pane, and its program when that was an editor too.
pub type From = (PaneId, Option<String>);

/// The menu items that work without a Program Editor on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
	/// New...
	New,
	/// Open...
	Open,
	/// Import...
	Import,
	/// View...
	View,
}

/// Runs a menu item.
pub async fn run(tab: DocTab, what: What) {
	let Some(win) = tab.window().map(|w| w.win.clone().upcast::<gtk::Window>()) else {
		return;
	};
	tab.flush();
	match what {
		What::View => view(&tab, &win).await,
		_ if tab.is_read_only() => {}
		What::New => new(&tab, &win).await,
		What::Open => open_list(&tab),
		What::Import => import(&tab, &win).await,
	}
}

/// The functions and programs of a problem by name.
fn programs(tab: &DocTab) -> Vec<Variable> {
	let problem = tab.page().problem;
	let mut all = tab
		.doc
		.borrow()
		.problem(problem)
		.map(|p| p.variables())
		.unwrap_or_default();
	all.retain(is_program);
	all.sort_by_key(|v| v.name.to_lowercase());
	all
}

fn is_program(v: &Variable) -> bool {
	matches!(v.kind, VarKind::Function | VarKind::Program)
}

fn block_kind(v: &Variable) -> BlockKind {
	if v.kind == VarKind::Function {
		BlockKind::Func
	} else {
		BlockKind::Prgm
	}
}

/// The Program Editor of `name` in a problem.
fn editor_of(doc: &Document, problem: usize, name: &str) -> Option<PaneId> {
	let problem = doc.problem(problem).ok()?;
	let mut panes = problem.pages().flat_map(|p| p.panes().collect::<Vec<_>>());
	panes
		.find(|p| {
			p.kind() == AppKind::ProgramEditor
				&& matches!(p.app(), Ok(App::Program(e)) if sym::same_name(&e.name, name))
		})
		.map(|p| p.id())
}

fn program_at(doc: &Document, pane: PaneId) -> Option<Program> {
	match doc.pane(pane).and_then(|p| p.app()) {
		Ok(App::Program(p)) => Some(p),
		_ => None,
	}
}

/// The stored variable of a program is locked.
pub fn is_locked(doc: &Document, problem: usize, name: &str) -> bool {
	doc.problem(problem)
		.ok()
		.and_then(|p| p.variable(name))
		.is_some_and(|v| v.is_locked())
}

fn taken(tab: &DocTab, name: &str) -> bool {
	let problem = tab.page().problem;
	tab.doc
		.borrow()
		.problem(problem)
		.is_ok_and(|p| p.variable(name).is_some())
}

/// Shows an application that is already in the document.
fn show(tab: &DocTab, pane: PaneId) {
	tab.go_to(pane.page_id());
	tab.set_active(pane.pane);
	tab.focus_page();
}

/// A new Program Editor for `name` on the page, with the edits `more` makes for it. `false` when the document
/// refused it.
fn add(tab: &DocTab, name: &str, kind: BlockKind, label: &str, more: impl FnOnce(PaneId) -> Vec<Edit>) -> bool {
	let from = here(tab);
	let app = NewApp::Program {
		name: name.to_owned(),
		kind,
	};
	if !tab.add_beside(app, label, more) {
		return false;
	}
	remember(tab, name, from);
	tab.focus_page();
	true
}

/// The same for the stored function or program `v`.
fn add_stored(tab: &DocTab, v: &Variable, label: &str, set: bool) {
	add(tab, &v.name, block_kind(v), label, |pane| {
		let store = set.then(|| Edit::SetVariable {
			problem: pane.problem,
			variable: v.clone(),
		});
		let load = Edit::Program {
			pane,
			edit: ProgramEdit::Load,
		};
		store.into_iter().chain([load]).collect()
	});
}

fn here(tab: &DocTab) -> From {
	let pane = tab.active_pane();
	(pane, program_at(&tab.doc.borrow(), pane).map(|p| p.name))
}

fn remember(tab: &DocTab, name: &str, from: From) {
	let own = from.1.as_deref().is_some_and(|n| sym::same_name(n, name));
	if !own && tab.doc.borrow().pane(from.0).is_ok() {
		let key = (from.0.problem, name_key(name));
		tab.program_back.borrow_mut().insert(key, from);
	}
	tab.refresh_window();
}

/// Go Back follows a renamed program.
pub fn renamed(tab: &DocTab, problem: usize, old: &str, new: &str) {
	let mut all = tab.program_back.borrow_mut();
	if let Some(from) = all.remove(&(problem, name_key(old))) {
		all.insert((problem, name_key(new)), from);
	}
}

/// The pane the active editor was opened from, while it is still there.
fn back(tab: &DocTab) -> Option<PaneId> {
	// The window asks after each edit, and to read a long program takes time.
	if tab.program_back.borrow().is_empty() {
		return None;
	}
	let pane = tab.active_pane();
	let doc = tab.doc.borrow();
	let name = name_key(&program_at(&doc, pane)?.name);
	let (from, program) = tab.program_back.borrow().get(&(pane.problem, name)).cloned()?;
	match program {
		Some(p) => editor_of(&doc, pane.problem, &p),
		None => doc
			.pane(from)
			.is_ok_and(|p| p.kind() != AppKind::ProgramEditor)
			.then_some(from),
	}
}

/// Whether Go Back has a place to go to.
pub fn can_go_back(tab: &DocTab) -> bool {
	back(tab).is_some()
}

/// Go Back: to the application the editor was opened from.
pub fn go_back(tab: &DocTab) {
	if let Some(pane) = back(tab) {
		show(tab, pane);
	}
}

/// Opens the stored `v` for editing, or shows the editor that has it.
fn open(tab: &DocTab, v: &Variable) {
	let from = here(tab);
	let editor = editor_of(&tab.doc.borrow(), from.0.problem, &v.name);
	if let Some(pane) = editor {
		show(tab, pane);
		remember(tab, &v.name, from);
	} else {
		add_stored(tab, v, "Open Program", false);
	}
}

/// The function or program `name` stopped at a body line (from 0) of an entry of the Calculator `calc`: TI's `Error`
/// with View and Edit, which show that line. A definition that is local to a program has neither.
pub fn failed(tab: &DocTab, calc: PaneId, name: &str, line: usize, message: &str) {
	let Some(win) = tab.window().map(|w| w.win.clone().upcast::<gtk::Window>()) else {
		return;
	};
	// The history has the error too.
	if tab.page() != calc.page_id() {
		return;
	}
	let message = message.strip_prefix("Error: ").unwrap_or(message).to_owned();
	let own = programs(tab).into_iter().find(|v| sym::same_name(&v.name, name));
	let editable = own.is_some() && !tab.is_read_only();
	let library = || {
		let mut all = crate::libraries::objects().into_iter();
		all.find(|o| sym::same_name(&o.qualified_name(), name))
			.map(|o| o.variable)
	};
	let Some(v) = own.or_else(library) else {
		return dialogs::show_error(&win, message);
	};
	let tab = tab.clone();
	gtk::glib::spawn_future_local(async move {
		let buttons: &[&str] = if editable {
			&["View", "Edit", "Cancel"]
		} else {
			&["View", "Cancel"]
		};
		let edit = match dialogs::ask(&win, "Error", &message, buttons, 0).await {
			Some(0) => confirm(&win, &v.name, &viewer(&v, line), ("Edit", editable)).await,
			Some(1) => editable,
			_ => false,
		};
		if edit {
			open(&tab, &v);
			if let Some(e) = tab.program_view().0 {
				e.go_to(line);
			}
		}
	});
}

/// Open...: TI's list of the problem's functions and programs, over the middle of the page.
fn open_list(tab: &DocTab) {
	let all = programs(tab);
	if all.is_empty() {
		if let Some(w) = tab.window() {
			dialogs::show_error(w.win.upcast_ref(), "No functions or programs found.".into());
		}
		return;
	}
	let list = gtk::ListBox::new();
	list.set_widget_name("program-list");
	for v in &all {
		let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
		let kind = match block_kind(v) {
			BlockKind::Func => "f(x)",
			BlockKind::Prgm => "Prgm",
		};
		let kind = gtk::Label::builder().label(kind).width_chars(5).xalign(0.0).build();
		kind.add_css_class("dim-label");
		row.append(&kind);
		row.append(&gtk::Label::new(Some(&v.name)));
		if v.is_locked() {
			row.append(&gtk::Label::new(Some("(Locked)")));
		}
		list.append(&row);
	}
	list.update_property(&[gtk::accessible::Property::Label("Functions and programs")]);
	let pop = gtk::Popover::builder()
		.child(
			&gtk::ScrolledWindow::builder()
				.child(&list)
				.hscrollbar_policy(gtk::PolicyType::Never)
				.propagate_natural_height(true)
				.max_content_height(300)
				.width_request(140)
				.build(),
		)
		.has_arrow(false)
		.build();
	pop.set_parent(&tab.content);
	let (w, h) = (tab.content.width(), tab.content.height());
	pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(w / 2, h / 3, 1, 1)));
	pop.connect_closed(|p| {
		let p = p.clone();
		gtk::glib::idle_add_local_once(move || super::take_off(&p));
	});
	let weak = tab.downgrade();
	list.connect_row_activated(move |l, r| {
		if let Some(p) = l.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>() {
			p.popdown();
		}
		let v = usize::try_from(r.index()).ok().and_then(|i| all.get(i));
		if let (Some(t), Some(v)) = (weak.upgrade(), v) {
			open(&t, v);
		}
	});
	pop.popup();
	if let Some(r) = list.row_at_index(0) {
		r.grab_focus();
	}
}

/// A library (or the current problem) and its functions and programs.
struct Place {
	name: String,
	programs: Vec<Variable>,
}

fn libraries() -> Vec<Place> {
	let mut out: Vec<Place> = Vec::new();
	for o in crate::libraries::objects()
		.into_iter()
		.filter(|o| is_program(&o.variable))
	{
		match out.last_mut() {
			Some(p) if p.name == o.library => p.programs.push(o.variable),
			_ => out.push(Place {
				name: o.library,
				programs: vec![o.variable],
			}),
		}
	}
	out
}

fn strings<'a>(names: impl Iterator<Item = &'a str>) -> gtk::StringList {
	gtk::StringList::new(&names.collect::<Vec<_>>())
}

fn grid(rows: &[(&str, &gtk::Widget)]) -> gtk::Grid {
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(8).build();
	for (row, (label, widget)) in (0..).zip(rows) {
		let l = gtk::Label::builder()
			.label(*label)
			.xalign(0.0)
			.mnemonic_widget(*widget)
			.build();
		grid.attach(&l, 0, row, 1, 1);
		widget.set_hexpand(true);
		grid.attach(*widget, 1, row, 1, 1);
	}
	grid
}

/// The two linked choices of View and Import: a place, and a program of it.
fn choices(places: &std::rc::Rc<Vec<Place>>) -> (gtk::DropDown, gtk::DropDown) {
	let names = |i: u32| {
		let place = places.get(i as usize);
		strings(place.into_iter().flat_map(|p| &p.programs).map(|v| v.name.as_str()))
	};
	let place = gtk::DropDown::builder()
		.model(&strings(places.iter().map(|p| p.name.as_str())))
		.build();
	let name = gtk::DropDown::builder().model(&names(0)).build();
	let (n, p) = (name.downgrade(), places.clone());
	place.connect_selected_notify(move |d| {
		let list = p.get(d.selected() as usize);
		if let Some(n) = n.upgrade() {
			n.set_model(Some(&strings(
				list.into_iter().flat_map(|p| &p.programs).map(|v| v.name.as_str()),
			)));
		}
	});
	(place, name)
}

fn chosen<'a>(places: &'a [Place], place: &gtk::DropDown, name: &gtk::DropDown) -> Option<(&'a Place, &'a Variable)> {
	let p = places.get(place.selected() as usize)?;
	Some((p, p.programs.get(name.selected() as usize)?))
}

/// A modal dialog with `child` over the button `ok` and `Cancel`; `true` for `ok`.
async fn confirm(parent: &gtk::Window, title: &str, child: &impl IsA<gtk::Widget>, ok: (&str, bool)) -> bool {
	let (tx, rx) = async_channel::bounded(1);
	let dlg = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.modal(true)
		.resizable(!child.is::<gtk::Grid>())
		.build();
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_halign(gtk::Align::End);
	for (label, answer) in [(ok.0, true), ("Cancel", false)] {
		let b = gtk::Button::with_label(label);
		b.set_sensitive(!answer || ok.1);
		let tx = tx.clone();
		b.connect_clicked(move |b| {
			let _ = tx.try_send(answer);
			dialogs::close_window(b);
		});
		bar.append(&b);
		if answer == ok.1 {
			dlg.set_default_widget(Some(&b));
		}
	}
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(child);
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.connect_close_request(move |_| {
		let _ = tx.try_send(false);
		gtk::glib::Propagation::Proceed
	});
	dialogs::add_escape(&dlg);
	dlg.present();
	rx.recv().await.unwrap_or(false)
}

/// View...: a function or program of the problem or of a library, read only; Edit opens one of the problem.
async fn view(tab: &DocTab, win: &gtk::Window) {
	let own = programs(tab);
	let mut places = libraries();
	let here = !own.is_empty();
	if here {
		places.insert(
			0,
			Place {
				name: "Current Problem".into(),
				programs: own,
			},
		);
	}
	if places.is_empty() {
		dialogs::ask(win, "View", "No library documents found.", &["OK"], 0).await;
		return;
	}
	let places = std::rc::Rc::new(places);
	let (place, name) = choices(&places);
	let fields = grid(&[("Location:", place.upcast_ref()), ("Name:", name.upcast_ref())]);
	if !confirm(win, "View", &fields, ("OK", true)).await {
		return;
	}
	let Some((_, v)) = chosen(&places, &place, &name) else {
		return;
	};
	let editable = here && place.selected() == 0;
	if !confirm(win, &v.name, &viewer(v, 0), ("Edit", editable && !tab.is_read_only())).await {
		return;
	}
	open(tab, v);
}

/// The definition of `v` in the editor's colours, under the editor's line counter, with the caret in a body line
/// (from 0).
fn viewer(v: &Variable, line: usize) -> gtk::Box {
	let text = gtk::TextView::builder()
		.editable(false)
		.monospace(true)
		.left_margin(6)
		.right_margin(6)
		.top_margin(4)
		.bottom_margin(4)
		.build();
	let b = text.buffer();
	b.set_text(&definition(v));
	// The `Define` line has no colours, and the name is bold.
	text.connect_map(|t| program::colour(t, 1, i32::MAX));
	let head = b.text(&b.start_iter(), &b.end_iter(), false);
	let at = |c: usize| b.iter_at_offset(i32::try_from(c).unwrap_or(0));
	let open = head.chars().position(|c| c == '(').unwrap_or(0);
	if let Some(bold) = b.create_tag(None, &[("weight", &700)]) {
		b.apply_tag(&bold, &at(open - v.name.chars().count().min(open)), &at(open));
	}
	text.set_widget_name("program-viewer");
	let lines = gtk::Label::builder().xalign(1.0).build();
	// The body follows `Define` and, in a block, `Prgm` or `Func`.
	let (before, count) = v
		.body_lines()
		.map_or((0, 1), |l| (1, i32::try_from(l.len()).unwrap_or(i32::MAX)));
	let (l, show) = (lines.clone(), move |b: &gtk::TextBuffer| {
		let line = b.iter_at_mark(&b.get_insert()).line();
		format!("{}/{count}", (line - before).clamp(0, count))
	});
	b.connect_cursor_position_notify(move |b| l.set_label(&show(b)));
	let line = i32::try_from(line).unwrap_or(i32::MAX).min(count - 1);
	if let Some(body) = b.iter_at_line(before + 1 + line) {
		b.place_cursor(&body);
		text.scroll_to_mark(&b.get_insert(), 0.1, false, 0.0, 0.0);
	}
	let page = gtk::ScrolledWindow::builder()
		.child(&text)
		.width_request(420)
		.height_request(260)
		.vexpand(true)
		.has_frame(true)
		.build();
	let all = gtk::Box::new(gtk::Orientation::Vertical, 6);
	all.append(&lines);
	all.append(&page);
	all
}

fn definition(v: &Variable) -> String {
	let access = match v.access() {
		Some(LibraryAccess::Public) => "LibPub ",
		Some(LibraryAccess::Private) => "LibPriv ",
		None => "",
	};
	let head = format!(
		"Define {access}{}({})=",
		v.name,
		v.params.as_deref().unwrap_or_default()
	);
	match v.body_lines() {
		Some(body) => {
			let (start, end) = match block_kind(v) {
				BlockKind::Func => ("Func", "EndFunc"),
				BlockKind::Prgm => ("Prgm", "EndPrgm"),
			};
			format!("{head}\n{start}\n{}\n{end}", body.join("\n"))
		}
		None => format!("{head}\n{}", v.value),
	}
}

/// New...: TI's dialog, which stays until the name is a new one, then a Program Editor for the new program or
/// function.
async fn new(tab: &DocTab, win: &gtk::Window) {
	let name = gtk::Entry::builder().activates_default(true).build();
	let kind = gtk::DropDown::from_strings(&["Program", "Function"]);
	let access = gtk::DropDown::from_strings(&program::ACCESS);
	let rows = [
		("Name:", name.upcast_ref::<gtk::Widget>()),
		("Type:", kind.upcast_ref()),
		("Library Access:", access.upcast_ref()),
	];
	if !named(tab, win, "New", &rows, &name, "Name").await {
		return;
	}
	let kind = if kind.selected() == 1 {
		BlockKind::Func
	} else {
		BlockKind::Prgm
	};
	let access = program::access_of(access.selected());
	add(tab, name.text().trim(), kind, "New Program", |pane| {
		// TI stores the new, empty program at once (one empty body line); its header then shows no `*`.
		let body = ProgramEdit::SetBody {
			params: String::new(),
			body: vec![String::new()],
		};
		[ProgramEdit::SetAccess(access), body, ProgramEdit::Store]
			.map(|edit| Edit::Program { pane, edit })
			.to_vec()
	});
}

/// Shows a dialog of `rows` until its `name` field, called `field` in the messages, holds a name that is free.
/// `false` for Cancel.
async fn named(
	tab: &DocTab,
	win: &gtk::Window,
	title: &str,
	rows: &[(&str, &gtk::Widget)],
	name: &gtk::Entry,
	field: &str,
) -> bool {
	loop {
		let fields = grid(rows);
		let ok = confirm(win, title, &fields, ("OK", true)).await;
		// The fields go into the next dialog when the name is refused.
		rows.iter().for_each(|(_, w)| fields.remove(*w));
		if !ok {
			return false;
		}
		if name_ok(tab, win, name.text().trim(), field).await {
			return true;
		}
	}
}

/// Import...: a library's function or program becomes one of the problem, under a name of its own.
async fn import(tab: &DocTab, win: &gtk::Window) {
	let places = std::rc::Rc::new(libraries());
	if places.is_empty() {
		dialogs::ask(win, "Import", "No library documents found.", &["OK"], 0).await;
		return;
	}
	let (place, name) = choices(&places);
	let to = gtk::Entry::builder().activates_default(true).build();
	let propose = {
		let (tab, places, place, to) = (tab.downgrade(), places.clone(), place.clone(), to.clone());
		move |name: &gtk::DropDown| {
			if let (Some(t), Some((_, v))) = (tab.upgrade(), chosen(&places, &place, name)) {
				to.set_text(&free_name(&v.name, |n| taken(&t, n)));
			}
		}
	};
	propose(&name);
	name.connect_selected_item_notify(propose);
	let rows = [
		("Library Name:", place.upcast_ref::<gtk::Widget>()),
		("Name:", name.upcast_ref()),
		("Import As:", to.upcast_ref()),
	];
	if !named(tab, win, "Import", &rows, &to, "Import As").await {
		return;
	}
	if let Some((_, v)) = chosen(&places, &place, &name) {
		let v = Variable {
			name: to.text().trim().to_owned(),
			flags: sym::with_access(0, v.access()),
			..v.clone()
		};
		add_stored(tab, &v, "Import Program", true);
	}
}

/// TI's checks of a new name; shows the refusal.
async fn name_ok(tab: &DocTab, win: &gtk::Window, name: &str, field: &str) -> bool {
	let (title, text) = if name.is_empty() {
		("Input Error", format!("\"{field}\" field is empty"))
	} else if taken(tab, name) {
		("Error", "Name already in use. Choose a different name.".to_owned())
	} else if !sym::free_name(name) {
		("Error", program::INVALID_NAME.to_owned())
	} else {
		return true;
	};
	dialogs::ask(win, title, &text, &["OK"], 0).await;
	false
}

/// Create Copy...: the editor's program under another name, with its library access and never locked.
pub async fn create_copy(v: ProgramView, win: &gtk::Window) {
	let Some((tab, p)) = v.stored() else { return };
	let from = gtk::Entry::builder().text(&p.name).sensitive(false).build();
	let to = gtk::Entry::builder()
		.text(free_name(&p.name, |n| taken(&tab, n)))
		.activates_default(true)
		.build();
	let rows = [
		("Name:", from.upcast_ref::<gtk::Widget>()),
		("Save As:", to.upcast_ref()),
	];
	if !named(&tab, win, "Create Copy", &rows, &to, "Name").await {
		return;
	}
	let name = to.text().trim().to_owned();
	if program::check_syntax(&p).is_err() {
		// It cannot be stored yet: the copy has the text only.
		let (params, body) = (p.params, p.body);
		let edits = [ProgramEdit::SetAccess(p.access), ProgramEdit::SetBody { params, body }];
		add(&tab, &name, p.kind, "Create Copy", |pane| {
			edits.map(|edit| Edit::Program { pane, edit }).to_vec()
		});
		return;
	}
	let kind = match p.kind {
		BlockKind::Func => VarKind::Function,
		BlockKind::Prgm => VarKind::Program,
	};
	let copy = Variable {
		params: Some(p.params.clone()),
		flags: sym::with_access(0, p.access),
		..Variable::new(&name, kind, &p.value())
	};
	add_stored(&tab, &copy, "Create Copy", true);
}

/// Close: the editor leaves its page, a page of its own goes too, and the application it was opened from is active
/// again. Changes not stored are stored, dropped or kept first.
pub async fn close(v: ProgramView, win: &gtk::Window) {
	let Some((tab, p)) = v.stored() else { return };
	if p.dirty {
		let locked = is_locked(&tab.doc.borrow(), tab.page().problem, &p.name);
		let (title, text, default) = if locked {
			let text = "Variable is locked. Locked variables cannot be deleted or modified.\n\nDo you wish to discard \
			            changes and close?";
			("Recent Changes Not Stored", text, 1)
		} else {
			("Save", "Do you wish to check the syntax and store?", 0)
		};
		let answer = dialogs::ask(win, title, text, &["Yes", "No", "Cancel"], default).await;
		let close = match answer {
			Some(0) => locked || v.check(true),
			Some(1) => !locked,
			_ => false,
		};
		if !close {
			return;
		}
	}
	let (closed, back) = (tab.active_pane(), back(&tab));
	let page = closed.page_id();
	let pages = tab.doc.borrow().problem(closed.problem).map_or(1, |p| p.page_count());
	let alone = tab.pane_count() == 1 && pages > 1;
	if alone {
		tab.apply(Edit::DeletePage { page });
	} else {
		tab.delete_app();
	}
	// What stood after the editor moved up.
	if let Some(mut pane) = back {
		if alone && pane.page > page.page {
			pane.page -= 1;
		} else if pane.page_id() == page && pane.pane > closed.pane {
			pane.pane -= 1;
		}
		show(&tab, pane);
	}
	tab.focus_page();
}

/// TI's proposal for a new name: `name` itself while it is free, else the number at its end counted up in as many
/// digits, or a `1` put after it.
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
	let base: String = name.split('.').next().unwrap_or(name).chars().take(15).collect();
	if !taken(&base) {
		return base;
	}
	let stem = base.trim_end_matches(|c: char| c.is_ascii_digit());
	let mut digits = base[stem.len()..].to_owned();
	loop {
		let (n, width) = (digits.parse::<u64>().unwrap_or(0), digits.len());
		let count = 10_u64.pow(width as u32);
		let next = (0..if width == 0 { 0 } else { count })
			.map(|k| format!("{stem}{:0width$}", (n + k) % count))
			.find(|n| !taken(n));
		if let Some(name) = next {
			return name;
		}
		digits.push('1');
	}
}

#[cfg(test)]
mod tests {
	use super::free_name;

	#[test]
	fn proposed_names() {
		let used = ["f", "f1", "g", "area9", "area1", "h7", "h8"];
		let free = |n: &str| free_name(n, |t| used.contains(&t));
		assert_eq!(free("new"), "new");
		assert_eq!(free("f"), "f2");
		assert_eq!(free("g"), "g1");
		assert_eq!(free("area9"), "area0");
		assert_eq!(free("h7"), "h9");
		assert_eq!(free("lib.part"), "lib");
		let full: Vec<String> = (0..10).map(|k| format!("p{k}")).collect();
		assert_eq!(free_name("p3", |t| full.iter().any(|f| f == t)), "p31");
	}
}
