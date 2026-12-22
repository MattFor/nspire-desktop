//! Functions, sequences and sums whose body has a command of our own (`string`, `binomPdf`, `▶Base16`, …). The engine
//! does not know these commands, so the body runs here, once for each value of its counter or its arguments.

use super::*;
use std::sync::atomic::Ordering;

impl GiacCas {
	/// Whether `n`, or a function that it calls, has a command of our own or a conversion in it.
	fn calls_own(&self, n: &MathNode) -> bool {
		let (mut found, mut seen, mut pending) = (false, Vec::new(), vec![n]);
		while let Some(n) = pending.pop() {
			visit(n, &mut |c| match c {
				MathNode::Binary {
					op: BinaryOp::Convert, ..
				} => found = true,
				MathNode::Call { name, .. } => {
					let key = name_key(name);
					found |= commands::is_own(&name.to_lowercase());
					if let Some(Definition::Function { body, .. }) = self.find(&key)
						&& !seen.contains(&key)
					{
						seen.push(key);
						pending.push(body);
					}
				}
				_ => {}
			});
		}
		found
	}

	/// The body of a call to a user function with a command of our own in it, its arguments put in.
	pub(super) fn own_body(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let MathNode::Call { name, args } = n else {
			return Ok(None);
		};
		let Some(Definition::Function { params, body }) = self.find(name) else {
			return Ok(None);
		};
		if params.len() != args.len() || !self.calls_own(body) {
			return Ok(None);
		}
		let (params, body) = (params.clone(), working_body(&read_texts(body)));
		if !needs_engine(n) {
			let place = self.random.place();
			let fast = evaluate(n, &self.env(), s).is_ok();
			self.random.back(place);
			if fast {
				return Ok(None);
			}
		}
		let args = args
			.iter()
			.map(|a| self.drawn(a.clone(), s))
			.collect::<Result<Vec<_>, _>>()?;
		Ok(with_free_arguments(&body, &params, &args))
	}

	/// The branch that a `when` or a `piecewise` takes. TI leaves the others alone: that ends a recursion, and
	/// `piecewise(eff(5,x),x>0,0)` has a value for −1. `None` while a condition is open.
	pub(super) fn picked(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let MathNode::Call { name, args } = n else {
			return Ok(None);
		};
		let when = name.eq_ignore_ascii_case("when") && (2..=4).contains(&args.len());
		if !(when || name.eq_ignore_ascii_case("piecewise") && args.len() > 1)
			|| self.inlining == 0 && !self.calls_own(n)
		{
			return Ok(None);
		}
		let undef = MathNode::Constant(Constant::Undef);
		if when {
			return Ok(self
				.holds(&args[0], s)?
				.map(|c| args.get(if c { 1 } else { 2 }).cloned().unwrap_or(undef)));
		}
		for part in args.chunks(2) {
			match part {
				[value, condition] => match self.holds(condition, s)? {
					Some(true) => return Ok(Some(value.clone())),
					Some(false) => {}
					None => return Ok(None),
				},
				other => return Ok(other.first().cloned()),
			}
		}
		Ok(Some(undef))
	}

	/// Whether a condition is true or false now.
	fn holds(&mut self, condition: &MathNode, s: &DisplaySettings) -> Result<Option<bool>, CasError> {
		if let Ok(Value::Bool(c)) = evaluate(condition, &self.env(), s) {
			return Ok(Some(c));
		}
		Ok(match self.expression(condition, s)? {
			MathNode::Constant(Constant::True) => Some(true),
			MathNode::Constant(Constant::False) => Some(false),
			_ => None,
		})
	}

	/// `seq`, `Σ`, `∏` and `constructMat` of a body with a command of our own: the body once for each value of the
	/// counter. `None` for another entry, and without a value for a bound.
	pub(super) fn counted(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let MathNode::Call { name, args } = n else {
			return Ok(None);
		};
		let lower = name.to_lowercase();
		let [body, MathNode::Symbol(var), bounds @ ..] = args.as_slice() else {
			return Ok(None);
		};
		let known = matches!(
			(lower.as_str(), bounds.len()),
			("seq", 2 | 3) | (SUM | PRODUCT, 2) | ("constructmat", 3)
		);
		if !known || !self.calls_own(body) {
			return Ok(None);
		}
		let body = &read_texts(body);
		let one = MathNode::int(1);
		if let ("constructmat", [MathNode::Symbol(column), rows, columns]) = (lower.as_str(), bounds) {
			let (Some(rows), Some(columns)) = (
				self.counter(&[one.clone(), rows.clone()], s)?,
				self.counter(&[one, columns.clone()], s)?,
			) else {
				return Ok(None);
			};
			let mut cells = Vec::new();
			for row in &rows {
				cells.push(self.each(&with_value(body, var, row), column, &columns, s)?);
			}
			return Ok(Some(MathNode::Matrix(cells)));
		}
		let Some(values) = self.counter(bounds, s)? else {
			return Ok(None);
		};
		if lower == "seq" {
			let items = self.each(body, var, &values, s)?;
			let nested = items.iter().any(|v| matches!(v, MathNode::List(_)));
			let list = MathNode::List(items);
			return if nested { self.expression(&list, s) } else { Ok(list) }.map(Some);
		}
		let total = |items| {
			MathNode::call(
				if lower == SUM { "sum" } else { "product" },
				vec![MathNode::List(items)],
			)
		};
		if !values.is_empty() {
			let items = self.each(body, var, &values, s)?;
			return self.expression(&total(items), s).map(Some);
		}
		// Bounds the wrong way round: Σ(f,k,5,2) is −(f(3)+f(4)), and ∏ is 1/(f(3)*f(4)).
		let between = [
			MathNode::binary(BinaryOp::Add, bounds[1].clone(), one.clone()),
			MathNode::binary(BinaryOp::Sub, bounds[0].clone(), one.clone()),
		];
		let values = self.counter(&between, s)?.unwrap_or_default();
		if values.is_empty() {
			return Ok(Some(MathNode::int(u64::from(lower == PRODUCT))));
		}
		let total = total(self.each(body, var, &values, s)?);
		let turned = if lower == SUM {
			MathNode::negate(total)
		} else {
			MathNode::binary(BinaryOp::Div, one, total)
		};
		self.expression(&turned, s).map(Some)
	}

	/// The values of a counter with these bounds: from, to and the step.
	fn counter(&self, bounds: &[MathNode], s: &DisplaySettings) -> Result<Option<Vec<MathNode>>, CasError> {
		let k = MathNode::Symbol("\u{1}k".into());
		let args = [&[k.clone(), k], bounds].concat();
		match evaluate(&MathNode::call("seq", args), &self.env(), s) {
			Ok(Value::List(v)) => Ok(Some(v.iter().map(Value::to_node).collect())),
			Err(EvalError::Ti { code, .. }) => Err(CasError::ti(code)),
			_ => Ok(None),
		}
	}

	fn each(
		&mut self,
		body: &MathNode,
		var: &str,
		values: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Vec<MathNode>, CasError> {
		let used = self.inlined;
		let value = |v| {
			if self.brk.flag().load(Ordering::Relaxed) {
				return Err(CasError::ti(180));
			}
			self.inlined = used;
			self.expression(&with_value(body, var, v), s)
		};
		values.iter().map(value).collect()
	}
}

/// `body` with the value of its counter in, but not where a command inside counts with the same name.
fn with_value(body: &MathNode, var: &str, value: &MathNode) -> MathNode {
	let is_var = |n: &MathNode| matches!(n, MathNode::Symbol(v) if nspire_math::same_name(v, var));
	let put = |n: &MathNode| with_value(n, var, value);
	match body {
		n if is_var(n) => value.clone(),
		// These two ask about the name itself.
		MathNode::Call { name, .. } if ["gettype", "getlockinfo"].contains(&name.to_lowercase().as_str()) => {
			body.clone()
		}
		MathNode::Call { name, args } => {
			let vars = variable_arguments(name);
			let hidden = args.iter().skip(1).take(vars).any(is_var);
			let args = args.iter().enumerate();
			let args = args.map(|(i, a)| if hidden && i <= vars { a.clone() } else { put(a) });
			MathNode::call(name, args.collect())
		}
		n => map_children(n, |c| Ok(put(c))).unwrap_or_else(|_| n.clone()),
	}
}

/// `body` with each `expr` of a text written in it read as TI syntax, so that the parameters reach the names in it:
/// `t(n-1)` in `expr("t(n-1)")`.
fn read_texts(body: &MathNode) -> MathNode {
	match body {
		MathNode::Call { name, args } if name.eq_ignore_ascii_case("expr") => match args.as_slice() {
			[MathNode::Str(text)] => match nspire_math::parse(text) {
				Ok(MathNode::Statements(_) | MathNode::Define { .. } | MathNode::Command { .. }) | Err(_) => {
					body.clone()
				}
				Ok(tree) => tree,
			},
			_ => body.clone(),
		},
		other => map_children(other, |c| Ok(read_texts(c))).unwrap_or_else(|_| other.clone()),
	}
}
