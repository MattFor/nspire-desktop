//! TI linear text → [`MathNode`]: a precedence-climbing parser over TI's EOS levels.

use crate::lexer::{self, Op, Tok, Token};
use crate::node::{BinaryOp, BlockKind, LibraryAccess, MathNode, PostfixOp, PrefixOp, prec};
use std::fmt;

/// Why text did not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
	/// What went wrong, in TI's words where TI has them (`Missing )`).
	pub message: String,
	/// Byte offset in the input where the problem was found.
	pub offset: usize,
}

impl fmt::Display for ParseError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{} (at byte {})", self.message, self.offset)
	}
}

impl std::error::Error for ParseError {}

/// Statements that take their arguments without parentheses (`DelVar a,b`).
const COMMANDS: &[&str] = &[
	"ANOVA",
	"ANOVA2way",
	"χ²2way",
	"χ²GOF",
	"Clear",
	"ClearAZ",
	"ClrErr",
	"CopyVar",
	"CubicReg",
	"Cycle",
	"DelVar",
	"Disp",
	"DispAt",
	"DrawArc",
	"DrawCircle",
	"DrawLine",
	"DrawPoly",
	"DrawRect",
	"DrawText",
	"Else",
	"ElseIf",
	"EndFor",
	"EndFunc",
	"EndIf",
	"EndLoop",
	"EndPrgm",
	"EndTry",
	"EndWhile",
	"Exit",
	"ExpReg",
	"Fill",
	"FillArc",
	"FillCircle",
	"FillPoly",
	"FillRect",
	"FiveNumSummary",
	"For",
	"FTest_2Samp",
	"Get",
	"GetStr",
	"Goto",
	"If",
	"Lbl",
	"LinRegBx",
	"LinRegMx",
	"LinRegtIntervals",
	"LinRegtTest",
	"LnReg",
	"Local",
	"Lock",
	"Logistic",
	"LogisticD",
	"Loop",
	"LU",
	"MedMed",
	"MultReg",
	"MultRegIntervals",
	"MultRegTests",
	"OneVar",
	"PaintBuffer",
	"PassErr",
	"PlotXY",
	"PowerReg",
	"QR",
	"QuadReg",
	"QuartReg",
	"RandSeed",
	"RefreshProbeVars",
	"Request",
	"RequestStr",
	"Return",
	"Send",
	"SetColor",
	"SetPen",
	"SetWindow",
	"SinReg",
	"SortA",
	"SortD",
	"Stop",
	"Text",
	"tInterval",
	"tInterval_2Samp",
	"Try",
	"tTest",
	"tTest_2Samp",
	"TwoVar",
	"Unlock",
	"UseBuffer",
	"Wait",
	"While",
	"zInterval",
	"zInterval_1Prop",
	"zInterval_2Prop",
	"zInterval_2Samp",
	"zTest",
	"zTest_1Prop",
	"zTest_2Prop",
	"zTest_2Samp",
];

/// The commands with an argument that may stay empty before others: `OneVar a,,c,{1}` has no frequencies.
const EMPTY_ARGUMENTS: &[&str] = &[
	"CubicReg",
	"ExpReg",
	"FiveNumSummary",
	"LinRegBx",
	"LinRegMx",
	"LnReg",
	"Logistic",
	"LogisticD",
	"MedMed",
	"OneVar",
	"PowerReg",
	"QuadReg",
	"QuartReg",
	"SinReg",
	"TwoVar",
];

/// The command whose name this is, compared without case (TI names are case-insensitive).
pub(crate) fn command_name(name: &str) -> Option<&'static str> {
	// TI stores FTest_2Samp with its own F (U+F021).
	let mut name = name.replace('\u{F021}', "F");
	// TI's Catalog has these spellings too.
	if name.get(..4).is_some_and(|c| c.eq_ignore_ascii_case("chi2")) {
		name.replace_range(..4, "χ²");
	}
	COMMANDS.iter().copied().find(|c| c.eq_ignore_ascii_case(&name))
}

/// Parse TI linear text: an expression, a statement, or statements chained with `:` or line breaks.
///
/// Accepts TI's document form (U+2212 negation, private-use characters) and what people type or paste (`-` for
/// negation, `@i`, `@e`, `E` exponents, `sqrt(`, `<=`, `=:`, `►`, `tan⁻¹(`, `Σ(`, `void`, …).
pub fn parse(text: &str) -> Result<MathNode, ParseError> {
	let mut p = Parser::new(lexer::lex(text), Some(text));
	p.input()
}

/// Parse a ready token stream (used by the r2dtotree decoder).
pub(crate) fn parse_tokens(tokens: Vec<Token>) -> Result<MathNode, ParseError> {
	Parser::new(tokens, None).input()
}

/// Deepest nesting of sub-expressions (a bracket after an operator counts two or three): the parser and everything
/// that walks its trees recurse.
const MAX_NESTING: usize = 64;

/// Tallest tree the parser builds (`1+1+1+…` is as deep as it is long): the walkers recurse, and clone, compare and
/// print overflow a 2 MiB debug stack between 1500 and 2000.
pub(crate) const MAX_HEIGHT: usize = 1000;

struct Parser<'a> {
	toks: Vec<Token>,
	pos: usize,
	src: Option<&'a str>,
	/// Sub-expressions being parsed now.
	depth: usize,
	/// The tallest sub-expression finished since [`Parser::operations`] last reset it.
	tall: usize,
}

/// What may follow an operand.
enum Infix {
	Binary(BinaryOp),
	Postfix(PostfixOp),
	Index,
	Implicit,
}

impl<'a> Parser<'a> {
	fn new(toks: Vec<Token>, src: Option<&'a str>) -> Self {
		Parser {
			toks,
			pos: 0,
			src,
			depth: 0,
			tall: 0,
		}
	}

	fn peek(&self) -> Option<&Tok> {
		self.toks.get(self.pos).map(|t| &t.tok)
	}

	fn peek_token(&self) -> Option<&Token> {
		self.toks.get(self.pos)
	}

	fn bump(&mut self) -> Option<Tok> {
		let t = self.toks.get(self.pos)?.tok.clone();
		self.pos += 1;
		Some(t)
	}

	fn offset(&self) -> usize {
		match self.toks.get(self.pos) {
			Some(t) => t.start,
			None => self.toks.last().map_or(0, |t| t.end),
		}
	}

	fn error<T>(&self, message: &str) -> Result<T, ParseError> {
		Err(ParseError {
			message: message.to_owned(),
			offset: self.offset(),
		})
	}

	fn unexpected<T>(&self) -> Result<T, ParseError> {
		match self.peek() {
			None => self.error("Syntax error: unexpected end"),
			Some(Tok::RParen) => self.error("Too many )"),
			Some(Tok::Error(t)) if t == "\"" => self.error("Missing \""),
			Some(Tok::Error(t)) => self.error(&format!("Syntax error: unexpected {t}")),
			Some(_) => self.error("Syntax error"),
		}
	}

	fn expect(&mut self, want: &Tok, message: &str) -> Result<(), ParseError> {
		if self.peek() == Some(want) {
			self.pos += 1;
			Ok(())
		} else {
			self.error(message)
		}
	}

	fn at_separator(&self) -> bool {
		matches!(self.peek(), None | Some(Tok::Colon | Tok::Newline))
	}

	fn input(&mut self) -> Result<MathNode, ParseError> {
		let mut statements = Vec::new();
		loop {
			while matches!(self.peek(), Some(Tok::Colon | Tok::Newline)) {
				self.pos += 1;
			}
			if self.peek().is_none() {
				break;
			}
			statements.push(self.statement()?);
			if !self.at_separator() {
				return self.unexpected();
			}
		}
		match statements.len() {
			0 => self.error("Syntax error: empty input"),
			1 => Ok(statements.remove(0)),
			_ => Ok(MathNode::Statements(statements)),
		}
	}

	fn statement(&mut self) -> Result<MathNode, ParseError> {
		let Some(Tok::Name(name)) = self.peek().cloned() else {
			return self.expr(prec::ASSIGN);
		};
		if name.eq_ignore_ascii_case("Define") {
			self.pos += 1;
			return self.define();
		}
		if name.eq_ignore_ascii_case("Func") || name.eq_ignore_ascii_case("Prgm") {
			return self.block();
		}
		let next = self.toks.get(self.pos + 1);
		let call_like = next.is_some_and(|t| t.tok == Tok::LParen && !t.space_before);
		let assigned = next.is_some_and(|t| matches!(t.tok, Tok::Op(Op::Assign | Op::Store)));
		if let Some(command) = command_name(&name)
			&& !call_like
			&& !assigned
		{
			self.pos += 1;
			let mut args = Vec::new();
			if !self.at_separator() {
				let gaps = EMPTY_ARGUMENTS.contains(&command);
				loop {
					if gaps && !args.is_empty() && (self.peek() == Some(&Tok::Comma) || self.at_separator()) {
						args.push(MathNode::Missing);
					} else {
						args.push(self.expr(prec::STORE)?);
					}
					if self.peek() != Some(&Tok::Comma) {
						break;
					}
					self.pos += 1;
				}
			}
			let name = if name == command { name } else { command.to_owned() };
			return Ok(MathNode::Command { name, args });
		}
		self.expr(prec::ASSIGN)
	}

	fn define(&mut self) -> Result<MathNode, ParseError> {
		let access = match self.peek() {
			Some(Tok::Name(n)) if n.eq_ignore_ascii_case("LibPub") => Some(LibraryAccess::Public),
			Some(Tok::Name(n)) if n.eq_ignore_ascii_case("LibPriv") => Some(LibraryAccess::Private),
			_ => None,
		};
		if access.is_some() {
			self.pos += 1;
		}
		let target = self.expr(prec::POSTFIX)?;
		if !matches!(target, MathNode::Symbol(_) | MathNode::Call { .. } | MathNode::Unit(_)) {
			return self.error("Define: invalid name");
		}
		self.expect(&Tok::Op(Op::Eq), "Define: missing =")?;
		while self.peek() == Some(&Tok::Newline) {
			self.pos += 1;
		}
		let body = match self.peek() {
			Some(Tok::Name(n)) if n.eq_ignore_ascii_case("Func") || n.eq_ignore_ascii_case("Prgm") => self.block()?,
			_ => self.expr(prec::CONVERT)?,
		};
		Ok(MathNode::Define {
			access,
			target: Box::new(target),
			body: Box::new(body),
		})
	}

	/// `Func … EndFunc` / `Prgm … EndPrgm`, taken from the source text line by line.
	fn block(&mut self) -> Result<MathNode, ParseError> {
		let Some(src) = self.src else {
			return self.error("Program blocks need linear text");
		};
		let start = self.offset();
		let Some((kind, lines, end)) = split_block(src, start) else {
			return self.error("Missing EndFunc or EndPrgm");
		};
		while self.peek_token().is_some_and(|t| t.start < end) {
			self.pos += 1;
		}
		Ok(MathNode::Block { kind, lines })
	}

	fn expr(&mut self, min: u8) -> Result<MathNode, ParseError> {
		if self.depth >= MAX_NESTING {
			return self.error("Too deeply nested");
		}
		self.depth += 1;
		let r = self.operations(min);
		self.depth -= 1;
		r
	}

	/// An operand and the operators after it that bind at least as tightly as `min`.
	fn operations(&mut self, min: u8) -> Result<MathNode, ParseError> {
		let outer = std::mem::take(&mut self.tall);
		let mut lhs = self.prefix()?;
		let mut height = self.tall + 1;
		while let Some(infix) = self.infix(&lhs) {
			match infix {
				Infix::Postfix(op) => {
					if prec::POSTFIX < min {
						break;
					}
					self.pos += 1;
					lhs = MathNode::postfix(op, lhs);
				}
				Infix::Index => {
					if prec::POSTFIX < min {
						break;
					}
					self.pos += 1;
					self.tall = 0;
					let indices = self.items(&Tok::RBracket, "Missing ]")?;
					if indices.is_empty() {
						return self.error("Syntax error");
					}
					height = height.max(self.tall);
					lhs = MathNode::Index {
						base: Box::new(lhs),
						indices,
					};
				}
				Infix::Implicit => {
					if prec::MUL < min {
						break;
					}
					self.tall = 0;
					let rhs = self.expr(prec::MUL + 1)?;
					height = height.max(self.tall);
					lhs = MathNode::binary(BinaryOp::Mul, lhs, rhs);
				}
				Infix::Binary(op) => {
					let p = op.precedence();
					if p < min {
						break;
					}
					self.pos += 1;
					self.tall = 0;
					let rhs = match op {
						// A unit to convert to may be a product (`36*_km/_hr▶_m/_s`), typed as a fraction too.
						BinaryOp::Convert
							if match self.peek() {
								Some(Tok::Unit(_) | Tok::Num(_) | Tok::LParen) => true,
								Some(Tok::Node(n)) => crate::printer::product_of_units(n),
								_ => false,
							} =>
						{
							self.expr(prec::MUL)?
						}
						BinaryOp::Store | BinaryOp::Convert => self.expr(prec::POSTFIX)?,
						_ if op.is_right_associative() => self.expr(p)?,
						_ => self.expr(p + 1)?,
					};
					height = height.max(self.tall);
					lhs = MathNode::binary(op, lhs, rhs);
				}
			}
			height += 1;
			if height > MAX_HEIGHT {
				return self.error("Too deeply nested");
			}
		}
		self.tall = outer.max(height);
		Ok(lhs)
	}

	/// Classify the token after an operand.
	fn infix(&self, lhs: &MathNode) -> Option<Infix> {
		let tok = self.peek()?;
		Some(match tok {
			Tok::Op(op) => match op {
				Op::Plus => Infix::Binary(BinaryOp::Add),
				Op::Minus => Infix::Binary(BinaryOp::Sub),
				Op::Star => Infix::Binary(BinaryOp::Mul),
				Op::Slash => Infix::Binary(BinaryOp::Div),
				Op::Caret => Infix::Binary(BinaryOp::Pow),
				Op::DotPlus => Infix::Binary(BinaryOp::DotAdd),
				Op::DotMinus => Infix::Binary(BinaryOp::DotSub),
				Op::DotStar => Infix::Binary(BinaryOp::DotMul),
				Op::DotSlash => Infix::Binary(BinaryOp::DotDiv),
				Op::DotCaret => Infix::Binary(BinaryOp::DotPow),
				Op::Amp => Infix::Binary(BinaryOp::Concat),
				Op::Eq => Infix::Binary(BinaryOp::Eq),
				Op::Ne => Infix::Binary(BinaryOp::Ne),
				Op::Lt => Infix::Binary(BinaryOp::Lt),
				Op::Le => Infix::Binary(BinaryOp::Le),
				Op::Gt => Infix::Binary(BinaryOp::Gt),
				Op::Ge => Infix::Binary(BinaryOp::Ge),
				Op::Angle => Infix::Binary(BinaryOp::Angle),
				Op::Implies => Infix::Binary(BinaryOp::Implies),
				Op::Iff => Infix::Binary(BinaryOp::Iff),
				Op::Pipe => Infix::Binary(BinaryOp::With),
				Op::Convert => Infix::Binary(BinaryOp::Convert),
				Op::Store => Infix::Binary(BinaryOp::Store),
				Op::Assign => Infix::Binary(BinaryOp::Assign),
				Op::Bang => Infix::Postfix(PostfixOp::Factorial),
				Op::Percent => Infix::Postfix(PostfixOp::Percent),
				Op::Degree => Infix::Postfix(PostfixOp::Degree),
				Op::Radian => Infix::Postfix(PostfixOp::Radian),
				Op::Gradian => Infix::Postfix(PostfixOp::Gradian),
				Op::Transpose => Infix::Postfix(PostfixOp::Transpose),
				Op::Prime => Infix::Postfix(PostfixOp::Prime),
				// TI's negation sign after an operand multiplies: `2−3` is 2·(−3).
				Op::Negate | Op::PlusMinus | Op::Hash => Infix::Implicit,
			},
			Tok::Name(n) => match keyword_op(n) {
				Some(op) => Infix::Binary(op),
				None if n.eq_ignore_ascii_case("not") => return None,
				None => Infix::Implicit,
			},
			Tok::LBracket if !matches!(lhs, MathNode::Number(_)) => Infix::Index,
			Tok::Num(_)
			| Tok::Str(_)
			| Tok::Unit(_)
			| Tok::Const(_)
			| Tok::Void
			| Tok::Dms(..)
			| Tok::LParen
			| Tok::LBrace
			| Tok::LBracket
			| Tok::Node(_) => Infix::Implicit,
			_ => return None,
		})
	}

	fn prefix(&mut self) -> Result<MathNode, ParseError> {
		let Some(tok) = self.bump() else {
			return self.unexpected();
		};
		Ok(match tok {
			Tok::Num(n) => MathNode::Number(n),
			Tok::Str(s) => MathNode::Str(s),
			Tok::Unit(u) => MathNode::Unit(u),
			Tok::Const(c) => MathNode::Constant(c),
			Tok::Void => MathNode::Void,
			Tok::Node(n) => n,
			Tok::Dms(degrees, minutes, seconds) => MathNode::Dms {
				degrees,
				minutes,
				seconds,
			},
			Tok::Op(Op::Minus | Op::Negate) => MathNode::negate(self.expr(prec::NEG)?),
			Tok::Op(Op::PlusMinus) => MathNode::prefix(PrefixOp::PlusMinus, self.expr(prec::NEG)?),
			Tok::Op(Op::Plus) => self.expr(prec::NEG)?,
			Tok::Op(Op::Hash) => MathNode::prefix(PrefixOp::Indirection, self.expr(prec::INDIRECTION)?),
			Tok::Op(Op::Angle) => MathNode::prefix(PrefixOp::Angle, self.expr(prec::ANGLE + 1)?),
			Tok::Name(name) => self.name(name)?,
			Tok::LParen => {
				let inner = self.expr(prec::ASSIGN)?;
				self.expect(&Tok::RParen, "Missing )")?;
				inner
			}
			Tok::LBrace => list_or_matrix(self.items(&Tok::RBrace, "Missing }")?),
			Tok::LBracket => self.matrix()?,
			_ => {
				self.pos -= 1;
				return self.unexpected();
			}
		})
	}

	fn name(&mut self, name: String) -> Result<MathNode, ParseError> {
		if name.eq_ignore_ascii_case("not") {
			return Ok(MathNode::prefix(PrefixOp::Not, self.expr(prec::NOT)?));
		}
		if keyword_op(&name).is_some() {
			self.pos -= 1;
			return self.unexpected();
		}
		if self.peek_token().is_some_and(|t| t.tok == Tok::LParen) {
			self.pos += 1;
			let args = self.arguments()?;
			return Ok(MathNode::Call { name, args });
		}
		Ok(MathNode::Symbol(name))
	}

	/// Call arguments after `(`, allowing omitted ones: `f(1,,3)`.
	fn arguments(&mut self) -> Result<Vec<MathNode>, ParseError> {
		let mut args = Vec::new();
		if self.peek() == Some(&Tok::RParen) {
			self.pos += 1;
			return Ok(args);
		}
		loop {
			if matches!(self.peek(), Some(Tok::Comma | Tok::RParen)) {
				args.push(MathNode::Missing);
			} else {
				args.push(self.expr(prec::ASSIGN)?);
			}
			match self.bump() {
				Some(Tok::Comma) => continue,
				Some(Tok::RParen) => return Ok(args),
				_ => {
					self.pos -= 1;
					return self.error("Missing )");
				}
			}
		}
	}

	/// Comma-separated expressions up to `close`.
	fn items(&mut self, close: &Tok, missing: &str) -> Result<Vec<MathNode>, ParseError> {
		let mut items = Vec::new();
		if self.peek() == Some(close) {
			self.pos += 1;
			return Ok(items);
		}
		loop {
			items.push(self.expr(prec::ASSIGN)?);
			match self.peek() {
				Some(Tok::Comma) => self.pos += 1,
				Some(t) if t == close => {
					self.pos += 1;
					return Ok(items);
				}
				_ => return self.error(missing),
			}
		}
	}

	/// After `[`: `[[a,b][c,d]]`, its short form `[a,b;c,d]`, or the row vector `[a,b]`.
	fn matrix(&mut self) -> Result<MathNode, ParseError> {
		if self.peek() != Some(&Tok::LBracket) {
			if self.peek() == Some(&Tok::RBracket) {
				self.pos += 1;
				return self.error("Syntax error: empty matrix");
			}
			let mut rows = vec![Vec::new()];
			loop {
				let item = self.expr(prec::ASSIGN)?;
				if let Some(row) = rows.last_mut() {
					row.push(item);
				}
				match self.bump() {
					Some(Tok::Comma) => {}
					Some(Tok::Semicolon) => rows.push(Vec::new()),
					Some(Tok::RBracket) => return Ok(MathNode::Matrix(rows)),
					other => {
						self.pos -= usize::from(other.is_some());
						return self.error("Missing ]");
					}
				}
			}
		}
		let mut rows = Vec::new();
		while self.peek() == Some(&Tok::LBracket) {
			self.pos += 1;
			let row = self.items(&Tok::RBracket, "Missing ]")?;
			if row.is_empty() {
				return self.error("Syntax error: empty matrix row");
			}
			rows.push(row);
		}
		self.expect(&Tok::RBracket, "Missing ]")?;
		Ok(MathNode::Matrix(rows))
	}
}

/// TI reads a list of equal lists as a matrix: it stores `{{1,2},{3,4}}` as `[[1,2][3,4]]`.
fn list_or_matrix(items: Vec<MathNode>) -> MathNode {
	let rows: Vec<&Vec<MathNode>> = items
		.iter()
		.filter_map(|i| match i {
			MathNode::List(r) => Some(r),
			_ => None,
		})
		.collect();
	let width = rows.first().map_or(0, |r| r.len());
	if width == 0 || rows.len() != items.len() || rows.iter().any(|r| r.len() != width) {
		return MathNode::List(items);
	}
	MathNode::Matrix(
		items
			.into_iter()
			.map(|i| match i {
				MathNode::List(r) => r,
				other => vec![other],
			})
			.collect(),
	)
}

/// Word operators.
fn keyword_op(name: &str) -> Option<BinaryOp> {
	Some(match name.to_ascii_lowercase().as_str() {
		"and" => BinaryOp::And,
		"or" => BinaryOp::Or,
		"xor" => BinaryOp::Xor,
		"nor" => BinaryOp::Nor,
		"nand" => BinaryOp::Nand,
		_ => return None,
	})
}

/// Split `Func…EndFunc` / `Prgm…EndPrgm` starting at byte `start` into its body lines.
///
/// Lines end at line breaks (TI's `\r:` included); a body that shares a line with its opening or closing word
/// (`Func:Return 1:EndFunc`) is cut at the `:`. `:` inside a line stays (`If s≠"ok":Return s`). Nested
/// `Define …=Func` blocks are counted. Returns the kind, the body lines and the byte offset after the end word.
pub(crate) fn split_block(src: &str, start: usize) -> Option<(BlockKind, Vec<String>, usize)> {
	let statements = split_statements(&src[start..]);
	let first = statements.first()?;
	let kind = match first.text.trim().to_ascii_lowercase().as_str() {
		"func" => BlockKind::Func,
		"prgm" => BlockKind::Prgm,
		_ => return None,
	};
	let mut depth = 1usize;
	let mut lines: Vec<String> = Vec::new();
	let mut new_line = true;
	for st in &statements[1..] {
		let word = st.text.trim().to_ascii_lowercase();
		if word == "endfunc" || word == "endprgm" {
			depth -= 1;
			if depth == 0 {
				return Some((kind, lines, start + st.end));
			}
		} else if word == "func" || word == "prgm" || word.ends_with("=func") || word.ends_with("=prgm") {
			depth += 1;
		}
		match lines.last_mut() {
			Some(line) if !new_line => {
				line.push(':');
				line.push_str(&st.text);
			}
			_ => lines.push(st.text.clone()),
		}
		new_line = st.line_break;
	}
	None
}

struct Statement {
	text: String,
	/// Byte offset just after the statement.
	end: usize,
	/// A line break (not a `:`) ends it.
	line_break: bool,
}

/// Statements of program text: split at line breaks and at `:` outside strings, comments and `:=`.
fn split_statements(text: &str) -> Vec<Statement> {
	let mut out = Vec::new();
	let mut current = String::new();
	let mut in_string = false;
	let mut in_comment = false;
	let mut chars = text.char_indices().peekable();
	while let Some((i, c)) = chars.next() {
		match c {
			'\r' | '\n' => {
				out.push(Statement {
					text: std::mem::take(&mut current),
					end: i,
					line_break: true,
				});
				in_string = false;
				in_comment = false;
				if c == '\r' && chars.peek().is_some_and(|&(_, n)| n == '\n') {
					chars.next();
				}
				// TI stores program lines as CR + ':'.
				if chars.peek().is_some_and(|&(_, n)| n == ':')
					&& !text[i..].trim_start_matches(['\r', '\n']).starts_with(":=")
				{
					chars.next();
				}
			}
			':' if !in_string && !in_comment && chars.peek().is_none_or(|&(_, n)| n != '=') => {
				out.push(Statement {
					text: std::mem::take(&mut current),
					end: i,
					line_break: false,
				});
			}
			_ => {
				if c == '"' && !in_comment {
					in_string = !in_string;
				}
				if c == '©' && !in_string {
					in_comment = true;
				}
				current.push(c);
			}
		}
	}
	out.push(Statement {
		text: current,
		end: text.len(),
		line_break: true,
	});
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::node::{Constant, Decimal, Number, PRODUCT, SUM};

	fn p(s: &str) -> MathNode {
		parse(s).unwrap_or_else(|e| panic!("{s}: {e}"))
	}

	fn x() -> MathNode {
		MathNode::sym("x")
	}

	#[test]
	fn precedence_follows_eos() {
		use BinaryOp::*;
		// Negation is below ^: −x^2 = −(x^2).
		assert_eq!(
			p("-x^2"),
			MathNode::negate(MathNode::binary(Pow, x(), MathNode::int(2)))
		);
		// ^ is right associative.
		assert_eq!(
			p("2^3^2"),
			MathNode::binary(
				Pow,
				MathNode::int(2),
				MathNode::binary(Pow, MathNode::int(3), MathNode::int(2))
			)
		);
		// Post operators are above ^: 4^3! = 4^(3!).
		assert_eq!(
			p("4^3!"),
			MathNode::binary(
				Pow,
				MathNode::int(4),
				MathNode::postfix(PostfixOp::Factorial, MathNode::int(3))
			)
		);
		// & is above * and below negation.
		assert_eq!(
			p("a*b&c"),
			MathNode::binary(
				Mul,
				MathNode::sym("a"),
				MathNode::binary(Concat, MathNode::sym("b"), MathNode::sym("c"))
			)
		);
		// not is below the relations, and is below not.
		assert_eq!(
			p("not x<2 and y"),
			MathNode::binary(
				And,
				MathNode::prefix(PrefixOp::Not, MathNode::binary(Lt, x(), MathNode::int(2))),
				MathNode::sym("y")
			)
		);
		// | is below and; → is lowest of the expression operators.
		assert_eq!(
			p("x+1|x=3 and y=2"),
			MathNode::binary(
				With,
				MathNode::binary(Add, x(), MathNode::int(1)),
				MathNode::binary(
					And,
					MathNode::binary(Eq, x(), MathNode::int(3)),
					MathNode::binary(Eq, MathNode::sym("y"), MathNode::int(2))
				)
			)
		);
		assert_eq!(
			p("x^3→f(x)"),
			MathNode::binary(
				Store,
				MathNode::binary(Pow, x(), MathNode::int(3)),
				MathNode::call("f", vec![x()])
			)
		);
		// xor is below or.
		assert!(matches!(p("a or b xor c"), MathNode::Binary { op: Xor, .. }));
		// ⇔ is below ⇒.
		assert!(matches!(p("a⇒b⇔c"), MathNode::Binary { op: Iff, .. }));
	}

	#[test]
	fn implied_multiplication() {
		use BinaryOp::*;
		assert_eq!(p("2x"), MathNode::binary(Mul, MathNode::int(2), x()));
		// A name followed by ( is a call, not a product (reference guide p. 258).
		assert_eq!(
			p("a(b+c)"),
			MathNode::call("a", vec![MathNode::binary(Add, MathNode::sym("b"), MathNode::sym("c"))])
		);
		assert_eq!(
			p("2(3+4)"),
			MathNode::binary(
				Mul,
				MathNode::int(2),
				MathNode::binary(Add, MathNode::int(3), MathNode::int(4))
			)
		);
		// Implied multiplication has the precedence of *, so 2x^2 = 2·x² and 1/2x = (1/2)·x.
		assert_eq!(
			p("2x^2"),
			MathNode::binary(Mul, MathNode::int(2), MathNode::binary(Pow, x(), MathNode::int(2)))
		);
		assert_eq!(
			p("1/2x"),
			MathNode::binary(Mul, MathNode::binary(Div, MathNode::int(1), MathNode::int(2)), x())
		);
		// Multi-letter names are one name.
		assert_eq!(p("4ac"), MathNode::binary(Mul, MathNode::int(4), MathNode::sym("ac")));
		// TI's negation sign multiplies when it follows an operand.
		assert_eq!(
			p("2\u{2212}3"),
			MathNode::binary(Mul, MathNode::int(2), MathNode::negate(MathNode::int(3)))
		);
		// ...while ASCII - subtracts.
		assert_eq!(p("2-3"), MathNode::binary(Sub, MathNode::int(2), MathNode::int(3)));
		assert_eq!(
			p("(u-v)(u+v)"),
			MathNode::binary(
				Mul,
				MathNode::binary(Sub, MathNode::sym("u"), MathNode::sym("v")),
				MathNode::binary(Add, MathNode::sym("u"), MathNode::sym("v"))
			)
		);
		assert_eq!(
			p("3_m"),
			MathNode::binary(Mul, MathNode::int(3), MathNode::Unit("m".into()))
		);
	}

	#[test]
	fn literals_and_templates() {
		assert_eq!(p("[1,2,3]"), p("[[1,2,3]]"));
		assert_eq!(p("{}"), MathNode::List(vec![]));
		// A list of equal lists is a matrix, as TI stores it; unequal ones stay a list.
		assert_eq!(p("{{1,2},{3,4}}"), p("[[1,2][3,4]]"));
		assert_eq!(p("{{1}}"), p("[[1]]"));
		assert!(matches!(p("{{1,2},{3}}"), MathNode::List(_)));
		assert!(matches!(p("{{},{}}"), MathNode::List(_)));
		assert_eq!(
			p("amortTbl(1,,2)"),
			MathNode::call("amortTbl", vec![MathNode::int(1), MathNode::Missing, MathNode::int(2)])
		);
		assert_eq!(
			p("Σ(n,n,3,7)"),
			MathNode::call(
				SUM,
				vec![
					MathNode::sym("n"),
					MathNode::sym("n"),
					MathNode::int(3),
					MathNode::int(7)
				]
			)
		);
		assert!(matches!(p("Π(1/n,n,1,5)"), MathNode::Call { ref name, .. } if name == PRODUCT));
		assert_eq!(p("sqrt(4)"), p("√(4)"));
		assert_eq!(p("@e^1"), p("\u{F03F}^1"));
		assert_eq!(p("ℯ^1"), p("\u{F03F}^1"));
		assert_eq!(p("x<=1"), p("x≤1"));
		assert_eq!(p("x/=1"), p("x≠1"));
		assert_eq!(p("a=:b"), p("a→b"));
		assert_eq!(p("x►Rect"), p("x▶Rect"));
		assert_eq!(p("{1,void}"), MathNode::List(vec![MathNode::int(1), MathNode::Void]));
		assert_eq!(
			p("1.5"),
			MathNode::Number(Number::Float(Decimal::new(15u32.into(), -1)))
		);
	}

	#[test]
	fn statements() {
		assert!(matches!(p("Define f(x)=x^2"), MathNode::Define { access: None, .. }));
		assert!(matches!(
			p("Define LibPub z(x)=3*x^2-x"),
			MathNode::Define {
				access: Some(LibraryAccess::Public),
				..
			}
		));
		assert_eq!(
			p("DelVar a,b"),
			MathNode::Command {
				name: "DelVar".into(),
				args: vec![MathNode::sym("a"), MathNode::sym("b")]
			}
		);
		assert_eq!(
			p("ClearAZ"),
			MathNode::Command {
				name: "ClearAZ".into(),
				args: vec![]
			}
		);
		// TI's stored name starts with its own F.
		assert_eq!(
			p("\u{F021}Test_2Samp 2,5"),
			MathNode::Command {
				name: "FTest_2Samp".into(),
				args: vec![MathNode::int(2), MathNode::int(5)]
			}
		);
		assert!(matches!(p("1→a: 2→b: g(a,b)"), MathNode::Statements(ref s) if s.len() == 3));
		assert!(matches!(
			p("a:=5"),
			MathNode::Binary {
				op: BinaryOp::Assign,
				..
			}
		));
	}

	#[test]
	fn program_blocks() {
		let d = p("Define g(x)=Func\nIf x<0 Then\nReturn -x\nElse\nReturn x\nEndIf\nEndFunc");
		let MathNode::Define { body, .. } = d else { panic!() };
		assert_eq!(
			*body,
			MathNode::Block {
				kind: BlockKind::Func,
				lines: vec!["If x<0 Then", "Return -x", "Else", "Return x", "EndIf"]
					.into_iter()
					.map(String::from)
					.collect()
			}
		);
		// Stored form: CR + ':' between lines; ':' inside a line and in comments stays.
		let b = p("Prgm\r:©a: b\r:x:=1:y:=2\r:If s≠\"ok\":Return s\r:EndPrgm");
		assert_eq!(
			b,
			MathNode::Block {
				kind: BlockKind::Prgm,
				lines: vec!["©a: b", "x:=1:y:=2", "If s≠\"ok\":Return s"]
					.into_iter()
					.map(String::from)
					.collect()
			}
		);
		// A one-line block is cut at the colons next to its keywords.
		assert_eq!(
			p("Prgm:aafetch\\fetch(keyword):EndPrgm"),
			MathNode::Block {
				kind: BlockKind::Prgm,
				lines: vec!["aafetch\\fetch(keyword)".to_owned()]
			}
		);
		// Nested definitions.
		let n = p("Func\r:Define h(m)=Func\r:Return m\r:EndFunc\r:Return h(2)\r:EndFunc");
		let MathNode::Block { lines, .. } = n else { panic!() };
		assert_eq!(lines.len(), 4);
		// Statements may follow the block.
		assert!(matches!(p("Define f()=Func:Return 1:EndFunc:f()"), MathNode::Statements(ref s) if s.len() == 2));
	}

	#[test]
	fn statistics_commands_take_an_empty_place() {
		for text in ["OneVar a,,c,{1}", "SinReg a,b,,,c,{1}", "TwoVar a,b,"] {
			let n = parse(text).expect("valid");
			assert_eq!(crate::to_linear(&n), text);
		}
		assert!(matches!(parse("OneVar a,,c:Disp 1"), Ok(MathNode::Statements(s)) if s.len() == 2));
		for text in ["Disp 1,,2", "Disp 1,", "OneVar ,a", "tTest 2,a,,0"] {
			assert!(parse(text).is_err(), "{text}");
		}
	}

	#[test]
	fn errors_name_the_missing_bracket() {
		assert_eq!(parse("(1+2").unwrap_err().message, "Missing )");
		assert_eq!(parse("f(1,2").unwrap_err().message, "Missing )");
		assert_eq!(parse("{1,2").unwrap_err().message, "Missing }");
		assert_eq!(parse("[[1,2]").unwrap_err().message, "Missing ]");
		assert_eq!(parse("[1,2;3").unwrap_err().message, "Missing ]");
		assert!(parse("[1,2;]").is_err() && parse("[]").is_err() && parse("{1;2}").is_err());
		assert_eq!(parse("2c[]").unwrap_err().message, "Syntax error");
		// The short form of a matrix is the same matrix.
		assert_eq!(parse("[1,2;3,4]"), parse("[[1,2][3,4]]"));
		assert_eq!(parse("det([1,x+1;3,4])"), parse("det([[1,x+1][3,4]])"));
		assert_eq!(parse("[1;2;3]"), parse("[[1][2][3]]"));
		assert_eq!(parse("1+2)").unwrap_err().message, "Too many )");
		assert!(parse("").is_err());
		assert!(parse("1+").is_err());
		assert!(parse("x and").is_err());
	}

	#[test]
	fn deep_nesting_is_refused_not_overflowed() {
		// Pasted or typed brackets once recursed until the stack overflowed.
		for deep in [
			format!("{}1{}", "(".repeat(100_000), ")".repeat(100_000)),
			format!("{}x", "\u{2212}".repeat(100_000)),
			format!("{}2", "2^".repeat(100_000)),
			format!("{}1{}", "1/(".repeat(100_000), ")".repeat(100_000)),
			format!("{}1{}", "f(".repeat(100_000), ")".repeat(100_000)),
		] {
			assert_eq!(parse(&deep).unwrap_err().message, "Too deeply nested");
		}
		let horner = |n: usize| format!("{}1{}", "1+x*(".repeat(n), ")".repeat(n));
		assert!(parse(&horner(21)).is_ok());
		assert_eq!(parse(&horner(22)).unwrap_err().message, "Too deeply nested");
	}

	#[test]
	fn long_operator_chains_are_refused_not_overflowed() {
		// A pasted sum is a left-leaning tree as deep as it is long, and the printer walks it recursively.
		for chain in [
			vec!["1"; 20_000].join("+"),
			vec!["x"; 20_000].join(" "),
			format!("x{}", "!".repeat(20_000)),
			format!("{{{}}}", vec!["1"; 20_000].join("+")),
		] {
			match parse(&chain) {
				Ok(node) => assert!(!crate::printer::to_linear(&node).is_empty()),
				Err(e) => assert_eq!(e.message, "Too deeply nested"),
			}
		}
		// Chains that stack along one path are as deep as their total: none may pass the limit.
		let ones = |n: usize, op: &str| vec!["1"; n].join(op);
		for stacked in [
			format!("({})+{}", ones(MAX_HEIGHT, "+"), ones(MAX_HEIGHT, "+")),
			format!("1+{}+{}", ones(MAX_HEIGHT, "*"), ones(MAX_HEIGHT, "+")),
			format!(
				"(({})+{})+{}",
				ones(MAX_HEIGHT, "+"),
				ones(MAX_HEIGHT, "+"),
				ones(MAX_HEIGHT, "+")
			),
		] {
			assert_eq!(parse(&stacked).unwrap_err().message, "Too deeply nested");
		}
		// A long sum that is allowed prints, and a list of many short sums is no tall tree.
		let sum = vec!["1"; MAX_HEIGHT].join("+");
		assert_eq!(crate::printer::to_linear(&p(&sum)), sum);
		let list = format!("{{{}}}", vec!["1+2"; 5000].join(","));
		assert!(parse(&list).is_ok());
		assert_eq!(
			parse(&vec!["1"; MAX_HEIGHT + 1].join("+")).unwrap_err().message,
			"Too deeply nested"
		);
	}

	#[test]
	fn constants() {
		assert_eq!(p("true"), MathNode::Constant(Constant::True));
		assert_eq!(p("@i"), MathNode::Constant(Constant::I));
		// A plain i or e is a variable.
		assert_eq!(p("i"), MathNode::sym("i"));
		assert_eq!(p("e"), MathNode::sym("e"));
	}
}
