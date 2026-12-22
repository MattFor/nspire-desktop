//! Errors of TI-Basic programs: TI's catalogue through [`CasError`], plus the CX II block messages.
//!
//! Messages and codes are TI 6.3's own: the table its engine maps `errCode` to a message with.

use nspire_cas::{CasError, TiError};
use std::fmt;

const fn ti(code: u16, message: &'static str) -> CasError {
	CasError::Ti(TiError { code, message })
}

/// TI's message (string table `phoenix/math` 1326) and errCode.
pub(crate) const DISPAT_LINE: CasError = ti(1390, "DispAt line number must be between 1 and 8.");
pub(crate) const CONDITION: CasError = ti(20, "A conditional statement did not resolve to TRUE or FALSE");
pub(crate) const ELSE_OUTSIDE: CasError = ti(280, "Else invalid outside of blocks: If..Then..EndIf or Try..EndTry");
pub(crate) const ELSEIF_OUTSIDE: CasError = ti(285, "ElseIf invalid outside of block: If..Then..EndIf");
pub(crate) const THEN_OUTSIDE: CasError = ti(290, "Then invalid outside of block: If..EndIf");
pub(crate) const THEN_MISSING: CasError = ti(740, "Then missing in block: ElseIf..");
pub(crate) const ELSE_MISSING_TRY: CasError = ti(736, "Else missing in block: Try..EndTry");
pub(crate) const MISSING_IF: CasError = ti(731, "Missing If..Then");
pub(crate) const MISSING_FOR: CasError = ti(732, "Missing For");
pub(crate) const MISSING_WHILE: CasError = ti(733, "Missing While");
pub(crate) const MISSING_LOOP: CasError = ti(734, "Missing Loop");
pub(crate) const MISSING_TRY: CasError = ti(735, "Missing Try");
pub(crate) const EXPECTED_ENDIF: CasError = ti(741, "Expected EndIf but found a different End statement");
pub(crate) const EXPECTED_ENDFOR: CasError = ti(742, "Expected EndFor but found a different End statement");
pub(crate) const EXPECTED_ENDWHILE: CasError = ti(743, "Expected EndWhile but found a different End statement");
pub(crate) const EXPECTED_ENDLOOP: CasError = ti(744, "Expected EndLoop but found a different End statement");
pub(crate) const EXPECTED_ENDTRY: CasError = ti(745, "Expected EndTry but found a different End statement");
pub(crate) const BLOCK: CasError = ti(730, "Missing start or end of block syntax");
pub(crate) const INVALID_LABEL: CasError = ti(500, "Invalid label");
pub(crate) const RECURSION: CasError = ti(860, "Recursion too deep");
pub(crate) const LOW_MEMORY: CasError = ti(670, "Low Memory");
pub(crate) const DRAW_CLEAR: CasError = ti(1420, "Clear accepts either 0 or 4 arguments");
pub(crate) const DRAW_UNAVAILABLE: CasError = ti(
	1430,
	"Draw commands are only available on the handheld and in handheld view on desktop",
);
pub(crate) const REQUEST_IN_GRAPHICS: CasError = ti(1440, "Request cannot be executed in graphics mode");
pub(crate) const REQUESTSTR_IN_GRAPHICS: CasError = ti(1450, "RequestStr cannot be executed in graphics mode");
pub(crate) const TEXT_IN_GRAPHICS: CasError = ti(1460, "Text cannot be executed in graphics mode");
pub(crate) const DRAW_SIZE: CasError = ti(1470, "Width and height cannot be negative");
pub(crate) const DRAW_RADIUS: CasError = ti(1480, "Radius cannot be negative");
pub(crate) const DRAW_SHAPE: CasError = ti(1490, "Shape values must be between 1 and 13");
pub(crate) const DRAW_COLOR: CasError = ti(1500, "Values for Red, Green, Blue must be between 0 and 255");
pub(crate) const DRAW_STYLE: CasError = ti(1510, "Pen style must be between 1 and 3");
pub(crate) const DRAW_THICKNESS: CasError = ti(1520, "Pen thickness must be between 1 and 3");
pub(crate) const DRAW_POINTS: CasError = ti(
	1530,
	"Number of x-coordinates does not match the number of y-coordinates",
);
pub(crate) const DRAW_WINDOW: CasError = ti(
	1540,
	"Minimum values must be less than maximum values.\nSyntax: SetWindow Xmin, Xmax, Ymin, Ymax",
);
pub(crate) const DRAW_RANGE: CasError = ti(1550, "Parameters must be between -2147483648 and 2147483647");

/// The error of a parse message: a missing bracket or quote has a code of its own, anything else is `Syntax error`.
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
