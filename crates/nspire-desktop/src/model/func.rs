//! The user's `Func … EndFunc` as a function of numbers, for graphs.

use nspire_cas::{Cas, Definition, GiacCas};
use nspire_math::MathNode;
use nspire_math::eval::{NoEnvironment, Num, RealFunction, Value, evaluate};
use nspire_math::format::{AngleMode, CalculationMode, DisplaySettings};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// Set once a `Func` of the graph used up its time: the points after that have no value.
pub type TooSlow = Arc<AtomicBool>;

/// The `Func … EndFunc` `name` for a graph: the interpreter works it out at each point, with numbers only.
pub fn program(name: &str, definitions: &[(String, Definition)], angle: AngleMode, too_slow: &TooSlow) -> RealFunction {
	let too_slow = too_slow.clone();
	let (ask, asked) = mpsc::channel::<Vec<f64>>();
	let (tell, told) = mpsc::channel();
	let (name, definitions) = (name.to_owned(), definitions.to_vec());
	let settings = DisplaySettings {
		angle,
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	// The interpreter needs a large stack. The thread ends with the graph, which holds the other end.
	let thread = std::thread::Builder::new()
		.stack_size(nspire_basic::STACK)
		.spawn(move || {
			let mut cas = GiacCas::with_program(None);
			for (n, d) in definitions {
				let _ = cas.define(&n, d, &settings);
			}
			for v in asked {
				let args = v.iter().map(|x| Value::Number(Num::Approx(*x)).to_node()).collect();
				let mut io = Limited(Instant::now() + POINT);
				let y = nspire_basic::run_entry(&mut cas, &MathNode::call(&name, args), &settings, &mut io);
				let y = match y.map(|o| evaluate(&o.value, &NoEnvironment, &settings)) {
					Ok(Ok(Value::Number(n))) => n.to_f64(),
					_ => f64::NAN,
				};
				if tell.send(y).is_err() {
					return;
				}
			}
		});
	let known = Mutex::new((told, HashMap::<Vec<u64>, f64>::new(), GRAPH));
	Arc::new(move |v| {
		let Ok(mut k) = known.lock() else { return f64::NAN };
		let (told, values, left) = &mut *k;
		let key: Vec<u64> = v.iter().map(|x| x.to_bits()).collect();
		if let Some(y) = values.get(&key) {
			return *y;
		}
		if thread.is_err() || left.is_zero() || ask.send(v.to_vec()).is_err() {
			return f64::NAN;
		}
		let start = Instant::now();
		let y = told.recv().unwrap_or(f64::NAN);
		if start.elapsed() >= POINT {
			*left = left.saturating_sub(start.elapsed());
			if left.is_zero() {
				too_slow.store(true, Ordering::Relaxed);
			}
		}
		// shortcut: all points are forgotten at once; keep the newest if a slow function flickers in Pan.
		if values.len() >= 100_000 {
			values.clear();
		}
		values.insert(key, y);
		y
	})
}

/// The time for one point of a `Func`, and for all points that take so long: an endless loop must not stop the window.
const POINT: Duration = Duration::from_millis(100);
const GRAPH: Duration = Duration::from_secs(2);

/// Stops a `Func` that takes too long.
struct Limited(Instant);

impl nspire_basic::Io for Limited {
	fn disp(&mut self, _: &[MathNode]) {}

	fn request(&mut self, _: &str, _: bool) -> Option<String> {
		None
	}

	fn text(&mut self, _: &str) {}

	fn interrupted(&self) -> bool {
		Instant::now() > self.0
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A `Func` with a branch and a loop that calls another function, and one that never ends.
	#[test]
	fn values_of_a_func() {
		let func = |params: &str, lines: &[&str]| Definition::Program {
			kind: nspire_math::BlockKind::Func,
			params: vec![params.to_owned()],
			lines: lines.iter().map(|l| (*l).to_owned()).collect(),
		};
		let body = nspire_math::parse("z^2").expect("valid");
		let definitions = [
			(
				"sq".to_owned(),
				Definition::Function {
					params: vec!["z".into()],
					body,
				},
			),
			(
				"g".to_owned(),
				func(
					"x",
					&[
						"Local i,s",
						"If x<0 Then",
						"Return sin(90)",
						"EndIf",
						"s:=0",
						"For i,1,3",
						"s:=s+sq(i*x)",
						"EndFor",
						"Return s",
					],
				),
			),
			("h".to_owned(), func("x", &["While true", "EndWhile"])),
			("undefined".to_owned(), func("x", &["Return x*nothing"])),
		];
		let slow = TooSlow::default();
		let g = program("g", &definitions, AngleMode::Degree, &slow);
		assert_eq!([g(&[-1.0]), g(&[0.5]), g(&[2.0])], [1.0, 3.5, 56.0]);
		assert!(program("undefined", &definitions, AngleMode::Radian, &slow)(&[1.0]).is_nan());
		assert!(!slow.load(Ordering::Relaxed));
		let start = Instant::now();
		let h = program("h", &definitions, AngleMode::Radian, &slow);
		assert!((0..1000).all(|x| h(&[f64::from(x)]).is_nan()));
		assert!(slow.load(Ordering::Relaxed));
		assert!(start.elapsed() < 3 * GRAPH, "{:?}", start.elapsed());
	}
}
