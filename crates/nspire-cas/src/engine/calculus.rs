//! Calculus entries before the engine sees them: user functions written out, sums and integrals checked, and the
//! engine kept in radians, the only unit in which it integrates and takes limits right.

use super::*;

/// Function bodies are written out this deep at most.
pub(super) const DEPTH: u32 = 16;

/// The functions and variables whose definition goes in. One that calls itself stays a call, and there is an end to
/// those that call others many times.
#[derive(Default)]
struct Opened {
	names: Vec<String>,
	count: usize,
}

impl Opened {
	fn enter(&mut self, name: &str) -> bool {
		let name = name_key(name);
		if self.count >= 500 || self.names.contains(&name) {
			return false;
		}
		self.count += 1;
		self.names.push(name);
		true
	}

	fn leave(&mut self) {
		self.names.pop();
	}
}

impl GiacCas {
	/// The answer to `n`, or `n` in a form that the engine answers right.
	pub(super) fn prepared(
		&mut self,
		n: &MathNode,
		s: &DisplaySettings,
	) -> Result<ControlFlow<MathNode, MathNode>, CasError> {
		let n = self.with_free_bodies(&unresolved::constant_expansions(n), s, true)?;
		let n = self.written_out(&n, s.angle, &mut Opened::default());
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
		if let Some(answer) = self.inequality(&n, s)? {
			return Ok(ControlFlow::Break(answer));
		}
		let n = limits::with_cases(&n);
		let n = self.checked_sums(&n, s)?;
		let n = self.checked_integrals(&n, s);
		let n = self.checked_limits(&n, s, true)?;
		self.in_radians(&n, s)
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
		{
			return Ok(n);
		}
		let (params, body) = (params.clone(), body.clone());
		// Not the plain names: a value may be stored in them.
		let free: Vec<MathNode> = params.iter().map(|p| MathNode::Symbol(format!("{p}{HELD}"))).collect();
		match self.inlined(|me| me.engine_answer(&with_arguments(&body, &params, &free), s)) {
			Err(e) if matches!(e.code(), 180 | 670) => Err(e),
			Ok(r) if !binds(&r, &params) => Ok(with_arguments(&r, &params, args)),
			_ => Ok(n),
		}
	}

	/// `n` with every stored value and function body in.
	pub(super) fn with_definitions(&self, n: &MathNode, depth: u32) -> MathNode {
		self.defined(n, depth, &mut Opened::default())
	}

	fn defined(&self, n: &MathNode, depth: u32, opened: &mut Opened) -> MathNode {
		let n = map_children(n, |c| Ok(self.defined(c, depth, opened))).unwrap_or_else(|_| n.clone());
		let (MathNode::Symbol(name) | MathNode::Call { name, .. }) = &n else {
			return n;
		};
		if depth == 0 || self.find(name).is_none() || !opened.enter(name) {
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
						&& opened.enter(name) =>
				{
					let body = with_free_arguments(&working_body(body), params, args);
					let written = body.map(|body| self.written_out(&body, angle, opened));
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
			found = found || sum_or_integral(c) || angle != AngleMode::Radian && angular(c);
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
			AngleMode::Degree if calculus(n) => Ok(ControlFlow::Break(self.through_radians(n, s)?)),
			AngleMode::Degree => Ok(ControlFlow::Continue(self.parts_through_radians(n, s)?)),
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
		let answer = self.engine_answer(&to_radians(n, &unit), &radian)?;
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
