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
		// t(k) is tangentLine(k^2,k,1).
		let name = |a: &MathNode| matches!(a, MathNode::Symbol(v) if self.find(v).is_none());
		let lines = params
			.iter()
			.zip(args)
			.any(|(p, a)| !name(a) && calculus::holds(body, &|c| is_line_over(c, p)));
		if params.len() != args.len()
			|| !(lines || matrix || self.calls_own(body) || self.opens_for_names(params, body))
		{
			return Ok(None);
		}
		let params = params.clone();
		if lines {
			let body = body.clone();
			return self.with_arguments_in_answers(&body, &params, args, s).map(Some);
		}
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

	/// The body of a function with an operation over a parameter, such as tangentLine(x^2,x,1): its answer comes first,
	/// then the arguments go in.
	fn with_arguments_in_answers(
		&mut self,
		body: &MathNode,
		params: &[String],
		args: &[MathNode],
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let own = |p: &String| format!("{p}\u{F8FE}");
		let mut n = (params.iter()).fold(body.clone(), |n, p| with_value(&n, p, &MathNode::Symbol(own(p))));
		for p in params {
			n = self.with_inner_operations(&n, p, s)?.unwrap_or(n);
		}
		for p in params {
			n = with_value(&n, p, &MathNode::Symbol(own(p)));
		}
		for (p, a) in params.iter().zip(args) {
			n = substitute(&n, &own(p), &self.expression(a, s)?);
		}
		Ok(n)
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
		if !known {
			return Ok(None);
		}
		if let Some(body) = self.with_inner_operations(body, var, s)? {
			let mut args = args.clone();
			args[0] = body;
			return self.expression(&MathNode::call(name, args), s).map(Some);
		}
		if !self.calls_own(body)
			&& !calculus::holds(body, &|c| has_own_variable(c, var))
			&& !self.reaches_part(body, &|c| line_place(c).is_some() || self.breaks_somewhere(c))
		{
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

	/// `body` with the answer of each operation over the counter `var` that gives a function of it, such as
	/// taylor(ℯ^(x),x,2): the values of the counter go in there. `None` where there is none.
	fn with_inner_operations(
		&mut self,
		body: &MathNode,
		var: &str,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		if !calculus::holds(body, &|c| is_operation_over(c, var)) {
			return Ok(None);
		}
		if !is_operation_over(body, var) {
			let mut changed = false;
			let n = map_children(body, |c| {
				let new = self.with_inner_operations(c, var, s)?;
				changed |= new.is_some();
				Ok(new.unwrap_or_else(|| c.clone()))
			})?;
			return Ok(changed.then_some(n));
		}
		// A stored x is another x.
		let free = if self.find(var).is_some() {
			format!("{var}{HELD}")
		} else {
			var.to_string()
		};
		let r = self.expression(&substitute(body, var, &MathNode::Symbol(free.clone())), s)?;
		let r = substitute(&r, &free, &MathNode::sym(var));
		// d(f(x),x,2) of an undefined function stays.
		Ok(Some(r).filter(|r| !calculus::holds(r, &|c| is_operation_over(c, var))))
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
			let mut n = with_value(body, var, v);
			// tangentLine(x^2,x,x) is tangentLine(x^2,x,2) at 2.
			if let Some(answered) = self.with_inner_operations(&n, var, s)? {
				n = with_value(&answered, var, v);
			}
			self.expression(&n, s)
		};
		values.iter().map(value).collect()
	}
}

/// Whether `n` is `var`, or `var=2` as the place in nDerivative.
fn is_variable(n: &MathNode, var: &str) -> bool {
	match n {
		MathNode::Symbol(v) => nspire_math::same_name(v, var),
		MathNode::Binary {
			op: BinaryOp::Eq, lhs, ..
		} => matches!(lhs.as_ref(), MathNode::Symbol(v) if nspire_math::same_name(v, var)),
		_ => false,
	}
}

/// The place of the variable in an operation such as tangentLine(x^2,x,1), which the engine cannot do with a number
/// there.
fn line_place(n: &MathNode) -> Option<usize> {
	let MathNode::Call { name, .. } = n else { return None };
	match name.to_lowercase().as_str() {
		"tangentline" | "normalline" | "completesquare" | "dominantterm" | "impdif" => Some(1),
		"polyquotient" | "polyremainder" => Some(2),
		_ => None,
	}
}

/// Whether `n` is such an operation over `var`.
fn is_line_over(n: &MathNode, var: &str) -> bool {
	matches!((n, line_place(n)), (MathNode::Call { args, .. }, Some(k)) if args.get(k).is_some_and(|a| is_variable(a, var)))
}

/// The conditions of `f|x=5 and a>0`; none for another entry.
fn conditions(n: &MathNode) -> Vec<&MathNode> {
	let mut conds = Vec::new();
	if let MathNode::Binary {
		op: BinaryOp::With,
		rhs,
		..
	} = n
	{
		split_and(rhs, &mut conds);
	}
	conds
}

/// Whether `n` is an operation over `var` whose answer is a function of `var`: its other arguments are free of it.
/// x^2|x=5 is one too: 25, whatever the value of the counter.
fn is_operation_over(n: &MathNode, var: &str) -> bool {
	let conds = conditions(n);
	let free = |c: &&MathNode| !matches!(c, MathNode::Binary { rhs, .. } if free_names(rhs).contains(&name_key(var)));
	if conds.iter().any(|c| is_variable(c, var)) {
		return conds.iter().all(free);
	}
	let MathNode::Call { name, args } = n else { return false };
	let place = match (name.to_lowercase().as_str(), args.len()) {
		("d" | "derivative" | nspire_math::DERIVATIVE, 2 | 3) => 1,
		("integral" | nspire_math::INTEGRAL, 2 | 3) => 1,
		("taylor" | "series" | "tangentline" | "normalline" | "completesquare" | "dominantterm" | "centraldiff", _) => {
			1
		}
		("impdif", _) => 1,
		("polyquotient" | "polyremainder", _) => 2,
		_ => return false,
	};
	matches!(args.get(place), Some(MathNode::Symbol(v)) if nspire_math::same_name(v, var))
		&& !args[place + 1..].iter().any(|a| free_names(a).contains(&name_key(var)))
}

/// Whether `n` is an operation over a variable `var` of its own: the values of a counter with this name are for its
/// bounds alone.
fn has_own_variable(n: &MathNode, var: &str) -> bool {
	if conditions(n).iter().any(|c| is_variable(c, var)) {
		return true;
	}
	let MathNode::Call { name, args } = n else { return false };
	let own = match (name.to_lowercase().as_str(), args.len()) {
		("integral" | nspire_math::INTEGRAL | "σ" | "sumseq" | "π" | "prodseq", 4) => true,
		(name, 4) if name == SUM || name == PRODUCT => true,
		("d" | "derivative" | nspire_math::DERIVATIVE, 3) => true,
		(
			"solve" | "csolve" | "nsolve" | "zeros" | "czeros" | "fmin" | "fmax" | "domain" | "nderivative"
			| "tangentline" | "normalline" | "taylor",
			_,
		) => true,
		_ => false,
	};
	own && args.get(1).is_some_and(|a| is_variable(a, var))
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
			let vars = match name.to_lowercase().as_str() {
				"polyquotient" | "polyremainder" => 2,
				_ => variable_arguments(name),
			};
			let hidden = args.iter().skip(1).take(vars).any(|a| is_variable(a, var));
			let args = args.iter().enumerate();
			let args = args.map(|(i, a)| match a {
				MathNode::Binary { op, lhs, rhs } if hidden && i > 0 && i <= vars => {
					MathNode::binary(*op, lhs.as_ref().clone(), put(rhs))
				}
				a if hidden && i <= vars => a.clone(),
				a => put(a),
			});
			MathNode::call(name, args.collect())
		}
		// x^2|x=2*x is x^2|x=6 for the value 3.
		MathNode::Binary { op, lhs, .. } if conditions(body).iter().any(|c| is_variable(c, var)) => {
			let conds = conditions(body).into_iter().map(|c| match c {
				MathNode::Binary { op, lhs, rhs } if is_variable(c, var) => {
					MathNode::binary(*op, lhs.as_ref().clone(), put(rhs))
				}
				c => c.clone(),
			});
			let conds = conds.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
			conds.map_or(body.clone(), |c| MathNode::binary(*op, lhs.as_ref().clone(), c))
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
