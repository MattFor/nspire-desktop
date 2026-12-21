//! `▶` conversions, bases and bitwise operations on TI's 64-bit integers, `tmpCnv`, polar/rectangular functions and
//! `format`.

use super::{Host, exact_integer, float, num_arg};
use crate::error::CasError;
use nspire_math::eval::{Value, unit_value};
use nspire_math::format::{AngleMode, Base, format_float, format_integer};
use nspire_math::{BinaryOp, Constant, MathNode, Number, PostfixOp, PrefixOp, SQRT, units};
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
		MathNode::Unit(to) => return unit_conversion(host, value, to).map(Some),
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

/// `value▶_unit` for a number times units (`3*_m▶_ft` is `9.84252*_ft`).
fn unit_conversion(host: &mut dyn Host, value: &MathNode, to: &str) -> Result<MathNode, CasError> {
	let target = MathNode::Unit(to.to_owned());
	let (Some((v, dim)), Some((scale, tdim))) = (unit_value(value), unit_value(&target)) else {
		let _ = host;
		return Err(CasError::ti(605));
	};
	if dim != tdim {
		return Err(CasError::ti(345));
	}
	Ok(MathNode::binary(BinaryOp::Mul, float(v / scale), target))
}

/// An entry of numbers, units and constants joined by `+ - * / ^` (`5*_m+30*_cm`, `3*_N*2*_m`, `_c`) as TI shows
/// it: the value in the SI unit of its dimension (`5.3*_m`, `6.*_J`), else in base units (`2.99792E8*(_m/_s)`).
/// `None` without units, with a temperature unit (those have zero points), or when dimensions do not add up.
pub(crate) fn unit_arithmetic(n: &MathNode) -> Option<MathNode> {
	let mut has_unit = false;
	let mut offset = false;
	crate::engine::visit(n, &mut |c| {
		if let MathNode::Unit(u) = c {
			has_unit = true;
			offset |= units::unit(u).is_some_and(|u| u.offset != 0.0);
		}
	});
	// ponytail: literal numbers and units only; units in a variable, a list or times a symbol still go to Giac.
	if !has_unit || offset {
		return None;
	}
	let (value, dim) = unit_value(n)?;
	if dim == units::Dimension::NONE {
		return Some(float(value));
	}
	if let Some(u) = units::si_unit(dim) {
		return Some(MathNode::binary(
			BinaryOp::Mul,
			float(value),
			MathNode::Unit(u.name.into()),
		));
	}
	let power = |k: usize, e: i8| {
		let u = MathNode::Unit(units::BASE_UNITS[k].into());
		if e == 1 {
			u
		} else {
			MathNode::binary(BinaryOp::Pow, u, MathNode::int(u64::from(e.unsigned_abs())))
		}
	};
	let product = |positive: bool| {
		(0..7)
			.filter(|&k| (dim.0[k] > 0) == positive && dim.0[k] != 0)
			.map(|k| power(k, dim.0[k].abs()))
			.reduce(|a, b| MathNode::binary(BinaryOp::Mul, a, b))
	};
	Some(match (product(true), product(false)) {
		(Some(num), Some(den)) => {
			MathNode::binary(BinaryOp::Mul, float(value), MathNode::binary(BinaryOp::Div, num, den))
		}
		(Some(num), None) => MathNode::binary(BinaryOp::Mul, float(value), num),
		(None, Some(den)) => MathNode::binary(BinaryOp::Div, float(value), den),
		(None, None) => float(value),
	})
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

/// The fraction nearest `x` among the continued-fraction convergents within `tol` (relative).
pub fn approx_fraction_parts(x: f64, tol: f64) -> (i128, i128) {
	if !x.is_finite() {
		return (0, 1);
	}
	let (mut h0, mut h1, mut k0, mut k1) = (0i128, 1i128, 1i128, 0i128);
	let mut r = x;
	for _ in 0..64 {
		let a = r.floor();
		let ai = a as i128;
		let (h2, k2) = (
			ai.saturating_mul(h1).saturating_add(h0),
			ai.saturating_mul(k1).saturating_add(k0),
		);
		(h0, h1, k0, k1) = (h1, h2, k1, k2);
		if k1 != 0 && ((h1 as f64 / k1 as f64) - x).abs() <= tol * x.abs().max(f64::MIN_POSITIVE) {
			break;
		}
		let frac = r - a;
		if frac.abs() < 1e-300 {
			break;
		}
		r = 1.0 / frac;
	}
	(h1, k1.max(1))
}

fn approx_fraction(x: f64, tol: f64) -> MathNode {
	let (p, q) = approx_fraction_parts(x, tol);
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

/// `▶Polar` of a complex number: `(r∠θ)`; of a vector: `[r,∠θ]`.
fn polar(host: &mut dyn Host, value: &MathNode) -> Result<MathNode, CasError> {
	if components(value).is_some() {
		return vector_form(host, value, false);
	}
	let z = host.evaluate(value)?;
	let r = host.evaluate(&call1("abs", z.clone()))?;
	let t = host.evaluate(&call1("angle", z))?;
	Ok(MathNode::binary(BinaryOp::Angle, r, t))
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

/// `tmpCnv`, `ΔtmpCnv`, `R▶Pr`, `R▶Pθ`, `P▶Rx`, `P▶Ry`.
pub(crate) fn function(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let [a, b] = args else {
		return Err(super::arity(args, 2));
	};
	if lower.ends_with("tmpcnv") {
		let (value, from) = match a {
			MathNode::Binary {
				op: BinaryOp::Mul,
				lhs,
				rhs,
			} => match rhs.as_ref() {
				MathNode::Unit(u) => (num_arg(host, lhs)?, u.clone()),
				_ => return Err(CasError::ti(605)),
			},
			MathNode::Unit(u) => (1.0, u.clone()),
			_ => return Err(CasError::ti(605)),
		};
		let MathNode::Unit(to) = b else {
			return Err(CasError::ti(605));
		};
		let v = units::convert_temperature(value, &from, to, lower.starts_with('δ')).map_err(|e| match e {
			units::UnitError::Unknown(_) => CasError::ti(605),
			units::UnitError::Incompatible => CasError::ti(345),
		})?;
		return Ok(Some(MathNode::binary(
			BinaryOp::Mul,
			float(v),
			MathNode::Unit(to.clone()),
		)));
	}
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
		return Ok(None);
	}
	let (Ok(a), Ok(b)) = (host.concrete(lhs), host.concrete(rhs)) else {
		return Ok(None);
	};
	let (Some(a), Some(b)) = (exact_integer(&a), exact_integer(&b)) else {
		return Ok(None);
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

/// `format(value, spec)`: `F[n]` fixed, `S[n]` scientific, `E[n]` engineering, `G[n][c]` fixed with digit groups,
/// each optionally followed by `R c` (radix character). An empty spec is TI's general display.
pub fn format_number(x: f64, spec: &str) -> Option<String> {
	let spec: Vec<char> = spec.chars().collect();
	let mut i = 0;
	let kind = spec.first().map(|c| c.to_ascii_lowercase());
	if kind.is_some() {
		i = 1;
	}
	let mut digits = String::new();
	while i < spec.len() && spec[i].is_ascii_digit() {
		digits.push(spec[i]);
		i += 1;
	}
	// TI takes 0 to 12 digits; more is an argument error (and past 65535 Rust's format! would panic).
	let n = match digits.as_str() {
		"" => None,
		d => Some(d.parse::<usize>().ok().filter(|n| *n <= 12)?),
	};
	let mut group = ',';
	let mut radix = '.';
	if kind == Some('g') && i < spec.len() && !spec[i].eq_ignore_ascii_case(&'r') {
		group = spec[i];
		i += 1;
	}
	if i < spec.len() && spec[i].eq_ignore_ascii_case(&'r') {
		radix = *spec.get(i + 1)?;
	} else if i < spec.len() && spec[i] == ',' && spec.get(i + 1).is_some_and(|c| c.eq_ignore_ascii_case(&'r')) {
		radix = *spec.get(i + 2)?;
	}
	if group == '.' {
		radix = ',';
	}
	let text = match kind {
		None => format!("{x}"),
		Some('f') => format!("{x:.*}", n.unwrap_or(12)),
		Some('s') => sci(x, n.unwrap_or(12), 1),
		Some('e') => sci(x, n.unwrap_or(12), 3),
		Some('g') => {
			let fixed = format!("{:.*}", n.unwrap_or(12), x.abs());
			let (int, frac) = fixed.split_once('.').unwrap_or((&fixed, ""));
			let mut grouped = String::new();
			for (k, c) in int.chars().enumerate() {
				if k > 0 && (int.len() - k) % 3 == 0 {
					grouped.push(group);
				}
				grouped.push(c);
			}
			let sign = if x < 0.0 { "-" } else { "" };
			if frac.is_empty() {
				format!("{sign}{grouped}")
			} else {
				format!("{sign}{grouped}.{frac}")
			}
		}
		_ => return None,
	};
	Some(text.replace('.', &radix.to_string()))
}

/// Scientific (`step` 1) or engineering (`step` 3) notation with `n` decimals, TI's `E` mark.
fn sci(x: f64, n: usize, step: i32) -> String {
	if x == 0.0 {
		return format!("{:.*}E0", n, 0.0);
	}
	let mut e = x.abs().log10().floor() as i32;
	e -= e.rem_euclid(step);
	let mut m = x / 10f64.powi(e);
	let mut text = format!("{m:.n$}");
	if text
		.trim_start_matches('-')
		.starts_with(&format!("{}", 10i32.pow(step as u32)))
	{
		e += step;
		m = x / 10f64.powi(e);
		text = format!("{m:.n$}");
	}
	format!("{text}E{e}")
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
		assert_eq!(approx_fraction_parts(0.833_333_333_333_33, 5e-14), (5, 6));
		assert_eq!(approx_fraction_parts(1.5, 5e-14), (3, 2));
		assert_eq!(
			approx_fraction_parts(std::f64::consts::PI, 5e-14),
			(5_419_351, 1_725_033)
		);
		assert_eq!(approx_fraction_parts(0.333, 5e-5), (333, 1000));
	}

	#[test]
	fn format_specs() {
		assert_eq!(format_number(1.234567, "f3").as_deref(), Some("1.235"));
		assert_eq!(format_number(1.234567, "s2").as_deref(), Some("1.23E0"));
		assert_eq!(format_number(1.234567, "e3").as_deref(), Some("1.235E0"));
		assert_eq!(format_number(1.234567, "g3").as_deref(), Some("1.235"));
		assert_eq!(format_number(1234.567, "g3").as_deref(), Some("1,234.567"));
		assert_eq!(format_number(1.234567, "g3,r:").as_deref(), Some("1:235"));
		assert_eq!(format_number(12345.0, "e2").as_deref(), Some("12.35E3"));
		assert_eq!(format_number(1.0, "x").as_deref(), None);
		assert_eq!(format_number(1.5, "f12").as_deref(), Some("1.500000000000"));
	}

	/// `format(1.5,"F70000")` once panicked and ended the CAS thread.
	#[test]
	fn format_with_a_huge_digit_count_does_not_panic() {
		let mut panicked = Vec::new();
		for spec in [
			"F70000",
			"S70000",
			"E70000",
			"G70000",
			"F13",
			"F99999999999999999999999",
		] {
			match std::panic::catch_unwind(|| format_number(1.5, spec)) {
				Ok(text) => assert_eq!(text, None, "{spec}"),
				Err(_) => panicked.push(spec),
			}
		}
		assert!(panicked.is_empty(), "format(1.5, spec) panics for {panicked:?}");
	}
}
