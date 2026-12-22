//! Configure Sensor ▸ Add Offline Sensor: sensors that the document sets up before they are connected. One that is
//! connected then takes the settings of its kind.

use std::rc::Rc;

use gtk::prelude::*;
use nspire_doc::apps::{Collection, KNOWN_SENSORS, KnownSensor, Sensor, VernierEdit};

use super::dialogs::{check, pick};
use super::{DataQuestView, sensors};
use crate::ui::dialogs::ask;
use crate::ui::wizards::{Input, form, form_with};

impl DataQuestView {
	/// The offline sensors, each with its place in the list of the document. A connected sensor stands for one of its
	/// kind.
	pub(super) fn offline(&self) -> Vec<(usize, Sensor)> {
		let world = self.recorded();
		let waiting = world.waiting(sensors::kinds()).into_iter();
		waiting.map(|i| (i, world.sensors[i].clone())).collect()
	}

	/// Add Offline Sensor. The button Add takes the sensor and asks for one more **[TI]**.
	pub(super) fn ask_offline(&self) {
		self.with_window(|v, win| async move {
			let mut names = vec![("None", -1)];
			names.extend(KNOWN_SENSORS.iter().map(|s| s.name).zip(0..));
			for n in v.offline().len() + 1.. {
				let rows = vec![pick(&format!("Select Sensor {n}"), &names, -1)];
				let got = form_with(&win, "Select Sensor", rows, |_| Ok(()), &["Add", "OK"]).await;
				let Some((button, got)) = got else { return };
				if let Some(s) = got[0].parse().ok().and_then(|i: usize| KNOWN_SENSORS.get(i)) {
					v.edit(VernierEdit::AddOffline(Collection {
						base: v.base_column(),
						sensors: vec![s.recorded()],
						..Collection::default()
					}));
				}
				if button == 1 {
					return;
				}
			}
		});
	}

	/// Configure Sensor ▸ an offline sensor.
	pub(super) fn ask_remove_offline(&self, at: usize) {
		let Some((_, sensor)) = self.offline().into_iter().find(|s| s.0 == at) else {
			return;
		};
		self.with_window(move |v, win| async move {
			let text = format!("Offline:{}", sensor.sensor);
			let answer = ask(&win, "Select Sensor", &text, &["Remove", "Cancel"], 1).await;
			if answer == Some(0) && v.is_offline(at, &sensor) {
				v.edit(VernierEdit::RemoveOffline(at));
			}
		});
	}

	/// Whether the offline sensor `at` is still the one a box was opened for.
	fn is_offline(&self, at: usize, sensor: &Sensor) -> bool {
		self.recorded().sensors.get(at) == Some(sensor)
	}

	/// The settings of an offline sensor.
	fn ask_offline_settings(&self, at: usize, sensor: Sensor) {
		self.with_window(move |v, win| async move {
			let mut units = KnownSensor::of(sensor.number).map_or(Vec::new(), |k| k.units.to_vec());
			if !units.contains(&sensor.unit.as_str()) {
				units.insert(0, &sensor.unit);
			}
			let now = units.iter().position(|u| *u == sensor.unit).unwrap_or(0);
			let choices: Vec<(&str, i32)> = units.iter().copied().zip(0..).collect();
			let name = gtk::Label::builder().label(&sensor.sensor).xalign(0.0).build();
			name.add_css_class("heading");
			let rows = vec![
				(String::new(), Input::Shown(name)),
				pick("Measurement Units:", &choices, now as i32),
				check("Reverse", sensor.reversed),
				(
					"The sensor gets these settings when you connect it.".to_owned(),
					Input::Note,
				),
			];
			let Some(got) = form(&win, "Set Up Sensors", rows, |_| Ok(())).await else {
				return;
			};
			let unit = got[1].parse().ok().and_then(|i: usize| units.get(i));
			let unit = unit.map_or_else(|| sensor.unit.clone(), |u| (*u).to_owned());
			let reversed = !got[2].is_empty();
			if (&unit, reversed) != (&sensor.unit, sensor.reversed) && v.is_offline(at, &sensor) {
				v.edit(VernierEdit::SetOffline {
					sensor: at,
					unit,
					reversed,
				});
			}
		});
	}

	/// The meter of an offline sensor: `row`, which opens its settings.
	pub(super) fn offline_meter(&self, row: &gtk::Box, at: usize, sensor: &Sensor) -> gtk::Button {
		let button = gtk::Button::builder().child(row).has_frame(false).build();
		button.set_tooltip_text(Some(&format!("Offline:{}: Set Up Sensors", sensor.sensor)));
		let sensor = sensor.clone();
		let view = Rc::downgrade(&self.0);
		button.connect_clicked(move |_| {
			if let Some(v) = view.upgrade().map(DataQuestView)
				&& v.tab.upgrade().is_some_and(|t| !t.is_read_only())
			{
				v.ask_offline_settings(at, sensor.clone());
			}
		});
		button
	}
}

/// The unit and Reverse that a page has ready for a sensor of kind `number` that was connected just now.
pub(super) fn settings(number: u8) -> Option<(String, bool)> {
	let of_page = |v: &DataQuestView| {
		let mut ready = v.offline().into_iter().map(|s| s.1);
		ready.find(|s| s.number == u32::from(number))
	};
	let s = sensors::views().iter().find_map(of_page)?;
	Some((s.unit, s.reversed))
}
