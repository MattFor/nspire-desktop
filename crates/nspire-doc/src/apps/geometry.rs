//! Geometry pages (`TI.GeoGrapher` with `gg:fig/gg:mode` 2, TI's Plane Geometry view): the figure read from
//! TI's construction (`gg:fig/gg:objs`). Graphs and Geometry are one engine with two views, so the page is also a
//! [`super::Graphs`] view; this one keeps what plane geometry needs: each object's class (`point`), constructor
//! (`point_`, `pton_l`, `seg_pp`, `circle_p` with its radius `r`), parents, parameters and attributes, and the page's scale.
//!
//! A measurement is a `number` (`length_s`, `area_c`, `slope_l`, `angle_ppp`; `num` the value, `apre` 4 digits)
//! and a `text` on it (`text_`: `t` the place on the measured object or on the angle's mark, `dx dy` from there to
//! the text's top left corner); an angle also has its mark, a `circle_arc` `arcofa` on the number. TI 6.3 forms.

use std::collections::{HashMap, HashSet};

use crate::document::PaneRef;
use crate::xml::{self, Element, Node, Ns};
use crate::{AppKind, Error, invalid, structure};
use nspire_geo::{Def, Figure, Id, Pt, Shape};

/// A Geometry page's figure.
#[derive(Debug, Clone, PartialEq)]
pub struct Geometry {
	/// Page units per length unit (`geos`): a length shows as page distance / `scale`.
	pub scale: f64,
	/// The length unit (`geou`), `cm`.
	pub unit: String,
	/// The top left corner of the visible part of the page (`vpx`, `vpy`; page units, y up).
	pub view: Option<[f64; 2]>,
	/// Whether the scale bar shows (`ToolScale/vis`).
	pub scale_bar: bool,
	/// The construction in file order, the analytic window's objects included.
	pub objects: Vec<FigObject>,
}

/// One object of a construction.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FigObject {
	/// `gg:id`.
	pub id: u32,
	/// The element name: `point`, `segment`, `label`, `number`.
	pub class: String,
	/// How it is built: the empty element after `par` (`point_`, `seg_pp`, `lbl_p`, `length_s`).
	pub constructor: String,
	/// The objects it is built on (`gg:par`).
	pub parents: Vec<u32>,
	/// The constructor's parameters (`t`, `dx`), as written.
	pub params: Vec<(String, String)>,
	/// Stored position (`x`, `y`) of points, labels and texts.
	pub at: Option<[f64; 2]>,
	/// The name (`lbl`), when not empty.
	pub name: Option<String>,
	/// A label's or text's characters (`chrs` after its six format numbers), without the line break.
	pub text: Option<String>,
	/// Stored colour: `alco` (lines), `acol` (points, numbers) or `atco` (labels, texts).
	pub colour: Option<u32>,
	/// Stored fill colour (`afco`).
	pub fill: Option<u32>,
	/// Drawn (`asho` is not 0).
	pub shown: bool,
	/// A measurement's value (`num`).
	pub value: Option<f64>,
}

impl FigObject {
	/// A constructor parameter as a number.
	pub fn param(&self, name: &str) -> Option<f64> {
		self.params.iter().find(|(k, _)| k == name).and_then(|(_, v)| number(v))
	}
}

/// The objects every Graphs & Geometry page holds for its analytic window.
pub const ANALYTIC: [&str; 6] = ["axes_system", "axis", "grid", "axes_3d", "camera3d", "ztrace3d"];

pub(crate) fn number(s: &str) -> Option<f64> {
	s.trim().replace('\u{2212}', "-").parse().ok()
}

impl Geometry {
	/// The figure of a Graphs & Geometry pane, whichever view it shows.
	pub fn of(pane: &PaneRef) -> Result<Geometry, Error> {
		let w = pane.element();
		if pane.kind() != AppKind::Graphs {
			return Err(structure("not a Graphs & Geometry pane"));
		}
		Ok(read(w, &AppKind::Graphs.ns(w)?))
	}
}

pub(crate) fn read(w: &Element, ns: &Ns) -> Geometry {
	let fig = ns.child(w, "fig");
	let f = |k: &str| fig.and_then(|f| ns.text(f, k)).and_then(|t| number(&t));
	let objects = fig
		.and_then(|f| ns.child(f, "objs"))
		.map(|o| o.elements().map(|e| object(e, ns)).collect())
		.unwrap_or_default();
	let scale_bar = fig
		.and_then(|f| ns.child(f, "tool"))
		.and_then(|t| ns.child(t, "ToolScale"))
		.and_then(|t| ns.text(t, "vis"))
		.is_some_and(|v| v.trim() == "1");
	Geometry {
		scale: f("geos").filter(|s| *s > 0.0).unwrap_or(1.0),
		unit: fig.and_then(|f| ns.text(f, "geou")).unwrap_or_else(|| "cm".into()),
		view: f("vpx").zip(f("vpy")).map(|(x, y)| [x, y]),
		scale_bar,
		objects,
	}
}

fn object(e: &Element, ns: &Ns) -> FigObject {
	let text = |k: &str| ns.text(e, k);
	let num = |k: &str| text(k).and_then(|t| number(&t));
	let colour = |k: &str| text(k).and_then(|t| t.trim().parse().ok());
	let ctor = e
		.elements()
		.find(|c| !ns.is(c, "id") && !ns.is(c, "par"))
		.filter(|c| c.elements().all(|p| p.elements().next().is_none()) && c.text().is_empty());
	FigObject {
		id: text("id").and_then(|t| t.trim().parse().ok()).unwrap_or_default(),
		class: e.local_name().to_owned(),
		constructor: ctor.map(|c| c.local_name().to_owned()).unwrap_or_default(),
		parents: text("par")
			.map(|p| p.split_whitespace().filter_map(|v| v.parse().ok()).collect())
			.unwrap_or_default(),
		params: ctor
			.map(|c| c.elements().map(|p| (p.local_name().to_owned(), p.text())).collect())
			.unwrap_or_default(),
		at: num("x").zip(num("y")).map(|(x, y)| [x, y]),
		name: text("lbl").filter(|l| !l.is_empty()),
		text: text("chrs").map(|c| {
			let body = c.splitn(7, ' ').nth(6).unwrap_or_default();
			body.strip_suffix('\n').unwrap_or(body).to_owned()
		}),
		colour: colour("alco").or_else(|| colour("acol")).or_else(|| colour("atco")),
		fill: colour("afco"),
		shown: text("asho").is_none_or(|s| s.trim() != "0"),
		value: num("num"),
	}
}

impl Geometry {
	/// The figure as `nspire-geo` builds it, and the TI id of each of its objects by figure id. A point whose
	/// constructor this crate does not know stays where TI stored it; other unknown objects are left out.
	pub fn figure(&self) -> (Figure, Vec<u32>) {
		let mut fig = Figure::new();
		let mut ti = Vec::new();
		let mut map: HashMap<u32, Id> = HashMap::new();
		for o in &self.objects {
			let p = |i: usize| o.parents.get(i).and_then(|t| map.get(t)).copied();
			let pp = || Some((p(0)?, p(1)?));
			let def = match o.constructor.as_str() {
				"point_" => {
					o.at.filter(|a| a.iter().all(|v| v.is_finite()))
						.map(|[x, y]| Def::Point(Pt::new(x, y)))
				}
				"pton_l" => p(0).zip(o.param("t")).map(|(on, t)| Def::PointOn { on, t }),
				"circle_p" => p(0)
					.zip(o.param("r"))
					.map(|(centre, radius)| Def::CircleRadius { centre, radius }),
				"line_p" | "ray_p" => p(0).zip(o.param("ux").zip(o.param("uy"))).map(|(point, (x, y))| {
					let dir = Pt::new(x, y);
					if o.constructor == "line_p" {
						Def::LineDir { point, dir }
					} else {
						Def::RayDir { point, dir }
					}
				}),
				"seg_pp" => pp().map(|(a, b)| Def::Segment(a, b)),
				// An angle's mark hangs on its number; the figure builds it on the number's three points.
				"arcofa" => self
					.objects
					.iter()
					.find(|n| Some(&n.id) == o.parents.first() && n.constructor == "angle_ppp")
					.and_then(|n| {
						let q = |i: usize| n.parents.get(i).and_then(|t| map.get(t)).copied();
						Some(Def::AngleMark(q(0)?, q(1)?, q(2)?))
					}),
				"triangle_ppp" => pp().zip(p(2)).map(|((a, b), c)| Def::Triangle(a, b, c)),
				_ => Construct::ALL.iter().find(|c| c.ti().1 == o.constructor).and_then(|c| {
					c.def(
						&o.parents
							.iter()
							.map(|t| map.get(t).copied())
							.collect::<Option<Vec<_>>>()?,
					)
				}),
			}
			.or_else(|| {
				(o.class == "point")
					.then_some(o.at)
					.flatten()
					.filter(|a| a.iter().all(|v| v.is_finite()))
					.map(|[x, y]| Def::Point(Pt::new(x, y)))
			});
			if let Some(Ok(id)) = def.map(|d| fig.add(d)) {
				map.insert(o.id, id);
				ti.push(o.id);
			}
		}
		(fig, ti)
	}
}

/// Geometry ▸ Measurement tools: a number object, the text that shows it, and for an angle its mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
	/// The length of a segment.
	Length,
	/// The area of a circle.
	Area,
	/// The slope of a line, segment, ray or vector.
	Slope,
	/// The angle at the second of three points, in degrees.
	Angle,
}

impl Measure {
	const ALL: [Measure; 4] = [Measure::Length, Measure::Area, Measure::Slope, Measure::Angle];

	/// TI's name of the tool, for the undo label.
	pub fn title(self) -> &'static str {
		match self {
			Measure::Length => "Length",
			Measure::Area => "Area",
			Measure::Slope => "Slope",
			Measure::Angle => "Angle",
		}
	}

	/// What it takes, click by click. Length, Area and Slope then take one more click: where the result goes.
	pub fn takes(self) -> &'static [Takes] {
		match self {
			Measure::Length => &[Takes::Segment],
			Measure::Area => &[Takes::Circle],
			Measure::Slope => &[Takes::Straight],
			Measure::Angle => &[Takes::Point, Takes::Point, Takes::Point],
		}
	}

	/// Whether a click places the result (TI puts an angle's text by its mark).
	pub fn placed(self) -> bool {
		self != Measure::Angle
	}

	fn ctor(self) -> &'static str {
		match self {
			Measure::Length => "length_s",
			Measure::Area => "area_c",
			Measure::Slope => "slope_l",
			Measure::Angle => "angle_ppp",
		}
	}

	/// The value from the parents' shapes, in the page's unit (`scale` page units each).
	fn value(self, s: &[&Shape], scale: f64) -> Option<f64> {
		let v = match (self, s) {
			(Measure::Length, [Shape::Segment(a, b)]) => a.dist(*b) / scale,
			(Measure::Area, [Shape::Circle { radius, .. }]) => std::f64::consts::PI * radius * radius / (scale * scale),
			(Measure::Slope, [l]) => {
				let (a, b, ..) = l.linear()?;
				(b.y - a.y) / (b.x - a.x)
			}
			(Measure::Angle, [Shape::Point(a), Shape::Point(v), Shape::Point(c)]) => {
				let (u, w) = ((*a - *v).unit()?, (*c - *v).unit()?);
				u.cross(w).abs().atan2(u.dot(w)).to_degrees()
			}
			_ => return None,
		};
		v.is_finite().then_some(v)
	}

	/// The text TI shows: four significant digits (`apre` 4) and the unit.
	fn text(self, v: f64, unit: &str) -> String {
		let mag = if v == 0.0 { 0 } else { v.abs().log10().floor() as i32 };
		let raw = format!("{:.*}", (3 - mag).max(0) as usize, v);
		let trimmed = if raw.contains('.') {
			raw.trim_end_matches('0').trim_end_matches('.')
		} else {
			raw.as_str()
		};
		let s = if trimmed == "-0" {
			"0".to_owned()
		} else {
			trimmed.replace('-', "\u{2212}")
		};
		match self {
			Measure::Length => format!("{s} {unit}"),
			Measure::Area => format!("{s} {unit}\u{b2}"),
			Measure::Slope => s,
			Measure::Angle => format!("{s}\u{b0}"),
		}
	}

	/// The point a text's `t` names: on the measured object, or on an angle's mark.
	fn anchor(self, s: &[&Shape], t: f64) -> Option<Pt> {
		match (self, s) {
			(Measure::Angle, [Shape::Point(a), Shape::Point(v), Shape::Point(c)]) => {
				nspire_geo::angle_mark(*a, *v, *c)?.at(t)
			}
			(_, [s]) => s.at(t),
			_ => None,
		}
	}
}

/// A measurement worked out from the figure.
struct Measured {
	kind: Measure,
	value: f64,
	text: String,
	parents: Vec<Shape>,
}

impl Geometry {
	/// Every measurement whose objects are drawn, by the number's id. Only one whose stored text this code writes
	/// again from its stored value is live: another precision or angle unit stays as TI saved it.
	fn measured(&self, shapes: &[Option<Shape>], ti: &[u32]) -> HashMap<u32, Measured> {
		let by_ti: HashMap<u32, &Shape> = ti
			.iter()
			.zip(shapes)
			.filter_map(|(t, s)| Some((*t, s.as_ref()?)))
			.collect();
		let shown: HashMap<u32, &str> = self
			.objects
			.iter()
			.filter(|o| o.constructor == "text_")
			.filter_map(|o| Some((*o.parents.first()?, o.text.as_deref()?)))
			.collect();
		let mut out = HashMap::new();
		for o in self.objects.iter().filter(|o| o.class == "number") {
			let Some(kind) = Measure::ALL.into_iter().find(|m| m.ctor() == o.constructor) else {
				continue;
			};
			if o.value.map(|v| kind.text(v, &self.unit)).as_deref() != shown.get(&o.id).copied() {
				continue;
			}
			let Some(parents) = o
				.parents
				.iter()
				.map(|p| by_ti.get(p).copied())
				.collect::<Option<Vec<_>>>()
			else {
				continue;
			};
			if let Some(value) = kind.value(&parents, self.scale) {
				out.insert(
					o.id,
					Measured {
						kind,
						value,
						text: kind.text(value, &self.unit),
						parents: parents.into_iter().cloned().collect(),
					},
				);
			}
		}
		out
	}

	/// Each measurement text's characters and top left corner after the figure moved (TI ids; `shapes` by figure
	/// id, as [`Geometry::figure`] numbers them).
	pub fn texts(&self, shapes: &[Option<Shape>], ti: &[u32]) -> HashMap<u32, (String, Pt)> {
		let measured = self.measured(shapes, ti);
		self.objects
			.iter()
			.filter(|o| o.constructor == "text_")
			.filter_map(|o| {
				let m = measured.get(o.parents.first()?)?;
				let parents: Vec<&Shape> = m.parents.iter().collect();
				let at = m.kind.anchor(&parents, o.param("t").unwrap_or(0.0))?;
				let d = Pt::new(o.param("dx").unwrap_or(0.0), o.param("dy").unwrap_or(0.0));
				Some((o.id, (m.text.clone(), at + d)))
			})
			.collect()
	}
}

/// What the tools build on objects they take one click at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Construct {
	/// Between two points.
	Segment,
	/// From a point to another.
	Vector,
	/// Centre and a point on it.
	Circle,
	/// Three corners.
	Triangle,
	/// Construction ▸ Perpendicular: a straight object, then the point it goes through.
	Perpendicular,
	/// Construction ▸ Parallel: a straight object, then the point it goes through.
	Parallel,
	/// Construction ▸ Perpendicular Bisector of a segment.
	PerpBisector,
	/// Construction ▸ Angle Bisector: three points, the vertex second.
	AngleBisector,
	/// Construction ▸ Midpoint of a segment.
	Midpoint,
}

/// What a tool takes at one click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
	/// A point; a click elsewhere makes one.
	Point,
	/// A line, segment, ray or vector.
	Straight,
	/// A segment.
	Segment,
	/// A circle.
	Circle,
}

impl Takes {
	/// Whether an object of TI's class `class` fits.
	pub fn fits(self, class: &str) -> bool {
		match self {
			Takes::Point => class == "point",
			Takes::Straight => matches!(class, "line" | "segment" | "ray" | "vector"),
			Takes::Segment => class == "segment",
			Takes::Circle => class == "circle",
		}
	}
}

impl Construct {
	const ALL: [Construct; 9] = [
		Construct::Segment,
		Construct::Vector,
		Construct::Circle,
		Construct::Triangle,
		Construct::Perpendicular,
		Construct::Parallel,
		Construct::PerpBisector,
		Construct::AngleBisector,
		Construct::Midpoint,
	];

	/// TI's name of the tool, for the undo label.
	pub fn title(self) -> &'static str {
		match self {
			Construct::Segment => "Segment",
			Construct::Vector => "Vector",
			Construct::Circle => "Circle",
			Construct::Triangle => "Triangle",
			Construct::Perpendicular => "Perpendicular",
			Construct::Parallel => "Parallel",
			Construct::PerpBisector => "Perpendicular Bisector",
			Construct::AngleBisector => "Angle Bisector",
			Construct::Midpoint => "Midpoint",
		}
	}

	/// What it takes, click by click.
	pub fn takes(self) -> &'static [Takes] {
		use Takes::{Point as P, Segment as S, Straight as L};
		match self {
			Construct::Segment | Construct::Vector | Construct::Circle => &[P, P],
			Construct::Triangle | Construct::AngleBisector => &[P, P, P],
			Construct::Perpendicular | Construct::Parallel => &[L, P],
			Construct::PerpBisector | Construct::Midpoint => &[S],
		}
	}

	/// (class, constructor) as TI writes them.
	fn ti(self) -> (&'static str, &'static str) {
		match self {
			Construct::Segment => ("segment", "seg_pp"),
			Construct::Vector => ("vector", "vector_pp"),
			Construct::Circle => ("circle", "circle_pp"),
			Construct::Triangle => ("triangle", "triangle_ppp"),
			Construct::Perpendicular => ("line", "perpline_lp"),
			Construct::Parallel => ("line", "paraline_lp"),
			Construct::PerpBisector => ("line", "perpbis_s"),
			Construct::AngleBisector => ("line", "anglebis_ppp"),
			Construct::Midpoint => ("point", "midpt_s"),
		}
	}

	fn def(self, p: &[Id]) -> Option<Def> {
		Some(match (self, p) {
			(Construct::Segment, [a, b]) => Def::Segment(*a, *b),
			(Construct::Vector, [a, b]) => Def::Vector(*a, *b),
			(Construct::Circle, [c, t]) => Def::Circle {
				centre: *c,
				through: *t,
			},
			(Construct::Triangle, [a, b, c]) => Def::Triangle(*a, *b, *c),
			(Construct::Perpendicular, [l, p]) => Def::Perpendicular { to: *l, through: *p },
			(Construct::Parallel, [l, p]) => Def::Parallel { to: *l, through: *p },
			(Construct::PerpBisector, [s]) => Def::PerpBisector(*s),
			(Construct::AngleBisector, [a, v, c]) => Def::AngleBisector(*a, *v, *c),
			(Construct::Midpoint, [s]) => Def::Midpoint(*s),
			_ => return None,
		})
	}
}

/// Changes to a Geometry page. Each keeps the cached positions TI stores (points, labels) in step.
#[derive(Debug, Clone, PartialEq)]
pub enum GeometryEdit {
	/// A free point at a page position.
	AddPoint {
		/// Page units, y up.
		at: [f64; 2],
	},
	/// A point on a line, at the position nearest `at`.
	AddPointOn {
		/// The line's id.
		on: u32,
		/// Page units, y up.
		at: [f64; 2],
	},
	/// A circle with a centre and a radius, as TI's Circle tool makes it (`circle_p`).
	AddCircle {
		/// The centre point's id.
		centre: u32,
		/// Page units.
		radius: f64,
	},
	/// A line or ray from a point toward a page position, as TI's Line and Ray tools make them (`line_p`,
	/// `ray_p`: the point and a direction).
	AddLine {
		/// The point's id.
		from: u32,
		/// Page units, y up.
		toward: [f64; 2],
		/// A ray, not a line.
		ray: bool,
	},
	/// An object built on others.
	Add {
		/// What to build.
		kind: Construct,
		/// The ids of what it takes ([`Construct::takes`]), in order.
		parents: Vec<u32>,
	},
	/// A measurement of objects ([`Measure::takes`]), its text with its top left corner at `at` (page units, y
	/// up); without `at`, or for an angle, where TI puts it.
	Measure {
		/// What to measure.
		kind: Measure,
		/// The measured objects' ids.
		of: Vec<u32>,
		/// Where the text goes.
		at: Option<[f64; 2]>,
	},
	/// Moves points: a free point to its position, a point on an object to the nearest position on it.
	Move(Vec<(u32, [f64; 2])>),
	/// Names a point; an empty name takes its label away.
	Rename {
		/// The point's id.
		id: u32,
		/// The name, as TI shows it.
		name: String,
	},
	/// Deletes objects and everything built on them.
	Delete(Vec<u32>),
}

/// The stored colours of new objects (bit 16 flipped, as TI writes them).
const POINT_COLOUR: u32 = 0x01_0000;
const LINE_COLOUR: u32 = 0x01_0000;
/// The fill of a new circle or triangle (no fill).
const NO_FILL: u32 = 268_435_199;
/// One handheld pixel in page units.
const PX: f64 = 16.0 / 159.0;
/// A one-line label's height.
const LINE_H: f64 = 22.0 * PX;

fn tail(p: &str) -> String {
	format!(
		"<{p}:gpid>0</{p}:gpid><{p}:pin>0</{p}:pin><{p}:lhf></{p}:lhf><{p}:dlc></{p}:dlc><{p}:dfc></{p}:dfc><{p}:dbc></{p}:dbc>"
	)
}

fn n(v: f64) -> String {
	super::ti_number(v)
}

fn objs_mut<'e>(w: &'e mut Element, ns: &Ns) -> Result<&'e mut Element, Error> {
	let (i, _) = ns
		.find(w, "fig")
		.ok_or_else(|| structure("Geometry page without gg:fig"))?;
	let fig = w.children[i].as_element_mut().ok_or_else(|| structure("gg:fig"))?;
	let (j, _) = ns
		.find(fig, "objs")
		.ok_or_else(|| structure("Geometry page without gg:objs"))?;
	fig.children[j].as_element_mut().ok_or_else(|| structure("gg:objs"))
}

fn object_mut<'e>(objs: &'e mut Element, ns: &Ns, id: u32) -> Option<&'e mut Element> {
	objs.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|e| ns.text(e, "id").and_then(|t| t.trim().parse().ok()) == Some(id))
}

fn set_text(e: &mut Element, ns: &Ns, local: &str, text: &str) {
	if let Some((i, _)) = ns.find(e, local)
		&& let Some(c) = e.children[i].as_element_mut()
		&& c.text() != text
	{
		c.set_text(text);
	}
}

fn append(objs: &mut Element, ns: &Ns, body: &str) -> Result<(), Error> {
	let text = format!("<objs xmlns:{}=\"{}\">{body}</objs>", ns.prefix(), ns.uri());
	let parsed = xml::parse(&text).map_err(|error| Error::Xml {
		entry: "Geometry".into(),
		error,
	})?;
	objs.self_closing = false;
	objs.children
		.extend(parsed.root.children.into_iter().filter(|c| c.as_element().is_some()));
	Ok(())
}

/// `par` with each id followed by a space, as TI writes it; nothing without parents.
fn par_xml(p: &str, parents: &[u32]) -> String {
	if parents.is_empty() {
		return String::new();
	}
	let ids: String = parents.iter().map(|id| format!("{id} ")).collect();
	format!("<{p}:par>{ids}</{p}:par>")
}

fn point_xml(p: &str, id: u32, parents: &[u32], ctor: &str, at: Pt) -> String {
	format!(
		"<{p}:point><{p}:id>{id}</{p}:id>{par}{ctor}<{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y><{p}:acol>{POINT_COLOUR}</{p}:acol>\
		<{p}:adst>0</{p}:adst><{p}:ansy>0</{p}:ansy><{p}:asho>1</{p}:asho><{p}:aloc>0</{p}:aloc>\
		<{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:point>",
		par = par_xml(p, parents),
		x = n(at.x),
		y = n(at.y),
		t = tail(p),
	)
}

#[cfg(test)]
#[test]
fn measurement_texts_have_four_significant_digits() {
	for (kind, v, text) in [
		(Measure::Length, 8.7755120626407, "8.776 cm"),
		(Measure::Angle, 67.3801350519596, "67.38\u{b0}"),
		(Measure::Slope, -0.1484375, "\u{2212}0.1484"),
		(Measure::Area, 21.5051405505967, "21.51 cm\u{b2}"),
		(Measure::Length, 15.9999937190998, "16 cm"),
		(Measure::Slope, 0.0, "0"),
		(Measure::Slope, -0.000_012_344, "\u{2212}0.00001234"),
		(Measure::Slope, 12345.6, "12346"),
	] {
		assert_eq!(kind.text(v, "cm"), text, "{v}");
	}
}

/// The width TI gives a measurement's text.
// ponytail: 7.5 handheld pixels a character (four of TI's texts measured); TI measures its own font when it opens.
fn text_width(text: &str) -> f64 {
	text.chars().count() as f64 * 7.5 * PX
}

/// The width TI gives a name label.
// ponytail: 11 handheld pixels a character (A and B measured; C is 12); TI measures its own font.
fn label_width(name: &str) -> f64 {
	name.chars().count() as f64 * 11.0 * PX
}

pub(crate) fn apply(root: &mut Element, path: [usize; 2], ns: &Ns, edit: GeometryEdit) -> Result<(), Error> {
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let page = read(w, ns);
	// Up to three objects at a time (a measurement, its text and its mark); TI's ids are 32 bits.
	let next = page
		.objects
		.iter()
		.map(|o| o.id)
		.max()
		.unwrap_or(0)
		.checked_add(1)
		.filter(|n| n.checked_add(2).is_some())
		.ok_or_else(|| invalid("the page has no free object id"))?;
	let (fig, ti) = page.figure();
	let shapes = fig.shapes();
	let shape_of = |id: u32| ti.iter().position(|&t| t == id).and_then(|i| shapes[i].clone());
	let p = ns.prefix().to_owned();
	let finite = |at: [f64; 2]| at.iter().all(|v| v.is_finite()).then(|| Pt::new(at[0], at[1]));
	match edit {
		GeometryEdit::AddPoint { at } => {
			let at = finite(at).ok_or_else(|| invalid("a point needs a finite position"))?;
			append(
				objs_mut(w, ns)?,
				ns,
				&point_xml(&p, next, &[], &format!("<{p}:point_></{p}:point_>"), at),
			)
		}
		GeometryEdit::AddPointOn { on, at } => {
			let at = finite(at).ok_or_else(|| invalid("a point needs a finite position"))?;
			let line = page
				.objects
				.iter()
				.find(|o| o.id == on)
				.ok_or_else(|| invalid(format!("no object {on}")))?;
			let shape = shape_of(on).filter(|_| line.class == "line");
			let (t, q) = shape
				.and_then(|s| s.project(at))
				.ok_or_else(|| invalid("points can be put on lines only"))?;
			let ctor = format!(
				"<{p}:pton_l><{p}:t>{t}</{p}:t><{p}:rstv>0</{p}:rstv><{p}:aani>0</{p}:aani><{p}:aanb>0</{p}:aanb>\
				<{p}:sg>0</{p}:sg></{p}:pton_l>",
				t = n(t)
			);
			append(objs_mut(w, ns)?, ns, &point_xml(&p, next, &[on], &ctor, q))
		}
		GeometryEdit::AddCircle { centre, radius } => {
			if !page.objects.iter().any(|o| o.id == centre && o.class == "point") {
				return Err(invalid(format!("no point {centre}")));
			}
			if !(radius.is_finite() && radius > 0.0) {
				return Err(invalid("a circle needs a radius above 0"));
			}
			let body = format!(
				"<{p}:circle><{p}:id>{next}</{p}:id><{p}:par>{centre} </{p}:par><{p}:circle_p><{p}:r>{r}</{p}:r></{p}:circle_p>\
				<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:afco>{NO_FILL}</{p}:afco><{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth>\
				<{p}:asho>1</{p}:asho><{p}:aces>0</{p}:aces><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:circle>",
				r = n(radius),
				t = tail(&p)
			);
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::AddLine { from, toward, ray } => {
			let a = page
				.objects
				.iter()
				.find(|o| o.id == from && o.class == "point")
				.and_then(|_| shape_of(from))
				.and_then(|s| match s {
					Shape::Point(a) => Some(a),
					_ => None,
				})
				.ok_or_else(|| invalid(format!("no point {from}")))?;
			let to = finite(toward).ok_or_else(|| invalid("a line needs a finite direction"))?;
			let dir = (to - a)
				.unit()
				.ok_or_else(|| invalid("a line needs two different places"))?;
			let (class, sm2) = if ray { ("ray", 6.0) } else { ("line", a.dist(to)) };
			let body = format!(
				"<{p}:{class}><{p}:id>{next}</{p}:id><{p}:par>{from} </{p}:par><{p}:{class}_p><{p}:ux>{ux}</{p}:ux>\
				<{p}:uy>{uy}</{p}:uy></{p}:{class}_p><{p}:smrt>1</{p}:smrt><{p}:sm1>0</{p}:sm1><{p}:sm2>{sm2}</{p}:sm2>\
				<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:acst>0</{p}:acst><{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth>\
				<{p}:asho>1</{p}:asho><{p}:ales>0</{p}:ales><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:{class}>",
				ux = n(dir.x),
				uy = n(dir.y),
				sm2 = n(sm2),
				t = tail(&p)
			);
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::Add { kind, parents } => {
			let takes = kind.takes();
			let fits = parents.len() == takes.len()
				&& parents
					.iter()
					.zip(takes)
					.all(|(id, t)| page.objects.iter().any(|o| o.id == *id && t.fits(&o.class)));
			let distinct = parents.iter().enumerate().all(|(i, id)| !parents[..i].contains(id));
			// The figure must hold it too, so that it can be drawn and its cached position written.
			let mut fig = fig;
			let built = parents
				.iter()
				.map(|id| ti.iter().position(|t| t == id))
				.collect::<Option<Vec<_>>>()
				.and_then(|ids| kind.def(&ids))
				.and_then(|d| fig.add(d).ok());
			let Some(built) = built.filter(|_| fits && distinct) else {
				return Err(invalid(format!("{} cannot be built on these objects", kind.title())));
			};
			let (class, ctor) = kind.ti();
			let ctor_xml = format!("<{p}:{ctor}></{p}:{ctor}>");
			if class == "point" {
				let Some(Shape::Point(at)) = fig.shapes()[built] else {
					return Err(invalid(format!("{} has no position here", kind.title())));
				};
				return append(objs_mut(w, ns)?, ns, &point_xml(&p, next, &parents, &ctor_xml, at));
			}
			let straight = |smart: u8| {
				format!(
					"<{p}:smrt>{smart}</{p}:smrt><{p}:sm1>\u{2212}6</{p}:sm1><{p}:sm2>6</{p}:sm2><{p}:alco>{LINE_COLOUR}</{p}:alco>\
					<{p}:acst>0</{p}:acst><{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:ales>0</{p}:ales>"
				)
			};
			let attrs = match class {
				"triangle" => format!(
					"<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:afco>{NO_FILL}</{p}:afco><{p}:apst>0</{p}:apst>\
					<{p}:avst>0</{p}:avst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho>"
				),
				"circle" => format!(
					"<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:afco>{NO_FILL}</{p}:afco><{p}:apst>0</{p}:apst>\
					<{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:aces>0</{p}:aces>"
				),
				// TI keeps a constructed line's extent itself (smrt 1).
				"line" => straight(1),
				_ => straight(0),
			};
			let body = format!(
				"<{p}:{class}><{p}:id>{next}</{p}:id>{par}{ctor_xml}{attrs}<{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:{class}>",
				par = par_xml(&p, &parents),
				t = tail(&p)
			);
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::Measure { kind, of, at } => {
			let fits = of.len() == kind.takes().len()
				&& of
					.iter()
					.zip(kind.takes())
					.all(|(id, t)| page.objects.iter().any(|o| o.id == *id && t.fits(&o.class)));
			let distinct = of.iter().enumerate().all(|(i, id)| !of[..i].contains(id));
			let shapes: Option<Vec<Shape>> = of.iter().map(|id| shape_of(*id)).collect();
			let parents: Vec<&Shape> = shapes.iter().flatten().collect();
			let value = shapes
				.as_ref()
				.filter(|_| fits && distinct)
				.and_then(|_| kind.value(&parents, page.scale))
				.ok_or_else(|| invalid(format!("{} cannot measure these objects", kind.title())))?;
			// TI's angle text sits by the start of its mark; another goes where the user put it.
			let (t, d) = match (kind, at.and_then(finite)) {
				(Measure::Angle, _) => (0.0, Pt::new(-0.4, 0.0)),
				(_, Some(q)) => {
					let (t, a) = parents[0].project(q).ok_or_else(|| invalid("no place on the object"))?;
					(t, q - a)
				}
				(_, None) => (0.0, Pt::new(0.0, LINE_H)),
			};
			let corner = kind
				.anchor(&parents, t)
				.map(|a| a + d)
				.ok_or_else(|| invalid("no place for the text"))?;
			let text = kind.text(value, &page.unit);
			let params = if kind == Measure::Length {
				format!("<{p}:untx>0</{p}:untx><{p}:unty>0</{p}:unty>")
			} else {
				String::new()
			};
			let ctor = kind.ctor();
			let mut body = format!(
				"<{p}:number><{p}:id>{next}</{p}:id>{par}<{p}:{ctor}>{params}</{p}:{ctor}><{p}:num>{v}</{p}:num><{p}:cpr>0</{p}:cpr>\
				<{p}:anst>0</{p}:anst><{p}:apre>4</{p}:apre><{p}:aloc>0</{p}:aloc><{p}:asho>1</{p}:asho><{p}:acol>0</{p}:acol>\
				<{p}:tge></{p}:tge><{p}:anfc>1</{p}:anfc><{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>{tl}</{p}:number>\
				<{p}:text><{p}:id>{id}</{p}:id><{p}:par>{next} </{p}:par><{p}:text_><{p}:dx>{dx}</{p}:dx><{p}:dy>{dy}</{p}:dy>\
				<{p}:t>{t}</{p}:t></{p}:text_><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>1</{p}:deta><{p}:atta>1</{p}:atta>\
				<{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y><{p}:w>{tw}</{p}:w><{p}:h>{h}</{p}:h><{p}:atco>1</{p}:atco><{p}:afon>0</{p}:afon>\
				<{p}:asho>1</{p}:asho><{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr>\
				<{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tl}</{p}:text>",
				par = par_xml(&p, &of),
				v = n(value),
				id = next + 1,
				dx = n(d.x),
				dy = n(d.y),
				t = n(t),
				chrs = xml::escape(&format!("1 1 1 0 0 1 {text}\n")),
				x = n(corner.x),
				y = n(corner.y),
				tw = n(text_width(&text)),
				h = n(LINE_H),
				tl = tail(&p),
			);
			if kind == Measure::Angle {
				body += &format!(
					"<{p}:circle_arc><{p}:id>{id}</{p}:id><{p}:par>{next} </{p}:par><{p}:arcofa></{p}:arcofa>\
					<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:apst>1</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho>\
					<{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tl}</{p}:circle_arc>",
					id = next + 2,
					tl = tail(&p),
				);
			}
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::Move(moves) => {
			let mut fig = fig;
			for (id, at) in moves {
				let at = finite(at).ok_or_else(|| invalid("a point needs a finite position"))?;
				let i = ti
					.iter()
					.position(|&t| t == id)
					.ok_or_else(|| invalid(format!("no point {id}")))?;
				let free = page
					.objects
					.iter()
					.any(|o| o.id == id && matches!(o.constructor.as_str(), "point_" | "pton_l"));
				if !free || !fig.move_point(i, at) {
					return Err(invalid(format!("object {id} cannot be moved")));
				}
			}
			write_positions(objs_mut(w, ns)?, ns, &page, &fig, &ti);
			Ok(())
		}
		GeometryEdit::Rename { id, name } => {
			let point = page.objects.iter().find(|o| o.id == id && o.class == "point");
			let at = point
				.and_then(|o| o.at)
				.ok_or_else(|| invalid(format!("no point {id}")))?;
			super::check_text(&name)?;
			if name.chars().any(char::is_control) {
				return Err(invalid("a name is one line"));
			}
			let label = page.objects.iter().find(|o| o.class == "label" && o.parents == [id]);
			let objs = objs_mut(w, ns)?;
			if let Some(e) = object_mut(objs, ns, id) {
				set_text(e, ns, "lbl", &name);
			}
			match label {
				Some(l) if name.is_empty() => {
					objs.children.retain(|c| {
						c.as_element()
							.is_none_or(|e| ns.text(e, "id").and_then(|t| t.trim().parse::<u32>().ok()) != Some(l.id))
					});
				}
				Some(l) => {
					if let Some(e) = object_mut(objs, ns, l.id) {
						set_text(e, ns, "chrs", &format!("1 1 3 0 0 0 {name}\n"));
						set_text(e, ns, "w", &n(label_width(&name)));
					}
				}
				None if name.is_empty() => {}
				None => {
					let body = format!(
						"<{p}:label><{p}:id>{next}</{p}:id><{p}:par>{id} </{p}:par><{p}:lbl_p><{p}:t>0</{p}:t><{p}:dx>0</{p}:dx>\
						<{p}:dy>0</{p}:dy></{p}:lbl_p><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>0</{p}:deta><{p}:atta>1</{p}:atta>\
						<{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y><{p}:w>{lw}</{p}:w><{p}:h>{h}</{p}:h><{p}:atco>{POINT_COLOUR}</{p}:atco>\
						<{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho><{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb>\
						<{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:label>",
						chrs = xml::escape(&format!("1 1 3 0 0 0 {name}\n")),
						x = n(at[0]),
						y = n(at[1]),
						lw = n(label_width(&name)),
						h = n(LINE_H),
						t = tail(&p),
					);
					append(objs, ns, &body)?;
				}
			}
			Ok(())
		}
		GeometryEdit::Delete(ids) => {
			// Everything whose parents include a deleted object goes too (file order puts parents first).
			let mut gone: HashSet<u32> = HashSet::new();
			for o in &page.objects {
				if ids.contains(&o.id) || o.parents.iter().any(|p| gone.contains(p)) {
					gone.insert(o.id);
				}
			}
			if gone.is_empty() {
				return Err(invalid("nothing to delete"));
			}
			let objs = objs_mut(w, ns)?;
			objs.children.retain(|c| {
				c.as_element()
					.and_then(|e| ns.text(e, "id"))
					.and_then(|t| t.trim().parse::<u32>().ok())
					.is_none_or(|id| !gone.contains(&id))
			});
			Ok(())
		}
	}
}

/// A new Geometry page, as TI 6.3 writes it.
pub(crate) fn new_widget(guid: &str) -> Result<Element, Error> {
	let text = include_str!("geometry-empty.xml").replace("{GUID}", guid);
	xml::parse(&text).map(|d| d.root).map_err(|error| Error::Xml {
		entry: "Geometry".into(),
		error,
	})
}

/// Writes every point's position from `fig` (and a moved point on a line's `t`), moves the names with them, and
/// works out every measurement and its text again.
fn write_positions(objs: &mut Element, ns: &Ns, page: &Geometry, fig: &Figure, ti: &[u32]) {
	let shapes = fig.shapes();
	let mut at: HashMap<u32, Pt> = HashMap::new();
	let mut index: HashMap<u32, Id> = HashMap::new();
	for (i, s) in shapes.iter().enumerate() {
		index.insert(ti[i], i);
		if let Some(Shape::Point(q)) = s {
			at.insert(ti[i], *q);
		}
	}
	let measured = page.measured(&shapes, ti);
	let texts = page.texts(&shapes, ti);
	let objects: HashMap<u32, &FigObject> = page.objects.iter().map(|o| (o.id, o)).collect();
	for e in objs.children.iter_mut().filter_map(Node::as_element_mut) {
		let Some(o) = ns
			.text(e, "id")
			.and_then(|t| t.trim().parse::<u32>().ok())
			.and_then(|id| objects.get(&id))
		else {
			continue;
		};
		if let Some(m) = measured.get(&o.id) {
			set_text(e, ns, "num", &n(m.value));
		} else if let Some((text, q)) = texts.get(&o.id) {
			// The six style fields before the text stay as saved.
			let chrs = ns.text(e, "chrs").unwrap_or_default();
			let head: Vec<&str> = chrs.splitn(7, ' ').take(6).collect();
			set_text(e, ns, "chrs", &format!("{} {text}\n", head.join(" ")));
			set_text(e, ns, "w", &n(text_width(text)));
			set_text(e, ns, "x", &n(q.x));
			set_text(e, ns, "y", &n(q.y));
		} else if o.class == "point"
			&& let Some(q) = at.get(&o.id)
		{
			set_text(e, ns, "x", &n(q.x));
			set_text(e, ns, "y", &n(q.y));
			if let (Some(i), "pton_l") = (index.get(&o.id), o.constructor.as_str())
				&& let Some(Def::PointOn { t, .. }) = fig.get(*i)
				&& let Some((k, _)) = ns.find(e, "pton_l")
				&& let Some(c) = e.children[k].as_element_mut()
			{
				set_text(c, ns, "t", &n(*t));
			}
		} else if o.class == "label"
			&& o.constructor == "lbl_p"
			&& let Some(q) = o.parents.first().and_then(|p| at.get(p))
		{
			let (dx, dy) = (o.param("dx").unwrap_or(0.0), o.param("dy").unwrap_or(0.0));
			set_text(e, ns, "x", &n(q.x + dx));
			set_text(e, ns, "y", &n(q.y + dy));
		}
	}
}

#[cfg(test)]
#[test]
fn ids_at_the_top_of_their_range_refuse_new_objects() {
	let w = new_widget("g").expect("a new page");
	let mut root = xml::parse(&format!("<r><s>{}</s></r>", w.to_xml()))
		.expect("parses")
		.root;
	let page = root.element_mut(&[0, 0]).expect("page");
	let ns = AppKind::Graphs.ns(page).expect("namespace");
	let p = ns.prefix().to_owned();
	let point = point_xml(
		&p,
		u32::MAX - 1,
		&[],
		&format!("<{p}:point_></{p}:point_>"),
		Pt::new(1.0, 1.0),
	);
	append(objs_mut(page, &ns).expect("objects"), &ns, &point).expect("appends");
	let add = GeometryEdit::AddPoint { at: [0.0, 0.0] };
	assert!(apply(&mut root, [0, 0], &ns, add).is_err());
}
