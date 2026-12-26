//! What a figure shares with the analytic window it lies on: points in graph coordinates (`pton_axes` with `x y`),
//! on a function's graph (`pton_g` with `t` the graph's x) or on an axis (`pton_a`, `t` the coordinate), the
//! crossings of a graph (`pts_gg`, `pts_lg`, `pts_cg`), coordinates (`coord_p` numbers, two of them in a `text_`)
//! and a tangent's equation (`equa_l`). On a page that shows View ▸ Graphing lengths are in graph units (`u`), and
//! so are a circle's `r` and a place `t` along a line. TI 6.3 forms.

use std::cell::Cell;
use std::sync::Arc;

use nspire_geo::Graph;
use nspire_math::eval::{Environment, UserFunction, Value};
use nspire_math::format::{AngleMode, DisplaySettings};

use super::{Element, FigObject, Geometry, HashMap, LINE_H, Ns, Pt, Shape, float, n, tail, text_width};
use crate::apps::graphs::{Page, function_graphs};
use crate::sym::{self, VarKind, Variable};
use crate::xml;

/// The points a crossing of a graph keeps: TI writes 16, the ones without a crossing at 0, 0 of the page.
pub(super) const SLOTS: u32 = 16;
/// Pixel columns of a handheld's page: how finely a graph is followed.
const COLUMNS: usize = 318;

/// The characters of functions, with those of the functions they call, that a page's figure works out itself: it is
/// built again on every edit. A graph past them leaves what is built on it where it was saved.
const MAX_TEXT: usize = 20_000;

/// The problem's variables as functions' graphs read them, what is left of [`MAX_TEXT`], and the document's angle.
struct Symbols<'v>(&'v [Variable], Cell<usize>, AngleMode);

impl Symbols<'_> {
	fn find(&self, name: &str) -> Option<&Variable> {
		self.0.iter().find(|v| sym::same_name(&v.name, name))
	}

	/// Takes `text` from what is left; none once it is used up.
	fn take<'t>(&self, text: &'t str) -> Option<&'t str> {
		// A call costs something however short its function is.
		self.1.set(self.1.get().checked_sub(text.len() + 10)?);
		Some(text)
	}
}

impl Environment for Symbols<'_> {
	fn variable(&self, name: &str) -> Option<Value> {
		let v = self
			.find(name)
			.filter(|v| !matches!(v.kind, VarKind::Function | VarKind::Program))?;
		// The document keeps `√(2)` and `sin(1)` exact.
		let settings = DisplaySettings {
			angle: self.2,
			..Default::default()
		};
		nspire_math::eval::decimal_value(&v.expr().ok()?, &settings).ok()
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		let v = self.find(name).filter(|v| v.kind == VarKind::Function)?;
		self.take(&v.value)?;
		Some(UserFunction {
			params: v.param_names(),
			body: v.expr().ok()?,
		})
	}
}

/// The functions' graphs in page units by object id, in Graphing Angle `angle`, with the problem's variables `vars`,
/// whose exact values are in Angle `stored`. One that only the CAS can work out is left out: what is built on it stays
/// where it was saved.
pub(super) fn graphs(
	objs: Option<&Element>,
	ns: &Ns,
	page: Page,
	vars: &[Variable],
	angle: AngleMode,
	stored: AngleMode,
) -> HashMap<u32, Graph> {
	let env = Symbols(vars, Cell::new(MAX_TEXT), stored);
	objs.into_iter()
		.flat_map(|o| function_graphs(o, ns))
		.filter_map(|(g, e)| {
			let body = nspire_math::parse(env.take(&ns.text(e, "expr")?)?).ok()?;
			let f = nspire_math::eval::compile(&body, "x", &env, angle).ok()?;
			let pieces = nspire_plot::sample(|x| f.eval(x), &page.win, COLUMNS)
				.into_iter()
				.map(|s| s.into_iter().map(|(x, y)| at(page.to_page([x, y]))).collect())
				.collect();
			let y = move |px: f64| {
				let [x, _] = page.to_graph([px, 0.0]);
				page.to_page([x, f.eval(x)])[1]
			};
			let id = ns.text(g, "id")?.trim().parse().ok()?;
			Some((id, Graph { f: Arc::new(y), pieces }))
		})
		.collect()
}

fn at([x, y]: [f64; 2]) -> Pt {
	Pt::new(x, y)
}

/// A crossing of a graph: its `obj_seq` points hang on a sequence of one of these.
pub(super) fn is_graph_sequence(ctor: &str) -> bool {
	matches!(ctor, "pts_gg" | "pts_lg" | "pts_cg" | "pts_gcog")
}

/// The crossings that [`Geometry::slots`] puts in order: those of a graph or a conic.
pub(super) fn is_placed_sequence(ctor: &str) -> bool {
	is_graph_sequence(ctor) || matches!(ctor, "pts_lgco" | "pts_cgco" | "pts_gcogco")
}

/// A text on no object (Actions ▸ Text); a page in graph units hangs it on its axes.
pub(super) fn is_free_text(o: &FigObject) -> bool {
	o.class == "text" && (o.parents.is_empty() || (o.constructor == "an_text_" && o.parents.len() == 1))
}

/// A text on a measurement: `text_`, or `an_text_` on a page in graph units, which also keeps its place as `px py`.
pub(super) fn is_text(ctor: &str) -> bool {
	matches!(ctor, "text_" | "an_text_")
}

impl Geometry {
	/// The graph coordinates of a page position.
	pub fn to_graph(&self, at: [f64; 2]) -> [f64; 2] {
		self.frame.to_graph(at)
	}

	/// The page position of graph coordinates.
	pub fn to_page(&self, at: [f64; 2]) -> [f64; 2] {
		self.frame.to_page(at)
	}

	/// The analytic window's rectangle on the page: its bottom left corner, width and height (page units).
	pub fn window_rect(&self) -> [f64; 4] {
		self.frame.s
	}

	/// Page units per unit of lengths stored in graph units: 1 where the page stores page units.
	pub(super) fn reach(&self) -> f64 {
		if self.graphing { self.scale } else { 1.0 }
	}

	/// Page units per unit of the `t` that a place on `line` is stored with: `t` is a length, but between the two
	/// points of `line_pp` and `ray_pp` it is the fraction of the way, as on every other object.
	pub(super) fn line_unit(&self, line: &FigObject) -> f64 {
		let length = matches!(line.class.as_str(), "line" | "ray" | "axis");
		if length && !matches!(line.constructor.as_str(), "line_pp" | "ray_pp") {
			self.reach()
		} else {
			1.0
		}
	}

	/// Which crossing from the left each `obj_seq` point of a graph's or conic's crossings takes: those with a place in
	/// their order across the page, then the unused ones, so that a crossing that appears finds a point.
	pub(super) fn slots(&self) -> HashMap<u32, usize> {
		let mut of: HashMap<u32, Vec<&FigObject>> = self
			.objects
			.iter()
			.filter(|o| is_placed_sequence(&o.constructor))
			.map(|o| (o.id, Vec::new()))
			.collect();
		for o in self.objects.iter().filter(|o| o.constructor == "obj_seq") {
			if let Some(s) = o.parents.first().and_then(|p| of.get_mut(p)) {
				s.push(o);
			}
		}
		let mut out = HashMap::new();
		for mut points in of.into_values() {
			points.sort_by(|a, b| {
				let place = |o: &FigObject| {
					let at = o.at.filter(|p| *p != [0.0, 0.0]).unwrap_or([f64::INFINITY; 2]);
					nspire_geo::across(Pt::new(at[0], at[1]))
				};
				let (a, b) = (place(a), place(b));
				a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
			});
			out.extend(points.iter().enumerate().map(|(i, o)| (o.id, i)));
		}
		out
	}

	/// The coordinates Analyze Graph stored for its points (`coord_p` numbers), by the point's id.
	pub(super) fn found_points(&self) -> HashMap<u32, [f64; 2]> {
		let mut out: HashMap<u32, [f64; 2]> = self
			.objects
			.iter()
			.filter(|o| matches!(o.constructor.as_str(), "pgrng" | "pggrng"))
			.map(|o| (o.id, [f64::NAN; 2]))
			.collect();
		for o in self.objects.iter().filter(|o| o.constructor == "coord_p") {
			if let (Some(c), Some(ty @ (0.0 | 1.0)), Some(v)) =
				(o.parents.first().and_then(|p| out.get_mut(p)), o.param("ty"), o.value)
			{
				c[ty as usize] = v;
			}
		}
		out.retain(|_, c| c.iter().all(|v| v.is_finite()));
		out
	}

	/// The points, lines and sequences Analyze Conics put on graphs: the Graphs view keeps and draws them.
	fn of_conics(&self) -> std::collections::HashSet<u32> {
		let mut out = std::collections::HashSet::new();
		for o in &self.objects {
			let made = o.constructor.starts_with("conic_") && o.constructor != "conic_5p";
			let part = matches!(o.constructor.as_str(), "obj_seq" | "vx_subl")
				&& o.parents.first().is_some_and(|p| out.contains(p));
			if made || part {
				out.insert(o.id);
			}
		}
		out
	}

	/// The value of every live coordinate (`coord_p`) by its number's id, none where its point has no place now.
	/// Those of Analyze Graph's points stay as found.
	pub(super) fn coordinates(&self, by_ti: &HashMap<u32, &Shape>) -> HashMap<u32, Option<f64>> {
		let conics = self.of_conics();
		let class: HashMap<u32, &str> = self
			.objects
			.iter()
			.filter(|o| o.class == "point" && !matches!(o.constructor.as_str(), "pgrng" | "pggrng"))
			.filter(|o| !conics.contains(&o.id))
			.map(|o| (o.id, o.constructor.as_str()))
			.collect();
		self.objects
			.iter()
			.filter(|o| o.constructor == "coord_p")
			.filter_map(|o| {
				let p = o.parents.first().filter(|p| class.contains_key(p))?;
				let i = o.param("ty").filter(|t| *t == 0.0 || *t == 1.0)? as usize;
				let v = match by_ti.get(p) {
					Some(Shape::Point(q)) => Some(self.to_graph([q.x, q.y])[i]),
					_ => None,
				};
				Some((o.id, v))
			})
			.collect()
	}

	/// The characters and place of a text that shows two coordinates or a line's equation, and whether it is attached;
	/// no characters where there is nothing to show.
	/// `unit` is the [`Geometry::line_unit`] of the line.
	pub(super) fn analytic_text(
		&self,
		o: &FigObject,
		unit: f64,
		by_ti: &HashMap<u32, &Shape>,
		coordinates: &HashMap<u32, Option<f64>>,
		points: &HashMap<u32, u32>,
	) -> Option<(String, Pt, bool)> {
		let (text, anchor) = if o.constructor == "equa_l" {
			let line = by_ti.get(o.parents.first()?)?;
			let (a, b, ..) = line.linear()?;
			let text = equation(self.to_graph([a.x, a.y]), self.to_graph([b.x, b.y]))?;
			(text, line.at(o.param("t").unwrap_or(0.0) * unit)?)
		} else {
			let (x, y) = (o.parents.first()?, o.parents.get(1)?);
			let (Some(vx), Some(vy)) = (*coordinates.get(x)?, *coordinates.get(y)?) else {
				return Some((String::new(), Pt::new(0.0, 0.0), false));
			};
			let Some(Shape::Point(q)) = by_ti.get(points.get(x)?) else {
				return None;
			};
			let [vx, vy] = self.near_zero([vx, vy]);
			(format!("({}, {})", float(vx, self.digits), float(vy, self.digits)), *q)
		};
		let at = if o.detached {
			self.kept_place(o)?
		} else {
			let d = Pt::new(o.param("dx").unwrap_or(0.0), o.param("dy").unwrap_or(0.0));
			anchor + d
		};
		Some((text, at, !o.detached))
	}

	/// Coordinates with a value under a billionth of the window's span as 0, as Analyze Graph's points show them.
	fn near_zero(&self, [x, y]: [f64; 2]) -> [f64; 2] {
		let w = self.frame.win;
		let shown = |v: f64, span: f64| if v.abs() < span * 1e-9 { 0.0 } else { v };
		[shown(x, w.xmax - w.xmin), shown(y, w.ymax - w.ymin)]
	}

	/// Where an unattached text stays: at its graph coordinates `px py`, else at its place on the page.
	pub(super) fn kept_place(&self, o: &FigObject) -> Option<Pt> {
		o.param("px")
			.zip(o.param("py"))
			.map(|(x, y)| self.to_page([x, y]))
			.or(o.at)
			.map(at)
	}

	/// The top left corner `at` of an attached text, moved so that the text stays inside the graph's page.
	pub(super) fn inside(&self, at: Pt, text: &str) -> Pt {
		if !self.graphing {
			return at;
		}
		let [x, y, w, h] = self.frame.s;
		Pt::new(
			at.x.min(x + w - text_width(text)).max(x),
			at.y.min(y + h).max(y + LINE_H),
		)
	}

	/// What was made in Plane Geometry, by id: the points of the page itself and all that is built on them.
	pub fn of_plane(&self) -> std::collections::HashSet<u32> {
		let mut out = std::collections::HashSet::new();
		for o in &self.objects {
			if o.constructor == "point_" || o.parents.iter().any(|p| out.contains(p)) {
				out.insert(o.id);
			}
		}
		out
	}

	/// The objects the Graphs view draws itself, by id: the axes, the graphs with their names, and what Analyze
	/// Graph found with its texts. The rest of a page's construction is the figure drawn over them. Without axes on
	/// the page, everything built on them too: Plane Geometry shows only what lies on the page itself.
	pub fn of_graphs(&self) -> std::collections::HashSet<u32> {
		let mut out = self.of_conics();
		let plane = !self.graphing && !self.analytic;
		for o in &self.objects {
			// A text or number is where its object is, also when the axes give it its place.
			let first = if matches!(o.class.as_str(), "text" | "number") {
				1
			} else {
				o.parents.len()
			};
			if plane && o.parents.iter().take(first).any(|p| out.contains(p)) {
				out.insert(o.id);
				continue;
			}
			let own = super::ANALYTIC.contains(&o.class.as_str())
				|| o.class.starts_with("graph")
				|| o.class == "scatter_plot"
				|| matches!(
					o.constructor.as_str(),
					"pton_gseq_it" | "pgrng" | "pggrng" | "dydx_g" | "intg_g" | "area_gg" | "axisval" | "axistic"
				);
			let shows = matches!(o.class.as_str(), "number" | "text" | "label" | "region")
				&& super::Measurement::of_ctor(&o.constructor).is_none()
				&& !is_free_text(o)
				&& o.parents.first().is_some_and(|p| out.contains(p));
			if own || shows {
				out.insert(o.id);
			}
		}
		out
	}
}

/// A line through two points of the graph as TI writes it, `y=0.77x+4.75`, `y=-x-3.14`: two decimals, or two digits
/// of a number under 0.1.
fn equation([x0, y0]: [f64; 2], [x1, y1]: [f64; 2]) -> Option<String> {
	let short = |v: f64| {
		// What is left of a rounding error is 0.
		let small = if v.abs() < 1e-9 { 0.0 } else { v };
		let decimals = if small == 0.0 {
			0.0
		} else {
			1.0 - small.abs().log10().floor()
		};
		let s = format!("{small:.*}", decimals.clamp(2.0, 11.0) as usize);
		let s = s.trim_end_matches('0').trim_end_matches('.');
		if s == "-0" { "0".to_owned() } else { s.to_owned() }
	};
	let m = (y1 - y0) / (x1 - x0);
	if !m.is_finite() || m.abs() > 1e9 {
		return x0.is_finite().then(|| format!("x={}", short(x0)));
	}
	let (slope, b) = (short(m), short((y0 - m * x0).abs()));
	let sign = if y0 - m * x0 < 0.0 { '-' } else { '+' };
	let slope = match slope.as_str() {
		"0" => return Some(format!("y={}", short(y0 - m * x0))),
		"1" => "",
		"-1" => "-",
		s => s,
	};
	Some(match b.as_str() {
		"0" => format!("y={slope}x"),
		b => format!("y={slope}x{sign}{b}"),
	})
}

/// The characters of two coordinates as TI stores them, one run a line; none leave the runs of the values empty.
pub(super) fn coordinate_chrs(text: &str) -> String {
	let (x, y) = text
		.strip_prefix('(')
		.and_then(|t| t.strip_suffix(')'))
		.and_then(|t| t.split_once(", "))
		.unwrap_or_default();
	format!("4 1 2 1 0 0 (\n1 2 1 0 0 1 {x}\n5 3 2 1 0 0 ,\n2 4 1 0 0 2 {y}\n3 5 2 1 0 0 )\n")
}

/// The constructor of a point at `t` on a function's graph or an axis, `t` in graph units.
pub(super) fn on_curve_xml(p: &str, graph: bool, t: f64) -> String {
	let t = n(t);
	let tail = format!("<{p}:aani>0</{p}:aani><{p}:aanb>0</{p}:aanb><{p}:sg>0</{p}:sg>");
	if graph {
		format!(
			"<{p}:pton_g><{p}:t>{t}</{p}:t><{p}:rstv>0</{p}:rstv><{p}:eqnm>1</{p}:eqnm><{p}:gcrx>0</{p}:gcrx>\
			<{p}:gcry>0</{p}:gcry>{tail}</{p}:pton_g>"
		)
	} else {
		format!("<{p}:pton_a><{p}:type>1</{p}:type><{p}:t>{t}</{p}:t>{tail}</{p}:pton_a>")
	}
}

/// A free point's constructor in graph coordinates.
pub(super) fn on_axes_xml(p: &str, [x, y]: [f64; 2]) -> String {
	format!(
		"<{p}:pton_axes><{p}:x>{}</{p}:x><{p}:y>{}</{p}:y></{p}:pton_axes>",
		n(x),
		n(y)
	)
}

/// The two numbers and the text that show point `of`'s coordinates, with ids from `first`; without `shown` those of
/// a crossing's unused point. `typed` has the expressions they were typed as. The text stands `d` from the point.
pub(super) fn coordinates_xml(
	page: &Geometry,
	p: &str,
	axes: u32,
	[of, first]: [u32; 2],
	shown: Option<Pt>,
	typed: [&str; 2],
	d: Pt,
) -> String {
	let t = tail(p);
	let value = shown.map(|q| page.near_zero(page.to_graph([q.x, q.y])));
	let mut body = String::new();
	let digits = super::stored_digits(page.digits);
	for ty in 0..2u32 {
		let (v, digits, colour) = value.map_or((0.0, 1, 0), |v| (v[ty as usize], digits, super::POINT_COLOUR));
		body += &format!(
			"<{p}:number><{p}:id>{id}</{p}:id><{p}:par>{of} {axes} </{p}:par><{p}:coord_p><{p}:ty>{ty}</{p}:ty></{p}:coord_p>\
			<{p}:num>{v}</{p}:num><{p}:cpr>0</{p}:cpr><{p}:anst>0</{p}:anst><{p}:apre>{digits}</{p}:apre><{p}:aloc>0</{p}:aloc>\
			<{p}:asho>1</{p}:asho><{p}:acol>{colour}</{p}:acol><{p}:tge>{tge}</{p}:tge><{p}:anfc>1</{p}:anfc><{p}:lbl></{p}:lbl>\
			<{p}:stat>16</{p}:stat>{t}</{p}:number>",
			id = first + ty,
			tge = xml::escape(typed[ty as usize]),
			v = n(v),
		);
	}
	let text = value.map_or("(, )".to_owned(), |[x, y]| {
		format!("({}, {})", float(x, page.digits), float(y, page.digits))
	});
	let corner = shown.map_or(Pt::new(0.0, 0.0), |q| page.inside(q + d, &text));
	// A page in graph units keeps the text's place in them too.
	let (ctor, on, place) = if page.graphing && shown.is_some() {
		let [x, y] = page.to_graph([corner.x, corner.y]);
		let place = format!("<{p}:px>{}</{p}:px><{p}:py>{}</{p}:py>", n(x), n(y));
		("an_text_", format!("{axes} "), place)
	} else {
		("text_", String::new(), String::new())
	};
	body += &format!(
		"<{p}:text><{p}:id>{id}</{p}:id><{p}:par>{first} {second} {on}</{p}:par><{p}:{ctor}><{p}:dx>{dx}</{p}:dx><{p}:dy>{dy}</{p}:dy>\
		<{p}:t>0</{p}:t>{place}</{p}:{ctor}>{attrs}</{p}:text>",
		dx = n(d.x),
		dy = n(d.y),
		id = first + 2,
		second = first + 1,
		attrs = text_attrs(p, &coordinate_chrs(&text), true, corner, text_width(&text), 1),
	);
	body
}

/// The text with the equation of `line` through `a` and `b`, `d` from its place `t` (as stored), which is `at`.
pub(super) fn equation_xml(
	page: &Geometry,
	p: &str,
	[axes, line, id]: [u32; 3],
	(t, at): (f64, Pt),
	[a, b]: [Pt; 2],
	d: Pt,
) -> Option<String> {
	let text = equation(page.to_graph([a.x, a.y]), page.to_graph([b.x, b.y]))?;
	Some(format!(
		"<{p}:text><{p}:id>{id}</{p}:id><{p}:par>{line} {axes} </{p}:par><{p}:equa_l><{p}:t>{t}</{p}:t><{p}:dx>{dx}</{p}:dx>\
		<{p}:dy>{dy}</{p}:dy></{p}:equa_l>{attrs}</{p}:text>",
		t = n(t),
		dx = n(d.x),
		dy = n(d.y),
		attrs = text_attrs(
			p,
			&format!("1 1 2 1 0 0 {text}\n"),
			true,
			page.inside(at + d, &text),
			text_width(&text),
			super::LINE_COLOUR,
		),
	))
}

/// What follows a text's constructor.
fn text_attrs(p: &str, chrs: &str, attached: bool, at: Pt, width: f64, colour: u32) -> String {
	format!(
		"<{p}:chrs>{chrs}</{p}:chrs><{p}:deta>1</{p}:deta><{p}:atta>{a}</{p}:atta><{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y>\
		<{p}:w>{w}</{p}:w><{p}:h>{h}</{p}:h><{p}:atco>{colour}</{p}:atco><{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho>\
		<{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb><{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb>\
		<{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>{t}",
		chrs = xml::escape(chrs),
		a = u8::from(attached),
		x = n(at.x),
		y = n(at.y),
		w = n(width),
		h = n(LINE_H),
		t = tail(p),
	)
}

#[cfg(test)]
#[test]
fn equations_read_as_ti_writes_them() {
	assert_eq!(
		equation([0.0, 4.746], [1.0, 4.746 + 0.7719]).as_deref(),
		Some("y=0.77x+4.75")
	);
	assert_eq!(equation([0.0, -1.0], [2.0, -5.0]).as_deref(), Some("y=-2x-1"));
	// TI's tangents of sin(x) near its top and at a zero, and of 1/(x-2).
	assert_eq!(
		equation([0.0, 1.11], [1.0, 1.11 - 0.06854]).as_deref(),
		Some("y=-0.069x+1.11")
	);
	assert_eq!(equation([-4.0, 0.86], [-2.0, -1.14]).as_deref(), Some("y=-x-3.14"));
	assert_eq!(
		equation([0.0, 10.8806], [1.0, 10.8806 - 3.5549]).as_deref(),
		Some("y=-3.55x+10.88")
	);
	assert_eq!(equation([0.0, 1.0], [2.0, 1.0]).as_deref(), Some("y=1"));
	assert_eq!(equation([3.0, 1.0], [3.0, 2.0]).as_deref(), Some("x=3"));
}
