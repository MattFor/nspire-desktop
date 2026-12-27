//! Calculus entries before the engine sees them: user functions written out, sums and integrals checked, and the
//! engine kept in radians, the only unit in which it integrates and takes limits right.

use super::*;

/// Function bodies are written out this deep at most.
pub(super) const DEPTH: u32 = 16;

/// The functions and variables whose definition goes in. One that calls itself stays a call, and there is an end to
/// those that call others many times and to those that make the entry too tall for the stack.
struct Opened {
	/// With the height that each adds.
	names: Vec<(String, usize)>,
	count: usize,
	height: usize,
}

impl Opened {
	/// For an entry `n`.
	fn of(n: &MathNode) -> Self {
		Opened {
			names: Vec::new(),
			count: 0,
			height: height(n),
		}
	}

	fn enter(&mut self, name: &str, height: usize) -> bool {
		let name = name_key(name);
		if self.count >= 500 || self.height + height > MAX_ANSWER || self.names.iter().any(|(n, _)| *n == name) {
			return false;
		}
		self.count += 1;
		self.height += height;
		self.names.push((name, height));
		true
	}

	fn leave(&mut self) {
		self.height -= self.names.pop().map_or(0, |(_, height)| height);
	}
}

impl GiacCas {
	/// f for d(∫(f,x),x), and d(f,x,k-1) for d(∫(f,x),x,k).
	fn slope_of_integral(&self, n: &MathNode) -> Option<MathNode> {
		let MathNode::Call { args, .. } = n else { return None };
		let (body, x) = limits::derivative_of(n)?;
		let order = match args.get(2) {
			None => 1,
			Some(MathNode::Number(nspire_math::Number::Integer(k))) => u32::try_from(k).ok()?,
			_ => return None,
		};
		let MathNode::Call { name, args: inner } = self.recall(body) else {
			return None;
		};
		let [f, MathNode::Symbol(v)] = inner.as_slice() else {
			return None;
		};
		if !is_integral(&name) || name_key(v) != name_key(x) {
			return None;
		}
		let mut slope = vec![f.clone(), args[1].clone()];
		match order {
			0 => return None,
			1 => return Some(f.clone()),
			2 => {}
			k => slope.push(MathNode::int(u64::from(k - 1))),
		}
		Some(MathNode::call(nspire_math::DERIVATIVE, slope))
	}

	fn slopes_of_integrals(&self, n: &MathNode) -> Result<MathNode, CasError> {
		map_children(n, |c| match self.slope_of_integral(c) {
			Some(f) => Ok(f),
			None => self.slopes_of_integrals(c),
		})
	}

	/// The answer to `n`, or `n` in a form that the engine answers right.
	pub(super) fn prepared(
		&mut self,
		n: &MathNode,
		s: &DisplaySettings,
	) -> Result<ControlFlow<MathNode, MathNode>, CasError> {
		let entry = n;
		let n = self.with_free_bodies(&unresolved::constant_expansions(n), s, true)?;
		if n != *entry && self.points.as_deref().is_some_and(|p| !p.is_empty()) && {
			let left = self.point_variables(&n);
			left.is_none_or(|p| p.is_empty())
		} {
			return self.at_points(&n, s).map(ControlFlow::Break);
		}
		let n = self.written_out(&n, s.angle, &mut Opened::of(&n));
		// d(∫(f(x),x),x) is f(x), also where the integral has no closed form.
		if let Some(left) = self.slope_of_integral(&n) {
			return self.expression(&left, s).map(ControlFlow::Break);
		}
		let n = self.slopes_of_integrals(&n)?;
		if self.searches_steps(&n) {
			// TI shows the equation alone.
			return match &n {
				MathNode::Call { name, args } if name.eq_ignore_ascii_case("solve") && args.len() == 2 => {
					self.expression(&args[0], s)
				}
				n => Ok(plain_names(n)),
			}
			.map(ControlFlow::Break);
		}
		if let Some(answer) = self.with_unknown_functions(&n, s)? {
			return Ok(ControlFlow::Break(answer));
		}
		if let Some(answer) = self.trigonometric(&n, s)? {
			return Ok(ControlFlow::Break(answer));
		}
		let bounded = matches!(&n, MathNode::Binary { op: BinaryOp::With, rhs, .. }
			if holds(rhs, &|c| matches!(c, MathNode::Binary { op, .. } if is_relation(*op) && *op != BinaryOp::Eq)));
		let n = if bounded {
			n
		} else {
			map_children(&n, |c| self.with_inner_solutions(c, s))?
		};
		if !matches!(&n, MathNode::Binary { op: BinaryOp::With, .. }) {
			let held = bound_names(&n);
			let rows = map_children(&n, |c| self.with_inner_rows(c, &held, s))?;
			if rows != n {
				return self.expression(&rows, s).map(ControlFlow::Break);
			}
		}
		let answer = match self.inequality(&n, s) {
			// solve(g(x)>0,x) of an undefined g stays.
			Err(e) if e.code() == 40 && search::has_inequality(&n) => Some(periodic::unsolved(&n)),
			r => r?,
		};
		if let Some(answer) = answer {
			return Ok(ControlFlow::Break(answer));
		}
		let n = limits::with_cases(&n);
		// with_pieces answers the derivative of a free variable on its own.
		if limits::slope_asked(&n).is_none()
			&& (limits::derivative_of(&n).is_none_or(|(_, x)| self.find(x).is_some()) || self.has_steps(&n))
		{
			match self.checked_slopes(&n, &[], s) {
				Ok(checked) if checked == n => {}
				Ok(checked) => return self.at_points(&checked, s).map(ControlFlow::Break),
				Err(CasError::Unsupported(what)) if what == limits::OPEN_PLACE => {
					return Ok(ControlFlow::Break(plain_names(&n)));
				}
				Err(e) => return Err(e),
			}
		}
		let n = self.checked_sums(&n, s)?;
		let n = self.checked_integrals(&n, s);
		let n = self.checked_limits(&n, s, true)?;
		self.in_radians(&n, s)
	}

	/// The answer to `n` where the value at a single point counts: the variables of its commands are gone.
	fn at_points(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let held = self.points.as_mut().map(std::mem::take);
		let answer = self.engine_answer(n, s);
		self.points = held;
		answer
	}

	/// `n` with its zeros and solve calls of trigonometric functions answered: dim(zeros(sin(x),x)|0≤x≤9). The engine
	/// has no condition inside an entry.
	fn with_inner_solutions(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		if let Some(answer) = self.trigonometric(n, s)? {
			return Ok(answer);
		}
		match n {
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				..
			} if self.asks_for_angles(lhs) => self.engine_answer(n, s),
			_ => map_children(n, |c| self.with_inner_solutions(c, s)),
		}
	}

	/// `n` with its zeros( ) answered, but for the ones with a variable of a command around them (`held`): to the engine
	/// a row is a list, and it adds {9} to {-2,2}.
	fn with_inner_rows(&mut self, n: &MathNode, held: &[String], s: &DisplaySettings) -> Result<MathNode, CasError> {
		match n {
			MathNode::Binary { op: BinaryOp::With, .. } => Ok(n.clone()),
			n if zeros_of_system(n) => self.expression(n, s),
			MathNode::Call { name, .. } if ["zeros", "czeros"].contains(&name.to_lowercase().as_str()) => {
				let inside = holds(n, &|c| matches!(c, MathNode::Symbol(v) if held.contains(&name_key(v))));
				if inside || !self.assumed.is_empty() {
					return Ok(n.clone());
				}
				match self.expression(n, s) {
					Ok(list @ MathNode::List(_)) => Ok(list),
					Err(e) if e.code() == 180 => Err(e),
					_ => Ok(n.clone()),
				}
			}
			_ => {
				let held = [held, &bound_names(n)].concat();
				map_children(n, |c| self.with_inner_rows(c, &held, s))
			}
		}
	}

	/// g(2) after g(x):=d(f(x),x): the body is answered with its variable free, then 2 goes in.
	fn with_free_bodies(&mut self, n: &MathNode, s: &DisplaySettings, root: bool) -> Result<MathNode, CasError> {
		let n = map_children(n, |c| self.with_free_bodies(c, s, false))?;
		let MathNode::Call { name, args } = &n else {
			return Ok(n);
		};
		let Some(Definition::Function { params, body }) = self.find(name) else {
			return Ok(n);
		};
		if params.len() != args.len()
			|| root && args.iter().all(|a| matches!(a, MathNode::Symbol(_)))
			|| !binds(body, params)
			|| holds(body, &|c| self.breaks_somewhere(c))
		{
			return Ok(n);
		}
		let (params, body) = (params.clone(), body.clone());
		let (free, names) = own_parameters(&params);
		match self.inlined(|me| me.engine_answer(&with_arguments(&body, &params, &names), s)) {
			Err(e) if matches!(e.code(), 180 | 670) => Err(e),
			Ok(r) if !binds(&r, &free) => Ok(with_arguments(&r, &free, args)),
			_ => Ok(n),
		}
	}

	/// `n` with every stored value and function body in.
	pub(super) fn with_definitions(&self, n: &MathNode, depth: u32) -> MathNode {
		self.defined(n, depth, &mut Opened::of(n))
	}

	/// Whether the answer to `n` lists solutions, of which some can be missing.
	pub(super) fn asks_for_solutions(&self, n: &MathNode) -> bool {
		const COMMANDS: [&str; 8] = [
			"solve",
			"zeros",
			"csolve",
			"czeros",
			"polyroots",
			"cpolyroots",
			"fmin",
			"fmax",
		];
		holds(
			&self.with_definitions(n, DEPTH),
			&|c| matches!(c, MathNode::Call { name, .. } if COMMANDS.contains(&name.to_lowercase().as_str())),
		)
	}

	/// The same, but for a value of `x`.
	pub(super) fn with_definitions_but(&self, n: &MathNode, depth: u32, x: &str) -> MathNode {
		let mut opened = Opened::of(n);
		opened.enter(x, 0);
		self.defined(n, depth, &mut opened)
	}

	/// The height of what goes in for a name or a call.
	fn height_of(&self, n: &MathNode) -> usize {
		let (name, args) = match n {
			MathNode::Symbol(name) => (name, [].as_slice()),
			MathNode::Call { name, args } => (name, args.as_slice()),
			_ => return 0,
		};
		let own = match self.find(name) {
			Some(Definition::Value(v) | Definition::Function { body: v, .. }) => height(v),
			_ => 0,
		};
		own + args.iter().map(height).max().unwrap_or(0)
	}

	fn defined(&self, n: &MathNode, depth: u32, opened: &mut Opened) -> MathNode {
		let n = map_children(n, |c| Ok(self.defined(c, depth, opened))).unwrap_or_else(|_| n.clone());
		let (MathNode::Symbol(name) | MathNode::Call { name, .. }) = &n else {
			return n;
		};
		if depth == 0 || self.find(name).is_none() || !opened.enter(name, self.height_of(&n)) {
			return n;
		}
		let known = match &n {
			MathNode::Symbol(v) => match self.find(v) {
				Some(Definition::Value(value)) => Some(value.clone()),
				_ => None,
			},
			MathNode::Call { name, args } => match self.find(name) {
				Some(Definition::Function { params, body }) if params.len() == args.len() => {
					with_free_arguments(&working_body(body), params, args)
				}
				_ => None,
			},
			_ => None,
		};
		let n = known.map_or(n, |k| self.defined(&k, depth - 1, opened));
		opened.leave();
		n
	}

	/// `n` with the calls of user functions whose body holds a sum or an integral replaced by that body. Outside
	/// Radian mode those with an angle in them too, and the stored values with one.
	fn written_out(&self, n: &MathNode, angle: AngleMode, opened: &mut Opened) -> MathNode {
		let n = map_children(n, |c| Ok(self.written_out(c, angle, opened))).unwrap_or_else(|_| n.clone());
		match &n {
			MathNode::Symbol(v) if angle != AngleMode::Radian => match self.find(v) {
				Some(Definition::Value(value)) if holds(value, &angular) => value.clone(),
				_ => n,
			},
			MathNode::Call { name, args } => match self.find(name) {
				Some(Definition::Function { params, body })
					if opened.names.len() < DEPTH as usize
						&& params.len() == args.len()
						&& self.to_write_out(body, angle, &mut Vec::new())
						&& opened.enter(name, self.height_of(&n)) =>
				{
					let body = working_body(body);
					let mut put = with_free_arguments(&body, params, args);
					if put.is_none() && holds(&body, &|c| self.breaks_somewhere(c)) {
						// A derivative at a place: d(floor(x),x)|x=2.
						let values: Vec<_> = args.iter().map(|a| self.recall(a)).collect();
						if let Some(calls) = for_each_element(name, &values) {
							opened.leave();
							return self.written_out(&calls, angle, opened);
						}
						let (_, names) = own_parameters(params);
						let places = (names.iter().zip(args))
							.map(|(name, a)| MathNode::binary(BinaryOp::Eq, name.clone(), a.clone()))
							.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
						let body = with_arguments(&body, params, &names);
						put = places.map(|places| MathNode::binary(BinaryOp::With, body, places));
					}
					let written = put.map(|body| self.written_out(&body, angle, opened));
					opened.leave();
					written.unwrap_or(n)
				}
				_ => n,
			},
			_ => n,
		}
	}

	/// Whether `body`, or a function that it calls, has such a part. Each function is asked once: one that calls itself
	/// three times has 3^16 calls sixteen levels down.
	fn to_write_out(&self, body: &MathNode, angle: AngleMode, asked: &mut Vec<String>) -> bool {
		let (mut found, mut calls) = (false, Vec::new());
		visit(body, &mut |c| {
			found = found
				|| sum_or_integral(c)
				|| zeros_of_system(c)
				|| self.breaks_somewhere(c)
				|| angle != AngleMode::Radian && angular(c);
			if let MathNode::Call { name, .. } = c {
				calls.push(name_key(name));
			}
		});
		found
			|| calls.into_iter().any(|name| {
				if asked.contains(&name) {
					return false;
				}
				let Some(Definition::Function { body, .. }) = self.find(&name) else {
					return false;
				};
				asked.push(name);
				self.to_write_out(body, angle, asked)
			})
	}

	/// In Degree mode the integrals, limits and series of `n` are answered in radians; in Gradian mode, which the
	/// engine does not have, the whole entry.
	fn in_radians(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<ControlFlow<MathNode, MathNode>, CasError> {
		match s.angle {
			AngleMode::Radian => Ok(ControlFlow::Continue(n.clone())),
			AngleMode::Gradian => Ok(ControlFlow::Break(self.through_radians(n, s)?)),
			AngleMode::Degree if calculus(n) || self.leaves_the_reals(n, s) => {
				Ok(ControlFlow::Break(self.through_radians(n, s)?))
			}
			AngleMode::Degree => Ok(ControlFlow::Continue(self.parts_through_radians(n, s)?)),
		}
	}

	/// Whether a number in `n` may be complex: the engine's degree mode has the angle of ln(1+𝒊) in degrees, and
	/// sinh(1+𝒊) with cos(1°).
	fn leaves_the_reals(&self, n: &MathNode, s: &DisplaySettings) -> bool {
		let leaves = |c: &MathNode| match c {
			MathNode::Call { name, args } => {
				let lower = name.to_lowercase();
				let inverse = ["sin", "cos", "sec", "csc", "cosh", "tanh", "sech", "coth"]
					.iter()
					.any(|f| matches!(lower.strip_prefix(f), Some("\u{F005}" | "⁻¹")));
				// cos⁻¹(cos(x)) is real.
				inverse && !args.iter().any(|a| holds(a, &angular))
					|| name == nspire_math::SQRT
					|| ["ln", "log", "root"].contains(&lower.as_str())
			}
			MathNode::Binary {
				op: BinaryOp::Pow, rhs, ..
			} => !matches!(rhs.as_ref(), MathNode::Number(nspire_math::Number::Integer(_))),
			_ => false,
		};
		s.complex != ComplexFormat::Real && {
			let n = self.with_definitions(n, DEPTH);
			has_imaginary(&n) || holds(&n, &leaves)
		}
	}

	/// TI has no functions of complex numbers in degrees and gradians: ln(−3), ℯ^(𝒊*π) and sin(1+𝒊) are a domain error.
	/// Roots, powers, angle(1+𝒊) and (2∠30) have their value.
	pub(super) fn check_angle_unit(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<(), CasError> {
		if s.angle == AngleMode::Radian {
			return Ok(());
		}
		let n = self.with_definitions(n, DEPTH);
		self.check_functions(&n, s)
	}

	fn check_functions(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<(), CasError> {
		const SOLVERS: [&str; 6] = ["solve", "zeros", "csolve", "czeros", "nsolve", "desolve"];
		let mut parts = Vec::new();
		match n {
			MathNode::Call { name, .. } if SOLVERS.contains(&name.to_lowercase().as_str()) => return Ok(()),
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} => {
				let mut conds = Vec::new();
				split_and(rhs, &mut conds);
				let mut body = lhs.as_ref().clone();
				for c in conds {
					if let MathNode::Binary {
						op: BinaryOp::Eq,
						lhs: x,
						rhs: value,
					} = c
						&& let MathNode::Symbol(x) = x.as_ref()
						&& !calculus(&body)
						&& !matches!(top_call(&body).as_deref(), Some("\u{F008}" | "derivative" | "d"))
					{
						body = with_arguments(&body, std::slice::from_ref(x), std::slice::from_ref(value));
					}
				}
				return self.check_functions(&body, s);
			}
			_ => drop(map_children(n, |c| {
				parts.push(c.clone());
				Ok(c.clone())
			})),
		}
		for part in &parts {
			self.check_functions(part, s)?;
		}
		let allowed: &dyn Fn(f64) -> bool = match n {
			MathNode::Binary {
				op: BinaryOp::Pow, rhs, ..
			} => {
				return if self.in_domain(rhs, &|_| true, s) {
					Ok(())
				} else {
					Err(CasError::ti(260))
				};
			}
			MathNode::Call { name, .. } => {
				let lower = name.to_lowercase().replace("⁻¹", "\u{F005}");
				match lower.as_str() {
					"ln" | "log" => &|x| x >= 0.0,
					"sin\u{F005}" | "cos\u{F005}" | "tanh\u{F005}" => &|x| x.abs() <= 1.0,
					"sec\u{F005}" | "csc\u{F005}" | "coth\u{F005}" => &|x| x.abs() >= 1.0,
					"cosh\u{F005}" => &|x| x >= 1.0,
					"sech\u{F005}" => &|x| (0.0..=1.0).contains(&x),
					"exp" | "sin" | "cos" | "tan" | "sec" | "csc" | "cot" | "sinh" | "cosh" | "tanh" | "sech"
					| "csch" | "coth" | "tan\u{F005}" | "cot\u{F005}" | "sinh\u{F005}" | "csch\u{F005}" => &|_| true,
					_ => return Ok(()),
				}
			}
			_ => return Ok(()),
		};
		if parts.iter().all(|a| self.in_domain(a, allowed, s)) {
			Ok(())
		} else {
			Err(CasError::ti(260))
		}
	}

	/// Whether `n` is a real number that is `allowed`, as far as it is known: letters count as positive numbers.
	fn in_domain(&mut self, n: &MathNode, allowed: &dyn Fn(f64) -> bool, s: &DisplaySettings) -> bool {
		if let MathNode::List(items) = n {
			return items.iter().all(|i| self.in_domain(i, allowed, s));
		}
		let letters = free_names(n);
		if letters.is_empty()
			&& let Some(x) = self.number(n, s)
		{
			return allowed(x);
		}
		if !has_imaginary(n) && (!letters.is_empty() || s.complex == ComplexFormat::Real) {
			return true;
		}
		match self.complex_number(&at_samples(n, &letters, &|_| false), s) {
			Some((re, im)) if im.abs() <= 1e-11 * re.abs().max(1e-300) => !letters.is_empty() || allowed(re),
			Some(_) => false,
			None => true,
		}
	}

	/// The value of `n` in decimals.
	fn complex_number(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<(f64, f64)> {
		let n = to_radians(n, &half_turn(s.angle));
		let radian = DisplaySettings {
			angle: AngleMode::Radian,
			complex: ComplexFormat::Rectangular,
			..*s
		};
		let code = Translator::new(&radian).expr(&n).ok()?;
		let tree = self
			.giac(&format!("[re(evalf({code})),im(evalf({code}))]"), &radian)
			.ok()?;
		match self.read_tree(&tree, &radian)? {
			MathNode::List(parts) if parts.len() == 2 => {
				Some((self.number(&parts[0], &radian)?, self.number(&parts[1], &radian)?))
			}
			_ => None,
		}
	}

	fn parts_through_radians(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		match n {
			// The body of a constraint is answered under its assumptions.
			MathNode::Binary {
				op: BinaryOp::With,
				rhs,
				..
			} if holds(
				rhs,
				&|c| matches!(c, MathNode::Binary { op, .. } if is_relation(*op) && *op != BinaryOp::Eq),
			) =>
			{
				Ok(n.clone())
			}
			_ if calculus(n) => self.through_radians(n, s),
			_ => map_children(n, |c| self.parts_through_radians(c, s)),
		}
	}

	fn through_radians(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let mut radian = *s;
		radian.angle = AngleMode::Radian;
		let unit = half_turn(s.angle);
		let mut answer = self.engine_answer(&to_radians(n, &unit), &radian)?;
		// Giac 1.9 leaves π/(2*π)^2 in it.
		let open = |c: &MathNode| {
			matches!(c, MathNode::Binary { op: BinaryOp::Pow, lhs, .. }
				if matches!(lhs.as_ref(), MathNode::Prefix { .. } | MathNode::Binary { op: BinaryOp::Mul, .. })
					&& holds(lhs, &|c| *c == MathNode::Constant(Constant::Pi)))
		};
		if holds(&answer, &open) {
			// (−π^3)^2 is π^6.
			fn whole(n: &MathNode) -> MathNode {
				let n = map_children(n, |c| Ok(whole(c))).unwrap_or_else(|_| n.clone());
				if let MathNode::Binary {
					op: BinaryOp::Pow,
					lhs,
					rhs,
				} = &n
					&& let MathNode::Prefix { op: PrefixOp::Neg, arg } = lhs.as_ref()
					&& let MathNode::Binary {
						op: BinaryOp::Pow,
						lhs: pi,
						rhs: k,
					} = arg.as_ref()
					&& **pi == MathNode::Constant(Constant::Pi)
					&& **rhs == MathNode::int(2)
				{
					let twice = MathNode::binary(BinaryOp::Mul, MathNode::int(2), k.as_ref().clone());
					return MathNode::binary(BinaryOp::Pow, pi.as_ref().clone(), twice);
				}
				n
			}
			answer = self.engine_answer_unchecked(&self.split_powers(&whole(&answer)), &radian)?;
		}
		self.in_units(&answer, &unit, &radian)
	}

	/// An answer in radians, with its angles in units of which `half_turn` make π.
	pub(super) fn in_units(
		&mut self,
		n: &MathNode,
		half_turn: &MathNode,
		radian: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		if !holds(n, &angular) {
			return Ok(n.clone());
		}
		let mut inverse = false;
		let turned = self.turned(n, half_turn, radian, &mut inverse)?;
		if !inverse {
			return Ok(turned);
		}
		// The factor of an inverse function goes into the terms: the engine sees names it does not know.
		let r = self.engine_answer(&held_angular(&turned), radian);
		Ok(r.map_or(turned, |r| released(&r)))
	}

	fn turned(
		&mut self,
		n: &MathNode,
		half_turn: &MathNode,
		radian: &DisplaySettings,
		inverse: &mut bool,
	) -> Result<MathNode, CasError> {
		let n = map_children(n, |c| self.turned(c, half_turn, radian, inverse))?;
		let MathNode::Call { name, args } = &n else {
			return Ok(n);
		};
		Ok(match (angle_use(name), args.as_slice()) {
			(Some(AngleUse::Argument), [arg]) => {
				let code = format!(
					"normal({})",
					Translator::new(radian).expr(&MathNode::binary(
						BinaryOp::Mul,
						arg.clone(),
						per_pi(half_turn.clone())
					))?
				);
				let tree = self.giac(&code, radian)?;
				let arg = self
					.read_tree(&tree, radian)
					.ok_or_else(|| CasError::Unsupported("an angle".into()))?;
				MathNode::call(name, vec![whole_coefficients(arg)])
			}
			(Some(AngleUse::Result), _) => {
				*inverse = true;
				MathNode::binary(
					BinaryOp::Mul,
					MathNode::binary(BinaryOp::Div, MathNode::Constant(Constant::Pi), half_turn.clone()),
					n,
				)
			}
			_ => n,
		})
	}
}

/// `n` with fractions for its letters, below 0 where they are `negative`.
fn at_samples(n: &MathNode, letters: &[String], negative: &dyn Fn(usize) -> bool) -> MathNode {
	let sample = |i: usize| {
		let size = MathNode::binary(BinaryOp::Div, MathNode::int(5 + 2 * i as u64), MathNode::int(7));
		if negative(i) {
			MathNode::prefix(PrefixOp::Neg, size)
		} else {
			size
		}
	};
	let samples: Vec<_> = (0..letters.len()).map(sample).collect();
	with_arguments(n, letters, &samples)
}

/// What makes π in the angle unit.
pub(super) fn half_turn(angle: AngleMode) -> MathNode {
	match angle {
		AngleMode::Radian => MathNode::Constant(Constant::Pi),
		AngleMode::Degree => MathNode::int(180),
		AngleMode::Gradian => MathNode::int(200),
	}
}

/// Where a function has an angle.
pub(super) enum AngleUse {
	Argument,
	Result,
}

pub(super) fn angle_use(name: &str) -> Option<AngleUse> {
	let lower = name.to_lowercase();
	let circular = |n: &str| matches!(n, "sin" | "cos" | "tan" | "sec" | "csc" | "cot");
	let base = lower
		.strip_suffix('\u{F005}')
		.or_else(|| lower.strip_suffix("⁻¹"))
		.or_else(|| lower.strip_prefix("arc"));
	if circular(&lower) {
		Some(AngleUse::Argument)
	} else if lower == "angle" || base.is_some_and(circular) {
		Some(AngleUse::Result)
	} else {
		None
	}
}

/// Whether the value of `n` itself changes with the angle mode.
pub(super) fn angular(n: &MathNode) -> bool {
	match n {
		MathNode::Call { name, .. } => angle_use(name).is_some(),
		MathNode::Postfix { op, .. } => is_angle_mark(*op),
		MathNode::Binary { op, .. } => *op == BinaryOp::Angle,
		MathNode::Dms { .. } => true,
		_ => false,
	}
}

fn is_angle_mark(op: PostfixOp) -> bool {
	matches!(op, PostfixOp::Degree | PostfixOp::Radian | PostfixOp::Gradian)
}

/// `n` for the engine in radians, with the same value.
pub(super) fn to_radians(n: &MathNode, half_turn: &MathNode) -> MathNode {
	let n = map_children(n, |c| Ok(to_radians(c, half_turn))).unwrap_or_else(|_| n.clone());
	let mul = |a: MathNode, b: MathNode| MathNode::binary(BinaryOp::Mul, a, b);
	let radians = |a: &MathNode| {
		let turned = mul(a.clone(), MathNode::Constant(Constant::Pi));
		MathNode::binary(BinaryOp::Div, turned, half_turn.clone())
	};
	let units = |a: &MathNode| mul(a.clone(), per_pi(half_turn.clone()));
	match &n {
		MathNode::Call { name, args } => match (angle_use(name), args.as_slice()) {
			(Some(AngleUse::Argument), [a]) => MathNode::call(name, vec![radians(a)]),
			(Some(AngleUse::Result), _) => units(&n),
			_ => n,
		},
		MathNode::Postfix { op, .. } if is_angle_mark(*op) => units(&n),
		MathNode::Dms { .. } => units(&n),
		MathNode::Binary {
			op: BinaryOp::Angle,
			lhs,
			rhs,
		} => MathNode::binary(BinaryOp::Angle, lhs.as_ref().clone(), radians(rhs)),
		_ => n,
	}
}

fn per_pi(half_turn: MathNode) -> MathNode {
	MathNode::binary(BinaryOp::Div, half_turn, MathNode::Constant(Constant::Pi))
}

/// 2.4999999999998*x as 2.5*x, and 1.*x as x.
fn whole_coefficients(n: MathNode) -> MathNode {
	let n = map_children(&n, |c| Ok(whole_coefficients(c.clone()))).unwrap_or(n);
	let rounded = |d: &nspire_math::Decimal| format!("{:.12e}", d.to_f64()).parse::<f64>().unwrap_or(f64::NAN);
	match n {
		MathNode::Number(nspire_math::Number::Float(d)) => commands::float(rounded(&d)),
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} if matches!(lhs.as_ref(), MathNode::Number(nspire_math::Number::Float(d)) if rounded(d) == 1.0) => *rhs,
		other => other,
	}
}

fn held_angular(n: &MathNode) -> MathNode {
	let n = map_children(n, |c| Ok(held_angular(c))).unwrap_or_else(|_| n.clone());
	match n {
		MathNode::Call { name, args } if angle_use(&name).is_some() => MathNode::call(&format!("{name}{HELD}"), args),
		other => other,
	}
}

fn released(n: &MathNode) -> MathNode {
	let n = map_children(n, |c| Ok(released(c))).unwrap_or_else(|_| n.clone());
	match n {
		MathNode::Call { name, args } => MathNode::call(name.trim_end_matches(HELD), args),
		other => other,
	}
}

pub(super) fn holds(n: &MathNode, test: &dyn Fn(&MathNode) -> bool) -> bool {
	let mut found = false;
	visit(n, &mut |c| found = found || test(c));
	found
}

fn sum_or_integral(n: &MathNode) -> bool {
	matches!(n, MathNode::Call { name, args } if args.len() >= 2 && (sums::sum_or_product(name).is_some() || is_integral(name)))
}

pub(super) fn is_integral(name: &str) -> bool {
	name == nspire_math::INTEGRAL || name.eq_ignore_ascii_case("integral")
}

/// Names for the parameters of a function that stay free: a value may be stored in the plain ones. The answer keeps
/// them, so the mark stands in front.
fn own_parameters(params: &[String]) -> (Vec<String>, Vec<MathNode>) {
	let free: Vec<_> = params.iter().map(|p| format!("{HELD}{p}")).collect();
	let names = free.iter().cloned().map(MathNode::Symbol).collect();
	(free, names)
}

/// `f({1,2},x)` as `{f(1,x),f(2,x)}`.
fn for_each_element(name: &str, args: &[MathNode]) -> Option<MathNode> {
	let lists = args.iter().filter_map(|a| match a {
		MathNode::List(items) => Some(items.len()),
		_ => None,
	});
	let size = lists.reduce(usize::min)?;
	let at = |a: &MathNode, i: usize| match a {
		MathNode::List(items) => items[i].clone(),
		a => a.clone(),
	};
	let calls = (0..size).map(|i| MathNode::call(name, args.iter().map(|a| at(a, i)).collect()));
	Some(MathNode::List(calls.collect()))
}

/// The variables of the command `n`: the k of seq(k^2,k,1,3).
fn bound_names(n: &MathNode) -> Vec<String> {
	match n {
		MathNode::Call { name, args } => {
			let variables = args.iter().skip(1).take(variable_arguments(name));
			variables.flat_map(free_names).collect()
		}
		_ => Vec::new(),
	}
}

fn zeros_of_system(n: &MathNode) -> bool {
	matches!(n, MathNode::Call { name, args } if matches!(name.to_lowercase().as_str(), "zeros" | "czeros")
		&& matches!(args.as_slice(), [_, MathNode::List(_)]))
}

fn plain_names(n: &MathNode) -> MathNode {
	match n {
		MathNode::Symbol(v) => MathNode::sym(v.trim_matches(HELD)),
		n => map_children(n, |c| Ok(plain_names(c))).unwrap_or_else(|_| n.clone()),
	}
}

/// Whether a derivative, limit, integral or sum in `body` runs over one of the names.
fn binds(body: &MathNode, names: &[String]) -> bool {
	holds(body, &|c| {
		let MathNode::Call { name, args } = c else { return false };
		let over = |v: &MathNode| matches!(v, MathNode::Symbol(v) if names.iter().any(|p| name_key(p) == name_key(v)));
		(name == nspire_math::DERIVATIVE
			|| sum_or_integral(c)
			|| matches!(
				name.to_lowercase().as_str(),
				"derivative" | "diff" | "limit" | "lim" | "series" | "taylor"
			))
			&& args.get(1).is_some_and(over)
	})
}

/// The commands that the engine answers wrong in its degree mode.
fn calculus(n: &MathNode) -> bool {
	matches!(n, MathNode::Call { name, .. } if is_integral(name)
		|| ["limit", "lim", "series", "taylor", "dominantterm", "arclen", "desolve", "tcollect"]
			.contains(&name.to_lowercase().as_str()))
}

/// The body of a function with its arguments in. A variable of Σ or ∫ in the body is not the same name in an
/// argument; `None` when an argument that is not a name would become such a variable.
pub(super) fn with_free_arguments(body: &MathNode, params: &[String], args: &[MathNode]) -> Option<MathNode> {
	let mut bound = Vec::new();
	visit(body, &mut |c| {
		if let MathNode::Call { name, args } = c {
			for a in args.iter().skip(1).take(variable_arguments(name)) {
				if let MathNode::Symbol(v) = a {
					bound.push(name_key(v));
				}
			}
		}
	});
	let is_param = |v: &str| params.iter().any(|p| name_key(p) == v);
	if params
		.iter()
		.zip(args)
		.any(|(p, a)| !matches!(a, MathNode::Symbol(_)) && bound.contains(&name_key(p)))
	{
		return None;
	}
	let taken: Vec<String> = args.iter().flat_map(free_names).collect();
	let body = bound
		.iter()
		.filter(|v| !is_param(v) && taken.contains(v))
		.fold(body.clone(), |body, v| {
			substitute(&body, v, &MathNode::Symbol(format!("{v}{HELD}")))
		});
	Some(with_arguments(&body, params, args))
}
