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
	/// `f`, the other equation, y and x of a system with y=f(x) in it.
	#[allow(clippy::type_complexity)]
	pub(super) fn curve_in<'a>(
		&mut self,
		equations: &'a [MathNode],
		unknowns: &'a [MathNode],
		s: &DisplaySettings,
	) -> Result<Option<(MathNode, &'a MathNode, &'a MathNode, &'a MathNode)>, CasError> {
		let ([a, b], [u, v]) = (equations, unknowns) else {
			return Ok(None);
		};
		let of = |n: &MathNode, x: &MathNode| holds(n, &|c| c == x);
		let mut found = None;
		for (one, other, y, x) in [(a, b, v, u), (b, a, v, u), (a, b, u, v), (b, a, u, v)] {
			let MathNode::Binary { lhs, rhs, .. } = one else {
				continue;
			};
			for (alone, f) in [(lhs, rhs), (rhs, lhs)] {
				if **alone == *y && !of(f, y) && of(f, x) && found.is_none() {
					found = Some((f.as_ref().clone(), other, y, x));
				}
			}
		}
		// zeros({y-sin(x),…},…)
		if found.is_none() {
			for (one, other, y, x) in [(a, b, v, u), (b, a, v, u), (a, b, u, v), (b, a, u, v)] {
				let MathNode::Binary { lhs, rhs, .. } = one else {
					continue;
				};
				let side = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
				if !of(&side, y) || !of(&side, x) || found.is_some() {
					continue;
				}
				if let Some(f) = self.given_by(&side, y, s)? {
					found = Some((f, other, y, x));
				}
			}
		}
		Ok(found)
	}

	/// The rows of y=sin(2*x) and y=cos(x): the solutions of sin(2*x)=cos(x), each with its y. Of the system itself the
	/// engine leaves out 5*π/6. `None` where no unknown stands alone. `conds` can bound the x.
	pub(super) fn waves_that_meet(
		&mut self,
		equations: &[MathNode],
		unknowns: &[MathNode],
		conds: &[&MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<Vec<MathNode>>>, CasError> {
		let Some((f, other, y, x)) = self.curve_in(equations, unknowns, s)? else {
			return Ok(None);
		};
		let (MathNode::Symbol(y), MathNode::Symbol(v)) = (y, x) else {
			return Ok(None);
		};
		if free_names(&f).len() > 1 || free_names(other).iter().any(|k| *k != name_key(y) && *k != name_key(v)) {
			return Ok(None);
		}
		let equation = substitute(other, y, &f);
		let entry = MathNode::call("solve", vec![equation, x.clone()]);
		let told = self.warnings.borrow().clone();
		// The engine looks for the decimals of sin(1ᴇ10*x)=x in 100 s, and finds a form for fractions.
		let decimal = contains_float(&entry);
		let answer = |me: &mut Self, n: &MathNode| {
			if decimal {
				me.symbolic(n, s)
			} else {
				me.engine_answer(n, s)
			}
		};
		let r = answer(self, &entry);
		let mut r = r.map(|r| self.unless_solutions_lost(&entry, r, s));
		// Decimals end somewhere, but for those between bounds. For sin(2*x)-cos(x)=−1 the engine has a form there only.
		let own = |c: &&&MathNode| free_names(c) == [name_key(v)];
		let open = match &r {
			Ok(r) => !periodic::counted(r),
			Err(e) => e.code() != 180,
		};
		if open
			&& let Some(all) =
				(conds.iter().filter(own).map(|c| (**c).clone())).reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
		{
			self.warnings.replace(told);
			let between = MathNode::binary(BinaryOp::With, entry, all);
			r = answer(self, &between);
			r = r.map(|r| self.unless_solutions_lost(&between, r, s));
		}
		let r = r?;
		let count = periodic::count_in(&r).unwrap_or_default();
		let mut alts = Vec::new();
		split_or(&r, &mut alts);
		alts.retain(|a| *a != MathNode::Constant(Constant::False));
		let env = self.env();
		let Ok(height) = nspire_math::eval::compile(&f, v, &env, s.angle) else {
			return Ok(None);
		};
		// Rounding of x changes sin(10^10*x) in the fourth digit, and the x of y=x in the last one.
		let second = match other {
			MathNode::Binary { lhs, rhs, .. } if **lhs == MathNode::sym(y) => Some(rhs.as_ref()),
			MathNode::Binary { lhs, rhs, .. } if **rhs == MathNode::sym(y) => Some(lhs.as_ref()),
			_ => None,
		};
		let second = second
			.filter(|g| !free_names(g).contains(&name_key(y)))
			.and_then(|g| Some((g, nspire_math::eval::compile(g, v, &env, s.angle).ok()?)));
		let steadier = |t: f64| {
			let change =
				|f: &nspire_math::eval::CompiledFunction| (f.eval(t * (1.0 + 1e-13)) - f.eval(t * (1.0 - 1e-13))).abs();
			match &second {
				Some((g, line)) if change(line) < 1e-2 * change(&height) => *g,
				_ => &f,
			}
		};
		let near = |a: f64, b: f64| (a - b).abs() < 1e-9 * (1.0 + a.abs());
		// 2*10^(−16) and 8*10^(−16) are two places.
		let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs());
		// Each x with its y, where it is, and after how much it comes again.
		let mut rows: Vec<(MathNode, MathNode, f64, f64)> = Vec::new();
		for a in alts {
			let open = is_equation(&a);
			let Some(at) = equal_to(a, x) else {
				// In degrees the engine has 0 and 360 for 1-cos(x)=tan(x), and says nothing of the root 237.06.
				let partial = open && s.calculation == CalculationMode::Exact && s.angle != AngleMode::Radian;
				return if partial {
					Err(CasError::Unsupported("engine result rootof".into()))
				} else {
					Ok(None)
				};
			};
			let own = periodic::count_in(&at);
			let nth = |k: i32| match &own {
				Some(c) if k < 0 => substitute(&at, c, &MathNode::negate(MathNode::int(u64::from(k.unsigned_abs())))),
				Some(c) => substitute(&at, c, &MathNode::int(u64::from(k.unsigned_abs()))),
				None => at.clone(),
			};
			let Some(places) = (-24..=24).map(|k| self.number(&nth(k), s)).collect::<Option<Vec<_>>>() else {
				return Ok(None);
			};
			let place = |k: i32| places[(k + 24) as usize];
			let step = place(1) - place(0);
			let heights: Vec<f64> = places.iter().map(|t| height.eval(*t)).collect();
			let again = |n: &usize| (0..heights.len() - n).all(|k| near(heights[k], heights[k + n]));
			let even = (-23..=24).all(|k| near(place(k) - place(k - 1), step));
			let Some(n) = (1..=12).find(again).filter(|_| even) else {
				return Ok(None);
			};
			let n = n as i32;
			let turn = step.abs() * f64::from(n);
			for r in 0..if own.is_some() { n } else { 1 } {
				let Some(k) = (-2..=2).map(|k| r + k * n).filter(|k| k.abs() <= 24).min_by(|a, b| {
					(place(*a).abs() - 1e-9 * place(*a)).total_cmp(&(place(*b).abs() - 1e-9 * place(*b)))
				}) else {
					return Ok(None);
				};
				let known = |o: &(MathNode, MathNode, f64, f64)| {
					let apart = (o.2 - place(k)) / turn;
					same(o.3, turn) && (turn == 0.0 && same(o.2, place(k)) || near(apart, apart.round()))
				};
				if rows.iter().any(known) {
					continue;
				}
				let mut one = self.engine_answer(&nth(k), s)?;
				let from = if contains_float(&one) { steadier(place(k)) } else { &f };
				let y = self.engine_answer(&substitute(from, v, &one), s)?;
				if own.is_some() {
					let ends = if step > 0.0 { (nth(n), nth(0)) } else { (nth(0), nth(n)) };
					let period = self.engine_answer(&MathNode::binary(BinaryOp::Sub, ends.0, ends.1), s)?;
					let turns = MathNode::binary(BinaryOp::Mul, period, MathNode::sym(&count));
					one = self.engine_answer(&MathNode::binary(BinaryOp::Add, turns, one), s)?;
				}
				rows.push((one, y, place(k), turn));
			}
		}
		rows.sort_by(|a, b| a.2.total_cmp(&b.2));
		let first = unknowns.first() == Some(x);
		let rows = rows
			.into_iter()
			.map(|(at, y, ..)| if first { vec![at, y] } else { vec![y, at] });
		Ok(Some(rows.collect()))
	}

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
		let whole = MathNode::call(name, vec![what.clone(), MathNode::List(unknowns.to_vec())]);
		if let Some(r) = self.with_factors(&whole, false, s) {
			return Ok(Some(r));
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
		let numbered = self.constants;
		let rows = self.waves_that_meet(&equations, unknowns, &[], s)?;
		if rows.is_none() {
			self.constants = numbered;
		}
		if let Some(rows) = rows {
			return Ok(Some(if zeros && rows.is_empty() {
				MathNode::List(Vec::new())
			} else if zeros {
				MathNode::Matrix(rows)
			} else {
				alternatives(rows, unknowns)
			}));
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
		// sin(x)=sin(y) and x+y=0: the solutions of one period are not all.
		let turns = |v: &&String| {
			holds(&turned, &|c| {
				matches!(c, MathNode::Call { name, args } if matches!(angle_use(name), Some(AngleUse::Argument))
					&& args.iter().any(|a| free_names(a).contains(&name_key(v))))
			})
		};
		if names.iter().zip(&periods).any(|(v, p)| p.is_none() && turns(v))
			&& let Some(r) = self.with_factors(&whole, true, s)
		{
			return Ok(Some(r));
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
			// An arbitrary number has no period: x=0 and y=c.
			let any = |at: &MathNode| {
				matches!(at, MathNode::Symbol(v) if v.starts_with(nspire_math::chars::ARB_REAL))
					&& row.at.iter().filter(|o| holds(o, &|c| c == at)).count() == 1
			};
			let any: Vec<bool> = row.at.iter().map(any).collect();
			for ((((u, at), any), share), period) in unknowns.iter().zip(row.at).zip(any).zip(row.share).zip(&periods) {
				let mut at = at;
				if let (Some(((period, _), count)), false) = (period, any) {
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
		let rows = match self.one_by_one(command, &equations, unknowns, s)? {
			None if command == "solve" => match self.by_elimination(&equations, unknowns, s)? {
				None => self.by_substitution(&equations, unknowns, s)?,
				rows => rows,
			},
			rows => rows,
		};
		Ok(rows.map(|rows| match zeros {
			true if rows.is_empty() => MathNode::List(Vec::new()),
			true => MathNode::Matrix(rows),
			false => alternatives(rows, unknowns),
		}))
	}

	/// The answer `r` to a system of polynomials with the real points of its complex solutions: the engine drops
	/// x=−c*𝑖 and y=c of x^2+y^2=0 whole, and c=0 is real. `n` as typed where those points stay open.
	pub(super) fn with_real_points(
		&mut self,
		n: &MathNode,
		r: MathNode,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let MathNode::Call { name, args } = n else { return Ok(r) };
		let zeros = name.eq_ignore_ascii_case("zeros");
		let [what, MathNode::List(unknowns)] = args.as_slice() else {
			return Ok(r);
		};
		if unknowns.len() < 2 || !zeros && !name.eq_ignore_ascii_case("solve") {
			return Ok(r);
		}
		let Some(equations) = equations_of(zeros, what).filter(|e| e.iter().all(is_equation)) else {
			return Ok(r);
		};
		let sides: Vec<MathNode> = equations.iter().map(|e| self.recall(&side_of(e))).collect();
		let curved = |c: &MathNode| {
			matches!(c, MathNode::Binary { op: BinaryOp::Pow | BinaryOp::Mul, lhs, rhs }
				if !free_names(lhs).is_empty() && **rhs != MathNode::int(1))
		};
		if !sides.iter().all(|d| rational_in(d, unknowns)) || !sides.iter().any(|d| holds(d, &curved)) {
			return Ok(r);
		}
		let nothing = r == MathNode::Constant(Constant::False) || r == MathNode::List(Vec::new());
		// The basis has a polynomial without a real root. The complex solutions of x*y=6 and x^3+y^3=9 take seconds.
		if nothing
			&& sides.len() > 1
			&& matches!(self.by_elimination(&equations, unknowns, s), Ok(Some(rows)) if rows.is_empty())
		{
			return Ok(r);
		}
		let numbered = self.constants;
		// The answer is there: a search for more must not end it.
		let limit = self.set_timeout(self.timeout.min(std::time::Duration::from_secs(5)));
		let points = match sides.as_slice() {
			[side] => self.singular_points(side, unknowns, s),
			_ => self.real_points(&equations, unknowns, s),
		};
		self.set_timeout(limit);
		self.constants = numbered;
		let Some(mut points) = points? else {
			return Ok(if nothing && self.assumed.is_empty() {
				n.clone()
			} else {
				r
			});
		};
		points.retain(|p| !self.has_solution(&r, unknowns, p, s));
		let mut seen = Vec::new();
		points.retain(|p| {
			!seen.contains(p) && {
				seen.push(p.clone());
				true
			}
		});
		Ok(with_rows(r, points, zeros, unknowns))
	}

	/// The answer `r` to a system of polynomials with the solutions of each factor that two of them have: Giac 1.9
	/// drops x*y=1 from x^2*y=x and x*y^2=y.
	pub(super) fn with_shared_factors(&mut self, n: &MathNode, r: MathNode, s: &DisplaySettings) -> MathNode {
		let MathNode::Call { name, args } = n else { return r };
		let (command, zeros) = match name.to_lowercase().as_str() {
			"solve" => ("solve", false),
			"zeros" => ("solve", true),
			"csolve" => ("cSolve", false),
			"czeros" => ("cSolve", true),
			_ => return r,
		};
		let [what, MathNode::List(unknowns)] = args.as_slice() else {
			return r;
		};
		let Some(equations) = equations_of(zeros, what).filter(|e| e.iter().all(is_equation)) else {
			return r;
		};
		let sides: Vec<MathNode> = equations.iter().map(|e| self.recall(&side_of(e))).collect();
		if unknowns.len() < 2 || !(2..=6).contains(&sides.len()) || !sides.iter().all(|d| rational_in(d, unknowns)) {
			return r;
		}
		// Not one that stays as typed.
		if rows_of(&r, unknowns).is_none() {
			return r;
		}
		// The answer is there: a search for more must not end it.
		let limit = self.set_timeout(self.timeout.min(std::time::Duration::from_secs(5)));
		let mut r = r;
		for i in 0..sides.len() {
			for j in i + 1..sides.len() {
				let factor = MathNode::call("polyGcd", vec![sides[i].clone(), sides[j].clone()]);
				let Some(factor) = (self.symbolic(&factor, s).ok()).filter(|f| !free_names(f).is_empty()) else {
					continue;
				};
				let others = (0..sides.len()).filter(|k| ![i, j].contains(k)).map(|k| &sides[k]);
				let system = (others.fold(vec![factor], |mut all, d| {
					all.push(d.clone());
					all
				}))
				.into_iter()
				.map(|d| MathNode::binary(BinaryOp::Eq, d, MathNode::int(0)))
				.collect();
				let entry = vec![MathNode::List(system), MathNode::List(unknowns.clone())];
				let numbered = self.constants;
				let found = self.symbolic(&MathNode::call(command, entry), s);
				let mut rows = (found.ok())
					.and_then(|found| rows_of(&found, unknowns))
					.unwrap_or_default();
				rows.retain(|p| !self.has_solution(&r, unknowns, p, s));
				if rows.is_empty() {
					self.constants = numbered;
				}
				r = with_rows(r, rows, zeros, unknowns);
			}
		}
		self.set_timeout(limit);
		r
	}

	/// The points where a polynomial and all its slopes are 0. A real point beside complex ones alone is one of them.
	fn singular_points(
		&mut self,
		side: &MathNode,
		unknowns: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<Vec<MathNode>>>, CasError> {
		let mut all = vec![side.clone()];
		for u in unknowns {
			all.push(self.symbolic(
				&MathNode::call(nspire_math::DERIVATIVE, vec![side.clone(), u.clone()]),
				s,
			)?);
		}
		let zero = |d: MathNode| MathNode::binary(BinaryOp::Eq, d, MathNode::int(0));
		let entry = vec![
			MathNode::List(all.into_iter().map(zero).collect()),
			MathNode::List(unknowns.to_vec()),
		];
		let found = self.symbolic(&MathNode::call("solve", entry), s);
		Ok(found.ok().and_then(|found| rows_of(&found, unknowns)))
	}

	/// The points of the complex solutions of polynomials where all unknowns are real.
	fn real_points(
		&mut self,
		equations: &[MathNode],
		unknowns: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<Vec<MathNode>>>, CasError> {
		let entry = vec![MathNode::List(equations.to_vec()), MathNode::List(unknowns.to_vec())];
		let Some(rows) = (self.engine_answer(&MathNode::call("cSolve", entry), s).ok())
			.and_then(|complex| rows_of(&complex, unknowns))
		else {
			return Ok(None);
		};
		let imaginary = crate::giac::back::has_imaginary;
		let mut points: Vec<Vec<MathNode>> = Vec::new();
		for values in rows {
			let mut free: Vec<String> = values.iter().flat_map(free_names).collect();
			free.sort();
			free.dedup();
			if !values.iter().any(imaginary) {
				// The real solutions have it, or it is a root of a negative number.
				if !free.is_empty() {
					points.push(values);
				}
				continue;
			}
			if free.is_empty() {
				continue;
			}
			// The mark stands in front: an answer keeps it there.
			let letters: Vec<MathNode> = (1..=free.len())
				.map(|k| MathNode::Symbol(format!("{HELD}r{k}")))
				.collect();
			let put =
				|n: &MathNode, to: &[MathNode]| free.iter().zip(to).fold(n.clone(), |n, (v, to)| substitute(&n, v, to));
			let mut real = Vec::new();
			for v in values.iter().filter(|v| imaginary(v)) {
				let part = self.expression(&MathNode::call("imag", vec![put(v, &letters)]), s)?;
				real.push(MathNode::binary(BinaryOp::Eq, part, MathNode::int(0)));
			}
			let entry = vec![MathNode::List(real), MathNode::List(letters.clone())];
			let found = self.symbolic(&MathNode::call("solve", entry), s);
			let Some(places) = found.ok().and_then(|found| rows_of(&found, &letters)) else {
				return Ok(None);
			};
			for at in places {
				let point = values.iter().map(|v| self.expression(&put(v, &at), s));
				points.push(point.collect::<Result<_, _>>()?);
			}
		}
		Ok(Some(points))
	}

	/// Whether the answer `r` of a system has the point, also as a value of its free constants.
	pub(super) fn has_solution(
		&self,
		r: &MathNode,
		unknowns: &[MathNode],
		point: &[MathNode],
		s: &DisplaySettings,
	) -> bool {
		// A line of points is there when one place on it is.
		let place = |n: &MathNode| {
			let mut names = free_names(n);
			names.sort();
			names
				.iter()
				.fold(n.clone(), |n, v| substitute(&n, v, &commands::float(0.531_807)))
		};
		let point: Vec<Option<f64>> = point.iter().map(|at| solve::value_of(&place(at), s)).collect();
		// The root of a negative number.
		if point.contains(&None) {
			return true;
		}
		rows_of(r, unknowns).unwrap_or_default().into_iter().any(|row| {
			let free = |(v, at): (&MathNode, &Option<f64>)| match v {
				MathNode::Symbol(c) => at.map(|at| (c.clone(), commands::float(at))),
				_ => None,
			};
			let free: Vec<_> = row.iter().zip(&point).filter_map(free).collect();
			row.iter().zip(&point).all(|(v, at)| {
				let v = free.iter().fold(v.clone(), |v, (c, at)| substitute(&v, c, at));
				(solve::value_of(&v, s).zip(*at)).is_some_and(|(a, b)| is_one(a, b))
			})
		})
	}

	/// The real solutions of a system of polynomials or fractions of them with numbers only, where each equation has
	/// more unknowns than one: x*y=3 and x+y^2=1. A lexicographic Gröbner basis has the same solutions, and one of its
	/// polynomials has one unknown. `None` for other systems.
	fn by_elimination(
		&mut self,
		equations: &[MathNode],
		unknowns: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<Vec<MathNode>>>, CasError> {
		let sides: Option<Vec<MathNode>> = equations
			.iter()
			.map(|e| match e {
				MathNode::Binary { lhs, rhs, .. } => {
					let d = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
					solve::fractions(&self.recall(&d))
						.filter(|d| rational_in(d, unknowns))
						.map(|d| in_size(d, unknowns, s))
				}
				_ => None,
			})
			.collect();
		let Some(sides) = sides else { return Ok(None) };
		let mut t = Translator::new(s);
		let codes = |t: &mut Translator, l: &[MathNode]| -> Result<String, CasError> {
			Ok(l.iter().map(|n| t.expr(n)).collect::<Result<Vec<_>, _>>()?.join(","))
		};
		let (sides_code, names) = (codes(&mut t, &sides)?, codes(&mut t, unknowns)?);
		let basis = match self.giac(
			&format!("gbasis(map([{sides_code}],k__->numer(normal(k__))),[{names}],plex)"),
			s,
		) {
			Err(e) if e.code() == 180 => return Err(e),
			Ok(Tree::Vec(_, items)) => items.iter().map(|t| self.read_tree(t, s)).collect::<Option<Vec<_>>>(),
			_ => None,
		};
		let Some(basis) = basis else { return Ok(None) };
		let (mut open, mut rows) = (vec![vec![None; unknowns.len()]], Vec::new());
		while let Some(row) = open.pop() {
			let put = |n: &MathNode, row: &[Option<MathNode>]| {
				(unknowns.iter().zip(row)).fold(n.clone(), |n, (u, at)| match (u, at) {
					(MathNode::Symbol(v), Some(at)) => substitute(&n, v, at),
					_ => n,
				})
			};
			let Some(_) = row.iter().position(Option::is_none) else {
				// The candidates of one polynomial need not solve the others.
				let near = |side: &MathNode| {
					let at = put(side, &row);
					solve::value_of(&at, s).is_some_and(|v| v.abs() <= 1e-8 * (1.0 + size_of_terms(&at, s)))
				};
				if sides.iter().all(near) {
					rows.push(row.into_iter().flatten().collect::<Vec<_>>());
				}
				continue;
			};
			let there: Vec<MathNode> = basis.iter().map(|p| put(p, &row)).collect();
			let of = |p: &MathNode, u: &MathNode| holds(p, &|c| c == u);
			let alone = |p: &&MathNode, k: usize| (0..unknowns.len()).all(|j| of(p, &unknowns[j]) == (j == k));
			let Some(k) = (0..unknowns.len()).find(|k| there.iter().any(|p| alone(&p, *k))) else {
				return Ok(None);
			};
			let (mut values, mut free): (Vec<(f64, MathNode)>, _) = (Vec::new(), true);
			for p in there.iter().filter(|p| alone(p, k)) {
				let equation = MathNode::binary(BinaryOp::Eq, p.clone(), MathNode::int(0));
				let r = self.symbolic(&MathNode::call("solve", vec![equation, unknowns[k].clone()]), s)?;
				// 0*x=0
				if r == MathNode::Constant(Constant::True) {
					continue;
				}
				free = false;
				let mut alts = Vec::new();
				split_or(&r, &mut alts);
				for a in alts.into_iter().filter(|a| *a != MathNode::Constant(Constant::False)) {
					let at = equal_to(a, &unknowns[k]).and_then(|at| Some((solve::value_of(&at, s)?, at)));
					let Some((v, at)) = at else { return Ok(None) };
					if !values.iter().any(|(old, _)| is_one(*old, v)) {
						values.push((v, at));
					}
				}
			}
			if free {
				return Ok(None);
			}
			for (_, at) in values {
				let mut row = row.clone();
				row[k] = Some(at);
				open.push(row);
			}
		}
		let places = |row: &Vec<MathNode>| -> Vec<f64> {
			row.iter()
				.map(|at| solve::value_of(at, s).unwrap_or(f64::NAN))
				.collect()
		};
		// A row with a letter has no place among the others, and the standard sort can panic without an order.
		let mut keyed: Vec<_> = rows.into_iter().map(|row| (places(&row), row)).collect();
		for i in 1..keyed.len() {
			let less = |k: &usize| keyed[i].0.partial_cmp(&keyed[*k].0) == Some(std::cmp::Ordering::Less);
			let to = (0..i).rev().take_while(less).last();
			keyed[to.unwrap_or(i)..=i].rotate_right(1);
		}
		Ok(Some(keyed.into_iter().map(|(_, row)| row).collect()))
	}

	/// The `u` for which `side`, linear in it, is 0.
	pub(super) fn given_by(
		&mut self,
		side: &MathNode,
		u: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let slope = MathNode::call(nspire_math::DERIVATIVE, vec![side.clone(), u.clone()]);
		let slope = self.symbolic(&slope, s)?;
		if solve::value_of(&slope, s).is_none_or(|v| v == 0.0) {
			return Ok(None);
		}
		// Not the side at u=0: with u>6 that is another branch of abs(u-5).
		let rest = MathNode::binary(BinaryOp::Mul, slope.clone(), u.clone());
		let rest = MathNode::binary(BinaryOp::Sub, rest, side.clone());
		let there = self.symbolic(&MathNode::binary(BinaryOp::Div, rest, slope), s)?;
		Ok(Some(there).filter(|t| !holds(t, &|c| c == u)))
	}

	/// The solutions of a system with an equation that gives an unknown for all values of the others, as y=ln(x) does
	/// in x*y=1 and ln(x)=y. `None` for other systems.
	fn by_substitution(
		&mut self,
		equations: &[MathNode],
		unknowns: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<Vec<Vec<MathNode>>>, CasError> {
		for (i, e) in equations.iter().enumerate() {
			let MathNode::Binary { lhs, rhs, .. } = e else {
				return Ok(None);
			};
			let side = MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone());
			for (k, u) in unknowns.iter().enumerate() {
				let MathNode::Symbol(v) = u else { return Ok(None) };
				if !holds(&side, &|c| c == u) {
					continue;
				}
				let Some(there) = self.given_by(&side, u, s)? else {
					continue;
				};
				let next: Vec<MathNode> = (equations.iter().enumerate().filter(|(j, _)| *j != i))
					.map(|(_, e)| substitute(e, v, &there))
					.collect();
				let others = [&unknowns[..k], &unknowns[k + 1..]].concat();
				let rows = match self.one_by_one("solve", &next, &others, s)? {
					None if others.len() > 1 => self.by_substitution(&next, &others, s)?,
					rows => rows,
				};
				let Some(mut rows) = rows else { return Ok(None) };
				for row in &mut rows {
					let at = (others.iter().zip(row.iter())).fold(there.clone(), |n, (o, at)| match o {
						MathNode::Symbol(o) => substitute(&n, o, at),
						_ => n,
					});
					row.insert(k, self.symbolic(&at, s)?);
				}
				return Ok(Some(rows));
			}
		}
		Ok(None)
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

/// Whether `n` has only the unknowns, whole numbers and arithmetic.
pub(super) fn rational_in(n: &MathNode, unknowns: &[MathNode]) -> bool {
	use BinaryOp::{Add, Div, Mul, Pow, Sub};
	match n {
		MathNode::Number(nspire_math::Number::Integer(_)) => true,
		MathNode::Symbol(_) => unknowns.contains(n),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => rational_in(arg, unknowns),
		MathNode::Binary { op: Pow, lhs, rhs } => {
			rational_in(lhs, unknowns) && matches!(rhs.as_ref(), MathNode::Number(nspire_math::Number::Integer(_)))
		}
		MathNode::Binary {
			op: Add | Sub | Mul | Div,
			lhs,
			rhs,
		} => rational_in(lhs, unknowns) && rational_in(rhs, unknowns),
		_ => false,
	}
}

/// `a-b` of the equation a=b.
fn side_of(e: &MathNode) -> MathNode {
	match e {
		MathNode::Binary { lhs, rhs, .. } => {
			MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone())
		}
		e => e.clone(),
	}
}

/// The answer `r` of a system with more solutions.
fn with_rows(r: MathNode, more: Vec<Vec<MathNode>>, zeros: bool, unknowns: &[MathNode]) -> MathNode {
	if more.is_empty() {
		return r;
	}
	match r {
		MathNode::Matrix(mut rows) => {
			rows.extend(more);
			MathNode::Matrix(rows)
		}
		_ if zeros => MathNode::Matrix(more),
		MathNode::Constant(Constant::False) => alternatives(more, unknowns),
		r => (more.into_iter()).fold(r, |r, p| {
			MathNode::binary(BinaryOp::Or, r, alternatives(vec![p], unknowns))
		}),
	}
}

/// Whether two values of a root are the same but for rounding; 10^9 and 10^9+1 are two.
fn is_one(a: f64, b: f64) -> bool {
	(a - b).abs() <= 1e-9 + 1e-13 * b.abs()
}

/// The largest term of a sum of numbers.
pub(super) fn size_of_terms(n: &MathNode, s: &DisplaySettings) -> f64 {
	match n {
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Sub,
			lhs,
			rhs,
		} => size_of_terms(lhs, s).max(size_of_terms(rhs, s)),
		n => solve::value_of(n, s).map_or(0.0, f64::abs),
	}
}

/// The side `d` of `d=0` times a power of ten when its terms are very small: 1.6ᴇ−19*x-3.2ᴇ−19 looks like 0 anywhere.
pub(super) fn in_size(d: MathNode, unknowns: &[MathNode], s: &DisplaySettings) -> MathNode {
	let there = (unknowns.iter().zip(1u32..)).fold(d.clone(), |d, (u, k)| match u {
		MathNode::Symbol(v) => substitute(&d, v, &commands::float(0.7 + 1.1 * f64::from(k))),
		_ => d,
	});
	let size = size_of_terms(&there, s);
	if size == 0.0 || size > 1e-6 {
		return d;
	}
	let ten = num_bigint::BigUint::from(10u32).pow(-size.log10() as u32);
	MathNode::binary(BinaryOp::Mul, MathNode::Number(nspire_math::Number::Integer(ten)), d)
}

/// The equations of a system: a list of them, of its sides equal to 0 (`zeros`), or joined with `and`.
pub(super) fn equations_of(zeros: bool, what: &MathNode) -> Option<Vec<MathNode>> {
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

/// The rows of the answer to a system; `None` when it is something else.
pub(super) fn rows_of(r: &MathNode, unknowns: &[MathNode]) -> Option<Vec<Vec<MathNode>>> {
	match r {
		MathNode::Constant(Constant::False) => Some(Vec::new()),
		MathNode::List(l) if l.is_empty() => Some(Vec::new()),
		MathNode::Matrix(rows) => Some(rows.clone()),
		r => {
			let mut alts = Vec::new();
			split_or(r, &mut alts);
			alts.iter().map(|a| row_of(a, unknowns)).collect()
		}
	}
}

/// The answer without x=undef and y=1/2, which the engine gives for y=1/2 and y=0.
pub(super) fn without_undef(r: MathNode) -> MathNode {
	let undef = |n: &MathNode| holds(n, &|c| *c == MathNode::Constant(Constant::Undef));
	match r {
		MathNode::Matrix(mut rows) if rows.iter().flatten().any(undef) => {
			rows.retain(|row| !row.iter().any(undef));
			if rows.is_empty() {
				MathNode::List(rows.into_iter().flatten().collect())
			} else {
				MathNode::Matrix(rows)
			}
		}
		r @ MathNode::Binary { .. } if undef(&r) => {
			let mut alts = Vec::new();
			split_or(&r, &mut alts);
			let left = alts.into_iter().filter(|a| !undef(a));
			left.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.unwrap_or(MathNode::Constant(Constant::False))
		}
		r => r,
	}
}

/// The values of the unknowns in `x=… and y=…`.
fn row_of(n: &MathNode, unknowns: &[MathNode]) -> Option<Vec<MathNode>> {
	let mut parts = Vec::new();
	split_and(n, &mut parts);
	(unknowns.iter())
		.map(|u| parts.iter().find_map(|p| equal_to((*p).clone(), u)))
		.collect()
}

/// The rows as `x=… and y=… or …`.
pub(super) fn alternatives(rows: Vec<Vec<MathNode>>, unknowns: &[MathNode]) -> MathNode {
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
