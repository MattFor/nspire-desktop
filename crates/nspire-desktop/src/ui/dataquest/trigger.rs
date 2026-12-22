//! Advanced Setup ▸ Triggering: a time based collection that starts once a sensor crosses a value.

use nspire_doc::apps::{Collection, ColumnSpec, Trigger, VernierEdit, same_sensor};

use super::collect::time;
use super::dialogs::{NOT_A_NUMBER, number, pick, plain_entry};
use super::events::WARNING;
use super::sensors::Probe;
use super::{DataQuestView, analysis, sensors};
use crate::ui::wizards::form;

/// TI's names of the types **[TI]**.
const TYPES: [&str; 2] = ["Increasing through threshold", "Decreasing through threshold"];

/// What a collection waits for.
pub(super) struct Wait {
	/// The sensor.
	pub(super) probe: u64,
	rising: bool,
	/// As the meter shows it.
	threshold: f64,
	/// The value before.
	last: Option<f64>,
}

impl Wait {
	/// Takes in the next value. Whether it crosses the threshold.
	pub(super) fn is_over(&mut self, value: Option<f64>) -> bool {
		let Some(v) = value else { return false };
		let crossed = self.last.is_some_and(|last| {
			if self.rising {
				last < self.threshold && v >= self.threshold
			} else {
				last > self.threshold && v <= self.threshold
			}
		});
		self.last = value;
		crossed
	}
}

/// How a value in the unit of a sensor's calibration shows: a factor, and what is added then.
fn unit(p: &Probe) -> (f64, f64) {
	p.about.as_ref().map_or((1.0, 0.0), |about| about.unit(p.unit))
}

impl DataQuestView {
	/// The sensor of the trigger, if it is connected, and the threshold as its meter shows it.
	pub(super) fn trigger_sensor(&self) -> Option<(u64, f64)> {
		let world = self.recorded();
		let t = world.trigger.as_ref()?;
		let stored: Vec<&str> = world.sensors.iter().map(|s| s.name.as_str()).collect();
		sensors::ready(|all| {
			let connected = sensors::names(&all);
			let connected: Vec<&str> = connected.iter().map(String::as_str).collect();
			let p = &all[same_sensor(&connected, &stored, t.sensor?)?];
			let (factor, zero) = unit(p);
			Some((p.id, factor * t.threshold + zero))
		})
	}

	/// What a collection of `rows` rows waits for, and how many of them come before the event.
	pub(super) fn wait_for(&self, rows: usize) -> Option<(Wait, usize)> {
		let world = self.recorded();
		let t = world.trigger.as_ref().filter(|t| t.enabled)?;
		let (probe, threshold) = self.trigger_sensor()?;
		let wait = Wait {
			probe,
			rising: t.rising,
			threshold,
			last: None,
		};
		Some((wait, (t.prestore / 100.0 * (rows - 1) as f64).round() as usize))
	}

	/// The lines of the Meter details while a trigger is on **[TI]**.
	pub(super) fn trigger_lines(&self) -> Vec<String> {
		let world = self.recorded();
		let on = world.trigger.as_ref().filter(|t| t.enabled);
		let Some((t, (probe, threshold))) = on.zip(self.trigger_sensor()) else {
			return Vec::new();
		};
		let (name, unit) = sensors::ready(|all| {
			let p = all.iter().find(|p| p.id == probe);
			p.map(|p| (p.name(), p.spec().map_or_else(String::new, |s| s.unit)))
		})
		.unwrap_or_default();
		vec![
			format!("Sensor: {name}"),
			format!("Type: {}", TYPES[usize::from(!t.rising)]),
			format!("Threshold: {} {unit}", analysis::plain(threshold)),
			format!("Prestore: {} %", analysis::plain(t.prestore)),
		]
	}

	/// The column that the next collection is recorded over.
	pub(super) fn base_column(&self) -> ColumnSpec {
		match self.events() {
			Some(_) => self.event_column(),
			None => time(self.timing().0.unwrap_or(1.0)),
		}
	}

	/// The edit that gives the document the sensors that are connected now; none when it has them.
	pub(super) fn set_up_sensors(&self) -> Option<VernierEdit> {
		let world = self.recorded();
		let sensors = self.recorded_sensors(|_| Vec::new());
		let now = sensors.iter().map(|s| &s.spec.name);
		// Behind those of the last collection are the ones with a saved calibration.
		let (first, others) = world.sensors.split_at(sensors.len().min(world.sensors.len()));
		let same = now.eq(first.iter().map(|s| &s.name))
			&& first.iter().all(|s| !s.offline)
			&& others.iter().all(|s| s.saved || s.offline);
		(!same).then(|| {
			VernierEdit::SetUp(Collection {
				base: self.base_column(),
				sensors,
				..Collection::default()
			})
		})
	}

	/// Triggering ▸ Set Up.
	pub(super) fn ask_trigger(&self) {
		self.with_window(|v, win| async move {
			let old = v.recorded().trigger.clone();
			let (ids, names): (Vec<u64>, Vec<String>) = sensors::ready(|all| {
				let some = all.iter().filter(|p| p.can_trigger());
				some.map(|p| (p.id, p.name())).unzip()
			});
			let choices: Vec<(&str, i32)> = names.iter().map(String::as_str).zip(0..).collect();
			let own = v.trigger_sensor();
			let at = own.and_then(|o| ids.iter().position(|id| *id == o.0)).unwrap_or(0);
			let types: Vec<(&str, i32)> = TYPES.into_iter().zip(0..).collect();
			let falling = old.as_ref().is_some_and(|t| !t.rising);
			let rows = vec![
				pick("Select the sensor to use as trigger.", &choices, at as i32),
				pick("Select the type of trigger to use.", &types, falling.into()),
				plain_entry(
					"Enter the trigger threshold in units of the selected sensor.",
					&own.map_or_else(String::new, |o| analysis::plain(o.1)),
				),
				plain_entry(
					"Enter the percentage of points to keep prior to the trigger event.",
					&analysis::plain(old.map_or(0.0, |t| t.prestore)),
				),
			];
			let checked = |t: &[String]| {
				let (Some(_), Some(prestore)) = (number(&t[2]), number(&t[3])) else {
					return Err((WARNING, NOT_A_NUMBER.to_owned()));
				};
				if !(0.0..=100.0).contains(&prestore) {
					let text = "The value for the prestore must be between 0 and 100 (inclusive). Please re-type.";
					return Err((WARNING, text.to_owned()));
				}
				Ok(())
			};
			let Some(got) = form(&win, "Configure Trigger", rows, checked).await else {
				return;
			};
			let probe = got[0].parse().ok().and_then(|i: usize| ids.get(i).copied());
			let Some((at, (factor, zero))) = sensors::ready(|all| {
				let at = all.iter().position(|p| Some(p.id) == probe)?;
				Some((at, unit(all[at])))
			}) else {
				// Unplugged while the box was open.
				return;
			};
			if let Some((threshold, prestore)) = number(&got[2]).zip(number(&got[3])) {
				let mut edits: Vec<VernierEdit> = v.set_up_sensors().into_iter().collect();
				edits.push(VernierEdit::SetTrigger(Trigger {
					sensor: Some(at),
					rising: got[1] == "0",
					threshold: (threshold - zero) / factor,
					prestore,
					enabled: true,
				}));
				v.edits("Triggering", edits);
			}
		});
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_trigger_needs_a_crossing() {
		let crossings = |rising: bool, values: &[f64]| -> Vec<usize> {
			let mut w = Wait {
				probe: 1,
				rising,
				threshold: 2.0,
				last: None,
			};
			let over = |(i, v): (usize, &f64)| w.is_over(Some(*v)).then_some(i);
			values.iter().enumerate().filter_map(over).collect()
		};
		let values = [3.0, 1.0, 2.0, 2.5, 2.0, 1.0];
		assert_eq!(crossings(true, &values), [2]);
		assert_eq!(crossings(false, &values), [1, 4]);
	}
}
