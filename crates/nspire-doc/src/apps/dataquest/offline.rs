//! Sensors that are set up before they are connected: `vst:snsr` without a column.

use super::collect::{Recorded, forget_sensors, unit_code};
use super::columns::{remove_column, set_columns};
use super::edit::{child_mut, controller_mut, set_text};
use super::{ColumnSpec, DataWorld, NEW_TIMING, data_world};
use crate::xml::{Element, Node, Ns};
use crate::{Error, invalid};

/// A sensor that can be set up without having it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnownSensor {
	/// TI's name of it in a document.
	id: &'static str,
	/// Vernier's number of the sensor type.
	pub number: u8,
	/// What the user calls it.
	pub name: &'static str,
	/// What it measures, then the same for the heading of a table.
	quantity: (&'static str, &'static str),
	/// Its usual calibration, for the first unit.
	k: [f64; 3],
	/// What its graph shows before there are readings, in the first unit **[TI]**.
	range: (f64, f64),
	/// The seconds between two readings and of a collection that suit it **[TI]**.
	timing: (f64, f64),
	/// Its units. A connected sensor may have fewer.
	pub units: &'static [&'static str],
}

const TEMPERATURE: &[&str] = &["°C", "°F", "K"];
const FORCE: &[&str] = &["N", "lb", "kg"];
const PRESSURE: &[&str] = &["kPa", "mmHg", "atm"];

const fn known(
	(id, number): (&'static str, u8),
	name: &'static str,
	quantity: (&'static str, &'static str),
	(k0, k1): (f64, f64),
	range: (f64, f64),
	timing: (f64, f64),
	units: &'static [&'static str],
) -> KnownSensor {
	KnownSensor {
		id,
		number,
		name,
		quantity,
		k: [k0, k1, 0.0],
		range,
		timing,
		units,
	}
}

/// The sensors of Add Offline Sensor, by name.
#[rustfmt::skip]
pub const KNOWN_SENSORS: &[KnownSensor] = &[
	known(("ACC", 27), "Accelerometer (25 g)", ("Acceleration", "Acc"), (-287.8, 127.9), (-250.0, 250.0), (0.02, 2.0), &["m/s²", "g"]),
	known(("LGA", 28), "Accelerometer (low g)", ("Acceleration", "Acc"), (-51.751, 22.924), (-50.0, 50.0), (0.02, 2.0), &["m/s²", "g"]),
	known(("BAR", 46), "Barometer", ("Pressure", "Pres"), (81.952, 7.8), (80.0, 110.0), (10.0, 3600.0), PRESSURE),
	known(("COL", 54), "Colorimeter", ("Transmittance", "%T"), (0.0, 28.571), (0.0, 100.0), (3.0, 300.0), &["%T"]),
	known(("CON", 21), "Conductivity (200 µS/cm)", ("Conductivity", "Cond"), (0.02, 65.7), (0.0, 200.0), (1.0, 180.0), &["µS/cm"]),
	known(("CON2K", 22), "Conductivity (2000 µS/cm)", ("Conductivity", "Cond"), (0.02, 847.2), (0.0, 2000.0), (1.0, 180.0), &["µS/cm"]),
	known(("CON20K", 23), "Conductivity (20000 µS/cm)", ("Conductivity", "Cond"), (0.02, 7819.0), (0.0, 2000.0), (1.0, 180.0), &["µS/cm"]),
	known(("DCP", 9), "Current", ("Current", "I"), (0.625, -0.25), (-0.6, 0.6), (0.1, 18.0), &["A"]),
	known(("DVP", 8), "Differential Voltage", ("Potential", "Pot"), (6.25, -2.5), (-6.0, 6.0), (0.1, 18.0), &["V"]),
	known(("DO", 37), "Dissolved Oxygen", ("Dissolved Oxygen", "DO"), (-0.327, 3.27), (0.0, 12.0), (1.0, 180.0), &["mg/L"]),
	known(("EKG", 15), "EKG", ("Potential", "Pot"), (0.0, 1.0), (0.0, 5.0), (0.01, 3.0), &["mV"]),
	known(("DFS10", 25), "Force (10 N)", ("Force", "Force"), (12.25, -4.9), (-10.0, 10.0), (0.02, 10.0), FORCE),
	known(("DFS50", 26), "Force (50 N)", ("Force", "Force"), (61.25, -24.5), (-50.0, 50.0), (0.02, 10.0), FORCE),
	known(("FP850", 50), "Force Plate (850 N)", ("Force", "Force"), (-250.0, 250.0), (-200.0, 800.0), (0.02, 10.0), FORCE),
	known(("FP3500", 51), "Force Plate (3500 N)", ("Force", "Force"), (-1000.0, 1000.0), (-1000.0, 4000.0), (0.02, 10.0), FORCE),
	known(("GPS", 24), "Gas Pressure", ("Pressure", "Pres"), (0.003, 46.48), (0.0, 220.0), (1.0, 180.0), PRESSURE),
	known(("USB_MD", 69), "Go!Motion", ("Position", "Pos"), (0.0, 1.0), (0.0, 2.0), (0.05, 5.0), &["m", "ft"]),
	known(("USB_TMP", 60), "Go!Temp", ("Temperature", "Temp"), (-256.0, 102.4), (0.0, 50.0), (0.5, 180.0), TEMPERATURE),
	known(("HD", 67), "Hand Dynamometer", ("Force", "Force"), (-19.2958, 175.416), (0.0, 400.0), (0.1, 60.0), FORCE),
	known(("HRM", 13), "Heart Rate Monitor", ("Signal", "Signal"), (0.0, 1.0), (0.0, 5.0), (0.05, 120.0), &["V"]),
	known(("LS600", 34), "Light (600 lux)", ("Illumination", "Illum"), (0.0, 154.0), (0.0, 600.0), (0.05, 10.0), &["lux"]),
	known(("LS6000", 35), "Light (6000 lux)", ("Illumination", "Illum"), (0.0, 1692.0), (0.0, 6000.0), (0.05, 10.0), &["lux"]),
	known(("LS150K", 36), "Light (150000 lux)", ("Illumination", "Illum"), (0.0, 38424.0), (0.0, 150000.0), (0.05, 10.0), &["lux"]),
	known(("MGHI", 44), "Magnetic Field (0.3 mT)", ("Magnetic Field", "B"), (-3.2, 1.6), (-3.2, 3.2), (0.05, 10.0), &["mT", "G"]),
	known(("MGLOW", 45), "Magnetic Field (6.4 mT)", ("Magnetic Field", "B"), (-80.63, 32.25), (-80.0, 80.0), (0.05, 10.0), &["mT", "G"]),
	known(("PH", 20), "pH", ("pH", "pH"), (13.72, -3.838), (0.0, 14.0), (2.0, 120.0), &["pH"]),
	known(("RH", 47), "Relative Humidity", ("Relative Humidity", "RH"), (-25.81, 30.43), (0.0, 100.0), (60.0, 86499.0), &["%"]),
	known(("SAL", 61), "Salinity", ("Salinity", "Sal"), (0.0, 16.325), (0.0, 50.0), (1.0, 60.0), &["ppt"]),
	known(("SLM", 74), "Sound Level", ("Sound Level", "Level"), (0.0, 100.0), (40.0, 110.0), (1.0, 180.0), &["dB"]),
	known(("TCA2", 59), "Thermocouple", ("Temperature", "Temp"), (-183.949, 319.098), (-200.0, 1400.0), (0.5, 180.0), TEMPERATURE),
	known(("TRB", 43), "Turbidity", ("Turbidity", "Turb"), (-80.0, 150.0), (0.0, 50.0), (1.0, 180.0), &["NTU"]),
	known(("VP", 2), "Voltage (±10 V)", ("Potential", "Pot"), (0.0, 1.0), (-10.0, 10.0), (0.1, 15.0), &["V"]),
	known(("VP30", 11), "Voltage (±30 V)", ("Potential", "Pot"), (0.0, 3.0), (-30.0, 30.0), (0.1, 15.0), &["V"]),
];

impl KnownSensor {
	/// The one with this number.
	pub fn of(number: u32) -> Option<&'static Self> {
		KNOWN_SENSORS.iter().find(|s| u32::from(s.number) == number)
	}

	/// What the document gets for it, in its first unit.
	pub fn recorded(&self) -> Recorded {
		Recorded {
			id: self.id.into(),
			number: self.number,
			sensor: self.name.into(),
			spec: ColumnSpec {
				name: self.quantity.0.into(),
				short: self.quantity.1.into(),
				unit: self.units[0].into(),
				..ColumnSpec::default()
			},
			k: self.k,
			range: self.range,
			..Recorded::default()
		}
	}
}

/// The list of the sensors, with the place in it of the offline sensor number `at`.
fn find(root: &mut Element, at: usize) -> Result<(&mut Element, usize, Ns), Error> {
	let world = data_world(root);
	let is_offline = world.sensors.get(at).is_some_and(|s| s.offline);
	let (controller, ns) = controller_mut(root)?;
	let list = child_mut(controller, &ns, "snsw")?;
	let is_sensor = |e: &Node| e.as_element().is_some_and(|e| ns.is(e, "snsr"));
	let mut places = list.children.iter().enumerate().filter(|(_, e)| is_sensor(e));
	let place = places.nth(at).map(|p| p.0).filter(|_| is_offline);
	let place = place.ok_or_else(|| invalid(format!("no offline sensor {}", at + 1)))?;
	Ok((list, place, ns))
}

/// The settings of the offline sensor number `at`.
pub(super) fn set(root: &mut Element, at: usize, unit: &str, reversed: bool) -> Result<(), Error> {
	let (list, place, ns) = find(root, at)?;
	let Some(s) = list.children[place].as_element_mut() else {
		return Err(invalid("no sensor"));
	};
	set_text(s, &ns, "sensordispunit", unit)?;
	set_text(s, &ns, "unit", &unit_code(unit).to_string())?;
	set_text(s, &ns, "reversed", if reversed { "1" } else { "0" })?;
	let world = data_world(root);
	let column = world.sensors[at].column.and_then(|c| Some((c, world.column(c)?.1)));
	let Some((id, column)) = column else { return Ok(()) };
	let spec = ColumnSpec {
		unit: unit.to_owned(),
		..column.spec()
	};
	set_columns(root, &[id], &spec)
}

impl DataWorld {
	/// The seconds between two readings and of a collection that suit the sensors, the longest of each. Without an
	/// offline sensor those of a new experiment **[TI]**, for which a connected one brings its own.
	pub fn recommended_timing(&self) -> (f64, f64) {
		if !self.sensors.iter().any(|s| s.offline) {
			return NEW_TIMING;
		}
		let timings = self
			.sensors
			.iter()
			.filter_map(|s| Some(KnownSensor::of(s.number)?.timing));
		timings
			.reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
			.unwrap_or(NEW_TIMING)
	}
}

/// Gives the collection the timing that suits the sensors, as TI does when an offline one comes or goes. Not with Use
/// Recommended Sensor Settings off.
pub(super) fn recommend(root: &mut Element) -> Result<(), Error> {
	let world = data_world(root);
	if !world.recommended {
		return Ok(());
	}
	let (interval, duration) = world.recommended_timing();
	let (controller, ns) = controller_mut(root)?;
	for (path, text) in timing_texts(interval, duration) {
		set_text(controller, &ns, &path, &text)?;
	}
	Ok(())
}

/// The texts that set the interval and the duration of a collection. TI shows the rate of `tbri` **[TI]**.
pub fn timing_texts(interval: f64, duration: f64) -> Vec<(String, String)> {
	[("tbi", interval), ("tbri", interval), ("tbd", duration)]
		.map(|(name, n)| (format!("dataCollection/{name}"), format!("{n:.16}")))
		.to_vec()
}

/// Takes the offline sensor number `at` out, and its column **[TI]**.
pub(super) fn remove(root: &mut Element, at: usize) -> Result<(), Error> {
	let column = data_world(root).sensors.get(at).and_then(|s| s.column);
	let (list, place, _) = find(root, at)?;
	list.children.remove(place);
	forget_sensors(root)?;
	column.map_or(Ok(()), |c| remove_column(root, c))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_known_sensor_is_there_once() {
		for (i, s) in KNOWN_SENSORS.iter().enumerate() {
			let same = |o: &&KnownSensor| o.number == s.number || o.name == s.name || o.id == s.id;
			assert_eq!(KNOWN_SENSORS.iter().filter(same).count(), 1, "{}", s.name);
			assert!(!s.units.is_empty() && KnownSensor::of(s.number.into()) == Some(&KNOWN_SENSORS[i]));
		}
	}
}
