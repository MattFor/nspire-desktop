//! Program text to statements: lines split at `:` and line breaks, comments dropped, blocks matched, each
//! expression parsed by [`nspire_math::parse`]. Errors carry TI 6.3's messages and the body line they are on.

use crate::error::{self, Error};
use nspire_cas::CasError;
use nspire_math::MathNode;

/// One statement and the body line (0-based) it starts on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stmt {
	pub line: usize,
	pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Kind {
	/// An expression, store, `Define`, command or call.
	Expr(MathNode),
	Disp(Vec<MathNode>),
	Local(Vec<String>),
	If {
		/// `(line, condition, block)` for `If` and each `ElseIf`.
		arms: Vec<(usize, MathNode, Vec<Stmt>)>,
		els: Option<Vec<Stmt>>,
	},
	/// `If condition` without `Then`: the next statement only.
	IfLine(MathNode, Box<Stmt>),
	For {
		var: String,
		start: MathNode,
		end: MathNode,
		step: Option<MathNode>,
		body: Vec<Stmt>,
	},
	While(MathNode, Vec<Stmt>),
	Loop(Vec<Stmt>),
	Try(Vec<Stmt>, Vec<Stmt>),
	Lbl(String),
	Goto(String),
	Return(Option<MathNode>),
	Exit,
	Cycle,
	Stop,
	ClrErr,
	PassErr,
	/// `Request` (`string` false) and `RequestStr`.
	Request {
		prompt: MathNode,
		target: MathNode,
		flag: Option<MathNode>,
		status: Option<String>,
		string: bool,
	},
	Text(MathNode, Option<MathNode>),
	/// `Wait seconds`.
	Wait(MathNode),
	/// `DispAt line, values…`.
	DispAt(Vec<MathNode>),
}

/// A statement as text.
#[derive(Debug)]
struct Raw {
	line: usize,
	text: String,
}

/// Statements of body lines: split at `:` outside strings and comments (not `:=`), `©` comments and blank
/// statements dropped, leading indentation trimmed.
fn split(lines: &[String]) -> Vec<Raw> {
	let mut out = Vec::new();
	for (line, text) in lines.iter().enumerate() {
		let mut current = String::new();
		let mut in_string = false;
		let mut chars = text.chars().peekable();
		while let Some(c) = chars.next() {
			match c {
				'"' => {
					in_string = !in_string;
					current.push(c);
				}
				'©' if !in_string => break,
				':' if !in_string && chars.peek() != Some(&'=') => {
					out.push(Raw {
						line,
						text: std::mem::take(&mut current),
					});
				}
				_ => current.push(c),
			}
		}
		out.push(Raw { line, text: current });
	}
	out.retain(|r| !r.text.trim().is_empty());
	for r in &mut out {
		r.text = r.text.trim().to_owned();
	}
	out
}

/// The statement's first word when it is a TI-Basic keyword, lowercase.
fn keyword(text: &str) -> Option<String> {
	let end = text
		.find(|c: char| !(c.is_alphanumeric() || c == '_'))
		.unwrap_or(text.len());
	let word = text[..end].to_lowercase();
	const WORDS: &[&str] = &[
		"if",
		"then",
		"elseif",
		"else",
		"endif",
		"for",
		"endfor",
		"while",
		"endwhile",
		"loop",
		"endloop",
		"try",
		"endtry",
		"lbl",
		"goto",
		"return",
		"exit",
		"cycle",
		"stop",
		"local",
		"disp",
		"clrerr",
		"passerr",
		"request",
		"requeststr",
		"text",
		"wait",
		"dispat",
		"endprgm",
		"endfunc",
	];
	// `Disp(x)` and `If(` stay keywords; `text:=1` or `If2` do not.
	let rest = text[end..].trim_start();
	let assigned = rest.starts_with(":=") || rest.starts_with('→');
	(WORDS.contains(&word.as_str()) && !assigned).then_some(word)
}

/// The block a parser is inside, for TI's mismatch messages.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Open {
	Top,
	If,
	For,
	While,
	Loop,
	Try,
}

impl Open {
	fn end_word(self) -> &'static str {
		match self {
			Open::Top => "",
			Open::If => "endif",
			Open::For => "endfor",
			Open::While => "endwhile",
			Open::Loop => "endloop",
			Open::Try => "endtry",
		}
	}

	fn expected(self) -> CasError {
		match self {
			Open::If => error::EXPECTED_ENDIF,
			Open::For => error::EXPECTED_ENDFOR,
			Open::While => error::EXPECTED_ENDWHILE,
			Open::Loop => error::EXPECTED_ENDLOOP,
			Open::Try => error::EXPECTED_ENDTRY,
			Open::Top => error::BLOCK,
		}
	}
}

/// What ended a block.
enum End {
	/// The block's own end word.
	Closed,
	/// `ElseIf condition Then` inside an `If` block.
	ElseIf(usize, MathNode),
	/// `Else` inside an `If` or `Try` block.
	Else,
	/// The end of the body.
	Eof,
}

/// Blocks nested deeper than this are refused: the parser and compiler recurse per level, and a document from
/// anyone must not overflow the stack. The limit is the app's: TI 6.3 takes 256 levels (session S4).
const MAX_NESTING: usize = 32;

struct Parser {
	raw: Vec<Raw>,
	pos: usize,
	depth: usize,
	/// The line after the last body line, where TI's `EndPrgm`/`EndFunc` is.
	end_line: usize,
}

/// Parses the body lines of a `Prgm` or `Func`.
pub(crate) fn parse(lines: &[String]) -> Result<Vec<Stmt>, Error> {
	let mut p = Parser {
		raw: split(lines),
		pos: 0,
		depth: 0,
		end_line: lines.len(),
	};
	let (body, _) = p.block(Open::Top)?;
	Ok(body)
}

fn at(line: usize, error: CasError) -> Error {
	Error {
		error,
		line: Some(line),
		program: None,
	}
}

/// An expression; a parse failure becomes TI's message where one matches, else `Syntax error`.
fn expr(line: usize, text: &str) -> Result<MathNode, Error> {
	nspire_math::parse(text).map_err(|e| at(line, error::syntax(&e.message)))
}

/// `word args` parsed as the command `word` (`For k,1,n` → its arguments).
fn command_args(line: usize, text: &str) -> Result<Vec<MathNode>, Error> {
	match expr(line, text)? {
		MathNode::Command { args, .. } => Ok(args),
		// `Disp(x)`: a call with the command's name.
		MathNode::Call { args, .. } => Ok(args),
		_ => Err(at(line, error::syntax(""))),
	}
}

fn arity(line: usize, args: &[MathNode], min: usize, max: usize) -> Result<(), Error> {
	if args.len() < min {
		return Err(at(line, CasError::ti(930)));
	}
	if args.len() > max {
		return Err(at(line, CasError::ti(940)));
	}
	Ok(())
}

/// Splits a trailing `Then` off a condition.
fn strip_then(text: &str) -> Option<&str> {
	let t = text.trim_end();
	let n = t.len().checked_sub(4)?;
	let (head, tail) = (t.get(..n)?, t.get(n..)?);
	let boundary = head.chars().last().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
	(tail.eq_ignore_ascii_case("then") && boundary).then_some(head)
}

fn rest(text: &str, word: &str) -> String {
	text[word.len()..].trim().to_owned()
}

/// A TI name as `Lbl`, `Goto` and `Local` take it.
pub(crate) fn valid_name(s: &str) -> bool {
	let n = s.chars().count();
	(1..=16).contains(&n)
		&& s.starts_with(|c: char| c.is_alphabetic() || c == '_')
		&& s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

impl Parser {
	fn peek_word(&self) -> Option<String> {
		self.raw.get(self.pos).and_then(|r| keyword(&r.text))
	}

	/// Statements up to the end of block `open`.
	fn block(&mut self, open: Open) -> Result<(Vec<Stmt>, End), Error> {
		let mut out = Vec::new();
		while let Some(r) = self.raw.get(self.pos) {
			let line = r.line;
			match keyword(&r.text).as_deref() {
				Some(w @ ("endif" | "endfor" | "endwhile" | "endloop" | "endtry" | "endprgm" | "endfunc")) => {
					if w == open.end_word() {
						self.pos += 1;
						return Ok((out, End::Closed));
					}
					return Err(at(
						line,
						match (open, w) {
							(Open::Top, "endif") => error::MISSING_IF,
							(Open::Top, "endfor") => error::MISSING_FOR,
							(Open::Top, "endwhile") => error::MISSING_WHILE,
							(Open::Top, "endloop") => error::MISSING_LOOP,
							(Open::Top, "endtry") => error::MISSING_TRY,
							_ => open.expected(),
						},
					));
				}
				Some("elseif") => {
					if open != Open::If {
						return Err(at(line, error::ELSEIF_OUTSIDE));
					}
					let text = rest(&r.text, "ElseIf");
					self.pos += 1;
					let cond = match strip_then(&text) {
						Some(c) => c.to_owned(),
						None if self.peek_word().as_deref() == Some("then") => {
							self.pos += 1;
							text
						}
						None => return Err(at(line, error::THEN_MISSING)),
					};
					return Ok((out, End::ElseIf(line, expr(line, &cond)?)));
				}
				Some("else") => {
					if !matches!(open, Open::If | Open::Try) {
						return Err(at(line, error::ELSE_OUTSIDE));
					}
					self.pos += 1;
					return Ok((out, End::Else));
				}
				Some("then") => return Err(at(line, error::THEN_OUTSIDE)),
				_ => out.push(self.statement()?),
			}
		}
		if open == Open::Top {
			Ok((out, End::Eof))
		} else {
			Err(at(self.end_line, open.expected()))
		}
	}

	/// One statement, a whole block for block openers; `Recursion too deep` past [`MAX_NESTING`] levels (the app's
	/// limit and message; TI 6.3 takes 256 levels, session S4).
	fn statement(&mut self) -> Result<Stmt, Error> {
		if self.depth == MAX_NESTING {
			return Err(at(self.raw[self.pos].line, error::RECURSION));
		}
		self.depth += 1;
		let s = self.statement_inner();
		self.depth -= 1;
		s
	}

	fn statement_inner(&mut self) -> Result<Stmt, Error> {
		let r = &self.raw[self.pos];
		let (line, text) = (r.line, r.text.clone());
		self.pos += 1;
		let word = keyword(&text);
		let kind = match word.as_deref() {
			Some("if") => self.if_block(line, &text)?,
			Some("for") => {
				let args = command_args(line, &text)?;
				arity(line, &args, 3, 4)?;
				let var = match &args[0] {
					MathNode::Symbol(v) => v.clone(),
					_ => return Err(at(line, CasError::ti(140))),
				};
				let (body, _) = self.block(Open::For)?;
				let mut a = args.into_iter().skip(1);
				Kind::For {
					var,
					start: a.next().unwrap_or(MathNode::Void),
					end: a.next().unwrap_or(MathNode::Void),
					step: a.next(),
					body,
				}
			}
			Some("while") => {
				let cond = expr(line, &rest(&text, "While"))?;
				Kind::While(cond, self.block(Open::While)?.0)
			}
			Some("loop") => Kind::Loop(self.block(Open::Loop)?.0),
			Some("try") => {
				let (body, end) = self.block(Open::Try)?;
				if !matches!(end, End::Else) {
					return Err(at(line, error::ELSE_MISSING_TRY));
				}
				let (handler, _) = self.block(Open::Try)?;
				Kind::Try(body, handler)
			}
			Some(w @ ("lbl" | "goto")) => {
				let name = rest(&text, w);
				if !valid_name(&name) {
					return Err(at(line, error::INVALID_LABEL));
				}
				if w == "lbl" { Kind::Lbl(name) } else { Kind::Goto(name) }
			}
			Some("return") => {
				let r = rest(&text, "Return");
				Kind::Return(if r.is_empty() { None } else { Some(expr(line, &r)?) })
			}
			Some("exit") => Kind::Exit,
			Some("cycle") => Kind::Cycle,
			Some("stop") => Kind::Stop,
			Some("clrerr") => Kind::ClrErr,
			Some("passerr") => Kind::PassErr,
			Some("local") => {
				let names: Vec<String> = rest(&text, "Local").split(',').map(|s| s.trim().to_owned()).collect();
				if names.iter().any(|n| !valid_name(n)) {
					return Err(at(line, CasError::ti(610)));
				}
				Kind::Local(names)
			}
			Some("disp") => Kind::Disp(command_args(line, &text)?),
			Some(w @ ("request" | "requeststr")) => {
				let args = command_args(line, &text)?;
				let string = w == "requeststr";
				arity(line, &args, 2, if string { 3 } else { 4 })?;
				let mut a = args.into_iter();
				let prompt = a.next().unwrap_or(MathNode::Void);
				let target = a.next().unwrap_or(MathNode::Void);
				if !matches!(target, MathNode::Symbol(_)) && !(matches!(target, MathNode::Call { .. }) && !string) {
					return Err(at(line, CasError::ti(140)));
				}
				let flag = a.next();
				let status = match a.next() {
					Some(MathNode::Symbol(s)) => Some(s),
					Some(_) => return Err(at(line, CasError::ti(140))),
					None => None,
				};
				Kind::Request {
					prompt,
					target,
					flag,
					status,
					string,
				}
			}
			Some("text") => {
				let args = command_args(line, &text)?;
				arity(line, &args, 1, 2)?;
				let mut a = args.into_iter();
				Kind::Text(a.next().unwrap_or(MathNode::Void), a.next())
			}
			Some("wait") => {
				let args = command_args(line, &text)?;
				arity(line, &args, 1, 1)?;
				Kind::Wait(args.into_iter().next().unwrap_or(MathNode::Void))
			}
			Some("dispat") => {
				let args = command_args(line, &text)?;
				arity(line, &args, 2, usize::MAX)?;
				Kind::DispAt(args)
			}
			_ if is_block_define(&text) => Kind::Expr(self.define_block(line, text)?),
			_ => Kind::Expr(expr(line, &text)?),
		};
		Ok(Stmt { line, kind })
	}

	fn if_block(&mut self, line: usize, text: &str) -> Result<Kind, Error> {
		let cond_text = rest(text, "If");
		let (cond_text, block) = match strip_then(&cond_text) {
			Some(c) => (c.to_owned(), true),
			None if self.peek_word().as_deref() == Some("then") => {
				self.pos += 1;
				(cond_text, true)
			}
			None => (cond_text, false),
		};
		let cond = expr(line, &cond_text)?;
		if !block {
			if self.raw.get(self.pos).is_none() {
				return Err(at(self.end_line, error::BLOCK));
			}
			return Ok(Kind::IfLine(cond, Box::new(self.statement()?)));
		}
		let mut arms = Vec::new();
		let (mut arm_line, mut arm_cond) = (line, cond);
		loop {
			let (body, end) = self.block(Open::If)?;
			arms.push((arm_line, arm_cond, body));
			match end {
				End::ElseIf(l, c) => (arm_line, arm_cond) = (l, c),
				End::Else => {
					let (els, end) = self.block(Open::If)?;
					if !matches!(end, End::Closed) {
						return Err(at(self.end_line, error::EXPECTED_ENDIF));
					}
					return Ok(Kind::If { arms, els: Some(els) });
				}
				End::Closed => return Ok(Kind::If { arms, els: None }),
				End::Eof => return Err(at(self.end_line, error::EXPECTED_ENDIF)),
			}
		}
	}

	/// `Define f(x)=Func` … `EndFunc` inside a body: the statements up to the matching end, parsed as one entry.
	fn define_block(&mut self, line: usize, first: String) -> Result<MathNode, Error> {
		let mut text = first;
		let mut depth = 1;
		while let Some(r) = self.raw.get(self.pos) {
			self.pos += 1;
			text.push_str("\r:");
			text.push_str(&r.text);
			match keyword(&r.text).as_deref() {
				Some("endfunc" | "endprgm") => depth -= 1,
				_ if is_block_define(&r.text) => depth += 1,
				_ => {}
			}
			if depth == 0 {
				return expr(line, &text);
			}
		}
		Err(at(self.end_line, error::BLOCK))
	}
}

/// `Define … = Func` or `= Prgm` with the block on the following lines.
fn is_block_define(text: &str) -> bool {
	let lower = text.to_lowercase();
	lower.starts_with("define") && {
		let t = lower.trim_end();
		(t.ends_with("func") || t.ends_with("prgm"))
			&& t.trim_end_matches("func").trim_end_matches("prgm").ends_with('=')
	}
}

/// The block depth of each line, as TI's CX II editor indents: lines inside `If…Then`, `For`, `While`, `Loop` and
/// `Try` blocks one level deeper, an end word, `Else` and `ElseIf` level with their opening line.
pub fn indent_levels(lines: &[String]) -> Vec<usize> {
	let mut depth = 0usize;
	lines
		.iter()
		.enumerate()
		.map(|(i, text)| {
			let words: Vec<String> = split(std::slice::from_ref(text))
				.iter()
				.filter_map(|r| keyword(&r.text).map(|w| (w, r.text.clone())))
				.map(|(w, t)| {
					if w == "if" && strip_then(&t).is_none() && !then_follows(lines, i) {
						String::new()
					} else {
						w
					}
				})
				.collect();
			let first = words.first().map(String::as_str);
			let level = match first {
				Some("endif" | "endfor" | "endwhile" | "endloop" | "endtry" | "else" | "elseif") => {
					depth.saturating_sub(1)
				}
				_ => depth,
			};
			for w in &words {
				match w.as_str() {
					"if" | "for" | "while" | "loop" | "try" => depth += 1,
					"endif" | "endfor" | "endwhile" | "endloop" | "endtry" => depth = depth.saturating_sub(1),
					_ => {}
				}
			}
			level
		})
		.collect()
}

/// `If cond` with `Then` alone on the next line.
fn then_follows(lines: &[String], i: usize) -> bool {
	lines
		.get(i + 1)
		.is_some_and(|l| keyword(l.trim()).as_deref() == Some("then"))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn lines(src: &str) -> Vec<String> {
		src.lines().map(String::from).collect()
	}

	fn message(src: &str) -> (Option<usize>, String) {
		let e = parse(&lines(src)).expect_err(src);
		(e.line, e.error.display())
	}

	#[test]
	fn splits_statements_and_comments() {
		let r = split(&lines("  Local a:a:=1 ©note: here\n\nDisp \"x:y\",a ©c"));
		let t: Vec<(usize, &str)> = r.iter().map(|r| (r.line, r.text.as_str())).collect();
		assert_eq!(t, [(0, "Local a"), (0, "a:=1"), (2, "Disp \"x:y\",a")]);
	}

	#[test]
	fn blocks_nest() {
		let src = "For k,1,n\n  If k>2 Then\n    Disp k\n  ElseIf k=1 Then\n    Cycle\n  Else\n    Exit\n  EndIf\nEndFor\nWhile true:Loop:Exit:EndLoop:EndWhile\nTry\n1/0\nElse\nClrErr\nEndTry\nIf a=1:Disp 2";
		let body = parse(&lines(src)).unwrap();
		assert_eq!(body.len(), 4);
		let Kind::For {
			var, step, body: inner, ..
		} = &body[0].kind
		else {
			panic!()
		};
		assert_eq!((var.as_str(), step.is_none(), inner.len()), ("k", true, 1));
		let Kind::If { arms, els } = &inner[0].kind else {
			panic!()
		};
		assert_eq!((arms.len(), arms[1].0, els.as_ref().map(Vec::len)), (2, 3, Some(1)));
		assert!(
			matches!(&body[2].kind, Kind::Try(b, h) if b.len() == 1 && h == &[Stmt { line: 13, kind: Kind::ClrErr }])
		);
		assert!(matches!(&body[3].kind, Kind::IfLine(_, s) if matches!(s.kind, Kind::Disp(_))));
	}

	#[test]
	fn ti_messages_at_the_line() {
		assert_eq!(
			message("If x>0 Then\nDisp 1\nEndFor"),
			(
				Some(2),
				"Error: Expected EndIf but found a different End statement".into()
			)
		);
		assert_eq!(
			message("For k,1,3\nDisp k"),
			(
				Some(2),
				"Error: Expected EndFor but found a different End statement".into()
			)
		);
		assert_eq!(message("Disp 1\nEndIf"), (Some(1), "Error: Missing If..Then".into()));
		assert_eq!(message("EndWhile"), (Some(0), "Error: Missing While".into()));
		assert_eq!(
			message("Else"),
			(
				Some(0),
				"Error: Else invalid outside of blocks: If..Then..EndIf or Try..EndTry".into()
			)
		);
		assert_eq!(
			message("ElseIf a Then"),
			(
				Some(0),
				"Error: ElseIf invalid outside of block: If..Then..EndIf".into()
			)
		);
		assert_eq!(
			message("Then"),
			(Some(0), "Error: Then invalid outside of block: If..EndIf".into())
		);
		assert_eq!(
			message("If a Then\nElseIf b\nEndIf"),
			(Some(1), "Error: Then missing in block: ElseIf..".into())
		);
		assert_eq!(
			message("Try\nDisp 1\nEndTry"),
			(Some(0), "Error: Else missing in block: Try..EndTry".into())
		);
		assert_eq!(message("Lbl 1a"), (Some(0), "Error: Invalid label".into()));
		assert_eq!(
			message("Local a,2"),
			(Some(0), "Error: Invalid variable name in a Local statement".into())
		);
		assert_eq!(message("For k,1"), (Some(0), "Error: Too few arguments".into()));
		assert_eq!(message("Disp (1"), (Some(0), "Error: Missing )".into()));
	}

	#[test]
	fn then_on_its_own_line_and_keywords_as_names() {
		let body = parse(&lines("If a\nThen\nDisp 1\nEndIf\ntext:=2")).unwrap();
		assert!(matches!(body[0].kind, Kind::If { .. }));
		assert!(matches!(body[1].kind, Kind::Expr(MathNode::Binary { .. })));
	}

	#[test]
	fn indents_like_the_cx_ii_editor() {
		let src = "Local k\nFor k,1,3\nIf k>1 Then\nDisp k\nElse\nIf k=0:Disp 0\nEndIf\nTry:Disp 1\nElse\nClrErr\nEndTry\nEndFor\nEndIf";
		assert_eq!(indent_levels(&lines(src)), [0, 0, 1, 2, 1, 2, 1, 1, 1, 2, 1, 0, 0]);
	}

	#[test]
	fn deep_nesting_is_an_error_not_a_crash() {
		// On a spawned thread's default 2 MiB stack (a debug If level takes about 35 KB): a document may nest
		// anything.
		let compile = |src: String| {
			std::thread::Builder::new()
				.stack_size(2 << 20)
				.spawn(move || {
					crate::compile(&lines(&src))
						.map(|_| ())
						.map_err(|e| (e.line, e.error.code()))
				})
				.unwrap()
				.join()
				.unwrap()
		};
		let nest = |open: &str, close: &str, n: usize| {
			compile(format!(
				"{}Disp 1\n{}",
				format!("{open}\n").repeat(n),
				format!("{close}\n").repeat(n)
			))
		};
		for (open, close) in [
			("While true", "EndWhile"),
			("If true Then", "EndIf"),
			("Try", "Else\nEndTry"),
		] {
			// The innermost statement is a level too.
			assert_eq!(nest(open, close, MAX_NESTING - 1), Ok(()), "{open}");
			assert_eq!(nest(open, close, 10_000), Err((Some(MAX_NESTING), 860)), "{open}");
		}
		assert_eq!(nest("If true", "", 10_000), Err((Some(MAX_NESTING), 860)));
		// ElseIf arms do not nest: a long menu chain compiles.
		let arms = |n: usize| {
			let tail: String = (1..n).map(|i| format!("ElseIf x={i} Then\nDisp {i}\n")).collect();
			compile(format!("If x=0 Then\nDisp 0\n{tail}EndIf"))
		};
		assert_eq!(arms(40), Ok(()));
		assert_eq!(arms(10_000), Ok(()));
	}

	#[test]
	fn nested_define_block() {
		let body = parse(&lines("Define g(m)=Func\nReturn m\nEndFunc\nDisp g(2)")).unwrap();
		assert!(
			matches!(&body[0].kind, Kind::Expr(MathNode::Define { body, .. }) if matches!(**body, MathNode::Block { .. }))
		);
		assert_eq!(body[1].line, 3);
	}
}
