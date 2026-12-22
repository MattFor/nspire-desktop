//! GUI cases for Collection Mode ▸ Events With Entry and Selected Events, with simulated sensors.

use gtk::prelude::*;
use nspire_doc::apps::METER;

use super::sensors::{values, with_sensors};
use super::{Ctx, Test, check, set_fields, world};
use crate::common::texts;

pub const TESTS: &[(&str, Test)] = &[
	("events_with_entry", events_with_entry),
	("events_selected", events_selected),
];

const NAME: &str = "Simulated Position";

/// Events With Entry: the setup names the column, each Keep Current Reading asks for its value, and Stop Collection
/// stores the rows. Time Based then asks before it clears them, and Undo brings them back.
fn events_with_entry(c: &Ctx) -> Result<(), String> {
	with_sensors(c, "zzevents-entry.tns", "motion", |t, v| {
		let w = &c.w;
		let run = |command: &str| w.activate_with("dataquest-menu", command);
		let now = || world(&t.doc.borrow());
		run("mode-entry");
		c.h.dialog("Events With Entry Setup", 20)?;
		c.h.shot("events-setup.png")?;
		set_fields(c, "Events With Entry Setup", &[("Name:", "y"), ("Units:", "mL")])?;
		let fault = c.h.answer("Warning", "OK")?;
		check(fault.contains("already used"), || fault.clone())?;
		set_fields(c, "Events With Entry Setup", &[("Name:", "Volume")])?;
		c.wait("the mode", || now().mode == Some(2))?;
		let names: Vec<String> = now().runs[0].columns.iter().map(|c| c.name.clone()).collect();
		check(names == ["Volume", "x", "y"], || format!("{names:?}"))?;
		let side = || texts(v.root.upcast_ref()).join("\n");
		check(
			side().contains("Events with Entry\nEvent Name\nVolume") && !side().contains("Duration"),
			side,
		)?;
		check(
			v.keep.is_visible() && !v.keep.is_sensitive() && v.allows("collection-setup"),
			|| "Keep Current Reading before the start".into(),
		)?;

		v.start.emit_clicked();
		c.wait("collecting", || v.is_collecting() && v.keep.is_sensitive())?;
		for (typed, previous) in [("5", None), ("-2.5", Some("5 mL")), ("10", Some("-2.5 mL"))] {
			v.keep.emit_clicked();
			let (_, text) = c.h.dialog("Events with Entry", 20)?;
			check(
				previous.is_none_or(|p| text.contains(p)) && text.contains("Previous") == previous.is_some(),
				|| format!("{previous:?}: {text}"),
			)?;
			c.h.shot("events-value.png")?;
			set_fields(c, "Events with Entry", &[("Enter Value:", typed)])?;
		}
		c.wait("three points", || {
			v.traces(0).first().is_some_and(|t| t.points().len() == 3)
		})?;
		check(!v.allows("extend") && !v.allows("mode-time"), || {
			"what events allow".into()
		})?;
		c.h.shot("events-collecting.png")?;
		// Cancel keeps nothing.
		v.keep.emit_clicked();
		c.h.answer("Events with Entry", "Cancel")?;
		v.start.emit_clicked();
		c.wait("stopped", || !v.is_collecting())?;
		let kept = |at: &[Option<f64>]| {
			let run = &now().runs[0];
			let read = values(run, NAME);
			values(run, "Volume") == at
				&& read.len() == at.len()
				&& read.iter().flatten().all(|v| (0.6..1.4).contains(v))
		};
		let all = [Some(5.0), Some(-2.5), Some(10.0)];
		check(kept(&all), || format!("{:?}", now().runs[0]))?;
		run("table");
		c.h.shot("events-table.png")?;

		run("mode-time");
		c.h.answer("Unsaved Data", "Cancel")?;
		check(kept(&all) && now().mode == Some(2), || "Cancel keeps the events".into())?;
		run("mode-time");
		c.h.answer("Unsaved Data", "Discard")?;
		c.wait("a new experiment", || now().mode == Some(1) && v.view() == METER)?;
		check(!v.keep.is_visible() && v.start.is_sensitive(), || {
			"Time Based again".into()
		})?;
		w.activate("undo");
		c.wait("the events again", || kept(&all) && now().mode == Some(2))
	})
}

/// Selected Events numbers the rows. With Average over 10 s a box counts down, and Cancel in it keeps nothing.
fn events_selected(c: &Ctx) -> Result<(), String> {
	with_sensors(c, "zzevents-selected.tns", "motion,temperature", |t, v| {
		let w = &c.w;
		let now = || world(&t.doc.borrow());
		// A sensor that was unplugged a moment ago is left alone for some seconds.
		c.wait("both sensors", || {
			let meter = texts(v.stack.upcast_ref()).join("\n");
			meter.contains(NAME) && meter.contains("°C") && !meter.contains("Waiting")
		})?;
		w.activate_with("dataquest-menu", "mode-selected");
		c.h.answer("Selected Events Setup", "OK")?;
		c.wait("the mode", || now().mode == Some(3) && !now().average)?;
		v.start.emit_clicked();
		for n in 1..=2 {
			c.wait("collecting", || v.is_collecting() && v.keep.is_sensitive())?;
			v.keep.emit_clicked();
			c.wait("a point", || v.traces(0).first().is_some_and(|t| t.points().len() == n))?;
		}
		// Saving in between stores the events so far, and the collection goes on.
		let saved = nspire_doc::Document::open(&t.bytes()?).map_err(|e| e.to_string())?;
		check(
			values(&world(&saved).runs[0], "Events") == [Some(1.0), Some(2.0)],
			|| "the events so far".into(),
		)?;
		v.keep.emit_clicked();
		v.start.emit_clicked();
		c.wait("stopped", || !v.is_collecting())?;
		let run = now().runs.swap_remove(0);
		check(
			values(&run, "Events") == [Some(1.0), Some(2.0), Some(3.0)]
				&& values(&run, "Simulated Temperature").iter().flatten().count() == 3,
			|| format!("{run:?}"),
		)?;

		w.activate_with("dataquest-menu", "collection-setup");
		set_fields(
			c,
			"Selected Events Setup",
			&[("Name:", "Trial"), ("Average over 10 s", "")],
		)?;
		c.wait("the average", || now().average)?;
		let run = now().runs.swap_remove(0);
		check(values(&run, "Trial").len() == 3, || {
			"the renamed column keeps its rows".into()
		})?;
		v.start.emit_clicked();
		c.h.answer("Unsaved Data", "Store")?;
		c.wait("collecting", || v.is_collecting() && v.keep.is_sensitive())?;
		v.keep.emit_clicked();
		let (_, text) = c.h.dialog("Averaging", 20)?;
		check(
			text.contains("Averaging over 10 seconds.") && text.contains("Seconds remaining: "),
			|| text.clone(),
		)?;
		c.h.shot("events-averaging.png")?;
		c.h.answer("Averaging", "Cancel")?;
		v.keep.emit_clicked();
		c.h.dialog("Averaging", 20)?;
		c.wait("the mean", || v.traces(0).iter().any(|t| t.points().len() == 1))?;
		v.start.emit_clicked();
		c.wait("stopped", || !v.is_collecting())?;
		let run = now().runs.swap_remove(1);
		// Five whole swings of 0.3 m around 1 m.
		let mean = values(&run, NAME).first().copied().flatten();
		let events = values(&run, "Trial");
		check(
			events == [Some(1.0)] && mean.is_some_and(|m| (m - 1.0).abs() < 0.1),
			|| format!("{events:?}, mean {mean:?}"),
		)
	})
}
