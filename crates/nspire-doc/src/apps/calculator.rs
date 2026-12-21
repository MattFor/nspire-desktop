//! Calculator (`TI.Scratchpad`, spec section 7.2): the history of entries with their results, stored as TI 6.3
//! stores them (`sp:entr`, `sp:exct`, `sp:rslt` with `sp:warn2`/`sp:disp`/`sp:full`, `sp:ctxt`), and the entry
//! line (`sp:auth`, an r2dtotree).

use super::{check_text, set_child_text};
use crate::xml::{Element, Node, Ns};
use crate::{Error, invalid};
use nspire_math::MathNode;

/// The entry line of a new Calculator: one empty math row.
pub(crate) const EMPTY_ENTRY_LINE: &str = "<r2dtotree><node name=\"0el\"><leaf name=\"0text\"/></node></r2dtotree>";

/// A Calculator page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calculator {
	/// History, oldest first.
	pub entries: Vec<HistoryEntry>,
	/// The entry line as stored (an r2dtotree document), when present.
	pub entry_line: Option<String>,
}

impl Calculator {
	/// The entry line's expression; `None` when empty or absent.
	pub fn entry_line_expr(&self) -> Option<MathNode> {
		nspire_math::r2d::from_xml(self.entry_line.as_deref()?).ok().flatten()
	}
}

/// One history entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
	/// The entry as linear text (`sp:entr`).
	pub input: String,
	/// The entry as executed (`sp:exct`; TI writes powers and fractions fully parenthesised there).
	pub executed: String,
	/// The lines a program showed (`Disp`, `Text`), as an r2dtotree (`sp:intr`); TI saves none for other entries.
	pub output: Option<String>,
	/// `output` is left-aligned (`sp:left` 1): TI's for the echoes of `Request` and `Text`.
	pub left: bool,
	/// The result as displayed (`sp:disp`), e.g. `0.333333`, `Done`, `Error: Non-real result`.
	pub display: String,
	/// The result at full precision (`sp:full`); TI leaves it out for `Done`.
	pub full: Option<String>,
	/// Warning codes (`sp:warn2`, e.g. 10009); older documents store a single `sp:warn`.
	pub warnings: Vec<u32>,
	/// The modes the entry was evaluated in; `None` takes the document's settings when written.
	pub context: Option<EvalContext>,
}

impl HistoryEntry {
	/// An entry with its displayed result; `executed` is the input, no full-precision result, no warnings.
	pub fn new(input: &str, display: &str) -> HistoryEntry {
		HistoryEntry {
			input: input.to_owned(),
			executed: input.to_owned(),
			output: None,
			left: false,
			display: display.to_owned(),
			full: None,
			warnings: Vec::new(),
			context: None,
		}
	}

	/// Builder: the full-precision result.
	pub fn with_full(mut self, full: &str) -> HistoryEntry {
		self.full = Some(full.to_owned());
		self
	}
}

/// `sp:ctxt`: Angle, Real or Complex and Calculation Mode of an entry, numbered as the document settings `angf`,
/// `cplxf` and `exapp` (Radian / Real / Auto = 1 / 1 / 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvalContext {
	/// `ang`.
	pub angle: u8,
	/// `cplx`.
	pub complex: u8,
	/// `comp`.
	pub calculation: u8,
}

/// Changes to a Calculator page.
#[derive(Debug, Clone, PartialEq)]
pub enum CalculatorEdit {
	/// Appends an entry to the history.
	Push(HistoryEntry),
	/// Inserts an entry before `index`.
	Insert {
		/// Position.
		index: usize,
		/// Entry.
		entry: HistoryEntry,
	},
	/// Deletes an entry (TI's Del on a history pair).
	Remove(usize),
	/// Clears the history.
	Clear,
	/// Replaces an entry's result, as a recalculation does.
	SetResult {
		/// Entry index.
		index: usize,
		/// Displayed result.
		display: String,
		/// Full-precision result.
		full: Option<String>,
		/// Warning codes.
		warnings: Vec<u32>,
	},
	/// Sets the entry line; `None` empties it.
	SetEntryLine(Option<MathNode>),
}

fn warnings_of(rslt: &Element, ns: &Ns) -> Vec<u32> {
	let text = ns
		.text(rslt, "warn2")
		.or_else(|| ns.text(rslt, "warn"))
		.unwrap_or_default();
	warning_codes(&text)
}

/// The codes in a stored list of warnings, `{10009,10012}`.
pub(super) fn warning_codes(text: &str) -> Vec<u32> {
	text.trim_matches(|c: char| c == '{' || c == '}' || c.is_whitespace())
		.split(',')
		.filter_map(|s| s.trim().parse::<u32>().ok())
		.filter(|&n| n != 0)
		.collect()
}

fn read_entry(e: &Element, ns: &Ns) -> HistoryEntry {
	let rslt = ns.child(e, "rslt");
	let ctxt = ns.child(e, "ctxt").and_then(|c| {
		let n = |k: &str| c.attr(k).and_then(|v| v.trim().parse::<u8>().ok());
		Some(EvalContext {
			angle: n("ang")?,
			complex: n("cplx")?,
			calculation: n("comp")?,
		})
	});
	HistoryEntry {
		input: ns.text(e, "entr").unwrap_or_default(),
		executed: ns.text(e, "exct").unwrap_or_default(),
		output: ns.text(e, "intr"),
		left: ns.text(e, "left").is_some_and(|t| t.trim() == "1"),
		display: rslt.and_then(|r| ns.text(r, "disp")).unwrap_or_default(),
		full: rslt.and_then(|r| ns.text(r, "full")),
		warnings: rslt.map(|r| warnings_of(r, ns)).unwrap_or_default(),
		context: ctxt,
	}
}

pub(crate) fn read(w: &Element, ns: &Ns) -> Calculator {
	Calculator {
		entries: ns.children(w, "erow").map(|e| read_entry(e, ns)).collect(),
		entry_line: ns.text(w, "auth"),
	}
}

fn result_element(ns: &Ns, display: &str, full: Option<&str>, warnings: &[u32]) -> Element {
	let codes: Vec<String> = warnings.iter().map(u32::to_string).collect();
	let mut r = Element::new(&ns.name("rslt"))
		.child_with(ns.text_element("warn2", &format!("{{{}}}", codes.join(","))))
		.child_with(ns.text_element("disp", display));
	if let Some(f) = full {
		r = r.child_with(ns.text_element("full", f));
	}
	r
}

fn entry_element(ns: &Ns, e: &HistoryEntry, default: EvalContext) -> Result<Element, Error> {
	for t in [
		&e.input,
		&e.executed,
		&e.display,
		e.full.as_deref().unwrap_or(""),
		e.output.as_deref().unwrap_or(""),
	] {
		check_text(t)?;
	}
	let mut row = Element::new(&ns.name("erow"))
		.child_with(ns.text_element("entr", &e.input))
		.child_with(ns.text_element("exct", &e.executed));
	if let Some(intr) = &e.output {
		row = row
			.child_with(ns.text_element("intr", intr))
			.child_with(ns.text_element("left", if e.left { "1" } else { "0" }));
	}
	let c = e.context.unwrap_or(default);
	Ok(row
		.child_with(result_element(ns, &e.display, e.full.as_deref(), &e.warnings))
		.child_with(
			Element::new(&ns.name("ctxt"))
				.attr_with("ang", &c.angle.to_string())
				.attr_with("cplx", &c.complex.to_string())
				.attr_with("comp", &c.calculation.to_string())
				.closed(),
		))
}

/// Applies an edit to the widget; `default` is the document's mode context for entries without one.
pub(crate) fn apply(w: &mut Element, ns: &Ns, edit: CalculatorEdit, default: EvalContext) -> Result<(), Error> {
	let rows: Vec<usize> = w
		.indexed_elements()
		.filter(|(_, e)| ns.is(e, "erow"))
		.map(|(i, _)| i)
		.collect();
	let no_entry = |i: usize| invalid(format!("no history entry {i}"));
	match edit {
		CalculatorEdit::Push(entry) => {
			let at = match rows.last() {
				Some(&i) => i + 1,
				None => ns
					.find(w, "auth")
					.or_else(|| ns.find(w, "value"))
					.map_or(w.children.len(), |(i, _)| i + 1),
			};
			w.self_closing = false;
			w.children
				.insert(at, Node::Element(entry_element(ns, &entry, default)?));
		}
		CalculatorEdit::Insert { index, entry } => {
			let at = match rows.get(index) {
				Some(&i) => i,
				None if index == rows.len() => return apply(w, ns, CalculatorEdit::Push(entry), default),
				None => return Err(no_entry(index)),
			};
			w.children
				.insert(at, Node::Element(entry_element(ns, &entry, default)?));
		}
		CalculatorEdit::Remove(index) => {
			w.children.remove(*rows.get(index).ok_or_else(|| no_entry(index))?);
		}
		CalculatorEdit::Clear => {
			for &i in rows.iter().rev() {
				w.children.remove(i);
			}
		}
		CalculatorEdit::SetResult {
			index,
			display,
			full,
			warnings,
		} => {
			check_text(&display)?;
			check_text(full.as_deref().unwrap_or(""))?;
			let at = *rows.get(index).ok_or_else(|| no_entry(index))?;
			let Some(row) = w.children[at].as_element_mut() else {
				return Err(no_entry(index));
			};
			let new = result_element(ns, &display, full.as_deref(), &warnings);
			match ns.find(row, "rslt") {
				Some((i, _)) => row.children[i] = Node::Element(new),
				None => {
					let at = ns.find(row, "ctxt").map_or(row.children.len(), |(i, _)| i);
					row.children.insert(at, Node::Element(new));
				}
			}
		}
		CalculatorEdit::SetEntryLine(expr) => {
			let text = expr.map_or_else(|| EMPTY_ENTRY_LINE.to_owned(), |n| nspire_math::r2d::to_r2dtotree(&n));
			check_text(&text)?;
			set_child_text(w, ns, "auth", &text, &["mFlags", "value"]);
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::xml::parse;

	const CTX: EvalContext = EvalContext {
		angle: 1,
		complex: 1,
		calculation: 1,
	};

	#[test]
	fn writes_entries_as_ti_does() {
		let mut w = parse(
			"<wdgt xmlns:sp=\"urn:TI.Scratchpad\"><sp:mFlags>1024</sp:mFlags><sp:value>0</sp:value><sp:auth>x</sp:auth></wdgt>",
		)
		.unwrap()
		.root;
		let ns = Ns::of(&w, "urn:TI.Scratchpad").unwrap();
		apply(
			&mut w,
			&ns,
			CalculatorEdit::Push(HistoryEntry::new("1/(3.)", "0.333333").with_full("0.33333333333333")),
			CTX,
		)
		.unwrap();
		apply(
			&mut w,
			&ns,
			CalculatorEdit::Push(HistoryEntry::new("Define f(x)=x", "Done")),
			CTX,
		)
		.unwrap();
		assert_eq!(
			w.to_xml(),
			"<wdgt xmlns:sp=\"urn:TI.Scratchpad\"><sp:mFlags>1024</sp:mFlags><sp:value>0</sp:value><sp:auth>x</sp:auth>\
			 <sp:erow><sp:entr>1/(3.)</sp:entr><sp:exct>1/(3.)</sp:exct><sp:rslt><sp:warn2>{}</sp:warn2><sp:disp>0.333333\
			 </sp:disp><sp:full>0.33333333333333</sp:full></sp:rslt><sp:ctxt ang=\"1\" cplx=\"1\" comp=\"1\"/></sp:erow>\
			 <sp:erow><sp:entr>Define f(x)=x</sp:entr><sp:exct>Define f(x)=x</sp:exct><sp:rslt><sp:warn2>{}</sp:warn2>\
			 <sp:disp>Done</sp:disp></sp:rslt><sp:ctxt ang=\"1\" cplx=\"1\" comp=\"1\"/></sp:erow></wdgt>"
		);
		let calc = read(&w, &ns);
		assert_eq!(calc.entries.len(), 2);
		assert_eq!(calc.entries[0].context, Some(CTX));
		apply(
			&mut w,
			&ns,
			CalculatorEdit::SetResult {
				index: 1,
				display: "Error: x".into(),
				full: None,
				warnings: vec![10009, 2],
			},
			CTX,
		)
		.unwrap();
		assert_eq!(read(&w, &ns).entries[1].warnings, [10009, 2]);
		apply(
			&mut w,
			&ns,
			CalculatorEdit::Insert {
				index: 0,
				entry: HistoryEntry::new("a", "b"),
			},
			CTX,
		)
		.unwrap();
		apply(&mut w, &ns, CalculatorEdit::Remove(1), CTX).unwrap();
		let calc = read(&w, &ns);
		assert_eq!(
			calc.entries.iter().map(|e| e.input.as_str()).collect::<Vec<_>>(),
			["a", "Define f(x)=x"]
		);
		// A `Text` echo is saved left-aligned, as TI saves it.
		let mut text = HistoryEntry::new("Text \"hi\"", "Done");
		(text.output, text.left, text.context) = (Some("t".into()), true, Some(CTX));
		apply(&mut w, &ns, CalculatorEdit::Push(text.clone()), CTX).unwrap();
		assert!(w.to_xml().contains("<sp:intr>t</sp:intr><sp:left>1</sp:left>"));
		assert_eq!(read(&w, &ns).entries[2], text);
		apply(&mut w, &ns, CalculatorEdit::Clear, CTX).unwrap();
		assert!(read(&w, &ns).entries.is_empty());
		assert!(apply(&mut w, &ns, CalculatorEdit::Remove(0), CTX).is_err());
		apply(
			&mut w,
			&ns,
			CalculatorEdit::SetEntryLine(Some(nspire_math::parse("1+2").unwrap())),
			CTX,
		)
		.unwrap();
		assert_eq!(
			read(&w, &ns).entry_line_expr(),
			Some(nspire_math::parse("1+2").unwrap())
		);
	}

	#[test]
	fn reads_old_warnings() {
		let w = parse(
			"<w xmlns:sp=\"urn:TI.Scratchpad\"><sp:erow><sp:entr>a</sp:entr><sp:rslt><sp:warn>0</sp:warn><sp:disp>1\
			 </sp:disp></sp:rslt></sp:erow></w>",
		)
		.unwrap()
		.root;
		let ns = Ns::of(&w, "urn:TI.Scratchpad").unwrap();
		let e = &read(&w, &ns).entries[0];
		assert!(e.warnings.is_empty() && e.context.is_none() && e.full.is_none());
	}
}
