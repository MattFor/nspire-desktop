//! Systems of equations with trigonometric functions. The engine answers with the solutions of one period of each
//! unknown; the answer here has an arbitrary integer for each, and Degree mode goes through radians.

use super::calculus::{AngleUse, angle_use, holds};
use super::periodic::equal_to;
use super::*;

/// A solution of a system: its values, where they are in the period, and in how many equal steps they repeat there.
struct Row {
	at: Vec<MathNode>,
	places: Vec<f64>,
	share: Vec<u64>,
}

impl Row {
	/// The unknowns whose values are not those of `other`.
	fn differs(&self, other: &Row) -> Vec<usize> {
		let same = |a: f64, b: f64| (a - b).abs() < 1e-8 * (1.0 + a.abs());
		(0..self.at.len())
			.filter(|k| !same(self.places[*k], other.places[*k]))
			.collect()
	}
}

/// Rows that differ in unknown `k` alone and stand evenly in its period, as one: 0 and π of 2·π are n·π.
fn merged(mut rows: Vec<Row>, k: usize, turn: f64) -> Vec<Row> {
	let mut out = Vec::new();
	while !rows.is_empty() {
		let first = rows.remove(0);
		let (mut group, rest): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| first.differs(r) == [k]);
		rows = rest;
		group.push(first);
		group.sort_by(|a, b| a.places[k].total_cmp(&b.places[k]));
		let step = turn / group.len() as f64;
		let even = group
			.windows(2)
			.all(|w| (w[1].places[k] - w[0].places[k] - step).abs() < 1e-8 * turn);
		if even {
			group[0].share[k] = group.len() as u64;
			group.truncate(1);
		}
		out.append(&mut group);
	}
	out
}

impl GiacCas {
	/// The answer to solve({…},{x,y}) and zeros({…},{x,y}) of periodic equations; `None` for other entries.
	pub(super) fn trigonometric_system(
		&mut self,
		name: &str,
		what: &MathNode,
		unknowns: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let zeros = name.eq_ignore_ascii_case("zeros");
		let names: Option<Vec<&String>> = unknowns
			.iter()
			.map(|u| match u {
				MathNode::Symbol(v) if self.find(v).is_none() => Some(v),
				_ => None,
			})
			.collect();
		let Some(names) = names.filter(|_| zeros || name.eq_ignore_ascii_case("solve")) else {
			return Ok(None);
		};
		let Some(equations) = equations_of(zeros, what) else {
			return Ok(None);
		};
		let angled = |c: &MathNode| {
			matches!(c, MathNode::Call { name, args } if matches!(angle_use(name), Some(AngleUse::Argument))
				&& args.iter().any(|a| holds(a, &|c| unknowns.contains(c))))
		};
		if !equations.iter().all(is_equation) || !equations.iter().any(|e| holds(e, &angled)) {
			return Ok(None);
		}
		if let [x] = unknowns {
			let all = equations
				.into_iter()
				.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
			let Some(all) = all else { return Ok(None) };
			let r = self.engine_answer(&MathNode::call("solve", vec![all, x.clone()]), s)?;
			if !zeros {
				return Ok(Some(r));
			}
			return Ok(match periodic::values_of(&r, x) {
				Some(MathNode::List(l)) if !l.is_empty() => {
					Some(MathNode::Matrix(l.into_iter().map(|v| vec![v]).collect()))
				}
				_ => None,
			});
		}
		if let Some(rows) = self.one_by_one("solve", &equations, unknowns, s)? {
			return Ok(if !zeros {
				Some(alternatives(rows, unknowns))
			} else if rows.is_empty() {
				None
			} else {
				Some(MathNode::Matrix(rows))
			});
		}
		let system = MathNode::List(equations);
		let mut radian = *s;
		radian.angle = AngleMode::Radian;
		let turned = if s.angle == AngleMode::Radian {
			Some(system.clone())
		} else {
			self.with_radian_unknowns(&system, &names, s, &radian)
		};
		let Some(turned) = turned else { return Ok(None) };
		let entry = MathNode::call("solve", vec![turned.clone(), MathNode::List(unknowns.to_vec())]);
		let r = match self.engine_answer_unchecked(&entry, &radian) {
			Err(e) if e.code() == 180 => return Err(e),
			Err(_) => return Ok(None),
			Ok(r) => r,
		};
		if periodic::counted(&r) {
			return Ok(None);
		}
		let mut periods = Vec::new();
		for v in &names {
			let period = self.period(&turned, v, &radian);
			periods.push(period.map(|p| (p, self.fresh_count())));
		}
		let mut alts = Vec::new();
		split_or(&r, &mut alts);
		alts.retain(|a| *a != MathNode::Constant(Constant::False));
		let mut rows: Vec<Row> = Vec::new();
		for a in &alts {
			let mut parts = Vec::new();
			split_and(a, &mut parts);
			let mut row = Row {
				at: Vec::new(),
				places: Vec::new(),
				share: vec![1; names.len()],
			};
			for (u, period) in unknowns.iter().zip(&periods) {
				let Some(at) = parts.iter().find_map(|p| equal_to((*p).clone(), u)) else {
					return Ok(None);
				};
				let place = self.number(&at, &radian).unwrap_or(f64::NAN);
				row.places.push(match period {
					// One place of two that are whole periods apart.
					Some(((_, turn), _)) => (place + 1e-9 * turn).rem_euclid(*turn),
					None => place,
				});
				row.at.push(at);
			}
			if !rows.iter().any(|o| o.differs(&row).is_empty()) {
				rows.push(row);
			}
		}
		if zeros && rows.is_empty() {
			return Ok(None);
		}
		for (k, period) in periods.iter().enumerate() {
			if let Some(((_, turn), _)) = period {
				rows = merged(rows, k, *turn);
			}
		}
		let mut solved = Vec::new();
		for row in rows {
			let mut values = Vec::new();
			for (((u, at), share), period) in unknowns.iter().zip(row.at).zip(row.share).zip(&periods) {
				let mut at = at;
				if let Some(((period, _), count)) = period {
					let step = MathNode::binary(BinaryOp::Div, period.clone(), MathNode::int(share));
					let turns = MathNode::binary(BinaryOp::Mul, step, count.clone());
					at = self.engine_answer_unchecked(&MathNode::binary(BinaryOp::Add, turns, at), &radian)?;
				}
				if s.angle != AngleMode::Radian {
					let one = MathNode::binary(BinaryOp::Eq, u.clone(), at);
					let there = self.solutions_in_units(&one, unknowns, s, &radian)?;
					let Some(there) = there.and_then(|r| equal_to(r, u)) else {
						return Ok(None);
					};
					at = there;
				}
				values.push(at);
			}
			solved.push(values);
		}
		Ok(Some(if zeros {
			MathNode::Matrix(solved)
		} else {
			alternatives(solved, unknowns)
		}))
	}

	/// The answer to a system for which the engine has no closed form (`x^3+x+1=0 and y=1/x`), equation by equation.
	/// `None` when no equation has one unknown.
	pub(super) fn system_in_steps(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let MathNode::Call { name, args } = n else {
			return Ok(None);
		};
		let [what, MathNode::List(unknowns)] = args.as_slice() else {
			return Ok(None);
		};
		let lower = name.to_lowercase();
		let (command, zeros) = match lower.as_str() {
			"solve" | "zeros" => ("solve", lower == "zeros"),
			"csolve" | "czeros" => ("cSolve", lower == "czeros"),
			_ => return Ok(None),
		};
		let Some(equations) = equations_of(zeros, what).filter(|e| e.iter().all(is_equation)) else {
			return Ok(None);
		};
		let rows = self.one_by_one(command, &equations, unknowns, s)?;
		Ok(rows.map(|rows| match zeros {
			true if rows.is_empty() => MathNode::List(Vec::new()),
			true => MathNode::Matrix(rows),
			false => alternatives(rows, unknowns),
		}))
	}

	/// The values of the unknowns, one row for each solution, when an equation has one unknown and what it gives
	/// leaves the next one with one: the engine loses solutions of a whole system. `None` for other systems.
	fn one_by_one(
		&mut self,
		command: &str,
		equations: &[MathNode],
		unknowns: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<Vec<MathNode>>>, CasError> {
		let of = |e: &MathNode, x: &MathNode| holds(e, &|c| c == x);
		let first = (0..unknowns.len()).find(|k| {
			let alone = |e: &&MathNode| (0..unknowns.len()).all(|j| of(e, &unknowns[j]) == (j == *k));
			equations.iter().any(|e| alone(&e))
		});
		let Some(k) = first else { return Ok(None) };
		let (x, others) = (&unknowns[k], [&unknowns[..k], &unknowns[k + 1..]].concat());
		let (own, rest): (Vec<MathNode>, Vec<MathNode>) = equations
			.iter()
			.cloned()
			.partition(|e| !others.iter().any(|o| of(e, o)));
		let Some(all) = own.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) else {
			return Ok(None);
		};
		let r = match self.symbolic(&MathNode::call(command, vec![all, x.clone()]), s) {
			Err(e) if e.code() == 180 => return Err(e),
			Err(_) => return Ok(None),
			Ok(r) => r,
		};
		let mut rows = Vec::new();
		if r == MathNode::Constant(Constant::False) {
			return Ok(Some(rows));
		}
		let mut alts = Vec::new();
		split_or(&r, &mut alts);
		for a in alts {
			let Some(at) = equal_to(a, x) else { return Ok(None) };
			if others.is_empty() {
				rows.push(vec![at]);
				continue;
			}
			let next: Vec<MathNode> = match x {
				MathNode::Symbol(v) => rest.iter().map(|e| substitute(e, v, &at)).collect(),
				_ => return Ok(None),
			};
			// sin(y)=@n1*π has solutions for some of the integers only.
			let angled = |c: &MathNode| {
				matches!(c, MathNode::Call { name, args } if matches!(angle_use(name), Some(AngleUse::Argument))
					&& args.iter().any(|a| others.iter().any(|o| of(a, o))))
			};
			if periodic::counted(&at) && rest.iter().any(|e| of(e, x) && holds(e, &angled)) {
				return Ok(None);
			}
			let Some(more) = self.one_by_one(command, &next, &others, s)? else {
				return Ok(None);
			};
			for mut row in more {
				row.insert(k, at.clone());
				rows.push(row);
			}
		}
		Ok(Some(rows))
	}
}

/// The equations of a system: a list of them, of its sides equal to 0 (`zeros`), or joined with `and`.
fn equations_of(zeros: bool, what: &MathNode) -> Option<Vec<MathNode>> {
	match what {
		MathNode::List(l) if zeros => Some(
			l.iter()
				.map(|f| MathNode::binary(BinaryOp::Eq, f.clone(), MathNode::int(0)))
				.collect(),
		),
		MathNode::List(l) => Some(l.clone()),
		other if !zeros => {
			let mut parts = Vec::new();
			split_and(other, &mut parts);
			Some(parts.into_iter().cloned().collect())
		}
		_ => None,
	}
}

/// The rows as `x=… and y=… or …`.
fn alternatives(rows: Vec<Vec<MathNode>>, unknowns: &[MathNode]) -> MathNode {
	let all = rows.into_iter().filter_map(|row| {
		let parts = unknowns
			.iter()
			.zip(row)
			.map(|(u, at)| MathNode::binary(BinaryOp::Eq, u.clone(), at));
		parts.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
	});
	all.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
		.unwrap_or(MathNode::Constant(Constant::False))
}
