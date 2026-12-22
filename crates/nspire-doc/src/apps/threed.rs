//! The 3D Graphing view of a Graphs or Geometry page: `gg:mode` 3, the objects 19 to 21 every page has (`axes_3d`,
//! `camera3d`, `ztrace3d`) and a `graph3d` for each graph z(x,y), a `graph3dp` for each parametric one.

use super::graphs::{
	COLOURS, by_id, child_mut, free_ids, id_of, object_mut, objs, objs_mut, parents, parse_number, set_sym_colour,
	set_text, stored_bodies, ti_number,
};
use super::{AppKind, PALETTE, geometry, redefine_function, set_child_text};
use crate::sym::{self, VarKind, Variable};
use crate::xml::{self, Element, Node, Ns};
use crate::{Error, invalid, structure};
use nspire_math::MathNode;
pub use nspire_plot::space::{Camera, Show, Space};

/// The highest number a 3D graph can have: `z99`.
pub const MAX_GRAPHS_3D: u32 = 99;

/// The 3D view of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct View3d {
	/// The page shows this view.
	pub active: bool,
	/// The entry line shows.
	pub entry_line: bool,
	/// Ranges, tick steps and the shape of the box.
	pub space: Space,
	/// Where the box is seen from.
	pub camera: Camera,
	/// Lines and labels.
	pub show: Show,
	/// The page behind the box, `0xRRGGBB`.
	pub background: u32,
	/// z Trace.
	pub trace: Trace3d,
	/// The graphs, in the order they were added.
	pub graphs: Vec<Graph3d>,
}

/// z Trace and its Trace Setup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trace3d {
	/// The plane shows.
	pub active: bool,
	/// Its height.
	pub z: f64,
	/// `0xRRGGBB`.
	pub colour: u32,
	/// How many steps take it from the bottom of the box to the top.
	pub steps: u32,
	/// Points along each side of the plane.
	pub resolution: u32,
	/// 0 to 100.
	pub transparency: u8,
}

/// What a 3D graph is the graph of; expressions are as the document writes them.
#[derive(Debug, Clone, PartialEq)]
pub enum Body3d {
	/// z(x,y).
	Function(String),
	/// x, y and z as functions of t and u.
	Parametric {
		/// `xpN`, `ypN` and `zpN`.
		exprs: [String; 3],
		/// The first and last value of t, then of u.
		ranges: [[f64; 2]; 2],
	},
}

/// A graph in the 3D view.
#[derive(Debug, Clone, PartialEq)]
pub struct Graph3d {
	/// `z1`, or `xp1` for a parametric graph.
	pub name: String,
	/// What it is the graph of.
	pub body: Body3d,
	/// Drawn or hidden.
	pub visible: bool,
	/// Its label shows.
	pub label: bool,
	/// Set Conditions.
	pub conditions: geometry::Conditions,
	/// Format, resolution and colours.
	pub look: Look3d,
	/// Its object.
	pub id: u32,
}

/// How a 3D graph looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look3d {
	/// What it is made of.
	pub format: Format3d,
	/// Points along x and along y, 2 to 200.
	pub resolution: [u32; 2],
	/// 0 to 100.
	pub transparency: u8,
	/// 0 to 100.
	pub shading: u8,
	/// The grid lines, `0xRRGGBB`.
	pub wire: u32,
	/// Seen from above, `0xRRGGBB`.
	pub top: u32,
	/// Seen from below, `0xRRGGBB`.
	pub bottom: u32,
	/// What gives the surface its colour.
	pub colouring: ColourBy,
}

/// Attributes ▸ format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format3d {
	/// Surface + Wire.
	Both,
	/// Surface only.
	Surface,
	/// Wire only.
	Wire,
}

/// Custom Plot Color ▸ Surface color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColourBy {
	/// Top/bottom color.
	Side,
	/// Vary color by height.
	Height,
	/// Vary color by steepness.
	Steepness,
}

/// A line or label of the 3D view that the View menu shows and hides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part3d {
	/// The box.
	Frame,
	/// The axes.
	Axes,
	/// The small axes in the corner.
	Legend,
	/// The numbers at the ends of the box's sides.
	Ends,
	/// The entry line.
	EntryLine,
}

/// Changes to the 3D view of a page.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit3d {
	/// View ▸ 3D Graphing.
	Activate,
	/// View ▸ Graphing (`true`) or Plane Geometry on a page in the 3D view.
	Leave {
		/// Which of the two.
		graphing: bool,
	},
	/// Defines `name(x,y)`: a new graph, or a new expression for an existing one. The variable follows.
	SetFunction {
		/// `z1` to `z99`.
		name: String,
		/// The body, in x and y.
		expr: MathNode,
	},
	/// Defines `xpN(t,u)`, `ypN(t,u)` and `zpN(t,u)` as one graph, or anew. The three variables follow.
	SetParametric {
		/// `xp1` to `xp99`.
		name: String,
		/// The bodies, in t and u.
		exprs: Box<[MathNode; 3]>,
		/// The first and last value of t, then of u.
		ranges: [[f64; 2]; 2],
	},
	/// 3D Plot Parameters of a parametric graph.
	SetRanges {
		/// The graph.
		name: String,
		/// The first and last value of t, then of u.
		ranges: [[f64; 2]; 2],
	},
	/// Shows or hides a graph.
	SetVisible {
		/// The graph.
		name: String,
		/// Drawn or not.
		visible: bool,
	},
	/// Shows or hides a graph's label.
	SetLabel {
		/// The graph.
		name: String,
		/// Shown or not.
		shown: bool,
	},
	/// Actions ▸ Set Conditions.
	SetConditions {
		/// The graph.
		name: String,
		/// When it shows, and its colours.
		conditions: geometry::Conditions,
	},
	/// Attributes and Custom Plot Color.
	SetLook {
		/// The graph.
		name: String,
		/// The new look.
		look: Look3d,
	},
	/// Deletes a graph and its variable.
	Delete(String),
	/// Range Settings and Aspect Ratio.
	SetSpace(Space),
	/// A turn, a zoom or the projection.
	SetCamera(Camera),
	/// The View menu's Hide and Show items.
	SetPart(Part3d, bool),
	/// z Trace and Trace Setup.
	SetTrace(Trace3d),
	/// Background Color.
	SetBackground(u32),
}

/// TI's fifteen colours for graphs, by name, `0xRRGGBB`.
pub fn palette() -> impl Iterator<Item = (&'static str, u32)> {
	// The two stored forms are one step off in green and in blue.
	PALETTE
		.iter()
		.map(|&(name, fill, text)| (name, fill & 0xFF_00FF | text & 0x00_FF00))
}

/// The construction writes a colour one step off in red.
fn stored_colour(rgb: u32) -> String {
	let red = rgb >> 16 & 0xFF;
	let off = if red == 0xFF { 0xFE } else { red + 1 };
	(off << 16 | rgb & 0xFFFF).to_string()
}

/// A stored colour as drawn: one of TI's when it is at most one step off, else itself.
fn drawn_colour(stored: u32) -> u32 {
	let near = |rgb: &u32| {
		[16, 8, 0]
			.iter()
			.all(|s| (rgb >> s & 0xFF).abs_diff(stored >> s & 0xFF) <= 1)
	};
	palette().map(|p| p.1).find(near).unwrap_or(stored)
}

fn number(e: &Element, ns: &Ns, key: &str) -> Option<f64> {
	ns.text(e, key).and_then(|t| parse_number(&t)).filter(|v| v.is_finite())
}

fn colour(e: &Element, ns: &Ns, key: &str, default: u32) -> u32 {
	let stored = ns.text(e, key).and_then(|t| t.trim().parse::<u32>().ok());
	stored.filter(|c| *c <= 0xFF_FFFF).map_or(default, drawn_colour)
}

fn flag(e: &Element, ns: &Ns, key: &str, default: bool) -> bool {
	ns.text(e, key).map_or(default, |t| t.trim() != "0")
}

/// A whole number in `range`; anything else gives `default`.
fn whole(e: &Element, ns: &Ns, key: &str, range: std::ops::RangeInclusive<u32>, default: u32) -> u32 {
	let v = ns.text(e, key).and_then(|t| t.trim().parse().ok());
	v.filter(|v| range.contains(v)).unwrap_or(default)
}

const AXES: [&str; 3] = ["x", "y", "z"];

fn read_space(axes: &Element, ns: &Ns) -> Space {
	let each = |suffix: &str, default: f64| AXES.map(|a| number(axes, ns, &format!("{a}{suffix}")).unwrap_or(default));
	let space = Space {
		min: each("min", -5.0),
		max: each("max", 5.0),
		step: each("sca", 1.0),
		aspect: each("asp", 1.0),
	};
	if space.is_valid() { space } else { Space::STANDARD }
}

fn read_camera(camera: Option<&Element>, axes: &Element, ns: &Ns) -> Camera {
	let v = |key, default| camera.and_then(|c| number(c, ns, key)).unwrap_or(default);
	Camera {
		theta: v("hang", Camera::STANDARD.theta),
		phi: v("vang", Camera::STANDARD.phi),
		distance: v("dist", Camera::STANDARD.distance).clamp(1.0, 100.0),
		perspective: !flag(axes, ns, "prsp", true),
	}
}

const DODGER_BLUE: u32 = 0x1E90FF;

fn read_trace(trace: Option<&Element>, ns: &Ns) -> Trace3d {
	let whole = |key, range, default| trace.map_or(default, |t| whole(t, ns, key, range, default));
	Trace3d {
		active: trace.is_some_and(|t| flag(t, ns, "asho", false)),
		z: trace.and_then(|t| number(t, ns, "zpos")).unwrap_or(0.0),
		colour: trace.map_or(DODGER_BLUE, |t| colour(t, ns, "afco", DODGER_BLUE)),
		steps: whole("adcp", 1..=1000, 20),
		resolution: whole("arex", 2..=200, 21),
		transparency: whole("atns", 0..=100, 20) as u8,
	}
}

/// The elements with a graph's points along x and y, or t and u.
fn resolution_keys(parametric: bool) -> [&'static str; 2] {
	if parametric { ["aret", "areu"] } else { ["arex", "arey"] }
}

fn read_look(g: &Element, ns: &Ns) -> Look3d {
	let points = |keys: [&str; 2]| keys.map(|k| whole(g, ns, k, 2..=200, 21));
	Look3d {
		format: match whole(g, ns, "adft", 0..=2, 0) {
			0 => Format3d::Both,
			1 => Format3d::Surface,
			_ => Format3d::Wire,
		},
		resolution: points(resolution_keys(ns.is(g, "graph3dp"))),
		transparency: whole(g, ns, "atns", 0..=100, 30) as u8,
		shading: whole(g, ns, "ashd", 0..=100, 50) as u8,
		wire: colour(g, ns, "alco", 0),
		top: colour(g, ns, "afco", 0x0000FF),
		bottom: colour(g, ns, "abco", 0x0000FF),
		colouring: match whole(g, ns, "acmo", 0..=2, 0) {
			0 => ColourBy::Side,
			1 => ColourBy::Height,
			_ => ColourBy::Steepness,
		},
	}
}

/// The 3D view of a Graphs or Geometry page (`w`); none for a page without its objects.
pub fn view_3d(w: &Element) -> Option<View3d> {
	let ns = AppKind::Graphs.ns(w).ok()?;
	let fig = ns.child(w, "fig")?;
	let objs = objs(w, &ns)?;
	let axes = ns.child(objs, "axes_3d")?;
	let tool = ns.child(fig, "tool").and_then(|t| ns.child(t, "Tool3DGrapher"));
	let exprs = by_id(objs, &ns, "expression");
	let labels = objs.elements().filter(|e| ns.is(e, "label"));
	let shown: std::collections::HashSet<u32> = labels
		.filter(|l| !flag(l, &ns, "ldis", true))
		.flat_map(|l| parents(l, &ns))
		.collect();
	let systems = by_id(objs, &ns, "systexpression");
	let read = |id: &u32| {
		let e = exprs.get(id)?;
		Some((ns.text(e, "lbl").filter(|l| !l.is_empty())?, ns.text(e, "expr")?))
	};
	let graphs = objs.elements().filter_map(|g| {
		let id = id_of(g, &ns)?;
		let first = parents(g, &ns);
		let (name, body) = if ns.is(g, "graph3d") {
			let (name, expr) = read(first.first()?)?;
			(name, Body3d::Function(expr))
		} else if ns.is(g, "graph3dp") {
			let parts = systems.get(first.first()?).map_or(first.clone(), |s| parents(s, &ns));
			let [x, y, z] = <[u32; 3]>::try_from(parts).ok()?.map(|id| read(&id));
			let ((name, x), (_, y), (_, z)) = (x?, y?, z?);
			let at = ns.child(g, "graph3dp_e")?;
			let v = |key| number(at, &ns, key);
			let ranges = [[v("tmin")?, v("tmax")?], [v("umin")?, v("umax")?]];
			(
				name,
				Body3d::Parametric {
					exprs: [x, y, z],
					ranges,
				},
			)
		} else {
			return None;
		};
		Some(Graph3d {
			name,
			body,
			visible: flag(g, &ns, "asho", true),
			label: shown.contains(&id),
			conditions: geometry::Conditions::read(g, &ns),
			look: read_look(g, &ns),
			id,
		})
	});
	Some(View3d {
		active: ns.text(fig, "mode").is_some_and(|m| m.trim() == "3"),
		entry_line: tool.is_some_and(|t| flag(t, &ns, "vis", false)),
		space: read_space(axes, &ns),
		camera: read_camera(ns.child(objs, "camera3d"), axes, &ns),
		show: Show {
			frame: flag(axes, &ns, "asbx", true),
			axes: flag(axes, &ns, "asho", true),
			legend: flag(axes, &ns, "aslg", true),
			// `xmns` is 0 without the box too.
			ends: !flag(axes, &ns, "aalh", false),
			mark: flag(axes, &ns, "xtcs", true),
			arrows: !flag(axes, &ns, "aahd", false),
		},
		background: colour(axes, &ns, "afco", 0xFF_FFFF),
		trace: read_trace(ns.child(objs, "ztrace3d"), &ns),
		// One for each `z` and each `xp` name; a foreign file can hold any number of objects.
		graphs: graphs.take(2 * MAX_GRAPHS_3D as usize).collect(),
	})
}

impl Look3d {
	/// How the first graph of a page looks: blue with black lines.
	pub const NEW: Look3d = Look3d {
		format: Format3d::Both,
		resolution: [21, 21],
		transparency: 30,
		shading: 50,
		wire: 0,
		top: 0x0000FF,
		bottom: 0x0000FF,
		colouring: ColourBy::Side,
	};

	fn check(&self) -> Result<(), Error> {
		if self.resolution.iter().any(|r| !(2..=200).contains(r)) {
			return Err(invalid("Pick a resolution between 2 and 200."));
		}
		if self.transparency > 100 || self.shading > 100 {
			return Err(invalid("Pick a value between 0 and 100."));
		}
		Ok(())
	}

	/// Its elements in a `graph3d` or `graph3dp`.
	fn fields(&self, parametric: bool) -> [(&'static str, String); 9] {
		let [across, along] = resolution_keys(parametric);
		[
			("alco", stored_colour(self.wire)),
			("afco", stored_colour(self.top)),
			("abco", stored_colour(self.bottom)),
			("atns", self.transparency.to_string()),
			("ashd", self.shading.to_string()),
			("acmo", (self.colouring as u8).to_string()),
			("adft", (self.format as u8).to_string()),
			(across, self.resolution[0].to_string()),
			(along, self.resolution[1].to_string()),
		]
	}
}

/// Applies an edit to the Graphs widget at `path` and to the problem's variables.
pub(crate) fn apply(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	edit: Edit3d,
	settings: geometry::Settings,
) -> Result<(), Error> {
	let edit = match edit {
		Edit3d::SetFunction { name, expr } => return set_graph(root, path, ns, &name, vec![expr], None),
		Edit3d::SetParametric { name, exprs, ranges } => {
			return set_graph(root, path, ns, &name, exprs.to_vec(), Some(ranges));
		}
		other => other,
	};
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let view = view_3d(w).ok_or_else(|| structure("the page has no 3D view"))?;
	let graph = |name: &str| {
		let g = view.graphs.iter().find(|g| sym::same_name(&g.name, name));
		g.map(|g| g.id).ok_or_else(|| invalid(format!("no graph {name}")))
	};
	match edit {
		Edit3d::SetFunction { .. } | Edit3d::SetParametric { .. } => {}
		Edit3d::SetRanges { name, ranges } => {
			check_ranges(&ranges)?;
			let g = object_mut(objs_mut(w, ns)?, ns, graph(&name)?).ok_or_else(|| structure("graph3dp"))?;
			let at = child_mut(g, ns, "graph3dp_e").ok_or_else(|| invalid(format!("{name} has no parameters")))?;
			set_ranges(at, ns, &ranges);
		}
		// TI opens the 3D view with its entry line while the page has no 3D graph.
		Edit3d::Activate => set_mode(w, ns, "3", view.graphs.is_empty())?,
		Edit3d::Leave { graphing } => {
			// The axes of Plane Geometry are the analytic window's.
			let window = objs_mut(w, ns)?
				.elements()
				.find(|e| ns.is(e, "axes_system"))
				.is_some_and(|a| flag(a, ns, "fsmo", false));
			set_mode(w, ns, if window { "2" } else { "1" }, false)?;
			if window == graphing {
				return geometry::apply(root, path, ns, geometry::GeometryEdit::Graphing(graphing), settings);
			}
		}
		Edit3d::SetVisible { name, visible } => {
			let g = object_mut(objs_mut(w, ns)?, ns, graph(&name)?).ok_or_else(|| structure("graph3d"))?;
			set_text(g, ns, "asho", if visible { "1" } else { "0" });
		}
		Edit3d::SetLabel { name, shown } => {
			let id = graph(&name)?;
			let label = objs_mut(w, ns)?
				.children
				.iter_mut()
				.filter_map(Node::as_element_mut)
				.find(|l| ns.is(l, "label") && parents(l, ns) == [id])
				.ok_or_else(|| invalid(format!("{name} has no label")))?;
			set_text(label, ns, "ldis", if shown { "0" } else { "1" });
		}
		Edit3d::SetConditions { name, conditions } => {
			let g = object_mut(objs_mut(w, ns)?, ns, graph(&name)?).ok_or_else(|| structure("graph3d"))?;
			conditions.write(g, ns)?;
		}
		Edit3d::SetLook { name, look } => {
			look.check()?;
			let id = graph(&name)?;
			let old = view.graphs.iter().find(|g| g.id == id).map_or(Look3d::NEW, |g| g.look);
			let g = object_mut(objs_mut(w, ns)?, ns, id).ok_or_else(|| structure("graph3d"))?;
			let parametric = ns.is(g, "graph3dp");
			// A field that does not change keeps the text it has.
			for ((key, value), _) in look
				.fields(parametric)
				.into_iter()
				.zip(old.fields(parametric))
				.filter(|(new, old)| new != old)
			{
				set_text(g, ns, key, &value);
			}
		}
		Edit3d::Delete(name) => {
			let id = graph(&name)?;
			let objs = objs_mut(w, ns)?;
			// Down to the expressions a graph is built on.
			let mut own = vec![id];
			for i in 0..5 {
				let Some(&id) = own.get(i) else { break };
				own.extend(object_mut(objs, ns, id).map(|e| parents(e, ns)).unwrap_or_default());
			}
			objs.children.retain(|n| {
				n.as_element()
					.is_none_or(|e| id_of(e, ns).is_none_or(|i| !own.contains(&i)) && !parents(e, ns).contains(&id))
			});
			for name in names_of(&name)? {
				sym::remove(root, &name);
			}
		}
		Edit3d::SetSpace(space) => {
			if !space.is_valid() || space.step.iter().any(|s| !s.is_finite() || *s <= 0.0) {
				return Err(invalid("Invalid value(s). Minimums must be smaller than maximums"));
			}
			let axes = child_mut(objs_mut(w, ns)?, ns, "axes_3d").ok_or_else(|| structure("axes_3d"))?;
			for (k, a) in AXES.into_iter().enumerate() {
				for (suffix, v) in [
					("min", space.min),
					("max", space.max),
					("sca", space.step),
					("asp", space.aspect),
				] {
					set_text(axes, ns, &format!("{a}{suffix}"), &ti_number(v[k]));
				}
			}
		}
		Edit3d::SetCamera(camera) => set_camera(objs_mut(w, ns)?, ns, &camera)?,
		Edit3d::SetPart(part, shown) => {
			// TI writes what each axis gets of a part beside the part's own switch.
			let (switch, value, each) = match part {
				Part3d::EntryLine => {
					let tool = child_mut(w, ns, "fig")
						.and_then(|f| child_mut(f, ns, "tool"))
						.and_then(|t| child_mut(t, ns, "Tool3DGrapher"))
						.ok_or_else(|| structure("Graphs page without gg:tool/gg:Tool3DGrapher"))?;
					set_child_text(tool, ns, "vis", if shown { "1" } else { "0" }, &[]);
					return Ok(());
				}
				Part3d::Frame => {
					let ends = shown && view.show.ends;
					(
						"asbx",
						shown,
						vec![("bls", shown), ("tcs", shown), ("mns", ends), ("mxs", ends)],
					)
				}
				Part3d::Axes => ("asho", shown, vec![("als", shown)]),
				Part3d::Legend => ("aslg", shown, vec![("lls", shown)]),
				Part3d::Ends => {
					let drawn = shown && view.show.frame;
					("aalh", !shown, vec![("mns", drawn), ("mxs", drawn)])
				}
			};
			let axes = child_mut(objs_mut(w, ns)?, ns, "axes_3d").ok_or_else(|| structure("axes_3d"))?;
			let bit = |on: bool| if on { "1" } else { "0" };
			set_text(axes, ns, switch, bit(value));
			for (suffix, on) in each {
				for a in AXES {
					set_text(axes, ns, &format!("{a}{suffix}"), bit(on));
				}
			}
		}
		Edit3d::SetBackground(rgb) => {
			let axes = child_mut(objs_mut(w, ns)?, ns, "axes_3d").ok_or_else(|| structure("axes_3d"))?;
			// A fill has its colour's other stored form.
			let fill = PALETTE
				.iter()
				.zip(palette())
				.find(|(_, p)| p.1 == rgb)
				.map(|(p, _)| p.1);
			set_text(axes, ns, "afco", &fill.unwrap_or(rgb & 0xFF_FFFF).to_string());
		}
		Edit3d::SetTrace(t) => {
			let fits = (1..=1000).contains(&t.steps) && (2..=200).contains(&t.resolution) && t.transparency <= 100;
			if !t.z.is_finite() || !fits {
				return Err(invalid("Invalid value(s)."));
			}
			let e = child_mut(objs_mut(w, ns)?, ns, "ztrace3d").ok_or_else(|| structure("ztrace3d"))?;
			if t.colour != view.trace.colour {
				set_text(e, ns, "afco", &stored_colour(t.colour));
				set_text(e, ns, "abco", &stored_colour(t.colour));
			}
			for (key, value) in [
				("zpos", ti_number(t.z)),
				("adcp", t.steps.to_string()),
				("atns", t.transparency.to_string()),
				("arex", t.resolution.to_string()),
				("arey", t.resolution.to_string()),
				("asho", u8::from(t.active).to_string()),
				("stat", if t.active { "0" } else { "16" }.to_owned()),
			] {
				set_text(e, ns, key, &value);
			}
		}
	}
	Ok(())
}

/// Sets `gg:mode`, hides the entry line of Graphing and shows or hides the one of the 3D view.
fn set_mode(w: &mut Element, ns: &Ns, mode: &str, entry_line: bool) -> Result<(), Error> {
	let fig = child_mut(w, ns, "fig").ok_or_else(|| structure("Graphs page without gg:fig"))?;
	set_child_text(fig, ns, "mode", mode, &["bkcl"]);
	for (tool, shown) in [("ToolGrapher", false), ("Tool3DGrapher", entry_line)] {
		if let Some(t) = child_mut(fig, ns, "tool").and_then(|t| child_mut(t, ns, tool)) {
			set_text(t, ns, "vis", if shown { "1" } else { "0" });
		}
	}
	Ok(())
}

/// TI stores the eye, the point it looks at and which way is up beside the angles.
fn set_camera(objs: &mut Element, ns: &Ns, camera: &Camera) -> Result<(), Error> {
	let finite = [camera.theta, camera.phi, camera.distance]
		.iter()
		.all(|v| v.is_finite());
	if !finite || !(1.0..=100.0).contains(&camera.distance) {
		return Err(invalid("Invalid value. Pick a value between 1 and 100."));
	}
	let axes = child_mut(objs, ns, "axes_3d").ok_or_else(|| structure("axes_3d"))?;
	set_text(axes, ns, "prsp", if camera.perspective { "0" } else { "1" });
	let c = child_mut(objs, ns, "camera3d").ok_or_else(|| structure("camera3d"))?;
	let short = |v: f64| nspire_plot::number(v, 4);
	let turn = |v: f64| v.rem_euclid(std::f64::consts::TAU);
	let (theta, phi) = (turn(camera.theta), turn(camera.phi));
	let eye = camera.eye();
	let mut fields = vec![
		("hang", short(theta)),
		("vang", short(phi)),
		("dist", short(camera.distance)),
		("upy", ti_number(if phi.cos() < 0.0 { -1.0 } else { 1.0 })),
	];
	for ((lens, look), v) in [("lnsx", "lokx"), ("lnsy", "loky"), ("lnsz", "lokz")]
		.into_iter()
		.zip(eye)
	{
		fields.extend([(lens, short(v)), (look, short(-v))]);
	}
	for (key, value) in fields {
		set_text(c, ns, key, &value);
	}
	if let Some(e) = child_mut(c, ns, "camera3d_e") {
		let step = camera.step().map_or("-1".to_owned(), |s| s.to_string());
		set_text(e, ns, "cidx", &step);
	}
	Ok(())
}

/// The names of a graph's functions: `z1`, or `xp1`, `yp1` and `zp1`.
fn names_of(name: &str) -> Result<Vec<String>, Error> {
	let (parts, digits): (&[&str], _) = match name.strip_prefix("xp") {
		Some(digits) => (&["xp", "yp", "zp"], digits),
		None => (&["z"], name.strip_prefix('z').unwrap_or_default()),
	};
	match digits.parse::<u32>() {
		Ok(n) if (1..=MAX_GRAPHS_3D).contains(&n) && digits == n.to_string() => {
			Ok(parts.iter().map(|p| format!("{p}{n}")).collect())
		}
		_ => Err(invalid(format!("{name:?} is not a 3D graph"))),
	}
}

/// The variables that the 3D graphs of the page `w` define.
pub(crate) fn variables_of(w: &Element) -> Vec<String> {
	let graphs = view_3d(w).map(|v| v.graphs).unwrap_or_default();
	graphs.iter().filter_map(|g| names_of(&g.name).ok()).flatten().collect()
}

fn check_ranges(ranges: &[[f64; 2]; 2]) -> Result<(), Error> {
	let fits = |[a, b]: &[f64; 2]| a.is_finite() && b.is_finite() && a < b;
	match ranges.iter().zip(["t", "u"]).find(|(r, _)| !fits(r)) {
		Some((_, p)) => Err(invalid(format!("{p}min must be less than {p}max"))),
		None => Ok(()),
	}
}

/// The fields of `graph3dp_e`, in TI's order.
fn range_fields([t, u]: &[[f64; 2]; 2]) -> [(&'static str, String); 4] {
	[("tmin", t[0]), ("tmax", t[1]), ("umin", u[0]), ("umax", u[1])].map(|(k, v)| (k, ti_number(v)))
}

fn set_ranges(at: &mut Element, ns: &Ns, ranges: &[[f64; 2]; 2]) {
	for (key, value) in range_fields(ranges) {
		set_text(at, ns, key, &value);
	}
}

/// The text of a graph's label after TI's six format numbers: `z1(x,y)=x+y`, or a system of three functions.
fn label_chrs(names: &[String], params: &str, bodies: &[(MathNode, String)]) -> String {
	let rows = names.iter().zip(bodies);
	let rows: Vec<_> = rows
		.map(|(n, (body, _))| format!("{n}({params})={}", nspire_math::to_linear(body)))
		.collect();
	let text = match rows.as_slice() {
		[one] => one.clone(),
		rows => format!("system({})", rows.join(",")),
	};
	format!("1 1 3 0 0 0 {text}\n")
}

/// Gives the graph `id` of the construction `objs` other functions.
fn set_bodies(objs: &mut Element, ns: &Ns, id: u32, bodies: &[(MathNode, String)], chrs: &str) {
	let mut parts = object_mut(objs, ns, id).map(|g| parents(g, ns)).unwrap_or_default();
	if let (3, [system]) = (bodies.len(), parts.as_slice()) {
		parts = object_mut(objs, ns, *system)
			.map(|s| parents(s, ns))
			.unwrap_or_default();
	}
	for (part, (_, stored)) in parts.iter().zip(bodies) {
		if let Some(e) = object_mut(objs, ns, *part) {
			set_text(e, ns, "expr", stored);
			set_text(e, ns, "relv", stored);
		}
	}
	let label = objs
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|l| ns.is(l, "label") && parents(l, ns) == [id]);
	if let Some(l) = label {
		set_text(l, ns, "chrs", chrs);
	}
}

/// Gives the 3D graph of the page `w` that draws the function `var` its new expression. A function with other
/// parameters stays as it is on the page.
pub(crate) fn redefine(w: &mut Element, ns: &Ns, var: &Variable) -> Result<(), Error> {
	let params = var.params.as_deref().unwrap_or_default();
	if var.kind != VarKind::Function || !["x,y", "t,u"].contains(&params) {
		return Ok(());
	}
	for g in view_3d(w).map(|v| v.graphs).unwrap_or_default() {
		let (of, mut exprs) = match g.body {
			Body3d::Function(expr) => ("x,y", vec![expr]),
			Body3d::Parametric { exprs, .. } => ("t,u", exprs.to_vec()),
		};
		let names = names_of(&g.name).unwrap_or_default();
		let at = names.iter().position(|n| sym::same_name(n, &var.name));
		let Some(expr) = at.filter(|_| of == params).and_then(|k| exprs.get_mut(k)) else {
			continue;
		};
		expr.clone_from(&var.value);
		let nodes: Result<Vec<_>, _> = exprs.iter().map(|e| nspire_math::parse(e)).collect();
		if let Some(bodies) = nodes.ok().and_then(|n| stored_bodies(n).ok()) {
			let chrs = label_chrs(&names, params, &bodies);
			set_bodies(objs_mut(w, ns)?, ns, g.id, &bodies, &chrs);
		}
	}
	Ok(())
}

/// Writes the graph `name`, new or in place, and its variables; `ranges` for a parametric one.
fn set_graph(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	name: &str,
	exprs: Vec<MathNode>,
	ranges: Option<[[f64; 2]; 2]>,
) -> Result<(), Error> {
	let names = names_of(name)?;
	if names.len() != exprs.len() || ranges.is_some() != (names.len() == 3) {
		return Err(invalid(format!("{name:?} is another kind of graph")));
	}
	if let Some(ranges) = &ranges {
		check_ranges(ranges)?;
	}
	let params = if ranges.is_some() { "t,u" } else { "x,y" };
	let bodies = stored_bodies(exprs)?;
	let chrs = label_chrs(&names, params, &bodies);
	let w = root.element_mut(&path).ok_or_else(|| structure("pane"))?;
	let view = view_3d(w).ok_or_else(|| structure("the page has no 3D view"))?;
	let objs = objs_mut(w, ns)?;
	let wire = if let Some(g) = view.graphs.iter().find(|g| sym::same_name(&g.name, name)) {
		set_bodies(objs, ns, g.id, &bodies, &chrs);
		let at = object_mut(objs, ns, g.id).and_then(|g| child_mut(g, ns, "graph3dp_e"));
		if let (Some(at), Some(ranges)) = (at, &ranges) {
			set_ranges(at, ns, ranges);
		}
		g.look.wire
	} else {
		// The number in the name picks the colour, not the order on the page.
		let number: usize = name.trim_start_matches(char::is_alphabetic).parse().unwrap_or(1);
		let (colour, _) = COLOURS[(number - 1) % COLOURS.len()];
		let look = Look3d {
			top: colour,
			bottom: colour,
			..Look3d::NEW
		};
		let g = |key: &str, value: &str| format!("<{p}:{key}>{value}</{p}:{key}>", p = ns.prefix());
		let empty = |keys: &[&str]| keys.iter().map(|k| g(k, "")).collect::<String>();
		let zeros = |keys: &[&str]| keys.iter().map(|k| g(k, "0")).collect::<String>();
		let own = |id: u32| g("id", &id.to_string());
		let on = |ids: &[u32]| g("par", &ids.iter().map(|id| format!("{id} ")).collect::<String>());
		let tail = g("gpid", "0") + &g("pin", "0") + &empty(&["lhf", "dlc", "dfc", "dbc"]);
		let line = stored_colour(look.wire);
		let parametric = ranges.is_some();
		let first = free_ids(objs, ns, if parametric { 6 } else { 3 })?;
		let parts: Vec<u32> = (first..).take(names.len()).collect();
		let mut body = String::new();
		for ((name, (_, stored)), id) in names.iter().zip(&bodies).zip(&parts) {
			let (n, s) = (xml::escape(name), xml::escape(stored));
			let expression = own(*id)
				+ &g("r_expr", "")
				+ &g("expr", &s)
				+ &g("prms", params)
				+ &g("xtpe", "0")
				+ &g("acol", &line)
				+ &g("relv", &s)
				+ &g("lbl", &n)
				+ &g("stat", "8208")
				+ &tail;
			body += &g("expression", &expression);
		}
		let mut id = first + parts.len() as u32;
		let mut built_on = parts;
		if parametric {
			let system = own(id) + &on(&built_on) + &empty(&["r_systexpr", "lbl"]) + &g("stat", "16") + &tail;
			body += &g("systexpression", &system);
			(built_on, id) = (vec![id], id + 1);
		}
		let (kind, own_expressions) = if parametric {
			("graph3dp", empty(&["expx", "expy", "expz", "prex", "prey", "prez"]))
		} else {
			("graph3d", String::new())
		};
		let extent = ranges.iter().flat_map(range_fields).map(|(k, v)| g(k, &v));
		let look: String = look.fields(parametric).iter().map(|(k, v)| g(k, v)).collect();
		let graph = own(id)
			+ &on(&built_on)
			+ &g(&format!("{kind}_e"), &extent.collect::<String>())
			+ &own_expressions
			+ &look
			+ &g("alas", "2")
			+ &g("asho", "1")
			+ &g("lbl", "")
			+ &g("stat", "0")
			+ &tail;
		let label = own(id + 1)
			+ &on(&[id])
			+ &g(
				if parametric { "lbl_g3dp" } else { "lbl_g3d" },
				&zeros(&["t", "dx", "dy"]),
			)
			+ &g("chrs", &xml::escape(&chrs))
			+ &g("deta", "1")
			+ &g("atta", "1")
			+ &zeros(&["x", "y", "w", "h"])
			+ &g("atco", &line)
			+ &g("afon", "0")
			+ &g("asho", "1")
			+ &g("ldis", "1")
			+ &zeros(&["tgtr", "tgtb", "tgfr", "tgfb"])
			+ &g("lbl", "")
			+ &g("stat", "0")
			+ &tail;
		body += &(g(kind, &graph) + &g("label", &label));
		let parsed =
			xml::parse(&format!("<objs xmlns:{}=\"{}\">{body}</objs>", ns.prefix(), ns.uri())).map_err(|error| {
				Error::Xml {
					entry: "Graphs".into(),
					error,
				}
			})?;
		objs.self_closing = false;
		objs.children
			.extend(parsed.root.children.into_iter().filter(|c| c.as_element().is_some()));
		let fig = child_mut(w, ns, "fig").ok_or_else(|| structure("gg:fig"))?;
		let colour = ns
			.text(fig, "gcid")
			.and_then(|t| parse_number(&t))
			.map_or(-1, |v| v as i64)
			+ 1;
		set_text(fig, ns, "gcid", &colour.rem_euclid(COLOURS.len() as i64).to_string());
		if let Some(tool) = child_mut(fig, ns, "tool").and_then(|t| child_mut(t, ns, "Tool3DGrapher")) {
			let key = if parametric { "phs" } else { "dhs" };
			let history = format!("{}*{}*", ns.text(tool, key).unwrap_or_default(), names.join("*"));
			set_child_text(tool, ns, key, &history, &["vis", "dhs"]);
		}
		Look3d::NEW.wire
	};
	for (name, (body, _)) in names.iter().zip(&bodies) {
		let mut v = Variable::new(name, VarKind::Function, &nspire_math::to_linear(body));
		v.params = Some(params.into());
		sym::set(root, &v)?;
		set_sym_colour(root, name, wire);
		redefine_function(root, &v)?;
	}
	Ok(())
}
