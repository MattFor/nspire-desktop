//! Giac result tree → TI [`MathNode`], in TI's display forms.
//!
//! The rules come from TI's displays (the reference guide and the oracle runs):
//! - sums keep Giac's term order; a negative term becomes a subtraction (`x-1`, not `x+-1`);
//! - products put the numeric coefficient first and `𝒊` last, and become fractions over the negative powers
//!   (`x/2`, `(√(3))/2*𝒊`, `1/(x+1)`);
//! - `x^(1/2)` is `√(x)`, `exp(x)` is `ℯ^x`, inverse trigonometric functions are `sin⁻¹` …;
//! - complex numbers are `a+b·𝒊`, booleans `true`/`false`, `infinity` `∞`.
//!
//! Anything the converter does not recognise is an error, never Giac text.

use super::radicals::{Root as RootKey, root_key};
use super::translate::{decoded_text, demangle};
use super::tree::{LIST_SUBTYPE, Tree};
use crate::engine::visit;
use crate::error::CasError;
use nspire_math::format::{AngleMode, DisplaySettings};
use nspire_math::{
	BinaryOp, Constant, DERIVATIVE, Decimal, INTEGRAL, MathNode, Number, PRODUCT, PostfixOp, PrefixOp, SQRT, SUM,
};
use num_bigint::{BigInt, BigUint};
use num_rational::{BigRational, Ratio};
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::cmp::Reverse;

type Res = Result<MathNode, CasError>;

/// Marks an arbitrary constant fresh from Giac (`𝑛#0`, `𝑐#1`); the engine numbers them per problem as TI does.
pub(crate) const FRESH: char = '#';

/// Conversion context.
pub(crate) struct Back<'a> {
	pub(crate) settings: &'a DisplaySettings,
	/// A flat Giac vector is a TI vector (one-row matrix) rather than a list.
	pub(crate) flat_is_vector: bool,
	/// Keep `ln(a)/ln(b)` (`▶ln`) and `ℯ^x-ℯ^(-x)` (`▶exp`) instead of TI's usual `log(a,b)` and `2*sinh(x)`.
	pub(crate) keep_ln: bool,
	/// Keep Giac's factor order (the form commands, whose order follows their variable).
	pub(crate) keep_order: bool,
}

fn odd(what: &str) -> CasError {
	CasError::Unsupported(format!("engine result {what}"))
}

/// `n` as a TI integer node (negation outside).
pub(crate) fn int_node(v: &BigInt) -> MathNode {
	let n = MathNode::Number(Number::Integer(v.magnitude().clone()));
	if v.is_negative() { MathNode::negate(n) } else { n }
}

fn is_negative(n: &MathNode) -> bool {
	matches!(
		n,
		MathNode::Prefix {
			op: nspire_math::PrefixOp::Neg,
			..
		}
	)
}

fn strip_neg(n: MathNode) -> MathNode {
	match n {
		MathNode::Prefix {
			op: nspire_math::PrefixOp::Neg,
			arg,
		} => *arg,
		other => other,
	}
}

/// A Giac float text (`0.5`, `1`, `-6.6e+19`, `0.1234567890123450e15`, `inf`) as a TI number.
/// Lambert W of x (principal branch, or the -1 branch for -1/e≤x<0) by Halley's iteration; `None` outside its domain.
fn lambert_w(x: f64, lower: bool) -> Option<f64> {
	let e = std::f64::consts::E;
	if x < -1.0 / e || (lower && x >= 0.0) || !x.is_finite() {
		return None;
	}
	let mut w = if lower {
		(-x).ln().min(-1.0) - 1.0
	} else if x < 1.0 {
		0.0
	} else {
		x.ln() - x.ln().ln().max(0.0)
	};
	for _ in 0..100 {
		let ew = w.exp();
		let f = w * ew - x;
		let step = f / (ew * (w + 1.0) - (w + 2.0) * f / (2.0 * w + 2.0));
		w -= step;
		if step.abs() <= 1e-15 * (1.0 + w.abs()) {
			break;
		}
	}
	Some(w)
}

pub(crate) fn float_node(text: &str) -> Option<MathNode> {
	let (mut neg, body) = match text.strip_prefix('-') {
		Some(rest) => (true, rest),
		None => (false, text),
	};
	let node = match body {
		"inf" | "infinity" => MathNode::Constant(Constant::Infinity),
		"nan" | "undef" => return Some(MathNode::Constant(Constant::Undef)),
		_ => {
			let (mantissa, exp) = match body.find(['e', 'E']) {
				Some(k) => (&body[..k], body[k + 1..].trim_start_matches('+').parse::<i64>().ok()?),
				None => (body, 0),
			};
			let (int, mut frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
			// Giac writes a tiny negative number as 0.-00000000000000.
			if let Some(rest) = frac.strip_prefix('-') {
				(neg, frac) = (!neg, rest);
			}
			if int.is_empty() && frac.is_empty() || !int.chars().chain(frac.chars()).all(|c| c.is_ascii_digit()) {
				return None;
			}
			let digits = BigUint::parse_bytes(format!("{int}{frac}").as_bytes(), 10).unwrap_or_default();
			// approx() works with up to 480 digits: TI's 14 of them. A number of the engine's own has at most 17.
			let length = digits.to_string().len() as u32;
			let extra = if length > 17 { length - 14 } else { 0 };
			let unit = BigUint::from(10u32).pow(extra);
			let mut digits = (digits + &unit / 2u32) / unit;
			// Giac cuts 0.001 to 0.00099999999999999, and only that.
			if length >= 14 && frac.starts_with("000") && digits.to_string().bytes().all(|b| b == b'9') {
				digits += 1u32;
			}
			MathNode::Number(Number::Float(Decimal::new(
				digits,
				exp - frac.len() as i64 + i64::from(extra),
			)))
		}
	};
	let zero = matches!(&node, MathNode::Number(Number::Float(d)) if d.is_zero());
	Some(if neg && !zero { MathNode::negate(node) } else { node })
}

/// One factor of a product, sorted into numerator, denominator and the imaginary unit.
#[derive(Default)]
struct Factors {
	negative: bool,
	num_coef: BigInt,
	den_coef: BigInt,
	float_coef: Option<MathNode>,
	num: Vec<MathNode>,
	den: Vec<MathNode>,
	imaginary: bool,
}

/// A complex number with whole or fractional parts, worked out: `(1+𝒊)/3`, `1/(2+3*𝒊)`.
fn gaussian(t: &Tree) -> Option<(BigRational, BigRational)> {
	let real = |v: BigRational| (v, BigRational::zero());
	Some(match t {
		Tree::Int(v) => real(BigRational::from(v.clone())),
		Tree::Rat(n, d) if !d.is_zero() => real(BigRational::new(n.clone(), d.clone())),
		Tree::Complex(re, im) => (gaussian(re)?.0, gaussian(im)?.0),
		Tree::Op(name, args) => {
			let inverse = |(a, b): (BigRational, BigRational)| {
				let size = &a * &a + &b * &b;
				(!size.is_zero()).then(|| (&a / &size, -b / &size))
			};
			let times = |x: &(BigRational, BigRational), y: &(BigRational, BigRational)| {
				(&x.0 * &y.0 - &x.1 * &y.1, &x.0 * &y.1 + &x.1 * &y.0)
			};
			match (name.as_str(), args.as_slice()) {
				("/", [a, b]) => times(&gaussian(a)?, &inverse(gaussian(b)?)?),
				("inv", [a]) => inverse(gaussian(a)?)?,
				("-", [a]) => {
					let (re, im) = gaussian(a)?;
					(-re, -im)
				}
				("*", [a, rest @ ..]) => rest
					.iter()
					.try_fold(gaussian(a)?, |acc, b| Some(times(&acc, &gaussian(b)?)))?,
				("^", [a, Tree::Int(k)]) => {
					let k = k.to_i32().filter(|k| k.abs() <= 64)?;
					let a = gaussian(a)?;
					let power = (0..k.abs()).fold(real(BigRational::one()), |acc, _| times(&acc, &a));
					if k < 0 { inverse(power)? } else { power }
				}
				_ => return None,
			}
		}
		_ => return None,
	})
}

/// `(u+2)!` as TI writes it, `(u+1)*(u+2)*u!`, and `(u-1)!` as `u!/u`. A larger offset stays: `(u+3)!`. Γ(u+1) is `u!`.
fn factorial(name: &str, args: &[Tree]) -> Option<Tree> {
	let gamma = name == "Gamma";
	if !gamma && name != "!" && name != "factorial" {
		return None;
	}
	let [arg] = args else { return None };
	let mut terms = Vec::new();
	flatten_sum(std::slice::from_ref(arg), &mut terms);
	let (whole, rest): (Vec<&Tree>, Vec<&Tree>) = terms.into_iter().partition(|t| matches!(t, Tree::Int(_)));
	let rest: Vec<Tree> = rest.into_iter().cloned().collect();
	let count = whole.len();
	let offset: BigInt = whole
		.into_iter()
		.map(|t| {
			if let Tree::Int(v) = t {
				v.clone()
			} else {
				BigInt::zero()
			}
		})
		.sum::<BigInt>()
		- i32::from(gamma);
	let split = offset.magnitude() <= &BigUint::from(2u8);
	if rest.is_empty() || !gamma && count < 2 && (offset.is_zero() || !split) {
		return None;
	}
	let plus = |k: BigInt| match rest.as_slice() {
		[one] if k.is_zero() => one.clone(),
		_ => {
			let mut sum = rest.clone();
			sum.extend(Some(Tree::Int(k)).filter(|k| *k != Tree::Int(BigInt::zero())));
			Tree::Op("+".into(), sum)
		}
	};
	let call = |t: Tree| Tree::Op("!".into(), vec![t]);
	if !split {
		return Some(call(plus(offset)));
	}
	let k = offset.to_i32().unwrap_or_default();
	let mut factors: Vec<Tree> = (1..=k).map(|j| plus(j.into())).collect();
	factors.extend((k + 1..=0).map(|j| Tree::Op("inv".into(), vec![plus(j.into())])));
	factors.push(call(plus(BigInt::zero())));
	Some(match factors.len() {
		1 => factors.swap_remove(0),
		_ => Tree::Op("*".into(), factors),
	})
}

/// The engine's name for a void element.
pub(crate) const VOID: &str = "vd__";

fn names_void(t: &Tree) -> bool {
	match t {
		Tree::Ident(n) => n == VOID,
		Tree::Op(_, args) | Tree::Vec(_, args) => args.iter().any(names_void),
		Tree::Complex(a, b) => names_void(a) || names_void(b),
		_ => false,
	}
}

/// Each element worked out from a void one is void.
fn spread_void(t: &Tree) -> Tree {
	match t {
		Tree::Vec(kind, items) => Tree::Vec(*kind, items.iter().map(spread_void).collect()),
		t if names_void(t) => Tree::Ident(VOID.into()),
		t => t.clone(),
	}
}

fn fraction_tree(v: BigRational) -> Tree {
	if v.is_integer() {
		Tree::Int(v.to_integer())
	} else {
		Tree::Rat(v.numer().clone(), v.denom().clone())
	}
}

impl Back<'_> {
	/// Convert a whole result.
	pub(crate) fn node(&self, t: &Tree) -> Res {
		if names_void(t) {
			return self.convert(&spread_void(t), 0);
		}
		self.convert(t, 0)
	}

	fn convert(&self, t: &Tree, depth: u32) -> Res {
		if depth > 500 {
			return Err(odd("too deep"));
		}
		let d = depth + 1;
		if let Some((re, im)) = gaussian(t).filter(|(_, im)| !im.is_zero()) {
			return self.complex(&fraction_tree(re), &fraction_tree(im), d);
		}
		Ok(match t {
			Tree::Int(v) => int_node(v),
			Tree::Rat(n, den) => MathNode::binary(BinaryOp::Div, int_node(n), int_node(den)),
			Tree::Float(text) => float_node(text).ok_or_else(|| odd(text))?,
			Tree::Complex(re, im) => self.complex(re, im, d)?,
			Tree::Ident(name) => self.ident(name)?,
			Tree::Str(s) => MathNode::Str(decoded_text(s)),
			Tree::Vec(subtype, items) => self.vector(*subtype, items, d)?,
			Tree::Op(name, args) => self.op(name, args, d)?,
			Tree::Func => return Err(odd("function")),
			Tree::Raw(text) => return Err(odd(text)),
		})
	}

	fn ident(&self, name: &str) -> Res {
		if let Some(ti) = demangle(name) {
			return Ok(match ti.trim_end_matches(crate::engine::HELD) {
				"∞" => MathNode::Constant(Constant::Infinity),
				own => match own.strip_suffix("()") {
					Some(f) => MathNode::call(f, Vec::new()),
					None => MathNode::sym(own),
				},
			});
		}
		Ok(match name {
			"pi" => MathNode::Constant(Constant::Pi),
			"sg0__" => MathNode::prefix(PrefixOp::PlusMinus, MathNode::int(1)),
			VOID => MathNode::Void,
			// Unsigned (complex) infinity, as tan(π/2) gives, is TI's undef; signed ones are ±∞.
			"infinity" | "undef" | "ud__" | "no__" => MathNode::Constant(Constant::Undef),
			"+infinity" => MathNode::Constant(Constant::Infinity),
			"-infinity" => MathNode::negate(MathNode::Constant(Constant::Infinity)),
			"true" => MathNode::Constant(Constant::True),
			"false" => MathNode::Constant(Constant::False),
			"e" => MathNode::Constant(Constant::E),
			_ => {
				// Giac's arbitrary constants: n_1 (integer), c_1 (real) → TI's 𝑛1, c1.
				if let Some(k) = name
					.strip_prefix("n_")
					.filter(|k| k.chars().all(|c| c.is_ascii_digit()))
				{
					return Ok(MathNode::Symbol(format!("{}{FRESH}{k}", nspire_math::chars::ARB_INT)));
				}
				if let Some(k) = name
					.strip_prefix("c_")
					.filter(|k| k.chars().all(|c| c.is_ascii_digit()))
				{
					return Ok(MathNode::Symbol(format!("{}{FRESH}{k}", nspire_math::chars::ARB_REAL)));
				}
				return Err(odd(name));
			}
		})
	}

	fn vector(&self, subtype: u32, items: &[Tree], d: u32) -> Res {
		let conv: Vec<MathNode> = items.iter().map(|i| self.convert(i, d)).collect::<Result<_, _>>()?;
		let rows_are_vectors =
			!items.is_empty() && items.iter().all(|i| matches!(i, Tree::Vec(s, _) if *s != LIST_SUBTYPE));
		if subtype != LIST_SUBTYPE && rows_are_vectors {
			let rows: Vec<Vec<MathNode>> = conv
				.into_iter()
				.map(|r| match r {
					MathNode::Matrix(mut rows) if rows.len() == 1 => rows.pop().unwrap_or_default(),
					MathNode::List(items) => items,
					other => vec![other],
				})
				.collect();
			if rows.iter().any(|r| r.len() != rows[0].len()) {
				return Err(odd("ragged matrix"));
			}
			return Ok(MathNode::Matrix(rows));
		}
		if subtype == 0 && self.flat_is_vector && !conv.is_empty() {
			return Ok(MathNode::Matrix(vec![conv]));
		}
		// TI has no list of lists: equal lists make a matrix (`seq({k,k^2},k,1,3)`).
		let width = match conv.first() {
			Some(MathNode::List(r)) => r.len(),
			_ => 0,
		};
		if width > 0 && conv.iter().all(|i| matches!(i, MathNode::List(r) if r.len() == width)) {
			return Ok(MathNode::Matrix(
				conv.into_iter()
					.map(|i| match i {
						MathNode::List(r) => r,
						other => vec![other],
					})
					.collect(),
			));
		}
		Ok(MathNode::List(conv))
	}

	fn complex(&self, re: &Tree, im: &Tree, d: u32) -> Res {
		let re = self.convert(re, d)?;
		let im = self.convert(im, d)?;
		let i = MathNode::Constant(Constant::I);
		let im_neg = leading_negative(&im);
		let im_abs = if im_neg { negate_leading(im.clone()) } else { im.clone() };
		if im_neg && is_zero(&re) && !is_one(&im_abs) {
			// −2*i, not −(2*i)
			return Ok(MathNode::binary(BinaryOp::Mul, im, i));
		}
		let im_term = if is_one(&im_abs) {
			i
		} else {
			MathNode::binary(BinaryOp::Mul, im_abs, i)
		};
		if is_zero(&re) {
			return Ok(if im_neg { MathNode::negate(im_term) } else { im_term });
		}
		Ok(MathNode::binary(
			if im_neg { BinaryOp::Sub } else { BinaryOp::Add },
			re,
			im_term,
		))
	}

	fn op(&self, name: &str, args: &[Tree], d: u32) -> Res {
		// tanh⁻¹ of a fraction between −1 and 1 is ln((1+q)/(1−q))/2 as TI shows it (coth⁻¹(5) is (ln(3/2))/2): Giac
		// 2.0 rewrites it so, Giac 2.1 keeps atanh(1/5).
		if name == "atanh"
			&& let [Tree::Rat(n, den)] = args
			&& n.abs() < *den
		{
			let r = BigRational::new(den + n, den - n);
			let (r, neg) = if r > BigRational::one() {
				(r, false)
			} else {
				(r.recip(), true)
			};
			let r = if r.is_integer() {
				Tree::Int(r.to_integer())
			} else {
				Tree::Rat(r.numer().clone(), r.denom().clone())
			};
			let ln = Tree::Op("ln".into(), vec![r]);
			let ln = if neg { Tree::Op("-".into(), vec![ln]) } else { ln };
			return self.convert(&Tree::Op("/".into(), vec![ln, Tree::Int(BigInt::from(2))]), d);
		}
		let conv = |t: &Tree| self.convert(t, d);
		let all = || args.iter().map(conv).collect::<Result<Vec<_>, _>>();
		let one = || -> Res {
			match args {
				[a] => conv(a),
				_ => Err(odd(name)),
			}
		};
		let two = || -> Result<(MathNode, MathNode), CasError> {
			match args {
				[a, b] => Ok((conv(a)?, conv(b)?)),
				_ => Err(odd(name)),
			}
		};
		let bin = |op| -> Res {
			let (a, b) = two()?;
			Ok(MathNode::binary(op, a, b))
		};
		let call = |ti: &str| -> Res { Ok(MathNode::call(ti, all()?)) };
		let inverse = |base: &str| -> Res {
			let x = one()?;
			Ok(parity(MathNode::call(&format!("{base}\u{F005}"), vec![x])))
		};
		let infinity = |t: &Tree| matches!(t, Tree::Ident(n) if n == "infinity");
		Ok(match name {
			"+" if args.len() == 1 && infinity(&args[0]) => MathNode::Constant(Constant::Infinity),
			"-" if args.len() == 1 && infinity(&args[0]) => MathNode::negate(MathNode::Constant(Constant::Infinity)),
			"+" => self.sum(args, d)?,
			"*" => self.product(args, d)?,
			"/" => {
				let (a, b) = two()?;
				fraction(a, b)
			}
			"-" => match args {
				[a] => negate_leading(conv(a)?),
				[a, b] => MathNode::binary(BinaryOp::Sub, conv(a)?, conv(b)?),
				_ => return Err(odd(name)),
			},
			"inv" => self.product(std::slice::from_ref(&Tree::Op("inv".into(), args.to_vec())), d)?,
			"^" => self.power(args, d)?,
			"exp" => match args.first().and_then(one_log) {
				Some((b, r)) if args.len() == 1 => self.power(&[b, r], d)?,
				_ => match one()? {
					MathNode::Number(Number::Integer(v)) if v.is_one() => MathNode::Constant(Constant::E),
					x => MathNode::binary(BinaryOp::Pow, MathNode::Constant(Constant::E), x),
				},
			},
			"sqrt" => MathNode::call(SQRT, vec![one()?]),
			// TI writes a real odd root of a symbol as a power: root(b,3) is b^(1/3).
			"NTHROOT" => {
				let (n, x) = two()?;
				MathNode::binary(BinaryOp::Pow, x, MathNode::binary(BinaryOp::Div, MathNode::int(1), n))
			}
			"=" => bin(BinaryOp::Eq)?,
			"==" => bin(BinaryOp::Eq)?,
			"!=" => bin(BinaryOp::Ne)?,
			"<" | "<=" | ">" | ">=" => {
				let (a, b) = two()?;
				relation(name, a, b)
			}
			"and" => chain(BinaryOp::And, all()?).ok_or_else(|| odd(name))?,
			"or" => chain(BinaryOp::Or, all()?).ok_or_else(|| odd(name))?,
			"xor" => chain(BinaryOp::Xor, all()?).ok_or_else(|| odd(name))?,
			"not" => super::conditions::negated(&one()?),
			"!" | "factorial" | "Gamma" => match factorial(name, args) {
				Some(t) => conv(&t)?,
				None => match one()? {
					infinity @ MathNode::Constant(Constant::Infinity) => infinity,
					n => MathNode::postfix(PostfixOp::Factorial, n),
				},
			},
			"of" => match args {
				// The prelude's unevaluated integral (arcLen of an undefined function).
				[Tree::Ident(f), Tree::Vec(1, items)] if f == "ig__" => {
					MathNode::call(INTEGRAL, items.iter().map(conv).collect::<Result<_, _>>()?)
				}
				// The check of an integral, in a stored formula that is not worked out yet.
				[Tree::Ident(f), Tree::Vec(1, items)] if f == "li__" && items.len() == 5 => conv(&items[4])?,
				// A logarithm in one.
				[Tree::Ident(f), x] if f == "ln__" => MathNode::call("ln", vec![conv(x)?]),
				[Tree::Ident(f), Tree::Vec(1, items)] if f == "lg__" => {
					MathNode::call("log", items.iter().map(conv).collect::<Result<_, _>>()?)
				}
				// The primes of a large whole number, each with its exponent; -1 comes first.
				[Tree::Ident(f), Tree::Vec(1, items)] if f == "pw__" => {
					let negative = items.first() == Some(&Tree::Int(-BigInt::one()));
					let power = |[prime, exponent]: &[Tree; 2]| match exponent {
						Tree::Int(e) if e.is_one() => conv(prime),
						e => Ok(MathNode::binary(BinaryOp::Pow, conv(prime)?, conv(e)?)),
					};
					let powers = items[if negative { 2 } else { 0 }..].as_chunks().0.iter().map(power);
					let powers = powers.collect::<Result<Vec<_>, _>>()?.into_iter();
					let product = powers.reduce(|a, b| MathNode::binary(BinaryOp::Mul, a, b));
					let product = product.ok_or_else(|| odd(name))?;
					if negative { negate_leading(product) } else { product }
				}
				// A condition that the prelude leaves open.
				[Tree::Ident(f), Tree::Vec(1, sides)] if (f == "qe__" || f == "qn__") && sides.len() == 2 => {
					let op = if f == "qe__" { BinaryOp::Eq } else { BinaryOp::Ne };
					MathNode::binary(op, conv(&sides[0])?, conv(&sides[1])?)
				}
				// The prelude's unevaluated sinh⁻¹ and cosh⁻¹ of an exact number.
				[Tree::Ident(f), x] if f == "ah__" || f == "ch__" => MathNode::call(
					if f == "ah__" { "sinh\u{F005}" } else { "cosh\u{F005}" },
					vec![conv(x)?],
				),
				[Tree::Ident(f), rest] => {
					let f = demangle(f).ok_or_else(|| odd(f))?;
					let f = f.trim_end_matches(crate::engine::HELD);
					let f = if f == "isprime" { "isPrime" } else { f };
					let args = match rest {
						Tree::Vec(1, items) => items.iter().map(conv).collect::<Result<_, _>>()?,
						other => vec![conv(other)?],
					};
					MathNode::call(crate::commands::waits(f).unwrap_or(f), args)
				}
				_ => return Err(odd(name)),
			},
			"at" => {
				let [base, index] = args else {
					return Err(odd(name));
				};
				let indices = match index {
					Tree::Vec(_, items) => items.as_slice(),
					one => std::slice::from_ref(one),
				};
				MathNode::Index {
					base: Box::new(conv(base)?),
					indices: indices.iter().map(|i| conv(&one_more(i))).collect::<Result<_, _>>()?,
				}
			}
			"sin" | "cos" | "tan" | "sec" | "csc" | "sinh" | "cosh" | "tanh" | "sech" | "csch" | "coth" | "ln" => {
				self.trig(name, one()?)
			}
			"cot" => MathNode::binary(
				BinaryOp::Div,
				MathNode::int(1),
				MathNode::call("tan", vec![self.trig_arg(one()?)]),
			),
			"asin" | "acos" | "atan" | "asec" | "acsc" | "acot" => inverse(&name[1..])?,
			"asinh" | "acosh" | "atanh" | "asech" | "acsch" | "acoth" => inverse(&name[1..])?,
			"abs" if matches!(args, [t] if is_plus_minus(t)) => MathNode::int(1),
			"abs" | "sign" => parity(call(name)?),
			"floor" | "round" | "conj" | "max" | "min" | "gcd" | "lcm" | "det" | "mod" => call(name)?,
			"ceil" => call("ceiling")?,
			"re" => call("real")?,
			"im" => call("imag")?,
			"arg" => call("angle")?,
			"comb" => call("nCr")?,
			"perm" => call("nPr")?,
			"iPart" | "fPart" | "getNum" | "getDenom" | "propFrac" => call(name)?,
			"diff" => match all()?.as_slice() {
				[f] => MathNode::call(DERIVATIVE, vec![f.clone(), MathNode::sym("x")]),
				rest => MathNode::call(DERIVATIVE, rest.to_vec()),
			},
			"integrate" => call(INTEGRAL)?,
			"sum" => call(SUM)?,
			"product" => call(PRODUCT)?,
			"limit" => call("limit")?,
			"piecewise" | "when" => {
				let parts = all()?;
				let (pairs, last) = parts.as_chunks::<2>();
				let last = last
					.first()
					.filter(|_| args.last() != Some(&Tree::Ident("no__".into())))
					.cloned();
				let pairs = pairs.iter().map(|[c, v]| (v.clone(), c.clone()));
				super::conditions::piecewise(pairs.collect(), last)
			}
			"|" => bin(BinaryOp::With)?,
			"romberg" => call("nInt")?,
			"fsolve" => call("nSolve")?,
			"dominantTerm" | "erf" | "erfc" => call(name)?,
			// TI has no Lambert W: its solve gives the number (x*ℯ^x=2: x=0.852606).
			"LambertW" if self.settings.calculation != nspire_math::format::CalculationMode::Exact => {
				let parts = all()?;
				let mut approx = *self.settings;
				approx.calculation = nspire_math::format::CalculationMode::Approximate;
				let num =
					|n: &MathNode| match nspire_math::eval::evaluate(n, &nspire_math::eval::NoEnvironment, &approx) {
						Ok(nspire_math::eval::Value::Number(v)) => Some(v.to_f64()),
						_ => None,
					};
				let (x, branch) = match parts.as_slice() {
					[x] => (num(x), Some(0.0)),
					[x, k] => (num(x), num(k)),
					_ => (None, None),
				};
				match (x, branch) {
					(Some(x), Some(k)) if (k == 0.0 || k == -1.0) => {
						float_node(&format!("{:e}", lambert_w(x, k < 0.0).ok_or_else(|| odd(name))?))
							.ok_or_else(|| odd(name))?
					}
					_ => return Err(odd(name)),
				}
			}
			_ => {
				if let Some(ti) = demangle(name) {
					MathNode::call(crate::commands::waits(&ti).unwrap_or(&ti), all()?)
				} else {
					return Err(odd(name));
				}
			}
		})
	}

	/// A trigonometric result; in Gradian mode the radian argument Giac returns is turned back.
	fn trig(&self, name: &str, arg: MathNode) -> MathNode {
		parity(MathNode::call(
			name,
			vec![if matches!(name, "sin" | "cos" | "tan" | "sec" | "csc") {
				self.trig_arg(arg)
			} else {
				arg
			}],
		))
	}

	fn trig_arg(&self, arg: MathNode) -> MathNode {
		// Gradian arguments came in as x*pi/200; they print in radians, which TI never shows, so leave them.
		let _ = self.settings.angle == AngleMode::Gradian;
		arg
	}

	fn sum(&self, args: &[Tree], d: u32) -> Res {
		if let Some(t) = self.hyperbolic(args) {
			return self.convert(&t, d);
		}
		let mut terms = Vec::new();
		let mut flat = Vec::new();
		flatten_sum(args, &mut flat);
		let named = flat.iter().any(|t| gaussian(t).is_none());
		for t in flat {
			// (ℯ^w+𝒊)/2: beside a name, 𝒊/2 stays a fraction that can join.
			if let Some((re, im)) = gaussian(t).filter(|(re, im)| named && re.is_zero() && !im.is_integer()) {
				let part = self.complex(&fraction_tree(re), &Tree::Int(im.numer().clone()), d)?;
				terms.push(MathNode::binary(BinaryOp::Div, part, int_node(im.denom())));
				continue;
			}
			// Series remainders (Giac's order_size) are not shown by TI.
			if !mentions(t, "order_size") {
				terms.push(self.convert(t, d)?);
			}
		}
		if !self.keep_order {
			if !self.keep_ln {
				merge_logarithms(&mut terms);
			}
			terms.sort_by_key(term_key);
		}
		// The real part, then the imaginary one: a^2-b^2+2*a*b*𝒊.
		terms.sort_by_key(has_imaginary);
		// TI does not lead with a minus sign when a positive term can, but a complex number keeps its real part first.
		let constant = |t: &MathNode| {
			let mut vars = Vec::new();
			variables(t, &mut vars);
			vars.is_empty()
		};
		// Three terms or more keep the highest power first (-x^2-2*x+3, -√(5)+√(3)+1).
		let real = terms.iter().filter(|t| !has_imaginary(t));
		if (terms.len() == 2 || real.clone().count() == 2 && real.clone().all(constant))
			&& terms.first().is_some_and(leading_negative)
			&& let Some(k) = terms.iter().position(|t| !leading_negative(t))
			&& !(terms.iter().all(constant) && has_imaginary(&terms[k]) && !has_imaginary(&terms[0]))
			&& (constant(&terms[k]) || main_variable(&terms[k]) != main_variable(&terms[0]))
		{
			let t = terms.remove(k);
			terms.insert(0, t);
		}
		let mut iter = terms.into_iter();
		let mut acc = iter.next().ok_or_else(|| odd("empty sum"))?;
		for t in iter {
			acc = if leading_negative(&t) {
				MathNode::binary(BinaryOp::Sub, acc, negate_leading(t))
			} else {
				MathNode::binary(BinaryOp::Add, acc, t)
			};
		}
		Ok(acc)
	}

	fn hyperbolic(&self, args: &[Tree]) -> Option<Tree> {
		if self.keep_ln { None } else { hyperbolic(args) }
	}

	fn product(&self, args: &[Tree], d: u32) -> Res {
		// 2*sign(0) is ±2.
		if let Some(k) = args.iter().position(is_plus_minus) {
			let rest: Vec<Tree> = args
				.iter()
				.enumerate()
				.filter(|(i, _)| *i != k)
				.map(|(_, t)| t.clone())
				.collect();
			let rest = self.product(&rest, d)?;
			let size = if leading_negative(&rest) {
				negate_leading(rest)
			} else {
				rest
			};
			return Ok(match size {
				MathNode::Number(_) => MathNode::prefix(PrefixOp::PlusMinus, size),
				_ => MathNode::binary(BinaryOp::Mul, size, self.ident("sg0__")?),
			});
		}
		// Giac multiplies whole numbers itself, so a product of them is ifactor's (123457*1234577): keep it.
		let prime = |a: &Tree| match a {
			Tree::Op(n, x) if n == "^" => matches!(x.as_slice(), [Tree::Int(b), Tree::Int(_)] if b.is_positive()),
			Tree::Int(v) => v.is_positive(),
			_ => false,
		};
		if args.len() > 1 && args.iter().all(prime) {
			let mut product = self.convert(&args[0], d)?;
			for a in &args[1..] {
				product = MathNode::binary(BinaryOp::Mul, product, self.convert(a, d)?);
			}
			return Ok(product);
		}
		let mut f = Factors {
			num_coef: BigInt::one(),
			den_coef: BigInt::one(),
			..Default::default()
		};
		self.factors(args, d, &mut f, false)?;
		// A root of a whole number leaves the denominator: √(3)/√(2) is √(6)/2.
		let root = |g: &MathNode| match g {
			MathNode::Call { name, args } if name == SQRT => match args.as_slice() {
				[MathNode::Number(Number::Integer(v))] => Some(BigInt::from(v.clone())),
				_ => None,
			},
			_ => None,
		};
		while let Some(k) = f.den.iter().position(|g| root(g).is_some()) {
			let g = f.den.remove(k);
			f.den_coef *= root(&g).unwrap_or_else(BigInt::one);
			f.num.push(g);
		}
		if !self.keep_order {
			merge_calls(&mut f);
		}
		let common = gcd(f.num_coef.clone(), f.den_coef.clone());
		if !common.is_one() {
			f.num_coef /= &common;
			f.den_coef /= &common;
		}
		let int = |v: &BigInt| MathNode::Number(Number::Integer(v.magnitude().clone()));
		let mut num = Vec::new();
		// 1.*x is x.
		let one = MathNode::Number(Number::Float(Decimal::new(BigUint::one(), 0)));
		if let Some(c) = f.float_coef.take().filter(|c| f.num.is_empty() || *c != one) {
			num.push(c);
		}
		if !f.num_coef.is_one() || (f.num.is_empty() && num.is_empty() && !f.imaginary) {
			num.push(int(&f.num_coef));
		}
		let mut factors = f.num;
		merge_roots(&mut factors);
		if !self.keep_order {
			factors.sort_by_key(factor_key);
		}
		num.extend(factors);
		order_conjugate_factors(&mut num);
		let mut den = Vec::new();
		if !f.den_coef.is_one() {
			den.push(int(&f.den_coef));
		}
		let mut factors = f.den;
		merge_roots(&mut factors);
		if !self.keep_order {
			factors.sort_by_key(factor_key);
		}
		den.extend(factors);
		// ln(a)/ln(b) is TI's log(a,b).
		if !self.keep_ln
			&& let (Some(k), Some(j)) = (
				num.iter().position(|x| is_call(x, "ln")),
				den.iter().position(|x| is_call(x, "ln")),
			) {
			let (MathNode::Call { args: a, .. }, MathNode::Call { args: b, .. }) = (num[k].clone(), den[j].clone())
			else {
				return Err(odd("log"));
			};
			den.remove(j);
			let base = b.into_iter().next().unwrap_or_else(|| MathNode::int(10));
			let mut log_args = a;
			if log_args.first() == Some(&base) {
				num.remove(k);
				if num.is_empty() {
					num.push(MathNode::int(1));
				}
			} else {
				if base != MathNode::int(10) {
					log_args.push(base);
				}
				num[k] = MathNode::call("log", log_args);
			}
		}
		let mut out = match (chain(BinaryOp::Mul, num.clone()), chain(BinaryOp::Mul, den.clone())) {
			(Some(n), None) => n,
			(Some(n), Some(dn)) => fraction(numerator_sign(n), dn),
			(None, Some(dn)) => fraction(MathNode::int(1), dn),
			(None, None) => MathNode::int(1),
		};
		if f.imaginary {
			let i = MathNode::Constant(Constant::I);
			out = if is_one(&out) {
				i
			} else {
				MathNode::binary(BinaryOp::Mul, out, i)
			};
		}
		Ok(if f.negative { negate_leading(out) } else { out })
	}

	fn factors(&self, args: &[Tree], d: u32, f: &mut Factors, inverted: bool) -> Result<(), CasError> {
		for a in args {
			// 2*cosh(x) for ℯ^x+ℯ^(-x), √(x)/2 for √(x/4).
			let simpler = match a {
				Tree::Op(n, inner) if n == "+" => self.hyperbolic(inner).or_else(|| common_root(inner)),
				Tree::Op(n, inner) if n == "^" || n == "sqrt" => square_out(inner),
				Tree::Op(n, inner) => factorial(n, inner),
				_ => None,
			};
			match simpler.as_ref().unwrap_or(a) {
				Tree::Op(n, inner) if n == "*" => self.factors(inner, d, f, inverted)?,
				Tree::Op(n, inner) if n == "inv" && inner.len() == 1 => {
					self.factors(inner, d, f, !inverted)?;
				}
				Tree::Op(n, inner) if n == "-" && inner.len() == 1 => {
					f.negative = !f.negative;
					self.factors(inner, d, f, inverted)?;
				}
				Tree::Int(v) => {
					if v.is_negative() {
						f.negative = !f.negative;
					}
					if inverted {
						f.den_coef *= v.abs();
					} else {
						f.num_coef *= v.abs();
					}
				}
				Tree::Rat(n, dn) => {
					if n.is_negative() {
						f.negative = !f.negative;
					}
					let (n, dn) = if inverted {
						(dn.clone(), n.abs())
					} else {
						(n.abs(), dn.clone())
					};
					f.num_coef *= n;
					f.den_coef *= dn;
				}
				Tree::Complex(re, im) if matches!(re.as_ref(), Tree::Int(z) if z.is_zero()) && !inverted => {
					f.imaginary = !f.imaginary;
					if f.imaginary {
						self.factors(std::slice::from_ref(im), d, f, inverted)?;
					} else {
						// 𝒊·𝒊 = −1
						f.negative = !f.negative;
						self.factors(std::slice::from_ref(im), d, f, inverted)?;
					}
				}
				Tree::Op(n, inner) if n == "^" && inner.len() == 2 && negative_exponent(&inner[1]) => {
					let positive = negate_exponent(&inner[1]);
					let p = Tree::Op("^".into(), vec![inner[0].clone(), positive]);
					let node = self.power_tree(&p, d)?;
					if inverted { f.num.push(node) } else { f.den.push(node) }
				}
				other => {
					let node = self.convert(other, d)?;
					// (1-x)/(1+x) is -(x-1)/(x+1).
					let (neg, node) = match without_sign(&node).filter(|_| leading_sum(&node)) {
						Some(node) => (true, node),
						None if is_negative(&node) => (true, strip_neg(node)),
						None => (false, node),
					};
					if neg {
						f.negative = !f.negative;
					}
					// 1/e^x is shown as e^(-x).
					if inverted
						&& let MathNode::Binary {
							op: BinaryOp::Pow,
							lhs,
							rhs,
						} = &node
						&& matches!(lhs.as_ref(), MathNode::Constant(Constant::E))
					{
						f.num.push(MathNode::binary(
							BinaryOp::Pow,
							MathNode::Constant(Constant::E),
							negate_leading(rhs.as_ref().clone()),
						));
						continue;
					}
					if matches!(node, MathNode::Number(Number::Float(_))) && !inverted && f.float_coef.is_none() {
						f.float_coef = Some(node);
					} else if inverted {
						f.den.push(node);
					} else {
						f.num.push(node);
					}
				}
			}
		}
		Ok(())
	}

	fn power_tree(&self, t: &Tree, d: u32) -> Res {
		match t {
			Tree::Op(_, args) => self.power(args, d),
			other => self.convert(other, d),
		}
	}

	fn power(&self, args: &[Tree], d: u32) -> Res {
		let [base, exp] = args else { return Err(odd("^")) };
		if let Some(t) = square_out(args) {
			return self.convert(&t, d);
		}
		if let Tree::Rat(n, dn) = exp
			&& n.is_one()
			&& *dn == BigInt::from(2)
		{
			return Ok(MathNode::call(SQRT, vec![self.convert(base, d)?]));
		}
		// x^0.5 is √(x) and x^2. is x^2, as in TI.
		if let Tree::Float(text) = exp
			&& let Ok(x) = text.parse::<f64>()
			&& (x.fract() == 0.0 || x.abs() == 0.5)
			&& x.abs() < 1e9
		{
			let short = if x.fract() == 0.0 {
				Tree::Int(BigInt::from(x as i64))
			} else {
				Tree::Rat(BigInt::from((2.0 * x) as i64), BigInt::from(2))
			};
			return self.power(&[base.clone(), short], d);
		}
		if negative_exponent(exp) {
			return self.product(std::slice::from_ref(&Tree::Op("^".into(), args.to_vec())), d);
		}
		if matches!(exp, Tree::Int(v) if v.is_one()) {
			return self.convert(base, d);
		}
		// Giac writes 2^(2/3) as (2^(1/3))^2; TI as 2^(2/3).
		if let (Tree::Int(k), Tree::Op(o, inner)) = (exp, base)
			&& o == "^"
			&& let [b, Tree::Rat(one, n)] = inner.as_slice()
			&& one.is_one()
			&& k.is_positive()
		{
			let exponent = MathNode::binary(
				BinaryOp::Div,
				self.convert(&Tree::Int(k.clone()), d)?,
				self.convert(&Tree::Int(n.clone()), d)?,
			);
			return Ok(MathNode::binary(BinaryOp::Pow, self.convert(b, d)?, exponent));
		}
		let base = self.convert(base, d)?;
		// (1-x)^2 is (x-1)^2, (1-x)^3 is -(x-1)^3.
		if let Tree::Int(k) = exp
			&& leading_sum(&base)
			&& let Some(flipped) = without_sign(&base)
		{
			let power = MathNode::binary(BinaryOp::Pow, flipped, int_node(k));
			return Ok(if k.bit(0) { MathNode::negate(power) } else { power });
		}
		Ok(MathNode::binary(BinaryOp::Pow, base, self.convert(exp, d)?))
	}
}

fn is_plus_minus(t: &Tree) -> bool {
	matches!(t, Tree::Ident(n) if n == "sg0__")
}

/// `ℯ^u±ℯ^(-u)` → `2*cosh(u)`, `2*sinh(u)`, as TI writes them.
fn hyperbolic(args: &[Tree]) -> Option<Tree> {
	let [Tree::Op(e, u), second] = args else { return None };
	let (name, second) = match second {
		Tree::Op(n, x) if n == "-" && x.len() == 1 => ("sinh", &x[0]),
		other => ("cosh", other),
	};
	let v = match second {
		Tree::Op(n, x) if n == "inv" && x.len() == 1 => match &x[0] {
			Tree::Op(n, v) if n == "exp" => v.first()?.clone(),
			_ => return None,
		},
		Tree::Op(n, v) if n == "exp" && v.len() == 1 && negative_exponent(&v[0]) => negate_exponent(&v[0]),
		_ => return None,
	};
	(e == "exp" && u.len() == 1 && u[0] == v && !negative_exponent(&v))
		.then(|| Tree::Op("*".into(), vec![Tree::Int(2.into()), Tree::Op(name.into(), vec![v])]))
}

/// `ln(3)+ln(2)` → `ln(6)`, `log(10,3)-log(5,3)` → `log(2,3)`: logarithms of whole numbers to one base are one.
fn merge_logarithms(terms: &mut Vec<MathNode>) {
	let parts = |t: &MathNode| {
		let (neg, t) = match t {
			MathNode::Prefix { op: PrefixOp::Neg, arg } => (true, arg.as_ref()),
			t => (false, t),
		};
		let MathNode::Call { name, args } = t else { return None };
		let Some(MathNode::Number(Number::Integer(v))) = args.first() else {
			return None;
		};
		let whole = args.iter().all(|a| matches!(a, MathNode::Number(Number::Integer(_))));
		(whole && ["ln", "log"].contains(&name.as_str()))
			.then(|| (neg, name.clone(), BigInt::from(v.clone()), args[1..].to_vec()))
	};
	let mut i = 0;
	while i < terms.len() {
		let Some((neg, name, v, base)) = parts(&terms[i]) else {
			i += 1;
			continue;
		};
		let (mut above, mut below) = if neg { (BigInt::one(), v) } else { (v, BigInt::one()) };
		let mut merged = false;
		let mut j = i + 1;
		while j < terms.len() {
			match parts(&terms[j]) {
				Some((neg, n, v, b)) if n == name && b == base => {
					if neg {
						below *= v;
					} else {
						above *= v;
					}
					terms.remove(j);
					merged = true;
				}
				_ => j += 1,
			}
		}
		if merged {
			let g = gcd(above.clone(), below.clone());
			let (above, below) = (above / &g, below / &g);
			let ten = name == "log" && base.is_empty() && above == BigInt::from(10);
			let swap = above.is_one() && !below.is_one();
			let (p, q) = if swap { (below, above) } else { (above, below) };
			let argument = if q.is_one() {
				int_node(&p)
			} else {
				fraction(int_node(&p), int_node(&q))
			};
			let mut args = vec![argument];
			args.extend(base);
			let log = if ten && q.is_one() {
				MathNode::int(1)
			} else if p.is_one() && q.is_one() {
				MathNode::int(0)
			} else {
				MathNode::call(&name, args)
			};
			terms[i] = if swap { MathNode::negate(log) } else { log };
		}
		i += 1;
	}
	if terms.len() > 1 {
		terms.retain(|t| !is_zero(t));
	}
}

/// `abs(x)*abs(y)` → `abs(x*y)`, `√(2)*√(x)` → `√(2*x)`, `u/abs(u)` → `sign(u)`, `√(u)/u` → `1/√(u)`: Giac splits
/// what TI keeps whole.
fn merge_calls(f: &mut Factors) {
	let argument = |g: &MathNode, name: &str| match g {
		MathNode::Call { name: n, args } if n == name && args.len() == 1 && main_variable(&args[0]).is_some() => {
			Some(args[0].clone())
		}
		_ => None,
	};
	fn times(a: MathNode, b: MathNode) -> MathNode {
		match b {
			MathNode::Binary {
				op: BinaryOp::Mul,
				lhs,
				rhs,
			} => MathNode::binary(BinaryOp::Mul, times(a, *lhs), *rhs),
			b => MathNode::binary(BinaryOp::Mul, a, b),
		}
	}
	for name in ["abs", "sign"] {
		while let Some(i) = f.num.iter().position(|g| argument(g, name).is_some())
			&& let Some(j) = (i + 1..f.num.len()).find(|&j| argument(&f.num[j], name).is_some())
			&& let (Some(a), Some(b)) = (argument(&f.num[i], name), argument(&f.num[j], name))
		{
			f.num.remove(j);
			let (a, b) = if factor_key(&a) <= factor_key(&b) {
				(a, b)
			} else {
				(b, a)
			};
			f.num[i] = MathNode::call(name, vec![times(a, b)]);
		}
	}
	if let Some(j) = f.num.iter().position(|g| argument(g, SQRT).is_some())
		&& let Some(i) = f.num.iter().position(
			|g| matches!(g, MathNode::Call { name, args } if name == SQRT && matches!(args[0], MathNode::Number(_))),
		)
		&& let Some(x) = argument(&f.num[j], SQRT)
		&& let MathNode::Call { args, .. } = f.num[i].clone()
	{
		f.num[j] = MathNode::call(SQRT, vec![times(args[0].clone(), x)]);
		f.num.remove(i);
	}
	while let Some((i, j)) = f.den.iter().enumerate().find_map(|(i, g)| {
		let u = argument(g, "abs")?;
		Some((i, f.num.iter().position(|n| *n == u)?))
	}) {
		let MathNode::Call { args, .. } = f.den.remove(i) else {
			return;
		};
		f.num[j] = MathNode::call("sign", args);
	}
	while let Some((i, j)) = f.num.iter().enumerate().find_map(|(i, g)| {
		let u = argument(g, SQRT)?;
		Some((i, f.den.iter().position(|n| *n == u)?))
	}) {
		f.den[j] = f.num.remove(i);
	}
}

fn is_half(t: &Tree) -> bool {
	matches!(t, Tree::Rat(n, d) if n.is_one() && *d == BigInt::from(2))
}

/// `√(6)+√(2)` → `(√(3)+1)*√(2)`: whole numbers under the roots of a sum give their common factor.
pub(crate) fn common_root(args: &[Tree]) -> Option<Tree> {
	let radicand = |t: &Tree| match t {
		Tree::Op(n, x) if n == "sqrt" => match x.as_slice() {
			[Tree::Int(v)] if v.is_positive() => Some(v.clone()),
			_ => None,
		},
		Tree::Op(n, x) if n == "^" => match x.as_slice() {
			[Tree::Int(v), e] if v.is_positive() && is_half(e) => Some(v.clone()),
			_ => None,
		},
		_ => None,
	};
	let terms = args
		.iter()
		.map(|t| match t {
			Tree::Op(n, x) if n == "-" && x.len() == 1 => Some((true, radicand(&x[0])?)),
			t => Some((false, radicand(t)?)),
		})
		.collect::<Option<Vec<_>>>()?;
	let common = terms.iter().fold(BigInt::zero(), |g, (_, v)| gcd(g, v.clone()));
	if terms.len() < 2 || common.is_one() {
		return None;
	}
	let root = |v: BigInt| {
		if v.is_one() {
			Tree::Int(v)
		} else {
			Tree::Op("sqrt".into(), vec![Tree::Int(v)])
		}
	};
	let sum = terms
		.into_iter()
		.map(|(neg, v)| {
			let t = root(v / &common);
			if neg { Tree::Op("-".into(), vec![t]) } else { t }
		})
		.collect();
	Some(Tree::Op("*".into(), vec![Tree::Op("+".into(), sum), root(common)]))
}

fn gcd(mut a: BigInt, mut b: BigInt) -> BigInt {
	while !b.is_zero() {
		(a, b) = (b.clone(), a % b);
	}
	a.abs()
}

/// `r*ln(b)` as `(b, r)`, where `b` is no number: `ℯ^(r*ln(b))` is `b^r`.
fn one_log(t: &Tree) -> Option<(Tree, Tree)> {
	let Tree::Op(name, args) = t else { return None };
	match (name.as_str(), args.as_slice()) {
		("-", [x]) => one_log(x).map(|(b, r)| (b, Tree::Op("-".into(), vec![r]))),
		("/", [x, n]) => one_log(x).map(|(b, r)| (b, Tree::Op("/".into(), vec![r, n.clone()]))),
		("ln", [b]) if !matches!(b, Tree::Int(_) | Tree::Rat(..) | Tree::Float(_)) => {
			Some((b.clone(), Tree::Int(1.into())))
		}
		("*", _) => {
			let is_ln = |x: &Tree| matches!(x, Tree::Op(n, _) if n == "ln");
			let at = args.iter().position(is_ln)?;
			let mut rest = args.clone();
			let (b, _) = one_log(&rest.remove(at))?;
			if rest.iter().any(is_ln) {
				return None;
			}
			let r = match &rest[..] {
				[one] => match one {
					Tree::Op(o, n) if o == "inv" => match &n[..] {
						[Tree::Int(n)] => Tree::Rat(1.into(), n.clone()),
						_ => one.clone(),
					},
					_ => one.clone(),
				},
				_ => Tree::Op("*".into(), rest),
			};
			Some((b, r))
		}
		_ => None,
	}
}

/// `√(x/4)` → `√(x)/2`: the square denominator of a product leaves its root.
fn square_out(args: &[Tree]) -> Option<Tree> {
	let (base, items) = match args {
		[base] => (base, base),
		[base, e] if is_half(e) => (base, base),
		_ => return None,
	};
	let items = match items {
		Tree::Op(n, items) if n == "*" => items.as_slice(),
		Tree::Rat(..) => std::slice::from_ref(base),
		_ => return None,
	};
	let denominator = |t: &Tree| match t {
		Tree::Rat(_, d) => Some(d.clone()),
		Tree::Op(n, x) if n == "inv" => match x.as_slice() {
			[Tree::Int(d)] if d.is_positive() => Some(d.clone()),
			_ => None,
		},
		_ => None,
	};
	let (k, d) = items.iter().enumerate().find_map(|(k, t)| Some((k, denominator(t)?)))?;
	let root = d.sqrt();
	if &root * &root != d || root.is_one() {
		return None;
	}
	let mut rest = items.to_vec();
	match &items[k] {
		Tree::Rat(n, _) if !n.is_one() || rest.len() == 1 => rest[k] = Tree::Int(n.clone()),
		_ => {
			rest.remove(k);
		}
	}
	let inside = if rest.len() == 1 {
		rest.remove(0)
	} else {
		Tree::Op("*".into(), rest)
	};
	let root = Tree::Rat(1.into(), root);
	if inside == Tree::Int(1.into()) {
		return Some(root);
	}
	let half = Tree::Rat(1.into(), 2.into());
	Some(Tree::Op(
		"*".into(),
		vec![Tree::Op("^".into(), vec![inside, half]), root],
	))
}

/// TI's order of the factors of a product (oracle runs): constants first, then by the first variable a factor
/// contains (`cos(θ)*r`, `a*sin(b)`, `sin(a)*b`, `ℯ^x*y`); a variable or its power before `ℯ^…`, and that before
/// other functions of the same variable (`x*ln(x)`, `ℯ^x*sin(x)`). Equal keys keep Giac's order.
type FactorKey = (u8, Option<(u8, String)>, u8, (u8, i64), u8, Reverse<RootKey>);

fn factor_key(n: &MathNode) -> FactorKey {
	// Arbitrary constants lead (𝑛1*π, 𝑐1*x).
	if matches!(n, MathNode::Symbol(s) if is_arbitrary(s)) {
		return (0, None, 0, (0, 0), 0, Reverse(Vec::new()));
	}
	// Among factors of one variable: x, then x+c by c ascending (z*(z-2)*(z-1), (x-2)*(x-1)*(x+2)), then the rest.
	let constant = |c: &MathNode| match c {
		MathNode::Number(Number::Integer(v)) => i64::try_from(v.clone()).ok(),
		_ => None,
	};
	let linear = match n {
		MathNode::Symbol(_) => (0, 0),
		MathNode::Binary { op, lhs, rhs } if matches!(lhs.as_ref(), MathNode::Symbol(_)) => match (op, constant(rhs)) {
			(BinaryOp::Add, Some(c)) => (1, c),
			(BinaryOp::Sub, Some(c)) => (1, -c),
			_ => (2, 0),
		},
		_ => (2, 0),
	};
	let mut vars = Vec::new();
	variables(n, &mut vars);
	let first = vars.into_iter().min();
	let kind = match n {
		MathNode::Symbol(_) => 0,
		MathNode::Binary {
			op: BinaryOp::Pow, lhs, ..
		} if matches!(lhs.as_ref(), MathNode::Symbol(_)) => 0,
		MathNode::Binary {
			op: BinaryOp::Pow, lhs, ..
		} if matches!(lhs.as_ref(), MathNode::Constant(Constant::E)) => 1,
		MathNode::Call { .. } => 2,
		MathNode::Binary {
			op: BinaryOp::Pow, lhs, ..
		} if matches!(lhs.as_ref(), MathNode::Call { .. } | MathNode::Number(_)) => 2,
		// (z+1)*z!
		MathNode::Postfix { .. } => 3,
		// A sum of constants follows the constants it is built from: 2*ℯ*(ℯ+1).
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Sub,
			..
		} if first.is_none() => 1,
		_ => 0,
	};
	// sin before cos of the same variable: 2*sin(x)*cos(x).
	let base = match n {
		MathNode::Binary {
			op: BinaryOp::Pow, lhs, ..
		} => lhs.as_ref(),
		other => other,
	};
	let trig = match base {
		MathNode::Call { name, .. } if name == "sin" => 0,
		MathNode::Call { name, .. } if name == "cos" => 1,
		_ => 2,
	};
	// Among constants the largest root first: (√(3)+1)*(√(2)+1), √(3)*2^(1/3).
	let mut root = Vec::new();
	if first.is_some() || !constant_root(n, &mut root) {
		root.clear();
	}
	(1 + u8::from(first.is_some()), first, kind, linear, trig, Reverse(root))
}

/// `cos(-u)` → `cos(u)`, `sin(-u)` → `-sin(u)`: an even or odd function of an expression that leads with a minus in
/// TI's order loses it (`cos(h-x)` is `cos(x-h)`).
fn parity(n: MathNode) -> MathNode {
	let MathNode::Call { name, args } = &n else { return n };
	let odd = match name.trim_end_matches('\u{F005}') {
		"cos" | "cosh" | "abs" | "sec" | "sech" if !name.ends_with('\u{F005}') => false,
		"sin" | "tan" | "sinh" | "tanh" | "sign" => true,
		_ => return n,
	};
	match args.as_slice() {
		[x] => match without_sign(x) {
			Some(x) if odd => MathNode::negate(MathNode::call(name, vec![x])),
			Some(x) => MathNode::call(name, vec![x]),
			None => n,
		},
		_ => n,
	}
}

/// `-n` when `n` holds a variable and leads with a minus sign in TI's order (`1-x` gives `x-1`).
fn without_sign(n: &MathNode) -> Option<MathNode> {
	main_variable(n)?;
	if leading_negative(n)
		&& !matches!(
			n,
			MathNode::Binary {
				op: BinaryOp::Add | BinaryOp::Sub,
				..
			}
		) {
		return Some(negate_leading(n.clone()));
	}
	match numerator_sign(n.clone()) {
		MathNode::Prefix { op: PrefixOp::Neg, arg } if leading_sum(n) => Some(*arg),
		_ => None,
	}
}

fn leading_sum(n: &MathNode) -> bool {
	matches!(
		n,
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Sub,
			..
		}
	)
}

/// Giac counts elements from 0, TI from 1.
fn one_more(index: &Tree) -> Tree {
	let mut terms = match index {
		Tree::Op(o, terms) if o == "+" => terms.clone(),
		t => vec![t.clone()],
	};
	let number = terms
		.iter()
		.position(|t| matches!(t, Tree::Int(_) | Tree::Rat(..) | Tree::Float(_)));
	let more = match number.map(|i| terms.remove(i)) {
		Some(Tree::Int(v)) => Tree::Int(v + 1),
		Some(Tree::Rat(p, q)) => Tree::Rat(p + &q, q),
		Some(Tree::Float(v)) => v
			.parse::<f64>()
			.map_or(Tree::Float(v), |v| Tree::Float(format!("{:?}", v + 1.0))),
		_ => Tree::Int(1.into()),
	};
	if terms.is_empty() || !matches!(&more, Tree::Int(v) if v.is_zero()) {
		terms.push(more);
	}
	if terms.len() == 1 {
		terms.remove(0)
	} else {
		Tree::Op("+".into(), terms)
	}
}

/// The form of a result that TI factors: a sum that leads with a minus is negated as a whole (`-(x-y)`), and
/// fractions over one number are joined (`(@e^w+𝒊)/2`).
pub(crate) fn factored(n: MathNode) -> MathNode {
	match n {
		MathNode::List(items) => MathNode::List(items.into_iter().map(factored).collect()),
		MathNode::Matrix(rows) => MathNode::Matrix(
			rows.into_iter()
				.map(|r| r.into_iter().map(factored).collect())
				.collect(),
		),
		MathNode::Binary {
			op: op @ (BinaryOp::Eq | BinaryOp::And | BinaryOp::Or),
			lhs,
			rhs,
		} => MathNode::binary(op, factored(*lhs), factored(*rhs)),
		n if leading_sum(&n) && main_variable(&n).is_some() => numerator_sign(join_fractions(n)),
		n => n,
	}
}

/// `a/2+b/2` → `(a+b)/2`.
fn join_fractions(n: MathNode) -> MathNode {
	fn strip(n: &MathNode, den: &MathNode) -> Option<MathNode> {
		match n {
			MathNode::Binary {
				op: op @ (BinaryOp::Add | BinaryOp::Sub),
				lhs,
				rhs,
			} => Some(MathNode::binary(*op, strip(lhs, den)?, strip(rhs, den)?)),
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} if **rhs == *den => Some((**lhs).clone()),
			_ => None,
		}
	}
	let mut first = &n;
	while let MathNode::Binary {
		op: BinaryOp::Add | BinaryOp::Sub,
		lhs,
		..
	} = first
	{
		first = lhs;
	}
	match first {
		MathNode::Binary {
			op: BinaryOp::Div, rhs, ..
		} if matches!(rhs.as_ref(), MathNode::Number(Number::Integer(_))) => match strip(&n, rhs) {
			Some(sum) => fraction(numerator_sign(sum), (**rhs).clone()),
			None => n,
		},
		_ => n,
	}
}

/// TI's arbitrary constants 𝑐1, 𝑛1 (or one still to be numbered).
fn is_arbitrary(s: &str) -> bool {
	s.starts_with([nspire_math::chars::ARB_REAL, nspire_math::chars::ARB_INT])
}

/// Where a variable stands in TI's sums (session EB): the letters r to z, then a to q, then longer names, then Greek
/// letters (x+a, b*x+2*b, a1+b1, x+α).
fn sum_rank((_, name): &(u8, String)) -> (u8, String) {
	// The x of an integral after x:=7 has a name of its own.
	let mut chars = name.trim_end_matches('\u{1}').chars();
	let group = match (chars.next(), chars.next()) {
		(Some('r'..='z'), None) => 0,
		(Some('a'..='q'), None) => 1,
		(Some('\u{391}'..='\u{3C9}'), _) => 3,
		_ => 2,
	};
	(group, name.clone())
}

fn main_variable(n: &MathNode) -> Option<(u8, String)> {
	let mut vars = Vec::new();
	variables(n, &mut vars);
	vars.iter().map(sum_rank).min()
}

/// The place of one variable in a term: a term without a further variable comes last.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Place {
	/// The variable, then the place of a function of it (before every power), then the higher degree first.
	Variable((u8, String), u8, Reverse<i64>),
	End(bool, u8, Reverse<RootKey>),
}

const NO_FUNCTION: u8 = 21;

/// The place of a function among functions of the same variable: cos(x)+sin(x)+ln(x)+ℯ^x, sign(x)+abs(x); of two
/// calls, the one of a difference first (sin(x-y)+sin(x+y)), then of a sum (f(x+h)-f(x)).
fn function_rank(n: &MathNode) -> u8 {
	match n {
		MathNode::Call { name, args } => {
			let argument = match args.as_slice() {
				[MathNode::Binary { op: BinaryOp::Sub, .. }] => 0,
				[MathNode::Binary { op: BinaryOp::Add, .. }] => 1,
				_ => 2,
			};
			let place = match name.as_str() {
				"cos" => 0,
				"sin" => 1,
				"ln" => 3,
				"sign" => 5,
				"abs" => 6,
				_ => 2,
			};
			3 * place + argument
		}
		MathNode::Binary {
			op: BinaryOp::Pow, lhs, ..
		} if matches!(lhs.as_ref(), MathNode::Constant(Constant::E)) => 12,
		MathNode::Binary {
			op: BinaryOp::Pow | BinaryOp::Div,
			lhs,
			..
		} => function_rank(lhs),
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => match function_rank(rhs) {
			NO_FUNCTION => function_rank(lhs),
			k => k,
		},
		MathNode::Prefix { arg, .. } => function_rank(arg),
		_ => NO_FUNCTION,
	}
}

/// TI's order of the terms of a sum: by the main variable and its degree, then by the next variable
/// (x*y+b*x+2*y+2*b).
fn term_key(n: &MathNode) -> Vec<Place> {
	let mut vars = Vec::new();
	variables(n, &mut vars);
	let mut vars: Vec<_> = vars.iter().map(sum_rank).collect();
	vars.sort();
	vars.dedup();
	let mut key: Vec<Place> = vars
		.into_iter()
		.map(|v| {
			let d = degree(n, &v.1);
			let rank = if d > FUNCTION / 2.0 {
				function_rank(n)
			} else {
				NO_FUNCTION
			};
			// Sixtieths tell the roots apart: x^(3/2), x, √(x), x^(1/3).
			Place::Variable(v, rank, Reverse((d * 60.0).round() as i64))
		})
		.collect();
	// Constants: π and logarithms, then roots, the one with the largest prime first (√(5)+√(6)+√(3)), then rational
	// numbers, then the imaginary part (2*x+√(5)+1).
	let mut root = Vec::new();
	let kind = match constant_root(n, &mut root) {
		_ if has_imaginary(n) => 3,
		_ if is_rational(n) => 2,
		only => u8::from(only),
	};
	if kind != 1 || !key.is_empty() {
		root.clear();
	}
	// A power with a negative exponent goes after its positive twin, whatever order Giac gives: @e^x-@e^(-x).
	key.push(Place::End(
		negative_power(n),
		if key.is_empty() { kind } else { 0 },
		Reverse(root),
	));
	key
}

/// Whether a term is built of numbers and their roots only; the largest root goes to `root`.
fn constant_root(n: &MathNode, root: &mut RootKey) -> bool {
	let whole = |n: &MathNode| match n {
		MathNode::Number(Number::Integer(v)) => Some(BigInt::from(v.clone())),
		_ => None,
	};
	let mut found = |n: &MathNode, exponent| {
		let key = whole(n).map(|n| root_key(&n, exponent));
		*root = std::mem::take(root).max(key.unwrap_or_default());
	};
	match n {
		MathNode::Number(_) => true,
		MathNode::Prefix { arg, .. } => constant_root(arg, root),
		MathNode::Call { name, args } if name == SQRT && args.len() == 1 => {
			found(&args[0], Ratio::new(1, 2));
			constant_root(&args[0], root)
		}
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} => {
			if let MathNode::Binary {
				op: BinaryOp::Div,
				lhs: p,
				rhs: q,
			} = rhs.as_ref()
				&& let (Some(p), Some(q)) = (whole(p).and_then(|p| p.to_i64()), whole(q).and_then(|q| q.to_i64()))
				&& q > 0
			{
				found(lhs, Ratio::new(p.into(), q.into()));
			}
			constant_root(lhs, root) && constant_root(rhs, &mut Vec::new())
		}
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div,
			lhs,
			rhs,
		} => {
			let left = constant_root(lhs, root);
			constant_root(rhs, root) && left
		}
		_ => false,
	}
}

/// Whether a term is a whole number, a decimal or a fraction of them, with or without a sign.
fn is_rational(n: &MathNode) -> bool {
	match n {
		MathNode::Number(_) => true,
		MathNode::Prefix { arg, .. } => is_rational(arg),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => is_rational(lhs) && is_rational(rhs),
		_ => false,
	}
}

/// Whether a term is a power with a negative exponent, with or without a sign and factors.
fn negative_power(n: &MathNode) -> bool {
	match n {
		MathNode::Prefix { arg, .. } => negative_power(arg),
		MathNode::Binary {
			op: BinaryOp::Mul | BinaryOp::Div,
			lhs,
			rhs,
		} => negative_power(lhs) || negative_power(rhs),
		MathNode::Binary {
			op: BinaryOp::Pow, rhs, ..
		} => leading_negative(rhs),
		_ => false,
	}
}

/// The degree that a function of a variable counts as.
const FUNCTION: f64 = 1000.0;

/// Degree of `n` in the variable `v` (lowercase); a root counts as a power, a function as `FUNCTION`.
fn degree(n: &MathNode, v: &str) -> f64 {
	let whole = |k: &MathNode| match k {
		MathNode::Number(Number::Integer(k)) => u32::try_from(k.clone()).ok().map(f64::from),
		_ => None,
	};
	let mentions = |m: &MathNode| {
		let mut vars = Vec::new();
		variables(m, &mut vars);
		vars.iter().any(|(_, x)| x == v)
	};
	match n {
		MathNode::Symbol(s) => f64::from(u8::from(s.eq_ignore_ascii_case(v))),
		MathNode::Call { name, args } if name == SQRT && args.len() == 1 => degree(&args[0], v) / 2.0,
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} => match rhs.as_ref() {
			k if whole(k).is_some() => degree(lhs, v) * whole(k).unwrap_or(1.0),
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs: p,
				rhs: q,
			} if whole(p).is_some() && whole(q).is_some() => degree(lhs, v) * whole(p).unwrap_or(1.0) / whole(q).unwrap_or(1.0),
			_ if mentions(n) => FUNCTION,
			_ => 0.0,
		},
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => degree(lhs, v) + degree(rhs, v),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => degree(lhs, v) - degree(rhs, v),
		MathNode::Prefix { arg, .. } => degree(arg, v),
		other if mentions(other) => FUNCTION,
		_ => 0.0,
	}
}

/// The variables of a node, as TI orders them: Greek letters before Latin ones (`θ*r`), then by name.
fn variables(n: &MathNode, out: &mut Vec<(u8, String)>) {
	match n {
		// Arbitrary constants count as constants (a sum puts them last: x^2/2+𝑐4).
		MathNode::Symbol(s) if is_arbitrary(s) => {}
		MathNode::Symbol(s) => {
			let greek = s.chars().next().is_some_and(|c| ('\u{391}'..='\u{3C9}').contains(&c));
			out.push((u8::from(!greek), s.to_ascii_lowercase()));
		}
		MathNode::List(items) | MathNode::Call { args: items, .. } => items.iter().for_each(|i| variables(i, out)),
		MathNode::Matrix(rows) => rows.iter().flatten().for_each(|i| variables(i, out)),
		MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => variables(arg, out),
		MathNode::Binary { lhs, rhs, .. } => {
			variables(lhs, out);
			variables(rhs, out);
		}
		_ => {}
	}
}

fn flatten_sum<'t>(args: &'t [Tree], out: &mut Vec<&'t Tree>) {
	for a in args {
		match a {
			Tree::Op(n, inner)
				if n == "+" && !(inner.len() == 1 && matches!(&inner[0], Tree::Ident(i) if i == "infinity")) =>
			{
				flatten_sum(inner, out)
			}
			other => out.push(other),
		}
	}
}

/// Whether a tree calls the operator `name` anywhere.
fn mentions(t: &Tree, name: &str) -> bool {
	match t {
		Tree::Op(n, args) => n == name || args.iter().any(|a| mentions(a, name)),
		Tree::Vec(_, items) => items.iter().any(|a| mentions(a, name)),
		Tree::Complex(a, b) => mentions(a, name) || mentions(b, name),
		_ => false,
	}
}

fn is_call(n: &MathNode, name: &str) -> bool {
	matches!(n, MathNode::Call { name: c, args } if c == name && args.len() == 1)
}

/// `a/b` in TI's shape: a negative numerator carries the sign (`(-3)/2`, `(-π)/2`).
fn fraction(num: MathNode, den: MathNode) -> MathNode {
	MathNode::binary(BinaryOp::Div, num, den)
}

/// Negate a product or fraction the way TI writes it: the sign goes on the first factor of the numerator
/// (`-2*x`, `(-x)/2`); sums and powers are negated as a whole (`-(x+1)`, `-x^2`).
pub(crate) fn negate_leading(n: MathNode) -> MathNode {
	match n {
		MathNode::Binary {
			op: op @ (BinaryOp::Mul | BinaryOp::Div),
			lhs,
			rhs,
		} => MathNode::binary(op, negate_leading(*lhs), *rhs),
		MathNode::Prefix {
			op: nspire_math::PrefixOp::Neg,
			arg,
		} => *arg,
		other => MathNode::negate(other),
	}
}

/// A relation with the variable side first, as TI shows it: Giac stores `x<3` as `3>x`.
fn relation(op: &str, a: MathNode, b: MathNode) -> MathNode {
	let op = match op {
		"<" => BinaryOp::Lt,
		"<=" => BinaryOp::Le,
		">" => BinaryOp::Gt,
		_ => BinaryOp::Ge,
	};
	let constant = |n: &MathNode| match n {
		MathNode::Number(_) | MathNode::Constant(_) => true,
		MathNode::Prefix { arg, .. } => matches!(arg.as_ref(), MathNode::Number(_) | MathNode::Constant(_)),
		MathNode::Binary { lhs, rhs, .. } => {
			matches!(lhs.as_ref(), MathNode::Number(_)) && matches!(rhs.as_ref(), MathNode::Number(_))
		}
		_ => false,
	};
	if constant(&a) && !constant(&b) {
		let flipped = match op {
			BinaryOp::Lt => BinaryOp::Gt,
			BinaryOp::Le => BinaryOp::Ge,
			BinaryOp::Gt => BinaryOp::Lt,
			_ => BinaryOp::Le,
		};
		return MathNode::binary(flipped, b, a);
	}
	MathNode::binary(op, a, b)
}

/// A numerator sum whose terms are all negative is written `-(…)`, as TI does: `(-(√(d)+b))/(2*a)`.
fn numerator_sign(n: MathNode) -> MathNode {
	// In TI's term order (no positive term moved to the front), a numerator that leads with a minus is negated as a
	// whole: (1-sin(z))/(ℯ^z+1) is (-(sin(z)-1))/(ℯ^z+1), -a-b is -(a+b).
	let mut terms: Vec<(bool, MathNode)> = Vec::new();
	let mut cur = n.clone();
	while let MathNode::Binary {
		op: op @ (BinaryOp::Add | BinaryOp::Sub),
		lhs,
		rhs,
	} = cur
	{
		terms.push((op == BinaryOp::Sub, *rhs));
		cur = *lhs;
	}
	terms.push((false, cur));
	if terms.len() < 2 {
		return n;
	}
	let mut terms: Vec<(bool, MathNode)> = terms
		.into_iter()
		.rev()
		.map(|(neg, t)| {
			if leading_negative(&t) {
				(!neg, negate_leading(t))
			} else {
				(neg, t)
			}
		})
		.collect();
	terms.sort_by_key(|(_, t)| term_key(t));
	if !terms[0].0 {
		return n;
	}
	let mut it = terms.into_iter();
	let first = it.next().map(|(_, t)| t).unwrap_or_else(|| MathNode::int(0));
	MathNode::negate(it.fold(first, |acc, (neg, t)| {
		MathNode::binary(if neg { BinaryOp::Add } else { BinaryOp::Sub }, acc, t)
	}))
}

/// TI keeps `x^(3/2)` where Giac writes `x*√(x)` (oracle row `x^(1/2)*x`, guide taylor row): the root of a base
/// with a variable joins that base's whole power in the same product. A number keeps its root (`2*√(2)`).
fn merge_roots(factors: &mut Vec<MathNode>) {
	// (base, n, d) of base^(n/d) with d > 1.
	let root = |g: &MathNode| -> Option<(MathNode, BigUint, BigUint)> {
		match g {
			MathNode::Call { name, args } if name == SQRT && args.len() == 1 => {
				Some((args[0].clone(), 1u32.into(), 2u32.into()))
			}
			MathNode::Binary {
				op: BinaryOp::Pow,
				lhs,
				rhs,
			} => match rhs.as_ref() {
				MathNode::Binary {
					op: BinaryOp::Div,
					lhs: n,
					rhs: d,
				} => match (n.as_ref(), d.as_ref()) {
					(MathNode::Number(Number::Integer(n)), MathNode::Number(Number::Integer(d))) => {
						Some(((**lhs).clone(), n.clone(), d.clone()))
					}
					_ => None,
				},
				_ => None,
			},
			_ => None,
		}
	};
	let mut i = 0;
	while i < factors.len() {
		let Some((base, p, q)) = root(&factors[i]).filter(|(b, ..)| main_variable(b).is_some()) else {
			i += 1;
			continue;
		};
		let whole = |g: &MathNode| -> Option<BigUint> {
			match g {
				g if *g == base => Some(BigUint::one()),
				MathNode::Binary {
					op: BinaryOp::Pow,
					lhs,
					rhs,
				} if **lhs == base => match rhs.as_ref() {
					MathNode::Number(Number::Integer(n)) => Some(n.clone()),
					_ => None,
				},
				_ => None,
			}
		};
		let Some((j, n)) = factors.iter().enumerate().find_map(|(j, g)| whole(g).map(|n| (j, n))) else {
			i += 1;
			continue;
		};
		let exponent = MathNode::binary(
			BinaryOp::Div,
			MathNode::Number(Number::Integer(n * &q + p)),
			MathNode::Number(Number::Integer(q)),
		);
		factors[j] = MathNode::binary(BinaryOp::Pow, base, exponent);
		factors.remove(i);
		i = 0;
	}
}

/// TI writes the factor `(a-b)` before its conjugate `(a+b)`, but `(x+√(3))` before `(x-√(3))` when the
/// term holds a root (guide and TI 6.3: factor(x^2-3,x), cFactor(x^2+3,x), factor(x^2-2*x-1,x)).
fn order_conjugate_factors(factors: &mut [MathNode]) {
	for i in 0..factors.len() {
		for j in i + 1..factors.len() {
			if plus_conjugate(&factors[i], &factors[j]) == Some((false, true))
				|| plus_conjugate(&factors[j], &factors[i]).is_some_and(|(root, _)| root)
			{
				factors.swap(i, j);
			}
		}
	}
}

/// Whether `p` is `q` with one term's − turned into +: (the term holds a root, it is the outermost term).
fn plus_conjugate(p: &MathNode, q: &MathNode) -> Option<(bool, bool)> {
	let (MathNode::Binary { op: o1, lhs: a, rhs: b }, MathNode::Binary { op: o2, lhs: c, rhs: d }) = (p, q) else {
		return None;
	};
	if b != d {
		return None;
	}
	match (o1, o2) {
		(BinaryOp::Add, BinaryOp::Sub) if a == c => {
			let mut root = false;
			visit(b, &mut |n| {
				root |= matches!(n, MathNode::Call { name, .. } if name == SQRT)
					|| matches!(n, MathNode::Binary { op: BinaryOp::Pow, rhs, .. }
						if matches!(rhs.as_ref(), MathNode::Binary { op: BinaryOp::Div, .. }));
			});
			Some((root, true))
		}
		(BinaryOp::Add, BinaryOp::Add) | (BinaryOp::Sub, BinaryOp::Sub) => {
			plus_conjugate(a, c).map(|(root, _)| (root, false))
		}
		_ => None,
	}
}

/// Whether a term starts with a minus sign (`-x`, `-2*x`, `(-3)/2`).
pub(crate) fn leading_negative(n: &MathNode) -> bool {
	match n {
		MathNode::Prefix {
			op: nspire_math::PrefixOp::Neg,
			..
		} => true,
		MathNode::Binary {
			op: BinaryOp::Mul | BinaryOp::Div,
			lhs,
			..
		} => leading_negative(lhs),
		_ => false,
	}
}

fn negative_exponent(t: &Tree) -> bool {
	match t {
		Tree::Int(v) => v.is_negative(),
		Tree::Rat(n, _) => n.is_negative(),
		Tree::Op(n, a) => n == "-" && a.len() == 1,
		_ => false,
	}
}

fn negate_exponent(t: &Tree) -> Tree {
	match t {
		Tree::Int(v) => Tree::Int(-v),
		Tree::Rat(n, d) => Tree::Rat(-n, d.clone()),
		Tree::Op(_, a) => a[0].clone(),
		other => other.clone(),
	}
}

fn chain(op: BinaryOp, items: Vec<MathNode>) -> Option<MathNode> {
	let mut iter = items.into_iter();
	let first = iter.next()?;
	Some(iter.fold(first, |acc, x| MathNode::binary(op, acc, x)))
}

fn is_one(n: &MathNode) -> bool {
	matches!(n, MathNode::Number(Number::Integer(v)) if v.is_one())
}

pub(crate) fn is_zero(n: &MathNode) -> bool {
	matches!(n, MathNode::Number(Number::Integer(v)) if v.is_zero())
		|| matches!(n, MathNode::Number(Number::Float(d)) if d.is_zero())
}

/// Whether a converted result contains the imaginary unit.
pub(crate) fn has_imaginary(n: &MathNode) -> bool {
	match n {
		MathNode::Constant(Constant::I) => true,
		MathNode::Binary {
			op: BinaryOp::Angle, ..
		} => true,
		MathNode::List(items) | MathNode::Call { args: items, .. } => items.iter().any(has_imaginary),
		MathNode::Matrix(rows) => rows.iter().flatten().any(has_imaginary),
		MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => has_imaginary(arg),
		MathNode::Binary { lhs, rhs, .. } => has_imaginary(lhs) || has_imaginary(rhs),
		MathNode::Index { base, indices } => has_imaginary(base) || indices.iter().any(has_imaginary),
		_ => false,
	}
}

#[cfg(test)]
mod tests {
	use super::super::tree::parse_tree;
	use super::*;
	use nspire_math::{Notation, PrintOptions, to_linear_with};

	fn show(sexp: &str) -> String {
		let s = DisplaySettings::default();
		let b = Back {
			settings: &s,
			flat_is_vector: false,
			keep_ln: false,
			keep_order: false,
		};
		let node = b.node(&parse_tree(sexp).expect("tree")).expect("converts");
		to_linear_with(
			&node,
			&PrintOptions {
				notation: Notation::Plain,
				explicit_fractions: false,
			},
		)
	}

	#[test]
	fn floats() {
		assert_eq!(float_node("0.-00000000000000"), float_node("0."));
		assert_eq!(
			float_node("0.1234567890123450e15").map(|n| n.to_string()),
			Some("123456789012345.".into())
		);
		assert_eq!(float_node("1").map(|n| n.to_string()), Some("1.".into()));
		assert_eq!(
			float_node("-6.6e+19").map(|n| n.to_string()),
			Some("\u{2212}66000000000000000000.".into())
		);
		assert_eq!(
			float_node("0.99999999999999996250000e-9").map(|n| n.to_string()),
			float_node("1e-9").map(|n| n.to_string())
		);
		assert_eq!(float_node("x"), None);
		assert_eq!(float_node(""), None);
	}

	#[test]
	fn ti_forms() {
		let x = "(i .116.90.120.)";
		assert_eq!(show(&format!("(o .43. {x} -1)")), "x-1");
		assert_eq!(show(&format!("(o .42. (o .105.110.118. 2) {x})")), "x/2");
		assert_eq!(show(&format!("(o .94. {x} (q 1 2))")), "√(x)");
		assert_eq!(show(&format!("(o .94. {x} -1)")), "1/x");
		assert_eq!(show("(c 1 -2)"), "1-2*@i");
		assert_eq!(show("(c 0 1)"), "@i");
		assert_eq!(show("(v 0 (v 0 1 2) (v 0 3 4))"), "[[1,2][3,4]]");
		assert_eq!(show("(v 23 1 2)"), "{1,2}");
		assert_eq!(show(&format!("(o .101.120.112. {x})")), "@e^x");
		// Giac 2.1 keeps tanh⁻¹ of a fraction; TI shows it through ln.
		let atanh = |q: &str| show(&format!("(o {} {q})", code("atanh")));
		assert_eq!(atanh("(q 1 5)"), "ln(3/2)/2");
		assert_eq!(atanh("(q -1 3)"), "-ln(2)/2");
		assert_eq!(atanh("(q 1 2)"), "ln(3)/2");
		assert_eq!(atanh("(q 3 2)"), "tanh⁻¹(3/2)");
	}

	/// A Giac name or operator as the serializer codes it.
	fn code(name: &str) -> String {
		name.bytes().fold(String::from("."), |acc, b| format!("{acc}{b}."))
	}

	#[test]
	fn terms_and_factors_in_ti_order() {
		let v = |n: &str| format!("(i {})", code(&format!("tZ{n}")));
		let op = |o: &str, args: Vec<String>| format!("(o {} {})", code(o), args.join(" "));
		let (x, y, r, a, b) = (v("x"), v("y"), v("r"), v("a"), v("b"));
		let theta = format!("(i {})", code("tZX3b8Y"));
		// The orders the oracle showed for entries Giac orders otherwise.
		assert_eq!(show(&op("*", vec![r, op("cos", vec![theta])])), "cos(θ)*r");
		assert_eq!(show(&op("*", vec![b, op("sin", vec![a.clone()])])), "sin(a)*b");
		assert_eq!(show(&op("*", vec![y.clone(), op("exp", vec![x.clone()])])), "@e^x*y");
		assert_eq!(
			show(&op("+", vec![op("^", vec![y.clone(), "2".into()]), x.clone()])),
			"x+y^2"
		);
		assert_eq!(
			show(&op("+", vec![op("sqrt", vec!["3".into()]), op("cos", vec![x.clone()])])),
			"cos(x)+√(3)"
		);
		assert_eq!(
			show(&op("+", vec![op("sin", vec![y]), op("cos", vec![x.clone()])])),
			"cos(x)+sin(y)"
		);
		// Sums put the letters r to z before a to q, and compare equal main variables on the next one.
		let (a, x, y) = (v("a"), v("x"), v("y"));
		let times = |p: &String, q: &String| op("*", vec![p.clone(), q.clone()]);
		assert_eq!(show(&op("+", vec![a.clone(), x.clone()])), "x+a");
		assert_eq!(
			show(&op("+", vec![x.clone(), times(&a, &x), y.clone(), times(&x, &y)])),
			"x*y+a*x+x+y"
		);
		// Arbitrary constants lead a product; a fresh one is left for the engine to number.
		let (pi, n0) = (format!("(i {})", code("pi")), format!("(i {})", code("n_0")));
		assert_eq!(show(&op("*", vec![pi, n0])), "@n#0*π");
	}

	#[test]
	fn unknown_results_are_errors() {
		let s = DisplaySettings::default();
		let b = Back {
			settings: &s,
			flat_is_vector: false,
			keep_ln: false,
			keep_order: false,
		};
		for t in ["(fn)", "(r .63.)", "(o .119.101.105.114.100. 1)", "(i .113.)"] {
			assert!(b.node(&parse_tree(t).expect("tree")).is_err(), "{t}");
		}
	}
}
