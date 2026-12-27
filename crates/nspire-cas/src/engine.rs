//! [`GiacCas`]: the problem context (symbol table, `Ans`, settings) around the Giac process.
//!
//! An entry goes through these steps:
//! 1. statements (`Define`, `:=`, `→`, `DelVar`, statistics commands …) are handled here, against our symbol
//!    table, which is the source of truth; the Giac session only mirrors it;
//! 2. `Ans` and `#` indirection are resolved, our own commands and `▶` conversions are evaluated bottom-up
//!    ([`crate::commands`]);
//! 3. the fast path ([`nspire_math::eval::evaluate`]) answers pure numeric work exactly as TI does;
//! 4. anything else is translated, evaluated by Giac, read back as a tree and converted to TI's forms.
//!
//! Break, timeouts and engine crashes kill the child; the next evaluation starts a new one and replays the
//! definitions.

use self::calculus::with_free_arguments;
pub(crate) use self::solve::fractions;
use self::solve::{high_polynomial, value_of};
use crate::commands::{self, Host};
use crate::error::CasError;
use crate::giac::back::{Back, common_root, factored, has_imaginary};
use crate::giac::conditions::{mirrored, negated, undecided, without_point};
use crate::giac::process::{BreakHandle, Failure, GiacProcess, Reply, locate_giac};
use crate::giac::radicals::{logarithms, signs_out, simplified, split_roots};
use crate::giac::translate::{Translator, as_list, is_oblong, mangle};
use crate::giac::tree::{Tree, parse_tree};
use crate::{Cas, Definition, Outcome};
use nspire_math::clock::Instant;
use nspire_math::eval::{Environment, EvalError, NoEnvironment, Num, UserFunction, Value, evaluate};
use nspire_math::format::{
	AngleMode, CalculationMode, CasMode, ComplexFormat, DisplaySettings, format_full, format_result,
};
use nspire_math::random::Random;
use nspire_math::{BinaryOp, Constant, MathNode, PRODUCT, PostfixOp, PrefixOp, SUM};
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::time::Duration;

mod calculus;
mod calls;
mod cases;
mod extrema;
mod factorials;
mod families;
mod inequalities;
mod integrals;
mod inverse;
mod leibniz;
mod letters;
mod limits;
mod lost;
mod ode;
mod periodic;
mod pieces;
mod places;
mod ranged;
mod relations;
mod roots;
mod search;
mod shapes;
mod solve;
mod sums;
mod systems;
mod units;
mod unresolved;
mod whole;
pub(crate) use factorials::holds_factorial;
pub(crate) use solve::plain_powers;
pub(crate) use sums::HELD;

/// Default time limit for one engine evaluation.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Definition code longer than this goes to the engine only when an evaluation needs it.
const LONG_VALUE: usize = 64 * 1024;

/// Stack that functions run here may take before TI's `Low Memory`: a test thread has 2 MiB in all. A debug build takes
/// 51 KiB for each call, seven times as much as a release build.
const INLINE_STACK: usize = if cfg!(debug_assertions) { 3 << 19 } else { 1 << 20 };

/// Stack that an entry may take for what it evaluates on its way before TI's `Low Memory`: an entry that comes back to
/// itself ends with an error, not with the process. The rest of [`STACK`](crate::STACK) is for the program that asks
/// and for a tall answer.
const ENTRY_STACK: usize = 8 << 20;

/// Address of a local: how far the stack reaches now.
fn stack_here() -> usize {
	let x = 0u8;
	std::hint::black_box(&x) as *const u8 as usize
}

/// TI-Nspire CAS semantics on top of a Giac child process. One instance per problem.
pub struct GiacCas {
	program: Option<PathBuf>,
	process: Option<GiacProcess>,
	/// The symbol table, in definition order, by lowercase name.
	vars: Vec<(String, Definition)>,
	/// Mode last sent to the current process: (angle_radian, complex_mode, approx_mode, points).
	sent_mode: Option<(u8, u8, u8, String)>,
	/// Set while an entry has a `when` or `piecewise`: the variables for which a point does not count.
	points: Option<String>,
	/// Set while an ∫ without an answer asks for its nInt, which must not ask for that ∫ again.
	summing: bool,
	/// What the engine does not know yet, in order: by lowercase name, the code that defines or purges it. Sent
	/// together before the next request, so a loop that stores does not ask the engine each time.
	unsent: Vec<(String, String)>,
	ans: Option<MathNode>,
	/// Locked variable names (`Lock`), lowercase.
	locked: Vec<String>,
	/// Arbitrary constants handed out in this problem: (𝑐, 𝑛). TI numbers them on: c1, c2, then c3.
	constants: (u32, u32),
	/// Each name as it was written when defined (getVarInfo shows `stat.MaxX`), by lowercase name.
	spelling: std::collections::HashMap<String, String>,
	/// `Define LibPub` / `Define LibPriv` access, by lowercase name; a new definition drops it.
	access: std::collections::HashMap<String, nspire_math::LibraryAccess>,
	brk: BreakHandle,
	/// The engine ended by itself during the work in progress.
	lost: bool,
	/// That work has defined or deleted a variable.
	stored: bool,
	/// A part of the entry ended without its answer, at a time limit or with the engine.
	cut: bool,
	/// A test lets this request from now on reach its time limit.
	#[cfg(test)]
	fails: u32,
	/// Definitions that ended an engine: a new one goes without them.
	refused: Vec<String>,
	timeout: Duration,
	/// When the entry that runs now came in.
	started: Instant,
	/// Nesting of user functions run here rather than in Giac (bounds a recursive one), and how many ran in this
	/// entry (bounds a doubly recursive one, which never reaches the engine's time limit).
	inlining: u32,
	inlined: u32,
	/// Where the stack was when the entry started.
	stack: usize,
	/// The same for the texts that `expr` evaluates (`s:="expr(s)"`). Apart, or a function that calls itself through
	/// `expr` would count twice.
	text_depth: u32,
	texts: u32,
	/// Engine names under an assumption from `|` (x>0) while that entry runs: not purged.
	assumed: Vec<String>,
	/// The bounds of the unknown while an equation with conditions runs.
	range: (f64, f64),
	/// All conditions of that entry.
	bounds: Vec<MathNode>,
	/// 1 while the engine works on a whole system, 2 while it works on the cases of one.
	splits: u8,
	random: Random,
	/// The warnings of the entry that runs, and whether the caller shows them.
	warnings: RefCell<Vec<u16>>,
	tells: bool,
	/// The variables and functions with a unit in their definition.
	with_units: Vec<String>,
	/// The values of `|x=3*_m` while units() puts in the variables and functions of the entry.
	given_units: Vec<(String, MathNode)>,
	/// Exact mode: the definitions as written, where `vars` has fractions for their decimals.
	decimals: Vec<(String, Definition)>,
	exact: bool,
}

impl Default for GiacCas {
	fn default() -> Self {
		Self::new()
	}
}

/// Nodes that [`GiacCas::opened`] puts into one entry at most.
const OPENED_NODES: usize = 100_000;

/// Tallest answer, about the terms of a sum. What walks an answer recurses: a debug build of the engine takes 32 MiB
/// of its thread's 64 for 4060 to 5456 terms, and the window's thread (8 MiB) shows 6000.
const MAX_ANSWER: usize = 4000;

impl GiacCas {
	/// A CAS using the `giac` found by [`locate_giac`]. The process starts on first use; if there is none,
	/// symbolic entries fail with [`CasError::Engine`] while the fast path and our own commands still work.
	pub fn new() -> Self {
		Self::with_program(locate_giac())
	}

	/// A CAS using a specific `giac` executable (`None`: numeric only).
	pub fn with_program(program: Option<PathBuf>) -> Self {
		GiacCas {
			program,
			process: None,
			vars: Vec::new(),
			sent_mode: None,
			points: None,
			summing: false,
			unsent: Vec::new(),
			ans: None,
			locked: Vec::new(),
			spelling: std::collections::HashMap::new(),
			access: std::collections::HashMap::new(),
			constants: (0, 0),
			brk: BreakHandle::default(),
			lost: false,
			stored: false,
			cut: false,
			#[cfg(test)]
			fails: 0,
			refused: Vec::new(),
			timeout: DEFAULT_TIMEOUT,
			started: Instant::now(),
			inlining: 0,
			stack: 0,
			inlined: 0,
			text_depth: 0,
			texts: 0,
			assumed: Vec::new(),
			range: search::EVERYWHERE,
			bounds: Vec::new(),
			splits: 0,
			random: Random::default(),
			warnings: RefCell::default(),
			tells: false,
			with_units: Vec::new(),
			given_units: Vec::new(),
			decimals: Vec::new(),
			exact: false,
		}
	}

	/// The symbol table and the random numbers as the fast path sees them.
	fn env(&self) -> Env<'_> {
		Env {
			vars: &self.vars,
			random: &self.random,
			warnings: self.tells.then_some(&self.warnings),
		}
	}

	/// Whether the caller shows [`Outcome::warnings`]. If not, an answer that needs one is `undef`.
	pub fn show_warnings(&mut self, on: bool) {
		self.tells = on;
	}

	/// Change the per-evaluation time limit (after it the engine is restarted and the entry fails with
	/// [`CasError::Timeout`]). Gives the limit it replaces.
	pub fn set_timeout(&mut self, timeout: Duration) -> Duration {
		std::mem::replace(&mut self.timeout, timeout)
	}

	/// [`Cas::definitions`] with the library access and the lock of each.
	pub fn variables(&self) -> Vec<crate::Variable> {
		let all = self.definitions().into_iter();
		all.map(|(k, d)| {
			let (access, locked) = (self.access.get(&k).copied(), self.locked.contains(&k));
			(k, d, access, locked)
		})
		.collect()
	}

	/// Define a variable as its document has it.
	pub fn restore(&mut self, variable: crate::Variable, settings: &DisplaySettings) -> Result<(), CasError> {
		let (name, definition, access, locked) = variable;
		self.define(&name, definition, settings)?;
		let key = name_key(&name);
		if let Some(a) = access {
			self.access.insert(key.clone(), a);
		}
		if locked {
			self.locked.push(key);
		}
		Ok(())
	}

	/// `DelVar` and `ClearAZ`: a locked name is an error and stays, all others are deleted (TI 6.3).
	fn delete_unlocked(&mut self, names: Vec<String>) -> Result<(), CasError> {
		let (locked, free): (Vec<_>, Vec<_>) = names.into_iter().partition(|n| self.locked.contains(&name_key(n)));
		for n in free {
			self.delete(&n)?;
		}
		if locked.is_empty() {
			Ok(())
		} else {
			Err(CasError::ti(980))
		}
	}

	/// Replace `Ans` before an evaluation: TI keeps one per Calculator, and several share a problem's engine.
	pub fn set_ans(&mut self, ans: Option<MathNode>) {
		self.ans = ans;
	}

	/// Whether an engine process is running now.
	pub fn engine_running(&self) -> bool {
		self.process.is_some()
	}

	/// A sum of an entry has its matrices written out where they are not square: the translator looks at their shape.
	fn with_rows(&self, n: &MathNode) -> MathNode {
		match n {
			MathNode::Binary {
				op: op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div),
				lhs,
				rhs,
			} => MathNode::binary(*op, self.with_rows(lhs), self.with_rows(rhs)),
			MathNode::Symbol(v) => match self.find(v) {
				Some(Definition::Value(m)) if is_oblong(m) => m.clone(),
				_ => n.clone(),
			},
			_ => n.clone(),
		}
	}

	fn find(&self, name: &str) -> Option<&Definition> {
		let key = name_key(name);
		self.vars.iter().find(|(k, _)| *k == key).map(|(_, d)| d)
	}

	// ---- engine process ----

	fn engine(&mut self) -> Result<&mut GiacProcess, CasError> {
		if self.process.is_none() {
			let program = self
				.program
				.clone()
				.ok_or_else(|| CasError::Engine("giac is not installed".into()))?;
			let brk = self.brk.clone();
			match GiacProcess::spawn(&program, self.timeout, brk.flag()) {
				Ok(process) => self.process = Some(process),
				Err(f) => return Err(self.lose(f)),
			}
			self.sent_mode = None;
			self.replay();
		}
		self.process
			.as_mut()
			.ok_or_else(|| CasError::Engine("no engine".into()))
	}

	/// Queue every variable for a fresh engine.
	fn replay(&mut self) {
		let settings = DisplaySettings::default();
		let known: std::collections::HashSet<&String> =
			self.unsent.iter().map(|(k, _)| k).chain(&self.refused).collect();
		let mut all: Vec<_> = self
			.vars
			.iter()
			.filter(|(name, _)| !known.contains(name))
			.filter_map(|(name, def)| Some((name.clone(), giac_definition(name, def, &settings)?)))
			.collect();
		all.append(&mut self.unsent);
		self.unsent = all;
	}

	/// Queue the code that defines or purges a name, in place of an earlier one.
	fn tell(&mut self, key: &str, code: String) {
		self.unsent.retain(|(k, _)| k != key);
		self.unsent.push((key.to_owned(), code));
	}

	/// In Exact mode the variables and functions have fractions for their decimals, as TI answers with; with the
	/// next mode their decimals are back.
	fn read_decimals(&mut self, s: &DisplaySettings) {
		let exact = s.calculation == CalculationMode::Exact;
		if exact == self.exact {
			return;
		}
		self.exact = exact;
		let mut written = std::mem::take(&mut self.decimals);
		let mut changed = Vec::new();
		for (key, def) in &mut self.vars {
			let other = if exact {
				exact_definition(def)
			} else {
				let at = written.iter().position(|(k, _)| k == key);
				at.map(|i| written.swap_remove(i).1)
			};
			let Some(other) = other else { continue };
			let before = std::mem::replace(def, other);
			if let Some(code) = giac_definition(key, def, s) {
				changed.push((key.clone(), code));
			}
			if exact {
				self.decimals.push((key.clone(), before));
			}
		}
		self.unsent.retain(|(k, _)| changed.iter().all(|(c, _)| c != k));
		self.unsent.extend(changed);
	}

	/// Drop an engine that failed.
	fn lose(&mut self, f: Failure) -> CasError {
		self.process = None;
		// On a web page the same work ends in the same way again.
		self.lost |= !cfg!(target_arch = "wasm32") && !matches!(f, Failure::Timeout | Failure::Break);
		self.cut = true;
		failure(f)
	}

	/// `work`, and once more when the engine ended under it. The new engine has the variables, but not what `work`
	/// had set up in the old one (an assumption, a variable taken free).
	fn with_engine<T>(&mut self, work: impl Fn(&mut Self) -> Result<T, CasError>) -> Result<T, CasError> {
		let (place, constants, cut) = (self.random.place(), self.constants, self.cut);
		let (lost, stored) = (std::mem::take(&mut self.lost), std::mem::take(&mut self.stored));
		let mut answer = work(self);
		// Not after a store: `expr("c:=c+1")` would count twice.
		if self.lost && !self.stored {
			self.random.back(place);
			self.constants = constants;
			self.cut = cut;
			answer = work(self);
		}
		self.lost = lost;
		self.stored |= stored;
		answer
	}

	/// Send what the engine does not know yet, in one request. When that fails, one by one: a definition that Giac
	/// rejects stays ours only (TI may accept forms Giac cannot represent), and one that ends the engine is left out
	/// of the next one.
	fn send_unsent(&mut self) -> Result<(), CasError> {
		let mut alone = false;
		while !self.unsent.is_empty() {
			let count = if alone { 1 } else { self.unsent.len() };
			// The reply is one number: the values themselves would come back coded (seconds for a long string). The
			// brackets, as a comma binds before `:=`.
			let codes: Vec<String> = self.unsent[..count].iter().map(|(_, c)| format!("({c})")).collect();
			// The entry's limit may be short, and is not for its variables.
			let limit = self.timeout.max(DEFAULT_TIMEOUT);
			match self.request(&format!("size([{}])", codes.join(",")), limit) {
				Err(e) if e.code() == 180 => return Err(e),
				Err(_) if !alone => alone = true,
				_ => {
					let sent = self.unsent.drain(..count).map(|(k, _)| k);
					if self.process.is_none() {
						self.refused.extend(sent);
					}
				}
			}
			self.engine()?;
		}
		Ok(())
	}

	/// One request on the running engine, without mode handling.
	fn raw(&mut self, code: &str) -> Result<Tree, CasError> {
		self.engine()?;
		self.send_unsent()?;
		self.request(code, self.timeout)
	}

	fn request(&mut self, code: &str, timeout: Duration) -> Result<Tree, CasError> {
		#[cfg(test)]
		if self.fails > 0 {
			self.fails -= 1;
			if self.fails == 0 {
				return Err(self.lose(Failure::Timeout));
			}
		}
		let brk = self.brk.clone();
		let process = self.engine()?;
		match process.request(code, timeout, brk.flag()) {
			Ok(Reply::Ok(text)) => match parse_tree(&text) {
				Some(tree) if tree.height() > MAX_ANSWER => Err(CasError::ti(673)),
				Some(tree) => Ok(tree),
				None => Err(CasError::Engine(format!("bad tree {text}"))),
			},
			Ok(Reply::Err(message)) => Err(giac_error(&message)),
			Err(f) => Err(self.lose(f)),
		}
	}

	fn giac(&mut self, code: &str, settings: &DisplaySettings) -> Result<Tree, CasError> {
		if settings.cas == CasMode::Off {
			return Err(CasError::ti(1040));
		}
		self.engine()?;
		// Before the mode: a new engine that this starts has none.
		self.send_unsent()?;
		let mode = (
			u8::from(settings.angle != AngleMode::Degree),
			u8::from(settings.complex != ComplexFormat::Real),
			u8::from(settings.calculation == CalculationMode::Approximate),
			self.points.clone().unwrap_or_default(),
		);
		if self.sent_mode.as_ref() != Some(&mode) {
			self.raw(&format!("md__({},{},{},quote([{}]))", mode.0, mode.1, mode.2, mode.3))?;
			self.sent_mode = Some(mode);
		}
		let reply = self.raw(code);
		// A request that failed half way may leave the mode switched (ag__ works in radians): send it again.
		if reply.is_err() {
			self.sent_mode = None;
		}
		reply
	}

	// ---- entries ----

	fn entry(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		// A function keeps the text of its body.
		let own_text = |t: &MathNode| matches!(t, MathNode::Call { .. });
		let text = match n {
			MathNode::Statements(_) => true,
			MathNode::Define { target, body, .. } => own_text(target) || matches!(**body, MathNode::Block { .. }),
			MathNode::Binary {
				op: BinaryOp::Store,
				rhs: target,
				..
			}
			| MathNode::Binary {
				op: BinaryOp::Assign,
				lhs: target,
				..
			} => own_text(target),
			_ => false,
		};
		let read = if text {
			None
		} else if s.calculation != CalculationMode::Exact {
			self.equal_decimals(n, s)
		} else if contains_float(n) {
			// Exact mode reads typed decimals as fractions.
			fractions(n)
		} else {
			None
		};
		let n = read.as_ref().unwrap_or(n);
		self.points = self.point_variables(n);
		match n {
			MathNode::Statements(list) => {
				let mut last = done();
				for st in list {
					last = self.entry(st, s)?;
				}
				Ok(last)
			}
			MathNode::Define { target, body, access } => {
				self.define_target(target, body, s)?;
				if let (Some(a), MathNode::Call { name, .. } | MathNode::Symbol(name)) = (access, target.as_ref()) {
					self.access.insert(name_key(name), *a);
				}
				Ok(done())
			}
			MathNode::Binary {
				op: BinaryOp::Store,
				lhs,
				rhs,
			} => self.assign(rhs, lhs, s),
			MathNode::Binary {
				op: BinaryOp::Assign,
				lhs,
				rhs,
			} => self.assign(lhs, rhs, s),
			MathNode::Command { name, args } => self.with_engine(|me| me.command(name, args, s)),
			MathNode::Call { name, args } if ["randseed", "sorta", "sortd"].contains(&name.to_lowercase().as_str()) => {
				self.with_engine(|me| me.command(name, args, s))
			}
			_ => self.with_engine(|me| me.current(n, s)),
		}
	}

	/// `n` with `true` or `false` for each relation whose sides are equal but for the last digits of their decimals:
	/// ln(8.)=3*ln(2.). `None`: there is no such relation.
	fn equal_decimals(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let mut found = false;
		visit(n, &mut |c| found |= compares_decimals(c, s));
		found
			.then(|| {
				let mut changed = false;
				let n = self.with_equal_decimals(n, s, &mut changed);
				changed.then_some(n)
			})
			.flatten()
	}

	fn with_equal_decimals(&mut self, n: &MathNode, s: &DisplaySettings, changed: &mut bool) -> MathNode {
		if compares_decimals(n, s)
			&& let MathNode::Binary { op, lhs, rhs } = n
		{
			if let (MathNode::List(a), MathNode::List(b)) = (lhs.as_ref(), rhs.as_ref())
				&& a.len() == b.len()
			{
				let pairs = a
					.iter()
					.zip(b)
					.map(|(a, b)| MathNode::binary(*op, a.clone(), b.clone()));
				let pairs: Vec<_> = pairs.map(|p| self.with_equal_decimals(&p, s, changed)).collect();
				return MathNode::List(pairs);
			}
			if self.same_number(lhs, rhs, s) {
				*changed = true;
				let holds = matches!(op, BinaryOp::Eq | BinaryOp::Le | BinaryOp::Ge);
				return MathNode::Constant(if holds { Constant::True } else { Constant::False });
			}
		}
		map_children(n, |c| Ok(self.with_equal_decimals(c, s, changed))).unwrap_or_else(|_| n.clone())
	}

	/// Whether two numbers are equal but for the last digits, and equal when typed decimals count as fractions.
	fn same_number(&mut self, a: &MathNode, b: &MathNode, s: &DisplaySettings) -> bool {
		let (Some(x), Some(y)) = (self.number(a, s), self.number(b, s)) else {
			return false;
		};
		if (x - y).abs() > 1e-12 * x.abs().max(y.abs()) {
			return false;
		}
		let auto = DisplaySettings {
			calculation: CalculationMode::Auto,
			..*s
		};
		fractions(&MathNode::binary(BinaryOp::Eq, a.clone(), b.clone()))
			.is_some_and(|same| matches!(self.expression(&same, &auto), Ok(MathNode::Constant(Constant::True))))
	}

	/// An expression with today's values: after a:=b+1 and b:=4, `a` is 5, where the engine shows the stored b+1.
	fn current(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		// With no name in it that has a value, it is still the answer it was: the engine would give another form.
		if let MathNode::Symbol(name) = n
			&& s.calculation == CalculationMode::Auto
			&& let Some(Definition::Value(value)) = self.find(name)
			&& !free_names(value).is_empty()
			&& !has_imaginary(value)
		{
			let mut same = true;
			visit(value, &mut |c| {
				if let MathNode::Symbol(v) | MathNode::Call { name: v, .. } = c {
					same &= self.find(v).is_none();
				}
			});
			if same {
				return Ok(value.clone());
			}
		}
		if self.goes_round(n) {
			return Err(CasError::ti(190));
		}
		let n = &self.opened(n, false)?;
		self.check_angle_unit(n, s)?;
		if let Some(v) = self.unsolved_integral(n, s) {
			return Ok(v);
		}
		let mut v = match self.refilled(n, false, s) {
			// Giac leaves a formula that a list or a function names as it was sent, with the helpers of the prelude in it.
			Err(CasError::Unsupported(what)) if what.ends_with("__") => {
				let every = self.opened(n, true)?;
				self.refilled(&every, true, s)?
			}
			v => v?,
		};
		// Its answer is a table of names.
		if mentions_call(n, "getVarInfo") {
			return Ok(v);
		}
		for _ in 0..32 {
			let mut old = free_names(&v);
			old.retain(|k| matches!(self.find(k), Some(Definition::Value(_))));
			// solve(x^2=4,x) answers in x, whatever x holds.
			if old.is_empty() || {
				let own = self.own_variables(n);
				old.iter().all(|k| own.contains(k))
			} {
				return Ok(v);
			}
			let next = self.expression(&v, s)?;
			if next == v {
				return Ok(v);
			}
			v = next;
		}
		Err(CasError::ti(190))
	}

	/// Whether `n` has a definite integral, a limit or a solution over a stored variable or one of `params`.
	fn runs_over_stored(&self, n: &MathNode, params: &[String]) -> bool {
		calculus::holds(n, &|c| over(c).iter().any(|v| self.is_taken(v, params)))
	}

	/// `n` with [`own_places`], in its stored values too: q|b=1 after ∫(sin(x)^x,x,0,b)→q.
	fn with_own_places(&self, n: &MathNode) -> Option<MathNode> {
		let runs = |c: &MathNode| match c {
			MathNode::Symbol(v) => {
				matches!(self.find(v), Some(Definition::Value(value)) if self.runs_over_stored(value, &[]))
			}
			_ => false,
		};
		let opened = if calculus::holds(n, &runs) {
			let own = self.own_variables(n);
			replaced_names(n, &mut |c, _| match c {
				MathNode::Symbol(v) if runs(c) && !own.contains(&v.to_lowercase()) => match self.find(v) {
					Some(Definition::Value(value)) => Some(value.clone()),
					_ => None,
				},
				_ => None,
			})
		} else {
			n.clone()
		};
		let given = given_names(&opened);
		if !self.runs_over_stored(&opened, &given) {
			return None;
		}
		let own = own_places(&opened, &|v| self.is_taken(v, &given));
		(own != *n).then_some(own)
	}

	/// `n` with the slopes of [`own_places`] worked out where the value must go in last: a list in x*x is one of
	/// products, and the engine has no dominantTerm at a place.
	pub(super) fn slopes_first(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let n = map_children(n, |c| self.slopes_first(c, s))?;
		if let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = &n
			&& let MathNode::Binary {
				op: BinaryOp::Eq,
				lhs: own,
				rhs: x,
			} = rhs.as_ref()
			&& let (MathNode::Symbol(own), MathNode::Symbol(stored)) = (own.as_ref(), x.as_ref())
			&& own.ends_with('\u{1}')
			&& let Some(Definition::Value(value)) = self.find(stored)
			&& (matches!(value, MathNode::List(_)) || top_call(lhs).as_deref() == Some("dominantterm"))
		{
			let slope = self.expression(lhs, s)?;
			let open = |c: &MathNode| matches!(c, MathNode::Call { name, .. } if slopes(name) || !over(c).is_empty());
			if !calculus::holds(&slope, &open) {
				return Ok(substitute(&slope, own, x));
			}
		}
		Ok(n)
	}

	fn is_taken(&self, v: &str, params: &[String]) -> bool {
		self.find(v).is_some() || params.iter().any(|p| nspire_math::same_name(p, v))
	}

	/// `n` with the numbers, lists and matrices in that its names hold: `log(u,2)` with 8 in u is 3, as `log(8,2)`,
	/// where the translation looks at how an argument is written.
	fn valued(&self, n: &MathNode) -> MathNode {
		let own = self.own_variables(n);
		replaced_names(n, &mut |c, _| {
			let MathNode::Symbol(name) = c else { return None };
			let Definition::Value(value) = self.find(name)? else {
				return None;
			};
			let (mut nodes, mut text) = (0, false);
			visit(value, &mut |c| {
				nodes += 1;
				text |= matches!(c, MathNode::Str(_));
			});
			(nodes <= 200 && !text && !own.contains(&name.to_lowercase()) && free_names(value).is_empty())
				.then(|| value.clone())
		})
	}

	/// The names that stand for a variable of their own in `n` (`solve(…,x)`, `…|x=5`) and in the functions it calls.
	fn own_variables(&self, n: &MathNode) -> Vec<String> {
		let (mut own, mut seen, mut pending) = (Vec::new(), Vec::new(), vec![n]);
		while let Some(n) = pending.pop() {
			visit(n, &mut |c| match c {
				MathNode::Call { name, args } => {
					let vars = args.iter().skip(1).take(variable_arguments(name));
					vars.for_each(|a| own.extend(free_names(a)));
					let key = name_key(name);
					if let Some(Definition::Function { body, .. }) = self.find(&key)
						&& !seen.contains(&key)
					{
						seen.push(key);
						pending.push(body);
					}
				}
				// Also in x=1 or x=2.
				MathNode::Binary {
					op: BinaryOp::With,
					rhs,
					..
				} => visit(rhs, &mut |c| own.extend(condition(c).map(|(v, _)| v.to_lowercase()))),
				_ => {}
			});
		}
		own
	}

	/// `n` with the stored values and functions in that the engine would change or leave out: it takes `x=−2 or x=2`
	/// for false, gives the variable of a stored integral or of `seq` its value, does not look at the value of the x
	/// in `x=y`, and runs the body of `g(x):=y=x^2` as an assignment. With `every`, all stored formulas go in.
	fn opened(&self, n: &MathNode, every: bool) -> Result<MathNode, CasError> {
		let mut n = n.clone();
		// A document can hold definitions that double each other's length.
		let mut room = Some(OPENED_NODES);
		for _ in 0..32 {
			let own = self.own_variables(&n);
			let mut counted = counted_variables(&n);
			// abs(f) with f:=2*x and 0 in x ends Giac up to 2.0, also the abs() of a matrix norm.
			counted.extend(self.vars.iter().filter_map(|(k, d)| match d {
				Definition::Value(v) if solve::value_of(v, &DisplaySettings::default())?.abs() < 1e-9 => {
					Some(k.clone())
				}
				_ => None,
			}));
			// A matrix as typed: the engine works out rref(m) before the k in it has its value, abs(m) as a norm, and
			// [[0]]^−1 as a list. One without names is in by now, or too long.
			let matrix = |n: &MathNode| matches!(n, MathNode::Matrix(_));
			let named = |value: &MathNode| matrix(value) && !free_names(value).is_empty();
			let formula = |value: &MathNode| self.opens(value, every) || named(value) || self.reaches(value, &counted);
			let mut opens = std::collections::HashMap::new();
			let mut found = false;
			let next = replaced_names(&n, &mut |c, left| {
				let (MathNode::Symbol(name) | MathNode::Call { name, .. }) = c else {
					return None;
				};
				if room.is_none() || own.contains(&name.to_lowercase()) {
					return None;
				}
				let put = match (c, self.find(name)?) {
					(MathNode::Symbol(_), Definition::Value(value)) => {
						let opens = opens.entry(name_key(name)).or_insert_with(|| formula(value));
						(left || *opens).then(|| value.clone())?
					}
					(MathNode::Call { args, .. }, Definition::Function { params, body })
						if params.len() == args.len() =>
					{
						// Giac works on a matrix element by element where TI's 2^m and sin(m) are matrix functions.
						let of_matrix = |a: &MathNode| match a {
							MathNode::Symbol(v) => matches!(self.find(v), Some(Definition::Value(m)) if matrix(m)),
							a => matrix(a),
						};
						if !matrix(body)
							&& !*opens
								.entry(name_key(name))
								.or_insert_with(|| self.states(params, body, &formula))
							&& (!args.iter().any(of_matrix) || calculus::holds(body, &solves_under_conditions))
							|| self.calls_itself(name)
						{
							return None;
						}
						with_free_arguments(&working_body(&self.filled(params, body, every)), params, args)?
					}
					_ => return None,
				};
				let mut nodes = 0;
				visit(&put, &mut |_| nodes += 1);
				room = room.and_then(|left| left.checked_sub(nodes));
				found = true;
				room.map(|_| put)
			});
			if room.is_none() || height(&next) > MAX_ANSWER {
				return Err(CasError::ti(673));
			}
			if !found {
				break;
			}
			n = next;
		}
		Ok(n)
	}

	/// Whether the engine changes the stored `value`, or, with `every`, whether it has names in it.
	fn opens(&self, value: &MathNode, every: bool) -> bool {
		every && !free_names(value).is_empty() || has_logic(value) || !integral_variables(value).is_empty()
	}

	fn calls_itself(&self, name: &str) -> bool {
		let (key, mut seen, mut pending) = (name_key(name), Vec::new(), vec![name_key(name)]);
		let mut found = false;
		while let Some(next) = pending.pop() {
			if let Some(Definition::Function { body, .. }) = self.find(&next) {
				visit(body, &mut |c| {
					if let MathNode::Call { name, .. } = c {
						let called = name_key(name);
						found |= called == key;
						if !seen.contains(&called) {
							seen.push(called.clone());
							pending.push(called);
						}
					}
				});
			}
		}
		found
	}

	/// The answer of `n`. A function that calls itself has no end to open: the engine gets it with the stored
	/// formulas in its body.
	fn refilled(&mut self, n: &MathNode, every: bool, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let (mut seen, mut pending, mut new) = (Vec::new(), vec![n], Vec::new());
		while let Some(n) = pending.pop() {
			visit(n, &mut |c| {
				if let MathNode::Call { name, .. } = c
					&& let Some(Definition::Function { params, body }) = self.find(name)
					&& !seen.contains(&name_key(name))
				{
					seen.push(name_key(name));
					pending.push(body);
					let filled = self.filled(params, body, every);
					if filled != *body && self.calls_itself(name) {
						let params = params.clone();
						new.push((name_key(name), Definition::Function { params, body: filled }));
					}
				}
			});
		}
		let old: Vec<_> = new.into_iter().map(|(k, d)| (self.swap(&k, Some(d), s), k)).collect();
		let answer = self.expression(n, s);
		for (d, k) in old {
			self.swap(&k, d, s);
		}
		answer
	}

	/// A function body with the stored formulas in that the engine changes or that have a variable of the body:
	/// `f(t):=c|x=t` with `c:=x^2`.
	fn filled(&self, params: &[String], body: &MathNode, every: bool) -> MathNode {
		let own = self.own_variables(body);
		let mut n = body.clone();
		loop {
			let mut found = false;
			n = replaced_names(&n, &mut |c, _| {
				let MathNode::Symbol(name) = c else { return None };
				let key = name_key(name);
				if own.contains(&key) || params.iter().any(|p| name_key(p) == key) {
					return None;
				}
				match self.find(name)? {
					Definition::Value(value) if self.opens(value, every) || self.reaches(value, &own) => {
						found = true;
						Some(value.clone())
					}
					_ => None,
				}
			});
			let mut nodes = 0;
			visit(&n, &mut |_| nodes += 1);
			if !found || nodes > OPENED_NODES {
				return n;
			}
		}
	}

	/// Whether a stored formula that `n` uses has itself in it. Only a document can hold one: a store refuses it.
	fn goes_round(&self, n: &MathNode) -> bool {
		fn round(cas: &GiacCas, name: String, open: &mut Vec<String>, done: &mut Vec<String>) -> bool {
			if open.contains(&name) {
				return true;
			}
			if done.contains(&name) {
				return false;
			}
			let Some(Definition::Value(value)) = cas.find(&name) else {
				return false;
			};
			open.push(name);
			let found = free_names(value).into_iter().any(|k| round(cas, k, open, done));
			done.extend(open.pop());
			found
		}
		let own = self.own_variables(n);
		let mut names = free_names(n);
		names.retain(|k| !own.contains(k));
		names
			.into_iter()
			.any(|k| round(self, k, &mut Vec::new(), &mut Vec::new()))
	}

	/// The answer in which an integral stays: TI shows ∫(sin(t^t),t)+t as ∫(sin(t^t),t)+5 when t is 5.
	fn unsolved_integral(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let held: Vec<(String, MathNode)> = integral_variables(n)
			.into_iter()
			.filter_map(|key| match self.find(&key) {
				Some(Definition::Value(value)) => Some((key, value.clone())),
				_ => None,
			})
			.collect();
		if held.is_empty() {
			return None;
		}
		let beside = |n: &MathNode| {
			replaced_names(n, &mut |c, _| match c {
				MathNode::Symbol(v) => held
					.iter()
					.find(|(k, _)| *k == name_key(v))
					.map(|(_, value)| value.clone()),
				c => indefinite(c).map(|_| c.clone()),
			})
		};
		let old: Vec<_> = held.iter().map(|(k, _)| (k, self.swap(k, None, s))).collect();
		let mut answer = self.expression(&beside(n), s).ok();
		// ∫(x^2,x) beside it has an answer in x.
		if let Some(put) = answer.as_ref().map(beside)
			&& Some(&put) != answer.as_ref()
		{
			answer = self.expression(&put, s).ok();
		}
		for (k, old) in old {
			self.swap(k, old, s);
		}
		answer.filter(|v| !integral_variables(v).is_empty())
	}

	/// Whether the stored formula `n` has one of `names`, also in the formulas of its names.
	fn reaches(&self, n: &MathNode, names: &[String]) -> bool {
		let mut pending = if names.is_empty() { Vec::new() } else { free_names(n) };
		let mut seen = Vec::new();
		while let Some(name) = pending.pop() {
			if names.contains(&name) {
				return true;
			}
			if !seen.contains(&name) {
				if let Some(Definition::Value(value)) = self.find(&name) {
					pending.extend(free_names(value));
				}
				seen.push(name);
			}
		}
		false
	}

	/// Whether a function has an equation as an answer or names a stored `formula` or one with a variable of its own
	/// (`f(t):=c|x=t` with `c:=x^2`), or calls a function that does.
	fn states(&self, params: &[String], body: &MathNode, formula: &dyn Fn(&MathNode) -> bool) -> bool {
		let (mut seen, mut pending) = (Vec::new(), vec![(params, body)]);
		while let Some((params, n)) = pending.pop() {
			if states_equation(n) {
				return true;
			}
			let mut names = free_names(n);
			names.retain(|k| !params.iter().any(|p| name_key(p) == *k));
			let own = self.own_variables(n);
			if names
				.iter()
				.any(|k| matches!(self.find(k), Some(Definition::Value(v)) if formula(v) || self.reaches(v, &own)))
			{
				return true;
			}
			visit(n, &mut |c| {
				if let MathNode::Call { name, .. } = c
					&& let Some(Definition::Function { params, body }) = self.find(name)
					&& !seen.contains(&name_key(name))
				{
					seen.push(name_key(name));
					pending.push((params, body));
				}
			});
		}
		false
	}

	/// Whether `n` has only numbers, names, arithmetic and elementary functions, also in the functions it calls.
	fn is_plain(&self, n: &MathNode) -> bool {
		const ELEMENTARY: [&str; 9] = ["√", "ln", "log", "exp", "sin", "cos", "tan", "abs", "root"];
		let (mut plain, mut seen, mut pending) = (true, Vec::new(), vec![n]);
		while let Some(n) = pending.pop() {
			visit(n, &mut |c| match c {
				MathNode::Call { name, .. } if !ELEMENTARY.contains(&name.to_lowercase().as_str()) => {
					let key = name_key(name);
					match self.find(&key) {
						_ if seen.contains(&key) => {}
						Some(Definition::Function { body, .. }) => {
							seen.push(key);
							pending.push(body);
						}
						_ => plain = false,
					}
				}
				MathNode::Binary { op, .. } => {
					use BinaryOp::*;
					plain &= matches!(op, Add | Sub | Mul | Div | Pow);
				}
				_ => {}
			});
		}
		plain
	}

	/// `target := value` / `value → target`.
	fn assign(&mut self, target: &MathNode, value: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		match target {
			MathNode::Call { .. } => {
				self.define_target(target, value, s)?;
				Ok(done())
			}
			MathNode::Symbol(name) => {
				self.check_store(name, 680)?;
				check_name(name)?;
				let v = self.with_engine(|me| me.current(value, s))?;
				if free_names(&v).contains(&name.to_lowercase()) {
					return Err(CasError::ti(190));
				}
				self.define(name, Definition::Value(v.clone()), s)?;
				Ok(v)
			}
			MathNode::Unit(name) => self.define_unit(name, value, s),
			MathNode::Index { base, indices } => {
				// l[i] := v, m[i,j] := v
				let MathNode::Symbol(name) = base.as_ref() else {
					return Err(CasError::ti(390));
				};
				if indices.iter().any(|i| matches!(i, MathNode::Matrix(_))) {
					return Err(CasError::ti(620));
				}
				self.check_store(name, 680)?;
				let v = self.with_engine(|me| me.expression(value, s))?;
				let current = match self.find(name) {
					Some(Definition::Value(c)) => c.clone(),
					// TI makes a list for nol[1]:=5.
					None if indices.len() == 1 => MathNode::List(Vec::new()),
					None => return Err(CasError::ti(680)),
					_ => return Err(CasError::ti(960)),
				};
				if !matches!(current, MathNode::List(_) | MathNode::Matrix(_)) {
					return Err(CasError::ti(230));
				}
				let idx: Vec<usize> = indices
					.iter()
					.map(|i| self.index_value(i, s))
					.collect::<Result<_, _>>()?;
				let updated = set_element(current, &idx, v.clone())?;
				self.define(name, Definition::Value(updated), s)?;
				Ok(v)
			}
			MathNode::Constant(_) => Err(CasError::ti(620)),
			MathNode::Prefix {
				op: PrefixOp::Indirection,
				..
			} => {
				let named = self.with_texts(target, s);
				let named = self.resolve(named.as_ref().unwrap_or(target))?;
				self.assign(&named, value, s)
			}
			_ => Err(CasError::ti(390)),
		}
	}

	fn index_value(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<usize, CasError> {
		let mut host = EngineHost { cas: self, settings: s };
		match commands::known(&mut host, n)? {
			Some(Value::Number(num)) if num.to_f64().fract() == 0.0 && num.to_f64() >= 1.0 => Ok(num.to_f64() as usize),
			_ => Err(CasError::ti(350)),
		}
	}

	/// `Define f(x)=…`, `Define a=…`, `f(x):=…`.
	fn define_target(&mut self, target: &MathNode, body: &MathNode, s: &DisplaySettings) -> Result<(), CasError> {
		match target {
			MathNode::Unit(name) => self.define_unit(name, body, s).map(|_| ()),
			MathNode::Symbol(name) => {
				self.check_store(name, 680)?;
				let def = match body {
					MathNode::Block { kind, lines } => Definition::Program {
						kind: *kind,
						params: Vec::new(),
						lines: lines.clone(),
					},
					_ => Definition::Value(self.expression(body, s)?),
				};
				self.define(name, def, s)
			}
			MathNode::Call { name, args } => {
				self.check_store(name, if args.is_empty() { 930 } else { 620 })?;
				let params: Vec<String> = args
					.iter()
					.map(|a| match a {
						MathNode::Symbol(p) => crate::refused_name(p, 680).map_or_else(|| Ok(p.clone()), Err),
						_ => Err(CasError::ti(140)),
					})
					.collect::<Result<_, _>>()?;
				let def = match body {
					MathNode::Block { kind, lines } => Definition::Program {
						kind: *kind,
						params,
						lines: lines.clone(),
					},
					_ => {
						let mut body = body.clone();
						nspire_math::eval::domains_to_pieces(&mut body);
						Definition::Function { params, body }
					}
				};
				self.define(name, def, s)
			}
			_ => Err(CasError::ti(390)),
		}
	}

	fn command(&mut self, name: &str, args: &[MathNode], s: &DisplaySettings) -> Result<MathNode, CasError> {
		// DelVar, Lock, … of an own unit (`_fur`).
		let args: Vec<MathNode> = args.iter().map(units::as_name).collect();
		let args = args.as_slice();
		match name.to_lowercase().as_str() {
			"randseed" => {
				let [seed] = args else {
					return Err(CasError::ti(if args.is_empty() { 930 } else { 940 }));
				};
				let mut host = EngineHost { cas: self, settings: s };
				let seed = match commands::known(&mut host, seed)? {
					Some(Value::Number(n)) => n.to_f64(),
					_ => return Err(CasError::ti(210)),
				};
				self.random.seed(seed as i64);
				Ok(done())
			}
			"delvar" => {
				let mut names = Vec::new();
				for a in args {
					match a {
						// DelVar g. deletes every variable of the group g.
						MathNode::Symbol(n) if n.ends_with('.') => {
							names.extend(EngineHost { cas: self, settings: s }.members(n));
						}
						MathNode::Symbol(n) => {
							self.check_store(n, 680)?;
							names.push(n.clone());
						}
						_ => return Err(CasError::ti(140)),
					}
				}
				self.delete_unlocked(names)?;
				Ok(done())
			}
			"clearaz" => {
				// a to z, functions and programs too, and no other letter (TI 6.3).
				let names = self.vars.iter().map(|(k, _)| k);
				let single = names
					.filter(|k| matches!(k.as_bytes(), [b'a'..=b'z']))
					.cloned()
					.collect();
				self.delete_unlocked(single)?;
				Ok(done())
			}
			_ => {
				let mut host = EngineHost { cas: self, settings: s };
				match commands::command(&mut host, name, args)? {
					Some(v) => Ok(v),
					None => Err(CasError::Unsupported(name.to_owned())),
				}
			}
		}
	}

	/// When a `when` or `piecewise` is in the entry, or in a function or value that it names: the variables of its
	/// limits, integrals and solve (Giac names with commas). Giac cannot work with an open condition `x=2` there, and
	/// one point does not count.
	fn point_variables(&self, n: &MathNode) -> Option<String> {
		const COMMANDS: [&str; 22] = [
			nspire_math::DERIVATIVE,
			"d",
			"derivative",
			nspire_math::INTEGRAL,
			"integral",
			"limit",
			"lim",
			"solve",
			"csolve",
			"zeros",
			"czeros",
			"nsolve",
			"nint",
			"nderivative",
			"fmin",
			"fmax",
			"nfmin",
			"nfmax",
			"taylor",
			"arclen",
			"tangentline",
			"normalline",
		];
		let (mut points, mut pieces, mut seen, mut pending) = (Vec::new(), false, Vec::new(), vec![n]);
		while let Some(n) = pending.pop() {
			visit(n, &mut |c| {
				let (name, args) = match c {
					MathNode::Call { name, args } => (name, args.as_slice()),
					MathNode::Symbol(name) => (name, [].as_slice()),
					_ => return,
				};
				let key = name_key(name);
				if COMMANDS.contains(&key.as_str()) || COMMANDS.contains(&name.as_str()) {
					args.iter()
						.skip(1)
						.take(1)
						.for_each(|v| points.extend(free_names(v).iter().map(|v| mangle(v))));
				} else if matches!(key.as_str(), "when" | "piecewise") {
					pieces = true;
				} else if let Some(Definition::Function { body, .. } | Definition::Value(body)) = self.find(&key)
					&& !seen.contains(&key)
				{
					seen.push(key);
					pending.push(body);
				}
			});
		}
		pieces.then(|| points.join(","))
	}

	/// Whether a product has √(x) and √(1/x) in it. It is −1 for x<0 where the engine says 1; TI leaves it.
	fn joins_opposite_roots(&self, n: &MathNode) -> bool {
		let (mut roots, mut factors) = (Vec::new(), vec![n]);
		while let Some(f) = factors.pop() {
			match f {
				MathNode::Binary {
					op: BinaryOp::Mul | BinaryOp::Div,
					lhs,
					rhs,
				} => factors.extend([lhs.as_ref(), rhs.as_ref()]),
				MathNode::Call { name, args } if matches!(name.as_str(), "√" | "sqrt") && args.len() == 1 => {
					roots.push(&args[0]);
				}
				_ => {}
			}
		}
		let open = |n: &MathNode| -> Vec<String> {
			let names = free_names(n).into_iter();
			names.filter(|v| self.find(v).is_none()).collect()
		};
		roots.iter().enumerate().any(|(i, r)| match r {
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} if free_names(lhs).is_empty() => {
				let below = open(rhs);
				let mut others = roots.iter().enumerate().filter(|(j, o)| *j != i && *o != r);
				others.any(|(_, o)| open(o).iter().any(|v| below.contains(v)))
			}
			_ => false,
		})
	}

	/// An expression: own commands first, then the fast path, then Giac.
	fn expression(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		if self.stack.abs_diff(stack_here()) > ENTRY_STACK {
			return Err(CasError::ti(670));
		}
		let texts = self.with_texts(n, s);
		let mut n = not_too_tall(rewrite_constraint(self.resolve(texts.as_ref().unwrap_or(n))?))?;
		if let Some(own) = self.with_own_places(&n) {
			let own = self.slopes_first(&own, s)?;
			return Ok(shared_names(self.expression(&own, s)?));
		}
		if self.has_steps(&n)
			&& !matches!(&n, MathNode::Call { args, .. } if matches!(args.get(1), Some(MathNode::Symbol(x)) if self.find(x).is_some()))
		{
			return Ok(n);
		}
		if self.at_an_open_place(&n) {
			return Ok(n);
		}
		if let Some(asked) = self.with_bounds_outside(&n) {
			let r = self.expression(&asked, s)?;
			return Ok(if r == asked { periodic::unsolved(&asked) } else { r });
		}
		if let Some(bound) = self.where_a_root_is_right(&n, s) {
			return self.expression(&bound, s);
		}
		let product = match &n {
			MathNode::Call { name, .. } => matches!(self.find(name), Some(Definition::Function { .. })),
			n => matches!(
				n,
				MathNode::Binary {
					op: BinaryOp::Mul | BinaryOp::Div,
					..
				}
			),
		};
		if product {
			let opened = self.with_definitions(&n, calculus::DEPTH);
			if self.joins_opposite_roots(&opened) {
				return Ok(opened);
			}
		}
		// units() takes the conditions of an entry with units itself.
		if has_conditions(&n) && !self.reaches_units(&n) {
			if let MathNode::Binary {
				op: BinaryOp::With,
				lhs,
				rhs,
			} = &n
				&& let Some(r) = self.given(lhs, rhs, s)?
			{
				return Ok(r);
			}
			n = own_names(&n, &|v| matches!(self.find(v), Some(Definition::Value(_))));
		}
		n = self.sized(&self.valued(&n))?;
		if string_for_variable(&n) {
			return Err(CasError::ti(140));
		}
		argument_count(&n)?;
		let n = match self.units(n, s)? {
			ControlFlow::Break(answer) => return Ok(answer),
			ControlFlow::Continue(n) => n,
		};
		// TI evaluates first, then substitutes; Giac's subst reads the equations under `and`/`or` as false
		// (x=a or x=b|a=1). Each relation of the evaluated left side gets the values.
		if let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = &n
			&& (matches!(
				lhs.as_ref(),
				MathNode::Binary {
					op: BinaryOp::And | BinaryOp::Or,
					..
				}
			) && logic_equation(lhs)
				|| matches!(top_call(lhs).as_deref(), Some("solve" | "csolve"))
				|| self.points.is_some()
					&& matches!(lhs.as_ref(), MathNode::Call { name, .. } if name == nspire_math::DERIVATIVE))
		{
			let mut conds = Vec::new();
			split_and(rhs, &mut conds);
			if conds.iter().all(|c| is_equation(c)) {
				let value = self.expression(lhs, s)?;
				if value != **lhs {
					return self.substitute_relations(&value, rhs, s);
				}
			}
		}
		// Giac reads an equation under `and`/`or` as false and x≠−3 as true; TI keeps x=2 and y=2, x≠−3 and x≠3.
		// Each condition is evaluated alone. With solve() among `and`ed conditions, the others are solved for its
		// variable too (guide: 2*x-1≤1 and solve(x^2≠9,x) is x≠−3 and x≤1).
		if let MathNode::Binary {
			op: op @ (BinaryOp::And | BinaryOp::Or),
			..
		} = &n
			&& (logic_equation(&n) || mentions_unequal(&n) || *op == BinaryOp::Or && bounds_alone(&n))
		{
			let and = *op == BinaryOp::And;
			let mut parts = Vec::new();
			flatten_op(&n, *op, &mut parts);
			let solved = |p: &MathNode| match p {
				MathNode::Call { name, args } if name.eq_ignore_ascii_case("solve") => match args.as_slice() {
					[_, x @ MathNode::Symbol(_)] => Some(x.clone()),
					_ => None,
				},
				_ => None,
			};
			let var = parts.iter().find_map(solved).filter(|_| and);
			let mut kept = Vec::new();
			for p in parts {
				let p = match &var {
					Some(x @ MathNode::Symbol(v))
						if matches!(&p, MathNode::Binary { op, .. } if is_relation(*op))
							&& free_names(&p) == [name_key(v)] =>
					{
						MathNode::call("solve", vec![p, x.clone()])
					}
					_ => p,
				};
				match self.expression(&p, s)? {
					MathNode::Constant(Constant::True) if and => {}
					MathNode::Constant(Constant::False) if !and => {}
					MathNode::Constant(c @ (Constant::True | Constant::False)) => return Ok(MathNode::Constant(c)),
					v => kept.push(v),
				}
			}
			let joined = kept
				.into_iter()
				.reduce(|a, b| MathNode::binary(*op, a, b))
				.unwrap_or(MathNode::Constant(if and { Constant::True } else { Constant::False }));
			return Ok(ascending_relations(ascending_conditions(merge_bounds(joined))));
		}
		// TI shows a system as the list of its equations.
		if let MathNode::Call { name, args } = &n
			&& name.eq_ignore_ascii_case("system")
		{
			return Ok(MathNode::List(
				args.iter().map(|a| self.expression(a, s)).collect::<Result<_, _>>()?,
			));
		}
		if let Some(holds) = self.always(&n, s)? {
			return Ok(relations::truth_node(holds));
		}
		// TI keeps a relation when its sides differ by something that is not a number (`x≠2`, `a≤b`); Giac would say
		// true, or turn it round.
		if let MathNode::Binary { op, lhs, rhs } = &n
			&& (*op == BinaryOp::Ne || is_relation(*op) && self.assumed.is_empty())
			&& ![lhs, rhs]
				.iter()
				.any(|n| matches!(n.as_ref(), MathNode::Binary { op, .. } if is_relation(*op)))
			&& let Ok(diff) = self.expression(&MathNode::binary(BinaryOp::Sub, (**lhs).clone(), (**rhs).clone()), s)
			&& !matches!(diff, MathNode::List(_) | MathNode::Matrix(_))
			&& !free_names(&diff).is_empty()
		{
			return Ok(MathNode::binary(
				*op,
				self.expression(lhs, s)?,
				self.expression(rhs, s)?,
			));
		}
		if let Some(body) = self.own_body(&n, s)? {
			return self.inlined(|me| me.expression(&body, s));
		}
		if let Some(branch) = self.picked(&n, s)? {
			return self.expression(&branch, s);
		}
		if let Some(v) = self.integral(&n, s)? {
			return Ok(v);
		}
		if let Some(v) = self.counted(&n, s)? {
			return Ok(v);
		}
		// An own command at the root is the whole answer; below the root its value feeds the rest.
		let n = match &n {
			MathNode::Call { .. } | MathNode::Binary { .. } | MathNode::Prefix { .. } | MathNode::Matrix(_) => {
				let inner = not_too_tall(self.with_parts(&n, s)?)?;
				let mut host = EngineHost { cas: self, settings: s };
				if let Some(v) = commands::call(&mut host, &inner)? {
					return Ok(v);
				}
				inner
			}
			_ => self.pre_evaluate(&n, s)?,
		};
		if s.calculation == CalculationMode::Auto && mixed_literal(&n) {
			return map_children(&n, |c| self.expression(c, s));
		}
		// The fast path approximates a whole entry with a decimal in it; TI's functions keep each list element's own
		// exactness (ln({1.,3}) is {0.,ln(3)}), which the translation does element by element.
		let per_element = s.calculation == CalculationMode::Auto
			&& (mixed_list_argument(&n) || matrix_per_element(&n) && contains_float(&n));
		if !needs_engine(&n) && !per_element {
			let place = self.random.place();
			let env = self.env();
			match evaluate(&n, &env, s) {
				Ok(v) => return Ok(v.to_node()),
				// TI leaves "a">0 as it is.
				Err(EvalError::Ti { code, .. }) => {
					let value = |n: &MathNode| match n {
						MathNode::Symbol(name) => match self.find(name) {
							Some(Definition::Value(v)) => v.clone(),
							_ => n.clone(),
						},
						n => n.clone(),
					};
					let answer = if code == 210 { string_answer(&n, value) } else { None };
					return answer.ok_or_else(|| CasError::ti(code));
				}
				Err(EvalError::NeedsCas) => self.random.back(place),
			}
		}
		let n = self.drawn(n, s)?;
		if let MathNode::Call { name, args } = &n
			&& name.eq_ignore_ascii_case("nInt")
			&& args.len() == 4
			&& !open_names(&n).is_empty()
		{
			return Ok(n);
		}
		if let Some(r) = self.list_relation(&n, s)? {
			return Ok(r);
		}
		if let MathNode::Index { base, indices } = &n
			&& let Some(r) = self.open_element(base, indices, s)?
		{
			return Ok(r);
		}
		let answer = match self.approximate(&n, s) {
			Err(e) => self.solved_by_numbers(&n, e, s)?,
			r => r?,
		};
		let answer = self.unless_solutions_lost(&n, answer, s);
		let answer = self.with_pieces_joined(&n, &answer, s).unwrap_or(answer);
		if commands::has_waited(&answer) {
			return self.expression(&answer, s);
		}
		if matches!(
			&n,
			MathNode::Binary {
				op: BinaryOp::Add | BinaryOp::Sub,
				..
			}
		) && let Some(shorter) = self.cancelled(&answer, s)?
		{
			return Ok(shorter);
		}
		Ok(answer)
	}

	/// `(x+1)^2-x^2` as `2*x+1`: a sum with a power of a sum in it, written out where terms cancel. `None` where none
	/// do: `(x+1)^2-y` stays.
	#[inline(never)]
	fn cancelled(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let mut nodes = 0;
		visit(n, &mut |_| nodes += 1);
		if nodes > 500 {
			return Ok(None);
		}
		let mut terms = Vec::new();
		signed_terms(n, false, &mut terms);
		let mut factors = Vec::new();
		let mut opens = false;
		let mut count = 0;
		for (_, t) in &terms {
			factors.clear();
			quotient_factors(t, false, &mut factors);
			let (mut own, mut sums) = (1, 0);
			for (below, f) in &factors {
				let (base, k) = match f {
					MathNode::Binary {
						op: BinaryOp::Pow,
						lhs,
						rhs,
					} => match rhs.as_ref() {
						MathNode::Number(nspire_math::Number::Integer(k)) => {
							(lhs.as_ref(), usize::try_from(k).unwrap_or(usize::MAX))
						}
						_ => (f, 1),
					},
					f => (f, 1),
				};
				let mut parts = Vec::new();
				signed_terms(base, false, &mut parts);
				if parts.len() < 2 {
					continue;
				}
				// A quotient, a long power, or a sum inside the sum.
				let sum = |c: &MathNode| {
					matches!(
						c,
						MathNode::Binary {
							op: BinaryOp::Add | BinaryOp::Sub,
							..
						}
					)
				};
				if *below || k > 6 || parts.len() > 4 || parts.iter().any(|(_, p)| calculus::holds(p, &sum)) {
					return Ok(None);
				}
				sums += k;
				own *= (1..=k).fold(1, |c, i| c * (parts.len() - 1 + i) / i);
			}
			opens |= sums > 1;
			count += own;
		}
		if terms.len() < 2 || !opens || count > 200 {
			return Ok(None);
		}
		let open = match self.symbolic(&MathNode::call("expand", vec![n.clone()]), s) {
			Err(e) if e.code() == 180 => return Err(e),
			r => r.ok(),
		};
		Ok(open.filter(|open| {
			let mut left = Vec::new();
			signed_terms(open, false, &mut left);
			left.len() < count && !mentions_call(open, "expand")
		}))
	}

	/// The number of an `nInt`, before anything else works on its function: `normPdf(x)` alone is an error, and Giac
	/// gives a number for an integral over a pole. `None` for another entry, and with a name left.
	fn integral(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		if let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = n
			&& let Some(v) = given(lhs, rhs)
		{
			return self.integral(&v, s);
		}
		let MathNode::Call { name, args } = n else {
			return Ok(None);
		};
		if !name.eq_ignore_ascii_case("nInt") {
			return Ok(None);
		}
		if args.len() != 4 {
			return Err(CasError::ti(if args.len() < 4 { 930 } else { 940 }));
		}
		if !matches!(args[1], MathNode::Symbol(_)) {
			return Err(CasError::ti(140));
		}
		match evaluate(n, &self.env(), s) {
			// The samples meet the pole of 1/x^(2/3), whose integral has a value.
			Ok(Value::Undef) => {
				let exact = self.engine_answer(&MathNode::call(nspire_math::INTEGRAL, args.clone()), s);
				Ok(Some(match exact.ok().and_then(|r| self.number(&r, s)) {
					Some(v) if v.is_finite() => commands::float(v),
					_ => MathNode::Constant(Constant::Undef),
				}))
			}
			Ok(v) => Ok(Some(v.to_node())),
			Err(EvalError::Ti { code, .. }) => Err(CasError::ti(code)),
			Err(EvalError::NeedsCas) => Ok(None),
		}
	}

	/// `n` with the numbers of its `rand()`, `randInt(1,6)`, …: Giac knows no TI sequence.
	fn drawn(&self, n: MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let mut random = false;
		visit(&n, &mut |c| {
			random |= matches!(c, MathNode::Call { name, .. } if is_random(name))
		});
		if !random {
			return Ok(n);
		}
		let n = match n {
			// Each term draws its own number.
			MathNode::Call { name, args } if args.len() == 4 && (name == SUM || name == PRODUCT) => {
				let list = MathNode::call("seq", args);
				MathNode::call(if name == SUM { "sum" } else { "product" }, vec![list])
			}
			MathNode::Call { name, args } if name.eq_ignore_ascii_case("randPoly") => {
				return self.random_poly(&args, s);
			}
			// A sample of things that are no numbers is one of their places.
			MathNode::Call { name, mut args }
				if name.eq_ignore_ascii_case("randSamp") && matches!(args.first(), Some(MathNode::List(_))) =>
			{
				let MathNode::List(items) = args.remove(0) else {
					unreachable!("guarded")
				};
				let places = (1..=items.len() as u64).map(MathNode::int).collect();
				args.insert(0, MathNode::List(places));
				let picked = match evaluate(&MathNode::Call { name, args }, &self.env(), s) {
					Ok(Value::List(v)) => v,
					Err(EvalError::Ti { code, .. }) => return Err(CasError::ti(code)),
					_ => return Err(CasError::ti(210)),
				};
				let item = |v: &Value| match v {
					Value::Number(n) => items.get(n.to_f64() as usize - 1).cloned(),
					_ => None,
				};
				return Ok(MathNode::List(picked.iter().filter_map(item).collect()));
			}
			n => n,
		};
		// The largest part that is a number goes at once: that keeps the order of the draws.
		let own = matches!(&n, MathNode::Call { name, .. } if is_random(name));
		if own || !needs_engine(&n) {
			let place = self.random.place();
			match evaluate(&n, &self.env(), s) {
				Ok(v) => return Ok(v.to_node()),
				Err(EvalError::Ti { code, .. }) => return Err(CasError::ti(code)),
				// rand(x): a name is no number.
				Err(EvalError::NeedsCas) if own => {
					let matrix = matches!(&n, MathNode::Call { name, .. } if name.eq_ignore_ascii_case("randMat"));
					return Err(CasError::ti(if matrix { 210 } else { 260 }));
				}
				// rand()*z takes the first number, not one more.
				Err(EvalError::NeedsCas) => self.random.back(place),
			}
		}
		map_children(&n, |c| self.drawn(c.clone(), s))
	}

	/// `randPoly(x,n)`: coefficients from −9 to 9, drawn from the constant up. The first one is not 0.
	fn random_poly(&self, args: &[MathNode], s: &DisplaySettings) -> Result<MathNode, CasError> {
		let [x @ MathNode::Symbol(_), order] = args else {
			return Err(CasError::ti(if args.len() == 2 { 140 } else { 930 }));
		};
		let order = match evaluate(order, &self.env(), s) {
			Ok(Value::Number(n)) if n.to_f64().fract() == 0.0 && (0.0..=99.0).contains(&n.to_f64()) => {
				n.to_f64() as i64
			}
			_ => return Err(CasError::ti(260)),
		};
		let coefficient = || Value::int(self.random.whole(-9.0, 9.0) as i64).to_node();
		let mut terms: Vec<MathNode> = (0..order).map(|_| coefficient()).collect();
		terms.push(
			std::iter::repeat_with(coefficient)
				.find(|c| *c != MathNode::int(0))
				.unwrap_or(MathNode::int(1)),
		);
		let term = |(k, c): (usize, MathNode)| {
			let power = MathNode::binary(BinaryOp::Pow, x.clone(), MathNode::int(k as u64));
			MathNode::binary(BinaryOp::Mul, c, power)
		};
		Ok(terms
			.into_iter()
			.enumerate()
			.map(term)
			.reduce(|a, b| MathNode::binary(BinaryOp::Add, a, b))
			.unwrap_or(MathNode::int(0)))
	}

	/// `n` with the decimal value of each fraction of numbers with over 300 digits, also of one in a variable: the
	/// engine would make ∞/∞ of it.
	fn short_fractions(&self, n: &MathNode, bound: &[String]) -> MathNode {
		use num_traits::ToPrimitive;
		match n {
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} => {
				if let (
					MathNode::Number(nspire_math::Number::Integer(a)),
					MathNode::Number(nspire_math::Number::Integer(b)),
				) = (lhs.as_ref(), rhs.as_ref())
				{
					let big = |v: &num_bigint::BigUint| num_bigint::BigInt::from(v.clone());
					let value = num_rational::Ratio::new_raw(big(a), big(b)).to_f64();
					return match value.filter(|v| v.is_normal() && a.bits().max(b.bits()) > 1000) {
						Some(v) => commands::float(v),
						None => n.clone(),
					};
				}
				MathNode::binary(
					BinaryOp::Div,
					self.short_fractions(lhs, bound),
					self.short_fractions(rhs, bound),
				)
			}
			MathNode::Symbol(name) if !bound.contains(&name_key(name)) => match self.find(name) {
				Some(Definition::Value(v @ MathNode::Binary { op: BinaryOp::Div, .. })) => {
					let short = self.short_fractions(v, bound);
					if short == *v { n.clone() } else { short }
				}
				_ => n.clone(),
			},
			other => map_children(other, |c| Ok(self.short_fractions(c, bound))).unwrap_or_else(|_| other.clone()),
		}
	}

	/// Approximate mode calculates with decimals. Where that gives no answer (∑(1/k^2,k,1,∞), propFrac(7/3)), the
	/// exact answer becomes a decimal. In Auto mode it does so where a decimal made the answer undef.
	fn approximate(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let decimal = contains_float(n);
		let numeric = matches!(
			top_call(n).as_deref(),
			Some("nsolve" | "nint" | "nderivative" | "nderiv" | "centraldiff")
		);
		let n = &if decimal || numeric || s.calculation == CalculationMode::Approximate {
			// The variable of a sum or an equation, or of a condition, keeps its name.
			let mut bound = Vec::new();
			visit(n, &mut |c| match c {
				MathNode::Call { args, .. } => bound.extend(args.iter().skip(1).flat_map(free_names)),
				MathNode::Binary {
					op: BinaryOp::With,
					rhs,
					..
				} => bound.extend(free_names(rhs)),
				_ => {}
			});
			self.short_fractions(n, &bound)
		} else {
			n.clone()
		};
		// ∫(∫(abs(x-y),x,0,1),y,0,1) takes the engine minutes with decimals, and no time as 1/3.
		let double = |c: &MathNode| matches!(c, MathNode::Call { name, args } if calculus::is_integral(name) && args.len() == 4 && mentions_call(&args[0], nspire_math::INTEGRAL));
		let short = s.calculation == CalculationMode::Approximate && calculus::holds(n, &double);
		let limit = self.timeout;
		if short {
			self.timeout = limit.min(Duration::from_secs(3));
		}
		let direct = self.symbolic(n, s);
		self.timeout = limit;
		let late = short && matches!(direct, Err(CasError::Timeout));
		// limit(x*sin(π/x),x,∞) is π also with decimals, and ∏(1+1/k^2,k,1,300) a fraction with 1200 digits.
		if let (CalculationMode::Approximate, Ok(r)) = (s.calculation, &direct) {
			let mut exact = false;
			visit(r, &mut |c| {
				exact |= match c {
					MathNode::Constant(c) => *c == Constant::Pi,
					MathNode::Number(nspire_math::Number::Integer(v)) => v.bits() > 50,
					_ => false,
				}
			});
			if exact {
				return self.decimals(r, s).or(direct);
			}
		}
		let open = |r: &MathNode| {
			[nspire_math::INTEGRAL, nspire_math::SUM, nspire_math::PRODUCT]
				.iter()
				.any(|c| mentions_call(r, c))
		};
		// The engine makes ∞/∞ of a fraction with more digits than a decimal can hold: Σ(1/k,k,1,1000)*1.
		let lost = matches!(&direct, Ok(MathNode::Constant(Constant::Undef)));
		let missing = s.calculation == CalculationMode::Approximate
			&& (late || matches!(&direct, Err(e) if e.code() != 180) || matches!(&direct, Ok(r) if open(r)));
		if !(missing || lost && (decimal || s.calculation == CalculationMode::Approximate)) {
			return direct;
		}
		let mut auto = *s;
		auto.calculation = CalculationMode::Auto;
		let exact = fractions(n);
		match self.symbolic(exact.as_ref().unwrap_or(n), &auto) {
			Ok(r) if !open(&r) => self.decimals(&r, &auto).or(direct),
			_ if late => self.symbolic(n, s),
			_ => direct,
		}
	}

	/// A relation with a list or matrix that holds a name: element by element for two of one size, false (`≠`: true)
	/// for another size or a value, as it is beside a name.
	fn list_relation(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let MathNode::Binary { op, lhs, rhs } = n else {
			return Ok(None);
		};
		if !is_relation(*op) && !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
			return Ok(None);
		}
		let holds = |n: &MathNode| match n {
			MathNode::Symbol(v) => {
				matches!(
					self.find(v),
					Some(Definition::Value(MathNode::List(_) | MathNode::Matrix(_)))
				)
			}
			n => matches!(n, MathNode::List(_) | MathNode::Matrix(_)),
		};
		if !holds(lhs) && !holds(rhs) {
			return Ok(None);
		}
		let (l, r) = (self.expression(lhs, s)?, self.expression(rhs, s)?);
		let pairs = |a: Vec<MathNode>, b: Vec<MathNode>| -> Vec<MathNode> {
			a.into_iter().zip(b).map(|(a, b)| MathNode::binary(*op, a, b)).collect()
		};
		let sizes = |m: &[Vec<MathNode>]| m.iter().map(Vec::len).collect::<Vec<_>>();
		Ok(Some(match (l, r) {
			(MathNode::List(a), MathNode::List(b)) if a.len() == b.len() => MathNode::List(
				pairs(a, b)
					.iter()
					.map(|p| self.expression(p, s))
					.collect::<Result<_, _>>()?,
			),
			(MathNode::Matrix(a), MathNode::Matrix(b)) if sizes(&a) == sizes(&b) => MathNode::Matrix(
				a.into_iter()
					.zip(b)
					.map(|(a, b)| pairs(a, b).iter().map(|p| self.expression(p, s)).collect())
					.collect::<Result<_, _>>()?,
			),
			(l, r) => {
				let open =
					|n: &MathNode| !matches!(n, MathNode::List(_) | MathNode::Matrix(_)) && !free_names(n).is_empty();
				if open(&l) || open(&r) {
					MathNode::binary(*op, l, r)
				} else {
					MathNode::Constant(if *op == BinaryOp::Ne {
						Constant::True
					} else {
						Constant::False
					})
				}
			}
		}))
	}

	/// `l[x]` with a name in the index, and an element of a number or a text, stay as they are. A matrix of one row is
	/// a vector to the engine, and its first row would be its first element.
	fn open_element(
		&mut self,
		base: &MathNode,
		indices: &[MathNode],
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		let base = self.expression(base, s)?;
		let indices = indices
			.iter()
			.map(|i| self.expression(i, s))
			.collect::<Result<Vec<_>, _>>()?;
		if let MathNode::Matrix(rows) = &base
			&& let [row] = rows.as_slice()
		{
			let at: Option<Vec<_>> = indices.iter().map(|i| self.number(i, s)).collect();
			match at.as_deref() {
				Some([1.0]) => return Ok(Some(base)),
				Some([1.0, k]) => {
					let element = (1..).map(f64::from).zip(row).find(|(j, _)| j == k);
					return element.map(|(_, e)| Some(e.clone())).ok_or(CasError::ti(230));
				}
				Some([_] | [_, _]) => return Err(CasError::ti(230)),
				_ => {}
			}
		}
		let open = match &base {
			MathNode::Number(_) | MathNode::Str(_) => true,
			MathNode::List(_) | MathNode::Matrix(_) => indices.iter().any(|i| !free_names(i).is_empty()),
			_ => false,
		};
		Ok(open.then(|| MathNode::Index {
			base: Box::new(base),
			indices,
		}))
	}

	/// Giac evaluation of a resolved expression.
	fn symbolic(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		if let Some(r) = self.with_cases(n, s) {
			return r;
		}
		if let Some(r) = self.solved_in_auto_and_real(n, s)? {
			return Ok(r);
		}
		if let MathNode::Call { name, args } = n {
			let lower = name.to_lowercase();
			// solve({x^3-x-3=0},x): one equation in a list is the equation itself.
			if let ("solve" | "zeros" | "csolve" | "czeros", [what, x @ MathNode::Symbol(_)]) =
				(lower.as_str(), args.as_slice())
				&& let MathNode::List(one) = self.recall(what)
				&& let [one] = one.as_slice()
			{
				return self.symbolic(&MathNode::call(name, vec![one.clone(), x.clone()]), s);
			}
			// 2^(2*x)=4^x holds for each x.
			if let ("solve" | "csolve", [eq @ MathNode::Binary { op: BinaryOp::Eq, .. }, MathNode::Symbol(v)]) =
				(lower.as_str(), args.as_slice())
				&& solve::powers_with(eq, &name_key(v)) > 1
				&& let Some(holds) = self.always(eq, s)?
			{
				return Ok(relations::truth_node(holds));
			}
			// solve({x+y=3 and x*y=2},{x,y}) has two equations in one place of the list.
			let joined = |e: &MathNode| {
				matches!(
					e,
					MathNode::Binary {
						op: BinaryOp::And | BinaryOp::Or,
						..
					}
				)
			};
			if let ("solve" | "csolve", [what, x @ MathNode::List(_)]) = (lower.as_str(), args.as_slice())
				&& let MathNode::List(all) = self.recall(what)
				&& all.iter().any(joined)
				&& let Some(all) = (all.into_iter()).reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
			{
				return self.symbolic(&MathNode::call(name, vec![all, x.clone()]), s);
			}
			// (x+y=3 or x-y=1) and x*y=2 is two systems.
			if let ("solve" | "csolve", [all @ MathNode::Binary { op: BinaryOp::And, .. }, x @ MathNode::List(_)]) =
				(lower.as_str(), args.as_slice())
			{
				let mut parts = Vec::new();
				flatten_op(all, BinaryOp::And, &mut parts);
				let either = |p: &MathNode| matches!(p, MathNode::Binary { op: BinaryOp::Or, .. });
				if let Some(k) = parts.iter().position(either)
					&& let MathNode::Binary { lhs, rhs, .. } = parts.remove(k)
				{
					let with = |one: MathNode| {
						let mut all = parts.clone();
						all.insert(k, one);
						all.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
					};
					if let (Some(a), Some(b)) = (with(*lhs), with(*rhs)) {
						let either = MathNode::binary(BinaryOp::Or, a, b);
						return self.symbolic(&MathNode::call(name, vec![either, x.clone()]), s);
					}
				}
			}
			// ∫(x=2,x,0,1) is 1/2=2: the integral of each side. The engine takes x<2 for a number.
			if calculus::is_integral(name)
				&& let [MathNode::Binary { op, lhs, rhs }, x @ MathNode::Symbol(_), a, b] = args.as_slice()
				&& (is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne))
			{
				if *op != BinaryOp::Eq {
					return Ok(n.clone());
				}
				let mut side = |f: &MathNode| {
					self.expression(
						&MathNode::call(name, vec![f.clone(), x.clone(), a.clone(), b.clone()]),
						s,
					)
				};
				return Ok(MathNode::binary(BinaryOp::Eq, side(lhs)?, side(rhs)?));
			}
			// exact(solve(…)) solves in Exact mode: TI keeps the equation that has no exact solution.
			if lower == "exact"
				&& let [inner @ MathNode::Call { .. }] = args.as_slice()
				&& matches!(top_call(inner).as_deref(), Some("solve" | "zeros"))
				&& s.calculation == CalculationMode::Auto
			{
				let mut exact = *s;
				exact.calculation = CalculationMode::Exact;
				return self.symbolic(&fractions(inner).unwrap_or_else(|| inner.clone()), &exact);
			}
			// zeros finds its x whatever x holds.
			if let ("zeros" | "czeros", [_, MathNode::Symbol(v)]) = (lower.as_str(), args.as_slice())
				&& matches!(self.find(v), Some(Definition::Value(_)))
			{
				return self.set_aside(&name_key(v), s, |me| me.symbolic(n, s));
			}
			if let Some(r) = self.without_identities(&lower, args, s)? {
				return Ok(r);
			}
			if let Some(r) = self.zeros_beside_poles(&lower, args, s)? {
				return Ok(r);
			}
			if let Some(r) = self.solve_in_decimals(&lower, n, s)? {
				return Ok(r);
			}
			if let ("solve" | "zeros", [eq, x @ MathNode::Symbol(_)]) = (lower.as_str(), args.as_slice())
				&& !self.asks_for_angles(n)
				&& let Some(eq) = solve::without_two_sizes(eq, x)
			{
				return self.symbolic(&MathNode::call(name, vec![eq, x.clone()]), s);
			}
			// solve(a or b,x) has the solutions of both.
			if let (
				"solve" | "csolve",
				[
					MathNode::Binary {
						op: BinaryOp::Or,
						lhs,
						rhs,
					},
					x,
				],
			) = (lower.as_str(), args.as_slice())
			{
				let mut found = Vec::new();
				for eq in [lhs, rhs] {
					let r = self.symbolic(&MathNode::call(name, vec![eq.as_ref().clone(), x.clone()]), s)?;
					if r != MathNode::Constant(Constant::False) {
						split_or(&r, &mut found);
					}
				}
				let mut seen = Vec::new();
				found.retain(|a| {
					!seen.contains(a) && {
						seen.push(a.clone());
						true
					}
				});
				let all = found.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
				return Ok(all.map_or(MathNode::Constant(Constant::False), |all| sort_solutions(all, s)));
			}
			// solve(x^2=4 and x≠2,x): the engine gives no solution when x≠2 is among the equations.
			if let ("solve" | "csolve", [all, x @ MathNode::Symbol(v)]) = (lower.as_str(), args.as_slice()) {
				let solve = |all: MathNode| MathNode::call(name, vec![all, x.clone()]);
				let mut parts = Vec::new();
				flatten_op(all, BinaryOp::And, &mut parts);
				let (unequal, equations): (Vec<_>, Vec<_>) =
					(parts.into_iter()).partition(|p| matches!(p, MathNode::Binary { op: BinaryOp::Ne, .. }));
				let and = |a, b| MathNode::binary(BinaryOp::And, a, b);
				if let Some(equations) = equations.into_iter().reduce(and)
					&& !unequal.is_empty()
				{
					let mut found = Vec::new();
					split_or(&self.symbolic(&solve(equations), s)?, &mut found);
					let mut kept = Vec::new();
					for solution in found {
						let mut all = solution.clone();
						for c in &unequal {
							all = and(
								all,
								match &solution {
									MathNode::Binary {
										op: BinaryOp::Eq,
										lhs,
										rhs,
									} if **lhs == *x => substitute(c, name_key(v).as_str(), rhs),
									_ if free_names(c).contains(&name_key(v)) => self.symbolic(&solve(c.clone()), s)?,
									_ => c.clone(),
								},
							);
						}
						kept.push(self.expression(&all, s)?);
					}
					let all = kept.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
					return Ok(sort_solutions(
						merge_bounds(all.unwrap_or(MathNode::Constant(Constant::False))),
						s,
					));
				}
			}
			if let ("csolve", [eq @ MathNode::Binary { op: BinaryOp::And, .. }, x @ MathNode::Symbol(v)]) =
				(lower.as_str(), args.as_slice())
				&& self.find(v).is_none()
				&& let Some(r) = self.complex_by_parts(eq, x, v, s)?
			{
				return Ok(r);
			}
			if let ("csolve" | "czeros", [eq, x @ MathNode::Symbol(v)]) = (lower.as_str(), args.as_slice())
				&& self.find(v).is_none()
				&& let Some(f) = high_polynomial(eq, v)
			{
				let whole = self.engine_answer(n, s);
				if free_names(&f).iter().any(|k| *k != name_key(v)) || s.calculation == CalculationMode::Exact {
					return whole.map(|r| self.unless_lost(n, r));
				}
				// (2*x+1)^4=3
				if matches!(&whole, Err(e) if e.code() != 180) {
					let equation = match eq {
						MathNode::Binary { op: BinaryOp::Eq, .. } => eq.clone(),
						f => MathNode::binary(BinaryOp::Eq, f.clone(), MathNode::int(0)),
					};
					if let Some(r) = self.complex_by_parts(&equation, x, v, s)? {
						return Ok(match lower.as_str() {
							"czeros" => periodic::values_of(&r, x).unwrap_or(r),
							_ => r,
						});
					}
				}
				return self.all_roots(&lower, &f, x, whole, s);
			}
			if let ("solve" | "zeros", [eq, x @ MathNode::Symbol(v)]) = (lower.as_str(), args.as_slice())
				&& self.find(v).is_none()
			{
				let undone = match s.complex {
					ComplexFormat::Real => self.solve_by_inverses(&lower, eq, v, s)?,
					_ => None,
				};
				let found = undone.is_some();
				// The engine has x=undef for 3^(2*x)=9^(x+1).
				let mut whole = undone
					.map_or_else(|| self.engine_answer(n, s), Ok)
					.map(systems::without_undef);
				let open = whole.as_ref().is_ok_and(|r| search::is_open(n, r));
				if lower == "solve"
					&& let Ok(r) = whole
				{
					whole = self.with_free_factors(r, eq, v, &[], s);
				}
				// 9^x=3^(2*x+a) holds for a=0.
				if matches!(whole, Ok(MathNode::Constant(Constant::False)))
					&& solve::powers_with(eq, &name_key(v)) > 1
					&& free_names(eq).iter().any(|k| *k != name_key(v))
				{
					return Ok(periodic::unsolved(n));
				}
				if found {
					return whole;
				}
				let polynomial = high_polynomial(eq, v);
				if let Some(f) = &polynomial
					&& free_names(f).iter().all(|k| *k == name_key(v))
					&& s.calculation != CalculationMode::Exact
				{
					return self.all_roots(&lower, f, x, whole, s);
				}
				let poor = match &whole {
					// Not Break nor the time limit.
					Err(e) => e.code() != 180,
					// x^3+a*x+1=0 has a root; the engine finds no form for it.
					Ok(MathNode::Constant(Constant::False)) => polynomial.is_some(),
					Ok(MathNode::List(l)) if l.is_empty() => polynomial.is_some(),
					Ok(_) if open => true,
					Ok(r) => s.calculation == CalculationMode::Exact && contains_float(r) && !contains_float(n),
				};
				if poor && let Ok(Some(r)) = self.solve_factors(&lower, eq, x, s) {
					return Ok(r);
				}
				// It has no form for the root of x^3=abs(x+2).
				if matches!(whole, Err(CasError::Unsupported(_)))
					&& let Some(r) = self.searched(n, s)
				{
					return Ok(r);
				}
				if matches!(whole, Ok(MathNode::Constant(Constant::False)))
					&& let Some(r) = self.beyond_doubles(n, eq, x, s)?
				{
					return Ok(r);
				}
				return whole.map(|r| self.unless_lost(n, r));
			}
		}
		let answer = match self.engine_answer(n, s) {
			// right(solve(x^3+x+1=0,x)): the inner roots first, then the call around them.
			Err(CasError::Unsupported(what)) if what == "engine result rootof" => {
				let inner = map_children(n, |c| self.solved(c, s))?;
				if inner == *n {
					let found = self.system_in_steps(n, s)?.ok_or(CasError::Unsupported(what))?;
					let whole = !self.assumed.is_empty() || !self.is_not_whole(n, &found, s);
					return Ok(if whole { found } else { n.clone() });
				}
				// The rows of zeros({…},{x,y}) alone do not say which one is x.
				if let (
					MathNode::Binary {
						op: BinaryOp::With,
						lhs: call,
						rhs,
					},
					MathNode::Binary { lhs: rows, .. },
				) = (n, &inner)
				{
					let mut conds = Vec::new();
					split_and(rhs, &mut conds);
					if !conds.iter().any(|c| is_equation(c)) {
						let left = self.filter_solutions(rows.as_ref().clone(), call, &conds, s);
						// The search for the rows had an end, and the bounds can be past it.
						let none = left == MathNode::Constant(Constant::False) || left == MathNode::List(Vec::new());
						return Ok(if none { periodic::unsolved(n) } else { left });
					}
				}
				self.engine_answer(&inner, s)
			}
			// cSolve(√(x)=cos(x),x): the real solutions are all that a search finds.
			Err(e) if e.code() == 40 && search::has_inequality(n) => return Ok(periodic::unsolved(n)),
			Err(e) if e.code() == 40 && search::has_equation(n) => {
				let found = self.searched(n, s);
				let found = found.filter(|r| !self.assumed.is_empty() || !self.is_not_whole(n, r, s));
				return Ok(found.unwrap_or_else(|| periodic::unsolved(n)));
			}
			Err(e) if e.code() != 180 => self.system_in_steps(n, s)?.ok_or(e),
			// The engine loses the solutions of x^3+x+1=0 and x^2+y^2=1.
			Ok(none) if none == MathNode::Constant(Constant::False) || none == MathNode::List(Vec::new()) => {
				Ok(self.system_in_steps(n, s)?.unwrap_or(none))
			}
			r => r,
		};
		let answer = answer.map(|r| self.with_shared_factors(n, systems::without_undef(r), s));
		let answer = answer.and_then(|r| self.with_real_points(n, r, s)).map(|r| match r {
			// Under y>0 the answer leaves out solutions rightly.
			r if self.assumed.is_empty() && self.is_not_whole(n, &r, s) => n.clone(),
			r => r,
		});
		answer.map(|r| self.unless_lost(n, r))
	}

	/// `n` with each solve() and its relatives answered.
	fn solved(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		const SOLVERS: [&str; 6] = ["solve", "zeros", "csolve", "czeros", "polyroots", "cpolyroots"];
		match n {
			MathNode::Call { name, .. } if SOLVERS.contains(&name.to_lowercase().as_str()) => self.symbolic(n, s),
			other => map_children(other, |c| self.solved(c, s)),
		}
	}

	fn engine_answer(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let r = self.whole_answer(n, s)?;
		let r = self.between_ends(n, &r, s).unwrap_or(r);
		let mut r = self.checked_waves(n, &r, s)?.unwrap_or(r);
		if r == MathNode::Constant(Constant::False) || r == MathNode::List(Vec::new()) || mentions_call(&r, "floor") {
			r = self.with_named_angles(n, s)?.unwrap_or(r);
		}
		// zeros(x-x,x): any number.
		if let (MathNode::Call { args, .. }, MathNode::List(l)) = (n, &r)
			&& l.len() == 1
			&& args.get(1) == l.first()
			&& top_call(n).is_some_and(|t| ["zeros", "czeros"].contains(&t.as_str()))
		{
			// No list has the numbers above 1.
			if !self.assumed.is_empty() {
				return Ok(n.clone());
			}
			let any = format!("{}{}0", nspire_math::chars::ARB_REAL, crate::giac::back::FRESH);
			return Ok(self.number_constants(MathNode::List(vec![MathNode::Symbol(any)])));
		}
		// Between bounds the engine calls an equation with sin, cos or tan false that has solutions there.
		let none = r == MathNode::Constant(Constant::False) || r == MathNode::List(Vec::new());
		let lost = none && !self.assumed.is_empty() && self.asks_for_angles(n);
		if lost && search::has_equation(n) || search::is_open(n, &r) {
			return Ok(self.searched(n, s).unwrap_or(r));
		}
		Ok(r)
	}

	fn whole_answer(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		// The engine would read these as 0 or ∞, in the body of a function too.
		if let Some(kept) = with_far_numbers(&self.with_definitions(n, calculus::DEPTH), s)? {
			return Ok(kept);
		}
		match self.prepared(&self.split_powers(n), s)? {
			ControlFlow::Break(answer) => Ok(answer),
			ControlFlow::Continue(n) => match self.engine_answer_unchecked(&n, s) {
				Err(e) => self.without_closed_form(&n, e, s),
				Ok(undef @ MathNode::Constant(Constant::Undef)) => match &n {
					// Giac 1.9 calls ∫(1/(x^2-1)^(1/3),x,0,2) undefined.
					MathNode::Call { name, args } if calculus::is_integral(name) && args.len() == 4 => {
						match self.over_odd_roots(&args[0], &args[1], &args[2], &args[3], s)? {
							Some(parts) => self.expression(&parts, s),
							None => Ok(undef),
						}
					}
					_ => Ok(self.slope_at_a_place(&n, s)?.unwrap_or(undef)),
				},
				Ok(_) if self.breaks_at_the_place(&n, s) => Ok(MathNode::Constant(Constant::Undef)),
				Ok(MathNode::List(r)) if r.is_empty() => match by_elements(&self.recall(&n)) {
					Some(each) if each != MathNode::List(r) => map_children(&each, |c| self.engine_answer(c, s)),
					_ => Ok(MathNode::List(Vec::new())),
				},
				Ok(r) if self.inverts_a_singular_matrix(&n, &r) => Err(CasError::ti(890)),
				// TI has no erf: ∫(ℯ^(−t^2),t,0,x)+x stays.
				Ok(r) if leibniz::has_erf(&r) && !leibniz::has_erf(&n) => {
					match self.without_closed_form(&n, CasError::ti(40), s) {
						Err(e) if e.code() == 180 => Err(e),
						open => Ok(open.unwrap_or(r)),
					}
				}
				Ok(r) => {
					let r = self.with_plain_numbers(&n, r, s);
					// The body of f(x)=(1/x)^3 has the same powers.
					let own = !matches!(&n, MathNode::Call { name, .. } if self.find(name).is_none());
					match self.split_powers(&r) {
						split if own && split != r => {
							let again = self.engine_answer_unchecked(&split, s)?;
							Ok(self.with_plain_numbers(&split, again, s))
						}
						_ => Ok(r),
					}
				}
			},
		}
	}

	/// TI writes (x/2)^3 as x^3/8: a whole power of a product goes to its factors, outside of commands.
	fn split_powers(&self, n: &MathNode) -> MathNode {
		use BinaryOp::{Add, Div, Mul, Pow, Sub};
		fn raised(n: &MathNode, k: &MathNode) -> MathNode {
			match n {
				MathNode::Binary {
					op: op @ (Mul | Div),
					lhs,
					rhs,
				} => MathNode::binary(*op, raised(lhs, k), raised(rhs, k)),
				n => MathNode::binary(Pow, n.clone(), k.clone()),
			}
		}
		match n {
			MathNode::Binary { op: Pow, lhs, rhs }
				if matches!(lhs.as_ref(), MathNode::Binary { op: Mul | Div, .. })
					&& matches!(rhs.as_ref(), MathNode::Number(nspire_math::Number::Integer(_)))
					&& self.is_plain_term(lhs) =>
			{
				raised(lhs, rhs)
			}
			MathNode::Binary { op, .. } if matches!(op, Add | Sub | Mul | Div) || is_relation(*op) => {
				map_children(n, |c| Ok(self.split_powers(c))).unwrap_or_else(|_| n.clone())
			}
			MathNode::Prefix { op: PrefixOp::Neg, .. } | MathNode::List(_) => {
				map_children(n, |c| Ok(self.split_powers(c))).unwrap_or_else(|_| n.clone())
			}
			n => n.clone(),
		}
	}

	/// Whether `n` is a number for numbers in its free names: (a*b)^2 of matrices is not a^2*b^2.
	fn is_plain_term(&self, n: &MathNode) -> bool {
		use BinaryOp::{Add, Div, Mul, Pow, Sub};
		match n {
			MathNode::Number(_) | MathNode::Constant(Constant::Pi | Constant::E | Constant::I) => true,
			MathNode::Symbol(name) => self.find(name).is_none(),
			MathNode::Prefix { op: PrefixOp::Neg, arg } => self.is_plain_term(arg),
			MathNode::Binary {
				op: Add | Sub | Mul | Div | Pow,
				lhs,
				rhs,
			} => self.is_plain_term(lhs) && self.is_plain_term(rhs),
			MathNode::Call { name, args } => {
				["sin", "cos", "tan", "ln", "exp", "abs", nspire_math::SQRT].contains(&name.as_str())
					&& args.iter().all(|a| self.is_plain_term(a))
			}
			_ => false,
		}
	}

	fn engine_answer_unchecked(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		if let Some(Definition::Program { .. }) = called_program(n, &self.vars) {
			return Err(CasError::ti(580));
		}
		if let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = n
		{
			let mut conds = Vec::new();
			split_and(rhs, &mut conds);
			if conds.iter().any(|c| !is_equation(c)) {
				return self.constrained(lhs, &conds, s);
			}
		}
		let top = top_call(n);
		// TI keeps sinh⁻¹(x) and cosh⁻¹(x) of a free variable; Giac would write the logarithm.
		if let (Some("sinh\u{F005}" | "cosh\u{F005}" | "sinh⁻¹" | "cosh⁻¹"), MathNode::Call { args, .. }) =
			(top.as_deref(), n)
			&& let [MathNode::Symbol(v)] = args.as_slice()
			&& self.find(v).is_none()
		{
			return Ok(n.clone());
		}
		if let (Some("dominantterm"), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let [f, x @ MathNode::Symbol(v), rest @ ..] = args.as_slice()
		{
			// A stored x is taken free, then put into the term (oracle W: x:=3, dominantTerm(sin(x),x) is 3).
			let Some(Definition::Value(value)) = self.find(v).cloned() else {
				return self.dominant_term(f, x, rest.first(), 0, s);
			};
			let key = name_key(v);
			self.tell(&key, format!("purge({})", mangle(v)));
			let term = self.dominant_term(f, x, rest.first(), 0, s);
			if let Some(code) = giac_definition(&key, &Definition::Value(value.clone()), s) {
				self.tell(&key, code);
			}
			let put = MathNode::binary(BinaryOp::Eq, x.clone(), value);
			return self.symbolic(&MathNode::binary(BinaryOp::With, term?, put), s);
		}
		if let (Some(cmd @ ("solve" | "zeros")), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let [eq, MathNode::Symbol(x)] = args.as_slice()
			&& let Some(r) = self.factorial_roots(cmd == "solve", eq, x, s)?
		{
			return Ok(r);
		}
		if let (Some("domain"), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let [f, MathNode::Symbol(x)] = args.as_slice()
		{
			self.purge_unbound(std::slice::from_ref(x));
			let r = self.domain(f, x, s);
			self.purge_unbound(std::slice::from_ref(x));
			return r;
		}
		// A variable given as `v=guess` asks for a numeric search from there.
		if let (Some(cmd @ ("solve" | "csolve" | "zeros" | "czeros")), MathNode::Call { args, .. }) =
			(top.as_deref(), n)
			&& let [eqs, vars] = args.as_slice()
		{
			let vars = match vars {
				MathNode::List(items) => items.clone(),
				other => vec![other.clone()],
			};
			if vars.iter().any(is_equation) {
				return self.numeric_solve(cmd, eqs, &vars, s);
			}
		}
		if let Some(r) = self.with_pieces(n, s)? {
			return Ok(r);
		}
		if let (Some("nint"), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let Some(r) = self.sum_of_slopes(n, args, s)?
		{
			return Ok(r);
		}
		if let (Some("impdif"), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let Some(r) = self.slope_of_unknown(args, s)?
		{
			return Ok(r);
		}
		// solve(g(x)=2,g(x)): only a variable can be the unknown.
		if let (Some("solve" | "csolve" | "zeros" | "czeros"), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let [
				_,
				MathNode::Call { .. }
				| MathNode::Binary {
					op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Pow,
					..
				},
			] = args.as_slice()
		{
			return Err(CasError::ti(140));
		}
		if let (Some("fmax" | "fmin"), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let [f, MathNode::Symbol(x), bounds @ ..] = args.as_slice()
		{
			let (lo, hi) = (bounds.first().cloned(), bounds.get(1).cloned());
			return self.extremum(f, x, lo, hi, top.as_deref() == Some("fmax"), s);
		}
		if let MathNode::Call { name, args } = n
			&& name == nspire_math::INTEGRAL
			&& let [f, x @ MathNode::Symbol(v)] = args.as_slice()
			&& self.find(v).is_none()
		{
			return self.integral_terms(f, x, v, s);
		}
		// A definite ∫ through erf, Si or Ei: TI gives the number, or keeps the ∫ when a name is left.
		if let MathNode::Call { name, args } = n
			&& name == nspire_math::INTEGRAL
			&& let [f, x @ MathNode::Symbol(t), a, b] = args.as_slice()
		{
			let exact = self.engine_answer_unchecked(&MathNode::call("integral", args.clone()), s);
			// The engine meets the gap of tan(x/2)/x where a decimal bound puts a step on it.
			if exact == Ok(MathNode::Constant(Constant::Undef))
				&& [a, b].iter().all(|end| self.number(end, s).is_some_and(f64::is_finite))
				&& let Ok(v @ Value::Number(_)) = evaluate(&MathNode::call("nInt", args.clone()), &self.env(), s)
			{
				return Ok(v.to_node());
			}
			let ends = free_names(&MathNode::List(vec![a.clone(), b.clone()])).is_empty();
			let number = ends
				&& !free_names(f)
					.iter()
					.any(|v| *v != name_key(t) && self.find(v).is_none());
			let stopped = exact.as_ref().is_err_and(|e| e.code() == 40);
			match &exact {
				Ok(r) if !mentions_call(r, "erf") && !mentions_call(r, "erfc") => return exact,
				Err(CasError::Unsupported(what)) if what.starts_with("engine result") => {}
				Ok(_) => {}
				// ∫(sin(x*t^2),t,0,1) through erf of complex numbers.
				Err(e) if e.code() == 800 && self.is_real_somewhere(f, x, a, b, s) => {}
				// The engine stops at the gap of sin(x-2)^2/(x-2)^2.
				Err(_) if stopped && number => {}
				Err(_) => return exact,
			}
			if number {
				let sum = MathNode::call("nInt", vec![f.clone(), x.clone(), a.clone(), b.clone()]);
				if let Ok(v @ Value::Number(_)) = evaluate(&sum, &self.env(), s) {
					return Ok(v.to_node());
				}
				// ∫(sin(1/x),x,0,1): two estimates that differ are no answer, the closed form has one.
				let closed = MathNode::call("approx", vec![MathNode::call("integral", args.clone())]);
				return Ok(match self.engine_answer_unchecked(&closed, s) {
					Err(e) if e.code() == 180 => return Err(e),
					Ok(r) if self.number(&r, s).is_some_and(f64::is_finite) => r,
					_ => {
						let asked = std::mem::replace(&mut self.summing, true);
						let r = self.symbolic(&sum, s);
						self.summing = asked;
						match r? {
							r if !matches!(r, MathNode::List(_)) && !mentions_call(&r, "nInt") => r,
							_ if stopped => return exact,
							_ => n.clone(),
						}
					}
				});
			}
			return Ok(n.clone());
		}
		// solve(f≠g,x): x≠ each root of f=g, as TI writes it (oracle W: x≠−3 and x≠3).
		if let (Some("solve"), MathNode::Call { name, args }) = (top.as_deref(), n)
			&& let [
				MathNode::Binary {
					op: BinaryOp::Ne,
					lhs,
					rhs,
				},
				x @ MathNode::Symbol(_),
			] = args.as_slice()
		{
			let eq = MathNode::binary(BinaryOp::Eq, lhs.as_ref().clone(), rhs.as_ref().clone());
			let mut alts = Vec::new();
			split_or(
				&self.symbolic(&MathNode::call(name, vec![eq, x.clone()]), s)?,
				&mut alts,
			);
			let roots = alts
				.iter()
				.map(|a| match a {
					MathNode::Binary {
						op: BinaryOp::Eq,
						lhs,
						rhs,
					} if **lhs == *x => Some(MathNode::binary(BinaryOp::Ne, x.clone(), rhs.as_ref().clone())),
					_ => None,
				})
				.collect::<Option<Vec<_>>>();
			match alts.as_slice() {
				[MathNode::Constant(Constant::False)] => return Ok(MathNode::Constant(Constant::True)),
				[MathNode::Constant(Constant::True)] => return Ok(MathNode::Constant(Constant::False)),
				_ => {
					if let Some(r) =
						roots.and_then(|r| r.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)))
					{
						return Ok(r);
					}
				}
			}
		}
		if let (Some("desolve"), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let Some(r) = self.separable(args, s)?
		{
			return Ok(self.number_constants(r));
		}
		let mut t = Translator::new(s);
		t.real_roots =
			s.complex == ComplexFormat::Real && matches!(top.as_deref(), Some("solve" | "zeros" | "limit" | "lim"));
		t.open_conditions = self.points.is_some();
		// TI leaves series and taylor of an undefined function unevaluated, with the point: series(f(1/x),x,3,0).
		if let (Some("series" | "taylor"), MathNode::Call { name, args }) = (top.as_deref(), n)
			&& (3..=5).contains(&args.len())
			&& (calculus::holds(&args[0], &|c| self.undefined_call(c, s)) || self.essential(args, s))
		{
			// A fifth argument is the side a condition picked; TI shows the call as entered.
			let mut args = args[..args.len().min(4)].to_vec();
			if args.len() == 3 {
				args.push(MathNode::int(0));
			}
			return Ok(MathNode::call(name, args));
		}
		// A stored ODE (`…→ode`, then deSolve(ode and y(0)=0,x,y)) reaches deSolve as written: its y' a derivative.
		let inlined = self.inline_numeric_with(&self.inline_desolve(n), s);
		let n = &inlined;
		// TI's names that end in _ are complex: real(z_) stays real(z_).
		let mut complex = Vec::new();
		visit(n, &mut |c| {
			if let MathNode::Symbol(v) = c
				&& v.len() > 1
				&& v.ends_with('_')
				&& self.find(v).is_none()
			{
				complex.push(mangle(v));
			}
		});
		for v in complex {
			let _ = self.raw(&format!("assume({v},complex)"));
		}
		let held = self.held_variables(n);
		let rows = self.with_rows(n);
		let names = free_names(&rows);
		let mut code = match &rows {
			// x^2>0 for x>−1: Giac says true, also at 0. ℯ^(a)<ℯ^(a+1) for a stored 1000: false.
			MathNode::Binary {
				op: BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge,
				..
			} if !self.assumed.is_empty()
				|| !names.is_empty() && names.iter().all(|v| matches!(self.find(v), Some(Definition::Value(_)))) =>
			{
				t.condition(&rows)?
			}
			rows => t.expr(rows)?,
		};
		// A whole answer gets its order below, as TI has it with letters: {a,-a}.
		if matches!(top.as_deref(), Some("zeros" | "czeros")) {
			code = code.replacen("zo__", "", 1);
		}
		// d(), tangentLine and normalLine take their variable free, then put its stored value into the result (guide,
		// d(): x:=3 then tangentLine(x^2,x,1) is 5). zeros and the like only take it free.
		for (v, value, put_back) in &held {
			self.tell(&name_key(v), format!("purge({})", mangle(v)));
			if *put_back {
				code = format!("subst({code},{}=({}))", mangle(v), t.expr(value)?);
			}
		}
		// Auto mode: any decimal number makes the whole result approximate.
		// (Not across list elements: each element of a list keeps its own exactness.)
		if s.calculation == CalculationMode::Auto
			&& contains_float(n)
			&& !contains_list(n)
			&& !matrix_per_element(n)
			&& top.as_deref() != Some("exact")
			// det of numbers is approximate already; TI's 0 after its tolerance is exact.
			&& !(top.as_deref() == Some("det") && free_names(n).is_empty())
		{
			code = format!("ap__({code})");
		}
		let mut names = free_names(n);
		names.sort();
		names.dedup();
		let formed = top
			.as_deref()
			.is_some_and(|t| FORMED_COMMANDS.contains(&t) && names.len() > usize::from(t.starts_with("poly")));
		let inverse =
			matches!(n, MathNode::Binary { op: BinaryOp::Pow, rhs, .. } if **rhs == MathNode::negate(MathNode::int(1)));
		let factors = inverse || top.as_deref().is_some_and(|t| FACTORED_COMMANDS.contains(&t));
		if factors {
			code = format!("fs__({code})");
		} else if !formed && !top.as_deref().is_some_and(|t| FORM_COMMANDS.contains(&t)) {
			code = format!("ts__({code})");
		}
		// Giac 1.9 keeps an assumption on the variable of ∫, Σ, ∏ and arcLen between bounds, and an empty one on that
		// of an inequality it solved: later roots and solutions in it are lost.
		let mut bound = Vec::new();
		visit(n, &mut |c| {
			let MathNode::Call { name, args } = c else { return };
			let lower = name.to_lowercase();
			let solved = matches!(lower.as_str(), "solve" | "zeros" | "csolve" | "czeros");
			// Nor does it forget that the x of √(x)>0 is not negative, also in a function. x>y is about y too.
			if self.assumed.is_empty()
				&& (matches!(lower.as_str(), "when" | "piecewise")
					|| matches!(self.find(name), Some(Definition::Function { .. })))
			{
				bound.extend(free_names(c));
			}
			if let [_, MathNode::Symbol(v), _, _] = args.as_slice() {
				bound.push(v.clone());
			}
			if solved && let Some(vars) = args.get(1) {
				visit(vars, &mut |v| {
					if let MathNode::Symbol(v) = v {
						bound.push(v.clone());
					}
				});
			}
		});
		// Giac 1.9 also solves an inequality in a variable never purged with one branch only.
		self.purge_unbound(&bound);
		let tree = self.giac(&code, s);
		self.purge_unbound(&bound);
		for (v, value, _) in held {
			let key = name_key(&v);
			if let Some(code) = giac_definition(&key, &Definition::Value(value), s) {
				self.tell(&key, code);
			}
		}
		let tree = match tree {
			// Break and the time limit (code 180) stop deSolve.
			Err(e) if top.as_deref() == Some("desolve") && e.code() != 180 => {
				let MathNode::Call { args, .. } = n else { return Err(e) };
				return self.implicit_ode(args, s)?.ok_or(e);
			}
			Err(e)
				if e.code() == 40 && matches!(top.as_deref(), Some("solve" | "zeros")) && search::has_equation(n) =>
			{
				return Ok(self.searched(n, s).unwrap_or_else(|| periodic::unsolved(n)));
			}
			t => t?,
		};
		let log_base = match n {
			MathNode::Binary {
				op: BinaryOp::Convert,
				rhs,
				..
			} => match rhs.as_ref() {
				MathNode::Symbol(t) if ["ln", "exp"].contains(&t.to_lowercase().as_str()) => Some(None),
				MathNode::Call { name, args } if name.eq_ignore_ascii_case("logbase") => Some(args.first().cloned()),
				_ => None,
			},
			_ => None,
		};
		let back = Back {
			settings: s,
			flat_is_vector: prefers_vector(n, &self.vars) && !top.as_deref().is_some_and(|t| LIST_RESULTS.contains(&t)),
			keep_ln: log_base.is_some(),
			// Factors go in TI's order (2*sin(x)*cos(x), a*(x-1)*(x+1)).
			keep_order: top.as_deref().is_some_and(|t| {
				FORM_COMMANDS.contains(&t) && !["texpand", "tcollect", "factor", "cfactor"].contains(&t)
			}) && !whole_denominator(n),
		};
		// expand(u) and propFrac keep like terms apart; expand(u,x) collects the powers of x.
		let apart = matches!((top.as_deref(), n), (Some("expand"), MathNode::Call { args, .. }) if args.len() == 1);
		let tree = if self.points.is_some() { undecided(tree) } else { tree };
		let tree = if log_base.is_none() { logarithms(&tree) } else { tree };
		let mut tree = simplified(&tree, !apart && top.as_deref() != Some("propfrac"));
		if top.as_deref() == Some("expand") {
			tree = split_roots(&tree);
		}
		// The variable of (x-1)^2=2 is isolated (1-√(2)), x^2-2*x=1 takes the quadratic formula (-(√(2)-1)).
		let formula = |args: &[MathNode]| match args {
			[eq, x] => free_names(x).iter().any(|x| places_of(std::slice::from_ref(x), eq) > 1),
			_ => false,
		};
		if top.as_deref() == Some("polyroots")
			|| matches!((top.as_deref(), n), (Some("solve" | "zeros"), MathNode::Call { args, .. }) if formula(args))
		{
			tree = signs_out(&tree);
		}
		// TI keeps √(6)+√(2); its factor gives (√(3)+1)*√(2).
		if let (Some("factor"), Tree::Op(o, args)) = (top.as_deref(), &tree)
			&& o == "+"
			&& let Some(t) = common_root(args)
		{
			tree = t;
		}
		let mut result = back.node(&tree)?;
		if factors
			|| matches!(top.as_deref(), Some("csolve" | "czeros"))
			|| (formed && top.as_deref() == Some("polyquotient"))
		{
			result = factored(result);
		}
		// Giac's + joins a string with anything, spelling engine names out; TI refuses such data.
		let typed = || {
			spells_engine_name(n)
				|| self
					.vars
					.iter()
					.any(|(_, d)| matches!(d, Definition::Value(v) if spells_engine_name(v)))
		};
		if spells_engine_name(&result) && !typed() {
			return Err(CasError::ti(210));
		}
		// ▶logbase(b): every ln(u) becomes log(u,b) (the ln(b) factors cancel).
		if let Some(Some(b)) = &log_base {
			result = rebase_logs(&result, b);
		}
		// No solution is `false`; real solutions are listed in ascending order; x=x is `true`.
		if matches!(top.as_deref(), Some("solve" | "csolve")) {
			if result == MathNode::List(Vec::new()) {
				result = MathNode::Constant(Constant::False);
			}
			if let MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} = &result
				&& lhs == rhs
			{
				result = MathNode::Constant(Constant::True);
			}
			result = sort_solutions(result, s);
		}
		// The engine takes a jump of floor(x) for a solution, and leaves solutions out.
		let nothing = result == MathNode::Constant(Constant::False) || result == MathNode::List(Vec::new());
		if (nothing || search::decimal_solutions(&result).is_some()) && search::has_steps(n) {
			result = self.searched(n, s).unwrap_or_else(|| periodic::unsolved(n));
		}
		// The engine's own list of decimals ends early: tan(x)=x.
		else if matches!(top.as_deref(), Some("solve" | "zeros"))
			&& !contains_float(n)
			&& let Some(count @ 1..) = search::decimal_solutions(&result)
			&& let Some(all) = self.searched(n, s)
			&& (self.range != search::EVERYWHERE
				|| self.asks_for_angles(n)
				|| search::decimal_solutions(&all) >= Some(count))
		{
			result = all;
		}
		if self.range == search::EVERYWHERE && contains_float(&result) && !contains_float(n) && self.asks_for_angles(n)
		{
			self.env().warn(10007);
		}
		let fraction = |t: &MathNode| match t {
			MathNode::Binary {
				op: BinaryOp::Div, rhs, ..
			} => !free_names(rhs).is_empty(),
			_ => false,
		};
		let over_sum = |t: &MathNode| {
			let MathNode::Binary {
				op: BinaryOp::Div, rhs, ..
			} = t
			else {
				return false;
			};
			let mut sum = false;
			visit(rhs, &mut |c| {
				sum |= matches!(
					c,
					MathNode::Binary {
						op: BinaryOp::Add | BinaryOp::Sub,
						..
					}
				);
			});
			sum
		};
		// propFrac shows each variable's fractions over a sum first: 2/(x-1)+x+1, 1/(x+1)+x+1/(y+1)+y, x+1/x.
		if top.as_deref() == Some("propfrac") {
			let mut terms = Vec::new();
			signed_terms(&result, false, &mut terms);
			terms.sort_by_key(|(_, t)| {
				let variable = free_names(t).into_iter().min();
				(variable.is_none(), variable, !over_sum(t))
			});
			result = join_terms(terms).unwrap_or(result);
		}
		// expand divides each term by a number below the sum: x^2+3*x+9/4, not (4*x^2+12*x+9)/4.
		if top.as_deref() == Some("expand")
			&& let MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} = &result
			&& matches!(rhs.as_ref(), MathNode::Number(_))
		{
			let mut terms = Vec::new();
			signed_terms(lhs, false, &mut terms);
			let (signs, terms): (Vec<_>, Vec<_>) = terms.into_iter().unzip();
			if terms.len() > 1 {
				let divided = terms
					.into_iter()
					.map(|t| MathNode::binary(BinaryOp::Div, t, rhs.as_ref().clone()))
					.collect();
				if let MathNode::List(parts) = self.engine_answer(&MathNode::List(divided), s)?
					&& parts.len() == signs.len()
				{
					result = join_terms(signs.into_iter().zip(parts).collect()).unwrap_or(result);
				}
			}
		}
		// expand lists partial fractions by variable (its own first, then by name), in each the fractions over a sum
		// first, constants last: 1/(x-1)-1/x+1/(y-1)-1/y, (2*x)/(x^2-2)+x+1, -x^3-x^2-x-1/x-1.
		if top.as_deref() == Some("expand")
			&& let MathNode::Call { args, .. } = n
		{
			let mut terms = Vec::new();
			signed_terms(&result, false, &mut terms);
			if terms.iter().any(|(_, t)| fraction(t)) {
				let mut order = free_names(&result);
				order.sort();
				order.dedup();
				if let Some(MathNode::Symbol(v)) = args.get(1) {
					let v = name_key(v);
					order.retain(|o| *o != v);
					order.insert(0, v);
				}
				terms.sort_by_key(|(_, t)| {
					let names = free_names(t);
					let group = order.iter().position(|v| names.contains(v)).unwrap_or(order.len());
					(group, if names.is_empty() { 2 } else { u8::from(!over_sum(t)) })
				});
				result = join_terms(terms).unwrap_or(result);
			}
		}
		// series and taylor list their terms in ascending powers of x-a (of 1/x at ±∞), as Giac gives them.
		if let (Some("series" | "taylor"), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let Some(MathNode::Symbol(x)) = args.get(1)
		{
			let at = args.get(3).cloned().unwrap_or(MathNode::int(0));
			let infinite = matches!(&at, MathNode::Constant(Constant::Infinity))
				|| matches!(&at, MathNode::Prefix { op: PrefixOp::Neg, arg } if **arg == MathNode::Constant(Constant::Infinity));
			let mut terms = Vec::new();
			signed_terms(&result, false, &mut terms);
			let mut approx = *s;
			approx.calculation = CalculationMode::Approximate;
			let value_at = |t: &MathNode, h: u64| {
				let point = if infinite {
					MathNode::int(h)
				} else {
					MathNode::binary(BinaryOp::Add, at.clone(), MathNode::int(h))
				};
				let t = substitute(t, x, &point);
				let t = free_names(&t)
					.iter()
					.fold(t, |t, name| substitute(&t, name, &MathNode::int(1)));
				match evaluate(&t, &nspire_math::eval::NoEnvironment, &approx) {
					Ok(Value::Number(v)) => Some(v.to_f64()).filter(|v| *v != 0.0 && v.is_finite()),
					_ => None,
				}
			};
			// The power of a term c*(x-a)^k is log2 of its ratio at a+2 and a+1.
			let degree = |t: &MathNode| Some((value_at(t, 2)? / value_at(t, 1)?).abs().log2());
			if terms.len() > 1
				&& let Some(keys) = terms.iter().map(|(_, t)| degree(t)).collect::<Option<Vec<_>>>()
			{
				let mut keyed: Vec<_> = keys.into_iter().zip(terms).collect();
				keyed.sort_by(|a, b| {
					if infinite {
						b.0.total_cmp(&a.0)
					} else {
						a.0.total_cmp(&b.0)
					}
				});
				// At ∞ Giac gives terms past the order; TI stops at 1/x^order (oracle).
				if infinite && let Some(MathNode::Number(nspire_math::Number::Integer(order))) = args.get(2) {
					let order = order.to_string().parse::<f64>().unwrap_or(f64::INFINITY);
					keyed.retain(|(k, _)| -k <= order + 1e-6);
				}
				// At ∞ Giac writes c*(1/x)^k; TI writes c/x^k.
				let mut ordered: Vec<_> = keyed
					.into_iter()
					.map(|(_, (neg, t))| {
						let t = if infinite { inverse_powers(t) } else { t };
						if crate::giac::back::leading_negative(&t) {
							(!neg, crate::giac::back::negate_leading(t))
						} else {
							(neg, t)
						}
					})
					.collect();
				// A positive term leads rather than a minus sign (z-1).
				if ordered.first().is_some_and(|(neg, _)| *neg)
					&& let Some(k) = ordered.iter().position(|(neg, _)| !neg)
				{
					let t = ordered.remove(k);
					ordered.insert(0, t);
				}
				let mut iter = ordered.into_iter();
				if let Some((neg, first)) = iter.next() {
					// TI puts a leading minus into the numerator: (-1)/x.
					let start = match (neg, first) {
						(
							true,
							MathNode::Binary {
								op: BinaryOp::Div,
								lhs,
								rhs,
							},
						) => MathNode::binary(BinaryOp::Div, MathNode::negate(*lhs), *rhs),
						(true, t) => MathNode::negate(t),
						(false, t) => t,
					};
					result = iter.fold(start, |acc, (neg, t)| {
						MathNode::binary(if neg { BinaryOp::Sub } else { BinaryOp::Add }, acc, t)
					});
				}
			}
		}
		// zeros and czeros list the roots with a name first, then the ones that are not real (the positive imaginary
		// part first), then the real numbers in ascending order.
		if matches!(top.as_deref(), Some("zeros" | "czeros"))
			&& let MathNode::List(items) = &result
		{
			let mut approx = *s;
			approx.calculation = CalculationMode::Approximate;
			let key = |i: &MathNode| match evaluate(i, &nspire_math::eval::NoEnvironment, &approx) {
				Ok(Value::Number(v)) => (2, v.to_f64()),
				_ => (u8::from(free_names(i).is_empty()), 0.0),
			};
			let mut keyed: Vec<_> = items.iter().map(|i| (key(i), i.clone())).collect();
			// Roots that are names come in the order of the alphabet.
			let name = |i: &MathNode| match i {
				MathNode::Symbol(v) => Some(name_key(v)),
				_ => None,
			};
			if keyed.iter().all(|((group, _), i)| *group > 0 || name(i).is_some()) {
				keyed.sort_by_key(|(_, i)| name(i));
			}
			keyed.sort_by(|((a, x), _), ((b, y), _)| a.cmp(b).then(x.total_cmp(y)));
			let mut items: Vec<_> = keyed.into_iter().map(|(_, i)| i).collect();
			items.dedup();
			for k in 1..items.len() {
				let below = |n: &MathNode| {
					let part = |i: u64| match evaluate(&imaginary_as(n, i), &nspire_math::eval::NoEnvironment, &approx)
					{
						Ok(Value::Number(v)) => Some(v.to_f64()).filter(|v| v.is_finite()),
						_ => None,
					};
					Some((part(0)?, part(1)? - part(0)?))
				};
				if has_imaginary(&items[k - 1])
					&& let (Some((re, im)), Some((re2, im2))) = (below(&items[k - 1]), below(&items[k]))
					&& im < 0.0
					&& im2 == -im
					&& re == re2
				{
					items.swap(k - 1, k);
				}
			}
			result = MathNode::List(items);
		}
		// Systems: a listed variable left in the rows is arbitrary (c1), and zeros sorts real rows in ascending
		// order, symbols taken as 1.
		if let (Some("zeros" | "czeros"), MathNode::Call { args, .. }, MathNode::Matrix(rows)) =
			(top.as_deref(), n, &result)
			&& let [_, MathNode::List(vars)] = args.as_slice()
		{
			let mut rows = rows.clone();
			for (k, v) in vars.iter().enumerate() {
				if let MathNode::Symbol(name) = v
					&& rows.iter().flatten().any(|e| free_names(e).contains(&name_key(name)))
				{
					let c = MathNode::Symbol(format!(
						"{}{}{k}",
						nspire_math::chars::ARB_REAL,
						crate::giac::back::FRESH
					));
					rows = rows
						.iter()
						.map(|r| r.iter().map(|e| substitute(e, name, &c)).collect())
						.collect();
				}
			}
			// TI's zeros lists the rows in the reverse of solve's order (oracle): solve sorts numeric
			// alternatives by the first variable and keeps the engine's order otherwise.
			if top.as_deref() == Some("zeros") {
				let mut approx = *s;
				approx.calculation = CalculationMode::Approximate;
				// By the first column, ties by the next (oracle W: [[1,2][1,−2][−1,2][−1,−2]]).
				let key = |r: &Vec<MathNode>| {
					let value = |e: &MathNode| match evaluate(e, &nspire_math::eval::NoEnvironment, &approx) {
						Ok(Value::Number(v)) => Some(v.to_f64()).filter(|v| v.is_finite()),
						_ => None,
					};
					let first = value(r.first()?)?;
					Some(
						std::iter::once(first)
							.chain(r.iter().skip(1).map(|e| value(e).unwrap_or(0.0)))
							.collect::<Vec<f64>>(),
					)
				};
				if let Some(keys) = rows.iter().map(key).collect::<Option<Vec<_>>>() {
					let mut keyed: Vec<_> = keys.into_iter().zip(rows).collect();
					keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
					rows = keyed.into_iter().map(|(_, r)| r).collect();
				}
				rows.reverse();
			}
			result = MathNode::Matrix(rows);
		}
		// nSolve gives one number, the one next to 0, or TI's message when the search finds none.
		if top.as_deref() == Some("nsolve") {
			result = match result {
				MathNode::List(items) if !items.is_empty() => {
					let size = |i: &MathNode| value_of(i, s).map_or((f64::INFINITY, false), |v| (v.abs(), v < 0.0));
					let first = items
						.iter()
						.min_by(|a, b| size(a).partial_cmp(&size(b)).unwrap_or(Ordering::Equal));
					first.unwrap_or(&items[0]).clone()
				}
				MathNode::List(_) | MathNode::Constant(Constant::Undef) => MathNode::Str("No solution found".into()),
				other => other,
			};
			if let MathNode::Call { args, .. } = n
				&& let [eq, MathNode::Symbol(x)] = args.as_slice()
				&& let Some(found) = value_of(&result, s)
				&& let Some(root) = self.root_next_to_zero(eq, x, found, s)
			{
				result = commands::float(root);
			}
		}
		// Σ(2^k,k,0,∞) is ∞: the engine says undef for every sum that does not converge.
		if result == MathNode::Constant(Constant::Undef)
			&& let MathNode::Call { name, args } = n
			&& [nspire_math::SUM, "σ", "sumseq"].contains(&name.to_lowercase().as_str())
			&& let [f, k, _, high @ MathNode::Constant(Constant::Infinity)] = args.as_slice()
		{
			let limit = self.symbolic(&MathNode::call("limit", vec![f.clone(), k.clone(), high.clone()]), s);
			let below = MathNode::negate(high.clone());
			return Ok(match limit {
				Ok(l) if l == *high || value_of(&l, s).is_some_and(|v| v > 0.0) => high.clone(),
				Ok(l) if l == below || value_of(&l, s).is_some_and(|v| v < 0.0) => below,
				_ => n.clone(),
			});
		}
		// TI leaves taylor() unevaluated when the expansion is not a polynomial (√x, 1/x terms).
		if top.as_deref() == Some("taylor")
			&& let MathNode::Call { args, .. } = n
			&& let Some(MathNode::Symbol(x)) = args.get(1)
			&& !is_polynomial(&result, x)
		{
			let mut args = args.clone();
			if args.len() == 3 {
				args.push(MathNode::int(0));
			}
			return Ok(MathNode::call("taylor", args));
		}
		// An undefined function called without arguments keeps its name as typed: F().
		if let (MathNode::Call { name, args }, MathNode::Call { name: r, args: none }) = (n, &result)
			&& args.is_empty()
			&& none.is_empty()
			&& r.eq_ignore_ascii_case(name)
		{
			result = n.clone();
		}
		// deSolve answers with the solved function: `y=…`, several as alternatives.
		if top.as_deref() == Some("desolve")
			&& let MathNode::Call { args, .. } = n
			&& let Some(y @ MathNode::Symbol(_)) = args.get(2)
		{
			let sols = match result {
				MathNode::List(items) if items.is_empty() => {
					return self
						.implicit_ode(args, s)?
						.ok_or_else(|| CasError::Unsupported("deSolve without a solution".into()));
				}
				MathNode::List(items) => items,
				other => vec![other],
			};
			result = sols
				.into_iter()
				.map(|s| {
					if is_equation(&s) {
						s
					} else {
						MathNode::binary(BinaryOp::Eq, y.clone(), s)
					}
				})
				.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.ok_or_else(|| CasError::Unsupported("deSolve without a solution".into()))?;
		}
		// TI approximates definite integrals it cannot do in closed form; a derivative left in one is of an
		// undefined function, which has no value.
		if has_definite_integral(&result)
			&& free_names(&result).is_empty()
			&& !mentions_call(&result, nspire_math::DERIVATIVE)
			&& !calculus::holds(&result, &|c| self.valueless_call(c, s))
		{
			// The checks before the request do not see the integrals that seq and Σ make.
			let checked = self.with_measured(&result, n, s);
			let code = format!("ts__(evalf({}))", Translator::new(s).expr(&checked)?);
			let tree = self.giac(&code, s)?;
			// Two estimates that differ are no value of ∫(sin(1/x^2),x,0,1).
			match back.node(&tree)? {
				MathNode::List(_) if !matches!(result, MathNode::List(_)) => {}
				r => result = r,
			}
		}
		// An integral that stays open keeps its function: the engine shows t*sin(ℯ^(t*ln(t)))/t for sin(t^t).
		if let (MathNode::Call { name, args }, MathNode::Call { name: left, args: open }) = (n, &result)
			&& calculus::is_integral(name)
			&& calculus::is_integral(left)
			&& let ([f, x], [_, _]) = (args.as_slice(), open.as_slice())
			&& let Ok(f) = self.expression(f, s)
		{
			result = MathNode::call(left, vec![f, x.clone()]);
		}
		if s.complex == ComplexFormat::Real && has_imaginary(&result) && !has_imaginary(n) && !complex_command(n) {
			if matches!(top.as_deref(), Some("solve" | "zeros")) {
				result = self.real_solutions(result, s);
			}
			if has_imaginary(&result) {
				return Err(CasError::ti(800));
			}
		}
		// cSolve and cZeros take TI's order of the roots, without the condition (oracle W).
		if let (Some(cmd @ ("solve" | "zeros" | "csolve" | "czeros")), MathNode::Call { args, .. }) =
			(top.as_deref(), n)
			&& (s.complex == ComplexFormat::Real || cmd.starts_with('c'))
			&& let [eq, MathNode::Symbol(x)] = args.as_slice()
			&& self.find(x).is_none()
			&& let Some(cond) = self.even_power_condition(eq, x, s)
		{
			result = conditioned(result, (!cmd.starts_with('c')).then_some(&cond));
		}
		if let (Some(cmd @ ("solve" | "csolve" | "linsolve")), MathNode::Call { args, .. }) = (top.as_deref(), n)
			&& let [_, unknowns @ ..] = args.as_slice()
		{
			result = solve::free_unknowns(result, unknowns);
			if cmd == "linsolve" && result == MathNode::List(Vec::new()) {
				result = MathNode::Str("No solution found".into());
			}
		}
		let command = matches!(
			top.as_deref(),
			Some("solve" | "zeros" | "csolve" | "czeros" | "cpolyroots")
		);
		let result = if command { result } else { parted(result) };
		let result = self.decided(settled(result, s), s)?;
		let result = merge_bounds(self.number_constants(result));
		Ok(if matches!(n, MathNode::Binary { op: BinaryOp::Xor, .. }) {
			ascending_relations(result)
		} else {
			result
		})
	}

	/// The slope of f(x,y)=0 with a function in it that has no value: −(∂f/∂x)/(∂f/∂y).
	fn slope_of_unknown(&mut self, args: &[MathNode], s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let [f, x @ MathNode::Symbol(_), y @ MathNode::Symbol(_), order @ ..] = args else {
			return Ok(None);
		};
		let unknown = |c: &MathNode| self.undefined_call(c, s);
		let order = match order {
			[] => 1,
			[k] => self
				.number(k, s)
				.filter(|k| (1.0..=10.0).contains(k))
				.ok_or_else(|| CasError::ti(260))? as u8,
			_ => return Ok(None),
		};
		if x == y || !calculus::holds(f, &unknown) {
			return Ok(None);
		}
		let f = match f {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
			f => f.clone(),
		};
		let by = |f: &MathNode, x: &MathNode| MathNode::call(nspire_math::DERIVATIVE, vec![f.clone(), x.clone()]);
		let down = self.symbolic(&by(&f, y), s)?;
		if down == MathNode::int(0) {
			return Ok(None);
		}
		let first = MathNode::negate(MathNode::binary(BinaryOp::Div, self.symbolic(&by(&f, x), s)?, down));
		let first = self.symbolic(&first, s)?;
		let mut slope = first.clone();
		for _ in 1..order {
			let along = MathNode::binary(BinaryOp::Mul, by(&slope, y), first.clone());
			slope = self.symbolic(&MathNode::binary(BinaryOp::Add, by(&slope, x), along), s)?;
		}
		Ok(Some(slope))
	}

	/// `ln(8)=3*ln(2)` is true: the engine compares two numbers in 60 digits, also in a list of equations.
	fn decided(&mut self, r: MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		match &r {
			MathNode::List(items) if items.iter().any(is_equation) => Ok(MathNode::List(
				(items.iter())
					.map(|i| self.decided(settled(i.clone(), s), s))
					.collect::<Result<_, _>>()?,
			)),
			MathNode::Binary {
				op: BinaryOp::Eq | BinaryOp::Ne,
				..
			} if free_names(&r).is_empty() => {
				let code = Translator::new(s).condition(&r)?;
				Ok(match self.giac(&code, s)? {
					Tree::Ident(t) if t == "true" => MathNode::Constant(Constant::True),
					Tree::Ident(t) if t == "false" => MathNode::Constant(Constant::False),
					_ => r,
				})
			}
			MathNode::Binary { .. } => Ok(self.always(&r, s)?.map_or(r, relations::truth_node)),
			_ => Ok(r),
		}
	}

	/// `deSolve(y'=f(x)*g(y),x,y)` in the forms TI gives (oracle X), with F=∫f dx: `y^2=2*F+c` when g is 1/y,
	/// `y=(3*F+c)^(1/3)` when g is 1/y², `y=−1/(F+c)` when g is y², `y=ℯ^x/(ℯ^x+c)` for y'=y*(1−y), and
	/// `G=F+c` with G=∫dy/g when G is tan(y), sin(y), ℯ^y or a polynomial of two terms or more. `None`: another
	/// form, left to the engine (g=y, for one, which it answers as TI does).
	fn separable(&mut self, args: &[MathNode], s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
		let [
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			},
			x @ MathNode::Symbol(xv),
			y @ MathNode::Symbol(yv),
		] = args
		else {
			return Ok(None);
		};
		if !matches!(lhs.as_ref(), MathNode::Symbol(p) if name_key(p) == format!("{}'", name_key(yv)))
			|| self.find(xv).is_some()
			|| self.find(yv).is_some()
		{
			return Ok(None);
		}
		let (xk, yk) = (name_key(xv), name_key(yv));
		let is_y = |n: &MathNode| matches!(n, MathNode::Symbol(v) if name_key(v) == yk);
		let mut factors = Vec::new();
		quotient_factors(rhs, false, &mut factors);
		// ℯ^(x+y) is ℯ^x*ℯ^y.
		let e = MathNode::Constant(Constant::E);
		let factors = factors.into_iter().flat_map(|(below, factor)| match factor {
			MathNode::Binary {
				op: BinaryOp::Pow,
				lhs,
				rhs,
			} if *lhs == e => {
				let mut terms = Vec::new();
				signed_terms(&rhs, false, &mut terms);
				terms
					.into_iter()
					.map(|(neg, t)| (below != neg, MathNode::binary(BinaryOp::Pow, e.clone(), t)))
					.collect()
			}
			factor => vec![(below, factor)],
		});
		let (mut f, mut g) = (Vec::new(), Vec::new());
		for (below, factor) in factors {
			let names = free_names(&factor);
			match (names.contains(&xk), names.contains(&yk)) {
				(true, true) => return Ok(None),
				(_, true) => g.push((below, factor)),
				_ => f.push((below, factor)),
			}
		}
		// The power of y in g, when g is one.
		let power = g
			.iter()
			.map(|(below, factor)| {
				let k = match factor {
					n if is_y(n) => 1,
					MathNode::Binary {
						op: BinaryOp::Pow,
						lhs,
						rhs,
					} if is_y(lhs) => match rhs.as_ref() {
						MathNode::Number(nspire_math::Number::Integer(k)) => k.to_string().parse::<i64>().ok()?,
						_ => return None,
					},
					_ => return None,
				};
				Some(if *below { -k } else { k })
			})
			.sum::<Option<i64>>();
		let logistic = f.is_empty()
			&& matches!(g.as_slice(), [(false, a), (false, b)] if is_y(a) && matches!(b,
				MathNode::Binary { op: BinaryOp::Sub, lhs, rhs }
					if **lhs == MathNode::int(1) && is_y(rhs)));
		let quotient = |items: &[(bool, MathNode)], flip: bool| {
			let product = |below: bool| {
				items
					.iter()
					.filter(|(b, _)| *b == below)
					.map(|(_, n)| n.clone())
					.reduce(|a, b| MathNode::binary(BinaryOp::Mul, a, b))
			};
			let top = product(flip).unwrap_or(MathNode::int(1));
			match product(!flip) {
				Some(bottom) => MathNode::binary(BinaryOp::Div, top, bottom),
				None => top,
			}
		};
		// An antiderivative, or `None` when the engine has none or fails (Break and the time limit stop deSolve).
		let integral = |me: &mut Self, f: MathNode, v: &MathNode| -> Result<Option<MathNode>, CasError> {
			match me.symbolic(&MathNode::call(nspire_math::INTEGRAL, vec![f, v.clone()]), s) {
				Ok(r) => Ok((!mentions_call(&r, nspire_math::INTEGRAL)).then_some(r)),
				// Break, and the time limit (code 180 too).
				Err(e) if e.code() == 180 => Err(e),
				Err(_) => Ok(None),
			}
		};
		let c = MathNode::Symbol(format!("{}{}0", nspire_math::chars::ARB_REAL, crate::giac::back::FRESH));
		// TI writes c first when F starts with a minus sign: y^2=c7−x^2, sin(y)=c9−cos(x).
		let plus_c = |e: MathNode| match e {
			MathNode::Prefix { op: PrefixOp::Neg, arg } => MathNode::binary(BinaryOp::Sub, c.clone(), *arg),
			e => MathNode::binary(BinaryOp::Add, e, c.clone()),
		};
		let eq = |lhs: MathNode, rhs: MathNode| Some(MathNode::binary(BinaryOp::Eq, lhs, rhs));
		if logistic {
			let e = MathNode::binary(BinaryOp::Pow, MathNode::Constant(Constant::E), x.clone());
			let sum = MathNode::binary(BinaryOp::Add, e.clone(), c.clone());
			return Ok(eq(y.clone(), MathNode::binary(BinaryOp::Div, e, sum)));
		}
		if !matches!(power, None | Some(2 | -1 | -2)) {
			return Ok(None);
		}
		let Some(big_f) = integral(self, quotient(&f, false), x)? else {
			return Ok(None);
		};
		// k*F+c over one denominator: (P, q), P with its terms in TI's order.
		let over = |me: &mut Self, e: MathNode| -> Result<(MathNode, MathNode), CasError> {
			let (p, q) = match me.symbolic(&MathNode::call("comDenom", vec![e]), s)? {
				MathNode::Binary {
					op: BinaryOp::Div,
					lhs,
					rhs,
				} => (*lhs, *rhs),
				other => (other, MathNode::int(1)),
			};
			Ok((me.symbolic(&p, s)?, q))
		};
		Ok(match power {
			// −1/(F+c) as −q/P (y=−2/(x^2+2*c14)).
			Some(2) => {
				let (p, q) = over(self, MathNode::binary(BinaryOp::Add, big_f, c.clone()))?;
				eq(y.clone(), MathNode::binary(BinaryOp::Div, MathNode::negate(q), p))
			}
			Some(-1) => {
				let twice = self.symbolic(&MathNode::binary(BinaryOp::Mul, MathNode::int(2), big_f), s)?;
				eq(
					MathNode::binary(BinaryOp::Pow, y.clone(), MathNode::int(2)),
					plus_c(twice),
				)
			}
			// (P/q)^(1/3) with the denominator out of the root: q^(2/3)*P^(1/3)/q (y=2^(2/3)*(3*x^2+…)^(1/3)/2).
			Some(_) => {
				let thrice = MathNode::binary(BinaryOp::Mul, MathNode::int(3), big_f);
				let (p, q) = over(self, MathNode::binary(BinaryOp::Add, thrice, c.clone()))?;
				let thirds = |b: MathNode, k: u64| {
					MathNode::binary(
						BinaryOp::Pow,
						b,
						MathNode::binary(BinaryOp::Div, MathNode::int(k), MathNode::int(3)),
					)
				};
				let root = thirds(p, 1);
				eq(
					y.clone(),
					if q == MathNode::int(1) {
						root
					} else {
						let top = MathNode::binary(BinaryOp::Mul, thirds(q.clone(), 2), root);
						MathNode::binary(BinaryOp::Div, top, q)
					},
				)
			}
			None => {
				let Some(big_g) = integral(self, quotient(&g, true), y)? else {
					return Ok(None);
				};
				let mut terms = Vec::new();
				signed_terms(&big_g, false, &mut terms);
				let unsigned = |n: &MathNode| match n {
					MathNode::Prefix { op: PrefixOp::Neg, arg } => arg.as_ref().clone(),
					n => n.clone(),
				};
				let kept = match &unsigned(&big_g) {
					MathNode::Call { name, args } => {
						["tan", "sin"].contains(&name.as_str()) && matches!(args.as_slice(), [a] if is_y(a))
					}
					MathNode::Binary {
						op: BinaryOp::Pow,
						lhs,
						rhs,
					} => **lhs == MathNode::Constant(Constant::E) && is_y(&unsigned(rhs)),
					_ => terms.len() > 1 && is_polynomial(&big_g, yv),
				};
				kept.then(|| MathNode::binary(BinaryOp::Eq, big_g, plus_c(big_f)))
			}
		})
	}

	/// `∫(f,x)`. TI has no erf, Si or Ei: a term without an elementary antiderivative keeps its ∫, its constant
	/// factors outside (oracle W: ∫(b*e^(−x^2)+a/(x^2+a^2),x) is b*∫(e^(−x^2),x)+tan⁻¹(x/a)).
	fn integral_terms(
		&mut self,
		f: &MathNode,
		x: &MathNode,
		v: &str,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		// The engine's own name for ∫ does not come back here.
		let whole = self.symbolic(&MathNode::call("integral", vec![f.clone(), x.clone()]), s);
		// The engine writes t^t as ℯ^(t*ln(t)) in an integral that stays open.
		let powers = calculus::holds(f, &|c| integrals::own_power(c, v));
		let open = |r: &MathNode| {
			powers
				&& calculus::holds(
					r,
					&|c| matches!(c, MathNode::Call { name, .. } if calculus::is_integral(name)),
				)
		};
		match &whole {
			Ok(r) if !mentions_call(r, "erf") && !mentions_call(r, "erfc") && !open(r) => return whole,
			Err(CasError::Unsupported(what)) if what.starts_with("engine result") => {}
			Ok(_) => {}
			Err(_) => return whole,
		}
		let mut terms = Vec::new();
		signed_terms(f, false, &mut terms);
		if let [(false, MathNode::Prefix { op: PrefixOp::Neg, arg })] = terms.as_slice() {
			return Ok(MathNode::negate(self.integral_terms(arg, x, v, s)?));
		}
		if let [(false, term)] = terms.as_slice() {
			let mut factors = Vec::new();
			flatten_op(term, BinaryOp::Mul, &mut factors);
			let key = name_key(v);
			let (inner, outer): (Vec<MathNode>, Vec<MathNode>) =
				factors.into_iter().partition(|c| free_names(c).contains(&key));
			let product = |items: Vec<MathNode>| items.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Mul, a, b));
			let kept = MathNode::call(
				nspire_math::INTEGRAL,
				vec![product(inner).unwrap_or(MathNode::int(1)), x.clone()],
			);
			return Ok(match product(outer) {
				Some(c) => MathNode::binary(BinaryOp::Mul, c, kept),
				None => kept,
			});
		}
		let mut sum: Option<MathNode> = None;
		for (neg, term) in terms {
			let part = self.symbolic(&MathNode::call(nspire_math::INTEGRAL, vec![term, x.clone()]), s)?;
			sum = Some(match sum {
				None if neg => MathNode::negate(part),
				None => part,
				Some(acc) => MathNode::binary(if neg { BinaryOp::Sub } else { BinaryOp::Add }, acc, part),
			});
		}
		sum.ok_or_else(|| CasError::ti(40))
	}

	/// `v|conds` for each relation under the `and` and `or` of `v`; `true` and `false` drop out as in TI. A
	/// condition that fails comes first: x=√(b) and b≥0|b=−4 is false, not Non-real.
	fn substitute_relations(
		&mut self,
		v: &MathNode,
		conds: &MathNode,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let MathNode::Binary {
			op: op @ (BinaryOp::And | BinaryOp::Or),
			lhs,
			rhs,
		} = v
		else {
			let r = self.expression(&MathNode::binary(BinaryOp::With, v.clone(), conds.clone()), s)?;
			return Ok(settled(r, s));
		};
		let (unit, zero) = match op {
			BinaryOp::And => (Constant::True, Constant::False),
			_ => (Constant::False, Constant::True),
		};
		let b = self.substitute_relations(rhs, conds, s)?;
		if b == MathNode::Constant(zero) {
			return Ok(b);
		}
		let a = self.substitute_relations(lhs, conds, s)?;
		Ok(match (&a, &b) {
			(MathNode::Constant(c), _) if *c == zero => a,
			(MathNode::Constant(c), _) if *c == unit => b,
			(_, MathNode::Constant(c)) if *c == unit => a,
			_ => MathNode::binary(*op, a, b),
		})
	}

	/// The condition TI puts on the real roots of `x^n=R` (n even, a name in R, the equation as written): `R≥0`
	/// without a positive number factor (oracle T, W: zeros(x^2-4*a,x) asks a≥0, solve(a*x^2=1,x) 1/a≥0).
	fn even_power_condition(&mut self, eq: &MathNode, x: &str, s: &DisplaySettings) -> Option<MathNode> {
		let f = match eq {
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			} => MathNode::binary(BinaryOp::Sub, lhs.as_ref().clone(), rhs.as_ref().clone()),
			MathNode::Binary { op, .. } if is_relation(*op) || matches!(op, BinaryOp::Ne) => return None,
			other => other.clone(),
		};
		if !is_polynomial(&f, x) || free_names(&f).len() < 2 {
			return None;
		}
		let (fx, xv) = (Translator::new(s).expr(&f).ok()?, mangle(x));
		let (lead, zero) = (format!("lcoeff({fx},{xv})"), format!("subst({fx},{xv}=0)"));
		let code =
			format!("[degree({fx},{xv}),normal({fx}-{lead}*{xv}^degree({fx},{xv})-{zero}),normal(-{zero}/{lead})]");
		let tree = self.giac(&code, s).ok()?;
		let back = Back {
			settings: s,
			flat_is_vector: false,
			keep_ln: false,
			keep_order: false,
		};
		let MathNode::List(parts) = back.node(&tree).ok()? else {
			return None;
		};
		let [MathNode::Number(nspire_math::Number::Integer(n)), rest, r] = parts.as_slice() else {
			return None;
		};
		let even_power = matches!(r, MathNode::Binary { op: BinaryOp::Pow, rhs, .. }
			if matches!(rhs.as_ref(), MathNode::Number(nspire_math::Number::Integer(k)) if !k.bit(0)));
		if n.bit(0) || *n < 2u32.into() || *rest != MathNode::int(0) || free_names(r).is_empty() || even_power {
			return None;
		}
		let r = match r {
			MathNode::Binary {
				op: BinaryOp::Mul,
				lhs,
				rhs,
			} if matches!(lhs.as_ref(), MathNode::Number(_)) => rhs.as_ref().clone(),
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} if matches!(rhs.as_ref(), MathNode::Number(_)) => lhs.as_ref().clone(),
			other => other.clone(),
		};
		Some(MathNode::binary(BinaryOp::Ge, r, MathNode::int(0)))
	}

	/// Number Giac's fresh arbitrary constants after the ones this problem has shown.
	fn number_constants(&mut self, n: MathNode) -> MathNode {
		let mut fresh: Vec<String> = Vec::new();
		visit(&n, &mut |c| {
			if let MathNode::Symbol(s) = c
				&& s.chars().nth(1) == Some(crate::giac::back::FRESH)
				&& !fresh.contains(s)
			{
				fresh.push(s.clone());
			}
		});
		fresh.sort_by_key(|s| {
			s[s.find(crate::giac::back::FRESH).map_or(0, |k| k + 1)..]
				.parse::<u32>()
				.unwrap_or(0)
		});
		let mut n = n;
		for old in fresh {
			let kind = old.chars().next().unwrap_or('c');
			let counter = if kind == nspire_math::chars::ARB_INT {
				&mut self.constants.1
			} else {
				&mut self.constants.0
			};
			*counter += 1;
			n = substitute(&n, &old, &MathNode::Symbol(format!("{kind}{counter}")));
		}
		n
	}

	/// Tells the engine the inequalities of `conds`, with each name in `assumed`. Gives the equations.
	fn assume(
		&mut self,
		conds: &[&MathNode],
		lettered: bool,
		assumed: &mut Vec<String>,
		s: &DisplaySettings,
	) -> Result<Vec<MathNode>, CasError> {
		let mut eqs = Vec::new();
		let mut t = Translator::new(s);
		for c in conds {
			match c {
				MathNode::Binary { op: BinaryOp::Eq, .. } => eqs.push((*c).clone()),
				MathNode::Binary {
					op: BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge,
					lhs,
					rhs,
				} => {
					let var = match (lhs.as_ref(), rhs.as_ref()) {
						(MathNode::Symbol(v), _) | (_, MathNode::Symbol(v)) => mangle(v),
						_ => return Err(CasError::ti(200)),
					};
					let again = assumed.contains(&var);
					// Between two bounds the engine loses the x=√(a) of x^2=a.
					if again && lettered {
						continue;
					}
					let verb = if again { "additionally" } else { "assume" };
					self.giac(&format!("{verb}({})", t.expr(c)?), s)?;
					self.assumed.push(var.clone());
					assumed.push(var);
				}
				MathNode::Binary { op: BinaryOp::Ne, .. } => {}
				_ => return Err(CasError::ti(200)),
			}
		}
		Ok(eqs)
	}

	/// Takes assumptions back.
	fn forget(&mut self, assumed: &[String]) {
		for v in assumed {
			let _ = self.raw(&format!("purge({v})"));
		}
		self.assumed.retain(|v| !assumed.contains(v));
	}

	/// `expr|conditions` with inequalities: they become Giac assumptions while `expr` is evaluated, and
	/// solutions that violate them (or a `≠`) are dropped, as TI does.
	fn constrained(&mut self, body: &MathNode, conds: &[&MathNode], s: &DisplaySettings) -> Result<MathNode, CasError> {
		// fMax and fMin look between the bounds.
		if let MathNode::Call { name, args } = body
			&& ["fmax", "fmin"].contains(&name.to_lowercase().as_str())
			&& let [eq, MathNode::Symbol(x)] = args.as_slice()
		{
			let (lo, hi) = bounds_of(conds, x);
			if lo.is_some() || hi.is_some() {
				let far = MathNode::Constant(Constant::Infinity);
				let lo = lo.unwrap_or_else(|| MathNode::negate(far.clone()));
				let call = MathNode::call(
					name,
					vec![eq.clone(), MathNode::Symbol(x.clone()), lo, hi.unwrap_or(far)],
				);
				return self.expression(&call, s);
			}
		}
		// Nothing is above 1 and below −1.
		let all = conds.iter().map(|c| (*c).clone());
		let all = all.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
		if all.map(merge_bounds) == Some(MathNode::Constant(Constant::False)) {
			match top_call(body).as_deref() {
				Some("solve" | "csolve") => return Ok(MathNode::Constant(Constant::False)),
				Some("zeros" | "czeros") => return Ok(MathNode::List(Vec::new())),
				_ => {}
			}
		}
		// series and dominantTerm with x>a (or x<a) at the point a take that side.
		if let MathNode::Call { name, args } = body
			&& let Some(MathNode::Symbol(x)) = args.get(1)
		{
			let lower = name.to_lowercase();
			let at = match lower.as_str() {
				"series" | "taylor" if (3..=4).contains(&args.len()) => args.get(3),
				"dominantterm" if (2..=3).contains(&args.len()) => args.get(2),
				_ => None,
			}
			.cloned();
			let point = at.clone().unwrap_or(MathNode::int(0));
			let side = conds.iter().find_map(|c| match c {
				MathNode::Binary { op, lhs, rhs }
					if matches!(lhs.as_ref(), MathNode::Symbol(v) if v.eq_ignore_ascii_case(x)) && **rhs == point =>
				{
					match op {
						BinaryOp::Gt | BinaryOp::Ge => Some(1),
						BinaryOp::Lt | BinaryOp::Le => Some(-1),
						_ => None,
					}
				}
				_ => None,
			});
			if let Some(dir) = side
				&& matches!(lower.as_str(), "series" | "taylor" | "dominantterm")
			{
				if lower == "dominantterm" {
					return self.dominant_term(&args[0], &args[1], Some(&point), dir, s);
				}
				let Some(three) = args.get(..3) else {
					return Err(CasError::ti(930));
				};
				let mut a = three.to_vec();
				let d = MathNode::int(1);
				a.extend([point, if dir > 0 { d } else { MathNode::negate(d) }]);
				return self.symbolic(&MathNode::call(name, a), s);
			}
		}
		let lettered = matches!(body, MathNode::Call { name, args } if args.len() == 2
			&& ["solve", "zeros", "csolve", "czeros"].contains(&name.to_lowercase().as_str())
			&& free_names(&self.with_definitions(&args[0], calculus::DEPTH)).iter().any(|v| !free_names(&args[1]).contains(v)));
		let mut assumed: Vec<String> = Vec::new();
		let eqs = self.assume(conds, lettered, &mut assumed, s);
		assumed.sort();
		assumed.dedup();
		if eqs.is_err() {
			self.forget(&assumed);
		}
		let eqs = eqs?;
		let inner = match eqs.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) {
			Some(e) => MathNode::binary(BinaryOp::With, body.clone(), e),
			None => body.clone(),
		};
		let range = search::range_of(body, conds, self.range, s);
		let wide = std::mem::replace(&mut self.range, range);
		let all = conds.iter().map(|c| (*c).clone()).collect();
		let outer = std::mem::replace(&mut self.bounds, all);
		let result = self.symbolic(&inner, s);
		(self.range, self.bounds) = (wide, outer);
		let result = result.map(|r| {
			let conds = conds.iter().map(|c| (*c).clone());
			let conds = conds.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
			// solve(x=x,x)|x>0: the condition is all that is left.
			if r == MathNode::Constant(Constant::True) && top_call(body).as_deref() == Some("solve") {
				return conds.map_or(r, |c| ascending_conditions(name_first(&merge_bounds(c))));
			}
			if search::is_open(body, &r) {
				return periodic::unsolved(
					&conds.map_or(body.clone(), |c| MathNode::binary(BinaryOp::With, body.clone(), c)),
				);
			}
			match conds {
				Some(c) => search::with_bounds_where_open(body, r, &c),
				None => r,
			}
		});
		self.forget(&assumed);
		let result = conds.iter().fold(result?, |n, c| match c {
			MathNode::Binary {
				op: BinaryOp::Ne,
				lhs,
				rhs,
			} => without_point(&n, lhs, rhs, false),
			_ => n,
		});
		let result = self.filter_solutions(result, body, conds, s);
		// Between bounds the engine keeps x=1 of y=√(2*x-1) and y=x^2, and loses the decimal x beside it.
		if self.lacks_solutions(body, &result, conds, s) {
			let whole = self.symbolic(body, s)?;
			let all = conds.iter().map(|c| (*c).clone());
			let all = all.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
			return Ok(match all {
				Some(all) if search::is_open(body, &whole) => {
					periodic::unsolved(&MathNode::binary(BinaryOp::With, body.clone(), all))
				}
				_ => self.filter_solutions(whole, body, conds, s),
			});
		}
		let Some(k) = self.other_end(body, &result, conds, s) else {
			return Ok(result);
		};
		let mut rest = conds.to_vec();
		rest.remove(k);
		let r = if rest.is_empty() {
			self.symbolic(body, s)?
		} else {
			self.constrained(body, &rest, s)?
		};
		// The points of an answer have to meet the bound all the same.
		Ok(self.filter_solutions(r, body, conds, s))
	}

	/// `dominantTerm(f,x[,a])`: the leading term of Giac's series at `a` (its terms come in ascending order), with
	/// more terms asked for until one is not the remainder; TI's unevaluated form when there is none.
	fn dominant_term(
		&mut self,
		f: &MathNode,
		x: &MathNode,
		point: Option<&MathNode>,
		dir: i32,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let a = point.cloned().unwrap_or(MathNode::int(0));
		let names = free_names(x);
		// TI keeps the logarithm of the term whole: ln(2*x), not ln(x)+ln(2).
		if let MathNode::Call { name, args } = f
			&& name.eq_ignore_ascii_case("ln")
			&& let [u] = args.as_slice()
			&& free_names(u).iter().any(|v| names.contains(v))
		{
			let term = self.dominant_term(u, x, point, dir, s)?;
			let open = matches!(&term, MathNode::Call { name, .. } if name == "dominantTerm");
			if free_names(&term).iter().any(|v| names.contains(v)) && !open {
				return Ok(MathNode::call("ln", vec![term]));
			}
			if !open && term != MathNode::int(1) && term != MathNode::Constant(Constant::Undef) {
				return self.symbolic(&MathNode::call("ln", vec![term]), s);
			}
		}
		// The series is taken at 0, where each of its terms is one term of the sum.
		let far = match &a {
			MathNode::Constant(Constant::Infinity) => 1,
			MathNode::Prefix { op: PrefixOp::Neg, arg } if **arg == MathNode::Constant(Constant::Infinity) => -1,
			_ => 0,
		};
		let mut t = Translator::new(s);
		let (fx, xv, av) = (t.expr(f)?, t.expr(x)?, t.expr(&a)?);
		let (fx, dir) = match far {
			0 if a == MathNode::int(0) => (fx, dir),
			0 => (format!("subst({fx},{xv}={xv}+({av}))"), dir),
			far => (format!("subst({fx},{xv}=1/{xv})"), far),
		};
		let from_zero = |term: &MathNode| {
			let there = match far {
				0 if a == MathNode::int(0) => return term.clone(),
				0 => MathNode::binary(BinaryOp::Sub, x.clone(), a.clone()),
				_ => MathNode::binary(BinaryOp::Div, MathNode::int(1), x.clone()),
			};
			names.iter().fold(term.clone(), |t, v| substitute(&t, v, &there))
		};
		let back = Back {
			settings: s,
			flat_is_vector: false,
			keep_ln: false,
			keep_order: false,
		};
		let leading = |me: &mut Self, dir: i32| -> Result<Option<MathNode>, CasError> {
			let side = if dir == 0 { String::new() } else { format!(",{dir}") };
			for k in [2, 4, 8, 12] {
				let Ok(tree) = me.giac(&format!("series({fx},{xv}=0,{k}{side})"), s) else {
					break;
				};
				let mut terms = Vec::new();
				match &tree {
					Tree::Op(op, args) if op == "+" => terms.extend(args.iter()),
					other => terms.push(other),
				}
				terms.retain(|t| !tree_mentions(t, "order_size"));
				if let Some(first) = terms.first() {
					let node = |t: &Tree| back.node(&Tree::Op("+".into(), vec![t.clone()]));
					let first = node(first)?;
					// ln(x)+ln(2) and a+b are one term.
					let mut all = vec![first.clone()];
					for t in &terms[1..] {
						all.extend(Some(node(t)?).filter(|t| same_power(&first, t, x)));
					}
					let sum = all.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Add, a, b));
					return Ok(sum);
				}
			}
			Ok(None)
		};
		if let Some(term) = leading(self, dir)? {
			let term = from_zero(&term);
			// 1/(1/x)^3 is x^3.
			let plain = !calculus::holds(&term, &|c| matches!(c, MathNode::Call { .. }));
			return match far {
				0 => Ok(term),
				_ if plain => self.symbolic(&MathNode::call("comDenom", vec![term]), s),
				_ => self.symbolic(&term, s),
			};
		}
		// Two sides with opposite constants: TI writes c*sign(x-a).
		if dir == 0
			&& let (Some(right), Some(left)) = (leading(self, 1)?, leading(self, -1)?)
			&& free_names(&right).is_empty()
		{
			let mut approx = *s;
			approx.calculation = CalculationMode::Approximate;
			let value = |n: &MathNode| match evaluate(n, &nspire_math::eval::NoEnvironment, &approx) {
				Ok(Value::Number(v)) => Some(v.to_f64()).filter(|v| v.is_finite()),
				_ => None,
			};
			if let (Some(r), Some(l)) = (value(&right), value(&left))
				&& r != 0.0
				&& (r + l).abs() <= 1e-12 * r.abs()
			{
				let arg = if a == MathNode::int(0) {
					x.clone()
				} else {
					MathNode::binary(BinaryOp::Sub, x.clone(), a.clone())
				};
				let sign = MathNode::call("sign", vec![arg]);
				return Ok(match right {
					MathNode::Binary {
						op: BinaryOp::Div,
						lhs,
						rhs,
					} => MathNode::binary(BinaryOp::Div, MathNode::binary(BinaryOp::Mul, *lhs, sign), *rhs),
					other => MathNode::binary(BinaryOp::Mul, other, sign),
				});
			}
		}
		Ok(MathNode::call("dominantTerm", vec![f.clone(), x.clone(), a]))
	}

	/// Whether `f` of `series(f,x,n,a)` has no series: ℯ^(1/x), sin(1/x) and abs(x) at 0.
	fn essential(&mut self, args: &[MathNode], s: &DisplaySettings) -> bool {
		let MathNode::Symbol(x) = &args[1] else { return false };
		let at = args.get(3).cloned().unwrap_or(MathNode::int(0));
		if free_names(&at).contains(&name_key(x))
			|| calculus::holds(&at, &|c| *c == MathNode::Constant(Constant::Infinity))
		{
			return false;
		}
		// From one side abs(x), sign(x) and tan⁻¹(1/x) have a series.
		let one_sided = args.len() == 5;
		let (mut inner, mut corners) = (Vec::new(), Vec::new());
		visit(&args[0], &mut |c| match c {
			MathNode::Binary {
				op: BinaryOp::Pow, rhs, ..
			} => inner.push(rhs.as_ref().clone()),
			MathNode::Call { name, args } if args.len() == 1 => {
				let name = name.to_lowercase();
				corners.extend((!one_sided && ["abs", "sign"].contains(&name.as_str())).then(|| args[0].clone()));
				if ["sin", "cos", "tan", "sinh", "cosh", "tanh", "exp"].contains(&name.as_str())
					|| !one_sided && name == "tan\u{F005}"
				{
					inner.push(args[0].clone());
				}
			}
			_ => {}
		});
		let endless = |c: &MathNode| matches!(c, MathNode::Constant(Constant::Infinity | Constant::Undef));
		inner.retain(|u| {
			free_names(u).contains(&name_key(x))
				&& calculus::holds(
					u,
					&|c| matches!(c, MathNode::Binary { op, .. } if matches!(op, BinaryOp::Div | BinaryOp::Pow)),
				)
		});
		corners.retain(|u| free_names(u).contains(&name_key(x)));
		let mut limit = |u: MathNode| {
			let limit = MathNode::call("limit", vec![u, args[1].clone(), at.clone()]);
			self.symbolic(&limit, s)
		};
		inner
			.into_iter()
			.any(|u| limit(u).is_ok_and(|v| calculus::holds(&v, &endless)))
			|| corners
				.into_iter()
				.any(|u| limit(u).is_ok_and(|v| v == MathNode::int(0)))
	}

	/// Whether the plain expression `entry` has no value at some place where its answer has one, as TI warns:
	/// ln(x)-ln(x) is 0. Only an answer that asks nothing of its names counts, and only a proved place.
	fn widens_domain(&self, entry: &MathNode, answer: &MathNode, s: &DisplaySettings) -> bool {
		const PLACES: [f64; 14] = [
			-1e6, -900.0, -40.3, -7.3, -2.6, -0.6, -0.2, 0.3, 0.7, 1.6, 8.1, 60.7, 1100.0, 1e6,
		];
		let mut plain = true;
		visit(entry, &mut |n| {
			use BinaryOp::{Add, Div, Mul, Pow, Sub};
			plain &= match n {
				MathNode::Number(_) | MathNode::Constant(_) => true,
				MathNode::Symbol(x) => !x.eq_ignore_ascii_case("ans"),
				MathNode::Prefix { op, .. } => *op == PrefixOp::Neg,
				MathNode::Binary { op, .. } => matches!(op, Add | Sub | Mul | Div | Pow),
				MathNode::Call { name, args } => {
					let one = ["ln", "√", "sqrt", "abs", "sin", "cos", "tan", "exp"];
					let name = name.to_lowercase();
					args.len() == 1 && one.contains(&name.as_str()) || ["log", "root"].contains(&name.as_str())
				}
				_ => false,
			}
		});
		if !plain || has_imaginary(answer) {
			return false;
		}
		let open = |g: &MathNode| -> Vec<String> {
			let names = free_names(g).into_iter();
			names.filter(|k| self.find(k).is_none()).collect()
		};
		let asked = |n: &MathNode| {
			let (mut nonzero, mut signs) = (Vec::new(), Vec::new());
			visit(n, &mut |c| domain_conditions(c, &mut nonzero, &mut signs));
			nonzero.retain(|g| !open(g).is_empty());
			signs.retain(|(g, _)| s.complex == ComplexFormat::Real && !open(g).is_empty());
			(nonzero, signs)
		};
		let (nonzero, signs) = asked(entry);
		if nonzero.is_empty() && signs.is_empty() || asked(answer) != (Vec::new(), Vec::new()) {
			return false;
		}
		let mut approx = *s;
		approx.calculation = CalculationMode::Approximate;
		let env = self.env();
		let values = |g: &MathNode| -> Vec<f64> {
			let names = open(g);
			let at = |i: usize| {
				let names = names.iter().enumerate();
				let g = names.fold(g.clone(), |g, (k, name)| {
					substitute(&g, name, &commands::float(PLACES[(i * (2 * k + 1) + k) % PLACES.len()]))
				});
				match evaluate(&g, &env, &approx) {
					Ok(Value::Number(v)) => Some(v.to_f64()),
					_ => None,
				}
			};
			(0..PLACES.len()).filter_map(at).collect()
		};
		// A denominator with both signs is 0 somewhere between.
		nonzero.iter().any(|g| {
			let v = values(match g {
				MathNode::Binary {
					op: BinaryOp::Pow, lhs, ..
				} => lhs,
				g => g,
			});
			v.iter().any(|v| *v < 0.0) && v.iter().any(|v| *v > 0.0)
		}) || signs.iter().any(|(g, _)| values(g).iter().any(|v| *v < 0.0))
	}

	/// `domain(f,x)` from what `f` asks of `x` as written (Giac's own domain fails in TI mode): denominators not 0,
	/// even roots and logarithms of nonnegative or positive arguments. TI writes a one-sided bound with ∞
	/// (`0≤x<∞`), excluded numbers as `x≠a and …`, one excluded expression as two intervals.
	fn domain(&mut self, f: &MathNode, x: &str, s: &DisplaySettings) -> Result<MathNode, CasError> {
		// No interval says where a factorial has a value, and the cases of a condition have a domain each.
		let has_x = |n: &MathNode| free_names(n).contains(&name_key(x));
		let mut open = false;
		visit(f, &mut |c| {
			open |= match c {
				MathNode::Postfix {
					op: PostfixOp::Factorial,
					arg,
				} => has_x(arg),
				MathNode::Call { name, .. } => {
					["when", "piecewise"].contains(&name.to_lowercase().as_str()) && has_x(c)
				}
				_ => false,
			}
		});
		if open {
			return Ok(MathNode::call("domain", vec![f.clone(), MathNode::sym(x)]));
		}
		let (mut nonzero, mut signs) = (Vec::new(), Vec::new());
		visit(f, &mut |c| domain_conditions(c, &mut nonzero, &mut signs));
		// A condition on other names stands behind the interval: −∞<x<∞ and a≥0.
		let mut others = Vec::new();
		nonzero.retain(|g| {
			let own = has_x(g);
			if !own && !free_names(g).is_empty() {
				others.push(MathNode::binary(BinaryOp::Ne, g.clone(), MathNode::int(0)));
			}
			own
		});
		signs.retain(|(g, strict)| {
			let own = has_x(g) || free_names(g).is_empty();
			if !own {
				let op = if *strict { BinaryOp::Gt } else { BinaryOp::Ge };
				others.push(MathNode::binary(op, g.clone(), MathNode::int(0)));
			}
			own
		});
		others.dedup();
		let (var, zero, infinity) = (
			MathNode::Symbol(x.to_owned()),
			MathNode::int(0),
			MathNode::Constant(Constant::Infinity),
		);
		let solve = |me: &mut Self, rel: MathNode| me.symbolic(&MathNode::call("solve", vec![rel, var.clone()]), s);
		let mut parts = Vec::new();
		let mut excluded: Vec<MathNode> = Vec::new();
		for (g, strict) in signs {
			let op = if strict { BinaryOp::Gt } else { BinaryOp::Ge };
			match solve(self, MathNode::binary(op, g, zero.clone()))? {
				MathNode::Constant(Constant::True) => {}
				MathNode::Constant(Constant::False) => return Ok(MathNode::Constant(Constant::False)),
				// x<a or x>a is one excluded point (ln(x^2): x≠0).
				MathNode::Binary {
					op: BinaryOp::Or,
					lhs,
					rhs,
				} if matches!((lhs.as_ref(), rhs.as_ref()),
					(MathNode::Binary { op: BinaryOp::Lt, lhs: v, rhs: a }, MathNode::Binary { op: BinaryOp::Gt, lhs: w, rhs: b })
					if v == w && a == b && matches!(v.as_ref(), MathNode::Symbol(_))) =>
				{
					let MathNode::Binary { rhs: a, .. } = *lhs else {
						continue;
					};
					excluded.push(*a);
				}
				other => parts.push(other),
			}
		}
		for g in nonzero {
			let mut alts = Vec::new();
			split_or(
				&solve(self, MathNode::binary(BinaryOp::Eq, g, zero.clone()))?,
				&mut alts,
			);
			for a in alts {
				if let MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} = a
					&& matches!(lhs.as_ref(), MathNode::Symbol(v) if v.eq_ignore_ascii_case(x))
					&& !excluded.contains(&rhs)
				{
					excluded.push(*rhs);
				}
			}
		}
		// A point the bounds already leave out is not written again; one on a closed bound makes it open.
		excluded.retain(|a| {
			let mut hit = false;
			for p in parts.iter_mut() {
				*p = open_bound(p, x, a, &mut hit);
			}
			!hit
		});
		let env = self.env();
		excluded.retain(|a| {
			!parts
				.iter()
				.any(|p| matches!(evaluate(&substitute(p, x, a), &env, s), Ok(Value::Bool(false))))
		});
		let mut approx = *s;
		approx.calculation = CalculationMode::Approximate;
		let value = |a: &MathNode| match evaluate(a, &nspire_math::eval::NoEnvironment, &approx) {
			Ok(Value::Number(v)) => Some(v.to_f64()).filter(|v| v.is_finite()),
			_ => None,
		};
		// TI writes π/2+n1*π (tan) as (2*n1-1)*π/2.
		for a in excluded.iter_mut() {
			let mut ints = Vec::new();
			visit(a, &mut |c| {
				if let MathNode::Symbol(v) = c
					&& v.starts_with(nspire_math::chars::ARB_INT)
				{
					ints.push(v.clone());
				}
			});
			let half = std::f64::consts::FRAC_PI_2;
			if let [k, rest @ ..] = ints.as_slice()
				&& rest.iter().all(|r| r == k)
				&& [0u32, 1].iter().all(|&j| {
					value(&substitute(a, k, &MathNode::int(u64::from(j))))
						.is_some_and(|v| (v - half * f64::from(2 * j + 1)).abs() < 1e-9)
				}) {
				let odd = MathNode::binary(
					BinaryOp::Sub,
					MathNode::binary(BinaryOp::Mul, MathNode::int(2), MathNode::Symbol(k.clone())),
					MathNode::int(1),
				);
				*a = MathNode::binary(
					BinaryOp::Div,
					MathNode::binary(BinaryOp::Mul, odd, MathNode::Constant(Constant::Pi)),
					MathNode::int(2),
				);
			}
		}
		// An expression of arbitrary integers (π/2+n1*π) is written as x≠…, as a number is.
		let pointwise = |a: &MathNode| {
			value(a).is_some() || free_names(a).iter().all(|n| n.starts_with(nspire_math::chars::ARB_INT))
		};
		if excluded.iter().all(|a| value(a).is_some()) {
			excluded.sort_by(|a, b| value(a).unwrap_or(0.0).total_cmp(&value(b).unwrap_or(0.0)));
		}
		// One-sided bounds get their ∞ side.
		let interval = |p: MathNode| -> MathNode {
			let mut alts = Vec::new();
			split_or(&p, &mut alts);
			alts.into_iter()
				.map(|a| match a {
					MathNode::Binary { op, lhs, rhs } if matches!(lhs.as_ref(), MathNode::Symbol(_)) => match op {
						BinaryOp::Ge | BinaryOp::Gt => {
							let flip = if op == BinaryOp::Ge { BinaryOp::Le } else { BinaryOp::Lt };
							MathNode::binary(BinaryOp::Lt, MathNode::binary(flip, *rhs, *lhs), infinity.clone())
						}
						BinaryOp::Le | BinaryOp::Lt => MathNode::binary(
							op,
							MathNode::binary(BinaryOp::Lt, MathNode::negate(infinity.clone()), *lhs),
							*rhs,
						),
						_ => MathNode::Binary { op, lhs, rhs },
					},
					other => other,
				})
				.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.unwrap_or(p)
		};
		// Bounds from several conditions merge into one chain (1<x≤4).
		let mut out = Vec::new();
		if let Some(all) = parts
			.iter()
			.cloned()
			.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
		{
			flatten_op(&merge_bounds(all), BinaryOp::And, &mut out);
		}
		let intervals: Vec<MathNode> = out.into_iter().map(interval).collect();
		// TI writes the excluded points before the intervals: x≠4 and 0≤x<∞.
		let mut out = Vec::new();
		match excluded.as_slice() {
			[a] if intervals.is_empty() && !pointwise(a) => out.push(MathNode::binary(
				BinaryOp::Or,
				MathNode::binary(
					BinaryOp::Lt,
					MathNode::binary(BinaryOp::Lt, MathNode::negate(infinity.clone()), var.clone()),
					a.clone(),
				),
				MathNode::binary(
					BinaryOp::Lt,
					MathNode::binary(BinaryOp::Lt, a.clone(), var.clone()),
					infinity.clone(),
				),
			)),
			_ => out.extend(
				excluded
					.into_iter()
					.map(|a| MathNode::binary(BinaryOp::Ne, var.clone(), a)),
			),
		}
		out.extend(intervals);
		if out.is_empty() {
			out.push(MathNode::binary(
				BinaryOp::Lt,
				MathNode::binary(BinaryOp::Lt, MathNode::negate(infinity.clone()), var.clone()),
				infinity,
			));
		}
		out.extend(others);
		let whole = out.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
		whole.ok_or_else(|| CasError::ti(40))
	}

	/// `solve`, `cSolve`, `zeros`, `cZeros` with a starting guess for some variable (`{y,z=2*π}`): Giac's numeric
	/// search from the guesses (0 for the rest), shown as `y=… and z=…` or as a row `[…]`.
	fn numeric_solve(
		&mut self,
		cmd: &str,
		eqs: &MathNode,
		vars: &[MathNode],
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let mut t = Translator::new(s);
		let (mut names, mut guesses) = (Vec::new(), Vec::new());
		for v in vars {
			match v {
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} if matches!(lhs.as_ref(), MathNode::Symbol(_)) => {
					names.push(lhs.as_ref().clone());
					guesses.push(t.expr(rhs)?);
				}
				MathNode::Symbol(_) => {
					names.push(v.clone());
					guesses.push("0".into());
				}
				_ => return Err(CasError::ti(40)),
			}
		}
		let mut parts = Vec::new();
		match eqs {
			MathNode::List(items) => parts.extend(items.iter()),
			other => split_and(other, &mut parts),
		}
		let parts = parts.into_iter().map(|e| t.expr(e)).collect::<Result<Vec<_>, _>>()?;
		let names_code = names.iter().map(|n| t.expr(n)).collect::<Result<Vec<_>, _>>()?;
		let code = format!(
			"ts__(fsolve([{}],[{}],[{}]))",
			parts.join(","),
			names_code.join(","),
			guesses.join(",")
		);
		let back = Back {
			settings: s,
			flat_is_vector: false,
			keep_ln: false,
			keep_order: false,
		};
		let values = match back.node(&self.giac(&code, s)?)? {
			MathNode::List(items) if items.len() == names.len() => items,
			other if names.len() == 1 && !matches!(other, MathNode::List(_)) => vec![other],
			_ => {
				return Ok(if cmd.ends_with("zeros") {
					MathNode::List(Vec::new())
				} else {
					MathNode::Constant(Constant::False)
				});
			}
		};
		Ok(if cmd.ends_with("zeros") {
			MathNode::Matrix(vec![values])
		} else {
			names
				.into_iter()
				.zip(values)
				.map(|(n, v)| MathNode::binary(BinaryOp::Eq, n, v))
				.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
				.unwrap_or(MathNode::Constant(Constant::False))
		})
	}

	/// `solution` with what the bounds ask of its arbitrary real numbers.
	fn with_bounds_of_constants(&mut self, solution: MathNode, conds: &[&MathNode], s: &DisplaySettings) -> MathNode {
		let real = |v: &String| v.starts_with(nspire_math::chars::ARB_REAL);
		if !free_names(&solution).iter().any(real) {
			return solution;
		}
		let mut parts = Vec::new();
		split_and(&solution, &mut parts);
		let mut all = solution.clone();
		for c in conds {
			let there = parts.iter().fold((*c).clone(), |c, p| match p {
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} => match lhs.as_ref() {
					MathNode::Symbol(v) => substitute(&c, v, rhs),
					_ => c,
				},
				_ => c,
			});
			if free_names(&there).iter().any(real) && !parts.contains(&&there) {
				let there = self.expression(&there, s).unwrap_or(there);
				all = MathNode::binary(BinaryOp::And, all, there);
			}
		}
		all
	}

	/// Drop the alternatives `x=value` and `x=value and y=value`, and the rows of zeros(), that violate a condition.
	fn filter_solutions(
		&mut self,
		result: MathNode,
		body: &MathNode,
		conds: &[&MathNode],
		s: &DisplaySettings,
	) -> MathNode {
		let holds = |me: &mut Self, at: &[(&str, &MathNode)]| -> bool {
			conds.iter().all(|c| {
				let sub = at.iter().fold((*c).clone(), |c, (x, v)| substitute(&c, x, v));
				let decided = evaluate(&sub, &me.env(), s);
				match decided {
					Ok(v) => v != Value::Bool(false),
					// √(2)≠√(2)
					Err(_) if free_names(&sub).is_empty() => {
						me.expression(&sub, s) != Ok(MathNode::Constant(Constant::False))
					}
					Err(_) => true,
				}
			})
		};
		match result {
			MathNode::Binary {
				op: BinaryOp::Or | BinaryOp::And | BinaryOp::Eq,
				..
			} => {
				let mut alts = Vec::new();
				split_or(&result, &mut alts);
				let kept: Vec<MathNode> = alts
					.into_iter()
					.filter(|a| {
						let mut parts = Vec::new();
						split_and(a, &mut parts);
						let at: Vec<(&str, &MathNode)> = parts
							.into_iter()
							.filter_map(|p| match p {
								MathNode::Binary {
									op: BinaryOp::Eq,
									lhs,
									rhs,
								} => match lhs.as_ref() {
									MathNode::Symbol(v) => Some((v.as_str(), rhs.as_ref())),
									_ => None,
								},
								_ => None,
							})
							.collect();
						at.is_empty() || holds(self, &at)
					})
					.collect();
				// x=5-@c1 and y=@c1 with x>0: the bound is one of the constant.
				let kept = kept.into_iter().map(|a| self.with_bounds_of_constants(a, conds, s));
				let kept: Vec<MathNode> = kept.collect();
				kept.into_iter()
					.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
					.unwrap_or(MathNode::Constant(Constant::False))
			}
			MathNode::Matrix(mut rows) => {
				if let MathNode::Call { name, args } = body
					&& matches!(name.to_lowercase().as_str(), "zeros" | "czeros")
					&& let Some(MathNode::List(unknowns)) = args.get(1)
				{
					rows.retain(|row| {
						let at = unknowns.iter().zip(row).filter_map(|(x, v)| match x {
							MathNode::Symbol(x) => Some((x.as_str(), v)),
							_ => None,
						});
						holds(self, &at.collect::<Vec<_>>())
					});
					if rows.is_empty() {
						return MathNode::List(Vec::new());
					}
				}
				MathNode::Matrix(rows)
			}
			MathNode::List(mut values) => {
				if let MathNode::Call { name, args } = body
					&& matches!(name.to_lowercase().as_str(), "zeros" | "czeros")
					&& let Some(MathNode::Symbol(x)) = args.get(1)
				{
					values.retain(|v| holds(self, &[(x.as_str(), v)]));
				}
				MathNode::List(values)
			}
			other => other,
		}
	}

	/// `n` with the texts after `#` worked out, `#("a"&string(2))` as `#"a2"`; `None` when there is nothing to do.
	fn with_texts(&mut self, n: &MathNode, s: &DisplaySettings) -> Option<MathNode> {
		let mut calls = Vec::new();
		visit(n, &mut |c| {
			if let MathNode::Prefix {
				op: PrefixOp::Indirection,
				arg,
			} = c
				&& !matches!(**arg, MathNode::Str(_) | MathNode::Symbol(_))
			{
				calls.push(arg.as_ref().clone());
			}
		});
		let mut named = None;
		for call in calls {
			let mut host = EngineHost { cas: self, settings: s };
			if let Ok(Some(text @ Value::Str(_))) = commands::known(&mut host, &call) {
				let n = named.as_ref().unwrap_or(n);
				named = Some(pieces::replaced(n, &call, &text.to_node()));
			}
		}
		named
	}

	/// `Ans` → the last answer, `#"name"` → `name`.
	fn resolve(&self, n: &MathNode) -> Result<MathNode, CasError> {
		let mut needed = false;
		visit(n, &mut |c| {
			needed |= matches!(c, MathNode::Symbol(s) if s.eq_ignore_ascii_case("ans"))
				|| matches!(
					c,
					MathNode::Prefix {
						op: PrefixOp::Indirection,
						..
					}
				)
				|| matches!(c, MathNode::Binary { op, lhs, .. }
					if is_relation(*op) && matches!(lhs.as_ref(), MathNode::Binary { op: inner, .. } if is_relation(*inner)));
		});
		if !needed {
			return Ok(n.clone());
		}
		// Peel non-chained binary left spines iteratively so tall sums (up to parser MAX_HEIGHT) stay off the stack.
		let mut spine = Vec::new();
		let mut cur = n;
		while let MathNode::Binary { op, lhs, rhs } = cur
			&& !(is_relation(*op) && matches!(lhs.as_ref(), MathNode::Binary { op: inner, .. } if is_relation(*inner)))
		{
			spine.push((*op, rhs.as_ref()));
			cur = lhs;
		}
		let mut acc = match cur {
			MathNode::Symbol(s) if s.eq_ignore_ascii_case("ans") => {
				self.ans.clone().ok_or_else(|| CasError::ti(380))?
			}
			MathNode::Prefix {
				op: PrefixOp::Indirection,
				arg,
			} => match self.resolve(arg)? {
				MathNode::Str(name) => {
					let parsed = nspire_math::parse(&name).map_err(|_| CasError::ti(360))?;
					match parsed {
						MathNode::Symbol(_) => parsed,
						_ => return Err(CasError::ti(360)),
					}
				}
				MathNode::Symbol(name) => match self.find(&name) {
					Some(Definition::Value(MathNode::Str(target))) => MathNode::Symbol(target.clone()),
					_ => return Err(CasError::ti(360)),
				},
				other => match evaluate(&other, &self.env(), &DisplaySettings::default()) {
					Ok(Value::Str(name)) => match nspire_math::parse(&name) {
						Ok(sym @ MathNode::Symbol(_)) => sym,
						_ => return Err(CasError::ti(360)),
					},
					_ => return Err(CasError::ti(360)),
				},
			},
			// TI's chained comparison a<b<c is a<b and b<c.
			MathNode::Binary { op, lhs, rhs }
				if is_relation(*op)
					&& matches!(lhs.as_ref(), MathNode::Binary { op: inner, .. } if is_relation(*inner)) =>
			{
				let MathNode::Binary {
					op: inner,
					lhs: a,
					rhs: b,
				} = lhs.as_ref()
				else {
					return Err(CasError::ti(40));
				};
				let first = MathNode::binary(*inner, self.resolve(a)?, self.resolve(b)?);
				let second = MathNode::binary(*op, self.resolve(b)?, self.resolve(rhs)?);
				MathNode::binary(BinaryOp::And, first, second)
			}
			other => map_children(other, |c| self.resolve(c))?,
		};
		for (op, rhs) in spine.into_iter().rev() {
			acc = MathNode::binary(op, acc, self.resolve(rhs)?);
		}
		Ok(acc)
	}

	/// Evaluate our own commands and conversions bottom-up, leaving everything else for the fast path or Giac.
	fn pre_evaluate(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<MathNode, CasError> {
		let mut needed = false;
		visit(n, &mut |c| {
			needed |= matches!(
				c,
				MathNode::Call { .. }
					| MathNode::Matrix(_)
					| MathNode::Prefix { op: PrefixOp::Not, .. }
					| MathNode::Binary {
						op: BinaryOp::Convert | BinaryOp::And | BinaryOp::Or | BinaryOp::Xor,
						..
					}
			) || matches!(c, MathNode::Binary { op: BinaryOp::Pow, rhs, .. }
				if !matches!(rhs.as_ref(), MathNode::Number(nspire_math::Number::Integer(_))));
		});
		if !needed {
			return Ok(n.clone());
		}
		// The value first: string(x)|x=12 has two characters.
		if let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			..
		} = n
			&& self.calls_own(lhs)
		{
			return self.expression(n, s);
		}
		// Peel ordinary binary left spines iteratively so tall sums stay within the stack budget.
		let mut spine = Vec::new();
		let mut cur = n;
		while let MathNode::Binary { op, lhs, rhs } = cur
			&& !matches!(op, BinaryOp::Convert | BinaryOp::And | BinaryOp::Or | BinaryOp::Xor)
		{
			spine.push((*op, rhs.as_ref()));
			cur = lhs;
		}
		let mut acc = if let Some(branch) = self.picked(cur, s)? {
			self.pre_evaluate(&branch, s)?
		} else if let Some(v) = self.integral(cur, s)? {
			v
		} else if let Some(v) = self.counted(cur, s)? {
			v
		} else {
			let cur = self.with_parts(cur, s)?;
			if let Some(body) = self.own_body(&cur, s)? {
				self.inlined(|me| me.pre_evaluate(&body, s))?
			} else {
				let mut host = EngineHost { cas: self, settings: s };
				commands::call(&mut host, &cur)?.unwrap_or(cur)
			}
		};
		for (op, rhs) in spine.into_iter().rev() {
			acc = MathNode::binary(op, acc, self.pre_evaluate(rhs, s)?);
			// 2^M of a matrix M.
			if op == BinaryOp::Pow {
				let mut host = EngineHost { cas: self, settings: s };
				acc = commands::call(&mut host, &acc)?.unwrap_or(acc);
			}
		}
		Ok(acc)
	}

	/// `n` with the stored values of its names put in (one level).
	fn recall(&self, n: &MathNode) -> MathNode {
		match n {
			MathNode::Symbol(s) => match self.find(s) {
				Some(Definition::Value(v)) => v.clone(),
				_ => n.clone(),
			},
			other => map_children(other, |c| Ok(self.recall(c))).unwrap_or_else(|_| other.clone()),
		}
	}

	/// The deSolve calls in `n` with the stored values in their equations put in.
	fn inline_desolve(&self, n: &MathNode) -> MathNode {
		match n {
			MathNode::Call { name, args } if name.eq_ignore_ascii_case("desolve") && !args.is_empty() => {
				let mut args = args.clone();
				args[0] = self.recall(&args[0]);
				MathNode::call(name, args)
			}
			other => map_children(other, |c| Ok(self.inline_desolve(c))).unwrap_or_else(|_| other.clone()),
		}
	}

	/// `expr|v=number` in Real mode with the stored values of `expr` put in, so the translator sees a stored odd
	/// root and keeps it real (root(b,3)→r, then r|b=−8 is −2 in TI).
	fn inline_numeric_with(&self, n: &MathNode, s: &DisplaySettings) -> MathNode {
		let MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			rhs,
		} = n
		else {
			return n.clone();
		};
		let mut conds = Vec::new();
		split_and(rhs, &mut conds);
		let numeric = conds
			.iter()
			.all(|c| matches!(c, MathNode::Binary { op: BinaryOp::Eq, rhs, .. } if free_names(rhs).is_empty()));
		if s.complex != ComplexFormat::Real || !numeric {
			return n.clone();
		}
		MathNode::binary(BinaryOp::With, self.recall(lhs), rhs.as_ref().clone())
	}

	/// Stored variables that a command in `n` takes free, with their values and whether the result gets the value
	/// back. TI 6.3, after x:=3: d(), tangentLine, normalLine, the indefinite ∫, series and
	/// taylor put it back (∫(x^2,x) is 9); zeros, polyRoots, arcLen and nInt do not (zeros(x^2-4,x) is {−2,2}).
	/// dominantTerm has its own path in `symbolic` and puts it back too (TI: 3).
	fn held_variables(&self, n: &MathNode) -> Vec<(String, MathNode, bool)> {
		let mut held: Vec<(String, MathNode, bool)> = Vec::new();
		visit(n, &mut |c| {
			let MathNode::Call { name, args } = c else { return };
			let lower = name.to_lowercase();
			let derivative = lower == nspire_math::DERIVATIVE || lower == "derivative" || lower == "d";
			let line = matches!(lower.as_str(), "tangentline" | "normalline");
			let indefinite = (lower == nspire_math::INTEGRAL || lower == "integral") && args.len() == 2;
			let put_back = derivative || line || indefinite || matches!(lower.as_str(), "series" | "taylor" | "impdif");
			let free = matches!(
				lower.as_str(),
				"solve" | "csolve" | "nsolve" | "zeros" | "czeros" | "polyroots" | "cpolyroots" | "arclen" | "nint"
			);
			let vars = match args.as_slice() {
				[_, MathNode::Symbol(x), MathNode::Symbol(y), ..] if lower == "impdif" => vec![x, y],
				[_, MathNode::Symbol(v), ..] if put_back || free => vec![v],
				[
					_,
					MathNode::Binary {
						op: BinaryOp::Eq, lhs, ..
					},
				] if line => match lhs.as_ref() {
					MathNode::Symbol(v) => vec![v],
					_ => return,
				},
				_ => return,
			};
			for var in vars {
				if let Some(Definition::Value(value)) = self.find(var)
					&& !held.iter().any(|(h, ..)| name_key(h) == name_key(var))
				{
					held.push((var.clone(), value.clone(), put_back));
				}
			}
		});
		held
	}

	/// `solve(x^2=4,x)|x<−3 or x>1`, with the `or` in `conds[k]`: the solutions under each of its sides.
	#[inline(never)]
	fn solved_in_parts(
		&mut self,
		expr: &MathNode,
		conds: &[&MathNode],
		k: usize,
		s: &DisplaySettings,
	) -> Result<MathNode, CasError> {
		let under = |c: &MathNode| {
			let all = (conds.iter().enumerate()).map(|(i, one)| if i == k { c.clone() } else { (*one).clone() });
			let all = all.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b));
			MathNode::binary(BinaryOp::With, expr.clone(), all.unwrap_or(c.clone()))
		};
		let mut sides = Vec::new();
		split_or(conds[k], &mut sides);
		let (mut lists, mut found) = (false, Vec::new());
		for side in sides {
			let n = under(&side);
			let r = self.expression(&n, s)?;
			let mut more = Vec::new();
			match r {
				r if r == periodic::unsolved(&n) => return Ok(periodic::unsolved(&under(conds[k]))),
				MathNode::Constant(Constant::False) => {}
				MathNode::List(l) => {
					lists = true;
					more = l;
				}
				r => split_or(&r, &mut more),
			}
			more.retain(|a| !found.contains(a));
			found.append(&mut more);
		}
		if lists {
			let at = |n: &MathNode| self.number(n, s).unwrap_or(f64::NEG_INFINITY);
			found.sort_by(|a, b| at(a).total_cmp(&at(b)));
			return Ok(MathNode::List(found));
		}
		let all = found.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b));
		Ok(all.map_or(MathNode::Constant(Constant::False), |r| sort_solutions(r, s)))
	}

	/// `expr|x=5`: TI works out the right sides with the stored values, then they count in place of these while it
	/// works out `expr`, in the functions that it calls too: `factor(t^2-x)|x=4` is `(t-2)*(t+2)`. A value with a
	/// name in it, and one for a variable of a command (`d(…,x)|x=5`), goes into the answer instead; one with a
	/// root in a plain expression too, because the engine adds up like roots only then. None when its own
	/// substitution does all that.
	fn given(
		&mut self,
		expr: &MathNode,
		conditions: &MathNode,
		s: &DisplaySettings,
	) -> Result<Option<MathNode>, CasError> {
		// TI shows piecewise(x,x>0)|x="a" with the string in it.
		let choice = mentions_call(expr, "when") || mentions_call(expr, "piecewise");
		let own = self.own_variables(expr);
		let plain = self.is_plain(expr);
		// rref([[k,x][1,1]])|k=x has a row of zeros.
		let matrix = calculus::holds(expr, &|c| match c {
			MathNode::Symbol(v) => matches!(self.find(v), Some(Definition::Value(MathNode::Matrix(_)))),
			c => matches!(c, MathNode::Matrix(_)),
		});
		let first = |v: &str, value: &MathNode| match value {
			MathNode::List(_) | MathNode::Matrix(_) => true,
			MathNode::Str(_) => !choice,
			value if matrix && !own.contains(&v.to_lowercase()) => !free_names(value).contains(&name_key(v)),
			value => free_names(value).is_empty() && !(plain && has_root(value)) && !own.contains(&v.to_lowercase()),
		};
		let mut conds = Vec::new();
		split_and(conditions, &mut conds);
		if conds.contains(&&MathNode::Constant(Constant::False)) {
			return Ok(Some(MathNode::Constant(Constant::Undef)));
		}
		// TI leaves out a condition with `or`, unless the answer is the same for each of its values: x^2|x=−2 or x=2.
		let parts_of = |c: &MathNode| {
			let mut parts = Vec::new();
			split_or(c, &mut parts);
			parts
		};
		let few = conds.iter().map(|c| parts_of(c).len()).fold(1, usize::saturating_mul) <= 16;
		if let MathNode::Call { name, args } = expr
			&& let Some(unknown) = args.get(1).map(free_names)
			&& let Some(k) = conds.iter().position(|c| {
				matches!(c, MathNode::Binary { op: BinaryOp::Or, .. })
					&& free_names(c).iter().any(|v| unknown.contains(v))
			}) {
			let lower = name.to_lowercase();
			if few && ["solve", "csolve", "zeros", "czeros"].contains(&lower.as_str()) {
				return self.solved_in_parts(expr, &conds, k, s).map(Some);
			}
			if [
				"fmin", "fmax", "nsolve", "nfmin", "nfmax", "solve", "csolve", "zeros", "czeros",
			]
			.contains(&lower.as_str())
			{
				return Err(CasError::ti(200));
			}
		}
		if few
			&& let Some(k) = conds.iter().position(|c| {
				let parts = parts_of(c);
				let known = |c: &MathNode| {
					let mut all = Vec::new();
					split_and(c, &mut all);
					all.iter().all(|c| condition(c).is_some())
				};
				parts.len() > 1 && parts.iter().all(known)
			}) {
			let mut parts = Vec::new();
			split_or(conds[k], &mut parts);
			let mut same = None;
			for part in parts {
				let mut all = conds.clone();
				all[k] = &part;
				let all = all.into_iter().cloned();
				let Some(all) = all.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) else {
					break;
				};
				let one = match self.expression(&MathNode::binary(BinaryOp::With, expr.clone(), all), s) {
					Err(e) if e.code() == 180 => return Err(e),
					r => r.ok(),
				};
				if one.is_none() || same.as_ref().is_some_and(|known| *known != one) {
					same = None;
					break;
				}
				same = Some(one);
			}
			if let Some(Some(answer)) = same {
				return Ok(Some(answer));
			}
		}
		// Nor does one count on what solve is to find: solve(x^2=4,x)|x=2 has two answers.
		let sought = match expr {
			MathNode::Call { name, args } if ["solve", "csolve"].contains(&name.to_lowercase().as_str()) => {
				args.get(1).map(free_names).unwrap_or_default()
			}
			_ => Vec::new(),
		};
		let all = conds.len();
		conds.retain(|c| match c {
			MathNode::Constant(Constant::True) | MathNode::Binary { op: BinaryOp::Or, .. } => false,
			c => condition(c).is_none_or(|(v, _)| !sought.contains(&v.to_lowercase())),
		});
		// solve(x^2=4,x)|x>0 is about the x of solve, whatever x holds.
		let mut hidden: Vec<String> = conds
			.iter()
			.filter(|c| condition(c).is_none())
			.flat_map(|c| free_names(c))
			.collect();
		hidden.retain(|v| own.contains(v) && matches!(self.find(v), Some(Definition::Value(_))));
		let mut given: Vec<String> = conds
			.iter()
			.filter_map(|c| condition(c))
			.map(|(v, _)| v.to_lowercase())
			.collect();
		let count = given.len();
		given.sort_unstable();
		given.dedup();
		let names_given = |value: &MathNode| free_names(value).iter().any(|k| given.contains(k));
		let about = |c: &MathNode| condition(c).is_none() && free_names(c).iter().any(|v| given.contains(v));
		// The engine puts x=seq(k,k,1,3) into x+1 as one number.
		let host = EngineHost { cas: self, settings: s };
		let lists = conds
			.iter()
			.filter_map(|c| condition(c))
			.any(|(_, value)| commands::gives_list(&host, value));
		let plainly = conds.len() == all
			&& given.len() == count
			&& !conds.iter().any(|c| about(c))
			&& hidden.is_empty()
			&& !conds.iter().filter_map(|c| condition(c)).any(|(v, value)| {
				first(v, value) || names_given(value) || matches!(self.find(v), Some(Definition::Value(_)))
			});
		if plainly && !lists {
			return Ok(None);
		}
		let (mut rest, mut values) = (Vec::new(), Vec::<(&str, MathNode)>::new());
		for c in conds {
			let Some((v, value)) = condition(c) else {
				rest.push(c.clone());
				continue;
			};
			let value = self.expression(value, s)?;
			// The values before it count in this one: with y=z and x=y, x is z.
			let mut put = values.iter().fold(value.clone(), |n, (k, old)| substitute(&n, k, old));
			if put != value {
				put = self.expression(&put, s)?;
			}
			if let Some((_, old)) = values.iter().find(|(k, _)| k.eq_ignore_ascii_case(v)) {
				// TI takes the first of two values, unless they are known to differ.
				let same = MathNode::binary(BinaryOp::Eq, old.clone(), put);
				if self.expression(&same, s)? == MathNode::Constant(Constant::False) {
					return Err(CasError::ti(200));
				}
			} else if !itself(v, &put) {
				values.push((v, put));
			} else if matches!(put, MathNode::Symbol(_)) && !itself(v, &value) {
				// x=y and y=x
				values.push((v, value));
			} else {
				return Err(CasError::ti(200));
			}
		}
		if plainly && !values.iter().any(|(v, value)| first(v, value)) {
			return Ok(None);
		}
		for i in 0..values.len() {
			let put = values[i + 1..]
				.iter()
				.fold(values[i].1.clone(), |n, (k, later)| substitute(&n, k, later));
			values[i].1 = put;
		}
		values.retain(|(v, value)| !itself(v, value));
		// x^2|x=5 and x>0 is 25: the value must meet the other conditions.
		let mut open = Vec::new();
		for c in rest {
			let put = values.iter().fold(c.clone(), |c, (v, value)| substitute(&c, v, value));
			let met = if put == c {
				None
			} else {
				Some(self.expression(&put, s)?)
			};
			match met {
				Some(MathNode::Constant(Constant::True)) => {}
				_ if !about(&put) && met != Some(MathNode::Constant(Constant::False)) => open.push(put),
				_ => return Err(CasError::ti(200)),
			}
		}
		let mut rest = open;
		let mut before = Vec::new();
		for (v, value) in values {
			let key = name_key(v);
			let now = first(v, &value).then(|| Definition::Value(value.clone()));
			if now.is_none() {
				rest.push(MathNode::binary(BinaryOp::Eq, MathNode::Symbol(v.to_owned()), value));
			}
			before.push((key.clone(), self.swap(&key, now, s)));
		}
		for key in hidden {
			before.push((key.clone(), self.swap(&key, None, s)));
		}
		let n = match rest.into_iter().reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) {
			Some(c) => MathNode::binary(BinaryOp::With, expr.clone(), c),
			None => expr.clone(),
		};
		let answer = self.current(&n, s);
		for (key, old) in before.into_iter().rev() {
			self.swap(&key, old, s);
		}
		answer.map(Some)
	}

	/// Gives a variable another definition for a while, or none; returns the one it had. A lock does not matter.
	fn swap(&mut self, key: &str, new: Option<Definition>, s: &DisplaySettings) -> Option<Definition> {
		let code = new.as_ref().and_then(|d| giac_definition(key, d, s));
		let old = match (self.vars.iter().position(|(k, _)| k == key), new) {
			(Some(i), Some(d)) => Some(std::mem::replace(&mut self.vars[i].1, d)),
			(Some(i), None) => Some(self.vars.remove(i).1),
			(None, Some(d)) => {
				self.vars.push((key.to_owned(), d));
				None
			}
			(None, None) => None,
		};
		self.unsent.retain(|(k, _)| k != key);
		// An engine that starts later gets every definition.
		if self.process.is_some() {
			self.tell(key, code.unwrap_or_else(|| format!("purge({})", mangle(key))));
		}
		old
	}

	/// Clears what Giac keeps on these variables (assumptions), unless they are defined.
	fn purge_unbound(&mut self, vars: &[String]) {
		for v in vars {
			let name = mangle(v);
			if self.find(v).is_none() && !self.assumed.contains(&name) {
				self.tell(&name_key(v), format!("purge({name})"));
			}
		}
	}

	/// Runs an inlined function body, with a bound on the nesting (a recursive function).
	fn inlined(&mut self, run: impl FnOnce(&mut Self) -> Result<MathNode, CasError>) -> Result<MathNode, CasError> {
		if self.brk.flag().load(std::sync::atomic::Ordering::Relaxed) {
			return Err(CasError::ti(180));
		}
		let deep = self.stack.abs_diff(stack_here()) > INLINE_STACK;
		if deep || self.inlining >= 255 || self.inlined >= 2000 {
			return Err(CasError::ti(670));
		}
		self.inlining += 1;
		self.inlined += 1;
		let r = run(self);
		self.inlining -= 1;
		r.and_then(not_too_tall)
	}

	/// A concrete value: fast path, else the engine with approximate numbers.
	pub(crate) fn concrete(&mut self, n: &MathNode, s: &DisplaySettings) -> Result<Value, CasError> {
		let env = self.env();
		match evaluate(n, &env, s) {
			Ok(v) => return Ok(v),
			Err(EvalError::Ti { code, .. }) => return Err(CasError::ti(code)),
			Err(EvalError::NeedsCas) => {}
		}
		let node = self.expression(n, s)?;
		let mut approx = *s;
		approx.calculation = CalculationMode::Approximate;
		match evaluate(&node, &nspire_math::eval::NoEnvironment, &approx) {
			Ok(v) => Ok(v),
			Err(EvalError::Ti { code, .. }) => Err(CasError::ti(code)),
			Err(EvalError::NeedsCas) => match self.symbolic(&MathNode::call("approx", vec![node]), &approx) {
				Ok(r) => evaluate(&r, &nspire_math::eval::NoEnvironment, &approx).map_err(|_| CasError::ti(1060)),
				Err(e) => Err(e),
			},
		}
	}
}

impl Cas for GiacCas {
	fn evaluate(&mut self, entry: &MathNode, settings: &DisplaySettings) -> Result<Outcome, CasError> {
		// exact(0.333) is 333/1000 in Approximate mode too.
		let mut auto = *settings;
		auto.calculation = CalculationMode::Auto;
		let asked = match entry {
			MathNode::Binary {
				op: BinaryOp::Convert,
				rhs,
				..
			} => rhs,
			entry => entry,
		};
		let exact = matches!(top_call(asked).as_deref(), Some("exact" | "approxfraction"));
		let settings = if exact && settings.calculation == CalculationMode::Approximate {
			&auto
		} else {
			settings
		};
		self.brk.clear();
		self.started = Instant::now();
		// Here no assumption is alive: a new engine needs the variables only.
		let brk = self.brk.clone();
		if self.process.as_mut().is_some_and(|p| p.worn(brk.flag())) {
			self.process = None;
		}
		self.inlined = 0;
		self.stack = stack_here();
		self.texts = 0;
		self.warnings.take();
		self.cut = false;
		self.read_decimals(settings);
		let stores = matches!(
			entry,
			MathNode::Statements(_)
				| MathNode::Define { .. }
				| MathNode::Command { .. }
				| MathNode::Binary {
					op: BinaryOp::Store | BinaryOp::Assign,
					..
				}
		);
		// TI works in complex numbers when 𝒊 is typed: √(−4)+𝒊 is 3*𝒊 in the Real format too.
		let mut wide = *settings;
		if settings.complex == ComplexFormat::Real && has_imaginary(entry) {
			wide.complex = ComplexFormat::Rectangular;
		}
		let value = match self.entry(entry, &wide).and_then(|v| public_names(v, entry)) {
			// The entry stays as typed when the engine's answer has no form in TI's syntax.
			Err(CasError::Unsupported(what)) if what.starts_with("engine result") && !stores => entry.clone(),
			Err(CasError::Unsupported(what)) => return Err(CasError::Unsupported(what.replace(['\u{1}', HELD], ""))),
			value => value?,
		};
		// After Break each part ends without an answer.
		if self.brk.flag().load(std::sync::atomic::Ordering::Relaxed) {
			return Err(CasError::ti(180));
		}
		if self.cut && self.asks_for_solutions(entry) {
			self.env().warn(10007);
		}
		if nested_list(&value) {
			return Err(CasError::ti(INVALID_LIST));
		}
		if self.tells && self.widens_domain(entry, &value, &wide) {
			self.env().warn(10009);
		}
		self.ans = Some(value.clone());
		let as_it_is = converts(entry) || keeps_factors(entry);
		let shown = if settings.complex == ComplexFormat::Polar && !contains_float(&value) && !as_it_is {
			let mut host = EngineHost { cas: self, settings };
			commands::convert::polar_form(&mut host, &value).unwrap_or_else(|_| value.clone())
		} else {
			value.clone()
		};
		// ▶Base2/▶Base16 results keep their base whatever the Base setting.
		let based = |n: &MathNode| matches!(n, MathNode::Number(nspire_math::Number::Based { .. }));
		let keep =
			based(&value) || matches!(&value, MathNode::List(items) if !items.is_empty() && items.iter().all(based));
		// The 2 of x^2 stays whole in Approximate mode.
		let written = |format: fn(&MathNode, &DisplaySettings) -> MathNode| {
			if keep {
				value.clone()
			} else if settings.calculation == CalculationMode::Approximate {
				solve::plain_powers(&format(&shown, settings))
			} else {
				format(&shown, settings)
			}
		};
		Ok(Outcome {
			display: written(format_result),
			full: written(format_full),
			value,
			warnings: self.warnings.take(),
		})
	}

	fn define(&mut self, name: &str, definition: Definition, settings: &DisplaySettings) -> Result<(), CasError> {
		check_name(name)?;
		let definition = match definition {
			Definition::Value(v) => Definition::Value(public_names(v, &MathNode::Void)?),
			other => other,
		};
		if matches!(&definition, Definition::Value(v) if nested_list(v)) {
			return Err(CasError::ti(INVALID_LIST));
		}
		let key = name_key(name);
		if self.locked.contains(&key) {
			return Err(CasError::ti(980));
		}
		// Before anything changes: what waits for the engine is the old value's.
		if self.brk.flag().load(std::sync::atomic::Ordering::Relaxed) {
			return Err(CasError::ti(180));
		}
		self.read_decimals(settings);
		self.decimals.retain(|(k, _)| *k != key);
		let definition = match exact_definition(&definition).filter(|_| self.exact) {
			Some(exact) => {
				self.decimals.push((key.clone(), definition));
				exact
			}
			None => definition,
		};
		self.unsent.retain(|(k, _)| *k != key);
		self.with_units.retain(|k| *k != key);
		if let Definition::Value(v) | Definition::Function { body: v, .. } = &definition
			&& units::has_unit(v)
		{
			self.with_units.push(key.clone());
		}
		self.refused.retain(|k| *k != key);
		self.stored = true;
		if let Some(code) = giac_definition(&key, &definition, settings)
			&& self.program.is_some()
			&& settings.cas != CasMode::Off
		{
			if code.len() > LONG_VALUE || is_kept_as_written(&definition) {
				self.tell(&key, code);
			} else {
				// Giac works this one out, which can take long: Break and the time limit are the store's, not the
				// next entry's. A value Giac cannot represent stays ours only, and an engine that ended gets it when
				// the next one starts.
				let (lost, cut) = (self.lost, self.cut);
				match self.raw(&format!("size([{code}])")) {
					Ok(_) | Err(CasError::Unsupported(_) | CasError::Engine(_)) => (self.lost, self.cut) = (lost, cut),
					Err(CasError::Ti(e)) if e.code != 180 => {}
					Err(e) => return Err(e),
				}
			}
		} else if self.process.is_some() {
			self.tell(&key, format!("purge({})", mangle(&key)));
		}
		// Only now: a definition that failed leaves the variable as it was.
		self.access.remove(&key);
		self.spelling.insert(key.clone(), name.to_owned());
		match self.vars.iter_mut().find(|(k, _)| *k == key) {
			Some(slot) => slot.1 = definition,
			None => self.vars.push((key, definition)),
		}
		Ok(())
	}

	fn delete(&mut self, name: &str) -> Result<bool, CasError> {
		let key = name_key(name);
		if self.locked.contains(&key) {
			return Err(CasError::ti(980));
		}
		let before = self.vars.len();
		self.vars.retain(|(k, _)| *k != key);
		self.decimals.retain(|(k, _)| *k != key);
		self.with_units.retain(|k| *k != key);
		self.unsent.retain(|(k, _)| *k != key);
		self.refused.retain(|k| *k != key);
		self.stored = true;
		self.spelling.remove(&key);
		self.access.remove(&key);
		if self.process.is_some() {
			self.tell(&key, format!("purge({})", mangle(&key)));
		}
		Ok(self.vars.len() != before)
	}

	fn definition(&self, name: &str) -> Option<&Definition> {
		let key = name_key(name);
		let written = self.decimals.iter().find(|(k, _)| *k == key);
		written.map(|(_, d)| d).or_else(|| self.find(name))
	}

	fn definitions(&self) -> Vec<(String, Definition)> {
		let mut all = self.vars.clone();
		for (key, def) in &self.decimals {
			if let Some(slot) = all.iter_mut().find(|(k, _)| k == key) {
				slot.1 = def.clone();
			}
		}
		all
	}

	fn break_handle(&self) -> BreakHandle {
		self.brk.clone()
	}

	fn reset(&mut self) {
		self.vars.clear();
		self.decimals.clear();
		self.with_units.clear();
		self.locked.clear();
		self.spelling.clear();
		self.constants = (0, 0);
		self.ans = None;
		self.process = None;
		self.sent_mode = None;
		self.unsent.clear();
		self.refused.clear();
	}
}

/// What our own commands may ask of the engine.
pub(crate) struct EngineHost<'a> {
	pub(crate) cas: &'a mut GiacCas,
	pub(crate) settings: &'a DisplaySettings,
}

impl Host for EngineHost<'_> {
	fn settings(&self) -> &DisplaySettings {
		self.settings
	}

	fn concrete(&mut self, n: &MathNode) -> Result<Value, CasError> {
		let s = *self.settings;
		self.cas.concrete(n, &s)
	}

	fn evaluate(&mut self, n: &MathNode) -> Result<MathNode, CasError> {
		let s = *self.settings;
		self.cas.entry(n, &s)
	}

	fn warnings(&self) -> Vec<u16> {
		self.cas.warnings.borrow().clone()
	}

	fn evaluate_text(&mut self, n: &MathNode) -> Result<MathNode, CasError> {
		let s = *self.settings;
		if self.cas.text_depth >= 32 || self.cas.texts >= 2000 {
			return Err(CasError::ti(670));
		}
		self.cas.text_depth += 1;
		self.cas.texts += 1;
		let r = self.cas.entry(n, &s);
		self.cas.text_depth -= 1;
		r
	}

	fn compiled(&self, f: &MathNode, var: &str) -> Option<nspire_math::eval::CompiledFunction> {
		let env = self.cas.env();
		nspire_math::eval::compile(f, var, &env, self.settings.angle).ok()
	}

	fn copy(&mut self, from: &str, to: &str) -> Result<(), CasError> {
		let s = *self.settings;
		match (from.ends_with('.'), to.ends_with('.')) {
			(false, false) => {
				let def = self.cas.find(from).cloned().ok_or_else(|| CasError::ti(960))?;
				self.cas.check_store(to, 680)?;
				self.cas.define(to, def, &s)
			}
			// CopyVar stat.,a. copies the members; those that only a. has stay.
			(true, true) => {
				let members = self.members(from);
				if members.is_empty() {
					return Err(CasError::ti(960));
				}
				let renamed = |k: &str| format!("{}{}", name_key(to), &k[name_key(from).len()..]);
				if members.iter().any(|k| self.cas.locked.contains(&renamed(k))) {
					return Err(CasError::ti(980));
				}
				for k in members {
					let Some(def) = self.cas.find(&k).cloned() else {
						continue;
					};
					let member = self.cas.spelling.get(&k).unwrap_or(&k);
					let suffix: String = member.chars().skip(from.chars().count()).collect();
					self.cas.define(&format!("{to}{suffix}"), def, &s)?;
				}
				Ok(())
			}
			_ => Err(CasError::ti(50)),
		}
	}

	fn variables(&self) -> Vec<(String, &'static str, &'static str, bool)> {
		let mut out: Vec<(String, &'static str, &'static str, bool)> = self
			.cas
			.vars
			.iter()
			.map(|(k, d)| {
				(
					self.cas.spelling.get(k).cloned().unwrap_or_else(|| k.clone()),
					commands::type_of_definition(Some(d)),
					// TI's own spelling, with its space.
					match self.cas.access.get(k) {
						Some(nspire_math::LibraryAccess::Public) => "LibPub ",
						Some(nspire_math::LibraryAccess::Private) => "LibPriv ",
						None => "",
					},
					self.cas.locked.contains(k),
				)
			})
			.collect();
		// TI lists them by name, ignoring ASCII case.
		out.sort_by_key(|(n, _, _, _)| n.to_ascii_lowercase());
		out
	}

	fn store(&mut self, name: &str, value: MathNode) -> Result<(), CasError> {
		let s = *self.settings;
		self.cas.check_store(name, 680)?;
		self.cas.define(name, Definition::Value(value), &s)
	}

	fn delete_prefixed(&mut self, prefix: &str) -> Result<(), CasError> {
		let names = self.members(prefix);
		self.cas.delete_unlocked(names)
	}

	fn store_function(&mut self, name: &str, params: &[&str], body: MathNode) -> Result<(), CasError> {
		let s = *self.settings;
		let params = params.iter().map(|p| (*p).to_owned()).collect();
		self.cas.define(name, Definition::Function { params, body }, &s)
	}

	fn recall(&self, name: &str) -> Option<MathNode> {
		match self.cas.find(name) {
			Some(Definition::Value(v)) => Some(v.clone()),
			_ => None,
		}
	}

	fn body(&self, name: &str) -> Option<MathNode> {
		match self.cas.find(name) {
			Some(Definition::Function { body, .. }) => Some(body.clone()),
			_ => None,
		}
	}

	fn go_on(&self) -> Result<(), CasError> {
		self.cas.go_on()
	}

	fn set_locked(&mut self, name: &str, locked: bool) {
		let keys = if name.ends_with('.') {
			self.members(name)
		} else {
			self.cas.find(name).map(|_| name_key(name)).into_iter().collect()
		};
		self.cas.locked.retain(|k| !keys.contains(k));
		if locked {
			self.cas.locked.extend(keys);
		}
	}

	fn is_locked(&self, name: &str) -> bool {
		self.cas.locked.contains(&name_key(name))
	}

	fn type_of(&self, name: &str) -> &'static str {
		commands::type_of_definition(self.cas.find(name))
	}
}

impl EngineHost<'_> {
	/// The keys of the variables of a group (`stat.`).
	fn members(&self, group: &str) -> Vec<String> {
		let group = name_key(group);
		let keys = self.cas.vars.iter().map(|(k, _)| k);
		keys.filter(|k| k.starts_with(&group)).cloned().collect()
	}
}

/// The symbol table as the fast path sees it.
struct Env<'a> {
	vars: &'a [(String, Definition)],
	random: &'a Random,
	warnings: Option<&'a RefCell<Vec<u16>>>,
}

/// A name in a stored expression, with `left` steps and `room` values to go: a document can hold definitions in a
/// circle, or some that name the next one many times. The engine takes over then.
struct Stored<'a> {
	env: &'a Env<'a>,
	left: u8,
	room: &'a Cell<u16>,
}

impl Environment for Stored<'_> {
	fn variable(&self, name: &str) -> Option<Value> {
		let key = name_key(name);
		match self.env.vars.iter().find(|(k, _)| *k == key).map(|(_, d)| d) {
			Some(Definition::Value(v)) => {
				let left = self.left.checked_sub(1)?;
				self.room.set(self.room.get().checked_sub(1)?);
				evaluate(v, &Stored { left, ..*self }, &DisplaySettings::default()).ok()
			}
			_ => None,
		}
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		self.env.function(name)
	}
}

impl Environment for Env<'_> {
	fn random(&self) -> Option<&Random> {
		Some(self.random)
	}

	fn warn(&self, code: u16) -> bool {
		let Some(w) = self.warnings else { return false };
		let mut w = w.borrow_mut();
		if !w.contains(&code) {
			w.push(code);
		}
		true
	}

	fn real(&self, name: &str, args: usize, _: AngleMode) -> Option<nspire_math::eval::RealFunction> {
		crate::realfn::real(name, args)
	}

	fn variable(&self, name: &str) -> Option<Value> {
		let room = &Cell::new(500);
		Stored {
			env: self,
			left: 4,
			room,
		}
		.variable(name)
	}

	fn formula(&self, name: &str) -> Option<MathNode> {
		let key = name_key(name);
		match self.vars.iter().find(|(k, _)| *k == key).map(|(_, d)| d) {
			Some(Definition::Value(v)) if !matches!(v, MathNode::Number(_)) => Some(v.clone()),
			_ => None,
		}
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		let key = name_key(name);
		match self.vars.iter().find(|(k, _)| *k == key).map(|(_, d)| d) {
			Some(Definition::Function { params, body }) => Some(UserFunction {
				params: params.clone(),
				body: working_body(body),
			}),
			_ => None,
		}
	}
}

/// A definition with fractions for its decimals (`None`: it has none, or is a program).
fn exact_definition(def: &Definition) -> Option<Definition> {
	match def {
		Definition::Value(v) if contains_float(v) => fractions(v).map(Definition::Value),
		Definition::Function { params, body } if contains_float(body) => {
			fractions(body).map(|body| Definition::Function {
				params: params.clone(),
				body,
			})
		}
		_ => None,
	}
}

/// The Giac statement that mirrors a definition (`None`: not representable, e.g. a program).
fn giac_definition(key: &str, def: &Definition, s: &DisplaySettings) -> Option<String> {
	// In radians: the angle mode may change later, and an entry in another one has the definition written out.
	let mut s = *s;
	s.angle = AngleMode::Radian;
	let mut t = Translator::new(&s);
	match def {
		// Without the quote a formula keeps today's values of the names in it.
		Definition::Value(v) if !free_names(v).is_empty() => {
			Some(format!("{}:=quote({})", mangle(key), t.expr(v).ok()?))
		}
		Definition::Value(v) => Some(format!("{}:={}", mangle(key), t.expr(v).ok()?)),
		Definition::Function { params, body } => {
			let params: Vec<String> = params.iter().map(|p| mangle(p)).collect();
			// Not f(x):=…: once f was purged, Giac stores that as an entry of a table. Without the quote the body
			// keeps today's values of the names in it.
			let params = if params.is_empty() {
				"NULL".to_owned()
			} else {
				params.join(",")
			};
			// Not as an equation: Giac would run y=x^2 as an assignment.
			let body = working_body(body);
			let body = as_list(&body, t.condition(&body).ok()?);
			Some(format!("{}:=quote(({params})->({body}))", mangle(key)))
		}
		Definition::Program { .. } => None,
	}
}

/// Whether Giac stores a definition without work: a formula or function, which it gets quoted, or a plain value.
fn is_kept_as_written(def: &Definition) -> bool {
	let Definition::Value(v) = def else { return true };
	let mut plain = true;
	visit(v, &mut |c| {
		use BinaryOp::{Add, Div, Mul, Sub};
		plain &= match c {
			MathNode::Number(_) | MathNode::Constant(_) | MathNode::Str(_) | MathNode::Unit(_) | MathNode::Void => true,
			MathNode::List(_) | MathNode::Matrix(_) | MathNode::Prefix { op: PrefixOp::Neg, .. } => true,
			MathNode::Binary { op, .. } => matches!(op, Add | Sub | Mul | Div),
			_ => false,
		}
	});
	plain || !free_names(v).is_empty()
}

pub(crate) fn is_relation(op: BinaryOp) -> bool {
	matches!(op, BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge)
}

/// `x=a or x=b …` sorted by the (real, numeric) value of each alternative's first equation; non-real numbers
/// (cSolve) come first in the engine's order, as TI lists them. Anything else as is.
fn sort_solutions(result: MathNode, s: &DisplaySettings) -> MathNode {
	let mut alts = Vec::new();
	split_or(&result, &mut alts);
	if alts.len() < 2 {
		return result;
	}
	let key = |a: &MathNode| -> Option<f64> {
		let mut first = a;
		while let MathNode::Binary {
			op: BinaryOp::And, lhs, ..
		} = first
		{
			first = lhs;
		}
		let MathNode::Binary {
			op: BinaryOp::Eq, rhs, ..
		} = first
		else {
			return None;
		};
		let mut approx = *s;
		approx.calculation = CalculationMode::Approximate;
		match evaluate(rhs, &nspire_math::eval::NoEnvironment, &approx) {
			Ok(Value::Number(n)) => Some(n.to_f64()).filter(|x| x.is_finite()),
			// A non-real number sorts before every real one; the stable sort keeps the engine's order among them.
			_ if has_imaginary(rhs) && free_names(rhs).is_empty() => Some(f64::NEG_INFINITY),
			_ => None,
		}
	};
	let Some(mut keyed) = alts
		.iter()
		.map(|a| key(a).map(|k| (k, a.clone())))
		.collect::<Option<Vec<_>>>()
	else {
		// Exact solutions come before the numeric ones TI's search adds (x=a or x=-0.567143).
		let numeric = |a: &MathNode| {
			let mut found = false;
			visit(a, &mut |c| {
				found |= matches!(c, MathNode::Number(nspire_math::Number::Float(_)))
			});
			found
		};
		let (exact, approx): (Vec<_>, Vec<_>) = alts.into_iter().partition(|a| !numeric(a));
		return exact
			.into_iter()
			.chain(approx)
			.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
			.unwrap_or(result);
	};
	keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
	keyed
		.into_iter()
		.map(|(_, a)| a)
		.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
		.unwrap_or(result)
}

/// `{undef,x}+1` as `{undef+1,x+1}`: the engine drops the elements beside an undef.
fn by_elements(n: &MathNode) -> Option<MathNode> {
	use BinaryOp::{Add, Div, Mul, Pow, Sub};
	match n {
		MathNode::List(_) | MathNode::Matrix(_) => Some(n.clone()),
		MathNode::Binary {
			op: op @ (Add | Sub | Mul | Div | Pow),
			lhs,
			rhs,
		} => {
			let join = |a: &MathNode, b: &MathNode| MathNode::binary(*op, a.clone(), b.clone());
			let items = match (by_elements(lhs), by_elements(rhs)) {
				(Some(MathNode::List(a)), Some(MathNode::List(b))) if a.len() == b.len() => {
					a.iter().zip(&b).map(|(a, b)| join(a, b)).collect()
				}
				(Some(MathNode::List(a)), None) => a.iter().map(|a| join(a, rhs)).collect(),
				(None, Some(MathNode::List(b))) => b.iter().map(|b| join(lhs, b)).collect(),
				_ => return None,
			};
			Some(MathNode::List(items))
		}
		_ => None,
	}
}

fn tree_mentions(t: &Tree, name: &str) -> bool {
	match t {
		Tree::Ident(n) => n == name,
		Tree::Op(n, args) => n == name || args.iter().any(|a| tree_mentions(a, name)),
		Tree::Vec(_, items) => items.iter().any(|a| tree_mentions(a, name)),
		_ => false,
	}
}

/// The factors of a product or quotient, each with whether it stands below the fraction bar; a minus sign is a
/// factor −1.
fn quotient_factors(n: &MathNode, below: bool, out: &mut Vec<(bool, MathNode)>) {
	match n {
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => {
			quotient_factors(lhs, below, out);
			quotient_factors(rhs, below, out);
		}
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => {
			quotient_factors(lhs, below, out);
			quotient_factors(rhs, !below, out);
		}
		MathNode::Prefix { op: PrefixOp::Neg, arg } => {
			out.push((false, MathNode::negate(MathNode::int(1))));
			quotient_factors(arg, below, out);
		}
		other => out.push((below, other.clone())),
	}
}

/// Signed terms joined back into a sum: the first term carries its minus sign, the others are added or subtracted.
fn join_terms(terms: Vec<(bool, MathNode)>) -> Option<MathNode> {
	// A minus sign in front or on the numerator belongs to the term: -1/y is subtracted, not added.
	let mut terms = terms.into_iter().map(|(neg, t)| match t {
		MathNode::Prefix { op: PrefixOp::Neg, arg } => (!neg, *arg),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => match *lhs {
			MathNode::Prefix { op: PrefixOp::Neg, arg } => (!neg, MathNode::binary(BinaryOp::Div, *arg, *rhs)),
			lhs => (neg, MathNode::binary(BinaryOp::Div, lhs, *rhs)),
		},
		t => (neg, t),
	});
	let (neg, first) = terms.next()?;
	let start = if neg { MathNode::negate(first) } else { first };
	Some(terms.fold(start, |acc, (neg, t)| {
		MathNode::binary(if neg { BinaryOp::Sub } else { BinaryOp::Add }, acc, t)
	}))
}

/// The terms of a sum with their signs (`true`: subtracted).
pub(crate) fn signed_terms(n: &MathNode, neg: bool, out: &mut Vec<(bool, MathNode)>) {
	match n {
		MathNode::Binary {
			op: op @ (BinaryOp::Add | BinaryOp::Sub),
			lhs,
			rhs,
		} => {
			signed_terms(lhs, neg, out);
			signed_terms(rhs, neg != (*op == BinaryOp::Sub), out);
		}
		other => out.push((neg, other.clone())),
	}
}

/// `c*(1/x)^k/d` → `c/(d*x^k)`, as TI writes a series term at ∞.
fn inverse_powers(t: MathNode) -> MathNode {
	let (num, den) = match t {
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => (*lhs, Some(*rhs)),
		other => (other, None),
	};
	let mut factors = Vec::new();
	flatten_op(&num, BinaryOp::Mul, &mut factors);
	let mut xk = None;
	factors.retain(|f| match f {
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs: power,
		} if xk.is_none() => match lhs.as_ref() {
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs: one,
				rhs: x,
			} if **one == MathNode::int(1) => {
				xk = Some(MathNode::binary(
					BinaryOp::Pow,
					x.as_ref().clone(),
					power.as_ref().clone(),
				));
				false
			}
			_ => true,
		},
		_ => true,
	});
	let Some(xk) = xk else {
		return den.map_or(num.clone(), |d| MathNode::binary(BinaryOp::Div, num, d));
	};
	let num = factors
		.into_iter()
		.reduce(|a, b| MathNode::binary(BinaryOp::Mul, a, b))
		.unwrap_or(MathNode::int(1));
	let den = den.map_or(xk.clone(), |d| MathNode::binary(BinaryOp::Mul, d, xk));
	MathNode::binary(BinaryOp::Div, num, den)
}

/// Roots of `x^n=R` under TI's condition, if any: zeros gives `piecewise(root,cond)`, solve `x=root and cond`.
/// Of a pair ±r, TI lists −r first, but k*r before −k*r for a number k≠1 (oracle T, W).
fn conditioned(result: MathNode, cond: Option<&MathNode>) -> MathNode {
	let under = |r: MathNode| match cond {
		Some(c) => MathNode::binary(BinaryOp::And, r, c.clone()),
		None => r,
	};
	let pair = |a: MathNode, b: MathNode| -> Vec<MathNode> {
		let (neg, pos) = match (
			crate::giac::back::leading_negative(&a),
			crate::giac::back::leading_negative(&b),
		) {
			(true, false) => (a, b),
			(false, true) => (b, a),
			_ => return vec![a, b],
		};
		let scaled = matches!(&pos, MathNode::Binary { op: BinaryOp::Mul, lhs, .. }
			if matches!(lhs.as_ref(), MathNode::Number(k) if *k != nspire_math::Number::Integer(1u32.into())));
		if scaled { vec![pos, neg] } else { vec![neg, pos] }
	};
	let ordered = |items: Vec<MathNode>| match <[MathNode; 2]>::try_from(items) {
		Ok([a, b]) => pair(a, b),
		Err(items) => items,
	};
	match result {
		MathNode::List(items) => MathNode::List(
			ordered(items)
				.into_iter()
				.map(|r| match cond {
					Some(c) => MathNode::call("piecewise", vec![r, c.clone()]),
					None => r,
				})
				.collect(),
		),
		other => {
			let mut alts = Vec::new();
			split_or(&other, &mut alts);
			if !alts
				.iter()
				.all(|a| matches!(a, MathNode::Binary { op: BinaryOp::Eq, .. }))
			{
				return other;
			}
			let (x, roots): (Vec<MathNode>, Vec<MathNode>) = alts
				.into_iter()
				.filter_map(|a| match a {
					MathNode::Binary { lhs, rhs, .. } => Some((*lhs, *rhs)),
					_ => None,
				})
				.unzip();
			let Some(x) = x.first().cloned() else { return other };
			ordered(roots)
				.into_iter()
				.map(|r| under(MathNode::binary(BinaryOp::Eq, x.clone(), r)))
				.reduce(|a, b| MathNode::binary(BinaryOp::Or, a, b))
				.unwrap_or(other)
		}
	}
}

/// `ln(u)` → `log(u,b)` throughout.
fn rebase_logs(n: &MathNode, b: &MathNode) -> MathNode {
	match n {
		MathNode::Call { name, args } if name == "ln" && args.len() == 1 => {
			MathNode::call("log", vec![rebase_logs(&args[0], b), b.clone()])
		}
		other => map_children(other, |c| Ok(rebase_logs(c, b))).unwrap_or_else(|_| other.clone()),
	}
}

/// Whether `n` is a polynomial in `x`: `x` appears only under `+ - *` and natural powers.
pub(crate) fn is_polynomial(n: &MathNode, x: &str) -> bool {
	let mentions = |m: &MathNode| {
		let mut found = false;
		visit(m, &mut |c| {
			found |= matches!(c, MathNode::Symbol(s) if s.eq_ignore_ascii_case(x))
		});
		found
	};
	match n {
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul,
			lhs,
			rhs,
		} => is_polynomial(lhs, x) && is_polynomial(rhs, x),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => is_polynomial(lhs, x) && !mentions(rhs),
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} => {
			!mentions(n)
				|| (is_polynomial(lhs, x) && matches!(rhs.as_ref(), MathNode::Number(nspire_math::Number::Integer(_))))
		}
		MathNode::Prefix { arg, .. } => is_polynomial(arg, x),
		other => !mentions(other) || matches!(other, MathNode::Symbol(_)),
	}
}

/// TI merges bounds on one variable joined by `and`/`or`: `x≥3 and x≥4` is `x≥4`, `x≥3 or x≥4` is `x≥3`.
fn merge_bounds(n: MathNode) -> MathNode {
	let op = match &n {
		MathNode::Binary {
			op: op @ (BinaryOp::And | BinaryOp::Or),
			..
		} => *op,
		_ => return map_children(&n, |c| Ok(merge_bounds(c.clone()))).unwrap_or(n),
	};
	// All terms of one `or` at once: with 1000 solutions a merge at each level takes minutes.
	let mut own = Vec::new();
	flatten_op(&n, op, &mut own);
	let mut terms = Vec::new();
	for t in own {
		flatten_op(&merge_bounds(t), op, &mut terms);
	}
	let (neutral, decisive) = match op {
		BinaryOp::And => (Constant::True, Constant::False),
		_ => (Constant::False, Constant::True),
	};
	let (neutral, decisive) = (MathNode::Constant(neutral), MathNode::Constant(decisive));
	loop {
		let before = terms.len();
		let Some(merged) = merged_terms(op, terms, &neutral, &decisive) else {
			return decisive;
		};
		terms = merged;
		if terms.len() == before {
			break;
		}
	}
	(terms.into_iter())
		.reduce(|a, b| MathNode::binary(op, a, b))
		.unwrap_or(neutral)
}

/// The terms of `and` or `or` with those that go together as one; `None` where `decisive` decides them all.
fn merged_terms(op: BinaryOp, terms: Vec<MathNode>, neutral: &MathNode, decisive: &MathNode) -> Option<Vec<MathNode>> {
	// 1<x is x>1 beside another bound.
	let merged = |a: &MathNode, b: &MathNode| merge_two(op, &name_first(a), &name_first(b));
	let mut kept: Vec<MathNode> = Vec::new();
	for t in terms {
		// b or not b, x=1 or x≠1
		if t == *decisive || kept.contains(&negated(&t)) {
			return None;
		}
		if t == *neutral || kept.contains(&t) {
			continue;
		}
		match kept.iter().position(|k| merged(k, &t).is_some()) {
			Some(i) => kept[i] = merged(&kept[i], &t).unwrap_or(t),
			None => kept.push(t),
		}
	}
	Some(kept)
}

pub(crate) fn flatten_op(n: &MathNode, op: BinaryOp, out: &mut Vec<MathNode>) {
	match n {
		MathNode::Binary { op: o, lhs, rhs } if *o == op => {
			flatten_op(lhs, op, out);
			flatten_op(rhs, op, out);
		}
		other => out.push(other.clone()),
	}
}

/// `1<x` as `x>1`.
fn name_first(n: &MathNode) -> MathNode {
	match n {
		MathNode::Binary { op, lhs, rhs }
			if is_relation(*op)
				&& matches!(rhs.as_ref(), MathNode::Symbol(_))
				&& !matches!(lhs.as_ref(), MathNode::Symbol(_)) =>
		{
			MathNode::binary(mirrored(*op), rhs.as_ref().clone(), lhs.as_ref().clone())
		}
		n => n.clone(),
	}
}

/// `a op b` as one bound when both bound the same variable from the same side by numbers.
fn merge_two(op: BinaryOp, a: &MathNode, b: &MathNode) -> Option<MathNode> {
	let bound = |n: &MathNode| -> Option<(String, BinaryOp, f64)> {
		let MathNode::Binary { op, lhs, rhs } = n else {
			return None;
		};
		let MathNode::Symbol(v) = lhs.as_ref() else { return None };
		if !is_relation(*op) {
			return None;
		}
		let approx = DisplaySettings {
			calculation: CalculationMode::Approximate,
			..DisplaySettings::default()
		};
		match evaluate(rhs, &nspire_math::eval::NoEnvironment, &approx).ok()? {
			Value::Number(x) => Some((name_key(v), *op, x.to_f64())),
			_ => None,
		}
	};
	// `x≠c and` a bound that leaves c out is the bound: x≠3 and x≤1 is x≤1.
	if op == BinaryOp::And {
		let approx = DisplaySettings {
			calculation: CalculationMode::Approximate,
			..DisplaySettings::default()
		};
		let unequal = |n: &MathNode| -> Option<(String, f64)> {
			let MathNode::Binary {
				op: BinaryOp::Ne,
				lhs,
				rhs,
			} = n
			else {
				return None;
			};
			let MathNode::Symbol(v) = lhs.as_ref() else { return None };
			match evaluate(rhs, &nspire_math::eval::NoEnvironment, &approx).ok()? {
				Value::Number(x) => Some((name_key(v), x.to_f64())),
				_ => None,
			}
		};
		for (u, other) in [(a, b), (b, a)] {
			if let (Some((v, c)), Some((w, o, x))) = (unequal(u), bound(other))
				&& v == w
			{
				let outside = match o {
					BinaryOp::Lt => c >= x,
					BinaryOp::Le => c > x,
					BinaryOp::Gt => c <= x,
					_ => c < x,
				};
				return outside.then(|| other.clone());
			}
		}
	}
	// x=a or x<a is x≤a.
	if op == BinaryOp::Or {
		for (equal, other) in [(a, b), (b, a)] {
			if let (
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs: v,
					rhs: at,
				},
				MathNode::Binary {
					op: o @ (BinaryOp::Lt | BinaryOp::Gt),
					lhs,
					rhs,
				},
			) = (equal, other)
				&& (v, at) == (lhs, rhs)
			{
				let o = if *o == BinaryOp::Lt { BinaryOp::Le } else { BinaryOp::Ge };
				return Some(MathNode::binary(o, (**lhs).clone(), (**rhs).clone()));
			}
		}
	}
	let ((va, oa, xa), (vb, ob, xb)) = (bound(a)?, bound(b)?);
	let lower = |o: BinaryOp| matches!(o, BinaryOp::Gt | BinaryOp::Ge);
	let strict = |o: BinaryOp| matches!(o, BinaryOp::Gt | BinaryOp::Lt);
	if va != vb {
		return None;
	}
	// A lower and an upper bound joined by `and` read as one chain: 3≤x≤4.
	if lower(oa) != lower(ob) {
		if op != BinaryOp::And {
			return None;
		}
		let (lo, hi, lo_x, hi_x) = if lower(oa) { (a, b, xa, xb) } else { (b, a, xb, xa) };
		let (
			MathNode::Binary {
				op: lo_op,
				lhs: x,
				rhs: lo_v,
			},
			MathNode::Binary {
				op: hi_op, rhs: hi_v, ..
			},
		) = (lo, hi)
		else {
			return None;
		};
		// Bounds that leave nothing are false; touching ones leave one value.
		if lo_x > hi_x || (lo_x == hi_x && (strict(oa) || strict(ob))) {
			return Some(MathNode::Constant(Constant::False));
		}
		if lo_x == hi_x {
			return Some(MathNode::binary(
				BinaryOp::Eq,
				x.as_ref().clone(),
				lo_v.as_ref().clone(),
			));
		}
		let flip = if *lo_op == BinaryOp::Gt {
			BinaryOp::Lt
		} else {
			BinaryOp::Le
		};
		let inner = MathNode::binary(flip, lo_v.as_ref().clone(), x.as_ref().clone());
		return Some(MathNode::binary(*hi_op, inner, hi_v.as_ref().clone()));
	}
	// `and` keeps the tighter bound, `or` the looser one; on a tie `and` keeps the strict one.
	let tighter_a = if lower(oa) { xa > xb } else { xa < xb };
	let pick_a = if xa == xb {
		strict(oa) == (op == BinaryOp::And)
	} else {
		tighter_a == (op == BinaryOp::And)
	};
	Some(if pick_a { a.clone() } else { b.clone() })
}

fn split_and<'n>(n: &'n MathNode, out: &mut Vec<&'n MathNode>) {
	match n {
		MathNode::Binary {
			op: BinaryOp::And,
			lhs,
			rhs,
		} => {
			split_and(lhs, out);
			split_and(rhs, out);
		}
		other => out.push(other),
	}
}

fn split_or(n: &MathNode, out: &mut Vec<MathNode>) {
	match n {
		MathNode::Binary {
			op: BinaryOp::Or,
			lhs,
			rhs,
		} => {
			split_or(lhs, out);
			split_or(rhs, out);
		}
		other => out.push(other.clone()),
	}
}

/// `p` with a closed bound of `x` at `a` made open (`x≥a` → `x>a`, `a≤x≤b` → `a<x≤b`); `hit` says one was.
fn open_bound(p: &MathNode, x: &str, a: &MathNode, hit: &mut bool) -> MathNode {
	match p {
		MathNode::Binary {
			op: op @ (BinaryOp::Le | BinaryOp::Ge),
			lhs,
			rhs,
		} => {
			let is_x = |n: &MathNode| matches!(n, MathNode::Symbol(v) if v.eq_ignore_ascii_case(x));
			let lhs_x = is_x(lhs) || matches!(lhs.as_ref(), MathNode::Binary { rhs: inner, .. } if is_x(inner));
			if (lhs_x && **rhs == *a) || (is_x(rhs) && **lhs == *a) {
				*hit = true;
				let strict = if *op == BinaryOp::Le {
					BinaryOp::Lt
				} else {
					BinaryOp::Gt
				};
				return MathNode::binary(strict, lhs.as_ref().clone(), rhs.as_ref().clone());
			}
			MathNode::binary(*op, open_bound(lhs, x, a, hit), rhs.as_ref().clone())
		}
		MathNode::Binary { op, lhs, rhs }
			if matches!(op, BinaryOp::And | BinaryOp::Or | BinaryOp::Lt | BinaryOp::Gt) =>
		{
			MathNode::binary(*op, open_bound(lhs, x, a, hit), open_bound(rhs, x, a, hit))
		}
		other => other.clone(),
	}
}

/// What one node of `domain`'s expression asks: divisors that must not be 0, and arguments that must be ≥ 0 (or
/// > 0, `true`) for even roots and logarithms.
fn domain_conditions(n: &MathNode, nonzero: &mut Vec<MathNode>, signs: &mut Vec<(MathNode, bool)>) {
	use nspire_math::Number;
	let even = |q: &MathNode| matches!(q, MathNode::Number(Number::Integer(v)) if !v.bit(0));
	match n {
		MathNode::Binary {
			op: BinaryOp::Div, rhs, ..
		} => nonzero.push(rhs.as_ref().clone()),
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} => {
			let (neg, e) = match rhs.as_ref() {
				MathNode::Prefix { op: PrefixOp::Neg, arg } => (true, arg.as_ref()),
				MathNode::Binary {
					op: BinaryOp::Div, lhs, ..
				} => (
					matches!(lhs.as_ref(), MathNode::Prefix { op: PrefixOp::Neg, .. }),
					rhs.as_ref(),
				),
				other => (false, other),
			};
			match e {
				MathNode::Binary {
					op: BinaryOp::Div,
					rhs: q,
					..
				} if even(q) => signs.push((lhs.as_ref().clone(), neg)),
				_ if neg => nonzero.push(lhs.as_ref().clone()),
				_ => {}
			}
		}
		MathNode::Call { name, args } if args.len() == 1 => {
			let u = &args[0];
			let square = MathNode::binary(BinaryOp::Pow, u.clone(), MathNode::int(2));
			let less = |a: MathNode, b: MathNode| MathNode::binary(BinaryOp::Sub, a, b);
			match name.to_lowercase().as_str() {
				"sqrt" | "√" => signs.push((u.clone(), false)),
				"ln" | "log" => signs.push((u.clone(), true)),
				"tan" | "sec" => nonzero.push(MathNode::call("cos", args.clone())),
				"cot" | "csc" => nonzero.push(MathNode::call("sin", args.clone())),
				"sin\u{F005}" | "cos\u{F005}" => signs.push((less(MathNode::int(1), square), false)),
				"tanh\u{F005}" => signs.push((less(MathNode::int(1), square), true)),
				"sec\u{F005}" | "csc\u{F005}" => signs.push((less(square, MathNode::int(1)), false)),
				"coth\u{F005}" => signs.push((less(square, MathNode::int(1)), true)),
				"cosh\u{F005}" => signs.push((less(u.clone(), MathNode::int(1)), false)),
				"sech\u{F005}" => signs.extend([(u.clone(), true), (less(MathNode::int(1), u.clone()), false)]),
				"csch\u{F005}" => nonzero.push(u.clone()),
				_ => {}
			}
		}
		MathNode::Call { name, args } if args.len() == 2 && name.eq_ignore_ascii_case("log") => {
			signs.extend(args.iter().map(|a| (a.clone(), true)));
			nonzero.push(MathNode::binary(BinaryOp::Sub, args[1].clone(), MathNode::int(1)));
		}
		MathNode::Call { name, args } if args.len() == 2 && name.eq_ignore_ascii_case("root") && even(&args[1]) => {
			signs.push((args[0].clone(), false))
		}
		_ => {}
	}
}

/// A relation, `=` and `≠` too.
fn is_comparison(n: &MathNode) -> bool {
	matches!(n, MathNode::Binary { op, .. } if is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne))
}

fn is_equation(n: &MathNode) -> bool {
	matches!(n, MathNode::Binary { op: BinaryOp::Eq, .. })
}

/// The variable and the value of a condition `x=5`.
fn condition(n: &MathNode) -> Option<(&str, &MathNode)> {
	match n {
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => match lhs.as_ref() {
			MathNode::Symbol(v) => Some((v, rhs)),
			_ => None,
		},
		_ => None,
	}
}

/// The variables of the commands in `n`: with `a:=x^2+1`, the x of `seq(a,x,1,3)` is not the stored x, and with
/// `x:=t+1`, `d(a,t)` is not 0.
fn counted_variables(n: &MathNode) -> Vec<String> {
	let mut names = Vec::new();
	visit(n, &mut |c| {
		if let MathNode::Call { name, args } = c {
			for a in args.iter().skip(1).take(variable_arguments(name)) {
				names.extend(free_names(a));
			}
		}
	});
	names
}

/// Whether `value` has the name `v`.
fn itself(v: &str, value: &MathNode) -> bool {
	free_names(value).contains(&v.to_lowercase())
}

/// The variable of the indefinite integral `n`.
fn indefinite(n: &MathNode) -> Option<&str> {
	match n {
		MathNode::Call { name, args } if name == nspire_math::INTEGRAL => match args.as_slice() {
			[_, MathNode::Symbol(v)] => Some(v),
			_ => None,
		},
		_ => None,
	}
}

/// The variables of the indefinite integrals in `n`.
fn integral_variables(n: &MathNode) -> Vec<String> {
	let mut found = Vec::new();
	visit(n, &mut |c| found.extend(indefinite(c).map(name_key)));
	found.sort_unstable();
	found.dedup();
	found
}

/// Whether the answer of `n` is an equation. Giac runs one that stands alone in a function body as an assignment.
pub(crate) fn states_equation(n: &MathNode) -> bool {
	match n {
		MathNode::Binary { op: BinaryOp::Eq, .. } => true,
		MathNode::Binary {
			op: BinaryOp::And | BinaryOp::Or | BinaryOp::Xor,
			lhs,
			rhs,
		} => states_equation(lhs) || states_equation(rhs),
		MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			..
		} => states_equation(lhs),
		MathNode::Prefix { arg, .. } => states_equation(arg),
		MathNode::List(items) => items.iter().any(states_equation),
		// Not the conditions: when(n=0,1,…) is no equation.
		MathNode::Call { name, args } if name.eq_ignore_ascii_case("when") => args.iter().skip(1).any(states_equation),
		MathNode::Call { name, args } if name.eq_ignore_ascii_case("piecewise") => {
			args.iter().step_by(2).any(states_equation)
		}
		_ => false,
	}
}

/// `n` with another node for each name and each call that `other` knows, except where a command needs the name.
/// `other` also hears whether the name is the left side of an equation.
fn replaced_names(n: &MathNode, other: &mut dyn FnMut(&MathNode, bool) -> Option<MathNode>) -> MathNode {
	if let MathNode::Binary {
		op: BinaryOp::Eq,
		lhs,
		rhs,
	} = n
		&& matches!(lhs.as_ref(), MathNode::Symbol(_))
	{
		let lhs = other(lhs, true).unwrap_or_else(|| lhs.as_ref().clone());
		return MathNode::binary(BinaryOp::Eq, lhs, replaced_names(rhs, other));
	}
	if matches!(n, MathNode::Symbol(_) | MathNode::Call { .. })
		&& let Some(other) = other(n, false)
	{
		return other;
	}
	match n {
		// These take names; seqn has its own u and n.
		MathNode::Call { name, .. }
			if ["gettype", "getlockinfo", "randpoly", "seqn"].contains(&name.to_lowercase().as_str()) =>
		{
			n.clone()
		}
		MathNode::Call { name, args } => {
			let vars = variable_arguments(name);
			let args = args.iter().enumerate();
			let args = args.map(|(i, a)| {
				if (1..=vars).contains(&i) {
					a.clone()
				} else {
					replaced_names(a, other)
				}
			});
			MathNode::Call {
				name: name.clone(),
				args: args.collect(),
			}
		}
		n => map_children(n, |c| Ok(replaced_names(c, other))).unwrap_or_else(|_| n.clone()),
	}
}

fn has_root(n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| {
		found |= matches!(c, MathNode::Call { .. } | MathNode::Binary { op: BinaryOp::Pow, .. });
	});
	found
}

/// TI's chained comparisons in a condition: `0<x<3` is `0<x and x<3`.
fn unchained(n: &MathNode) -> MathNode {
	let MathNode::Binary { op, lhs, rhs } = n else {
		return n.clone();
	};
	match lhs.as_ref() {
		_ if *op == BinaryOp::And => MathNode::binary(BinaryOp::And, unchained(lhs), unchained(rhs)),
		MathNode::Binary {
			op: first, rhs: middle, ..
		} if is_relation(*op) && is_relation(*first) => MathNode::binary(
			BinaryOp::And,
			unchained(lhs),
			MathNode::binary(*op, middle.as_ref().clone(), rhs.as_ref().clone()),
		),
		_ => n.clone(),
	}
}

fn has_conditions(n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| {
		found |= matches!(c, MathNode::Binary { op: BinaryOp::With, .. });
	});
	found
}

/// `n` with its conditions on variables that have a value, as `stored` says, in the form they count in. For `x=5` the
/// variable gets a name of its own, because Giac puts the stored value in first. `x^2|x>0` is TI's
/// `piecewise(x^2,x>0)`.
fn own_names(n: &MathNode, stored: &dyn Fn(&str) -> bool) -> MathNode {
	let n = map_children(n, |c| Ok(own_names(c, stored))).unwrap_or_else(|_| n.clone());
	let MathNode::Binary {
		op: BinaryOp::With,
		lhs,
		rhs,
	} = &n
	else {
		return n;
	};
	let rhs = unchained(rhs);
	let mut conds = Vec::new();
	split_and(&rhs, &mut conds);
	let and = |a, b| MathNode::binary(BinaryOp::And, a, b);
	// solve(x^2=4,x)|x>0 asks for its solutions above 0.
	let solutions: Vec<String> = match solves(lhs) {
		true => over(lhs).into_iter().map(name_key).collect(),
		false => Vec::new(),
	};
	let checked = |c: &&MathNode| {
		let names = free_names(c);
		matches!(c, MathNode::Binary { op, .. } if is_relation(*op) || *op == BinaryOp::Ne)
			&& !names.is_empty()
			&& !names.iter().any(|v| solutions.contains(v))
			&& names.iter().all(|v| stored(v))
	};
	let (checks, conds): (Vec<_>, Vec<_>) = conds.into_iter().partition(checked);
	let mut expr = lhs.as_ref().clone();
	if let Some(c) = checks.into_iter().cloned().reduce(and) {
		expr = MathNode::call("piecewise", vec![expr, c]);
	}
	let mut left = Vec::new();
	for c in conds {
		left.push(match condition(c) {
			// A name that ends in _ is complex.
			Some((v, value)) if stored(v) && !v.ends_with('_') => {
				let own = MathNode::Symbol(format!("{v}\u{1}"));
				expr = substitute(&expr, v, &own);
				MathNode::binary(BinaryOp::Eq, own, value.clone())
			}
			_ => c.clone(),
		});
	}
	match left.into_iter().reduce(and) {
		Some(c) => MathNode::binary(BinaryOp::With, expr, c),
		None => expr,
	}
}

const RUNS: [&str; 7] = ["limit", "lim", "seq", "∑", "sumseq", "∏", "prodseq"];

/// The variables of a definite integral, a limit, a sum, a sequence, a command that solves or a slope between two
/// places.
fn over(n: &MathNode) -> Vec<&str> {
	fn named(n: &MathNode) -> Vec<&str> {
		match n {
			// A name that ends in _ is complex.
			MathNode::Symbol(v) if !v.ends_with('_') => vec![v],
			MathNode::List(all) => all.iter().flat_map(named).collect(),
			MathNode::Binary {
				op: BinaryOp::Eq, lhs, ..
			} => named(lhs),
			_ => Vec::new(),
		}
	}
	match n {
		MathNode::Call { name, args } => match args.as_slice() {
			[_, v @ MathNode::Symbol(_), _, _] if calculus::is_integral(name) => named(v),
			[_, v @ MathNode::Symbol(_), _, ..] if RUNS.contains(&name.to_lowercase().as_str()) => named(v),
			[_, v @ MathNode::Symbol(_), ..] if between_places(name) => named(v),
			[_, v, ..] if solves(n) => named(v),
			// The solutions name the variable that the list is for.
			[_, v @ MathNode::Symbol(_)] if name.eq_ignore_ascii_case("exp\u{25B6}list") => named(v),
			[f, vars @ ..] if slopes(name) || frees(name) => {
				let vars: Vec<&str> = (vars.iter().take(variable_arguments(name)).flat_map(named)).collect();
				if runs_inside(f, &vars) { vars } else { Vec::new() }
			}
			_ => Vec::new(),
		},
		_ => Vec::new(),
	}
}

/// The names in the values behind `|`: the x of Σ(x*b,x,1,n)|b=x is not that of b.
fn given_names(n: &MathNode) -> Vec<String> {
	let mut names = Vec::new();
	visit(n, &mut |c| {
		if let MathNode::Binary {
			op: BinaryOp::With,
			rhs,
			..
		} = c
		{
			visit(rhs, &mut |c| {
				let value = condition(c).map(|(_, value)| free_names(value));
				names.extend(value.into_iter().flatten().filter(|v| !v.ends_with('\u{1}')));
			});
		}
	});
	names
}

fn solves(n: &MathNode) -> bool {
	const COMMANDS: [&str; 11] = [
		"solve", "csolve", "zeros", "czeros", "linsolve", "nsolve", "fmin", "fmax", "nfmin", "nfmax", "desolve",
	];
	matches!(n, MathNode::Call { name, .. } if COMMANDS.contains(&name.to_lowercase().as_str()))
}

/// Whether the answer of the call has the stored x in it: d(x^2,x) is 14 after x:=7. An integral has it without bounds,
/// and [`over`] has seen those with bounds.
fn slopes(name: &str) -> bool {
	const COMMANDS: [&str; 8] = [
		"derivative",
		"dominantterm",
		"nderivative",
		"tangentline",
		"normalline",
		"taylor",
		"series",
		"impdif",
	];
	name == nspire_math::DERIVATIVE || calculus::is_integral(name) || COMMANDS.contains(&name.to_lowercase().as_str())
}

/// Whether the call takes its variable without a value and has none of it in the answer.
fn frees(name: &str) -> bool {
	["arclen", "domain", "nint"].contains(&name.to_lowercase().as_str())
}

/// Whether `f` has a call that is worked out by itself, with one of `names` in it: d(limit(x*t,t,2),x).
fn runs_inside(f: &MathNode, names: &[&str]) -> bool {
	calculus::holds(f, &|c| {
		let apart = !over(c).is_empty() || top_call(c).as_deref() == Some("expand");
		apart && free_names(c).iter().any(|v| names.iter().any(|n| name_key(n) == *v))
	})
}

fn solves_under_conditions(n: &MathNode) -> bool {
	matches!(n, MathNode::Binary { op: BinaryOp::With, lhs, .. } if solves(lhs))
}

/// Whether `n` is a difference at a place that `given` names: centralDiff(x^2,x)|x=3.
fn at_place(n: &MathNode, given: &MathNode) -> bool {
	let differs = |name: &str| between_places(name) || name.eq_ignore_ascii_case("nderivative");
	let named = |c: &MathNode| condition(c).is_some_and(|(v, _)| over(n).iter().any(|x| nspire_math::same_name(x, v)));
	matches!(n, MathNode::Call { name, .. } if differs(name)) && calculus::holds(given, &named)
}

fn between_places(name: &str) -> bool {
	["centraldiff", "avgrc"].contains(&name.to_lowercase().as_str())
}

/// `n` with names of their own for the `stored` variables of [`over`]: after x:=7 the engine puts 7 into
/// ∫(x^2,x,0,a). An x in the bounds is another one, one in a condition on solutions is not.
fn own_places(n: &MathNode, stored: &dyn Fn(&str) -> bool) -> MathNode {
	let free = |n: &MathNode, by: &MathNode| {
		let taken = over(by).into_iter().filter(|v| stored(v));
		taken.fold(n.clone(), |n, v| {
			let mut own = format!("{v}\u{1}");
			// In the body of h(t):=sum(seq(x*t,x,1,3)) t can be such a name already.
			while calculus::holds(by, &|c| matches!(c, MathNode::Symbol(s) if *s == own)) {
				own.push('\u{1}');
			}
			substitute(&n, v, &MathNode::Symbol(own))
		})
	};
	let own = map_children(n, |c| Ok(own_places(c, stored))).unwrap_or_else(|_| n.clone());
	match (n, own) {
		(MathNode::Call { args: plain, .. }, MathNode::Call { name, mut args }) => {
			// In nSolve(cos(x)=x,x=x) the guess is the stored x.
			let place = |a: &MathNode| match a {
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				} => MathNode::binary(BinaryOp::Eq, free(lhs, n), rhs.as_ref().clone()),
				a => free(a, n),
			};
			let vars = 1..args.len().min(1 + variable_arguments(&name).max(1));
			if let [f, rest @ ..] = args.as_mut_slice() {
				*f = free(f, n);
				for v in &mut rest[..vars.len()] {
					*v = match &*v {
						MathNode::List(all) => MathNode::List(all.iter().map(place).collect()),
						v => place(v),
					};
				}
			}
			let at = |own: &MathNode, plain: &MathNode| match (own, plain) {
				(MathNode::Symbol(v), MathNode::Symbol(x)) if v != x => {
					Some(MathNode::binary(BinaryOp::Eq, own.clone(), plain.clone()))
				}
				_ => None,
			};
			// centralDiff(x^2,x) is the slope at the stored x.
			if between_places(&name) || name.eq_ignore_ascii_case("nderivative") {
				if let Some(at) = args.get(1).and_then(|own| at(own, &plain[1])) {
					args[1] = at;
				}
			} else if slopes(&name) && !(calculus::is_integral(&name) && args.len() == 4) {
				// Also in tangentLine(x^2,x=1).
				let side = |n: &MathNode| match n {
					MathNode::Binary {
						op: BinaryOp::Eq, lhs, ..
					} => lhs.as_ref().clone(),
					n => n.clone(),
				};
				let stored = vars.filter_map(|i| at(&side(&args[i]), &side(&plain[i])));
				if let Some(at) = stored.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b)) {
					return MathNode::binary(BinaryOp::With, MathNode::Call { name, args }, at);
				}
			}
			MathNode::Call { name, args }
		}
		(
			MathNode::Binary {
				op: BinaryOp::With,
				lhs: by,
				rhs: given,
			},
			MathNode::Binary { op, mut lhs, rhs },
		) if solves(by) || at_place(by, given) => {
			// The place of centralDiff(x^2,x)|x=3 is 3, not the stored x.
			if let MathNode::Call { args, .. } = lhs.as_mut()
				&& let Some(place) = args.get_mut(1).filter(|_| !solves(by))
				&& let MathNode::Binary { lhs: own, .. } = &*place
			{
				*place = own.as_ref().clone();
			}
			MathNode::binary(op, *lhs, free(&rhs, by))
		}
		(_, own) => own,
	}
}

/// `n` with the names back that [`own_places`] took.
fn shared_names(n: MathNode) -> MathNode {
	fn shared(n: &MathNode) -> MathNode {
		match n {
			MathNode::Symbol(v) => MathNode::sym(v.trim_end_matches('\u{1}')),
			n => map_children(n, |c| Ok(shared(c))).unwrap_or_else(|_| n.clone()),
		}
	}
	let own = |c: &MathNode| matches!(c, MathNode::Symbol(v) if v.ends_with('\u{1}'));
	if calculus::holds(&n, &own) { shared(&n) } else { n }
}

/// `n` as it leaves the engine. With a name in it that only the engine has, there is no answer. A program has such
/// names in `entry` for its locals.
pub(crate) fn public_names(n: MathNode, entry: &MathNode) -> Result<MathNode, CasError> {
	let n = shared_names(n);
	let given = |v: &str| {
		calculus::holds(
			entry,
			&|c| matches!(c, MathNode::Symbol(s) if nspire_math::same_name(s, v)),
		)
	};
	let own = |v: &str| v.contains(['\u{1}', HELD]) || v.contains('\u{2}') && !given(v);
	let inside = |c: &MathNode| matches!(c, MathNode::Symbol(v) | MathNode::Call { name: v, .. } if own(v));
	match calculus::holds(&n, &inside) {
		true => Err(CasError::Unsupported("engine result: a name of the engine".into())),
		false => Ok(n),
	}
}

/// The names in `n` that need a value: not the k of Σ(k*x,k,1,3), which [`free_names`] has too.
pub(crate) fn open_names(n: &MathNode) -> Vec<String> {
	const NUMBERS: [&str; 5] = ["zeros", "czeros", "nsolve", "nfmin", "nfmax"];
	fn closed(n: &MathNode) -> MathNode {
		let mut n = map_children(n, |c| Ok(closed(c))).unwrap_or_else(|_| n.clone());
		if let MathNode::Call { name, args } = &mut n
			&& let [f, v, rest @ ..] = args.as_mut_slice()
			&& let MathNode::Symbol(k) = &*v
			&& let name = name.to_lowercase()
			&& (NUMBERS.contains(&name.as_str()) || RUNS.contains(&name.as_str()) && !rest.is_empty())
		{
			*f = substitute(f, k, &MathNode::int(1));
			*v = MathNode::int(1);
		}
		n
	}
	free_names(&closed(n))
}

/// The body of a function as it is worked out: what its conditions name can get a value in each call.
fn working_body(body: &MathNode) -> MathNode {
	if has_conditions(body) {
		own_names(body, &|_| true)
	} else {
		body.clone()
	}
}

/// Whether two terms of a series at 0 have the same power of `x`; a logarithm counts as a coefficient.
fn same_power(a: &MathNode, b: &MathNode, x: &MathNode) -> bool {
	fn without_ln(n: &MathNode) -> MathNode {
		match n {
			MathNode::Call { name, .. } if name.eq_ignore_ascii_case("ln") => MathNode::int(1),
			n => map_children(n, |c| Ok(without_ln(c))).unwrap_or_else(|_| n.clone()),
		}
	}
	let ratio = |at: f64| {
		let value = |n: &MathNode| {
			let n = without_ln(n);
			let names = free_names(&n);
			let n = names.iter().zip(3_u8..).fold(n.clone(), |n, (v, k)| {
				let own = free_names(x).contains(v);
				substitute(&n, v, &commands::float(if own { at } else { f64::from(k).sqrt() }))
			});
			value_of(&n, &DisplaySettings::default())
		};
		Some(value(a)? / value(b)?)
	};
	matches!((ratio(0.25), ratio(0.5)), (Some(p), Some(q)) if (p - q).abs() <= 1e-9 * p.abs())
}

/// `n` with the number `value` for each `i`.
fn imaginary_as(n: &MathNode, value: u64) -> MathNode {
	match n {
		MathNode::Constant(Constant::I) => MathNode::int(value),
		other => map_children(other, |c| Ok(imaginary_as(c, value))).unwrap_or_else(|_| other.clone()),
	}
}

/// Replace every occurrence of the variable `var` (case-insensitive) by `value`.
pub(crate) fn substitute(n: &MathNode, var: &str, value: &MathNode) -> MathNode {
	match n {
		MathNode::Symbol(s) if nspire_math::same_name(s, var) => value.clone(),
		other => map_children(other, |c| Ok(substitute(c, var, value))).unwrap_or_else(|_| other.clone()),
	}
}

/// The body of a function with its arguments in, through placeholders: an argument that names another parameter
/// stays as it is.
fn with_arguments(body: &MathNode, params: &[String], args: &[MathNode]) -> MathNode {
	let hold = |i: usize| format!("\u{1}{i}");
	let body = params
		.iter()
		.enumerate()
		.fold(body.clone(), |b, (i, p)| substitute(&b, p, &MathNode::Symbol(hold(i))));
	args.iter()
		.enumerate()
		.fold(body, |b, (i, a)| substitute(&b, &hold(i), a))
}

/// `nDerivative(f,x)|x=a` is `nDerivative(f,x=a)` (the constraint gives the point), and
/// `nfMin(f,x)|a≤x and x≤b` is `nfMin(f,x,a,b)`, a missing bound infinite; so is it for `nSolve`.
fn rewrite_constraint(n: MathNode) -> MathNode {
	// avgRC(f,x=a,h) and centralDiff(f,x=a,h) are the value at a.
	if let MathNode::Call { name, args } = &n
		&& ["avgrc", "centraldiff"].contains(&name.to_lowercase().as_str())
		&& let Some(at) = args.get(1).filter(|a| is_equation(a))
		&& let MathNode::Binary { lhs: x, .. } = at
	{
		let mut free = args.clone();
		free[1] = x.as_ref().clone();
		return MathNode::binary(BinaryOp::With, MathNode::call(name, free), at.clone());
	}
	if let MathNode::Binary {
		op: BinaryOp::With,
		lhs,
		rhs,
	} = &n
		&& let MathNode::Call { name, args } = lhs.as_ref()
		&& ["nfmin", "nfmax", "nsolve"].contains(&name.to_lowercase().as_str())
		&& let [f, x] = args.as_slice()
		&& let MathNode::Symbol(v) = match x {
			MathNode::Binary {
				op: BinaryOp::Eq, lhs, ..
			} => lhs.as_ref(),
			x => x,
		} {
		let mut conds = Vec::new();
		split_and(rhs, &mut conds);
		let (bounds, others): (Vec<_>, Vec<_>) = conds
			.into_iter()
			.partition(|c| !matches!(bounds_of(&[c], v), (None, None)));
		if !bounds.is_empty() {
			let (lo, hi) = bounds_of(&bounds, v);
			let far = MathNode::Constant(Constant::Infinity);
			let lo = lo.unwrap_or_else(|| MathNode::negate(far.clone()));
			let call = MathNode::call(name, vec![f.clone(), x.clone(), lo, hi.unwrap_or(far)]);
			// nfMin((z-x)^2,z)|x=4 and z>5: the other conditions stay.
			return others
				.into_iter()
				.cloned()
				.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
				.map_or(call.clone(), |c| MathNode::binary(BinaryOp::With, call, c));
		}
	}
	if let MathNode::Binary {
		op: BinaryOp::With,
		lhs,
		rhs,
	} = &n
		&& let MathNode::Call { name, args } = lhs.as_ref()
		&& name.eq_ignore_ascii_case("nDerivative")
		&& let (
			Some(MathNode::Symbol(v)),
			MathNode::Binary {
				op: BinaryOp::Eq,
				lhs: var,
				..
			},
		) = (args.get(1), rhs.as_ref())
		&& matches!(var.as_ref(), MathNode::Symbol(w) if w.eq_ignore_ascii_case(v))
	{
		let mut args = args.clone();
		args[1] = rhs.as_ref().clone();
		return MathNode::call(name, args);
	}
	n
}

/// The lower and upper bound that `conds` put on the variable `x`.
fn bounds_of(conds: &[&MathNode], x: &str) -> (Option<MathNode>, Option<MathNode>) {
	let is_x = |n: &MathNode| matches!(n, MathNode::Symbol(v) if v.eq_ignore_ascii_case(x));
	let (mut lo, mut hi) = (None, None);
	for c in conds {
		let MathNode::Binary { op, lhs, rhs } = c else { continue };
		let (bound, below) = match op {
			BinaryOp::Gt | BinaryOp::Ge if is_x(lhs) => (rhs, true),
			BinaryOp::Lt | BinaryOp::Le if is_x(lhs) => (rhs, false),
			BinaryOp::Gt | BinaryOp::Ge if is_x(rhs) => (lhs, false),
			BinaryOp::Lt | BinaryOp::Le if is_x(rhs) => (lhs, true),
			_ => continue,
		};
		*(if below { &mut lo } else { &mut hi }) = Some(bound.as_ref().clone());
	}
	(lo, hi)
}

/// The truth value of a relation of numbers (x=1|x=2 is false) and of an equation with equal sides.
fn settled(r: MathNode, s: &DisplaySettings) -> MathNode {
	let MathNode::Binary { op, lhs, rhs } = &r else {
		return r;
	};
	if *op == BinaryOp::Eq && lhs == rhs {
		return MathNode::Constant(Constant::True);
	}
	if (is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne))
		&& free_names(&r).is_empty()
		&& let Ok(t @ Value::Bool(_)) = evaluate(&r, &nspire_math::eval::NoEnvironment, s)
	{
		return t.to_node();
	}
	// π=3: two constants that differ clearly.
	if matches!(op, BinaryOp::Eq | BinaryOp::Ne)
		&& free_names(&r).is_empty()
		&& let (Some(a), Some(b)) = (value_of(lhs, s), value_of(rhs, s))
		&& (a - b).abs() > 1e-9 * (a.abs() + b.abs())
	{
		return MathNode::Constant(if *op == BinaryOp::Ne {
			Constant::True
		} else {
			Constant::False
		});
	}
	r
}

/// Entries whose complex results are wanted even in Real mode.
fn complex_command(n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| {
		if let MathNode::Call { name, .. } = c {
			found |= matches!(
				name.to_lowercase().as_str(),
				"cfactor" | "csolve" | "czeros" | "cpolyroots"
			);
		}
	});
	found
}

pub(crate) fn done() -> MathNode {
	MathNode::Symbol("Done".into())
}

pub(crate) use nspire_math::name_key;

/// TI's rules for names that can be assigned.
fn check_name(name: &str) -> Result<(), CasError> {
	let lower = name.to_lowercase();
	let reserved = ["ans", "pi", "true", "false", "undef", "done"];
	if name.is_empty() || reserved.contains(&lower.as_str()) || name.chars().next().is_some_and(|c| c.is_ascii_digit())
	{
		return Err(CasError::ti(if name.is_empty() { 140 } else { 870 }));
	}
	Ok(())
}

/// `n|x=1 and y=2` with the numbers put in; `None` for another condition, and one on the variable of an integral.
fn given(n: &MathNode, condition: &MathNode) -> Option<MathNode> {
	match condition {
		MathNode::Binary {
			op: BinaryOp::And,
			lhs,
			rhs,
		} => given(&given(n, lhs)?, rhs),
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} => match (n, &**lhs) {
			(MathNode::Call { args, .. }, MathNode::Symbol(x)) => {
				let bound = matches!(args.get(1), Some(MathNode::Symbol(v)) if v.eq_ignore_ascii_case(x));
				(!bound && free_names(rhs).is_empty()).then(|| substitute(n, x, rhs))
			}
			_ => None,
		},
		_ => None,
	}
}

/// A comparison of numbers without names, with a decimal in it or in Approximate mode.
fn compares_decimals(n: &MathNode, s: &DisplaySettings) -> bool {
	let MathNode::Binary { op, .. } = n else { return false };
	let mut random = false;
	(is_relation(*op) || matches!(op, BinaryOp::Eq | BinaryOp::Ne))
		&& (s.calculation == CalculationMode::Approximate || contains_float(n))
		&& free_names(n).is_empty()
		&& {
			visit(n, &mut |c| {
				random |= matches!(c, MathNode::Call { name, .. } if is_random(name))
			});
			!random
		}
}

/// `rand`, `randInt` and the like, which the fast path answers.
fn is_random(name: &str) -> bool {
	[
		"rand", "randint", "randnorm", "randbin", "randmat", "randsamp", "randpoly",
	]
	.contains(&name.to_lowercase().as_str())
}

/// Whether the entry is certainly symbolic work (skip the fast path).
fn needs_engine(n: &MathNode) -> bool {
	let mut found = matches!(n, MathNode::Binary { op: BinaryOp::With, .. });
	// The fast path ignores the start/end arguments of sum(list,a,b) and product(list,a,b).
	visit(n, &mut |c| {
		if let MathNode::Call { name, args } = c {
			let lower = name.to_lowercase();
			// …and the frequency argument of mean, median, varSamp, … .
			found |= args.len() > 1
				&& matches!(
					lower.as_str(),
					"sum" | "product" | "mean" | "median" | "varsamp" | "varpop" | "stdevsamp" | "stdevpop"
				);
			found |= name.eq_ignore_ascii_case("cumulativeSum");
			// …max/min of a matrix (one value per column).
			found |= matches!(lower.as_str(), "max" | "min") && matches!(args.as_slice(), [MathNode::Matrix(_)]);
		}
	});
	found
}

/// A list or matrix with decimals and with exact elements such as √(2): each keeps its own form.
fn mixed_literal(n: &MathNode) -> bool {
	let items: Vec<&MathNode> = match n {
		MathNode::List(items) => items.iter().collect(),
		MathNode::Matrix(rows) => rows.iter().flatten().collect(),
		_ => return false,
	};
	let mut random = false;
	visit(n, &mut |c| {
		random |= matches!(c, MathNode::Call { name, .. } if is_random(name))
	});
	// Plain numbers and fractions keep their form in the fast path.
	let exact = |c: &&MathNode| {
		let mut irrational = false;
		visit(c, &mut |c| {
			irrational |= matches!(
				c,
				MathNode::Call { .. } | MathNode::Constant(Constant::Pi | Constant::E)
			)
		});
		irrational && !contains_float(c)
	};
	!random && items.iter().any(|c| contains_float(c)) && items.iter().any(exact)
}

/// A list mixing decimal and exact elements as the argument of an element-wise function or a power.
fn mixed_list_argument(n: &MathNode) -> bool {
	let mixed = |l: &MathNode| match l {
		MathNode::List(items) => {
			let float = |i: &MathNode| matches!(i, MathNode::Number(nspire_math::Number::Float(_)));
			items.iter().any(float) && items.iter().any(|i| !float(i))
		}
		_ => false,
	};
	let mut found = false;
	visit(n, &mut |c| match c {
		MathNode::Call { name, args } if args.len() == 1 => {
			let lower = name.to_lowercase();
			let base = lower.trim_end_matches('\u{F005}').trim_end_matches("⁻¹");
			// Rounding functions keep decimals as decimals, which the fast path already does.
			let rounding = matches!(base, "abs" | "floor" | "ceiling" | "int" | "ipart" | "fpart" | "round");
			found |=
				(crate::giac::translate::ELEMENTWISE.contains(&base) || base != lower) && !rounding && mixed(&args[0]);
		}
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} => found |= mixed(lhs) || mixed(rhs),
		_ => {}
	});
	found
}

/// Commands whose result form is the point: Giac's answer is shown without the extra simplification pass.
const FORM_COMMANDS: &[&str] = &[
	"propfrac",
	"expand",
	"factor",
	"cfactor",
	"comdenom",
	"texpand",
	"tcollect",
	"completesquare",
	"polycoeffs",
];

/// Commands whose results TI factors: det is -(98*x^3-55*x^2+12*x-1), avgRC 2*(x+1).
const FACTORED_COMMANDS: &[&str] = &["avgrc", "centraldiff", "nderiv", "det"];

/// Of symbols, these answer in a form of their own: (a^2-a*(b+c)+b^2-b*c+c^2)/3, -(y-z)*(2*y+z).
const FORMED_COMMANDS: &[&str] = &[
	"varpop",
	"varsamp",
	"stdevpop",
	"stdevsamp",
	"polyquotient",
	"polyremainder",
];

/// comDenom with a variable that is not in the expression, which factors it.
fn whole_denominator(n: &MathNode) -> bool {
	match n {
		MathNode::Call { name, args } if name.eq_ignore_ascii_case("comdenom") => {
			matches!(args.as_slice(), [e, MathNode::Symbol(v)] if !free_names(e).contains(&name_key(v)))
		}
		_ => false,
	}
}

/// Commands whose flat vector results are TI lists even when the entry has a matrix.
const LIST_RESULTS: &[&str] = &[
	"mat\u{25B6}list",
	"seq",
	"polyroots",
	"eigvl",
	"cpolyroots",
	"zeros",
	"czeros",
	"linsolve",
];

/// A `≠` among the conditions joined by `and`/`or`.
fn mentions_unequal(n: &MathNode) -> bool {
	match n {
		MathNode::Binary { op: BinaryOp::Ne, .. } => true,
		MathNode::Binary {
			op: BinaryOp::And | BinaryOp::Or,
			lhs,
			rhs,
		} => {
			mentions_unequal(lhs)
				|| mentions_unequal(rhs)
				|| [lhs, rhs].iter().any(|c| top_call(c).as_deref() == Some("solve"))
		}
		_ => false,
	}
}

/// Whether all parts under the `or` compare a name with a number.
fn bounds_alone(n: &MathNode) -> bool {
	let mut terms = Vec::new();
	flatten_op(n, BinaryOp::Or, &mut terms);
	terms.iter().all(|t| {
		matches!(t, MathNode::Binary { op, lhs, rhs }
			if is_relation(*op) && matches!(lhs.as_ref(), MathNode::Symbol(_)) && free_names(rhs).is_empty())
	})
}

/// Relations of one variable with numbers as TI lists them: `x>1 or x<0` is `x<0 or x>1`, and `(x=−2 or x=2) and x>0`
/// is `x=2`.
fn ascending_relations(n: MathNode) -> MathNode {
	if !matches!(
		&n,
		MathNode::Binary {
			op: BinaryOp::And | BinaryOp::Or,
			..
		}
	) {
		return n;
	}
	if calculus::holds(&n, &|c| matches!(c, MathNode::Binary { op: BinaryOp::Ne, .. })) {
		return n;
	}
	let mut names = free_names(&n);
	names.sort();
	names.dedup();
	if names.len() != 1 {
		return n;
	}
	crate::giac::conditions::joined(&n).unwrap_or(MathNode::Constant(Constant::False))
}

/// Conditions on one variable joined by `and`, with a `≠` among them, in the order of their values, as TI lists
/// them: x≠−3 and x≤1.
fn ascending_conditions(n: MathNode) -> MathNode {
	let mut terms = Vec::new();
	flatten_op(&n, BinaryOp::And, &mut terms);
	if terms.len() < 2
		|| !terms
			.iter()
			.any(|t| matches!(t, MathNode::Binary { op: BinaryOp::Ne, .. }))
	{
		return n;
	}
	let approx = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	let key = |t: &MathNode| -> Option<(String, f64)> {
		let MathNode::Binary { op, lhs, rhs } = t else {
			return None;
		};
		let MathNode::Symbol(v) = lhs.as_ref() else { return None };
		if !(is_relation(*op) || *op == BinaryOp::Ne) {
			return None;
		}
		match evaluate(rhs, &nspire_math::eval::NoEnvironment, &approx).ok()? {
			Value::Number(x) => Some((name_key(v), x.to_f64())),
			_ => None,
		}
	};
	let Some(mut keyed) = terms
		.into_iter()
		.map(|t| key(&t).map(|k| (k, t)))
		.collect::<Option<Vec<_>>>()
	else {
		return n;
	};
	if keyed.iter().any(|((v, _), _)| *v != keyed[0].0.0) {
		return n;
	}
	keyed.sort_by(|a, b| a.0.1.total_cmp(&b.0.1));
	keyed
		.into_iter()
		.map(|(_, t)| t)
		.reduce(|a, b| MathNode::binary(BinaryOp::And, a, b))
		.unwrap_or(n)
}

/// Whether an equation stands under `and`/`or`/`xor` (`x=2 and y=2`).
fn logic_equation(n: &MathNode) -> bool {
	match n {
		MathNode::Binary { op: BinaryOp::Eq, .. } => true,
		MathNode::Binary {
			op: BinaryOp::And | BinaryOp::Or | BinaryOp::Xor,
			lhs,
			rhs,
		} => logic_equation(lhs) || logic_equation(rhs),
		_ => false,
	}
}

/// Whether `n` is an equation or has a logical operator in it.
fn has_logic(n: &MathNode) -> bool {
	use BinaryOp::*;
	let mut found = matches!(n, MathNode::Binary { op: Eq, .. });
	visit(n, &mut |c| {
		found |= matches!(
			c,
			MathNode::Binary {
				op: And | Or | Xor | Nor | Nand | Implies | Iff,
				..
			} | MathNode::Prefix { op: PrefixOp::Not, .. }
		);
	});
	found
}

/// The least and the most arguments of TI's functions, from the syntax lines of the Catalog. Without the check some
/// give a number for `sin(1,2)` or `limit(x^2,x)`.
const ARGUMENTS: [(usize, usize, &str); 21] = [
	(0, 0, "getlanginfo"),
	(0, 1, "getkey getvarinfo rand"),
	(
		1,
		1,
		"abs angle approx ceiling char coldim colnorm conj cos cosh cot coth csc csch cumulativesum delvoid diag \
		dim eigvc eigvl exp expr floor fpart getdenom getlockinfo getmode getnum gettype identity imag int ipart \
		isprime isvoid ln mat▶list newlist norm ord real rowdim rownorm sec sech sign sin sinh string tan tanh \
		tcollect texpand trace unitv √",
	),
	(
		1,
		2,
		"approxrational cfactor comdenom cpolyroots det exact expand factor format left list▶mat log max mean \
		median min polycoeffs polydegree polyroots propfrac ref right root rotate round rref setmode shift stdevpop \
		stdevsamp varpop varsamp",
	),
	(1, 3, "invnorm normpdf product sum"),
	(1, 4, "seqn"),
	(1, 5, "submat"),
	(1, usize::MAX, "count piecewise"),
	(
		2,
		2,
		"augment charpoly colaugment countif crossp dbd dbd_dmy dbd_mdy domain dotp eff exp▶list freqtable▶list \
		frequency gcd geompdf intdiv invt invχ² lcm mod ncr newmat nom npr poisspdf polyeval polygcd p▶rx p▶ry randmat \
		randpoly remain r▶pr r▶pθ tmpcnv tpdf warncodes δtmpcnv χ²pdf",
	),
	(
		2,
		3,
		"avgrc binompdf centraldiff d dominantterm geomcdf instring irr libshortcut mid nderivative normalline \
		poisscdf polyquotient polyremainder randbin randint randnorm randsamp simult sumif tangentline",
	),
	(2, 4, "binomcdf fmax fmin iffn nfmax nfmin normcdf nsolve when ∫"),
	(2, 10, "bal"),
	(
		2,
		usize::MAX,
		"completesquare corrmat csolve czeros linsolve solve zeros",
	),
	(3, 3, "desolve fpdf invf mrow rowadd rowswap tcdf χ²cdf"),
	(3, 4, "impdif invbinom invbinomn lim limit npv series taylor"),
	(4, 4, "arclen fcdf interpolate mrowadd nint"),
	(4, 5, "mirr seq"),
	(4, 7, "seqgen tvmfv tvmi tvmn tvmpmt tvmpv"),
	(4, 10, "amorttbl"),
	(5, 5, "constructmat"),
	(6, 7, "euler rk23"),
];

/// TI's error for a built-in function in `n` with too few or too many arguments.
fn argument_count(n: &MathNode) -> Result<(), CasError> {
	let mut wrong = None;
	visit(n, &mut |c| {
		let MathNode::Call { name, args } = c else { return };
		let lower = name.to_lowercase();
		let row = ARGUMENTS
			.iter()
			.find(|(.., names)| names.split_whitespace().any(|n| n == lower));
		let (least, most) = match row {
			_ if name == SUM || name == PRODUCT => (4, 4),
			Some((least, most, _)) => (*least, *most),
			None => return,
		};
		if args.len() < least {
			wrong = Some(930);
		} else if args.len() > most {
			wrong = Some(940);
		}
	});
	wrong.map_or(Ok(()), |code| Err(CasError::ti(code)))
}

/// A string or number where a command takes its variable (`solve(x=1,"a")`, `d(x^2,"a")`, `solve(x=1,2)`): TI's
/// "Argument must be a variable name". Giac would take it, or fail with its own message.
fn string_for_variable(n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| {
		let MathNode::Call { name, args } = c else { return };
		let lower = name.to_lowercase();
		let vars = variable_arguments(name);
		// A number too in the solvers; TI leaves d(9,3) as it is.
		let solver = matches!(
			lower.as_str(),
			"solve" | "csolve" | "zeros" | "czeros" | "nsolve" | "linsolve"
		);
		found |= args.iter().skip(1).take(vars).any(|a| not_a_name(a, solver));
	});
	found
}

/// How many arguments of a built-in from the second on are variables.
fn variable_arguments(name: &str) -> usize {
	match name.to_lowercase().as_str() {
		"impdif" | "desolve" | "rk23" | "euler" | "constructmat" | "seqgen" => 2,
		"solve"
		| "csolve"
		| "zeros"
		| "czeros"
		| "nsolve"
		| "d"
		| "derivative"
		| "∫"
		| "integral"
		| "limit"
		| "lim"
		| "seq"
		| "sumseq"
		| "∑"
		| "prodseq"
		| "∏"
		| "taylor"
		| "series"
		| "fmin"
		| "fmax"
		| "nderiv"
		| "nint"
		| "arclen"
		| "tangentline"
		| "normalline"
		| "dominantterm"
		| "domain"
		| "factor"
		| "cfactor"
		| "expand"
		| "comdenom"
		| "propfrac"
		| "linsolve"
		| "nfmin"
		| "nfmax"
		| "nderivative"
		| "avgrc"
		| "centraldiff"
		| "polycoeffs"
		| "polydegree"
		| "polyroots"
		| "cpolyroots"
		| "completesquare"
		| "charpoly"
		| "seqn"
		| nspire_math::DERIVATIVE => 1,
		_ => 0,
	}
}

/// TI's answer for a relation or a calculation of two values with a string in it: a string is not a number (`"a"=0`
/// is false), two strings have an order, and `"a">0` and `"a"+1` stay as they are.
fn string_answer(n: &MathNode, value: impl Fn(&MathNode) -> MathNode) -> Option<MathNode> {
	let (op, lhs, rhs) = match n {
		MathNode::Binary { op, lhs, rhs } => (*op, lhs, rhs),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => {
			return Some(value(arg))
				.filter(|v| matches!(v, MathNode::Str(_)))
				.map(MathNode::negate);
		}
		_ => return None,
	};
	let (l, r) = (value(lhs), value(rhs));
	let plain = |n: &MathNode| matches!(n, MathNode::Str(_) | MathNode::Number(_));
	if !plain(&l) || !plain(&r) {
		return None;
	}
	match op {
		// TI writes the text first in a sum and the number first in a product.
		BinaryOp::Add if matches!(r, MathNode::Str(_)) => Some(MathNode::binary(op, r, l)),
		BinaryOp::Mul if matches!(r, MathNode::Number(_)) => Some(MathNode::binary(op, r, l)),
		BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Pow => {
			Some(MathNode::binary(op, l, r))
		}
		op if is_relation(op) => Some(MathNode::binary(op, l, r)),
		BinaryOp::Eq => Some(MathNode::Constant(Constant::False)),
		BinaryOp::Ne => Some(MathNode::Constant(Constant::True)),
		_ => None,
	}
}

/// A string, or with `numbers` a number, where a variable belongs (`solve(x=1,2)`, `solve({x+y=2},{1,2})`).
fn not_a_name(a: &MathNode, numbers: bool) -> bool {
	match a {
		MathNode::Str(_) => true,
		MathNode::Number(_) => numbers,
		MathNode::Prefix { op: PrefixOp::Neg, arg } => numbers && matches!(arg.as_ref(), MathNode::Number(_)),
		MathNode::List(items) => items.iter().any(|i| not_a_name(i, numbers)),
		_ => false,
	}
}

fn top_call(n: &MathNode) -> Option<String> {
	match n {
		MathNode::Call { name, .. } => Some(name.to_lowercase()),
		_ => None,
	}
}

/// Whether a flat engine vector in the result should read back as a TI vector: the entry has a matrix (literal or
/// stored) and no list.
fn prefers_vector(n: &MathNode, vars: &[(String, Definition)]) -> bool {
	let (mut lists, mut matrices) = (false, false);
	walk_shapes(n, vars, &mut Vec::new(), &mut lists, &mut matrices);
	matrices && !lists
}

/// `called` holds the functions whose bodies count already.
fn walk_shapes<'v>(
	n: &MathNode,
	vars: &'v [(String, Definition)],
	called: &mut Vec<&'v str>,
	lists: &mut bool,
	matrices: &mut bool,
) {
	let mut walk = |n: &MathNode, lists: &mut bool, matrices: &mut bool| walk_shapes(n, vars, called, lists, matrices);
	{
		match n {
			MathNode::Symbol(name) => {
				let key = name_key(name);
				match vars.iter().find(|(k, _)| *k == key).map(|(_, d)| d) {
					Some(Definition::Value(MathNode::Matrix(_))) => *matrices = true,
					Some(Definition::Value(MathNode::List(_))) => *lists = true,
					_ => {}
				}
			}
			MathNode::List(items) => {
				*lists = true;
				items.iter().for_each(|i| walk(i, lists, matrices));
			}
			MathNode::Matrix(rows) => {
				*matrices = true;
				rows.iter().flatten().for_each(|i| walk(i, lists, matrices));
			}
			MathNode::Call { name, args } => {
				args.iter().for_each(|i| walk(i, lists, matrices));
				let key = name_key(name);
				if let Some((k, Definition::Function { body, .. })) = vars.iter().find(|(k, _)| *k == key)
					&& !called.contains(&k.as_str())
				{
					called.push(k);
					*lists |= top_call(body).is_some_and(|t| LIST_RESULTS.contains(&t.as_str()));
					walk_shapes(body, vars, called, lists, matrices);
				}
			}
			MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => walk(arg, lists, matrices),
			MathNode::Binary { lhs, rhs, .. } => {
				walk(lhs, lists, matrices);
				walk(rhs, lists, matrices);
			}
			MathNode::Index { base, indices } => {
				walk(base, lists, matrices);
				indices.iter().for_each(|i| walk(i, lists, matrices));
			}
			_ => {}
		}
	}
}

pub(crate) fn contains_float(n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| {
		found |= matches!(c, MathNode::Number(nspire_math::Number::Float(_)))
	});
	found
}

/// max/min of a matrix keep each column's own exactness, as list elements do.
fn matrix_per_element(n: &MathNode) -> bool {
	matches!(n, MathNode::Call { name, args } if matches!(name.to_lowercase().as_str(), "max" | "min" | "varsamp" | "varpop" | "stdevsamp" | "stdevpop" | "mean" | "median" | "abs" | "floor" | "ceiling" | "int" | "ipart" | "fpart" | "round") && matches!(args.as_slice(), [MathNode::Matrix(_)]))
}

fn contains_list(n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| found |= matches!(c, MathNode::List(_)));
	found
}

/// TI's `Invalid list or matrix`.
const INVALID_LIST: u16 = 510;

/// `z▶Rect`, `z▶Polar`: the entry names the form of its answer.
fn converts(n: &MathNode) -> bool {
	matches!(
		n,
		MathNode::Binary {
			op: BinaryOp::Convert,
			..
		}
	)
}

/// The Polar format would multiply the factors of x^2+1 again.
fn keeps_factors(n: &MathNode) -> bool {
	match n {
		MathNode::Binary {
			op: BinaryOp::With,
			lhs,
			..
		} => keeps_factors(lhs),
		n => matches!(top_call(n).as_deref(), Some("factor" | "cfactor")),
	}
}

/// A list or matrix with a list or matrix inside: TI has none (equal lists already made a matrix), it refuses
/// `{1,{2,3}}` and a matrix element that is a matrix (Reference Guide, getVarInfo).
fn nested_list(n: &MathNode) -> bool {
	let mut found = false;
	visit(n, &mut |c| {
		let inner = |i: &MathNode| matches!(i, MathNode::List(_) | MathNode::Matrix(_));
		found |= match c {
			MathNode::List(items) => items.iter().any(inner),
			MathNode::Matrix(rows) => rows.iter().flatten().any(inner),
			_ => false,
		}
	});
	found
}

fn mentions_call(n: &MathNode, function: &str) -> bool {
	let mut found = false;
	visit(n, &mut |c| {
		found |= matches!(c, MathNode::Call { name, .. } if name == function)
	});
	found
}

fn has_definite_integral(n: &MathNode) -> bool {
	let mut found = false;
	visit(
		n,
		&mut |c| {
			found |= matches!(c, MathNode::Call { name, args } if name == nspire_math::INTEGRAL && args.len() == 4)
		},
	);
	found
}

/// Free variable names of a result (integration variables excluded), each once.
pub(crate) fn free_names(n: &MathNode) -> Vec<String> {
	let mut names = Vec::new();
	let mut bound = Vec::new();
	visit(n, &mut |c| match c {
		MathNode::Symbol(s) => {
			let key = name_key(s);
			if !names.contains(&key) {
				names.push(key);
			}
		}
		MathNode::Call { name, args }
			if (name == nspire_math::INTEGRAL || name.eq_ignore_ascii_case("nInt")) && args.len() == 4 =>
		{
			if let MathNode::Symbol(v) = &args[1] {
				bound.push(name_key(v));
			}
		}
		_ => {}
	});
	names.retain(|x| !bound.contains(x));
	names
}

/// In how many places of `n` one of `names` stands: two in x^2-2*x.
fn places_of(names: &[String], n: &MathNode) -> usize {
	let free = free_names(n);
	let mut count = 0;
	visit(n, &mut |c| {
		if let MathNode::Symbol(s) = c {
			let key = name_key(s);
			count += usize::from(names.contains(&key) && free.contains(&key));
		}
	});
	count
}

/// The program definition an entry calls, if any.
fn called_program<'a>(n: &MathNode, vars: &'a [(String, Definition)]) -> Option<&'a Definition> {
	let mut found = None;
	visit(n, &mut |c| {
		if let MathNode::Call { name, .. } = c {
			let key = name_key(name);
			if let Some((_, d @ Definition::Program { .. })) = vars.iter().find(|(k, _)| *k == key) {
				found = Some(d);
			}
		}
	});
	found
}

/// Whether a string in `n` holds the engine's name prefix.
fn spells_engine_name(n: &MathNode) -> bool {
	let mut found = false;
	visit(
		n,
		&mut |c| found |= matches!(c, MathNode::Str(t) if t.contains(crate::giac::translate::PREFIX)),
	);
	found
}

/// Call `f` on every node.
pub(crate) fn visit<'n>(n: &'n MathNode, f: &mut dyn FnMut(&'n MathNode)) {
	let mut stack = vec![n];
	while let Some(cur) = stack.pop() {
		f(cur);
		push_children(cur, &mut stack);
	}
}

/// The children of `n`, the last one first.
fn push_children<'n>(n: &'n MathNode, stack: &mut Vec<&'n MathNode>) {
	match n {
		MathNode::List(items) | MathNode::Call { args: items, .. } | MathNode::Statements(items) => {
			stack.extend(items.iter().rev());
		}
		MathNode::Command { args, .. } => stack.extend(args.iter().rev()),
		MathNode::Matrix(rows) => {
			for row in rows.iter().rev() {
				stack.extend(row.iter().rev());
			}
		}
		MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => stack.push(arg),
		MathNode::Binary { lhs, rhs, .. } => {
			stack.push(rhs);
			stack.push(lhs);
		}
		MathNode::Index { base, indices } => {
			stack.extend(indices.iter().rev());
			stack.push(base);
		}
		MathNode::Define { target, body, .. } => {
			stack.push(body);
			stack.push(target);
		}
		_ => {}
	}
}

/// How deep the nodes of `n` stand in each other. Without a recursion: it guards the others.
fn height(n: &MathNode) -> usize {
	let (mut tallest, mut stack, mut below) = (0, vec![(n, 1)], Vec::new());
	while let Some((cur, depth)) = stack.pop() {
		tallest = tallest.max(depth);
		push_children(cur, &mut below);
		stack.extend(below.drain(..).map(|c| (c, depth + 1)));
	}
	tallest
}

/// `n`, or TI's `Resource exhaustion` when it is too tall for the functions that walk it.
fn not_too_tall(n: MathNode) -> Result<MathNode, CasError> {
	if height(&n) > MAX_ANSWER {
		return Err(CasError::ti(673));
	}
	Ok(n)
}

/// `n` with its powers and products of numbers worked out, when it has a decimal below 10^−308 or above 10^308. A
/// large one in a command or a condition is a bound, as good as ∞.
fn with_far_numbers(n: &MathNode, s: &DisplaySettings) -> Result<Option<MathNode>, CasError> {
	fn fold(n: &MathNode, s: &DisplaySettings, bound: bool, far: &mut bool) -> Result<MathNode, CasError> {
		if let MathNode::Number(nspire_math::Number::Float(d)) = n {
			let x = d.to_f64();
			*far |= x == 0.0 && !d.is_zero() || x.is_infinite() && !bound;
			return Ok(n.clone());
		}
		if matches!(n, MathNode::Binary { op, .. } if matches!(op, BinaryOp::Pow | BinaryOp::Mul | BinaryOp::Div))
			&& let Ok(v @ Value::Number(Num::Far(_))) = evaluate(n, &NoEnvironment, s)
		{
			return fold(&v.to_node(), s, bound, far);
		}
		let bound = bound || matches!(n, MathNode::Call { .. } | MathNode::Binary { op: BinaryOp::With, .. });
		map_children(n, |c| fold(c, s, bound, far))
	}
	if s.calculation == CalculationMode::Exact || !contains_float(n) {
		return Ok(None);
	}
	let mut far = false;
	let folded = fold(n, s, false, &mut far)?;
	Ok(far.then_some(folded))
}

/// Rebuild a node with each direct child mapped.
pub(crate) fn map_children(
	n: &MathNode,
	mut f: impl FnMut(&MathNode) -> Result<MathNode, CasError>,
) -> Result<MathNode, CasError> {
	Ok(match n {
		MathNode::List(items) => MathNode::List(items.iter().map(&mut f).collect::<Result<_, _>>()?),
		MathNode::Matrix(rows) => MathNode::Matrix(
			rows.iter()
				.map(|r| r.iter().map(&mut f).collect::<Result<_, _>>())
				.collect::<Result<_, _>>()?,
		),
		MathNode::Call { name, args } => MathNode::Call {
			name: name.clone(),
			args: args.iter().map(&mut f).collect::<Result<_, _>>()?,
		},
		MathNode::Index { base, indices } => MathNode::Index {
			base: Box::new(f(base)?),
			indices: indices.iter().map(&mut f).collect::<Result<_, _>>()?,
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
		other => other.clone(),
	})
}

/// `list[i] := v` / `matrix[i,j] := v` on a stored value.
fn set_element(current: MathNode, idx: &[usize], v: MathNode) -> Result<MathNode, CasError> {
	match (&v, idx) {
		(MathNode::List(_), _) => return Err(CasError::ti(260)),
		(MathNode::Matrix(row), [i]) => {
			// m[1]:=[7,8] sets the row.
			let (MathNode::Matrix(mut rows), [row]) = (current, row.as_slice()) else {
				return Err(CasError::ti(230));
			};
			let old = rows.get_mut(i - 1).filter(|r| r.len() == row.len());
			*old.ok_or_else(|| CasError::ti(230))? = row.clone();
			return Ok(MathNode::Matrix(rows));
		}
		(MathNode::Matrix(_), _) => return Err(CasError::ti(230)),
		_ => {}
	}
	match (current, idx) {
		(MathNode::List(mut items), [i]) => {
			if *i == items.len() + 1 {
				items.push(v);
			} else {
				*items.get_mut(i - 1).ok_or_else(|| CasError::ti(230))? = v;
			}
			Ok(MathNode::List(items))
		}
		(MathNode::Matrix(mut rows), [i, j]) => {
			let cell = rows
				.get_mut(i - 1)
				.and_then(|r| r.get_mut(j - 1))
				.ok_or_else(|| CasError::ti(230))?;
			*cell = v;
			Ok(MathNode::Matrix(rows))
		}
		_ => Err(CasError::ti(230)),
	}
}

fn failure(f: Failure) -> CasError {
	match f {
		Failure::Spawn(e) | Failure::Protocol(e) => CasError::Engine(e),
		Failure::Timeout => CasError::Timeout,
		Failure::Break => CasError::ti(180),
		// A web page: the stack of the browser or the memory ran out.
		Failure::Died if cfg!(target_arch = "wasm32") => CasError::ti(672),
		Failure::Died => CasError::Engine("the engine stopped".into()),
	}
}

/// TI's error for a Giac error message.
fn giac_error(message: &str) -> CasError {
	let m = message.to_lowercase();
	let code = if m.contains("invalid dimension") || m.contains("dimension") {
		240
	} else if m.contains("division by 0") || m.contains("division by zero") {
		250
	} else if m.contains("too few arguments") {
		930
	} else if m.contains("too many arguments") {
		940
	} else if m.contains("parse error") || m.contains("syntax error") {
		return CasError::Unsupported(format!("engine syntax: {message}"));
	} else if m.contains("not invertible") || m.contains("singular") {
		return CasError::Ti(crate::TiError {
			code: 890,
			message: "Singular matrix",
		});
	} else if m.contains("recursion") {
		860
	} else if m.contains("domain__") {
		260
	} else {
		let code = m
			.split_once("code")
			.and_then(|(_, c)| c.split_once("__")?.0.parse().ok());
		code.unwrap_or(40)
	};
	CasError::ti(code)
}

/// TI writes a/2+1/2*𝒊 where solutions have (a+𝒊)/2.
fn parted(n: MathNode) -> MathNode {
	let n = map_children(&n, |c| Ok(parted(c.clone()))).unwrap_or(n);
	let MathNode::Binary {
		op: BinaryOp::Div,
		lhs,
		rhs,
	} = &n
	else {
		return n;
	};
	let i = MathNode::Constant(Constant::I);
	let times = match lhs.as_ref() {
		l if *l == i => MathNode::int(1),
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} if **rhs == i && matches!(lhs.as_ref(), MathNode::Number(_)) => lhs.as_ref().clone(),
		_ => return n,
	};
	if !matches!(rhs.as_ref(), MathNode::Number(_)) {
		return n;
	}
	MathNode::binary(
		BinaryOp::Mul,
		MathNode::binary(BinaryOp::Div, times, rhs.as_ref().clone()),
		i,
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Runs entries in turn and compares each answer (`""`: any).
	fn session(cas: &mut GiacCas, s: &DisplaySettings, entries: &[(&str, &str)]) {
		for (entry, answer) in entries {
			let got = cas.evaluate(&nspire_math::parse(entry).unwrap(), s);
			let got = got.map_or_else(|e| e.display(), |o| nspire_math::to_linear(&o.display));
			assert!(answer.is_empty() || got == *answer, "{entry}: {got}");
		}
	}

	#[test]
	fn an_entry_that_comes_back_to_itself_ends_with_an_error() {
		let run = || {
			let mut cas = GiacCas::with_program(None);
			let s = DisplaySettings::default();
			fn again(cas: &mut GiacCas, s: &DisplaySettings, rounds: &mut u32) -> Result<MathNode, CasError> {
				*rounds += 1;
				std::hint::black_box([0_u8; 1 << 12]);
				cas.expression(&MathNode::int(1), s)?;
				again(cas, s, rounds)
			}
			let mut rounds = 0;
			cas.stack = stack_here();
			let answer = again(&mut cas, &s, &mut rounds);
			assert_eq!(answer, Err(CasError::ti(670)));
			assert!(rounds > 100, "{rounds}");
			// The next entry starts anew.
			session(&mut cas, &s, &[("1+1", "2")]);
		};
		let run = std::thread::Builder::new().stack_size(crate::STACK).spawn(run);
		run.unwrap().join().unwrap();
	}

	/// Stores do not start the engine, and what they queue does not grow; the first entry that needs Giac has all.
	#[test]
	fn stores_reach_the_engine_with_the_next_request() {
		if locate_giac().is_none() {
			eprintln!("skipped: giac is not installed");
			return;
		}
		let s = DisplaySettings::default();
		let mut cas = GiacCas::new();
		for k in 0..200 {
			let value = Definition::Value(MathNode::int(k));
			cas.define("k", value, &s).unwrap();
		}
		let stores = [
			("g(t):=h(t)+k", "Done"),
			("h(t):=t^2", "Done"),
			("l:={1,2.5,-3}", ""),
			("w:=7", "7"),
			("DelVar w", "Done"),
		];
		session(&mut cas, &s, &stores);
		assert!(!cas.engine_running());
		assert_eq!(cas.unsent.len(), 4);
		let uses = [
			// c names x before x has a value.
			("c:=x+1", "x+1"),
			("x:=5", "5"),
			("factor(y^2-c^2)", "(y-6)*(y+6)"),
			("factor(g(y)-k-4)", "(y-2)*(y+2)"),
			("factor(w^2-1)", "(w-1)*(w+1)"),
			// Taken free for a while, by a derivative, a condition and a call.
			("derivative(x^3,x)", "75"),
			("factor(x*y+x)", "5*(y+1)"),
			("factor(y^2-x)|x=9", "(y-3)*(y+3)"),
			("factor(y^2-x+1)", "(y-2)*(y+2)"),
			("DelVar x", "Done"),
			("factor(x^2-c)", "x^2-x-1"),
			("x:=3", "3"),
			("x:=4", "4"),
			("factor(y^2-x)", "(y-2)*(y+2)"),
			("DelVar h", "Done"),
			("h(t):=t^4", "Done"),
			("factor(g(y)-k-1)", "(y-1)*(y+1)*(y^2+1)"),
		];
		session(&mut cas, &s, &uses);
	}

	/// A store that Break stops leaves the old value, for the engine too.
	#[test]
	fn a_break_during_a_store_keeps_the_old_value() {
		if locate_giac().is_none() {
			eprintln!("skipped: giac is not installed");
			return;
		}
		let s = DisplaySettings::default();
		let mut cas = GiacCas::new();
		session(&mut cas, &s, &[("f(t):=t^2+1", "Done")]);
		cas.brk.flag().store(true, std::sync::atomic::Ordering::Relaxed);
		let other = Definition::Value(MathNode::int(5));
		assert_eq!(cas.define("f", other, &s), Err(CasError::ti(180)));
		cas.brk.flag().store(false, std::sync::atomic::Ordering::Relaxed);
		session(&mut cas, &s, &[("expand(f(y+1))", "y^2+2*y+2")]);
	}

	/// A definition that Giac rejects, or that ends it, does not take the others with it.
	#[test]
	fn each_definition_stands_alone() {
		if locate_giac().is_none() {
			eprintln!("skipped: giac is not installed");
			return;
		}
		let s = DisplaySettings::default();
		let ends_giac = format!("tZe:={}1", "(".repeat(300_000));
		for bad in ["tZe:=)", "tZe:=normal(\"a\">0)", "tZe:=diff(x^2,\"a\")", &ends_giac] {
			let mut cas = GiacCas::new();
			session(&mut cas, &s, &[("a:=2", "2")]);
			cas.tell("e", bad.to_owned());
			let entries = [
				("b:=3", "3"),
				("factor(y^2-a^2)", "(y-2)*(y+2)"),
				("factor(y^2-b^2)", "(y-3)*(y+3)"),
			];
			session(&mut cas, &s, &entries);
			assert!(cas.unsent.is_empty());
		}
	}

	/// A solution that a part of the work did not find in its time is not missing without a word.
	#[test]
	fn an_answer_cut_short_has_a_warning() {
		if locate_giac().is_none() {
			eprintln!("skipped: giac is not installed");
			return;
		}
		let s = DisplaySettings::default();
		let entry = nspire_math::parse("solve(x*(a-x-y)=0 and y*(b-x-y)=0,{x,y})").unwrap();
		let mut cas = GiacCas::new();
		cas.show_warnings(true);
		let whole = cas.evaluate(&entry, &s).unwrap().value;
		let mut short = 0;
		for k in 1.. {
			(cas.constants, cas.fails) = ((0, 0), k);
			let r = cas.evaluate(&entry, &s);
			// The entry has fewer requests than that.
			if std::mem::take(&mut cas.fails) > 0 {
				break;
			}
			if let Ok(o) = r
				&& o.value != whole
			{
				short += 1;
				let shown = nspire_math::to_linear(&o.display);
				assert!(o.warnings.contains(&10007), "request {k}: {shown}");
			}
		}
		assert!(short > 0);
	}

	/// Giac 1.9 leaves a freed name in its table after an infinite sum: the next entry has a new engine, with the
	/// variables. A later Giac keeps its engine.
	#[test]
	fn a_worn_engine_is_replaced_before_the_next_entry() {
		if locate_giac().is_none() {
			eprintln!("skipped: giac is not installed");
			return;
		}
		let s = DisplaySettings::default();
		let mut cas = GiacCas::new();
		session(&mut cas, &s, &[("a:=5", "5"), ("factor(x^2-a^2)", "(x-5)*(x+5)")]);
		let id = |cas: &GiacCas| cas.process.as_ref().map(GiacProcess::id);
		let first = id(&cas);
		session(
			&mut cas,
			&s,
			&[("Σ(1/3^k,k,1,4)", "40/81"), ("factor(x^2-4)", "(x-2)*(x+2)")],
		);
		assert_eq!(id(&cas), first);
		session(&mut cas, &s, &[("Σ(1/3^k,k,1,∞)", "1/2")]);
		let worn = cas.raw("wn__()").unwrap() != parse_tree("0").unwrap();
		session(&mut cas, &s, &[("factor(x^2-a^2)", "(x-5)*(x+5)")]);
		assert_eq!(id(&cas) != first, worn);
	}

	/// Break or the time limit while the engine takes the variables: the entry fails, the variables stay.
	#[test]
	fn a_break_keeps_what_the_engine_did_not_get() {
		if locate_giac().is_none() {
			eprintln!("skipped: giac is not installed");
			return;
		}
		let s = DisplaySettings::default();
		let mut cas = GiacCas::new();
		session(
			&mut cas,
			&s,
			&[("factor(y^2-1)", "(y-1)*(y+1)"), ("a:=2", "2"), ("DelVar q", "Done")],
		);
		cas.brk.trigger();
		assert!(matches!(cas.giac("tZa", &s), Err(e) if e.code() == 180));
		assert!(!cas.engine_running());
		session(&mut cas, &s, &[("factor(y^2-a^2)", "(y-2)*(y+2)")]);
		// A value that Giac has to work out is the store's: its time limit too.
		cas.set_timeout(Duration::from_millis(300));
		let long = nspire_math::parse("nInt(nInt(@e^(-x*y)/√(x^2-y^2),y,-x,x),x,0,1)").unwrap();
		let stored = cas.define("z", Definition::Value(long), &s);
		assert!(matches!(stored, Err(e) if e.code() == 180), "{:?}", cas.find("z"));
		cas.set_timeout(DEFAULT_TIMEOUT);
		session(&mut cas, &s, &[("z", "z"), ("factor(z^2-a^2)", "(z-2)*(z+2)")]);
	}

	/// An engine that the system ends (memory, a crash) costs no answer and no variable.
	#[test]
	fn an_engine_that_ends_is_started_again() {
		if locate_giac().is_none() {
			eprintln!("skipped: giac is not installed");
			return;
		}
		let s = DisplaySettings::default();
		let mut cas = GiacCas::new();
		for (entry, answer) in [
			("a:=√(8)", "2*√(2)"),
			("h(t):=t^2+a", "Done"),
			("h(y)", "y^2+2*√(2)"),
			// A store, a store of a value with a name in it, a new value for a variable, and a deletion.
			("b:=5", "5"),
			("c:=q+1", "q+1"),
			("b:=b+1", "6"),
			("DelVar c", "Done"),
			("{b,c}", "{6,c}"),
			// A variable taken free for one command, a statistics command, a random number.
			("y:=3", "3"),
			("d(y^2,y)", "6"),
			("LinRegMx {1,2,3},{2,4,6}", "Done"),
			("stat.RegEqn(q)", "2.*q"),
			("RandSeed 1", "Done"),
			("r:=rand()", ""),
			("RandSeed 1", "Done"),
			("factor((rand()-r)*z+z^2+z)", "z*(z+1.)"),
		] {
			let n = nspire_math::parse(entry).unwrap();
			let got = cas.evaluate(&n, &s).map(|o| nspire_math::to_linear(&o.display));
			let got = got.unwrap_or_else(|e| e.display());
			assert!(answer.is_empty() || got == answer, "{entry}: {got}");
			if let Some(p) = &cas.process {
				let pid = p.id().to_string();
				let killed = std::process::Command::new("kill").args(["-9", &pid]).status();
				assert!(killed.is_ok_and(|k| k.success()), "{entry}");
			}
		}
	}
}
