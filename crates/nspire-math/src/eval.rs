//! A native numeric evaluator: the fast path for concrete values and the sampler for graphs. Not a CAS.
//!
//! [`evaluate`] follows TI's Auto rule: exact rational arithmetic, and an operation becomes approximate (a 64-bit
//! float) when one of its operands is, so `{1.,2,3}/{4,5,6}` is `{0.25,2/5,1/2}`. Irrational exact values (`π`,
//! `sin(1)`, `√(2)`) are computed only when the expression contains a decimal number or the mode is
//! Approximate (which makes every number approximate). Anything symbolic, or any result that TI's CAS
//! would decide (irrational exact values such as `√(2)`, `sin(1)`, non-real values outside Real mode, unknown
//! functions, statements), returns [`EvalError::NeedsCas`]: the caller then asks the CAS. Definite TI errors come
//! back as [`EvalError::Ti`] with TI's code and message.
//!
//! [`compile`] turns an expression in one variable into a closure over `f64` for plotting: `NaN` marks points
//! where the function is undefined or not real.

use crate::format::{AngleMode, CalculationMode, ComplexFormat, DisplaySettings};
use crate::name_key;
use crate::node::{
	BinaryOp, Constant, DERIVATIVE, Decimal, INTEGRAL, MathNode, Number, PRODUCT, PostfixOp, PrefixOp, SQRT, SUM,
};
use crate::random::Random;
use num_bigint::{BigInt, BigUint};
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::cell::Cell;
use std::f64::consts::PI;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

/// A concrete value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
	/// A real number.
	Number(Num),
	/// `true` / `false`.
	Bool(bool),
	/// A string.
	Str(String),
	/// A list.
	List(Vec<Value>),
	/// A matrix (rows of cells).
	Matrix(Vec<Vec<Value>>),
	/// The empty element `_`.
	Void,
	/// `undef`.
	Undef,
}

/// A real number: exact rational or approximate.
#[derive(Debug, Clone, PartialEq)]
pub enum Num {
	/// Exact.
	Exact(BigRational),
	/// Approximate.
	Approx(f64),
	/// Approximate and past the range of an `f64`, with 14 digits: TI's numbers go from 10^−999 to 10^1000.
	Far(BigRational),
}

/// Why the fast path gave no value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvalError {
	/// Not a concrete computation: ask the CAS.
	NeedsCas,
	/// A TI error (reference guide p. 263).
	Ti {
		/// TI's error code (`errCode`).
		code: u16,
		/// TI's message.
		message: &'static str,
	},
}

impl fmt::Display for EvalError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			EvalError::NeedsCas => f.write_str("needs the CAS"),
			EvalError::Ti { message, .. } => write!(f, "Error: {message}"),
		}
	}
}

impl std::error::Error for EvalError {}

const DIMENSION: EvalError = EvalError::Ti {
	code: 230,
	message: "Dimension",
};
const DIMENSION_MISMATCH: EvalError = EvalError::Ti {
	code: 240,
	message: "Dimension mismatch",
};
const DOMAIN: EvalError = EvalError::Ti {
	code: 260,
	message: "Domain error",
};
const DATA_TYPE: EvalError = EvalError::Ti {
	code: 210,
	message: "Invalid Data type",
};
const EXPRESSION: EvalError = EvalError::Ti {
	code: 160,
	message: "Argument must be an expression",
};
const BOOLEAN: EvalError = EvalError::Ti {
	code: 60,
	message: "Argument must be a Boolean expression or integer",
};
const NON_REAL: EvalError = EvalError::Ti {
	code: 800,
	message: "Non-real result",
};
const ARGUMENT: EvalError = EvalError::Ti {
	code: 40,
	message: "Argument error",
};
const OVERFLOW: EvalError = EvalError::Ti {
	code: 830,
	message: "Overflow",
};
const EXHAUSTED: EvalError = EvalError::Ti {
	code: 672,
	message: "Resource exhaustion",
};
const CAS: EvalError = EvalError::NeedsCas;

/// User-function calls one evaluation or compilation may make. A document's functions can call each other twice
/// each, 30 deep: 2^30 calls. Past this the CAS takes over, which has bounds of its own.
const MAX_CALLS: u32 = 100_000;

/// Most milliseconds in the integrals of one entry before the CAS takes over.
const MAX_SAMPLING: u32 = 5_000;

/// TI's warning "Questionable accuracy".
const QUESTIONABLE: u16 = 10_003;
/// The longest list that a command makes. TI makes 10,000 elements and not 65,535.
const MAX_LIST: usize = 10_000;

/// The same for a graph, whose calls all run again at each of its hundreds of points.
const MAX_GRAPH_CALLS: u32 = 4_000;

/// Nodes inside each other that a compilation may go through: 16 functions of 900 terms, each with the one before in
/// it, are 14 400. A window's thread has a stack of 8 MiB for about 7000.
const MAX_LEVELS: u32 = 4_000;

/// Counts a user-function call against `max`.
fn count_call(calls: &Cell<u32>, max: u32) -> Result<(), EvalError> {
	calls.set(calls.get() + 1);
	if calls.get() > max { Err(CAS) } else { Ok(()) }
}

/// A user-defined function with a single-expression body.
#[derive(Debug, Clone, PartialEq)]
pub struct UserFunction {
	/// Parameter names.
	pub params: Vec<String>,
	/// The body.
	pub body: MathNode,
}

/// Where names get their values (the problem's symbol table).
pub trait Environment {
	/// The value of a variable, by the name as written (TI names are case-insensitive: compare accordingly).
	fn variable(&self, _name: &str) -> Option<Value> {
		None
	}
	/// The expression that a variable holds when it is no plain number (`x^2+1`, `√(2)`), for [`compile`]: its names
	/// can be those of the graph or of the integral around it.
	fn formula(&self, _name: &str) -> Option<MathNode> {
		None
	}
	/// A user-defined function.
	fn function(&self, _name: &str) -> Option<UserFunction> {
		None
	}
	/// The random numbers of the document, for `rand()` and the like.
	fn random(&self) -> Option<&Random> {
		None
	}
	/// Tells that the answer has a warning, by TI's code. Whether the user gets to see it: if not, a doubtful number
	/// is no number.
	fn warn(&self, _code: u16) -> bool {
		false
	}

	/// A function of `args` numbers that has no formula (`normpdf`), by its name in lower case, for [`compile`].
	fn real(&self, _name: &str, _args: usize, _angle: AngleMode) -> Option<RealFunction> {
		None
	}
}

/// A function of numbers, `NaN` where it has no value.
pub type RealFunction = std::sync::Arc<dyn Fn(&[f64]) -> f64 + Send + Sync>;

/// No variables, no functions.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoEnvironment;

impl Environment for NoEnvironment {}

/// Evaluate `node` under the document settings (angle mode, Auto/Approximate/Exact, Real/complex).
pub fn evaluate(node: &MathNode, env: &dyn Environment, settings: &DisplaySettings) -> Result<Value, EvalError> {
	let force = settings.calculation == CalculationMode::Approximate;
	let (calls, sampling) = (Cell::new(0), Cell::new(0));
	let mut e = Evaluator {
		env,
		s: settings,
		force_approx: false,
		approx: force || (settings.calculation == CalculationMode::Auto && contains_float(node)),
		small: Cell::new(false),
		locals: Vec::new(),
		depth: 0,
		calls: &calls,
		sampling: &sampling,
	};
	if force { e.decimal(node) } else { e.eval(node) }
}

/// The decimal value of a stored value: `1/4`, `√(2)` and `{0,π/2}` are exact in the document, and a program or a
/// plot wants numbers. `settings` give the angle unit of a stored `sin(1)`.
pub fn decimal_value(node: &MathNode, settings: &DisplaySettings) -> Result<Value, EvalError> {
	let approximate = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..*settings
	};
	evaluate(node, &NoEnvironment, &approximate)
}

fn contains_float(n: &MathNode) -> bool {
	match n {
		MathNode::Number(Number::Float(_)) => true,
		MathNode::List(items) | MathNode::Call { args: items, .. } | MathNode::Statements(items) => {
			items.iter().any(contains_float)
		}
		MathNode::Matrix(rows) => rows.iter().flatten().any(contains_float),
		MathNode::Index { base, indices } => contains_float(base) || indices.iter().any(contains_float),
		MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => contains_float(arg),
		MathNode::Binary { lhs, rhs, .. } => contains_float(lhs) || contains_float(rhs),
		_ => false,
	}
}

impl Value {
	/// The value as a result tree, for [`crate::format::format_result`]. Approximate numbers carry TI's 14
	/// significant digits.
	pub fn to_node(&self) -> MathNode {
		match self {
			Value::Number(n) => n.to_node(),
			Value::Bool(b) => MathNode::Constant(if *b { Constant::True } else { Constant::False }),
			Value::Str(s) => MathNode::Str(s.clone()),
			Value::List(items) => MathNode::List(items.iter().map(Value::to_node).collect()),
			Value::Matrix(rows) => {
				MathNode::Matrix(rows.iter().map(|r| r.iter().map(Value::to_node).collect()).collect())
			}
			Value::Void => MathNode::Void,
			Value::Undef => MathNode::Constant(Constant::Undef),
		}
	}

	/// A whole number.
	pub fn int(v: i64) -> Value {
		Value::Number(Num::Exact(BigRational::from_integer(BigInt::from(v))))
	}

	fn as_num(&self) -> Result<&Num, EvalError> {
		match self {
			Value::Number(n) => Ok(n),
			Value::Str(_) => Err(DATA_TYPE),
			Value::Bool(_) => Err(EXPRESSION),
			_ => Err(CAS),
		}
	}
}

impl Num {
	/// The value as an `f64`.
	pub fn to_f64(&self) -> f64 {
		match self {
			Num::Exact(r) | Num::Far(r) => r.to_f64().unwrap_or(f64::NAN),
			Num::Approx(x) => *x,
		}
	}

	/// Whether it is below 0, also where an `f64` is −0.
	pub fn is_negative(&self) -> bool {
		match self {
			Num::Exact(r) | Num::Far(r) => r.is_negative(),
			Num::Approx(x) => *x < 0.0,
		}
	}

	/// Whether an `f64` cannot hold it.
	fn is_far(&self) -> bool {
		match self {
			Num::Exact(r) => !r.is_zero() && !self.to_f64().is_normal(),
			Num::Approx(_) => false,
			Num::Far(_) => true,
		}
	}

	/// `None` for ∞ and `undef`.
	fn rational(&self) -> Option<BigRational> {
		match self {
			Num::Exact(r) | Num::Far(r) => Some(r.clone()),
			Num::Approx(x) => BigRational::from_float(*x),
		}
	}

	fn to_node(&self) -> MathNode {
		match self {
			Num::Exact(r) => {
				let int = |v: &BigInt| {
					let n = MathNode::Number(Number::Integer(v.magnitude().clone()));
					if v.is_negative() { MathNode::negate(n) } else { n }
				};
				if r.is_integer() {
					int(r.numer())
				} else {
					MathNode::binary(BinaryOp::Div, int(r.numer()), int(r.denom()))
				}
			}
			Num::Approx(x) if x.is_nan() => MathNode::Constant(Constant::Undef),
			Num::Approx(x) => {
				let node = if x.is_infinite() {
					MathNode::Constant(Constant::Infinity)
				} else {
					MathNode::Number(Number::Float(decimal14(x.abs())))
				};
				if *x < 0.0 { MathNode::negate(node) } else { node }
			}
			Num::Far(r) => {
				let (m, tens) = scaled(r);
				let d = decimal14(m.abs());
				let node = MathNode::Number(Number::Float(Decimal::new(d.digits, d.exponent + tens)));
				if m < 0.0 { MathNode::negate(node) } else { node }
			}
		}
	}

	fn is_zero(&self) -> bool {
		match self {
			Num::Exact(r) => r.is_zero(),
			Num::Approx(x) => *x == 0.0,
			Num::Far(_) => false,
		}
	}

	fn integer(&self) -> Option<BigInt> {
		match self {
			Num::Exact(r) if r.is_integer() => Some(r.numer().clone()),
			_ => None,
		}
	}
}

/// A finite `f64` magnitude rounded to 14 significant digits, TI's internal precision.
fn decimal14(x: f64) -> Decimal {
	let s = format!("{x:.13e}");
	let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
	let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
	let exp: i64 = exp.parse().unwrap_or(0);
	Decimal::new(
		BigUint::parse_bytes(digits.as_bytes(), 10).unwrap_or_default(),
		exp - 13,
	)
}

fn exact(r: BigRational) -> Value {
	Value::Number(Num::Exact(r))
}

/// An approximate result with TI's 14 digits: `4.35*100` is 435 there, not the 434.99999999999994 of binary numbers
/// (`int` of it is 435), and `0.1+0.2=0.3` is true.
///
/// # Errors
/// TI's Overflow past the range of an `f64`. TI's own numbers go on to 10^1000.
fn approx(x: f64) -> Result<Value, EvalError> {
	if x.is_infinite() {
		return Err(OVERFLOW);
	}
	if x.is_nan() {
		return Ok(Value::Undef);
	}
	Ok(Value::Number(Num::Approx(round14(x))))
}

fn ten_to(n: i64) -> BigRational {
	let p = BigRational::from_integer(BigInt::from(10).pow(n.unsigned_abs() as u32));
	if n < 0 { p.recip() } else { p }
}

/// `(m, n)` with `r` = m·10^n and m from 0.1 to 100.
fn scaled(r: &BigRational) -> (f64, i64) {
	let bits = r.numer().bits() as f64 - r.denom().bits() as f64;
	let n = (bits * std::f64::consts::LOG10_2) as i64;
	((r * ten_to(-n)).to_f64().unwrap_or(f64::NAN), n)
}

/// [`approx`] of a number of any size.
///
/// # Errors
/// TI's Overflow from 10^1000 on.
fn approx_ratio(r: &BigRational) -> Result<Value, EvalError> {
	let x = r.to_f64().unwrap_or(f64::NAN);
	if r.is_zero() || x.is_normal() {
		return approx(x);
	}
	let (m, tens) = scaled(r);
	let digits = round14(m);
	match tens + i64::from(digit_of(digits)) {
		1000.. => Err(OVERFLOW),
		..-999 => approx(0.0),
		_ => Ok(Value::Number(Num::Far(
			BigRational::from_float(digits).ok_or(CAS)? * ten_to(tens),
		))),
	}
}

/// `x + y` for two numbers of 14 digits: their sum ends where the smaller one ends, so `0.3-0.2-0.1` is 0 and
/// `1.0000001-1` is 1ᴇ−7.
fn sum14(x: f64, y: f64) -> f64 {
	if x == 0.0 || y == 0.0 {
		return x + y;
	}
	// An exact one comes with all its digits.
	let (x, y) = (round14(x), round14(y));
	round_at(x + y, 13 - digit_of(x.abs().min(y.abs())))
}

/// The place of the first digit: 0 for 1 to 9.99, −1 for 0.1.
fn digit_of(x: f64) -> i32 {
	x.abs().max(f64::MIN_POSITIVE).log10().floor() as i32
}

/// `x` rounded to 14 significant digits.
fn round14(x: f64) -> f64 {
	round_at(x, 13 - digit_of(x))
}

/// `x` rounded to `shift` decimals.
fn round_at(x: f64, shift: i32) -> f64 {
	if !x.is_finite() || x.fract() == 0.0 && x.abs() < 1e14 {
		return x;
	}
	// Powers of ten up to 10^22 are exact, so one division gives the nearest number. The rest takes the slow way.
	if shift.abs() <= 22 {
		let unit = 10f64.powi(shift.abs());
		let rounded = if shift >= 0 {
			(x * unit).round() / unit
		} else {
			(x / unit).round() * unit
		};
		// 1ᴇ300 has no digit there, and the product no place.
		return if rounded.is_finite() { rounded } else { x };
	}
	round_decimal(x, Some(i64::from(shift)))
}

/// TI's `round`: to `places` decimals, or to 12 significant digits, half away from zero as the decimal digits say
/// (`round(2.345,2)` is 2.35 there).
fn round_decimal(x: f64, places: Option<i64>) -> f64 {
	if !x.is_finite() {
		return x;
	}
	let d = decimal14(x.abs());
	let places = places.unwrap_or(12 - d.exponent - d.digits.to_string().len() as i64);
	let drop = -places - d.exponent;
	if drop <= 0 {
		return d.to_f64().copysign(x);
	}
	if drop > 15 {
		return 0.0;
	}
	let unit = BigUint::from(10u32).pow(drop as u32);
	Decimal::new((d.digits + &unit / 2u32) / unit, -places)
		.to_f64()
		.copysign(x)
}

struct Evaluator<'a> {
	env: &'a dyn Environment,
	s: &'a DisplaySettings,
	/// Every number is approximate (Approximate mode, `approx()`).
	force_approx: bool,
	/// Irrational exact values may be approximated (a decimal number appears).
	approx: bool,
	/// A power became 0 since it is below the range of an `f64`.
	small: Cell<bool>,
	/// Bindings of function parameters, `seq` variables and `|` constraints, innermost last.
	locals: Vec<(String, Value)>,
	depth: u32,
	/// User-function calls so far ([`MAX_CALLS`]).
	calls: &'a Cell<u32>,
	/// Milliseconds in integrals so far ([`MAX_SAMPLING`]).
	sampling: &'a Cell<u32>,
}

impl Evaluator<'_> {
	fn number(&self, n: &Number) -> Result<Value, EvalError> {
		let r = match n {
			Number::Integer(v) | Number::Based { value: v, .. } => BigRational::from_integer(BigInt::from(v.clone())),
			// 9ᴇ999 is how one types an infinite bound: `normCdf(1,9ᴇ999)`.
			Number::Float(d) => {
				let x = d.to_f64();
				let size = || d.digits.to_string().len() as i64 + d.exponent;
				return if d.is_zero() || x.is_normal() || size() < -999 {
					approx(x)
				} else if size() > 1000 {
					Ok(Value::Number(Num::Approx(x)))
				} else {
					approx_ratio(&(BigRational::from_integer(d.digits.clone().into()) * ten_to(d.exponent)))
				};
			}
		};
		if self.force_approx {
			approx_ratio(&r)
		} else {
			Ok(exact(r))
		}
	}

	/// An approximate result, checked against Real mode.
	fn real(&self, x: f64) -> Result<Value, EvalError> {
		if x.is_nan() {
			return Err(if self.s.complex == ComplexFormat::Real {
				NON_REAL
			} else {
				CAS
			});
		}
		approx(x)
	}

	/// Everything in decimals. `10^400/10^399` and `ln(10^(−400))` are past the range of an `f64` only on their way:
	/// the exact value is not.
	fn decimal(&mut self, n: &MathNode) -> Result<Value, EvalError> {
		self.force_approx = true;
		let v = self.eval(n);
		let lost = match &v {
			Ok(Value::Undef | Value::Bool(_) | Value::List(_) | Value::Matrix(_)) => self.small.get(),
			Ok(Value::Number(x)) => self.small.get() && x.is_zero(),
			v => *v == Err(OVERFLOW),
		};
		if !lost {
			return v;
		}
		self.force_approx = false;
		self.small.set(false);
		let exact = self.eval(n).and_then(to_approx);
		let unknown = match &exact {
			Err(e) => *e != OVERFLOW,
			Ok(x) => *x == Value::Undef && self.small.get(),
		};
		match v {
			// The engine knows ln(ℯ^(−1000)), but not with decimals only.
			Ok(Value::Undef) if unknown && self.s.calculation != CalculationMode::Approximate => Err(CAS),
			v if unknown => v,
			_ => exact,
		}
	}

	/// `part(1)`·10^`tens`, where `part(k)` is the power k of a number above 0. An `f64` ends at 10^±308, and the
	/// fourth root of TI's numbers does not come near.
	fn power(&self, part: &dyn Fn(f64) -> f64, tens: f64) -> Result<Value, EvalError> {
		let x = part(1.0);
		if tens == 0.0 && (x.is_normal() || x.is_nan()) {
			return self.real(x);
		}
		let root = part(0.25);
		let size = 4.0 * root.log10() + tens;
		if size > 1001.0 {
			return Err(OVERFLOW);
		}
		let v = if size < -1001.0 {
			approx(0.0)?
		} else {
			let of = |x: f64| BigRational::from_float(x).ok_or(CAS);
			let whole = tens.floor();
			approx_ratio(&(of(root)?.pow(4) * ten_to(whole as i64) * of(10f64.powf(tens - whole))?))?
		};
		if v.as_num()?.is_zero() {
			self.small.set(true);
		}
		Ok(v)
	}

	/// `b^e` in decimals.
	fn decimal_power(&self, b: &Num, e: f64) -> Result<Value, EvalError> {
		let (m, tens) = match b {
			Num::Exact(r) | Num::Far(r) if b.is_far() => scaled(r),
			b => (b.to_f64(), 0),
		};
		// e has more digits than an `f64` of it.
		let raise = |k: f64| {
			if m == std::f64::consts::E {
				(e * k).exp()
			} else {
				m.abs().powf(e * k)
			}
		};
		let v = self.power(&raise, if tens == 0 { 0.0 } else { tens as f64 * e })?;
		if m < 0.0 && e % 2.0 != 0.0 { neg(v) } else { Ok(v) }
	}

	/// `items` from the last to the first, as TI: random numbers show the order.
	fn eval_all(&mut self, items: &[MathNode]) -> Result<Vec<Value>, EvalError> {
		let mut v: Vec<Value> = items.iter().rev().map(|i| self.eval(i)).collect::<Result<_, _>>()?;
		v.reverse();
		Ok(v)
	}

	fn eval(&mut self, n: &MathNode) -> Result<Value, EvalError> {
		self.depth += 1;
		if self.depth > 200 {
			return Err(CAS);
		}
		let v = self.eval_inner(n);
		self.depth -= 1;
		v
	}

	fn eval_inner(&mut self, n: &MathNode) -> Result<Value, EvalError> {
		match n {
			MathNode::Number(num) => self.number(num),
			MathNode::Str(s) => Ok(Value::Str(s.clone())),
			MathNode::Void => Ok(Value::Void),
			MathNode::Constant(c) => match c {
				Constant::True => Ok(Value::Bool(true)),
				Constant::False => Ok(Value::Bool(false)),
				Constant::Undef => Ok(Value::Undef),
				// All digits of π and e: sin(π) and e^50 start from them.
				Constant::Pi if self.approx => Ok(Value::Number(Num::Approx(PI))),
				Constant::E if self.approx => Ok(Value::Number(Num::Approx(std::f64::consts::E))),
				_ => Err(CAS),
			},
			MathNode::Symbol(name) => {
				let lower = name_key(name);
				if let Some((_, v)) = self.locals.iter().rev().find(|(k, _)| *k == lower) {
					return Ok(v.clone());
				}
				let v = self.env.variable(name).ok_or(CAS)?;
				if self.force_approx { to_approx(v) } else { Ok(v) }
			}
			MathNode::List(items) => Ok(list(self.eval_all(items)?)),
			MathNode::Matrix(rows) => {
				if rows.iter().any(|r| r.len() != rows[0].len()) {
					return Err(DIMENSION);
				}
				let mut out = Vec::with_capacity(rows.len());
				for row in rows.iter().rev() {
					out.push(self.eval_all(row)?);
				}
				out.reverse();
				Ok(Value::Matrix(out))
			}
			MathNode::Prefix { op, arg } => {
				let v = self.eval(arg)?;
				match op {
					PrefixOp::Neg => map1(v, &|x| neg(x)),
					PrefixOp::Not => map1(v, &|x| match x {
						Value::Bool(b) => Ok(Value::Bool(!b)),
						Value::Number(n) => Ok(Value::Number(Num::Exact(BigRational::from_integer(BigInt::from(
							!to_i64_bits(&n)?,
						))))),
						_ => Err(DATA_TYPE),
					}),
					_ => Err(CAS),
				}
			}
			MathNode::Postfix { op, arg } => {
				let v = self.eval(arg)?;
				self.postfix(*op, v)
			}
			MathNode::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs),
			MathNode::Index { base, indices } => {
				let b = self.eval(base)?;
				let idx: Vec<Value> = indices.iter().map(|i| self.eval(i)).collect::<Result<_, _>>()?;
				index(b, &idx)
			}
			MathNode::Call { name, args } => self.call(name, args),
			_ => Err(CAS),
		}
	}

	fn postfix(&self, op: PostfixOp, v: Value) -> Result<Value, EvalError> {
		match op {
			PostfixOp::Percent => map1(v, &|x| div(x, Value::int(100))),
			PostfixOp::Factorial => map1(v, &|x| {
				let product = |k: u32| BigRational::from_integer((1..=k).map(BigInt::from).product());
				match x.as_num()? {
					Num::Exact(r) if r.is_integer() => {
						let k = r.numer().to_u32().filter(|k| *k <= 2000).ok_or(CAS)?;
						Ok(exact(product(k)))
					}
					Num::Approx(x) if x.fract() == 0.0 && (0.0..=450.0).contains(x) => {
						approx_ratio(&product(*x as u32))
					}
					_ => Err(CAS),
				}
			}),
			PostfixOp::Transpose => match v {
				Value::Matrix(rows) => {
					let cols = rows.first().map_or(0, Vec::len);
					Ok(Value::Matrix(
						(0..cols).map(|j| rows.iter().map(|r| r[j].clone()).collect()).collect(),
					))
				}
				_ => Err(DATA_TYPE),
			},
			PostfixOp::Degree | PostfixOp::Radian | PostfixOp::Gradian => {
				let per_turn = |m: AngleMode| match m {
					AngleMode::Radian => None,
					AngleMode::Degree => Some(360),
					AngleMode::Gradian => Some(400),
				};
				let from = per_turn(match op {
					PostfixOp::Degree => AngleMode::Degree,
					PostfixOp::Radian => AngleMode::Radian,
					_ => AngleMode::Gradian,
				});
				let to = per_turn(self.s.angle);
				map1(v, &|x| match (from, to) {
					(a, b) if a == b => Ok(x),
					(Some(a), Some(b)) => mul(x, exact(BigRational::new(BigInt::from(b), BigInt::from(a)))),
					// Conversions through π are exact only symbolically.
					(a, b) => {
						let x = x.as_num()?.to_f64();
						if !self.approx {
							return Err(CAS);
						}
						let turn = |t: Option<i32>| t.map_or(2.0 * PI, f64::from);
						approx(x / turn(a) * turn(b))
					}
				})
			}
			PostfixOp::Prime => Err(CAS),
		}
	}

	fn binary(&mut self, op: BinaryOp, lhs: &MathNode, rhs: &MathNode) -> Result<Value, EvalError> {
		use BinaryOp::*;
		if op == With {
			return self.with(lhs, rhs);
		}
		if matches!(op, Store | Assign | Convert) {
			return Err(CAS);
		}
		// 1+1+… is a left spine as tall as it is long (parser MAX_HEIGHT): fold it in a loop, not on the stack.
		let mut spine = vec![(op, rhs)];
		let mut bottom = lhs;
		// A fraction of long whole numbers rounds once: the sum of 1/k for k to 1000.
		let whole = |n: &MathNode| match n {
			MathNode::Number(Number::Integer(v)) => Some(BigInt::from(v.clone())),
			MathNode::Prefix { op: PrefixOp::Neg, arg } => match arg.as_ref() {
				MathNode::Number(Number::Integer(v)) => Some(-BigInt::from(v.clone())),
				_ => None,
			},
			_ => None,
		};
		if self.force_approx
			&& op == Div
			&& let (Some(p), Some(q)) = (whole(lhs), whole(rhs))
			&& !q.is_zero()
		{
			return approx_ratio(&BigRational::new(p, q));
		}
		while let MathNode::Binary { op, lhs, rhs } = bottom
			&& !matches!(op, With | Store | Assign | Convert)
		{
			spine.push((*op, rhs));
			bottom = lhs;
		}
		if spine.len() >= crate::parser::MAX_HEIGHT {
			return Err(CAS);
		}
		let mut acc = self.eval(bottom)?;
		// 1≤x<3 is 1≤x and x<3.
		let mut middle: Option<Value> = None;
		for (op, rhs) in spine.into_iter().rev() {
			let b = match op {
				Pow | DotPow => self.exponent(rhs)?,
				_ => self.eval(rhs)?,
			};
			let next = is_order(op).then(|| b.clone());
			acc = match middle.take() {
				Some(m) if is_order(op) => {
					let second = self.apply_binary(op, m, b)?;
					self.apply_binary(BinaryOp::And, acc, second)?
				}
				_ => self.apply_binary(op, acc, b)?,
			};
			middle = next;
		}
		Ok(acc)
	}

	/// An exponent with all the digits of an `f64`: with the 14 of a result, 64.^(1/3) is 3.9999999999999.
	fn exponent(&mut self, n: &MathNode) -> Result<Value, EvalError> {
		let force = std::mem::take(&mut self.force_approx);
		let v = self.all_digits(n, force);
		self.force_approx = force;
		if !force {
			return v;
		}
		map1(v?, &|x| match x {
			Value::Number(Num::Exact(r)) => match r.to_f64() {
				Some(x) if x.is_normal() => Ok(Value::Number(Num::Approx(x))),
				_ => approx_ratio(&r),
			},
			other => Ok(other),
		})
	}

	/// [`Self::exponent`] with exact numbers where it has them; `force` is for the rest.
	fn all_digits(&mut self, n: &MathNode, force: bool) -> Result<Value, EvalError> {
		use BinaryOp::*;
		self.depth += 1;
		let v = match n {
			MathNode::Number(_) | MathNode::Symbol(_) => self.eval(n),
			// Past this depth the loop of `binary` takes the rest.
			MathNode::Prefix { op: PrefixOp::Neg, arg } if self.depth < 150 => {
				self.all_digits(arg, force).and_then(|v| map1(v, &neg))
			}
			MathNode::List(items) => (items.iter().rev())
				.map(|i| self.all_digits(i, force))
				.collect::<Result<Vec<_>, _>>()
				.map(|v| list(v.into_iter().rev().collect())),
			MathNode::Binary {
				op: op @ (Add | Sub | Mul | Div),
				lhs,
				rhs,
			} if self.depth < 150 => self.all_digits(lhs, force).and_then(|a| {
				let b = self.all_digits(rhs, force)?;
				match (&a, &b) {
					(Value::Matrix(_), _) | (_, Value::Matrix(_)) => self.apply_binary(*op, a, b),
					_ => map2(a, b, &|a, b| unrounded(*op, a, b)),
				}
			}),
			_ => {
				self.force_approx = force;
				let v = self.eval(n);
				self.force_approx = false;
				v
			}
		};
		self.depth -= 1;
		v
	}

	fn apply_binary(&self, op: BinaryOp, a: Value, b: Value) -> Result<Value, EvalError> {
		use BinaryOp::*;
		match op {
			Add => add_values(a, b),
			Sub => add_values(a, map1(b, &neg)?),
			Mul => mul_values(a, b),
			Div => map2(a, b, &div),
			Pow => self.pow_values(a, b),
			DotAdd => map2(a, b, &add),
			DotSub => map2(a, b, &|x, y| add(x, neg(y)?)),
			DotMul => map2(a, b, &mul),
			DotDiv => map2(a, b, &div),
			DotPow => map2(a, b, &|x, y| self.pow(x, y)),
			Concat => concat(a, b),
			Eq | Ne | Lt | Le | Gt | Ge => relation(op, a, b),
			And | Or | Xor | Nor | Nand | Implies | Iff => map2(a, b, &|x, y| logic(op, x, y)),
			Angle | With | Store | Assign | Convert => Err(CAS),
		}
	}

	/// `expr|x=value and y=value`: evaluate with the names bound.
	fn with(&mut self, lhs: &MathNode, rhs: &MathNode) -> Result<Value, EvalError> {
		let mut bindings = Vec::new();
		let mut pending = vec![rhs];
		while let Some(c) = pending.pop() {
			match c {
				MathNode::Binary {
					op: BinaryOp::And,
					lhs,
					rhs,
				} => {
					pending.push(rhs);
					pending.push(lhs);
				}
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} => match lhs.as_ref() {
					MathNode::Symbol(name) => bindings.push((name_key(name), self.eval(rhs)?)),
					_ => return Err(CAS),
				},
				_ => return Err(CAS),
			}
		}
		let mark = self.locals.len();
		self.locals.extend(bindings);
		let v = self.eval(lhs);
		self.locals.truncate(mark);
		v
	}

	fn pow_values(&self, a: Value, b: Value) -> Result<Value, EvalError> {
		match (&a, &b) {
			(Value::Matrix(m), Value::Number(n)) => {
				let k = n
					.integer()
					.and_then(|k| k.to_u32())
					.filter(|k| (1..=64).contains(k))
					.ok_or(CAS)?;
				if m.len() != m.first().map_or(0, Vec::len) {
					return Err(DIMENSION_MISMATCH);
				}
				let mut acc = a.clone();
				for _ in 1..k {
					acc = mat_mul(&acc, &a)?;
				}
				Ok(acc)
			}
			_ => map2(a, b, &|x, y| self.pow(x, y)),
		}
	}

	fn pow(&self, x: Value, y: Value) -> Result<Value, EvalError> {
		let (bx, by) = (x.as_num()?.clone(), y.as_num()?.clone());
		match (&bx, &by) {
			(Num::Exact(base), Num::Exact(e)) => {
				if base.is_zero() && !e.is_positive() {
					return if e.is_zero() { Err(CAS) } else { Ok(Value::Undef) };
				}
				if e.is_integer() {
					let k = e.numer().to_i32().filter(|k| k.unsigned_abs() <= 4096).ok_or(CAS)?;
					let bits = (base.numer().bits() + base.denom().bits()) as i64;
					if bits * i64::from(k.unsigned_abs()) > 200_000 {
						return Err(CAS);
					}
					return Ok(exact(pow_rational(base, k)));
				}
				// (−8)^(1/3) is −2 in Real mode only, else 1+√(3)*𝑖.
				if base.is_negative() && self.s.complex != ComplexFormat::Real {
					return Err(CAS);
				}
				// Rational exponent: exact only for perfect powers.
				let q = e.denom().to_u32().filter(|q| *q <= 64).ok_or(CAS)?;
				let root = |v: &BigInt| -> Option<BigInt> {
					if v.is_negative() {
						if q % 2 == 0 {
							return None;
						}
						let r = (-v).nth_root(q);
						(r.pow(q) == -v).then_some(-r)
					} else {
						let r = v.nth_root(q);
						(r.pow(q) == *v).then_some(r)
					}
				};
				let (Some(n), Some(d)) = (root(base.numer()), root(base.denom())) else {
					if base.is_negative() && q % 2 == 0 && self.s.complex == ComplexFormat::Real {
						return Err(NON_REAL);
					}
					if self.approx && !base.is_negative() {
						return self.decimal_power(&bx, by.to_f64());
					}
					return Err(CAS);
				};
				let p = e.numer().to_i32().filter(|p| p.unsigned_abs() <= 4096).ok_or(CAS)?;
				Ok(exact(pow_rational(&BigRational::new(n, d), p)))
			}
			_ => {
				let e = by.to_f64();
				if bx.is_negative() && e.fract() != 0.0 {
					// TI's real mode takes odd roots of negatives; the CAS knows the rest.
					let odd = odd_root(&by).filter(|_| self.s.complex == ComplexFormat::Real);
					let odd = odd.ok_or(CAS)?;
					let v = self.pow(neg(x)?, y)?;
					return if odd { neg(v) } else { Ok(v) };
				}
				if !bx.is_zero() {
					self.decimal_power(&bx, e)
				} else if e <= 0.0 {
					Ok(Value::Undef)
				} else {
					self.real(0.0)
				}
			}
		}
	}

	fn call(&mut self, name: &str, args: &[MathNode]) -> Result<Value, EvalError> {
		let lower = name.to_lowercase();
		match lower.as_str() {
			"when" => {
				let c = self.eval(args.first().ok_or(ARGUMENT)?)?;
				return match truth(&c) {
					Some(true) => self.eval(args.get(1).ok_or(ARGUMENT)?),
					Some(false) => args.get(2).map_or(Ok(Value::Undef), |a| self.eval(a)),
					None => match args.get(3) {
						Some(a) => self.eval(a),
						None if matches!(c, Value::Number(_) | Value::Str(_)) => Err(ARGUMENT),
						None => Err(CAS),
					},
				};
			}
			"piecewise" => {
				for pair in args.chunks(2) {
					match pair {
						[e, c] => match self.eval(c)? {
							Value::Bool(true) => return self.eval(e),
							Value::Bool(false) => {}
							_ => return Err(CAS),
						},
						[e] => return self.eval(e),
						_ => {}
					}
				}
				return Ok(Value::Undef);
			}
			"seq" => return self.seq(args),
			"nint" if args.len() == 4 => return self.integral(args),
			"approx" => {
				let mut inner = Evaluator {
					env: self.env,
					s: self.s,
					force_approx: true,
					approx: true,
					small: Cell::new(false),
					locals: self.locals.clone(),
					depth: self.depth,
					calls: self.calls,
					sampling: self.sampling,
				};
				return inner.decimal(args.first().ok_or(ARGUMENT)?);
			}
			_ => {}
		}
		if args.contains(&MathNode::Missing) || name == DERIVATIVE {
			return Err(CAS);
		}
		let vals = self.eval_all(args)?;
		if let Some(v) = self.builtin(&lower, name, &vals)? {
			return Ok(v);
		}
		let f = self.env.function(name).ok_or(CAS)?;
		if f.params.len() != vals.len() {
			return Err(ARGUMENT);
		}
		count_call(self.calls, MAX_CALLS)?;
		let mark = self.locals.len();
		self.locals.extend(f.params.iter().map(|p| name_key(p)).zip(vals));
		let v = self.eval(&f.body);
		self.locals.truncate(mark);
		v
	}

	/// `nInt(f,x,a,b)` of numbers. One that does not settle has the warning "Questionable accuracy"; one over a pole
	/// is undefined, where TI shows a chance number with that warning.
	fn integral(&self, args: &[MathNode]) -> Result<Value, EvalError> {
		// Nothing breaks off a loop over integrals: here the CAS takes over, whose samples can miss a narrow peak.
		if self.sampling.get() >= MAX_SAMPLING {
			self.env.warn(QUESTIONABLE);
			return Err(CAS);
		}
		let params = self
			.locals
			.iter()
			.map(|(name, v)| {
				let v = v.as_num().map_err(|_| CAS)?.to_f64();
				Ok((name.clone(), std::sync::Arc::new(move |_: &[f64]| v) as Shared))
			})
			.collect::<Result<_, EvalError>>()?;
		let (calls, levels) = (Cell::new(0), Cell::new(0));
		let doubt = std::sync::Arc::new(AtomicBool::new(false));
		let c = Compiler {
			var: String::new(),
			env: self.env,
			angle: self.s.angle,
			params,
			depth: 0,
			calls: &calls,
			levels: &levels,
			// Below the six digits that TI aims at.
			limit: 1e-7,
			pieces: 2_000,
			doubt: Some(doubt.clone()),
		};
		let start = crate::clock::Instant::now();
		let v = c.integral(args)?(&[0.0]);
		let spent = u32::try_from(start.elapsed().as_millis()).unwrap_or(MAX_SAMPLING);
		self.sampling.set(self.sampling.get().saturating_add(spent));
		if v.is_nan() || doubt.load(Ordering::Relaxed) && !self.env.warn(QUESTIONABLE) {
			return Ok(Value::Undef);
		}
		approx(v)
	}

	fn seq(&mut self, args: &[MathNode]) -> Result<Value, EvalError> {
		let [body, var, from, to, rest @ ..] = args else {
			return Err(ARGUMENT);
		};
		let MathNode::Symbol(var) = var else {
			return Err(ARGUMENT);
		};
		let step = match rest.first() {
			Some(s) => self.eval(s)?,
			None => Value::int(1),
		};
		let (mut i, to, step) = (self.eval(from)?, self.eval(to)?, step);
		let positive = step.as_num()?.to_f64() > 0.0;
		if step.as_num()?.is_zero() {
			return Err(DOMAIN);
		}
		let mut out = Vec::new();
		loop {
			let past = compare(
				if positive { BinaryOp::Gt } else { BinaryOp::Lt },
				i.clone(),
				to.clone(),
			)?;
			if past == Value::Bool(true) {
				break;
			}
			if out.len() >= MAX_LIST {
				return Err(EXHAUSTED);
			}
			self.locals.push((name_key(var), i.clone()));
			let v = self.eval(body);
			self.locals.pop();
			out.push(v?);
			i = add(i, step.clone())?;
		}
		Ok(list(out))
	}

	/// Built-in functions of concrete values; `Ok(None)` when `lower` is not one of them.
	fn builtin(&self, lower: &str, name: &str, v: &[Value]) -> Result<Option<Value>, EvalError> {
		let one = || v.first().cloned().ok_or(ARGUMENT);
		let real1 = |f: fn(f64) -> f64| -> Result<Value, EvalError> {
			map1(one()?, &|x| {
				let n = x.as_num()?;
				match n {
					Num::Exact(r) if r.is_zero() && f(0.0) == 0.0 => Ok(x.clone()),
					Num::Exact(_) if !self.approx => Err(CAS),
					_ => self.real(f(n.to_f64())),
				}
			})
		};
		let from_rad = |x: f64| match self.s.angle {
			AngleMode::Radian => x,
			AngleMode::Degree => x.to_degrees(),
			AngleMode::Gradian => x * 200.0 / PI,
		};
		let trig = |f: Trig| {
			map1(one()?, &|x| {
				// TI keeps sin("a") as it is.
				if matches!(x, Value::Str(_)) {
					return Err(CAS);
				}
				let n = x.as_num()?;
				match n {
					Num::Exact(r) if r.is_zero() && f.at(0.0, self.s.angle) == 0.0 => Ok(x.clone()),
					Num::Exact(_) if !self.approx => Err(CAS),
					// NaN is a pole here: `approx` makes it undef.
					// 14 digits of such a number do not tell the place in the turn. TI leaves sin(1ᴇ13) as it is.
					_ if n.to_f64().abs() >= 1e13 => Ok(Value::Undef),
					_ => approx(f.at(n.to_f64(), self.s.angle)),
				}
			})
		};
		let inverse_trig = |f: fn(f64) -> f64| {
			map1(one()?, &|x| {
				let n = x.as_num()?;
				match n {
					Num::Exact(r) if r.is_zero() && f(0.0) == 0.0 => Ok(x.clone()),
					Num::Exact(_) if !self.approx => Err(CAS),
					_ => self.real(from_rad(f(n.to_f64()))),
				}
			})
		};
		let v = match lower {
			"abs" => map1(one()?, &|x| match x.as_num()? {
				Num::Exact(r) => Ok(exact(r.abs())),
				Num::Approx(f) => approx(f.abs()),
				Num::Far(r) => Ok(Value::Number(Num::Far(r.abs()))),
			}),
			"floor" | "ceiling" | "int" | "ipart" | "fpart" | "round" => self.rounding(lower, v),
			"rand" | "randint" | "randnorm" | "randbin" | "randmat" | "randsamp" => {
				let r = self.env.random().ok_or(CAS)?;
				if lower == "randbin" {
					// Nothing breaks off these draws.
					let draws: f64 = v.iter().flat_map(Value::as_num).map(|x| x.to_f64().max(1.0)).product();
					let spent = f64::from(self.calls.get()) + draws / 1_000.0;
					if spent > f64::from(MAX_CALLS) {
						return Err(EXHAUSTED);
					}
					self.calls.set(spent as u32);
				}
				random(r, lower, v, self.s.calculation == CalculationMode::Exact)
			}
			"sign" => map1(one()?, &|x| match x.as_num()? {
				n if n.is_zero() => Err(CAS),
				Num::Exact(r) => Ok(Value::int(if r.is_negative() { -1 } else { 1 })),
				Num::Approx(f) => approx(f.signum()),
				n => approx(if n.is_negative() { -1.0 } else { 1.0 }),
			}),
			SQRT => map1(one()?, &|x| self.pow(x, exact(BigRational::new(1.into(), 2.into())))),
			"root" => {
				let (x, n) = match v {
					[x] => (x, Value::int(2)),
					[x, n] => (x, n.clone()),
					_ => return Err(ARGUMENT),
				};
				map2(x.clone(), n, &|x, n| {
					self.pow(x, unrounded(BinaryOp::Div, Value::int(1), n)?)
				})
			}
			"exp" => map1(one()?, &|x| match x.as_num()? {
				n if n.is_zero() => Ok(Value::int(1)),
				Num::Exact(_) if !self.approx => Err(CAS),
				n => self.power(&|k| (n.to_f64() * k).exp(), 0.0),
			}),
			"ln" => map1(one()?, &|x| self.log(x, None)),
			"log" => match v {
				[x] => map1(x.clone(), &|x| self.log(x, Some(10.0))),
				[x, b] => map2(x.clone(), b.clone(), &|x, b| {
					let base = b.as_num()?.to_f64();
					if base == 0.0 || base == 1.0 {
						return Ok(Value::Undef);
					}
					if base < 0.0 {
						return Err(CAS);
					}
					self.log(x, Some(base))
				}),
				_ => Err(ARGUMENT),
			},
			"sin" => trig(Trig::Sin),
			"cos" => trig(Trig::Cos),
			"tan" => trig(Trig::Tan),
			"sec" => trig(Trig::Sec),
			"csc" => trig(Trig::Csc),
			"cot" => trig(Trig::Cot),
			"sin\u{F005}" => inverse_trig(f64::asin),
			"cos\u{F005}" => inverse_trig(f64::acos),
			"tan\u{F005}" => inverse_trig(f64::atan),
			"sinh" => real1(f64::sinh),
			"cosh" => real1(f64::cosh),
			"tanh" => real1(f64::tanh),
			"sinh\u{F005}" => real1(f64::asinh),
			"cosh\u{F005}" => real1(f64::acosh),
			"tanh\u{F005}" => real1(f64::atanh),
			"mod" | "remain" | "intdiv" => {
				let [a, b] = v else { return Err(ARGUMENT) };
				map2(a.clone(), b.clone(), &|a, b| int_op(lower, &a, &b))
			}
			"gcd" | "lcm" => {
				let [a, b] = v else { return Err(ARGUMENT) };
				map2(a.clone(), b.clone(), &|a, b| {
					// Of fractions too: gcd(1/2,1/3) is 1/6.
					let of = |x: &BigRational, y: &BigRational| {
						let scale = BigRational::from_integer(x.denom() * y.denom());
						let (p, q) = ((x * &scale).to_integer(), (y * &scale).to_integer());
						let r = if lower == "gcd" { p.gcd(&q) } else { p.lcm(&q) };
						BigRational::from_integer(r) / scale
					};
					if let (Num::Exact(x), Num::Exact(y)) = (a.as_num()?, b.as_num()?) {
						return Ok(exact(of(x, y)));
					}
					match (int_of(&a), int_of(&b)) {
						(Ok(x), Ok(y)) => Ok(exact(BigRational::from_integer(if lower == "gcd" {
							x.gcd(&y)
						} else {
							x.lcm(&y)
						}))),
						_ => match (short_decimal(a.as_num()?), short_decimal(b.as_num()?)) {
							(Some(x), Some(y)) => self.real(Num::Exact(of(&x, &y)).to_f64()),
							// As TI: a long decimal, such as that of 1/3 or √(2), has the gcd 1 with every number.
							_ if lower == "gcd" => self.real(1.0),
							_ => self.real((a.as_num()?.to_f64() * b.as_num()?.to_f64()).abs()),
						},
					}
				})
			}
			"ncr" | "npr" => {
				let [a, b] = v else { return Err(ARGUMENT) };
				map2(a.clone(), b.clone(), &|a, b| combinatorics(lower, &a, &b))
			}
			"min" | "max" => self.extremum(lower == "max", v),
			"sum" | "product" | "mean" | "median" | "cumulativesum" => statistic(lower, one()?),
			"dim" => match one()? {
				Value::List(l) => Ok(Value::int(l.len() as i64)),
				Value::Str(s) => Ok(Value::int(s.chars().count() as i64)),
				Value::Matrix(m) => Ok(Value::List(vec![
					Value::int(m.len() as i64),
					Value::int(m.first().map_or(0, Vec::len) as i64),
				])),
				_ => Err(DATA_TYPE),
			},
			"rowdim" | "coldim" => match one()? {
				Value::Matrix(m) => Ok(Value::int(if lower == "rowdim" {
					m.len()
				} else {
					m.first().map_or(0, Vec::len)
				} as i64)),
				_ => Err(DATA_TYPE),
			},
			"augment" => match v {
				[Value::List(a), Value::List(b)] => Ok(Value::List(a.iter().chain(b).cloned().collect())),
				_ => Err(CAS),
			},
			"left" | "right" | "mid" => substring(lower, v),
			"char" => map1(one()?, &|x| {
				let code = int_of(&x).ok().and_then(|n| n.to_u16()).ok_or(DOMAIN)?;
				let c = char::from_u32(code.into()).ok_or(DOMAIN)?;
				Ok(Value::Str(if code == 0 { String::new() } else { c.to_string() }))
			}),
			"ord" => map1(one()?, &|x| match x {
				Value::Str(s) => Ok(Value::int(s.chars().next().map_or(0, |c| i64::from(u32::from(c))))),
				_ => Err(EvalError::Ti {
					code: 130,
					message: "Argument must be a string",
				}),
			}),
			"instring" => match v {
				[Value::Str(hay), Value::Str(needle), rest @ ..] => {
					// TI finds nothing from place 0, and leaves a start that is no place as it is.
					let start = match rest.first() {
						Some(s) => match int_of(s).ok().and_then(|n| n.to_usize()).ok_or(CAS)? {
							0 => return Ok(Some(Value::int(0))),
							n => n - 1,
						},
						None => 0,
					};
					let tail: String = hay.chars().skip(start).collect();
					Ok(Value::int(
						tail.find(needle.as_str())
							.map_or(0, |b| start + tail[..b].chars().count() + 1) as i64,
					))
				}
				_ => Err(CAS),
			},
			"newlist" => {
				let n = int_of(&one()?)?.to_usize().filter(|n| *n < 100_000).ok_or(DOMAIN)?;
				if n > MAX_LIST {
					return Err(EXHAUSTED);
				}
				Ok(Value::List(vec![Value::int(0); n]))
			}
			"newmat" | "identity" if v.iter().any(|n| !matches!(n, Value::Number(_))) => Err(DATA_TYPE),
			"newmat" | "identity" => {
				let (r, c) = match v {
					[r, c] => (int_of(r)?, int_of(c)?),
					[n] => (int_of(n)?, int_of(n)?),
					_ => return Err(ARGUMENT),
				};
				let size = |x: BigInt| x.to_usize().filter(|n| (1..100_000).contains(n)).ok_or(DOMAIN);
				let (r, c) = (size(r)?, size(c)?);
				if r * c >= 100_000 {
					return Err(EXHAUSTED);
				}
				Ok(Value::Matrix(
					(0..r)
						.map(|i| {
							(0..c)
								.map(|j| Value::int(i64::from(lower == "identity" && i == j)))
								.collect()
						})
						.collect(),
				))
			}
			"isprime" => map1(one()?, &|x| {
				let n = match int_of(&x) {
					Err(_) if matches!(x, Value::Number(_)) => return Ok(Value::Bool(false)),
					Err(e) if e == CAS => return Err(CAS),
					n => n.map_err(|_| DOMAIN)?,
				};
				Ok(Value::Bool(if n.is_positive() {
					is_prime(&n).ok_or(CAS)?
				} else {
					false
				}))
			}),
			_ => {
				let _ = name;
				return Ok(None);
			}
		};
		v.map(Some)
	}

	fn log(&self, x: Value, base: Option<f64>) -> Result<Value, EvalError> {
		let n = x.as_num()?;
		if n.is_zero() {
			return Ok(Value::Undef);
		}
		if let Num::Exact(r) = n {
			if r.is_one() {
				return Ok(Value::int(0));
			}
			if !self.approx {
				return Err(CAS);
			}
		}
		let v = n.to_f64();
		let small = matches!(n, Num::Exact(r) | Num::Far(r) if r.is_positive());
		if v <= 0.0 && !small {
			return Err(if self.s.complex == ComplexFormat::Real {
				NON_REAL
			} else {
				CAS
			});
		}
		if let Num::Exact(r) | Num::Far(r) = n
			&& !v.is_normal()
		{
			let ln = ln_of(r.numer().magnitude()) - ln_of(r.denom().magnitude());
			return self.real(ln / base.map_or(1.0, f64::ln));
		}
		self.real(match base {
			None => v.ln(),
			Some(10.0) => v.log10(),
			Some(b) => v.ln() / b.ln(),
		})
	}

	fn rounding(&self, lower: &str, v: &[Value]) -> Result<Value, EvalError> {
		let digits = match v.get(1) {
			Some(d) => Some(int_of(d)?.to_i32().filter(|d| (0..=12).contains(d)).ok_or(DOMAIN)?),
			None => None,
		};
		map1(v.first().cloned().ok_or(ARGUMENT)?, &|x| match x.as_num()? {
			n @ Num::Exact(r) => Ok(exact(match lower {
				"floor" | "int" => r.floor(),
				"ceiling" => r.ceil(),
				"ipart" => r.trunc(),
				"fpart" => r.fract(),
				_ if r.is_integer() => r.clone(),
				_ if self.s.calculation == CalculationMode::Exact && digits.is_some() => {
					let scale = BigRational::from_integer(BigInt::from(10).pow(digits.unwrap_or(0) as u32));
					(r * &scale).round() / scale
				}
				// TI: round(2/3,2) is 0.67, a decimal.
				_ => return approx(round_decimal(n.to_f64(), digits.map(i64::from))),
			})),
			Num::Far(r) => approx_ratio(&match lower {
				"floor" | "int" => r.floor(),
				"ceiling" => r.ceil(),
				"fpart" => r.fract(),
				// A large one has no digits after the point.
				_ => r.trunc(),
			}),
			Num::Approx(f) => approx(match lower {
				"floor" | "int" => f.floor(),
				"ceiling" => f.ceil(),
				"ipart" => f.trunc(),
				"fpart" => sum14(*f, -f.trunc()),
				_ => round_decimal(*f, digits.map(i64::from)),
			}),
		})
	}

	fn extremum(&self, max: bool, v: &[Value]) -> Result<Value, EvalError> {
		let pick = |a: Value, b: Value| -> Result<Value, EvalError> {
			let greater = compare(BinaryOp::Gt, b.clone(), a.clone())? == Value::Bool(true);
			Ok(if greater == max { b } else { a })
		};
		match v {
			[Value::List(items)] => items
				.iter()
				.filter(|i| **i != Value::Void)
				.cloned()
				.try_fold(None, |acc: Option<Value>, x| {
					Ok(Some(match acc {
						None => x,
						Some(a) => pick(a, x)?,
					}))
				})?
				.map_or(
					Ok(Value::Number(Num::Approx(if max {
						f64::NEG_INFINITY
					} else {
						f64::INFINITY
					}))),
					Ok,
				),
			[a, b] => map2(a.clone(), b.clone(), &pick),
			_ => Err(ARGUMENT),
		}
	}
}

/// ln of an integer of any length.
fn ln_of(n: &BigUint) -> f64 {
	let rest = n.bits().saturating_sub(64);
	(n >> rest).to_f64().unwrap_or(f64::NAN).ln() + rest as f64 * std::f64::consts::LN_2
}

fn to_approx(v: Value) -> Result<Value, EvalError> {
	map1(v, &|x| match x {
		Value::Number(Num::Exact(r)) => approx_ratio(&r),
		other => Ok(other),
	})
}

fn pow_rational(base: &BigRational, k: i32) -> BigRational {
	let p = base.pow(k.unsigned_abs() as i32);
	if k < 0 { p.recip() } else { p }
}

/// Apply `f` element-wise through lists and matrices; void stays void.
fn map1(v: Value, f: &dyn Fn(Value) -> Result<Value, EvalError>) -> Result<Value, EvalError> {
	match v {
		Value::List(items) => Ok(Value::List(
			items.into_iter().map(|i| map1(i, f)).collect::<Result<_, _>>()?,
		)),
		Value::Matrix(rows) => Ok(Value::Matrix(
			rows.into_iter()
				.map(|r| r.into_iter().map(|c| map1(c, f)).collect::<Result<_, _>>())
				.collect::<Result<_, _>>()?,
		)),
		Value::Void => Ok(Value::Void),
		Value::Undef => Ok(Value::Undef),
		other => f(other),
	}
}

/// Apply `f` element-wise, broadcasting scalars over lists and matrices.
fn map2(a: Value, b: Value, f: &dyn Fn(Value, Value) -> Result<Value, EvalError>) -> Result<Value, EvalError> {
	match (a, b) {
		(Value::List(x), Value::List(y)) => {
			if x.len() != y.len() {
				return Err(DIMENSION_MISMATCH);
			}
			Ok(Value::List(
				x.into_iter()
					.zip(y)
					.map(|(p, q)| map2(p, q, f))
					.collect::<Result<_, _>>()?,
			))
		}
		(Value::Matrix(x), Value::Matrix(y)) => {
			if x.len() != y.len() || x.first().map(Vec::len) != y.first().map(Vec::len) {
				return Err(DIMENSION_MISMATCH);
			}
			Ok(Value::Matrix(
				x.into_iter()
					.zip(y)
					.map(|(r, s)| {
						r.into_iter()
							.zip(s)
							.map(|(p, q)| map2(p, q, f))
							.collect::<Result<_, _>>()
					})
					.collect::<Result<_, _>>()?,
			))
		}
		(Value::List(_), Value::Matrix(_)) | (Value::Matrix(_), Value::List(_)) => Err(DATA_TYPE),
		(Value::List(x), s) => Ok(Value::List(
			x.into_iter().map(|p| map2(p, s.clone(), f)).collect::<Result<_, _>>()?,
		)),
		(s, Value::List(y)) => Ok(Value::List(
			y.into_iter().map(|q| map2(s.clone(), q, f)).collect::<Result<_, _>>()?,
		)),
		(Value::Matrix(x), s) => map1(Value::Matrix(x), &|p| map2(p, s.clone(), f)),
		(s, Value::Matrix(y)) => map1(Value::Matrix(y), &|q| map2(s.clone(), q, f)),
		(Value::Void, _) | (_, Value::Void) => Ok(Value::Void),
		(Value::Undef, _) | (_, Value::Undef) => Ok(Value::Undef),
		(x, y) => f(x, y),
	}
}

fn num_op(
	a: &Value,
	b: &Value,
	exact_op: fn(&BigRational, &BigRational) -> BigRational,
	float_op: fn(f64, f64) -> f64,
	// A product is only 0 with a factor of 0. A sum can be: 0.3-0.2-0.1 has no digits left.
	product: bool,
) -> Result<Value, EvalError> {
	match (a.as_num()?, b.as_num()?) {
		(Num::Exact(x), Num::Exact(y)) => Ok(exact(exact_op(x, y))),
		(x, y) => {
			let v = float_op(x.to_f64(), y.to_f64());
			let far = x.is_far() || y.is_far() || v.is_infinite() || product && !v.is_normal();
			match far.then(|| x.rational().zip(y.rational())).flatten() {
				Some((x, y)) => approx_ratio(&exact_op(&x, &y)),
				None => approx(v),
			}
		}
	}
}

/// `x + y`. Whole numbers need no common divisor, which is most of the work in a long sum.
pub fn plus(x: &BigRational, y: &BigRational) -> BigRational {
	if x.is_integer() && y.is_integer() {
		return BigRational::from_integer(x.numer() + y.numer());
	}
	x + y
}

/// `x * y`, as [`plus`].
pub fn times(x: &BigRational, y: &BigRational) -> BigRational {
	if x.is_integer() && y.is_integer() {
		return BigRational::from_integer(x.numer() * y.numer());
	}
	x * y
}

fn add(a: Value, b: Value) -> Result<Value, EvalError> {
	num_op(&a, &b, plus, sum14, false)
}

fn mul(a: Value, b: Value) -> Result<Value, EvalError> {
	num_op(&a, &b, times, |x, y| x * y, true)
}

fn neg(a: Value) -> Result<Value, EvalError> {
	match a.as_num()? {
		Num::Exact(x) => Ok(exact(-x)),
		// Also of a typed −9ᴇ999, the lower bound of `normCdf`.
		Num::Approx(x) => Ok(Value::Number(Num::Approx(-x))),
		Num::Far(r) => Ok(Value::Number(Num::Far(-r))),
	}
}

fn div(a: Value, b: Value) -> Result<Value, EvalError> {
	if b.as_num()?.is_zero() {
		a.as_num()?;
		return Ok(Value::Undef);
	}
	num_op(&a, &b, |x, y| x / y, |x, y| x / y, true)
}

/// `a op b` with all the digits of an `f64`; a whole number and an exact one stay as they are.
fn unrounded(op: BinaryOp, a: Value, b: Value) -> Result<Value, EvalError> {
	let (x, y) = (a.as_num()?.to_f64(), b.as_num()?.to_f64());
	let (rounded, v) = match op {
		BinaryOp::Add => (add(a, b)?, x + y),
		BinaryOp::Sub => (add(a, neg(b)?)?, x - y),
		BinaryOp::Mul => (mul(a, b)?, x * y),
		_ => (div(a, b)?, x / y),
	};
	Ok(match rounded {
		Value::Number(Num::Approx(r)) if r.fract() != 0.0 && v.is_normal() => Value::Number(Num::Approx(v)),
		r => r,
	})
}

/// Whether an exponent p/q with an odd q has an odd p too: then the power of a negative number is negative. TI takes a
/// decimal for the ratio that has its 14 digits, so 0.2 is 1/5.
fn odd_root(e: &Num) -> Option<bool> {
	if let Num::Exact(r) = e {
		return r.denom().is_odd().then(|| r.numer().is_odd());
	}
	let x = e.to_f64().abs();
	let (mut p, mut q, mut before, mut rest) = (1.0, 0.0, (0.0, 1.0), x);
	while q < 1e6 && p < 1e15 {
		let whole = f64::floor(rest);
		(before, (p, q)) = ((p, q), (whole * p + before.0, whole * q + before.1));
		if round14(p / q) == round14(x) {
			return (q % 2.0 == 1.0).then_some(p % 2.0 == 1.0);
		}
		rest = 1.0 / (rest - whole);
	}
	None
}

/// `+`: element-wise, except that a scalar added to a square matrix goes onto the diagonal, as on TI.
fn add_values(a: Value, b: Value) -> Result<Value, EvalError> {
	match (a, b) {
		(Value::Matrix(m), s @ Value::Number(_)) | (s @ Value::Number(_), Value::Matrix(m)) => {
			if m.len() != m.first().map_or(0, Vec::len) {
				return Err(DIMENSION_MISMATCH);
			}
			let rows = m
				.into_iter()
				.enumerate()
				.map(|(i, r)| {
					r.into_iter()
						.enumerate()
						.map(|(j, c)| if i == j { add(c, s.clone()) } else { Ok(c) })
						.collect::<Result<_, _>>()
				})
				.collect::<Result<_, _>>()?;
			Ok(Value::Matrix(rows))
		}
		(a, b) => map2(a, b, &add),
	}
}

fn mul_values(a: Value, b: Value) -> Result<Value, EvalError> {
	match (&a, &b) {
		(Value::Matrix(_), Value::Matrix(_)) => mat_mul(&a, &b),
		_ => map2(a, b, &mul),
	}
}

fn mat_mul(a: &Value, b: &Value) -> Result<Value, EvalError> {
	let (Value::Matrix(x), Value::Matrix(y)) = (a, b) else {
		return Err(DATA_TYPE);
	};
	let inner = x.first().map_or(0, Vec::len);
	if inner != y.len() {
		return Err(DIMENSION_MISMATCH);
	}
	let cols = y.first().map_or(0, Vec::len);
	let mut out = Vec::with_capacity(x.len());
	for row in x {
		let mut r = vec![Value::int(0); cols];
		for (cell, y_row) in row.iter().zip(y) {
			for (acc, y_cell) in r.iter_mut().zip(y_row) {
				*acc = add(acc.clone(), mul(cell.clone(), y_cell.clone())?)?;
			}
		}
		out.push(r);
	}
	Ok(Value::Matrix(out))
}

fn concat(a: Value, b: Value) -> Result<Value, EvalError> {
	match (a, b) {
		(Value::Str(x), Value::Str(y)) => Ok(Value::Str(x + &y)),
		_ => Err(DATA_TYPE),
	}
}

/// A condition: a list or matrix of them holds when each one does.
fn truth(v: &Value) -> Option<bool> {
	match v {
		Value::Bool(b) => Some(*b),
		Value::List(l) => l.iter().map(truth).try_fold(true, |all, b| Some(all && b?)),
		Value::Matrix(m) => m.iter().flatten().map(truth).try_fold(true, |all, b| Some(all && b?)),
		_ => None,
	}
}

/// `a op b`, element by element. A list and a number, or lists of two lengths, are not equal and have no order.
fn relation(op: BinaryOp, a: Value, b: Value) -> Result<Value, EvalError> {
	let shape = |v: &Value| match v {
		Value::List(l) => (1, l.len(), 0),
		Value::Matrix(m) => (2, m.len(), m.first().map_or(0, Vec::len)),
		_ => (0, 0, 0),
	};
	if shape(&a) != shape(&b) && !matches!((&a, &b), (Value::Undef, _) | (_, Value::Undef)) {
		return Ok(Value::Bool(op == BinaryOp::Ne));
	}
	map2(a, b, &|x, y| match (&x, &y) {
		(Value::Str(p), Value::Str(q)) => Ok(Value::Bool(holds(op, collate(p, q)))),
		_ => compare(op, x, y),
	})
}

/// TI's order of texts: signs, digits, letters; then the accents, then small before capital letters.
pub fn collate(a: &str, b: &str) -> std::cmp::Ordering {
	// shortcut: the accents of Latin letters most used here; other letters follow in the order of their code.
	const LETTERS: [(char, &str); 14] = [
		('a', "áàâåäãąā"),
		('c', "ćčç"),
		('d', "ďđ"),
		('e', "éèêëěęē"),
		('i', "íìîïī"),
		('l', "ĺľł"),
		('n', "ńňñ"),
		('o', "óòôöőõøō"),
		('r', "ŕř"),
		('s', "śšş"),
		('t', "ťţ"),
		('u', "úùûůüűū"),
		('y', "ýÿ"),
		('z', "źžż"),
	];
	const SIGNS: &str = " _-,;:!?.'\"()[]{}@*/\\&#^%`+<=>|~$";
	let key = |s: &str| {
		let (mut base, mut accents, mut capitals) = (Vec::new(), Vec::new(), Vec::new());
		for c in s.chars() {
			let small = c.to_lowercase().next().unwrap_or(c);
			let found = LETTERS
				.iter()
				.find_map(|(l, marks)| Some((*l, marks.chars().position(|m| m == small)? + 1)));
			let (letter, accent) = found.unwrap_or((small, 0));
			base.push(match SIGNS.chars().position(|m| m == c) {
				Some(k) => (0, k as u32),
				None if c.is_ascii_digit() => (2, u32::from(c)),
				None if c.is_alphabetic() => (3, u32::from(letter)),
				None => (1, u32::from(c)),
			});
			accents.push(accent);
			capitals.push(small != c);
		}
		(base, accents, capitals)
	};
	key(a).cmp(&key(b)).then_with(|| a.cmp(b))
}

/// A list value; TI has no list of lists, so equal lists make a matrix (`{base,ex}` in numtheory\factorsmatrix).
fn list(items: Vec<Value>) -> Value {
	let width = match items.first() {
		Some(Value::List(r)) => r.len(),
		_ => 0,
	};
	if width == 0 || !items.iter().all(|i| matches!(i, Value::List(r) if r.len() == width)) {
		return Value::List(items);
	}
	Value::Matrix(
		items
			.into_iter()
			.map(|i| match i {
				Value::List(r) => r,
				other => vec![other],
			})
			.collect(),
	)
}

fn compare(op: BinaryOp, a: Value, b: Value) -> Result<Value, EvalError> {
	let ord = match (&a, &b) {
		(Value::Str(x), Value::Str(y)) => Some(x.cmp(y)),
		(Value::Bool(x), Value::Bool(y)) if matches!(op, BinaryOp::Eq | BinaryOp::Ne) => Some(x.cmp(y)),
		(Value::Number(x), Value::Number(y)) => match (x, y) {
			(Num::Exact(p), Num::Exact(q)) => Some(p.cmp(q)),
			_ if x.is_far() || y.is_far() => match (x.rational(), y.rational()) {
				(Some(p), Some(q)) => Some(p.cmp(&q)),
				_ => x.to_f64().partial_cmp(&y.to_f64()),
			},
			_ => round14(x.to_f64()).partial_cmp(&round14(y.to_f64())),
		},
		_ => return Err(DATA_TYPE),
	};
	let ord = ord.ok_or(CAS)?;
	if matches!(a, Value::Str(_)) && !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
		return Err(DATA_TYPE);
	}
	Ok(Value::Bool(holds(op, ord)))
}

fn holds(op: BinaryOp, ord: std::cmp::Ordering) -> bool {
	match op {
		BinaryOp::Eq => ord.is_eq(),
		BinaryOp::Ne => ord.is_ne(),
		BinaryOp::Lt => ord.is_lt(),
		BinaryOp::Le => ord.is_le(),
		BinaryOp::Gt => ord.is_gt(),
		_ => ord.is_ge(),
	}
}

/// The 64-bit two's complement pattern of an integer, for TI's bitwise operators.
fn to_i64_bits(n: &Num) -> Result<i64, EvalError> {
	let v = n.integer().ok_or(BOOLEAN)?;
	let m = BigInt::one() << 64;
	let mut r: BigInt = v % &m;
	if r.is_negative() {
		r += &m;
	}
	Ok(r.to_u64().map_or(0, |u| u as i64))
}

fn logic(op: BinaryOp, a: Value, b: Value) -> Result<Value, EvalError> {
	use BinaryOp::*;
	match (&a, &b) {
		(Value::Bool(x), Value::Bool(y)) => {
			let (x, y) = (*x, *y);
			Ok(Value::Bool(match op {
				And => x && y,
				Or => x || y,
				Xor => x != y,
				Nor => !(x || y),
				Nand => !(x && y),
				Implies => !x || y,
				_ => x == y,
			}))
		}
		(Value::Number(x), Value::Number(y)) => {
			let (x, y) = (to_i64_bits(x)?, to_i64_bits(y)?);
			let r = match op {
				And => x & y,
				Or => x | y,
				Xor => x ^ y,
				Nor => !(x | y),
				Nand => !(x & y),
				Implies => !x | y,
				_ => !(x ^ y),
			};
			Ok(Value::int(r))
		}
		(Value::Bool(_) | Value::Number(_) | Value::Str(_), Value::Bool(_) | Value::Number(_) | Value::Str(_)) => {
			Err(BOOLEAN)
		}
		_ => Err(DATA_TYPE),
	}
}

/// The fraction of a decimal with at most 9 places, or of an exact number.
fn short_decimal(n: &Num) -> Option<BigRational> {
	const PLACES: f64 = 1e9;
	match n {
		Num::Approx(x) => {
			let scaled = (x * PLACES).round();
			(scaled.abs() < 9e15 && round14(scaled / PLACES) == round14(*x))
				.then(|| BigRational::new(BigInt::from(scaled as i64), BigInt::from(PLACES as i64)))
		}
		n => n.rational(),
	}
}

fn int_of(v: &Value) -> Result<BigInt, EvalError> {
	match v.as_num()? {
		Num::Exact(r) | Num::Far(r) if r.is_integer() => Ok(r.numer().clone()),
		Num::Approx(f) if f.fract() == 0.0 && f.abs() < 9e15 => Ok(BigInt::from(*f as i64)),
		_ => Err(DOMAIN),
	}
}

/// TI's `mod` (floor), `remain` (truncate) and `intDiv`; `mod(x,0)` and `remain(x,0)` are `x`.
fn int_op(op: &str, a: &Value, b: &Value) -> Result<Value, EvalError> {
	if b.as_num()?.is_zero() {
		return Ok(if op == "intdiv" { Value::Undef } else { a.clone() });
	}
	let of = |x: &BigRational, y: &BigRational| {
		let q = x / y;
		match op {
			"mod" => x - y * q.floor(),
			"remain" => x - y * q.trunc(),
			_ => q.trunc(),
		}
	};
	let (x, y) = (a.as_num()?, b.as_num()?);
	match (x, y, x.rational(), y.rational()) {
		(Num::Exact(x), Num::Exact(y), ..) => return Ok(exact(of(x, y))),
		(.., Some(p), Some(q)) if x.is_far() || y.is_far() => return approx_ratio(&of(&p, &q)),
		_ => {}
	}
	let (x, y) = (x.to_f64(), y.to_f64());
	// 0.3/0.1 is 3 with 14 digits, not the 2.9999999999999996 of binary numbers.
	let q = round14(x / y);
	approx(match op {
		"mod" => sum14(x, -round14(y * q.floor())),
		"remain" => sum14(x, -round14(y * q.trunc())),
		_ => q.trunc(),
	})
}

fn combinatorics(op: &str, a: &Value, b: &Value) -> Result<Value, EvalError> {
	let k = int_of(b).map_err(|_| CAS)?.to_i64().ok_or(CAS)?;
	let whole = int_of(a).ok().and_then(|n| n.to_i64());
	if let Some(n) = whole
		&& n >= 0
		&& k >= 0
	{
		if n > 100_000 {
			return Err(CAS);
		}
		if k > n {
			return Ok(Value::int(0));
		}
		let mut acc = BigInt::one();
		for i in 0..k {
			acc *= n - i;
		}
		if op == "ncr" {
			let fact: BigInt = (1..=k).map(BigInt::from).product();
			acc /= fact;
		}
		return Ok(exact(BigRational::from_integer(acc)));
	}
	if k < 0 && op == "ncr" {
		return Ok(Value::int(0));
	}
	if !(-1000..=1000).contains(&k) {
		return Err(CAS);
	}
	// n*(n-1)*…/k! of any number n; nPr(n,-k) is 1/((n+1)*…*(n+k)).
	let mut acc = Value::int(1);
	for i in 1..=k.abs() {
		let step = Value::int(if k < 0 { i } else { 1 - i });
		acc = mul(acc, add(a.clone(), step)?)?;
		if op == "ncr" {
			acc = div(acc, Value::int(i))?;
		}
	}
	if k < 0 { div(Value::int(1), acc) } else { Ok(acc) }
}

/// Numbers in their order. One rule for the whole list, as [`compare`] has for two: the exact values, or 14 digits where
/// a decimal is in it. Two rules in one list are no order, and the standard sort can panic on that.
fn ascending(mut items: Vec<Value>) -> Vec<Value> {
	let number = |v: &Value| match v {
		Value::Number(x) => Some(x.clone()),
		_ => None,
	};
	let numbers = || items.iter().filter_map(number);
	if numbers().any(|x| matches!(x, Num::Approx(_))) && !numbers().any(|x| x.is_far()) {
		let key = |v: &Value| number(v).map_or(0.0, |x| round14(x.to_f64()) + 0.0);
		items.sort_by(|a, b| key(a).total_cmp(&key(b)));
	} else {
		items.sort_by_cached_key(|v| {
			let x = number(v)?;
			let past = x.to_f64().total_cmp(&0.0);
			Some(
				x.rational()
					.map_or((past, None), |r| (std::cmp::Ordering::Equal, Some(r))),
			)
		});
	}
	items
}

fn statistic(op: &str, v: Value) -> Result<Value, EvalError> {
	let Value::List(items) = v else { return Err(CAS) };
	let items: Vec<Value> = items.into_iter().filter(|i| *i != Value::Void).collect();
	match op {
		"sum" => items.into_iter().try_fold(Value::int(0), add),
		"product" => items.into_iter().try_fold(Value::int(1), mul),
		"mean" => {
			if items.is_empty() {
				return Ok(Value::Undef);
			}
			let n = items.len() as i64;
			div(items.into_iter().try_fold(Value::int(0), add)?, Value::int(n))
		}
		"median" => {
			if items.is_empty() {
				return Err(DIMENSION);
			}
			for pair in items.windows(2) {
				compare(BinaryOp::Lt, pair[0].clone(), pair[1].clone())?;
			}
			let sorted = ascending(items);
			let m = sorted.len() / 2;
			if sorted.len() % 2 == 1 {
				Ok(sorted[m].clone())
			} else {
				div(add(sorted[m - 1].clone(), sorted[m].clone())?, Value::int(2))
			}
		}
		_ => {
			let mut acc = Value::int(0);
			let mut out = Vec::with_capacity(items.len());
			for i in items {
				acc = add(acc, i)?;
				out.push(acc.clone());
			}
			Ok(Value::List(out))
		}
	}
}

fn substring(op: &str, v: &[Value]) -> Result<Value, EvalError> {
	let count = |i: usize| -> Result<Option<usize>, EvalError> {
		v.get(i)
			.map(|x| int_of(x).ok().and_then(|n| n.to_usize()).ok_or(DOMAIN))
			.transpose()
	};
	if !matches!(v.first(), Some(Value::Str(_) | Value::List(_))) {
		(1..v.len()).try_for_each(|i| count(i).map(drop))?;
	}
	let pick = |len: usize| -> Result<(usize, usize), EvalError> {
		Ok(match op {
			"left" => (0, count(1)?.unwrap_or(len).min(len)),
			"right" => {
				let n = count(1)?.unwrap_or(len).min(len);
				(len - n, len)
			}
			_ => {
				let start = count(1)?.ok_or(ARGUMENT)?.checked_sub(1).ok_or(DOMAIN)?.min(len);
				let n = count(2)?.unwrap_or(len - start);
				(start, start.saturating_add(n).min(len))
			}
		})
	};
	match v.first() {
		Some(Value::Str(s)) => {
			let chars: Vec<char> = s.chars().collect();
			let (a, b) = pick(chars.len())?;
			Ok(Value::Str(chars[a..b].iter().collect()))
		}
		Some(Value::List(l)) => {
			let (a, b) = pick(l.len())?;
			Ok(Value::List(l[a..b].to_vec()))
		}
		Some(Value::Void) => Ok(Value::Void),
		Some(Value::Number(_) | Value::Bool(_) | Value::Matrix(_)) => Err(ARGUMENT),
		_ => Err(CAS),
	}
}

fn index(base: Value, idx: &[Value]) -> Result<Value, EvalError> {
	let at = |len: usize, i: &Value| -> Result<usize, EvalError> {
		let k = match int_of(i) {
			Err(e) if e == CAS && !matches!(i, Value::List(_) | Value::Matrix(_)) => return Err(CAS),
			k => k.ok().and_then(|k| k.to_usize()),
		};
		k.filter(|k| (1..=len).contains(k)).map(|k| k - 1).ok_or(DIMENSION)
	};
	match (base, idx) {
		// l[[1]]
		(Value::List(_), [Value::Matrix(_)]) => Err(DATA_TYPE),
		(Value::List(l), [i]) => Ok(l[at(l.len(), i)?].clone()),
		(Value::Matrix(m), [i]) => Ok(Value::Matrix(vec![m[at(m.len(), i)?].clone()])),
		(Value::Matrix(m), [i, j]) => {
			let row = &m[at(m.len(), i)?];
			Ok(row[at(row.len(), j)?].clone())
		}
		(Value::Matrix(_), [_, _, _, ..]) => Err(EvalError::Ti {
			code: 950,
			message: "Too many subscripts",
		}),
		(Value::List(_) | Value::Matrix(_), _) => Err(DIMENSION),
		(Value::Str(_), _) => Err(DATA_TYPE),
		_ => Err(CAS),
	}
}

/// `rand`, `randInt` and the like, in the order in which TI takes the numbers of its sequence.
fn random(r: &Random, lower: &str, v: &[Value], fractions: bool) -> Result<Value, EvalError> {
	let number = |i: usize| -> Result<f64, EvalError> { Ok(v.get(i).ok_or(ARGUMENT)?.as_num()?.to_f64()) };
	let whole = |i: usize| number(i).and_then(|x| if x.fract() == 0.0 { Ok(x) } else { Err(DOMAIN) });
	// The bound keeps `rand(10^9)` from filling the memory.
	let count = |i: usize| {
		whole(i).and_then(|x| {
			if x > 100_000.0 {
				Err(EXHAUSTED)
			} else if x < 1.0 {
				Err(DOMAIN)
			} else {
				Ok(x as usize)
			}
		})
	};
	// One value, or a list of them with a count as argument `i`.
	let times = |i: usize, draw: &dyn Fn() -> Result<Value, EvalError>| match v.len() {
		n if n == i => draw(),
		n if n == i + 1 => Ok(Value::List((0..count(i)?).map(|_| draw()).collect::<Result<_, _>>()?)),
		_ => Err(ARGUMENT),
	};
	let int = |x: f64| exact(BigRational::from_float(x).unwrap_or_else(BigRational::zero));
	match lower {
		// Exact mode shows a fraction here, but not for `randNorm`.
		"rand" => times(0, &|| {
			let x = r.draw();
			if !fractions {
				return approx(x);
			}
			let d = decimal14(x);
			let places = u32::try_from(-d.exponent).unwrap_or(0);
			Ok(exact(BigRational::new(d.digits.into(), BigInt::from(10).pow(places))))
		}),
		"randint" => {
			let (lo, hi) = (whole(0)?, whole(1)?);
			if lo.abs().max(hi.abs()) >= 1e14 {
				return Err(DOMAIN);
			}
			times(2, &|| Ok(int(r.whole(lo.min(hi), lo.max(hi)))))
		}
		"randnorm" => {
			let (mean, deviation) = (number(0)?, number(1)?);
			if deviation <= 0.0 {
				return Err(DOMAIN);
			}
			times(2, &|| approx(mean + deviation * r.normal()))
		}
		"randbin" => {
			let (n, p) = (count(0)?, number(1)?);
			if !(0.0..=1.0).contains(&p) {
				return Err(DOMAIN);
			}
			times(2, &|| Ok(int((0..n).filter(|_| r.draw() < p).count() as f64)))
		}
		"randmat" => {
			let (rows, columns) = (count(0)?, count(1)?);
			if v.len() > 2 {
				return Err(ARGUMENT);
			}
			if rows * columns > 100_000 {
				return Err(EXHAUSTED);
			}
			// From the last cell to the first.
			let mut m = vec![vec![Value::Undef; columns]; rows];
			for cell in m.iter_mut().rev().flat_map(|row| row.iter_mut().rev()) {
				*cell = int(r.whole(-9.0, 9.0));
			}
			Ok(Value::Matrix(m))
		}
		_ => {
			let Some(Value::List(list)) = v.first() else {
				return Err(DATA_TYPE);
			};
			let n = count(1)?;
			let once = v.len() > 2 && number(2)? != 0.0;
			if v.len() > 3 {
				return Err(ARGUMENT);
			}
			if list.is_empty() {
				return Err(EvalError::Ti {
					code: 235,
					message: "Dimension Error. Not enough elements in the lists",
				});
			}
			if once && n > list.len() {
				return Err(DOMAIN);
			}
			// From the last place to the first.
			let mut left = list.clone();
			let mut out = Vec::with_capacity(n);
			for _ in 0..n {
				let i = r.whole(0.0, left.len() as f64 - 1.0) as usize;
				out.push(if once { left.remove(i) } else { left[i].clone() });
			}
			out.reverse();
			Ok(Value::List(out))
		}
	}
}

/// The trigonometric functions of an angle in radians.
#[derive(Debug, Clone, Copy)]
enum Trig {
	Sin,
	Cos,
	Tan,
	Sec,
	Csc,
	Cot,
}

impl Trig {
	/// The value, `NaN` at a pole. TI computes with 14 digits: sin(π) is 0, not 1.2ᴇ−16, and tan(90°) has no value.
	fn at(self, x: f64, angle: AngleMode) -> f64 {
		// Whole turns go first, while the number is exact: sin(360000030°) is 0.5.
		let a = match angle {
			AngleMode::Radian => x,
			AngleMode::Degree => (x % 360.0).to_radians(),
			AngleMode::Gradian => (x % 400.0) * PI / 200.0,
		};
		let clean = |y: f64| {
			if y.abs() < (1e-13 * a.abs()).min(1e-9) { 0.0 } else { y }
		};
		let (s, c) = (clean(a.sin()), clean(a.cos()));
		let over = |n: f64, d: f64| if d == 0.0 { f64::NAN } else { n / d };
		match self {
			Trig::Sin => s,
			Trig::Cos => c,
			Trig::Tan => over(s, c),
			Trig::Sec => over(1.0, c),
			Trig::Csc => over(1.0, s),
			Trig::Cot => over(c, s),
		}
	}
}

/// Miller and Rabin's test. With these 13 bases it is exact below 3.3·10^24 (Sorenson and Webster, 2015); a larger
/// number that passes is for the CAS.
fn is_prime(n: &BigInt) -> Option<bool> {
	const BASES: [u32; 13] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41];
	let one = BigInt::one();
	if *n <= one {
		return Some(false);
	}
	if let Some(p) = BASES.iter().find(|p| (n % **p).is_zero()) {
		return Some(*n == BigInt::from(*p));
	}
	let less = n - &one;
	let twos = less.trailing_zeros().unwrap_or(0);
	let odd = &less >> twos;
	for base in BASES {
		let mut x = BigInt::from(base).modpow(&odd, n);
		if x == one || x == less {
			continue;
		}
		if !(1..twos).any(|_| {
			x = &x * &x % n;
			x == less
		}) {
			return Some(false);
		}
	}
	(n.bits() <= 81).then_some(true)
}

/// A function of one variable compiled for fast sampling.
pub struct CompiledFunction(F);

impl CompiledFunction {
	/// The function's value at `x`; `NaN` where it is undefined or not real.
	pub fn eval(&self, x: f64) -> f64 {
		(self.0)(&[x])
	}
}

impl fmt::Debug for CompiledFunction {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("CompiledFunction")
	}
}

/// Reads its frame: the variable's value, then one place for each of [`Compiler::params`] (a place that a parameter
/// does not read stays 0).
type F = Box<dyn Fn(&[f64]) -> f64 + Send + Sync>;
type Shared = std::sync::Arc<dyn Fn(&[f64]) -> f64 + Send + Sync>;

/// Compile `node` as a function of `variable` for plotting. Other names are read from `env` once, now; user
/// functions are inlined. Trigonometric functions follow `angle`, as TI's graphs do. Anything else
/// ([`EvalError::NeedsCas`]) has to be sampled through the CAS.
pub fn compile(
	node: &MathNode,
	variable: &str,
	env: &dyn Environment,
	angle: AngleMode,
) -> Result<CompiledFunction, EvalError> {
	compile_with(node, variable, &[], env, angle)
}

/// The value of a second variable of a compiled function ([`compile_with`]): set it, then evaluate. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct Slot(std::sync::Arc<std::sync::atomic::AtomicU64>);

impl Slot {
	/// Sets the value the next evaluations use.
	pub fn set(&self, v: f64) {
		self.0.store(v.to_bits(), std::sync::atomic::Ordering::Relaxed);
	}

	fn get(&self) -> f64 {
		f64::from_bits(self.0.load(std::sync::atomic::Ordering::Relaxed))
	}
}

/// [`compile`] for a body with more variables than one (`y` of a relation, the unknowns of a system of
/// differential equations): each name in `slots` reads its [`Slot`] at every evaluation.
pub fn compile_with(
	node: &MathNode,
	variable: &str,
	slots: &[(&str, Slot)],
	env: &dyn Environment,
	angle: AngleMode,
) -> Result<CompiledFunction, EvalError> {
	let (calls, levels) = (Cell::new(0), Cell::new(0));
	let c = Compiler {
		var: name_key(variable),
		env,
		angle,
		params: slots
			.iter()
			.map(|(name, slot)| {
				let slot = slot.clone();
				(name_key(name), Shared::from(Box::new(move |_: &[f64]| slot.get()) as F))
			})
			.collect(),
		depth: 0,
		calls: &calls,
		levels: &levels,
		limit: 1e-5,
		pieces: Compiler::FEW,
		doubt: None,
	};
	Ok(CompiledFunction(c.compile(node)?))
}

struct Compiler<'a> {
	var: String,
	env: &'a dyn Environment,
	angle: AngleMode,
	/// Names with a value of their own, innermost last: the parameters of the functions around this expression.
	params: Vec<(String, Shared)>,
	depth: u32,
	/// User functions inlined so far ([`MAX_GRAPH_CALLS`]).
	calls: &'a Cell<u32>,
	/// Nodes around this one ([`MAX_LEVELS`]).
	levels: &'a Cell<u32>,
	/// The error an integral may have, of its size, and the pieces it may take: a graph needs less than an answer.
	limit: f64,
	pieces: usize,
	/// Where to tell that an integral has a larger error; without it, such an integral has no value.
	doubt: Option<std::sync::Arc<AtomicBool>>,
}

fn bool_f(b: bool) -> f64 {
	if b { 1.0 } else { 0.0 }
}

/// A condition on two values, without a value itself where one of them has none.
fn test2(a: F, b: F, test: fn(f64, f64) -> bool) -> F {
	Box::new(move |x| {
		let (p, q) = (a(x), b(x));
		if p.is_nan() || q.is_nan() {
			return f64::NAN;
		}
		bool_f(test(round14(p), round14(q)))
	})
}

impl Compiler<'_> {
	fn compile(&self, n: &MathNode) -> Result<F, EvalError> {
		if self.depth > 64 || self.levels.get() >= MAX_LEVELS {
			return Err(CAS);
		}
		self.levels.set(self.levels.get() + 1);
		let f = self.compile_node(n);
		self.levels.set(self.levels.get() - 1);
		f
	}

	fn compile_node(&self, n: &MathNode) -> Result<F, EvalError> {
		Ok(match n {
			MathNode::Number(num) => {
				let v = match num {
					Number::Float(d) => d.to_f64(),
					Number::Integer(v) | Number::Based { value: v, .. } => v.to_f64().ok_or(CAS)?,
				};
				Box::new(move |_| v)
			}
			MathNode::Constant(Constant::Pi) => Box::new(|_| PI),
			MathNode::Constant(Constant::E) => Box::new(|_| std::f64::consts::E),
			MathNode::Constant(Constant::True) => Box::new(|_| 1.0),
			MathNode::Constant(Constant::False) => Box::new(|_| 0.0),
			MathNode::Constant(Constant::Undef) => Box::new(|_| f64::NAN),
			MathNode::Symbol(name) => {
				let lower = name_key(name);
				// A parameter hides the variable of the graph: `f1(x-3)` with `f1(x)=x^2`.
				if let Some((_, f)) = self.params.iter().rev().find(|(k, _)| *k == lower) {
					let f = f.clone();
					return Ok(Box::new(move |x| f(x)));
				}
				if lower == self.var {
					return Ok(Box::new(|x| x[0]));
				}
				if let Some(e) = self.env.formula(name) {
					count_call(self.calls, MAX_GRAPH_CALLS)?;
					return self.within(std::iter::empty()).compile(&e);
				}
				match self.env.variable(name) {
					Some(Value::Number(v)) => {
						let v = v.to_f64();
						Box::new(move |_| v)
					}
					_ => return Err(CAS),
				}
			}
			MathNode::Prefix { op: PrefixOp::Neg, arg } => {
				let a = self.compile(arg)?;
				Box::new(move |x| -a(x))
			}
			MathNode::Prefix { op: PrefixOp::Not, arg } => {
				let a = self.compile(arg)?;
				Box::new(move |x| {
					let v = a(x);
					if v.is_nan() { v } else { bool_f(v == 0.0) }
				})
			}
			MathNode::Postfix {
				op: PostfixOp::Percent,
				arg,
			} => {
				let a = self.compile(arg)?;
				Box::new(move |x| a(x) / 100.0)
			}
			MathNode::Postfix {
				op: op @ (PostfixOp::Degree | PostfixOp::Radian | PostfixOp::Gradian),
				arg,
			} => {
				let a = self.compile(arg)?;
				let to_rad = match op {
					PostfixOp::Degree => PI / 180.0,
					PostfixOp::Gradian => PI / 200.0,
					_ => 1.0,
				};
				let from_rad = self.rad_to_mode(1.0);
				Box::new(move |x| a(x) * to_rad * from_rad)
			}
			MathNode::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs)?,
			MathNode::Call { name, args } => self.call(name, args)?,
			_ => return Err(CAS),
		})
	}

	fn rad_to_mode(&self, x: f64) -> f64 {
		match self.angle {
			AngleMode::Radian => x,
			AngleMode::Degree => x.to_degrees(),
			AngleMode::Gradian => x * 200.0 / PI,
		}
	}

	fn binary(&self, op: BinaryOp, lhs: &MathNode, rhs: &MathNode) -> Result<F, EvalError> {
		use BinaryOp::*;
		if op == Pow {
			return self.pow(lhs, rhs);
		}
		if op == With && !is_domain(rhs) {
			return self.with(lhs, rhs);
		}
		// Both parts of a long fraction can be past the range of an f64, and its value inside.
		if op == Div
			&& let (Some(p), Some(q)) = (literal_ratio(lhs), literal_ratio(rhs))
			&& !q.is_zero()
		{
			let v = (p / q).to_f64().ok_or(CAS)?;
			return Ok(Box::new(move |_| v));
		}
		// `0<x<3` is `0<x and x<3`.
		if is_order(op)
			&& let MathNode::Binary {
				op: first, rhs: middle, ..
			} = lhs
			&& is_order(*first)
		{
			let (a, b) = (self.compile(lhs)?, self.binary(op, middle, rhs)?);
			return Ok(Box::new(move |x| bool_f(a(x) != 0.0 && b(x) != 0.0)));
		}
		let (a, b) = (self.compile(lhs)?, self.compile(rhs)?);
		Ok(match op {
			Add => Box::new(move |x| a(x) + b(x)),
			Sub => Box::new(move |x| a(x) - b(x)),
			Mul => Box::new(move |x| a(x) * b(x)),
			Div => Box::new(move |x| {
				let d = b(x);
				if d == 0.0 { f64::NAN } else { a(x) / d }
			}),
			Eq => test2(a, b, |p, q| p == q),
			Ne => test2(a, b, |p, q| p != q),
			Lt => test2(a, b, |p, q| p < q),
			Le => test2(a, b, |p, q| p <= q),
			Gt => test2(a, b, |p, q| p > q),
			Ge => test2(a, b, |p, q| p >= q),
			And => test2(a, b, |p, q| p != 0.0 && q != 0.0),
			Or => test2(a, b, |p, q| p != 0.0 || q != 0.0),
			Xor => test2(a, b, |p, q| (p != 0.0) != (q != 0.0)),
			With => Box::new(move |x| if b(x) == 1.0 { a(x) } else { f64::NAN }),
			_ => return Err(CAS),
		})
	}

	/// `a*x^2|a=3 and x>0`: a value for a name, and no point where a condition does not hold.
	fn with(&self, expr: &MathNode, conditions: &MathNode) -> Result<F, EvalError> {
		use BinaryOp::*;
		let (mut checks, mut names, mut values) = (Vec::new(), Vec::new(), Vec::new());
		let mut pending = vec![conditions];
		while let Some(c) = pending.pop() {
			let MathNode::Binary { op, lhs, rhs } = c else {
				return Err(CAS);
			};
			match (op, lhs.as_ref()) {
				(And, _) => pending.extend([rhs.as_ref(), lhs.as_ref()]),
				(Eq, MathNode::Symbol(name)) => {
					names.push(name.as_str());
					values.push(self.compile(rhs)?);
				}
				_ if is_domain(c) => checks.push(c),
				_ => return Err(CAS),
			}
		}
		let inner = self.within(names.into_iter());
		let checks: Vec<F> = checks.into_iter().map(|c| inner.compile(c)).collect::<Result<_, _>>()?;
		let f = inner.compile(expr)?;
		let checked = move |x: &[f64]| {
			if checks.iter().all(|c| c(x) == 1.0) {
				f(x)
			} else {
				f64::NAN
			}
		};
		if values.is_empty() {
			return Ok(Box::new(checked));
		}
		let first = 1 + self.params.len();
		Ok(Box::new(move |x| {
			let mut frame = x.to_vec();
			frame.resize(first, 0.0);
			frame.extend(values.iter().map(|v| v(x)));
			checked(&frame)
		}))
	}

	fn pow(&self, lhs: &MathNode, rhs: &MathNode) -> Result<F, EvalError> {
		let base = self.compile(lhs)?;
		// A constant rational exponent with an odd denominator takes real roots of negatives (TI's real mode).
		if let Some((p, q)) = self.rational_exponent(rhs) {
			let (pf, qf) = (p as f64, q as f64);
			let small = i32::try_from(p).ok().filter(|p| p.abs() <= 1024);
			return Ok(Box::new(move |x| {
				let b = base(x);
				match small {
					_ if b == 0.0 && p < 0 => f64::NAN,
					Some(p) if q == 1 => b.powi(p),
					_ if q == 1 => b.powf(pf),
					_ if b >= 0.0 => b.powf(pf / qf),
					_ if q % 2 == 0 => f64::NAN,
					_ => {
						let r = (-b).powf(pf / qf);
						if p % 2 == 0 { r } else { -r }
					}
				}
			}));
		}
		let e = self.compile(rhs)?;
		// So does 1/n with a variable n, or 0.2. An exponent with x in it has no such points beside each other.
		let odd = (self.fixed(rhs))
			.then(|| odd_root(&Num::Approx(e(&vec![0.0; 1 + self.params.len()]))))
			.flatten();
		Ok(Box::new(move |x| {
			let (b, e) = (base(x), e(x));
			match odd {
				_ if b == 0.0 && e < 0.0 => f64::NAN,
				Some(true) if b < 0.0 => -(-b).powf(e),
				Some(false) if b < 0.0 => (-b).powf(e),
				_ => b.powf(e),
			}
		}))
	}

	/// A compiler for an expression inside this one, where `names` have values of their own.
	fn within<'n>(&self, names: impl Iterator<Item = &'n str>) -> Self {
		let mut inner = Compiler {
			var: self.var.clone(),
			env: self.env,
			angle: self.angle,
			params: self.params.clone(),
			depth: self.depth + 1,
			calls: self.calls,
			levels: self.levels,
			limit: self.limit,
			pieces: self.pieces,
			doubt: self.doubt.clone(),
		};
		for name in names {
			let place = 1 + inner.params.len();
			inner
				.params
				.push((name_key(name), std::sync::Arc::new(move |x: &[f64]| x[place])));
		}
		inner
	}

	/// The bound of an integral or of a distribution: also ±∞.
	fn bound(&self, n: &MathNode) -> Result<F, EvalError> {
		match n {
			MathNode::Constant(Constant::Infinity) => Ok(Box::new(|_| f64::INFINITY)),
			MathNode::Prefix { op: PrefixOp::Neg, arg } if **arg == MathNode::Constant(Constant::Infinity) => {
				Ok(Box::new(|_| f64::NEG_INFINITY))
			}
			n => self.compile(n),
		}
	}

	/// The pieces of an integral that is worked out many times.
	const FEW: usize = 200;

	/// `∫(f,t,a,b)` worked out as a number at each point.
	fn integral(&self, args: &[MathNode]) -> Result<F, EvalError> {
		let [body, MathNode::Symbol(var), lo, hi] = args else {
			return Err(CAS);
		};
		let (lo, hi) = (self.bound(lo)?, self.bound(hi)?);
		let before = self.calls.get();
		let mut within = self.within(std::iter::once(var.as_str()));
		within.pieces = Self::FEW;
		let body = within.compile(body)?;
		// An integral costs as much as many calls, and one inside another as many times more. A double one is an
		// answer; a graph works out three single ones.
		let inside = self.calls.get() - before + 1;
		let cost = if self.limit > 1e-6 { 1_000 } else { 50 };
		self.calls.set(before.saturating_add(inside.saturating_mul(cost)));
		count_call(self.calls, MAX_GRAPH_CALLS)?;
		// The last digits take most of the time: only a single integral of an answer looks for them.
		let double = inside > 50;
		let goal = match (double, self.pieces == Self::FEW) {
			(true, _) => 1e-9,
			(_, true) => 1e-10,
			_ => Accuracy::FINE,
		};
		let (limit, pieces) = (self.limit, if double { Self::FEW } else { self.pieces });
		let doubt = self.doubt.clone();
		let place = 1 + self.params.len();
		Ok(Box::new(move |x| {
			let mut frame = x.to_vec();
			frame.resize(place + 1, 0.0);
			let mut f = |t: f64| {
				frame[place] = t;
				body(&frame)
			};
			let accuracy = Accuracy {
				goal,
				limit,
				pieces,
				doubt: doubt.as_deref(),
			};
			integrate(&mut f, lo(x), hi(x), accuracy)
		}))
	}

	/// `∑(e,k,a,b)` and `sum(seq(e,k,a,b))` of a graph, and the products, with whole numbers as bounds: the terms
	/// are worked out at each point. The engine would write all of them out.
	fn sum(&self, product: bool, args: &[MathNode]) -> Result<F, EvalError> {
		let (body, var, lo, hi, step) = match args {
			[body, MathNode::Symbol(var), lo, hi] => (body, var, lo, hi, None),
			[body, MathNode::Symbol(var), lo, hi, step] => (body, var, lo, hi, Some(step)),
			_ => return Err(CAS),
		};
		let whole = |n: &MathNode| self.rational_exponent(n).filter(|r| r.1 == 1).map(|r| r.0);
		let (lo, hi) = (whole(lo).ok_or(CAS)?, whole(hi).ok_or(CAS)?);
		let step = step.map_or(Some(1), whole).filter(|s| *s > 0).ok_or(CAS)?;
		if lo > hi || lo.unsigned_abs().max(hi.unsigned_abs()) > 1 << 32 {
			return Err(CAS);
		}
		let before = self.calls.get();
		let body = self.within(std::iter::once(var.as_str())).compile(body)?;
		// Ten terms cost as much as a call, and what the body calls runs once for each.
		let terms = u32::try_from((hi - lo) / step + 1).map_err(|_| CAS)?;
		let inside = self.calls.get() - before;
		self.calls.set(
			before
				.saturating_add(inside.saturating_mul(terms))
				.saturating_add(terms / 10),
		);
		count_call(self.calls, MAX_GRAPH_CALLS)?;
		let place = 1 + self.params.len();
		Ok(Box::new(move |x| {
			let mut frame = x.to_vec();
			frame.resize(place + 1, 0.0);
			let terms = (0..i64::from(terms)).map(|i| {
				frame[place] = (lo + i * step) as f64;
				body(&frame)
			});
			if product { terms.product() } else { terms.sum() }
		}))
	}

	fn call(&self, name: &str, args: &[MathNode]) -> Result<F, EvalError> {
		let lower = name.to_lowercase();
		if args.len() == 4 && (lower == "nint" || name == INTEGRAL) {
			return self.integral(args);
		}
		// Only a graph: an answer keeps the digits of the engine.
		if self.limit > 1e-6 {
			match (lower.as_str(), args) {
				(SUM | PRODUCT, _) => return self.sum(name == PRODUCT, args),
				("sum" | "product", [MathNode::Call { name, args }]) if name.eq_ignore_ascii_case("seq") => {
					return self.sum(lower == "product", args);
				}
				_ => {}
			}
		}
		// normCdf(−∞,x,0,1)
		let ends = lower.ends_with("cdf") && self.env.function(name).is_none();
		let compiled = args.iter().map(|a| if ends { self.bound(a) } else { self.compile(a) });
		let mut it = compiled.collect::<Result<Vec<F>, _>>()?.into_iter();
		let unary = |f: fn(f64) -> f64, it: &mut std::vec::IntoIter<F>| -> Result<F, EvalError> {
			let a = it.next().ok_or(ARGUMENT)?;
			Ok(Box::new(move |x| f(a(x))))
		};
		let to_rad = match self.angle {
			AngleMode::Radian => 1.0,
			AngleMode::Degree => PI / 180.0,
			AngleMode::Gradian => PI / 200.0,
		};
		let angle = self.angle;
		let trig = |f: Trig, it: &mut std::vec::IntoIter<F>| -> Result<F, EvalError> {
			let a = it.next().ok_or(ARGUMENT)?;
			Ok(Box::new(move |x| f.at(a(x), angle)))
		};
		let inverse = |f: fn(f64) -> f64, it: &mut std::vec::IntoIter<F>| -> Result<F, EvalError> {
			let a = it.next().ok_or(ARGUMENT)?;
			Ok(Box::new(move |x| f(a(x)) / to_rad))
		};
		let f: F = match lower.as_str() {
			"sin" => trig(Trig::Sin, &mut it)?,
			"cos" => trig(Trig::Cos, &mut it)?,
			"tan" => trig(Trig::Tan, &mut it)?,
			"sec" => trig(Trig::Sec, &mut it)?,
			"csc" => trig(Trig::Csc, &mut it)?,
			"cot" => trig(Trig::Cot, &mut it)?,
			"sin\u{F005}" => inverse(f64::asin, &mut it)?,
			"cos\u{F005}" => inverse(f64::acos, &mut it)?,
			"tan\u{F005}" => inverse(f64::atan, &mut it)?,
			"sinh" => unary(f64::sinh, &mut it)?,
			"cosh" => unary(f64::cosh, &mut it)?,
			"tanh" => unary(f64::tanh, &mut it)?,
			"sinh\u{F005}" => unary(f64::asinh, &mut it)?,
			"cosh\u{F005}" => unary(f64::acosh, &mut it)?,
			"tanh\u{F005}" => unary(|v| if v.abs() < 1.0 { v.atanh() } else { f64::NAN }, &mut it)?,
			"ln" => unary(|v| if v > 0.0 { v.ln() } else { f64::NAN }, &mut it)?,
			"exp" => unary(f64::exp, &mut it)?,
			"abs" => unary(f64::abs, &mut it)?,
			// int(100*x) at 0.29 is 29: the steps are where TI's 14 digits put them.
			"floor" | "int" => unary(|v| round14(v).floor(), &mut it)?,
			"ceiling" => unary(|v| round14(v).ceil(), &mut it)?,
			"ipart" => unary(|v| round14(v).trunc(), &mut it)?,
			"fpart" => unary(|v| sum14(round14(v), -round14(v).trunc()), &mut it)?,
			"round" => {
				let a = it.next().ok_or(ARGUMENT)?;
				let places = it.next();
				Box::new(move |x| {
					let places = places.as_ref().map(|p| p(x));
					if places.is_some_and(|p| p.fract() != 0.0 || !(0.0..=12.0).contains(&p)) {
						return f64::NAN;
					}
					round_decimal(a(x), places.map(|p| p as i64))
				})
			}
			"sign" => unary(|v| if v == 0.0 { f64::NAN } else { v.signum() }, &mut it)?,
			SQRT => unary(|v| if v >= 0.0 { v.sqrt() } else { f64::NAN }, &mut it)?,
			"log" => {
				let a = it.next().ok_or(ARGUMENT)?;
				let base = it.next().unwrap_or_else(|| Box::new(|_| 10.0));
				Box::new(move |x| {
					let (v, b) = (a(x), base(x));
					if v > 0.0 && b > 0.0 && b != 1.0 {
						if b == 10.0 { v.log10() } else { v.ln() / b.ln() }
					} else {
						f64::NAN
					}
				})
			}
			"root" => {
				let a = it.next().ok_or(ARGUMENT)?;
				let n = it.next().unwrap_or_else(|| Box::new(|_| 2.0));
				Box::new(move |x| {
					let (v, k) = (a(x), n(x));
					if k == 0.0 || v == 0.0 && k < 0.0 {
						f64::NAN
					} else if v < 0.0 && k.fract() == 0.0 && (k as i64) % 2 != 0 {
						-(-v).powf(1.0 / k)
					} else {
						v.powf(1.0 / k)
					}
				})
			}
			"mod" | "remain" => {
				let (a, b) = (it.next().ok_or(ARGUMENT)?, it.next().ok_or(ARGUMENT)?);
				let whole = if lower == "mod" { f64::floor } else { f64::trunc };
				Box::new(move |x| {
					let (p, q) = (a(x), b(x));
					if q == 0.0 {
						return p;
					}
					sum14(p, -round14(q * whole(round14(p / q))))
				})
			}
			"intdiv" => {
				let (a, b) = (it.next().ok_or(ARGUMENT)?, it.next().ok_or(ARGUMENT)?);
				Box::new(move |x| {
					let q = b(x);
					if q == 0.0 { f64::NAN } else { round14(a(x) / q).trunc() }
				})
			}
			"min" | "max" => {
				let (a, b) = (it.next().ok_or(ARGUMENT)?, it.next().ok_or(ARGUMENT)?);
				let min = lower == "min";
				Box::new(move |x| {
					let (p, q) = (a(x), b(x));
					// No value where one of them has none; `f64::min` would give the other.
					if p.is_nan() || q.is_nan() {
						f64::NAN
					} else if (p < q) == min {
						p
					} else {
						q
					}
				})
			}
			"when" => {
				let c = it.next().ok_or(ARGUMENT)?;
				let t = it.next().ok_or(ARGUMENT)?;
				let f: F = it.next().unwrap_or_else(|| Box::new(|_| f64::NAN));
				let unknown: F = it.next().unwrap_or_else(|| Box::new(|_| f64::NAN));
				Box::new(move |x| {
					let v = c(x);
					if v.is_nan() {
						unknown(x)
					} else if v != 0.0 {
						t(x)
					} else {
						f(x)
					}
				})
			}
			"piecewise" => {
				let parts: Vec<F> = it.by_ref().collect();
				Box::new(move |x| {
					for pair in parts.chunks(2) {
						match pair {
							[e, c] => match c(x) {
								0.0 => {}
								v if v.is_nan() => return f64::NAN,
								_ => return e(x),
							},
							[e] => return e(x),
							_ => {}
						}
					}
					f64::NAN
				})
			}
			_ => {
				let args: Vec<F> = it.by_ref().collect();
				let Some(f) = self.env.function(name) else {
					// The engine would draw one number for the whole graph.
					if lower.starts_with("rand") {
						return Err(DOMAIN);
					}
					let f = self.env.real(&lower, args.len(), self.angle).ok_or(CAS)?;
					return Ok(Box::new(move |x| f(&args.iter().map(|a| a(x)).collect::<Vec<_>>())));
				};
				if f.params.len() != args.len() {
					return Err(ARGUMENT);
				}
				count_call(self.calls, MAX_GRAPH_CALLS)?;
				let first = 1 + self.params.len();
				let body = self.within(f.params.iter().map(String::as_str)).compile(&f.body)?;
				// Each argument is worked out once, whatever the number of its uses: nested calls stay cheap.
				Box::new(move |x| {
					let mut frame = Vec::with_capacity(first + args.len());
					frame.extend_from_slice(x);
					frame.resize(first, 0.0);
					frame.extend(args.iter().map(|a| a(x)));
					body(&frame)
				})
			}
		};
		// `abs(x,2)` is an error, not |x|.
		if it.next().is_some() {
			return Err(ARGUMENT);
		}
		Ok(f)
	}

	/// Whether `name` is the variable of the graph or a parameter.
	fn own(&self, name: &str) -> bool {
		let name = name_key(name);
		name == self.var || self.params.iter().any(|(k, _)| *k == name)
	}

	/// Whether `n` is made of numbers and the variables of the document: the same value at each point.
	fn fixed(&self, n: &MathNode) -> bool {
		match n {
			MathNode::Number(_) => true,
			MathNode::Symbol(name) => !self.own(name) && self.env.formula(name).is_none(),
			MathNode::Prefix { op: PrefixOp::Neg, arg } => self.fixed(arg),
			MathNode::Binary { lhs, rhs, .. } => self.fixed(lhs) && self.fixed(rhs),
			_ => false,
		}
	}

	/// `p/q` in lowest terms for an exact constant exponent (`2`, `−1`, `1/3`, `2/6`, or `n` with `n:=1/3`).
	fn rational_exponent(&self, n: &MathNode) -> Option<(i64, i64)> {
		let r = match n {
			MathNode::Symbol(name) if self.own(name) => return None,
			MathNode::Symbol(name) => match self.env.variable(name)? {
				Value::Number(Num::Exact(r)) => r,
				_ => return None,
			},
			_ => literal_ratio(n)?,
		};
		Some((r.numer().to_i64()?, r.denom().to_i64()?))
	}
}

fn is_order(op: BinaryOp) -> bool {
	use BinaryOp::*;
	matches!(op, Lt | Le | Gt | Ge)
}

/// Whether `cond` limits a domain (`x>0`, `x>0 and x<3`); one with `=` puts a value in.
fn is_domain(cond: &MathNode) -> bool {
	use BinaryOp::*;
	match cond {
		MathNode::Binary { op: And | Or, lhs, rhs } => is_domain(lhs) && is_domain(rhs),
		MathNode::Binary { op, .. } => is_order(*op) || *op == Ne,
		_ => false,
	}
}

/// The function and the condition of `x²|x>0` or `piecewise(x²,x>0)`: the CAS answers x² for the first.
pub fn split_domain(body: &MathNode) -> Option<(&MathNode, &MathNode)> {
	match body {
		MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} if is_domain(rhs) => Some((lhs, rhs)),
		MathNode::Call { name, args } if name.eq_ignore_ascii_case("piecewise") => match args.as_slice() {
			[f, condition] if is_domain(condition) => Some((f, condition)),
			_ => None,
		},
		_ => None,
	}
}

/// Makes each `x²|x>0` in `body` the `piecewise(x²,x>0)` that TI keeps for a graph: its software draws the first
/// without the condition. A `|` that puts a value in stays, as does that of `solve(x²=t,x)|x>0`.
pub fn domains_to_pieces(body: &mut MathNode) {
	const SOLVE: [&str; 9] = [
		"solve", "csolve", "zeros", "czeros", "nsolve", "fmin", "fmax", "nfmin", "nfmax",
	];
	let solves =
		|n: &MathNode| matches!(n, MathNode::Call { name, .. } if SOLVE.contains(&name.to_lowercase().as_str()));
	match body {
		MathNode::List(items) | MathNode::Call { args: items, .. } => items.iter_mut().for_each(domains_to_pieces),
		MathNode::Matrix(rows) => rows.iter_mut().flatten().for_each(domains_to_pieces),
		MathNode::Index { base: arg, .. } | MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => {
			domains_to_pieces(arg);
		}
		MathNode::Binary { op, lhs, rhs } => {
			domains_to_pieces(lhs);
			domains_to_pieces(rhs);
			if *op == BinaryOp::With && is_domain(rhs) && !solves(lhs) {
				let parts = vec![(**lhs).clone(), (**rhs).clone()];
				*body = MathNode::call("piecewise", parts);
			}
		}
		_ => {}
	}
}

/// When an integral is good enough: at an error of `goal` of its size, or of `limit` after so many pieces.
#[derive(Clone, Copy)]
struct Accuracy<'a> {
	goal: f64,
	limit: f64,
	pieces: usize,
	/// See [`Compiler::doubt`].
	doubt: Option<&'a AtomicBool>,
}

impl Accuracy<'_> {
	/// The goal of a single integral that is an answer.
	const FINE: f64 = 1e-14;
}

/// The integral of `f` from `a` to `b` by adaptive quadrature: the piece with the largest error is
/// halved until the errors are small. `NaN` where they stay large (a pole).
fn integrate(f: &mut dyn FnMut(f64) -> f64, a: f64, b: f64, accuracy: Accuracy) -> f64 {
	if a.is_nan() || b.is_nan() {
		return f64::NAN;
	}
	if a == b {
		return 0.0;
	}
	if a > b {
		return -integrate(f, b, a, accuracy);
	}
	if a.is_infinite() || b.is_infinite() {
		// t = u/(1−u²) takes the whole line to −1…1.
		let mut g = |u: f64| {
			let w = 1.0 - u * u;
			f(u / w) * (1.0 + u * u) / (w * w)
		};
		let place = |t: f64| {
			if t.is_infinite() {
				t.signum()
			} else {
				2.0 * t / (1.0 + (1.0 + 4.0 * t * t).sqrt())
			}
		};
		return integrate(&mut g, place(a), place(b), accuracy);
	}
	// x = a+(b−a)(3t²−2t³) puts more points near the ends, where 1/√(x) grows and a narrow step hides.
	// Nearer to an end than its edge, x would be the end itself, where 1/√(x) has no value.
	let edge = |x: f64| (4.0 * (x.abs().next_up() - x.abs()) / (b - a)).sqrt();
	let place = |t: f64| {
		let part = |t: f64| (b - a) * t * t * (3.0 - 2.0 * t);
		if t < 0.5 { a + part(t) } else { b - part(1.0 - t) }
	};
	let mut inside = |t: f64| {
		let x = place(t);
		let mut y = f(x);
		if y.is_nan() {
			// sin(x)/x has a gap at 0, which weighs nothing: the places beside it tell the value.
			let beside = 1e-6 * (b - a);
			y = 0.5 * (f(x - beside) + f(x + beside));
		}
		y * 6.0 * t * (1.0 - t) * (b - a)
	};
	// The edge, the value there, and whether the function grows without bound: then `inside` does not fall to 0.
	let mut end = |mut edge: f64, at: fn(f64) -> f64| {
		// x²−y² may have no digit left there.
		for _ in 0..3 {
			if inside(at(edge)).is_finite() {
				break;
			}
			edge *= 2.0;
		}
		let y = inside(at(edge));
		(edge, y, y.abs() > 0.7 * inside(at(2.0 * edge)).abs())
	};
	// Beside 0, x² needs a place in an f64 too.
	let (left, first, grows) = end(edge(a).max(1e-50), |t| t);
	let (right, last, grows_too) = end(edge(b).max(1e-15), |t| 1.0 - t);
	// What the edges may hide: nothing for 1/√(x), as much as the rest for 1/x.
	let hide = |edge: f64, y: f64, grows: bool| if grows { 0.25 * edge * y.abs() } else { 0.0 };
	let hidden = hide(left, first, grows) + hide(right, last, grows_too);
	let mut g = |t: f64| {
		if t < left {
			first
				* if grows {
					1.0
				} else {
					t * (1.0 - t) / (left * (1.0 - left))
				}
		} else if 1.0 - t < right {
			let ramp = || t * (1.0 - t) / (right * (1.0 - right));
			last * if grows_too { 1.0 } else { ramp() }
		} else {
			inside(t)
		}
	};
	// Uneven pieces: around the middle of a single one, a function with a point of symmetry shows no error. A narrow
	// peak is most often in the middle, so two pieces end there.
	let mut pieces = vec![
		quadrature(&mut g, 0.0, 0.29),
		quadrature(&mut g, 0.29, 0.5),
		quadrature(&mut g, 0.5, 0.63),
		quadrature(&mut g, 0.63, 1.0),
	];
	// A single integral has the time to look for a peak anywhere: ℯ^(−100*(x-7)^2) from −1000 to 1000.
	let mut search = accuracy.goal <= Accuracy::FINE && b - a > 1e-6 * a.abs().max(b.abs());
	let mut most = accuracy.pieces;
	let mut before = None;
	let total =
		|pieces: &[Piece]| (pieces.iter()).fold((0.0, 0.0, 0.0), |t, p| (t.0 + p.sum, t.1 + p.size, t.2 + p.error));
	loop {
		let (sum, size, error) = total(&pieces);
		if !f64::is_finite(sum) {
			return f64::NAN;
		}
		// Rounding can keep the error above the goal.
		let ends = error <= accuracy.goal * size || pieces.len() >= most;
		if search && ends {
			const PARTS: usize = 1_000;
			search = false;
			let at = |k: usize| k as f64 / PARTS as f64;
			let parts: Vec<Piece> = (0..PARTS).map(|k| quadrature(&mut g, at(k), at(k + 1))).collect();
			let (other, whole) = parts.iter().fold((0.0, 0.0), |t, p| (t.0 + p.sum, t.1 + p.size));
			if (other - sum).abs() > 1e-9 * whole {
				let old = std::mem::replace(&mut pieces, parts);
				before = (error > accuracy.goal * size).then_some(old);
				most = PARTS + accuracy.pieces;
				continue;
			}
		}
		// The same within the errors: no peak was missing.
		if ends && let Some(old) = before.take() {
			let (first, _, least) = total(&old);
			if (first - sum).abs() <= least + error {
				(most, pieces) = (old.len(), old);
				continue;
			}
		}
		if ends {
			// A piece of a few different x holds a step, which weighs nothing, or a pole: its error says nothing.
			let narrow = |p: &&Piece| {
				let (c, d) = (place(p.from), place(p.to));
				p.to > 2.0 * left && p.from < 1.0 - 2.0 * right && d - c <= 1e-15 * c.abs().max(d.abs())
			};
			// h·f(p±h) of a pole does not fall with h. Its rounded values can have an integral: 1/x² from −1.4 to 0.3.
			let least = |p: &&Piece| p.to - p.from <= 1e-15 && p.to > 2.0 * left && p.from < 1.0 - 2.0 * right;
			if let Some(at) = (pieces.iter().find(least).map(|p| p.from)).filter(|at| (0.002..0.998).contains(at)) {
				let mut around = |h: f64| h * (g(at - h).abs() + g(at + h).abs());
				if around(1e-6) > 0.99 * around(1e-3) {
					return f64::NAN;
				}
			}
			let doubt = hidden + pieces.iter().filter(narrow).fold(0.0, |m, p| p.size.max(m));
			let doubt = error + doubt;
			let doubtful = doubt > (accuracy.limit * size).max(f64::MIN_POSITIVE);
			// An end that hides more is a pole.
			let told = accuracy.doubt.filter(|_| doubt < 1e-3 * sum.abs());
			if let Some(told) = told.filter(|_| doubtful) {
				told.store(true, Ordering::Relaxed);
			}
			return if doubtful && told.is_none() {
				f64::NAN
			} else if sum.abs() < 1e-14 * size {
				// The rounding of f leaves 1e-17 for ∫ sin over a whole turn.
				0.0
			} else {
				sum
			};
		}
		let worst = (0..pieces.len()).max_by(|&i, &j| pieces[i].error.total_cmp(&pieces[j].error));
		let p = pieces.swap_remove(worst.unwrap_or(0));
		let middle = 0.5 * (p.from + p.to);
		pieces.push(quadrature(&mut g, p.from, middle));
		pieces.push(quadrature(&mut g, middle, p.to));
	}
}

/// One piece of an integral: its value, the integral of |f|, and the error of the value.
struct Piece {
	from: f64,
	to: f64,
	sum: f64,
	size: f64,
	error: f64,
}

/// The 17 points of Clenshaw and Curtis on one piece, against 9 of them. Both ends count, so that a step between the
/// last two points shows.
fn quadrature(f: &mut dyn FnMut(f64) -> f64, from: f64, to: f64) -> Piece {
	/// Place, weight among 17, weight among 9; the places left of the middle mirror these.
	const RULE: [(f64, f64, f64); 9] = [
		(0.0, 0.196_410_125_821_890_52, 0.393_650_793_650_793_64),
		(0.195_090_322_016_128_28, 0.192_513_864_612_925_63, 0.0),
		(
			0.382_683_432_365_089_8,
			0.181_473_784_236_493_35,
			0.361_717_858_720_489_8,
		),
		(0.555_570_233_019_602_2, 0.163_172_664_281_703_3, 0.0),
		(
			std::f64::consts::FRAC_1_SQRT_2,
			0.138_956_468_368_233_08,
			0.279_365_079_365_079_37,
		),
		(0.831_469_612_302_545_2, 0.108_905_552_581_890_93, 0.0),
		(
			0.923_879_532_511_286_7,
			0.075_482_331_543_151_83,
			0.146_218_649_216_018_15,
		),
		(0.980_785_280_403_230_4, 0.037_368_702_837_205_61, 0.0),
		(1.0, 0.003_921_568_627_450_98, 0.015_873_015_873_015_872),
	];
	let (middle, half) = (0.5 * (from + to), 0.5 * (to - from));
	let (mut sum, mut size, mut coarse) = (0.0, 0.0, 0.0);
	for (i, (t, w, c)) in RULE.into_iter().enumerate() {
		let sides: &[f64] = if i == 0 { &[0.0] } else { &[-1.0, 1.0] };
		for side in sides {
			let y = f(middle + side * half * t);
			// The point of a pole itself: the points beside it tell whether it weighs anything.
			let y = if y.is_infinite() { 0.0 } else { y };
			sum += w * y;
			size += w * y.abs();
			coarse += c * y;
		}
	}
	Piece {
		from,
		to,
		sum: sum * half,
		size: size * half,
		error: ((sum - coarse) * half).abs(),
	}
}

/// An integer or an integer fraction as it is written.
fn literal_ratio(n: &MathNode) -> Option<BigRational> {
	match n {
		MathNode::Number(Number::Integer(v)) => Some(BigRational::from_integer(BigInt::from(v.clone()))),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => literal_ratio(arg).map(|r| -r),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => {
			let d = literal_ratio(rhs).filter(|d| !d.is_zero())?;
			Some(literal_ratio(lhs)? / d)
		}
		_ => None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::format::format_result;
	use crate::{parse, to_linear};
	use std::collections::HashMap;

	struct Vars(HashMap<String, Value>, HashMap<String, UserFunction>);

	impl Environment for Vars {
		fn variable(&self, name: &str) -> Option<Value> {
			self.0.get(&name.to_lowercase()).cloned()
		}
		fn function(&self, name: &str) -> Option<UserFunction> {
			self.1.get(&name.to_lowercase()).cloned()
		}
	}

	fn run_with(text: &str, env: &dyn Environment, s: &DisplaySettings) -> Result<String, EvalError> {
		let v = evaluate(&parse(text).expect("valid"), env, s)?;
		Ok(to_linear(&format_result(&v.to_node(), s)))
	}

	fn run(text: &str) -> Result<String, EvalError> {
		run_with(text, &NoEnvironment, &DisplaySettings::default())
	}

	fn ok(text: &str, expected: &str) {
		assert_eq!(
			run(text).as_deref(),
			Ok(expected.replace('-', "\u{2212}").as_str()),
			"{text}"
		);
	}

	#[test]
	fn exact_arithmetic_like_ti() {
		// Reference-guide rows, TI's display.
		ok("12/(8*2)", "3/4");
		ok("2^3", "8");
		ok("√(4)", "2");
		ok("root(8,3)", "2");
		ok("1/2+1/3", "5/6");
		// Approximation spreads through operations, not across list elements (TI's own result).
		ok("{1.,2,3}/{4,5,6}", "{0.25,2/5,1/2}");
		ok("[[1,2][3,4]]*[[1,2][3,4]]", "[[7,10][15,22]]");
		ok("[[1,2][3,4]]^2", "[[7,10][15,22]]");
		ok("20+[[1,2][3,4]]", "[[21,2][3,24]]");
		ok("15-{10,15,20}", "{5,0,-5}");
		ok("{1,2,3,4}^(-2)", "{1,1/4,1/9,1/16}");
		ok("5!", "120");
		ok("mod(-7,3)", "2");
		ok("mod(7,-3)", "-2");
		ok("mod(7,0)", "7");
		ok("remain(-7,3)", "-1");
		ok("remain({12,-14,16},{9,7,-5})", "{3,0,1}");
		ok("intDiv(-7,2)", "-3");
		ok("gcd(18,33)", "3");
		ok("lcm(6,9)", "18");
		ok("nCr(5,2)", "10");
		ok("nPr({5,4,3},{2,4,2})", "{20,24,6}");
		ok("floor(-2.14)", "-3.");
		ok("ceiling(.456)", "1.");
		ok("fPart(-1.234)", "-0.234");
		ok("iPart({3/2,-2.3,7.003})", "{1,-2.,7.}");
		ok("round(1.234567,3)", "1.235");
		ok("abs({2,-3,4,-4^3})", "{2,3,4,64}");
		ok("sum({1,2,3,4,5})", "15");
		ok("mean({0.2,0,1,-0.3,0.4})", "0.26");
		ok("median({0.2,0,1,-0.3,0.4})", "0.2");
		ok("cumulativeSum({1,2,3,4})", "{1,3,6,10}");
		ok("dim(\"Hello \"&\"there\")", "11");
		ok("left(\"Hello\",2)", "\"He\"");
		ok("mid(\"Hello there\",7,3)", "\"the\"");
		ok("right({1,3,-2,4},3)", "{3,-2,4}");
		ok("char(65)", "\"A\"");
		ok("ord(\"hello\")", "104");
		ok("inString(\"Hello there\",\"the\")", "7");
		ok("3 and 4", "0");
		ok("3 or 4", "7");
		ok("3 xor 4", "7");
		ok("3 nand 4", "-1");
		ok("not 2≥3", "true");
		ok("5>3 xor 3>5", "true");
		ok("13%", "13/100");
		ok("isPrime(5)", "true");
		ok("isPrime(2.5)", "false");
		ok("isPrime(1/3)", "false");
		// A prime next to 2^64, a strong pseudoprime to the first nine primes, a product of two primes.
		ok("dim(seq(k,k,1,10000))", "10000");
		ok("dim(newList(3000))", "3000");
		ok("dim(newMat(500,2))", "{500,2}");
		ok("isPrime(18446744073709551557)", "true");
		ok("isPrime(3825123056546413051)", "false");
		ok("isPrime(1000000016000000063)", "false");
		ok("sum(seq(when(isPrime(k),k,0),k,0,12))", "28");
		ok("identity(2)", "[[1,0][0,1]]");
		ok("seq(n^2,n,1,6)", "{1,4,9,16,25,36}");
		ok("seq(1/n,n,1,10,2)", "{1,1/3,1/5,1/7,1/9}");
		ok("x+1|x=3", "4");
		ok("when(4<2,1,2)", "2");
		ok("piecewise(1,2<1,5)", "5");
		ok("piecewise(1,2<1,3,1≤2<3,5)", "3");
		ok("piecewise(1,1≤4<3,5)", "5");
		ok("{5,_,10}-{3,6,9}", "{2,_,1}");
		ok("sum({2,_,3,5,6.6})", "16.6");
		ok("[[1,2,3][4,5,6]]\u{F002}", "[[1,4][2,5][3,6]]");
		ok("{1,2,3}[2]", "2");
		ok("[[1,2][3,4]][2,1]", "3");
		ok("1/0", "undef");
	}

	#[test]
	fn a_root_is_right_to_its_last_digit() {
		let s = |calculation| DisplaySettings {
			calculation,
			..DisplaySettings::default()
		};
		let (auto, decimal) = (s(CalculationMode::Auto), s(CalculationMode::Approximate));
		for (k, q) in (1..=40).flat_map(|k: i64| (2..=9).map(move |q| (k, q))) {
			for (text, s) in [
				(format!("({k}^{q})^(1/{q})-{k}"), &decimal),
				(format!("root({k}.^{q},{q})-{k}"), &auto),
				(format!("({k}.^{q})^(1/{q}.)-{k}"), &auto),
				(format!("approx(({k}^{q})^(1/{q}))-{k}"), &auto),
				(format!("({k}.^{q})^(-1/{q})-1/{k}"), &auto),
				(format!("(({k}^{q})^(1/n)|n={q})-{k}"), &decimal),
			] {
				assert_eq!(run_with(&text, &NoEnvironment, s).as_deref(), Ok("0."), "{text}");
			}
		}
		for (text, want) in [
			("floor(64^(1/3))", "4."),
			("int({64,216,125}^(1/3))", "{4.,6.,5.}"),
			("iPart(1000^(1/3))", "10."),
			("floor(32^(2/5))", "4."),
			("floor(8^(1+1/3))", "16."),
			("1000^(1/3+1/3)-100", "0."),
			("64^{1/3,1/2}-{4,8}", "{0.,0.}"),
			("[[8,64][216,1000]].^(1/3)-[[2,4][6,10]]", "[[0.,0.][0.,0.]]"),
			("(-64)^(1/3)+4", "0."),
			// A decimal with the 14 digits of a ratio is that ratio for a negative number, as in TI.
			("(-8.)^(1/3.)", "-2."),
			("(-32.)^0.2", "-2."),
			("(-32.)^0.4", "4."),
			("(-8.)^(-1/3)", "-0.5"),
			("root(-8.,3.)", "-2."),
			("sum(seq((k^3)^(1/3)-k,k,1,50))", "0."),
		] {
			assert_eq!(
				run_with(text, &NoEnvironment, &decimal).as_deref(),
				Ok(want.replace('-', "\u{2212}").as_str()),
				"{text}"
			);
		}
		for text in ["(-8.)^0.5", "(-8.)^0.3333333333", "(-8.)^π"] {
			assert_eq!(
				run_with(text, &NoEnvironment, &decimal),
				Err(EvalError::NeedsCas),
				"{text}"
			);
		}
	}

	#[test]
	fn a_graph_takes_the_odd_root_of_an_exponent_in_a_variable() {
		let n = |v| Vars(HashMap::from([("n".to_owned(), Value::Number(v))]), HashMap::new());
		let at = |t: &str, env: &Vars, x| {
			(compile(&parse(t).expect("valid"), "x", env, AngleMode::Radian).expect("compiles")).eval(x)
		};
		for three in [Num::Approx(3.0), Num::Exact(BigRational::from_integer(3.into()))] {
			let env = n(three);
			assert_eq!(at("x^(1/n)", &env, -8.0), -2.0);
			assert!((at("x^(2/n)", &env, -8.0) - 4.0).abs() < 1e-14);
			assert_eq!(at("x^(1/n)", &env, 8.0), 2.0);
		}
		let env = n(Num::Approx(2.0));
		assert!(at("x^(1/n)", &env, -4.0).is_nan());
		assert!(at("x^(-0.2)", &env, 0.0).is_nan());
		assert_eq!(at("x^0.2", &env, -32.0), -2.0);
		// Single points of a curve that is not there.
		assert!(at("x^x", &env, -0.2).is_nan());
	}

	#[test]
	fn approximate_follows_auto_rule() {
		ok("1/(3.)", "0.333333");
		ok("approx(1/3)", "0.333333");
		ok("ln(2.)", "0.693147");
		ok("log(2.,4)", "0.5");
		ok("2/3.45", "0.57971");
		ok("10^1.5", "31.6228");
		ok("√(2.)", "1.41421");
		ok("sin(π/6.)", "0.5");
		ok("approx({sin(π),cos(π)})", "{0.,-1.}");
		// Exact irrational values are the CAS's.
		assert_eq!(run("√(2)"), Err(EvalError::NeedsCas));
		assert_eq!(run("sin(1)"), Err(EvalError::NeedsCas));
		assert_eq!(run("π"), Err(EvalError::NeedsCas));
		assert_eq!(run("x+1"), Err(EvalError::NeedsCas));
		assert_eq!(run("solve(x=1,x)"), Err(EvalError::NeedsCas));
		// Special exact values stay exact.
		ok("sin(0)", "0");
		ok("ln(1)", "0");
		ok("exp(0)", "1");
	}

	/// TI computes with 14 decimal digits: a step, a remainder or a comparison falls where the decimals say.
	#[test]
	fn decimals_behave_as_decimals() {
		ok("int(4.35*100)", "435.");
		ok("fPart(4.35*100)", "0.");
		ok("ceiling(1.1*1.1*100)", "121.");
		ok("0.1+0.2=0.3", "true");
		ok("1.1*1.1=1.21", "true");
		ok("0.3-0.2-0.1", "0.");
		ok("sin(1.\u{F000}13)", "undef");
		ok("2.^60-1152921504606846976", "0.");
		ok("20!*1.-2432902008176640000", "0.");
		ok("1.15+2.3-3.45", "0.");
		ok("100*1.1-110", "0.");
		ok("1.0000001-1", "1.\u{F000}-7");
		ok("1/3.*3-1", "-1.\u{F000}-14");
		ok("int(19.99*100)", "1999.");
		ok("mod(4.35*100,1)", "0.");
		ok("fPart(0.29*100)", "0.");
		ok("fPart(54763.2)=0.2", "true");
		ok("round(1.005,2)", "1.01");
		ok("round(0.145,2)", "0.15");
		ok("1/10=0.1", "true");
		ok("0.3-0.1*3", "0.");
		ok("mod(0.3,0.1)", "0.");
		ok("remain(-5.3,0.1)", "0.");
		ok("intDiv(0.3,0.1)", "3.");
		ok("log(1000.,10)", "3.");
		// Recorded from TI.
		ok("round(2.345,2)", "2.35");
		ok("round(2/3,2)", "0.67");
		ok("round(-2.675,2)", "-2.68");
		ok("round(1234.5678,0)", "1235.");
		ok("round(0.0004,2)", "0.");
		ok("round(5,2)", "5");
		ok("mod(1000000.1,0.3)", "0.2");
		// Small arguments keep their digits.
		ok("sin(1.\u{F000}-14)", "1.\u{F000}-14");
		ok("cot(1.\u{F000}-14)", "1.\u{F000}14");
		// Recorded from TI.
		ok("log(0)", "undef");
		ok("ln(0)", "undef");
		ok("log(0.)+1", "undef");
		ok("root(9)", "3");
		// Remainders of fractions.
		ok("mod(7/2,2)", "3/2");
		ok("mod(-7/2,2)", "1/2");
		ok("remain(-7/2,2)", "-3/2");
		ok("intDiv(7/2,2)", "1");
	}

	/// Rounding gives the number that its 14 digits name, half a unit away at most, whatever the size.
	#[test]
	fn rounding_keeps_14_digits() {
		let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
		for e in -290..290 {
			for _ in 0..50 {
				seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
				let x = (1.0 + 8.9 * (seed >> 12) as f64 / (1u64 << 52) as f64) * 10f64.powi(e);
				let r = round14(x);
				assert_eq!(r, decimal14(r).to_f64(), "{x:?}: 14 digits");
				assert!((r - x).abs() <= 0.52 * 10f64.powi(digit_of(x) - 13), "{x:?}: {r:?}");
				assert_eq!(round14(-x), -r, "{x:?}");
			}
		}
	}

	/// `f64` ends at 10^±308, TI's numbers at 10^−999 and 10^1000.
	#[test]
	fn numbers_past_an_f64_keep_their_value() {
		let e = "\u{F000}";
		for (t, want) in [
			("exp(-1000.)>0", "true"),
			("exp(-1000.)=0", "false"),
			("2.^(-1100)=3.^(-1100)", "false"),
			("5.^(-500)<5.^(-499)", "true"),
			("0<2.^(-1100)<1", "true"),
			("approx(when(exp(-800)>0,1,2))", "1."),
			("approx(int(-exp(-1000)))", "\u{2212}1."),
			("approx(ceiling(exp(-1000)))", "1."),
			("approx(sign(-10^(-400)))", "\u{2212}1."),
			("max(2.^(-1100),0)", "7.36215{e}\u{2212}332"),
			("exp(-1000.)", "5.07596{e}\u{2212}435"),
			("exp(1000.)", "1.97007{e}434"),
			("(-2.)^1101", "\u{2212}2.7166{e}331"),
			("ln(exp(-1000.))", "\u{2212}1000."),
			("ln(10.^(-400))", "\u{2212}921.034"),
			("0.5^2000/0.5^1999", "0.5"),
			("approx(exp(1000)/exp(999))", "2.71828"),
			("1.{e}\u{2212}200*1.{e}\u{2212}200", "1.{e}\u{2212}400"),
			("1.{e}\u{2212}400*1.{e}400+1", "2."),
			("1.{e}400-1.{e}400", "0."),
			("1.{e}400>1.{e}399", "true"),
			("\u{221A}(10.^(-401))", "3.16228{e}\u{2212}201"),
			("(10.^(-400))^3", "0."),
			("2.^(\u{2212}9{e}999)", "0."),
			("abs(-1.{e}\u{2212}400)", "1.{e}\u{2212}400"),
			("200.!", "7.88658{e}374"),
			("449.!/448.!", "449."),
			("10^400*1.", "1.{e}400"),
			("9.99{e}999", "9.99{e}999"),
			("mod(1.{e}400,7)", "4."),
			("mod(1.{e}\u{2212}400,7)", "1.{e}\u{2212}400"),
			("mod(\u{2212}1.{e}400,1.{e}400)", "0."),
			("intDiv(1.{e}400,1.{e}399)", "10."),
			("min(5,\u{2212}9{e}999)", "\u{2212}9.{e}999"),
			("1.{e}\u{2212}999>0", "true"),
			("2.^(-1100)+1", "1."),
			// An `f64` holds these, with all digits.
			("0.3-0.2-0.1", "0."),
			("exp(700.)", "1.01423{e}304"),
		] {
			let (t, want) = (t.replace("{e}", e), want.replace("{e}", e));
			assert_eq!(run(&t).as_deref(), Ok(&*want), "{t}");
		}
	}

	/// 1.00000000000004ᴇ400/2ᴇ400: each has fewer digits alone.
	#[test]
	fn a_fraction_of_long_numbers_rounds_once() {
		let zeros = "0".repeat(386);
		let fraction = format!("100000000000004{zeros}/200000000000000{zeros}");
		assert_eq!(
			run(&format!("approx({fraction})-0.5")).as_deref(),
			Ok("2.\u{F000}\u{2212}14")
		);
		assert_eq!(
			run(&format!("approx(-{fraction})+0.5")).as_deref(),
			Ok("\u{2212}2.\u{F000}\u{2212}14")
		);
	}

	#[test]
	fn a_number_too_small_on_the_way_is_not_zero() {
		let approximate = DisplaySettings {
			calculation: CalculationMode::Approximate,
			..DisplaySettings::default()
		};
		for (t, want) in [
			("ln(10^(-400))", "\u{2212}921.034"),
			("log(10^(-400),10)", "\u{2212}400."),
			("ln(3^(-1000))", "\u{2212}1098.61"),
			("(10^(-400))^(1/4)", "1.\u{F000}\u{2212}100"),
			("10^(-399)/10^(-400)", "10."),
			("10^400/10^399", "10."),
			("10^(-400)>0", "true"),
			("10^(-400)+1", "1."),
			("{ln(10^(-400)),2}", "{\u{2212}921.034,2.}"),
		] {
			let v = run_with(t, &NoEnvironment, &approximate);
			assert_eq!(v.as_deref(), Ok(want), "{t}");
			assert_eq!(run(&format!("approx({t})")).as_deref(), Ok(want), "approx({t})");
		}
		assert_eq!(run("approx(1/10^(-1400))"), Err(OVERFLOW));
		// The engine works these out: they have no exact value here.
		assert_eq!(run("approx(ln(exp(-5000)))"), Err(EvalError::NeedsCas));
	}

	#[test]
	fn numbers_past_the_range_are_errors() {
		for t in [
			"450.!",
			"20*9\u{F000}998",
			"10.^1000",
			"approx(10^1000)",
			"10^1000*1.",
			"exp(2303.)",
			"exp(9\u{F000}999)",
			"2.^(9\u{F000}999)",
			"log(2.)+2*5\u{F000}999",
		] {
			assert_eq!(run(t), Err(OVERFLOW), "{t}");
		}
		assert_eq!(run("1\u{F000}300+0.00001").as_deref(), Ok("1.\u{F000}300"));
		assert_eq!(run("5.!").as_deref(), Ok("120."));
		assert_eq!(run("170.!").as_deref(), Ok("7.25742\u{F000}306"));
		assert_eq!(Value::Number(Num::Approx(f64::INFINITY)).to_node().to_string(), "∞");
		assert_eq!(Value::Number(Num::Approx(f64::NAN)).to_node().to_string(), "undef");
	}

	#[test]
	fn angle_modes() {
		let deg = DisplaySettings {
			angle: AngleMode::Degree,
			..DisplaySettings::default()
		};
		let grad = DisplaySettings {
			angle: AngleMode::Gradian,
			..DisplaySettings::default()
		};
		let r = |t: &str, s: &DisplaySettings| run_with(t, &NoEnvironment, s);
		assert_eq!(r("cos(60.)", &deg).as_deref(), Ok("0.5"));
		assert_eq!(r("tan\u{F005}(1.)", &deg).as_deref(), Ok("45."));
		assert_eq!(r("sin\u{F005}(1.)", &grad).as_deref(), Ok("100."));
		// Exact trigonometric values are the CAS's (TI: √(2)/2).
		assert_eq!(r("cos(45°)", &deg), Err(EvalError::NeedsCas));
		for pole in ["tan(90.)", "sec(90.)", "csc(180.)", "cot(180.)"] {
			assert_eq!(r(pole, &deg).as_deref(), Ok("undef"), "{pole}");
		}
		assert_eq!(r("2*tan(90.)+1", &deg).as_deref(), Ok("undef"));
		assert_eq!(r("{tan(90.),1}", &deg).as_deref(), Ok("{undef,1}"));
		assert_eq!(r("cot(90.)", &deg).as_deref(), Ok("0."));
		assert_eq!(r("sin(360000030.)=0.5", &deg).as_deref(), Ok("true"));
		assert_eq!(r("100@g", &deg).as_deref(), Ok("90"));
		assert_eq!(r("(π/4.)@r", &deg).as_deref(), Ok("45."));
		assert_eq!(run("cos(45.°)").as_deref(), Ok("0.707107"));
	}

	#[test]
	fn ti_errors() {
		assert_eq!(run("{1,2}+{1,2,3}"), Err(DIMENSION_MISMATCH));
		assert_eq!(run("{1,2,3}[4]"), Err(DIMENSION));
		assert_eq!(run("ln(-3.)"), Err(NON_REAL));
		assert_eq!(run("√(-4)"), Err(NON_REAL));
		assert_eq!(run("\"a\"+1"), Err(DATA_TYPE));
		assert_eq!(run("[[1,2]]*[[1,2]]"), Err(DIMENSION_MISMATCH));
		let rect = DisplaySettings {
			complex: ComplexFormat::Rectangular,
			..DisplaySettings::default()
		};
		assert_eq!(run_with("ln(-3.)", &NoEnvironment, &rect), Err(EvalError::NeedsCas));
	}

	#[test]
	fn variables_and_functions() {
		let mut vars = HashMap::new();
		vars.insert("a".to_owned(), Value::int(5));
		vars.insert("l".to_owned(), Value::List(vec![Value::int(1), Value::int(2)]));
		let mut funcs = HashMap::new();
		funcs.insert(
			"f".to_owned(),
			UserFunction {
				params: vec!["x".into()],
				body: parse("x^2+a").expect("valid"),
			},
		);
		let env = Vars(vars, funcs);
		let s = DisplaySettings::default();
		assert_eq!(run_with("f(3)", &env, &s).as_deref(), Ok("14"));
		assert_eq!(run_with("A*2", &env, &s).as_deref(), Ok("10"));
		assert_eq!(run_with("f(l)", &env, &s).as_deref(), Ok("{6,9}"));
		assert_eq!(run_with("f(1,2)", &env, &s), Err(ARGUMENT));
	}

	#[test]
	fn values_print_as_ti_writes_them() {
		let v = evaluate(
			&parse("-1/3").expect("valid"),
			&NoEnvironment,
			&DisplaySettings::default(),
		)
		.expect("exact");
		assert_eq!(to_linear(&v.to_node()), "\u{2212}1/3");
		let w = evaluate(
			&parse("0.1+0.2").expect("valid"),
			&NoEnvironment,
			&DisplaySettings::default(),
		)
		.expect("approx");
		// 14 significant digits, TI's internal precision.
		assert_eq!(to_linear(&w.to_node()), "0.3");
	}

	#[test]
	fn a_graph_ends_where_its_condition_does() {
		let f = |text: &str| compile(&parse(text).unwrap(), "x", &NoEnvironment, AngleMode::Radian).unwrap();
		let half = f("x^2|x>0");
		assert_eq!(half.eval(2.0), 4.0);
		assert!(half.eval(-2.0).is_nan());
		let part = f("a*x|a=x+1 and x≥0 and x≤3");
		assert_eq!(part.eval(3.0), 12.0);
		assert!(part.eval(3.5).is_nan());
	}

	#[test]
	fn compiled_functions() {
		let env = NoEnvironment;
		let f = |t: &str| compile(&parse(t).expect("valid"), "x", &env, AngleMode::Radian).expect("compiles");
		assert_eq!(f("x^2+1").eval(3.0), 10.0);
		assert!((f("sin(x)").eval(PI / 2.0) - 1.0).abs() < 1e-12);
		assert_eq!(f("x^(1/3)").eval(-8.0), -2.0);
		assert!(f("√(x)").eval(-1.0).is_nan());
		assert!(f("1/x").eval(0.0).is_nan());
		assert_eq!(f("piecewise(x,x>0,-x,x≤0)").eval(-3.0), 3.0);
		assert_eq!(f("when(x<2,2*x-3,-2*x+3)").eval(4.0), -5.0);
		let limited = f("x^2|x>0 and x≤3");
		assert_eq!((limited.eval(2.0), limited.eval(3.0)), (4.0, 9.0));
		assert!(limited.eval(-2.0).is_nan() && limited.eval(3.1).is_nan());
		let between = f("x^2|0<x<3");
		assert!(between.eval(-1.0).is_nan() && between.eval(4.0).is_nan());
		assert_eq!((between.eval(1.0), f("piecewise(1,0<x<3,2)").eval(-1.0)), (1.0, 2.0));
		assert_eq!(f("abs(x)+floor(x)").eval(-1.5), -0.5);
		assert_eq!(f("log(x,2)").eval(8.0), 3.0);
		assert_eq!(f("3x").eval(2.0), 6.0);
		let deg = compile(&parse("sin(x)").expect("valid"), "x", &env, AngleMode::Degree).expect("compiles");
		assert!((deg.eval(30.0) - 0.5).abs() < 1e-12);
		assert!(compile(&parse("y+x").expect("valid"), "x", &env, AngleMode::Radian).is_err());
		let mut funcs = HashMap::new();
		funcs.insert(
			"g".to_owned(),
			UserFunction {
				params: vec!["t".into()],
				body: parse("t*2").expect("valid"),
			},
		);
		let user = Vars(HashMap::new(), funcs);
		let c = compile(&parse("g(x)+g(1)").expect("valid"), "x", &user, AngleMode::Radian).expect("compiles");
		assert_eq!(c.eval(5.0), 12.0);
	}

	/// A point where a part of the function has no value has none itself, and steps are where TI's 14 digits put them.
	#[test]
	fn graphs_have_no_value_where_a_part_has_none() {
		let env = Vars(
			HashMap::from([("n".to_owned(), exact(BigRational::new(1.into(), 3.into())))]),
			HashMap::new(),
		);
		let f = |t: &str, angle| compile(&parse(t).expect("valid"), "x", &env, angle).expect("compiles");
		let at = |t: &str, x: f64| f(t, AngleMode::Radian).eval(x);
		for t in [
			"min(√(x),1)",
			"max(1,√(x))",
			"when(√(x)<1,1,2)",
			"piecewise(1,ln(x)<0,2)",
			"when(not √(x)<1,1,2)",
			"when(x<0 or √(x)<1,1,2)",
			"log(5,x)",
		] {
			assert!(at(t, -4.0).is_nan(), "{t}: {}", at(t, -4.0));
		}
		assert!(at("log(x,1)", 5.0).is_nan());
		assert!(f("tan(x)", AngleMode::Degree).eval(90.0).is_nan());
		assert_eq!(f("cos(x)", AngleMode::Degree).eval(90.0), 0.0);
		assert!((f("sin(x)", AngleMode::Degree).eval(360_000_030.0) - 0.5).abs() < 1e-15);
		// A pole inside the function has no value there, whatever stands around it.
		for t in [
			"tanh(x^(-4))",
			"min(x^(-1),1)",
			"1/(x^(-1/2))",
			"tanh(1/x)",
			"root(x,-3)",
			"tanh(tanh\u{F005}(x+1))",
		] {
			assert!(at(t, 0.0).is_nan(), "{t}: {}", at(t, 0.0));
		}
		assert_eq!(at("int(100*x)", 0.29), 29.0);
		assert_eq!(at("mod(x,0.1)", 0.3), 0.0);
		assert_eq!(at("remain(x,3)", -7.0), -1.0);
		assert_eq!(at("intDiv(x,2)", -7.0), -3.0);
		assert_eq!(at("round(x,2)", 2.345), 2.35);
		assert!((at("mod(x,0.3)", 1_000_000.1) - 0.2).abs() < 1e-12);
		assert_eq!(at("root(x)", 9.0), 3.0);
		assert_eq!(at("when(x>0,1,2,3)", -1.0), 2.0);
		assert_eq!(at("when(√(x)>1,1,2,3)", -1.0), 3.0);
		assert_eq!(at("log(x)", 1000.0), 3.0);
		assert!(at("log(x)", 0.0).is_nan());
		assert_eq!(at("when(x=0.3,1,0)", 0.1 + 0.2), 1.0);
		assert!((at("x^(2/6)", -8.0) + 2.0).abs() < 1e-14);
		assert!((at("x^(-2/3)", -8.0) - 0.25).abs() < 1e-14);
		assert!((at("x^n", -8.0) + 2.0).abs() < 1e-14);
		assert_eq!(at("x^3000000001", -1.0), -1.0);
		assert!(matches!(
			compile(&parse("abs(x,2)").expect("valid"), "x", &env, AngleMode::Radian),
			Err(EvalError::Ti { code: 40, .. })
		));
	}

	/// The answers that TI's software gave one after the other from `RandSeed 1`.
	#[test]
	fn random_numbers_as_ti() {
		struct Seeded(Random);
		impl Environment for Seeded {
			fn random(&self) -> Option<&Random> {
				Some(&self.0)
			}
		}
		let env = Seeded(Random::default());
		env.0.seed(1);
		let next = |t: &str| run_with(t, &env, &DisplaySettings::default());
		for (t, want) in [
			("rand()", "0.745561"),
			("rand(2)", "{0.855901,0.22536}"),
			("randInt(1,10)", "5"),
			("randNorm(0,1)", "−0.559317"),
			("randBin(10,0.5)", "7"),
			("randMat(2,2)", "[[−8,6][−8,3]]"),
		] {
			assert_eq!(next(t).as_deref(), Ok(want), "{t}");
		}
		// randPoly(x,2) takes three.
		(0..3).for_each(|_| _ = env.0.draw());
		assert_eq!(next("randSamp({1,2,3},2)").as_deref(), Ok("{3,2}"));
		env.0.seed(1);
		for (t, want) in [
			("rand()", "0.745561"),
			("randInt(1,6,4)", "{6,2,3,5}"),
			("randNorm(0,1,3)", "{−0.936696,0.833489,2.09641}"),
			("randBin(10,0.5,3)", "{4,3,4}"),
			("randMat(2,2)", "[[8,0][3,−4]]"),
		] {
			assert_eq!(next(t).as_deref(), Ok(want), "{t}");
		}
		(0..3).for_each(|_| _ = env.0.draw());
		assert_eq!(next("randSamp({1,2,3,4,5},3)").as_deref(), Ok("{4,1,5}"));
		assert_eq!(next("randSamp({1,2,3,4,5},3,1)").as_deref(), Ok("{4,5,1}"));
		env.0.seed(1);
		assert_eq!(next("randInt(6,1,5)").as_deref(), Ok("{5,6,2,3,5}"));
		assert_eq!(next("randInt(−3,3,5)").as_deref(), Ok("{−3,−3,1,−3,−2}"));
		assert_eq!(next("{rand(),rand()}").as_deref(), Ok("{0.948959,0.79283}"));
		// Each element of seq draws its own number.
		assert_eq!(next("randInt(5,5)").as_deref(), Ok("5"));
		assert_eq!(
			next("max(seq(rand(),k,1,9))=min(seq(rand(),k,1,9))").as_deref(),
			Ok("false")
		);
		assert_eq!(next("sum(randSamp({1,2,3,4},4,1))").as_deref(), Ok("10"));
		assert_eq!(next("dim(rand(20))").as_deref(), Ok("20"));
		for t in [
			"rand(0)",
			"rand(10^9)",
			"rand(1.5)",
			"randInt(1.5,3)",
			"randBin(3,2)",
			"randNorm(0,−1)",
			"randBin(100000,0.5,100000)",
			"randNorm(0,0)",
			"randInt(1,10^20)",
			"randSamp({},1)",
			"randSamp({1},2,1)",
			"randSamp({},1)",
		] {
			assert!(matches!(next(t), Err(EvalError::Ti { .. })), "{t}: {:?}", next(t));
		}
		assert_eq!(run("rand()"), Err(EvalError::NeedsCas));
	}

	/// `nInt` as a number, and an integral in a graph, which has no value where it does not settle.
	#[test]
	fn integrals_are_numbers() {
		// Exact values and mpmath's.
		for (t, want) in [
			("nInt(x^22,x,-1,1)", 2.0 / 23.0),
			("nInt(√(x),x,0,1)", 2.0 / 3.0),
			("nInt(1/√(x),x,0,1)", 2.0),
			("nInt(x^x,x,0,1)", 0.783_430_510_712_134_4),
			("nInt(√(4-x^2),x,-2,2)", 2.0 * PI),
			("nInt(ln(x),x,0,1)", -1.0),
			("nInt(abs(x-0.3),x,1,0)", -0.29),
			("nInt(exp(-x^2),x,0,3)", 0.886_207_348_259_521_1),
			("nInt(exp(-x^2),x,-∞,∞)", PI.sqrt()),
			("nInt(exp(-x^2),x,-10000,10000)", PI.sqrt()),
			("nInt(exp(-100*(x-7)^2),x,-1000,1000)", 0.1 * PI.sqrt()),
			("nInt(1+exp(-100*(x-7)^2),x,-1000,1000)", 2000.0 + 0.1 * PI.sqrt()),
			(
				"nInt(3*exp(-234*(x+2)^2)+3*exp(-234*(x-6)^2),x,-271,271)",
				6.0 * (PI / 234.0).sqrt(),
			),
			("nInt(sin(x),x,0,2*π)", 0.0),
			("sum(seq(nInt(k*x,x,0,1),k,1,4))", 5.0),
			("nInt(1/x^2,x,1,∞)", 1.0),
			("nInt(floor(x),x,0,10.5)", 50.0),
			("nInt(cos(100*x)^2,x,0,π)", PI / 2.0),
			("nInt(nInt(x*y,y,0,x),x,0,2)", 2.0),
			("nInt(1/√(1-x),x,0,1)", 2.0),
			("nInt(-sin(x)/x,x,-1.3,1.3)", -2.367_916_018_152_124),
			("nInt((x^2-4)/(x-2),x,0,4)", 16.0),
			("nInt((x^2-4)/(x-2),x,1,5)", 20.0),
			("nInt(x*ln(abs(x)),x,-1.3,1.3)", 0.0),
			("nInt(1/√(abs(x)),x,-0.25,1)", 3.0),
			("nInt(nInt(1/√(x^2-y^2),y,-x,x),x,0,1)", PI),
			("nInt(5,x,10^6,10^6+2^(-20))", 5.0 / 1_048_576.0),
		] {
			let v = evaluate(&parse(t).expect("valid"), &NoEnvironment, &DisplaySettings::default()).expect(t);
			let v = v.as_num().expect(t).to_f64();
			let near = if t.contains("1/√(1-x") || t.contains("1/√(abs(x)") || t.contains("x^2-y^2") {
				1e-8
			} else {
				2e-13
			};
			let near = near * want.abs().max(1.0);
			assert!((v - want).abs() < near, "{t}: {v}, not {want}");
		}
		for t in [
			"nInt(1/x,x,-1,1)",
			"nInt(1/x,x,-1,2)",
			"nInt(1/x^2,x,-1.4,0.3)",
			"nInt((1-cos(x))/x^3,x,-0.7,2.1)",
			"nInt(1/x,x,0,1)",
			"nInt(1/(x-0.3),x,0,1)",
			"nInt(1/x,x,1,∞)",
			"nInt(tan(x),x,0,π/2)",
			"nInt(√(x),x,-1,1)",
			"nInt(nInt(1/(x+y-1),y,0,1),x,0,1)",
		] {
			assert_eq!(run(t).as_deref(), Ok("undef"), "{t}");
		}
		assert_eq!(run("nInt(a*x,x,0,1)"), Err(EvalError::NeedsCas));
		for (t, want) in [
			("nInt(nInt(abs(x-y),y,0,1),x,0,1)", 1.0 / 3.0),
			("nInt(nInt(√(abs(x-y)),y,0,1),x,0,1)", 8.0 / 15.0),
			("nInt(nInt(when(y<x,1,0),y,0,1),x,0,1)", 0.5),
		] {
			let v = evaluate(&parse(t).expect("valid"), &NoEnvironment, &DisplaySettings::default());
			let v = v.expect(t).as_num().expect(t).to_f64();
			assert!((v - want).abs() < 1e-9, "{t}: {v}, not {want}");
		}
		// The integral that passes the time limit counts, the next one goes to the CAS with a warning.
		#[derive(Default)]
		struct Slow(Cell<u16>);
		impl Environment for Slow {
			fn warn(&self, code: u16) -> bool {
				self.0.set(code);
				true
			}
			fn real(&self, name: &str, _: usize, _: AngleMode) -> Option<RealFunction> {
				let first = std::sync::Once::new();
				let slow = move |v: &[f64]| {
					first.call_once(|| std::thread::sleep(std::time::Duration::from_millis(5)));
					v[0]
				};
				(name == "slow").then(|| std::sync::Arc::new(slow) as RealFunction)
			}
		}
		let (slow, s) = (Slow::default(), DisplaySettings::default());
		let (calls, sampling) = (Cell::new(0), Cell::new(MAX_SAMPLING - 1));
		let mut e = Evaluator {
			env: &slow,
			s: &s,
			force_approx: false,
			approx: true,
			small: Cell::new(false),
			locals: Vec::new(),
			depth: 0,
			calls: &calls,
			sampling: &sampling,
		};
		let entry = parse("nInt(slow(x),x,0,1)").expect("valid");
		let v = e.eval(&entry).expect("a value").as_num().expect("a number").to_f64();
		assert!((v - 0.5).abs() < 1e-9 && slow.0.get() == 0, "{v}");
		assert_eq!(e.eval(&entry), Err(EvalError::NeedsCas));
		assert_eq!(slow.0.get(), QUESTIONABLE);
		struct Named;
		impl Environment for Named {
			fn real(&self, name: &str, args: usize, _: AngleMode) -> Option<RealFunction> {
				(name == "twice" && args == 1).then(|| std::sync::Arc::new(|v: &[f64]| 2.0 * v[0]) as RealFunction)
			}
		}
		let at = |t: &str, x: f64| {
			let f = compile(&parse(t).expect("valid"), "x", &Named, AngleMode::Radian);
			f.map(|f| f.eval(x))
		};
		assert!((at("nInt(t^2,t,0,x)", 1.0).expect("compiles") - 1.0 / 3.0).abs() < 1e-12);
		assert!((at("∫(exp(-t^2),t,0,x)", 1.0).expect("compiles") - 0.746_824_132_812_427).abs() < 1e-12);
		// The bound variable hides x, and the bounds read x.
		assert!((at("nInt(x,x,x,2*x)+x", 2.0).expect("compiles") - 8.0).abs() < 1e-12);
		assert!(at("∫(1/t,t,-1,x)", 1.0).expect("compiles").is_nan());
		assert_eq!(at("Twice(x+1)", 2.0), Ok(6.0));
		assert_eq!(at("twice(x,1)", 2.0), Err(EvalError::NeedsCas));
		// One inside another would stop the window.
		assert_eq!(at("nInt(nInt(t*u,u,0,t),t,0,x)", 1.0), Err(EvalError::NeedsCas));
	}

	/// A graph that calls a function reads the function at its argument, whatever the parameter's name.
	#[test]
	fn a_call_in_a_graph_takes_its_argument() {
		let function = |params: &[&str], body: &str| UserFunction {
			params: params.iter().map(|p| (*p).to_owned()).collect(),
			body: parse(body).expect("valid"),
		};
		let env = Vars(
			HashMap::from([("k".to_owned(), Value::int(7))]),
			HashMap::from([
				("p".to_owned(), function(&["x"], "x^2+1")),
				("q".to_owned(), function(&["t"], "3*t-k")),
				("h".to_owned(), function(&["u", "X"], "u-2*x")),
				("k2".to_owned(), function(&["k"], "k/2")),
			]),
		);
		let p = |x: f64| x * x + 1.0;
		type Case<'a> = (&'a str, &'a dyn Fn(f64) -> f64);
		let cases: [Case; 9] = [
			("p(x-3)", &|x| p(x - 3.0)),
			("p(2*x)", &|x| p(2.0 * x)),
			("p(p(x))", &|x| p(p(x))),
			("p(4)+x", &|x| p(4.0) + x),
			("q(p(x))", &|x| 3.0 * p(x) - 7.0),
			("h(x,1)", &|x| x - 2.0),
			("h(1,x)", &|x| 1.0 - 2.0 * x),
			("h(p(x),p(x+1))", &|x| p(x) - 2.0 * p(x + 1.0)),
			("k2(x)+k", &|x| x / 2.0 + 7.0),
		];
		for var in ["x", "t", "θ"] {
			for (text, want) in &cases {
				let body = parse(&text.replace('x', var)).expect("valid");
				let f = compile(&body, var, &env, AngleMode::Radian).expect("compiles");
				for x in [-2.5, 0.0, 1.0, 3.25] {
					assert_eq!(f.eval(x), want(x), "{text} with {var}={x}");
				}
			}
		}
	}

	/// An argument is worked out once however often its parameter is used: forty calls inside each other with three
	/// uses each would be 3^40 evaluations otherwise.
	#[test]
	fn nested_calls_in_a_graph_are_cheap() {
		let logistic = UserFunction {
			params: vec!["x".into()],
			body: parse("3.5*x*(1-x)+0*x").expect("valid"),
		};
		let env = Vars(HashMap::new(), HashMap::from([("f".to_owned(), logistic)]));
		let body = parse(&("f(".repeat(40) + "x" + &")".repeat(40))).expect("valid");
		let f = compile(&body, "x", &env, AngleMode::Radian).expect("compiles");
		let start = nspire_test::CpuInstant::now();
		for i in 0..100 {
			let x = f64::from(i) / 100.0;
			let want = (0..40).fold(x, |v, _| 3.5 * v * (1.0 - v) + 0.0 * v);
			assert_eq!(f.eval(x), want, "x={x}");
		}
		assert!(start.elapsed().as_secs() < 1, "took {:?}", start.elapsed());
	}

	#[test]
	fn exact_values_have_decimals() {
		let deg = DisplaySettings {
			angle: AngleMode::Degree,
			..DisplaySettings::default()
		};
		let value = |text: &str, s: &DisplaySettings| decimal_value(&parse(text).expect("valid"), s);
		let number = |text: &str, s: &DisplaySettings| match value(text, s) {
			Ok(Value::Number(n)) => n.to_f64(),
			other => panic!("{text}: {other:?}"),
		};
		let rad = DisplaySettings::default();
		assert_eq!(number("1/4", &rad), 0.25);
		assert!((number("√(2)", &rad) - std::f64::consts::SQRT_2).abs() < 1e-13);
		assert!((number("π/6", &rad) - PI / 6.0).abs() < 1e-13);
		assert!((number("sin(1)", &rad) - 1f64.sin()).abs() < 1e-13);
		assert!((number("sin(1)", &deg) - 1f64.to_radians().sin()).abs() < 1e-13);
		assert!(matches!(value("{1/2,√(3),π}", &rad), Ok(Value::List(l)) if l.len() == 3));
		assert_eq!(value("x+1", &rad), Err(EvalError::NeedsCas));
	}

	#[test]
	fn guards_against_huge_work() {
		assert_eq!(run("2^100000"), Err(EvalError::NeedsCas));
		assert_eq!(run("100000!"), Err(EvalError::NeedsCas));
		assert_eq!(run("seq(n,n,1,65535)"), Err(EXHAUSTED));
		assert_eq!(run("0^0"), Err(EvalError::NeedsCas));
	}

	#[test]
	fn long_sums_up_to_parser_height_evaluate_on_small_stack() {
		let handle = std::thread::Builder::new()
			.stack_size(2 << 20)
			.spawn(|| {
				assert_eq!(run(&vec!["1"; 900].join("+")).as_deref(), Ok("900"));
				assert_eq!(
					run(&vec!["1"; crate::parser::MAX_HEIGHT].join("+")).as_deref(),
					Ok("1000")
				);
				let mut tall = MathNode::int(1);
				for _ in 0..crate::parser::MAX_HEIGHT {
					tall = MathNode::binary(BinaryOp::Add, tall, MathNode::int(1));
				}
				assert_eq!(
					evaluate(&tall, &NoEnvironment, &DisplaySettings::default()),
					Err(EvalError::NeedsCas)
				);
			})
			.expect("thread");
		handle.join().expect("no stack overflow");
	}

	/// A recursive function past the depth bound hands over to the CAS within a 2 MiB debug stack (the bound counts
	/// every nested evaluation, so a deeper recursion never reaches the stack's end).
	#[test]
	fn deep_recursion_stops_within_a_small_stack() {
		let handle = std::thread::Builder::new()
			.stack_size(2 << 20)
			.spawn(|| {
				let f = UserFunction {
					params: vec!["n".into()],
					body: parse("when(n<1,0,f(n-1)+1)").expect("valid"),
				};
				let env = Vars(HashMap::new(), HashMap::from([("f".to_string(), f)]));
				let s = DisplaySettings::default();
				assert_eq!(run_with("f(20)", &env, &s).as_deref(), Ok("20"));
				assert_eq!(run_with("f(500)", &env, &s), Err(EvalError::NeedsCas));
			})
			.expect("thread");
		handle.join().expect("no stack overflow");
	}

	/// Functions of 900 terms, each in the next: the graph compiler hands over before a window's stack ends.
	#[test]
	fn tall_functions_stop_within_a_window_stack() {
		let sum = vec!["x"; 900].join("+");
		let functions = (1..=16).map(|i| {
			let first = if i == 1 { "x".into() } else { format!("f{}(x)", i - 1) };
			let body = parse(&format!("{first}+{sum}")).expect("valid");
			let params = vec!["x".into()];
			(format!("f{i}"), UserFunction { params, body })
		});
		let env = Vars(HashMap::new(), functions.collect());
		let run = std::thread::Builder::new().stack_size(24 << 20).spawn(move || {
			let of = |f: &str| compile(&parse(f).expect("valid"), "x", &env, AngleMode::Radian).map(|f| f.eval(1.0));
			assert_eq!(of("f2(x)"), Ok(1801.0));
			assert_eq!(of("f16(x)"), Err(EvalError::NeedsCas));
		});
		run.expect("thread").join().expect("no stack overflow");
	}

	/// A second variable is read at every evaluation, inside a function's argument too.
	#[test]
	fn slots_change_between_evaluations() {
		let g = UserFunction {
			params: vec!["t".into()],
			body: parse("t^2").expect("valid"),
		};
		let env = Vars(HashMap::new(), HashMap::from([("g".to_string(), g)]));
		let y = Slot::default();
		let body = parse("x+g(Y)").expect("valid");
		let f = compile_with(&body, "x", &[("y", y.clone())], &env, AngleMode::Radian).expect("compiles");
		y.set(3.0);
		assert_eq!(f.eval(1.0), 10.0);
		y.set(-2.0);
		assert_eq!(f.eval(1.0), 5.0);
	}

	#[test]
	fn a_graph_works_out_sums_and_products() {
		let vars = Vars(HashMap::from([("n".to_owned(), Value::int(4))]), HashMap::new());
		let f = |text: &str| compile(&parse(text).expect("valid"), "x", &vars, AngleMode::Radian).map(|f| f.eval(2.0));
		for (text, at_2) in [
			("∑(x^k,k,0,n)", 31.0),
			("sum(seq(k*x,k,1,3))", 12.0),
			("sum(seq(k*x,k,1,6,2))", 18.0),
			("product(seq(x+k,k,0,2))", 24.0),
			("∏(k,k,1,n)*x", 48.0),
			("∑(∑(j*k,j,1,2),k,1,3)", 18.0),
			("sum(seq(x,x,1,3))+x", 8.0),
		] {
			assert_eq!(f(text).ok(), Some(at_2), "{text}");
		}
		assert!(f("∑(1/(k-x),k,1,3)").expect("compiles").is_nan());
		// The engine knows a bound that is not a whole number, or depends on x, and a closed form of a long sum.
		for text in [
			"∑(k,k,1,x)",
			"∑(k,k,3,1)",
			"sum(seq(k,k,1,2.5))",
			"∑(k*x,k,1,10^6)",
			"∑(∑(j,j,1,900),k,1,900)",
		] {
			assert_eq!(f(text), Err(EvalError::NeedsCas), "{text}");
		}
	}

	/// A document's functions that each call the next twice, 30 deep (2^30 calls), end at once: neither the
	/// evaluator nor the graph compiler follows them all. Ten deep still computes.
	#[test]
	fn doubling_functions_stop_at_the_call_budget() {
		let doubling = |n: usize| {
			let mut funcs: HashMap<String, UserFunction> = (1..n)
				.map(|i| {
					let body = parse(&format!("a{}(x)+a{}(x)", i + 1, i + 1)).expect("valid");
					(
						format!("a{i}"),
						UserFunction {
							params: vec!["x".into()],
							body,
						},
					)
				})
				.collect();
			let body = parse("x").expect("valid");
			funcs.insert(
				format!("a{n}"),
				UserFunction {
					params: vec!["x".into()],
					body,
				},
			);
			Vars(HashMap::new(), funcs)
		};
		let (small, deep) = (doubling(10), doubling(30));
		let s = DisplaySettings::default();
		assert_eq!(run_with("a1(1)", &small, &s).as_deref(), Ok("512"));
		let start = nspire_test::CpuInstant::now();
		assert_eq!(run_with("a1(1)", &deep, &s), Err(EvalError::NeedsCas));
		let f = compile(&parse("a1(x)").expect("valid"), "x", &deep, AngleMode::Radian);
		assert!(matches!(f, Err(EvalError::NeedsCas)));
		assert!(start.elapsed().as_secs() < 10, "took {:?}", start.elapsed());
		let f = compile(&parse("a1(x)").expect("valid"), "x", &small, AngleMode::Radian).expect("compiles");
		assert_eq!(f.eval(2.0), 1024.0);
	}

	#[test]
	fn the_median_of_a_long_mixed_list_has_an_answer() {
		let numbers = |n: usize, one: &str| -> Vec<String> {
			(0..n)
				.map(|i| {
					if i % 7 == 3 {
						one.to_owned()
					} else {
						(i * 37 % 50).to_string()
					}
				})
				.collect()
		};
		for n in [2, 9, 40, 300] {
			for other in ["\"a\"", "true", "undef"] {
				let all = numbers(n.max(4), other).join(",");
				assert_eq!(run(&format!("median({{{all}}})")), Err(DATA_TYPE), "{n} {other}");
			}
		}
		// Exact numbers closer than 14 digits, beside a decimal that equals all of them.
		let close: Vec<String> = (0..60)
			.map(|i| match i % 3 {
				0 => "1.".to_owned(),
				_ => format!("1+{}/10^20", i * 37 % 60),
			})
			.collect();
		ok(&format!("median({{{}}})", close.join(",")), "1.");
		ok("median({3,1/3,2,5,1/2})", "2");
		ok("median({3,1.5,2,5})", "5/2");
		ok("median({10^400,2,10^−400,3,1})", "2");
		ok("median({−10.^400,2,10.^400})", "2");
	}

	#[test]
	fn whole_numbers_add_and_multiply_as_fractions_do() {
		let numbers: Vec<BigRational> = [(0, 1), (1, 1), (-7, 1), (i64::MAX, 1), (1, 3), (-9, 4), (3, 4), (9, 4)]
			.map(|(n, d)| BigRational::new(n.into(), d.into()))
			.into();
		for x in &numbers {
			for y in &numbers {
				assert_eq!(plus(x, y), x + y);
				assert_eq!(times(x, y), x * y);
			}
		}
	}
}
