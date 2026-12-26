//! Actions ▸ Calculate: a text as an expression of numbers picked on the page, and of the problem's own variables and
//! functions, which it reads without asking.

use std::collections::{BTreeSet, HashMap};

use nspire_math::eval::{Environment, Num, UserFunction, Value};
use nspire_math::{BinaryOp, MathNode, PostfixOp, name_key};

use super::{CALLS, FigObject, Geometry, WORK, approximate, conditions, formula_node, pay};
use crate::sym::{VarKind, Variable};
use crate::xml::{Element, Node};
use crate::{Error, invalid};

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

	/// The names that `expr` reads, also those in the functions it calls, as [`name_key`] gives them.
	pub fn reads(&self, expr: &Expression) -> BTreeSet<String> {
		let mut out = BTreeSet::new();
		for n in expr.names.iter().map(|(n, _)| name_key(n)) {
			if let Some(f) = self.functions.get(&n) {
				let own: Vec<String> = f.params.iter().map(|p| name_key(p)).collect();
				out.extend(crate::deps::symbols(&f.body).into_iter().filter(|s| !own.contains(s)));
			}
			out.insert(n);
		}
		out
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

impl Geometry {
	/// The number that free text `id` is, after the name of its variable; none for a text that says more.
	pub fn typed_number(&self, id: u32) -> Option<f64> {
		let text = self.free_text(id)?;
		let name = self.number_of(id).map(|n| n.prefix()).unwrap_or_default();
		super::number(text.strip_prefix(&name).unwrap_or(text)).filter(|v| v.is_finite())
	}
}

/// `values` with the number of each text among them, the objects of the numbers that no text has yet (TI's `num_`,
/// which a `text_ref` ties to its text), and the next free id.
pub(super) fn typed_numbers(
	p: &str,
	page: &Geometry,
	values: &[u32],
	mut next: u32,
) -> Result<(Vec<u32>, String, u32), Error> {
	let mut body = String::new();
	let mut made: HashMap<u32, u32> = HashMap::new();
	let mut out = Vec::new();
	for &id in values {
		let Some(v) = page.typed_number(id) else {
			out.push(id);
			continue;
		};
		let is_number = |id: u32| page.objects.iter().any(|o| o.id == id && o.constructor == "num_");
		let old = page.objects.iter().find_map(|o| match o.parents[..] {
			[text, n] if o.class == "text_ref" && text == id && is_number(n) => Some(n),
			_ => None,
		});
		if let Some(n) = old.or_else(|| made.get(&id).copied()) {
			out.push(n);
			continue;
		}
		let after = next.checked_add(2).filter(|n| n.checked_add(4).is_some());
		let after = after.ok_or_else(|| invalid("the page has no free object id"))?;
		body += &format!(
			"<{p}:number><{p}:id>{next}</{p}:id><{p}:num_><{p}:rstv>0</{p}:rstv><{p}:aani>0</{p}:aani><{p}:aanb>0</{p}:aanb>\
			<{p}:sg>0</{p}:sg></{p}:num_><{p}:num>{v}</{p}:num><{p}:cpr>1</{p}:cpr><{p}:anst>0</{p}:anst><{p}:apre>9</{p}:apre>\
			<{p}:aloc>0</{p}:aloc><{p}:asho>1</{p}:asho><{p}:acol>0</{p}:acol><{p}:tge></{p}:tge><{p}:anfc>1</{p}:anfc>\
			<{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>{t}</{p}:number>\
			<{p}:text_ref><{p}:id>{r}</{p}:id><{p}:par>{id} {next} </{p}:par><{p}:r_textref></{p}:r_textref><{p}:tid>1</{p}:tid>\
			<{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{t}</{p}:text_ref>",
			r = next + 1,
			v = super::n(v),
			t = super::tail(p),
		);
		made.insert(id, next);
		out.push(next);
		next = after;
	}
	Ok((out, body, next))
}

/// Corrects the results that versions 1.0.x wrote: they named the first picked number for every name.
pub(crate) fn mend_results(e: &mut Element) {
	if e.local_name() != "number" {
		e.children
			.iter_mut()
			.filter_map(Node::as_element_mut)
			.for_each(mend_results);
		return;
	}
	let words = |e: &Element, k: &str| -> Vec<String> {
		let text = e.elements().find(|c| c.local_name() == k).map(Element::text);
		text.unwrap_or_default().split_whitespace().map(str::to_owned).collect()
	};
	// The expression, then the numbers. One picked twice is there once.
	let numbers: Vec<String> = words(e, "par").into_iter().skip(1).collect();
	let Some(calc) = (e.children.iter_mut())
		.filter_map(Node::as_element_mut)
		.find(|c| c.local_name() == "calc")
	else {
		return;
	};
	let names = words(calc, "vars").len();
	let first = words(calc, "iobj");
	if names < 2 || numbers.len() != names || first.len() != names || first.iter().any(|i| i != "1") {
		return;
	}
	let which = (1..=names).map(|i| format!("{i} ")).collect::<String>();
	let mut parts = calc.children.iter_mut().filter_map(Node::as_element_mut);
	if let Some(iobj) = parts.find(|c| c.local_name() == "iobj") {
		iobj.set_text(&which);
	}
}

/// The names of result `o` whose values are its picked numbers, TI's `vars` with `type` 0, and which of the numbers
/// each has (`iobj`, from 1).
pub(super) fn picked(o: &FigObject) -> Vec<(&str, usize)> {
	let words = |k: &str| {
		o.params
			.iter()
			.find(|(p, _)| p == k)
			.map_or("", |(_, v)| v)
			.split_whitespace()
	};
	let kinds = words("type").chain(std::iter::repeat("0"));
	let mut which = words("iobj").map(|i| i.parse().unwrap_or(0));
	(words("vars").zip(kinds))
		.filter(|(_, t)| *t == "0")
		.enumerate()
		.map(|(i, (n, _))| (n, which.next().unwrap_or(i + 1)))
		.collect()
}
