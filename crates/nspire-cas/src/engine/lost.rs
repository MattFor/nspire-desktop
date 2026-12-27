//! Answers to an equation, tried with numbers: the engine calls sin(x)=cos(a)*x false, and x=0 solves it; it finds
//! x=0 alone for mod(x,2)*x=0. An answer that leaves out a solution, or has a place where the entry has no value, is
//! not given.

use super::periodic::{binder, compared, count_in, equal_to, truth, unsolved};
use super::*;
use crate::commands::root;

/// Numbers for the letters, the first of them for the first letter.
const NUMBERS: [[f64; 3]; 8] = [
	[2.3, 1.7, 0.6],
	[-1.3, 0.7, 2.9],
	[0.45, -2.1, -3.4],
	[-2.6, -0.8, 1.2],
	// For a condition like a>5.
	[7.3, 0.3, -4.2],
	[-8.1, 3.7, 1.1],
	[13.0, -1.6, 0.4],
	[-37.0, 14.5, 7.7],
];
/// So many of them that meet the conditions are enough.
const ENOUGH: usize = 4;
/// Solutions are looked for up to here on each side of 0.
const WIDE: f64 = 40.0;

/// An equation with its bounds, and the answer to it.
struct Entry<'a> {
	f: MathNode,
	conds: Vec<MathNode>,
	letters: Vec<String>,
	x: &'a str,
	unequal: bool,
	complex: bool,
	/// Places of the answer next to one without a value, at which the entry has one.
	sure: Vec<MathNode>,
	answer: MathNode,
}

/// `n` with numbers for the letters, but for one.
fn put(n: &MathNode, letters: &[String], numbers: &[f64], but: Option<usize>) -> MathNode {
	let all = letters.iter().zip(numbers).enumerate();
	all.filter(|(k, _)| Some(*k) != but)
		.fold(n.clone(), |n, (_, (name, value))| {
			substitute(&n, name, &commands::float(*value))
		})
}

/// The bound `c` of `x` with a limit up to 100, which holds where `c` does; `None` for one without that.
fn wider(c: &MathNode, x: &str) -> Option<MathNode> {
	let MathNode::Binary { op, lhs, rhs } = c else {
		return Some(c.clone());
	};
	let (op, limit, on_left) = match (lhs.as_ref(), rhs.as_ref()) {
		(MathNode::Symbol(v), limit) if name_key(v) == name_key(x) => (*op, limit, true),
		(limit, MathNode::Symbol(v)) if name_key(v) == name_key(x) => (*op, limit, false),
		_ => return Some(c.clone()),
	};
	let Some(v) = value_of(limit, &DisplaySettings::default()).filter(|v| v.abs() > 100.0) else {
		return Some(c.clone());
	};
	let above = matches!(op, BinaryOp::Gt | BinaryOp::Ge) == on_left;
	(is_relation(op) && above == (v > 0.0)).then(|| {
		let limit = if v > 0.0 {
			MathNode::int(100)
		} else {
			MathNode::negate(MathNode::int(100))
		};
		let x = MathNode::sym(x);
		let (lhs, rhs) = if on_left { (x, limit) } else { (limit, x) };
		MathNode::binary(op, lhs, rhs)
	})
}

impl GiacCas {
	/// The answer `r` of solve or zeros without places that are not real, or the entry as typed where `r` is wrong.
	pub(super) fn unless_solutions_lost(&mut self, n: &MathNode, r: MathNode, s: &DisplaySettings) -> MathNode {
		let Some(mut entry) = self.entry_of(n, &r, s) else {
			return if s.complex == ComplexFormat::Real {
				let r = self.real_rows(n, r, s);
				self.with_plain_rows(n, r, s)
			} else {
				r
			};
		};
		if !entry.complex && !entry.unequal && s.complex == ComplexFormat::Real {
			(entry.answer, entry.sure) = self.real_places(&entry, s);
		}
		if !entry.unequal && !entry.letters.is_empty() {
			entry.answer = self.under_conditions(&entry, s);
		}
		let ranges = calculus::holds(
			&entry.answer,
			&|c| matches!(c, MathNode::Binary { op, .. } if is_relation(*op)),
		);
		if ranges
			&& !entry.complex
			&& !entry.unequal
			&& entry.letters.is_empty()
			&& !matches!(entry.answer, MathNode::Binary { op: BinaryOp::With, .. })
			&& !periodic::counted(&entry.answer)
			&& let Some(cut) = self.other_ranges(&entry, s)
		{
			return cut.unwrap_or_else(|| unsolved(n));
		}
		// Equations with sin, cos or tan have a check of their own.
		let call = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				..
			} => lhs,
			n => n,
		};
		if !entry.complex
			&& !entry.unequal
			&& entry.letters.is_empty()
			&& self.asks_for_angles(call)
			&& let Some(whole) = self.with_missing_waves(n, &entry.f, &entry.conds, &entry.answer, s)
		{
			return whole;
		}
		let checked = entry.letters.is_empty() && (entry.complex || self.asks_for_angles(call));
		if checked || self.loses_a_solution(&entry, s) != Some(true) {
			return entry.answer;
		}
		// 4^x and 2^(2*x)+1 are the same to 14 digits, far out.
		let none = entry.answer == MathNode::Constant(Constant::False);
		let zero = MathNode::binary(BinaryOp::Eq, entry.f.clone(), MathNode::int(0));
		if none && matches!(self.always(&zero, s), Ok(Some(false))) {
			return entry.answer;
		}
		let alone = entry.letters.is_empty() && !integrals::steps_in(&entry.f, &name_key(entry.x));
		let found = if alone { self.searched_between(n, s) } else { None };
		found.unwrap_or_else(|| unsolved(n))
	}

	/// Where the ranges of the answer are not the places that solve the entry, as 0≤x≤2 for sign(x)=1 and 0≤x≤2: the
	/// ranges without the bounds, cut by these; inside `None` where they are wrong too.
	fn other_ranges(&mut self, e: &Entry, s: &DisplaySettings) -> Option<Option<MathNode>> {
		let and = |a, b| MathNode::binary(BinaryOp::And, a, b);
		let zero = MathNode::binary(BinaryOp::Eq, e.f.clone(), MathNode::int(0));
		let whole = (e.conds.iter().cloned()).fold(zero.clone(), and);
		let steps = integrals::steps_in(&e.f, &name_key(e.x));
		let right = |me: &Self, r: &MathNode| {
			if steps {
				me.same_truth(&whole, r, e.x, (-60.0, 60.0), &[], s)
			} else {
				!me.differs(&whole, r, e.x, s)
			}
		};
		if right(self, &e.answer) {
			return None;
		}
		if e.conds.is_empty() {
			return Some(None);
		}
		let call = MathNode::call("solve", vec![zero, MathNode::sym(e.x)]);
		let Ok(alone) = self.expression(&call, s) else {
			return Some(None);
		};
		let mut alts = Vec::new();
		split_or(&alone, &mut alts);
		let within = |a: &MathNode| {
			let all = e.conds.iter().fold(unchained(a), |a, c| and(a, unchained(c)));
			let mut parts = Vec::new();
			split_and(&all, &mut parts);
			// Lower ends, upper ends, the others: of 2≤x<3 and x<5/2 each kind becomes one.
			let kind = |c: &MathNode| match bounds_of(&[c], e.x) {
				(Some(_), _) => 0,
				(_, Some(_)) => 1,
				_ => 2,
			};
			let one = |k| parts.iter().filter(|c| kind(c) == k).map(|c| (*c).clone()).reduce(and);
			let kinds = [0, 1, 2].into_iter().filter_map(one).map(merge_bounds);
			kinds
				.reduce(and)
				.map_or(MathNode::Constant(Constant::True), merge_bounds)
		};
		let cut = (alts.iter().map(within))
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.map(merge_bounds);
		Some(cut.filter(|r| right(self, r)))
	}

	/// Whether a place shows that `r` is no answer to `whole`, more than rounding does.
	fn differs(&self, whole: &MathNode, r: &MathNode, x: &str, s: &DisplaySettings) -> bool {
		let env = self.env();
		let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1.0 + a.abs());
		let near = |n| compared(n, x, &env, s.angle, close);
		let exact = |n| truth(n, x, &env, s.angle);
		let (Some(a), Some(b), Some(near_a), Some(near_b)) = (exact(whole), exact(r), near(whole), near(r)) else {
			return false;
		};
		let mut places: Vec<f64> = (-240..=240).map(|k| f64::from(k) / 4.0).collect();
		places.extend((0..400).map(|k| 120.0 * ((f64::from(k) * 0.618_034).fract() - 0.5)));
		// The 1/3 of x≠1/3.
		visit(whole, &mut |c| {
			if let MathNode::Binary { op, rhs, .. } = c
				&& (is_relation(*op) || *op == BinaryOp::Ne)
			{
				places.extend(self.number(rhs, s));
			}
		});
		places.into_iter().any(|t| a(t) != b(t) && near_a(t) != near_b(t))
	}

	/// The answer `r` to a system without the rows that are not real: y=√(−√(2)), and x=3 of y=(x-3)*√(x-5).
	pub(super) fn real_rows(&mut self, n: &MathNode, r: MathNode, s: &DisplaySettings) -> MathNode {
		let body = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				..
			} => lhs,
			n => n,
		};
		let MathNode::Call { name, args } = body else {
			return r;
		};
		let [what, MathNode::List(unknowns)] = args.as_slice() else {
			return r;
		};
		if !["solve", "zeros"].contains(&name.to_lowercase().as_str()) {
			return r;
		}
		// An entry as typed keeps its bound.
		let open = |r: &MathNode| *r == *body || r == n || *r == unsolved(n);
		if let Some(better) = self.curves_that_meet(n, Some(&r).filter(|r| !open(r)), s) {
			return better;
		}
		if r == *body {
			return n.clone();
		}
		if let Some(r) = self.not_false_by_a_bound(n, &r, s) {
			return r;
		}
		let r = self.with_whole_decimals(&r, s);
		let whole = self.with_definitions(what, calculus::DEPTH);
		let mut real = |row: &[(&MathNode, &MathNode)]| {
			row.iter().all(|(u, at)| {
				let known = !has_root(at)
					|| !free_names(at).is_empty()
					|| self.number(at, s).is_some()
					|| !matches!(self.expression(&MathNode::call("approx", vec![(*at).clone()]), s), Err(e) if e.code() == 800);
				if !known || **at == MathNode::Constant(Constant::Undef) {
					return false;
				}
				let MathNode::Symbol(x) = u else { return true };
				let others = row.iter().filter(|(o, _)| o != u);
				let there = others.fold(whole.clone(), |n, (o, at)| match o {
					MathNode::Symbol(o) => substitute(&n, o, at),
					_ => n,
				});
				let alone = free_names(&there).iter().all(|v| *v == name_key(x));
				let place = self.number(at, s).filter(|_| alone);
				place.is_none_or(|t| !self.is_not_real(&there, x, (at, t), s))
			})
		};
		if let MathNode::Matrix(mut rows) = r {
			rows.retain(|row| real(&unknowns.iter().zip(row).collect::<Vec<_>>()));
			return if rows.is_empty() {
				MathNode::List(Vec::new())
			} else {
				MathNode::Matrix(rows)
			};
		}
		if !matches!(
			r,
			MathNode::Binary {
				op: BinaryOp::Or | BinaryOp::And | BinaryOp::Eq,
				..
			}
		) {
			return r;
		}
		let mut alts = Vec::new();
		split_or(&r, &mut alts);
		alts.retain(|a| {
			let mut parts = Vec::new();
			split_and(a, &mut parts);
			let row: Vec<_> = (parts.into_iter())
				.filter_map(|p| match p {
					MathNode::Binary {
						op: BinaryOp::Eq,
						lhs,
						rhs,
					} if unknowns.contains(lhs) => Some((&**lhs, &**rhs)),
					_ => None,
				})
				.collect();
			real(&row)
		});
		(alts.into_iter())
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or(MathNode::Constant(Constant::False))
	}

	/// The answer `r` of a system with each row once, and with 0 for a rest such as 10^(−14) where 0 solves it.
	fn with_plain_rows(&self, n: &MathNode, r: MathNode, s: &DisplaySettings) -> MathNode {
		let (body, bounds) = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => (lhs.as_ref(), Some(rhs)),
			n => (n, None),
		};
		let MathNode::Call { name, args } = body else { return r };
		let [what, MathNode::List(unknowns)] = args.as_slice() else {
			return r;
		};
		let zeros = name.eq_ignore_ascii_case("zeros");
		let given =
			systems::rows_of(&r, unknowns).filter(|rows| zeros || systems::alternatives(rows.clone(), unknowns) == r);
		let whole = self.with_definitions(what, calculus::DEPTH);
		let (Some(given), Some(equations)) = (given, systems::equations_of(zeros, &whole)) else {
			return r;
		};
		// The value of `n` with the small values of a row times `k`.
		let value = |n: &MathNode, row: &[MathNode], k: f64| {
			let there = unknowns.iter().zip(row).fold(n.clone(), |n, (u, at)| match u {
				MathNode::Symbol(u) => substitute(&n, u, &self.times_where_small(at, k, s)),
				_ => n,
			});
			self.number(&there, s)
		};
		// How far the sides are apart there.
		let apart = |row: &[MathNode], k: f64| {
			let at = |n: &MathNode| value(n, row, k);
			let sides = equations.iter().map(|e| match e {
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} => Some((at(lhs)? - at(rhs)?).abs()),
				_ => None,
			});
			sides
				.collect::<Option<Vec<_>>>()
				.map(|all| all.into_iter().fold(0.0, f64::max))
		};
		let mut rows: Vec<Vec<MathNode>> = Vec::new();
		for row in &given {
			// As in `with_plain_numbers`.
			let rest = row.iter().any(|at| self.times_where_small(at, 0.0, s) != *at)
				&& matches!([0.0, 0.5, 1.0].map(|k| apart(row, k)), [Some(start), Some(half), Some(end)]
					if start == 0.0 && end >= 1e-3 * half);
			let row = match rest {
				true => row.iter().map(|at| self.times_where_small(at, 0.0, s)).collect(),
				false => row.clone(),
			};
			// x>0 leaves 0 out, but not the 10^(−14) that stood for it.
			let outside = rest
				&& bounds.is_some_and(|b| {
					let met = MathNode::call("when", vec![b.as_ref().clone(), MathNode::int(1), MathNode::int(0)]);
					value(&met, &row, 1.0) == Some(0.0)
				});
			if !outside && !rows.contains(&row) {
				rows.push(row);
			}
		}
		match r {
			_ if rows == given => r,
			MathNode::Matrix(_) if rows.is_empty() => MathNode::List(Vec::new()),
			MathNode::Matrix(_) => MathNode::Matrix(rows),
			_ => systems::alternatives(rows, unknowns),
		}
	}

	/// A decimal below 10^(−9) times `k`; another value as it is.
	fn times_where_small(&self, at: &MathNode, k: f64, s: &DisplaySettings) -> MathNode {
		match self.number(at, s) {
			Some(v) if contains_float(at) && v != 0.0 && v.abs() < 1e-9 => commands::float(k * v),
			_ => at.clone(),
		}
	}

	/// The solutions of an entry for which the engine has the error `e`: √(x)=x^2-x has the roots of a cubic, which it
	/// cannot write. A function of its own: a larger frame of `expression` takes depth from functions that call
	/// themselves.
	#[inline(never)]
	pub(super) fn solved_by_numbers(
		&mut self,
		n: &MathNode,
		e: CasError,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		if !matches!(e.code(), 40 | 800) && !matches!(e, CasError::Unsupported(_)) {
			return Err(e);
		}
		let call = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				..
			} => lhs,
			n => n,
		};
		if !matches!(top_call(call).as_deref(), Some("solve" | "zeros")) {
			return Err(e);
		}
		let found = self.curves_that_meet(n, None, s);
		found.or_else(|| self.searched_between(n, s)).ok_or(e)
	}

	/// Another answer to a system with y=f(x) in it when `r` leaves out a point of the curves or has a false one, or is
	/// none: the engine gives (0,0) alone for y=√(x) and y=x^2-x. The other equation with f(x) for y has x alone. Also
	/// `r` itself where it rightly says that there is no point.
	pub(super) fn curves_that_meet(
		&mut self,
		n: &MathNode,
		r: Option<&MathNode>,
		s: &DisplaySettings,
	) -> Option<MathNode> {
		let (body, given) = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => (lhs.as_ref(), Some(rhs.as_ref())),
			n => (n, None),
		};
		let MathNode::Call { name, args } = body else {
			return None;
		};
		let [what, MathNode::List(unknowns)] = args.as_slice() else {
			return None;
		};
		let zeros = name.eq_ignore_ascii_case("zeros");
		if !zeros && !name.eq_ignore_ascii_case("solve") || s.complex != ComplexFormat::Real {
			return None;
		}
		let equations = systems::equations_of(zeros, what)?;
		let free = |u: &MathNode| matches!(u, MathNode::Symbol(v) if self.find(v).is_none());
		let side = |e: &MathNode| matches!(e, MathNode::Binary { lhs, rhs, .. } if systems::rational_in(lhs, unknowns) && systems::rational_in(rhs, unknowns));
		// Polynomials have a check of their own, and so have sin, cos and tan.
		if !equations.iter().all(is_equation)
			|| !unknowns.iter().all(free)
			|| equations.iter().all(side)
			|| self.asks_for_angles(body)
		{
			return None;
		}
		// x=(0<x<3) is no place.
		let r = r.filter(|r| {
			!systems::rows_of(r, unknowns)
				.is_some_and(|rows| rows.iter().flatten().any(|at| calculus::holds(at, &is_comparison)))
		});
		let rows = r.map_or(Some(Vec::new()), |r| systems::rows_of(r, unknowns))?;
		let (f, other, y, x) = self.curve_in(&equations, unknowns, s).ok()??;
		let (MathNode::Symbol(y), MathNode::Symbol(v)) = (y, x) else {
			return None;
		};
		// x^2=1 beside y=√(x) does not say that √(x) is real.
		if !free_names(other).contains(&name_key(y)) {
			return None;
		}
		let MathNode::Binary { lhs, rhs, .. } = substitute(other, y, &f) else {
			return None;
		};
		let mut conds = Vec::new();
		if let Some(given) = given {
			split_and(given, &mut conds);
		}
		let conds: Vec<_> = conds.into_iter().map(|c| substitute(c, y, &f)).collect();
		let side = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
		if std::iter::once(&side)
			.chain(&conds)
			.flat_map(free_names)
			.any(|k| k != name_key(v))
		{
			return None;
		}
		let first = unknowns.first() == Some(x);
		let places = rows
			.into_iter()
			.map(|row| vec![row[usize::from(!first)].clone()])
			.collect();
		let mut entry = Entry {
			f: side.clone(),
			conds: conds.clone(),
			letters: Vec::new(),
			x: v,
			unequal: false,
			complex: false,
			sure: Vec::new(),
			answer: systems::alternatives(places, std::slice::from_ref(x)),
		};
		if let Some(r) = r {
			let lost = self.loses_a_solution(&entry, s);
			if lost != Some(true) {
				let none = entry.answer == MathNode::Constant(Constant::False);
				return (none && lost == Some(false)).then(|| r.clone());
			}
		}
		let zero = MathNode::binary(BinaryOp::Eq, side, MathNode::int(0));
		let mut alone = MathNode::call("solve", vec![zero, x.clone()]);
		if let Some(all) = conds.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) {
			alone = MathNode::binary(BinaryOp::With, alone, all);
		}
		let typed = Some(n.clone());
		let mut places = None;
		for search in [false, true] {
			let at = if search {
				self.searched_between(&alone, s)
			} else {
				self.symbolic(&alone, s).ok()
			};
			let Some(at) = at else { continue };
			entry.answer = at;
			// x=−2 of x^2+√(x)^2=2
			(entry.answer, entry.sure) = self.real_places(&entry, s);
			if let Some(rows) = systems::rows_of(&entry.answer, std::slice::from_ref(x))
				&& self.loses_a_solution(&entry, s) == Some(false)
			{
				places = Some(rows);
				break;
			}
		}
		let Some(places) = places else { return typed };
		let mut rows = Vec::new();
		for at in places.into_iter().flatten() {
			let Ok(height) = self.symbolic(&substitute(&f, v, &at), s) else {
				return typed;
			};
			rows.push(if first { vec![at, height] } else { vec![height, at] });
		}
		Some(if !zeros {
			systems::alternatives(rows, unknowns)
		} else if rows.is_empty() {
			MathNode::List(Vec::new())
		} else {
			MathNode::Matrix(rows)
		})
	}

	/// The rows `r` with one number for x=2-1.55715.
	fn with_whole_decimals(&self, r: &MathNode, s: &DisplaySettings) -> MathNode {
		match r {
			MathNode::Binary {
				op: op @ (BinaryOp::Or | BinaryOp::And),
				lhs,
				rhs,
			} => MathNode::binary(*op, self.with_whole_decimals(lhs, s), self.with_whole_decimals(rhs, s)),
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => MathNode::binary(BinaryOp::Eq, lhs.as_ref().clone(), self.with_whole_decimals(rhs, s)),
			MathNode::Matrix(rows) => {
				let rows = rows
					.iter()
					.map(|row| row.iter().map(|v| self.with_whole_decimals(v, s)).collect());
				MathNode::Matrix(rows.collect())
			}
			MathNode::Binary { .. } | MathNode::Call { .. } if contains_float(r) => {
				self.number(r, s).map_or_else(|| r.clone(), commands::float)
			}
			r => r.clone(),
		}
	}

	/// The entry as typed where `r` says that a system has no solution between its bounds, and without them it has no
	/// answer; the solutions of that answer that meet the bounds. `None`: `r` can stay.
	fn not_false_by_a_bound(&mut self, n: &MathNode, r: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let mut conds = Vec::new();
		let body = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => {
				split_and(rhs, &mut conds);
				lhs.as_ref()
			}
			n => n,
		};
		let MathNode::Call { name, args } = body else {
			return None;
		};
		let mut parts = Vec::new();
		split_and(&args[0], &mut parts);
		let (parts, beside): (Vec<_>, Vec<_>) = (parts.into_iter()).partition(|p| !is_comparison(p) || is_equation(p));
		conds.extend(beside);
		let nothing =
			|r: &MathNode| matches!(r, MathNode::Constant(Constant::False)) || *r == MathNode::List(Vec::new());
		if !nothing(r) || conds.is_empty() {
			return None;
		}
		let what = (parts.into_iter().cloned()).reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))?;
		let alone = MathNode::call(name, vec![what, args[1].clone()]);
		let same = |c: &MathNode| matches!(c, MathNode::Call { name: other, .. } if other.eq_ignore_ascii_case(name));
		let told = self.warnings.borrow().clone();
		let r = self.symbolic(&alone, s).ok()?;
		if calculus::holds(&r, &same) || r == unsolved(&alone) {
			return Some(n.clone());
		}
		let unknowns = free_names(&args[1]);
		let numbers = free_names(&r).iter().all(|v| unknowns.contains(v));
		let left = numbers.then(|| self.filter_solutions(r, body, &conds, s));
		let left = left.filter(|r| !nothing(r));
		// Without the bounds the list of decimals ends early, but false stays the answer between them.
		if left.is_none() {
			self.warnings.replace(told);
		}
		left
	}

	/// The answer without the solutions that meet the conditions for no letter: x=−a and a≥0 with x>0.
	fn under_conditions(&mut self, e: &Entry, s: &DisplaySettings) -> MathNode {
		let x = MathNode::sym(e.x);
		let conds: Vec<_> = e
			.conds
			.iter()
			.filter(|c| free_names(c).contains(&name_key(e.x)))
			.collect();
		if conds.is_empty() {
			return e.answer.clone();
		}
		let env = self.env();
		let letters: Vec<_> = e.conds.iter().filter(|c| !conds.contains(c)).collect();
		// Whether `at` with its own conditions is a solution for these numbers; `None`: it has no value.
		let meets = |at: &MathNode, own: &[&MathNode], numbers: &[f64]| {
			let put = |n: &MathNode| put(n, &e.letters, numbers, None);
			let t = self.number(&put(at), s)?;
			let holds = |c: &MathNode| truth(&put(c), e.x, &env, s.angle).is_none_or(|holds| holds(t));
			(own.iter().all(|c| holds(c)) && letters.iter().all(|c| holds(c))).then(|| conds.iter().all(|c| holds(c)))
		};
		let scales = [1.0, 0.01, 30.0, 1e4, 1e7];
		let samples: Vec<Vec<f64>> = (NUMBERS.iter())
			.flat_map(|n| scales.map(|k| (0..e.letters.len()).map(|i| k * (n[i % 3] + (i / 3) as f64)).collect()))
			.collect();
		let possible = |at: &MathNode, own: &[&MathNode]| {
			let mut known = samples.iter().filter_map(|n| meets(at, own, n)).peekable();
			count_in(at).is_some() || known.peek().is_none() || known.any(|met| met)
		};
		// No sample meets 8<a<9: only a proof takes x=a away.
		if let MathNode::List(l) = &e.answer {
			let seen: Vec<bool> = l.iter().map(|at| possible(at, &[])).collect();
			let left = l
				.iter()
				.zip(seen)
				.filter(|(at, seen)| *seen || !self.is_outside(e, at, &[], s));
			return MathNode::List(left.map(|(at, _)| at.clone()).collect());
		}
		let mut alts = Vec::new();
		split_or(&e.answer, &mut alts);
		// x=−abs(a) with x≥0 is a solution for a=0.
		let zeros = vec![0.0; e.letters.len()];
		let one = alts.len() == 1;
		let possible =
			|at: &MathNode, own: &[&MathNode]| possible(at, own) || one && meets(at, own, &zeros) == Some(true);
		let place = |a: &MathNode| {
			let mut parts = Vec::new();
			split_and(a, &mut parts);
			let k = parts.iter().position(|p| equal_to((*p).clone(), &x).is_some())?;
			let at = equal_to(parts.remove(k).clone(), &x)?;
			Some((at, parts.into_iter().cloned().collect::<Vec<_>>()))
		};
		let places: Vec<_> = (alts.iter().map(place))
			.map(|place| place.filter(|(at, own)| !possible(at, &own.iter().collect::<Vec<_>>())))
			.collect();
		let mut places = places.into_iter();
		alts.retain(|_| {
			let unseen = places.next().flatten();
			unseen.is_none_or(|(at, own)| !self.is_outside(e, &at, &own, s))
		});
		(alts.into_iter())
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or(MathNode::Constant(Constant::False))
	}

	/// Whether the solution `at` with its own conditions meets the bounds of the entry for no number in its letters, as
	/// x=−√(a) with x>0: the bounds, solved for a letter, are false.
	fn is_outside(&mut self, e: &Entry, at: &MathNode, own: &[MathNode], s: &DisplaySettings) -> bool {
		let bounds: Vec<_> = e.conds.iter().map(unchained).collect();
		let mut conds = Vec::new();
		bounds.iter().for_each(|c| split_and(c, &mut conds));
		let within = |wide: bool| -> Vec<MathNode> {
			let bounds = (conds.iter()).filter_map(|c| if wide { wider(c, e.x) } else { Some((*c).clone()) });
			bounds
				.map(|c| substitute(&c, e.x, at))
				.chain(own.iter().cloned())
				.collect()
		};
		// A number: the samples are the proof.
		let given = within(false);
		let named = |c: &MathNode, k: &String| free_names(c).contains(k);
		if !e.letters.iter().any(|k| given.iter().any(|c| named(c, k))) {
			return true;
		}
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		let (told, cut) = (self.warnings.borrow().clone(), self.cut);
		let mut never = |given: &[MathNode]| {
			(e.letters.iter().enumerate()).all(|(k, letter)| {
				if !given.iter().any(|c| named(c, letter)) {
					return true;
				}
				let mut tried = 0;
				for numbers in NUMBERS {
					let numbers: Vec<f64> = (0..e.letters.len()).map(|k| numbers[k % 3] + (k / 3) as f64).collect();
					let (about, others): (Vec<_>, Vec<_>) = (given.iter())
						.map(|c| put(c, &e.letters, &numbers, Some(k)))
						.partition(|c| named(c, letter));
					let env = self.env();
					if (others.iter()).any(|c| truth(c, e.x, &env, s.angle).is_some_and(|holds| !holds(0.0))) {
						continue;
					}
					let Some(all) = (about.into_iter()).reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) else {
						return false;
					};
					let call = MathNode::call("solve", vec![all, MathNode::sym(letter)]);
					if !matches!(self.symbolic(&call, &auto), Ok(MathNode::Constant(Constant::False))) {
						return false;
					}
					tried += 1;
					if tried == ENOUGH || e.letters.len() == 1 {
						break;
					}
				}
				tried > 0
			})
		};
		// ln(a)>5000 is false among the numbers of a machine.
		let rational = systems::rational_in(at, &e.letters.iter().map(|k| MathNode::sym(k)).collect::<Vec<_>>());
		let outside = never(&given) && (rational || never(&within(true)));
		self.warnings.replace(told);
		self.cut = cut;
		outside
	}

	/// `n` as an equation in one unknown, with the answer `r`; `None` for another entry, and for `r` as typed.
	fn entry_of<'a>(&mut self, n: &'a MathNode, r: &MathNode, s: &DisplaySettings) -> Option<Entry<'a>> {
		let (body, given) = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => (lhs.as_ref(), Some(rhs.as_ref())),
			n => (n, None),
		};
		let MathNode::Call { name, args } = body else {
			return None;
		};
		let [what, MathNode::Symbol(v)] = args.as_slice() else {
			return None;
		};
		let command = name.to_lowercase();
		let zeros = match command.as_str() {
			"solve" | "csolve" => false,
			"zeros" | "czeros" => true,
			_ => return None,
		};
		let x = name_key(v);
		if *r == unsolved(n) {
			return None;
		}
		let what = self.with_definitions_but(what, calculus::DEPTH, &x);
		let what = self.with_calculus_done(&what, v, s).ok()?;
		let mut parts = Vec::new();
		if !zeros {
			split_and(&what, &mut parts);
		}
		// x≠a beside an equation is a condition.
		let asked = if parts.iter().any(|p| is_equation(p)) {
			BinaryOp::Eq
		} else {
			BinaryOp::Ne
		};
		let (mut equations, mut conds): (Vec<_>, Vec<_>) =
			(parts.into_iter()).partition(|p| matches!(p, MathNode::Binary { op, .. } if *op == asked));
		let as_equation = MathNode::binary(BinaryOp::Eq, what.clone(), MathNode::int(0));
		if zeros {
			equations.push(&as_equation);
		}
		let [MathNode::Binary { op, lhs, rhs }] = equations.as_slice() else {
			return None;
		};
		if let Some(given) = given {
			split_and(given, &mut conds);
		}
		let f = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
		let mut letters = free_names(&f);
		letters.extend(conds.iter().flat_map(|c| free_names(c)));
		letters.sort();
		letters.dedup();
		letters.retain(|k| *k != x);
		// A unit, an arbitrary number.
		let named = |k: &String| k.starts_with(|c: char| c.is_alphabetic()) && self.find(k).is_none();
		letters.iter().all(named).then(|| Entry {
			f,
			conds: conds.into_iter().cloned().collect(),
			letters,
			x: v,
			unequal: *op == BinaryOp::Ne,
			complex: command.starts_with('c'),
			sure: Vec::new(),
			answer: r.clone(),
		})
	}

	/// The answer without x=0 of x*√(x-1)=0, nor x=−3 of abs(x+3)*(x+3)/(x+3)=0, and its places that only look like
	/// one without a value.
	fn real_places(&mut self, e: &Entry, s: &DisplaySettings) -> (MathNode, Vec<MathNode>) {
		let mut sure = Vec::new();
		let answer = self.places_with_values(e, &mut sure, s);
		(answer, sure)
	}

	fn places_with_values(&mut self, e: &Entry, sure: &mut Vec<MathNode>, s: &DisplaySettings) -> MathNode {
		let x = MathNode::sym(e.x);
		let zero = MathNode::binary(BinaryOp::Eq, e.f.clone(), MathNode::int(0));
		let test = self.test_of(&zero, e.x, false, s);
		let mut real = |at: &MathNode| {
			self.number(at, s).is_none_or(|t| {
				let hole = (test.as_ref()).is_some_and(|test| test.is_hole(t, 1e-5 * (1.0 + t.abs())));
				let known = hole && self.divides_at(&e.f, e.x, at, s);
				if known {
					sure.push(at.clone());
				}
				let far = test.as_ref().is_some_and(|test| test.is_no_root(t));
				(!hole || known) && !far && !self.is_not_real(&e.f, e.x, (at, t), s)
			})
		};
		if let MathNode::List(l) = &e.answer {
			return MathNode::List(l.iter().filter(|at| real(at)).cloned().collect());
		}
		let mut alts = Vec::new();
		split_or(&e.answer, &mut alts);
		let all = alts.len();
		alts.retain(|a| {
			let mut parts = Vec::new();
			split_and(a, &mut parts);
			(parts.into_iter()).all(|p| equal_to(p.clone(), &x).is_none_or(|at| real(&at)))
		});
		if alts.len() == all {
			return e.answer.clone();
		}
		(alts.into_iter())
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or(MathNode::Constant(Constant::False))
	}

	/// Whether a part of `n` is not real at `x`=`at`, which is `t`. A part with a letter tells nothing.
	fn is_not_real(&mut self, n: &MathNode, x: &str, (at, t): (&MathNode, f64), s: &DisplaySettings) -> bool {
		// Which part of a piecewise counts is not looked at.
		let chooses = |c: &str| ["when", "piecewise"].contains(&c.to_lowercase().as_str());
		if !free_names(n).contains(&name_key(x))
			|| binder(n)
			|| matches!(n, MathNode::Call { name, .. } if chooses(name))
		{
			return false;
		}
		let mut parts = Vec::new();
		push_children(n, &mut parts);
		if parts.into_iter().any(|p| self.is_not_real(p, x, (at, t), s)) {
			return true;
		}
		if !matches!(n, MathNode::Call { .. } | MathNode::Binary { op: BinaryOp::Pow, .. }) {
			return false;
		}
		let near = 1e-5 * (1.0 + t.abs());
		let nothing = nspire_math::eval::compile(n, x, &self.env(), s.angle)
			.is_ok_and(|f| [t - near, t, t + near].into_iter().all(|t| f.eval(t).is_nan()));
		// √(−(x-√(2))^2) is real at √(2), which no decimal shows.
		nothing
			&& match self.expression(&substitute(n, x, at), s) {
				Ok(v) => self.number(&v, s).is_none(),
				Err(e) => e.code() == 800,
			}
	}

	/// `None` where the numbers tell nothing.
	fn loses_a_solution(&self, entry: &Entry, s: &DisplaySettings) -> Option<bool> {
		let (x, v) = (name_key(entry.x), entry.x);
		let enough = if entry.letters.is_empty() { 1 } else { ENOUGH };
		let mut tried = 0;
		for numbers in NUMBERS {
			let numbers: Vec<f64> = (0..entry.letters.len())
				.map(|k| numbers[k % 3] + (k / 3) as f64)
				.collect();
			let Some(lost) = self.loses_with(entry, &numbers, None, s)? else {
				continue;
			};
			if lost {
				return Some(true);
			}
			tried += 1;
			if tried == enough {
				break;
			}
		}
		// x^2+ℯ^(x)=a*x has solutions for some a alone: the a of a given x.
		let mut numbers: Vec<f64> = (0..entry.letters.len()).map(|k| 1.7 + 0.6 * k as f64).collect();
		let env = self.env();
		let bounds: Vec<_> = (entry.conds.iter())
			.filter(|c| free_names(c) == [x.clone()])
			.map(|c| truth(c, v, &env, s.angle))
			.collect::<Option<_>>()?;
		// Every other one is near 0: 3*x^2-a-(x+3)=abs(x) has a third solution between 0 and 1/3 for −10/3<a<−3.
		let places = (0..400).map(|k| {
			let part = (f64::from(k) * 0.618_034 + 0.53).fract() - 0.5;
			part * if k % 2 == 0 { 12.0 } else { 3.0 }
		});
		// Between the bounds 100<x<101 and beyond x>1000.
		let mut ends = Vec::new();
		for c in &entry.conds {
			visit(c, &mut |c| {
				if let MathNode::Binary { op, lhs, rhs } = c
					&& is_relation(*op)
				{
					ends.extend([lhs, rhs].into_iter().filter_map(|n| value_of(n, s)));
				}
			});
		}
		ends.sort_by(f64::total_cmp);
		let mut between: Vec<f64> = ends.windows(2).map(|e| f64::midpoint(e[0], e[1])).collect();
		between.extend(ends.first().map(|e| e - 1.0 - e.abs()));
		between.extend(ends.last().map(|e| e + 1.0 + e.abs()));
		let places = between.into_iter().chain(places);
		for x in places.filter(|x| bounds.iter().all(|b| b(*x))).take(6 * ENOUGH) {
			let wide = WIDE.max(2.0 * x.abs());
			let of_letters = substitute(&entry.f, v, &commands::float(x));
			for (k, letter) in entry.letters.iter().enumerate() {
				let of_one = put(&of_letters, &entry.letters, &numbers, Some(k));
				let Ok(curve) = nspire_math::eval::compile(&of_one, letter, &env, s.angle) else {
					return None;
				};
				let was = numbers[k];
				// Most entries are a straight line in their letter: no search for its root.
				let (low, step) = (curve.eval(0.0), curve.eval(1.0) - curve.eval(0.0));
				let on_line = |a: f64| (curve.eval(a) - low - step * a).abs() <= 1e-12 * (low.abs() + (step * a).abs());
				let straight = step != 0.0 && [-WIDE, -7.3, -1.0, 0.37, 2.0, 7.3, WIDE].into_iter().all(on_line);
				let roots = if straight {
					Vec::from_iter(Some(-low / step).filter(|a| a.abs() <= WIDE || x.abs() > 6.0))
				} else {
					root::all_roots(&|a| curve.eval(a), None, (-wide, wide)).map_or_else(Vec::new, |r| r.0)
				};
				for a in roots {
					numbers[k] = a;
					if self.loses_with(entry, &numbers, Some(x), s)? == Some(true) {
						return Some(true);
					}
				}
				numbers[k] = was;
			}
		}
		Some(false)
	}

	/// Whether the answer leaves out a solution, or the solution `at`, with these numbers for the letters, or has a
	/// place without a value. Inside:
	/// `None` where the conditions leave nothing.
	fn loses_with(&self, e: &Entry, numbers: &[f64], at: Option<f64>, s: &DisplaySettings) -> Option<Option<bool>> {
		let env = self.env();
		let put = |n: &MathNode| put(n, &e.letters, numbers, None);
		// 1.41421356237 is the √(2) of x≠√(2), and a search finds the 3 of (x-3)^2=0 to 8 digits.
		let near = |a: f64, b: f64| (a - b).abs() < 1e-6 * (1.0 + a.abs());
		let conds: Vec<_> = (e.conds.iter())
			.map(|c| match c {
				MathNode::Binary { op: BinaryOp::Ne, .. } => compared(&put(c), e.x, &env, s.angle, near),
				c => truth(&put(c), e.x, &env, s.angle),
			})
			.collect::<Option<_>>()?;
		let meets = |t: f64| conds.iter().all(|c| c(t));
		let some = at.map_or_else(|| (-400..=400).any(|k| meets(f64::from(k) * 0.1003)), meets);
		if !some {
			return Some(None);
		}
		let test = self.test_of(
			&MathNode::binary(BinaryOp::Eq, put(&e.f), MathNode::int(0)),
			e.x,
			false,
			s,
		)?;
		let solutions = match at {
			Some(t) => vec![t],
			None => {
				let all = root::all_roots(&|t| test.difference(t), None, (-WIDE, WIDE)).map_or_else(Vec::new, |r| r.0);
				// floor(x)-x/2 comes near 0 before 2 and does not reach it.
				let mut all: Vec<f64> = all.into_iter().map(search::neat).collect();
				// The zeros of a step function are at whole numbers and between them.
				all.extend(
					(-160..=160)
						.map(|k| f64::from(k) / 4.0)
						.filter(|t| test.difference(*t) == 0.0),
				);
				all
			}
		};
		let answer = put(&e.answer);
		if at.is_none() && self.is_no_identity(&put(&e.f), &answer, e, &meets, s) {
			return Some(Some(true));
		}
		// −1 is no zero of a*x*(x+1)/((x+1)*(x-3)).
		let hole = |at: &MathNode| {
			count_in(at).is_none()
				&& !e.sure.contains(at)
				&& (self.number(at, s)).is_some_and(|t| meets(t) && test.is_hole(t, 1e-5 * (1.0 + t.abs())))
		};
		// With the a of a solution x^2/(x+a) can lose its value at 0.
		let wrong = match &answer {
			_ if at.is_some() => false,
			MathNode::List(l) => l.iter().any(hole),
			r => {
				let mut alts = Vec::new();
				split_or(r, &mut alts);
				alts.into_iter()
					.any(|a| equal_to(a, &MathNode::sym(e.x)).is_some_and(|at| hole(&at)))
			}
		};
		if wrong {
			return Some(Some(true));
		}
		// Of an identity as x^2/(x+0)=x there is only rounding, as large far from t as near it.
		let grows = |t: f64, near: f64| {
			let beside = |d: f64| test.difference(t - d).abs().max(test.difference(t + d).abs());
			// mod(x,2) jumps at its zeros.
			beside(near) > 1e-3 || beside(100.0 * near) > 1e-12 + 5.0 * beside(near)
		};
		// A list of zeros has no place for a stretch, as TI's {−0.567143} for a*(ℯ^(x)+x)*(sign(x)-1).
		let steps = integrals::steps_in(&e.f, &name_key(e.x));
		let told = steps || !matches!(&e.answer, MathNode::List(l) if !l.is_empty());
		// ℯ^(x)+1-ℯ^(x) is 0 far out by rounding alone.
		let named = |c: &MathNode| {
			let names = ["when", "piecewise", "abs", "sign", "min", "max"];
			matches!(c, MathNode::Call { name, .. } if names.contains(&name.to_lowercase().as_str()))
		};
		let nowhere = |t: f64| !meets(t) || matches!(test.difference(t), d if d == 0.0 || d.is_nan());
		let stretches = at.is_none()
			&& (steps || calculus::holds(&e.f, &named) || (-160..=160).map(|k| f64::from(k) / 4.0).all(nowhere));
		Some(Some(solutions.into_iter().any(|t| {
			let near = 1e-5 * (1.0 + t.abs());
			let around = [t - near, t, t + near];
			// floor(x)=0 holds on a whole stretch.
			let flat = told && stretches && around.iter().all(|t| test.difference(*t) == 0.0);
			// mod(x,4)=0 at 4
			let exact = (4.0 * t).fract() == 0.0 && test.difference(t) == 0.0;
			// Not at the end of a bound, nor beside a place without a value.
			(around.into_iter().all(meets) || exact && meets(t))
				&& (flat || test.holds(t, near) == Some(true) && grows(t, near))
				// (x^2-4)/(x-2)=4 comes near its place without a value.
				&& !test.is_hole(t, 0.05)
				&& !test.is_open_end(t)
				&& !self.gives(&answer, e.x, t, e.unequal, s)
		})))
	}

	/// Whether `answer` calls an equation true that has places where it is not, √(a^2*x^2)=a*x, or leaves out places
	/// where one holds that does so wherever it has a value, √(a*x)=√(a)*√(x).
	fn is_no_identity(
		&self,
		f: &MathNode,
		answer: &MathNode,
		e: &Entry,
		meets: &dyn Fn(f64) -> bool,
		s: &DisplaySettings,
	) -> bool {
		let MathNode::Binary { lhs, rhs, .. } = f else {
			return false;
		};
		let sides = MathNode::binary(BinaryOp::Eq, lhs.as_ref().clone(), rhs.as_ref().clone());
		let Some(sides) = self.test_of(&sides, e.x, false, s).filter(|_| !e.unequal) else {
			return false;
		};
		let places = (-160..=160).map(|k| f64::from(k) / 4.0).filter(|t| meets(*t));
		let known: Vec<_> = places.filter_map(|t| Some((t, sides.equal(t)?))).collect();
		if *answer == MathNode::Constant(Constant::True) {
			return known.iter().any(|(_, equal)| !equal);
		}
		known.len() > 8
			&& known.iter().all(|(_, equal)| *equal)
			&& !matches!(answer, MathNode::List(_))
			&& known.iter().any(|(t, _)| !self.gives(answer, e.x, *t, false, s))
	}

	/// Whether the answer `r` has the solution `t`, of ≠ the place `t` that it leaves out. What cannot be read has it.
	pub(super) fn gives(&self, r: &MathNode, v: &str, t: f64, unequal: bool, s: &DisplaySettings) -> bool {
		let env = self.env();
		let is_x = |n: &MathNode| matches!(n, MathNode::Symbol(u) if name_key(u) == name_key(v));
		let near = |at: &MathNode| {
			let count = count_in(at);
			// Of more roots, as those of a cubic, the imaginary parts can cancel.
			let mut roots = 0;
			visit(at, &mut |c| {
				roots += usize::from(matches!(
					c,
					MathNode::Call { .. } | MathNode::Binary { op: BinaryOp::Pow, .. }
				));
			});
			let variable = count.as_deref().unwrap_or("\u{1}");
			let Ok(at) = nspire_math::eval::compile(at, variable, &env, s.angle) else {
				return true;
			};
			let hits = |k: i32| {
				let at = at.eval(f64::from(k));
				at.is_nan() && roots > 1 || (at - t).abs() < 1e-6 * (1.0 + t.abs())
			};
			if count.is_some() {
				(-100..=100).any(hits)
			} else {
				hits(0)
			}
		};
		let mut parts = Vec::new();
		match r {
			MathNode::Constant(c @ (Constant::True | Constant::False)) => return (*c == Constant::False) == unequal,
			MathNode::List(l) => return l.iter().any(near),
			r if unequal => split_and(r, &mut parts),
			r => {
				let mut alts = Vec::new();
				split_or(r, &mut alts);
				return alts.iter().any(|a| {
					let mut own = Vec::new();
					split_and(a, &mut own);
					let all_of = |p: &&MathNode| match p {
						MathNode::Binary {
							op: BinaryOp::Eq,
							lhs,
							rhs,
						} if is_x(lhs) => near(rhs),
						p if is_comparison(p) && !is_equation(p) && !periodic::counted(p)
							|| free_names(p).is_empty() =>
						{
							truth(p, v, &env, s.angle).is_none_or(|holds| holds(t))
						}
						_ => true,
					};
					own.iter().all(all_of)
				});
			}
		}
		parts.iter().any(|p| match p {
			MathNode::Binary {
				op: BinaryOp::Ne,
				lhs,
				rhs,
			} if is_x(lhs) => near(rhs),
			_ => true,
		})
	}
}
