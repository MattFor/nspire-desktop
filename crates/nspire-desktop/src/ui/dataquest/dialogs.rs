//! The boxes of the DataQuest menu. Titles and labels are TI's **[TI]**.

use gtk::glib;
use gtk::prelude::*;
use nspire_doc::apps::{
	GRAPH, GraphHelper, HelperKind, MAX_DATA_ROWS, METER, NEW_TIMING, TABLE, VernierEdit, timing_texts,
};

use super::graph::{MARK_ALL, MARK_NONE, MARK_SOME, Trace};
use super::{DataQuestView, analysis};
use crate::ui::dialogs::ask;
use crate::ui::wizards::{Input, choice, entry, form};

/// What a box says about a field that is no number.
pub(super) const NOT_A_NUMBER: &str = "A non-numeric value is not allowed.  Please re-type.";

/// A typed number: TI's minus and exponent signs or the keyboard's.
pub(super) fn number(text: &str) -> Option<f64> {
	let t = text
		.trim()
		.replace(['\u{2212}', '\u{F02D}'], "-")
		.replace('\u{F000}', "e");
	t.parse().ok().filter(|v: &f64| v.is_finite())
}

pub(super) fn plain_entry(label: &str, text: &str) -> (String, Input) {
	(label.to_owned(), Input::Plain(entry(text)))
}

pub(super) fn pick(label: &str, choices: &[(&str, i32)], now: i32) -> (String, Input) {
	let at = choices.iter().position(|c| c.1 == now).unwrap_or(0);
	let (labels, values) = choices.iter().map(|&(l, v)| (l.to_owned(), v)).unzip();
	(label.to_owned(), Input::Pick(choice(labels, at), values))
}

pub(super) fn check(label: &str, on: bool) -> (String, Input) {
	let c = gtk::CheckButton::with_label(label);
	c.set_active(on);
	(String::new(), Input::Check(c))
}

/// Why a collection cannot be set up with this interval and duration, in seconds.
pub(super) fn collection_fault(interval: Option<f64>, duration: Option<f64>) -> Option<String> {
	let (Some(i), Some(d)) = (interval, duration) else {
		return Some(NOT_A_NUMBER.into());
	};
	if i <= 0.0 || d <= 0.0 {
		return Some("Number must be greater than 0.  Please re-type.".into());
	}
	// A run starts with a reading at 0.
	(d / i + 1.0 > MAX_DATA_ROWS as f64).then(|| {
		format!("A Data Set holds at most {MAX_DATA_ROWS} points. Use a longer interval or a shorter duration.")
	})
}

/// [`collection_fault`] of the typed rate, interval and duration: a wrong rate leaves the interval as it was.
fn typed_fault([rate, interval, duration]: [Option<f64>; 3]) -> Option<String> {
	collection_fault(rate.and_then(|r| if r > 0.0 { interval } else { rate }), duration)
}

/// The points of a collection, which starts with a reading at 0.
pub(super) fn points(interval: f64, duration: f64) -> usize {
	// A little more than 0 for the 3.9999999 of 2 / 0.5. A document can hold any number.
	((duration / interval + 1e-6) as usize).saturating_add(1)
}

impl DataQuestView {
	/// Runs `f` on the main loop with the window the boxes belong to.
	pub(super) fn with_window<F: Future<Output = ()> + 'static>(
		&self,
		f: impl FnOnce(DataQuestView, gtk::Window) -> F,
	) {
		let Some(win) = self.tab.upgrade().and_then(|t| t.window()) else {
			return;
		};
		glib::spawn_future_local(f(self.clone(), win.win.clone().upcast()));
	}

	/// Experiment ▸ New Experiment.
	pub(super) fn ask_new_experiment(&self) {
		self.with_window(|v, win| async move {
			let text = "Are you sure you want to clear all of the data and settings?";
			if ask(&win, "Unsaved Data", text, &["Yes", "No"], 0).await == Some(0) {
				v.edit(VernierEdit::NewExperiment);
			}
		});
	}

	/// Graph ▸ Graph Title.
	pub(super) fn ask_titles(&self) {
		self.with_window(|v, win| async move {
			let page = v.page();
			let shown = v.shown_graphs();
			let rows = shown
				.iter()
				.map(|&g| {
					let label = match shown.len() {
						1 => "Title:".to_owned(),
						_ => format!("Graph {} Title:", g + 1),
					};
					plain_entry(&label, page.graphs.get(g).map_or("", |g| g.title.as_str()))
				})
				.collect();
			let Some(got) = form(&win, "Graph Title", rows, |_| Ok(())).await else {
				return;
			};
			let texts = shown
				.iter()
				.zip(got)
				.map(|(g, t)| (format!("graphView/graph.{g}/title"), t));
			v.edit(VernierEdit::Page(texts.collect()));
		});
	}

	/// Graph ▸ Window Settings.
	pub(super) fn ask_window(&self) {
		self.with_window(|v, win| async move {
			let shown = v.shown_graphs();
			let mut rows = Vec::new();
			let mut add = |prefix: &str, axis: &str, r: Option<(f64, f64)>| {
				let (lo, hi) = r.unwrap_or((0.0, 10.0));
				rows.push(plain_entry(&format!("{prefix}{axis} Min:"), &analysis::plain(lo)));
				rows.push(plain_entry(&format!("{prefix}{axis} Max:"), &analysis::plain(hi)));
			};
			add("", "X", v.x_range());
			for &g in &shown {
				let prefix = if shown.len() > 1 {
					format!("Graph {}: ", g + 1)
				} else {
					String::new()
				};
				add(&prefix, "Y", v.y_range(g));
			}
			let checked = |t: &[String]| {
				let n: Option<Vec<f64>> = t.iter().map(|t| number(t)).collect();
				let Some(n) = n else {
					return Err(("Window Settings", NOT_A_NUMBER.to_owned()));
				};
				let wrong = |f: fn(&f64, &f64) -> bool| n.chunks(2).any(|c| f(&c[0], &c[1]));
				if wrong(f64::eq) {
					return Err((
						"Window Settings",
						"Min and Max should not be the same.  Please re-type".into(),
					));
				}
				if wrong(f64::gt) {
					return Err(("Window Settings", "Min must be less than Max.  Please re-type.".into()));
				}
				Ok(())
			};
			let Some(got) = form(&win, "Window Settings", rows, checked).await else {
				return;
			};
			let n: Vec<f64> = got.iter().filter_map(|t| number(t)).collect();
			let axes = std::iter::once(None).chain(shown.into_iter().map(Some));
			let edits = axes.zip(n.chunks(2)).map(|(graph, r)| VernierEdit::Axis {
				graph,
				range: (r[0], r[1]),
			});
			v.edits("Window Settings", edits.collect());
		});
	}

	/// Options ▸ Point Options.
	pub(super) fn ask_points(&self) {
		self.with_window(|v, win| async move {
			let page = v.page();
			let marks = [
				("None", i32::from(MARK_NONE)),
				("Regional", i32::from(MARK_SOME)),
				("All", i32::from(MARK_ALL)),
			];
			let rows = vec![
				pick("Mark:", &marks, i32::from(page.marks)),
				check("Connect Data Points", page.connect),
			];
			let Some(got) = form(&win, "Point Options", rows, |_| Ok(())).await else {
				return;
			};
			let on = if got[1].is_empty() { "0" } else { "1" };
			v.edit(VernierEdit::Page(vec![
				("graphView/ppNonEWE".into(), got[0].clone()),
				("graphView/connectLinesNonEWE".into(), on.into()),
			]));
		});
	}

	/// Analyze ▸ Examine Settings.
	pub(super) fn ask_examine(&self) {
		self.with_window(|v, win| async move {
			let page = v.page();
			let mut rows = vec![
				check("Position and Delta", page.delta),
				("Show Examine:".into(), Input::Note),
			];
			let mut paths = Vec::new();
			for g in v.shown_graphs() {
				for (i, t) in v.traces(g).iter().enumerate() {
					rows.push(check(&format!("{}.{}", t.run().name, t.y().name), v.examines(g, i)));
					paths.push(format!("graphView/graph.{g}/examineOn.{i}"));
				}
			}
			let Some(got) = form(&win, "Examine", rows, |_| Ok(())).await else {
				return;
			};
			let on = |t: &String| u8::from(!t.is_empty()).to_string();
			let mut texts = vec![("graphView/infoboxdelta".to_owned(), on(&got[0]))];
			texts.extend(paths.into_iter().zip(got[2..].iter().map(on)));
			v.edit(VernierEdit::Page(texts));
		});
	}

	/// Options ▸ Autoscale Settings.
	pub(super) fn ask_autoscale(&self) {
		self.with_window(|v, win| async move {
			let page = v.page();
			let during = [("Autoscale Larger", 3), ("Do Not Autoscale", 2)];
			let after = [
				("Autoscale to Data", 0),
				("Autoscale From Zero", 1),
				("Do Not Autoscale", 2),
			];
			let rows = vec![
				pick("During Collection:", &during, i32::from(page.autoscale_during)),
				pick("After Collection:", &after, i32::from(page.autoscale_after)),
			];
			let Some(got) = form(&win, "Autoscale Settings", rows, |_| Ok(())).await else {
				return;
			};
			v.edit(VernierEdit::Page(vec![
				("graphView/autoscaleDuring".into(), got[0].clone()),
				("graphView/autoscaleAfter".into(), got[1].clone()),
			]));
		});
	}

	/// Options ▸ Print All Settings ▸ More.
	pub(super) fn ask_print(&self) {
		self.with_window(|v, win| async move {
			let now = v.page().print;
			let views = [
				("Meter View", METER << 1),
				("Graph View", GRAPH << 1),
				("Table View", TABLE << 1),
			];
			let mut rows = vec![("Print these views of the page:".to_owned(), Input::Note)];
			rows.extend(views.map(|(name, bit)| check(name, now & bit != 0)));
			let some = |t: &[String]| {
				if t.iter().all(String::is_empty) {
					return Err(("Print All Settings", "You must select at least one item.".to_owned()));
				}
				Ok(())
			};
			if let Some(got) = form(&win, "Print All Settings", rows, some).await {
				let on = views.iter().zip(&got[1..]).filter(|(_, t)| !t.is_empty());
				v.set_print(on.map(|((_, bit), _)| bit).sum());
			}
		});
	}

	/// Experiment ▸ Collection Setup of a time based collection. Rate and Interval follow each other.
	pub(super) fn ask_collection(&self) {
		self.with_window(|v, win| async move {
			const TITLE: &str = "Collection Setup";
			let (interval, duration) = v.timing();
			let interval = interval.filter(|i| *i > 0.0).unwrap_or(1.0);
			let rate = entry(&analysis::plain(1.0 / interval));
			let between = entry(&analysis::plain(interval));
			for (from, to) in [(&rate, &between), (&between, &rate)] {
				let to = to.clone();
				from.connect_changed(move |e| {
					// Only the field typed into changes the other one.
					if e.delegate().is_some_and(|d| d.has_focus())
						&& let Some(n) = number(&e.text()).filter(|n| *n > 0.0)
					{
						to.set_text(&analysis::plain(1.0 / n));
					}
				});
			}
			let duration = entry(&analysis::plain(duration.unwrap_or(180.0)));
			let count = gtk::Label::builder().xalign(0.0).build();
			let counted = {
				let (between, duration, count) = (between.clone(), duration.clone(), count.clone());
				move || {
					let typed = number(&between.text()).zip(number(&duration.text()));
					let points = typed.filter(|(i, d)| *i > 0.0 && *d >= 0.0).map(|(i, d)| points(i, d));
					count.set_text(&points.map_or("---".to_owned(), |n| n.to_string()));
				}
			};
			counted();
			for e in [&between, &duration] {
				let counted = counted.clone();
				e.connect_changed(move |_| counted());
			}
			let shown = [&between, &duration].map(|e| e.text().to_string());
			let before = v.recorded().recommended;
			let rows = vec![
				("Rate (samples/second):".to_owned(), Input::Plain(rate)),
				("Interval (seconds/sample):".to_owned(), Input::Plain(between)),
				("Duration (seconds):".to_owned(), Input::Plain(duration)),
				("Number of points:".to_owned(), Input::Shown(count)),
				check("Use Recommended Sensor Settings", before),
				check("Strip Chart", v.recorded().strip),
			];
			let checked = |t: &[String]| {
				let typed = [0, 1, 2].map(|i| number(&t[i]));
				typed_fault(typed).map_or(Ok(()), |text| Err((TITLE, text)))
			};
			let Some(got) = form(&win, TITLE, rows, checked).await else {
				return;
			};
			let [interval, duration] = [&got[1], &got[2]].map(|t| number(t).unwrap_or(1.0));
			let mut recommended = !got[4].is_empty();
			let mut texts = Vec::new();
			if recommended && !before {
				// Those of a new experiment stand for a connected sensor's own.
				let (interval, duration) = v.recorded().recommended_timing();
				texts = timing_texts(interval, duration);
			} else if !recommended || shown != got[1..3] {
				// Typed values stay with the box ticked **[TI]**, but these would be the sensor's.
				recommended &= (interval, duration) != NEW_TIMING;
				texts = timing_texts(interval, duration);
			}
			for (name, on) in [("usetyp", recommended), ("strp", !got[5].is_empty())] {
				texts.push((format!("dataCollection/{name}"), u8::from(on).to_string()));
			}
			v.edit(VernierEdit::Data(texts));
		});
	}

	/// Options ▸ Derivative Settings.
	pub(super) fn ask_derivative(&self) {
		self.with_window(|v, win| async move {
			let spin = gtk::SpinButton::with_range(3.0, 99.0, 2.0);
			spin.set_value(f64::from(v.world().derivative_points));
			let rows = vec![(
				"Number of Points for Derivative Calculations:".to_owned(),
				Input::Spin(spin),
			)];
			let Some(got) = form(&win, "Settings", rows, |_| Ok(())).await else {
				return;
			};
			v.edit(VernierEdit::Data(vec![("slopeoffset".into(), got[0].clone())]));
		});
	}

	/// Options ▸ Show/Hide Meters.
	pub(super) fn ask_meters(&self) {
		self.with_window(|v, win| async move {
			let world = v.world();
			let columns: Vec<(u32, String)> = world
				.sensors
				.iter()
				.filter_map(|s| Some((s.column?, s.name.clone())))
				.collect();
			if columns.is_empty() {
				ask(&win, "Meter Settings", "No sensors set up.", &["OK"], 0).await;
				return;
			}
			let hidden = v.page().hidden_meters.clone();
			let rows = columns
				.iter()
				.map(|(id, name)| check(name, !hidden.contains(id)))
				.collect();
			let Some(got) = form(&win, "Meter Settings", rows, |_| Ok(())).await else {
				return;
			};
			let off = columns
				.iter()
				.zip(&got)
				.filter(|(_, on)| on.is_empty())
				.map(|(c, _)| c.0);
			v.edit(VernierEdit::HideMeters(off.collect()));
		});
	}

	/// More... of Select Y-axis Variables and Select Data Set: any of `all`; at least one stays.
	pub(super) fn ask_several(
		&self,
		title: &'static str,
		all: Vec<String>,
		now: Vec<String>,
		then: impl FnOnce(&DataQuestView, Vec<String>) + 'static,
	) {
		self.with_window(|v, win| async move {
			let rows = all.iter().map(|n| check(n, now.contains(n))).collect();
			let some = move |t: &[String]| {
				if t.iter().all(String::is_empty) {
					return Err((title, "You must select at least one item.".to_owned()));
				}
				Ok(())
			};
			if let Some(got) = form(&win, title, rows, some).await {
				let on = all
					.into_iter()
					.zip(got)
					.filter(|(_, on)| !on.is_empty())
					.map(|(n, _)| n);
				then(&v, on.collect());
			}
		});
	}

	/// The trace an analysis is for: TI lists them when the graphs show more than one.
	async fn which(&self, win: &gtk::Window, title: &str) -> Option<(usize, Trace)> {
		let all: Vec<(usize, Trace)> = self
			.shown_graphs()
			.into_iter()
			.flat_map(|g| self.traces(g).into_iter().map(move |t| (g, t)))
			.filter(|(_, t)| !t.points().is_empty())
			.collect();
		if all.len() < 2 {
			return all.into_iter().next();
		}
		let names: Vec<String> = all
			.iter()
			.map(|(_, t)| format!("{}.{}", t.run().name, t.y().name))
			.collect();
		let choices: Vec<(&str, i32)> = names.iter().map(String::as_str).zip(0..).collect();
		let got = form(win, title, vec![pick("Column:", &choices, 0)], |_| Ok(())).await?;
		let at: usize = got[0].parse().ok()?;
		all.into_iter().nth(at)
	}

	/// Analyze ▸ Integral, Statistics, Curve Fit and Model: computes, shows TI's box and keeps the result on the page.
	pub(super) fn analyse(&self, title: &'static str, make: Make) {
		self.with_window(move |v, win| async move {
			let Some((graph, t)) = v.which(&win, title).await else {
				return;
			};
			let Some(range) = v.region.get().or_else(|| v.x_range()) else {
				return;
			};
			let Some(trace) = t.y().id else { return };
			let p = analysis::points(t.x(), t.y(), range);
			let kind = match make {
				_ if p.is_empty() => None,
				Make::Integral => Some(HelperKind::Integral),
				Make::Statistics => Some(HelperKind::Statistics),
				Make::Fit(curve) => {
					// The sinusoidal and logistic searches can take a second on a full column.
					let p = p.clone();
					gtk::gio::spawn_blocking(move || analysis::fit(curve, &p))
						.await
						.ok()
						.flatten()
				}
				Make::Model => match v.ask_model(&win).await {
					Some(m) => Some(m),
					None => return,
				},
			};
			let Some(kind) = kind else {
				let text = match make {
					Make::Fit(_) => "This curve cannot be fitted to the readings in the range.",
					_ => "There are no readings in the range.",
				};
				ask(&win, title, text, &["OK"], 0).await;
				return;
			};
			let mut helpers = v.helpers(graph);
			let same = |h: &&GraphHelper| std::mem::discriminant(&h.kind) == std::mem::discriminant(&kind);
			let number = v.all_helpers().iter().filter(same).count() + 1;
			let h = GraphHelper {
				drawn: !matches!(kind, HelperKind::Statistics),
				kind,
				trace,
				range,
				expanded: EXPANDED,
			};
			if make != Make::Model {
				let lines = analysis::box_lines(&h, number, &t.run().name, &t.y().name, &p);
				let head = analysis::title(&h.kind, number);
				let answer = ask(
					&win,
					head.trim_end_matches(':'),
					&lines.join("\n"),
					&["OK", "Cancel"],
					0,
				)
				.await;
				if answer != Some(0) {
					return;
				}
			}
			helpers.push(h);
			v.edit(VernierEdit::Helpers { graph, helpers });
		});
	}

	/// Analyze ▸ Model: a function of x, then the values of its coefficients.
	async fn ask_model(&self, win: &gtk::Window) -> Option<HelperKind> {
		let angle = self.angle();
		let checked = move |t: &[String]| {
			let coef: Vec<_> = coefficients(&t[0]).into_iter().map(|c| (c, 1.0, 1.0)).collect();
			match analysis::function(&t[0], &coef, angle) {
				Some(_) => Ok(()),
				None => Err(("Error Creating Model", "Type a function of x.".to_owned())),
			}
		};
		let body = form(win, "Model", vec![plain_entry("f(x) =", "")], checked)
			.await?
			.remove(0);
		let names = coefficients(&body);
		if names.is_empty() {
			return Some(HelperKind::Model { body, coef: Vec::new() });
		}
		let rows = names
			.iter()
			.flat_map(|n| [plain_entry(&format!("{n}:"), "1"), plain_entry("Spin Increment:", "1")])
			.collect();
		let numbers = |t: &[String]| match t.iter().all(|t| number(t).is_some()) {
			true => Ok(()),
			false => Err(("Error Setting Coefficient", NOT_A_NUMBER.to_owned())),
		};
		let got = form(win, "Set Coefficient Values", rows, numbers).await?;
		let values: Vec<f64> = got.iter().filter_map(|t| number(t)).collect();
		let coef = names.into_iter().zip(values.chunks(2)).map(|(n, v)| (n, v[0], v[1]));
		Some(HelperKind::Model {
			body,
			coef: coef.collect(),
		})
	}
}

/// What [`DataQuestView::analyse`] makes.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Make {
	Integral,
	Statistics,
	Fit(u8),
	Model,
}

/// `vst:graphHelperExpandState` of an analysis whose figures show.
pub(super) const EXPANDED: u8 = 2;

/// The names in a model's function besides x and the functions it calls: its coefficients.
fn coefficients(body: &str) -> Vec<String> {
	let Ok(node) = nspire_math::parse(body) else {
		return Vec::new();
	};
	let text = body.to_lowercase();
	let called = |n: &String| text.contains(&format!("{n}("));
	nspire_doc::deps::symbols(&node)
		.into_iter()
		.filter(|n| n != "x" && !called(n))
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_collection_fits_a_data_set() {
		assert_eq!(collection_fault(Some(0.5), Some(1249.5)), None);
		for (interval, duration) in [(Some(0.5), Some(1250.0)), (Some(0.0), Some(1.0)), (None, Some(1.0))] {
			assert!(
				collection_fault(interval, duration).is_some(),
				"{interval:?} {duration:?}"
			);
		}
	}

	#[test]
	fn a_wrong_rate_gets_the_message_of_a_wrong_interval() {
		assert_eq!(typed_fault([Some(5.0), Some(0.2), Some(10.0)]), None);
		for wrong in [None, Some(-5.0), Some(0.0)] {
			let fault = typed_fault([wrong, Some(0.2), Some(10.0)]);
			assert!(
				fault.is_some() && fault == typed_fault([Some(5.0), wrong, Some(10.0)]),
				"{wrong:?}"
			);
		}
	}
}
