//! Numbers with units: `5*_km/_hr`, `x*_m`, lists of them, and the variables and functions that hold them.
//!
//! The units are taken out of an entry: each becomes its size, and the powers of the base units are counted beside
//! the calculation. What the count cannot follow (`solve`, a sum with a free name) goes to the engine with a positive
//! name for each base unit. The result then gets its units back, those of the document's unit system or those after
//! `▶`.

use super::solve::fractions;
use super::{
	GiacCas, condition, free_names, is_relation, itself, map_children, name_key, own_names, split_and, split_or,
	substitute, visit, working_body,
};
use crate::error::CasError;
use crate::giac::translate::{ELEMENTWISE, mangle};
use crate::{Cas, Definition, commands};
use nspire_math::eval::{NoEnvironment, Num, Value, evaluate};
use nspire_math::format::{CalculationMode, DisplaySettings, UnitSystem};
use nspire_math::units::{self, unit_key};
use nspire_math::{BinaryOp, Constant, MathNode, PostfixOp, PrefixOp, SQRT};
use std::collections::{BTreeMap, HashSet};
use std::ops::ControlFlow;
use std::sync::atomic::Ordering;

/// Powers of units, by [`unit_key`]: base units, the temperature scales (they have zero points, so TI keeps them
/// apart), and units nobody defined.
type Dims = BTreeMap<String, f64>;

/// The units TI writes a result in, in the order it looks for them; the first of each pair in SI, the other in
/// Eng/US. `true`: only as a factor, never below the fraction line.
const DERIVED: &[(&str, &str, bool)] = &[
	("F", "F", false),
	("\u{2126}", "\u{2126}", true),
	("siemens", "mho", true),
	("V", "V", false),
	("henry", "henry", false),
	("Wb", "Wb", false),
	("W", "hp", false),
	("J", "Btu", false),
	("Pa", "psi", false),
	("N", "lbf", false),
	("T", "T", false),
	("coul", "coul", false),
];

/// Before the unit's key, the name that stands for it in the engine; nobody can type it.
const BASE: char = '\u{2}';

/// Functions whose result has the unit of their first argument.
const SAME: &[&str] = &[
	"abs",
	"approx",
	"ceiling",
	"conj",
	"cumulativesum",
	"exact",
	"expand",
	"factor",
	"floor",
	"fpart",
	"imag",
	"int",
	"ipart",
	"max",
	"mean",
	"median",
	"min",
	"norm",
	"real",
	"round",
	"stdevpop",
	"stdevsamp",
	"sum",
	"δlist",
];

/// Functions that read a variable's name, not its value.
const NAME_READERS: &[&str] = &["gettype", "getlockinfo", "islocked"];

/// A result with its units beside it.
enum Quantity {
	/// An expression without units (a number, a list, a matrix) times these units.
	One(MathNode, Dims),
	/// Elements that measure different things.
	List(Vec<Quantity>),
	Matrix(Vec<Vec<Quantity>>),
	/// An engine result that still holds [`BASE`] names.
	Open(MathNode),
}

/// Why the units of an expression could not be counted.
enum Stop {
	/// The sides of a sum or a comparison measure different things.
	Mismatch,
	/// Not one of the operations known here.
	Unknown,
	Error(CasError),
}

impl From<CasError> for Stop {
	fn from(e: CasError) -> Self {
		Stop::Error(e)
	}
}

/// What follows `▶`: its size, its units, and the names to show.
struct Target {
	size: MathNode,
	dims: Dims,
	names: Vec<(String, f64)>,
}

fn times(a: MathNode, b: MathNode) -> MathNode {
	let one = |n: &MathNode| *n == MathNode::int(1);
	match (one(&a), one(&b)) {
		(true, _) => b,
		(_, true) => a,
		_ => MathNode::binary(BinaryOp::Mul, a, b),
	}
}

fn over(a: MathNode, b: MathNode) -> MathNode {
	if b == MathNode::int(1) {
		a
	} else {
		MathNode::binary(BinaryOp::Div, a, b)
	}
}

/// `a` times `b` to the power `k`, for the powers of units.
fn product(a: &Dims, b: &Dims, k: f64) -> Dims {
	let mut out = a.clone();
	for (u, e) in b {
		*out.entry(u.clone()).or_insert(0.0) += e * k;
	}
	out.retain(|_, e| *e != 0.0);
	out
}

fn single(key: &str) -> Dims {
	Dims::from([(key.to_owned(), 1.0)])
}

/// A size as a node, with all its digits (Exact mode reads the decimal as a fraction).
fn number(x: f64) -> MathNode {
	let text = format!("{x}");
	let text = if text.contains('.') { text } else { text + "." };
	nspire_math::parse(&text).unwrap_or_else(|_| commands::float(x))
}

/// `x`, or in Exact mode the expression `exact` (empty: `x` is a short decimal).
fn exact_or(exact: &str, x: f64, s: &DisplaySettings) -> MathNode {
	match nspire_math::parse(exact) {
		Ok(n) if s.calculation == CalculationMode::Exact => n,
		_ => number(x),
	}
}

fn base_dims(d: units::Dimension) -> Dims {
	units::BASE_UNITS
		.iter()
		.zip(d.0)
		.filter(|(_, e)| *e != 0)
		.map(|(u, e)| (unit_key(u), f64::from(e)))
		.collect()
}

/// The scale of a lone temperature (`_°C`, `_°F`, `_°K` or `_°R`).
fn temperature(d: &Dims) -> Option<&'static units::Unit> {
	let (u, e) = d.first_key_value()?;
	units::unit(u).filter(|u| d.len() == 1 && *e == 1.0 && u.category == "Temperature")
}

/// Whether a unit is written in `n`.
pub(super) fn has_unit(n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| found |= matches!(c, MathNode::Unit(_)));
	found
}

fn has_base(n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| {
		found |= matches!(c, MathNode::Symbol(s) if s.starts_with(BASE))
	});
	found
}

/// `num/den` of the units, in TI's order (by name without case).
fn written(mut names: Vec<(String, f64)>) -> MathNode {
	names.sort_by_key(|(u, _)| unit_key(u));
	let power = |(u, e): &(String, f64)| {
		let (u, e) = (MathNode::Unit(u.clone()), e.abs());
		if e == 1.0 {
			u
		} else if e == 0.5 {
			MathNode::call(SQRT, vec![u])
		} else if e.fract() == 0.0 {
			MathNode::binary(BinaryOp::Pow, u, MathNode::int(e as u64))
		} else {
			MathNode::binary(BinaryOp::Pow, u, commands::float(e))
		}
	};
	let side = |up: bool| names.iter().filter(|(_, e)| (*e > 0.0) == up).map(power).reduce(times);
	match (side(true), side(false)) {
		(num, Some(den)) => MathNode::binary(BinaryOp::Div, num.unwrap_or(MathNode::int(1)), den),
		(Some(num), None) => num,
		(None, None) => MathNode::int(1),
	}
}

/// `value` times `units`: a product without a fraction line is written flat (`5.*_ft*_lb`), as TI does.
fn joined(value: MathNode, units: MathNode) -> MathNode {
	match units {
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => MathNode::binary(BinaryOp::Mul, joined(value, *lhs), *rhs),
		MathNode::Number(_) => value,
		other => MathNode::binary(BinaryOp::Mul, value, other),
	}
}

/// The size (in base units) and the names of the units that a result of these dimensions shows in.
fn canonical(d: &Dims, s: &DisplaySettings) -> (MathNode, Vec<(String, f64)>) {
	let us = s.unit_system == UnitSystem::EngUs;
	let mut left = d.clone();
	let mut names: Vec<(String, f64)> = Vec::new();
	if *d == Dims::from([("s".to_owned(), -1.0)]) {
		return (MathNode::int(1), vec![("Hz".into(), 1.0)]);
	}
	for (si, eng, factor_only) in DERIVED {
		let Some(u) = units::unit(si) else { continue };
		let of = base_dims(u.dimension);
		for sign in [1.0, -1.0] {
			let fits = |(k, e): (&String, &f64)| (left.get(k).unwrap_or(&0.0) / e * sign).floor();
			let k = of.iter().map(fits).fold(f64::INFINITY, f64::min);
			if k < 1.0 || sign < 0.0 && *factor_only {
				continue;
			}
			left = product(&left, &of, -sign * k);
			names.push(((if us { eng } else { si }).to_string(), sign * k));
		}
	}
	for (k, e) in left {
		let name = match k.as_str() {
			"m" if us => "ft",
			"kg" if us => "lb",
			k => units::unit(k).map_or(k, |u| u.name),
		};
		names.push((name.to_owned(), e));
	}
	let size = names
		.iter()
		.filter_map(|(u, e)| {
			let u = units::unit(u).filter(|u| us && u.factor != 1.0 && u.category != "Temperature")?;
			let size = exact_or(u.exact, u.factor, s);
			Some(match *e {
				1.0 => size,
				e => MathNode::binary(BinaryOp::Pow, size, commands::float(e)),
			})
		})
		.fold(MathNode::int(1), times);
	(size, names)
}

/// A product of units, numbers and [`BASE`] names, as a factor without them and their powers.
fn gather(n: &MathNode) -> Option<(MathNode, Dims)> {
	if !has_base(n) {
		return Some((n.clone(), Dims::new()));
	}
	Some(match n {
		MathNode::Symbol(u) => (MathNode::int(1), single(u.strip_prefix(BASE)?)),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => {
			let (v, d) = gather(arg)?;
			(MathNode::negate(v), d)
		}
		MathNode::Call { name, args } if args.len() == 1 && (name == SQRT || name.eq_ignore_ascii_case("abs")) => {
			let (v, d) = gather(&args[0])?;
			let k = if name == SQRT { 0.5 } else { 1.0 };
			(MathNode::call(name, vec![v]), product(&Dims::new(), &d, k))
		}
		// Branches in the same units, under conditions without any. TI leaves numbers in the branches, and the engine
		// takes q=3 for false.
		MathNode::Call { name, args } if name.eq_ignore_ascii_case("piecewise") => {
			let is_value = |i: usize| i.is_multiple_of(2);
			let mut equation = false;
			visit(n, &mut |c| {
				equation |= matches!(
					c,
					MathNode::Binary {
						op: BinaryOp::Eq | BinaryOp::Ne,
						..
					}
				);
			});
			if equation || args.iter().step_by(2).all(|v| letters(v).is_empty()) {
				return None;
			}
			let parts: Vec<_> = args.iter().map(gather).collect::<Option<_>>()?;
			let d = parts[0].1.clone();
			let fits = |(i, (_, of)): (usize, &(MathNode, Dims))| if is_value(i) { *of == d } else { of.is_empty() };
			if !parts.iter().enumerate().all(fits) {
				return None;
			}
			let args = parts.into_iter().map(|(v, _)| v).collect();
			(MathNode::call(name, args), d)
		}
		MathNode::Binary { op, lhs, rhs } => {
			let (a, da) = gather(lhs)?;
			let (b, db) = gather(rhs)?;
			match op {
				BinaryOp::Mul => (times(a, b), product(&da, &db, 1.0)),
				BinaryOp::Div => (over(a, b), product(&da, &db, -1.0)),
				BinaryOp::Add | BinaryOp::Sub if da == db => (MathNode::binary(*op, a, b), da),
				BinaryOp::Pow if db.is_empty() => {
					let Ok(Value::Number(k)) = evaluate(rhs, &NoEnvironment, &DisplaySettings::default()) else {
						return None;
					};
					(MathNode::binary(*op, a, b), product(&Dims::new(), &da, k.to_f64()))
				}
				_ => return None,
			}
		}
		_ => return None,
	})
}

/// A unit as the name of a variable (`DelVar _fur`), anything else as it is.
pub(super) fn as_name(n: &MathNode) -> MathNode {
	match n {
		MathNode::Unit(u) => MathNode::Symbol(format!("_{u}")),
		n => n.clone(),
	}
}

impl GiacCas {
	/// `_fur:=201.168*_m`: TI keeps and answers the text, and works it out where the unit is used.
	pub(super) fn define_unit(
		&mut self,
		name: &str,
		value: &MathNode,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		if units::quantity(name).is_some() {
			return Err(CasError::ti(870));
		}
		if name.contains('_') {
			return Err(CasError::ti(620));
		}
		self.define(&format!("_{name}"), Definition::Value(value.clone()), s)?;
		Ok(value.clone())
	}

	/// Answers an entry that mentions a unit, by itself or through a variable or a function (`Break`); any other
	/// comes back (`Continue`), with the variables put in that needed it.
	pub(super) fn units(
		&mut self,
		n: MathNode,
		s: &DisplaySettings,
	) -> Result<ControlFlow<MathNode, MathNode>, CasError> {
		// string() evaluates its argument itself.
		let string = matches!(&n, MathNode::Call { name, .. } if name.eq_ignore_ascii_case("string"));
		if string || !self.reaches_units(&n) {
			return Ok(ControlFlow::Continue(n));
		}
		let first = self.given_units.len();
		let n = self.take_values(n, s).and_then(|n| {
			// The x of solve() is not the stored one.
			let n = own_names(&n, &|v| matches!(self.find(v), Some(Definition::Value(_))));
			self.put_in(&n, s, 0)
		});
		self.given_units.truncate(first);
		let n = n?;
		if !has_unit(&n) {
			return Ok(ControlFlow::Continue(n));
		}
		let (value, target) = match &n {
			MathNode::Binary {
				op: BinaryOp::Convert,
				lhs,
				rhs,
			} if !matches!(rhs.as_ref(), MathNode::Symbol(_) | MathNode::Call { .. }) => (lhs.as_ref(), Some(rhs)),
			_ => (&n, None),
		};
		let q = self.quantity(value, s)?;
		let target = target.map(|t| self.target(t, s)).transpose()?;
		self.shown(q, target.as_ref(), s).map(ControlFlow::Break)
	}

	/// `expr` of `expr|x=3*_m`: the values go to `given_units`, where they count before the stored ones, from left to
	/// right: with x=y and y=z, x is z. A condition stays when it is no value, or is about a variable of a command.
	fn take_values(&mut self, n: MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = &n
		else {
			return Ok(n);
		};
		let own = self.own_variables(lhs);
		let first = self.given_units.len();
		let mut conds = Vec::new();
		split_and(rhs, &mut conds);
		let mut rest = Vec::new();
		for c in conds {
			let Some((v, value)) = condition(c).filter(|(v, _)| !own.contains(&name_key(v))) else {
				rest.push(c.clone());
				continue;
			};
			let typed = value;
			let mut value = self.put_in(typed, s, 0)?;
			if itself(v, &value) {
				if itself(v, typed) || !matches!(value, MathNode::Symbol(_)) {
					return Err(CasError::ti(200));
				}
				// x=y and y=x
				value = typed.clone();
			}
			let given = &mut self.given_units[first..];
			for (_, old) in given.iter_mut() {
				*old = substitute(old, v, &value);
			}
			let old = given
				.iter()
				.find(|(k, _)| *k == name_key(v))
				.map(|(_, old)| old.clone());
			match old {
				// TI takes the first of two values, unless they are known to differ.
				Some(old) => {
					let same = MathNode::binary(BinaryOp::Eq, old, value);
					if self.expression(&same, s)? == MathNode::Constant(Constant::False) {
						return Err(CasError::ti(200));
					}
				}
				None => self.given_units.push((name_key(v), value)),
			}
		}
		let rest = rest.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
		Ok(match rest {
			Some(rest) => MathNode::binary(BinaryOp::With, (**lhs).clone(), rest),
			None => (**lhs).clone(),
		})
	}

	fn given_unit(&self, name: &str) -> Option<&MathNode> {
		let key = name_key(name);
		self.given_units.iter().rev().find(|(k, _)| *k == key).map(|(_, v)| v)
	}

	/// Whether evaluating `n` meets a unit, or a name that a condition gives a value.
	pub(super) fn reaches_units(&self, n: &MathNode) -> bool {
		// Each name once: a function may call itself twice.
		let mut seen = HashSet::new();
		let mut todo = vec![n];
		while let Some(n) = todo.pop() {
			if matches!(n, MathNode::Call { name, .. } if NAME_READERS.contains(&name.to_lowercase().as_str())) {
				continue;
			}
			let mut found = false;
			visit(n, &mut |c| {
				found |= matches!(c, MathNode::Unit(_))
					|| matches!(c, MathNode::Symbol(x) if !self.given_units.is_empty() && self.given_unit(x).is_some());
				if let MathNode::Symbol(x) | MathNode::Call { name: x, .. } = c
					&& !(self.with_units.is_empty() && self.given_units.is_empty())
					&& seen.insert(name_key(x))
					&& let Some(Definition::Value(v) | Definition::Function { body: v, .. }) = self.find(x)
				{
					todo.push(v);
				}
			});
			if found {
				return true;
			}
		}
		false
	}

	/// Break and the time limit end the work of this module too, not only a request to the engine.
	pub(super) fn go_on(&self) -> Result<(), CasError> {
		if self.brk.flag().load(Ordering::Relaxed) {
			Err(CasError::ti(180))
		} else if self.started.elapsed() > self.timeout {
			Err(CasError::Timeout)
		} else {
			Ok(())
		}
	}

	/// The part of `when()` or `piecewise()` whose condition is true; `None` while one is open.
	fn branch(
		&mut self,
		name: &str,
		args: &[MathNode],
		s: &DisplaySettings,
		depth: u32,
	) -> Result<Option<MathNode>, CasError> {
		let when = name.eq_ignore_ascii_case("when");
		let (pairs, rest) = match args {
			[condition, value, rest @ ..] if when => (vec![(condition, value)], rest.first()),
			_ if when => return Ok(None),
			_ => {
				let (pairs, rest) = args.as_chunks::<2>();
				(
					pairs.iter().map(|[value, condition]| (condition, value)).collect(),
					rest.first(),
				)
			}
		};
		for (condition, value) in pairs {
			let condition = self.put_in(condition, s, depth)?;
			if !free_names(&condition).is_empty() {
				return Ok(None);
			}
			match self.expression(&condition, s)? {
				MathNode::Constant(Constant::True) => return Ok(Some(value.clone())),
				MathNode::Constant(Constant::False) => {}
				_ => return Ok(None),
			}
		}
		Ok(Some(rest.cloned().unwrap_or(MathNode::Constant(Constant::Undef))))
	}

	/// `n` with the variables, functions and own units put in that lead to a unit.
	fn put_in(&mut self, n: &MathNode, s: &DisplaySettings, depth: u32) -> Result<MathNode, CasError> {
		// shortcut: TI goes deeper; more needs a stack that grows, and a thread has 2 MiB at the least.
		if depth > 128 {
			return Err(CasError::ti(670));
		}
		self.go_on()?;
		match n {
			MathNode::Unit(u) if units::quantity(u).is_none() => match self.find(&format!("_{u}")) {
				Some(Definition::Value(v)) => {
					let v = v.clone();
					self.put_in(&v, s, depth + 1)
				}
				_ => Ok(n.clone()),
			},
			MathNode::Symbol(x) => match (self.given_unit(x), self.find(x)) {
				(Some(v), _) => Ok(v.clone()),
				(_, Some(Definition::Value(v))) if self.reaches_units(v) => {
					let v = v.clone();
					self.put_in(&v, s, depth + 1)
				}
				_ => Ok(n.clone()),
			},
			MathNode::Call { name, .. } if NAME_READERS.contains(&name.to_lowercase().as_str()) => Ok(n.clone()),
			// The target of a conversion keeps its names.
			MathNode::Binary {
				op: BinaryOp::Convert,
				lhs,
				rhs,
			} => Ok(MathNode::binary(
				BinaryOp::Convert,
				self.put_in(lhs, s, depth)?,
				(**rhs).clone(),
			)),
			MathNode::Call { name, args }
				if name.eq_ignore_ascii_case("when") || name.eq_ignore_ascii_case("piecewise") =>
			{
				match self.branch(name, args, s, depth)? {
					Some(v) => self.put_in(&v, s, depth),
					// A function that calls itself under an open condition has no end.
					None => map_children(n, |c| self.put_in(c, s, depth + 16)),
				}
			}
			MathNode::Call { name, args } => {
				let args: Vec<MathNode> = args
					.iter()
					.map(|a| self.put_in(a, s, depth))
					.collect::<Result<_, _>>()?;
				let units = args.iter().any(has_unit);
				if units && name.eq_ignore_ascii_case("string") {
					return self.expression(&MathNode::call(name, args), s);
				}
				match self.find(name) {
					Some(Definition::Function { params, body })
						if params.len() == args.len() && (units || self.reaches_units(body)) =>
					{
						// Through placeholders, so an argument that names another parameter stays as it is.
						let hold = |i: usize| format!("\u{1}{i}");
						let mut body = working_body(body);
						for (i, p) in params.iter().enumerate() {
							body = substitute(&body, p, &MathNode::Symbol(hold(i)));
						}
						for (i, a) in args.iter().enumerate() {
							body = substitute(&body, &hold(i), a);
						}
						self.put_in(&body, s, depth + 1)
					}
					_ => Ok(MathNode::call(name, args)),
				}
			}
			other => map_children(other, |c| self.put_in(c, s, depth)),
		}
	}

	/// The size and powers of one unit or constant.
	fn size(&self, u: &str, s: &DisplaySettings) -> (MathNode, Dims) {
		if let Some(k) = units::constant(u) {
			return (number(k.si), base_dims(k.dimension));
		}
		match units::unit(u) {
			Some(k) if k.category != "Temperature" => (exact_or(k.exact, k.factor, s), base_dims(k.dimension)),
			_ => (number(1.0), single(&unit_key(u))),
		}
	}

	/// `n` with its units counted, by us or through the engine.
	fn quantity(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Quantity, CasError> {
		match self.count(n, s) {
			Ok(q) => Ok(q),
			Err(Stop::Error(e)) => Err(e),
			Err(Stop::Mismatch) if free_names(n).is_empty() => Err(CasError::ti(345)),
			Err(_) => {
				let open = self.through_engine(n, s)?;
				Ok(Quantity::Open(match (n, open) {
					(MathNode::Call { name, .. }, MathNode::List(mut zeros)) if name.eq_ignore_ascii_case("zeros") => {
						zeros = zeros.iter().map(without_known_branch).collect();
						ascending(&mut zeros, |z| z);
						MathNode::List(zeros)
					}
					(_, open) => open,
				}))
			}
		}
	}

	fn count(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Quantity, Stop> {
		use Quantity::{List, Matrix, One};
		self.go_on()?;
		if !has_unit(n) {
			return Ok(One(n.clone(), Dims::new()));
		}
		match n {
			MathNode::Unit(u) => {
				let (v, d) = self.size(u, s);
				Ok(One(v, d))
			}
			MathNode::Prefix { op: PrefixOp::Neg, arg } => {
				let q = self.count(arg, s)?;
				each(q, &mut |v, d| Ok((MathNode::negate(v), d)))
			}
			MathNode::List(items) => {
				let items = items.iter().map(|i| self.count(i, s)).collect::<Result<Vec<_>, _>>()?;
				Ok(match alike(&items) {
					Some(d) => One(MathNode::List(items.into_iter().filter_map(plain).collect()), d),
					None => List(items),
				})
			}
			MathNode::Matrix(rows) => {
				let rows = rows
					.iter()
					.map(|r| r.iter().map(|c| self.count(c, s)).collect::<Result<Vec<_>, _>>())
					.collect::<Result<Vec<_>, _>>()?;
				let first = rows
					.iter()
					.map(|r| alike(r))
					.reduce(|a, b| if a == b { a } else { None });
				Ok(match first.flatten() {
					Some(d) => One(
						MathNode::Matrix(
							rows.into_iter()
								.map(|r| r.into_iter().filter_map(plain).collect())
								.collect(),
						),
						d,
					),
					None => Matrix(rows),
				})
			}
			MathNode::Postfix {
				op: op @ PostfixOp::Transpose,
				arg,
			} => match self.count(arg, s)? {
				One(v, d) => Ok(One(MathNode::postfix(*op, v), d)),
				_ => Err(Stop::Unknown),
			},
			MathNode::Index { base, indices } if !indices.iter().any(has_unit) => match self.count(base, s)? {
				One(v, d) => {
					let base = Box::new(v);
					let indices = indices.clone();
					Ok(One(MathNode::Index { base, indices }, d))
				}
				_ => Err(Stop::Unknown),
			},
			MathNode::Binary {
				op: BinaryOp::Convert,
				lhs,
				rhs,
			} => {
				// 5▶sin(_m) would come back here without an end.
				if let MathNode::Call { name, .. } = rhs.as_ref()
					&& has_unit(rhs)
				{
					let lower = name.to_lowercase();
					let syntax = lower != "abs" && ELEMENTWISE.contains(&lower.as_str());
					return Err(CasError::ti(if syntax { 910 } else { 345 }).into());
				}
				let q = self.count(lhs, s)?;
				if let MathNode::Symbol(_) | MathNode::Call { .. } = rhs.as_ref() {
					return each(q, &mut |v, d| {
						Ok((MathNode::binary(BinaryOp::Convert, v, (**rhs).clone()), d))
					});
				}
				let t = self.target(rhs, s)?;
				let shown = self.shown(q, Some(&t), s)?;
				self.count(&shown, s)
			}
			MathNode::Binary { op, lhs, rhs } => {
				let (a, b) = (self.count(lhs, s)?, self.count(rhs, s)?);
				self.combine(*op, a, b, s)
			}
			MathNode::Call { name, args } => self.count_call(name, args, s),
			_ => Err(Stop::Unknown),
		}
	}

	fn combine(&mut self, op: BinaryOp, a: Quantity, b: Quantity, s: &DisplaySettings) -> Result<Quantity, Stop> {
		use Quantity::{List, One};
		// A list of unlike units is worked out element by element.
		let (a, b) = match (a, b) {
			(One(a, mut da), One(b, mut db)) => {
				// 0*_m is 0.
				if da != db && (is_relation(op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne)) {
					for (value, dims) in [(&a, &mut da), (&b, &mut db)] {
						if matches!(self.concrete(value, s), Ok(Value::Number(k)) if k.to_f64() == 0.0) {
							*dims = Dims::new();
						}
					}
				}
				let v = |a, b| MathNode::binary(op, a, b);
				return Ok(match op {
					BinaryOp::Mul | BinaryOp::DotMul => One(v(a, b), product(&da, &db, 1.0)),
					BinaryOp::Div | BinaryOp::DotDiv => One(v(a, b), product(&da, &db, -1.0)),
					BinaryOp::Add | BinaryOp::Sub | BinaryOp::DotAdd | BinaryOp::DotSub if da == db => One(v(a, b), da),
					BinaryOp::Pow | BinaryOp::DotPow if db.is_empty() => {
						if da.is_empty() {
							return Ok(One(v(a, b), da));
						}
						let Ok(Value::Number(k)) = self.concrete(&b, s) else {
							return Err(Stop::Unknown);
						};
						One(v(a, b), product(&Dims::new(), &da, k.to_f64()))
					}
					BinaryOp::Eq | BinaryOp::Ne if da == db => One(v(a, b), Dims::new()),
					op if is_relation(op) && da == db => One(v(a, b), Dims::new()),
					BinaryOp::Add | BinaryOp::Sub | BinaryOp::DotAdd | BinaryOp::DotSub => return Err(Stop::Mismatch),
					BinaryOp::Eq | BinaryOp::Ne => return Err(Stop::Mismatch),
					op if is_relation(op) => return Err(Stop::Mismatch),
					BinaryOp::And | BinaryOp::Or | BinaryOp::Xor if da.is_empty() && db.is_empty() => One(v(a, b), da),
					_ => return Err(Stop::Unknown),
				});
			}
			(a @ (One(..) | List(_)), b @ (One(..) | List(_))) => (a, b),
			_ => return Err(Stop::Unknown),
		};
		let len = [&a, &b].iter().filter_map(|q| length(q)).max().unwrap_or(0);
		let (Some(a), Some(b)) = (spread(a, len), spread(b, len)) else {
			return Err(Stop::Error(CasError::ti(240)));
		};
		let items = a
			.into_iter()
			.zip(b)
			.map(|(a, b)| self.combine(op, a, b, s))
			.collect::<Result<Vec<_>, _>>()?;
		Ok(List(items))
	}

	fn has_open_name(&self, n: &MathNode) -> bool {
		free_names(n).iter().any(|k| self.find(k).is_none())
	}

	fn count_call(&mut self, name: &str, args: &[MathNode], s: &DisplaySettings) -> Result<Quantity, Stop> {
		use Quantity::One;
		let lower = name.to_lowercase();
		if lower.ends_with("tmpcnv") {
			let [value, to] = args else {
				return Err(Stop::Error(commands::arity(args, 2)));
			};
			let q = self.count(value, s)?;
			let to = self.target(to, s)?;
			let Some(to) = temperature(&to.dims) else {
				return Err(Stop::Error(CasError::ti(345)));
			};
			let difference = lower.starts_with('δ');
			return each(q, &mut |v, d| match temperature(&d) {
				Some(from) => {
					let open = self.has_open_name(&v);
					Ok((degrees(v, from, to, difference, open), single(&unit_key(to.name))))
				}
				None => Err(Stop::Error(CasError::ti(345))),
			});
		}
		let mut counted = Vec::new();
		for a in args {
			match self.count(a, s)? {
				One(v, d) => counted.push((v, d)),
				_ => return Err(Stop::Unknown),
			}
		}
		let (values, dims): (Vec<MathNode>, Vec<Dims>) = counted.into_iter().unzip();
		if lower == "when"
			&& dims[0].is_empty()
			// The engine takes q=3 for false.
			&& free_names(&values[0]).iter().all(|k| self.find(k).is_some())
			&& let Ok(Value::Bool(yes)) = self.concrete(&values[0], s)
			&& let Some(branch) = args.get(if yes { 1 } else { 2 })
		{
			return self.count(branch, s);
		}
		let call = MathNode::call(name, values);
		let plain = |from: usize| dims.iter().skip(from).all(BTreeMap::is_empty);
		let d = match (lower.as_str(), args.len()) {
			_ if plain(0) => Dims::new(),
			(SQRT, 1) => product(&Dims::new(), &dims[0], 0.5),
			("root", 2) if plain(1) => match self.concrete(&args[1], s) {
				Ok(Value::Number(k)) => product(&Dims::new(), &dims[0], 1.0 / k.to_f64()),
				_ => return Err(Stop::Unknown),
			},
			("max" | "min", 2) if dims[0] == dims[1] => dims[0].clone(),
			("max" | "min", 2) => return Err(Stop::Mismatch),
			(f, _) if SAME.contains(&f) && plain(1) => dims[0].clone(),
			("varsamp" | "varpop" | "variance", _) if plain(1) => product(&Dims::new(), &dims[0], 2.0),
			("dotp" | "crossp", 2) => product(&dims[0], &dims[1], 1.0),
			("dim" | "unitv" | "sign", _) => Dims::new(),
			_ => return Err(Stop::Unknown),
		};
		Ok(One(call, d))
	}

	/// `n` evaluated by the engine, a positive name in place of each base unit.
	fn through_engine(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		fn named(me: &GiacCas, n: &MathNode, s: &DisplaySettings, bases: &mut Vec<String>) -> MathNode {
			match n {
				MathNode::Unit(u) => {
					let (size, d) = me.size(u, s);
					d.into_iter().fold(size, |n, (u, e)| {
						let base = MathNode::Symbol(format!("{BASE}{u}"));
						if !bases.contains(&u) {
							bases.push(u);
						}
						let power = MathNode::int(e.abs() as u64);
						let part = if e.abs() == 1.0 {
							base
						} else {
							MathNode::binary(BinaryOp::Pow, base, power)
						};
						if e > 0.0 { times(n, part) } else { over(n, part) }
					})
				}
				MathNode::Binary {
					op: BinaryOp::Convert,
					lhs,
					rhs,
				} if has_unit(rhs) => named(me, lhs, s, bases),
				other => map_children(other, |c| Ok(named(me, c, s, bases))).unwrap_or_else(|_| other.clone()),
			}
		}
		let mut bases = Vec::new();
		let n = named(self, n, s, &mut bases);
		let bases: Vec<String> = bases.iter().map(|u| mangle(&format!("{BASE}{u}"))).collect();
		for b in &bases {
			self.raw(&format!("assume({b}>0)"))?;
			self.assumed.push(b.clone());
		}
		let result = self.expression(&n, s);
		for b in &bases {
			let _ = self.raw(&format!("purge({b})"));
		}
		self.assumed.retain(|v| !bases.contains(v));
		result
	}

	/// The units after `▶`: a product of them; TI passes over numbers in it.
	fn target(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Target, CasError> {
		let mut t = Target {
			size: MathNode::int(1),
			dims: Dims::new(),
			names: Vec::new(),
		};
		self.add_target(n, 1.0, &mut t, s)?;
		if t.names.is_empty() {
			Err(CasError::ti(345))
		} else {
			Ok(t)
		}
	}

	fn add_target(&mut self, n: &MathNode, e: f64, t: &mut Target, s: &DisplaySettings) -> Result<(), CasError> {
		match n {
			MathNode::Unit(u) => {
				let own = self.put_in(n, s, 0)?;
				let Quantity::One(size, d) = self.quantity(&own, s)? else {
					return Err(CasError::ti(345));
				};
				t.dims = product(&t.dims, &d, e);
				t.size = if e == 1.0 {
					times(t.size.clone(), size)
				} else if e == -1.0 {
					over(t.size.clone(), size)
				} else {
					times(
						t.size.clone(),
						MathNode::binary(BinaryOp::Pow, size, commands::float(e)),
					)
				};
				// TI's spelling of the name, but the micro sign and the ohm as typed.
				let mut name = units::unit(u).map_or(u.as_str(), |k| k.name).to_owned();
				for (typed, own) in [("\u{3bc}", "\u{b5}"), ("\u{3a9}", "\u{2126}")] {
					if u.contains(typed) {
						name = name.replace(own, typed);
					}
				}
				match t.names.iter_mut().find(|(k, _)| *k == name) {
					Some((_, k)) => *k += e,
					None => t.names.push((name, e)),
				}
				t.names.retain(|(_, k)| *k != 0.0);
				Ok(())
			}
			MathNode::Number(_) => Ok(()),
			MathNode::Prefix { op: PrefixOp::Neg, arg } => self.add_target(arg, e, t, s),
			MathNode::Binary {
				op: op @ (BinaryOp::Mul | BinaryOp::Div),
				lhs,
				rhs,
			} => {
				self.add_target(lhs, e, t, s)?;
				self.add_target(rhs, if *op == BinaryOp::Mul { e } else { -e }, t, s)
			}
			MathNode::Binary {
				op: BinaryOp::Pow,
				lhs,
				rhs,
			} if !has_unit(rhs) => match self.concrete(rhs, s) {
				Ok(Value::Number(k)) => self.add_target(lhs, e * k.to_f64(), t, s),
				_ => Err(CasError::ti(345)),
			},
			_ => Err(CasError::ti(345)),
		}
	}

	/// The result with its units written, those of `target` or those of the unit system.
	fn shown(&mut self, q: Quantity, target: Option<&Target>, s: &DisplaySettings) -> Result<MathNode, CasError> {
		match q {
			Quantity::One(v, d) => self.shown_one(v, &d, target, s),
			Quantity::List(items) => Ok(MathNode::List(
				items
					.into_iter()
					.map(|q| self.shown(q, target, s))
					.collect::<Result<_, _>>()?,
			)),
			Quantity::Matrix(rows) => Ok(MathNode::Matrix(
				rows.into_iter()
					.map(|r| r.into_iter().map(|q| self.shown(q, target, s)).collect())
					.collect::<Result<_, _>>()?,
			)),
			Quantity::Open(n) => self.shown_open(&n, target, s),
		}
	}

	fn shown_one(
		&mut self,
		v: MathNode,
		d: &Dims,
		target: Option<&Target>,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let (v, names) = match target {
			None => {
				let (size, names) = canonical(d, s);
				(over(v, size), names)
			}
			Some(t) => {
				let v = match (temperature(d), temperature(&t.dims)) {
					(Some(from), Some(to)) => {
						let open = self.has_open_name(&v);
						degrees(v, from, to, false, open)
					}
					_ if *d == t.dims => over(v, t.size.clone()),
					_ => return Err(CasError::ti(345)),
				};
				(v, t.names.clone())
			}
		};
		let exact = s.calculation == CalculationMode::Exact;
		let v = if exact {
			fractions(&v).unwrap_or(v)
		} else {
			exact_number(&v).unwrap_or(v)
		};
		let mut v = self.expression(&v, s)?;
		if target.is_none() {
			// TI is exact only after `▶`.
			if exact {
				v = decimal(&v);
			}
			// Nothing has no unit, but 0 °C is a temperature.
			if temperature(d).is_none()
				&& matches!(evaluate(&v, &NoEnvironment, s), Ok(Value::Number(x)) if x.to_f64() == 0.0)
			{
				return Ok(v);
			}
		}
		Ok(with_units(v, &names))
	}

	/// An engine result: each part that is a number times base units gets its units back.
	fn shown_open(&mut self, n: &MathNode, target: Option<&Target>, s: &DisplaySettings) -> Result<MathNode, CasError> {
		if let Some((v, d)) = gather(n) {
			// The engine makes 2. of a system whole again.
			let v = if s.calculation == CalculationMode::Auto && target.is_none() && free_names(&v).is_empty() {
				decimal(&v)
			} else {
				v
			};
			return self.shown_one(v, &d, target, s);
		}
		match n {
			MathNode::List(_) | MathNode::Matrix(_) => map_children(n, |c| self.shown_open(c, target, s)),
			MathNode::Binary { op: BinaryOp::Or, .. } => {
				let mut alts = Vec::new();
				split_or(n, &mut alts);
				let mut alts: Vec<MathNode> = alts.iter().map(without_known).collect();
				ascending(&mut alts, |a| match a {
					MathNode::Binary {
						op: BinaryOp::Eq, rhs, ..
					} => rhs,
					_ => a,
				});
				let shown = alts
					.iter()
					.map(|a| self.shown_open(a, target, s))
					.collect::<Result<Vec<_>, _>>()?;
				let joined = shown.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
				Ok(joined.unwrap_or(MathNode::Constant(Constant::False)))
			}
			MathNode::Binary { op: BinaryOp::And, .. } if without_known(n) != *n => {
				self.shown_open(&without_known(n), target, s)
			}
			MathNode::Binary { op, .. }
				if is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne | BinaryOp::And | BinaryOp::With) =>
			{
				map_children(n, |c| {
					if has_base(c) {
						self.shown_open(c, target, s)
					} else {
						Ok(c.clone())
					}
				})
			}
			// The engine put two units over one fraction line, as in an answer of deSolve(): each term has its own.
			MathNode::Binary {
				op: BinaryOp::Mul | BinaryOp::Div,
				..
			} => match self.expression(&MathNode::call("expand", vec![n.clone()]), s)? {
				sum @ MathNode::Binary {
					op: BinaryOp::Add | BinaryOp::Sub,
					..
				} => self.shown_open(&sum, target, s),
				_ => Err(CasError::ti(605)),
			},
			// An open condition: the branches keep their units.
			MathNode::Call { name, .. }
				if name.eq_ignore_ascii_case("when") || name.eq_ignore_ascii_case("piecewise") =>
			{
				map_children(n, |c| {
					if has_base(c) {
						self.shown_open(c, target, s)
					} else {
						Ok(c.clone())
					}
				})
			}
			// A sum with a name in it: its unit may still make the sides alike.
			MathNode::Binary {
				op: BinaryOp::Add | BinaryOp::Sub,
				..
			} if target.is_none() && free_names(n).iter().any(|x| !x.starts_with(BASE)) => map_children(n, |c| {
				if has_base(c) {
					self.shown_open(c, None, s)
				} else {
					Ok(c.clone())
				}
			}),
			MathNode::Binary {
				op: BinaryOp::Add | BinaryOp::Sub,
				..
			} => Err(CasError::ti(345)),
			_ => Err(CasError::ti(605)),
		}
	}
}

/// The names in `n` that can have any value: a unit is a name in the engine too, but never 0.
pub(super) fn letters(n: &MathNode) -> Vec<String> {
	let mut names = free_names(n);
	names.retain(|k| !is_base(k));
	names
}

/// Whether the name `k` stands for a unit.
pub(super) fn is_base(k: &str) -> bool {
	k.starts_with(BASE)
}

/// The value of `n` with 1 for each base unit: they are positive, so that is enough to order and to compare.
fn at_one(n: &MathNode) -> Option<Value> {
	fn ones(n: &MathNode) -> Result<MathNode, CasError> {
		match n {
			MathNode::Symbol(s) if s.starts_with(BASE) => Ok(MathNode::int(1)),
			n => map_children(n, ones),
		}
	}
	evaluate(&ones(n).ok()?, &NoEnvironment, &DisplaySettings::default()).ok()
}

/// A solution without the conditions that only say that a unit is positive (`x=3*_m and _m^2≥0`).
fn without_known(n: &MathNode) -> MathNode {
	let mut parts = Vec::new();
	split_and(n, &mut parts);
	parts.retain(|p| !(has_base(p) && matches!(at_one(p), Some(Value::Bool(true)))));
	let joined = parts
		.into_iter()
		.cloned()
		.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
	joined.unwrap_or(MathNode::Constant(Constant::True))
}

/// The value of `piecewise(value,condition)` where the condition holds for each size of the units.
fn without_known_branch(n: &MathNode) -> MathNode {
	match n {
		MathNode::Call { name, args } if name.eq_ignore_ascii_case("piecewise") => match args.as_slice() {
			[v, c] if without_known(c) == MathNode::Constant(Constant::True) => v.clone(),
			_ => n.clone(),
		},
		_ => n.clone(),
	}
}

/// Sorts what the engine could not compare, when all of it are numbers of units.
fn ascending(items: &mut [MathNode], side: impl Fn(&MathNode) -> &MathNode) {
	let value = |i: &MathNode| match at_one(side(i)) {
		Some(Value::Number(x)) => Some(x.to_f64()).filter(|x| !x.is_nan()),
		_ => None,
	};
	if items.iter().all(|i| value(i).is_some()) {
		items.sort_by(|a, b| value(a).partial_cmp(&value(b)).unwrap_or(std::cmp::Ordering::Equal));
	}
}

/// `n` with its fractions as decimals; a root or `π` stays (`2.*√(2)`).
fn decimal(n: &MathNode) -> MathNode {
	fn split(n: &MathNode) -> (f64, MathNode) {
		match n {
			MathNode::Prefix { op: PrefixOp::Neg, arg } => {
				let (k, rest) = split(arg);
				(-k, rest)
			}
			MathNode::Binary {
				op: op @ (BinaryOp::Mul | BinaryOp::Div),
				lhs,
				rhs,
			} => {
				let ((a, x), (b, y)) = (split(lhs), split(rhs));
				if *op == BinaryOp::Mul {
					(a * b, times(x, y))
				} else {
					(a / b, over(x, y))
				}
			}
			MathNode::Number(_) => match evaluate(n, &NoEnvironment, &DisplaySettings::default()) {
				Ok(Value::Number(k)) => (k.to_f64(), MathNode::int(1)),
				_ => (1.0, n.clone()),
			},
			_ => (1.0, n.clone()),
		}
	}
	if let Some(k) = exact_number(n) {
		return k;
	}
	match n {
		MathNode::List(_) | MathNode::Matrix(_) => map_children(n, |c| Ok(decimal(c))).unwrap_or_else(|_| n.clone()),
		MathNode::Binary {
			op: op @ (BinaryOp::Add | BinaryOp::Sub),
			lhs,
			rhs,
		} => MathNode::binary(*op, decimal(lhs), decimal(rhs)),
		_ => match split(n) {
			(k, rest) if rest == MathNode::int(1) => commands::float(k),
			(1.0, rest) => rest,
			(k, rest) => MathNode::binary(BinaryOp::Mul, commands::float(k), rest),
		},
	}
}

/// The decimal of an exact number, worked out in fractions.
fn exact_number(n: &MathNode) -> Option<MathNode> {
	match evaluate(n, &NoEnvironment, &DisplaySettings::default()) {
		Ok(Value::Number(k @ Num::Exact(_))) => Some(commands::float(k.to_f64())),
		_ => None,
	}
}

/// `value` of the units `names`, element by element.
fn with_units(v: MathNode, names: &[(String, f64)]) -> MathNode {
	match v {
		MathNode::List(items) => MathNode::List(items.into_iter().map(|v| with_units(v, names)).collect()),
		MathNode::Matrix(rows) => MathNode::Matrix(
			rows.into_iter()
				.map(|r| r.into_iter().map(|v| with_units(v, names)).collect())
				.collect(),
		),
		MathNode::Constant(Constant::Undef | Constant::True | Constant::False) | MathNode::Void | MathNode::Str(_) => v,
		v if names.is_empty() => v,
		v => joined(v, written(names.to_vec())),
	}
}

/// A temperature (or a difference of two) on another scale. `open`: `v` has a name without a value, and TI writes
/// 1.8*x+32.
fn degrees(v: MathNode, from: &units::Unit, to: &units::Unit, difference: bool, open: bool) -> MathNode {
	if from.name == to.name {
		return v;
	}
	// A degree and the zero of its scale in 180ths of a kelvin, which are whole numbers. The one division comes last:
	// 29*5/9-160/9 at 14 digits is −1.666666666667.
	let scale = |u: &units::Unit| match u.name {
		"°F" => (100, 45967),
		"°R" => (100, 0),
		"°C" => (180, 49167),
		_ => (180, 0),
	};
	let ((a, zero), (b, other)) = (scale(from), scale(to));
	let (size, b) = (MathNode::int(a), MathNode::int(b));
	let shift = MathNode::binary(BinaryOp::Sub, MathNode::int(zero), MathNode::int(other));
	let (size, shift, last) = if open {
		(over(size, b.clone()), over(shift, b), MathNode::int(1))
	} else {
		(size, shift, b)
	};
	let v = MathNode::binary(BinaryOp::Mul, size, v);
	over(
		if difference {
			v
		} else {
			MathNode::binary(BinaryOp::Add, v, shift)
		},
		last,
	)
}

/// The unit all of them share.
fn alike(items: &[Quantity]) -> Option<Dims> {
	let mut dims = items.iter().map(|q| match q {
		Quantity::One(_, d) => Some(d),
		_ => None,
	});
	let first = dims.next()??;
	dims.all(|d| d == Some(first)).then(|| first.clone())
}

fn plain(q: Quantity) -> Option<MathNode> {
	match q {
		Quantity::One(v, _) => Some(v),
		_ => None,
	}
}

fn length(q: &Quantity) -> Option<usize> {
	match q {
		Quantity::List(items) => Some(items.len()),
		Quantity::One(MathNode::List(items), _) => Some(items.len()),
		_ => None,
	}
}

/// The elements of a list, or `len` times the same number.
fn spread(q: Quantity, len: usize) -> Option<Vec<Quantity>> {
	let items: Vec<Quantity> = match q {
		Quantity::List(items) => items,
		Quantity::One(MathNode::List(items), d) => items.into_iter().map(|v| Quantity::One(v, d.clone())).collect(),
		Quantity::One(v, d) => (0..len).map(|_| Quantity::One(v.clone(), d.clone())).collect(),
		_ => return None,
	};
	(items.len() == len).then_some(items)
}

/// `f` on every part of `q`.
fn each(q: Quantity, f: &mut dyn FnMut(MathNode, Dims) -> Result<(MathNode, Dims), Stop>) -> Result<Quantity, Stop> {
	Ok(match q {
		Quantity::One(v, d) => {
			let (v, d) = f(v, d)?;
			Quantity::One(v, d)
		}
		Quantity::List(items) => Quantity::List(items.into_iter().map(|q| each(q, f)).collect::<Result<_, _>>()?),
		Quantity::Matrix(rows) => Quantity::Matrix(
			rows.into_iter()
				.map(|r| r.into_iter().map(|q| each(q, f)).collect())
				.collect::<Result<_, _>>()?,
		),
		Quantity::Open(_) => return Err(Stop::Unknown),
	})
}
