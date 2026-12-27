//! The sizes of the matrices in an entry. The engine takes a matrix with one row for a list: it multiplies two of them
//! element by element, adds up the elements of one, and reads `m[1,2]` as two elements.

use super::*;

/// Definitions inside each other that the search follows.
const DEPTH: usize = 40;

/// Functions of a square matrix.
const SQUARE: [&str; 10] = ["det", "trace", "sin", "cos", "tan", "sinh", "cosh", "tanh", "ln", "exp"];

/// Functions that work down each column.
const COLUMNS: [&str; 5] = ["sum", "product", "max", "min", "cumulativesum"];

#[derive(Clone, Copy, PartialEq)]
enum Shape {
	Single,
	Matrix(usize, usize),
	Unknown,
}

impl GiacCas {
	/// `n` with the elements and the sums of its matrices with one row worked out.
	///
	/// # Errors
	/// TI's, for a product or a power of matrices whose sizes do not go together.
	pub(super) fn sized(&self, n: &MathNode) -> Result<MathNode, CasError> {
		let (mut lists, mut matrices) = (false, false);
		walk_shapes(n, &self.vars, &mut Vec::new(), &mut lists, &mut matrices);
		if matrices { self.sized_parts(n) } else { Ok(n.clone()) }
	}

	fn sized_parts(&self, n: &MathNode) -> Result<MathNode, CasError> {
		let choice = matches!(top_call(n).as_deref(), Some("when" | "piecewise"));
		let n = map_children(n, |c| match self.sized_parts(c) {
			// The branch may not count.
			Err(_) if choice => Ok(c.clone()),
			r => r,
		})?;
		match &n {
			MathNode::Index { base, indices } => {
				let Shape::Matrix(1, columns) = self.shape(base, DEPTH) else {
					return Ok(n);
				};
				let whole = |i: &MathNode| match i {
					MathNode::Number(nspire_math::Number::Integer(i)) => usize::try_from(i).ok(),
					_ => None,
				};
				let element = |j| self.element(base, 0, j, DEPTH);
				let found = match indices.iter().map(whole).collect::<Option<Vec<_>>>().as_deref() {
					Some([1]) => (0..columns)
						.map(element)
						.collect::<Option<_>>()
						.map(|r| MathNode::Matrix(vec![r])),
					Some([1, j]) if (1..=columns).contains(j) => element(j - 1),
					Some([_] | [_, _]) => return Err(CasError::ti(230)),
					_ => None,
				};
				Ok(found.unwrap_or(n))
			}
			MathNode::Binary { op, lhs, rhs } if matches!(op, BinaryOp::Mul | BinaryOp::Pow) => {
				match (op, self.shape(lhs, DEPTH), self.shape(rhs, DEPTH)) {
					(BinaryOp::Mul, Shape::Matrix(_, a), Shape::Matrix(b, _)) if a != b => Err(CasError::ti(230)),
					(BinaryOp::Pow, Shape::Matrix(a, b), Shape::Single)
					| (BinaryOp::Pow, Shape::Single, Shape::Matrix(a, b))
						if a != b =>
					{
						Err(CasError::ti(232))
					}
					// The engine takes [[x][y]]*[[a,b]] for a product of lists. In numbers it is worked out here.
					(BinaryOp::Mul, Shape::Matrix(rows, 1), Shape::Matrix(1, columns))
						if !(contains_float(&n) && free_names(&n).is_empty())
							&& !calculus::holds(&n, &|c| top_call(c).is_some_and(|name| is_random(&name))) =>
					{
						let row = |i| (0..columns).map(|j| self.element(&n, i, j, DEPTH)).collect();
						let all: Option<Vec<Vec<_>>> = (0..rows).map(row).collect();
						Ok(all.map_or(n, MathNode::Matrix))
					}
					_ => Ok(n),
				}
			}
			MathNode::Call { name, args } if self.find(name).is_none() => {
				let lower = name.to_lowercase();
				match (args.first().map(|a| self.shape(a, DEPTH)), args.len()) {
					(Some(Shape::Matrix(a, b)), 1) if a != b && SQUARE.contains(&lower.as_str()) => {
						Err(CasError::ti(232))
					}
					(Some(Shape::Matrix(1, 1)), 1) if lower == "trace" => {
						Ok(self.element(&args[0], 0, 0, DEPTH).unwrap_or(n))
					}
					(Some(Shape::Matrix(1, _)), 1) if COLUMNS.contains(&lower.as_str()) => Ok(args[0].clone()),
					(Some(Shape::Matrix(a, b)), 4) if a != b && lower == PRODUCT => Err(CasError::ti(230)),
					_ => Ok(n),
				}
			}
			_ => Ok(n),
		}
	}

	fn shape(&self, n: &MathNode, depth: usize) -> Shape {
		use BinaryOp::{Add, Div, DotDiv, DotMul, DotPow, Mul, Pow, Sub};
		use Shape::{Matrix, Single, Unknown};
		let Some(depth) = depth.checked_sub(1) else {
			return Unknown;
		};
		let of = |n: &MathNode| self.shape(n, depth);
		match n {
			MathNode::Number(_) | MathNode::Constant(_) => Single,
			MathNode::Symbol(v) => match self.find(v) {
				None => Single,
				Some(Definition::Value(value)) => of(value),
				_ => Unknown,
			},
			MathNode::Matrix(rows) => Matrix(rows.len(), rows.first().map_or(0, Vec::len)),
			MathNode::Prefix {
				op: PrefixOp::Neg, arg, ..
			} => of(arg),
			MathNode::Postfix { op, arg } => match (op, of(arg)) {
				(PostfixOp::Transpose, Matrix(r, c)) => Matrix(c, r),
				(_, Single) => Single,
				_ => Unknown,
			},
			MathNode::Index { base, indices } => match (of(base), indices.len()) {
				(Matrix(_, c), 1) => Matrix(1, c),
				(Matrix(..), 2) => Single,
				_ => Unknown,
			},
			MathNode::Call { name, args } => match self.body_with(name, args) {
				Some(body) => of(&body),
				None if self.find(name).is_some() => Unknown,
				None => match (name.to_lowercase().as_str(), args.first().map(of)) {
					(lower, Some(Matrix(r, c))) if [SUM, PRODUCT].contains(&lower) => Matrix(r, c),
					(lower, Some(Matrix(_, c))) if COLUMNS[..4].contains(&lower) && args.len() == 1 => Matrix(1, c),
					("sin" | "cos" | "tan" | "ln" | "exp" | "abs" | "√", Some(Single)) if args.len() == 1 => Single,
					_ => Unknown,
				},
			},
			MathNode::Binary { op, lhs, rhs } => match (op, of(lhs), of(rhs)) {
				(Add | Sub | Mul | Div | Pow, Single, Single) => Single,
				(Mul, Single, m @ Matrix(..)) | (Mul | Div, m @ Matrix(..), Single) => m,
				(Mul, Matrix(r, _), Matrix(_, c)) => Matrix(r, c),
				(Add | Sub | DotMul | DotDiv | DotPow, a @ Matrix(..), b) if a == b => a,
				(DotMul | DotDiv | DotPow, m @ Matrix(..), Single) | (DotMul | DotDiv | DotPow, Single, m) => m,
				(Pow, Matrix(r, c), Single) if r == c => Matrix(r, c),
				_ => Unknown,
			},
			_ => Unknown,
		}
	}

	/// The body of a stored function with these arguments in.
	fn body_with(&self, name: &str, args: &[MathNode]) -> Option<MathNode> {
		match self.find(name)? {
			Definition::Function { params, body } if params.len() == args.len() => {
				with_free_arguments(&working_body(body), params, args)
			}
			_ => None,
		}
	}

	/// The element of a matrix as it is written; `None` where that takes a calculation.
	fn element(&self, n: &MathNode, row: usize, column: usize, depth: usize) -> Option<MathNode> {
		let depth = depth.checked_sub(1)?;
		let of = |n: &MathNode| self.element(n, row, column, depth);
		match n {
			MathNode::Matrix(rows) => rows.get(row)?.get(column).cloned(),
			MathNode::Symbol(v) => match self.find(v)? {
				Definition::Value(value) => of(value),
				_ => None,
			},
			MathNode::Call { name, args } => of(&self.body_with(name, args)?),
			MathNode::Prefix { op: PrefixOp::Neg, arg } => of(arg).map(MathNode::negate),
			MathNode::Postfix {
				op: PostfixOp::Transpose,
				arg,
			} => self.element(arg, column, row, depth),
			MathNode::Binary { op, lhs, rhs } => {
				let (l, r) = match (op, self.shape(lhs, depth), self.shape(rhs, depth)) {
					(BinaryOp::Add | BinaryOp::Sub, a @ Shape::Matrix(..), b) if a == b => (of(lhs)?, of(rhs)?),
					(BinaryOp::Mul, Shape::Single, Shape::Matrix(..)) => (lhs.as_ref().clone(), of(rhs)?),
					(BinaryOp::Mul | BinaryOp::Div, Shape::Matrix(..), Shape::Single) => {
						(of(lhs)?, rhs.as_ref().clone())
					}
					(BinaryOp::Mul, Shape::Matrix(_, inner), Shape::Matrix(..)) => {
						let term = |k| {
							let (l, r) = (self.element(lhs, row, k, depth)?, self.element(rhs, k, column, depth)?);
							Some(MathNode::binary(BinaryOp::Mul, l, r))
						};
						let terms: Option<Vec<_>> = (0..inner).map(term).collect();
						return terms?.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Add, a, b));
					}
					_ => return None,
				};
				Some(MathNode::binary(*op, l, r))
			}
			_ => None,
		}
	}
}
