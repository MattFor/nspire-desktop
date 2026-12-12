//! Program output in the Calculator history. TI saves the lines an entry showed (`Disp`, `Text` with its flag)
//! in the entry's `sp:intr` as an r2dtotree: one `1para` per line, strings as `1word` text, values as `0el` rows,
//! the items of a line one thin space (U+2009) apart.

use crate::run::{MAX_VALUE, size};
use nspire_math::{MathNode, to_linear};
use std::collections::VecDeque;

/// The lines one history entry keeps, the newest (defect row 48: TI's own cap is not known).
pub const MAX_LINES: usize = 1000;
/// About the bytes those lines may take.
const MAX_SHOWN: usize = 1 << 20;
/// Characters of one line the history shows; the saved tree keeps the whole line (defect row 58).
pub const LINE_CHARS: usize = 1000;

/// `text` cut to `max` characters, `…` after a cut: a label gets no more (a program's string can hold 16 MiB).
pub fn cut(text: &str, max: usize) -> std::borrow::Cow<'_, str> {
	match text.char_indices().nth(max) {
		Some((at, _)) => format!("{}…", &text[..at]).into(),
		None => text.into(),
	}
}

/// The lines a running program shows: the newest [`MAX_LINES`], within about 1 MiB (the newest line always stays),
/// so an endless `Disp` loop keeps its memory until Break.
#[derive(Debug, Default)]
pub struct Shown {
	lines: VecDeque<(Vec<MathNode>, usize)>,
	bytes: usize,
	/// Lines dropped from the front, so `DispAt` still finds its line.
	dropped: usize,
}

fn bytes(values: &[MathNode]) -> usize {
	values.iter().map(|v| size(v, MAX_VALUE).unwrap_or(MAX_VALUE)).sum()
}

impl Shown {
	/// Adds a line and drops the oldest past the caps.
	pub fn push(&mut self, values: &[MathNode]) {
		let n = bytes(values);
		self.lines.push_back((values.to_vec(), n));
		self.bytes += n;
		self.trim();
	}

	/// `DispAt`: the line at `line` (from 1) of the run's output, after empty lines when the output is shorter
	/// (TI's reference guide: line 1 is the first line after the command).
	pub fn set(&mut self, line: usize, values: &[MathNode]) {
		// ponytail: a line already dropped past the caps is not shown again.
		let Some(i) = line.saturating_sub(1).checked_sub(self.dropped) else {
			return;
		};
		while self.lines.len() < i {
			self.push(&[]);
		}
		let n = bytes(values);
		match self.lines.get_mut(i) {
			Some(slot) => {
				self.bytes = self.bytes - slot.1 + n;
				*slot = (values.to_vec(), n);
				self.trim();
			}
			None => self.push(values),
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

/// TI's r2dtotree for the lines an entry showed; `None` when it showed none.
pub fn output_tree(lines: &[Vec<MathNode>]) -> Option<String> {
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
			if j > 0 {
				word.push('\u{2009}');
			}
			match item {
				MathNode::Str(s) => word.push_str(s),
				v => {
					word_leaf(&mut body, &mut refs, &word, false);
					word.clear();
					// ponytail: the value is written as linear text, which TI parses on load; templates (fractions)
					// would need nspire_math::r2d with TI's format attributes.
					let text = to_linear(v);
					refs += 2;
					body.push_str(&format!(
						r#"<node name="0el" flags="16" id0="0"><leaf name="0text" np="1" id0="0" pp0="{}">{}</leaf></node>"#,
						text.chars().count(),
						escape(&text)
					));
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
			let mut tag = false;
			for c in para.chars() {
				match c {
					'<' => tag = true,
					'>' => tag = false,
					c if !tag => text.push(c),
					_ => {}
				}
			}
			let text = text
				.replace("&lt;", "<")
				.replace("&gt;", ">")
				.replace("&quot;", "\"")
				.replace("&apos;", "'")
				.replace("&amp;", "&");
			cut(&text, LINE_CHARS).into_owned()
		})
		.collect()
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
		assert_eq!(output_tree(&[k(1), k(2)]), Some(ti.clone()));
		assert_eq!(output_lines(&ti), ["k=\u{2009}1", "k=\u{2009}2"]);
		// `Disp 5,"a"`: TI writes an empty word first and the count 5.
		let t = output_tree(&[vec![MathNode::int(5), MathNode::Str("a<b".into())]]).unwrap();
		assert!(
			t.contains(r#"entryRefCnt="5""#) && t.contains("pp0=\"4\">\u{2009}a&lt;b<cursor"),
			"{t}"
		);
		assert_eq!(output_lines(&t), ["5\u{2009}a<b"]);
		assert_eq!(output_tree(&[]), None);
	}

	#[test]
	fn keeps_the_newest_lines() {
		// Defect row 48: `For i,1,100000:Disp i` keeps the last 1000 lines, a long string the last few.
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
		assert!((1..=10).contains(&lines.len()), "{}", lines.len());
		assert!(matches!(&lines.last().unwrap()[0], MathNode::Str(t) if t.starts_with("99x")));
		// A saved tree shows its newest lines only.
		let many: Vec<Vec<MathNode>> = (0..1500).map(|i| vec![MathNode::int(i)]).collect();
		let shown = output_lines(&output_tree(&many).unwrap());
		assert_eq!((shown.len(), shown[0].as_str()), (MAX_LINES, "500"));
		// Row 58: a long line is shown cut, and saved whole.
		let long = vec![vec![MathNode::Str("é".repeat(5000))]];
		let tree = output_tree(&long).unwrap();
		assert!(tree.contains(&"é".repeat(5000)));
		let shown = output_lines(&tree);
		assert_eq!(shown[0].chars().count(), LINE_CHARS + 1);
		assert!(shown[0].ends_with("é…"));
		assert_eq!(cut("abc", 3), "abc");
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
		assert_eq!(output_lines(&output_tree(&lines).unwrap()), ["", "", "Hello"]);
	}
}
