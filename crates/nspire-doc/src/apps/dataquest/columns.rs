//! Data sets and columns: New Data Set, New Manual Column, New Calculated Column, Column Options and typed cells.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use nspire_math::eval::{self, Environment, Num, Value};
use nspire_math::format::{AngleMode, CalculationMode, DisplaySettings};

use super::edit::{child_mut, controller_mut, decimal, edit_run, last_stamp, object, push, set_text, store_lists};
use super::{DataColumn, MAX_CELLS, MAX_COLUMNS, MAX_RUNS, Run, data_world, stamp, variable_name};
use crate::sym::{VarKind, Variable};
use crate::xml::{self, Element, Node, Ns};
use crate::{Error, invalid, structure};

/// The longest column name **[TI]**.
pub const MAX_COLUMN_NAME: usize = 30;
/// The rows TI's table takes **[TI]**.
pub const MAX_DATA_ROWS: usize = 2500;
/// The longest expression calculated, in bytes: a hostile file must not stop the window at each edit.
const MAX_FORMULA: usize = 2000;
/// The longest words of a cell; TI's limit is not known.
const MAX_WORDS: usize = 255;
/// What the units of Velocity and Acceleration add to that of Position.
pub(super) const MOTION_UNITS: [&str; 2] = ["/s", "/s²"];
/// The markers of a column, numbered from 0 **[TI]**.
const MARKERS: i32 = 13;

/// What Column Options sets of a column.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColumnSpec {
	/// The name.
	pub name: String,
	/// The short name.
	pub short: String,
	/// The unit.
	pub unit: String,
	/// [`DataColumn::colour`].
	pub colour: i32,
	/// [`DataColumn::marker`].
	pub marker: i32,
	/// [`DataColumn::precision`].
	pub precision: usize,
	/// [`DataColumn::significant`].
	pub significant: bool,
	/// The expression of a calculated column.
	pub formula: Option<String>,
}

impl DataColumn {
	/// What Column Options shows of it.
	pub fn spec(&self) -> ColumnSpec {
		ColumnSpec {
			name: self.name.clone(),
			short: self.short.clone(),
			unit: self.unit.clone(),
			colour: self.colour,
			marker: self.marker,
			precision: self.precision,
			significant: self.significant,
			formula: self.formula.clone(),
		}
	}
}

/// Why the expression of a calculated column is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormulaFault {
	/// There is none.
	Empty,
	/// It names no other column.
	NoColumn,
	/// It leads back to its own column.
	Loop,
	/// It has no value for each row.
	NoList,
}

/// Whether two names are the same column: the case of letters does not count.
pub(super) fn same(a: &str, b: &str) -> bool {
	a.to_lowercase() == b.to_lowercase()
}

/// The end of `name` at the start of `text`, if it stands there.
fn starts(text: &str, name: &str) -> Option<usize> {
	let mut rest = text.chars();
	name.chars()
		.all(|n| rest.next().is_some_and(|c| c.to_lowercase().eq(n.to_lowercase())))
		.then(|| text.len() - rest.as_str().len())
}

/// The columns an expression names, in its order: where the name stands and the column's place. Names may hold
/// spaces, so the longest name that fits counts. Nothing in an expression over [`MAX_FORMULA`].
fn names(formula: &str, columns: &[DataColumn]) -> Vec<(Range<usize>, usize)> {
	let mut out = Vec::new();
	if formula.len() > MAX_FORMULA {
		return out;
	}
	let letter = |c: char| c.is_alphanumeric() || c == '_';
	let length = |i: &usize| columns[*i].name.chars().count();
	let mut order: Vec<usize> = (0..columns.len()).collect();
	order.retain(|i| (1..=MAX_COLUMN_NAME).contains(&length(i)));
	order.sort_by_key(|i| std::cmp::Reverse(length(i)));
	let mut at = 0;
	// `2Time` is a product, `aTime` another name.
	let mut inside = false;
	while let Some(first) = formula[at..].chars().next() {
		let hit = order.iter().filter(|_| !inside).find_map(|&i| {
			let end = at + starts(&formula[at..], &columns[i].name)?;
			(!formula[end..].starts_with(letter)).then_some((at..end, i))
		});
		let end = hit.as_ref().map_or(at + first.len_utf8(), |h| h.0.end);
		for c in formula[at..end].chars() {
			inside = letter(c) && (inside || !c.is_ascii_digit());
		}
		at = end;
		out.extend(hit);
	}
	out
}

/// `formula` with each column name replaced by what `f` gives for its column.
fn rename(formula: &str, columns: &[DataColumn], f: impl Fn(usize) -> String) -> String {
	let mut out = String::new();
	let mut last = 0;
	for (r, i) in names(formula, columns) {
		out.push_str(&formula[last..r.start]);
		out.push_str(&f(i));
		last = r.end;
	}
	out.push_str(&formula[last..]);
	out
}

/// `derivative (Position, Time, 1, 0)` **[TI]**: the places of both columns and the order.
fn derivative(formula: &str, columns: &[DataColumn]) -> Option<(usize, usize, usize)> {
	let list = formula.trim().strip_prefix("derivative")?.trim_start();
	let list = list.strip_prefix('(')?.strip_suffix(')')?;
	let found = names(list, columns);
	let [(y, of), (x, over), ..] = &found[..] else {
		return None;
	};
	let order = list[x.end..].strip_prefix(',')?.split(',').next()?.trim();
	(list[..y.start].trim().is_empty() && list[y.end..x.start].trim() == ",").then_some(())?;
	Some((*of, *over, order.parse().ok().filter(|n| (1..=2).contains(n))?))
}

/// The slope of `y` over `x` at each row, of order 2 the slope of that slope. As in TI's software it is the mean of the
/// slopes between the rows at the same distance on both sides, up to `points` rows in all: a nearer pair counts more,
/// and the first and the last row stand for those beyond them **[TI]**. Struck and empty rows are left out: they have
/// no slope, and the rows around them are neighbours **[TI]**.
fn slopes(y: &DataColumn, x: &DataColumn, order: usize, points: usize) -> Vec<Option<f64>> {
	let rows = y.values.len().max(x.values.len()).min(MAX_CELLS);
	let half = points.clamp(3, 99) / 2;
	let kept: Vec<(usize, f64)> = (0..rows).filter_map(|r| y.kept(r).and(Some((r, x.kept(r)?)))).collect();
	let mut values: Vec<Option<f64>> = kept.iter().map(|k| y.kept(k.0)).collect();
	for _ in 0..order {
		let at = |i: usize| Some((kept.get(i)?.1, values[i]?));
		let slope = |i: usize| {
			let pair = |k: usize| {
				let (a, b) = (at(i.saturating_sub(k))?, at((i + k).min(kept.len() - 1))?);
				let slope = (b.1 - a.1) / (b.0 - a.0);
				slope.is_finite().then_some(((half + 1 - k) as f64, slope))
			};
			let (sum, weights) = (1..=half)
				.filter_map(pair)
				.fold((0.0, 0.0), |s, (weight, slope)| (s.0 + weight * slope, s.1 + weight));
			(weights > 0.0).then_some(sum / weights)
		};
		values = (0..kept.len()).map(slope).collect();
	}
	let mut out = vec![None; rows];
	for ((r, _), v) in kept.into_iter().zip(values) {
		out[r] = v;
	}
	out
}

/// The rows an expression gives over the columns of a run; struck and empty cells are void in it. A derivative is taken
/// over `points` rows.
fn calculate(formula: &str, columns: &[DataColumn], angle: AngleMode, points: usize) -> Option<Vec<Option<f64>>> {
	const NAME: &str = "dqcol";
	if formula.len() > MAX_FORMULA {
		return None;
	}
	if let Some((y, x, order)) = derivative(formula, columns) {
		return Some(slopes(&columns[y], &columns[x], order, points));
	}
	struct Columns<'a>(&'a [DataColumn], usize);
	impl Environment for Columns<'_> {
		fn variable(&self, name: &str) -> Option<Value> {
			let c = self.0.get(name.strip_prefix(NAME)?.parse::<usize>().ok()?)?;
			let cell = |i| c.kept(i).map_or(Value::Void, |v| Value::Number(Num::Approx(v)));
			Some(Value::List((0..self.1).map(cell).collect()))
		}
	}
	let node = nspire_math::parse(&rename(formula, columns, |i| format!("{NAME}{i}"))).ok()?;
	let settings = DisplaySettings {
		angle,
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	let number = |v: &Value| match v {
		Value::Number(n) => Some(n.to_f64()).filter(|v| v.is_finite()),
		_ => None,
	};
	// Lists of different lengths do not add up: each column has the rows of the longest.
	let rows = columns.iter().map(|c| c.values.len()).max().unwrap_or(0);
	match eval::evaluate(&node, &Columns(columns, rows), &settings).ok()? {
		Value::List(items) => Some(items.iter().take(MAX_CELLS).map(number).collect()),
		// One number, such as a mean, stands in every row.
		v @ Value::Number(_) => Some(vec![number(&v); rows]),
		_ => None,
	}
}

/// The calculated columns of a run in the order their expressions need, without those that lead back to themselves.
fn order(columns: &[DataColumn]) -> Vec<usize> {
	let reads: Vec<Vec<usize>> = columns
		.iter()
		.map(|c| {
			let f = c.formula.as_deref().unwrap_or_default();
			names(f, columns).into_iter().map(|(_, i)| i).collect()
		})
		.collect();
	let mut todo: Vec<usize> = (0..columns.len()).filter(|&i| columns[i].formula.is_some()).collect();
	let mut out = Vec::new();
	while let Some(k) = todo.iter().position(|&i| !reads[i].iter().any(|j| todo.contains(j))) {
		out.push(todo.remove(k));
	}
	out
}

/// Checks the expression typed for a calculated column of `run`: column number `column`, or a new one.
pub fn check_formula(run: &Run, column: Option<usize>, formula: &str, angle: AngleMode) -> Result<(), FormulaFault> {
	if formula.trim().is_empty() {
		return Err(FormulaFault::Empty);
	}
	if names(formula, &run.columns).is_empty() {
		return Err(FormulaFault::NoColumn);
	}
	if let Some(i) = column {
		let mut columns = run.columns.clone();
		if let Some(c) = columns.get_mut(i) {
			c.formula = Some(formula.to_owned());
		}
		if !order(&columns).contains(&i) {
			return Err(FormulaFault::Loop);
		}
	}
	// A run without data still has to understand the expression: two sample rows stand in for it.
	let mut sample = run.columns.clone();
	if sample.iter().all(|c| c.values.is_empty()) {
		sample.iter_mut().for_each(|c| c.values = vec![Some(1.0), Some(2.0)]);
	}
	calculate(formula, &sample, angle, 3)
		.map(|_| ())
		.ok_or(FormulaFault::NoList)
}

/// `vst:cels` of a column; `texts` are the cells that hold words.
pub(super) fn stored_cells(
	values: &[Option<f64>],
	texts: &BTreeMap<usize, String>,
	struck: impl Fn(usize) -> bool,
) -> String {
	values
		.iter()
		.enumerate()
		.map(|(i, v)| {
			let text = v.map(decimal).or_else(|| texts.get(&i).cloned()).unwrap_or_default();
			format!("{}-1;\"{text}\",", u8::from(struck(i)))
		})
		.collect()
}

/// The `vst:dataColumn` with stamp `id` of a `vst:dataSet`.
pub(super) fn column_mut<'e>(set: &'e mut Element, ns: &Ns, id: u32) -> Result<&'e mut Element, Error> {
	set.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|c| ns.is(c, "dataColumn") && stamp(c, ns) == Some(id))
		.ok_or_else(|| invalid(format!("no column {id}")))
}

/// Computes the calculated columns of every run again.
pub(super) fn recalculate(root: &mut Element, angle: AngleMode) -> Result<(), Error> {
	let world = data_world(root);
	let points = world.derivative_points as usize;
	for run in world.runs {
		let Some(id) = run.id else { continue };
		let mut columns = run.columns;
		let mut changed = Vec::new();
		for i in order(&columns) {
			let formula = columns[i].formula.clone().unwrap_or_default();
			let Some(mut new) = calculate(&formula, &columns, angle, points) else {
				continue;
			};
			let struck: Vec<bool> = (0..new.len()).map(|r| columns.iter().any(|c| c.is_struck(r))).collect();
			// TI's software shows no slope in a struck row.
			let slope = derivative(&formula, &columns).is_some();
			for (r, v) in new.iter_mut().enumerate() {
				if struck[r] && v.is_none() && !slope {
					*v = columns[i].values.get(r).copied().flatten();
				}
			}
			// A cell keeps nine decimals.
			let near = |a: &Option<f64>, b: &Option<f64>| match (a, b) {
				(Some(a), Some(b)) => (a - b).abs() <= 5e-10,
				(a, b) => a == b,
			};
			let same =
				new.len() == columns[i].values.len() && new.iter().zip(&columns[i].values).all(|(a, b)| near(a, b));
			if !same {
				columns[i].values = new;
				columns[i].struck = struck;
				changed.push(i);
			}
		}
		if changed.is_empty() {
			continue;
		}
		edit_run(root, id, |set, ns| {
			for &i in &changed {
				let c = &columns[i];
				let Some(id) = c.id else { continue };
				let text = stored_cells(&c.values, &BTreeMap::new(), |r| c.is_struck(r));
				child_mut(column_mut(set, ns, id)?, ns, "cels")?.set_text(&text);
			}
			Ok(())
		})?;
		store_lists(root, id)?;
	}
	Ok(())
}

fn check_name(run: &Run, id: Option<u32>, name: &str) -> Result<(), Error> {
	if name.trim().is_empty() || name.chars().count() > MAX_COLUMN_NAME || name.contains(',') {
		return Err(invalid(format!("{name:?} is no column name")));
	}
	if run
		.columns
		.iter()
		.any(|c| (id.is_none() || c.id != id) && same(&c.name, name))
	{
		return Err(invalid(format!("'{name}' is already used, please type another name.")));
	}
	Ok(())
}

/// The colour and the marker of the `n`th column: TI counts the columns it makes and takes them in turn **[TI]**.
pub fn column_style(n: i32) -> (i32, i32) {
	const COLOURS: [i32; 7] = [2, 3, 12, 7, 10, 11, 1];
	(COLOURS[n.rem_euclid(7) as usize], n.rem_euclid(MARKERS))
}

/// The meter of a column is a variable too: `meter.x`. A renamed column takes the value along.
pub(super) fn store_meter(root: &mut Element, old: Option<&str>, column: &str) -> Result<(), Error> {
	let Some(name) = variable_name("meter", column) else {
		return Ok(());
	};
	let vars = crate::sym::read(root);
	let find = |n: &str| vars.iter().find(|v| crate::sym::same_name(&v.name, n));
	if find(&name).is_some() {
		return Ok(());
	}
	let old = old.and_then(|o| variable_name("meter", o)).and_then(|o| find(&o));
	if let Some(v) = old {
		crate::sym::remove(root, &v.name);
	}
	let value = old.map_or("0.", |v| &v.value);
	crate::sym::set(root, &Variable::new(&name, VarKind::Number, value))
}

/// The highest number the elements `local` below `e` hold.
pub(super) fn highest(e: &Element, local: &str) -> u32 {
	let own = if e.local_name() == local {
		e.text().trim().parse().unwrap_or(0)
	} else {
		0
	};
	e.elements().map(|c| highest(c, local)).max().unwrap_or(0).max(own)
}

/// New Manual Column and New Calculated Column: the column joins every run. `values` go to the newest one.
pub(super) fn add_column(root: &mut Element, spec: &ColumnSpec, values: &[Option<f64>]) -> Result<(), Error> {
	let world = data_world(root);
	let mut stamps = last_stamp(root);
	let mut tracker = highest(root, "trackerId");
	let newest = world.runs.last().and_then(|r| r.id);
	if values.len() > MAX_DATA_ROWS {
		return Err(invalid(format!("more than {MAX_DATA_ROWS} rows")));
	}
	let mut added = Vec::new();
	for run in &world.runs {
		check_name(run, None, &spec.name)?;
		if run.columns.len() >= MAX_COLUMNS {
			return Err(invalid(format!("more than {MAX_COLUMNS} columns")));
		}
		let Some(id) = run.id else { continue };
		stamps += 1;
		tracker += 1;
		added.push((run.columns.last().and_then(|c| c.id), stamps));
		let manual = spec.formula.is_none();
		let cels = if newest == Some(id) {
			stored_cells(values, &BTreeMap::new(), |_| false)
		} else {
			String::new()
		};
		edit_run(root, id, |set, ns| {
			// 32 marks a manual column, 16 a calculated one **[TI]**.
			let class = if manual { "32" } else { "16" };
			for e in column_elements(ns, spec, (stamps, tracker), class, (manual, true), cels)? {
				push(set, ns, e);
			}
			Ok(())
		})?;
		store_lists(root, id)?;
	}
	if added.is_empty() {
		return Err(structure("problem without a DataQuest data set"));
	}
	show_in_tables(root, &added, 1, 0);
	store_meter(root, None, &spec.name)
}

/// The name and the empty or filled column of a `vst:dataSet`, with its stamp and its tracker id. `edit` and `del`
/// tell whether its cells are typed and whether it may go.
pub(super) fn column_elements(
	ns: &Ns,
	spec: &ColumnSpec,
	(stamp, tracker): (u32, u32),
	flags: &str,
	(edit, del): (bool, bool),
	cels: String,
) -> Result<[Element; 2], Error> {
	let on = |b: bool| u8::from(b).to_string();
	let mut fields: Vec<(&str, String)> = vec![("snst", "0".into()), ("edit", on(edit)), ("del", on(del))];
	fields.extend([("usrvsbl", "1".into()), ("usf", on(spec.significant))]);
	fields.extend([("prec", spec.precision.to_string()), ("scno", "0".into())]);
	fields.extend([("dcam", "0".into()), ("dcat", "0".into())]);
	fields.extend([("color", spec.colour.to_string()), ("PPType", spec.marker.to_string())]);
	fields.extend([("calccoll", "1".into()), ("singleValue", "0".into())]);
	fields.extend([("trackerId", tracker.to_string()), ("linkToSt", "1".into())]);
	fields.extend([("gvsv", decimal(1.0)), ("gvev", decimal(100.0)), ("gviv", decimal(1.0))]);
	let motion = super::collect::MOTION.iter().find(|m| m.0 == flags);
	let (low, high) = motion.map_or((0.0, 5.0), |m| (-m.1, m.1));
	fields.extend([("rmin", decimal(low)), ("rmax", decimal(high))]);
	fields.extend([("unit", spec.unit.clone()), ("shnm", spec.short.clone())]);
	fields.extend([
		("LinkedList", String::new()),
		("expr", spec.formula.clone().unwrap_or_default()),
	]);
	fields.push(("cels", cels));
	let mut column = object(ns, "dataColumn", "18", stamp, fields).attr_with("dataColumnFlags", flags);
	child_mut(&mut column, ns, "mFlags")?.set_text("0");
	Ok([Element::with_text(&ns.name("dataColumnPrettyName"), &spec.name), column])
}

/// Adds columns to the tables of the problem's pages, each `side` places after its neighbour (0 is before it) or at
/// the end: `COLUMN shown width new 0`, where `new` is 1 for the columns of a new data set **[TI]**.
pub(super) fn show_in_tables(e: &mut Element, columns: &[(Option<u32>, u32)], side: usize, new: u8) {
	if e.local_name() == "table" {
		let info = |c: &Node| {
			c.as_element()
				.filter(|c| c.local_name() == "tableinfo")
				.map(Element::text)
		};
		for (neighbour, id) in columns {
			let is_neighbour = |c: &Node| {
				let first = info(c).and_then(|t| t.split_whitespace().next()?.parse().ok());
				first.is_some() && first == *neighbour
			};
			let beside = e.children.iter().position(is_neighbour).map(|i| (i, i + side));
			let last = || e.children.iter().rposition(|c| info(c).is_some()).map(|i| (i, i + 1));
			let Some((like, at)) = beside.or_else(last) else {
				return;
			};
			let Some(name) = e.children[like].as_element().map(|c| c.name.clone()) else {
				return;
			};
			let added = Element::with_text(&name, &format!("{id} 1 65 {new} 0"));
			e.children.insert(at, Node::Element(added));
		}
		return;
	}
	for c in e.children.iter_mut().filter_map(Node::as_element_mut) {
		show_in_tables(c, columns, side, new);
	}
}

/// Column Options: sets the columns `ids`, one per run at most, and renames them in expressions, lists and labels.
pub(super) fn set_columns(root: &mut Element, ids: &[u32], spec: &ColumnSpec) -> Result<(), Error> {
	for id in ids {
		let world = data_world(root);
		let Some((run, old)) = world.column(*id) else {
			return Err(invalid(format!("no column {id}")));
		};
		check_name(run, Some(*id), &spec.name)?;
		let Some(run_id) = run.id else { continue };
		let place = run.columns.iter().position(|c| c.id == Some(*id));
		let renamed = old.name != spec.name;
		edit_run(root, run_id, |set, ns| {
			let mut pretty = None;
			for (i, c) in set.children.iter().enumerate() {
				let Some(c) = c.as_element() else { continue };
				if ns.is(c, "dataColumnPrettyName") {
					pretty = Some(i);
				} else if ns.is(c, "dataColumn") && stamp(c, ns) == Some(*id) {
					break;
				}
			}
			if let Some(p) = pretty.and_then(|i| set.children[i].as_element_mut()) {
				p.set_text(&spec.name);
			}
			let c = column_mut(set, ns, *id)?;
			for (name, text) in [
				("shnm", spec.short.clone()),
				("unit", spec.unit.clone()),
				("color", spec.colour.to_string()),
				("PPType", spec.marker.to_string()),
				("prec", spec.precision.to_string()),
				("usf", u8::from(spec.significant).to_string()),
			] {
				set_text(c, ns, name, &text)?;
			}
			if let Some(f) = &spec.formula {
				set_text(c, ns, "expr", f)?;
			}
			for other in run.columns.iter().filter(|c| renamed && c.id != Some(*id)) {
				let (Some(id), Some(f)) = (other.id, &other.formula) else {
					continue;
				};
				let name = |i: usize| match Some(i) == place {
					true => spec.name.clone(),
					false => run.columns[i].name.clone(),
				};
				set_text(column_mut(set, ns, id)?, ns, "expr", &rename(f, &run.columns, name))?;
			}
			Ok(())
		})?;
		if renamed {
			if let Some(name) = place.and_then(|i| run.variable(i)) {
				crate::sym::remove(root, &name);
			}
			store_meter(root, Some(&old.name), &spec.name)?;
		}
		store_lists(root, run_id)?;
		let new = DataColumn {
			name: spec.name.clone(),
			unit: spec.unit.clone(),
			..DataColumn::default()
		};
		relabel(root, &old.heading(), &new.heading());
		follow_unit(root, *id, &old.unit)?;
	}
	Ok(())
}

/// The columns that a motion sensor brought beside its Position, the column `id` of `run`.
fn motion_of(run: &Run, id: u32) -> Vec<&DataColumn> {
	let is_of = |c: &&DataColumn| {
		let of = c.formula.as_ref().and_then(|f| derivative(f, &run.columns));
		c.motion && of.is_some_and(|(y, _, _)| run.columns[y].id == Some(id) && !run.columns[y].motion)
	};
	run.columns.iter().filter(is_of).collect()
}

/// Velocity and Acceleration take the unit of their Position, the column `id`, whose unit was `old`.
pub(super) fn follow_unit(root: &mut Element, id: u32, old: &str) -> Result<(), Error> {
	let world = data_world(root);
	let Some((run, column)) = world.column(id).filter(|(_, c)| c.unit != old) else {
		return Ok(());
	};
	for c in motion_of(run, id) {
		let per = c.unit.strip_prefix(old).filter(|per| MOTION_UNITS.contains(per));
		if let Some((per, id)) = per.zip(c.id) {
			let unit = format!("{}{per}", column.unit);
			set_columns(root, &[id], &ColumnSpec { unit, ..c.spec() })?;
		}
	}
	Ok(())
}

/// Takes the column `id` of a sensor out of every run and off the pages, with those that a motion sensor brought beside
/// it. One that has readings or is part of an expression stays.
pub(super) fn remove_column(root: &mut Element, id: u32) -> Result<(), Error> {
	let world = data_world(root);
	let motion = world.column(id).map_or(Vec::new(), |(run, _)| motion_of(run, id));
	for id in motion.iter().filter_map(|c| c.id) {
		remove_column(root, id)?;
	}
	let world = data_world(root);
	let Some((_, column)) = world.column(id) else {
		return Ok(());
	};
	let mut places = Vec::new();
	for run in &world.runs {
		let place = run
			.columns
			.iter()
			.position(|c| !c.manual && (c.formula.is_none() || c.motion) && same(&c.name, &column.name));
		let Some(i) = place else { continue };
		let reads = |c: &DataColumn| {
			let formula = c.formula.as_ref();
			formula.is_some_and(|f| names(f, &run.columns).iter().any(|(_, at)| *at == i))
		};
		if run.columns[i].values.iter().any(Option::is_some) || run.columns.iter().any(reads) {
			return Ok(());
		}
		places.push((run, i));
	}
	for (run, i) in places {
		let (Some(run_id), Some(gone)) = (run.id, run.columns[i].id) else {
			continue;
		};
		edit_run(root, run_id, |set, ns| {
			let is_gone = |c: &Node| {
				let c = c.as_element().filter(|c| ns.is(c, "dataColumn"));
				c.is_some_and(|c| stamp(c, ns) == Some(gone))
			};
			let is_name = |c: &Node| c.as_element().is_some_and(|c| ns.is(c, "dataColumnPrettyName"));
			if let Some(at) = set.children.iter().position(is_gone) {
				let name = set.children[..at].iter().rposition(is_name).unwrap_or(at);
				set.children.drain(name..=at);
			}
			Ok(())
		})?;
		if let Some(name) = run.variable(i) {
			crate::sym::remove(root, &name);
		}
		forget(root, &gone.to_string());
	}
	if let Some(name) = variable_name("meter", &column.name) {
		crate::sym::remove(root, &name);
	}
	Ok(())
}

/// Takes the meters, the table columns and the traces of the column `id` off the pages.
fn forget(e: &mut Element, id: &str) {
	let is = |c: &Element, local: &str| c.local_name() == local;
	let traces = e.elements().filter(|c| is(c, "traceId"));
	let traced: Vec<usize> = traces
		.enumerate()
		.filter(|(_, c)| c.text().trim() == id)
		.map(|t| t.0)
		.collect();
	for local in ["traceId", "examineOn", "expandMarker"] {
		let mut n = 0..;
		e.children.retain(|c| {
			let own = c.as_element().is_some_and(|c| is(c, local));
			!own || n.next().is_none_or(|i| !traced.contains(&i))
		});
	}
	e.children.retain(|c| {
		c.as_element().is_none_or(|c| {
			let meter = is(c, "mtr") && c.attr("cstm").is_some_and(|m| m.trim() == id);
			let listed = is(c, "tableinfo") && c.text().split_whitespace().next() == Some(id);
			!meter && !listed
		})
	});
	for c in e.children.iter_mut().filter_map(Node::as_element_mut) {
		forget(c, id);
	}
}

/// Renames the axis labels of the problem's pages.
fn relabel(e: &mut Element, old: &str, new: &str) {
	if e.local_name() == "label" && e.text().trim_end() == old {
		e.set_text(new);
	}
	for c in e.children.iter_mut().filter_map(Node::as_element_mut) {
		relabel(c, old, new);
	}
}

/// Types `values` into a manual column from `row` on, or `words` into the cell at `row`.
pub(super) fn set_cells(
	root: &mut Element,
	column: u32,
	row: usize,
	values: &[Option<f64>],
	words: Option<&str>,
) -> Result<(), Error> {
	let world = data_world(root);
	let Some((run, c)) = world.column(column) else {
		return Err(invalid(format!("no column {column}")));
	};
	if !c.manual {
		return Err(invalid(format!("the cells of {} cannot be typed", c.name)));
	}
	if row + values.len() > MAX_DATA_ROWS {
		return Err(invalid(format!("more than {MAX_DATA_ROWS} rows")));
	}
	let Some(id) = run.id else { return Ok(()) };
	let mut new = c.values.clone();
	new.resize(new.len().max(row + values.len()), None);
	new[row..row + values.len()].copy_from_slice(values);
	let mut texts = c.texts.clone();
	texts.retain(|r, _| !(row..row + values.len()).contains(r));
	// Quotes end a cell in `vst:cels`.
	let words = words.map(|w| {
		w.chars()
			.filter(|&c| c != '"' && xml::is_xml_char(c))
			.take(MAX_WORDS)
			.collect()
	});
	texts.extend(
		words
			.filter(|w: &String| !w.trim().is_empty())
			.map(|w| (row, w.trim().to_owned())),
	);
	let last = texts.last_key_value().map(|t| *t.0);
	while new.last() == Some(&None) && last.is_none_or(|r| r + 1 < new.len()) {
		new.pop();
	}
	let text = stored_cells(&new, &texts, |r| run.columns.iter().any(|c| c.is_struck(r)));
	edit_run(root, id, |set, ns| {
		child_mut(column_mut(set, ns, column)?, ns, "cels")?.set_text(&text);
		Ok(())
	})?;
	store_lists(root, id)
}

/// New Data Set: an empty run with the columns of the newest one, which the sensors record into from now on.
pub(super) fn new_run(root: &mut Element) -> Result<(), Error> {
	let world = data_world(root);
	if world.runs.len() >= MAX_RUNS {
		return Err(invalid(format!("more than {MAX_RUNS} data sets")));
	}
	let number = |r: &Run| r.name.strip_prefix("run")?.parse::<u32>().ok();
	let name = format!("run{}", world.runs.iter().filter_map(number).max().unwrap_or(0) + 1);
	let mut stamps = last_stamp(root);
	let mut tracker = highest(root, "trackerId");
	let mut style = highest(root, "PPType") as i32;
	let (c, ns) = controller_mut(root)?;
	let data = child_mut(c, &ns, "dataWorld")?;
	let last = data
		.children
		.iter()
		.rposition(|c| c.as_element().is_some_and(|c| ns.is(c, "dataSet")))
		.ok_or_else(|| structure("problem without a DataQuest data set"))?;
	let Some(mut set) = data.children[last].as_element().cloned() else {
		return Err(structure("data set"));
	};
	let mut moved = Vec::new();
	let mut renumber = |e: &mut Element, ns: &Ns| -> Result<(), Error> {
		stamps += 1;
		moved.push((stamp(e, ns), stamps));
		set_text(e, ns, "stamp", &stamps.to_string())
	};
	renumber(&mut set, &ns)?;
	set_text(&mut set, &ns, "dataasetnotes", "")?;
	for column in set.children.iter_mut().filter_map(Node::as_element_mut) {
		if ns.is(column, "dataColumn") {
			renumber(column, &ns)?;
			tracker += 1;
			style += 1;
			let (colour, marker) = column_style(style);
			set_text(column, &ns, "color", &colour.to_string())?;
			set_text(column, &ns, "PPType", &marker.to_string())?;
			set_text(column, &ns, "trackerId", &tracker.to_string())?;
			set_text(column, &ns, "cels", "")?;
		}
	}
	let id = moved[0].1;
	let pretty = Element::with_text(&ns.name("dataSetPrettyName"), &name);
	data.children
		.splice(last + 1..last + 1, [Node::Element(pretty), Node::Element(set)]);
	if ns.text(data, "replay_most_current").is_some_and(|v| v.trim() == "1") {
		set_text(data, &ns, "replay_datasetid", &id.to_string())?;
	}
	let new: Vec<(Option<u32>, u32)> = moved[1..].iter().map(|m| (None, m.1)).collect();
	// The runs have the same columns in the same order.
	let moved = world.runs.iter().flat_map(|r| r.columns.iter().zip(&new));
	follow(root, &moved.filter_map(|(c, n)| Some((c.id?, n.1))).collect());
	show_in_tables(root, &new, 1, 1);
	store_lists(root, id)
}

/// Points the sensors and the meters of the pages at the columns of the new run.
fn follow(e: &mut Element, moved: &HashMap<u32, u32>) {
	let new = |text: &str| Some(moved.get(&text.trim().parse().ok()?)?.to_string());
	if e.local_name() == "snsr" {
		for c in e.children.iter_mut().filter_map(Node::as_element_mut) {
			if c.local_name() == "col"
				&& let Some(id) = new(&c.text())
			{
				c.set_text(&id);
			}
		}
	} else if e.local_name() == "mtr"
		&& let Some(id) = e.attr("cstm").and_then(|t| new(&t))
	{
		e.set_attr("cstm", &id);
	}
	for c in e.children.iter_mut().filter_map(Node::as_element_mut) {
		follow(c, moved);
	}
}

#[cfg(test)]
mod tests {
	use super::super::{VernierEdit, apply};
	use super::*;

	const PROBLEM: &str = "<prob xmlns=\"urn:TI.Problem\"><sym></sym><controller><controller \
		xmlns:vst=\"urn:vstController\" type=\"3\"><vst:dataWorld type=\"4\"><vst:stamp>234</vst:stamp>\
		<vst:dataSetPrettyName>run1</vst:dataSetPrettyName><vst:dataSet type=\"17\"><vst:stop>1</vst:stop>\
		<vst:stamp>237</vst:stamp><vst:dataasetnotes>first</vst:dataasetnotes><vst:dataColumnPrettyName>Time\
		</vst:dataColumnPrettyName><vst:dataColumn type=\"18\"><vst:stamp>431</vst:stamp><vst:edit>0</vst:edit>\
		<vst:trackerId>13</vst:trackerId><vst:unit>s</vst:unit><vst:expr></vst:expr><vst:cels>\
		0-1;&quot;1.000000000&quot;,0-1;&quot;2.000000000&quot;,0-1;&quot;3.000000000&quot;,</vst:cels>\
		</vst:dataColumn><vst:start>1</vst:start></vst:dataSet><vst:replay_datasetid>237</vst:replay_datasetid>\
		<vst:replay_most_current>1</vst:replay_most_current></vst:dataWorld><vst:snsw><vst:snsr><vst:col>431</vst:col>\
		</vst:snsr></vst:snsw></controller></controller><card><wdgt xmlns:vst=\"urn:TI.vstAppC1W\"><vst:app>\
		<vst:mtr cstm=\"431\"></vst:mtr><vst:axis><vst:label>Time (s)</vst:label></vst:axis><vst:table>\
		<vst:tableinfo>431 1 65 0 0</vst:tableinfo><vst:tablesCol>0</vst:tablesCol></vst:table></vst:app></wdgt>\
		</card></prob>";

	fn edit(root: &mut Element, edit: VernierEdit) -> Result<Run, Error> {
		let ns = Ns::fixed("vst", "urn:TI.vstAppC1W");
		apply(root, &[2, 0], &ns, edit, AngleMode::Degree)?;
		Ok(data_world(root).runs[0].clone())
	}

	fn spec(name: &str, formula: Option<&str>) -> ColumnSpec {
		ColumnSpec {
			name: name.into(),
			colour: 2,
			precision: 2,
			formula: formula.map(str::to_owned),
			..ColumnSpec::default()
		}
	}

	fn column(name: &str) -> DataColumn {
		DataColumn {
			name: name.into(),
			..DataColumn::default()
		}
	}

	fn list(root: &Element, name: &str) -> Option<String> {
		crate::sym::read(root)
			.into_iter()
			.find(|v| v.name == name)
			.map(|v| v.value)
	}

	/// A typed cell and a struck row reach the calculated columns that read them, in any order of the columns.
	#[test]
	fn calculated_columns_follow_their_data() {
		let mut root = crate::xml::parse(PROBLEM).unwrap().root;
		let add = |name: &str, formula: Option<&str>, values: &[f64]| VernierEdit::AddColumn {
			spec: spec(name, formula),
			values: values.iter().map(|v| Some(*v)).collect(),
		};
		edit(&mut root, add("Hand", None, &[10.0, 20.0])).unwrap();
		edit(&mut root, add("Both hands", Some("2Hand+time"), &[])).unwrap();
		let run = edit(&mut root, add("Next", Some("Both hands\u{b7}sin(90)"), &[])).unwrap();
		let values = |r: &Run, i: usize| r.columns[i].values.clone();
		assert_eq!(values(&run, 2), [Some(21.0), Some(42.0), None]);
		assert_eq!(values(&run, 3), values(&run, 2));
		assert_eq!((run.columns[1].manual, run.columns[2].manual), (true, false));
		assert_eq!(list(&root, "run1.next").as_deref(), Some("{21.,42.,1.*undef}"));
		let run = edit(
			&mut root,
			VernierEdit::SetCells {
				column: run.columns[1].id.unwrap(),
				row: 2,
				values: vec![Some(-1.5)],
			},
		)
		.unwrap();
		assert_eq!(values(&run, 3), [Some(21.0), Some(42.0), Some(0.0)]);
		assert_eq!(list(&root, "run1.hand").as_deref(), Some("{10.,20.,\u{2212}1.5}"));
		let run = edit(
			&mut root,
			VernierEdit::Strike {
				run: 237,
				rows: vec![1],
				struck: true,
			},
		)
		.unwrap();
		// The struck row keeps what it showed.
		assert_eq!((values(&run, 3)[1], run.columns[3].kept(1)), (Some(42.0), None));
		assert_eq!(list(&root, "run1.next").as_deref(), Some("{21.,_,0.}"));
		// Only manual cells are typed, and a name stands for one column.
		let time = VernierEdit::SetCells {
			column: 431,
			row: 0,
			values: vec![None],
		};
		assert!(edit(&mut root, time).is_err());
		assert!(edit(&mut root, add("hand", None, &[])).is_err());
		assert!(edit(&mut root, add("a,b", None, &[])).is_err());
		assert!(
			root.to_xml()
				.contains("<vst:tableinfo>431 1 65 0 0</vst:tableinfo><vst:tableinfo>432 1 65 0 0")
		);
	}

	/// The cells of TI's activities hold words. They stay when another cell is typed or struck.
	#[test]
	fn cells_hold_words() {
		let mut root = crate::xml::parse(PROBLEM).unwrap().root;
		let condition = VernierEdit::AddColumn {
			spec: spec("Condition", None),
			values: vec![Some(5.0)],
		};
		let id = edit(&mut root, condition).unwrap().columns[1].id.unwrap();
		let words = |row: usize, words: &str| VernierEdit::SetWords {
			column: id,
			row,
			words: words.into(),
		};
		let typed = |row: usize, value: Option<f64>| VernierEdit::SetCells {
			column: id,
			row,
			values: vec![value],
		};
		let shown = |run: &Run| {
			(0..run.columns[1].values.len())
				.map(|r| run.columns[1].cell(r))
				.collect::<Vec<_>>()
		};
		edit(&mut root, words(3, " Recline, \"then\" Stand;\u{1} ")).unwrap();
		edit(&mut root, words(1, "Water")).unwrap();
		let run = edit(&mut root, typed(0, Some(1.5))).unwrap();
		assert_eq!(shown(&run), ["1.50", "Water", "", "Recline, then Stand;"]);
		assert!(root.to_xml().contains(
			"<vst:cels>0-1;&quot;1.500000000&quot;,0-1;&quot;Water&quot;,0-1;&quot;&quot;,0-1;&quot;Recline, then \
			 Stand;&quot;,</vst:cels>"
		));
		assert_eq!(
			list(&root, "run1.condition").as_deref(),
			Some("{1.5,water,1.*undef,1.*undef}")
		);
		// A word of the language is no name: the list stays one that can be read.
		edit(&mut root, words(1, "And")).unwrap();
		assert_eq!(
			list(&root, "run1.condition").as_deref(),
			Some("{1.5,1.*undef,1.*undef,1.*undef}")
		);
		edit(&mut root, words(1, "Water")).unwrap();
		let strike = VernierEdit::Strike {
			run: 237,
			rows: vec![1],
			struck: true,
		};
		assert_eq!(shown(&edit(&mut root, strike).unwrap())[1], "Water");
		let run = edit(&mut root, typed(3, None)).unwrap();
		assert_eq!(shown(&run), ["1.50", "Water"]);
		let run = edit(&mut root, typed(1, Some(2.0))).unwrap();
		assert!(run.columns[1].texts.is_empty() && run.columns[1].values == [Some(1.5), Some(2.0)]);
	}

	/// A name that is no variable name still has its list; two names that shorten to one have one list.
	#[test]
	fn names_lists_as_ti() {
		let names = [
			"Time",
			"2dist",
			"Both hands",
			"time",
			"Temperature of tea",
			"Temperature of milk",
		];
		let run = Run {
			name: "run1".into(),
			columns: names.map(column).into(),
			..Run::default()
		};
		let lists: Vec<Option<String>> = (0..7).map(|i| run.variable(i)).collect();
		let lists: Vec<Option<&str>> = lists.iter().map(Option::as_deref).collect();
		let tea = Some("run1.temperature_of_");
		assert_eq!(
			lists,
			[
				Some("run1.time"),
				Some("run1.var_2dist"),
				Some("run1.both_hands"),
				None,
				tea,
				None,
				None
			]
		);
	}

	#[test]
	fn renames_columns_everywhere() {
		let mut root = crate::xml::parse(PROBLEM).unwrap().root;
		let add = VernierEdit::AddColumn {
			spec: spec("Double", Some("2\u{b7}Time")),
			values: Vec::new(),
		};
		edit(&mut root, add).unwrap();
		assert_eq!(list(&root, "run1.double").as_deref(), Some("{2.,4.,6.}"));
		let set = VernierEdit::SetColumns {
			columns: vec![431],
			spec: ColumnSpec {
				unit: "min".into(),
				..spec("Clock", None)
			},
		};
		let run = edit(&mut root, set).unwrap();
		assert_eq!(
			(run.columns[0].heading().as_str(), run.columns[0].colour),
			("Clock (min)", 2)
		);
		assert_eq!(run.columns[1].formula.as_deref(), Some("2\u{b7}Clock"));
		assert_eq!(run.columns[1].values, [Some(2.0), Some(4.0), Some(6.0)]);
		assert_eq!(list(&root, "run1.clock").as_deref(), Some("{1.,2.,3.}"));
		assert!(list(&root, "run1.time").is_none());
		assert!(root.to_xml().contains("<vst:label>Clock (min)</vst:label>"));
	}

	/// The next run has the columns of the newest one without its cells; the sensors record into it.
	#[test]
	fn new_data_set() {
		let mut root = crate::xml::parse(PROBLEM).unwrap().root;
		edit(&mut root, VernierEdit::NewRun).unwrap();
		let w = data_world(&root);
		let new = &w.runs[1];
		assert_eq!(
			(new.name.as_str(), new.columns[0].heading().as_str()),
			("run2", "Time (s)")
		);
		assert!(new.columns[0].values.is_empty() && w.runs[0].columns[0].values.len() == 3);
		let id = new.columns[0].id;
		assert_eq!((w.sensors[0].column, w.replay.run), (id, new.id));
		assert_eq!((new.columns[0].colour, new.columns[0].marker), column_style(1));
		assert!(id != w.runs[0].columns[0].id && new.id != w.runs[0].id);
		assert_eq!(list(&root, "run2.time").as_deref(), Some("{}"));
		let xml = root.to_xml();
		assert!(xml.contains(&format!("cstm=\"{}\"", id.unwrap())));
		assert_eq!(xml.matches("first").count(), 1);
		assert!(xml.contains(&format!("0 0</vst:tableinfo><vst:tableinfo>{} 1 65 1 0<", id.unwrap())));
	}

	#[test]
	fn refuses_expressions_without_rows() {
		let mut root = crate::xml::parse(PROBLEM).unwrap().root;
		let add = VernierEdit::AddColumn {
			spec: spec("Double", Some("2\u{b7}Time")),
			values: Vec::new(),
		};
		let run = edit(&mut root, add).unwrap();
		let check = |column, f: &str| check_formula(&run, column, f, AngleMode::Radian);
		assert_eq!(check(None, "Double/Time"), Ok(()));
		assert_eq!(check(None, "mean(Time)"), Ok(()));
		assert_eq!(check(None, " "), Err(FormulaFault::Empty));
		assert_eq!(check(None, "2+2"), Err(FormulaFault::NoColumn));
		assert_eq!(check(None, "Times+1"), Err(FormulaFault::NoColumn));
		assert_eq!(check(Some(1), "Double+1"), Err(FormulaFault::Loop));
		assert_eq!(check(Some(0), "Double+1"), Err(FormulaFault::Loop));
		assert_eq!(check(None, "Time+("), Err(FormulaFault::NoList));
		assert_eq!(check(None, "2time+time2"), Err(FormulaFault::NoList));
		let long = format!("Time+{}", "1".repeat(200_000));
		assert_eq!(check(None, &long), Err(FormulaFault::NoColumn));
	}
}
