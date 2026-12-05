//! The Graphs page: the window drawn with cairo (axes, tick marks, end values, the functions in their colours)
//! with each function's label in 2D, and TI's entry line `f1(x)=` over the top. Enter defines the function in the
//! page and as the problem's variable and hides the entry line; Ctrl+G shows it again with the next free name. Up
//! and Down step through the functions, the box beside the name shows or hides the graph. Functions are compiled
//! on the problem's CAS thread with its variables, so Calculator definitions work; what the numeric compiler cannot
//! do the CAS simplifies first.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use nspire_cas::{Cas, Definition};
use nspire_doc::apps::{App, COLOURS, GraphsEdit, Window};
use nspire_doc::{Edit, PaneId};
use nspire_math::MathNode;
use nspire_math::eval::{CompiledFunction, Environment, EvalError, UserFunction, Value};
use nspire_plot::Viewport;

use super::editor::{DocTab, WeakTab};
use super::mathview::{MathEdit, MathView};

/// The page is laid out at 150 % of the handheld's pixels (`zoom::BASE`); ticks and marks are sized in handheld
/// pixels.
const HANDHELD: f64 = 1.5;

/// One function as the page draws it.
struct Curve {
	name: String,
	/// The body in `x`.
	body: MathNode,
	/// `None`: the theme's text colour (TI's black, readable on a dark theme too).
	colour: Option<gdk::RGBA>,
	visible: bool,
	compiled: Option<Arc<CompiledFunction>>,
	label: MathView,
	/// Where the label hangs: `[t, dx, dy]` from the page (`Function::label`).
	anchor: Option<[f64; 3]>,
}

/// What a click on the drawing does.
#[derive(Clone, Copy, PartialEq)]
enum Tool {
	/// A drag pans.
	Pointer,
	/// Zoom – In (0.5) or Out (2): the click is the new middle.
	Zoom(f64),
	/// Zoom – Box: the first corner, once clicked.
	Box(Option<(f64, f64)>),
}

/// A Graphs pane. Clones share it.
#[derive(Clone)]
pub struct GraphsView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Overlay,
	/// The drawing.
	pub area: gtk::DrawingArea,
	/// The entry line's row: box, prompt, expression.
	pub entry_row: gtk::Box,
	/// Shows or hides the function in the entry line.
	pub check: gtk::CheckButton,
	/// `f1(x)=`.
	pub prompt: gtk::Label,
	/// The expression.
	pub entry: MathEdit,
	/// End values, tick labels, axis names and function labels over the drawing.
	marks: gtk::Fixed,
	end_labels: [gtk::Label; 6],
	tab: WeakTab,
	pane: PaneId,
	window: Cell<Window>,
	/// The axes' rectangle on the page (page units): its size gives the page unit and the aspect.
	surface: Cell<Option<[f64; 4]>>,
	tool: Cell<Tool>,
	/// The pointer over the drawing, for Zoom – Box's rectangle.
	pointer: Cell<Option<(f64, f64)>>,
	curves: RefCell<Vec<Curve>>,
	/// The function in the entry line: an index into `curves`, its length for a new one.
	current: Cell<usize>,
	/// Bumped on every compile request; a late answer to an older one is dropped.
	generation: Cell<u64>,
}

impl std::ops::Deref for GraphsView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// TI's construction colour as drawn: the palette's own value, black as the theme's text colour.
fn colour_of(stored: u32) -> Option<gdk::RGBA> {
	let rgb = COLOURS.iter().find(|c| c.1 == stored).map_or(stored, |c| c.0);
	(rgb != 0).then(|| {
		let c = |shift: u32| f32::from(((rgb >> shift) & 0xFF) as u8) / 255.0;
		gdk::RGBA::new(c(16), c(8), c(0), 1.0)
	})
}

/// CSS classes for the label colours (`graph-RRGGBB`).
fn add_css() {
	thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
	if DONE.replace(true) {
		return;
	}
	let css: String = COLOURS
		.iter()
		.filter(|c| c.0 != 0)
		.map(|c| format!(".graph-{:06x} {{ color: #{:06x}; }}\n", c.0, c.0))
		.collect();
	if let Some(display) = gdk::Display::default() {
		let p = gtk::CssProvider::new();
		p.load_from_string(&format!(
			"{css}.graphs-entry {{ background-color: @theme_base_color; border-bottom: 1px solid @borders; }}\n\
			 .graphs-mark {{ font-size: 0.8em; }}"
		));
		gtk::style_context_add_provider_for_display(&display, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	}
}

/// The name for a new function: the first `fN` no function of the page uses.
fn next_name(curves: &[Curve]) -> String {
	(1..)
		.map(|n| format!("f{n}"))
		.find(|n| !curves.iter().any(|c| c.name.eq_ignore_ascii_case(n)))
		.unwrap_or_default()
}

/// The problem's definitions as the numeric compiler reads them.
struct Definitions(Vec<(String, Definition)>);

impl Environment for Definitions {
	fn variable(&self, name: &str) -> Option<Value> {
		let key = name.to_lowercase();
		match self.0.iter().find(|(k, _)| *k == key).map(|(_, d)| d) {
			Some(Definition::Value(v)) => nspire_math::eval::evaluate(
				v,
				&nspire_math::eval::NoEnvironment,
				&nspire_math::format::DisplaySettings::default(),
			)
			.ok(),
			_ => None,
		}
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		let key = name.to_lowercase();
		match self.0.iter().find(|(k, _)| *k == key).map(|(_, d)| d) {
			Some(Definition::Function { params, body }) => Some(UserFunction {
				params: params.clone(),
				body: body.clone(),
			}),
			_ => None,
		}
	}
}

/// Compile `body` in `x` on the CAS thread: numerically with the problem's variables, or after the CAS has
/// simplified it (a derivative, a CAS-only function).
fn compile(
	cas: &mut impl Cas,
	body: &MathNode,
	settings: &nspire_math::format::DisplaySettings,
) -> Option<CompiledFunction> {
	let env = Definitions(cas.definitions());
	match nspire_math::eval::compile(body, "x", &env, settings.angle) {
		Ok(f) => Some(f),
		Err(EvalError::NeedsCas) => {
			let simplified = cas.evaluate(body, settings).ok()?.value;
			let env = Definitions(cas.definitions());
			nspire_math::eval::compile(&simplified, "x", &env, settings.angle).ok()
		}
		Err(_) => None,
	}
}

impl GraphsView {
	/// The view of the Graphs page on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId) -> GraphsView {
		add_css();
		let area = gtk::DrawingArea::new();
		area.set_hexpand(true);
		area.set_vexpand(true);
		area.set_focusable(true);
		area.update_property(&[gtk::accessible::Property::Label("Graph")]);
		let check = gtk::CheckButton::new();
		check.set_tooltip_text(Some("Show or hide the graph"));
		let prompt = gtk::Label::new(Some("f1(x)="));
		let entry = MathEdit::new();
		entry.set_hexpand(true);
		entry.set_editable(!tab.is_read_only());
		entry.update_property(&[gtk::accessible::Property::Label("Entry line")]);
		let entry_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		entry_row.add_css_class("graphs-entry");
		entry_row.set_valign(gtk::Align::Start);
		for w in [
			check.upcast_ref::<gtk::Widget>(),
			prompt.upcast_ref(),
			entry.upcast_ref(),
		] {
			entry_row.append(w);
		}
		let marks = gtk::Fixed::new();
		marks.set_can_target(false);
		let end_labels = std::array::from_fn(|_| {
			let l = gtk::Label::new(None);
			l.add_css_class("graphs-mark");
			marks.put(&l, 0.0, 0.0);
			l
		});
		let root = gtk::Overlay::new();
		root.set_child(Some(&area));
		root.add_overlay(&marks);
		root.add_overlay(&entry_row);
		let v = GraphsView(Rc::new(Inner {
			root,
			area,
			entry_row,
			check,
			prompt,
			entry,
			marks,
			end_labels,
			tab: tab.downgrade(),
			pane,
			window: Cell::new(Window::STANDARD),
			surface: Cell::new(None),
			tool: Cell::new(Tool::Pointer),
			pointer: Cell::new(None),
			curves: RefCell::new(Vec::new()),
			current: Cell::new(0),
			generation: Cell::new(0),
		}));
		let weak = Rc::downgrade(&v.0);
		v.area.set_draw_func(move |_, cr, width, height| {
			if let Some(v) = weak.upgrade() {
				GraphsView(v).draw(cr, f64::from(width), f64::from(height));
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.area.connect_resize(move |_, _, _| {
			if let Some(v) = weak.upgrade() {
				// Not during layout: moving the marks queues another one.
				glib::idle_add_local_once(move || GraphsView(v).place_marks());
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.entry.connect_activate(move |e| {
			if let Some(v) = weak.upgrade() {
				GraphsView(v).enter(&e.text());
			}
		});
		let weak = Rc::downgrade(&v.0);
		v.check.connect_toggled(move |c| {
			if let Some(v) = weak.upgrade() {
				GraphsView(v).set_visible(c.is_active());
			}
		});
		v.add_pointer();
		for w in [v.entry.upcast_ref::<gtk::Widget>(), v.area.upcast_ref()] {
			let keys = super::keypad::controller();
			keys.set_propagation_phase(gtk::PropagationPhase::Capture);
			let weak = Rc::downgrade(&v.0);
			keys.connect_key_pressed(move |_, key, _, state| match weak.upgrade() {
				Some(v) => GraphsView(v).key(key, state),
				None => glib::Propagation::Proceed,
			});
			w.add_controller(keys);
		}
		v.reload();
		let shown = tab
			.doc
			.borrow()
			.pane(pane)
			.ok()
			.and_then(|p| p.app().ok())
			.is_some_and(|a| match a {
				App::Graphs(g) => g.entry_line,
				_ => true,
			});
		v.show_entry(shown, false);
		v
	}

	/// Re-read the page from the document and compile its functions again (a variable may have changed).
	pub fn reload(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let graphs = match tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => g,
			_ => return,
		};
		self.window.set(graphs.window.unwrap_or(Window::STANDARD));
		self.surface.set(graphs.surface);
		let old = std::mem::take(&mut *self.curves.borrow_mut());
		for c in &old {
			self.marks.remove(&c.label);
		}
		let curves: Vec<Curve> = graphs
			.functions
			.iter()
			.filter_map(|f| {
				let body = nspire_math::parse(&f.expr).ok()?;
				let colour = colour_of(f.colour);
				let label = MathView::new(
					nspire_math::parse(&format!("{}(x)={}", f.name, nspire_math::to_linear(&body)))
						.ok()
						.as_ref(),
				);
				let rgb = COLOURS.iter().find(|c| c.1 == f.colour).map_or(f.colour, |c| c.0);
				if rgb != 0 {
					label.add_css_class(&format!("graph-{rgb:06x}"));
				}
				label.set_visible(f.visible);
				self.marks.put(&label, 0.0, 0.0);
				Some(Curve {
					name: f.name.clone(),
					body,
					colour,
					visible: f.visible,
					compiled: None,
					anchor: f.label,
					label,
				})
			})
			.collect();
		*self.curves.borrow_mut() = curves;
		if self.current.get() > self.curves.borrow().len() {
			self.current.set(self.curves.borrow().len());
		}
		self.show_current();
		self.recompile(&tab);
		self.place_marks();
		self.area.queue_draw();
	}

	/// Compile every function on the CAS thread; the graph is drawn again when they arrive.
	fn recompile(&self, tab: &DocTab) {
		let generation = self.generation.get() + 1;
		self.generation.set(generation);
		let bodies: Vec<(String, MathNode)> = self
			.curves
			.borrow()
			.iter()
			.map(|c| (c.name.clone(), c.body.clone()))
			.collect();
		let settings = tab.doc.borrow().display_settings();
		let cas = tab.cas(self.pane.problem);
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let compiled = cas
				.call(move |c| {
					// The engine learns the functions too, as TI's Calculator sees them.
					for (name, body) in &bodies {
						let def = Definition::Function {
							params: vec!["x".into()],
							body: body.clone(),
						};
						let _ = c.define(name, def, &settings);
					}
					bodies
						.iter()
						.map(|(_, b)| compile(c, b, &settings).map(Arc::new))
						.collect::<Vec<_>>()
				})
				.await;
			let (Some(v), Some(compiled)) = (weak.upgrade().map(GraphsView), compiled) else {
				return;
			};
			if v.generation.get() != generation {
				return;
			}
			for (c, f) in v.curves.borrow_mut().iter_mut().zip(compiled) {
				c.compiled = f;
			}
			v.place_marks();
			v.area.queue_draw();
		});
	}

	fn viewport(&self) -> Viewport {
		Viewport {
			window: self.window.get(),
			width: f64::from(self.area.width().max(1)),
			height: f64::from(self.area.height().max(1)),
		}
	}

	/// Tick steps in x and y for the current size.
	fn steps(&self, vp: &Viewport) -> (f64, f64) {
		let w = vp.window;
		(
			nspire_plot::tick_step(w.xmax - w.xmin, vp.width / HANDHELD),
			nspire_plot::tick_step(w.ymax - w.ymin, vp.height / HANDHELD),
		)
	}

	fn draw(&self, cr: &gtk::cairo::Context, width: f64, height: f64) {
		let vp = Viewport {
			window: self.window.get(),
			width,
			height,
		};
		let w = vp.window;
		let fg = self.area.color();
		let set = |c: &gdk::RGBA| {
			cr.set_source_rgba(
				f64::from(c.red()),
				f64::from(c.green()),
				f64::from(c.blue()),
				f64::from(c.alpha()),
			)
		};
		// Axes through the origin, or along the nearer edge when the origin is outside the window.
		let (ox, oy) = vp.to_px(0.0f64.clamp(w.xmin, w.xmax), 0.0f64.clamp(w.ymin, w.ymax));
		let (ox, oy) = (ox.round() + 0.5, oy.round() + 0.5);
		set(&fg);
		cr.set_line_width(1.0);
		cr.move_to(0.0, oy);
		cr.line_to(width, oy);
		cr.move_to(ox, 0.0);
		cr.line_to(ox, height);
		let (sx, sy) = self.steps(&vp);
		let half = 2.0 * HANDHELD;
		for t in nspire_plot::ticks(w.xmin, w.xmax, sx) {
			let x = vp.to_px(t, 0.0).0.round() + 0.5;
			cr.move_to(x, oy - half);
			cr.line_to(x, oy + half);
		}
		for t in nspire_plot::ticks(w.ymin, w.ymax, sy) {
			let y = vp.to_px(0.0, t).1.round() + 0.5;
			cr.move_to(ox - half, y);
			cr.line_to(ox + half, y);
		}
		let _ = cr.stroke();
		// Arrowheads at the positive ends.
		let a = 3.0 * HANDHELD;
		cr.move_to(width, oy);
		cr.line_to(width - 2.0 * a, oy - a);
		cr.line_to(width - 2.0 * a, oy + a);
		cr.close_path();
		cr.move_to(ox, 0.0);
		cr.line_to(ox - a, 2.0 * a);
		cr.line_to(ox + a, 2.0 * a);
		cr.close_path();
		let _ = cr.fill();
		cr.set_line_width(HANDHELD);
		cr.set_line_join(gtk::cairo::LineJoin::Round);
		let limit = 4.0 * (width + height);
		for c in self.curves.borrow().iter().filter(|c| c.visible) {
			let Some(f) = c.compiled.clone() else {
				continue;
			};
			set(c.colour.as_ref().unwrap_or(&fg));
			for seg in nspire_plot::sample(|x| f.eval(x), &w, width as usize) {
				for (i, &(x, y)) in seg.iter().enumerate() {
					let (px, py) = vp.to_px(x, y);
					let py = py.clamp(-limit, limit);
					if i == 0 {
						cr.move_to(px, py);
					} else {
						cr.line_to(px, py);
					}
				}
			}
			let _ = cr.stroke();
		}
		if let (Tool::Box(Some((x0, y0))), Some((x1, y1))) = (self.tool.get(), self.pointer.get()) {
			set(&fg);
			cr.set_line_width(1.0);
			cr.set_dash(&[4.0, 3.0], 0.0);
			cr.rectangle(x0.min(x1) + 0.5, y0.min(y1) + 0.5, (x1 - x0).abs(), (y1 - y0).abs());
			let _ = cr.stroke();
		}
	}

	/// Put the end values, tick labels and function labels where TI shows them.
	fn place_marks(&self) {
		let vp = self.viewport();
		let w = vp.window;
		let (sx, sy) = self.steps(&vp);
		let (ox, oy) = vp.to_px(0.0f64.clamp(w.xmin, w.xmax), 0.0f64.clamp(w.ymin, w.ymax));
		let size = |l: &gtk::Widget| {
			(
				f64::from(l.measure(gtk::Orientation::Horizontal, -1).1),
				f64::from(l.measure(gtk::Orientation::Vertical, -1).1),
			)
		};
		let gap = 2.0 * HANDHELD;
		// xmin, xmax below the x axis at the ends; ymax, ymin left of the y axis at the ends; the steps beside the
		// first tick of each axis.
		let texts = [
			nspire_plot::end_label(w.xmin),
			nspire_plot::end_label(w.xmax),
			nspire_plot::end_label(w.ymax),
			nspire_plot::end_label(w.ymin),
			nspire_plot::number(sx, 6),
			nspire_plot::number(sy, 6),
		];
		for (i, (l, t)) in self.end_labels.iter().zip(texts).enumerate() {
			l.set_label(&t);
			let (lw, lh) = size(l.upcast_ref());
			let (x, y) = match i {
				0 => (0.0, oy + gap),
				1 => (vp.width - lw, oy + gap),
				2 => (ox - lw - gap, 0.0),
				3 => (ox - lw - gap, vp.height - lh),
				4 => (vp.to_px(sx, 0.0).0 - lw / 2.0, oy + gap),
				_ => (ox - lw - gap, vp.to_px(0.0, sy).1 - lh / 2.0),
			};
			self.marks.move_(
				l,
				x.clamp(0.0, (vp.width - lw).max(0.0)),
				y.clamp(0.0, (vp.height - lh).max(0.0)),
			);
		}
		// Each label hangs from its curve's point at t, so it follows a pan or zoom as in TI.
		let unit = vp.width / self.surface.get().map_or(32.0, |s| s[2]);
		for c in self.curves.borrow().iter() {
			let spot = c
				.compiled
				.as_ref()
				.zip(c.anchor)
				.filter(|_| c.visible)
				.map(|(f, [t, dx, dy])| (vp.to_px(t, f.eval(t)), dx, dy))
				.filter(|((_, py), ..)| py.is_finite());
			c.label.set_visible(spot.is_some());
			if let Some(((px, py), dx, dy)) = spot {
				let (lw, lh) = size(c.label.upcast_ref());
				let x = (px + dx * unit).clamp(0.0, (vp.width - lw).max(0.0));
				let y = (py - dy * unit).clamp(0.0, (vp.height - lh).max(0.0));
				self.marks.move_(&c.label, x, y);
			}
		}
	}

	/// The drawing's height over its width, as the page's axes have it.
	fn aspect(&self) -> f64 {
		self.surface.get().map_or(2.0 / 3.0, |s| s[3] / s[2])
	}

	/// The window shown.
	pub fn window(&self) -> Window {
		self.window.get()
	}

	/// Show `w` and store it in the page as one undo step.
	pub fn set_window(&self, w: Window) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetWindow(w),
		};
		tab.transaction("Window", vec![edit], Some(self.pane), true);
		self.reload();
	}

	/// Drag to pan; with Zoom – In, Out or Box a click zooms.
	fn add_pointer(&self) {
		let drag = gtk::GestureDrag::new();
		let start = Rc::new(Cell::new(Window::STANDARD));
		let weak = Rc::downgrade(&self.0);
		let s = start.clone();
		drag.connect_drag_begin(move |_, _, _| {
			if let Some(v) = weak.upgrade() {
				v.area.grab_focus();
				s.set(v.window.get());
			}
		});
		let weak = Rc::downgrade(&self.0);
		let s = start.clone();
		drag.connect_drag_update(move |_, dx, dy| {
			let Some(v) = weak.upgrade().map(GraphsView) else {
				return;
			};
			if v.tool.get() == Tool::Pointer {
				let vp = v.viewport();
				let w = s.get();
				v.window
					.set(w.pan(-dx / vp.width * (w.xmax - w.xmin), dy / vp.height * (w.ymax - w.ymin)));
				v.place_marks();
				v.area.queue_draw();
			}
		});
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_end(move |g, dx, dy| {
			let (Some(v), Some((x, y))) = (weak.upgrade().map(GraphsView), g.start_point()) else {
				return;
			};
			let moved = dx.hypot(dy) >= 4.0;
			match v.tool.get() {
				Tool::Pointer if moved => v.set_window(v.window.get()),
				Tool::Pointer => {}
				tool => v.click(tool, (x + dx, y + dy)),
			}
		});
		self.area.add_controller(drag);
		let motion = gtk::EventControllerMotion::new();
		let weak = Rc::downgrade(&self.0);
		motion.connect_motion(move |_, x, y| {
			if let Some(v) = weak.upgrade().filter(|v| matches!(v.tool.get(), Tool::Box(Some(_)))) {
				v.pointer.set(Some((x, y)));
				v.area.queue_draw();
			}
		});
		self.area.add_controller(motion);
	}

	/// A click with a zoom tool at widget point `at`.
	fn click(&self, tool: Tool, at: (f64, f64)) {
		let vp = self.viewport();
		let point = vp.from_px(at.0, at.1);
		match tool {
			Tool::Zoom(factor) => {
				self.set_tool(Tool::Pointer);
				self.set_window(self.window.get().zoom(factor, point));
			}
			Tool::Box(None) => {
				self.pointer.set(Some(at));
				self.tool.set(Tool::Box(Some(at)));
			}
			Tool::Box(Some(first)) => {
				self.set_tool(Tool::Pointer);
				if let Some(w) = Window::boxed(vp.from_px(first.0, first.1), point) {
					self.set_window(w);
				}
			}
			Tool::Pointer => {}
		}
	}

	fn set_tool(&self, tool: Tool) {
		self.tool.set(tool);
		self.pointer.set(None);
		self.area
			.set_cursor_from_name(Some(if tool == Tool::Pointer { "default" } else { "crosshair" }));
		self.area.queue_draw();
	}

	/// Zoom – Fit: y over what the shown functions take in the x range, one value per column.
	fn fit(&self) -> Window {
		let w = self.window.get();
		let columns = self.area.width().max(2);
		let curves = self.curves.borrow();
		let shown: Vec<_> = curves
			.iter()
			.filter(|c| c.visible)
			.filter_map(|c| c.compiled.clone())
			.collect();
		w.fit((0..=columns).flat_map(|i| {
			let x = w.xmin + (w.xmax - w.xmin) * f64::from(i) / f64::from(columns);
			shown.iter().map(move |f| f.eval(x))
		}))
	}

	/// Fill the entry line with the current function, or an empty one with the next free name.
	fn show_current(&self) {
		let curves = self.curves.borrow();
		let (name, text, visible) = match curves.get(self.current.get()) {
			Some(c) => (c.name.clone(), nspire_math::to_linear(&c.body), c.visible),
			None => (next_name(&curves), String::new(), false),
		};
		drop(curves);
		self.prompt.set_label(&format!("{name}(x)="));
		self.entry.set_text(&text);
		self.check
			.set_sensitive(self.current.get() < self.curves.borrow().len());
		if self.check.is_active() != visible {
			self.check.set_active(visible);
		}
	}

	/// Ctrl+G: show the entry line with a new function, or hide it.
	pub fn show_entry(&self, shown: bool, focus: bool) {
		if shown {
			self.current.set(self.curves.borrow().len());
			self.show_current();
		}
		self.entry_row.set_visible(shown);
		if focus {
			if shown {
				self.entry.grab_focus();
			} else {
				self.area.grab_focus();
			}
		}
	}

	/// Whether the entry line shows.
	pub fn entry_shown(&self) -> bool {
		self.entry_row.is_visible()
	}

	/// Give the keyboard to the page: the entry line when it shows.
	pub fn focus(&self) {
		if self.entry_shown() {
			self.entry.grab_focus();
		} else {
			self.area.grab_focus();
		}
	}

	fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		use gdk::Key;
		let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
		match key {
			Key::g | Key::G if ctrl => self.show_entry(!self.entry_shown(), true),
			Key::Escape if self.tool.get() != Tool::Pointer => self.set_tool(Tool::Pointer),
			Key::Up | Key::KP_Up if self.entry_shown() && !self.entry.move_vertically(true) => self.step(-1),
			Key::Down | Key::KP_Down if self.entry_shown() && !self.entry.move_vertically(false) => self.step(1),
			_ => return glib::Propagation::Proceed,
		}
		glib::Propagation::Stop
	}

	/// Up / Down in the entry line: the previous or next function, then the new one.
	fn step(&self, delta: isize) {
		let n = self.curves.borrow().len();
		let to = self.current.get().saturating_add_signed(delta).min(n);
		if to != self.current.get() {
			self.current.set(to);
			self.show_current();
		}
	}

	/// Enter: define the function in the entry line, then hide the line.
	fn enter(&self, text: &str) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		if tab.is_read_only() || text.trim().is_empty() {
			return;
		}
		let name = self.prompt.label().trim_end_matches("(x)=").to_owned();
		let expr = match nspire_math::parse(text) {
			Ok(e) => e,
			Err(e) => {
				if let Some(w) = tab.window() {
					super::dialogs::show_error(w.win.upcast_ref(), format!("Syntax error: {e}"));
				}
				return;
			}
		};
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetFunction { name, expr },
		};
		if tab.transaction(edit.label(), vec![edit], Some(self.pane), true) {
			self.reload();
			self.show_entry(false, true);
		}
	}

	/// The box beside the name: show or hide the function in the entry line.
	fn set_visible(&self, visible: bool) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let Some(name) = self
			.curves
			.borrow()
			.get(self.current.get())
			.filter(|c| c.visible != visible)
			.map(|c| c.name.clone())
		else {
			return;
		};
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::SetVisible { name, visible },
		};
		if tab.apply_from(edit, Some(self.pane)) {
			self.reload();
		}
	}

	/// A `win.graphs-menu` command.
	pub fn menu(&self, command: &str) {
		match command {
			"entry-line" => self.show_entry(!self.entry_shown(), true),
			"function" => self.show_entry(true, true),
			"window-settings" => {
				if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
					super::graphwindow::show(self, w.win.upcast_ref());
				}
			}
			"zoom-box" => self.set_tool(Tool::Box(None)),
			"zoom-in" => self.set_tool(Tool::Zoom(0.5)),
			"zoom-out" => self.set_tool(Tool::Zoom(2.0)),
			"zoom-standard" => self.set_window(Window::STANDARD),
			"zoom-quadrant-1" => self.set_window(Window::QUADRANT_1),
			"zoom-trig" => self.set_window(Window::trig(self.aspect())),
			"zoom-fit" => self.set_window(self.fit()),
			"zoom-square" => self.set_window(self.window.get().square(self.aspect())),
			"zoom-decimal" => self.set_window(Window::DECIMAL),
			_ => {}
		}
		if command.starts_with("zoom-") {
			self.area.grab_focus();
		}
	}

	/// For tests: a click on the drawing at graph point `(x, y)`, as the zoom tools take it.
	pub fn click_at(&self, x: f64, y: f64) {
		let at = self.viewport().to_px(x, y);
		self.click(self.tool.get(), at);
	}

	/// For tests: per function, its name, whether it is drawn and its value at `x`.
	pub fn values_at(&self, x: f64) -> Vec<(String, bool, Option<f64>)> {
		self.curves
			.borrow()
			.iter()
			.map(|c| (c.name.clone(), c.visible, c.compiled.as_ref().map(|f| f.eval(x))))
			.collect()
	}

	/// For tests: the end values and tick labels as shown.
	pub fn mark_texts(&self) -> Vec<String> {
		self.end_labels.iter().map(|l| l.label().to_string()).collect()
	}
}
