//! The Data & Statistics page: the problem's lists plotted with cairo. A click on the caption of an axis lists the
//! variables; choosing one plots it (quick plot). Without variables the page shows the case plot, one dot per case
//! at a fixed random place, labelled with its value in the caption list.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use nspire_doc::apps::{App, DataStats, DataStatsEdit, NewApp, PlotKind, PlotSpec, line_text};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Edit, Layout, PaneId};

use super::editor::{DocTab, WeakTab};
use crate::model::datastats::{self as model, Column, Scene};

/// Lists & Spreadsheet's Quick Graph: the current page, holding one application, gets a Data & Statistics pane
/// on its right that plots `x` (and `y`) as TI's quick plot does: a dot plot of one numeric list, a scatter plot of
/// two, a dot plot split by a string list on `y`. One undo step. `false` when the page has more than one
/// application, the document is read-only, or the lists cannot be plotted.
pub fn quick_graph(tab: &DocTab, x: &str, y: Option<&str>) -> bool {
	let page = tab.page();
	if tab.is_read_only() || tab.pane_count() != 1 {
		return false;
	}
	let spec = {
		let doc = tab.doc.borrow();
		let vars = doc.problem(page.problem).map(|p| p.variables()).unwrap_or_default();
		model::spec(&model::columns(&vars), Some(x), y, PlotKind::Case)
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

/// A Data & Statistics pane. Clones share it.
#[derive(Clone)]
pub struct DataStatsView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Overlay,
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
	tab: WeakTab,
	pane: PaneId,
	state: RefCell<State>,
}

#[derive(Default)]
struct State {
	page: Option<DataStats>,
	columns: Vec<Column>,
	scene: Scene,
	/// The axis whose variable list is open: true for the horizontal one.
	picking: bool,
	/// The rows of that list.
	choices: Vec<String>,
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
		x_caption.set_sensitive(!tab.is_read_only());
		y_caption.set_sensitive(!tab.is_read_only());
		let caption = label("", "datastats-mark");
		let empty = label(model::NO_LISTS, "datastats-empty");
		for w in [
			x_caption.upcast_ref::<gtk::Widget>(),
			y_caption.upcast_ref(),
			caption.upcast_ref(),
			empty.upcast_ref(),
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
			tab: tab.downgrade(),
			pane,
			state: RefCell::new(State::default()),
		}));
		let weak = Rc::downgrade(&v.0);
		v.area.set_draw_func(move |_, cr, _, _| {
			if let Some(v) = weak.upgrade() {
				DataStatsView(v).draw(cr);
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.area.connect_resize(move |_, _, _| {
			if let Some(v) = weak.upgrade() {
				// Not during layout: moving the captions queues another one.
				glib::idle_add_local_once(move || DataStatsView(v).relayout());
			}
		});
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
		let (page, columns) = {
			let doc = tab.doc.borrow();
			let page = match doc.pane(self.pane).and_then(|p| p.app()) {
				Ok(App::DataStats(d)) => Some(d),
				_ => None,
			};
			let vars = doc
				.problem(self.pane.problem)
				.map(|p| p.variables())
				.unwrap_or_default();
			(page, model::columns(&vars))
		};
		{
			let mut s = self.state.borrow_mut();
			s.page = page;
			s.columns = columns;
		}
		self.relayout();
	}

	/// Lay the plot out for the current size and move the captions and labels.
	fn relayout(&self) {
		let width = f64::from(self.area.width().max(1));
		let height = f64::from(self.area.height().max(1));
		let scene = {
			let s = self.state.borrow();
			model::layout(&s.columns, s.page.as_ref(), width, height)
		};
		self.x_caption
			.set_label(scene.x_caption.as_deref().unwrap_or(model::ADD_VARIABLE));
		self.y_caption
			.set_label(scene.y_caption.as_deref().unwrap_or(model::ADD_VARIABLE));
		let (xw, xh) = size(&self.x_caption);
		self.marks
			.move_(&self.x_caption, ((width - xw) / 2.0).max(0.0), (height - xh).max(0.0));
		// The vertical caption reads bottom to top in the left band.
		let (yw, yh) = size(&self.y_caption);
		self.marks
			.set_child_transform(&self.y_caption, Some(&upright(yh / 2.0, height / 2.0, yw, yh)));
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
		for (text, x, y) in &scene.texts {
			let l = label(text, "datastats-mark");
			let (lw, _) = size(&l);
			self.marks.put(&l, (x - lw / 2.0).clamp(0.0, (width - lw).max(0.0)), *y);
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
		for (text, x, y, ax, ay) in &scene.anchored {
			let l = label(text, "datastats-mark");
			let (lw, lh) = size(&l);
			self.marks.put(&l, x - ax * lw, y - ay * lh);
			labels.push(l);
		}
		for (text, x, y) in &scene.rows {
			let l = label(text, "datastats-mark");
			self.marks.put(&l, 0.0, 0.0);
			let (lw, lh) = size(&l);
			self.marks.set_child_transform(&l, Some(&upright(*x, *y, lw, lh)));
			labels.push(l);
		}
		*self.labels.borrow_mut() = labels;
		self.state.borrow_mut().scene = scene;
		self.area.queue_draw();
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
		// TI's grey bands and grid (#E0E0E0 on white) as a faint shade of the text colour.
		ink(0.12);
		for &(x, y, w, h) in &s.scene.bands {
			cr.rectangle(x, y, w, h);
		}
		let _ = cr.fill();
		cr.set_line_width(1.0);
		for &(x0, y0, x1, y1) in &s.scene.grid {
			cr.move_to(x0, y0);
			cr.line_to(x1, y1);
		}
		let _ = cr.stroke();
		ink(1.0);
		for &(x0, y0, x1, y1) in &s.scene.lines {
			cr.move_to(x0, y0);
			cr.line_to(x1, y1);
		}
		let _ = cr.stroke();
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
		for &(x0, y0, x1, y1) in &s.scene.lines {
			cr.move_to(x0, y0);
			cr.line_to(x1, y1);
		}
		let _ = cr.stroke();
		cr.set_line_width(2.0);
		for &(x0, y0, x1, y1) in &s.scene.fits {
			cr.move_to(x0, y0);
			cr.line_to(x1, y1);
		}
		let _ = cr.stroke();
		cr.set_line_width(1.0);
		let r = s.scene.radius;
		for &(x, y, rgb) in &s.scene.dots {
			let ch = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
			cr.new_sub_path();
			cr.arc(x, y, r, 0.0, std::f64::consts::TAU);
			cr.set_source_rgb(ch(16), ch(8), ch(0));
			let _ = cr.fill_preserve();
			ink(1.0);
			let _ = cr.stroke();
		}
	}

	/// Open the variable list of an axis: `<none>` once the axis has a variable, then the lists by name. A list the
	/// page cannot plot on that axis yet is shown greyed.
	fn pick(&self, horizontal: bool) {
		self.close_popup();
		let (choices, usable) = {
			let s = self.state.borrow();
			let x = s.page.as_ref().and_then(|p| p.x.clone());
			let y = s.page.as_ref().and_then(|p| p.y.clone());
			let kind = s.page.as_ref().and_then(DataStats::kind).unwrap_or(PlotKind::Case);
			let current = if horizontal { &x } else { &y };
			let none = current.is_some() || s.columns.is_empty();
			let mut choices: Vec<String> = none.then(|| model::NONE.to_owned()).into_iter().collect();
			choices.extend(s.columns.iter().map(|c| c.name.clone()));
			let usable: Vec<bool> = choices
				.iter()
				.map(|n| {
					let n = (n != model::NONE).then_some(n.as_str());
					let (x, y) = if horizontal {
						(n, y.as_deref())
					} else {
						(x.as_deref(), n)
					};
					s.columns.is_empty() || model::spec(&s.columns, x, y, kind).is_some()
				})
				.collect();
			(choices, usable)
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
		let popover = gtk::Popover::builder().child(&list).has_arrow(false).build();
		popover.set_parent(&self.area);
		let open = self.popup.clone();
		popover.connect_closed(move |p| {
			let p = p.clone();
			let open = open.clone();
			glib::idle_add_local_once(move || {
				if open.borrow().as_ref() == Some(&p) {
					open.borrow_mut().take();
				}
				if p.parent().is_some() {
					p.unparent();
				}
			});
		});
		{
			let mut s = self.state.borrow_mut();
			s.picking = horizontal;
			s.choices = choices;
		}
		let b = if horizontal { &self.x_caption } else { &self.y_caption };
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
		let first = usable
			.iter()
			.position(|&ok| ok)
			.and_then(|i| list.row_at_index(i as i32));
		if let Some(first) = first {
			list.select_row(Some(&first));
			first.grab_focus();
		}
		*self.popup.borrow_mut() = Some(popover);
	}

	fn close_popup(&self) {
		let open = self.popup.borrow_mut().take();
		if let Some(p) = open {
			p.popdown();
			if p.parent().is_some() {
				p.unparent();
			}
		}
	}

	/// For tests: whether a variable list is open.
	pub fn picking(&self) -> bool {
		self.popup.borrow().as_ref().is_some_and(|p| p.is_visible())
	}

	/// Take a row of the open variable list: put that list on the axis, or take the variable off with `<none>`.
	pub fn choose(&self, choice: &str) {
		let open = self.popup.borrow().clone();
		if let Some(p) = open {
			p.popdown();
		}
		let horizontal = self.state.borrow().picking;
		let name = (choice != model::NONE).then(|| choice.to_owned());
		self.set_variable(horizontal, name);
	}

	/// Put `name` on an axis (or take the variable off) as one undo step, plotted as TI's quick plot does.
	pub fn set_variable(&self, horizontal: bool, name: Option<String>) {
		let spec = {
			let s = self.state.borrow();
			let mut x = s.page.as_ref().and_then(|p| p.x.clone());
			let mut y = s.page.as_ref().and_then(|p| p.y.clone());
			let axis = if horizontal { &mut x } else { &mut y };
			if *axis == name {
				return;
			}
			*axis = name;
			let kind = s.page.as_ref().and_then(DataStats::kind).unwrap_or(PlotKind::Case);
			model::spec(&s.columns, x.as_deref(), y.as_deref(), kind)
		};
		self.plot(spec);
	}

	/// A `win.datastats-menu` command: a Plot Type or Plot Properties item.
	pub fn menu(&self, command: &str) {
		match command {
			"add-x" => return self.pick(true),
			"add-y" => return self.pick(false),
			"remove-x" => return self.set_variable(true, None),
			"remove-y" => return self.set_variable(false, None),
			"clear-all" => {
				let spec = model::spec(&self.state.borrow().columns, None, None, PlotKind::Case);
				return self.plot(spec);
			}
			"movable-line" | "linreg-mx" => return self.analyze(command),
			_ => {}
		}
		let kind = match command {
			"dot-plot" => PlotKind::Dot,
			"box-plot" => PlotKind::Box,
			"histogram" => PlotKind::Histogram,
			"normal-probability" => PlotKind::NormalProbability,
			"scatter" => PlotKind::Scatter,
			"xy-line" => PlotKind::XyLine,
			"dot-chart" => PlotKind::DotChart,
			"bar-chart" => PlotKind::BarChart,
			"pie-chart" => PlotKind::PieChart,
			_ => return,
		};
		let spec = {
			let s = self.state.borrow();
			let x = s.page.as_ref().and_then(|p| p.x.clone());
			let y = s.page.as_ref().and_then(|p| p.y.clone());
			model::spec(&s.columns, x.as_deref(), y.as_deref(), kind).filter(|p| p.kind == kind)
		};
		self.plot(spec);
	}

	/// Analyze ▸ Add Movable Line or Regression ▸ Show Linear (mx+b) on a scatter plot, as one undo step. The movable
	/// line is also stored as the function `m1` (the first free `mN`), as TI does.
	fn analyze(&self, command: &str) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let edits = {
			let s = self.state.borrow();
			let Some(page) = s.page.as_ref().filter(|p| p.kind().is_some_and(PlotKind::two_lists)) else {
				return;
			};
			let (Some(x), Some(y)) = (page.x.as_deref(), page.y.as_deref()) else {
				return;
			};
			let pane = self.pane;
			if command == "linreg-mx" {
				let Some([m, b, r2]) = model::linear_fit(&s.columns, x, y) else {
					return;
				};
				let edit = DataStatsEdit::Regression {
					x: x.to_owned(),
					y: y.to_owned(),
					m,
					b,
					r2,
				};
				vec![Edit::DataStats { pane, edit }]
			} else {
				let Some(spec) = model::spec(&s.columns, Some(x), Some(y), PlotKind::Scatter) else {
					return;
				};
				let (Some(xr), Some(yr)) = (spec.x_range, spec.y_range) else {
					return;
				};
				let [m, b] = model::movable_line(xr, yr);
				let taken = tab
					.doc
					.borrow()
					.problem(pane.problem)
					.map(|p| p.variables())
					.unwrap_or_default();
				// A second Add Movable Line resets the page's line and keeps its function's name.
				let own = page
					.plots
					.first()
					.and_then(|p| p.movable.as_ref())
					.map(|(n, _)| n.clone());
				let free = || {
					(1..1000)
						.map(|i| format!("m{i}"))
						.find(|n| !taken.iter().any(|v| nspire_doc::sym::same_name(&v.name, n)))
				};
				let Some(name) = own.or_else(free) else {
					return;
				};
				let function = Variable {
					params: Some("x".into()),
					..Variable::new(&name, VarKind::Function, &line_text(m, b, 11, ""))
				};
				vec![
					Edit::DataStats {
						pane,
						edit: DataStatsEdit::MovableLine { name, m, b },
					},
					Edit::SetVariable {
						problem: pane.problem,
						variable: function,
					},
				]
			}
		};
		let label = if command == "linreg-mx" {
			"Show Linear (mx+b)"
		} else {
			"Add Movable Line"
		};
		if tab.transaction(label, edits, Some(self.pane), false) {
			self.reload();
		}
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
