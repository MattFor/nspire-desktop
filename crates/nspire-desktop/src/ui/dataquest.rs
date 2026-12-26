//! Vernier DataQuest on recorded and live runs (TI 6.3, ui-reference 12.26). The left column holds Start Collection, the
//! details of the view (collection settings for Meter, the runs, readings and analyses for Graph and Table) and the
//! three view buttons; the rest of the page shows the view. A Go! sensor on the computer collects live data; items for
//! other sensors are shown insensitive with TI's wording.

mod analysis;
mod calibrate;
mod collect;
mod columns;
mod dialogs;
mod events;
mod graph;
mod menu;
mod offline;
mod replay;
mod send;
mod sensors;
mod table;
mod trigger;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;
use nspire_doc::apps::{
	App, DataColumn, DataWorld, EVENTS_WITH_ENTRY, GRAPH, GraphHelper, HelperKind, METER, NewApp, Run, SELECTED_EVENTS,
	TABLE, TIME_BASED, Vernier, VernierEdit, data_world,
};
use nspire_doc::{Document, Edit, PaneId};
use nspire_math::format::AngleMode;

use self::columns::Target;
use self::dialogs::Make;
use self::graph::{Tool, Trace};
pub use self::menu::tools_menu;
pub use self::sensors::simulate_sensors;
use self::table::Table;
use super::editor::{DocTab, WeakTab};

/// `vst:printAllflags` **[TI]**: the view shown, or one bit for each view, above it.
const PRINT_SHOWN: u8 = 1;
/// See [`PRINT_SHOWN`].
const PRINT_ALL: u8 = (METER | GRAPH | TABLE) << 1;

/// A DataQuest pane. Clones share it.
#[derive(Clone)]
pub struct DataQuestView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Box,
	/// Meter, Graph and Table.
	pub stack: gtk::Stack,
	/// The view buttons, in that order.
	pub buttons: [gtk::ToggleButton; 3],
	/// The left column.
	side: gtk::Box,
	/// Start Collection, and Stop Collection while one goes on.
	pub start: gtk::Button,
	/// Keep Current Reading, in the modes that take events.
	pub keep: gtk::Button,
	live: collect::Live,
	/// Pause, Stop and Advance One in its place while a run plays back.
	pub player: [gtk::Button; 3],
	/// The details of the view shown.
	details: gtk::Box,
	/// The graph.
	pub area: gtk::DrawingArea,
	/// The table's scroller.
	table: gtk::ScrolledWindow,
	/// The name of the only run, over the table.
	pub run_name: gtk::Label,
	/// The table, made again when the columns change.
	cells: RefCell<Option<Rc<Table>>>,
	/// The data changed while another view showed.
	table_waits: Cell<bool>,
	/// The page is gone: typed cells have no place to go.
	detached: Cell<bool>,
	page: RefCell<Rc<Vernier>>,
	world: RefCell<Rc<DataWorld>>,
	playback: RefCell<Option<replay::Playback>>,
	tab: WeakTab,
	pane: PaneId,
	quiet: Cell<bool>,
	/// The region of x selected on the graph.
	region: Cell<Option<(f64, f64)>>,
	/// The x of the examined reading.
	cursor: Cell<Option<f64>>,
	/// What dragging on the graph does.
	tool: Cell<Tool>,
	/// The prediction being drawn.
	drawn: RefCell<Vec<(f64, f64)>>,
}

impl std::ops::Deref for DataQuestView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

fn add_css() {
	thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
	if DONE.replace(true) {
		return;
	}
	if let Some(display) = gdk::Display::default() {
		let p = gtk::CssProvider::new();
		p.load_from_string(
			".dataquest-side { border-right: 1px solid alpha(currentColor, 0.2); }\n\
			 .dataquest-side button { padding: 2px 4px; min-width: 0; min-height: 0; font-size: 0.9em; }\n\
			 .dataquest-detail-head { font-weight: bold; }\n\
			 .dataquest-meter-unit { font-size: 1.6em; }\n\
			 .dataquest-struck { text-decoration: line-through; opacity: 0.55; }\n\
			 .dataquest-run { font-weight: bold; background: alpha(currentColor, 0.12); padding: 2px 6px; }",
		);
		gtk::style_context_add_provider_for_display(&display, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	}
}

fn label(text: &str, class: &str) -> gtk::Label {
	let l = gtk::Label::new(Some(text));
	l.set_xalign(0.0);
	if !class.is_empty() {
		l.add_css_class(class);
	}
	l
}

/// A meter: the marker of its column, the reading and the name.
fn meter_row(column: Option<&DataColumn>, reading: &gtk::Label, name: &str) -> gtk::Box {
	let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	if let Some(c) = column {
		top.append(&graph::swatch(c, false));
	}
	reading.set_xalign(1.0);
	reading.set_hexpand(true);
	top.append(reading);
	let name = label(name, "");
	name.set_xalign(1.0);
	let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
	row.append(&top);
	row.append(&name);
	row
}

/// The titles of analyses, each kind numbered from its second.
fn numbered<'a>(kinds: impl Iterator<Item = &'a HelperKind>) -> Vec<String> {
	let mut seen: Vec<std::mem::Discriminant<HelperKind>> = Vec::new();
	kinds
		.map(|k| {
			let d = std::mem::discriminant(k);
			seen.push(d);
			analysis::title(k, seen.iter().filter(|s| **s == d).count())
		})
		.collect()
}

impl DataQuestView {
	/// The view of the DataQuest page on `pane`; `world` is its problem's recorded data.
	pub fn new(tab: &DocTab, pane: PaneId, page: &Vernier, world: DataWorld) -> DataQuestView {
		add_css();
		let side = gtk::Box::new(gtk::Orientation::Vertical, 6);
		side.add_css_class("dataquest-side");
		side.set_size_request(150, -1);
		side.set_hexpand(false);
		let start = gtk::Button::with_label("Start Collection");
		start.set_margin_top(6);
		start.set_margin_start(6);
		start.set_margin_end(6);
		side.append(&start);
		let keep = gtk::Button::with_label("Keep Current Reading");
		keep.set_margin_start(6);
		keep.set_margin_end(6);
		side.append(&keep);
		let player = ["Pause", "Stop", "Advance One"].map(gtk::Button::with_label);
		for b in &player {
			b.set_margin_start(6);
			b.set_margin_end(6);
			b.set_visible(false);
			side.append(b);
		}
		player[0].set_margin_top(6);
		let details = gtk::Box::new(gtk::Orientation::Vertical, 4);
		details.set_margin_start(6);
		details.set_margin_end(6);
		// A long list of analyses scrolls; the view buttons stay in reach.
		let scroll = gtk::ScrolledWindow::builder()
			.child(&details)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.vexpand(true)
			.build();
		side.append(&scroll);
		let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		bar.add_css_class("linked");
		bar.set_margin_start(6);
		bar.set_margin_end(6);
		bar.set_margin_bottom(6);
		let buttons = ["Meter", "Graph", "Table"].map(gtk::ToggleButton::with_label);
		for b in &buttons {
			b.set_hexpand(true);
			if b != &buttons[0] {
				b.set_group(Some(&buttons[0]));
			}
			bar.append(b);
		}
		side.append(&bar);

		let stack = gtk::Stack::new();
		stack.set_hexpand(true);
		stack.set_vexpand(true);
		let area = gtk::DrawingArea::new();
		area.update_property(&[gtk::accessible::Property::Label("Graph")]);
		stack.add_named(&area, Some("graph"));
		let table = gtk::ScrolledWindow::builder().vexpand(true).build();
		let run_name = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::End).build();
		run_name.add_css_class("dataquest-run");
		let named = gtk::Box::new(gtk::Orientation::Vertical, 0);
		named.append(&run_name);
		named.append(&table);
		stack.add_named(&named, Some("table"));

		let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		root.append(&side);
		root.append(&stack);
		root.update_property(&[gtk::accessible::Property::Label("Vernier DataQuest")]);
		let v = DataQuestView(Rc::new(Inner {
			root,
			stack,
			buttons,
			side,
			start,
			keep,
			live: collect::Live::default(),
			player,
			details,
			area,
			table,
			run_name,
			cells: RefCell::default(),
			table_waits: Cell::new(false),
			detached: Cell::new(false),
			page: RefCell::new(Rc::new(page.clone())),
			world: RefCell::new(Rc::new(world)),
			playback: RefCell::default(),
			tab: tab.downgrade(),
			pane,
			quiet: Cell::new(true),
			region: Cell::new(None),
			cursor: Cell::new(None),
			tool: Cell::new(Tool::Region),
			drawn: RefCell::default(),
		}));
		v.side.set_visible(!page.details_hidden);
		v.connect_graph();
		v.resume_collection();
		v.fill_meters();
		v.fill_table();
		v.show(stored_view(page));
		for (b, view) in v.buttons.iter().zip([METER, GRAPH, TABLE]) {
			let weak = Rc::downgrade(&v.0);
			b.connect_toggled(move |b| {
				if let Some(v) = weak.upgrade().map(DataQuestView)
					&& b.is_active()
					&& !v.quiet.get()
				{
					v.set_view(view);
				}
			});
		}
		let commands = ["replay-pause", "replay-start", "replay-step", "collect", "keep"];
		for (b, command) in v.player.iter().chain([&v.start, &v.keep]).zip(commands) {
			let weak = Rc::downgrade(&v.0);
			b.connect_clicked(move |_| {
				if let Some(v) = weak.upgrade().map(DataQuestView) {
					v.menu(command);
				}
			});
		}
		v.quiet.set(false);
		sensors::attach(&v);
		v.start_changed();
		v
	}

	/// The page as the document stores it.
	pub fn page(&self) -> Rc<Vernier> {
		self.live_page().unwrap_or_else(|| self.page.borrow().clone())
	}

	/// The data the views show: the recorded data of the page's problem, what has played back of it, or a collection
	/// that goes on.
	pub fn world(&self) -> Rc<DataWorld> {
		let live = self.live_world().or_else(|| self.played_world());
		live.unwrap_or_else(|| self.recorded())
	}

	/// The recorded data of the page's problem.
	fn recorded(&self) -> Rc<DataWorld> {
		self.world.borrow().clone()
	}

	/// The columns of the Table view.
	pub fn table(&self) -> Option<gtk::ColumnView> {
		self.cells.borrow().as_ref().map(|t| t.view.clone())
	}

	/// Stores a cell still being typed, and what a collection has read.
	pub fn flush(&self) {
		self.store_collection();
		let table = self.cells.borrow().clone();
		if let Some(t) = table.filter(|_| !self.detached.get()) {
			t.flush(self);
		}
	}

	/// The view is going away.
	pub fn detach(&self) {
		self.detached.set(true);
		self.stop_playback();
		self.leave_collection();
	}

	/// The region of x selected on the graph.
	pub fn region(&self) -> Option<(f64, f64)> {
		self.region.get()
	}

	/// What dragging on the graph does.
	pub fn tool(&self) -> Tool {
		self.tool.get()
	}

	/// Whether the left column shows.
	pub fn details_shown(&self) -> bool {
		self.side.is_visible()
	}

	/// The angle mode functions of x follow.
	fn angle(&self) -> AngleMode {
		self.tab
			.upgrade()
			.map_or(AngleMode::Radian, |t| t.doc.borrow().display_settings().angle)
	}

	/// Reads the page and the data again after an edit; the selected region and the examined reading stay.
	pub fn reload(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let (page, world) = {
			let doc = tab.doc.borrow();
			let Ok(App::Vernier(page)) = doc.pane(self.pane).and_then(|p| p.app()) else {
				return;
			};
			let world = doc.problem(self.pane.problem).map(|p| data_world(p.element()));
			(page, world.unwrap_or_default())
		};
		let meters = page.hidden_meters != self.page().hidden_meters || world.sensors != self.recorded().sensors;
		let runs = world.runs != self.recorded().runs;
		let table = runs || page.table != self.page().table;
		let view = stored_view(&page);
		self.side.set_visible(!page.details_hidden);
		self.page.replace(Rc::new(page));
		self.world.replace(Rc::new(world));
		if runs {
			self.stop_playback();
		}
		self.collection_reloaded();
		if meters {
			self.fill_meters();
		}
		// Folding an analysis keeps the row the keyboard is on.
		if !self.quiet.get() {
			self.show(view);
		}
		if table {
			self.fill_table();
		}
		self.start_changed();
		self.area.queue_draw();
	}

	/// Shows other data in the same views.
	fn data_changed(&self) {
		let view = self.view();
		self.fill_table();
		self.fill_meters();
		self.show(view);
		self.area.queue_draw();
	}

	/// Applies one edit of the page or its data.
	fn edit(&self, edit: VernierEdit) -> bool {
		let pane = self.pane;
		let label = Edit::Vernier {
			pane,
			edit: edit.clone(),
		}
		.label();
		self.edits(label, vec![edit])
	}

	/// Applies several as the one undo step `label`. Every edit passes here, so a fit follows whatever changes its data.
	fn edits(&self, label: &str, edits: Vec<VernierEdit>) -> bool {
		let Some(tab) = self.tab.upgrade() else { return false };
		let pane = self.pane;
		let old = tab.doc.borrow().problem(pane.problem).map(|p| data_world(p.element()));
		let old = old.unwrap_or_default();
		let refits = |doc: &Document| analysis::refits(doc, pane.problem, &old);
		let all = edits.into_iter().map(|edit| Edit::Vernier { pane, edit }).collect();
		tab.transaction_then(label, all, refits, Some(pane), false)
	}

	/// Shows the menu for the state the page is in now; edits do it themselves.
	fn menu_changed(&self) {
		self.start_changed();
		if let Some(tab) = self.tab.upgrade()
			&& let Some(win) = tab.window()
		{
			win.document_edited(&tab, false);
		}
	}

	/// The view shown: [`METER`], [`GRAPH`] or [`TABLE`].
	pub fn view(&self) -> u8 {
		match self.stack.visible_child_name().as_deref() {
			Some("graph") => GRAPH,
			Some("table") => TABLE,
			_ => METER,
		}
	}

	/// Shows a view; the page keeps the one it stores.
	pub fn show(&self, view: u8) {
		let (name, i) = match view {
			GRAPH => ("graph", 1),
			TABLE => ("table", 2),
			_ => ("meter", 0),
		};
		self.stack.set_visible_child_name(name);
		if self.table_waits.get() {
			self.fill_table();
		}
		let quiet = self.quiet.replace(true);
		self.buttons[i].set_active(true);
		self.quiet.set(quiet);
		self.refresh_details();
	}

	/// Fills the left column for the view shown.
	fn refresh_details(&self) {
		while let Some(c) = self.details.first_child() {
			self.details.remove(&c);
		}
		let world = self.world();
		let add = |text: &str, class: &str| self.details.append(&label(text, class));
		if self.view() == METER {
			let mode = match world.mode {
				Some(1) => "Time Based",
				Some(2) => "Events with Entry",
				Some(3) => "Selected Events",
				Some(4) => "Photogate Timing",
				Some(5) => "Drop Counting",
				_ => "",
			};
			if self.events().is_some() {
				let averaged = if world.average { "Average over 10 s" } else { "" };
				let name = self.event_column().name;
				for (text, class) in [
					("Mode", "dataquest-detail-head"),
					(mode, ""),
					("Event Name", "dataquest-detail-head"),
					(&name, ""),
					(averaged, ""),
				] {
					add(text, class);
				}
				return;
			}
			let (interval, duration) = self.timing();
			let rate = interval
				.filter(|i| *i > 0.0)
				.map(|i| format!("{} samples/s", analysis::plain(1.0 / i)));
			let duration = duration.map(|d| format!("{} s", analysis::plain(d)));
			let mode = if world.strip && world.mode == Some(TIME_BASED) {
				format!("{mode} (Strip Chart)")
			} else {
				mode.to_owned()
			};
			for (head, value) in [("Mode", Some(mode)), ("Rate", rate), ("Duration", duration)] {
				add(head, "dataquest-detail-head");
				add(&value.unwrap_or_default(), "");
			}
			for (i, line) in self.trigger_lines().iter().enumerate() {
				if i == 0 {
					add("Triggering", "dataquest-detail-head");
				}
				let l = label(line, "");
				l.set_wrap(true);
				self.details.append(&l);
			}
			return;
		}
		if self.view() == TABLE {
			world.runs.iter().for_each(|r| add(&r.name, "dataquest-run"));
			return;
		}
		// The examined reading, or the last one of each run.
		let shown = self.shown_graphs();
		let mut run = String::new();
		let mut examined: Vec<Trace> = Vec::new();
		for &g in &shown {
			let traces = self.traces(g).into_iter().enumerate();
			examined.extend(traces.filter(|(i, _)| self.examines(g, *i)).map(|(_, t)| t));
		}
		for t in examined {
			let at = match self.cursor.get() {
				Some(x) => self.value_at(&t, x),
				None => t.points().last().copied(),
			};
			// TI shows the last reading also where the run has no x for it.
			let last = t.y().values.iter().rev().flatten().next().copied();
			let reading = |c: &DataColumn, v: Option<f64>| {
				let v = v.map_or("---".to_owned(), |v| c.show(v).replace('-', "\u{2212}"));
				format!("{v} {}", c.unit).trim_end().to_owned()
			};
			if run != t.run().name {
				run.clone_from(&t.run().name);
				add(&run, "dataquest-run");
				add(&reading(t.x(), at.map(|p| p.0)), "");
			}
			let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
			row.append(&graph::swatch(t.y(), true));
			row.append(&label(&reading(t.y(), at.map(|p| p.1).or(last)), ""));
			row.set_tooltip_text(Some(&t.y().heading()));
			self.details.append(&row);
			let ends = self.region.get().filter(|_| self.page().delta);
			if let Some((p, q)) = ends.and_then(|(a, b)| self.value_at(&t, a).zip(self.value_at(&t, b))) {
				add(&format!("Δx: {} {}", t.x().show(q.0 - p.0), t.x().unit), "");
				add(&format!("Δy: {} {}", t.y().show(q.1 - p.1), t.y().unit), "");
			}
			if let Some(m) = at.filter(|_| self.page().tangent).and_then(|p| self.slope_at(&t, p.0)) {
				add(&format!("Slope: {}", analysis::rounded(m)), "");
			}
		}
		self.add_analyses();
	}

	/// The analyses under the readings: a title that folds its figures, as TI's arrows do.
	fn add_analyses(&self) {
		let all = self.all_helpers();
		let titles = numbered(all.iter().map(|h| &h.kind));
		for (i, (h, title)) in all.iter().zip(titles).enumerate() {
			let Some(t) = self.trace_of(h) else { continue };
			let mut lines = analysis::figures(h, &analysis::points(t.x(), t.y(), h.range), analysis::DETAILS);
			if let Some((x, f)) = self
				.cursor
				.get()
				.zip(self.curve(&h.kind))
				.filter(|_| menu::is_curve(&h.kind))
			{
				lines.push(format!("Value: {}", t.y().show(f(x))));
			}
			let body = label(&lines.join("\n"), "");
			body.set_wrap(true);
			body.set_selectable(true);
			let fold = gtk::Expander::builder()
				.label(title.trim_end_matches(':'))
				.child(&body)
				.expanded(h.expanded != 0)
				.build();
			let weak = Rc::downgrade(&self.0);
			fold.connect_expanded_notify(move |f| {
				if let Some(v) = weak.upgrade().map(DataQuestView) {
					let open = if f.is_expanded() { dialogs::EXPANDED } else { 0 };
					let quiet = v.quiet.replace(true);
					v.change_helper(i, |h| h.expanded = open);
					v.quiet.set(quiet);
				}
			});
			self.details.append(&fold);
		}
	}

	/// View ▸ Meter, Graph or Table: shows it and stores it in the page, as TI does.
	pub fn set_view(&self, view: u8) {
		self.show(view);
		if view != stored_view(&self.page()) {
			self.edit(VernierEdit::SetView(view));
		}
	}

	/// The names of the columns, each once, as the variable lists offer them.
	pub fn column_names(&self) -> Vec<String> {
		let mut out: Vec<String> = Vec::new();
		for c in self.world().runs.iter().flat_map(|r| &r.columns) {
			if !out.contains(&c.name) {
				out.push(c.name.clone());
			}
		}
		out
	}

	/// Whether Examine Settings shows a reading of trace `i` of a graph.
	fn examines(&self, graph: usize, i: usize) -> bool {
		let page = self.page();
		let graph = page.graphs.get(graph);
		graph.and_then(|g| g.examined.get(i)).copied().unwrap_or(true)
	}

	/// Whether a graph shown has readings.
	pub fn has_data(&self) -> bool {
		let shown = self.shown_graphs();
		shown
			.into_iter()
			.flat_map(|g| self.traces(g))
			.any(|t| !t.points().is_empty())
	}

	/// The analyses of a graph.
	fn helpers(&self, graph: usize) -> Vec<GraphHelper> {
		self.page()
			.graphs
			.get(graph)
			.map(|g| g.helpers.clone())
			.unwrap_or_default()
	}

	/// The analyses of both graphs, in the order the menu and the details list them.
	pub fn all_helpers(&self) -> Vec<GraphHelper> {
		self.page().graphs.iter().flat_map(|g| g.helpers.clone()).collect()
	}

	fn trace_of(&self, h: &GraphHelper) -> Option<Trace> {
		(0..2).flat_map(|g| self.traces(g)).find(|t| t.y().id == Some(h.trace))
	}

	/// The graph analysis number `i` of [`Self::all_helpers`] is on, and its place there.
	fn helper_at(&self, mut i: usize) -> Option<(usize, usize)> {
		for (g, graph) in self.page().graphs.iter().enumerate() {
			if i < graph.helpers.len() {
				return Some((g, i));
			}
			i -= graph.helpers.len();
		}
		None
	}

	fn change_helper(&self, i: usize, f: impl FnOnce(&mut GraphHelper)) {
		if let Some((graph, i)) = self.helper_at(i) {
			let mut helpers = self.helpers(graph);
			f(&mut helpers[i]);
			self.edit(VernierEdit::Helpers { graph, helpers });
		}
	}

	/// Data ▸ Strike Data and Restore Data: the rows of each plotted run inside or outside the region; every row of
	/// every run without one.
	fn strike(&self, struck: bool, inside: Option<bool>) {
		let world = self.world();
		let rows_of = |r: &Run, x: Option<&nspire_doc::apps::DataColumn>| -> Vec<usize> {
			let rows = r.columns.iter().map(|c| c.values.len()).max().unwrap_or(0);
			match (inside, self.region.get(), x) {
				(Some(inside), Some((a, b)), Some(x)) => (0..rows)
					.filter(|&i| {
						let v = x.values.get(i).copied().flatten();
						v.is_some_and(|v| (a..=b).contains(&v)) == inside
					})
					.collect(),
				(None, ..) => (0..rows).collect(),
				_ => Vec::new(),
			}
		};
		let mut edits = Vec::new();
		let mut done: Vec<Option<u32>> = Vec::new();
		let traces: Vec<Trace> = self.shown_graphs().into_iter().flat_map(|g| self.traces(g)).collect();
		let targets: Vec<(&Run, Option<&nspire_doc::apps::DataColumn>)> = match inside {
			Some(_) => traces.iter().map(|t| (t.run(), Some(t.x()))).collect(),
			None => world.runs.iter().map(|r| (r, None)).collect(),
		};
		for (r, x) in targets {
			let rows = rows_of(r, x);
			let changes = r
				.columns
				.iter()
				.any(|c| rows.iter().any(|&i| i < c.values.len() && c.is_struck(i) != struck));
			if let Some(run) = r.id.filter(|_| changes && !done.contains(&r.id)) {
				edits.push(VernierEdit::Strike { run, rows, struck });
			}
			done.push(r.id);
		}
		if !edits.is_empty() {
			self.edits(if struck { "Strike Data" } else { "Restore Data" }, edits);
		}
	}

	/// The columns named `names` in the runs `runs`: what Select Y-axis Variables and Select Data Set trace.
	fn trace(&self, names: &[String], runs: &[String]) {
		let world = self.world();
		let graph = self.shown_graphs()[0];
		let columns: Vec<&nspire_doc::apps::DataColumn> = names
			.iter()
			.flat_map(|n| {
				let runs = world.runs.iter().filter(|r| runs.contains(&r.name));
				runs.flat_map(move |r| r.columns.iter().filter(move |c| c.name == *n))
			})
			.collect();
		let mut heads: Vec<String> = columns.iter().map(|c| c.heading()).collect();
		heads.dedup();
		let ids: Vec<u32> = columns.iter().filter_map(|c| c.id).collect();
		if !ids.is_empty() {
			self.edit(VernierEdit::Traces {
				graph,
				columns: ids,
				label: heads.join(", "),
			});
		}
	}

	/// The names of the columns and of the runs the first graph traces.
	fn traced(&self) -> (Vec<String>, Vec<String>) {
		let traces = self.traces(self.shown_graphs()[0]);
		let mut names: Vec<String> = Vec::new();
		let mut runs: Vec<String> = Vec::new();
		for t in &traces {
			for (list, n) in [(&mut names, &t.y().name), (&mut runs, &t.run().name)] {
				if !list.contains(n) {
					list.push(n.clone());
				}
			}
		}
		(names, runs)
	}

	/// Graph ▸ Autoscale Now, over the readings of every graph shown.
	fn autoscale(&self) {
		let shown = self.shown_graphs();
		let points = |g: usize| -> Vec<(f64, f64)> { self.traces(g).iter().flat_map(Trace::points).collect() };
		let all: Vec<(f64, f64)> = shown.iter().flat_map(|&g| points(g)).collect();
		let Some((x, _)) = graph::data_span(&all) else { return };
		let mut edits = vec![VernierEdit::Autoscale { graph: None, data: x }];
		edits.extend(shown.into_iter().filter_map(|g| {
			let (_, data) = graph::data_span(&points(g))?;
			Some(VernierEdit::Autoscale { graph: Some(g), data })
		}));
		self.edits("Autoscale", edits);
	}

	/// Graph ▸ Zoom In and Zoom Out: about the examined reading, or the middle of the graph.
	fn zoom(&self, factor: f64) {
		let shown = self.shown_graphs();
		let Some(x) = self.x_range() else { return };
		let middle = |r: (f64, f64)| (r.0 + r.1) / 2.0;
		let at = self.cursor.get().unwrap_or(middle(x));
		let about = |r: (f64, f64), c: f64| (c - (c - r.0) * factor, c + (r.1 - c) * factor);
		let mut edits = vec![VernierEdit::Axis {
			graph: None,
			range: about(x, at),
		}];
		for g in shown {
			let Some(y) = self.y_range(g) else { continue };
			let examined = self
				.cursor
				.get()
				.and_then(|x| self.value_at(self.traces(g).first()?, x))
				.map(|p| p.1);
			edits.push(VernierEdit::Axis {
				graph: Some(g),
				range: about(y, examined.unwrap_or(middle(y))),
			});
		}
		self.edits("Zoom", edits);
	}

	/// Analyze ▸ Motion Match: a curve of straight pieces to walk, in the middle of the graph; a velocity match holds
	/// each speed for its piece.
	fn motion(&self, velocity: bool) {
		let graph = self.shown_graphs()[0];
		let (Some(x), Some(y)) = (self.x_range(), self.y_range(graph)) else {
			return;
		};
		let mut points = Vec::new();
		let pieces = 6;
		for i in 0..pieces {
			let level = y.0 + (y.1 - y.0) * gtk::glib::random_double_range(0.15, 0.85);
			let at = |i: i32, of: i32| x.0 + (x.1 - x.0) * f64::from(i) / f64::from(of);
			if velocity {
				points.extend([(at(i, pieces), level), (at(i + 1, pieces), level)]);
			} else {
				points.push((at(i, pieces - 1), level));
			}
		}
		self.edit(VernierEdit::Motion { graph, points });
	}

	/// Sets a text of the page.
	fn set(&self, path: &str, on: bool) {
		self.edit(VernierEdit::Page(vec![(path.to_owned(), u8::from(on).to_string())]));
	}

	/// Whether the menu offers `command` for the state the page is in.
	pub fn allows(&self, command: &str) -> bool {
		menu::enabled(self, command)
	}

	/// Runs a menu command.
	pub fn menu(&self, command: &str) {
		if !self.allows(command) {
			return;
		}
		// The Graph and Analyze menus act on the graph: TI switches to it.
		let on_graph = !matches!(
			command,
			"meter"
				| "table"
				| "restore-all"
				| "derivative-settings"
				| "meters"
				| "details"
				| "new-manual"
				| "new-calculated"
				| "new-run"
				| "store"
				| "new-experiment"
				| "mode-time"
				| "mode-entry"
				| "mode-selected"
				| "collection-setup"
				| "collect"
				| "keep"
				| "extend"
				| "sensors"
		) && ![
			"column:",
			"replay-",
			"send-",
			"print-",
			"trigger-",
			"calibrate-",
			"configure:",
			"offline",
		]
		.iter()
		.any(|p| command.starts_with(p));
		// Every other command is about all of the data.
		if !matches!(command, "meter" | "graph" | "table" | "details") && !command.starts_with("replay-") {
			self.stop_playback();
		}
		if on_graph && self.view() != GRAPH {
			self.set_view(GRAPH);
		}
		if let Some((what, name)) = command.split_once(':') {
			self.choose(what, name);
			return;
		}
		if let Some(curve) = analysis::CURVES.iter().position(|c| c.command == command) {
			self.analyse("Curve Fit", Make::Fit(curve as u8));
			return;
		}
		let page = self.page();
		let graph = self.shown_graphs()[0];
		match command {
			"meter" => self.set_view(METER),
			"graph" => self.set_view(GRAPH),
			"table" => self.set_view(TABLE),
			"replay-start" => self.play(),
			"replay-pause" => self.pause(),
			"replay-step" => self.advance(),
			"replay-rate" => self.ask_rate(),
			"replay-advanced" => self.ask_replay(),
			"mode-time" => self.ask_mode(TIME_BASED),
			"mode-entry" => self.ask_mode(EVENTS_WITH_ENTRY),
			"mode-selected" => self.ask_mode(SELECTED_EVENTS),
			"collect" => self.collect(),
			"keep" => self.keep(),
			"extend" => self.extend(),
			"sensors" => self.ask_sensors(None),
			"offline-add" => self.ask_offline(),
			"trigger-setup" => self.ask_trigger(),
			"trigger-on" | "trigger-off" => {
				let on = if command == "trigger-on" { "1" } else { "0" };
				self.edit(VernierEdit::Data(vec![(
					"dataCollection/triggerenable".into(),
					on.into(),
				)]));
			}
			"collection-setup" => match self.events() {
				Some(mode) => self.ask_mode(mode),
				None => self.ask_collection(),
			},
			"print-current" => self.set_print(PRINT_SHOWN),
			"print-all" => self.set_print(PRINT_ALL),
			"print-more" => self.ask_print(),
			"send-lists" => self.send_to(NewApp::Lists),
			"send-datastats" => self.send_to(NewApp::DataStats),
			"send-graphs" => self.send_to(NewApp::Graphs),
			"new-manual" => self.ask_column(Target::Manual),
			"new-calculated" => self.ask_column(Target::Calculated),
			"new-run" | "store" => {
				self.edit(VernierEdit::NewRun);
			}
			"new-experiment" => self.ask_new_experiment(),
			"strike-in" => self.strike(true, Some(true)),
			"strike-outside" => self.strike(true, Some(false)),
			"restore-in" => self.strike(false, Some(true)),
			"restore-outside" => self.strike(false, Some(false)),
			"restore-all" => self.strike(false, None),
			"show-graph-1" | "show-graph-2" | "show-graph-both" => {
				self.edit(VernierEdit::ShowGraphs([
					command != "show-graph-2",
					command != "show-graph-1",
				]));
			}
			"graph-title" => self.ask_titles(),
			"y-more" => {
				let (names, runs) = self.traced();
				self.ask_several("Select Columns to Graph", self.column_names(), names, move |v, on| {
					v.trace(&on, &runs);
				});
			}
			"run-more" | "run-all" => {
				let (names, runs) = self.traced();
				let all: Vec<String> = self.world().runs.iter().map(|r| r.name.clone()).collect();
				if command == "run-all" {
					self.trace(&names, &all);
				} else {
					self.ask_several("Select Data Sets to graph", all, runs, move |v, on| {
						v.trace(&names, &on)
					});
				}
			}
			"window-settings" => self.ask_window(),
			"autoscale" => self.autoscale(),
			"zoom-in" => self.zoom(0.5),
			"zoom-out" => self.zoom(2.0),
			"interpolate" => self.set("graphView/snapToData", page.interpolate),
			"tangent" => self.set("graphView/tangent", !page.tangent),
			"tick-labels" => self.set("graphView/showTickLabels", !page.tick_labels),
			"integral" => self.analyse("Integral", Make::Integral),
			"statistics" => self.analyse("Stats", Make::Statistics),
			"model" => self.analyse("Model", Make::Model),
			"remove-all" => {
				let clear = |graph| VernierEdit::Helpers {
					graph,
					helpers: Vec::new(),
				};
				self.edits("Remove", (0..page.graphs.len()).map(clear).collect());
			}
			"prediction-draw" => {
				let on = self.tool.get() == Tool::Region;
				self.tool.set(if on { Tool::Predict(graph) } else { Tool::Region });
				self.drawn.borrow_mut().clear();
				self.area.grab_focus();
				self.menu_changed();
			}
			"prediction-clear" => {
				let strokes = Vec::new();
				self.edit(VernierEdit::Prediction { graph, strokes });
			}
			"match-remove" => {
				let points = Vec::new();
				self.edit(VernierEdit::Motion { graph, points });
			}
			"match-position" => self.motion(false),
			"match-velocity" => self.motion(true),
			"examine-settings" => self.ask_examine(),
			"point-options" => self.ask_points(),
			"autoscale-settings" => self.ask_autoscale(),
			"derivative-settings" => self.ask_derivative(),
			"meters" => self.ask_meters(),
			"details" => {
				let show = !self.details_shown();
				let text = |path: &str, on: bool| (path.to_owned(), u8::from(on).to_string());
				self.edit(VernierEdit::Page(vec![
					text("OverrideShowFullUI", true),
					text("showFullUI", show),
				]));
				self.side.set_visible(show);
				self.menu_changed();
			}
			_ => {}
		}
	}

	/// A choice from a list the page fills.
	fn choose(&self, what: &str, name: &str) {
		let (names, runs) = self.traced();
		match what {
			"column" => {
				if let Ok(id) = name.parse() {
					self.ask_column(Target::Column(id));
				}
			}
			"configure" => self.ask_sensors(name.parse().ok()),
			"offline" => {
				if let Ok(at) = name.parse() {
					self.ask_remove_offline(at);
				}
			}
			way if way.starts_with("calibrate-") => {
				if let Ok(probe) = name.parse() {
					self.calibrate(way, probe);
				}
			}
			"y" => self.trace(&[name.to_owned()], &runs),
			"run" => self.trace(&names, &[name.to_owned()]),
			"x" => {
				let world = self.world();
				let runs = world.runs.iter().filter(|r| runs.contains(&r.name));
				let column = runs.flat_map(|r| &r.columns).find(|c| c.name == name);
				if let Some((c, id)) = column.and_then(|c| Some((c, c.id?))) {
					self.edit(VernierEdit::Page(vec![
						("graphView/baseId".into(), id.to_string()),
						("graphView/axis/label".into(), c.heading()),
					]));
				}
			}
			"remove" => {
				let at = name.parse().ok().and_then(|i| self.helper_at(i));
				if let Some((graph, i)) = at {
					let mut helpers = self.helpers(graph);
					helpers.remove(i);
					self.edit(VernierEdit::Helpers { graph, helpers });
				}
			}
			_ => {}
		}
	}

	/// Gives the keyboard to the view buttons.
	pub fn focus(&self) {
		let i = match self.view() {
			GRAPH => 1,
			TABLE => 2,
			_ => 0,
		};
		self.buttons[i].grab_focus();
	}

	/// The Meter view: the sensors connected, then each other one's unit and name. Without its sensor a reading stays
	/// empty, as in TI.
	fn fill_meters(&self) {
		if let Some(old) = self.stack.child_by_name("meter") {
			self.stack.remove(&old);
		}
		let b = gtk::Box::new(gtk::Orientation::Vertical, 12);
		b.set_margin_top(12);
		b.set_margin_end(16);
		b.set_margin_start(16);
		let (world, page) = (self.world(), self.page());
		let connected = if self.is_playing() {
			Vec::new()
		} else {
			self.add_meters(&b)
		};
		let offline = self.offline();
		for (i, s) in world.sensors.iter().enumerate() {
			let waits = offline.iter().any(|o| o.0 == i);
			let hidden = s.column.is_some_and(|c| page.hidden_meters.contains(&c));
			let shown = !hidden && (waits || !s.offline && !connected.contains(&s.name));
			if !shown {
				continue;
			}
			let reading = self.played_reading(&s.name).unwrap_or_default();
			let unit = label(format!("{reading} {}", s.unit).trim(), "dataquest-meter-unit");
			let column = s.column.and_then(|c| world.column(c)).map(|c| c.1);
			let row = meter_row(column, &unit, &s.name);
			if waits {
				b.append(&self.offline_meter(&row, i, s));
			} else {
				b.append(&row);
			}
		}
		if world.sensors.is_empty() && b.first_child().is_none() {
			b.append(&label("No sensors set up.", "dim-label"));
		}
		self.stack.add_named(&b, Some("meter"));
	}

	fn set_print(&self, views: u8) {
		self.edit(VernierEdit::Page(vec![("printAllflags".into(), views.to_string())]));
	}

	/// The views Print puts on paper, each on a sheet; none is the view shown.
	pub fn printed_views(&self) -> Vec<u8> {
		let views = self.page().print;
		let on = |v: &u8| views & (v << 1) != 0;
		if views & PRINT_SHOWN != 0 {
			Vec::new()
		} else {
			[METER, GRAPH, TABLE].into_iter().filter(on).collect()
		}
	}

	/// The Table view: the same cells with new contents, or other columns. GTK takes long to build many columns, so a
	/// table that does not show waits until it does.
	fn fill_table(&self) {
		self.table_waits.set(self.view() != TABLE);
		if self.table_waits.get() {
			return;
		}
		let world = self.world();
		let alone = world.runs.first().filter(|_| world.runs.len() == 1);
		self.run_name.set_label(alone.map_or("", |r| &r.name));
		self.run_name.set_visible(alone.is_some());
		let old = self.cells.borrow().clone();
		let had = old.as_ref().map_or(0, |t| t.view.columns().n_items());
		let t = match old.filter(|t| t.refresh(&world, self)) {
			Some(t) => t,
			None => {
				let t = Table::new(&world, self);
				self.table.set_child(Some(&t.view));
				self.cells.replace(Some(t.clone()));
				t
			}
		};
		if had > t.view.columns().n_items() {
			// GTK keeps the old scroll position, which can lie past the last column.
			self.table.hadjustment().set_value(0.0);
		}
	}
}

/// The view a page opens on. Nspire Desktop 1.0 stored Table as 3.
fn stored_view(page: &Vernier) -> u8 {
	match page.view.as_deref().and_then(|s| s.trim().parse::<u8>().ok()) {
		Some(TABLE | 3) => TABLE,
		Some(GRAPH) => GRAPH,
		_ => METER,
	}
}
