//! `▶` conversions, bases and bitwise operations on TI's 64-bit integers, polar/rectangular functions and
//! `format`.

use super::{Host, exact_integer, float, num_arg};
use crate::error::CasError;
use nspire_math::eval::Value;
use nspire_math::format::{AngleMode, Base, format_float, format_integer};
use nspire_math::{BinaryOp, Constant, MathNode, Number, PostfixOp, PrefixOp, SQRT};
use num_bigint::BigInt;
use num_traits::{ToPrimitive, Zero};

/// TI's 64-bit range: a value modulo 2⁶⁴, read as two's complement.
pub fn wrap64(v: &BigInt) -> i64 {
	let m = BigInt::from(1u8) << 64;
	let mut r: BigInt = v % &m;
	if r < BigInt::zero() {
		r += &m;
	}
	r.to_u64().map_or(0, |u| u as i64)
}

/// `shift(n, k)` on a 64-bit integer: left for positive `k`, arithmetic right for negative `k`.
pub fn shift_bits(n: i64, k: i64) -> i64 {
	match k {
		0 => n,
		k if k >= 64 => 0,
		k if k > 0 => n.wrapping_shl(k as u32),
		k if k <= -64 => {
			if n < 0 {
				-1
			} else {
				0
			}
		}
		k => n >> (-k),
	}
}

/// `rotate(n, k)` on a 64-bit integer: left for positive `k`, right for negative `k`.
pub fn rotate_bits(n: i64, k: i64) -> i64 {
	let k = k.rem_euclid(64) as u32;
	(n as u64).rotate_left(k) as i64
}

/// `▶` conversions; `None` for the targets Giac handles (`▶exp`, `▶sin`, `▶cos`, `▶ln`, `▶logbase`).
pub(crate) fn convert(host: &mut dyn Host, value: &MathNode, target: &MathNode) -> Result<Option<MathNode>, CasError> {
	let name = match target {
		MathNode::Symbol(s) => s.to_lowercase(),
		MathNode::Call { name, .. } => name.to_lowercase(),
		_ => return Err(CasError::ti(40)),
	};
	let angle = host.settings().angle;
	let out = match name.as_str() {
		"decimal" => host.evaluate(&MathNode::call("approx", vec![value.clone()]))?,
		"approxfraction" | "frac" => {
			let tol = match target {
				MathNode::Call { args, .. } if !args.is_empty() => num_arg(host, &args[0])?,
				_ => 5e-14,
			};
			let v = host.concrete(value)?;
			super::map_values(&v, &mut |x| match x {
				Value::Number(n) => Some(approx_fraction(n.to_f64(), tol)),
				_ => None,
			})
			.ok_or_else(|| CasError::ti(210))?
		}
		"base2" | "base10" | "base16" => {
			let v = host.concrete(value)?;
			let base = match name.as_str() {
				"base2" => Base::Binary,
				"base16" => Base::Hex,
				_ => Base::Decimal,
			};
			let mut s = *host.settings();
			s.base = base;
			super::map_values(&v, &mut |x| {
				let i = exact_integer(x)?;
				Some(format_integer(&BigInt::from(wrap64(&i)), &s))
			})
			.ok_or_else(|| CasError::ti(40))?
		}
		"dd" => {
			let degrees = in_degrees(host, value, angle)?;
			map_node(degrees, &mut |d| MathNode::postfix(PostfixOp::Degree, d))
		}
		"dms" => {
			let degrees = in_degrees(host, value, angle)?;
			let v = host.concrete(&degrees)?;
			let s = *host.settings();
			super::map_values(&v, &mut |x| match x {
				Value::Number(n) => Some(dms(n.to_f64(), &s)),
				_ => None,
			})
			.ok_or_else(|| CasError::ti(210))?
		}
		"grad" | "rad" => {
			let (factor, mark) = match (name.as_str(), angle) {
				("grad", AngleMode::Degree) => (ratio(10, 9), PostfixOp::Gradian),
				("grad", AngleMode::Radian) => (per_pi(200), PostfixOp::Gradian),
				("grad", AngleMode::Gradian) => (MathNode::int(1), PostfixOp::Gradian),
				(_, AngleMode::Degree) => (pi_over(180), PostfixOp::Radian),
				(_, AngleMode::Gradian) => (pi_over(200), PostfixOp::Radian),
				_ => (MathNode::int(1), PostfixOp::Radian),
			};
			let v = host.evaluate(&MathNode::binary(BinaryOp::Mul, value.clone(), factor))?;
			map_node(v, &mut |x| MathNode::postfix(mark, x))
		}
		"rect" => rect(host, value)?,
		"polar" => polar(host, value)?,
		"cylind" | "sphere" => vector_form(host, value, name == "sphere")?,
		_ => return Ok(None),
	};
	Ok(Some(out))
}

/// The value converted to degrees, evaluated (exact where possible).
fn in_degrees(host: &mut dyn Host, value: &MathNode, angle: AngleMode) -> Result<MathNode, CasError> {
	if let Some(d) = explicit_degrees(value) {
		return host.evaluate(&d);
	}
	let factor = match angle {
		AngleMode::Degree => MathNode::int(1),
		AngleMode::Radian => MathNode::binary(BinaryOp::Div, MathNode::int(180), MathNode::Constant(Constant::Pi)),
		AngleMode::Gradian => ratio(9, 10),
	};
	host.evaluate(&MathNode::binary(BinaryOp::Mul, value.clone(), factor))
}

/// Degrees written with `°` or as `d°m's"` (whatever the angle mode), as a plain number expression.
fn explicit_degrees(n: &MathNode) -> Option<MathNode> {
	match n {
		MathNode::Postfix {
			op: PostfixOp::Degree,
			arg,
		} => Some(arg.as_ref().clone()),
		MathNode::Dms {
			degrees,
			minutes,
			seconds,
		} => {
			let mut e = MathNode::Number(degrees.clone());
			for (part, div) in [(minutes, 60u64), (seconds, 3600)] {
				if let Some(p) = part {
					e = MathNode::binary(
						BinaryOp::Add,
						e,
						MathNode::binary(BinaryOp::Div, MathNode::Number(p.clone()), MathNode::int(div)),
					);
				}
			}
			Some(e)
		}
		MathNode::List(items) => Some(MathNode::List(
			items.iter().map(explicit_degrees).collect::<Option<_>>()?,
		)),
		_ => None,
	}
}

fn ratio(a: u64, b: u64) -> MathNode {
	MathNode::binary(BinaryOp::Div, MathNode::int(a), MathNode::int(b))
}

fn per_pi(a: u64) -> MathNode {
	MathNode::binary(BinaryOp::Div, MathNode::int(a), MathNode::Constant(Constant::Pi))
}

fn pi_over(b: u64) -> MathNode {
	MathNode::binary(BinaryOp::Div, MathNode::Constant(Constant::Pi), MathNode::int(b))
}

/// Apply `f` to each element of a list (or to the value).
fn map_node(n: MathNode, f: &mut dyn FnMut(MathNode) -> MathNode) -> MathNode {
	match n {
		MathNode::List(items) => MathNode::List(items.into_iter().map(|i| map_node(i, f)).collect()),
		other => f(other),
	}
}

/// Decimal degrees as `d°m's"`, seconds as displayed.
fn dms(deg: f64, s: &nspire_math::format::DisplaySettings) -> MathNode {
	let negative = deg < 0.0;
	let total = deg.abs() * 3600.0;
	let total = (total * 1e8).round() / 1e8;
	let d = (total / 3600.0).floor();
	let m = ((total - d * 3600.0) / 60.0).floor();
	let sec = total - d * 3600.0 - m * 60.0;
	let int = |x: f64| Number::Integer(num_bigint::BigUint::from(x as u64));
	let node = if m == 0.0 && sec.abs() < 1e-9 {
		MathNode::postfix(PostfixOp::Degree, MathNode::Number(int(d)))
	} else {
		let seconds = match format_float(sec, s) {
			MathNode::Number(n) if sec.abs() >= 1e-9 => Some(n),
			_ => None,
		};
		MathNode::Dms {
			degrees: int(d),
			minutes: Some(int(m)),
			seconds,
		}
	};
	if negative { MathNode::negate(node) } else { node }
}

/// The first continued-fraction convergent of the 14 digits of `x` within `tol` (relative), or all of them:
/// 4.0000000001 is 40000000001/10000000000. `None` for a number too large or too small for that.
pub fn approx_fraction_parts(x: f64, tol: f64) -> Option<(i128, i128)> {
	let text = format!("{x:.13e}");
	let (digits, power) = text.split_once('e')?;
	let digits = digits.replace('.', "");
	let short = digits.trim_end_matches('0');
	let power = power.parse::<i32>().ok()? - 13 + (digits.len() - short.len()) as i32;
	let ten = 10i128.checked_pow(power.unsigned_abs())?;
	let short: i128 = short.parse().unwrap_or(0);
	let (mut n, mut d) = if power < 0 {
		(short, ten)
	} else {
		(short.checked_mul(ten)?, 1)
	};
	let (mut h0, mut h1, mut k0, mut k1) = (0i128, 1i128, 1i128, 0i128);
	while d != 0 {
		let a = n.div_euclid(d);
		(n, d) = (d, n.rem_euclid(d));
		(h0, h1, k0, k1) = (h1, a * h1 + h0, k1, a * k1 + k0);
		if ((h1 as f64 / k1 as f64) - x).abs() <= tol * x.abs() {
			break;
		}
	}
	Some((h1, k1))
}

fn approx_fraction(x: f64, tol: f64) -> MathNode {
	let Some((p, q)) = approx_fraction_parts(x, tol) else {
		return float(x);
	};
	let int = |v: i128| {
		let n = MathNode::Number(Number::Integer(num_bigint::BigUint::from(v.unsigned_abs())));
		if v < 0 { MathNode::negate(n) } else { n }
	};
	if q == 1 {
		int(p)
	} else {
		MathNode::binary(BinaryOp::Div, int(p), int(q))
	}
}

/// `n` with each decimal as a fraction, as exact() has them.
pub(super) fn with_fractions(n: &MathNode) -> MathNode {
	match n {
		MathNode::Number(Number::Float(d)) => approx_fraction(d.to_f64(), 5e-14 / d.to_f64().max(1.0)),
		n => crate::engine::map_children(n, |c| Ok(with_fractions(c))).unwrap_or_else(|_| n.clone()),
	}
}

/// The components of a vector literal, with `∠` marking angles.
fn components(n: &MathNode) -> Option<Vec<&MathNode>> {
	match n {
		MathNode::Matrix(rows) if rows.len() == 1 => Some(rows[0].iter().collect()),
		MathNode::Matrix(rows) if rows.iter().all(|r| r.len() == 1) => Some(rows.iter().map(|r| &r[0]).collect()),
		_ => None,
	}
}

fn strip_angle(n: &MathNode) -> Option<&MathNode> {
	match n {
		MathNode::Prefix {
			op: PrefixOp::Angle,
			arg,
		} => Some(arg),
		_ => None,
	}
}

fn call1(name: &str, x: MathNode) -> MathNode {
	MathNode::call(name, vec![x])
}

fn mul(a: MathNode, b: MathNode) -> MathNode {
	MathNode::binary(BinaryOp::Mul, a, b)
}

/// `▶Rect`: complex numbers to `a+b·𝒊`, polar/cylindrical/spherical vectors to `[x,y(,z)]`.
/// Whether `n` is a matrix with a `∠` element: evaluating one comes back to [`rect`].
pub(crate) fn has_angle_element(n: &MathNode) -> bool {
	matches!(n, MathNode::Matrix(rows) if rows.iter().flatten().any(|c| strip_angle(c).is_some()))
}

pub(crate) fn rect(host: &mut dyn Host, value: &MathNode) -> Result<MathNode, CasError> {
	// Not a polar vector: evaluated as it is, unless that would lead straight back here (TI: Invalid vector syntax).
	let other = |host: &mut dyn Host| {
		if has_angle_element(value) {
			Err(CasError::ti(640))
		} else {
			host.evaluate(value)
		}
	};
	let Some(c) = components(value) else {
		return other(host);
	};
	let out: Vec<MathNode> = match c.as_slice() {
		[r, t] if strip_angle(t).is_some() => {
			let t = strip_angle(t).cloned().unwrap_or(MathNode::int(0));
			vec![
				mul((*r).clone(), call1("cos", t.clone())),
				mul((*r).clone(), call1("sin", t)),
			]
		}
		[r, t, z] if strip_angle(t).is_some() && strip_angle(z).is_none() => {
			let t = strip_angle(t).cloned().unwrap_or(MathNode::int(0));
			vec![
				mul((*r).clone(), call1("cos", t.clone())),
				mul((*r).clone(), call1("sin", t)),
				(*z).clone(),
			]
		}
		[rho, t, p] if strip_angle(t).is_some() && strip_angle(p).is_some() => {
			let t = strip_angle(t).cloned().unwrap_or(MathNode::int(0));
			let p = strip_angle(p).cloned().unwrap_or(MathNode::int(0));
			let rs = mul((*rho).clone(), call1("sin", p.clone()));
			vec![
				mul(rs.clone(), call1("cos", t.clone())),
				mul(rs, call1("sin", t)),
				mul((*rho).clone(), call1("cos", p)),
			]
		}
		_ => return other(host),
	};
	let row: Vec<MathNode> = out.iter().map(|e| host.evaluate(e)).collect::<Result<_, _>>()?;
	Ok(MathNode::Matrix(vec![row]))
}

/// `▶Polar` of a complex number: `ℯ^(𝒊*θ)*r` in Radian, `(r∠θ)` in the other angle modes; of a vector: `[r,∠θ]`.
fn polar(host: &mut dyn Host, value: &MathNode) -> Result<MathNode, CasError> {
	if components(value).is_some() {
		return vector_form(host, value, false);
	}
	let z = host.evaluate(value)?;
	polar_form(host, &z)
}

/// An evaluated answer with each complex number in it in polar form.
pub(crate) fn polar_form(host: &mut dyn Host, z: &MathNode) -> Result<MathNode, CasError> {
	if !crate::giac::back::has_imaginary(z) {
		return Ok(z.clone());
	}
	match z {
		MathNode::List(items) => {
			let items = items.iter().map(|i| polar_form(host, i));
			return Ok(MathNode::List(items.collect::<Result<_, _>>()?));
		}
		MathNode::Matrix(rows) => {
			let rows = rows
				.iter()
				.map(|r| r.iter().map(|i| polar_form(host, i)).collect::<Result<_, _>>());
			return Ok(MathNode::Matrix(rows.collect::<Result<_, _>>()?));
		}
		MathNode::Binary {
			op: op @ (BinaryOp::And | BinaryOp::Or | BinaryOp::Eq | BinaryOp::Ne),
			lhs,
			rhs,
		} => return Ok(MathNode::binary(*op, polar_form(host, lhs)?, polar_form(host, rhs)?)),
		_ => {}
	}
	let r = host.evaluate(&call1("abs", z.clone()))?;
	let t = host.evaluate(&call1("angle", z.clone()))?;
	if host.settings().angle != AngleMode::Radian {
		return Ok(MathNode::binary(BinaryOp::Angle, r, t));
	}
	let i = MathNode::Constant(Constant::I);
	let times_i = |t: MathNode| match t {
		t @ MathNode::Number(_) => mul(t, i.clone()),
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} if matches!(*lhs, MathNode::Number(_)) => mul(mul(*lhs, i.clone()), *rhs),
		t => mul(i.clone(), t),
	};
	let exponent = |t: MathNode| match t {
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => MathNode::binary(BinaryOp::Div, times_i(*lhs), *rhs),
		t => times_i(t),
	};
	let exponent = match t {
		MathNode::Prefix { op: PrefixOp::Neg, arg } => MathNode::negate(exponent(*arg)),
		t => exponent(t),
	};
	let turn = MathNode::binary(BinaryOp::Pow, MathNode::Constant(Constant::E), exponent);
	Ok(if r == MathNode::int(1) { turn } else { mul(turn, r) })
}

/// `▶Cylind` (`[r,∠θ,z]`) and `▶Sphere` (`[ρ,∠θ,∠φ]`) of a rectangular (or other) vector.
fn vector_form(host: &mut dyn Host, value: &MathNode, sphere: bool) -> Result<MathNode, CasError> {
	let rectangular = rect(host, value)?;
	let Some(c) = components(&rectangular) else {
		return Err(CasError::ti(300));
	};
	let c: Vec<MathNode> = c.into_iter().cloned().collect();
	let sq = |x: &MathNode| MathNode::binary(BinaryOp::Pow, x.clone(), MathNode::int(2));
	let add = |a, b| MathNode::binary(BinaryOp::Add, a, b);
	let (x, y) = match c.as_slice() {
		[x, y] | [x, y, _] => (x.clone(), y.clone()),
		_ => return Err(CasError::ti(300)),
	};
	let r = host.evaluate(&MathNode::call(SQRT, vec![add(sq(&x), sq(&y))]))?;
	let theta = host.evaluate(&MathNode::call("R\u{25B6}P\u{3B8}", vec![x.clone(), y.clone()]))?;
	let angle = |a: MathNode| MathNode::prefix(PrefixOp::Angle, a);
	let out = match (c.get(2), sphere) {
		(None, _) => vec![r, angle(theta)],
		(Some(z), false) => vec![r, angle(theta), z.clone()],
		(Some(z), true) => {
			let rho = host.evaluate(&MathNode::call(SQRT, vec![add(add(sq(&x), sq(&y)), sq(z))]))?;
			// TI gives φ as sin⁻¹(r/ρ) above the plane.
			let above = matches!(z, MathNode::Number(Number::Integer(v)) if v.bits() > 0);
			let phi = host.evaluate(&if above {
				call1("sin\u{F005}", MathNode::binary(BinaryOp::Div, r, rho.clone()))
			} else {
				MathNode::call("R\u{25B6}P\u{3B8}", vec![z.clone(), r])
			})?;
			vec![rho, angle(theta), angle(phi)]
		}
	};
	Ok(MathNode::Matrix(vec![out]))
}

/// `R▶Pr`, `R▶Pθ`, `P▶Rx`, `P▶Ry`.
pub(crate) fn function(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let [a, b] = args else {
		return Err(super::arity(args, 2));
	};
	// Element-wise over lists and vectors.
	let (ea, eb) = (elements(a), elements(b));
	let build = |host: &mut dyn Host, x: &MathNode, y: &MathNode| -> Result<MathNode, CasError> {
		let i = MathNode::Constant(Constant::I);
		let e = match lower {
			"r\u{25B6}pr" => MathNode::call(
				SQRT,
				vec![MathNode::binary(
					BinaryOp::Add,
					MathNode::binary(BinaryOp::Pow, x.clone(), MathNode::int(2)),
					MathNode::binary(BinaryOp::Pow, y.clone(), MathNode::int(2)),
				)],
			),
			// Of two names TI keeps its own closed form: 90*sign(y)-tan⁻¹(x/y) (in degrees).
			"r\u{25B6}p\u{3B8}" if matches!((x, y), (MathNode::Symbol(_), MathNode::Symbol(_))) => {
				let sign = call1("sign", y.clone());
				let quarter = match host.settings().angle {
					AngleMode::Radian => MathNode::binary(
						BinaryOp::Div,
						mul(MathNode::Constant(Constant::Pi), sign),
						MathNode::int(2),
					),
					AngleMode::Degree => mul(MathNode::int(90), sign),
					AngleMode::Gradian => mul(MathNode::int(100), sign),
				};
				let atan = call1("tan\u{F005}", MathNode::binary(BinaryOp::Div, x.clone(), y.clone()));
				return Ok(MathNode::binary(BinaryOp::Sub, quarter, atan));
			}
			"r\u{25B6}p\u{3B8}" => MathNode::call(
				"angle",
				vec![MathNode::binary(BinaryOp::Add, x.clone(), mul(y.clone(), i))],
			),
			"p\u{25B6}rx" => mul(x.clone(), call1("cos", y.clone())),
			_ => mul(x.clone(), call1("sin", y.clone())),
		};
		host.evaluate(&e)
	};
	match (ea, eb) {
		(Some((xs, list_a)), Some((ys, _))) => {
			if xs.len() != ys.len() {
				return Err(CasError::ti(240));
			}
			let out: Vec<MathNode> = xs
				.iter()
				.zip(&ys)
				.map(|(x, y)| build(host, x, y))
				.collect::<Result<_, _>>()?;
			Ok(Some(if list_a {
				MathNode::List(out)
			} else {
				MathNode::Matrix(vec![out])
			}))
		}
		(None, None) => Ok(Some(build(host, a, b)?)),
		_ => Err(CasError::ti(240)),
	}
}

/// Elements of a list or row vector, and whether it is a list.
fn elements(n: &MathNode) -> Option<(Vec<MathNode>, bool)> {
	match n {
		MathNode::List(items) => Some((items.clone(), true)),
		MathNode::Matrix(rows) if rows.len() == 1 => Some((rows[0].clone(), false)),
		_ => None,
	}
}

/// `a and/or/xor b` on exact integers: TI's bitwise operations on 64-bit two's complement values.
pub(crate) fn bitwise(
	host: &mut dyn Host,
	op: BinaryOp,
	lhs: &MathNode,
	rhs: &MathNode,
) -> Result<Option<MathNode>, CasError> {
	if !integer_operand(lhs) && !integer_operand(rhs) {
		let truth = MathNode::Constant(Constant::True);
		let or = op == BinaryOp::Or && (*lhs == truth || *rhs == truth);
		return Ok(or.then_some(truth));
	}
	let (a, b) = (super::known(host, lhs)?, super::known(host, rhs)?);
	let integer = |v: &Option<Value>| v.as_ref().and_then(exact_integer);
	let (Some(a), Some(b)) = (integer(&a), integer(&b)) else {
		// TI leaves a list or a matrix as it is; everything else has no bits.
		let other = if integer_operand(lhs) { rhs } else { lhs };
		return match host.evaluate(other)? {
			MathNode::List(_) | MathNode::Matrix(_) => Ok(None),
			_ => Err(CasError::ti(60)),
		};
	};
	let (a, b) = (wrap64(&a), wrap64(&b));
	let r = match op {
		BinaryOp::And => a & b,
		BinaryOp::Or => a | b,
		_ => a ^ b,
	};
	Ok(Some(super::integer(r)))
}

/// `not n` on an exact integer: the 64-bit complement.
pub(crate) fn bitwise_not(host: &mut dyn Host, arg: &MathNode) -> Result<Option<MathNode>, CasError> {
	if !integer_operand(arg) {
		return Ok(None);
	}
	let Ok(v) = host.concrete(arg) else { return Ok(None) };
	Ok(exact_integer(&v).map(|i| super::integer(!wrap64(&i))))
}

/// Integer literals (and names, whose values decide) can be bitwise operands; relations and booleans cannot.
fn integer_operand(n: &MathNode) -> bool {
	match n {
		MathNode::Number(Number::Integer(_) | Number::Based { .. }) => true,
		MathNode::Prefix { op: PrefixOp::Neg, arg } => integer_operand(arg),
		_ => false,
	}
}

/// `format(value, spec)`: `F[n]` fixed, `S[n]` scientific, `E[n]` engineering (`n` digits after the first), `G[n][c]`
/// fixed with digit groups, each optionally followed by `R c` (radix character), or `R c` alone for `general`, the
/// document's display of the number. `None`: not such a spec.
pub fn format_number(x: f64, spec: &str, general: &str) -> Option<String> {
	let first = spec.chars().next().map(|c| c.to_ascii_lowercase());
	let kind = first.filter(|c| "fseg".contains(*c));
	let mut rest = if kind.is_some() { &spec[1..] } else { spec };
	let digits = if kind.is_some() {
		rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len()
	} else {
		0
	};
	// TI takes 0 to 12 digits.
	let n = match &rest[..digits] {
		"" => None,
		d if d.len() <= 2 => Some(d.parse::<i32>().ok().filter(|n| *n <= 12)?),
		_ => return None,
	};
	rest = &rest[digits..];
	let sign = |s: &mut &str| {
		let c = s.chars().next().filter(|c| !c.is_alphanumeric())?;
		*s = &s[c.len_utf8()..];
		Some(c)
	};
	let group = (kind == Some('g')).then(|| sign(&mut rest).unwrap_or(','));
	let mut radix = if group == Some('.') { ',' } else { '.' };
	if let Some(r) = rest.strip_prefix(['r', 'R']) {
		rest = r;
		radix = sign(&mut rest)?;
	}
	if !rest.is_empty() {
		return None;
	}
	let Some(kind) = kind else {
		return Some(general.replace('.', &radix.to_string()));
	};
	// x is m·10^(e-13): TI counts with 14 digits.
	let text = format!("{:.13e}", x.abs());
	let (m, e) = text.split_once('e')?;
	let (m, e) = (m.replace('.', "").parse::<u128>().ok()?, e.parse::<i32>().ok()?);
	let fixed = "fg".contains(kind) && (m == 0 || e < 12 && -e <= n.unwrap_or(3));
	let shift = match kind {
		_ if fixed => e,
		'e' => e.rem_euclid(3),
		_ => 0,
	};
	// The decimals, at most 12 digits in all.
	let places = match n {
		Some(n) if kind == 'e' => n - shift,
		Some(n) => n,
		None => 12,
	};
	let places = places.min(if fixed && e < 0 { 12 } else { 11 - shift });
	let mut number = rounded(m, 13 - shift - places, places);
	let mut power = e - shift;
	let step = if kind == 'e' { 3 } else { 1 };
	if !fixed && number.find('.').is_some_and(|k| k > step) {
		power += step as i32;
		number = format!("1.{}", "0".repeat(places.max(0) as usize));
	}
	if n.is_none() {
		number.truncate(number.trim_end_matches('0').len());
	}
	let (int, frac) = number.split_once('.')?;
	let mut out = String::from(if x < 0.0 { "\u{2212}" } else { "" });
	for (k, c) in int.chars().enumerate() {
		if let Some(g) = group.filter(|_| k > 0 && (int.len() - k) % 3 == 0) {
			out.push(g);
		}
		out.push(c);
	}
	out.push(radix);
	out.push_str(frac);
	if !fixed {
		out.push_str(&format!("\u{F000}{power}").replace('-', "\u{2212}"));
	}
	Some(out)
}

/// `m` without its last `drop` digits, rounded half up, and a point before the last `places` of the rest (below 0:
/// that many zeros before the point).
fn rounded(m: u128, drop: i32, places: i32) -> String {
	let digits = match u32::try_from(drop) {
		Ok(0) => m,
		Ok(d) if d > 30 => 0,
		Ok(d) => (m + 5 * 10u128.pow(d - 1)) / 10u128.pow(d),
		Err(_) => m * 10u128.pow(drop.unsigned_abs()),
	};
	match usize::try_from(places) {
		Ok(p) => {
			let text = format!("{digits:0width$}", width = p + 1);
			let (int, frac) = text.split_at(text.len() - p);
			format!("{int}.{frac}")
		}
		Err(_) => format!("{}.", digits * 10u128.pow(places.unsigned_abs())),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn bits_match_the_reference_guide() {
		assert_eq!(shift_bits(0x78E, -1), 0x3C7);
		assert_eq!(shift_bits(0x78E, -2), 0x1E3);
		assert_eq!(shift_bits(0x78E, 2), 0x1E38);
		assert_eq!(shift_bits(256, 1), 512);
		assert_eq!(shift_bits(-8, -1), -4);
		assert_eq!(rotate_bits(0x78E, -1), 0x3C7);
		assert_eq!(rotate_bits(0x78E, 2), 0x1E38);
		assert_eq!(rotate_bits(0x78E, -2) as u64, 0x8000_0000_0000_01E3);
		assert_eq!(0x7AC36 & 0x3D5F, 0x2C16);
		assert_eq!(0x7AC36 ^ 0x3D5F, 0x79169);
		assert_eq!(wrap64(&(BigInt::from(1u8) << 64)), 0);
		assert_eq!(wrap64(&BigInt::from(-1)), -1);
		assert_eq!(wrap64(&((BigInt::from(1u8) << 63) + 5)), i64::MIN + 5);
	}

	#[test]
	fn fractions() {
		assert_eq!(approx_fraction_parts(0.833_333_333_333_33, 5e-14), Some((5, 6)));
		assert_eq!(approx_fraction_parts(1.5, 5e-14), Some((3, 2)));
		assert_eq!(
			approx_fraction_parts(std::f64::consts::PI, 5e-14),
			Some((5_419_351, 1_725_033))
		);
		assert_eq!(approx_fraction_parts(0.333, 5e-5), Some((333, 1000)));
		assert_eq!(
			approx_fraction_parts(-4.000_000_000_1, 5e-14),
			Some((-40_000_000_001, 10_000_000_000))
		);
		assert_eq!(approx_fraction_parts(1e-60, 5e-14), None);
	}

	#[test]
	fn format_specs() {
		for (x, spec, want) in [
			(12345.678, "f", "12345.678"),
			(12345.678, "F2", "12345.68"),
			(12345.678, "f12", "12345.6780000"),
			(12345.678, "f0", "12346."),
			(-0.00012345, "f12", "-0.000123450000"),
			(-0.00012345, "f2", "-1.23E-4"),
			(0.00012, "f", "1.2E-4"),
			(0.001, "f", "0.001"),
			(0.05, "f1", "5.0E-2"),
			(0.0099999, "f2", "1.00E-2"),
			(99.995, "f2", "100.00"),
			(0.125, "f2", "0.13"),
			(0.0, "f12", "0.00000000000"),
			(1e12, "f2", "1.00E12"),
			(123456789012.3, "f2", "123456789012."),
			(99999999999.96, "f1", "100000000000.0"),
			(12345.678, "s", "1.2345678E4"),
			(12345.678, "s2", "1.23E4"),
			(99.995, "s3", "1.000E2"),
			(12345.678, "S12", "1.23456780000E4"),
			(12345.678, "e2", "12.3E3"),
			(12345.678, "e0", "10.E3"),
			(12345.678, "e", "12.345678E3"),
			(1.0 / 3.0, "e1", "330.E-3"),
			(99.995, "e3", "100.00E0"),
			(0.999999, "e3", "1.0E0"),
			(999.9, "e0", "1.E3"),
			(1e-100, "e2", "100.E-102"),
			(12345.678, "g", "12,345.678"),
			(-1234.5, "g3 ", "-1 234.500"),
			(12345.678, "g2:r;", "12:345;68"),
			(1234.5, "g2.", "1.234,50"),
			(1234567890123.5, "g2r;", "1;23E12"),
			(0.0125, "g3", "0.013"),
			(1.0, "R,", "7,5"),
			(1.0, "", "7.5"),
		] {
			let want = want.replace('-', "\u{2212}").replace('E', "\u{F000}");
			assert_eq!(
				format_number(x, spec, "7.5").as_deref(),
				Some(want.as_str()),
				"{x} {spec}"
			);
		}
		for spec in [
			"n", "fx", " f2", "f2 ", "f13", "f012", "f2r", "f2ra", "f2r,,", "g2c,", "F-1",
		] {
			assert_eq!(format_number(1.5, spec, ""), None, "{spec}");
		}
	}

	/// The answers of TI's software 6.3; an empty one is its error 260.
	#[test]
	fn numbers_are_written_as_ti_does() {
		let rows = [
			(2.675, "f2", "2.68"),
			(1.005, "f2", "1.01"),
			(0.125, "f2", "0.13"),
			(0.15, "f1", "0.2"),
			(0.5, "f0", "5.ᴇ−1"),
			(2.5, "f0", "3."),
			(3.5, "f0", "4."),
			(-2.675, "f2", "−2.68"),
			(-0.5, "f0", "−5.ᴇ−1"),
			(0.285, "f2", "0.29"),
			(1.15, "f1", "1.2"),
			(1234.5675, "f3", "1234.568"),
			(1234.565, "g2", "1,234.57"),
			(2.675, "s2", "2.68ᴇ0"),
			(1.2345e10, "s3", "1.235ᴇ10"),
			(12345.5, "e3", "12.35ᴇ3"),
			(1234567.125, "f2c", ""),
			(0.045, "f2r.", "0.05"),
			(9.995, "f2", "10.00"),
			(99.95, "f1", "100.0"),
			(0.5, "f2", "0.50"),
			(0.4, "f0", "4.ᴇ−1"),
			(0.4, "f2", "0.40"),
			(0.05, "f0", "5.ᴇ−2"),
			(0.05, "f2", "0.05"),
			(0.005, "f0", "5.ᴇ−3"),
			(0.005, "f2", "5.00ᴇ−3"),
			(0.0049, "f0", "5.ᴇ−3"),
			(0.0049, "f2", "4.90ᴇ−3"),
			(0.001, "f0", "1.ᴇ−3"),
			(0.001, "f2", "1.00ᴇ−3"),
			(0.0123, "f0", "1.ᴇ−2"),
			(0.0123, "f2", "0.01"),
			(1.0, "f0", "1."),
			(1.0, "f2", "1.00"),
			(0.0, "f0", "0."),
			(0.0, "f2", "0.00"),
			(-0.001, "f0", "−1.ᴇ−3"),
			(-0.001, "f2", "−1.00ᴇ−3"),
			(1e-10, "f0", "1.ᴇ−10"),
			(1e-10, "f2", "1.00ᴇ−10"),
			(0.99, "f0", "1.ᴇ0"),
			(0.99, "f2", "0.99"),
			(0.995, "f0", "1.ᴇ0"),
			(0.995, "f2", "1.00"),
			(0.0, "s2", "0.00ᴇ0"),
			(0.0, "e2", "0.00ᴇ0"),
			(0.0, "g2", "0.00"),
			(5.0, "s0", "5.ᴇ0"),
			(5.0, "e0", "5.ᴇ0"),
			(12345.5, "e0", "10.ᴇ3"),
			(12345.5, "e1", "12.ᴇ3"),
			(12345.5, "e2", "12.3ᴇ3"),
			(12345.5, "e5", "12.3455ᴇ3"),
			(123456.0, "e2", "123.ᴇ3"),
			(1234567.0, "e2", "1.23ᴇ6"),
			(0.00123, "e2", "1.23ᴇ−3"),
			(0.00123, "s1", "1.2ᴇ−3"),
			(1e15, "f0", "1.ᴇ15"),
			(1e13, "f2", "1.00ᴇ13"),
			(1e12, "f2", "1.00ᴇ12"),
			(123456789012345.0, "f1", "1.2ᴇ14"),
			(12345678901.55, "f1", "12345678901.6"),
			(1e100, "f2", "1.00ᴇ100"),
			(1234.5, "f", "1234.5"),
			(123456.7891, "g3", "123,456.789"),
			(1234567.5, "g0", "1,234,568."),
			(0.5, "g0", "5.ᴇ−1"),
			(0.001, "g2", "1.00ᴇ−3"),
			(-1234.565, "g2", "−1,234.57"),
			(1234.5, "g1 r,", "1 234,5"),
			(1234.5, "g1.r,", "1.234,5"),
			(1234.5, "f1r,", "1234,5"),
			(1234.5, "s3r,", "1,235ᴇ3"),
			(1234.5, "F1", "1234.5"),
			(1234.5, "x1", ""),
			(1e11, "f0", "100000000000."),
			(1e11, "f1", "100000000000."),
			(1e11, "f2", "100000000000."),
			(1e11, "f4", "100000000000."),
			(1e10, "f4", "10000000000.0"),
			(1234567.5, "f6", "1234567.50000"),
			(123456.5, "f6", "123456.500000"),
			(123456.5, "f7", "123456.500000"),
			(12345.5, "f9", "12345.5000000"),
			(12345.5, "f12", "12345.5000000"),
			(1.5, "f12", "1.50000000000"),
			(1.5, "f11", "1.50000000000"),
			(999999999999.0, "f0", "999999999999."),
			(99999999999.5, "f0", "100000000000."),
			(1e11, "g2", "100,000,000,000."),
			(123456789.125, "g3", "123,456,789.125"),
			(999.96, "e2", "1.ᴇ3"),
			(999.6, "e1", "1.ᴇ3"),
			(99.96, "s2", "1.00ᴇ2"),
			(-5.0, "e2", "−5.00ᴇ0"),
			(1e-5, "e2", "10.0ᴇ−6"),
			(12345678.0, "f", "12345678."),
			(1e14, "f", "1.ᴇ14"),
			(0.0001, "f", "1.ᴇ−4"),
			(1234567.891, "g", "1,234,567.891"),
			(5.0, "s", "5.ᴇ0"),
			(5.0, "e", "5.ᴇ0"),
			(100.0, "f", "100."),
			(5.0, "f", "5."),
			(2.0, "g", "2."),
			(0.1, "f", "0.1"),
			(0.05, "f", "0.05"),
			(0.01, "f", "0.01"),
			(0.001, "f", "0.001"),
			(0.00123, "f", "0.00123"),
			(0.0123456789012, "f", "0.012345678901"),
			(0.05, "g", "0.05"),
			(0.05, "e", "50.ᴇ−3"),
			(0.05, "s", "5.ᴇ−2"),
			(100000000000.0, "f", "100000000000."),
			(1e12, "f", "1.ᴇ12"),
			(123456789012.5, "f", "123456789013."),
			(99999999999.96, "f1", "100000000000.0"),
			(999999999999.5, "f0", "1000000000000."),
			(1.5, "s12", "1.50000000000ᴇ0"),
			(1.5, "e12", "1.50000000000ᴇ0"),
			(1.5, "s11", "1.50000000000ᴇ0"),
			(12.5, "e12", "12.5000000000ᴇ0"),
			(99.96, "e2", "100.0ᴇ0"),
			(9.996, "e2", "10.00ᴇ0"),
			(0.09996, "e2", "100.0ᴇ−3"),
			(1.5, " f2", ""),
			(1.5, "f2 ", ""),
			(1.5, "2", ""),
			(1.5, "f−1", ""),
			(1.5, "f-1", ""),
			(1.5, "f2r", ""),
			(1.5, "f2rr", ""),
			(1.5, "f2r::", ""),
			(1.5, "g2 ", "1.50"),
			(12345.5, "g2x", ""),
			(12345.5, "g2r:", "12,345:50"),
			(12345.5, "g2.", "12.345,50"),
			(12345.5, "g2,r:", "12,345:50"),
			(12345.5, "gr:", "12,345:5"),
			(12345.5, "fr:", "12345:5"),
			(1.5, "s2r:", "1:50ᴇ0"),
			(1e300, "f2", "1.00ᴇ300"),
			(1e-300, "f2", "1.00ᴇ−300"),
			(1e-300, "e2", "1.00ᴇ−300"),
		];
		for (x, spec, want) in rows {
			let got = format_number(x, spec, "").unwrap_or_default().replace('\u{F000}', "ᴇ");
			assert_eq!(got, want, "format({x},{spec:?})");
		}
	}

	/// `format(1.5,"F70000")` once panicked and ended the CAS thread.
	#[test]
	fn format_with_a_huge_digit_count_does_not_panic() {
		for spec in ["F70000", "S70000", "E70000", "G70000", "F99999999999999999999999"] {
			assert_eq!(format_number(1.5, spec, ""), None, "{spec}");
		}
		for x in [f64::MAX, f64::MIN_POSITIVE, 5e-324] {
			for spec in ["f12", "e0", "e12", "g0", "s"] {
				assert!(format_number(x, spec, "").is_some(), "{x} {spec}");
			}
		}
	}
}
