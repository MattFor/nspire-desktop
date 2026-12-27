//! solve() and its relatives where the engine alone is not enough: equations with decimals, polynomials whose roots
//! have no short form, and equations solved factor by factor, as TI does.

use super::*;

impl GiacCas {
	/// The root of `eq` next to 0, the positive one of two, up to the root that the engine found: its search starts by
	/// chance, TI's nSolve at 0.
	pub(super) fn root_next_to_zero(&self, eq: &MathNode, x: &str, found: f64, s: &DisplaySettings) -> Option<f64> {
		const STEPS: u32 = 200;
		let f = match eq {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
			f => f.clone(),
		};
		let mut approx = *s;
		approx.calculation = CalculationMode::Approximate;
		let at = |t: f64| match evaluate(&substitute(&f, x, &commands::float(t)), &self.env(), &approx) {
			Ok(Value::Number(v)) => Some(v.to_f64()).filter(|v| v.is_finite()),
			_ => None,
		};
		let start = nspire_math::clock::Instant::now();
		let middle = at(0.0)?;
		if middle == 0.0 {
			return Some(0.0);
		}
		// A little further than the root, for the one on the other side.
		let width = found.abs() * 1.001 / f64::from(STEPS);
		let mut before = [Some(middle); 2];
		for i in 1..=STEPS {
			for (side, before) in [width, -width].into_iter().zip(&mut before) {
				let (mut low, mut high) = (side * f64::from(i - 1), side * f64::from(i));
				let now = at(high);
				if now == Some(0.0) {
					return Some(high);
				}
				if let (Some(a), Some(b)) = (*before, now)
					&& a != 0.0
					&& (a < 0.0) != (b < 0.0)
				{
					for _ in 0..60 {
						let m = f64::midpoint(low, high);
						if (at(m)? < 0.0) == (a < 0.0) { low = m } else { high = m }
					}
					// Not a pole.
					if at(high)?.abs() <= 1e-6 * (a.abs() + b.abs()) {
						return Some(high);
					}
				}
				*before = now;
			}
			if start.elapsed() > Duration::from_millis(300) {
				return None;
			}
		}
		None
	}

	/// cSolve(u^k=c,x) with more than x in u, by the roots t of t^k=c and then u=t; and cSolve(p=0 and real(x)=0,x),
	/// the roots of the polynomial that meet the other conditions. `None`: another equation, or a condition that no
	/// number decides.
	pub(super) fn complex_by_parts(
		&mut self,
		eq: &MathNode,
		x: &MathNode,
		v: &str,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let equation = |l: &MathNode, r: &MathNode| MathNode::binary(BinaryOp::Eq, l.clone(), r.clone());
		let roots = |me: &mut Self, eq: MathNode| {
			let mut found = Vec::new();
			split_or(
				&me.symbolic(&MathNode::call("cSolve", vec![eq, x.clone()]), s)?,
				&mut found,
			);
			found.retain(|r| *r != MathNode::Constant(Constant::False));
			let value = |r: &MathNode| match r {
				MathNode::Binary { lhs, rhs, .. } if is_equation(r) && lhs.as_ref() == x => Some(rhs.as_ref().clone()),
				_ => None,
			};
			Ok::<_, CasError>(found.iter().map(value).collect::<Option<Vec<_>>>())
		};
		let moved = match eq {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} if **rhs == MathNode::int(0) => match lhs.as_ref() {
				MathNode::Binary {
					op: BinaryOp::Sub,
					lhs,
					rhs,
				} => Some(equation(lhs, rhs)),
				_ => None,
			},
			_ => None,
		};
		let mut found = Vec::new();
		match moved.as_ref().unwrap_or(eq) {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs: power,
				rhs: c,
			} => {
				let MathNode::Binary {
					op: BinaryOp::Pow,
					lhs: u,
					rhs: k,
				} = power.as_ref()
				else {
					return Ok(None);
				};
				let key = name_key(v);
				let whole = matches!(k.as_ref(), MathNode::Number(nspire_math::Number::Integer(_)));
				if !whole
					|| u.as_ref() == x
					|| !free_names(u).contains(&key)
					|| free_names(c).contains(&key)
					|| !is_polynomial(u, v)
				{
					return Ok(None);
				}
				let power = MathNode::binary(BinaryOp::Pow, x.clone(), k.as_ref().clone());
				let Some(inner) = roots(self, equation(&power, c))? else {
					return Ok(None);
				};
				for t in inner {
					let Some(outer) = roots(self, equation(u, &t))? else {
						return Ok(None);
					};
					found.extend(outer);
				}
			}
			MathNode::Binary { op: BinaryOp::And, .. } => {
				let mut parts = Vec::new();
				split_and(eq, &mut parts);
				let (eqs, conds): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| is_polynomial_equation(p, v));
				let [eq] = eqs.as_slice() else { return Ok(None) };
				let Some(all) = roots(self, (*eq).clone())? else {
					return Ok(None);
				};
				for value in all {
					let mut meets = true;
					for c in &conds {
						meets &= match self.expression(&substitute(c, v, &value), s) {
							Ok(MathNode::Constant(c)) => c == Constant::True,
							Err(e) if e.code() == 180 => return Err(e),
							// 2𝒊>0
							_ if has_imaginary(&value) => false,
							_ => return Ok(None),
						};
					}
					if meets {
						found.push(value);
					}
				}
			}
			_ => return Ok(None),
		}
		Ok(Some(
			(found.iter().map(|value| equation(x, value)))
				.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.unwrap_or(MathNode::Constant(Constant::False)),
		))
	}

	/// `solve(abs(a*x)=a*x,x)` as `solve(a*x≥0,x)`, √(u^2)=u and abs(a)*abs(x)=a*x too: the engine has x=0 alone.
	pub(super) fn where_a_root_is_right(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let (asked, given) = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => (lhs.as_ref(), Some(rhs.as_ref())),
			n => (n, None),
		};
		let MathNode::Call { name, args } = asked else {
			return None;
		};
		let [equation, x @ MathNode::Symbol(v)] = args.as_slice() else {
			return None;
		};
		if !name.eq_ignore_ascii_case("solve") || !is_equation(equation) || self.find(v).is_some() {
			return None;
		}
		let MathNode::Binary { lhs, rhs, .. } = self.with_definitions(equation, calculus::DEPTH) else {
			return None;
		};
		let (left, right) = match (*lhs, *rhs) {
			// abs(x)-x=0
			(
				MathNode::Binary {
					op: BinaryOp::Sub,
					lhs,
					rhs,
				},
				zero,
			) if zero == MathNode::int(0) => (*lhs, *rhs),
			sides => sides,
		};
		let square = |n: &MathNode| MathNode::binary(BinaryOp::Pow, n.clone(), MathNode::int(2));
		for (root, side) in [(&left, &right), (&right, &left)] {
			// √(x^4)=x^2 is true.
			let square_too =
				matches!(side, MathNode::Binary { op: BinaryOp::Pow, rhs, .. } if **rhs == MathNode::int(2));
			let known = never_negative(side) || square_too;
			if !never_negative(root) || known || !free_names(root).contains(&name_key(v)) {
				continue;
			}
			let difference = MathNode::binary(BinaryOp::Sub, square(root), square(side));
			if self.expression(&difference, s) != Ok(MathNode::int(0)) {
				continue;
			}
			let bound = MathNode::binary(BinaryOp::Ge, side.clone(), MathNode::int(0));
			let call = MathNode::call(name, vec![bound, x.clone()]);
			return Some(match given {
				Some(given) => MathNode::binary(BinaryOp::With, call, given.clone()),
				None => call,
			});
		}
		None
	}

	/// The answer in place of `false` to 2^x=10^400, whose solution the engine tries with doubles and drops: that of
	/// x=log(10^400,2). As typed for another equation with x in an exponent and a number beyond the range of doubles.
	pub(super) fn beyond_doubles(
		&mut self,
		n: &MathNode,
		eq: &MathNode,
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let has_x = |n: &MathNode| calculus::holds(n, &|c| c == x);
		let exponent = |c: &MathNode| matches!(c, MathNode::Binary { op: BinaryOp::Pow, rhs, .. } if has_x(rhs));
		let far = |c: &MathNode| match c {
			MathNode::Number(nspire_math::Number::Integer(n)) => n.bits() > 1000,
			MathNode::Binary {
				op: BinaryOp::Pow,
				lhs,
				rhs,
			} => (value_of(lhs, s).zip(value_of(rhs, s))).is_some_and(|(b, e)| (e * b.abs().ln()).abs() > 700.0),
			_ => false,
		};
		let MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} = eq
		else {
			return Ok(None);
		};
		if !calculus::holds(eq, &far) || !calculus::holds(eq, &exponent) {
			return Ok(None);
		}
		let (power, number) = if has_x(rhs) { (rhs, lhs) } else { (lhs, rhs) };
		let MathNode::Binary {
			op: BinaryOp::Pow,
			lhs: base,
			rhs: up,
		} = power.as_ref()
		else {
			return Ok(Some(periodic::unsolved(n)));
		};
		if !free_names(base).is_empty() || !free_names(number).is_empty() {
			return Ok(Some(periodic::unsolved(n)));
		}
		let log = MathNode::call("log", vec![number.as_ref().clone(), base.as_ref().clone()]);
		// Not real for 2^x=−10^400.
		let Some(log) = (self.engine_answer_unchecked(&log, s).ok()).filter(|log| value_of(log, s).is_some()) else {
			return Ok(None);
		};
		let equation = MathNode::binary(BinaryOp::Eq, up.as_ref().clone(), log);
		self.symbolic(&MathNode::call("solve", vec![equation, x.clone()]), s)
			.map(Some)
	}

	/// The equation as typed in place of `false` when it holds a letter and is of a kind for which the engine finds no
	/// roots (`x^3+a*x+1=0 and y=x`).
	pub(super) fn unless_lost(&self, n: &MathNode, r: MathNode) -> MathNode {
		if r != MathNode::Constant(Constant::False) && r != MathNode::List(Vec::new()) {
			return r;
		}
		let MathNode::Call { name, args } = n else { return r };
		let zeros = match name.to_lowercase().as_str() {
			"solve" | "csolve" => false,
			"zeros" | "czeros" => true,
			_ => return r,
		};
		let [what, unknowns] = args.as_slice() else { return r };
		let unknowns = free_names(unknowns);
		let mut equations = Vec::new();
		match self.with_definitions(what, calculus::DEPTH) {
			MathNode::List(l) => equations = l,
			MathNode::Call { name, args } if name.eq_ignore_ascii_case("system") => equations = args,
			whole => {
				let mut parts = Vec::new();
				split_and(&whole, &mut parts);
				equations.extend(parts.into_iter().cloned());
			}
		}
		let letter = |e: &MathNode| (free_names(e).iter()).any(|k| !unknowns.contains(k) && self.find(k).is_none());
		if !equations.iter().any(letter) {
			return r;
		}
		let single = equations.len() == 1;
		let hard = |e: &&MathNode| {
			let held = places_of(&unknowns, e);
			degree(e, &unknowns).map_or(!single, |d| d > 2) && (held > 1 || held == 1 && letter(e))
		};
		let quadratic = |e: &&MathNode| degree(e, &unknowns) == Some(2);
		if !equations.iter().any(|e| hard(&e)) && equations.iter().filter(quadratic).count() < 2 {
			return r;
		}
		if zeros { n.clone() } else { what.clone() }
	}

	/// The solutions `r` of a system without those with a number that is not real: y=𝒊 of y=√(x) and x^2=1.
	pub(super) fn real_solutions(&self, r: MathNode, s: &DisplaySettings) -> MathNode {
		let at = |n: &MathNode, k: u64| self.number(&with_imaginary(n, &MathNode::int(k)), s);
		let real = |n: &MathNode| {
			let (Some(a), Some(b), Some(c)) = (at(n, 0), at(n, 1), at(n, 2)) else {
				return true;
			};
			let im = b - a;
			im.abs() < 1e-12 || (c - b - im).abs() > 1e-9 * im.abs()
		};
		if let MathNode::Matrix(mut rows) = r {
			rows.retain(|row| row.iter().all(real));
			return if rows.is_empty() {
				MathNode::List(rows.concat())
			} else {
				MathNode::Matrix(rows)
			};
		}
		let mut alts = Vec::new();
		split_or(&r, &mut alts);
		alts.retain(|a| {
			let mut parts = Vec::new();
			split_and(a, &mut parts);
			parts
				.iter()
				.all(|p| !matches!(p, MathNode::Binary { op: BinaryOp::Eq, rhs, .. } if !real(rhs)))
		});
		let all = alts.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
		all.unwrap_or(MathNode::Constant(Constant::False))
	}

	/// Giac's `zeros` lists a point where the function has no value (2 for `(x^2-4)/(x-2)`), its `solve` does not.
	pub(super) fn zeros_beside_poles(
		&mut self,
		cmd: &str,
		args: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let ("zeros" | "czeros", [f, unknown]) = (cmd, args) else {
			return Ok(None);
		};
		let single = |n: &MathNode| match n {
			MathNode::List(items) if items.len() == 1 => items[0].clone(),
			n => n.clone(),
		};
		let (f, one) = (single(f), single(unknown));
		let MathNode::Symbol(v) = &one else { return Ok(None) };
		let v = name_key(v);
		let divides = |n: &MathNode| match n {
			MathNode::Binary { op, rhs, .. } => *op == BinaryOp::Div && free_names(rhs).contains(&v),
			MathNode::Call { name, args } => {
				matches!(name.to_lowercase().as_str(), "ln" | "log") && args.iter().any(|a| free_names(a).contains(&v))
			}
			_ => false,
		};
		if is_equation(&f)
			|| matches!(f, MathNode::List(_))
			|| !calculus::holds(&self.with_definitions(&f, calculus::DEPTH), &divides)
		{
			return Ok(None);
		}
		let equation = MathNode::binary(BinaryOp::Eq, f, MathNode::int(0));
		let solve = if cmd == "zeros" { "solve" } else { "csolve" };
		let solutions = self.symbolic(&MathNode::call(solve, vec![equation, one.clone()]), s)?;
		Ok(match periodic::values_of(&solutions, &one) {
			Some(MathNode::List(l)) if one != *unknown => {
				Some(MathNode::Matrix(l.into_iter().map(|v| vec![v]).collect()))
			}
			values => values,
		})
	}

	/// The answer that `solve` or `zeros` has in the Real format and in Auto mode, where it is the answer in the
	/// settings `s` too. Both look for real solutions in every complex format; only an equation with a complex number
	/// in it has others. An answer without a decimal is exact: solve(x^4+x+1=0,x) is false in Exact mode, which only
	/// the decimals of its roots show.
	pub(super) fn solved_in_auto_and_real(
		&mut self,
		n: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let call = match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				..
			} => lhs,
			n => n,
		};
		if !matches!(top_call(call).as_deref(), Some("solve" | "zeros")) {
			return Ok(None);
		}
		if s.complex != ComplexFormat::Real && !has_imaginary(n) {
			let mut real = *s;
			real.complex = ComplexFormat::Real;
			return match self.symbolic(n, &real) {
				Err(e) if e.code() == 800 => Ok(None),
				r => r.map(Some),
			};
		}
		let exact = s.calculation == CalculationMode::Exact;
		// Without bounds, Approximate mode does the same below, in `solve_in_decimals`.
		let bounded = s.calculation == CalculationMode::Approximate && call != n && !contains_float(n);
		if !exact && !bounded {
			return Ok(None);
		}
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		let (told, cut) = (self.warnings.take(), std::mem::take(&mut self.cut));
		let r = self.symbolic(n, &auto);
		let whole = !self.cut && self.warnings.borrow().is_empty();
		self.warnings.replace(told);
		self.cut = cut;
		match r {
			Err(e) if e.code() == 180 => Err(e),
			Ok(r) if !whole || r == periodic::unsolved(n) || mentions_call(&r, "solve") => Ok(None),
			Ok(r) if search::has_open_part(call, &r) => Ok(None),
			Ok(r) if exact => Ok(Some(r).filter(|r| !contains_float(r))),
			Ok(r) => self.decimals(&r, s).map(Some),
			Err(_) => Ok(None),
		}
	}

	/// An equation with a decimal, or any equation in Approximate mode: solved with each decimal as a fraction, then
	/// the values become decimals; the commands for polynomials work the same way. The engine's own approximate
	/// search loses roots and keeps values outside the domain, and it drops a coefficient that is small beside the
	/// others. `None` for another command, a search from a guess, or an equation without an exact answer.
	pub(super) fn solve_in_decimals(
		&mut self,
		cmd: &str,
		n: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		if ![
			"solve",
			"zeros",
			"csolve",
			"czeros",
			"polyroots",
			"cpolyroots",
			"expand",
			"propfrac",
			"comdenom",
			"polyquotient",
			"polyremainder",
			"taylor",
			"series",
		]
		.contains(&cmd)
			|| s.calculation == CalculationMode::Exact
		{
			return Ok(None);
		}
		// The 2.3ᴇ−28 of a stored g(r) becomes a fraction as one in the entry does.
		let opened = self.with_decimals_of_functions(n);
		let n = opened.as_ref().unwrap_or(n);
		if s.calculation == CalculationMode::Auto && !contains_float(n) {
			return Ok(None);
		}
		if let MathNode::Call { args, .. } = n
			&& let Some(vars) = args.get(1)
			&& (is_equation(vars) || matches!(vars, MathNode::List(l) if l.iter().any(is_equation)))
		{
			return Ok(None);
		}
		let Some(exact) = fractions(n) else { return Ok(None) };
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		let system = matches!(n, MathNode::Call { args, .. } if matches!(args.get(1), Some(MathNode::List(_))));
		let mut tiny = false;
		visit(n, &mut |c| {
			tiny |= matches!(c, MathNode::Number(nspire_math::Number::Float(_)))
				&& value_of(c, s).is_some_and(|v| v.abs() < 1e-9);
		});
		match self.symbolic(&exact, &auto) {
			// The engine takes 1.6ᴇ−19 beside 1. for 0.
			Ok(r) if mentions_call(&r, cmd) && system && tiny => Ok(Some(n.clone())),
			// taylor(1/(x*(x-0.5)),x,3) stays as it is.
			Ok(r) if mentions_call(&r, cmd) => Ok(None),
			Ok(r) if matches!(cmd, "propfrac" | "comdenom" | "taylor" | "series") => {
				self.decimal_terms(&r, s).map(Some)
			}
			Ok(r) => {
				// √(−3/2) of y=√(x) and x^2=9/4 has no real decimals.
				let r = match s.complex {
					ComplexFormat::Real => self.real_rows(&exact, r, s),
					_ => r,
				};
				self.decimals(&r, s).map(Some)
			}
			Err(e) if e.code() == 180 => Err(e),
			Err(_) => Ok(None),
		}
	}

	/// solve(g(r)=1,r) with the body of g in, where that has decimals.
	fn with_decimals_of_functions(&self, n: &MathNode) -> Option<MathNode> {
		let MathNode::Call { name, args } = n else { return None };
		let [what, unknown] = args.as_slice() else { return None };
		let stored = |c: &MathNode| match c {
			MathNode::Call { name, .. } => match self.find(name) {
				Some(Definition::Function { body, .. }) => {
					contains_float(&self.with_definitions(body, calculus::DEPTH))
				}
				_ => false,
			},
			_ => false,
		};
		if !["solve", "zeros", "csolve", "czeros"].contains(&name.to_lowercase().as_str())
			|| !calculus::holds(what, &stored)
		{
			return None;
		}
		let what = match unknown {
			MathNode::Symbol(x) => self.with_definitions_but(what, calculus::DEPTH, &name_key(x)),
			_ if free_names(unknown).iter().all(|x| self.find(x).is_none()) => {
				self.with_definitions(what, calculus::DEPTH)
			}
			_ => return None,
		};
		(!calculus::holds(&what, &stored)).then(|| MathNode::call(name, vec![what, unknown.clone()]))
	}

	/// `n` with decimals in each term, in the same order; the first coefficient of a denominator becomes 1.
	fn decimal_terms(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		match n {
			MathNode::List(_)
			| MathNode::Binary {
				op: BinaryOp::Add | BinaryOp::Sub,
				..
			}
			| MathNode::Prefix { op: PrefixOp::Neg, .. } => map_children(n, |c| self.decimal_terms(c, s)),
			MathNode::Binary {
				op: BinaryOp::Div, rhs, ..
			} if !free_names(rhs).is_empty() => {
				let name = format!("{}nd__", crate::giac::translate::INTERNAL);
				let mut auto = *s;
				auto.calculation = CalculationMode::Auto;
				let approximate = MathNode::int(u64::from(s.calculation == CalculationMode::Approximate));
				self.symbolic(&MathNode::call(&name, vec![n.clone(), approximate]), &auto)
			}
			_ => self.decimals(n, s),
		}
	}

	/// `n` with the values in its relations, lists and conditions as decimals.
	pub(super) fn decimals(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		match n {
			MathNode::Constant(Constant::Pi | Constant::E) => Ok(value_of(n, s).map_or(n.clone(), commands::float)),
			MathNode::Symbol(_) | MathNode::Constant(_) | MathNode::Str(_) => Ok(n.clone()),
			MathNode::List(_) | MathNode::Matrix(_) => map_children(n, |c| self.decimals(c, s)),
			MathNode::Call { name, .. } if name == "piecewise" => map_children(n, |c| self.decimals(c, s)),
			MathNode::Binary {
				op:
					BinaryOp::And
					| BinaryOp::Or
					| BinaryOp::Eq
					| BinaryOp::Ne
					| BinaryOp::Lt
					| BinaryOp::Le
					| BinaryOp::Gt
					| BinaryOp::Ge,
				..
			} => map_children(n, |c| self.decimals(c, s)),
			value => {
				let mut approx = *s;
				approx.calculation = CalculationMode::Approximate;
				if keeps_digits(value)
					&& let Ok(v) = evaluate(value, &nspire_math::eval::NoEnvironment, &approx)
				{
					return Ok(v.to_node());
				}
				// The exact value: with decimals in it the engine would lose the small root of x^2-10^9*x+1.
				let mut auto = *s;
				auto.calculation = CalculationMode::Auto;
				match self.engine_answer(&MathNode::call("approx", vec![value.clone()]), &auto) {
					Ok(v) => Ok(plain_powers(&v)),
					// The engine has no decimal form of (-1)^(floor(x/π)): each part has one.
					Err(e) if e.code() != 180 && !free_names(value).is_empty() => {
						map_children(value, |c| self.decimals(c, s)).map(|v| plain_powers(&v))
					}
					Err(e) => Err(e),
				}
			}
		}
	}

	/// The answer `whole` of `cmd` for the polynomial `f`, unless a root is missing, double or wrong in it: then the
	/// roots of each factor, as decimals where they have no short form.
	pub(super) fn all_roots(
		&mut self,
		cmd: &str,
		f: &MathNode,
		x: &MathNode,
		whole: Result<MathNode, CasError>,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		// An equation that holds for every value has no list of roots.
		match &whole {
			Err(e) if e.code() == 180 => return whole,
			Ok(MathNode::Constant(Constant::True)) => return whole,
			Ok(MathNode::List(l)) if matches!(l.first(), Some(MathNode::Symbol(v)) if v.starts_with(nspire_math::chars::ARB_REAL)) =>
			{
				return whole;
			}
			_ => {}
		}
		let complex = cmd.starts_with('c');
		let list = MathNode::call(
			if complex { "cPolyRoots" } else { "polyRoots" },
			vec![f.clone(), x.clone()],
		);
		let Ok(MathNode::List(mut roots)) = self.engine_answer(&list, s) else {
			return whole;
		};
		roots.dedup();
		if let Ok(r) = &whole {
			let mut found = Vec::new();
			match r {
				MathNode::List(items) => found.clone_from(items),
				r => split_or(r, &mut found),
			}
			found.retain(|a| *a != MathNode::Constant(Constant::False));
			for a in &mut found {
				if let MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} = a
					&& lhs.as_ref() == x
				{
					*a = rhs.as_ref().clone();
				}
			}
			let same = |(a, b): (&MathNode, &MathNode)| match (value_of(a, s), value_of(b, s)) {
				(Some(a), Some(b)) => (a - b).abs() <= 1e-6 * (1.0 + b.abs()),
				(a, b) => complex && a.is_none() && b.is_none(),
			};
			let mut different = found.clone();
			different.dedup();
			if found.len() == roots.len() && different.len() == roots.len() {
				let by_value = |l: &mut Vec<MathNode>| {
					l.sort_by(|a, b| {
						let k = |n| value_of(n, s).unwrap_or(f64::NEG_INFINITY);
						k(a).total_cmp(&k(b))
					});
				};
				let mut expected = roots.clone();
				by_value(&mut found);
				by_value(&mut expected);
				if found.iter().zip(&expected).all(same) {
					return whole;
				}
			}
		}
		if cmd.ends_with("zeros") {
			return Ok(MathNode::List(roots));
		}
		Ok(roots
			.into_iter()
			.map(|r| MathNode::binary(BinaryOp::Eq, x.clone(), r))
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or(MathNode::Constant(Constant::False)))
	}

	/// The alternatives of each factor of the equation in its order: `x>0` for sign(x)−1, `a=0` for a factor without
	/// `x`, and in Exact mode the equation itself where nothing solves it (`ℯ^x+x=0 or x=a`). zeros() keeps the values
	/// of `x`. `None` when a factor has no answer.
	pub(super) fn solve_factors(
		&mut self,
		cmd: &str,
		eq: &MathNode,
		x: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let f = match eq {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
			other if cmd == "zeros" => other.clone(),
			_ => return Ok(None),
		};
		let MathNode::Symbol(v) = x else { return Ok(None) };
		let polynomial = high_polynomial(eq, v).is_some();
		let factored = self.symbolic(&MathNode::call("factor", vec![f]), s)?;
		let mut factors = Vec::new();
		quotient_factors(&factored, false, &mut factors);
		factors.retain(|(below, f)| !below && !units::letters(f).is_empty());
		let single = factors.len() == 1;
		let zero = |f: MathNode| MathNode::binary(BinaryOp::Eq, f, MathNode::int(0));
		let (mut found, mut free) = (Vec::new(), Vec::new());
		for (_, f) in factors {
			if !free_names(&f).contains(&name_key(v)) {
				free.push(zero(f));
				continue;
			}
			let r = if let Some((u, op)) = sign_factor(&f) {
				let bound = MathNode::binary(op, u, MathNode::int(0));
				self.symbolic(&MathNode::call("solve", vec![bound, x.clone()]), s)?
			} else if !single || (!polynomial && high_polynomial(&f, v).is_some()) {
				self.symbolic(&MathNode::call("solve", vec![zero(f), x.clone()]), s)?
			} else if polynomial && cmd == "zeros" {
				return Ok(Some(MathNode::call(cmd, vec![eq.clone(), x.clone()])));
			} else if (polynomial || s.calculation == CalculationMode::Exact) && cmd != "zeros" {
				zero(f)
			} else {
				return Ok(None);
			};
			split_or(&r, &mut found);
		}
		found.extend(free);
		found.retain(|a| *a != MathNode::Constant(Constant::False));
		// A factor that stays an equation leads: ℯ^x+x=0 or x=a.
		found.sort_by_key(|a| !matches!(a, MathNode::Binary { op: BinaryOp::Eq, lhs, rhs } if **lhs != *x && free_names(lhs).contains(&name_key(v)) && **rhs == MathNode::int(0)));
		if cmd == "zeros" {
			let value = |a: MathNode| match a {
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} if *lhs == *x => Some(*rhs),
				_ => None,
			};
			return Ok(Some(MathNode::List(found.into_iter().filter_map(value).collect())));
		}
		Ok(Some(
			found
				.into_iter()
				.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.unwrap_or(MathNode::Constant(Constant::False)),
		))
	}
}

/// The solutions of a system in which an unknown stays free: `y=y` becomes a constant, as TI has it (x=3-@c1 and
/// y=@c1; {3-@c1,@c1} from linSolve).
pub(super) fn free_unknowns(result: MathNode, unknowns: &[MathNode]) -> MathNode {
	let unknowns = match unknowns {
		[MathNode::List(l)] => l.as_slice(),
		l if l.len() > 1 => l,
		_ => return result,
	};
	// A guess stands with its unknown: {x,y=1}.
	let name = |u: &MathNode| match u {
		MathNode::Symbol(v) => Some(v.clone()),
		MathNode::Binary { lhs, .. } => match lhs.as_ref() {
			MathNode::Symbol(v) => Some(v.clone()),
			_ => None,
		},
		_ => None,
	};
	let names: Vec<String> = unknowns.iter().filter_map(name).collect();
	let put = |v: MathNode, free: &[&String]| {
		free.iter().enumerate().fold(v, |v, (k, n)| {
			let c = format!("{}{}{k}", nspire_math::chars::ARB_REAL, crate::giac::back::FRESH);
			substitute(&v, n, &MathNode::Symbol(c))
		})
	};
	let is = |n: &MathNode, name: &str| matches!(n, MathNode::Symbol(v) if name_key(v) == name_key(name));
	if let MathNode::List(values) = result {
		let free: Vec<&String> = values
			.iter()
			.zip(&names)
			.filter(|(v, n)| is(v, n))
			.map(|(_, n)| n)
			.collect();
		return MathNode::List(values.into_iter().map(|v| put(v, &free)).collect());
	}
	let mut alternatives = Vec::new();
	split_or(&result, &mut alternatives);
	let mut closed = Vec::new();
	for a in alternatives {
		let mut parts = Vec::new();
		split_and(&a, &mut parts);
		let free: Vec<&String> = (names.iter())
			.filter(|n| {
				parts
					.iter()
					.any(|p| matches!(p, MathNode::Binary { op: BinaryOp::Eq, lhs, rhs } if is(lhs, n) && is(rhs, n)))
			})
			.collect();
		let part = |p: MathNode| match p {
			MathNode::Binary { op, lhs, rhs } => MathNode::binary(op, *lhs, put(*rhs, &free)),
			p => p,
		};
		closed.extend(if free.is_empty() {
			Some(a.clone())
		} else {
			parts
				.into_iter()
				.cloned()
				.map(part)
				.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
		});
	}
	closed
		.into_iter()
		.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
		.unwrap_or(result)
}

/// `n` with `u^0.5` as √(u), `u^3.` as u^3 and `u^(-3.)` as u^(-3).
pub(crate) fn plain_powers(n: &MathNode) -> MathNode {
	let n = map_children(n, |c| Ok(plain_powers(c))).unwrap_or_else(|_| n.clone());
	let MathNode::Binary {
		op: BinaryOp::Pow,
		lhs,
		rhs,
	} = &n
	else {
		return n;
	};
	let (negative, size) = match rhs.as_ref() {
		MathNode::Prefix { op: PrefixOp::Neg, arg } => (true, arg.as_ref()),
		size => (false, size),
	};
	let MathNode::Number(nspire_math::Number::Float(d)) = size else {
		return n;
	};
	let k = d.to_f64();
	if k == 0.5 && !negative {
		return MathNode::call(nspire_math::SQRT, vec![lhs.as_ref().clone()]);
	}
	if k.fract() != 0.0 || !(0.0..1e9).contains(&k) {
		return n;
	}
	let whole = MathNode::int(k as u64);
	MathNode::binary(
		BinaryOp::Pow,
		lhs.as_ref().clone(),
		if negative { MathNode::negate(whole) } else { whole },
	)
}

/// Whether 16 digits are enough to work `n` out: large numbers can go out of range, and a sum can cancel.
fn keeps_digits(n: &MathNode) -> bool {
	let mut safe = true;
	visit(n, &mut |c| {
		safe &= match c {
			MathNode::Number(nspire_math::Number::Integer(v)) => v.bits() < 50,
			MathNode::Binary { op, .. } => !matches!(op, BinaryOp::Add | BinaryOp::Sub),
			_ => true,
		}
	});
	safe
}

/// The number `n` is, when it is real.
pub(super) fn value_of(n: &MathNode, s: &DisplaySettings) -> Option<f64> {
	let mut approx = *s;
	approx.calculation = CalculationMode::Approximate;
	match evaluate(n, &nspire_math::eval::NoEnvironment, &approx) {
		Ok(Value::Number(v)) => Some(v.to_f64()).filter(|v| v.is_finite()),
		_ => None,
	}
}

/// How many powers in `n` have the name `x` in their exponent.
pub(super) fn powers_with(n: &MathNode, x: &str) -> usize {
	let mut count = 0;
	visit(n, &mut |c| {
		let power =
			matches!(c, MathNode::Binary { op: BinaryOp::Pow, rhs, .. } if free_names(rhs).iter().any(|k| k == x));
		count += usize::from(power);
	});
	count
}

/// `n` with each decimal as a fraction; `None` when a decimal is too large or too small for that.
pub(crate) fn fractions(n: &MathNode) -> Option<MathNode> {
	map_children(n, |c| fractions(c).ok_or(CasError::ti(40)))
		.ok()
		.and_then(|n| match n {
			MathNode::Number(nspire_math::Number::Float(d)) => {
				let power = |k: i64| {
					let k = u32::try_from(k).ok().filter(|k| *k <= 60)?;
					Some(num_bigint::BigUint::from(10u32).pow(k))
				};
				let int = |v| MathNode::Number(nspire_math::Number::Integer(v));
				if d.exponent >= 0 {
					return Some(int(d.digits * power(d.exponent)?));
				}
				let ten = power(-d.exponent)?;
				let r = num_rational::Ratio::new(d.digits, ten);
				Some(if r.is_integer() {
					int(r.numer().clone())
				} else {
					MathNode::binary(BinaryOp::Div, int(r.numer().clone()), int(r.denom().clone()))
				})
			}
			n => Some(n),
		})
}

/// The left side minus the right side of an equation in `x`, or an expression, when it is a polynomial of degree 3
/// or more as typed.
pub(super) fn high_polynomial(eq: &MathNode, x: &str) -> Option<MathNode> {
	fn degree(n: &MathNode, x: &str) -> u64 {
		match n {
			MathNode::Symbol(s) => u64::from(name_key(s) == name_key(x)),
			MathNode::Binary { op, lhs, rhs } => match (op, rhs.as_ref()) {
				(BinaryOp::Mul, _) => degree(lhs, x).saturating_add(degree(rhs, x)),
				(BinaryOp::Pow, MathNode::Number(nspire_math::Number::Integer(k))) => {
					degree(lhs, x).saturating_mul(k.to_string().parse().unwrap_or(u64::MAX))
				}
				_ => degree(lhs, x).max(degree(rhs, x)),
			},
			MathNode::Prefix { arg, .. } => degree(arg, x),
			_ => 0,
		}
	}
	if !is_polynomial_equation(eq, x) || degree(eq, x) < 3 {
		return None;
	}
	Some(match eq {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if **rhs == MathNode::int(0) => lhs.as_ref().clone(),
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
		f => f.clone(),
	})
}

/// The degree of a polynomial, or of both sides of a relation, in all `names` together.
pub(super) fn degree(n: &MathNode, names: &[String]) -> Option<u64> {
	if !free_names(n).iter().any(|k| names.contains(k)) {
		return Some(0);
	}
	match n {
		MathNode::Symbol(_) => Some(1),
		MathNode::Prefix { arg, .. } => degree(arg, names),
		MathNode::Binary { op, lhs, rhs } => match (op, rhs.as_ref()) {
			(BinaryOp::Mul, _) => Some(degree(lhs, names)?.saturating_add(degree(rhs, names)?)),
			(BinaryOp::Pow, MathNode::Number(nspire_math::Number::Integer(k))) => {
				Some(degree(lhs, names)?.saturating_mul(k.to_string().parse().ok()?))
			}
			(BinaryOp::Div, d) if degree(d, names) == Some(0) => degree(lhs, names),
			(BinaryOp::Add | BinaryOp::Sub, _) => Some(degree(lhs, names)?.max(degree(rhs, names)?)),
			(op, _) if *op == BinaryOp::Eq || is_relation(*op) => Some(degree(lhs, names)?.max(degree(rhs, names)?)),
			_ => None,
		},
		_ => None,
	}
}

fn is_polynomial_equation(eq: &MathNode, x: &str) -> bool {
	match eq {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => is_polynomial(lhs, x) && is_polynomial(rhs, x),
		f => is_polynomial(f, x),
	}
}

/// Whether `n` is an absolute value, a root, or a product of absolute values.
fn never_negative(n: &MathNode) -> bool {
	match n {
		MathNode::Call { name, args } => args.len() == 1 && ["abs", "√"].contains(&name.to_lowercase().as_str()),
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => [lhs, rhs].iter().all(|n| never_negative(n) && !mentions_call(n, "√")),
		_ => false,
	}
}

/// `sign(u)−1` is zero for u>0, `sign(u)+1` for u<0.
fn sign_factor(f: &MathNode) -> Option<(MathNode, BinaryOp)> {
	let MathNode::Binary { op, lhs, rhs } = f else {
		return None;
	};
	let MathNode::Call { name, args } = lhs.as_ref() else {
		return None;
	};
	if name != "sign" || args.len() != 1 || **rhs != MathNode::int(1) {
		return None;
	}
	match op {
		BinaryOp::Sub => Some((args[0].clone(), BinaryOp::Gt)),
		BinaryOp::Add => Some((args[0].clone(), BinaryOp::Lt)),
		_ => None,
	}
}

/// `n` with `k` for 𝒊.
fn with_imaginary(n: &MathNode, k: &MathNode) -> MathNode {
	match n {
		MathNode::Constant(Constant::I) => k.clone(),
		n => map_children(n, |c| Ok(with_imaginary(c, k))).unwrap_or_else(|_| n.clone()),
	}
}

/// `(u-v)*(u+v)=0` for `abs(u)=abs(v)` with `x` in both: between bounds the engine leaves the sides of u and v open.
pub(super) fn without_two_sizes(eq: &MathNode, x: &MathNode) -> Option<MathNode> {
	let MathNode::Binary { op, lhs, rhs } = eq else {
		return None;
	};
	let size = |n: &MathNode| match n {
		MathNode::Call { name, args } if name.eq_ignore_ascii_case("abs") && calculus::holds(n, &|c| c == x) => {
			args.first().cloned()
		}
		_ => None,
	};
	let (u, v) = size(lhs).zip(size(rhs))?;
	let of = |op, a: &MathNode, b: &MathNode| MathNode::binary(op, a.clone(), b.clone());
	let product = of(BinaryOp::Mul, &of(BinaryOp::Sub, &u, &v), &of(BinaryOp::Add, &u, &v));
	match op {
		BinaryOp::Eq => Some(of(BinaryOp::Eq, &product, &MathNode::int(0))),
		BinaryOp::Sub => Some(product),
		_ => None,
	}
}
