//! Σ and ∏ with a name or ∞ in a bound. The engine's closed form is compared with the sum itself at small bounds: it
//! loses summands that cancel to a constant (Σ(k−(k+1),k,1,n) came out as n) and takes factors for zero that are not.
//! Without a right closed form the entry stays as typed.

use super::calculus::holds;
use super::*;

/// Ends the name of a Σ or ∏ that stays as typed, so the engine takes it for a function it does not know.
pub(crate) const HELD: char = '\u{F8FF}';

/// Whether a sum or product stays in `n`.
fn has_open_sum(n: &MathNode) -> bool {
	holds(
		n,
		&|c| matches!(c, MathNode::Call { name, .. } if sum_or_product(name.trim_end_matches(HELD)).is_some()),
	)
}

/// What the engine makes of one sum.
enum Closed {
	/// Its answer is right.
	Right,
	/// Its answer is wrong, or none TI could show.
	Wrong,
	/// It has none either.
	None,
}

impl GiacCas {
	/// `n` with each Σ and ∏ in a form whose engine answer is right.
	pub(super) fn checked_sums(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let n = &Self::sums_with_values(n);
		let n = map_children(n, |c| self.checked_sums(c, s))?;
		let MathNode::Call { name, args } = &n else {
			return Ok(n);
		};
		if let ("\u{F008}" | "derivative" | "d", [body, MathNode::Symbol(x), order @ ..]) =
			(name.to_lowercase().as_str(), args.as_slice())
			&& let Some(r) = held_derivative(body, x, order)
		{
			return Ok(r);
		}
		let (Some(product), [f, MathNode::Symbol(k), a, b]) = (sum_or_product(name), args.as_slice()) else {
			return Ok(n);
		};
		// To the engine the bounds of a list are one bound: Σ(k,k,1,{2,3}) was {2,7,6}.
		let place = |n: &MathNode| match self.recall(n) {
			MathNode::List(items) => Some(items),
			_ => None,
		};
		let (from, to) = (place(a), place(b));
		if let Some(size) = from.as_ref().or(to.as_ref()).map(Vec::len) {
			if from.iter().chain(&to).any(|l| l.len() != size) {
				return Err(CasError::ti(230));
			}
			let at =
				|list: &Option<Vec<MathNode>>, one: &MathNode, j: usize| list.as_ref().map_or(one, |l| &l[j]).clone();
			let sums = (0..size).map(|j| {
				let args = vec![f.clone(), args[1].clone(), at(&from, a, j), at(&to, b, j)];
				self.checked_sums(&MathNode::call(name, args), s)
			});
			return Ok(MathNode::List(sums.collect::<Result<_, _>>()?));
		}
		// A matrix as a bound: one sum for each element.
		for (i, bound) in [a, b].into_iter().enumerate() {
			if let cells @ MathNode::Matrix(_) = self.recall(bound) {
				return map_children(&cells, |cell| {
					let mut args = args.clone();
					args[2 + i] = cell.clone();
					self.checked_sums(&MathNode::call(name, args), s)
				});
			}
		}
		let symbolic = |b: &MathNode| infinite(b).is_some() || !free_names(&self.recall(b)).is_empty();
		if !symbolic(a) && !symbolic(b) {
			let undefined = self.undefined_term(f, k, a, b, s);
			return Ok(if undefined {
				MathNode::Constant(Constant::Undef)
			} else {
				n
			});
		}
		let call = |f: MathNode| MathNode::call(name, vec![f, args[1].clone(), a.clone(), b.clone()]);
		if let MathNode::List(items) = f {
			let items = items.iter().map(|f| self.checked_sums(&call(f.clone()), s));
			return Ok(MathNode::List(items.collect::<Result<_, _>>()?));
		}
		// A k outside the sum, a stored one too, is another k.
		let own = format!("{k}{HELD}");
		let key = &MathNode::Symbol(own.clone());
		let inner = substitute(f, k, key);
		// The engine divides by the 0 of ∏(k^2-k^2,k,1,n), and so does TI.
		if product && self.engine_answer(&inner, s).is_ok_and(|f| f == MathNode::int(0)) {
			return Ok(MathNode::int(0));
		}
		// ∏(2*k,k,1,n) is 2^n*n!: the engine leaves 2^(n+1)/2.
		if product
			&& infinite(a).or(infinite(b)).is_none()
			&& let MathNode::Binary {
				op: BinaryOp::Mul,
				lhs: c,
				rhs,
			} = f
			&& !free_names(c).contains(&name_key(k))
		{
			let before = MathNode::binary(BinaryOp::Sub, a.clone(), MathNode::int(1));
			let count = MathNode::binary(BinaryOp::Sub, b.clone(), before);
			let rest = self.checked_sums(&call(rhs.as_ref().clone()), s)?;
			let power = MathNode::binary(BinaryOp::Pow, c.as_ref().clone(), count);
			return Ok(MathNode::binary(BinaryOp::Mul, power, rest));
		}
		// ∏(a^k,k,1,n) is a^Σ(k,k,1,n).
		if product
			&& infinite(a).or(infinite(b)).is_none()
			&& let MathNode::Binary {
				op: BinaryOp::Pow,
				lhs: base,
				rhs,
			} = f
			&& !free_names(base).contains(&name_key(k))
		{
			let args = vec![rhs.as_ref().clone(), args[1].clone(), a.clone(), b.clone()];
			let sum = self.engine_answer(&MathNode::call(SUM, args), s)?;
			if !has_open_sum(&sum) {
				return Ok(MathNode::binary(BinaryOp::Pow, base.as_ref().clone(), sum));
			}
		}
		let found = match (infinite(a), infinite(b)) {
			(None, None) => match self.finite_sum(product, &inner, key, a, b, s)? {
				None if product => {
					if let MathNode::Binary {
						op: BinaryOp::Mul,
						lhs,
						rhs,
					} = f
					{
						let left = self.engine_answer(&call(lhs.as_ref().clone()), s)?;
						let right = self.engine_answer(&call(rhs.as_ref().clone()), s)?;
						if !has_open_sum(&left) && !has_open_sum(&right) {
							return Ok(MathNode::binary(BinaryOp::Mul, left, right));
						}
					}
					None
				}
				found => found,
			},
			(None, Some(true)) => self.infinite_sum(product, &inner, key, a, s)?,
			_ => return Ok(n),
		};
		Ok(match found {
			Some(MathNode::Call { args: now, .. }) if now.len() == 4 && now[1] == *key => {
				call(substitute(&now[0], &own, &args[1]))
			}
			Some(closed) => closed,
			None => held(product, &[inner, key.clone(), a.clone(), b.clone()]),
		})
	}

	/// `sum|n=3` with the values in the sum: its closed form may be another there.
	fn sums_with_values(n: &MathNode) -> MathNode {
		let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = n
		else {
			return n.clone();
		};
		let mut conds = Vec::new();
		split_and(rhs, &mut conds);
		let mut bound = Vec::new();
		visit(lhs, &mut |c| {
			if let MathNode::Call { args, .. } = c
				&& let Some(MathNode::Symbol(v)) = args.get(1)
			{
				bound.push(name_key(v));
			}
		});
		let left = conds.iter().fold(lhs.as_ref().clone(), |left, c| match c {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => match lhs.as_ref() {
				MathNode::Symbol(v) if !bound.contains(&name_key(v)) => in_sums(&left, v, rhs),
				_ => left,
			},
			_ => left,
		});
		MathNode::binary(BinaryOp::With, left, rhs.as_ref().clone())
	}

	/// Whether a term of a sum between numbers divides by zero, as in Σ(1/(k-3),k,1,5).
	fn undefined_term(&self, f: &MathNode, k: &str, a: &MathNode, b: &MathNode, s: &DisplaySettings) -> bool {
		let env = self.env();
		let (Some(a), Some(b), Ok(g)) = (
			self.number(a, s),
			self.number(b, s),
			nspire_math::eval::compile(f, k, &env, s.angle),
		) else {
			return false;
		};
		(0..1000u32)
			.map(|i| a + f64::from(i))
			.take_while(|at| *at <= b)
			.filter(|at| !g.eval(*at).is_finite())
			.any(|at| {
				let term = substitute(f, k, &commands::float(at));
				matches!(evaluate(&term, &env, s), Ok(Value::Undef))
			})
	}

	/// A form of the sum of `f` for k from `a` to `b` that the engine answers right.
	fn finite_sum(
		&mut self,
		product: bool,
		f: &MathNode,
		k: &MathNode,
		a: &MathNode,
		b: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let call = |f: MathNode| {
			let name = if product { PRODUCT } else { SUM };
			Some(MathNode::call(name, vec![f, k.clone(), a.clone(), b.clone()]))
		};
		if let Closed::Right = self.closed_form(product, f, k, a, b, s)? {
			return Ok(call(f.clone()));
		}
		let MathNode::Symbol(v) = k else { return Ok(None) };
		let Ok(simple) = self.collected(f, s) else {
			return Ok(None);
		};
		// The marked name comes back as the plain one.
		let simple = substitute(&simple, v.trim_end_matches(HELD), k);
		let one = MathNode::int(1);
		let count = MathNode::binary(
			BinaryOp::Add,
			MathNode::binary(BinaryOp::Sub, b.clone(), a.clone()),
			one.clone(),
		);
		let key = name_key(v);
		if !free_names(&simple).contains(&key) {
			return Ok(Some(match (product, &simple) {
				// TI: ∏(0,k,1,n) is undef.
				(true, c) if *c == MathNode::int(0) => MathNode::Constant(Constant::Undef),
				(true, c) if *c == one => simple,
				(true, _) => constant_power(&simple, count, s),
				(false, _) => MathNode::binary(BinaryOp::Mul, simple, count),
			}));
		}
		if simple != *f
			&& let Closed::Right = self.closed_form(product, &simple, k, a, b, s)?
		{
			return Ok(call(simple));
		}
		if !product {
			return Ok(None);
		}
		// c^(b−a+1)·∏ of what holds k.
		let mut factors = Vec::new();
		quotient_factors(&simple, false, &mut factors);
		let (inner, outer): (Vec<_>, Vec<_>) = factors.into_iter().partition(|(_, f)| free_names(f).contains(&key));
		if outer.is_empty() {
			return Ok(None);
		}
		let join = |parts: Vec<(bool, MathNode)>| {
			parts.into_iter().fold(MathNode::int(1), |acc, (below, f)| {
				MathNode::binary(if below { BinaryOp::Div } else { BinaryOp::Mul }, acc, f)
			})
		};
		let inner = join(inner);
		Ok(match self.closed_form(true, &inner, k, a, b, s)? {
			Closed::Right => call(inner)
				.map(|p| MathNode::binary(BinaryOp::Mul, MathNode::binary(BinaryOp::Pow, join(outer), count), p)),
			_ => None,
		})
	}

	/// The same up to ∞: the engine's own value where the partial sums go there, else the limit of the closed form.
	fn infinite_sum(
		&mut self,
		product: bool,
		f: &MathNode,
		k: &MathNode,
		a: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let infinity = MathNode::Constant(Constant::Infinity);
		let typed = self.closed_form(product, f, k, a, &infinity, s)?;
		if !matches!(typed, Closed::Wrong) {
			let name = if product { PRODUCT } else { SUM };
			return Ok(match typed {
				Closed::Right => Some(MathNode::call(name, vec![f.clone(), k.clone(), a.clone(), infinity])),
				_ => None,
			});
		}
		let name = format!("n{HELD}");
		let end = MathNode::Symbol(name.clone());
		let Some(closed) = self.finite_sum(product, f, k, a, &end, s)? else {
			return Ok(None);
		};
		let mut t = Translator::new(s);
		let code = format!("limit({},{},+infinity)", t.expr(&closed)?, t.expr(&end)?);
		Ok(self
			.giac(&code, s)
			.ok()
			.filter(|r| !tree_mentions(r, &mangle(&name)))
			.and_then(|r| self.read_tree(&r, s)))
	}

	/// The engine's closed form against the sum at small bounds (the partial sums at ∞).
	fn closed_form(
		&mut self,
		product: bool,
		f: &MathNode,
		k: &MathNode,
		a: &MathNode,
		b: &MathNode,
		s: &DisplaySettings,
	) -> Result<Closed, CasError> {
		let mut t = Translator::new(s);
		let own = free_names(k);
		let args = [f, k, a, b].map(|n| t.expr(n));
		let [f_code, k, a, b] = args;
		let (f_code, k, a) = (f_code?, k?, a?);
		let args = format!("{f_code},{k},{a},{}", b?);
		let name = if product { "product" } else { "sum" };
		// The engine's sum takes its variable unevaluated, so it cannot run inside a prelude function.
		let code = format!("su__({name}({args}),{args},{})", u8::from(product));
		let reply = self.giac(&code, s);
		self.purge_unbound(&own);
		let reply = match reply {
			Err(e) if e.code() == 180 => return Err(e),
			Err(_) => return Ok(Closed::Wrong),
			Ok(r) => r,
		};
		let Tree::Vec(_, parts) = reply else {
			return Ok(Closed::Wrong);
		};
		Ok(match parts.as_slice() {
			[Tree::Int(v), r] if *v == 1.into() => match self.read_tree(r, s) {
				Some(r) if !has_imaginary(&r) || has_imaginary(f) || s.complex != ComplexFormat::Real => Closed::Right,
				_ => Closed::Wrong,
			},
			[Tree::Int(v), _] if *v == 2.into() => Closed::None,
			// TI: ∏(9-k,k,1,n) is 0, as it is from n=9 on.
			[_, Tree::Int(r)] if product && *r == 0.into() => {
				match self.giac(&format!("zf__({f_code},{k},{a})"), s)? {
					Tree::Int(v) if v == 1.into() => Closed::Right,
					_ => Closed::Wrong,
				}
			}
			_ => Closed::Wrong,
		})
	}

	/// `f` as one fraction in factors, its terms collected.
	fn collected(&mut self, f: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let code = format!("factor(normal({}))", Translator::new(s).expr(f)?);
		let tree = self.giac(&code, s)?;
		self.read_tree(&tree, s)
			.ok_or_else(|| CasError::Unsupported("a summand".into()))
	}

	/// An engine result as TI writes it; `None` for one TI has no name for.
	pub(super) fn read_tree(&self, t: &Tree, s: &DisplaySettings) -> Option<MathNode> {
		let back = Back {
			settings: s,
			flat_is_vector: false,
			keep_ln: false,
			keep_order: false,
		};
		back.node(t).ok()
	}
}

/// `c^count`; TI writes (−1)^n as cos(n*π) here.
fn constant_power(c: &MathNode, count: MathNode, s: &DisplaySettings) -> MathNode {
	let c = match c {
		MathNode::Prefix { op: PrefixOp::Neg, arg } if s.angle == AngleMode::Radian && free_names(arg).is_empty() => {
			arg
		}
		_ => return MathNode::binary(BinaryOp::Pow, c.clone(), count),
	};
	let half_turns = MathNode::binary(BinaryOp::Mul, count.clone(), MathNode::Constant(Constant::Pi));
	let sign = MathNode::call("cos", vec![half_turns]);
	if **c == MathNode::int(1) {
		return sign;
	}
	MathNode::binary(
		BinaryOp::Mul,
		sign,
		MathNode::binary(BinaryOp::Pow, c.as_ref().clone(), count),
	)
}

/// `n` with a name for each ∞: the engine makes undef of a call with ∞ in it.
pub(super) fn named(n: &MathNode) -> MathNode {
	match n {
		MathNode::Constant(Constant::Infinity) => MathNode::Symbol(format!("∞{HELD}")),
		other => map_children(other, |c| Ok(named(c))).unwrap_or_else(|_| other.clone()),
	}
}

/// The Σ or ∏ as typed, under a name the engine does not know.
fn held(product: bool, args: &[MathNode]) -> MathNode {
	let name = format!("{}{HELD}", if product { PRODUCT } else { SUM });
	MathNode::call(&name, args.iter().map(named).collect())
}

/// Whether `n` is a Σ or ∏ of [`held`].
pub(super) fn is_held(n: &MathNode) -> bool {
	matches!(n, MathNode::Call { name, .. } if name.strip_suffix(HELD).and_then(sum_or_product).is_some())
}

/// `n` with each Σ and ∏ of [`held`] under its own name again.
pub(super) fn released(n: &MathNode) -> MathNode {
	match n {
		MathNode::Symbol(v) if v.strip_suffix(HELD) == Some("∞") => MathNode::Constant(Constant::Infinity),
		MathNode::Call { name, args } => {
			let name = if is_held(n) { name.trim_end_matches(HELD) } else { name };
			MathNode::call(name, args.iter().map(released).collect())
		}
		n => map_children(n, |c| Ok(released(c))).unwrap_or_else(|_| n.clone()),
	}
}

/// `n` with the bounds of each Σ and ∏ worked out: a compiled sum takes whole numbers alone.
pub(super) fn with_bounds(n: &MathNode, s: &DisplaySettings) -> MathNode {
	let inner = map_children(n, |c| Ok(with_bounds(c, s))).unwrap_or_else(|_| n.clone());
	match inner {
		MathNode::Call { name, mut args } if args.len() == 4 && sum_or_product(&name).is_some() => {
			for bound in &mut args[2..] {
				if let Ok(v) = evaluate(bound, &NoEnvironment, s) {
					*bound = v.to_node();
				}
			}
			MathNode::Call { name, args }
		}
		other => other,
	}
}

/// `value` for `v` in each Σ and ∏ of `n`.
fn in_sums(n: &MathNode, v: &str, value: &MathNode) -> MathNode {
	match n {
		MathNode::Call { name, args } if args.len() == 4 && sum_or_product(name).is_some() => substitute(n, v, value),
		other => map_children(other, |c| Ok(in_sums(c, v, value))).unwrap_or_else(|_| other.clone()),
	}
}

/// The derivative of a Σ that stays as typed is the Σ of the derivatives; that of a ∏ stays as typed.
fn held_derivative(body: &MathNode, x: &str, order: &[MathNode]) -> Option<MathNode> {
	let MathNode::Call { name, args } = body else {
		return None;
	};
	let product = sum_or_product(name.strip_suffix(HELD)?)?;
	let [f, k, a, b] = args.as_slice() else { return None };
	let d = |f: &MathNode| {
		let mut args = vec![f.clone(), MathNode::sym(x)];
		args.extend_from_slice(order);
		args
	};
	let bounds = free_names(&MathNode::List(vec![a.clone(), b.clone()]));
	if product || bounds.contains(&x.to_lowercase()) {
		return Some(MathNode::call(&format!("{}{HELD}", nspire_math::DERIVATIVE), d(body)));
	}
	let inner = MathNode::call(nspire_math::DERIVATIVE, d(f));
	Some(MathNode::call(name, vec![inner, k.clone(), a.clone(), b.clone()]))
}

/// Whether a call is a product (`true`) or a sum (`false`) over a variable.
pub(super) fn sum_or_product(name: &str) -> Option<bool> {
	match name.to_lowercase().as_str() {
		"∑" | "σ" | "sumseq" => Some(false),
		"∏" | "π" | "prodseq" => Some(true),
		_ => None,
	}
}

/// ∞ (`true`) or −∞ (`false`).
pub(super) fn infinite(n: &MathNode) -> Option<bool> {
	match n {
		MathNode::Constant(Constant::Infinity) => Some(true),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => infinite(arg).map(|up| !up),
		_ => None,
	}
}
