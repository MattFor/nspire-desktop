//! A relation as TI graphs it: one comparison, or one limited by others (`x>1 and y<2`).

use nspire_math::BinaryOp::{self, And, Eq, Ge, Gt, Le, Lt, Sub};
use nspire_math::MathNode;

fn binary(op: BinaryOp, lhs: &MathNode, rhs: &MathNode) -> MathNode {
	MathNode::Binary {
		op,
		lhs: Box::new(lhs.clone()),
		rhs: Box::new(rhs.clone()),
	}
}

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
		// `0<x<3` is `0<x and x<3`.
		(
			Lt | Le | Gt | Ge,
			MathNode::Binary {
				op: Lt | Le | Gt | Ge,
				rhs: middle,
				..
			},
		) => (&**lhs, binary(*op, middle, rhs)),
		(Eq | Lt | Le | Gt | Ge, _) => return Some((*op, binary(Sub, lhs, rhs))),
		_ => return None,
	};
	let (op, body) = relation_body(first)?;
	Some((op, MathNode::call("piecewise", vec![body, condition])))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_relation_may_be_limited_by_others() {
		let body = |text: &str| relation_body(&nspire_math::parse(text).expect("parses"));
		let linear = |text: &str| body(text).map(|(op, b)| (op, nspire_math::to_linear(&b)));
		assert_eq!(linear("y>x^2"), Some((Gt, "y-x^2".into())));
		assert_eq!(linear("x>1 and y<2"), Some((Gt, "piecewise(x-1,y<2)".into())));
		assert_eq!(linear("0<x<3"), Some((Lt, "piecewise(0-x,x<3)".into())));
		assert_eq!(
			linear("y=x and x>0 and x<=5"),
			Some((Eq, "piecewise(piecewise(y-x,x>0),x\u{2264}5)".into()))
		);
		for text in ["x+1", "x>1 and y", "x>1 or y<2", "y+x and x>1"] {
			assert_eq!(body(text), None, "{text}");
		}
	}
}
