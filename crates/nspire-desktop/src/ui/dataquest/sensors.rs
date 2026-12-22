//! Vernier's Go! sensors on the computer's USB ports, and simulated ones (experimental). They belong to the app, not
//! to a page: a page that is drawn again finds them open. They are read while a DataQuest page shows.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gtk::glib;
use nspire_doc::apps::{ColumnSpec, Recorded};
use nspire_sensor::{Equation, Event, Kind, Memory, Place, Port, Stream};

use super::{DataQuestView, Inner};

/// How often the ports are looked over, and how long one that gave up is left alone.
const LOOK: Duration = Duration::from_secs(1);
const AGAIN: Duration = Duration::from_secs(5);

/// Units of sensors that TI does not set to zero **[TI]**.
const NO_ZERO: [&str; 7] = ["°C", "°F", "K", "pH", "ppm", "ppt", "%"];

/// A sensor that is plugged in.
pub struct Probe {
	/// Its number.
	pub id: u64,
	port: Port,
	stream: Stream,
	/// What it says about itself, once it is open.
	pub about: Option<Memory>,
	/// The unit shown: one of the pages of `about`.
	pub unit: usize,
	/// The voltage that counts as zero.
	pub zero: Option<f64>,
	/// The coefficients of a calibration made since it is connected, for the unit of its first page.
	pub calibration: Option<[f64; 3]>,
	/// The readings are turned over.
	pub reversed: bool,
	/// The run of readings that counts.
	run: u64,
	/// The voltage read last.
	pub last: Option<f64>,
}

impl Probe {
	/// What the user calls it.
	pub fn name(&self) -> String {
		let name = match &self.about {
			Some(about) if self.port.kind == Kind::Link => &about.name,
			_ => self.port.kind.name(),
		};
		self.labelled(name)
	}

	/// Nothing a simulated sensor gives passes for a measurement.
	fn labelled(&self, name: &str) -> String {
		match self.port.place {
			Place::Simulated(_) => format!("Simulated {name}"),
			Place::Node(_) => name.to_owned(),
		}
	}

	/// The seconds between two readings and of a collection that suit it.
	pub fn timing(&self) -> (f64, f64) {
		match self.port.kind {
			Kind::Temp => (0.5, 180.0),
			Kind::Motion => (0.05, 5.0),
			Kind::Link => {
				let typical = self.about.as_ref().map_or(0.1, |a| a.typical);
				let interval = typical.max(self.fastest());
				(interval, (interval * 1000.0).min(180.0))
			}
		}
	}

	/// The shortest time between two readings.
	pub fn fastest(&self) -> f64 {
		// The clock of Go!Temp gives 0.499968 s.
		(self.port.kind.fastest() * 1000.0).round() / 1000.0
	}

	/// Its value at a voltage, as the meter shows it, with the coefficients `k` or its own.
	pub fn value(&self, volts: f64, k: Option<[f64; 3]>) -> Option<f64> {
		let about = self.about.as_ref()?;
		let at = |volts| match k {
			Some(k) => about.calibrated(k, self.unit, volts),
			None => about.value(self.unit, volts),
		};
		let v = at(volts) - self.zero.map_or(0.0, at);
		Some(if self.reversed { -v } else { v }).filter(|v| v.is_finite())
	}

	/// Whether TI takes it as a trigger **[TI]**.
	pub fn can_trigger(&self) -> bool {
		let about = self.about.as_ref();
		about.is_some_and(|a| matches!(a.equation, Equation::Linear | Equation::ModifiedPower))
	}

	/// Whether Zero suits it.
	pub fn has_zero(&self) -> bool {
		let page = self.about.as_ref().and_then(|a| a.pages.first());
		page.is_some_and(|p| !NO_ZERO.contains(&p.unit.as_str()))
	}

	/// Its column; none until it is open.
	pub fn spec(&self) -> Option<ColumnSpec> {
		let about = self.about.as_ref()?;
		let precision = match self.port.kind {
			Kind::Temp => 1,
			Kind::Motion => 3,
			Kind::Link => {
				// Its converter has 12 bits.
				let step = (about.value(self.unit, 5.0) - about.value(self.unit, 0.0)).abs() / 4096.0;
				(-step.log10()).ceil().clamp(0.0, 4.0) as usize
			}
		};
		// The device tells its name, and a column's name has no commas.
		let name = self.labelled(&about.name).replace(',', " ");
		Some(ColumnSpec {
			name: name.chars().take(nspire_doc::apps::MAX_COLUMN_NAME).collect(),
			short: self.labelled(&about.short),
			unit: about.pages[self.unit].unit.clone(),
			precision,
			..ColumnSpec::default()
		})
	}

	/// Its part in a collection, without readings; it reads with the coefficients `own`, if any.
	pub fn recorded(&self, own: Option<[f64; 3]>) -> Option<Recorded> {
		let about = self.about.as_ref()?;
		let shown = |volts: f64| self.value(volts, own);
		// The range is told in the unit of the active page.
		let [a, b, _] = about.pages[about.active].k;
		let range = match (about.equation, b != 0.0) {
			(Equation::Linear, true) => {
				let at = |v: f64| shown((v - a) / b);
				at(about.range.0).zip(at(about.range.1)).unwrap_or(about.range)
			}
			_ => about.range,
		};
		let mut k = own.unwrap_or(about.pages[0].k);
		// The first coefficient of the others is a factor.
		if matches!(about.equation, Equation::Linear | Equation::Quadratic) {
			k[0] -= self.zero.map_or(0.0, |z| about.calibrated(k, 0, z));
		}
		Some(Recorded {
			// TI's names of the two that need no interface; any other is a custom sensor **[TI]**.
			id: match self.port.kind {
				Kind::Temp => "USB_TMP",
				Kind::Motion => "USB_MD",
				Kind::Link => "UNKNOWN",
			}
			.into(),
			number: about.number,
			sensor: self.name(),
			spec: self.spec()?,
			k,
			reversed: self.reversed,
			range: (range.0.min(range.1), range.0.max(range.1)),
			..Recorded::default()
		})
	}
}

/// All sensors of the app.
#[derive(Default)]
struct Sensors {
	probes: Vec<Probe>,
	/// Ports that gave up: when they were tried last, and why.
	refused: Vec<(Port, Instant, String)>,
	/// The simulated sensors that are plugged in.
	simulated: Vec<Port>,
	/// The pages that show.
	views: Vec<Weak<Inner>>,
	watched: bool,
	count: u64,
	/// What the pages were told last.
	told: Told,
}

/// The open sensors, each with whether it gave a reading, and the state of the other ports.
type Told = (Vec<(u64, bool)>, Vec<(&'static str, String)>);

thread_local!(static SENSORS: RefCell<Sensors> = RefCell::default());

fn with<R>(f: impl FnOnce(&mut Sensors) -> R) -> R {
	SENSORS.with_borrow_mut(f)
}

/// Plugs in the simulated sensors that `list` names, `temperature,motion,pressure`, and unplugs all others.
pub fn simulate_sensors(list: &str) -> Result<(), String> {
	let ports = nspire_sensor::sim::devices(list)?;
	with(|s| s.simulated = ports);
	Ok(())
}

/// The sensors that are open, in the order they were plugged in.
pub fn ready<R>(f: impl FnOnce(Vec<&mut Probe>) -> R) -> R {
	with(|s| f(s.probes.iter_mut().filter(|p| p.about.is_some()).collect()))
}

/// The names of the columns of `all`, by which a document knows its sensors.
pub fn names(all: &[&mut Probe]) -> Vec<String> {
	let name = |p: &&mut Probe| p.spec().map_or_else(String::new, |s| s.name);
	all.iter().map(name).collect()
}

/// Vernier's number of each open sensor's type.
pub fn kinds() -> Vec<u32> {
	let kind = |p: &&mut Probe| p.about.as_ref().map(|a| a.number.into());
	ready(|all| all.iter().filter_map(kind).collect())
}

/// The numbers of the sensors that are open.
pub fn numbers() -> Vec<u64> {
	ready(|all| all.iter().map(|p| p.id).collect())
}

/// What to say about the ports without a reading yet: the device, and what is wrong with it if anything is.
pub fn waiting() -> Vec<(&'static str, String)> {
	with(|s| {
		let opening = s.probes.iter().filter(|p| p.about.is_none());
		let refused = s.refused.iter().map(|(p, _, why)| (p.kind.name(), why.clone()));
		let is_new = |p: &&Probe| !s.refused.iter().any(|r| r.0 == p.port);
		let opening = opening.filter(is_new);
		opening
			.map(|p| (p.port.kind.name(), "Waiting for Data...".to_owned()))
			.chain(refused)
			.collect()
	})
}

/// Reads every open sensor each `interval` seconds from now on, or at the pace of a meter. Gives their numbers.
pub fn restart(interval: Option<f64>) -> Vec<u64> {
	with(|s| {
		let mut out = Vec::new();
		for p in s.probes.iter_mut().filter(|p| p.about.is_some()) {
			s.count += 1;
			p.run = s.count;
			let pace = || p.timing().0.clamp(0.1, 1.0).max(p.fastest());
			p.stream.start(p.run, interval.unwrap_or_else(pace));
			out.push(p.id);
		}
		out
	})
}

/// Feeds `v` with the sensors for as long as it shows.
pub fn attach(v: &DataQuestView) {
	let first = with(|s| {
		s.views.push(Rc::downgrade(&v.0));
		!std::mem::replace(&mut s.watched, true)
	});
	if first {
		glib::spawn_future_local(async {
			while look() {
				glib::timeout_future(LOOK).await;
			}
		});
	}
}

/// The pages that show.
pub fn views() -> Vec<DataQuestView> {
	let shown = |v: &Rc<Inner>| !v.detached.get();
	with(|s| {
		let views = s.views.iter().filter_map(Weak::upgrade).filter(shown);
		views.map(DataQuestView).collect()
	})
}

/// Tells the pages when a sensor came, went or gave its first reading. One that is refused again is no news.
fn tell() {
	let open = ready(|p| p.iter().map(|p| (p.id, p.last.is_some())).collect());
	let now = (open, waiting());
	if with(|s| std::mem::replace(&mut s.told, now.clone())) != now {
		views().iter().for_each(DataQuestView::sensors_changed);
	}
}

/// Whether a page of any window collects now.
pub fn are_busy() -> bool {
	views().iter().any(DataQuestView::is_collecting)
}

/// Opens what was plugged in. False when no page shows any more; the sensors are closed then.
fn look() -> bool {
	let unplugged = with(|s| {
		s.views.retain(|v| v.upgrade().is_some_and(|v| !v.detached.get()));
		s.watched = !s.views.is_empty();
		if !s.watched {
			s.probes.clear();
			s.refused.clear();
			return None;
		}
		let mut found = nspire_sensor::devices();
		found.extend(s.simulated.iter().cloned());
		s.refused.retain(|r| found.contains(&r.0));
		let gone = |p: &&Probe| matches!(p.port.place, Place::Simulated(_)) && !found.contains(&p.port);
		let gone: Vec<u64> = s.probes.iter().filter(gone).map(|p| p.id).collect();
		for port in found {
			let rests = s.refused.iter().any(|r| r.0 == port && r.1.elapsed() < AGAIN);
			if !rests && !s.probes.iter().any(|p| p.port == port) {
				open(s, port);
			}
		}
		Some(gone)
	});
	for id in unplugged.iter().flatten() {
		heard(
			*id,
			Event::Gone(std::io::Error::from(std::io::ErrorKind::NotConnected).into()),
		);
	}
	tell();
	unplugged.is_some()
}

fn open(s: &mut Sensors, port: Port) {
	s.count += 1;
	let id = s.count;
	let (tx, rx) = async_channel::unbounded();
	let stream = Stream::new(port.clone(), move |e| {
		// Without a listener the sensor is about to close.
		let _ = tx.send_blocking(e);
	});
	s.probes.push(Probe {
		id,
		port,
		stream,
		about: None,
		unit: 0,
		zero: None,
		calibration: None,
		reversed: false,
		run: 0,
		last: None,
	});
	glib::spawn_future_local(async move {
		while let Ok(e) = rx.recv().await {
			heard(id, e);
		}
	});
}

/// Takes in what sensor `id` tells.
fn heard(id: u64, event: Event) {
	let probe = |s: &mut Sensors| s.probes.iter().position(|p| p.id == id);
	match event {
		Event::Ready(about) => {
			let settings = super::offline::settings(about.number);
			with(|s| {
				let Some(i) = probe(s) else { return };
				let p = &mut s.probes[i];
				let (unit, reversed) = settings.unwrap_or_default();
				let prepared = about.pages.iter().position(|p| p.unit == unit);
				p.unit = prepared.unwrap_or(about.active);
				p.reversed = reversed;
				p.about = Some(about);
				s.count += 1;
				p.run = s.count;
				p.stream.start(p.run, p.timing().0.clamp(0.1, 1.0));
				s.refused.retain(|r| r.0 != s.probes[i].port);
			});
			tell();
		}
		Event::Reading(run, r) => {
			let first = with(|s| {
				let i = probe(s);
				let p = i.map(|i| &mut s.probes[i]).filter(|p| p.run == run);
				p.map(|p| p.last.replace(r.volts).is_none())
			});
			if first == Some(true) {
				tell();
			}
			for v in first.map(|_| views()).unwrap_or_default() {
				v.reading(id, r.index, r.volts);
			}
		}
		Event::Gone(why) => {
			let why = why.to_string();
			let was_open = with(|s| {
				let i = probe(s)?;
				let p = s.probes.remove(i);
				s.refused.retain(|r| r.0 != p.port);
				s.refused.push((p.port, Instant::now(), why.clone()));
				Some(p.about.is_some())
			});
			if was_open == Some(true) {
				views().iter().for_each(|v| v.sensor_gone(id, &why));
			}
			tell();
		}
	}
}
