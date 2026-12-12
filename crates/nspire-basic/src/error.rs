//! Errors of TI-Basic programs: TI's catalogue through [`CasError`], plus the CX II block messages.
//!
//! The messages are TI 6.3's own (its engine string table); the codes of the CX II messages are the guide's
//! nearest older code **\[inferred\]**: the guide gives the new messages without codes (RG p. 259-260).

use nspire_cas::{CasError, TiError};
use std::fmt;

const fn ti(code: u16, message: &'static str) -> CasError {
	CasError::Ti(TiError { code, message })
}

/// TI's message (string table `phoenix/math` 1326); its error code is not known.
pub(crate) const DISPAT_LINE: CasError = ti(260, "DispAt line number must be between 1 and 8.");
pub(crate) const CONDITION: CasError = ti(20, "A conditional statement did not resolve to TRUE or FALSE");
pub(crate) const ELSE_OUTSIDE: CasError = ti(280, "Else invalid outside of blocks: If..Then..EndIf or Try..EndTry");
pub(crate) const ELSEIF_OUTSIDE: CasError = ti(280, "ElseIf invalid outside of block: If..Then..EndIf");
pub(crate) const THEN_OUTSIDE: CasError = ti(740, "Then invalid outside of block: If..EndIf");
pub(crate) const THEN_MISSING: CasError = ti(740, "Then missing in block: ElseIf..");
pub(crate) const ELSE_MISSING_TRY: CasError = ti(290, "Else missing in block: Try..EndTry");
pub(crate) const MISSING_IF: CasError = ti(740, "Missing If..Then");
pub(crate) const MISSING_FOR: CasError = ti(730, "Missing For");
pub(crate) const MISSING_WHILE: CasError = ti(730, "Missing While");
pub(crate) const MISSING_LOOP: CasError = ti(730, "Missing Loop");
pub(crate) const MISSING_TRY: CasError = ti(730, "Missing Try");
pub(crate) const EXPECTED_ENDIF: CasError = ti(730, "Expected EndIf but found a different End statement");
pub(crate) const EXPECTED_ENDFOR: CasError = ti(730, "Expected EndFor but found a different End statement");
pub(crate) const EXPECTED_ENDWHILE: CasError = ti(730, "Expected EndWhile but found a different End statement");
pub(crate) const EXPECTED_ENDLOOP: CasError = ti(730, "Expected EndLoop but found a different End statement");
pub(crate) const EXPECTED_ENDTRY: CasError = ti(730, "Expected EndTry but found a different End statement");
pub(crate) const BLOCK: CasError = ti(730, "Missing start or end of block syntax");
pub(crate) const INVALID_LABEL: CasError = ti(1020, "Invalid label");
pub(crate) const RECURSION: CasError = ti(860, "Recursion too deep");
pub(crate) const LOW_MEMORY: CasError = ti(670, "Low Memory");

/// A parse error as TI shows it: its own `Missing …` messages, anything else `Syntax error`.
pub(crate) fn syntax(message: &str) -> CasError {
	let code = match message {
		"Missing (" => 680,
		"Missing )" | "Too many )" => 690,
		"Missing \"" => 700,
		"Missing ]" => 710,
		"Missing }" => 720,
		_ => 910,
	};
	CasError::ti(code)
}

/// An error of a program or function, and where it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
	/// TI's error (`errCode` is [`CasError::code`]).
	pub error: CasError,
	/// The body line (0-based, the first line after `Prgm`/`Func`) the error is on, when known.
	pub line: Option<usize>,
	/// The program or function the line belongs to, when the error came from a called one.
	pub program: Option<String>,
}

impl From<CasError> for Error {
	fn from(error: CasError) -> Self {
		Error {
			error,
			line: None,
			program: None,
		}
	}
}

impl fmt::Display for Error {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		self.error.fmt(f)
	}
}

impl std::error::Error for Error {}
