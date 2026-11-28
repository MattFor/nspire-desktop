//! TI's special characters: the private-use code points TI writes into documents and their Unicode stand-ins.
//!
//! The table was built by rendering every private-use glyph of TI's own math font (black-box, the font file
//! was only drawn, never decoded) and by matching the glyphs against the code points found in real documents.

/// Negation sign TI writes into documents (U+2212). Subtraction is ASCII `-`.
pub const NEGATE: char = '\u{2212}';
/// TI's exponent mark, "times ten to the" (typed `E` or `@E`).
pub const EE: char = '\u{F000}';
/// Radian mark (typed `@r`).
pub const RADIAN: char = '\u{F001}';
/// Transpose mark (typed `@t`).
pub const TRANSPOSE: char = '\u{F002}';
/// Superscript `⁻¹` in `sin⁻¹`, `tan⁻¹`, …
pub const INVERSE: char = '\u{F005}';
/// The italic d of the derivative template `d(f,x)`.
pub const DERIVATIVE: char = '\u{F008}';
/// The imaginary unit (typed `@i`).
pub const IMAG: char = '\u{F02F}';
/// Euler's number e (typed `@e`).
pub const EULER: char = '\u{F03F}';
/// Gradian mark (typed `@g`).
pub const GRADIAN: char = '\u{F040}';
/// Prefix of arbitrary real constants `c1, c2, …` (typed `@c1`).
pub const ARB_REAL: char = '\u{F041}';
/// Prefix of arbitrary integer constants `n1, n2, …` (typed `@n1`).
pub const ARB_INT: char = '\u{F042}';

/// One private-use character of TI's math font.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PuaChar {
	/// The code point TI stores.
	pub code: char,
	/// What it is.
	pub name: &'static str,
	/// A Unicode rendering for fonts without TI's glyphs.
	pub unicode: &'static str,
	/// TI's computer-keyboard shortcut, when there is one.
	pub typed: Option<&'static str>,
}

/// Every private-use code point with a math glyph in TI's font (U+F100 and up are UI icons and not listed).
pub const PUA_TABLE: &[PuaChar] = &[
	PuaChar {
		code: EE,
		name: "exponent mark (times ten to the)",
		unicode: "\u{1D07}",
		typed: Some("@E"),
	},
	PuaChar {
		code: RADIAN,
		name: "radian mark",
		unicode: "\u{02B3}",
		typed: Some("@r"),
	},
	PuaChar {
		code: TRANSPOSE,
		name: "transpose",
		unicode: "\u{1D40}",
		typed: Some("@t"),
	},
	PuaChar {
		code: '\u{F003}',
		name: "x bar (sample mean of x)",
		unicode: "x\u{0304}",
		typed: None,
	},
	PuaChar {
		code: '\u{F004}',
		name: "y bar (sample mean of y)",
		unicode: "y\u{0304}",
		typed: None,
	},
	PuaChar {
		code: INVERSE,
		name: "superscript minus one (inverse function)",
		unicode: "\u{207B}\u{00B9}",
		typed: None,
	},
	PuaChar {
		code: '\u{F006}',
		name: "pi (alternate glyph)",
		unicode: "\u{03C0}",
		typed: None,
	},
	PuaChar {
		code: DERIVATIVE,
		name: "derivative d",
		unicode: "\u{1D451}",
		typed: Some("derivative("),
	},
	PuaChar {
		code: '\u{F021}',
		name: "letter F (alternate glyph, use unknown)",
		unicode: "F",
		typed: None,
	},
	PuaChar {
		code: IMAG,
		name: "imaginary unit",
		unicode: "\u{1D48A}",
		typed: Some("@i"),
	},
	PuaChar {
		code: EULER,
		name: "Euler's number",
		unicode: "\u{212F}",
		typed: Some("@e"),
	},
	PuaChar {
		code: GRADIAN,
		name: "gradian mark",
		unicode: "\u{1D4D}",
		typed: Some("@g"),
	},
	PuaChar {
		code: ARB_REAL,
		name: "arbitrary constant c",
		unicode: "\u{1D450}",
		typed: Some("@c"),
	},
	PuaChar {
		code: ARB_INT,
		name: "arbitrary integer n",
		unicode: "\u{1D45B}",
		typed: Some("@n"),
	},
	PuaChar {
		code: '\u{F043}',
		name: "subscript n",
		unicode: "\u{2099}",
		typed: None,
	},
	PuaChar {
		code: '\u{F044}',
		name: "p hat (sample proportion)",
		unicode: "p\u{0302}",
		typed: None,
	},
	PuaChar {
		code: '\u{F045}',
		name: "subscript 10 (log base)",
		unicode: "\u{2081}\u{2080}",
		typed: None,
	},
	PuaChar {
		code: '\u{F046}',
		name: "small capital L (list marker)",
		unicode: "\u{029F}",
		typed: None,
	},
];

/// The table entry for a private-use code point.
pub fn pua(code: char) -> Option<&'static PuaChar> {
	PUA_TABLE.iter().find(|p| p.code == code)
}

/// TI text with every known private-use character replaced by its Unicode rendering, for display with ordinary
/// fonts. Unknown private-use characters are kept.
pub fn to_unicode(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		match pua(c) {
			Some(p) => out.push_str(p.unicode),
			None => out.push(c),
		}
	}
	out
}

/// Whether `c` can start a name.
pub(crate) fn is_name_start(c: char) -> bool {
	// π, ℯ and 𝒊 are single-character symbols, the modifier letters are TI's marks: none of them join names.
	(c.is_alphabetic() && !matches!(c, 'π' | 'ℯ' | '𝒊' | 'ⅈ' | 'ᴇ' | 'ʳ' | 'ᵍ' | 'ᵀ'))
		|| matches!(c, '\u{F003}' | '\u{F004}' | '\u{F006}' | '\u{F021}')
		|| matches!(c, ARB_REAL | ARB_INT | '\u{F043}' | '\u{F044}' | '\u{F046}')
		|| is_unknown_pua(c)
}

/// Whether `c` can continue a name (besides `.`, `\` and `▶`, which need context).
pub(crate) fn is_name_char(c: char) -> bool {
	is_name_start(c)
		|| c.is_ascii_digit()
		|| c == '_'
		|| ('\u{2080}'..='\u{2089}').contains(&c)
		|| matches!(c, '²' | '³' | INVERSE | '\u{F045}')
}

/// Private-use characters TI's font has no math glyph for: kept as name characters so they survive.
fn is_unknown_pua(c: char) -> bool {
	('\u{E000}'..='\u{F8FF}').contains(&c) && pua(c).is_none()
}
