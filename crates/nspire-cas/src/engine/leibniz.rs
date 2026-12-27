//! The slope of an integral by its bounds: d(∫(sin(t^2),t,0,x),x) is sin(x^2), with no closed form of the integral.

use super::calculus::{holds, is_integral, with_free_arguments};
use super::*;

/// ∫(f,t,from,to), with a `t` that nothing outside has.
struct Integral {
	f: MathNode,
	t: String,
	from: MathNode,
	to: MathNode,
}

impl Integral {
	fn of(n: &MathNode, x: &str) -> Option<Self> {
		let MathNode::Call { name, args } = n else { return None };
		let [f, MathNode::Symbol(t), from, to] = args.as_slice() else {
			return None;
		};
		if !is_integral(name) {
			return None;
		}
		let (mut f, mut own) = (f.clone(), t.clone());
		if name_key(t) == name_key(x) {
			own.push(HELD);
			f = substitute(&f, t, &MathNode::sym(&own));
		}
		Some(Integral {
			f,
			t: own,
			from: from.clone(),
			to: to.clone(),
		})
	}

	fn with(&self, x: &str, value: &MathNode) -> Self {
		let put = |n: &MathNode| substitute(n, x, value);
		Integral {
			f: put(&self.f),
			t: self.t.clone(),
			from: put(&self.from),
			to: put(&self.to),
		}
	}

	/// ∫ or nInt of `f` between these bounds.
	fn of_function(&self, name: &str, f: &MathNode) -> MathNode {
		let args = vec![f.clone(), MathNode::sym(&self.t), self.from.clone(), self.to.clone()];
		MathNode::call(name, args)
	}
}

/// Whether `n` is the derivative of something with a definite integral in it.
pub(super) fn slope_of_definite(n: &MathNode) -> bool {
	let definite = |c: &MathNode| matches!(c, MathNode::Call { name, args } if is_integral(name) && args.len() == 4);
	limits::derivative_of(n).is_some_and(|(body, _)| holds(body, &definite))
}

fn of_x(n: &MathNode, x: &str) -> bool {
	free_names(n).contains(&name_key(x))
}

fn derivative(f: MathNode, x: &str, order: u32) -> MathNode {
	let mut args = vec![f, MathNode::sym(x)];
	match order {
		0 => return args.swap_remove(0),
		1 => {}
		k => args.push(MathNode::int(u64::from(k))),
	}
	MathNode::call(nspire_math::DERIVATIVE, args)
}

fn at_place(n: MathNode, x: &str, place: &MathNode) -> MathNode {
	let there = MathNode::binary(BinaryOp::Eq, MathNode::sym(x), place.clone());
	MathNode::binary(BinaryOp::With, n, there)
}

/// Whether `n` has the engine's error function in it, which TI does not have.
pub(super) fn has_erf(n: &MathNode) -> bool {
	mentions_call(n, "erf") || mentions_call(n, "erfc")
}

/// Whether an answer still has an integral in it.
fn is_open(n: &MathNode) -> bool {
	let integral = |c: &MathNode| matches!(c, MathNode::Call { name, .. } if is_integral(name.trim_end_matches(HELD)));
	has_erf(n) || holds(n, &integral)
}

impl GiacCas {
	/// `n` with the derivatives of integrals in it worked out. `at` holds the values of the conditions around it: a
	/// derivative at a place is its value there.
	pub(super) fn slopes_of_integrals(
		&mut self,
		n: &MathNode,
		at: &[(String, MathNode)],
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		if !holds(n, &|c| {
			limits::derivative_of(c).is_some() || limits::slope_asked(c).is_some()
		}) {
			return Ok(n.clone());
		}
		if let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = n
		{
			let mut conds = Vec::new();
			split_and(rhs, &mut conds);
			let values = conds.iter().filter_map(|c| condition(c));
			let mut all: Vec<_> = values
				.map(|(v, value)| {
					let put = at.iter().fold(value.clone(), |n, (k, value)| substitute(&n, k, value));
					(name_key(v), put)
				})
				.collect();
			all.extend_from_slice(at);
			return Ok(match self.slopes_of_integrals(lhs, &all, s)? {
				undef @ MathNode::Constant(Constant::Undef) => undef,
				left => MathNode::binary(BinaryOp::With, left, rhs.as_ref().clone()),
			});
		}
		if let Some(slope) = self.slope_of_integral(n, at, s)? {
			return Ok(slope);
		}
		if let Some(line) = self.line_of_integral(n, s)? {
			return Ok(line);
		}
		// The variable of a call has no place in it.
		let own: Vec<String> = match n {
			MathNode::Call { name, args } => (args.iter().skip(1))
				.take(variable_arguments(name))
				.flat_map(free_names)
				.collect(),
			_ => Vec::new(),
		};
		let at: Vec<_> = at.iter().filter(|(v, _)| !own.contains(v)).cloned().collect();
		map_children(n, |c| self.slopes_of_integrals(c, &at, s))
	}

	/// `n`, the derivative of an integral or of something with integrals in it, without that derivative. `None` where
	/// the engine has it from closed forms, and where the rule does not hold.
	fn slope_of_integral(
		&mut self,
		n: &MathNode,
		at: &[(String, MathNode)],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let (Some((body, x)), MathNode::Call { args, .. }) = (limits::derivative_of(n), n) else {
			return Ok(None);
		};
		let order = match args.get(2) {
			None => 1,
			Some(MathNode::Number(nspire_math::Number::Integer(k))) => match u32::try_from(k) {
				Ok(k @ 1..) => k,
				_ => return Ok(None),
			},
			_ => return Ok(None),
		};
		let body = self.recall(body);
		// d(∫(f(x),x),x) is f(x), also where the integral has no closed form.
		if let MathNode::Call { name, args } = &body
			&& let [f, MathNode::Symbol(v)] = args.as_slice()
			&& is_integral(name)
			&& name_key(v) == name_key(x)
		{
			return Ok(Some(derivative(f.clone(), x, order - 1)));
		}
		if !slope_of_definite(&derivative(body.clone(), x, 1)) || called_program(&body, &self.vars).is_some() {
			return Ok(None);
		}
		let place = at.iter().find(|(v, _)| *v == name_key(x)).map(|(_, value)| value);
		let place = place.filter(|p| self.number(p, s).is_some_and(f64::is_finite));
		let first = place.filter(|_| order == 1);
		let slope = match Integral::of(&body, x) {
			Some(whole) => self.slope_by_bounds(&whole, x, first, s)?,
			None => self.slope_beside(&body, x, first, s)?,
		};
		match slope {
			Some(slope) if order > 1 => {
				let whole = derivative(body, x, 1);
				if place.is_some()
					&& self.slope_of_integral(&whole, at, s)? == Some(MathNode::Constant(Constant::Undef))
				{
					return Ok(Some(MathNode::Constant(Constant::Undef)));
				}
				let next = derivative(integrals::released(&slope), x, order - 1);
				self.slopes_of_integrals(&next, at, s).map(Some)
			}
			slope => Ok(slope),
		}
	}

	/// The slope of an integral along `x`: f at each bound times the slope of that bound, and the integral of the slope
	/// of f. With a `place` for x it is the value there.
	fn slope_by_bounds(
		&mut self,
		whole: &Integral,
		x: &str,
		place: Option<&MathNode>,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let inside = of_x(&whole.f, x);
		if !inside && !of_x(&whole.from, x) && !of_x(&whole.to, x) {
			return Ok(None);
		}
		if self.has_no_value(whole, x, place, s)? {
			return Ok(Some(MathNode::Constant(Constant::Undef)));
		}
		for end in [&whole.from, &whole.to] {
			let Some(up) = sums::infinite(end) else { continue };
			match self.fades(&whole.f, &whole.t, up, s) {
				Some(true) => {}
				Some(false) => return Ok(Some(MathNode::Constant(Constant::Undef))),
				// ∫(sin(t),t,x,∞) has no value either.
				None => {
					let own = self.expression(&whole.of_function(nspire_math::INTEGRAL, &whole.f), s);
					return Ok(own.ok().filter(|own| *own == MathNode::Constant(Constant::Undef)));
				}
			}
		}
		let along_t = derivative(whole.f.clone(), &whole.t, 1);
		let breaks = self.breaks_somewhere(&along_t);
		if breaks && (inside || place.is_none() && self.has_steps(&along_t)) {
			return Ok(None);
		}
		if inside {
			// A closed form has a closed slope.
			let closed = self.expression(&whole.of_function(nspire_math::INTEGRAL, &whole.f), s);
			match closed {
				Err(e) if e.code() == 180 => return Err(e),
				Ok(r) if !is_open(&r) => return Ok(None),
				_ => {}
			}
		}
		let mut sum: Option<MathNode> = None;
		for (end, op) in [(&whole.to, BinaryOp::Add), (&whole.from, BinaryOp::Sub)] {
			if !of_x(end, x) {
				continue;
			}
			let mut slope = self.expression(&derivative(end.clone(), x, 1), s)?;
			let Some(mut f) = with_free_arguments(&whole.f, std::slice::from_ref(&whole.t), std::slice::from_ref(end))
			else {
				return Ok(None);
			};
			if breaks && let Some(place) = place {
				// Where f jumps at the bound the integral has a corner.
				let end = self.expression(&substitute(end, x, place), s)?;
				let to = vec![whole.f.clone(), MathNode::sym(&whole.t), end];
				slope = self.expression(&at_place(slope, x, place), s)?;
				if slope != MathNode::int(0) {
					f = self.expression(&MathNode::call("limit", to), s)?;
					if f == MathNode::Constant(Constant::Undef) {
						return Ok(Some(f));
					}
				}
			}
			if slope == MathNode::int(0) {
				continue;
			}
			let mut term = MathNode::binary(BinaryOp::Mul, slope, f);
			if breaks && place.is_none() {
				term = self.without_jumps(&term, x, s)?;
			}
			sum = Some(match sum {
				Some(sum) => MathNode::binary(op, sum, term),
				None if op == BinaryOp::Sub => MathNode::negate(term),
				None => term,
			});
		}
		if inside {
			let f = self.expression(&derivative(whole.f.clone(), x, 1), s)?;
			let beside = |part: MathNode| match &sum {
				Some(sum) => MathNode::binary(BinaryOp::Add, sum.clone(), part),
				None => part,
			};
			if !self.is_slope(whole, &beside(whole.of_function("nInt", &f)), x, s) {
				return Ok(None);
			}
			let mut part = whole.of_function(nspire_math::INTEGRAL, &f);
			if place.is_none() {
				part = integrals::held(&self.expression(&part, s)?);
			}
			sum = Some(beside(part));
		}
		let sum = sum.unwrap_or(MathNode::int(0));
		let Some(place) = place else { return Ok(Some(sum)) };
		Ok(match self.value_at(sum, x, place, s)? {
			// sin(t)/t has a limit at 0, but no value.
			Some(MathNode::Constant(Constant::Undef)) if !breaks => None,
			value => value,
		})
	}

	fn value_at(
		&mut self,
		n: MathNode,
		x: &str,
		place: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		match self.expression(&at_place(n, x, place), s) {
			Err(e) if e.code() == 180 => Err(e),
			value => Ok(value.ok()),
		}
	}

	/// Whether an integral grows without bound for every x, or at the place.
	fn has_no_value(
		&mut self,
		whole: &Integral,
		x: &str,
		place: Option<&MathNode>,
		s: &DisplaySettings,
	) -> Result<bool, CasError> {
		let there = place.map(|p| whole.with(x, p));
		let known = there.as_ref().unwrap_or(whole);
		if self.is_partly_not_real(&known.of_function(nspire_math::INTEGRAL, &known.f), s) {
			return Err(CasError::ti(800));
		}
		let grows = self.divergence_for_all(&known.f, &known.t, &known.from, &known.to, s);
		Ok(grows.is_some())
	}

	/// Whether `f` goes to 0 so fast at ∞ or −∞ that its integral up to there has a value, or grows so that it has none.
	fn fades(&self, f: &MathNode, t: &str, up: bool, s: &DisplaySettings) -> Option<bool> {
		let g = nspire_math::eval::compile(f, t, &self.env(), s.angle).ok()?;
		let at = |k: i32| {
			[1.0, 1.3, 1.7, 2.3, 3.1, 4.7, 7.9].map(|t| {
				let t = t * 10_f64.powi(k);
				g.eval(if up { t } else { -t }) * t
			})
		};
		let size = |k: i32| at(k).into_iter().fold(0.0, |a: f64, v| a.max(v.abs()));
		let known = (2..10).flat_map(at).all(|v| !v.is_nan());
		let near = (2..5).map(size).fold(0.0, f64::max);
		if known && (7..10).all(|k| size(k) <= 0.02 * near.min(1e300)) {
			return Some(true);
		}
		let far: Vec<f64> = (6..10).flat_map(at).collect();
		let one_sign = far.iter().all(|v| *v > 0.0) || far.iter().all(|v| *v < 0.0);
		(known && one_sign && far.windows(2).all(|w| w[1].abs() >= w[0].abs())).then_some(false)
	}

	/// Whether `slope` is that of the integral in numbers: the rule for the slope of f asks more of f than that its
	/// integral has a value.
	fn is_slope(&self, whole: &Integral, slope: &MathNode, x: &str, s: &DisplaySettings) -> bool {
		const NUMBERS: [f64; 6] = [0.73, 1.31, 0.37, -0.58, -1.14, 1.72];
		let own = whole.of_function("nInt", &whole.f);
		let mut names = free_names(&own);
		names.sort();
		names.dedup();
		names.retain(|v| self.find(v).is_none());
		let before = self.warnings.borrow().clone();
		let value = |n: &MathNode, j: usize, step: f64| {
			let put = names.iter().enumerate().fold(n.clone(), |n, (k, v)| {
				let step = if *v == name_key(x) { step } else { 0.0 };
				substitute(&n, v, &commands::float(NUMBERS[(j + k) % NUMBERS.len()] + step))
			});
			match evaluate(&put, &self.env(), s) {
				Ok(v @ Value::Number(_)) => self.number(&v.to_node(), s).filter(|v| v.is_finite()),
				_ => None,
			}
		};
		let mut met = 0;
		for j in 0..NUMBERS.len() {
			const H: f64 = 1e-3;
			let steps = [H, -H, 2.0 * H, -2.0 * H].map(|h| value(&own, j, h));
			let (Some(v), [Some(a), Some(b), Some(c), Some(d)]) = (value(slope, j, 0.0), steps) else {
				continue;
			};
			let along = (8.0 * (a - b) - (c - d)) / (12.0 * H);
			if (along - v).abs() > 1e-5 * (1.0 + v.abs()) {
				met = 0;
				break;
			}
			met += 1;
			if met == 3 {
				break;
			}
		}
		self.warnings.replace(before);
		met > 1
	}

	/// The slope of something with integrals in it, as x*∫(sin(t^2),t,0,x): the engine gets a function without a value
	/// for each that has no closed form, and at a place for all.
	fn slope_beside(
		&mut self,
		body: &MathNode,
		x: &str,
		place: Option<&MathNode>,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let mut found: Vec<MathNode> = Vec::new();
		integrals_over(body, x, &mut found);
		let mut parts = Vec::new();
		for n in found {
			let Some(whole) = Integral::of(&n, x) else { continue };
			if self.has_no_value(&whole, x, place, s)? {
				return Ok(Some(MathNode::Constant(Constant::Undef)));
			}
			let own = match place {
				Some(place) => self.value_at(n.clone(), x, place, s)?,
				None => match self.expression(&n, s) {
					Err(e) if e.code() == 180 => return Err(e),
					Ok(closed) if !is_open(&closed) => continue,
					open => open.ok(),
				},
			};
			let Some(own) = own else { return Ok(None) };
			let Some(slope) = self.slope_by_bounds(&whole, x, place, s)? else {
				return Ok(None);
			};
			if slope == MathNode::Constant(Constant::Undef) {
				return Ok(Some(slope));
			}
			parts.push((format!("{HELD}s{}", parts.len()), n, own, slope));
		}
		if parts.is_empty() {
			return Ok(None);
		}
		let call = |name: &str| MathNode::call(name, vec![MathNode::sym(x)]);
		let body = (parts.iter()).fold(body.clone(), |b, (name, n, ..)| pieces::replaced(&b, n, &call(name)));
		let mut answer = self.expression(&derivative(body, x, 1), s)?;
		for (name, _, _, slope) in &parts {
			answer = pieces::replaced(&answer, &derivative(call(name), x, 1), slope);
		}
		if holds(&answer, &|c| {
			limits::derivative_of(c)
				.is_some_and(|(f, _)| parts.iter().any(|(name, ..)| holds(f, &|c| *c == call(name))))
		}) {
			return Ok(None);
		}
		if place.is_none() {
			answer = self.expression(&answer, s)?;
		}
		for (name, _, own, _) in &parts {
			// The engine need not try to integrate them again.
			answer = pieces::replaced(&answer, &call(name), &integrals::held(own));
		}
		match place {
			Some(place) => self.value_at(answer, x, place, s),
			None => Ok(Some(answer)),
		}
	}

	/// The line at a place of a curve with an integral in it, as that of the curve's own tangent there.
	fn line_of_integral(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let (MathNode::Call { name, args }, Some((f, x, place))) = (n, limits::slope_asked(n)) else {
			return Ok(None);
		};
		let (f, slope) = (self.recall(f), derivative(self.recall(f), x, 1));
		if !slope_of_definite(&slope) || self.number(place, s).is_none() {
			return Ok(None);
		}
		let value = self.value_at(f, x, place, s)?;
		let Some((value, slope)) = value.zip(self.slope_of_integral(&slope, &[(name_key(x), place.clone())], s)?)
		else {
			return Ok(None);
		};
		let along = MathNode::binary(BinaryOp::Sub, MathNode::sym(x), place.clone());
		let along = MathNode::binary(BinaryOp::Mul, slope, along);
		let mut args = args.clone();
		args[0] = MathNode::binary(BinaryOp::Add, value, along);
		Ok(Some(MathNode::call(name, args)))
	}
}

/// The definite integrals in `n` that change with `x`, the outermost ones.
fn integrals_over(n: &MathNode, x: &str, out: &mut Vec<MathNode>) {
	if Integral::of(n, x).is_some_and(|i| [&i.f, &i.from, &i.to].into_iter().any(|n| of_x(n, x))) {
		if !out.contains(n) {
			out.push(n.clone());
		}
		return;
	}
	let _ = map_children(n, |c| {
		integrals_over(c, x, out);
		Ok(c.clone())
	});
}
