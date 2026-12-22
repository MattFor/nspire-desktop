//! Collection Mode ▸ Events With Entry and Selected Events: Keep Current Reading takes each row of the run by hand.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use nspire_doc::apps::{ColumnSpec, DataColumn, EVENTS_WITH_ENTRY, SELECTED_EVENTS, TIME_BASED, VernierEdit};

use super::collect::{Track, holds_readings, is_recorded, time};
use super::columns::name_fault;
use super::dialogs::{NOT_A_NUMBER, check, number, plain_entry};
use super::{DataQuestView, label};
use crate::ui::dialogs::{add_escape, ask, close_window};
use crate::ui::wizards::{Input, form};

/// Seconds of Average over 10 s.
const AVERAGED: u32 = 10;

/// The title of a box about a value that cannot be **[TI]**.
pub(super) const WARNING: &str = "Warning";

/// A reading of each sensor, by its number.
type Readings = Vec<(u64, Option<f64>)>;

/// The digits after the point that show `v`, at most four.
pub(super) fn decimals(v: f64) -> usize {
	let whole = |p: &usize| {
		let ticks = v * 10_f64.powi(*p as i32);
		(ticks - ticks.round()).abs() < 1e-6
	};
	(0..4).find(whole).unwrap_or(4)
}

impl DataQuestView {
	/// The events mode the problem is in.
	pub(super) fn events(&self) -> Option<u32> {
		let mode = self.recorded().mode;
		mode.filter(|m| matches!(*m, EVENTS_WITH_ENTRY | SELECTED_EVENTS))
	}

	/// The column of the events, with TI's name for it while there is none **[TI]**.
	pub(super) fn event_column(&self) -> ColumnSpec {
		let world = self.recorded();
		let newest = world.runs.last();
		let own = newest.and_then(|r| r.columns.iter().find(|c| c.base && is_recorded(c)));
		let new = || ColumnSpec {
			name: "Events".into(),
			short: "Events".into(),
			..ColumnSpec::default()
		};
		own.filter(|_| self.events().is_some())
			.map_or_else(new, DataColumn::spec)
	}

	/// Collection Mode ▸ Time Based, Events With Entry and Selected Events, and Collection Setup of the last two. The
	/// runs of a problem have one column of times or events, so another mode starts without data, as in TI.
	pub(super) fn ask_mode(&self, mode: u32) {
		self.with_window(move |v, win| async move {
			let world = v.recorded();
			let changed = world.mode.unwrap_or(TIME_BASED) != mode;
			let mut edits = Vec::new();
			if changed && world.runs.iter().any(holds_readings) {
				let text = "You have changed the mode and have unsaved data.  You can Discard the data and continue or \
					Cancel this action and save the Document or move to a new problem.";
				if ask(&win, "Unsaved Data", text, &["Discard", "Cancel"], 1).await != Some(0) {
					return;
				}
				edits.push(VernierEdit::NewExperiment);
			}
			let (base, average) = if mode == TIME_BASED {
				if !changed {
					return;
				}
				(time(world.interval.unwrap_or(1.0)), false)
			} else {
				let title = match mode {
					EVENTS_WITH_ENTRY => "Events With Entry Setup",
					_ => "Selected Events Setup",
				};
				let old = v.event_column();
				let rows = vec![
					plain_entry("Name:", &old.name),
					plain_entry("Units:", &old.unit),
					check("Average over 10 s", world.average && !changed),
				];
				let taken: Vec<String> = match edits.is_empty() {
					true => {
						let columns = world.runs.iter().flat_map(|r| &r.columns);
						let others = columns.filter(|c| !(c.base && is_recorded(c)));
						others.map(|c| c.name.clone()).collect()
					}
					// The columns of a new experiment.
					false => ["x", "y"].map(String::from).to_vec(),
				};
				let checked = move |t: &[String]| match name_fault(&t[0], taken.iter().map(String::as_str)) {
					Some(fault) => Err((WARNING, fault)),
					None => Ok(()),
				};
				let Some(got) = form(&win, title, rows, checked).await else {
					return;
				};
				let name = got[0].trim().to_owned();
				let base = ColumnSpec {
					short: name.clone(),
					name,
					unit: got[1].trim().to_owned(),
					..old
				};
				(base, !got[2].is_empty())
			};
			edits.push(VernierEdit::SetMode { mode, base, average });
			v.edits("Collection Mode", edits);
		});
	}

	/// Keep Current Reading while the run takes events: the reading of this moment, or the mean of the next ten
	/// seconds, is its next row.
	pub(super) fn keep_event(&self) {
		let going = self.with_collection(|c| (c.run, c.tracks.iter().map(|t| t.probe).collect::<Vec<u64>>()));
		let Some((run, probes)) = going else { return };
		let now: Readings = probes.into_iter().map(|p| (p, self.value(p, None))).collect();
		let world = self.recorded();
		let asks = world.mode == Some(EVENTS_WITH_ENTRY);
		if !asks && !world.average {
			self.add_event(run, None, &now);
			return;
		}
		self.with_window(move |v, win| async move {
			let mut at = None;
			if asks {
				at = v.ask_value(&win).await;
				if at.is_none() {
					return;
				}
			}
			let read = if world.average {
				v.averaged(&win).await
			} else {
				Some(now)
			};
			if let Some((v, read)) = v.current().zip(read) {
				v.add_event(run, at, &read);
			}
		});
	}

	/// The value an event belongs to.
	async fn ask_value(&self, win: &gtk::Window) -> Option<f64> {
		const TITLE: &str = "Events with Entry";
		let column = self.event_column();
		let mut rows = vec![plain_entry("Enter Value:", "")];
		if let Some(last) = self.with_collection(|c| c.before.last().copied().flatten()).flatten() {
			let text = format!("{last:.*} {}", decimals(last), column.unit);
			rows.push(("Previous Value:".to_owned(), Input::Shown(label(text.trim_end(), ""))));
		}
		let checked = |t: &[String]| {
			let blank = "Value cannot be blank.  Please type something or Cancel the measurement.";
			match number(&t[0]) {
				Some(_) => Ok(()),
				None if t[0].trim().is_empty() => Err((WARNING, blank.to_owned())),
				None => Err((WARNING, NOT_A_NUMBER.to_owned())),
			}
		};
		number(&form(win, TITLE, rows, checked).await?[0])
	}

	/// The mean of what each sensor gives in the next ten seconds; none when the user cancels it or the collection ends.
	async fn averaged(&self, win: &gtk::Window) -> Option<Readings> {
		let left = |s: u32| format!("Seconds remaining: {s}");
		let count = label(&left(AVERAGED), "");
		let cancel = gtk::Button::with_label("Cancel");
		cancel.set_halign(gtk::Align::End);
		cancel.connect_clicked(close_window);
		let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
		body.set_margin_top(18);
		body.set_margin_bottom(12);
		body.set_margin_start(18);
		body.set_margin_end(18);
		body.append(&label("Averaging over 10 seconds.", ""));
		body.append(&count);
		body.append(&cancel);
		let w = gtk::Window::builder()
			.title("Averaging")
			.transient_for(win)
			.modal(true)
			.resizable(false)
			.child(&body)
			.build();
		let open = Rc::new(Cell::new(true));
		let shut = open.clone();
		w.connect_close_request(move |_| {
			shut.set(false);
			glib::Propagation::Proceed
		});
		add_escape(&w);
		w.present();
		self.with_collection(|c| c.averaged = Some(Vec::new()));
		for s in (0..AVERAGED).rev() {
			glib::timeout_future_seconds(1).await;
			// The page may be drawn again meanwhile.
			let goes_on = self.current().is_some_and(|v| v.is_collecting());
			if !open.get() || !goes_on {
				break;
			}
			count.set_text(&left(s));
			if s == 0 {
				let v = self.current()?;
				let read = v.with_collection(|c| {
					let all = c.averaged.take().unwrap_or_default();
					let mean = |t: &Track| {
						let own: Vec<f64> = all.iter().filter(|r| r.0 == t.probe).map(|r| r.1).collect();
						let mean = own.iter().sum::<f64>() / own.len() as f64;
						(t.probe, Some(mean).filter(|m| m.is_finite()))
					};
					c.tracks.iter().map(mean).collect()
				});
				w.close();
				return read;
			}
		}
		if let Some(v) = self.current() {
			v.with_collection(|c| c.averaged = None);
		}
		w.close();
		None
	}

	/// Adds a row to the run `run`: `at` was typed, else the events are numbered.
	fn add_event(&self, run: u32, at: Option<f64>, read: &Readings) {
		self.with_collection(|c| {
			if c.run != run || c.before.len() >= c.rows {
				return;
			}
			let at = at.unwrap_or(c.before.len() as f64 + 1.0);
			c.base.precision = c.base.precision.max(decimals(at));
			c.before.push(Some(at));
			for t in &mut c.tracks {
				let value = read.iter().find(|r| r.0 == t.probe).and_then(|r| r.1);
				t.sensor.values.push(value);
			}
		});
		self.follow_collection();
	}
}
