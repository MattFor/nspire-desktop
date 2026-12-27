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

use gtk::prelude::*;
use gtk::{gdk, glib};
use nspire_doc::apps::{Construct, FigObject, Geometry, GeometryEdit, Measurement, Takes, TransferValue, Transform};
use nspire_doc::{Edit, PaneId};
use nspire_geo::{Conic, Figure, Id, Pt, Shape, hyperbola_pieces, parabola_pieces};

use super::editor::{DocTab, WeakTab};
use super::pictures::Pictures;

mod attach;
mod contextmenu;
mod coordinates;
pub mod guides;
mod hints;
mod image;
mod mathdraw;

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
	/// Actions ▸ Set Conditions: a click on an object asks when it shows, and for its colours.
	Conditions,
	/// Actions ▸ Redefine: a point, then the object, the point or the place it goes to.
	Redefine,
	/// Actions ▸ MathDraw: clicks and strokes that make what they look like.
	MathDraw,
	/// Actions ▸ Select ▸ Region: two opposite corners of a box, whose objects it selects.
	Region,
	/// Actions ▸ Select ▸ Image: a click selects a picture behind the page, a drag moves or resizes it.
	Image,
	/// Trace ▸ Geometry Trace: a click on a point traces it; dragging it leaves a copy at each step (not saved).
	Trace,
	/// Actions ▸ Text: a click, then the typed text and Return.
	Text,
	/// Actions ▸ Coordinates and Equations: an object, then the text's place.
	Coordinates,
	/// Points & Lines ▸ Point.
	Point,
	/// Points & Lines ▸ Point by Coordinates: x and y are typed.
	ByCoordinates,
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
	/// Construction ▸ Locus: the point or object whose path it is, then the point on an object that drives it.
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
	/// Actions ▸ Attributes: a click on a point asks for its style, one on a line or shape for its line's.
	Attributes,
	/// Construction ▸ Measurement transfer: a value's text, then a ray.
	Transfer,
	/// Actions ▸ Calculate: a free text that is an expression, a value's text for each variable, then the place.
	Calculate,
	/// Attach in a text's menu: a handle of another text, at which this one hangs from then on.
	Attach,
}

impl Tool {
	/// Whether hidden objects show faint while the tool is on.
	fn shows_hidden(self) -> bool {
		matches!(self, Tool::HideShow | Tool::Conditions)
	}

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
			Tool::Coordinates => &[Takes::Equation],
			Tool::Polygon => &[Takes::Point],
			Tool::Tangent => &[Takes::Curved],
			Tool::Rectangle | Tool::RegularPolygon => &[Takes::Point, Takes::Point],
			Tool::Locus => &[Takes::Image, Takes::Point],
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
	/// A name or text goes alone: its id and its place on the drawing.
	text: Option<(u32, (f64, f64))>,
	/// An end of a line or ray: its id, 0 for where it begins or 1 for where it ends, and the part that shows.
	end: Option<(u32, usize, [f64; 2])>,
}

/// A Geometry pane. Clones share it.
#[derive(Clone)]
pub struct GeometryView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Overlay,
	/// The page's sliders, the analytic window's too; empty in a layer of a Graphs page, which has its own.
	pub sliders: super::slider::Layer,
	/// The drawing.
	pub area: gtk::DrawingArea,
	/// What takes the keyboard: the drawing, or the Graphs page's under this layer.
	input: gtk::DrawingArea,
	/// What takes the pointer and the cursor: the page, or the Graphs page's drawing under this layer.
	pointed: gtk::Widget,
	/// The Graphs page this view is a layer of.
	host: Option<Host>,
	/// Names and measurements over the drawing.
	marks: gtk::Fixed,
	/// The name of the object under the pointer, among the marks.
	guide: gtk::Label,
	/// What the tool in use takes, in the page's corner.
	hint: gtk::Label,
	/// That object, and how often Tab went on from the nearest one.
	under: Cell<Option<u32>>,
	turn: Cell<usize>,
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
	/// What was made in Plane Geometry: faint over graphs.
	of_plane: RefCell<HashSet<u32>>,
	/// The place on the page where the right-click menu opened.
	menu_at: Cell<Pt>,
	figure: RefCell<Figure>,
	/// TI's id of each figure object, by figure id.
	ti: RefCell<Vec<u32>>,
	tool: Cell<Tool>,
	/// The points a tool has taken so far (TI ids).
	taken: RefCell<Vec<u32>>,
	/// The selected objects (TI ids), in the order they were taken.
	selected: RefCell<Vec<u32>>,
	pointer: Cell<Option<(f64, f64)>>,
	/// The arrow keys moved the pointer last: the page draws it.
	by_key: Cell<bool>,
	/// Where the mouse is: GTK reports one that rests again after each change under it.
	mouse: Cell<(f64, f64)>,
	drag: RefCell<Option<Drag>>,
	/// What MathDraw's pointer drew since the button went down, in widget pixels.
	stroke: RefCell<Vec<(f64, f64)>>,
	/// Makes a function of a parabola drawn on a page with graphs.
	on_function: RefCell<Option<OnFunction>>,
	/// The point placed last, which a typed name labels.
	placed: Cell<Option<u32>>,
	/// Rotation's angle, Dilation's factor, a text or a point's coordinates being typed, and where.
	typing: RefCell<Option<(Pt, String)>>,
	/// The point whose coordinates are typed again; none for a new point.
	retyped: Cell<Option<u32>>,
	/// A name being typed for a point.
	naming: RefCell<Option<(u32, String)>>,
	/// The labels over the drawing and the text object each shows (none for a typed value or a name being typed).
	labels: RefCell<Vec<(gtk::Label, Option<u32>)>>,
	/// The objects Geometry Trace follows (TI ids) and the copies their drags left; TI saves neither (run 10).
	traced: RefCell<Vec<u32>>,
	trail: RefCell<Vec<Shape>>,
	/// Where the analytic window lies on the page.
	window: gtk::Fixed,
	/// While the analytic window shows: the page as a Graphs page in the window's rectangle, and its entry line,
	/// which is over this page.
	graphs: RefCell<Option<(super::graphs::GraphsView, gtk::Widget)>>,
	/// This view is reading the page again, and the window's page with it.
	reloading: Cell<bool>,
	/// Behind the page; a Graphs page under this layer has its own.
	pictures: Rc<Pictures>,
}

/// What a layer asks its Graphs page: the window it shows now, and whether its own tool is the pointer.
type Host = Box<dyn Fn() -> Option<(nspire_plot::Window, bool)>>;
/// Takes the body of a function of x.
type OnFunction = Box<dyn Fn(&str)>;

impl std::ops::Deref for GeometryView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// The number typed as a tool's value.
fn typed_value(text: &str) -> Option<f64> {
	text.replace('\u{2212}', "-").parse().ok()
}

/// TI's stored colour as drawn: bit 16 is flipped in the file (`0x0100FF` is blue); black is the theme's text colour.
fn colour_of(stored: Option<u32>, fg: &gdk::RGBA) -> gdk::RGBA {
	let rgb = stored.map_or(0, |v| v ^ 0x01_0000) & 0xFF_FFFF;
	if rgb == 0 || rgb == 0x01_0000 {
		return *fg;
	}
	super::graphs::rgba(nspire_plot::page_colour(rgb, super::graphs::is_dark(fg)))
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
	if radius * map.kx.max(map.ky) > FAR {
		// Only what the widget can show, as corners: seen from the centre it is less than half the way round.
		let Ok((x0, y0, x1, y1)) = cr.clip_extents() else {
			return;
		};
		let (from, to) = (map.at(x0, y0), map.at(x1, y1));
		let way = (from + to) * 0.5 - centre;
		let half = (from.dist(to) / way.len()).min(1.0).asin();
		let angles = (0..=256).map(|k| way.y.atan2(way.x) + half * (f64::from(k) / 128.0 - 1.0));
		let on = |a: f64| ((a - start) * sweep.signum()).rem_euclid(std::f64::consts::TAU) <= sweep.abs();
		let corners: Vec<Option<(f64, f64)>> = angles
			.map(|a| on(a).then(|| map.px(centre + Pt::new(a.cos(), a.sin()) * radius)))
			.collect();
		for part in corners.split(Option::is_none) {
			path(cr, &part.iter().flatten().copied().collect::<Vec<_>>());
		}
		return;
	}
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

/// Puts an open path through widget pixels `v` on cairo's path. One too far out for cairo is cut to what shows.
fn path(cr: &gtk::cairo::Context, v: &[(f64, f64)]) {
	if v.iter().any(|p| p.0.abs().max(p.1.abs()) > FAR) {
		let Ok((x0, y0, x1, y1)) = cr.clip_extents() else {
			return;
		};
		for w in v.windows(2) {
			let [a, b] = [w[0], w[1]].map(|p| (p.0 - x0, p.1 - y0));
			if let Some([a, b]) = inside(a, b, x1 - x0, y1 - y0) {
				cr.move_to(a.0 + x0, a.1 + y0);
				cr.line_to(b.0 + x0, b.1 + y0);
			}
		}
		return;
	}
	for (k, &(x, y)) in v.iter().enumerate() {
		if k == 0 {
			cr.move_to(x, y);
		} else {
			cr.line_to(x, y);
		}
	}
}

/// Puts a closed path through corners `v` on cairo's path, in widget pixels.
fn polygon_path(cr: &gtk::cairo::Context, v: &[Pt], map: Map) {
	let mut corners: Vec<(f64, f64)> = v.iter().map(|p| map.px(*p)).collect();
	if corners.iter().all(|p| p.0.abs().max(p.1.abs()) <= FAR) {
		path(cr, &corners);
		cr.close_path();
	} else {
		corners.extend(corners.first().copied());
		path(cr, &corners);
	}
}

fn axes_shown(page: &Geometry) -> bool {
	page.objects.iter().any(|o| o.class == "axes_system" && o.shown)
}

/// The ends of what is drawn of straight object `s` through `a` and `b`: a line or a ray without a `part` to show
/// ([`Geometry::line_parts`]) leaves the widget, which lies about page point `c` and is less than `reach` wide.
fn ends(s: &Shape, a: Pt, b: Pt, c: Pt, reach: f64, part: Option<&[f64; 2]>) -> (Pt, Pt) {
	let d = b - a;
	let span = reach / d.len().max(1e-9);
	// The widget can lie far from both points.
	let near = (c - a).dot(d) / d.dot(d).max(1e-18);
	let (lo, hi) = match s {
		Shape::Line(..) => (near - span, near + span),
		Shape::Ray(..) => ((near - span).max(0.0), (near + span).max(0.0)),
		_ => (0.0, 1.0),
	};
	let Some([from, to]) = part
		.map(|p| p.map(|t| t / d.len().max(1e-9)))
		.filter(|[from, to]| from <= to)
	else {
		return (a + d * lo, a + d * hi);
	};
	(a + d * lo.clamp(from, to), a + d * hi.clamp(from, to))
}

/// The `part` of line or ray `s` that shows, as a segment; any other shape is itself.
fn shown_part(s: &Shape, part: Option<&[f64; 2]>) -> Shape {
	match (s, part) {
		(Shape::Line(a, b) | Shape::Ray(a, b), Some([from, to])) => {
			let dir = (*b - *a) * (1.0 / a.dist(*b).max(1e-9));
			Shape::Segment(*a + dir * *from, *a + dir * *to)
		}
		_ => s.clone(),
	}
}

/// The part of the way from `a` to `b` inside the box from (0, 0) to `(w, h)`.
fn inside(a: (f64, f64), b: (f64, f64), w: f64, h: f64) -> Option<[(f64, f64); 2]> {
	let (dx, dy) = (b.0 - a.0, b.1 - a.1);
	let (mut from, mut to) = (0.0_f64, 1.0_f64);
	for (d, room) in [(-dx, a.0), (dx, w - a.0), (-dy, a.1), (dy, h - a.1)] {
		if d == 0.0 && room < 0.0 {
			return None;
		}
		if d < 0.0 {
			from = from.max(room / d);
		} else if d > 0.0 {
			to = to.min(room / d);
		}
	}
	let at = |t: f64, end: (f64, f64)| {
		if t == 0.0 || t == 1.0 {
			end
		} else {
			(a.0 + dx * t, a.1 + dy * t)
		}
	};
	(from <= to).then(|| [at(from, a), at(to, b)])
}

/// Strokes cairo's path. A dashed outline far larger than the `w` × `h` widget is cut to what shows, because cairo
/// would walk each of its dashes.
fn stroke_outline(cr: &gtk::cairo::Context, w: f64, h: f64) {
	use gtk::cairo::PathSegment;
	let far = 4.0 * (w + h);
	if cr.dash_count() > 0
		&& let Ok((x0, y0, x1, y1)) = cr.path_extents()
		&& (x1 - x0 > far || y1 - y0 > far)
		&& let Ok(path) = cr.copy_path_flat()
	{
		cr.new_path();
		let (mut start, mut last, mut pen) = ((0.0, 0.0), (0.0, 0.0), None);
		for s in path.iter() {
			let to = match s {
				PathSegment::MoveTo(p) => {
					(start, last) = (p, p);
					continue;
				}
				PathSegment::LineTo(p) | PathSegment::CurveTo(_, _, p) => p,
				PathSegment::ClosePath => start,
			};
			if let Some([a, b]) = inside(last, to, w, h) {
				if pen != Some(a) {
					cr.move_to(a.0, a.1);
				}
				cr.line_to(b.0, b.1);
				pen = Some(b);
			}
			last = to;
		}
	}
	let _ = cr.stroke();
}

#[test]
fn shapes_far_larger_than_the_widget_show_their_part_in_it() {
	let drawn = |put: &dyn Fn(&gtk::cairo::Context)| {
		let surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::A8, 100, 100).expect("a surface");
		let cr = gtk::cairo::Context::new(&surface).expect("a context");
		put(&cr);
		cr.stroke().expect("strokes");
		drop(cr);
		surface
			.take_data()
			.expect("the pixels")
			.iter()
			.filter(|&&p| p > 0)
			.count()
	};
	assert!(drawn(&|cr| path(cr, &[(-1e9, 50.0), (1e9, 50.0)])) >= 100);
	// The page point (0, 2) is in the middle; a unit is ten million pixels.
	let map = Map {
		origin: [-5e-6, 2.0 + 5e-6],
		kx: 1e7,
		ky: 1e7,
	};
	let (centre, radius) = (Pt::new(3.0, 2.0), 3.0);
	assert!(drawn(&|cr| arc_path(cr, map, centre, radius, ROUND)) >= 100);
	assert!(drawn(&|cr| arc_path(cr, map, centre, radius, (3.0, 1.0))) >= 100);
	assert_eq!(drawn(&|cr| arc_path(cr, map, centre, radius, (0.0, 3.0))), 0);
	assert_eq!(drawn(&|cr| arc_path(cr, map, centre, radius, (0.0, -3.0))), 0);
	let (a, b) = (Pt::new(-6.0, 4.0), Pt::new(6.0, 0.0));
	let line = Shape::Line(a, b);
	let (from, to) = ends(&line, a, b, Pt::new(0.0, 2.0), 2e-5, None);
	assert!(from.dist(to) < 1e-3, "{from:?} {to:?}");
	assert!(drawn(&|cr| path(cr, &[map.px(from), map.px(to)])) >= 100);
	// A ray that begins behind the widget, and one that leads away from it.
	let to = ends(&Shape::Ray(a, b), a, b, Pt::new(60.0, -18.0), 1.0, None).1;
	assert!(to.x > 60.0, "{to:?}");
	let to = ends(&Shape::Ray(b, a), b, a, Pt::new(60.0, -18.0), 1.0, None).1;
	assert!(to.x > -7.0, "{to:?}");
	// The part of a line that shows: in the widget, past its edges, and away from it.
	let line = Shape::Line(Pt::new(0.0, 0.0), Pt::new(2.0, 0.0));
	let part = |c: f64, part: [f64; 2]| {
		let (from, to) = ends(
			&line,
			Pt::new(0.0, 0.0),
			Pt::new(2.0, 0.0),
			Pt::new(c, 0.0),
			10.0,
			Some(&part),
		);
		(from.x, to.x)
	};
	assert_eq!(part(0.0, [-6.0, 4.0]), (-6.0, 4.0));
	assert_eq!(part(0.0, [-1000.0, 4.0]), (-10.0, 4.0));
	assert_eq!(part(50.0, [-6.0, 4.0]), (4.0, 4.0));
}

#[test]
fn a_dashed_outline_far_larger_than_the_widget_is_cut() {
	assert_eq!(
		inside((-10.0, 5.0), (30.0, 5.0), 20.0, 10.0),
		Some([(0.0, 5.0), (20.0, 5.0)])
	);
	assert_eq!(
		inside((1.0, 1.0), (2.0, 2.0), 20.0, 10.0),
		Some([(1.0, 1.0), (2.0, 2.0)])
	);
	assert_eq!(inside((-5.0, 1.0), (1.0, -9.0), 20.0, 10.0), None);
	assert_eq!(inside((-5.0, 11.0), (30.0, 11.0), 20.0, 10.0), None);
	let surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::A8, 100, 100).expect("a surface");
	let cr = gtk::cairo::Context::new(&surface).expect("a context");
	super::graphs::pen(&cr, 0, 2, false);
	// Four million pixels wide, through the middle of the widget.
	cr.arc(2_000_050.0, 50.0, 2_000_000.0, 0.0, std::f64::consts::TAU);
	let start = nspire_test::CpuInstant::now();
	stroke_outline(&cr, 100.0, 100.0);
	assert!(start.elapsed().as_millis() < 500, "{:?}", start.elapsed());
	drop(cr);
	let data = surface.take_data().expect("the pixels");
	assert!(data.iter().any(|&p| p > 0), "the part in the widget is drawn");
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
		let guide = gtk::Label::builder().visible(false).build();
		marks.put(&guide, 0.0, 0.0);
		let hint = hints::label();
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
		// The pointer's controllers are on `page`: they see a press before the analytic window under it does.
		let window = gtk::Fixed::new();
		let page = gtk::Overlay::new();
		page.set_child(Some(&area));
		page.set_overflow(gtk::Overflow::Hidden);
		page.add_overlay(&window);
		page.add_overlay(&marks);
		let root = gtk::Overlay::new();
		root.set_child(Some(&page));
		root.add_overlay(&scale);
		root.add_overlay(&hint);
		let pointed = if host.is_some() {
			input.clone().upcast::<gtk::Widget>()
		} else {
			page.upcast()
		};
		let v = GeometryView(Rc::new(Inner {
			sliders: super::slider::Layer::new(tab, pane, &root),
			root,
			area,
			input,
			pointed,
			host,
			marks,
			guide,
			hint,
			under: Cell::new(None),
			turn: Cell::new(0),
			scale,
			bar,
			unit,
			tab: tab.downgrade(),
			pane,
			page: RefCell::new(None),
			index: RefCell::new(HashMap::new()),
			of_graphs: RefCell::new(HashSet::new()),
			of_plane: RefCell::new(HashSet::new()),
			menu_at: Cell::new(Pt::default()),
			figure: RefCell::new(Figure::new()),
			ti: RefCell::new(Vec::new()),
			tool: Cell::new(Tool::Pointer),
			taken: RefCell::new(Vec::new()),
			selected: RefCell::default(),
			pointer: Cell::new(None),
			by_key: Cell::new(false),
			mouse: Cell::default(),
			drag: RefCell::new(None),
			stroke: RefCell::default(),
			on_function: RefCell::default(),
			placed: Cell::new(None),
			typing: RefCell::new(None),
			retyped: Cell::new(None),
			naming: RefCell::new(None),
			labels: RefCell::new(Vec::new()),
			traced: RefCell::new(Vec::new()),
			trail: RefCell::new(Vec::new()),
			window,
			graphs: RefCell::new(None),
			reloading: Cell::new(false),
			pictures: Rc::default(),
		}));
		let weak = Rc::downgrade(&v.0);
		v.area.set_draw_func(move |_, cr, _, _| {
			if let Some(v) = weak.upgrade() {
				GeometryView(v).draw(cr);
			}
		});
		// The texts at the edge of the page go with it, once the page has its size.
		let weak = Rc::downgrade(&v.0);
		v.area.connect_resize(move |_, _, _| {
			let weak = weak.clone();
			glib::idle_add_local_once(move || {
				if let Some(v) = weak.upgrade() {
					GeometryView(v).place_marks();
				}
			});
		});
		v.add_pointer();
		let keys = super::keypad::controller();
		if v.host.is_some() {
			keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		}
		let weak = Rc::downgrade(&v.0);
		let im = super::im::Im::new(&v.input, &keys, None);
		keys.connect_key_pressed(move |k, key, _, state| match weak.upgrade() {
			// Only while a name or a text is typed: a letter is nothing else here.
			Some(v) if (v.typing.borrow().is_some() || v.placed.get().is_some()) && im.takes(k) => {
				glib::Propagation::Stop
			}
			Some(v) => GeometryView(v).key(key, state),
			None => glib::Propagation::Proceed,
		});
		v.input.add_controller(keys);
		v.reload();
		v
	}

	/// Re-read the page from the document.
	pub fn reload(&self) {
		if self.host.is_none() {
			self.sliders.reload();
			self.reload_pictures();
		}
		self.read_page();
		self.reloading.set(true);
		self.show_window();
		self.reloading.set(false);
	}

	/// [`GeometryView::reload`] for the Graphs page under this layer, which calls [`GeometryView::follow`] after it.
	pub(super) fn reload_layer(&self) {
		self.read_figure();
	}

	/// A slider moves. A page that shows graphs only has nothing to read again: the graphs follow by themselves.
	pub(super) fn follow_slider(&self) {
		let drawn = self.page.borrow().as_ref().is_some_and(|p| {
			let graphs = self.of_graphs.borrow();
			p.objects
				.iter()
				.any(|o| o.class != "expression" && !graphs.contains(&o.id))
		});
		if drawn {
			self.read_page();
		}
	}

	/// Read the page and show it.
	fn read_page(&self) {
		self.read_figure();
		self.place_marks();
		self.area.queue_draw();
	}

	/// Read the figure, with the values that the page's sliders show now.
	fn read_figure(&self) {
		let Some(tab) = self.tab.upgrade() else {
			return;
		};
		let moving = tab.moving_values();
		let page = tab
			.doc
			.borrow()
			.pane(self.pane)
			.and_then(|p| Geometry::with_values(&p, &moving))
			.ok();
		let (figure, ti) = page.as_ref().map(Geometry::figure).unwrap_or_default();
		*self.figure.borrow_mut() = figure;
		*self.ti.borrow_mut() = ti;
		if let Some(p) = &page {
			// With the analytic window it lies under the entry line, as TI's does.
			self.scale.set_visible(p.scale_bar && !p.graphing);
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
		*self.of_plane.borrow_mut() = page.as_ref().map(Geometry::of_plane).unwrap_or_default();
		*self.page.borrow_mut() = page;
		let labels = self.labels.borrow();
		// Convert to analytic takes a text from the page.
		let of_graphs = self.of_graphs.borrow();
		let text = |id: u32| !of_graphs.contains(&id) && labels.iter().any(|(_, l)| *l == Some(id));
		self.selected
			.borrow_mut()
			.retain(|&s| self.fig_id(s).is_some() || text(s));
	}

	/// The analytic window as a Graphs page of its own: its graphs, tools, trace and entry line `f1(x)=` work as
	/// there, and TI has the entry line over the whole page (run 11).
	fn show_window(&self) {
		let analytic = self.page.borrow().as_ref().is_some_and(|p| p.analytic);
		if let Some(g) = self.graphs() {
			if analytic {
				g.reload();
			} else if let Some((g, line)) = self.graphs.borrow_mut().take() {
				self.window.remove(&g.root);
				self.root.remove_overlay(&line);
			}
			return;
		}
		let Some(tab) = self.tab.upgrade().filter(|_| analytic) else {
			return;
		};
		let g = super::graphs::GraphsView::with_sliders(&tab, self.pane, Some(self.sliders.clone()));
		let Some(line) = g.entry_row.parent() else {
			return;
		};
		g.root.remove_overlay(&line);
		self.root.add_overlay(&line);
		self.window.put(&g.root, 0.0, 0.0);
		// What it changes on the page changes the figure too.
		let weak = Rc::downgrade(&self.0);
		g.connect_reload(move || {
			if let Some(v) = weak.upgrade().filter(|v| !v.reloading.get()) {
				GeometryView(v).read_page();
			}
		});
		*self.graphs.borrow_mut() = Some((g, line));
		self.place_window();
	}

	/// The analytic window's page, while the window shows.
	pub fn graphs(&self) -> Option<super::graphs::GraphsView> {
		self.graphs.borrow().as_ref().map(|(g, _)| g.clone())
	}

	/// The analytic window's rectangle on the widget: its corner and size.
	fn window_px(&self) -> Option<(f64, f64, f64, f64)> {
		let [x, y, w, h] = self.page.borrow().as_ref().filter(|p| p.analytic)?.window_rect();
		let (left, top) = self.px_of(Pt::new(x, y + h));
		let (w, h) = (w * K, h * K);
		// A document's rectangle can be anything; TI's is a third of the page.
		let sane =
			[left, top].iter().all(|v| v.abs() <= FAR) && (1.0..=4096.0).contains(&w) && (1.0..=4096.0).contains(&h);
		sane.then_some((left, top, w, h))
	}

	/// The analytic window goes with the page when it is panned.
	fn place_window(&self) {
		let Some(g) = self.graphs() else { return };
		let place = self.window_px();
		g.root.set_visible(place.is_some());
		if let Some((x, y, w, h)) = place {
			g.root.set_size_request(w.round() as i32, h.round() as i32);
			self.window.move_(&g.root, x, y);
		}
	}

	/// Whether the entry line shows.
	pub fn entry_shown(&self) -> bool {
		self.graphs().is_some_and(|g| g.entry_shown())
	}

	/// Before a save or a page change: a name still being typed, and the entry line's state as on a Graphs page.
	pub fn flush(&self) {
		self.commit_name();
		self.sliders.flush();
		if let Some(g) = self.graphs() {
			g.flush();
		}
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
		// What was drawn since `push_group`, half as strong in a rectangle.
		let faded = |(x, y, w, h): (f64, f64, f64, f64)| {
			cr.set_operator(gtk::cairo::Operator::DestOut);
			cr.set_source_rgba(0.0, 0.0, 0.0, 0.5);
			cr.rectangle(x, y, w, h);
			let _ = cr.fill();
			let _ = cr.pop_group_to_source();
			let _ = cr.paint();
		};
		// TI's analytic window shows a picture faint.
		let window = self.window_px().filter(|_| !page.graphing && !self.pictures.is_empty());
		if window.is_some() {
			cr.push_group();
		}
		self.pictures.draw(cr, w, h);
		if let Some(window) = window {
			faded(window);
		}
		cr.set_line_join(gtk::cairo::LineJoin::Round);
		// Geometry Trace's copies, under the figure: points filled, the rest as thin outlines.
		set(&fg, 1.0);
		cr.set_line_width(hh);
		// TI's Hide Axes takes the frame too.
		if let Some((x, y, w, h)) = self.window_px().filter(|_| axes_shown(page)) {
			cr.rectangle(x, y, w, h);
			let _ = cr.stroke();
		}
		let (centre, reach) = (self.page_at(w / 2.0, h / 2.0), (w + h) / map.kx.min(map.ky));
		let parts = page.line_parts(&shapes, &self.ti.borrow());
		for s in self.trail.borrow().iter() {
			cr.new_sub_path();
			match s {
				Shape::Point(p) => {
					let (x, y) = self.px_of(*p);
					cr.arc(x, y, hh * 2.5, 0.0, std::f64::consts::TAU);
					let _ = cr.fill();
				}
				Shape::Line(a, b) | Shape::Ray(a, b) | Shape::Segment(a, b) | Shape::Vector(a, b) => {
					let (from, to) = ends(s, *a, *b, centre, reach, None);
					path(cr, &[self.px_of(from), self.px_of(to)]);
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
		// TI draws what was made in Plane Geometry under the graphs' own objects: faint in Graphing, and in the
		// analytic window.
		let of_plane = self.of_plane.borrow();
		let fade = if page.graphing {
			Some((0.0, 0.0, w, h))
		} else {
			self.window_px()
		};
		let fade = fade.filter(|_| !of_plane.is_empty());
		// Shapes first, points over them.
		for (plane, pass) in [(true, false), (true, true), (false, false), (false, true)] {
			if fade.is_some() && plane && !pass {
				cr.push_group();
			}
			for (i, s) in shapes.iter().enumerate() {
				let (Some(s), Some(o)) = (s, self.object(page, ti[i])) else {
					continue;
				};
				if !self.drawn(o.id) || matches!(s, Shape::Point(_)) != pass || of_plane.contains(&o.id) != plane {
					continue;
				}
				let colour = if o.held() == [true; 2] {
					// TI greys a point that cannot be dragged.
					gdk::RGBA::new(0.75, 0.75, 0.75, 1.0)
				} else {
					colour_of(o.colour, &fg)
				};
				let selected = self.selected.borrow().contains(&o.id)
					|| self.taken.borrow().contains(&o.id)
					|| self.under.get() == Some(o.id);
				let alpha = if o.shown { 1.0 } else { 0.35 };
				super::graphs::pen(cr, o.weight, o.style, selected);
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
						super::graphs::dot(cr, o.dot, (x, y), hh * if selected { 1.4 } else { 1.0 });
					}
					Shape::Line(a, b) | Shape::Ray(a, b) | Shape::Segment(a, b) | Shape::Vector(a, b) => {
						// TI draws a tangent with arrows at both ends.
						let tangent = o.constructor == "tgline_p";
						let (p0, p1) = ends(s, *a, *b, centre, reach, parts.get(&o.id));
						let ((x0, y0), (x1, y1)) = (self.px_of(p0), self.px_of(p1));
						path(cr, &[(x0, y0), (x1, y1)]);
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
						stroke_outline(cr, w, h);
					}
					Shape::Arc {
						centre,
						radius,
						start,
						sweep,
					} => {
						cr.new_sub_path();
						arc_path(cr, map, *centre, *radius, (*start, *sweep));
						stroke_outline(cr, w, h);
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
						stroke_outline(cr, w, h);
					}
					Shape::Curve(pieces) => {
						let conic = figure.conic(i, &shapes);
						if !conic.is_some_and(|c| conic_path(cr, c, map, w, h)) {
							curve_path(cr, pieces, map);
						}
						stroke_outline(cr, w, h);
					}
				}
			}
			if let Some(place) = fade.filter(|_| plane && pass) {
				faded(place);
			}
		}
		drop(of_plane);
		// A selected text or name has a box.
		let selected = self.selected.borrow();
		for (l, _) in self
			.labels
			.borrow()
			.iter()
			.filter(|(_, id)| id.is_some_and(|id| selected.contains(&id)))
		{
			let (x, y, w, h) = attach::frame(l, self.marks.child_position(l));
			set(&fg, 0.6);
			cr.set_line_width(hh);
			cr.set_dash(&[], 0.0);
			cr.rectangle(x, y, w, h);
			let _ = cr.stroke();
		}
		drop(selected);
		set(&fg, 1.0);
		cr.set_line_width(hh);
		self.draw_handles(cr);
		if let (Tool::Region, &[(x, y)], Some((px, py))) =
			(self.tool.get(), self.stroke.borrow().as_slice(), self.pointer.get())
		{
			set(&fg, 0.6);
			cr.set_line_width(hh);
			cr.set_dash(&[hh, 2.0 * hh], 0.0);
			cr.rectangle(x.min(px), y.min(py), (px - x).abs(), (py - y).abs());
			let _ = cr.stroke();
			cr.set_dash(&[], 0.0);
		} else if let [first, rest @ ..] = self.stroke.borrow().as_slice() {
			set(&fg, 0.6);
			cr.set_line_width(hh);
			cr.move_to(first.0, first.1);
			rest.iter().for_each(|q| cr.line_to(q.0, q.1));
			let _ = cr.stroke();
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
		if let (true, Some(at)) = (self.by_key.get(), self.pointer.get())
			&& (self.host.is_none() || self.tool.get() != Tool::Pointer)
		{
			super::graphs::draw_cross(cr, &fg, at);
		}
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
		// The first bytes of a text are a name in `tag`: TI draws one in italics, and one of a linked variable bold.
		let mut put = |text: &str, at: Pt, (name, tag): (usize, &str), id: Option<u32>, faint: bool| {
			let (name, rest) = text.split_at(name);
			// The page's font has no glyph for TI's private characters.
			let [name, rest] = [name, rest].map(|t| glib::markup_escape_text(&nspire_math::chars::to_unicode(t)));
			let markup = if name.is_empty() {
				rest.to_string()
			} else {
				format!("<{tag}>{name}</{tag}>{rest}")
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
		if let Some((id, text)) = naming.as_ref() {
			let label = page.objects.iter().find(|o| o.is_name() && o.parents == [*id]);
			let at = label.and_then(|l| measured.get(&l.id)).map(|(_, at)| *at);
			let at = point_at(*id).or(at).unwrap_or_else(|| self.menu_at.get());
			put(text, at, (text.len(), "i"), None, false);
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
				put(&text, at + Pt::new(0.4, 0.4), (0, ""), None, false);
			}
		}
		if let Some(text) = self.typed_coordinates() {
			let at = self.typing.borrow().as_ref().map(|t| t.0);
			put(&text, at.unwrap_or_default(), (0, ""), None, false);
		} else if let Some((at, text)) = self.typing.borrow().as_ref() {
			// A typed value shows half a unit above the click, a text at it.
			let lift = if self.tool.get() == Tool::Text { 0.0 } else { 0.5 };
			put(&format!("{text}|"), *at + Pt::new(0.0, lift), (0, ""), None, false);
		}
		let retyped = self.retyped.get().filter(|_| self.typed_coordinates().is_some());
		let value_names = page.value_names();
		// Hide/Show and Set Conditions show hidden texts and names faint.
		let all = self.tool.get().shows_hidden();
		for o in page
			.objects
			.iter()
			.filter(|o| (o.shown || all) && matches!(o.class.as_str(), "label" | "text"))
		{
			let live = measured.get(&o.id);
			// The axes and graphs show their own labels.
			if self.of_graphs.borrow().contains(&o.id) {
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
			// The prompt stands in for the coordinates typed again.
			if retyped.is_some() && self.coordinates_of(page, o) == retyped {
				continue;
			}
			// A name goes with its hidden object.
			if o.is_name() && o.parents.first().is_some_and(|&p| !self.shown(p)) {
				continue;
			}
			let owner = o.parents.first().and_then(|p| self.object(page, *p));
			// A name hangs at its point plus its offset; other texts stay where TI put them.
			let at = match (o.constructor.as_str(), o.parents.first().and_then(|&p| point_at(p))) {
				("lbl_p", Some(p)) if o.hung.is_none() => {
					Some(p + Pt::new(o.param("dx").unwrap_or(0.0), o.param("dy").unwrap_or(0.0)))
				}
				_ => live.map(|(_, at)| *at).or(o.at.map(|[x, y]| Pt::new(x, y))),
			};
			if let Some(at) = at {
				let faint = !o.shown || owner.is_some_and(|q| !q.shown);
				let name = o.is_name();
				// A text is math: `2*a+b` in the document.
				let shown = if name { text.to_owned() } else { text.replace('*', "·") };
				let head = match value_names.get(&o.id) {
					_ if name => (shown.len(), "i"),
					Some(&(n, linked)) if shown.strip_prefix(n).is_some_and(|t| t.starts_with('=')) => {
						(n.len(), if linked { "b" } else { "i" })
					}
					_ => (0, ""),
				};
				put(&shown, at, head, Some(o.id), faint);
			}
		}
		drop(put);
		// The edge of the page does not cut the text of a measurement.
		for (l, _) in labels
			.iter()
			.filter(|(_, id)| id.is_some_and(|id| measured.contains_key(&id)))
		{
			let fit = |at: f64, long: i32, room: i32| {
				let (long, room) = (f64::from(long), f64::from(room));
				if at < room && at + long > 0.0 {
					at.min(room - long).max(0.0)
				} else {
					at
				}
			};
			let (at, size) = (self.marks.child_position(l), l.preferred_size().1);
			let to = (
				fit(at.0, size.width(), self.area.width()),
				fit(at.1, size.height(), self.area.height()),
			);
			if to != at {
				self.marks.move_(l, to.0, to.1);
			}
		}
		old.for_each(|(l, _)| self.marks.remove(&l));
		*self.labels.borrow_mut() = labels;
		drop(naming);
		self.place_window();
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

	/// The text or name a drag at widget pixel `(x, y)` takes; a point there goes first.
	fn text_at(&self, x: f64, y: f64) -> Option<u32> {
		self.hit_label(x, y).filter(|_| self.hit(x, y, true).is_none())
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
		self.turned(&self.hits(x, y, points_only))
	}

	/// All of them, the first one first.
	fn hits(&self, x: f64, y: f64, points_only: bool) -> Vec<u32> {
		let at = self.page_at(x, y);
		let mut found = self.near(x, y, &|t, s| {
			(!points_only || matches!(s, Shape::Point(_))) && self.clickable(t)
		});
		// Inside a shape a Graphs page pans, or takes its own graphs.
		if found.is_empty() && !points_only && self.host.is_none() {
			let shapes = self.figure.borrow().shapes();
			let ti = self.ti.borrow();
			found.extend(
				shapes
					.iter()
					.zip(ti.iter())
					.rev()
					// A locus is a path, not an area.
					.filter(|(s, t)| {
						s.as_ref().is_some_and(|s| s.contains(at))
							&& self.drawn(**t)
							&& self.class(**t).as_deref() != Some("polyline")
					})
					.map(|(_, t)| *t),
			);
		}
		found
	}

	/// The objects next to widget pixel `(x, y)` that `want` takes: the points, then the rest, each nearest first.
	fn near(&self, x: f64, y: f64, want: &dyn Fn(u32, &Shape) -> bool) -> Vec<u32> {
		let at = self.page_at(x, y);
		let k = self.map().k();
		let figure = self.figure.borrow();
		let shapes = figure.shapes();
		let ti = self.ti.borrow();
		let parts = self
			.page
			.borrow()
			.as_ref()
			.map(|p| p.line_parts(&shapes, &ti))
			.unwrap_or_default();
		let mut found: Vec<(bool, f64, u32)> = shapes
			.iter()
			.enumerate()
			.filter_map(|(i, s)| Some((i, ti[i], s.as_ref()?)))
			.filter(|(_, t, s)| want(*t, s))
			.map(|(i, t, s)| {
				(
					!matches!(s, Shape::Point(_)),
					distance(&figure, &shapes, i, &shown_part(s, parts.get(&t)), at) * k,
					t,
				)
			})
			.filter(|(_, d, _)| *d <= NEAR)
			.collect();
		found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
		found.into_iter().map(|(.., t)| t).collect()
	}

	/// The end of a line or ray at widget pixel `(x, y)` that a drag there takes, as in [`Drag::end`]: where the line
	/// ends, or where it leaves the drawing. A point there goes first.
	fn line_end_at(&self, x: f64, y: f64) -> Option<(u32, usize, [f64; 2])> {
		if self.hit(x, y, true).is_some() {
			return None;
		}
		let lines = self.near(x, y, &|t, s| {
			matches!(s, Shape::Line(..) | Shape::Ray(..)) && self.clickable(t) && !self.pinned(t)
		});
		let shapes = self.figure.borrow().shapes();
		let page = self.page.borrow();
		let parts = page.as_ref()?.line_parts(&shapes, &self.ti.borrow());
		let (w, h) = (f64::from(self.area.width()), f64::from(self.area.height()));
		lines.into_iter().find_map(|t| {
			let (s, part) = (shapes.get(self.fig_id(t)?)?.as_ref()?, *parts.get(&t)?);
			let Shape::Segment(from, to) = shown_part(s, Some(&part)) else {
				return None;
			};
			let seen = inside(self.px_of(from), self.px_of(to), w, h)?;
			let first = usize::from(matches!(s, Shape::Ray(..)));
			let end = (first..2).find(|&i| {
				let (ex, ey) = seen[i];
				// An end on a point is taken beside it.
				let reach = if self.hit(ex, ey, true).is_some() {
					2.0 * NEAR
				} else {
					NEAR
				};
				(ex - x).hypot(ey - y) <= reach
			})?;
			Some((t, end, part))
		})
	}

	/// The part of line `ti` that shows while its `end` is at page point `at`: at least one unit.
	fn part_to(&self, (ti, end, mut part): (u32, usize, [f64; 2]), at: Pt) -> Option<[f64; 2]> {
		let shapes = self.figure.borrow().shapes();
		let Some(Shape::Line(a, b) | Shape::Ray(a, b)) = shapes.get(self.fig_id(ti)?)? else {
			return None;
		};
		let t = (at - *a).dot((*b - *a).unit()?);
		part[end] = if end == 0 {
			t.min(part[1] - 1.0)
		} else {
			t.max(part[0] + 1.0)
		};
		Some(part)
	}

	/// The shown object nearest widget pixel `(x, y)` that a tool step can take; a point near enough wins over a
	/// line through it, as in [`Self::hit`].
	fn hit_fitting(&self, x: f64, y: f64, want: Takes) -> Option<u32> {
		self.turned(&self.hits_fitting(x, y, want))
	}

	/// The point, measurement, or else the line or shape, whose Attributes a click at `(x, y)` asks for.
	fn hit_attributes(&self, x: f64, y: f64) -> Option<u32> {
		let digits = |id: &u32| self.page.borrow().as_ref().is_some_and(|p| p.takes_digits(*id));
		self.hit_fitting(x, y, Takes::Point)
			.or_else(|| self.hit_number(x, y).filter(digits))
			.or_else(|| self.hit_fitting(x, y, Takes::Lined))
	}

	/// All of them, the first one first.
	fn hits_fitting(&self, x: f64, y: f64, want: Takes) -> Vec<u32> {
		let page = self.page.borrow();
		let Some(page) = page.as_ref() else { return Vec::new() };
		self.near(x, y, &|t, _| {
			self.object(page, t).is_some_and(|o| o.shown && want.fits(&o.class)) && self.reachable(page, t)
		})
	}

	/// The triangle or polygon with a side under widget pixel `(x, y)`, and which side it is.
	fn side_at(&self, x: f64, y: f64) -> Option<(u32, usize)> {
		let page = self.page.borrow();
		let page = page.as_ref()?;
		let polygon = |o: &FigObject| o.shown && matches!(o.class.as_str(), "triangle" | "polygon");
		let of = *self
			.near(x, y, &|t, _| self.object(page, t).is_some_and(polygon))
			.first()?;
		let shapes = self.figure.borrow().shapes();
		let shape = shapes[self.fig_id(of)?].as_ref()?;
		let Shape::Polygon(v) = shape else { return None };
		let (t, _) = shape.project(self.page_at(x, y))?;
		Some((of, (t as usize).min(v.len() - 1)))
	}

	fn class(&self, ti: u32) -> Option<String> {
		let page = self.page.borrow();
		self.object(page.as_ref()?, ti).map(|o| o.class.clone())
	}

	/// Drawn and clickable: shown, or hidden while Hide/Show or Set Conditions is on.
	fn shown(&self, ti: u32) -> bool {
		let page = self.page.borrow();
		let all = self.tool.get().shows_hidden();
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
		(page.graphing || page.analytic)
			&& self.object(page, ti).is_some_and(|o| match o.class.as_str() {
				"axis" => axes_shown(page),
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
		// Automatic labels come after what they name.
		let newest = || {
			let page = self.page.borrow();
			let objects = page.iter().flat_map(|p| &p.objects);
			let ids = objects.filter(|o| o.class != "label").map(|o| o.id);
			ids.max().unwrap_or(0)
		};
		let before = newest();
		let ok = self.transact(label, edit);
		let after = newest();
		(ok && after > before).then_some(after)
	}

	/// One edit as an undo step; whether the document took it.
	fn transact(&self, label: &str, edit: GeometryEdit) -> bool {
		let Some(tab) = self.tab.upgrade() else { return false };
		let edits = vec![Edit::Geometry { pane: self.pane, edit }];
		let unit = self.angle_text();
		// The engine has yet to read what a figure stores.
		let ok = tab.transaction(label, edits, Some(self.pane), false);
		self.reload();
		// The transaction showed the unit of the page as it was before.
		if self.angle_text() != unit {
			tab.refresh_window();
		}
		ok
	}

	/// Set Conditions of object `id`.
	fn ask_conditions(&self, id: u32) {
		let page = self.page.borrow();
		let now = page
			.as_ref()
			.and_then(|p| self.object(p, id))
			.map(|o| o.conditions.clone());
		drop(page);
		if let Some((now, tab)) = now.zip(self.tab.upgrade()) {
			let v = self.clone();
			super::conditions::edit(&tab, self.pane, id, &now, move || v.reload());
		}
	}

	/// A click with the current tool at widget pixel `(x, y)`.
	fn click(&self, x: f64, y: f64) {
		// A click lets coordinates that are being typed go.
		if self.typed_coordinates().is_some() {
			self.typing.borrow_mut().take();
			self.place_marks();
		}
		let tool = self.tool.get();
		if tool == Tool::ByCoordinates {
			self.set_tool(Tool::Pointer);
			return;
		}
		if tool == Tool::Pointer {
			// Each object clicked joins the selection, a text with all of its group; a click beside all of them ends it.
			let hit = self.text_at(x, y).or_else(|| self.hit(x, y, false));
			let group = hit.map(|id| self.with_group(id));
			let mut selected = self.selected.borrow_mut();
			match group {
				Some(group) => {
					selected.retain(|s| !group.contains(s));
					selected.extend(group);
				}
				None => selected.clear(),
			}
			drop(selected);
			self.selection_changed();
			return;
		}
		if tool == Tool::Region {
			let corner = self.stroke.borrow_mut().pop();
			match corner {
				Some((x0, y0)) => {
					self.select_region(self.page_at(x0, y0), self.page_at(x, y));
					self.set_tool(Tool::Pointer);
				}
				None => self.stroke.borrow_mut().push((x, y)),
			}
			self.area.queue_draw();
			return;
		}
		if tool == Tool::Attach {
			return self.attach_click(x, y);
		}
		if tool == Tool::MathDraw {
			self.stroke.borrow_mut().clear();
			self.draw_click(x, y);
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
			let hit = id.and_then(|id| Some((id, self.object(page.as_ref()?, id)?)));
			let hit = hit.map(|(id, o)| (id, o.shown, o.conditions.show_when.is_empty()));
			drop(page);
			match hit {
				Some((id, shown, true)) => {
					self.apply("Hide/Show", GeometryEdit::Show { id, shown: !shown });
				}
				Some((id, ..)) => {
					let v = self.clone();
					if let Some(tab) = self.tab.upgrade() {
						super::conditions::offer(&tab, move || v.ask_conditions(id));
					}
				}
				None => {}
			}
			self.area.queue_draw();
			return;
		}
		if tool == Tool::Conditions {
			if let Some(id) = self.hit_label(x, y).or_else(|| self.hit(x, y, false)) {
				self.ask_conditions(id);
			}
			return;
		}
		if tool == Tool::Redefine {
			let point = self.taken.borrow_mut().pop();
			let near = self.hit_fitting(x, y, Takes::Point);
			if let Some(point) = point {
				let at = self.page_at(x, y);
				let on = near
					.filter(|&o| o != point)
					.or_else(|| self.hit_fitting(x, y, Takes::Path));
				self.apply(
					"Redefine",
					GeometryEdit::Redefine {
						point,
						on,
						at: [at.x, at.y],
					},
				);
			} else {
				// A crossing or a constructed point stays where its parents put it.
				let page = self.page.borrow();
				let movable = near.filter(|&id| {
					let o = page.as_ref().and_then(|p| self.object(p, id));
					o.is_some_and(|o| nspire_doc::apps::POINTS.contains(&o.constructor.as_str()))
				});
				self.taken.borrow_mut().extend(movable);
			}
			self.area.queue_draw();
			return;
		}
		if tool == Tool::Attributes {
			if let Some(id) = self.hit_attributes(x, y) {
				self.ask_attributes(id);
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
				Some(n) if taken.len() <= n => {
					let typed = |id: &u32| {
						self.page
							.borrow()
							.as_ref()
							.is_some_and(|p| p.typed_number(*id).is_some())
					};
					let value = self.hit_number(x, y).or_else(|| self.hit_label(x, y).filter(typed));
					self.taken.borrow_mut().extend(value);
				}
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
			self.place_hint();
			self.area.queue_draw();
			return;
		}
		if tool == Tool::Transfer {
			self.transfer_click(x, y);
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
			if let Some(p) = self.hit(x, y, true).filter(|p| *p != from) {
				self.use_point(p);
				return;
			}
			self.taken.borrow_mut().clear();
			if tool != Tool::Circle {
				self.apply(
					if tool == Tool::Ray { "Ray" } else { "Line" },
					GeometryEdit::AddLine {
						from,
						toward: [at.x, at.y],
						ray: tool == Tool::Ray,
					},
				);
			} else if let Some(c) = self.point_at(from) {
				let radius = c.dist(at);
				self.apply("Circle", GeometryEdit::AddCircle { centre: from, radius });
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
				(Tool::Coordinates, &[of]) => Some((
					"Coordinates and Equations",
					GeometryEdit::AddCoordinates { of, at: place },
				)),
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
		let want = self.wanted(x, y);
		if let Some(want) = want.filter(|w| *w != Takes::Point) {
			let either = matches!(tool, Tool::Midpoint | Tool::PerpBisector);
			let point = either.then(|| self.hit(x, y, true)).flatten();
			let straight = matches!(want, Takes::Segment | Takes::Straight | Takes::Direction);
			let side = || {
				let (of, index) = self.side_at(x, y).filter(|_| straight)?;
				self.apply("Side", GeometryEdit::AddSide { of, index })
			};
			if let Some(id) = point.or_else(|| self.hit_fitting(x, y, want)).or_else(side) {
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
			let mut on = self.hits_fitting(x, y, Takes::Path);
			on.retain(|id| matches!(self.class(*id).as_deref(), Some("line" | "graph" | "axis")));
			let on = self.turned(&on);
			self.add_point(on, at)
		});
		if let Some(point) = point {
			self.use_point(point);
		}
	}

	/// The tool in use takes the point clicked or typed.
	fn use_point(&self, point: u32) {
		let kind = match self.tool.get() {
			Tool::Circle => Some(Construct::Circle),
			Tool::Line => Some(Construct::Line),
			Tool::Ray => Some(Construct::Ray),
			_ => None,
		};
		if let Some(kind) = kind {
			let from = self.taken.borrow_mut().pop();
			if let Some(from) = from.filter(|&from| from != point) {
				let parents = vec![from, point];
				self.apply(kind.title(), GeometryEdit::Add { kind, parents });
				self.area.queue_draw();
				return;
			}
			self.taken.borrow_mut().push(point);
		}
		self.placed.set(Some(point));
		self.take(point);
		self.area.queue_draw();
	}

	/// Measurement transfer's click: the value, unless one is typed, then the object, and on a circle or polygon the
	/// point where the length starts.
	fn transfer_click(&self, x: f64, y: f64) {
		let typed = self.typing.borrow().as_ref().and_then(|(at, text)| {
			let value = typed_value(text)?;
			Some(TransferValue::Typed {
				value,
				at: [at.x, at.y],
			})
		});
		let taken = self.taken.borrow().clone();
		let (value, round) = match (typed, taken.as_slice()) {
			(Some(typed), rest) => (typed, rest.first().copied()),
			(None, &[number, ref rest @ ..]) => (TransferValue::Number(number), rest.first().copied()),
			(None, []) => {
				if let Some(number) = self.hit_number(x, y) {
					*self.typing.borrow_mut() = None;
					self.taken.borrow_mut().push(number);
					self.place_marks();
				}
				return;
			}
		};
		let (on, from) = if let Some(round) = round {
			let point = self.hit(x, y, true).or_else(|| {
				let there = self.hits_fitting(x, y, Takes::Transfer).contains(&round);
				there.then(|| self.add_point(Some(round), self.page_at(x, y)))?
			});
			if point.is_none() {
				return;
			}
			(round, point)
		} else {
			let Some(on) = self.hit_fitting(x, y, Takes::Transfer) else {
				return;
			};
			if matches!(self.class(on).as_deref(), Some("circle" | "triangle" | "polygon")) {
				self.taken.borrow_mut().push(on);
				return;
			}
			(on, None)
		};
		self.taken.borrow_mut().clear();
		*self.typing.borrow_mut() = None;
		self.apply("Measurement transfer", GeometryEdit::Transfer { value, on, from });
	}

	/// Lets the selected objects go.
	pub fn deselect(&self) {
		if !self.selected.take().is_empty() {
			self.selection_changed();
		}
	}

	/// Selects what lies in the box between two opposite corners.
	fn select_region(&self, a: Pt, b: Pt) {
		let (lo, hi) = (Pt::new(a.x.min(b.x), a.y.min(b.y)), Pt::new(a.x.max(b.x), a.y.max(b.y)));
		let shapes = self.figure.borrow().shapes();
		let inside: Vec<u32> = self
			.ti
			.borrow()
			.iter()
			.zip(shapes.iter())
			.filter(|(t, s)| self.drawn(**t) && s.as_ref().is_some_and(|s| s.within(lo, hi)))
			.map(|(t, _)| *t)
			.collect();
		*self.selected.borrow_mut() = inside;
		self.selection_changed();
	}

	/// After another object was selected: it shows, and Edit ▸ Color follows.
	fn selection_changed(&self) {
		self.area.queue_draw();
		let weak = Rc::downgrade(&self.0);
		glib::idle_add_local_once(move || {
			let Some(v) = weak.upgrade().map(GeometryView) else {
				return;
			};
			let Some(w) = v.tab.upgrade().and_then(|t| t.window()) else {
				return;
			};
			w.update_actions();
			let page = v.page.borrow();
			let picked = v.selected().zip(page.as_ref()).and_then(|(id, p)| v.object(p, id));
			let checked = w
				.win
				.lookup_action("notes-fill-color")
				.and_downcast::<gtk::gio::SimpleAction>();
			if let (Some(fill), Some(a)) = (picked.and_then(|o| o.fill), checked) {
				a.set_state(&super::notes::color_name(fill, true).to_variant());
			}
		});
	}

	/// Whether a line colour, or with `fill` a fill colour, goes onto something selected.
	pub fn takes_colour(&self, fill: bool) -> bool {
		let (page, selected) = (self.page.borrow(), self.selected.borrow());
		let mut picked = page
			.iter()
			.flat_map(|p| &p.objects)
			.filter(|o| selected.contains(&o.id));
		picked.any(|o| {
			if fill {
				o.fill.is_some()
			} else {
				o.colour.is_some() && !matches!(o.class.as_str(), "label" | "text")
			}
		})
	}

	/// Edit ▸ Color: what is selected in the palette's colour `name`, its lines or its fill.
	pub fn set_colour(&self, name: &str, fill: bool) {
		let edit = GeometryEdit::Colour {
			of: self.selected.borrow().clone(),
			name: name.to_owned(),
			fill,
		};
		self.apply(if fill { "Fill Color" } else { "Line Color" }, edit);
		self.selection_changed();
	}

	/// A new point at `at`, free or on object `on`.
	fn add_point(&self, on: Option<u32>, at: Pt) -> Option<u32> {
		let edit = match on {
			Some(on) => GeometryEdit::AddPointOn { on, at: [at.x, at.y] },
			None => GeometryEdit::AddPoint { at: [at.x, at.y] },
		};
		self.new_point(edit)
	}

	/// Actions ▸ Attributes of object `id`.
	fn ask_attributes(&self, id: u32) {
		let Some(tab) = self.tab.upgrade() else { return };
		// A measurement's text stands for its number.
		let number = self.page.borrow().as_ref().and_then(|p| {
			let n = *self.object(p, id)?.parents.first()?;
			p.takes_digits(n).then_some(n)
		});
		let id = number.unwrap_or(id);
		let name = self
			.page
			.borrow()
			.as_ref()
			.and_then(|p| self.object(p, id))
			.and_then(|o| {
				let mark = matches!(o.constructor.as_str(), "arcofa" | "dirangle_ca");
				// TI names a conic without its class's `geo` (`ellipse`, [str: phoenix/geog] 305).
				(!mark).then(|| match o.class.as_str() {
					"number" => "measurement".to_owned(),
					class => class.trim_start_matches("geo").to_owned(),
				})
			});
		let now = tab
			.doc
			.borrow()
			.pane(self.pane)
			.ok()
			.and_then(|p| nspire_doc::apps::attributes(&p, id));
		if let Some(((name, now), w)) = name.zip(now).zip(tab.window()) {
			let v = self.clone();
			super::graphwindow::attributes(w.win.upcast_ref(), &name, now, move |(values, _)| {
				v.apply("Attributes", GeometryEdit::Attributes { id, values });
			});
		}
	}

	/// The point `edit` makes.
	fn new_point(&self, edit: GeometryEdit) -> Option<u32> {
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
	}

	/// What the tool takes, `first` the object it took first: Length and Midpoint of a point take a second point.
	fn steps(&self, first: Option<u32>) -> &'static [Takes] {
		let tool = self.tool.get();
		if matches!(tool, Tool::Length | Tool::Midpoint | Tool::PerpBisector)
			&& first.is_some_and(|id| self.class(id).as_deref() == Some("point"))
		{
			return &[Takes::Point, Takes::Point];
		}
		if tool == Tool::Perpendicular && first.is_some_and(|id| self.class(id).as_deref() == Some("point")) {
			return &[Takes::Point, Takes::Direction];
		}
		tool.takes()
	}

	/// What a click at widget pixel `(x, y)` gives the building or measuring tool. Perpendicular takes its line and
	/// its point in either order, as TI does.
	fn wanted(&self, x: f64, y: f64) -> Option<Takes> {
		let taken = self.taken.borrow();
		let want = *self.steps(taken.first().copied()).get(taken.len())?;
		let point_first = self.tool.get() == Tool::Perpendicular
			&& taken.is_empty()
			&& (self.hit(x, y, true).is_some()
				|| self.hit_fitting(x, y, want).is_none() && self.side_at(x, y).is_none());
		Some(if point_first { Takes::Point } else { want })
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
		if let Some(mut kind) = tool.build() {
			let mut parents = std::mem::take(&mut *taken);
			drop(taken);
			if parents.len() == 2 {
				kind = match kind {
					Construct::Midpoint => Construct::MidpointOfTwo,
					Construct::PerpBisector => Construct::PerpBisectorOfTwo,
					kind => kind,
				};
			}
			let point_first = parents.first().and_then(|&id| self.class(id)).as_deref() == Some("point");
			if kind == Construct::Compass || (kind == Construct::Perpendicular && point_first) {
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

	/// Whether a press at widget pixel `(x, y)` is this view's. A layer, and the figure over the analytic window,
	/// leave the graphs' page what its own tools and its pointer do where no object is.
	fn takes_press(&self, x: f64, y: f64) -> bool {
		let idle = match (&self.host, self.graphs()) {
			(Some(host), _) => host().is_some_and(|(_, idle)| idle),
			(None, Some(g))
				if self
					.window_px()
					.is_some_and(|(l, t, w, h)| (l..=l + w).contains(&x) && (t..=t + h).contains(&y)) =>
			{
				!g.tool_on()
			}
			_ => return true,
		};
		match self.tool.get() {
			Tool::Pointer => idle && (self.hit(x, y, false).is_some() || self.text_at(x, y).is_some()),
			Tool::HideShow | Tool::Conditions => self.hit(x, y, false).is_some() || self.hit_label(x, y).is_some(),
			Tool::Attributes => self.hit_attributes(x, y).is_some(),
			Tool::Trace => self.hit(x, y, false).is_some(),
			_ => true,
		}
	}

	/// Start a drag at widget pixel `(x, y)`: on a point or object with the pointer, the free points it rests on.
	fn drag_begin(&self, x: f64, y: f64) {
		self.input.grab_focus();
		if self.tool.get() == Tool::Image {
			self.picture_down((x, y));
		}
		if self.tool.get() == Tool::MathDraw {
			*self.stroke.borrow_mut() = vec![(x, y)];
		}
		if !matches!(self.tool.get(), Tool::Pointer | Tool::Trace) {
			return;
		}
		if let Some(id) = self.text_at(x, y).filter(|_| self.tool.get() == Tool::Pointer) {
			// A text that hangs on another one moves only with that one.
			let hangs = |p: &Geometry| self.object(p, id).is_some_and(|o| o.hung.is_some());
			if self.pinned(id) || self.page.borrow().as_ref().is_some_and(hangs) {
				return;
			}
			let labels = self.labels.borrow();
			let at = labels.iter().find(|(_, l)| *l == Some(id));
			*self.drag.borrow_mut() = Some(Drag {
				start: self.page_at(x, y),
				points: Vec::new(),
				moved: false,
				pan: None,
				text: at.map(|(l, _)| (id, self.marks.child_position(l))),
				end: None,
			});
			return;
		}
		if self.tool.get() == Tool::Pointer
			&& let Some(end) = self.line_end_at(x, y)
		{
			*self.drag.borrow_mut() = Some(Drag {
				start: self.page_at(x, y),
				points: Vec::new(),
				moved: false,
				pan: None,
				text: None,
				end: Some(end),
			});
			return;
		}
		let Some(ti) = self.hit(x, y, false) else {
			let view = self.page.borrow().as_ref().filter(|p| !p.pinned).and_then(|p| p.view);
			if let Some(view) = view {
				*self.drag.borrow_mut() = Some(Drag {
					start: self.page_at(x, y),
					points: Vec::new(),
					moved: false,
					pan: Some((view, (x, y))),
					text: None,
					end: None,
				});
			}
			return;
		};
		let fig = self.figure.borrow();
		let shapes = fig.shapes();
		let ids = self.ti.borrow();
		let Some(id) = self.fig_id(ti) else { return };
		// A selected object takes the whole selection along.
		let mut together: Vec<Id> = self.selected.borrow().iter().filter_map(|&s| self.fig_id(s)).collect();
		if !together.contains(&id) {
			together = vec![id];
		}
		together.retain(|&i| !self.pinned(ids[i]));
		// A point on an object moves along it; anything else moves its free points.
		let mut movers: Vec<Id> = together
			.into_iter()
			.flat_map(|id| match fig.get(id) {
				Some(nspire_geo::Def::PointOn { .. }) => vec![id],
				_ => fig.free_points(id),
			})
			.collect();
		movers.sort_unstable();
		movers.dedup();
		let points = movers
			.into_iter()
			// The axes' origin is a point of the figure, not of the page.
			.filter(|&i| {
				let id = ids[i];
				self.class(id).as_deref() == Some("point") && self.held(id) != [true; 2] && !self.pinned(id)
			})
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
			text: None,
			end: None,
		});
	}

	fn drag_update(&self, x: f64, y: f64) {
		if self.tool.get() == Tool::MathDraw {
			self.stroke.borrow_mut().push((x, y));
			self.area.queue_draw();
			return;
		}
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
		if let Some(end) = d.end.as_mut() {
			let Some(part) = self.part_to(*end, now) else { return };
			end.2 = part;
			let mut page = self.page.borrow_mut();
			if let Some(line) = page.as_mut().and_then(|p| p.objects.iter_mut().find(|o| o.id == end.0)) {
				(line.extent, line.grows) = (Some(part), false);
			}
			self.area.queue_draw();
			return;
		}
		let delta = now - d.start;
		if let Some((id, (px, py))) = d.text {
			let (from, to) = (self.px_of(d.start), (x, y));
			let group = self.with_group(id);
			let labels = self.labels.borrow();
			if let Some((l, _)) = labels.iter().find(|(_, l)| *l == Some(id)) {
				let was = self.marks.child_position(l);
				let by = (px + to.0 - from.0 - was.0, py + to.1 - from.1 - was.1);
				for (l, _) in labels.iter().filter(|(_, l)| l.is_some_and(|l| group.contains(&l))) {
					let (x, y) = self.marks.child_position(l);
					self.marks.move_(l, x + by.0, y + by.1);
				}
			}
			return;
		}
		let mut fig = self.figure.borrow_mut();
		// Geometry Trace leaves a copy of each traced object where it was (run 10: a copy at the drag's start too).
		let at = |shapes: &[Option<Shape>], t: u32| {
			let parts = self
				.page
				.borrow()
				.as_ref()
				.map(|p| p.line_parts(shapes, &self.ti.borrow()));
			let part = parts.as_ref().and_then(|p| p.get(&t));
			self.fig_id(t)
				.and_then(|i| shapes.get(i)?.as_ref())
				.map(|s| shown_part(s, part))
		};
		let tracing = self.tool.get() == Tool::Trace && !self.traced.borrow().is_empty();
		let before: Vec<Option<Shape>> = if tracing {
			let shapes = fig.shapes();
			self.traced.borrow().iter().map(|&t| at(&shapes, t)).collect()
		} else {
			Vec::new()
		};
		for &(id, i, p) in &d.points {
			let [x, y] = self.held(id);
			let by = Pt::new(if x { 0.0 } else { delta.x }, if y { 0.0 } else { delta.y });
			fig.move_point(i, p + by);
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
		if let Some((id, (px, py))) = d.text {
			let labels = self.labels.borrow();
			let to = labels.iter().find(|(_, l)| *l == Some(id));
			let to = to.map(|(l, _)| self.marks.child_position(l));
			drop(labels);
			// Its own place can be past the edge of the page.
			let own = self.page.borrow().as_ref().and_then(|p| {
				let texts = p.texts(&self.figure.borrow().shapes(), &self.ti.borrow());
				texts.get(&id).map(|(_, at)| *at)
			});
			if let Some((x, y)) = to {
				let by = self.page_at(x, y) - own.unwrap_or_else(|| self.page_at(px, py));
				self.apply("Move", GeometryEdit::MoveText { id, by: [by.x, by.y] });
			}
			return;
		}
		if let Some((id, _, extent)) = d.end {
			self.apply("Move", GeometryEdit::Extent { id, extent });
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

	/// Whether Pin holds object `ti` where it is.
	fn pinned(&self, ti: u32) -> bool {
		let page = self.page.borrow();
		page.as_ref().and_then(|p| self.object(p, ti)).is_some_and(|o| o.pinned)
	}

	/// Whether typed expressions hold point `ti` in x, and in y.
	fn held(&self, ti: u32) -> [bool; 2] {
		let page = self.page.borrow();
		let point = page.as_ref().and_then(|p| self.object(p, ti));
		point.map_or([false; 2], FigObject::held)
	}

	fn add_pointer(&self) {
		let drag = gtk::GestureDrag::new();
		drag.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_begin(move |g, x, y| {
			let Some(v) = weak.upgrade().map(GeometryView) else {
				return;
			};
			if !v.takes_press(x, y) {
				v.deselect();
				g.set_state(gtk::EventSequenceState::Denied);
				return;
			}
			g.set_state(gtk::EventSequenceState::Claimed);
			v.drag_begin(x, y);
		});
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_update(move |g, dx, dy| {
			if let (Some(v), Some((x, y))) = (weak.upgrade().map(GeometryView), g.start_point())
				&& dx.hypot(dy) >= 3.0
			{
				if v.tool.get() == Tool::Image {
					v.picture_drag(dx, dy);
					return;
				}
				// A box drawn in one drag starts where the button went down.
				if v.tool.get() == Tool::Region && v.stroke.borrow().is_empty() {
					v.click(x, y);
				}
				v.drag_update(x + dx, y + dy);
				v.hide_guide();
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
			if v.tool.get() == Tool::Image {
				v.picture_up();
			} else if v.stroke.borrow().len() > 1 {
				v.commit_name();
				v.draw_stroke();
				v.area.queue_draw();
			} else if moved {
				v.drag_end();
				v.pointer.set(Some((x + dx, y + dy)));
				v.place_guide();
			} else {
				v.drag.borrow_mut().take();
				v.commit_name();
				v.click(x + dx, y + dy);
				v.turn.set(0);
				v.place_guide();
			}
		});
		self.pointed.add_controller(drag.clone());
		let motion = gtk::EventControllerMotion::new();
		let weak = Rc::downgrade(&self.0);
		motion.connect_motion(move |_, x, y| {
			if let Some(v) = weak.upgrade().map(GeometryView) {
				let rests = v.mouse.replace((x, y)) == (x, y);
				if rests && v.by_key.get() {
					return;
				}
				if v.by_key.replace(false) {
					v.area.queue_draw();
				}
				v.pointed_at(x, y);
			}
		});
		let weak = Rc::downgrade(&self.0);
		motion.connect_enter(move |_, x, y| {
			if let Some(v) = weak.upgrade() {
				v.mouse.set((x, y));
			}
		});
		let weak = Rc::downgrade(&self.0);
		motion.connect_leave(move |_| {
			if let Some(v) = weak.upgrade().map(GeometryView) {
				v.guide.set_visible(false);
				if v.under.take().is_some() {
					v.area.queue_draw();
				}
			}
		});
		self.pointed.add_controller(motion);
		self.add_context_menu();
		self.add_coordinates(&drag);
	}

	/// The pointer is at widget pixel `(x, y)`: what the tool in use shows there.
	fn pointed_at(&self, x: f64, y: f64) {
		if self.pointer.replace(Some((x, y))) != Some((x, y)) {
			self.turn.set(0);
			self.place_guide();
		}
		if !self.taken.borrow().is_empty() || !self.stroke.borrow().is_empty() {
			self.area.queue_draw();
		}
		if self.tool.get() == Tool::RegularPolygon && self.taken.borrow().len() == 2 {
			self.place_marks();
		}
	}

	/// The arrows move the pointer and Enter clicks there. On a Graphs page a tool that both use goes to its graphs
	/// where no object is.
	fn pointer_key(&self, key: gdk::Key, state: gdk::ModifierType) -> Option<glib::Propagation> {
		if self.host.is_some() && self.tool.get() == Tool::Pointer {
			return None;
		}
		let shared = self.host.is_some() && matches!(self.tool.get(), Tool::HideShow | Tool::Attributes);
		if let Some((x, y)) = super::graphs::step_pointer(&self.area, self.pointer.get(), key, state) {
			self.commit_name();
			self.pointed_at(x, y);
			self.by_key.set(true);
			self.area.queue_draw();
			return Some(if shared {
				glib::Propagation::Proceed
			} else {
				glib::Propagation::Stop
			});
		}
		let (x, y) = self.pointer.get().filter(|_| self.by_key.get())?;
		if !matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) || self.naming.borrow().is_some() {
			return None;
		}
		if shared && !self.takes_press(x, y) {
			return Some(glib::Propagation::Proceed);
		}
		self.click(x, y);
		Some(glib::Propagation::Stop)
	}

	/// Escape ends the tool, Delete removes the selection; letters typed right after placing a point name it.
	fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
		let plain = !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK);
		if key == gdk::Key::Tab && plain && self.typing.borrow().is_none() && self.turn_guide() {
			return glib::Propagation::Stop;
		}
		// A layer with nothing to do leaves the page its keys.
		if self.host.is_some()
			&& self.tool.get() == Tool::Pointer
			&& self.selected.borrow().is_empty()
			&& self.naming.borrow().is_none()
			&& self.typing.borrow().is_none()
		{
			return glib::Propagation::Proceed;
		}
		if state.contains(gdk::ModifierType::CONTROL_MASK)
			&& let Some(g) = self.graphs()
			&& let Some(command) = match key {
				gdk::Key::g | gdk::Key::G => Some("entry-line"),
				gdk::Key::t | gdk::Key::T if g.table_pane().is_some() => Some("remove-table"),
				gdk::Key::t | gdk::Key::T => Some("split-table"),
				_ => None,
			} {
			g.menu(command);
			return glib::Propagation::Stop;
		}
		// Measurement transfer's value can be typed: at the pointer.
		let begins = key
			.to_unicode()
			.is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | '-'));
		if plain
			&& begins
			&& self.tool.get() == Tool::Transfer
			&& self.taken.borrow().is_empty()
			&& self.typing.borrow().is_none()
		{
			let (x, y) = self.pointer.get().unwrap_or_default();
			*self.typing.borrow_mut() = Some((self.page_at(x, y), String::new()));
		}
		// Ctrl and Alt keys stay the app's shortcuts while a value or text is typed.
		if plain && self.typing.borrow().is_some() {
			if self.typed_coordinates().is_some() {
				self.type_coordinates(key);
			} else {
				self.type_value(key);
			}
			return glib::Propagation::Stop;
		}
		if plain && key.to_unicode() == Some('(') && self.takes_coordinates() {
			self.commit_name();
			self.ask_coordinates(None, "(".to_owned());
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
		if plain && let Some(done) = self.pointer_key(key, state) {
			return done;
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
				if let Some(g) = self.graphs() {
					g.end_tool();
				}
				if self.host.is_some() {
					self.selected.borrow_mut().clear();
					self.selection_changed();
					// The page's own tool ends too.
					return glib::Propagation::Proceed;
				}
			}
			_ if self.picture_key(key) => {}
			gdk::Key::Delete | gdk::Key::BackSpace => self.delete_selected(),
			gdk::Key::Menu if self.context_key() => {}
			gdk::Key::F10 if state.contains(gdk::ModifierType::SHIFT_MASK) && self.context_key() => {}
			_ => return glib::Propagation::Proceed,
		}
		glib::Propagation::Stop
	}

	fn delete_selected(&self) {
		let ids = self.selected.take();
		if !ids.is_empty() {
			self.apply("Delete", GeometryEdit::Delete(ids));
		}
	}

	/// A key while Rotation's angle or Dilation's factor is typed: Return makes the image, Escape lets it go.
	fn type_value(&self, key: gdk::Key) {
		let done = {
			let mut typing = self.typing.borrow_mut();
			let Some((_, text)) = typing.as_mut() else { return };
			match key {
				// The value waits for its object.
				gdk::Key::Return | gdk::Key::KP_Enter if self.tool.get() == Tool::Transfer => None,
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
			} else if let (Some(kind), &[first, second], Some(value)) =
				(tool.transform(), taken.as_slice(), typed_value(&text))
			{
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

	/// The typed name goes to its object as one step.
	fn commit_name(&self) {
		self.placed.set(None);
		let naming = self.naming.borrow_mut().take();
		let page = self.page.borrow();
		let named = |id| page.as_ref().and_then(|p| self.object(p, id)?.name.clone());
		let naming = naming.filter(|(id, name)| named(*id).unwrap_or_default() != *name);
		drop(page);
		if let Some((id, name)) = naming {
			let at = self.menu_at.get();
			let at = [at.x, at.y];
			self.apply("Label", GeometryEdit::Label { id, name, at });
		}
	}

	/// Choose a tool; the points it had taken are let go.
	pub fn set_tool(&self, tool: Tool) {
		self.commit_name();
		self.pictures.unpick();
		self.tool.set(tool);
		self.taken.borrow_mut().clear();
		self.stroke.borrow_mut().clear();
		self.typing.borrow_mut().take();
		let cursor = Some(if tool == Tool::Pointer { "default" } else { "crosshair" });
		self.pointed.set_cursor_from_name(cursor);
		if let Some(g) = self.graphs() {
			g.area.set_cursor_from_name(cursor);
		}
		// A layer's pointer is what is left when the page's own tools and its entry line work.
		if self.host.is_none() || tool != Tool::Pointer {
			self.input.grab_focus();
		}
		// Some tools show hidden names while they are on.
		self.place_marks();
		self.place_guide();
		self.place_hint();
		self.area.queue_draw();
	}

	/// The page's menu: Geometry's, or Graphs' while the analytic window shows.
	pub fn tools(&self) -> Vec<crate::model::calcmenu::Item> {
		let page = self.page.borrow();
		let (analytic, scale) = page.as_ref().map_or((false, true), |p| (p.analytic, p.scale_bar));
		crate::model::geometrymenu::menu(analytic, scale, self.entry_shown())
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
		if let Some(command) = command.strip_prefix("picked-") {
			return self.picked_menu(command);
		}
		if command == "insert-slider" {
			return self.sliders.insert();
		}
		// The analytic window's page does what a Graphs page does; its tools and this view's end each other.
		if let Some(g) = self.graphs().filter(|_| command != "settings") {
			self.set_tool(Tool::Pointer);
			let own = g.menu(command);
			let both = match command {
				"hide-show" if g.tool_on() => Some(Tool::HideShow),
				"attributes" => Some(Tool::Attributes),
				"set-conditions" => Some(Tool::Conditions),
				_ => None,
			};
			if let Some(tool) = both {
				self.set_tool(tool);
			}
			if own {
				return;
			}
		}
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
				if let Some(tab) = self.tab.upgrade() {
					super::docsettings::show_graphs(&tab);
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
				if let Some(g) = self.graphs() {
					g.show_entry(true, true);
				}
				return;
			}
			"graphing" | "plane-geometry" => {
				let Some(tab) = self.tab.upgrade() else { return };
				self.set_tool(Tool::Pointer);
				tab.keep_shown(self.pane, None);
				let on = command == "graphing";
				let edit = GeometryEdit::Graphing(on);
				tab.transaction(
					if on { "Graphing" } else { "Plane Geometry" },
					vec![Edit::Geometry { pane: self.pane, edit }],
					None,
					true,
				);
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
			"selection-guides" => {
				self.toggle_guides();
				return;
			}
			"pin" => {
				let on = self.page.borrow().as_ref().is_some_and(|p| !p.pinned);
				self.apply(if on { "Pin" } else { "Unpin" }, GeometryEdit::Pin { id: None, on });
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
			// Plane Geometry shows no graphs; the analytic window's answer above.
			"path-function" | "path-parametric" | "path-polar" => {
				use super::graphs::PathKind;
				self.set_tool(Tool::Pointer);
				let kind = match command {
					"path-function" => PathKind::Function,
					"path-parametric" => PathKind::Parametric,
					_ => PathKind::Polar,
				};
				if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
					glib::spawn_future_local(async move { super::dialogs::info(&w.win, kind.missing()).await });
				}
				return;
			}
			"text" => Tool::Text,
			"coordinates" => Tool::Coordinates,
			"point" => Tool::Point,
			"point-by-coordinates" => {
				self.set_tool(Tool::ByCoordinates);
				self.ask_coordinates(None, "(".to_owned());
				return;
			}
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
			"redefine" => Tool::Redefine,
			"select-region" => Tool::Region,
			"select-image" => Tool::Image,
			"mathdraw" => {
				if let Some(why) = self.no_mathdraw() {
					if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
						glib::spawn_future_local(async move { super::dialogs::info(&w.win, why).await });
					}
					return;
				}
				Tool::MathDraw
			}
			"set-conditions" => Tool::Conditions,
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

	/// For tests: a stroke with MathDraw through page points.
	pub fn draw_page(&self, points: &[(f64, f64)]) {
		self.stroke
			.borrow_mut()
			.extend(points.iter().map(|&(x, y)| self.px_of(Pt::new(x, y))));
		self.draw_stroke();
	}

	/// What a parabola drawn with MathDraw on a page with graphs is given to.
	pub fn connect_function(&self, f: impl Fn(&str) + 'static) {
		*self.on_function.borrow_mut() = Some(Box::new(f));
	}

	/// For tests: the object selected last.
	pub fn selected(&self) -> Option<u32> {
		self.selected.borrow().last().copied()
	}

	/// For tests: the copies Geometry Trace has left.
	pub fn trace_marks(&self) -> Vec<Shape> {
		self.trail.borrow().clone()
	}

	/// For tests: the functions the analytic window draws.
	pub fn curve_names(&self) -> Vec<String> {
		let drawn = self.graphs().map(|g| g.values_at(0.0)).unwrap_or_default();
		drawn
			.into_iter()
			.filter(|(_, shown, y)| *shown && y.is_some())
			.map(|c| c.0)
			.collect()
	}

	/// For tests: the drawn function `name` at `x`.
	pub fn curve_value(&self, name: &str, x: f64) -> Option<f64> {
		self.graphs()?.values_at(x).into_iter().find(|c| c.0 == name)?.2
	}

	/// Geometry Angle for the page frame; with the analytic window, whose graphs have their own unit, TI shows none.
	pub fn angle_text(&self) -> &'static str {
		match self.page.borrow().as_ref() {
			Some(g) if !g.analytic => ["RAD", "DEG", "GRAD"][usize::from(g.angle.clamp(1, 3)) - 1],
			_ => "",
		}
	}

	/// For tests: whether the scale bar shows.
	pub fn scale_shown(&self) -> bool {
		self.scale.is_visible()
	}

	/// For tests: the names and measurements shown.
	pub fn mark_texts(&self) -> Vec<String> {
		let own = self.labels.borrow().iter().map(|(l, _)| l.text().to_string()).collect();
		[own, self.graphs().map(|g| g.mark_texts()).unwrap_or_default()].concat()
	}
	/// For tests: where the text `text` stands, in widget pixels.
	pub fn mark_place(&self, text: &str) -> Option<(f64, f64)> {
		let labels = self.labels.borrow();
		labels
			.iter()
			.find(|(l, _)| l.text() == text)
			.map(|(l, _)| self.marks.child_position(l))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use gtk::cairo::{Context, Format, ImageSurface, PathSegment};

	#[test]
	fn a_chosen_blue_shows_on_a_dark_page() {
		let blue = Some(0x01_00FF);
		let grey = |c: gdk::RGBA| (c.red() + c.green()) / 2.0;
		assert_eq!(
			grey(colour_of(blue, &gdk::RGBA::BLACK)),
			0.0,
			"TI's blue on a light page"
		);
		assert!(grey(colour_of(blue, &gdk::RGBA::WHITE)) > 0.3);
	}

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
