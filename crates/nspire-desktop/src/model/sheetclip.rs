//! Cut, Copy and Paste of Lists & Spreadsheet cells: tab-separated text for other programs, formulas for Nspire.

use nspire_doc::apps::{COLUMNS, Column, MAX_ROWS, Spreadsheet};

use super::lists::{Selection, ascii_number, edit_text, is_number, last_row, move_refs};

/// Copied cells: a rectangle of entries, `""` for an empty cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
	/// The values as tab-separated text, for other programs.
	pub text: String,
	/// The first cell's column and row.
	pub from: (usize, u32),
	/// The entries, row by row.
	pub cells: Vec<Vec<String>>,
}

/// What Paste stores.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
	/// Column, row and entry of each cell.
	pub entries: Vec<(usize, u32, String)>,
	/// Some of the cells lie past column Z.
	pub past_z: bool,
	/// Some of the cells lie past row 2500.
	pub past_end: bool,
}

/// The selected cells of `sheet`; whole rows and columns as far as the page has cells. `None` on a name or formula
/// cell and on empty rows and columns.
pub fn copy(sheet: &Spreadsheet, s: &Selection) -> Option<Clip> {
	let (c0, c1, r0, r1) = s.rect();
	let (c0, mut c1) = (usize::try_from(c0).ok()?, usize::try_from(c1).ok()?);
	let (r0, mut r1) = (u32::try_from(r0).ok().filter(|&r| r > 0)?, u32::try_from(r1).ok()?);
	if s.rows() {
		c1 = (c0..=c1).rev().find(|&c| {
			let cells = sheet.columns.get(c).map(|c| c.cells.as_slice()).unwrap_or_default();
			cells.iter().any(|x| (r0..=r1).contains(&x.row))
		})?;
	}
	if s.columns() {
		r1 = r1.min(last_row(sheet));
	}
	if r1 < r0 {
		return None;
	}
	let mut cells = vec![vec![String::new(); c1 - c0 + 1]; (r1 - r0 + 1) as usize];
	let mut texts = cells.clone();
	for (k, col) in sheet.columns.iter().enumerate().take(c1 + 1).skip(c0) {
		for x in col.cells.iter().filter(|x| (r0..=r1).contains(&x.row)) {
			let row = (x.row - r0) as usize;
			cells[row][k - c0] = edit_text(x);
			texts[row][k - c0] = plain(&x.data);
		}
	}
	// Whole columns start with their names and formulas, as TI's.
	let heads = |f: fn(&Column) -> &Option<String>| {
		let columns = sheet.columns.iter().take(c1 + 1).skip(c0);
		columns.map(|c| f(c).clone().unwrap_or_default()).collect()
	};
	let heads = s.columns().then(|| [heads(|c| &c.name), heads(|c| &c.formula)]);
	Some(Clip {
		text: heads
			.into_iter()
			.flatten()
			.chain(texts)
			.map(|r| r.join("\t"))
			.collect::<Vec<_>>()
			.join("\n"),
		from: (c0, r0),
		cells,
	})
}

/// A value for another program: numbers in ASCII; a string keeps its quotes, which spreadsheets take off.
fn plain(data: &str) -> String {
	if data.starts_with('"') {
		nspire_math::chars::to_unicode(data)
	} else if is_number(data) {
		ascii_number(data).to_uppercase()
	} else {
		data.to_owned()
	}
}

/// The entry TI makes of another program's field: a number, a fraction and a percentage stay, any other text is a
/// string. A quoted field is always a string.
fn entry_of(field: &str, quoted: bool) -> String {
	let f = field.trim();
	let number = |s: &str| {
		s.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '−' | '.'))
			&& s.contains(|c: char| c.is_ascii_digit())
			&& ascii_number(s).parse::<f64>().is_ok_and(f64::is_finite)
	};
	let constant = number(f.strip_suffix('%').unwrap_or(f))
		|| f.split_once('/')
			.is_some_and(|(a, b)| number(a) && !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()));
	if !quoted && (f.is_empty() || constant) {
		let f = ascii_number(f).to_lowercase().replace("e+", "e");
		return f.trim_start_matches('+').replace('-', "−").replace('e', "ᴇ");
	}
	let text: String = field.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
	format!("\"{}\"", text.trim().replace('"', "\"\""))
}

/// The entries of tab-separated text, with the quoted fields and line ends spreadsheets write. At most one row and
/// one column more than a page holds, so [`paste`] sees that some are too many.
pub fn parse(text: &str) -> Vec<Vec<String>> {
	let mut rows = vec![Vec::new()];
	let mut rest = text;
	loop {
		// A closing quote ends the field only where the field ends.
		let end = |s: &str| s.is_empty() || s.starts_with(['\t', '\n', '\r']);
		let field = rest.strip_prefix('"').and_then(|body| {
			let mut from = 0;
			loop {
				let q = from + body[from..].find('"')?;
				match &body[q + 1..] {
					after if after.starts_with('"') => from = q + 2,
					after if end(after) => return Some((body[..q].replace("\"\"", "\""), after)),
					_ => return None,
				}
			}
		});
		let (field, after) = match field {
			Some((f, after)) => (entry_of(&f, true), after),
			None => {
				let (f, after) = rest.split_at(rest.find(['\t', '\n', '\r']).unwrap_or(rest.len()));
				(entry_of(f, false), after)
			}
		};
		if let Some(row) = rows.last_mut().filter(|r| r.len() <= COLUMNS) {
			row.push(field);
		}
		if let Some(r) = after.strip_prefix('\t') {
			rest = r;
			continue;
		}
		let next = after.strip_prefix("\r\n").or_else(|| after.strip_prefix(['\n', '\r']));
		match next {
			Some(r) if !r.is_empty() && rows.len() <= MAX_ROWS as usize => {
				rows.push(Vec::new());
				rest = r;
			}
			_ => return rows,
		}
	}
}

/// The entries that put `cells` on the selection. A single selected cell, whole columns and whole rows take them from
/// their first cell on; a larger range takes them as often as they fit. `None` when they do not fit evenly. The
/// references of formulas copied at `from` move along; `$` keeps them.
pub fn paste(cells: &[Vec<String>], from: Option<(usize, u32)>, s: &Selection) -> Option<Plan> {
	let (c0, c1, r0, r1) = s.rect();
	let (c0, r0) = (c0.max(0) as usize, r0.max(1) as u32);
	let (width, height) = (cells.iter().map(Vec::len).max()?, cells.len());
	let (mut across, mut down) = (1, 1);
	if !s.columns() && !s.rows() && s.anchor != s.cursor {
		let (w, h) = (c1.max(0) as usize - c0 + 1, (r1.max(1) as u32 - r0) as usize + 1);
		if w % width != 0 || h % height != 0 {
			return None;
		}
		(across, down) = (w / width, h / height);
	}
	let mut plan = Plan {
		entries: Vec::new(),
		past_z: c0 + width * across > COLUMNS,
		past_end: r0 as usize + height * down > MAX_ROWS as usize + 1,
	};
	for y in 0..height * down {
		for x in 0..width * across {
			let (c, r) = (c0 + x, r0 as usize + y);
			if c >= COLUMNS || r > MAX_ROWS as usize {
				continue;
			}
			let text = cells[y % height].get(x % width).map_or("", String::as_str);
			let moved = from.filter(|_| text.starts_with('=')).map(|(fc, fr)| {
				let (dc, dr) = (
					c as i64 - (fc + x % width) as i64,
					r as i64 - (fr as usize + y % height) as i64,
				);
				move_refs(text, |rc, rr, ac, ar| {
					let to = |v: i64, d: i64, absolute: bool| (if absolute { v } else { v + d }).max(0);
					(to(rc as i64, dc, ac) as usize, to(i64::from(rr), dr, ar) as u32)
				})
			});
			plan.entries
				.push((c, r as u32, moved.unwrap_or_else(|| text.to_owned())));
		}
	}
	Some(plan)
}

#[cfg(test)]
mod tests {
	use nspire_doc::apps::{Cell, ColumnKind, DEFAULT_WIDTH};

	use super::super::lists::Pos;
	use super::*;

	fn sheet(cells: &[(usize, u32, &str, &str)]) -> Spreadsheet {
		let empty = Column {
			kind: ColumnKind::Cell,
			name: None,
			formula: None,
			cells: Vec::new(),
			linked: Default::default(),
			width: DEFAULT_WIDTH,
		};
		let mut columns = vec![empty; COLUMNS];
		for &(c, row, formula, data) in cells {
			columns[c].cells.push(Cell {
				row,
				formula: formula.into(),
				data: data.into(),
			});
		}
		Spreadsheet {
			columns,
			..Default::default()
		}
	}

	fn range(c0: i32, r0: i32, c1: i32, r1: i32) -> Selection {
		Selection {
			anchor: Pos::new(c0, r0),
			cursor: Pos::new(c1, r1),
		}
	}

	#[test]
	fn a_copy_is_tab_separated_values() {
		let s = sheet(&[
			(0, 1, "−1.5", "−1.5"),
			(1, 1, "\"a \"\"b\"\"\"", "\"a \"\"b\"\"\""),
			(1, 2, "=a1*2", "−3."),
		]);
		let clip = copy(&s, &range(0, 1, 1, 2)).unwrap();
		assert_eq!(clip.text, "-1.5\t\"a \"\"b\"\"\"\n\t-3.");
		assert_eq!(parse(&clip.text)[0], clip.cells[0]);
		assert_eq!(clip.cells[1], ["", "=a1*2"]);
		// Whole columns and rows end with the page's cells.
		let column = copy(&s, &Selection::at(Pos::new(1, -2))).unwrap();
		assert_eq!((column.cells.len(), column.text.lines().count()), (2, 4));
		assert_eq!(copy(&s, &Selection::at(Pos::new(-1, 1))).unwrap().cells[0].len(), 2);
		assert_eq!(copy(&s, &Selection::at(Pos::new(-1, 9))), None);
		assert_eq!(copy(&s, &Selection::at(Pos::new(0, -1))), None);
	}

	#[test]
	fn text_of_other_programs() {
		assert_eq!(parse("1\t2\r\n\t3\r\n"), [vec!["1", "2"], vec!["", "3"]]);
		assert_eq!(
			parse("\"a\tb\nc \"\"d\"\"\"\t\"x\" y\n4"),
			[vec!["\"a b c \"\"d\"\"\"", "\"\"\"x\"\" y\""], vec!["4"]]
		);
		assert_eq!(parse("\"open\t1"), [["\"\"\"open\"", "1"]]);
		// TI run 10: numbers, fractions and percentages stay, everything else is text.
		assert_eq!(
			parse("-3\t+2.5\t1E+05\t-1/2\t50%\thello\t=a1*2\t1,5\t2026-12-21\tinf")[0],
			[
				"−3",
				"2.5",
				"1ᴇ05",
				"−1/2",
				"50%",
				"\"hello\"",
				"\"=a1*2\"",
				"\"1,5\"",
				"\"2026-12-21\"",
				"\"inf\""
			]
		);
		assert_eq!(parse(&"1\n".repeat(9999)).len(), 2501);
		assert_eq!(parse(&"1\t".repeat(9999))[0].len(), 27);
	}

	#[test]
	fn a_paste_moves_relative_references() {
		let cells = vec![vec!["=a1+$b$2+c$3".to_owned()]];
		let one = paste(&cells, Some((3, 1)), &range(4, 3, 4, 3)).unwrap();
		assert_eq!(one.entries, [(4, 3, "=b3+$b$2+d$3".to_owned())]);
		// Text of another program keeps its references; one cell fills a range.
		let all = paste(&cells, None, &range(0, 1, 1, 2)).unwrap();
		assert_eq!(all.entries.len(), 4);
		assert!(all.entries.iter().all(|e| e.2 == cells[0][0]));
	}

	#[test]
	fn a_paste_that_does_not_fit() {
		let two = parse("1\t2\n3\t4");
		assert_eq!(paste(&two, None, &range(0, 1, 2, 2)), None);
		assert_eq!(paste(&two, None, &range(3, 4, 0, 1)).unwrap().entries.len(), 16);
		let z = paste(&two, None, &range(25, 2500, 25, 2500)).unwrap();
		assert!(z.past_z && z.past_end && z.entries == [(25, 2500, "1".to_owned())]);
		let end = paste(&two, None, &range(24, 2499, 24, 2499)).unwrap();
		assert!(!end.past_z && !end.past_end);
	}
}
