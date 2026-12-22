//! Experiment ▸ Calibrate ▸ Manual Entry, Two Point and Single Point. The texts are TI's **[TI]**.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use nspire_doc::apps::VernierEdit;
use nspire_sensor::{Equation, Memory};

use super::collect::BUSY;
use super::dialogs::{NOT_A_NUMBER, check, number, plain_entry};
use super::events::WARNING;
use super::{DataQuestView, analysis, label, sensors};
use crate::ui::dialogs::ask;
use crate::ui::wizards::{Input, form, form_with};

const TITLE: &str = "Calibrate Sensor";
const SAVE: &str = "Save Calibration with Document";

/// The three ways, as commands.
const WAYS: [(&str, &str); 3] = [
	("Manual Entry", "calibrate-manual"),
	("Two Point", "calibrate-two"),
	("Single Point", "calibrate-one"),
];

/// Vernier's numbers of linear sensors that TI does not calibrate: heart rate, EKG and motion **[TI]**.
const FIXED: [u8; 3] = [13, 15, 69];

/// The ways TI offers for a sensor, with their commands **[TI]**.
fn ways(about: &Memory) -> &'static [(&'static str, &'static str)] {
	match about.equation {
		Equation::Linear if !FIXED.contains(&about.number) => &WAYS,
		Equation::ModifiedPower => &WAYS[..2],
		Equation::Quadratic => &WAYS[..1],
		_ => &[],
	}
}

/// The coefficients that give the reference values at their voltages, of one or two points `(volts, value)`; what
/// is wrong with them **[TI]**.
fn solve(equation: Equation, old: [f64; 3], points: &[(f64, f64)]) -> Result<[f64; 3], &'static str> {
	let (v1, r1) = points[0];
	let Some(&(v2, r2)) = points.get(1) else {
		return Ok([r1 - old[1] * v1, old[1], 0.0]);
	};
	if (v1 - v2).abs() < 1e-10 {
		return Err("In a 2-point calibration, the voltages must be different.  Please take a different reading.");
	}
	if (r1 - r2).abs() < 1e-10 {
		return Err("In a 2-point calibration, the reference values must be different.  Please re-type.");
	}
	if equation == Equation::Linear {
		let slope = (r2 - r1) / (v2 - v1);
		return Ok([r1 - slope * v1, slope, 0.0]);
	}
	let base = (r1 / r2).powf(1.0 / (v1 - v2));
	let first = r1 / base.powf(v1);
	// A negative base has no value between whole volts.
	if base > 0.0 && base.is_normal() && first.is_normal() {
		Ok([first, base, 0.0])
	} else {
		Err("In a 2-point power calibration, the second reference value cannot be zero.  Please re-type.")
	}
}

/// The sensor that is calibrated.
#[derive(Clone)]
struct Subject {
	probe: u64,
	/// `Gas Pressure (kPa)`.
	title: String,
	equation: Equation,
	/// From the unit of the coefficients to the one shown.
	unit: (f64, f64),
	/// Its coefficients now.
	k: [f64; 3],
	reversed: bool,
	saved: bool,
}

impl Subject {
	fn of(v: &DataQuestView, probe: u64) -> Option<Self> {
		sensors::ready(|all| {
			let at = all.iter().position(|p| p.id == probe)?;
			let p = &all[at];
			let about = p.about.as_ref()?;
			let unit = &about.pages[p.unit].unit;
			let in_unit = if unit.is_empty() {
				String::new()
			} else {
				format!(" ({unit})")
			};
			Some(Self {
				probe,
				title: format!("{}{in_unit}", p.name()),
				equation: about.equation,
				unit: about.unit(p.unit),
				k: v.calibration(&all, at).unwrap_or(about.pages[0].k),
				reversed: p.reversed,
				saved: v.saved_calibration(&all, at).is_some(),
			})
		})
	}

	/// TI's name and form of the equation.
	fn equation(&self) -> [String; 2] {
		let (name, form) = match self.equation {
			Equation::ModifiedPower => ("Modified Power", "K0*K1^V"),
			Equation::Quadratic => ("Quadratic", "K0+K1*V+K2*V^2"),
			_ => ("Linear", "K0+K1*V"),
		};
		[format!("Equation: {name}"), format!("Reading = {form}")]
	}

	/// How many coefficients the equation has.
	fn coefficients(&self) -> usize {
		if self.equation == Equation::Quadratic { 3 } else { 2 }
	}

	/// Coefficients in the unit shown.
	fn shown(&self, [a, b, c]: [f64; 3]) -> [f64; 3] {
		let (f, zero) = self.unit;
		match self.equation {
			Equation::ModifiedPower => [f * a, b, c],
			_ => [f * a + zero, f * b, f * c],
		}
	}

	/// The other way round.
	fn stored(&self, [a, b, c]: [f64; 3]) -> [f64; 3] {
		let (f, zero) = self.unit;
		match self.equation {
			Equation::ModifiedPower => [a / f, b, c],
			_ => [(a - zero) / f, b / f, c / f],
		}
	}

	/// The voltage the sensor gives now.
	fn volts(&self) -> Option<f64> {
		sensors::ready(|all| all.into_iter().find(|p| p.id == self.probe)?.last)
	}

	fn head(&self) -> (String, Input) {
		let l = label(&self.title, "heading");
		(String::new(), Input::Shown(l))
	}
}

/// A voltage as the box shows it.
fn volts(v: Option<f64>) -> String {
	v.map_or_else(|| "---".to_owned(), |v| format!("{v:.4} V"))
}

fn note(text: &str) -> (String, Input) {
	(text.to_owned(), Input::Note)
}

fn shown(name: &str, value: &str) -> (String, Input) {
	(name.to_owned(), Input::Shown(label(value, "")))
}

impl DataQuestView {
	/// The Calibrate menu: each sensor that can be calibrated, with its ways and their commands.
	pub(super) fn calibrations(&self) -> Vec<(String, Vec<(&'static str, String)>)> {
		sensors::ready(|all| {
			let one = |p: &&mut sensors::Probe| {
				let ways = ways(p.about.as_ref()?).iter();
				let ways: Vec<_> = ways.map(|(name, way)| (*name, format!("{way}:{}", p.id))).collect();
				(!ways.is_empty()).then(|| (p.name(), ways))
			};
			all.iter().filter_map(one).collect()
		})
	}

	/// Runs the command `calibrate-WAY` for a sensor.
	pub(super) fn calibrate(&self, way: &str, probe: u64) {
		let points = match way {
			"calibrate-two" => 2,
			"calibrate-one" => 1,
			_ => 0,
		};
		self.with_window(move |v, win| async move {
			let Some(s) = Subject::of(&v, probe) else { return };
			let got = if points == 0 {
				ask_coefficients(&win, &s).await
			} else {
				ask_points(&win, &s, points).await
			};
			let Some((k, save)) = got else { return };
			if sensors::are_busy() {
				ask(&win, TITLE, BUSY, &["OK"], 0).await;
				return;
			}
			v.set_calibration(&s, k, save);
		});
	}

	/// The sensor reads with `k` from now on. The document keeps it if `save`, and else forgets one it has.
	fn set_calibration(&self, s: &Subject, k: [f64; 3], save: bool) {
		sensors::ready(|all| {
			if let Some(p) = all.into_iter().find(|p| p.id == s.probe) {
				(p.calibration, p.zero) = (Some(k), None);
			}
		});
		if save || s.saved {
			let mut edits: Vec<VernierEdit> = self.set_up_sensors().into_iter().collect();
			let at = sensors::numbers().iter().position(|id| *id == s.probe);
			edits.extend(at.map(|sensor| VernierEdit::SetCalibration { sensor, k, saved: save }));
			self.edits("Calibrate", edits);
		}
		sensors::views().iter().for_each(DataQuestView::sensors_changed);
	}
}

/// Manual Entry: the coefficients typed, and whether the document keeps them.
async fn ask_coefficients(win: &gtk::Window, s: &Subject) -> Option<([f64; 3], bool)> {
	let mut rows = vec![s.head()];
	rows.extend(s.equation().map(|t| note(&t)));
	let (first, n) = (rows.len(), s.coefficients());
	let now = s.shown(s.k);
	rows.extend((0..n).map(|i| plain_entry(&format!("K{i}:"), &analysis::plain(now[i]))));
	rows.push(check(SAVE, s.saved));
	let checked = move |t: &[String]| match t[first..first + n].iter().all(|t| number(t).is_some()) {
		true => Ok(()),
		false => Err((WARNING, NOT_A_NUMBER.to_owned())),
	};
	let got = form(win, TITLE, rows, checked).await?;
	let mut k = now;
	for (k, t) in k.iter_mut().zip(&got[first..first + n]) {
		// A field shows fewer digits than the sensor has.
		if *t != analysis::plain(*k) {
			*k = number(t)?;
		}
	}
	Some((s.stored(k), !got[first + n].is_empty()))
}

/// Two Point and Single Point: a reference value for each voltage, then the old and the new coefficients.
async fn ask_points(win: &gtk::Window, s: &Subject, points: usize) -> Option<([f64; 3], bool)> {
	let kept: Rc<Cell<Vec<(f64, f64)>>> = Rc::default();
	let mut typed = Vec::new();
	let mut k = s.k;
	for at in 0..points {
		let before = kept.take();
		kept.set(before.clone());
		let which = match (points, at) {
			(1, _) => "the",
			(_, 0) => "the First",
			_ => "the Second",
		};
		let live = label(&volts(s.volts()), "");
		let (shown_volts, subject) = (live.downgrade(), s.clone());
		glib::timeout_add_local(Duration::from_millis(200), move || {
			let Some(l) = shown_volts.upgrade() else {
				return glib::ControlFlow::Break;
			};
			l.set_text(&volts(subject.volts()));
			glib::ControlFlow::Continue
		});
		let mut rows = vec![
			s.head(),
			note(&format!("1. Enter {which} reference value.")),
			plain_entry("Reference value:", ""),
			note("2. Wait for the voltage to stabilize, then press Keep."),
			("Voltage:".to_owned(), Input::Shown(live)),
		];
		if points == 2 {
			let first = typed.first().map_or("---", String::as_str);
			rows.push(shown("First reference:", first));
			rows.push(shown("First voltage:", &volts(before.first().map(|p| p.0))));
		}
		let (subject, store) = (s.clone(), kept.clone());
		let checked = move |t: &[String]| {
			let fault = |text: &str| Err((WARNING, text.to_owned()));
			let Some(value) = number(&t[2]) else {
				return fault(NOT_A_NUMBER);
			};
			let Some(volts) = subject.volts() else {
				return fault("The sensor was disconnected.");
			};
			let (factor, zero) = subject.unit;
			let value = if subject.reversed { -value } else { value };
			let mut all = before.clone();
			all.push((volts, (value - zero) / factor));
			if all.len() == points
				&& let Err(text) = solve(subject.equation, subject.k, &all)
			{
				return fault(text);
			}
			store.set(all);
			Ok(())
		};
		let (_, mut got) = form_with(win, TITLE, rows, checked, &["Keep"]).await?;
		typed.push(got.swap_remove(2));
		let all = kept.take();
		if all.len() == points {
			k = solve(s.equation, s.k, &all).ok()?;
		}
		kept.set(all);
	}
	let mut rows = vec![s.head()];
	rows.extend(s.equation().map(|t| note(&t)));
	for (head, k) in [("Previous Calibration:", s.k), ("New Calibration:", k)] {
		rows.push(note(head));
		let now = s.shown(k);
		rows.extend((0..s.coefficients()).map(|i| shown(&format!("K{i}:"), &analysis::plain(now[i]))));
	}
	rows.push(check(SAVE, s.saved));
	let got = form(win, TITLE, rows, |_| Ok(())).await?;
	Some((k, got.last().is_some_and(|t| !t.is_empty())))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn points_give_coefficients() {
		let near = |a: Result<[f64; 3], &str>, b: [f64; 3]| {
			let a = a.unwrap();
			assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9), "{a:?} {b:?}");
		};
		let old = [7.0, 3.0, 0.0];
		near(
			solve(Equation::Linear, old, &[(1.0, 10.0), (3.0, 20.0)]),
			[5.0, 5.0, 0.0],
		);
		near(solve(Equation::Linear, old, &[(2.0, 10.0)]), [4.0, 3.0, 0.0]);
		// 3 · 2ᵛ
		near(
			solve(Equation::ModifiedPower, old, &[(1.0, 6.0), (3.0, 24.0)]),
			[3.0, 2.0, 0.0],
		);
		for (equation, points) in [
			(Equation::Linear, [(1.0, 1.0), (1.0, 2.0)]),
			(Equation::Linear, [(1.0, 1.0), (2.0, 1.0)]),
			(Equation::ModifiedPower, [(1.0, 1.0), (2.0, 0.0)]),
			(Equation::ModifiedPower, [(1.0, 0.0), (2.0, 1.0)]),
			(Equation::ModifiedPower, [(1.0, -1.0), (2.0, 1.0)]),
		] {
			assert!(solve(equation, old, &points).is_err(), "{points:?}");
		}
	}
}
