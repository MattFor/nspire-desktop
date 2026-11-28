//! TI-Nspire math for Nspire Desktop.
//!
//! One expression tree, [`MathNode`], and everything that reads, writes, shows or evaluates it:
//!
//! - [`parse`] / [`to_linear`]: TI's linear syntax, as typed and as stored in `.tns` documents
//!   (`sym` values, Calculator `sp:entr`/`sp:disp`, spreadsheet formulas, `pe:laststoredexpr`).
//! - [`r2d`]: the r2dtotree `0el` XML of Notes math boxes, `sp:intr`/`sp:auth` and the Program Editor.
//! - [`format`](mod@format): TI's result display (Float/Fix digits, exponent formats, bases, complex forms) driven by
//!   [`format::DisplaySettings`], the document settings.
//! - [`chars`]: TI's private-use characters and their Unicode renderings.
//! - [`units`]: the built-in units and physical constants.
//! - [`eval`]: a native numeric evaluator for concrete values and graph sampling (not a CAS).
//! - [`layout`]: toolkit-independent 2D layout (boxes, baselines, strokes) from a font-metrics callback.
//! - [`edit`]: the structural 2D editor (caret, TI's typing rules, templates) over its own rows, read and written as
//!   linear text.
//!
//! ```
//! use nspire_math::{parse, to_linear};
//! let node = parse("solve(x^2=2,x)|x>0")?;
//! assert_eq!(to_linear(&node), "solve(x^2=2,x)|x>0");
//! // Typed text comes out in TI's document form.
//! assert_eq!(to_linear(&parse("-1/3+2*@i")?), "\u{2212}1/3+2*\u{F02F}");
//! # Ok::<(), nspire_math::ParseError>(())
//! ```

pub mod chars;
pub mod edit;
pub mod eval;
pub mod format;
pub mod layout;
mod lexer;
mod node;
mod parser;
mod printer;
pub mod r2d;
pub mod units;

pub use node::{
	BinaryOp, BlockKind, Constant, DERIVATIVE, Decimal, INTEGRAL, LibraryAccess, MathNode, Number, PRODUCT, PostfixOp,
	PrefixOp, Radix, SQRT, SUM, Template, prec,
};
pub use parser::{ParseError, parse};
pub use printer::{Notation, PrintOptions, number_to_linear, to_linear, to_linear_with};
