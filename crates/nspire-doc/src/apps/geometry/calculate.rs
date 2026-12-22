//! Actions ▸ Calculate: a text as an expression of numbers picked on the page, and of the problem's own variables and
//! functions, which it reads without asking.

use std::collections::HashMap;

use nspire_math::eval::{Environment, Num, UserFunction, Value};
use nspire_math::{BinaryOp, MathNode, PostfixOp, name_key};

use super::{CALLS, FigObject, WORK, approximate, conditions, formula_node, pay};
use crate::sym::{VarKind, Variable};

/// Functions of numbers beside [`CALLS`].
const MORE_CALLS: [&str; 13] = [
	"round", "floor", "ceiling", "int", "iPart", "fPart", "sign", "mod", "remain", "intDiv", "gcd", "lcm", "root",
];
/// What a factorial or a combination costs beside a character: up to 2000 long products.
const PRODUCT: usize = 20_000;

/// The numbers and the functions of the problem that a page's expressions read.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Known {
	numbers: HashMap<String, f64>,
	functions: HashMap<String, Function>,
}

#[derive(Debug, Clone, PartialEq)]
struct Function {
	params: Vec<String>,
	body: MathNode,
	cost: usize,
}

/// An expression that Calculate takes.
pub(super) struct Expression {
	node: MathNode,
	/// Its names in TI's order, the alphabet's, and whether the problem has each.
	pub names: Vec<(String, bool)>,
	/// What one evaluation costs.
	pub cost: usize,
}

impl Expression {
	/// The names whose values are picked on the page.
	pub fn asked(&self) -> impl Iterator<Item = &str> {
		self.names.iter().filter(|(_, known)| !known).map(|(n, _)| n.as_str())
	}
}

struct Given<'k> {
	known: &'k Known,
	values: HashMap<String, f64>,
}

impl Environment for Given<'_> {
	fn variable(&self, name: &str) -> Option<Value> {
		let key = name_key(name);
		let v = self.values.get(&key).or_else(|| self.known.numbers.get(&key))?;
		Some(Value::Number(Num::Approx(*v)))
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		let f = self.known.functions.get(&name_key(name))?;
		Some(UserFunction {
			params: f.params.clone(),
			body: f.body.clone(),
		})
	}
}

impl Known {
	pub fn new(vars: &[Variable]) -> Known {
		// Bodies are read without functions: one that calls another could call itself.
		let numbers = Known {
			numbers: conditions::numbers(vars),
			functions: HashMap::new(),
		};
		let mut functions = HashMap::new();
		let mut budget = WORK;
		for v in vars.iter().filter(|v| v.kind == VarKind::Function) {
			if !pay(&mut budget, 1000 + v.value.len()) {
				break;
			}
			let params = v.param_names();
			let Some(body) = numbers.read(&v.value) else { continue };
			if body.asked().all(|n| params.iter().any(|p| name_key(p) == name_key(n))) {
				let function = Function {
					params,
					body: body.node,
					cost: body.cost,
				};
				functions.insert(name_key(&v.name), function);
			}
		}
		Known { functions, ..numbers }
	}

	/// `text` as an expression of numbers; none for anything else. Sequences, stores and other calls are refused: a
	/// foreign file must not start an evaluation that runs for minutes.
	pub fn read(&self, text: &str) -> Option<Expression> {
		let node = formula_node(text)?;
		let mut names: Vec<(String, bool)> = Vec::new();
		let mut name = |n: &str, known: bool| {
			if !names.iter().any(|(m, _)| name_key(m) == name_key(n)) {
				names.push((n.to_owned(), known));
			}
		};
		let mut cost = 1000 + text.len();
		let mut stack = vec![&node];
		while let Some(n) = stack.pop() {
			match n {
				MathNode::Number(_) | MathNode::Constant(_) => {}
				MathNode::Symbol(s) => name(s, self.numbers.contains_key(&name_key(s))),
				MathNode::Prefix { arg, .. } => stack.push(arg),
				MathNode::Postfix { op, arg } => {
					match op {
						PostfixOp::Factorial => cost += PRODUCT,
						PostfixOp::Percent | PostfixOp::Degree | PostfixOp::Radian | PostfixOp::Gradian => {}
						_ => return None,
					}
					stack.push(arg);
				}
				MathNode::Binary {
					op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Pow,
					lhs,
					rhs,
				} => stack.extend([&**lhs, &**rhs]),
				MathNode::Call { name: f, args } => {
					let is = |names: &[&str]| names.iter().any(|c| c.eq_ignore_ascii_case(f));
					if let (true, [MathNode::List(items)]) =
						(is(&["sum", "product", "mean", "min", "max"]), args.as_slice())
					{
						stack.extend(items);
						continue;
					}
					if is(&["nCr", "nPr"]) {
						cost += PRODUCT;
					} else if !is(&CALLS) && !is(&MORE_CALLS) {
						let own = self
							.functions
							.get(&name_key(f))
							.filter(|o| o.params.len() == args.len())?;
						cost += own.cost;
						name(f, true);
					}
					stack.extend(args);
				}
				_ => return None,
			}
		}
		names.sort_by_key(|(n, _)| name_key(n));
		Some(Expression { node, names, cost })
	}

	/// The value of `expr` with `values` for the names in `asked`; none when it is not one real number.
	pub fn value<'n>(&self, expr: &Expression, asked: impl Iterator<Item = &'n str>, values: &[f64]) -> Option<f64> {
		let given = Given {
			known: self,
			values: asked.map(name_key).zip(values.iter().copied()).collect(),
		};
		match approximate(&expr.node, &given)? {
			Value::Number(n) => Some(n.to_f64()).filter(|v| v.is_finite()),
			_ => None,
		}
	}
}

/// The names of result `o` whose values are its picked numbers, in the order of these: TI's `vars` with `type` 0.
pub(super) fn picked(o: &FigObject) -> Vec<&str> {
	let words = |k: &str| {
		o.params
			.iter()
			.find(|(p, _)| p == k)
			.map_or("", |(_, v)| v)
			.split_whitespace()
	};
	let kinds = words("type").chain(std::iter::repeat("0"));
	words("vars")
		.zip(kinds)
		.filter(|(_, t)| *t == "0")
		.map(|(n, _)| n)
		.collect()
}
