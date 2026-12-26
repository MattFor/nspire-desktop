//! The function table of a `tabulator` widget (`urn:TI.FunctionTable`): what a Lists page shows after Switch to
//! Table, and the split-screen table beside a Graphs page, which follows that page's graphs.

use super::check_text;
use super::graphs::{COLOURS, Graphs, child_mut, parse_number, read, set_text, ti_number};
use super::lists::{DEFAULT_WIDTH, MAX_ROWS, MAX_WIDTH};
use crate::sym::{same_name, valid_name};
use crate::xml::{Element, Node, Ns};
use crate::{Error, invalid, structure};

/// The most function-table columns read or written; a page with more graphs tabulates the first ones.
pub const MAX_TABLE_COLUMNS: usize = 99;

/// The rows TI marks as shown (`askCell`) on a new column.
const FIRST_ROWS: std::ops::RangeInclusive<u32> = 1..=7;

/// A `tabulator` widget that shows its function table (`showingLnS` 0): x from a start in steps, or typed, and one
/// column `name(var):=body` per function (TI 6.3, `s5/dump/d-table`, `r11-a4`).
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionTable {
	/// `defaultIndependantStartValue`: the first row's x.
	pub start: f64,
	/// `defaultIndependantStepValue`: x from one row to the next.
	pub step: f64,
	/// Independent and Dependent on TI's Auto; `false` is Ask: x is typed, a value shows on Enter.
	pub auto: [bool; 2],
	/// The split-screen table of the Graphs page beside it (`variant`), not a Lists page's own.
	pub linked: bool,
	/// Width of the x column in handheld pixels.
	pub width: u32,
	/// The x typed under Independent: Ask, by row from 1.
	pub typed: Vec<(u32, String)>,
	/// The dependent columns.
	pub columns: Vec<TableColumn>,
}

impl Default for FunctionTable {
	fn default() -> FunctionTable {
		FunctionTable {
			start: 0.0,
			step: 1.0,
			auto: [true; 2],
			linked: false,
			width: DEFAULT_WIDTH,
			typed: Vec::new(),
			columns: Vec::new(),
		}
	}
}

/// A dependent column of a [`FunctionTable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableColumn {
	/// The function's name (`f1`).
	pub name: String,
	/// Its variable (`x`, `t`, `θ`).
	pub var: String,
	/// Its body in linear form (`sin(x)`).
	pub body: String,
	/// `color`: the `sym` colour with its lowest bit flipped (254 for blue, 16711681 for red, as TI writes them).
	pub colour: u32,
	/// Width in handheld pixels.
	pub width: u32,
	/// The rows from 1 whose value shows under Dependent: Ask (`askCell`).
	pub asked: Vec<u32>,
}

impl TableColumn {
	/// A column of the default width.
	pub fn new(name: &str, var: &str, body: &str, colour: u32) -> TableColumn {
		TableColumn {
			name: name.into(),
			var: var.into(),
			body: body.into(),
			colour,
			width: DEFAULT_WIDTH,
			asked: FIRST_ROWS.collect(),
		}
	}
}

impl FunctionTable {
	/// Set Independent and Dependent. Under Ask a value shows once it is asked for; TI starts with none.
	pub fn set_auto(&mut self, auto: [bool; 2]) {
		if auto[1] != self.auto[1] {
			for c in &mut self.columns {
				c.asked = if auto[1] { FIRST_ROWS.collect() } else { Vec::new() };
			}
		}
		self.auto = auto;
	}
}

fn sub<'e>(e: &'e Element, local: &str) -> Option<&'e Element> {
	e.elements().find(|c| c.local_name() == local)
}

fn sub_mut<'e>(e: &'e mut Element, local: &str) -> Option<&'e mut Element> {
	e.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|c| c.local_name() == local)
}

/// The text of `e`'s first child named `local`, whatever its prefix.
pub(super) fn field(e: &Element, local: &str) -> Option<String> {
	sub(e, local).map(Element::text)
}

fn row(e: &Element) -> Option<u32> {
	e.text().trim().parse().ok().filter(|r| (1..=MAX_ROWS).contains(r))
}

fn width_of(c: &Element) -> u32 {
	field(c, "columnWidth")
		.and_then(|w| w.trim().parse().ok())
		.filter(|w| (1..=MAX_WIDTH).contains(w))
		.unwrap_or(DEFAULT_WIDTH)
}

fn column_of(c: &Element) -> Option<TableColumn> {
	let formula = field(c, "formula")?;
	// TI's later saves write `=f1(x):=sin(x)` (session H, out-rt).
	let (head, body) = formula.trim().strip_prefix('=').unwrap_or(&formula).split_once(":=")?;
	let (name, var) = head
		.trim()
		.strip_suffix(')')?
		.split_once('(')
		.filter(|(n, _)| !n.trim().is_empty())?;
	let specifics = sub(c, "columnSpecifics");
	let colour = specifics
		.and_then(|s| field(s, "color"))
		.and_then(|t| t.trim().parse().ok())
		.unwrap_or(COLOURS[0].0 ^ 1);
	let asked = specifics.into_iter().flat_map(Element::elements);
	Some(TableColumn {
		width: width_of(c),
		asked: asked
			.filter(|e| e.local_name() == "askCell")
			.filter_map(row)
			.take(MAX_ROWS as usize)
			.collect(),
		..TableColumn::new(name.trim(), var.trim(), body.trim(), colour)
	})
}

/// The function table `w` shows, when it is a `tabulator` widget showing one; `None` for a spreadsheet.
pub fn function_table(w: &Element) -> Option<FunctionTable> {
	if w.attr("type").as_deref() != Some("tabulator") || field(w, "showingLnS")?.trim() != "0" {
		return None;
	}
	let ft = sub(w, "functiontable")?;
	let number = |local| {
		field(ft, local)
			.and_then(|t| parse_number(&t))
			.filter(|v| v.is_finite())
	};
	let auto = |local| field(ft, local).is_none_or(|t| t.trim() != "0");
	let columns = || {
		sub(ft, "table")
			.and_then(|t| sub(t, "columns"))
			.into_iter()
			.flat_map(Element::elements)
	};
	let x = columns().find(|c| c.attr("type").as_deref() == Some(INDEPENDENT));
	let typed = x
		.and_then(|c| sub(c, "cells"))
		.into_iter()
		.flat_map(Element::elements)
		.filter_map(|c| {
			let text = field(c, "formula")?;
			let text = text.trim().strip_prefix('=').unwrap_or(text.trim());
			Some((sub(c, "rowId").and_then(row)?, text.to_owned())).filter(|(_, t)| !t.is_empty())
		})
		.take(MAX_ROWS as usize)
		.collect();
	Some(FunctionTable {
		start: number("defaultIndependantStartValue").unwrap_or(0.0),
		// TI takes and stores a step of 0: every row shows the start (r11).
		step: number("defaultIndependantStepValue").unwrap_or(1.0),
		auto: [
			auto("defaultIndependantAutoModeValue"),
			auto("defaultDependantAutoModeValue"),
		],
		linked: field(w, "variant").is_some_and(|v| !v.trim().is_empty()),
		width: x.map_or(DEFAULT_WIDTH, width_of),
		typed,
		columns: columns().filter_map(column_of).take(MAX_TABLE_COLUMNS).collect(),
	})
}

/// The columns a table of page `g` shows: every named graph and sequence, x1 before y1, in construction order.
pub fn graph_columns(g: &Graphs) -> Vec<TableColumn> {
	let linear = |e: &str| nspire_math::parse(e).map_or_else(|_| e.to_owned(), |n| nspire_math::to_linear(&n));
	// The construction's colour is one red step off the `sym` colour, the table's one blue step.
	let column =
		|name: &str, var: &str, body: &str, colour: u32| TableColumn::new(name, var, &linear(body), colour ^ 0x01_0001);
	let mut cols: Vec<(u32, TableColumn)> = g
		.functions
		.iter()
		.filter(|f| !f.name.is_empty())
		.map(|f| (f.id.unwrap_or(u32::MAX), column(&f.name, "x", &f.expr, f.colour)))
		.collect();
	for c in &g.curves {
		for (n, e) in c.names.iter().zip(&c.exprs) {
			cols.push((c.id.unwrap_or(u32::MAX), column(n, &c.var, e, c.colour)));
		}
	}
	for s in g.sequences.iter().filter(|s| s.pair.is_none()) {
		cols.push((s.id.unwrap_or(u32::MAX), column(&s.name, "n", &s.expr, s.colour)));
	}
	cols.sort_by_key(|(id, _)| *id);
	cols.into_iter().map(|(_, c)| c).take(MAX_TABLE_COLUMNS).collect()
}

const INDEPENDENT: &str = "function table independant column";
const DEPENDENT: &str = "function table dependant column";

/// TI's function-table columns: the independent one, one per function, then an empty one.
fn columns_element(ns: &Ns, table: &FunctionTable) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let base = |ty: &str, width: u32, nv: &str| {
		let chars = (f64::from(width) - 4.0) / 8.0;
		Element::new(&ns.name("column"))
			.attr_with("type", ty)
			.child_with(t("columnWidthNative", &(width + 2).to_string()))
			.child_with(t("columnWidth", &width.to_string()))
			.child_with(t("columnCharWidth", &format!("{chars:.6}")))
			.child_with(t("columnFlags", "0"))
			.child_with(t("nvColumnWidth", nv))
	};
	let mut x = base(INDEPENDENT, table.width, "45").child_with(t("autoSize", "1"));
	if !table.typed.is_empty() {
		let mut cells = Element::new(&ns.name("cells"));
		for (row, text) in &table.typed {
			cells = cells.child_with(
				Element::new(&ns.name("cell"))
					.child_with(t("rowId", &row.to_string()))
					.child_with(t("formula", &format!("={text}")))
					.child_with(t("data", text)),
			);
		}
		x = x.child_with(cells);
	}
	let mut all = Element::new(&ns.name("columns")).child_with(x);
	for c in &table.columns {
		let mut specifics = Element::new(&ns.name("columnSpecifics"))
			.child_with(t("scrollDelta", "0"))
			.child_with(t("color", &c.colour.to_string()));
		for r in &c.asked {
			specifics = specifics.child_with(t("askCell", &r.to_string()));
		}
		all = all.child_with(
			base(DEPENDENT, c.width, "0")
				.child_with(t("formula", &format!("{}({}):={}", c.name, c.var, c.body)))
				.child_with(specifics),
		);
	}
	all.child_with(base(DEPENDENT, DEFAULT_WIDTH, "0"))
}

/// A table setting as TI writes it: `13.` for a whole number (s8, J). Very small and very large ones have the form
/// of a variable's value (`1.<U+F000>−7`).
fn table_number(v: f64) -> String {
	let ordinary = v == 0.0 || (1e-3..1e14).contains(&v.abs());
	let s = if ordinary {
		nspire_plot::number(v, 13)
	} else {
		ti_number(v).replace('+', "")
	};
	match s.split_once('\u{F000}') {
		Some((mantissa, exponent)) if !mantissa.contains('.') => format!("{mantissa}.\u{F000}{exponent}"),
		None if v.fract() == 0.0 => s + ".",
		_ => s,
	}
}

/// Shows the `tabulator` widget `w` as its function table (`showingLnS` 0) or as its cells (TI run 9).
pub(super) fn show_table(w: &mut Element, ns: &Ns, table: bool) -> Result<(), Error> {
	let s = child_mut(w, ns, "showingLnS").ok_or_else(|| structure("Lists page without showingLnS"))?;
	s.set_text(if table { "0" } else { "1" });
	Ok(())
}

/// Writes `t` into the `tabulator` widget `w`; whether it is linked stays as it is.
pub(super) fn set_table(w: &mut Element, t: &FunctionTable) -> Result<(), Error> {
	// TI's messages (tblt 215, 216).
	if !t.start.is_finite() {
		return Err(invalid("Only real number values are allowed for start value."));
	}
	if !t.step.is_finite() {
		return Err(invalid("Only real number values are allowed for step size."));
	}
	if t.columns.len() > MAX_TABLE_COLUMNS {
		return Err(invalid(format!("a table shows at most {MAX_TABLE_COLUMNS} functions")));
	}
	for c in &t.columns {
		if !valid_name(&c.name) || !valid_name(&c.var) || c.body.trim().is_empty() {
			return Err(invalid("a table column needs a function name, its variable and a body"));
		}
		check_text(&c.body)?;
	}
	for (_, text) in &t.typed {
		check_text(text)?;
	}
	let width = |w: u32| (1..=MAX_WIDTH).contains(&w);
	let row = |r: &u32| (1..=MAX_ROWS).contains(r);
	if !width(t.width)
		|| !t.columns.iter().all(|c| width(c.width) && c.asked.iter().all(row))
		|| !t.typed.iter().all(|(r, text)| row(r) && !text.trim().is_empty())
	{
		return Err(invalid("a table width or row out of range"));
	}
	let ft = sub_mut(w, "functiontable").ok_or_else(|| structure("function table"))?;
	let prefix = ft.name.split_once(':').map_or("", |(p, _)| p).to_owned();
	let ns = Ns::fixed(&prefix, "urn:TI.FunctionTable");
	set_text(ft, &ns, "defaultIndependantStartValue", &table_number(t.start));
	set_text(ft, &ns, "defaultIndependantStepValue", &table_number(t.step));
	for (local, auto) in [
		("defaultIndependantAutoModeValue", t.auto[0]),
		("defaultDependantAutoModeValue", t.auto[1]),
	] {
		set_text(ft, &ns, local, if auto { "1" } else { "0" });
	}
	let table = sub_mut(ft, "table").ok_or_else(|| structure("function table"))?;
	table.children = vec![Node::Element(columns_element(&ns, t))];
	Ok(())
}

/// The graphs of the Graphs page at `path` (card, widget) as columns, when a table on its card can show them.
pub(super) fn graphed(root: &Element, path: [usize; 2], ns: &Ns) -> Option<Vec<TableColumn>> {
	let card = root.element(&[path[0]])?;
	// Most pages have no table: read the page only for one.
	card.elements().any(|w| function_table(w).is_some()).then(|| {
		card.element(&[path[1]])
			.map(|w| graph_columns(&read(w, ns)))
			.unwrap_or_default()
	})
}

/// After an edit of the Graphs page at `path`, whose graphs were `before`: each table on the card shows the graphs'
/// new bodies. The page's own table also drops the graphs that are gone and takes the new ones, unless a column was
/// deleted from it: TI adds none then.
pub(super) fn follow_graphs(root: &mut Element, path: [usize; 2], ns: &Ns, before: &[TableColumn]) {
	let Some(now) = graphed(root, path, ns) else { return };
	let find = |all: &[TableColumn], name: &str| all.iter().find(|c| same_name(&c.name, name)).cloned();
	let Some(card) = root.element_mut(&[path[0]]) else {
		return;
	};
	for w in card.children.iter_mut().filter_map(Node::as_element_mut) {
		let Some(old) = function_table(w) else { continue };
		let whole = before.iter().all(|b| find(&old.columns, &b.name).is_some());
		let mut t = old.clone();
		t.columns = old
			.columns
			.iter()
			.filter_map(|c| match find(&now, &c.name) {
				Some(g) => Some(TableColumn {
					width: c.width,
					asked: c.asked.clone(),
					..g
				}),
				None => (!old.linked || find(before, &c.name).is_none()).then(|| c.clone()),
			})
			.collect();
		if old.linked && whole {
			t.columns
				.extend(now.iter().filter(|g| find(before, &g.name).is_none()).cloned());
			t.columns.truncate(MAX_TABLE_COLUMNS);
		}
		if t != old {
			// The graphs of a page always make a valid table; one from another tool stays as it was.
			let _ = set_table(w, &t);
		}
	}
}

impl crate::Document {
	/// A split-screen table for the Graphs page on `pane`, to paste beside it ([`crate::Edit::PasteApp`]).
	///
	/// # Errors
	/// [`Error::InvalidEdit`] when `pane` holds no Graphs page.
	pub fn function_table_clip(&self, pane: crate::PaneId) -> Result<crate::AppClip, Error> {
		let p = self.pane(pane)?;
		let super::App::Graphs(g) = p.app()? else {
			return Err(invalid("not a Graphs page"));
		};
		// A GUID the document holds: pasting gives the table a fresh one.
		let guid = field(p.element(), "guid")
			.filter(|g| !g.trim().is_empty())
			.unwrap_or_else(|| "0".repeat(32));
		let mut w = super::new_widget(&super::NewApp::Lists, &guid)?;
		let ns = Ns::fixed("tb", "urn:tabulator");
		set_text(&mut w, &ns, "showingLnS", "0");
		// TI's pair with the page ([`super::GraphsEdit::LinkTable`]): the page's own when it has one, else the time
		// of the split in seconds, as TI writes it.
		let variant = field(p.element(), "variant")
			.map(|v| v.trim().to_owned())
			.filter(|v| !v.is_empty())
			.unwrap_or_else(|| {
				std::time::SystemTime::now()
					.duration_since(std::time::UNIX_EPOCH)
					.map_or(1, |d| d.as_secs())
					.to_string()
			});
		super::set_child_text(&mut w, &ns, "variant", &variant, &["value"]);
		let table = FunctionTable {
			columns: graph_columns(&g),
			..FunctionTable::default()
		};
		set_table(&mut w, &table)?;
		Ok(crate::AppClip {
			widget: w,
			variables: Vec::new(),
			data: None,
			files: Vec::new(),
		})
	}
}
