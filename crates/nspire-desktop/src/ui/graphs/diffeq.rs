//! Differential equations on the Graphs page: the field, the solution curves with a dot on each initial condition,
//! and TI's entry, `y1'=` over `(x₀,y1₀): (0, 1)`, with the `Differential Equation` dialog behind its `…` button.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use nspire_cas::Cas;
use nspire_doc::apps::{DiffEq, DiffEqSettings, Equation, GraphsEdit, MAX_EQUATIONS, MAX_STARTS, Start, ti_number};
use nspire_math::MathNode;
use nspire_plot::Viewport;
use nspire_plot::ode::{Method, solve};

use super::{Definitions, EntryKind, GraphsView, HANDHELD, MathView, colour_of, gdk, number, pen};
use crate::model::diffeq::{System, field};
use crate::ui::editor::DocTab;

/// A solution curve as drawn.
pub(super) struct Solution {
	/// `y1_1`.
	pub name: String,
	pub colour: Option<gdk::RGBA>,
	pub visible: bool,
	weight: u8,
	style: u8,
	pub label: MathView,
	offset: [f64; 2],
	/// What it plots along x and y, and the start it belongs to.
	axes: [usize; 2],
	start: usize,
	/// The initial condition's dot.
	pub from: (f64, f64),
	/// The curve, once worked out.
	pub points: Vec<(f64, f64)>,
	/// x of the equations at each point of the curve.
	along: Vec<f64>,
	/// Its object's id: the page's graphs in the order they were made.
	pub id: u32,
}

impl Solution {
	/// The point where x of the equations is nearest `x`.
	pub fn nearest(&self, x: f64) -> Option<usize> {
		let apart = |i: &usize| (self.along[*i] - x).abs();
		(0..self.along.len()).min_by(|a, b| apart(a).total_cmp(&apart(b)))
	}

	/// x of the equations at the point beside the one at `x`, `dir` −1 or 1.
	pub fn beside(&self, x: f64, dir: isize) -> Option<f64> {
		self.along.get(self.nearest(x)?.checked_add_signed(dir)?).copied()
	}

	/// x of the equations where Trace arrives from graph point `at`: the same x, or the nearest point of a curve
	/// that plots no x.
	pub fn nearest_to(&self, vp: &Viewport, at: (f64, f64)) -> Option<f64> {
		if self.axes[0] == 0 {
			return self.along.get(self.nearest(at.0)?).copied();
		}
		let (px, py) = vp.to_px(at.0, at.1);
		let apart = |p: &(f64, f64)| {
			let (x, y) = vp.to_px(p.0, p.1);
			(x - px).hypot(y - py)
		};
		let near = self.points.iter().zip(&self.along);
		near.min_by(|a, b| apart(a.0).total_cmp(&apart(b.0))).map(|(_, x)| *x)
	}
}

/// What the entry shows and what was typed for the other unknowns: Up and Down keep it, Enter defines it all.
#[derive(Default, Clone, PartialEq)]
pub(in crate::ui) struct Draft {
	/// Per unknown its body and whether its solutions show.
	equations: Vec<(String, bool)>,
	/// Per initial condition x₀ and the value of each unknown.
	starts: Vec<(String, Vec<String>)>,
	settings: DiffEqSettings,
}

impl Draft {
	fn of(stored: Option<&DiffEq>) -> Draft {
		let new = DiffEq::default();
		let de = stored.unwrap_or(&new);
		let body = |i: usize| de.equations.get(i).and_then(Option::as_ref);
		let mut starts: Vec<(String, Vec<String>)> = de
			.starts
			.iter()
			.map(|s| {
				let y = |i: usize| s.y.get(i).map_or(String::new(), |v| ti_number(*v));
				(ti_number(s.x), (0..MAX_EQUATIONS).map(y).collect())
			})
			.collect();
		if starts.is_empty() {
			starts.push(Draft::empty_start());
		}
		Draft {
			equations: (0..MAX_EQUATIONS)
				.map(|i| body(i).map_or((String::new(), true), |e| (e.expr.clone(), e.visible)))
				.collect(),
			starts,
			settings: de.settings.clone(),
		}
	}

	fn empty_start() -> (String, Vec<String>) {
		(String::new(), vec![String::new(); MAX_EQUATIONS])
	}

	/// The system it describes, or TI's message.
	fn system(&self, stored: Option<&DiffEq>) -> Result<DiffEq, &'static str> {
		let count = self
			.equations
			.iter()
			.rposition(|(t, _)| !t.trim().is_empty())
			.map_or(0, |i| i + 1);
		if count == 0 {
			return Err("No differential equation defined");
		}
		let mut equations = Vec::new();
		for (text, visible) in &self.equations[..count] {
			if text.trim().is_empty() {
				return Err("Empty function or expression");
			}
			nspire_math::parse(text).map_err(|_| "Invalid math expression")?;
			equations.push(Some(Equation {
				expr: text.clone(),
				visible: *visible,
			}));
		}
		let mut starts = Vec::new();
		for (x, y) in &self.starts {
			let y = &y[..count];
			match y.iter().chain([x]).filter(|t| !t.trim().is_empty()).count() {
				0 => continue,
				given if given <= count => return Err("Wrong number of initial conditions"),
				_ => {}
			}
			let value = |t: &String| number(t).ok_or("Invalid initial condition value");
			starts.push(Start {
				x: value(x)?,
				y: y.iter().map(value).collect::<Result<_, _>>()?,
			});
		}
		self.settings.check()?;
		Ok(DiffEq {
			equations,
			starts,
			settings: self.settings.clone(),
			name: stored.map_or(String::new(), |d| d.name.clone()),
			solutions: stored.map_or(Vec::new(), |d| d.solutions.clone()),
		})
	}
}

/// The entry's widgets and the page's system.
pub(super) struct DiffEqs {
	/// The initial conditions, a row each.
	pub rows: gtk::Box,
	/// Opens the dialog.
	pub settings: gtk::Button,
	add: gtk::Button,
	/// x₀ and the shown unknown's value of each row.
	fields: RefCell<Vec<[gtk::Entry; 2]>>,
	draft: RefCell<Draft>,
	/// The unknown the entry shows, from 0; `None` before it was opened.
	shown: Cell<Option<usize>>,
	stored: RefCell<Option<DiffEq>>,
	pub solutions: RefCell<Vec<Solution>>,
	/// The slopes the field needs, once compiled.
	system: RefCell<Option<System>>,
}

impl DiffEqs {
	pub fn new() -> DiffEqs {
		let settings = gtk::Button::with_label("…");
		settings.set_tooltip_text(Some("Edit Parameters..."));
		settings.update_property(&[gtk::accessible::Property::Label("Edit Parameters...")]);
		settings.set_widget_name("diffeq-parameters");
		settings.set_visible(false);
		let add = gtk::Button::with_label("+");
		add.set_tooltip_text(Some("Add Initial Condition"));
		add.update_property(&[gtk::accessible::Property::Label("Add Initial Condition")]);
		add.set_widget_name("add-initial-condition");
		let rows = gtk::Box::new(gtk::Orientation::Vertical, 2);
		rows.set_visible(false);
		DiffEqs {
			rows,
			settings,
			add,
			fields: RefCell::default(),
			draft: RefCell::default(),
			shown: Cell::new(None),
			stored: RefCell::default(),
			solutions: RefCell::default(),
			system: RefCell::default(),
		}
	}
}

/// TI's grey of the field's lines.
const FIELD: f64 = 0.55;

impl GraphsView {
	/// Connects the entry's two buttons.
	pub(super) fn connect_diffeq(&self) {
		let weak = Rc::downgrade(&self.0);
		self.diffeq.settings.connect_clicked(move |b| {
			if let (Some(v), Some(w)) = (weak.upgrade().map(GraphsView), b.root().and_downcast::<gtk::Window>()) {
				v.edit_parameters(&w);
			}
		});
		let weak = Rc::downgrade(&self.0);
		self.diffeq.add.connect_clicked(move |_| {
			if let Some(v) = weak.upgrade().map(GraphsView) {
				v.add_start();
			}
		});
	}

	/// Take the page's system from the document; curves already worked out stay until new ones arrive.
	pub(super) fn reload_diffeq(&self, tab: &DocTab, dark: bool) {
		let now = tab.doc.borrow().diff_eq(self.pane);
		let old = self.diffeq.solutions.take();
		for s in &old {
			self.marks.remove(&s.label);
		}
		if self.diffeq.stored.borrow().as_ref() != now.as_ref() {
			self.diffeq.system.take();
		}
		let mut solutions = Vec::new();
		for s in now.iter().flat_map(|d| &d.solutions) {
			let Some(de) = now
				.as_ref()
				.filter(|d| s.start < d.starts.len() && d.plots().contains(&s.axes))
			else {
				continue;
			};
			let start = &de.starts[s.start];
			let at = |axis: usize| match axis {
				0 => start.x,
				n => start.y.get(n - 1).copied().unwrap_or(f64::NAN),
			};
			let name = format!("y{}_{}", s.axes[1], s.start + 1);
			let part = |axis: usize| MathNode::Symbol(format!("y{axis}_{}", s.start + 1));
			// Custom axes: `(y1_1,y2_1)`.
			let shown = match s.axes {
				[0, y] => part(y),
				[x, y] => MathNode::Call {
					name: String::new(),
					args: vec![part(x), part(y)],
				},
			};
			let label = MathView::new(Some(&shown));
			let rgb = super::shown_colour(s.colour);
			if rgb != 0 {
				label.add_css_class(&format!("graph-{rgb:06x}"));
			}
			label.set_visible(false);
			self.marks.put(&label, 0.0, 0.0);
			let (points, along) = old
				.iter()
				.find(|o| o.name == name && o.axes == s.axes)
				.map(|o| (o.points.clone(), o.along.clone()))
				.unwrap_or_default();
			solutions.push(Solution {
				points,
				along,
				id: s.id,
				name,
				colour: colour_of(s.colour, dark),
				visible: s.visible,
				weight: s.weight,
				style: s.style,
				label,
				offset: s.label,
				axes: s.axes,
				start: s.start,
				from: (at(s.axes[0]), at(s.axes[1])),
			});
		}
		*self.diffeq.solutions.borrow_mut() = solutions;
		*self.diffeq.stored.borrow_mut() = now;
	}

	/// Work the solutions out on the problem's CAS thread, with its variables.
	pub(super) fn compute_diffeq(&self, tab: &DocTab) {
		let Some(de) = self.diffeq.stored.borrow().clone() else {
			return;
		};
		let equations: Vec<(String, Option<MathNode>)> = de
			.equations
			.iter()
			.enumerate()
			.map(|(i, e)| {
				let body = e.as_ref().and_then(|e| nspire_math::parse(&e.expr).ok());
				(format!("y{}", i + 1), body)
			})
			.collect();
		let generation = self.generation.get();
		let angle = self.angle();
		let cas = tab.cas(self.pane.problem);
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let done = cas
				.call(move |c| {
					let env = Definitions(c.definitions());
					let system = System::new(&equations, &env, angle).ok()?;
					let s = &de.settings;
					let method = if s.runge_kutta {
						Method::RungeKutta(s.tolerance)
					} else {
						Method::Euler(s.iterations)
					};
					let [start, end, step] = s.range;
					let curves: Vec<_> = de
						.starts
						.iter()
						.map(|p| solve(&|x, y| system.slopes(x, y), (p.x, &p.y), [start, end], step, method))
						.collect();
					Some((system, curves))
				})
				.await;
			let (Some(v), Some(done)) = (weak.upgrade().map(GraphsView), done) else {
				return;
			};
			if v.generation.get() != generation {
				return;
			}
			let (system, curves) = done.unzip();
			for s in v.diffeq.solutions.borrow_mut().iter_mut() {
				let points = curves.as_ref().and_then(|c| c.get(s.start));
				let axis = |x: f64, y: &[f64], n: usize| match n {
					0 => x,
					n => y.get(n - 1).copied().unwrap_or(f64::NAN),
				};
				s.along = points.into_iter().flatten().map(|p| p.0).collect();
				s.points = points
					.into_iter()
					.flatten()
					.map(|(x, y)| (axis(*x, y, s.axes[0]), axis(*x, y, s.axes[1])))
					.collect();
			}
			*v.diffeq.system.borrow_mut() = system;
			v.area.queue_draw();
		});
	}

	/// The field's lines on `vp`, tail and head in pixels, and whether they have a direction.
	pub(super) fn field_lines(&self, vp: &Viewport) -> (Vec<[(f64, f64); 2]>, bool) {
		let stored = self.diffeq.stored.borrow();
		let system = self.diffeq.system.borrow();
		let (Some(de), Some(system)) = (stored.as_ref(), system.as_ref()) else {
			return (Vec::new(), false);
		};
		let drawn = de.drawn();
		let count = de.equations.len();
		let s = &de.settings;
		match (s.field, drawn.as_slice()) {
			(1, &[i]) if s.axes.is_none() => {
				let slope = |x: f64, y: f64| {
					let mut at = vec![0.0; count];
					at[i] = y;
					(1.0, system.slopes(x, &at)[i])
				};
				(field(vp, s.resolution, slope), false)
			}
			(2, _) => {
				let axes = match (&s.axes, drawn.as_slice()) {
					(Some([a, b]), _) => DiffEq::axis(a).zip(DiffEq::axis(b)),
					(None, &[a, b]) => Some((a + 1, b + 1)),
					_ => None,
				};
				let Some((a, b)) = axes.filter(|(a, b)| (1..=count).contains(a) && (1..=count).contains(b)) else {
					return (Vec::new(), true);
				};
				let along = |x: f64, y: f64| {
					let mut at = vec![0.0; count];
					(at[a - 1], at[b - 1]) = (x, y);
					let slopes = system.slopes(s.at, &at);
					(slopes[a - 1], slopes[b - 1])
				};
				(field(vp, s.resolution, along), true)
			}
			_ => (Vec::new(), false),
		}
	}

	/// The field under the curves, then the solution curves and their initial conditions.
	pub(super) fn draw_diffeq(&self, cr: &gtk::cairo::Context, vp: &Viewport, fg: &gdk::RGBA, hide_show: bool) {
		let (lines, directed) = self.field_lines(vp);
		pen(cr, 0, 0, false);
		cr.set_source_rgb(FIELD, FIELD, FIELD);
		for [(x0, y0), (x1, y1)] in lines {
			cr.move_to(x0, y0);
			cr.line_to(x1, y1);
			if directed {
				// An arrow's head: two strokes back from the end.
				let (dx, dy) = ((x1 - x0) * 0.3, (y1 - y0) * 0.3);
				cr.move_to(x1 - dx - dy * 0.6, y1 - dy + dx * 0.6);
				cr.line_to(x1, y1);
				cr.line_to(x1 - dx + dy * 0.6, y1 - dy - dx * 0.6);
			}
		}
		let _ = cr.stroke();
		let limit = 4.0 * (vp.width + vp.height);
		for s in self.diffeq.solutions.borrow().iter().filter(|s| s.visible || hide_show) {
			let c = s.colour.as_ref().unwrap_or(fg);
			let alpha = if s.visible { 1.0 } else { 0.3 };
			cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), alpha);
			pen(cr, s.weight, s.style, false);
			for &(x, y) in &s.points {
				let (px, py) = vp.to_px(x, y);
				if px.abs() <= limit && py.abs() <= limit {
					cr.line_to(px, py);
				} else {
					cr.new_sub_path();
				}
			}
			let _ = cr.stroke();
			let (px, py) = vp.to_px(s.from.0, s.from.1);
			if px.abs() <= limit && py.abs() <= limit {
				cr.new_sub_path();
				cr.arc(px, py, 3.0 * HANDHELD, 0.0, std::f64::consts::TAU);
				let _ = cr.fill();
			}
		}
		pen(cr, 0, 0, false);
	}

	/// The place of each solution's label in pixels, `None` while it does not show; `unit` is a page unit.
	pub(super) fn place_solution_labels(&self, vp: &Viewport, unit: f64, shows: impl Fn(&str, bool) -> bool) {
		for s in self.diffeq.solutions.borrow().iter() {
			let (px, py) = vp.to_px(s.from.0, s.from.1);
			let inside = (0.0..=vp.width).contains(&px) && (0.0..=vp.height).contains(&py);
			s.label.set_visible(inside && shows(&s.name, s.visible));
			if inside {
				let at = (px + s.offset[0] * unit, py - s.offset[1] * unit);
				self.put_label(&s.name, &s.label, at, vp);
			}
		}
	}

	/// The first unknown without an equation, from 1.
	pub(super) fn free_equation_slot(&self) -> u32 {
		*self.diffeq.draft.borrow_mut() = Draft::of(self.diffeq.stored.borrow().as_ref());
		self.diffeq.shown.set(None);
		let used = self.diffeq.stored.borrow().as_ref().map_or(0, |d| d.equations.len());
		(used + 1).min(MAX_EQUATIONS) as u32
	}

	/// Keep what the entry shows, before it shows another unknown.
	pub(super) fn keep_draft(&self) {
		let Some(i) = self.diffeq.shown.get() else {
			return;
		};
		let mut draft = self.diffeq.draft.borrow_mut();
		if let Some(e) = draft.equations.get_mut(i) {
			e.0 = self.entry.text();
		}
		for (start, [x, y]) in draft.starts.iter_mut().zip(self.diffeq.fields.borrow().iter()) {
			start.0 = x.text().into();
			if let Some(v) = start.1.get_mut(i) {
				*v = y.text().into();
			}
		}
	}

	/// The draft of an open entry when it is not what the page has.
	pub(super) fn typed_draft(&self) -> Option<Draft> {
		self.is_diffeq().then(|| self.keep_draft())?;
		let draft = self.diffeq.draft.borrow().clone();
		(draft != Draft::of(self.diffeq.stored.borrow().as_ref())).then_some(draft)
	}

	/// Show `draft` in the entry line, at its slot.
	pub(super) fn show_draft(&self, draft: Draft) {
		self.diffeq.draft.replace(draft);
		self.diffeq.shown.set(None);
		self.show_diffeq_entry(false);
	}

	/// The unknown of the entry line's slot with its initial conditions.
	pub(super) fn show_diffeq_entry(&self, keep: bool) {
		let i = self.slot.get().max(1) as usize - 1;
		let name = format!("y{}", i + 1);
		let prompt = format!("{name}'=");
		if !(keep && self.prompt.label() == prompt && self.diffeq.shown.get() == Some(i)) {
			self.prompt.set_label(&prompt);
			let text = self.diffeq.draft.borrow().equations.get(i).map(|e| e.0.clone());
			self.entry.set_text(&text.unwrap_or_default());
			self.diffeq.shown.set(Some(i));
			self.show_starts(i);
		}
		self.row2.set_visible(false);
		self.range_row.set_visible(false);
		let editable = self.tab.upgrade().is_some_and(|t| !t.is_read_only());
		self.diffeq.settings.set_visible(true);
		self.diffeq.settings.set_sensitive(editable);
		self.diffeq.rows.set_visible(true);
		let stored = self.diffeq.stored.borrow();
		let equation = stored.as_ref().and_then(|d| d.equations.get(i)?.clone());
		drop(stored);
		self.check.set_sensitive(editable && equation.is_some());
		let visible = equation.is_some_and(|e| e.visible);
		if self.check.is_active() != visible {
			self.check.set_active(visible);
		}
	}

	/// A row per initial condition for unknown `i`; x₀ is the same for all of them.
	fn show_starts(&self, i: usize) {
		let d = &self.diffeq;
		if let Some(row) = d.add.parent().and_downcast::<gtk::Box>() {
			row.remove(&d.add);
		}
		while let Some(row) = d.rows.first_child() {
			d.rows.remove(&row);
		}
		let editable = self.tab.upgrade().is_some_and(|t| !t.is_read_only());
		let draft = d.draft.borrow();
		let mut fields = Vec::new();
		for (n, (x, y)) in draft.starts.iter().enumerate() {
			let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
			row.set_margin_start(self.prompt2.margin_start());
			let field = |text: &str, label: String, hint: &str| {
				let e = gtk::Entry::builder()
					.text(text)
					.width_chars(6)
					.max_width_chars(8)
					.placeholder_text(hint)
					.editable(editable)
					.build();
				e.set_widget_name(&label);
				e.update_property(&[gtk::accessible::Property::Label(&label)]);
				let weak = Rc::downgrade(&self.0);
				e.connect_activate(move |_| {
					if let Some(v) = weak.upgrade().map(GraphsView) {
						v.enter_diffeq();
					}
				});
				e
			};
			let xs = field(x, format!("x0-{}", n + 1), "<x>");
			let ys = field(
				y.get(i).map_or("", String::as_str),
				format!("y{}0-{}", i + 1, n + 1),
				"<y>",
			);
			let subscript = char::from_u32(0x2081 + i as u32).unwrap_or(' ');
			row.append(&gtk::Label::new(Some(&format!("(x₀,y{subscript}₀): ("))));
			row.append(&xs);
			row.append(&gtk::Label::new(Some(",")));
			row.append(&ys);
			row.append(&gtk::Label::new(Some(")")));
			if n == 0 {
				d.add.set_sensitive(editable && draft.starts.len() < MAX_STARTS);
				row.append(&d.add);
			}
			d.rows.append(&row);
			fields.push([xs, ys]);
		}
		drop(draft);
		*d.fields.borrow_mut() = fields;
	}

	/// Add Initial Condition: one more row.
	fn add_start(&self) {
		self.keep_draft();
		{
			let mut draft = self.diffeq.draft.borrow_mut();
			if draft.starts.len() >= MAX_STARTS {
				return;
			}
			draft.starts.push(Draft::empty_start());
		}
		if let Some(i) = self.diffeq.shown.get() {
			self.show_starts(i);
		}
		if let Some([x, _]) = self.diffeq.fields.borrow().last() {
			x.grab_focus();
		}
	}

	/// Hide what only this entry has.
	pub(super) fn hide_diffeq_entry(&self) {
		self.diffeq.settings.set_visible(false);
		self.diffeq.rows.set_visible(false);
	}

	/// Enter: define every equation typed with its initial conditions, then hide the line.
	pub(super) fn enter_diffeq(&self) {
		self.keep_draft();
		let system = self.diffeq.draft.borrow().system(self.diffeq.stored.borrow().as_ref());
		match system {
			Ok(de) => self.define(GraphsEdit::SetDiffEq(de)),
			Err(message) => self.refuse(message.into()),
		}
	}

	/// The entry's box: whether the shown unknown's solutions are drawn.
	pub(super) fn set_equation_visible(&self, visible: bool) -> Option<GraphsEdit> {
		let i = self.slot.get().max(1) as usize - 1;
		let mut de = self.diffeq.stored.borrow().clone()?;
		let e = de.equations.get_mut(i)?.as_mut().filter(|e| e.visible != visible)?;
		e.visible = visible;
		if let Some(d) = self.diffeq.draft.borrow_mut().equations.get_mut(i) {
			d.1 = visible;
		}
		Some(GraphsEdit::SetDiffEq(de))
	}

	/// The solution curve within `reach` pixels of `(px, py)`, hidden ones too: its name and whether it shows.
	pub(super) fn solution_near(&self, vp: &Viewport, (px, py): (f64, f64), reach: f64) -> Option<(String, bool)> {
		let solutions = self.diffeq.solutions.borrow();
		let near = |p: &(f64, f64)| {
			let (x, y) = vp.to_px(p.0, p.1);
			(x - px).hypot(y - py) <= reach
		};
		let s = solutions.iter().find(|s| s.points.iter().any(near))?;
		Some((s.name.clone(), s.visible))
	}

	/// TI's `Differential Equation` dialog; what it sets counts with the entry's next Enter, or at once for a system
	/// the page has.
	fn edit_parameters(&self, parent: &gtk::Window) {
		self.keep_draft();
		let now = self.diffeq.draft.borrow().settings.clone();
		let unknowns = {
			let draft = self.diffeq.draft.borrow();
			let filled = draft.equations.iter().rposition(|e| !e.0.trim().is_empty());
			filled.map_or(1, |i| i + 1)
		};
		let view = self.clone();
		super::super::graphwindow::diff_eq(parent, &now, unknowns, move |settings| {
			view.diffeq.draft.borrow_mut().settings = settings.clone();
			let stored = view.diffeq.stored.borrow().clone();
			if let (Some(mut de), Some(tab)) = (stored, view.tab.upgrade()) {
				de.settings = settings;
				let edit = nspire_doc::Edit::Graphs {
					pane: view.pane,
					edit: GraphsEdit::SetDiffEq(de),
				};
				if tab.apply_from(edit, Some(view.pane)) {
					view.reload();
				}
			}
		});
	}

	/// For tests: the solution curves shown, each with its name and points.
	pub fn solution_curves(&self) -> Vec<(String, Vec<(f64, f64)>)> {
		let solutions = self.diffeq.solutions.borrow();
		let shown = solutions.iter().filter(|s| s.visible);
		shown.map(|s| (s.name.clone(), s.points.clone())).collect()
	}

	/// For tests: how many lines the field has.
	pub fn field_size(&self) -> usize {
		self.field_lines(&self.viewport()).0.len()
	}

	/// Whether the entry line defines differential equations.
	pub(super) fn is_diffeq(&self) -> bool {
		self.kind.get() == EntryKind::DiffEq
	}
}
