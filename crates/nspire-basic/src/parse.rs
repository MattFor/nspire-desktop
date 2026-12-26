//! Program text to instructions: lines split at `:` and line breaks, comments dropped, each expression parsed by
//! [`nspire_math::parse`], blocks matched on a stack and compiled to jumps (so `Goto`, `Exit` and `Cycle` are plain
//! jumps). Nothing recurses per block: a document from anyone may nest them as deep as it likes. Errors carry TI
//! 6.3's messages and the body line they are on.

use crate::draw;
use crate::error::{self, Error};
use nspire_cas::CasError;
use nspire_math::MathNode;

#[derive(Debug, Clone)]
pub(crate) enum Op {
	Expr(MathNode),
	Disp(Vec<MathNode>),
	Local(Vec<String>),
	JumpUnless(MathNode, usize),
	Jump(usize),
	ForInit {
		var: String,
		start: MathNode,
		end: MathNode,
		step: Option<MathNode>,
		slot: usize,
		exit: usize,
	},
	ForNext {
		var: String,
		slot: usize,
		body: usize,
	},
	Try(usize),
	EndTry,
	Return(Option<MathNode>),
	Stop,
	ClrErr,
	PassErr,
	Request {
		prompt: MathNode,
		target: MathNode,
		flag: Option<MathNode>,
		status: Option<String>,
		string: bool,
	},
	Text(MathNode, Option<MathNode>),
	Wait(MathNode),
	DispAt(Vec<MathNode>),
	/// A drawing command by its lowercase name.
	Draw(String, Vec<MathNode>),
	Fail(CasError),
	Nop,
}

#[derive(Debug, Clone)]
pub(crate) struct Ins {
	pub line: usize,
	/// Enclosing `Try` blocks: a jump drops the handlers its target is outside of.
	pub tries: usize,
	pub op: Op,
}

/// A checked program or function body, ready to run.
#[derive(Debug, Clone)]
pub struct Code {
	pub(crate) ins: Vec<Ins>,
	pub(crate) slots: usize,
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
	((WORDS.contains(&word.as_str()) || draw::arity(&word).is_some()) && !assigned).then_some(word)
}

/// The words that take nothing: TI refuses `EndIf r`, `Else If a=1 Then` and `Stop()`.
const BARE: &[&str] = &[
	"else", "endif", "endfor", "endwhile", "endloop", "endtry", "loop", "try", "exit", "cycle", "stop", "clrerr",
	"passerr",
];

/// A block the compiler is inside, with the jumps still to patch.
enum Block {
	/// `If … Then`: the jump past the current arm (`None` in the `Else` arm) and the jumps to the end.
	If { skip: Option<usize>, ends: Vec<usize> },
	/// `If condition` without `Then`: the next statement only.
	IfLine { skip: usize },
	For {
		var: String,
		init: usize,
		slot: usize,
		cycles: Vec<usize>,
		exits: Vec<usize>,
	},
	/// `While` (with the jump of its condition) and `Loop`.
	Loop {
		top: usize,
		skip: Option<usize>,
		exits: Vec<usize>,
	},
	/// `Try` on a line; `over` is the jump past the handler once `Else` came.
	Try {
		line: usize,
		start: usize,
		over: Option<usize>,
	},
}

impl Block {
	/// Its end word and what TI says when another one comes.
	fn end(&self) -> (&'static str, CasError) {
		match self {
			Block::If { .. } => ("endif", error::EXPECTED_ENDIF),
			Block::IfLine { .. } => ("", error::BLOCK),
			Block::For { .. } => ("endfor", error::EXPECTED_ENDFOR),
			Block::Loop { skip: Some(_), .. } => ("endwhile", error::EXPECTED_ENDWHILE),
			Block::Loop { skip: None, .. } => ("endloop", error::EXPECTED_ENDLOOP),
			Block::Try { .. } => ("endtry", error::EXPECTED_ENDTRY),
		}
	}
}

/// A jump target not known yet.
const PATCH: usize = usize::MAX;

struct Compiler {
	raw: Vec<Raw>,
	pos: usize,
	/// The line after the last body line, where TI's `EndPrgm`/`EndFunc` is.
	end_line: usize,
	ins: Vec<Ins>,
	tries: usize,
	blocks: Vec<Block>,
	labels: Vec<(String, usize)>,
	gotos: Vec<(usize, String)>,
	slots: usize,
	/// A definition, not a run: a program of an older version of the app that TI refuses still runs.
	new: bool,
}

/// Checks a body (the lines between `Prgm`/`Func` and its end word) and compiles it: TI's Check Syntax.
///
/// # Errors
/// TI's syntax message and the line it is on.
pub fn compile(lines: &[String]) -> Result<Code, Error> {
	build(lines, false)
}

/// [`compile`] for a definition: also the names, the text after an end word and the ways out of a `Try` that TI
/// refuses there.
pub(crate) fn compile_new(lines: &[String]) -> Result<Code, Error> {
	build(lines, true)
}

fn build(lines: &[String], new: bool) -> Result<Code, Error> {
	let mut c = Compiler {
		new,
		raw: split(lines),
		pos: 0,
		end_line: lines.len(),
		ins: Vec::new(),
		tries: 0,
		blocks: Vec::new(),
		labels: Vec::new(),
		gotos: Vec::new(),
		slots: 0,
	};
	while let Some(r) = c.raw.get(c.pos) {
		let (line, text) = (r.line, r.text.clone());
		c.pos += 1;
		c.statement(line, &text)?;
		if new && keyword(&text).is_some_and(|w| BARE.contains(&w.as_str()) && text.len() > w.len()) {
			return Err(at(line, error::syntax("")));
		}
	}
	if let Some(open) = c.blocks.last() {
		return Err(at(c.end_line, open.end().1));
	}
	for (at, name) in std::mem::take(&mut c.gotos) {
		match c.labels.iter().find(|(l, _)| *l == name) {
			// TI: a Goto may not leave the Try part of a block; one in the Else part may.
			Some(&(_, to)) if c.ins.get(to).map_or(0, |i| i.tries) < c.ins[at].tries => {
				c.ins[at].op = Op::Fail(CasError::ti(490));
			}
			Some(&(_, to)) => c.patch(at, to),
			// A missing label fails when the Goto runs.
			None if c.ins[at].tries > 0 => c.ins[at].op = Op::Fail(CasError::ti(490)),
			None => c.ins[at].op = Op::Fail(error::INVALID_LABEL),
		}
	}
	Ok(Code {
		ins: c.ins,
		slots: c.slots,
	})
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

/// The variable that a statement stores into: `x:=1`, `1→x`, `x[2]:=1`.
fn target(n: &MathNode) -> Option<&str> {
	use nspire_math::BinaryOp::{Assign, Store};
	match n {
		MathNode::Binary {
			op: Assign, lhs: to, ..
		}
		| MathNode::Binary { op: Store, rhs: to, .. } => match &**to {
			MathNode::Symbol(s) => Some(s),
			MathNode::Index { base, .. } => match &**base {
				MathNode::Symbol(s) => Some(s),
				_ => None,
			},
			_ => None,
		},
		_ => None,
	}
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

impl Compiler {
	/// TI's error for a name of its own (`sum:=0`, `Local left`) or one of more than 16 letters.
	fn free_name(&self, line: usize, name: &str) -> Result<(), Error> {
		match nspire_cas::refused_name(name, 680) {
			Some(e) if self.new => Err(at(line, e)),
			_ => Ok(()),
		}
	}

	fn emit(&mut self, line: usize, op: Op) -> usize {
		self.ins.push(Ins {
			line,
			tries: self.tries,
			op,
		});
		self.ins.len() - 1
	}

	fn patch(&mut self, at: usize, to: usize) {
		match &mut self.ins[at].op {
			Op::Jump(t) | Op::JumpUnless(_, t) | Op::Try(t) | Op::ForInit { exit: t, .. } => *t = to,
			_ => unreachable!("patched a jump"),
		}
	}

	/// Sends the jumps at `from` to the next instruction.
	fn patch_here(&mut self, from: impl IntoIterator<Item = usize>) {
		let here = self.ins.len();
		from.into_iter().for_each(|j| self.patch(j, here));
	}

	/// Whether the statement that comes is `word`.
	fn next_is(&self, word: &str) -> bool {
		self.raw
			.get(self.pos)
			.is_some_and(|r| keyword(&r.text).as_deref() == Some(word))
	}

	/// The condition of an `If` or `ElseIf`, and whether `Then` follows it (on its line or alone on the next).
	fn condition(&mut self, line: usize, text: &str) -> Result<(MathNode, bool), Error> {
		if let Some(c) = strip_then(text) {
			return Ok((expr(line, c)?, true));
		}
		let then = self.next_is("then");
		self.pos += usize::from(then);
		Ok((expr(line, text)?, then))
	}

	fn statement(&mut self, line: usize, text: &str) -> Result<(), Error> {
		let word = keyword(text);
		match word.as_deref() {
			Some("if") => {
				let (cond, then) = self.condition(line, &rest(text, "If"))?;
				let skip = self.emit(line, Op::JumpUnless(cond, PATCH));
				self.blocks.push(if then {
					Block::If {
						skip: Some(skip),
						ends: Vec::new(),
					}
				} else {
					Block::IfLine { skip }
				});
				return Ok(());
			}
			Some("elseif") => {
				let Some(Block::If { skip: Some(_), .. }) = self.blocks.last() else {
					return Err(at(line, error::ELSEIF_OUTSIDE));
				};
				self.next_arm(line);
				let (cond, then) = self.condition(line, &rest(text, "ElseIf"))?;
				if !then {
					return Err(at(line, error::THEN_MISSING));
				}
				let jump = self.emit(line, Op::JumpUnless(cond, PATCH));
				if let Some(Block::If { skip, .. }) = self.blocks.last_mut() {
					*skip = Some(jump);
				}
				return Ok(());
			}
			Some("else") => {
				match self.blocks.last() {
					Some(Block::If { skip: Some(_), .. }) => self.next_arm(line),
					Some(&Block::Try { over: None, start, .. }) => {
						self.emit(line, Op::EndTry);
						self.tries -= 1;
						let jump = self.emit(line, Op::Jump(PATCH));
						self.patch_here([start]);
						if let Some(Block::Try { over, .. }) = self.blocks.last_mut() {
							*over = Some(jump);
						}
					}
					_ => return Err(at(line, error::ELSE_OUTSIDE)),
				}
				return Ok(());
			}
			Some("then") => return Err(at(line, error::THEN_OUTSIDE)),
			Some("for") => {
				let args = command_args(line, text)?;
				arity(line, &args, 3, 4)?;
				let mut a = args.into_iter();
				let mut next = || a.next().unwrap_or(MathNode::Void);
				let MathNode::Symbol(var) = next() else {
					return Err(at(line, CasError::ti(140)));
				};
				self.free_name(line, &var)?;
				let slot = self.slots;
				self.slots += 1;
				let op = Op::ForInit {
					var: var.clone(),
					start: next(),
					end: next(),
					step: a.next(),
					slot,
					exit: PATCH,
				};
				let init = self.emit(line, op);
				self.blocks.push(Block::For {
					var,
					init,
					slot,
					cycles: Vec::new(),
					exits: Vec::new(),
				});
				return Ok(());
			}
			Some(w @ ("while" | "loop")) => {
				let top = self.ins.len();
				let skip = match w {
					"while" => {
						let cond = expr(line, &rest(text, w))?;
						Some(self.emit(line, Op::JumpUnless(cond, PATCH)))
					}
					_ => None,
				};
				self.blocks.push(Block::Loop {
					top,
					skip,
					exits: Vec::new(),
				});
				return Ok(());
			}
			Some("try") => {
				let start = self.emit(line, Op::Try(PATCH));
				self.tries += 1;
				self.blocks.push(Block::Try {
					line,
					start,
					over: None,
				});
				return Ok(());
			}
			Some(w @ ("endif" | "endfor" | "endwhile" | "endloop" | "endtry" | "endprgm" | "endfunc")) => {
				self.end(line, w)?
			}
			Some(w @ ("exit" | "cycle")) => {
				let jump = self.emit(line, Op::Jump(PATCH));
				// TI: neither may leave the Try part of a block.
				let mut in_try = false;
				let inner = self.blocks.iter_mut().rev().find_map(|b| match b {
					Block::For { cycles, exits, .. } => Some((exits, Err(cycles))),
					Block::Loop { top, exits, .. } => Some((exits, Ok(*top))),
					Block::Try { over: None, .. } => {
						in_try = true;
						None
					}
					_ => None,
				});
				if self.new && in_try && inner.is_some() {
					return Err(at(line, CasError::ti(490)));
				}
				match (w, inner) {
					("exit", Some((exits, _))) => exits.push(jump),
					(_, Some((_, Err(cycles)))) => cycles.push(jump),
					(_, Some((_, Ok(top)))) => self.patch(jump, top),
					(_, None) => return Err(at(line, CasError::ti(560))),
				}
			}
			Some(w @ ("lbl" | "goto")) => {
				let name = rest(text, w).to_lowercase();
				self.free_name(line, &name)?;
				if !valid_name(&name) {
					return Err(at(line, error::INVALID_LABEL));
				}
				if w == "lbl" {
					self.labels.push((name, self.ins.len()));
					self.emit(line, Op::Nop);
				} else {
					let jump = self.emit(line, Op::Jump(PATCH));
					self.gotos.push((jump, name));
				}
			}
			_ => {
				let op = self.simple(line, text, word.as_deref())?;
				self.emit(line, op);
			}
		}
		// An `If` without `Then` ends with the statement, or the block, that follows it.
		while let Some(&Block::IfLine { skip }) = self.blocks.last() {
			self.blocks.pop();
			self.patch_here([skip]);
		}
		Ok(())
	}

	/// Ends an arm of the `If` block: a jump to the block's end, and the arm's condition jumps here.
	fn next_arm(&mut self, line: usize) {
		let jump = self.emit(line, Op::Jump(PATCH));
		if let Some(Block::If { skip, ends }) = self.blocks.last_mut() {
			ends.push(jump);
			let skip = skip.take();
			self.patch_here(skip);
		}
	}

	/// An end word: closes the block it belongs to.
	fn end(&mut self, line: usize, word: &str) -> Result<(), Error> {
		let Some(open) = self.blocks.last() else {
			return Err(at(
				line,
				match word {
					"endif" => error::MISSING_IF,
					"endfor" => error::MISSING_FOR,
					"endwhile" => error::MISSING_WHILE,
					"endloop" => error::MISSING_LOOP,
					"endtry" => error::MISSING_TRY,
					_ => error::BLOCK,
				},
			));
		};
		let (own, expected) = open.end();
		if word != own {
			return Err(at(line, expected));
		}
		match self.blocks.pop() {
			Some(Block::If { skip, ends }) => self.patch_here(ends.into_iter().chain(skip)),
			Some(Block::For {
				var,
				init,
				slot,
				cycles,
				exits,
			}) => {
				self.patch_here(cycles);
				let body = init + 1;
				self.emit(line, Op::ForNext { var, slot, body });
				self.patch_here(exits.into_iter().chain([init]));
			}
			Some(Block::Loop { top, skip, exits }) => {
				self.emit(line, Op::Jump(top));
				self.patch_here(exits.into_iter().chain(skip));
			}
			Some(Block::Try { line, over, .. }) => match over {
				Some(jump) => {
					// The error ends with its handler: errCode is 0 after EndTry.
					self.emit(self.end_line, Op::ClrErr);
					self.patch_here([jump]);
				}
				None => return Err(at(line, error::ELSE_MISSING_TRY)),
			},
			Some(Block::IfLine { .. }) | None => {}
		}
		Ok(())
	}

	/// A statement that is no block and no jump.
	fn simple(&mut self, line: usize, text: &str, word: Option<&str>) -> Result<Op, Error> {
		Ok(match word {
			Some("return") => {
				let r = rest(text, "Return");
				Op::Return(if r.is_empty() { None } else { Some(expr(line, &r)?) })
			}
			Some("stop") => Op::Stop,
			Some("clrerr") => Op::ClrErr,
			Some("passerr") => Op::PassErr,
			Some("local") => {
				let names: Vec<String> = rest(text, "Local").split(',').map(|s| s.trim().to_owned()).collect();
				for n in &names {
					self.free_name(line, n)?;
					if !valid_name(n) {
						return Err(at(line, CasError::ti(610)));
					}
				}
				Op::Local(names)
			}
			Some("disp") => Op::Disp(command_args(line, text)?),
			Some(w @ ("request" | "requeststr")) => {
				let args = command_args(line, text)?;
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
				Op::Request {
					prompt,
					target,
					flag,
					status,
					string,
				}
			}
			Some("text") => {
				let args = command_args(line, text)?;
				arity(line, &args, 1, 2)?;
				let mut a = args.into_iter();
				Op::Text(a.next().unwrap_or(MathNode::Void), a.next())
			}
			Some("wait") => {
				let args = command_args(line, text)?;
				arity(line, &args, 1, 1)?;
				Op::Wait(args.into_iter().next().unwrap_or(MathNode::Void))
			}
			Some("dispat") => {
				let args = command_args(line, text)?;
				arity(line, &args, 2, usize::MAX)?;
				Op::DispAt(args)
			}
			Some(w) if draw::arity(w).is_some() => {
				let (min, max) = draw::arity(w).unwrap_or_default();
				let args = command_args(line, text)?;
				arity(line, &args, min, max)?;
				Op::Draw(w.to_owned(), args)
			}
			_ if is_block_define(text) => Op::Expr(self.define_block(line, text.to_owned())?),
			_ => {
				let n = expr(line, text)?;
				if let Some(name) = target(&n) {
					self.free_name(line, name)?;
				}
				Op::Expr(n)
			}
		})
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
		let e = compile(&lines(src)).expect_err(src);
		(e.line, e.error.display())
	}

	/// As TI's software answers.
	#[test]
	fn words_that_take_nothing() {
		for src in [
			"If a Then\nDisp 1\nEndIf r",
			"If a Then\nDisp 1\nEndIf 3",
			"If a Then\nDisp 1\nEndIf ()",
			"If a Then\nDisp 1\nEndIf=1",
			"If a Then\nDisp 1\nElse If b Then\nDisp 2\nEndIf",
			"If a Then\nDisp 1\nElse 7\nDisp 2\nEndIf",
			"For k,1,3\nEndFor k",
			"For k,1,3\nCycle k\nEndFor",
			"While a\nEndWhile a",
			"Loop\nExit\nEndLoop q",
			"Loop q\nExit\nEndLoop",
			"Loop\nExit()\nEndLoop",
			"Try x:=1\nElse\nClrErr\nEndTry",
			"Try\nx:=1\nElse\nClrErr()\nEndTry",
			"Try\nx:=1\nElse\nPassErr q\nEndTry",
			"Try\nx:=1\nElse\nClrErr\nEndTry q",
			"Stop q",
			"Stop()",
		] {
			let e = compile_new(&lines(src)).expect_err(src);
			assert_eq!(e.error.display(), "Error: Syntax error", "{src}");
			assert!(compile(&lines(src)).is_ok(), "a stored program still runs: {src}");
		}
		for src in [
			"If a Then:Disp 1:EndIf  :Disp 2",
			"If a Then\nDisp 1\nEndIf ©r\nLoop ©q\nExit\nEndLoop",
			"Try\nx:=1\nElse ©no\nPassErr\nEndTry\nStop",
		] {
			assert!(compile_new(&lines(src)).is_ok(), "{src}");
		}
		// The missing block comes first.
		for (src, message) in [
			("EndIf q", "Error: Missing If..Then"),
			(
				"Loop\nExit\nEndIf q\nEndLoop",
				"Error: Expected EndLoop but found a different End statement",
			),
		] {
			assert_eq!(
				compile_new(&lines(src)).expect_err(src).error.display(),
				message,
				"{src}"
			);
		}
	}

	#[test]
	fn splits_statements_and_comments() {
		let r = split(&lines("  Local a:a:=1 ©note: here\n\nDisp \"x:y\",a ©c"));
		let t: Vec<(usize, &str)> = r.iter().map(|r| (r.line, r.text.as_str())).collect();
		assert_eq!(t, [(0, "Local a"), (0, "a:=1"), (2, "Disp \"x:y\",a")]);
	}

	#[test]
	fn blocks_become_jumps() {
		let to = |src: &str| -> Vec<Option<usize>> {
			compile(&lines(src))
				.unwrap()
				.ins
				.iter()
				.map(|i| match i.op {
					Op::Jump(t) | Op::JumpUnless(_, t) | Op::Try(t) | Op::ForInit { exit: t, .. } => Some(t),
					Op::ForNext { body, .. } => Some(body),
					_ => None,
				})
				.collect()
		};
		// If, Disp, over; ElseIf, Disp, over; Disp.
		assert_eq!(
			to("If a=1 Then\nDisp 1\nElseIf a=2 Then\nDisp 2\nElse\nDisp 3\nEndIf"),
			[Some(3), None, Some(7), Some(6), None, Some(7), None]
		);
		// Cycle goes to the next pass, Exit behind the loop.
		assert_eq!(
			to("For k,1,3\nIf k=1:Cycle\nIf k=2:Exit\nEndFor"),
			[Some(6), Some(3), Some(5), Some(5), Some(6), Some(1)]
		);
		assert_eq!(
			to("While a\nLoop:Exit:EndLoop:EndWhile"),
			[Some(4), Some(3), Some(1), Some(0)]
		);
		// Try, body, EndTry, over, handler; an If without Then takes the whole block behind it.
		assert_eq!(
			to("If a=1:Try\nDisp 1\nElse\nClrErr\nEndTry\nDisp 2"),
			[Some(7), Some(5), None, None, Some(7), None, None, None]
		);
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
		assert_eq!(message("Disp (1"), (Some(0), "Error: Syntax".into()));
	}

	#[test]
	fn then_on_its_own_line() {
		let code = compile(&lines("If a\nThen\nDisp 1\nEndIf\ntexts:=2")).unwrap();
		assert!(matches!(code.ins[0].op, Op::JumpUnless(_, 2)));
		assert!(matches!(code.ins[2].op, Op::Expr(MathNode::Binary { .. })));
		assert_eq!(compile_new(&lines("text:=2")).unwrap_err().error.code(), 910);
		compile(&lines("text:=2")).unwrap();
	}

	#[test]
	fn indents_like_the_cx_ii_editor() {
		let src = "Local k\nFor k,1,3\nIf k>1 Then\nDisp k\nElse\nIf k=0:Disp 0\nEndIf\nTry:Disp 1\nElse\nClrErr\nEndTry\nEndFor\nEndIf";
		assert_eq!(indent_levels(&lines(src)), [0, 0, 1, 2, 1, 2, 1, 1, 1, 2, 1, 0, 0]);
	}

	#[test]
	fn deep_nesting_compiles_on_a_small_stack() {
		// TI 6.3 takes 256 levels; a document may nest anything, and Check Syntax runs on the main thread.
		std::thread::Builder::new()
			.stack_size(256 << 10)
			.spawn(|| {
				let n = 10_000;
				for (open, close) in [
					("While true", "EndWhile"),
					("If true Then", "EndIf"),
					("Try", "Else\nEndTry"),
					("For k,1,2", "EndFor"),
				] {
					let src = format!(
						"{}Disp 1\n{}",
						format!("{open}\n").repeat(n),
						format!("{close}\n").repeat(n)
					);
					assert!(compile(&lines(&src)).is_ok(), "{open}");
				}
				assert!(compile(&lines(&format!("{}Disp 1", "If true\n".repeat(n)))).is_ok());
				let arms: String = (1..n).map(|i| format!("ElseIf x={i} Then\nDisp {i}\n")).collect();
				assert!(compile(&lines(&format!("If x=0 Then\nDisp 0\n{arms}EndIf"))).is_ok());
			})
			.unwrap()
			.join()
			.unwrap();
	}

	#[test]
	fn nested_define_block() {
		let code = compile(&lines("Define g(m)=Func\nReturn m\nEndFunc\nDisp g(2)")).unwrap();
		assert!(
			matches!(&code.ins[0].op, Op::Expr(MathNode::Define { body, .. }) if matches!(**body, MathNode::Block { .. }))
		);
		assert_eq!(code.ins[1].line, 3);
	}
}
