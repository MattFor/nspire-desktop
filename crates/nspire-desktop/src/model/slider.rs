//! The slider's logic: its grid of values, what the keys and a drag give, animation, the names of new sliders and
//! the undefined parameters Create Sliders asks for.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use nspire_doc::sym::{VarKind, Variable, same_name};
use nspire_math::eval::{NoEnvironment, compile};
use nspire_math::format::AngleMode;
use nspire_math::{BinaryOp, DERIVATIVE, INTEGRAL, MathNode, PRODUCT, SUM};

/// TI makes at most this many sliders for one function.
pub const MAX_CREATED: usize = 4;

/// A page shows at most this many sliders; a file can hold any number, and each is a widget with its texts.
pub const MAX_SHOWN: usize = 50;

/// The time between two values of an animated slider.
pub const TICK: std::time::Duration = std::time::Duration::from_millis(500);

/// `v` to TI's 14 significant digits, so 0.1 added three times is 0.3.
pub fn round14(v: f64) -> f64 {
	format!("{v:.13e}").parse().unwrap_or(v)
}

/// A slider's numbers: its range, and its step with Automatic resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
	/// Minimum.
	pub min: f64,
	/// Maximum.
	pub max: f64,
	/// Step Size.
	pub step: f64,
}

/// A key that changes the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
	/// One step down.
	Down,
	/// One step up.
	Up,
	/// The lowest value.
	Home,
	/// The highest value.
	End,
	/// The next lower of TI's three page points.
	PageDown,
	/// The next higher of TI's three page points.
	PageUp,
}

impl Scale {
	/// The scale of a range; a `step` that is not above zero is Automatic, a tenth of the range.
	pub fn new(min: f64, max: f64, step: f64) -> Option<Scale> {
		let step = if step > 0.0 { step } else { round14((max - min) / 10.0) };
		(min.is_finite() && max.is_finite() && step.is_finite() && min < max && step > 0.0).then_some(Scale {
			min,
			max,
			step,
		})
	}

	/// The ends of the grid, which stands on the current value: whole steps from it to either end of the range.
	fn ends(&self, value: f64) -> (f64, f64) {
		let v = value.clamp(self.min, self.max);
		// A millionth of a step: 0.3 / 0.1 is just below 3.
		let steps = |d: f64| (d / self.step + 1e-6).floor() * self.step;
		(round14(v - steps(v - self.min)), round14(v + steps(self.max - v)))
	}

	/// The grid value nearest to `to`; half way between two it is the upper one.
	pub fn snap(&self, value: f64, to: f64) -> f64 {
		let (low, high) = self.ends(value);
		if to <= low {
			return low;
		}
		round14(low + ((to - low) / self.step + 0.5 + 1e-9).floor() * self.step).clamp(low, high)
	}

	/// The value after a key; `None` when it does not change. A value outside the range goes to its nearest end.
	pub fn moved(&self, value: f64, key: Move) -> Option<f64> {
		let (low, high) = self.ends(value);
		if value < self.min || value > self.max {
			return Some(if value < self.min { low } else { high });
		}
		// TI does not add the minimum to the third point, so on −5 to 5 Page Down goes from 5 to 0.
		let point = |k: u8| {
			let from = if k == 3 { 0.0 } else { self.min };
			self.snap(value, from + (self.max - self.min) * f64::from(k) / 4.0)
		};
		let new = match key {
			Move::Down => round14(value - self.step).max(low),
			Move::Up => round14(value + self.step).min(high),
			Move::Home => low,
			Move::End => high,
			Move::PageDown => (1..4).rev().map(point).find(|&p| p < value).unwrap_or(low),
			Move::PageUp => (1..4).map(point).find(|&p| p > value).unwrap_or(high),
		};
		(new != value).then_some(new)
	}

	/// The next value of an animation: one step on, from the top back to the bottom.
	pub fn next(&self, value: f64) -> f64 {
		let (low, high) = self.ends(value);
		let v = round14(value + self.step);
		if v > high || v < low { low } else { v }
	}

	/// Where `value` stands on the track, 0 to 1.
	pub fn position(&self, value: f64) -> f64 {
		((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
	}

	/// The grid value at `position` on the track.
	pub fn at(&self, value: f64, position: f64) -> f64 {
		self.snap(value, self.min + (self.max - self.min) * position.clamp(0.0, 1.0))
	}
}

/// The newest value a drag asked for, handed out one at a time: a value that arrives while the last one is still
/// computed replaces the one waiting, so work never queues.
#[derive(Debug, Default)]
pub struct Latest<T> {
	waiting: RefCell<Option<T>>,
	busy: Cell<bool>,
}

impl<T> Latest<T> {
	/// Ask for `v`; `true` when the caller must start working through [`Latest::take`].
	pub fn want(&self, v: T) -> bool {
		self.waiting.replace(Some(v));
		!self.busy.replace(true)
	}

	/// Drop the value that waits.
	pub fn forget(&self) {
		self.waiting.take();
	}

	/// Whether a value is being worked on.
	pub fn busy(&self) -> bool {
		self.busy.get()
	}

	/// The value to work on now; `None` ends the work.
	pub fn take(&self) -> Option<T> {
		let v = self.waiting.take();
		self.busy.set(v.is_some());
		v
	}
}

/// TI's name for a new slider: the first of `v1`, `v2`, … that neither a variable nor a slider has.
pub fn free_name<'a>(taken: impl Iterator<Item = &'a str> + Clone) -> String {
	(1..)
		.map(|n| format!("v{n}"))
		.find(|n| !taken.clone().any(|t| same_name(t, n)))
		.unwrap_or_default()
}

/// Calls whose second argument runs over values of its own.
const BINDING: &[&str] = &[
	SUM, PRODUCT, INTEGRAL, DERIVATIVE, "seq", "limit", "nint", "nsolve", "solve", "zeros",
];

/// The names `n` needs a value for: neither the functions it calls nor what a sum, an integral or the like runs over.
fn needed(n: &MathNode, out: &mut BTreeSet<String>) {
	match n {
		MathNode::Symbol(s) => {
			out.insert(s.to_lowercase());
		}
		MathNode::Call { name, args } => {
			let mut inner = BTreeSet::new();
			args.iter().for_each(|a| needed(a, &mut inner));
			if let Some(MathNode::Symbol(v)) = args.get(1)
				&& BINDING.contains(&name.to_lowercase().as_str())
			{
				inner.remove(&v.to_lowercase());
			}
			out.append(&mut inner);
		}
		MathNode::List(items) => items.iter().for_each(|a| needed(a, out)),
		MathNode::Matrix(rows) => rows.iter().flatten().for_each(|a| needed(a, out)),
		MathNode::Index { base, indices } => {
			needed(base, out);
			indices.iter().for_each(|a| needed(a, out));
		}
		MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => needed(arg, out),
		// `f|t=x`: the condition gives t its value.
		MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} => {
			let mut inner = BTreeSet::new();
			needed(lhs, &mut inner);
			given(rhs, &mut inner);
			out.append(&mut inner);
		}
		MathNode::Binary { lhs, rhs, .. } => {
			needed(lhs, out);
			needed(rhs, out);
		}
		_ => {}
	}
}

/// Takes the names that `condition` sets from `out`, and adds those that it needs.
fn given(condition: &MathNode, out: &mut BTreeSet<String>) {
	match condition {
		MathNode::Binary {
			op: BinaryOp::And,
			lhs,
			rhs,
		} => {
			given(lhs, out);
			given(rhs, out);
		}
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if matches!(**lhs, MathNode::Symbol(_)) => {
			let mut set = BTreeSet::new();
			needed(lhs, &mut set);
			out.retain(|n| !set.contains(n));
			needed(rhs, out);
		}
		c => needed(c, out),
	}
}

/// The names in `body` that have no value: not one of `params`, not a variable, a constant or a unit.
pub fn undefined(body: &MathNode, params: &[&str], vars: &[Variable]) -> Vec<String> {
	let mut names = BTreeSet::new();
	needed(body, &mut names);
	names
		.into_iter()
		.filter(|n| !params.iter().any(|p| same_name(p, n)) && !vars.iter().any(|v| same_name(&v.name, n)))
		.filter(|n| !n.starts_with(['_', '@', '#']) && nspire_doc::sym::valid_name(n))
		.collect()
}

/// Whether a slider can drive `v`: a number, or an expression with a number as its value (`2*π`).
pub fn numeric(v: &Variable) -> bool {
	match v.kind {
		VarKind::Number => true,
		// No name is the variable of this "function": `x+1` does not compile.
		VarKind::Expression => nspire_math::parse(&v.value)
			.ok()
			.and_then(|n| compile(&n, "", &NoEnvironment, AngleMode::Radian).ok())
			.is_some_and(|f| f.eval(0.0).is_finite()),
		_ => false,
	}
}

/// The left and top edges (0 to 1 of the page) of `n` sliders made together, as TI stacks them: near the left edge,
/// around the middle, spread over the page when they do not fit.
pub fn stacked(n: usize) -> Vec<[f64; 2]> {
	const HEIGHT: f64 = 56.0 / 212.0;
	let total = HEIGHT * n as f64;
	let (top, pitch) = if total <= 0.9 {
		(0.5 - total / 2.0, HEIGHT)
	} else {
		(0.05, (0.9 - HEIGHT) / (n.max(2) - 1) as f64)
	};
	(0..n).map(|i| [23.0 / 318.0, top + pitch * i as f64]).collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	const TI: Scale = Scale {
		min: -5.0,
		max: 5.0,
		step: 1.0,
	};

	#[test]
	fn automatic_step_is_a_tenth_and_bad_ranges_are_refused() {
		assert_eq!(Scale::new(-5.0, 5.0, 0.0), Some(TI));
		assert_eq!(Scale::new(0.0, 0.3, 0.0).map(|s| s.step), Some(0.03));
		assert_eq!(Scale::new(5.0, 5.0, 0.0), None);
		assert_eq!(Scale::new(5.0, -5.0, 1.0), None);
		assert_eq!(Scale::new(f64::NAN, 5.0, 1.0), None);
	}

	#[test]
	fn keys_step_and_stop_at_the_ends() {
		assert_eq!(TI.moved(1.0, Move::Up), Some(2.0));
		assert_eq!(TI.moved(1.0, Move::Down), Some(0.0));
		assert_eq!(TI.moved(5.0, Move::Up), None);
		assert_eq!(TI.moved(1.0, Move::Home), Some(-5.0));
		assert_eq!(TI.moved(1.0, Move::End), Some(5.0));
		// The page points of −5 to 5 on the grid of 1 are −2, 0 and 5.
		assert_eq!(TI.moved(-5.0, Move::PageUp), Some(-2.0));
		assert_eq!(TI.moved(1.0, Move::PageUp), Some(5.0));
		assert_eq!(TI.moved(5.0, Move::PageUp), None);
		assert_eq!(TI.moved(5.0, Move::PageDown), Some(0.0));
		assert_eq!(TI.moved(0.0, Move::PageDown), Some(-2.0));
		assert_eq!(TI.moved(-2.0, Move::PageDown), Some(-5.0));
		assert_eq!(TI.moved(9.0, Move::Down), Some(5.0));
		assert_eq!(TI.moved(-9.0, Move::Up), Some(-5.0));
	}

	#[test]
	fn the_grid_stands_on_the_value() {
		let s = Scale::new(0.0, 1.0, 0.3).unwrap();
		assert_eq!(s.snap(0.5, 0.0), 0.2);
		assert_eq!(s.snap(0.5, 1.0), 0.8);
		assert_eq!(s.snap(0.5, 0.6), 0.5);
		assert_eq!(s.at(0.5, 0.66), 0.8);
		// Decimal steps stay decimal over the whole range.
		let s = Scale::new(0.0, 1.0, 0.1).unwrap();
		let mut v = 0.0;
		let mut seen = vec![v];
		while let Some(n) = s.moved(v, Move::Up) {
			v = n;
			seen.push(v);
		}
		assert_eq!(seen, [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0]);
	}

	#[test]
	fn an_animation_starts_again_at_the_bottom() {
		assert_eq!(TI.next(4.0), 5.0);
		assert_eq!(TI.next(5.0), -5.0);
	}

	#[test]
	fn a_burst_of_values_computes_the_first_and_the_last() {
		let l = Latest::default();
		let mut computed = Vec::new();
		assert!(l.want(0));
		let first = l.take();
		for v in 1..300 {
			assert!(!l.want(v), "no second worker while one is busy");
		}
		computed.extend(first);
		while let Some(v) = l.take() {
			computed.push(v);
		}
		assert_eq!(computed, [0, 299]);
		assert!(l.want(300), "idle again");
	}

	#[test]
	fn undefined_names_are_the_parameters_without_a_value() {
		let var = |n: &str| Variable::new(n, VarKind::Number, "1");
		let body = nspire_math::parse("a*x^2+b*x+c+\u{3c0}").unwrap();
		assert_eq!(undefined(&body, &["x"], &[var("B")]), ["a", "c"]);
		let of = |t: &str| undefined(&nspire_math::parse(t).unwrap(), &["x"], &[]).join(" ");
		assert_eq!(of("a*sin(b*x)+f1(x)"), "a b");
		assert_eq!(of("\u{2211}(k*x^m,k,1,n)"), "m n");
		assert_eq!(of("\u{222b}(t^2,t,0,x)+piecewise(c,x<0,{d}[1],x>0)"), "c d");
		assert_eq!(of("nDeriv(t*t,t)|t=x"), "");
		assert_eq!(of("a*t|t=b*x and a=2 and x>c"), "b c");
		assert_eq!(free_name(["V1", "v3"].into_iter()), "v2");
	}

	#[test]
	fn a_slider_takes_a_number_and_an_expression_with_a_number() {
		let of = |kind, value| numeric(&Variable::new("a", kind, value));
		assert!(of(VarKind::Number, "1/3"));
		assert!(of(VarKind::Expression, "2*π"));
		assert!(of(VarKind::Expression, "√(2)"));
		assert!(!of(VarKind::Expression, "x+1"));
		assert!(!of(VarKind::Expression, "5.*_m"));
		assert!(!of(VarKind::Expression, "∞"));
		assert!(!of(VarKind::List, "{1,2}"));
	}

	#[test]
	fn sliders_made_together_do_not_overlap() {
		// TI puts two at Y 50 and 106 of 212.
		let tops: Vec<f64> = stacked(2).iter().map(|p| (p[1] * 212.0).round()).collect();
		assert_eq!(tops, [50.0, 106.0]);
		assert!(stacked(4)[3][1] + 56.0 / 212.0 <= 0.951);
	}
}
