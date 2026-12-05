//! Lists & Spreadsheet without widgets: the cursor and selection as TI moves them, what a cell shows and what its
//! editor starts with, and what a typed entry stores.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use nspire_cas::{Cas, Definition};
use nspire_doc::apps::{COLUMNS, Cell, ListsEdit, MAX_ROWS, Spreadsheet};
use nspire_math::format::DisplaySettings;

use super::calcmenu::Item::{self, Insert, Off, Sub};

/// The whole column is selected (Up from the name cell).
pub const COLUMN_ROW: i32 = -2;
/// The top cell: column letter and list name.
pub const NAME_ROW: i32 = -1;
/// The column formula cell (`◆`).
pub const FORMULA_ROW: i32 = 0;
/// The last data row.
pub const LAST_ROW: i32 = MAX_ROWS as i32;

/// TI's application menu (ui-reference 12.16, labels and order as TI 6.3 shows them). Items with a plain word run
/// that command on the page; items with [`super::calcmenu::CARET`] type their text into the cell; the rest are shown
/// insensitive.
pub const MENU: &[Item] = &[
	Sub(
		"Actions",
		&[
			Off("Move Column"),
			Sub(
				"Resize",
				&[
					Off("Resize Column Width"),
					Off("Maximize Column Width"),
					Off("Minimize Column Width"),
					Off("Resize Row Height"),
				],
			),
			Sub(
				"Select",
				&[
					Insert("Select Row", "select-row"),
					Insert("Select Column", "select-column"),
					Off("Select Formula Range"),
				],
			),
			Insert("Go To", "goto"),
			Insert("Recalculate", "recalculate"),
			Off("Sort"),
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
	Sub(
		"Data",
		&[
			Insert("Generate Sequence", "sequence"),
			Sub("Data Capture", &[Off("Automatic"), Off("Manual")]),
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
			Off("Summary Plot"),
			Off("Quick Graph"),
		],
	),
	// ponytail: TI's Lists dialogs write their results into columns; no TI run has saved one yet.
	Sub(
		"Statistics",
		&[
			Off("Stat Calculations"),
			Off("Distributions"),
			Off("Confidence Intervals"),
			Off("Stat Tests"),
		],
	),
	Sub("Table", &[Off("Switch to Table")]),
];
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
	let (sign, d) = data.strip_prefix('−').map_or(("", data), |d| ("−", d));
	// A typed fraction is stored as typed (`2/4`) and shown reduced (`1/2`).
	// ponytail: exact form only; TI's Approximate mode would show a decimal.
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
		Some(s) if !s.contains('"') => s.to_owned(),
		_ => nspire_math::parse(data).map_or_else(
			|_| data.to_owned(),
			|n| nspire_math::to_linear(&nspire_math::format::format_result(&n, settings)),
		),
	}
}

/// Whether TI shows a value right-aligned, as a number: a decimal or a fraction of integers. Text and
/// expressions (`2+3`, `x+1`) are left-aligned.
pub fn is_number(data: &str) -> bool {
	let d = data.strip_prefix('−').unwrap_or(data);
	let integer = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
	let decimal = d.starts_with(|c: char| c.is_ascii_digit() || c == '.')
		&& !d.contains(|c: char| c.is_ascii_alphabetic() && c != 'E')
		&& d.replace('−', "-").parse::<f64>().is_ok_and(f64::is_finite);
	decimal || d.split_once('/').is_some_and(|(a, b)| integer(a) && integer(b))
}

/// The text a cell's editor starts with: the value when the cell only stores it (`=0.5` holding `0.5`), else
/// the formula.
pub fn edit_text(cell: &Cell) -> String {
	match cell.formula.strip_prefix('=') {
		Some(f) if f == cell.data => f.to_owned(),
		_ => cell.formula.clone(),
	}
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
	/// `a[]`.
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
	// `a1x` is a name, not a reference.
	if row == 0 || row > MAX_ROWS || b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
		return None;
	}
	Some((usize::from(col), row, i))
}

/// The cell a typed reference names (`b12`, `$B$12`), for Go To.
pub fn parse_ref(text: &str) -> Option<Pos> {
	let t = text.trim();
	let (col, row, len) = cell_ref(t)?;
	(len == t.len()).then(|| Pos::new(col as i32, row as i32))
}

/// The column formula TI's Sequence dialog writes from its fields (formula, initial terms, n0, nMax, nStep,
/// ceiling): `=seqgen(n^2,n,u,{1,5},{},1)`. `None` when the formula, n0 or nMax is empty.
pub fn seqgen(fields: &[String]) -> Option<String> {
	let f: Vec<&str> = fields.iter().map(|s| s.trim()).collect();
	let [formula, init, n0, max, step, ceiling] = f[..] else {
		return None;
	};
	if formula.is_empty() || n0.is_empty() || max.is_empty() {
		return None;
	}
	let init = init.trim_start_matches('{').trim_end_matches('}');
	let step = if step.is_empty() { "1" } else { step };
	let ceiling = if ceiling.is_empty() {
		String::new()
	} else {
		format!(",{ceiling}")
	};
	Some(format!(
		"=seqgen({formula},n,u,{{{n0},{max}}},{{{init}}},{step}{ceiling})"
	))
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
// ponytail: inserted and deleted columns do not move references yet (TI's form for that is unobserved).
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
				.take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
				.collect();
			if keep_quotes {
				out.push('\'');
			}
			out.push_str(&name);
			i += 1 + name.len();
			prev = Some('a');
			continue;
		}
		if !name_char(prev) && (c == '$' || c.is_ascii_alphabetic()) {
			if let Some(col) = rest
				.strip_prefix(c)
				.filter(|r| r.starts_with("[]"))
				.and(c.is_ascii_alphabetic().then_some(c))
			{
				let r = Ref::Column(usize::from(col.to_ascii_lowercase() as u8 - b'a'));
				out.push_str(&value(r, &rest[..3]));
				refs.push(r);
				i += 3;
				prev = Some(']');
				continue;
			}
			if let Some((col, row, n)) = cell_ref(rest) {
				let (r, n) = match rest[n..].strip_prefix(':').and_then(cell_ref) {
					Some((c2, r2, m)) => (Ref::Range(col, row, c2, r2), n + 1 + m),
					None => (Ref::Cell(col, row), n),
				};
				out.push_str(&value(r, &rest[..n]));
				refs.push(r);
				i += n;
				prev = Some('0');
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

/// Whether an edit would leave the page as it is: a cell set as it stands, or a column given the values it holds.
pub fn unchanged(sheet: &Spreadsheet, edit: &ListsEdit) -> bool {
	match edit {
		ListsEdit::SetCell { column, cell } => sheet.columns.get(*column).and_then(|c| c.cell(cell.row)) == Some(cell),
		ListsEdit::SetColumnValues { column, values } => sheet
			.columns
			.get(*column)
			.is_some_and(|c| c.list_text() == format!("{{{}}}", values.join(","))),
		_ => false,
	}
}

/// Every formula cell and the references it reads.
fn formula_refs(sheet: &Spreadsheet) -> Vec<((usize, u32), Vec<Ref>)> {
	sheet
		.columns
		.iter()
		.enumerate()
		.flat_map(|(c, col)| col.cells.iter().map(move |x| ((c, x.row), x)))
		.filter(|(_, x)| x.formula.starts_with('='))
		.map(|(at, x)| (at, substitute(&x.formula, |_| String::new()).1))
		.collect()
}

/// Every formula cell, each after the cells it reads (Actions ▸ Recalculate). Cells in a cycle are left out.
pub fn formula_cells(sheet: &Spreadsheet) -> Vec<(usize, u32)> {
	let formulas = formula_refs(sheet);
	let todo = formulas.iter().map(|f| f.0).collect();
	in_order(&formulas, todo)
}

/// The cells to compute again after `changed` cells changed, each after the cells it reads: formula cells that
/// read a changed cell, then the ones that read those. Cells in a cycle are left out.
pub fn dependents(sheet: &Spreadsheet, changed: &[(usize, u32)]) -> Vec<(usize, u32)> {
	let formulas = formula_refs(sheet);
	let mut dirty: Vec<(usize, u32)> = changed.to_vec();
	let mut todo: Vec<(usize, u32)> = Vec::new();
	let mut i = 0;
	while i < dirty.len() {
		let (c, r) = dirty[i];
		for (at, refs) in &formulas {
			if refs.iter().any(|x| x.reads(c, r)) && !dirty.contains(at) {
				dirty.push(*at);
				todo.push(*at);
			}
		}
		i += 1;
	}
	in_order(&formulas, todo)
}

/// `todo` in an order where a cell is ready once no other pending cell is one it reads; a cycle stops it.
fn in_order(formulas: &[((usize, u32), Vec<Ref>)], mut todo: Vec<(usize, u32)>) -> Vec<(usize, u32)> {
	let mut order = Vec::new();
	while !todo.is_empty() {
		let ready = todo.iter().position(|at| {
			let refs = &formulas.iter().find(|(a, _)| a == at).map(|(_, r)| r);
			todo.iter()
				.all(|o| o == at || !refs.is_some_and(|refs| refs.iter().any(|x| x.reads(o.0, o.1))))
		});
		match ready {
			Some(k) => order.push(todo.remove(k)),
			None => break,
		}
	}
	order
}

/// The text a reference stands for in an expression: a value in brackets, a list for a range or column, `_` for
/// an empty cell.
fn ref_value(r: Ref, values: &HashMap<(usize, u32), String>) -> String {
	let one = |c: usize, row: u32| match values.get(&(c, row)).filter(|v| !v.is_empty()) {
		Some(v) => format!("({v})"),
		None => "_".to_owned(),
	};
	match r {
		Ref::Cell(c, row) => one(c, row),
		Ref::Range(c0, r0, c1, r1) => {
			let items: Vec<String> = (r0.min(r1)..=r0.max(r1))
				.flat_map(|row| (c0.min(c1)..=c0.max(c1)).map(move |c| (c, row)))
				.map(|(c, row)| one(c, row))
				.collect();
			format!("{{{}}}", items.join(","))
		}
		Ref::Column(c) => {
			let last = values.keys().filter(|k| k.0 == c).map(|k| k.1).max().unwrap_or(0);
			let items: Vec<String> = (1..=last).map(|row| one(c, row)).collect();
			format!("{{{}}}", items.join(","))
		}
	}
}

/// What one computation needs: the named columns, the jobs in order, the cells' values so far, and the edits that
/// go into the document with its results.
#[derive(Debug)]
pub struct Run {
	/// Named columns.
	pub names: Vec<(usize, String)>,
	/// Jobs, in order.
	pub jobs: Vec<Job>,
	/// Each cell's value.
	pub values: HashMap<(usize, u32), String>,
	/// Edits stored with the results.
	pub edits: Vec<ListsEdit>,
}

impl Run {
	/// The jobs on `sheet`.
	pub fn new(sheet: &Spreadsheet, jobs: Vec<Job>, edits: Vec<ListsEdit>) -> Run {
		let columns = sheet.columns.iter().enumerate();
		Run {
			names: columns
				.clone()
				.filter_map(|(i, c)| Some((i, c.name.clone()?)))
				.collect(),
			jobs,
			values: columns
				.flat_map(|(c, col)| col.cells.iter().map(move |x| ((c, x.row), x.data.clone())))
				.collect(),
			edits,
		}
	}
}

/// The formulas that read bound columns, to compute after another application rewrote them: cells that read a cell
/// of a named column (and the cells that read those), then formula columns that read one or its name.
// ponytail: a cell that reads a list by its name only (`=sum(xs)`) waits for Recalculate.
pub fn followers(sheet: &Spreadsheet) -> Vec<Job> {
	let named: Vec<usize> = (0..sheet.columns.len())
		.filter(|&c| sheet.columns[c].name.is_some())
		.collect();
	let cells: Vec<(usize, u32)> = named
		.iter()
		.flat_map(|&c| sheet.columns[c].cells.iter().map(move |x| (c, x.row)))
		.collect();
	let mut jobs: Vec<Job> = dependents(sheet, &cells)
		.into_iter()
		.filter_map(|(c, r)| Some(Job::Cell(c, r, cell(sheet, c, r)?.formula.clone())))
		.collect();
	let columns = column_dependents(sheet, &named).into_iter();
	jobs.extend(columns.filter_map(|c| Some(Job::Column(c, sheet.columns[c].formula.clone()?))));
	jobs
}

/// Something to compute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
	/// A cell and its formula.
	Cell(usize, u32, String),
	/// A column formula.
	Column(usize, String),
}

/// Formula columns other than `changed` whose formula reads a cell of a changed column, or its list name.
pub fn column_dependents(sheet: &Spreadsheet, changed: &[usize]) -> Vec<usize> {
	let names: Vec<String> = changed
		.iter()
		.filter_map(|&k| sheet.columns.get(k)?.name.as_deref().map(str::to_lowercase))
		.collect();
	let mut out = Vec::new();
	for (i, col) in sheet.columns.iter().enumerate() {
		let Some(f) = col.formula.as_deref().filter(|_| !changed.contains(&i)) else {
			continue;
		};
		let (_, refs) = substitute(f, |_| String::new());
		let reads = refs.iter().any(|r| changed.iter().any(|&k| r.reads_column(k)))
			|| f.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
				.any(|w| names.contains(&w.to_lowercase()));
		if reads {
			out.push(i);
		}
	}
	out
}

/// Computes in order on `cas`: each formula with its references replaced by the values so far. A cell's value is
/// the engine's full-precision result or its error text; a column formula fills the column from row 1 and fails
/// as a whole. Before a column formula, the `names` of columns are defined as their lists so far.
pub fn compute(
	cas: &mut impl Cas,
	names: &[(usize, String)],
	jobs: Vec<Job>,
	mut values: HashMap<(usize, u32), String>,
	settings: &DisplaySettings,
) -> Result<Vec<ListsEdit>, String> {
	let mut out = Vec::new();
	for job in jobs {
		let formula = match &job {
			Job::Cell(_, _, f) => f.clone(),
			Job::Column(_, f) => {
				for (c, name) in names {
					if let Ok(n) = nspire_math::parse(&ref_value(Ref::Column(*c), &values)) {
						let _ = cas.define(name, Definition::Value(n), settings);
					}
				}
				f.clone()
			}
		};
		let (text, _) = substitute(&formula, |r| ref_value(r, &values));
		let result = nspire_math::parse(&text)
			.map_err(|e| format!("Error: {}", e.message))
			.and_then(|n| cas.evaluate(&n, settings).map_err(|e| e.display()))
			.map(|o| nspire_math::to_linear(&o.full));
		match job {
			Job::Cell(column, row, formula) => {
				let data = result.unwrap_or_else(|e| e);
				values.insert((column, row), data.clone());
				out.push(ListsEdit::SetCell {
					column,
					cell: Cell { row, formula, data },
				});
			}
			Job::Column(column, _) => {
				let value = result?;
				// ponytail: a statistics command (`QuadReg …`) gives Done; TI's results table waits for slice 6, so
				// the column keeps what it shows.
				if value == "Done" {
					continue;
				}
				let items = if value.starts_with('{') {
					nspire_doc::apps::list_items(&value).unwrap_or_default()
				} else {
					vec![value.clone()]
				};
				values.retain(|k, _| k.0 != column);
				values.extend((1..).zip(&items).map(|(row, v)| ((column, row), v.trim().to_owned())));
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
	fn computes_cells_and_columns() {
		let mut cas = nspire_cas::GiacCas::with_program(None);
		let s = DisplaySettings::default();
		let values: HashMap<(usize, u32), String> = [((0, 1), "3".into()), ((0, 2), "4".into())].into();
		let names = [(0, "xs".to_owned())];
		let jobs = vec![
			Job::Cell(1, 1, "=$a$1*2+a2".into()),
			Job::Cell(1, 2, "=b1+1".into()),
			Job::Column(2, "=xs*2".into()),
			Job::Column(3, "=b[]+c1".into()),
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
			width: 72,
		};
		let sheet = Spreadsheet {
			columns: vec![
				col(vec![cell(1, "=1"), cell(2, "=b1+1"), cell(3, "=a3")]),
				col(vec![cell(1, "=a1*2"), cell(2, "=sum(a1:a2)")]),
			],
		};
		// b1 reads a1; a2 reads b1; b2 reads a1:a2, so it waits for a2.
		assert_eq!(dependents(&sheet, &[(0, 1)]), [(1, 1), (0, 2), (1, 2)]);
		// a3 reads itself: a cycle, left out.
		assert!(dependents(&sheet, &[(0, 3)]).is_empty());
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
	}

	#[test]
	fn sequence_and_go_to() {
		let f = |v: [&str; 6]| seqgen(&v.map(String::from));
		assert_eq!(
			f(["n^2", "", "1", "5", "1", ""]).as_deref(),
			Some("=seqgen(n^2,n,u,{1,5},{},1)")
		);
		assert_eq!(
			f(["u(n-1)*2", "{3}", "1", "10", "", "100"]).as_deref(),
			Some("=seqgen(u(n-1)*2,n,u,{1,10},{3},1,100)")
		);
		assert_eq!(f(["n", "", "", "5", "1", ""]), None);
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
		assert_eq!(substitute("x2501+a0", |_| "?".into()).0, "x2501+a0");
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
		assert_eq!(shown("−4.8986173004293", &s), "−4.89862");
		assert_eq!(shown("2/4", &s), "1/2");
		assert_eq!(shown("2+3", &s), "2+3");
		assert_eq!(shown("−6/3", &s), "−2");
		for (v, number) in [
			("1/3", true),
			("−5", true),
			("1.5E−3", true),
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
			width: 72,
		};
		// c1 changes; a1 reads it and b1, b1 reads a1: the cycle is left out, and so is a2, which waits for it.
		let sheet = Spreadsheet {
			columns: vec![
				col(vec![cell(1, "=b1+c1"), cell(2, "=a1:b1")]),
				col(vec![cell(1, "=a1"), cell(MAX_ROWS, "=$z$2500")]),
			],
		};
		assert!(dependents(&sheet, &[(2, 1)]).is_empty());
		assert_eq!(column_dependents(&sheet, &[0]), [1]);
	}
}
