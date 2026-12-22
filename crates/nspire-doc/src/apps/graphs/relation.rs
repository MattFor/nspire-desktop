//! A relation as TI graphs it: one comparison, or one limited by others (`x>1 and y<2`).

use super::ti_number;
use nspire_math::BinaryOp::{self, Add, And, Div, Eq, Ge, Gt, Le, Lt, Mul, Sub};
use nspire_math::{MathNode, PrefixOp};

/// The operator of `relation`'s first comparison and its `lhs − rhs`, which has no value where the comparisons joined
/// to it by `and` do not hold: TI draws the line of the first one only. `None` for anything but comparisons.
pub fn relation_body(relation: &MathNode) -> Option<(BinaryOp, MathNode)> {
	let MathNode::Binary { op, lhs, rhs } = relation else {
		return None;
	};
	let (first, condition) = match (op, &**lhs) {
		(And, _) => {
			relation_body(rhs)?;
			(&**lhs, (**rhs).clone())
		}
		// TI graphs no chain (`0<x<3`).
		(
			Lt | Le | Gt | Ge,
			MathNode::Binary {
				op: Lt | Le | Gt | Ge, ..
			},
		) => return None,
		(Eq | Lt | Le | Gt | Ge, _) => {
			let (lhs, rhs) = (lhs.clone(), rhs.clone());
			return Some((*op, MathNode::Binary { op: Sub, lhs, rhs }));
		}
		_ => return None,
	};
	let (op, body) = relation_body(first)?;
	Some((op, MathNode::call("piecewise", vec![body, condition])))
}

/// `relation` solved for the variable it names first: `y=x+1` as typed, and `2x+3y=6` as `y=(6−2x)/3`, where the
/// variable stands alone or times a number. TI's software solves such a relation itself when it opens a page, but
/// takes the solution from the file: it draws nothing where the file has the whole relation in that place.
pub(super) fn solved(relation: &MathNode) -> Option<(&'static str, BinaryOp, MathNode)> {
	let MathNode::Binary { op, lhs, rhs } = relation else {
		return None;
	};
	if *op == And {
		let (var, op, body) = solved(lhs)?;
		return Some((var, op, MathNode::call("piecewise", vec![body, (**rhs).clone()])));
	}
	let flipped = match op {
		Lt => Gt,
		Gt => Lt,
		Le => Ge,
		Ge => Le,
		other => *other,
	};
	for (side, other, op) in [(lhs, rhs, *op), (rhs, lhs, flipped)] {
		if let Some(var) = ["y", "x"].into_iter().find(|v| is_name(side, v) && !reads(other, v)) {
			return Some((var, op, (**other).clone()));
		}
	}
	["y", "x"].into_iter().find_map(|var| {
		let ((a, b), (c, d)) = (linear(lhs, var)?, linear(rhs, var)?);
		let (factor, op, rest) = if a > c {
			(a - c, *op, sum(d, b.map(negated)))
		} else {
			(c - a, flipped, sum(b, d.map(negated)))
		};
		let rest = rest.unwrap_or_else(|| MathNode::int(0));
		match factor {
			0.0 => None,
			1.0 => Some((var, op, rest)),
			_ => {
				let factor = nspire_math::parse(&ti_number(factor)).ok()?;
				Some((var, op, MathNode::binary(Div, rest, factor)))
			}
		}
	})
}

fn is_name(node: &MathNode, name: &str) -> bool {
	matches!(node, MathNode::Symbol(s) if s.eq_ignore_ascii_case(name))
}

fn reads(node: &MathNode, name: &str) -> bool {
	crate::deps::symbols(node).contains(name)
}

/// The value of a node without names.
fn constant(node: &MathNode) -> Option<f64> {
	use nspire_math::eval::{NoEnvironment, compile};
	if !crate::deps::symbols(node).is_empty() {
		return None;
	}
	let f = compile(node, "x", &NoEnvironment, nspire_math::format::AngleMode::Radian).ok()?;
	Some(f.eval(0.0)).filter(|v| v.is_finite())
}

/// `node` as `a·var + b`; no `b` is 0.
fn linear(node: &MathNode, var: &str) -> Option<(f64, Option<MathNode>)> {
	if !reads(node, var) {
		return Some((0.0, Some(node.clone()).filter(|n| constant(n) != Some(0.0))));
	}
	match node {
		MathNode::Symbol(_) => Some((1.0, None)),
		MathNode::Prefix {
			op: PrefixOp::Neg, arg, ..
		} => linear(arg, var).map(|(a, b)| (-a, b.map(negated))),
		MathNode::Binary { op, lhs, rhs } => match op {
			Add | Sub => {
				let ((a, b), (c, d)) = (linear(lhs, var)?, linear(rhs, var)?);
				Some(if *op == Add {
					(a + c, sum(b, d))
				} else {
					(a - c, sum(b, d.map(negated)))
				})
			}
			Mul => {
				let (k, factor, other) = match (constant(lhs), constant(rhs)) {
					(Some(k), _) => (k, lhs, rhs),
					(_, Some(k)) => (k, rhs, lhs),
					_ => return None,
				};
				let (a, b) = linear(other, var)?;
				Some((
					a * k,
					b.map(|b| signed(b, |b| MathNode::binary(Mul, (**factor).clone(), b))),
				))
			}
			Div => {
				let k = constant(rhs).filter(|k| *k != 0.0)?;
				let (a, b) = linear(lhs, var)?;
				Some((
					a / k,
					b.map(|b| signed(b, |b| MathNode::binary(Div, b, (**rhs).clone()))),
				))
			}
			_ => None,
		},
		_ => None,
	}
}

fn negated(node: MathNode) -> MathNode {
	match node {
		MathNode::Prefix {
			op: PrefixOp::Neg, arg, ..
		} => *arg,
		other => MathNode::negate(other),
	}
}

/// `f` of `node`, with a minus sign of `node` in front of the result.
fn signed(node: MathNode, f: impl FnOnce(MathNode) -> MathNode) -> MathNode {
	match node {
		MathNode::Prefix {
			op: PrefixOp::Neg, arg, ..
		} => MathNode::negate(f(*arg)),
		other => f(other),
	}
}

fn sum(a: Option<MathNode>, b: Option<MathNode>) -> Option<MathNode> {
	match (a, b) {
		(
			Some(a),
			Some(MathNode::Prefix {
				op: PrefixOp::Neg, arg, ..
			}),
		) => Some(MathNode::binary(Sub, a, *arg)),
		(Some(a), Some(b)) => Some(MathNode::binary(Add, a, b)),
		(a, b) => a.or(b),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_line_is_solved_for_the_variable_that_ti_solves_it_for() {
		let of = |text: &str| {
			let (var, op, body) = solved(&nspire_math::parse(text).expect("parses"))?;
			let relation = MathNode::binary(op, MathNode::sym(var), body);
			Some(nspire_math::to_linear(&relation).replace('\u{2212}', "-"))
		};
		for (typed, form) in [
			("y=2", "y=2"),
			("Y=x+1", "y=x+1"),
			("x=y+4", "x=y+4"),
			("2=x", "x=2"),
			("3>y", "y<3"),
			("2x+3y=6", "y=(6-2*x)/3"),
			("x^2-y=3", "y=x^2-3"),
			("x-y^2=0", "x=y^2"),
			("x-2y<0", "y>x/2"),
			("y/4+x=1", "y=(1-x)/(0.25)"),
			("2(y-x)=y", "y=2*x"),
			("(y-x)/2=0", "y=x/2/(0.5)"),
			("-y=x", "x=-y"),
			("x>1 and y<2", "x>piecewise(1,y<2)"),
		] {
			assert_eq!(
				of(typed).as_deref().map(|t| t.replace('\u{2264}', "<=")),
				Some(form.into()),
				"{typed}"
			);
		}
		for text in ["x^2+y^2=9", "x*y=1", "y=y", "x*y<1", "sin(y)=x^2", "x-x=0", "a*y=x^2"] {
			assert_eq!(of(text), None, "{text}");
		}
	}

	#[test]
	fn a_relation_may_be_limited_by_others() {
		let body = |text: &str| relation_body(&nspire_math::parse(text).expect("parses"));
		let linear = |text: &str| body(text).map(|(op, b)| (op, nspire_math::to_linear(&b)));
		assert_eq!(linear("y>x^2"), Some((Gt, "y-x^2".into())));
		assert_eq!(linear("x>1 and y<2"), Some((Gt, "piecewise(x-1,y<2)".into())));
		assert_eq!(
			linear("y=x and x>0 and x<=5"),
			Some((Eq, "piecewise(piecewise(y-x,x>0),x\u{2264}5)".into()))
		);
		for text in ["x+1", "0<x<3", "x>1 and y", "x>1 or y<2", "y+x and x>1"] {
			assert_eq!(body(text), None, "{text}");
		}
	}
}
