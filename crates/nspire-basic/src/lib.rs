//! TI-Basic for Nspire Desktop: what TI-Nspire's Program Editor checks and its Calculator runs.
//!
//! - [`compile`] is TI's Check Syntax: it splits a `Prgm` or `Func` body into statements, matches the blocks
//!   (`If/Then/ElseIf/Else/EndIf`, `For`, `While`, `Loop`, `Try/Else/EndTry`) and reports TI 6.3's messages at
//!   the line (`Expected EndIf but found a different End statement`, `Missing If..Then`, …). Expressions are
//!   parsed by [`nspire_math::parse`].
//! - [`run_entry`] evaluates a Calculator entry: a stored program runs statement by statement, a stored `Func`
//!   block is called wherever an expression names it, and everything else goes to [`nspire_cas::Cas`], which holds
//!   the problem's variables. `Local` variables and parameters live in the interpreter; stores to other names go
//!   to the CAS (a function may change only its locals, as in TI).
//! - [`Io`] is what a program asks of the application: `Disp` lines, the `Request`, `RequestStr` and `Text`
//!   dialogs, the drawing screen, and Break.

mod draw;
mod error;
mod output;
mod parse;
mod run;

pub use draw::{Draw, Point};
pub use error::Error;
pub use output::{LINE_CHARS, MAX_LINES, Shown, cut, output_lines, output_tree};
pub use parse::{Code, compile, indent_levels};
pub use run::{Interpreter, Io, NoIo, STACK, check, run_entry};

#[cfg(test)]
mod tests;
