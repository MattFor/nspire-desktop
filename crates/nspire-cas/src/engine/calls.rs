//! Functions, sequences and sums whose body has a command of our own (`string`, `binomPdf`, `▶Base16`, …). The engine
//! does not know these commands, so the body runs here, once for each value of its counter or its arguments.

use super::*;
use std::sync::atomic::Ordering;

/// Whether `n` puts the list of a command into its expression: `x^2+x|x=zeros(x^2-t,x)`.
fn puts_a_list(n: &MathNode) -> bool {
	matches!(n, MathNode::Binary { op: BinaryOp::With, rhs, .. }
		if calculus::holds(rhs, &|c| matches!(c, MathNode::Call { name, .. } if commands::answers_list(name))))
}

impl GiacCas {
	/// Whether `n`, or a function that it calls, has a command of our own or a conversion in it.
	pub(super) fn calls_own(&self, n: &MathNode) -> bool {
		self.reaches_part(n, &|c| match c {
			MathNode::Binary {
				op: BinaryOp::Convert, ..
			} => true,
			MathNode::Call { name, .. } => commands::is_own(&name.to_lowercase()),
			_ => false,
		})
	}

	/// Whether `n`, or a function that it calls, has such a part.
	fn reaches_part(&self, n: &MathNode, test: &dyn Fn(&MathNode) -> bool) -> bool {
		let (mut found, mut seen, mut pending) = (false, Vec::new(), vec![n]);
		while let Some(n) = pending.pop() {
			visit(n, &mut |c| {
				found = found || test(c);
				if let MathNode::Call { name, .. } = c
					&& let Some(Definition::Function { body, .. }) = self.find(name)
					&& !seen.contains(&name_key(name))
				{
					seen.push(name_key(name));
					pending.push(body);
				}
			});
		}
		found
	}

	/// Whether [`Self::own_body`] opens a function with this body for its sums, integrals and solutions.
	fn opens_for_names(&self, params: &[String], body: &MathNode) -> bool {
		// solve(x^2=t,x)|x>0: the engine takes the condition for one on the answer.
		self.runs_over_stored(body, params) || calculus::holds(body, &|c| solves_under_conditions(c) || puts_a_list(c))
	}

	/// The body of a call to a user function with a command of our own in it, its arguments put in.
	pub(super) fn own_body(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let MathNode::Call { name, args } = n else {
			return Ok(None);
		};
		let Some(Definition::Function { params, body }) = self.find(name) else {
			return Ok(None);
		};
		// sin(M) in the body is the function of the matrix.
		let matrix = args.iter().any(|a| match a {
			MathNode::Matrix(_) => true,
			MathNode::Symbol(a) => matches!(self.find(a), Some(Definition::Value(MathNode::Matrix(_)))),
			_ => false,
		});
		if params.len() != args.len() || !(matrix || self.calls_own(body) || self.opens_for_names(params, body)) {
			return Ok(None);
		}
		let params = params.clone();
		let body = own_places(&working_body(&read_texts(body)), &|v| self.is_taken(v, &params));
		if !needs_engine(n) {
			let place = self.random.place();
			let fast = evaluate(n, &self.env(), s).is_ok();
			self.random.back(place);
			if fast {
				return Ok(None);
			}
		}
		// By value: in a recursion the expression of an argument would grow with each call.
		let args = args
			.iter()
			.map(|a| self.expression(a, s))
			.collect::<Result<Vec<_>, _>>()?;
		// solve takes no list for t: the entry stays as typed.
		let lists = (params.iter().zip(&args)).filter(|(_, a)| matches!(a, MathNode::List(_) | MathNode::Matrix(_)));
		let lists: Vec<String> = lists.map(|(p, _)| name_key(p)).collect();
		let asked = |c: &MathNode| solves_under_conditions(c) && free_names(c).iter().any(|v| lists.contains(v));
		if !lists.is_empty() && calculus::holds(&body, &asked) {
			return Err(CasError::Unsupported("engine result: solutions for a list".into()));
		}
		Ok(with_free_arguments(&body, &params, &args))
	}

	/// What `f` gives while the variable `key` has no value.
	pub(super) fn set_aside<T>(&mut self, key: &str, s: &DisplaySettings, f: impl FnOnce(&mut Self) -> T) -> T {
		let at = self.vars.iter().position(|(k, _)| k == key);
		let value = self.swap(key, None, s);
		let r = f(self);
		if let (Some(at), Some(value)) = (at, value) {
			self.swap(key, Some(value), s);
			// Back to its place among the variables.
			let last = self.vars.pop();
			self.vars.splice(at..at, last);
		}
		r
	}

	/// `n` with our own commands in its parts worked out. The variable of `∫`, `solve` and the like has no value in
	/// the body, also when one is stored; a body that has no value without it (`normPdf(x,0,1)`) stays as it is.
	pub(super) fn with_parts(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let MathNode::Call { name, args } = n else {
			return map_children(n, |c| self.pre_evaluate(c, s));
		};
		let vars = args.iter().skip(1).take(variable_arguments(name));
		let vars: Vec<String> = vars.flat_map(free_names).collect();
		let opens = |c: &MathNode| match c {
			MathNode::Call { name, .. } => {
				matches!(self.find(name), Some(Definition::Function { params, body }) if self.opens_for_names(params, body))
			}
			_ => false,
		};
		if vars.is_empty() || !self.calls_own(&args[0]) && !self.reaches_part(&args[0], &opens) {
			return map_children(n, |c| self.pre_evaluate(c, s));
		}
		let mut held = Vec::new();
		for v in &vars {
			if let Some(at) = self.vars.iter().position(|(k, _)| k == v)
				&& let Some(value) = self.swap(v, None, s)
			{
				held.push((at, v, value));
			}
		}
		let body = self.pre_evaluate(&args[0], s);
		for (at, v, value) in held.into_iter().rev() {
			self.swap(v, Some(value), s);
			// Back to its place among the variables.
			let last = self.vars.pop();
			self.vars.splice(at..at, last);
		}
		let open = matches!(&body, Err(e) if e.code() == 1060);
		let mut parts = vec![if open { args[0].clone() } else { body? }];
		for a in &args[1..] {
			parts.push(self.pre_evaluate(a, s)?);
		}
		// The engine has no antiderivative of a command that it does not know.
		if open && parts.len() == 4 && (name == nspire_math::INTEGRAL || name.eq_ignore_ascii_case("integral")) {
			let decimal = MathNode::call("nInt", parts);
			return Ok(self.integral(&decimal, s)?.unwrap_or(decimal));
		}
		let own = own_places(&MathNode::call(name, parts), &|v| self.is_taken(v, &[]));
		self.slopes_first(&own, s)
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
		if !known || !self.calls_own(body) && !self.reaches_part(body, &|c| self.breaks_somewhere(c)) {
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
