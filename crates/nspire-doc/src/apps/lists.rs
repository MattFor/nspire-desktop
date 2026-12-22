//! Lists & Spreadsheet (`tabulator`, spec section 7.6): columns A–Z with their list binding, column formula and
//! cells. Cell `data` and bound lists in `sym` are cached results the engine refreshes.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::{check_text, set_child_text};
use crate::xml::{Element, Node, Ns};
use crate::{Error, invalid, structure};

/// Most rows a list holds (SS p. 249).
pub const MAX_ROWS: u32 = 2500;
/// Columns a page always has, `A` to `Z`.
pub const COLUMNS: usize = 26;
/// TI 6.3's column width on a new page, in handheld pixels (`tb:columnWidth`; older documents have 72).
pub const DEFAULT_WIDTH: u32 = 68;

/// TI's row height, in handheld pixels (`tb:rowHeights` holds the others), and the step of its Resize Row Height.
pub const DEFAULT_HEIGHT: u32 = 27;

/// Tallest row, in handheld pixels: the screen of a handheld **\[inferred\]**.
pub const MAX_HEIGHT: u32 = 8 * DEFAULT_HEIGHT;

/// A Lists & Spreadsheet page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spreadsheet {
	/// Columns in order (A, B, …).
	pub columns: Vec<Column>,
	/// The rows that are not [`DEFAULT_HEIGHT`] high (`tb:rowHeights`).
	pub heights: BTreeMap<u32, u32>,
}

impl Spreadsheet {
	/// The column letter TI shows for an index (0 → `A`).
	pub fn column_letter(index: usize) -> String {
		let mut n = index;
		let mut s = Vec::new();
		loop {
			s.push(b'A' + (n % 26) as u8);
			if n < 26 {
				break;
			}
			n = n / 26 - 1;
		}
		s.reverse();
		String::from_utf8(s).unwrap_or_default()
	}
}

/// One column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
	/// Cell column or formula column.
	pub kind: ColumnKind,
	/// The list variable the column is bound to (`tb:globalName`).
	pub name: Option<String>,
	/// The column formula, as stored (`='x^2`).
	pub formula: Option<String>,
	/// Cells stored in the page (a bound column may have none: its data is the list in `sym`).
	pub cells: Vec<Cell>,
	/// The variables that cells are linked to, by row (`tb:globalName` of a cell).
	pub linked: BTreeMap<u32, String>,
	/// Width in handheld pixels (`tb:columnWidth`).
	pub width: u32,
}

/// How the data of a cell starts whose formula failed: `Error: ` and the message.
pub const CELL_ERROR: &str = "Error: ";

impl Column {
	/// The cell in row `row`, if stored.
	pub fn cell(&self, row: u32) -> Option<&Cell> {
		self.cells.iter().find(|c| c.row == row)
	}

	/// The list the column holds: its values from row 1 to its last cell, `_` (void) for empty rows and `undef` for
	/// cells with an error.
	pub fn list_text(&self) -> String {
		let mut cells: Vec<&Cell> = self.cells.iter().filter(|c| c.row >= 1).collect();
		// Stable: the first of two cells at one row wins, as in `cell`.
		cells.sort_by_key(|c| c.row);
		cells.dedup_by_key(|c| c.row);
		let mut items: Vec<&str> = Vec::new();
		for c in cells {
			items.resize(c.row as usize - 1, "_");
			items.push(match c.data.as_str() {
				"" => "_",
				d if d.starts_with(CELL_ERROR) => "undef",
				d => d,
			});
		}
		format!("{{{}}}", items.join(","))
	}
}

/// The elements of a list value `{a,b,…}` as written, split at its top-level commas; `None` when it is not a
/// list.
pub fn list_items(value: &str) -> Option<Vec<String>> {
	let inner = value.trim().strip_prefix('{')?.strip_suffix('}')?;
	if inner.trim().is_empty() {
		return Some(Vec::new());
	}
	let (mut items, mut depth, mut quoted, mut start) = (Vec::new(), 0i32, false, 0);
	for (i, ch) in inner.char_indices() {
		match ch {
			'"' => quoted = !quoted,
			'(' | '[' | '{' if !quoted => depth += 1,
			')' | ']' | '}' if !quoted => depth -= 1,
			',' if !quoted && depth == 0 => {
				items.push(inner[start..i].to_owned());
				start = i + 1;
			}
			_ => {}
		}
	}
	items.push(inner[start..].to_owned());
	Some(items)
}

/// The `type` of a column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnKind {
	/// `cell-column`.
	Cell,
	/// `formula-column`.
	Formula,
	/// Any other type, as written.
	Other(String),
}

/// One cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
	/// Row number, from 1.
	pub row: u32,
	/// The cell's formula as stored, e.g. `=0.5` or `=a1*2`.
	pub formula: String,
	/// The cached value, e.g. `0.5`.
	pub data: String,
}

/// Changes to a Lists & Spreadsheet page.
#[derive(Debug, Clone, PartialEq)]
pub enum ListsEdit {
	/// Stores a cell (replacing the one in the same row).
	SetCell {
		/// Column index.
		column: usize,
		/// The cell.
		cell: Cell,
	},
	/// Empties a cell.
	ClearCell {
		/// Column index.
		column: usize,
		/// Row number, from 1.
		row: u32,
	},
	/// Sets (`Some`, as stored: `='x^2`) or removes the column formula; the column type follows.
	SetColumnFormula {
		/// Column index.
		column: usize,
		/// Formula.
		formula: Option<String>,
	},
	/// Binds the column to a list variable, or unbinds it.
	SetColumnName {
		/// Column index.
		column: usize,
		/// Variable name.
		name: Option<String>,
	},
	/// Inserts `count` empty rows before row `at`, in one column (TI's Insert Cell) or in all (Insert Row). Cells
	/// pushed past row 2500 are lost.
	InsertRows {
		/// Column index, or `None` for every column.
		column: Option<usize>,
		/// First new row, from 1.
		at: u32,
		/// Number of rows.
		count: u32,
	},
	/// Deletes `count` rows from row `at` on, in one column (Delete Cell) or in all (Delete Row); the cells below
	/// move up.
	DeleteRows {
		/// Column index, or `None` for every column.
		column: Option<usize>,
		/// First deleted row, from 1.
		at: u32,
		/// Number of rows.
		count: u32,
	},
	/// Inserts an empty column before column `at`. The page keeps 26 columns, so the last one is dropped.
	InsertColumn {
		/// Column index.
		at: usize,
	},
	/// Deletes column `at`; an empty column is added after `Z`.
	DeleteColumn {
		/// Column index.
		at: usize,
	},
	/// Moves column `from` to index `to` with its name, width and color; the columns between move one place
	/// toward `from` (TI's Move Column).
	MoveColumn {
		/// Column index.
		from: usize,
		/// Its index after the move.
		to: usize,
	},
	/// Replaces a column's cells with values from row 1 on, each stored as its own formula (`=v`); a void item is
	/// the cell `_` / `_`, as TI writes it. A bound column follows its list this way.
	SetColumnValues {
		/// Column index.
		column: usize,
		/// Values as linear text.
		values: Vec<String>,
	},
	/// Sets a column's width in handheld pixels.
	SetColumnWidth {
		/// Column index.
		column: usize,
		/// Width.
		width: u32,
	},
	/// Sets a row's height in handheld pixels.
	SetRowHeight {
		/// Row number, from 1.
		row: u32,
		/// Height.
		height: u32,
	},
	/// Links a cell to the Data & Statistics pane its statistics dialog drew, or removes the link. The cell must
	/// exist; a link stays while the cell's formula does.
	SetLink {
		/// Column index.
		column: usize,
		/// Row number, from 1; 0 for the column's formula (a test's Shade P Value).
		row: u32,
		/// The link.
		link: Option<StatLink>,
	},
	/// Links a cell to a number of the problem, or takes the link off. The cell takes the value of the variable, and
	/// gives it every value that it gets later.
	LinkCell {
		/// Column index.
		column: usize,
		/// Row number, from 1.
		row: u32,
		/// Variable name.
		name: Option<String>,
	},
	/// Table ▸ Switch to Table (`true`) and back: the page shows its function table or its cells; both stay stored.
	ShowTable(bool),
	/// Writes the function table: its settings, widths, typed x and columns.
	SetTable(Box<super::FunctionTable>),
	/// Several edits in order as one change of the page (a computation's results); cells are stored a column at a
	/// time. Its column names are not checked against each other.
	Batch(Vec<ListsEdit>),
}

/// A statistics dialog's link from a cell to the problem's variables that its drawn pane reads (TI's `dnsLink`, run 7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatLink {
	/// TI's name of the command (`normCdf`).
	pub function: String,
	/// The variables that hold the parameters (`zzz_p1`), a Pdf's x value excepted.
	pub symbols: Vec<String>,
	/// Every argument as typed, without spaces.
	pub values: Vec<String>,
	/// The command's place in the Calculator's statistics menu (Normal Pdf 36).
	pub stat_index: u32,
	/// TI's `stat`: a test with Data Input Method Stats, or one whose dialog has no such choice (χ² GOF).
	pub stats: bool,
}

/// The `dnsLink` element of `link`: each name and value after a space, as TI writes them.
fn link_element(ns: &Ns, link: &StatLink) -> Result<Element, Error> {
	if link.symbols.iter().any(|s| !crate::sym::valid_name(s)) {
		return Err(invalid("a link names a variable that is not a name"));
	}
	// TI's command names hold χ² and its F, so they are words, not variable names.
	for v in link.values.iter().chain([&link.function]) {
		check_text(v)?;
		if v.is_empty() || v.chars().any(char::is_whitespace) {
			return Err(invalid(format!("{v:?} is not a word of a link")));
		}
	}
	let spaced = |items: &[String]| items.iter().map(|s| format!(" {s}")).collect::<String>();
	Ok(Element::new(&ns.name("dnsLink"))
		.child_with(ns.text_element("functionName", &link.function))
		.child_with(ns.text_element("symbolNames", &spaced(&link.symbols)))
		.child_with(ns.text_element("paramValues", &spaced(&link.values)))
		.child_with(ns.text_element("numberOfParams", &link.values.len().to_string()))
		.child_with(ns.text_element("statIndex", &link.stat_index.to_string()))
		.child_with(ns.text_element("stat", if link.stats { "1" } else { "0" })))
}

/// Corrects the links of F Pdf and F Cdf that versions up to 1.0.1 wrote: TI's software ends when it opens one.
pub(crate) fn mend_links(e: &mut Element) {
	if e.local_name() == "dnsLink" {
		let text = |e: &Element, local: &str| e.elements().find(|c| c.local_name() == local).map(Element::text);
		let place = match (text(e, "functionName").as_deref(), text(e, "statIndex").as_deref()) {
			(Some("\u{F021}Pdf"), Some("49")) => "44",
			(Some("\u{F021}Cdf"), Some("50")) => "45",
			_ => return,
		};
		let mut parts = e.children.iter_mut().filter_map(Node::as_element_mut);
		if let Some(index) = parts.find(|c| c.local_name() == "statIndex") {
			index.set_text(place);
		}
		return;
	}
	e.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.for_each(mend_links);
}

/// Takes the link of a cell or a column's formula off.
fn unlink(e: &mut Element, ns: &Ns) {
	e.children
		.retain(|c| !c.as_element().is_some_and(|e| ns.is(e, "dnsLink")));
}

/// `new` in place of the cell `old`, with `old`'s variable, and with its link when the formula stays.
fn replaced(ns: &Ns, old: &Node, mut new: Element) -> Element {
	let Some(old) = old.as_element() else {
		return new;
	};
	if let Some((_, name)) = ns.find(old, "globalName") {
		new.children.push(Node::Element(name.clone()));
	}
	if ns.text(old, "formula") == ns.text(&new, "formula")
		&& let Some((_, link)) = ns.find(old, "dnsLink")
	{
		new.children.push(Node::Element(link.clone()));
	}
	new
}

fn read_column(c: &Element, ns: &Ns) -> Column {
	let kind = match c.attr("type").as_deref() {
		Some("cell-column") | None => ColumnKind::Cell,
		Some("formula-column") => ColumnKind::Formula,
		Some(t) => ColumnKind::Other(t.to_owned()),
	};
	let mut linked = BTreeMap::new();
	let mut cells = Vec::new();
	for e in ns.child(c, "cells").iter().flat_map(|cells| ns.children(cells, "cell")) {
		let row = ns.text(e, "rowId").and_then(|r| r.trim().parse().ok()).unwrap_or(0);
		// A row outside TI's 1–2500 stays in the file but not here: `a[]` would list every row up to it.
		if !(1..=MAX_ROWS).contains(&row) {
			continue;
		}
		if let Some(name) = ns.text(e, "globalName").filter(|n| !n.is_empty()) {
			linked.entry(row).or_insert(name);
		}
		cells.push(Cell {
			row,
			formula: ns.text(e, "formula").unwrap_or_default(),
			data: ns.text(e, "data").unwrap_or_default(),
		});
	}
	Column {
		kind,
		name: ns.text(c, "globalName"),
		formula: ns.text(c, "formula"),
		cells,
		linked,
		width: ns
			.text(c, "columnWidth")
			.and_then(|w| w.trim().parse().ok())
			.unwrap_or(DEFAULT_WIDTH),
	}
}

/// Column colours follow their columns: `tb:color/tb:columns` holds two hex digits a column, A to Z.
// ponytail: tb:color/tb:cells (per-cell colours) is not decoded, so it stays as it is.
fn shift_column_colors(w: &mut Element, ns: &Ns, at: usize, insert: bool) {
	let Some(path) = ns
		.find(w, "color")
		.and_then(|(i, c)| Some([i, ns.find(c, "columns")?.0]))
	else {
		return;
	};
	let Some(colors) = w.element_mut(&path) else { return };
	let mut hex = colors.text();
	if hex.len() != 2 * COLUMNS || !hex.bytes().all(|b| b.is_ascii_hexdigit()) || at >= COLUMNS {
		return;
	}
	if insert {
		hex.insert_str(2 * at, "00");
		hex.truncate(2 * COLUMNS);
	} else {
		hex.replace_range(2 * at..2 * at + 2, "");
		hex.push_str("00");
	}
	colors.set_text(&hex);
}

/// The color of column `from` moves to `to`, as [`ListsEdit::MoveColumn`] moves the column.
fn move_column_color(w: &mut Element, ns: &Ns, from: usize, to: usize) {
	let Some(path) = ns
		.find(w, "color")
		.and_then(|(i, c)| Some([i, ns.find(c, "columns")?.0]))
	else {
		return;
	};
	let Some(colors) = w.element_mut(&path) else { return };
	let mut hex = colors.text();
	if hex.len() != 2 * COLUMNS || !hex.bytes().all(|b| b.is_ascii_hexdigit()) || from.max(to) >= COLUMNS {
		return;
	}
	let pair: String = hex.drain(2 * from..2 * from + 2).collect();
	hex.insert_str(2 * to, &pair);
	colors.set_text(&hex);
}

/// An empty cell column as TI writes it.
fn empty_column(ns: &Ns) -> Element {
	width_fields(Element::new(&ns.name("column")).attr_with("type", "cell-column"), ns)
		.child_with(Element::new(&ns.name("cells")))
}

/// TI's width fields at the default width, then `columnFlags` 0: native = width + 2, characters = (width − 4) / 8.
fn width_fields(column: Element, ns: &Ns) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	column
		.child_with(t("columnWidthNative", &(DEFAULT_WIDTH + 2).to_string()))
		.child_with(t("columnWidth", &DEFAULT_WIDTH.to_string()))
		.child_with(t("columnCharWidth", &char_width(DEFAULT_WIDTH)))
		.child_with(t("columnFlags", "0"))
}

fn char_width(width: u32) -> String {
	format!("{:.6}", (f64::from(width) - 4.0) / 8.0)
}

fn columns_path(w: &Element, ns: &Ns) -> Option<[usize; 2]> {
	let (t, table) = ns.find(w, "table")?;
	let (c, _) = ns.find(table, "columns")?;
	Some([t, c])
}

pub(crate) fn read(w: &Element, ns: &Ns) -> Spreadsheet {
	let columns = columns_path(w, ns)
		.and_then(|p| w.element(&p))
		.map(|cols| ns.children(cols, "column").map(|c| read_column(c, ns)).collect())
		.unwrap_or_default();
	Spreadsheet {
		columns,
		heights: heights(w, ns),
	}
}

/// The rows of `tb:rowHeights` and their heights, within what [`ListsEdit::SetRowHeight`] stores.
fn heights(w: &Element, ns: &Ns) -> BTreeMap<u32, u32> {
	let rows = ns.child(w, "table").and_then(|t| ns.child(t, "rowHeights"));
	let number = |e: &Element, k: &str| ns.text(e, k).and_then(|t| t.trim().parse::<u32>().ok());
	rows.into_iter()
		.flat_map(|h| ns.children(h, "rowHeight"))
		.filter_map(|e| Some((number(e, "id")?, number(e, "height")?)))
		.filter(|(row, _)| (1..=MAX_ROWS).contains(row))
		.map(|(row, height)| (row, height.clamp(DEFAULT_HEIGHT, MAX_HEIGHT)))
		.collect()
}

/// Writes `tb:rowHeights`, first in `tb:table` as TI does.
fn set_heights(w: &mut Element, ns: &Ns, heights: &BTreeMap<u32, u32>) -> Result<(), Error> {
	let table = ns.find(w, "table").map(|(i, _)| i);
	let table = table.and_then(|i| w.children[i].as_element_mut());
	let table = table.ok_or_else(|| structure("Lists & Spreadsheet page without tb:table"))?;
	let mut rows = Element::new(&ns.name("rowHeights"));
	for (row, height) in heights.iter().filter(|(_, h)| **h != DEFAULT_HEIGHT) {
		rows = rows.child_with(
			Element::new(&ns.name("rowHeight"))
				.child_with(ns.text_element("id", &row.to_string()))
				.child_with(ns.text_element("height", &height.to_string())),
		);
	}
	match ns.find(table, "rowHeights").map(|(i, _)| i) {
		Some(i) => table.children[i] = Node::Element(rows),
		None => table.children.insert(0, Node::Element(rows)),
	}
	Ok(())
}

pub(crate) fn new_widget(w: Element, ns: &Ns, guid: &str) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let mut columns = Element::new(&ns.name("columns"));
	for _ in 0..COLUMNS {
		columns = columns.child_with(empty_column(ns));
	}
	let ft = Ns::fixed(ns.prefix(), "urn:TI.FunctionTable");
	let f = |local: &str, text: &str| ft.text_element(local, text);
	// The function table's columns as TI 6.3 writes them on a new page.
	let ft_column = |ty: &str, native: &str, nv: &str| {
		let c = width_fields(Element::new(&ft.name("column")).attr_with("type", ty), &ft);
		let mut c = c.child_with(f("nvColumnWidth", nv));
		if let Some(Node::Element(e)) = c.children.first_mut() {
			e.set_text(native);
		}
		c
	};
	let function_table = Element::new(&ns.name("functiontable"))
		.attr_with(&format!("xmlns:{}", ns.prefix()), "urn:TI.FunctionTable")
		.child_with(f("defaultColumnWidth", &(DEFAULT_WIDTH + 2).to_string()))
		.child_with(f("defaultIndependantStartValue", "0.0"))
		.child_with(f("defaultIndependantStepValue", "1.0"))
		.child_with(f("defaultIndependantAutoModeValue", "1"))
		.child_with(f("defaultDependantAutoModeValue", "1"))
		.child_with(
			Element::new(&ft.name("table")).child_with(
				Element::new(&ft.name("columns"))
					.child_with(
						ft_column("function table independant column", "70", "45").child_with(f("autoSize", "1")),
					)
					.child_with(ft_column("function table dependant column", "234", "0")),
			),
		);
	w.child_with(t("mFlags", "1024"))
		.child_with(t("value", "2"))
		.child_with(t("cry", "0"))
		.child_with(t("legal", "none"))
		.child_with(t("schk", "false"))
		.child_with(t("guid", guid))
		.child_with(t("showingLnS", "1"))
		.child_with(
			Element::new(&ns.name("table"))
				.child_with(Element::new(&ns.name("rowHeights")))
				.child_with(columns),
		)
		.child_with(
			Element::new(&ns.name("color"))
				.attr_with("version", "2.0")
				.child_with(t("columns", &"0".repeat(2 * COLUMNS))),
		)
		.child_with(function_table)
}

/// The child index of column `index` in `tb:columns`.
fn column_at(cols: &Element, ns: &Ns, index: usize) -> Result<usize, Error> {
	cols.indexed_elements()
		.filter(|(_, c)| ns.is(c, "column"))
		.nth(index)
		.map(|(i, _)| i)
		.ok_or_else(|| invalid(format!("no column {index}")))
}

fn columns_mut<'w>(w: &'w mut Element, ns: &Ns) -> Result<&'w mut Element, Error> {
	let path = columns_path(w, ns).ok_or_else(|| structure("Lists & Spreadsheet page without tb:table/tb:columns"))?;
	w.element_mut(&path).ok_or_else(|| structure("tb:columns"))
}

fn cell_element(ns: &Ns, cell: &Cell) -> Result<Element, Error> {
	if cell.row == 0 || cell.row > MAX_ROWS {
		return Err(invalid(format!("row {} is outside 1–{MAX_ROWS}", cell.row)));
	}
	check_text(&cell.formula)?;
	check_text(&cell.data)?;
	Ok(Element::new(&ns.name("cell"))
		.child_with(ns.text_element("rowId", &cell.row.to_string()))
		.child_with(ns.text_element("formula", &cell.formula))
		.child_with(ns.text_element("data", &cell.data)))
}

/// Stores cells (`None` clears the row) where [`ListsEdit::SetCell`] and [`ListsEdit::ClearCell`] one by one would,
/// in one pass over each column.
fn set_cells(w: &mut Element, ns: &Ns, by_column: BTreeMap<usize, Vec<(u32, Option<Cell>)>>) -> Result<(), Error> {
	for (column, mut new) in by_column {
		// The last edit of a row wins.
		new.reverse();
		new.sort_by_key(|c| c.0);
		new.dedup_by_key(|c| c.0);
		let cols = columns_mut(w, ns)?;
		let i = column_at(cols, ns, column)?;
		let Some(col) = cols.children[i].as_element_mut() else {
			unreachable!("found as element")
		};
		let cells = cells_mut(col, ns);
		cells.self_closing = false;
		let rows = rows_of(cells, ns);
		let mut first = HashMap::new();
		for &(k, r) in rows.iter().rev() {
			first.insert(r, k);
		}
		let (mut add, mut gone) = (Vec::new(), HashSet::new());
		for (row, c) in new {
			match (first.get(&row), c) {
				(Some(&k), Some(c)) => {
					cells.children[k] = Node::Element(replaced(ns, &cells.children[k], cell_element(ns, &c)?));
				}
				(Some(&k), None) => {
					gone.insert(k);
				}
				(None, Some(c)) => add.push((row, cell_element(ns, &c)?)),
				(None, None) => {}
			}
		}
		if add.is_empty() && gone.is_empty() {
			continue;
		}
		// A new cell goes before the first cell of a later row, else after the last cell.
		let row_at: HashMap<usize, u32> = rows.iter().copied().collect();
		let end = rows.last().map_or(cells.children.len(), |(k, _)| k + 1);
		let mut add = add.into_iter().peekable();
		for (k, node) in std::mem::take(&mut cells.children).into_iter().enumerate() {
			let before = row_at.get(&k).copied().unwrap_or(0);
			while let Some((_, e)) = add.next_if(|(r, _)| k == end || *r < before) {
				cells.children.push(Node::Element(e));
			}
			if !gone.contains(&k) {
				cells.children.push(node);
			}
		}
		cells.children.extend(add.map(|(_, e)| Node::Element(e)));
	}
	Ok(())
}

pub(crate) fn apply(w: &mut Element, ns: &Ns, edit: ListsEdit) -> Result<(), Error> {
	if let ListsEdit::Batch(edits) = edit {
		// A SetCell or ClearCell scans its whole column, so cells wait and go in a column at a time.
		let mut cells: BTreeMap<usize, Vec<(u32, Option<Cell>)>> = BTreeMap::new();
		for e in edits {
			match e {
				ListsEdit::SetCell { column, cell } => cells.entry(column).or_default().push((cell.row, Some(cell))),
				ListsEdit::ClearCell { column, row } => cells.entry(column).or_default().push((row, None)),
				e => {
					set_cells(w, ns, std::mem::take(&mut cells))?;
					apply(w, ns, e)?;
				}
			}
		}
		return set_cells(w, ns, cells);
	}
	match edit {
		ListsEdit::ShowTable(table) => return super::functable::show_table(w, ns, table),
		ListsEdit::SetTable(t) => return super::functable::set_table(w, &t),
		ListsEdit::SetRowHeight { row, height } => {
			if !(1..=MAX_ROWS).contains(&row) || !(DEFAULT_HEIGHT..=MAX_HEIGHT).contains(&height) {
				return Err(invalid(format!("row {row} cannot be {height} high")));
			}
			let mut all = heights(w, ns);
			all.insert(row, height);
			return set_heights(w, ns, &all);
		}
		_ => {}
	}
	let cols = columns_mut(w, ns)?;
	let at_of = |cols: &Element, index: usize| column_at(cols, ns, index);
	let index = match &edit {
		ListsEdit::SetCell { column, .. }
		| ListsEdit::ClearCell { column, .. }
		| ListsEdit::SetColumnFormula { column, .. }
		| ListsEdit::SetColumnName { column, .. }
		| ListsEdit::SetColumnValues { column, .. }
		| ListsEdit::SetColumnWidth { column, .. }
		| ListsEdit::LinkCell { column, .. }
		| ListsEdit::SetLink { column, .. } => *column,
		ListsEdit::InsertRows { column, at, count } | ListsEdit::DeleteRows { column, at, count } => {
			if *at == 0 || *at > MAX_ROWS || *count == 0 {
				return Err(invalid(format!("rows {at}+{count} are outside 1–{MAX_ROWS}")));
			}
			let insert = matches!(edit, ListsEdit::InsertRows { .. });
			let targets: Vec<usize> = match column {
				Some(c) => vec![at_of(cols, *c)?],
				None => cols
					.indexed_elements()
					.filter(|(_, c)| ns.is(c, "column"))
					.map(|(i, _)| i)
					.collect(),
			};
			for i in targets {
				if let Some(col) = cols.children[i].as_element_mut() {
					shift_rows(cells_mut(col, ns), ns, *at, *count, insert);
				}
			}
			// Whole rows keep their heights as they move.
			let old = heights(w, ns);
			if column.is_none() && !old.is_empty() {
				let end = at.saturating_add(*count);
				let moved = old.into_iter().filter_map(|(row, h)| match row {
					r if r < *at => Some((r, h)),
					r if insert => Some((r.saturating_add(*count), h)).filter(|(r, _)| *r <= MAX_ROWS),
					r => (r >= end).then(|| (r - count, h)),
				});
				set_heights(w, ns, &moved.collect())?;
			}
			return Ok(());
		}
		ListsEdit::Batch(_) | ListsEdit::ShowTable(_) | ListsEdit::SetTable(_) | ListsEdit::SetRowHeight { .. } => {
			unreachable!("handled above")
		}
		ListsEdit::InsertColumn { at } | ListsEdit::DeleteColumn { at } => {
			let i = at_of(cols, *at)?;
			// A page from another tool may store fewer than 26 columns: then no column drops off the end.
			let last = at_of(cols, COLUMNS - 1).ok();
			let insert = matches!(edit, ListsEdit::InsertColumn { .. });
			if insert {
				if let Some(last) = last {
					cols.children.remove(last);
				}
				cols.children.insert(i, Node::Element(empty_column(ns)));
			} else {
				cols.children.remove(i);
				if let Some(last) = last {
					cols.children.insert(last, Node::Element(empty_column(ns)));
				}
			}
			shift_column_colors(w, ns, *at, insert);
			return Ok(());
		}
		ListsEdit::MoveColumn { from, to } => {
			let (i, j) = (at_of(cols, *from)?, at_of(cols, *to)?);
			let column = cols.children.remove(i);
			cols.children.insert(j, column);
			move_column_color(w, ns, *from, *to);
			return Ok(());
		}
	};
	let at = at_of(cols, index)?;
	let Some(col) = cols.children[at].as_element_mut() else {
		unreachable!("found as element")
	};
	match edit {
		ListsEdit::SetCell { cell, .. } => {
			let e = cell_element(ns, &cell)?;
			let cells = cells_mut(col, ns);
			let rows = rows_of(cells, ns);
			// A column out of row order (a foreign file) gets no second cell at a row.
			let same = rows.iter().find(|(_, r)| *r == cell.row);
			match same.or_else(|| rows.iter().find(|(_, r)| *r > cell.row)) {
				Some(&(i, r)) if r == cell.row => {
					cells.children[i] = Node::Element(replaced(ns, &cells.children[i], e))
				}
				Some(&(i, _)) => cells.children.insert(i, Node::Element(e)),
				None => {
					let i = rows.last().map_or(cells.children.len(), |(i, _)| i + 1);
					cells.children.insert(i, Node::Element(e));
				}
			}
			cells.self_closing = false;
		}
		ListsEdit::ClearCell { row, .. } => {
			let cells = cells_mut(col, ns);
			if let Some((i, _)) = rows_of(cells, ns).into_iter().find(|(_, r)| *r == row) {
				cells.children.remove(i);
			}
		}
		ListsEdit::SetLink { row, link, .. } => {
			let new = link.as_ref().map(|l| link_element(ns, l)).transpose()?;
			if row == 0 {
				unlink(col, ns);
				let Some((at, _)) = ns.find(col, "formula") else {
					return Err(invalid("a column without a formula has nothing to link"));
				};
				// TI writes it before the formula.
				if let Some(new) = new {
					col.children.insert(at, Node::Element(new));
				}
				return Ok(());
			}
			let cells = cells_mut(col, ns);
			let Some((i, _)) = rows_of(cells, ns).into_iter().find(|(_, r)| *r == row) else {
				return Err(invalid(format!("no cell at row {row} to link")));
			};
			let Some(cell) = cells.children[i].as_element_mut() else {
				unreachable!("found as element")
			};
			unlink(cell, ns);
			if let Some(new) = new {
				// TI writes it after the value.
				let at = ns.find(cell, "data").map_or(cell.children.len(), |(k, _)| k + 1);
				cell.children.insert(at, Node::Element(new));
			}
		}
		ListsEdit::LinkCell { row, name, .. } => {
			let cells = cells_mut(col, ns);
			let at = rows_of(cells, ns).into_iter().find(|(_, r)| *r == row);
			let Some(cell) = at.and_then(|(i, _)| cells.children[i].as_element_mut()) else {
				return Err(invalid(format!("no cell at row {row} to link")));
			};
			match name {
				// TI writes it after the value.
				Some(n) if crate::sym::valid_name(&n) => {
					set_child_text(cell, ns, "globalName", &n, &["rowId", "formula", "data"]);
				}
				Some(n) => return Err(invalid(format!("{n:?} is not a valid variable name"))),
				None => {
					if let Some((i, _)) = ns.find(cell, "globalName") {
						cell.children.remove(i);
					}
				}
			}
		}
		ListsEdit::SetColumnFormula { formula, .. } => match formula {
			Some(f) => {
				check_text(&f)?;
				// A link belongs to its command.
				if ns.text(col, "formula").as_ref() != Some(&f) {
					unlink(col, ns);
				}
				// Data Capture's column has its own type, with a space (TI run 6).
				let capture = f
					.trim_start_matches('=')
					.trim_start()
					.to_lowercase()
					.starts_with("capture(");
				col.set_attr("type", if capture { "capture column" } else { "formula-column" });
				let after = [
					"globalName",
					"columnWidthNative",
					"columnWidth",
					"columnCharWidth",
					"columnFlags",
				];
				set_child_text(col, ns, "formula", &f, &after);
			}
			None => {
				col.set_attr("type", "cell-column");
				unlink(col, ns);
				if let Some((i, _)) = ns.find(col, "formula") {
					col.children.remove(i);
				}
			}
		},
		ListsEdit::SetColumnName { name, .. } => match name {
			Some(n) => {
				if !crate::sym::valid_name(&n) {
					return Err(invalid(format!("{n:?} is not a valid list name")));
				}
				set_child_text(col, ns, "globalName", &n, &[]);
			}
			None => {
				if let Some((i, _)) = ns.find(col, "globalName") {
					col.children.remove(i);
				}
			}
		},
		ListsEdit::SetColumnValues { values, .. } => {
			if values.len() > MAX_ROWS as usize {
				return Err(invalid(format!("{} values do not fit {MAX_ROWS} rows", values.len())));
			}
			let cells = cells_mut(col, ns);
			cells
				.children
				.retain(|c| !c.as_element().is_some_and(|e| ns.is(e, "cell")));
			for (row, v) in (1..).zip(values) {
				let v = v.trim();
				if v.is_empty() {
					continue;
				}
				check_text(v)?;
				let formula = if v == "_" { v.to_owned() } else { format!("={v}") };
				cells.children.push(Node::Element(
					Element::new(&ns.name("cell"))
						.child_with(ns.text_element("rowId", &row.to_string()))
						.child_with(ns.text_element("formula", &formula))
						.child_with(ns.text_element("data", v)),
				));
			}
			cells.self_closing = false;
		}
		ListsEdit::SetColumnWidth { width, .. } => {
			if !(1..=MAX_WIDTH).contains(&width) {
				return Err(invalid(format!("column width {width} is outside 1–{MAX_WIDTH}")));
			}
			// TI keeps the three in step: native = width + 2, characters = (width − 4) / 8.
			let after = ["globalName"];
			if ns.find(col, "columnWidthNative").is_some() {
				set_child_text(col, ns, "columnWidthNative", &(width + 2).to_string(), &after);
			}
			set_child_text(
				col,
				ns,
				"columnWidth",
				&width.to_string(),
				&["globalName", "columnWidthNative"],
			);
			if ns.find(col, "columnCharWidth").is_some() {
				set_child_text(col, ns, "columnCharWidth", &char_width(width), &after);
			}
		}
		ListsEdit::InsertRows { .. }
		| ListsEdit::DeleteRows { .. }
		| ListsEdit::InsertColumn { .. }
		| ListsEdit::DeleteColumn { .. }
		| ListsEdit::MoveColumn { .. }
		| ListsEdit::ShowTable(_)
		| ListsEdit::SetTable(_)
		| ListsEdit::SetRowHeight { .. }
		| ListsEdit::Batch(_) => unreachable!("handled above"),
	}
	Ok(())
}

/// Widest column TI's Resize allows, in handheld pixels **\[inferred\]**.
pub const MAX_WIDTH: u32 = 320;

/// TI's message when a second column of a page is named after the same list.
pub const LINKED_TWICE: &str = "Cannot link to same list/variable twice";

/// Moves the cells at and below `at` down by `count` rows (dropping those past the last row), or deletes rows
/// `at..at + count` and moves the rest up.
fn shift_rows(cells: &mut Element, ns: &Ns, at: u32, count: u32, insert: bool) {
	let end = at.saturating_add(count);
	let mut i = 0;
	while i < cells.children.len() {
		let row = match cells.children[i].as_element() {
			Some(c) if ns.is(c, "cell") => ns.text(c, "rowId").and_then(|r| r.trim().parse::<u32>().ok()),
			_ => None,
		};
		let new = match row {
			Some(r) if r < at => None,
			Some(r) if insert => Some(r.saturating_add(count)),
			Some(r) if r < end => {
				cells.children.remove(i);
				continue;
			}
			Some(r) => Some(r - count),
			None => None,
		};
		match new {
			Some(r) if r > MAX_ROWS => {
				cells.children.remove(i);
				continue;
			}
			Some(r) => {
				if let Some(id) = cells.children[i].as_element_mut().and_then(|c| {
					ns.find(c, "rowId")
						.map(|(k, _)| k)
						.and_then(|k| c.children[k].as_element_mut())
				}) {
					id.set_text(&r.to_string());
				}
			}
			None => {}
		}
		i += 1;
	}
}

/// The column's `tb:cells`, created when missing.
fn cells_mut<'c>(col: &'c mut Element, ns: &Ns) -> &'c mut Element {
	let i = match ns.find(col, "cells") {
		Some((i, _)) => i,
		None => {
			col.self_closing = false;
			col.children.push(Node::Element(Element::new(&ns.name("cells"))));
			col.children.len() - 1
		}
	};
	col.children[i].as_element_mut().expect("cells is an element")
}

/// (child index, row) of each cell.
fn rows_of(cells: &Element, ns: &Ns) -> Vec<(usize, u32)> {
	cells
		.indexed_elements()
		.filter(|(_, c)| ns.is(c, "cell"))
		.map(|(i, c)| (i, ns.text(c, "rowId").and_then(|r| r.trim().parse().ok()).unwrap_or(0)))
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn rows_outside_tis_range_are_not_read() {
		let ns = Ns::fixed("tb", "urn:tabulator");
		let w = new_widget(Element::new("wdgt").attr_with("xmlns:tb", "urn:tabulator"), &ns, "G");
		let cell = |row: &str| {
			format!("<tb:cell><tb:rowId>{row}</tb:rowId><tb:formula>1</tb:formula><tb:data>1</tb:data></tb:cell>")
		};
		let cells = format!("<tb:cells>{}{}{}</tb:cells>", cell("4000000000"), cell("0"), cell("2"));
		let xml = w.to_xml().replacen("<tb:cells></tb:cells>", &cells, 1);
		let w = crate::xml::parse(&xml).unwrap().root;
		let rows: Vec<u32> = read(&w, &ns).columns[0].cells.iter().map(|c| c.row).collect();
		assert_eq!(rows, [2]);
	}

	/// TI run 7: Normal Cdf 0 to 1 with Shade area on A1 links the cell after its value. The link stays while the
	/// cell's formula does, in a batch too.
	#[test]
	fn switch_to_table_keeps_the_cells_as_ti_does() {
		let ns = Ns::fixed("tb", "urn:tabulator");
		let wdgt = Element::new("wdgt")
			.attr_with("xmlns:tb", "urn:tabulator")
			.attr_with("type", "tabulator");
		let mut w = new_widget(wdgt, &ns, "G");
		let cell = Cell {
			row: 1,
			formula: "5".into(),
			data: "5".into(),
		};
		apply(&mut w, &ns, ListsEdit::SetCell { column: 0, cell }).unwrap();
		assert!(super::super::function_table(&w).is_none());
		apply(&mut w, &ns, ListsEdit::ShowTable(true)).unwrap();
		let t = super::super::function_table(&w).unwrap();
		assert!(t.columns.is_empty());
		assert_eq!((t.start, t.step), (0.0, 1.0));
		let with = |c: super::super::TableColumn| {
			ListsEdit::SetTable(Box::new(super::super::FunctionTable {
				columns: vec![c],
				..Default::default()
			}))
		};
		let f1 = super::super::TableColumn::new("f1", "x", "x*x", 1);
		apply(&mut w, &ns, with(f1.clone())).unwrap();
		assert_eq!(super::super::function_table(&w).unwrap().columns, vec![f1.clone()]);
		// TI run 9: the chosen column, then an empty one.
		let xml = w.to_xml();
		assert!(xml.contains("<tb:formula>f1(x):=x*x</tb:formula>"), "{xml}");
		assert_eq!(xml.matches("function table dependant column").count(), 2);
		let bad = super::super::TableColumn {
			name: "1f".into(),
			..f1
		};
		assert!(apply(&mut w, &ns, with(bad)).is_err());
		apply(&mut w, &ns, ListsEdit::ShowTable(false)).unwrap();
		assert!(super::super::function_table(&w).is_none());
		assert_eq!(read(&w, &ns).columns[0].cells[0].data, "5");
	}

	#[test]
	fn row_heights_are_stored_as_ti_stores_them() {
		let ns = Ns::fixed("tb", "urn:tabulator");
		let mut w = new_widget(Element::new("wdgt").attr_with("xmlns:tb", "urn:tabulator"), &ns, "G");
		let set = |row, height| ListsEdit::SetRowHeight { row, height };
		apply(&mut w, &ns, set(2, 108)).unwrap();
		let ti = "<tb:table><tb:rowHeights><tb:rowHeight><tb:id>2</tb:id><tb:height>108</tb:height></tb:rowHeight>\
		          </tb:rowHeights><tb:columns>";
		assert!(w.to_xml().contains(ti), "{}", w.to_xml());
		let rows = |insert: bool, column, at| match insert {
			true => ListsEdit::InsertRows { column, at, count: 1 },
			false => ListsEdit::DeleteRows { column, at, count: 1 },
		};
		let all = |w: &Element| read(w, &ns).heights.into_iter().collect::<Vec<_>>();
		for (edit, want) in [
			(rows(true, None, 1), vec![(3, 108)]),
			(rows(true, Some(0), 1), vec![(3, 108)]),
			(rows(false, None, 1), vec![(2, 108)]),
			(rows(false, None, 2), vec![]),
			(set(9, 54), vec![(9, 54)]),
			(set(9, DEFAULT_HEIGHT), vec![]),
		] {
			apply(&mut w, &ns, edit.clone()).unwrap();
			assert_eq!(all(&w), want, "{edit:?}");
		}
		for (row, height) in [(0, 54), (2501, 54), (1, 26), (1, 9999)] {
			assert!(apply(&mut w, &ns, set(row, height)).is_err());
		}
	}

	#[test]
	fn a_drawn_cell_is_linked_as_ti_links_it() {
		let ns = Ns::fixed("tb", "urn:tabulator");
		let mut w = new_widget(Element::new("wdgt").attr_with("xmlns:tb", "urn:tabulator"), &ns, "G");
		let set = |formula: &str, data: &str| ListsEdit::SetCell {
			column: 0,
			cell: Cell {
				row: 1,
				formula: formula.into(),
				data: data.into(),
			},
		};
		let words = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
		let link = |values: &str| ListsEdit::SetLink {
			column: 0,
			row: 1,
			link: Some(StatLink {
				function: "normCdf".into(),
				symbols: words("zzz_p1 zzz_p2 zzz_p3 zzz_p4"),
				values: words(values),
				stat_index: 37,
				stats: false,
			}),
		};
		assert!(apply(&mut w, &ns, link("0 1 0 1")).is_err());
		apply(&mut w, &ns, set("=normcdf(0,1,0,1)", "0.34134473991206")).unwrap();
		apply(&mut w, &ns, link("0 1 0 1")).unwrap();
		let ti = "<tb:cell><tb:rowId>1</tb:rowId><tb:formula>=normcdf(0,1,0,1)</tb:formula><tb:data>0.34134473991206</tb:data><tb:dnsLink><tb:functionName>normCdf</tb:functionName><tb:symbolNames> zzz_p1 zzz_p2 zzz_p3 zzz_p4</tb:symbolNames><tb:paramValues> 0 1 0 1</tb:paramValues><tb:numberOfParams>4</tb:numberOfParams><tb:statIndex>37</tb:statIndex><tb:stat>0</tb:stat></tb:dnsLink></tb:cell>";
		assert!(w.to_xml().contains(ti), "{}", w.to_xml());
		apply(&mut w, &ns, ListsEdit::Batch(vec![set("=normcdf(0,1,0,1)", "0.341")])).unwrap();
		assert!(w.to_xml().contains("0.341</tb:data><tb:dnsLink>"));
		apply(&mut w, &ns, set("=1", "1")).unwrap();
		assert!(!w.to_xml().contains("dnsLink"));
		// A value with a space, an empty one or a variable that is not a name changes nothing.
		let before = w.to_xml();
		let odd = |symbols: &str, value: &str| ListsEdit::SetLink {
			column: 0,
			row: 1,
			link: Some(StatLink {
				function: "normCdf".into(),
				symbols: words(symbols),
				values: vec![value.into()],
				stat_index: 37,
				stats: false,
			}),
		};
		for (symbols, value) in [("zzz_p1", "1 +2"), ("zzz_p1", ""), ("1x", "1")] {
			assert!(apply(&mut w, &ns, odd(symbols, value)).is_err(), "{symbols} {value}");
		}
		assert_eq!(w.to_xml(), before);
	}

	/// A batch stores what its edits one by one store, also in a foreign column out of row order, and a full page
	/// of cells in one pass.
	#[test]
	fn batch_is_its_edits_in_one_pass() {
		let ns = Ns::fixed("tb", "urn:tabulator");
		let new = new_widget(Element::new("wdgt").attr_with("xmlns:tb", "urn:tabulator"), &ns, "G");
		let cell = |row: &str| {
			format!("<tb:cell><tb:rowId>{row}</tb:rowId><tb:formula>=1</tb:formula><tb:data>1</tb:data></tb:cell>")
		};
		let cells = format!(
			"<tb:cells>{} {}{}{} </tb:cells>",
			cell("5"),
			cell("2"),
			cell("9"),
			cell("2")
		);
		let xml = new.to_xml().replacen("<tb:cells></tb:cells>", &cells, 1);
		let foreign = crate::xml::parse(&xml).unwrap().root;
		let set = |column, row, v: &str| ListsEdit::SetCell {
			column,
			cell: Cell {
				row,
				formula: format!("={v}"),
				data: v.to_owned(),
			},
		};
		let edits = vec![
			set(0, 3, "a"),
			set(1, 7, "b"),
			set(0, 2, "c"),
			set(0, 12, "d"),
			set(0, 1, "e"),
			set(0, 3, "f"),
			ListsEdit::ClearCell { column: 0, row: 5 },
			set(0, 6, "g"),
			set(1, 4, "x"),
			ListsEdit::ClearCell { column: 1, row: 4 },
			ListsEdit::ClearCell { column: 1, row: 8 },
			ListsEdit::InsertRows {
				column: None,
				at: 1,
				count: 1,
			},
			set(1, 1, "h"),
		];
		let (mut one, mut batch) = (foreign.clone(), foreign);
		for e in edits.clone() {
			apply(&mut one, &ns, e).unwrap();
		}
		apply(&mut batch, &ns, ListsEdit::Batch(edits)).unwrap();
		assert_eq!(batch.to_xml(), one.to_xml());
		let mut full = new;
		let all = (0..COLUMNS).flat_map(|c| (1..=MAX_ROWS).rev().map(move |r| set(c, r, "=a1")));
		let t = nspire_test::CpuInstant::now();
		apply(&mut full, &ns, ListsEdit::Batch(all.collect())).unwrap();
		assert!(t.elapsed() < std::time::Duration::from_secs(10), "{:?}", t.elapsed());
		let sheet = read(&full, &ns);
		assert!(
			sheet
				.columns
				.iter()
				.all(|c| c.cells.len() == MAX_ROWS as usize && c.cells[0].row == 1)
		);
		// Clear Data over the whole page: one pass a column too.
		let all = (0..COLUMNS).flat_map(|column| (1..=MAX_ROWS).map(move |row| ListsEdit::ClearCell { column, row }));
		let t = nspire_test::CpuInstant::now();
		apply(&mut full, &ns, ListsEdit::Batch(all.collect())).unwrap();
		assert!(t.elapsed() < std::time::Duration::from_secs(10), "{:?}", t.elapsed());
		assert!(read(&full, &ns).columns.iter().all(|c| c.cells.is_empty()));
		assert!(apply(&mut full, &ns, ListsEdit::Batch(vec![set(0, 0, "x")])).is_err());
	}

	#[test]
	fn cells_columns_and_letters() {
		let ns = Ns::fixed("tb", "urn:tabulator");
		let mut w = new_widget(Element::new("wdgt").attr_with("xmlns:tb", "urn:tabulator"), &ns, "G");
		let w2 = crate::xml::parse(&w.to_xml()).unwrap().root;
		assert!(
			Ns::of(&w2, "urn:tabulator")
				.unwrap()
				.child(&w2, "functiontable")
				.is_none()
		);
		assert_eq!(read(&w, &ns).columns.len(), 26);
		// TI 6.3's new page, as it saved one.
		let xml = w.to_xml();
		let column = "<tb:column type=\"cell-column\"><tb:columnWidthNative>70</tb:columnWidthNative><tb:columnWidth>68\
		              </tb:columnWidth><tb:columnCharWidth>8.000000</tb:columnCharWidth><tb:columnFlags>0</tb:columnFlags>\
		              <tb:cells></tb:cells></tb:column>";
		assert_eq!(xml.matches(column).count(), COLUMNS, "{xml}");
		let table = "<tb:defaultColumnWidth>70</tb:defaultColumnWidth><tb:defaultIndependantStartValue>0.0\
		             </tb:defaultIndependantStartValue><tb:defaultIndependantStepValue>1.0</tb:defaultIndependantStepValue>\
		             <tb:defaultIndependantAutoModeValue>1</tb:defaultIndependantAutoModeValue>\
		             <tb:defaultDependantAutoModeValue>1</tb:defaultDependantAutoModeValue><tb:table><tb:columns>\
		             <tb:column type=\"function table independant column\"><tb:columnWidthNative>70</tb:columnWidthNative>\
		             <tb:columnWidth>68</tb:columnWidth><tb:columnCharWidth>8.000000</tb:columnCharWidth><tb:columnFlags>0\
		             </tb:columnFlags><tb:nvColumnWidth>45</tb:nvColumnWidth><tb:autoSize>1</tb:autoSize></tb:column>\
		             <tb:column type=\"function table dependant column\"><tb:columnWidthNative>234</tb:columnWidthNative>\
		             <tb:columnWidth>68</tb:columnWidth><tb:columnCharWidth>8.000000</tb:columnCharWidth><tb:columnFlags>0\
		             </tb:columnFlags><tb:nvColumnWidth>0</tb:nvColumnWidth></tb:column></tb:columns></tb:table>";
		assert!(xml.contains(table), "{xml}");
		let cell = |row: u32, v: &str| Cell {
			row,
			formula: format!("={v}"),
			data: v.to_owned(),
		};
		for (row, v) in [(3, "3"), (1, "1"), (2, "2"), (2, "22")] {
			apply(
				&mut w,
				&ns,
				ListsEdit::SetCell {
					column: 1,
					cell: cell(row, v),
				},
			)
			.unwrap();
		}
		apply(&mut w, &ns, ListsEdit::ClearCell { column: 1, row: 3 }).unwrap();
		apply(
			&mut w,
			&ns,
			ListsEdit::SetColumnName {
				column: 1,
				name: Some("xs".into()),
			},
		)
		.unwrap();
		apply(
			&mut w,
			&ns,
			ListsEdit::SetColumnFormula {
				column: 2,
				formula: Some("='xs^2".into()),
			},
		)
		.unwrap();
		let s = read(&w, &ns);
		assert_eq!(s.columns[1].cells, [cell(1, "1"), cell(2, "22")]);
		assert_eq!(s.columns[1].name.as_deref(), Some("xs"));
		assert_eq!(
			(&s.columns[2].kind, s.columns[2].formula.as_deref()),
			(&ColumnKind::Formula, Some("='xs^2"))
		);
		assert!(
			w.to_xml()
				.contains("<tb:formula>=&apos;xs^2</tb:formula><tb:cells></tb:cells>")
		);
		// Data Capture: TI's column type and stored form (TI run 6).
		let capture = ListsEdit::SetColumnFormula {
			column: 3,
			formula: Some("=capture('v,1)".into()),
		};
		apply(&mut w, &ns, capture).unwrap();
		assert_eq!(
			read(&w, &ns).columns[3].kind,
			ColumnKind::Other("capture column".into())
		);
		assert!(w.to_xml().contains("<tb:formula>=capture(&apos;v,1)</tb:formula>"));
		apply(
			&mut w,
			&ns,
			ListsEdit::SetColumnFormula {
				column: 2,
				formula: None,
			},
		)
		.unwrap();
		assert_eq!(read(&w, &ns).columns[2].kind, ColumnKind::Cell);
		assert!(
			apply(
				&mut w,
				&ns,
				ListsEdit::SetCell {
					column: 26,
					cell: cell(1, "1")
				}
			)
			.is_err()
		);
		assert!(
			apply(
				&mut w,
				&ns,
				ListsEdit::SetCell {
					column: 0,
					cell: cell(2501, "1")
				}
			)
			.is_err()
		);
		// Rows: insert one in column B before row 2, then two whole rows before row 1; delete them again.
		let rows = |w: &Element, c: usize| read(w, &ns).columns[c].cells.iter().map(|c| c.row).collect::<Vec<_>>();
		let ins = |column, at, count| ListsEdit::InsertRows { column, at, count };
		apply(&mut w, &ns, ins(Some(1), 2, 1)).unwrap();
		assert_eq!(rows(&w, 1), [1, 3]);
		apply(&mut w, &ns, ins(None, 1, 2)).unwrap();
		assert_eq!(rows(&w, 1), [3, 5]);
		apply(
			&mut w,
			&ns,
			ListsEdit::DeleteRows {
				column: None,
				at: 1,
				count: 2,
			},
		)
		.unwrap();
		assert_eq!(rows(&w, 1), [1, 3]);
		apply(
			&mut w,
			&ns,
			ListsEdit::DeleteRows {
				column: Some(1),
				at: 1,
				count: 1,
			},
		)
		.unwrap();
		assert_eq!(rows(&w, 1), [2]);
		assert_eq!(read(&w, &ns).columns[1].cell(2).map(|c| c.data.as_str()), Some("22"));
		assert_eq!(read(&w, &ns).columns[1].list_text(), "{_,22}");
		apply(&mut w, &ns, ins(Some(1), 1, 2499)).unwrap();
		assert!(rows(&w, 1).is_empty(), "pushed past row 2500");
		assert!(apply(&mut w, &ns, ins(None, 0, 1)).is_err());
		// Columns: insert before B moves B to C; deleting A moves everything left. Always 26.
		apply(&mut w, &ns, ListsEdit::InsertColumn { at: 1 }).unwrap();
		let names = |w: &Element| read(w, &ns).columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
		assert_eq!(names(&w)[2].as_deref(), Some("xs"));
		apply(&mut w, &ns, ListsEdit::DeleteColumn { at: 0 }).unwrap();
		assert_eq!(names(&w)[1].as_deref(), Some("xs"));
		assert_eq!(names(&w).len(), COLUMNS);
		assert!(apply(&mut w, &ns, ListsEdit::DeleteColumn { at: 26 }).is_err());
		apply(&mut w, &ns, ListsEdit::SetColumnWidth { column: 1, width: 110 }).unwrap();
		assert_eq!(read(&w, &ns).columns[1].width, 110);
		assert_eq!(read(&w, &ns).columns[0].width, DEFAULT_WIDTH);
		assert!(apply(&mut w, &ns, ListsEdit::SetColumnWidth { column: 1, width: 0 }).is_err());
		// Column colours move with their columns.
		let path = ns
			.find(&w, "color")
			.and_then(|(i, c)| Some([i, ns.find(c, "columns")?.0]))
			.unwrap();
		let zeros = "00".repeat(COLUMNS - 2);
		w.element_mut(&path).unwrap().set_text(&format!("F886{zeros}"));
		apply(&mut w, &ns, ListsEdit::InsertColumn { at: 1 }).unwrap();
		assert_eq!(w.element_mut(&path).unwrap().text(), format!("F80086{}", &zeros[2..]));
		apply(&mut w, &ns, ListsEdit::DeleteColumn { at: 0 }).unwrap();
		assert_eq!(w.element_mut(&path).unwrap().text(), format!("0086{zeros}"));
		// Move Column: B (xs, width 110, color 86) to D, as TI's run 5; C and D move left. And back.
		apply(&mut w, &ns, ListsEdit::MoveColumn { from: 1, to: 3 }).unwrap();
		let page = read(&w, &ns);
		assert_eq!(
			(page.columns[3].name.as_deref(), page.columns[3].width),
			(Some("xs"), 110)
		);
		assert!(page.columns[1].name.is_none() && page.columns.len() == COLUMNS);
		assert_eq!(
			w.element_mut(&path).unwrap().text(),
			format!("00000086{}", "00".repeat(COLUMNS - 4))
		);
		apply(&mut w, &ns, ListsEdit::MoveColumn { from: 3, to: 1 }).unwrap();
		assert_eq!(read(&w, &ns).columns[1].name.as_deref(), Some("xs"));
		assert_eq!(w.element_mut(&path).unwrap().text(), format!("0086{zeros}"));
		assert!(apply(&mut w, &ns, ListsEdit::MoveColumn { from: 1, to: 26 }).is_err());
		assert_eq!(
			list_items("{1,\"a,b\",{2,3},f(4,5),_}").unwrap(),
			["1", "\"a,b\"", "{2,3}", "f(4,5)", "_"]
		);
		assert_eq!(list_items("{}").unwrap(), Vec::<String>::new());
		assert!(list_items("[1,2]").is_none());
		assert_eq!(
			[0, 25, 26, 701].map(Spreadsheet::column_letter),
			["A", "Z", "AA", "ZZ"].map(String::from)
		);
	}
}
