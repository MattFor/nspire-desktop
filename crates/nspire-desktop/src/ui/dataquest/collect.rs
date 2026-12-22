//! The Experiment menu with a sensor on the computer: meters, Start and Stop Collection, Keep Current Reading, Extend
//! Collection and Set Up Sensors. The document gets the columns at the start and the readings at the end.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use nspire_doc::PaneId;
use nspire_doc::apps::{
	Collection, ColumnSpec, DataColumn, DataWorld, GRAPH, MAX_DATA_ROWS, METER, Recorded, Run, SELECTED_EVENTS, Sensor,
	TIME_BASED, Vernier, VernierAxis, VernierEdit, autoscale, same_sensor, timing_texts,
};

use super::dialogs::{check, collection_fault, pick, points};
use super::events::decimals;
use super::trigger::Wait;
use super::{DataQuestView, label, sensors, stored_view};
use crate::ui::HOME_URL;
use crate::ui::dialogs::ask;
use crate::ui::editor::WeakTab;
use crate::ui::wizards::{Input, form};

/// The tooltip of Start Collection without a sensor.
pub const NEEDS_SENSOR: &str = "Connect a Go!Temp, Go!Link or Go!Motion to a USB port of this computer (experimental).";

/// What a user of sensors has to know.
pub const EXPERIMENTAL: &str = "Sensors are experimental: tested with a simulated sensor only, not yet with a real \
	one.\nIf you own a Go!Temp, Go!Link or Go!Motion, please report how it works.";

/// What a box about the sensors says when a collection started meanwhile.
pub(super) const BUSY: &str = "The sensors stay as they are while a collection goes on.";

/// The least span of the axis and the range of a run of events.
const EVENTS_SPAN: f64 = 10.0;

/// How often the views follow a collection.
const REFRESH: Duration = Duration::from_millis(100);

/// Collection state of a page.
#[derive(Default)]
pub struct Live {
	collecting: RefCell<Option<Collecting>>,
	/// The readings of the Meter view, by sensor.
	meters: RefCell<Vec<(u64, gtk::Label)>>,
}

/// One sensor of a collection.
pub(super) struct Track {
	/// The sensor and its run of readings.
	pub(super) probe: u64,
	pub(super) sensor: Recorded,
}

/// A collection going on.
pub(super) struct Collecting {
	/// The stamp of its run.
	pub(super) run: u32,
	/// The seconds between two rows; none while the user keeps each row by hand.
	interval: Option<f64>,
	/// The times of the rows an extended run held, or the events kept.
	pub(super) before: Vec<Option<f64>>,
	/// The rows it ends with, or keeps as a strip chart.
	pub(super) rows: usize,
	/// It goes on until it is stopped: the oldest rows make room for new ones.
	strip: bool,
	/// The rows that went.
	gone: usize,
	pub(super) base: ColumnSpec,
	pub(super) tracks: Vec<Track>,
	/// What the sensors gave since an average of them started.
	pub(super) averaged: Option<Vec<(u64, f64)>>,
	/// What it waits for before its rows count.
	wait: Option<Wait>,
	/// The first reading that counts, by the number the sensor gives it.
	first: u64,
	/// The row of time 0: those before it are the prestore of a trigger.
	zero: usize,
	/// Its run and the axis of the times as the start left them.
	start: (Option<Run>, Option<VernierAxis>),
	/// The rows read when the document got them last.
	stored: usize,
	/// Makes the views follow; none while no view shows the collection.
	timer: Option<glib::SourceId>,
	/// The data and the page with what was read so far, and how many rows were read then.
	shown: Option<(Rc<DataWorld>, Rc<Vernier>)>,
	shown_rows: usize,
}

/// A column that a collection fills.
pub(super) fn is_recorded(c: &DataColumn) -> bool {
	!c.manual && c.formula.is_none()
}

/// Whether a run holds readings.
pub(super) fn holds_readings(r: &Run) -> bool {
	r.columns.iter().any(|c| is_recorded(c) && !c.values.is_empty())
}

/// The rows of readings the run `id` holds.
fn stored_rows(world: &DataWorld, id: u32) -> Option<usize> {
	let run = world.runs.iter().find(|r| r.id == Some(id))?;
	let columns = run.columns.iter().filter(|c| is_recorded(c));
	Some(columns.map(|c| c.values.len()).max().unwrap_or(0))
}

/// The rows a collection fills.
fn rows(interval: f64, duration: f64) -> usize {
	points(interval, duration).min(MAX_DATA_ROWS)
}

thread_local! {
	/// A collection whose page is drawn again, with its tab and pane.
	static LEFT: RefCell<Option<(WeakTab, PaneId, Collecting)>> = const { RefCell::new(None) };
}

/// The column of the times.
pub(super) fn time(interval: f64) -> ColumnSpec {
	ColumnSpec {
		name: "Time".into(),
		short: "Time".into(),
		unit: "s".into(),
		precision: decimals(interval),
		..ColumnSpec::default()
	}
}

impl Collecting {
	/// Whether the document is where this collection left it, not before it: Undo ends a collection.
	fn is_held(&self, world: &DataWorld, page: &Vernier) -> bool {
		if self.stored > 0 {
			let held = self.stored.min(self.rows);
			return stored_rows(world, self.run).is_some_and(|rows| rows >= held);
		}
		let run = world.runs.iter().find(|r| r.id == Some(self.run));
		run.is_some() && run == self.start.0.as_ref() && page.x_axis == self.start.1
	}

	/// When row `i` is read.
	fn at(&self, i: usize) -> f64 {
		let (n, interval) = (self.before.len(), self.interval.unwrap_or(1.0));
		match self.before.iter().rev().flatten().next() {
			_ if i < n => self.before[i].unwrap_or(0.0),
			Some(last) => last + (i + 1 - n) as f64 * interval,
			None => ((i + self.gone) as f64 - self.zero as f64) * interval,
		}
	}

	/// The rows every sensor has given, or any of them.
	fn read(&self, all: bool) -> usize {
		if self.wait.is_some() {
			return 0;
		}
		let lengths = self.tracks.iter().map(|t| t.sensor.values.len());
		if all { lengths.min() } else { lengths.max() }.unwrap_or(0)
	}

	fn add(&mut self, probe: u64, index: u64, value: Option<f64>) {
		if self.interval.is_none() {
			if let Some((all, v)) = self.averaged.as_mut().zip(value) {
				all.push((probe, v));
			}
			return;
		}
		if let Some(w) = self.wait.as_mut().filter(|w| w.probe == probe) {
			// The rows before this one that the prestore does not need go.
			let next = index.saturating_sub(self.zero as u64).max(self.first);
			let gone = usize::try_from(next - self.first).unwrap_or(usize::MAX);
			self.first = next;
			for t in &mut self.tracks {
				let n = gone.min(t.sensor.values.len());
				t.sensor.values.drain(..n);
			}
			if w.is_over(value) && index >= self.zero as u64 {
				self.wait = None;
			}
		}
		let Some(index) = index.checked_sub(self.first) else {
			return;
		};
		let mut row = usize::try_from(index).map_or(usize::MAX, |i| i.saturating_add(self.before.len()));
		let Some(at) = self.tracks.iter().position(|t| t.probe == probe) else {
			return;
		};
		if self.strip && self.wait.is_none() && row >= self.rows {
			let over = row - (self.rows - 1);
			self.first = self.first.saturating_add(over as u64);
			self.gone = self.gone.saturating_add(over);
			for t in &mut self.tracks {
				let n = over.min(t.sensor.values.len());
				t.sensor.values.drain(..n);
			}
			row = self.rows - 1;
		}
		let values = &mut self.tracks[at].sensor.values;
		if row >= values.len() {
			// The rows in between were lost.
			values.resize(row.min(self.rows), None);
			if row < self.rows {
				values.push(value);
			}
		}
	}

	/// The first `rows` rows, for the document.
	fn collection(&self, rows: usize) -> Collection {
		let cut = |t: &Track| Recorded {
			values: t.sensor.values.iter().copied().take(rows).collect(),
			..t.sensor.clone()
		};
		let at: Vec<Option<f64>> = (0..rows).map(|i| Some(self.at(i))).collect();
		let span = match self.interval {
			Some(_) => (self.at(0), self.at(self.rows - 1)),
			None => (0.0, at.iter().flatten().fold(EVENTS_SPAN, |a, b| a.max(*b))),
		};
		Collection {
			run: Some(self.run),
			base: self.base.clone(),
			at,
			sensors: self.tracks.iter().map(cut).collect(),
			span,
		}
	}

	/// `world` and `page` with what was read so far.
	fn show(&mut self, world: &DataWorld, page: &Vernier) {
		let rows = self.read(true);
		let c = self.collection(rows);
		let (mut world, mut page) = (world.clone(), page.clone());
		// Nothing is typed into the table meanwhile.
		for c in world.runs.iter_mut().flat_map(|r| &mut r.columns) {
			c.manual = false;
		}
		let columns: Vec<Option<u32>> = world.sensors.iter().map(|s| s.column).collect();
		if let Some(run) = world.runs.iter_mut().find(|r| r.id == Some(self.run)) {
			for column in &mut run.columns {
				let sensor = columns.iter().position(|c| c.is_some() && *c == column.id);
				let values = match sensor.and_then(|i| c.sensors.get(i)) {
					Some(s) => &s.values,
					None if column.base => {
						column.precision = c.base.precision;
						&c.at
					}
					None => continue,
				};
				column.values.clone_from(values);
				column.struck.resize(rows, false);
			}
		}
		// 2 is Do Not Autoscale.
		if page.autoscale_during != 2 {
			let grown = |old: Option<(f64, f64)>, values: &mut dyn Iterator<Item = f64>| {
				let old = old?;
				let new = values.fold(old, |(a, b), v| (a.min(v), b.max(v)));
				(new != old).then(|| autoscale(new))
			};
			if let Some(axis) = &mut page.x_axis
				&& let Some((a, b)) = axis.range
				&& self.gone > 0
			{
				// The window moves on with the rows it shows.
				let shift = self.gone as f64 * self.interval.unwrap_or(1.0);
				let step = axis.ticks.windows(2).next().map_or(b - a, |t| t[1] - t[0]);
				let (a, b) = (a + shift, b + shift);
				let tick = |i: u8| ((a / step).ceil() + f64::from(i)) * step;
				axis.range = Some((a, b));
				axis.ticks = (0..12).map(tick).take_while(|t| *t <= b).collect();
			}
			if let Some(axis) = &mut page.x_axis
				&& let Some((range, ticks)) = grown(
					axis.range,
					&mut c.at.iter().copied().flatten().chain([c.span.0, c.span.1]),
				) {
				(axis.range, axis.ticks) = (Some(range), ticks);
			}
			for graph in &mut page.graphs {
				let traced = c.sensors.iter().zip(&columns);
				let traced = traced.filter(|(_, id)| id.is_some_and(|id| graph.traces.contains(&id)));
				let mut values = traced.flat_map(|(s, _)| s.values.iter().copied().flatten());
				if let Some((range, ticks)) = grown(graph.y_axis.range, &mut values) {
					(graph.y_axis.range, graph.y_axis.ticks) = (Some(range), ticks);
				}
			}
		}
		self.shown = Some((Rc::new(world), Rc::new(page)));
		self.shown_rows = self.gone + rows;
	}
}

impl DataQuestView {
	/// Whether readings go into a run now.
	pub fn is_collecting(&self) -> bool {
		self.live.collecting.borrow().is_some()
	}

	/// The data the views show while a collection goes on.
	pub(super) fn live_world(&self) -> Option<Rc<DataWorld>> {
		let c = self.live.collecting.borrow();
		c.as_ref()?.shown.as_ref().map(|s| s.0.clone())
	}

	/// The page they show then: its axes grow with the data.
	pub(super) fn live_page(&self) -> Option<Rc<Vernier>> {
		let c = self.live.collecting.borrow();
		c.as_ref()?.shown.as_ref().map(|s| s.1.clone())
	}

	/// Runs `f` on the collection that goes on.
	pub(super) fn with_collection<R>(&self, f: impl FnOnce(&mut Collecting) -> R) -> Option<R> {
		self.live.collecting.borrow_mut().as_mut().map(f)
	}

	/// Whether a sensor is ready for a collection.
	fn is_ready(&self) -> bool {
		let connected = sensors::ready(|p| !p.is_empty());
		let mode = self.recorded().mode.unwrap_or(TIME_BASED);
		connected && mode <= SELECTED_EVENTS && !self.is_playing() && !sensors::are_busy()
	}

	/// Whether the menu offers `command`; `None` for one that is not about sensors.
	pub(super) fn sensor_command(&self, command: &str) -> Option<bool> {
		let collecting = self.is_collecting();
		match command {
			"collect" => Some(collecting || self.is_ready()),
			"keep" => {
				let now = if self.events().is_some() {
					collecting
				} else {
					self.is_ready()
				};
				Some(now && sensors::ready(|p| p.iter().all(|p| p.last.is_some())))
			}
			"extend" if collecting => {
				let c = self.live.collecting.borrow();
				Some(c.as_ref().is_some_and(|c| c.rows < MAX_DATA_ROWS && !c.strip))
			}
			"extend" => Some(self.events().is_none() && self.is_ready() && self.extended().is_some()),
			"sensors" => Some(!sensors::are_busy()),
			"trigger-setup" => {
				let some = sensors::ready(|p| p.iter().any(|p| p.can_trigger()));
				Some(some && self.events().is_none() && self.is_ready())
			}
			"trigger-on" | "trigger-off" => {
				Some(self.events().is_none() && self.is_ready() && self.trigger_sensor().is_some())
			}
			c if ["calibrate-", "configure:", "offline"].iter().any(|p| c.starts_with(p)) => Some(!sensors::are_busy()),
			// Everything else would change what is being filled.
			"meter" | "graph" | "table" | "details" => None,
			_ => collecting.then_some(false),
		}
	}

	/// The seconds between two readings and of a collection: the document's, or the sensor's while nobody chose any.
	pub(super) fn timing(&self) -> (Option<f64>, Option<f64>) {
		let world = self.recorded();
		let own = || sensors::ready(|p| p.first().map(|p| p.timing()));
		match world.untouched.then(own).flatten() {
			Some((interval, duration)) => (Some(interval), Some(duration)),
			None => (world.interval, world.duration),
		}
	}

	/// The sensors changed: meters, buttons and menu follow.
	pub(super) fn sensors_changed(&self) {
		// The table stays as it is: a cell may hold what is typed now.
		let view = self.view();
		self.fill_meters();
		if view == METER {
			self.show(view);
		}
		self.menu_changed();
	}

	/// A collection started or ended: this page shows other data, and no other page may start one meanwhile.
	fn collection_changed(&self) {
		self.data_changed();
		sensors::views().iter().for_each(DataQuestView::sensors_changed);
	}

	/// The Start Collection button follows the state the page is in.
	pub(super) fn start_changed(&self) {
		self.start.set_label(if self.is_collecting() {
			"Stop Collection"
		} else {
			"Start Collection"
		});
		let writable = self.tab.upgrade().is_some_and(|t| !t.is_read_only());
		let on = writable && self.allows("collect");
		self.start.set_sensitive(on);
		self.keep.set_visible(self.events().is_some() && !self.is_playing());
		self.keep.set_sensitive(writable && self.allows("keep"));
		let connected = sensors::ready(|p| !p.is_empty());
		self.start.set_tooltip_text((!connected).then_some(NEEDS_SENSOR));
	}

	/// The calibration that the document holds for the connected sensor number `at`.
	pub(super) fn saved_calibration(&self, all: &[&mut sensors::Probe], at: usize) -> Option<[f64; 3]> {
		let world = self.recorded();
		if !world.sensors.iter().any(|s| s.saved) {
			return None;
		}
		let connected = sensors::names(all);
		let connected: Vec<&str> = connected.iter().map(String::as_str).collect();
		let stored: Vec<&str> = world.sensors.iter().map(|s| s.name.as_str()).collect();
		let s = &world.sensors[same_sensor(&stored, &connected, at)?];
		let number = all[at].about.as_ref()?.number;
		(s.saved && s.number == u32::from(number)).then_some(s.k)
	}

	/// The coefficients of the connected sensor number `at` on this page, if not its own: those saved with the document,
	/// or those of a calibration since it was connected.
	pub(super) fn calibration(&self, all: &[&mut sensors::Probe], at: usize) -> Option<[f64; 3]> {
		self.saved_calibration(all, at).or(all[at].calibration)
	}

	/// What a sensor reads at a voltage, or at the last one.
	pub(super) fn value(&self, probe: u64, volts: Option<f64>) -> Option<f64> {
		sensors::ready(|all| {
			let at = all.iter().position(|p| p.id == probe)?;
			all[at].value(volts.or(all[at].last)?, self.calibration(&all, at))
		})
	}

	/// The sensors connected, each with the readings `read` gives it.
	pub(super) fn recorded_sensors(&self, read: impl Fn(u64) -> Vec<Option<f64>>) -> Vec<Recorded> {
		sensors::ready(|all| {
			let one = |at: usize| {
				let mut r = all[at].recorded(self.calibration(&all, at))?;
				if let Some(k) = self.saved_calibration(&all, at) {
					// As it was saved: Zero is no part of it.
					(r.saved, r.k) = (true, k);
				}
				r.values = read(all[at].id);
				Some(r)
			};
			(0..all.len()).filter_map(one).collect()
		})
	}

	/// A reading of a sensor.
	pub(super) fn reading(&self, probe: u64, index: u64, volts: f64) {
		let value = self.value(probe, Some(volts));
		if let Some(c) = self.live.collecting.borrow_mut().as_mut() {
			c.add(probe, index, value);
		}
		let meters = self.live.meters.borrow();
		if let Some((_, l)) = meters.iter().find(|m| m.0 == probe) {
			l.set_text(&self.shown_reading(probe));
		}
		if self.is_collecting() && self.events().is_some() {
			self.area.queue_draw();
		}
	}

	/// A sensor is gone. A collection it was part of ends, and keeps what was read.
	pub(super) fn sensor_gone(&self, probe: u64, why: &str) {
		let part = |c: &Collecting| c.tracks.iter().any(|t| t.probe == probe);
		if !self.live.collecting.borrow().as_ref().is_some_and(part) {
			return;
		}
		let kept = self.stop_collection();
		let text = if kept {
			format!("{why} The readings up to then are in the Data Set.")
		} else {
			why.to_owned()
		};
		self.with_window(|_, win| async move {
			ask(&win, "Vernier DataQuest", &text, &["OK"], 0).await;
		});
	}

	/// The meters of the sensors that are connected, into `b`. Gives the names of their columns.
	pub(super) fn add_meters(&self, b: &gtk::Box) -> Vec<String> {
		let (world, page) = (self.recorded(), self.page());
		let hidden = |name: &str| {
			let set_up = world.sensors.iter().find(|s| s.name == name);
			set_up
				.and_then(|s| s.column)
				.is_some_and(|c| page.hidden_meters.contains(&c))
		};
		let probes: Vec<(u64, String, String)> = sensors::ready(|all| {
			all.iter()
				.filter_map(|p| Some((p.id, p.spec()?.name, p.name())))
				.collect()
		});
		let mut meters = Vec::new();
		for (id, column, sensor) in probes.iter().filter(|p| !hidden(&p.1)) {
			let reading = label(&self.shown_reading(*id), "dataquest-meter-unit");
			let name = label(column, "");
			let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
			for l in [&reading, &name] {
				l.set_xalign(1.0);
				row.append(l);
			}
			let button = gtk::Button::builder().child(&row).has_frame(false).build();
			button.set_tooltip_text(Some(&format!("{sensor}: Set Up Sensors")));
			let weak = Rc::downgrade(&self.0);
			button.connect_clicked(move |_| {
				if let Some(v) = weak.upgrade().map(DataQuestView) {
					v.menu("sensors");
				}
			});
			b.append(&button);
			meters.push((*id, reading));
		}
		self.live.meters.replace(meters);
		for (sensor, state) in sensors::waiting() {
			let l = label(&format!("{sensor}: {state}"), "dim-label");
			l.set_wrap(true);
			b.append(&l);
		}
		probes.into_iter().map(|p| p.1).collect()
	}

	/// Start Collection, and Stop Collection while one goes on.
	pub(super) fn collect(&self) {
		if self.is_collecting() {
			self.stop_collection();
			return;
		}
		let Some(v) = self.flushed() else { return };
		v.with_window(|v, win| async move {
			let world = v.recorded();
			let Some(newest) = world.runs.last() else { return };
			let mut run = newest.id;
			if holds_readings(newest) {
				let text = "This collection will overwrite the latest Data Set.  Do you wish to Store or Discard the \
					latest Data Set?";
				match ask(&win, "Unsaved Data", text, &["Store", "Discard"], 0).await {
					Some(0) => run = None,
					Some(_) => {}
					None => return,
				}
			}
			if v.events().is_some() {
				if v.allows("collect") && !v.is_collecting() && !v.detached.get() {
					v.start_collection(run, None);
				}
				return;
			}
			let (Some(mut interval), Some(duration)) = v.timing() else {
				return;
			};
			let fastest = sensors::ready(|p| p.iter().map(|p| p.fastest()).fold(0.0, f64::max));
			if interval < fastest {
				interval = fastest;
				let text = "The defined sample rate cannot be supported. The sample rate will be adjusted to the \
					closest sample rate supported.";
				ask(&win, "Unsupported Collection Parameters", text, &["OK"], 0).await;
			}
			if let Some(fault) = collection_fault(Some(interval), Some(duration)) {
				ask(&win, "Collection Setup", &fault, &["OK"], 0).await;
				return;
			}
			// The sensor or the page may have gone while a box was open.
			if v.allows("collect") && !v.is_collecting() && !v.detached.get() {
				v.start_collection(run, Some((interval, duration)));
			}
		});
	}

	/// Starts a collection into `run`, or a new one: a reading at each interval for the duration, or events.
	fn start_collection(&self, run: Option<u32>, timing: Option<(f64, f64)>) {
		let sensors = self.recorded_sensors(|_| Vec::new());
		let mut edits = Vec::new();
		let world = self.recorded();
		if let Some((interval, duration)) = timing.filter(|t| world.interval.zip(world.duration) != Some(*t)) {
			edits.push(VernierEdit::Data(timing_texts(interval, duration)));
		}
		let base = timing.map_or_else(|| self.event_column(), |t| time(t.0));
		let total = timing.map_or(MAX_DATA_ROWS, |t| rows(t.0, t.1));
		let trigger = timing.and_then(|_| self.wait_for(total));
		let zero = trigger.as_ref().map_or(0, |t| t.1);
		let before = timing.map_or(0.0, |t| zero as f64 * t.0);
		edits.push(VernierEdit::Collect(Collection {
			run,
			base: base.clone(),
			at: Vec::new(),
			sensors: sensors.clone(),
			span: (-before, timing.map_or(EVENTS_SPAN, |t| t.1) - before),
		}));
		if stored_view(&self.page()) != GRAPH {
			edits.push(VernierEdit::SetView(GRAPH));
		}
		if !self.edits("Start Collection", edits) {
			return;
		}
		let Some(v) = self.current() else { return };
		let world = v.recorded();
		let run = run.filter(|_| world.runs.iter().any(|r| r.id == run));
		if let Some(run) = run.or(world.runs.last().and_then(|r| r.id)) {
			v.run_collection(run, (timing.map(|t| t.0), base), Vec::new(), total, sensors, trigger);
		}
	}

	fn run_collection(
		&self,
		run: u32,
		(interval, base): (Option<f64>, ColumnSpec),
		before: Vec<Option<f64>>,
		rows: usize,
		sensors: Vec<Recorded>,
		trigger: Option<(Wait, usize)>,
	) {
		let (wait, zero) = trigger.map_or((None, 0), |(w, zero)| (Some(w), zero));
		let tracks = sensors::restart(interval).into_iter().zip(sensors);
		let world = self.recorded();
		let held = world.runs.iter().find(|r| r.id == Some(run)).cloned();
		let start = (held, self.page.borrow().x_axis.clone());
		self.live.collecting.replace(Some(Collecting {
			run,
			interval,
			stored: before.len(),
			// A run that is extended ends.
			strip: world.strip && interval.is_some() && before.is_empty(),
			gone: 0,
			before,
			rows,
			base,
			tracks: tracks.map(|(probe, sensor)| Track { probe, sensor }).collect(),
			averaged: None,
			wait,
			first: 0,
			zero,
			start,
			timer: Some(self.follow()),
			shown: None,
			shown_rows: 0,
		}));
		self.show_collection();
		self.show(GRAPH);
		self.collection_changed();
	}

	fn follow(&self) -> glib::SourceId {
		let weak = Rc::downgrade(&self.0);
		glib::timeout_add_local(REFRESH, move || {
			let Some(v) = weak.upgrade().map(DataQuestView) else {
				return glib::ControlFlow::Break;
			};
			v.follow_collection();
			glib::ControlFlow::Continue
		})
	}

	/// The view goes away. When the page is only drawn again, its next view goes on with the collection; when another
	/// page shows, `flush` has stored it.
	pub(super) fn leave_collection(&self) {
		let Some(mut c) = self.live.collecting.take() else {
			return;
		};
		if let Some(timer) = c.timer.take() {
			timer.remove();
		}
		LEFT.replace(Some((self.tab.clone(), self.pane, c)));
		glib::idle_add_local_once(|| {
			if LEFT.take().is_some() {
				sensors::restart(None);
			}
		});
	}

	/// Goes on with the collection that the view before left.
	pub(super) fn resume_collection(&self) {
		let (world, page) = (self.recorded(), self.page.borrow().clone());
		let fits = |(tab, pane, c): &mut (WeakTab, PaneId, Collecting)| {
			c.is_held(&world, &page) && tab.is(&self.tab) && *pane == self.pane
		};
		let Some((.., mut c)) = LEFT.with_borrow_mut(|l| l.take_if(fits)) else {
			return;
		};
		c.timer = Some(self.follow());
		self.live.collecting.replace(Some(c));
		self.show_collection();
	}

	/// The view of this pane now: an edit draws a page with other applications again.
	pub(super) fn current(&self) -> Option<DataQuestView> {
		let same = |v: &DataQuestView| v.pane == self.pane && v.tab.is(&self.tab);
		sensors::views().into_iter().find(same)
	}

	/// Stores the cell that is typed now. Gives the view that shows after it.
	fn flushed(&self) -> Option<DataQuestView> {
		self.flush();
		self.current()
	}

	/// Makes the data the views show again.
	fn show_collection(&self) {
		let (world, page) = (self.recorded(), self.page.borrow().clone());
		if let Some(c) = self.live.collecting.borrow_mut().as_mut() {
			c.show(&world, &page);
		}
	}

	pub(super) fn follow_collection(&self) {
		let (new, over) = {
			let c = self.live.collecting.borrow();
			let Some(c) = c.as_ref() else { return };
			let read = c.gone + c.read(true);
			(read != c.shown_rows, !c.strip && read >= c.rows)
		};
		if over {
			self.stop_collection();
		} else if new {
			self.show_collection();
			self.fill_table();
			self.refresh_details();
			self.area.queue_draw();
		}
	}

	/// Ends a collection and stores it. Whether there was anything to store.
	fn stop_collection(&self) -> bool {
		self.store_collection();
		let Some(v) = self.current() else { return false };
		let read = v.end_collection();
		v.collection_changed();
		read > 0
	}

	/// Ends a collection as it is stored. Gives the rows it has read.
	pub(super) fn end_collection(&self) -> usize {
		let Some(c) = self.live.collecting.take() else { return 0 };
		let read = c.read(false);
		if let Some(timer) = c.timer {
			timer.remove();
		}
		sensors::restart(None);
		read
	}

	/// Puts what was read so far into the document.
	pub(super) fn store_collection(&self) {
		let read = {
			let mut c = self.live.collecting.borrow_mut();
			let Some(c) = c.as_mut() else { return };
			let rows = c.read(false);
			if c.gone + rows <= c.stored {
				return;
			}
			// The edit may hand the collection to another view, which must not store these rows again.
			c.stored = c.gone + rows;
			c.collection(rows)
		};
		self.edit(VernierEdit::Collect(read));
	}

	/// The document changed under a collection. Undo stores what was read and takes it back: the collection is over
	/// then, and Redo brings the readings again.
	pub(super) fn collection_reloaded(&self) {
		let (world, page) = (self.recorded(), self.page.borrow().clone());
		let Some(held) = self.with_collection(|c| c.is_held(&world, &page)) else {
			return;
		};
		if held {
			self.show_collection();
		} else {
			self.end_collection();
			let weak = Rc::downgrade(&self.0);
			glib::idle_add_local_once(move || {
				if let Some(v) = weak.upgrade().map(DataQuestView) {
					v.collection_changed();
				}
			});
		}
	}

	/// Keep Current Reading: one reading as a run of its own, or as the next event.
	pub(super) fn keep(&self) {
		if self.events().is_some() {
			self.keep_event();
			return;
		}
		let now: Vec<(u64, Option<f64>)> = sensors::numbers()
			.into_iter()
			.map(|p| (p, self.value(p, None)))
			.collect();
		let sensors = self.recorded_sensors(|p| now.iter().filter(|n| n.0 == p).map(|n| n.1).collect());
		let Some(v) = self.flushed() else { return };
		let world = v.recorded();
		let newest = world.runs.last().filter(|r| !holds_readings(r));
		v.edit(VernierEdit::Collect(Collection {
			run: newest.and_then(|r| r.id),
			base: time(1.0),
			at: vec![Some(0.0)],
			sensors,
			span: (0.0, 0.0),
		}));
	}

	/// The newest run with its times and its readings, when the sensors connected now can go on with it.
	fn extended(&self) -> Option<(u32, Vec<Option<f64>>, Vec<Recorded>)> {
		let world = self.recorded();
		let run = world.runs.last()?;
		let column = |id: Option<u32>| run.columns.iter().find(|c| c.id == id && id.is_some());
		let times = &run.columns.iter().find(|c| c.base)?.values;
		times.iter().flatten().next()?;
		let mut sensors = self.recorded_sensors(|_| Vec::new());
		// One more in the document is offline or there for its calibration, unless the run has readings of it.
		let recorded = |s: &Sensor| {
			let read = || column(s.column).is_some_and(|c| c.values.iter().any(Option::is_some));
			s.column.is_some() && (!(s.saved || s.offline) || read())
		};
		if times.len() >= MAX_DATA_ROWS
			|| sensors.len() > world.sensors.len()
			|| world.sensors[sensors.len()..].iter().any(recorded)
		{
			return None;
		}
		for (s, old) in sensors.iter_mut().zip(&world.sensors) {
			if s.spec.name != old.name || s.spec.unit != old.unit {
				return None;
			}
			s.values.clone_from(&column(old.column)?.values);
			s.values.resize(times.len(), None);
		}
		Some((run.id?, times.clone(), sensors))
	}

	/// Extend Collection: the newest run goes on for the duration set up, or a collection takes that much longer.
	pub(super) fn extend(&self) {
		let (Some(interval), Some(duration)) = self.timing() else {
			return;
		};
		if let Some(c) = self.live.collecting.borrow_mut().as_mut() {
			let interval = c.interval.unwrap_or(interval);
			c.rows = (c.rows + rows(interval, duration) - 1).min(MAX_DATA_ROWS);
			return;
		}
		let fastest = sensors::ready(|p| p.iter().map(|p| p.fastest()).fold(0.0, f64::max));
		let interval = interval.max(fastest);
		let Some(v) = self.flushed() else { return };
		if let Some((run, before, sensors)) = v.extended() {
			let rows = (before.len() + rows(interval, duration) - 1).min(MAX_DATA_ROWS);
			v.run_collection(run, (Some(interval), time(interval)), before, rows, sensors, None);
		}
	}

	/// What stands in the middle of graph `graph` while a collection waits for the user: the reading that would be kept.
	pub(super) fn waiting_text(&self, graph: usize) -> Option<String> {
		let (waits, probe) = self.with_collection(|c| {
			let probe = c.tracks.get(graph).filter(|_| c.interval.is_none());
			(c.wait.is_some(), probe.map(|t| t.probe))
		})?;
		if waits {
			return Some("Waiting for Trigger Event...".to_owned());
		}
		probe.map(|p| self.shown_reading(p))
	}

	/// What the meter of a sensor shows.
	fn shown_reading(&self, probe: u64) -> String {
		let value = self.value(probe, None);
		let spec = sensors::ready(|all| all.iter().find(|p| p.id == probe)?.spec());
		match (spec, value) {
			(Some(spec), Some(v)) => format!("{v:.*} {}", spec.precision, spec.unit),
			(Some(_), None) => "Waiting for Data...".to_owned(),
			(None, _) => String::new(),
		}
	}

	/// Set Up Sensors: units, Zero and Reverse of each sensor connected, or of the sensor `only`.
	pub(super) fn ask_sensors(&self, only: Option<u64>) {
		self.with_window(move |_, win| async move {
			let note = gtk::Label::builder().xalign(0.0).use_markup(true).build();
			note.set_markup(&format!(
				"{EXPERIMENTAL}\n<a href=\"{HOME_URL}/issues\">Report a problem or a success</a>"
			));
			let mut rows = vec![(String::new(), Input::Shown(note))];
			let shown: Vec<(u64, bool)> = sensors::ready(|all| {
				let mut shown = Vec::new();
				for p in all.into_iter().filter(|p| only.is_none_or(|id| id == p.id)) {
					let Some(about) = &p.about else { continue };
					let units: Vec<(&str, i32)> = about.pages.iter().map(|p| p.unit.as_str()).zip(0..).collect();
					let name = gtk::Label::builder().label(p.name()).xalign(0.0).build();
					name.add_css_class("heading");
					rows.push((String::new(), Input::Shown(name)));
					rows.push(pick("Measurement Units:", &units, p.unit as i32));
					if p.has_zero() {
						rows.push(check("Zero", p.zero.is_some()));
					}
					rows.push(check("Reverse", p.reversed));
					shown.push((p.id, p.has_zero()));
				}
				shown
			});
			let others = if only.is_none() { sensors::waiting() } else { Vec::new() };
			rows.extend(
				others
					.iter()
					.map(|(sensor, state)| (format!("{sensor}: {state}"), Input::Note)),
			);
			if rows.len() == 1 {
				rows.push(("No Devices Connected".to_owned(), Input::Note));
			}
			let Some(got) = form(&win, "Set Up Sensors", rows, |_| Ok(())).await else {
				return;
			};
			// Another window may have started one meanwhile: its column has one unit.
			if sensors::are_busy() {
				ask(&win, "Set Up Sensors", BUSY, &["OK"], 0).await;
				return;
			}
			let mut got = got.iter().skip(1);
			sensors::ready(|mut open| {
				for (id, zeroed) in shown {
					// Its name has a value too, an empty one.
					let unit = got.nth(1).and_then(|t| t.parse().ok());
					let zero = zeroed && got.next().is_some_and(|t| !t.is_empty());
					let reversed = got.next().is_some_and(|t| !t.is_empty());
					let Some(p) = open.iter_mut().find(|p| p.id == id) else {
						continue;
					};
					p.unit = unit.unwrap_or(p.unit);
					p.reversed = reversed;
					p.zero = if zero { p.zero.or(p.last) } else { None };
				}
			});
			sensors::views().iter().for_each(DataQuestView::sensors_changed);
		});
	}
}
