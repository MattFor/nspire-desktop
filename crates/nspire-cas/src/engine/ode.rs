//! Differential equations with initial conditions that the engine leaves: TI answers with a relation of x and y.

use super::*;

impl GiacCas {
	/// `deSolve(ode and y(a)=b,x,y)` of the first order, exact after a factor μ(x) or μ(y): ∫μ·N dy = −∫μ·M dx from
	/// the initial point, for M+N*y'=0; and `deSolve(y''=g(y) and y(a)=b and y'(a)=c,x,y)`: ∫dy/√(2∫g dy+c²) = x−a,
	/// with the root negative where y falls. For y''=g(y)*y' the slope is ∫g dy+c.
	pub(super) fn implicit_ode(
		&mut self,
		args: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let [conds, x @ MathNode::Symbol(xv), y @ MathNode::Symbol(yv)] = args else {
			return Ok(None);
		};
		let mut parts = Vec::new();
		split_and(conds, &mut parts);
		let (Some((ode, start)), true) = (parts.split_first(), parts.iter().all(|p| is_equation(p))) else {
			return Ok(None);
		};
		let (first, second) = (format!("{}'", name_key(yv)), format!("{}''", name_key(yv)));
		// y(a)=b or y'(a)=c: the point and the value.
		let given = |name: &str| {
			start.iter().find_map(|p| match p {
				MathNode::Binary { lhs, rhs, .. } => match lhs.as_ref() {
					MathNode::Call { name: n, args } if name_key(n) == name && args.len() == 1 => {
						Some((args[0].clone(), rhs.as_ref().clone()))
					}
					_ => None,
				},
				_ => None,
			})
		};
		let (Some((a, b)), MathNode::Binary { lhs, rhs, .. }) = (given(&name_key(yv)), ode) else {
			return Ok(None);
		};
		let int = |k| MathNode::int(k);
		let bin = MathNode::binary;
		let zero =
			|n: &MathNode| matches!(n, MathNode::Number(nspire_math::Number::Integer(v)) if v.to_string() == "0");
		let at = |f: &MathNode, v: &MathNode, to: &MathNode| match v {
			MathNode::Symbol(v) => substitute(f, v, to),
			_ => f.clone(),
		};
		let integral = |me: &mut Self, f, v: &MathNode, from: &MathNode| -> Result<Option<MathNode>, CasError> {
			let f = me.symbolic(&MathNode::call(nspire_math::INTEGRAL, vec![f, v.clone()]), s)?;
			if mentions_call(&f, nspire_math::INTEGRAL) {
				return Ok(None);
			}
			let start = at(&f, v, from);
			me.symbolic(&bin(BinaryOp::Sub, f, start), s).map(Some)
		};
		if matches!(lhs.as_ref(), MathNode::Symbol(p) if name_key(p) == second) {
			let names = free_names(rhs);
			let Some((a2, c)) = given(&first) else { return Ok(None) };
			if start.len() != 2 || a2 != a || names.contains(&name_key(xv)) {
				return Ok(None);
			}
			if names.contains(&first) {
				let p = MathNode::Symbol("slope_".into());
				let g = bin(BinaryOp::Div, substitute(rhs, &first, &p), p);
				let g = self.symbolic(&g, s)?;
				if free_names(&g).contains(&"slope_".to_owned()) {
					return Ok(None);
				}
				if solve::value_of(&c, s) == Some(0.0) {
					return Ok(Some(bin(BinaryOp::Eq, y.clone(), b)));
				}
				let Some(g) = integral(self, g, y, &b)? else {
					return Ok(None);
				};
				let speed = self.symbolic(&bin(BinaryOp::Add, g, c), s)?;
				let Some(time) = integral(self, bin(BinaryOp::Div, int(1), speed), y, &b)? else {
					return Ok(None);
				};
				let right = self.symbolic(&bin(BinaryOp::Sub, x.clone(), a), s)?;
				return Ok(Some(bin(BinaryOp::Eq, time, right)));
			}
			// From rest y goes where g(b) pushes it; a g without a value there (1/√y at 0) is taken as a push up.
			let falls = match solve::value_of(&c, s) {
				Some(0.0) => match solve::value_of(&at(rhs, y, &b), s) {
					Some(0.0) => return Ok(None),
					push => push.is_some_and(|g| g < 0.0),
				},
				Some(c) => c < 0.0,
				None => return Ok(None),
			};
			let Some(g) = integral(self, rhs.as_ref().clone(), y, &b)? else {
				return Ok(None);
			};
			let square = bin(
				BinaryOp::Add,
				bin(BinaryOp::Mul, int(2), g),
				bin(BinaryOp::Pow, c, int(2)),
			);
			let speed = self.symbolic(&MathNode::call(nspire_math::SQRT, vec![square]), s)?;
			let one = if falls { MathNode::negate(int(1)) } else { int(1) };
			let Some(time) = integral(self, bin(BinaryOp::Div, one, speed), y, &b)? else {
				return Ok(None);
			};
			let right = self.symbolic(&bin(BinaryOp::Sub, x.clone(), a), s)?;
			return Ok(Some(bin(BinaryOp::Eq, time, right)));
		}
		if start.len() != 1 || free_names(ode).contains(&second) {
			return Ok(None);
		}
		// M+N*p, with p for y'.
		let p = MathNode::Symbol("slope_".into());
		let whole = substitute(
			&bin(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
			&first,
			&p,
		);
		let d = |f: &MathNode, v: &MathNode| MathNode::call(nspire_math::DERIVATIVE, vec![f.clone(), v.clone()]);
		let n = self.symbolic(&d(&whole, &p), s)?;
		if free_names(&n).contains(&"slope_".to_owned()) || zero(&n) {
			return Ok(None);
		}
		let m = self.symbolic(&at(&whole, &p, &int(0)), s)?;
		let curl = self.symbolic(&bin(BinaryOp::Sub, d(&m, y), d(&n, x)), s)?;
		// ln μ is ∫(M_y−N_x)/N dx when that is free of y, or −∫(M_y−N_x)/M dy when it is free of x.
		let mut factor = zero(&curl).then(|| int(1));
		for (below, v, other, sign) in [(&n, x, yv, false), (&m, y, xv, true)] {
			if factor.is_some() || zero(below) {
				continue;
			}
			let rate = MathNode::call("tCollect", vec![bin(BinaryOp::Div, curl.clone(), below.clone())]);
			let rate = self.symbolic(&rate, s)?;
			if free_names(&rate).contains(&name_key(other)) {
				continue;
			}
			let log = self.symbolic(&MathNode::call(nspire_math::INTEGRAL, vec![rate, v.clone()]), s)?;
			if !mentions_call(&log, nspire_math::INTEGRAL) {
				let log = if sign { MathNode::negate(log) } else { log };
				factor = Some(bin(BinaryOp::Pow, MathNode::Constant(Constant::E), log));
			}
		}
		let Some(factor) = factor else { return Ok(None) };
		let side = |f: &MathNode| bin(BinaryOp::Mul, factor.clone(), f.clone());
		let left = integral(self, at(&side(&n), x, &a), y, &b)?;
		let right = integral(self, MathNode::negate(side(&m)), x, &a)?;
		Ok(left.zip(right).map(|(l, r)| bin(BinaryOp::Eq, l, r)))
	}
}
