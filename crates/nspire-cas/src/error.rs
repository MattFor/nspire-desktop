//! Errors: TI's error catalogue (reference guide p. 263-270) and the layer's own failures.

use nspire_math::eval::EvalError;
use std::fmt;

/// Why an entry produced no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CasError {
	/// A TI error, displayed `Error: <message>` and stored in `errCode`.
	Ti(TiError),
	/// The entry uses a command or form this layer cannot translate yet (TI would accept it).
	Unsupported(String),
	/// The engine is missing, failed to start, or broke the protocol. The message is for logs, not for the
	/// history.
	Engine(String),
	/// The evaluation took longer than the time limit; the engine was restarted.
	Timeout,
}

/// TI's error for a name of its own, `function` for a function's name, and for one of more than 16 letters; `None`
/// for a name that is free.
pub fn refused_name(name: &str, function: u16) -> Option<CasError> {
	use nspire_math::{Reserved, reserved};
	// A program's own names for its locals are longer.
	let long = |part: &str| part.chars().count() > 16 && !part.contains(char::is_control);
	let code = match reserved(name) {
		Some(Reserved::Function) => function,
		Some(Reserved::Command) => 910,
		_ if name.eq_ignore_ascii_case("ans") => 1080,
		Some(Reserved::Constant) => 620,
		_ if name.split(['.', '\\']).any(long) => 990,
		_ => return None,
	};
	Some(CasError::ti(code))
}

impl CasError {
	/// A TI error by code ([`TiError::new`]).
	pub fn ti(code: u16) -> Self {
		CasError::Ti(TiError::new(code))
	}

	/// The TI error code for `errCode`: TI's own code, 180 "Break" for a timeout, 1020 "Internal error" for
	/// engine failures and 1040 "Unsupported function" for untranslatable entries.
	pub fn code(&self) -> u16 {
		match self {
			CasError::Ti(e) => e.code,
			CasError::Unsupported(_) => 1040,
			CasError::Engine(_) => 1020,
			CasError::Timeout => 180,
		}
	}

	/// What the Calculator history shows, e.g. `Error: Non-real result`.
	pub fn display(&self) -> String {
		match self {
			CasError::Ti(e) => format!("Error: {}", e.message),
			CasError::Unsupported(what) => format!("Error: Unsupported function: {what}"),
			CasError::Engine(_) => "Error: Internal error".into(),
			CasError::Timeout => "Error: Break".into(),
		}
	}
}

impl fmt::Display for CasError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			CasError::Engine(m) => write!(f, "engine failure: {m}"),
			other => f.write_str(&other.display()),
		}
	}
}

impl std::error::Error for CasError {}

impl From<TiError> for CasError {
	fn from(e: TiError) -> Self {
		CasError::Ti(e)
	}
}

impl From<EvalError> for CasError {
	fn from(e: EvalError) -> Self {
		match e {
			EvalError::Ti { code, .. } => CasError::ti(code),
			EvalError::NeedsCas => CasError::Unsupported("symbolic value".into()),
		}
	}
}

/// One entry of TI's error catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TiError {
	/// `errCode`.
	pub code: u16,
	/// The message TI displays after `Error: `.
	pub message: &'static str,
}

impl TiError {
	/// The catalogue entry for `code`; unknown codes become 1020 "Internal error".
	pub fn new(code: u16) -> Self {
		CATALOGUE
			.iter()
			.find(|(c, _)| *c == code)
			.map(|&(code, message)| TiError { code, message })
			.unwrap_or(TiError {
				code: 1020,
				message: "Internal error",
			})
	}
}

/// TI's error codes and the messages the Calculator shows (reference guide p. 263-270, and TI 6.3 where it says
/// something else; where there is an explanation, only the message itself is kept).
pub const CATALOGUE: &[(u16, &str)] = &[
	(10, "A function did not return a value"),
	(20, "A conditional statement did not resolve to TRUE or FALSE"),
	(30, "Argument cannot be a folder name"),
	(40, "Argument error"),
	(50, "Argument mismatch"),
	(60, "Argument must be a Boolean expression or integer"),
	(70, "Argument must be a decimal number"),
	(90, "Argument must be a list"),
	(100, "Argument must be a matrix"),
	(130, "Argument must be a string"),
	// TI's history shows this one with its period (oracle session X).
	(140, "Argument must be a variable name."),
	(160, "Argument must be an expression"),
	(165, "Batteries too low for sending or receiving"),
	(170, "Bound"),
	(180, "Break"),
	(190, "Circular definition"),
	(200, "Invalid constraint"),
	(210, "Invalid Data type"),
	(220, "Dependent limit"),
	(230, "Dimension"),
	(232, "Dimension error. The matrix must be square"),
	(235, "Dimension Error. Not enough elements in the lists"),
	(240, "Dimension mismatch"),
	(250, "Divide by zero"),
	(260, "Domain error"),
	(270, "Duplicate variable name"),
	(280, "Else invalid outside of blocks: If..Then..EndIf or Try..EndTry"),
	(285, "ElseIf invalid outside of block: If..Then..EndIf"),
	(290, "Then invalid outside of block: If..EndIf"),
	(295, "Excessive iteration"),
	(300, "Expected 2 or 3-element list or matrix"),
	(
		310,
		"The first argument of nSolve must be an equation in a single variable. It cannot contain a non-valued variable other than the variable of interest",
	),
	(
		320,
		"First argument of solve or cSolve must be an equation or inequality",
	),
	(345, "Inconsistent units"),
	(350, "Index out of range"),
	(360, "Indirection string is not a valid variable name"),
	(380, "Undefined Ans"),
	(390, "Invalid assignment"),
	(400, "Invalid assignment value"),
	(410, "Invalid command"),
	(430, "Invalid for the current mode settings"),
	(435, "Invalid guess"),
	(440, "Invalid implied multiply"),
	(450, "Invalid in a function or current expression"),
	(490, "Invalid in Try..EndTry"),
	(510, "Invalid list or matrix"),
	(550, "Invalid outside function or program"),
	(
		560,
		"Invalid outside Loop..EndLoop, For..EndFor, or While..EndWhile blocks",
	),
	(565, "Invalid outside program"),
	(570, "Invalid pathname"),
	(575, "Invalid polar complex"),
	(580, "Invalid program reference"),
	(600, "Invalid table"),
	(605, "Invalid use of units"),
	(610, "Invalid variable name in a Local statement"),
	(620, "Invalid variable or function name"),
	(630, "Invalid variable reference"),
	(640, "Invalid vector syntax"),
	(650, "Link transmission"),
	(665, "Matrix not diagonalizable"),
	(670, "Low Memory"),
	(672, "Resource exhaustion"),
	(673, "Resource exhaustion"),
	(680, "Missing ("),
	(690, "Syntax"),
	(700, "Missing \u{201C}"),
	(710, "Missing ]"),
	(720, "Missing }"),
	(730, "Missing start or end of block syntax"),
	(736, "Else missing in block: Try..EndTry"),
	(740, "Then missing in block: ElseIf.."),
	(750, "Name is not a function"),
	(765, "No functions selected"),
	(780, "No solution found"),
	(800, "Non-real result"),
	(830, "Overflow"),
	(850, "Program not found"),
	(855, "Rand type functions not allowed in graphing"),
	(860, "Recursion too deep"),
	(870, "Reserved name or system variable"),
	(871, "System variable cannot be locked."),
	(890, "Singular matrix"),
	(900, "Argument error"),
	(910, "Syntax error"),
	(920, "Text not found"),
	(930, "Too few arguments"),
	(940, "Too many arguments"),
	(950, "Too many subscripts"),
	(955, "Too many undefined variables"),
	(960, "Variable is not defined"),
	(965, "Unlicensed OS"),
	(970, "Variable in use"),
	(980, "Variable is locked."),
	(985, "Variable is protected"),
	(990, "Invalid variable name"),
	(1000, "Window variables domain"),
	(1010, "Zoom"),
	(1020, "Internal error"),
	(1030, "Protected memory violation"),
	(
		1040,
		"Unsupported function. This function requires Computer Algebra System. Try TI-Nspire CAS.",
	),
	(
		1045,
		"Unsupported operator. This operator requires Computer Algebra System. Try TI-Nspire CAS.",
	),
	(
		1050,
		"Unsupported feature. This operator requires Computer Algebra System. Try TI-Nspire CAS.",
	),
	(
		1060,
		"Input argument must be numeric. Only inputs containing numeric values are allowed.",
	),
	(1070, "Trig function argument too big for accurate reduction"),
	(1080, "Unsupported use of Ans.This application does not support Ans."),
	(1090, "Function is not defined"),
	(1100, "Non-real calculation"),
	(1110, "Invalid bounds"),
	(1120, "No sign change"),
	(1130, "Argument cannot be a list or matrix"),
	(1140, "Argument error"),
	(1150, "Argument error"),
	(1160, "Invalid library pathname"),
	(1170, "Invalid use of library pathname"),
	(1180, "Invalid library variable name"),
	(1190, "Library document not found"),
	(1200, "Library variable not found"),
	(1210, "Invalid library shortcut name"),
	(1220, "Domain error"),
	(1230, "Domain error"),
	(1250, "Argument Error"),
	(1260, "Argument Error"),
	(1270, "Argument Error"),
	(1280, "Argument Error"),
	(1290, "Argument Error"),
	(1300, "Argument Error"),
	(1310, "Argument error"),
	(1380, "Argument error"),
];

/// TI's warning codes and messages (reference guide p. 271), as `warnCodes()` reports them.
pub const WARNINGS: &[(u16, &str)] = &[
	(10000, "Operation might introduce false solutions."),
	(10001, "Differentiating an equation may produce a false equation."),
	(10002, "Questionable solution"),
	(10003, "Questionable accuracy"),
	(10004, "Operation might lose solutions."),
	(10005, "cSolve might specify more zeros."),
	(10006, "Solve may specify more zeros."),
	(
		10007,
		"More solutions may exist. Try specifying appropriate lower and upper bounds and/or a guess.",
	),
	(
		10008,
		"Domain of the result might be smaller than the domain of the input.",
	),
	(
		10009,
		"Domain of the result might be larger than the domain of the input.",
	),
	(10012, "Non-real calculation"),
	(10013, "\u{221E}^0 or undef^0 replaced by 1"),
	(10014, "undef^0 replaced by 1"),
	(10015, "1^\u{221E} or 1^undef replaced by 1"),
	(10016, "1^undef replaced by 1"),
	(10017, "Overflow replaced by \u{221E} or \u{2212}\u{221E}"),
	(10018, "Operation requires and returns 64 bit value."),
];

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn catalogue_is_sorted_and_unique() {
		assert!(CATALOGUE.windows(2).all(|w| w[0].0 < w[1].0));
		assert!(WARNINGS.windows(2).all(|w| w[0].0 < w[1].0));
	}

	#[test]
	fn displays_like_ti() {
		assert_eq!(CasError::ti(800).display(), "Error: Non-real result");
		assert_eq!(CasError::ti(240).display(), "Error: Dimension mismatch");
		assert_eq!(CasError::ti(1).code(), 1020);
		assert_eq!(CasError::Timeout.code(), 180);
		let e: CasError = EvalError::Ti {
			code: 230,
			message: "Dimension",
		}
		.into();
		assert_eq!(e, CasError::ti(230));
	}
}
