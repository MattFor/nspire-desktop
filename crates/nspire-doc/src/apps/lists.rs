//! Lists & Spreadsheet (`tabulator`, spec section 7.6): columns A–Z with their list binding, column formula and
//! cells. Cell `data` and bound lists in `sym` are cached results the engine refreshes.

use super::{check_text, set_child_text};
use crate::xml::{Element, Node, Ns};
use crate::{Error, invalid, structure};

/// Most rows a list holds (SS p. 249).
pub const MAX_ROWS: u32 = 2500;
const COLUMNS: usize = 26;

/// A Lists & Spreadsheet page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spreadsheet {
	/// Columns in order (A, B, …).
	pub columns: Vec<Column>,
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
}

fn read_column(c: &Element, ns: &Ns) -> Column {
	let kind = match c.attr("type").as_deref() {
		Some("cell-column") | None => ColumnKind::Cell,
		Some("formula-column") => ColumnKind::Formula,
		Some(t) => ColumnKind::Other(t.to_owned()),
	};
	let cells = ns
		.child(c, "cells")
		.map(|cells| {
			ns.children(cells, "cell")
				.map(|e| Cell {
					row: ns.text(e, "rowId").and_then(|r| r.trim().parse().ok()).unwrap_or(0),
					formula: ns.text(e, "formula").unwrap_or_default(),
					data: ns.text(e, "data").unwrap_or_default(),
				})
				.collect()
		})
		.unwrap_or_default();
	Column {
		kind,
		name: ns.text(c, "globalName"),
		formula: ns.text(c, "formula"),
		cells,
	}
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
	Spreadsheet { columns }
}

pub(crate) fn new_widget(w: Element, ns: &Ns, guid: &str) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let mut columns = Element::new(&ns.name("columns"));
	for _ in 0..COLUMNS {
		columns = columns.child_with(
			Element::new(&ns.name("column"))
				.attr_with("type", "cell-column")
				.child_with(t("columnWidth", "72"))
				.child_with(t("columnFlags", "0"))
				.child_with(Element::new(&ns.name("cells"))),
		);
	}
	let ft = Ns::fixed(ns.prefix(), "urn:TI.FunctionTable");
	let f = |local: &str, text: &str| ft.text_element(local, text);
	let ft_column = |ty: &str, width: &str| {
		Element::new(&ft.name("column"))
			.attr_with("type", ty)
			.child_with(f("columnWidth", width))
			.child_with(f("columnFlags", "0"))
			.child_with(f("nvColumnWidth", "0"))
	};
	let function_table = Element::new(&ns.name("functiontable"))
		.attr_with(&format!("xmlns:{}", ns.prefix()), "urn:TI.FunctionTable")
		.child_with(f("defaultColumnWidth", "72"))
		.child_with(f("defaultIndependantStartValue", "0.0"))
		.child_with(f("defaultIndependantStepValue", "1.0"))
		.child_with(f("defaultIndependantAutoModeValue", "1"))
		.child_with(f("defaultDependantAutoModeValue", "1"))
		.child_with(
			Element::new(&ft.name("table")).child_with(
				Element::new(&ft.name("columns"))
					.child_with(ft_column("function table independant column", "19").child_with(f("autoSize", "1")))
					.child_with(ft_column("function table dependant column", "298")),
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

pub(crate) fn apply(w: &mut Element, ns: &Ns, edit: ListsEdit) -> Result<(), Error> {
	let path = columns_path(w, ns).ok_or_else(|| structure("Lists & Spreadsheet page without tb:table/tb:columns"))?;
	let cols = w.element_mut(&path).ok_or_else(|| structure("tb:columns"))?;
	let index = match &edit {
		ListsEdit::SetCell { column, .. }
		| ListsEdit::ClearCell { column, .. }
		| ListsEdit::SetColumnFormula { column, .. }
		| ListsEdit::SetColumnName { column, .. } => *column,
	};
	let at = cols
		.indexed_elements()
		.filter(|(_, c)| ns.is(c, "column"))
		.nth(index)
		.map(|(i, _)| i)
		.ok_or_else(|| invalid(format!("no column {index}")))?;
	let Some(col) = cols.children[at].as_element_mut() else {
		unreachable!("found as element")
	};
	match edit {
		ListsEdit::SetCell { cell, .. } => {
			if cell.row == 0 || cell.row > MAX_ROWS {
				return Err(invalid(format!("row {} is outside 1–{MAX_ROWS}", cell.row)));
			}
			check_text(&cell.formula)?;
			check_text(&cell.data)?;
			let e = Element::new(&ns.name("cell"))
				.child_with(ns.text_element("rowId", &cell.row.to_string()))
				.child_with(ns.text_element("formula", &cell.formula))
				.child_with(ns.text_element("data", &cell.data));
			let cells = cells_mut(col, ns);
			let rows = rows_of(cells, ns);
			match rows.iter().find(|(_, r)| *r >= cell.row) {
				Some(&(i, r)) if r == cell.row => cells.children[i] = Node::Element(e),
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
		ListsEdit::SetColumnFormula { formula, .. } => match formula {
			Some(f) => {
				check_text(&f)?;
				col.set_attr("type", "formula-column");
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
	}
	Ok(())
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
		assert_eq!(
			[0, 25, 26, 701].map(Spreadsheet::column_letter),
			["A", "Z", "AA", "ZZ"].map(String::from)
		);
	}
}
