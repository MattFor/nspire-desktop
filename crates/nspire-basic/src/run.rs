//! The interpreter: statements compiled to a flat list with jumps (so `Goto`, `Exit` and `Cycle` are plain
//! jumps), run against a [`Cas`] that holds the problem's variables.

use crate::error::{self, Error};
use crate::parse::{self, Kind, Stmt};
use nspire_cas::{Cas, CasError, Definition, Outcome};
use nspire_math::eval::{NoEnvironment, Value, evaluate};
use nspire_math::format::{DisplaySettings, format_full, format_result};
use nspire_math::{BinaryOp, BlockKind, Constant, MathNode, Number, PRODUCT, SUM};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// What a running program asks of the application.
pub trait Io {
	/// One `Disp` line: the values in order, strings as [`MathNode::Str`] (TI separates them with thin spaces). An
	/// endless loop can show lines without end: keep them in a [`crate::Shown`].
	fn disp(&mut self, values: &[MathNode]);
	/// `Request` (`string` false) or `RequestStr`: the text typed, `None` for Cancel.
	fn request(&mut self, prompt: &str, string: bool) -> Option<String>;
	/// `Text`: shows the message and waits for OK.
	fn text(&mut self, prompt: &str);
	/// The echo of a `Request` (prompt and answer) or `Text` in the history: see [`crate::Shown::push_echo`].
	fn echo(&mut self, words: &[String]) {
		self.disp(&[MathNode::Str(words.concat())]);
	}
	/// `DispAt`: the values on `line` (1 to 8) of this run's output, in place of what was there.
	fn disp_at(&mut self, line: usize, values: &[MathNode]) {
		let _ = line;
		self.disp(values);
	}
	/// Whether the user asked for Break; checked before every statement.
	fn interrupted(&self) -> bool {
		false
	}
	/// `getKey()`: TI's name of the next key pressed (`"esc"`, `"enter"`, `"a"`), `""` when none; with `wait`, the
	/// next key, or `""` once Break was asked for.
	fn key(&mut self, wait: bool) -> String {
		let _ = wait;
		String::new()
	}
}

/// An [`Io`] without dialogs: `Disp` output is dropped, `Request` is cancelled, `Text` goes on.
pub struct NoIo;

impl Io for NoIo {
	fn disp(&mut self, _: &[MathNode]) {}

	fn request(&mut self, _: &str, _: bool) -> Option<String> {
		None
	}

	fn text(&mut self, _: &str) {}
}

/// TI-Innovator Hub commands: with no hub attached TI 6.3 runs them without an error and stores nothing (session
/// S4); the app never has one (ui-reference 13.3).
const HUB: &[&str] = &["Send", "Get", "GetStr", "RefreshProbeVars"];

/// Deepest chain of function and program calls before TI's `Recursion too deep`. TI 6.3 runs 101 nested calls and
/// refuses 255 (session S4); the app stops at 64. [`MAX_STACK`] keeps the stack safe whatever the count.
// ponytail: 64, not TI's 101, until MattFor decides; MAX_STACK makes a higher count safe.
const MAX_DEPTH: usize = 64;

/// Stack that calls and nested expressions together may take before TI's `Recursion too deep`. The work after the
/// last check (the engine on a tree up to 1000 tall) needs the rest of the CAS thread's 16 MiB; a debug build takes
/// about 10 KiB for each level of an expression, so a call count alone cannot bound it.
const MAX_STACK: usize = 8 << 20;

/// Address of a local: how far the stack reaches now.
fn stack_here() -> usize {
	let x = 0u8;
	std::hint::black_box(&x) as *const u8 as usize
}

/// Estimated bytes a value may take before TI's `Low Memory`: a program from a document could otherwise double a
/// string until the machine runs out.
pub(crate) const MAX_VALUE: usize = 16 << 20;

/// The estimated bytes `n` takes (about 64 a node, plus its text and digits); `None` past `cap`.
pub(crate) fn size(n: &MathNode, cap: usize) -> Option<usize> {
	let mut left = cap;
	let mut todo = vec![n];
	while let Some(n) = todo.pop() {
		let own = match n {
			MathNode::Symbol(s) | MathNode::Str(s) | MathNode::Unit(s) => s.len(),
			MathNode::Number(Number::Integer(v) | Number::Based { value: v, .. }) => (v.bits() / 8) as usize,
			MathNode::Number(Number::Float(d)) => (d.digits.bits() / 8) as usize,
			MathNode::Call { name, .. } | MathNode::Command { name, .. } => name.len(),
			MathNode::Block { lines, .. } => lines.iter().map(String::len).sum(),
			_ => 0,
		};
		left = left.checked_sub(64 + own)?;
		// Every child takes a node: refuse before queueing more than can fit.
		let fits = |k: usize| (k.saturating_mul(64) <= left).then_some(());
		match n {
			MathNode::List(v)
			| MathNode::Statements(v)
			| MathNode::Call { args: v, .. }
			| MathNode::Command { args: v, .. } => {
				fits(v.len())?;
				todo.extend(v);
			}
			MathNode::Matrix(rows) => {
				fits(rows.iter().map(Vec::len).sum())?;
				todo.extend(rows.iter().flatten());
			}
			MathNode::Index { base, indices } => {
				fits(indices.len() + 1)?;
				todo.push(base);
				todo.extend(indices);
			}
			MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => todo.push(arg),
			MathNode::Binary { lhs, rhs, .. } => todo.extend([&**lhs, &**rhs]),
			MathNode::Define { target, body, .. } => todo.extend([&**target, &**body]),
			_ => {}
		}
	}
	Some(cap - left)
}

#[derive(Debug, Clone)]
enum Op {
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
	Fail(CasError),
	Nop,
}

#[derive(Debug, Clone)]
struct Ins {
	line: usize,
	/// Enclosing `Try` blocks: a jump drops the handlers its target is outside of.
	tries: usize,
	op: Op,
}

/// A checked program or function body, ready to run.
#[derive(Debug, Clone)]
pub struct Code {
	ins: Vec<Ins>,
	slots: usize,
}

const PATCH: usize = usize::MAX;

#[derive(Default)]
struct LoopCtx {
	/// `Cycle` target once known, else the jumps to patch.
	cycle: Option<usize>,
	cycles: Vec<usize>,
	exits: Vec<usize>,
}

#[derive(Default)]
struct Compiler {
	ins: Vec<Ins>,
	tries: usize,
	loops: Vec<LoopCtx>,
	labels: Vec<(String, usize)>,
	gotos: Vec<(usize, String)>,
	slots: usize,
}

impl Compiler {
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

	fn block(&mut self, stmts: &[Stmt]) -> Result<(), Error> {
		stmts.iter().try_for_each(|s| self.stmt(s))
	}

	fn loop_body(&mut self, cycle: Option<usize>, body: &[Stmt]) -> Result<LoopCtx, Error> {
		self.loops.push(LoopCtx {
			cycle,
			..LoopCtx::default()
		});
		self.block(body)?;
		Ok(self.loops.pop().unwrap_or_default())
	}

	fn stmt(&mut self, s: &Stmt) -> Result<(), Error> {
		let line = s.line;
		match &s.kind {
			Kind::Expr(n) => _ = self.emit(line, Op::Expr(n.clone())),
			Kind::Disp(v) => _ = self.emit(line, Op::Disp(v.clone())),
			Kind::Local(v) => _ = self.emit(line, Op::Local(v.clone())),
			Kind::If { arms, els } => {
				let mut ends = Vec::new();
				for (l, cond, body) in arms {
					let skip = self.emit(*l, Op::JumpUnless(cond.clone(), PATCH));
					self.block(body)?;
					ends.push(self.emit(*l, Op::Jump(PATCH)));
					let next = self.ins.len();
					self.patch(skip, next);
				}
				if let Some(b) = els {
					self.block(b)?;
				}
				let end = self.ins.len();
				ends.into_iter().for_each(|j| self.patch(j, end));
			}
			Kind::IfLine(cond, stmt) => {
				let skip = self.emit(line, Op::JumpUnless(cond.clone(), PATCH));
				self.stmt(stmt)?;
				let end = self.ins.len();
				self.patch(skip, end);
			}
			Kind::For {
				var,
				start,
				end,
				step,
				body,
			} => {
				let slot = self.slots;
				self.slots += 1;
				let init = self.emit(
					line,
					Op::ForInit {
						var: var.clone(),
						start: start.clone(),
						end: end.clone(),
						step: step.clone(),
						slot,
						exit: PATCH,
					},
				);
				let ctx = self.loop_body(None, body)?;
				let next = self.ins.len();
				ctx.cycles.iter().for_each(|&j| self.patch(j, next));
				self.emit(
					line,
					Op::ForNext {
						var: var.clone(),
						slot,
						body: init + 1,
					},
				);
				let out = self.ins.len();
				self.patch(init, out);
				ctx.exits.iter().for_each(|&j| self.patch(j, out));
			}
			Kind::While(cond, body) => {
				let top = self.ins.len();
				let skip = self.emit(line, Op::JumpUnless(cond.clone(), PATCH));
				let ctx = self.loop_body(Some(top), body)?;
				self.emit(line, Op::Jump(top));
				let out = self.ins.len();
				self.patch(skip, out);
				ctx.exits.iter().for_each(|&j| self.patch(j, out));
			}
			Kind::Loop(body) => {
				let top = self.ins.len();
				let ctx = self.loop_body(Some(top), body)?;
				self.emit(line, Op::Jump(top));
				let out = self.ins.len();
				ctx.exits.iter().for_each(|&j| self.patch(j, out));
			}
			Kind::Try(body, handler) => {
				let t = self.emit(line, Op::Try(PATCH));
				self.tries += 1;
				self.block(body)?;
				self.emit(line, Op::EndTry);
				self.tries -= 1;
				let over = self.emit(line, Op::Jump(PATCH));
				let h = self.ins.len();
				self.patch(t, h);
				self.block(handler)?;
				let end = self.ins.len();
				self.patch(over, end);
			}
			Kind::Lbl(name) => {
				let at = self.emit(line, Op::Nop);
				self.labels.push((name.to_lowercase(), at));
			}
			Kind::Goto(name) => {
				let at = self.emit(line, Op::Jump(PATCH));
				self.gotos.push((at, name.to_lowercase()));
			}
			Kind::Exit | Kind::Cycle => {
				let at = self.emit(line, Op::Jump(PATCH));
				let exit = matches!(s.kind, Kind::Exit);
				let Some(ctx) = self.loops.last_mut() else {
					return Err(Error {
						error: CasError::ti(560),
						line: Some(line),
						program: None,
					});
				};
				match (exit, ctx.cycle) {
					(true, _) => ctx.exits.push(at),
					(false, Some(top)) => self.patch(at, top),
					(false, None) => ctx.cycles.push(at),
				}
			}
			Kind::Return(v) => _ = self.emit(line, Op::Return(v.clone())),
			Kind::Stop => _ = self.emit(line, Op::Stop),
			Kind::ClrErr => _ = self.emit(line, Op::ClrErr),
			Kind::PassErr => _ = self.emit(line, Op::PassErr),
			Kind::Request {
				prompt,
				target,
				flag,
				status,
				string,
			} => {
				_ = self.emit(
					line,
					Op::Request {
						prompt: prompt.clone(),
						target: target.clone(),
						flag: flag.clone(),
						status: status.clone(),
						string: *string,
					},
				)
			}
			Kind::Text(p, f) => _ = self.emit(line, Op::Text(p.clone(), f.clone())),
			Kind::Wait(t) => _ = self.emit(line, Op::Wait(t.clone())),
			Kind::DispAt(v) => _ = self.emit(line, Op::DispAt(v.clone())),
		}
		Ok(())
	}
}

/// Checks a body (the lines between `Prgm`/`Func` and its end word) and compiles it: TI's Check Syntax.
///
/// # Errors
/// TI's syntax message and the line it is on.
pub fn compile(lines: &[String]) -> Result<Code, Error> {
	let stmts = parse::parse(lines)?;
	let mut c = Compiler::default();
	c.block(&stmts)?;
	for (at, name) in std::mem::take(&mut c.gotos) {
		match c.labels.iter().find(|(l, _)| *l == name) {
			Some(&(_, to)) => c.patch(at, to),
			// A missing label fails when the Goto runs.
			None => c.ins[at].op = Op::Fail(error::INVALID_LABEL),
		}
	}
	Ok(Code {
		ins: c.ins,
		slots: c.slots,
	})
}

/// Why a run stopped early.
enum Halt {
	Error(Error),
	Stop,
}

impl From<CasError> for Halt {
	fn from(e: CasError) -> Self {
		Halt::Error(e.into())
	}
}

enum Flow {
	End,
	Return(Option<MathNode>),
}

struct Frame {
	/// Locals and parameters by lowercase name; `None` until assigned (the name stays symbolic).
	locals: Vec<(String, Option<MathNode>)>,
	func: bool,
	/// `For` end and step, per loop.
	slots: Vec<(MathNode, MathNode)>,
	tries: Vec<usize>,
	err: Option<Error>,
	last: Option<MathNode>,
	/// The library of the running object (`numtheory` in `numtheory\nextprime`): its own names need no prefix.
	library: Option<String>,
}

impl Frame {
	fn new(func: bool, slots: usize) -> Frame {
		Frame {
			locals: Vec::new(),
			func,
			slots: vec![(MathNode::Void, MathNode::Void); slots],
			tries: Vec::new(),
			err: None,
			last: None,
			library: None,
		}
	}

	fn local(&self, name: &str) -> Option<&Option<MathNode>> {
		let key = name.to_lowercase();
		self.locals.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
	}

	fn set_local(&mut self, name: &str, value: Option<MathNode>) {
		let key = name.to_lowercase();
		match self.locals.iter_mut().find(|(k, _)| *k == key) {
			Some(slot) => slot.1 = value,
			None => self.locals.push((key, value)),
		}
	}
}

/// Runs programs and functions against one problem's [`Cas`].
pub struct Interpreter<'a> {
	cas: &'a mut dyn Cas,
	io: &'a mut dyn Io,
	settings: DisplaySettings,
	depth: usize,
	/// [`stack_here`] when the run started.
	base: usize,
	/// Compiled bodies by lowercase name, kept while the body is unchanged.
	cache: HashMap<String, (Vec<String>, Rc<Code>)>,
}

fn done() -> MathNode {
	MathNode::Symbol("Done".into())
}

fn outcome(value: MathNode, settings: &DisplaySettings) -> Outcome {
	Outcome {
		display: format_result(&value, settings),
		full: format_full(&value, settings),
		value,
	}
}

/// Children of a node through `f` (leaves as they are).
fn map(n: &MathNode, f: &mut dyn FnMut(&MathNode) -> Result<MathNode, Halt>) -> Result<MathNode, Halt> {
	let all = |v: &[MathNode], f: &mut dyn FnMut(&MathNode) -> Result<MathNode, Halt>| -> Result<Vec<MathNode>, Halt> {
		v.iter().map(&mut *f).collect()
	};
	Ok(match n {
		MathNode::List(v) => MathNode::List(all(v, f)?),
		MathNode::Matrix(rows) => MathNode::Matrix(rows.iter().map(|r| all(r, f)).collect::<Result<_, _>>()?),
		MathNode::Call { name, args } => MathNode::Call {
			name: name.clone(),
			args: all(args, f)?,
		},
		MathNode::Index { base, indices } => MathNode::Index {
			base: Box::new(f(base)?),
			indices: all(indices, f)?,
		},
		MathNode::Prefix { op, arg } => MathNode::Prefix {
			op: *op,
			arg: Box::new(f(arg)?),
		},
		MathNode::Postfix { op, arg } => MathNode::Postfix {
			op: *op,
			arg: Box::new(f(arg)?),
		},
		MathNode::Binary { op, lhs, rhs } => MathNode::Binary {
			op: *op,
			lhs: Box::new(f(lhs)?),
			rhs: Box::new(f(rhs)?),
		},
		MathNode::Command { name, args } => MathNode::Command {
			name: name.clone(),
			args: all(args, f)?,
		},
		MathNode::Statements(v) => MathNode::Statements(all(v, f)?),
		other => other.clone(),
	})
}

/// The number `v` stands for; TI's `Invalid Data type` for anything else.
fn number(v: &MathNode, settings: &DisplaySettings) -> Result<f64, CasError> {
	match evaluate(v, &NoEnvironment, settings) {
		Ok(Value::Number(n)) => Ok(n.to_f64()),
		_ => Err(CasError::ti(210)),
	}
}

/// A whole, positive number.
fn index(v: &MathNode, settings: &DisplaySettings) -> Result<usize, CasError> {
	match evaluate(v, &NoEnvironment, settings) {
		Ok(Value::Number(n)) if n.to_f64().fract() == 0.0 && n.to_f64() >= 1.0 => Ok(n.to_f64() as usize),
		_ => Err(CasError::ti(230)),
	}
}

fn set_element(current: MathNode, idx: &[usize], v: MathNode) -> Result<MathNode, CasError> {
	match (current, idx) {
		(MathNode::List(mut items), [i]) => {
			// TI extends a list by one element when storing just past its end.
			match i.cmp(&(items.len() + 1)) {
				std::cmp::Ordering::Less => items[i - 1] = v,
				std::cmp::Ordering::Equal => items.push(v),
				std::cmp::Ordering::Greater => return Err(CasError::ti(230)),
			}
			Ok(MathNode::List(items))
		}
		(MathNode::Matrix(mut rows), [r, c]) => {
			let cell = rows
				.get_mut(r - 1)
				.and_then(|row| row.get_mut(c - 1))
				.ok_or(CasError::ti(230))?;
			*cell = v;
			Ok(MathNode::Matrix(rows))
		}
		_ => Err(CasError::ti(230)),
	}
}

/// TI's Check Syntax for a `Func` or `Prgm` body: [`compile`], and a function may not hold `Request`,
/// `RequestStr`, `Text` or `Wait` (TI 6.3 refuses them at `Define`, session S3).
///
/// # Errors
/// TI's message and the line it is on.
pub fn check(kind: BlockKind, lines: &[String]) -> Result<(), Error> {
	let code = compile(lines)?;
	let dialog = |i: &&Ins| matches!(i.op, Op::Request { .. } | Op::Text(..) | Op::Wait(_));
	match code.ins.iter().find(dialog) {
		Some(i) if kind == BlockKind::Func => Err(Error {
			error: CasError::ti(450),
			line: Some(i.line),
			program: None,
		}),
		_ => Ok(()),
	}
}

/// A `Define` of a `Func` or `Prgm` block is checked first, as TI does.
fn check_define(n: &MathNode) -> Result<(), Error> {
	match n {
		MathNode::Define { body, .. } => match &**body {
			MathNode::Block { kind, lines } => check(*kind, lines),
			_ => Ok(()),
		},
		MathNode::Statements(v) => v.iter().try_for_each(check_define),
		_ => Ok(()),
	}
}

/// Whether an entry needs the interpreter: it calls a stored `Func`/`Prgm` block or uses an I/O command.
fn needs_interpreter(cas: &dyn Cas, n: &MathNode) -> bool {
	let here = match n {
		MathNode::Call { name, .. } => {
			name.eq_ignore_ascii_case("getKey") || matches!(cas.definition(name), Some(Definition::Program { .. }))
		}
		MathNode::Command { name, .. } => {
			["Disp", "Request", "RequestStr", "Text", "Wait", "DispAt"].contains(&name.as_str())
				|| HUB.contains(&name.as_str())
		}
		_ => false,
	};
	let mut any = here;
	let _ = map(n, &mut |c| {
		any = any || needs_interpreter(cas, c);
		Ok(c.clone())
	});
	any
}

/// Evaluates a Calculator entry as TI does: programs and `Func` blocks it calls run in the interpreter, `Disp`
/// lines and dialogs go to `io`; any other entry goes straight to [`Cas::evaluate`]. Needs a 16 MiB stack, as the
/// desktop's CAS thread has ([`MAX_STACK`]).
///
/// # Errors
/// TI's error, with the program line when a program or function failed.
pub fn run_entry(
	cas: &mut dyn Cas,
	entry: &MathNode,
	settings: &DisplaySettings,
	io: &mut dyn Io,
) -> Result<Outcome, Error> {
	check_define(entry)?;
	if !needs_interpreter(cas, entry) {
		return cas.evaluate(entry, settings).map_err(Error::from);
	}
	let statements = match entry {
		MathNode::Statements(v) => v.clone(),
		other => vec![other.clone()],
	};
	let mut it = Interpreter::new(cas, io, settings);
	let mut frame = Frame::new(false, 0);
	let mut last = outcome(done(), settings);
	for st in &statements {
		match it.top(&mut frame, st) {
			Ok(o) => last = o,
			Err(Halt::Stop) => return Ok(outcome(done(), settings)),
			Err(Halt::Error(e)) => return Err(e),
		}
	}
	Ok(last)
}

impl<'a> Interpreter<'a> {
	/// An interpreter on `cas` with the document's settings.
	pub fn new(cas: &'a mut dyn Cas, io: &'a mut dyn Io, settings: &DisplaySettings) -> Self {
		Interpreter {
			cas,
			io,
			settings: *settings,
			depth: 0,
			base: stack_here(),
			cache: HashMap::new(),
		}
	}

	/// One top-level statement of an entry: no locals, so stores and definitions keep the CAS's own semantics.
	fn top(&mut self, f: &mut Frame, n: &MathNode) -> Result<Outcome, Halt> {
		match n {
			MathNode::Call { name, args } if self.program(name).is_some() => {
				let args = args.iter().map(|a| self.eval(f, a)).collect::<Result<Vec<_>, _>>()?;
				self.call(name, args)?;
				Ok(outcome(done(), &self.settings))
			}
			MathNode::Command { name, .. } if HUB.contains(&name.as_str()) => Ok(outcome(done(), &self.settings)),
			MathNode::Command { name, .. } if ["Disp", "Request", "RequestStr", "Text"].contains(&name.as_str()) => {
				let lines = [nspire_math::to_linear(n)];
				let code = compile(&lines).map_err(Halt::Error)?;
				self.exec(&code, f, None)?;
				Ok(outcome(done(), &self.settings))
			}
			_ => {
				let p = self.prepare(f, n, &[], true)?;
				self.evaluate(&p)
			}
		}
	}

	/// A stored `Prgm` block: (params, lines).
	fn program(&self, name: &str) -> Option<(Vec<String>, Vec<String>)> {
		match self.cas.definition(name) {
			Some(Definition::Program {
				kind: BlockKind::Prgm,
				params,
				lines,
			}) => Some((params.clone(), lines.clone())),
			_ => None,
		}
	}

	fn compiled(&mut self, name: &str, lines: &[String]) -> Result<Rc<Code>, Halt> {
		let key = name.to_lowercase();
		if let Some((l, code)) = self.cache.get(&key)
			&& l == lines
		{
			return Ok(code.clone());
		}
		let code = Rc::new(compile(lines).map_err(|mut e| {
			e.program = Some(name.to_owned());
			Halt::Error(e)
		})?);
		self.cache.insert(key, (lines.to_vec(), code.clone()));
		Ok(code)
	}

	/// Inside a library object, a name of its own library without the `library\` prefix.
	fn resolve(&self, f: &Frame, name: &str) -> String {
		match &f.library {
			Some(lib) if !name.contains('\\') && f.local(name).is_none() => {
				let qualified = format!("{lib}\\{name}");
				if self.cas.definition(&qualified).is_some() {
					qualified
				} else {
					name.to_owned()
				}
			}
			_ => name.to_owned(),
		}
	}

	/// Calls a stored `Func` or `Prgm` block with evaluated arguments; a function's value.
	fn call(&mut self, name: &str, args: Vec<MathNode>) -> Result<Option<MathNode>, Halt> {
		let Some(Definition::Program { kind, params, lines }) = self.cas.definition(name).cloned() else {
			return Err(CasError::ti(850).into());
		};
		if args.len() > params.len() {
			return Err(CasError::ti(940).into());
		}
		if args.len() < params.len() {
			return Err(CasError::ti(930).into());
		}
		if self.depth >= MAX_DEPTH {
			return Err(error::RECURSION.into());
		}
		self.room()?;
		let code = self.compiled(name, &lines)?;
		let func = kind == BlockKind::Func;
		let mut f = Frame::new(func, code.slots);
		f.library = name.split_once('\\').map(|(l, _)| l.to_owned());
		for (p, a) in params.iter().zip(args) {
			f.set_local(p, Some(a));
		}
		self.depth += 1;
		let r = self.exec(&code, &mut f, Some(name));
		self.depth -= 1;
		match r? {
			Flow::Return(Some(v)) if func => Ok(Some(v)),
			_ if func => f.last.map(Some).ok_or_else(|| CasError::ti(10).into()),
			_ => Ok(None),
		}
	}

	/// TI's `Recursion too deep` once the run took [`MAX_STACK`].
	fn room(&self) -> Result<(), Halt> {
		if self.base.abs_diff(stack_here()) > MAX_STACK {
			return Err(error::RECURSION.into());
		}
		Ok(())
	}

	/// TI's `Break` once the user asked for it.
	fn broken(&self) -> Result<(), Halt> {
		if self.io.interrupted() {
			return Err(CasError::ti(180).into());
		}
		Ok(())
	}

	fn exec(&mut self, code: &Code, f: &mut Frame, name: Option<&str>) -> Result<Flow, Halt> {
		let mut ip = 0;
		while let Some(ins) = code.ins.get(ip) {
			self.broken()?;
			match self.step(code, f, ip) {
				Ok(Next::Go(to)) => {
					// A jump out of a Try block drops its handler.
					let depth = code.ins.get(to).map_or(0, |i| i.tries);
					f.tries.truncate(depth);
					ip = to;
				}
				Ok(Next::Flow(flow)) => return Ok(flow),
				Err(Halt::Error(mut e)) => {
					if e.line.is_none() {
						e.line = Some(ins.line);
						e.program = name.map(str::to_owned);
					}
					// Break is not an error a Try block handles.
					match f.tries.pop() {
						Some(handler) if e.error.code() != 180 => {
							f.set_local("errCode", Some(MathNode::int(u64::from(e.error.code()))));
							f.err = Some(e);
							ip = handler;
						}
						_ => return Err(Halt::Error(e)),
					}
				}
				Err(stop) => return Err(stop),
			}
		}
		Ok(Flow::End)
	}

	fn condition(&mut self, f: &Frame, n: &MathNode) -> Result<bool, Halt> {
		match self.eval(f, n)? {
			MathNode::Constant(Constant::True) => Ok(true),
			MathNode::Constant(Constant::False) => Ok(false),
			_ => Err(error::CONDITION.into()),
		}
	}

	fn step(&mut self, code: &Code, f: &mut Frame, ip: usize) -> Result<Next, Halt> {
		let next = Next::Go(ip + 1);
		match &code.ins[ip].op {
			Op::Expr(n) => self.statement(f, n)?,
			Op::Disp(args) => {
				let values = args.iter().map(|a| self.shown(f, a)).collect::<Result<Vec<_>, _>>()?;
				self.io.disp(&values);
			}
			// TI: 0 to 100 seconds, rounded up to 0.1 s; not in a function. Break ends it.
			Op::Wait(t) => {
				if f.func {
					return Err(CasError::ti(450).into());
				}
				let s = number(&self.shown(f, t)?, &self.settings)?;
				if !(0.0..=100.0).contains(&s) {
					return Err(CasError::ti(260).into());
				}
				let end = Instant::now() + Duration::from_millis((s * 10.0 - 1e-9).ceil().max(0.0) as u64 * 100);
				while let Some(left) = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
					self.broken()?;
					std::thread::sleep(left.min(Duration::from_millis(20)));
				}
			}
			Op::DispAt(args) => {
				let Some((at, values)) = args.split_first() else {
					return Err(CasError::ti(930).into());
				};
				let at = number(&self.shown(f, at)?, &self.settings)?;
				if at.fract() != 0.0 || !(1.0..=8.0).contains(&at) {
					return Err(error::DISPAT_LINE.into());
				}
				let values = values.iter().map(|a| self.shown(f, a)).collect::<Result<Vec<_>, _>>()?;
				self.io.disp_at(at as usize, &values);
			}
			Op::Local(names) => names.iter().for_each(|n| f.set_local(n, None)),
			Op::JumpUnless(cond, to) => {
				if !self.condition(f, cond)? {
					return Ok(Next::Go(*to));
				}
			}
			Op::Jump(to) => return Ok(Next::Go(*to)),
			Op::ForInit {
				var,
				start,
				end,
				step,
				slot,
				exit,
			} => {
				let start = self.eval(f, start)?;
				let end = self.eval(f, end)?;
				let step = match step {
					Some(s) => self.eval(f, s)?,
					None => MathNode::int(1),
				};
				f.slots[*slot] = (end, step);
				self.set_var(f, var, start.clone())?;
				if !self.in_range(f, &start, *slot)? {
					return Ok(Next::Go(*exit));
				}
			}
			Op::ForNext { var, slot, body } => {
				let current = MathNode::Symbol(var.clone());
				let sum = MathNode::binary(BinaryOp::Add, current, f.slots[*slot].1.clone());
				let v = self.eval(f, &sum)?;
				self.set_var(f, var, v.clone())?;
				if self.in_range(f, &v, *slot)? {
					return Ok(Next::Go(*body));
				}
			}
			Op::Try(handler) => f.tries.push(*handler),
			Op::EndTry => _ = f.tries.pop(),
			Op::Return(v) => {
				let v = match v {
					Some(e) if f.func => Some(self.eval(f, e)?),
					_ => None,
				};
				return Ok(Next::Flow(Flow::Return(v)));
			}
			Op::Stop => return Err(Halt::Stop),
			Op::ClrErr => {
				f.err = None;
				f.set_local("errCode", Some(MathNode::int(0)));
			}
			Op::PassErr => {
				if let Some(e) = f.err.take() {
					return Err(Halt::Error(e));
				}
			}
			Op::Request {
				prompt,
				target,
				flag,
				status,
				string,
			} => self.request(f, prompt, target, flag.as_ref(), status.as_deref(), *string)?,
			Op::Text(prompt, flag) => {
				if f.func {
					return Err(CasError::ti(450).into());
				}
				let prompt = self.text_of(f, prompt)?;
				self.io.text(&prompt);
				self.broken()?;
				if self.shows(f, flag.as_ref())? {
					self.io.echo(&[prompt]);
				}
			}
			Op::Fail(e) => return Err(e.clone().into()),
			Op::Nop => {}
		}
		Ok(next)
	}

	/// `For`: whether `v` is still within the end value (above it for a negative step).
	fn in_range(&mut self, f: &Frame, v: &MathNode, slot: usize) -> Result<bool, Halt> {
		let (end, step) = f.slots[slot].clone();
		let up = MathNode::binary(BinaryOp::Ge, step, MathNode::int(0));
		let op = if self.condition(f, &up)? {
			BinaryOp::Le
		} else {
			BinaryOp::Ge
		};
		self.condition(f, &MathNode::binary(op, v.clone(), end))
	}

	fn text_of(&mut self, f: &Frame, n: &MathNode) -> Result<String, Halt> {
		match self.eval(f, n)? {
			MathNode::Str(s) => Ok(s),
			_ => Err(CasError::ti(130).into()),
		}
	}

	/// A `DispFlag`: absent or 1 adds the dialog's text to the history.
	fn shows(&mut self, f: &Frame, flag: Option<&MathNode>) -> Result<bool, Halt> {
		Ok(match flag {
			None => true,
			Some(n) => self.eval(f, n)? != MathNode::int(0),
		})
	}

	fn request(
		&mut self,
		f: &mut Frame,
		prompt: &MathNode,
		target: &MathNode,
		flag: Option<&MathNode>,
		status: Option<&str>,
		string: bool,
	) -> Result<(), Halt> {
		if f.func {
			return Err(CasError::ti(450).into());
		}
		let prompt = self.text_of(f, prompt)?;
		let shows = self.shows(f, flag)?;
		let answer = self.io.request(&prompt, string);
		self.broken()?;
		if let Some(text) = &answer {
			match target {
				MathNode::Symbol(name) if string => self.set_var(f, name, MathNode::Str(text.clone()))?,
				MathNode::Symbol(name) => {
					let node = nspire_math::parse(text).map_err(|e| error::syntax(&e.message))?;
					let v = self.eval(f, &node)?;
					self.set_var(f, name, v)?;
				}
				// `Request "…",g(x)`: the answer becomes g's definition.
				_ => {
					let body = nspire_math::parse(text).map_err(|e| error::syntax(&e.message))?;
					let define = MathNode::Define {
						access: None,
						target: Box::new(target.clone()),
						body: Box::new(body),
					};
					self.evaluate(&define)?;
				}
			}
			if shows {
				// TI 6.3 shows `Width 7` (session S3); the guide's `Request "Radius: ",r` shows `Radius: 6/2`.
				let gap = if prompt.ends_with(char::is_whitespace) { "" } else { " " };
				self.io.echo(&[format!("{prompt}{gap}"), text.clone()]);
			}
		}
		if let Some(s) = status {
			self.set_var(f, s, MathNode::int(u64::from(answer.is_some())))?;
		}
		Ok(())
	}

	/// Stores into a local, or a global from a program; a function may change only its locals.
	fn set_var(&mut self, f: &mut Frame, name: &str, v: MathNode) -> Result<(), Halt> {
		if f.local(name).is_some() {
			f.set_local(name, Some(v));
			return Ok(());
		}
		if f.func {
			return Err(CasError::ti(450).into());
		}
		self.cas.define(name, Definition::Value(v), &self.settings)?;
		Ok(())
	}

	/// An expression statement inside a body.
	fn statement(&mut self, f: &mut Frame, n: &MathNode) -> Result<(), Halt> {
		let (target, value) = match n {
			MathNode::Binary {
				op: BinaryOp::Store,
				lhs,
				rhs,
			} => (Some(&**rhs), Some(&**lhs)),
			MathNode::Binary {
				op: BinaryOp::Assign,
				lhs,
				rhs,
			} => (Some(&**lhs), Some(&**rhs)),
			_ => (None, None),
		};
		if let (Some(target), Some(value)) = (target, value) {
			return self.store(f, target, value);
		}
		match n {
			MathNode::Define { target, body, .. } => {
				if let MathNode::Symbol(name) = &**target
					&& f.local(name).is_some()
				{
					let v = self.eval(f, body)?;
					f.set_local(name, Some(v));
					return Ok(());
				}
				if f.func {
					return Err(CasError::ti(450).into());
				}
				// The error is at this statement's line, not the inner body's.
				check_define(n).map_err(|e| Halt::from(e.error))?;
				let skip = params_of(target);
				let body = self.prepare(f, body, &skip, false)?;
				let define = MathNode::Define {
					access: None,
					target: target.clone(),
					body: Box::new(body),
				};
				self.evaluate(&define)?;
			}
			MathNode::Call { name, args } if self.program(&self.resolve(f, name)).is_some() => {
				if f.func {
					return Err(CasError::ti(580).into());
				}
				let args = args.iter().map(|a| self.eval(f, a)).collect::<Result<Vec<_>, _>>()?;
				self.call(&self.resolve(f, name), args)?;
			}
			MathNode::Statements(v) => v.iter().try_for_each(|s| self.statement(f, s))?,
			MathNode::Command { name, .. } if HUB.contains(&name.as_str()) => {}
			// Commands take names (`DelVar a`): only their other arguments see the locals.
			MathNode::Command { name, args } => {
				let args = args
					.iter()
					.map(|a| match a {
						MathNode::Symbol(_) => Ok(a.clone()),
						_ => self.prepare(f, a, &[], true),
					})
					.collect::<Result<Vec<_>, _>>()?;
				let c = MathNode::Command {
					name: name.clone(),
					args,
				};
				self.evaluate(&c)?;
			}
			_ => f.last = Some(self.eval(f, n)?),
		}
		Ok(())
	}

	fn store(&mut self, f: &mut Frame, target: &MathNode, value: &MathNode) -> Result<(), Halt> {
		match target {
			MathNode::Symbol(name) => {
				let v = self.eval(f, value)?;
				self.set_var(f, name, v.clone())?;
				f.last = Some(v);
			}
			MathNode::Index { base, indices } if matches!(&**base, MathNode::Symbol(n) if f.local(n).is_some()) => {
				let MathNode::Symbol(name) = &**base else {
					unreachable!("matched")
				};
				let v = self.eval(f, value)?;
				let idx = indices
					.iter()
					.map(|i| self.eval(f, i).and_then(|n| Ok(index(&n, &self.settings)?)))
					.collect::<Result<Vec<_>, _>>()?;
				let current = f.local(name).cloned().flatten().ok_or(CasError::ti(960))?;
				let updated = set_element(current, &idx, v.clone())?;
				size(&updated, MAX_VALUE).ok_or(error::LOW_MEMORY)?;
				f.set_local(name, Some(updated));
				f.last = Some(v);
			}
			_ => {
				if f.func {
					return Err(CasError::ti(450).into());
				}
				let skip = params_of(target);
				let value = self.prepare(f, value, &skip, skip.is_empty())?;
				let target = match target {
					MathNode::Index { base, indices } => MathNode::Index {
						base: base.clone(),
						indices: indices
							.iter()
							.map(|i| self.prepare(f, i, &[], true))
							.collect::<Result<_, _>>()?,
					},
					t => t.clone(),
				};
				let st = MathNode::binary(BinaryOp::Store, value, target);
				f.last = Some(self.evaluate(&st)?.value);
			}
		}
		Ok(())
	}

	/// [`Cas::evaluate`], with TI's `Low Memory` for a value past [`MAX_VALUE`].
	fn evaluate(&mut self, n: &MathNode) -> Result<Outcome, Halt> {
		let o = self.cas.evaluate(n, &self.settings)?;
		size(&o.value, MAX_VALUE).ok_or(error::LOW_MEMORY)?;
		Ok(o)
	}

	/// Evaluates an expression with the frame's locals and the stored functions it calls.
	fn eval(&mut self, f: &Frame, n: &MathNode) -> Result<MathNode, Halt> {
		let p = self.prepare(f, n, &[], true)?;
		Ok(self.evaluate(&p)?.value)
	}

	/// A value as the history shows it (`Disp`): rounded to the display digits.
	fn shown(&mut self, f: &Frame, n: &MathNode) -> Result<MathNode, Halt> {
		let p = self.prepare(f, n, &[], true)?;
		Ok(self.evaluate(&p)?.display)
	}

	/// Puts the locals' values in (except names in `skip`, which a call binds) and, with `expand`, replaces calls
	/// of stored `Func` blocks by their values.
	fn prepare(&mut self, f: &Frame, n: &MathNode, skip: &[String], expand: bool) -> Result<MathNode, Halt> {
		self.room()?;
		match n {
			MathNode::Symbol(s) if !skip.iter().any(|k| k.eq_ignore_ascii_case(s)) => Ok(match f.local(s) {
				Some(Some(v)) => v.clone(),
				_ => MathNode::Symbol(self.resolve(f, s)),
			}),
			MathNode::Call { name, args } if name.eq_ignore_ascii_case("getKey") => {
				let wait = match args.as_slice() {
					[] => false,
					[a] => number(&self.eval(f, a)?, &self.settings)? != 0.0,
					_ => return Err(CasError::ti(940).into()),
				};
				let k = self.io.key(wait);
				self.broken()?;
				Ok(MathNode::Str(k))
			}
			MathNode::Call { name, args } => {
				let name = &self.resolve(f, name);
				let stored = f.local(name).is_none() && self.cas.definition(name).is_some();
				// `seq(k^2,k,1,n)`: the call binds k in its expression and its variable argument only.
				let var = |i: usize| !stored && binds(name, i);
				let mut inner = skip.to_vec();
				if let Some(MathNode::Symbol(k)) = args.get(1).filter(|_| var(1)) {
					inner.push(k.clone());
				}
				let args = args
					.iter()
					.enumerate()
					.map(|(i, a)| self.prepare(f, a, if i == 0 || var(i) { &inner } else { skip }, expand))
					.collect::<Result<Vec<_>, _>>()?;
				let user_func = stored
					&& matches!(
						self.cas.definition(name),
						Some(Definition::Program {
							kind: BlockKind::Func,
							..
						})
					);
				if expand && user_func {
					let values = args
						.iter()
						.map(|a| Ok(self.evaluate(a)?.value))
						.collect::<Result<Vec<_>, Halt>>()?;
					// ponytail: a Func inside seq()/solve() runs once on the symbolic argument, not per value.
					return self.call(name, values).map(|v| v.unwrap_or_else(done));
				}
				Ok(MathNode::Call {
					name: name.clone(),
					args,
				})
			}
			other => map(other, &mut |c| self.prepare(f, c, skip, expand)),
		}
	}
}

/// Whether argument `i` of a built-in is a variable the call binds: the index of `seq`, Σ and Π. TI 6.3 binds
/// Σ's but gives `d(x^p,x)` and `solve(…,x,y)` the locals' values (session S3), so other calls see the locals.
fn binds(name: &str, i: usize) -> bool {
	i == 1 && (name.eq_ignore_ascii_case("seq") || [SUM, PRODUCT].contains(&name))
}

/// The parameter names of a function header `f(x,y)`.
fn params_of(target: &MathNode) -> Vec<String> {
	match target {
		MathNode::Call { args, .. } => args
			.iter()
			.filter_map(|a| match a {
				MathNode::Symbol(s) => Some(s.clone()),
				_ => None,
			})
			.collect(),
		_ => Vec::new(),
	}
}

enum Next {
	Go(usize),
	Flow(Flow),
}
