//! GUI cases for live collection, with simulated sensors.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use nspire_desktop::ui::dataquest::simulate_sensors;
use nspire_doc::Edit;
use nspire_doc::apps::{HelperKind, METER, NewApp, Run, VernierEdit};

use super::{Ctx, Test, check, field, on_graph, set_fields, world};
use crate::common::texts;

pub const TESTS: &[(&str, Test)] = &[
	("sensor_collection", sensor_collection),
	("sensor_strip_chart", sensor_strip_chart),
	("sensor_recommended", sensor_recommended),
	("sensor_unplugged", sensor_unplugged),
	("sensor_refit", sensor_refit),
	("sensor_redraw", sensor_redraw),
	("sensor_typing", sensor_typing),
	("sensor_setup", sensor_setup),
];

const TITLE: &str = "Vernier DataQuest";
const NAME: &str = "Simulated Position";

/// Use Recommended Sensor Settings stays ticked beside a typed rate, keeps it when it is taken off, and brings the
/// sensor's own back when it is put on again.
fn sensor_recommended(c: &Ctx) -> Result<(), String> {
	const TITLE: &str = "Collection Setup";
	const BOX: &str = "Use Recommended Sensor Settings";
	with_sensors(c, "zzsensor-recommended.tns", "motion", |t, v| {
		let now = || world(&t.doc.borrow());
		let side = || texts(v.root.upcast_ref()).join("\n");
		c.wait("the sensor's own", || side().contains("20 samples/s"))?;
		c.w.activate_with("dataquest-menu", "collection-setup");
		set_fields(c, TITLE, &[("Interval (seconds/sample):", "0.5")])?;
		c.wait("the typed rate", || side().contains("2 samples/s"))?;
		check(now().recommended && now().interval == Some(0.5), || "not ticked".into())?;
		let xml = t.doc.borrow().problem(0).map_err(|e| e.to_string())?.element().to_xml();
		check(xml.contains("tbri>0.5"), || "TI shows another rate".into())?;

		c.w.activate_with("dataquest-menu", "collection-setup");
		let (d, _) = c.h.dialog(TITLE, 20)?;
		let ticked = field(d.upcast_ref(), BOX).and_downcast::<gtk::CheckButton>();
		let ticked = ticked.filter(|b| b.is_active()).ok_or("no ticked box")?;
		c.h.shot("sensor-recommended.png")?;
		ticked.set_active(false);
		drop((d, ticked));
		c.h.answer(TITLE, "OK")?;
		c.wait("the box is off", || !now().recommended)?;
		check(side().contains("2 samples/s"), side)?;

		c.w.activate_with("dataquest-menu", "collection-setup");
		set_fields(c, TITLE, &[(BOX, "")])?;
		c.wait("the sensor's own again", || side().contains("20 samples/s"))
	})
}

/// Collection Setup counts the points. A strip chart goes on after its duration, keeps the newest points in a window
/// that moves with them, and stores those.
fn sensor_strip_chart(c: &Ctx) -> Result<(), String> {
	const TITLE: &str = "Collection Setup";
	with_sensors(c, "zzsensor-strip.tns", "motion", |t, v| {
		let now = || world(&t.doc.borrow());
		c.w.activate_with("dataquest-menu", "collection-setup");
		let (d, _) = c.h.dialog(TITLE, 20)?;
		let entry = |name: &str| field(d.upcast_ref(), name).and_downcast::<gtk::Entry>();
		let points = || field(d.upcast_ref(), "Number of points:").and_downcast::<gtk::Label>();
		let points = points().ok_or("no Number of points")?;
		let [interval, duration] = ["Interval (seconds/sample):", "Duration (seconds):"].map(entry);
		let (interval, duration) = interval.zip(duration).ok_or("no fields")?;
		interval.set_text("0.05");
		for (text, count) in [("a", "---"), ("1", "21"), ("0.5", "11")] {
			duration.set_text(text);
			check(points.text() == count, || format!("{} for {text}", points.text()))?;
		}
		drop((d, interval, duration, points));
		c.h.shot("sensor-strip-setup.png")?;
		set_fields(c, TITLE, &[("Strip Chart", "")])?;
		c.wait("the setup", || now().strip)?;
		let side = || texts(v.root.upcast_ref()).join("\n");
		c.wait("the mode", || side().contains("Time Based (Strip Chart)"))?;

		v.start.emit_clicked();
		c.wait("collecting", || v.is_collecting())?;
		let shown = || v.traces(0).first().map(|t| t.points()).unwrap_or_default();
		let last = || shown().last().map_or(0.0, |p| p.0);
		c.wait("readings after the duration", || last() > 1.2)?;
		check(v.is_collecting() && !v.allows("extend") && shown().len() == 11, || {
			format!("{} points", shown().len())
		})?;
		c.h.shot("sensor-strip.png")?;
		// Saving in between stores the points of that moment, and the end stores the newest ones.
		let saved = nspire_doc::Document::open(&t.bytes()?).map_err(|e| e.to_string())?;
		let early = values(&world(&saved).runs[0], "Time").to_vec();
		c.wait("newer readings", || last() > 2.0)?;
		v.start.emit_clicked();
		c.wait("stopped", || !v.is_collecting())?;
		let world = now();
		let (at, read) = (values(&world.runs[0], "Time"), values(&world.runs[0], NAME));
		let ends = |at: &[Option<f64>]| at.first().copied().flatten().zip(at.last().copied().flatten());
		let whole =
			|at: &[Option<f64>]| at.len() == 11 && ends(at).is_some_and(|(a, b)| a > 0.0 && (b - a - 0.5).abs() < 1e-6);
		check(
			whole(&early) && whole(at) && ends(at) > ends(&early) && read.len() == 11,
			|| format!("{early:?}, then {at:?}"),
		)?;
		c.h.shot("sensor-strip-stored.png").map(|_| ())
	})
}

/// Plugs in simulated sensors on the page of a new experiment, and unplugs them after the body.
pub(super) fn with_sensors(
	c: &Ctx,
	name: &str,
	list: &str,
	body: impl FnOnce(
		&nspire_desktop::ui::editor::DocTab,
		&nspire_desktop::ui::dataquest::DataQuestView,
	) -> Result<(), String>,
) -> Result<(), String> {
	let done = on_graph(c, name, 1, |t, v| {
		c.w.activate_with("dataquest-menu", "new-experiment");
		c.h.answer("Unsaved Data", "Yes")?;
		c.wait("an empty experiment", || v.view() == METER)?;
		// The ports are looked over once a second: the sensor of the case before may still be there.
		c.wait("Start Collection greyed without a sensor", || {
			!v.start.is_sensitive() && !v.allows("collect")
		})?;
		check(v.start.tooltip_text().is_some_and(|t| t.contains("Go!Temp")), || {
			"what to connect".into()
		})?;
		simulate_sensors(list)?;
		c.wait("a sensor", || v.start.is_sensitive())?;
		body(t, v)
	});
	simulate_sensors("")?;
	done
}

pub(super) fn values<'r>(r: &'r Run, name: &str) -> &'r [Option<f64>] {
	let c = r.columns.iter().find(|c| c.name == name);
	c.map_or(&[], |c| &c.values)
}

/// A motion detector shows on the meter by itself. Start Collection fills the run for the duration set up, Extend
/// Collection goes on with it, Keep Current Reading and a second start leave it alone, and Undo takes each step back.
fn sensor_collection(c: &Ctx) -> Result<(), String> {
	with_sensors(c, "zzsensor-collection.tns", "motion", |t, v| {
		let w = &c.w;
		let run = |command: &str| w.activate_with("dataquest-menu", command);
		let now = || world(&t.doc.borrow()).runs;
		let meter = || texts(v.stack.upcast_ref()).join("\n");
		c.wait("a reading", || {
			let m = meter();
			m.contains(NAME) && m.lines().any(|l| l.ends_with(" m") && l.contains('.'))
		})
		.map_err(|e| format!("{e}: {}", meter()))?;
		let side = texts(v.root.upcast_ref()).join("\n");
		check(side.contains("20 samples/s") && side.contains("5 s"), || side.clone())?;
		check(!v.allows("extend") && v.allows("keep"), || {
			"Extend without a run".into()
		})?;
		c.h.shot("sensor-meter.png")?;

		run("collection-setup");
		set_fields(
			c,
			"Collection Setup",
			&[("Interval (seconds/sample):", "0.05"), ("Duration (seconds):", "1.5")],
		)?;
		v.start.emit_clicked();
		c.wait("collecting", || v.is_collecting())?;
		check(v.start.label().is_some_and(|l| l == "Stop Collection"), || {
			"the button stops".into()
		})?;
		check(
			!v.allows("new-run") && !v.allows("sensors") && v.allows("table"),
			|| "what a collection allows".into(),
		)?;
		c.wait("readings on the graph", || {
			v.traces(0).first().is_some_and(|t| t.points().len() > 8)
		})?;
		c.h.shot("sensor-collecting.png")?;
		c.wait("the end", || !v.is_collecting())?;
		let runs = now();
		let (at, read) = (values(&runs[0], "Time"), values(&runs[0], NAME));
		check(runs.len() == 1 && at.len() == 31 && read.len() == 31, || {
			format!("{} runs, {} rows", runs.len(), at.len())
		})?;
		check(
			at[30] == Some(1.5) && read.iter().flatten().all(|v| (0.6..1.4).contains(v)),
			|| format!("{at:?} {read:?}"),
		)?;
		let list = t.doc.borrow().problem(0).ok().and_then(|p| p.variable("run1.time"));
		check(list.is_some_and(|l| l.value.contains("1.5")), || {
			"the list of the times".into()
		})?;
		c.h.shot("sensor-collected.png")?;

		let first = read[..31].to_vec();
		run("extend");
		c.wait("extended", || v.is_collecting())?;
		c.wait("the end of the extension", || !v.is_collecting())?;
		let runs = now();
		let (at, read) = (values(&runs[0], "Time"), values(&runs[0], NAME));
		check(
			runs.len() == 1 && at.len() == 61 && at[60] == Some(3.0) && read[..31] == first,
			|| format!("extended to {} rows until {:?}", at.len(), at.last()),
		)?;

		run("keep");
		c.wait("one reading", || now().len() == 2 && values(&now()[1], NAME).len() == 1)?;
		v.start.emit_clicked();
		c.h.answer("Unsaved Data", "Store")?;
		c.wait("the third run", || now().len() == 3 && v.is_collecting())?;
		c.h.pump(500);
		// Saving in between stores what was read so far.
		let saved = nspire_doc::Document::open(&t.bytes()?).map_err(|e| e.to_string())?;
		check(
			values(&world(&saved).runs[2], NAME).len() > 2 && v.is_collecting(),
			|| "the rows so far".into(),
		)?;
		v.start.emit_clicked();
		c.wait("stopped", || !v.is_collecting())?;
		let runs = now();
		check(
			values(&runs[2], NAME).len() < 31 && values(&runs[0], NAME).len() == 61,
			|| "the third run is the short one".into(),
		)?;
		run("table");
		c.h.shot("sensor-table.png")?;
		for _ in 0..12 {
			w.activate("undo");
		}
		c.wait("undone", || now().iter().all(|r| values(r, NAME).is_empty()))?;
		w.activate("redo");
		Ok(())
	})
}

/// Unplugging a sensor in the middle of a collection keeps what was read and says so.
fn sensor_unplugged(c: &Ctx) -> Result<(), String> {
	with_sensors(c, "zzsensor-unplugged.tns", "motion", |t, v| {
		v.start.emit_clicked();
		c.wait("readings", || v.traces(0).first().is_some_and(|t| t.points().len() > 5))?;
		simulate_sensors("")?;
		let (_, text) = c.h.dialog(TITLE, 20)?;
		c.h.shot("sensor-unplugged.png")?;
		check(text.contains("disconnected") && text.contains("Data Set"), || {
			text.clone()
		})?;
		c.h.answer(TITLE, "OK")?;
		let runs = world(&t.doc.borrow()).runs;
		check(values(&runs[0], NAME).len() > 5 && !v.is_collecting(), || {
			format!("kept {:?}", values(&runs[0], NAME))
		})?;
		check(!v.start.is_sensitive(), || "Start Collection after it".into())?;
		// Undo takes back a run while it is filled, and Redo brings its readings.
		simulate_sensors("motion")?;
		c.wait("the sensor again", || v.start.is_sensitive())?;
		v.start.emit_clicked();
		c.h.answer("Unsaved Data", "Store")?;
		let rows = || {
			let runs = world(&t.doc.borrow()).runs;
			runs.get(1).map_or(0, |r| values(r, NAME).len())
		};
		c.wait("a second run", || {
			v.is_collecting() && v.traces(0).iter().any(|t| t.points().len() > 5)
		})?;
		c.w.activate("undo");
		c.h.pump(300);
		check(!v.is_collecting() && rows() == 0, || format!("undone: {} rows", rows()))?;
		c.w.activate("undo");
		c.wait("no second run", || world(&t.doc.borrow()).runs.len() == 1)?;
		c.w.activate("redo");
		c.w.activate("redo");
		c.wait("the readings again", || rows() > 5)
	})
}

/// A fit follows the readings: a collection over its run gives it new figures, one into a new run leaves it alone, and
/// Undo and Redo bring the figures of their step.
fn sensor_refit(c: &Ctx) -> Result<(), String> {
	with_sensors(c, "zzsensor-refit.tns", "motion", |t, v| {
		let w = &c.w;
		w.activate_with("dataquest-menu", "collection-setup");
		set_fields(
			c,
			"Collection Setup",
			&[("Interval (seconds/sample):", "0.05"), ("Duration (seconds):", "0.5")],
		)?;
		// Half a second can begin and end between two looks on a busy machine: the button's label tells.
		let started = Rc::new(Cell::new(false));
		let seen = started.clone();
		v.start.connect_label_notify(move |b| {
			seen.set(seen.get() || b.label().is_some_and(|l| l == "Stop Collection"));
		});
		let collect = |answer: Option<&str>| {
			started.set(false);
			v.start.emit_clicked();
			if let Some(answer) = answer {
				c.h.answer("Unsaved Data", answer)?;
			}
			c.wait("collecting", || started.get())?;
			c.wait("the end", || !v.is_collecting())
		};
		let fit = || {
			let helpers = v.page().graphs[0].helpers.clone();
			helpers.into_iter().next().map(|h| h.kind)
		};
		let figures = || match fit() {
			Some(HelperKind::Fit { coef, .. }) => coef,
			_ => Vec::new(),
		};
		// Least squares by hand, on what the document holds.
		let expected = || {
			let runs = world(&t.doc.borrow()).runs;
			let (x, y) = (values(&runs[0], "Time"), values(&runs[0], NAME));
			let p: Vec<(f64, f64)> = x.iter().zip(y).filter_map(|(x, y)| Some(((*x)?, (*y)?))).collect();
			let n = p.len() as f64;
			let mean = p.iter().fold((0.0, 0.0), |m, q| (m.0 + q.0 / n, m.1 + q.1 / n));
			let over = p.iter().map(|q| (q.0 - mean.0) * (q.1 - mean.1)).sum::<f64>();
			let m = over / p.iter().map(|q| (q.0 - mean.0).powi(2)).sum::<f64>();
			[m, mean.1 - m * mean.0]
		};
		let follows = || {
			let (got, want) = (figures(), expected());
			got.len() == 2 && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6)
		};
		collect(None)?;
		w.activate_with("dataquest-menu", "fit-linear");
		c.h.answer("Fit: Linear", "OK")?;
		c.wait("a fit", || figures().len() == 2)?;
		check(follows(), || format!("{:?}, not {:?}", figures(), expected()))?;
		let first = fit();
		collect(Some("Discard"))?;
		check(fit() != first && follows(), || {
			format!("{first:?} stays: {:?}, not {:?}", fit(), expected())
		})?;
		c.h.shot("sensor-refit.png")?;
		let second = fit();
		w.activate("undo");
		w.activate("undo");
		c.wait("the first fit", || fit() == first && follows())?;
		w.activate("redo");
		w.activate("redo");
		c.wait("the second fit", || fit() == second && follows())?;
		collect(Some("Store"))?;
		check(fit() == second, || format!("a new run changed it: {:?}", fit()))
	})
}

/// A collection goes on when its page is drawn again, and one whose page is left keeps what was read.
fn sensor_redraw(c: &Ctx) -> Result<(), String> {
	with_sensors(c, "zzsensor-redraw.tns", "motion", |t, v| {
		let w = &c.w;
		let shown = || t.dataquest_view().ok_or("no DataQuest view");
		let rows = |run: usize| {
			let runs = world(&t.doc.borrow()).runs;
			runs.get(run).map_or(0, |r| values(r, NAME).len())
		};
		w.activate_with("dataquest-menu", "collection-setup");
		set_fields(
			c,
			"Collection Setup",
			&[("Interval (seconds/sample):", "0.05"), ("Duration (seconds):", "2")],
		)?;
		v.start.emit_clicked();
		c.wait("readings", || v.traces(0).iter().any(|t| t.points().len() > 5))?;
		check(rows(0) == 0, || "readings in the document already".into())?;
		t.set_boldness(130);
		let next = shown()?;
		check(next.is_collecting() && !v.is_collecting(), || {
			"the new view goes on".into()
		})?;
		check(next.traces(0).iter().any(|t| t.points().len() > 5), || {
			"the readings from before".into()
		})?;
		check(t.add_beside(NewApp::Notes, "Notes", |_| Vec::new()), || {
			"no Notes beside it".into()
		})?;
		t.set_active(0);
		check(shown()?.is_collecting(), || "on a split page".into())?;
		c.wait("the end", || {
			shown().is_ok_and(|v| !v.is_collecting() && v.start.label().as_deref() == Some("Start Collection"))
		})?;
		let read = values(&world(&t.doc.borrow()).runs[0], NAME).to_vec();
		check(read.len() == 41 && read.iter().all(Option::is_some), || {
			format!("{read:?}")
		})?;

		shown()?.start.emit_clicked();
		c.h.answer("Unsaved Data", "Store")?;
		c.wait("the second run", || {
			shown().is_ok_and(|v| v.is_collecting() && v.traces(0).iter().any(|t| t.points().len() > 5))
		})?;
		t.insert_page();
		check(rows(1) > 5 && rows(0) == 41, || format!("{} rows", rows(1)))?;
		let left = rows(1);
		c.h.pump(400);
		w.activate("undo");
		c.wait("the page again", || t.dataquest_view().is_some())?;
		check(rows(1) == left && !shown()?.is_collecting(), || "over once left".into())
	})
}

/// A sensor that is plugged in leaves the cell alone that is typed now, and a collection keeps what was typed.
/// Struck readings stay struck when the run is extended.
fn sensor_typing(c: &Ctx) -> Result<(), String> {
	with_sensors(c, "zzsensor-typing.tns", "motion", |t, v| {
		let w = &c.w;
		w.activate_with("dataquest-menu", "collection-setup");
		set_fields(
			c,
			"Collection Setup",
			&[("Interval (seconds/sample):", "0.05"), ("Duration (seconds):", "0.5")],
		)?;
		w.activate_with("dataquest-menu", "table");
		c.wait("Table", || v.table().is_some_and(|t| t.is_mapped()))?;
		let table = v.table().ok_or("no table")?;
		let cell = super::entries(table.upcast_ref());
		let cell = cell.into_iter().next().ok_or("no cell")?;
		cell.grab_focus();
		c.h.xdotool(&["type", "12.5"])?;
		c.wait("typed", || cell.text() == "12.5")?;
		for (list, on) in [("", false), ("motion", true)] {
			simulate_sensors(list)?;
			c.wait("the sensor goes and comes", || v.start.is_sensitive() == on)?;
			c.h.pump(200);
			check(cell.text() == "12.5", || {
				format!("{on}: the cell holds {:?}", cell.text())
			})?;
		}
		v.start.emit_clicked();
		c.wait("collecting", || v.is_collecting())?;
		c.wait("the end", || !v.is_collecting())?;
		let run = || world(&t.doc.borrow()).runs.swap_remove(0);
		let typed = run().columns.iter().any(|c| c.values.first() == Some(&Some(12.5)));
		check(typed, || "what was typed is gone".into())?;
		let edit = VernierEdit::Strike {
			run: run().id.ok_or("no number")?,
			rows: vec![2, 3],
			struck: true,
		};
		t.apply(Edit::Vernier {
			pane: t.active_pane(),
			edit,
		});
		w.activate_with("dataquest-menu", "extend");
		c.wait("extended", || v.is_collecting())?;
		c.wait("the end again", || !v.is_collecting())?;
		let run = run();
		let read = run.columns.iter().find(|c| c.name == NAME).ok_or("no column")?;
		let struck: Vec<usize> = (0..read.values.len()).filter(|i| read.is_struck(*i)).collect();
		check(read.values.len() == 21 && struck == [2, 3], || {
			format!("{} rows, struck {struck:?}", read.values.len())
		})
	})
}

/// Set Up Sensors changes the unit, sets zero and turns the readings over; it says how far sensors are tested.
fn sensor_setup(c: &Ctx) -> Result<(), String> {
	with_sensors(c, "zzsensor-setup.tns", "temperature,pressure", |t, v| {
		let meter = || texts(v.stack.upcast_ref()).join("\n");
		c.wait("two meters", || {
			let m = meter();
			m.contains("°C") && m.contains("kPa") && !m.contains("Waiting")
		})
		.map_err(|e| format!("{e}: {}", meter()))?;
		c.w.activate_with("dataquest-menu", "sensors");
		let (d, text) = c.h.dialog("Set Up Sensors", 20)?;
		c.h.shot("sensor-setup.png")?;
		check(
			text.contains("experimental") && text.contains("not yet with a real one"),
			|| text.clone(),
		)?;
		check(field(d.upcast_ref(), "Zero").is_some(), || {
			"Zero for the pressure".into()
		})?;
		drop(d);
		set_fields(
			c,
			"Set Up Sensors",
			&[("Measurement Units:", "°F"), ("Zero", ""), ("Reverse", "")],
		)?;
		c.wait("the new unit", || meter().contains("°F"))
			.map_err(|e| format!("{e}: {}", meter()))?;
		let pressure = || -> Option<f64> {
			let m = meter();
			let line = m.lines().find(|l| l.ends_with("kPa"))?;
			line.split_whitespace().next()?.parse().ok()
		};
		c.wait("zero", || pressure().is_some_and(|p| p.abs() < 60.0))
			.map_err(|e| format!("{e}: {}", meter()))?;
		c.h.shot("sensor-zero.png")?;
		v.start.emit_clicked();
		c.wait("both graphs", || v.shown_graphs().len() == 2 && v.is_collecting())?;
		c.wait("readings of both", || {
			(0..2).all(|g| v.traces(g).iter().any(|t| t.points().len() > 3))
		})?;
		c.h.shot("sensor-two-graphs.png")?;
		v.start.emit_clicked();
		c.wait("stopped", || !v.is_collecting())?;
		let sensors = world(&t.doc.borrow()).sensors;
		let units: Vec<&str> = sensors.iter().map(|s| s.unit.as_str()).collect();
		check(units == ["°F", "kPa"], || format!("{units:?}"))
	})
}
