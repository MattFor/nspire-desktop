//! A collection: the readings of sensors go into a run, as TI stores them.

use std::collections::BTreeMap;

use nspire_math::format::AngleMode;

use super::columns::{
	self, MAX_DATA_ROWS, column_elements, column_mut, column_style, highest, same, show_in_tables, store_meter,
	stored_cells,
};
use super::edit::{apply, child_mut, controller_mut, decimal, edit_run, last_stamp, list_number, object, push};
use super::edit::{set_text, store_lists};
use super::new::PAGE;
use super::{
	ColumnSpec, DataColumn, DataWorld, EVENTS_WITH_ENTRY, MAX_COLUMNS, Run, SELECTED_EVENTS, TIME_BASED, TRIGGER_TYPES,
	Trigger, VernierEdit, data_world, variable_name, vernier, whole,
};
use crate::sym::{VarKind, Variable};
use crate::xml::{Element, Node, Ns};
use crate::{Error, invalid};

/// `dataColumnFlags` of the column that a run is recorded over **[TI]**.
const BASE: &str = "386";
/// The same of a sensor's column.
const SENSOR: &str = "1";

/// The same of Velocity and Acceleration, with the end of the range that their graph starts at **[TI]**.
pub(super) const MOTION: [(&str, f64); 2] = [("18448", 5.0), ("20496", 100.0)];
/// Vernier's number of the motion sensors that connect by USB.
const USB_MOTION: u8 = 69;

/// A sensor and what it gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Recorded {
	/// TI's name of the sensor type: `USB_TMP` is Go!Temp **[TI]**.
	pub id: String,
	/// Vernier's number of the sensor type.
	pub number: u8,
	/// The name of the sensor.
	pub sensor: String,
	/// Its column. A name that a typed column has gets a number.
	pub spec: ColumnSpec,
	/// The calibration for degrees Celsius, or the sensor's own unit.
	pub k: [f64; 3],
	/// The calibration belongs to the document.
	pub saved: bool,
	/// The readings are turned over.
	pub reversed: bool,
	/// The lowest and the highest value it usually gives.
	pub range: (f64, f64),
	/// One reading for each row; `None` is a lost one.
	pub values: Vec<Option<f64>>,
}

/// A collection that starts (no rows yet) or ended.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Collection {
	/// The run it goes into, by stamp. Without it, or when it is gone, a new run.
	pub run: Option<u32>,
	/// The column of the times.
	pub base: ColumnSpec,
	/// The time of each row.
	pub at: Vec<Option<f64>>,
	/// The sensors.
	pub sensors: Vec<Recorded>,
	/// The times it starts and ends at. Those before 0 come before the event of a trigger.
	pub span: (f64, f64),
}

/// Which of the sensors `names` is number `at` of the sensors `others`: the one of its name at the same place, else the
/// only one of its name. Two sensors of a kind have one name, and settings must not go over to the wrong one.
pub fn same_sensor(names: &[&str], others: &[&str], at: usize) -> Option<usize> {
	let name = others.get(at)?;
	if names.get(at) == Some(name) {
		return Some(at);
	}
	let places = |all: &[&str]| all.iter().filter(|n| *n == name).count();
	let only = places(names) == 1 && places(others) == 1;
	names.iter().position(|n| n == name).filter(|_| only)
}

/// A column that a collection writes. TI lets the user type into the one of typed events.
fn is_recorded(c: &DataColumn) -> bool {
	c.base || !c.manual && c.formula.is_none()
}

/// The names of the columns that the sensors at the places `sensors` record into.
fn columns_of(world: &DataWorld, sensors: &[usize]) -> Vec<String> {
	let column = |i: &usize| world.column(world.sensors.get(*i)?.column?);
	sensors.iter().filter_map(column).map(|(_, c)| c.name.clone()).collect()
}

/// The names of the columns of other sensors than those of the collection.
fn waiting(world: &DataWorld, c: &Collection) -> Vec<String> {
	columns_of(world, &world.waiting(kinds(c)))
}

fn kinds(c: &Collection) -> Vec<u32> {
	c.sensors.iter().map(|s| s.number.into()).collect()
}

/// The names of the columns the collection writes, the base first: the one of an earlier collection, or a free name.
/// The columns `kept` belong to other sensors.
fn names(run: &Run, c: &Collection, kept: &[String]) -> Vec<String> {
	let mut out: Vec<String> = Vec::new();
	for (i, spec) in std::iter::once(&c.base)
		.chain(c.sensors.iter().map(|s| &s.spec))
		.enumerate()
	{
		let fits = |name: &String| {
			let own = |o: &&DataColumn| same(&o.name, name);
			!out.iter().chain(kept).any(|n| same(n, name))
				&& run
					.columns
					.iter()
					.find(own)
					.is_none_or(|o| is_recorded(o) && o.base == (i == 0))
		};
		let numbered = (2..).map(|n| format!("{} {n}", spec.name));
		let free = std::iter::once(spec.name.clone()).chain(numbered).find(fits);
		out.extend(free);
	}
	out
}

/// Gives every run the columns the collection needs, in front of the typed and the calculated ones.
fn add_columns(root: &mut Element, c: &Collection, names: &[String]) -> Result<(), Error> {
	let mut stamps = last_stamp(root);
	let mut tracker = highest(root, "trackerId");
	let mut style = highest(root, "PPType") as i32;
	let old = data_world(root).runs.pop().map_or(Vec::new(), |r| r.columns);
	let specs = std::iter::once(&c.base).chain(c.sensors.iter().map(|s| &s.spec));
	let wanted: Vec<(&String, &ColumnSpec)> = names.iter().zip(specs).collect();
	for run in data_world(root).runs {
		let Some(id) = run.id else { continue };
		let next = run.columns.iter().find(|c| !is_recorded(c) && !c.motion);
		let next = next.and_then(|c| c.id);
		let mut added = Vec::new();
		edit_run(root, id, |set, ns| {
			for (i, (name, spec)) in wanted.iter().enumerate() {
				if run.columns.iter().any(|c| same(&c.name, name)) {
					continue;
				}
				stamps += 1;
				tracker += 1;
				added.push((next, stamps));
				let (flags, (colour, marker)) = if i == 0 {
					(BASE, (1, -1))
				} else {
					style += 1;
					let flags = spec.formula.as_ref().map_or(SENSOR, |_| MOTION[(i - 1).min(1)].0);
					(flags, column_style(style))
				};
				let del = spec.formula.is_some();
				let spec = ColumnSpec {
					name: (*name).clone(),
					colour,
					marker,
					..(*spec).clone()
				};
				let new = column_elements(ns, &spec, (stamps, tracker), flags, (false, del), String::new())?;
				let is_next = |c: &Node| {
					let c = c.as_element().filter(|c| ns.is(c, "dataColumn"));
					c.is_some_and(|c| super::stamp(c, ns) == next)
				};
				// The name of a column stands before it.
				let place = next.and_then(|_| set.children.iter().position(is_next));
				let place = place.and_then(|end| {
					let head = |c: &Node| c.as_element().is_some_and(|c| ns.is(c, "dataColumnPrettyName"));
					set.children[..end].iter().rposition(head)
				});
				match place {
					Some(at) => {
						set.children.splice(at..at, new.map(Node::Element));
					}
					None => new.into_iter().for_each(|e| push(set, ns, e)),
				}
			}
			Ok(())
		})?;
		show_in_tables(root, &added, 0, 0);
		store_lists(root, id)?;
	}
	let (base, names) = names.split_first().ok_or_else(|| invalid("no base column"))?;
	for (s, name) in c.sensors.iter().zip(names) {
		if s.number == USB_MOTION && !old.iter().any(|o| same(&o.name, name)) {
			add_motion(root, c, base, (name, &s.spec.unit))?;
		}
	}
	Ok(())
}

/// The sensor `stamp` as the document lists it, with the stamp of its interface; an offline one has none **[TI]**.
fn sensor_object(ns: &Ns, s: &Recorded, column: u32, stamp: u32, interface: Option<u32>) -> Result<Element, Error> {
	// 11 is a Go!Temp; TI's numbers of the others are not known.
	let (channel, kind) = if interface.is_some() { ("1", "11") } else { ("-1", "0") };
	let fields = vec![
		("id", s.id.clone()),
		("dchn", channel.into()),
		("dtyp", kind.into()),
		("dstm", interface.unwrap_or(0).to_string()),
		("col", column.to_string()),
		("auto", s.number.to_string()),
		("savecal", u8::from(s.saved).to_string()),
		("reversed", u8::from(s.reversed).to_string()),
		("roc", "1".into()),
		("unit", unit_code(&s.spec.unit).to_string()),
		("k0", decimal(s.k[0])),
		("k1", decimal(s.k[1])),
		("k2", decimal(s.k[2])),
		("k3", "0".into()),
		("sensorname", s.sensor.clone()),
		("sensorcolnamelng", s.spec.name.clone()),
		("sensorcolnameshrt", s.spec.short.clone()),
		("sensordispunit", s.spec.unit.clone()),
	];
	let mut out = object(ns, "snsr", "8", stamp, fields);
	set_text(&mut out, ns, "mFlags", "0")?;
	Ok(out)
}

/// Lists the sensors in the problem, each with its column, and gives their stamps. Behind them stay those that are not
/// connected and have a calibration that was saved with the document, and the offline ones of another kind.
fn store_sensors(root: &mut Element, c: &Collection, ids: &[u32]) -> Result<Vec<u32>, Error> {
	store_base(root, ids[0])?;
	let world = data_world(root);
	let mut stamps = last_stamp(root);
	let (controller, ns) = controller_mut(root)?;
	let list = child_mut(controller, &ns, "snsw")?;
	let connected: Vec<&str> = c.sensors.iter().map(|s| s.spec.name.as_str()).collect();
	let known: Vec<&str> = world.sensors.iter().map(|s| s.name.as_str()).collect();
	let waiting = world.waiting(kinds(c));
	let is_away = |(i, _): &(usize, &Element)| {
		let Some(s) = world.sensors.get(*i) else { return false };
		if s.offline {
			return waiting.contains(i);
		}
		let now = same_sensor(&connected, &known, *i).map(|n| u32::from(c.sensors[n].number));
		s.saved && now != Some(s.number)
	};
	let mut away = Vec::new();
	for (_, s) in ns.children(list, "snsr").enumerate().filter(is_away) {
		let device = ns.text(s, "dstm").and_then(|d| d.trim().parse().ok());
		let mut devices = ns.children(list, "devc");
		away.extend(
			devices
				.find(|d| device.is_some() && super::stamp(d, &ns) == device)
				.cloned(),
		);
		away.push(s.clone());
	}
	let old = |e: &Node| {
		let e = e.as_element();
		e.is_some_and(|e| ns.is(e, "devc") || ns.is(e, "snsr"))
	};
	list.children.retain(|e| !old(e));
	let mut out = Vec::new();
	for (s, id) in c.sensors.iter().zip(&ids[1..]) {
		stamps += 2;
		out.push(stamps);
		let mut interface = object(&ns, "devc", "11", stamps - 1, Vec::new());
		set_text(&mut interface, &ns, "mFlags", "0")?;
		push(list, &ns, interface);
		push(list, &ns, sensor_object(&ns, s, *id, stamps, Some(stamps - 1))?);
	}
	away.into_iter().for_each(|e| push(list, &ns, e));
	// The trigger stays with its sensor, and is off without it.
	if let Some(t) = &world.trigger {
		let new = t
			.sensor
			.and_then(|old| same_sensor(&connected, &known, old))
			.map(|i| out[i]);
		set_text(controller, &ns, "dataCollection/trigsen", &new.unwrap_or(0).to_string())?;
		if new.is_none() {
			set_text(controller, &ns, "dataCollection/triggerenable", "0")?;
		}
	}
	forget_sensors(root)?;
	Ok(out)
}

/// The stamps of the columns `names` of a run.
fn column_ids(run: &Run, names: &[String]) -> Result<Vec<u32>, Error> {
	let find = |n: &String| run.columns.iter().find(|c| same(&c.name, n)).and_then(|c| c.id);
	let ids: Vec<u32> = names.iter().filter_map(find).collect();
	if ids.len() != names.len() {
		return Err(invalid("a collection without its columns"));
	}
	Ok(ids)
}

/// Gives the runs the columns of the sensors and the problem their settings. Readings stay as they are.
pub(super) fn set_up(root: &mut Element, c: &Collection) -> Result<(), Error> {
	if c.sensors.is_empty() {
		return Err(invalid("no sensor to set up"));
	}
	let kept = waiting(&data_world(root), c);
	let (run, ids) = give_columns(root, c, &kept)?;
	let sensors = store_sensors(root, c, &ids)?;
	name_sensors(root, run, &ids, &sensors)
}

/// Gives the runs the columns of the collection: the newest run and its columns, the base first.
fn give_columns(root: &mut Element, c: &Collection, kept: &[String]) -> Result<(u32, Vec<u32>), Error> {
	let newest = |root: &Element| {
		let run = data_world(root).runs.pop();
		run.and_then(|r| r.id.map(|id| (r, id)))
			.ok_or_else(|| invalid("no data set to collect into"))
	};
	let names = names(&newest(root)?.0, c, kept);
	add_columns(root, c, &names)?;
	let (run, id) = newest(root)?;
	Ok((id, column_ids(&run, &names)?))
}

/// Tells the columns `ids` of a run, the base first, their sensors.
fn name_sensors(root: &mut Element, run: u32, ids: &[u32], sensors: &[u32]) -> Result<(), Error> {
	edit_run(root, run, |set, ns| {
		for (id, sensor) in ids[1..].iter().zip(sensors) {
			set_text(column_mut(set, ns, *id)?, ns, "snst", &sensor.to_string())?;
		}
		Ok(())
	})
}

/// Frees the columns of sensors that the document no longer has. TI's software ends at a meter of a column whose
/// sensor is missing **[TI]**.
pub(super) fn forget_sensors(root: &mut Element) -> Result<(), Error> {
	let (controller, ns) = controller_mut(root)?;
	let sensors = ns.children(controller, "snsw").flat_map(|s| ns.children(s, "snsr"));
	let known: Vec<u32> = sensors.filter_map(|s| super::stamp(s, &ns)).collect();
	fn elements(e: &mut Element) -> impl Iterator<Item = &mut Element> {
		e.children.iter_mut().filter_map(Node::as_element_mut)
	}
	for world in elements(controller).filter(|e| ns.is(e, "dataWorld")) {
		for column in elements(world).filter(|e| ns.is(e, "dataSet")).flat_map(elements) {
			if whole(column, &ns, "snst").is_some_and(|s| s != 0 && !known.contains(&s)) {
				set_text(column, &ns, "snst", "0")?;
			}
		}
	}
	Ok(())
}

/// Lists one more sensor, which is not connected yet, with a column of its own and a meter **[TI]**.
pub(super) fn add_offline(root: &mut Element, c: &Collection) -> Result<(), Error> {
	let world = data_world(root);
	let [s] = c.sensors.as_slice() else {
		return Err(invalid("one offline sensor at a time"));
	};
	if world.sensors.len() >= MAX_COLUMNS {
		return Err(invalid(format!("more than {MAX_COLUMNS} sensors")));
	}
	let all: Vec<usize> = (0..world.sensors.len()).collect();
	let (run, ids) = give_columns(root, c, &columns_of(&world, &all))?;
	let stamp = last_stamp(root) + 1;
	let (controller, own) = controller_mut(root)?;
	let new = sensor_object(&own, s, ids[1], stamp, None)?;
	push(child_mut(controller, &own, "snsw")?, &own, new);
	name_sensors(root, run, &ids, &[stamp])?;
	if s.range.0 < s.range.1 {
		edit_run(root, run, |set, ns| {
			let column = column_mut(set, ns, ids[1])?;
			set_text(column, ns, "rmin", &decimal(s.range.0))?;
			set_text(column, ns, "rmax", &decimal(s.range.1))
		})?;
	}
	if let Some((_, column)) = data_world(root).column(ids[1]) {
		store_meter(root, None, &column.name)?;
	}
	add_meters(root, &ids[1..])
}

/// Velocity and Acceleration, which a motion sensor brings with its column `position` of the unit `unit` **[TI]**.
fn add_motion(root: &mut Element, c: &Collection, time: &str, (position, unit): (&str, &str)) -> Result<(), Error> {
	let names = [("Velocity", "Vel"), ("Acceleration", "Acc")];
	let sensors = names.into_iter().zip(columns::MOTION_UNITS).zip(1..);
	let sensors = sensors.map(|(((name, short), per), order)| Recorded {
		spec: ColumnSpec {
			name: name.into(),
			short: short.into(),
			unit: format!("{unit}{per}"),
			precision: 2,
			formula: Some(format!("derivative ({position}, {time}, {order}, 0)")),
			..ColumnSpec::default()
		},
		..Recorded::default()
	});
	let motion = Collection {
		base: c.base.clone(),
		sensors: sensors.collect(),
		..Collection::default()
	};
	let (_, ids) = give_columns(root, &motion, &[])?;
	let world = data_world(root);
	for (_, column) in ids[1..].iter().filter_map(|id| world.column(*id)) {
		store_meter(root, None, &column.name)?;
	}
	Ok(())
}

/// Triggering ▸ Set Up, which also turns the trigger on.
pub(super) fn set_trigger(root: &mut Element, t: &Trigger) -> Result<(), Error> {
	let (controller, ns) = controller_mut(root)?;
	let stamps = ns.children(controller, "snsw").flat_map(|s| ns.children(s, "snsr"));
	let sensor = t.sensor.and_then(|i| super::stamp(stamps.into_iter().nth(i)?, &ns));
	let Some(sensor) = sensor.filter(|_| t.threshold.is_finite() && (0.0..=100.0).contains(&t.prestore)) else {
		return Err(invalid(format!("no trigger {t:?}")));
	};
	for (field, text) in [
		("trigsen", sensor.to_string()),
		("trigtype", TRIGGER_TYPES[usize::from(!t.rising)].to_string()),
		("trigthresh", decimal(t.threshold)),
		("trigpre", decimal(t.prestore)),
		("triggerenable", u8::from(t.enabled).to_string()),
	] {
		set_text(controller, &ns, &format!("dataCollection/{field}"), &text)?;
	}
	Ok(())
}

/// Names the column the runs are recorded over in the settings of the mode. TI does it for Time **[TI]**; for events it
/// follows from the names of the fields.
fn store_base(root: &mut Element, id: u32) -> Result<(), Error> {
	let field = match data_world(root).mode {
		Some(EVENTS_WITH_ENTRY) => "ewe",
		Some(SELECTED_EVENTS) => "se",
		_ => "time",
	};
	let (controller, ns) = controller_mut(root)?;
	set_text(controller, &ns, &format!("dataCollection/{field}"), &id.to_string())
}

/// Collection Mode. The column the runs are recorded over takes the name and the unit; an events mode makes one when
/// there is none, so that they are not lost before a sensor is connected.
pub(super) fn set_mode(root: &mut Element, mode: u32, base: &ColumnSpec, average: bool) -> Result<(), Error> {
	if !(TIME_BASED..=SELECTED_EVENTS).contains(&mode) {
		return Err(invalid(format!("no collection mode {mode}")));
	}
	let (controller, ns) = controller_mut(root)?;
	set_text(controller, &ns, "dataCollection/mode", &mode.to_string())?;
	let average_of = match mode {
		EVENTS_WITH_ENTRY => Some("dataCollection/ewea"),
		SELECTED_EVENTS => Some("dataCollection/sea"),
		_ => None,
	};
	if let Some(field) = average_of {
		set_text(controller, &ns, field, if average { "1" } else { "0" })?;
	}
	let bases = |root: &Element| -> Vec<DataColumn> {
		let first = |r: Run| r.columns.into_iter().find(|c| c.base && is_recorded(c));
		data_world(root).runs.into_iter().filter_map(first).collect()
	};
	let old = bases(root);
	if old.is_empty() && mode != TIME_BASED {
		let c = Collection {
			base: base.clone(),
			..Collection::default()
		};
		if data_world(root)
			.runs
			.iter()
			.flat_map(|r| &r.columns)
			.any(|o| same(&o.name, &base.name))
		{
			return Err(invalid(format!("column name {:?} is taken", base.name)));
		}
		add_columns(root, &c, std::slice::from_ref(&base.name))?;
	}
	for column in old {
		let spec = ColumnSpec {
			colour: column.colour,
			marker: column.marker,
			..base.clone()
		};
		columns::set_columns(root, column.id.as_slice(), &spec)?;
	}
	match bases(root).last().and_then(|c| c.id) {
		Some(id) => store_base(root, id),
		None => Ok(()),
	}
}

/// TI's number of a unit, as far as it is known **[TI]**. 1 is no unit.
pub(super) fn unit_code(unit: &str) -> u8 {
	match unit {
		"m/s²" => 13,
		"µS/cm" => 25,
		"N" => 30,
		"lux" => 33,
		"NTU" => 34,
		"mT" => 35,
		"dB" => 48,
		"A" => 58,
		"V" => 2,
		"°C" => 3,
		"°F" => 4,
		"m" => 6,
		"kPa" => 16,
		_ => 1,
	}
}

/// Starts or ends a collection: the runs get its columns, the run its readings, the problem its sensors, and the page
/// shows them.
pub(super) fn collect(
	root: &mut Element,
	path: &[usize],
	ns: &Ns,
	c: &Collection,
	angle: AngleMode,
) -> Result<(), Error> {
	let rows = c.at.len();
	if c.sensors.is_empty() || rows > MAX_DATA_ROWS || c.sensors.iter().any(|s| s.values.len() > rows) {
		return Err(invalid(format!("no collection of {rows} rows")));
	}
	let world = data_world(root);
	let Some(newest) = world.runs.last() else {
		return Err(invalid("no data set to collect into"));
	};
	let names = names(newest, c, &waiting(&world, c));
	add_columns(root, c, &names)?;
	if !world.runs.iter().any(|r| r.id.is_some() && r.id == c.run) {
		columns::new_run(root)?;
	}
	let world = data_world(root);
	let run = world.runs.iter().find(|r| r.id.is_some() && r.id == c.run);
	let Some((run, stamp)) = run.or(world.runs.last()).and_then(|r| Some((r, r.id?))) else {
		return Err(invalid("a data set without a number"));
	};
	let ids = column_ids(run, &names)?;
	let sensors = store_sensors(root, c, &ids)?;
	edit_run(root, stamp, |set, ns| {
		for old in run.columns.iter().filter(|c| is_recorded(c)) {
			if let Some(id) = old.id {
				set_text(column_mut(set, ns, id)?, ns, "cels", "")?;
			}
		}
		let base = (&c.base, &c.at, c.span, 0);
		let others = c.sensors.iter().zip(&sensors);
		let others = others.map(|(s, stamp)| (&s.spec, &s.values, s.range, *stamp));
		for (id, (spec, values, range, sensor)) in ids.iter().zip(std::iter::once(base).chain(others)) {
			let mut cells = values.clone();
			// Every column of a run has all its rows.
			cells.resize(rows, None);
			// A run that goes on keeps its struck readings.
			let old = run.columns.iter().find(|c| c.id == Some(*id));
			let struck = |i: usize| old.is_some_and(|c| c.is_struck(i) && c.values.get(i) == cells.get(i));
			let column = column_mut(set, ns, *id)?;
			for (name, text) in [
				("snst", sensor.to_string()),
				("prec", spec.precision.to_string()),
				("rmin", decimal(range.0)),
				("rmax", decimal(range.1)),
				("unit", spec.unit.clone()),
				("shnm", spec.short.clone()),
				("cels", stored_cells(&cells, &BTreeMap::new(), struck)),
			] {
				set_text(column, ns, name, &text)?;
			}
		}
		Ok(())
	})?;
	store_lists(root, stamp)?;
	for old in &run.columns {
		if let Some(id) = old.id {
			columns::follow_unit(root, id, &old.unit)?;
		}
	}
	// TI stores the digits that the meter shows **[TI]**.
	let last = |values: &[Option<f64>], spec: &ColumnSpec| {
		let v = values.iter().rev().flatten().next()?;
		format!("{v:.*}", spec.precision).parse::<f64>().ok()
	};
	let lasts = std::iter::once(last(&c.at, &c.base)).chain(c.sensors.iter().map(|s| last(&s.values, &s.spec)));
	for (name, value) in names.iter().zip(lasts) {
		store_meter(root, None, name)?;
		if let Some((name, v)) = variable_name("meter", name).zip(value) {
			crate::sym::set(root, &Variable::new(&name, VarKind::Number, &list_number(v)))?;
		}
	}
	columns::recalculate(root, angle)?;
	show(root, path, ns, c, (&names, &ids), angle)
}

/// Puts the collection on the page: a meter for each sensor, a graph for the first two, and axes that fit.
fn show(
	root: &mut Element,
	path: &[usize],
	ns: &Ns,
	c: &Collection,
	(names, ids): (&[String], &[u32]),
	angle: AngleMode,
) -> Result<(), Error> {
	let page = vernier(root.element(path).ok_or_else(|| invalid("no page"))?, ns);
	let heading = |i: usize, spec: &ColumnSpec| {
		let column = DataColumn {
			name: names[i].clone(),
			unit: spec.unit.clone(),
			..DataColumn::default()
		};
		column.heading()
	};
	let mut edits = Vec::new();
	if page.base != Some(ids[0]) {
		edits.push(VernierEdit::Page(vec![
			("graphView/baseId".into(), ids[0].to_string()),
			("graphView/axis/label".into(), heading(0, &c.base)),
		]));
	}
	// A graph of Velocity or Acceleration stays one, with the column of this run.
	let world = data_world(root);
	let motion = |g: usize| {
		let (_, old) = world.column(*page.graphs.get(g)?.traces.first()?)?;
		let run = world
			.runs
			.iter()
			.find(|r| r.columns.iter().any(|c| c.id == Some(ids[0])))?;
		let new = run.columns.iter().find(|c| c.motion && c.name == old.name)?;
		if old.motion { Some((new.id?, new)) } else { None }
	};
	let traced = |g: usize| motion(g).is_some() || page.graphs.get(g).is_some_and(|p| p.traces.contains(&ids[g + 1]));
	let shown = c.sensors.len().min(page.graphs.len()).min(2);
	if !(0..shown).all(traced) {
		edits.push(VernierEdit::ShowGraphs([true, shown > 1]));
	}
	let started = c.at.is_empty();
	let ends = |values: &[Option<f64>]| {
		let v = values.iter().flatten();
		let ends = v.fold(None, |r: Option<(f64, f64)>, v| {
			Some(r.map_or((*v, *v), |(a, b)| (a.min(*v), b.max(*v))))
		});
		ends.map(|(a, b)| if a < b { (a, b) } else { (a - 1.0, b + 1.0) })
	};
	let fitted = |data: Option<(f64, f64)>| match page.autoscale_after {
		_ if started => None,
		0 => data,
		1 => data.map(|(a, b)| (a.min(0.0), b.max(0.0))),
		_ => None,
	};
	let span = if started { Some(c.span) } else { fitted(ends(&c.at)) };
	edits.extend(
		span.filter(|(a, b)| a < b)
			.map(|data| VernierEdit::Autoscale { graph: None, data }),
	);
	for (g, graph) in page.graphs.iter().enumerate().take(2) {
		let Some((id, column)) = motion(g) else { continue };
		if !graph.traces.contains(&id) {
			edits.push(VernierEdit::Traces {
				graph: g,
				columns: vec![id],
				label: column.heading(),
			});
		}
		let data = if started {
			column.range
		} else {
			fitted(ends(&column.values))
		};
		edits.extend(
			data.filter(|(a, b)| a < b)
				.map(|data| VernierEdit::Autoscale { graph: Some(g), data }),
		);
	}
	for (g, s) in c.sensors.iter().enumerate().take(shown) {
		if motion(g).is_some() {
			continue;
		}
		if !traced(g) {
			edits.push(VernierEdit::Traces {
				graph: g,
				columns: vec![ids[g + 1]],
				label: heading(g + 1, &s.spec),
			});
		} else if page.graphs[g].traces.len() == 1 {
			// The unit may be another one now.
			let label = heading(g + 1, &s.spec);
			edits.push(VernierEdit::Page(vec![(
				format!("graphView/graph.{g}/axis/label"),
				label,
			)]));
		}
		let data = if started {
			Some(s.range)
		} else {
			fitted(ends(&s.values))
		};
		edits.extend(
			data.filter(|(a, b)| a < b)
				.map(|data| VernierEdit::Autoscale { graph: Some(g), data }),
		);
	}
	for e in edits {
		apply(root, path, ns, e, angle)?;
	}
	add_meters(root, &ids[1..])
}

/// Gives every page of the problem a meter for each of the columns that has none there **[TI]**.
fn add_meters(root: &mut Element, columns: &[u32]) -> Result<(), Error> {
	let mut stamps = last_stamp(root);
	let cards = root.children.iter_mut().filter_map(Node::as_element_mut);
	for w in cards.flat_map(|c| c.children.iter_mut().filter_map(Node::as_element_mut)) {
		let Some(ns) = Ns::of(w, PAGE) else { continue };
		let meters = child_mut(child_mut(w, &ns, "app")?, &ns, "mtrv")?;
		for id in columns {
			let id = id.to_string();
			if !ns
				.children(meters, "mtr")
				.any(|m| m.attr("cstm").as_deref() == Some(&id))
			{
				stamps += 1;
				let meter = object(&ns, "mtr", "38", stamps, Vec::new()).attr_with("cstm", &id);
				push(meters, &ns, meter);
			}
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::super::new::new_page;
	use super::super::{DataWorld, KnownSensor, NEW_TIMING, Vernier};
	use super::*;
	use crate::xml;

	const PATH: [usize; 2] = [2, 0];

	fn page_ns() -> Ns {
		Ns::fixed("vst", "urn:TI.vstAppC1W")
	}

	fn experiment() -> Element {
		let mut root = xml::parse("<prob xmlns=\"urn:TI.Problem\"><sym></sym><card></card></prob>")
			.unwrap()
			.root;
		let page = new_page(&mut root).unwrap();
		root.element_mut(&[2]).unwrap().children.push(Node::Element(page));
		root
	}

	fn edit(root: &mut Element, e: VernierEdit) -> Result<(DataWorld, Vernier), Error> {
		apply(root, &PATH, &page_ns(), e, AngleMode::Radian)?;
		assert_eq!(strangers(root), 0, "a column names a sensor that is gone");
		Ok((data_world(root), vernier(root.element(&PATH).unwrap(), &page_ns())))
	}

	/// How many columns name a sensor that the document does not have.
	fn strangers(root: &Element) -> usize {
		let xml = root.to_xml();
		let numbers = |tag: &str, text: &str| -> Vec<u32> {
			let after = |t: &str| t.split_once(tag).and_then(|t| t.1.split('<').next()?.parse().ok());
			text.split("</vst:").filter_map(after).collect()
		};
		let sensors = xml.split("<vst:snsr ").skip(1);
		let known: Vec<u32> = sensors
			.flat_map(|s| numbers("<vst:stamp>", s).first().copied())
			.collect();
		let named = numbers("<vst:snst>", &xml).into_iter();
		named.filter(|n| *n != 0 && !known.contains(n)).count()
	}

	fn spec(name: &str, short: &str, unit: &str, precision: usize) -> ColumnSpec {
		ColumnSpec {
			name: name.into(),
			short: short.into(),
			unit: unit.into(),
			precision,
			..ColumnSpec::default()
		}
	}

	fn sensor(id: &str, spec: ColumnSpec, values: &[Option<f64>]) -> Recorded {
		Recorded {
			id: id.into(),
			number: 60,
			sensor: "Go!Temp".into(),
			spec,
			k: [-256.0, 102.4, 0.0],
			range: (0.0, 50.0),
			values: values.to_vec(),
			..Recorded::default()
		}
	}

	fn collection(run: Option<u32>, rows: usize, sensors: Vec<Recorded>) -> VernierEdit {
		VernierEdit::Collect(Collection {
			run,
			base: spec("Time", "Time", "s", 1),
			at: (0..rows).map(|i| Some(i as f64 / 2.0)).collect(),
			sensors,
			span: (0.0, 10.0),
		})
	}

	fn names(run: &Run) -> Vec<&str> {
		run.columns.iter().map(|c| c.name.as_str()).collect()
	}

	fn value(root: &Element, name: &str) -> Option<String> {
		let all = crate::sym::read(root).into_iter();
		all.filter(|v| v.name == name).map(|v| v.value).next()
	}

	/// The start makes the columns, the graph and the meter; the end fills the same run and no other.
	#[test]
	fn a_collection_starts_and_ends_in_one_run() {
		let mut root = experiment();
		let temperature = || spec("Temperature", "Temp", "°C", 1);
		let start = collection(None, 0, vec![sensor("USB_TMP", temperature(), &[])]);
		let first = data_world(&root).runs[0].id;
		let (world, page) = edit(&mut root, start).unwrap();
		// A new run, because none was named.
		assert_eq!(world.runs.len(), 2);
		assert_eq!(world.runs[0].id, first);
		for r in &world.runs {
			assert_eq!(names(r), ["Time", "Temperature", "x", "y"]);
		}
		let run = &world.runs[1];
		assert!(run.columns[0].base && !run.columns[1].base && !run.columns[1].manual);
		// TI's column of typed events: the user may type into it, and the run is still recorded over it.
		let typed = root.to_xml().replacen("\"386\"", "\"388\"", 1).replacen(
			"<vst:edit>0</vst:edit>",
			"<vst:edit>1</vst:edit>",
			1,
		);
		let events = data_world(&crate::xml::parse(&typed).unwrap().root).runs[0].columns[0].clone();
		assert!(events.base && events.manual && is_recorded(&events));
		assert_eq!(
			(page.base, page.graphs[0].traces.clone()),
			(run.columns[0].id, vec![run.columns[1].id.unwrap()])
		);
		assert_eq!((world.sensors.len(), world.sensors[0].column), (1, run.columns[1].id));

		let values = [Some(21.5), None, Some(23.27)];
		let end = collection(run.id, 4, vec![sensor("USB_TMP", temperature(), &values)]);
		let (world, _) = edit(&mut root, end).unwrap();
		let run = &world.runs[1];
		assert_eq!(world.runs.len(), 2);
		assert_eq!(run.columns[0].values, [Some(0.0), Some(0.5), Some(1.0), Some(1.5)]);
		// A lost reading and a missing last one are empty cells.
		assert_eq!(run.columns[1].values, [Some(21.5), None, Some(23.27), None]);
		assert!(world.runs[0].columns.iter().all(|c| c.values.is_empty()));
		assert_eq!(value(&root, "meter.temperature").as_deref(), Some("23.3"));
		let list = value(&root, "run2.temperature").unwrap();
		assert!(list.contains("21.5") && list.contains("23.27"), "{list}");

		// The run goes on: its struck reading stays struck. Other readings in its place are not.
		let (id, rows) = (run.id, vec![0]);
		let strike = VernierEdit::Strike {
			run: id.unwrap(),
			rows,
			struck: true,
		};
		edit(&mut root, strike).unwrap();
		for (first, struck) in [(21.5, true), (9.0, false)] {
			let values = [Some(first), None, Some(23.27), Some(24.0), Some(25.0)];
			let more = collection(id, 5, vec![sensor("USB_TMP", temperature(), &values)]);
			let (world, _) = edit(&mut root, more).unwrap();
			let c = &world.runs[1].columns[1];
			assert_eq!((c.values.as_slice(), c.is_struck(0)), (values.as_slice(), struck));
			assert!((1..5).all(|i| !c.is_struck(i)));
		}
	}

	fn offline(number: u32) -> VernierEdit {
		VernierEdit::AddOffline(Collection {
			base: spec("Time", "Time", "s", 1),
			sensors: vec![KnownSensor::of(number).unwrap().recorded()],
			..Collection::default()
		})
	}

	/// The collection has the rate and the duration that suit its offline sensors, unless the user chose others.
	#[test]
	fn an_offline_sensor_brings_its_timing() {
		let mut root = experiment();
		for (e, want) in [
			(offline(69), (0.05, 5.0)),
			(offline(24), (1.0, 180.0)),
			(offline(69), (1.0, 180.0)),
			(VernierEdit::RemoveOffline(1), (0.05, 5.0)),
			(VernierEdit::RemoveOffline(1), (0.05, 5.0)),
			(VernierEdit::RemoveOffline(0), NEW_TIMING),
		] {
			let (world, _) = edit(&mut root, e).unwrap();
			assert_eq!(world.interval.zip(world.duration), Some(want));
		}
		let own = vec![("dataCollection/usetyp".into(), "0".into())];
		edit(&mut root, VernierEdit::Data(own)).unwrap();
		let (world, _) = edit(&mut root, offline(24)).unwrap();
		assert_eq!(world.interval.zip(world.duration), Some(NEW_TIMING));
		assert!(root.to_xml().contains("tbri>0.2"));
	}

	/// A motion sensor brings Velocity and Acceleration beside its Position, in its unit. They are worked out from the
	/// readings, and go with a sensor that gave none.
	#[test]
	fn a_motion_sensor_brings_velocity_and_acceleration() {
		let mut root = experiment();
		for number in [69, 24, 69] {
			edit(&mut root, offline(number)).unwrap();
		}
		let own = ["Time", "Position", "Velocity", "Acceleration", "Pressure"];
		let second = ["Position 2", "Velocity 2", "Acceleration 2"];
		let typed = ["x", "y"];
		let world = data_world(&root);
		assert_eq!(names(&world.runs[0]), [&own[..], &second, &typed].concat());
		let xml = root.to_xml();
		assert_eq!(xml.matches("<vst:mtr ").count(), 3);
		assert_eq!(xml.matches("dataColumnFlags=\"18448\"").count(), 2);
		assert!(xml.contains("<vst:expr>derivative (Position 2, Time, 2, 0)<"));
		assert!(value(&root, "meter.velocity_2").is_some() && value(&root, "run1.acceleration").is_some());

		let set = VernierEdit::SetOffline {
			sensor: 0,
			unit: "ft".into(),
			reversed: false,
		};
		let (world, _) = edit(&mut root, set).unwrap();
		let units: Vec<&str> = world.runs[0].columns[1..8].iter().map(|c| c.unit.as_str()).collect();
		assert_eq!(units, ["ft", "ft/s", "ft/s²", "kPa", "m", "m/s", "m/s²"]);
		let (world, _) = edit(&mut root, VernierEdit::RemoveOffline(2)).unwrap();
		assert_eq!(names(&world.runs[0]), [&own[..], &typed].concat());

		// At 0.5 s each: 3t² has the slope 6t, and that has the slope 6.
		let values: Vec<_> = (0..12).map(|i| Some(0.75 * f64::from(i * i))).collect();
		let motion = Recorded {
			number: 69,
			..sensor("USB_MD", spec("Position", "Pos", "m", 3), &values)
		};
		let (world, _) = edit(&mut root, collection(None, 12, vec![motion])).unwrap();
		let run = &world.runs[1];
		assert_eq!(names(run), [&own[..], &typed].concat());
		let cell = |c: usize, r: usize| run.columns[c].values[r].unwrap();
		assert!((cell(2, 6) - 18.0).abs() < 1e-9 && (cell(3, 6) - 6.0).abs() < 1e-9);
		assert_eq!((&*run.columns[2].unit, &*run.columns[3].unit), ("m/s", "m/s²"));
		assert!(run.columns[2..4].iter().all(|c| c.values.iter().all(Option::is_some)));
	}

	/// A connected one brings them too, once: with its set-up or its first collection.
	#[test]
	fn a_connected_motion_sensor_brings_them_too() {
		let values: Vec<_> = (0..12).map(|i| Some(0.75 * f64::from(i * i))).collect();
		let motion = |values: &[Option<f64>]| Recorded {
			number: 69,
			..sensor("USB_MD", spec("Position", "Pos", "m", 3), values)
		};
		let all = ["Time", "Position", "Velocity", "Acceleration", "x", "y"];
		for set_up in [true, false] {
			let mut root = experiment();
			if set_up {
				let VernierEdit::Collect(c) = collection(None, 0, vec![motion(&[])]) else {
					unreachable!()
				};
				let (world, _) = edit(&mut root, VernierEdit::SetUp(c)).unwrap();
				assert_eq!(names(&world.runs[0]), all);
			}
			for _ in 0..2 {
				edit(&mut root, collection(None, 12, vec![motion(&values)])).unwrap();
			}
			let world = data_world(&root);
			for run in &world.runs {
				assert_eq!(names(run), all);
			}
			let last = world.runs.last().unwrap();
			assert!((last.columns[2].values[6].unwrap() - 18.0).abs() < 1e-9);
			assert_eq!((&*last.columns[2].unit, &*last.columns[3].unit), ("m/s", "m/s²"));
			let xml = root.to_xml();
			assert_eq!(xml.matches("<vst:mtr ").count(), 1);
		}
	}

	/// A graph of Velocity or Acceleration starts at ±5 or ±100 with TI's ticks, and keeps its axis once there are
	/// values.
	#[test]
	fn an_empty_graph_of_a_motion_column_has_its_range() {
		let mut root = experiment();
		let (world, _) = edit(&mut root, offline(69)).unwrap();
		let traces = |run: &Run, column: usize| VernierEdit::Traces {
			graph: 0,
			columns: vec![run.columns[column].id.unwrap()],
			label: String::new(),
		};
		let ticks = [vec![-4.0, -2.0, 0.0, 2.0, 4.0], vec![-100.0, -50.0, 0.0, 50.0, 100.0]];
		for ((column, end), ticks) in [(2, 5.0), (3, 100.0)].into_iter().zip(ticks) {
			let (_, page) = edit(&mut root, traces(&world.runs[0], column)).unwrap();
			let axis = &page.graphs[0].y_axis;
			assert_eq!(axis.range, Some((-end, end)));
			assert_eq!(axis.ticks, ticks);
		}
		let values: Vec<_> = (0..12).map(|i| Some(f64::from(i * i))).collect();
		let motion = Recorded {
			number: 69,
			..sensor("USB_MD", spec("Position", "Pos", "m", 3), &values)
		};
		let (_, page) = edit(&mut root, traces(&world.runs[0], 2)).unwrap();
		assert_eq!(page.graphs[0].y_axis.range, Some((-5.0, 5.0)));
		// The graph stays on Velocity and fits its values.
		let (world, page) = edit(&mut root, collection(None, 12, vec![motion])).unwrap();
		let velocity = &world.runs.last().unwrap().columns[2];
		assert_eq!(page.graphs[0].traces, [velocity.id.unwrap()]);
		let fastest = velocity.values.iter().flatten().fold(0.0, |a: f64, b| a.max(*b));
		let (low, high) = page.graphs[0].y_axis.range.unwrap();
		assert!(low == 0.0 && (fastest..2.0 * fastest).contains(&high), "{low} {high}");
	}

	/// The first graph of a sensor that is not connected has the range of the sensor.
	#[test]
	fn an_empty_graph_of_a_sensor_has_its_range() {
		for (number, range) in [(20, (0.0, 14.0)), (60, (0.0, 50.0)), (25, (-10.0, 10.0))] {
			let mut root = experiment();
			let (world, _) = edit(&mut root, offline(number)).unwrap();
			let columns = vec![world.sensors[0].column.unwrap()];
			let label = String::new();
			let (_, page) = edit(
				&mut root,
				VernierEdit::Traces {
					graph: 0,
					columns,
					label,
				},
			)
			.unwrap();
			assert_eq!(page.graphs[0].y_axis.range, Some(range), "{number}");
		}
	}

	/// What TI's software gave for these readings with 7 points.
	#[test]
	fn derivatives_are_tis() {
		let time = [
			0.0, 1.5, 3.5, 4.5, 5.5, 6.25, 7.0, 7.5, 8.5, 10.5, 12.0, 14.0, 14.5, 15.5,
		];
		#[rustfmt::skip]
		let position = [
			0.543, 1.167, -4.591, -1.21, 2.035, -0.48, 2.251, -3.428, -2.62, -3.891, 0.063, 4.238, 0.904, 2.742,
		];
		let mut root = experiment();
		let seven = vec![("slopeoffset".into(), "7".into())];
		edit(&mut root, VernierEdit::Data(seven)).unwrap();
		edit(&mut root, offline(69)).unwrap();
		let motion = Recorded {
			number: 69,
			..sensor("USB_MD", spec("Position", "Pos", "m", 3), &position.map(Some))
		};
		let collect = VernierEdit::Collect(Collection {
			base: spec("Time", "Time", "s", 1),
			at: time.map(Some).to_vec(),
			sensors: vec![motion],
			span: (0.0, 16.0),
			..Collection::default()
		});
		let (world, _) = edit(&mut root, collect).unwrap();
		let four = |c: usize| -> Vec<String> {
			let column = &world.runs[1].columns[c];
			column.values.iter().map(|v| format!("{:.4}", v.unwrap())).collect()
		};
		#[rustfmt::skip]
		let velocity = [
			"-0.3459", "-0.8181", "-0.3330", "1.5816", "0.7326", "-0.1087", "-1.7709", "-1.9418", "-0.1216", "0.7465",
			"1.4856", "0.7381", "-0.0224", "0.7141",
		];
		#[rustfmt::skip]
		let acceleration = [
			"-0.0848", "0.1773", "0.4716", "0.2822", "-0.6511", "-1.2189", "-0.8513", "0.6362", "0.6834", "0.4059",
			"0.0596", "-0.2839", "-0.0825", "0.3262",
		];
		assert_eq!(
			(four(2), four(3)),
			(
				velocity.map(str::to_owned).to_vec(),
				acceleration.map(str::to_owned).to_vec()
			)
		);
		// Another number of points works them out again.
		let three = vec![("slopeoffset".into(), "3".into())];
		let (world, _) = edit(&mut root, VernierEdit::Data(three)).unwrap();
		let first = world.runs[1].columns[2].values[0].unwrap();
		assert!((first - (1.167 - 0.543) / 1.5).abs() < 1e-9);
	}

	/// What TI's software gave for this run, whose third and fourth rows are struck.
	#[test]
	fn derivatives_leave_struck_rows_out() {
		let position = [
			1.242815, 1.26739, 1.285374, 1.296339, 1.3, 1.296273, 1.28526, 1.267214, 1.242596, 1.211998, 1.176179,
		];
		let mut root = experiment();
		edit(&mut root, offline(69)).unwrap();
		let motion = Recorded {
			number: 69,
			..sensor("USB_MD", spec("Position", "Pos", "m", 3), &position.map(Some))
		};
		let collect = VernierEdit::Collect(Collection {
			base: spec("Time", "Time", "s", 1),
			at: (0..11).map(|i| Some(f64::from(i) / 20.0)).collect(),
			sensors: vec![motion],
			span: (0.0, 0.5),
			..Collection::default()
		});
		let (world, _) = edit(&mut root, collect).unwrap();
		let four = |world: &DataWorld, c: usize| -> Vec<String> {
			let show = |v: &Option<f64>| v.map_or(String::new(), |v| format!("{v:.4}"));
			world.runs[1].columns[c].values.iter().map(show).collect()
		};
		let whole = (four(&world, 2), four(&world, 3));
		let strike = |struck| VernierEdit::Strike {
			run: world.runs[1].id.unwrap(),
			rows: vec![2, 3],
			struck,
		};
		let (now, _) = edit(&mut root, strike(true)).unwrap();
		#[rustfmt::skip]
		let velocity = [
			"0.4230", "0.2619", "", "", "0.1434", "-0.0985", "-0.2894", "-0.4249", "-0.5499", "-0.6451", "-0.6990",
		];
		#[rustfmt::skip]
		let acceleration = [
			"-2.6136", "-1.6270", "", "", "-1.9927", "-3.6487", "-3.3317", "-2.6478", "-2.1506", "-1.6029", "-1.2155",
		];
		assert_eq!(
			(four(&now, 2), four(&now, 3)),
			(
				velocity.map(str::to_owned).to_vec(),
				acceleration.map(str::to_owned).to_vec()
			)
		);
		let (back, _) = edit(&mut root, strike(false)).unwrap();
		assert_eq!((four(&back, 2), four(&back, 3)), whole);
	}

	/// An offline sensor waits with a column and a meter of its own, as TI stores it. The connected one of its kind
	/// takes its place, and others stay.
	#[test]
	fn an_offline_sensor_waits_for_its_kind() {
		let mut root = experiment();
		for number in [60, 24, 60] {
			edit(&mut root, offline(number)).unwrap();
		}
		let xml = root.to_xml();
		let sensor_of = |c: &DataColumn| format!("<vst:col>{}</vst:col>", c.id.unwrap());
		for c in &data_world(&root).runs[0].columns[1..4] {
			assert!(xml.contains(&sensor_of(c)) && xml.contains(&format!("cstm=\"{}\"", c.id.unwrap())));
		}
		assert_eq!(xml.matches("<vst:dchn>-1</vst:dchn><vst:dtyp>0<").count(), 3);
		assert!(!xml.contains("devc"));
		let set = |sensor, unit: &str| VernierEdit::SetOffline {
			sensor,
			unit: unit.into(),
			reversed: true,
		};
		let (world, _) = edit(&mut root, set(1, "atm")).unwrap();
		// Its kind, whether it waits, its column and the unit of both.
		let list = |w: &DataWorld| -> Vec<(u32, bool, String, String)> {
			let one = |s: &super::super::Sensor| {
				let c = w.column(s.column.unwrap()).unwrap().1;
				assert_eq!(c.unit, s.unit);
				(s.number, s.offline, c.name.clone(), s.unit.clone())
			};
			w.sensors.iter().map(one).collect()
		};
		let wait = |number, column: &str, unit: &str| (number, true, column.to_owned(), unit.to_owned());
		let [pressure, second] = [wait(24, "Pressure", "atm"), wait(60, "Temperature 2", "°C")];
		let first = wait(60, "Temperature", "°C");
		assert_eq!(list(&world), [first, pressure.clone(), second.clone()]);
		assert!(world.sensors[1].reversed && !world.sensors[0].reversed);
		assert_eq!(world.sensors[1].sensor, "Gas Pressure");
		let columns = ["Time", "Temperature", "Pressure", "Temperature 2", "x", "y"];
		assert_eq!(names(&world.runs[0]), columns);

		let connected = sensor("USB_TMP", spec("Temperature", "Temp", "°F", 1), &[]);
		let (world, _) = edit(&mut root, collection(None, 0, vec![connected])).unwrap();
		let first = (60, false, "Temperature".to_owned(), "°F".to_owned());
		assert_eq!(list(&world), [first.clone(), pressure, second.clone()]);
		assert_eq!(names(&world.runs[1]), columns);

		// One that is connected is no offline sensor, and stands for no other one.
		assert_eq!(world.waiting(vec![60]), [1, 2]);
		for (sensor, fails) in [(0, true), (3, true), (1, false)] {
			assert_eq!(edit(&mut root, set(sensor, "K")).is_err(), fails);
			assert_eq!(edit(&mut root, VernierEdit::RemoveOffline(sensor)).is_err(), fails);
		}
		let world = data_world(&root);
		assert_eq!(list(&world), [first, second]);
		// Its column went with it, everywhere.
		for run in &world.runs {
			assert_eq!(names(run), ["Time", "Temperature", "Temperature 2", "x", "y"]);
		}
		let xml = root.to_xml();
		assert!(!xml.to_lowercase().contains("pressure"));
		assert_eq!(xml.matches("<vst:mtr ").count(), 2);
		assert_eq!(xml.matches("<vst:tableinfo>").count(), 10);
		let (controller, ns) = controller_mut(&mut root).unwrap();
		let snsw = child_mut(controller, &ns, "snsw").unwrap();
		assert_eq!(ns.children(snsw, "devc").count(), 1);
	}

	/// A typed column keeps its name and its cells; a second sensor of the same sort gets a number and a graph.
	#[test]
	fn names_in_use_get_a_number() {
		let mut root = experiment();
		let typed = VernierEdit::AddColumn {
			spec: spec("Temperature", "T", "", 2),
			values: vec![Some(7.0)],
		};
		let run = edit(&mut root, typed).unwrap().0.runs[0].id;
		let temperature = |v: f64| sensor("USB_TMP", spec("Temperature", "Temp", "°C", 1), &[Some(v)]);
		let both = || vec![temperature(20.0), temperature(30.0)];
		for _ in 0..2 {
			let (world, page) = edit(&mut root, collection(run, 1, both())).unwrap();
			let r = &world.runs[0];
			assert_eq!(world.runs.len(), 1);
			assert_eq!(
				names(r),
				["Time", "Temperature 2", "Temperature 3", "x", "y", "Temperature"]
			);
			let cell = |i: usize| r.columns[i].values.first().copied().flatten();
			assert_eq!((cell(1), cell(2), cell(5)), (Some(20.0), Some(30.0), Some(7.0)));
			assert_eq!(world.sensors.len(), 2);
			let traces: Vec<_> = page.graphs.iter().map(|g| g.traces.clone()).collect();
			assert_eq!(traces, [vec![r.columns[1].id.unwrap()], vec![r.columns[2].id.unwrap()]]);
		}
	}

	/// The events column takes the name before any sensor is there, a collection fills it, and Time Based names it back.
	#[test]
	fn a_mode_names_the_column_of_its_runs() {
		let mut root = experiment();
		let mode = |mode: u32, name: &str, unit: &str| VernierEdit::SetMode {
			mode,
			base: spec(name, name, unit, 0),
			average: true,
		};
		let text = |root: &Element, field: &str| {
			let c = root.elements().find(|e| e.name == "controller").unwrap();
			let c = c.elements().find(|c| Ns::of(c, "urn:vstController").is_some()).unwrap();
			let ns = Ns::of(c, "urn:vstController").unwrap();
			ns.child(c, "dataCollection").and_then(|d| ns.text(d, field)).unwrap()
		};
		// Time Based needs no column yet.
		let (world, _) = edit(&mut root, mode(1, "Time", "s")).unwrap();
		assert_eq!(names(&world.runs[0]), ["x", "y"]);
		let before = root.clone();
		assert!(edit(&mut root, mode(2, "X", "")).is_err() && edit(&mut root, mode(4, "Gate", "")).is_err());
		root = before;

		let (world, _) = edit(&mut root, mode(2, "Volume", "mL")).unwrap();
		assert_eq!((world.mode, world.average), (Some(2), true));
		let run = &world.runs[0];
		assert_eq!(names(run), ["Volume", "x", "y"]);
		assert!(run.columns[0].base && !run.columns[0].manual);
		assert_eq!(run.columns[0].unit, "mL");
		let id = run.columns[0].id.unwrap().to_string();
		assert_eq!(
			(text(&root, "ewe"), text(&root, "ewea"), text(&root, "sea")),
			(id, "1".into(), "0".into())
		);

		let VernierEdit::Collect(mut c) = collection(
			run.id,
			2,
			vec![sensor("USB_TMP", spec("T", "T", "°C", 1), &[Some(3.0)])],
		) else {
			unreachable!()
		};
		c.base = spec("Volume", "Volume", "mL", 1);
		c.at = vec![Some(5.0), Some(-2.5)];
		let (world, page) = edit(&mut root, VernierEdit::Collect(c)).unwrap();
		let run = &world.runs[0];
		assert_eq!(names(run), ["Volume", "T", "x", "y"]);
		assert_eq!(run.columns[0].values, [Some(5.0), Some(-2.5)]);
		assert_eq!(page.x_axis.unwrap().label, "Volume (mL)");
		assert_eq!(text(&root, "time"), text(&experiment(), "time"));

		let (world, page) = edit(&mut root, mode(3, "Trial", "")).unwrap();
		assert_eq!(
			(names(&world.runs[0]), world.mode),
			(vec!["Trial", "T", "x", "y"], Some(3))
		);
		assert_eq!(page.x_axis.unwrap().label, "Trial");
		assert!(value(&root, "run1.trial").is_some() && value(&root, "run1.volume").is_none());
		edit(&mut root, mode(1, "Time", "s")).unwrap();
		assert_eq!(text(&root, "time"), text(&root, "se"));
	}

	#[test]
	fn settings_stay_with_their_sensor() {
		assert_eq!(same_sensor(&["a", "b"], &["b", "a"], 0), Some(1));
		assert_eq!(same_sensor(&["a", "a"], &["a", "a"], 1), Some(1));
		// One of two is gone: nobody knows which.
		assert_eq!(same_sensor(&["a"], &["a", "a"], 1), None);
		assert_eq!(same_sensor(&["b", "a", "a"], &["a"], 0), None);
		assert_eq!(same_sensor(&["b"], &["a"], 0), None);
	}

	/// Setting up sensors leaves readings alone. A trigger stays with its sensor over the next collections and goes off
	/// without it; a saved calibration is read back.
	#[test]
	fn a_trigger_follows_its_sensor() {
		let mut root = experiment();
		let temperature = |values: &[Option<f64>]| sensor("USB_TMP", spec("Temperature", "Temp", "°C", 1), values);
		let pressure = |values: &[Option<f64>]| Recorded {
			number: 24,
			k: [1.5, 50.0, 0.0],
			saved: true,
			..sensor("UNKNOWN", spec("Pressure", "P", "kPa", 1), values)
		};
		let run = data_world(&root).runs[0].id;
		edit(&mut root, collection(run, 1, vec![temperature(&[Some(20.0)])])).unwrap();
		let trigger = |sensor: usize| Trigger {
			sensor: Some(sensor),
			rising: false,
			threshold: 101.25,
			prestore: 25.0,
			enabled: true,
		};
		assert!(edit(&mut root.clone(), VernierEdit::SetTrigger(trigger(1))).is_err());
		let VernierEdit::Collect(both) = collection(None, 0, vec![temperature(&[]), pressure(&[])]) else {
			unreachable!()
		};
		let (world, _) = edit(&mut root, VernierEdit::SetUp(both)).unwrap();
		assert_eq!(world.runs.len(), 1);
		assert_eq!(names(&world.runs[0]), ["Time", "Temperature", "Pressure", "x", "y"]);
		assert_eq!(world.runs[0].columns[1].values, [Some(20.0)]);
		let s = &world.sensors[1];
		assert_eq!(
			(s.number, s.k, s.saved, world.sensors[0].saved),
			(24, [1.5, 50.0, 0.0], true, false)
		);

		let (world, _) = edit(&mut root, VernierEdit::SetTrigger(trigger(1))).unwrap();
		assert_eq!(world.trigger, Some(trigger(1)));
		// The other way round.
		let swapped = collection(None, 1, vec![pressure(&[Some(1.0)]), temperature(&[Some(1.0)])]);
		let (world, _) = edit(&mut root, swapped).unwrap();
		assert_eq!((world.trigger, world.runs.len()), (Some(trigger(0)), 2));
		let (world, _) = edit(&mut root, collection(None, 1, vec![temperature(&[Some(1.0)])])).unwrap();
		let off = Trigger {
			sensor: None,
			enabled: false,
			..trigger(0)
		};
		assert_eq!(world.trigger, Some(off));
	}

	/// Collecting with one of two sensors, or setting it up, leaves the saved calibration of the other in the document.
	#[test]
	fn a_saved_calibration_outlives_its_sensor() {
		let mut root = experiment();
		let temperature = |saved: bool| Recorded {
			saved,
			..sensor("USB_TMP", spec("Temperature", "Temp", "°C", 1), &[Some(1.0)])
		};
		let pressure = |k: f64, saved: bool| Recorded {
			number: 24,
			k: [k, 50.0, 0.0],
			saved,
			..sensor("UNKNOWN", spec("Pressure", "P", "kPa", 1), &[Some(1.0)])
		};
		let kept = |w: &DataWorld| -> Vec<(String, f64, bool)> {
			w.sensors.iter().map(|s| (s.name.clone(), s.k[0], s.saved)).collect()
		};
		let own = temperature(false).k[0];
		let (t, p) = ("Temperature".to_owned(), "Pressure".to_owned());
		edit(
			&mut root,
			collection(None, 1, vec![temperature(false), pressure(1.5, true)]),
		)
		.unwrap();
		for _ in 0..2 {
			let (world, _) = edit(&mut root, collection(None, 1, vec![temperature(false)])).unwrap();
			assert_eq!(kept(&world), [(t.clone(), own, false), (p.clone(), 1.5, true)]);
		}
		let VernierEdit::Collect(alone) = collection(None, 0, vec![temperature(false)]) else {
			unreachable!()
		};
		let (world, _) = edit(&mut root, VernierEdit::SetUp(alone)).unwrap();
		assert_eq!(kept(&world), [(t.clone(), own, false), (p.clone(), 1.5, true)]);
		// Connected again, it has the calibration of now. One that was not saved goes with its sensor.
		let (world, _) = edit(&mut root, collection(None, 1, vec![pressure(2.5, false)])).unwrap();
		assert_eq!(kept(&world), [(p, 2.5, false)]);
		let (world, _) = edit(&mut root, collection(None, 1, vec![temperature(true)])).unwrap();
		assert_eq!(kept(&world), [(t.clone(), own, true)]);
		// Another type of sensor with the same name.
		let other = Recorded {
			number: 99,
			k: [7.0, 1.0, 0.0],
			..temperature(false)
		};
		let (world, _) = edit(&mut root, collection(None, 1, vec![other])).unwrap();
		assert_eq!(kept(&world), [(t.clone(), 7.0, false), (t, own, true)]);
	}

	#[test]
	fn a_collection_needs_a_sensor_and_room() {
		let mut root = experiment();
		let before = root.clone();
		let one = || {
			vec![sensor(
				"USB_TMP",
				spec("Temperature", "Temp", "°C", 1),
				&[Some(1.0), Some(2.0)],
			)]
		};
		for bad in [
			collection(None, 1, Vec::new()),
			collection(None, 1, one()),
			collection(None, MAX_DATA_ROWS + 1, one()),
		] {
			assert!(edit(&mut root, bad).is_err());
			assert_eq!(root, before);
		}
	}
}
