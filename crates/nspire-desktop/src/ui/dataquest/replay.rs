//! Experiment ▸ Replay: a recorded run plays back as if it were being collected.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;
use nspire_doc::apps::{DataWorld, Replay, Run, VernierEdit};

use super::DataQuestView;
use super::dialogs::{check, number, pick, plain_entry};
use crate::ui::wizards::form;

/// TI's messages **[TI]**.
const NOT_A_NUMBER: &str = "The Playback Rate must be a number.  Please re-type.";
const NOT_POSITIVE: &str = "Number must be greater than 0.  Please re-type.";

/// A playback going on.
pub struct Playback {
	/// The place of its run.
	run: usize,
	/// When each row comes, in seconds from the first at rate 1.
	due: Vec<f64>,
	/// The rows shown.
	shown: usize,
	/// Seconds played until `since`, at rate 1.
	played: f64,
	/// When it last went on; `None` while it is paused.
	since: Option<Instant>,
	rate: f64,
	repeat: bool,
	timer: glib::SourceId,
	/// The data as far as it has played.
	world: Rc<DataWorld>,
}

/// The place of the run Replay plays: the newest with data, or the one picked.
fn played_run(world: &DataWorld) -> Option<usize> {
	let holds = |r: &Run| r.columns.iter().any(|c| !c.values.is_empty());
	if world.replay.newest {
		return world.runs.iter().rposition(holds);
	}
	world.runs.iter().position(|r| r.id == world.replay.run && holds(r))
}

/// When each row of `run` comes: the base column counts seconds; without one a row comes each second.
fn due(run: &Run, base: Option<u32>) -> Vec<f64> {
	let rows = run.columns.iter().map(|c| c.values.len()).max().unwrap_or(0);
	let Some(c) = run.columns.iter().find(|c| c.id.is_some() && c.id == base) else {
		return (0..rows).map(|i| i as f64).collect();
	};
	let (mut at, mut last) = (0.0, None);
	(0..rows)
		.map(|i| {
			if let Some(v) = c.values.get(i).copied().flatten() {
				// A column that also falls still plays forward.
				at += last.map_or(0.0, |l: f64| (v - l).abs());
				last = Some(v);
			}
			at
		})
		.collect()
}

/// `world` with only the first `rows` rows of run `run`; nothing is typed into it.
fn cut(world: &DataWorld, run: usize, rows: usize) -> DataWorld {
	let mut w = world.clone();
	for (i, r) in w.runs.iter_mut().enumerate() {
		for c in &mut r.columns {
			c.manual = false;
			if i == run {
				c.values.truncate(rows);
				c.struck.truncate(rows);
			}
		}
	}
	w
}

impl Playback {
	fn position(&self) -> f64 {
		self.played + self.since.map_or(0.0, |s| s.elapsed().as_secs_f64() * self.rate)
	}

	fn rows_due(&self) -> usize {
		let at = self.position();
		self.due.partition_point(|d| *d <= at)
	}

	/// The last row shows as long as the others do on average.
	fn is_over(&self) -> bool {
		let last = self.due.last().copied().unwrap_or(0.0);
		let pause = if self.due.len() > 1 && last > 0.0 {
			last / (self.due.len() - 1) as f64
		} else {
			1.0
		};
		self.position() >= last + pause
	}
}

impl DataQuestView {
	/// Whether Start Playback has something to play.
	pub(super) fn can_play(&self) -> bool {
		played_run(&self.recorded()).is_some()
	}

	/// Whether a run plays back, paused or not.
	pub fn is_playing(&self) -> bool {
		self.playback.borrow().is_some()
	}

	/// Whether the playback waits for Resume or Advance One.
	pub fn is_paused(&self) -> bool {
		self.playback.borrow().as_ref().is_some_and(|p| p.since.is_none())
	}

	/// The place of the run that plays back.
	pub(super) fn playing_run(&self) -> Option<usize> {
		self.playback.borrow().as_ref().map(|p| p.run)
	}

	/// The data the views show while a run plays back.
	pub(super) fn played_world(&self) -> Option<Rc<DataWorld>> {
		self.playback.borrow().as_ref().map(|p| p.world.clone())
	}

	/// The readings a meter shows while a run plays back: the last ones of the columns named `name`.
	pub(super) fn played_reading(&self, name: &str) -> Option<String> {
		let p = self.playback.borrow();
		let p = p.as_ref()?;
		let c = p.world.runs.get(p.run)?.columns.iter().find(|c| c.name == name)?;
		c.values.iter().rev().flatten().next().map(|v| c.show(*v))
	}

	/// Start Playback, and Stop Playback while one goes on.
	pub(super) fn play(&self) {
		if self.is_playing() {
			self.stop_playback();
			return;
		}
		let world = self.recorded();
		let Some(run) = played_run(&world) else { return };
		let weak = Rc::downgrade(&self.0);
		let timer = glib::timeout_add_local(Duration::from_millis(40), move || {
			let Some(v) = weak.upgrade().map(DataQuestView) else {
				return glib::ControlFlow::Break;
			};
			v.tick();
			glib::ControlFlow::Continue
		});
		self.playback.replace(Some(Playback {
			run,
			due: due(&world.runs[run], world.replay.base),
			shown: 1,
			played: 0.0,
			since: Some(Instant::now()),
			rate: world.replay.rate,
			repeat: world.replay.repeat,
			timer,
			world: Rc::new(cut(&world, run, 1)),
		}));
		self.data_changed();
		self.menu_changed();
	}

	/// Ends the playback: the views show all data again.
	pub(super) fn stop_playback(&self) {
		let Some(p) = self.playback.take() else { return };
		p.timer.remove();
		if !self.detached.get() {
			self.data_changed();
			self.menu_changed();
		}
	}

	/// Pause and Resume.
	pub(super) fn pause(&self) {
		if let Some(p) = self.playback.borrow_mut().as_mut() {
			p.played = p.position();
			p.since = p.since.is_none().then(Instant::now);
		}
		self.menu_changed();
	}

	/// Advance One: the next row of a paused playback.
	pub(super) fn advance(&self) {
		let next = {
			let mut p = self.playback.borrow_mut();
			let Some(p) = p.as_mut() else { return };
			let next = p.due.get(p.shown).copied();
			p.played = next.unwrap_or(p.played);
			next.map(|_| p.rows_due().max(p.shown + 1))
		};
		if let Some(rows) = next {
			self.show_rows(rows);
		}
	}

	fn tick(&self) {
		let (rows, over, repeat) = {
			let p = self.playback.borrow();
			let Some(p) = p.as_ref().filter(|p| p.since.is_some()) else {
				return;
			};
			(p.rows_due().max(1), p.is_over(), p.repeat)
		};
		if over && !repeat {
			self.stop_playback();
			return;
		}
		if over {
			if let Some(p) = self.playback.borrow_mut().as_mut() {
				p.played = 0.0;
				p.since = Some(Instant::now());
			}
			self.show_rows(1);
			return;
		}
		self.show_rows(rows);
	}

	fn show_rows(&self, rows: usize) {
		{
			let mut p = self.playback.borrow_mut();
			let Some(p) = p.as_mut().filter(|p| p.shown != rows) else {
				return;
			};
			p.shown = rows;
			p.world = Rc::new(cut(&self.recorded(), p.run, rows));
		}
		self.data_changed();
	}

	/// Replay ▸ Playback Rate.
	pub(super) fn ask_rate(&self) {
		self.with_window(|v, win| async move {
			let rate = v.recorded().replay.rate;
			let rows = vec![plain_entry("Playback Rate:", &super::analysis::plain(rate))];
			if let Some(got) = form(&win, "Playback Rate", rows, |t| rate_fault(&t[0])).await {
				v.set_replay(&Replay {
					rate: number(&got[0]).unwrap_or(rate),
					..v.recorded().replay.clone()
				});
			}
		});
	}

	/// Replay ▸ Advanced Settings: the run, the column that times it, the rate and Repeat.
	pub(super) fn ask_replay(&self) {
		self.with_window(|v, win| async move {
			let world = v.recorded();
			let now = &world.replay;
			let id = |id: Option<u32>| id.and_then(|i| i32::try_from(i).ok()).unwrap_or(0);
			let mut runs = vec![("Most current", 0)];
			runs.extend(world.runs.iter().map(|r| (r.name.as_str(), id(r.id))));
			// A column stands for the one of that name in the run played.
			let names = v.column_names();
			let mut columns = vec![("Row Numbers", 0)];
			columns.extend(names.iter().zip(1..).map(|(n, i)| (n.as_str(), i)));
			let base = now.base.and_then(|b| Some(world.column(b)?.1.name.clone()));
			let base = names.iter().position(|n| Some(n) == base.as_ref()).map_or(0, |i| i + 1);
			let rows = vec![
				pick("Data Set:", &runs, if now.newest { 0 } else { id(now.run) }),
				pick("Base Column:", &columns, base as i32),
				plain_entry("Playback Rate:", &super::analysis::plain(now.rate)),
				check("Repeat", now.repeat),
			];
			let Some(got) = form(&win, "Advanced Replay Settings", rows, |t| rate_fault(&t[2])).await else {
				return;
			};
			let run: u32 = got[0].parse().unwrap_or(0);
			let newest = run == 0;
			let place = if newest {
				played_run(&world).or(world.runs.len().checked_sub(1))
			} else {
				world.runs.iter().position(|r| r.id == Some(run))
			};
			let played = place.and_then(|i| world.runs.get(i));
			let name = got[1].parse().ok().and_then(|i: usize| names.get(i.checked_sub(1)?));
			let base = name.and_then(|n| played?.columns.iter().find(|c| c.name == *n)?.id);
			v.set_replay(&Replay {
				run: played.and_then(|r| r.id),
				newest,
				base,
				repeat: !got[3].is_empty(),
				rate: number(&got[2]).unwrap_or(1.0),
			});
		});
	}

	fn set_replay(&self, r: &Replay) {
		let texts = [
			("replay_datasetid", r.run.unwrap_or(0).to_string()),
			("replay_basecolumnid", r.base.unwrap_or(0).to_string()),
			("replay_repeat", u8::from(r.repeat).to_string()),
			("replay_most_current", u8::from(r.newest).to_string()),
			("replay_playback_rate", format!("{:.9}", r.rate)),
		];
		let texts = texts.map(|(name, text)| (format!("dataWorld/{name}"), text));
		self.edit(VernierEdit::Data(texts.to_vec()));
		if let Some(p) = self.playback.borrow_mut().as_mut() {
			p.played = p.position();
			p.since = p.since.map(|_| Instant::now());
			(p.rate, p.repeat) = (r.rate, r.repeat);
		}
	}
}

fn rate_fault(text: &str) -> Result<(), (&'static str, String)> {
	match number(text) {
		None => Err(("Playback Rate", NOT_A_NUMBER.into())),
		Some(r) if r <= 0.0 => Err(("Playback Rate", NOT_POSITIVE.into())),
		Some(_) => Ok(()),
	}
}

#[cfg(test)]
mod tests {
	use nspire_doc::apps::DataColumn;

	use super::*;

	fn run(id: u32, values: &[Option<f64>]) -> Run {
		Run {
			id: Some(id),
			columns: vec![DataColumn {
				id: Some(id + 1),
				values: values.to_vec(),
				manual: true,
				..DataColumn::default()
			}],
			..Run::default()
		}
	}

	#[test]
	fn rows_come_at_the_times_of_the_base_column() {
		let r = run(1, &[Some(2.0), Some(2.5), None, Some(2.0)]);
		assert_eq!(due(&r, Some(2)), [0.0, 0.5, 0.5, 1.0]);
		assert_eq!(due(&r, None), [0.0, 1.0, 2.0, 3.0]);
		// A column that is gone counts rows.
		assert_eq!(due(&r, Some(9)), [0.0, 1.0, 2.0, 3.0]);
	}

	#[test]
	fn the_newest_run_with_data_plays() {
		let mut world = DataWorld {
			runs: vec![run(1, &[Some(1.0)]), run(3, &[Some(1.0), Some(2.0)]), run(5, &[])],
			..DataWorld::default()
		};
		world.replay.newest = true;
		assert_eq!(played_run(&world), Some(1));
		world.replay = Replay {
			run: Some(1),
			..Replay::default()
		};
		assert_eq!(played_run(&world), Some(0));
		world.replay.run = Some(5);
		assert_eq!(played_run(&world), None);
		let part = cut(&world, 1, 1);
		assert_eq!(part.runs[1].columns[0].values, [Some(1.0)]);
		assert!(!part.runs[0].columns[0].manual && part.runs[0].columns[0].values.len() == 1);
	}
}
