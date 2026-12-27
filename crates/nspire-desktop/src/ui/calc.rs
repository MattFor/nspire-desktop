//! The Calculator page: the history (entries left, results right, both drawn in 2D) above the structural 2D entry
//! line. Entries go to the problem's CAS engine as linear text with the document settings and the page's own `Ans`;
//! Enter evaluates, Ctrl+Enter approximates, Esc breaks a long evaluation. Up and Down move between a template's
//! fields, else select history items: Enter copies one to the entry line, Delete removes its pair. Every entry is
//! stored in the document with the variables it defined, and the entry line is stored when the page is left or the
//! document saved. What does not parse yet stays with the open document.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::ObjectSubclassIsExt;
use gtk::{gdk, gio, glib};
use nspire_doc::apps::{App, Calculator, CalculatorEdit, HistoryEntry};
use nspire_doc::{Document, Edit, PageSize, PaneId};
use nspire_math::edit::Editor;
use nspire_math::format::CalculationMode;

use super::drawscreen::DrawScreen;
use super::editor::{DocTab, WeakTab};
use super::mathview::{MathEdit, MathView};
use crate::cas::CasWorker;
use crate::model::doc as model;
use crate::model::{calcmenu, catalog, wizards};

/// The longest time of one entry: as good as none, since Break ends it.
const ENTRY_LIMIT: Duration = Duration::from_secs(24 * 3600);
/// Between two looks at what a program that runs has displayed.
const OUTPUT_STEP: Duration = Duration::from_millis(50);
/// How long an entry runs before the page says so.
const BUSY_DELAY: Duration = Duration::from_millis(400);

/// An entry that runs. It goes on when its page is left, and the Calculator that shows then gets the result.
#[derive(Clone)]
pub struct Run {
	/// The Calculator it belongs to; `None` once that is gone.
	pub(super) pane: Option<PaneId>,
	/// The number of that Calculator.
	app: Option<u64>,
	/// The view it started in.
	view: CalcView,
	text: String,
	engine: CasWorker,
	stopped: Arc<AtomicBool>,
	/// The newest undo step when it started.
	pub(super) after: Option<u64>,
	/// Entries typed meanwhile, which run after it, and whether each is approximated.
	next: Vec<(String, bool)>,
}

impl Run {
	/// The texts of the entry and of those that wait for it, in order.
	fn texts(&self) -> impl Iterator<Item = &String> {
		std::iter::once(&self.text).chain(self.next.iter().map(|n| &n.0))
	}

	pub fn engine(&self) -> &CasWorker {
		&self.engine
	}

	/// TI's Break. An entry that still waits for the engine does not start, and what it waits for stops too.
	pub fn stop(&self) {
		self.stopped.store(true, Ordering::Relaxed);
		self.engine.interrupt();
	}

	/// Pages of `tab` moved: the entry goes on with its Calculator, and stops when that is gone.
	pub fn follow(&mut self, tab: &DocTab) {
		if self.pane.is_none() {
			return;
		}
		match self.app.and_then(|a| tab.pane_of(a)) {
			Some(pane) => self.pane = Some(pane),
			None => self.discard(tab),
		}
	}

	/// Stop it, and give its result to nobody.
	fn discard(&mut self, tab: &DocTab) {
		self.pane = None;
		self.stop();
		// The engine may know what the entry defined; the document does not.
		tab.restart_cas();
	}
}

/// Undo while an entry runs. When nothing was done after it, the entry is what Undo takes back: it stops, and its
/// text is in the entry line again, which shows. False when no such entry runs.
pub fn undo_run(tab: &DocTab) -> bool {
	let newest = tab.newest_step();
	let mut runs = tab.runs.borrow_mut();
	let last = runs.iter_mut().rev().find(|r| r.after == newest && r.pane.is_some());
	let Some((run, pane)) = last.and_then(|r| r.pane.map(|p| (r, p))) else {
		return false;
	};
	let view = tab.calc_at(pane);
	// Set also when it is there still, so that typing goes on with it.
	let back = |text: &str| {
		let held = |v: &&CalcView| ["", text].contains(&v.entry.text().trim());
		let free = view.as_ref().filter(held);
		free.inspect(|v| v.entry.set_text(text)).is_some()
	};
	// The newest one that waits did not start: the others go on.
	if let Some((text, _)) = run.next.pop() {
		let own = run.view.clone();
		drop(runs);
		if !back(&text) {
			// Something else is in the line: the history keeps the text, as after Break.
			let entry = stopped_entry(&text);
			view.as_ref().unwrap_or(&own).commit(tab, pane, &text, entry, &[], &[]);
		}
		tab.show_pane(pane);
		return true;
	}
	back(&run.text);
	let line = view.as_ref().map_or_else(
		|| kept_line(tab, pane).unwrap_or_else(|| stored_line(&tab.doc.borrow(), pane)),
		|v| v.entry.text().trim().to_owned(),
	);
	if same_line(&line, &run.text) {
		run.discard(tab);
	} else {
		// Something else is in the line: the entry goes to the history as after Break, so its text stays.
		run.stop();
	}
	drop(runs);
	if let Some(v) = view {
		v.show_run();
	}
	tab.show_pane(pane);
	tab.undo_changed();
	true
}

/// `doc` as a file gets it while entries run whose lines hold something else by now: each is in the history as after
/// Break. `None` when there is no such entry.
pub fn with_runs(tab: &DocTab, doc: &Document) -> Option<Document> {
	let mut copy = None;
	for run in tab.runs.borrow().iter() {
		let Some(pane) = run.pane else { continue };
		let line = stored_line(doc, pane);
		for text in run.texts().filter(|t| !same_line(&line, t)) {
			let edit = CalculatorEdit::Push(stopped_entry(text));
			let _ = copy
				.get_or_insert_with(|| doc.clone())
				.apply(Edit::Calculator { pane, edit });
		}
	}
	copy
}

/// The history entry of `text` after Break.
fn stopped_entry(text: &str) -> HistoryEntry {
	let node = nspire_math::parse(text).ok();
	let stopped = Err(model::error_text(&nspire_cas::CasError::ti(180)));
	model::history_entry(text, node.as_ref(), &stopped)
}

/// The text of the entry line that the document has.
fn entry_line(c: &Calculator) -> String {
	c.entry_line_expr()
		.map(|n| nspire_math::to_linear(&n).trim().to_owned())
		.unwrap_or_default()
}

/// Whether `line`, as typed or as the document has it, is the entry `typed`: `2z` is stored as `2*z`.
fn same_line(line: &str, typed: &str) -> bool {
	let linear = |n| nspire_math::to_linear(&n).trim() == line;
	line == typed || nspire_math::parse(typed).is_ok_and(linear)
}

/// [`entry_line`] of the Calculator `pane`.
fn stored_line(doc: &Document, pane: PaneId) -> String {
	match doc.pane(pane).and_then(|p| p.app()) {
		Ok(App::Calculator(c)) => entry_line(&c),
		_ => String::new(),
	}
}

/// What was in the entry line of the Calculator `pane` when its page was left.
fn kept_line(tab: &DocTab, pane: PaneId) -> Option<String> {
	tab.calc_lines.borrow().get(&tab.app_number(pane)?).cloned()
}

/// A Calculator pane. Clones share it.
#[derive(Clone)]
pub struct CalcView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Box,
	/// The entry line.
	pub entry: MathEdit,
	/// The Variables menu (Ctrl+L).
	pub vars: gtk::PopoverMenu,
	list: gtk::ListView,
	/// The history, a [`HistoryEntry`] a row. Rows have widgets only while they are near the visible part.
	history: gio::ListStore,
	/// The row under the history with the lines of the program that runs, once it has some.
	live: gio::ListStore,
	/// The list's cells: which row each shows changes as the list scrolls.
	cells: RefCell<Vec<glib::WeakRef<gtk::ListItem>>>,
	tab: WeakTab,
	pane: PaneId,
	/// [`DocTab::app_number`] of the pane.
	number: Option<u64>,
	/// `Calculating…` and a Break button, over the entry line while an entry runs long.
	running: gtk::Box,
	/// The selected history item: 2n is entry n, 2n + 1 its result.
	selected: Cell<Option<usize>>,
	/// The entry line as the document has it.
	stored: RefCell<String>,
	detached: Cell<bool>,
}

impl std::ops::Deref for CalcView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// Utilities ▸ Catalog, Math Operators and Unit Conversions from TI's Catalog data (ui-reference 12.9): the `All`
/// list sorted, the `Math` list under its categories, the `Units` list with each unit's description.
/// Double-click or Enter inserts an entry into the current math field (`win.catalog-insert`).
pub fn catalog_bars() -> [gtk::Expander; 3] {
	[
		catalog_bar("Catalog", catalog::catalog(), "catalog-", false),
		catalog_bar("Math Operators", catalog::tab("Math"), "math-", false),
		catalog_bar("Unit Conversions", catalog::tab("Units"), "", true),
	]
}

/// Utilities ▸ Libraries (ui-reference 12.9.2): `Refresh Libraries`, then `Current Problem` with the `LibPub`
/// objects of `current`'s problem, then one closed category per library in MyLib with its `LibPub` objects. The
/// list is read again when the section opens and on Refresh.
pub fn libraries_bar(current: impl Fn() -> Option<DocTab> + 'static) -> gtk::Expander {
	let fill = move |holder: &gtk::Box| {
		while let Some(c) = holder.first_child() {
			holder.remove(&c);
		}
		let mut objects = current()
			.map(|t| nspire_doc::sym::problem_objects(&t.doc.borrow(), t.page().problem, catalog::CURRENT_PROBLEM))
			.unwrap_or_default();
		objects.extend(nspire_doc::sym::LibraryIndex::scan(&crate::libraries::folder()).objects);
		holder.append(&catalog_content(
			"Libraries",
			catalog::library_rows(&objects),
			"libs-",
			false,
		));
	};
	let fill = Rc::new(fill);
	let refresh = gtk::Button::builder()
		.label("Refresh Libraries")
		.halign(gtk::Align::Start)
		.css_classes(["flat"])
		.build();
	refresh.set_widget_name("libs-refresh");
	let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
	let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
	content.append(&refresh);
	content.append(&holder);
	let (h, f) = (holder.clone(), fill.clone());
	refresh.connect_clicked(move |b| {
		// The engines restart with the objects read again.
		let _ = b.activate_action("win.refresh-libraries", None);
		f(&h);
	});
	let bar = gtk::Expander::builder().label("Libraries").child(&content).build();
	bar.connect_expanded_notify(move |e| {
		if e.is_expanded() {
			(*fill)(&holder);
		}
	});
	bar
}

/// One bar: TI's categories as rows that open and close (all closed at first; ` ▸ ` separates the second level),
/// each entry named `prefix` + its name, its syntax as the tooltip. For units, the entries without a category
/// (Conversion Assistant, Conversion Symbol) are buttons above the list, as in TI.
fn catalog_bar(title: &str, rows: Vec<catalog::Row>, prefix: &str, units: bool) -> gtk::Expander {
	let content = catalog_content(title, rows, prefix, units);
	gtk::Expander::builder().label(title).child(&content).build()
}

/// A bar's list (named `title` for screen readers), the `Wizards On` check and the box under the list.
fn catalog_content(title: &str, rows: Vec<catalog::Row>, prefix: &str, units: bool) -> gtk::Box {
	let list = gtk::ListBox::new();
	list.update_property(&[gtk::accessible::Property::Label(title)]);
	list.set_activate_on_single_click(false);
	list.add_css_class("utilities-list");
	let (top, rows): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| units && r.category.is_empty());
	// TI marks entries with a wizard; the other names line up with them.
	let wands = rows.iter().any(|r| r.wizard);
	let mut inserts: Vec<Option<String>> = Vec::new();
	let mut syntaxes: Vec<String> = Vec::new();
	// Per row: the categories that must be open for it to show, and the category it opens and closes.
	let mut needs: Vec<Vec<String>> = Vec::new();
	let mut toggles: Vec<Option<String>> = Vec::new();
	let mut category = String::new();
	let heading = |text: &str, margin: i32| {
		let line = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		line.append(&gtk::Label::builder().label(text).xalign(0.0).hexpand(true).build());
		line.append(&gtk::Label::new(Some("▾")));
		let row = gtk::ListBoxRow::builder()
			.child(&line)
			.selectable(false)
			.margin_start(margin)
			.margin_end(8)
			.margin_top(4)
			.css_classes(["utilities-category"])
			.build();
		row.update_property(&[gtk::accessible::Property::Label(text)]);
		row.update_state(&[gtk::accessible::State::Expanded(Some(false))]);
		// One click opens or closes a category, as in TI; the list's double-click must not toggle it back.
		let click = gtk::GestureClick::new();
		click.connect_pressed(|g, n, _, _| {
			g.set_state(gtk::EventSequenceState::Claimed);
			if let Some(row) = g.widget().filter(|_| n == 1) {
				row.activate();
			}
		});
		row.add_controller(click);
		row
	};
	for r in rows {
		let level = i32::from(r.category.contains(" ▸ "));
		if r.category != category {
			let (first, second) = r.category.split_once(" ▸ ").unwrap_or((&r.category, ""));
			if !first.is_empty() && category.split(" ▸ ").next() != Some(first) {
				list.append(&heading(first, 4));
				inserts.push(None);
				syntaxes.push(String::new());
				needs.push(Vec::new());
				toggles.push(Some(first.to_owned()));
			}
			if !second.is_empty() {
				list.append(&heading(second, 16));
				inserts.push(None);
				syntaxes.push(String::new());
				needs.push(vec![first.to_owned()]);
				toggles.push(Some(r.category.clone()));
			}
			category.clone_from(&r.category);
		}
		needs.push(match category.split_once(" ▸ ") {
			Some((first, _)) => vec![first.to_owned(), category.clone()],
			None if category.is_empty() => Vec::new(),
			None => vec![category.clone()],
		});
		toggles.push(None);
		let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
		line.set_margin_start(if category.is_empty() { 4 } else { 16 + 12 * level });
		line.set_margin_end(8);
		// TI's private-use characters (ℯ, 𝒊, ᴇ, …) have no glyph in ordinary fonts.
		let shown = nspire_math::chars::to_unicode;
		if wands {
			line.set_spacing(4);
			line.append(&super::mathview::wizard_mark(r.wizard));
		}
		// TI greys its line for a problem without public objects; it cannot be chosen.
		let none = r.name == catalog::NO_PUBLIC_OBJECTS;
		let label = gtk::Label::builder()
			.label(shown(&r.name))
			.xalign(0.0)
			.hexpand(true)
			.build();
		if none {
			label.add_css_class("dim-label");
		}
		line.append(&label);
		let row = gtk::ListBoxRow::builder()
			.child(&line)
			.activatable(!r.insert.is_empty())
			.selectable(!none)
			.build();
		row.set_widget_name(&format!("{prefix}{}", r.name));
		if !r.syntax.is_empty() {
			row.set_tooltip_text(Some(&shown(&r.syntax)));
		}
		list.append(&row);
		inserts.push(Some(r.insert).filter(|i| !i.is_empty()));
		syntaxes.push(shown(&r.syntax));
	}
	// TI shows the selected entry's syntax in a box below the list.
	let help = super::mathview::help_box(&format!("{}help", if prefix.is_empty() { "units-" } else { prefix }));
	let h = help.clone();
	list.connect_row_selected(move |_, row| {
		let i = row.and_then(|r| usize::try_from(r.index()).ok());
		h.set_text(i.and_then(|i| syntaxes.get(i)).map_or("", String::as_str));
	});
	// TI: with `Wizards On` checked, an entry with a wizard opens its dialog in place of inserting text.
	let wizards_on = gtk::CheckButton::builder()
		.label("Wizards On")
		.margin_start(4)
		.visible(wands)
		.build();
	wizards_on.set_widget_name(&format!("{}wizards", if prefix.is_empty() { "units-" } else { prefix }));
	let on = wizards_on.clone();
	let open: Rc<RefCell<std::collections::HashSet<String>>> = Rc::default();
	let o = open.clone();
	list.set_filter_func(move |row| {
		let need = usize::try_from(row.index()).ok().and_then(|i| needs.get(i));
		need.is_none_or(|n| n.iter().all(|c| o.borrow().contains(c)))
	});
	list.connect_row_activated(move |l, row| {
		let Some(i) = usize::try_from(row.index()).ok() else {
			return;
		};
		if let Some(Some(c)) = toggles.get(i) {
			let now = !open.borrow().contains(c);
			if now {
				open.borrow_mut().insert(c.clone());
			} else {
				open.borrow_mut().remove(c);
			}
			if let Some(mark) = row.child().and_then(|b| b.last_child()).and_downcast::<gtk::Label>() {
				mark.set_text(if now { "▴" } else { "▾" });
			}
			row.update_state(&[gtk::accessible::State::Expanded(Some(now))]);
			l.invalidate_filter();
		} else if let Some(Some(text)) = inserts.get(i) {
			// The dialogs need a Calculator or a math box; elsewhere the text goes in as with Wizards On cleared.
			let dialog = wizards::catalog_dialog(text).filter(|_| {
				on.is_active()
					&& l.root()
						.and_downcast::<gtk::ApplicationWindow>()
						.and_then(|w| w.lookup_action("calc-dialog"))
						.is_some_and(|a| a.is_enabled())
			});
			match dialog {
				Some(id) => {
					let _ = l.activate_action("win.calc-dialog", Some(&id.to_variant()));
				}
				// Disabled unless a Calculator or Notes page of an editable document is active.
				None => {
					let _ = l.activate_action("win.catalog-insert", Some(&text.to_variant()));
				}
			}
		}
	});
	let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
	// TI: `Conversion Assistant` [Open], `Conversion Symbol (▶)` [Insert].
	let buttons = gtk::Grid::builder()
		.column_spacing(12)
		.row_spacing(6)
		.margin_start(24)
		.margin_top(6)
		.margin_bottom(6)
		.build();
	for (y, r) in (0..).zip(&top) {
		buttons.attach(&gtk::Label::builder().label(&r.name).xalign(0.0).build(), 0, y, 1, 1);
		let button = gtk::Button::with_label(if r.insert.is_empty() { "Open" } else { "Insert" });
		button.set_widget_name(&format!("units-{}", r.name));
		if r.insert.is_empty() {
			// The Conversion Assistant: OK inserts `_m▶_ft` where `win.catalog-insert` would.
			button.connect_clicked(|b| {
				let Some(parent) = b.root().and_downcast::<gtk::Window>() else {
					return;
				};
				let b = b.clone();
				glib::spawn_future_local(async move {
					if let Some((from, to)) = super::mathwiz::conversion_assistant(&parent).await {
						let text = catalog::conversion_text(&from, &to);
						let _ = b.activate_action("win.catalog-insert", Some(&text.to_variant()));
					}
				});
			});
		} else {
			button.set_action_name(Some("win.catalog-insert"));
			button.set_action_target_value(Some(&r.insert.to_variant()));
		}
		buttons.attach(&button, 1, y, 1, 1);
	}
	if !top.is_empty() {
		content.append(&buttons);
	}
	if matches!(prefix, "catalog-" | "math-") {
		content.append(
			&gtk::Label::builder()
				.label("Double-click on icon to insert item")
				.xalign(0.0)
				.margin_start(4)
				.css_classes(["dim-label"])
				.build(),
		);
	}
	// As in TI the list scrolls on its own, so the box under it stays in view.
	content.append(
		&gtk::ScrolledWindow::builder()
			.child(&list)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.min_content_height(super::mathview::SECTION_HEIGHT)
			.vexpand(true)
			.build(),
	);
	content.append(&wizards_on);
	content.append(&help);
	content
}

/// What a dialog of the Calculator menu asks for.
enum Answer {
	/// Put in the field with the keyboard; TI leaves it there unevaluated.
	Edit(Box<dyn FnOnce(&mut Editor)>),
	/// The same, as text.
	Text(String),
	/// A whole command, which the Calculator or the math box evaluates.
	Command(String),
}

/// Ask the dialog `id` over `parent`; `None` when it is cancelled.
async fn ask_dialog(parent: &gtk::Window, id: &str, vars: &super::wizards::Vars) -> Option<Answer> {
	use super::mathwiz as ask;
	Some(match id {
		"ClearAZ" => {
			let text = "Clear 1-character variables a-z?";
			let ok = super::dialogs::ask(parent, "Clear a-z", text, &["OK", "Cancel"], 0).await;
			(ok == Some(0)).then(|| Answer::Command("ClearAZ".to_owned()))?
		}
		"polyRoots" => Answer::Text(ask::find_roots(parent, vars).await?),
		"deSolve" => Answer::Text(ask::de_solve(parent).await?),
		"solveSystem" | "linSolveSystem" => {
			let linear = id == "linSolveSystem";
			let (n, names) = ask::solve_system(parent, linear).await?;
			Answer::Edit(Box::new(move |e| {
				crate::model::mathwiz::insert_system(e, n, &names, linear);
			}))
		}
		"derivativeAt" => {
			let row = ask::derivative_at(parent).await?;
			Answer::Edit(Box::new(move |e| e.insert(row)))
		}
		_ => Answer::Command(super::wizards::ask(parent, wizards::find(id)?, vars).await?),
	})
}

/// A Calculator menu item with a dialog of its own (`win.calc-dialog`, the dialog's id). In a Notes math box the
/// command of a statistics dialog waits for Enter, as the box's other items do.
pub fn open_dialog(tab: &DocTab, id: &str) {
	let Some(w) = tab.window() else { return };
	if id == "addNewLine" {
		if let Some(v) = tab.calc_view()
			&& v.entry.is_editable()
			&& v.entry.edit(crate::model::mathwiz::add_new_line)
		{
			v.entry.grab_focus();
		}
		return;
	}
	let vars = super::wizards::Vars::of(tab, tab.page().problem);
	let (weak, id) = (tab.downgrade(), id.to_owned());
	w.spawn(move |w| async move {
		let Some(answer) = ask_dialog(w.win.upcast_ref(), &id, &vars).await else {
			return;
		};
		let calc = weak.upgrade().and_then(|t| t.calc_view());
		let field = match (&answer, calc) {
			(Answer::Command(c), Some(v)) => return v.evaluate(c, false),
			(_, Some(v)) => Some(v.entry.clone()),
			(_, None) => w.math_target(),
		};
		if let Some(field) = field.filter(MathEdit::is_editable) {
			field.grab_focus();
			match answer {
				Answer::Edit(put) => field.put(put),
				Answer::Text(t) => field.insert_text(&t),
				Answer::Command(t) => {
					field.insert_text(&t);
					field.emit_activate();
				}
			}
		}
	});
}

/// An expression in 2D whose caret moves and selects, or the text as it is when it does not parse. Each can be
/// narrower than its text: a long error or text wraps, a long expression scrolls, so no row widens the history past
/// the pane.
fn history_item(text: &str) -> gtk::Widget {
	let label = |text: &str| {
		gtk::Label::builder()
			.label(text)
			.wrap(true)
			.wrap_mode(gtk::pango::WrapMode::WordChar)
			.build()
	};
	if text.starts_with("Error") {
		let l = label(text);
		l.add_css_class("calc-error");
		return l.upcast();
	}
	match nspire_math::parse(text) {
		// A `Define` of a program shows its lines under each other.
		Ok(n) if text.contains(['\r', '\n']) => {
			let v = MathView::new(Some(&n));
			v.set_shrinkable();
			v.upcast()
		}
		Ok(_) => MathEdit::item(text).upcast(),
		Err(_) => label(text).upcast(),
	}
}

/// Lines of a program's output in one label: a new line lays out no more than these again.
const OUTPUT_PART: usize = 100;

/// Puts what a program showed in `parts`, a line for each `Disp`, after `dropped` lines that are not kept:
/// right-aligned like TI's, or `left` for echoes.
fn fill_output(parts: &gtk::Box, lines: &[String], dropped: usize, left: bool) {
	let (align, justify) = if left {
		(0.0, gtk::Justification::Left)
	} else {
		(1.0, gtk::Justification::Right)
	};
	// The box is named after its first part.
	let first = dropped / OUTPUT_PART;
	for _ in parts.widget_name().parse().unwrap_or(first)..first {
		if let Some(gone) = parts.first_child() {
			parts.remove(&gone);
		}
	}
	parts.set_widget_name(&first.to_string());
	let (head, rest) = lines.split_at(lines.len().min(OUTPUT_PART - dropped % OUTPUT_PART));
	let mut label = parts.first_child();
	for part in [head].into_iter().chain(rest.chunks(OUTPUT_PART)) {
		let text = part.join("\n");
		match label.and_downcast::<gtk::Label>() {
			Some(l) => {
				if l.label() != text {
					l.set_label(&text);
				}
				label = l.next_sibling();
			}
			None => {
				let l = gtk::Label::builder()
					.label(text)
					.xalign(align)
					.justify(justify)
					// A long line ends at the page's edge; it must not widen the page.
					.ellipsize(gtk::pango::EllipsizeMode::End)
					.css_classes(["calc-output"])
					.build();
				parts.append(&l);
				label = None;
			}
		}
	}
}

mod imp {
	use std::cell::Cell;

	use gtk::prelude::*;
	use gtk::subclass::prelude::*;
	use gtk::{Orientation, glib};

	/// Between an entry and the result beside it, in pixels.
	const GAP: i32 = 12;

	#[derive(Default)]
	pub struct RowLayout {
		/// The second child always goes under the first, at the left.
		pub stacked: Cell<bool>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for RowLayout {
		const NAME: &'static str = "NspireCalcRowLayout";
		type Type = super::RowLayout;
		type ParentType = gtk::LayoutManager;
	}

	impl ObjectImpl for RowLayout {}

	/// The least and the natural width.
	fn widths(w: &gtk::Widget) -> (i32, i32) {
		let (min, natural, ..) = w.measure(Orientation::Horizontal, -1);
		(min, natural)
	}

	fn height(w: &gtk::Widget, width: i32) -> i32 {
		w.measure(Orientation::Vertical, width).1
	}

	impl RowLayout {
		/// The entry and the result (or its column of program lines) with their widths in `room`, and whether they
		/// stand side by side.
		fn parts(&self, row: &gtk::Widget, room: i32) -> Option<[(gtk::Widget, i32); 2]> {
			let (a, b) = (row.first_child()?, row.last_child()?);
			let (wa, wb) = (widths(&a).1.min(room), widths(&b).1.min(room));
			Some([(a, wa), (b, if self.stacked.get() { room } else { wb })])
		}

		fn beside(&self, wa: i32, wb: i32, room: i32) -> bool {
			!self.stacked.get() && wa + GAP + wb <= room
		}
	}

	impl LayoutManagerImpl for RowLayout {
		fn request_mode(&self, _row: &gtk::Widget) -> gtk::SizeRequestMode {
			gtk::SizeRequestMode::HeightForWidth
		}

		fn measure(&self, row: &gtk::Widget, orientation: Orientation, size: i32) -> (i32, i32, i32, i32) {
			let room = if size < 0 { i32::MAX } else { size };
			let Some([(a, wa), (b, wb)]) = self.parts(row, room) else {
				return (0, 0, -1, -1);
			};
			if orientation == Orientation::Horizontal {
				let ((min_a, a), (min_b, b)) = (widths(&a), widths(&b));
				return (min_a.max(min_b), a + GAP + b, -1, -1);
			}
			let (ha, hb) = (height(&a, wa), height(&b, wb));
			let h = if self.beside(wa, wb, room) { ha.max(hb) } else { ha + hb };
			(h, h, -1, -1)
		}

		fn allocate(&self, row: &gtk::Widget, room: i32, h: i32, _baseline: i32) {
			let Some([(a, wa), (b, wb)]) = self.parts(row, room) else {
				return;
			};
			let (ha, hb) = (height(&a, wa), height(&b, wb));
			let (ya, yb) = if self.beside(wa, wb, room) {
				((h - ha) / 2, (h - hb) / 2)
			} else {
				(0, ha)
			};
			a.size_allocate(&gtk::Allocation::new(0, ya, wa, ha), -1);
			b.size_allocate(&gtk::Allocation::new(room - wb, yb, wb, hb), -1);
		}
	}
}

glib::wrapper! {
	/// Where TI puts a result: beside its entry at the right end, or under it when the two do not fit in one line.
	/// The echoes of `Request` and `Text` (`stacked`) always stand under the entry, at the left.
	pub struct RowLayout(ObjectSubclass<imp::RowLayout>)
		@extends gtk::LayoutManager;
}

impl RowLayout {
	fn new(stacked: bool) -> RowLayout {
		let l: RowLayout = glib::Object::new();
		l.imp().stacked.set(stacked);
		l
	}
}

impl CalcView {
	/// The view of `calc` on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId, calc: &Calculator) -> CalcView {
		let history = gio::ListStore::new::<glib::BoxedAnyObject>();
		let rows: Vec<_> = calc.entries.iter().cloned().map(glib::BoxedAnyObject::new).collect();
		history.splice(0, 0, &rows);
		let live = gio::ListStore::new::<gtk::Box>();
		let parts = gio::ListStore::new::<gio::ListStore>();
		parts.extend_from_slice(&[history.clone(), live.clone()]);
		let list = gtk::ListView::builder()
			.model(&gtk::NoSelection::new(Some(gtk::FlattenListModel::new(Some(parts)))))
			.focusable(false)
			.css_classes(["calc-history"])
			.build();
		list.update_property(&[gtk::accessible::Property::Label("History")]);
		// The scrollbar takes its own strip: drawn over the rows it hid the right end of every result.
		let scroll = gtk::ScrolledWindow::builder()
			.child(&list)
			.vexpand(true)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.overlay_scrolling(false)
			.build();
		let stored = entry_line(calc);
		let entry = MathEdit::new();
		// An entry that runs shows as it was typed: its line empties when it ends.
		let typed = tab.runs.try_borrow().ok().and_then(|runs| {
			let mut own = runs.iter().filter(|r| r.pane == Some(pane)).flat_map(Run::texts);
			own.find(|t| same_line(&stored, t)).cloned()
		});
		entry.set_text(kept_line(tab, pane).or(typed).as_ref().unwrap_or(&stored));
		entry.set_hexpand(true);
		entry.add_css_class("calc-entry");
		entry.update_property(&[gtk::accessible::Property::Label("Entry line")]);
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		let running = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		running.set_visible(false);
		running.set_halign(gtk::Align::End);
		running.append(&gtk::Label::new(Some("Calculating…")));
		let stop = gtk::Button::builder()
			.label("Break")
			.tooltip_text("Stop the calculation (F12)")
			.focus_on_click(false)
			.build();
		running.append(&stop);
		root.append(&scroll);
		root.append(&running);
		root.append(&entry);
		let vars = gtk::PopoverMenu::from_model(None::<&gio::MenuModel>);
		vars.set_position(gtk::PositionType::Top);
		vars.set_parent(&root);
		let v = CalcView(Rc::new(Inner {
			root,
			entry,
			vars,
			list,
			history,
			live,
			cells: RefCell::default(),
			tab: tab.downgrade(),
			pane,
			number: tab.app_number(pane),
			running,
			selected: Cell::new(None),
			stored: RefCell::new(stored),
			detached: Cell::new(false),
		}));
		v.list.set_factory(Some(&v.factory()));
		v.scroll_to_end();
		v.show_run();
		if v.run().is_some_and(|r| r.texts().any(|t| *t == v.entry.text())) {
			v.entry.set_entered();
		}
		let weak = Rc::downgrade(&v.0);
		stop.connect_clicked(move |_| {
			if let Some(run) = weak.upgrade().and_then(|v| CalcView(v).run()) {
				run.stop();
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.entry.connect_activate(move |e| {
			if let Some(v) = weak.upgrade() {
				CalcView(v).evaluate(&e.text(), false);
			}
		});
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&v.0);
		keys.connect_key_pressed(move |_, key, _, state| {
			let Some(v) = weak.upgrade().map(CalcView) else {
				return glib::Propagation::Proceed;
			};
			v.key(key, state)
		});
		v.entry.add_controller(keys);
		v
	}

	fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		use gdk::Key;
		if self.entry.composes() {
			return glib::Propagation::Proceed;
		}
		let selected = self.selected.get();
		let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
		// A running entry gets Break, and a program that reads keys its getKey().
		if let Some(run) = self.run()
			&& super::program::key(&run, key, state) == glib::Propagation::Stop
		{
			return glib::Propagation::Stop;
		}
		match key {
			Key::Return | Key::KP_Enter if ctrl => {
				self.evaluate(&self.entry.text(), true);
			}
			Key::c | Key::C if ctrl && selected.is_some() => {
				if let Some(t) = self.selected_text() {
					self.entry.clipboard().set_text(&t);
				}
			}
			Key::Page_Up | Key::KP_Page_Up if !ctrl => self.turn_page(-1.0),
			Key::Page_Down | Key::KP_Page_Down if !ctrl => self.turn_page(1.0),
			Key::Home | Key::KP_Home if ctrl => self.show_first(),
			Key::End | Key::KP_End if ctrl => self.scroll_to_end(),
			// Inside a template Up and Down move between its fields first.
			Key::Up | Key::KP_Up if selected.is_none() && self.entry.move_vertically(true) => {}
			Key::Down | Key::KP_Down if selected.is_none() && self.entry.move_vertically(false) => {}
			Key::Up | Key::KP_Up => self.move_selection(-1),
			Key::Down | Key::KP_Down => self.move_selection(1),
			Key::Return | Key::KP_Enter if selected.is_some() => self.copy_selected(),
			Key::Left | Key::KP_Left if selected.is_some() => self.enter_selected(false),
			Key::Right | Key::KP_Right if selected.is_some() => self.enter_selected(true),
			Key::Delete | Key::KP_Delete if selected.is_some() => self.delete_selected(),
			Key::Home | Key::KP_Home if selected.is_some() => self.select(Some(0)),
			Key::Escape if selected.is_some() => self.select(None),
			_ => {
				// Typing goes back to the entry line.
				if selected.is_some()
					&& (key.to_unicode().is_some() || super::im::typed(key).is_some() || key == Key::BackSpace)
				{
					self.select(None);
				}
				return glib::Propagation::Proceed;
			}
		}
		glib::Propagation::Stop
	}

	/// The history: (input, result) linear texts.
	pub fn rows(&self) -> Vec<(String, String)> {
		(0..self.history.n_items())
			.filter_map(|i| self.row(i as usize, |e| (e.input.clone(), e.display.clone())))
			.collect()
	}

	/// `f` of the `i`-th history entry.
	fn row<R>(&self, i: usize, f: impl FnOnce(&HistoryEntry) -> R) -> Option<R> {
		let o = self.history.item(u32::try_from(i).ok()?)?;
		let o = o.downcast::<glib::BoxedAnyObject>().ok()?;
		let e = o.try_borrow::<HistoryEntry>().ok()?;
		Some(f(&e))
	}

	/// How many history rows have widgets (tests: far fewer than a long history's entries).
	pub fn built_rows(&self) -> usize {
		self.cells().filter(|c| c.child().is_some()).count()
	}

	/// The Calculator it shows.
	pub fn pane(&self) -> PaneId {
		self.pane
	}

	/// The entry that runs.
	fn run(&self) -> Option<Run> {
		let tab = self.tab.upgrade()?;
		let runs = tab.runs.borrow();
		runs.iter().find(|r| r.pane == Some(self.pane)).cloned()
	}

	/// Whether an entry is being evaluated.
	pub fn busy(&self) -> bool {
		self.run().is_some()
	}

	/// Show or hide `Calculating…` and Break. A drawing screen over the page hides them too.
	fn show_run(&self) {
		let busy = self.busy();
		self.running.set_visible(busy && self.entry.is_visible());
		if !busy {
			self.live.remove_all();
		}
	}

	/// Shows what the entry `text` has displayed so far, under the history.
	fn show_output(&self, text: &str, lines: &[String], dropped: usize, left: bool) {
		let adj = self.list.vadjustment();
		let at_end = adj.is_none_or(|a| a.value() + a.page_size() >= a.upper() - 1.0);
		let row = self.live.item(0).and_downcast::<gtk::Box>();
		let layout = row
			.as_ref()
			.and_then(|r| r.layout_manager())
			.and_downcast::<RowLayout>();
		let parts = row.as_ref().and_then(gtk::Box::last_child).and_downcast::<gtk::Box>();
		match parts.filter(|_| layout.is_some_and(|l| l.imp().stacked.get() == left)) {
			Some(p) => fill_output(&p, lines, dropped, left),
			None => {
				let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
				row.add_css_class("calc-row");
				row.set_layout_manager(Some(RowLayout::new(left)));
				row.append(&history_item(text));
				let parts = gtk::Box::new(gtk::Orientation::Vertical, 0);
				fill_output(&parts, lines, dropped, left);
				row.append(&parts);
				// The entry line keeps the keyboard: a program can ask for keys.
				row.set_can_target(false);
				row.set_can_focus(false);
				self.live.splice(0, self.live.n_items(), &[row]);
			}
		}
		if at_end {
			self.scroll_to_end();
		}
	}

	/// Shows the `lines` of the entry `text` as they come, in the view that its Calculator has by then, until the
	/// entry that `run` stops is over.
	fn follow_output(&self, text: String, lines: Arc<Mutex<nspire_basic::Shown>>, run: Arc<AtomicBool>) {
		let tab = self.tab.clone();
		glib::spawn_future_local(async move {
			let (mut wait, mut last) = (OUTPUT_STEP, 0);
			loop {
				glib::timeout_future(wait).await;
				let Some(tab) = tab.upgrade() else { return };
				let pane = tab
					.runs
					.borrow()
					.iter()
					.find(|r| Arc::ptr_eq(&r.stopped, &run))
					.map(|r| r.pane);
				let Some(pane) = pane.flatten() else { return };
				let (texts, dropped, left) = {
					let shown = super::program::shown(&lines);
					let new = |v: &CalcView| shown.changes() != last || v.live.n_items() == 0;
					if shown.changes() == 0 || !tab.calc_at(pane).as_ref().is_some_and(new) {
						continue;
					}
					last = shown.changes();
					(shown.texts(), shown.dropped(), shown.left())
				};
				let start = std::time::Instant::now();
				if let Some(v) = tab.calc_at(pane) {
					v.show_output(&text, &texts, dropped, left);
				}
				drop(tab);
				// Very much text takes time to draw: it comes less often, so that the window has time for the user.
				glib::timeout_future_with_priority(glib::Priority::LOW, OUTPUT_STEP).await;
				wait = OUTPUT_STEP.max(start.elapsed() * 3);
			}
		});
	}

	/// The selected history item: 2n is the n-th entry, 2n + 1 its result.
	pub fn selected(&self) -> Option<usize> {
		self.selected.get()
	}

	fn factory(&self) -> gtk::SignalListItemFactory {
		let factory = gtk::SignalListItemFactory::new();
		let weak = Rc::downgrade(&self.0);
		factory.connect_setup(move |_, cell| {
			let (Some(v), Some(cell)) = (weak.upgrade(), cell.downcast_ref::<gtk::ListItem>()) else {
				return;
			};
			// The items inside take the keyboard, not the row.
			cell.set_focusable(false);
			cell.set_activatable(false);
			let mut cells = v.cells.borrow_mut();
			cells.retain(|c| c.upgrade().is_some());
			cells.push(cell.downgrade());
		});
		let weak = Rc::downgrade(&self.0);
		factory.connect_bind(move |_, cell| {
			let (Some(v), Some(cell)) = (weak.upgrade().map(CalcView), cell.downcast_ref::<gtk::ListItem>()) else {
				return;
			};
			let i = cell.position() as usize;
			if cell.position() >= v.history.n_items() {
				cell.set_child(cell.item().and_downcast_ref::<gtk::Box>());
				return;
			}
			cell.set_child(v.row(i, |e| v.build_row(cell, e)).as_ref());
			if let Some(w) = v.selected.get().filter(|s| s / 2 == i).and_then(|s| v.slot_widget(s)) {
				w.add_css_class("calc-selected");
			}
		});
		factory.connect_unbind(|_, cell| {
			if let Some(cell) = cell.downcast_ref::<gtk::ListItem>() {
				cell.set_child(None::<&gtk::Widget>);
			}
		});
		factory
	}

	fn build_row(&self, cell: &gtk::ListItem, e: &HistoryEntry) -> gtk::Box {
		let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		row.add_css_class("calc-row");
		let shown = e.output.as_deref().map(nspire_basic::output_lines).unwrap_or_default();
		// TI shows the echoes of Request and Text left-aligned on their own line, under the entry.
		let left = e.left && !shown.is_empty();
		row.set_layout_manager(Some(RowLayout::new(left)));
		for (slot, text) in [&e.input, &e.display].into_iter().enumerate() {
			let w = history_item(text);
			w.set_tooltip_text(Some(text));
			self.connect_item(cell, slot, &w);
			let warning = model::warning_text(&e.warnings);
			let w = if slot == 0 && !warning.is_empty() {
				// Only the sign, as in TI: the words would cut the entry on a small page.
				let sign = gtk::Image::from_icon_name("dialog-warning-symbolic");
				sign.add_css_class("warning-sign");
				sign.set_tooltip_text(Some(&warning));
				sign.update_property(&[gtk::accessible::Property::Label(&warning)]);
				let signed = gtk::Box::new(gtk::Orientation::Horizontal, 6);
				signed.append(&sign);
				signed.append(&w);
				signed.upcast()
			} else {
				w
			};
			// A program's lines stand above its result, right-aligned like TI's.
			if slot == 1 && !shown.is_empty() {
				let lines = gtk::Box::new(gtk::Orientation::Vertical, 0);
				fill_output(&lines, &shown, 0, left);
				w.set_halign(gtk::Align::End);
				w.set_margin_top(4);
				lines.append(&w);
				row.append(&lines);
			} else {
				row.append(&w);
			}
		}
		row
	}

	/// The mouse and the keyboard in a history item: as in TI, a click puts the caret in it, Up and Down go on to the
	/// items around it, and Enter copies its selection, else all of it, to the entry line.
	fn connect_item(&self, cell: &gtk::ListItem, slot: usize, w: &gtk::Widget) {
		let (weak, cell) = (Rc::downgrade(&self.0), cell.downgrade());
		let at = move || {
			Some((
				weak.upgrade().map(CalcView)?,
				cell.upgrade()?.position() as usize * 2 + slot,
			))
		};
		let Some(item) = w.downcast_ref::<MathEdit>() else {
			// Text without a caret: a click selects it.
			let click = gtk::GestureClick::new();
			click.connect_released(move |_, _, _, _| {
				if let Some((v, slot)) = at() {
					v.entry.grab_focus();
					v.select(Some(slot));
				}
			});
			w.add_controller(click);
			return;
		};
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let of = item.downgrade();
		let here = at.clone();
		keys.connect_key_pressed(move |keys, key, _, state| {
			let (Some((v, slot)), Some(item)) = (here(), of.upgrade()) else {
				return glib::Propagation::Proceed;
			};
			v.item_key(slot, &item, keys, key, state)
		});
		item.add_controller(keys);
		let focus = gtk::EventControllerFocus::new();
		focus.connect_enter(move |_| {
			if let Some((v, _)) = at() {
				v.select(None);
			}
		});
		item.add_controller(focus);
	}

	fn item_key(
		&self,
		slot: usize,
		item: &MathEdit,
		keys: &gtk::EventControllerKey,
		key: gdk::Key,
		state: gdk::ModifierType,
	) -> glib::Propagation {
		use gdk::Key;
		match key {
			Key::Up | Key::KP_Up => {
				if !item.move_vertically(true) {
					self.entry.grab_focus();
					self.select(Some(slot.saturating_sub(1)));
				}
			}
			Key::Down | Key::KP_Down => {
				if !item.move_vertically(false) {
					self.entry.grab_focus();
					self.select(Some(slot + 1).filter(|&s| s < self.slots()));
				}
			}
			Key::Return | Key::KP_Enter => {
				let text = item.editor().copy().unwrap_or_else(|| item.text());
				self.insert_text(&text);
			}
			// TI's End leaves the history for the entry line.
			Key::Escape | Key::End | Key::KP_End => {
				self.entry.grab_focus();
			}
			_ if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) => {
				return glib::Propagation::Proceed;
			}
			// Typing goes on in the entry line.
			_ if super::im::typed(key).is_some() => {
				self.entry.grab_focus();
				keys.forward(&self.entry);
			}
			_ => return glib::Propagation::Proceed,
		}
		glib::Propagation::Stop
	}

	fn cells(&self) -> impl Iterator<Item = gtk::ListItem> {
		self.cells
			.borrow()
			.iter()
			.filter_map(glib::WeakRef::upgrade)
			.collect::<Vec<_>>()
			.into_iter()
	}

	/// The widget of a history item, while its row is near the visible part.
	fn slot_widget(&self, slot: usize) -> Option<gtk::Widget> {
		let i = u32::try_from(slot / 2).ok()?;
		let row = self.cells().find(|c| c.position() == i).and_then(|c| c.child())?;
		if slot.is_multiple_of(2) {
			row.first_child()
		} else {
			row.last_child()
		}
	}

	fn select(&self, slot: Option<usize>) {
		if let Some(w) = self.selected.get().and_then(|s| self.slot_widget(s)) {
			w.remove_css_class("calc-selected");
		}
		self.selected.set(slot);
		let Some(s) = slot else { return };
		if let Some(w) = self.slot_widget(s) {
			w.add_css_class("calc-selected");
		}
		self.show_row(s / 2);
	}

	/// A history item's expression (2n is entry n, 2n + 1 its result), while its row has widgets.
	pub fn item(&self, slot: usize) -> Option<MathEdit> {
		let w = self.slot_widget(slot)?;
		// A program's result stands under its lines, and an entry after its warning sign.
		std::iter::successors(Some(w), |w| w.last_child()).find_map(|w| w.downcast().ok())
	}

	/// Scroll to the oldest entry.
	pub fn show_first(&self) {
		self.show_row(0);
	}

	/// Page Up (`-1`) and Page Down (`1`): the history moves, the entry line keeps the keyboard.
	fn turn_page(&self, pages: f64) {
		if let Some(a) = self.list.vadjustment() {
			a.set_value(a.value() + pages * a.page_increment());
		}
	}

	fn show_row(&self, i: usize) {
		if let Ok(i) = u32::try_from(i) {
			self.list.scroll_to(i, gtk::ListScrollFlags::NONE, None);
		}
	}

	/// Two for each history entry: the entry and its result.
	fn slots(&self) -> usize {
		self.history.n_items() as usize * 2
	}

	/// Left or Right on a selected item: the caret goes into it.
	fn enter_selected(&self, end: bool) {
		if let Some(item) = self.selected.get().and_then(|s| self.item(s)) {
			item.grab_focus();
			item.edit(|e| if end { e.end() } else { e.home() });
		}
	}

	/// Up (`-1`) and Down (`1`): from the entry line, Up selects the newest result, then its entry, then the
	/// result before; Down past the newest result returns to the entry line.
	fn move_selection(&self, delta: isize) {
		let slots = self.slots();
		let next = match self.selected.get() {
			None if delta < 0 => slots.checked_sub(1),
			None => None,
			Some(s) => s
				.checked_add_signed(delta)
				.map_or(Some(0), |n| (n < slots).then_some(n)),
		};
		self.select(next);
	}

	fn selected_text(&self) -> Option<String> {
		let s = self.selected.get()?;
		self.row(s / 2, |e| if s % 2 == 0 { e.input.clone() } else { e.display.clone() })
	}

	fn copy_selected(&self) {
		let text = self.selected_text();
		self.select(None);
		if let Some(t) = text {
			self.insert_text(&t);
		}
	}

	/// Delete on a selected item removes its history pair, as one undo step.
	fn delete_selected(&self) {
		let (Some(s), Some(tab)) = (self.selected.get(), self.tab.upgrade()) else {
			return;
		};
		let edit = Edit::Calculator {
			pane: self.pane,
			edit: CalculatorEdit::Remove(s / 2),
		};
		self.select(None);
		if let Some(i) = u32::try_from(s / 2)
			.ok()
			.filter(|_| tab.apply_from(edit, Some(self.pane)))
		{
			self.history.remove(i);
		}
		let slots = self.slots();
		self.select((slots > 0).then(|| s.min(slots - 1)));
	}

	/// Insert linear text at the entry line's caret (in 2D where it parses) and give it the keyboard.
	pub fn insert_text(&self, text: &str) {
		if !self.entry.is_editable() {
			return;
		}
		self.entry.insert_text(text);
		self.entry.grab_focus();
	}

	/// A menu item's text (`factor(▮)`, see `model::calcmenu::apply`) at the entry line's caret.
	pub fn insert_item(&self, spec: &str) {
		if !self.entry.is_editable() {
			return;
		}
		self.entry.put(|e| calcmenu::apply(e, spec));
		self.entry.grab_focus();
	}

	/// The Variables menu (also Actions ▸ Recall Definition): the problem's variables and functions by name;
	/// choosing one inserts it. A grey `<none>` when the problem has none.
	pub fn show_variables(&self) {
		self.vars.set_menu_model(Some(&self.variables_menu()));
		if let Some(b) = self.entry.compute_bounds(&self.root) {
			let r = gdk::Rectangle::new(b.x() as i32, b.y() as i32, b.width() as i32, b.height() as i32);
			self.vars.set_pointing_to(Some(&r));
		}
		self.vars.popup();
	}

	/// The Variables menu's entries.
	pub fn variables_menu(&self) -> gio::Menu {
		let menu = gio::Menu::new();
		let Some(tab) = self.tab.upgrade() else { return menu };
		let mut names: Vec<String> = tab
			.doc
			.borrow()
			.problem(self.pane.problem)
			.map(|p| p.variables())
			.unwrap_or_default()
			.into_iter()
			.filter(|v| !v.is_hidden())
			.map(|v| v.name)
			.collect();
		names.sort_by_key(|n| n.to_lowercase());
		for n in &names {
			let i = gio::MenuItem::new(Some(n), None);
			i.set_action_and_target_value(Some("win.calc-insert"), Some(&n.to_variant()));
			menu.append_item(&i);
		}
		if names.is_empty() {
			menu.append(Some("<none>"), Some("win.unavailable"));
		}
		menu
	}

	/// Shows the end of the newest entry, which can be higher than the page. A new row has its height only after a
	/// frame or two, and the entry line can change its own: the first frames each scroll again. Who scrolls away from
	/// lines that still come stays there.
	fn scroll_to_end(&self) {
		let (frames, last) = (Cell::new(0), Cell::new(f64::NAN));
		let live = self.live.clone();
		self.list.add_tick_callback(move |list, _| {
			if let Some(adj) = list.vadjustment() {
				let end = adj.upper() - adj.page_size();
				if last.replace(end) != end || live.n_items() == 0 {
					adj.set_value(end);
				}
			}
			frames.set(frames.get() + 1);
			if frames.get() < 5 {
				glib::ControlFlow::Continue
			} else {
				glib::ControlFlow::Break
			}
		});
	}

	/// Evaluate an entry (Enter; `approx` for Ctrl+Enter) and add it to the history. One typed while another runs
	/// waits for that.
	pub fn evaluate(&self, text: &str, approx: bool) {
		let entry = (text.trim().to_owned(), approx);
		let Some(tab) = self.tab.upgrade().filter(|_| !entry.0.is_empty()) else {
			return;
		};
		let mut runs = tab.runs.borrow_mut();
		if let Some(run) = runs.iter_mut().find(|r| r.pane == Some(self.pane)) {
			// The line shows what was entered last until something is typed: Enter there asks for nothing.
			if !self.entry.is_entered() {
				self.select(None);
				run.next.push(entry);
				self.entry.set_entered();
			}
			return;
		}
		drop(runs);
		self.select(None);
		self.start(&tab, self.pane, vec![entry]);
	}

	/// Runs `entries` one after the other for the Calculator `pane`.
	fn start(&self, tab: &DocTab, pane: PaneId, mut entries: Vec<(String, bool)>) {
		if entries.is_empty() {
			return;
		}
		let (text, approx) = entries.remove(0);
		let mut settings = tab.doc.borrow().display_settings();
		if approx {
			settings.calculation = CalculationMode::Approximate;
		}
		let node = match nspire_math::parse(&text) {
			Ok(n) => n,
			Err(e) => {
				let entry = model::history_entry(&text, None, &Err(format!("Error: {}", e.message)));
				self.commit(tab, pane, &text, entry, &[], &[]);
				return self.start(tab, pane, entries);
			}
		};
		let cas = tab.cas(pane.problem);
		let stopped = Arc::<AtomicBool>::default();
		tab.runs.borrow_mut().push(Run {
			pane: Some(pane),
			app: tab.app_number(pane),
			view: self.clone(),
			text: text.clone(),
			engine: cas.clone(),
			stopped: stopped.clone(),
			after: tab.newest_step(),
			next: entries,
		});
		tab.undo_changed();
		if self.entry.text().trim() == text {
			self.entry.set_entered();
		}
		let own = stopped.clone();
		let weak = Rc::downgrade(&self.0);
		glib::timeout_add_local_once(BUSY_DELAY, move || {
			if let Some(v) = weak.upgrade() {
				CalcView(v).show_run();
			}
		});
		// This Calculator's `Ans`, from its history.
		let ans = match tab.doc.borrow().pane(pane).and_then(|p| p.app()) {
			Ok(App::Calculator(c)) => model::last_answer(&c.entries),
			_ => None,
		};
		let v = self.clone();
		// Programs run on the engine's thread; their dialogs come back here.
		let (dialogs, asked) = async_channel::unbounded();
		if let Some(w) = tab.window() {
			let weak = Rc::downgrade(&self.0);
			super::program::serve_dialogs(w.win.clone().upcast(), asked, move |screen| {
				if let Some(v) = weak.upgrade() {
					CalcView(v).show_drawing(screen);
				}
			});
		}
		// TI draws on the handheld and in the handheld view only.
		let screen = (tab.preview() == PageSize::Handheld).then(Arc::<DrawScreen>::default);
		let mut io = super::program::ProgramIo::new(dialogs, &cas, stopped.clone(), screen.clone());
		let lines = io.lines.clone();
		self.follow_output(text.clone(), lines.clone(), stopped.clone());
		glib::spawn_future_local(async move {
			let n = node.clone();
			let result = cas
				.call(move |c| {
					c.set_ans(ans);
					let before = c.variables();
					// Break while it waited.
					if stopped.load(Ordering::Relaxed) {
						let r = Err(model::error_text(&nspire_cas::CasError::ti(180)));
						return (r, None, before.clone(), before);
					}
					let limit = c.set_timeout(ENTRY_LIMIT);
					c.show_warnings(true);
					let r = nspire_basic::run_entry(c, &n, &settings, &mut io);
					c.show_warnings(false);
					c.set_timeout(limit);
					let at = r.as_ref().err().and_then(|e| e.program.clone().zip(e.line));
					let r = r.map_err(|e| model::error_text(&e.error));
					(r, at, before, c.variables())
				})
				.await;
			if let Some(s) = screen {
				s.finish(result.as_ref().is_none_or(|r| r.0.is_err()));
			}
			let Some(tab) = v.tab.upgrade() else { return };
			let run = tab.runs.borrow().iter().position(|r| Arc::ptr_eq(&r.stopped, &own));
			// The document closed, its Calculator is gone, or Undo took the entry back.
			let run = run.map(|i| tab.runs.borrow_mut().remove(i));
			let Some((pane, next)) = run.and_then(|r| Some((r.pane?, r.next))) else {
				return;
			};
			let v = tab.calc_at(pane).unwrap_or(v);
			let (r, at, before, after) = result.unwrap_or_else(|| {
				let r = Err("Error: Internal error".to_owned());
				(r, None, Vec::new(), Vec::new())
			});
			let mut entry = model::history_entry(&text, Some(&node), &r);
			let lines = std::mem::take(&mut *super::program::shown(&lines));
			// What a program showed (Disp, Text), saved with the entry as TI does.
			entry.left = lines.left();
			entry.output = nspire_basic::output_tree(&lines.into_lines(), entry.left);
			v.commit(&tab, pane, &text, entry, &before, &after);
			tab.follow_cas(pane.problem, &cas);
			if let (Some((name, line)), Err(text)) = (at, r) {
				super::progactions::failed(&tab, pane, &name, line, &text);
			}
			v.start(&tab, pane, next);
		});
	}

	/// The drawing screen of the running program, over the history and the entry line until a key leaves it.
	fn show_drawing(&self, screen: Arc<DrawScreen>) {
		if self.detached.get() {
			return;
		}
		let (keys, back) = (Rc::downgrade(&self.0), Rc::downgrade(&self.0));
		super::drawscreen::open(
			&self.root,
			screen,
			move |key, state| {
				let run = keys.upgrade().and_then(|v| CalcView(v).run());
				run.map_or(glib::Propagation::Proceed, |r| super::program::key(&r, key, state))
			},
			move || {
				if let Some(v) = back.upgrade().map(CalcView) {
					v.show_run();
					v.scroll_to_end();
					v.entry.grab_focus();
				}
			},
		);
	}

	/// Add `entry` to the history of `pane`. The entry line empties when it still holds `ran`, the text of the entry.
	fn commit(
		&self,
		tab: &DocTab,
		pane: PaneId,
		ran: &str,
		entry: HistoryEntry,
		before: &[nspire_cas::Variable],
		after: &[nspire_cas::Variable],
	) {
		// Focus stays where somebody went while a long entry ran.
		let away = self.running.is_visible() && self.root.focus_child().is_none();
		self.show_run();
		let vars = tab
			.doc
			.borrow()
			.problem(pane.problem)
			.map(|p| p.variables())
			.unwrap_or_default();
		let mut edits = vec![Edit::Calculator {
			pane,
			edit: CalculatorEdit::Push(entry.clone()),
		}];
		let empties = self.entry.text().trim() == ran;
		// What the document has: a view that was left does not know what a later one stored.
		let line = if self.detached.get() {
			stored_line(&tab.doc.borrow(), pane)
		} else {
			self.stored.borrow().clone()
		};
		let stale = same_line(&line, ran) || empties && !line.is_empty() && !self.detached.get();
		// The stored entry line empties in the same step, so Undo takes back both.
		if stale {
			edits.push(Edit::Calculator {
				pane,
				edit: CalculatorEdit::SetEntryLine(None),
			});
		}
		edits.extend(model::variable_edits(pane.problem, &vars, before, after));
		if tab.transaction("Calculate", edits, Some(pane), true) {
			self.history.append(&glib::BoxedAnyObject::new(entry));
			if empties {
				self.entry.set_text("");
			}
			if stale {
				self.stored.borrow_mut().clear();
			}
			if kept_line(tab, pane).is_some_and(|l| l == ran) {
				let mut lines = tab.calc_lines.borrow_mut();
				lines.retain(|n, _| Some(*n) != tab.app_number(pane));
			}
			self.scroll_to_end();
		}
		// A drawing screen over the page keeps the keys.
		if self.entry.is_visible() && !away {
			self.entry.grab_focus();
		}
	}

	/// The page is re-rendered: this view never stores again.
	pub fn detach(&self) {
		self.detached.set(true);
	}

	/// Keep an entry line that the document does not hold, for the view that shows this Calculator next. One that it
	/// holds comes from there: Undo may have changed it.
	pub fn keep_line(&self) {
		let (Some(tab), Some(number)) = (self.tab.upgrade(), self.number) else {
			return;
		};
		let text = self.entry.text().trim().to_owned();
		let mut lines = tab.calc_lines.borrow_mut();
		if text.is_empty() || text == *self.stored.borrow() {
			lines.remove(&number);
		} else {
			lines.insert(number, text);
		}
	}

	/// Store the entry line in the document when it changed. Text that does not parse stays out (the document
	/// holds the entry line as a math tree), and [`CalcView::keep_line`] has it. An entry that runs is still in the line, until something else is typed: a
	/// Save or a question before the document closes must not miss it.
	pub fn flush(&self) {
		if self.detached.get() {
			return;
		}
		let Some(tab) = self.tab.upgrade() else { return };
		let text = self.entry.text().trim().to_owned();
		if text == *self.stored.borrow() {
			return;
		}
		let expr = match text.as_str() {
			"" => None,
			t => match nspire_math::parse(t) {
				Ok(n) => Some(n),
				Err(_) => return,
			},
		};
		let edit = Edit::Calculator {
			pane: self.pane,
			edit: CalculatorEdit::SetEntryLine(expr),
		};
		if tab.apply_from(edit, Some(self.pane)) {
			// The line still holds the entry that runs: Undo takes back the entry, not the line.
			for r in tab.runs.borrow_mut().iter_mut() {
				if r.pane == Some(self.pane) && r.texts().last() == Some(&text) {
					r.after = tab.newest_step();
				}
			}
			*self.stored.borrow_mut() = text;
		}
	}

	/// Actions ▸ Clear History. The entry line keeps what was typed.
	pub fn clear_history(&self) {
		let Some(t) = self.tab.upgrade() else { return };
		let edit = Edit::Calculator {
			pane: self.pane,
			edit: CalculatorEdit::Clear,
		};
		self.select(None);
		if t.apply_from(edit, Some(self.pane)) {
			self.history.remove_all();
		}
	}
}
