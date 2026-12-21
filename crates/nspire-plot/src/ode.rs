//! Solution curves of a system of first-order differential equations through an initial condition, by Euler's method
//! or Runge-Kutta.

/// How a solution is followed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Method {
	/// Euler's method, with this many steps between two plotted points.
	Euler(u32),
	/// Runge-Kutta (3rd order with a 2nd order check), with this error tolerance.
	RungeKutta(f64),
}

/// The derivatives at `x` of the unknowns `y`, one per unknown.
pub type System<'a> = &'a dyn Fn(f64, &[f64]) -> Vec<f64>;

/// A solution's points: x and the unknowns there.
pub type Solution = Vec<(f64, Vec<f64>)>;

/// Plotted points on each side of the initial condition, and evaluations for each side.
const MAX_POINTS: usize = 10_000;
const MAX_WORK: usize = 200_000;

/// The solution through `y0` at `x0`, a point each `step`, from `range[0]` to `range[1]` (each end is reached exactly).
/// It stops where the unknowns leave the numbers.
pub fn solve(f: System, (x0, y0): (f64, &[f64]), range: [f64; 2], step: f64, method: Method) -> Solution {
	let usable = [x0, range[0], range[1], step].iter().all(|v| v.is_finite());
	if !usable || step == 0.0 {
		return Vec::new();
	}
	let step = step.abs();
	let mut left = side(f, (x0, y0), range[0].min(x0), -step, method);
	left.reverse();
	left.push((x0, y0.to_vec()));
	left.extend(side(f, (x0, y0), range[1].max(x0), step, method));
	left.retain(|p| (range[0]..=range[1]).contains(&p.0));
	left
}

/// The points from the initial condition (left out) to `end`, `step` signed.
fn side(f: System, (x0, y0): (f64, &[f64]), end: f64, step: f64, method: Method) -> Solution {
	let count = ((end - x0) / step).ceil().min(MAX_POINTS as f64) as usize;
	let mut out = Vec::with_capacity(count);
	let (mut x, mut y) = (x0, y0.to_vec());
	let mut work = MAX_WORK;
	// The adaptive step goes on from one plotted point to the next.
	let mut h = step;
	for i in 1..=count {
		let to = x0 + step * i as f64;
		let to = if step > 0.0 { to.min(end) } else { to.max(end) };
		let next = match method {
			Method::Euler(n) => euler(f, (x, &y), to, n.max(1), &mut work),
			Method::RungeKutta(tolerance) => runge_kutta(f, (x, &y), to, &mut h, tolerance, &mut work),
		};
		let Some(next) = next.filter(|y| y.iter().all(|v| v.is_finite())) else {
			break;
		};
		(x, y) = (to, next);
		out.push((x, y.clone()));
	}
	out
}

fn along(y: &[f64], terms: &[(f64, &[f64])]) -> Vec<f64> {
	(0..y.len())
		.map(|i| {
			y[i] + terms
				.iter()
				.map(|(h, k)| h * k.get(i).copied().unwrap_or(f64::NAN))
				.sum::<f64>()
		})
		.collect()
}

fn euler(f: System, (x, y): (f64, &[f64]), to: f64, steps: u32, work: &mut usize) -> Option<Vec<f64>> {
	let h = (to - x) / f64::from(steps);
	let mut y = y.to_vec();
	for i in 0..steps {
		*work = work.checked_sub(1)?;
		y = along(&y, &[(h, &f(x + h * f64::from(i), &y))]);
	}
	Some(y)
}

/// Bogacki and Shampine's pair, the step halved or doubled to keep the error of each step under `tolerance`.
fn runge_kutta(
	f: System,
	(mut x, y): (f64, &[f64]),
	to: f64,
	h: &mut f64,
	tolerance: f64,
	work: &mut usize,
) -> Option<Vec<f64>> {
	let mut y = y.to_vec();
	let tolerance = if tolerance > 0.0 { tolerance } else { 1e-3 };
	while x != to {
		*work = work.checked_sub(4)?;
		let last = h.abs() >= (to - x).abs();
		let step = if last { to - x } else { *h };
		let k1 = f(x, &y);
		let k2 = f(x + step / 2.0, &along(&y, &[(step / 2.0, &k1)]));
		let k3 = f(x + step * 0.75, &along(&y, &[(step * 0.75, &k2)]));
		let next = along(
			&y,
			&[(step * 2.0 / 9.0, &k1), (step / 3.0, &k2), (step * 4.0 / 9.0, &k3)],
		);
		let k4 = f(x + step, &next);
		let zero = vec![0.0; y.len()];
		let error = along(
			&zero,
			&[
				(step * -5.0 / 72.0, &k1),
				(step / 12.0, &k2),
				(step / 9.0, &k3),
				(step / -8.0, &k4),
			],
		)
		.iter()
		.fold(
			0.0f64,
			|m, e| if e.is_finite() { m.max(e.abs()) } else { f64::INFINITY },
		);
		if error > tolerance {
			*h = step / 2.0;
			// Too small to move x: the solution ends here.
			if x + *h == x {
				return None;
			}
			continue;
		}
		x = if last { to } else { x + step };
		y = next;
		if error < tolerance / 16.0 && !last {
			*h *= 2.0;
		}
	}
	Some(y)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn runge_kutta_follows_the_exact_solution_both_ways() {
		// y' = 0.2 y, y(0) = 1.
		let s = solve(
			&|_, y| vec![0.2 * y[0]],
			(0.0, &[1.0]),
			[-10.0, 10.0],
			0.1,
			Method::RungeKutta(1e-3),
		);
		assert_eq!(s.len(), 201);
		assert!((s[0].0 + 10.0).abs() < 1e-9 && s[200].0 == 10.0);
		assert!(
			s.iter()
				.all(|(x, y)| (y[0] - (0.2 * x).exp()).abs() < 0.01 * (0.2 * x).exp())
		);
		// A system: y1' = y2, y2' = −y1 is a circle.
		let s = solve(
			&|_, y| vec![y[1], -y[0]],
			(0.0, &[0.0, 1.0]),
			[0.0, 6.0],
			0.1,
			Method::RungeKutta(1e-6),
		);
		assert!(
			s.iter()
				.all(|(x, y)| (y[0] - x.sin()).abs() < 1e-4 && (y[1] - x.cos()).abs() < 1e-4)
		);
	}

	#[test]
	fn eulers_method_takes_its_steps() {
		let s = solve(&|_, y| vec![y[0]], (0.0, &[1.0]), [0.0, 1.0], 0.5, Method::Euler(1));
		assert_eq!(s, [(0.0, vec![1.0]), (0.5, vec![1.5]), (1.0, vec![2.25])]);
		let s = solve(&|_, y| vec![y[0]], (0.0, &[1.0]), [0.0, 0.5], 0.5, Method::Euler(2));
		assert_eq!(s[1].1, [1.5625]);
	}

	#[test]
	fn a_solution_ends_at_a_pole_and_work_is_bounded() {
		// y' = y², y(0) = 1: a pole at x = 1.
		let s = solve(
			&|_, y| vec![y[0] * y[0]],
			(0.0, &[1.0]),
			[0.0, 10.0],
			0.1,
			Method::RungeKutta(1e-3),
		);
		assert!(s.last().is_some_and(|(x, _)| *x < 1.2), "{:?}", s.last());
		let s = solve(&|_, _| vec![1.0], (0.0, &[0.0]), [0.0, 1e9], 1e-9, Method::Euler(1));
		assert_eq!(s.len(), MAX_POINTS + 1);
		assert!(solve(&|_, _| vec![1.0], (0.0, &[0.0]), [0.0, 1.0], 0.0, Method::Euler(1)).is_empty());
		assert!(solve(&|_, _| Vec::new(), (0.0, &[0.0]), [0.0, 1.0], 0.5, Method::Euler(1)).len() == 1);
	}
}
