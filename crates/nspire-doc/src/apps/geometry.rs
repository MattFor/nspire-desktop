//! Geometry pages (`TI.GeoGrapher` with `gg:fig/gg:mode` 2, TI's Plane Geometry view): the figure read from
//! TI's construction (`gg:fig/gg:objs`). Graphs and Geometry are one engine with two views, so the page is also a
//! [`super::Graphs`] view; this one keeps what plane geometry needs: each object's class (`point`), constructor
//! (`point_`, `pton_l`, `seg_pp`, `circle_p` with its radius `r`), parents, parameters and attributes, and the page's scale.
//!
//! A measurement is a `number` (`length_s`, `length_pp`, `perim_c`, `perim_pol`, `area_c`, `area_pol`, `slope_l`,
//! `angle_ppp`, `dirangle_ppp`; `num` the value, an angle in Geometry Angle's unit; `apre` the digits, Display
//! Digits) and a `text` on it (`text_`: `t` the place on the measured object, on a polygon the side's index plus the
//! fraction along it, or on the angle's mark; `dx dy` from there to the text's top left corner; `atta` 0 keeps it
//! where it is); an angle also has its mark, a `circle_arc` `arcofa` (`dirangle_ca` for a directed angle) on the
//! number. Calculate: `expression` `r_expr` (`expr`), `text_ref` from the free text to it, and a `number` `calc`
//! (`par` the expression, then a number for each variable) with its `text_`. Measurement transfer: `point`
//! `meastr_r` (`par` the ray, then the number). Attributes: `apth` weight, `apst` style. TI 6.3 forms.
//!
//! Points & Lines and Shapes: `pton_c` (`t` an angle, 0 to 2π), `tgline_p` on its point, `carc_ppp`, `rect_pp`
//! (`d` the signed height along `ux uy`), `pol_pts`, `pol_reg` (`s` sides, `r` a star's step), `compass_ps`
//! (centre, segment), `locus_pt` (driving point, then traced point), the `geoellipse` `el_ffp` and `geohyperbola`
//! `hyperb_ffp` (two foci, a point on it), `geoparabola` `pab_fv` and `pab_fd`, `geogenericconic` `conic_5p` (five
//! points on it), all with the same attributes.
//! Crossings: `point_ll` of two straight objects, the `sequence` `pts_lc` or `pts_cc` with its `obj_seq` points.
//! Transformations name the object first:
//! `symm_po`, `refl_lo`, `transl_vo`, `rot_ao` and `rot_pno` (Dilation) with a typed `num_` number between. Points
//! a shape makes (`vx_pol`, `vx_subl`, `center_c`) have `stat` 64. Free texts: `text_` without `par`.

mod analytic;
mod attach;
mod automatic;
mod calculate;
mod conditions;
mod extent;
mod labels;
mod lengths;
mod numbers;
mod store;

use std::collections::{HashMap, HashSet};

use super::graphs::{Page, child_mut, pin, set_window};
use super::parse_number as number;
use crate::document::PaneRef;
use crate::xml::{self, Element, Node, Ns};
use crate::{AppKind, Error, invalid, structure, sym};
use analytic::{is_placed_sequence, is_text};
pub use attach::Side;
pub(crate) use attach::{apply, keep_attached};
pub(crate) use calculate::mend_results;
pub(crate) use conditions::follow_conditions;
pub use conditions::{CONDITION_COLOURS, Conditions, Met};
use extent::{NEW_END, NEW_START};
pub(crate) use extent::{has_old_lines, keep_lines, mend_lines};
use nspire_geo::{Conic, Def, Distance, Figure, Graph, Id, Map, Pt, Shape};
use nspire_math::format::{AngleMode, DisplayDigits};
pub use store::IN_USE;
pub(crate) use store::{is_behind, set_value, store_numbers};

/// A Geometry page's figure.
#[derive(Debug, Clone, PartialEq)]
pub struct Geometry {
	/// Page units per length unit (`geos`, on a page in graph units its window's): a length shows as page
	/// distance / `scale`.
	pub scale: f64,
	/// The length unit (`geou`), `cm`; `u` on a page in graph units.
	pub unit: String,
	/// The top left corner of the visible part of the page (`vpx`, `vpy`; page units, y up).
	pub view: Option<[f64; 2]>,
	/// Whether the scale bar shows (`ToolScale/vis`).
	pub scale_bar: bool,
	/// The page is pinned (`bkgp`): a drag does not move it.
	pub pinned: bool,
	/// View ▸ Show Analytic Window is on (`mode` 0, TI's Plane Geometry view with the analytic window).
	pub analytic: bool,
	/// The construction in file order, the analytic window's objects included.
	pub objects: Vec<FigObject>,
	/// Settings ▸ Display Digits of measurements: Float n or Fix n (Float 4 unless the document says).
	pub digits: DisplayDigits,
	/// Settings ▸ Geometry Angle: 1 radian, 2 degree (unless the document says), 3 gradian.
	pub angle: u8,
	/// View ▸ Graphing shows the page (`mode` 1): lengths and new points are in graph units.
	pub graphing: bool,
	/// Where the analytic window lies on the page.
	frame: Page,
	/// The functions' graphs by object id.
	graphs: HashMap<u32, Graph>,
	/// What Calculate reads of the problem.
	known: calculate::Known,
}

impl Default for Geometry {
	/// An empty page in cm.
	fn default() -> Self {
		Geometry {
			scale: 1.0,
			unit: "cm".into(),
			view: None,
			scale_bar: false,
			pinned: false,
			analytic: false,
			objects: Vec::new(),
			digits: FLOAT_4,
			angle: 2,
			graphing: false,
			frame: Page::new(None, None),
			graphs: HashMap::new(),
			known: calculate::Known::default(),
		}
	}
}

/// The document's settings a figure follows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Settings {
	/// Graphs & Geometry Settings ▸ Display Digits.
	digits: DisplayDigits,
	/// Graphs & Geometry Settings ▸ Geometry Angle: 1 radian, 2 degree, 3 gradian.
	angle: u8,
	/// Graphs & Geometry Settings ▸ Graphing Angle, for functions' graphs and the angles measured on a Graphs page.
	mode: AngleMode,
	/// Document Settings ▸ Angle, for the exact values of variables.
	stored: AngleMode,
	/// Graphs & Geometry Settings ▸ Automatically label points.
	name: bool,
	/// Graphs & Geometry Settings ▸ Constrain geometric triangle angles to integers.
	whole: bool,
}

const FLOAT_4: DisplayDigits = DisplayDigits::FloatN(4);

/// The document's Graphs & Geometry Settings that measurements follow: Display Digits (Float n is `gg_ddig` n + 1,
/// run 8, and Fix n is n + 14, run 22; Auto, 0, takes the document's) and Geometry Angle (`gg_geomang` 1 radian,
/// 2 degree, 3 gradian; Auto, 0, takes the document's Angle). `ddig` and `geomang` stand in for the stored values.
pub fn measurement_settings(doc: &crate::Document, ddig: Option<u8>, geomang: Option<u8>) -> (DisplayDigits, u8) {
	let n = |k: &str| doc.setting(k).and_then(|v| v.trim().parse::<u8>().ok());
	let digits = match ddig.or_else(|| n("gg_ddig")) {
		Some(0) => n("ddig"),
		d => d,
	};
	let digits = match digits {
		Some(1) => DisplayDigits::FloatN(12),
		Some(d @ 2..=13) => DisplayDigits::FloatN(d - 1),
		Some(d @ 14..=26) => DisplayDigits::Fix(d - 14),
		_ => FLOAT_4,
	};
	let unit = |a: Option<u8>| a.filter(|a| (1..=3).contains(a));
	let angle = unit(geomang.or_else(|| n("gg_geomang"))).or_else(|| unit(n("angf")));
	(digits, angle.unwrap_or(2))
}

/// [`measurement_settings`] as the document has them, and the document's angle.
pub(crate) fn settings(doc: &crate::Document) -> Settings {
	let (digits, angle) = measurement_settings(doc, None, None);
	let on = |k: &str| doc.setting(k).is_some_and(|v| v.trim() == "1");
	Settings {
		digits,
		angle,
		mode: super::graphs::graph_settings(doc).angle,
		stored: doc.display_settings().angle,
		name: on("gg_autolabeling"),
		whole: on("gg_integerangles"),
	}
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
	/// A label's or text's characters (`chrs` after its six format numbers), without the line break; an
	/// expression's (`expr`).
	pub text: Option<String>,
	/// Stored colour: `alco` (lines), `acol` (points, numbers) or `atco` (labels, texts).
	pub colour: Option<u32>,
	/// Stored fill colour (`afco`).
	pub fill: Option<u32>,
	/// Drawn: `asho` is not 0, and its conditions let it show.
	pub shown: bool,
	/// Actions ▸ Set Conditions.
	pub conditions: Conditions,
	/// The expressions typed for a point's x and y (`xx`, `xy`), in TI's linear form; one not typed is empty.
	pub typed: Option<[String; 2]>,
	/// A text that stays where it was put (`atta` 0), as two points' distance does (run 7).
	pub detached: bool,
	/// Style of a point (`adst`), 0 to 12: circle, empty circle, square…
	pub dot: u8,
	/// Line weight (`apth`): 0 thin, 1 medium, 2 thick.
	pub weight: u8,
	/// Line style (`apst`): 0 continuous, 1 dotted, 2 dashed.
	pub style: u8,
	/// A measurement's value (`num`).
	pub value: Option<f64>,
	/// A number's digits (`apre`, 0 to 12), significant ones or decimals as [`Geometry::digits`] is.
	pub precision: Option<u8>,
	/// A number's digits are its own (`cpr`): the settings leave them.
	pub own_digits: bool,
	/// Pinned (`pin`): a drag does not move it.
	pub pinned: bool,
	/// How far a line or ray shows before and after its first point, in page units (`sm1`, `sm2`).
	pub extent: Option<[f64; 2]>,
	/// The extent grows with the points on the line (`smrt`).
	pub grows: bool,
	/// A number and its variable `name` follow each other (8192 in `stat`).
	pub linked: bool,
	/// The text that this one hangs on (Attach), and at which side of it.
	pub hung: Option<(u32, Side)>,
	/// A text's width and height as stored (`w`, `h`).
	pub size: [f64; 2],
}

impl FigObject {
	/// A constructor parameter as a number.
	pub fn param(&self, name: &str) -> Option<f64> {
		self.params.iter().find(|(k, _)| k == name).and_then(|(_, v)| number(v))
	}

	/// Whether an expression holds a point's x, and its y.
	pub fn held(&self) -> [bool; 2] {
		self.typed
			.as_ref()
			.map_or([false; 2], |t| [!t[0].is_empty(), !t[1].is_empty()])
	}
}

/// The points a drag moves and Redefine takes: free ones, and points on an object.
pub const POINTS: [&str; 10] = [
	"point_",
	"pton_axes",
	"pton_l",
	"pton_c",
	"pton_pol",
	"pton_arc",
	"pton_gco",
	"pton_g",
	"pton_a",
	numbers::BY_NUMBERS,
];

/// The objects every Graphs & Geometry page holds for its analytic window.
pub const ANALYTIC: [&str; 6] = ["axes_system", "axis", "grid", "axes_3d", "camera3d", "ztrace3d"];

impl Geometry {
	/// A coordinate as the page shows it.
	pub fn coordinate(v: f64) -> String {
		float(v, FLOAT_4)
	}

	/// The digits number `o` shows: under Fix n all have n decimals, as TI writes them when it opens the file (run
	/// 22); under Float n each has its own.
	fn digits_of(&self, o: &FigObject) -> DisplayDigits {
		match self.digits {
			DisplayDigits::Fix(_) => self.digits,
			_ => DisplayDigits::FloatN(o.precision.unwrap_or(4)),
		}
	}

	/// Whether `shown` is what `text` writes with the digits of number `o`; a file can hold them as significant digits
	/// or as decimals.
	fn is_live(o: &FigObject, shown: Option<&&str>, text: impl Fn(f64, DisplayDigits) -> String) -> bool {
		Self::shows(o, o.value, shown, text)
	}

	/// [`Geometry::is_live`] for `value` in place of the one that the file has.
	fn shows(
		o: &FigObject,
		value: Option<f64>,
		shown: Option<&&str>,
		text: impl Fn(f64, DisplayDigits) -> String,
	) -> bool {
		let own = o.precision.unwrap_or(4);
		value.zip(shown).is_some_and(|(v, shown)| {
			[DisplayDigits::FloatN(own), DisplayDigits::Fix(own)]
				.into_iter()
				.any(|d| text(v, d) == **shown)
		})
	}

	/// The figure of a Graphs & Geometry pane, whichever view it shows.
	pub fn of(pane: &PaneRef) -> Result<Geometry, Error> {
		Self::with_values(pane, &[])
	}

	/// [`Geometry::of`] with `values` in place of what the document has for these variables: sliders that move.
	pub fn with_values(pane: &PaneRef, values: &[sym::Variable]) -> Result<Geometry, Error> {
		let w = pane.element();
		if pane.kind() != AppKind::Graphs {
			return Err(structure("not a Graphs & Geometry pane"));
		}
		let doc = pane.document();
		let mut vars = doc.problem(pane.id().problem)?.variables();
		for v in values {
			vars.retain(|old| !sym::same_name(&old.name, &v.name));
			vars.push(v.clone());
		}
		Ok(load(w, &AppKind::Graphs.ns(w)?, &vars, settings(doc)))
	}
}

/// The figure with what it takes from the document: its settings and the problem's variables `vars`.
fn load(w: &Element, ns: &Ns, vars: &[sym::Variable], settings: Settings) -> Geometry {
	let mut page = read(w, ns);
	page.digits = settings.digits;
	page.angle = if page.graphing {
		match settings.mode {
			AngleMode::Radian => 1,
			AngleMode::Degree => 2,
			AngleMode::Gradian => 3,
		}
	} else {
		settings.angle
	};
	let objs = ns.child(w, "fig").and_then(|f| ns.child(f, "objs"));
	page.graphs = analytic::graphs(objs, ns, page.frame, vars, settings.mode, settings.stored);
	page.follow_variables(vars);
	// Nothing else reads them.
	let reads = |o: &FigObject| o.constructor == "calc" || analytic::is_free_text(o);
	if page.objects.iter().any(reads) {
		page.known = calculate::Known::new(vars);
	}
	page
}

pub(crate) fn read(w: &Element, ns: &Ns) -> Geometry {
	let fig = ns.child(w, "fig");
	let f = |k: &str| fig.and_then(|f| ns.text(f, k)).and_then(|t| number(&t));
	let mut objects: Vec<FigObject> = fig
		.and_then(|f| ns.child(f, "objs"))
		.map(|o| o.elements().map(|e| object(e, ns)).collect())
		.unwrap_or_default();
	numbers::read(&mut objects);
	let objs = fig.and_then(|f| ns.child(f, "objs"));
	for l in objs.map(|o| attach::links(o, ns)).unwrap_or_default() {
		if let Some(o) = objects.iter_mut().find(|o| o.id == l.text) {
			o.hung = Some((l.on, l.side));
		}
	}
	let scale_bar = fig
		.and_then(|f| ns.child(f, "tool"))
		.and_then(|t| ns.child(t, "ToolScale"))
		.and_then(|t| ns.text(t, "vis"))
		.is_some_and(|v| v.trim() == "1");
	let mode = fig.and_then(|f| super::graphs::mode(f, ns)).and_then(|m| number(&m));
	let graphing = mode == Some(1.0);
	let frame = Page::of(fig.and_then(|f| ns.child(f, "objs")), ns);
	let mut page = Geometry {
		scale: if graphing {
			frame.s[2] / (frame.win.xmax - frame.win.xmin)
		} else {
			f("geos").filter(|s| *s > 0.0).unwrap_or(1.0)
		},
		unit: if graphing {
			"u".into()
		} else {
			fig.and_then(|f| ns.text(f, "geou")).unwrap_or_else(|| "cm".into())
		},
		view: f("vpx").zip(f("vpy")).map(|(x, y)| [x, y]),
		scale_bar,
		pinned: fig.is_some_and(|f| pin::page_pinned(f, ns, pin::PLANE)),
		analytic: mode == Some(0.0),
		objects,
		digits: FLOAT_4,
		angle: 2,
		graphing,
		frame,
		graphs: HashMap::new(),
		known: calculate::Known::default(),
	};
	page.read_lengths();
	page
}

fn object(e: &Element, ns: &Ns) -> FigObject {
	// One pass over the children: a figure of many crossings is read on each edit.
	let mut fields: Vec<(&str, &Element)> = Vec::with_capacity(e.children.len());
	fields.extend(e.elements().filter_map(|c| Some((ns.local(c)?, c))));
	let text = |k: &str| fields.iter().find(|(name, _)| *name == k).map(|(_, c)| c.text());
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
		text: text("chrs").map(|c| characters(&c)).or_else(|| text("expr")),
		colour: colour("alco").or_else(|| colour("acol")).or_else(|| colour("atco")),
		fill: colour("afco"),
		shown: text("asho").is_none_or(|s| s.trim() != "0"),
		conditions: Conditions::of(text),
		typed: text("xx")
			.zip(text("xy"))
			.filter(|(x, y)| !(x.is_empty() && y.is_empty()))
			.map(|(x, y)| [x, y]),
		detached: text("atta").is_some_and(|s| s.trim() == "0"),
		dot: text("adst").and_then(|t| t.trim().parse().ok()).unwrap_or(0),
		weight: text("apth").and_then(|t| t.trim().parse().ok()).unwrap_or(0),
		style: text("apst").and_then(|t| t.trim().parse().ok()).unwrap_or(0),
		value: num("num"),
		precision: text("apre")
			.and_then(|t| t.trim().parse().ok())
			.filter(|d| (0..=12).contains(d)),
		own_digits: num("cpr") == Some(1.0),
		pinned: num("pin").is_some_and(|p| p != 0.0),
		extent: num("sm1")
			.zip(num("sm2"))
			.filter(|_| ns.is(e, "line") || ns.is(e, "ray"))
			.map(|(from, to)| [from, to]),
		grows: num("smrt").is_some_and(|s| s != 0.0),
		linked: is_linked(text("stat")),
		hung: None,
		size: [num("w").unwrap_or(0.0), num("h").unwrap_or(0.0)],
	}
}

/// Whether an object of the page is one that `f` looks for, without reading them all; a page may have no figure.
fn any_object(w: &Element, ns: &Ns, f: impl FnMut(&Element) -> bool) -> bool {
	super::graphs::objs(w, ns).is_some_and(|o| o.elements().any(f))
}

/// Whether `stat` says that a number is linked to a variable.
fn is_linked(stat: Option<String>) -> bool {
	stat.and_then(|t| number(&t)).is_some_and(|s| s as u32 & 8192 != 0)
}

/// The characters of a text (`chrs`): runs of six format numbers and their characters, one run a line; a line
/// without the numbers continues its run.
pub(super) fn characters(chrs: &str) -> String {
	let mut out = String::new();
	for (i, line) in chrs.strip_suffix('\n').unwrap_or(chrs).split('\n').enumerate() {
		let run: Vec<&str> = line.splitn(7, ' ').collect();
		match run[..] {
			[.., text] if run.len() == 7 && run[..6].iter().all(|f| f.parse::<u32>().is_ok()) => out += text,
			_ if i == 0 => {}
			_ => {
				out.push('\n');
				out += line;
			}
		}
	}
	out
}

impl Geometry {
	/// The characters of free text `id` (Actions ▸ Text, on no object).
	fn free_text(&self, id: u32) -> Option<&str> {
		self.objects
			.iter()
			.find(|o| o.id == id && analytic::is_free_text(o))?
			.text
			.as_deref()
	}

	/// Whether Attributes gives number `id` digits of its own: a measurement or a result, unless Fix n rules them all.
	pub fn takes_digits(&self, id: u32) -> bool {
		!matches!(self.digits, DisplayDigits::Fix(_))
			&& self.objects.iter().any(|o| {
				o.id == id
					&& o.class == "number"
					&& (o.constructor == "calc" || Measurement::of_ctor(&o.constructor).is_some())
			})
	}

	/// Actions ▸ Calculate: the variables of free text `id` read as an expression, in the order Calculate asks for
	/// their values; none when it is no expression.
	pub fn variables(&self, id: u32) -> Option<Vec<String>> {
		let expr = self.known.read(self.free_text(id)?)?;
		Some(expr.asked().map(str::to_owned).collect())
	}

	/// What Measurement transfer builds: the point `v` along object `on`, or at coordinate `v` of an axis. A length
	/// moves its point with the objects that `number` measures; another number stays at its value.
	fn transfer(
		&self,
		on: &FigObject,
		id: Id,
		from: Option<Id>,
		v: f64,
		number: Option<&FigObject>,
		fig_id: impl Fn(u32) -> Option<Id>,
	) -> Option<Def> {
		let origin = self.to_page([0.0, 0.0]);
		let unit = match on.constructor.as_str() {
			"xaxis" => self.to_page([1.0, 0.0])[0] - origin[0],
			"yaxis" => self.to_page([0.0, 1.0])[1] - origin[1],
			_ => self.scale,
		};
		let length = number.filter(|n| Measurement::of_ctor(&n.constructor) == Some(Measurement::Length));
		let by = match length {
			Some(n) => Distance::Length(
				n.parents.iter().map(|&t| fig_id(t)).collect::<Option<_>>()?,
				unit / self.scale,
			),
			None => Distance::Fixed(v * unit),
		};
		Some(Def::Transfer { on: id, from, by })
	}

	/// The figure as `nspire-geo` builds it, and the TI id of each of its objects by figure id. A point whose
	/// constructor this crate does not know stays where TI stored it; other unknown objects are left out.
	pub fn figure(&self) -> (Figure, Vec<u32>) {
		let mut fig = Figure::new();
		let mut ti = Vec::new();
		let mut map: HashMap<u32, Id> = HashMap::new();
		let by_id: HashMap<u32, &FigObject> = self.objects.iter().map(|o| (o.id, o)).collect();
		let (slots, found) = (self.slots(), self.found_points());
		let point = |at: [f64; 2]| {
			let [x, y] = self.to_page(at);
			(x.is_finite() && y.is_finite()).then_some(Def::Point(Pt::new(x, y)))
		};
		let origin = self.to_page([0.0, 0.0]);
		// Nothing of a hidden analytic window is there to click or to meet.
		let hidden = if self.graphing || self.analytic {
			HashSet::new()
		} else {
			self.of_graphs()
		};
		for o in &self.objects {
			if hidden.contains(&o.id) {
				continue;
			}
			let p = |i: usize| o.parents.get(i).and_then(|t| map.get(t)).copied();
			let pp = || Some((p(0)?, p(1)?));
			let on = || o.parents.first().and_then(|t| by_id.get(t));
			let def = match o.constructor.as_str() {
				"axes" => point([0.0, 0.0]),
				"xaxis" | "yaxis" => p(0).map(|point| Def::LineDir {
					point,
					dir: if o.constructor == "xaxis" {
						Pt::new(1.0, 0.0)
					} else {
						Pt::new(0.0, 1.0)
					},
				}),
				_ if o.class == "graph" => self.graphs.get(&o.id).cloned().map(Def::Graph),
				"pton_axes" | numbers::BY_NUMBERS => o.param("x").zip(o.param("y")).and_then(|(x, y)| point([x, y])),
				"pton_gseq_it" => o.param("xit").zip(o.param("yit")).and_then(|(x, y)| point([x, y])),
				"pgrng" | "pggrng" => found.get(&o.id).and_then(|at| point(*at)),
				"pton_g" => p(0).zip(o.param("t")).map(|(on, t)| Def::PointOn {
					on,
					t: self.to_page([t, 0.0])[0],
				}),
				"pton_a" => p(0).zip(o.param("t")).map(|(on_axis, t)| Def::PointOn {
					on: on_axis,
					t: if on().is_some_and(|a| a.constructor == "yaxis") {
						self.to_page([0.0, t])[1] - origin[1]
					} else {
						self.to_page([t, 0.0])[0] - origin[0]
					},
				}),
				"pton_l" => p(0).zip(o.param("t")).map(|(at, t)| Def::PointOn {
					on: at,
					t: t * on().map_or(1.0, |l| self.line_unit(l)),
				}),
				"point_" => {
					o.at.filter(|a| a.iter().all(|v| v.is_finite()))
						.map(|[x, y]| Def::Point(Pt::new(x, y)))
				}
				"pton_c" | "pton_pol" | "pton_arc" => p(0).zip(o.param("t")).map(|(on, t)| Def::PointOn { on, t }),
				"pton_gco" => p(0)
					.zip(o.param("t"))
					.map(|(on, t)| Def::PointOn { on, t: conic_angle(t) }),
				"side_pol" => p(0)
					.zip(o.param("i").filter(|i| (0.0..1000.0).contains(i)))
					.map(|(of, i)| Def::Side { of, index: i as usize }),
				// A tangent hangs on its point; the circle is that point's parent.
				"tgline_p" => p(0).and_then(|at| {
					let point = by_id.get(o.parents.first()?)?;
					Some(Def::Tangent {
						to: *map.get(point.parents.first()?)?,
						at,
					})
				}),
				"rect_pp" => pp().zip(o.param("d")).map(|((a, b), height)| Def::RectSide {
					a,
					b,
					height: height * self.reach(),
				}),
				"pol_pts" => o
					.parents
					.iter()
					.map(|t| map.get(t).copied())
					.collect::<Option<Vec<_>>>()
					.map(Def::Polygon),
				// `r`, a star's step, is missing in no file seen; 1 then.
				"pol_reg" => pp()
					.zip(o.param("s").filter(|s| (3.0..=1000.0).contains(s)))
					.zip(Some(o.param("r").unwrap_or(1.0)).filter(|r| (1.0..1000.0).contains(r)))
					.map(|(((centre, vertex), s), r)| Def::RegularPolygon {
						centre,
						vertex,
						sides: s as u32,
						step: r as u32,
					}),
				"point_ll" => pp().map(|(a, b)| Def::Intersection { a, b, index: 0 }),
				"locus_pt" | "locus_o" => pp().map(|(driver, traced)| Def::Locus { driver, traced }),
				// A crossing hangs on its sequence; the sequence names the two objects.
				"obj_seq" => on()
					.filter(|s| {
						matches!(s.constructor.as_str(), "pts_lc" | "pts_cc") || is_placed_sequence(&s.constructor)
					})
					.and_then(|s| {
						let q = |i: usize| s.parents.get(i).and_then(|t| map.get(t)).copied();
						Some(Def::Intersection {
							a: q(0)?,
							b: q(1)?,
							index: match slots.get(&o.id) {
								Some(i) => *i,
								None => o.param("i").filter(|i| *i == 0.0 || *i == 1.0)? as usize,
							},
						})
					}),
				// Images: the object first, then a centre, a line or a vector; a rotation or dilation names its
				// number between them.
				"symm_po" | "refl_lo" | "transl_vo" => pp().map(|(of, x)| Def::Image {
					of,
					by: match o.constructor.as_str() {
						"symm_po" => Map::HalfTurn(x),
						"refl_lo" => Map::Mirror(x),
						_ => Map::Shift(x),
					},
				}),
				"rot_ao" | "rot_pno" => p(0)
					.zip(p(2))
					// A measured angle is in the page's unit, and TI reads any other number so.
					.zip(o.parents.get(1).and_then(|n| by_id.get(n)?.value))
					.map(|((of, centre), v)| {
						let kind = if o.constructor == "rot_ao" {
							Transform::Rotation
						} else {
							Transform::Dilation
						};
						Def::Image {
							of,
							by: kind.map(centre, v, self.angle),
						}
					}),
				"center_c" => p(0).map(|of| Def::Vertex { of, index: 0 }),
				"vx_pol" | "vx_subl" => p(0)
					.zip(o.param("i").filter(|i| (0.0..1000.0).contains(i)))
					.map(|(of, i)| Def::Vertex { of, index: i as usize }),
				"circle_p" => p(0).zip(o.param("r")).map(|(centre, radius)| Def::CircleRadius {
					centre,
					radius: radius * self.reach(),
				}),
				"line_p" | "ray_p" => p(0).zip(o.param("ux").zip(o.param("uy"))).map(|(point, (x, y))| {
					let dir = Pt::new(x, y);
					if o.constructor == "line_p" {
						Def::LineDir { point, dir }
					} else {
						Def::RayDir { point, dir }
					}
				}),
				"seg_pp" => pp().map(|(a, b)| Def::Segment(a, b)),
				"meastr_r" | "meastr_v" | "meastr_a" | "meastr_c" | "meastr_pol" => (|| {
					let n = by_id.get(o.parents.last()?)?;
					let starts = matches!(o.constructor.as_str(), "meastr_c" | "meastr_pol");
					let from = if starts { Some(p(1)?) } else { None };
					self.transfer(on()?, p(0)?, from, n.value?, Some(n), |t| map.get(&t).copied())
				})(),
				// An angle's mark hangs on its number; the figure builds it on the number's three points.
				"arcofa" | "dirangle_ca" => o.parents.first().and_then(|n| by_id.get(n)).and_then(|n| {
					let q = |i: usize| n.parents.get(i).and_then(|t| map.get(t)).copied();
					match (o.constructor.as_str(), n.constructor.as_str()) {
						("arcofa", "angle_ppp") => Some(Def::AngleMark(q(0)?, q(1)?, q(2)?)),
						("dirangle_ca", "dirangle_ppp") => Some(Def::DirAngleMark(q(0)?, q(1)?, q(2)?)),
						_ => None,
					}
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
pub enum Measurement {
	/// The length of a segment, the distance between two points, the circumference of a circle or the perimeter of
	/// a triangle or polygon.
	Length,
	/// The area of a circle, triangle or polygon.
	Area,
	/// The slope of a line, segment, ray or vector.
	Slope,
	/// The angle at the second of three points, in degrees.
	Angle,
	/// The angle at the second of three points from the first arm counter-clockwise to the second, 0° to 360°.
	DirAngle,
}

impl Measurement {
	/// TI's name of the tool, for the undo label.
	pub fn title(self) -> &'static str {
		match self {
			Measurement::Length => "Length",
			Measurement::Area => "Area",
			Measurement::Slope => "Slope",
			Measurement::Angle => "Angle",
			Measurement::DirAngle => "Directed Angle",
		}
	}

	/// What it takes, click by click; Length of a point takes a second point. Length, Area and Slope then take one
	/// more click: where the result goes.
	pub fn takes(self) -> &'static [Takes] {
		match self {
			Measurement::Length => &[Takes::Length],
			Measurement::Area => &[Takes::Closed],
			Measurement::Slope => &[Takes::Straight],
			Measurement::Angle | Measurement::DirAngle => &[Takes::Point, Takes::Point, Takes::Point],
		}
	}

	/// Whether a click places the result (TI puts an angle's text by its mark).
	pub fn placed(self) -> bool {
		!matches!(self, Measurement::Angle | Measurement::DirAngle)
	}

	/// TI's constructor for a measurement of objects of these classes, if the tool measures them.
	fn ctor(self, classes: &[&str]) -> Option<&'static str> {
		Some(match (self, classes) {
			(Measurement::Length, ["segment"]) => "length_s",
			(Measurement::Length, ["point", "point"]) => "length_pp",
			(Measurement::Length, ["circle"]) => "perim_c",
			(Measurement::Length, ["triangle" | "polygon"]) => "perim_pol",
			(Measurement::Length, ["geoellipse"]) => "length_e",
			(Measurement::Length, ["geogenericconic"]) => "length_c5p",
			(Measurement::Area, ["circle"]) => "area_c",
			(Measurement::Area, ["geoellipse"]) => "area_e",
			(Measurement::Area, ["geogenericconic"]) => "area_c5p",
			(Measurement::Area, ["triangle" | "polygon"]) => "area_pol",
			(Measurement::Slope, ["line" | "segment" | "ray" | "vector"]) => "slope_l",
			(Measurement::Angle, ["point", "point", "point"]) => "angle_ppp",
			(Measurement::DirAngle, ["point", "point", "point"]) => "dirangle_ppp",
			_ => return None,
		})
	}

	/// The tool that made a number of TI's constructor `ctor`.
	fn of_ctor(ctor: &str) -> Option<Measurement> {
		Some(match ctor {
			"length_s" | "length_pp" | "perim_c" | "perim_pol" | "length_e" | "length_c5p" => Measurement::Length,
			"area_c" | "area_pol" | "area_e" | "area_c5p" => Measurement::Area,
			"slope_l" => Measurement::Slope,
			"angle_ppp" => Measurement::Angle,
			"dirangle_ppp" => Measurement::DirAngle,
			_ => return None,
		})
	}

	/// The value from the parents' shapes, in the page's unit (`scale` page units each); `ellipse` when the polygon
	/// is an ellipse's corners.
	fn value(self, s: &[&Shape], scale: f64, ellipse: bool) -> Option<f64> {
		let v = match (self, s) {
			// The corners alone hold a little less. A parabola or a hyperbola through five points has neither.
			(Measurement::Area | Measurement::Length, [s]) if ellipse => {
				let Shape::Polygon(v) = s else { return None };
				let (centre, u, v) = nspire_geo::ellipse_axes(v)?;
				let e = Conic::Ellipse { centre, u, v };
				if self == Measurement::Length {
					e.length()? / scale
				} else {
					e.area()? / (scale * scale)
				}
			}
			(
				Measurement::Length,
				[Shape::Segment(..) | Shape::Circle { .. } | Shape::Polygon(_)] | [Shape::Point(_), Shape::Point(_)],
			) => nspire_geo::length(s)? / scale,
			(Measurement::Area, [Shape::Circle { radius, .. }]) => {
				std::f64::consts::PI * radius * radius / (scale * scale)
			}
			(Measurement::Area, [p @ Shape::Polygon(_)]) => {
				p.edges().iter().map(|(a, b)| a.cross(*b)).sum::<f64>().abs() / (2.0 * scale * scale)
			}
			(Measurement::Slope, [l]) => {
				let (a, b, ..) = l.linear()?;
				(b.y - a.y) / (b.x - a.x)
			}
			(Measurement::Angle, [Shape::Point(a), Shape::Point(v), Shape::Point(c)]) => {
				let (u, w) = ((*a - *v).unit()?, (*c - *v).unit()?);
				u.cross(w).abs().atan2(u.dot(w)).to_degrees()
			}
			(Measurement::DirAngle, [Shape::Point(a), Shape::Point(v), Shape::Point(c)]) => {
				let (u, w) = ((*a - *v).unit()?, (*c - *v).unit()?);
				u.cross(w).atan2(u.dot(w)).to_degrees().rem_euclid(360.0)
			}
			_ => return None,
		};
		v.is_finite().then_some(v)
	}

	/// The text TI shows: the value with `digits` and the unit; an angle in Geometry Angle `angle`'s unit (run 8:
	/// `50 grad`).
	fn text(self, v: f64, unit: &str, digits: DisplayDigits, angle: u8) -> String {
		let s = float(v, digits);
		match (self, angle) {
			(Measurement::Length, _) => format!("{s} {unit}"),
			(Measurement::Area, _) => format!("{s} {unit}\u{b2}"),
			(Measurement::Slope, _) => s,
			(Measurement::Angle | Measurement::DirAngle, 1) => format!("{s} rad"),
			(Measurement::Angle | Measurement::DirAngle, 3) => format!("{s} grad"),
			(Measurement::Angle | Measurement::DirAngle, _) => format!("{s}\u{b0}"),
		}
	}

	/// A value from [`Measurement::value`] in Geometry Angle `angle`'s unit: TI stores an angle as it shows it.
	fn in_unit(self, v: f64, angle: u8) -> f64 {
		match (self, angle) {
			(Measurement::Angle | Measurement::DirAngle, 1) => v.to_radians(),
			(Measurement::Angle | Measurement::DirAngle, 3) => v * 400.0 / 360.0,
			_ => v,
		}
	}

	/// The point a text's `t` names: on the measured object (on a polygon the side's index plus the fraction along
	/// it; for two points along from the first to the second; on an ellipse `−tan(E/2)` of the angle `E` that puts
	/// the point at `centre + u·cos E + v·sin E`, as run 10's `t` fits), or on an angle's mark.
	fn anchor(self, s: &[&Shape], t: f64, ellipse: bool) -> Option<Pt> {
		match (self, s) {
			(_, [Shape::Polygon(v)]) if ellipse => {
				let (c, u, w) = nspire_geo::ellipse_axes(v)?;
				let e = -2.0 * t.atan();
				Some(c + u * e.cos() + w * e.sin())
			}
			(Measurement::Angle, [Shape::Point(a), Shape::Point(v), Shape::Point(c)]) => {
				nspire_geo::angle_mark(*a, *v, *c)?.at(t)
			}
			(Measurement::DirAngle, [Shape::Point(a), Shape::Point(v), Shape::Point(c)]) => {
				let on = nspire_geo::dir_angle_mark(*a, *v, *c)?.at(t)?;
				Some(*v + (on - *v) * (nspire_geo::ANGLE_MARK / nspire_geo::DIR_ANGLE_MARK))
			}
			(_, [Shape::Point(a), Shape::Point(b)]) => Shape::Segment(*a, *b).at(t),
			(_, [p @ Shape::Polygon(_)]) => {
				let edges = p.edges();
				let side = t.floor();
				let (a, b) = edges.get((side.rem_euclid(edges.len().max(1) as f64)) as usize)?;
				Shape::Segment(*a, *b).at(t - side)
			}
			(_, [s]) => s.at(t),
			_ => None,
		}
	}

	/// Where on the measured object a text placed at `q` is anchored: `t` and the point there.
	fn place(self, s: &[&Shape], q: Pt, ellipse: bool) -> Option<(f64, Pt)> {
		match s {
			[shape @ Shape::Polygon(v)] if ellipse => {
				let (c, u, w) = nspire_geo::ellipse_axes(v)?;
				// The nearest point of the corners, back to its angle on the curve.
				let d = shape.project(q)?.1 - c;
				let det = u.cross(w);
				let mut e = (u.cross(d) / det).atan2(d.cross(w) / det);
				// Then Newton steps to the nearest point of the curve itself, as TI's `dx dy` is across it (run 10).
				for _ in 0..8 {
					let (sin, cos) = e.sin_cos();
					let (off, d1, d2) = (c + u * cos + w * sin - q, w * cos - u * sin, (u * cos + w * sin) * -1.0);
					let slope = d1.dot(d1) + off.dot(d2);
					if slope.is_nan() || slope.abs() <= 1e-12 {
						break;
					}
					e -= off.dot(d1) / slope;
				}
				let t = -(e / 2.0).tan();
				Some((t, self.anchor(s, t, true)?))
			}
			// Run 4 (`t` 1, the click past B) and run 7 (`t` 0.59): the click's place along A to B.
			[Shape::Point(a), Shape::Point(b)] => Shape::Segment(*a, *b).project(q),
			[p @ Shape::Polygon(_)] => p
				.edges()
				.iter()
				.enumerate()
				.filter_map(|(i, (a, b))| {
					let (f, at) = Shape::Segment(*a, *b).project(q)?;
					Some((i as f64 + f, at))
				})
				.min_by(|x, y| x.1.dist(q).total_cmp(&y.1.dist(q))),
			[s] => s.project(q),
			_ => None,
		}
	}
}

/// Whether constructor `ctor` measures an ellipse, one through five points too.
fn of_ellipse(ctor: &str) -> bool {
	matches!(ctor, "area_e" | "length_e" | "area_c5p" | "length_c5p")
}

/// The number of digits as a number object holds it (`apre`).
fn stored_digits(digits: DisplayDigits) -> u8 {
	match digits {
		DisplayDigits::Float => 12,
		DisplayDigits::FloatN(d) | DisplayDigits::Fix(d) => d,
	}
}

/// A value as TI shows a measurement: Float n without the zeros at its end, Fix n with them (run 22), TI's minus sign.
fn float(v: f64, digits: DisplayDigits) -> String {
	let mag = if v == 0.0 { 0 } else { v.abs().log10().floor() as i32 };
	let n = i32::from(stored_digits(digits).min(12));
	let fixed = matches!(digits, DisplayDigits::Fix(_));
	let decimals = if fixed { n } else { (n.max(1) - 1 - mag).max(0) };
	let raw = format!("{v:.*}", decimals as usize);
	if fixed && v.is_sign_negative() && raw.bytes().all(|b| matches!(b, b'-' | b'0' | b'.')) {
		return raw[1..].to_owned();
	}
	let trimmed = if raw.contains('.') && !fixed {
		raw.trim_end_matches('0').trim_end_matches('.')
	} else {
		raw.as_str()
	};
	if trimmed == "-0" {
		"0".to_owned()
	} else {
		trimmed.replace('-', "\u{2212}")
	}
}

/// Where Calculate's variables get their values: each name in the order the evaluation asks for it, and the value
/// given for it (1 for a name without one, so that one pass meets every name).
struct Vars<'v> {
	names: std::cell::RefCell<Vec<String>>,
	values: &'v [f64],
}

impl nspire_math::eval::Environment for Vars<'_> {
	fn variable(&self, name: &str) -> Option<nspire_math::eval::Value> {
		let mut names = self.names.borrow_mut();
		let i = match names.iter().position(|n| n.eq_ignore_ascii_case(name)) {
			Some(i) => i,
			None => {
				names.push(name.to_owned());
				names.len() - 1
			}
		};
		let v = self.values.get(i).copied().unwrap_or(1.0);
		Some(nspire_math::eval::Value::Number(nspire_math::eval::Num::Approx(v)))
	}
}

/// The text `expr`: its variables in the order they stand in, and its value with `values` given to them in that order
/// (none when it is not one real number).
fn calculate(expr: &str, values: &[f64]) -> Option<(Vec<String>, Option<f64>)> {
	let node = formula(expr, false)?;
	let env = Vars {
		names: std::cell::RefCell::new(Vec::new()),
		values,
	};
	let value = match approximate(&node, &env) {
		Some(nspire_math::eval::Value::Number(n)) => Some(n.to_f64()).filter(|v| v.is_finite()),
		_ => None,
	};
	Some((env.names.into_inner(), value))
}

/// `expr` as an expression a page may evaluate, also a comparison with `logic`.
fn formula(expr: &str, logic: bool) -> Option<nspire_math::MathNode> {
	formula_node(expr).filter(|node| scalar(node, logic))
}

/// `expr` as it is written. TI's expressions are short; a foreign one is not parsed past 1000 characters.
fn formula_node(expr: &str) -> Option<nspire_math::MathNode> {
	let short = (expr.len() <= 1000).then(|| expr.replace('\u{2212}', "-"))?;
	nspire_math::parse(&short).ok()
}

fn approximate(
	node: &nspire_math::MathNode,
	env: &dyn nspire_math::eval::Environment,
) -> Option<nspire_math::eval::Value> {
	let settings = nspire_math::format::DisplaySettings {
		calculation: nspire_math::format::CalculationMode::Approximate,
		..Default::default()
	};
	nspire_math::eval::evaluate(node, env, &settings).ok()
}

/// The functions that a page evaluates everywhere.
const CALLS: [&str; 17] = [
	"sin",
	"cos",
	"tan",
	"sin⁻¹",
	"cos⁻¹",
	"tan⁻¹",
	"sinh",
	"cosh",
	"tanh",
	"ln",
	"log",
	"exp",
	"abs",
	"sqrt",
	nspire_math::SQRT,
	"min",
	"max",
];

/// Whether a condition or a coordinate evaluates `n`: numbers, names, arithmetic and scalar functions, with `logic`
/// comparisons too. Lists, sequences, sums, stores and user functions are refused: a foreign file must not start an evaluation that
/// runs for minutes.
fn scalar(n: &nspire_math::MathNode, logic: bool) -> bool {
	use nspire_math::{BinaryOp, MathNode, PostfixOp};
	let mut stack = vec![n];
	while let Some(n) = stack.pop() {
		match n {
			MathNode::Number(_) | MathNode::Symbol(_) | MathNode::Constant(_) => {}
			MathNode::Prefix { arg, .. } => stack.push(arg),
			// No factorial: 2000! is exact and slow.
			MathNode::Postfix {
				op: PostfixOp::Percent | PostfixOp::Degree | PostfixOp::Radian | PostfixOp::Gradian,
				arg,
			} => stack.push(arg),
			MathNode::Binary { op, lhs, rhs }
				if matches!(
					op,
					BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Pow
				) || logic
					&& matches!(
						op,
						BinaryOp::Eq
							| BinaryOp::Ne
							| BinaryOp::Lt
							| BinaryOp::Le
							| BinaryOp::Gt
							| BinaryOp::Ge
							| BinaryOp::And
							| BinaryOp::Or
							| BinaryOp::Xor
					) =>
			{
				stack.push(lhs);
				stack.push(rhs);
			}
			MathNode::Call { name, args } if CALLS.iter().any(|c| c.eq_ignore_ascii_case(name)) => stack.extend(args),
			_ => return false,
		}
	}
	true
}

#[cfg(test)]
#[test]
fn calculate_finds_the_variables_in_order() {
	assert_eq!(calculate("a*2", &[9.66]), Some((vec!["a".to_owned()], Some(19.32))));
	let (names, v) = calculate("b-a/c", &[10.0, 4.0, 2.0]).expect("parses");
	assert_eq!(
		(names, v),
		(vec!["b".to_owned(), "a".to_owned(), "c".to_owned()], Some(8.0))
	);
	assert_eq!(calculate("3+", &[]), None);
	let v = calculate("sin(a)+√(b)^2", &[0.0, 3.0]).and_then(|r| r.1);
	assert!(v.is_some_and(|v| (v - 3.0).abs() < 1e-12), "{v:?}");
	// Nested sequences would run for hours; a store would change a variable.
	for refused in [
		"seq(seq(seq(1,i,1,2500),j,1,2500),k,1,2500)",
		"5→a",
		"2000!",
		"{1,2}",
		"f(a)",
		"\"x\"",
	] {
		assert_eq!(calculate(refused, &[]), None, "{refused}");
	}
	assert_eq!(float(19.320754716981, FLOAT_4), "19.32");
	// The work limit lets a page evaluate WORK / 1000 results: each of the longest must stay quick.
	let long = format!("{}a", "sin(a)^2.5+".repeat(90));
	let start = nspire_test::CpuInstant::now();
	for _ in 0..WORK / 2000 {
		assert!(calculate(&long, &[1.0]).is_some_and(|r| r.1.is_some()));
	}
	// About a second; four times as long with the slower allocator of musl, and more on a busy machine.
	assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

/// A measurement worked out from the figure, or a Calculate result worked out from numbers.
struct Measured {
	/// The tool; none for Calculate.
	kind: Option<Measurement>,
	value: f64,
	text: String,
	/// TI ids of the objects measured.
	parents: Vec<u32>,
	/// Of an ellipse ([`of_ellipse`]).
	ellipse: bool,
}

/// Corners read for measurements and their texts at most: a foreign file can measure one huge polygon many times.
const WORK: usize = 4_000_000;

/// What measuring a shape costs: its corners.
fn corners(s: &Shape) -> usize {
	match s {
		Shape::Polygon(v) => v.len(),
		Shape::Curve(v) => v.iter().map(Vec::len).sum(),
		_ => 1,
	}
}

/// Takes `cost` from `budget`; false once it is spent.
fn pay(budget: &mut usize, cost: usize) -> bool {
	budget.checked_sub(cost).map(|left| *budget = left).is_some()
}

fn by_ti<'s>(shapes: &'s [Option<Shape>], ti: &[u32]) -> HashMap<u32, &'s Shape> {
	ti.iter()
		.zip(shapes)
		.filter_map(|(t, s)| Some((*t, s.as_ref()?)))
		.collect()
}

impl Geometry {
	/// Every measurement whose objects are drawn, by the number's id. Only one whose stored text this code writes
	/// again from its stored value is live: another precision or angle unit stays as TI saved it.
	fn measured(&self, shapes: &[Option<Shape>], ti: &[u32]) -> HashMap<u32, Measured> {
		let by_ti = by_ti(shapes, ti);
		let mut budget = WORK;
		let shown: HashMap<u32, &str> = self
			.objects
			.iter()
			.filter(|o| is_text(&o.constructor))
			.filter_map(|o| Some((*o.parents.first()?, o.text.as_deref()?)))
			.collect();
		let coordinates = self.coordinates(&by_ti);
		let class: HashMap<u32, &str> = self.objects.iter().map(|o| (o.id, o.class.as_str())).collect();
		let by_id: HashMap<u32, &FigObject> = self.objects.iter().map(|o| (o.id, o)).collect();
		let mut out: HashMap<u32, Measured> = HashMap::new();
		for o in self.objects.iter().filter(|o| o.class == "number") {
			// Calculate: an expression, then a number for each variable; earlier results are live already.
			if o.constructor == "calc" {
				let Some((expr, vars)) = o.parents.split_first() else {
					continue;
				};
				let Some(expr) = by_id
					.get(expr)
					.filter(|e| e.class == "expression")
					.and_then(|e| e.text.as_deref())
				else {
					continue;
				};
				let before = o.prefix();
				let shown = shown.get(&o.id);
				let text = |v, d| before.clone() + &float(v, d);
				// The file has 13 decimals: a result of 10^(−20) is 0 there, and only its text tells more.
				let small = || {
					let seen = number(shown?.strip_prefix(&before)?)?;
					Some(seen).filter(|s| o.value.is_some_and(|v| n(*s) == n(v)))
				};
				if !Self::is_live(o, shown, text) && !Self::shows(o, small(), shown, text) {
					continue;
				}
				// A parse and an evaluation each: at most a few thousand results stay live.
				if !pay(&mut budget, 1000 + expr.len() + vars.len()) {
					break;
				}
				let picked = calculate::picked(o);
				let expr = self.known.read(expr);
				let Some(expr) = expr.filter(|e| pay(&mut budget, e.cost)) else {
					continue;
				};
				let values: Option<Vec<f64>> = picked
					.iter()
					.map(|(_, i)| {
						let v = vars.get(i.checked_sub(1)?)?;
						match (out.get(v), coordinates.get(v)) {
							(Some(m), _) => Some(m.value),
							(_, Some(c)) => *c,
							_ => by_id.get(v)?.value,
						}
					})
					.collect();
				let names = picked.iter().map(|(n, _)| *n);
				if let Some(value) = values.and_then(|v| self.known.value(&expr, names, &v)) {
					let text = before + &float(value, self.digits_of(o));
					out.insert(
						o.id,
						Measured {
							kind: None,
							value,
							text,
							parents: o.parents.clone(),
							ellipse: false,
						},
					);
				}
				continue;
			}
			let Some(kind) = Measurement::of_ctor(&o.constructor) else {
				continue;
			};
			let classes: Option<Vec<&str>> = o.parents.iter().map(|p| class.get(p).copied()).collect();
			if classes.and_then(|c| kind.ctor(&c)) != Some(o.constructor.as_str()) {
				continue;
			}
			let text = |v, d| o.prefix() + &kind.text(v, &self.unit, d, self.angle);
			if !Self::is_live(o, shown.get(&o.id), text) {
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
			if !pay(&mut budget, parents.iter().map(|s| corners(s)).sum()) {
				break;
			}
			let ellipse = of_ellipse(&o.constructor);
			if let Some(value) = kind
				.value(&parents, self.scale, ellipse)
				.map(|v| kind.in_unit(v, self.angle))
			{
				out.insert(
					o.id,
					Measured {
						kind: Some(kind),
						value,
						text: text(value, self.digits_of(o)),
						parents: o.parents.clone(),
						ellipse,
					},
				);
			}
		}
		out
	}

	/// The characters and top left corner of each text on a measurement, on coordinates or on a tangent after the
	/// figure moved (TI ids; `shapes` by figure id, as [`Geometry::figure`] numbers them); no characters where its
	/// point has no place now.
	pub fn texts(&self, shapes: &[Option<Shape>], ti: &[u32]) -> HashMap<u32, (String, Pt)> {
		let places = self.text_places(shapes, ti).into_iter();
		let mut places = places
			.map(|(id, (text, at, attached))| {
				let at = if attached { self.inside(at, &text) } else { at };
				(id, (text, at))
			})
			.collect();
		// A point's name is no text of the figure.
		let named = |o: &FigObject| {
			let point = o.parents.first().filter(|_| o.constructor == "lbl_p")?;
			let i = ti.iter().position(|t| t == point)?;
			let d = Pt::new(o.param("dx").unwrap_or(0.0), o.param("dy").unwrap_or(0.0));
			match shapes.get(i)? {
				Some(Shape::Point(p)) => Some(*p + d),
				_ => None,
			}
		};
		self.hang(&mut places, named);
		places
	}

	/// [`Geometry::texts`] with whether each is attached; an attached one can lie outside the page here.
	fn text_places(&self, shapes: &[Option<Shape>], ti: &[u32]) -> HashMap<u32, (String, Pt, bool)> {
		let measured = self.measured(shapes, ti);
		let by_ti = by_ti(shapes, ti);
		let coordinates = self.coordinates(&by_ti);
		let points: HashMap<u32, u32> = self
			.objects
			.iter()
			.filter(|o| coordinates.contains_key(&o.id))
			.filter_map(|o| Some((o.id, *o.parents.first()?)))
			.collect();
		let units: HashMap<u32, f64> = self.objects.iter().map(|o| (o.id, self.line_unit(o))).collect();
		let conics = std::cell::OnceCell::new();
		let mut budget = WORK;
		let mut out = HashMap::new();
		for o in &self.objects {
			let unit = |p: Option<&u32>| p.and_then(|p| units.get(p)).copied().unwrap_or(1.0);
			let conic = |of: u32| {
				let (fig, _) = conics.get_or_init(|| self.figure());
				fig.rail(ti.iter().position(|&t| t == of)?, shapes)
			};
			if let Some(t) = self.label_place(o, unit(o.parents.first()), &by_ti, conic) {
				out.insert(o.id, t);
			}
			if !is_text(&o.constructor) && o.constructor != "equa_l" {
				continue;
			}
			// A free text on a page in graph units, or on the axes of the analytic window, goes with its place there.
			if analytic::is_free_text(o) {
				let kept = self.kept_place(o).filter(|_| self.graphing || !o.parents.is_empty());
				if let Some((at, text)) = kept.zip(o.text.clone()) {
					out.insert(o.id, (text, at, false));
				}
				continue;
			}
			let Some(m) = o.parents.first().and_then(|p| measured.get(p)) else {
				if let Some(t) = self.analytic_text(o, unit(o.parents.first()), &by_ti, &coordinates, &points) {
					out.insert(o.id, t);
				}
				continue;
			};
			// A Calculate result and an unattached text stay where they were put.
			let Some(kind) = m.kind.filter(|_| !o.detached) else {
				if let Some(at) = self.kept_place(o) {
					out.insert(o.id, (m.text.clone(), at, false));
				}
				continue;
			};
			let parents: Vec<&Shape> = m.parents.iter().filter_map(|p| by_ti.get(p).copied()).collect();
			if !pay(&mut budget, parents.iter().map(|s| corners(s)).sum()) {
				break;
			}
			let t = o.param("t").unwrap_or(0.0) * unit(m.parents.first());
			let Some(at) = kind.anchor(&parents, t, m.ellipse) else {
				continue;
			};
			let d = Pt::new(o.param("dx").unwrap_or(0.0), o.param("dy").unwrap_or(0.0));
			out.insert(o.id, (m.text.clone(), at + d, true));
		}
		out
	}
}

/// Geometry ▸ Transformation tools: the image of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transform {
	/// A half-turn about a point.
	Symmetry,
	/// A mirror in a line, segment, ray or vector.
	Reflection,
	/// A shift by a vector.
	Translation,
	/// A turn about a point by a typed angle, in the page's angle unit.
	Rotation,
	/// A scale about a point by a typed factor.
	Dilation,
}

impl Transform {
	/// TI's name of the tool, for the undo label.
	pub fn title(self) -> &'static str {
		match self {
			Transform::Symmetry => "Symmetry",
			Transform::Reflection => "Reflection",
			Transform::Translation => "Translation",
			Transform::Rotation => "Rotation",
			Transform::Dilation => "Dilation",
		}
	}

	/// What defines it besides the object.
	pub fn by(self) -> Takes {
		match self {
			Transform::Reflection => Takes::Straight,
			Transform::Translation => Takes::Vector,
			_ => Takes::Point,
		}
	}

	/// Whether it takes a typed value.
	pub fn valued(self) -> bool {
		matches!(self, Transform::Rotation | Transform::Dilation)
	}

	fn ctor(self) -> &'static str {
		match self {
			Transform::Symmetry => "symm_po",
			Transform::Reflection => "refl_lo",
			Transform::Translation => "transl_vo",
			Transform::Rotation => "rot_ao",
			Transform::Dilation => "rot_pno",
		}
	}

	/// The figure's transformation by `value`, an angle in unit `angle` or a factor.
	fn map(self, by: Id, value: f64, angle: u8) -> Map {
		match self {
			Transform::Symmetry => Map::HalfTurn(by),
			Transform::Reflection => Map::Mirror(by),
			Transform::Translation => Map::Shift(by),
			Transform::Rotation => Map::Turn {
				centre: by,
				degrees: value / Measurement::Angle.in_unit(1.0, angle),
			},
			Transform::Dilation => Map::Scale {
				centre: by,
				factor: value,
			},
		}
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
	/// Construction ▸ Perpendicular Bisector of two points.
	PerpBisectorOfTwo,
	/// Construction ▸ Angle Bisector: three points, the vertex second.
	AngleBisector,
	/// Construction ▸ Midpoint of a segment.
	Midpoint,
	/// Construction ▸ Midpoint of two points.
	MidpointOfTwo,
	/// Line through two points (the Line tool's second click on a point).
	Line,
	/// Ray from a point through another (the Ray tool's second click on a point).
	Ray,
	/// Circle arc through three points.
	Arc,
	/// Construction ▸ Compass: the centre and a segment whose length is the radius (clicked the other way round).
	Compass,
	/// Shapes ▸ Ellipse: the two foci, then a point on it.
	Ellipse,
	/// Shapes ▸ Hyperbola: the two foci, then a point on it.
	Hyperbola,
	/// Shapes ▸ Conic by Five Points: five points on it.
	Conic5,
	/// Shapes ▸ Parabola: the focus, then the vertex.
	Parabola,
	/// Shapes ▸ Parabola: the focus, then a straight object as the directrix.
	ParabolaLine,
}

/// What a tool takes at one click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
	/// A point; a click elsewhere makes one.
	Point,
	/// A line, segment, ray or vector.
	Straight,
	/// The same or an axis: what Perpendicular and Parallel go by.
	Direction,
	/// A segment.
	Segment,
	/// A circle.
	Circle,
	/// A line, segment, ray, vector, circle, arc, triangle, polygon or conic, or a function's graph or an axis: what a
	/// point can be put on.
	Path,
	/// A circle, a conic or a function's graph: what a tangent touches.
	Curved,
	/// A line, segment, ray, vector, axis, circle, conic or a function's graph: what Intersection Point(s) crosses.
	Crossed,
	/// A vector.
	Vector,
	/// A point, line, segment, ray, vector, circle, arc, triangle or polygon: what the transformations make an
	/// image of.
	Image,
	/// A point, segment, circle, triangle, polygon, ellipse or a conic through five points: what Length measures.
	Length,
	/// A circle, triangle, polygon, ellipse or a conic through five points: what Area measures.
	Closed,
	/// A line, segment, ray, vector, circle, arc, triangle, polygon, locus or conic: what has a line weight and style.
	Lined,
	/// A ray, vector, axis or circle: what Measurement transfer puts a value on.
	Transfer,
	/// A point, line, segment, ray or vector: what has coordinates or an equation of a line.
	Equation,
}

impl Takes {
	/// Whether an object of TI's class `class` fits.
	pub fn fits(self, class: &str) -> bool {
		match self {
			Takes::Point => class == "point",
			Takes::Straight => matches!(class, "line" | "segment" | "ray" | "vector"),
			Takes::Direction => class == "axis" || Takes::Straight.fits(class),
			Takes::Segment => class == "segment",
			Takes::Circle => class == "circle",
			Takes::Crossed => {
				is_conic(class)
					|| matches!(
						class,
						"line" | "segment" | "ray" | "vector" | "circle" | "graph" | "axis"
					)
			}
			Takes::Path => Takes::Crossed.fits(class) || matches!(class, "circle_arc" | "triangle" | "polygon"),
			Takes::Curved => is_conic(class) || matches!(class, "circle" | "graph"),
			Takes::Vector => class == "vector",
			Takes::Image => matches!(
				class,
				"point" | "segment" | "circle" | "triangle" | "polygon" | "line" | "ray" | "vector" | "circle_arc"
			),
			Takes::Length => matches!(class, "point" | "segment") || Takes::Closed.fits(class),
			Takes::Closed => matches!(
				class,
				"circle" | "triangle" | "polygon" | "geoellipse" | "geogenericconic"
			),
			Takes::Lined => {
				is_conic(class)
					|| matches!(
						class,
						"line"
							| "segment"
							| "ray"
							| "vector"
							| "circle"
							| "circle_arc"
							| "triangle"
							| "polygon"
							| "polyline"
							| "locus"
					)
			}
			Takes::Transfer => transfer_ctor(class).is_some(),
			Takes::Equation => class == "point" || Takes::Straight.fits(class),
		}
	}
}

/// Whether class `class` is a conic of the figure.
fn is_conic(class: &str) -> bool {
	matches!(class, "geoellipse" | "geohyperbola" | "geoparabola" | "geogenericconic")
}

impl Construct {
	const ALL: [Construct; 20] = [
		Construct::Ellipse,
		Construct::Hyperbola,
		Construct::Conic5,
		Construct::Parabola,
		Construct::ParabolaLine,
		Construct::Line,
		Construct::Ray,
		Construct::Arc,
		Construct::Compass,
		Construct::Segment,
		Construct::Vector,
		Construct::Circle,
		Construct::Triangle,
		Construct::Perpendicular,
		Construct::Parallel,
		Construct::PerpBisector,
		Construct::PerpBisectorOfTwo,
		Construct::AngleBisector,
		Construct::Midpoint,
		Construct::MidpointOfTwo,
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
			Construct::PerpBisector | Construct::PerpBisectorOfTwo => "Perpendicular Bisector",
			Construct::AngleBisector => "Angle Bisector",
			Construct::Midpoint | Construct::MidpointOfTwo => "Midpoint",
			Construct::Line => "Line",
			Construct::Ray => "Ray",
			Construct::Arc => "Circle Arc",
			Construct::Compass => "Compass",
			Construct::Ellipse => "Ellipse",
			Construct::Hyperbola => "Hyperbola",
			Construct::Conic5 => "Conic by Five Points",
			Construct::Parabola | Construct::ParabolaLine => "Parabola",
		}
	}

	/// What it takes, click by click.
	pub fn takes(self) -> &'static [Takes] {
		use Takes::{Point as P, Segment as S, Straight as L};
		match self {
			Construct::Segment
			| Construct::MidpointOfTwo
			| Construct::PerpBisectorOfTwo
			| Construct::Vector
			| Construct::Circle
			| Construct::Line
			| Construct::Ray
			| Construct::Parabola => &[P, P],
			Construct::ParabolaLine => &[P, L],
			Construct::Triangle
			| Construct::AngleBisector
			| Construct::Arc
			| Construct::Ellipse
			| Construct::Hyperbola => &[P, P, P],
			Construct::Conic5 => &[P, P, P, P, P],
			Construct::Compass => &[P, S],
			Construct::Perpendicular | Construct::Parallel => &[Takes::Direction, P],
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
			Construct::PerpBisectorOfTwo => ("line", "perpbis_pp"),
			Construct::AngleBisector => ("line", "anglebis_ppp"),
			Construct::Midpoint => ("point", "midpt_s"),
			Construct::MidpointOfTwo => ("point", "midpt_pp"),
			Construct::Line => ("line", "line_pp"),
			Construct::Ray => ("ray", "ray_pp"),
			Construct::Arc => ("circle_arc", "carc_ppp"),
			Construct::Compass => ("circle", "compass_ps"),
			Construct::Ellipse => ("geoellipse", "el_ffp"),
			Construct::Hyperbola => ("geohyperbola", "hyperb_ffp"),
			Construct::Conic5 => ("geogenericconic", "conic_5p"),
			Construct::Parabola => ("geoparabola", "pab_fv"),
			Construct::ParabolaLine => ("geoparabola", "pab_fd"),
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
			(Construct::PerpBisectorOfTwo, [a, b]) => Def::PerpBisectorOf(*a, *b),
			(Construct::AngleBisector, [a, v, c]) => Def::AngleBisector(*a, *v, *c),
			(Construct::Midpoint, [s]) => Def::Midpoint(*s),
			(Construct::MidpointOfTwo, [a, b]) => Def::Middle(*a, *b),
			(Construct::Line, [a, b]) => Def::Line(*a, *b),
			(Construct::Ray, [a, b]) => Def::Ray(*a, *b),
			(Construct::Arc, [a, b, c]) => Def::Arc(*a, *b, *c),
			(Construct::Ellipse, [f, g, t]) => Def::Ellipse(*f, *g, *t),
			(Construct::Hyperbola, [f, g, t]) => Def::Hyperbola(*f, *g, *t),
			(Construct::Conic5, [a, b, c, d, e]) => Def::Conic5([*a, *b, *c, *d, *e]),
			(Construct::Parabola, [f, v]) => Def::Parabola(*f, *v),
			(Construct::ParabolaLine, [f, l]) => Def::ParabolaLine { focus: *f, line: *l },
			(Construct::Compass, [c, s]) => Def::CircleSeg {
				centre: *c,
				segment: *s,
			},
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
	/// Side `index` of a triangle or polygon as a segment, for a tool that takes one.
	AddSide {
		/// The triangle's or polygon's id.
		of: u32,
		/// Which side, from corner `index` on, counted from 0.
		index: usize,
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
	/// A measurement of objects ([`Measurement::takes`]), its text with its top left corner at `at` (page units, y
	/// up); without `at`, or for an angle, where TI puts it.
	Measure {
		/// What to measure.
		kind: Measurement,
		/// The measured objects' ids.
		of: Vec<u32>,
		/// Where the text goes.
		at: Option<[f64; 2]>,
	},
	/// Points & Lines ▸ Tangent: a point on circle `on` nearest `at`, and the tangent there.
	AddTangent {
		/// The circle.
		on: u32,
		/// Page units, y up.
		at: [f64; 2],
	},
	/// Shapes ▸ Rectangle on the side from point `a` to point `b`, its third corner level with `at`.
	AddRectangle {
		/// First corner.
		a: u32,
		/// Second corner.
		b: u32,
		/// The third click, page units, y up.
		at: [f64; 2],
	},
	/// Shapes ▸ Polygon by its corners: three make a triangle, as in TI.
	AddPolygon(Vec<u32>),
	/// Points & Lines ▸ Intersection Point(s) of two lines, segments, rays or vectors (one crossing), or of one of
	/// them and a circle or of two circles (both crossings).
	AddIntersection {
		/// One object.
		a: u32,
		/// The other.
		b: u32,
	},
	/// The image of object `of` ([`Takes::Image`]) under a transformation defined by object `by`. Rotation and
	/// Dilation take a typed value, which becomes a number whose text sits at `at` (page units, y up).
	Transform {
		/// The transformation.
		kind: Transform,
		/// The object.
		of: u32,
		/// The centre, line or vector.
		by: u32,
		/// Rotation's angle in the page's unit ([`Geometry::angle`]), Dilation's factor.
		value: Option<f64>,
		/// Where the typed value was typed.
		at: [f64; 2],
	},
	/// Moves points: a free point to its position, a point on an object to the nearest position on it.
	Move(Vec<(u32, [f64; 2])>),
	/// Drags a point's name, a measurement's or a typed text; one on an object keeps its distance from there.
	MoveText {
		/// The name's or text's id.
		id: u32,
		/// How far, in page units.
		by: [f64; 2],
	},
	/// Drags an end of a line or ray: it shows from `extent[0]` to `extent[1]` page units after its first point, and
	/// no longer grows with the points on it.
	Extent {
		/// The line's or ray's id.
		id: u32,
		/// Where it begins and ends.
		extent: [f64; 2],
	},
	/// Names a point; an empty name takes its label away.
	Rename {
		/// The point's id.
		id: u32,
		/// The name, as TI shows it.
		name: String,
	},
	/// Deletes objects and everything built on them.
	Delete(Vec<u32>),
	/// Actions ▸ Delete All: every object but the hidden analytic window, its axes' names and numbers.
	DeleteAll,
	/// View ▸ Hide Scale and Show Scale: whether the scale bar shows (`ToolScale/vis`).
	ScaleBar(bool),
	/// View ▸ Show Analytic Window and Hide Analytic Window: `mode` 0 or 2, `ToolGrapher/vis` 1 or 0, and the
	/// text of the window's lowest y one handheld pixel lower or back (runs 9 and 11).
	AnalyticWindow(bool),
	/// View ▸ Graphing (`true`) and Plane Geometry: `mode` 1 or 2, and the axes over the whole page or in the
	/// analytic window's place, as a new page of that view has them.
	Graphing(bool),
	/// Shapes ▸ Regular Polygon about point `centre` with point `vertex` as its first corner, the others following
	/// clockwise as TI numbers them; a star `{sides/step}` when `step` is above 1.
	AddRegularPolygon {
		/// The centre point.
		centre: u32,
		/// The first corner, a point.
		vertex: u32,
		/// 3 to 1000.
		sides: u32,
		/// 1 to below half the sides (`r`).
		step: u32,
	},
	/// Construction ▸ Locus: the path of point or object `traced` while point `driver`, a point on an object,
	/// runs along it.
	AddLocus {
		/// The point whose path it is.
		traced: u32,
		/// A point on a circle or segment that `traced` is built on.
		driver: u32,
	},
	/// Actions ▸ Text: one line of text with its top left corner at `at` (page units, y up), on no object.
	AddText {
		/// Page units, y up.
		at: [f64; 2],
		/// The text, without line breaks.
		text: String,
	},
	/// Actions ▸ Coordinates and Equations: the coordinates of point `of` or the equation of line `of`, with its top
	/// left corner at `at` (page units, y up). They follow the object.
	AddCoordinates {
		/// The point, line, segment, ray or vector.
		of: u32,
		/// Page units, y up.
		at: [f64; 2],
	},
	/// Pans the page: the visible part's top left corner goes to `to` (`vpx`, `vpy`; page units, y up).
	Pan([f64; 2]),
	/// Actions ▸ Hide/Show: hides or shows one object (`asho`); what is built on it stays as it is.
	Show {
		/// The object's id.
		id: u32,
		/// Shown, not hidden.
		shown: bool,
	},
	/// Points & Lines ▸ Point by Coordinates on a page with graphs: a new point at the values of two expressions,
	/// which it follows, or new expressions for `point`.
	Coordinates {
		/// The free point whose coordinates were typed.
		point: Option<u32>,
		/// The new point's graph coordinates where an expression is empty.
		at: [f64; 2],
		/// The expression typed for x; the point is free along an axis without one.
		x: String,
		/// The one for y.
		y: String,
	},
	/// Actions ▸ Redefine: `point`, free or on an object, goes to `at` or onto object `on`; onto another point,
	/// which takes its place in everything built on it.
	Redefine {
		/// The point.
		point: u32,
		/// A point, or what a point can be put on.
		on: Option<u32>,
		/// Page units, y up.
		at: [f64; 2],
	},
	/// Actions ▸ Set Conditions: when an object shows, and its colours.
	Conditions {
		/// The object's id.
		id: u32,
		/// The expressions as typed; an empty one takes the condition away.
		conditions: Conditions,
	},
	/// Actions ▸ Attributes of a point, or of a line, segment, ray, vector, circle, arc or shape (see
	/// [`attributes`](super::attributes)).
	Attributes {
		/// The object's id.
		id: u32,
		/// The rows that change: the field and the choice.
		values: Vec<(&'static str, usize)>,
	},
	/// Label of any object that [takes one](FigObject::takes_label): as `Rename`, with the corner of a new label of a
	/// line or a circle at `at`.
	Label {
		/// The object.
		id: u32,
		/// The name.
		name: String,
		/// Where the label goes, in page units.
		at: [f64; 2],
	},
	/// Stores the value of number `id`, a measurement or a result, to a variable that follows the figure from now on;
	/// an empty `name` ends that.
	Store {
		/// The number, or a free text that is one.
		id: u32,
		/// The variable's name.
		name: String,
	},
	/// Convert to geometric, or to analytic: free text `id` stays on the page when the window moves, or goes with the
	/// axes. A Geometry page shows a text of the axes only with its analytic window.
	Convert {
		/// The text.
		id: u32,
	},
	/// Attach: the group of text `text` hangs at `side` of text `on` from now on and goes with it.
	Attach {
		/// A text of the group.
		text: u32,
		/// The text it hangs on; [`Geometry::handles`] has those that can hold it.
		on: u32,
		/// The side.
		side: Side,
	},
	/// Detach: the texts of the group of text `id` are on their own again, where they are.
	Detach {
		/// A text of the group.
		id: u32,
	},
	/// Links number `id`, or a free text that is one, to a number of the problem: it takes the value of the variable
	/// and follows it, and the variable follows the figure. Only a typed number and a length can take a value.
	Link {
		/// The number or the text.
		id: u32,
		/// The variable's name.
		name: String,
	},
	/// Pin or Unpin of an object, or without `id` of the page.
	Pin {
		/// The object.
		id: Option<u32>,
		/// Pinned from now on.
		on: bool,
	},
	/// Edit ▸ Color: the line, point or text colour of objects `of` becomes the palette's `name` (`Navy` … `Black`), or
	/// with `fill` their fill colour, `None` for no fill. An object without such a colour stays as it is.
	Colour {
		/// The objects.
		of: Vec<u32>,
		/// A name of [`super::notes::PALETTE`], or `None`.
		name: String,
		/// The fill, not the line.
		fill: bool,
	},
	/// Settings: Display Digits and Geometry Angle become `digits` and `angle` (1 radian, 2 degree, 3 gradian) for
	/// every measurement and Calculate result on the page, as TI changes them (run 8). Apply it
	/// before the document's `gg_ddig` and `gg_geomang` change: the values are converted from the old unit.
	Settings {
		/// Float n with n from 1 to 12, or Fix n with n up to 12.
		digits: DisplayDigits,
		/// Angle unit.
		angle: u8,
	},
	/// Actions ▸ Calculate: the value of free text `text` as an expression, its variables taking the numbers
	/// `values` in the order [`Geometry::variables`] lists them; the result's text has its top left corner at `at`.
	Calculate {
		/// The free text.
		text: u32,
		/// A number for each variable: measurements, typed values, results, and texts that are one number.
		values: Vec<u32>,
		/// Page units, y up.
		at: [f64; 2],
	},
	/// Construction ▸ Measurement transfer: the point `value` away from the start of ray or vector `on`, at that
	/// coordinate of axis `on`, or that far counter-clockwise along circle `on` from point `from`, in the page's
	/// length unit.
	Transfer {
		/// The value.
		value: TransferValue,
		/// The ray, vector, axis or circle.
		on: u32,
		/// The point on the circle.
		from: Option<u32>,
	},
}

/// The value of Measurement transfer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransferValue {
	/// A number of the page: a measurement, a result or a typed value.
	Number(u32),
	/// A typed value, which becomes a number of the page.
	Typed {
		/// The value.
		value: f64,
		/// Where it was typed, page units, y up.
		at: [f64; 2],
	},
}

/// The constructor of a point that Measurement transfer puts on an object of TI's class `class`.
fn transfer_ctor(class: &str) -> Option<&'static str> {
	Some(match class {
		"ray" => "meastr_r",
		"vector" => "meastr_v",
		"axis" => "meastr_a",
		"circle" => "meastr_c",
		"triangle" | "polygon" => "meastr_pol",
		_ => return None,
	})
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

/// Shows or hides what `tool` puts on the page (`gg:tool/TOOL/vis`).
fn show_tool(w: &mut Element, ns: &Ns, tool: &str, shown: bool) -> Result<(), Error> {
	let e = child_mut(w, ns, "fig")
		.and_then(|f| child_mut(f, ns, "tool"))
		.and_then(|t| child_mut(t, ns, tool))
		.filter(|t| ns.find(t, "vis").is_some())
		.ok_or_else(|| structure("Geometry page without gg:tool or its gg:vis"))?;
	set_text(e, ns, "vis", if shown { "1" } else { "0" });
	Ok(())
}

fn object_mut<'e>(objs: &'e mut Element, ns: &Ns, id: u32) -> Option<&'e mut Element> {
	objs.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|e| ns.text(e, "id").and_then(|t| t.trim().parse().ok()) == Some(id))
}

/// The parents, constructor and further parameters of the text at page position `at` that shows `number`: a page in
/// graph units keeps the text's place in them too.
fn text_form(page: &Geometry, p: &str, number: u32, axes: u32, at: [f64; 2]) -> (String, &'static str, String) {
	if !page.graphing {
		return (par_xml(p, &[number]), "text_", String::new());
	}
	let [x, y] = page.to_graph(at);
	let place = format!("<{p}:px>{}</{p}:px><{p}:py>{}</{p}:py>", n(x), n(y));
	(par_xml(p, &[number, axes]), "an_text_", place)
}

/// Value `v` typed at `at` as TI keeps it: number `id` and its text.
fn typed_number(page: &Geometry, p: &str, id: u32, axes: u32, v: f64, at: Pt) -> String {
	let typed = n(v);
	// TI puts the typed value half a unit above where it was typed.
	let corner = [at.x, at.y + 0.5];
	let (text_par, text_ctor, place) = text_form(page, p, id, axes, corner);
	format!(
		"<{p}:number><{p}:id>{id}</{p}:id><{p}:num_><{p}:rstv>0</{p}:rstv><{p}:aani>0</{p}:aani><{p}:aanb>0</{p}:aanb>\
		<{p}:sg>0</{p}:sg></{p}:num_><{p}:num>{typed}</{p}:num><{p}:cpr>1</{p}:cpr><{p}:anst>0</{p}:anst>\
		<{p}:apre>9</{p}:apre><{p}:aloc>0</{p}:aloc><{p}:asho>1</{p}:asho><{p}:acol>0</{p}:acol><{p}:tge>{typed}</{p}:tge>\
		<{p}:anfc>1</{p}:anfc><{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>{tl}</{p}:number>\
		<{p}:text><{p}:id>{text}</{p}:id>{text_par}<{p}:{text_ctor}><{p}:dx>0</{p}:dx><{p}:dy>0</{p}:dy>\
		<{p}:t>0</{p}:t>{place}</{p}:{text_ctor}><{p}:chrs>1 1 1 0 0 1 {typed}\n</{p}:chrs><{p}:deta>1</{p}:deta><{p}:atta>1</{p}:atta>\
		<{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y><{p}:w>{w}</{p}:w><{p}:h>{h}</{p}:h><{p}:atco>1</{p}:atco><{p}:afon>0</{p}:afon>\
		<{p}:asho>1</{p}:asho><{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr>\
		<{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tl}</{p}:text>",
		text = id + 1,
		x = n(corner[0]),
		y = n(corner[1]),
		w = n(text_width(&typed)),
		h = n(LINE_H),
		tl = tail(p),
	)
}

/// Stores the expressions of a point's coordinates in the point and in the numbers that show them.
fn type_coordinates(objs: &mut Element, ns: &Ns, point: u32, typed: [&str; 2]) -> Result<(), Error> {
	let e = object_mut(objs, ns, point).ok_or_else(|| invalid(format!("no point {point}")))?;
	if ns.find(e, "xx").is_none() || ns.find(e, "xy").is_none() {
		// A point that was clicked gets the fields before its name, where TI has them.
		let at = ns.find(e, "lbl").map_or(e.children.len(), |(i, _)| i);
		let p = ns.prefix();
		let fields = format!("<{p}:xx></{p}:xx><{p}:xy></{p}:xy><{p}:qy>0</{p}:qy><{p}:qr>0</{p}:qr>");
		e.children.splice(at..at, parse_objects(ns, &fields)?);
	}
	set_text(e, ns, "xx", typed[0]);
	set_text(e, ns, "xy", typed[1]);
	for e in objs.children.iter_mut().filter_map(Node::as_element_mut) {
		let of = ns.text(e, "par").unwrap_or_default();
		let ty = ns.child(e, "coord_p").and_then(|c| ns.text(c, "ty"));
		if let (Some(q), Some(ty)) = (of.split_whitespace().next(), ty)
			&& q.parse() == Ok(point)
		{
			set_text(e, ns, "tge", typed[usize::from(ty.trim() == "1")]);
		}
	}
	Ok(())
}

/// Ids from `first` for `point` and what is built on it, which go behind their new parents: TI's file order puts
/// parents first.
fn behind(page: &Geometry, point: u32, first: u32) -> Result<HashMap<u32, u32>, Error> {
	let mut moved = HashMap::from([(point, first)]);
	for o in &page.objects {
		if o.parents.iter().any(|q| moved.contains_key(q)) {
			let id = u32::try_from(moved.len()).ok().and_then(|i| first.checked_add(i));
			moved.insert(o.id, id.ok_or_else(|| invalid("the page has no free object id"))?);
		}
	}
	Ok(moved)
}

/// Moves the objects of `moved` to the end, under their new ids. Point `old` gets `ctor`, its new parents and
/// constructor, and place `at`; without `ctor` another point takes its part.
fn rebuild(objs: &mut Element, ns: &Ns, old: &FigObject, moved: &HashMap<u32, u32>, ctor: Option<&[Node]>, at: Pt) {
	let id_of = |c: &Node| -> Option<u32> { ns.text(c.as_element()?, "id")?.trim().parse().ok() };
	let (behind, kept): (Vec<Node>, Vec<Node>) = std::mem::take(&mut objs.children)
		.into_iter()
		.partition(|c| id_of(c).is_some_and(|id| moved.contains_key(&id)));
	objs.children = kept;
	for mut c in behind {
		let (Some(id), Some(e)) = (id_of(&c), c.as_element_mut()) else {
			continue;
		};
		if id == old.id {
			let Some(ctor) = ctor else { continue };
			let before = old.constructor.as_str();
			e.children
				.retain(|c| c.as_element().is_none_or(|c| !ns.is(c, "par") && !ns.is(c, before)));
			let i = ns.find(e, "id").map_or(0, |(i, _)| i + 1);
			e.children.splice(i..i, ctor.iter().cloned());
			set_number(e, ns, "x", at.x);
			set_number(e, ns, "y", at.y);
		} else if ctor.is_none()
			&& labels::CONSTRUCTORS.iter().any(|c| ns.find(e, c).is_some())
			&& ns.text(e, "par").is_some_and(|t| t.trim() == old.id.to_string())
		{
			// The name of a point that is gone.
			continue;
		} else if let Some(par) = ns.text(e, "par") {
			let ids = par.split_whitespace().filter_map(|q| q.parse::<u32>().ok());
			let par: String = ids
				.map(|q| format!("{} ", moved.get(&q).copied().unwrap_or(q)))
				.collect();
			set_text(e, ns, "par", &par);
		}
		set_text(e, ns, "id", &moved[&id].to_string());
		objs.children.push(c);
	}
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
	objs.children.extend(parse_objects(ns, body)?);
	objs.self_closing = false;
	Ok(())
}

/// The elements of `body`, written with the page's prefix.
fn parse_objects(ns: &Ns, body: &str) -> Result<Vec<Node>, Error> {
	let text = format!("<objs xmlns:{}=\"{}\">{body}</objs>", ns.prefix(), ns.uri());
	let parsed = xml::parse(&text).map_err(|error| Error::Xml {
		entry: "Geometry".into(),
		error,
	})?;
	let elements = parsed.root.children.into_iter().filter(|c| c.as_element().is_some());
	Ok(elements.collect())
}

/// `par` with each id followed by a space, as TI writes it; nothing without parents.
fn par_xml(p: &str, parents: &[u32]) -> String {
	if parents.is_empty() {
		return String::new();
	}
	let ids: String = parents.iter().map(|id| format!("{id} ")).collect();
	format!("<{p}:par>{ids}</{p}:par>")
}

/// `t` as constructor `ctor` of a point on an object holds it. TI keeps a circle's angle between 0 and 2π, and for a
/// conic's (as [`Conic::at`] counts it on [`Figure::rail`]) the tangent of the angle turned the other way.
fn position(ctor: &str, t: f64) -> f64 {
	match ctor {
		"pton_c" | "lbl_c" => t.rem_euclid(std::f64::consts::TAU),
		"pton_gco" | "lbl_gco" => -t.tan(),
		_ => t,
	}
}

/// The angle on a conic's curve that `t` of a point or a label on it stands for: [`position`] undone.
fn conic_angle(t: f64) -> f64 {
	(-t.atan()).rem_euclid(std::f64::consts::PI)
}

/// A point on an object's constructor, `t` its place there.
fn point_on_xml(p: &str, class: &str, t: f64) -> String {
	let ctor = match class {
		"circle" => "pton_c",
		"circle_arc" => "pton_arc",
		"triangle" | "polygon" => "pton_pol",
		c if is_conic(c) => "pton_gco",
		_ => "pton_l",
	};
	let t = position(ctor, t);
	format!(
		"<{p}:{ctor}><{p}:t>{t}</{p}:t><{p}:rstv>0</{p}:rstv><{p}:aani>0</{p}:aani><{p}:aanb>0</{p}:aanb>\
		<{p}:sg>0</{p}:sg></{p}:{ctor}>",
		t = n(t)
	)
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
		(Measurement::Length, 8.7755120626407, "8.776 cm"),
		(Measurement::Angle, 67.3801350519596, "67.38\u{b0}"),
		(Measurement::Slope, -0.1484375, "\u{2212}0.1484"),
		(Measurement::Area, 21.5051405505967, "21.51 cm\u{b2}"),
		(Measurement::Length, 15.9999937190998, "16 cm"),
		(Measurement::Slope, 0.0, "0"),
		(Measurement::Slope, -0.000_012_344, "\u{2212}0.00001234"),
		(Measurement::Slope, 12345.6, "12346"),
	] {
		assert_eq!(kind.text(v, "cm", FLOAT_4, 2), text, "{v}");
	}
	// Run 8: Float 6 and Float 2, an angle in gradians.
	let (float, fix) = (DisplayDigits::FloatN, DisplayDigits::Fix);
	assert_eq!(
		Measurement::Length.text(9.6603773584906, "cm", float(6), 2),
		"9.66038 cm"
	);
	assert_eq!(Measurement::Length.text(9.6603773584906, "cm", float(2), 2), "9.7 cm");
	assert_eq!(
		Measurement::Angle.text(Measurement::Angle.in_unit(45.0, 3), "cm", float(6), 3),
		"50 grad"
	);
	// Run 22: Fix 2 and Fix 3 keep the zeros.
	assert_eq!(Measurement::Length.text(2.0, "cm", fix(2), 2), "2.00 cm");
	assert_eq!(Measurement::Length.text(2.0, "cm", fix(3), 2), "2.000 cm");
	assert_eq!(Measurement::Slope.text(-0.001, "cm", fix(2), 2), "0.00");
	assert_eq!(Measurement::Slope.text(-1.26, "cm", fix(0), 2), "\u{2212}1");
}

/// The width TI gives a measurement's text, from the widths of 40 texts it stored; it measures its own font when it
/// opens the page.
fn text_width(text: &str) -> f64 {
	let width = |c: char| match c {
		'.' | ',' | ' ' | 'i' | 'l' => 4.0,
		'\u{b0}' | '\u{b2}' | 'r' | 't' => 6.0,
		'\u{2212}' => 7.0,
		'm' => 11.0,
		_ => 8.0,
	};
	(2.0 + text.chars().map(width).sum::<f64>()) * PX
}

/// The width TI gives a name label.
// shortcut: 11 handheld pixels a character (A and B measured; C is 12); TI measures its own font.
fn label_width(name: &str) -> f64 {
	name.chars().count() as f64 * 11.0 * PX
}

/// Brings what is built on the analytic window of the pane at `path` in step after an edit of its graphs or its
/// window: the cached positions, coordinates and crossings.
pub(crate) fn follow_graphs(root: &mut Element, path: [usize; 2], ns: &Ns, settings: Settings) -> Result<(), Error> {
	let vars = sym::read(root);
	let Some(w) = root.element_mut(&path).filter(|w| AppKind::of(w) == AppKind::Graphs) else {
		return Ok(());
	};
	if !any_object(w, ns, |e| e.local_name() == "point") {
		return Ok(());
	}
	let page = load(w, ns, &vars, settings);
	let (fig, ti) = page.figure();
	write_positions(objs_mut(w, ns)?, ns, &page, &fig, &ti);
	Ok(())
}

/// Settings: the measurements of `page` and its Calculate results get `digits` and `angle`; with `only` that number
/// alone, the page's own digits staying.
fn set_digits(
	w: &mut Element,
	ns: &Ns,
	page: &Geometry,
	(fig, ti): (&Figure, &[u32]),
	(digits, angle): (DisplayDigits, u8),
	only: Option<u32>,
) -> Result<(), Error> {
	// What follows the settings now; the rest keeps its digits.
	let mut live = page.measured(&fig.shapes(), ti);
	if let Some(id) = only {
		live.retain(|&n, _| n == id);
		if live.is_empty() {
			return Err(invalid(format!("object {id} is no measurement")));
		}
	}
	let mut after = page.clone();
	after.angle = angle;
	if only.is_none() {
		after.digits = digits;
	}
	let texts: HashMap<u32, u32> = page
		.objects
		.iter()
		.filter(|o| is_text(&o.constructor))
		.filter_map(|o| Some((*o.parents.first()?, o.id)))
		.collect();
	let mut new_texts = HashMap::new();
	// Run 8: a change of Display Digits gives every number the new digits; another change keeps each its own.
	let new_digits = only.is_some() || digits != page.digits;
	// Digits that Attributes gave a number stay, but under Fix n all have n.
	let fix = matches!(digits, DisplayDigits::Fix(_));
	let changes = |o: &FigObject| new_digits && (only.is_some() || fix || !o.own_digits);
	let changed: Vec<u32> = (page.objects.iter())
		.filter(|o| live.contains_key(&o.id) && changes(o))
		.map(|o| o.id)
		.collect();
	for o in after.objects.iter_mut().filter(|o| live.contains_key(&o.id)) {
		let kind = live[&o.id].kind;
		let v = o.value.unwrap_or_default();
		// Back to degrees, then into the new unit.
		let v = kind.map_or(v, |k| k.in_unit(v / k.in_unit(1.0, page.angle), angle));
		o.value = Some(v);
		if changes(o) {
			o.precision = Some(stored_digits(digits));
		}
		let d = match digits {
			DisplayDigits::Fix(_) => digits,
			_ => DisplayDigits::FloatN(o.precision.unwrap_or(4)),
		};
		let text = kind.map_or_else(|| float(v, d), |k| k.text(v, &page.unit, d, angle));
		if let Some(&t) = texts.get(&o.id) {
			new_texts.insert(t, text);
		}
	}
	for o in after.objects.iter_mut() {
		if let Some(t) = new_texts.remove(&o.id) {
			o.text = Some(t);
		}
	}
	let objs = objs_mut(w, ns)?;
	for id in changed {
		if let Some(e) = object_mut(objs, ns, id) {
			set_text(e, ns, "apre", &stored_digits(digits).to_string());
		}
	}
	write_positions(objs, ns, &after, fig, ti);
	Ok(())
}

/// [`apply`] without what the settings add of themselves.
fn change(root: &mut Element, path: [usize; 2], ns: &Ns, edit: GeometryEdit, settings: Settings) -> Result<(), Error> {
	let vars = sym::read(root);
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let page = load(w, ns, &vars, settings);
	// The most objects at a time are a graph's crossings, each with its coordinates (a polygon's image checks its
	// corners itself); TI's ids are 32 bits.
	let next = page
		.objects
		.iter()
		.map(|o| o.id)
		.max()
		.unwrap_or(0)
		.checked_add(1)
		.filter(|n| n.checked_add(4 * analytic::SLOTS).is_some())
		.ok_or_else(|| invalid("the page has no free object id"))?;
	let (fig, ti) = page.figure();
	let shapes = fig.shapes();
	let shape_of = |id: u32| ti.iter().position(|&t| t == id).and_then(|i| shapes[i].clone());
	// The place on object `id` nearest to a point; on a conic's exact curve, not on its corners.
	let nearest = |id: u32, at: Pt| {
		let i = ti.iter().position(|&t| t == id)?;
		match fig.rail(i, &shapes) {
			Some(c) => c.project(at),
			None => shapes[i].as_ref()?.project(at),
		}
	};
	let p = ns.prefix().to_owned();
	let finite = |at: [f64; 2]| at.iter().all(|v| v.is_finite()).then(|| Pt::new(at[0], at[1]));
	// A text's parents, how it is made and, on a page in graph units, its place in them.
	let on_page = |at: Pt, of: &[u32]| {
		let par = par_xml(&p, of);
		if !page.graphing {
			return (par, "text_", String::new());
		}
		let [x, y] = page.to_graph([at.x, at.y]);
		let place = format!("<{p}:px>{}</{p}:px><{p}:py>{}</{p}:py>", n(x), n(y));
		(par, "an_text_", place)
	};
	let axes = page
		.objects
		.iter()
		.find(|o| o.class == "axes_system")
		.map_or(1, |o| o.id);
	let class_of = |id: u32| page.objects.iter().find(|o| o.id == id).map(|o| o.class.as_str());
	let free_xml = |at: Pt| {
		if page.graphing {
			(vec![axes], analytic::on_axes_xml(&p, page.to_graph([at.x, at.y])))
		} else {
			(Vec::new(), format!("<{p}:point_></{p}:point_>"))
		}
	};
	// The constructor of a point on object `on` near `at`, its place, and whether TI shows its coordinates.
	let rest_xml = |on: u32, at: Pt| -> Result<(String, Pt, bool), Error> {
		let line = page
			.objects
			.iter()
			.find(|o| o.id == on)
			.ok_or_else(|| invalid(format!("no object {on}")))?;
		let shape = shape_of(on).filter(|_| Takes::Path.fits(&line.class));
		let (t, q) = shape.as_ref().and_then(|_| nearest(on, at)).ok_or_else(|| {
			invalid("points can be put on lines, circles, polygons, conics, axes and functions' graphs only")
		})?;
		Ok(if let Some(g) = page.graphs.get(&on) {
			let (x, q) = on_graph(&page, g, q)?;
			(analytic::on_curve_xml(&p, true, x), q, true)
		} else if line.class == "axis" {
			let [x, y] = page.to_graph([q.x, q.y]);
			let t = if line.constructor == "yaxis" { y } else { x };
			(analytic::on_curve_xml(&p, false, t), q, false)
		} else {
			(point_on_xml(&p, &line.class, t / page.line_unit(line)), q, false)
		})
	};
	match edit {
		GeometryEdit::AddPoint { at } => {
			let at = finite(at).ok_or_else(|| invalid("a point needs a finite position"))?;
			let (parents, ctor) = free_xml(at);
			append(objs_mut(w, ns)?, ns, &point_xml(&p, next, &parents, &ctor, at))
		}
		GeometryEdit::AddPointOn { on, at } => {
			let at = finite(at).ok_or_else(|| invalid("a point needs a finite position"))?;
			let (ctor, q, coordinates) = rest_xml(on, at)?;
			let mut body = point_xml(&p, next, &[on], &ctor, q);
			if coordinates {
				body +=
					&analytic::coordinates_xml(&page, &p, axes, [next, next + 1], Some(q), ["", ""], Pt::new(0.0, 0.0));
			}
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::AddSide { of, index } => {
			let polygon = matches!(class_of(of), Some("triangle" | "polygon"));
			if !(polygon && matches!(shape_of(of), Some(Shape::Polygon(v)) if index < v.len())) {
				return Err(invalid(format!("object {of} has no side {index}")));
			}
			let body = format!(
				"<{p}:segment><{p}:id>{next}</{p}:id>{par}<{p}:side_pol><{p}:i>{index}</{p}:i></{p}:side_pol><{p}:smrt>0</{p}:smrt>\
				<{p}:sm1>\u{2212}6</{p}:sm1><{p}:sm2>6</{p}:sm2><{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:acst>0</{p}:acst>\
				<{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:ales>0</{p}:ales><{p}:lbl></{p}:lbl>\
				<{p}:stat>16</{p}:stat>{t}</{p}:segment>",
				par = par_xml(&p, &[of]),
				t = tail(&p),
			);
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::Coordinates { point, at, x, y } => {
			if !page.graphing {
				return Err(invalid("typed coordinates need a page with graphs"));
			}
			let at = finite(at).ok_or_else(|| invalid("a point needs a finite position"))?;
			let linear = |text: &str| -> Result<String, Error> {
				if text.trim().is_empty() {
					return Ok(String::new());
				}
				let node = formula(text, false).ok_or_else(|| invalid(format!("{text}: not an expression")))?;
				Ok(nspire_math::to_linear(&node))
			};
			let (x, y) = (linear(&x)?, linear(&y)?);
			let old = point
				.map(|point| {
					let free = |o: &&FigObject| matches!(o.constructor.as_str(), "pton_axes" | numbers::BY_NUMBERS);
					let old = page.objects.iter().filter(free).find(|o| o.id == point);
					old.ok_or_else(|| invalid(format!("point {point} is not free")))
				})
				.transpose()?;
			// Coordinates with variables stand on two numbers, which come before the point.
			let mut id = next;
			let mut on = None;
			if numbers::needed([&x, &y]) {
				let now = old.and_then(|o| Some([o.param("x")?, o.param("y")?]));
				let (body, of) = numbers::numbers_xml(&p, axes, next, [&x, &y], now.unwrap_or([at.x, at.y]))
					.ok_or_else(|| invalid(format!("({x}, {y}) has no value")))?;
				append(objs_mut(w, ns)?, ns, &body)?;
				id = of[1] + 1;
				on = Some(of);
			}
			let ctor = |at: [f64; 2]| {
				let ctor = analytic::on_axes_xml(&p, at);
				if on.is_some() {
					ctor.replace("pton_axes>", &format!("{}>", numbers::BY_NUMBERS))
				} else {
					ctor
				}
			};
			let parents: Vec<u32> = [axes].into_iter().chain(on.into_iter().flatten()).collect();
			if let Some(old) = old {
				let objs = objs_mut(w, ns)?;
				if on.is_none() && old.constructor == "pton_axes" {
					id = old.id;
				} else {
					let ctor = parse_objects(ns, &(par_xml(&p, &parents) + &ctor([at.x, at.y])))?;
					let moved = behind(&page, old.id, id)?;
					rebuild(objs, ns, old, &moved, Some(&ctor), at);
				}
				type_coordinates(objs, ns, id, [&x, &y])?;
			} else {
				let fields = format!(
					"<{p}:xx>{x}</{p}:xx><{p}:xy>{y}</{p}:xy><{p}:qy>0</{p}:qy><{p}:qr>0</{p}:qr><{p}:lbl>",
					x = xml::escape(&x),
					y = xml::escape(&y),
				);
				let body =
					point_xml(&p, id, &parents, &ctor([at.x, at.y]), at).replacen(&format!("<{p}:lbl>"), &fields, 1)
						+ &analytic::coordinates_xml(
							&page,
							&p,
							axes,
							[id, id + 1],
							Some(at),
							[&x, &y],
							Pt::new(0.0, 0.0),
						);
				append(objs_mut(w, ns)?, ns, &body)?;
			}
			let page = load(w, ns, &vars, settings);
			let (fig, ti) = page.figure();
			let placed = ti.iter().position(|&t| t == id).and_then(|i| match fig.shapes()[i] {
				Some(Shape::Point(q)) => Some(page.to_graph([q.x, q.y])),
				_ => None,
			});
			let [vx, vy] = placed.ok_or_else(|| invalid(format!("({x}, {y}) has no value")))?;
			let objs = objs_mut(w, ns)?;
			write_positions(objs, ns, &page, &fig, &ti);
			if on.is_some() {
				// The numbers have the expressions; the point shows their values.
				type_coordinates(objs, ns, id, [&n(vx), &n(vy)])?;
			}
			Ok(())
		}
		GeometryEdit::Redefine { point, on, at } => {
			let at = finite(at).ok_or_else(|| invalid("a point needs a finite position"))?;
			let old = page
				.objects
				.iter()
				.find(|o| o.id == point && POINTS.contains(&o.constructor.as_str()))
				.ok_or_else(|| invalid("Redefine takes a free point or a point on an object"))?;
			let mut moved = behind(&page, point, next)?;
			if on.is_some_and(|on| moved.contains_key(&on)) {
				return Err(invalid("a point cannot rest on what is built on it"));
			}
			let merged = on.filter(|&on| class_of(on) == Some("point"));
			let (parents, ctor) = match (on, merged) {
				(Some(on), None) => (vec![on], rest_xml(on, at)?.0),
				_ => free_xml(at),
			};
			if let Some(on) = merged {
				moved.insert(point, on);
				// Both ends of a segment on one point make none.
				let twice = |o: &&FigObject| o.parents.contains(&point) && o.parents.contains(&on);
				if page.objects.iter().any(|o| twice(&o)) {
					return Err(invalid("the two points belong to one object"));
				}
			}
			let new_ctor = merged
				.is_none()
				.then(|| parse_objects(ns, &(par_xml(&p, &parents) + &ctor)))
				.transpose()?;
			let objs = objs_mut(w, ns)?;
			if old.typed.is_some() {
				type_coordinates(objs, ns, point, ["", ""])?;
			}
			rebuild(objs, ns, old, &moved, new_ctor.as_deref(), at);
			let page = load(w, ns, &vars, settings);
			let (fig, ti) = page.figure();
			write_positions(objs_mut(w, ns)?, ns, &page, &fig, &ti);
			Ok(())
		}
		GeometryEdit::Conditions { id, conditions: c } => {
			let e = object_mut(objs_mut(w, ns)?, ns, id).ok_or_else(|| invalid(format!("no object {id}")))?;
			// The condition that goes may have hidden the object, and nothing else would show it again.
			if c.show_when.trim().is_empty()
				&& !Conditions::read(e, ns).show_when.is_empty()
				&& ns.find(e, "asho").is_some()
			{
				set_text(e, ns, "asho", "1");
			}
			c.write(e, ns)
		}
		GeometryEdit::AddTangent { on, at } => {
			let at = finite(at).ok_or_else(|| invalid("a tangent needs a finite position"))?;
			let class = class_of(on).filter(|c| Takes::Curved.fits(c)).unwrap_or_default();
			let (t, q) = nearest(on, at)
				.filter(|_| !class.is_empty())
				.ok_or_else(|| invalid("a tangent needs a circle, a conic or a function's graph"))?;
			let mut body = String::new();
			let mut equation = String::new();
			if let Some(g) = page.graphs.get(&on) {
				let (x, q) = on_graph(&page, g, q)?;
				let dir = g
					.direction(q.x)
					.ok_or_else(|| invalid("the graph has no tangent there"))?;
				body += &point_xml(&p, next, &[on], &analytic::on_curve_xml(&p, true, x), q);
				equation = analytic::equation_xml(
					&page,
					&p,
					[axes, next + 1, next + 2],
					(0.0, q),
					[q, q + dir],
					Pt::new(0.0, 0.0),
				)
				.ok_or_else(|| invalid("the graph has no tangent there"))?;
			} else {
				body += &point_xml(&p, next, &[on], &point_on_xml(&p, class, t), q);
			}
			body += &format!(
				"<{p}:line><{p}:id>{id}</{p}:id><{p}:par>{next} </{p}:par><{p}:tgline_p></{p}:tgline_p><{p}:smrt>1</{p}:smrt>\
				<{p}:sm1>\u{2212}3</{p}:sm1><{p}:sm2>3</{p}:sm2><{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:acst>1</{p}:acst>\
				<{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:ales>0</{p}:ales><{p}:lbl></{p}:lbl>\
				<{p}:stat>0</{p}:stat>{t}</{p}:line>",
				id = next + 1,
				t = tail(&p),
			);
			append(objs_mut(w, ns)?, ns, &(body + &equation))
		}
		GeometryEdit::AddPolygon(corners) => {
			if corners.len() == 3 {
				return apply(
					root,
					path,
					ns,
					GeometryEdit::Add {
						kind: Construct::Triangle,
						parents: corners,
					},
					settings,
				);
			}
			let points = corners.iter().all(|&c| {
				page.objects.iter().any(|o| o.id == c && o.class == "point")
					&& matches!(shape_of(c), Some(Shape::Point(_)))
			});
			let distinct = corners.iter().enumerate().all(|(i, c)| !corners[..i].contains(c));
			if corners.len() < 3 || !points || !distinct {
				return Err(invalid("a polygon needs three or more points"));
			}
			let body = format!(
				"<{p}:polygon><{p}:id>{next}</{p}:id>{par}<{p}:pol_pts></{p}:pol_pts><{p}:alco>{LINE_COLOUR}</{p}:alco>\
				<{p}:afco>{NO_FILL}</{p}:afco><{p}:apst>0</{p}:apst><{p}:avst>0</{p}:avst><{p}:apth>0</{p}:apth>\
				<{p}:asho>1</{p}:asho><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:polygon>",
				par = par_xml(&p, &corners),
				t = tail(&p),
			);
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::AddIntersection { a, b } => {
			let straight = |id: u32| class_of(id).is_some_and(|c| Takes::Direction.fits(c));
			let circle = |id: u32| class_of(id) == Some("circle");
			let conic = |id: u32| class_of(id).is_some_and(is_conic);
			let at = |id: u32| ti.iter().position(|&t| t == id);
			let found = at(a).zip(at(b)).map(|(a, b)| fig.crossings(a, b)).unwrap_or_default();
			if found.is_empty() {
				return Err(invalid("the objects do not cross"));
			}
			if let Some(other) = page.graphs.get(&b).map(|_| a).or(page.graphs.get(&a).map(|_| b)) {
				let graph = page.graphs.get(&other);
				let seq = match (graph.is_some(), straight(other), circle(other)) {
					(true, ..) if a != b => "pts_gg",
					(false, true, _) => "pts_lg",
					(false, _, true) => "pts_cg",
					_ if conic(other) => "pts_gcog",
					_ => return Err(invalid("Intersection Point(s) takes two different objects")),
				};
				// Two graphs in the order clicked; another object before its graph.
				let of = if graph.is_some() || other == a { [a, b] } else { [b, a] };
				let win = page.frame.win;
				let mut body = format!(
					"<{p}:sequence><{p}:id>{next}</{p}:id>{par}<{p}:{seq}><{p}:xmin>{lo}</{p}:xmin><{p}:xmax>{hi}</{p}:xmax>\
					</{p}:{seq}><{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>{t}</{p}:sequence>",
					par = par_xml(&p, &of),
					lo = n(win.xmin),
					hi = n(win.xmax),
					t = tail(&p),
				);
				let mut id = next + 1;
				for i in 0..analytic::SLOTS {
					let q = found.get(i as usize).copied();
					let ctor = format!("<{p}:obj_seq><{p}:i>{i}</{p}:i></{p}:obj_seq>");
					body += &point_xml(&p, id, &[next], &ctor, q.unwrap_or(Pt::new(0.0, 0.0)));
					if graph.is_some() {
						body +=
							&analytic::coordinates_xml(&page, &p, axes, [id, id + 1], q, ["", ""], Pt::new(0.0, 0.0));
						id += 3;
					}
					id += 1;
				}
				return append(objs_mut(w, ns)?, ns, &body);
			}
			// Two straight objects cross once, in a point of their own; a straight object and a circle, or two
			// circles, cross twice, in a sequence (TI names the straight object first). A conic comes last; it has a
			// point for each crossing there can be.
			let (first, second, seq, count) = match (straight(a), straight(b), circle(a), circle(b)) {
				(true, true, ..) => (a, b, "", 1),
				(true, _, _, true) => (a, b, "pts_lc", 2),
				(_, true, true, _) => (b, a, "pts_lc", 2),
				(.., true, true) if a != b => (a, b, "pts_cc", 2),
				(true, ..) if conic(b) => (a, b, "pts_lgco", 2),
				(_, true, ..) if conic(a) => (b, a, "pts_lgco", 2),
				(_, _, true, _) if conic(b) => (a, b, "pts_cgco", 4),
				(.., true) if conic(a) => (b, a, "pts_cgco", 4),
				_ if conic(a) && conic(b) && a != b => (a, b, "pts_gcogco", 4),
				_ => {
					return Err(invalid(
						"Intersection Point(s) takes lines, circles, conics, axes and functions' graphs",
					));
				}
			};
			if seq.is_empty() {
				let ctor = format!("<{p}:point_ll></{p}:point_ll>");
				let body = point_xml(&p, next, &[first, second], &ctor, found[0]);
				return append(objs_mut(w, ns)?, ns, &body);
			}
			let mut crossings: Vec<Pt> = if first == a {
				found
			} else {
				at(first)
					.zip(at(second))
					.map(|(a, b)| fig.crossings(a, b))
					.unwrap_or_default()
			};
			if is_placed_sequence(seq) {
				// The unused points of a conic's crossings have no place.
				crossings.resize(count, Pt::new(0.0, 0.0));
			} else if crossings.len() != count {
				return Err(invalid("the objects do not cross"));
			}
			let mut body = format!(
				"<{p}:sequence><{p}:id>{next}</{p}:id>{par}<{p}:{seq}></{p}:{seq}><{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>\
				{t}</{p}:sequence>",
				par = par_xml(&p, &[first, second]),
				t = tail(&p),
			);
			for (i, q) in crossings.into_iter().enumerate() {
				let ctor = format!("<{p}:obj_seq><{p}:i>{i}</{p}:i></{p}:obj_seq>");
				body += &point_xml(&p, next + 1 + i as u32, &[next], &ctor, q);
			}
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::Transform {
			kind,
			of,
			by,
			value,
			at,
		} => {
			let class = |id: u32| page.objects.iter().find(|o| o.id == id).map(|o| o.class.as_str());
			let fits = class(of).is_some_and(|c| Takes::Image.fits(c))
				&& class(by).is_some_and(|c| kind.by().fits(c))
				&& of != by
				&& value.is_some() == kind.valued();
			let fig_id = |id: u32| ti.iter().position(|&t| t == id);
			let mut fig = fig;
			let shape = fig_id(of)
				.zip(fig_id(by))
				.filter(|_| fits)
				.and_then(|(o, b)| {
					fig.add(Def::Image {
						of: o,
						by: kind.map(b, value.unwrap_or(0.0), page.angle),
					})
					.ok()
				})
				.and_then(|i| fig.shapes()[i].clone())
				.ok_or_else(|| invalid(format!("{} cannot be applied to these objects", kind.title())))?;
			let mut body = String::new();
			let mut id = next;
			let mut parents = vec![of];
			if let Some(v) = value {
				let at = finite(at).ok_or_else(|| invalid("a value needs a finite place"))?;
				body += &typed_number(&page, &p, id, axes, v, at);
				parents.push(id);
				id += 2;
			}
			parents.push(by);
			let ctor = format!("<{p}:{c}></{p}:{c}>", c = kind.ctor());
			let par = par_xml(&p, &parents);
			let t = tail(&p);
			// Segment and circle images carry their ends or centre as points of their own (`stat` 64).
			let part = |k: u32, ctor: String, q: Pt| {
				point_xml(&p, id + 1 + k, &[id], &ctor, q)
					.replace(&format!("<{p}:stat>0</{p}:stat>"), &format!("<{p}:stat>64</{p}:stat>"))
			};
			match shape {
				Shape::Point(q) => body += &point_xml(&p, id, &parents, &ctor, q),
				// shortcut: run 4 saw a segment's image; a vector's is written as a segment's, a line's and a ray's
				// without end points (TI's forms not seen).
				Shape::Segment(a, b) | Shape::Vector(a, b) | Shape::Line(a, b) | Shape::Ray(a, b) => {
					let class = class(of).unwrap_or("segment");
					let smart = u8::from(matches!(shape, Shape::Line(..) | Shape::Ray(..)));
					body += &format!(
						"<{p}:{class}><{p}:id>{id}</{p}:id>{par}{ctor}<{p}:smrt>{smart}</{p}:smrt><{p}:sm1>\u{2212}6</{p}:sm1>\
						<{p}:sm2>6</{p}:sm2><{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:acst>0</{p}:acst><{p}:apst>0</{p}:apst>\
						<{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:ales>0</{p}:ales><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>\
						{t}</{p}:{class}>"
					);
					if smart == 0 {
						for (k, q) in [(0, a), (1, b)] {
							body += &part(k, format!("<{p}:vx_subl><{p}:i>{k}</{p}:i></{p}:vx_subl>"), q);
						}
					}
				}
				// No tool takes a hyperbola's image.
				Shape::Curve(_) => return Err(invalid(format!("{} cannot map a hyperbola", kind.title()))),
				Shape::Arc { .. } => {
					body += &format!(
						"<{p}:circle_arc><{p}:id>{id}</{p}:id>{par}{ctor}<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:apst>0</{p}:apst>\
						<{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:circle_arc>"
					);
				}
				Shape::Circle { centre, .. } => {
					body += &format!(
						"<{p}:circle><{p}:id>{id}</{p}:id>{par}{ctor}<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:afco>{NO_FILL}</{p}:afco>\
						<{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:aces>0</{p}:aces><{p}:lbl></{p}:lbl>\
						<{p}:stat>0</{p}:stat>{t}</{p}:circle>"
					);
					body += &part(0, format!("<{p}:center_c></{p}:center_c>"), centre);
				}
				// A triangle's or polygon's image has its class and its corners from 0 (run 5).
				Shape::Polygon(corners) => {
					if u32::try_from(corners.len())
						.ok()
						.and_then(|k| id.checked_add(k))
						.is_none()
					{
						return Err(invalid("the page has no free object id"));
					}
					let class = class(of).unwrap_or("polygon");
					body += &format!(
						"<{p}:{class}><{p}:id>{id}</{p}:id>{par}{ctor}<{p}:alco>{LINE_COLOUR}</{p}:alco>\
						<{p}:afco>{NO_FILL}</{p}:afco><{p}:apst>0</{p}:apst><{p}:avst>0</{p}:avst><{p}:apth>0</{p}:apth>\
						<{p}:asho>1</{p}:asho><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:{class}>"
					);
					for (k, q) in (0..).zip(corners) {
						body += &part(k, format!("<{p}:vx_pol><{p}:i>{k}</{p}:i></{p}:vx_pol>"), q);
					}
				}
			}
			append(objs_mut(w, ns)?, ns, &body)?;
			// A named point's image takes its name and a prime, as TI writes it: `A '`.
			match page
				.objects
				.iter()
				.find(|o| o.id == of && o.class == "point")
				.and_then(|o| o.name.clone())
			{
				Some(name) => apply(
					root,
					path,
					ns,
					GeometryEdit::Rename {
						id,
						name: format!("{name} '"),
					},
					settings,
				),
				None => Ok(()),
			}
		}
		GeometryEdit::AddRectangle { a, b, at } => {
			let corner = |id: u32| match shape_of(id) {
				Some(Shape::Point(q)) if page.objects.iter().any(|o| o.id == id && o.class == "point") => Some(q),
				_ => None,
			};
			let (pa, pb) = corner(a)
				.zip(corner(b))
				.filter(|_| a != b)
				.ok_or_else(|| invalid("a rectangle needs two points"))?;
			let at = finite(at).ok_or_else(|| invalid("a rectangle needs a finite corner"))?;
			let u = (pb - pa)
				.unit()
				.ok_or_else(|| invalid("a rectangle needs two points apart"))?
				.perp();
			let d = (at - pa).dot(u);
			if d.abs() <= 1e-9 {
				return Err(invalid("a rectangle needs a height"));
			}
			let h = u * d;
			let mut body = format!(
				"<{p}:polygon><{p}:id>{next}</{p}:id>{par}<{p}:rect_pp><{p}:d>{d}</{p}:d><{p}:ux>{ux}</{p}:ux><{p}:uy>{uy}</{p}:uy>\
				</{p}:rect_pp><{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:afco>{NO_FILL}</{p}:afco><{p}:apst>0</{p}:apst>\
				<{p}:avst>0</{p}:avst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>\
				{t}</{p}:polygon>",
				par = par_xml(&p, &[a, b]),
				d = n(d / page.reach()),
				ux = n(u.x),
				uy = n(u.y),
				t = tail(&p),
			);
			// Corners 2 and 3 are points of their own (`stat` 64: made by the rectangle).
			for (k, q) in [(2u32, pb + h), (3, pa + h)] {
				let ctor = format!("<{p}:vx_pol><{p}:i>{k}</{p}:i></{p}:vx_pol>");
				body += &point_xml(&p, next + k - 1, &[next], &ctor, q)
					.replace(&format!("<{p}:stat>0</{p}:stat>"), &format!("<{p}:stat>64</{p}:stat>"));
			}
			append(objs_mut(w, ns)?, ns, &body)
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
				r = n(radius / page.reach()),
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
			// TI shows a line as far as the click, at least 6 units.
			let (class, sm2) = (if ray { "ray" } else { "line" }, a.dist(to).max(6.0));
			let body = format!(
				"<{p}:{class}><{p}:id>{next}</{p}:id><{p}:par>{from} </{p}:par><{p}:{class}_p><{p}:ux>{ux}</{p}:ux>\
				<{p}:uy>{uy}</{p}:uy></{p}:{class}_p><{p}:smrt>1</{p}:smrt><{p}:sm1>{NEW_START}</{p}:sm1><{p}:sm2>{sm2}</{p}:sm2>\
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
			// A flat ellipse (its point between the foci), a hyperbola through a point as far from both foci or on
			// their line, a parabola whose focus is on its directrix, or five points on two lines is no shape.
			if matches!(
				kind,
				Construct::Ellipse | Construct::Hyperbola | Construct::ParabolaLine | Construct::Conic5
			) && fig.shapes()[built].is_none()
			{
				return Err(invalid(format!("{}: no shape on these objects", kind.title())));
			}
			let (class, ctor) = kind.ti();
			let ctor_xml = format!("<{p}:{ctor}></{p}:{ctor}>");
			if class == "point" {
				let Some(Shape::Point(at)) = fig.shapes()[built] else {
					return Err(invalid(format!("{} has no position here", kind.title())));
				};
				return append(objs_mut(w, ns)?, ns, &point_xml(&p, next, &parents, &ctor_xml, at));
			}
			let straight = |smart: u8| {
				let end = if smart == 1 { NEW_END } else { "6" };
				format!(
					"<{p}:smrt>{smart}</{p}:smrt><{p}:sm1>\u{2212}{end}</{p}:sm1><{p}:sm2>{end}</{p}:sm2>\
					<{p}:alco>{LINE_COLOUR}</{p}:alco>\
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
				"circle_arc" => format!(
					"<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho>"
				),
				// As TI 6.3 writes an ellipse, a hyperbola and a parabola (run 9).
				"geoellipse" | "geohyperbola" | "geoparabola" | "geogenericconic" => format!(
					"<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:afco>{NO_FILL}</{p}:afco><{p}:apst>0</{p}:apst>\
					<{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho>"
				),
				// TI keeps a constructed line's extent itself (smrt 1).
				"line" | "ray" => straight(1),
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
			let classes: Option<Vec<&str>> = of
				.iter()
				.map(|id| page.objects.iter().find(|o| o.id == *id).map(|o| o.class.as_str()))
				.collect();
			let ctor = classes.and_then(|c| kind.ctor(&c));
			let fits = ctor.is_some();
			let ellipse = ctor.is_some_and(of_ellipse);
			let distinct = of.iter().enumerate().all(|(i, id)| !of[..i].contains(id));
			let shapes: Option<Vec<Shape>> = of.iter().map(|id| shape_of(*id)).collect();
			let parents: Vec<&Shape> = shapes.iter().flatten().collect();
			let value = shapes
				.as_ref()
				.filter(|_| fits && distinct)
				.and_then(|_| kind.value(&parents, page.scale, ellipse))
				.map(|v| kind.in_unit(v, page.angle))
				.ok_or_else(|| invalid(format!("{} cannot measure these objects", kind.title())))?;
			// TI's angle text sits by the start of its mark; another goes where the user put it.
			let (t, d) = match (kind, at.and_then(finite)) {
				// shortcut: TI put a directed angle's text at `t` 1 once (run 5); the rule is not known.
				(Measurement::Angle | Measurement::DirAngle, _) => (0.0, Pt::new(-0.4, 0.0)),
				(_, Some(q)) => {
					let (t, a) = kind
						.place(&parents, q, ellipse)
						.ok_or_else(|| invalid("no place on the object"))?;
					(t, q - a)
				}
				(_, None) => (0.0, Pt::new(0.0, LINE_H)),
			};
			let corner = kind
				.anchor(&parents, t, ellipse)
				.map(|a| a + d)
				.ok_or_else(|| invalid("no place for the text"))?;
			let text = kind.text(value, &page.unit, page.digits, page.angle);
			let ctor = ctor.unwrap_or_default();
			let params = match ctor {
				"length_s" | "length_pp" => format!("<{p}:untx>0</{p}:untx><{p}:unty>0</{p}:unty>"),
				// The mark's colours, clockwise and counter-clockwise (red and green, stored as TI stores them).
				"dirangle_ppp" => {
					format!("<{p}:dira>0</{p}:dira><{p}:ckws>16646144</{p}:ckws><{p}:ctcw>98304</{p}:ctcw>")
				}
				_ => String::new(),
			};
			// TI leaves the text of two points' distance and of an ellipse's area unattached (runs 4 and 10).
			let atta = u8::from(!matches!(ctor, "length_pp" | "area_e" | "area_c5p"));
			let corner = page.inside(corner, &text);
			let first = page.objects.iter().find(|o| Some(&o.id) == of.first());
			let stored = t / first.map_or(1.0, |o| page.line_unit(o));
			let (text_par, text_ctor, place) = text_form(&page, &p, next, axes, [corner.x, corner.y]);
			let mut body = format!(
				"<{p}:number><{p}:id>{next}</{p}:id>{par}<{p}:{ctor}>{params}</{p}:{ctor}><{p}:num>{v}</{p}:num><{p}:cpr>0</{p}:cpr>\
				<{p}:anst>0</{p}:anst><{p}:apre>{d}</{p}:apre><{p}:aloc>0</{p}:aloc><{p}:asho>1</{p}:asho><{p}:acol>0</{p}:acol>\
				<{p}:tge></{p}:tge><{p}:anfc>1</{p}:anfc><{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>{tl}</{p}:number>\
				<{p}:text><{p}:id>{id}</{p}:id>{text_par}<{p}:{text_ctor}><{p}:dx>{dx}</{p}:dx><{p}:dy>{dy}</{p}:dy>\
				<{p}:t>{t}</{p}:t>{place}</{p}:{text_ctor}><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>1</{p}:deta><{p}:atta>{atta}</{p}:atta>\
				<{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y><{p}:w>{tw}</{p}:w><{p}:h>{h}</{p}:h><{p}:atco>1</{p}:atco><{p}:afon>0</{p}:afon>\
				<{p}:asho>1</{p}:asho><{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr>\
				<{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tl}</{p}:text>",
				par = par_xml(&p, &of),
				d = stored_digits(page.digits),
				v = n(value),
				id = next + 1,
				dx = n(d.x),
				dy = n(d.y),
				t = n(stored),
				chrs = xml::escape(&format!("1 1 1 0 0 1 {text}\n")),
				x = n(corner.x),
				y = n(corner.y),
				tw = n(text_width(&text)),
				h = n(LINE_H),
				tl = tail(&p),
			);
			// The mark: an angle's (`apst` 1), a directed angle's green with an arrow (run 5).
			let mark = match kind {
				Measurement::Angle => Some(("arcofa", LINE_COLOUR, 1)),
				Measurement::DirAngle => Some(("dirangle_ca", 98_304, 0)),
				_ => None,
			};
			if let Some((mark, colour, style)) = mark {
				body += &format!(
					"<{p}:circle_arc><{p}:id>{id}</{p}:id><{p}:par>{next} </{p}:par><{p}:{mark}></{p}:{mark}>\
					<{p}:alco>{colour}</{p}:alco><{p}:apst>{style}</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho>\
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
				let held = page
					.objects
					.iter()
					.find(|o| o.id == id && POINTS.contains(&o.constructor.as_str()))
					.map(FigObject::held);
				let to = match (held, shape_of(id)) {
					(Some([false, false]), _) => Some(at),
					(Some([x, y]), Some(Shape::Point(q))) if !(x && y) => {
						Some(Pt::new(if x { q.x } else { at.x }, if y { q.y } else { at.y }))
					}
					_ => None,
				};
				if !to.is_some_and(|to| fig.move_point(i, to)) {
					return Err(invalid(format!("object {id} cannot be moved")));
				}
			}
			write_positions(objs_mut(w, ns)?, ns, &page, &fig, &ti);
			Ok(())
		}
		GeometryEdit::Extent { id, extent } => {
			if !page.objects.iter().any(|o| o.id == id && o.extent.is_some()) {
				return Err(invalid(format!("no line or ray {id}")));
			}
			if finite(extent).is_none_or(|e| e.x >= e.y) {
				return Err(invalid("a line needs two different ends"));
			}
			let e = object_mut(objs_mut(w, ns)?, ns, id).ok_or_else(|| invalid(format!("no object {id}")))?;
			// Not the numbers that `mend_lines` takes for those of versions 1.0.x.
			match extent {
				[0.0, _] => set_text(e, ns, "sm1", extent::NEW_START),
				_ => set_number(e, ns, "sm1", extent[0]),
			}
			match extent {
				[-6.0, 6.0] => set_text(e, ns, "sm2", extent::NEW_END),
				_ => set_number(e, ns, "sm2", extent[1]),
			}
			set_text(e, ns, "smrt", "1");
			Ok(())
		}
		GeometryEdit::MoveText { id, by } => {
			let by = finite(by).ok_or_else(|| invalid("a text needs a finite place"))?;
			let text = page.objects.iter().find(|o| o.id == id);
			let (o, stored) = text
				.filter(|o| matches!(o.class.as_str(), "label" | "text"))
				.and_then(|o| Some((o, o.at?)))
				.ok_or_else(|| invalid(format!("no text {id}")))?;
			// The new corner, and what it adds to the distance from the object.
			let (to, more) = match page.text_places(&fig.shapes(), &ti).remove(&id) {
				Some((text, at, true)) => {
					let to = page.inside(at, &text) + by;
					(to, to - at)
				}
				Some((_, at, false)) => (at + by, by),
				None => (Pt::new(stored[0], stored[1]) + by, by),
			};
			let e = object_mut(objs_mut(w, ns)?, ns, id).ok_or_else(|| invalid(format!("no text {id}")))?;
			set_number(e, ns, "x", to.x);
			set_number(e, ns, "y", to.y);
			if let Some((k, _)) = ns.find(e, &o.constructor)
				&& let Some(c) = e.children[k].as_element_mut()
			{
				if let (Some(dx), Some(dy)) = (o.param("dx"), o.param("dy")) {
					set_number(c, ns, "dx", dx + more.x);
					set_number(c, ns, "dy", dy + more.y);
				}
				if o.param("px").is_some() {
					let [px, py] = page.to_graph([to.x, to.y]);
					set_number(c, ns, "px", px);
					set_number(c, ns, "py", py);
				}
			}
			Ok(())
		}
		GeometryEdit::Rename { id, name } => labels::rename(w, ns, &page, (&fig, &ti), (id, next), &name, None),
		GeometryEdit::Label { id, name, at } => {
			let at = finite(at).ok_or_else(|| invalid("a label needs a finite place"))?;
			labels::rename(w, ns, &page, (&fig, &ti), (id, next), &name, Some(at))
		}
		GeometryEdit::AddRegularPolygon {
			centre,
			vertex,
			sides,
			step,
		} => {
			let fig_id = |id: u32| {
				ti.iter()
					.position(|&t| t == id)
					.filter(|_| page.objects.iter().any(|o| o.id == id && o.class == "point"))
			};
			let mut fig = fig;
			let corners = fig_id(centre)
				.zip(fig_id(vertex))
				.filter(|_| (3..=1000).contains(&sides) && (1..sides.div_ceil(2)).contains(&step))
				.filter(|_| next.checked_add(sides).is_some())
				.and_then(|(c, v)| {
					fig.add(Def::RegularPolygon {
						centre: c,
						vertex: v,
						sides,
						step,
					})
					.ok()
				})
				.and_then(|i| match fig.shapes()[i].clone() {
					Some(Shape::Polygon(v)) => Some(v),
					_ => None,
				})
				.ok_or_else(|| {
					invalid("Regular Polygon takes a centre, a corner, 3 to 1000 sides and a step below half of them")
				})?;
			// Run 4: `s` sides, `r` the star's step (run 5); the given corner is corner 0, the others `vx_pol` points.
			let mut body = format!(
				"<{p}:polygon><{p}:id>{next}</{p}:id>{par}<{p}:pol_reg><{p}:s>{sides}</{p}:s><{p}:r>{step}</{p}:r></{p}:pol_reg>\
				<{p}:alco>{LINE_COLOUR}</{p}:alco><{p}:afco>{NO_FILL}</{p}:afco><{p}:apst>0</{p}:apst><{p}:avst>0</{p}:avst>\
				<{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:polygon>",
				par = par_xml(&p, &[centre, vertex]),
				t = tail(&p),
			);
			for (k, q) in (0..).zip(corners).skip(1) {
				body += &point_xml(
					&p,
					next + k,
					&[next],
					&format!("<{p}:vx_pol><{p}:i>{k}</{p}:i></{p}:vx_pol>"),
					q,
				)
				.replace(&format!("<{p}:stat>0</{p}:stat>"), &format!("<{p}:stat>64</{p}:stat>"));
			}
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::AddLocus { traced, driver } => {
			let fig_id = |id: u32| ti.iter().position(|&t| t == id);
			let mut fig = fig;
			fig_id(driver)
				.zip(fig_id(traced))
				.and_then(|(d, t)| fig.add(Def::Locus { driver: d, traced: t }).ok())
				.filter(|&i| fig.shapes()[i].is_some())
				.ok_or_else(|| invalid("Locus takes an object built on a point of another object, then that point"))?;
			let class = |id: u32| page.objects.iter().find(|o| o.id == id);
			let path = class(driver).and_then(|o| o.parents.first().copied());
			if let (Some(path), Some(false)) = (path, class(traced).map(|o| o.class == "point")) {
				// Run 22: the copies of an object, with the driving point's path as the third parent.
				let body = format!(
					"<{p}:locus><{p}:id>{next}</{p}:id>{par}<{p}:locus_o></{p}:locus_o><{p}:alco>65536</{p}:alco>\
					<{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho><{p}:lbl></{p}:lbl><{p}:stat>1024</{p}:stat>\
					{t}</{p}:locus>",
					par = par_xml(&p, &[driver, traced, path]),
					t = tail(&p),
				);
				return append(objs_mut(w, ns)?, ns, &body);
			}
			// Run 3: `par` the driving point first, 40 places, `stat` 1024.
			let body = format!(
				"<{p}:polyline><{p}:id>{next}</{p}:id>{par}<{p}:locus_pt><{p}:step>0</{p}:step><{p}:nmpt>{n}</{p}:nmpt>\
				</{p}:locus_pt><{p}:alco>0</{p}:alco><{p}:apst>0</{p}:apst><{p}:apth>0</{p}:apth><{p}:asho>1</{p}:asho>\
				<{p}:adsc>0</{p}:adsc><{p}:adst>2</{p}:adst><{p}:ansy>2</{p}:ansy><{p}:lbl></{p}:lbl><{p}:stat>1024</{p}:stat>\
				{t}</{p}:polyline>",
				par = par_xml(&p, &[driver, traced]),
				n = nspire_geo::LOCUS_POINTS,
				t = tail(&p),
			);
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::AddText { at, text } => {
			let at = finite(at).ok_or_else(|| invalid("a text needs a finite place"))?;
			if text.trim().is_empty() || text.chars().any(char::is_control) {
				return Err(invalid("a text is one line that is not empty"));
			}
			// Run 3: `chrs` type 2, unattached; run 14: on a page in graph units with its place there.
			let (par, ctor, place) = on_page(at, &[axes]);
			let par = if page.graphing { par } else { String::new() };
			let body = format!(
				"<{p}:text><{p}:id>{next}</{p}:id>{par}<{p}:{ctor}><{p}:dx>0</{p}:dx><{p}:dy>0</{p}:dy><{p}:t>0</{p}:t>\
				{place}</{p}:{ctor}><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>1</{p}:deta><{p}:atta>0</{p}:atta><{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y>\
				<{p}:w>{w}</{p}:w><{p}:h>{h}</{p}:h><{p}:atco>1</{p}:atco><{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho>\
				<{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb>\
				<{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:text>",
				chrs = xml::escape(&format!("1 1 2 0 0 0 {text}\n")),
				x = n(at.x),
				y = n(at.y),
				w = n(text_width(&text)),
				h = n(LINE_H),
				t = tail(&p),
			);
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::AddCoordinates { of, at } => {
			let at = finite(at).ok_or_else(|| invalid("a text needs a finite place"))?;
			let wrong = || invalid("Coordinates and Equations takes a point or a line of a page with axes");
			let shape = shape_of(of)
				.filter(|_| page.graphing || page.analytic)
				.ok_or_else(wrong)?;
			let body = match (&shape, class_of(of)) {
				(Shape::Point(q), _) => {
					analytic::coordinates_xml(&page, &p, axes, [of, next], Some(*q), ["", ""], at - *q)
				}
				(s, Some(c)) if Takes::Straight.fits(c) => {
					let (t, q) = s.project(at).ok_or_else(wrong)?;
					let (a, b, ..) = s.linear().ok_or_else(wrong)?;
					let line = page.objects.iter().find(|o| o.id == of).ok_or_else(wrong)?;
					let t = t / page.line_unit(line);
					analytic::equation_xml(&page, &p, [axes, of, next], (t, q), [a, b], at - q).ok_or_else(wrong)?
				}
				_ => return Err(wrong()),
			};
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::Pan(to) => {
			let to = finite(to).ok_or_else(|| invalid("a view needs a finite place"))?;
			let (i, _) = ns
				.find(w, "fig")
				.ok_or_else(|| structure("Geometry page without gg:fig"))?;
			let fig = w.children[i].as_element_mut().ok_or_else(|| structure("gg:fig"))?;
			if ns.find(fig, "vpx").is_none() || ns.find(fig, "vpy").is_none() {
				return Err(invalid("the page keeps no view"));
			}
			set_text(fig, ns, "vpx", &n(to.x));
			set_text(fig, ns, "vpy", &n(to.y));
			Ok(())
		}
		GeometryEdit::Show { id, shown } => {
			let e = object_mut(objs_mut(w, ns)?, ns, id).ok_or_else(|| invalid(format!("no object {id}")))?;
			if ns.find(e, "asho").is_none() {
				return Err(invalid(format!("object {id} cannot be hidden")));
			}
			set_text(e, ns, "asho", if shown { "1" } else { "0" });
			Ok(())
		}
		GeometryEdit::Calculate { text, values, at } => {
			let at = finite(at).ok_or_else(|| invalid("a result needs a finite place"))?;
			let numbers: Option<Vec<f64>> = values
				.iter()
				.map(|v| {
					let number = || page.objects.iter().find(|o| o.id == *v && o.class == "number")?.value;
					page.typed_number(*v).or_else(number)
				})
				.collect();
			let (values, typed, next) = calculate::typed_numbers(&p, &page, &values, next)?;
			let expr = page.free_text(text);
			let (names, value) = expr
				.zip(numbers)
				.and_then(|(e, v)| {
					let e = page.known.read(e).filter(|e| e.asked().count() == v.len())?;
					let value = page.known.value(&e, e.asked(), &v)?;
					Some((e.names, value))
				})
				.ok_or_else(|| invalid("Calculate takes an expression and a number for each of its variables"))?;
			let expr = xml::escape(expr.unwrap_or_default());
			let types: String = names
				.iter()
				.map(|(_, known)| if *known { "1 " } else { "0 " })
				.collect();
			// TI marks a result that reads the document.
			let stat = if types.contains('1') { 8208 } else { 16 };
			let shown = float(value, page.digits);
			let mut parents = vec![next];
			parents.extend(&values);
			let of = [next + 2, axes];
			let (text_par, ctor, place) = on_page(at, if page.graphing { &of } else { &of[..1] });
			// Run 6: the expression, its link to the text, the result and the result's text.
			let body = format!(
				"{typed}<{p}:expression><{p}:id>{next}</{p}:id><{p}:r_expr></{p}:r_expr><{p}:expr>{expr}</{p}:expr><{p}:prms></{p}:prms>\
				<{p}:xtpe>6</{p}:xtpe><{p}:acol>{POINT_COLOUR}</{p}:acol><{p}:relv>{expr}</{p}:relv><{p}:lbl></{p}:lbl>\
				<{p}:stat>73744</{p}:stat>{tl}</{p}:expression>\
				<{p}:text_ref><{p}:id>{r}</{p}:id><{p}:par>{text} {next} </{p}:par><{p}:r_textref></{p}:r_textref><{p}:tid>1</{p}:tid>\
				<{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{tl}</{p}:text_ref>\
				<{p}:number><{p}:id>{c}</{p}:id>{par}<{p}:calc><{p}:vars>{vars}</{p}:vars><{p}:type>{types}</{p}:type>\
				<{p}:iobj>{iobj}</{p}:iobj><{p}:varl></{p}:varl><{p}:isgm>1</{p}:isgm></{p}:calc><{p}:num>{v}</{p}:num>\
				<{p}:cpr>0</{p}:cpr><{p}:anst>0</{p}:anst><{p}:apre>{d}</{p}:apre><{p}:aloc>0</{p}:aloc><{p}:asho>1</{p}:asho>\
				<{p}:acol>0</{p}:acol><{p}:tge></{p}:tge><{p}:anfc>1</{p}:anfc><{p}:lbl></{p}:lbl><{p}:stat>{stat}</{p}:stat>{tl}</{p}:number>\
				<{p}:text><{p}:id>{tid}</{p}:id>{text_par}<{p}:{ctor}><{p}:dx>0</{p}:dx><{p}:dy>0</{p}:dy><{p}:t>0</{p}:t>\
				{place}</{p}:{ctor}><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>1</{p}:deta><{p}:atta>1</{p}:atta><{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y>\
				<{p}:w>{w}</{p}:w><{p}:h>{h}</{p}:h><{p}:atco>1</{p}:atco><{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho><{p}:ldis>0</{p}:ldis>\
				<{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl>\
				<{p}:stat>0</{p}:stat>{tl}</{p}:text>",
				r = next + 1,
				c = next + 2,
				tid = next + 3,
				par = par_xml(&p, &parents),
				vars = xml::escape(&names.iter().map(|(n, _)| format!("{n} ")).collect::<String>()),
				iobj = (1..=values.len()).map(|i| format!("{i} ")).collect::<String>(),
				d = stored_digits(page.digits),
				v = n(value),
				chrs = xml::escape(&format!("1 1 1 0 0 1 {shown}\n")),
				x = n(at.x),
				y = n(at.y),
				w = n(text_width(&shown)),
				h = n(LINE_H),
				tl = tail(&p),
			);
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::Settings { digits, angle } => {
			let least = u8::from(!matches!(digits, DisplayDigits::Fix(_)));
			if !(least..=12).contains(&stored_digits(digits)) || !(1..=3).contains(&angle) {
				return Err(invalid(
					"Display Digits is Float 1 to 12 or Fix 0 to 12, Geometry Angle 1 to 3",
				));
			}
			// Angles on a Graphs page do not follow Geometry Angle.
			let angle = if page.graphing { page.angle } else { angle };
			set_digits(w, ns, &page, (&fig, &ti), (digits, angle), None)
		}
		GeometryEdit::Store { id, name } => store::name(w, ns, &page, (id, next), &name, (&vars, settings)),
		GeometryEdit::Convert { id } => {
			let free = |o: &&FigObject| o.id == id && analytic::is_free_text(o);
			let o = page.objects.iter().find(free);
			let o = o.ok_or_else(|| invalid("only a text on no object is converted"))?;
			let e = object_mut(objs_mut(w, ns)?, ns, id).ok_or_else(|| invalid(format!("no object {id}")))?;
			let (form, _) = ns.find(e, &o.constructor).ok_or_else(|| structure("text"))?;
			let Some(c) = e.children[form].as_element_mut() else {
				return Err(structure("text"));
			};
			if o.constructor == "an_text_" {
				c.name = format!("{p}:text_");
				c.children
					.retain(|n| !(n.as_element()).is_some_and(|c| matches!(c.local_name(), "px" | "py")));
				if let Some((par, _)) = ns.find(e, "par") {
					e.children.remove(par);
				}
				// The window can have moved since the text was stored.
				if let Some(at) = page.kept_place(o) {
					set_number(e, ns, "x", at.x);
					set_number(e, ns, "y", at.y);
				}
				return Ok(());
			}
			let place = page.to_graph(o.at.ok_or_else(|| invalid("the text has no place"))?);
			let field = |name: &str, text: &str| {
				let mut c = Element::new(&format!("{p}:{name}"));
				c.set_text(text);
				Node::Element(c)
			};
			c.name = format!("{p}:an_text_");
			c.children
				.extend([field("px", &n(place[0])), field("py", &n(place[1]))]);
			e.children.insert(form, field("par", &format!("{axes} ")));
			Ok(())
		}
		edit @ (GeometryEdit::Attach { .. } | GeometryEdit::Detach { .. }) => {
			attach::change(root, path, ns, edit, settings)
		}
		GeometryEdit::Link { id, name } => store::link(root, path, ns, (id, next), &name, settings),
		GeometryEdit::Pin { id: Some(id), on } => pin::pin_object(w, ns, id, on),
		GeometryEdit::Pin { id: None, on } => pin::pin_page(w, ns, pin::PLANE, on),
		GeometryEdit::Colour { of, name, fill } => {
			let colour = if fill && name == "None" {
				NO_FILL
			} else {
				super::graphs::object_colour(&name, fill).ok_or_else(|| invalid(format!("no colour {name}")))?
			};
			let keys: &[&str] = if fill { &["afco"] } else { &["alco", "acol", "atco"] };
			let objs = objs_mut(w, ns)?;
			let mut coloured = false;
			for id in of {
				let Some(e) = object_mut(objs, ns, id) else { continue };
				for key in keys {
					if ns.find(e, key).is_some() {
						set_text(e, ns, key, &colour.to_string());
						coloured = true;
					}
				}
			}
			if !coloured {
				return Err(invalid("these objects have no such colour"));
			}
			Ok(())
		}
		GeometryEdit::Attributes { id, values } if page.takes_digits(id) => {
			let &[("apre", own)] = values.as_slice() else {
				return Err(invalid("a measurement has its digits only"));
			};
			let digits = match own {
				0 => page.digits,
				1..=12 => DisplayDigits::FloatN(own as u8),
				_ => return Err(invalid("Display Digits is Float 1 to 12")),
			};
			set_digits(w, ns, &page, (&fig, &ti), (digits, page.angle), Some(id))?;
			let e = object_mut(objs_mut(w, ns)?, ns, id).ok_or_else(|| invalid(format!("no object {id}")))?;
			set_text(e, ns, "cpr", if own == 0 { "0" } else { "1" });
			Ok(())
		}
		GeometryEdit::Attributes { id, values } => {
			let marked = |o: &FigObject| matches!(o.constructor.as_str(), "arcofa" | "dirangle_ca");
			if !page
				.objects
				.iter()
				.any(|o| o.id == id && (o.class == "point" || Takes::Lined.fits(&o.class)) && !marked(o))
			{
				return Err(invalid("Attributes is for points, lines, circles, arcs and shapes"));
			}
			super::graphs::set_attributes(w, ns, id, &values, None)
		}
		GeometryEdit::Transfer { value, on, from } => {
			let fig_id = |id: u32| ti.iter().position(|&t| t == id);
			let object = |id: u32| page.objects.iter().find(|o| o.id == id);
			let (number, v, id, mut body) = match value {
				TransferValue::Number(id) => {
					let number = object(id).filter(|o| o.class == "number");
					(number, number.and_then(|n| n.value), id, String::new())
				}
				TransferValue::Typed { value, at } => {
					let at = finite(at).ok_or_else(|| invalid("a value needs a finite place"))?;
					let v = Some(value).filter(|v| v.is_finite());
					(None, v, next, typed_number(&page, &p, next, axes, value, at))
				}
			};
			let shapes = fig.shapes();
			let shape = |id: u32| shapes.get(fig_id(id)?)?.as_ref();
			// A circle or polygon needs the point on it where the length starts.
			let starts = match (shape(on), from.map(shape)) {
				(Some(round @ (Shape::Circle { .. } | Shape::Polygon(_))), from) => {
					matches!(from, Some(Some(Shape::Point(q))) if round.distance(*q) < 1e-6)
				}
				(_, from) => from.is_none(),
			};
			let made = (|| {
				let on = object(on).filter(|_| starts)?;
				let ctor = transfer_ctor(&on.class)?;
				let from = from.and_then(fig_id);
				let mut fig = fig.clone();
				let i = fig
					.add(page.transfer(on, fig_id(on.id)?, from, v?, number, fig_id)?)
					.ok()?;
				match fig.shapes()[i] {
					Some(Shape::Point(q)) => Some((ctor, q)),
					_ => None,
				}
			})();
			let (ctor, at) = made.ok_or_else(|| {
				invalid("Measurement transfer takes a value, then a ray, vector, axis, circle or polygon")
			})?;
			let parents: Vec<u32> = [Some(on), from, Some(id)].into_iter().flatten().collect();
			let ctor = format!("<{p}:{ctor}></{p}:{ctor}>");
			let point = if body.is_empty() { next } else { next + 2 };
			body += &point_xml(&p, point, &parents, &ctor, at);
			append(objs_mut(w, ns)?, ns, &body)
		}
		GeometryEdit::ScaleBar(shown) => show_tool(w, ns, "ToolScale", shown),
		GeometryEdit::Graphing(on) => {
			if on == page.graphing {
				return Err(invalid("the page shows this view"));
			}
			// Places on a new page of each view, from the page's visible top left corner.
			let [x, y] = page.view.unwrap_or([5400.0 / 159.0, 9528.0 / 159.0]);
			let surface = if on {
				[x, y + 16.0 / 159.0 - 64.0 / 3.0, 32.0, 64.0 / 3.0]
			} else {
				[x + 4.0, y - 2528.0 / 159.0, 9.6, 7.104]
			};
			show_tool(w, ns, "ToolGrapher", on)?;
			show_tool(w, ns, "ToolScale", !on)?;
			let fig = child_mut(w, ns, "fig")
				.filter(|f| ns.find(f, "mode").is_some())
				.ok_or_else(|| structure("Geometry page without gg:fig/gg:mode"))?;
			set_text(fig, ns, "mode", if on { "1" } else { "2" });
			let system = object_mut(objs_mut(w, ns)?, ns, axes).ok_or_else(|| structure("axes_system"))?;
			for (k, v) in ["srfx", "srfy", "srfw", "srfh"].into_iter().zip(surface) {
				set_text(system, ns, k, &n(v));
			}
			set_text(system, ns, "fsmo", if on { "0" } else { "1" });
			set_window(w, ns, page.frame.win)?;
			let page = load(w, ns, &vars, settings);
			let (fig, ti) = page.figure();
			write_positions(objs_mut(w, ns)?, ns, &page, &fig, &ti);
			Ok(())
		}
		GeometryEdit::AnalyticWindow(shown) => {
			if shown == page.analytic {
				return Err(invalid(if shown {
					"the analytic window shows"
				} else {
					"the analytic window is hidden"
				}));
			}
			// The text of the end value `axisval` `ty` 3 (the window's lowest y).
			let ymin = page
				.objects
				.iter()
				.find(|o| o.constructor == "axisval" && o.param("ty") == Some(3.0));
			let text = ymin.and_then(|n| {
				page.objects
					.iter()
					.find(|o| o.constructor == "text_" && o.parents == [n.id])
			});
			let step = if shown { -16.0 } else { 16.0 } / 159.0;
			let moved = text.and_then(|t| Some((t.id, t.at?[1] + step)));
			show_tool(w, ns, "ToolGrapher", shown)?;
			let fig = child_mut(w, ns, "fig")
				.filter(|f| ns.find(f, "mode").is_some())
				.ok_or_else(|| structure("Geometry page without gg:fig/gg:mode"))?;
			set_text(fig, ns, "mode", if shown { "0" } else { "2" });
			if let Some((id, y)) = moved
				&& let Some(t) = object_mut(objs_mut(w, ns)?, ns, id)
			{
				set_text(t, ns, "y", &n(y));
			}
			Ok(())
		}
		edit @ (GeometryEdit::Delete(_) | GeometryEdit::DeleteAll) => {
			// Delete All keeps the hidden analytic window: its objects, axis names, axis numbers and their texts.
			let frame: HashSet<u32> = page
				.objects
				.iter()
				.filter(|o| {
					ANALYTIC.contains(&o.class.as_str())
						|| matches!(o.constructor.as_str(), "lbl_a" | "axisval" | "axistic")
				})
				.map(|o| o.id)
				.collect();
			let ids: HashSet<u32> = match edit {
				GeometryEdit::Delete(ids) => ids.into_iter().collect(),
				_ => page
					.objects
					.iter()
					.filter(|o| {
						!frame.contains(&o.id)
							&& !(o.constructor == "text_"
								&& !o.parents.is_empty()
								&& o.parents.iter().all(|p| frame.contains(p)))
					})
					.map(|o| o.id)
					.collect(),
			};
			// A measurement's or coordinates' text goes with the numbers it shows.
			let shown = |o: &FigObject| is_text(&o.constructor) && ids.contains(&o.id);
			let numbers: Vec<u32> = page
				.objects
				.iter()
				.filter(|o| shown(o))
				.flat_map(|o| &o.parents)
				.filter(|&&p| page.objects.iter().any(|o| o.id == p && o.class == "number"))
				.copied()
				.collect();
			let names: Vec<u32> = page
				.objects
				.iter()
				.filter(|o| o.is_name() && ids.contains(&o.id))
				.filter_map(|o| o.parents.first().copied())
				.collect();
			let ids: HashSet<u32> = ids.iter().copied().chain(numbers).collect();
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
			for point in names {
				if let Some(e) = object_mut(objs, ns, point) {
					set_text(e, ns, "lbl", "");
				}
			}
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

/// The point of graph `g` at the x of `q`, a place on it, and that x in graph units.
fn on_graph(page: &Geometry, g: &Graph, q: Pt) -> Result<(f64, Pt), Error> {
	let q = g.at(q.x).ok_or_else(|| invalid("the graph has no point there"))?;
	Ok((page.to_graph([q.x, q.y])[0], q))
}

/// Writes `v` as the number in `local`, unless it stands there already but for the last digits.
fn set_number(e: &mut Element, ns: &Ns, local: &str, v: f64) {
	let stored = ns.text(e, local).and_then(|t| number(&t));
	if stored.is_none_or(|s| (s - v).abs() > 1e-12 * v.abs().max(1.0)) {
		set_text(e, ns, local, &n(v));
	}
}

/// Writes the characters of a text; the six style fields before them stay as saved.
fn set_chars(e: &mut Element, ns: &Ns, text: &str) {
	let chrs = ns.text(e, "chrs").unwrap_or_default();
	let head: Vec<&str> = chrs.splitn(7, ' ').take(6).collect();
	set_text(e, ns, "chrs", &format!("{} {text}\n", head.join(" ")));
}

/// Writes every point's position from `fig` (and a moved point's own parameters), moves the names with them, and
/// works out every measurement, coordinate and text again.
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
	let coordinates = page.coordinates(&by_ti(&shapes, ti));
	let numbers = numbers::values(&page.objects);
	let slots = page.slots();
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
			// The value asked for (`tge`) holds until the figure changes.
			if !o.value.is_some_and(|v| store::same(v, m.value)) {
				set_text(e, ns, "tge", "");
			}
			set_text(e, ns, "num", &n(m.value));
		} else if let Some(v) = numbers.get(&o.id) {
			set_number(e, ns, "num", *v);
		} else if let Some(c) = coordinates.get(&o.id) {
			set_number(e, ns, "num", c.unwrap_or(0.0));
			// A crossing's number that is not used has one digit and no colour.
			if c.is_some() != (o.precision != Some(1)) {
				let digits = if c.is_some() { stored_digits(page.digits) } else { 1 };
				set_text(e, ns, "apre", &digits.to_string());
				let colour = if c.is_some() { POINT_COLOUR } else { 0 };
				set_text(e, ns, "acol", &colour.to_string());
			}
		} else if let Some((text, q)) = texts.get(&o.id) {
			if o.parents.first().is_some_and(|p| coordinates.contains_key(p)) {
				set_text(e, ns, "chrs", &analytic::coordinate_chrs(text));
			} else if !analytic::is_free_text(o) {
				set_chars(e, ns, text);
			}
			if o.text.as_ref() != Some(text) {
				set_text(e, ns, "w", &n(text_width(text)));
			}
			set_number(e, ns, "x", q.x);
			set_number(e, ns, "y", q.y);
		} else if o.class == "point" && slots.contains_key(&o.id) && !at.contains_key(&o.id) {
			set_number(e, ns, "x", 0.0);
			set_number(e, ns, "y", 0.0);
		} else if o.class == "point"
			&& let Some(q) = at.get(&o.id)
		{
			set_number(e, ns, "x", q.x);
			set_number(e, ns, "y", q.y);
			let [x, y] = page.to_graph([q.x, q.y]);
			let vertical = o
				.parents
				.first()
				.and_then(|p| objects.get(p))
				.is_some_and(|a| a.constructor == "yaxis");
			let own: &[(&str, f64)] = match o.constructor.as_str() {
				"pton_axes" | numbers::BY_NUMBERS => &[("x", x), ("y", y)],
				"pton_g" => &[("t", x)],
				"pton_a" => &[("t", if vertical { y } else { x })],
				_ => &[],
			};
			if let Some((k, _)) = ns.find(e, &o.constructor).filter(|_| !own.is_empty())
				&& let Some(c) = e.children[k].as_element_mut()
			{
				for (key, v) in own {
					set_number(c, ns, key, *v);
				}
			}
			if let (Some(i), ctor @ ("pton_l" | "pton_c" | "pton_pol" | "pton_arc" | "pton_gco")) =
				(index.get(&o.id), o.constructor.as_str())
				&& let Some(Def::PointOn { t, .. }) = fig.get(*i)
				&& let Some((k, _)) = ns.find(e, ctor)
				&& let Some(c) = e.children[k].as_element_mut()
			{
				let on = o.parents.first().and_then(|p| objects.get(p));
				let t = t / on.map_or(1.0, |l| page.line_unit(l));
				set_number(c, ns, "t", position(ctor, t));
			}
		} else if o.constructor == "rect_pp"
			&& let Some(Some(Shape::Polygon(v))) = index.get(&o.id).map(|&i| &shapes[i])
			&& let Some(u) = v.get(1).zip(v.first()).and_then(|(b, a)| (*b - *a).unit())
			&& let Some((k, _)) = ns.find(e, "rect_pp")
			&& let Some(c) = e.children[k].as_element_mut()
		{
			// TI keeps the height's direction: the first side turned +90°.
			set_text(c, ns, "ux", &n(u.perp().x));
			set_text(c, ns, "uy", &n(u.perp().y));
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
	let settings = Settings {
		digits: FLOAT_4,
		angle: 2,
		mode: AngleMode::Radian,
		stored: AngleMode::Radian,
		name: false,
		whole: false,
	};
	assert!(apply(&mut root, [0, 0], &ns, add, settings).is_err());
}
