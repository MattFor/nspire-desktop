//! Systems of two equations with a root or an absolute value of an unknown beside other letters: y=√(x) and y=a has
//! its solution x=a^2 for a≥0 alone, which the engine does not say.

use super::cases::has;
use super::periodic::equal_to;
use super::systems::{alternatives, rows_of};
use super::*;

/// Numbers for the letters, the first of them for the first letter, each with every scale.
const NUMBERS: [[f64; 3]; 6] = [
	[2.3, 1.7, 0.6],
	[-1.3, 0.7, 2.9],
	[0.45, -2.1, -3.4],
	[-2.6, -0.8, 1.2],
	[7.3, 0.3, -4.2],
	[-0.21, 3.7, 1.1],
];
const SCALES: [f64; 4] = [1.0, 0.01, 30.0, 1e4];

type Values = Vec<(MathNode, MathNode)>;

/// The two equations as what is 0, their unknowns, the other letters, and numbers for these.
struct System<'a> {
	sides: &'a [MathNode],
	unknowns: &'a [MathNode],
	letters: &'a [MathNode],
	samples: Vec<Values>,
	s: &'a DisplaySettings,
}

/// The values of the unknowns, and the conditions on the letters.
struct Row {
	at: Vec<MathNode>,
	given: Vec<MathNode>,
}

fn put(n: &MathNode, to: &[(MathNode, MathNode)]) -> MathNode {
	to.iter().fold(n.clone(), |n, (u, at)| match u {
		MathNode::Symbol(u) => substitute(&n, u, at),
		_ => n,
	})
}

/// Whether `n` cannot be negative by its form.
fn never_negative(n: &MathNode) -> bool {
	match n {
		MathNode::Call { name, args } => args.len() == 1 && ["abs", "√"].contains(&name.to_lowercase().as_str()),
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Mul,
			lhs,
			rhs,
		} => never_negative(lhs) && never_negative(rhs),
		_ => false,
	}
}

/// The sides of the equation `d`=0: y and √(x) of y-√(x)-0.
fn both(d: &MathNode) -> Option<(MathNode, MathNode)> {
	let MathNode::Binary {
		op: BinaryOp::Sub,
		lhs,
		rhs,
	} = d
	else {
		return None;
	};
	let inner = if **rhs == MathNode::int(0) { both(lhs) } else { None };
	Some(inner.unwrap_or_else(|| (lhs.as_ref().clone(), rhs.as_ref().clone())))
}

impl GiacCas {
	/// The answer `r` to such a system with the conditions on its letters, or the system as typed; `r` for others.
	pub(super) fn with_letters_under_roots(
		&mut self,
		n: &MathNode,
		r: MathNode,
		(sides, unknowns, letters): (&[MathNode], &[MathNode], &[MathNode]),
		s: &DisplaySettings,
	) -> MathNode {
		let MathNode::Call { name, .. } = n else { return r };
		let of_unknown = |c: &MathNode| never_negative(c) && unknowns.iter().any(|u| has(c, u));
		if letters.is_empty()
			|| (sides.len(), unknowns.len()) != (2, 2)
			|| !self.assumed.is_empty()
			|| name.to_lowercase().starts_with('c')
			|| !sides.iter().any(|d| calculus::holds(d, &of_unknown))
		{
			return r;
		}
		let with = |row: &[f64; 3], scale: f64| {
			let number = |k: usize| commands::float(scale * (row[k % 3] + (k / 3) as f64));
			(letters.iter().enumerate())
				.map(|(k, v)| (v.clone(), number(k)))
				.collect()
		};
		let system = System {
			sides,
			unknowns,
			letters,
			samples: (NUMBERS.iter())
				.flat_map(|row| SCALES.map(|scale| with(row, scale)))
				.collect(),
			s,
		};
		if r != *n {
			let Some(rows) = rows_of(&r, unknowns).filter(|rows| !rows.is_empty()) else {
				return r;
			};
			let right = |at: Vec<MathNode>| {
				let row = Row { at, given: Vec::new() };
				!system.knows(&row) || self.solves_with(&system, &row) == Some(true)
			};
			if rows.into_iter().all(right) {
				return r;
			}
		}
		let Some(rows) = self.rows_by_letters(&system) else {
			return n.clone();
		};
		let and = |a, b| MathNode::binary(BinaryOp::And, a, b);
		if name.eq_ignore_ascii_case("zeros") {
			let rows = rows.into_iter().map(|row| {
				let given = row.given.into_iter().reduce(and);
				let value = |v| match &given {
					Some(c) => MathNode::call("piecewise", vec![v, c.clone()]),
					None => v,
				};
				row.at.into_iter().map(value).collect()
			});
			return MathNode::Matrix(rows.collect());
		}
		(rows.into_iter())
			.map(|row| row.given.into_iter().fold(alternatives(vec![row.at], unknowns), and))
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or_else(|| n.clone())
	}

	fn meets(&self, given: &[MathNode], numbers: &Values, s: &DisplaySettings) -> bool {
		let env = self.env();
		(given.iter())
			.all(|c| periodic::truth(&put(c, numbers), "\u{1}", &env, s.angle).is_some_and(|holds| holds(0.0)))
	}

	/// Whether the row solves the system for all the numbers that meet its conditions; `None` where its values are
	/// real for none of them.
	fn solves_with(&self, e: &System, row: &Row) -> Option<bool> {
		let mut real = None;
		for numbers in e.samples.iter().filter(|m| self.meets(&row.given, m, e.s)) {
			let values = row.at.iter().map(|v| self.number(&put(v, numbers), e.s));
			let Some(p) = values.collect::<Option<Vec<f64>>>() else {
				continue;
			};
			let far = p.iter().fold(1.0, |far: f64, v| far.max(v.abs()));
			let there: Values = (e.unknowns.iter().cloned())
				.zip(p.into_iter().map(commands::float))
				.collect();
			let solved = |d: &MathNode| {
				(self.number(&put(&put(d, numbers), &there), e.s)).is_some_and(|v| v.abs() <= 1e-7 * far)
			};
			if !e.sides.iter().all(solved) {
				return Some(false);
			}
			real = Some(true);
		}
		real
	}

	/// The solutions by one unknown that an equation gives, put into the other. `None`: none gives one, or numbers
	/// show that a solution is wrong or missing.
	fn rows_by_letters(&mut self, e: &System) -> Option<Vec<Row>> {
		let equations: Vec<_> = e.sides.iter().map(both).collect::<Option<_>>()?;
		let mut ways = Vec::new();
		for (i, (l, r)) in equations.iter().enumerate() {
			for (one, there) in [(l, r), (r, l)] {
				if let Some(k) = e.unknowns.iter().position(|u| u == one && !has(there, u)) {
					ways.push((i, k, there));
				}
			}
		}
		// y=a before y=√(x): then y is a and not abs(a).
		ways.sort_by_key(|(_, _, there)| has_root(there));
		for (i, k, there) in ways {
			let rest = put(&e.sides[1 - i], &[(e.unknowns[k].clone(), there.clone())]);
			let other = &e.unknowns[1 - k];
			let Some((l, r)) = both(&rest).filter(|_| has(&rest, other)) else {
				continue;
			};
			let equation = MathNode::binary(BinaryOp::Eq, l, r);
			let found = self.expression(&MathNode::call("solve", vec![equation, other.clone()]), e.s);
			let mut alts = Vec::new();
			split_or(&found.ok()?, &mut alts);
			let rows: Option<Vec<Option<Row>>> = (alts.iter())
				.map(|a| self.row_by_letters(e, &equations, a, (k, there, other)))
				.collect();
			let rows: Vec<Row> = rows.unwrap_or_default().into_iter().flatten().collect();
			if !rows.is_empty() && !self.lacks_one(e, &rows) {
				return Some(rows);
			}
		}
		None
	}

	/// The row of the solution `a` of the unknown `other`, where unknown `k` is `there`; inside `None` where no
	/// numbers have it. `None`: it is no solution, or cannot be read.
	fn row_by_letters(
		&mut self,
		e: &System,
		equations: &[(MathNode, MathNode)],
		a: &MathNode,
		(k, there, other): (usize, &MathNode, &MathNode),
	) -> Option<Option<Row>> {
		let mut parts = Vec::new();
		split_and(a, &mut parts);
		let j = parts.iter().position(|p| equal_to((*p).clone(), other).is_some())?;
		let value = equal_to(parts.remove(j).clone(), other)?;
		let one = self
			.expression(&put(there, &[(other.clone(), value.clone())]), e.s)
			.ok()?;
		let mut row = Row {
			at: vec![value],
			given: parts.into_iter().cloned().collect(),
		};
		row.at.insert(k, one);
		if !e.knows(&row) {
			return None;
		}
		if !self.add_signs(e, &mut row, equations) {
			return Some(None);
		}
		match self.solves_with(e, &row) {
			Some(true) => return Some(Some(row)),
			Some(false) => {}
			None => return Some(None),
		}
		// x=a^(2/3) solves y=√(x) and x*y=a for a≥0.
		let bound = |(op, v): (BinaryOp, &MathNode)| MathNode::binary(op, v.clone(), MathNode::int(0));
		let signs = (e.letters.iter()).flat_map(|v| [(BinaryOp::Ge, v), (BinaryOp::Le, v)]);
		signs.map(bound).find_map(|c| {
			let mut given = row.given.clone();
			given.push(c);
			let at = row.at.clone();
			let some = Row { at, given };
			(self.solves_with(e, &some) == Some(true)).then_some(Some(some))
		})
	}

	/// Puts what a root needs beside the solution: of a*x=√(x) a*x≥0. False where that holds for no numbers.
	fn add_signs(&mut self, e: &System, row: &mut Row, equations: &[(MathNode, MathNode)]) -> bool {
		let at: Values = e.unknowns.iter().cloned().zip(row.at.iter().cloned()).collect();
		for (root, side) in equations.iter().flat_map(|(l, r)| [(l, r), (r, l)]) {
			if !never_negative(root) || never_negative(side) {
				continue;
			}
			let there = put(side, &at);
			let signs: Vec<bool> = (e.samples.iter())
				.filter(|m| self.meets(&row.given, m, e.s))
				.filter_map(|m| self.number(&put(&there, m), e.s).map(|v| v >= 0.0))
				.collect();
			if signs.iter().all(|holds| *holds) {
				continue;
			}
			if !signs.contains(&true) {
				return false;
			}
			let bound = MathNode::binary(BinaryOp::Ge, there, MathNode::int(0));
			let mut short = self.expression(&bound, e.s).unwrap_or_else(|_| bound.clone());
			// 1/a≥0 is a>0.
			if let [letter] = e.letters
				&& let Ok(solved) = self.expression(&MathNode::call("solve", vec![bound.clone(), letter.clone()]), e.s)
				&& !calculus::holds(&solved, &|c| matches!(c, MathNode::Binary { op: BinaryOp::Or, .. }))
			{
				short = solved;
			}
			let holds = |c: &MathNode, m| self.meets(std::slice::from_ref(c), m, e.s);
			let same = e.samples.iter().all(|m| holds(&short, m) == holds(&bound, m));
			row.given.push(if same { short } else { bound });
		}
		let all = (row.given.drain(..)).reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
		row.given.extend(all.map(merge_bounds));
		true
	}

	/// Whether numbers find a solution that is not among the rows.
	fn lacks_one(&self, e: &System, rows: &[Row]) -> bool {
		(e.samples.iter().step_by(SCALES.len())).any(|m| {
			let there: Vec<Vec<MathNode>> = (rows.iter().filter(|row| self.meets(&row.given, m, e.s)))
				.map(|row| row.at.iter().map(|v| put(v, m)).collect())
				.collect();
			let zero = |d| MathNode::binary(BinaryOp::Eq, put(d, m), MathNode::int(0));
			let system = MathNode::List(e.sides.iter().map(zero).collect());
			let entry = MathNode::call("solve", vec![system, MathNode::List(e.unknowns.to_vec())]);
			self.is_not_whole(&entry, &alternatives(there, e.unknowns), e.s)
		})
	}
}

impl System<'_> {
	/// Whether the row has no other names than the letters.
	fn knows(&self, row: &Row) -> bool {
		let names = row.at.iter().chain(&row.given).flat_map(free_names);
		names.into_iter().all(|v| self.letters.contains(&MathNode::Symbol(v)))
	}
}
