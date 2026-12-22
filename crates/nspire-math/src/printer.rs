//! [`MathNode`] → TI linear text.
//!
//! [`Notation::Ti`] is the form TI writes into documents (`sp:entr`, `sp:disp`, `sym` values), with TI's own
//! parenthesisation: `b^3/3-a^3/3`, `1/(tan(1))`, `1/(3.)`, `(ln(x))^2`, `(1.10517)^t`, `x^(3/4)`, `x=−√(2)`.
//! [`Notation::Plain`] is the same text spelled the way people type it (`-` for negation, `@i`, `@e`, `E`).

use crate::chars::{ARB_INT, ARB_REAL, EE, EULER, GRADIAN, IMAG, INVERSE, NEGATE, RADIAN, TRANSPOSE};
use crate::node::{
	BinaryOp, BlockKind, Constant, DERIVATIVE, Decimal, LibraryAccess, MathNode, Number, PRODUCT, PostfixOp, PrefixOp,
	Radix, SUM, prec,
};
use std::fmt::{self, Write};

/// Character set of the printed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Notation {
	/// TI's document form: U+2212 negation, private-use characters for 𝒊, ℯ, ᴇ, ᵀ, ʳ, ᵍ, `⁻¹`, the derivative.
	#[default]
	Ti,
	/// Keyboard form: `-` negation, `@i`, `@e`, `E`, `@t`, `@r`, `@g`, `⁻¹`, `d(`, `Σ(`, `Π(`, row vectors `[a,b]`.
	Plain,
}

/// How to print.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrintOptions {
	/// Character set.
	pub notation: Notation,
	/// Parenthesise every numerator and denominator that is not a single number or name, as in `(b^3)/3`
	/// (the convention of the reference-guide transcriptions).
	pub explicit_fractions: bool,
}

/// TI's linear text for a node (document form).
pub fn to_linear(node: &MathNode) -> String {
	to_linear_with(node, &PrintOptions::default())
}

/// Linear text for a node with explicit options.
pub fn to_linear_with(node: &MathNode, options: &PrintOptions) -> String {
	let mut out = String::new();
	Printer {
		out: &mut out,
		o: options,
	}
	.node(node);
	out
}

impl fmt::Display for MathNode {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&to_linear(self))
	}
}

/// A number literal as TI writes it (`12`, `0.5`, `1.ᴇ20`, `0hFF`).
pub fn number_to_linear(n: &Number, notation: Notation) -> String {
	let mut out = String::new();
	let o = PrintOptions {
		notation,
		explicit_fractions: false,
	};
	Printer { out: &mut out, o: &o }.number(n);
	out
}

/// Digits of `digits × 10^exponent` in fixed notation with TI's trailing point for whole numbers (`5000.`).
pub(crate) fn fixed_digits(digits: &str, exponent: i64) -> String {
	if digits == "0" {
		return format!("0.{}", "0".repeat(exponent.min(0).unsigned_abs() as usize));
	}
	if exponent >= 0 {
		let mut s = String::with_capacity(digits.len() + exponent as usize + 1);
		s.push_str(digits);
		s.extend(std::iter::repeat_n('0', exponent as usize));
		s.push('.');
		return s;
	}
	let k = exponent.unsigned_abs() as usize;
	if digits.len() > k {
		let (int, frac) = digits.split_at(digits.len() - k);
		format!("{int}.{frac}")
	} else {
		format!("0.{}{digits}", "0".repeat(k - digits.len()))
	}
}

/// What a piece of printed text is, for sinks that style it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextKind {
	Number,
	Variable,
	Function,
	Constant,
	Operator,
}

/// Where the printer writes: linear text, an r2dtotree row, or a 2D layout.
pub(crate) trait Sink {
	/// Append text.
	fn text(&mut self, s: &str);
	/// Append a name, number or operator.
	fn styled(&mut self, s: &str, _kind: TextKind) {
		self.text(s);
	}
	/// Append a bracket.
	fn paren(&mut self, open: bool);
	/// Draw `n` as a 2D template; `false` when this sink has no template for it.
	fn template(&mut self, _n: &MathNode, _o: &PrintOptions) -> bool {
		false
	}
	/// Draw `^exponent` as an exponent template after its base; `false` for linear output.
	fn power(&mut self, _exponent: &MathNode, _o: &PrintOptions) -> bool {
		false
	}
	/// Fractions are self-contained templates that never need brackets as operands.
	fn atomic_fractions(&self) -> bool {
		false
	}
}

impl Sink for String {
	fn text(&mut self, s: &str) {
		self.push_str(s);
	}

	fn paren(&mut self, open: bool) {
		self.push(if open { '(' } else { ')' });
	}
}

pub(crate) struct Printer<'a, S: Sink> {
	pub out: &'a mut S,
	pub o: &'a PrintOptions,
}

impl<S: Sink> Printer<'_, S> {
	fn ti(&self) -> bool {
		self.o.notation == Notation::Ti
	}

	fn push(&mut self, s: &str) {
		self.out.text(s);
	}

	fn ch(&mut self, c: char) {
		let mut buf = [0u8; 4];
		self.out.text(c.encode_utf8(&mut buf));
	}

	fn minus(&self) -> char {
		if self.ti() { NEGATE } else { '-' }
	}

	pub(crate) fn node(&mut self, n: &MathNode) {
		if self.out.template(n, self.o) {
			return;
		}
		match n {
			MathNode::Number(num) => self.number(num),
			MathNode::Symbol(s) => self.name(s, TextKind::Variable),
			MathNode::Constant(c) => self.constant(*c),
			MathNode::Str(s) => {
				self.ch('"');
				// A document cannot hold most control characters (the value of `char(12)`): each prints as U+FFFD.
				let s: String = s.chars().map(|c| if xml_char(c) { c } else { '\u{FFFD}' }).collect();
				self.push(&s.replace('"', "\"\""));
				self.ch('"');
			}
			MathNode::Unit(u) => {
				self.ch('_');
				self.push(u);
			}
			MathNode::Void => self.ch('_'),
			MathNode::Missing => {}
			MathNode::List(items) => {
				self.ch('{');
				self.list(items);
				self.ch('}');
			}
			MathNode::Matrix(rows) => {
				// The row-vector shorthand `[a,b]` would be misread when the row starts with `[`.
				let shorthand = !self.ti()
					&& rows.len() == 1
					&& !rows[0]
						.first()
						.is_some_and(|c| to_linear_with(c, self.o).starts_with('['));
				if shorthand {
					self.ch('[');
					self.list(&rows[0]);
					self.ch(']');
					return;
				}
				self.ch('[');
				for row in rows {
					self.ch('[');
					self.list(row);
					self.ch(']');
				}
				self.ch(']');
			}
			MathNode::Call { name, args } => {
				self.call_name(name);
				self.out.paren(true);
				self.list(args);
				self.out.paren(false);
			}
			MathNode::Index { base, indices } => {
				let wrap = base.precedence() < prec::POSTFIX || matches!(**base, MathNode::Number(_));
				self.wrapped(base, wrap);
				self.ch('[');
				self.list(indices);
				self.ch(']');
			}
			MathNode::Prefix { op, arg } => self.prefix(*op, arg),
			MathNode::Postfix { op, arg } => self.postfix(*op, arg),
			MathNode::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs),
			MathNode::Dms {
				degrees,
				minutes,
				seconds,
			} => {
				self.number(degrees);
				self.ch('°');
				if let Some(m) = minutes {
					self.number(m);
					self.ch('\'');
				}
				if let Some(s) = seconds {
					self.number(s);
					// TI's own form: `"` would start a string in a stored entry.
					self.push("''");
				}
			}
			MathNode::Define { access, target, body } => {
				self.push("Define ");
				match access {
					Some(LibraryAccess::Public) => self.push("LibPub "),
					Some(LibraryAccess::Private) => self.push("LibPriv "),
					None => {}
				}
				self.node(target);
				self.ch('=');
				if matches!(**body, MathNode::Block { .. }) && self.ti() {
					// As in `pe:laststoredexpr`: a line feed before the block.
					self.ch('\n');
				}
				let wrap = body.precedence() < prec::CONVERT && !matches!(**body, MathNode::Block { .. });
				self.wrapped(body, wrap);
			}
			MathNode::Block { kind, lines } => {
				let (open, close) = match kind {
					BlockKind::Func => ("Func", "EndFunc"),
					BlockKind::Prgm => ("Prgm", "EndPrgm"),
				};
				let sep = if self.ti() { "\r:" } else { "\n" };
				self.push(open);
				for line in lines {
					self.push(sep);
					self.push(line);
				}
				self.push(sep);
				self.push(close);
			}
			MathNode::Command { name, args } => {
				self.push(name);
				if !args.is_empty() {
					self.ch(' ');
					for (i, a) in args.iter().enumerate() {
						if i > 0 {
							self.ch(',');
						}
						self.wrapped(a, a.precedence() < prec::STORE);
					}
				}
			}
			MathNode::Statements(items) => {
				for (i, s) in items.iter().enumerate() {
					if i > 0 {
						self.ch(':');
					}
					self.node(s);
				}
			}
		}
	}

	pub(crate) fn list(&mut self, items: &[MathNode]) {
		for (i, item) in items.iter().enumerate() {
			if i > 0 {
				self.ch(',');
			}
			// Items parse at the lowest level, so only statements need brackets.
			self.wrapped(item, item.precedence() == 0);
		}
	}

	fn wrapped(&mut self, n: &MathNode, wrap: bool) {
		if wrap {
			self.out.paren(true);
			self.node(n);
			self.out.paren(false);
		} else {
			self.node(n);
		}
	}

	fn number(&mut self, n: &Number) {
		let text = match n {
			Number::Integer(v) => v.to_string(),
			Number::Based { radix, value } => match radix {
				Radix::Binary => format!("0b{value:b}"),
				Radix::Hex => format!("0h{value:X}"),
			},
			Number::Float(d) => self.decimal(d),
		};
		self.out.styled(&text, TextKind::Number);
	}

	fn decimal(&self, d: &Decimal) -> String {
		let digits = d.digits.to_string();
		match d.e_notation {
			None => fixed_digits(&digits, d.exponent),
			Some(k) => {
				let mut s = fixed_digits(&digits, d.exponent - k);
				s.push(if self.ti() { EE } else { 'E' });
				if k < 0 {
					s.push(self.minus());
				}
				let _ = write!(s, "{}", k.unsigned_abs());
				s
			}
		}
	}

	fn name(&mut self, s: &str, kind: TextKind) {
		if self.ti() {
			self.out.styled(s, kind);
			return;
		}
		let mut text = String::with_capacity(s.len());
		for c in s.chars() {
			match c {
				INVERSE => text.push_str("⁻¹"),
				ARB_REAL => text.push_str("@c"),
				ARB_INT => text.push_str("@n"),
				_ => text.push(c),
			}
		}
		self.out.styled(&text, kind);
	}

	fn call_name(&mut self, name: &str) {
		if !self.ti() {
			let plain = match name {
				SUM => "Σ",
				PRODUCT => "Π",
				DERIVATIVE => "d",
				_ => return self.name(name, TextKind::Function),
			};
			return self.out.styled(plain, TextKind::Function);
		}
		self.name(name, TextKind::Function);
	}

	fn constant(&mut self, c: Constant) {
		let ti = self.ti();
		let mut buf = [0u8; 4];
		let text = match c {
			Constant::Pi => "π",
			Constant::E if ti => EULER.encode_utf8(&mut buf),
			Constant::E => "@e",
			Constant::I if ti => IMAG.encode_utf8(&mut buf),
			Constant::I => "@i",
			Constant::Infinity => "∞",
			Constant::Undef => "undef",
			Constant::True => "true",
			Constant::False => "false",
		};
		self.out.styled(text, TextKind::Constant);
	}

	fn prefix(&mut self, op: PrefixOp, arg: &MathNode) {
		let (mark, level) = match op {
			PrefixOp::Neg => (if self.ti() { "\u{2212}" } else { "-" }, prec::NEG),
			PrefixOp::PlusMinus => ("±", prec::NEG),
			PrefixOp::Not => ("not ", prec::NOT),
			PrefixOp::Indirection => ("#", prec::INDIRECTION),
			PrefixOp::Angle => ("∠", prec::ANGLE + 1),
		};
		self.push(mark);
		let wrap = arg.precedence() < level && !(self.out.atomic_fractions() && is_fraction(arg));
		self.wrapped(arg, wrap);
	}

	fn postfix(&mut self, op: PostfixOp, arg: &MathNode) {
		// A prime straight after a name or word would join it (`y'` is a name).
		let wordlike = op == PostfixOp::Prime
			&& to_linear_with(arg, self.o)
				.chars()
				.last()
				.is_some_and(|c| crate::chars::is_name_char(c) || matches!(c, '\'' | '¹'));
		let wrap = arg.precedence() < prec::POSTFIX
			|| wordlike
			|| matches!(arg, MathNode::Dms { .. })
			// TI shows `(1.66667)ᵍ` and `(0.02618)ʳ`, but `1.5°`.
			|| (matches!(op, PostfixOp::Radian | PostfixOp::Gradian) && matches!(arg, MathNode::Number(Number::Float(_))));
		self.wrapped(arg, wrap);
		let ti = self.ti();
		match op {
			PostfixOp::Factorial => self.ch('!'),
			PostfixOp::Percent => self.ch('%'),
			PostfixOp::Degree => self.ch('°'),
			PostfixOp::Prime => self.ch('\''),
			PostfixOp::Radian if ti => self.ch(RADIAN),
			PostfixOp::Gradian if ti => self.ch(GRADIAN),
			PostfixOp::Transpose if ti => self.ch(TRANSPOSE),
			PostfixOp::Radian => self.push("@r"),
			PostfixOp::Gradian => self.push("@g"),
			PostfixOp::Transpose => self.push("@t"),
		}
	}

	fn binary(&mut self, op: BinaryOp, lhs: &MathNode, rhs: &MathNode) {
		let (mut wrap_l, mut wrap_r) = operand_brackets(op, lhs, rhs, self.o);
		let polar = op == BinaryOp::Angle;
		if polar {
			self.push("(");
		}
		if self.out.atomic_fractions() {
			wrap_l &= !is_fraction(lhs) || matches!(op, BinaryOp::Pow | BinaryOp::DotPow);
			wrap_r &= !is_fraction(rhs);
		}
		self.wrapped(lhs, wrap_l);
		if matches!(op, BinaryOp::Pow) && self.out.power(rhs, self.o) {
			return;
		}
		self.out.styled(op_text(op), TextKind::Operator);
		self.wrapped(rhs, wrap_r);
		if polar {
			self.push(")");
		}
	}
}

/// Whether the left and right operand of `op` need brackets in linear text.
pub(crate) fn operand_brackets(op: BinaryOp, lhs: &MathNode, rhs: &MathNode, o: &PrintOptions) -> (bool, bool) {
	let p = op.precedence();
	let right = op.is_right_associative();
	let mut wrap_l = if right {
		lhs.precedence() <= p
	} else {
		lhs.precedence() < p
	};
	let mut wrap_r = if right {
		rhs.precedence() < p
	} else {
		rhs.precedence() <= p
	};
	match op {
		BinaryOp::Pow | BinaryOp::DotPow => {
			wrap_l |=
				tight_base(lhs) || (o.explicit_fractions && matches!(lhs, MathNode::Binary { op: BinaryOp::Div, .. }));
			wrap_r = !simple_exponent(rhs);
		}
		BinaryOp::Div | BinaryOp::DotDiv => {
			if o.explicit_fractions {
				wrap_l = !atomic(lhs) && !matches!(lhs, MathNode::List(_) | MathNode::Matrix(_));
				wrap_r = !atomic(rhs);
			} else {
				wrap_r |= !bare_denominator(rhs);
			}
		}
		BinaryOp::Convert if product_of_units(rhs) => wrap_r = false,
		BinaryOp::Store | BinaryOp::Convert => wrap_r = rhs.precedence() < prec::POSTFIX,
		_ => {}
	}
	(wrap_l, wrap_r)
}

/// Whether the parser reads all of `n` as the target after `▶`: a product that starts with a unit (`_m/_s^2`).
pub(crate) fn product_of_units(mut n: &MathNode) -> bool {
	while let MathNode::Binary {
		op: BinaryOp::Mul | BinaryOp::Div | BinaryOp::Pow,
		lhs,
		..
	} = n
	{
		n = lhs;
	}
	matches!(n, MathNode::Unit(_))
}

fn op_text(op: BinaryOp) -> &'static str {
	use BinaryOp::*;
	match op {
		Add => "+",
		Sub => "-",
		Mul => "*",
		Div => "/",
		Pow => "^",
		DotAdd => " .+ ",
		DotSub => " .- ",
		DotMul => " .* ",
		DotDiv => " ./ ",
		DotPow => " .^ ",
		Concat => "&",
		Eq => "=",
		Ne => "≠",
		Lt => "<",
		Le => "≤",
		Gt => ">",
		Ge => "≥",
		Angle => " ∠ ",
		And => " and ",
		Or => " or ",
		Xor => " xor ",
		Nor => " nor ",
		Nand => " nand ",
		Implies => " ⇒ ",
		Iff => " ⇔ ",
		With => "|",
		Convert => "▶",
		Store => "→",
		Assign => ":=",
	}
}

fn is_fraction(n: &MathNode) -> bool {
	matches!(n, MathNode::Binary { op: BinaryOp::Div, .. })
}

/// TI brackets these as the base of a power: `(ln(x))^2`, `(1.10517)^t`, `(n!)^2`, `(−2)^x`.
fn tight_base(n: &MathNode) -> bool {
	matches!(
		n,
		MathNode::Call { .. }
			| MathNode::Number(Number::Float(_))
			| MathNode::Postfix { .. }
			| MathNode::Prefix { .. }
			| MathNode::Dms { .. }
	)
}

/// TI writes these exponents without brackets: `x^2`, `ℯ^x`, `x^2.5`, `2^{a,b}`.
fn simple_exponent(n: &MathNode) -> bool {
	matches!(
		n,
		MathNode::Number(_)
			| MathNode::Symbol(_)
			| MathNode::Constant(_)
			| MathNode::List(_)
			| MathNode::Matrix(_)
			| MathNode::Unit(_)
			| MathNode::Void
	)
}

/// TI writes these denominators without brackets: `x/2`, `x/y`, `1/n^2`, `_km/_hr`.
fn bare_denominator(n: &MathNode) -> bool {
	matches!(
		n,
		MathNode::Number(Number::Integer(_) | Number::Based { .. })
			| MathNode::Symbol(_)
			| MathNode::Constant(_)
			| MathNode::Unit(_)
			| MathNode::Void
			| MathNode::Binary { op: BinaryOp::Pow, .. }
	)
}

/// A single number or name (a negative number counts, as in the transcriptions' `-5/2`).
fn atomic(n: &MathNode) -> bool {
	match n {
		MathNode::Number(_) | MathNode::Symbol(_) | MathNode::Constant(_) | MathNode::Unit(_) | MathNode::Void => true,
		MathNode::Prefix { op: PrefixOp::Neg, arg } => matches!(**arg, MathNode::Number(_)),
		_ => false,
	}
}

/// Whether XML 1.0 can carry `c`, as `nspire_doc::xml::is_xml_char` (that crate builds on this one).
fn xml_char(c: char) -> bool {
	matches!(c, '\t' | '\n' | '\r' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::parse;

	#[test]
	fn strings_print_only_what_a_document_holds() {
		let s = MathNode::Str("a\u{c}\u{1}\"\tb".into());
		assert_eq!(to_linear(&s), "\"a\u{FFFD}\u{FFFD}\"\"\tb\"");
	}

	/// Parse, print in TI's form, compare.
	fn ti(input: &str, expected: &str) {
		let node = parse(input).unwrap_or_else(|e| panic!("{input}: {e}"));
		assert_eq!(to_linear(&node), expected, "printing {input}");
		assert_eq!(parse(expected).ok(), Some(node), "re-parsing {expected}");
	}

	#[test]
	fn ti_forms_seen_in_ti_output() {
		// Every expected string below is TI's own sp:entr / sp:disp text from documents saved by TI 6.3.
		ti("b^3/3-a^3/3", "b^3/3-a^3/3");
		ti("1/(3.)", "1/(3.)");
		ti("1/(tan(1))", "1/(tan(1))");
		ti("seqn(1/(n^2),6)", "seqn(1/n^2,6)");
		ti("{1.,2,3}/{4,5,6}", "{1.,2,3}/({4,5,6})");
		ti("ceiling(.456)", "ceiling(0.456)");
		ti("mRow(-1/3,[[1,2][3,4]],2)", "mRow(−1/3,[[1,2][3,4]],2)");
		ti("x=−√(2) or x=√(2)", "x=−√(2) or x=√(2)");
		ti("1+ln(e)*x+(ln(e))^2*x^2/2", "1+ln(e)*x+(ln(e))^2*x^2/2");
		ti(
			"y=100.*(1.10517)^t/((1.10517)^t+9.)",
			"y=100.*(1.10517)^t/((1.10517)^t+9.)",
		);
		ti("((u(n-1))^2)/n", "(u(n-1))^2/n");
		ti(
			"deSolve(y''=y^(-1/2) and y(0)=0,t,y)",
			"deSolve(y''=y^(−1/2) and y(0)=0,t,y)",
		);
		ti("2*y^(3/4)/3=t", "2*y^(3/4)/3=t");
		ti("57.7*1000/(5.4*1000000)*1000", "57.7*1000/(5.4*1000000)*1000");
		ti(
			"(59.6*1000-57.7*1000)/(5.4*1000000)*1000",
			"(59.6*1000-57.7*1000)/(5.4*1000000)*1000",
		);
		ti("xmin:=−20:xmax:=20", "xmin:=−20:xmax:=20");
		ti("[[−c₁*y₁-c₂*y₂][c₁*x₁+2.*c₁*y₁]]", "[[−c₁*y₁-c₂*y₂][c₁*x₁+2.*c₁*y₁]]");
		ti("tvmPV(48,4,-500,30000,12,12)", "tvmPV(48,4,−500,30000,12,12)");
		ti("amortTbl(12,60,10,5000,,12,12)", "amortTbl(12,60,10,5000,,12,12)");
		ti("Σ(n,n,3,7)", "∑(n,n,3,7)");
		ti("1.09418989132\u{F000}20", "1.09418989132\u{F000}20");
		ti("tan\u{F005}(2/3)", "tan\u{F005}(2/3)");
		ti("[[1,2][3,4]]^(-1)", "[[1,2][3,4]]^(−1)");
		ti("#(\"x\"&\"y\"&\"z\")", "#(\"x\"&\"y\"&\"z\")");
		ti("countIf({1,3,5,7,9},?<5)", "countIf({1,3,5,7,9},?<5)");
		ti(
			"deSolve(y'=0.001*y*(100-y) and y(0)=10,t,y)",
			"deSolve(y'=0.001*y*(100-y) and y(0)=10,t,y)",
		);
		ti("[1,2,3]", "[[1,2,3]]");
	}

	#[test]
	fn brackets_only_where_needed() {
		ti("a-(b-c)", "a-(b-c)");
		ti("(a-b)-c", "a-b-c");
		ti("a+(b+c)", "a+(b+c)");
		ti("a/(b*c)", "a/(b*c)");
		ti("(a/b)/c", "a/b/c");
		ti("a/(b/c)", "a/(b/c)");
		ti("-(a+b)", "−(a+b)");
		ti("(-2)^2", "(−2)^2");
		ti("-2^2", "−2^2");
		ti("(2^3)^2", "(2^3)^2");
		// Compound exponents are bracketed, as in TI's `ℯ^(3^2)`.
		ti("2^3^2", "2^(3^2)");
		ti("x^(-1)", "x^(−1)");
		ti("x*-y", "x*−y");
		ti("(x+1)!", "(x+1)!");
		ti("(-x)!", "(−x)!");
		ti("not (a and b)", "not (a and b)");
		ti("not x<2", "not x<2");
		ti("#s1", "#s1");
		ti("(a→b)+1", "(a→b)+1");
		ti("x+1|x=3", "x+1|x=3");
		ti("(x|x=1)|y=2", "x|x=1|y=2");
		ti("x|(x=1|y=2)", "x|(x=1|y=2)");
		ti("4∠π/3", "(4 ∠ π/3)");
		ti("[2,∠π/4,3]", "[[2,∠π/4,3]]");
		ti("3*_m▶_ft", "3*_m▶_ft");
		ti("36*_km/_hr▶_m/_s^2", "36*_km/_hr▶_m/_s^2");
		ti("(1.5°)▶DD", "1.5°▶DD");
		ti("30°15'10\"", "30°15'10''");
		ti("30°15'10''", "30°15'10''");
		ti("[[1,2][3,4]] .^2", "[[1,2][3,4]] .^ 2");
		ti("2 .*x", "2 .* x");
		ti("\"Hello \"&\"Nick\"", "\"Hello \"&\"Nick\"");
		ti("vs[1,1]", "vs[1,1]");
		ti("(-1)[2]", "(−1)[2]");
	}

	#[test]
	fn plain_notation() {
		let plain = PrintOptions {
			notation: Notation::Plain,
			explicit_fractions: true,
		};
		let check = |input: &str, expected: &str| {
			let node = parse(input).unwrap_or_else(|e| panic!("{input}: {e}"));
			assert_eq!(to_linear_with(&node, &plain), expected, "printing {input}");
		};
		check("b^3/3-a^3/3", "(b^3)/3-(a^3)/3");
		check("x=−√(2)", "x=-√(2)");
		check("1+2*\u{F02F}", "1+2*@i");
		check("\u{F03F}^x", "@e^x");
		check("1.24957\u{F000}\u{2212}14", "1.24957E-14");
		check("[1,2,3]", "[1,2,3]");
		check("∑(n,n,3,7)", "Σ(n,n,3,7)");
		check("\u{F008}(x^3,x)", "d(x^3,x)");
		check("tan\u{F005}(1)", "tan⁻¹(1)");
		check("m\u{F002}", "m@t");
		check("(π/4)\u{F001}", "(π/4)@r");
		check("\u{F041}4", "@c4");
		check("-π/3", "(-π)/3");
	}

	#[test]
	fn numbers() {
		ti("0.000033", "0.000033");
		ti("1.E20", "1.\u{F000}20");
		ti("5.E-14", "5.\u{F000}\u{2212}14");
		ti("23000.", "23000.");
		ti("1.50", "1.5");
		ti("0.", "0.");
		ti("0hff", "0hFF");
		ti("0b0101", "0b101");
		ti("007", "7");
		assert_eq!(
			number_to_linear(
				&Number::Float(Decimal::with_e_notation(123456u32.into(), -3, 0)),
				Notation::Plain
			),
			"123.456E0"
		);
	}

	#[test]
	fn statements_and_blocks() {
		ti("Define LibPriv y={1,2,3}", "Define LibPriv y={1,2,3}");
		ti("DelVar a,b", "DelVar a,b");
		ti(
			"Define g(x)=Func\nReturn x\nEndFunc",
			"Define g(x)=\nFunc\r:Return x\r:EndFunc",
		);
		ti("CopyVar aa.,bb.", "CopyVar aa.,bb.");
		ti("1→a: 2→b: g(a,b)", "1→a:2→b:g(a,b)");
	}
}
