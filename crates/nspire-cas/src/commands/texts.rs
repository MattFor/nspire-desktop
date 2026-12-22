//! The commands for texts and for parts of a list: `left`, `right`, `mid`, `inString`, `ord`, `char` and `dim`. The
//! engine makes a list of arguments it does not expect (`left(5,2)` was `{5,2}`).

use super::Host;
use crate::engine::free_names;
use crate::error::CasError;
use nspire_math::eval::{EvalError, NoEnvironment, Value, evaluate};
use nspire_math::{BinaryOp, MathNode};

pub(crate) fn function(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<MathNode, CasError> {
	let (least, most) = match lower {
		"left" | "right" => (1, 2),
		"mid" | "instring" => (2, 3),
		_ => (1, 1),
	};
	if !(least..=most).contains(&args.len()) {
		return Err(CasError::ti(if args.len() < least { 930 } else { 940 }));
	}
	let written = &args[0];
	let mut args = args.iter().map(|a| host.evaluate(a)).collect::<Result<Vec<_>, _>>()?;
	let s = *host.settings();
	let part = matches!(lower, "left" | "right" | "mid");
	let number = |n: &MathNode| matches!(evaluate(n, &NoEnvironment, &s), Ok(Value::Number(_)));
	if part && !args[1..].iter().all(number) {
		return Err(CasError::ti(260));
	}
	let mut items = None;
	let side = |n: &MathNode| match n {
		MathNode::Binary {
			op: BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge,
			lhs,
			rhs,
		} => match lower {
			"left" => Some(lhs.as_ref().clone()),
			"right" => Some(rhs.as_ref().clone()),
			_ => None,
		},
		_ => None,
	};
	if let Some(of_value) = side(&args[0]) {
		// The engine turns 3<x round.
		return side(written).map_or(Ok(of_value), |n| host.evaluate(&n));
	}
	match &args[0] {
		MathNode::List(l) if lower == "dim" => return Ok(MathNode::int(l.len() as u64)),
		MathNode::Matrix(m) if lower == "dim" => {
			let columns = m.first().map_or(0, Vec::len);
			return Ok(MathNode::List(vec![
				MathNode::int(m.len() as u64),
				MathNode::int(columns as u64),
			]));
		}
		// The places are cut in place of the elements, which may have names in them.
		MathNode::List(l) if part => {
			let places = (1..=l.len() as u64).map(MathNode::int).collect();
			items = Some(l.clone());
			args[0] = MathNode::List(places);
		}
		_ => {}
	}
	match evaluate(&MathNode::call(lower, args.clone()), &NoEnvironment, &s) {
		Ok(Value::List(places)) if items.is_some() => {
			let items = items.unwrap_or_default();
			let at = |v: &Value| match v {
				Value::Number(n) => items.get(n.to_f64() as usize - 1).cloned(),
				_ => None,
			};
			Ok(MathNode::List(places.iter().filter_map(at).collect()))
		}
		Ok(v) => Ok(v.to_node()),
		Err(EvalError::Ti { code, .. }) => Err(CasError::ti(code)),
		Err(EvalError::NeedsCas) => match lower {
			"dim" => Err(CasError::ti(210)),
			"ord" => Err(CasError::ti(130)),
			"char" => Err(CasError::ti(260)),
			// A number, which has no parts.
			_ if part && free_names(&args[0]).is_empty() => Err(CasError::ti(40)),
			"instring" => Ok(MathNode::call("inString", args)),
			_ => Ok(MathNode::call(lower, args)),
		},
	}
}
