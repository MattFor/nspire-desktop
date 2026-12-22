//! The computer-algebra layer of Nspire Desktop: what TI-Nspire's Calculator, Graphs, Program Editor and Notes
//! math boxes evaluate.
//!
//! - [`Cas`] is the interface the applications use: evaluate an entry in a problem's context under the document
//!   settings, define and delete variables, functions and programs, Break, reset.
//! - [`GiacCas`] implements it with Giac 2.0 (GPL-3) as a **separate process** over pipes, never linked: the
//!   stock `giac` CLI in its TI-89 dialect (`maple_mode(3)`), a serializer prelude written in Giac's own language,
//!   and a translation layer in both directions. TI text never reaches Giac and Giac's printed output is never
//!   shown: results come back as a tree and are displayed through [`nspire_math::format`].
//! - Before Giac, entries try the **fast path** ([`nspire_math::eval`]) for pure numeric work, and TI's **own
//!   commands** that Giac lacks or computes differently ([`commands`]): finance, statistics with `stat.*`
//!   variables, distributions and tests, bitwise operations and bases, `▶` conversions, void handling.
//! - Errors are TI's ([`error::CATALOGUE`]); anything the layer cannot translate is reported as
//!   [`CasError::Unsupported`], never as engine output.
//!
//! ```no_run
//! use nspire_cas::{Cas, GiacCas};
//! use nspire_math::{format::DisplaySettings, parse, to_linear};
//! let mut cas = GiacCas::new();
//! let s = DisplaySettings::default();
//! let out = cas.evaluate(&parse("solve(x^2=2,x)")?, &s)?;
//! assert_eq!(to_linear(&out.display), "x=\u{2212}√(2) or x=√(2)");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod commands;
pub mod compat;
mod engine;
pub mod error;
mod giac;
pub mod realfn;

pub use engine::GiacCas;
pub use error::{CasError, TiError};
pub use giac::process::{BreakHandle, locate_giac};

use nspire_math::format::DisplaySettings;
use nspire_math::{BlockKind, LibraryAccess, MathNode};

/// Stack of a thread that evaluates entries. The standard 2 MiB of a new thread end in a sum of some 300 terms in a
/// debug build; an answer up to 4000 terms takes 32 MiB there.
pub const STACK: usize = 64 << 20;

/// The result of one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
	/// The result as computed (14 significant digits for approximate numbers), stored in `Ans` and variables.
	pub value: MathNode,
	/// What the history shows (`sp:disp`): [`nspire_math::format::format_result`] of the value.
	pub display: MathNode,
	/// The full-precision form (`sp:full`): [`nspire_math::format::format_full`] of the value.
	pub full: MathNode,
	/// TI's codes of the warnings (10003 is "Questionable accuracy"); [`error::WARNINGS`] has their texts.
	pub warnings: Vec<u16>,
}

/// A value in a problem's symbol table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Definition {
	/// A variable's value.
	Value(MathNode),
	/// A single-expression function `f(x,y)=body`, also defined in the engine so CAS commands can call it.
	Function {
		/// Parameter names.
		params: Vec<String>,
		/// The body.
		body: MathNode,
	},
	/// A `Func … EndFunc` or `Prgm … EndPrgm` block. Only the TI-Basic interpreter runs these; an entry that calls
	/// one fails with error 580 "Invalid program reference" unless the interpreter handled the call first.
	Program {
		/// `Func` or `Prgm`.
		kind: BlockKind,
		/// Parameter names.
		params: Vec<String>,
		/// The statements, as source lines.
		lines: Vec<String>,
	},
}

/// A variable of a problem: its lowercase name, its definition, its library access (`Define LibPub`) and whether it
/// is locked.
pub type Variable = (String, Definition, Option<LibraryAccess>, bool);

/// A computer-algebra system with TI-Nspire semantics, holding one problem's variables.
///
/// Problems are variable scopes: give each problem its own instance. Names are case-insensitive, as in TI.
pub trait Cas {
	/// Evaluate one Calculator entry: an expression, `Define`, `:=`, `→`, a command such as `DelVar` or
	/// `LinRegMx`, or statements joined with `:`. Ctrl+Enter is `settings` with Approximate calculation mode.
	/// Long answers need a thread with [`STACK`].
	fn evaluate(&mut self, entry: &MathNode, settings: &DisplaySettings) -> Result<Outcome, CasError>;

	/// Store a definition (TI's `Define`, `:=`, `→`), replacing any previous one.
	fn define(&mut self, name: &str, definition: Definition, settings: &DisplaySettings) -> Result<(), CasError>;

	/// Whether an entry or a program may store under `name`: a built-in one is TI's error, `function` for a function's
	/// name. One that the document has all the same, from an older version of the app, stays in use.
	///
	/// # Errors
	/// TI's error for the name.
	fn check_store(&self, name: &str, function: u16) -> Result<(), CasError> {
		use nspire_math::{Reserved, reserved};
		// A program's own names for its locals are longer.
		let long = |part: &str| part.chars().count() > 16 && !part.contains(char::is_control);
		let code = match reserved(name) {
			_ if self.definition(name).is_some() => return Ok(()),
			Some(Reserved::Function) => function,
			Some(Reserved::Command) => 910,
			_ if name.eq_ignore_ascii_case("ans") => 1080,
			_ if name.split(['.', '\\']).any(long) => 990,
			_ => return Ok(()),
		};
		Err(CasError::ti(code))
	}

	/// Delete a variable (`DelVar`). Returns whether it existed.
	fn delete(&mut self, name: &str) -> Result<bool, CasError>;

	/// The current definition of a name.
	fn definition(&self, name: &str) -> Option<&Definition>;

	/// All definitions, in definition order, by their lowercase names.
	fn definitions(&self) -> Vec<(String, Definition)>;

	/// A handle that interrupts a running evaluation from another thread (TI's Break key).
	fn break_handle(&self) -> BreakHandle;

	/// Forget every variable and restart the engine (a new problem).
	fn reset(&mut self);

	/// Evaluate with temporary local variables (TI-Basic `Local`, function parameters): each local shadows a
	/// variable of the same name for this evaluation only.
	fn evaluate_with_locals(
		&mut self,
		entry: &MathNode,
		settings: &DisplaySettings,
		locals: &[(String, MathNode)],
	) -> Result<Outcome, CasError> {
		let saved: Vec<(String, Option<Definition>)> = locals
			.iter()
			.map(|(n, _)| (n.clone(), self.definition(n).cloned()))
			.collect();
		let mut result = Ok(());
		for (name, value) in locals {
			result = result.and_then(|()| self.define(name, Definition::Value(value.clone()), settings));
		}
		let out = result.and_then(|()| self.evaluate(entry, settings));
		for (name, old) in saved.into_iter().rev() {
			let restored = match old {
				Some(def) => self.define(&name, def, settings),
				None => self.delete(&name).map(|_| ()),
			};
			if let (Err(e), Ok(_)) = (restored, &out) {
				return Err(e);
			}
		}
		out
	}
}
