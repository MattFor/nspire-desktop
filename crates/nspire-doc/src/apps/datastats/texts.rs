//! Texts a user puts on a page (`UserText`, run 9).

use super::super::question::r2d_text;
use super::*;

/// A text on the page (Actions ▸ Insert Text).
#[derive(Debug, Clone, PartialEq)]
pub struct UserText {
	/// `UniqueID`; TI gives a page's first text 4063.
	pub id: u32,
	/// Hide Text clears it.
	pub shown: bool,
	/// Left, top, right and bottom in handheld pixels.
	pub area: [f64; 4],
	/// The text, lines separated by `\n`.
	pub text: String,
}

/// The number of a page's first text.
const FIRST: u32 = 4063;

pub(super) fn read(plot: &Element, ns: &Ns) -> Vec<UserText> {
	ns.children(plot, "UserText")
		.filter_map(|t| {
			let number = |e: &Element, local: &str| ns.text(e, local)?.trim().parse::<f64>().ok();
			let at = ns.child(t, "TextDisplay")?;
			let [left, top, right, bottom] =
				["TextLeft", "TextTop", "TextRight", "TextBottom"].map(|local| number(at, local));
			Some(UserText {
				id: number(t, "UniqueID")? as u32,
				shown: ns.text(t, "ShowUserText").is_none_or(|s| s.trim() != "0"),
				area: [left?, top?, right?, bottom?],
				text: ns.child(t, "UserTextFormatted").map(r2d_text).unwrap_or_default(),
			})
		})
		.collect()
}

/// The number for a new text beside `texts`.
pub fn new_text_id(texts: &[UserText]) -> u32 {
	let used: std::collections::BTreeSet<u32> = texts.iter().map(|t| t.id).collect();
	let next = used.last().map_or(Some(FIRST), |last| last.checked_add(1));
	// A file can hold the last number there is: then the first free one.
	next.or_else(|| (FIRST..).find(|n| !used.contains(n)))
		.unwrap_or(FIRST)
		.max(FIRST)
}

/// Writes `text`, or takes away the text `id`. A text that only moves, hides or shows keeps its stored format.
pub(super) fn set(w: &mut Element, ns: &Ns, id: u32, text: Option<&UserText>) -> Result<(), Error> {
	let plot = plot_of(w, ns).ok_or_else(|| structure("Data & Statistics page without a plot"))?;
	let same =
		|e: &Element| ns.is(e, "UserText") && ns.text(e, "UniqueID").and_then(|t| t.trim().parse().ok()) == Some(id);
	let place = plot.children.iter().position(|c| c.as_element().is_some_and(same));
	let Some(t) = text else {
		plot.children
			.remove(place.ok_or_else(|| invalid("this page has no such text"))?);
		return Ok(());
	};
	check_text(&t.text)?;
	let area = t.area.map(f64::round);
	if !(area.iter().all(|v| (0.0..=1000.0).contains(v)) && area[0] < area[2] && area[1] < area[3]) {
		return Err(invalid("this place cannot be written"));
	}
	let old = place.and_then(|i| plot.children[i].as_element());
	let formatted = match old.and_then(|o| ns.child(o, "UserTextFormatted")) {
		Some(f) if r2d_text(f) == t.text => f.text(),
		_ => tree(&t.text),
	};
	let edge = |local: &str| ns.text(plot, local).and_then(|v| v.trim().parse::<f64>().ok());
	let left = edge("left").unwrap_or(0.0);
	let (width, height) = (edge("right").unwrap_or(318.0) - left, edge("bottom").unwrap_or(170.0));
	let share = |v: f64, of: f64| dg_number(if of > 0.0 { v / of } else { 0.0 });
	let whole = |v: f64| format!("{v:.0}");
	let mut at = Element::new(&ns.name("TextDisplay"));
	for (local, v) in [
		("TextLeft", whole(area[0])),
		("TextTop", whole(area[1])),
		("TextRight", whole(area[2])),
		("TextBottom", whole(area[3])),
		("AutoPlacementDisabled", "1".into()),
		("TextPositioned", "1".into()),
		("TextEditable", "0".into()),
		("TextPersistent", "0".into()),
	] {
		at = at.child_with(ns.text_element(local, &v));
	}
	let e = Element::new(&ns.name("UserText"))
		.child_with(ns.text_element("UniqueID", &id.to_string()))
		.child_with(ns.text_element("ShowUserText", if t.shown { "1" } else { "0" }))
		.child_with(ns.text_element("Height", &whole(area[3] - area[1])))
		.child_with(ns.text_element("Width", &whole(area[2] - area[0])))
		.child_with(ns.text_element("ScaleX", &share(area[0], width)))
		.child_with(ns.text_element("ScaleY", &share(area[1], height)))
		.child_with(at)
		.child_with(ns.text_element("UserTextFormatted", &formatted));
	match place {
		Some(i) => plot.children[i] = Node::Element(e),
		None => insert(plot, ns, e, &["ShowLeastSquareLine", "UserText"]),
	}
	Ok(())
}

/// `text` as TI stores it: a paragraph per line, a leaf per word with its spaces, the cursor at the end.
fn tree(text: &str) -> String {
	let mut body = Element::new("node").attr_with("name", "1doc");
	let (mut words, lines) = (0, text.split('\n').count());
	for (i, line) in text.split('\n').enumerate() {
		let mut row = Element::new("node").attr_with("name", "1rtline");
		let mut leaves = super::super::notes::words(line);
		if leaves.is_empty() {
			leaves.push("");
		}
		let last = leaves.len() - 1;
		for (k, word) in leaves.into_iter().enumerate() {
			let mut leaf = Element::new("leaf")
				.attr_with("name", "1word")
				.attr_with("np", "1")
				.attr_with("id0", "0")
				.attr_with("pp0", &word.chars().count().to_string());
			if !word.is_empty() {
				leaf.set_text(word);
			}
			if i + 1 == lines && k == last {
				let mut cursor = Element::new("cursor").attr_with("index", "0");
				cursor.self_closing = true;
				leaf.children.push(Node::Element(cursor));
			}
			leaf.self_closing = leaf.children.is_empty();
			row = row.child_with(leaf);
			words += 1;
		}
		body = body.child_with(Element::new("node").attr_with("name", "1para").child_with(row));
	}
	let mut entry = Element::new("formatEntry");
	for (name, value) in [
		("entryIndex", "0"),
		("entryID", "0"),
		("entryRefCnt", (words + 1).to_string().as_str()),
		("tc", "1"),
		("fc", "268435199"),
		("fs", "11"),
		("fst", "0"),
		("cc", "0"),
		("fest", "0"),
		("feun", "0"),
		("fesub", "0"),
		("fesup", "0"),
		("fn0", "TI-Nspire"),
	] {
		entry.set_attr(name, value);
	}
	let formats = Element::new("formatManager")
		.attr_with("tableSize", "1")
		.attr_with("capacity", "10")
		.child_with(entry);
	Element::new("r2dtotree")
		.attr_with("version", "1")
		.child_with(formats)
		.child_with(body)
		.to_xml()
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Run 9: `hello` on a scatter plot, then Hide Text; the text of several words and lines comes back.
	#[test]
	fn a_new_text_gets_a_free_number() {
		let texts = |ids: &[u32]| -> Vec<UserText> {
			let text = |&id| UserText {
				id,
				shown: true,
				area: [0.0; 4],
				text: String::new(),
			};
			ids.iter().map(text).collect()
		};
		assert_eq!(new_text_id(&[]), FIRST);
		assert_eq!(new_text_id(&texts(&[0, FIRST + 4])), FIRST + 5);
		assert_eq!(new_text_id(&texts(&[u32::MAX, FIRST, u32::MAX - 1])), FIRST + 1);
	}

	#[test]
	fn texts_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let ti = include_str!("../../../tests/datastats/ti-95.xml");
		let mut w = super::super::tests::widget(ti);
		let [hello] = &super::super::read(&w, &ns).plots[0].texts[..] else {
			panic!("a text");
		};
		let want = UserText {
			id: 4063,
			shown: true,
			area: [155.0, 68.0, 218.0, 122.0],
			text: "hello".into(),
		};
		assert_eq!(*hello, want);
		let set = |w: &mut Element, id: u32, t: Option<UserText>| {
			super::super::apply(w, &ns, DataStatsEdit::Text(id, t)).expect("text");
		};
		let texts = |w: &Element| super::super::read(w, &ns).plots[0].texts.clone();
		let formatted = |w: &mut Element| {
			let plot = plot_of(w, &ns).expect("plot");
			let t = ns.child(plot, "UserText").expect("text");
			ns.text(t, "UserTextFormatted").expect("formatted")
		};
		let theirs = formatted(&mut w);
		set(&mut w, 4063, None);
		assert!(texts(&w).is_empty());
		assert_eq!(new_text_id(&texts(&w)), 4063);
		set(&mut w, 4063, Some(want.clone()));
		assert_eq!(formatted(&mut w), theirs);
		let hidden = UserText {
			shown: false,
			..want.clone()
		};
		set(&mut w, 4063, Some(hidden.clone()));
		let more = UserText {
			id: new_text_id(&texts(&w)),
			text: "two words\n\nand <a> line".into(),
			..want
		};
		set(&mut w, more.id, Some(more.clone()));
		assert_eq!(texts(&w), [hidden, more]);
		assert!(super::super::apply(&mut w, &ns, DataStatsEdit::Text(7, None)).is_err());
	}
}
