//! The Data & Statistics page: the problem's lists plotted with cairo. A click on the caption of an axis lists the
//! variables; choosing one plots it (quick plot). Without variables the page shows the case plot, one dot per case
//! at a fixed random place, labelled with its value in the caption list.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};
use nspire_doc::apps::{
	self, App, CATEGORY_COLOURS, Coloured, DataStats, DataStatsEdit, HistogramScale, ListsEdit, Movable, NewApp,
	PlotKind, PlotSpec, Regression, ResidualTarget, Sort, StatCurve, stats_settings,
};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Edit, Layout, PageId, PaneId};
use nspire_math::format::DisplaySettings;

mod bars;
mod categories;
mod colour;
mod context;
mod dialog;
mod image;
mod select;
mod shade;
mod texts;
mod window;

use self::dialog::{Field, ask};
use super::editor::{DocTab, WeakTab};
use super::pictures::Pictures;
use crate::model::calcmenu::Item;
use crate::model::datastats::{self as model, Column, Scene};

/// Lists & Spreadsheet's Quick Graph: the current page, holding one application, gets a Data & Statistics pane
/// on its right that plots `x` (and `y`) as TI's quick plot does: a dot plot of one numeric list, a scatter plot of
/// two, a dot plot split by a string list on `y`. One undo step. `false` when the page has more than one
/// application, the document is read-only, or the lists cannot be plotted.
pub fn quick_graph(tab: &DocTab, x: &str, y: Option<&str>) -> bool {
	let page = tab.page();
	if tab.pane_count() != 1 {
		return false;
	}
	let spec = {
		let doc = tab.doc.borrow();
		let vars = doc.problem(page.problem).map(|p| p.variables()).unwrap_or_default();
		let lists = model::columns_in(&vars, doc.display_settings().angle);
		model::spec(&lists, Some(x), y, PlotKind::Case)
	};
	let Some(spec) = spec else {
		return false;
	};
	let pane = PaneId {
		problem: page.problem,
		page: page.page,
		pane: 1,
	};
	let edits = vec![
		Edit::InsertApp {
			pane,
			app: NewApp::DataStats,
		},
		Edit::SetLayout {
			page,
			layout: Layout::LEFT_RIGHT,
		},
		Edit::DataStats {
			pane,
			edit: DataStatsEdit::Plot(spec),
		},
	];
	tab.transaction("Quick Graph", edits, None, false)
}

/// Draw in a Lists & Spreadsheet statistics dialog: the edits that show `curve` in `window` on a new Data &
/// Statistics pane of `page`, as TI adds it (run 8). The second application goes right of the first, the third below
/// the second, the fourth below the first; on a page of four the curve goes on a new page after it, which the second
/// value names.
pub fn curve_edits(tab: &DocTab, page: PageId, curve: StatCurve, window: [f64; 4]) -> (Vec<Edit>, Option<PageId>) {
	beside(tab, page, DataStatsEdit::Curve { curve, window }, false)
}

/// The edits that make `edit` on a new Data & Statistics pane of `page`, placed as [`curve_edits`] says, or on a new
/// page after it (`new_page`).
pub fn beside(tab: &DocTab, page: PageId, edit: DataStatsEdit, new_page: bool) -> (Vec<Edit>, Option<PageId>) {
	let panes = tab
		.doc
		.borrow()
		.problem(page.problem)
		.and_then(|p| p.page(page.page).map(|p| p.pane_count()))
		.unwrap_or(1);
	let plot = |pane| Edit::DataStats { pane, edit };
	let layout = match if new_page { usize::MAX } else { panes } {
		0 | 1 => Layout::LEFT_RIGHT,
		2 => Layout::TALL_LEFT,
		3 => Layout::FOUR,
		_ => {
			let at = PageId {
				problem: page.problem,
				page: page.page + 1,
			};
			let pane = PaneId {
				problem: at.problem,
				page: at.page,
				pane: 0,
			};
			let app = Some(NewApp::DataStats);
			return (vec![Edit::AddPage { at, app }, plot(pane)], Some(at));
		}
	};
	let pane = PaneId {
		problem: page.problem,
		page: page.page,
		pane: panes.max(1),
	};
	let app = NewApp::DataStats;
	(
		vec![
			Edit::InsertApp { pane, app },
			Edit::SetLayout { page, layout },
			plot(pane),
		],
		None,
	)
}

/// The Data & Statistics menu as TI shows it for the page: each fit shown reads `Hide …` (TI's strings 95 to 117).
pub fn tools_menu(view: Option<&DataStatsView>) -> gio::Menu {
	menu_of(view, crate::model::datastatsmenu::MENU)
}

/// `items` as the page has them: relabelled, and grey where the page has no use for them.
fn menu_of(view: Option<&DataStatsView>, items: &[Item]) -> gio::Menu {
	let menu = super::editor::calc_menu(items, "datastats-menu");
	// From the document, not the view's copy: the menu is rebuilt before the view reloads.
	let page = view.and_then(
		|v| match v.tab.upgrade()?.doc.borrow().pane(v.pane).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => Some(d),
			_ => None,
		},
	);
	// A distribution's page holds no lists for the items to act on.
	if page
		.as_ref()
		.and_then(|p| p.plots.first())
		.is_some_and(|p| !p.curves.is_empty())
	{
		patch(&menu, &|command, label| {
			Some(match view.filter(|_| command == "select-image") {
				Some(v) => v.image_item(),
				None => (label.to_owned(), false),
			})
		});
		return menu;
	}
	let kind = page.as_ref().and_then(DataStats::kind);
	let labelled = page
		.as_ref()
		.and_then(|p| p.plots.first())
		.is_some_and(|p| p.all_labels);
	// Categories on x and numbers on y.
	let upright = page
		.as_ref()
		.is_some_and(|p| p.y.is_some() && (p.x.is_none() || p.nominal[0]) && !p.nominal[1]);
	let split = page.as_ref().is_some_and(|p| p.split.is_some());
	let has = page.as_ref().map_or([false; 2], |p| [p.x.is_some(), p.y.is_some()]);
	let first = page.as_ref().and_then(|p| p.plots.first());
	let sums = first.is_some_and(|p| p.summary.is_some());
	let curved = first.is_some_and(|p| p.normal_pdf.is_some());
	let extended = first.is_some_and(|p| p.extended);
	let summed = first.is_some_and(|p| p.summary.is_some());
	let residual = page
		.as_ref()
		.and_then(|p| p.plots.first())
		.is_some_and(|p| p.residual.is_some());
	let lying = page.as_ref().is_some_and(DataStats::lying);
	let (lines, fits, squared, plotted) = page
		.and_then(|p| p.plots.into_iter().next())
		.map(|p| (p.movables, p.regressions, p.fit_squares, p.plotted))
		.unwrap_or_default();
	// Plot Value needs a numeric x axis; Plot Function also a vertical scale.
	let numeric = kind.is_some_and(|k| k != PlotKind::Case && !k.chart()) && (!upright || !has[0]);
	let scaled = !upright
		&& matches!(
			kind,
			Some(PlotKind::Histogram | PlotKind::NormalProbability | PlotKind::Scatter | PlotKind::XyLine)
		);
	let selected = view.and_then(|v| v.state.borrow().selected.clone());
	let line = view.and_then(DataStatsView::lock_target);
	// Run 3: with a fit selected, item 1 reads its Hide.
	let remove = match selected {
		Some(model::Selected::Line(n)) if lines.iter().any(|l| nspire_doc::sym::same_name(&l.name, &n)) => {
			("Remove Movable Line".to_owned(), true)
		}
		Some(model::Selected::Fit(f)) if fits.contains(&f) => (format!("Hide {}", f.name()), true),
		// Strings 35 and 36.
		Some(model::Selected::Plotted(n)) => match plotted.iter().find(|p| nspire_doc::sym::same_name(&p.name, &n)) {
			Some(p) => (
				if p.function {
					"Remove Plotted Function"
				} else {
					"Remove Plotted Value"
				}
				.to_owned(),
				true,
			),
			None => ("Remove".to_owned(), false),
		},
		Some(model::Selected::NormalPdf) if curved => ("Hide Normal PDF".to_owned(), true),
		Some(model::Selected::Text(_)) => ("Remove".to_owned(), true),
		Some(model::Selected::Region(_)) => ("Remove Shaded Region".to_owned(), true),
		_ => ("Remove".to_owned(), false),
	};
	// TI's labels follow the page: strings 33, 38 and the Hide of each fit shown (95 to 117).
	// Run 5: Residuals needs a selected line or fit; strings 42 and 43.
	let squares = match view.and_then(|v| v.state.borrow().selected.clone()) {
		Some(model::Selected::Line(n)) => lines
			.iter()
			.find(|l| nspire_doc::sym::same_name(&l.name, &n))
			.map(|l| l.squares.is_some()),
		Some(model::Selected::Fit(f)) => fits.contains(&f).then(|| squared.contains(&f)),
		Some(
			model::Selected::Plotted(_)
			| model::Selected::NormalPdf
			| model::Selected::Text(_)
			| model::Selected::Region(_),
		)
		| None => None,
	};
	patch(&menu, &|command, label| match command {
		"remove" => Some(remove.clone()),
		"hide-text" => view.map(DataStatsView::hide_item),
		"select-image" => Some(view.map_or((label.to_owned(), false), DataStatsView::image_item)),
		"shade" => view.map(|v| (label.to_owned(), v.shade_target().is_some())),
		"plot-value" => Some(("Plot Value".to_owned(), numeric)),
		"plot-function" => Some(("Plot Function".to_owned(), scaled)),
		"bin-equal" | "bin-list" => Some((label.to_owned(), kind == Some(PlotKind::Histogram))),
		// TI has no scale for the bars of a Summary Plot.
		"scale-0" | "scale-1" | "scale-2" => Some((label.to_owned(), kind == Some(PlotKind::Histogram) && !summed)),
		// Run 9: a split page and a pie chart take no second list.
		"add-x" => Some((
			label.to_owned(),
			!split
				&& !(sums && lying)
				&& !matches!(kind, Some(PlotKind::PieChart | PlotKind::Scatter | PlotKind::XyLine)),
		)),
		// Run 8: a page with a list or sums on y takes no other there.
		"add-y" => Some((label.to_owned(), !split && !has[1] && (lying || !sums))),
		// A page without lists asks for both **[TI]**.
		"pick-x-summary" | "pick-y-summary" if kind == Some(PlotKind::Case) => {
			let axis = if command == "pick-x-summary" { "X" } else { "Y" };
			view.map(|v| (format!("Add {axis} Variable with Summary List"), v.has_numbers()))
		}
		"add-x-summary" | "pick-x-summary" => {
			let one = has == [false, true] && !split && kind != Some(PlotKind::Case);
			Some((label.to_owned(), one))
		}
		"add-y-summary" | "pick-y-summary" => {
			let one = has == [true, false] && !split && kind != Some(PlotKind::Case);
			Some((label.to_owned(), one))
		}
		"sums-of-x" | "sums-of-y" => view.map(|v| (label.to_owned(), v.has_numbers())),
		"remove-x" => Some((label.to_owned(), has[0] || sums && lying)),
		"remove-y" => Some((label.to_owned(), has[1] || sums)),
		"split" => Some((
			label.to_owned(),
			!split && matches!(kind, Some(PlotKind::DotChart | PlotKind::BarChart)),
		)),
		"unsplit" => Some((label.to_owned(), split)),
		"force-x" => view.map(|v| v.force_item(true)),
		"force-y" => view.map(|v| v.force_item(false)),
		"normal-pdf" => Some((
			if curved { "Hide Normal PDF" } else { "Show Normal PDF" }.to_owned(),
			kind == Some(PlotKind::Histogram) && !lying,
		)),
		"whiskers" => Some((
			if extended {
				"Show Box Plot Outliers"
			} else {
				"Extend Box Plot Whiskers"
			}
			.to_owned(),
			kind == Some(PlotKind::Box),
		)),
		// Strings 214 and 215.
		"all-labels" => Some((
			if labelled { "Hide All Labels" } else { "Show All Labels" }.to_owned(),
			matches!(kind, Some(PlotKind::BarChart | PlotKind::PieChart)),
		)),
		"graph-trace" => Some(("Graph Trace".to_owned(), kind.is_some_and(|k| k != PlotKind::Case))),
		// Strings 12 and 13: an X-Y line plot is a scatter plot with connecting lines.
		"connect-points" => Some(match kind {
			Some(PlotKind::XyLine) => ("Hide Connecting Lines".to_owned(), true),
			k => ("Connect Data Points".to_owned(), k == Some(PlotKind::Scatter)),
		}),
		"residual-squares" => Some(match squares {
			Some(true) => ("Hide Residual Squares".to_owned(), true),
			on => ("Show Residual Squares".to_owned(), on.is_some()),
		}),
		// Strings 44 and 45.
		"residual-plot" => Some(if residual {
			("Hide Residual Plot".to_owned(), true)
		} else {
			(
				"Show Residual Plot".to_owned(),
				view.and_then(DataStatsView::residual_target).is_some(),
			)
		}),
		"window-settings" | "zoom-data" | "zoom-in" | "zoom-out" => {
			let numbers = view.is_some_and(|v| v.window().iter().any(Option::is_some));
			Some((label.to_owned(), numbers))
		}
		"lock-intercept" => Some(match &line {
			Some(l) if l.locked => ("Unlock Movable Line Intercept".to_owned(), true),
			l => ("Lock Intercept at Zero".to_owned(), l.is_some()),
		}),
		"movable-line" => Some((label.to_owned(), numeric)),
		c => match plot_type(c) {
			Some(to) => view.map(|v| {
				// TI leaves a histogram of sums a histogram.
				let fixed = sums && kind == Some(PlotKind::Histogram) && to != PlotKind::Histogram;
				(label.to_owned(), !fixed && v.spec_of(to).is_some())
			}),
			None => c
				.strip_prefix("regression-")
				.and_then(|n| Regression::ALL.get(n.parse::<usize>().ok()?))
				.map(|f| match fits.contains(f) {
					true => (format!("Hide {}", f.name()), true),
					false => (label.to_owned(), kind.is_some_and(PlotKind::two_lists)),
				}),
		},
	});
	menu
}

/// The plot type of a menu command.
fn plot_type(command: &str) -> Option<PlotKind> {
	Some(match command {
		"dot-plot" => PlotKind::Dot,
		"box-plot" => PlotKind::Box,
		"histogram" => PlotKind::Histogram,
		"normal-probability" => PlotKind::NormalProbability,
		"scatter" => PlotKind::Scatter,
		"xy-line" => PlotKind::XyLine,
		"dot-chart" => PlotKind::DotChart,
		"bar-chart" => PlotKind::BarChart,
		"pie-chart" => PlotKind::PieChart,
		_ => return None,
	})
}

/// Takes an item's command and label and gives its label and whether it can be used, or none to leave it.
type Relabel<'a> = &'a dyn Fn(&str, &str) -> Option<(String, bool)>;

/// Relabels or greys items of `menu`, its sections and submenus.
fn patch(menu: &gio::Menu, patch: Relabel) {
	for i in 0..menu.n_items() {
		for link in [gio::MENU_LINK_SECTION, gio::MENU_LINK_SUBMENU] {
			if let Some(sub) = menu.item_link(i, link).and_downcast::<gio::Menu>() {
				self::patch(&sub, patch);
			}
		}
		let text = |name: &str| {
			menu.item_attribute_value(i, name, Some(glib::VariantTy::STRING))
				.and_then(|v| v.get::<String>())
		};
		let label = text(gio::MENU_ATTRIBUTE_LABEL).unwrap_or_default();
		if let Some((label, on)) = text(gio::MENU_ATTRIBUTE_TARGET).and_then(|t| patch(&t, &label)) {
			let item = gio::MenuItem::from_model(menu, i);
			item.set_label(Some(&label));
			if !on {
				item.set_action_and_target_value(Some("win.unavailable"), None);
			}
			menu.remove(i);
			menu.insert_item(i, &item);
		}
	}
}

/// The fits a scatter or X-Y line plot shows, and its lists.
fn fits_of(page: &DataStats) -> Option<(Vec<Regression>, String, String)> {
	let fits = page.plots.first()?.regressions.clone();
	page.kind().filter(|k| k.two_lists() && !fits.is_empty())?;
	Some((fits, page.x.clone()?, page.y.clone()?))
}

/// The plotted values and functions of the page worked out on the problem's engine: a value from its expression, a
/// function by its name (so it follows a new definition of `f1`). One without a number now is left out.
fn overlays(
	cas: &mut nspire_cas::GiacCas,
	items: &[nspire_doc::apps::Plotted],
	settings: &DisplaySettings,
) -> Vec<model::Overlay> {
	items
		.iter()
		.filter_map(|p| {
			let (draw, label) = if p.function {
				let call = nspire_math::parse(&format!("{}(x)", p.name)).ok()?;
				let f = super::graphs::compile(cas, &call, "x", settings)?;
				(model::Drawn::Function(f), p.label())
			} else {
				let (value, shown) = model::value_of(cas, &p.expression, settings).ok()?;
				let f =
					nspire_math::eval::compile(&value, "x", &nspire_math::eval::NoEnvironment, settings.angle).ok()?;
				let label = nspire_doc::apps::Plotted { shown, ..p.clone() }.label();
				(model::Drawn::Value(f.eval(0.0)), label)
			};
			Some(model::Overlay {
				name: p.name.clone(),
				label,
				draw,
			})
		})
		.collect()
}

/// A Data & Statistics pane. Clones share it.
#[derive(Clone)]
pub struct DataStatsView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Overlay,
	/// The page's sliders.
	pub sliders: super::slider::Layer,
	/// The drawing.
	pub area: gtk::DrawingArea,
	marks: gtk::Fixed,
	/// The caption under the horizontal axis: its variable, or TI's prompt.
	pub x_caption: gtk::Button,
	/// The caption beside the vertical axis.
	pub y_caption: gtk::Button,
	/// The open variable list of an axis.
	popup: Rc<RefCell<Option<gtk::Popover>>>,
	/// `Caption: NAME` of the case plot.
	caption: gtk::Label,
	/// `No lists in this problem`.
	empty: gtk::Label,
	/// Tick values, case labels and row names.
	labels: RefCell<Vec<gtk::Label>>,
	/// The box of a split's legend, under its texts.
	legend: gtk::DrawingArea,
	/// The text being typed.
	typing: RefCell<Option<texts::TextEntry>>,
	/// Plot Value's and Plot Function's entry in the axis band: `v1 :=` and the text.
	entry_row: gtk::Box,
	entry_prompt: gtk::Label,
	/// The text entered after the prompt.
	pub entry: gtk::Entry,
	tab: WeakTab,
	pane: PaneId,
	pictures: Rc<Pictures>,
	state: RefCell<State>,
}

/// What a list of the open list of variables is taken for.
#[derive(Clone, Copy, Default, PartialEq)]
enum Pick {
	/// An axis: true is the horizontal one.
	Axis(bool),
	/// Split Categories by Variable.
	#[default]
	Split,
	/// Add X Summary List (true) or Add Y Summary List.
	Summary(bool),
	/// Set Caption.
	Caption,
}

#[derive(Default)]
struct State {
	/// The labels have the shades for a dark theme.
	dark: bool,
	page: Option<DataStats>,
	columns: Vec<Column>,
	/// The page's distribution curve (Lists & Spreadsheet's Draw), drawn instead of lists.
	curve: Option<model::Curve>,
	scene: Scene,
	/// What the open list of variables is for.
	picking: Pick,
	/// The rows of that list.
	choices: Vec<String>,
	/// The fits shown, as the engine computed them for the current lists.
	fits: Vec<model::Fit>,
	/// The line or fit drawn thick with its label, which Remove and Lock act on.
	selected: Option<model::Selected>,
	/// A movable line being dragged.
	drag: Option<Drag>,
	/// A point being dragged.
	point: Option<PointDrag>,
	/// The case Graph Trace is on (row from 0).
	trace: Option<usize>,
	/// The text being dragged.
	text: Option<texts::TextDrag>,
	/// The region being drawn or resized.
	shading: Option<model::Shading>,
	/// Where the trace stops in the scene, and where it starts.
	stops: (Vec<model::Stop>, usize),
	/// Zoom - In (true) or Zoom - Out waits for a click or a box on the page, until Escape or another command.
	zoom: Option<bool>,
	/// The ends of the box being dragged.
	rubber: Option<[(f64, f64); 2]>,
	/// Counts engine runs: a result older than the newest is dropped.
	runs: u64,
	/// The plotted values and functions, as the engine worked them out for the current variables.
	overlays: Vec<model::Overlay>,
	/// The variable the open entry plots and whether it is a function.
	entering: Option<(String, bool)>,
	/// The case last clicked: Color takes its category.
	row: Option<usize>,
	/// Select Image is on, and where the pointer pressed.
	imaging: Option<(f64, f64)>,
}

/// A movable line being dragged: its place among the page's lines, the line before the drag, how it was taken,
/// where the drag began (a point of the plot) and the line now.
struct Drag {
	index: usize,
	line: Movable,
	grip: model::Grip,
	from: (f64, f64),
	now: [f64; 2],
}

impl State {
	/// The colour of the scene's region `at`, unless it is TI's grey.
	fn region_colour(&self, at: usize) -> Option<u32> {
		let (target, _) = self.scene.shaded.get(at)?;
		let plot = self.page.as_ref()?.plots.first()?;
		plot.colour(&Coloured::Region(target.clone()))
			.filter(|c| *c != 0xC0_C1C0)
	}

	/// The plot type and lists, which a trace ends with.
	fn plotted(&self) -> Option<(Option<PlotKind>, Option<&str>, Option<&str>)> {
		self.page.as_ref().map(|p| (p.kind(), p.x.as_deref(), p.y.as_deref()))
	}
}

/// A point of a scatter or X-Y line plot being dragged: its case (row from 0), its place among the dots drawn, its
/// centre and the press when taken, and its centre now (none until the pointer moves).
struct PointDrag {
	row: usize,
	dot: usize,
	centre: (f64, f64),
	from: (f64, f64),
	at: Option<(f64, f64)>,
}

/// Where a drag writes a value of a list.
enum Home {
	/// The variable; the cells of a column bound to it follow.
	List,
	/// The cell of this column, as other cells of the column hold formulas.
	Cell(PaneId, usize),
}

/// Whether a formula gives the cell its value: `=a1^2`, not `=2.5` or `="a"`.
fn computed(cell: &apps::Cell) -> bool {
	let text = cell.formula.trim_start_matches('=').trim();
	let constant = apps::parse_number(text).is_some() || text.starts_with('"') || text == cell.data.trim();
	!(constant || text.is_empty())
}

/// A name for a plotted value or function that problem `problem` does not have: `wanted`, or the first free one of
/// `v1`, `v2`… or `f1`, `f2`…
fn free_name(tab: &DocTab, problem: usize, wanted: Option<String>, function: bool) -> Option<String> {
	let taken = (tab.doc.borrow().problem(problem)).map(|p| p.variables());
	let taken = taken.unwrap_or_default();
	let stem = if function { "f" } else { "v" };
	(wanted.into_iter())
		.chain((1..1000).map(|i| format!("{stem}{i}")))
		.find(|n| !taken.iter().any(|v| nspire_doc::sym::same_name(&v.name, n)))
}

/// The edits that put `line` on the page and its function in the problem.
fn line_edits(pane: PaneId, line: Movable) -> Vec<Edit> {
	let (params, kind) = if line.vertical {
		(None, VarKind::Number)
	} else {
		(Some("x".into()), VarKind::Function)
	};
	let variable = Variable {
		params,
		..Variable::new(&line.name, kind, &line.function())
	};
	vec![
		Edit::DataStats {
			pane,
			edit: DataStatsEdit::MovableLine(line),
		},
		Edit::SetVariable {
			problem: pane.problem,
			variable,
		},
	]
}

impl std::ops::Deref for DataStatsView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

fn caption() -> gtk::Button {
	let b = gtk::Button::with_label(model::ADD_VARIABLE);
	b.add_css_class("flat");
	b.add_css_class("datastats-caption");
	b
}

fn label(text: &str, class: &str) -> gtk::Label {
	let l = gtk::Label::new(Some(text));
	l.add_css_class(class);
	l.set_can_target(false);
	l
}

fn add_css() {
	thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
	if DONE.replace(true) {
		return;
	}
	if let Some(display) = gdk::Display::default() {
		let p = gtk::CssProvider::new();
		p.load_from_string(
			".datastats-caption { padding: 0 4px; min-height: 0; }\n\
			 .datastats-caption:not(:hover) { opacity: 0.6; }\n\
			 .datastats-mark { font-size: 0.85em; }\n\
			 .datastats-legend { border: 1px solid currentColor; }\n\
			 .datastats-card { padding: 2px 4px; }\n\
			 .datastats-halo { text-shadow: 1px 0 @theme_base_color, -1px 0 @theme_base_color, \
			 0 1px @theme_base_color, 0 -1px @theme_base_color; }\n\
			 .datastats-note { font-size: 0.8em; opacity: 0.7; }",
		);
		gtk::style_context_add_provider_for_display(&display, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	}
}

/// A transform that turns a widget to read bottom to top with its centre at `(x, y)`.
fn upright(x: f64, y: f64, w: f64, h: f64) -> gtk::gsk::Transform {
	gtk::gsk::Transform::new()
		.translate(&gtk::graphene::Point::new((x - h / 2.0) as f32, (y + w / 2.0) as f32))
		.rotate(-90.0)
}

fn size(w: &impl IsA<gtk::Widget>) -> (f64, f64) {
	(
		f64::from(w.measure(gtk::Orientation::Horizontal, -1).1),
		f64::from(w.measure(gtk::Orientation::Vertical, -1).1),
	)
}

impl DataStatsView {
	/// The view of the Data & Statistics page on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId) -> DataStatsView {
		add_css();
		let area = gtk::DrawingArea::new();
		area.set_hexpand(true);
		area.set_vexpand(true);
		area.set_focusable(true);
		area.update_property(&[gtk::accessible::Property::Label("Data & Statistics")]);
		let marks = gtk::Fixed::new();
		let x_caption = caption();
		let y_caption = caption();
		let caption = label("", "datastats-mark");
		let empty = label(model::NO_LISTS, "datastats-empty");
		let entry_prompt = gtk::Label::new(None);
		let entry = gtk::Entry::new();
		entry.set_width_chars(12);
		entry.update_property(&[gtk::accessible::Property::Label("Value or function")]);
		let entry_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		entry_row.append(&entry_prompt);
		entry_row.append(&entry);
		entry_row.set_visible(false);
		let legend = gtk::DrawingArea::new();
		legend.set_css_classes(&["view", "datastats-legend"]);
		legend.set_can_target(false);
		for w in [
			legend.upcast_ref::<gtk::Widget>(),
			x_caption.upcast_ref(),
			y_caption.upcast_ref(),
			caption.upcast_ref(),
			empty.upcast_ref(),
			entry_row.upcast_ref(),
		] {
			marks.put(w, 0.0, 0.0);
		}
		let popup: Rc<RefCell<Option<gtk::Popover>>> = Rc::default();
		let open = popup.clone();
		// A popover left open when the page goes must not outlive its parent.
		area.connect_destroy(move |_| {
			if let Some(p) = open.borrow_mut().take() {
				p.unparent();
			}
		});
		let root = gtk::Overlay::new();
		root.set_child(Some(&area));
		root.add_overlay(&marks);
		root.set_measure_overlay(&marks, false);
		let sliders = super::slider::Layer::new(tab, pane, &root);
		let v = DataStatsView(Rc::new(Inner {
			root,
			area,
			marks,
			x_caption,
			y_caption,
			popup,
			caption,
			empty,
			labels: RefCell::new(Vec::new()),
			legend,
			sliders,
			typing: RefCell::default(),
			entry_row,
			entry_prompt,
			entry,
			tab: tab.downgrade(),
			pane,
			pictures: Rc::default(),
			state: RefCell::new(State::default()),
		}));
		let weak = Rc::downgrade(&v.0);
		v.area.set_draw_func(move |_, cr, _, _| {
			if let Some(v) = weak.upgrade() {
				DataStatsView(v).draw(cr);
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.legend.set_draw_func(move |area, cr, _, _| {
			let Some(v) = weak.upgrade() else {
				return;
			};
			let s = v.state.borrow();
			let Some(legend) = &s.scene.legend else {
				return;
			};
			let fg = area.color();
			let [x0, y0, ..] = legend.area;
			cr.set_line_width(1.0);
			for &(x, y, rgb, shape) in &legend.symbols {
				bars::symbol(cr, shape, (x - x0, y - y0, legend.radius), rgb);
				cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), fg.alpha().into());
				let _ = cr.stroke();
			}
		});
		let motion = gtk::EventControllerMotion::new();
		let weak = Rc::downgrade(&v.0);
		motion.connect_motion(move |_, x, _| {
			if let Some(v) = weak.upgrade().map(DataStatsView) {
				v.move_shade(x);
			}
		});
		v.marks.add_controller(motion);
		v.add_context_menu();
		let twice = gtk::GestureClick::new();
		let weak = Rc::downgrade(&v.0);
		twice.connect_pressed(move |_, n, _, _| {
			if let Some(v) = weak.upgrade().filter(|_| n == 2) {
				DataStatsView(v).open_text();
			}
		});
		v.marks.add_controller(twice);
		// Dragging a movable line; on the overlay, as its labels lie over the drawing.
		let drag = gtk::GestureDrag::new();
		let weak = Rc::downgrade(&v.0);
		drag.connect_drag_begin(move |g, x, y| {
			if !weak.upgrade().is_some_and(|v| DataStatsView(v).begin_drag(x, y)) {
				g.set_state(gtk::EventSequenceState::Denied);
			}
		});
		let weak = Rc::downgrade(&v.0);
		drag.connect_drag_update(move |g, dx, dy| {
			if let (Some(v), Some((x, y))) = (weak.upgrade(), g.start_point()) {
				DataStatsView(v).update_drag(x + dx, y + dy);
			}
		});
		let weak = Rc::downgrade(&v.0);
		drag.connect_drag_end(move |g, _, _| {
			let Some(v) = weak.upgrade() else { return };
			// Without a start the page was drawn again below the pointer: nothing was let go.
			if g.start_point().is_none() {
				let mut s = v.state.borrow_mut();
				(s.drag, s.point, s.text, s.rubber) = (None, None, None, None);
				return;
			}
			DataStatsView(v).end_drag();
		});
		v.root.add_controller(drag);
		let weak = Rc::downgrade(&v.0);
		v.area.connect_resize(move |_, _, _| {
			if let Some(v) = weak.upgrade() {
				// Not during layout: moving the captions queues another one.
				glib::idle_add_local_once(move || DataStatsView(v).relayout());
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.entry.connect_activate(move |_| {
			if let Some(v) = weak.upgrade() {
				DataStatsView(v).commit_entry();
			}
		});
		// Escape leaves the entry without plotting.
		let keys = gtk::EventControllerKey::new();
		let weak = Rc::downgrade(&v.0);
		keys.connect_key_pressed(move |_, key, _, _| {
			if key != gdk::Key::Escape {
				return glib::Propagation::Proceed;
			}
			if let Some(v) = weak.upgrade().map(DataStatsView) {
				v.close_entry();
				v.area.grab_focus();
			}
			glib::Propagation::Stop
		});
		v.entry.add_controller(keys);
		// Graph Trace: Left and Right step through the points, Escape ends it.
		let keys = gtk::EventControllerKey::new();
		let weak = Rc::downgrade(&v.0);
		keys.connect_key_pressed(move |_, key, _, _| {
			let step = match key {
				gdk::Key::Left => -1,
				gdk::Key::Right => 1,
				gdk::Key::Escape => 0,
				gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::Delete | gdk::Key::BackSpace => {
					if weak.upgrade().is_some_and(|v| DataStatsView(v).picture_key(key)) {
						return glib::Propagation::Stop;
					}
					let Some(v) = weak
						.upgrade()
						.map(DataStatsView)
						.filter(|v| v.selected_text().is_some())
					else {
						return glib::Propagation::Proceed;
					};
					if matches!(key, gdk::Key::Delete | gdk::Key::BackSpace) {
						v.remove();
					} else {
						v.open_text();
					}
					return glib::Propagation::Stop;
				}
				_ => return glib::Propagation::Proceed,
			};
			if step == 0
				&& let Some(v) = weak.upgrade().map(DataStatsView)
				&& (v.set_zoom(None) || v.end_shade() || v.end_image())
			{
				return glib::Propagation::Stop;
			}
			if weak.upgrade().is_some_and(|v| DataStatsView(v).trace_step(step)) {
				glib::Propagation::Stop
			} else {
				glib::Propagation::Proceed
			}
		});
		v.area.add_controller(keys);
		for horizontal in [true, false] {
			let weak = Rc::downgrade(&v.0);
			let b = if horizontal { &v.x_caption } else { &v.y_caption };
			b.connect_clicked(move |_| {
				if let Some(v) = weak.upgrade() {
					DataStatsView(v).pick(horizontal);
				}
			});
		}
		v.reload();
		v
	}

	/// Re-read the page and the problem's lists (a variable may have changed).
	pub fn reload(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		self.sliders.reload();
		let (page, columns, curve) = {
			let doc = tab.doc.borrow();
			let page = match doc.pane(self.pane).and_then(|p| p.app()) {
				Ok(App::DataStats(mut d)) => {
					let digits = stats_settings(&doc).digits;
					let lines = d.plots.iter_mut().flat_map(|p| &mut p.movables);
					lines.for_each(|l| l.digits = digits);
					Some(d)
				}
				_ => None,
			};
			let vars = doc
				.problem(self.pane.problem)
				.map(|p| p.variables())
				.unwrap_or_default();
			let curve = page.as_ref().and_then(|p| model::curve(p, &vars));
			let mut columns = model::columns_in(&vars, doc.display_settings().angle);
			if let Some(p) = &page {
				columns = model::as_read(columns, p);
			}
			(page, columns, curve)
		};
		self.pictures
			.load(page.as_ref().map_or(&[][..], |p| &p.images), &tab, &self.area);
		let fits = page.as_ref().and_then(fits_of);
		let plotted = page
			.as_ref()
			.and_then(|p| p.plots.first())
			.map(|p| p.plotted.clone())
			.unwrap_or_default();
		let run = {
			let mut s = self.state.borrow_mut();
			// A selection the page no longer has (undo, Hide, another plot) goes.
			let plot = page.as_ref().and_then(|p| p.plots.first());
			let kept = match &s.selected {
				Some(model::Selected::Line(n)) => {
					plot.is_some_and(|p| p.movables.iter().any(|l| nspire_doc::sym::same_name(&l.name, n)))
				}
				Some(model::Selected::Fit(f)) => plot.is_some_and(|p| p.regressions.contains(f)),
				Some(model::Selected::Plotted(n)) => {
					plot.is_some_and(|p| p.plotted.iter().any(|q| nspire_doc::sym::same_name(&q.name, n)))
				}
				Some(model::Selected::NormalPdf) => plot.is_some_and(|p| p.normal_pdf.is_some()),
				Some(model::Selected::Text(id)) => plot.is_some_and(|p| p.texts.iter().any(|t| t.id == *id)),
				Some(model::Selected::Region(t)) => plot.is_some_and(|p| p.shades.iter().any(|s| s.0 == *t)),
				None => true,
			};
			if !kept {
				s.selected = None;
			}
			let same = page.as_ref().map(|p| (p.kind(), p.x.as_deref(), p.y.as_deref())) == s.plotted();
			if !same {
				s.trace = None;
			}
			// The Document Tools were filled when the edit landed, from the page before it.
			let kinds = |columns: &[Column]| columns.iter().map(Column::is_numeric).collect::<Vec<_>>();
			if s.page.is_some() && (s.page != page || kinds(&s.columns) != kinds(&columns)) {
				let weak = self.tab.clone();
				glib::idle_add_local_once(move || {
					if let Some(tab) = weak.upgrade()
						&& let Some(w) = tab.window()
					{
						w.document_edited(&tab, false);
					}
				});
			}
			s.page = page;
			s.columns = columns;
			s.curve = curve;
			s.runs += 1;
			if fits.is_none() {
				s.fits.clear();
			}
			if plotted.is_empty() {
				s.overlays.clear();
			}
			s.runs
		};
		// Plotted values and functions follow the problem's variables too.
		if !plotted.is_empty() {
			let settings = stats_settings(&tab.doc.borrow());
			let weak = Rc::downgrade(&self.0);
			let cas = tab.cas(self.pane.problem);
			glib::spawn_future_local(async move {
				let out = cas
					.call(move |c| overlays(c, &plotted, &settings))
					.await
					.unwrap_or_default();
				if let Some(v) = weak.upgrade().map(DataStatsView) {
					let current = v.state.borrow().runs == run;
					if current {
						v.state.borrow_mut().overlays = out;
						v.relayout();
					}
				}
			});
		}
		self.relayout();
		// The fits follow the lists: the engine computes them again, then the page draws them.
		if let Some((fits, x, y)) = fits {
			let (settings, diagnostics) = {
				let doc = tab.doc.borrow();
				let diagnostics = doc.setting("ds_diagnostics").is_some_and(|v| v.trim() == "1");
				(stats_settings(&doc), diagnostics)
			};
			let weak = Rc::downgrade(&self.0);
			let cas = tab.cas(self.pane.problem);
			glib::spawn_future_local(async move {
				let mut out = cas
					.call(move |c| model::redraw_fits(c, &fits, &x, &y, &settings))
					.await
					.unwrap_or_default();
				if !diagnostics {
					out.iter_mut().for_each(|f| f.r2 = None);
				}
				if let Some(v) = weak.upgrade().map(DataStatsView) {
					let changed = {
						let mut s = v.state.borrow_mut();
						let changed = s.runs == run && s.fits != out;
						if changed {
							s.fits = out;
						}
						changed
					};
					if changed {
						v.relayout();
					}
				}
			});
		}
	}

	/// Lay the plot out for the current size and move the captions and labels.
	fn relayout(&self) {
		let width = f64::from(self.area.width().max(1));
		let height = f64::from(self.area.height().max(1));
		let cases = self.selected_cases();
		let build = |unit: f64| {
			let s = self.state.borrow();
			// A line being dragged is drawn where the pointer has it.
			let dragged = s.drag.as_ref().and_then(|d| {
				let mut page = s.page.clone()?;
				let line = page.plots.first_mut()?.movables.get_mut(d.index)?;
				[line.m, line.b] = d.now;
				Some(page)
			});
			let page = dragged.as_ref().or(s.page.as_ref());
			let scene = match &s.curve {
				Some(c) => model::curve_layout(c, width, height, unit),
				None => {
					let rubber = s
						.rubber
						.map(|[a, b]| (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()));
					let selected = s.selected.as_ref();
					let mut scene = model::layout_scaled(&s.columns, page, &s.fits, selected, width, height, unit);
					model::overlay(&mut scene, &s.overlays, page, selected, width);
					// A plot of two lists draws its lines with its fits.
					if let Some(p) = page
						&& p.kind().is_some_and(|k| !k.two_lists())
					{
						model::vertical_lines(&mut scene, p, s.selected.as_ref(), width, unit);
					}
					if let Some(p) = page
						&& let Some(target) = p.plots.first().and_then(|q| q.residual.as_ref())
					{
						let points = model::residuals(&s.columns, p, &s.fits, &s.overlays, target);
						model::residual_plot(&mut scene, &points, width, height);
					}
					let active = (s.shading.as_ref(), s.selected.as_ref());
					model::shade(&mut scene, page, active, &s.fits, &s.overlays, height);
					scene.lit = model::lit(&scene, &cases);
					// A point being dragged is drawn where the pointer has it; an X-Y line's joins and the fits
					// follow on release only.
					if let Some(p) = &s.point
						&& let Some(at) = p.at
						&& let Some(d) = scene.dots.get_mut(p.dot)
					{
						(d.0, d.1) = at;
					}
					scene.rubber = rubber;
					scene
				}
			};
			let stops = match page {
				Some(p) if s.curve.is_none() => model::stops(&scene, &s.columns, p, unit),
				_ => Default::default(),
			};
			(scene, s.curve.is_some(), stops)
		};
		let unit = model::scale(width, height);
		let (mut scene, curve, mut stops) = build(unit);
		let more = self.crowded(&scene, width, height);
		if more > 1.0 {
			(scene, _, stops) = build(unit * more);
		}
		// The entry sits in the middle of the horizontal axis band, as TI's.
		if self.entry_row.is_visible() {
			let (ew, eh) = size(&self.entry_row);
			self.marks.move_(
				&self.entry_row,
				((width - ew) / 2.0).max(0.0),
				(height - eh - 2.0).max(0.0),
			);
		}
		self.legend.set_visible(scene.legend.is_some());
		if let Some([x, y, w, h]) = scene.legend.as_ref().map(|l| l.area) {
			self.legend.set_content_width(w.ceil() as i32);
			self.legend.set_content_height(h.ceil() as i32);
			self.marks.move_(&self.legend, x, y);
			self.legend.queue_draw();
		}
		// A curve's axes name its variable and density: they list no variables.
		self.x_caption.set_can_target(!curve);
		self.y_caption.set_can_target(!curve);
		self.x_caption
			.set_label(scene.x_caption.as_deref().unwrap_or(model::ADD_VARIABLE));
		self.y_caption
			.set_label(scene.y_caption.as_deref().unwrap_or(model::ADD_VARIABLE));
		// Each caption is centred on its axis (run 7), the horizontal one at the foot of its band.
		let side = scene.bands.first().copied().unwrap_or((0.0, 0.0, 0.0, height));
		let foot = scene.bands.get(1).map_or(height, |b| b.1 + b.3);
		let (xw, xh) = size(&self.x_caption);
		self.marks.move_(
			&self.x_caption,
			((side.2 + width - xw) / 2.0).max(0.0),
			(foot - xh).max(0.0),
		);
		// The vertical caption reads bottom to top in the left band.
		let (yw, yh) = size(&self.y_caption);
		self.marks
			.set_child_transform(&self.y_caption, Some(&upright(yh / 2.0, side.3 / 2.0, yw, yh)));
		self.caption.set_visible(scene.caption.is_some());
		self.caption.set_label(
			&scene
				.caption
				.as_deref()
				.map(|c| format!("Caption: {c}"))
				.unwrap_or_default(),
		);
		let band = scene.bands.first().map_or(0.0, |b| b.2);
		self.marks.move_(&self.caption, band + 4.0, 2.0);
		self.empty.set_visible(scene.empty);
		let (ew, eh) = size(&self.empty);
		self.marks.move_(
			&self.empty,
			((width + band - ew) / 2.0).max(0.0),
			((height - eh) / 2.0).max(0.0),
		);
		for l in self.labels.borrow_mut().drain(..) {
			self.marks.remove(&l);
		}
		let mut labels = Vec::new();
		let below: Vec<_> = scene
			.texts
			.iter()
			.map(|t| (label(&t.0, "datastats-mark"), t.1, t.2))
			.collect();
		// Names that do not fit side by side stand upright, as TI's; the longest end above the caption.
		let turned = scene
			.slot
			.is_some_and(|slot| below.iter().any(|(l, ..)| size(l).0 > slot));
		for (l, x, y) in below {
			let (lw, lh) = size(&l);
			if turned {
				let room = (foot - xh - y).max(lh);
				l.set_ellipsize(gtk::pango::EllipsizeMode::End);
				let lw = lw.min(room);
				l.set_size_request(lw as i32, -1);
				self.marks.put(&l, 0.0, 0.0);
				self.marks
					.set_child_transform(&l, Some(&upright(x, y + lw / 2.0, lw, lh)));
			} else {
				self.marks.put(&l, (x - lw / 2.0).clamp(0.0, (width - lw).max(0.0)), y);
			}
			labels.push(l);
		}
		for (text, x, y) in &scene.y_texts {
			let l = label(text, "datastats-mark");
			let (lw, lh) = size(&l);
			self.marks.put(&l, (x - lw).max(0.0), y - lh / 2.0);
			labels.push(l);
		}
		for (text, x, y) in &scene.notes {
			let l = label(text, "datastats-note");
			let (_, lh) = size(&l);
			self.marks.put(&l, *x, y - lh / 2.0);
			labels.push(l);
		}
		let dark = super::graphs::is_dark(&self.area.color());
		for (i, (text, x, y, ax, ay)) in scene.anchored.iter().enumerate() {
			let l = label(text, "datastats-mark");
			let rgb = scene.inked.iter().find(|c| c.0 == i).map(|c| c.1);
			if let Some(c) = rgb.and_then(|rgb| super::graphs::colour_of(rgb, dark)) {
				let [r, g, b] = [c.red(), c.green(), c.blue()].map(|v| (v * 65535.0) as u16);
				let attrs = pango::AttrList::new();
				attrs.insert(pango::AttrColor::new_foreground(r, g, b));
				l.set_attributes(Some(&attrs));
			}
			let (lw, lh) = size(&l);
			self.marks.put(&l, x - ax * lw, y - ay * lh);
			labels.push(l);
		}
		let rows = scene.rows.iter().map(|(text, x, y)| (text, *x, *y, 0.5, false));
		let turned = scene
			.turned
			.iter()
			.map(|(text, x, y, above)| (text, *x, *y, *above, true));
		for (text, x, y, above, halo) in rows.chain(turned) {
			let l = label(text, "datastats-mark");
			if halo {
				l.add_css_class("datastats-halo");
			}
			self.marks.put(&l, 0.0, 0.0);
			let (lw, lh) = size(&l);
			let y = y + (0.5 - above) * lw;
			self.marks.set_child_transform(&l, Some(&upright(x, y, lw, lh)));
			labels.push(l);
		}
		// Under the vertical caption, in the same column.
		if let Some((text, y)) = &scene.side {
			let l = gtk::Label::new(Some(text));
			l.set_can_target(false);
			self.marks.put(&l, 0.0, 0.0);
			let (lw, lh) = size(&l);
			self.marks.set_child_transform(&l, Some(&upright(yh / 2.0, *y, lw, lh)));
			labels.push(l);
		}
		let trace = self.state.borrow().trace;
		if let Some(stop) = trace.and_then(|i| stops.0.get(i)) {
			let l = label(&stop.label, "datastats-mark");
			let classes: &[&str] = if stop.card {
				&["view", "datastats-legend", "datastats-card"]
			} else {
				&["datastats-halo"]
			};
			for class in classes {
				l.add_css_class(class);
			}
			let (lw, lh) = size(&l);
			let y = if stop.card { stop.at.1 } else { stop.at.1 - lh / 2.0 };
			let clear = |v: f64, end: f64| v.min(end).max(0.0);
			self.marks.put(&l, clear(stop.at.0, width - lw), clear(y, height - lh));
			labels.push(l);
		}
		labels.extend(self.text_labels());
		*self.labels.borrow_mut() = labels;
		{
			let mut s = self.state.borrow_mut();
			(s.scene, s.stops, s.dark) = (scene, stops, dark);
		}
		self.area.queue_draw();
	}

	/// How many times its scale `scene` needs for its axis texts: they keep their size in a small pane, and would
	/// lie on each other there.
	fn crowded(&self, scene: &model::Scene, width: f64, height: f64) -> f64 {
		let [Some(side), Some(foot)] = [scene.bands.first(), scene.bands.get(1)] else {
			return 1.0;
		};
		let wide = |t: &str| size(&label(t, "datastats-mark")).0;
		let numbers = scene.y_texts.iter().map(|t| wide(&t.0)).fold(0.0, f64::max);
		let mut need = (size(&self.y_caption).1 + numbers + 4.0 * scene.unit) / side.2;
		if numbers == 0.0 {
			need = 1.0;
		}
		if scene.slot.is_none() {
			let texts: Vec<(f64, f64)> = scene.texts.iter().map(|t| (t.1, wide(&t.0))).collect();
			for w in texts.windows(2) {
				let room = (w[1].0 - w[0].0).abs().max(1.0);
				need = need.max(((w[0].1 + w[1].1) / 2.0 + 4.0) / room);
			}
		}
		// The bands take at most half of the pane.
		need.min(width / side.2 / 2.0).min(height / foot.3 / 2.0)
	}

	fn draw(&self, cr: &gtk::cairo::Context) {
		let fg = self.area.color();
		let s = self.state.borrow();
		let ink = |alpha: f32| {
			cr.set_source_rgba(
				f64::from(fg.red()),
				f64::from(fg.green()),
				f64::from(fg.blue()),
				f64::from(fg.alpha() * alpha),
			)
		};
		let fill = |rgb: u32| {
			let ch = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
			cr.set_source_rgb(ch(16), ch(8), ch(0));
		};
		// The thin or the thick lines, each in its own colour; TI's black is the text colour.
		let dark = super::graphs::is_dark(&fg);
		if dark != s.dark {
			// The theme changed: the labels need their other shade.
			let weak = Rc::downgrade(&self.0);
			glib::idle_add_local_once(move || {
				if let Some(v) = weak.upgrade() {
					DataStatsView(v).relayout();
				}
			});
		}
		let stroke = |thick: bool| {
			let lines = if thick { &s.scene.fits } else { &s.scene.lines };
			let paint = |range: Range<usize>, rgb: u32| {
				ink(1.0);
				if let Some(c) = super::graphs::colour_of(rgb, dark) {
					cr.set_source_rgb(c.red().into(), c.green().into(), c.blue().into());
				}
				for &(x0, y0, x1, y1) in lines.get(range).unwrap_or_default() {
					cr.move_to(x0, y0);
					cr.line_to(x1, y1);
				}
				let _ = cr.stroke();
			};
			let mut from = 0;
			for (_, range, rgb) in s.scene.tints.iter().filter(|t| t.0 == thick) {
				paint(from..range.start, 0);
				paint(range.clone(), *rgb);
				from = range.end;
			}
			paint(from..lines.len(), 0);
		};
		let (width, height) = (self.area.width().into(), self.area.height().into());
		let _ = cr.save();
		// As in TI's software the picture ends at the bands; all of it shows while Select Image is on.
		if s.imaging.is_none() {
			cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
			for &(x, y, w, h) in &s.scene.bands {
				cr.rectangle(0.0, 0.0, width, height);
				cr.rectangle(x, y, w, h);
				cr.clip();
			}
		}
		self.pictures.draw(cr, width, height);
		let _ = cr.restore();
		// TI's grey bands and grid (#E0E0E0 on white) as a faint shade of the text colour.
		ink(0.12);
		for &(x, y, w, h) in &s.scene.bands {
			cr.rectangle(x, y, w, h);
		}
		let _ = cr.fill();
		cr.set_line_width(1.0);
		// On the grid the line at 0 becomes TI's #7D7D7D.
		for (shade, lines) in [(0.12, &s.scene.grid), (0.45, &s.scene.zeros), (1.0, &s.scene.axes)] {
			ink(shade);
			for &(x0, y0, x1, y1) in lines {
				cr.move_to(x0, y0);
				cr.line_to(x1, y1);
			}
			let _ = cr.stroke();
		}
		let _ = cr.save();
		if let Some([_, _, _, _, left, right, bottom]) = s.scene.frame {
			cr.rectangle(left, 0.0, right - left, bottom);
			cr.clip();
		}
		let curve = s.page.as_ref().and_then(|p| p.plots.first()?.curves.first());
		let tested = curve.is_some_and(nspire_doc::apps::StatCurve::is_test);
		for (at, area) in s.scene.areas.iter().enumerate() {
			cr.new_path();
			for (i, &(x, y)) in area.iter().enumerate() {
				if i == 0 {
					cr.move_to(x, y);
				} else {
					cr.line_to(x, y);
				}
			}
			cr.close_path();
			// TI's grey as a shade of the text colour, so it reads on a dark theme too; a test's p-value is darker.
			ink(if tested { 0.62 } else { 0.3 });
			if let Some(rgb) = s.region_colour(at) {
				fill(rgb);
			}
			let _ = cr.fill();
		}
		stroke(false);
		for &(x, y, w, h, rgb) in &s.scene.rects {
			let ch = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
			cr.rectangle(x.round() + 0.5, y.round() + 0.5, w.round(), h.round());
			cr.set_source_rgb(ch(16), ch(8), ch(0));
			let _ = cr.fill_preserve();
			ink(1.0);
			let _ = cr.stroke();
		}
		for &(cx, cy, r, a0, a1, rgb) in &s.scene.wedges {
			let ch = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
			cr.move_to(cx, cy);
			cr.arc(cx, cy, r, a0, a1);
			cr.close_path();
			cr.set_source_rgb(ch(16), ch(8), ch(0));
			let _ = cr.fill_preserve();
			ink(1.0);
			let _ = cr.stroke();
		}
		// Whiskers and medians go over the boxes.
		stroke(false);
		cr.set_line_width(2.0);
		stroke(true);
		cr.set_line_width(1.0);
		for &(x, y, w, h) in &s.scene.squares {
			cr.rectangle(x, y, w, h);
		}
		let _ = cr.stroke();
		let r = s.scene.radius;
		for &([x0, y0, x1, y1], rgb) in &s.scene.feet {
			let ch = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
			cr.set_source_rgb(ch(16), ch(8), ch(0));
			cr.move_to(x0, y0);
			cr.line_to(x1, y1);
			let _ = cr.stroke();
		}
		bars::dots(cr, &s.scene, &fg);
		ink(1.0);
		let _ = cr.restore();
		if let Some(model::Selected::Region(t)) = &s.selected
			&& let Some(i) = s.scene.shaded.iter().position(|r| r.0 == *t)
			&& let Some(area) = s.scene.areas.get(i)
		{
			cr.set_line_width(2.0);
			for &(x, y) in area {
				cr.line_to(x, y);
			}
			cr.close_path();
			let _ = cr.stroke();
			cr.set_line_width(1.0);
		}
		if let Some((x, bottom)) = s.scene.dotted {
			cr.set_dash(&[1.0, 2.0], 0.0);
			cr.move_to(x.round() + 0.5, 0.0);
			cr.line_to(x.round() + 0.5, bottom);
			let _ = cr.stroke();
			cr.set_dash(&[], 0.0);
		}
		if let Some((x, y, w, h)) = s.scene.rubber {
			cr.rectangle(x.round() + 0.5, y.round() + 0.5, w.round(), h.round());
			let _ = cr.stroke();
		}
		let trace = s.trace.and_then(|i| s.stops.0.get(i)).map(|t| t.mark);
		select::draw(cr, &s.scene, trace, &ink);
		// TI's residual points are two thirds of the data points' size.
		for &(x, y) in &s.scene.small {
			cr.new_sub_path();
			cr.arc(x, y, (r * 0.65).max(1.0), 0.0, std::f64::consts::TAU);
			fill(s.scene.dots.first().map_or(CATEGORY_COLOURS[0], |d| d.2));
			let _ = cr.fill_preserve();
			ink(1.0);
			let _ = cr.stroke();
		}
	}

	/// Open the variable list of an axis: `<none>` once the axis has a variable, then the lists by name. A list the
	/// page cannot plot on that axis yet is shown greyed.
	fn pick(&self, horizontal: bool) {
		if self.state.borrow().page.as_ref().is_some_and(|p| p.split.is_some()) {
			return;
		}
		self.pick_for(Pick::Axis(horizontal));
	}

	/// Opens the list of variables for `pick`.
	fn pick_for(&self, pick: Pick) {
		self.close_popup();
		let horizontal = matches!(pick, Pick::Axis(true) | Pick::Summary(true) | Pick::Split);
		let stored = if pick == Pick::Split {
			self.stored_lists()
		} else {
			Vec::new()
		};
		let (choices, usable, used) = {
			let s = self.state.borrow();
			let x = s.page.as_ref().and_then(|p| p.x.clone());
			let y = s.page.as_ref().and_then(|p| p.y.clone());
			let kind = s.page.as_ref().and_then(DataStats::kind).unwrap_or(PlotKind::Case);
			let current = if horizontal { &x } else { &y };
			let none = matches!(pick, Pick::Axis(_)) && current.is_some() || s.columns.is_empty();
			let mut choices: Vec<String> = none.then(|| model::NONE.to_owned()).into_iter().collect();
			choices.extend(s.columns.iter().map(|c| c.name.clone()));
			let usable: Vec<bool> = choices
				.iter()
				.map(|n| {
					let n = (n != model::NONE).then_some(n.as_str());
					match pick {
						Pick::Axis(_) => {}
						Pick::Caption => return true,
						Pick::Split => {
							return s.page.as_ref().is_some_and(|p| model::split(&stored, p, n).is_some());
						}
						Pick::Summary(_) => {
							let on = [x.as_deref(), y.as_deref()];
							return n.is_some_and(|n| model::summary_plot(&s.columns, on, n, kind).is_some());
						}
					}
					let (x, y) = if horizontal {
						(n, y.as_deref())
					} else {
						(x.as_deref(), n)
					};
					s.columns.is_empty() || model::spec(&s.columns, x, y, kind).is_some()
				})
				.collect();
			let plot = s.page.as_ref().and_then(|p| p.plots.first());
			let used = match pick {
				Pick::Axis(_) => current.clone(),
				Pick::Caption => s.scene.caption.clone(),
				Pick::Split => s.page.as_ref().and_then(|p| p.split.clone()),
				Pick::Summary(_) => plot.and_then(|p| p.summary.clone()),
			};
			let used = used.and_then(|u| choices.iter().position(|c| nspire_doc::sym::same_name(c, &u)));
			(choices, usable, used)
		};
		let list = gtk::ListBox::new();
		for (n, ok) in choices.iter().zip(&usable) {
			let row = gtk::ListBoxRow::new();
			row.set_child(Some(
				&gtk::Label::builder()
					.label(n)
					.xalign(0.0)
					.margin_start(6)
					.margin_end(6)
					.build(),
			));
			row.set_sensitive(*ok);
			list.append(&row);
		}
		let weak = Rc::downgrade(&self.0);
		list.connect_row_activated(move |_, row| {
			if let Some(v) = weak.upgrade().map(DataStatsView) {
				let choice = v.state.borrow().choices.get(row.index() as usize).cloned();
				if let Some(choice) = choice {
					v.choose(&choice);
				}
			}
		});
		// The window can be lower than the names of a long problem.
		let scroll = gtk::ScrolledWindow::builder()
			.child(&list)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.propagate_natural_height(true)
			.max_content_height((self.area.height() - 20).max(120))
			.build();
		list.add_controller(self.find_typed());
		let popover = gtk::Popover::builder().child(&scroll).has_arrow(false).build();
		popover.set_parent(&self.area);
		let open = self.popup.clone();
		popover.connect_closed(move |p| {
			let p = p.clone();
			let open = open.clone();
			glib::idle_add_local_once(move || {
				if open.borrow().as_ref() == Some(&p) {
					open.borrow_mut().take();
				}
				super::take_off(&p);
			});
		});
		{
			let mut s = self.state.borrow_mut();
			s.picking = pick;
			s.choices = choices;
		}
		let b: &gtk::Widget = match pick {
			Pick::Caption => self.caption.upcast_ref(),
			// Names on y alone are split there.
			Pick::Split if self.state.borrow().page.as_ref().is_some_and(|p| p.x.is_none()) => {
				self.y_caption.upcast_ref()
			}
			_ if horizontal => self.x_caption.upcast_ref(),
			_ => self.y_caption.upcast_ref(),
		};
		if let Some(bounds) = b.compute_bounds(&self.area) {
			let r = gdk::Rectangle::new(
				bounds.x() as i32,
				bounds.y() as i32,
				bounds.width().max(1.0) as i32,
				bounds.height().max(1.0) as i32,
			);
			popover.set_pointing_to(Some(&r));
		}
		popover.popup();
		let first = used
			.filter(|&i| usable[i])
			.or_else(|| usable.iter().position(|&ok| ok))
			.and_then(|i| list.row_at_index(i as i32));
		if let Some(first) = first {
			list.select_row(Some(&first));
			first.grab_focus();
		}
		*self.popup.borrow_mut() = Some(popover);
	}

	/// Typed letters go to the first name of the open list that starts with them.
	fn find_typed(&self) -> gtk::EventControllerKey {
		const PAUSE: Duration = Duration::from_secs(2);
		let keys = super::keypad::controller();
		let weak = Rc::downgrade(&self.0);
		let typed = RefCell::new((Instant::now(), String::new()));
		keys.connect_key_pressed(move |keys, key, _, state| {
			let letter = key.to_unicode().filter(|c| c.is_alphanumeric() || "._".contains(*c));
			let list = keys.widget().and_downcast::<gtk::ListBox>();
			let (Some(c), Some(list), Some(v)) = (letter, list, weak.upgrade()) else {
				return glib::Propagation::Proceed;
			};
			if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
				return glib::Propagation::Proceed;
			}
			let mut typed = typed.borrow_mut();
			if typed.0.elapsed() > PAUSE {
				typed.1.clear();
			}
			typed.0 = Instant::now();
			typed.1.extend(c.to_lowercase());
			let row = |start: &str| {
				let s = v.state.borrow();
				let names = (0..)
					.zip(&s.choices)
					.filter(|(_, n)| n.to_lowercase().starts_with(start));
				names
					.filter_map(|(i, _)| list.row_at_index(i))
					.find(|r| r.is_sensitive())
			};
			if let Some(r) = row(&typed.1) {
				list.select_row(Some(&r));
				r.grab_focus();
			}
			glib::Propagation::Stop
		});
		keys
	}

	fn close_popup(&self) {
		let open = self.popup.borrow_mut().take();
		if let Some(p) = open {
			p.popdown();
			if p.parent().is_some() {
				super::take_off(&p);
			}
		}
	}

	/// For tests: whether a variable list is open.
	pub fn picking(&self) -> bool {
		self.popup.borrow().as_ref().is_some_and(|p| p.is_visible())
	}

	/// The row of the open variable list that Enter takes.
	pub fn choice(&self) -> Option<String> {
		let popup = self.popup.borrow().clone()?;
		let view = popup.child().and_downcast::<gtk::ScrolledWindow>()?.child();
		let list = view
			.and_downcast::<gtk::Viewport>()?
			.child()
			.and_downcast::<gtk::ListBox>()?;
		let row = usize::try_from(list.selected_row()?.index()).ok()?;
		self.state.borrow().choices.get(row).cloned()
	}

	/// Take a row of the open variable list: put that list on the axis, or take the variable off with `<none>`.
	pub fn choose(&self, choice: &str) {
		let open = self.popup.borrow().clone();
		if let Some(p) = open {
			p.popdown();
		}
		let pick = self.state.borrow().picking;
		let name = (choice != model::NONE).then(|| choice.to_owned());
		match pick {
			Pick::Axis(horizontal) => self.set_variable(horizontal, name),
			Pick::Split => self.split(name.as_deref()),
			Pick::Summary(_) => self.add_sums(choice),
			Pick::Caption => {
				self.step("Set Caption", vec![DataStatsEdit::Caption(choice.to_owned())]);
			}
		}
	}

	/// The bars of the page become the sums of `list`, as one undo step.
	fn add_sums(&self, list: &str) {
		let edit = {
			let s = self.state.borrow();
			s.page.as_ref().and_then(|p| {
				let kind = p.kind().unwrap_or(PlotKind::Case);
				model::summary_plot(&s.columns, [p.x.as_deref(), p.y.as_deref()], list, kind)
			})
		};
		if let Some(edit) = edit {
			self.step("Add Summary List", vec![edit]);
		}
	}

	/// Put `name` on an axis (or take the variable off) as one undo step, plotted as TI's quick plot does.
	pub fn set_variable(&self, horizontal: bool, name: Option<String>) {
		let spec = {
			let s = self.state.borrow();
			let mut x = s.page.as_ref().and_then(|p| p.x.clone());
			let mut y = s.page.as_ref().and_then(|p| p.y.clone());
			let axis = if horizontal { &mut x } else { &mut y };
			// The Remove of the axis of sums takes the summary list off.
			let page = s.page.as_ref();
			let sums = page.is_some_and(|p| p.lying() == horizontal && model::summary(&s.columns, p).is_some());
			if *axis == name && !sums {
				return;
			}
			*axis = name;
			let kind = s.page.as_ref().and_then(DataStats::kind).unwrap_or(PlotKind::Case);
			model::spec(&s.columns, x.as_deref(), y.as_deref(), kind)
		};
		self.plot(spec);
	}

	fn is_case_plot(&self) -> bool {
		self.state.borrow().page.as_ref().and_then(DataStats::kind) == Some(PlotKind::Case)
	}

	/// A `win.datastats-menu` command: a Plot Type or Plot Properties item.
	pub fn menu(&self, command: &str) {
		if command == "insert-slider" {
			return self.sliders.insert();
		}
		if command == "select-image" {
			return self.select_image();
		}
		if self.state.borrow().curve.is_some() {
			return;
		}
		self.set_zoom(None);
		self.end_image();
		match command {
			"add-x" | "pick-x" => return self.pick(true),
			"add-y" | "pick-y" => return self.pick(false),
			"remove-x" => return self.set_variable(true, None),
			"remove-y" => return self.set_variable(false, None),
			"clear-all" => {
				let spec = model::spec(&self.state.borrow().columns, None, None, PlotKind::Case);
				return self.plot(spec);
			}
			"movable-line" => return self.add_movable_line(),
			"plot-value" => return self.open_entry(false),
			"plot-function" => return self.open_entry(true),
			"bin-equal" => return self.bin_settings(),
			"bin-list" => return self.bin_list(),
			"scale-0" => return self.set_scale(HistogramScale::Frequency),
			"scale-1" => return self.set_scale(HistogramScale::Percent),
			"scale-2" => return self.set_scale(HistogramScale::Density),
			"split" => return self.pick_for(Pick::Split),
			"pick-x-summary" | "pick-y-summary" if self.is_case_plot() => {
				return self.ask_summary(command == "pick-x-summary");
			}
			"add-x-summary" | "pick-x-summary" => return self.pick_for(Pick::Summary(true)),
			"add-y-summary" | "pick-y-summary" => return self.pick_for(Pick::Summary(false)),
			"sums-of-x" => return self.ask_summary(true),
			"sums-of-y" => return self.ask_summary(false),
			"unsplit" => return self.split(None),
			"set-caption" => return self.pick_for(Pick::Caption),
			"force-x" => return self.force(true),
			"force-y" => return self.force(false),
			"sort-list" => return self.sort(Sort::List),
			"sort-value" => return self.sort(Sort::Value),
			"sort-alpha" => return self.sort(Sort::Alpha),
			"whiskers" => return self.whiskers(),
			"normal-pdf" => return self.normal_pdf(),
			"graph-trace" => return self.start_trace(),
			"select-all" => return self.select_all(),
			"settings" => {
				if let Some(tab) = self.tab.upgrade() {
					super::docsettings::show_stats(&tab);
				}
				return;
			}
			"insert-text" => return self.insert_text(),
			"shade" => return self.start_shade(),
			"hide-text" => return self.hide_text(),
			"all-labels" => return self.all_labels(),
			"remove" | "remove-selected" => return self.remove(),
			"lock-intercept" => return self.lock(),
			"residual-squares" => return self.residual_squares(),
			"residual-plot" => return self.residual_plot(),
			"window-settings" | "zoom-data" | "zoom-in" | "zoom-out" => return self.zoom(command),
			// Plot Properties ▸ Connect Data Points sets what XY Line Plot sets (LineBetweenPoints).
			"connect-points" => {
				let kind = self.state.borrow().page.as_ref().and_then(DataStats::kind);
				return match kind {
					Some(PlotKind::Scatter) => self.menu("xy-line"),
					Some(PlotKind::XyLine) => self.menu("scatter"),
					_ => {}
				};
			}
			_ => {}
		}
		let fit = command
			.strip_prefix("regression-")
			.and_then(|n| n.parse::<usize>().ok())
			.and_then(|i| Regression::ALL.get(i));
		if let Some(&fit) = fit {
			return self.show_fit(fit);
		}
		let Some(kind) = plot_type(command) else {
			return;
		};
		// A plot of sums keeps its summary list while the new plot can show it.
		let sums = {
			let s = self.state.borrow();
			s.page
				.as_ref()
				.and_then(|p| {
					let list = &model::summary(&s.columns, p)?.name;
					model::summary_plot(&s.columns, [p.x.as_deref(), p.y.as_deref()], list, kind)
				})
				.filter(|e| matches!(e, DataStatsEdit::Summary { plot, .. } if plot.kind == kind))
		};
		if let Some(edit) = sums {
			self.step("Plot Type", vec![edit]);
			return;
		}
		let spec = self.spec_of(kind);
		// A dot chart and a bar chart keep the split of the other.
		let by = self.state.borrow().page.as_ref().and_then(|p| p.split.clone());
		if let (Some(spec), Some(by), PlotKind::DotChart | PlotKind::BarChart) = (&spec, &by, kind) {
			let mut edits = vec![DataStatsEdit::Plot(spec.clone())];
			edits.extend(self.split_edit(Some(by)));
			let label = if kind == PlotKind::BarChart {
				"Bar Chart"
			} else {
				"Dot Chart"
			};
			self.step(label, edits);
			return;
		}
		self.plot(spec);
	}

	/// Analyze ▸ Add Movable Line, as one undo step. The line is also stored as the function `m1` (the first free
	/// `mN`), as TI does; on a plot of one list it stands at a value, and `m1` is that number.
	fn add_movable_line(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let (kind, on_y) = {
			let s = self.state.borrow();
			(s.page.as_ref().and_then(|p| p.kind()), s.scene.on_y)
		};
		let vertical = !kind.is_some_and(PlotKind::two_lists);
		let [m, b] = match self.window() {
			[_, Some(yr)] if on_y => [f64::midpoint(yr[0], yr[1]), 0.0],
			[Some(xr), _] if vertical => [f64::midpoint(xr[0], xr[1]), 0.0],
			[Some(xr), Some(yr)] => model::movable_line(xr, yr),
			_ => return,
		};
		let taken = tab
			.doc
			.borrow()
			.problem(self.pane.problem)
			.map(|p| p.variables())
			.unwrap_or_default();
		// Each Add makes another line under the first free name (run 5: m3, then m4).
		let Some(name) = (1..1000)
			.map(|i| format!("m{i}"))
			.find(|n| !taken.iter().any(|v| nspire_doc::sym::same_name(&v.name, n)))
		else {
			return;
		};
		let line = Movable {
			name: name.clone(),
			m,
			b,
			vertical,
			on_y,
			digits: stats_settings(&tab.doc.borrow()).digits,
			..Movable::default()
		};
		let edits = line_edits(self.pane, line);
		if tab.transaction("Add Movable Line", edits, Some(self.pane), false) {
			self.select(Some(model::Selected::Line(name)));
			self.reload();
		}
	}

	/// The selected line or fit; the menu follows it.
	fn select(&self, selected: Option<model::Selected>) {
		self.state.borrow_mut().selected = selected;
		self.relayout();
		if let Some(tab) = self.tab.upgrade()
			&& let Some(w) = tab.window()
		{
			w.document_changed(&tab);
		}
	}

	/// The movable line Lock Intercept at Zero acts on: the selected one, else the newest.
	fn lock_target(&self) -> Option<Movable> {
		let s = self.state.borrow();
		let lines = &s.page.as_ref()?.plots.first()?.movables;
		match &s.selected {
			Some(model::Selected::Line(n)) => lines.iter().find(|l| nspire_doc::sym::same_name(&l.name, n)),
			_ => lines.last(),
		}
		.filter(|l| !l.vertical)
		.cloned()
	}

	/// Analyze ▸ Lock Intercept at Zero, or Unlock Movable Line Intercept (TI's string 38): the intercept goes to 0
	/// and stays there; the slope stays (run 5).
	fn lock(&self) {
		let (Some(tab), Some(line)) = (self.tab.upgrade(), self.lock_target()) else {
			return;
		};
		let label = if line.locked {
			"Unlock Movable Line Intercept"
		} else {
			"Lock Intercept at Zero"
		};
		let line = self.with_sum(Movable {
			locked: !line.locked,
			b: 0.0,
			..line
		});
		let name = line.name.clone();
		if tab.transaction(label, line_edits(self.pane, line), Some(self.pane), false) {
			self.select(Some(model::Selected::Line(name)));
			self.reload();
		}
	}

	/// `line` with its sum of squares worked out for the page's lists, while it shows residual squares.
	fn with_sum(&self, line: Movable) -> Movable {
		let s = self.state.borrow();
		let lists = s.page.as_ref().and_then(|p| p.x.as_deref().zip(p.y.as_deref()));
		let squares = line
			.squares
			.and(lists)
			.map(|(x, y)| model::line_squares(&s.columns, x, y, line.m, line.b));
		Movable { squares, ..line }
	}

	/// Analyze ▸ Residuals ▸ Show Residual Squares or Hide Residual Squares on the selected movable line (run 6) or
	/// fit, as one undo step.
	fn residual_squares(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let pane = self.pane;
		let (selected, shown, edits) = {
			let s = self.state.borrow();
			let (Some(selected), Some(page)) = (s.selected.clone(), s.page.as_ref()) else {
				return;
			};
			let Some(plot) = page.plots.first() else {
				return;
			};
			match &selected {
				model::Selected::Line(name) => {
					let Some(line) = plot
						.movables
						.iter()
						.find(|l| nspire_doc::sym::same_name(&l.name, name))
						.cloned()
					else {
						return;
					};
					let shown = line.squares.is_some();
					let line = self.with_sum(Movable {
						squares: (!shown).then_some(0.0),
						..line
					});
					(selected, shown, line_edits(pane, line))
				}
				&model::Selected::Fit(fit) => {
					let shown = plot.fit_squares.contains(&fit);
					let computed = s.fits.iter().find(|f| f.fit == fit);
					let sum = match (shown, page.x.as_deref().zip(page.y.as_deref()), computed) {
						(true, ..) => None,
						(false, Some((x, y)), Some(f)) => Some(model::fit_squares(&s.columns, x, y, f)),
						_ => return,
					};
					let edit = DataStatsEdit::FitSquares { fit, sum };
					(selected, shown, vec![Edit::DataStats { pane, edit }])
				}
				model::Selected::Plotted(_)
				| model::Selected::NormalPdf
				| model::Selected::Text(_)
				| model::Selected::Region(_) => return,
			}
		};
		let label = if shown {
			"Hide Residual Squares"
		} else {
			"Show Residual Squares"
		};
		if tab.transaction(label, edits, Some(pane), false) {
			self.select(Some(selected));
			self.reload();
		}
	}

	/// Whose residuals Show Residual Plot shows: the selected line, fit or function.
	fn residual_target(&self) -> Option<ResidualTarget> {
		let s = self.state.borrow();
		let plot = s.page.as_ref()?.plots.first()?;
		s.page.as_ref()?.kind().filter(|k| k.two_lists())?;
		match s.selected.as_ref()? {
			model::Selected::Line(n) => Some(ResidualTarget::Line(n.clone())),
			model::Selected::Fit(f) => Some(ResidualTarget::Fit(*f)),
			model::Selected::Plotted(n) => plot
				.plotted
				.iter()
				.any(|p| p.function && nspire_doc::sym::same_name(&p.name, n))
				.then(|| ResidualTarget::Function(n.clone())),
			model::Selected::NormalPdf | model::Selected::Text(_) | model::Selected::Region(_) => None,
		}
	}

	/// Analyze ▸ Residuals ▸ Show Residual Plot of the selected line, fit or function, or Hide Residual Plot, as one
	/// undo step.
	fn residual_plot(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let shown = self
			.state
			.borrow()
			.page
			.as_ref()
			.and_then(|p| p.plots.first())
			.is_some_and(|p| p.residual.is_some());
		let plot = if shown {
			None
		} else {
			let Some(target) = self.residual_target() else {
				return;
			};
			let s = self.state.borrow();
			let Some(page) = s.page.as_ref() else {
				return;
			};
			let points = model::residuals(&s.columns, page, &s.fits, &s.overlays, &target);
			let Some((lo, hi)) = model::data_range(points.iter().map(|p| p.1)) else {
				return;
			};
			Some((target, [lo, hi]))
		};
		let label = if shown {
			"Hide Residual Plot"
		} else {
			"Show Residual Plot"
		};
		let edits = vec![Edit::DataStats {
			pane: self.pane,
			edit: DataStatsEdit::ResidualPlot(plot),
		}];
		if tab.transaction(label, edits, Some(self.pane), false) {
			self.reload();
		}
	}

	/// Analyze ▸ Remove Movable Line (also deletes its function, run 5) or Hide of the fit, on the selection.
	fn remove(&self) {
		let (Some(tab), Some(selected)) = (self.tab.upgrade(), self.state.borrow().selected.clone()) else {
			return;
		};
		let pane = self.pane;
		let (label, edits) = match selected {
			model::Selected::Line(name) => (
				"Remove Movable Line".to_owned(),
				vec![
					Edit::DataStats {
						pane,
						edit: DataStatsEdit::RemoveMovableLine(name.clone()),
					},
					Edit::DeleteVariable {
						problem: pane.problem,
						name,
					},
				],
			),
			model::Selected::Fit(fit) => (
				format!("Hide {}", fit.name()),
				vec![Edit::DataStats {
					pane,
					edit: DataStatsEdit::HideRegression(fit),
				}],
			),
			model::Selected::NormalPdf => return self.normal_pdf(),
			model::Selected::Region(target) => (
				"Remove Shaded Region".to_owned(),
				vec![Edit::DataStats {
					pane,
					edit: DataStatsEdit::Shade(target, None),
				}],
			),
			model::Selected::Text(id) => (
				"Remove Text".to_owned(),
				vec![Edit::DataStats {
					pane,
					edit: DataStatsEdit::Text(id, None),
				}],
			),
			// Run 6: the variable stays.
			model::Selected::Plotted(name) => {
				let function = self
					.state
					.borrow()
					.page
					.as_ref()
					.and_then(|p| p.plots.first())
					.and_then(|p| p.plotted.iter().find(|q| nspire_doc::sym::same_name(&q.name, &name)))
					.is_some_and(|p| p.function);
				let label = if function {
					"Remove Plotted Function"
				} else {
					"Remove Plotted Value"
				};
				(
					label.to_owned(),
					vec![Edit::DataStats {
						pane,
						edit: DataStatsEdit::RemovePlotted(name),
					}],
				)
			}
		};
		if tab.transaction(&label, edits, Some(pane), false) {
			self.select(None);
			self.reload();
		}
	}

	/// A press on the plot: takes the movable line under it, if any (true), and selects it.
	fn begin_drag(&self, x: f64, y: f64) -> bool {
		if self.state.borrow().zoom.is_some() {
			self.state.borrow_mut().rubber = Some([(x, y); 2]);
			return true;
		}
		if self.press_picture(x, y) || self.press_shade(x, y) || self.press_text(x, y) {
			return true;
		}
		self.area.grab_focus();
		let taken = {
			let s = self.state.borrow();
			let lines = s
				.page
				.as_ref()
				.and_then(|p| p.plots.first())
				.map(|p| p.movables.clone());
			let lines = lines.unwrap_or_default();
			model::grip(&s.scene, &lines, x, y).and_then(|(i, grip)| {
				let from = model::world(&s.scene, x, y)?;
				let line = lines.get(i)?.clone();
				Some(Drag {
					index: i,
					now: [line.m, line.b],
					line,
					grip,
					from,
				})
			})
		};
		let Some(drag) = taken else {
			let point = self.begin_point(x, y);
			if point {
				return true;
			}
			// A point over a curve or a region is the one that is meant.
			let on = |s: &State| s.scene.dots.iter().any(|d| (d.0 - x).hypot(d.1 - y) <= s.scene.radius);
			let over_dot = on(&self.state.borrow());
			let curve = {
				let s = self.state.borrow();
				let curve = model::curve_at(&s.scene, &s.fits, &s.overlays, x, y);
				curve.filter(|_| !over_dot)
			};
			if curve.is_some() {
				self.select(curve);
				return true;
			}
			if !over_dot && self.press_region(x, y) {
				return true;
			}
			if self.state.borrow().selected.is_some() {
				self.select(None);
			}
			self.pick_cases(x, y);
			return false;
		};
		let name = drag.line.name.clone();
		self.state.borrow_mut().drag = Some(drag);
		self.select(Some(model::Selected::Line(name)));
		true
	}

	/// A press on a point of a scatter or X-Y line plot takes it (true), when both its lists are lists of values
	/// (not a formula's or an expression's).
	fn begin_point(&self, x: f64, y: f64) -> bool {
		let Some(tab) = self.tab.upgrade() else {
			return false;
		};
		let taken = {
			let s = self.state.borrow();
			s.page.as_ref().and_then(|p| {
				matches!(p.kind(), Some(PlotKind::Scatter | PlotKind::XyLine)).then_some(())?;
				let names = [p.x.as_deref()?, p.y.as_deref()?];
				let [xs, ys] = names.map(|n| s.columns.iter().find(|c| nspire_doc::sym::same_name(&c.name, n)));
				let (xs, ys) = (xs?, ys?);
				let row = model::point_at(&s.scene, xs, ys, x, y)?;
				names.iter().all(|n| self.home(&tab, n, row).is_some()).then_some(())?;
				let dot = xs
					.items
					.iter()
					.zip(&ys.items)
					.take(row)
					.filter(|p| matches!(p, (model::Item::Num(_), model::Item::Num(_))))
					.count();
				let centre = s.scene.dots.get(dot).map(|d| (d.0, d.1))?;
				Some(PointDrag {
					row,
					dot,
					centre,
					from: (x, y),
					at: None,
				})
			})
		};
		let found = taken.is_some();
		self.state.borrow_mut().point = taken;
		found
	}

	/// Plot Properties ▸ Show All Labels or Hide All Labels on a bar or pie chart, as one undo step.
	fn all_labels(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let on = self
			.state
			.borrow()
			.page
			.as_ref()
			.and_then(|p| p.plots.first())
			.is_some_and(|p| p.all_labels);
		let edit = Edit::DataStats {
			pane: self.pane,
			edit: DataStatsEdit::AllLabels(!on),
		};
		if tab.apply_from(edit, Some(self.pane)) {
			self.reload();
		}
	}

	/// For tests: the texts placed by an anchor (labels of lines, fits, slices and counts).
	pub fn anchored(&self) -> Vec<String> {
		self.state.borrow().scene.anchored.iter().map(|a| a.0.clone()).collect()
	}

	/// For tests: the labels that read bottom to top over the plot.
	pub fn turned(&self) -> Vec<String> {
		self.state.borrow().scene.turned.iter().map(|t| t.0.clone()).collect()
	}

	/// Where a drag writes item `row` of list `name`; `None` for a value that a formula computes, which stays.
	fn home(&self, tab: &DocTab, name: &str, row: usize) -> Option<Home> {
		let doc = tab.doc.borrow();
		let problem = doc.problem(self.pane.problem).ok()?;
		let var = problem.variable(name)?;
		nspire_doc::apps::list_items(&var.value).filter(|_| !var.is_locked())?;
		let mut home = Home::List;
		for pane in problem.pages().flat_map(|p| p.panes().collect::<Vec<_>>()) {
			let Ok(App::Lists(sheet)) = pane.app() else {
				continue;
			};
			let bound = |c: &apps::Column| c.name.as_deref().is_some_and(|n| nspire_doc::sym::same_name(n, name));
			for (i, column) in sheet.columns.iter().enumerate().filter(|c| bound(c.1)) {
				if column.formula.is_some() || column.cell(row as u32 + 1).is_some_and(computed) {
					return None;
				}
				// The list written whole would replace the formulas of its other cells.
				if column.cells.iter().any(computed) {
					home = Home::Cell(pane.id(), i);
				}
			}
		}
		Some(home)
	}

	/// The drag of a point ends: its lists take the values under the pointer, as one undo step; the cells of
	/// columns bound to them follow.
	fn end_point(&self, p: PointDrag) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let edits = {
			let s = self.state.borrow();
			let doc = tab.doc.borrow();
			let problem = doc.problem(self.pane.problem).ok();
			(|| {
				let [lo, hi, vlo, vhi, left, right, bottom] = s.scene.frame?;
				let at = p.at?;
				let (wx, wy) = model::world(&s.scene, at.0, at.1)?;
				let page = s.page.as_ref()?;
				let mut edits = Vec::new();
				// A coordinate the drag did not move keeps its digits.
				let moved = [(at.0 - p.centre.0).abs() >= 0.5, (at.1 - p.centre.1).abs() >= 0.5];
				for (name, v, per_pixel, moved) in [
					(page.x.as_deref()?, wx, (hi - lo) / (right - left), moved[0]),
					(page.y.as_deref()?, wy, (vhi - vlo) / bottom, moved[1]),
				] {
					if !moved {
						continue;
					}
					let var = problem.as_ref()?.variable(name)?;
					let mut items = nspire_doc::apps::list_items(&var.value)?;
					let new = model::dragged_value(v, per_pixel);
					let item = items.get_mut(p.row)?;
					if item.trim() != new {
						*item = new.clone();
						edits.push(match self.home(&tab, name, p.row)? {
							Home::List => Edit::SetVariable {
								problem: self.pane.problem,
								variable: Variable {
									value: format!("{{{}}}", items.join(",")),
									..var
								},
							},
							Home::Cell(pane, column) => Edit::Lists {
								pane,
								edit: ListsEdit::SetCell {
									column,
									cell: apps::Cell {
										row: p.row as u32 + 1,
										formula: format!("={new}"),
										data: new,
									},
								},
							},
						});
					}
				}
				Some(edits)
			})()
			.unwrap_or_default()
		};
		// TI's undo label for a point drag is not observed.
		if !edits.is_empty() {
			tab.transaction("Move Point", edits, Some(self.pane), false);
		}
		self.reload();
	}

	/// The pointer of a drag is at `(x, y)`: the line or point follows it.
	fn update_drag(&self, x: f64, y: f64) {
		if self.drag_picture(x, y) || self.drag_text(x, y) {
			return;
		}
		if self.state.borrow().shading.is_some() {
			return self.move_shade(x);
		}
		{
			let mut s = self.state.borrow_mut();
			if let Some(r) = s.rubber.as_mut() {
				r[1] = (x, y);
				drop(s);
				return self.relayout();
			}
			// The point keeps its offset from the pointer; a press without a move leaves it.
			if let Some(p) = s.point.as_mut() {
				if (x, y) != p.from {
					p.at = Some((p.centre.0 + x - p.from.0, p.centre.1 + y - p.from.1));
				}
				drop(s);
				return self.relayout();
			}
			let (Some(to), Some(window)) = (model::world(&s.scene, x, y), s.scene.frame) else {
				return;
			};
			let Some(d) = s.drag.as_mut() else {
				return;
			};
			let window = [window[0], window[1], window[2], window[3]];
			if let Some(now) = model::dragged(&d.line, d.grip, d.from, to, window) {
				d.now = now;
			}
		}
		self.relayout();
	}

	/// The drag ends: the line and its function, or the point's lists, change as one undo step.
	fn end_drag(&self) {
		if self.drop_picture() || self.drop_text() || self.drop_edge() {
			return;
		}
		let rubber = self.state.borrow_mut().rubber.take();
		if let Some([from, to]) = rubber {
			return self.zoom_at(from, to);
		}
		let point = self.state.borrow_mut().point.take();
		if let Some(p) = point {
			if p.at.is_none() {
				self.pick_cases(p.from.0, p.from.1);
			}
			return self.end_point(p);
		}
		let Some(d) = self.state.borrow_mut().drag.take() else {
			return;
		};
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if d.now != [d.line.m, d.line.b] {
			let line = self.with_sum(Movable {
				m: d.now[0],
				b: d.now[1],
				..d.line
			});
			tab.transaction("Move Movable Line", line_edits(self.pane, line), Some(self.pane), false);
		}
		self.reload();
	}

	/// Plot Properties ▸ Histogram Properties ▸ Bin Settings ▸ Equal Bin Width: TI's dialog (strings 154 to 159) sets
	/// the width and alignment of the bins; the first edge and the window follow, as one undo step.
	fn bin_settings(&self) {
		let Some(parent) = self.dialog_parent() else {
			return;
		};
		let found = {
			let s = self.state.borrow();
			s.page.as_ref().and_then(|p| {
				p.kind().filter(|k| *k == PlotKind::Histogram)?;
				let plot = p.plots.first()?;
				let values = model::values(&s.columns, p.binned()?);
				Some((plot.bins?, plot.scale, plot.normal_pdf.is_some(), values, p.lying()))
			})
		};
		let Some(([width, _, alignment], scale, curved, values, lying)) = found else {
			return;
		};
		let rows = vec![
			Field::Text("Width:", super::graphs::field_number(width)),
			Field::Text("Alignment:", super::graphs::field_number(alignment)),
		];
		let view = self.clone();
		ask(&parent, "Equal Bin Width Settings", rows, move |v| {
			let number = |i: usize| v.get(i).and_then(|t| model::number(t)).filter(|v| v.is_finite());
			// More bins than the page draws reads as a width too small.
			let small = "Width must be a number greater than zero";
			let w = number(0).filter(|w| *w > 0.0).ok_or(small)?;
			let a = number(1).ok_or("Alignment must be a numeric value")?;
			let bins = model::equal_bins(&values, w, a).ok_or(small)?;
			let mut bars = model::histogram::equal(&values, bins);
			let state = view.state.borrow();
			if let Some(page) = &state.page {
				bars = model::histogram::sums(bars, &state.columns, page);
			}
			drop(state);
			let (along, counts) = model::histogram::window(&bars, scale).ok_or(small)?;
			let (x_range, y_range) = if lying { (counts, along) } else { (along, counts) };
			let mut edits = vec![DataStatsEdit::Bins { bins, x_range, y_range }];
			if curved {
				let pdf = model::histogram::normal(&values, w, scale).map(|(pdf, _)| pdf);
				edits.push(DataStatsEdit::NormalPdf(pdf));
			}
			view.step("Bin Settings", edits);
			Ok(())
		});
	}

	/// The window a settings dialog belongs to; none on a document that cannot change.
	fn dialog_parent(&self) -> Option<gtk::Window> {
		let tab = self.tab.upgrade()?;
		Some(tab.window()?.win.clone().upcast())
	}

	/// Applies `edits` to this page as one undo step and shows the result.
	fn step(&self, label: &str, edits: Vec<DataStatsEdit>) -> bool {
		let Some(tab) = self.tab.upgrade() else {
			return false;
		};
		let edits = edits
			.into_iter()
			.map(|edit| Edit::DataStats { pane: self.pane, edit })
			.collect();
		let done = tab.transaction(label, edits, Some(self.pane), false);
		if done {
			self.reload();
		}
		done
	}

	/// Analyze ▸ Plot Value or Plot Function: TI's entry in the axis band, `v1 :=` or `f1(x) :=` for the first free
	/// name.
	fn open_entry(&self, function: bool) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let Some(name) = free_name(&tab, self.pane.problem, None, function) else {
			return;
		};
		let prompt = if function {
			format!("{name}(x) :=")
		} else {
			format!("{name} :=")
		};
		self.entry_prompt.set_label(&prompt);
		self.entry.set_text("");
		self.entry_row.set_visible(true);
		self.state.borrow_mut().entering = Some((name, function));
		self.relayout();
		self.entry.grab_focus();
	}

	/// For tests: the prompt of the open entry of Plot Value or Plot Function.
	pub fn entry_prompt(&self) -> Option<String> {
		self.entry_row.is_visible().then(|| self.entry_prompt.label().into())
	}

	fn close_entry(&self) {
		self.state.borrow_mut().entering = None;
		self.entry_row.set_visible(false);
	}

	/// Enter in the entry: the value or function goes on the page and into the problem as one undo step (run 6). A
	/// value is worked out on the problem's engine first.
	fn commit_entry(&self) {
		let Some((name, function)) = self.state.borrow().entering.clone() else {
			return;
		};
		let text = self.entry.text().trim().to_owned();
		self.close_entry();
		self.area.grab_focus();
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if text.is_empty() {
			return;
		}
		let app = tab.app_number(self.pane);
		let settings = stats_settings(&tab.doc.borrow());
		let cas = tab.cas(self.pane.problem);
		let weak = tab.downgrade();
		let view = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let entered = text.clone();
			let out = if function {
				model::function_body(&text).map(|body| {
					let mut v = Variable::new(&name, VarKind::Function, &body);
					v.params = Some("x".into());
					(body, v)
				})
			} else {
				let worked = cas
					.call(move |c| model::value_of(c, &entered, &settings))
					.await
					.unwrap_or_else(|| Err("Evaluation Error".into()));
				worked.map(|(value, shown)| {
					let def = nspire_cas::Definition::Value(value);
					(shown, crate::model::doc::variable_of(&name, &def, None))
				})
			};
			let Some(tab) = weak.upgrade() else {
				return;
			};
			let (shown, variable) = match out {
				Ok(r) => r,
				Err(mut msg) => {
					let view = view.upgrade().map(DataStatsView);
					if let Some(v) = view.filter(|v| v.state.borrow().entering.is_none()) {
						// The entry stays for a correction.
						v.open_entry(function);
						v.entry.set_text(&text);
						v.entry.set_position(-1);
					} else {
						// Another one is being typed there, or the page is gone.
						msg = format!("{text}: {msg}");
					}
					if let Some(w) = tab.window() {
						super::dialogs::show_error(w.win.upcast_ref(), msg);
					}
					return;
				}
			};
			// Meanwhile pages can have moved, and another entry can have taken the name.
			let Some(pane) = app.and_then(|a| tab.pane_of(a)) else {
				return;
			};
			let Some(name) = free_name(&tab, pane.problem, Some(variable.name.clone()), function) else {
				return;
			};
			let variable = Variable { name, ..variable };
			let element = model::plotted(&variable.name, &text, &shown, function);
			let name = variable.name.clone();
			let edits = vec![
				Edit::DataStats {
					pane,
					edit: DataStatsEdit::Plotted(element),
				},
				Edit::SetVariable {
					problem: pane.problem,
					variable,
				},
			];
			let label = if function { "Plot Function" } else { "Plot Value" };
			if tab.transaction(label, edits, Some(pane), false)
				&& let Some(v) = view.upgrade().map(DataStatsView)
			{
				v.select(Some(model::Selected::Plotted(name)));
				v.reload();
			}
		});
	}

	/// Analyze ▸ Regression ▸ Show …: TI's statistics command runs on the problem's engine, then the fit and the
	/// `stat.` variables it stored go into the document as one undo step. Fits add up; Hide takes one off.
	fn show_fit(&self, fit: Regression) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let Some((shown, x, y)) = self.state.borrow().page.as_ref().and_then(|p| {
			p.kind().filter(|k| k.two_lists())?;
			let shown = p.plots.first().is_some_and(|q| q.regressions.contains(&fit));
			Some((shown, p.x.clone()?, p.y.clone()?))
		}) else {
			return;
		};
		let pane = self.pane;
		if shown {
			let edit = DataStatsEdit::HideRegression(fit);
			if tab.transaction(
				&format!("Hide {}", fit.name()),
				vec![Edit::DataStats { pane, edit }],
				Some(pane),
				false,
			) {
				self.reload();
			}
			return;
		}
		let settings = stats_settings(&tab.doc.borrow());
		let cas = tab.cas(pane.problem);
		let weak = tab.downgrade();
		let view = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let (lx, ly) = (x.clone(), y.clone());
			let out = cas.call(move |c| model::run_fit(c, fit, &lx, &ly, &settings)).await;
			let (Some(tab), Some(out)) = (weak.upgrade(), out) else {
				return;
			};
			let (f, before, after) = match out {
				Ok(r) => r,
				Err(msg) => {
					if let Some(w) = tab.window() {
						super::dialogs::show_error(w.win.upcast_ref(), msg);
					}
					return;
				}
			};
			// The page may have changed while the engine ran: the fit belongs to these lists only.
			let same = match tab.doc.borrow().pane(pane).and_then(|p| p.app()) {
				Ok(App::DataStats(d)) => {
					d.kind().is_some_and(PlotKind::two_lists)
						&& d.x.as_deref() == Some(&x)
						&& d.y.as_deref() == Some(&y)
				}
				_ => false,
			};
			// A result the document does not take leaves the engine as the document is.
			let undo = |before: model::StatVars| async move {
				let _ = cas.call(move |c| model::restore_stats(c, &before, &settings)).await;
			};
			if !same {
				return undo(before).await;
			}
			let vars = tab
				.doc
				.borrow()
				.problem(pane.problem)
				.map(|p| p.variables())
				.unwrap_or_default();
			let mut edits = vec![Edit::DataStats {
				pane,
				edit: DataStatsEdit::Regression {
					fit,
					x,
					y,
					equation: f.equation,
					r2: f.r2,
				},
			}];
			let named = |v: &model::StatVars| {
				v.iter()
					.map(|(n, d)| (n.clone(), d.clone(), None, false))
					.collect::<Vec<_>>()
			};
			edits.extend(crate::model::doc::variable_edits(
				pane.problem,
				&vars,
				&named(&before),
				&named(&after),
			));
			if !tab.transaction(&format!("Show {}", fit.name()), edits, Some(pane), false) {
				return undo(before).await;
			}
			if let Some(v) = view.upgrade().map(DataStatsView) {
				v.reload();
				v.select(Some(model::Selected::Fit(fit)));
			}
		});
	}

	/// The page's lists drawn as `kind`, if they can be.
	fn spec_of(&self, kind: PlotKind) -> Option<PlotSpec> {
		let s = self.state.borrow();
		let page = s.page.as_ref()?;
		model::spec(&s.columns, page.x.as_deref(), page.y.as_deref(), kind).filter(|p| p.kind == kind)
	}

	/// Write a plot as one undo step.
	fn plot(&self, spec: Option<PlotSpec>) {
		let (Some(tab), Some(spec)) = (self.tab.upgrade(), spec) else {
			return;
		};
		let edit = Edit::DataStats {
			pane: self.pane,
			edit: DataStatsEdit::Plot(spec),
		};
		if tab.apply_from(edit, Some(self.pane)) {
			self.reload();
		}
	}

	/// Give the keyboard to the page.
	pub fn focus(&self) {
		self.area.grab_focus();
	}

	/// For tests: the dots drawn, in pixels, with their fill.
	pub fn dots(&self) -> Vec<(f64, f64, u32)> {
		self.state.borrow().scene.dots.clone()
	}

	/// For tests: how many bars are drawn.
	pub fn bars(&self) -> usize {
		self.state.borrow().scene.rects.len()
	}

	/// For tests: the point at `t` (0 to 1) along the visible part of movable line `name`, in the drawing's pixels.
	pub fn line_point(&self, name: &str, t: f64) -> Option<(f64, f64)> {
		let s = self.state.borrow();
		let line = s
			.page
			.as_ref()?
			.plots
			.first()?
			.movables
			.iter()
			.find(|l| l.name == name)?;
		let [x0, y0, x1, y1] = model::segment(&s.scene, line)?;
		Some((x0 + t * (x1 - x0), y0 + t * (y1 - y0)))
	}

	/// For tests: the label of the newest fit drawn.
	pub fn fit_label(&self) -> Option<String> {
		let s = self.state.borrow();
		s.scene
			.anchored
			.iter()
			.map(|a| a.0.clone())
			.find(|t| t.starts_with("y = "))
	}

	/// For tests: the shaded regions drawn and the texts placed on the page.
	pub fn curve_drawn(&self) -> (usize, Vec<String>) {
		let s = self.state.borrow();
		let texts = s.scene.anchored.iter().map(|a| a.0.clone()).collect();
		(s.scene.areas.len(), texts)
	}

	/// For tests: the labels of plotted values and functions drawn (`v1:=3.`).
	pub fn plotted_labels(&self) -> Vec<String> {
		let s = self.state.borrow();
		s.scene
			.anchored
			.iter()
			.map(|a| a.0.clone())
			.filter(|t| t.contains(":="))
			.collect()
	}

	/// For tests: the labels drawn in the colour of their line, and that colour.
	pub fn coloured_labels(&self) -> Vec<(String, String)> {
		let labels = self.labels.borrow();
		let own = labels
			.iter()
			.filter_map(|l| Some((l.text().into(), l.attributes()?.to_str().into())));
		own.collect()
	}

	/// For tests: the thick lines drawn (the selected line, fit, plotted value or function).
	pub fn thick_lines(&self) -> usize {
		self.state.borrow().scene.fits.len()
	}

	/// For tests: the residual squares drawn and the label line with their sum.
	pub fn residual_squares_drawn(&self) -> (usize, Option<String>) {
		let s = self.state.borrow();
		let sum = s
			.scene
			.anchored
			.iter()
			.find_map(|a| a.0.lines().find(|l| l.starts_with("Sum of squares")).map(str::to_owned));
		(s.scene.squares.len(), sum)
	}

	/// For tests: the points of the residual plot, in pixels.
	pub fn residual_points(&self) -> Vec<(f64, f64)> {
		self.state.borrow().scene.small.clone()
	}

	/// For tests: the number of boxes and bars drawn.
	pub fn rects(&self) -> usize {
		self.state.borrow().scene.rects.len()
	}

	/// For tests: the number of pie slices drawn.
	pub fn wedges(&self) -> usize {
		self.state.borrow().scene.wedges.len()
	}

	/// For tests: the captions of the horizontal and vertical axes.
	pub fn captions(&self) -> (String, String) {
		(
			self.x_caption.label().unwrap_or_default().into(),
			self.y_caption.label().unwrap_or_default().into(),
		)
	}

	/// For tests: the rows of the open variable list.
	pub fn choices(&self) -> Vec<String> {
		self.state.borrow().choices.clone()
	}

	/// For tests: `Caption: NAME` when shown.
	pub fn caption_text(&self) -> Option<String> {
		self.caption.is_visible().then(|| self.caption.label().into())
	}
}
