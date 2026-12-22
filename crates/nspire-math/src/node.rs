//! The expression tree shared by every codec.

use num_bigint::BigUint;
use num_traits::Zero;

/// One TI-Nspire expression, statement or stored value.
///
/// The tree is semantic: grouping parentheses are not nodes, and the printers insert them where TI does. Most
/// 2D templates are calls with a reserved name (see [`Template`] for a typed view): `√(x)` is `Call { name: "√" }`,
/// `∫(f,x,a,b)` is `Call { name: "∫" }`, `abs(x)` and `root(x,n)` are ordinary calls that the layout draws as bars
/// and radicals. Fractions and powers are [`BinaryOp::Div`] and [`BinaryOp::Pow`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MathNode {
	/// A number literal (never negative: negation is [`PrefixOp::Neg`]).
	Number(Number),
	/// A name: variable, function, `stat.RegEqn`, `lib\fn`, `z_`, `y'`, TI's arbitrary constants `\u{F041}1`.
	Symbol(String),
	/// A built-in constant or keyword value.
	Constant(Constant),
	/// A string literal, without the quotes.
	Str(String),
	/// A unit or physical constant, without the leading underscore: `_km` is `Unit("km")`.
	Unit(String),
	/// The empty (void) element `_`.
	Void,
	/// An omitted optional argument, as in `amortTbl(12,60,10,5000,,12,12)`. Only meaningful inside a call.
	Missing,
	/// `{a,b,c}`.
	List(Vec<MathNode>),
	/// `[[a,b][c,d]]`, rows of cells. A row vector `[a,b]` is a one-row matrix.
	Matrix(Vec<Vec<MathNode>>),
	/// `name(args)`, including the template calls `√`, `∫`, `∑`, `∏`, and the derivative [`DERIVATIVE`].
	Call {
		/// Function name as written (case kept).
		name: String,
		/// Arguments; [`MathNode::Missing`] marks an omitted one.
		args: Vec<MathNode>,
	},
	/// Subscript `base[i]` or `base[i,j]`.
	Index {
		/// The indexed expression.
		base: Box<MathNode>,
		/// One or two indices.
		indices: Vec<MathNode>,
	},
	/// A prefix operator.
	Prefix {
		/// Which operator.
		op: PrefixOp,
		/// Operand.
		arg: Box<MathNode>,
	},
	/// A postfix operator.
	Postfix {
		/// Which operator.
		op: PostfixOp,
		/// Operand.
		arg: Box<MathNode>,
	},
	/// An infix operator, including statements `→`, `:=` and the conversion `▶`.
	Binary {
		/// Which operator.
		op: BinaryOp,
		/// Left operand.
		lhs: Box<MathNode>,
		/// Right operand (for [`BinaryOp::Convert`], the target such as `Rect`, `approxFraction(5.E-14)` or `_ft`).
		rhs: Box<MathNode>,
	},
	/// A degrees-minutes-seconds literal `30°15'10.5''` (at least minutes or seconds present; `"` also read).
	Dms {
		/// Degrees.
		degrees: Number,
		/// Minutes.
		minutes: Option<Number>,
		/// Seconds.
		seconds: Option<Number>,
	},
	/// `Define [LibPub|LibPriv] target=body`.
	Define {
		/// Library access of the definition.
		access: Option<LibraryAccess>,
		/// The name or function header, e.g. `f(x,y)`.
		target: Box<MathNode>,
		/// The value: an expression or a [`MathNode::Block`].
		body: Box<MathNode>,
	},
	/// A TI-Basic `Func … EndFunc` or `Prgm … EndPrgm` body.
	///
	/// The statements between the keywords are kept as source lines (indentation included): TI-Basic parsing
	/// belongs to the interpreter, which can parse each line with [`crate::parse`].
	Block {
		/// `Func` or `Prgm`.
		kind: BlockKind,
		/// The statements between the opening and closing keyword.
		lines: Vec<String>,
	},
	/// A command statement without parentheses: `DelVar a,b`, `ClearAZ`, `SortA l1,l2`, `Disp x`.
	Command {
		/// Command name as written (case kept).
		name: String,
		/// Comma-separated arguments.
		args: Vec<MathNode>,
	},
	/// Statements chained with `:` (or entered on separate lines).
	Statements(Vec<MathNode>),
}

/// Name of the derivative template call: TI writes `d(f,x)` with the private-use italic d.
pub const DERIVATIVE: &str = "\u{F008}";
/// Name of the square-root template call.
pub const SQRT: &str = "√";
/// Name of the integral template call.
pub const INTEGRAL: &str = "∫";
/// Name of the sum template call (`∑(expr,k,a,b)`).
pub const SUM: &str = "∑";
/// Name of the product template call (`∏(expr,k,a,b)`).
pub const PRODUCT: &str = "∏";

/// A number literal as written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Number {
	/// An exact integer in decimal notation.
	Integer(BigUint),
	/// An approximate number: it was written with a decimal point or an exponent.
	Float(Decimal),
	/// An exact integer written in binary (`0b101`) or hexadecimal (`0hFF`).
	Based {
		/// 2 or 16.
		radix: Radix,
		/// The value.
		value: BigUint,
	},
}

/// Base of a [`Number::Based`] literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Radix {
	/// `0b…`
	Binary,
	/// `0h…`
	Hex,
}

/// An approximate decimal number: `digits × 10^exponent`, written in fixed or E notation.
///
/// Values are kept as decimal digits, as TI does (14 significant digits in its own results), so printing never
/// invents or loses digits. Construct with [`Decimal::new`] to get the normal form.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Decimal {
	/// Significant digits with no leading or trailing zeros; zero is `0` with `exponent` 0.
	pub digits: BigUint,
	/// Power of ten applied to `digits`.
	pub exponent: i64,
	/// `Some(k)` prints as `m.mmmᴇk` (scientific or engineering), `None` in fixed notation.
	pub e_notation: Option<i64>,
}

impl Decimal {
	/// `digits × 10^exponent` in normal form, fixed notation.
	pub fn new(digits: BigUint, exponent: i64) -> Self {
		Self::normalized(digits, exponent, None)
	}

	/// `digits × 10^exponent` printed as `mantissa ᴇ e_exponent`.
	pub fn with_e_notation(digits: BigUint, exponent: i64, e_exponent: i64) -> Self {
		Self::normalized(digits, exponent, Some(e_exponent))
	}

	fn normalized(mut digits: BigUint, mut exponent: i64, e_notation: Option<i64>) -> Self {
		let ten = BigUint::from(10u32);
		if digits.is_zero() {
			return Decimal {
				digits,
				exponent: 0,
				e_notation,
			};
		}
		while (&digits % &ten).is_zero() {
			digits /= &ten;
			exponent += 1;
		}
		Decimal {
			digits,
			exponent,
			e_notation,
		}
	}

	/// The value as the nearest `f64`.
	pub fn to_f64(&self) -> f64 {
		let text = format!("{}e{}", self.digits, self.exponent);
		text.parse().unwrap_or(f64::NAN)
	}

	/// Whether the value is zero.
	pub fn is_zero(&self) -> bool {
		self.digits.is_zero()
	}
}

/// A built-in constant or keyword value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Constant {
	/// `π`
	Pi,
	/// Euler's number, TI's `\u{F03F}` (typed `@e`); a plain `e` is a variable.
	E,
	/// The imaginary unit, TI's `\u{F02F}` (typed `@i`); a plain `i` is a variable.
	I,
	/// `∞`
	Infinity,
	/// `undef`
	Undef,
	/// `true`
	True,
	/// `false`
	False,
}

/// A prefix operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrefixOp {
	/// Negation, TI's `−` (U+2212); `-` in prefix position is read as negation too.
	Neg,
	/// `±`, as in TI's result `±1` for `sign(0)`.
	PlusMinus,
	/// `not`
	Not,
	/// Indirection `#`.
	Indirection,
	/// `∠θ`, a polar component inside a vector `[r,∠θ]`.
	Angle,
}

/// A postfix operator (TI's level-4 post operators).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostfixOp {
	/// `!`
	Factorial,
	/// `%`
	Percent,
	/// `°`
	Degree,
	/// Radian mark `\u{F001}` (typed `@r`).
	Radian,
	/// Gradian mark `\u{F040}` (typed `@g`).
	Gradian,
	/// Transpose `\u{F002}` (typed `@t`).
	Transpose,
	/// Prime `'` on anything but a plain name (`y'` is the name `y'`).
	Prime,
}

/// An infix operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOp {
	/// `+`
	Add,
	/// `-`
	Sub,
	/// `*`, also implied multiplication.
	Mul,
	/// `/`, the fraction template.
	Div,
	/// `^`, the exponent template.
	Pow,
	/// `.+`
	DotAdd,
	/// `.-`
	DotSub,
	/// `.*`
	DotMul,
	/// `./`
	DotDiv,
	/// `.^`
	DotPow,
	/// `&` (string or list append).
	Concat,
	/// `=`
	Eq,
	/// `≠`
	Ne,
	/// `<`
	Lt,
	/// `≤`
	Le,
	/// `>`
	Gt,
	/// `≥`
	Ge,
	/// `r∠θ` (polar complex).
	Angle,
	/// `and`
	And,
	/// `or`
	Or,
	/// `xor`
	Xor,
	/// `nor`
	Nor,
	/// `nand`
	Nand,
	/// `⇒`
	Implies,
	/// `⇔`
	Iff,
	/// `|` (with / constraint).
	With,
	/// `▶` conversion; the right operand is the target.
	Convert,
	/// `→` store.
	Store,
	/// `:=` assign.
	Assign,
}

/// Library access of a definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LibraryAccess {
	/// `LibPub`: listed in the Catalog.
	Public,
	/// `LibPriv`: usable through the library but hidden.
	Private,
}

/// Kind of a TI-Basic block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockKind {
	/// `Func … EndFunc`
	Func,
	/// `Prgm … EndPrgm`
	Prgm,
}

/// Binding strength of an operator, TI's EOS levels turned upside down (higher binds tighter).
///
/// TI's order (reference guide p. 257): parentheses, indirection, function calls, post operators, `^`,
/// negation, `&`, `* /`, `+ -`, relations, `not`, `and`, `or`, `xor nor nand`, `⇒`, `⇔`, `|`, `→`. Where TI
/// is silent we place `∠` between `+` and the relations, `▶` between `|` and `→`, and `:=` last.
pub mod prec {
	/// `:=`
	pub const ASSIGN: u8 = 1;
	/// `→`
	pub const STORE: u8 = 2;
	/// `▶`
	pub const CONVERT: u8 = 3;
	/// `|`
	pub const WITH: u8 = 4;
	/// `⇔`
	pub const IFF: u8 = 5;
	/// `⇒`
	pub const IMPLIES: u8 = 6;
	/// `xor nor nand`
	pub const XOR: u8 = 7;
	/// `or`
	pub const OR: u8 = 8;
	/// `and`
	pub const AND: u8 = 9;
	/// `not`
	pub const NOT: u8 = 10;
	/// `= ≠ < ≤ > ≥`
	pub const RELATION: u8 = 11;
	/// `∠`
	pub const ANGLE: u8 = 12;
	/// `+ - .+ .-`
	pub const ADD: u8 = 13;
	/// `* / .* ./`
	pub const MUL: u8 = 14;
	/// `&`
	pub const CONCAT: u8 = 15;
	/// Negation.
	pub const NEG: u8 = 16;
	/// `^ .^`
	pub const POW: u8 = 17;
	/// Post operators and subscripts.
	pub const POSTFIX: u8 = 18;
	/// Indirection `#`.
	pub const INDIRECTION: u8 = 19;
	/// Atoms, calls and bracketed forms.
	pub const ATOM: u8 = 20;
}

impl BinaryOp {
	/// Binding strength ([`prec`]).
	pub fn precedence(self) -> u8 {
		use BinaryOp::*;
		match self {
			Add | Sub | DotAdd | DotSub => prec::ADD,
			Mul | Div | DotMul | DotDiv => prec::MUL,
			Pow | DotPow => prec::POW,
			Concat => prec::CONCAT,
			Eq | Ne | Lt | Le | Gt | Ge => prec::RELATION,
			Angle => prec::ANGLE,
			And => prec::AND,
			Or => prec::OR,
			Xor | Nor | Nand => prec::XOR,
			Implies => prec::IMPLIES,
			Iff => prec::IFF,
			With => prec::WITH,
			Convert => prec::CONVERT,
			Store => prec::STORE,
			Assign => prec::ASSIGN,
		}
	}

	/// Whether `a op b op c` groups as `a op (b op c)`.
	pub fn is_right_associative(self) -> bool {
		matches!(self, BinaryOp::Pow | BinaryOp::DotPow | BinaryOp::Assign)
	}
}

impl PrefixOp {
	/// Binding strength ([`prec`]).
	pub fn precedence(self) -> u8 {
		match self {
			PrefixOp::Neg | PrefixOp::PlusMinus => prec::NEG,
			PrefixOp::Not => prec::NOT,
			PrefixOp::Indirection => prec::INDIRECTION,
			PrefixOp::Angle => prec::ANGLE,
		}
	}
}

impl MathNode {
	/// Binding strength of the node's outermost operator ([`prec`]).
	pub fn precedence(&self) -> u8 {
		match self {
			MathNode::Prefix { op, .. } => op.precedence(),
			MathNode::Postfix { .. } | MathNode::Index { .. } => prec::POSTFIX,
			// Printed in brackets of its own: (5 ∠ 30).
			MathNode::Binary {
				op: BinaryOp::Angle, ..
			} => prec::ATOM,
			MathNode::Binary { op, .. } => op.precedence(),
			MathNode::Define { .. } | MathNode::Command { .. } | MathNode::Statements(_) | MathNode::Block { .. } => 0,
			_ => prec::ATOM,
		}
	}

	/// An integer literal.
	pub fn int(value: u64) -> Self {
		MathNode::Number(Number::Integer(BigUint::from(value)))
	}

	/// A name.
	pub fn sym(name: &str) -> Self {
		MathNode::Symbol(name.to_owned())
	}

	/// A call.
	pub fn call(name: &str, args: Vec<MathNode>) -> Self {
		MathNode::Call {
			name: name.to_owned(),
			args,
		}
	}

	/// `lhs op rhs`.
	pub fn binary(op: BinaryOp, lhs: MathNode, rhs: MathNode) -> Self {
		MathNode::Binary {
			op,
			lhs: Box::new(lhs),
			rhs: Box::new(rhs),
		}
	}

	/// `op arg`.
	pub fn prefix(op: PrefixOp, arg: MathNode) -> Self {
		MathNode::Prefix { op, arg: Box::new(arg) }
	}

	/// `arg op`.
	pub fn postfix(op: PostfixOp, arg: MathNode) -> Self {
		MathNode::Postfix { op, arg: Box::new(arg) }
	}

	/// Negation `−arg`.
	pub fn negate(arg: MathNode) -> Self {
		MathNode::prefix(PrefixOp::Neg, arg)
	}

	/// A typed view of the node when it is one of TI's 2D templates.
	pub fn template(&self) -> Option<Template<'_>> {
		match self {
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} => Some(Template::Fraction {
				numerator: lhs,
				denominator: rhs,
			}),
			MathNode::Binary {
				op: BinaryOp::Pow,
				lhs,
				rhs,
			} => match lhs.as_ref() {
				MathNode::Constant(Constant::E) => Some(Template::Exp(rhs)),
				_ => Some(Template::Power {
					base: lhs,
					exponent: rhs,
				}),
			},
			MathNode::Matrix(rows) => Some(Template::Matrix(rows)),
			MathNode::Dms {
				degrees,
				minutes,
				seconds,
			} => Some(Template::Dms {
				degrees,
				minutes: minutes.as_ref(),
				seconds: seconds.as_ref(),
			}),
			MathNode::Call { name, args } => call_template(name, args),
			_ => None,
		}
	}
}

fn call_template<'a>(name: &str, args: &'a [MathNode]) -> Option<Template<'a>> {
	let arg = |i: usize| args.get(i).filter(|a| **a != MathNode::Missing);
	let lower = name.to_ascii_lowercase();
	Some(match (lower.as_str(), args.len()) {
		(SQRT, 1) => Template::Sqrt(&args[0]),
		("root", 2) => Template::NthRoot {
			radicand: &args[0],
			index: &args[1],
		},
		("abs", 1) => Template::Abs(&args[0]),
		("log", 1 | 2) => Template::Log {
			argument: &args[0],
			base: arg(1),
		},
		("piecewise", n) if n >= 1 => Template::Piecewise(args),
		("system", n) if n >= 1 => Template::System(args),
		(SUM | PRODUCT, 4) => {
			let parts = (&args[0], &args[1], &args[2], &args[3]);
			if name == SUM {
				Template::Sum {
					body: parts.0,
					variable: parts.1,
					lower: parts.2,
					upper: parts.3,
				}
			} else {
				Template::Product {
					body: parts.0,
					variable: parts.1,
					lower: parts.2,
					upper: parts.3,
				}
			}
		}
		(DERIVATIVE, 2 | 3) => Template::Derivative {
			body: &args[0],
			variable: &args[1],
			order: arg(2),
		},
		(INTEGRAL, 2) => Template::Integral {
			body: &args[0],
			variable: &args[1],
			bounds: None,
		},
		(INTEGRAL, 4) => Template::Integral {
			body: &args[0],
			variable: &args[1],
			bounds: Some((&args[2], &args[3])),
		},
		("limit", 3 | 4) => Template::Limit {
			body: &args[0],
			variable: &args[1],
			point: &args[2],
			direction: arg(3),
		},
		_ => return None,
	})
}

/// A typed view of one of TI's 2D templates ([`MathNode::template`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template<'a> {
	/// `a/b`
	Fraction {
		/// Numerator.
		numerator: &'a MathNode,
		/// Denominator.
		denominator: &'a MathNode,
	},
	/// `a^b`
	Power {
		/// Base.
		base: &'a MathNode,
		/// Exponent.
		exponent: &'a MathNode,
	},
	/// `ℯ^x`
	Exp(&'a MathNode),
	/// `√(x)`
	Sqrt(&'a MathNode),
	/// `root(x,n)`
	NthRoot {
		/// Radicand.
		radicand: &'a MathNode,
		/// Index.
		index: &'a MathNode,
	},
	/// `log(x[,b])`
	Log {
		/// Argument.
		argument: &'a MathNode,
		/// Base, 10 when absent.
		base: Option<&'a MathNode>,
	},
	/// `abs(x)`, drawn `|x|`.
	Abs(&'a MathNode),
	/// `piecewise(e1,c1,e2,c2,…)`
	Piecewise(&'a [MathNode]),
	/// `system(eq1,eq2,…)`
	System(&'a [MathNode]),
	/// `[[…][…]]`
	Matrix(&'a [Vec<MathNode>]),
	/// `∑(body,k,a,b)`
	Sum {
		/// Summand.
		body: &'a MathNode,
		/// Index variable.
		variable: &'a MathNode,
		/// Lower bound.
		lower: &'a MathNode,
		/// Upper bound.
		upper: &'a MathNode,
	},
	/// `∏(body,k,a,b)`
	Product {
		/// Factor.
		body: &'a MathNode,
		/// Index variable.
		variable: &'a MathNode,
		/// Lower bound.
		lower: &'a MathNode,
		/// Upper bound.
		upper: &'a MathNode,
	},
	/// `d(body,x[,n])`
	Derivative {
		/// Differentiated expression.
		body: &'a MathNode,
		/// Variable.
		variable: &'a MathNode,
		/// Order, 1 when absent.
		order: Option<&'a MathNode>,
	},
	/// `∫(body,x[,a,b])`
	Integral {
		/// Integrand.
		body: &'a MathNode,
		/// Variable.
		variable: &'a MathNode,
		/// Lower and upper bound of a definite integral.
		bounds: Option<(&'a MathNode, &'a MathNode)>,
	},
	/// `limit(body,x,a[,dir])`
	Limit {
		/// Expression.
		body: &'a MathNode,
		/// Variable.
		variable: &'a MathNode,
		/// Point approached.
		point: &'a MathNode,
		/// Direction: positive from the right, negative from the left.
		direction: Option<&'a MathNode>,
	},
	/// `d°m's"`
	Dms {
		/// Degrees.
		degrees: &'a Number,
		/// Minutes.
		minutes: Option<&'a Number>,
		/// Seconds.
		seconds: Option<&'a Number>,
	},
}
