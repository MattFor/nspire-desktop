//! Program output in the Calculator history. TI saves the lines an entry showed (`Disp`, `Text` with its flag)
//! in the entry's `sp:intr` as an r2dtotree: one `1para` per line, strings as `1word` text, values as `0el` rows,
//! the items of a line one thin space (U+2009) apart.

use nspire_math::{MathNode, to_linear};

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

/// The lines of a saved output tree as text, to show them again.
pub fn output_lines(tree: &str) -> Vec<String> {
	tree.split(r#"<node name="1para">"#)
		.skip(1)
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
			text.replace("&lt;", "<")
				.replace("&gt;", ">")
				.replace("&quot;", "\"")
				.replace("&apos;", "'")
				.replace("&amp;", "&")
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
}
