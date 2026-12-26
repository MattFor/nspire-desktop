//! `sin(M)`, `ln(M)`, `b^M`, `M^p` … of a square matrix: TI works them out from the eigenvectors, in decimals. They
//! are not the function of each element. Also the inverse of a matrix with decimals, `simult` and the errors of `det`.

use super::{Host, float};
use crate::engine::{contains_float, fractions, free_names, visit};
use crate::error::CasError;
use crate::giac::translate::INTERNAL;
use nspire_math::format::{AngleMode, CalculationMode};
use nspire_math::{BinaryOp, Constant, MathNode, Number, PrefixOp};
use num_traits::ToPrimitive;

/// A determinant below this times the size and the norm of its matrix is 0 in TI when a decimal is in the matrix.
const TOLERANCE: f64 = 5e-14;

/// The value of a matrix function; `None` for another entry or an argument that is no matrix.
pub(super) fn function(host: &mut dyn Host, n: &MathNode) -> Result<Option<MathNode>, CasError> {
	if let MathNode::Call { name, args } = n {
		match (name.to_lowercase().as_str(), args.as_slice()) {
			("det", [a]) => return determinant(host, a),
			("simult", [a, b]) => {
				let (MathNode::Matrix(a), MathNode::Matrix(b)) = (host.evaluate(a)?, host.evaluate(b)?) else {
					return Ok(None);
				};
				return inner(host, "sy__", vec![MathNode::Matrix(a), MathNode::Matrix(b)]);
			}
			_ => {}
		}
	}
	let one = MathNode::int(1);
	let (code, matrix, other) = match n {
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} if has_matrix(host, rhs) => ("b__^z__", rhs.as_ref(), lhs.as_ref()),
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} if has_matrix(host, lhs) => ("z__^b__", lhs.as_ref(), rhs.as_ref()),
		// 1/M is no inverse in TI: the only quotient by a matrix is ./
		MathNode::Binary {
			op: BinaryOp::Div, rhs, ..
		} if has_matrix(host, rhs) && matches!(host.evaluate(rhs), Ok(MathNode::Matrix(_))) => {
			return Err(CasError::ti(210));
		}
		MathNode::Call { name, args } => {
			let lower = name.to_lowercase();
			let code = match (lower.as_str(), args.as_slice()) {
				("log", [_, _]) => "ln(z__)/ln(b__)",
				(_, [_]) => match code(&lower) {
					Some(code) => code,
					None => return Ok(None),
				},
				_ => return Ok(None),
			};
			if !has_matrix(host, &args[0]) {
				return Ok(None);
			}
			(code, &args[0], args.get(1).unwrap_or(&one))
		}
		_ => return Ok(None),
	};
	let value = match host.evaluate(matrix) {
		Ok(value @ MathNode::Matrix(_)) => value,
		Err(e) if e.code() == 180 => return Err(e),
		_ => return Ok(None),
	};
	let MathNode::Matrix(rows) = &value else {
		return Ok(None);
	};
	if rows.iter().any(|r| r.len() != rows.len()) {
		return Err(CasError::ti(232));
	}
	let written = other;
	let other = host.evaluate(other)?;
	if code == "z__^b__" {
		if let Some(k) = whole(&other) {
			// The engine takes [x]^2 for the product of two vectors.
			if let [row] = rows.as_slice()
				&& let [x] = row.as_slice()
			{
				let mut power = MathNode::binary(BinaryOp::Pow, x.clone(), MathNode::int(k.unsigned_abs()));
				if k < 0 {
					power = MathNode::binary(BinaryOp::Div, MathNode::int(1), power);
				}
				return match host.evaluate(if k == 0 { &one } else { &power })? {
					MathNode::Constant(Constant::Undef) if k < 0 => Err(CasError::ti(890)),
					x => Ok(Some(MathNode::Matrix(vec![vec![x]]))),
				};
			}
			// The engine finds an exact inverse, and says when there is none.
			let approximate = host.settings().calculation == CalculationMode::Approximate;
			if k < 0 && !approximate && !contains_float(&value) {
				return Ok(None);
			}
			if k < 0 {
				return inner(host, "iv__", vec![value, MathNode::int(k.unsigned_abs())]);
			}
			// In Approximate mode the value of 2 is 2. again.
			if !contains_float(&other) || matches!(written, MathNode::Number(Number::Integer(_))) {
				return Ok(None);
			}
			// M^2. is M^2.
			let power = MathNode::binary(BinaryOp::Pow, value, MathNode::int(k.unsigned_abs()));
			return host.evaluate(&power).map(Some);
		}
		if !free_names(&other).is_empty() {
			return Err(CasError::ti(210));
		}
	}
	if !free_names(&value).is_empty() {
		return Err(CasError::ti(210));
	}
	if !free_names(&other).is_empty() {
		// log(M,a) has a form with ln(a); a^M has none.
		return if code.starts_with("ln") {
			Ok(None)
		} else {
			Err(CasError::ti(260))
		};
	}
	if matches!(other, MathNode::Matrix(_) | MathNode::List(_))
		|| !code.contains('b') && !code.starts_with(['l', 'e', 'z']) && host.settings().angle != AngleMode::Radian
	{
		return Err(CasError::ti(260));
	}
	let size = rows.len();
	// The engine's own 1000.^(1/3) is 9.9999999999999.
	let code = match written {
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} if code == "z__^b__" => match (lhs.as_ref(), rhs.as_ref()) {
			(MathNode::Number(Number::Integer(p)), MathNode::Number(Number::Integer(q))) if p.max(q).bits() < 6 => {
				format!("when(round({code})^{q}==z__^{p},round({code}),{code})")
			}
			_ => code.into(),
		},
		_ => code.to_owned(),
	};
	match inner(
		host,
		"mf__",
		vec![value, MathNode::Str(format!("(z__,b__)->{code}")), other],
	)? {
		// ln(0) of an eigenvalue: no element has a value.
		Some(undef @ MathNode::Constant(_)) => Ok(Some(MathNode::Matrix(vec![vec![undef; size]; size]))),
		answer => Ok(answer),
	}
}

/// The errors of `det` for what is no square matrix, and the determinant of one element.
fn determinant(host: &mut dyn Host, a: &MathNode) -> Result<Option<MathNode>, CasError> {
	match host.evaluate(a)? {
		MathNode::Matrix(rows) => match rows.as_slice() {
			[row] if row.len() == 1 => Ok(Some(row[0].clone())),
			_ if rows.iter().any(|r| r.len() != rows.len()) => Err(CasError::ti(232)),
			_ => Ok(None),
		},
		value if free_names(&value).is_empty() => Err(CasError::ti(210)),
		_ => Ok(None),
	}
}

/// The answer of a prelude function; a whole number is an error code. Decimals go in as fractions, with the tolerance
/// for a determinant as the last argument: the answer has all its digits.
fn inner(host: &mut dyn Host, name: &str, mut args: Vec<MathNode>) -> Result<Option<MathNode>, CasError> {
	if name != "mf__" {
		let decimals = args.iter().any(contains_float);
		args = args.into_iter().map(|a| fractions(&a).unwrap_or(a)).collect();
		args.push(if decimals { float(TOLERANCE) } else { MathNode::int(0) });
	}
	let answer = host.evaluate(&MathNode::call(&format!("{INTERNAL}{name}"), args))?;
	match whole(&answer) {
		Some(0) => Ok(Some(MathNode::Constant(Constant::Undef))),
		Some(code) => Err(CasError::ti(u16::try_from(code).unwrap_or(40))),
		None => Ok(Some(answer)),
	}
}

/// A whole number, `2.` too.
fn whole(n: &MathNode) -> Option<i64> {
	match n {
		MathNode::Number(Number::Integer(z)) => z.to_i64(),
		MathNode::Number(Number::Float(d)) => Some(d.to_f64())
			.filter(|x| x.fract() == 0.0 && x.abs() < 1e15)?
			.to_i64(),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => whole(arg).map(|z| -z),
		_ => None,
	}
}

/// Whether a matrix, or a variable that holds one, stands in `n`.
fn has_matrix(host: &dyn Host, n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| {
		found |= match c {
			MathNode::Matrix(_) => true,
			MathNode::Symbol(name) => host.type_of(name) == "MAT",
			_ => false,
		}
	});
	found
}

/// The function of one eigenvalue `z__`, as Giac code.
fn code(name: &str) -> Option<&'static str> {
	let base = name.trim_end_matches('\u{F005}').trim_end_matches("⁻¹");
	Some(match (base, base != name) {
		("ln", false) => "ln(z__)",
		("log", false) => "ln(z__)/ln(10)",
		("exp", false) => "exp(z__)",
		(nspire_math::SQRT | "sqrt", false) => "z__^(1/2)",
		("sin", false) => "sin(z__)",
		("cos", false) => "cos(z__)",
		("tan", false) => "tan(z__)",
		("sec", false) => "1/cos(z__)",
		("csc", false) => "1/sin(z__)",
		("cot", false) => "1/tan(z__)",
		("sinh", false) => "sinh(z__)",
		("cosh", false) => "cosh(z__)",
		("tanh", false) => "tanh(z__)",
		("sech", false) => "1/cosh(z__)",
		("csch", false) => "1/sinh(z__)",
		("coth", false) => "1/tanh(z__)",
		("sin", true) => "asin(z__)",
		("cos", true) => "acos(z__)",
		("tan", true) => "atan(z__)",
		("sec", true) => "acos(1/z__)",
		("csc", true) => "asin(1/z__)",
		("cot", true) => "pi/2-atan(z__)",
		("sinh", true) => "asinh(z__)",
		("cosh", true) => "acosh(z__)",
		("tanh", true) => "atanh(z__)",
		("sech", true) => "acosh(1/z__)",
		("csch", true) => "asinh(1/z__)",
		("coth", true) => "atanh(1/z__)",
		_ => return None,
	})
}
