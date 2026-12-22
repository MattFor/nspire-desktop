//! The differential equations of a Graphs page: up to eight unknowns `y1'=…` in one system, its field and its
//! solution curves. The page holds the bodies, the system and a `graphdfq` per solution; the problem holds the
//! settings and the initial conditions in the variable `de1`, and the bodies as the functions `y1p`.

use super::{
	COLOURS, Error, LabelObject, Ns, Page, Variable, append, attribute, by_parent, fields, free_ids, id_of, invalid,
	object, objs_mut, parse_number, read, stored_bodies, structure, sym, ti_number,
};
use crate::xml::Element;
use nspire_math::MathNode;

/// The unknowns a system can have.
pub const MAX_EQUATIONS: usize = 8;

/// The initial conditions a system can have.
pub const MAX_STARTS: usize = 4;

/// `f` bit of a system's variable.
const FLAG_SYSTEM: u32 = 0x10_0000;

/// What TI's `Differential Equation` dialog sets.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffEqSettings {
	/// Solution Method: Runge-Kutta instead of Euler.
	pub runge_kutta: bool,
	/// Field: 0 none, 1 slope, 2 direction.
	pub field: u8,
	/// Axes ▸ Custom: what the x and the y axis show, `x` or an unknown.
	pub axes: Option<[String; 2]>,
	/// Plot Start, Plot End and Plot Step.
	pub range: [f64; 3],
	/// Field Resolution: the field's lines across the page.
	pub resolution: u32,
	/// Iterations Between Plot Step.
	pub iterations: u32,
	/// Error Tolerance.
	pub tolerance: f64,
	/// Direction Field at x=.
	pub at: f64,
}

impl Default for DiffEqSettings {
	fn default() -> DiffEqSettings {
		DiffEqSettings {
			runge_kutta: false,
			field: 1,
			axes: None,
			range: [-10.0, 10.0, 0.1],
			resolution: 14,
			iterations: 1,
			tolerance: 0.001,
			at: 0.0,
		}
	}
}

impl DiffEqSettings {
	/// The two custom axes as [`Solution::axes`].
	fn custom(&self) -> Option<[usize; 2]> {
		let [x, y] = self.axes.as_ref()?;
		Some([DiffEq::axis(x)?, DiffEq::axis(y)?])
	}

	/// TI's message for the first value it refuses.
	///
	/// # Errors
	/// The message.
	pub fn check(&self) -> Result<(), &'static str> {
		let [start, end, step] = self.range;
		let refused = [
			(!start.is_finite(), "Invalid plot start"),
			(!end.is_finite() || end <= start, "Invalid plot end"),
			(
				!(step.is_finite() && step > 0.0) || (end - start) / step > 100_000.0,
				"Invalid plot step",
			),
			(!(1..=100).contains(&self.resolution), "Invalid field resolution"),
			(
				!(1..=1000).contains(&self.iterations),
				"Invalid iterations between steps",
			),
			(
				!(self.tolerance.is_finite() && self.tolerance > 0.0),
				"Invalid error tolerance",
			),
			(!self.at.is_finite(), "Invalid direction field"),
			(
				self.axes.as_ref().is_some_and(|[x, y]| x == y),
				"Custom axes cannot be identical",
			),
			(
				self.field == 2 && self.axes.as_ref().is_some_and(|a| a.iter().any(|n| n == "x")),
				"Custom axis for direction field cannot be x",
			),
		];
		refused.iter().find(|r| r.0).map_or(Ok(()), |r| Err(r.1))
	}
}

/// An equation `y1'=…`.
#[derive(Debug, Clone, PartialEq)]
pub struct Equation {
	/// The body in x and the unknowns, as typed.
	pub expr: String,
	/// Whether its solution curves are drawn.
	pub visible: bool,
}

/// Where a solution starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
	/// x₀, the same for every unknown.
	pub x: f64,
	/// The value of each unknown there, in the order of the equations.
	pub y: Vec<f64>,
}

/// How a solution curve is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
	/// The start it belongs to.
	pub start: usize,
	/// What it plots along x and y: 0 is x, 1 is y1.
	pub axes: [usize; 2],
	/// The colour as TI stores it (`alco`).
	pub colour: u32,
	/// Whether it is drawn.
	pub visible: bool,
	/// Line weight and style, as [`super::Function`].
	pub weight: u8,
	/// Line style.
	pub style: u8,
	/// The `graphdfq` object's id.
	pub id: u32,
	/// Its label's offset in page units from the start's dot.
	pub label: [f64; 2],
}

/// The page's system of differential equations.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DiffEq {
	/// `de1`; empty for a new one.
	pub name: String,
	/// `y1` to `y8`; `None` for one not defined.
	pub equations: Vec<Option<Equation>>,
	/// The dialog's settings.
	pub settings: DiffEqSettings,
	/// The initial conditions.
	pub starts: Vec<Start>,
	/// The solution curves; an edit takes the looks of those that stay from here.
	pub solutions: Vec<Solution>,
}

impl DiffEq {
	/// The unknowns drawn, counted from 0.
	pub fn drawn(&self) -> Vec<usize> {
		let shown = |e: &Option<Equation>| e.as_ref().is_some_and(|e| e.visible);
		(0..self.equations.len())
			.filter(|&i| shown(&self.equations[i]))
			.collect()
	}

	/// The unknown `name` counted from 1, 0 for `x`.
	pub fn axis(name: &str) -> Option<usize> {
		match name {
			"x" => Some(0),
			_ => name
				.strip_prefix('y')
				.and_then(|n| n.parse().ok())
				.filter(|n| (1..=MAX_EQUATIONS).contains(n)),
		}
	}

	/// What each solution curve of a start plots, `[x axis, y axis]`.
	pub fn plots(&self) -> Vec<[usize; 2]> {
		match &self.settings.axes {
			Some(_) => self.settings.custom().into_iter().collect(),
			None => self.drawn().into_iter().map(|i| [0, i + 1]).collect(),
		}
	}
}

/// The `x` field of a system's variable cut at its commas; a quoted name is one piece without its quotes.
fn pieces(text: &str) -> Vec<String> {
	let mut out = Vec::new();
	for (i, part) in text.split('"').enumerate() {
		if i % 2 == 1 {
			out.push(part.to_owned());
		} else {
			out.extend(
				part.split(',')
					.filter(|p| !p.trim().is_empty())
					.map(|p| p.trim().to_owned()),
			);
		}
	}
	out
}

/// The `x` field of a system's variable.
struct Stored {
	settings: DiffEqSettings,
	/// The unknowns with an equation.
	names: Vec<String>,
	starts: Vec<Start>,
	/// Bit i is off while the box of unknown i is not ticked.
	ticked: i64,
}

/// Reads the `x` field `text`; what is missing stays as a new system has it.
fn settings_of(text: &str) -> Stored {
	let mut list = pieces(text).into_iter();
	let number = |t: Option<String>| t.and_then(|t| parse_number(&t));
	let count = |t: Option<String>| number(t).unwrap_or(0.0).clamp(0.0, MAX_EQUATIONS as f64) as usize;
	let new = DiffEqSettings::default();
	let head: Vec<Option<f64>> = (0..10).map(|_| number(list.next())).collect();
	let value = |i: usize, or: f64| head[i].unwrap_or(or);
	let mut settings = DiffEqSettings {
		runge_kutta: head[0] == Some(1.0),
		field: value(1, 1.0).clamp(0.0, 2.0) as u8,
		axes: None,
		range: [value(3, new.range[0]), value(4, new.range[1]), value(5, new.range[2])],
		resolution: value(6, 14.0).clamp(1.0, 100.0) as u32,
		iterations: value(7, 1.0).clamp(1.0, 1000.0) as u32,
		tolerance: head[8].filter(|t| *t > 0.0).unwrap_or(new.tolerance),
		at: value(9, 0.0),
	};
	// `2,"y1,y2"`, and `0,""` without one.
	list.next();
	let names: Vec<String> = list
		.next()
		.unwrap_or_default()
		.split(',')
		.filter(|n| DiffEq::axis(n).is_some())
		.map(str::to_owned)
		.collect();
	let count = count(list.next());
	let xs: Vec<Option<f64>> = (0..count).map(|_| number(list.next())).collect();
	// Every start of y1, then every start of y2.
	let mut ys: Vec<Vec<Option<f64>>> = vec![Vec::new(); xs.len()];
	for _ in &names {
		ys.iter_mut().for_each(|y| y.push(number(list.next())));
	}
	let starts = xs
		.into_iter()
		.zip(ys)
		.filter_map(|(x, y)| {
			Some(Start {
				x: x?,
				y: y.into_iter().collect::<Option<_>>()?,
			})
		})
		.collect();
	// `1`, the boxes, `4,1` (`1,1` with custom axes) and the two axes.
	list.next();
	let ticked = number(list.next()).unwrap_or(-1.0) as i64;
	if head[2] == Some(1.0) {
		let axes: Vec<String> = list.filter(|n| DiffEq::axis(n).is_some()).collect();
		if let [x, y, ..] = axes.as_slice() {
			settings.axes = Some([x.clone(), y.clone()]);
		}
	}
	Stored {
		settings,
		names,
		starts,
		ticked,
	}
}

fn variable_text(de: &DiffEq) -> String {
	let s = &de.settings;
	let names: Vec<String> = (1..=de.equations.len()).map(|i| format!("y{i}")).collect();
	let hidden = de.equations.iter().enumerate();
	let hidden: i64 = hidden
		.filter(|(_, e)| e.as_ref().is_some_and(|e| !e.visible))
		.map(|(i, _)| 1 << i)
		.sum();
	let mut out = vec![
		u8::from(s.runge_kutta).to_string(),
		s.field.to_string(),
		u8::from(s.axes.is_some()).to_string(),
		ti_number(s.range[0]),
		ti_number(s.range[1]),
		ti_number(s.range[2]),
		s.resolution.to_string(),
		if s.runge_kutta { 0 } else { s.iterations }.to_string(),
		ti_number(s.tolerance),
		ti_number(s.at),
		names.len().to_string(),
		format!("\"{}\"", names.join(",")),
		de.starts.len().to_string(),
	];
	out.extend(de.starts.iter().map(|p| ti_number(p.x)));
	let unknown = |i: usize| de.starts.iter().filter_map(move |p| p.y.get(i));
	out.extend((0..names.len()).flat_map(unknown).map(|v| ti_number(*v)));
	out.push("1".into());
	out.push(ti_number((-1 - hidden) as f64));
	let [x, y] = s.axes.clone().unwrap_or([String::new(), "y1".into()]);
	let curves = if s.axes.is_some() { 1 } else { MAX_STARTS };
	format!("{},{curves},1,\"{x}\",\"{y}\"1,2,", out.join(","))
}

impl crate::Document {
	/// The system of differential equations of the Graphs page on `pane`, when it has one.
	pub fn diff_eq(&self, pane: crate::PaneId) -> Option<DiffEq> {
		let p = self.pane(pane).ok()?;
		let w = p.element();
		let ns = Ns::of(w, "urn:TI.GeoGrapher")?;
		let objs = super::objs(w, &ns)?;
		let system = objs.elements().find(|e| is_system(e, &ns))?;
		let name = ns.text(system, "lbl")?.trim().to_lowercase();
		let ids = super::parents(system, &ns);
		let bodies = super::by_id(objs, &ns, "expression");
		let problem = self.problem(pane.problem).ok()?;
		let Stored {
			settings,
			names,
			starts,
			ticked,
		} = settings_of(&sym::extra(problem.element(), &name).unwrap_or_default());
		let vars = problem.variables();
		let mut equations: Vec<Option<Equation>> = ids
			.iter()
			.take(MAX_EQUATIONS)
			.enumerate()
			.map(|(i, id)| {
				// TI keeps the body of an equation added later in its variable only.
				let kept = || {
					let var = format!("y{}p", i + 1);
					let named = names.iter().any(|n| DiffEq::axis(n) == Some(i + 1));
					let var = vars.iter().find(|v| named && sym::same_name(&v.name, &var))?;
					Some(var.value.clone())
				};
				let text = ns.text(bodies.get(id)?, "expr").filter(|t| !t.trim().is_empty());
				Some(Equation {
					expr: text.or_else(kept)?,
					visible: (ticked >> i) & 1 == 1,
				})
			})
			.collect();
		while equations.last().is_some_and(Option::is_none) {
			equations.pop();
		}
		let mut solutions = solutions_of(objs, &ns);
		// With custom axes the columns are those of the two axes.
		if let Some(axes) = settings.custom() {
			for s in solutions.iter_mut().filter(|s| s.axes == [0, 1]) {
				s.axes = axes;
			}
		}
		Some(DiffEq {
			name,
			equations,
			settings,
			starts,
			solutions,
		})
	}
}

fn solutions_of(objs: &Element, ns: &Ns) -> Vec<Solution> {
	let labels = by_parent(objs, ns, "label");
	objs.elements()
		.filter(|g| ns.is(g, "graphdfq"))
		.filter_map(|g| {
			let number = |k: &str| ns.text(g, k).and_then(|t| t.trim().parse::<usize>().ok());
			let id = id_of(g, ns)?;
			let hung = labels.get(&id).and_then(|l| ns.child(l, "lbl_gdfq"));
			let offset = |k: &str| {
				hung.and_then(|h| ns.text(h, k))
					.and_then(|t| parse_number(&t))
					.unwrap_or(0.0)
			};
			Some(Solution {
				start: number("dsln")?.checked_sub(1)?,
				axes: [number("deq1")?.checked_sub(1)?, number("deq2")?.checked_sub(1)?],
				colour: ns
					.text(g, "alco")
					.and_then(|c| c.trim().parse().ok())
					.unwrap_or(COLOURS[0].1),
				visible: ns.text(g, "asho").is_none_or(|v| v.trim() != "0"),
				weight: attribute(g, ns, "apth"),
				style: attribute(g, ns, "apst"),
				id,
				label: [offset("dx"), offset("dy")],
			})
		})
		.collect()
}

/// Whether `e` is a system `DE1`. Parametric graphs, scatter plots and Custom sequences have a `systexpression` too.
fn is_system(e: &Element, ns: &Ns) -> bool {
	let name = ns.text(e, "lbl").unwrap_or_default().trim().to_lowercase();
	ns.is(e, "systexpression") && name.strip_prefix("de").is_some_and(|n| n.parse::<u32>().is_ok())
}

/// Whether `e` is an object of the page's system.
fn is_part(e: &Element, ns: &Ns, bodies: &[u32]) -> bool {
	is_system(e, ns)
		|| ["diffeqfoc", "graphdfq"].iter().any(|k| ns.is(e, k))
		|| ns.child(e, "lbl_gdfq").is_some()
		|| ns.child(e, "pton_gdfq_it").is_some()
		|| (ns.is(e, "expression") && id_of(e, ns).is_some_and(|id| bodies.contains(&id)))
}

/// Defines the page's system anew; without an equation it goes away. Its variables follow.
pub(super) fn set_diff_eq(root: &mut Element, path: [usize; 2], ns: &Ns, mut de: DiffEq) -> Result<(), Error> {
	while de.equations.last().is_some_and(Option::is_none) {
		de.equations.pop();
	}
	de.settings.check().map_err(invalid)?;
	let unknowns = de.equations.len();
	if unknowns > MAX_EQUATIONS {
		return Err(invalid("Max number of differential equations reached"));
	}
	if de.starts.len() > MAX_STARTS {
		return Err(invalid("Max number of initial conditions reached"));
	}
	let complete = |s: &Start| s.y.len() == unknowns && s.x.is_finite() && s.y.iter().all(|v| v.is_finite());
	if !de.starts.iter().all(complete) {
		return Err(invalid("Wrong number of initial conditions"));
	}
	let params = (1..=unknowns).fold("x".to_owned(), |t, i| format!("{t},y{i}"));
	let mut bodies = Vec::new();
	for e in &de.equations {
		let node = e.as_ref().map(|e| nspire_math::parse(&e.expr)).transpose();
		let node: Option<MathNode> = node.map_err(|_| invalid("Invalid math expression"))?;
		bodies.push(match node {
			Some(n) => {
				let (n, stored) = stored_bodies(vec![n])?.remove(0);
				Some((nspire_math::to_linear(&n), stored))
			}
			None => None,
		});
	}
	let w = root.element(&path).ok_or_else(|| structure("pane"))?;
	let page = read(w, ns);
	let objs = super::objs(w, ns).ok_or_else(|| structure("Graphs page without objects"))?;
	let system = objs.elements().find(|e| is_system(e, ns));
	let old_bodies = system.map(|s| super::parents(s, ns)).unwrap_or_default();
	let old_name = system.and_then(|s| ns.text(s, "lbl")).map(|n| n.trim().to_lowercase());
	let parts = objs.elements().filter(|e| is_part(e, ns, &old_bodies));
	let (first, old_count) = parts.fold((u32::MAX, 0), |(low, n), e| {
		(low.min(id_of(e, ns).unwrap_or(u32::MAX)), n + 1)
	});
	let taken = sym::read(root);
	let name = old_name.unwrap_or_else(|| {
		(1..)
			.map(|n| format!("de{n}"))
			.find(|n| !taken.iter().any(|v| sym::same_name(&v.name, n)))
			.unwrap_or_default()
	});
	let gone: Vec<String> = taken
		.iter()
		.map(|v| v.name.clone())
		.filter(|n| sym::same_name(n, &name) || n.to_lowercase().starts_with(&format!("{name}.")))
		.collect();
	for n in gone {
		sym::remove(root, &n);
	}
	for i in unknowns..old_bodies.len() {
		sym::remove(root, &format!("y{}p", i + 1));
	}
	let objs = objs_mut(root.element_mut(&path).ok_or_else(|| structure("pane"))?, ns)?;
	objs.children
		.retain(|c| c.as_element().is_none_or(|e| !is_part(e, ns, &old_bodies)));
	if de.equations.iter().all(Option::is_none) {
		return Ok(());
	}
	let plots = de.plots();
	let curves = plots.len().max(1) * MAX_STARTS;
	let count = (MAX_EQUATIONS + 2 + 3 * curves) as u32;
	// The same ids while the count stays, so an edit back gives the page it came from.
	let id = if old_count == count {
		first
	} else {
		free_ids(objs, ns, count)?
	};
	let graphs = page.functions.len() + page.curves.len() + page.relations.len() + page.sequences.len();
	let body = new_objects(
		ns.prefix(),
		id,
		&de,
		&bodies,
		(&name, &params),
		graphs + page.scatters.len(),
		|at| {
			(
				Page::new(page.window, page.surface).to_page(at),
				super::sequence::outside(page.window, at),
			)
		},
	);
	append(objs, ns, &body)?;
	let mut v = Variable::new(&name, sym::VarKind::String, "\"DIFEQ\"");
	v.flags = FLAG_SYSTEM;
	sym::set(root, &v)?;
	sym::set_extra(root, &name, &variable_text(&de));
	for (i, b) in bodies.iter().enumerate() {
		let var = format!("y{}p", i + 1);
		match b {
			Some((linear, _)) => {
				let mut v = Variable::new(&var, sym::VarKind::Function, linear);
				v.params = Some(params.clone());
				sym::set(root, &v)?;
			}
			None => {
				sym::remove(root, &var);
			}
		}
	}
	Ok(())
}

/// Every object of a system from id `first` on; `place` gives a point's place in page units and whether it is
/// outside the window.
fn new_objects(
	p: &str,
	first: u32,
	de: &DiffEq,
	bodies: &[Option<(String, String)>],
	(name, params): (&str, &str),
	graphs: usize,
	place: impl Fn([f64; 2]) -> ([f64; 2], bool),
) -> String {
	let mut out = String::new();
	for i in 0..MAX_EQUATIONS {
		let body = bodies.get(i).and_then(Option::as_ref).map(|b| b.1.as_str());
		let label = format!("y{}p", i + 1);
		let text = body.unwrap_or_default();
		let inner = format!("<{p}:r_expr></{p}:r_expr>")
			+ &fields(
				p,
				&[
					("expr", text),
					("prms", if body.is_some() { params } else { "" }),
					("xtpe", if body.is_some() { "1" } else { "0" }),
					("acol", "65536"),
					("relv", text),
					("lbl", if body.is_some() { &label } else { "" }),
					("stat", if body.is_some() { "8208" } else { "16" }),
				],
			);
		out += &object(p, "expression", first + i as u32, &inner);
	}
	let system = first + MAX_EQUATIONS as u32;
	let parents: String = (first..system).map(|id| format!("{id} ")).collect();
	let upper = name.to_uppercase();
	out += &object(
		p,
		"systexpression",
		system,
		&(format!("<{p}:par>{parents}</{p}:par><{p}:r_systexpr></{p}:r_systexpr>")
			+ &fields(p, &[("lbl", &upper), ("stat", "73744")])),
	);
	out += &object(
		p,
		"diffeqfoc",
		system + 1,
		&(format!("<{p}:par>1 {system} </{p}:par><{p}:rdfqfoc></{p}:rdfqfoc>")
			+ &fields(p, &[("asho", "1"), ("lbl", &format!("{name}_1")), ("stat", "73744")])),
	);
	let plots = de.plots();
	let plots = if plots.is_empty() { vec![[0, 1]] } else { plots };
	for (n, (axes, start)) in plots
		.iter()
		.flat_map(|a| (0..MAX_STARTS).map(move |s| (a, s)))
		.enumerate()
	{
		let id = system + 2 + 3 * n as u32;
		let old = de.solutions.iter().find(|s| (s.axes, s.start) == (*axes, start));
		let colour = old
			.map_or(COLOURS[(graphs + n) % COLOURS.len()].1, |s| s.colour)
			.to_string();
		let look = |v: Option<u8>| v.unwrap_or(0).to_string();
		let custom = de.settings.axes.is_some();
		let columns = if custom { [0, 1] } else { *axes };
		out += &object(
			p,
			"graphdfq",
			id,
			&(format!(
				"<{p}:par>{} </{p}:par><{p}:obj_seq><{p}:i>{n}</{p}:i></{p}:obj_seq>",
				system + 1
			) + &fields(
				p,
				&[
					("dfqn", &upper),
					("dsln", &(start + 1).to_string()),
					("deq1", &(columns[0] + 1).to_string()),
					("deq2", &(columns[1] + 1).to_string()),
					("alco", &colour),
					("apst", &look(old.map(|s| s.style))),
					("apth", &look(old.map(|s| s.weight))),
					("asho", if old.is_none_or(|s| s.visible) { "1" } else { "0" }),
					("adst", "2"),
					("ansy", "2"),
					("adcn", "0"),
					("lbl", ""),
					("stat", "64"),
				],
			)),
		);
		let at = de.starts.get(start).filter(|_| !de.drawn().is_empty()).map(|s| {
			axes.map(|a| {
				if a == 0 {
					s.x
				} else {
					s.y.get(a - 1).copied().unwrap_or(0.0)
				}
			})
		});
		let (page, outside) = at.map_or(([0.0; 2], false), &place);
		let part = |axis: usize| format!("y{axis}_{}", start + 1);
		let text = match at {
			Some(_) if custom => format!("({},{})", part(axes[0]), part(axes[1])),
			Some(_) => part(axes[1]),
			None => String::new(),
		};
		let [dx, dy] = old.map_or([0.0; 2], |s| s.label);
		out += &LabelObject {
			id: id + 1,
			on: id,
			constructor: (
				"lbl_gdfq",
				&[("t", "0"), ("dx", &ti_number(dx)), ("dy", &ti_number(dy))],
			),
			text: &text,
			at: [page[0] + dx, page[1] + dy],
			size: [
				match at {
					Some(_) if custom => 7.849_056_603_773_6,
					Some(_) => 3.320_754_716_981_1,
					None => 1.610_062_893_081_8,
				},
				2.213_836_477_987_4,
			],
			colour: colour.parse().unwrap_or(COLOURS[0].1),
			stat: if outside { "16" } else { "0" },
		}
		.xml(p);
		let [x, y] = at.unwrap_or([0.0; 2]).map(ti_number);
		let n = de.starts.get(start).filter(|_| at.is_some()).map_or(0.0, |s| s.x);
		out += &object(
			p,
			"point",
			id + 2,
			&(format!(
				"<{p}:par>{id} </{p}:par><{p}:pton_gdfq_it>{}</{p}:pton_gdfq_it>",
				fields(p, &[("n", &ti_number(n)), ("xic", &x), ("yic", &y), ("iniv", "*")])
			) + &fields(
				p,
				&[
					("x", &ti_number(page[0])),
					("y", &ti_number(page[1])),
					("acol", &colour),
					("adst", "7"),
					("ansy", "7"),
					("asho", if at.is_some() { "1" } else { "0" }),
					("aloc", "0"),
					("lbl", ""),
					("stat", "0"),
				],
			)),
		);
	}
	out
}

/// The variables of the system on the page `w`: what TI removes with it.
pub(super) fn variables_of(w: &Element, ns: &Ns) -> Vec<String> {
	let Some(objs) = super::objs(w, ns) else {
		return Vec::new();
	};
	let name = objs
		.elements()
		.find(|e| is_system(e, ns))
		.and_then(|e| ns.text(e, "lbl"));
	let Some(name) = name.map(|n| n.trim().to_lowercase()) else {
		return Vec::new();
	};
	(1..=MAX_EQUATIONS).map(|i| format!("y{i}p")).chain([name]).collect()
}

/// The `graphdfq` drawn as `name` (`y1_2`).
pub(super) fn solution_id(objs: &Element, ns: &Ns, name: &str) -> Option<u32> {
	let (unknown, start) = name.split_once('_')?;
	let mut of_start = solutions_of(objs, ns);
	of_start.retain(|s| Some(s.start + 1) == start.parse().ok());
	let named = of_start.iter().find(|s| Some(s.axes[1]) == DiffEq::axis(unknown));
	// A curve on custom axes is the only one of its start, whatever its columns are.
	named.or(of_start.first()).map(|s| s.id)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn equation(text: &str, visible: bool) -> Option<Equation> {
		Some(Equation {
			expr: text.into(),
			visible,
		})
	}

	/// What TI 6.3 saved for y1'=0.2*y1 with (0,1), without an initial condition, with Runge-Kutta from (1,2), and with
	/// y2'=-y1 beside it: its box not ticked, with two initial conditions, then on custom axes with a direction field.
	#[test]
	fn tis_settings_are_read_and_written() {
		let text = |head: &str, tail: &str| format!("{head}\"y1{tail}\"1,2,").replace('-', "\u{2212}");
		let start = |x: f64, y: &[f64]| Start { x, y: y.to_vec() };
		let rk = DiffEqSettings {
			runge_kutta: true,
			..DiffEqSettings::default()
		};
		let custom = DiffEqSettings {
			field: 2,
			axes: Some(["y1".into(), "y2".into()]),
			..rk.clone()
		};
		let one = || vec![equation("0.2*y1", true)];
		let two = || vec![equation("0.2*y1", true), equation("-y1", false)];
		for (saved, settings, equations, starts) in [
			(
				text("0,1,0,-10,10,0.1,14,1,0.001,0,1,", "\",1,0,1,1,-1,4,1,\"\",\"y1"),
				DiffEqSettings::default(),
				one(),
				vec![start(0.0, &[1.0])],
			),
			(
				text("0,1,0,-10,10,0.1,14,1,0.001,0,1,", "\",0,1,-1,4,1,\"\",\"y1"),
				DiffEqSettings::default(),
				one(),
				Vec::new(),
			),
			(
				text("1,1,0,-10,10,0.1,14,0,0.001,0,1,", "\",1,1,2,1,-1,4,1,\"\",\"y1"),
				rk.clone(),
				one(),
				vec![start(1.0, &[2.0])],
			),
			(
				text("1,1,0,-10,10,0.1,14,0,0.001,0,2,", ",y2\",1,1,2,0,1,-3,4,1,\"\",\"y1"),
				rk,
				two(),
				vec![start(1.0, &[2.0, 0.0])],
			),
			(
				text(
					"0,1,0,-10,10,0.1,14,1,0.001,0,2,",
					",y2\",2,0,1,1,2,0,0,1,-3,4,1,\"\",\"y1",
				),
				DiffEqSettings::default(),
				two(),
				vec![start(0.0, &[1.0, 0.0]), start(1.0, &[2.0, 0.0])],
			),
			(
				text("1,2,1,-10,10,0.1,14,0,0.001,0,2,", ",y2\",1,1,2,0,1,-3,1,1,\"y1\",\"y2"),
				custom,
				two(),
				vec![start(1.0, &[2.0, 0.0])],
			),
		] {
			let read = settings_of(&saved);
			assert_eq!((&read.settings, &read.starts), (&settings, &starts), "{saved}");
			assert_eq!(read.names.len(), equations.len(), "{saved}");
			assert_eq!(read.ticked, if equations.len() == 2 { -3 } else { -1 }, "{saved}");
			let de = DiffEq {
				equations,
				settings,
				starts,
				..DiffEq::default()
			};
			assert_eq!(variable_text(&de), saved);
		}
		assert_eq!(settings_of("").settings, DiffEqSettings::default());
	}
}
