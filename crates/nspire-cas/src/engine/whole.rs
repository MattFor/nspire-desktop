//! A check with numbers that the answer to a system solves it and leaves out no line of solutions. The engine puts
//! single points in the place of x=y+2*n*π.

use super::systems::{equations_of, in_size, rows_of};
use super::*;
use nspire_math::eval::{CompiledFunction, NoEnvironment, Slot, compile_with};

/// The sides of the equations as functions of the unknowns.
struct System<'a> {
	sides: Vec<MathNode>,
	unknowns: &'a [MathNode],
	s: &'a DisplaySettings,
	/// The sides compiled, with a slot for each unknown; `None` when one does not compile.
	compiled: Option<(Vec<Slot>, Vec<CompiledFunction>)>,
}

impl<'a> System<'a> {
	fn new(sides: Vec<MathNode>, unknowns: &'a [MathNode], s: &'a DisplaySettings) -> Self {
		let names: Option<Vec<&str>> = (unknowns.iter())
			.map(|u| match u {
				MathNode::Symbol(v) => Some(v.as_str()),
				_ => None,
			})
			.collect();
		let compiled = names.and_then(|names| {
			let slots: Vec<(&str, Slot)> = names.into_iter().map(|v| (v, Slot::default())).collect();
			let functions = (sides.iter())
				.map(|n| compile_with(n, "\u{1}", &slots, &NoEnvironment, s.angle).ok())
				.collect::<Option<Vec<_>>>()?;
			Some((slots.into_iter().map(|(_, slot)| slot).collect(), functions))
		});
		Self {
			sides,
			unknowns,
			s,
			compiled,
		}
	}

	fn at(&self, p: &[f64]) -> Option<Vec<f64>> {
		if let Some((slots, functions)) = &self.compiled {
			slots.iter().zip(p).for_each(|(slot, v)| slot.set(*v));
			return (functions.iter().map(|f| Some(f.eval(0.0)).filter(|v| v.is_finite()))).collect();
		}
		let put = |n: &MathNode| {
			(self.unknowns.iter().zip(p)).fold(n.clone(), |n, (u, v)| match u {
				MathNode::Symbol(u) => substitute(&n, u, &commands::float(*v)),
				_ => n,
			})
		};
		self.sides.iter().map(|n| solve::value_of(&put(n), self.s)).collect()
	}

	/// Whether `p` is a solution with no other beside it: the slopes there are independent. Each side is measured by the
	/// size of its terms and each step by its place: x=2.3*10^6 and y=2.2*10^(−6) solve x*y=5 as well as 1 and 5 do.
	fn alone(&self, p: &[f64], sizes: &[f64]) -> bool {
		let at = |p: &[f64]| -> Option<Vec<f64>> { Some(self.at(p)?.iter().zip(sizes).map(|(v, t)| v / t).collect()) };
		if !at(p).is_some_and(|f| f.iter().all(|v| v.abs() < 1e-9)) {
			return false;
		}
		let mut apart: Vec<Vec<f64>> = Vec::new();
		(0..p.len()).all(|k| {
			let beside = |far: f64| {
				let mut q = p.to_vec();
				q[k] += far * if p[k] == 0.0 { 1.0 } else { p[k] };
				at(&q)
			};
			let (Some(a), Some(b)) = (beside(1e-6), beside(-1e-6)) else {
				return false;
			};
			let mut slope: Vec<f64> = a.iter().zip(&b).map(|(a, b)| (a - b) / 2e-6).collect();
			for o in &apart {
				let along: f64 = slope.iter().zip(o).map(|(a, b)| a * b).sum();
				slope.iter_mut().zip(o).for_each(|(v, o)| *v -= along * o);
			}
			let length = slope.iter().map(|v| v * v).sum::<f64>().sqrt();
			apart.push(slope.iter().map(|v| v / length).collect());
			length > 1e-4
		})
	}

	/// A solution near `p`, by steps of least squares.
	fn near(&self, p: Vec<f64>) -> Option<Vec<f64>> {
		let size = |f: &[f64]| f.iter().map(|v| v * v).sum::<f64>();
		let (mut p, mut damp) = (p, 1e-3);
		let mut f = self.at(&p)?;
		for _ in 0..80 {
			if size(&f) < 1e-22 {
				return Some(p);
			}
			let mut slopes = Vec::new();
			for k in 0..p.len() {
				let h = 1e-6 * (1.0 + p[k].abs());
				let mut moved = [p.clone(), p.clone()];
				moved[0][k] += h;
				moved[1][k] -= h;
				let (a, b) = (self.at(&moved[0])?, self.at(&moved[1])?);
				slopes.push(a.iter().zip(&b).map(|(a, b)| (a - b) / (2.0 * h)).collect::<Vec<_>>());
			}
			let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
			let trace: f64 = slopes.iter().map(|c| dot(c, c)).sum();
			let rows = (0..p.len()).map(|i| {
				let mut row: Vec<f64> = slopes.iter().map(|c| dot(&slopes[i], c)).collect();
				row[i] += damp * trace + 1e-30;
				row.push(-dot(&slopes[i], &f));
				row
			});
			let step = commands::stats::solve(rows.collect())?;
			let next: Vec<f64> = p.iter().zip(&step).map(|(a, b)| a + b).collect();
			match self.at(&next) {
				Some(g) if size(&g) < size(&f) => {
					(p, f) = (next, g);
					damp = (damp / 10.0).max(1e-9);
				}
				_ if damp > 1e6 => return None,
				_ => damp *= 10.0,
			}
		}
		None
	}
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
	a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}

impl GiacCas {
	/// Whether the answer `r` to solve or zeros of a system has a row that does not solve it, or lacks solutions
	/// beside its rows. A system with other names than its unknowns has no such check.
	pub(super) fn is_not_whole(&self, n: &MathNode, r: &MathNode, s: &DisplaySettings) -> bool {
		self.lacks_solutions(n, r, &[], s)
	}

	/// The same for an answer between bounds, which leaves out what does not meet them.
	pub(super) fn lacks_solutions(&self, n: &MathNode, r: &MathNode, conds: &[&MathNode], s: &DisplaySettings) -> bool {
		let MathNode::Call { name, args } = n else { return false };
		let zeros = name.eq_ignore_ascii_case("zeros");
		let [what, MathNode::List(unknowns)] = args.as_slice() else {
			return false;
		};
		let free = |u: &MathNode| matches!(u, MathNode::Symbol(v) if self.find(v).is_none());
		if unknowns.len() < 2 || !zeros && !name.eq_ignore_ascii_case("solve") || !unknowns.iter().all(free) {
			return false;
		}
		let Some(equations) = equations_of(zeros, what) else {
			return false;
		};
		let side = |e: &MathNode| match e {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => {
				let d = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
				Some(in_size(
					self.with_definitions(&self.recall(&d), calculus::DEPTH),
					unknowns,
					s,
				))
			}
			_ => None,
		};
		let Some(sides) = equations.iter().map(side).collect::<Option<Vec<_>>>() else {
			return false;
		};
		// Of a letter that has a number here.
		let left_out = |c: &&MathNode| matches!(evaluate(c, &self.env(), s), Ok(Value::Bool(false)));
		if conds.iter().any(left_out) {
			return false;
		}
		// x^2-2*10^12*x+(10^12)^2-1 is far from 0 at its root 10^12+1 in doubles.
		let sizes = |p: &[f64]| -> Vec<f64> {
			let there = |d: &MathNode| {
				(unknowns.iter().zip(p)).fold(d.clone(), |d, (u, v)| match u {
					MathNode::Symbol(u) => substitute(&d, u, &commands::float(*v)),
					_ => d,
				})
			};
			(sides.iter()).map(|d| systems::size_of_terms(&there(d), s)).collect()
		};
		let rounding = |p: &[f64]| sizes(p).into_iter().map(|t| 1e-13 * t);
		let system = System::new(sides.clone(), unknowns, s);
		let Some(rows) = rows_of(r, unknowns) else { return false };
		// Not at an end of the bounds: a number does not tell on which side it is.
		let around: [fn(f64) -> f64; 3] = [|v| v + 1e-6, |v| v - 1e-6, |v| (v * 1e9).round() / 1e9];
		let meets = |p: &[f64]| {
			conds.iter().all(|c| {
				around.iter().all(|by| {
					let at = (unknowns.iter().zip(p)).fold((*c).clone(), |c, (u, v)| match u {
						MathNode::Symbol(u) => substitute(&c, u, &commands::float(by(*v))),
						_ => c,
					});
					matches!(evaluate(&at, &self.env(), s), Ok(Value::Bool(true)))
				})
			})
		};
		let mut found = (0..24u32).filter_map(|k| {
			let (k, size) = (f64::from(k), if k < 12 { 3.0 } else { 8.0 });
			let start = |j: usize| size * (1.7 + 2.3 * k + (4.1 + 1.1 * k) * j as f64).sin();
			let found = system.near((0..unknowns.len()).map(start).collect());
			found.filter(|p| p.iter().all(|v| v.abs() < 20.0) && meets(p))
		});
		if rows.is_empty() {
			return found.next().is_some();
		}
		let arbitrary = |n: &MathNode, kind: char| free_names(n).into_iter().filter(move |v| v.starts_with(kind));
		let place = |row: &[MathNode], count: i32, letter: f64| -> Option<Vec<f64>> {
			let put = |v: &MathNode| {
				let v = (arbitrary(v, nspire_math::chars::ARB_INT))
					.fold(v.clone(), |n, c| substitute(&n, &c, &commands::float(f64::from(count))));
				let v = (arbitrary(&v, nspire_math::chars::ARB_REAL))
					.fold(v.clone(), |n, c| substitute(&n, &c, &commands::float(letter)));
				solve::value_of(&v, s)
			};
			row.iter().map(put).collect()
		};
		let mut points = Vec::new();
		for row in &rows {
			// √(1-c^2) and √(c-1) have values for some letters only.
			let letter = [0.531_807, 1.718_281, -0.613_702, -2.312_419, 7.392_015];
			let Some(letter) = letter.into_iter().find(|c| place(row, 0, *c).is_some()) else {
				continue;
			};
			for count in [0, 1] {
				let Some(p) = place(row, count, letter) else { continue };
				let Some(f) = system.at(&p) else { continue };
				let slack = 1e-5 * (1.0 + p.iter().fold(0.0, |m: f64, v| m.max(v.abs())));
				if f.iter().zip(rounding(&p)).any(|(v, r)| v.abs() > slack + r) {
					// A steep side: the place is right when a solution is next to it.
					if system.near(p.clone()).is_none_or(|q| distance(&p, &q) > slack) {
						return true;
					}
				}
				if count == 0
					&& !row
						.iter()
						.any(|v| arbitrary(v, nspire_math::chars::ARB_REAL).next().is_some())
				{
					points.push(p);
				}
			}
		}
		// ℯ^(−x^2) comes near 0 at any large x: a solution is where the steps come back to.
		let back = |p: &Vec<f64>| {
			[0.1, -0.1].into_iter().any(|far| {
				let beside = system.near(p.iter().map(|v| v + far).collect());
				beside.is_some_and(|q| distance(p, &q) < 1e-4)
			})
		};
		let single = points.len() == rows.len() && rows.iter().flatten().all(|v| free_names(v).is_empty());
		if single && found.any(|p| points.iter().all(|q| distance(&p, q) > 1e-2) && back(&p)) {
			return true;
		}
		// On a line there are solutions at each small distance. x*y is the same double at 10^8 and beside it.
		conds.is_empty()
			&& points.iter().any(|p| {
				let told = rounding(p).all(|r| r < 1.0) && !system.alone(p, &sizes(p));
				told && (0..2 * p.len()).any(|k| {
					[0.1, 0.037].into_iter().all(|far| {
						let mut q = p.clone();
						q[k / 2] += if k % 2 == 0 { far } else { -far };
						let found = system.near(q);
						found.is_some_and(|q| {
							let gap = distance(&q, p);
							gap > far / 3.0 && gap < 3.0 * far && points.iter().all(|o| distance(&q, o) > far / 10.0)
						})
					})
				})
			})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_solution_is_alone_at_each_size() {
		let s = DisplaySettings::default();
		let unknowns = [MathNode::sym("x"), MathNode::sym("y")];
		let sides = |all: [String; 2]| all.map(|e| nspire_math::parse(&e).unwrap()).to_vec();
		for k in -30..=30 {
			let y = 2.2 * 10f64.powi(k);
			let x = 5.0 / y;
			let system = sides(["x*y-5".into(), format!("y-2.2*10^({k})").replace("(-", "(−")]);
			let system = System::new(system, &unknowns, &s);
			assert!(system.alone(&[x, y], &[5.0, y]), "{k}");
			for wrong in [[x * 1.001, y], [x, y * 1.001], [x * 1.001, y / 1.001]] {
				assert!(!system.alone(&wrong, &[5.0, y]), "{k}: {wrong:?}");
			}
		}
		let line = System::new(sides(["x*y-1".into(), "x^2*y^2-1".into()]), &unknowns, &s);
		assert!(!line.alone(&[1e6, 1e-6], &[1.0, 1.0]));
	}
}
