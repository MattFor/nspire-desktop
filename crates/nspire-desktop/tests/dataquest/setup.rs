//! GUI cases for Triggering, Calibrate and Configure Sensor, with simulated sensors.

use gtk::gio;
use gtk::prelude::*;
use nspire_desktop::ui::dataquest::{DataQuestView, simulate_sensors, tools_menu};
use nspire_doc::Document;

use super::sensors::{values, with_sensors};
use super::{Ctx, Test, check, field, set_fields, world};
use crate::common::texts;

pub const TESTS: &[(&str, Test)] = &[
	("sensor_trigger", sensor_trigger),
	("sensor_calibrate", sensor_calibrate),
	("sensor_offline", sensor_offline),
];

/// The first command of the menu that starts with `prefix`: one for a sensor holds its number.
fn command(menu: &gio::MenuModel, prefix: &str) -> Option<String> {
	(0..menu.n_items()).find_map(|i| {
		let target = menu.item_attribute_value(i, "target", None);
		let own = target.and_then(|t| t.str().map(str::to_owned));
		own.filter(|c| c.starts_with(prefix)).or_else(|| {
			let links = [gio::MENU_LINK_SECTION, gio::MENU_LINK_SUBMENU];
			links.iter().find_map(|l| command(&menu.item_link(i, l)?, prefix))
		})
	})
}

fn for_sensor(v: &DataQuestView, prefix: &str) -> Result<String, String> {
	let found = command(tools_menu(Some(v)).upcast_ref(), prefix);
	found.ok_or_else(|| format!("no {prefix} in the menu"))
}

/// The meter whose tooltip starts with `tip`.
fn meter_button(w: &gtk::Widget, tip: &str) -> Option<gtk::Button> {
	let own = w.downcast_ref::<gtk::Button>();
	if let Some(b) = own.filter(|b| b.tooltip_text().is_some_and(|t| t.starts_with(tip))) {
		return Some(b.clone());
	}
	let mut child = w.first_child();
	while let Some(c) = child {
		if let Some(found) = meter_button(&c, tip) {
			return Some(found);
		}
		child = c.next_sibling();
	}
	None
}

/// Add Offline Sensor gives the page a meter without a reading. A click on it sets the unit and Reverse, and the
/// sensor of its kind takes both when it is connected. Remove takes an offline sensor out, and Undo brings it back.
fn sensor_offline(c: &Ctx) -> Result<(), String> {
	const ADD: &str = "Select Sensor";
	with_sensors(c, "zzsensor-offline.tns", "motion", |t, v| {
		let run = |command: &str| c.w.activate_with("dataquest-menu", command);
		let sensors = || world(&t.doc.borrow()).sensors;
		let meter = || texts(v.stack.upcast_ref()).join("\n");
		simulate_sensors("")?;
		c.wait("no sensor", || !v.start.is_sensitive())?;
		run("offline-add");
		// Add takes the sensor and asks for the next one. None is no sensor.
		let (d, _) = c.h.dialog(ADD, 20)?;
		let list = field(d.upcast_ref(), "Select Sensor 1").and_downcast::<gtk::DropDown>();
		let list = list.ok_or("no list")?;
		let names = list.model().and_downcast::<gtk::StringList>().ok_or("no names")?;
		let at = (0..names.n_items()).find(|&i| names.string(i).is_some_and(|n| n == "Gas Pressure"));
		list.set_selected(at.ok_or("no Gas Pressure")?);
		c.h.shot("sensor-offline-add.png")?;
		drop((d, list));
		c.h.answer(ADD, "Add")?;
		c.wait("the first one", || sensors().len() == 1)?;
		set_fields(c, ADD, &[("Select Sensor 2", "Go!Temp")])?;
		c.wait("the second one", || sensors().len() == 2)?;
		run("offline-add");
		set_fields(c, ADD, &[("Select Sensor 3", "None")])?;
		check(sensors().len() == 2, || "None is a sensor".into())?;
		c.wait("the meters", || {
			meter().contains("kPa\nPressure") && meter().contains("°C\nTemperature")
		})
		.map_err(|e| format!("{e}: {}", meter()))?;
		check(!v.start.is_sensitive(), || "a collection without a sensor".into())?;
		let side = || texts(v.root.upcast_ref()).join("\n");
		c.wait("the timing of a pressure sensor", || {
			side().contains("\n1 samples/s") && side().contains("\n180 s")
		})
		.map_err(|e| format!("{e}: {}", side()))?;

		let pressure = meter_button(v.stack.upcast_ref(), "Offline:Gas Pressure");
		pressure.ok_or("no meter to click")?.emit_clicked();
		c.h.dialog("Set Up Sensors", 20)?;
		c.h.shot("sensor-offline-settings.png")?;
		set_fields(c, "Set Up Sensors", &[("Measurement Units:", "atm"), ("Reverse", "")])?;
		c.wait("the settings", || sensors()[0].reversed && sensors()[0].unit == "atm")?;
		c.wait("the unit on the meter", || meter().contains("atm\nPressure"))?;
		c.h.shot("sensor-offline-meters.png")?;

		run("offline:1");
		let text = c.h.answer(ADD, "Remove")?;
		check(text.contains("Offline:Go!Temp"), || text.clone())?;
		c.wait("one left", || sensors().len() == 1)?;
		c.w.activate("undo");
		c.wait("both again", || sensors().len() == 2)?;

		simulate_sensors("pressure")?;
		c.wait("the sensor in atm", || {
			let m = meter();
			// 95 to 200 kPa, turned over.
			m.contains("\nSimulated Gas Pressure") && m.lines().any(|l| l.starts_with('-') && l.ends_with(" atm"))
		})
		.map_err(|e| format!("{e}: {}", meter()))?;
		check(
			!meter().contains("atm\nPressure") && meter().contains("°C\nTemperature"),
			meter,
		)?;
		check(for_sensor(v, "offline:")? == "offline:1", || {
			"the one that is connected".into()
		})?;
		run("keep");
		c.wait("a reading", || sensors()[0].column.is_some())?;
		let all = sensors();
		check(all.len() == 2 && all[0].reversed && all[1].sensor == "Go!Temp", || {
			format!("{all:?}")
		})
	})
}

/// A collection waits for the trigger, keeps the prestore before it and calls its time 0. Disabled turns it off for the
/// next one, and New Experiment forgets it.
fn sensor_trigger(c: &Ctx) -> Result<(), String> {
	const NAME: &str = "Simulated Position";
	with_sensors(c, "zzsensor-trigger.tns", "motion", |t, v| {
		let run = |command: &str| c.w.activate_with("dataquest-menu", command);
		let now = || world(&t.doc.borrow());
		check(v.allows("trigger-setup") && !v.allows("trigger-on"), || {
			"Enabled without a trigger".into()
		})?;
		run("collection-setup");
		set_fields(
			c,
			"Collection Setup",
			&[("Interval (seconds/sample):", "0.05"), ("Duration (seconds):", "1")],
		)?;
		run("trigger-setup");
		const THRESHOLD: &str = "Enter the trigger threshold in units of the selected sensor.";
		const PRESTORE: &str = "Enter the percentage of points to keep prior to the trigger event.";
		for (threshold, prestore, fault) in [("a", "50", "non-numeric"), ("1", "101", "between 0 and 100")] {
			set_fields(c, "Configure Trigger", &[(THRESHOLD, threshold), (PRESTORE, prestore)])?;
			let text = c.h.answer("Warning", "OK")?;
			check(text.contains(fault), || text.clone())?;
		}
		c.h.shot("trigger-setup.png")?;
		set_fields(c, "Configure Trigger", &[(THRESHOLD, "1"), (PRESTORE, "50")])?;
		c.wait("the trigger", || now().trigger.is_some_and(|t| t.enabled && t.rising))?;
		let side = texts(v.root.upcast_ref()).join("\n");
		check(
			side.contains("Increasing through threshold") && side.contains("Threshold: 1 m\nPrestore: 50 %"),
			|| side.clone(),
		)?;

		v.start.emit_clicked();
		c.wait("collecting", || v.is_collecting())?;
		c.h.shot("trigger-waiting.png")?;
		c.wait("the end", || !v.is_collecting())?;
		let held = now().runs.swap_remove(0);
		let (at, read) = (values(&held, "Time"), values(&held, NAME));
		check(
			at.len() == 21 && (at[0], at[10], at[20]) == (Some(-0.5), Some(0.0), Some(0.5)),
			|| format!("{at:?}"),
		)?;
		check(
			read[9].is_some_and(|v| v < 1.0) && read[10].is_some_and(|v| v >= 1.0),
			|| format!("{read:?}"),
		)?;
		c.h.shot("trigger-collected.png")?;
		run("trigger-setup");
		set_fields(c, "Configure Trigger", &[(THRESHOLD, "9")])?;
		// Undo before the event ends the collection and brings back what it was to replace.
		v.start.emit_clicked();
		c.h.answer("Unsaved Data", "Discard")?;
		c.wait("waiting", || v.is_collecting())?;
		c.h.pump(300);
		c.w.activate("undo");
		c.wait("the readings again", || {
			!v.is_collecting() && now().runs.len() == 1 && values(&now().runs[0], NAME).len() == 21
		})?;
		// A Stop before the event leaves nothing behind.
		v.start.emit_clicked();
		c.h.answer("Unsaved Data", "Store")?;
		c.wait("waiting", || v.is_collecting())?;
		c.h.pump(500);
		v.start.emit_clicked();
		c.wait("stopped", || !v.is_collecting())?;
		check(now().runs.len() == 2 && values(&now().runs[1], NAME).is_empty(), || {
			format!("{:?}", now().runs)
		})?;

		run("trigger-off");
		c.wait("off", || now().trigger.is_some_and(|t| !t.enabled))?;
		v.start.emit_clicked();
		c.wait("collecting at once", || v.is_collecting())?;
		c.wait("the end", || !v.is_collecting())?;
		let held = now().runs.swap_remove(1);
		check(
			values(&held, "Time").first() == Some(&Some(0.0)) && values(&held, NAME).len() == 21,
			|| format!("{held:?}"),
		)?;
		run("new-experiment");
		c.h.answer("Unsaved Data", "Yes")?;
		c.wait("no trigger", || now().trigger.is_none() && !v.allows("trigger-on"))
	})
}

/// Manual Entry, Two Point and Single Point change what the meter reads. A calibration saved with the document comes
/// back with the sensor. Configure Sensor sets up one of two sensors.
fn sensor_calibrate(c: &Ctx) -> Result<(), String> {
	with_sensors(c, "zzsensor-calibrate.tns", "pressure", |t, v| {
		let w = &c.w;
		let meter = || texts(v.stack.upcast_ref()).join("\n");
		let sensor = || world(&t.doc.borrow()).sensors.into_iter().next();
		c.wait("a reading", || meter().contains(" kPa"))?;
		let manual = for_sensor(v, "calibrate-manual:")?;
		w.activate_with("dataquest-menu", &manual);
		let (_, text) = c.h.dialog("Calibrate Sensor", 20)?;
		check(text.contains("Equation: Linear") && text.contains("K0+K1*V"), || {
			text.clone()
		})?;
		c.h.shot("calibrate-manual.png")?;
		set_fields(c, "Calibrate Sensor", &[("K0:", "5"), ("K1:", "0")])?;
		c.wait("the new reading", || {
			meter()
				.lines()
				.any(|l| l.trim_end_matches('0').starts_with("5") && l.ends_with(" kPa"))
		})
		.map_err(|e| format!("{e}: {}", meter()))?;
		check(sensor().is_none_or(|s| !s.saved), || "saved without being asked".into())?;

		w.activate_with("dataquest-menu", &for_sensor(v, "calibrate-two:")?);
		let point = |value: &str| {
			let (d, _) = c.h.dialog("Calibrate Sensor", 20)?;
			let f = field(d.upcast_ref(), "Reference value:").and_downcast::<gtk::Entry>();
			f.ok_or("no reference value")?.set_text(value);
			drop(d);
			c.h.answer("Calibrate Sensor", "Keep")
		};
		point("a")?;
		c.h.answer("Warning", "OK")?;
		c.h.shot("calibrate-point.png")?;
		point("10")?;
		point("10")?;
		let fault = c.h.answer("Warning", "OK")?;
		check(fault.contains("must be different"), || fault.clone())?;
		c.h.pump(700);
		let text = point("20")?;
		check(text.contains("the Second") && text.contains("First voltage:"), || {
			text.clone()
		})?;
		let (_, text) = c.h.dialog("Calibrate Sensor", 20)?;
		check(
			text.contains("Previous Calibration:") && text.contains("New Calibration:"),
			|| text.clone(),
		)?;
		c.h.shot("calibrate-summary.png")?;
		set_fields(c, "Calibrate Sensor", &[("Save Calibration with Document", "")])?;
		c.wait("saved", || sensor().is_some_and(|s| s.saved))?;
		let saved = Document::open(&t.bytes()?).map_err(|e| e.to_string())?;
		let k = world(&saved).sensors[0].k;
		check(k[1] != 0.0 && k[1] != 51.71, || format!("{k:?}"))?;

		// The sensor forgets what was typed when it is unplugged; the document does not.
		simulate_sensors("")?;
		c.wait("unplugged", || !v.start.is_sensitive())?;
		simulate_sensors("pressure")?;
		c.wait("plugged in again", || v.start.is_sensitive())?;
		simulate_sensors("pressure,temperature")?;
		c.wait("both", || meter().contains("°C") && !meter().contains("Waiting"))?;
		w.activate_with("dataquest-menu", &for_sensor(v, "calibrate-manual:")?);
		let (d, _) = c.h.dialog("Calibrate Sensor", 20)?;
		let f = field(d.upcast_ref(), "K1:")
			.and_downcast::<gtk::Entry>()
			.ok_or("no K1")?;
		let shown: f64 = f.text().parse().map_err(|e| format!("{e}: {}", f.text()))?;
		check((shown / k[1] - 1.0).abs() < 1e-3, || format!("{shown}, not {}", k[1]))?;
		drop((d, f));
		c.h.answer("Calibrate Sensor", "Cancel")?;

		w.activate_with("dataquest-menu", &for_sensor(v, "calibrate-one:")?);
		point("50")?;
		set_fields(c, "Calibrate Sensor", &[])?;
		// One point moves the line and keeps its slope.
		c.wait("the single point", || {
			sensor().is_some_and(|s| s.saved && s.k[0] != k[0] && (s.k[1] - k[1]).abs() < 1e-6)
		})?;

		w.activate_with("dataquest-menu", &for_sensor(v, "configure:")?);
		let (_, text) = c.h.dialog("Set Up Sensors", 20)?;
		check(
			text.contains("Simulated Gas Pressure") && !text.contains("Simulated Go!Temp"),
			|| text.clone(),
		)?;
		// Zero is no part of the calibration that is saved.
		let k = sensor().ok_or("no sensor")?.k;
		set_fields(c, "Set Up Sensors", &[("Zero", "")])?;
		w.activate_with("dataquest-menu", "keep");
		c.wait("a zeroed reading", || {
			let runs = world(&t.doc.borrow()).runs;
			let read = values(&runs[0], "Simulated Gas Pressure").first().copied().flatten();
			read.is_some_and(|p| p.abs() < 45.0)
		})?;
		check(sensor().is_some_and(|s| s.saved && s.k == k), || {
			format!("{:?}, not {k:?}", sensor())
		})?;
		// A collection without it keeps its calibration, and goes on with the sensor there is.
		simulate_sensors("")?;
		c.wait("no sensor", || !v.start.is_sensitive())?;
		simulate_sensors("temperature")?;
		c.wait("the other sensor", || v.start.is_sensitive())?;
		w.activate_with("dataquest-menu", "keep");
		c.wait("a reading of the other sensor", || {
			sensor().is_some_and(|s| s.name != "Simulated Gas Pressure")
		})?;
		let away = world(&t.doc.borrow()).sensors;
		check(away.len() == 2 && away[1].saved && away[1].k == k, || {
			format!("{away:?}, not {k:?}")
		})?;
		let runs = || world(&t.doc.borrow()).runs.len();
		let before = runs();
		v.start.emit_clicked();
		c.h.answer("Unsaved Data", "Store")?;
		c.wait("collecting", || v.is_collecting())?;
		c.h.pump(500);
		v.start.emit_clicked();
		c.wait("stopped", || !v.is_collecting())?;
		check(runs() == before + 1, || format!("{} runs", runs()))?;
		w.activate_with("dataquest-menu", "extend");
		c.wait("extended", || v.is_collecting())?;
		v.start.emit_clicked();
		c.wait("stopped again", || !v.is_collecting())?;
		check(runs() == before + 1, || "Extend Collection began a new run".into())?;
		simulate_sensors("")?;
		c.wait("nothing to calibrate", || {
			command(tools_menu(Some(v)).upcast_ref(), "calibrate-").is_none()
		})?;
		check(
			command(tools_menu(Some(v)).upcast_ref(), "configure:").is_none(),
			|| "a sensor that is gone".into(),
		)
	})
}
