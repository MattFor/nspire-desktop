//! View ▸ 3D Graphing of a Graphs or Geometry page: the box with its axes and the graphs z1(x,y) to z99(x,y), drawn
//! with cairo. A drag turns the box; R turns it with the arrow keys, A turns it by itself, Z, Y, X and O look along
//! an axis or as at first, < and > step its size. The entry line works as on the 2D page. The points are computed on
//! the problem's CAS thread and kept, so a turn only projects and paints them. A turn is stored in the document when
//! it ends, as one undo step.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_cas::{Cas, Definition};
use nspire_doc::apps::{
	Body3d, Camera, ColourBy, Conditions, Edit3d, Format3d, Graph3d, Look3d, MAX_GRAPHS_3D, Met, Part3d, Space,
	Trace3d, View3d, coordinate_text, graph_settings, view_3d,
};
use nspire_doc::sym::{VarKind, Variable, same_name};
use nspire_doc::{Edit, PaneId};
use nspire_math::MathNode;
use nspire_plot::space::{Colouring, Item, Look, Mesh, Picture, Plane, Solid, picture};

use super::editor::{DocTab, WeakTab, action_menu};
use super::mathview::{MathEdit, MathView};
use super::surface::{self, Formula};
use super::{conditions, dialogs, threedwindow};
use crate::model::threedmenu;

/// Screen pixels in a handheld's pixel: the page is laid out at 150 %.
const HANDHELD: f64 = 1.5;

/// What one press of an arrow key turns, in radians (TI's step).
const TURN: f64 = 0.05;

/// How fast Auto Rotation turns, in radians a second.
const AUTO: f64 = 0.5;

/// Points of a page's graphs together: one graph at TI's finest. More would hold up the window at each redraw.
const POINTS: u32 = 200 * 200;

/// Points along a side of a graph while the box turns, and of all graphs together; more would drop frames.
const TURNING: (usize, usize) = (41, 2 * 41 * 41);

/// The range of t and of u that TI gives a new parametric graph.
const PARAMETERS: [[f64; 2]; 2] = [[0.0, std::f64::consts::TAU], [0.0, std::f64::consts::PI]];

/// What the pointer and the arrow keys do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
	/// Turns the box by a drag.
	Pointer,
	/// The arrow keys turn it.
	Rotate,
	/// It turns by itself.
	AutoRotation,
	/// Shift and the arrow keys move the plane of z Trace.
	Trace,
	/// A click hides or shows a graph; the hidden ones are drawn grey.
	HideShow,
	/// A click opens a graph's attributes.
	Attributes,
	/// A click opens a graph's conditions.
	Conditions,
}

/// A graph as the page draws it.
struct Shape {
	graph: Graph3d,
	/// What its conditions say now.
	met: Met,
	formula: Option<Formula>,
	mesh: Option<Mesh>,
	/// The mesh in the box, cut at the plane of z Trace.
	solids: [Solid; 2],
	/// A fine mesh with fewer points, painted while the box turns.
	coarse: Option<[Solid; 2]>,
	label: MathView,
}

/// The 3D view of a page.
#[derive(Clone)]
pub struct SpaceView(Rc<Inner>);

/// What stands in the entry line without Enter.
#[derive(Clone)]
pub(super) struct Typed {
	parametric: bool,
	/// The number of a graph that is there already; else the line has the next free one.
	slot: Option<u32>,
	rows: [String; 3],
	ranges: [[f64; 2]; 2],
}

/// The widgets and state of a [`SpaceView`].
pub struct Inner {
	/// Goes on the page.
	pub root: gtk::Overlay,
	/// The page's sliders.
	pub sliders: super::slider::Layer,
	/// The drawing.
	pub area: gtk::DrawingArea,
	entry_box: gtk::Box,
	/// Shows or hides the graph in the entry line.
	pub check: gtk::CheckButton,
	/// `z1(x,y)=`, or `xp1(t,u)=` and the two after it.
	pub prompts: [gtk::Label; 3],
	/// The entry line; a parametric graph has all three rows.
	pub entries: [MathEdit; 3],
	/// Opens 3D Plot Parameters.
	pub ranges_button: gtk::Button,
	parametric: Cell<bool>,
	/// The rows as the page has them.
	filled: RefCell<[String; 3]>,
	/// The ranges of t and u of the parametric graph in the entry line.
	ranges: Cell<[[f64; 2]; 2]>,
	/// `z=0.5` while tracing.
	pub readout: gtk::Label,
	labels: gtk::Box,
	tab: WeakTab,
	pane: PaneId,
	/// [`DocTab::app_number`] of the pane.
	number: Option<u64>,
	/// The page as the document has it.
	view: RefCell<View3d>,
	/// The camera on the screen; ahead of the document's during a turn.
	camera: Cell<Camera>,
	/// The height of the plane, while z Trace is on.
	plane: Cell<Option<f64>>,
	shapes: RefCell<Vec<Shape>>,
	tool: Cell<Tool>,
	dragging: Cell<bool>,
	slot: Cell<u32>,
	/// The name in the entry line was free when it was taken.
	fresh: Cell<bool>,
	/// The graph the last context menu or click was about, by name.
	chosen: RefCell<Option<String>>,
	generation: Cell<u64>,
}

impl std::ops::Deref for SpaceView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

impl SpaceView {
	/// The view of the page on `pane`; none for a page that lacks the objects of the 3D view.
	pub fn new(tab: &DocTab, pane: PaneId) -> Option<SpaceView> {
		let view = tab.doc.borrow().pane(pane).ok().and_then(|p| view_3d(p.element()))?;
		let area = gtk::DrawingArea::builder()
			.hexpand(true)
			.vexpand(true)
			.focusable(true)
			.build();
		area.update_property(&[gtk::accessible::Property::Label("3D graph")]);
		let check = gtk::CheckButton::new();
		check.set_tooltip_text(Some("Show or hide the graph"));
		let prompts = [(); 3].map(|()| gtk::Label::builder().xalign(1.0).build());
		let entries = ["Entry line", "y(t,u)", "z(t,u)"].map(|label| {
			let e = MathEdit::new();
			e.set_hexpand(true);
			e.set_editable(!tab.is_read_only());
			e.update_property(&[gtk::accessible::Property::Label(label)]);
			e
		});
		let rows = gtk::Grid::builder().column_spacing(6).row_spacing(2).build();
		for (i, (prompt, entry)) in (0..).zip(prompts.iter().zip(&entries)) {
			rows.attach(prompt, 0, i, 1, 1);
			rows.attach(entry, 1, i, 1, 1);
		}
		let ranges_button = gtk::Button::with_label("...");
		ranges_button.set_valign(gtk::Align::Center);
		ranges_button.set_tooltip_text(Some("3D Plot Parameters"));
		ranges_button.set_sensitive(!tab.is_read_only());
		let entry_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		entry_box.add_css_class("graphs-entry");
		entry_box.set_valign(gtk::Align::Start);
		entry_box.append(&check);
		entry_box.append(&rows);
		entry_box.append(&ranges_button);
		let readout = gtk::Label::new(None);
		readout.set_halign(gtk::Align::End);
		readout.set_valign(gtk::Align::End);
		readout.set_margin_end(40);
		readout.set_margin_bottom(12);
		readout.set_can_target(false);
		let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
		labels.set_halign(gtk::Align::Start);
		labels.set_valign(gtk::Align::Start);
		labels.set_margin_start(8);
		labels.set_margin_top(8);
		labels.set_can_target(false);
		let root = gtk::Overlay::new();
		root.set_child(Some(&area));
		root.add_overlay(&labels);
		root.add_overlay(&readout);
		root.add_overlay(&entry_box);
		super::graphs::add_css();
		add_css();
		let shown = tab.line_shown(pane).unwrap_or(view.entry_line);
		let v = SpaceView(Rc::new(Inner {
			sliders: super::slider::Layer::new(tab, pane, &root),
			root,
			area,
			entry_box,
			check,
			prompts,
			entries,
			ranges_button,
			parametric: Cell::new(false),
			ranges: Cell::new(PARAMETERS),
			readout,
			labels,
			tab: tab.downgrade(),
			pane,
			number: tab.app_number(pane),
			camera: Cell::new(view.camera),
			plane: Cell::new(None),
			view: RefCell::new(view),
			shapes: RefCell::default(),
			tool: Cell::new(Tool::Pointer),
			dragging: Cell::new(false),
			slot: Cell::new(1),
			fresh: Cell::new(false),
			filled: RefCell::default(),
			chosen: RefCell::default(),
			generation: Cell::new(0),
		}));
		v.connect();
		v.reload();
		v.show_entry(shown, false);
		let typed = v.number.and_then(|n| tab.space_lines.borrow().get(&n).cloned());
		if let Some(typed) = typed.filter(|_| shown) {
			v.parametric.set(typed.parametric);
			match typed.slot {
				Some(slot) => {
					v.slot.set(slot);
					v.fresh.set(false);
				}
				None => v.next_free(),
			}
			v.show_current(false);
			v.ranges.set(typed.ranges);
			v.entries.iter().zip(&typed.rows).for_each(|(e, t)| e.set_text(t));
		}
		// A page saved while tracing opens with the plane.
		let trace = v.view.borrow().trace;
		if trace.active {
			v.tool.set(Tool::Trace);
			v.plane.set(Some(trace.z));
			v.show_readout();
			v.cut();
		}
		Some(v)
	}

	/// A handler's way back to the view.
	fn weak(&self) -> Weak<Inner> {
		Rc::downgrade(&self.0)
	}

	fn connect(&self) {
		let weak = self.weak();
		self.area.set_draw_func(move |area, cr, w, h| {
			if let Some(v) = weak.upgrade().map(SpaceView) {
				let p = v.picture(f64::from(w), f64::from(h));
				if let Some(c) = own_background(&v.view.borrow()) {
					let part = |s: u32| f64::from((c >> s) & 0xFF) / 255.0;
					cr.set_source_rgb(part(16), part(8), part(0));
					let _ = cr.paint();
				}
				paint(cr, &p, &area.color());
			}
		});
		for (i, entry) in self.entries.iter().enumerate() {
			let weak = self.weak();
			entry.connect_activate(move |_| {
				if let Some(v) = weak.upgrade().map(SpaceView) {
					v.enter(i);
				}
			});
		}
		let weak = self.weak();
		self.ranges_button.connect_clicked(move |_| {
			if let Some(v) = weak.upgrade().map(SpaceView)
				&& let Some(w) = v.tab.upgrade().and_then(|t| t.window())
			{
				v.dialog("parameters", w.win.upcast_ref(), v.current());
			}
		});
		let weak = self.weak();
		self.check.connect_toggled(move |c| {
			if let Some(v) = weak.upgrade().map(SpaceView) {
				let shown = v.current().map(|g| (g.visible, g.name));
				if let Some((_, name)) = shown.filter(|(visible, _)| *visible != c.is_active()) {
					v.edit(Edit3d::SetVisible {
						name,
						visible: c.is_active(),
					});
				}
			}
		});
		let entries = self.entries.iter().map(|e| e.upcast_ref::<gtk::Widget>());
		for w in entries.chain([self.area.upcast_ref()]) {
			let keys = super::keypad::controller();
			keys.set_propagation_phase(gtk::PropagationPhase::Capture);
			let weak = self.weak();
			let on_page = w.is::<gtk::DrawingArea>();
			keys.connect_key_pressed(move |_, key, _, state| match weak.upgrade().map(SpaceView) {
				Some(v) if v.key(key, state, on_page) => glib::Propagation::Stop,
				_ => glib::Propagation::Proceed,
			});
			w.add_controller(keys);
		}
		self.connect_drag();
		let click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
		let weak = self.weak();
		click.connect_pressed(move |_, _, x, y| {
			if let Some(v) = weak.upgrade().map(SpaceView) {
				v.context_menu(x, y);
			}
		});
		self.area.add_controller(click);
	}

	/// A drag turns the box: half a turn across the whole page, and half a turn up it (as TI).
	fn connect_drag(&self) {
		let drag = gtk::GestureDrag::new();
		let start = Rc::new(Cell::new(self.camera.get()));
		let (weak, s) = (self.weak(), start.clone());
		drag.connect_drag_begin(move |_, _, _| {
			if let Some(v) = weak.upgrade().map(SpaceView) {
				v.area.grab_focus();
				if v.tool.get() == Tool::AutoRotation {
					v.set_tool(Tool::Pointer);
				}
				s.set(v.camera.get());
			}
		});
		let (weak, s) = (self.weak(), start);
		drag.connect_drag_update(move |_, dx, dy| {
			let picks = |v: &SpaceView| matches!(v.tool.get(), Tool::HideShow | Tool::Attributes | Tool::Conditions);
			let Some(v) = weak.upgrade().map(SpaceView).filter(|v| !picks(v)) else {
				return;
			};
			let (w, h) = (f64::from(v.area.width().max(1)), f64::from(v.area.height().max(1)));
			let from = s.get();
			v.dragging.set(true);
			v.look(Camera {
				theta: from.theta - dx / w * std::f64::consts::PI,
				phi: from.phi - dy / h * std::f64::consts::PI,
				..from
			});
		});
		let weak = self.weak();
		drag.connect_drag_end(move |g, dx, dy| {
			let (Some(v), Some((x, y))) = (weak.upgrade().map(SpaceView), g.start_point()) else {
				return;
			};
			v.dragging.set(false);
			v.area.queue_draw();
			v.store_camera();
			let Some(name) = v.graph_at(x + dx, y + dy) else {
				return;
			};
			match v.tool.get() {
				Tool::HideShow => {
					let visible = v.graph(&name).is_some_and(|g| g.visible);
					v.edit(Edit3d::SetVisible {
						name,
						visible: !visible,
					});
				}
				tool @ (Tool::Attributes | Tool::Conditions) => {
					*v.chosen.borrow_mut() = Some(name);
					v.set_tool(Tool::Pointer);
					v.menu(if tool == Tool::Attributes {
						"attributes"
					} else {
						"conditions"
					});
				}
				_ => {}
			}
		});
		self.area.add_controller(drag);
		// A double click on a graph shows it in the entry line.
		let click = gtk::GestureClick::new();
		let weak = self.weak();
		click.connect_pressed(move |_, n, x, y| {
			if let Some(v) = weak.upgrade().map(SpaceView).filter(|_| n == 2)
				&& let Some(name) = v.graph_at(x, y)
			{
				v.edit_relation(&name);
			}
		});
		self.area.add_controller(click);
	}

	/// Reads the page from the document again and computes its graphs (a variable may have changed).
	pub fn reload(&self) {
		self.read(true);
	}

	/// Reads the page from the document again; `compute` also the graphs that did not change.
	fn read(&self, compute: bool) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let Some(view) = tab.doc.borrow().pane(self.pane).ok().and_then(|p| view_3d(p.element())) else {
			return;
		};
		// The document's camera, unless only the screen's moved on.
		if view.camera != self.view.borrow().camera {
			self.camera.set(view.camera);
		}
		let mut old = self.shapes.take();
		for s in &old {
			self.labels.remove(&s.label);
		}
		let same_box = self.view.borrow().space == view.space;
		let conditions: Vec<_> = view.graphs.iter().map(|g| &g.conditions).collect();
		let met = Conditions::met(&conditions, &self.variables());
		let shapes = view.graphs.iter().zip(met).map(|(graph, met)| {
			let formula = formula(&graph.body);
			let label = MathView::new(formula.as_ref().and_then(|f| label(&graph.name, f)).as_ref());
			label.set_visible(graph.label && graph.visible && met.shown);
			self.labels.append(&label);
			// What was drawn stays until its new points arrive.
			let kept = old
				.iter()
				.position(|s| {
					same_box
						&& s.graph.name == graph.name
						&& s.formula == formula
						&& s.graph.look.resolution == graph.look.resolution
				})
				.map(|i| old.swap_remove(i));
			let (mesh, solids, coarse) = kept.map_or_else(Default::default, |s| (s.mesh, s.solids, s.coarse));
			Shape {
				graph: graph.clone(),
				met,
				formula,
				mesh,
				solids,
				coarse,
				label,
			}
		});
		let shapes: Vec<Shape> = shapes.collect();
		let ink = own_background(&view).map(|c| if is_light(c) { "threed-black" } else { "threed-white" });
		for w in [
			self.area.upcast_ref::<gtk::Widget>(),
			self.labels.upcast_ref(),
			self.readout.upcast_ref(),
		] {
			for class in ["threed-black", "threed-white"] {
				if ink == Some(class) {
					w.add_css_class(class)
				} else {
					w.remove_css_class(class)
				}
			}
		}
		// A graph can use another, so one that is new, changed or gone computes them all.
		let same = old.is_empty() && shapes.iter().all(|s| s.mesh.is_some());
		*self.shapes.borrow_mut() = shapes;
		*self.view.borrow_mut() = view;
		self.show_current(true);
		self.sliders.reload();
		if compute || !same {
			self.compute(&tab);
		}
		self.area.queue_draw();
	}

	/// Computes the points of every graph on the CAS thread; the page is drawn again when they arrive.
	pub(super) fn compute(&self, tab: &DocTab) {
		let generation = self.generation.get() + 1;
		self.generation.set(generation);
		let shapes = self.shapes.borrow();
		let resolutions: Vec<_> = shapes.iter().map(|s| s.graph.look.resolution).collect();
		let jobs: Vec<_> = shapes
			.iter()
			.zip(affordable(&resolutions))
			.map(|(s, resolution)| (s.graph.name.clone(), s.formula.clone(), resolution))
			.collect();
		drop(shapes);
		if jobs.is_empty() {
			return;
		}
		let settings = graph_settings(&tab.doc.borrow());
		let space = self.view.borrow().space;
		let cas = tab.cas(self.pane.problem);
		let weak = self.weak();
		glib::spawn_future_local(async move {
			let meshes = cas
				.call(move |c| {
					// The engine learns the functions, so one graph can use another.
					for (name, formula, _) in &jobs {
						for (name, params, body) in formula.iter().flat_map(|f| functions(name, f)) {
							let params = params.map(Into::into).to_vec();
							let _ = c.define(&name, Definition::Function { params, body }, &settings);
						}
					}
					let mesh = |(_, formula, resolution): &(_, Option<Formula>, _)| {
						surface::points(c, formula.as_ref()?, &space, *resolution, &settings)
					};
					jobs.iter().map(mesh).collect::<Vec<_>>()
				})
				.await;
			let (Some(v), Some(meshes)) = (weak.upgrade().map(SpaceView), meshes) else {
				return;
			};
			if v.generation.get() == generation {
				for (s, mesh) in v.shapes.borrow_mut().iter_mut().zip(meshes) {
					s.mesh = mesh;
				}
				v.cut();
			}
		});
	}

	/// Cuts the graphs to the box, and at the plane of z Trace.
	fn cut(&self) {
		let (space, plane) = (self.view.borrow().space, self.plane.get());
		let mut shapes = self.shapes.borrow_mut();
		let side = (TURNING.1 / shapes.len().max(1)).isqrt().clamp(2, TURNING.0);
		for s in shapes.iter_mut() {
			s.solids = s
				.mesh
				.as_ref()
				.map_or_else(Default::default, |m| m.solids(&space, plane));
			let coarse = s.mesh.as_ref().and_then(|m| m.coarser(side));
			s.coarse = coarse.map(|m| m.solids(&space, plane));
		}
		self.area.queue_draw();
	}

	/// What the page shows on an area of `width` × `height` pixels.
	fn picture(&self, width: f64, height: f64) -> Picture {
		let view = self.view.borrow();
		let shapes = self.shapes.borrow();
		let hidden = self.tool.get() == Tool::HideShow;
		let dark = super::graphs::is_dark(&self.area.color());
		// A hidden graph keeps its place in the list, so a painted item still names its graph.
		let nothing = Look {
			fill: None,
			wire: None,
			opacity: 0.0,
			shading: 0.0,
		};
		let grey = Look {
			fill: Some(Colouring::Sides {
				top: 0x80_8080,
				bottom: 0x80_8080,
			}),
			wire: Some(0x80_8080),
			opacity: 0.2,
			..nothing
		};
		let turning = self.tool.get() == Tool::AutoRotation || self.dragging.get();
		let surfaces: Vec<_> = shapes
			.iter()
			.map(|s| {
				let look = match (s.graph.visible && s.met.shown, hidden) {
					(true, _) => {
						let (own, met) = (s.graph.look, s.met);
						let look = Look3d {
							wire: met.line.unwrap_or(own.wire),
							top: met.fill.unwrap_or(own.top),
							bottom: met.fill.unwrap_or(own.bottom),
							// A colour from a condition is one colour.
							colouring: met.fill.map_or(own.colouring, |_| ColourBy::Side),
							..own
						};
						paint_of(&look, dark)
					}
					(false, true) => grey,
					(false, false) => nothing,
				};
				(s.coarse.as_ref().filter(|_| turning).unwrap_or(&s.solids), look)
			})
			.collect();
		let trace = view.trace;
		let plane = self.plane.get().map(|z| Plane {
			z,
			colour: nspire_plot::page_colour(trace.colour, dark),
			opacity: 1.0 - f64::from(trace.transparency) / 100.0,
		});
		let camera = self.camera.get().view(width, height);
		picture(&camera, &view.space, view.show, &surfaces, plane, HANDHELD)
	}

	/// Applies an edit of this page as one undo step.
	fn edit(&self, edit: Edit3d) -> bool {
		self.edits(vec![edit])
	}

	fn edits(&self, mut edits: Vec<Edit3d>) -> bool {
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return false;
		};
		// A turn that is not stored yet belongs to this step; the page is read again after it.
		let camera = self.camera.get();
		if camera != self.view.borrow().camera && !edits.iter().any(|e| matches!(e, Edit3d::SetCamera(_))) {
			edits.push(Edit3d::SetCamera(camera));
		}
		let edits = edits
			.into_iter()
			.map(|edit| Edit::Graphs3d { pane: self.pane, edit })
			.collect();
		let done = tab.transaction("3D Graph", edits, Some(self.pane), true);
		if done {
			self.read(false);
			self.camera.set(self.view.borrow().camera);
			// The View menu names its items after what shows.
			if let Some(w) = tab.window() {
				w.update_actions();
			}
		}
		done
	}

	/// Shows the box from `camera` without storing it.
	fn look(&self, camera: Camera) {
		self.camera.set(camera);
		self.area.queue_draw();
	}

	/// Stores the camera, when a turn or a zoom moved it.
	pub fn store_camera(&self) {
		// A read-only page turns too, on the screen alone. Auto Rotation is stored where it ends: a step for each
		// place it passes would leave Undo nothing else to take back.
		if self.tool.get() == Tool::AutoRotation || self.tab.upgrade().is_none_or(|t| t.is_read_only()) {
			return;
		}
		let camera = self.camera.get();
		if camera != self.view.borrow().camera && !self.edit(Edit3d::SetCamera(camera)) {
			self.look(self.view.borrow().camera);
		}
	}

	/// Changes the tool; the turn or trace before it is stored.
	fn set_tool(&self, tool: Tool) {
		let before = self.tool.replace(tool);
		self.store_camera();
		if before == Tool::Trace && tool != Tool::Trace {
			self.store_trace();
		}
		match tool {
			Tool::Trace => {
				self.plane.set(Some(self.view.borrow().trace.z));
				self.cut();
			}
			Tool::AutoRotation if before != Tool::AutoRotation => self.start_rotation(),
			_ => {}
		}
		self.show_readout();
		if tool != Tool::Pointer {
			self.show_entry(false, true);
		}
		self.area.queue_draw();
	}

	fn start_rotation(&self) {
		let weak = self.weak();
		let last = Cell::new(None);
		self.area.add_tick_callback(move |_, clock| {
			let Some(v) = weak
				.upgrade()
				.map(SpaceView)
				.filter(|v| v.tool.get() == Tool::AutoRotation)
			else {
				return glib::ControlFlow::Break;
			};
			let now = clock.frame_time();
			let passed = (now - last.replace(Some(now)).unwrap_or(now)) as f64 / 1e6;
			let c = v.camera.get();
			// A page that was not drawn for a while goes on where it was.
			v.look(Camera {
				theta: c.theta - AUTO * passed.min(0.1),
				..c
			});
			glib::ControlFlow::Continue
		});
	}

	fn show_readout(&self) {
		let text = self
			.plane
			.get()
			.zip(self.tab.upgrade())
			.map(|(z, t)| format!("z={}", coordinate_text(z, graph_settings(&t.doc.borrow()).digits)));
		self.readout.set_visible(text.is_some());
		self.readout.set_label(text.as_deref().unwrap_or_default());
	}

	/// Moves the plane of z Trace by `steps` of Trace Setup, within the box.
	fn move_plane(&self, steps: f64) {
		let view = self.view.borrow();
		let (low, high) = (view.space.min[2], view.space.max[2]);
		let step = (high - low) / f64::from(view.trace.steps);
		drop(view);
		if let Some(z) = self.plane.get() {
			// Whole steps from the bottom: ten times 0.1 is 1.
			let at = ((z - low) / step + steps).round() * step + low;
			let z = if at.abs() < step * 1e-9 { 0.0 } else { at };
			self.plane.set(Some(z.clamp(low, high)));
			self.show_readout();
			self.cut();
		}
	}

	/// Ends z Trace; the document keeps its height.
	fn store_trace(&self) {
		if let Some(z) = self.plane.take() {
			let trace = self.view.borrow().trace;
			let now = Trace3d {
				active: false,
				z,
				..trace
			};
			if now != trace {
				self.edit(Edit3d::SetTrace(now));
			}
			self.cut();
		}
	}

	/// The graph drawn at a point of the page.
	fn graph_at(&self, x: f64, y: f64) -> Option<String> {
		let p = self.picture(f64::from(self.area.width()), f64::from(self.area.height()));
		let shapes = self.shapes.borrow();
		shapes.get(p.graph_at([x, y])?).map(|s| s.graph.name.clone())
	}

	fn graph(&self, name: &str) -> Option<Graph3d> {
		let view = self.view.borrow();
		view.graphs.iter().find(|g| g.name.eq_ignore_ascii_case(name)).cloned()
	}

	/// The graph a context menu's item is about.
	fn chosen(&self) -> Option<Graph3d> {
		self.chosen.borrow().as_deref().and_then(|n| self.graph(n))
	}

	fn context_menu(&self, x: f64, y: f64) {
		self.area.grab_focus();
		let name = self.graph_at(x, y);
		let graph = name.as_deref().and_then(|n| self.graph(n));
		*self.chosen.borrow_mut() = name;
		let items = graph.map_or_else(
			|| threedmenu::PAGE.to_vec(),
			|g| threedmenu::graph(g.label, matches!(g.body, Body3d::Parametric { .. })),
		);
		let menu = gtk::PopoverMenu::from_model(Some(&action_menu(&items, &|_| "threed-menu".into())));
		menu.set_parent(&self.area);
		menu.set_has_arrow(false);
		menu.set_halign(gtk::Align::Start);
		menu.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
		// Not during the signal: the item's action still needs the menu's place in the window.
		menu.connect_closed(|m| {
			let m = m.clone();
			glib::idle_add_local_once(move || super::take_off(&m));
		});
		menu.popup();
	}

	/// The document tools of the page.
	pub fn tools(&self) -> gio::Menu {
		let view = self.view.borrow();
		let command = |_: &str| "threed-menu".to_owned();
		let view_items = threedmenu::view(view.show, self.entry_shown(), self.camera.get().perspective);
		let sub = gio::MenuItem::new_submenu(Some("View"), &action_menu(&view_items, &command));
		let m = gio::Menu::new();
		let section = gio::Menu::new();
		let mut n = 0;
		let mut add = |item: &gio::MenuItem| {
			item.set_attribute_value("key", Some(&crate::model::calcmenu::key(n).to_string().to_variant()));
			section.append_item(item);
			n += 1;
		};
		let top = |i: &crate::model::calcmenu::Item| match i {
			crate::model::calcmenu::Item::Sub(label, items) => {
				Some(gio::MenuItem::new_submenu(Some(label), &action_menu(items, &command)))
			}
			_ => None,
		};
		threedmenu::FIRST.iter().filter_map(top).for_each(|i| add(&i));
		add(&sub);
		threedmenu::REST.iter().filter_map(top).for_each(|i| add(&i));
		m.append_section(None, &section);
		m
	}

	/// A `win.threed-menu` command.
	pub fn menu(&self, command: &str) {
		let part = |part: Part3d, shown: bool| {
			self.edit(Edit3d::SetPart(part, !shown));
		};
		let show = self.view.borrow().show;
		let window = self.tab.upgrade().and_then(|t| t.window());
		let chosen = self.chosen();
		match command {
			"pointer" => self.set_tool(Tool::Pointer),
			"rotate" => self.set_tool(Tool::Rotate),
			"auto-rotation" => self.set_tool(Tool::AutoRotation),
			"hide-show" => self.set_tool(Tool::HideShow),
			"pick-attributes" => self.set_tool(Tool::Attributes),
			"pick-conditions" => self.set_tool(Tool::Conditions),
			"z-trace" => self.set_tool(Tool::Trace),
			"box" => part(Part3d::Frame, show.frame),
			"axes" => part(Part3d::Axes, show.axes),
			"legend" => part(Part3d::Legend, show.legend),
			"end-values" => part(Part3d::Ends, show.ends),
			"entry-line" => self.show_entry(!self.entry_shown(), true),
			"function" | "parametric" => {
				self.parametric.set(command == "parametric");
				self.show_entry(true, true);
			}
			"projection" => {
				let c = self.camera.get();
				self.look(Camera {
					perspective: !c.perspective,
					..c
				});
				self.store_camera();
			}
			"shrink" | "magnify" => {
				let mut c = self.camera.get();
				if command == "shrink" {
					c.shrink()
				} else {
					c.magnify()
				}
				self.look(c);
				self.store_camera();
			}
			"view-x" | "view-y" | "view-z" | "view-o" => {
				let c = self.camera.get();
				let (theta, phi) = (Camera::STANDARD.theta, Camera::STANDARD.phi);
				self.look(match command {
					"view-x" => c.along(0),
					"view-y" => c.along(1),
					"view-z" => c.along(2),
					_ => Camera { theta, phi, ..c },
				});
				self.store_camera();
			}
			"insert-slider" => self.sliders.insert(),
			"settings" => {
				if let Some(tab) = self.tab.upgrade() {
					super::docsettings::show_graphs(&tab);
				}
			}
			"graphing" | "plane-geometry" => {
				self.set_tool(Tool::Pointer);
				self.flush();
				if let Some(tab) = self.tab.upgrade() {
					let graphing = command == "graphing";
					// The next view shows its entry line as the document has it.
					tab.keep_shown(self.pane, None);
					let edit = Edit::Graphs3d {
						pane: self.pane,
						edit: Edit3d::Leave { graphing },
					};
					let label = if graphing { "Graphing" } else { "Plane Geometry" };
					tab.transaction(label, vec![edit], None, true);
				}
			}
			"label" => {
				if let Some(g) = chosen {
					self.edit(Edit3d::SetLabel {
						name: g.name,
						shown: !g.label,
					});
				}
			}
			"hide" => {
				if let Some(g) = chosen {
					self.edit(Edit3d::SetVisible {
						name: g.name,
						visible: false,
					});
				}
			}
			"delete" => {
				if let Some(g) = chosen {
					self.edit(Edit3d::Delete(g.name));
				}
			}
			"edit" => {
				if let Some(g) = chosen {
					self.edit_relation(&g.name);
				}
			}
			"delete-all" => self.delete_all(),
			_ => {
				if let Some(w) = window {
					self.dialog(command, w.win.upcast_ref(), chosen);
				}
			}
		}
	}

	/// The items that open a dialog.
	fn dialog(&self, command: &str, parent: &gtk::Window, chosen: Option<Graph3d>) {
		let v = self.clone();
		match command {
			"range-settings" => {
				let (space, camera) = (self.view.borrow().space, self.camera.get());
				threedwindow::range(parent, space, camera, move |space, camera| {
					v.look(camera);
					v.edits(vec![Edit3d::SetSpace(space), Edit3d::SetCamera(camera)])
				});
			}
			"aspect-ratio" => {
				let space = self.view.borrow().space;
				threedwindow::aspect(parent, space.aspect, move |aspect| {
					v.edit(Edit3d::SetSpace(Space { aspect, ..space }))
				});
			}
			"background" => {
				let now = self.view.borrow().background;
				threedwindow::background(parent, now, move |c| v.edit(Edit3d::SetBackground(c)));
			}
			"trace-setup" => {
				let trace = self.view.borrow().trace;
				threedwindow::trace(parent, trace, move |trace| v.edit(Edit3d::SetTrace(trace)));
			}
			"parameters" => {
				let graph = chosen.map(|g| g.name);
				threedwindow::parameters(parent, self.ranges_of(graph.as_deref()), move |ranges| match &graph {
					Some(name) => v.edit(Edit3d::SetRanges {
						name: name.clone(),
						ranges,
					}),
					// A graph that is not drawn yet takes them with Enter.
					None => {
						v.ranges.set(ranges);
						true
					}
				});
			}
			"conditions" => {
				if let Some(g) = chosen {
					conditions::show(parent, &g.conditions, move |conditions| {
						let name = g.name.clone();
						v.edit(Edit3d::SetConditions { name, conditions })
					});
				}
			}
			"attributes" | "colours" => {
				let Some(g) = chosen else {
					return;
				};
				let name = g.name.clone();
				let set = move |look: Look3d| {
					v.edit(Edit3d::SetLook {
						name: name.clone(),
						look,
					})
				};
				if command == "attributes" {
					threedwindow::attributes(parent, &g.name, g.look, set);
				} else {
					threedwindow::colours(parent, g.look, set);
				}
			}
			_ => {}
		}
	}

	/// Actions ▸ Delete all, after TI's question.
	fn delete_all(&self) {
		let Some(w) = self.tab.upgrade().and_then(|t| t.window()) else {
			return;
		};
		let (v, win) = (self.clone(), w.win.clone());
		glib::spawn_future_local(async move {
			let question = "Are you sure you want to delete everything?";
			if dialogs::ask(&win, "Delete all", question, &["Yes", "No"], 0).await == Some(0) {
				let names: Vec<_> = v
					.view
					.borrow()
					.graphs
					.iter()
					.map(|g| Edit3d::Delete(g.name.clone()))
					.collect();
				if !names.is_empty() {
					v.edits(names);
				}
			}
		});
	}

	/// The ranges of a parametric graph; without one, of the entry line.
	fn ranges_of(&self, name: Option<&str>) -> [[f64; 2]; 2] {
		match name.and_then(|n| self.graph(n)).map(|g| g.body) {
			Some(Body3d::Parametric { ranges, .. }) => ranges,
			_ => self.ranges.get(),
		}
	}

	/// The first name of the graph in the entry line.
	fn name(&self, slot: u32) -> String {
		format!("{}{slot}", if self.parametric.get() { "xp" } else { "z" })
	}

	/// Whether the entry line can show the variable: a function of its parameters.
	fn takes(&self, v: &Variable) -> bool {
		let params = if self.parametric.get() { "t,u" } else { "x,y" };
		v.kind == VarKind::Function && v.params.as_deref() == Some(params)
	}

	/// The functions the entry line defines at `slot`.
	fn names(&self, slot: u32) -> Vec<String> {
		let axes: &[&str] = if self.parametric.get() {
			&["xp", "yp", "zp"]
		} else {
			&["z"]
		};
		axes.iter().map(|axis| format!("{axis}{slot}")).collect()
	}

	fn variables(&self) -> Vec<Variable> {
		let tab = self.tab.upgrade();
		tab.and_then(|t| Some(t.doc.borrow().problem(self.pane.problem).ok()?.variables()))
			.unwrap_or_default()
	}

	/// The problem's functions with the entry line's names, for a page that does not draw them.
	fn defined(&self) -> [String; 3] {
		let variables = self.variables();
		let mut names = self.names(self.slot.get()).into_iter();
		std::array::from_fn(|_| {
			let name = names.next()?;
			let v = variables.iter().find(|v| same_name(&v.name, &name))?;
			self.takes(v).then(|| v.value.clone())
		})
		.map(Option::unwrap_or_default)
	}

	/// The graph in the entry line.
	fn current(&self) -> Option<Graph3d> {
		self.graph(&self.name(self.slot.get()))
	}

	/// Fills the entry line with its graph, or leaves it empty for a new one. `keep` leaves typed text alone.
	fn show_current(&self, keep: bool) {
		// Something else took the new line's name meanwhile: the next free one gets the typed text.
		let taken =
			keep && self.fresh.get() && self.current().is_none() && !self.is_free(self.slot.get(), &self.variables());
		if taken {
			self.next_free();
		}
		let (slot, parametric) = (self.slot.get(), self.parametric.get());
		let prompts = if parametric {
			["x", "y", "z"].map(|axis| format!("{axis}p{slot}(t,u)="))
		} else {
			[format!("z{slot}(x,y)="), String::new(), String::new()]
		};
		let current = self.current();
		self.ranges_button.set_visible(parametric);
		if let Some(Body3d::Parametric { ranges, .. }) = current.as_ref().map(|g| &g.body) {
			self.ranges.set(*ranges);
		}
		if taken {
			self.prompts.iter().zip(&prompts).for_each(|(l, p)| l.set_label(p));
		} else if !(keep && self.prompts[0].label() == prompts[0]) {
			let exprs = match current.as_ref().map(|g| &g.body) {
				Some(Body3d::Parametric { exprs, .. }) => exprs.clone(),
				Some(Body3d::Function(expr)) => [expr.clone(), String::new(), String::new()],
				None => {
					self.ranges.set(PARAMETERS);
					self.defined()
				}
			};
			for (i, (prompt, expr)) in prompts.iter().zip(&exprs).enumerate() {
				self.prompts[i].set_label(prompt);
				self.prompts[i].set_visible(i == 0 || parametric);
				self.entries[i].set_visible(i == 0 || parametric);
				let body = nspire_math::parse(expr).ok();
				self.entries[i].set_text(&body.map(|b| nspire_math::to_linear(&b)).unwrap_or_default());
			}
			self.filled.replace(self.rows());
		}
		let editable = self.tab.upgrade().is_some_and(|t| !t.is_read_only());
		let visible = current.as_ref().is_some_and(|g| g.visible);
		self.check.set_sensitive(editable && current.is_some());
		if self.check.is_active() != visible {
			self.check.set_active(visible);
		}
	}

	fn rows(&self) -> [String; 3] {
		std::array::from_fn(|i| self.entries[i].text())
	}

	/// Keep what is typed for the view that shows this page next.
	pub fn keep_line(&self) {
		let (Some(tab), Some(number)) = (self.tab.upgrade(), self.number) else {
			return;
		};
		let (rows, filled) = (self.rows(), self.filled.borrow());
		let typed = rows
			.iter()
			.zip(filled.iter())
			.any(|(r, f)| !r.trim().is_empty() && r != f);
		let mut lines = tab.space_lines.borrow_mut();
		lines.remove(&number);
		if typed && self.entry_shown() {
			let typed = Typed {
				parametric: self.parametric.get(),
				slot: (!self.fresh.get()).then(|| self.slot.get()),
				rows,
				ranges: self.ranges.get(),
			};
			lines.insert(number, typed);
		}
	}

	/// Whether the name at `slot` is free in the whole problem.
	fn is_free(&self, slot: u32, variables: &[Variable]) -> bool {
		let used = |name: &String| variables.iter().any(|v| same_name(&v.name, name));
		self.graph(&self.name(slot)).is_none() && !self.names(slot).iter().any(used)
	}

	/// Goes to the first name that is free in the whole problem.
	fn next_free(&self) {
		let variables = self.variables();
		let free = (1..=MAX_GRAPHS_3D).find(|n| self.is_free(*n, &variables));
		self.slot.set(free.unwrap_or(1));
		self.fresh.set(free.is_some());
	}

	/// Shows the entry line with a new name, or hides it.
	pub fn show_entry(&self, shown: bool, focus: bool) {
		if shown {
			self.next_free();
			self.show_current(false);
		}
		self.reveal_entry(shown, focus);
	}

	fn reveal_entry(&self, shown: bool, focus: bool) {
		self.entry_box.set_visible(shown);
		if let Some(tab) = self.tab.upgrade() {
			tab.keep_shown(self.pane, Some(shown));
			if let Some(w) = tab.window().filter(|_| focus) {
				w.update_actions();
			}
		}
		if focus {
			self.focus();
		}
	}

	fn edit_relation(&self, name: &str) {
		let digits = name.trim_start_matches(|c: char| !c.is_ascii_digit());
		if let Ok(n) = digits.parse() {
			self.set_tool(Tool::Pointer);
			self.parametric.set(!name.starts_with(['z', 'Z']));
			self.slot.set(n);
			self.fresh.set(false);
			self.show_current(false);
			self.reveal_entry(true, true);
		}
	}

	/// Whether the entry line shows.
	pub fn entry_shown(&self) -> bool {
		self.entry_box.is_visible()
	}

	/// Gives the keyboard to the page: the entry line when it shows.
	pub fn focus(&self) {
		if self.entry_shown() {
			self.entries[0].grab_focus();
		} else {
			self.area.grab_focus();
		}
	}

	/// Enter in a row: goes on to the next empty one, or defines the graph and hides the line.
	fn enter(&self, row: usize) {
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return;
		};
		let rows = if self.parametric.get() { 3 } else { 1 };
		let texts: Vec<String> = self.entries[..rows].iter().map(MathEdit::text).collect();
		if texts[row].trim().is_empty() {
			return;
		}
		if let Some(i) = (0..rows)
			.map(|i| (row + i) % rows)
			.find(|i| texts[*i].trim().is_empty())
		{
			self.entries[i].grab_focus();
			return;
		}
		let parsed: Result<Vec<MathNode>, _> = texts.iter().map(|t| nspire_math::parse(t)).collect();
		match parsed {
			Ok(exprs) => {
				let name = self.name(self.slot.get());
				let set = match <Box<[MathNode; 3]>>::try_from(exprs) {
					Ok(exprs) => Edit3d::SetParametric {
						name,
						exprs,
						ranges: self.ranges.get(),
					},
					Err(one) => match one.into_iter().next() {
						Some(expr) => Edit3d::SetFunction { name, expr },
						None => return,
					},
				};
				if self.edits(vec![set, Edit3d::SetPart(Part3d::EntryLine, false)]) {
					self.show_entry(false, true);
					let own = if rows == 1 { ["x", "y"] } else { ["t", "u"] };
					self.sliders.offer(&texts, &own);
				}
			}
			Err(e) => {
				if let Some(w) = tab.window() {
					dialogs::show_error(w.win.upcast_ref(), format!("Syntax error: {e}"));
				}
			}
		}
	}

	/// Stores what the document does not have yet: a turn, the trace, whether the entry line shows.
	pub fn flush(&self) {
		if self.tab.upgrade().is_none_or(|t| t.is_read_only()) {
			return;
		}
		self.sliders.flush();
		self.store_camera();
		if let Some(z) = self.plane.get() {
			let trace = self.view.borrow().trace;
			let now = Trace3d {
				active: true,
				z,
				..trace
			};
			if now != trace {
				self.edit(Edit3d::SetTrace(now));
			}
		}
		let shown = self.entry_shown();
		if self.view.borrow().entry_line != shown {
			self.edit(Edit3d::SetPart(Part3d::EntryLine, shown));
		}
	}

	/// Handles a key; `on_page`: the drawing has the focus, not the entry line.
	fn key(&self, key: gdk::Key, state: gdk::ModifierType, on_page: bool) -> bool {
		use gdk::Key;
		if self.entries.iter().any(MathEdit::composes) {
			return false;
		}
		let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
		if ctrl || state.contains(gdk::ModifierType::ALT_MASK) {
			if ctrl && matches!(key, Key::g | Key::G) {
				self.show_entry(!self.entry_shown(), true);
				return true;
			}
			return false;
		}
		let arrow = match key {
			Key::Left | Key::KP_Left => Some((1.0, 0.0)),
			Key::Right | Key::KP_Right => Some((-1.0, 0.0)),
			Key::Up | Key::KP_Up => Some((0.0, 1.0)),
			Key::Down | Key::KP_Down => Some((0.0, -1.0)),
			_ => None,
		};
		if !on_page {
			let up = matches!(arrow, Some((_, y)) if y > 0.0);
			let vertical = arrow.is_some_and(|(_, y)| y != 0.0);
			let row = self.entries.iter().position(|e| e.has_focus()).unwrap_or(0);
			if vertical && !self.entries[row].move_vertically(up) {
				let next = if up { row.checked_sub(1) } else { Some(row + 1) };
				match next.filter(|i| *i < 3 && self.parametric.get()) {
					Some(i) => _ = self.entries[i].grab_focus(),
					None => self.step(if up { -1 } else { 1 }),
				}
				return true;
			}
			return false;
		}
		let tool = self.tool.get();
		if let Some((x, y)) = arrow {
			match tool {
				Tool::Trace if state.contains(gdk::ModifierType::SHIFT_MASK) => {
					if y != 0.0 {
						self.move_plane(y);
					}
				}
				Tool::Rotate | Tool::Trace | Tool::AutoRotation => {
					let c = self.camera.get();
					self.look(Camera {
						theta: c.theta + x * TURN,
						phi: c.phi + y * TURN,
						..c
					});
				}
				_ => return false,
			}
			return true;
		}
		let command = match key {
			Key::Escape if tool != Tool::Pointer => "pointer",
			Key::r | Key::R => "rotate",
			Key::a | Key::A => "auto-rotation",
			Key::x | Key::X => "view-x",
			Key::y | Key::Y => "view-y",
			Key::z | Key::Z => "view-z",
			Key::o | Key::O => "view-o",
			Key::less | Key::slash | Key::KP_Divide | Key::division => "shrink",
			Key::greater | Key::asterisk | Key::KP_Multiply | Key::multiply => "magnify",
			_ => return false,
		};
		self.menu(command);
		true
	}

	/// Up and Down in the entry line: the graph before or after, z99 before z1. A name that holds something else than
	/// such a function is left out.
	fn step(&self, delta: i64) {
		let last = i64::from(MAX_GRAPHS_3D);
		let variables = self.variables();
		let other = |slot: u32| {
			let held = |name: &String| {
				let v = variables.iter().find(|v| same_name(&v.name, name));
				v.is_some_and(|v| !self.takes(v))
			};
			self.graph(&self.name(slot)).is_none() && self.names(slot).iter().any(held)
		};
		let mut slot = self.slot.get();
		for _ in 0..last {
			slot = ((i64::from(slot) - 1 + delta).rem_euclid(last) + 1) as u32;
			if !other(slot) {
				break;
			}
		}
		self.slot.set(slot);
		self.fresh.set(self.is_free(slot, &variables));
		self.show_current(false);
		self.entries[0].grab_focus();
	}

	/// For tests: the camera on the screen.
	pub fn camera(&self) -> Camera {
		self.camera.get()
	}

	/// For tests: the tool in use.
	pub fn tool(&self) -> Tool {
		self.tool.get()
	}

	/// For tests: how many faces each graph has.
	pub fn faces(&self) -> Vec<(String, usize)> {
		let count = |s: &Shape| (s.graph.name.clone(), s.solids.iter().map(Solid::faces).sum());
		self.shapes.borrow().iter().map(count).collect()
	}
}

/// A `win.threed-menu` command: `open` on a page in another view, the rest on a page in this one.
pub fn menu(tab: &DocTab, command: &str) {
	match tab.space_view() {
		Some(v) => v.menu(command),
		None if command == "open" => {
			tab.flush();
			let pane = tab.active_pane();
			tab.keep_shown(pane, None);
			let edit = Edit3d::Activate;
			tab.transaction("3D Graphing", vec![Edit::Graphs3d { pane, edit }], None, true);
		}
		None => {}
	}
}

/// The points along x and y that each graph of a page gets of what it asks for.
fn affordable(asked: &[[u32; 2]]) -> Vec<[u32; 2]> {
	let total: f64 = asked.iter().map(|[x, y]| f64::from(*x) * f64::from(*y)).sum();
	let part = (f64::from(POINTS) / total).sqrt().min(1.0);
	asked
		.iter()
		.map(|r| r.map(|n| ((f64::from(n) * part) as u32).max(2)))
		.collect()
}

/// A graph's expressions; none when one cannot be read.
fn formula(body: &Body3d) -> Option<Formula> {
	Some(match body {
		Body3d::Function(expr) => Formula::Function(nspire_math::parse(expr).ok()?),
		Body3d::Parametric {
			exprs: [x, y, z],
			ranges,
		} => {
			let parse = |expr: &String| nspire_math::parse(expr).ok();
			Formula::Parametric(Box::new([parse(x)?, parse(y)?, parse(z)?]), *ranges)
		}
	})
}

/// The functions a graph defines: name, parameters and body.
fn functions(name: &str, formula: &Formula) -> Vec<(String, [&'static str; 2], MathNode)> {
	match formula {
		Formula::Function(body) => vec![(name.to_owned(), ["x", "y"], body.clone())],
		Formula::Parametric(bodies, _) => ['x', 'y', 'z']
			.into_iter()
			.zip(bodies.iter())
			.map(|(axis, body)| {
				(
					format!("{axis}{}", name.get(1..).unwrap_or_default()),
					["t", "u"],
					body.clone(),
				)
			})
			.collect(),
	}
}

/// What a graph's label says.
fn label(name: &str, formula: &Formula) -> Option<MathNode> {
	let rows: Vec<String> = functions(name, formula)
		.iter()
		.map(|(name, [a, b], body)| format!("{name}({a},{b})={}", nspire_math::to_linear(body)))
		.collect();
	let text = match rows.as_slice() {
		[one] => one.clone(),
		_ => format!("system({})", rows.join(",")),
	};
	nspire_math::parse(&text).ok()
}

/// The page's own background; none for white, which is the theme's page.
fn own_background(view: &View3d) -> Option<u32> {
	Some(view.background).filter(|c| *c != 0xFF_FFFF)
}

/// Whether black reads better than white on a colour.
fn is_light(rgb: u32) -> bool {
	let part = |s: u32| f64::from((rgb >> s) & 0xFF);
	0.299 * part(16) + 0.587 * part(8) + 0.114 * part(0) > 140.0
}

/// The colours of the drawing and its labels on a page with its own background.
fn add_css() {
	thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
	if DONE.replace(true) {
		return;
	}
	if let Some(display) = gdk::Display::default() {
		let p = gtk::CssProvider::new();
		p.load_from_string(".threed-black { color: black; }\n.threed-white { color: white; }");
		gtk::style_context_add_provider_for_display(&display, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	}
}

/// Draws a picture; `fg` is the colour of the page's text.
fn paint(cr: &gtk::cairo::Context, p: &Picture, fg: &gdk::RGBA) {
	use gtk::cairo::{Antialias, FontSlant, FontWeight, LineJoin};
	let page = |a: f64| cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), a);
	// Black is the colour of the theme's text, as on the 2D page.
	let rgb = |c: u32, a: f64| {
		if c == 0 {
			return page(a);
		}
		let part = |s: u32| f64::from((c >> s) & 0xFF) / 255.0;
		cr.set_source_rgba(part(16), part(8), part(0), a);
	};
	let path = |points: &[[f64; 2]]| {
		for (i, [x, y]) in points.iter().enumerate() {
			if i == 0 { cr.move_to(*x, *y) } else { cr.line_to(*x, *y) }
		}
	};
	cr.select_font_face("sans-serif", FontSlant::Normal, FontWeight::Normal);
	cr.set_font_size(9.0 * HANDHELD);
	cr.set_line_join(LineJoin::Round);
	cr.set_line_width(1.0);
	for item in &p.items {
		match item {
			Item::Face {
				corners,
				colour,
				opacity,
				..
			} => {
				// Without antialiasing neighbours meet with no line between them.
				cr.set_antialias(Antialias::None);
				rgb(*colour, *opacity);
				path(&p.corners[corners.clone()]);
				let _ = cr.fill();
				cr.set_antialias(Antialias::Default);
			}
			Item::Wire { ends, colour, .. } => {
				rgb(*colour, 0.8);
				path(ends);
				let _ = cr.stroke();
			}
			Item::Line { ends } => {
				page(1.0);
				path(ends);
				let _ = cr.stroke();
			}
			Item::Arrow { corners } => {
				page(0.55);
				path(corners);
				let _ = cr.fill();
			}
			Item::Text { at, text } => {
				page(1.0);
				if let Ok(e) = cr.text_extents(text) {
					cr.move_to(
						at[0] - e.x_bearing() - e.width() / 2.0,
						at[1] - e.y_bearing() - e.height() / 2.0,
					);
					let _ = cr.show_text(text);
				}
			}
		}
	}
}

/// A graph's look as painted: its colours lightened on a dark page.
fn paint_of(look: &Look3d, dark: bool) -> Look {
	let shown = |c: u32| nspire_plot::page_colour(c, dark);
	Look {
		fill: (look.format != Format3d::Wire).then_some(match look.colouring {
			ColourBy::Side => Colouring::Sides {
				top: shown(look.top),
				bottom: shown(look.bottom),
			},
			ColourBy::Height => Colouring::Height,
			ColourBy::Steepness => Colouring::Steepness,
		}),
		wire: (look.format != Format3d::Surface).then(|| if look.wire == 0 { 0 } else { shown(look.wire) }),
		opacity: 1.0 - f64::from(look.transparency) / 100.0,
		shading: f64::from(look.shading) / 100.0,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_plot::space::Show;

	#[test]
	fn many_fine_graphs_share_the_points_of_one() {
		assert_eq!(affordable(&[[21, 21], [200, 100]]), [[21, 21], [200, 100]]);
		assert_eq!(affordable(&[[200, 200]]), [[200, 200]]);
		let many = affordable(&[[200, 200]; 99]);
		let total: u32 = many.iter().map(|[x, y]| x * y).sum();
		assert!(total <= POINTS && many[0] == [20, 20], "{total} {:?}", many[0]);
		assert_eq!(affordable(&[]), Vec::<[u32; 2]>::new());
	}

	#[test]
	fn a_surface_is_painted_in_its_colours() {
		let look = Look3d::NEW;
		let mesh = Mesh::function(&Space::STANDARD, look.resolution.map(|n| n as usize), |y, xs| {
			xs.iter().map(|x| (x * x - y * y) / 5.0).collect()
		});
		let solids = mesh.solids(&Space::STANDARD, None);
		let show = Show {
			frame: true,
			axes: true,
			legend: true,
			ends: true,
			mark: true,
			arrows: true,
		};
		let mut image = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 954, 636).expect("a surface");
		let turns = 20;
		let start = std::time::Instant::now();
		for i in 0..turns {
			let cr = gtk::cairo::Context::new(&image).expect("a context");
			cr.set_source_rgb(1.0, 1.0, 1.0);
			cr.paint().expect("a page");
			let mut camera = Camera::STANDARD;
			camera.theta += f64::from(turns - 1 - i) * TURN;
			let camera = camera.view(954.0, 636.0);
			let p = picture(
				&camera,
				&Space::STANDARD,
				show,
				&[(&solids, paint_of(&look, false))],
				None,
				HANDHELD,
			);
			paint(&cr, &p, &gdk::RGBA::BLACK);
		}
		println!("{:?} a frame", start.elapsed() / turns as u32);
		let data = image.data().expect("pixels");
		let (pixels, _) = data.as_chunks::<4>();
		let blue = pixels.iter().filter(|p| p[0] > 200 && p[1] < 200 && p[2] < 200).count();
		assert!(blue > 20_000, "{blue} pixels of the surface");
	}
}
