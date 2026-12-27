//! The conditions of `piecewise` and `when` as TI lists them: `2*x=4` is `x=2`, each condition leaves out what an
//! earlier one took, and a last value without a condition gets the one that is left (`x≤0 or x≥2`).

use crate::engine::{flatten_op, free_names, is_relation, map_children};
use crate::giac::tree::Tree;
use nspire_math::eval::{NoEnvironment, Value, evaluate};
use nspire_math::format::{CalculationMode, DisplaySettings};
use nspire_math::{BinaryOp, Constant, MathNode, Number, PrefixOp};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

/// `piecewise(value,condition,…,last)`. A value that is itself a `piecewise` opens up.
pub(crate) fn piecewise(pairs: Vec<(MathNode, MathNode)>, last: Option<MathNode>) -> MathNode {
	let mut pairs: Vec<_> = pairs.into_iter().map(|(v, c)| (v, isolated(&c))).collect();
	// x^2<0
	pairs.retain(|(_, c)| *c != MathNode::Constant(Constant::False));
	let mut parts = Vec::new();
	let all = opened(&pairs, last.as_ref());
	if let Some(line) = Line::of(all.iter().map(|(_, c)| c)) {
		let mut left = vec![true; 2 * line.points.len() + 1];
		for (v, c) in all {
			let taken: Vec<_> = left.iter().enumerate().map(|(i, l)| *l && line.holds(&c, i)).collect();
			if let (Some(v), Some(c)) = (v, line.condition(&taken)) {
				parts.extend([v, c]);
			}
			left.iter_mut().zip(taken).for_each(|(l, t)| *l &= !t);
		}
	} else {
		let not = pairs
			.iter()
			.map(|(_, c)| negated(c))
			.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
		parts.extend(pairs.into_iter().flat_map(|(v, c)| [v, c]));
		if let (Some(v), Some(c)) = (last, not) {
			parts.extend([v, c]);
		}
	}
	// One value under every condition needs none.
	match parts.as_slice() {
		[v, MathNode::Constant(Constant::True)] => v.clone(),
		[] => MathNode::Constant(Constant::Undef),
		_ => MathNode::call("piecewise", parts),
	}
}

/// `n` for x≠point: a piece for that point alone goes, and the last piece beside it takes it in. With `open` no piece
/// has it.
pub(crate) fn without_point(n: &MathNode, x: &MathNode, point: &MathNode, open: bool) -> MathNode {
	let n = map_children(n, |c| Ok(without_point(c, x, point, open))).unwrap_or_else(|_| n.clone());
	let MathNode::Call { name, args } = &n else { return n };
	let (pairs, last) = args.as_chunks::<2>();
	let pairs: Vec<[MathNode; 2]> = pairs.iter().map(|[v, c]| [v.clone(), isolated(c)]).collect();
	let Some(line) = Line::of(pairs.iter().map(|[_, c]| c)).filter(|l| l.x == *x && last.is_empty()) else {
		return n;
	};
	let Some(cell) = number(point).and_then(|v| line.points.iter().position(|p| p.0 == v)) else {
		return n;
	};
	if name != "piecewise" {
		return n;
	}
	let cell = 2 * cell + 1;
	// Inside a stretch the point says nothing.
	let inside = |c| line.holds(c, cell) && (line.holds(c, cell - 1) || line.holds(c, cell + 1));
	if !open && pairs.iter().any(|[_, c]| inside(c)) {
		return n;
	}
	let mut taken = open;
	let mut parts = Vec::new();
	for [v, c] in pairs.iter().rev() {
		let mut cells: Vec<_> = (0..=2 * line.points.len()).map(|i| line.holds(c, i)).collect();
		cells[cell] = !taken && (cells[cell - 1] || cells[cell + 1]);
		taken |= cells[cell];
		if let Some(c) = line.condition(&cells) {
			parts.push([v.clone(), c]);
		}
	}
	parts.reverse();
	match parts.as_slice() {
		[[v, MathNode::Constant(Constant::True)]] => v.clone(),
		_ => MathNode::call("piecewise", parts.concat()),
	}
}

/// A `piecewise` whose conditions compare one variable with numbers.
pub(crate) struct Pieces {
	/// Where the pieces meet, in ascending order, with their decimal value.
	pub(crate) points: Vec<(f64, MathNode)>,
	/// The value before the first point, at it, up to the next one, and so on; `None` where there is none.
	pub(crate) values: Vec<Option<MathNode>>,
}

impl Pieces {
	pub(crate) fn of(node: &MathNode, x: &str) -> Option<Pieces> {
		let MathNode::Call { args, .. } = node else { return None };
		let pairs: Vec<_> = (args.as_chunks::<2>().0.iter())
			.map(|[v, c]| (v, isolated(c)))
			.collect();
		let line = Line::of(pairs.iter().map(|(_, c)| c)).filter(|l| l.x == MathNode::sym(x))?;
		let value = |cell| {
			pairs
				.iter()
				.find(|(_, c)| line.holds(c, cell))
				.map(|(v, _)| (*v).clone())
		};
		let values = (0..=2 * line.points.len()).map(value).collect();
		Some(Pieces {
			points: line.points,
			values,
		})
	}
}

/// A condition on one variable in its shortest form; `None` when it never holds.
pub(crate) fn joined(c: &MathNode) -> Option<MathNode> {
	let c = isolated(c);
	match Line::of(std::iter::once(&c)) {
		Some(line) => {
			let cells: Vec<_> = (0..=2 * line.points.len()).map(|i| line.holds(&c, i)).collect();
			line.condition(&cells)
		}
		None => Some(c),
	}
}

/// The pieces with those of an inner `piecewise` among them, under both conditions. `None`: where the inner one has
/// no value.
fn opened(pairs: &[(MathNode, MathNode)], last: Option<&MathNode>) -> Vec<(Option<MathNode>, MathNode)> {
	let always = MathNode::Constant(Constant::True);
	let mut all = Vec::new();
	for (v, c) in pairs.iter().map(|(v, c)| (v, c)).chain(last.map(|v| (v, &always))) {
		match v {
			MathNode::Call { name, args } if name == "piecewise" && args.len() % 2 == 0 => {
				let inner = args.as_chunks::<2>().0.iter();
				all.extend(
					inner.map(|[v, d]| (Some(v.clone()), MathNode::binary(BinaryOp::And, c.clone(), isolated(d)))),
				);
				all.push((None, c.clone()));
			}
			_ => all.push((Some(v.clone()), c.clone())),
		}
	}
	all
}

/// The last argument of each `when(condition,a,b,undecided)` whose condition stayed open.
pub(crate) fn undecided(t: Tree) -> Tree {
	match t {
		Tree::Op(name, args) => match args.as_slice() {
			[Tree::Ident(f), Tree::Vec(1, parts)] if name == "of" && f == "wu__" && parts.len() == 4 => {
				undecided(parts[3].clone())
			}
			_ => {
				let args: Vec<_> = args.into_iter().map(undecided).collect();
				// Where a piecewise has no value, a sum with it has none.
				let none = Tree::Ident("no__".into());
				if ["+", "-", "*", "/", "^"].contains(&name.as_str()) && args.contains(&none) {
					return none;
				}
				Tree::Op(name, args)
			}
		},
		Tree::Vec(kind, items) => Tree::Vec(kind, items.into_iter().map(undecided).collect()),
		t => t,
	}
}

fn comparison(op: BinaryOp) -> bool {
	is_relation(op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne)
}

/// The relation with its sides exchanged.
pub(crate) fn mirrored(op: BinaryOp) -> BinaryOp {
	match op {
		BinaryOp::Lt => BinaryOp::Gt,
		BinaryOp::Le => BinaryOp::Ge,
		BinaryOp::Gt => BinaryOp::Lt,
		BinaryOp::Ge => BinaryOp::Le,
		op => op,
	}
}

/// A condition with every relation solved for its variable where that is linear, and `0<x<2` as two relations.
pub(crate) fn isolated(c: &MathNode) -> MathNode {
	match c {
		MathNode::Prefix { op: PrefixOp::Not, arg } => negated(&isolated(arg)),
		MathNode::Binary { op, lhs, rhs } if comparison(*op) => {
			if let MathNode::Binary {
				op: inner, rhs: middle, ..
			} = lhs.as_ref()
				&& comparison(*inner)
			{
				let second = MathNode::binary(*op, middle.as_ref().clone(), rhs.as_ref().clone());
				return MathNode::binary(BinaryOp::And, isolated(lhs), isolated(&second));
			}
			let (Some(l), Some(r)) = (linear(lhs), linear(rhs)) else {
				let constant = matches!(rhs.as_ref(), MathNode::Symbol(_)) && free_names(lhs).is_empty();
				return if constant {
					MathNode::binary(mirrored(*op), rhs.as_ref().clone(), lhs.as_ref().clone())
				} else {
					c.clone()
				};
			};
			let (x, a, b) = (l.0.clone().or(r.0.clone()), l.1 - r.1, r.2 - l.2);
			match x {
				Some(x) if (l.0.is_none() || r.0.is_none() || l.0 == r.0) && !a.is_zero() => {
					let op = if a.is_negative() { mirrored(*op) } else { *op };
					MathNode::binary(op, x, fraction(&(b / a)))
				}
				_ => c.clone(),
			}
		}
		MathNode::Binary { op, .. } if matches!(op, BinaryOp::And | BinaryOp::Or) => {
			let mut terms = Vec::new();
			flatten_op(c, *op, &mut terms);
			let mut terms: Vec<_> = terms.iter().map(isolated).collect();
			// TI orders them by their variables: x=3 and y=2.
			terms.sort_by_key(|t| free_names(t).into_iter().min());
			terms
				.into_iter()
				.reduce(|a, b| MathNode::binary(*op, a, b))
				.unwrap_or_else(|| c.clone())
		}
		c => c.clone(),
	}
}

pub(crate) fn negated(c: &MathNode) -> MathNode {
	match c {
		MathNode::Prefix { op: PrefixOp::Not, arg } => arg.as_ref().clone(),
		MathNode::Binary { op, lhs, rhs } => {
			let not = match op {
				BinaryOp::Eq => BinaryOp::Ne,
				BinaryOp::Ne => BinaryOp::Eq,
				BinaryOp::Lt => BinaryOp::Ge,
				BinaryOp::Le => BinaryOp::Gt,
				BinaryOp::Gt => BinaryOp::Le,
				BinaryOp::Ge => BinaryOp::Lt,
				BinaryOp::And => return MathNode::binary(BinaryOp::Or, negated(lhs), negated(rhs)),
				BinaryOp::Or => return MathNode::binary(BinaryOp::And, negated(lhs), negated(rhs)),
				_ => return MathNode::prefix(PrefixOp::Not, c.clone()),
			};
			MathNode::binary(not, lhs.as_ref().clone(), rhs.as_ref().clone())
		}
		c => MathNode::prefix(PrefixOp::Not, c.clone()),
	}
}

/// `a*x+b` as (x, a, b), with fractions only; (none, 0, b) for a number.
fn linear(n: &MathNode) -> Option<(Option<MathNode>, BigRational, BigRational)> {
	let zero = BigRational::zero;
	Some(match n {
		MathNode::Number(Number::Integer(v)) => (None, zero(), BigRational::from_integer(BigInt::from(v.clone()))),
		MathNode::Symbol(_) => (Some(n.clone()), BigRational::one(), zero()),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => {
			let (x, a, b) = linear(arg)?;
			(x, -a, -b)
		}
		MathNode::Binary { op, lhs, rhs } => {
			let ((x, a, b), (y, c, d)) = (linear(lhs)?, linear(rhs)?);
			let both = x.is_some() && y.is_some();
			match op {
				BinaryOp::Add | BinaryOp::Sub if both && x != y => return None,
				BinaryOp::Add => (x.or(y), a + c, b + d),
				BinaryOp::Sub => (x.or(y), a - c, b - d),
				BinaryOp::Mul if !both => (x.or(y), &a * &d + &c * &b, b * d),
				BinaryOp::Div if y.is_none() && !d.is_zero() => (x, a / &d, b / d),
				_ => return None,
			}
		}
		_ => return None,
	})
}

fn fraction(v: &BigRational) -> MathNode {
	let int = |v: &BigInt| MathNode::Number(Number::Integer(v.magnitude().clone()));
	let n = if v.is_integer() {
		int(v.numer())
	} else {
		MathNode::binary(BinaryOp::Div, int(v.numer()), int(v.denom()))
	};
	if v.is_negative() { MathNode::negate(n) } else { n }
}

/// The number line of a variable that conditions compare with numbers only. Its cells are, from left to right, the
/// stretch before the first point, the point, the stretch up to the next one, and so on.
struct Line {
	x: MathNode,
	points: Vec<(f64, MathNode)>,
}

impl Line {
	fn of<'a>(conditions: impl Iterator<Item = &'a MathNode>) -> Option<Line> {
		let (mut x, mut points, mut fits) = (None, Vec::new(), true);
		for c in conditions {
			let mut stack = vec![c];
			while let Some(c) = stack.pop() {
				match c {
					MathNode::Binary {
						op: BinaryOp::And | BinaryOp::Or,
						lhs,
						rhs,
					} => stack.extend([lhs.as_ref(), rhs]),
					MathNode::Binary { op, lhs, rhs }
						if comparison(*op)
							&& matches!(lhs.as_ref(), MathNode::Symbol(_))
							&& x.get_or_insert_with(|| lhs.as_ref().clone()) == lhs.as_ref()
							&& number(rhs).is_some() =>
					{
						points.extend(number(rhs).map(|v| (v, rhs.as_ref().clone())));
					}
					MathNode::Constant(Constant::True | Constant::False) => {}
					_ => fits = false,
				}
			}
		}
		points.sort_by(|a, b| a.0.total_cmp(&b.0));
		// 10^17 and 10^17+1 have one decimal value.
		let exact = |n: &MathNode| linear(n).map(|(_, _, v)| v);
		fits &= !(points.windows(2)).any(|w| w[0].0 == w[1].0 && exact(&w[0].1) != exact(&w[1].1));
		points.dedup_by(|a, b| a.0 == b.0);
		x.filter(|_| fits).map(|x| Line { x, points })
	}

	/// Whether a condition holds in a cell.
	fn holds(&self, c: &MathNode, cell: usize) -> bool {
		let MathNode::Binary { op, lhs, rhs } = c else {
			return *c == MathNode::Constant(Constant::True);
		};
		match op {
			BinaryOp::And => return self.holds(lhs, cell) && self.holds(rhs, cell),
			BinaryOp::Or => return self.holds(lhs, cell) || self.holds(rhs, cell),
			_ => {}
		}
		let v = number(rhs).unwrap_or(f64::NAN);
		let point = 2 * self.points.iter().take_while(|p| p.0 < v).count() + 1;
		match op {
			BinaryOp::Lt => cell < point,
			BinaryOp::Le => cell <= point,
			BinaryOp::Gt => cell > point,
			BinaryOp::Ge => cell >= point,
			BinaryOp::Eq => cell == point,
			_ => cell != point,
		}
	}

	/// The cells as TI writes them: `x≠1 and x≠2`, `x<0 or x>2`, `x>2 and x≠3`. `None` when there are none.
	fn condition(&self, cells: &[bool]) -> Option<MathNode> {
		let relation = |op, point: usize| MathNode::binary(op, self.x.clone(), self.points[point].1.clone());
		let mut parts = Vec::new();
		let mut from = 0;
		while from < cells.len() {
			if !cells[from] {
				from += 1;
				continue;
			}
			let (mut to, mut holes) = (from, Vec::new());
			loop {
				if cells.get(to + 1) == Some(&true) {
					to += 1;
				} else if to % 2 == 0 && cells.get(to + 2) == Some(&true) {
					holes.push(relation(BinaryOp::Ne, to / 2));
					to += 2;
				} else {
					break;
				}
			}
			// An even cell is a stretch, without the point beside it.
			let below = (from > 0).then(|| (if from % 2 == 0 { BinaryOp::Lt } else { BinaryOp::Le }, (from - 1) / 2));
			let above =
				(to + 1 < cells.len()).then_some((if to % 2 == 0 { BinaryOp::Lt } else { BinaryOp::Le }, to / 2));
			let bounds = match (below, above) {
				(Some((_, a)), Some((_, b))) if from == to && a == b => Some(relation(BinaryOp::Eq, a)),
				(Some((o, a)), Some((p, b))) => Some(MathNode::binary(
					p,
					MathNode::binary(o, self.points[a].1.clone(), self.x.clone()),
					self.points[b].1.clone(),
				)),
				(Some((o, a)), None) => Some(relation(mirrored(o), a)),
				(None, Some((o, b))) => Some(relation(o, b)),
				(None, None) => None,
			};
			parts.push(
				(bounds.into_iter().chain(holes))
					.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
					.unwrap_or(MathNode::Constant(Constant::True)),
			);
			from = to + 1;
		}
		// TI writes a stretch between two points first: 1<x≤5 or x≤−1.
		parts.sort_by_key(|p| !matches!(p, MathNode::Binary { lhs, .. } if matches!(lhs.as_ref(), MathNode::Binary { op, .. } if comparison(*op))));
		parts.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
	}
}

/// The value of a real number without names.
fn number(n: &MathNode) -> Option<f64> {
	let approx = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	match evaluate(n, &NoEnvironment, &approx).ok()? {
		Value::Number(x) => Some(x.to_f64()).filter(|x| x.is_finite()),
		_ => None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_math::{parse, to_linear};

	#[test]
	fn pieces_without_a_point() {
		for (input, point, want) in [
			("piecewise(1,x=1,2,x≠1)", 1, "2"),
			("piecewise(x^2,x>0,5,x=0,−x,x<0)+1", 0, "piecewise(x^2,x>0,−x,x≤0)+1"),
			("piecewise(1,x=0,2,x=1,3,x≠0 and x≠1)", 0, "piecewise(2,x=1,3,x≠1)"),
			("piecewise(1,x=2,2,x≠2)", 1, "piecewise(1,x=2,2,x≠2)"),
			("piecewise(1,x≥1,2,x<1)", 1, "piecewise(1,x≥1,2,x<1)"),
			(
				"piecewise(1,x<1,2,x=1,3,1<x<3,4,x≥3)",
				1,
				"piecewise(1,x<1,3,1≤x<3,4,x≥3)",
			),
		] {
			let got = without_point(
				&parse(input).unwrap(),
				&parse("x").unwrap(),
				&MathNode::int(point),
				false,
			);
			assert_eq!(to_linear(&got), to_linear(&parse(want).unwrap()), "{input}");
		}
	}

	#[test]
	fn conditions_as_ti() {
		for (input, want) in [
			("piecewise(1,x+1=2)", "piecewise(1,x=1)"),
			("piecewise(1,2*x+3=7,5)", "piecewise(1,x=2,5,x≠2)"),
			("piecewise(1,3>x,3)", "piecewise(1,x<3,3,x≥3)"),
			("piecewise(1,−x>4,3)", "piecewise(1,x<−4,3,x≥−4)"),
			("piecewise(1,x<2,2,x>3,3)", "piecewise(1,x<2,2,x>3,3,2≤x≤3)"),
			("piecewise(1,x<2,2,x≤3,3)", "piecewise(1,x<2,2,2≤x≤3,3,x>3)"),
			(
				"piecewise(1,x<2,2,x=2,3,x=3,4)",
				"piecewise(1,x<2,2,x=2,3,x=3,4,x>2 and x≠3)",
			),
			("piecewise(1,x=1,2,x=2,3)", "piecewise(1,x=1,2,x=2,3,x≠1 and x≠2)"),
			("piecewise(1,x=1,2,x≠1,3)", "piecewise(1,x=1,2,x≠1)"),
			("piecewise(1,0<x and x<2,3)", "piecewise(1,0<x<2,3,x≤0 or x≥2)"),
			("piecewise(1,0<x<2,3)", "piecewise(1,0<x<2,3,x≤0 or x≥2)"),
			("piecewise(1,x<0 or x>2,3)", "piecewise(1,x<0 or x>2,3,0≤x≤2)"),
			("piecewise(1,x>1 and x≠3,2)", "piecewise(1,x>1 and x≠3,2,x≤1 or x=3)"),
			("piecewise(1,not(x<0),3)", "piecewise(1,x≥0,3,x<0)"),
			("piecewise(1,x=2 or x=3,2)", "piecewise(1,x=2 or x=3,2,x≠2 and x≠3)"),
			("piecewise(1,y=2 and x=3,4)", "piecewise(1,x=3 and y=2,4,x≠3 or y≠2)"),
			(
				"piecewise(1,x<1,piecewise(2,x<2,3,x≥2))",
				"piecewise(1,x<1,2,1≤x<2,3,x≥2)",
			),
			(
				"piecewise(piecewise(1,x<−1,2,x≥−1),x<0,3)",
				"piecewise(1,x<−1,2,−1≤x<0,3,x≥0)",
			),
			(
				"piecewise(1,x=1,piecewise(2,x=2,3,x≠2))",
				"piecewise(1,x=1,2,x=2,3,x≠1 and x≠2)",
			),
			("piecewise(piecewise(1,x<−1),x<0,3)", "piecewise(1,x<−1,3,x≥0)"),
			(
				"piecewise(1,−1<x≤1 or x>5,0)",
				"piecewise(1,−1<x≤1 or x>5,0,1<x≤5 or x≤−1)",
			),
			("piecewise(1,x>1 and x<0,0)", "0"),
			("piecewise(1,x>1,2,true)", "piecewise(1,x>1,2,x≤1)"),
			("piecewise(1,false,2,x>1)", "piecewise(2,x>1)"),
			(
				"piecewise(1,x=100000000000000000,2,x=100000000000000001)",
				"piecewise(1,x=100000000000000000,2,x=100000000000000001)",
			),
			("piecewise(1,x=y,2)", "piecewise(1,x=y,2,x≠y)"),
			("piecewise(1,x^2=4,2)", "piecewise(1,x^2=4,2,x^2≠4)"),
			("piecewise(1,abs(x)<2,2)", "piecewise(1,abs(x)<2,2,abs(x)≥2)"),
			("piecewise(1,x,2)", "piecewise(1,x,2,not x)"),
			("piecewise(1,{1,2}=x,2)", "piecewise(1,x={1,2},2,x≠{1,2})"),
			("piecewise(1,x<√(2),2)", "piecewise(1,x<√(2),2,x≥√(2))"),
		] {
			let Ok(MathNode::Call { args, .. }) = parse(input) else {
				panic!("{input}")
			};
			let (pairs, last) = args.as_chunks::<2>();
			let pairs = pairs.iter().map(|[v, c]| (v.clone(), c.clone())).collect();
			let got = piecewise(pairs, last.first().cloned());
			assert_eq!(to_linear(&got), to_linear(&parse(want).unwrap()), "{input}");
		}
	}
}
