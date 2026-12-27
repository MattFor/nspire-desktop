//! Program output in the Calculator history. TI saves the lines an entry showed (`Disp`, `Text` with its flag)
//! in the entry's `sp:intr` as an r2dtotree: one `1para` per line, strings as `1word` text, values as `0el` rows,
//! the items of a line one thin space (U+2009) apart.

use crate::run::{MAX_VALUE, size};
use nspire_math::{BinaryOp, MathNode, to_linear};
use std::collections::VecDeque;

/// The lines one history entry keeps, the newest. TI keeps 2500; its cap, if any, is above that.
pub const MAX_LINES: usize = 2500;
/// About the bytes those lines may take.
const MAX_SHOWN: usize = 2 << 20;
/// Characters of one line the history shows; the saved tree keeps the whole line.
pub const LINE_CHARS: usize = 1000;

/// `text` cut to `max` characters, `…` after a cut: a label gets no more (a program's string can hold 16 MiB).
pub fn cut(text: &str, max: usize) -> std::borrow::Cow<'_, str> {
	match text.char_indices().nth(max) {
		Some((at, _)) => format!("{}…", &text[..at]).into(),
		None => text.into(),
	}
}

/// The lines a running program shows: the newest [`MAX_LINES`], within about 2 MiB (the newest line always stays),
/// so an endless `Disp` loop keeps its memory until Break.
#[derive(Debug, Default)]
pub struct Shown {
	lines: VecDeque<(Vec<MathNode>, usize)>,
	bytes: usize,
	/// Lines dropped from the front, so `DispAt` still finds its line.
	dropped: usize,
	/// A `Disp` or `DispAt` line was shown: the lines stay right-aligned.
	plain: bool,
	changes: u64,
}

fn bytes(values: &[MathNode]) -> usize {
	values.iter().map(|v| size(v, MAX_VALUE).unwrap_or(MAX_VALUE)).sum()
}

impl Shown {
	/// Adds a line and drops the oldest past the caps.
	pub fn push(&mut self, values: &[MathNode]) {
		self.make_plain();
		self.add(values);
	}

	/// Adds the echo of a `Request` or `Text`: TI saves its words as they are, with no thin space between them.
	pub fn push_echo(&mut self, words: &[String]) {
		let line: Vec<MathNode> = match self.plain {
			true => vec![MathNode::Str(words.concat())],
			false => words.iter().cloned().map(MathNode::Str).collect(),
		};
		self.add(&line);
	}

	/// Once a `Disp` line comes, the lines are written right-aligned with thin spaces between items: each echo kept
	/// so far becomes one string, so `Width 7` gains no thin space.
	fn make_plain(&mut self) {
		if std::mem::replace(&mut self.plain, true) {
			return;
		}
		for (line, _) in &mut self.lines {
			if line.len() > 1 {
				let text: String = line.iter().map(to_text).collect();
				*line = vec![MathNode::Str(text)];
			}
		}
	}

	/// Whether the lines are left-aligned, as TI shows and saves (`sp:left` 1) the echoes of `Request` and `Text`.
	/// TI's rule for echoes mixed with `Disp` lines is not known: the app keeps those right-aligned.
	pub fn left(&self) -> bool {
		!self.plain && !self.lines.is_empty()
	}

	/// Counts up with each line that came or changed.
	pub fn changes(&self) -> u64 {
		self.changes
	}

	/// How many of the oldest lines are not kept.
	pub fn dropped(&self) -> usize {
		self.dropped
	}

	/// The kept lines as [`output_lines`] reads them back from the saved entry.
	pub fn texts(&self) -> Vec<String> {
		let gap = if self.left() { "" } else { "\u{2009}" };
		let text = |(line, _): &(Vec<MathNode>, usize)| line.iter().map(to_text).collect::<Vec<_>>().join(gap);
		self.lines
			.iter()
			.map(|l| cut(&text(l), LINE_CHARS).into_owned())
			.collect()
	}

	fn add(&mut self, values: &[MathNode]) {
		self.changes += 1;
		let n = bytes(values);
		self.lines.push_back((values.to_vec(), n));
		self.bytes += n;
		self.trim();
	}

	/// `DispAt`: the line at `line` (from 1) of the run's output, after empty lines when the output is shorter
	/// (TI's reference guide: line 1 is the first line after the command).
	pub fn set(&mut self, line: usize, values: &[MathNode]) {
		self.make_plain();
		// A line already dropped past the caps is not shown again.
		let Some(i) = line.saturating_sub(1).checked_sub(self.dropped) else {
			return;
		};
		while self.lines.len() < i {
			self.add(&[]);
		}
		let n = bytes(values);
		match self.lines.get_mut(i) {
			Some(slot) => {
				self.changes += 1;
				self.bytes = self.bytes - slot.1 + n;
				*slot = (values.to_vec(), n);
				self.trim();
			}
			None => self.add(values),
		}
	}

	fn trim(&mut self) {
		while self.lines.len() > 1 && (self.lines.len() > MAX_LINES || self.bytes > MAX_SHOWN) {
			if let Some((_, old)) = self.lines.pop_front() {
				self.bytes -= old;
				self.dropped += 1;
			}
		}
	}

	/// The kept lines, oldest first.
	pub fn into_lines(self) -> Vec<Vec<MathNode>> {
		self.lines.into_iter().map(|(l, _)| l).collect()
	}
}

/// TI's r2dtotree for the lines an entry showed; `None` when it showed none. `left` lines (echoes, see
/// [`Shown::left`]) are words written as they are, without thin spaces.
pub fn output_tree(lines: &[Vec<MathNode>], left: bool) -> Option<String> {
	if lines.is_empty() {
		return None;
	}
	// The format entry counts every element that uses it, plus one.
	let mut refs = 1;
	let mut body = String::new();
	for (i, line) in lines.iter().enumerate() {
		body.push_str(r#"<node name="1para"><node name="1rtline">"#);
		let mut word = String::new();
		for (j, item) in line.iter().enumerate() {
			if left {
				if j > 0 {
					word_leaf(&mut body, &mut refs, &word, false);
				}
				word = to_text(item);
				continue;
			}
			if j > 0 {
				word.push('\u{2009}');
			}
			match item {
				MathNode::Str(s) => word.push_str(s),
				v => {
					word_leaf(&mut body, &mut refs, &word, false);
					word.clear();
					body.push_str(&value_row(v, &mut refs));
				}
			}
		}
		// TI keeps its caret at the end of the first line.
		word_leaf(&mut body, &mut refs, &word, i == 0);
		body.push_str("</node></node>");
	}
	Some(format!(
		r#"<r2dtotree version="1"><formatManager tableSize="1" capacity="10"><formatEntry entryIndex="0" entryID="0" entryRefCnt="{refs}" tc="1" fc="268435199" fs="11" fst="0" cc="0" fest="0" feun="0" fesub="0" fesup="0" fn0="TI-Nspire"></formatEntry></formatManager><node name="1doc">{body}</node></r2dtotree>"#
	))
}

/// A value of a line as TI saves it: fractions and lists as its `0fraction` and `0list` templates, the
/// rest as linear text, which TI reads on load.
fn value_row(v: &MathNode, refs: &mut usize) -> String {
	let template = match v {
		MathNode::Binary { op: BinaryOp::Div, .. } | MathNode::List(_) => formatted(&nspire_math::r2d::to_xml(v)),
		_ => None,
	};
	if let Some((row, n)) = template {
		*refs += n;
		return row;
	}
	let text = to_linear(v);
	*refs += 2;
	format!(
		r#"<node name="0el" flags="16" id0="0"><leaf name="0text" np="1" id0="0" pp0="{}">{}</leaf></node>"#,
		text.chars().count(),
		escape(&text)
	)
}

/// An r2d row with TI's format attributes (`id0` on every element, `np` and `pp0` on text, `flags="16"` on the
/// row) and the number of elements; `None` for what TI's saved trees did not show: other leaves (`0paren`) and the
/// encoder's escapes beyond `&<>`.
fn formatted(row: &str) -> Option<(String, usize)> {
	let mut out = String::with_capacity(row.len() * 2);
	let mut n = 0;
	let mut rest = row;
	while let Some(at) = rest.find('<') {
		out.push_str(&rest[..at]);
		rest = &rest[at..];
		if let Some(r) = rest.strip_prefix(r#"<leaf name="0text"/>"#) {
			out.push_str(r#"<leaf name="0text" np="1" id0="0" pp0="0"/>"#);
			rest = r;
		} else if let Some(r) = rest.strip_prefix(r#"<leaf name="0text">"#) {
			let end = r.find("</leaf>")?;
			let text = &r[..end];
			if text.contains(['\\', '"']) || text.contains("&quot;") || text.contains("&#") {
				return None;
			}
			let chars = text
				.replace("&lt;", "<")
				.replace("&gt;", ">")
				.replace("&amp;", "&")
				.chars()
				.count();
			out.push_str(&format!(
				r#"<leaf name="0text" np="1" id0="0" pp0="{chars}">{text}</leaf>"#
			));
			rest = &r[end + "</leaf>".len()..];
		} else if let Some(r) = rest.strip_prefix(r#"<node name=""#) {
			let end = r.find("\">")?;
			let flags = if n == 0 { r#" flags="16""# } else { "" };
			out.push_str(&format!(r#"<node name="{}"{flags} id0="0">"#, &r[..end]));
			rest = &r[end + 2..];
		} else {
			rest = rest.strip_prefix("</node>")?;
			out.push_str("</node>");
			continue;
		}
		n += 1;
	}
	out.push_str(rest);
	Some((out, n))
}

fn to_text(v: &MathNode) -> String {
	match v {
		MathNode::Str(s) => s.clone(),
		v => to_linear(v),
	}
}

fn word_leaf(out: &mut String, refs: &mut usize, text: &str, caret: bool) {
	*refs += 1;
	let n = text.chars().count();
	if text.is_empty() && !caret {
		out.push_str(r#"<leaf name="1word" np="1" id0="0" pp0="0"/>"#);
		return;
	}
	let caret = if caret { r#"<cursor index="0"/>"# } else { "" };
	out.push_str(&format!(
		r#"<leaf name="1word" np="1" id0="0" pp0="{n}">{}{caret}</leaf>"#,
		escape(text)
	));
}

fn escape(s: &str) -> String {
	s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The lines of a saved output tree as text, to show them again: the newest [`MAX_LINES`] (a document's tree may
/// hold any number), each cut to [`LINE_CHARS`].
pub fn output_lines(tree: &str) -> Vec<String> {
	let paras: Vec<&str> = tree.split(r#"<node name="1para">"#).skip(1).collect();
	paras[paras.len().saturating_sub(MAX_LINES)..]
		.iter()
		.map(|para| {
			let mut text = String::new();
			let mut rest = *para;
			// A value with a template (TI's 1/3, {1,2}) reads as linear text; plain values as they are.
			while let Some(at) = rest.find(r#"<node name="0el""#) {
				text.push_str(&plain(&rest[..at]));
				let row = &rest[at..at + row_len(&rest[at..])];
				let nested = row[1..].contains("<node");
				match nspire_math::r2d::from_xml(row) {
					Ok(Some(n)) if nested => text.push_str(&to_linear(&n)),
					_ => text.push_str(&plain(row)),
				}
				rest = &rest[at + row.len()..];
			}
			text.push_str(&plain(rest));
			cut(&text, LINE_CHARS).into_owned()
		})
		.collect()
}

/// The text of XML without its tags.
fn plain(xml: &str) -> String {
	let mut text = String::new();
	let mut tag = false;
	for c in xml.chars() {
		match c {
			'<' => tag = true,
			'>' => tag = false,
			c if !tag => text.push(c),
			_ => {}
		}
	}
	text.replace("&lt;", "<")
		.replace("&gt;", ">")
		.replace("&quot;", "\"")
		.replace("&apos;", "'")
		.replace("&amp;", "&")
}

/// Bytes of the `<node>` element `xml` starts with, its end tag included; all of `xml` when it is not closed.
fn row_len(xml: &str) -> usize {
	let mut depth = 0usize;
	let mut at = 0;
	while let Some(i) = xml[at..].find('<') {
		at += i;
		if xml[at..].starts_with("</node>") {
			depth = depth.saturating_sub(1);
			at += "</node>".len();
			if depth == 0 {
				return at;
			}
		} else {
			if xml[at..].starts_with("<node") && !xml[at..].split('>').next().is_some_and(|t| t.ends_with('/')) {
				depth += 1;
			}
			at += 1;
		}
	}
	xml.len()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn writes_the_tree_ti_saves() {
		// `zzrt(2)` with `Disp "k=",k` in a loop, as TI-Nspire CX CAS Student Software 6.3 saved it.
		let ti = r#"<r2dtotree version="1"><formatManager tableSize="1" capacity="10"><formatEntry entryIndex="0" entryID="0" entryRefCnt="9" tc="1" fc="268435199" fs="11" fst="0" cc="0" fest="0" feun="0" fesub="0" fesup="0" fn0="TI-Nspire"></formatEntry></formatManager><node name="1doc"><node name="1para"><node name="1rtline"><leaf name="1word" np="1" id0="0" pp0="3">k= </leaf><node name="0el" flags="16" id0="0"><leaf name="0text" np="1" id0="0" pp0="1">1</leaf></node><leaf name="1word" np="1" id0="0" pp0="0"><cursor index="0"/></leaf></node></node><node name="1para"><node name="1rtline"><leaf name="1word" np="1" id0="0" pp0="3">k= </leaf><node name="0el" flags="16" id0="0"><leaf name="0text" np="1" id0="0" pp0="1">2</leaf></node><leaf name="1word" np="1" id0="0" pp0="0"/></node></node></node></r2dtotree>"#;
		// TI puts a thin space between the items of a line.
		let ti = ti.replace("k= ", "k=\u{2009}");
		let k = |n| vec![MathNode::Str("k=".into()), MathNode::int(n)];
		assert_eq!(output_tree(&[k(1), k(2)], false), Some(ti.clone()));
		assert_eq!(output_lines(&ti), ["k=\u{2009}1", "k=\u{2009}2"]);
		// `Disp 5,"a"`: TI writes an empty word first and the count 5.
		let t = output_tree(&[vec![MathNode::int(5), MathNode::Str("a<b".into())]], false).unwrap();
		assert!(
			t.contains(r#"entryRefCnt="5""#) && t.contains("pp0=\"4\">\u{2009}a&lt;b<cursor"),
			"{t}"
		);
		assert_eq!(output_lines(&t), ["5\u{2009}a<b"]);
		assert_eq!(output_tree(&[], false), None);
	}

	#[test]
	fn writes_templates_as_ti_does() {
		// `Disp 1/3,0.5,x+1,{1,2}` as TI 6.3 saved it, the thin spaces written as escapes here.
		let ti = r#"<r2dtotree version="1"><formatManager tableSize="1" capacity="10"><formatEntry entryIndex="0" entryID="0" entryRefCnt="24" tc="1" fc="268435199" fs="11" fst="0" cc="0" fest="0" feun="0" fesub="0" fesup="0" fn0="TI-Nspire"></formatEntry></formatManager><node name="1doc"><node name="1para"><node name="1rtline"><leaf name="1word" np="1" id0="0" pp0="0"/><node name="0el" flags="16" id0="0"><leaf name="0text" np="1" id0="0" pp0="0"/><node name="0fraction" id0="0">((<node name="0el" id0="0"><leaf name="0text" np="1" id0="0" pp0="1">1</leaf></node>)/(<node name="0el" id0="0"><leaf name="0text" np="1" id0="0" pp0="1">3</leaf></node>))</node><leaf name="0text" np="1" id0="0" pp0="0"/></node><leaf name="1word" np="1" id0="0" pp0="1">THIN</leaf><node name="0el" flags="16" id0="0"><leaf name="0text" np="1" id0="0" pp0="3">0.5</leaf></node><leaf name="1word" np="1" id0="0" pp0="1">THIN</leaf><node name="0el" flags="16" id0="0"><leaf name="0text" np="1" id0="0" pp0="3">x+1</leaf></node><leaf name="1word" np="1" id0="0" pp0="1">THIN</leaf><node name="0el" flags="16" id0="0"><leaf name="0text" np="1" id0="0" pp0="0"/><node name="0list" id0="0">{<node name="0el" id0="0"><leaf name="0text" np="1" id0="0" pp0="3">1,2</leaf></node>}</node><leaf name="0text" np="1" id0="0" pp0="0"/></node><leaf name="1word" np="1" id0="0" pp0="0"><cursor index="0"/></leaf></node></node></node></r2dtotree>"#
			.replace("THIN", "\u{2009}");
		let p = |s| nspire_math::parse(s).unwrap();
		let line = vec![
			MathNode::binary(BinaryOp::Div, MathNode::int(1), MathNode::int(3)),
			p("0.5"),
			p("x+1"),
			MathNode::List(vec![MathNode::int(1), MathNode::int(2)]),
		];
		assert_eq!(output_tree(&[line], false), Some(ti.clone()));
		assert_eq!(output_lines(&ti), ["1/3\u{2009}0.5\u{2009}x+1\u{2009}{1,2}"]);
		// A fraction with a bracket is written as linear text.
		let t = output_tree(&[vec![p("sin(x)/2")]], false).unwrap();
		assert!(
			t.contains(r#"pp0="8">sin(x)/2</leaf>"#) && !t.contains("0fraction"),
			"{t}"
		);
		assert_eq!(output_lines(&t), ["sin(x)/2"]);
	}

	#[test]
	fn writes_echoes_as_ti_does() {
		// `Request "Width",wd` answered 7 and `Text "hi"`, as TI 6.3 saved them (`sp:left` 1).
		let head = |refs| {
			format!(
				r#"<r2dtotree version="1"><formatManager tableSize="1" capacity="10"><formatEntry entryIndex="0" entryID="0" entryRefCnt="{refs}" tc="1" fc="268435199" fs="11" fst="0" cc="0" fest="0" feun="0" fesub="0" fesup="0" fn0="TI-Nspire"></formatEntry></formatManager><node name="1doc"><node name="1para"><node name="1rtline">"#
			)
		};
		let end = "</node></node></node></r2dtotree>";
		let width = head(3)
			+ r#"<leaf name="1word" np="1" id0="0" pp0="6">Width </leaf><leaf name="1word" np="1" id0="0" pp0="1">7<cursor index="0"/></leaf>"#
			+ end;
		let hi = head(2) + r#"<leaf name="1word" np="1" id0="0" pp0="2">hi<cursor index="0"/></leaf>"# + end;
		let mut s = Shown::default();
		s.push_echo(&["Width ".into(), "7".into()]);
		assert!(s.left());
		assert_eq!(output_tree(&s.into_lines(), true), Some(width));
		let mut s = Shown::default();
		s.push_echo(&["hi".into()]);
		assert_eq!(output_tree(&s.into_lines(), true), Some(hi));
		// Echoes mixed with Disp lines stay right-aligned (TI's rule is not known), and keep their text.
		let mut s = Shown::default();
		s.push_echo(&["Width ".into(), "7".into()]);
		s.push(&[MathNode::int(1)]);
		s.push_echo(&["Width ".into(), "8".into()]);
		assert!(!s.left() && !Shown::default().left());
		let shown = output_lines(&output_tree(&s.into_lines(), false).unwrap());
		assert_eq!(shown, ["Width 7", "1", "Width 8"]);
	}

	#[test]
	fn keeps_the_newest_lines() {
		// `For i,1,100000:Disp i` keeps the last 2500 lines, a long string the last few.
		let mut s = Shown::default();
		(1..=100_000).for_each(|i| s.push(&[MathNode::int(i)]));
		let lines = s.into_lines();
		assert_eq!(
			(lines.len(), lines.last()),
			(MAX_LINES, Some(&vec![MathNode::int(100_000)]))
		);
		let mut s = Shown::default();
		(0..100).for_each(|i| s.push(&[MathNode::Str(format!("{i}{}", "x".repeat(100_000)))]));
		let lines = s.into_lines();
		assert!((1..=20).contains(&lines.len()), "{}", lines.len());
		assert!(matches!(&lines.last().unwrap()[0], MathNode::Str(t) if t.starts_with("99x")));
		// A saved tree shows its newest lines only.
		let many: Vec<Vec<MathNode>> = (0..3000).map(|i| vec![MathNode::int(i)]).collect();
		let shown = output_lines(&output_tree(&many, false).unwrap());
		assert_eq!((shown.len(), shown[0].as_str()), (MAX_LINES, "500"));
		// Row 58: a long line is shown cut, and saved whole.
		let long = vec![vec![MathNode::Str("é".repeat(5000))]];
		let tree = output_tree(&long, false).unwrap();
		assert!(tree.contains(&"é".repeat(5000)));
		let shown = output_lines(&tree);
		assert_eq!(shown[0].chars().count(), LINE_CHARS + 1);
		assert!(shown[0].ends_with("é…"));
		assert_eq!(cut("abc", 3), "abc");
	}

	#[test]
	fn a_running_program_shows_what_it_saves() {
		let mut s = Shown::default();
		s.push_echo(&["Width ".into(), "7".into()]);
		let was = s.changes();
		assert_eq!(s.texts(), ["Width 7"]);
		s.push(&[MathNode::Str("a<b".into()), nspire_math::parse("{1/2,x}").unwrap()]);
		s.set(1, &[MathNode::int(5), MathNode::Str("é".repeat(5000))]);
		assert!(s.changes() == was + 2 && !s.left());
		let texts = s.texts();
		assert_eq!(texts[1], "a<b\u{2009}{1/2,x}");
		assert_eq!(output_lines(&output_tree(&s.into_lines(), false).unwrap()), texts);
	}

	#[test]
	fn dispat_replaces_its_line() {
		// The reference guide's z(): `DispAt 1,"N:",n` and `Disp "Hello"` three times.
		let mut s = Shown::default();
		for n in 1..=3 {
			s.set(1, &[MathNode::Str("N:".into()), MathNode::int(n)]);
			s.push(&[MathNode::Str("Hello".into())]);
		}
		let n = |i| vec![MathNode::Str("N:".into()), MathNode::int(i)];
		let hello = vec![MathNode::Str("Hello".into())];
		assert_eq!(s.into_lines(), [n(3), hello.clone(), hello.clone(), hello.clone()]);
		// A line past the end comes after empty lines.
		let mut s = Shown::default();
		s.set(3, &hello);
		let lines = s.into_lines();
		assert_eq!(lines, [vec![], vec![], hello]);
		// Saved as three paragraphs, the first two empty.
		assert_eq!(output_lines(&output_tree(&lines, false).unwrap()), ["", "", "Hello"]);
	}
}
