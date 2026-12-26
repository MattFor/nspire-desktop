//! The function table: what a Lists page shows after Switch to Table, and the split-screen table beside a Graphs
//! page (Ctrl+T). A column of x and one column per function, `f1(x):=` over its body in the graph's colour, as TI
//! 6.3 shows them. The rows go on without end both ways, unless x is typed (Independent: Ask).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene, pango};
use nspire_doc::apps::{
	App, DEFAULT_WIDTH, FunctionTable, GraphsEdit, ListsEdit, MAX_ROWS, MAX_TABLE_COLUMNS, MAX_WIDTH, Spreadsheet,
	TableColumn, function_table, graph_columns,
};
use nspire_doc::sym::{VarKind, Variable, same_name, valid_name};
use nspire_doc::{Edit, Layout, PageId, PaneId};
use nspire_math::chars::to_unicode;
use nspire_math::format::{CalculationMode, DisplaySettings, format_float, format_result};
use nspire_math::{MathNode, to_linear};

use super::dialogs;
use super::editor::{DocTab, WeakTab};
use super::graphs::{field_number, number};
use super::lists::{Grid, draw_frame, draw_text, plain_letters};
use crate::model::lists as model;

/// Rows the scroll bar covers at a time; at either end it goes on to the next ones.
const SPAN: i64 = 100;
/// The farthest row from Table Start: a table has no end, a number counts this far exactly.
const FAR: i64 = 1 << 40;

/// TI's message when a problem has no function to show.
pub(super) const NO_FUNCTIONS: &str =
	"There are no functions available to display. Please define a function in Graphs & Geometry or Calculator first.";

/// A row of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
	/// The name, `f1(x):=`.
	Head,
	/// The function's body.
	Body,
	/// The values of a row, 0 at Table Start.
	At(i64),
}

/// A cell: column 0 is x, then come the functions and an empty column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
	/// The column.
	pub col: usize,
	/// The row.
	pub row: Row,
}

/// Cursor, first row and first function column shown.
type Place = (Spot, i64, usize);

thread_local! {
	/// The place of each table, kept when its page is drawn again (undo, other panes' edits).
	static KEPT: RefCell<Vec<(WeakTab, PaneId, Place)>> = const { RefCell::new(Vec::new()) };
}

/// What the engine made of a column: its body as defined now, the function, and its values at the typed x.
#[derive(Default)]
struct Shown {
	body: String,
	/// The value at x, NaN where it has none.
	function: Option<Box<dyn Fn(f64) -> f64 + Send>>,
	typed: Vec<(u32, String)>,
}

/// A function table on a pane. Clones share it.
#[derive(Clone)]
pub struct TableView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The table with its scroll bar and bottom line.
	pub root: gtk::Box,
	/// The cells; they have the keyboard.
	pub grid: Grid,
	/// The editor of a body or a typed x.
	pub entry: gtk::Entry,
	overlay: gtk::Overlay,
	vbar: gtk::Scrollbar,
	/// The current cell in full.
	line: gtk::Label,
	tab: WeakTab,
	pane: PaneId,
	table: RefCell<FunctionTable>,
	shown: RefCell<Vec<Shown>>,
	place: Cell<Place>,
	/// The row at the start of the scroll bar.
	base: Cell<i64>,
	/// Resize Column Width under way: the width it shows.
	widening: Cell<Option<u32>>,
	editing: Cell<bool>,
	/// The last [`TableView::refresh`]; an older one's answer is dropped.
	generation: Arc<AtomicU32>,
}

impl std::ops::Deref for TableView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// The problem's functions of one variable as columns, those of the page's graphs in the graph's colour.
pub(super) fn functions(tab: &DocTab, pane: PaneId) -> Vec<TableColumn> {
	let doc = tab.doc.borrow();
	let Ok(problem) = doc.problem(pane.problem) else {
		return Vec::new();
	};
	let graphs: Vec<TableColumn> = problem
		.page(pane.page)
		.into_iter()
		.flat_map(|p| p.panes().filter_map(|p| p.app().ok()).collect::<Vec<_>>())
		.filter_map(|a| match a {
			App::Graphs(g) => Some(graph_columns(&g)),
			_ => None,
		})
		.flatten()
		.collect();
	problem
		.variables()
		.into_iter()
		.filter(|v| v.kind == VarKind::Function)
		.filter_map(|v| {
			let var = v.params.filter(|p| valid_name(p))?;
			let graph = graphs.iter().find(|g| same_name(&g.name, &v.name));
			// TI stores colour 1, black, for a function without a graph on the page.
			Some(TableColumn::new(&v.name, &var, &v.value, graph.map_or(1, |g| g.colour)))
		})
		.collect()
}

/// The sequences `u1(n)` on the problem's Graphs pages, each with its terms at every n of a table from its first one.
fn sequences(tab: &DocTab, problem: usize) -> Vec<super::graphs::KeptSequence> {
	let doc = tab.doc.borrow();
	let mut all: Vec<super::graphs::KeptSequence> = Vec::new();
	let pages = doc
		.problem(problem)
		.into_iter()
		.flat_map(|p| p.pages().collect::<Vec<_>>());
	for app in pages.flat_map(|p| p.panes().filter_map(|p| p.app().ok()).collect::<Vec<_>>()) {
		let App::Graphs(g) = app else { continue };
		for s in g.sequences.iter().filter(|s| s.pair.is_none()) {
			let first = s.range[0];
			// shortcut: a term past the longest table shows `undef`, until a sheet needs more rows
			let range = [first, first.saturating_add(i64::from(MAX_ROWS)), 1];
			if let Ok(body) = nspire_math::parse(&s.expr)
				&& !all.iter().any(|k| same_name(&k.0, &s.name))
			{
				let initial = s.initial.iter().filter_map(|t| nspire_math::parse(t).ok()).collect();
				all.push((s.name.clone(), body, initial, range));
			}
		}
	}
	all
}

/// A value as a cell shows it.
fn value_text(v: f64, settings: &DisplaySettings) -> String {
	if v.is_finite() {
		to_linear(&format_float(v, settings))
	} else {
		"undef".into()
	}
}

/// Open the right-click menu of a page at a point of `overlay`.
pub(super) fn popup(overlay: &gtk::Overlay, menu: &gio::Menu, x: f64, y: f64) {
	let pop = gtk::PopoverMenu::from_model(Some(menu));
	pop.set_parent(overlay);
	pop.set_has_arrow(false);
	pop.set_halign(gtk::Align::Start);
	pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
	super::take_off_closed(&pop);
	pop.popup();
}

/// Take the split-screen table on `pane` off its page, as one step. An application that also holds cells shows them.
pub(super) fn remove(tab: &DocTab, pane: PaneId) {
	let holds = |s: &Spreadsheet| {
		let mut columns = s.columns.iter();
		columns.any(|c| c.name.is_some() || c.formula.is_some() || !c.cells.is_empty())
	};
	let app = tab.doc.borrow().pane(pane).and_then(|p| p.app());
	if matches!(&app, Ok(App::Lists(s)) if holds(s)) {
		let edit = ListsEdit::ShowTable(false);
		tab.transaction("Remove Table", vec![Edit::Lists { pane, edit }], None, false);
		return;
	}
	let page = PageId {
		problem: pane.problem,
		page: pane.page,
	};
	let panes = tab
		.doc
		.borrow()
		.problem(page.problem)
		.and_then(|p| p.page(page.page))
		.map(|p| p.pane_count());
	let mut edits = vec![Edit::RemoveApp { pane }];
	if matches!(panes, Ok(2)) {
		let layout = Layout::SINGLE;
		edits.push(Edit::SetLayout { page, layout });
	}
	tab.transaction("Remove Table", edits, None, false);
}

impl TableView {
	/// The view of the table `t` on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId, t: FunctionTable) -> TableView {
		let grid = Grid::new("Function table");
		let entry = gtk::Entry::builder()
			.halign(gtk::Align::Start)
			.valign(gtk::Align::Start)
			.visible(false)
			.css_classes(["sheet-editor"])
			.build();
		entry.update_property(&[gtk::accessible::Property::Label("Cell")]);
		plain_letters(&entry);
		let overlay = gtk::Overlay::builder().child(&grid).hexpand(true).vexpand(true).build();
		overlay.add_overlay(&entry);
		let vbar = gtk::Scrollbar::new(gtk::Orientation::Vertical, gtk::Adjustment::NONE);
		let rows = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		rows.append(&overlay);
		rows.append(&vbar);
		let line = gtk::Label::builder()
			.xalign(0.0)
			.ellipsize(pango::EllipsizeMode::End)
			.margin_start(6)
			.margin_end(6)
			.margin_top(4)
			.margin_bottom(4)
			.build();
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.append(&rows);
		root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
		root.append(&line);
		// TI starts on the first value of the first function, on n = 1 of a sequence.
		let first = t.columns.first().is_some_and(|c| c.var == "n");
		let start = Spot {
			col: 1,
			row: Row::At(i64::from(first)),
		};
		let place = KEPT.with_borrow(|k| {
			k.iter()
				.find(|(t, p, _)| *p == pane && t.upgrade().is_some_and(|t| t == *tab))
				.map_or((start, 0, 1), |k| k.2)
		});
		let v = TableView(Rc::new(Inner {
			root,
			grid,
			entry,
			overlay,
			vbar,
			line,
			tab: tab.downgrade(),
			pane,
			table: RefCell::new(t),
			shown: RefCell::default(),
			place: Cell::new(place),
			base: Cell::new(place.1 - SPAN / 2),
			widening: Cell::new(None),
			editing: Cell::new(false),
			generation: Arc::default(),
		}));
		let weak = v.weak();
		v.grid.on_draw(move |w, s| {
			if let Some(v) = weak.upgrade() {
				TableView(v).draw(w, s);
			}
		});
		v.connect_input();
		v.connect_editor();
		v.refresh();
		v
	}

	fn weak(&self) -> Weak<Inner> {
		Rc::downgrade(&self.0)
	}

	fn connect_input(&self) {
		let keys = super::keypad::controller();
		let weak = self.weak();
		keys.connect_key_pressed(move |k, key, _, state| {
			let Some(v) = weak.upgrade().map(TableView) else {
				return glib::Propagation::Proceed;
			};
			let done = v.key(key, state);
			if v.editing.get() {
				super::im::hand_over(k, key, &v.entry);
			}
			done
		});
		self.grid.add_controller(keys);
		let click = gtk::GestureClick::new();
		click.set_button(0);
		let weak = self.weak();
		click.connect_pressed(move |g, n, x, y| {
			let Some(v) = weak.upgrade().map(TableView) else { return };
			v.end_edit(true);
			v.grid.grab_focus();
			let Some((spot, mark)) = v.pick(x, y) else { return };
			v.go(spot);
			if g.current_button() == gdk::BUTTON_SECONDARY {
				let menu = super::editor::action_menu(model::TABLE_CONTEXT, &|c| model::action(c).into());
				popup(&v.overlay, &menu, x, y);
			} else if mark {
				v.choose();
			} else if n == 2 {
				v.enter();
			}
		});
		self.grid.add_controller(click);
		let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
		let weak = self.weak();
		scroll.connect_scroll(move |_, dx, dy| {
			if let Some(v) = weak.upgrade().map(TableView) {
				v.end_edit(true);
				let (spot, top, left) = v.place.get();
				let left = left.saturating_add_signed(dx.round() as isize).clamp(1, v.last_col());
				v.place.set((spot, v.row_in(top + (dy * 3.0).round() as i64), left));
				v.redraw();
			}
			glib::Propagation::Stop
		});
		self.grid.add_controller(scroll);
		let weak = self.weak();
		self.vbar.adjustment().connect_value_changed(move |a| {
			let Some(v) = weak.upgrade().map(TableView) else { return };
			let (spot, top, left) = v.place.get();
			let at = v.base.get() + a.value().round() as i64;
			if at != top {
				v.end_edit(true);
				v.place.set((spot, at, left));
				v.redraw();
			}
		});
		let weak = self.weak();
		self.grid.connect_map(move |_| {
			let weak = weak.clone();
			// The size is known after this signal.
			glib::idle_add_local_once(move || {
				if let Some(v) = weak.upgrade().map(TableView) {
					v.go(v.spot());
				}
			});
		});
	}

	fn connect_editor(&self) {
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = self.weak();
		let composing = super::im::composing(&self.entry);
		keys.connect_key_pressed(move |_, key, _, _| {
			let Some(v) = weak.upgrade().map(TableView).filter(|_| !composing.get()) else {
				return glib::Propagation::Proceed;
			};
			match key {
				gdk::Key::Escape => v.end_edit(false),
				gdk::Key::Up | gdk::Key::KP_Up => {
					v.end_edit(true);
					v.step(0, -1);
				}
				gdk::Key::Down | gdk::Key::KP_Down => {
					v.end_edit(true);
					v.step(0, 1);
				}
				_ => return glib::Propagation::Proceed,
			}
			glib::Propagation::Stop
		});
		self.entry.add_controller(keys);
		let weak = self.weak();
		self.entry.connect_activate(move |_| {
			if let Some(v) = weak.upgrade().map(TableView) {
				let typed = matches!(v.spot().row, Row::At(_));
				v.end_edit(true);
				// As TI: Enter goes to the next x, a body stays selected.
				if typed {
					v.step(0, 1);
				}
			}
		});
		let focus = gtk::EventControllerFocus::new();
		let weak = self.weak();
		focus.connect_leave(move |_| {
			let weak = weak.clone();
			// The toolbox types into the cell being edited; the new focus is known after this signal.
			glib::idle_add_local_once(move || {
				let Some(v) = weak.upgrade().map(TableView).filter(|v| v.editing.get()) else {
					return;
				};
				let page = v.tab.upgrade().map(|t| t.content.clone());
				let focus = v.root.root().and_then(|r| r.focus());
				let stays = focus.is_some_and(|f| f.is_ancestor(&v.entry) || page.is_some_and(|p| !f.is_ancestor(&p)));
				if !stays {
					v.end_edit(true);
				}
			});
		});
		self.entry.add_controller(focus);
	}

	// ----- what it shows -----

	/// Read the table from the document and compute it: each function as the problem defines it now, or its stored
	/// body when it is gone.
	pub fn refresh(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let read = tab
			.doc
			.borrow()
			.pane(self.pane)
			.ok()
			.and_then(|p| function_table(p.element()));
		let Some(t) = read else { return };
		let settings = tab.doc.borrow().display_settings();
		let defined = functions(&tab, self.pane);
		let sequences = if t.columns.iter().any(|c| c.var == "n") {
			sequences(&tab, self.pane.problem)
		} else {
			Vec::new()
		};
		struct Job {
			body: String,
			var: String,
			/// The function's call and its stored body: the first that computes is shown.
			texts: [String; 2],
			/// The x typed in each row, with the function's call.
			typed: Vec<(u32, String, String)>,
			/// The sequence it is, among the problem's.
			sequence: Option<usize>,
		}
		let jobs: Vec<Job> = t
			.columns
			.iter()
			.map(|c| {
				let now = defined.iter().find(|f| same_name(&f.name, &c.name));
				let call = |x: &str| format!("{}({x})", c.name);
				let wanted = |r: &u32| t.auto[1] || c.asked.contains(r);
				Job {
					body: now.unwrap_or(c).body.clone(),
					var: c.var.clone(),
					texts: [call(&c.var), c.body.clone()],
					typed: t
						.typed
						.iter()
						.filter(|(r, _)| !t.auto[0] && now.is_some() && wanted(r))
						.map(|(r, x)| (*r, x.clone(), call(x)))
						.collect(),
					sequence: sequences.iter().position(|s| same_name(&s.0, &c.name)),
				}
			})
			.collect();
		*self.table.borrow_mut() = t;
		let generation = self.generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
		// Until the next refresh, and as long as the page is open.
		let latest = Arc::downgrade(&self.generation);
		let wanted = move || {
			latest
				.upgrade()
				.is_some_and(|g| g.load(Ordering::Relaxed) == generation)
		};
		let asked = wanted.clone();
		let cas = tab.cas(self.pane.problem);
		let weak = self.weak();
		glib::spawn_future_local(async move {
			// TI's table is approximate whatever the document's Calculation Mode.
			let approximate = DisplaySettings {
				calculation: CalculationMode::Approximate,
				..settings
			};
			let shown = cas
				.call(move |c| {
					// A long table takes a while to parse: here, off the window's thread.
					let parse = |s: &str| nspire_math::parse(s).ok();
					let value = |c: &mut _, s: &str| match nspire_cas::Cas::evaluate(c, &parse(s)?, &approximate) {
						Ok(o) => Some(to_linear(&format_result(&o.value, &settings))),
						Err(_) => Some("undef".to_owned()),
					};
					if !asked() {
						return Vec::new();
					}
					let terms = super::graphs::with_sequences(c, &sequences, settings.angle, |s| s.terms());
					jobs.into_iter()
						.map(|j| {
							// A sequence has a value at its whole n only, which the engine cannot tell.
							if let Some(terms) = j.sequence.map(|i| terms[i].clone()) {
								let at = move |n: f64| terms.iter().find(|t| t.0 == n).map_or(f64::NAN, |t| t.1);
								let mut typed = |(r, x, _): &(u32, String, String)| {
									let n = super::graphs::compile(c, &parse(x)?, "n", &settings)?.eval(0.0);
									Some((*r, value_text(at(n), &settings)))
								};
								return Shown {
									typed: j.typed.iter().filter_map(&mut typed).collect(),
									function: Some(Box::new(at)),
									body: j.body,
								};
							}
							let function = j
								.texts
								.iter()
								.find_map(|t| super::graphs::compile(c, &parse(t)?, &j.var, &settings));
							Shown {
								function: function.map(|f| Box::new(move |x| f.eval(x)) as _),
								typed: j
									.typed
									.iter()
									.take_while(|_| asked())
									.filter_map(|(r, _, t)| Some((*r, value(c, t)?)))
									.collect(),
								body: j.body,
							}
						})
						.collect::<Vec<_>>()
				})
				.await;
			if let (Some(v), Some(shown)) = (weak.upgrade().map(TableView), shown)
				&& wanted()
			{
				*v.shown.borrow_mut() = shown;
				v.go(v.spot());
			}
		});
		self.go(self.spot());
	}

	fn settings(&self) -> DisplaySettings {
		self.tab
			.upgrade()
			.map(|t| t.doc.borrow().display_settings())
			.unwrap_or_default()
	}

	/// The table as the view shows it.
	pub fn table(&self) -> FunctionTable {
		self.table.borrow().clone()
	}

	/// What a cell shows.
	pub fn text(&self, at: Spot, settings: &DisplaySettings) -> String {
		let t = self.table.borrow();
		let number = |v: f64| to_linear(&format_float(v, settings));
		let x = |r: i64| t.start + r as f64 * t.step;
		let typed = |all: &[(u32, String)], r: i64| {
			let found = all.iter().find(|(n, _)| i64::from(*n) == r + 1);
			found.map(|(_, s)| s.clone()).unwrap_or_default()
		};
		let Some(c) = at.col.checked_sub(1) else {
			return match at.row {
				Row::Head => {
					let vars: Vec<&str> = ["x", "t", "θ", "n"]
						.into_iter()
						.filter(|v| t.columns.iter().any(|c| c.var == *v))
						.collect();
					if vars.is_empty() { "x".into() } else { vars.join(",") }
				}
				Row::Body => String::new(),
				Row::At(r) if t.auto[0] => number(x(r)),
				Row::At(r) => typed(&t.typed, r),
			};
		};
		let Some(col) = t.columns.get(c) else {
			return String::new();
		};
		let shown = self.shown.borrow();
		let shown = shown.get(c);
		match at.row {
			Row::Head => format!("{}({}):=", col.name, col.var),
			Row::Body => shown.map_or(&col.body, |s| &s.body).clone(),
			Row::At(r) => {
				let asked = |a: &u32| i64::from(*a) == r + 1;
				if !t.auto[1] && !col.asked.iter().any(asked) {
					return String::new();
				}
				match shown {
					Some(s) if !t.auto[0] => typed(&s.typed, r),
					Some(Shown { function: Some(f), .. }) => value_text(f(x(r)), settings),
					_ => String::new(),
				}
			}
		}
	}

	/// The cursor's cell.
	pub fn spot(&self) -> Spot {
		self.place.get().0
	}

	/// The empty column after the functions.
	fn last_col(&self) -> usize {
		self.table.borrow().columns.len() + 1
	}

	/// The nearest row of the table: typed x fill TI's rows, the others have no end.
	fn row_in(&self, r: i64) -> i64 {
		if self.table.borrow().auto[0] {
			r.clamp(-FAR, FAR)
		} else {
			r.clamp(0, i64::from(MAX_ROWS) - 1)
		}
	}

	fn width(&self, col: usize) -> u32 {
		if let Some(w) = self.widening.get().filter(|_| self.spot().col == col) {
			return w;
		}
		let t = self.table.borrow();
		match col.checked_sub(1) {
			None => t.width,
			Some(c) => t.columns.get(c).map_or(DEFAULT_WIDTH, |c| c.width),
		}
	}

	/// Left edge and width of a column, when it is shown; x stays at the left.
	fn col_x(&self, row_h: f64, col: usize) -> Option<(f64, f64)> {
		// TI's rows are 18 handheld pixels high.
		let px = |c: usize| (f64::from(self.width(c).min(MAX_WIDTH)) * row_h / 18.0).round();
		let left = self.place.get().2;
		if col == 0 {
			return Some((0.0, px(0)));
		}
		let x = px(0) + (left..col).map(px).sum::<f64>();
		(col >= left).then(|| (x, px(col)))
	}

	fn row_y(&self, row_h: f64, row: Row) -> f64 {
		match row {
			Row::Head => 0.0,
			Row::Body => row_h,
			Row::At(r) => (2 + r - self.place.get().1) as f64 * row_h,
		}
	}

	/// How many rows of values show in full; a table not drawn yet counts as a tall one, so its place stays.
	fn rows(&self) -> i64 {
		match self.grid.height() {
			0 => SPAN,
			h => ((f64::from(h) / self.grid.row_height()).floor() as i64 - 2).max(1),
		}
	}

	/// The cell under a point, and whether the point is on its `▾`.
	fn pick(&self, x: f64, y: f64) -> Option<(Spot, bool)> {
		let h = self.grid.row_height();
		let row = match (y / h).floor() as i64 {
			0 => Row::Head,
			1 => Row::Body,
			r => Row::At(self.place.get().1 + r - 2),
		};
		let col = (0..=self.last_col()).find(|&c| self.col_x(h, c).is_some_and(|(cx, w)| x >= cx && x < cx + w))?;
		let (cx, w) = self.col_x(h, col)?;
		let mark = row == Row::Head && col > 0 && x >= cx + w - h;
		(row != Row::At(self.row_in(FAR) + 1)).then_some((Spot { col, row }, mark))
	}

	/// Put the cursor on `at`, or the nearest cell there is, and bring it into view.
	pub fn go(&self, at: Spot) {
		let (_, mut top, mut left) = self.place.get();
		let col = at.col.min(self.last_col());
		let row = match at.row {
			Row::At(r) => Row::At(self.row_in(r)),
			r => r,
		};
		top = self.row_in(top);
		if let Row::At(r) = row {
			top = top.clamp(r - self.rows() + 1, r);
		}
		left = left.min(self.last_col());
		self.place.set((Spot { col, row }, top, left));
		if col > 0 {
			let h = self.grid.row_height();
			let room = match self.grid.width() {
				0 => f64::INFINITY,
				w => f64::from(w),
			};
			left = left.min(col);
			loop {
				self.place.set((Spot { col, row }, top, left));
				if left == col || self.col_x(h, col).is_some_and(|(x, w)| x + w <= room) {
					break;
				}
				left += 1;
			}
		}
		self.redraw();
		self.menu_changed();
	}

	/// Move the cursor by columns and rows; from the body Up goes to the head, Down to the rows in view.
	fn step(&self, dcol: isize, drow: i64) {
		let (at, top, _) = self.place.get();
		let row = match (at.row, drow) {
			(Row::Head, 1..) => Row::Body,
			(Row::Body, 1..) => Row::At(top),
			(Row::Body, ..=-1) => Row::Head,
			// Typed x start at the first row; the others go on above Table Start, so Tab goes to the head.
			(Row::At(0), ..=-1) if !self.table.borrow().auto[0] => Row::Body,
			(Row::At(r), d) => Row::At(r + d),
			(r, _) => r,
		};
		self.go(Spot {
			col: at.col.saturating_add_signed(dcol),
			row,
		});
	}

	fn redraw(&self) {
		let (at, top, _) = self.place.get();
		let rows = self.rows();
		// The scroll bar covers SPAN rows around the ones shown; typed x have TI's 2500.
		let endless = self.table.borrow().auto[0];
		let (base, span) = if endless {
			(self.base.get(), SPAN)
		} else {
			(0, i64::from(MAX_ROWS))
		};
		let base = if endless && !(1..SPAN).contains(&(top - base)) {
			top - SPAN / 2
		} else {
			base
		};
		self.base.set(base);
		let page = rows as f64;
		let upper = if endless { (span + rows) as f64 } else { span as f64 };
		self.vbar
			.adjustment()
			.configure((top - base) as f64, 0.0, upper.max(page), 1.0, page, page);
		let settings = self.settings();
		let text = match at.row {
			Row::At(_) => self.text(at, &settings),
			_ if at.col == 0 => String::new(),
			_ => [Row::Head, Row::Body]
				.map(|row| self.text(Spot { row, ..at }, &settings))
				.concat(),
		};
		self.line.set_label(&to_unicode(&text));
		self.grid.queue_draw();
	}

	fn draw(&self, w: &gtk::Widget, s: &gtk::Snapshot) {
		let h = self.grid.row_height();
		let (width, height) = (f64::from(w.width()), f64::from(w.height()));
		let fg = w.color();
		let tint = |a: f32| gdk::RGBA::new(fg.red(), fg.green(), fg.blue(), a);
		let rect = |x: f64, y: f64, rw: f64, rh: f64| graphene::Rect::new(x as f32, y as f32, rw as f32, rh as f32);
		let settings = self.settings();
		let (at, top, left) = self.place.get();
		let (auto, colours) = {
			let t = self.table.borrow();
			(t.auto[0], t.columns.iter().map(|c| c.colour).collect::<Vec<_>>())
		};
		let rows: Vec<Row> = [Row::Head, Row::Body]
			.into_iter()
			.chain((top..=top + self.rows()).filter(|&r| self.row_in(r) == r).map(Row::At))
			.collect();
		let cols: Vec<(usize, f64, f64)> = std::iter::once(0)
			.chain(left..=self.last_col())
			.filter_map(|c| self.col_x(h, c).map(|(x, w)| (c, x, w)))
			.take_while(|(_, x, _)| *x < width)
			.collect();
		s.append_color(&tint(0.07), &rect(0.0, 0.0, width, 2.0 * h));
		// Computed x are grey, x to type in are not.
		if auto && let Some((_, _, w)) = cols.first() {
			s.append_color(&tint(0.07), &rect(0.0, 2.0 * h, *w, height));
		}
		let line = tint(0.22);
		for &(c, x, cw) in &cols {
			// The construction's colour is one step off the table's, as in `graph_columns`.
			let colour = c
				.checked_sub(1)
				.and_then(|c| super::graphs::colour_of(colours.get(c)? ^ 0x01_0001, super::graphs::is_dark(&fg)))
				.unwrap_or(fg);
			for &row in &rows {
				let y = self.row_y(h, row);
				let text = self.text(Spot { col: c, row }, &settings);
				let (value, room) = match row {
					Row::At(_) => (true, cw),
					Row::Head if c > 0 => (false, cw - h),
					_ => (false, cw),
				};
				let ink = if value { &fg } else { &colour };
				draw_text(w, s, &text, &rect(x, y, room, h), value, ink);
				if row == Row::Head && c > 0 {
					draw_text(w, s, "▾", &rect(x + cw - h, y, h, h), true, &tint(0.7));
				}
			}
			s.append_color(&line, &rect(x + cw, 0.0, 1.0, height));
		}
		for &row in &rows {
			s.append_color(&line, &rect(0.0, self.row_y(h, row) + h, width, 1.0));
		}
		s.append_color(&tint(0.5), &rect(0.0, 2.0 * h, width, 1.0));
		if let Some(&(_, x, cw)) = cols.iter().find(|c| c.0 == at.col)
			&& rows.contains(&at.row)
		{
			draw_frame(s, &rect(x, self.row_y(h, at.row), cw, h), &tint(0.9));
		}
	}

	// ----- keys -----

	fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		use gdk::Key;
		let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
		if let Some(w) = self.widening.get() {
			match key {
				Key::Left | Key::KP_Left => self.widening.set(Some(model::resize_step(w, false))),
				Key::Right | Key::KP_Right => self.widening.set(Some(model::resize_step(w, true))),
				Key::Return | Key::KP_Enter => {
					self.widening.set(None);
					self.set_width(w);
				}
				Key::Escape => self.widening.set(None),
				_ => {}
			}
			self.redraw();
			return glib::Propagation::Stop;
		}
		let at = self.spot();
		let page = self.rows();
		let typing = at.col == 0 && matches!(at.row, Row::At(_)) && !self.table.borrow().auto[0];
		match key {
			Key::Up | Key::KP_Up => self.step(0, -1),
			Key::Down | Key::KP_Down => self.step(0, 1),
			Key::Left | Key::KP_Left => self.step(-1, 0),
			Key::Right | Key::KP_Right => self.step(1, 0),
			Key::Page_Up | Key::KP_Page_Up => self.step(0, -page),
			Key::Page_Down | Key::KP_Page_Down => self.step(0, page),
			// TI's handheld keys: Ctrl+9 Page Up, Ctrl+3 Page Down.
			Key::_9 if ctrl => self.step(0, -page),
			Key::_3 if ctrl => self.step(0, page),
			// As on the cells: Tab goes between the head and the rows.
			Key::Tab | Key::ISO_Left_Tab => {
				let row = match at.row {
					Row::At(_) => Row::Body,
					_ => Row::At(self.place.get().1),
				};
				self.go(Spot { row, ..at });
			}
			Key::t | Key::T if ctrl => self.switch(),
			Key::c | Key::C if ctrl => {
				self.copy();
			}
			Key::Return | Key::KP_Enter => self.enter(),
			Key::Delete | Key::KP_Delete | Key::BackSpace if typing => self.type_x(""),
			_ if ctrl || state.contains(gdk::ModifierType::ALT_MASK) => return glib::Propagation::Proceed,
			_ => match super::im::typed(key) {
				Some(text) if typing || at.row == Row::Body => self.begin_edit(Some(text)),
				Some(_) => {}
				None => return glib::Propagation::Proceed,
			},
		}
		glib::Propagation::Stop
	}

	/// Enter: edits a body or a typed x, opens the list of functions on a head, and under Dependent: Ask shows or
	/// hides the value. On an automatic value it does nothing, as in TI.
	fn enter(&self) {
		let at = self.spot();
		let auto = self.table.borrow().auto;
		match at.row {
			Row::Head => self.choose(),
			Row::Body => self.begin_edit(None),
			Row::At(_) if at.col == 0 && !auto[0] => self.begin_edit(None),
			Row::At(r) if at.col > 0 && !auto[1] => self.show_value(at.col - 1, r),
			Row::At(_) => {}
		}
	}

	// ----- the menu -----

	/// A `win.lists-menu` command.
	pub fn menu(&self, command: &str) {
		let at = self.spot();
		if self.editing.get() {
			self.end_edit(true);
		}
		match command {
			"table-resize" => {
				self.widening.set(Some(self.width(at.col)));
				self.grid.grab_focus();
				self.redraw();
			}
			"table-max" => self.set_width(model::MAX_RESIZE),
			"table-min" => self.set_width(model::MIN_RESIZE),
			"table-delete" => self.delete_column(),
			"table-choose" if at.col == 0 => self.refuse(),
			"table-choose" => {
				self.go(Spot { row: Row::Head, ..at });
				self.choose();
			}
			"table-edit" if at.col == 0 || at.col == self.last_col() => self.refuse(),
			"table-edit" => {
				self.go(Spot { row: Row::Body, ..at });
				self.begin_edit(None);
			}
			"table-settings" => self.edit_settings(),
			"table-copy" => {
				self.copy();
			}
			"switch-lists" | "remove-table" => self.switch(),
			_ => {}
		}
	}

	/// Whether the menu items of `action` are active: TI greys the width a column has, and Maximize on x.
	pub fn enabled(&self, action: &str) -> bool {
		let col = self.spot().col;
		let sized = col < self.last_col();
		match action {
			"lists-in-table" => true,
			"lists-table-width" => sized,
			"lists-table-max" => sized && col > 0 && self.width(col) < model::MAX_RESIZE,
			"lists-table-min" => sized && self.width(col) > model::MIN_RESIZE,
			_ => false,
		}
	}

	/// Let the window grey its menu items for the new cell.
	fn menu_changed(&self) {
		if let Some(v) = self.tab.upgrade().and_then(|t| t.lists_view()) {
			v.menu_changed();
		}
	}

	fn window(&self) -> Option<gtk::Window> {
		self.root.root().and_downcast()
	}

	/// TI's answer to a command that needs a function's column.
	fn refuse(&self) {
		if let Some(win) = self.window() {
			glib::spawn_future_local(async move {
				dialogs::ask(&win, "Selection Error", "Invalid selection for command", &["OK"], 0).await;
			});
		}
	}

	/// Store the changed table as one step.
	fn store(&self, label: &str, change: impl FnOnce(&mut FunctionTable)) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let mut t = self.table();
		change(&mut t);
		if t == *self.table.borrow() {
			return;
		}
		let edit = Edit::Lists {
			pane: self.pane,
			edit: ListsEdit::SetTable(Box::new(t)),
		};
		tab.transaction(label, vec![edit], Some(self.pane), false);
		self.refresh();
	}

	fn set_width(&self, width: u32) {
		let col = self.spot().col;
		self.store("Resize Column", |t| match col.checked_sub(1) {
			None => t.width = width,
			Some(c) => {
				if let Some(c) = t.columns.get_mut(c) {
					c.width = width;
				}
			}
		});
	}

	/// Take the cursor's column off the table; its function and graph stay.
	fn delete_column(&self) {
		let col = self.spot().col;
		if col == 0 || col == self.last_col() {
			return self.refuse();
		}
		self.store("Delete Column", |t| {
			t.columns.remove(col - 1);
		});
	}

	/// The list of the problem's functions, for the cursor's column.
	fn choose(&self) {
		let at = self.spot();
		let Some(tab) = self.tab.upgrade().filter(|_| at.col > 0) else {
			return;
		};
		let all = functions(&tab, self.pane);
		if all.is_empty() {
			if let Some(win) = self.window() {
				glib::spawn_future_local(async move {
					dialogs::ask(&win, "Table", NO_FUNCTIONS, &["OK"], 0).await;
				});
			}
			return;
		}
		let menu = gio::Menu::new();
		for f in &all {
			let item = gio::MenuItem::new(Some(&f.name), None);
			item.set_action_and_target_value(Some("table.choose"), Some(&f.name.to_variant()));
			menu.append_item(&item);
		}
		let pick = gio::SimpleAction::new("choose", Some(glib::VariantTy::STRING));
		let weak = self.weak();
		pick.connect_activate(move |_, name| {
			let f = all.iter().find(|f| name.and_then(glib::Variant::str) == Some(&f.name));
			if let (Some(v), Some(f)) = (weak.upgrade().map(TableView), f) {
				v.show(at.col - 1, f);
			}
		});
		let group = gio::SimpleActionGroup::new();
		group.add_action(&pick);
		self.root.insert_action_group("table", Some(&group));
		let h = self.grid.row_height();
		if let Some((x, _)) = self.col_x(h, at.col) {
			popup(&self.overlay, &menu, x, h);
		}
	}

	/// Show function `f` in column `c`, or in a new one after the others.
	pub fn show(&self, c: usize, f: &TableColumn) {
		self.store("Choose", |t| {
			let mut f = f.clone();
			if !t.auto[1] {
				f.asked.clear();
			}
			let room = t.columns.len() < MAX_TABLE_COLUMNS;
			match t.columns.get_mut(c) {
				Some(old) => {
					f.width = old.width;
					*old = f;
				}
				None if room => t.columns.push(f),
				None => {}
			}
		});
	}

	/// Ctrl+T: a Lists page shows its cells again, a split-screen table goes.
	pub fn switch(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if self.table.borrow().linked {
			remove(&tab, self.pane);
			return;
		}
		let edit = Edit::Lists {
			pane: self.pane,
			edit: ListsEdit::ShowTable(false),
		};
		tab.transaction("Switch to Lists & Spreadsheet", vec![edit], None, false);
	}

	/// Put the current cell on the clipboard; whether it has any text.
	pub fn copy(&self) -> bool {
		let text = self.text(self.spot(), &self.settings());
		if !text.is_empty() {
			self.grid.clipboard().set_text(&text);
		}
		!text.is_empty()
	}

	// ----- editing -----

	/// Edit the cursor's body or typed x in place, starting with `text` (typing) or its own text, selected (Enter).
	fn begin_edit(&self, text: Option<String>) {
		let at = self.spot();
		if at.row == Row::Body && at.col == 0 {
			return;
		}
		// A body goes in an existing column: the empty one first takes a function.
		if at.row == Row::Body && at.col == self.last_col() {
			return self.choose();
		}
		let h = self.grid.row_height();
		let Some((x, w)) = self.col_x(h, at.col) else { return };
		let own = text.is_none();
		self.entry
			.set_text(&text.unwrap_or_else(|| self.text(at, &self.settings())));
		self.entry.set_margin_start(x as i32);
		self.entry.set_margin_top(self.row_y(h, at.row) as i32);
		self.entry.set_width_request(w.max(h * 3.0) as i32);
		self.editing.set(true);
		self.entry.set_visible(true);
		self.entry.grab_focus_without_selecting();
		if own {
			self.entry.select_region(0, -1);
		} else {
			self.entry.set_position(-1);
		}
	}

	/// Leave the editor, storing what was typed (`store`) or not.
	pub fn end_edit(&self, store: bool) {
		if !self.editing.replace(false) {
			return;
		}
		let at = self.spot();
		let text = self.entry.text();
		// A document cannot hold most control characters.
		let text: String = text
			.trim()
			.chars()
			.filter(|&c| nspire_doc::xml::is_xml_char(c))
			.collect();
		let text = text.strip_prefix('=').unwrap_or(&text).trim();
		self.entry.set_visible(false);
		self.grid.grab_focus();
		if !store || text == to_unicode(&self.text(at, &self.settings())) {
			return;
		}
		let expr = match nspire_math::parse(text) {
			Ok(e) => Some(e),
			Err(_) if text.is_empty() => None,
			Err(_) => return self.syntax_error(text.to_owned()),
		};
		match (at.row, expr) {
			(Row::Body, Some(e)) => self.redefine(at.col - 1, &e),
			(Row::At(_), _) => self.type_x(text),
			_ => {}
		}
	}

	/// TI's message, then the editor with the text again.
	fn syntax_error(&self, text: String) {
		let (weak, win) = (self.weak(), self.window());
		glib::spawn_future_local(async move {
			if let Some(win) = win {
				dialogs::ask(&win, "Syntax Error", "Syntax error during insertion.", &["OK"], 0).await;
			}
			if let Some(v) = weak.upgrade().map(TableView) {
				v.begin_edit(Some(text));
			}
		});
	}

	/// Store the typed x of the cursor's row; an empty one clears it.
	fn type_x(&self, text: &str) {
		let Row::At(r) = self.spot().row else { return };
		let Ok(row) = u32::try_from(r + 1) else { return };
		self.store("Edit Table", |t| {
			t.typed.retain(|(n, _)| *n != row);
			if !text.is_empty() {
				let at = t.typed.partition_point(|(n, _)| *n < row);
				t.typed.insert(at, (row, text.to_owned()));
			}
		});
	}

	/// Show or hide the value of function `c` in row `r` under Dependent: Ask.
	fn show_value(&self, c: usize, r: i64) {
		// Rows are stored from Table Start on: a row above it becomes the start.
		let up = (-r).max(0);
		let Ok(row) = u32::try_from(r + up + 1) else { return };
		self.store("Edit Table", |t| {
			t.start -= up as f64 * t.step;
			for col in &mut t.columns {
				for a in &mut col.asked {
					*a = a.saturating_add(up.min(i64::from(MAX_ROWS)) as u32);
				}
				col.asked.retain(|a| *a <= MAX_ROWS);
			}
			if row <= MAX_ROWS
				&& let Some(col) = t.columns.get_mut(c)
			{
				match col.asked.iter().position(|a| *a == row) {
					Some(i) => {
						col.asked.remove(i);
					}
					None => col.asked.push(row),
				}
			}
		});
		if up > 0 {
			let (at, top, left) = self.place.get();
			self.place.set((Spot { row: Row::At(0), ..at }, top + up, left));
			self.redraw();
		}
	}

	/// Edit Expression: define the function of column `c` as `body`, on the Graphs pages that draw it or in the
	/// problem, as one step.
	fn redefine(&self, c: usize, body: &MathNode) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let mut t = self.table();
		let Some(col) = t.columns.get_mut(c) else { return };
		col.body = to_linear(body);
		let named = |n: &str| same_name(n, &col.name);
		let mut edits = Vec::new();
		if let Ok(problem) = tab.doc.borrow().problem(self.pane.problem) {
			for page in problem.pages() {
				for pane in page.panes() {
					let Ok(App::Graphs(g)) = pane.app() else { continue };
					let curve = g.curves.iter().find(|k| k.names.iter().any(|n| named(n)));
					let edit = if g.functions.iter().any(|f| named(&f.name)) {
						GraphsEdit::SetFunction {
							name: col.name.clone(),
							expr: body.clone(),
						}
					} else if let Some(k) = curve {
						let exprs = k.names.iter().zip(&k.exprs).map(|(n, e)| {
							if named(n) {
								Ok(body.clone())
							} else {
								nspire_math::parse(e)
							}
						});
						let Ok(exprs) = exprs.collect::<Result<Vec<_>, _>>() else {
							continue;
						};
						GraphsEdit::SetCurve {
							name: k.names[0].clone(),
							exprs,
							range: k.range,
						}
					} else if let Some(s) = g.sequences.iter().find(|s| s.pair.is_none() && named(&s.name)) {
						let initial = s.initial.iter().map(|t| nspire_math::parse(t));
						let Ok(initial) = initial.collect::<Result<Vec<_>, _>>() else {
							continue;
						};
						GraphsEdit::SetSequence {
							name: s.name.clone(),
							expr: body.clone(),
							initial,
							range: s.range,
						}
					} else {
						continue;
					};
					edits.push(Edit::Graphs { pane: pane.id(), edit });
				}
			}
		}
		if edits.is_empty() {
			edits.push(Edit::SetVariable {
				problem: self.pane.problem,
				variable: Variable {
					params: Some(col.var.clone()),
					..Variable::new(&col.name, VarKind::Function, &col.body)
				},
			});
		}
		edits.push(Edit::Lists {
			pane: self.pane,
			edit: ListsEdit::SetTable(Box::new(t)),
		});
		tab.transaction("Edit Expression", edits, Some(self.pane), false);
		self.refresh();
		// A graph beside the table draws the page again.
		if let Some(v) = tab.lists_view() {
			v.focus();
		}
	}

	/// Edit Table Settings: TI's Table Start, the x at the top of the view, Table Step, Independent and Dependent.
	fn edit_settings(&self) {
		let Some(parent) = self.window() else { return };
		let dlg = gtk::Window::builder()
			.title("Table")
			.transient_for(&parent)
			.modal(true)
			.resizable(false)
			.build();
		let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
		let named = |row: i32, label: &str, w: &gtk::Widget| {
			let l = gtk::Label::builder().label(label).xalign(1.0).build();
			w.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
			grid.attach(&l, 0, row, 1, 1);
			grid.attach(w, 1, row, 1, 1);
		};
		let t = self.table();
		let field = |row: i32, label: &str, name: &str, v: f64| {
			let e = gtk::Entry::builder()
				.text(field_number(v))
				.activates_default(true)
				.build();
			e.set_widget_name(name);
			named(row, label, e.upcast_ref());
			e
		};
		let top = if t.auto[0] { self.place.get().1 } else { 0 };
		let start_e = field(0, "Table Start:", "table-start", t.start + top as f64 * t.step);
		let step_e = field(1, "Table Step:", "table-step", t.step);
		let mode = |row: i32, label: &str, name: &str, auto: bool| {
			let d = gtk::DropDown::from_strings(&["Auto", "Ask"]);
			d.set_selected(u32::from(!auto));
			d.set_widget_name(name);
			named(row, label, d.upcast_ref());
			d
		};
		let independent = mode(2, "Independent:", "table-independent", t.auto[0]);
		let dependent = mode(3, "Dependent:", "table-dependent", t.auto[1]);
		let ok = gtk::Button::with_label("OK");
		let cancel = gtk::Button::with_label("Cancel");
		let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		bar.set_homogeneous(true);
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
		let weak = self.weak();
		ok.connect_clicked(move |b| {
			let start = number(&start_e.text()).filter(|v| v.is_finite());
			let step = number(&step_e.text()).filter(|v| v.is_finite());
			// TI's messages (tblt 215, 216); the dialog stays for a correction.
			let message = match (start, step) {
				(Some(start), Some(step)) => {
					if let Some(v) = weak.upgrade().map(TableView) {
						v.set_settings(start, step, [independent.selected() == 0, dependent.selected() == 0]);
					}
					dialogs::close_window(b);
					return;
				}
				(None, _) => "Only real number values are allowed for start value.",
				(_, None) => "Only real number values are allowed for step size.",
			};
			if let Some(p) = b.root().and_downcast::<gtk::Window>() {
				dialogs::show_error(&p, message.into());
			}
		});
		cancel.connect_clicked(dialogs::close_window);
		dialogs::add_escape(&dlg);
		dlg.present();
	}

	/// The table from a new start: its first row is the first shown.
	fn set_settings(&self, start: f64, step: f64, auto: [bool; 2]) {
		let (at, _, left) = self.place.get();
		let row = match at.row {
			Row::At(_) => Row::At(0),
			r => r,
		};
		self.place.set((Spot { row, ..at }, 0, left));
		self.store("Edit Table Settings", |t| {
			t.start = start;
			t.step = step;
			t.set_auto(auto);
		});
		self.redraw();
	}

	/// The page is drawn again: keep the place, store nothing more.
	pub fn detach(&self) {
		self.editing.set(false);
		KEPT.with_borrow_mut(|k| {
			k.retain(|(tab, p, _)| tab.upgrade().is_some() && *p != self.pane);
			k.push((self.tab.clone(), self.pane, self.place.get()));
		});
	}

	/// For tests: each row in view as text, cells joined by `|`: the heads, the bodies, then the values.
	pub fn texts(&self) -> Vec<String> {
		let settings = self.settings();
		let columns = self.last_col();
		let top = self.place.get().1;
		[Row::Head, Row::Body]
			.into_iter()
			.chain((top..top + self.rows()).map(Row::At))
			.map(|row| {
				let cells: Vec<String> = (0..columns)
					.map(|col| self.text(Spot { col, row }, &settings))
					.collect();
				cells.join("|")
			})
			.collect()
	}
}
