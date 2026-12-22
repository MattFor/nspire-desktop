//! Commands for one expression answer each element of a list or a matrix and both sides of a relation, as TI does.

use super::*;
use crate::engine::{free_names, map_children, visit};

/// Commands that answer each element. Giac does so itself for `factor` of a list.
const EACH: &[&str] = &[
	"expand",
	"cfactor",
	"comdenom",
	"propfrac",
	"texpand",
	"tcollect",
	"taylor",
	"series",
	"dominantterm",
	"nderivative",
];

/// Functions whose answer is a list.
const LISTS: &[&str] = &["seq", "zeros", "czeros", "polycoeffs", "polyroots", "cpolyroots"];

/// The answer of a command whose first argument is a list, a matrix or a relation, or TI's error for it.
pub(super) fn each(host: &mut dyn Host, name: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let lower = name.to_lowercase();
	let bounded = name == nspire_math::INTEGRAL && args.len() == 4;
	let refused = match lower.as_str() {
		"polygcd" | "polycoeffs" | "polydegree" | "polyquotient" | "polyremainder" => Some(1130),
		"polyroots" | "cpolyroots" if args.len() == 2 => Some(1130),
		"completesquare" => Some(210),
		"fmin" | "fmax" => Some(160),
		"domain" => Some(40),
		_ => None,
	};
	let elements = bounded || EACH.contains(&lower.as_str());
	let Some((first, rest)) = args.split_first() else {
		return Ok(None);
	};
	let sides = matches!(lower.as_str(), "factor" | "comdenom" | "propfrac" | "tcollect") && is_relation(first);
	if !(elements || sides || refused.is_some()) {
		return Ok(None);
	}
	let whole = if sides || matches!(first, MathNode::List(_) | MathNode::Matrix(_)) {
		first.clone()
	} else if gives_list(host, first, &mut Vec::new()) {
		// shortcut: a function of a list needs its value here, and the command's variable would be the stored one; TI
		// takes it free.
		let own = rest.first().map_or(Vec::new(), free_names);
		if own.iter().any(|v| host.recall(v).is_some()) {
			return Ok(None);
		}
		match host.evaluate(first)? {
			list @ (MathNode::List(_) | MathNode::Matrix(_)) => list,
			// `∫(sum({x,x^2}),x,0,1)`: the engine's bounded integral has no answer while the list is in it.
			value if bounded && !gives_list(host, &value, &mut Vec::new()) => {
				let args = [&[value], rest].concat();
				return host.evaluate(&MathNode::call(name, args)).map(Some);
			}
			_ => return Ok(None),
		}
	} else {
		return Ok(None);
	};
	if let Some(code) = refused {
		return Err(CasError::ti(code));
	}
	map_children(&whole, |part| {
		if matches!(part, MathNode::Str(_)) {
			return Ok(part.clone());
		}
		let mut args = vec![part.clone()];
		args.extend_from_slice(rest);
		host.evaluate(&MathNode::call(name, args))
	})
	.map(Some)
}

fn is_relation(n: &MathNode) -> bool {
	matches!(
		n,
		MathNode::Binary {
			op: BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge,
			..
		}
	)
}

/// Whether a list or a matrix is part of `n`, as written, in a variable or as the answer of a function. `seen`: the
/// document's functions that were looked into.
fn gives_list(host: &dyn Host, n: &MathNode, seen: &mut Vec<String>) -> bool {
	let (mut found, mut bodies) = (false, Vec::new());
	visit(n, &mut |c| {
		found |= match c {
			MathNode::List(_) | MathNode::Matrix(_) => true,
			MathNode::Symbol(v) => matches!(host.recall(v), Some(MathNode::List(_) | MathNode::Matrix(_))),
			MathNode::Call { name, .. } => {
				let key = nspire_math::name_key(name);
				if !seen.contains(&key) {
					bodies.extend(host.body(name));
					seen.push(key);
				}
				LISTS.contains(&name.to_lowercase().as_str())
			}
			_ => false,
		}
	});
	found || bodies.iter().any(|b| gives_list(host, b, seen))
}
