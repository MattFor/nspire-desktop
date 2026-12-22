//! The Calculator's application menu (ui-reference 12.8; labels, order and separators as TI's resources have
//! them) and the insert path its items and the Catalog share.

use nspire_math::chars::TRANSPOSE;
use nspire_math::edit::{Editor, Elem, Kind, Tpl};

use Item::{Action, Insert, Off, Separator, Sub};

/// Where an inserted text leaves the caret.
pub const CARET: char = '▮';

/// One item of the menu.
#[derive(Debug, Clone, Copy)]
pub enum Item {
	/// A submenu.
	Sub(&'static str, &'static [Item]),
	/// Inserts its text at the caret; [`CARET`] marks where the caret stays.
	Insert(&'static str, &'static str),
	/// Runs `win.<action>`.
	Action(&'static str, &'static str),
	/// A dialog or action the app does not have: shown, but insensitive.
	Off(&'static str),
	/// A separator; it takes no key.
	Separator,
}

impl Item {
	/// The label without its key.
	pub fn label(&self) -> &'static str {
		match self {
			Sub(l, _) | Insert(l, _) | Action(l, _) | Off(l) => l,
			Separator => "",
		}
	}
}

/// TI's key of the `index`-th item of a menu, separators not counted: `1`-`9`, then `A`, `B`, ….
pub fn key(index: usize) -> char {
	match index {
		0..=8 => char::from(b'1' + index as u8),
		_ => char::from(b'A' + (index - 9).min(25) as u8),
	}
}

/// Template items: the 2D template, its field count and the field the caret starts in (12.8).
const TEMPLATES: [(&str, &str, usize, usize); 5] = [
	("\u{F008}(,▮)", "\u{F008}", 2, 1),
	("∫(,,▮,)", "∫", 4, 2),
	// The editor's limit template reads `limit(`; TI's menu copies `lim(`.
	("lim(,▮,)", "limit", 3, 1),
	("∑(,▮,,)", "∑", 4, 1),
	("∏(,▮,,)", "∏", 4, 1),
];

/// `spec` with TI's error in it when `ti`: its Exact item inserts a number that `setMode` refuses.
fn as_ti(spec: &str, ti: bool) -> &str {
	if ti && spec == "setMode(5,3)▮" {
		"setMode(5,4)▮"
	} else {
		spec
	}
}

/// Insert `spec` (text with one [`CARET`]) at the editor's caret, as the menu does: a postfix item on an empty
/// line gets `Ans`, on a filled one only its operator; a function item wraps the selection and selects the result;
/// `(` opens the editor's bracket, so the caret of `factor(▮)` sits inside it.
pub fn apply(e: &mut Editor, spec: &str) {
	let spec = as_ti(spec, nspire_cas::compat::on());
	if let Some(&(_, name, n, field)) = TEMPLATES.iter().find(|t| t.0 == spec) {
		e.insert(vec![Elem::Tpl(Tpl::empty(Kind::Call(name.to_owned()), n))]);
		for _ in 0..field {
			e.tab(false);
		}
		return;
	}
	let (before, after) = spec.split_once(CARET).unwrap_or((spec, ""));
	let before = match before.strip_prefix("Ans") {
		// `Ans _m▶_ft` is the Conversion Assistant's.
		Some(op) if !e.is_empty() && op.starts_with(['▶', '!', '.', TRANSPOSE, ' ']) => op,
		_ => before,
	};
	if after == ")" && before.ends_with('(') && e.selection().is_some() {
		let selected = e.cut().unwrap_or_default();
		type_text(e, before);
		e.paste(&selected);
		e.right(false);
		for _ in 0..before.chars().count() {
			e.left(true);
		}
		return;
	}
	type_text(e, before);
	// The `)` that ends `after` is the close of the bracket `before` opened.
	let open = before.matches('(').count() > before.matches(')').count();
	let after = after.strip_suffix(')').filter(|_| open).unwrap_or(after);
	e.insert(after.chars().map(Elem::Char).collect());
	for _ in after.chars() {
		e.left(false);
	}
}

/// Brackets go through the editor's keys, other characters in as they are (`/` and `^` stay characters).
fn type_text(e: &mut Editor, text: &str) {
	for c in text.chars() {
		match c {
			'(' | ')' => e.type_char(c),
			_ => e.insert(vec![Elem::Char(c)]),
		}
	}
}

/// What a Catalog entry inserts: its text, a function's closing bracket after the caret.
pub fn catalog_spec(insert: &str) -> String {
	if insert.ends_with('(') {
		format!("{insert}{CARET})")
	} else {
		format!("{insert}{CARET}")
	}
}

/// Every insert item: its path of keys (`2.7.1`), label and text.
pub fn inserts() -> Vec<(String, &'static str, &'static str)> {
	fn walk(items: &'static [Item], prefix: &str, out: &mut Vec<(String, &'static str, &'static str)>) {
		for (i, item) in items.iter().filter(|i| !matches!(i, Separator)).enumerate() {
			let path = format!("{prefix}{}", key(i));
			match item {
				Sub(_, sub) => walk(sub, &format!("{path}."), out),
				Insert(l, t) => out.push((path, l, t)),
				_ => {}
			}
		}
	}
	let mut out = Vec::new();
	walk(MENU, "", &mut out);
	out
}

const LIBRARY: Item = Sub(
	"Library",
	&[
		Action("Refresh Libraries", "refresh-libraries"),
		Insert("Insert \"\\\" character", "\\▮"),
		Insert("Create Library Shortcut", "libShortcut(▮)"),
		Insert("Define LibPriv", "Define LibPriv ▮"),
		Insert("Define LibPub (Show in Catalog)", "Define LibPub ▮"),
	],
);

/// The Notes menu's Calculations, as TI's resources list it: Define Variables (the Calculator's Define, Delete
/// Variable and Library), then the Calculator's Number … Finance.
pub const CALCULATIONS: &[Item] = &[
	Sub(
		"Define Variables",
		&[
			Insert("Define", "Define ▮"),
			Insert("Delete Variable", "DelVar ▮"),
			LIBRARY,
		],
	),
	MENU[1],
	MENU[2],
	MENU[3],
	MENU[4],
	MENU[5],
	MENU[6],
	MENU[7],
];

/// The menu, in TI's order.
pub const MENU: &[Item] = &[
	Sub(
		"Actions",
		&[
			Insert("Define", "Define ▮"),
			Action("Recall Definition", "variables"),
			Separator,
			Insert("Delete Variable", "DelVar ▮"),
			Action("Clear a-z...", "calc-dialog::ClearAZ"),
			Action("Clear History", "calc-clear-history"),
			Separator,
			Insert("Insert Comment", "©▮"),
			Separator,
			LIBRARY,
			Sub(
				"Lock",
				&[
					Insert("Lock Variable", "Lock ▮"),
					Insert("Unlock Variable", "Unlock ▮"),
					Insert("Get Lock Info", "getLockInfo(▮)"),
				],
			),
		],
	),
	Sub(
		"Number",
		&[
			Insert("Convert to Decimal", "Ans▶Decimal▮"),
			Insert("Approximate to Fraction", "Ans▶approxFraction(5.\u{F000}−14)▮"),
			Insert("Factor", "factor(▮)"),
			Insert("Least Common Multiple", "lcm(▮)"),
			Insert("Greatest Common Divisor", "gcd(▮)"),
			Insert("Remainder", "remain(▮)"),
			Sub("Fraction Tools", FRACTION_TOOLS),
			Sub(
				"Number Tools",
				&[
					Insert("Round", "round(▮)"),
					Insert("Integer Part", "iPart(▮)"),
					Insert("Fractional Part", "fPart(▮)"),
					Insert("Sign", "sign(▮)"),
					Insert("Mod", "mod(▮)"),
					Insert("Floor", "floor(▮)"),
					Insert("Ceiling", "ceiling(▮)"),
				],
			),
			Sub(
				"Complex Number Tools",
				&[
					Insert("Complex Conjugate", "conj(▮)"),
					Insert("Real Part", "real(▮)"),
					Insert("Imaginary Part", "imag(▮)"),
					Insert("Polar Angle", "angle(▮)"),
					Insert("Magnitude", "abs(▮)"),
					Insert("Convert to Polar", "Ans▶Polar▮"),
					Insert("Convert to Rectangular", "Ans▶Rect▮"),
				],
			),
		],
	),
	Sub(
		"Algebra",
		&[
			Insert("Solve", "solve(▮)"),
			Insert("Factor", "factor(▮)"),
			Insert("Expand", "expand(▮)"),
			Insert("Zeros", "zeros(▮)"),
			Insert("Complete the Square", "completeSquare(▮)"),
			Insert("Numerical Solve", "nSolve(▮)"),
			Sub(
				"Solve System of Equations",
				&[
					Action("Solve System of Equations...", "calc-dialog::solveSystem"),
					Action("Solve System of Linear Equations...", "calc-dialog::linSolveSystem"),
				],
			),
			Sub(
				"Polynomial Tools",
				&[
					Action("Find Roots of Polynomial...", "calc-dialog::polyRoots"),
					Separator,
					Insert("Real Roots of Polynomial", "polyRoots(▮)"),
					Insert("Complex Roots of Polynomial", "cPolyRoots(▮)"),
					Insert("Remainder of Polynomial", "polyRemainder(▮)"),
					Insert("Quotient of Polynomial", "polyQuotient(▮)"),
					Insert("Greatest Common Divisor", "polyGcd(▮)"),
					Insert("Coefficients of Polynomial", "polyCoeffs(▮)"),
					Insert("Degree of Polynomial", "polyDegree(▮)"),
				],
			),
			Sub("Fraction Tools", FRACTION_TOOLS),
			Sub(
				"Convert Expression",
				&[
					Insert("Convert to ln", "Ans▶ln▮"),
					Insert("Convert to logbase", "Ans▶logbase(▮)"),
					Insert("Convert to exp", "Ans▶exp▮"),
					Insert("Convert to sin", "Ans▶sin▮"),
					Insert("Convert to cos", "Ans▶cos▮"),
				],
			),
			Sub(
				"Trigonometry",
				&[Insert("Expand", "tExpand(▮)"), Insert("Collect", "tCollect(▮)")],
			),
			Sub(
				"Complex",
				&[
					Insert("Solve", "cSolve(▮)"),
					Insert("Factor", "cFactor(▮)"),
					Insert("Zeros", "cZeros(▮)"),
				],
			),
			Sub("Extract", &[Insert("Left", "left(▮)"), Insert("Right", "right(▮)")]),
		],
	),
	Sub(
		"Calculus",
		&[
			Insert("Derivative", "\u{F008}(,▮)"),
			Action("Derivative at a Point...", "calc-dialog::derivativeAt"),
			Insert("Integral", "∫(,,▮,)"),
			Insert("Limit", "lim(,▮,)"),
			Insert("Sum", "∑(,▮,,)"),
			Insert("Product", "∏(,▮,,)"),
			Insert("Function Minimum", "fMin(▮)"),
			Insert("Function Maximum", "fMax(▮)"),
			Insert("Tangent Line", "tangentLine(▮)"),
			Insert("Normal Line", "normalLine(▮)"),
			Insert("Arc Length", "arcLen(▮)"),
			Sub(
				"Series",
				&[
					Insert("Taylor Polynomial", "taylor(▮)"),
					Insert("Generalized Series", "series(▮)"),
					Insert("Dominant Term", "dominantTerm(▮)"),
				],
			),
			Action("Differential Equation Solver...", "calc-dialog::deSolve"),
			Insert("Implicit Differentiation", "impDif(▮)"),
			Sub(
				"Numerical Calculations",
				&[
					Insert("Numerical Derivative at a Point", "nDerivative(▮)"),
					Insert("Central Difference Quotient with Step", "centralDiff(▮)"),
					Insert("Numerical Integral", "nInt(▮)"),
					Insert("Numerical Function Minimum", "nfMin(▮)"),
					Insert("Numerical Function Maximum", "nfMax(▮)"),
				],
			),
		],
	),
	Sub(
		"Probability",
		&[
			Insert("Factorial (!)", "Ans!▮"),
			Insert("Permutations", "nPr(▮)"),
			Insert("Combinations", "nCr(▮)"),
			Sub(
				"Random",
				&[
					Insert("Number", "rand(▮)"),
					Insert("Integer", "randInt(▮)"),
					Insert("Binomial", "randBin(▮)"),
					Insert("Normal", "randNorm(▮)"),
					Insert("Sample", "randSamp(▮)"),
					Insert("Seed", "RandSeed ▮"),
				],
			),
			Sub("Distributions", DISTRIBUTIONS),
		],
	),
	Sub(
		"Statistics",
		&[
			Sub(
				"Stat Calculations",
				&[
					Action("One-Variable Statistics...", "calc-dialog::OneVar"),
					Action("Two-Variable Statistics...", "calc-dialog::TwoVar"),
					Action("Linear Regression (mx+b)...", "calc-dialog::LinRegMx"),
					Action("Linear Regression (a+bx)...", "calc-dialog::LinRegBx"),
					Action("Median-Median Line...", "calc-dialog::MedMed"),
					Action("Quadratic Regression...", "calc-dialog::QuadReg"),
					Action("Cubic Regression...", "calc-dialog::CubicReg"),
					Action("Quartic Regression...", "calc-dialog::QuartReg"),
					Action("Power Regression...", "calc-dialog::PowerReg"),
					Action("Exponential Regression...", "calc-dialog::ExpReg"),
					Action("Logarithmic Regression...", "calc-dialog::LnReg"),
					Action("Sinusoidal Regression...", "calc-dialog::SinReg"),
					Action("Logistic Regression (d=0)...", "calc-dialog::Logistic"),
					Action("Logistic Regression (d≠0)...", "calc-dialog::LogisticD"),
					Action("Multiple Linear Regression...", "calc-dialog::MultReg"),
					Insert("Correlation Matrix", "corrMat(▮)"),
				],
			),
			Insert("Stat Results", "Stat.results▮"),
			Sub(
				"List Math",
				&[
					Insert("Minimum", "min(▮)"),
					Insert("Maximum", "max(▮)"),
					Insert("Mean", "mean(▮)"),
					Insert("Median", "median(▮)"),
					Insert("Sum of Elements", "sum(▮)"),
					Insert("Product of Elements", "product(▮)"),
					Insert("Sample Standard Deviation", "stDevSamp(▮)"),
					Insert("Sample Variance", "varSamp(▮)"),
					Insert("Population Standard Deviation", "stDevPop(▮)"),
					Insert("Population Variance", "varPop(▮)"),
				],
			),
			Sub(
				"List Operations",
				&[
					Insert("Sort Ascending", "SortA ▮"),
					Insert("Sort Descending", "SortD ▮"),
					Insert("Cumulative Sum List", "cumulativeSum(▮)"),
					Insert("Fill", "Fill ▮"),
					Insert("Sequence", "seq(▮)"),
					Insert("Difference List", "ΔList(▮)"),
					Insert("Augment", "augment(▮)"),
					Insert("Convert List to Matrix", "list▶mat(▮)"),
					Insert("Convert Matrix to List", "mat▶list(▮)"),
					Insert("Left", "left(▮)"),
					Insert("Mid", "mid(▮)"),
					Insert("Right", "right(▮)"),
				],
			),
			Sub("Distributions", DISTRIBUTIONS),
			Sub(
				"Confidence Intervals",
				&[
					Action("z Interval...", "calc-dialog::zInterval"),
					Action("t Interval...", "calc-dialog::tInterval"),
					Action("2-Sample z Interval...", "calc-dialog::zInterval_2Samp"),
					Action("2-Sample t Interval...", "calc-dialog::tInterval_2Samp"),
					Action("1-Prop z Interval...", "calc-dialog::zInterval_1Prop"),
					Action("2-Prop z Interval...", "calc-dialog::zInterval_2Prop"),
					Action("Linear Reg t Intervals...", "calc-dialog::LinRegtIntervals"),
					Action("Multiple Reg Intervals...", "calc-dialog::MultRegIntervals"),
				],
			),
			Sub(
				"Stat Tests",
				&[
					Action("z Test...", "calc-dialog::zTest"),
					Action("t Test...", "calc-dialog::tTest"),
					Action("2-Sample z Test...", "calc-dialog::zTest_2Samp"),
					Action("2-Sample t Test...", "calc-dialog::tTest_2Samp"),
					Action("1-Prop z Test...", "calc-dialog::zTest_1Prop"),
					Action("2-Prop z Test...", "calc-dialog::zTest_2Prop"),
					Action("χ² GOF...", "calc-dialog::chi2GOF"),
					Action("χ² 2-way Test...", "calc-dialog::chi22way"),
					Action("2-Sample \u{F021} Test...", "calc-dialog::FTest_2Samp"),
					Action("Linear Reg t Test...", "calc-dialog::LinRegtTest"),
					Action("Multiple Reg Tests...", "calc-dialog::MultRegTests"),
					Action("ANOVA...", "calc-dialog::ANOVA"),
					Action("ANOVA 2-Way...", "calc-dialog::ANOVA2way"),
				],
			),
		],
	),
	Sub(
		"Matrix & Vector",
		&[
			Sub(
				"Create",
				&[
					// TI's Create a Matrix dialog, as the Math Templates' m-by-n matrix opens it.
					Action("Matrix...", "math-template(15)"),
					Insert("Zero Matrix", "newMat(▮)"),
					Insert("Identity", "identity(▮)"),
					Insert("Diagonal", "diag(▮)"),
					Insert("Random Matrix", "randMat(▮)"),
					Insert("Fill", "Fill ▮"),
					Insert("Submatrix", "subMat(▮)"),
					Insert("Augment", "augment(▮)"),
					Insert("Column Augment", "colAugment(▮)"),
					Insert("Construct Matrix", "constructMat(▮)"),
				],
			),
			Insert("Transpose", "Ans\u{F002}▮"),
			Insert("Determinant", "det(▮)"),
			Insert("Row-Echelon Form", "ref(▮)"),
			Insert("Reduced Row-Echelon Form", "rref(▮)"),
			Insert("Simultaneous", "simult(▮)"),
			Sub(
				"Norms",
				&[
					Insert("Norm", "norm(▮)"),
					Insert("Row", "rowNorm(▮)"),
					Insert("Column", "colNorm(▮)"),
				],
			),
			Sub(
				"Dimensions",
				&[
					Insert("Matrix", "dim(▮)"),
					Insert("Row", "rowDim(▮)"),
					Insert("Column", "colDim(▮)"),
				],
			),
			Sub(
				"Row Operations",
				&[
					Insert("Swap Rows", "rowSwap(▮)"),
					Insert("Row Add", "rowAdd(▮)"),
					Insert("Multiply Row", "mRow(▮)"),
					Insert("Multiply Row & Add", "mRowAdd(▮)"),
				],
			),
			Sub(
				"Element Operations",
				&[
					Insert("Dot Add", "Ans.+▮"),
					Insert("Dot Subtract", "Ans.-▮"),
					Insert("Dot Multiply", "Ans.*▮"),
					Insert("Dot Divide", "Ans./▮"),
					Insert("Dot Power", "Ans.^▮"),
				],
			),
			Sub(
				"Advanced",
				&[
					Insert("Trace", "trace(▮)"),
					Insert("LU Decomposition", "LU ▮"),
					Insert("QR Decomposition", "QR ▮"),
					Insert("Eigenvalues", "eigVl(▮)"),
					Insert("Eigenvectors", "eigVc(▮)"),
					Insert("Characteristic Polynomial", "charPoly(▮)"),
				],
			),
			Sub(
				"Vector",
				&[
					Insert("Unit Vector", "unitV(▮)"),
					Insert("Cross Product", "crossP(▮)"),
					Insert("Dot Product", "dotP(▮)"),
					Insert("Convert to Polar", "Ans▶Polar▮"),
					Insert("Convert to Rectangular", "Ans▶Rect▮"),
					Insert("Convert to Cylindrical", "Ans▶Cylind▮"),
					Insert("Convert to Spherical", "Ans▶Sphere▮"),
				],
			),
		],
	),
	Sub(
		"Finance",
		&[
			Action("Finance Solver...", "finance-solver"),
			Separator,
			Sub(
				"TVM Functions",
				&[
					Insert("Number of Periods", "tvmN(▮)"),
					Insert("Interest Rate per Year", "tvmI(▮)"),
					Insert("Present Value", "tvmPV(▮)"),
					Insert("Payment Amount", "tvmPmt(▮)"),
					Insert("Future Value", "tvmFV(▮)"),
				],
			),
			Sub(
				"Amortization",
				&[
					Insert("Amortization Table", "amortTbl(▮)"),
					Insert("Balance", "bal(▮)"),
					Insert("Interest Paid", "ΣInt(▮)"),
					Insert("Principal Paid", "ΣPrn(▮)"),
				],
			),
			Sub(
				"Cash Flows",
				&[
					Insert("Net Present Value", "npv(▮)"),
					Insert("Internal Rate of Return", "irr(▮)"),
					Insert("Modified Internal Rate of Return", "mirr(▮)"),
				],
			),
			Sub(
				"Interest Conversion",
				&[
					Insert("Nominal Interest Rate", "nom(▮)"),
					Insert("Effective Interest Rate", "eff(▮)"),
				],
			),
			Sub(
				"Days between Dates",
				&[
					Insert("Month Day Format", "dbd_MDY({▮},\u{2009}{})"),
					Insert("Day Month Format", "dbd_DMY({▮},\u{2009}{})"),
				],
			),
		],
	),
	Sub(
		"Functions & Programs",
		&[
			Sub(
				"Program Editor",
				&[
					Action("New...", "insert-program"),
					Action("Open...", "program-open"),
					Action("Import...", "program-import"),
					Action("View...", "program-view"),
				],
			),
			Insert("Func...EndFunc", "Func\n:  ▮\n:EndFunc"),
			Insert("Prgm...EndPrgm", "Prgm\n:  ▮\n:EndPrgm"),
			Insert("Local", "Local ▮"),
			Sub(
				"Control",
				&[
					Insert("If", "If ▮"),
					Insert("If...Then...EndIf", "If ▮ Then::EndIf"),
					Insert("If...Then...Else...EndIf", "If ▮ Then::Else::EndIf"),
					Insert("ElseIf...Then", "ElseIf ▮ Then:"),
					Insert("For...EndFor", "For ▮,,::EndFor"),
					Insert("While...EndWhile", "While ▮::EndWhile"),
					Insert("Loop...EndLoop", "Loop:▮:EndLoop"),
					Insert("Try...Else...EndTry", "Try:▮:Else::EndTry"),
					Insert("ClrErr", "ClrErr▮"),
					Insert("PassErr", "PassErr▮"),
					Insert("errCode", "errCode▮"),
					Insert("warnCodes", "warnCodes(▮)"),
					Insert("Wait", "Wait ▮"),
				],
			),
			Sub(
				"Transfer",
				&[
					Insert("Return", "Return ▮"),
					Insert("Cycle", "Cycle▮"),
					Insert("Exit", "Exit▮"),
					Insert("Lbl", "Lbl ▮"),
					Insert("GoTo Lbl", "Goto ▮"),
					Insert("Stop", "Stop▮"),
				],
			),
			Sub(
				"I/O",
				&[
					Insert("Disp", "Disp ▮"),
					Insert("DispAt", "DispAt ▮"),
					Insert("Request", "Request ▮"),
					Insert("RequestStr", "RequestStr ▮"),
					Insert("Text", "Text ▮"),
					Insert("getKey", "getKey(▮)"),
					Separator,
					Insert("Get", "Get ▮"),
					Insert("GetStr", "GetStr ▮"),
					Insert("Send", "Send ▮"),
					Separator,
					Insert("RefreshProbeVars", "RefreshProbeVars ▮"),
				],
			),
			Sub(
				"Mode",
				&[
					Sub(
						"Display Digits",
						&[
							Insert("Float", "setMode(1,1)▮"),
							Insert("Float1", "setMode(1,2)▮"),
							Insert("Float2", "setMode(1,3)▮"),
							Insert("Float3", "setMode(1,4)▮"),
							Insert("Float4", "setMode(1,5)▮"),
							Insert("Float5", "setMode(1,6)▮"),
							Insert("Float6", "setMode(1,7)▮"),
							Insert("Float7", "setMode(1,8)▮"),
							Insert("Float8", "setMode(1,9)▮"),
							Insert("Float9", "setMode(1,10)▮"),
							Insert("Float10", "setMode(1,11)▮"),
							Insert("Float11", "setMode(1,12)▮"),
							Insert("Float12", "setMode(1,13)▮"),
							Insert("Fix0", "setMode(1,14)▮"),
							Insert("Fix1", "setMode(1,15)▮"),
							Insert("Fix2", "setMode(1,16)▮"),
							Insert("Fix3", "setMode(1,17)▮"),
							Insert("Fix4", "setMode(1,18)▮"),
							Insert("Fix5", "setMode(1,19)▮"),
							Insert("Fix6", "setMode(1,20)▮"),
							Insert("Fix7", "setMode(1,21)▮"),
							Insert("Fix8", "setMode(1,22)▮"),
							Insert("Fix9", "setMode(1,23)▮"),
							Insert("Fix10", "setMode(1,24)▮"),
							Insert("Fix11", "setMode(1,25)▮"),
							Insert("Fix12", "setMode(1,26)▮"),
						],
					),
					Sub(
						"Angle",
						&[
							Insert("Radian", "setMode(2,1)▮"),
							Insert("Degree", "setMode(2,2)▮"),
							Insert("Gradian", "setMode(2,3)▮"),
						],
					),
					Sub(
						"Exponential Format",
						&[
							Insert("Normal", "setMode(3,1)▮"),
							Insert("Scientific", "setMode(3,2)▮"),
							Insert("Engineering", "setMode(3,3)▮"),
						],
					),
					Sub(
						"Real or Complex",
						&[
							Insert("Real", "setMode(4,1)▮"),
							Insert("Rectangular", "setMode(4,2)▮"),
							Insert("Polar", "setMode(4,3)▮"),
						],
					),
					Sub(
						"Auto or Approx",
						&[
							Insert("Auto", "setMode(5,1)▮"),
							Insert("Approximate", "setMode(5,2)▮"),
							// TI's menu has setMode(5,4) here, which its engine refuses.
							Insert("Exact", "setMode(5,3)▮"),
						],
					),
					Sub(
						"Vector Format",
						&[
							Insert("Rectangular", "setMode(6,1)▮"),
							Insert("Cylindrical", "setMode(6,2)▮"),
							Insert("Spherical", "setMode(6,3)▮"),
						],
					),
					Sub(
						"Base",
						&[
							Insert("Decimal", "setMode(7,1)▮"),
							Insert("Hex", "setMode(7,2)▮"),
							Insert("Binary", "setMode(7,3)▮"),
						],
					),
					Sub(
						"Unit System",
						&[Insert("SI", "setMode(8,1)▮"), Insert("Eng/US", "setMode(8,2)▮")],
					),
					Insert("Get Mode", "getMode(▮)"),
					Insert("Get Language Info", "getLangInfo()▮"),
					Insert("Get Platform Info", "getPlatform(▮)"),
				],
			),
			Action("Add New Line", "calc-dialog::addNewLine"),
		],
	),
];

const DISTRIBUTIONS: &[Item] = &[
	Action("Normal Pdf...", "calc-dialog::normPdf"),
	Action("Normal Cdf...", "calc-dialog::normCdf"),
	Action("Inverse Normal...", "calc-dialog::invNorm"),
	Action("t Pdf...", "calc-dialog::tPdf"),
	Action("t Cdf...", "calc-dialog::tCdf"),
	Action("Inverse t...", "calc-dialog::invt"),
	Action("χ² Pdf...", "calc-dialog::chi2Pdf"),
	Action("χ² Cdf...", "calc-dialog::chi2Cdf"),
	Action("Inverse χ²...", "calc-dialog::invChi2"),
	Action("Binomial Pdf...", "calc-dialog::binomPdf"),
	Action("Binomial Cdf...", "calc-dialog::binomCdf"),
	Action("Inverse Binomial...", "calc-dialog::invBinom"),
	Action("Inverse Binomial N...", "calc-dialog::invBinomN"),
	Action("\u{F021} Pdf...", "calc-dialog::FPdf"),
	Action("\u{F021} Cdf...", "calc-dialog::FCdf"),
	Action("Inverse \u{F021}...", "calc-dialog::invF"),
	Action("Geometric Pdf...", "calc-dialog::geomPdf"),
	Action("Geometric Cdf...", "calc-dialog::geomCdf"),
	Action("Poisson Pdf...", "calc-dialog::poissPdf"),
	Action("Poisson Cdf...", "calc-dialog::poissCdf"),
];

const FRACTION_TOOLS: &[Item] = &[
	Insert("Proper Fraction", "propFrac(▮)"),
	Insert("Get Numerator", "getNum(▮)"),
	Insert("Get Denominator", "getDenom(▮)"),
	Insert("Common Denominator", "comDenom(▮)"),
];

#[cfg(test)]
mod tests {
	use super::*;

	/// The text an insert leaves, with the caret marked.
	fn inserted(e: &mut Editor, spec: &str) -> String {
		apply(e, spec);
		e.type_char(CARET);
		e.text()
	}

	#[test]
	fn tree_matches_ti() {
		assert_eq!(MENU.len(), 9);
		let labels: Vec<_> = MENU.iter().map(Item::label).collect();
		assert_eq!(labels[7], "Finance");
		let all = inserts();
		assert_eq!(all.len(), 254);
		let find = |p: &str| all.iter().find(|(path, ..)| path == p).map(|(_, l, t)| (*l, *t));
		assert_eq!(find("2.7.1"), Some(("Proper Fraction", "propFrac(▮)")));
		assert_eq!(find("4.F.5"), Some(("Numerical Function Maximum", "nfMax(▮)")));
		assert_eq!(find("9.8.1.Q"), Some(("Fix12", "setMode(1,26)▮")));
		let modes = all
			.iter()
			.filter_map(|(.., t)| t.strip_prefix("setMode(")?.strip_suffix(")▮"));
		let mut settings = nspire_math::format::DisplaySettings::default();
		let mut set = 0;
		for (mode, value) in modes.filter_map(|m| m.split_once(',')) {
			assert!(
				settings.set_mode(mode.parse().unwrap(), value.parse().unwrap()),
				"{mode},{value}"
			);
			set += 1;
		}
		assert_eq!(set, 46);
		assert_eq!(find("9.8.5.3"), Some(("Exact", "setMode(5,3)▮")));
		assert_eq!(as_ti("setMode(5,3)▮", false), "setMode(5,3)▮");
		assert_eq!(as_ti("setMode(5,3)▮", true), "setMode(5,4)▮");
		assert_eq!(as_ti("setMode(5,1)▮", true), "setMode(5,1)▮");
		assert_eq!(key(0), '1');
		assert_eq!(key(9), 'A');
		assert_eq!(key(19), 'K');
	}

	#[test]
	fn every_dialog_has_its_menu_items() {
		fn walk(items: &[Item], out: &mut Vec<&'static str>) {
			for i in items {
				match i {
					Sub(_, sub) => walk(sub, out),
					Action(_, a) => out.extend(a.strip_prefix("calc-dialog::")),
					_ => {}
				}
			}
		}
		let mut ids = Vec::new();
		walk(MENU, &mut ids);
		// 76 statistics entries (the two Distributions menus share their items), Clear a-z, the math wizards and
		// Add New Line.
		let others = [
			"ClearAZ",
			"addNewLine",
			"polyRoots",
			"solveSystem",
			"linSolveSystem",
			"derivativeAt",
			"deSolve",
		];
		assert_eq!(ids.len(), 76 + others.len());
		for id in ids.iter().filter(|id| !others.contains(id)) {
			assert!(crate::model::wizards::find(id).is_some(), "{id}");
		}
		for d in crate::model::wizards::DIALOGS {
			assert!(ids.contains(&d.id), "{}", d.id);
		}
	}

	#[test]
	fn matrix_opens_the_template_wizard() {
		let t = nspire_math::edit::palette().into_iter().nth(15).unwrap();
		assert_eq!(t.wizard, Some(nspire_math::edit::Wizard::Matrix));
	}

	#[test]
	fn notes_calculations() {
		let labels: Vec<_> = CALCULATIONS.iter().map(Item::label).collect();
		assert_eq!(
			labels,
			[
				"Define Variables",
				"Number",
				"Algebra",
				"Calculus",
				"Probability",
				"Statistics",
				"Matrix & Vector",
				"Finance"
			]
		);
		let Sub(_, define) = CALCULATIONS[0] else { panic!() };
		let define: Vec<_> = define.iter().map(Item::label).collect();
		assert_eq!(define, ["Define", "Delete Variable", "Library"]);
	}

	#[test]
	fn every_insert_item_leaves_its_text_and_caret() {
		for (path, label, spec) in inserts() {
			let got = inserted(&mut Editor::new(), spec);
			let want = spec.replace("lim(", "limit(");
			assert_eq!(got, want, "{path} {label}");
		}
	}

	#[test]
	fn every_catalog_row_inserts_its_text() {
		for row in crate::model::catalog::rows() {
			let spec = catalog_spec(&row.insert);
			let got = inserted(&mut Editor::new(), &spec);
			assert_eq!(got, spec, "{} {}", row.tab, row.name);
			assert!(got.starts_with(&row.insert));
		}
	}

	#[test]
	fn brackets_and_templates_are_structural() {
		let mut e = Editor::new();
		apply(&mut e, "factor(▮)");
		assert!(matches!(
			e.row().last(),
			Some(Elem::Tpl(Tpl {
				kind: Kind::Paren { .. },
				..
			}))
		));
		assert_eq!(e.caret().path.len(), 1);
		let mut e = Editor::new();
		apply(&mut e, "∫(,,▮,)");
		assert_eq!(e.caret().path, [(0, 2)]);
	}

	#[test]
	fn postfix_gets_ans_only_on_an_empty_line() {
		assert_eq!(inserted(&mut Editor::new(), "Ans!▮"), "Ans!▮");
		let mut e = Editor::from_text("5");
		assert_eq!(inserted(&mut e, "Ans!▮"), "5!▮");
		let mut e = Editor::from_text("m");
		assert_eq!(inserted(&mut e, "Ans\u{F002}▮"), "m\u{F002}▮");
	}

	#[test]
	fn function_wraps_the_selection() {
		let mut e = Editor::from_text("q");
		e.left(true);
		apply(&mut e, "zeros(▮)");
		assert_eq!(e.text(), "zeros(q)");
		assert_eq!(e.selection(), Some((0, 6)));
	}
}
