//! Tokens of TI's linear syntax, including the keyboard shortcuts and Unicode stand-ins TI accepts on paste.

use crate::chars::{self, ARB_INT, ARB_REAL, EE, EULER, GRADIAN, IMAG, INVERSE, NEGATE, RADIAN, TRANSPOSE};
use crate::node::{Constant, Decimal, MathNode, Number, PRODUCT, Radix, SQRT, SUM};
use num_bigint::BigUint;
use num_traits::Num;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tok {
	Num(Number),
	Name(String),
	Str(String),
	Unit(String),
	Const(Constant),
	Void,
	Dms(Number, Option<Number>, Option<Number>),
	Op(Op),
	LParen,
	RParen,
	LBracket,
	RBracket,
	LBrace,
	RBrace,
	Comma,
	Colon,
	Semicolon,
	Newline,
	/// A finished subtree (a 2D fraction from r2dtotree).
	Node(MathNode),
	/// Text the lexer cannot read; an error only if the parser reaches it.
	Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
	Plus,
	Minus,
	Negate,
	PlusMinus,
	Star,
	Slash,
	Caret,
	DotPlus,
	DotMinus,
	DotStar,
	DotSlash,
	DotCaret,
	Amp,
	Eq,
	Ne,
	Lt,
	Le,
	Gt,
	Ge,
	Angle,
	Implies,
	Iff,
	Pipe,
	Convert,
	Store,
	Assign,
	Bang,
	Percent,
	Degree,
	Radian,
	Gradian,
	Transpose,
	Prime,
	Hash,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Token {
	pub tok: Tok,
	/// Byte offset in the source (0 for tokens without source).
	pub start: usize,
	pub end: usize,
	/// Whitespace came right before this token.
	pub space_before: bool,
}

/// Function names that contain `▶` (the rest of `▶` uses are conversions).
const ARROW_NAMES: &[&str] = &[
	"list▶mat",
	"mat▶list",
	"exp▶list",
	"freqTable▶list",
	"P▶Rx",
	"P▶Ry",
	"R▶Pr",
	"R▶Pθ",
];

/// Typed names TI replaces when a `(` follows: shortcut → TI name.
const CALL_SHORTCUTS: &[(&str, &str)] = &[
	("sqrt", SQRT),
	("derivative", crate::node::DERIVATIVE),
	("integral", crate::node::INTEGRAL),
	("sumSeq", SUM),
	("prodSeq", PRODUCT),
	("deltaList", "ΔList"),
	("deltaTmpCnv", "ΔtmpCnv"),
	("chi2Cdf", "χ²Cdf"),
	("chi2Pdf", "χ²Pdf"),
	("invChi2", "invχ²"),
	("arcsin", "sin\u{F005}"),
	("arccos", "cos\u{F005}"),
	("arctan", "tan\u{F005}"),
	("arcsec", "sec\u{F005}"),
	("arccsc", "csc\u{F005}"),
	("arccot", "cot\u{F005}"),
	("arcsinh", "sinh\u{F005}"),
	("arccosh", "cosh\u{F005}"),
	("arctanh", "tanh\u{F005}"),
	("arcsech", "sech\u{F005}"),
	("arccsch", "csch\u{F005}"),
	("arccoth", "coth\u{F005}"),
];

pub(crate) fn lex(src: &str) -> Vec<Token> {
	let mut lexer = Lexer {
		src,
		pos: 0,
		out: Vec::new(),
	};
	lexer.run();
	lexer.out
}

/// A program line with TI's own characters where its software does not read what we do: in a document `1E5` is `1*e5`
/// to TI, and `d(x^2,x)` a function of the user. The rest of the line stays as typed.
pub fn ti_spelling(line: &str) -> String {
	let (mut out, mut at) = (String::new(), 0);
	for t in lex(line) {
		let typed = &line[t.start..t.end];
		// The rest is a comment.
		if typed == "©" {
			break;
		}
		let own = match (&t.tok, typed) {
			(Tok::Name(n), "d") if n == crate::node::DERIVATIVE => n.clone(),
			(Tok::Num(Number::Float(_)), n) => n.replace(['E', 'ᴇ'], &EE.to_string()),
			(Tok::Op(Op::Store), _) => "→".into(),
			(Tok::Op(Op::Star), _) => "*".into(),
			(Tok::Op(Op::Convert), "►") => "▶".into(),
			(Tok::Op(Op::Slash), _) => "/".into(),
			(Tok::Const(Constant::E), "ℯ") => EULER.into(),
			(Tok::Const(Constant::I), "𝒊" | "ⅈ") => IMAG.into(),
			_ => continue,
		};
		out.push_str(&line[at..t.start]);
		out.push_str(&own);
		at = t.end;
	}
	out + &line[at..]
}

struct Lexer<'a> {
	src: &'a str,
	pos: usize,
	out: Vec<Token>,
}

impl Lexer<'_> {
	fn peek(&self) -> Option<char> {
		self.src[self.pos..].chars().next()
	}

	fn peek_at(&self, n: usize) -> Option<char> {
		self.src[self.pos..].chars().nth(n)
	}

	fn rest(&self) -> &str {
		&self.src[self.pos..]
	}

	fn bump(&mut self) -> Option<char> {
		let c = self.peek()?;
		self.pos += c.len_utf8();
		Some(c)
	}

	/// Consume a seconds mark: `"`, `″`, or TI's stored form `''` (also `′′`).
	fn take_seconds_mark(&mut self) -> bool {
		let n = match (self.peek(), self.peek_at(1)) {
			(Some('"' | '″'), _) => 1,
			(Some('\'' | '′'), Some('\'' | '′')) => 2,
			_ => return false,
		};
		for _ in 0..n {
			self.bump();
		}
		true
	}

	fn push(&mut self, tok: Tok, start: usize, space_before: bool) {
		self.out.push(Token {
			tok,
			start,
			end: self.pos,
			space_before,
		});
	}

	fn run(&mut self) {
		let mut space = false;
		while let Some(c) = self.peek() {
			let start = self.pos;
			if matches!(c, ' ' | '\t' | '\u{A0}' | '\u{2009}' | '\u{202F}') {
				self.bump();
				space = true;
				continue;
			}
			let tok = self.token(c);
			self.push(tok, start, space);
			space = false;
		}
	}

	fn token(&mut self, c: char) -> Tok {
		if c.is_ascii_digit() || (c == '.' && self.peek_at(1).is_some_and(|d| d.is_ascii_digit())) {
			return self.number_or_dms();
		}
		if c == '_' {
			self.bump();
			return match self.peek() {
				Some(n)
					if chars::is_name_start(n)
						|| matches!(n, 'µ' | 'Å' | 'Ω')
						|| (n == '°' && self.peek_at(1).is_some_and(chars::is_name_start)) =>
				{
					let start = self.pos;
					// `°` only leads a unit (`_°C`); after a unit it is the degree sign.
					if n == '°' {
						self.bump();
					}
					while self
						.peek()
						.is_some_and(|n| chars::is_name_char(n) || matches!(n, 'µ' | 'Å' | 'Ω'))
					{
						self.bump();
					}
					Tok::Unit(self.src[start..self.pos].to_owned())
				}
				_ => Tok::Void,
			};
		}
		if c == '@' {
			return self.at_shortcut();
		}
		if c == '"' {
			return self.string();
		}
		if c == '?' {
			self.bump();
			return Tok::Name("?".to_owned());
		}
		// A spreadsheet column reference `'x` (a prime after an operand is the derivative mark).
		if matches!(c, '\'' | '′') && self.peek_at(1).is_some_and(chars::is_name_start) && !self.after_operand() {
			self.bump();
			if let Tok::Name(n) = self.name() {
				return Tok::Name(format!("'{n}"));
			}
			return Tok::Error("'".to_owned());
		}
		if let Some(t) = self.single(c) {
			return t;
		}
		if chars::is_name_start(c) {
			return self.name();
		}
		self.bump();
		Tok::Error(c.to_string())
	}

	/// The previous token ends an operand (so a `'` here is a prime, not a column reference).
	fn after_operand(&self) -> bool {
		if self.src[..self.pos].ends_with(char::is_whitespace) {
			return false;
		}
		self.out.last().is_some_and(|t| {
			matches!(
				t.tok,
				Tok::Num(_)
					| Tok::Name(_)
					| Tok::Str(_)
					| Tok::Unit(_)
					| Tok::Const(_)
					| Tok::Void
					| Tok::Dms(..)
					| Tok::RParen
					| Tok::RBracket
					| Tok::RBrace
					| Tok::Op(
						Op::Bang | Op::Percent | Op::Degree | Op::Radian | Op::Gradian | Op::Transpose | Op::Prime
					)
			)
		})
	}

	/// Operators, brackets and one-character symbols.
	fn single(&mut self, c: char) -> Option<Tok> {
		let two = |l: &Self, s: &str| l.rest().starts_with(s);
		let (tok, len) = match c {
			'(' => (Tok::LParen, 1),
			')' => (Tok::RParen, 1),
			'[' => (Tok::LBracket, 1),
			']' => (Tok::RBracket, 1),
			'{' => (Tok::LBrace, 1),
			'}' => (Tok::RBrace, 1),
			',' => (Tok::Comma, 1),
			'\r' if two(self, "\r\n") => (Tok::Newline, 2),
			'\r' | '\n' => (Tok::Newline, 1),
			':' if two(self, ":=") => (Tok::Op(Op::Assign), 2),
			':' => (Tok::Colon, 1),
			';' => (Tok::Semicolon, 1),
			'+' => (Tok::Op(Op::Plus), 1),
			'-' => (Tok::Op(Op::Minus), 1),
			NEGATE => (Tok::Op(Op::Negate), 1),
			'±' => (Tok::Op(Op::PlusMinus), 1),
			'*' | '·' | '•' | '×' => (Tok::Op(Op::Star), 1),
			'/' if two(self, "/=") => (Tok::Op(Op::Ne), 2),
			'/' | '÷' => (Tok::Op(Op::Slash), 1),
			'^' => (Tok::Op(Op::Caret), 1),
			'.' => {
				let op = match self.peek_at(1) {
					Some('+') => Op::DotPlus,
					Some('-') => Op::DotMinus,
					Some('*') => Op::DotStar,
					Some('/') => Op::DotSlash,
					Some('^') => Op::DotCaret,
					_ => return None,
				};
				(Tok::Op(op), 2)
			}
			'&' => (Tok::Op(Op::Amp), 1),
			'=' if two(self, "=>") => (Tok::Op(Op::Implies), 2),
			'=' if two(self, "=:") => (Tok::Op(Op::Store), 2),
			'=' => (Tok::Op(Op::Eq), 1),
			'≠' => (Tok::Op(Op::Ne), 1),
			'<' if two(self, "<=>") => (Tok::Op(Op::Iff), 3),
			'<' if two(self, "<=") => (Tok::Op(Op::Le), 2),
			'<' => (Tok::Op(Op::Lt), 1),
			'≤' => (Tok::Op(Op::Le), 1),
			'>' if two(self, ">=") => (Tok::Op(Op::Ge), 2),
			'>' => (Tok::Op(Op::Gt), 1),
			'≥' => (Tok::Op(Op::Ge), 1),
			'∠' => (Tok::Op(Op::Angle), 1),
			'⇒' => (Tok::Op(Op::Implies), 1),
			'⇔' => (Tok::Op(Op::Iff), 1),
			'|' => (Tok::Op(Op::Pipe), 1),
			'▶' | '►' => (Tok::Op(Op::Convert), 1),
			'→' => (Tok::Op(Op::Store), 1),
			'!' => (Tok::Op(Op::Bang), 1),
			'%' => (Tok::Op(Op::Percent), 1),
			'#' => (Tok::Op(Op::Hash), 1),
			'°' => (Tok::Op(Op::Degree), 1),
			RADIAN | 'ʳ' => (Tok::Op(Op::Radian), 1),
			GRADIAN | 'ᵍ' => (Tok::Op(Op::Gradian), 1),
			TRANSPOSE | 'ᵀ' => (Tok::Op(Op::Transpose), 1),
			'\'' | '′' => (Tok::Op(Op::Prime), 1),
			'π' => (Tok::Const(Constant::Pi), 1),
			EULER | 'ℯ' => (Tok::Const(Constant::E), 1),
			IMAG | '𝒊' | 'ⅈ' => (Tok::Const(Constant::I), 1),
			'∞' => (Tok::Const(Constant::Infinity), 1),
			'√' => (Tok::Name(SQRT.to_owned()), 1),
			'∫' => (Tok::Name(crate::node::INTEGRAL.to_owned()), 1),
			'∑' => (Tok::Name(SUM.to_owned()), 1),
			'∏' => (Tok::Name(PRODUCT.to_owned()), 1),
			chars::DERIVATIVE => (Tok::Name(crate::node::DERIVATIVE.to_owned()), 1),
			_ => return None,
		};
		for _ in 0..len {
			self.bump();
		}
		Some(tok)
	}

	fn at_shortcut(&mut self) -> Tok {
		self.bump();
		let tok = match self.peek() {
			Some('i') => Tok::Const(Constant::I),
			Some('e') => Tok::Const(Constant::E),
			Some('t') => Tok::Op(Op::Transpose),
			Some('r') => Tok::Op(Op::Radian),
			Some('d') => Tok::Op(Op::Degree),
			Some('g') => Tok::Op(Op::Gradian),
			Some('<') => Tok::Op(Op::Angle),
			Some('>') => Tok::Op(Op::Convert),
			Some(p @ ('c' | 'n')) if self.peek_at(1).is_some_and(|d| d.is_ascii_digit()) => {
				self.bump();
				let start = self.pos;
				while self.peek().is_some_and(|d| d.is_ascii_digit()) {
					self.bump();
				}
				let prefix = if p == 'c' { ARB_REAL } else { ARB_INT };
				return Tok::Name(format!("{prefix}{}", &self.src[start..self.pos]));
			}
			_ => return Tok::Error("@".to_owned()),
		};
		self.bump();
		tok
	}

	fn string(&mut self) -> Tok {
		self.bump();
		let mut text = String::new();
		loop {
			match self.peek() {
				Some('"') if self.peek_at(1) == Some('"') => {
					self.bump();
					self.bump();
					text.push('"');
				}
				Some('"') => {
					self.bump();
					return Tok::Str(text);
				}
				Some('\r' | '\n') | None => return Tok::Error("\"".to_owned()),
				Some(c) => {
					self.bump();
					text.push(c);
				}
			}
		}
	}

	fn digits(&mut self, radix: u32) -> &str {
		let start = self.pos;
		while self.peek().is_some_and(|c| c.is_digit(radix)) {
			self.bump();
		}
		&self.src[start..self.pos]
	}

	fn number_or_dms(&mut self) -> Tok {
		let Some(n) = self.number() else {
			return Tok::Error(self.src[self.pos..].chars().take(1).collect());
		};
		if self.peek() != Some('°') {
			return Tok::Num(n);
		}
		// Degrees-minutes-seconds: look ahead, fall back to the degree post operator.
		let after_degree = self.pos + '°'.len_utf8();
		let save = self.pos;
		self.pos = after_degree;
		let mut minutes = None;
		let mut seconds = None;
		if self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
			let mark = self.pos;
			if let Some(m) = self.number() {
				match self.peek() {
					_ if self.take_seconds_mark() => seconds = Some(m),
					Some('\'' | '′') => {
						self.bump();
						minutes = Some(m);
						let mark2 = self.pos;
						if self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
							match self.number() {
								Some(s) if self.take_seconds_mark() => seconds = Some(s),
								_ => self.pos = mark2,
							}
						}
					}
					_ => self.pos = mark,
				}
			}
		}
		if minutes.is_none() && seconds.is_none() {
			self.pos = save;
			return Tok::Num(n);
		}
		Tok::Dms(n, minutes, seconds)
	}

	/// A decimal, binary or hexadecimal number at the cursor.
	fn number(&mut self) -> Option<Number> {
		if self.peek() == Some('0') && matches!(self.peek_at(1), Some('b' | 'B' | 'h' | 'H')) {
			let (radix, base) = match self.peek_at(1) {
				Some('b' | 'B') => (Radix::Binary, 2),
				_ => (Radix::Hex, 16),
			};
			if self.peek_at(2).is_some_and(|d| d.is_digit(base)) {
				self.bump();
				self.bump();
				let text = self.digits(base).to_owned();
				let value = BigUint::from_str_radix(&text, base).ok()?;
				return Some(Number::Based { radix, value });
			}
		}
		let int = self.digits(10).to_owned();
		let mut frac = String::new();
		let mut float = false;
		// `2.^3` is `2.` to the third, as on TI; the element-wise operator needs a space: `2 .^3`.
		if self.peek() == Some('.') {
			self.bump();
			float = true;
			frac = self.digits(10).to_owned();
		}
		if int.is_empty() && frac.is_empty() {
			return None;
		}
		let e = self.exponent();
		let digits = BigUint::parse_bytes(format!("{int}{frac}").as_bytes(), 10)?;
		let scale = -(frac.len() as i64);
		Some(match e {
			Some(k) => Number::Float(Decimal::with_e_notation(digits, scale + k, k)),
			None if float => Number::Float(Decimal::new(digits, scale)),
			None => Number::Integer(digits),
		})
	}

	/// An exponent part `E-12` / `ᴇ−12` / `@E3` right after a mantissa.
	fn exponent(&mut self) -> Option<i64> {
		let save = self.pos;
		match self.peek() {
			Some('E' | EE | 'ᴇ') => {
				self.bump();
			}
			Some('@') if self.peek_at(1) == Some('E') => {
				self.bump();
				self.bump();
			}
			_ => return None,
		}
		let negative = match self.peek() {
			Some('-' | NEGATE) => {
				self.bump();
				true
			}
			Some('+') => {
				self.bump();
				false
			}
			_ => false,
		};
		let text = self.digits(10);
		match text.parse::<i64>() {
			Ok(v) => Some(if negative { -v } else { v }),
			Err(_) => {
				self.pos = save;
				None
			}
		}
	}

	fn name(&mut self) -> Tok {
		let start = self.pos;
		let mut name = String::new();
		while let Some(c) = self.peek() {
			if chars::is_name_char(c) {
				self.bump();
				name.push(c);
			} else if c == '⁻' && self.peek_at(1) == Some('¹') {
				self.bump();
				self.bump();
				name.push(INVERSE);
			} else if c == '.' && self.peek_at(1).is_some_and(chars::is_name_start) {
				self.bump();
				name.push(c);
			} else if c == '.'
				&& self
					.peek_at(1)
					.is_none_or(|n| matches!(n, ',' | ':' | ')' | ' ' | '\r' | '\n'))
			{
				// A group name such as `aa.` in `CopyVar aa.,bb.`.
				self.bump();
				name.push(c);
				break;
			} else if c == '\\' && self.peek_at(1).is_some_and(chars::is_name_start) {
				self.bump();
				name.push(c);
			} else if matches!(c, '▶' | '►') {
				let Some(full) = self.arrow_name(&name) else { break };
				name = full;
			} else {
				break;
			}
		}
		while matches!(self.peek(), Some('\'' | '′')) {
			self.bump();
			name.push('\'');
		}
		let call = self.peek() == Some('(');
		if call {
			if (name == "Σ" || name == "Π" || name == "d") && start + name.len() == self.pos {
				return Tok::Name(
					match name.as_str() {
						"Σ" => SUM,
						"Π" => PRODUCT,
						_ => crate::node::DERIVATIVE,
					}
					.to_owned(),
				);
			}
			if let Some((_, ti)) = CALL_SHORTCUTS.iter().find(|(s, _)| s.eq_ignore_ascii_case(&name)) {
				return Tok::Name((*ti).to_owned());
			}
		}
		match name.to_ascii_lowercase().as_str() {
			"pi" => Tok::Const(Constant::Pi),
			"theta" => Tok::Name("θ".to_owned()),
			"infinity" => Tok::Const(Constant::Infinity),
			"true" => Tok::Const(Constant::True),
			"false" => Tok::Const(Constant::False),
			"undef" => Tok::Const(Constant::Undef),
			"void" => Tok::Void,
			_ => Tok::Name(name),
		}
	}

	/// If `prefix▶…` at the cursor spells a built-in arrow name, consume it and return the name.
	fn arrow_name(&mut self, prefix: &str) -> Option<String> {
		let arrow_len = self.peek()?.len_utf8();
		let rest = &self.src[self.pos + arrow_len..];
		let tail: String = rest.chars().take_while(|c| chars::is_name_char(*c)).collect();
		let candidate = format!("{prefix}▶{tail}");
		let found = ARROW_NAMES.iter().find(|n| n.eq_ignore_ascii_case(&candidate))?;
		self.pos += arrow_len + tail.len();
		Some((*found).to_owned())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn toks(s: &str) -> Vec<Tok> {
		lex(s).into_iter().map(|t| t.tok).collect()
	}

	#[test]
	fn program_lines_get_the_characters_ti_reads() {
		for (typed, ti) in [
			("x:=1E5+2.5E-3", "x:=1\u{F000}5+2.5\u{F000}-3"),
			("Disp  d(x^3,x), d,\"d(1E5)\"", "Disp  \u{F008}(x^3,x), d,\"d(1E5)\""),
			("3=:a:ℯ^2×𝒊", "3→a:\u{F03F}^2*\u{F02F}"),
			("If a<=0hE1 Then", "If a<=0hE1 Then"),
			("E5:=1 © 1E5, d(x)", "E5:=1 © 1E5, d(x)"),
			("1\u{F000}5", "1\u{F000}5"),
			("", ""),
		] {
			assert_eq!(ti_spelling(typed), ti, "{typed}");
		}
	}

	#[test]
	fn numbers() {
		assert_eq!(toks("12"), vec![Tok::Num(Number::Integer(12u32.into()))]);
		assert_eq!(
			toks(".456"),
			vec![Tok::Num(Number::Float(Decimal::new(456u32.into(), -3)))]
		);
		assert_eq!(toks("1."), vec![Tok::Num(Number::Float(Decimal::new(1u32.into(), 0)))]);
		assert_eq!(
			toks("1.2E19"),
			vec![Tok::Num(Number::Float(Decimal::with_e_notation(12u32.into(), 18, 19)))]
		);
		assert_eq!(
			toks("5.\u{F000}\u{2212}14"),
			vec![Tok::Num(Number::Float(Decimal::with_e_notation(5u32.into(), -14, -14)))]
		);
		assert_eq!(
			toks("0h7AC36"),
			vec![Tok::Num(Number::Based {
				radix: Radix::Hex,
				value: 0x7AC36u32.into()
			})]
		);
		// `2E` without digits is 2 times the name E.
		assert_eq!(
			toks("2E"),
			vec![Tok::Num(Number::Integer(2u32.into())), Tok::Name("E".into())]
		);
	}

	#[test]
	fn dms_and_degree() {
		assert!(matches!(toks("30°15'10\"")[0], Tok::Dms(_, Some(_), Some(_))));
		// TI stores seconds as two apostrophes; seconds alone are not minutes plus a prime.
		assert!(matches!(toks("30°15'10''")[0], Tok::Dms(_, Some(_), Some(_))));
		assert!(matches!(toks("30°10''")[..], [Tok::Dms(_, None, Some(_))]));
		assert!(matches!(toks("25°30'")[0], Tok::Dms(_, Some(_), None)));
		assert_eq!(toks("45°").len(), 2);
	}

	#[test]
	fn names() {
		assert_eq!(toks("stat.RegEqn"), vec![Tok::Name("stat.RegEqn".into())]);
		assert_eq!(toks("linalgcas\\rank"), vec![Tok::Name("linalgcas\\rank".into())]);
		assert_eq!(toks("tan⁻¹(")[0], Tok::Name("tan\u{F005}".into()));
		assert_eq!(toks("arctan(")[0], Tok::Name("tan\u{F005}".into()));
		assert_eq!(toks("R▶Pθ(")[0], Tok::Name("R▶Pθ".into()));
		assert_eq!(toks("x▶Rect").len(), 3);
		assert_eq!(toks("y''"), vec![Tok::Name("y''".into())]);
		assert_eq!(toks("Σ(")[0], Tok::Name(SUM.into()));
		assert_eq!(toks("ΣInt(")[0], Tok::Name("ΣInt".into()));
		assert_eq!(toks("@c4"), vec![Tok::Name("\u{F041}4".into())]);
		assert_eq!(toks("z_"), vec![Tok::Name("z_".into())]);
		assert_eq!(toks("_°C"), vec![Tok::Unit("°C".into())]);
		assert_eq!(toks("_"), vec![Tok::Void]);
		assert_eq!(toks("1/'x")[2], Tok::Name("'x".into()));
		assert_eq!(toks("(x)'").len(), 4);
	}

	#[test]
	fn unreadable_text_is_an_error_token() {
		assert_eq!(toks("\u{1F600}"), vec![Tok::Error("\u{1F600}".into())]);
		assert_eq!(toks("\"abc"), vec![Tok::Error("\"".into())]);
	}
}
