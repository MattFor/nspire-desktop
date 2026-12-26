//! Systems that have solutions for some values of their other letters only (x*y=a and x*y*(x-1)=0 has lines of them
//! for a=0), and systems of products: each factor that is 0 is a case of its own.

use super::periodic::equal_to;
use super::systems::{alternatives, equations_of, rational_in, rows_of};
use super::*;

/// The most systems that one entry opens.
const MOST: usize = 60;

/// A system on the way to its solutions.
#[derive(Clone)]
struct Open {
	/// What is 0.
	sides: Vec<MathNode>,
	/// Unknowns that have a value already.
	values: Vec<(MathNode, MathNode)>,
	/// The values of the other letters for which the system is one.
	given: Vec<(MathNode, MathNode)>,
	/// The basis has been looked at.
	seen: bool,
	/// The values of the letters come from the basis, not from a factor of an equation.
	hidden: bool,
}

/// Solutions, and the conditions under which they are some.
struct Case {
	row: Vec<MathNode>,
	conditions: Vec<MathNode>,
	/// Only for values of the other letters.
	special: bool,
}

fn put(n: &MathNode, to: &[(MathNode, MathNode)]) -> MathNode {
	to.iter().fold(n.clone(), |n, (u, at)| match u {
		MathNode::Symbol(u) => substitute(&n, u, at),
		_ => n,
	})
}

/// New names for the arbitrary constants, in their order and numbered after `last`, and the last numbers then.
fn numbers<'n>(
	nodes: impl Iterator<Item = &'n MathNode>,
	mut last: (u32, u32),
) -> (Vec<(MathNode, MathNode)>, (u32, u32)) {
	let mut to: Vec<(MathNode, MathNode)> = Vec::new();
	for v in nodes.flat_map(free_names).filter(|v| arbitrary(v)) {
		let (next, kind) = match v.starts_with(nspire_math::chars::ARB_INT) {
			true => (&mut last.1, nspire_math::chars::ARB_INT),
			false => (&mut last.0, nspire_math::chars::ARB_REAL),
		};
		let old = MathNode::Symbol(v);
		if to.iter().all(|(v, _)| *v != old) {
			*next += 1;
			to.push((old, MathNode::Symbol(format!("{kind}{next}"))));
		}
	}
	(to, last)
}

/// `n` with other names, all at once.
fn renamed(n: &MathNode, to: &[(MathNode, MathNode)]) -> MathNode {
	match to.iter().find(|(old, _)| old == n) {
		Some((_, new)) => new.clone(),
		None => map_children(n, |c| Ok(renamed(c, to))).unwrap_or_else(|_| n.clone()),
	}
}

/// The names as the engine gives them back.
fn plain(n: &MathNode) -> MathNode {
	match n {
		MathNode::Symbol(v) => MathNode::Symbol(name_key(v)),
		n => map_children(n, |c| Ok(plain(c))).unwrap_or_else(|_| n.clone()),
	}
}

fn has(n: &MathNode, x: &MathNode) -> bool {
	calculus::holds(n, &|c| c == x)
}

fn zero(d: MathNode) -> MathNode {
	MathNode::binary(BinaryOp::Eq, d, MathNode::int(0))
}

impl GiacCas {
	/// The answer to solve or zeros of a system, with the cases that the engine leaves out; `None` for other entries.
	pub(super) fn with_cases(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<Result<MathNode, CasError>> {
		let (sides, unknowns, letters) = self.sides_of(n).filter(|_| self.splits == 0)?;
		let first = self.constants;
		self.splits = 1;
		let answer = self.symbolic(n, s);
		self.splits = 2;
		let r = self.completed(n, answer, first, &sides, (&unknowns, &letters), s);
		self.splits = 0;
		Some(r)
	}

	/// The same for a system with a product in it, which the engine need not see whole: sin(x)*y=0 and x+y=0. With
	/// `any` a product is not needed.
	pub(super) fn with_factors(&mut self, n: &MathNode, any: bool, s: &DisplaySettings) -> Option<MathNode> {
		let (sides, unknowns, letters) = self.sides_of(n).filter(|_| self.splits < 2)?;
		let names = [unknowns.as_slice(), &letters].concat();
		let factors = self.factors(&sides, &names, s).ok()??;
		if !any && factors.iter().all(|f| f.len() < 2) {
			return None;
		}
		let before = std::mem::replace(&mut self.splits, 2);
		let r = self.completed(
			n,
			Err(CasError::ti(130)),
			self.constants,
			&sides,
			(&unknowns, &letters),
			s,
		);
		self.splits = before;
		r.ok()
	}

	/// Whether the user has pressed Break.
	fn stopped(&self) -> bool {
		self.brk.flag().load(std::sync::atomic::Ordering::Relaxed)
	}

	/// What is 0 in a system of equations, its unknowns and its other letters.
	fn sides_of(&self, n: &MathNode) -> Option<(Vec<MathNode>, Vec<MathNode>, Vec<MathNode>)> {
		let MathNode::Call { name, args } = n else { return None };
		let zeros = name.eq_ignore_ascii_case("zeros");
		let [what, asked] = args.as_slice() else { return None };
		if !zeros && !["solve", "csolve"].contains(&name.to_lowercase().as_str()) {
			return None;
		}
		let unknowns = match asked {
			MathNode::List(l) if !l.is_empty() => l.clone(),
			MathNode::Symbol(_) => vec![asked.clone()],
			_ => return None,
		};
		let free = |u: &MathNode| matches!(u, MathNode::Symbol(v) if self.find(v).is_none());
		let equations = equations_of(zeros, what)?;
		let single = equations.len() < 2;
		if single && unknowns.len() < 2 || !equations.iter().all(is_equation) || !unknowns.iter().all(free) {
			return None;
		}
		let side = |e: &MathNode| match e {
			MathNode::Binary { lhs, rhs, .. } => {
				let d = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
				self.with_definitions(&self.recall(&d), calculus::DEPTH)
			}
			e => e.clone(),
		};
		let unknowns: Vec<MathNode> = unknowns.iter().map(plain).collect();
		let sides: Vec<MathNode> = equations.iter().map(|e| plain(&side(e))).collect();
		let mut names: Vec<String> = sides.iter().flat_map(free_names).collect();
		names.sort();
		names.dedup();
		let letters = names
			.into_iter()
			.map(MathNode::Symbol)
			.filter(|v| !unknowns.contains(v));
		let letters: Vec<MathNode> = letters.collect();
		(!single || !letters.is_empty()).then_some((sides, unknowns, letters))
	}

	fn completed(
		&mut self,
		n: &MathNode,
		answer: Result<MathNode, CasError>,
		first: (u32, u32),
		sides: &[MathNode],
		(unknowns, letters): (&[MathNode], &[MathNode]),
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let MathNode::Call { name, args } = n else {
			return answer;
		};
		let zeros = name.eq_ignore_ascii_case("zeros");
		if matches!(&answer, Err(e) if e.code() == 180) {
			return answer;
		}
		let nothing = |r: &MathNode| *r == MathNode::Constant(Constant::False) || *r == MathNode::List(Vec::new());
		let rows_of = |r: &MathNode| match unknowns {
			[x] => solutions_of(r, x),
			_ => rows_of(r, unknowns),
		};
		let short = |me: &Self, r: &MathNode| {
			// The small ones: √(1-4*a^2) is real for them.
			let places = [0.531_807, -0.613_702, 0.231_807, -0.173_702];
			places[..if letters.is_empty() { 1 } else { 4 }].iter().any(|at| {
				let numbers = |n: &MathNode| {
					(letters.iter().enumerate()).fold(plain(n), |n, (k, v)| {
						put(&n, &[(v.clone(), commands::float(at * (1.0 + 0.37 * k as f64)))])
					})
				};
				me.is_not_whole(&numbers(n), &numbers(r), s)
			})
		};
		// Giac 1.9 has x=0 and y=0 for x/y=a and x*y=0.
		let by_zero = |r: &MathNode| {
			rows_of(r).unwrap_or_default().iter().any(|row| {
				let at: Vec<_> = unknowns.iter().cloned().zip(row.iter().cloned()).collect();
				let mut below = sides.iter().flat_map(|d| divides_by(d, unknowns));
				below.any(|d| solve::value_of(&put(d, &at), s) == Some(0.0))
			})
		};
		let poor = match &answer {
			Ok(r) if by_zero(r) => true,
			Err(_) => true,
			Ok(r) if letters.is_empty() => *r == *n,
			Ok(r) => nothing(r) || rows_of(r).is_none() || short(self, r),
		};
		if !poor && letters.is_empty() {
			return answer;
		}
		// The engine has proof that there is none, but for some values of the letters.
		let all = poor && !answer.as_ref().is_ok_and(|r| nothing(r) && !short(self, r));
		let given = self.constants;
		// An answer that goes gives its constants back.
		let numbered = if poor { first } else { self.constants };
		let limit = self.set_timeout(self.timeout.min(std::time::Duration::from_secs(2)));
		let mut cases = self.cases(name, sides, (unknowns, letters), (all, !poor), s);
		let (since, mut late) = (std::time::Instant::now(), None);
		if let Ok(Some(found)) = &mut cases
			&& !letters.is_empty()
		{
			// x=a/c1 leaves out y=0, which has solutions for a=0.
			let mut rows: Vec<Vec<MathNode>> = found.iter().map(|c| c.row.clone()).collect();
			if let (Ok(r), false) = (&answer, poor) {
				rows.extend(rows_of(r).unwrap_or_default());
			}
			let mut open: Vec<Vec<MathNode>> = divisors(&rows, unknowns).into_iter().map(|d| vec![d]).collect();
			let mut k = 0;
			while k < open.len().min(MOST / 4) {
				let sides = [sides, &open[k]].concat();
				let more = self.cases(name, &sides, (unknowns, letters), (false, false), s);
				if since.elapsed() > limit || more.is_err() && self.stopped() {
					late = Some(CasError::Timeout);
					break;
				}
				if let Ok(Some(more)) = more {
					let rows: Vec<Vec<MathNode>> = more.iter().map(|c| c.row.clone()).collect();
					for d in divisors(&rows, unknowns) {
						let next = [open[k].as_slice(), &[d]].concat();
						open.push(next);
					}
					found.extend(more);
				}
				k += 1;
			}
		}
		self.set_timeout(limit);
		let cases = match late.map_or(cases, Err) {
			Ok(cases) => cases,
			Err(e) if e.code() == 180 && self.stopped() => return Err(e),
			Err(_) => None,
		};
		let known = answer.as_ref().ok().filter(|_| !poor).cloned();
		let answer = match answer {
			// A line is missing from it.
			Ok(r) if poor && !nothing(&r) && rows_of(&r).is_some() => Ok(n.clone()),
			answer => answer,
		};
		let Some(mut cases) = cases else {
			self.constants = given;
			return match answer {
				Ok(r) if poor && nothing(&r) => Ok(n.clone()),
				Ok(r) if !poor => {
					if sides.iter().any(has_product) {
						self.env().warn(10007);
					}
					Ok(r)
				}
				answer => answer,
			};
		};
		if let Some(r) = &known {
			cases.retain(|c| c.special);
			let rows = rows_of(r).unwrap_or_default();
			cases.retain(|c| {
				let there: Vec<(MathNode, MathNode)> = c.conditions.iter().filter_map(given_by).collect();
				let rows: Vec<Vec<MathNode>> =
					(rows.iter().map(|row| row.iter().map(|v| put(v, &there)).collect())).collect();
				!self.is_among(&rows, unknowns, &c.row, s)
			});
		}
		let same = |c: &Case| {
			let (to, _) = numbers(c.row.iter().chain(&c.conditions), (0, 0));
			let of = |l: &[MathNode]| l.iter().map(|v| renamed(v, &to)).collect::<Vec<_>>();
			(of(&c.row), of(&c.conditions))
		};
		let mut seen = Vec::new();
		cases.retain(|c| {
			let c = same(c);
			!seen.contains(&c) && {
				seen.push(c);
				true
			}
		});
		let mut kept: Vec<Case> = Vec::new();
		// A line first, or a point of it stays beside it.
		let lines = |c: &Case| -> usize {
			let real = |v: &String| v.starts_with(nspire_math::chars::ARB_REAL);
			(c.row.iter().flat_map(free_names))
				.map(|v| if real(&v) { 4 } else { usize::from(arbitrary(&v)) })
				.sum()
		};
		let mut order: Vec<usize> = (0..cases.len()).collect();
		order.sort_by_key(|k| std::cmp::Reverse(lines(&cases[*k])));
		let mut first = Vec::new();
		for k in order {
			let c = &cases[k];
			let known: Vec<Vec<MathNode>> = (first.iter())
				.map(|j: &usize| &cases[*j])
				.filter(|o| o.conditions.iter().all(|a| c.conditions.contains(a)))
				.map(|o| o.row.clone())
				.collect();
			if !self.is_among(&known, unknowns, &c.row, s) {
				first.push(k);
			}
		}
		for (k, c) in cases.into_iter().enumerate() {
			if first.contains(&k) {
				kept.push(c);
			}
		}
		// The first constant of the answer follows the last one of the problem.
		let (to, last) = numbers(kept.iter().flat_map(|c| c.row.iter().chain(&c.conditions)), numbered);
		self.constants = last;
		for v in kept.iter_mut().flat_map(|c| c.row.iter_mut().chain(&mut c.conditions)) {
			*v = renamed(v, &to);
		}
		if all {
			let rows: Vec<Vec<MathNode>> = (kept.iter().filter(|c| !c.special)).map(|c| c.row.clone()).collect();
			let general = match rows.is_empty() {
				true => MathNode::List(Vec::new()),
				false => MathNode::Matrix(rows),
			};
			if short(self, &general) {
				self.constants = given;
				return answer;
			}
		}
		if kept.is_empty() {
			let none = match zeros {
				true => MathNode::List(Vec::new()),
				false => MathNode::Constant(Constant::False),
			};
			return match known {
				Some(r) => Ok(r),
				None => Ok(none),
			};
		}
		let and = |a, b| MathNode::binary(BinaryOp::And, a, b);
		let or = |a, b| MathNode::binary(BinaryOp::Or, a, b);
		let alone = matches!(args.get(1), Some(MathNode::Symbol(_)));
		if zeros {
			let mut rows = match known {
				Some(MathNode::Matrix(rows)) => rows,
				Some(MathNode::List(l)) => l.into_iter().map(|v| vec![v]).collect(),
				_ => Vec::new(),
			};
			for c in kept {
				let condition = c.conditions.into_iter().reduce(and);
				let value = |v: MathNode| match &condition {
					Some(c) => MathNode::call("piecewise", vec![v, c.clone()]),
					None => v,
				};
				rows.push(c.row.into_iter().map(value).collect());
			}
			return Ok(if alone {
				MathNode::List(rows.into_iter().flatten().collect())
			} else {
				MathNode::Matrix(rows)
			});
		}
		let all = kept
			.into_iter()
			.map(|c| (c.conditions.into_iter()).fold(alternatives(vec![c.row], unknowns), and));
		let all = known.into_iter().chain(all).reduce(or);
		Ok(all.unwrap_or(MathNode::Constant(Constant::False)))
	}

	/// The solutions of a system, case by case: those for some values of the other letters, and with `all` the others
	/// too. `None` when that stays open. The engine has `answered` with solutions for most values of the letters.
	fn cases(
		&mut self,
		name: &str,
		sides: &[MathNode],
		(unknowns, letters): (&[MathNode], &[MathNode]),
		(all, answered): (bool, bool),
		s: &DisplaySettings,
	) -> Result<Option<Vec<Case>>, CasError> {
		let names = [unknowns, letters].concat();
		let asked: Vec<String> = unknowns.iter().flat_map(free_names).collect();
		let mut found = Vec::new();
		let mut open = std::collections::VecDeque::from([Open {
			sides: sides.to_vec(),
			values: Vec::new(),
			given: Vec::new(),
			seen: false,
			hidden: false,
		}]);
		// a in a*x=b
		let beside = |v: &MathNode| {
			sides.iter().any(|d| {
				calculus::holds(d, &|c| {
					matches!(c, MathNode::Binary { op: BinaryOp::Mul | BinaryOp::Div, lhs, rhs }
						if [(lhs, rhs), (rhs, lhs)].iter().any(|(a, b)| has(a, v) && unknowns.iter().any(|u| has(b, u))))
				})
			})
		};
		// x/y=a and x=0 is linear in its numerators, but y=0 solves only those.
		let divided = sides.iter().any(|d| divides_by(d, unknowns).next().is_some());
		let mut count = 0;
		while let Some(mut at) = open.pop_front() {
			count += 1;
			if count > MOST {
				return Ok(None);
			}
			let Some(factors) = self.factors(&at.sides, &names, s)? else {
				return Ok(None);
			};
			// A number that is not 0 has no factor here.
			if factors.iter().any(Vec::is_empty) {
				continue;
			}
			let single: Vec<&MathNode> = factors.iter().filter(|f| f.len() == 1).map(|f| &f[0]).collect();
			let mut left: Vec<Vec<MathNode>> = Vec::new();
			for f in &factors {
				if f.len() > 1 && !f.iter().any(|f| single.contains(&f)) || f.len() == 1 && !left.contains(f) {
					left.push(f.clone());
				}
			}
			if let Some(k) = left.iter().position(|f| f.len() > 1) {
				let parted = left.remove(k);
				let product = |f: Vec<MathNode>| f.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Mul, a, b));
				for f in parted.into_iter().rev() {
					let mut next = at.clone();
					let rest = left.iter().filter(|o| !o.contains(&f)).cloned();
					next.sides = rest.filter_map(product).chain([f.clone()]).collect();
					next.seen = false;
					open.push_front(next);
				}
				continue;
			}
			at.sides = left.into_iter().flatten().collect();
			let lone = |d: &MathNode| !unknowns.iter().any(|u| has(d, u));
			if let Some(k) = at.sides.iter().position(lone) {
				let d = at.sides.remove(k);
				let Some(values) = self.letter_from(&d, letters, s)? else {
					return Ok(None);
				};
				for (v, value) in values {
					let to = [(v, value)];
					let mut next = at.clone();
					next.sides = at.sides.iter().map(|d| put(d, &to)).collect();
					next.values = at.values.iter().map(|(u, v)| (u.clone(), put(v, &to))).collect();
					next.given = at.given.iter().map(|(u, v)| (u.clone(), put(v, &to))).collect();
					next.given.extend(to);
					next.seen = false;
					open.push_back(next);
				}
				continue;
			}
			if !at.seen && !at.sides.is_empty() {
				at.seen = true;
				let rational = at.sides.iter().all(|d| rational_in(d, &names));
				let linear = rational && at.sides.iter().all(|d| solve::degree(d, &asked) == Some(1));
				// TI has the general answer only for a*x+y=1 and x+a*y=1.
				if linear && count == 1 && answered {
					continue;
				}
				if !linear && let Some((u, value)) = self.unknown_from(&at.sides, unknowns, s)? {
					let to = [(u, value)];
					at.sides = at.sides.iter().map(|d| put(d, &to)).collect();
					at.values = at.values.iter().map(|(u, v)| (u.clone(), put(v, &to))).collect();
					at.values.extend(to);
					at.seen = false;
					open.push_front(at);
					continue;
				}
				if rational {
					let Some(basis) = self.basis(&at.sides, &names, s)? else {
						return Ok(None);
					};
					if basis.iter().any(|d| free_names(d).is_empty()) {
						continue;
					}
					if linear && !divided {
						at.sides.extend(basis.into_iter().filter(lone));
					} else {
						at.sides = basis;
						at.hidden = at.given.is_empty();
					}
					open.push_front(at);
					continue;
				}
			}
			if at.given.is_empty() && !all {
				continue;
			}
			// Nor has it m2=0 for the speeds after a collision.
			if answered && at.hidden && at.given.iter().all(|(v, _)| beside(v)) {
				continue;
			}
			let Some(rows) = self.rows_of_case(name, &at, unknowns, s)? else {
				return Ok(None);
			};
			for (row, more) in rows {
				let special = !at.given.is_empty();
				let mut conditions: Vec<MathNode> = (at.given.iter())
					.map(|(v, value)| MathNode::binary(BinaryOp::Eq, v.clone(), value.clone()))
					.collect();
				conditions.extend(more);
				let mut to: Vec<_> = unknowns.iter().cloned().zip(row.iter().cloned()).collect();
				to.extend(at.given.iter().cloned());
				match self.solves(sides, &to, unknowns, s)? {
					None => return Ok(None),
					Some(None) => {}
					Some(Some(unequal)) => {
						conditions.extend(unequal);
						found.push(Case {
							row,
							conditions,
							special,
						});
					}
				}
			}
		}
		Ok(Some(found))
	}

	/// The factors with names of each side; none for a number that is not 0. A side that is 0 is left out.
	fn factors(
		&mut self,
		sides: &[MathNode],
		names: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<Vec<MathNode>>>, CasError> {
		if sides.is_empty() {
			return Ok(Some(Vec::new()));
		}
		let mut t = Translator::new(s);
		let mut codes = Vec::new();
		for d in sides {
			let d = solve::fractions(d).unwrap_or_else(|| d.clone());
			let code = t.expr(&d)?;
			codes.push(match rational_in(&d, names) {
				true => format!("factors(numer(normal({code})))"),
				false => format!("factors({code})"),
			});
		}
		let Tree::Vec(_, all) = self.giac(&format!("[{}]", codes.join(",")), s)? else {
			return Ok(None);
		};
		let mut out = Vec::new();
		for t in &all {
			let Tree::Vec(_, t) = t else { return Ok(None) };
			let mut factors = Vec::new();
			let mut none = false;
			for f in t.iter().step_by(2) {
				let Some(f) = self.read_tree(f, s) else { return Ok(None) };
				match solve::value_of(&f, s) {
					Some(v) => none |= v.abs() < 1e-12,
					None if free_names(&f).is_empty() => return Ok(None),
					None if !factors.contains(&f) => factors.push(f),
					None => {}
				}
			}
			// x before sin(y), as TI has them.
			factors.sort_by_key(|f| !matches!(f, MathNode::Symbol(_)));
			if !none {
				out.push(factors);
			}
		}
		Ok(Some(out))
	}

	fn basis(
		&mut self,
		sides: &[MathNode],
		names: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<MathNode>>, CasError> {
		let mut t = Translator::new(s);
		let codes = |t: &mut Translator, l: &[MathNode]| -> Result<String, CasError> {
			Ok(l.iter().map(|n| t.expr(n)).collect::<Result<Vec<_>, _>>()?.join(","))
		};
		let (sides, names) = (codes(&mut t, sides)?, codes(&mut t, names)?);
		Ok(match self.giac(&format!("gbasis([{sides}],[{names}],plex)"), s)? {
			Tree::Vec(_, basis) => basis.iter().map(|t| self.read_tree(t, s)).collect(),
			_ => None,
		})
	}

	/// The values of a letter for which `d` is 0: a=0, or a=b.
	fn letter_from(
		&mut self,
		d: &MathNode,
		letters: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<(MathNode, MathNode)>>, CasError> {
		let there: Vec<&MathNode> = letters.iter().filter(|v| has(d, v)).collect();
		for v in &there {
			if there.len() > 1 {
				let slope = MathNode::call(nspire_math::DERIVATIVE, vec![d.clone(), (*v).clone()]);
				let slope = self.symbolic(&slope, s)?;
				if solve::value_of(&slope, s).is_none_or(|v| v == 0.0) {
					continue;
				}
			}
			let r = self.symbolic(&MathNode::call("solve", vec![zero(d.clone()), (*v).clone()]), s)?;
			let values = solutions_of(&r, v);
			return Ok(values.map(|l| l.into_iter().flatten().map(|at| ((*v).clone(), at)).collect()));
		}
		Ok(None)
	}

	/// An unknown that one side gives for all values of the others, and its value.
	fn unknown_from(
		&mut self,
		sides: &[MathNode],
		unknowns: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<(MathNode, MathNode)>, CasError> {
		if sides.len() < 2 {
			return Ok(None);
		}
		for d in sides {
			for u in unknowns.iter().filter(|u| has(d, u)) {
				let slope = MathNode::call(nspire_math::DERIVATIVE, vec![d.clone(), u.clone()]);
				let slope = self.symbolic(&slope, s)?;
				if solve::value_of(&slope, s).is_none_or(|v| v == 0.0) {
					continue;
				}
				let rest = MathNode::negate(put(d, &[(u.clone(), MathNode::int(0))]));
				let value = self.symbolic(&MathNode::binary(BinaryOp::Div, rest, slope), s)?;
				return Ok(Some((u.clone(), value)));
			}
		}
		Ok(None)
	}

	/// The solutions of a system that is one case, each with the conditions that the engine gives.
	#[allow(clippy::type_complexity)]
	fn rows_of_case(
		&mut self,
		name: &str,
		at: &Open,
		unknowns: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<(Vec<MathNode>, Vec<MathNode>)>>, CasError> {
		let command = if name.eq_ignore_ascii_case("cSolve") {
			"cSolve"
		} else {
			"solve"
		};
		let left: Vec<MathNode> = (unknowns.iter())
			.filter(|u| at.sides.iter().any(|d| has(d, u)))
			.cloned()
			.collect();
		let equations: Vec<MathNode> = at.sides.iter().cloned().map(zero).collect();
		let mut found: Vec<(Vec<(MathNode, MathNode)>, Vec<MathNode>)> = Vec::new();
		if left.is_empty() {
			found.push((Vec::new(), Vec::new()));
		} else {
			let entry = match left.as_slice() {
				[x] => {
					let and = |a, b| MathNode::binary(BinaryOp::And, a, b);
					let Some(all) = equations.into_iter().reduce(and) else {
						return Ok(None);
					};
					vec![all, x.clone()]
				}
				_ => vec![MathNode::List(equations), MathNode::List(left.clone())],
			};
			let r = self.expression(&MathNode::call(command, entry), s)?;
			if r == MathNode::Constant(Constant::False) {
				return Ok(Some(Vec::new()));
			}
			let mut alts = Vec::new();
			split_or(&r, &mut alts);
			for a in &alts {
				let mut parts = Vec::new();
				split_and(a, &mut parts);
				let (mut values, mut conditions) = (Vec::new(), Vec::new());
				for p in parts {
					match left.iter().find_map(|u| Some((u, equal_to(p.clone(), u)?))) {
						Some((u, at)) => values.push((u.clone(), at)),
						None => conditions.push(p.clone()),
					}
				}
				if values.len() != left.len() {
					return Ok(None);
				}
				found.push((values, conditions));
			}
		}
		let mut rows = Vec::new();
		for (mut values, conditions) in found {
			for u in unknowns {
				if !left.contains(u) && !at.values.iter().any(|(v, _)| v == u) {
					self.constants.0 += 1;
					let any = format!("{}{}", nspire_math::chars::ARB_REAL, self.constants.0);
					values.push((u.clone(), MathNode::Symbol(any)));
				}
			}
			let mut row = Vec::new();
			for u in unknowns {
				let own = values.iter().find(|(v, _)| v == u);
				row.push(match own.or_else(|| at.values.iter().find(|(v, _)| v == u)) {
					Some((_, at)) if own.is_some() => at.clone(),
					Some((_, at)) => self.expression(&put(at, &values), s)?,
					None => return Ok(None),
				});
			}
			rows.push((row, conditions));
		}
		Ok(Some(rows))
	}

	/// Whether the values solve the system, with what must not be 0 for that: `Some(None)` when they do not,
	/// `None` when it stays open.
	#[allow(clippy::type_complexity)]
	fn solves(
		&mut self,
		sides: &[MathNode],
		to: &[(MathNode, MathNode)],
		unknowns: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Option<Vec<MathNode>>>, CasError> {
		let letter = [0.531_807, 1.718_281, -0.613_702, -2.312_419, 7.392_015];
		let place = |n: &MathNode, at: f64| {
			let whole = |v: &str| v.starts_with(nspire_math::chars::ARB_INT);
			let n = (free_names(n).iter()).fold(n.clone(), |n, v| {
				substitute(&n, v, &commands::float(if whole(v) { 1.0 } else { at }))
			});
			solve::value_of(&n, s)
		};
		for d in sides {
			let there = put(d, to);
			let Some(v) = letter.iter().find_map(|at| place(&there, *at)) else {
				return Ok(Some(None));
			};
			if v.abs() > 1e-7 {
				return Ok(None);
			}
		}
		let mut unequal = Vec::new();
		for d in sides.iter().flat_map(|d| divides_by(d, unknowns)) {
			let d = self.expression(&put(d, to), s)?;
			match solve::value_of(&d, s) {
				Some(0.0) => return Ok(Some(None)),
				Some(_) => {}
				None => {
					let c = MathNode::binary(BinaryOp::Ne, d, MathNode::int(0));
					if !unequal.contains(&c) {
						unequal.push(c);
					}
				}
			}
		}
		Ok(Some(Some(unequal)))
	}

	/// Whether the rows have a solution, also as a value of their free constants.
	fn is_among(&self, rows: &[Vec<MathNode>], unknowns: &[MathNode], row: &[MathNode], s: &DisplaySettings) -> bool {
		let mut names: Vec<String> = rows.iter().flatten().chain(row).flat_map(free_names).collect();
		names.sort();
		names.dedup();
		// Each letter and each constant of the row has a number of its own; the constants of the rows stay free.
		let number = |n: &MathNode, all: bool| {
			(names.iter().enumerate())
				.filter(|(_, v)| all || !arbitrary(v))
				.fold(n.clone(), |n, (k, v)| {
					substitute(&n, v, &commands::float(0.531_807 + 0.173 * k as f64))
				})
		};
		let rows = (rows.iter())
			.map(|r| r.iter().map(|v| number(v, false)).collect())
			.collect();
		let row: Vec<MathNode> = row.iter().map(|v| number(v, true)).collect();
		row.iter().all(|v| solve::value_of(v, s).is_some())
			&& self.has_solution(&MathNode::Matrix(rows), unknowns, &row, s)
	}
}

/// The denominators in `n` that have an unknown.
fn divides_by<'n>(n: &'n MathNode, unknowns: &[MathNode]) -> impl Iterator<Item = &'n MathNode> + use<'n> {
	let mut below = Vec::new();
	visit(n, &mut |c| {
		if let MathNode::Binary {
			op: BinaryOp::Div, rhs, ..
		} = c
			&& unknowns.iter().any(|u| has(rhs, u))
		{
			below.push(rhs.as_ref());
		}
	});
	below.into_iter()
}

/// What a row with a free constant divides by, with the unknowns in the place of their constants: x for x=c1 and
/// y=a/c1. The row has no value where that is 0.
fn divisors(rows: &[Vec<MathNode>], unknowns: &[MathNode]) -> Vec<MathNode> {
	let mut found = Vec::new();
	for row in rows {
		let to: Vec<(MathNode, MathNode)> = (row.iter().zip(unknowns))
			.filter(|(v, _)| matches!(v, MathNode::Symbol(v) if arbitrary(v)))
			.map(|(v, u)| (v.clone(), u.clone()))
			.collect();
		if to.is_empty() {
			continue;
		}
		for v in row {
			visit(v, &mut |c| {
				if let MathNode::Binary {
					op: BinaryOp::Div, rhs, ..
				} = c
					&& !free_names(rhs).is_empty()
				{
					let d = renamed(rhs, &to);
					if !found.contains(&d) {
						found.push(d);
					}
				}
			});
		}
	}
	found
}

/// Whether a constant is one of c1, c2 and n1, n2.
fn arbitrary(v: &str) -> bool {
	v.starts_with(nspire_math::chars::ARB_REAL) || v.starts_with(nspire_math::chars::ARB_INT)
}

/// The letter and its value in a=0.
fn given_by(c: &MathNode) -> Option<(MathNode, MathNode)> {
	match c {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if matches!(lhs.as_ref(), MathNode::Symbol(_)) => Some((lhs.as_ref().clone(), rhs.as_ref().clone())),
		_ => None,
	}
}

/// The values of `x=a or x=b`, one in a row, also under conditions.
fn solutions_of(r: &MathNode, x: &MathNode) -> Option<Vec<Vec<MathNode>>> {
	if *r == MathNode::Constant(Constant::False) {
		return Some(Vec::new());
	}
	if let MathNode::List(l) = r {
		return Some(l.iter().map(|v| vec![v.clone()]).collect());
	}
	let mut alts = Vec::new();
	split_or(r, &mut alts);
	let value = |a: &MathNode| {
		let mut parts = Vec::new();
		split_and(a, &mut parts);
		parts.iter().find_map(|p| equal_to((*p).clone(), x)).map(|v| vec![v])
	};
	alts.iter().map(value).collect()
}

/// Whether a product or a power with letters stands in `n`: a factor of it can be 0.
fn has_product(n: &MathNode) -> bool {
	calculus::holds(n, &|c| {
		matches!(c, MathNode::Binary { op: BinaryOp::Mul | BinaryOp::Div, lhs, rhs }
			if !free_names(lhs).is_empty() && !free_names(rhs).is_empty())
	})
}
