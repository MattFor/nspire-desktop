//! A graph of a function applied to itself: each use of the parameter must not work the argument out again.

use std::time::{Duration, Instant};

use nspire_math::MathNode;
use nspire_math::eval::{Environment, UserFunction, Value, compile};
use nspire_math::format::AngleMode;

struct Logistic(MathNode, &'static str);

impl Environment for Logistic {
	fn variable(&self, _: &str) -> Option<Value> {
		None
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		(name == "f").then(|| UserFunction {
			params: vec![self.1.into()],
			body: self.0.clone(),
		})
	}
}

#[test]
fn a_parameter_named_as_the_variable_takes_its_argument() {
	let env = Logistic(nspire_math::parse("3.5*x*(1-x)").unwrap(), "x");
	let f = |x: f64| 3.5 * x * (1.0 - x);
	for (text, want) in [("f(2*x)", f(0.6)), ("f(f(x))", f(f(0.3))), ("f(x+1)", f(1.3))] {
		let g = compile(&nspire_math::parse(text).unwrap(), "x", &env, AngleMode::Radian).unwrap();
		println!("TIME {text}: {} for {want}", g.eval(0.3));
		assert!((g.eval(0.3) - want).abs() < 1e-12, "{text}: {} for {want}", g.eval(0.3));
	}
}

#[test]
fn an_iterated_function_is_cheap_to_draw() {
	let env = Logistic(nspire_math::parse("3.5*t*(1-t)").unwrap(), "t");
	for depth in [10, 14, 18, 22] {
		let text = "f(".repeat(depth) + "x" + &")".repeat(depth);
		let f = compile(&nspire_math::parse(&text).unwrap(), "x", &env, AngleMode::Radian).unwrap();
		let start = Instant::now();
		assert!(f.eval(0.3).is_finite());
		let one = start.elapsed();
		println!("TIME {depth} deep: {one:?} for one point");
		// A page takes some hundred points for each picture.
		assert!(one < Duration::from_millis(5), "{depth} deep: {one:?}");
	}
}
