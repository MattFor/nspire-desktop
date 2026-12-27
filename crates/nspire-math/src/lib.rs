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
pub mod clock;
pub mod edit;
pub mod eval;
pub mod format;
pub mod layout;
mod lexer;
#[cfg(any(test, target_arch = "wasm32"))]
pub mod mathml;
mod node;
mod parser;
mod printer;
pub mod r2d;
pub mod random;
mod reserved;
pub mod units;

pub use lexer::ti_spelling;
pub use node::{
	BinaryOp, BlockKind, Constant, DERIVATIVE, Decimal, INTEGRAL, LibraryAccess, MathNode, Number, PRODUCT, PostfixOp,
	PrefixOp, Radix, SQRT, SUM, Template, prec,
};
pub use parser::{ParseError, parse};
pub use printer::{Notation, PrintOptions, number_to_linear, to_linear, to_linear_with};
pub use reserved::{Reserved, reserved};

/// The form of a variable's name to compare, as TI folds it: small letters, Greek and accented ones too. After the
/// point of a group Σ stays, since `stat.Σx` and `stat.σx` are two results. TI's own F (U+F021, in `stat.F`) is `f`.
pub fn name_key(name: &str) -> String {
	let point = name.find('.').unwrap_or(name.len());
	let mut key = String::with_capacity(name.len());
	for (i, c) in name.char_indices() {
		match c {
			'\u{F021}' => key.push('f'),
			'Σ' if i > point => key.push(c),
			_ => key.extend(c.to_lowercase()),
		}
	}
	key
}

/// Whether both spellings name one variable ([`name_key`]).
pub fn same_name(a: &str, b: &str) -> bool {
	a.eq_ignore_ascii_case(b) || !(a.is_ascii() && b.is_ascii()) && name_key(a) == name_key(b)
}

#[cfg(test)]
mod tests {
	use super::same_name;

	/// Pairs that TI 6.3 takes for one variable, and for two.
	#[test]
	fn names_fold_as_ti_folds_them() {
		for (a, b) in [
			("AB", "ab"),
			("Σa", "σa"),
			("aΣ", "aσ"),
			("aΣ.x", "aσ.x"),
			("Θ", "θ"),
			("Δx", "δx"),
			("É", "é"),
			("Β₁", "β₁"),
			("ab.Αy", "ab.αy"),
			("ab.Δt", "ab.δt"),
			("Stat.ΣX", "stat.Σx"),
			("stat.\u{F021}", "stat.f"),
		] {
			assert!(same_name(a, b), "{a} {b}");
		}
		for (a, b) in [
			("stat.Σx", "stat.σx"),
			("ab.Σy", "ab.σy"),
			("a", "α"),
			("e", "é"),
			("stat.r", "stat.r²"),
		] {
			assert!(!same_name(a, b), "{a} {b}");
		}
	}
}
