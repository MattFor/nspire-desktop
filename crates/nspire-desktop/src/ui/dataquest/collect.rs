//! The Experiment menu with a sensor on the computer: meters, Start and Stop Collection, Keep Current Reading, Extend
//! Collection and Set Up Sensors. The document gets the columns at the start and the readings at the end.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use nspire_doc::PaneId;
use nspire_doc::apps::{
	Collection, ColumnSpec, DataColumn, DataWorld, GRAPH, MAX_DATA_ROWS, METER, Recorded, Run, Vernier, VernierEdit,
	autoscale,
};

use super::dialogs::{check, collection_fault, pick, timing_texts};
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
struct Track {
	/// The sensor and its run of readings.
	probe: u64,
	sensor: Recorded,
}

/// A collection going on.
struct Collecting {
	/// The stamp of its run.
	run: u32,
	interval: f64,
	/// The times of the rows an extended run held.
	before: Vec<Option<f64>>,
	/// The rows it ends with.
	rows: usize,
	base: ColumnSpec,
	tracks: Vec<Track>,
	/// The rows the document holds.
	stored: usize,
	/// Makes the views follow; none while no view shows the collection.
	timer: Option<glib::SourceId>,
	/// The data and the page with what was read so far, and how many rows that is.
	shown: Option<(Rc<DataWorld>, Rc<Vernier>)>,
	shown_rows: usize,
}

/// A column that a collection fills.
fn is_recorded(c: &DataColumn) -> bool {
	!c.manual && c.formula.is_none()
}

/// Whether a run holds readings.
fn holds_readings(r: &Run) -> bool {
	r.columns.iter().any(|c| is_recorded(c) && !c.values.is_empty())
}

/// The rows of readings the run `id` holds.
fn stored_rows(world: &DataWorld, id: u32) -> Option<usize> {
	let run = world.runs.iter().find(|r| r.id == Some(id))?;
	let columns = run.columns.iter().filter(|c| is_recorded(c));
	Some(columns.map(|c| c.values.len()).max().unwrap_or(0))
}

/// The rows of a collection, which starts with a reading at 0.
fn rows(interval: f64, duration: f64) -> usize {
	// A little more than 0 for the 3.9999999 of 2 / 0.5. A document can hold any number.
	((duration / interval + 1e-6) as usize).min(MAX_DATA_ROWS - 1) + 1
}

thread_local! {
	/// A collection whose page is drawn again, with its tab and pane.
	static LEFT: RefCell<Option<(WeakTab, PaneId, Collecting)>> = const { RefCell::new(None) };
}

/// The column of the times.
fn time(interval: f64) -> ColumnSpec {
	let whole = |p: &usize| {
		let ticks = interval * 10_f64.powi(*p as i32);
		(ticks - ticks.round()).abs() < 1e-6
	};
	ColumnSpec {
		name: "Time".into(),
		short: "Time".into(),
		unit: "s".into(),
		precision: (0..4).find(whole).unwrap_or(4),
		..ColumnSpec::default()
	}
}

impl Collecting {
	/// When row `i` is read.
	fn at(&self, i: usize) -> f64 {
		let n = self.before.len();
		match self.before.iter().rev().flatten().next() {
			_ if i < n => self.before[i].unwrap_or(0.0),
			Some(last) => last + (i + 1 - n) as f64 * self.interval,
			None => i as f64 * self.interval,
		}
	}

	/// The rows every sensor has given, or any of them.
	fn read(&self, all: bool) -> usize {
		let lengths = self.tracks.iter().map(|t| t.sensor.values.len());
		if all { lengths.min() } else { lengths.max() }.unwrap_or(0)
	}

	fn add(&mut self, probe: u64, index: u64, value: Option<f64>) {
		let row = usize::try_from(index).map_or(usize::MAX, |i| i.saturating_add(self.before.len()));
		let Some(t) = self.tracks.iter_mut().find(|t| t.probe == probe) else {
			return;
		};
		let values = &mut t.sensor.values;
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
		Collection {
			run: Some(self.run),
			base: self.base.clone(),
			at: (0..rows).map(|i| Some(self.at(i))).collect(),
			sensors: self.tracks.iter().map(cut).collect(),
			duration: self.at(self.rows - 1),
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
					None if column.base => &c.at,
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
				&& let Some((range, ticks)) = grown(axis.range, &mut std::iter::once(c.duration))
			{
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
		self.shown_rows = rows;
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

	/// Whether a sensor is ready for a time based collection.
	fn is_ready(&self) -> bool {
		let connected = sensors::ready(|p| !p.is_empty());
		connected && self.recorded().mode.unwrap_or(1) == 1 && !self.is_playing() && !sensors::are_busy()
	}

	/// Whether the menu offers `command`; `None` for one that is not about sensors.
	pub(super) fn sensor_command(&self, command: &str) -> Option<bool> {
		let collecting = self.is_collecting();
		match command {
			"collect" => Some(collecting || self.is_ready()),
			"keep" => Some(self.is_ready() && sensors::ready(|p| p.iter().all(|p| p.last.is_some()))),
			"extend" if collecting => {
				let c = self.live.collecting.borrow();
				Some(c.as_ref().is_some_and(|c| c.rows < MAX_DATA_ROWS))
			}
			"extend" => Some(self.is_ready() && self.extended().is_some()),
			"sensors" => Some(!sensors::are_busy()),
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
		let connected = sensors::ready(|p| !p.is_empty());
		self.start.set_tooltip_text((!connected).then_some(NEEDS_SENSOR));
	}

	/// A reading of a sensor.
	pub(super) fn reading(&self, probe: u64, index: u64, value: Option<f64>) {
		if let Some(c) = self.live.collecting.borrow_mut().as_mut() {
			c.add(probe, index, value);
		}
		let meters = self.live.meters.borrow();
		if let Some((_, l)) = meters.iter().find(|m| m.0 == probe) {
			l.set_text(&shown_reading(probe));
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
			let reading = label(&shown_reading(*id), "dataquest-meter-unit");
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
				v.start_collection(run, interval, duration);
			}
		});
	}

	fn start_collection(&self, run: Option<u32>, interval: f64, duration: f64) {
		let sensors: Vec<Recorded> = sensors::ready(|p| p.iter().filter_map(|p| p.recorded()).collect());
		let mut edits = Vec::new();
		let world = self.recorded();
		if (world.interval, world.duration) != (Some(interval), Some(duration)) {
			edits.push(VernierEdit::Data(timing_texts(interval, duration)));
		}
		edits.push(VernierEdit::Collect(Collection {
			run,
			base: time(interval),
			at: Vec::new(),
			sensors: sensors.clone(),
			duration,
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
			v.run_collection(run, interval, Vec::new(), rows(interval, duration), sensors);
		}
	}

	fn run_collection(&self, run: u32, interval: f64, before: Vec<Option<f64>>, rows: usize, sensors: Vec<Recorded>) {
		let tracks = sensors::restart(Some(interval)).into_iter().zip(sensors);
		self.live.collecting.replace(Some(Collecting {
			run,
			interval,
			stored: before.len(),
			before,
			rows,
			base: time(interval),
			tracks: tracks.map(|(probe, sensor)| Track { probe, sensor }).collect(),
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
		let world = self.recorded();
		let fits = |(tab, pane, c): &mut (WeakTab, PaneId, Collecting)| {
			let holds = stored_rows(&world, c.run).is_some_and(|rows| rows >= c.stored);
			holds && tab.is(&self.tab) && *pane == self.pane
		};
		let Some((.., mut c)) = LEFT.with_borrow_mut(|l| l.take_if(fits)) else {
			return;
		};
		c.timer = Some(self.follow());
		self.live.collecting.replace(Some(c));
		self.show_collection();
	}

	/// The view of this pane now: an edit draws a page with other applications again.
	fn current(&self) -> Option<DataQuestView> {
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

	fn follow_collection(&self) {
		let (new, over) = {
			let c = self.live.collecting.borrow();
			let Some(c) = c.as_ref() else { return };
			let rows = c.read(true);
			(rows != c.shown_rows, rows >= c.rows)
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
			if rows <= c.stored {
				return;
			}
			// The edit may hand the collection to another view, which must not store these rows again.
			c.stored = rows;
			c.collection(rows)
		};
		self.edit(VernierEdit::Collect(read));
	}

	/// The document changed under a collection. Undo stores what was read and takes it back: the collection is over
	/// then, and Redo brings the readings again.
	pub(super) fn collection_reloaded(&self) {
		let going = self.live.collecting.borrow().as_ref().map(|c| (c.run, c.stored));
		let Some((run, stored)) = going else { return };
		if stored_rows(&self.recorded(), run).is_some_and(|rows| rows >= stored) {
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

	/// Keep Current Reading: one reading as a run of its own.
	pub(super) fn keep(&self) {
		let read = |p: &sensors::Probe| {
			let value = p.last.and_then(|v| p.value(v));
			let mut r = p.recorded()?;
			r.values = vec![value];
			Some(r)
		};
		let sensors: Vec<Recorded> = sensors::ready(|p| p.iter().filter_map(|p| read(p)).collect());
		let Some(v) = self.flushed() else { return };
		let world = v.recorded();
		let newest = world.runs.last().filter(|r| !holds_readings(r));
		v.edit(VernierEdit::Collect(Collection {
			run: newest.and_then(|r| r.id),
			base: time(1.0),
			at: vec![Some(0.0)],
			sensors,
			duration: 0.0,
		}));
	}

	/// The newest run with its times and its readings, when the sensors connected now can go on with it.
	fn extended(&self) -> Option<(u32, Vec<Option<f64>>, Vec<Recorded>)> {
		let world = self.recorded();
		let run = world.runs.last()?;
		let column = |id: Option<u32>| run.columns.iter().find(|c| c.id == id && id.is_some());
		let times = &run.columns.iter().find(|c| c.base)?.values;
		times.iter().flatten().next()?;
		let mut sensors: Vec<Recorded> = sensors::ready(|p| p.iter().filter_map(|p| p.recorded()).collect());
		if times.len() >= MAX_DATA_ROWS || sensors.len() != world.sensors.len() {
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
			c.rows = (c.rows + rows(c.interval, duration) - 1).min(MAX_DATA_ROWS);
			return;
		}
		let fastest = sensors::ready(|p| p.iter().map(|p| p.fastest()).fold(0.0, f64::max));
		let interval = interval.max(fastest);
		let Some(v) = self.flushed() else { return };
		if let Some((run, before, sensors)) = v.extended() {
			let rows = (before.len() + rows(interval, duration) - 1).min(MAX_DATA_ROWS);
			v.run_collection(run, interval, before, rows, sensors);
		}
	}

	/// Set Up Sensors: units, Zero and Reverse of each sensor connected.
	pub(super) fn ask_sensors(&self) {
		self.with_window(|_, win| async move {
			let note = gtk::Label::builder().xalign(0.0).use_markup(true).build();
			note.set_markup(&format!(
				"{EXPERIMENTAL}\n<a href=\"{HOME_URL}/issues\">Report a problem or a success</a>"
			));
			let mut rows = vec![(String::new(), Input::Shown(note))];
			let shown: Vec<(u64, bool)> = sensors::ready(|all| {
				let mut shown = Vec::new();
				for p in all {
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
			for (sensor, state) in sensors::waiting() {
				rows.push((format!("{sensor}: {state}"), Input::Note));
			}
			if rows.len() == 1 {
				rows.push(("No Devices Connected".to_owned(), Input::Note));
			}
			let Some(got) = form(&win, "Set Up Sensors", rows, |_| Ok(())).await else {
				return;
			};
			// Another window may have started one meanwhile: its column has one unit.
			if sensors::are_busy() {
				let text = "The sensors stay as they are while a collection goes on.";
				ask(&win, "Set Up Sensors", text, &["OK"], 0).await;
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

/// What the meter of a sensor shows.
fn shown_reading(probe: u64) -> String {
	sensors::ready(|all| {
		let p = all.iter().find(|p| p.id == probe)?;
		let spec = p.spec()?;
		let value = p.last.and_then(|v| p.value(v));
		Some(match value {
			Some(v) => format!("{v:.*} {}", spec.precision, spec.unit),
			None => "Waiting for Data...".to_owned(),
		})
	})
	.unwrap_or_default()
}
