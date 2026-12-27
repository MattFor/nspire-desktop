//! Places where an entry and its answer can differ: the ends that each of them has, beside these, between them and far
//! out. The letters get their numbers in the same way, from the conditions on them.

use super::ranged::Ranged;
use super::*;

/// So close to the size of its terms a difference is rounding alone.
const ROUNDING: f64 = 1e-12;
/// More ends than these, as those of a wave, tell no more.
const MOST_ENDS: usize = 24;
/// Rows of numbers for several letters.
const MOST_ROWS: usize = 200;
/// Rows of numbers that are tried at the ends alone.
const SPREAD: usize = 120;
/// Numbers in an entry up to this size are among the samples of the letters.
const COVERED: f64 = 30.0;

/// Places by the ends `at` in ascending order: beside each, and in the part before, between and after them.
pub(super) struct Places {
	pub(super) at: Vec<f64>,
	pub(super) beside: Vec<f64>,
	pub(super) inside: Vec<f64>,
}

/// Places up to 10^8, each a third further out than the one before.
pub(super) fn far_out() -> impl Iterator<Item = f64> {
	(-8..=70).map(|k| 1.3f64.powi(k))
}

impl Places {
	pub(super) fn of(at: Vec<f64>) -> Self {
		let mut places = Places {
			beside: Vec::new(),
			inside: Vec::new(),
			at,
		};
		let largest = places.at.iter().fold(1.0, |far: f64, e| far.max(e.abs()));
		for (k, e) in places.at.iter().enumerate() {
			let step = 1e-5 * (1.0 + e.abs());
			let gap = |other: Option<&f64>| other.map_or(step, |o| step.min((o - e).abs() / 4.0));
			let before = k.checked_sub(1).map(|k| &places.at[k]);
			places.beside.push(e - gap(before));
			places.beside.push(e + gap(places.at.get(k + 1)));
			// Not the middle: it is often a whole number, where floor(x) jumps.
			if let Some(o) = before {
				// 7.00001-7 and its root come out as two ends.
				let apart = e - o > ROUNDING * largest;
				let part = if apart { &mut places.inside } else { &mut places.beside };
				part.push(o + 0.381_966 * (e - o));
			}
		}
		if let (Some(a), Some(b)) = (places.at.first(), places.at.last()) {
			places.inside.push(a - 1.37 * (1.0 + a.abs()));
			places.inside.push(b + 1.37 * (1.0 + b.abs()));
		}
		places
	}
}

/// The sides of a relation as functions of `x`, and the same with each number a little off.
pub(super) struct Sides {
	apart: Ranged,
	shaken: Vec<Ranged>,
}

impl Sides {
	/// Whether the numbers of a machine do not tell which side is greater at `t`: the terms of x^2-2*10^8*x+10^16
	/// cancel, those of x-x do not.
	pub(super) fn unsure(&self, t: f64) -> bool {
		let sign = |f: &Ranged, t: f64| f.eval(t).partial_cmp(&0.0);
		let here = sign(&self.apart, t);
		// (ℯ^(x)-1)^2 rounds to 0 up to 10^(−8) from 0, floor(x)-3 is 0 up to its jump.
		let near = (-8..=8).map(|k| 7.0 * f64::from(k) * f64::EPSILON);
		let flat = || (near.chain([-8e-6, 8e-6])).all(|d| self.apart.eval(t + d * (1.0 + t.abs())) == 0.0);
		// ℯ^(2*x)-ℯ^(x) is 0 at 10^(−17) to a number.
		let hidden = here == Some(Ordering::Equal) || self.shaken.iter().any(|f| sign(f, t) != here);
		hidden && !flat()
	}
}

/// The two sides of each relation in `n`; of a<x<b those of a<x and of x<b.
fn sides_in(n: &MathNode) -> Vec<MathNode> {
	let mut all = Vec::new();
	visit(n, &mut |c| {
		if let MathNode::Binary { op, lhs, rhs } = c
			&& (is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne))
		{
			let left = match lhs.as_ref() {
				MathNode::Binary { op, rhs, .. } if is_relation(*op) => rhs,
				_ => lhs,
			};
			let apart = MathNode::binary(BinaryOp::Sub, left.as_ref().clone(), rhs.as_ref().clone());
			if !all.contains(&apart) {
				all.push(apart);
			}
		}
	});
	all
}

/// `n` with each number and each `x` in it larger or smaller by [`ROUNDING`], in the pattern `k`. An exponent stays.
fn shaken(n: &MathNode, x: &str, k: u32, count: &mut u32) -> MathNode {
	match n {
		MathNode::Number(_) => {}
		MathNode::Symbol(v) if name_key(v) == name_key(x) => {}
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} if free_names(rhs).is_empty() => {
			return MathNode::binary(BinaryOp::Pow, shaken(lhs, x, k, count), rhs.as_ref().clone());
		}
		n => return map_children(n, |c| Ok(shaken(c, x, k, count))).unwrap_or_else(|_| n.clone()),
	}
	*count += 1;
	// One number up and the next down, or two by two, or four by four: 2*x and 2*ℯ*ℯ^(x) can hide one of these.
	let up = ((*count >> (k / 2)) + k).is_multiple_of(2);
	let off = if up { 1.0 + ROUNDING } else { 1.0 - ROUNDING };
	MathNode::binary(BinaryOp::Mul, commands::float(off), n.clone())
}

/// The coefficients c, b and a of a*x^2+b*x+c; `None` for another expression.
fn coefficients(n: &MathNode, x: &str, s: &DisplaySettings) -> Option<[f64; 3]> {
	if !free_names(n).contains(&name_key(x)) {
		return Some([value_of(n, s)?, 0.0, 0.0]);
	}
	match n {
		MathNode::Symbol(_) => Some([0.0, 1.0, 0.0]),
		MathNode::Prefix {
			op: PrefixOp::Neg, arg, ..
		} => coefficients(arg, x, s).map(|c| c.map(|v| -v)),
		MathNode::Binary { op, lhs, rhs } => {
			let (a, b) = (coefficients(lhs, x, s)?, coefficients(rhs, x, s)?);
			let of = |f: fn(f64, f64) -> f64| Some(std::array::from_fn(|k| f(a[k], b[k])));
			match op {
				BinaryOp::Add => of(|a, b| a + b),
				BinaryOp::Sub => of(|a, b| a - b),
				BinaryOp::Div if b[1..] == [0.0, 0.0] => Some(a.map(|v| v / b[0])),
				BinaryOp::Mul | BinaryOp::Pow => {
					let b = match op {
						BinaryOp::Mul => b,
						_ if b == [2.0, 0.0, 0.0] => a,
						_ => return None,
					};
					let low = a[2] * b[2] == 0.0 && a[1] * b[2] == 0.0 && a[2] * b[1] == 0.0;
					low.then_some([
						a[0] * b[0],
						a[0] * b[1] + a[1] * b[0],
						a[0] * b[2] + a[1] * b[1] + a[2] * b[0],
					])
				}
				_ => None,
			}
		}
		_ => None,
	}
}

impl GiacCas {
	/// The relations in `n` that have `x`, as functions.
	pub(super) fn relations_of(&self, n: &MathNode, x: &str, s: &DisplaySettings) -> Vec<Sides> {
		let env = self.env();
		let compile = |n: &MathNode| Ranged::of(n, x, &env, s.angle);
		(sides_in(n).into_iter())
			.filter(|d| free_names(d).contains(&name_key(x)))
			.filter_map(|d| {
				Some(Sides {
					apart: compile(&d)?,
					shaken: (0..6)
						.map(|k| compile(&shaken(&d, x, k, &mut 0)))
						.collect::<Option<_>>()?,
				})
			})
			.collect()
	}

	/// The places where the sides of the relations in these nodes meet, in ascending order.
	pub(super) fn ends_in(&self, nodes: &[&MathNode], x: &str, s: &DisplaySettings) -> Vec<f64> {
		let mut all = Vec::new();
		for apart in nodes.iter().flat_map(|n| sides_in(n)) {
			self.add_zeros(&apart, x, &mut all, s);
			// 1/(x-a)>1 and √(x-a)<1 begin at a, abs(x-a)>x has a corner there.
			visit(&apart, &mut |c| match c {
				MathNode::Binary {
					op: BinaryOp::Div, rhs, ..
				} => self.add_zeros(rhs, x, &mut all, s),
				MathNode::Call { args, .. } => args.iter().for_each(|u| self.add_zeros(u, x, &mut all, s)),
				_ => {}
			});
		}
		all.retain(|t| t.is_finite());
		all.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
		all.truncate(MOST_ENDS);
		all.sort_by(f64::total_cmp);
		all.dedup_by(|b, a| (*b - *a).abs() <= ROUNDING * a.abs());
		all
	}

	fn add_zeros(&self, n: &MathNode, x: &str, all: &mut Vec<f64>, s: &DisplaySettings) {
		if !free_names(n).contains(&name_key(x)) {
			return;
		}
		match n {
			MathNode::Binary {
				op: BinaryOp::Sub,
				lhs,
				rhs,
			} if **rhs == MathNode::int(0) => return self.add_zeros(lhs, x, all, s),
			MathNode::Binary {
				op: BinaryOp::Mul | BinaryOp::Div,
				lhs,
				rhs,
			} => {
				self.add_zeros(lhs, x, all, s);
				return self.add_zeros(rhs, x, all, s);
			}
			_ => {}
		}
		if let Some([c, b, a]) = coefficients(n, x, s) {
			let (square, terms) = (b * b - 4.0 * a * c, b * b + (4.0 * a * c).abs());
			// Of x^2-200000001*x+10000000100000000 rounding hides the roots: they are within this.
			let hidden = (ROUNDING * terms).sqrt();
			let root = match square.abs() <= ROUNDING * terms && hidden > 2e-3 * a.abs() {
				true => hidden,
				false => square.sqrt(),
			};
			// Without the loss of digits in −b+root.
			let far = -b - root.copysign(b);
			all.extend(if a == 0.0 {
				[-c / b, f64::NAN]
			} else {
				[far / (2.0 * a), 2.0 * c / far]
			});
			return;
		}
		let env = self.env();
		if let Some(f) = Ranged::of(n, x, &env, s.angle) {
			// shortcut: of two roots closer than a step none is found; root::all_roots has smaller steps and takes 1400.
			let far: Vec<f64> = far_out().collect();
			let steps = (far.iter().rev().map(|t| -t)).chain([0.0]).chain(far.iter().copied());
			let steps: Vec<f64> = steps.collect();
			for w in steps.windows(2) {
				let (mut low, mut high) = (w[0], w[1]);
				let (first, last) = (f.eval(low), f.eval(high));
				let above = first > 0.0;
				// Not their product: that of 10^(−200) and 10^(−200) is 0 to a number.
				let none = first.is_nan() || last.is_nan() || first == 0.0 && last == 0.0;
				if none || above && last > 0.0 || first < 0.0 && last < 0.0 {
					continue;
				}
				for _ in 0..60 {
					let middle = f64::midpoint(low, high);
					*(if (f.eval(middle) > 0.0) == above {
						&mut low
					} else {
						&mut high
					}) = middle;
				}
				all.push(high);
			}
		}
	}

	/// Numbers for the letters that meet the conditions on them, by the ends of these: 100.001 and 238 for a>100. A
	/// large number in `entry` counts as an end too: abs(x-a)<x-400 has solutions for a>400. Each letter comes below,
	/// between, at and above those before it: (x-a)*(x-b)<0 is b<x<a for b<a alone.
	pub(super) fn numbers_for(
		&self,
		letters: &[String],
		conds: &[&MathNode],
		entry: &MathNode,
		s: &DisplaySettings,
	) -> Vec<Vec<f64>> {
		let env = self.env();
		let shared = self.shared_ends(letters, conds, entry, s);
		let mut rows: Vec<Vec<f64>> = vec![Vec::new()];
		for (k, letter) in letters.iter().enumerate() {
			let mut next = Vec::new();
			for (i, row) in rows.iter().enumerate() {
				let own: Vec<MathNode> = (conds.iter())
					.map(|c| {
						(letters.iter().zip(row))
							.fold((*c).clone(), |c, (name, v)| substitute(&c, name, &commands::float(*v)))
					})
					.filter(|c| free_names(c) == [name_key(letter)])
					.collect();
				let mut ends = self.ends_in(&own.iter().collect::<Vec<_>>(), letter, s);
				ends.extend(&shared);
				ends.extend(row);
				ends.sort_by(f64::total_cmp);
				ends.dedup();
				let Places { at, beside, inside } = Places::of(ends);
				let holds: Option<Vec<_>> = (own.iter())
					.map(|c| periodic::truth(c, letter, &env, s.angle))
					.collect();
				let meets = |v: &f64| holds.as_ref().is_some_and(|all| all.iter().all(|c| c(*v)));
				let free = own.is_empty().then_some(1.7 + 0.6 * k as f64);
				let mut found: Vec<f64> = free.into_iter().chain(inside).filter(meets).collect();
				let parts = found.len();
				found.extend(beside.into_iter().chain(at).filter(meets));
				let with = |v: &f64| row.iter().copied().chain([*v]).collect::<Vec<_>>();
				if letters.len() == 1 {
					return found.iter().map(with).collect();
				}
				// One in each part, the letters before it, and one more.
				let chosen = found.iter().enumerate().filter(|(j, v)| {
					*j < parts || row.contains(v) || *j == i % found.len() || row.is_empty() && *j < 8
				});
				next.extend(chosen.map(|(_, v)| with(v)));
			}
			rows = next;
			// shortcut: of four letters and more not each order is tried; choose them by rank when an entry needs it.
			rows.truncate(MOST_ROWS);
		}
		rows
	}

	/// More numbers for the letters that meet the conditions, near and far from these ends and from each other: x^2+b*x+c
	/// has roots for b^2>4*c alone.
	pub(super) fn spread_for(
		&self,
		letters: &[String],
		conds: &[&MathNode],
		entry: &MathNode,
		s: &DisplaySettings,
	) -> Vec<Vec<f64>> {
		let env = self.env();
		let shared = self.shared_ends(letters, conds, entry, s);
		let mut rows = Vec::new();
		// Even in the long run, and the same each time.
		let mut count = 0.0;
		let mut any = || {
			count += 1.0;
			(count * 0.754_877_666_f64 + count * count * 0.569_840_291_f64).fract()
		};
		for turn in 0..2 * SPREAD {
			let mut row: Vec<f64> = Vec::new();
			for (k, letter) in letters.iter().enumerate() {
				let own: Vec<_> = (conds.iter())
					.filter(|c| {
						let names = free_names(c);
						names.contains(&name_key(letter))
							&& !letters[k + 1..].iter().any(|l| names.contains(&name_key(l)))
					})
					.map(|c| {
						(letters.iter().zip(&row))
							.fold((*c).clone(), |c, (name, v)| substitute(&c, name, &commands::float(*v)))
					})
					.collect();
				let holds: Option<Vec<_>> = (own.iter())
					.map(|c| periodic::truth(c, letter, &env, s.angle))
					.collect();
				let Some(holds) = holds else { return Vec::new() };
				let mut near: Vec<f64> = Vec::new();
				match turn % 3 {
					0 => near.extend(shared.iter().copied().chain(row.iter().flat_map(|v| [*v, -v]))),
					// 1/a and a^2 are ends of (a*x-1)*(x-b)<0 and √(x-b)<a.
					1 => near.extend(row.iter().flat_map(|v| [1.0 / v, -1.0 / v, v * v, v.abs().sqrt()])),
					_ => {}
				}
				let found = (0..12).find_map(|_| {
					let start = near.get((any() * near.len() as f64) as usize).copied().unwrap_or(0.0);
					let sign = if any() < 0.5 { -1.0 } else { 1.0 };
					let off = match any() < 0.1 && start != 0.0 {
						true => 0.0,
						false => 10f64.powf(4.0 * any() - 1.5),
					};
					let v = start + sign * off;
					holds.iter().all(|c| c(v)).then_some(v)
				});
				let Some(v) = found else { break };
				row.push(v);
			}
			if row.len() == letters.len() {
				rows.push(row);
			}
			if rows.len() == SPREAD {
				break;
			}
		}
		rows
	}

	/// 0 and the ends of the conditions on one letter alone, for all letters: with b>5 the letter a needs numbers above 5
	/// too.
	fn shared_ends(&self, letters: &[String], conds: &[&MathNode], entry: &MathNode, s: &DisplaySettings) -> Vec<f64> {
		let mut all = Vec::new();
		visit(entry, &mut |c| {
			if let MathNode::Number(_) = c
				&& let Some(v) = value_of(c, s).filter(|v| v.abs() > COVERED)
			{
				all.extend([-v, v]);
			}
		});
		if letters.len() > 1 {
			all.push(0.0);
			for letter in letters {
				let alone: Vec<&MathNode> = (conds.iter().copied())
					.filter(|c| free_names(c) == [name_key(letter)])
					.collect();
				all.extend(self.ends_in(&alone, letter, s));
			}
		}
		all
	}
}
