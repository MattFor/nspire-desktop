//! Lists & Spreadsheet without widgets: the cursor and selection as TI moves them, what a cell shows and what its
//! editor starts with, and what a typed entry stores.

mod ranges;

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::RangeInclusive;

use nspire_cas::{Cas, Definition};
use nspire_doc::apps::{
	COLUMNS, Cell, DEFAULT_WIDTH, ListsEdit, MAX_ROWS, MAX_WIDTH, Spreadsheet, StatCurve, StatLink,
};
use nspire_doc::sym::{VarKind, Variable};
use nspire_math::chars::{INVERSE, is_name_char};
use nspire_math::format::DisplaySettings;
use nspire_math::{name_key, same_name};

use super::calcmenu::Item::{self, Action, Insert, Off, Separator, Sub};
use super::wizards::{DIALOGS, Dialog};

/// The whole column is selected (Up from the name cell).
pub const COLUMN_ROW: i32 = -2;
/// The top cell: column letter and list name.
pub const NAME_ROW: i32 = -1;
/// The column formula cell (`◆`).
pub const FORMULA_ROW: i32 = 0;
/// The last data row.
pub const LAST_ROW: i32 = MAX_ROWS as i32;

const RESIZE: Item = Sub(
	"Resize",
	&[
		Insert("Resize Column Width", "resize-width"),
		Insert("Maximize Column Width", "max-width"),
		Insert("Minimize Column Width", "min-width"),
		Insert("Resize Row Height", "resize-height"),
	],
);

const CAPTURE: Item = Sub(
	"Data Capture",
	&[Insert("Automatic", "capture:1"), Insert("Manual", "capture:0")],
);

const DATA: Item = Sub(
	"Data",
	&[
		Insert("Generate Sequence", "sequence"),
		CAPTURE,
		Insert("Fill", "fill"),
		Insert("Clear Data", "clear"),
		Sub(
			"Random",
			&[
				Insert("Number", "rand(▮)"),
				Insert("Integer", "randInt(▮)"),
				Insert("Binomial", "randBin(▮)"),
				Insert("Normal", "randNorm(▮)"),
				Insert("Sample", "randSamp(▮)"),
			],
		),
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
				Insert("Cumulative Sum List", "cumulativeSum(▮)"),
				Insert("Difference List", "ΔList(▮)"),
				Insert("Augment", "augment(▮)"),
				Insert("Convert Matrix to List", "mat▶list(▮)"),
				Insert("Left", "left(▮)"),
				Insert("Mid", "mid(▮)"),
				Insert("Right", "right(▮)"),
			],
		),
		Insert("Summary Plot", "summary-plot"),
		Insert("Quick Graph", "quick-graph"),
	],
);

/// TI's application menu (ui-reference 12.16, labels and order as TI 6.3 shows them). Items with a plain word run
/// that command on the page; items with [`super::calcmenu::CARET`] type their text into the cell; the rest are shown
/// insensitive.
pub const MENU: &[Item] = &[
	Sub(
		"Actions",
		&[
			Insert("Move Column", "move-column"),
			RESIZE,
			Sub(
				"Select",
				&[
					Insert("Select Row", "select-row"),
					Insert("Select Column", "select-column"),
					Insert("Select Formula Range", "select-range"),
				],
			),
			Insert("Go To", "goto"),
			Insert("Recalculate", "recalculate"),
			Insert("Sort", "sort"),
		],
	),
	Sub(
		"Insert",
		&[
			Insert("Insert Cell", "insert-cell"),
			Insert("Insert Row", "insert-row"),
			Insert("Insert Column", "insert-column"),
		],
	),
	DATA,
	// The Calculator's dialogs (`stat:` and the dialog's id), Stat Calculations without Correlation Matrix.
	Sub(
		"Statistics",
		&[
			Sub(
				"Stat Calculations",
				&[
					Insert("One-Variable Statistics...", "stat:OneVar"),
					Insert("Two-Variable Statistics...", "stat:TwoVar"),
					Insert("Linear Regression (mx+b)...", "stat:LinRegMx"),
					Insert("Linear Regression (a+bx)...", "stat:LinRegBx"),
					Insert("Median-Median Line...", "stat:MedMed"),
					Insert("Quadratic Regression...", "stat:QuadReg"),
					Insert("Cubic Regression...", "stat:CubicReg"),
					Insert("Quartic Regression...", "stat:QuartReg"),
					Insert("Power Regression...", "stat:PowerReg"),
					Insert("Exponential Regression...", "stat:ExpReg"),
					Insert("Logarithmic Regression...", "stat:LnReg"),
					Insert("Sinusoidal Regression...", "stat:SinReg"),
					Insert("Logistic Regression (d=0)...", "stat:Logistic"),
					Insert("Logistic Regression (d≠0)...", "stat:LogisticD"),
					Insert("Multiple Linear Regression...", "stat:MultReg"),
				],
			),
			Sub(
				"Distributions",
				&[
					Insert("Normal Pdf...", "stat:normPdf"),
					Insert("Normal Cdf...", "stat:normCdf"),
					Insert("Inverse Normal...", "stat:invNorm"),
					Insert("t Pdf...", "stat:tPdf"),
					Insert("t Cdf...", "stat:tCdf"),
					Insert("Inverse t...", "stat:invt"),
					Insert("χ² Pdf...", "stat:chi2Pdf"),
					Insert("χ² Cdf...", "stat:chi2Cdf"),
					Insert("Inverse χ²...", "stat:invChi2"),
					Insert("Binomial Pdf...", "stat:binomPdf"),
					Insert("Binomial Cdf...", "stat:binomCdf"),
					Insert("Inverse Binomial...", "stat:invBinom"),
					Insert("Inverse Binomial N...", "stat:invBinomN"),
					Insert("\u{F021} Pdf...", "stat:FPdf"),
					Insert("\u{F021} Cdf...", "stat:FCdf"),
					Insert("Inverse \u{F021}...", "stat:invF"),
					Insert("Geometric Pdf...", "stat:geomPdf"),
					Insert("Geometric Cdf...", "stat:geomCdf"),
					Insert("Poisson Pdf...", "stat:poissPdf"),
					Insert("Poisson Cdf...", "stat:poissCdf"),
				],
			),
			Sub(
				"Confidence Intervals",
				&[
					Insert("z Interval...", "stat:zInterval"),
					Insert("t Interval...", "stat:tInterval"),
					Insert("2-Sample z Interval...", "stat:zInterval_2Samp"),
					Insert("2-Sample t Interval...", "stat:tInterval_2Samp"),
					Insert("1-Prop z Interval...", "stat:zInterval_1Prop"),
					Insert("2-Prop z Interval...", "stat:zInterval_2Prop"),
					Insert("Linear Reg t Intervals...", "stat:LinRegtIntervals"),
					Insert("Multiple Reg Intervals...", "stat:MultRegIntervals"),
				],
			),
			Sub(
				"Stat Tests",
				&[
					Insert("z Test...", "stat:zTest"),
					Insert("t Test...", "stat:tTest"),
					Insert("2-Sample z Test...", "stat:zTest_2Samp"),
					Insert("2-Sample t Test...", "stat:tTest_2Samp"),
					Insert("1-Prop z Test...", "stat:zTest_1Prop"),
					Insert("2-Prop z Test...", "stat:zTest_2Prop"),
					Insert("χ² GOF...", "stat:chi2GOF"),
					Insert("χ² 2-way Test...", "stat:chi22way"),
					Insert("2-Sample \u{F021} Test...", "stat:FTest_2Samp"),
					Insert("Linear Reg t Test...", "stat:LinRegtTest"),
					Insert("Multiple Reg Tests...", "stat:MultRegTests"),
					Insert("ANOVA...", "stat:ANOVA"),
					Insert("ANOVA 2-Way...", "stat:ANOVA2way"),
				],
			),
		],
	),
	Sub(
		"Table",
		&[
			Insert("Switch to Table", "switch-table"),
			Insert("Switch to Lists & Spreadsheet", "switch-lists"),
		],
	),
];

const TABLE_RESIZE: Item = Sub(
	"Resize",
	&[
		Insert("Resize Column Width", "table-resize"),
		Insert("Maximize Column Width", "table-max"),
		Insert("Minimize Column Width", "table-min"),
		Off("Auto-size"),
	],
);
const DELETE_COLUMN: Item = Insert("Delete Column", "table-delete");
const CHOOSE: Item = Insert("Choose...", "table-choose");
const EDIT_EXPRESSION: Item = Insert("Edit Expression", "table-edit");
const EDIT_SETTINGS: Item = Insert("Edit Table Settings...", "table-settings");

/// The menu of a page that shows its function table (TI runs 9 and 11).
pub const TABLE_MENU: &[Item] = &[
	Sub("Actions", &[TABLE_RESIZE]),
	Sub(
		"Table",
		&[
			Insert("Switch to Lists & Spreadsheet", "switch-lists"),
			DELETE_COLUMN,
			CHOOSE,
			EDIT_EXPRESSION,
			EDIT_SETTINGS,
		],
	),
];

/// The menu of the split-screen table beside a Graphs page.
pub const SPLIT_TABLE_MENU: &[Item] = &[
	Sub("Actions", &[TABLE_RESIZE]),
	Sub(
		"Table",
		&[
			Insert("Remove Table", "remove-table"),
			DELETE_COLUMN,
			CHOOSE,
			EDIT_EXPRESSION,
			EDIT_SETTINGS,
		],
	),
];

/// The context menu of a function table.
pub const TABLE_CONTEXT: &[Item] = &[
	Insert("Copy", "table-copy"),
	DELETE_COLUMN,
	CHOOSE,
	EDIT_EXPRESSION,
	TABLE_RESIZE,
];

/// The right-click menu of the selection, in TI's sections and order (runs 9 and 12). The view puts `Variables` first in
/// the last section of a data cell, in the second one of a name or formula cell.
pub fn context(s: &Selection) -> Vec<Item> {
	let (c0, c1, r0, r1) = s.rect();
	let several = |one: Item, more: Item, many: bool| if many { more } else { one };
	let (cut, copy, paste) = (Action("Cut", "cut"), Action("Copy", "copy"), Action("Paste", "paste"));
	let quick = Insert("Quick Graph", "quick-graph");
	let summary = Insert("Summary Plot", "summary-plot");
	let mut out = vec![cut, copy, paste, Separator];
	let rest = if s.columns() {
		vec![
			Insert("Insert Column", "insert-column"),
			several(
				Insert("Delete Column", "delete"),
				Insert("Delete Columns", "delete"),
				c1 > c0,
			),
			Insert("Move Column", "move-column"),
			RESIZE,
			DATA,
		]
	} else if s.rows() {
		vec![
			Insert("Resize Row", "resize-height"),
			Insert("Insert Row", "insert-row"),
			several(Insert("Delete Row", "delete"), Insert("Delete Rows", "delete"), r1 > r0),
		]
	} else if s.cursor.row == NAME_ROW {
		out.remove(1);
		vec![Separator, RESIZE, summary, quick]
	} else if s.cursor.row == FORMULA_ROW {
		vec![
			Insert("Generate Sequence", "sequence"),
			CAPTURE,
			Insert("Clear Data", "clear"),
			Separator,
			RESIZE,
			summary,
			quick,
		]
	} else {
		vec![
			Insert("Insert Cell", "insert-cell"),
			several(
				Insert("Delete Cell", "delete"),
				Insert("Delete Cells", "delete"),
				c1 > c0 || r1 > r0,
			),
			Insert("Fill", "fill"),
			Separator,
			RESIZE,
			summary,
			quick,
		]
	};
	out.extend(rest);
	out
}

/// The whole row is selected (Left from column A).
pub const ROW_COL: i32 = -1;
const LAST_COL: i32 = COLUMNS as i32 - 1;

/// A cell position: column from 0 (or [`ROW_COL`]) and row from 1 (or one of the header rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pos {
	/// Column index.
	pub col: i32,
	/// Row.
	pub row: i32,
}

impl Pos {
	/// A position.
	pub const fn new(col: i32, row: i32) -> Pos {
		Pos { col, row }
	}

	/// The data row from 1, if this is a data cell.
	pub fn data_row(self) -> Option<u32> {
		u32::try_from(self.row).ok().filter(|&r| r >= 1 && self.col >= 0)
	}

	/// The column index, if a column is addressed.
	pub fn column(self) -> Option<usize> {
		usize::try_from(self.col).ok()
	}
}

/// The cursor and, for a range, the cell where Shift selection started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
	/// Where the keyboard is.
	pub cursor: Pos,
	/// The other corner of the range (equal to `cursor` for one cell).
	pub anchor: Pos,
}

impl Default for Selection {
	fn default() -> Self {
		Selection::at(Pos::new(0, 1))
	}
}

impl Selection {
	/// One cell.
	pub fn at(p: Pos) -> Selection {
		Selection { cursor: p, anchor: p }
	}

	/// Whole columns are selected.
	pub fn columns(&self) -> bool {
		self.cursor.row == COLUMN_ROW
	}

	/// Whole rows are selected.
	pub fn rows(&self) -> bool {
		self.cursor.col == ROW_COL
	}

	/// The selected rectangle: first and last column, first and last row. Whole columns span rows 1 to 2500,
	/// whole rows columns A to Z.
	pub fn rect(&self) -> (i32, i32, i32, i32) {
		let (a, c) = (self.anchor, self.cursor);
		let (mut c0, mut c1) = (a.col.min(c.col), a.col.max(c.col));
		let (mut r0, mut r1) = (a.row.min(c.row), a.row.max(c.row));
		if self.columns() {
			(r0, r1) = (1, LAST_ROW);
		}
		if self.rows() {
			(c0, c1) = (0, LAST_COL);
		}
		(c0, c1, r0, r1)
	}

	/// Whether a cell is in the selection.
	pub fn contains(&self, p: Pos) -> bool {
		let (c0, c1, r0, r1) = self.rect();
		(c0..=c1).contains(&p.col) && (r0..=r1).contains(&p.row)
	}

	/// An arrow key: Up from the name cell selects the column, Left from column A the row; any other key on such a
	/// selection goes back to a cell. With `extend` (Shift) the anchor stays and a selection stays in its kind.
	pub fn step(&mut self, dcol: i32, drow: i32, extend: bool) {
		let mut p = self.cursor;
		if extend {
			p.col = (p.col + dcol).clamp(if self.rows() { ROW_COL } else { 0 }, LAST_COL);
			let top = if self.columns() {
				COLUMN_ROW
			} else {
				1.min(self.anchor.row)
			};
			p.row = (p.row + drow).clamp(top, LAST_ROW);
			if self.columns() {
				p.row = COLUMN_ROW;
			}
			if self.rows() {
				p.col = ROW_COL;
			}
			self.cursor = p;
			return;
		}
		if self.columns() {
			// From a selected column: Down goes back to its name cell, Left and Right move the selection.
			p = if drow > 0 {
				Pos::new(p.col, NAME_ROW)
			} else {
				Pos::new((p.col + dcol).clamp(0, LAST_COL), COLUMN_ROW)
			};
		} else if self.rows() {
			p = if dcol > 0 {
				Pos::new(0, p.row)
			} else {
				Pos::new(ROW_COL, (p.row + drow).clamp(1, LAST_ROW))
			};
		} else {
			p.row = (p.row + drow).clamp(COLUMN_ROW, LAST_ROW);
			p.col += dcol;
			if p.col < 0 {
				// Only a data row can be selected whole.
				p.col = if p.row >= 1 { ROW_COL } else { 0 };
			}
			p.col = p.col.min(LAST_COL);
		}
		*self = Selection::at(p);
	}
}

/// What a cell shows: its value in the document's display format (the value is stored in full precision); a
/// string without its quotes.
pub fn shown(data: &str, settings: &DisplaySettings) -> String {
	if data == "undef" {
		return "#UNDEF".to_owned();
	}
	let (sign, d) = data.strip_prefix('−').map_or(("", data), |d| ("−", d));
	// A typed fraction is stored as typed (`2/4`) and shown reduced (`1/2`).
	// shortcut: exact form only; TI's Approximate mode would show a decimal.
	if let Some((Ok(a), Ok(b))) = d.split_once('/').map(|(a, b)| (a.parse::<u64>(), b.parse::<u64>()))
		&& b != 0
	{
		let (mut g, mut r) = (a, b);
		while r != 0 {
			(g, r) = (r, g % r);
		}
		return if b == g {
			format!("{sign}{}", a / g)
		} else {
			format!("{sign}{}/{}", a / g, b / g)
		};
	}
	match data.strip_prefix('"').and_then(|d| d.strip_suffix('"')) {
		// TI's private glyphs (x̄ is U+F003 in OneVar's labels) as Unicode.
		Some(s) if !s.contains('"') => nspire_math::chars::to_unicode(s),
		_ => nspire_math::parse(data).map_or_else(
			|_| data.to_owned(),
			|n| nspire_math::to_linear(&nspire_math::format::format_result(&n, settings)),
		),
	}
}

/// A stored number as Rust reads it: TI's minus and exponent signs (U+2212, U+F000 `ᴇ`) in ASCII.
pub fn ascii_number(data: &str) -> String {
	data.chars()
		.map(|c| match c {
			'−' => '-',
			'\u{F000}' | 'ᴇ' => 'e',
			c => c,
		})
		.collect()
}

/// Whether TI shows a value right-aligned, as a number: a decimal or a fraction of integers. Text and
/// expressions (`2+3`, `x+1`) are left-aligned.
pub fn is_number(data: &str) -> bool {
	let d = data.strip_prefix('−').unwrap_or(data);
	let integer = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
	let decimal = d.starts_with(|c: char| c.is_ascii_digit() || c == '.')
		&& !d.contains(|c: char| c.is_ascii_alphabetic() && c != 'E')
		&& ascii_number(d).parse::<f64>().is_ok_and(f64::is_finite);
	decimal || d.split_once('/').is_some_and(|(a, b)| integer(a) && integer(b))
}

/// Where a value sorts: numbers by size, then text, then empty and void cells (last either way, as TI's `SortA`).
fn sort_key(data: &str) -> (u8, f64, &str) {
	let n = ascii_number(data);
	let number = match n.split_once('/') {
		Some((a, b)) => a.parse::<f64>().ok().zip(b.parse::<f64>().ok()).map(|(a, b)| a / b),
		None => n.parse::<f64>().ok(),
	};
	match number.filter(|x| x.is_finite()) {
		_ if data.is_empty() || data == "_" => (2, 0.0, ""),
		Some(x) => (0, x, ""),
		None => (1, 0.0, data),
	}
}

/// Actions ▸ Sort: rows `rows` of `columns` reordered by the values of column `key`, the other columns along. Returns
/// the entries to store (empty text clears a cell), the column formulas to remove and whether a formula is
/// overwritten: a cell that computes keeps its value only, and a formula column keeps its values as typed cells.
pub fn sort(
	sheet: &Spreadsheet,
	columns: RangeInclusive<usize>,
	rows: RangeInclusive<u32>,
	key: usize,
	descending: bool,
) -> (Vec<(usize, u32, String)>, Vec<usize>, bool) {
	let cols: Vec<usize> = columns.filter(|&c| c < sheet.columns.len()).collect();
	let by_row: Vec<HashMap<u32, &Cell>> = cols
		.iter()
		.map(|&c| sheet.columns[c].cells.iter().rev().map(|x| (x.row, x)).collect())
		.collect();
	let k = cols.iter().position(|&c| c == key).unwrap_or(0);
	let mut lines: Vec<(u32, Vec<Option<&Cell>>)> = rows
		.clone()
		.map(|r| (r, by_row.iter().map(|m| m.get(&r).copied()).collect()))
		.collect();
	fn value<'c>(line: &(u32, Vec<Option<&'c Cell>>), k: usize) -> &'c str {
		line.1.get(k).copied().flatten().map_or("", |x| x.data.as_str())
	}
	lines.sort_by(|a, b| {
		let (x, y) = (sort_key(value(a, k)), sort_key(value(b, k)));
		let o = x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)).then(x.2.cmp(y.2));
		if descending && x.0 == y.0 && x.0 < 2 {
			o.reverse()
		} else {
			o
		}
	});
	let formulas: Vec<usize> = cols
		.iter()
		.copied()
		.filter(|&c| sheet.columns[c].formula.is_some())
		.collect();
	let mut overwrites = !formulas.is_empty();
	let mut out = Vec::new();
	for (row, (from, line)) in rows.zip(lines) {
		for (i, (&c, cell)) in cols.iter().zip(line).enumerate() {
			let computes = cell.is_some_and(|x| x.formula.starts_with('=') && edit_text(x) == x.formula);
			overwrites |= computes;
			// An unmoved value, or nothing moving onto nothing, changes nothing.
			if (from == row && !computes) || (cell.is_none() && !by_row[i].contains_key(&row)) {
				continue;
			}
			let text = match cell {
				Some(x) if computes && !x.data.is_empty() => x.data.clone(),
				Some(x) => edit_text(x),
				None => String::new(),
			};
			out.push((c, row, text));
		}
	}
	(out, formulas, overwrites)
}

/// The text a cell's editor starts with: the value when the cell only stores it (`=0.5` holding `0.5`), else
/// the formula.
pub fn edit_text(cell: &Cell) -> String {
	match cell.formula.strip_prefix('=') {
		Some(f) if f == cell.data => f.to_owned(),
		_ => cell.formula.clone(),
	}
}

/// What `typed` stores in a cell that held `stored`: the editor shows TI's private letters as ordinary ones (`F`,
/// `x̄`, `ᴇ`). An `F`, `π`, `⁻¹` or `₁₀` can be meant as it is, so those come back only in the words of `stored`.
pub fn retyped(stored: &str, typed: &str) -> String {
	use nspire_math::chars::{INVERSE, PUA_TABLE, pua, to_unicode};
	let mut text = typed.to_owned();
	for word in stored.split(|c: char| !c.is_alphanumeric() && c != '_' && pua(c).is_none()) {
		let shown = to_unicode(word);
		if shown != word {
			text = text.replace(&shown, word);
		}
	}
	for p in PUA_TABLE {
		if !matches!(p.code, '\u{F006}' | '\u{F021}' | INVERSE | '\u{F045}') {
			text = text.replace(p.unicode, p.code.encode_utf8(&mut [0; 4]));
		}
	}
	text
}

/// The formula a typed cell entry stores; `None` empties the cell. A formula (`=a1*2`) keeps its text and gets its
/// value from the engine ([`compute`]). Anything else is stored unevaluated, as its own value, in TI's linear form
/// (`2+3`, `−5`, `1.5` for `1.50`).
pub fn entry(text: &str) -> Option<String> {
	let t = text.trim();
	if t.is_empty() || t.starts_with('=') {
		return Some(t.to_owned()).filter(|t| !t.is_empty());
	}
	Some(nspire_math::parse(t).map_or_else(|_| t.to_owned(), |n| nspire_math::to_linear(&n)))
}

/// The column's cell in data row `row`, if stored.
pub fn cell(sheet: &Spreadsheet, col: usize, row: u32) -> Option<&Cell> {
	sheet.columns.get(col)?.cell(row)
}

/// The last data row with a stored cell (0 for an empty page).
pub fn last_row(sheet: &Spreadsheet) -> u32 {
	sheet
		.columns
		.iter()
		.flat_map(|c| c.cells.iter().map(|x| x.row))
		.max()
		.unwrap_or(0)
}

/// TI's column letter of index `i`.
pub fn letter(i: usize) -> String {
	Spreadsheet::column_letter(i)
}

/// A reference in a formula: one cell, a range of cells, or a whole column (`a[]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ref {
	/// `a1`, `$a$1`.
	Cell(usize, u32),
	/// `a1:b3`, corners in any order.
	Range(usize, u32, usize, u32),
	/// `a[]`, or the list of `a[n]`.
	Column(usize),
}

/// A cell reference at the start of `s` (`$a$1`): column, row and its length in bytes.
fn cell_ref(s: &str) -> Option<(usize, u32, usize)> {
	let b = s.as_bytes();
	let mut i = usize::from(b.first() == Some(&b'$'));
	let col = b.get(i).filter(|c| c.is_ascii_alphabetic())?.to_ascii_lowercase() - b'a';
	i += 1;
	i += usize::from(b.get(i) == Some(&b'$'));
	let start = i;
	while b.get(i).is_some_and(u8::is_ascii_digit) {
		i += 1;
	}
	let row: u32 = s.get(start..i)?.parse().ok()?;
	// `a1x` is a name, not a reference, and `f1(a[])` a call.
	if row == 0 || row > MAX_ROWS || b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || b"_(".contains(c)) {
		return None;
	}
	Some((usize::from(col), row, i))
}

/// A column's list at the start of `s`: `a[]`, its element `a[12]`, or the `a` of `a[n+1]`; not a matrix's `m[1,2]`.
/// The reference and its length in bytes.
fn element_ref(s: &str) -> Option<(Ref, usize)> {
	let c = s.bytes().next().filter(u8::is_ascii_alphabetic)?;
	let col = usize::from(c.to_ascii_lowercase() - b'a');
	let index = s[1..].strip_prefix('[')?.split_once(']')?.0;
	match index.parse::<u32>() {
		_ if index.is_empty() => Some((Ref::Column(col), 3)),
		Ok(row) if (1..=MAX_ROWS).contains(&row) => Some((Ref::Cell(col, row), index.len() + 3)),
		_ => (!index.contains(',')).then_some((Ref::Column(col), 1)),
	}
}

/// The cell a typed reference names (`b12`, `$B$12`), for Go To.
pub fn parse_ref(text: &str) -> Option<Pos> {
	let t = text.trim();
	let (col, row, len) = cell_ref(t)?;
	(len == t.len()).then(|| Pos::new(col as i32, row as i32))
}

/// The column formula TI's Sequence dialog writes from its fields (formula, initial terms, n0, nMax, nStep,
/// ceiling): `=seqgen(n^2,n,u,{1,5},{},1)`. When the formula, n0 or nMax is empty, or one does not parse: the field at
/// fault, and the title and text of TI's message.
pub fn seqgen(fields: &[String]) -> Result<String, (usize, &'static str, &'static str)> {
	const EMPTY: &str = "Type values for Formula, n0 and nMax.";
	let f: Vec<&str> = fields.iter().map(|s| s.trim()).collect();
	let [formula, init, n0, max, step, ceiling] = f[..] else {
		return Err((0, "Sequence Error", EMPTY));
	};
	if let Some(i) = [0, 2, 3].into_iter().find(|&i| f[i].is_empty()) {
		return Err((i, "Sequence Error", EMPTY));
	}
	let init = init.trim_start_matches('{').trim_end_matches('}');
	let step = if step.is_empty() { "1" } else { step };
	let ceiling = if ceiling.is_empty() {
		String::new()
	} else {
		format!(",{ceiling}")
	};
	let text = format!("seqgen({formula},n,u,{{{n0},{max}}},{{{init}}},{step}{ceiling})");
	let parses = |text: &str| nspire_math::parse(&substitute(text, |_| "1".into()).0).is_ok();
	if parses(&text) {
		return Ok(format!("={text}"));
	}
	let wrong = f.iter().position(|t| !t.is_empty() && !parses(&format!("{{{t}}}")));
	Err((wrong.unwrap_or(0), "Syntax Error", "Syntax"))
}

/// Rewrites a formula with every reference replaced by `value(reference)`; `'name` loses its quote mark (a
/// variable, not a cell). Strings are left alone. Returns the text and the references in order.
pub fn substitute(formula: &str, mut value: impl FnMut(Ref) -> String) -> (String, Vec<Ref>) {
	scan(formula, false, |r, _| value(r))
}

/// Rewrites every cell reference of a formula with `to(column, row, column is absolute, row is absolute)`; the
/// rest, `a[]`, strings and `'names` included, stays as typed.
pub fn move_refs(formula: &str, to: impl Fn(usize, u32, bool, bool) -> (usize, u32)) -> String {
	let part = |p: &str| {
		let col_abs = p.starts_with('$');
		let row_abs = p.get(usize::from(col_abs) + 1..).is_some_and(|r| r.starts_with('$'));
		let Some((c, r, _)) = cell_ref(p) else {
			return p.to_owned();
		};
		let (c, r) = to(c, r, col_abs, row_abs);
		let abs = |a: bool| if a { "$" } else { "" };
		let c = letter(c.min(COLUMNS - 1)).to_lowercase();
		format!("{}{c}{}{}", abs(col_abs), abs(row_abs), r.clamp(1, MAX_ROWS))
	};
	let (text, _) = scan(formula, true, |r, t| match r {
		Ref::Column(_) => t.to_owned(),
		_ => t.split(':').map(part).collect::<Vec<_>>().join(":"),
	});
	format!("={text}")
}

/// The cell and column formula edits that keep references on the same cells when rows of `columns` from row
/// `from` on move by `by` rows: an insert before `from`, or a delete of the rows just above it. Cells are addressed
/// where they are after the move; formula cells in deleted rows are left out.
pub fn moved_formulas(sheet: &Spreadsheet, columns: RangeInclusive<usize>, from: u32, by: i32) -> Vec<ListsEdit> {
	let moves = |c: usize, r: u32| columns.contains(&c) && r >= from;
	let at = |c: usize, r: u32| if moves(c, r) { r.saturating_add_signed(by) } else { r };
	let gone = |c: usize, r: u32| by < 0 && columns.contains(&c) && r < from && r.saturating_add_signed(-by) >= from;
	// Comparing with an unmoved rewrite ignores the case and spacing the rewrite changes.
	let moved = |f: &str| {
		let new = move_refs(f, |c, r, _, _| (c, at(c, r)));
		(new != move_refs(f, |c, r, _, _| (c, r))).then_some(new)
	};
	let mut out = Vec::new();
	for (c, col) in sheet.columns.iter().enumerate() {
		for cell in col
			.cells
			.iter()
			.filter(|x| x.formula.starts_with('=') && !gone(c, x.row))
		{
			if let Some(formula) = moved(&cell.formula) {
				let cell = Cell {
					row: at(c, cell.row),
					formula,
					data: cell.data.clone(),
				};
				out.push(ListsEdit::SetCell { column: c, cell });
			}
		}
		if let Some(formula) = col.formula.as_deref().and_then(moved) {
			out.push(ListsEdit::SetColumnFormula {
				column: c,
				formula: Some(formula),
			});
		}
	}
	out
}

/// Data ▸ Data Capture's column formula, `=capture('var,1)` (Automatic) or `=capture('var,0)` (Manual), also without
/// TI's quote mark: the variable and whether the column is Automatic. `None` for anything else.
pub fn capture_of(formula: &str) -> Option<(&str, bool)> {
	let f = formula.trim().strip_prefix('=')?.trim_start();
	f.get(..8).filter(|h| h.eq_ignore_ascii_case("capture("))?;
	let (name, mode) = f[8..].trim_end().strip_suffix(')')?.rsplit_once(',')?;
	let name = name.trim();
	let name = name.strip_prefix('\'').unwrap_or(name).trim_start();
	let automatic = match mode.trim() {
		"1" => true,
		"0" => false,
		_ => return None,
	};
	nspire_doc::sym::valid_name(name).then_some((name, automatic))
}

/// The column formula TI stores for Data Capture: `=capture('v,1)`, a quote mark before the name (TI run 6).
pub fn capture_formula(name: &str, automatic: bool) -> String {
	format!("=capture('{name},{})", u8::from(automatic))
}

/// Data Capture jobs: after another application stored `names` (empty: not known), the Automatic columns that
/// capture one of them; with `None` (Ctrl+.), every Manual column.
pub fn captures(sheet: &Spreadsheet, names: Option<&[String]>) -> Vec<Job> {
	let columns = sheet.columns.iter().enumerate();
	let mut jobs: Vec<Job> = columns
		.filter_map(|(c, col)| {
			let (name, automatic) = capture_of(col.formula.as_deref()?)?;
			let hit = match names {
				Some(n) => automatic && (n.is_empty() || n.iter().any(|m| m.eq_ignore_ascii_case(name))),
				None => !automatic,
			};
			hit.then(|| Job::Capture(c, name.to_owned(), !automatic))
		})
		.collect();
	let captured = jobs.iter().filter_map(|j| match j {
		Job::Capture(c, ..) => Some((*c, 0)),
		_ => None,
	});
	let captured: Vec<(usize, u32)> = captured.collect();
	jobs.extend(dependents(sheet, &captured));
	jobs.retain(|j| !matches!(j, Job::Column(_, f) if is_capture(f)));
	jobs
}

/// Captured cells among the results of a run with captures go after the rows the page holds `now`: it may have recorded
/// another value since the run started. Automatic records no value twice in a row. Returns the columns where that
/// happened, for [`dependents`]: the run computed what reads them without the other value.
pub fn place_captured(now: &Spreadsheet, edits: &mut Vec<ListsEdit>) -> Vec<(usize, u32)> {
	let mut moved = Vec::new();
	edits.retain_mut(|e| {
		let ListsEdit::SetCell { column, cell } = e else {
			return true;
		};
		let col = now
			.columns
			.get(*column)
			.filter(|_| cell.formula[..] == format!("={}", cell.data));
		let kind = col.and_then(|c| Some((c, capture_of(c.formula.as_deref()?)?.1)));
		let Some((col, automatic)) = kind else { return true };
		let last = col.cells.iter().filter(|x| !x.data.is_empty()).max_by_key(|x| x.row);
		let row = last.map_or(1, |x| x.row + 1);
		if row != std::mem::replace(&mut cell.row, row) {
			moved.push((*column, 0));
		}
		cell.row <= MAX_ROWS && !(automatic && last.is_some_and(|x| x.data == cell.data))
	});
	moved
}

/// Actions ▸ Resize ▸ Maximize and Minimize Column Width: TI's 228 and 44 handheld pixels on any contents (TI run 6).
pub const MAX_RESIZE: u32 = 228;
/// See [`MAX_RESIZE`].
pub const MIN_RESIZE: u32 = 44;

/// Resize Column Width: Right widens and Left narrows a column by one character, 8 handheld pixels (TI run 6), within
/// Minimize's and Maximize's widths; a width outside them (a drag, a document) only moves towards them.
pub fn resize_step(width: u32, wider: bool) -> u32 {
	let w = width.clamp(1, MAX_WIDTH);
	if wider {
		(w + 8).min(MAX_RESIZE).max(w)
	} else {
		w.saturating_sub(8).max(MIN_RESIZE).min(w)
	}
}

/// The window actions of the menu items that grey with the selection, one per enable rule ([`enabled`]).
pub const ACTIONS: [&str; 25] = [
	"lists-any",
	"lists-recalculate",
	"lists-single",
	"lists-max-width",
	"lists-min-width",
	"lists-row-height",
	"lists-select-row",
	"lists-select-column",
	"lists-select-range",
	"lists-sort",
	"lists-insert-cell",
	"lists-insert-row",
	"lists-fill",
	"lists-typed",
	"lists-list-ops",
	"lists-clear",
	"lists-never",
	"lists-quick-graph",
	"lists-stat",
	"lists-dist",
	"lists-table",
	// Only the function table turns these on ([`crate::ui::lists::enabled`]).
	"lists-in-table",
	"lists-table-width",
	"lists-table-max",
	"lists-table-min",
];

/// The Distributions submenu's dialogs, the `stat:` ids that follow TI's distribution rule.
const DISTRIBUTIONS: [&str; 20] = [
	"normPdf",
	"normCdf",
	"invNorm",
	"tPdf",
	"tCdf",
	"invt",
	"chi2Pdf",
	"chi2Cdf",
	"invChi2",
	"binomPdf",
	"binomCdf",
	"invBinom",
	"invBinomN",
	"FPdf",
	"FCdf",
	"invF",
	"geomPdf",
	"geomCdf",
	"poissPdf",
	"poissCdf",
];

/// The distributions TI opens its own Lists form for on a cell; OK stores the formula at once. The others open the
/// Calculator's form and type their command into the cell editor (TI code, TI run 7).
const LISTS_FORM: [&str; 8] = [
	"normPdf", "normCdf", "tPdf", "tCdf", "chi2Pdf", "chi2Cdf", "FPdf", "FCdf",
];

/// Whether OK in distribution `id`'s form stores its cell at once (TI's Lists form), not through the cell editor.
pub fn lists_form(id: &str) -> bool {
	LISTS_FORM.contains(&id)
}

/// The Pdf and Cdf forms with Draw (TI run 8): the dialog, the curve's `FunctionSubType` and the command's place in
/// the Calculator's statistics menu (`statIndex`), each read in a file that TI's software saved: it ends on a document
/// with a wrong place.
const DRAWN: [(&str, u32, u32); 8] = [
	("normPdf", 14, 36),
	("normCdf", 14, 37),
	("tPdf", 15, 39),
	("tCdf", 15, 40),
	("chi2Pdf", 16, 42),
	("chi2Cdf", 16, 43),
	("FPdf", 17, 44),
	("FCdf", 17, 45),
];

/// The tests that Draw shows: the dialog, TI's `FunctionSubType` of the test, and its `statIndex` as in [`DRAWN`].
const DRAWN_TESTS: [(&str, u32, u32); 8] = [
	("zTest", 18, 15),
	("tTest", 19, 16),
	("zTest_2Samp", 20, 17),
	("tTest_2Samp", 21, 18),
	("zTest_1Prop", 22, 19),
	("zTest_2Prop", 23, 20),
	("chi2GOF", 24, 21),
	("FTest_2Samp", 25, 23),
];

/// The `Draw:` box of form `id` in Lists & Spreadsheet: `Plot pdf` for a Pdf, `Shade area` for a Cdf, `Shade P
/// Value` for a test.
pub fn draw_label(id: &str) -> Option<&'static str> {
	if DRAWN_TESTS.iter().any(|d| d.0 == id) {
		return Some("Shade P Value");
	}
	DRAWN
		.iter()
		.find(|d| d.0 == id)
		.map(|d| if d.0.ends_with("Cdf") { "Shade area" } else { "Plot pdf" })
}

/// A test's command (`tTest 1,a[],1,0: stat.results`) as its name and arguments.
pub fn test_arguments(command: &str) -> Option<(String, Vec<String>)> {
	let (name, args) = command.trim().trim_end_matches(": stat.results").split_once(' ')?;
	let call = format!("{name}({args})");
	let (name, args) = arguments(&call)?;
	Some((
		name.to_owned(),
		args.iter()
			.map(|a| a.replace('−', "-").split_whitespace().collect())
			.collect(),
	))
}

/// The values of a test's arguments (`a[]` as `{1,2,3}`), which Draw stores in the problem [TI].
pub fn argument_values(
	cas: &mut impl Cas,
	args: &[String],
	values: &HashMap<(usize, u32), String>,
	settings: &DisplaySettings,
) -> Vec<String> {
	let mut last: HashMap<usize, u32> = HashMap::new();
	for &(c, r) in values.keys() {
		let l = last.entry(c).or_default();
		*l = (*l).max(r);
	}
	let value = |a: &String| {
		let (text, _) = substitute(a, |r| ref_value(r, values, &last));
		let full = nspire_math::parse(&text)
			.ok()
			.and_then(|n| cas.evaluate(&n, settings).ok());
		full.map_or(text, |o| nspire_math::to_linear(&o.full))
	};
	args.iter().map(value).collect()
}

/// Shade P Value for test form `id`: `args` as typed, `values` what they hold ([`argument_values`]), its variables
/// numbered from `zzz_p{first}`. The link goes on the formula of the results' column. None when the test has no
/// result on the values.
pub fn drawn_test(id: &str, function: &str, args: &[String], values: &[String], first: u32) -> Option<Drawn> {
	let &(_, subtype, stat_index) = DRAWN_TESTS.iter().find(|d| d.0 == id)?;
	let t = super::testcurve::test(subtype, values)?;
	// An argument left out has neither a variable nor a value in the link.
	let mut next = first;
	let mut variables = Vec::new();
	let mut params = Vec::new();
	for v in values {
		if v.is_empty() {
			params.push(String::new());
			continue;
		}
		let name = format!("zzz_p{next}");
		next = next.saturating_add(1);
		variables.push(Variable::new(&name, VarKind::Function, v));
		params.push(name);
	}
	Some(Drawn {
		link: StatLink {
			function: function.to_owned(),
			symbols: params.iter().filter(|p| !p.is_empty()).cloned().collect(),
			values: args.iter().filter(|a| !a.is_empty()).cloned().collect(),
			stat_index,
			stats: id == "chi2GOF" || !values.iter().any(|v| v.starts_with('{')),
		},
		variables,
		curve: StatCurve {
			subtype,
			params,
			label: t.label,
			shade: None,
		},
		window: t.window,
	})
}

/// What Draw stores with a distribution's cell (TI runs 7 and 8): the cell's link, the variables that hold the
/// bounds and parameters, and the curve with its window.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
	/// The cell's link.
	pub link: StatLink,
	/// `zzz_pN` functions holding the values, numbered on from the problem's last.
	pub variables: Vec<Variable>,
	/// The curve of the new Data & Statistics pane.
	pub curve: StatCurve,
	/// Its window, `[xmin, xmax, ymin, ymax]`.
	pub window: [f64; 4],
}

/// The arguments of a command's call at its top level: `normCdf(−∞,f(1,2),0,1)` has four.
fn arguments(call: &str) -> Option<(&str, Vec<String>)> {
	let (name, rest) = call.split_once('(')?;
	let inner = rest.strip_suffix(')')?;
	let (mut out, mut depth, mut quoted, mut start) = (Vec::new(), 0i32, false, 0);
	for (i, c) in inner.char_indices() {
		match c {
			'"' => quoted = !quoted,
			'(' | '[' | '{' if !quoted => depth += 1,
			')' | ']' | '}' if !quoted => depth -= 1,
			',' if !quoted && depth == 0 => {
				out.push(inner[start..i].to_owned());
				start = i + 1;
			}
			_ => {}
		}
	}
	out.push(inner[start..].to_owned());
	Some((name, out))
}

/// Draw for form `id`'s `command` (`normCdf(0,1,0,1)`) in the cell at `column`, `row`.
pub fn drawn_cell(id: &'static str, command: &str, column: usize, row: u32) -> Option<DrawnTest> {
	let (function, args) = arguments(command)?;
	// TI's minus in ASCII, as in the cell; no spaces, which the link's values are separated by.
	let ascii = |a: &String| a.replace('−', "-").split_whitespace().collect();
	Some(DrawnTest {
		id,
		column,
		row,
		function: function.to_owned(),
		args: args.iter().map(ascii).collect(),
	})
}

/// What `t` draws; `values` is what its arguments hold ([`argument_values`]).
pub fn draw(t: &DrawnTest, values: &[String], first: u32) -> Option<Drawn> {
	if t.row == 0 {
		return drawn_test(t.id, &t.function, &t.args, values, first);
	}
	// A number stays as typed; a name or a cell gives its value.
	let held = t
		.args
		.iter()
		.zip(values)
		.map(|(a, v)| match super::datastats::number(a) {
			Some(_) => a.clone(),
			None => v.replace('−', "-"),
		});
	drawn(t.id, &t.function, &t.args, &held.collect::<Vec<_>>(), first)
}

/// The curve of a distribution, its variables numbered from `zzz_p{first}`; none when a value is not a number or the
/// curve has no window.
fn drawn(id: &str, function: &str, typed: &[String], args: &[String], first: u32) -> Option<Drawn> {
	let &(_, subtype, stat_index) = DRAWN.iter().find(|d| d.0 == id)?;
	let cdf = id.ends_with("Cdf");
	let (fixed, params) = args.split_at_checked(if cdf { 2 } else { 1 })?;
	let numbers = params
		.iter()
		.map(|a| super::datastats::number(a))
		.collect::<Option<Vec<f64>>>()?;
	let window = super::datastats::curve_window(subtype, &numbers)?;
	// A Pdf's x value gets no variable.
	let held = if cdf { args } else { params };
	let symbols: Vec<String> = (first..).take(held.len()).map(|n| format!("zzz_p{n}")).collect();
	let variables = symbols
		.iter()
		.zip(held)
		.map(|(n, v)| Variable::new(n, VarKind::Function, v))
		.collect();
	let shade = if cdf {
		let edge = |a: &str| super::datastats::number(a).map(|v| v.clamp(window[0], window[1]));
		Some((
			[symbols[0].clone(), symbols[1].clone()],
			[edge(&fixed[0])?, edge(&fixed[1])?],
		))
	} else {
		None
	};
	let pdf = StatCurve::NAMES.get(usize::try_from(subtype - 14).ok()?)?.1;
	let label = format!("{pdf}(x,\u{2009}{})", params.join(",\u{2009}"));
	let curve = StatCurve {
		subtype,
		params: symbols[symbols.len() - params.len()..].to_vec(),
		label,
		shade,
	};
	let link = StatLink {
		function: function.to_owned(),
		symbols,
		values: typed.to_vec(),
		stat_index,
		stats: false,
	};
	Some(Drawn {
		link,
		variables,
		curve,
		window,
	})
}

/// The number after the problem's last `zzz_pN` variable (TI run 8).
pub fn first_free(vars: &[Variable]) -> u32 {
	vars.iter()
		.filter_map(|v| v.name.to_lowercase().strip_prefix("zzz_p")?.parse::<u32>().ok())
		.max()
		.map_or(1, |n| n + 1)
}

/// A distribution's command as TI writes it into a cell: the function name in lower case and TI's minus in ASCII,
/// `=normcdf(-∞,1,0,1)` for `normCdf(−∞,1,0,1)` (TI run 7).
pub fn distribution_formula(command: &str) -> String {
	let (name, args) = command.split_once('(').unwrap_or((command, ""));
	let open = if command.contains('(') { "(" } else { "" };
	format!("={}{open}{}", name.to_lowercase(), args.replace('−', "-"))
}

/// The action ([`ACTIONS`]) of a [`MENU`] item's command.
pub fn action(command: &str) -> &'static str {
	match command {
		"recalculate" => "lists-recalculate",
		"resize-width" | "insert-column" | "sequence" => "lists-single",
		"max-width" => "lists-max-width",
		"min-width" => "lists-min-width",
		"resize-height" => "lists-row-height",
		"select-range" => "lists-select-range",
		"select-row" => "lists-select-row",
		"select-column" => "lists-select-column",
		"sort" => "lists-sort",
		"switch-table" => "lists-table",
		"table-resize" => "lists-table-width",
		"table-max" => "lists-table-max",
		"table-min" => "lists-table-min",
		c if c == "switch-lists" || c == "remove-table" || c.starts_with("table-") => "lists-in-table",
		"insert-cell" => "lists-insert-cell",
		"insert-row" => "lists-insert-row",
		"fill" => "lists-fill",
		"quick-graph" => "lists-quick-graph",
		"clear" => "lists-clear",
		"move-column" => "lists-stat",
		"mat▶list(▮)" => "lists-never",
		// TI's ids 0x13a9 and 0x13b6 to 0x13b8: while a data cell is edited they grey too.
		"randSamp(▮)" | "cumulativeSum(▮)" | "ΔList(▮)" | "augment(▮)" => "lists-list-ops",
		c if c.starts_with("capture:") => "lists-single",
		c if c.contains(super::calcmenu::CARET) => "lists-typed",
		c if c.strip_prefix("stat:").is_some_and(|d| DISTRIBUTIONS.contains(&d)) => "lists-dist",
		c if c.starts_with("stat:") => "lists-stat",
		_ => "lists-any",
	}
}

/// Whether the menu items of `action` are active on `sheet` with `s` selected, `editing` a cell: TI's switch
/// `FUN_180a4d520` and its state query (facts "Enable rules", rule 7). TI's kinds: rows, columns, a cell range (one
/// cell is a range of one), the formula cell, the name cell.
pub fn enabled(action: &str, s: &Selection, editing: bool, sheet: &Spreadsheet) -> bool {
	let (c0, c1, r0, r1) = s.rect();
	let (rows, columns) = (s.rows(), s.columns());
	let header = !rows && !columns && s.anchor == s.cursor && matches!(s.cursor.row, NAME_ROW | FORMULA_ROW);
	let range = !rows && !columns && !header;
	// TI counts columns on columns and ranges, rows on rows and ranges.
	let wide = (columns || range) && c1 > c0;
	let tall = (rows || range) && r1 > r0;
	let cell = range && !wide && !tall;
	// One column, one cell, the name or formula cell, no rows: the Resize, Insert Column and Data Capture rule.
	let single = !rows && !wide && !tall;
	let width = || sheet.columns.get(c0.max(0) as usize).map_or(DEFAULT_WIDTH, |c| c.width);
	let named = || {
		let c = sheet.columns.get(c0.max(0) as usize);
		c.and_then(|c| c.name.as_deref()).is_some_and(|n| !n.is_empty())
	};
	let formula = header && s.cursor.row == FORMULA_ROW;
	// While a cell is edited TI keeps only these active (and its state query narrows the typed functions).
	if editing {
		return match action {
			"lists-recalculate" => true,
			"lists-fill" => range,
			"lists-select-range" => cell,
			"lists-typed" | "lists-dist" => cell || formula,
			"lists-list-ops" => formula,
			_ => false,
		};
	}
	match action {
		"lists-any" | "lists-recalculate" => true,
		"lists-single" => single,
		"lists-max-width" => single && width() < MAX_RESIZE,
		"lists-min-width" => single && width() > MIN_RESIZE,
		"lists-row-height" => rows && !tall,
		"lists-select-row" => cell,
		"lists-select-column" => cell || header,
		"lists-sort" => columns || header || ((rows || range) && r1 > r0),
		// TI also asks the column; a column formula is the likely meaning [inferred].
		"lists-insert-cell" => {
			cell && sheet
				.columns
				.get(c0.max(0) as usize)
				.is_none_or(|c| c.formula.is_none())
		}
		"lists-insert-row" => cell || (rows && !tall),
		"lists-fill" => range,
		"lists-typed" | "lists-list-ops" => cell || header || (columns && !wide),
		// TI's state query: the column's data, from columns or its formula cell.
		"lists-clear" => columns || formula,
		"lists-quick-graph" => (columns || cell || header) && named(),
		"lists-stat" => !rows && !tall,
		"lists-dist" => cell || formula,
		"lists-table" => true,
		_ => false,
	}
}

/// Whether the Resize items act on the selection: one column, not rows (TI's enable rule).
pub fn one_column(s: &Selection) -> bool {
	let (c0, c1, ..) = s.rect();
	!s.rows() && c0 == c1 && c0 >= 0
}

/// The cell and column formula edits that keep references on the same columns when the columns from `from` on move
/// by `by`: an insert before `from`, or a delete of the columns just before it. Formulas are addressed where they are
/// after the move; those in deleted columns are left out.
// shortcut: TI's form is unobserved; this moves columns as TI moves rows, `a[]` and `$` references included.
pub fn moved_columns(sheet: &Spreadsheet, from: usize, by: isize) -> Vec<ListsEdit> {
	let at = |c: usize| if c >= from { c.saturating_add_signed(by) } else { c };
	let gone = |c: usize| by < 0 && c < from && c >= from.saturating_add_signed(by);
	remapped(sheet, &at, &gone)
}

/// The formula edits that keep references on the same columns after Move Column puts column `from` at `to`
/// ([`ListsEdit::MoveColumn`]).
// shortcut: TI's form is unobserved; references follow the column, as for Insert and Delete Column.
pub fn moved_column(sheet: &Spreadsheet, from: usize, to: usize) -> Vec<ListsEdit> {
	let at = |c: usize| match c {
		_ if c == from => to,
		_ if from < to && c > from && c <= to => c - 1,
		_ if to < from && c >= to && c < from => c + 1,
		_ => c,
	};
	remapped(sheet, &at, &|_| false)
}

/// Formula edits for columns that move to `at(c)`; columns that are `gone` are left out.
fn remapped(sheet: &Spreadsheet, at: &dyn Fn(usize) -> usize, gone: &dyn Fn(usize) -> bool) -> Vec<ListsEdit> {
	let rewrite = |f: &str, to: &dyn Fn(usize) -> usize| {
		let cells = move_refs(f, |c, r, _, _| (to(c), r));
		let (text, _) = scan(&cells, true, |r, t| match r {
			Ref::Column(c) | Ref::Cell(c, _) if t.len() == 1 || t[1..].starts_with('[') => {
				format!("{}{}", letter(to(c).min(COLUMNS - 1)).to_lowercase(), &t[1..])
			}
			_ => t.to_owned(),
		});
		format!("={text}")
	};
	// Comparing with an unmoved rewrite ignores the case and spacing the rewrite changes.
	let moved = |f: &str| {
		let new = rewrite(f, at);
		(new != rewrite(f, &|c| c)).then_some(new)
	};
	let mut out = Vec::new();
	for (c, col) in sheet.columns.iter().enumerate().filter(|(c, _)| !gone(*c)) {
		for cell in col.cells.iter().filter(|x| x.formula.starts_with('=')) {
			if let Some(formula) = moved(&cell.formula) {
				let cell = Cell {
					row: cell.row,
					formula,
					data: cell.data.clone(),
				};
				out.push(ListsEdit::SetCell { column: at(c), cell });
			}
		}
		if let Some(formula) = col.formula.as_deref().and_then(moved) {
			out.push(ListsEdit::SetColumnFormula {
				column: at(c),
				formula: Some(formula),
			});
		}
	}
	// Past column Z after an insert: the page drops it.
	out.retain(|e| !matches!(e, ListsEdit::SetCell { column, .. } | ListsEdit::SetColumnFormula { column, .. } if *column >= COLUMNS));
	out
}

/// The formula scanner of [`substitute`] and [`move_refs`]: `value` gets each reference and its text.
fn scan(formula: &str, keep_quotes: bool, mut value: impl FnMut(Ref, &str) -> String) -> (String, Vec<Ref>) {
	let text = formula.trim().strip_prefix('=').unwrap_or(formula.trim());
	let (mut out, mut refs, mut i) = (String::with_capacity(text.len()), Vec::new(), 0);
	let mut prev: Option<char> = None;
	while i < text.len() {
		let rest = &text[i..];
		let c = rest.chars().next().unwrap_or(' ');
		let name_char = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
		if c == '"' {
			let end = rest[1..].find('"').map_or(rest.len(), |j| j + 2);
			out.push_str(&rest[..end]);
			i += end;
			prev = Some('"');
			continue;
		}
		if c == '\'' {
			// `'name` is a variable, never a cell (`'f2`).
			let name: String = rest[1..]
				.chars()
				.take_while(|c| is_name_char(*c) || *c == '.')
				.collect();
			if keep_quotes {
				out.push('\'');
			}
			out.push_str(&name);
			i += 1 + name.len();
			prev = Some('a');
			continue;
		}
		// A number multiplies the reference after it (`2a1`); digits of a name (`x2a1`), `0b1` and `2E5` do not.
		let multiplied = prev.is_some_and(|p| p.is_ascii_digit()) && {
			let head = out.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
			!name_char(head.chars().last())
				&& !(out[head.len()..] == *"0" && matches!(c, 'b' | 'B' | 'h' | 'H'))
				&& !(c == 'E' && !rest[1..].starts_with('['))
		};
		let times = if multiplied && !keep_quotes { "*" } else { "" };
		if (multiplied || !name_char(prev)) && (c == '$' || c.is_ascii_alphabetic()) {
			if let Some((r, n)) = element_ref(rest) {
				out.push_str(times);
				out.push_str(&value(r, &rest[..n]));
				refs.push(r);
				i += n;
				prev = Some(']');
				continue;
			}
			if let Some((col, row, n)) = cell_ref(rest) {
				let (r, n) = match rest[n..].strip_prefix(':').and_then(cell_ref) {
					Some((c2, r2, m)) => (Ref::Range(col, row, c2, r2), n + 1 + m),
					None => (Ref::Cell(col, row), n),
				};
				out.push_str(times);
				out.push_str(&value(r, &rest[..n]));
				refs.push(r);
				i += n;
				prev = Some('a');
				continue;
			}
		}
		out.push(c);
		prev = Some(c);
		i += c.len_utf8();
	}
	(out, refs)
}

impl Ref {
	/// Whether the reference reads any cell of the column.
	pub fn reads_column(self, col: usize) -> bool {
		match self {
			Ref::Cell(c, _) | Ref::Column(c) => c == col,
			Ref::Range(c0, _, c1, _) => (c0.min(c1)..=c0.max(c1)).contains(&col),
		}
	}

	/// Whether the reference reads the cell.
	pub fn reads(self, col: usize, row: u32) -> bool {
		match self {
			Ref::Cell(c, r) => c == col && r == row,
			Ref::Range(c0, r0, c1, r1) => {
				(c0.min(c1)..=c0.max(c1)).contains(&col) && (r0.min(r1)..=r0.max(r1)).contains(&row)
			}
			Ref::Column(c) => c == col,
		}
	}
}

/// Drops the edits that would leave the page as it is: a cell set as it stands, or a column given the values it
/// holds.
pub fn drop_unchanged(sheet: &Spreadsheet, edits: &mut Vec<ListsEdit>) {
	// Reversed, so the first of two cells at one row wins, as in `Column::cell`.
	let cells: HashMap<(usize, u32), &Cell> = sheet
		.columns
		.iter()
		.enumerate()
		.flat_map(|(c, col)| col.cells.iter().rev().map(move |x| ((c, x.row), x)))
		.collect();
	edits.retain(|edit| match edit {
		ListsEdit::SetCell { column, cell } => cells.get(&(*column, cell.row)) != Some(&cell),
		ListsEdit::SetColumnValues { column, values } => !sheet
			.columns
			.get(*column)
			.is_some_and(|c| c.list_text() == format!("{{{}}}", values.join(","))),
		_ => true,
	});
}

/// Leaves of the row tree of a column ([`Formulas`]): a power of two above [`MAX_ROWS`].
const LEAVES: usize = 4096;

/// The row-tree nodes `(column, node)` that cover rows `r0..=r1` of column `c`: at most two a level.
fn cover(c: usize, r0: u32, r1: u32, out: &mut Vec<(usize, usize)>) {
	let (mut l, mut r) = (r0 as usize + LEAVES, r1 as usize + LEAVES + 1);
	while l < r {
		if l % 2 == 1 {
			out.push((c, l));
			l += 1;
		}
		if r % 2 == 1 {
			r -= 1;
			out.push((c, r));
		}
		(l, r) = (l / 2, r / 2);
	}
}

/// The cells a reference may read: a whole column counts as [`MAX_ROWS`].
fn area(r: Ref) -> usize {
	match r {
		Ref::Cell(..) => 1,
		Ref::Range(c0, r0, c1, r1) => (c0.abs_diff(c1) + 1) * (r0.abs_diff(r1) as usize + 1),
		Ref::Column(_) => MAX_ROWS as usize,
	}
}

/// The names, functions and numbers in a formula; the ⁻¹ after a name is none of it.
fn words(formula: &str) -> impl Iterator<Item = &str> {
	formula.split(|c: char| c == INVERSE || c != '.' && !is_name_char(c))
}

/// Whether a formula names `name` (any case): a list or variable it reads by name.
fn mentions(formula: &str, name: &str) -> bool {
	words(formula).any(|w| same_name(w, name))
}

/// What a statement of a statistics column copies to: `f1` of `CopyVar Stat.RegEqn,'f1`, `stat1.` of
/// `CopyVar Stat., Stat1.`.
fn copied_to(statement: &str) -> Option<String> {
	let (from, to) = statement.split_once(',')?;
	let copy = from.split_whitespace().next()?.eq_ignore_ascii_case("copyvar");
	copy.then(|| name_key(to.trim().trim_start_matches('\'')))
}

/// A page's formula cells and what each reads, as nodes of one binary tree over the rows of each column (a
/// segment tree): a cell is a leaf, a range a few nodes a column, a whole column or its list name the root. A cell's
/// ancestors are the nodes that hold it, so finding and ordering the formulas that read changed cells costs the size
/// of the formulas, never the size of their ranges.
struct Formulas<'a> {
	/// Column, row and formula of each formula cell; a foreign page can hold two at one row.
	cells: Vec<(usize, u32, &'a str)>,
	/// The nodes each formula reads.
	reads: Vec<Vec<(usize, usize)>>,
	/// The formulas that read each node.
	readers: HashMap<(usize, usize), Vec<usize>>,
}

/// The column a variable stored outside the page stands for in [`Formulas`]: `k` past the page's last column.
fn outside_column(sheet: &Spreadsheet, k: usize) -> usize {
	sheet.columns.len().max(COLUMNS) + k
}

impl<'a> Formulas<'a> {
	/// The formulas of `sheet`; a formula that names a list of the page reads its column, one that names the variable
	/// of a linked cell reads the cell, one that names a variable of `outside` reads a column of its own past the page.
	fn new(sheet: &'a Spreadsheet, outside: &[String]) -> Formulas<'a> {
		let mut f = Formulas {
			cells: Vec::new(),
			reads: Vec::new(),
			readers: HashMap::new(),
		};
		let mut names: HashMap<String, (usize, usize)> = outside
			.iter()
			.enumerate()
			.map(|(k, n)| (name_key(n), (outside_column(sheet, k), 1)))
			.collect();
		let columns = || sheet.columns.iter().enumerate();
		names.extend(page_names(sheet).map(|(r, n)| match r {
			Ref::Cell(c, row) => (name_key(n), (c, row as usize + LEAVES)),
			Ref::Column(c) | Ref::Range(c, ..) => (name_key(n), (c, 1)),
		}));
		// The statistics column that stores a variable, or a group of them (`stat1.`).
		let mut makers: HashMap<String, usize> = HashMap::new();
		for (c, col) in columns() {
			for to in col.formula.iter().flat_map(|f| f.split(':')).filter_map(copied_to) {
				makers.insert("stat.".into(), c);
				makers.insert(to, c);
			}
		}
		for (c, col) in sheet.columns.iter().enumerate() {
			let column = col.formula.as_deref().filter(|f| !is_capture(f)).map(|f| (0, f));
			// A formula column's cells hold its values, `=3.` with `3.`: there is nothing to compute.
			let value = |x: &Cell| column.is_some() && x.formula[1..] == x.data && is_number(&x.data);
			let cells = col.cells.iter().filter(|x| x.formula.starts_with('=') && !value(x));
			for (row, formula) in column.into_iter().chain(cells.map(|x| (x.row, x.formula.as_str()))) {
				let refs = substitute(formula, |_| String::new()).1;
				let mut nodes = Vec::new();
				let read = formula.split(':').filter(|s| copied_to(s).is_none());
				for w in read
					.flat_map(words)
					.filter(|w| !w.is_empty() && !(names.is_empty() && makers.is_empty()))
				{
					let w = name_key(w);
					// `=seq(n^2,n,1,5)` in a column named n reads no list.
					nodes.extend(names.get(&w).filter(|k| row > 0 || k.0 != c));
					let group = w.split_inclusive('.').next().unwrap_or_default();
					if let Some(&k) = makers.get(&w).or(makers.get(group)).filter(|&&k| row > 0 || k != c) {
						nodes.push((k, 1));
					}
				}
				// Past the cap the formula is an error whatever its cells hold: whole columns are near enough.
				let over = refs.iter().map(|&r| area(r)).sum::<usize>() > MAX_READ;
				for r in refs.into_iter().take(MAX_READ) {
					match r {
						Ref::Cell(c, r) => nodes.push((c, r as usize + LEAVES)),
						Ref::Range(c0, r0, c1, r1) => {
							for c in c0.min(c1)..=c0.max(c1) {
								match over {
									true => nodes.push((c, 1)),
									false => cover(c, r0.min(r1), r0.max(r1), &mut nodes),
								}
							}
						}
						Ref::Column(c) => nodes.push((c, 1)),
					}
				}
				nodes.sort_unstable();
				nodes.dedup();
				for &n in &nodes {
					f.readers.entry(n).or_default().push(f.cells.len());
				}
				f.cells.push((c, row, formula));
				f.reads.push(nodes);
			}
		}
		f
	}

	/// The nodes that hold row `r` of column `c`, the smallest first; row 0, the whole column, is in each node of it
	/// that a formula reads.
	fn nodes(&self, c: usize, r: u32) -> Vec<(usize, usize)> {
		if r == 0 {
			return self.readers.keys().copied().filter(|n| n.0 == c).collect();
		}
		let up = std::iter::successors(Some(r as usize + LEAVES), |n| Some(n / 2).filter(|&n| n >= 1));
		up.map(|n| (c, n)).collect()
	}

	/// The formulas in a `changed` place, those that read one, then the ones that read those.
	fn reach(&self, changed: &[(usize, u32)]) -> Vec<bool> {
		let stored: HashSet<(usize, u32)> = changed.iter().copied().collect();
		let mut dirty: Vec<bool> = self.cells.iter().map(|x| stored.contains(&(x.0, x.1))).collect();
		let mut seen = HashSet::new();
		let mut queue = changed.to_vec();
		while let Some((c, r)) = queue.pop() {
			for n in self.nodes(c, r) {
				if !seen.insert(n) {
					// A cell's node seen before has its readers marked, and so has every node above it.
					if r > 0 {
						break;
					}
					continue;
				}
				for &j in self.readers.get(&n).into_iter().flatten() {
					if !dirty[j] {
						dirty[j] = true;
						queue.push((self.cells[j].0, self.cells[j].1));
					}
				}
			}
		}
		dirty
	}

	/// The `todo` formulas as jobs, each after the `todo` formulas it reads (Kahn's algorithm). A node waits for the
	/// `todo` formulas below it. Last come those in a cycle, and those that wait for one.
	fn order(&self, todo: &[bool]) -> Vec<Job> {
		let mut pending: HashMap<(usize, usize), u32> = HashMap::new();
		for (i, &(c, r, _)) in self.cells.iter().enumerate() {
			if todo[i] {
				for n in self.nodes(c, r) {
					*pending.entry(n).or_default() += 1;
				}
			}
		}
		let mut waits: Vec<usize> = self
			.reads
			.iter()
			.map(|nodes| nodes.iter().filter(|n| pending.contains_key(n)).count())
			.collect();
		let mut ready: VecDeque<usize> = (0..self.cells.len()).filter(|&i| todo[i] && waits[i] == 0).collect();
		let mut jobs = Vec::new();
		while let Some(i) = ready.pop_front() {
			let (c, r, formula) = self.cells[i];
			jobs.push(match r {
				0 => Job::Follow(c, formula.to_owned()),
				_ => Job::Cell(c, r, formula.to_owned()),
			});
			for n in self.nodes(c, r) {
				let left = pending.get_mut(&n).map_or(0, |p| {
					*p -= 1;
					*p
				});
				if left > 0 {
					continue;
				}
				for &j in self.readers.get(&n).into_iter().flatten().filter(|&&j| todo[j]) {
					waits[j] -= 1;
					if waits[j] == 0 {
						ready.push_back(j);
					}
				}
			}
		}
		let stuck = (0..self.cells.len()).filter(|&i| todo[i] && waits[i] > 0);
		jobs.extend(stuck.map(|i| Job::Circular(self.cells[i].0, self.cells[i].1, self.cells[i].2.to_owned())));
		jobs
	}
}

/// A Data Capture column formula: it leaves its cells alone; its values come from [`Job::Capture`].
fn is_capture(formula: &str) -> bool {
	let f = formula.trim_start_matches('=').trim_start();
	f.to_lowercase().starts_with("capture(")
}

/// Every formula as a job, each after the ones it reads (Actions ▸ Recalculate).
pub fn all_formulas(sheet: &Spreadsheet) -> Vec<Job> {
	let f = Formulas::new(sheet, &[]);
	f.order(&vec![true; f.cells.len()])
}

/// What to compute after `changed` cells were stored (row 0: the column's formula, or its whole list), as jobs, each
/// after the ones it reads: the formulas stored there, those that read a changed cell, then the ones that read those.
pub fn dependents(sheet: &Spreadsheet, changed: &[(usize, u32)]) -> Vec<Job> {
	let f = Formulas::new(sheet, &[]);
	let mut jobs = f.order(&f.reach(changed));
	for j in &mut jobs {
		if let Job::Follow(c, formula) = j
			&& changed.contains(&(*c, 0))
		{
			*j = Job::Column(*c, std::mem::take(formula));
		}
	}
	// A column that a cell closed a circle through keeps its values; the cell has the error.
	jobs.retain(|j| !matches!(j, Job::Circular(c, 0, _) if !changed.contains(&(*c, 0))));
	jobs
}

/// Whether the formula `text`, typed in `row` of `column` (row 0: the column's formula), would read itself.
pub fn circular(sheet: &Spreadsheet, (column, row): (usize, u32), text: &str) -> bool {
	let mut sheet = sheet.clone();
	let Some(col) = sheet.columns.get_mut(column).filter(|_| text.starts_with('=')) else {
		return false;
	};
	if row == 0 {
		col.formula = Some(text.to_owned());
	} else {
		col.formula = None;
		col.cells.retain(|c| c.row != row);
		col.cells.push(Cell {
			row,
			formula: text.to_owned(),
			data: String::new(),
		});
	}
	let itself = |j: &Job| matches!(j, Job::Circular(c, r, _) if (*c, *r) == (column, row));
	dependents(&sheet, &[(column, row)]).iter().any(itself)
}

/// Most cells one formula may read, and most text its references may expand to: one full page. Past either the
/// formula gives TI's memory error **\[inferred\]**; so does a computation past [`MAX_RUN_TEXT`].
pub const MAX_READ: usize = COLUMNS * MAX_ROWS as usize;
/// See [`MAX_READ`]: a page of 14-digit numbers is about 1.5 MB.
pub const MAX_TEXT: usize = 8 << 20;
/// Most text all the formulas of one computation may expand to (see [`MAX_READ`]).
pub const MAX_RUN_TEXT: usize = 32 * MAX_TEXT;
/// TI's error code past [`MAX_READ`] **\[inferred\]**: 670 Low Memory.
const TOO_BIG: u16 = 670;
/// TI's error code of a formula that reads itself **\[inferred\]**: 190 Circular definition.
const CIRCULAR: u16 = 190;

/// The cells a reference reads, row by row; a column reads to its last stored row (`last`).
fn cells_of(r: Ref, last: &HashMap<usize, u32>) -> Vec<(usize, u32)> {
	let (c0, r0, c1, r1) = match r {
		Ref::Cell(c, row) => (c, row, c, row),
		Ref::Range(c0, r0, c1, r1) => (c0.min(c1), r0.min(r1), c0.max(c1), r0.max(r1)),
		Ref::Column(c) => (c, 1, c, last.get(&c).copied().unwrap_or(0)),
	};
	(r0..=r1).flat_map(|row| (c0..=c1).map(move |c| (c, row))).collect()
}

/// The text a reference stands for in an expression: a value in brackets, a list for a range or column, `_` for
/// an empty cell, `undef` for one with an error.
fn ref_value(r: Ref, values: &HashMap<(usize, u32), String>, last: &HashMap<usize, u32>) -> String {
	let items: Vec<String> = cells_of(r, last)
		.into_iter()
		.map(|k| match values.get(&k).filter(|v| !v.is_empty()) {
			Some(v) if v.starts_with(nspire_doc::apps::CELL_ERROR) => "undef".to_owned(),
			Some(v) => format!("({v})"),
			None => "_".to_owned(),
		})
		.collect();
	match r {
		Ref::Cell(..) => items.concat(),
		_ => format!("{{{}}}", items.join(",")),
	}
}

/// The variables that the page holds itself: its named columns and its linked cells.
fn page_names(sheet: &Spreadsheet) -> impl Iterator<Item = (Ref, &String)> {
	let columns = || sheet.columns.iter().enumerate();
	let lists = columns().filter_map(|(c, col)| Some((Ref::Column(c), col.name.as_ref()?)));
	lists.chain(columns().flat_map(|(c, col)| col.linked.iter().map(move |(&row, n)| (Ref::Cell(c, row), n))))
}

/// What one computation needs: the named columns and linked cells, the jobs in order, the cells' values so far, and
/// the edits that go into the document with its results.
#[derive(Debug)]
pub struct Run {
	/// Named columns and linked cells.
	pub names: Vec<(Ref, String)>,
	/// Jobs, in order.
	pub jobs: Vec<Job>,
	/// Each cell's value.
	pub values: HashMap<(usize, u32), String>,
	/// Edits stored with the results.
	pub edits: Vec<ListsEdit>,
	/// What a statistics dialog draws beside its result.
	pub test: Option<DrawnTest>,
	/// Records values of a variable that moves (a slider): one undo step for all that come in a row.
	pub live: bool,
	/// The undo step that changed what the jobs read: one Undo takes back both.
	pub follows: Option<u64>,
}

/// A statistics dialog's command with its Draw option checked.
#[derive(Debug, Clone)]
pub struct DrawnTest {
	/// The dialog.
	pub id: &'static str,
	/// The column of its formula.
	pub column: usize,
	/// The row of a distribution's cell; 0 for a test, whose link goes on the column's formula.
	pub row: u32,
	/// TI's name of the command.
	pub function: String,
	/// Its arguments.
	pub args: Vec<String>,
}

impl Run {
	/// The jobs on `sheet`.
	pub fn new(sheet: &Spreadsheet, jobs: Vec<Job>, edits: Vec<ListsEdit>) -> Run {
		let columns = sheet.columns.iter().enumerate();
		Run {
			names: page_names(sheet).map(|(r, n)| (r, n.clone())).collect(),
			jobs,
			values: columns
				.flat_map(|(c, col)| col.cells.iter().map(move |x| ((c, x.row), x.data.clone())))
				.collect(),
			edits,
			test: None,
			live: false,
			follows: None,
		}
	}
}

/// The formulas to compute after another application stored the variables `names` (empty: not known): cells that
/// read a column or a cell bound to one, or one by name (and the cells that read those), then formula columns that
/// read a bound column or a name.
pub fn followers(sheet: &Spreadsheet, names: &[String]) -> Vec<Job> {
	let stored = |n: &str| names.is_empty() || names.iter().any(|m| same_name(m, n));
	let bound: Vec<usize> = (0..sheet.columns.len())
		.filter(|&c| sheet.columns[c].name.as_deref().is_some_and(stored))
		.collect();
	let outside = (0..names.len()).map(|k| outside_column(sheet, k));
	let mut changed: Vec<(usize, u32)> = bound.iter().copied().chain(outside).map(|c| (c, 0)).collect();
	changed.extend(page_names(sheet).filter_map(|(r, n)| match r {
		Ref::Cell(c, row) if stored(n) => Some((c, row)),
		_ => None,
	}));
	let f = Formulas::new(sheet, names);
	let mut todo = f.reach(&changed);
	// The bound columns have their lists already.
	for (t, x) in todo.iter_mut().zip(&f.cells) {
		*t &= !(x.1 == 0 && bound.contains(&x.0));
	}
	let mut jobs = f.order(&todo);
	jobs.retain(|j| !matches!(j, Job::Circular(_, 0, _)));
	jobs
}

/// Something to compute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
	/// A cell and its formula.
	Cell(usize, u32, String),
	/// A column formula just typed: when it fails, nothing is stored.
	Column(usize, String),
	/// A column formula that reads what changed: when it fails, the column shows the error.
	Follow(usize, String),
	/// A formula whose value depends on itself: a cell, or a column formula (row 0).
	Circular(usize, u32, String),
	/// A statistics dialog's column formula: its values, and their labels into the column before it.
	Results(usize, String),
	/// Data Capture: the variable's value into the column's next row; unless `always`, only when it differs from the
	/// last one (Automatic, TI run 6).
	Capture(usize, String, bool),
}

/// Where a statistics dialog's output goes and TI's column formula for it: the labels in column `result` (`c[]`),
/// the values in the next. TI's rule [TI]: `=`, the command with `(` for its first space and `)` before its first
/// `:` (TI writes ` : CopyVar`, so `=QuadReg(xs,ys,1 ): CopyVar Stat.RegEqn,'f2`) or at its end, then
/// `: CopyVar Stat., StatN.` with the first N whose `statN.` group is not `defined` in the problem. Each of several
/// lists of OneVar has a column and a formula of its own (`=OneVar(b[],1): …`) [TI]. `None` when an output column is
/// past the page or not right of every column the command reads (TI's "Invalid output columns").
pub fn stat_output(
	sheet: &Spreadsheet,
	d: &Dialog,
	command: &str,
	result: &str,
	defined: &[String],
) -> Option<(usize, Vec<String>)> {
	let r = parse_ref(&format!("{}1", result.trim().trim_end_matches("[]").to_lowercase()))?.column()?;
	let group = |name: &str| {
		let g = name.to_lowercase();
		g.strip_prefix("stat")?.split('.').next()?.parse::<usize>().ok()
	};
	let named = sheet.columns.iter().filter_map(|c| {
		let f = c.formula.as_deref()?.to_lowercase();
		let at = f.find("copyvar stat., ")? + "copyvar stat., ".len();
		group(&f[at..])
	});
	let taken: HashSet<usize> = named.chain(defined.iter().filter_map(|n| group(n))).collect();
	let (head, rest) = (d.command.strip_suffix(' ')?, command.strip_prefix(d.command)?);
	let rest = rest.strip_suffix(": stat.results")?;
	// The function's name gets TI's quote mark (`'f2` [GS]), as `f2` alone is a cell.
	// shortcut: a list named like a cell (`l1`) is read as the cell; TI's form for one is not observed.
	let (args, store) = match rest.split_once(": CopyVar stat.RegEqn,") {
		Some((a, f)) => (
			format!("{a} "),
			format!(": CopyVar Stat.RegEqn,'{}", f.trim_start_matches('\'')),
		),
		None => (rest.to_owned(), String::new()),
	};
	// shortcut: TI also counts on within a session (a number is not used twice before it restarts).
	let free = (1..).filter(|n| !taken.contains(n));
	let runs = match arguments(&format!("{head}({args})")) {
		Some((_, a)) if d.id == "OneVar" && a.len() > 2 && a[0].parse() == Ok(a.len() - 1) => {
			a[1..].iter().map(|list| format!("{list},1")).collect()
		}
		_ => vec![args],
	};
	let formulas: Vec<String> = (runs.iter().zip(free))
		.map(|(args, n)| format!("={head}({args}){store}: CopyVar Stat., Stat{n}."))
		.collect();
	let left = |formula: &String| {
		let (_, refs) = substitute(formula, |_| String::new());
		let mut names = (sheet.columns.iter().skip(r)).filter_map(|c| c.name.as_deref());
		refs.iter().all(|x| (r..COLUMNS).all(|k| !x.reads_column(k))) && !names.any(|n| mentions(formula, n))
	};
	(r + formulas.len() < COLUMNS && formulas.iter().all(left)).then_some((r, formulas))
}

/// The engine's form of TI's statistics column formula: `OneVar(xs,1): CopyVar Stat., Stat1.` runs as
/// `OneVar xs,1: stat.results`, and `stat1` is the group its results are copied to.
fn stat_statement(text: &str) -> Option<(String, Option<String>)> {
	let t = text.trim_start();
	let open = t.find('(')?;
	let head = t[..open].trim_end();
	let statement = |d: &Dialog| {
		d.command
			.strip_suffix(' ')
			.is_some_and(|c| c.eq_ignore_ascii_case(head))
	};
	DIALOGS.iter().find(|d| statement(d))?;
	let (mut depth, mut quoted, mut close) = (0, false, None);
	for (i, ch) in t[open..].char_indices() {
		match ch {
			'"' => quoted = !quoted,
			'(' if !quoted => depth += 1,
			')' if !quoted => {
				depth -= 1;
				if depth == 0 {
					close = Some(open + i);
					break;
				}
			}
			_ => {}
		}
	}
	let close = close?;
	let (mut tail, mut group) = (String::new(), None);
	for part in t[close + 1..].split(':').map(str::trim).filter(|p| !p.is_empty()) {
		let squeezed: String = part
			.chars()
			.filter(|c| !c.is_whitespace())
			.collect::<String>()
			.to_lowercase();
		// The group is a name of letters and digits (`stat1`); anything else goes to the engine as written.
		let named = |g: &&str| !g.is_empty() && g.chars().all(|c| c.is_alphanumeric() || c == '_');
		match squeezed
			.strip_prefix("copyvarstat.,")
			.and_then(|g| g.strip_suffix('.'))
			.filter(named)
		{
			Some(g) => group = Some(g.to_owned()),
			None => {
				tail.push_str(": ");
				tail.push_str(part);
			}
		}
	}
	Some((format!("{head} {}{tail}: stat.results", &t[open + 1..close]), group))
}

/// Computes in order on `cas`: each formula with its references replaced by the values so far. A cell's value is
/// the engine's full-precision result or its error text; a column formula fills the column from row 1 and fails
/// as a whole. Before a column formula, and before a cell formula that names one, the `names` of columns are defined
/// as their lists so far. A formula that reads too much ([`MAX_READ`]) gives TI's memory error before anything is
/// expanded; one that reads itself gives TI's circular definition error [inferred].
pub fn compute(
	cas: &mut impl Cas,
	names: &[(Ref, String)],
	jobs: Vec<Job>,
	mut values: HashMap<(usize, u32), String>,
	settings: &DisplaySettings,
) -> Result<Vec<ListsEdit>, String> {
	let mut last: HashMap<usize, u32> = HashMap::new();
	for &(c, r) in values.keys() {
		let l = last.entry(c).or_default();
		*l = (*l).max(r);
	}
	let mut spent = 0;
	let mut out = Vec::new();
	// A list is defined again only after its column changed.
	let mut stale = vec![true; names.len()];
	let mut cells = ranges::Cells::default();
	for job in jobs {
		if let Job::Capture(column, name, always) = &job {
			// An undefined variable evaluates to its name: nothing is recorded [inferred].
			let value = nspire_math::parse(name)
				.ok()
				.and_then(|n| cas.evaluate(&n, settings).ok())
				.map(|o| nspire_math::to_linear(&o.full))
				.filter(|v| !v.eq_ignore_ascii_case(name));
			let row = last.get(column).copied().unwrap_or(0).saturating_add(1);
			if let Some(data) = value
				&& row <= MAX_ROWS
				&& (*always || values.get(&(*column, row - 1)) != Some(&data))
			{
				values.insert((*column, row), data.clone());
				last.insert(*column, row);
				let cell = Cell {
					row,
					formula: format!("={data}"),
					data,
				};
				out.push(ListsEdit::SetCell { column: *column, cell });
			}
			continue;
		}
		if let Job::Circular(column, row, formula) = job {
			let data = nspire_cas::CasError::ti(CIRCULAR).display();
			if row == 0 {
				return Err(data);
			}
			values.insert((column, row), data.clone());
			let cell = Cell { row, formula, data };
			out.push(ListsEdit::SetCell { column, cell });
			continue;
		}
		let (formula, every) = match &job {
			Job::Cell(_, _, f) => (f.clone(), false),
			Job::Column(_, f) | Job::Results(_, f) | Job::Follow(_, f) => (f.clone(), true),
			Job::Capture(..) | Job::Circular(..) => continue,
		};
		if every && is_capture(&formula) {
			continue;
		}
		let mut stat = false;
		for ((r, name), stale) in names.iter().zip(&mut stale) {
			if *stale && (every || mentions(&formula, name)) {
				// An empty cell or one with an error leaves its variable as it is.
				let text = Some(ref_value(*r, &values, &last)).filter(|t| t != "_" && t != "undef");
				if let Some(Ok(n)) = text.map(|t| nspire_math::parse(&t)) {
					let _ = cas.define(name, Definition::Value(n), settings);
				}
				*stale = false;
			}
		}
		let (_, refs) = substitute(&formula, |_| String::new());
		let size = |refs: &[Ref]| -> usize {
			let cells = refs.iter().flat_map(|&r| cells_of(r, &last));
			cells.map(|k| values.get(&k).map_or(2, |v| v.len() + 3)).sum()
		};
		let result = if refs.iter().map(|&r| area(r)).sum::<usize>() > MAX_READ || {
			let n = size(&refs);
			spent += n;
			n > MAX_TEXT || spent > MAX_RUN_TEXT
		} {
			Err(nspire_cas::CasError::ti(TOO_BIG).display())
		} else {
			let (node, group);
			(node, group, stat) = cells.read(&formula, &values, &last);
			let result = node
				.map_err(|e| format!("Error: {}", e.message))
				.and_then(|n| cas.evaluate(&n, settings).map_err(|e| e.display()))
				.map(|o| o.full);
			// TI's `CopyVar Stat., Stat1.`: every stat. variable copied to stat1.
			if let (Ok(_), Some(group)) = (&result, group) {
				for (name, d) in cas.definitions() {
					if let Some(rest) = name_key(&name).strip_prefix("stat.") {
						let _ = cas.define(&format!("{group}.{rest}"), d, settings);
					}
				}
			}
			result
		};
		let (results, follow) = (matches!(job, Job::Results(..)), matches!(job, Job::Follow(..)));
		match job {
			Job::Cell(column, row, formula) => {
				let data = result.map_or_else(|e| e, |n| nspire_math::to_linear(&n));
				values.insert((column, row), data.clone());
				let l = last.entry(column).or_default();
				*l = (*l).max(row);
				names
					.iter()
					.zip(&mut stale)
					.filter(|(n, _)| n.0 == Ref::Column(column) || n.0 == Ref::Cell(column, row))
					.for_each(|(_, s)| *s = true);
				out.push(ListsEdit::SetCell {
					column,
					cell: Cell { row, formula, data },
				});
			}
			Job::Capture(..) | Job::Circular(..) => {}
			Job::Column(column, _) | Job::Results(column, _) | Job::Follow(column, _) => {
				let mut labels = None;
				let items = match &result {
					Err(e) if follow => vec![e.clone()],
					Err(e) => return Err(e.clone()),
					// A statistics command's column: the labels of stat.results for the column before, its values
					// from stat.values, where a list is written out (TI's Resid), not `"{...}"` [TI].
					Ok(nspire_math::MathNode::Matrix(rows)) if stat => {
						let at = |r: &Vec<nspire_math::MathNode>, i: usize| {
							r.get(i).map(nspire_math::to_linear).unwrap_or_default()
						};
						labels = Some(rows.iter().map(|r| at(r, 0)).collect::<Vec<_>>());
						let full = nspire_math::parse("stat.values")
							.ok()
							.and_then(|n| cas.evaluate(&n, settings).ok());
						match full.map(|o| o.full) {
							Some(nspire_math::MathNode::Matrix(v)) if v.len() == rows.len() => {
								v.iter().map(|r| at(r, 0)).collect()
							}
							_ => rows.iter().map(|r| at(r, 1)).collect(),
						}
					}
					Ok(node) => {
						let value = nspire_math::to_linear(node);
						// Another command (`Define …`) leaves the column as it is.
						if value == "Done" {
							continue;
						}
						if value.starts_with('{') {
							nspire_doc::apps::list_items(&value).unwrap_or_default()
						} else {
							vec![value]
						}
					}
				};
				if let (true, Some(labels), Some(before)) = (results, labels, column.checked_sub(1)) {
					values.retain(|k, _| k.0 != before);
					values.extend((1..).zip(&labels).map(|(row, v)| ((before, row), v.clone())));
					last.insert(before, u32::try_from(labels.len()).unwrap_or(u32::MAX));
					out.push(ListsEdit::SetColumnValues {
						column: before,
						values: labels,
					});
				}
				values.retain(|k, _| k.0 != column);
				values.extend((1..).zip(&items).map(|(row, v)| ((column, row), v.trim().to_owned())));
				last.insert(column, u32::try_from(items.len()).unwrap_or(u32::MAX));
				names
					.iter()
					.zip(&mut stale)
					.filter(|(n, _)| n.0 == Ref::Column(column))
					.for_each(|(_, s)| *s = true);
				out.push(ListsEdit::SetColumnValues { column, values: items });
			}
		}
	}
	Ok(out)
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_doc::apps::{Column, ColumnKind};

	#[test]
	fn a_test_draws_from_its_dialogs_command() {
		let d = super::super::wizards::find("tTest").unwrap();
		let fields = ["1", "a[]", "1", "−1"].map(String::from);
		let (function, args) = test_arguments(&d.command(&[0], &fields).unwrap()).unwrap();
		assert_eq!((function.as_str(), args.join(";")), ("tTest", "1;a[];1;-1".into()));
		let values = ["1", "{1,2,3}", "1", "-1"].map(String::from);
		let drawn = drawn_test("tTest", &function, &args, &values, 3).unwrap();
		assert_eq!(drawn.link.symbols, ["zzz_p3", "zzz_p4", "zzz_p5", "zzz_p6"]);
		assert_eq!(drawn.link.values, args);
		let values = ["0.5", "6", "10", "0"].map(String::from);
		let counts = drawn_test("zTest_1Prop", "zTest_1Prop", &values, &values, 1).unwrap();
		assert!(counts.link.stats && !drawn.link.stats);
	}

	/// Data Capture's formula as typed and as TI stores it; anything else, hostile text included, is not one.
	#[test]
	fn reads_data_capture_formulas() {
		assert_eq!(capture_of("=capture(v,1)"), Some(("v", true)));
		assert_eq!(capture_of("=capture('v,0)"), Some(("v", false)));
		assert_eq!(capture_of(" = CAPTURE( 'speed , 1 ) "), Some(("speed", true)));
		for bad in [
			"",
			"=",
			"=capture(",
			"=capture(,1)",
			"=capture(v,2)",
			"=capture(1v,1)",
			"=capture(v,1",
			"=capturé(v,1)",
			"=capture(a+b,1)",
			"=capture(v)",
		] {
			assert_eq!(capture_of(bad), None, "{bad}");
		}
		assert_eq!(capture_formula("v", true), "=capture('v,1)");
		let col = |f: &str| Column {
			kind: ColumnKind::Formula,
			name: None,
			formula: Some(f.into()),
			cells: Vec::new(),
			linked: Default::default(),
			width: 68,
		};
		let sheet = Spreadsheet {
			columns: vec![
				col("=capture('v,1)"),
				col("=capture(v,0)"),
				col("=v*2"),
				col("=capture('w,1)"),
			],
			..Default::default()
		};
		assert_eq!(
			captures(&sheet, Some(&["V".into()])),
			[Job::Capture(0, "v".into(), false)]
		);
		assert_eq!(captures(&sheet, None), [Job::Capture(1, "v".into(), true)]);
	}

	/// Automatic records a value only when it differs from the column's last one; Manual records each time; an
	/// undefined variable and a full column record nothing (TI run 6).
	#[test]
	fn data_capture_records_values() {
		let mut cas = nspire_cas::GiacCas::with_program(None);
		let s = DisplaySettings::default();
		cas.define("v", Definition::Value(nspire_math::parse("5").unwrap()), &s)
			.unwrap();
		let run = |cas: &mut nspire_cas::GiacCas, job: Job, values: &[(u32, &str)]| {
			let values = values.iter().map(|&(r, v)| ((0, r), v.to_owned())).collect();
			compute(cas, &[], vec![job], values, &s).unwrap()
		};
		let auto = || Job::Capture(0, "v".into(), false);
		let cell = |row: u32| ListsEdit::SetCell {
			column: 0,
			cell: Cell {
				row,
				formula: "=5".into(),
				data: "5".into(),
			},
		};
		assert_eq!(run(&mut cas, auto(), &[]), [cell(1)]);
		assert_eq!(run(&mut cas, auto(), &[(1, "2")]), [cell(2)]);
		assert!(run(&mut cas, auto(), &[(1, "2"), (2, "5")]).is_empty());
		assert_eq!(run(&mut cas, Job::Capture(0, "v".into(), true), &[(1, "5")]), [cell(2)]);
		assert!(run(&mut cas, Job::Capture(0, "nothere".into(), true), &[]).is_empty());
		assert!(run(&mut cas, auto(), &[(MAX_ROWS, "1")]).is_empty());
	}

	/// Two captures under way at once each keep their row, and what reads the column computes after them.
	#[test]
	fn quick_captures_each_get_a_row() {
		let mut sheet = Spreadsheet {
			columns: vec![col(Vec::new()); 3],
			..Spreadsheet::default()
		};
		sheet.columns[0].formula = Some("=capture('v,1)".into());
		sheet.columns[1].formula = Some("=a[]*2".into());
		let v = ["v".to_owned()];
		assert_eq!(
			captures(&sheet, Some(&v)),
			[Job::Capture(0, "v".into(), false), Job::Follow(1, "=a[]*2".into())]
		);
		let cell = |row: u32, data: &str| Cell {
			row,
			formula: format!("={data}"),
			data: data.into(),
		};
		let mut came = |data: &str| {
			let mut edits = vec![ListsEdit::SetCell {
				column: 0,
				cell: cell(1, data),
			}];
			let moved = place_captured(&sheet, &mut edits);
			assert_eq!(moved.is_empty(), sheet.columns[0].cells.is_empty());
			if let Some(ListsEdit::SetCell { cell, .. }) = edits.pop() {
				sheet.columns[0].cells.push(cell);
			}
		};
		["2", "3", "3", "4"].into_iter().for_each(&mut came);
		assert_eq!(sheet.columns[0].cells, [cell(1, "2"), cell(2, "3"), cell(3, "4")]);
	}

	/// Resize Column Width: 8 pixels a press between 44 and 228 (TI run 6); a document's width never panics.
	#[test]
	fn resize_steps_by_one_character() {
		assert_eq!((0..3).fold(68, |w, _| resize_step(w, true)), 92);
		assert_eq!(resize_step(68, false), 60);
		assert_eq!(resize_step(224, true), 228);
		assert_eq!(resize_step(228, true), 228);
		assert_eq!(resize_step(48, false), 44);
		assert_eq!(resize_step(44, false), 44);
		// Outside TI's range: no jump, and nothing past what the document takes.
		assert_eq!(resize_step(300, true), 300);
		assert_eq!(resize_step(300, false), 292);
		assert_eq!(resize_step(20, false), 20);
		assert_eq!(resize_step(0, true), 9);
		assert_eq!(resize_step(u32::MAX, true), MAX_WIDTH);
		assert_eq!(resize_step(u32::MAX, false), MAX_WIDTH - 8);
		// One column: a cell, a column, a range in it; not rows or two columns.
		let range = |a: Pos, b: Pos| Selection { cursor: b, anchor: a };
		assert!(one_column(&Selection::at(Pos::new(1, 4))));
		assert!(one_column(&Selection::at(Pos::new(1, COLUMN_ROW))));
		assert!(one_column(&range(Pos::new(2, 1), Pos::new(2, 5))));
		assert!(!one_column(&range(Pos::new(1, 1), Pos::new(2, 1))));
		assert!(!one_column(&Selection::at(Pos::new(ROW_COL, 3))));
	}

	/// The enable rules against TI's switch (facts "Enable rules", `FUN_180a4d520`): one row per action, one column per
	/// selection kind: cell, cell range, one column, two columns, row, two rows, name cell, formula cell, a cell edited.
	#[test]
	fn menu_items_grey_as_tis() {
		let table = [
			("lists-any", "111111110"),
			("lists-recalculate", "111111111"),
			("lists-single", "101000110"),
			("lists-max-width", "101000110"),
			("lists-min-width", "101000110"),
			("lists-row-height", "000010000"),
			("lists-select-row", "100000000"),
			("lists-select-column", "100000110"),
			("lists-select-range", "000000001"),
			("lists-sort", "011101110"),
			("lists-insert-cell", "100000000"),
			("lists-insert-row", "100010000"),
			("lists-fill", "110000001"),
			("lists-typed", "101000111"),
			("lists-list-ops", "101000110"),
			("lists-clear", "001100010"),
			("lists-never", "000000000"),
			// The left column of A:B is not named.
			("lists-quick-graph", "101000110"),
			("lists-stat", "101100110"),
			("lists-dist", "100000011"),
			("lists-table", "111111110"),
			("lists-in-table", "000000000"),
			("lists-table-width", "000000000"),
			("lists-table-max", "000000000"),
			("lists-table-min", "000000000"),
		];
		assert_eq!(table.map(|(a, _)| a), ACTIONS, "one row per action, in order");
		let range = |a: Pos, b: Pos| Selection { cursor: b, anchor: a };
		let kinds = [
			(Selection::at(Pos::new(1, 4)), false),
			(range(Pos::new(1, 2), Pos::new(2, 4)), false),
			(Selection::at(Pos::new(1, COLUMN_ROW)), false),
			(range(Pos::new(0, COLUMN_ROW), Pos::new(1, COLUMN_ROW)), false),
			(Selection::at(Pos::new(ROW_COL, 3)), false),
			(range(Pos::new(ROW_COL, 3), Pos::new(ROW_COL, 4)), false),
			(Selection::at(Pos::new(1, NAME_ROW)), false),
			(Selection::at(Pos::new(1, FORMULA_ROW)), false),
			(Selection::at(Pos::new(1, 4)), true),
		];
		// Column B is named and at the default width.
		let mut sheet = Spreadsheet {
			columns: vec![col(Vec::new()), col(Vec::new())],
			..Default::default()
		};
		sheet.columns[1].name = Some("ys".into());
		for (action, row) in table {
			let got: String = kinds
				.iter()
				.map(|(s, editing)| if enabled(action, s, *editing, &sheet) { '1' } else { '0' })
				.collect();
			assert_eq!(got, row, "{action}");
		}
		// Each menu item has one of the actions; Convert Matrix to List is grey, a distribution follows its own rule.
		assert_eq!(action("mat▶list(▮)"), "lists-never");
		assert_eq!(action("stat:normCdf"), "lists-dist");
		assert_eq!(action("stat:zTest"), "lists-stat");
		assert_eq!(action("capture:1"), "lists-single");
		assert_eq!(action("sum(▮)"), "lists-typed");
		assert_eq!(action("goto"), "lists-any");
		assert_eq!(action("move-column"), "lists-stat");
		assert_eq!(action("clear"), "lists-clear");
		assert_eq!(action("cumulativeSum(▮)"), "lists-list-ops");
		// ui-reference 12.16, TI's walk: on A2 Fill is active and Clear Data grey; on B's formula cell Insert Cell,
		// Insert Row, Fill and Quick Graph (B unnamed) are grey, Clear Data and Convert Matrix to List as shown.
		let plain = Spreadsheet {
			columns: vec![col(Vec::new()), col(Vec::new())],
			..Default::default()
		};
		let a2 = Selection::at(Pos::new(0, 2));
		let b_formula = Selection::at(Pos::new(1, FORMULA_ROW));
		let on = |a: &str, s: &Selection| enabled(action(a), s, false, &plain);
		assert!(on("fill", &a2) && !on("clear", &a2));
		assert!(!on("insert-cell", &b_formula) && !on("insert-row", &b_formula) && !on("fill", &b_formula));
		assert!(!on("quick-graph", &b_formula) && !on("mat▶list(▮)", &b_formula) && on("clear", &b_formula));
		// Insert Cell greys in a column with a column formula.
		let mut formula = plain.clone();
		formula.columns[0].formula = Some("=b[]".into());
		assert!(!enabled("lists-insert-cell", &a2, false, &formula));
		// Maximize and Minimize grey at their own width (TI's state query); Quick Graph on an unnamed column.
		let b = Selection::at(Pos::new(1, COLUMN_ROW));
		sheet.columns[1].width = MAX_RESIZE;
		assert!(!enabled("lists-max-width", &b, false, &sheet));
		assert!(enabled("lists-min-width", &b, false, &sheet));
		sheet.columns[1].width = MIN_RESIZE;
		assert!(enabled("lists-max-width", &b, false, &sheet));
		assert!(!enabled("lists-min-width", &b, false, &sheet));
		assert!(!enabled(
			"lists-quick-graph",
			&Selection::at(Pos::new(0, 3)),
			false,
			&sheet
		));
		// Columns past the page and hostile corners do not panic.
		let far = range(Pos::new(LAST_COL, LAST_ROW), Pos::new(LAST_COL, COLUMN_ROW));
		for a in ACTIONS {
			enabled(a, &far, false, &sheet);
			enabled(a, &Selection::at(Pos::new(i32::MAX, i32::MIN)), true, &sheet);
		}
	}

	/// Draw as TI runs 7 and 8 stored it: the link holds every value, a Pdf's x value gets no variable, the numbers go
	/// on from the problem's last, and a Cdf's curve is the Pdf with the bounds shaded.
	#[test]
	fn draw_is_stored_as_ti_stores_it() {
		let drawn = |id, command: &str, first| {
			let t = drawn_cell(id, command, 0, 1)?;
			draw(&t, &t.args, first)
		};
		let words = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
		let d = drawn("normCdf", "normCdf(0,1,0,1)", 1).expect("drawn");
		let link = StatLink {
			function: "normCdf".into(),
			symbols: words("zzz_p1 zzz_p2 zzz_p3 zzz_p4"),
			values: words("0 1 0 1"),
			stat_index: 37,
			stats: false,
		};
		assert_eq!(d.link, link);
		let held: Vec<(&str, &str)> = d
			.variables
			.iter()
			.map(|v| (v.name.as_str(), v.value.as_str()))
			.collect();
		assert_eq!(
			held,
			[("zzz_p1", "0"), ("zzz_p2", "1"), ("zzz_p3", "0"), ("zzz_p4", "1")]
		);
		assert!(d.variables.iter().all(|v| v.kind == VarKind::Function));
		let curve = StatCurve {
			subtype: 14,
			params: words("zzz_p3 zzz_p4"),
			label: "normPdf(x,\u{2009}0,\u{2009}1)".into(),
			shade: Some((["zzz_p1".into(), "zzz_p2".into()], [0.0, 1.0])),
		};
		assert_eq!(d.curve, curve);
		assert_eq!(d.window[..2], [-3.5, 3.5]);
		let t = drawn("tPdf", "tPdf(0.5,3)", 9).expect("drawn");
		assert_eq!(
			(t.link.symbols, t.link.values, t.link.stat_index),
			(words("zzz_p9"), words("0.5 3"), 39)
		);
		assert_eq!(
			(t.curve.subtype, t.curve.params, t.curve.shade),
			(15, words("zzz_p9"), None)
		);
		assert_eq!(t.curve.label, "tPdf(x,\u{2009}3)");
		let c = drawn("chi2Cdf", "χ²Cdf(1,4,3)", 10).expect("drawn");
		assert_eq!((c.link.function.as_str(), c.link.stat_index), ("χ²Cdf", 43));
		assert_eq!(
			(c.curve.label.as_str(), c.curve.params[0].as_str()),
			("χ²Pdf(x,\u{2009}3)", "zzz_p12")
		);
		// −∞ goes into the link with ASCII minus; its stored edge is the window's end.
		let n = drawn("normCdf", "normCdf(−∞, 1,2,0.5)", 5).expect("drawn");
		assert_eq!(n.link.values, words("-∞ 1 2 0.5"));
		assert_eq!(n.curve.shade.map(|s| s.1), Some([0.25, 1.0]));
		let f = drawn("FPdf", "\u{F021}Pdf(1,5,7)", 1).expect("drawn");
		assert_eq!((f.curve.subtype, f.link.stat_index), (17, 44));
		let f = drawn("FCdf", "\u{F021}Cdf(0,2,5,7)", 1).expect("drawn");
		assert_eq!((f.curve.subtype, f.link.stat_index), (17, 45));
		assert!(drawn("normCdf", "normCdf(0,1,a,1)", 1).is_none());
		// Names and cells give their values; the link keeps what was typed.
		let named = drawn_cell("normCdf", "normCdf(a1,b1,m,15)", 0, 1).expect("a command");
		let named = draw(&named, &["−1", "120", "100", "15"].map(String::from), 1).expect("drawn");
		assert_eq!(named.link.values, words("a1 b1 m 15"));
		assert_eq!(named.curve.label, "normPdf(x,\u{2009}100,\u{2009}15)");
		assert_eq!((named.variables[0].value.as_str(), named.window[1]), ("-1", 152.5));
		assert!(drawn("normCdf", "normCdf(0,1,0)", 1).is_none());
		assert!(drawn("invNorm", "invNorm(0.5,0,1)", 1).is_none());
		let vars = [
			Variable::new("zzz_p8", VarKind::Function, "1"),
			Variable::new("zzz_px", VarKind::Function, "1"),
		];
		assert_eq!((first_free(&vars), first_free(&[])), (9, 1));
		let args = arguments("f(1,g(2,3),{4,5},\"a,b\")").map(|a| a.1);
		assert_eq!(args, Some(words("1 g(2,3) {4,5} \"a,b\"")));
		assert_eq!(
			(draw_label("normPdf"), draw_label("FCdf"), draw_label("invNorm")),
			(Some("Plot pdf"), Some("Shade area"), None)
		);
	}

	/// A distribution's cell as TI run 7 stored it: lower case, ASCII minus; the eight Pdf/Cdf store at once.
	#[test]
	fn distributions_store_as_ti() {
		assert_eq!(distribution_formula("normCdf(−∞,1,0,1)"), "=normcdf(-∞,1,0,1)");
		assert_eq!(distribution_formula("normPdf(0.5,0,1)"), "=normpdf(0.5,0,1)");
		assert_eq!(distribution_formula("invNorm(0.975,0,1)"), "=invnorm(0.975,0,1)");
		assert_eq!(distribution_formula("binomPdf(10,0.5,3)"), "=binompdf(10,0.5,3)");
		// Arguments keep their case; odd input stays text.
		assert_eq!(distribution_formula("binomCdf(N,p)"), "=binomcdf(N,p)");
		assert_eq!(distribution_formula("x"), "=x");
		assert_eq!(distribution_formula(""), "=");
		assert_eq!(distribution_formula("((("), "=(((");
		let ids: Vec<&str> = DISTRIBUTIONS.into_iter().filter(|d| lists_form(d)).collect();
		assert_eq!(
			ids,
			[
				"normPdf", "normCdf", "tPdf", "tCdf", "chi2Pdf", "chi2Cdf", "FPdf", "FCdf"
			]
		);
		assert!(!lists_form("invNorm") && !lists_form("binomPdf") && !lists_form("zTest"));
	}

	/// Lists' Statistics menu is the Calculator's (ui-reference 12.16), Stat Calculations without Correlation Matrix.
	#[test]
	fn statistics_menu_is_the_calculators() {
		fn dialogs(items: &[Item], prefix: &str, out: &mut Vec<(String, String)>) {
			for i in items {
				match i {
					Sub(_, sub) => dialogs(sub, prefix, out),
					Item::Action(l, a) | Insert(l, a) if a.starts_with(prefix) => {
						out.push(((*l).to_owned(), a[prefix.len()..].to_owned()));
					}
					_ => {}
				}
			}
		}
		let sub = |menu: &'static [Item], name: &str| match menu.iter().find(|i| i.label() == name) {
			Some(Sub(_, s)) => *s,
			_ => panic!("no {name}"),
		};
		let (calc, lists) = (sub(super::super::calcmenu::MENU, "Statistics"), sub(MENU, "Statistics"));
		for name in [
			"Stat Calculations",
			"Distributions",
			"Confidence Intervals",
			"Stat Tests",
		] {
			let (mut want, mut got) = (Vec::new(), Vec::new());
			dialogs(sub(calc, name), "calc-dialog::", &mut want);
			dialogs(sub(lists, name), "stat:", &mut got);
			assert!(!want.is_empty() && got == want, "{name}: {got:?}");
		}
	}

	/// Statistics from the Lists menu: TI's column formula, its output columns, its labels and values [TI].
	#[test]
	fn statistics_write_two_columns() {
		let one = DIALOGS.iter().find(|d| d.id == "OneVar").expect("OneVar");
		let quad = DIALOGS.iter().find(|d| d.id == "QuadReg").expect("QuadReg");
		let xs = Column {
			name: Some("xs".into()),
			..col(Vec::new())
		};
		let mut sheet = Spreadsheet {
			columns: vec![xs, col(Vec::new())],
			..Default::default()
		};
		let first = stat_output(&sheet, one, "OneVar xs,1: stat.results", "c[]", &[]);
		let formula = "=OneVar(xs,1): CopyVar Stat., Stat1.";
		assert_eq!(first, Some((2, vec![formula.into()])));
		sheet.columns[1].formula = Some(formula.into());
		let quad_cmd = "QuadReg a[],b[],1: CopyVar stat.RegEqn,f2: stat.results";
		// Getting Started's form, `1 )` included; Stat2 is in use on another page of the problem.
		let defined = ["stat2.n".to_owned(), "status.x".into()];
		assert_eq!(
			stat_output(&sheet, quad, quad_cmd, "C", &defined),
			Some((
				2,
				vec!["=QuadReg(a[],b[],1 ): CopyVar Stat.RegEqn,'f2: CopyVar Stat., Stat3.".into()]
			))
		);
		// Two lists as TI saves them: a formula for each, with the next free number.
		let several = |n: &str, at| stat_output(&sheet, one, &format!("OneVar {n}: stat.results"), at, &defined);
		let formulas = [
			"=OneVar(a[],1): CopyVar Stat., Stat3.".to_owned(),
			"=OneVar({1,2,3},1): CopyVar Stat., Stat4.".into(),
		];
		assert_eq!(several("2,a[],{1,2,3}", "c[]"), Some((2, formulas.to_vec())));
		assert!(several("2,a[],b[]", "x[]").is_some() && several("3,a[],b[],a[]", "w[]").is_some());
		assert_eq!(several("2,a[],b[]", "y[]"), None);
		assert_eq!(several("2,a[],c[]", "c[]"), None);
		// Output left of an input column, or past the page.
		assert_eq!(stat_output(&sheet, quad, quad_cmd, "b[]", &[]), None);
		assert_eq!(stat_output(&sheet, one, "OneVar xs,1: stat.results", "a[]", &[]), None);
		assert_eq!(stat_output(&sheet, one, "OneVar xs,1: stat.results", "z[]", &[]), None);

		let mut cas = nspire_cas::GiacCas::with_program(None);
		let s = DisplaySettings::default();
		let values: HashMap<(usize, u32), String> = (1..=5).map(|r| ((0, r), r.to_string())).collect();
		let names = [(Ref::Column(0), "xs".to_owned())];
		let out = compute(
			&mut cas,
			&names,
			vec![Job::Results(2, formula.into())],
			values.clone(),
			&s,
		);
		let Ok(
			[
				ListsEdit::SetColumnValues { column: 1, values: l },
				ListsEdit::SetColumnValues { column: 2, values: v },
			],
		) = out.as_deref()
		else {
			panic!("{out:?}");
		};
		// TI's saved run 4, the same five values.
		let ti_values = [
			"\"One-Variable Statistics\"",
			"3.",
			"15.",
			"55.",
			"1.5811388300842",
			"1.4142135623731",
		];
		let ti_values = [&ti_values[..], &["5.", "1.", "1.5", "3.", "4.5", "5.", "10."]].concat();
		assert_eq!(v, &ti_values);
		let ti_labels = [
			"\"Title\"",
			"\"\u{f003}\"",
			"\"Σx\"",
			"\"Σx²\"",
			"\"sx\u{a0}:= s\u{f043}₋₁x\"",
			"\"σx\u{a0}:= σ\u{f043}x\"",
			"\"n\"",
			"\"MinX\"",
			"\"Q₁X\"",
			"\"MedianX\"",
			"\"Q₃X\"",
			"\"MaxX\"",
			"\"SSX\u{a0}:= Σ(x-\u{f003})²\"",
		];
		assert_eq!(l, &ti_labels);
		assert!(cas.definition("stat1.n").is_some());
		let sums = ["stat1.Σx", "stat1.σx"].map(|n| match cas.definition(n) {
			Some(Definition::Value(v)) => nspire_math::to_linear(v),
			other => panic!("{n}: {other:?}"),
		});
		assert_eq!(sums, ["15.", "1.4142135623731"]);
		// A copy group that is not a name goes to the engine as written, and fails there.
		let odd = "=OneVar(xs,1): CopyVar Stat., Stat(1).";
		let bad = compute(&mut cas, &names, vec![Job::Results(2, odd.into())], values.clone(), &s);
		assert!(
			bad.is_err() || !cas.definitions().iter().any(|(n, _)| n.contains('(')),
			"{bad:?}"
		);
		// Computing the column again leaves the labels alone.
		let again = compute(&mut cas, &names, vec![Job::Column(2, formula.into())], values, &s);
		assert!(matches!(
			again.as_deref(),
			Ok([ListsEdit::SetColumnValues { column: 2, .. }])
		));
	}

	/// Every Statistics item of the menu, run once as the page runs it: a command writes TI's labels and values
	/// through [`stat_output`] and [`Job::Results`] (each Data and Stats form), a distribution computes in a cell.
	/// Needs giac.
	#[test]
	fn every_statistics_item_runs_on_the_page() {
		use super::super::wizards::Role;
		use super::super::wizards::tests::sample;
		if nspire_cas::locate_giac().is_none() {
			return;
		}
		fn ids(items: &[Item], out: &mut Vec<&'static str>) {
			for i in items {
				match i {
					Sub(_, sub) => ids(sub, out),
					Insert(_, a) => out.extend(a.strip_prefix("stat:")),
					_ => {}
				}
			}
		}
		let mut all = Vec::new();
		ids(MENU, &mut all);
		assert_eq!(all.len(), 56);
		let data = [
			("a", [1, 2, 3, 4, 5, 6]),
			("b", [2, 4, 5, 4, 6, 7]),
			("c", [1, 3, 2, 5, 4, 6]),
			("d", [3, 5, 4, 6, 8, 9]),
		];
		let mut sheet = Spreadsheet {
			columns: Vec::new(),
			..Default::default()
		};
		let mut values = HashMap::new();
		for (c, (name, items)) in data.iter().enumerate() {
			let cells = (1..).zip(items).map(|(row, v)| Cell {
				row,
				formula: v.to_string(),
				data: v.to_string(),
			});
			sheet.columns.push(Column {
				name: Some((*name).into()),
				..col(cells.collect())
			});
			values.extend((1..).zip(items).map(|(row, v)| ((c, row), v.to_string())));
		}
		let names: Vec<_> = (data.iter().enumerate())
			.map(|(c, d)| (Ref::Column(c), d.0.to_owned()))
			.collect();
		let mut cas = nspire_cas::GiacCas::new();
		let s = DisplaySettings::default();
		let m = nspire_math::parse("[[10,20][30,40]]").unwrap();
		cas.define("m", Definition::Value(m), &s).unwrap();
		let (mut failed, mut runs) = (Vec::new(), 0);
		// The last dialog's title in stat.results: a command that leaves it stale must not pass.
		let (mut before, mut title) = (String::new(), String::new());
		for id in all {
			let d = DIALOGS.iter().find(|d| d.id == id).expect(id);
			let methods = match d.stages.first().map(|s| s.role) {
				Some(Role::Method(m)) => m.iter().map(|c| c.1).collect(),
				_ => vec![0],
			};
			for method in methods {
				let mut stages: Vec<i32> = d.stages.iter().map(|s| s.role.choices()[0].1).collect();
				if let (Some(s), Some(Role::Method(_))) = (stages.first_mut(), d.stages.first().map(|s| s.role)) {
					*s = method;
				}
				let v: Vec<String> = d
					.shown(&stages)
					.iter()
					.enumerate()
					.map(|(k, f)| sample(&f.label, f.kind, f.default, k))
					.collect();
				if !d.command.ends_with(' ') {
					let command = d.command(&stages, &v).unwrap();
					runs += 1;
					// A distribution goes into the cell in TI's form, `=normpdf(…)`.
					let job = Job::Cell(5, 1, distribution_formula(&command));
					let numbers = |d: &str| {
						is_number(d)
							|| nspire_doc::apps::list_items(d)
								.is_some_and(|l| !l.is_empty() && l.iter().all(|x| is_number(x)))
					};
					match compute(&mut cas, &names, vec![job], values.clone(), &s).as_deref() {
						Ok([ListsEdit::SetCell { cell, .. }]) if numbers(&cell.data) => {}
						other => failed.push(format!("{command} -> {other:?}")),
					}
					continue;
				}
				// The dialog fills the list fields with column letters (`a[]`, TI run 5); typed names work too.
				let letters: Vec<String> = v
					.iter()
					.map(|x| {
						if ["a", "b", "c", "d"].contains(&x.as_str()) {
							format!("{x}[]")
						} else {
							x.clone()
						}
					})
					.collect();
				for v in [&v, &letters] {
					let command = d.command(&stages, v).unwrap();
					runs += 1;
					let output = stat_output(&sheet, d, &command, "f[]", &[]);
					let Some((r, formula)) = output.and_then(|(r, f)| Some((r, f.into_iter().next()?))) else {
						failed.push(format!("{command}: no output columns"));
						continue;
					};
					let out = compute(
						&mut cas,
						&names,
						vec![Job::Results(r + 1, formula.clone())],
						values.clone(),
						&s,
					);
					let ok = match out.as_deref() {
						Ok(
							[
								ListsEdit::SetColumnValues {
									column: l,
									values: labels,
								},
								ListsEdit::SetColumnValues {
									column: v,
									values: items,
								},
							],
						) => {
							*l == r
								&& *v == r + 1
								&& labels.len() == items.len()
								&& labels.len() > 2
								&& labels[0] == "\"Title\""
								&& items
									.iter()
									.all(|x| !x.is_empty() && !x.starts_with("Error") && x != "\"{...}\"")
								&& (before == id || items[0] != title)
						}
						_ => false,
					};
					if let (true, Ok([_, ListsEdit::SetColumnValues { values, .. }])) = (ok, out.as_deref()) {
						(before, title) = (id.to_owned(), values[0].clone());
					}
					if !ok {
						failed.push(format!("{formula} -> {out:?}"));
					}
				}
			}
		}
		assert!(runs > 100 && failed.is_empty(), "{runs} runs\n{}", failed.join("\n"));
	}

	#[test]
	fn a_number_multiplies_the_cell_after_it() {
		let mut cas = nspire_cas::GiacCas::with_program(None);
		let s = DisplaySettings::default();
		let values: HashMap<(usize, u32), String> = [((0, 1), "3".into()), ((0, 2), "-1/4".into())].into();
		let formulas = [
			("=2a1", "6"),
			("=2a1^2", "18"),
			("=1/2a2", "−1/8"),
			("=2a9", "_"),
			("=2a[]", "{6,−1/2}"),
			("=sum(2a1:a2)", "11/2"),
		];
		let jobs = (1..).zip(&formulas).map(|(r, (f, _))| Job::Cell(1, r, (*f).into()));
		let out = compute(&mut cas, &[], jobs.collect(), values, &s).unwrap();
		for (edit, (formula, right)) in out.iter().zip(formulas) {
			let ListsEdit::SetCell { cell, .. } = edit else {
				panic!("{edit:?}")
			};
			assert_eq!(cell.data, right, "{formula}");
		}
		assert_eq!(out.len(), formulas.len());
	}

	#[test]
	fn computes_cells_and_columns() {
		let mut cas = nspire_cas::GiacCas::with_program(None);
		let s = DisplaySettings::default();
		let values: HashMap<(usize, u32), String> = [((0, 1), "3".into()), ((0, 2), "4".into())].into();
		let names = [(Ref::Column(0), "xs".to_owned())];
		let jobs = vec![
			Job::Cell(1, 1, "=$a$1*2+a2".into()),
			Job::Cell(1, 2, "=b1+1".into()),
			Job::Column(2, "=xs*2".into()),
			Job::Column(3, "=b[]+c1".into()),
			// Data ▸ Data Capture's formula leaves its column alone.
			Job::Column(4, "=capture(xs,1)".into()),
		];
		let out = compute(&mut cas, &names, jobs, values, &s).unwrap();
		let cell = |row: u32, f: &str, d: &str| Cell {
			row,
			formula: f.into(),
			data: d.into(),
		};
		assert_eq!(
			out,
			[
				ListsEdit::SetCell {
					column: 1,
					cell: cell(1, "=$a$1*2+a2", "10")
				},
				ListsEdit::SetCell {
					column: 1,
					cell: cell(2, "=b1+1", "11")
				},
				ListsEdit::SetColumnValues {
					column: 2,
					values: vec!["6".into(), "8".into()]
				},
				ListsEdit::SetColumnValues {
					column: 3,
					values: vec!["16".into(), "17".into()]
				},
			]
		);
		// Data ▸ Generate Sequence: TI's formula for u(n)=n^2, n0 1, nMax 5.
		let seq = compute(
			&mut cas,
			&[],
			vec![Job::Column(4, "=seqgen(n^2,n,u,{1,5},{},1)".into())],
			HashMap::new(),
			&s,
		);
		assert_eq!(
			seq.unwrap(),
			[ListsEdit::SetColumnValues {
				column: 4,
				values: ["1", "4", "9", "16", "25"].map(String::from).to_vec()
			}]
		);
		// A failing column formula fails as a whole.
		assert!(compute(&mut cas, &names, vec![Job::Column(2, "=1+".into())], HashMap::new(), &s).is_err());
		// A command (Done) leaves the column as it is.
		let done = compute(
			&mut cas,
			&names,
			vec![Job::Column(2, "=Define zz=5".into())],
			HashMap::new(),
			&s,
		);
		assert_eq!(done, Ok(Vec::new()));
	}

	fn at(jobs: Vec<Job>) -> Vec<(usize, u32)> {
		jobs.into_iter()
			.map(|j| match j {
				Job::Cell(c, r, _) => (c, r),
				Job::Column(c, _) | Job::Follow(c, _) => (c, 0),
				j => unreachable!("{j:?}"),
			})
			.collect()
	}

	fn col(cells: Vec<Cell>) -> Column {
		Column {
			kind: ColumnKind::Cell,
			name: None,
			formula: None,
			cells,
			linked: Default::default(),
			width: 72,
		}
	}

	#[test]
	fn an_edited_cell_keeps_ti_s_letters() {
		use nspire_math::chars::to_unicode;
		let stored = "=\u{F021}Pdf(2.8\u{F000}−3,5,7)+\u{F003}+a";
		let shown = to_unicode(stored);
		assert_eq!(shown, "=FPdf(2.8ᴇ−3,5,7)+x\u{304}+a");
		assert_eq!(retyped(stored, &shown), stored);
		let changed = shown.replace("+a", "+F*Fa").replace("2.8", "1.5");
		assert_eq!(
			retyped(stored, &changed),
			"=\u{F021}Pdf(1.5\u{F000}−3,5,7)+\u{F003}+F*Fa"
		);
		assert_eq!(retyped("", "=2ᴇ5*π+x₁₀"), "=2\u{F000}5*π+x₁₀");
		assert_eq!(retyped("=1", "=F+1"), "=F+1");
		assert_eq!(retyped("=1", "=mean(a)+e^(i*x)"), "=mean(a)+e^(i*x)");
	}

	/// Finding and ordering dependents costs the size of the formulas, never their count squared (2026-12-05, in a
	/// release build: 11.2 s for the first page, 9.6 s for the chain; a debug build is about ten times slower).
	#[test]
	fn dependents_scale() {
		let cell = |row: u32, f: String| Cell {
			row,
			formula: f,
			data: String::new(),
		};
		let rows = || 1..=MAX_ROWS;
		let t = nspire_test::CpuInstant::now();
		// 25 columns × 2500 rows of `=a1`.
		let wide = Spreadsheet {
			columns: (0..COLUMNS)
				.map(|c| {
					col(if c == 0 {
						Vec::new()
					} else {
						rows().map(|r| cell(r, "=a1".into())).collect()
					})
				})
				.collect(),
			..Default::default()
		};
		assert_eq!(dependents(&wide, &[(0, 1)]).len(), 25 * 2500);
		assert_eq!(all_formulas(&wide).len(), 25 * 2500);
		// Column b reads down (b_r = a1 + b_(r+1)), stored in reverse.
		let chain = Spreadsheet {
			columns: vec![
				col(Vec::new()),
				col(rows().rev().map(|r| cell(r, format!("=a1+b{}", r + 1))).collect()),
			],
			..Default::default()
		};
		let order = at(dependents(&chain, &[(0, 1)]));
		assert_eq!((order.len(), order[0], order[2499]), (2500, (1, 2500), (1, 1)));
		// Column a reads up (a_r = a_(r-1)); every cell of b sums all of a, so b waits for a.
		let ranges = Spreadsheet {
			columns: vec![
				col((2..=MAX_ROWS).map(|r| cell(r, format!("=a{}", r - 1))).collect()),
				col(rows().map(|r| cell(r, "=sum(a1:a2500)".into())).collect()),
			],
			..Default::default()
		};
		let order = at(dependents(&ranges, &[(0, 1)]));
		assert_eq!(order.len(), 2499 + 2500);
		assert!(order[..2499].iter().zip(2..).all(|(&p, r)| p == (0, r)));
		assert!(order[2499..].iter().all(|p| p.0 == 1));
		// The view drops the results that change nothing in one pass too.
		let mut edits: Vec<ListsEdit> = rows()
			.map(|row| ListsEdit::SetCell {
				column: 1,
				cell: cell(row, "=a1".into()),
			})
			.collect();
		drop_unchanged(&wide, &mut edits);
		assert!(edits.is_empty());
		assert!(t.elapsed() < std::time::Duration::from_secs(10), "{:?}", t.elapsed());
	}

	/// A formula that reads more than a page, or whose references expand to too much text, is TI's memory error
	/// before anything is expanded.
	#[test]
	fn reading_too_much_is_an_error() {
		let mut cas = nspire_cas::GiacCas::with_program(None);
		let s = DisplaySettings::default();
		let big = "1".repeat(MAX_TEXT / 4);
		let values: HashMap<(usize, u32), String> = [((0, 1), big), ((1, 1), "2".into())].into();
		let jobs = vec![
			Job::Cell(2, 1, "=sum(a1:z2500)+a1".into()),
			Job::Cell(2, 2, "=a1+a1+a1+a1+a1".into()),
			Job::Cell(2, 3, "=b1*2".into()),
		];
		let out = compute(&mut cas, &[], jobs, values, &s).unwrap();
		let data: Vec<&str> = out
			.iter()
			.map(|e| match e {
				ListsEdit::SetCell { cell, .. } => cell.data.as_str(),
				_ => unreachable!("cells only"),
			})
			.collect();
		assert_eq!(data, ["Error: Low Memory", "Error: Low Memory", "4"]);
	}

	#[test]
	fn dependents_in_order() {
		let cell = |row: u32, f: &str| Cell {
			row,
			formula: f.into(),
			data: String::new(),
		};
		let col = |cells: Vec<Cell>| Column {
			kind: ColumnKind::Cell,
			name: None,
			formula: None,
			cells,
			linked: Default::default(),
			width: 72,
		};
		let sheet = Spreadsheet {
			columns: vec![
				col(vec![cell(1, "=1"), cell(2, "=b1+1"), cell(3, "=a3")]),
				col(vec![cell(1, "=a1*2"), cell(2, "=sum(a1:a2)")]),
			],
			..Default::default()
		};
		// b1 reads a1; a2 reads b1; b2 reads a1:a2, so it waits for a2.
		let all = [(0, 1), (1, 1), (0, 2), (1, 2)];
		assert_eq!(at(dependents(&sheet, &[(0, 1)])), all);
		// a3 reads itself.
		let circle = Job::Circular(0, 3, "=a3".into());
		let mut jobs = all_formulas(&sheet);
		assert_eq!(jobs.pop(), Some(circle.clone()));
		assert_eq!(at(jobs), all);
		assert_eq!(dependents(&sheet, &[(0, 3)]), [circle]);
		// A row inserted at 2 in every column: b2's range grows, a3 moves to a4 and reads itself there; a2 moves
		// with the insert and keeps its formula.
		let set = |column, row, f: &str| ListsEdit::SetCell {
			column,
			cell: cell(row, f),
		};
		assert_eq!(
			moved_formulas(&sheet, 0..=COLUMNS - 1, 2, 1),
			[set(0, 4, "=a4"), set(1, 3, "=sum(a1:a3)")]
		);
		// Row 2 deleted (rows from 3 move up): a2 and b2 go, a3 reads itself at a2.
		assert_eq!(moved_formulas(&sheet, 0..=COLUMNS - 1, 3, -1), [set(0, 2, "=a2")]);
		// Only column B moves down: b2 moves, a2's b1 stays.
		assert_eq!(moved_formulas(&sheet, 1..=1, 1, 1), [set(0, 2, "=b2+1")]);
		// A stored formula that reads too much follows its cells too: the old value would be wrong.
		let much = format!("=0{}", "+sum(a1:b2500)".repeat(14));
		let sheet = Spreadsheet {
			columns: vec![col(vec![cell(1, "1")]), col(Vec::new()), col(vec![cell(1, &much)])],
			..Default::default()
		};
		assert_eq!(at(dependents(&sheet, &[(0, 1)])), [(2, 1)]);
	}

	/// What a statistics column copies to, `f1` and the `stat1.` group, is ready before the formulas that use it; the
	/// column itself does not follow a new `f1` from elsewhere.
	#[test]
	fn formulas_wait_for_the_regression_they_use() {
		let cell = |row: u32, f: &str| Cell {
			row,
			formula: f.into(),
			data: String::new(),
		};
		let column = |f: &str| Column {
			formula: Some(f.into()),
			..col(Vec::new())
		};
		let sheet = Spreadsheet {
			columns: vec![
				col(vec![cell(1, "1"), cell(2, "2")]),
				column("=a[]-f1(a[])"),
				col(vec![cell(1, "=stat1.n"), cell(2, "=Stat.r"), cell(3, "=status.n")]),
				column("=LinRegMx(a[],a[],1 ): CopyVar Stat.RegEqn,'f1: CopyVar Stat., Stat1."),
			],
			..Default::default()
		};
		let mut jobs = at(dependents(&sheet, &[(0, 1)]));
		assert_eq!(jobs.remove(0), (3, 0));
		jobs.sort_unstable();
		assert_eq!(jobs, [(1, 0), (2, 1), (2, 2)]);
		assert_eq!(at(followers(&sheet, &["f1".into()])), [(1, 0)]);
	}

	/// Cells and column formulas compute in one order, pasted formulas that read each other too; a value that ends in
	/// an error does not stop the others.
	#[test]
	fn columns_and_cells_in_one_order() {
		let cell = |row: u32, f: &str, data: &str| Cell {
			row,
			formula: f.into(),
			data: data.into(),
		};
		let column = |f: &str, cells: Vec<Cell>| Column {
			formula: Some(f.into()),
			..col(cells)
		};
		// b doubles a, c1 sums b, d adds c1 to b, and e1 reads d.
		let doubled = vec![cell(1, "=2", "2"), cell(2, "=−4.5", "−4.5")];
		let mut sheet = Spreadsheet {
			columns: vec![
				col(vec![cell(1, "=c1", ""), cell(2, "7", "7")]),
				column("=a[]*2", doubled),
				col(vec![cell(1, "=sum(b[])", "")]),
				column("=b[]+c1", Vec::new()),
				col(vec![cell(1, "=d2", "")]),
			],
			..Default::default()
		};
		// a1 reads c1: each cell in the circle gets the error, the columns keep their values.
		let jobs = dependents(&sheet, &[(0, 2)]);
		assert!(
			jobs.len() == 3 && jobs.iter().all(|j| matches!(j, Job::Circular(_, 1, _))),
			"{jobs:?}"
		);
		sheet.columns[0].cells[0] = cell(1, "3", "3");
		let jobs = dependents(&sheet, &[(0, 2)]);
		assert_eq!(at(jobs.clone()), [(1, 0), (2, 1), (3, 0), (4, 1)]);
		let mut cas = nspire_cas::GiacCas::with_program(None);
		let s = DisplaySettings::default();
		let values = |sheet: &Spreadsheet| Run::new(sheet, Vec::new(), Vec::new()).values;
		let out = compute(&mut cas, &[], jobs, values(&sheet), &s).unwrap();
		let data = |out: &[ListsEdit], column: usize| -> String {
			let of = |e: &ListsEdit| match e {
				ListsEdit::SetCell { column: c, cell } if *c == column => Some(cell.data.clone()),
				ListsEdit::SetColumnValues { column: c, values } if *c == column => Some(values.join(",")),
				_ => None,
			};
			out.iter().find_map(of).unwrap_or_default()
		};
		assert_eq!([1, 2, 3, 4].map(|c| data(&out, c)), ["6,14", "20", "26,34", "34"]);
		// A formula typed on column b fails as a whole; the same failure after a cell changed shows in the column.
		let failing = |job| {
			compute(
				&mut nspire_cas::GiacCas::with_program(None),
				&[],
				vec![job],
				values(&sheet),
				&s,
			)
		};
		assert!(failing(Job::Column(1, "=a[]+".into())).is_err());
		let out = failing(Job::Follow(1, "=a[]+".into())).unwrap();
		assert!(data(&out, 1).starts_with(nspire_doc::apps::CELL_ERROR), "{out:?}");
		assert_eq!(
			data(&failing(Job::Circular(2, 1, "=c1".into())).unwrap(), 2),
			"Error: Circular definition"
		);
		// Pasted cells: a1 reads a2, which reads a3.
		sheet.columns[0].cells = vec![cell(1, "=a2+1", ""), cell(2, "=a3+1", ""), cell(3, "5", "5")];
		let pasted = [(0, 1), (0, 2), (0, 3)];
		assert_eq!(at(dependents(&sheet, &pasted))[..3], [(0, 2), (0, 1), (1, 0)]);
	}

	/// A formula that reads a list by name follows its column, or a variable stored elsewhere, at once; the list is
	/// defined on the engine before the formula computes.
	#[test]
	fn lists_read_by_name() {
		let cell = |row: u32, f: &str| Cell {
			row,
			formula: f.into(),
			data: String::new(),
		};
		let mut xs = col(vec![cell(1, "1"), cell(2, "2")]);
		xs.name = Some("XS".into());
		let mut d = col(Vec::new());
		d.formula = Some("=ys*2".into());
		let sheet = Spreadsheet {
			columns: vec![
				xs,
				col(vec![cell(1, "=sum(xs)"), cell(2, "=b1+1")]),
				col(vec![cell(1, "=sum('ys)")]),
				d,
			],
			..Default::default()
		};
		assert_eq!(at(dependents(&sheet, &[(0, 2)])), [(1, 1), (1, 2)]);
		// The Calculator stored ys: C1 and column D follow; xs did not change.
		let jobs = followers(&sheet, &["ys".into()]);
		assert_eq!(
			jobs,
			[Job::Cell(2, 1, "=sum('ys)".into()), Job::Follow(3, "=ys*2".into())]
		);
		// A statistics result with a character of TI's own (x̄), and two that differ in the case of one letter.
		let stat = Spreadsheet {
			columns: vec![col(vec![
				cell(1, "=stat.\u{F003}+1"),
				cell(2, "=Stat.Σx"),
				cell(3, "=stat.σx"),
			])],
			..Default::default()
		};
		assert_eq!(at(followers(&stat, &["stat.\u{F003}".into()])), [(0, 1)]);
		assert_eq!(at(followers(&stat, &["stat.Σx".into()])), [(0, 2)]);
		// It stored xs: the column's readers follow, also through B2.
		assert_eq!(at(followers(&sheet, &["xs".into()])), [(1, 1), (1, 2)]);
		let mut cas = nspire_cas::GiacCas::with_program(None);
		let s = DisplaySettings::default();
		let values: HashMap<(usize, u32), String> = [((0, 1), "1".into()), ((0, 2), "5".into())].into();
		let jobs = vec![
			Job::Cell(1, 1, "=sum(xs)".into()),
			Job::Cell(0, 3, "=4".into()),
			Job::Cell(1, 2, "=sum(xs)".into()),
		];
		let out = compute(&mut cas, &[(Ref::Column(0), "xs".into())], jobs, values, &s).unwrap();
		let data: Vec<&str> = out
			.iter()
			.map(|e| match e {
				ListsEdit::SetCell { cell, .. } => cell.data.as_str(),
				_ => unreachable!("cells only"),
			})
			.collect();
		assert_eq!(data, ["6", "4", "10"]);
	}

	/// Inserted and deleted columns move the references to the columns after them, as rows do.
	#[test]
	fn columns_move_references() {
		let cell = |row: u32, f: &str| Cell {
			row,
			formula: f.into(),
			data: String::new(),
		};
		let mut a = col(vec![cell(1, "=b1+a2+sum(B[])+$c$2*'b1"), cell(2, "7")]);
		a.formula = None;
		let mut c = col(vec![cell(3, "=a1")]);
		c.formula = Some("=b[]*2".into());
		let sheet = Spreadsheet {
			columns: vec![a, col(vec![cell(1, "=c3")]), c],
			..Default::default()
		};
		let set = |column, row, f: &str| ListsEdit::SetCell {
			column,
			cell: cell(row, f),
		};
		let formula = |column, f: &str| ListsEdit::SetColumnFormula {
			column,
			formula: Some(f.into()),
		};
		// Insert before B: B and C move right, and so do the references to them.
		assert_eq!(
			moved_columns(&sheet, 1, 1),
			[
				set(0, 1, "=c1+a2+sum(c[])+$d$2*'b1"),
				set(2, 1, "=d3"),
				formula(3, "=c[]*2")
			]
		);
		// Delete B: C moves left with its formulas; A's reference to B now names the column that took its place.
		assert_eq!(moved_columns(&sheet, 2, -1), [set(0, 1, "=b1+a2+sum(b[])+$b$2*'b1")]);
		// Move B after C: B and C swap places, and so do the references to them.
		let swapped = [
			set(0, 1, "=c1+a2+sum(c[])+$b$2*'b1"),
			set(2, 1, "=b3"),
			formula(1, "=c[]*2"),
		];
		assert_eq!(moved_column(&sheet, 1, 2), swapped);
		assert!(moved_column(&sheet, 1, 1).is_empty());
	}

	/// Actions ▸ Sort: numbers by size, then text, voids last; the other columns move along, formulas keep values.
	#[test]
	fn sorts_rows_by_a_column() {
		let cell = |row: u32, f: &str, d: &str| Cell {
			row,
			formula: f.into(),
			data: d.into(),
		};
		let a = col(vec![
			cell(1, "3", "3"),
			cell(2, "1", "1"),
			cell(3, "_", "_"),
			cell(4, "\"b\"", "\"b\""),
			cell(5, "−2", "−2"),
			cell(6, "=a1+1", "4"),
			cell(7, "2.8\u{F000}−10", "2.8\u{F000}−10"),
		]);
		let b = col(["x", "y", "z", "", "w", "v", "u"]
			.iter()
			.zip(1..)
			.filter(|(v, _)| !v.is_empty())
			.map(|(v, r)| cell(r, v, v))
			.collect());
		let sheet = Spreadsheet {
			columns: vec![a, b],
			..Default::default()
		};
		let e = |c, r, t: &str| (c, r, t.to_owned());
		let (entries, formulas, overwrites) = sort(&sheet, 0..=1, 1..=7, 0, false);
		assert_eq!(
			entries,
			[
				e(0, 1, "−2"),
				e(1, 1, "w"),
				e(0, 2, "2.8\u{F000}−10"),
				e(1, 2, "u"),
				e(0, 3, "1"),
				e(1, 3, "y"),
				e(0, 4, "3"),
				e(1, 4, "x"),
				e(0, 5, "4"),
				e(1, 5, "v"),
				e(0, 6, "\"b\""),
				e(1, 6, ""),
				e(0, 7, "_"),
				e(1, 7, "z"),
			]
		);
		assert!(formulas.is_empty() && overwrites);
		let (entries, _, _) = sort(&sheet, 0..=0, 1..=7, 0, true);
		let order: Vec<&str> = entries.iter().map(|x| x.2.as_str()).collect();
		// −2 stays in row 5.
		assert_eq!(order, ["4", "3", "1", "2.8\u{F000}−10", "\"b\"", "_"]);
	}

	#[test]
	fn sequence_and_go_to() {
		let f = |v: [&str; 6]| seqgen(&v.map(String::from));
		assert_eq!(
			f(["n^2", "", "1", "5", "1", ""]).as_deref(),
			Ok("=seqgen(n^2,n,u,{1,5},{},1)")
		);
		assert_eq!(
			f(["u(n-1)*2", "{3}", "1", "10", "", "100"]).as_deref(),
			Ok("=seqgen(u(n-1)*2,n,u,{1,10},{3},1,100)")
		);
		assert_eq!(
			f(["n*$b$1+sum(c[])", "", "a1", "5", "1", ""]).as_deref(),
			Ok("=seqgen(n*$b$1+sum(c[]),n,u,{a1,5},{},1)")
		);
		assert_eq!(
			f(["n", "", "", "5", "1", ""]),
			Err((2, "Sequence Error", "Type values for Formula, n0 and nMax."))
		);
		let syntax = |i| Err((i, "Syntax Error", "Syntax"));
		assert_eq!(f(["u(n-1)+", "", "1", "5", "1", ""]), syntax(0));
		assert_eq!(f(["n", "1,(", "1", "5", "1", ""]), syntax(1));
		assert_eq!(parse_ref(" $B$12 "), Some(Pos::new(1, 12)));
		assert_eq!(parse_ref("b12x"), None);
	}

	#[test]
	fn moves_references() {
		// TI's Insert Row at row 2 (run 2): `$` references move too.
		let down = |f: &str| move_refs(f, |c, r, _, _| (c, if r >= 2 { r + 1 } else { r }));
		assert_eq!(down("=sum(a1:a3)"), "=sum(a1:a4)");
		assert_eq!(down("=$a$1+1"), "=$a$1+1");
		assert_eq!(down("=$b$5*'xs+\"b5\"+b[]"), "=$b$6*'xs+\"b5\"+b[]");
		// A fill one row down and one column right: only the relative parts move.
		let fill = |f: &str| {
			move_refs(f, |c, r, ac, ar| {
				(if ac { c } else { c + 1 }, if ar { r } else { r + 1 })
			})
		};
		assert_eq!(fill("=$a1+a$1+$a$1+A1"), "=$a2+b$1+$a$1+b2");
	}

	#[test]
	fn references() {
		let (t, refs) = substitute("=$a$1*2+b10-sum(a1:c3)+'xs+\"a1\"+a[]+a1x", |r| match r {
			Ref::Cell(c, row) => format!("<{c},{row}>"),
			Ref::Range(..) => "<range>".into(),
			Ref::Column(c) => format!("<col {c}>"),
		});
		assert_eq!(t, "<0,1>*2+<1,10>-sum(<range>)+xs+\"a1\"+<col 0>+a1x");
		assert_eq!(
			refs,
			[
				Ref::Cell(0, 1),
				Ref::Cell(1, 10),
				Ref::Range(0, 1, 2, 3),
				Ref::Column(0)
			]
		);
		assert_eq!(substitute("=2a1-3$b$2+2.5c[]", |_| "?".into()).0, "2*?-3*?+2.5*?");
		assert_eq!(
			substitute("2e5+x2a1+0b1+0h1a1+2E5+2E[]", |_| "?".into()).0,
			"2*?+x2a1+0b1+0h1a1+2E5+2*?"
		);
		assert_eq!(move_refs("=2a1+x2a1", |c, r, _, _| (c + 1, r + 1)), "=2b2+x2a1");
		assert_eq!(substitute("x2501+a0", |_| "?".into()).0, "x2501+a0");
		assert_eq!(substitute("=f1(f1)*f1", |_| "?".into()).0, "f1(?)*?");
		// TI's element form, and a matrix's.
		assert_eq!(
			substitute("=A[1]+b[n+1]+m[1,2]", |r| match r {
				Ref::Column(c) => format!("<col {c}>"),
				r => format!("{r:?}"),
			})
			.0,
			"Cell(0, 1)+<col 1>[n+1]+m[1,2]"
		);
		assert_eq!(move_refs("=a[1]+b[n]+c1", |c, r, _, _| (c + 1, r + 1)), "=a[1]+b[n]+d2");
		// Getting Started's column formula reads lists and defines f2: no references in it.
		let gs = "=QuadReg('xcoord,'ycoord,1 ): CopyVar Stat.RegEqn,'f2: CopyVar Stat., Stat2.";
		let (t, refs) = substitute(gs, |_| "?".into());
		assert_eq!(
			t,
			"QuadReg(xcoord,ycoord,1 ): CopyVar Stat.RegEqn,f2: CopyVar Stat., Stat2."
		);
		assert!(refs.is_empty());
	}

	#[test]
	fn arrows_move_like_ti() {
		let mut s = Selection::default();
		s.step(0, -1, false);
		assert_eq!(s.cursor, Pos::new(0, FORMULA_ROW));
		s.step(0, -1, false);
		assert_eq!(s.cursor, Pos::new(0, NAME_ROW));
		s.step(0, -1, false);
		assert!(s.columns());
		assert_eq!(s.rect(), (0, 0, 1, LAST_ROW));
		s.step(1, 0, true);
		assert_eq!(s.rect(), (0, 1, 1, LAST_ROW));
		s.step(0, 1, false);
		assert_eq!(s.cursor, Pos::new(1, NAME_ROW));
		// Left from column A of a data row selects the row; Right goes back to A.
		let mut s = Selection::at(Pos::new(0, 3));
		s.step(-1, 0, false);
		assert!(s.rows());
		assert_eq!(s.rect(), (0, LAST_COL, 3, 3));
		s.step(0, 1, true);
		assert_eq!(s.rect(), (0, LAST_COL, 3, 4));
		s.step(1, 0, false);
		assert_eq!(s.cursor, Pos::new(0, 4));
		// The header rows have no row selection; edges clamp.
		let mut s = Selection::at(Pos::new(0, FORMULA_ROW));
		s.step(-1, 0, false);
		assert_eq!(s.cursor, Pos::new(0, FORMULA_ROW));
		let mut s = Selection::at(Pos::new(LAST_COL, LAST_ROW));
		s.step(1, 1, false);
		assert_eq!(s.cursor, Pos::new(LAST_COL, LAST_ROW));
		// A Shift range keeps its anchor.
		let mut s = Selection::at(Pos::new(1, 2));
		s.step(1, 0, true);
		s.step(0, 2, true);
		assert_eq!(s.rect(), (1, 2, 2, 4));
		assert!(s.contains(Pos::new(2, 3)) && !s.contains(Pos::new(0, 3)));
	}

	#[test]
	fn cell_texts() {
		let c = |f: &str, d: &str| Cell {
			row: 1,
			formula: f.into(),
			data: d.into(),
		};
		assert_eq!(edit_text(&c("=0.5", "0.5")), "0.5");
		assert_eq!(edit_text(&c("=a1*2", "2")), "=a1*2");
		let s = DisplaySettings::default();
		assert_eq!(shown("\"Title\"", &s), "Title");
		assert_eq!(shown("\"sx := s\u{F043}₋₁x\"", &s), "sx := sₙ₋₁x");
		assert_eq!(shown("−4.8986173004293", &s), "−4.89862");
		assert_eq!(shown("2/4", &s), "1/2");
		assert_eq!(shown("2+3", &s), "2+3");
		assert_eq!(shown("undef", &s), "#UNDEF");
		assert_eq!(shown("−6/3", &s), "−2");
		for (v, number) in [
			("1/3", true),
			("−5", true),
			("1.5E−3", true),
			("2.8\u{F000}−10", true),
			("6.02\u{F000}23", true),
			("2+3", false),
			("x+1", false),
			("inf", false),
		] {
			assert_eq!(is_number(v), number, "{v}");
		}
		assert_eq!(letter(25), "Z");
		assert_eq!(entry(" 1/3 ").as_deref(), Some("1/3"));
		assert_eq!(edit_text(&c("1", "1")), "1");
		assert_eq!(entry("=a1").as_deref(), Some("=a1"));
		assert_eq!(entry("  "), None);
		// TI 6.3's stored forms (run 2).
		for (typed, stored) in [
			("-5", "−5"),
			("1.50", "1.5"),
			("2+3", "2+3"),
			("2/4", "2/4"),
			("x+1", "x+1"),
			("qq", "qq"),
			("\"abc\"", "\"abc\""),
			("12345678.123456", "12345678.123456"),
		] {
			assert_eq!(entry(typed).as_deref(), Some(stored), "{typed}");
		}
	}

	/// Formulas from someone else's document: any text scans without a panic, and cells that read each other end
	/// the search for dependents.
	#[test]
	fn hostile_formulas_end() {
		let parts = [
			"a",
			"$",
			"1",
			"2500",
			"2501",
			"99999999999999999999",
			":",
			"[]",
			"'",
			"\"",
			"é",
			"∑",
			"_",
			"z",
			"(",
			"=",
			" ",
			"0",
			"\u{1}",
		];
		let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
		for _ in 0..5000 {
			let mut f = String::from("=");
			for _ in 0..x % 12 {
				x ^= x << 13;
				x ^= x >> 7;
				x ^= x << 17;
				f.push_str(parts[(x % parts.len() as u64) as usize]);
			}
			let (_, refs) = substitute(&f, |_| "1".into());
			assert!(refs.len() <= f.len(), "{f}");
			let _ = move_refs(&f, |c, r, _, _| (c + 30, r.saturating_add(u32::MAX)));
		}
		let cell = |row: u32, f: &str| Cell {
			row,
			formula: f.into(),
			data: String::new(),
		};
		let col = |cells: Vec<Cell>| Column {
			kind: ColumnKind::Cell,
			name: None,
			formula: Some("=a[]+b[]".into()),
			cells,
			linked: Default::default(),
			width: 72,
		};
		// c1 changes; a1 reads it and b1, b1 reads a1: a circle, and a2 waits for it. Columns read it too.
		let sheet = Spreadsheet {
			columns: vec![
				col(vec![cell(1, "=b1+c1"), cell(2, "=a1:b1")]),
				col(vec![cell(1, "=a1"), cell(MAX_ROWS, "=$z$2500")]),
			],
			..Default::default()
		};
		let jobs = dependents(&sheet, &[(2, 1)]);
		let circle = |c, r, f: &str| Job::Circular(c, r, f.into());
		assert_eq!(
			jobs,
			[circle(0, 1, "=b1+c1"), circle(0, 2, "=a1:b1"), circle(1, 1, "=a1")]
		);
		// Two formula cells at one row (a foreign file): both are computed, after the cells they read.
		let sheet = Spreadsheet {
			columns: vec![super::tests::col(vec![
				cell(1, "=c1"),
				cell(1, "=c1*2"),
				cell(2, "=a1"),
			])],
			..Default::default()
		};
		assert_eq!(at(dependents(&sheet, &[(2, 1)])), [(0, 1), (0, 1), (0, 2)]);
	}
}
