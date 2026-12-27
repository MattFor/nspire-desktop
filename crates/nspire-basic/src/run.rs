//! The interpreter: runs compiled bodies ([`crate::compile`]) against a [`Cas`] that holds the problem's variables.

use crate::draw::{self, Draw, Window};
use crate::error::{self, Error};
use crate::parse::{Code, Ins, Op, compile, compile_new};
use nspire_cas::{Cas, CasError, Definition, Outcome};
use nspire_math::clock::Instant;
use nspire_math::eval::{NoEnvironment, Value, evaluate};
use nspire_math::format::{CalculationMode, DisplaySettings, format_full, format_result};
use nspire_math::{
	BinaryOp, BlockKind, Constant, DERIVATIVE, INTEGRAL, LibraryAccess, MathNode, Number, PRODUCT, PrefixOp, SUM,
	name_key, parse, same_name,
};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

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
	/// A drawing command. `false` when there is no drawing screen: TI has one on the handheld and in the handheld
	/// view of its computer software.
	fn draw(&mut self, what: Draw) -> bool {
		let _ = what;
		false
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

/// TI-Innovator Hub commands: with no hub attached TI 6.3 runs them without an error and stores nothing; the app
/// never has one (ui-reference 13.3).
const HUB: &[&str] = &["Send", "Get", "GetStr", "RefreshProbeVars"];

/// Starts the engine's name for a local variable that a command works on; no variable of a document has it.
const LOCAL: char = '\u{2}';

/// Calls of one function or program that may be active at once before TI's `Recursion too deep`. [`MAX_STACK`] keeps
/// the stack safe whatever the count.
const MAX_CALLS: usize = 255;

/// Stack of a thread that runs entries: TI's 255 active calls fit, about 40 KiB each in a debug build.
pub use nspire_cas::STACK;

/// Stack that calls and nested expressions together may take before TI's `Recursion too deep`. The work after the
/// last check (the engine on an answer up to 4000 tall) needs the rest of [`STACK`]; a debug build takes about
/// 8 to 10 KiB for each level of an expression, so a call count alone cannot bound it.
const MAX_STACK: usize = STACK - (40 << 20);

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
	/// Functions and programs defined under a local name, with the engine's names for them.
	functions: Vec<(String, String)>,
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
			functions: Vec::new(),
			func,
			slots: vec![(MathNode::Void, MathNode::Void); slots],
			tries: Vec::new(),
			err: None,
			last: None,
			library: None,
		}
	}

	fn local(&self, name: &str) -> Option<&Option<MathNode>> {
		let key = name_key(name);
		self.locals.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
	}

	fn set_local(&mut self, name: &str, value: Option<MathNode>) {
		let key = name_key(name);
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
	/// The functions and programs that run now, the outermost first.
	calls: Vec<String>,
	/// [`stack_here`] when the run started.
	base: usize,
	/// `SetWindow` of the run.
	window: Option<Window>,
	/// Whether the drawing screen is shown: no dialogs then, as in TI.
	graphics: bool,
	/// The warnings of everything the entry worked out.
	warnings: Vec<u16>,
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
		warnings: Vec::new(),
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

/// Whether a number has a decimal point; `None` for anything else than a number of an ordinary size.
fn decimal(n: &MathNode) -> Option<bool> {
	match n {
		MathNode::Number(Number::Integer(_)) => Some(false),
		MathNode::Number(Number::Float(d)) => (d.exponent.abs() < 60 && d.digits.bits() < 100).then_some(true),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => decimal(arg),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => match (lhs.as_ref(), rhs.as_ref()) {
			(MathNode::Number(Number::Integer(_)), MathNode::Number(Number::Integer(d))) if *d != 0u32.into() => {
				Some(false)
			}
			_ => None,
		},
		_ => None,
	}
}

/// The whole number that `i`, `i+1` or `2*i-1` is, without decimals in it.
fn whole(n: &MathNode) -> Option<i64> {
	match n {
		MathNode::Number(Number::Integer(v)) => i64::try_from(v).ok(),
		MathNode::Binary { op, lhs, rhs } => {
			let (a, b) = (whole(lhs)?, whole(rhs)?);
			match op {
				BinaryOp::Add => a.checked_add(b),
				BinaryOp::Sub => a.checked_sub(b),
				BinaryOp::Mul => a.checked_mul(b),
				_ => None,
			}
		}
		_ => None,
	}
}

/// `all[indices]` for a list or matrix of numbers, with the element alone in it: the engine goes through the whole
/// entry many times. `None` for a mix of exact numbers and decimals: a decimal anywhere can make the whole entry
/// approximate.
fn element(all: &MathNode, indices: &[MathNode]) -> Option<MathNode> {
	let at = |i: &MathNode| usize::try_from(whole(i)?).ok()?.checked_sub(1);
	let (rows, item) = match (all, indices) {
		(MathNode::List(v), [i]) => (std::slice::from_ref(v), v.get(at(i)?)?),
		(MathNode::Matrix(rows), [i, j]) => (rows.as_slice(), rows.get(at(i)?)?.get(at(j)?)?),
		_ => return None,
	};
	let kind = Some(decimal(item)?);
	if rows.iter().flatten().any(|n| decimal(n) != kind) {
		return None;
	}
	let kept = vec![item.clone()];
	Some(MathNode::Index {
		base: Box::new(match all {
			MathNode::Matrix(_) => MathNode::Matrix(vec![kept]),
			_ => MathNode::List(kept),
		}),
		indices: vec![MathNode::int(1); indices.len()],
	})
}

fn set_element(current: MathNode, idx: &[usize], v: MathNode) -> Result<MathNode, CasError> {
	match (current, idx) {
		(_, _) if matches!(v, MathNode::List(_)) => Err(CasError::ti(260)),
		(MathNode::Matrix(mut rows), [r]) => match (rows.get_mut(r - 1), v) {
			(Some(row), MathNode::Matrix(v)) if v.len() == 1 && v[0].len() == row.len() => {
				row.clone_from(&v[0]);
				Ok(MathNode::Matrix(rows))
			}
			_ => Err(CasError::ti(230)),
		},
		(_, _) if matches!(v, MathNode::Matrix(_)) => Err(CasError::ti(230)),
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
/// `RequestStr`, `Text`, `Wait`, `Stop`, `Try`, `ClrErr` or `PassErr` (TI 6.3 refuses them at `Define`).
///
/// # Errors
/// TI's message and the line it is on.
pub fn check(kind: BlockKind, lines: &[String]) -> Result<(), Error> {
	let code = compile_new(lines)?;
	let refused = |i: &&Ins| {
		matches!(
			i.op,
			Op::Request { .. } | Op::Text(..) | Op::Wait(_) | Op::Stop | Op::Try(_) | Op::ClrErr | Op::PassErr
		)
	};
	match code.ins.iter().find(refused) {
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

/// A word of a loop, an `If` or a `Try` typed on the entry line: `For i,1,3:b:=i:EndFor`.
fn is_block_word(n: &MathNode) -> bool {
	const WORDS: [&str; 14] = [
		"For", "EndFor", "While", "EndWhile", "Loop", "EndLoop", "If", "Else", "ElseIf", "EndIf", "Try", "EndTry",
		"Exit", "Cycle",
	];
	matches!(n, MathNode::Command { name, .. } if WORDS.contains(&name.as_str()))
}

/// Whether an entry needs the interpreter: it calls a stored `Func`/`Prgm` block, uses an I/O command or has a loop.
fn needs_interpreter(cas: &dyn Cas, n: &MathNode) -> bool {
	let here = match n {
		MathNode::Call { name, .. } => {
			name.eq_ignore_ascii_case("getKey") || matches!(cas.definition(name), Some(Definition::Program { .. }))
		}
		MathNode::Command { name, .. } => {
			["Disp", "Request", "RequestStr", "Text", "Wait", "DispAt"].contains(&name.as_str())
				|| HUB.contains(&name.as_str())
				|| is_block_word(n)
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
/// lines and dialogs go to `io`; any other entry goes straight to [`Cas::evaluate`]. Needs a stack of [`STACK`],
/// as the desktop's CAS thread has.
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
	if statements.iter().any(is_block_word) {
		// The parser reads the Then of `If a=1 Then` as a factor.
		let line = |n: &MathNode| match nspire_math::to_linear(n) {
			l if is_block_word(n) => l.strip_suffix("*Then").map_or(l.clone(), |c| format!("{c} Then")),
			l => l,
		};
		let lines: Vec<String> = statements.iter().map(line).collect();
		// The entry has no lines to name.
		let no_line = |e: Error| Error { line: None, ..e };
		let code = compile(&lines).map_err(no_line)?;
		let mut frame = Frame::new(false, code.slots);
		let value = match it.exec(&code, &mut frame, None) {
			Ok(_) => frame.last.unwrap_or_else(done),
			Err(Halt::Stop) => done(),
			Err(Halt::Error(e)) => return Err(no_line(e)),
		};
		let mut last = outcome(value, settings);
		last.warnings = it.warnings;
		return Ok(last);
	}
	let mut frame = Frame::new(false, 0);
	let mut last = outcome(done(), settings);
	for st in &statements {
		match it.top(&mut frame, st) {
			Ok(o) => last = o,
			Err(Halt::Stop) => return Ok(outcome(done(), settings)),
			Err(Halt::Error(e)) => return Err(e),
		}
	}
	last.warnings = it.warnings;
	Ok(last)
}

impl<'a> Interpreter<'a> {
	/// An interpreter on `cas` with the document's settings.
	pub fn new(cas: &'a mut dyn Cas, io: &'a mut dyn Io, settings: &DisplaySettings) -> Self {
		Interpreter {
			cas,
			io,
			settings: *settings,
			calls: Vec::new(),
			base: stack_here(),
			window: None,
			graphics: false,
			warnings: Vec::new(),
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
		let key = name_key(name);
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

	/// The engine's name for `name`: a local function has one of its own, and inside a library object a name of its
	/// library needs no `library\` prefix.
	fn resolve(&self, f: &Frame, name: &str) -> String {
		if let Some((_, own)) = f.functions.iter().find(|(n, _)| same_name(n, name)) {
			return own.clone();
		}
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
		if self.calls.iter().filter(|c| same_name(c, name)).count() >= MAX_CALLS {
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
		self.calls.push(name.to_owned());
		// setMode() lasts until the program or function that called it ends.
		let settings = self.settings;
		let r = self.exec(&code, &mut f, Some(name));
		self.settings = settings;
		self.calls.pop();
		for (_, own) in std::mem::take(&mut f.functions) {
			self.cas.delete(&own)?;
		}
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
			match self.broken().and_then(|()| self.step(code, f, ip)) {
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
					// Break and a Goto without its label (490) are no errors a Try block handles.
					match f.tries.pop() {
						Some(handler) if ![180, 490].contains(&e.error.code()) => {
							f.set_local("errCode", Some(MathNode::int(u64::from(e.error.code()))));
							f.err = Some(e);
							ip = handler;
						}
						_ => return Err(Halt::Error(e)),
					}
				}
				// TI: the Else of a Try block also runs after a Stop, here or in a program that the block called.
				Err(Halt::Stop) => {
					let Some(handler) = f.tries.pop() else {
						return Err(Halt::Stop);
					};
					f.set_local("errCode", Some(MathNode::int(0)));
					f.err = None;
					ip = handler;
				}
			}
		}
		Ok(Flow::End)
	}

	fn condition(&mut self, f: &Frame, n: &MathNode) -> Result<bool, Halt> {
		fn holds(v: &MathNode) -> Option<bool> {
			match v {
				MathNode::Constant(Constant::True) => Some(true),
				MathNode::Constant(Constant::False) => Some(false),
				// A list or matrix holds when every element does.
				MathNode::List(v) => v.iter().try_fold(true, |all, v| Some(all & holds(v)?)),
				MathNode::Matrix(rows) => rows.iter().flatten().try_fold(true, |all, v| Some(all & holds(v)?)),
				_ => None,
			}
		}
		holds(&self.eval(f, n)?).ok_or_else(|| error::CONDITION.into())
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
					// The worker of a web page cannot sleep.
					if !cfg!(target_arch = "wasm32") {
						std::thread::sleep(left.min(Duration::from_millis(20)));
					}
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
			Op::Draw(word, args) => self.draw(f, word, args)?,
			// A name that is a local already keeps its value.
			Op::Local(names) => {
				for n in names {
					if f.local(n).is_none() {
						f.set_local(n, None);
					}
				}
			}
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
				self.set_var(f, var, start.clone())?;
				let mut zero = false;
				for v in [&start, &end, &step] {
					zero = self.approximate(v).map_err(|_| Halt::from(CasError::ti(260)))? == 0.0;
				}
				if zero {
					return Err(CasError::ti(260).into());
				}
				f.slots[*slot] = (end, step);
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
				if self.graphics {
					return Err(error::TEXT_IN_GRAPHICS.into());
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

	/// The number an argument of a drawing command stands for (`√(2)` and `π` too).
	fn real(&mut self, f: &Frame, n: &MathNode) -> Result<f64, Halt> {
		let v = self.eval(f, n)?;
		self.approximate(&v)
	}

	fn approximate(&mut self, v: &MathNode) -> Result<f64, Halt> {
		let settings = DisplaySettings {
			calculation: CalculationMode::Approximate,
			..self.settings
		};
		if let Ok(x) = number(v, &settings) {
			return Ok(x);
		}
		Ok(number(&self.cas.evaluate(v, &settings)?.value, &settings)?)
	}

	fn draw(&mut self, f: &Frame, word: &str, args: &[MathNode]) -> Result<(), Halt> {
		let what = match word {
			"drawtext" => {
				let at = [self.real(f, &args[0])?, self.real(f, &args[1])?];
				let values = args[2..].iter().map(|a| self.shown(f, a)).collect::<Result<_, _>>()?;
				draw::text(&at, values, self.window)?
			}
			"drawpoly" | "fillpoly" => {
				let values = args.iter().map(|a| self.eval(f, a)).collect::<Result<Vec<_>, _>>()?;
				let numbers = |it: &mut Self, v: &[MathNode]| v.iter().map(|n| it.approximate(n)).collect();
				let (xs, ys): (Vec<f64>, Vec<f64>) = match values.as_slice() {
					[MathNode::List(xs), MathNode::List(ys)] => (numbers(self, xs)?, numbers(self, ys)?),
					all => {
						let all: Result<Vec<f64>, Halt> = numbers(self, all);
						let all = all?;
						let every = |from: usize| all.iter().skip(from).step_by(2).copied().collect();
						(every(0), every(1))
					}
				};
				draw::poly(word, &xs, &ys, self.window)?
			}
			_ => {
				let numbers = args.iter().map(|a| self.real(f, a)).collect::<Result<Vec<_>, _>>()?;
				draw::command(word, &numbers, &mut self.window)?
			}
		};
		if !self.io.draw(what) {
			return Err(error::DRAW_UNAVAILABLE.into());
		}
		self.graphics = true;
		Ok(())
	}

	/// `setMode(mode,setting)` or a list of such pairs: what was set before, in the same form.
	fn set_modes(&mut self, args: &[MathNode]) -> Result<MathNode, Halt> {
		let pairs = match args {
			[MathNode::List(pairs)] => pairs.as_slice(),
			[_, _] => args,
			[_] | [] => return Err(CasError::ti(930).into()),
			_ => return Err(CasError::ti(940).into()),
		};
		let (pairs, []) = pairs.as_chunks::<2>() else {
			return Err(CasError::ti(40).into());
		};
		let mut old = Vec::new();
		let mut settings = self.settings;
		for [mode, value] in pairs {
			let domain = || CasError::ti(260);
			let number = |n| {
				let n = number(n, &self.settings).map_err(|_| CasError::ti(40))?;
				if n.fract() == 0.0 && (1.0..=255.0).contains(&n) {
					Ok(n as u8)
				} else {
					Err(domain())
				}
			};
			let (mode, value) = (number(mode)?, number(value)?);
			let before = settings.mode(mode).ok_or_else(domain)?;
			if !settings.set_mode(mode, value) {
				return Err(domain().into());
			}
			old.extend([mode, before].map(|n| MathNode::int(u64::from(n))));
		}
		self.settings = settings;
		Ok(match args {
			[_] => MathNode::List(old),
			_ => old.swap_remove(1),
		})
	}

	/// A command. Its names may be locals (`SortA l`, `DelVar x`): the engine gets them under a name of their own,
	/// and what the command left there goes back.
	fn command(&mut self, f: &mut Frame, name: &str, args: &[MathNode]) -> Result<(), Halt> {
		// TI's DelVar leaves a local as it is.
		let is_local = |a: &MathNode| matches!(a, MathNode::Symbol(s) if f.local(s).is_some());
		if name.eq_ignore_ascii_case("DelVar") && args.iter().any(is_local) {
			let args: Vec<MathNode> = args.iter().filter(|a| !is_local(a)).cloned().collect();
			return if args.is_empty() {
				Ok(())
			} else {
				self.command(f, name, &args)
			};
		}
		let mut lent: Vec<(String, String)> = Vec::new();
		let mut given = Vec::with_capacity(args.len());
		for a in args {
			let named = self.indirect(f, a)?;
			let a = named.as_ref().unwrap_or(a);
			given.push(match a {
				MathNode::Symbol(s) if f.local(s).is_some() => {
					let own = format!("{LOCAL}{}", name_key(s));
					if !lent.iter().any(|(_, o)| *o == own) {
						lent.push((s.clone(), own.clone()));
					}
					MathNode::Symbol(own)
				}
				MathNode::Symbol(_) => a.clone(),
				_ => self.prepare(f, a, &[], true)?,
			});
		}
		let mut result = Ok(());
		for (local, own) in &lent {
			if let Some(Some(v)) = f.local(local) {
				let v = Definition::Value(v.clone());
				result = result.and_then(|()| self.cas.define(own, v, &self.settings));
			}
		}
		let result = result.map_err(Halt::from).and_then(|()| {
			self.evaluate(&MathNode::Command {
				name: name.to_owned(),
				args: given,
			})
		});
		// The engine keeps a lock with the name, which the next local of that name would meet.
		if name.eq_ignore_ascii_case("lock") && !lent.is_empty() {
			self.evaluate(&MathNode::Command {
				name: "unLock".to_owned(),
				args: lent.iter().map(|(_, own)| MathNode::Symbol(own.clone())).collect(),
			})?;
		}
		for (local, own) in lent {
			let left = match self.cas.definition(&own) {
				Some(Definition::Value(v)) => Some(v.clone()),
				_ => None,
			};
			f.set_local(&local, left);
			self.cas.delete(&own)?;
		}
		result.map(|_| ())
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
		if self.graphics {
			return Err(if string {
				error::REQUESTSTR_IN_GRAPHICS
			} else {
				error::REQUEST_IN_GRAPHICS
			}
			.into());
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
				// TI 6.3 shows `Width 7`; the guide's `Request "Radius: ",r` shows `Radius: 6/2`.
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
		if mentions(&v, name) {
			return Err(CasError::ti(190).into());
		}
		self.cas.check_store(name, 680)?;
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
			MathNode::Define { target, body, access } => {
				if let MathNode::Symbol(name) = &**target
					&& f.local(name).is_some()
				{
					let v = self.eval(f, body)?;
					f.set_local(name, Some(v));
					return Ok(());
				}
				// The error is at this statement's line, not the inner body's.
				check_define(n).map_err(|e| Halt::from(e.error))?;
				self.define(f, target, body, *access)?;
			}
			MathNode::Call { name, args } if self.program(&self.resolve(f, name)).is_some() => {
				if f.func {
					return Err(CasError::ti(580).into());
				}
				let args = args.iter().map(|a| self.eval(f, a)).collect::<Result<Vec<_>, _>>()?;
				self.call(&self.resolve(f, name), args)?;
			}
			// `expr("5→"&name)` stores as the text would.
			MathNode::Call { name, args } if name.eq_ignore_ascii_case("expr") && args.len() == 1 => {
				let text = self.eval(f, &args[0])?;
				match parsed(&text).filter(is_store) {
					Some(p) => self.statement(f, &p)?,
					None => f.last = Some(self.eval(f, &call("expr", text))?),
				}
			}
			MathNode::Statements(v) => v.iter().try_for_each(|s| self.statement(f, s))?,
			MathNode::Command { name, .. } if HUB.contains(&name.as_str()) => {}
			MathNode::Command { name, args } => self.command(f, name, args)?,
			_ => f.last = Some(self.eval(f, n)?),
		}
		Ok(())
	}

	/// `Define` and the other stores to `name(…)`: a function may only define one under a local name, and what has a
	/// local name goes with its program.
	fn define(
		&mut self,
		f: &mut Frame,
		target: &MathNode,
		body: &MathNode,
		access: Option<LibraryAccess>,
	) -> Result<(), Halt> {
		let body = self.prepare(f, body, &params_of(target), false)?;
		let mut target = target.clone();
		match &mut target {
			MathNode::Call { name, .. } if f.local(name).is_some() => {
				let key = name_key(name);
				let own = format!("{LOCAL}{}{LOCAL}{key}", self.calls.len());
				if !f.functions.iter().any(|(n, _)| *n == key) {
					f.functions.push((key, own.clone()));
				}
				*name = own;
			}
			_ if f.func => return Err(CasError::ti(450).into()),
			_ => {}
		}
		self.evaluate(&MathNode::Define {
			access,
			target: Box::new(target),
			body: Box::new(body),
		})?;
		Ok(())
	}

	fn store(&mut self, f: &mut Frame, target: &MathNode, value: &MathNode) -> Result<(), Halt> {
		let named = self.indirect(f, target)?;
		match named.as_ref().unwrap_or(target) {
			MathNode::Call { .. } => self.define(f, target, value, None)?,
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
					.map(|i| {
						let i = self.eval(f, i)?;
						index(&i, &self.settings).map_err(|_| Halt::from(CasError::ti(350)))
					})
					.collect::<Result<Vec<_>, _>>()?;
				let updated = match f.local(name).cloned().flatten() {
					Some(current) => set_element(current, &idx, v.clone())?,
					// The first element makes the list.
					None if idx == [1] => MathNode::List(vec![v.clone()]),
					None => return Err(CasError::ti(230).into()),
				};
				size(&updated, MAX_VALUE).ok_or(error::LOW_MEMORY)?;
				f.set_local(name, Some(updated));
				f.last = Some(v);
			}
			_ => {
				if f.func {
					return Err(CasError::ti(450).into());
				}
				let value = self.prepare(f, value, &[], true)?;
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
		for w in &o.warnings {
			if !self.warnings.contains(w) {
				self.warnings.push(*w);
			}
		}
		size(&o.value, MAX_VALUE).ok_or(error::LOW_MEMORY)?;
		Ok(o)
	}

	/// Evaluates an expression with the frame's locals and the stored functions it calls.
	fn eval(&mut self, f: &Frame, n: &MathNode) -> Result<MathNode, Halt> {
		Ok(self.outcome(f, n)?.value)
	}

	/// A value as the history shows it (`Disp`): rounded to the display digits.
	fn shown(&mut self, f: &Frame, n: &MathNode) -> Result<MathNode, Halt> {
		Ok(self.outcome(f, n)?.display)
	}

	fn outcome(&mut self, f: &Frame, n: &MathNode) -> Result<Outcome, Halt> {
		let before = self.settings;
		let p = self.prepare(f, n, &[], true)?;
		// A setMode() in the expression counts from the next one on.
		let after = std::mem::replace(&mut self.settings, before);
		if matches!(n, MathNode::Call { name, .. } if name.eq_ignore_ascii_case("setMode")) {
			self.settings = after;
			// The numbers of modes have no point, also in Approximate mode.
			return Ok(Outcome {
				display: p.clone(),
				full: p.clone(),
				value: p,
				warnings: Vec::new(),
			});
		}
		let r = self.evaluate(&p);
		self.settings = after;
		r
	}

	/// The variable `#text` names.
	fn indirect(&mut self, f: &Frame, n: &MathNode) -> Result<Option<MathNode>, Halt> {
		let MathNode::Prefix {
			op: PrefixOp::Indirection,
			arg,
		} = n
		else {
			return Ok(None);
		};
		Ok(parsed(&self.eval(f, arg)?).filter(|p| matches!(p, MathNode::Symbol(_))))
	}

	/// The value of an expression that binds the locals `vars`. The engine gets names of their own for them, since a
	/// variable of the problem may have the same name; what is left of them in the value are the locals again.
	fn bound(&mut self, f: &Frame, n: MathNode, vars: &[String], skip: &[String]) -> Result<MathNode, Halt> {
		let own = |v: &str| format!("{LOCAL}{}", name_key(v));
		let names = || vars.iter().chain(skip);
		let n = names().fold(n, |n, v| replaced(&n, v, &MathNode::Symbol(own(v))));
		let mut value = self.evaluate(&n)?.value;
		// Not by `prepare`: it would work out an integral without a closed form again and again.
		for v in vars.iter().filter(|v| !skip.iter().any(|k| same_name(k, v))) {
			value = match f.local(v) {
				Some(x) => released(&value, &own(v), x.as_ref())?,
				None => replaced(&value, &own(v), &MathNode::Symbol(self.resolve(f, v))),
			};
		}
		Ok(names().fold(value, |n, v| replaced(&n, &own(v), &MathNode::Symbol(v.clone()))))
	}

	/// The conditions after `|`: the names they give values to are `inner`'s, their values the frame's.
	fn conditions(&mut self, f: &Frame, n: &MathNode, skip: &[String], inner: &[String]) -> Result<MathNode, Halt> {
		Ok(match n {
			MathNode::Binary {
				op: op @ (BinaryOp::And | BinaryOp::Or),
				lhs,
				rhs,
			} => MathNode::binary(
				*op,
				self.conditions(f, lhs, skip, inner)?,
				self.conditions(f, rhs, skip, inner)?,
			),
			MathNode::Binary { op, lhs, rhs } => MathNode::binary(
				*op,
				self.prepare(f, lhs, inner, true)?,
				self.prepare(f, rhs, skip, true)?,
			),
			other => self.prepare(f, other, inner, true)?,
		})
	}

	/// Whether `n` calls a stored `Func` block.
	fn calls_function(&self, f: &Frame, n: &MathNode) -> bool {
		let mut any = matches!(n, MathNode::Call { name, .. } if matches!(
			self.cas.definition(&self.resolve(f, name)),
			Some(Definition::Program { kind: BlockKind::Func, .. })
		));
		let _ = map(n, &mut |c| {
			any = any || self.calls_function(f, c);
			Ok(MathNode::Void)
		});
		any
	}

	/// `seq`, Σ and Π over a stored function: it runs for each value of the index, as it may branch on it. None when
	/// the bounds are no numbers, or for another call.
	fn each(&mut self, f: &Frame, name: &str, args: &[MathNode], skip: &[String]) -> Result<Option<MathNode>, Halt> {
		let [body, MathNode::Symbol(k), low, high, step @ ..] = args else {
			return Ok(None);
		};
		if step.len() > 1 || !self.calls_function(f, body) {
			return Ok(None);
		}
		let one = MathNode::int(1);
		let bounds = [low, high, step.first().unwrap_or(&one)].map(|b| {
			self.prepare(f, b, skip, true)
				.and_then(|b| Ok(self.evaluate(&b)?.value))
		});
		let [low, high, step] = bounds;
		let (low, high, step) = (low?, high?, step?);
		let number = |n: &MathNode| number(n, &self.settings).ok();
		let (Some(from), Some(to), Some(by)) = (number(&low), number(&high), number(&step)) else {
			return Ok(None);
		};
		let count = ((to - from) / by + 1e-9).floor();
		if !(0.0..MAX_VALUE as f64).contains(&count) {
			return Ok(None);
		}
		let mut values = Vec::new();
		let mut at = low;
		for _ in 0..=count as usize {
			self.broken()?;
			let body = self.prepare(f, &replaced(body, k, &at), skip, true)?;
			values.push(self.evaluate(&body)?.value);
			at = self.evaluate(&MathNode::binary(BinaryOp::Add, at, step.clone()))?.value;
		}
		let list = MathNode::List(values);
		Ok(Some(match name {
			SUM => call("sum", list),
			PRODUCT => call("product", list),
			_ => list,
		}))
	}

	/// What a condition says; None when it is neither true nor false, or has a name that a call around it binds.
	fn decided(&mut self, f: &Frame, n: &MathNode, skip: &[String]) -> Result<Option<bool>, Halt> {
		let n = self.prepare(f, n, skip, true)?;
		if skip.iter().any(|k| mentions(&n, k)) {
			return Ok(None);
		}
		Ok(match self.evaluate(&n)?.value {
			MathNode::Constant(Constant::True) => Some(true),
			MathNode::Constant(Constant::False) => Some(false),
			_ => None,
		})
	}

	/// The argument that `when` or `piecewise` picks once its conditions are known. TI does not evaluate the others,
	/// so a function may call itself there.
	fn chosen<'n>(
		&mut self,
		f: &Frame,
		name: &str,
		args: &'n [MathNode],
		skip: &[String],
	) -> Result<Option<&'n MathNode>, Halt> {
		const UNDEF: &MathNode = &MathNode::Constant(Constant::Undef);
		if name.eq_ignore_ascii_case("when") {
			return Ok(match args {
				[cond, yes, rest @ ..] if rest.len() <= 2 => match self.decided(f, cond, skip)? {
					Some(true) => Some(yes),
					Some(false) => rest.first().or(Some(UNDEF)),
					None => None,
				},
				_ => None,
			});
		}
		if !name.eq_ignore_ascii_case("piecewise") {
			return Ok(None);
		}
		let (pairs, rest) = args.as_chunks::<2>();
		for [value, cond] in pairs {
			match self.decided(f, cond, skip)? {
				Some(true) => return Ok(Some(value)),
				Some(false) => {}
				None => return Ok(None),
			}
		}
		Ok(rest.first().or(Some(UNDEF)))
	}

	/// Puts the locals' values in (except names in `skip`, which a call binds) and, with `expand`, replaces calls
	/// of stored `Func` blocks by their values.
	fn prepare(&mut self, f: &Frame, n: &MathNode, skip: &[String], expand: bool) -> Result<MathNode, Halt> {
		self.room()?;
		// The body of a definition keeps the whole list.
		if expand
			&& let MathNode::Index { base, indices } = n
			&& let MathNode::Symbol(s) = base.as_ref()
			&& !skip.iter().any(|k| same_name(k, s))
			&& let Some(Some(all @ (MathNode::List(_) | MathNode::Matrix(_)))) = f.local(s)
		{
			let indices = indices
				.iter()
				.map(|i| self.prepare(f, i, skip, expand))
				.collect::<Result<Vec<_>, _>>()?;
			return Ok(element(all, &indices).unwrap_or_else(|| MathNode::Index {
				base: Box::new(all.clone()),
				indices,
			}));
		}
		match n {
			MathNode::Symbol(s) if !skip.iter().any(|k| same_name(k, s)) => Ok(match f.local(s) {
				Some(Some(v)) => v.clone(),
				Some(None) if expand => return Err(CasError::ti(960).into()),
				Some(None) => n.clone(),
				None => MathNode::Symbol(self.resolve(f, s)),
			}),
			MathNode::Prefix {
				op: PrefixOp::Indirection,
				..
			} if expand => match self.indirect(f, n)? {
				Some(name) => self.prepare(f, &name, skip, expand),
				None => map(n, &mut |c| self.prepare(f, c, skip, expand)),
			},
			// The names in the text are the program's.
			MathNode::Call { name, args } if expand && name.eq_ignore_ascii_case("expr") && args.len() == 1 => {
				let text = self.eval(f, &args[0])?;
				match parsed(&text) {
					// Only a statement of its own stores.
					Some(p) if is_store(&p) => Err(CasError::ti(410).into()),
					Some(p) if !matches!(p, MathNode::Command { .. }) => self.prepare(f, &p, skip, expand),
					_ => Ok(call("expr", text)),
				}
			}
			// `x|x=5`: the condition binds the names it gives values to.
			MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} if expand => {
				let mut vars = Vec::new();
				given(rhs, &mut vars);
				let inner = [skip, &vars].concat();
				vars.retain(|v| f.local(v).is_some());
				let lhs = self.prepare(f, lhs, &inner, expand)?;
				let rhs = self.conditions(f, rhs, skip, &inner)?;
				let n = MathNode::binary(BinaryOp::With, lhs, rhs);
				if vars.is_empty() {
					return Ok(n);
				}
				self.bound(f, n, &vars, skip)
			}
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
			MathNode::Call { name, args }
				if expand && name.eq_ignore_ascii_case("setMode") && !self.calls.is_empty() =>
			{
				let args = args.iter().map(|a| self.eval(f, a)).collect::<Result<Vec<_>, _>>()?;
				self.set_modes(&args)
			}
			MathNode::Call { name, .. } if expand && matches!(f.local(name), Some(Some(MathNode::Number(_)))) => {
				Err(CasError::ti(750).into())
			}
			MathNode::Call { name, args } => {
				let name = &self.resolve(f, name);
				let stored = f.local(name).is_none() && self.cas.definition(name).is_some();
				if expand
					&& name.eq_ignore_ascii_case("getType")
					&& let [MathNode::Symbol(s)] = args.as_slice()
					&& let Some(value) = f.local(s)
				{
					let value = value.clone().map(Definition::Value);
					let kind = nspire_cas::commands::type_of_definition(value.as_ref());
					return Ok(MathNode::Str(kind.into()));
				}
				if expand
					&& !stored
					&& indexed(name)
					&& let Some(all) = self.each(f, name, args, skip)?
				{
					return Ok(all);
				}
				if expand
					&& !stored
					&& let Some(chosen) = self.chosen(f, name, args, skip)?
				{
					return self.prepare(f, chosen, skip, expand);
				}
				if expand
					&& !stored
					&& args
						.iter()
						.enumerate()
						.any(|(i, a)| must_name(name, i) && valued(f, a, skip))
				{
					return Err(CasError::ti(140).into());
				}
				// `seq(k^2,k,1,n)`: the call binds k in its expression and its variable argument only.
				let var = |i: usize| !stored && binds(name, i);
				let mut inner = skip.to_vec();
				if let Some(k) = args.get(1).filter(|_| var(1)).and_then(variable) {
					inner.push(k.to_owned());
				}
				let system = expand && !stored && name.eq_ignore_ascii_case("linSolve");
				if system {
					let names = |a: &MathNode| match a {
						MathNode::List(v) => v.clone(),
						a => vec![a.clone()],
					};
					let names = args.iter().skip(1).flat_map(names);
					inner.extend(names.filter_map(|n| variable(&n).map(str::to_owned)));
				}
				let args = args
					.iter()
					.enumerate()
					.map(|(i, a)| {
						let skip = if i == 0 || var(i) || system { &inner } else { skip };
						self.prepare(f, a, skip, expand)
					})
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
					// A Func inside seq()/solve() runs once on the symbolic argument, not for each value.
					return self.call(name, values).map(|v| v.unwrap_or_else(done));
				}
				let call = MathNode::Call {
					name: name.clone(),
					args,
				};
				let var: Vec<String> = inner[skip.len()..].to_vec();
				let own = expand && !indexed(name) && var.iter().any(|v| f.local(v).is_some());
				if own {
					return self.bound(f, call, &var, skip);
				}
				Ok(call)
			}
			other => map(other, &mut |c| self.prepare(f, c, skip, expand)),
		}
	}
}

/// Whether argument `i` of a built-in is a variable the call binds: it works on a name of its own, and what is left
/// of it in the answer gets the local's value (TI 6.3).
fn binds(name: &str, i: usize) -> bool {
	const BINDING: [&str; 20] = [
		DERIVATIVE,
		INTEGRAL,
		"zeros",
		"cZeros",
		"cPolyRoots",
		"centralDiff",
		"normalLine",
		"series",
		"dominantTerm",
		"nsolve",
		"arclen",
		"taylor",
		"tangentline",
		"factor",
		"expand",
		"limit",
		"nint",
		"nderiv",
		"avgrc",
		"polyroots",
	];
	i == 1 && (indexed(name) || BINDING.iter().any(|b| name.eq_ignore_ascii_case(b)))
}

/// Whether argument `i` of a built-in must be a name, which a local with a value is not.
fn must_name(name: &str, i: usize) -> bool {
	let is = |names: &[&str]| names.iter().any(|n| name.eq_ignore_ascii_case(n));
	i == 1 && is(&["fMin", "fMax", "impDif"]) || i == 2 && is(&["impDif"]) || i >= 1 && is(&["solve", "deSolve"])
}

/// Whether `n` is a local that stands for something else than a name; one without a value too.
fn valued(f: &Frame, n: &MathNode, skip: &[String]) -> bool {
	match n {
		MathNode::Symbol(s) if !skip.iter().any(|k| same_name(k, s)) => {
			f.local(s).is_some_and(|v| !matches!(v, Some(MathNode::Symbol(_))))
		}
		MathNode::List(v) => v.iter().any(|n| valued(f, n, skip)),
		_ => false,
	}
}

/// The variable in `x` or `x=3` (`nDeriv` at a value, a guess for `nSolve`).
fn variable(n: &MathNode) -> Option<&str> {
	match n {
		MathNode::Symbol(s) => Some(s),
		MathNode::Binary {
			op: BinaryOp::Eq, lhs, ..
		} => variable(lhs),
		_ => None,
	}
}

/// The calls that count an index: `seq`, Σ and Π.
fn indexed(name: &str) -> bool {
	name.eq_ignore_ascii_case("seq") || [SUM, PRODUCT].contains(&name)
}

fn call(name: &str, arg: MathNode) -> MathNode {
	MathNode::Call {
		name: name.to_owned(),
		args: vec![arg],
	}
}

/// What the text of `expr("…")` or `#"…"` says.
fn parsed(text: &MathNode) -> Option<MathNode> {
	match text {
		MathNode::Str(s) => parse(s).ok(),
		_ => None,
	}
}

fn is_store(n: &MathNode) -> bool {
	matches!(
		n,
		MathNode::Binary {
			op: BinaryOp::Store | BinaryOp::Assign,
			..
		} | MathNode::Define { .. }
			| MathNode::Statements(_)
	)
}

fn mentions(n: &MathNode, name: &str) -> bool {
	let mut any = matches!(n, MathNode::Symbol(s) if same_name(s, name));
	let _ = map(n, &mut |c| {
		any = any || mentions(c, name);
		Ok(MathNode::Void)
	});
	any
}

/// `n` with `value` for the name `name`, except where a call in it binds that name.
fn replaced(n: &MathNode, name: &str, value: &MathNode) -> MathNode {
	let is = |n: &MathNode| matches!(n, MathNode::Symbol(s) if same_name(s, name));
	match n {
		n if is(n) => value.clone(),
		MathNode::Call { name: f, args }
			if !matches!(value, MathNode::Symbol(_))
				&& binds(f, 1)
				&& args.get(1).and_then(variable).is_some_and(|s| same_name(s, name)) =>
		{
			let later = args.iter().skip(2).map(|a| replaced(a, name, value));
			MathNode::Call {
				name: f.clone(),
				args: args[..2].iter().cloned().chain(later).collect(),
			}
		}
		other => map(other, &mut |c| Ok(replaced(c, name, value))).unwrap_or_else(|_| other.clone()),
	}
}

/// `n` with the value of a local where the engine left `own`, its name for the local. A sum, a limit or an integral
/// with bounds that is left keeps its variable; a slope is the one at the value.
fn released(n: &MathNode, own: &str, value: Option<&MathNode>) -> Result<MathNode, Halt> {
	const CLOSED: [&str; 9] = [
		"limit",
		"nInt",
		"arcLen",
		"zeros",
		"cZeros",
		"polyRoots",
		"cPolyRoots",
		"nSolve",
		"linSolve",
	];
	let is = |n: &MathNode| matches!(n, MathNode::Symbol(s) if same_name(s, own));
	let gives = |conditions: &MathNode| {
		let mut names = Vec::new();
		given(conditions, &mut names);
		names.iter().any(|k| same_name(k, own))
	};
	let over = |v: &MathNode| is(v) || matches!(v, MathNode::List(v) if v.iter().any(is));
	match n {
		n if is(n) => value.cloned().ok_or(CasError::ti(960).into()),
		MathNode::Binary {
			op: BinaryOp::With,
			rhs,
			..
		} if gives(rhs) => Ok(n.clone()),
		MathNode::Call { name, args } if args.get(1).is_some_and(over) => {
			let listed = |all: &[&str]| all.iter().any(|b| name.eq_ignore_ascii_case(b));
			if indexed(name) || listed(&CLOSED) || listed(&[INTEGRAL]) && args.len() == 4 {
				let bounds = args.iter().skip(2).map(|a| released(a, own, value));
				let args = args[..2].iter().cloned().map(Ok).chain(bounds);
				return Ok(MathNode::Call {
					name: name.clone(),
					args: args.collect::<Result<_, _>>()?,
				});
			}
			match value {
				Some(x @ MathNode::Symbol(_)) => Ok(replaced(n, own, x)),
				Some(x) => {
					let at = MathNode::binary(BinaryOp::Eq, MathNode::sym(own), x.clone());
					Ok(MathNode::binary(BinaryOp::With, n.clone(), at))
				}
				None => Err(CasError::ti(960).into()),
			}
		}
		other => map(other, &mut |c| released(c, own, value)),
	}
}

/// The names the conditions after `|` give values to.
fn given(n: &MathNode, names: &mut Vec<String>) {
	match n {
		MathNode::Binary {
			op: BinaryOp::And | BinaryOp::Or,
			lhs,
			rhs,
		} => {
			given(lhs, names);
			given(rhs, names);
		}
		MathNode::Binary {
			op: BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge,
			lhs,
			..
		} => {
			if let MathNode::Symbol(s) = &**lhs {
				names.push(s.clone());
			}
		}
		_ => {}
	}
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
