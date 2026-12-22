//! Data ▸ Column Options, New Manual Column, New Calculated Column, New Data Set and typed cells.

use nspire_doc::apps::{
	ColumnSpec, DataColumn, FormulaFault, MAX_COLUMN_NAME, MAX_DATA_ROWS, VernierEdit, check_formula, column_style,
};

use super::DataQuestView;
use super::dialogs::{check, number, pick, plain_entry};
use super::graph::{COLOUR_NAMES, MARKER_NAMES};
use crate::ui::dialogs::ask;
use crate::ui::wizards::{Input, form};

/// The boxes' title.
const TITLE: &str = "Column Options";

/// Column Options of a column, or of a new one.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Target {
	Manual,
	Calculated,
	Column(u32),
}

/// TI's words for an expression it refuses.
fn fault(f: FormulaFault) -> String {
	match f {
		FormulaFault::Empty => "A calculated column requires an expression.  Please type an expression.",
		FormulaFault::NoColumn => "Expression must refer to another column.",
		FormulaFault::Loop => "Calculated columns cannot refer to themselves, or to columns that depend on them.",
		FormulaFault::NoList => "The expression has no value for each row.  Please type an expression.",
	}
	.to_owned()
}

/// What is wrong with the name of a column, when the others have the names `taken`.
pub(super) fn name_fault<'a>(name: &str, mut taken: impl Iterator<Item = &'a str>) -> Option<String> {
	if name.trim().is_empty() || name.chars().count() > MAX_COLUMN_NAME || name.contains(',') {
		return Some(format!(
			"Column names cannot be empty, must be {MAX_COLUMN_NAME} characters or less, and cannot contain any commas."
		));
	}
	let own = name.trim().to_lowercase();
	let used = taken.any(|n| n.trim().to_lowercase() == own);
	used.then(|| format!("'{name}' is already used, please type another name."))
}

/// The rows Generate Values makes from its start, end and increment.
fn generated(texts: &[String]) -> Result<Vec<Option<f64>>, String> {
	let n: Option<Vec<f64>> = texts.iter().map(|t| number(t)).collect();
	let Some([start, end, step]) = n.as_deref() else {
		return Err("Value must be a number.  Please re-type.".into());
	};
	if *step == 0.0 {
		return Err("The increment value cannot be zero.".into());
	}
	if start == end {
		return Err("The start and end value cannot be the same.".into());
	}
	let rows = ((end - start) / step * (1.0 + 1e-12)).floor();
	if rows < 0.0 {
		return Err("The increment leads away from the end value.  Please re-type.".into());
	}
	if rows >= MAX_DATA_ROWS as f64 {
		return Err(format!("The number of points exceeds {MAX_DATA_ROWS}."));
	}
	Ok((0..=rows as u32).map(|i| Some(start + f64::from(i) * step)).collect())
}

/// A name no column of any run has: `Manual`, `Manual1`, …
fn free_name(names: &[String], base: &str) -> String {
	let taken = |n: &str| names.iter().any(|x| x.eq_ignore_ascii_case(n));
	std::iter::once(base.to_owned())
		.chain((1..).map(|i| format!("{base}{i}")))
		.find(|n| !taken(n))
		.unwrap_or_default()
}

impl DataQuestView {
	/// The columns Column Options lists: those of the runs shown, `run1.Time`.
	pub fn listed_columns(&self) -> Vec<(String, u32)> {
		let world = self.world();
		let runs = world.runs.iter();
		runs.flat_map(|r| r.columns.iter().map(move |c| (r, c)))
			.filter_map(|(r, c)| Some((format!("{}.{}", r.name, c.name), c.id?)))
			.collect()
	}

	/// Shows Column Options and stores what it sets.
	pub(super) fn ask_column(&self, target: Target) {
		self.with_window(move |v, win| async move {
			let world = v.world();
			let Some(newest) = world.runs.last() else { return };
			let (run, column) = match target {
				Target::Column(id) => match world.column(id) {
					Some((r, c)) => (r, Some(c)),
					None => return,
				},
				_ => (newest, None),
			};
			let calculated = target == Target::Calculated || column.is_some_and(|c| c.formula.is_some());
			let (colour, marker) = column_style(run.columns.len() as i32);
			let old = column.map_or_else(
				|| ColumnSpec {
					name: free_name(&v.column_names(), if calculated { "Calculated" } else { "Manual" }),
					short: if calculated { "C" } else { "M" }.into(),
					colour,
					marker,
					precision: if calculated { 3 } else { 2 },
					significant: calculated,
					..ColumnSpec::default()
				},
				DataColumn::spec,
			);
			let others: Vec<&str> = run
				.columns
				.iter()
				.filter(|c| column.is_none_or(|own| own.id != c.id))
				.map(|c| c.name.as_str())
				.collect();
			let numbered = |names: &[&'static str], first: i32| -> Vec<(&'static str, i32)> {
				names.iter().copied().zip(first..).collect()
			};
			let mut rows = vec![
				plain_entry("Name:", &old.name),
				plain_entry("Short Name:", &old.short),
				plain_entry("Units:", &old.unit),
				pick("Color:", &numbered(&COLOUR_NAMES, 1), old.colour),
				pick("Point Marker:", &numbered(&MARKER_NAMES, 0), old.marker.max(0)),
				pick(
					"Displayed Precision:",
					&numbered(&["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"], 0),
					old.precision.min(9) as i32,
				),
				pick(
					"",
					&[("Decimal Places", 0), ("Significant Figures", 1)],
					old.significant.into(),
				),
			];
			let fixed = rows.len();
			if calculated {
				rows.push(plain_entry("Expression:", old.formula.as_deref().unwrap_or_default()));
				rows.push((format!("Columns: {}", others.join(", ")), Input::Note));
			}
			let typed = !calculated && column.is_none_or(|c| c.manual);
			if typed {
				rows.push(check("Generate Values", false));
				rows.push(plain_entry("Start:", "1"));
				rows.push(plain_entry("End:", "10"));
				rows.push(plain_entry("Increment:", "1"));
			}
			let several = world.runs.len() > 1 && column.is_some();
			if several {
				rows.push(check("Apply changes to all Data Sets", false));
			}
			let place = column.and_then(|own| run.columns.iter().position(|c| c.id == own.id));
			let taken: Vec<String> = others.iter().map(|n| (*n).to_owned()).collect();
			let (checked, angle) = (run.clone(), v.angle());
			let checks = move |t: &[String]| {
				if let Some(fault) = name_fault(&t[0], taken.iter().map(String::as_str)) {
					return Err((TITLE, fault));
				}
				if calculated {
					check_formula(&checked, place, &t[fixed], angle).map_err(|f| (TITLE, fault(f)))?;
				}
				if typed && !t[fixed].is_empty() {
					generated(&t[fixed + 1..fixed + 4]).map_err(|e| (TITLE, e))?;
				}
				Ok(())
			};
			let Some(got) = form(&win, TITLE, rows, checks).await else {
				return;
			};
			let whole = |i: usize| got[i].parse().unwrap_or(0);
			let spec = ColumnSpec {
				name: got[0].trim().to_owned(),
				short: got[1].trim().to_owned(),
				unit: got[2].trim().to_owned(),
				colour: whole(3),
				marker: whole(4),
				precision: whole(5) as usize,
				significant: whole(6) == 1,
				formula: calculated.then(|| got[fixed].trim().to_owned()),
			};
			let values = match typed && !got[fixed].is_empty() {
				true => generated(&got[fixed + 1..fixed + 4]).unwrap_or_default(),
				false => Vec::new(),
			};
			let Some(own) = column else {
				v.edit(VernierEdit::AddColumn { spec, values });
				return;
			};
			let all = several && got.last().is_some_and(|t| !t.is_empty());
			let same = world
				.runs
				.iter()
				.filter_map(|r| r.columns.iter().find(|c| c.name == own.name)?.id);
			let columns = if all {
				same.collect()
			} else {
				own.id.into_iter().collect()
			};
			let mut edits = vec![VernierEdit::SetColumns { columns, spec }];
			if let Some(column) = own.id.filter(|_| !values.is_empty()) {
				edits.push(VernierEdit::SetCells { column, row: 0, values });
			}
			v.edits(TITLE, edits);
		});
	}

	/// Types `text` into a cell of a manual column; `false` when it is no number.
	pub(super) fn type_cell(&self, column: u32, row: usize, text: &str) -> bool {
		if self.detached.get() {
			return true;
		}
		let value = if text.trim().is_empty() { None } else { number(text) };
		if value.is_none() && !text.trim().is_empty() {
			self.with_window(|_, win| async move {
				ask(&win, "Table", "Value must be a number.  Please re-type.", &["OK"], 0).await;
			});
			return false;
		}
		self.edit(VernierEdit::SetCells {
			column,
			row,
			values: vec![value],
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn generates_values() {
		let make = |t: [&str; 3]| generated(&t.map(str::to_owned));
		assert_eq!(make(["1", "2", "0.5"]), Ok(vec![Some(1.0), Some(1.5), Some(2.0)]));
		assert_eq!(make(["0", "0.3", "0.1"]).map(|v| v.len()), Ok(4));
		assert_eq!(make(["3", "1", "\u{2212}1"]).map(|v| v.len()), Ok(3));
		assert!(make(["1", "10", "0"]).is_err() && make(["1", "1", "1"]).is_err());
		assert!(make(["1", "10", "-1"]).is_err() && make(["0", "9999", "1"]).is_err());
		assert!(make(["1", "x", "1"]).is_err());
		assert_eq!(free_name(&["manual".into(), "Manual1".into()], "Manual"), "Manual2");
	}
}
