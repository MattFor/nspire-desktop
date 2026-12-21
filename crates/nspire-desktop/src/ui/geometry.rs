//! The Geometry page, TI's Plane Geometry view: the figure drawn with cairo in page units, names and measurements
//! as labels over it. The pointer selects objects and drags points (a dragged segment, line or shape moves the free
//! points it rests on); the Point, Segment, Line, Ray, Vector, Circle and Triangle tools build objects with clicks
//! as TI's do, taking a point under the pointer or making a new one. The Circle tool takes a centre, then a click
//! for the radius. The Construction tools take a line or segment and points: Perpendicular, Parallel,
//! Perpendicular Bisector, Angle Bisector, Midpoint and Compass. Point On, Tangent, Rectangle and the Measurement
//! tools end on a click that places the point, the third corner or the result; Polygon ends on its first corner.
//! The Transformation tools take the object and a centre, line or vector; Rotation and Dilation then take a typed
//! value. A name typed right after a point is placed labels it. Every finished action is one undo step in the
//! document.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use nspire_doc::apps::{Construct, FigObject, Geometry, GeometryEdit, GraphsEdit, Measurement, Takes, Transform};
use nspire_doc::{Edit, PaneId};
use nspire_geo::{Conic, Figure, Id, Pt, Shape, hyperbola_pieces, parabola_pieces};
use nspire_math::MathNode;
use nspire_math::eval::CompiledFunction;

use super::editor::{DocTab, WeakTab};

/// Widget pixels per page unit: one handheld pixel is 16/159 of a unit, and the page is laid out at 150 %. A
/// narrow pane shows less of the page, as TI's does.
const K: f64 = 1.5 * 159.0 / 16.0;
/// Widget pixels per handheld pixel.
const HH: f64 = 1.5;
/// How near the pointer must be to take an object, in widget pixels.
const NEAR: f64 = 7.0;
/// The most corners Geometry Trace's copies hold together.
const TRAIL: usize = 100_000;

/// What a click on the page does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
	/// Select and drag.
	Pointer,
	/// Actions ▸ Hide/Show: a click hides or shows an object; hidden objects show faint while it is on.
	HideShow,
	/// Trace ▸ Geometry Trace: a click on a point traces it; dragging it leaves a copy at each step (not saved).
	Trace,
	/// Actions ▸ Text: a click, then the typed text and Return.
	Text,
	/// Points & Lines ▸ Point.
	Point,
	/// Points & Lines ▸ Segment.
	Segment,
	/// Points & Lines ▸ Line.
	Line,
	/// Points & Lines ▸ Ray.
	Ray,
	/// Points & Lines ▸ Vector.
	Vector,
	/// Shapes ▸ Circle.
	Circle,
	/// Shapes ▸ Triangle.
	Triangle,
	/// Construction ▸ Perpendicular.
	Perpendicular,
	/// Construction ▸ Parallel.
	Parallel,
	/// Construction ▸ Perpendicular Bisector.
	PerpBisector,
	/// Construction ▸ Angle Bisector.
	AngleBisector,
	/// Construction ▸ Midpoint.
	Midpoint,
	/// Measurement ▸ Length.
	Length,
	/// Measurement ▸ Area.
	Area,
	/// Measurement ▸ Slope.
	Slope,
	/// Measurement ▸ Angle.
	Angle,
	/// Measurement ▸ Directed Angle.
	DirAngle,
	/// Shapes ▸ Regular Polygon: the centre, a corner, then the pointer sets the sides; a click or Return ends it.
	RegularPolygon,
	/// Construction ▸ Locus: the point whose path it is, then the point on a circle or segment that drives it.
	Locus,
	/// Points & Lines ▸ Point On: the object, then the place.
	PointOn,
	/// Points & Lines ▸ Tangent: the circle, then the place.
	Tangent,
	/// Points & Lines ▸ Circle arc: three points.
	Arc,
	/// Shapes ▸ Ellipse: the two foci, then a point on it.
	Ellipse,
	/// Shapes ▸ Hyperbola: the two foci, then a point on it.
	Hyperbola,
	/// Shapes ▸ Conic by Five Points: five points on it.
	Conic5,
	/// Shapes ▸ Parabola: the focus, then the vertex or a line as the directrix.
	Parabola,
	/// Shapes ▸ Rectangle: two corners, then the third corner's level.
	Rectangle,
	/// Construction ▸ Compass: the segment, then the centre.
	Compass,
	/// Points & Lines ▸ Intersection Point(s): a line, segment or ray and a circle.
	Intersection,
	/// Shapes ▸ Polygon: corners until the first is clicked again.
	Polygon,
	/// Transformation ▸ Symmetry: the object, then the centre.
	Symmetry,
	/// Transformation ▸ Reflection: the line, then the object.
	Reflection,
	/// Transformation ▸ Translation: the object, then the vector.
	Translation,
	/// Transformation ▸ Rotation: the object, the centre, then the angle typed.
	Rotation,
	/// Transformation ▸ Dilation: the object, the centre, then the factor typed.
	Dilation,
	/// Actions ▸ Attributes: a click on a line or shape asks for its line weight and style.
	Attributes,
	/// Construction ▸ Measurement transfer: a value's text, then a ray.
	Transfer,
	/// Actions ▸ Calculate: a free text that is an expression, a value's text for each variable, then the place.
	Calculate,
}

impl Tool {
	/// What the tool builds from the objects it takes.
	fn build(self) -> Option<Construct> {
		Some(match self {
			Tool::Segment => Construct::Segment,
			Tool::Vector => Construct::Vector,
			Tool::Triangle => Construct::Triangle,
			Tool::Perpendicular => Construct::Perpendicular,
			Tool::Parallel => Construct::Parallel,
			Tool::PerpBisector => Construct::PerpBisector,
			Tool::AngleBisector => Construct::AngleBisector,
			Tool::Midpoint => Construct::Midpoint,
			Tool::Arc => Construct::Arc,
			Tool::Ellipse => Construct::Ellipse,
			Tool::Hyperbola => Construct::Hyperbola,
			Tool::Conic5 => Construct::Conic5,
			Tool::Parabola => Construct::Parabola,
			Tool::Compass => Construct::Compass,
			_ => return None,
		})
	}

	/// What the tool measures.
	fn measure(self) -> Option<Measurement> {
		Some(match self {
			Tool::Length => Measurement::Length,
			Tool::Area => Measurement::Area,
			Tool::Slope => Measurement::Slope,
			Tool::Angle => Measurement::Angle,
			Tool::DirAngle => Measurement::DirAngle,
			_ => return None,
		})
	}

	/// The transformation it makes an image with.
	fn transform(self) -> Option<Transform> {
		Some(match self {
			Tool::Symmetry => Transform::Symmetry,
			Tool::Reflection => Transform::Reflection,
			Tool::Translation => Transform::Translation,
			Tool::Rotation => Transform::Rotation,
			Tool::Dilation => Transform::Dilation,
			_ => return None,
		})
	}

	/// What a building or measuring tool takes, click by click.
	fn takes(self) -> &'static [Takes] {
		match self {
			Tool::Symmetry | Tool::Rotation | Tool::Dilation => &[Takes::Image, Takes::Point],
			// TI's hint: the line of reflection, then the object.
			Tool::Reflection => &[Takes::Straight, Takes::Image],
			Tool::Translation => &[Takes::Image, Takes::Vector],
			Tool::PointOn => &[Takes::Path],
			Tool::Intersection => &[Takes::Crossed, Takes::Crossed],
			Tool::Polygon => &[Takes::Point],
			Tool::Tangent => &[Takes::Curved],
			Tool::Rectangle | Tool::RegularPolygon | Tool::Locus => &[Takes::Point, Takes::Point],
			// TI's Compass takes the radius first; its object lists the centre first.
			Tool::Compass => &[Takes::Segment, Takes::Point],
			_ => self
				.build()
				.map(Construct::takes)
				.or_else(|| self.measure().map(Measurement::takes))
				.unwrap_or_default(),
		}
	}
}

/// A drag in progress: the points that move (TI id, figure id) and where they started.
struct Drag {
	start: Pt,
	points: Vec<(u32, Id, Pt)>,
	moved: bool,
	/// A drag on nothing pans: the view and the pixel it started at.
	pan: Option<([f64; 2], (f64, f64))>,
}

/// View ▸ Show Analytic Window as the page stores it.
#[derive(Clone, Copy)]
struct Analytic {
	/// The axes' rectangle on the page (`srfx` … `srfh`).
	surface: [f64; 4],
	window: nspire_doc::apps::Window,
	/// View ▸ Hide Axes, Hide Axes End Values and Grid (0 none, 1 dots, 2 lines), as Graphs reads them.
	axes: bool,
	end_values: bool,
	grid: u8,
}

/// A function of the page as the analytic window draws it.
struct Curve {
	/// The graph object's id: the function's label hangs on it.
	id: Option<u32>,
	name: String,
	body: MathNode,
	/// As stored (`alco`).
	colour: u32,
	visible: bool,
	weight: u8,
	style: u8,
	/// Where the label hangs: `[t, dx, dy]`, its top left corner `(dx, dy)` page units from the point at `x = t`.
	anchor: Option<[f64; 3]>,
	compiled: Option<Arc<CompiledFunction>>,
}

/// A Geometry pane. Clones share it.
#[derive(Clone)]
pub struct GeometryView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Overlay,
	/// The drawing.
	pub area: gtk::DrawingArea,
	/// What takes the pointer, the keyboard and the cursor: the drawing, or the Graphs page's under this layer.
	input: gtk::DrawingArea,
	/// The Graphs page this view is a layer of.
	host: Option<Host>,
	/// Names and measurements over the drawing.
	marks: gtk::Fixed,
	/// The scale at the top right (`1 cm` under a bar one unit long).
	scale: gtk::Box,
	bar: gtk::DrawingArea,
	unit: gtk::Label,
	tab: WeakTab,
	pane: PaneId,
	page: RefCell<Option<Geometry>>,
	/// Each object's place in the page's object list, by TI id.
	index: RefCell<HashMap<u32, usize>>,
	/// The objects the axes and graphs under the figure draw (TI ids).
	of_graphs: RefCell<HashSet<u32>>,
	figure: RefCell<Figure>,
	/// TI's id of each figure object, by figure id.
	ti: RefCell<Vec<u32>>,
	tool: Cell<Tool>,
	/// The points a tool has taken so far (TI ids).
	taken: RefCell<Vec<u32>>,
	selected: Cell<Option<u32>>,
	pointer: Cell<Option<(f64, f64)>>,
	drag: RefCell<Option<Drag>>,
	/// The point placed last, which a typed name labels.
	placed: Cell<Option<u32>>,
	/// Rotation's angle or Dilation's factor being typed, and where.
	typing: RefCell<Option<(Pt, String)>>,
	/// A name being typed for a point.
	naming: RefCell<Option<(u32, String)>>,
	/// The labels over the drawing and the text object each shows (none for a typed value or a name being typed).
	labels: RefCell<Vec<(gtk::Label, Option<u32>)>>,
	/// The objects Geometry Trace follows (TI ids) and the copies their drags left; TI saves neither (run 10).
	traced: RefCell<Vec<u32>>,
	trail: RefCell<Vec<Shape>>,
	/// View ▸ Show Analytic Window: the window, its place on the page and how it is drawn.
	analytic: RefCell<Option<Analytic>>,
	/// The functions the analytic window draws; none while it is hidden.
	curves: RefCell<Vec<Curve>>,
	/// Bumped on every compile request; a late answer to an older one is dropped.
	generation: Cell<u64>,
	/// While the analytic window shows: the page as a Graphs page, whose entry line is over this page.
	graphs: RefCell<Option<(super::graphs::GraphsView, gtk::Widget)>>,
}

/// What a layer asks its Graphs page: the window it shows now, and whether its own tool is the pointer.
type Host = Box<dyn Fn() -> Option<(nspire_plot::Window, bool)>>;

impl std::ops::Deref for GeometryView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// TI's stored colour as drawn: bit 16 is flipped in the file (`0x0100FF` is blue); black is the theme's text colour.
fn colour_of(stored: Option<u32>, fg: &gdk::RGBA) -> gdk::RGBA {
	let rgb = stored.map_or(0, |v| v ^ 0x01_0000) & 0xFF_FFFF;
	if rgb == 0 || rgb == 0x01_0000 {
		return *fg;
	}
	let c = |shift: u32| f32::from(((rgb >> shift) & 0xFF) as u8) / 255.0;
	gdk::RGBA::new(c(16), c(8), c(0), 1.0)
}

/// Light text means a dark page.
fn dark(fg: &gdk::RGBA) -> bool {
	0.2126 * fg.red() + 0.7152 * fg.green() + 0.0722 * fg.blue() > 0.5
}

/// A function's stored colour as a Graphs page draws it: TI's palette, lighter on a dark page.
fn graph_colour(stored: u32, fg: &gdk::RGBA) -> gdk::RGBA {
	let c = colour_of(Some(stored), fg);
	if c == *fg {
		return c;
	}
	let byte = |v: f32| u32::from((v * 255.0).round() as u8);
	let rgb = nspire_plot::page_colour(byte(c.red()) << 16 | byte(c.green()) << 8 | byte(c.blue()), dark(fg));
	let part = |shift: u32| f32::from(((rgb >> shift) & 0xFF) as u8) / 255.0;
	gdk::RGBA::new(part(16), part(8), part(0), 1.0)
}

/// Farther than this from the widget, in pixels, cairo's fixed-point coordinates no longer hold a curve.
const FAR: f64 = 1e6;

/// How page units lie on the widget: the page point at its top left corner, and the pixels a unit takes each way.
#[derive(Clone, Copy, Debug)]
struct Map {
	origin: [f64; 2],
	kx: f64,
	ky: f64,
}

impl Map {
	/// A Geometry page's, whose scale is fixed.
	fn page(origin: [f64; 2]) -> Map {
		Map { origin, kx: K, ky: K }
	}

	/// The widget pixel of page point `p`.
	fn px(self, p: Pt) -> (f64, f64) {
		((p.x - self.origin[0]) * self.kx, (self.origin[1] - p.y) * self.ky)
	}

	/// The page point of a widget pixel.
	fn at(self, x: f64, y: f64) -> Pt {
		Pt::new(self.origin[0] + x / self.kx, self.origin[1] - y / self.ky)
	}

	/// Pixels a page unit, for distances.
	fn k(self) -> f64 {
		(self.kx * self.ky).sqrt()
	}
}

/// Puts an arc of a circle on cairo's path: from `start` by `sweep` radians, counter-clockwise when positive.
fn arc_path(cr: &gtk::cairo::Context, map: Map, centre: Pt, radius: f64, (start, sweep): (f64, f64)) {
	let (x, y) = map.px(centre);
	let _ = cr.save();
	cr.translate(x, y);
	// y grows downwards on screen: angles turn the other way.
	cr.scale(map.kx, map.ky);
	if sweep >= 0.0 {
		cr.arc_negative(0.0, 0.0, radius, -start, -(start + sweep));
	} else {
		cr.arc(0.0, 0.0, radius, -start, -(start + sweep));
	}
	let _ = cr.restore();
}

/// A whole circle's start and sweep.
const ROUND: (f64, f64) = (0.0, std::f64::consts::TAU);

/// Puts a closed path through corners `v` on cairo's path, in widget pixels.
fn polygon_path(cr: &gtk::cairo::Context, v: &[Pt], map: Map) {
	for (k, p) in v.iter().enumerate() {
		let (x, y) = map.px(*p);
		if k == 0 {
			cr.move_to(x, y);
		} else {
			cr.line_to(x, y);
		}
	}
	cr.close_path();
}

/// The distance from `at` to object `i` of shape `s`: to a conic's exact curve, so a click on a parabola or a
/// hyperbola far out from its vertex still takes it.
fn distance(figure: &Figure, shapes: &[Option<Shape>], i: Id, s: &Shape, at: Pt) -> f64 {
	figure
		.conic(i, shapes)
		.map_or_else(|| s.distance(at), |c| c.distance(at))
}

/// Puts open pieces through corners `v` on cairo's path, in widget pixels.
fn curve_path(cr: &gtk::cairo::Context, pieces: &[Vec<Pt>], map: Map) {
	for v in pieces {
		for (k, p) in v.iter().enumerate() {
			let (x, y) = map.px(*p);
			if k == 0 {
				cr.move_to(x, y);
			} else {
				cr.line_to(x, y);
			}
		}
	}
}

/// Puts conic `c` on cairo's path as its exact curve, in widget pixels of a `w` × `h` widget showing the page
/// as `map` says: an ellipse as the unit circle under a transform, the parabola as one Bézier piece per stretch inside the
/// widget, a hyperbola's branches as short chords out past the widget. `false` when cairo cannot hold the curve;
/// the path is then unchanged.
fn conic_path(cr: &gtk::cairo::Context, c: Conic, map: Map, w: f64, h: f64) -> bool {
	match c {
		Conic::Ellipse { centre, u, v } => {
			let (x, y) = map.px(centre);
			// y grows downwards on screen.
			let m = gtk::cairo::Matrix::new(u.x * map.kx, -u.y * map.ky, v.x * map.kx, -v.y * map.ky, x, y);
			let det = m.xx() * m.yy() - m.xy() * m.yx();
			let far = [m.xx(), m.yx(), m.xy(), m.yy(), x, y]
				.iter()
				.any(|n| !n.is_finite() || n.abs() > FAR);
			// A matrix cairo cannot invert would stop all drawing on the context.
			if far || det.abs() <= 1e-6 {
				return false;
			}
			let _ = cr.save();
			cr.transform(m);
			cr.new_sub_path();
			cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
			let _ = cr.restore();
			true
		}
		Conic::Parabola { focus, vertex } => {
			// The widget in page units, with room for a thick line.
			let pieces = parabola_pieces(focus, vertex, map.at(-10.0, h + 10.0), map.at(w + 10.0, -10.0));
			let pieces: Vec<[(f64, f64); 3]> = pieces.iter().map(|q| q.map(|p| map.px(p))).collect();
			if pieces
				.iter()
				.flatten()
				.any(|(x, y)| !(x.abs() <= FAR && y.abs() <= FAR))
			{
				return false;
			}
			for [(ax, ay), (qx, qy), (bx, by)] in pieces {
				// The quadratic piece raised to a cubic.
				let (c1, c2) = (
					(ax + (qx - ax) * 2.0 / 3.0, ay + (qy - ay) * 2.0 / 3.0),
					(bx + (qx - bx) * 2.0 / 3.0, by + (qy - by) * 2.0 / 3.0),
				);
				cr.move_to(ax, ay);
				cr.curve_to(c1.0, c1.1, c2.0, c2.1, bx, by);
			}
			true
		}
		Conic::Hyperbola { centre, u, v } => {
			// Out to the widget's farthest corner from the centre, with room for a thick line.
			let reach = [
				(-10.0, -10.0),
				(w + 10.0, -10.0),
				(-10.0, h + 10.0),
				(w + 10.0, h + 10.0),
			]
			.iter()
			.map(|&(x, y)| map.at(x, y).dist(centre))
			.fold(0.0, f64::max);
			let pieces = hyperbola_pieces(centre, u, v, reach);
			if pieces.is_empty()
				|| pieces.iter().flatten().any(|p| {
					let (x, y) = map.px(*p);
					!(x.abs() <= FAR && y.abs() <= FAR)
				}) {
				return false;
			}
			curve_path(cr, &pieces, map);
			true
		}
	}
}

impl GeometryView {
	/// The Geometry pane `pane` of `tab`'s document.
	pub fn new(tab: &DocTab, pane: PaneId) -> GeometryView {
		let area = gtk::DrawingArea::new();
		area.set_focusable(true);
		area.update_property(&[gtk::accessible::Property::Label("Geometry")]);
		Self::build(tab, pane, area.clone(), area, None)
	}

	/// The figure on the Graphs page `pane`, a layer over its drawing `input`: it takes the clicks and keys a
	/// geometry tool or an object needs before the page does and leaves the rest.
	pub fn over(tab: &DocTab, pane: PaneId, input: &gtk::DrawingArea, host: Host) -> GeometryView {
		let v = Self::build(tab, pane, gtk::DrawingArea::new(), input.clone(), Some(host));
		v.root.set_can_target(false);
		v
	}

	fn build(
		tab: &DocTab,
		pane: PaneId,
		area: gtk::DrawingArea,
		input: gtk::DrawingArea,
		host: Option<Host>,
	) -> GeometryView {
		area.set_hexpand(true);
		area.set_vexpand(true);
		let marks = gtk::Fixed::new();
		marks.set_can_target(false);
		let bar = gtk::DrawingArea::new();
		bar.set_content_height(5);
		bar.set_halign(gtk::Align::Start);
		bar.set_draw_func(|a, cr, w, h| {
			let fg = a.color();
			cr.set_source_rgba(f64::from(fg.red()), f64::from(fg.green()), f64::from(fg.blue()), 1.0);
			cr.set_line_width(1.0);
			let (w, h) = (f64::from(w) - 0.5, f64::from(h));
			cr.move_to(0.5, 0.0);
			cr.line_to(0.5, h);
			cr.move_to(0.5, h / 2.0);
			cr.line_to(w, h / 2.0);
			cr.move_to(w, 0.0);
			cr.line_to(w, h);
			let _ = cr.stroke();
		});
		let unit = gtk::Label::new(None);
		let scale = gtk::Box::new(gtk::Orientation::Vertical, 1);
		scale.append(&bar);
		scale.append(&unit);
		scale.set_halign(gtk::Align::End);
		scale.set_valign(gtk::Align::Start);
		scale.set_margin_top(6);
		scale.set_margin_end(8);
		scale.set_can_target(false);
		let root = gtk::Overlay::new();
		root.set_child(Some(&area));
		root.add_overlay(&marks);
		root.add_overlay(&scale);
		let v = GeometryView(Rc::new(Inner {
			root,
			area,
			input,
			host,
			marks,
			scale,
			bar,
			unit,
			tab: tab.downgrade(),
			pane,
			page: RefCell::new(None),
			index: RefCell::new(HashMap::new()),
			of_graphs: RefCell::new(HashSet::new()),
			figure: RefCell::new(Figure::new()),
			ti: RefCell::new(Vec::new()),
			tool: Cell::new(Tool::Pointer),
			taken: RefCell::new(Vec::new()),
			selected: Cell::new(None),
			pointer: Cell::new(None),
			drag: RefCell::new(None),
			placed: Cell::new(None),
			typing: RefCell::new(None),
			naming: RefCell::new(None),
			labels: RefCell::new(Vec::new()),
			traced: RefCell::new(Vec::new()),
			trail: RefCell::new(Vec::new()),
			analytic: RefCell::new(None),
			curves: RefCell::new(Vec::new()),
			generation: Cell::new(0),
			graphs: RefCell::new(None),
		}));
		let weak = Rc::downgrade(&v.0);
		v.area.set_draw_func(move |_, cr, _, _| {
			if let Some(v) = weak.upgrade() {
				GeometryView(v).draw(cr);
			}
		});
		v.add_pointer();
		let keys = super::keypad::controller();
		if v.host.is_some() {
			keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		}
		let weak = Rc::downgrade(&v.0);
		keys.connect_key_pressed(move |_, key, _, state| match weak.upgrade() {
			Some(v) => GeometryView(v).key(key, state),
			None => glib::Propagation::Proceed,
		});
		v.input.add_controller(keys);
		v.reload();
		v
	}

	/// Re-read the page from the document.
	pub fn reload(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let page = tab.doc.borrow().pane(self.pane).and_then(|p| Geometry::of(&p)).ok();
		let graphs = match tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			Ok(nspire_doc::apps::App::Graphs(g)) if page.as_ref().is_some_and(|p| p.analytic) => Some(g),
			_ => None,
		};
		*self.analytic.borrow_mut() = graphs.as_ref().and_then(|g| {
			g.surface.zip(g.window).map(|(surface, window)| Analytic {
				surface,
				window,
				axes: g.axes,
				end_values: g.end_values,
				grid: g.grid,
			})
		});
		self.set_curves(&tab, graphs.map(|g| g.functions).unwrap_or_default());
		self.entry_line(&tab);
		let (figure, ti) = page.as_ref().map(Geometry::figure).unwrap_or_default();
		*self.figure.borrow_mut() = figure;
		*self.ti.borrow_mut() = ti;
		if let Some(p) = &page {
			// TI hides the scale while the analytic window shows (run 11).
			self.scale.set_visible(p.scale_bar && !p.analytic && !p.graphing);
			self.bar
				.set_content_width((K * p.scale).round().clamp(1.0, 1000.0) as i32);
			self.unit
				.set_markup(&format!("1 <i>{}</i>", glib::markup_escape_text(&p.unit)));
		}
		*self.index.borrow_mut() = page
			.iter()
			.flat_map(|p| p.objects.iter().enumerate().map(|(i, o)| (o.id, i)))
			.collect();
		*self.of_graphs.borrow_mut() = page.as_ref().map(Geometry::of_graphs).unwrap_or_default();
		*self.page.borrow_mut() = page;
		if self.selected.get().is_some_and(|s| self.fig_id(s).is_none()) {
			self.selected.set(None);
		}
		self.place_marks();
		self.area.queue_draw();
	}

	/// Take the page's functions and compile them on the problem's CAS thread, with its variables as they are now;
	/// until the answer an unchanged function is drawn as before, as on a Graphs page.
	fn set_curves(&self, tab: &DocTab, functions: Vec<nspire_doc::apps::Function>) {
		let old = std::mem::take(&mut *self.curves.borrow_mut());
		let curves: Vec<Curve> = functions
			.into_iter()
			.filter_map(|f| {
				let body = nspire_math::parse(&f.expr).ok()?;
				let compiled = old
					.iter()
					.find(|c| c.name == f.name && c.body == body)
					.and_then(|c| c.compiled.clone());
				Some(Curve {
					id: f.id,
					name: f.name,
					body,
					colour: f.colour,
					visible: f.visible,
					weight: f.weight,
					style: f.style,
					anchor: f.label,
					compiled,
				})
			})
			.collect();
		let none = curves.is_empty();
		*self.curves.borrow_mut() = curves;
		if none {
			return;
		}
		let generation = self.generation.get() + 1;
		self.generation.set(generation);
		let bodies: Vec<MathNode> = self.curves.borrow().iter().map(|c| c.body.clone()).collect();
		let settings = tab.doc.borrow().display_settings();
		let cas = tab.cas(self.pane.problem);
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let compiled = cas
				.call(move |c| {
					bodies
						.iter()
						.map(|b| super::graphs::compile(c, b, "x", &settings).map(Arc::new))
						.collect::<Vec<_>>()
				})
				.await;
			let (Some(v), Some(compiled)) = (weak.upgrade().map(GeometryView), compiled) else {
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

	/// While the analytic window shows, TI's entry line `f1(x)=` is over the page (run 11). It is the Graphs page's
	/// own: Enter, Up and Down, its box and Ctrl+G work as there. That page's drawing is never shown.
	fn entry_line(&self, tab: &DocTab) {
		let analytic = self.analytic.borrow().is_some();
		if analytic == self.graphs.borrow().is_some() {
			return;
		}
		if let Some((_, line)) = self.graphs.borrow_mut().take() {
			self.root.remove_overlay(&line);
			return;
		}
		let g = super::graphs::GraphsView::new(tab, self.pane);
		let Some(line) = g.entry_row.parent() else {
			return;
		};
		g.root.remove_overlay(&line);
		self.root.add_overlay(&line);
		// Ctrl+T would split the page with a table no Geometry page shows.
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		keys.connect_key_pressed(|_, key, _, state| {
			if state.contains(gdk::ModifierType::CONTROL_MASK) && matches!(key, gdk::Key::t | gdk::Key::T) {
				glib::Propagation::Stop
			} else {
				glib::Propagation::Proceed
			}
		});
		line.add_controller(keys);
		// Enter defines the function and hides the line; the box shows or hides the graph.
		let weak = Rc::downgrade(&self.0);
		line.connect_visible_notify(move |l| {
			if let Some(v) = weak.upgrade().map(GeometryView) {
				if !l.is_visible() {
					v.area.grab_focus();
				}
				glib::idle_add_local_once(move || v.reload());
			}
		});
		let weak = Rc::downgrade(&self.0);
		g.check.connect_toggled(move |_| {
			if let Some(v) = weak.upgrade().map(GeometryView) {
				glib::idle_add_local_once(move || v.reload());
			}
		});
		*self.graphs.borrow_mut() = Some((g, line));
	}

	/// Whether the entry line shows.
	pub fn entry_shown(&self) -> bool {
		self.graphs.borrow().as_ref().is_some_and(|(g, _)| g.entry_shown())
	}

	/// Ctrl+G, View ▸ Hide Entry Line and Graph Entry/Edit ▸ Function: the entry line, while the window shows.
	fn show_entry(&self, shown: bool) {
		let g = self.graphs.borrow().as_ref().map(|(g, _)| g.clone());
		if let Some(g) = g {
			g.show_entry(shown, true);
			if !shown {
				self.area.grab_focus();
			}
		}
	}

	/// Before a save or a page change: the entry line's state goes to the page as on a Graphs page.
	pub fn flush(&self) {
		let g = self.graphs.borrow().as_ref().map(|(g, _)| g.clone());
		if let Some(g) = g {
			g.flush();
		}
	}

	/// The page point of `(x, y)` in the analytic window's coordinates.
	fn window_point(a: &Analytic, x: f64, y: f64) -> Pt {
		let ([sx, sy, sw, sh], w) = (a.surface, a.window);
		Pt::new(
			sx + (x - w.xmin) / (w.xmax - w.xmin) * sw,
			sy + (y - w.ymin) / (w.ymax - w.ymin) * sh,
		)
	}

	/// The functions inside the analytic window, clipped to it, one sample a pixel as on a Graphs page.
	fn draw_curves(&self, cr: &gtk::cairo::Context, a: Analytic) {
		let win = a.window;
		let ((x0, y0), (x1, y1)) = (
			self.px_of(Self::window_point(&a, win.xmin, win.ymax)),
			self.px_of(Self::window_point(&a, win.xmax, win.ymin)),
		);
		let (w, h) = (x1 - x0, y1 - y0);
		// A document's window can be anything; cairo holds coordinates up to `FAR` only.
		if !win.is_valid() || ![x0, y0, x1, y1].iter().all(|v| v.abs() <= FAR) || w < 1.0 || h < 1.0 {
			return;
		}
		let vp = nspire_plot::Viewport {
			window: win,
			width: w,
			height: h,
		};
		let fg = self.area.color();
		let limit = 4.0 * (w + h);
		let _ = cr.save();
		cr.rectangle(x0, y0, w, h);
		cr.clip();
		cr.translate(x0, y0);
		for c in self.curves.borrow().iter().filter(|c| c.visible) {
			let Some(f) = c.compiled.clone() else {
				continue;
			};
			super::graphs::pen(cr, c.weight, c.style, false);
			let colour = graph_colour(c.colour, &fg);
			cr.set_source_rgba(
				f64::from(colour.red()),
				f64::from(colour.green()),
				f64::from(colour.blue()),
				1.0,
			);
			for seg in nspire_plot::sample(|x| f.eval(x), &win, (w as usize).clamp(2, 4096)) {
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
		let _ = cr.restore();
	}

	/// Where the label of graph `id` goes while the analytic window shows: its top left corner, and its colour.
	fn curve_label(&self, id: u32) -> Option<(Pt, u32)> {
		let a = (*self.analytic.borrow())?;
		let curves = self.curves.borrow();
		let c = curves.iter().find(|c| c.id == Some(id) && c.visible)?;
		let [t, dx, dy] = c.anchor?;
		let y = c.compiled.as_ref()?.eval(t);
		let at = Self::window_point(&a, t, y.clamp(a.window.ymin, a.window.ymax)) + Pt::new(dx, dy);
		(at.x.is_finite() && at.y.is_finite()).then_some((at, c.colour))
	}

	fn fig_id(&self, ti: u32) -> Option<Id> {
		self.ti.borrow().iter().position(|&t| t == ti)
	}

	/// The object with TI id `id`.
	fn object<'p>(&self, page: &'p Geometry, id: u32) -> Option<&'p FigObject> {
		self.index.borrow().get(&id).and_then(|&i| page.objects.get(i))
	}

	fn map(&self) -> Map {
		let page = self.page.borrow();
		if let (Some((win, _)), Some(p)) = (self.host.as_ref().and_then(|h| h()), page.as_ref()) {
			// The window fills the widget, as the page under this layer shows it now.
			let (origin, end) = (p.to_page([win.xmin, win.ymax]), p.to_page([win.xmax, win.ymin]));
			return Map {
				origin,
				kx: f64::from(self.input.width().max(1)) / (end[0] - origin[0]),
				ky: f64::from(self.input.height().max(1)) / (origin[1] - end[1]),
			};
		}
		Map::page(page.as_ref().and_then(|p| p.view).unwrap_or([0.0, 0.0]))
	}

	/// Follow the page under this layer: its window moved.
	pub fn follow(&self) {
		self.place_marks();
		self.area.queue_draw();
	}

	/// The widget pixel of a page point.
	pub fn px_of(&self, p: Pt) -> (f64, f64) {
		self.map().px(p)
	}

	/// The page point of a widget pixel.
	pub fn page_at(&self, x: f64, y: f64) -> Pt {
		self.map().at(x, y)
	}

	fn draw(&self, cr: &gtk::cairo::Context) {
		let (map, hh) = (self.map(), HH);
		let k = map.k();
		let fg = self.area.color();
		let page = self.page.borrow();
		let Some(page) = page.as_ref() else { return };
		let figure = self.figure.borrow();
		let shapes = figure.shapes();
		let ti = self.ti.borrow();
		let set = |c: &gdk::RGBA, alpha: f64| {
			cr.set_source_rgba(f64::from(c.red()), f64::from(c.green()), f64::from(c.blue()), alpha);
		};
		let (w, h) = (f64::from(self.area.width()), f64::from(self.area.height()));
		cr.set_line_join(gtk::cairo::LineJoin::Round);
		if let Some(a) = *self.analytic.borrow() {
			self.draw_window(cr, a, page);
			self.draw_curves(cr, a);
		}
		// Geometry Trace's copies, under the figure: points filled, the rest as thin outlines.
		set(&fg, 1.0);
		cr.set_line_width(hh);
		for s in self.trail.borrow().iter() {
			cr.new_sub_path();
			match s {
				Shape::Point(p) => {
					let (x, y) = self.px_of(*p);
					cr.arc(x, y, hh * 2.5, 0.0, std::f64::consts::TAU);
					let _ = cr.fill();
				}
				Shape::Line(a, b) | Shape::Ray(a, b) | Shape::Segment(a, b) | Shape::Vector(a, b) => {
					// Lines and rays out past the widget, as the figure draws them.
					let span = (w + h) / k / a.dist(*b).max(1e-9);
					let (lo, hi) = match s {
						Shape::Line(..) => (-span, span + 1.0),
						Shape::Ray(..) => (0.0, span + 1.0),
						_ => (0.0, 1.0),
					};
					let ((x0, y0), (x1, y1)) = (self.px_of(*a + (*b - *a) * lo), self.px_of(*a + (*b - *a) * hi));
					cr.move_to(x0, y0);
					cr.line_to(x1, y1);
				}
				Shape::Circle { centre, radius } => arc_path(cr, map, *centre, *radius, ROUND),
				Shape::Arc {
					centre,
					radius,
					start,
					sweep,
				} => arc_path(cr, map, *centre, *radius, (*start, *sweep)),
				Shape::Polygon(v) => polygon_path(cr, v, map),
				Shape::Curve(pieces) => curve_path(cr, pieces, map),
			}
			let _ = cr.stroke();
		}
		// Shapes first, points over them.
		for pass in [false, true] {
			for (i, s) in shapes.iter().enumerate() {
				let (Some(s), Some(o)) = (s, self.object(page, ti[i])) else {
					continue;
				};
				if !self.drawn(o.id) || matches!(s, Shape::Point(_)) != pass {
					continue;
				}
				let colour = colour_of(o.colour, &fg);
				let selected = self.selected.get() == Some(o.id);
				let alpha = if o.shown { 1.0 } else { 0.35 };
				// An angle's mark keeps its line: its `apst` is no line style.
				let mark = matches!(o.constructor.as_str(), "arcofa" | "dirangle_ca");
				let (weight, style) = if mark { (0, 0) } else { (o.weight, o.style) };
				super::graphs::pen(cr, weight, style, selected);
				set(&colour, alpha);
				// An arrow head at pixel (x, y) pointing along screen angle `ang`.
				let arrow = |x: f64, y: f64, ang: f64| {
					let len = 6.0 * hh;
					cr.move_to(x, y);
					cr.line_to(x - len * (ang - 0.4).cos(), y - len * (ang - 0.4).sin());
					cr.line_to(x - len * (ang + 0.4).cos(), y - len * (ang + 0.4).sin());
					cr.close_path();
					let _ = cr.fill();
				};
				match s {
					Shape::Point(p) => {
						let (x, y) = self.px_of(*p);
						cr.new_sub_path();
						cr.arc(x, y, hh * if selected { 3.5 } else { 2.5 }, 0.0, std::f64::consts::TAU);
						let _ = cr.fill();
					}
					Shape::Line(a, b) | Shape::Ray(a, b) | Shape::Segment(a, b) | Shape::Vector(a, b) => {
						// TI draws a tangent 3 units each side of its point, with arrows at both ends.
						let tangent = o.constructor == "tgline_p";
						let (lo, hi): (f64, f64) = match s {
							Shape::Line(..) if tangent => (-3.0 / a.dist(*b).max(1e-9), 3.0 / a.dist(*b).max(1e-9)),
							Shape::Line(..) => (-1e4, 1e4),
							Shape::Ray(..) => (0.0, 1e4),
							_ => (0.0, 1.0),
						};
						// Long enough to leave the widget, short enough for cairo.
						let span = (w + h) / k / a.dist(*b).max(1e-9);
						let (p0, p1) = (*a + (*b - *a) * lo.max(-span), *a + (*b - *a) * hi.min(span + 1.0));
						let ((x0, y0), (x1, y1)) = (self.px_of(p0), self.px_of(p1));
						cr.move_to(x0, y0);
						cr.line_to(x1, y1);
						let _ = cr.stroke();
						let ang = (y1 - y0).atan2(x1 - x0);
						if matches!(s, Shape::Vector(..)) || tangent {
							arrow(x1, y1, ang);
						}
						if tangent {
							arrow(x0, y0, ang + std::f64::consts::PI);
						}
					}
					Shape::Circle { centre, radius } => {
						cr.new_sub_path();
						arc_path(cr, map, *centre, *radius, ROUND);
						let _ = cr.stroke();
					}
					Shape::Arc {
						centre,
						radius,
						start,
						sweep,
					} => {
						cr.new_sub_path();
						arc_path(cr, map, *centre, *radius, (*start, *sweep));
						let _ = cr.stroke();
						// A directed angle's mark ends in an arrow, as in TI.
						if o.constructor == "dirangle_ca" {
							let end = start + sweep;
							let (ex, ey) = map.px(*centre + Pt::new(end.cos(), end.sin()) * *radius);
							arrow(ex, ey, (-end.cos()).atan2(-end.sin()));
						}
					}
					Shape::Polygon(v) => {
						// Conics are drawn as exact curves; their corners only when cairo cannot take the curve.
						let conic = figure.conic(i, &shapes);
						if !conic.is_some_and(|c| conic_path(cr, c, map, w, h)) {
							polygon_path(cr, v, map);
						}
						// A fill flips bit 8, not 16; above 24 bits (TI's 268435199) it is no fill. A parabola has none.
						let fill = o.fill.filter(|f| *f <= 0xFF_FFFF).map(|f| f ^ 0x100);
						let fill = fill.filter(|_| !matches!(conic, Some(Conic::Parabola { .. })));
						if let Some(rgb) = fill.filter(|f| *f != 0xFF_FFFF) {
							let fc = colour_of(Some(rgb ^ 0x01_0000), &fg);
							set(&fc, 0.35 * alpha);
							let _ = cr.fill_preserve();
							set(&colour, alpha);
						}
						let _ = cr.stroke();
					}
					Shape::Curve(pieces) => {
						let conic = figure.conic(i, &shapes);
						if !conic.is_some_and(|c| conic_path(cr, c, map, w, h)) {
							curve_path(cr, pieces, map);
						}
						let _ = cr.stroke();
					}
				}
			}
		}
		// The points a tool has taken, and a rubber band to the pointer.
		if let (Some(&last), Some((px, py))) = (self.taken.borrow().last(), self.pointer.get())
			&& let Some(Some(Shape::Point(p))) = self.fig_id(last).map(|i| shapes[i].clone())
		{
			let (x, y) = self.px_of(p);
			set(&fg, 0.6);
			cr.set_line_width(hh);
			let taken = self.taken.borrow().clone();
			let polygon = match (self.tool.get(), taken.as_slice()) {
				(Tool::RegularPolygon, &[centre, vertex]) => self
					.sides(centre, vertex, self.page_at(px, py))
					.zip(self.point_at(centre))
					.map(|((n, step), c)| {
						(0..n).map(move |i| p.rotate(c, -std::f64::consts::TAU * f64::from(i * step) / f64::from(n)))
					}),
				_ => None,
			};
			if let Some(corners) = polygon {
				for (k, q) in corners.enumerate() {
					let (qx, qy) = self.px_of(q);
					if k == 0 {
						cr.move_to(qx, qy);
					} else {
						cr.line_to(qx, qy);
					}
				}
				cr.close_path();
			} else if self.tool.get() == Tool::Circle {
				cr.new_sub_path();
				arc_path(cr, map, p, p.dist(map.at(px, py)), ROUND);
			} else {
				cr.move_to(x, y);
				cr.line_to(px, py);
			}
			let _ = cr.stroke();
		}
	}

	/// The analytic window as TI shows it on a Geometry page: a frame round the axes' rectangle, the grid, the axes
	/// with arrows at the right and top ends and a tick at each step; the end values are labels (`place_marks`).
	fn draw_window(&self, cr: &gtk::cairo::Context, a: Analytic, page: &Geometry) {
		let ([sx, sy, sw, sh], win) = (a.surface, a.window);
		let (du, dv) = (win.xmax - win.xmin, win.ymax - win.ymin);
		if ![sx, sy, sw, sh, win.xmin, win.ymin, du, dv]
			.iter()
			.all(|v| v.is_finite())
			|| sw <= 0.0
			|| sh <= 0.0
			|| du <= 0.0
			|| dv <= 0.0
		{
			return;
		}
		let at = |u: f64, v: f64| self.px_of(Pt::new(sx + (u - win.xmin) / du * sw, sy + (v - win.ymin) / dv * sh));
		let fg = self.area.color();
		cr.set_source_rgba(f64::from(fg.red()), f64::from(fg.green()), f64::from(fg.blue()), 1.0);
		cr.set_line_width(HH);
		let ((x0, y0), (x1, y1)) = (at(win.xmin, win.ymax), at(win.xmax, win.ymin));
		cr.rectangle(x0, y0, x1 - x0, y1 - y0);
		let _ = cr.stroke();
		let step = |ty: f64| {
			page.objects
				.iter()
				.find(|o| o.constructor == "axistic" && o.param("ty") == Some(ty))
				.and_then(|o| o.value)
				.filter(|s| s.is_finite() && *s > 0.0)
		};
		// At most 200 ticks a side: a hostile step could ask for millions. Counted in integers: far from 0, `k + 1.0`
		// can equal `k`.
		let marks = |lo: f64, hi: f64, s: Option<f64>| {
			s.filter(|s| (hi - lo) / s <= 200.0)
				.map(|s| nspire_plot::ticks(lo, hi, s))
				.unwrap_or_default()
		};
		// View ▸ Grid at the tick steps, under the axes: black at 15 % is TI's light grey 0xDADADA on white; a dark
		// page needs more to show it.
		if a.grid > 0 {
			let alpha = if dark(&fg) { 0.3 } else { 0.15 };
			cr.set_source_rgba(f64::from(fg.red()), f64::from(fg.green()), f64::from(fg.blue()), alpha);
			cr.set_line_width(1.0);
			let xs: Vec<f64> = marks(win.xmin, win.xmax, step(0.0))
				.into_iter()
				.map(|t| at(t, 0.0).0)
				.collect();
			let ys: Vec<f64> = marks(win.ymin, win.ymax, step(1.0))
				.into_iter()
				.map(|t| at(0.0, t).1)
				.collect();
			for &x in &xs {
				if a.grid == 2 {
					cr.move_to(x, y0);
					cr.line_to(x, y1);
				}
				for &y in ys.iter().filter(|_| a.grid == 1) {
					cr.rectangle(x - HH / 2.0, y - HH / 2.0, HH, HH);
				}
			}
			for &y in ys.iter().filter(|_| a.grid == 2) {
				cr.move_to(x0, y);
				cr.line_to(x1, y);
			}
			if a.grid == 2 {
				let _ = cr.stroke();
			} else {
				let _ = cr.fill();
			}
			cr.set_source_rgba(f64::from(fg.red()), f64::from(fg.green()), f64::from(fg.blue()), 1.0);
			cr.set_line_width(HH);
		}
		if !a.axes {
			return;
		}
		let len = 3.0 * HH;
		for (x_axis, lo, hi, step) in [
			(true, win.xmin, win.xmax, step(0.0)),
			(false, win.ymin, win.ymax, step(1.0)),
		] {
			let (other_lo, other_hi) = if x_axis {
				(win.ymin, win.ymax)
			} else {
				(win.xmin, win.xmax)
			};
			if !(other_lo..=other_hi).contains(&0.0) {
				continue;
			}
			let p = |t: f64| if x_axis { at(t, 0.0) } else { at(0.0, t) };
			let ((ax, ay), (bx, by)) = (p(lo), p(hi));
			cr.move_to(ax, ay);
			cr.line_to(bx, by);
			// The arrow head at the far end.
			let (ux, uy) = if x_axis { (1.0, 0.0) } else { (0.0, -1.0) };
			cr.move_to(bx - ux * 2.0 * len - uy * len, by - uy * 2.0 * len + ux * len);
			cr.line_to(bx, by);
			cr.line_to(bx - ux * 2.0 * len + uy * len, by - uy * 2.0 * len - ux * len);
			for t in marks(lo, hi, step) {
				let (tx, ty) = p(t);
				cr.move_to(tx - uy * len, ty + ux * len);
				cr.line_to(tx + uy * len, ty - ux * len);
			}
		}
		let _ = cr.stroke();
	}

	/// Put names and measurement texts where TI stores them, points' names following their points.
	fn place_marks(&self) {
		// A drag moves the labels there are: no new widgets at each motion.
		let mut old = std::mem::take(&mut *self.labels.borrow_mut()).into_iter();
		let page = self.page.borrow();
		let Some(page) = page.as_ref() else {
			old.for_each(|(l, _)| self.marks.remove(&l));
			return;
		};
		let shapes = self.figure.borrow().shapes();
		let ti = self.ti.borrow();
		let index: HashMap<u32, usize> = ti.iter().enumerate().map(|(i, &t)| (t, i)).collect();
		let point_at = |id: u32| match index.get(&id).map(|&i| &shapes[i]) {
			Some(Some(Shape::Point(p))) => Some(*p),
			_ => None,
		};
		// Measurements follow the figure as it is dragged.
		let measured = page.texts(&shapes, &ti);
		let mut labels = Vec::new();
		let naming = self.naming.borrow();
		let fg = self.area.color();
		// TI draws names in italics, a function's label in its graph's colour.
		let mut put = |text: &str, at: Pt, name: bool, id: Option<u32>, faint: bool, colour: Option<u32>| {
			let plain = glib::markup_escape_text(text);
			let markup = if name {
				format!("<i>{plain}</i>")
			} else {
				plain.to_string()
			};
			let markup = match colour.map(|c| graph_colour(c, &fg)).filter(|c| *c != fg) {
				Some(c) => {
					let byte = |v: f32| (v * 255.0).round() as u8;
					let hex = format!("{:02x}{:02x}{:02x}", byte(c.red()), byte(c.green()), byte(c.blue()));
					format!("<span foreground=\"#{hex}\">{markup}</span>")
				}
				None => markup,
			};
			// TI stores a text's top left corner.
			let (x, y) = self.px_of(at);
			let l = match old.next() {
				Some((l, _)) => {
					if l.label() != markup {
						l.set_markup(&markup);
					}
					self.marks.move_(&l, x, y);
					l
				}
				None => {
					let l = gtk::Label::new(None);
					l.set_markup(&markup);
					self.marks.put(&l, x, y);
					l
				}
			};
			l.set_opacity(if faint { 0.35 } else { 1.0 });
			labels.push((l, id));
		};
		if let Some((id, text)) = naming.as_ref()
			&& let Some(p) = point_at(*id)
		{
			put(text, p, true, None, false, None);
		}
		// Regular Polygon's sides by the pointer, as TI shows them: `{8}`.
		if let (Tool::RegularPolygon, &[centre, vertex], Some((px, py))) =
			(self.tool.get(), self.taken.borrow().as_slice(), self.pointer.get())
		{
			let at = self.page_at(px, py);
			if let Some((n, step)) = self.sides(centre, vertex, at) {
				let text = if step == 1 {
					format!("{{{n}}}")
				} else {
					format!("{{{n}/{step}}}")
				};
				put(&text, at + Pt::new(0.4, 0.4), false, None, false, None);
			}
		}
		if let Some((at, text)) = self.typing.borrow().as_ref() {
			// A typed value shows half a unit above the click, a text at it.
			let lift = if self.tool.get() == Tool::Text { 0.0 } else { 0.5 };
			put(&format!("{text}|"), *at + Pt::new(0.0, lift), false, None, false, None);
		}
		// Hide/Show shows hidden texts and names faint.
		let all = self.tool.get() == Tool::HideShow;
		for o in page
			.objects
			.iter()
			.filter(|o| (o.shown || all) && matches!(o.class.as_str(), "label" | "text"))
		{
			let live = measured.get(&o.id);
			// Under a layer the Graphs page shows its own labels.
			if self.host.is_some() && self.of_graphs.borrow().contains(&o.id) {
				continue;
			}
			let Some(text) = live
				.map(|(t, _)| t.as_str())
				.or(o.text.as_deref())
				.filter(|t| !t.is_empty())
			else {
				continue;
			};
			if naming.as_ref().is_some_and(|(id, _)| o.parents == [*id]) {
				continue;
			}
			// A function's label hangs on its graph in the analytic window, and only while the window shows.
			if o.constructor == "lbl_g" {
				if let Some((at, colour)) = o.parents.first().and_then(|&g| self.curve_label(g)) {
					put(text, at, false, None, false, Some(colour));
				}
				continue;
			}
			// A name goes with its hidden point.
			if o.constructor == "lbl_p" && o.parents.first().is_some_and(|&p| !self.shown(p)) {
				continue;
			}
			// Names, measurements and free texts; the analytic window's labels only while it shows.
			let owner = o.parents.first().and_then(|p| self.object(page, *p));
			let free = o.class == "text" && o.parents.is_empty();
			let frame = !free
				&& owner.is_none_or(|q| {
					nspire_doc::apps::ANALYTIC.contains(&q.class.as_str())
						|| q.class == "number" && q.constructor == "axisval"
						|| q.constructor == "axistic"
				});
			if frame && !page.analytic {
				continue;
			}
			// Hide Axes takes the window's numbers and axis names; Hide Axes End Values the end values only.
			let (axes, ends) = self.analytic.borrow().map_or((true, true), |a| (a.axes, a.end_values));
			if frame && (!axes || !ends && owner.is_some_and(|q| q.constructor == "axisval")) {
				continue;
			}
			// A name hangs at its point plus its offset; other texts stay where TI put them.
			let at = match (o.constructor.as_str(), o.parents.first().and_then(|&p| point_at(p))) {
				("lbl_p", Some(p)) => Some(p + Pt::new(o.param("dx").unwrap_or(0.0), o.param("dy").unwrap_or(0.0))),
				_ => live.map(|(_, at)| *at).or(o.at.map(|[x, y]| Pt::new(x, y))),
			};
			if let Some(at) = at {
				let faint = !o.shown || owner.is_some_and(|q| !q.shown);
				// The window's labels take no clicks: a page keeps its 21 analytic objects.
				put(
					text,
					at,
					o.constructor == "lbl_p",
					(!frame).then_some(o.id),
					faint,
					None,
				);
			}
		}
		drop(put);
		old.for_each(|(l, _)| self.marks.remove(&l));
		*self.labels.borrow_mut() = labels;
	}

	/// The text or name under widget pixel `(x, y)` (TI id).
	fn hit_label(&self, x: f64, y: f64) -> Option<u32> {
		self.labels.borrow().iter().find_map(|(l, id)| {
			let (lx, ly) = self.marks.child_position(l);
			let inside =
				(lx..=lx + f64::from(l.width())).contains(&x) && (ly..=ly + f64::from(l.height())).contains(&y);
			id.filter(|_| inside)
		})
	}

	/// The number whose text is under widget pixel `(x, y)`: a measurement, a typed value or a result.
	fn hit_number(&self, x: f64, y: f64) -> Option<u32> {
		let page = self.page.borrow();
		let text = self.object(page.as_ref()?, self.hit_label(x, y)?)?;
		text.parents
			.first()
			.filter(|&&n| self.class(n).as_deref() == Some("number"))
			.copied()
	}

	/// The shown object under widget pixel `(x, y)` (TI id): a point first, then an outline, then a filled shape.
	fn hit(&self, x: f64, y: f64, points_only: bool) -> Option<u32> {
		let at = self.page_at(x, y);
		let k = self.map().k();
		let figure = self.figure.borrow();
		let shapes = figure.shapes();
		let ti = self.ti.borrow();
		let near = |want: &dyn Fn(&Shape) -> bool| {
			shapes
				.iter()
				.enumerate()
				.filter_map(|(i, s)| Some((i, s.as_ref()?)))
				.filter(|(i, s)| want(s) && self.clickable(ti[*i]))
				.map(|(i, s)| (i, distance(&figure, &shapes, i, s, at) * k))
				.filter(|(_, d)| *d <= NEAR)
				.min_by(|a, b| a.1.total_cmp(&b.1))
				.map(|(i, _)| ti[i])
		};
		near(&|s| matches!(s, Shape::Point(_)))
			.or_else(|| {
				if points_only {
					None
				} else {
					near(&|s| !matches!(s, Shape::Point(_)))
				}
			})
			.or_else(|| {
				// Inside a shape a Graphs page pans, or takes its own graphs.
				(!points_only && self.host.is_none())
					.then(|| shapes.iter().enumerate().rev())
					.into_iter()
					.flatten()
					// A locus is a path, not an area.
					.find(|(i, s)| {
						s.as_ref().is_some_and(|s| s.contains(at))
							&& self.drawn(ti[*i])
							&& self.class(ti[*i]).as_deref() != Some("polyline")
					})
					.map(|(i, _)| ti[i])
			})
	}

	/// The shown object nearest widget pixel `(x, y)` that a tool step can take; a point near enough wins over a
	/// line through it, as in [`Self::hit`].
	fn hit_fitting(&self, x: f64, y: f64, want: Takes) -> Option<u32> {
		let at = self.page_at(x, y);
		let k = self.map().k();
		let figure = self.figure.borrow();
		let shapes = figure.shapes();
		let ti = self.ti.borrow();
		let page = self.page.borrow();
		let page = page.as_ref()?;
		shapes
			.iter()
			.enumerate()
			.filter_map(|(i, s)| Some((i, ti[i], s.as_ref()?)))
			.filter(|(_, t, _)| {
				self.object(page, *t).is_some_and(|o| o.shown && want.fits(&o.class)) && self.reachable(page, *t)
			})
			.map(|(i, t, s)| {
				(
					t,
					!matches!(s, Shape::Point(_)),
					distance(&figure, &shapes, i, s, at) * k,
				)
			})
			.filter(|(_, _, d)| *d <= NEAR)
			.min_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)))
			.map(|(t, _, _)| t)
	}

	fn class(&self, ti: u32) -> Option<String> {
		let page = self.page.borrow();
		self.object(page.as_ref()?, ti).map(|o| o.class.clone())
	}

	/// Drawn and clickable: shown, or hidden while Hide/Show is on.
	fn shown(&self, ti: u32) -> bool {
		let page = self.page.borrow();
		let all = self.tool.get() == Tool::HideShow;
		page.as_ref()
			.and_then(|p| self.object(p, ti))
			.is_some_and(|o| o.shown || all)
	}

	/// Drawn by this view, not by the axes and graphs under it.
	fn drawn(&self, ti: u32) -> bool {
		self.shown(ti) && !self.of_graphs.borrow().contains(&ti)
	}

	/// Whether a tool can take object `ti` here: of the axes and graphs only what their window shows.
	fn reachable(&self, page: &Geometry, ti: u32) -> bool {
		if !self.of_graphs.borrow().contains(&ti) {
			return true;
		}
		let axes = || page.objects.iter().any(|o| o.class == "axes_system" && o.shown);
		(page.graphing || page.analytic)
			&& self.object(page, ti).is_some_and(|o| match o.class.as_str() {
				"axis" => axes(),
				class => class == "graph" || class == "point",
			})
	}

	/// Under a click: what this view draws, and for a tool that builds also the points Analyze Graph found.
	fn clickable(&self, ti: u32) -> bool {
		let page = self.page.borrow();
		self.drawn(ti)
			|| !self.tool.get().takes().is_empty()
				&& self.shown(ti)
				&& page
					.as_ref()
					.is_some_and(|p| self.object(p, ti).is_some_and(|o| o.class == "point") && self.reachable(p, ti))
	}

	fn apply(&self, label: &str, edit: GeometryEdit) -> Option<u32> {
		let tab = self.tab.upgrade()?;
		let before = self
			.page
			.borrow()
			.as_ref()
			.map_or(0, |p| p.objects.iter().map(|o| o.id).max().unwrap_or(0));
		let ok = tab.transaction(
			label,
			vec![Edit::Geometry { pane: self.pane, edit }],
			Some(self.pane),
			true,
		);
		self.reload();
		let after = self
			.page
			.borrow()
			.as_ref()
			.map_or(0, |p| p.objects.iter().map(|o| o.id).max().unwrap_or(0));
		(ok && after > before).then_some(after)
	}

	/// A click with the current tool at widget pixel `(x, y)`.
	fn click(&self, x: f64, y: f64) {
		let tool = self.tool.get();
		if tool == Tool::Pointer {
			self.selected.set(self.hit(x, y, false));
			self.area.queue_draw();
			return;
		}
		if tool == Tool::Trace {
			// A point first, then a line or shape.
			if let Some(id) = self.hit(x, y, false).filter(|id| !self.traced.borrow().contains(id)) {
				self.traced.borrow_mut().push(id);
			}
			return;
		}
		if tool == Tool::HideShow {
			// A point first (its name's box starts on it), then texts and names, then the rest.
			let point = self
				.hit(x, y, false)
				.filter(|&id| self.class(id).as_deref() == Some("point"));
			let id = point.or_else(|| self.hit_label(x, y)).or_else(|| self.hit(x, y, false));
			let page = self.page.borrow();
			let hit = id.and_then(|id| Some((id, self.object(page.as_ref()?, id)?.shown)));
			drop(page);
			if let Some((id, shown)) = hit {
				self.apply("Hide/Show", GeometryEdit::Show { id, shown: !shown });
			}
			self.area.queue_draw();
			return;
		}
		if tool == Tool::Attributes {
			let page = self.page.borrow();
			let hit = self.hit_fitting(x, y, Takes::Lined).and_then(|id| {
				let o = self.object(page.as_ref()?, id)?;
				let mark = matches!(o.constructor.as_str(), "arcofa" | "dirangle_ca");
				// TI names a conic without its class's `geo` (`ellipse`, [str: phoenix/geog] 305).
				let name = o.class.trim_start_matches("geo").to_string();
				(!mark).then(|| (id, name, (o.weight.min(2), o.style.min(2))))
			});
			drop(page);
			if let (Some((id, class, now)), Some(w)) = (hit, self.tab.upgrade().and_then(|t| t.window())) {
				let v = self.clone();
				super::graphwindow::attributes(w.win.upcast_ref(), class, now, move |weight, style| {
					v.apply("Attributes", GeometryEdit::Attributes { id, weight, style });
				});
			}
			return;
		}
		if tool == Tool::Calculate {
			let taken = self.taken.borrow().clone();
			let vars = |id: u32| {
				self.page
					.borrow()
					.as_ref()
					.and_then(|p| p.variables(id))
					.map(|v| v.len())
			};
			match taken.first().and_then(|&t| vars(t)) {
				None => {
					if let Some(text) = self.hit_label(x, y).filter(|&t| vars(t).is_some()) {
						*self.taken.borrow_mut() = vec![text];
					}
				}
				Some(n) if taken.len() <= n => self.taken.borrow_mut().extend(self.hit_number(x, y)),
				Some(_) => {
					let at = self.page_at(x, y);
					self.taken.borrow_mut().clear();
					self.apply(
						"Calculate",
						GeometryEdit::Calculate {
							text: taken[0],
							values: taken[1..].to_vec(),
							at: [at.x, at.y],
						},
					);
				}
			}
			self.area.queue_draw();
			return;
		}
		if tool == Tool::Transfer {
			let value = self.taken.borrow().first().copied();
			match value {
				None => self.taken.borrow_mut().extend(self.hit_number(x, y)),
				Some(value) => {
					if let Some(on) = self.hit_fitting(x, y, Takes::Ray) {
						self.taken.borrow_mut().clear();
						self.apply("Measurement transfer", GeometryEdit::Transfer { value, on });
					}
				}
			}
			self.area.queue_draw();
			return;
		}
		let at = self.page_at(x, y);
		if tool == Tool::Text {
			if self.typing.borrow().is_none() {
				*self.typing.borrow_mut() = Some((at, String::new()));
				self.place_marks();
			}
			return;
		}
		// The second click of Circle, Line and Ray: a point it goes through (a circle), or else a radius or a
		// direction; TI keeps no new point there.
		let two_step = matches!(tool, Tool::Circle | Tool::Line | Tool::Ray);
		let first = two_step.then(|| self.taken.borrow().first().copied()).flatten();
		if let Some(from) = first {
			self.taken.borrow_mut().clear();
			let on = self.hit(x, y, true).filter(|p| *p != from);
			let c = self.fig_id(from).and_then(|i| self.figure.borrow().shapes()[i].clone());
			let edit = match (tool, on, c) {
				(Tool::Line | Tool::Ray, Some(p), _) => Some(GeometryEdit::Add {
					kind: if tool == Tool::Line {
						Construct::Line
					} else {
						Construct::Ray
					},
					parents: vec![from, p],
				}),
				(Tool::Circle, Some(p), _) => Some(GeometryEdit::Add {
					kind: Construct::Circle,
					parents: vec![from, p],
				}),
				(Tool::Circle, None, Some(Shape::Point(c))) => Some(GeometryEdit::AddCircle {
					centre: from,
					radius: c.dist(at),
				}),
				(Tool::Circle, ..) => None,
				_ => Some(GeometryEdit::AddLine {
					from,
					toward: [at.x, at.y],
					ray: tool == Tool::Ray,
				}),
			};
			let title = match tool {
				Tool::Circle => "Circle",
				Tool::Ray => "Ray",
				_ => "Line",
			};
			if let Some(edit) = edit {
				self.apply(title, edit);
			}
			self.area.queue_draw();
			return;
		}
		// The tool has its objects: this click places Length, Area or Slope's result, Point On's point, the
		// Tangent's point or the Rectangle's third corner.
		// Rotation and Dilation wait for their typed value.
		if self.typing.borrow().is_some() {
			return;
		}
		// A transformation's centre and Locus's points are points that are there already.
		if (tool == Tool::Locus || tool.transform().is_some())
			&& tool.takes().get(self.taken.borrow().len()) == Some(&Takes::Point)
		{
			if let Some(id) = self.hit(x, y, true) {
				self.take(id);
			}
			self.area.queue_draw();
			return;
		}
		let steps = self.steps(self.taken.borrow().first().copied());
		if !matches!(tool, Tool::Polygon) && !steps.is_empty() && self.taken.borrow().len() == steps.len() {
			let taken = std::mem::take(&mut *self.taken.borrow_mut());
			let place = [at.x, at.y];
			let edit = match (tool, taken.as_slice()) {
				(Tool::PointOn, &[on]) => Some(("Point On", GeometryEdit::AddPointOn { on, at: place })),
				(Tool::Tangent, &[on]) => Some(("Tangent", GeometryEdit::AddTangent { on, at: place })),
				(Tool::Rectangle, &[a, b]) => Some(("Rectangle", GeometryEdit::AddRectangle { a, b, at: place })),
				(Tool::RegularPolygon, &[centre, vertex]) => self.sides(centre, vertex, at).map(|(sides, step)| {
					(
						"Regular Polygon",
						GeometryEdit::AddRegularPolygon {
							centre,
							vertex,
							sides,
							step,
						},
					)
				}),
				_ => tool.measure().map(|kind| {
					(
						kind.title(),
						GeometryEdit::Measure {
							kind,
							of: taken.clone(),
							at: Some(place),
						},
					)
				}),
			};
			if let Some((title, edit)) = edit {
				self.apply(title, edit);
			}
			self.area.queue_draw();
			return;
		}
		// A step that takes a line, a segment or a circle: a click elsewhere does nothing.
		let want = steps.get(self.taken.borrow().len()).copied();
		if let Some(want) = want.filter(|w| *w != Takes::Point) {
			if let Some(id) = self.hit_fitting(x, y, want) {
				self.take(id);
			}
			self.area.queue_draw();
			return;
		}
		// Parabola's second click on a line takes it as the directrix (TI's `pab_fd`, run 9), not a point on it.
		let focus = (tool == Tool::Parabola)
			.then(|| self.taken.borrow().first().copied())
			.flatten();
		if let (Some(focus), None, Some(line)) = (focus, self.hit(x, y, true), self.hit_fitting(x, y, Takes::Straight))
		{
			self.taken.borrow_mut().clear();
			self.apply(
				"Parabola",
				GeometryEdit::Add {
					kind: Construct::ParabolaLine,
					parents: vec![focus, line],
				},
			);
			self.area.queue_draw();
			return;
		}
		// An existing point, a new point on the line, graph or axis under the pointer, or a free point.
		let point = self.hit(x, y, true).or_else(|| {
			let on = self
				.hit_fitting(x, y, Takes::Path)
				.filter(|id| matches!(self.class(*id).as_deref(), Some("line" | "graph" | "axis")));
			let edit = match on {
				Some(on) => GeometryEdit::AddPointOn { on, at: [at.x, at.y] },
				None => GeometryEdit::AddPoint { at: [at.x, at.y] },
			};
			let id = self.apply("Point", edit)?;
			// The new point is the last point object; its label follows it.
			self.page
				.borrow()
				.as_ref()?
				.objects
				.iter()
				.rev()
				.find(|o| o.class == "point" && o.id <= id)
				.map(|o| o.id)
		});
		let Some(point) = point else { return };
		self.placed.set(Some(point));
		if two_step {
			self.taken.borrow_mut().push(point);
		}
		self.take(point);
		self.area.queue_draw();
	}

	/// What the tool takes, `first` the object it took first: Length of a point takes a second point.
	fn steps(&self, first: Option<u32>) -> &'static [Takes] {
		let tool = self.tool.get();
		if tool == Tool::Length && first.is_some_and(|id| self.class(id).as_deref() == Some("point")) {
			return &[Takes::Point, Takes::Point];
		}
		tool.takes()
	}

	/// A building or measuring tool takes object `id`; with all it needs, it builds or measures (a measurement
	/// that is placed waits for the next click).
	fn take(&self, id: u32) {
		let tool = self.tool.get();
		let mut taken = self.taken.borrow_mut();
		// Polygon: the first corner again closes it.
		if tool == Tool::Polygon && taken.len() >= 3 && taken.first() == Some(&id) {
			let corners = std::mem::take(&mut *taken);
			drop(taken);
			self.apply("Polygon", GeometryEdit::AddPolygon(corners));
			return;
		}
		let steps = self.steps(taken.first().or(Some(&id)).copied());
		if steps.is_empty() || taken.contains(&id) {
			return;
		}
		if tool == Tool::Polygon {
			taken.push(id);
			return;
		}
		taken.push(id);
		if taken.len() < steps.len() {
			return;
		}
		if let Some(kind) = tool.build() {
			let mut parents = std::mem::take(&mut *taken);
			drop(taken);
			if kind == Construct::Compass {
				parents.reverse();
			}
			self.apply(kind.title(), GeometryEdit::Add { kind, parents });
		} else if let (Some(kind), &[first, second]) = (tool.transform(), taken.as_slice()) {
			// Two points: TI takes the first as the centre. Reflection takes the line first.
			let point = |id: u32| self.class(id).as_deref() == Some("point");
			let (of, by) = if kind == Transform::Reflection || (point(first) && point(second)) {
				(second, first)
			} else {
				(first, second)
			};
			if kind.valued() {
				// The value is typed where the second click was.
				let at = self.point_at(second).unwrap_or_default();
				*self.typing.borrow_mut() = Some((at, String::new()));
				drop(taken);
				self.place_marks();
				return;
			}
			taken.clear();
			drop(taken);
			self.apply(
				kind.title(),
				GeometryEdit::Transform {
					kind,
					of,
					by,
					value: None,
					at: [0.0, 0.0],
				},
			);
		} else if let (Tool::Locus, &[traced, driver]) = (tool, taken.as_slice()) {
			taken.clear();
			drop(taken);
			self.apply("Locus", GeometryEdit::AddLocus { traced, driver });
		} else if let (Tool::Intersection, &[a, b]) = (tool, taken.as_slice()) {
			taken.clear();
			drop(taken);
			self.apply("Intersection Point(s)", GeometryEdit::AddIntersection { a, b });
		} else if let Some(kind) = tool.measure().filter(|m| !m.placed()) {
			let of = std::mem::take(&mut *taken);
			drop(taken);
			self.apply(kind.title(), GeometryEdit::Measure { kind, of, at: None });
		}
	}

	/// Whether a press at widget pixel `(x, y)` is this view's. A layer leaves the Graphs page what its own tools
	/// and its pointer do where no object is.
	fn takes_press(&self, x: f64, y: f64) -> bool {
		let Some(host) = &self.host else {
			return true;
		};
		match self.tool.get() {
			Tool::Pointer => host().is_some_and(|(_, idle)| idle) && self.hit(x, y, false).is_some(),
			Tool::HideShow => self.hit(x, y, false).is_some() || self.hit_label(x, y).is_some(),
			Tool::Attributes => self.hit_fitting(x, y, Takes::Lined).is_some(),
			Tool::Trace => self.hit(x, y, false).is_some(),
			_ => true,
		}
	}

	/// Start a drag at widget pixel `(x, y)`: on a point or object with the pointer, the free points it rests on.
	fn drag_begin(&self, x: f64, y: f64) {
		self.input.grab_focus();
		if !matches!(self.tool.get(), Tool::Pointer | Tool::Trace) {
			return;
		}
		let Some(ti) = self.hit(x, y, false) else {
			let view = self.page.borrow().as_ref().and_then(|p| p.view);
			if let Some(view) = view {
				*self.drag.borrow_mut() = Some(Drag {
					start: self.page_at(x, y),
					points: Vec::new(),
					moved: false,
					pan: Some((view, (x, y))),
				});
			}
			return;
		};
		let fig = self.figure.borrow();
		let shapes = fig.shapes();
		let ids = self.ti.borrow();
		let Some(id) = self.fig_id(ti) else { return };
		// A point on an object moves along it; anything else moves its free points.
		let movers = match fig.get(id) {
			Some(nspire_geo::Def::PointOn { .. }) => vec![id],
			_ => fig.free_points(id),
		};
		let points = movers
			.into_iter()
			// The axes' origin is a point of the figure, not of the page.
			.filter(|&i| self.class(ids[i]).as_deref() == Some("point"))
			.filter_map(|i| match shapes.get(i)? {
				Some(Shape::Point(p)) => Some((ids[i], i, *p)),
				_ => None,
			})
			.collect();
		*self.drag.borrow_mut() = Some(Drag {
			start: self.page_at(x, y),
			points,
			moved: false,
			pan: None,
		});
	}

	fn drag_update(&self, x: f64, y: f64) {
		let now = self.page_at(x, y);
		let mut drag = self.drag.borrow_mut();
		let Some(d) = drag.as_mut() else { return };
		d.moved = true;
		if let Some(([vx, vy], (x0, y0))) = d.pan {
			drop(drag);
			if let Some(p) = self.page.borrow_mut().as_mut() {
				p.view = Some([vx - (x - x0) / K, vy + (y - y0) / K]);
			}
			self.place_marks();
			self.area.queue_draw();
			return;
		}
		let delta = now - d.start;
		let mut fig = self.figure.borrow_mut();
		// Geometry Trace leaves a copy of each traced object where it was (run 10: a copy at the drag's start too).
		let at = |shapes: &[Option<Shape>], t: u32| self.fig_id(t).and_then(|i| shapes.get(i)?.clone());
		let tracing = self.tool.get() == Tool::Trace && !self.traced.borrow().is_empty();
		let before: Vec<Option<Shape>> = if tracing {
			let shapes = fig.shapes();
			self.traced.borrow().iter().map(|&t| at(&shapes, t)).collect()
		} else {
			Vec::new()
		};
		for &(_, i, p) in &d.points {
			fig.move_point(i, p + delta);
		}
		if tracing {
			let shapes = fig.shapes();
			let mut trail = self.trail.borrow_mut();
			let corners = |s: &Shape| match s {
				Shape::Polygon(v) => v.len(),
				Shape::Curve(v) => v.iter().map(Vec::len).sum(),
				_ => 1,
			};
			let mut held: usize = trail.iter().map(corners).sum();
			for (&t, was) in self.traced.borrow().iter().zip(before) {
				if let Some(was) = was
					&& at(&shapes, t).as_ref() != Some(&was)
					&& held + corners(&was) <= TRAIL
				{
					held += corners(&was);
					trail.push(was);
				}
			}
		}
		drop(fig);
		drop(drag);
		self.place_marks();
		self.area.queue_draw();
	}

	/// The drag ends: the moved points go into the document as one step.
	fn drag_end(&self) {
		let Some(d) = self.drag.borrow_mut().take() else { return };
		if !d.moved {
			return;
		}
		if d.pan.is_some() {
			let view = self.page.borrow().as_ref().and_then(|p| p.view);
			if let Some(to) = view {
				self.apply("Pan", GeometryEdit::Pan(to));
			}
			return;
		}
		let shapes = self.figure.borrow().shapes();
		let moves: Vec<_> = d
			.points
			.iter()
			.filter_map(|&(ti, i, _)| match shapes.get(i)? {
				Some(Shape::Point(p)) => Some((ti, [p.x, p.y])),
				_ => None,
			})
			.collect();
		if !moves.is_empty() {
			self.apply("Move", GeometryEdit::Move(moves));
		}
	}

	fn add_pointer(&self) {
		let drag = gtk::GestureDrag::new();
		if self.host.is_some() {
			drag.set_propagation_phase(gtk::PropagationPhase::Capture);
		}
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_begin(move |g, x, y| {
			let Some(v) = weak.upgrade().map(GeometryView) else {
				return;
			};
			if !v.takes_press(x, y) {
				if v.selected.take().is_some() {
					v.area.queue_draw();
				}
				g.set_state(gtk::EventSequenceState::Denied);
				return;
			}
			if v.host.is_some() {
				g.set_state(gtk::EventSequenceState::Claimed);
			}
			v.drag_begin(x, y);
		});
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_update(move |g, dx, dy| {
			if let (Some(v), Some((x, y))) = (weak.upgrade(), g.start_point())
				&& dx.hypot(dy) >= 3.0
			{
				GeometryView(v).drag_update(x + dx, y + dy);
			}
		});
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_end(move |g, dx, dy| {
			let (Some(v), Some((x, y))) = (weak.upgrade().map(GeometryView), g.start_point()) else {
				return;
			};
			let denied = g
				.current_sequence()
				.is_some_and(|s| g.sequence_state(&s) == gtk::EventSequenceState::Denied);
			if denied {
				return;
			}
			let moved = v.drag.borrow().as_ref().is_some_and(|d| d.moved);
			if moved {
				v.drag_end();
			} else {
				v.drag.borrow_mut().take();
				v.commit_name();
				v.click(x + dx, y + dy);
			}
		});
		self.input.add_controller(drag);
		let motion = gtk::EventControllerMotion::new();
		let weak = Rc::downgrade(&self.0);
		motion.connect_motion(move |_, x, y| {
			if let Some(v) = weak.upgrade() {
				v.pointer.set(Some((x, y)));
				if !v.taken.borrow().is_empty() {
					v.area.queue_draw();
				}
				if v.tool.get() == Tool::RegularPolygon && v.taken.borrow().len() == 2 {
					GeometryView(v.clone()).place_marks();
				}
			}
		});
		self.input.add_controller(motion);
	}

	/// Escape ends the tool, Delete removes the selection; letters typed right after placing a point name it.
	fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		let plain = !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK);
		// A layer with nothing to do leaves the page its keys.
		if self.host.is_some()
			&& self.tool.get() == Tool::Pointer
			&& self.selected.get().is_none()
			&& self.naming.borrow().is_none()
		{
			return glib::Propagation::Proceed;
		}
		if state.contains(gdk::ModifierType::CONTROL_MASK)
			&& matches!(key, gdk::Key::g | gdk::Key::G)
			&& self.graphs.borrow().is_some()
		{
			self.show_entry(!self.entry_shown());
			return glib::Propagation::Stop;
		}
		// Ctrl and Alt keys stay the app's shortcuts while a value or text is typed.
		if plain && self.typing.borrow().is_some() {
			self.type_value(key);
			return glib::Propagation::Stop;
		}
		if let (Some(id), Some(c), true) = (self.placed.get(), key.to_unicode(), plain)
			&& (c.is_alphanumeric() || c == '\'')
		{
			let mut naming = self.naming.borrow_mut();
			match naming.as_mut() {
				Some((n, text)) if *n == id => text.push(c),
				_ => *naming = Some((id, c.to_string())),
			}
			drop(naming);
			self.place_marks();
			return glib::Propagation::Stop;
		}
		let polygon = self.tool.get() == Tool::RegularPolygon && self.taken.borrow().len() == 2;
		match key {
			// Return ends Regular Polygon with the sides the pointer shows.
			gdk::Key::Return | gdk::Key::KP_Enter if polygon => {
				if let Some((x, y)) = self.pointer.get() {
					self.click(x, y);
				}
			}
			gdk::Key::Return | gdk::Key::KP_Enter => self.commit_name(),
			gdk::Key::BackSpace if self.naming.borrow().is_some() => {
				if let Some((_, t)) = self.naming.borrow_mut().as_mut() {
					t.pop();
				}
				self.place_marks();
			}
			gdk::Key::Escape => {
				self.commit_name();
				self.set_tool(Tool::Pointer);
				if self.host.is_some() {
					self.selected.set(None);
					// The page's own tool ends too.
					return glib::Propagation::Proceed;
				}
			}
			gdk::Key::Delete | gdk::Key::BackSpace => {
				if let Some(id) = self.selected.take() {
					self.apply("Delete", GeometryEdit::Delete(vec![id]));
				}
			}
			_ => return glib::Propagation::Proceed,
		}
		glib::Propagation::Stop
	}

	/// A key while Rotation's angle or Dilation's factor is typed: Return makes the image, Escape lets it go.
	fn type_value(&self, key: gdk::Key) {
		let done = {
			let mut typing = self.typing.borrow_mut();
			let Some((_, text)) = typing.as_mut() else { return };
			match key {
				gdk::Key::Return | gdk::Key::KP_Enter => typing.take(),
				gdk::Key::Escape => {
					*typing = None;
					self.taken.borrow_mut().clear();
					None
				}
				gdk::Key::BackSpace => {
					text.pop();
					None
				}
				_ => {
					let text_tool = self.tool.get() == Tool::Text;
					if let Some(c) = key
						.to_unicode()
						.filter(|c| (text_tool && !c.is_control()) || c.is_ascii_digit() || matches!(c, '.' | '-'))
					{
						text.push(c);
					}
					None
				}
			}
		};
		if let Some((at, text)) = done {
			let taken = std::mem::take(&mut *self.taken.borrow_mut());
			let tool = self.tool.get();
			if tool == Tool::Text {
				if !text.trim().is_empty() {
					self.apply("Text", GeometryEdit::AddText { at: [at.x, at.y], text });
				}
			} else if let (Some(kind), &[first, second], Ok(value)) = (
				tool.transform(),
				taken.as_slice(),
				text.replace('\u{2212}', "-").parse::<f64>(),
			) {
				let point = |id: u32| self.class(id).as_deref() == Some("point");
				let (of, by) = if point(first) && point(second) {
					(second, first)
				} else {
					(first, second)
				};
				self.apply(
					kind.title(),
					GeometryEdit::Transform {
						kind,
						of,
						by,
						value: Some(value),
						at: [at.x, at.y],
					},
				);
			}
		}
		self.place_marks();
		self.area.queue_draw();
	}

	/// Regular Polygon's sides and star step for the pointer at `at`, by the angle it has turned about the centre
	/// from the corner ([`nspire_geo::regular_sides`]).
	fn sides(&self, centre: u32, vertex: u32, at: Pt) -> Option<(u32, u32)> {
		let (c, v) = (self.point_at(centre)?, self.point_at(vertex)?);
		let turn = ((v - c).angle() - (at - c).angle()).to_degrees();
		nspire_geo::regular_sides((turn + 180.0).rem_euclid(360.0) - 180.0)
	}

	/// The position of point `ti` now.
	fn point_at(&self, ti: u32) -> Option<Pt> {
		let i = self.fig_id(ti)?;
		match self.figure.borrow().shapes().get(i)? {
			Some(Shape::Point(p)) => Some(*p),
			_ => None,
		}
	}

	/// The typed name goes to its point as one step.
	fn commit_name(&self) {
		self.placed.set(None);
		let naming = self.naming.borrow_mut().take();
		if let Some((id, name)) = naming {
			self.apply("Label", GeometryEdit::Rename { id, name });
		}
	}

	/// Choose a tool; the points it had taken are let go.
	pub fn set_tool(&self, tool: Tool) {
		self.commit_name();
		self.tool.set(tool);
		self.taken.borrow_mut().clear();
		self.typing.borrow_mut().take();
		self.input
			.set_cursor_from_name(Some(if tool == Tool::Pointer { "default" } else { "crosshair" }));
		// A layer's pointer is what is left when the page's own tools and its entry line work.
		if self.host.is_none() || tool != Tool::Pointer {
			self.input.grab_focus();
		}
		// Hide/Show shows hidden names while it is on.
		self.place_marks();
		self.area.queue_draw();
	}

	/// The page's menu: Geometry's, or Graphs' while the analytic window shows.
	pub fn tools(&self) -> Vec<crate::model::calcmenu::Item> {
		let page = self.page.borrow();
		let (analytic, scale) = page.as_ref().map_or((false, true), |p| (p.analytic, p.scale_bar));
		crate::model::geometrymenu::menu(analytic, scale, self.entry_shown())
	}

	/// A View item of the analytic window as one undo step, as on a Graphs page.
	fn window_view(&self, edit: GraphsEdit) {
		if let Some(tab) = self.tab.upgrade() {
			tab.apply_from(Edit::Graphs { pane: self.pane, edit }, Some(self.pane));
			self.reload();
		}
	}

	/// The tool in use.
	pub fn tool(&self) -> Tool {
		self.tool.get()
	}

	/// Give the keyboard to the drawing.
	pub fn focus(&self) {
		self.input.grab_focus();
	}

	/// A `win.geometry-menu` command.
	pub fn menu(&self, command: &str) {
		let tool = match command {
			"delete-all" => {
				self.set_tool(Tool::Pointer);
				// TI asks first (run 7).
				if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
					let v = self.clone();
					glib::spawn_future_local(async move {
						let question = "Are you sure you want to delete everything?";
						if super::dialogs::ask(&w.win, "Delete all", question, &["Yes", "No"], 0).await == Some(0) {
							v.apply("Delete All", GeometryEdit::DeleteAll);
						}
					});
				}
				return;
			}
			"settings" => {
				let now = self.page.borrow().as_ref().map_or((4, 2), |p| (p.digits, p.angle));
				if let Some(tab) = self.tab.upgrade() {
					settings(&tab, now);
				}
				return;
			}
			"analytic-window" => {
				let shown = self.page.borrow().as_ref().is_some_and(|p| p.analytic);
				self.apply(
					if shown {
						"Hide Analytic Window"
					} else {
						"Show Analytic Window"
					},
					GeometryEdit::AnalyticWindow(!shown),
				);
				// TI puts the caret in the entry line (run 9).
				if !shown {
					self.show_entry(true);
				}
				return;
			}
			"scale" => {
				let shown = self.page.borrow().as_ref().is_some_and(|p| p.scale_bar);
				self.apply(
					if shown { "Hide Scale" } else { "Show Scale" },
					GeometryEdit::ScaleBar(!shown),
				);
				return;
			}
			"entry-line" => {
				self.show_entry(!self.entry_shown());
				return;
			}
			"function" => {
				self.show_entry(true);
				return;
			}
			"hide-axes" | "hide-end-values" | "grid-none" | "grid-dots" | "grid-lines" => {
				let Some(a) = *self.analytic.borrow() else { return };
				self.window_view(match command {
					"hide-axes" => GraphsEdit::SetAxes(!a.axes),
					"hide-end-values" => GraphsEdit::SetEndValues(!a.end_values),
					"grid-none" => GraphsEdit::SetGrid(0),
					"grid-dots" => GraphsEdit::SetGrid(1),
					_ => GraphsEdit::SetGrid(2),
				});
				return;
			}
			"erase-trace" => {
				self.traced.borrow_mut().clear();
				self.trail.borrow_mut().clear();
				self.area.queue_draw();
				return;
			}
			"pointer" => Tool::Pointer,
			"hide-show" => Tool::HideShow,
			"geometry-trace" => Tool::Trace,
			"text" => Tool::Text,
			"point" => Tool::Point,
			"segment" => Tool::Segment,
			"line" => Tool::Line,
			"ray" => Tool::Ray,
			"vector" => Tool::Vector,
			"circle" => Tool::Circle,
			"triangle" => Tool::Triangle,
			"perpendicular" => Tool::Perpendicular,
			"parallel" => Tool::Parallel,
			"perpendicular-bisector" => Tool::PerpBisector,
			"angle-bisector" => Tool::AngleBisector,
			"midpoint" => Tool::Midpoint,
			"length" => Tool::Length,
			"area" => Tool::Area,
			"slope" => Tool::Slope,
			"angle" => Tool::Angle,
			"directed-angle" => Tool::DirAngle,
			"regular-polygon" => Tool::RegularPolygon,
			"locus" => Tool::Locus,
			"point-on" => Tool::PointOn,
			"tangent" => Tool::Tangent,
			"circle-arc" => Tool::Arc,
			"ellipse" => Tool::Ellipse,
			"hyperbola" => Tool::Hyperbola,
			"conic-five-points" => Tool::Conic5,
			"parabola" => Tool::Parabola,
			"rectangle" => Tool::Rectangle,
			"compass" => Tool::Compass,
			"intersection" => Tool::Intersection,
			"polygon" => Tool::Polygon,
			"symmetry" => Tool::Symmetry,
			"reflection" => Tool::Reflection,
			"translation" => Tool::Translation,
			"rotation" => Tool::Rotation,
			"dilation" => Tool::Dilation,
			"attributes" => Tool::Attributes,
			"measurement-transfer" => Tool::Transfer,
			"calculate" => Tool::Calculate,
			_ => return,
		};
		self.set_tool(tool);
	}

	/// For tests: a click on the page at page point `(x, y)` with the current tool.
	pub fn click_page(&self, x: f64, y: f64) {
		let (px, py) = self.px_of(Pt::new(x, y));
		self.commit_name();
		self.click(px, py);
	}

	/// For tests: a drag with the pointer from page point `from` to `to`.
	pub fn drag_page(&self, from: (f64, f64), to: (f64, f64)) {
		let (x0, y0) = self.px_of(Pt::new(from.0, from.1));
		let (x1, y1) = self.px_of(Pt::new(to.0, to.1));
		self.drag_begin(x0, y0);
		self.drag_update(x1, y1);
		self.drag_end();
	}

	/// For tests: the selected object.
	pub fn selected(&self) -> Option<u32> {
		self.selected.get()
	}

	/// For tests: the copies Geometry Trace has left.
	pub fn trace_marks(&self) -> Vec<Shape> {
		self.trail.borrow().clone()
	}

	/// For tests: the functions the analytic window draws.
	pub fn curve_names(&self) -> Vec<String> {
		self.curves
			.borrow()
			.iter()
			.filter(|c| c.visible && c.compiled.is_some())
			.map(|c| c.name.clone())
			.collect()
	}

	/// For tests: the drawn function `name` at `x`.
	pub fn curve_value(&self, name: &str, x: f64) -> Option<f64> {
		let curves = self.curves.borrow();
		curves
			.iter()
			.find(|c| c.name == name)?
			.compiled
			.as_ref()
			.map(|f| f.eval(x))
	}

	/// For tests: whether the scale bar shows.
	pub fn scale_shown(&self) -> bool {
		self.scale.is_visible()
	}

	/// For tests: the names and measurements shown.
	pub fn mark_texts(&self) -> Vec<String> {
		self.labels.borrow().iter().map(|(l, _)| l.text().to_string()).collect()
	}
}

/// Settings ▸ Settings...: TI's Graphs & Geometry Settings, here Display Digits (Float 1 to Float 12) and Geometry
/// Angle. OK changes every Graphs & Geometry page's measurements, then the document's settings, as one step.
// ponytail: TI's Auto, Float and Fix digits, Graphing Angle, Grid and the check boxes are not offered.
fn settings(tab: &DocTab, (digits, angle): (u8, u8)) {
	let Some(w) = tab.window() else { return };
	let dlg = gtk::Window::builder()
		.title("Graphs & Geometry Settings")
		.transient_for(&w.win)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
	let floats: Vec<String> = (1..=12).map(|n| format!("Float {n}")).collect();
	let floats: Vec<&str> = floats.iter().map(String::as_str).collect();
	let rows = [
		(
			"display-digits",
			"Display Digits:",
			&floats[..],
			u32::from(digits.clamp(1, 12)) - 1,
		),
		(
			"geometry-angle",
			"Geometry Angle:",
			&["Radian", "Degree", "Gradian"][..],
			u32::from(angle.clamp(1, 3)) - 1,
		),
	];
	let mut lists = Vec::new();
	for (row, (name, label, items, selected)) in (0..).zip(rows) {
		let list = gtk::DropDown::from_strings(items);
		list.set_widget_name(name);
		list.set_selected(selected);
		list.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
		grid.attach(&gtk::Label::builder().label(label).xalign(1.0).build(), 0, row, 1, 1);
		grid.attach(&list, 1, row, 1, 1);
		lists.push(list);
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
	let weak = tab.downgrade();
	ok.connect_clicked(move |b| {
		let pick = |i: usize| u8::try_from(lists[i].selected()).unwrap_or(0) + 1;
		let (d, a) = (pick(0), pick(1));
		if let Some(t) = weak.upgrade()
			&& (d, a) != (digits, angle)
		{
			// The pages first: they convert their angles from the unit the document still holds.
			let mut edits: Vec<Edit> = {
				let doc = t.doc.borrow();
				doc.problems()
					.flat_map(|p| p.pages().collect::<Vec<_>>())
					.flat_map(|p| p.panes().collect::<Vec<_>>())
					.filter(|p| Geometry::of(p).is_ok())
					.map(|p| Edit::Geometry {
						pane: p.id(),
						edit: GeometryEdit::Settings { digits: d, angle: a },
					})
					.collect()
			};
			// Only what changed: a document's Auto or Fix digits stay when only the angle changes.
			for (name, value, changed) in [("gg_ddig", d + 1, d != digits), ("gg_geomang", a, a != angle)] {
				if changed {
					edits.push(Edit::SetSetting {
						name: name.to_owned(),
						value: value.to_string(),
					});
				}
			}
			t.transaction("Change Settings", edits, None, false);
		}
		super::dialogs::close_window(b);
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}

#[cfg(test)]
mod tests {
	use super::*;
	use gtk::cairo::{Context, Format, ImageSurface, PathSegment};

	/// The widget the tests draw in, and the view of a new Geometry page.
	const W: f64 = 480.0;
	const H: f64 = 326.0;
	const VIEW: [f64; 2] = [33.9622641509434, 59.9245283018868];

	/// The drawn path of conic `c` at magnification `z`, flattened by cairo to its tolerance, in widget pixels; true
	/// where a piece starts.
	fn drawn(c: Conic, z: f64, view: [f64; 2]) -> Vec<(f64, f64, bool)> {
		let s = ImageSurface::create(Format::ARgb32, 4, 4).unwrap();
		let cr = Context::new(&s).unwrap();
		cr.scale(z, z);
		assert!(conic_path(&cr, c, Map::page(view), W, H));
		let path = cr.copy_path_flat().unwrap();
		path.iter()
			.filter_map(|seg| match seg {
				PathSegment::MoveTo((x, y)) => Some((x, y, true)),
				PathSegment::LineTo((x, y)) => Some((x, y, false)),
				_ => None,
			})
			.collect()
	}

	/// How far widget pixel `q` is from conic `c`, in page units (an upper bound).
	fn off(c: Conic, view: [f64; 2], q: (f64, f64)) -> f64 {
		let p = Map::page(view).at(q.0, q.1);
		match c {
			Conic::Ellipse { centre, u, v } => {
				// Back onto the unit circle, then the point of the ellipse at that angle.
				let d = p - centre;
				let det = u.x * v.y - v.x * u.y;
				let (a, b) = ((d.x * v.y - v.x * d.y) / det, (u.x * d.y - d.x * u.y) / det);
				let t = b.atan2(a);
				p.dist(centre + u * t.cos() + v * t.sin())
			}
			Conic::Parabola { focus, vertex } => {
				let fp = focus.dist(vertex);
				let axis = (focus - vertex).unit().unwrap();
				let (s, h) = ((p - vertex).dot(axis.perp()), (p - vertex).dot(axis));
				let across = (h - s * s / (4.0 * fp)).abs();
				let along = (s.abs() - (4.0 * fp * h.max(0.0)).sqrt()).abs();
				across.min(along)
			}
			Conic::Hyperbola { centre, u, v } => {
				// Back to `±cosh s, sinh s`, then the point of that branch at `s`.
				let d = p - centre;
				let det = u.x * v.y - v.x * u.y;
				let (a, b) = ((d.x * v.y - v.x * d.y) / det, (u.x * d.y - d.x * u.y) / det);
				let s = b.asinh();
				p.dist(centre + u * (a.signum() * s.cosh()) + v * s.sinh())
			}
		}
	}

	fn conics() -> [Conic; 5] {
		let turn = |deg: f64, l: f64| Pt::new(deg.to_radians().cos(), deg.to_radians().sin()) * l;
		[
			Conic::Ellipse {
				centre: Pt::new(48.0, 50.0),
				u: turn(30.0, 4.0),
				v: turn(120.0, 2.5),
			},
			Conic::Ellipse {
				centre: Pt::new(40.0, 45.0),
				u: turn(-10.0, 30.0),
				v: turn(80.0, 0.3),
			},
			Conic::Parabola {
				focus: Pt::new(50.0, 49.0),
				vertex: Pt::new(50.0, 48.0),
			},
			Conic::Parabola {
				focus: Pt::new(44.0, 52.0),
				vertex: Pt::new(45.5, 53.0),
			},
			Conic::Hyperbola {
				centre: Pt::new(50.0, 49.0),
				u: turn(20.0, 3.0),
				v: turn(110.0, 2.0),
			},
		]
	}

	/// A hyperbola's two branches reach the widget's edges wherever the page is panned, and the drawing stays finite.
	#[test]
	fn drawn_hyperbolas_reach_the_window_edges() {
		let c = conics()[4];
		let Conic::Hyperbola { centre, u, v } = c else { panic!() };
		for view in [VIEW, [20.0, 80.0], [45.0, 140.0], [-300.0, 1000.0]] {
			let pts = drawn(c, 1.0, view);
			let lines: Vec<Shape> = pts
				.windows(2)
				.filter(|p| !p[1].2)
				.map(|p| Shape::Segment(Pt::new(p[0].0, p[0].1), Pt::new(p[1].0, p[1].1)))
				.collect();
			let mut crossed = 0;
			for side in [1.0, -1.0] {
				for k in -20_000..=20_000 {
					let s = f64::from(k) / 1000.0;
					let (x, y) = Map::page(view).px(centre + u * (side * s.cosh()) + v * s.sinh());
					if (0.0..=W).contains(&x) && (0.0..=H).contains(&y) {
						crossed += 1;
						let near = lines.iter().map(|l| l.distance(Pt::new(x, y)));
						assert!(
							near.fold(f64::INFINITY, f64::min) < 1.0,
							"{view:?}: ({x}, {y}) not drawn"
						);
					}
				}
			}
			assert!(view != VIEW || crossed > 0, "the hyperbola misses the widget");
		}
	}

	/// A click on a parabola or a hyperbola far beyond the 100 units the figure keeps of it is on the curve.
	#[test]
	fn far_clicks_hit_parabolas_and_hyperbolas() {
		let mut f = Figure::new();
		let mut p = |x: f64, y: f64| f.add(nspire_geo::Def::Point(Pt::new(x, y))).unwrap();
		let (fo, v) = (p(0.0, 1.0), p(0.0, 0.0));
		let (g, h, t) = (p(-2.0, 0.0), p(2.0, 0.0), p(1.0, 0.0));
		let parabola = f.add(nspire_geo::Def::Parabola(fo, v)).unwrap();
		let hyperbola = f.add(nspire_geo::Def::Hyperbola(g, h, t)).unwrap();
		let shapes = f.shapes();
		// y = x²/4 at x = 400, and x² − y²/3 = 1 at y = 600.
		for (id, at) in [
			(parabola, Pt::new(400.0, 40_000.0)),
			(hyperbola, Pt::new(-(1.0f64 + 120_000.0).sqrt(), 600.0)),
		] {
			let s = shapes[id].as_ref().unwrap();
			assert!(s.distance(at) > 1.0, "the kept corners reach {at:?}");
			let d = distance(&f, &shapes, id, s, at);
			assert!(d * K < 0.5, "{at:?} is {d} off the curve");
		}
	}

	/// At 100 %, 150 %, 300 % and 500 % every point cairo draws of a conic lies on it within one screen pixel.
	#[test]
	fn drawn_conics_lie_on_the_curve_at_every_zoom() {
		for z in [100, 150, 300, 500].map(crate::ui::zoom::scale) {
			for c in conics() {
				let pts = drawn(c, z, VIEW);
				assert!(pts.len() > 8, "{c:?} at {z}: {} points", pts.len());
				for (x, y, _) in pts {
					let q = (x, y);
					let d = off(c, VIEW, q) * K * z;
					assert!(d < 1.0, "{c:?} at {z}: {q:?} is {d} px off");
				}
			}
		}
	}

	/// A parabola reaches the widget's edges however the page is panned: every point of it inside the widget is
	/// within a pixel of what is drawn, and the drawing stays near the widget.
	#[test]
	fn drawn_parabolas_reach_the_window_edges() {
		for view in [VIEW, [20.0, 80.0], [45.0, 140.0], [-30.0, 1000.0]] {
			let mut crossed = 0;
			for c in conics() {
				let Conic::Parabola { focus, vertex } = c else { continue };
				let pts = drawn(c, 1.0, view);
				let lines: Vec<Shape> = pts
					.windows(2)
					.filter(|p| !p[1].2)
					.map(|p| Shape::Segment(Pt::new(p[0].0, p[0].1), Pt::new(p[1].0, p[1].1)))
					.collect();
				assert!(
					pts.iter().all(|(x, y, _)| x.abs() < 10.0 * W && y.abs() < 10.0 * H),
					"{view:?}"
				);
				let fp = focus.dist(vertex);
				let axis = (focus - vertex).unit().unwrap();
				for k in -200_000..=200_000 {
					let s = f64::from(k) / 100.0;
					let (x, y) = Map::page(view).px(vertex + axis.perp() * s + axis * (s * s / (4.0 * fp)));
					if (0.0..=W).contains(&x) && (0.0..=H).contains(&y) {
						crossed += 1;
						let near = lines.iter().map(|l| l.distance(Pt::new(x, y)));
						assert!(
							near.fold(f64::INFINITY, f64::min) < 1.0,
							"{view:?} {c:?}: ({x}, {y}) not drawn"
						);
					}
				}
			}
			assert!(crossed > 0, "{view:?}: no parabola crosses the widget");
		}
	}

	/// Degenerate, huge and NaN conics leave the path alone or keep it finite; cairo stays usable.
	#[test]
	fn hostile_conics_leave_cairo_usable() {
		let s = ImageSurface::create(Format::ARgb32, 4, 4).unwrap();
		let cr = Context::new(&s).unwrap();
		let n = f64::NAN;
		let bad = [
			Conic::Ellipse {
				centre: Pt::new(40.0, 50.0),
				u: Pt::new(3.0, 0.0),
				v: Pt::new(6.0, 0.0),
			},
			Conic::Ellipse {
				centre: Pt::new(n, 50.0),
				u: Pt::new(3.0, 0.0),
				v: Pt::new(0.0, 1.0),
			},
			Conic::Ellipse {
				centre: Pt::new(40.0, 50.0),
				u: Pt::new(1e300, 0.0),
				v: Pt::new(0.0, 1e300),
			},
			Conic::Ellipse {
				centre: Pt::new(1e12, 50.0),
				u: Pt::new(3.0, 0.0),
				v: Pt::new(0.0, 1.0),
			},
		];
		for c in bad {
			assert!(!conic_path(&cr, c, Map::page(VIEW), W, H), "{c:?}");
		}
		for c in [
			Conic::Parabola {
				focus: Pt::new(n, 1.0),
				vertex: Pt::new(40.0, 50.0),
			},
			Conic::Parabola {
				focus: Pt::new(40.0, 50.0),
				vertex: Pt::new(40.0, 50.0),
			},
			Conic::Parabola {
				focus: Pt::new(1e300, 1e300),
				vertex: Pt::new(40.0, 50.0),
			},
			Conic::Hyperbola {
				centre: Pt::new(40.0, 50.0),
				u: Pt::new(3.0, 0.0),
				v: Pt::new(6.0, 0.0),
			},
			Conic::Hyperbola {
				centre: Pt::new(n, 50.0),
				u: Pt::new(3.0, 0.0),
				v: Pt::new(0.0, 1.0),
			},
			Conic::Hyperbola {
				centre: Pt::new(40.0, 50.0),
				u: Pt::new(1e300, 0.0),
				v: Pt::new(0.0, 1e300),
			},
			Conic::Hyperbola {
				centre: Pt::new(1e12, 50.0),
				u: Pt::new(3.0, 0.0),
				v: Pt::new(0.0, 1.0),
			},
		] {
			conic_path(&cr, c, Map::page(VIEW), W, H);
		}
		conic_path(&cr, conics()[0], Map::page([n, 1e300]), W, H);
		conic_path(&cr, conics()[4], Map::page([n, 1e300]), W, H);
		assert!(cr.copy_path_flat().unwrap().iter().all(|seg| match seg {
			PathSegment::MoveTo((x, y)) | PathSegment::LineTo((x, y)) => x.is_finite() && y.is_finite(),
			_ => true,
		}));
		cr.stroke().unwrap();
		assert_eq!(cr.status(), Ok(()));
	}

	/// Draw time of a page with 200 conics, as corners and as curves (run with `--ignored --nocapture`).
	#[test]
	#[ignore]
	fn draw_time_of_200_conics() {
		let mut f = Figure::new();
		let mut ids = Vec::new();
		for k in 0..100 {
			let (x, y) = (35.0 + f64::from(k % 10) * 3.0, 40.0 + f64::from(k / 10) * 2.0);
			let p = |dx: f64, dy: f64, f: &mut Figure| f.add(nspire_geo::Def::Point(Pt::new(x + dx, y + dy))).unwrap();
			let (a, b, c) = (p(-1.0, 0.0, &mut f), p(1.0, 0.2, &mut f), p(0.0, 1.5, &mut f));
			ids.push(f.add(nspire_geo::Def::Ellipse(a, b, c)).unwrap());
			let (fo, v) = (p(0.0, 0.5, &mut f), p(0.1, 0.0, &mut f));
			ids.push(f.add(nspire_geo::Def::Parabola(fo, v)).unwrap());
		}
		for z in [1.0, crate::ui::zoom::scale(500)] {
			let s = ImageSurface::create(Format::ARgb32, (W * z) as i32, (H * z) as i32).unwrap();
			for smooth in [false, true] {
				let cr = Context::new(&s).unwrap();
				cr.scale(z, z);
				let start = std::time::Instant::now();
				for _ in 0..20 {
					let shapes = f.shapes();
					for &i in &ids {
						let Some(Shape::Polygon(v)) = &shapes[i] else { panic!() };
						if !(smooth
							&& f.conic(i, &shapes)
								.is_some_and(|c| conic_path(&cr, c, Map::page(VIEW), W, H)))
						{
							polygon_path(&cr, v, Map::page(VIEW));
						}
						cr.stroke().unwrap();
					}
				}
				let ms = start.elapsed().as_secs_f64() * 1000.0 / 20.0;
				println!(
					"zoom {z:.2}: {} {ms:.2} ms a page",
					if smooth { "curves" } else { "corners" }
				);
			}
		}
	}
}
