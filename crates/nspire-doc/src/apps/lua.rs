//! Lua scripts (`TI.ScriptApp`, spec section 7.5): widgets and tools. Protected scripts (`sc:cry` ≠ 0) never
//! get this far: `nspire-tns` refuses the document.

use super::check_text;
use crate::xml::{Element, Node, Ns};
use crate::{Error, structure};

/// A Lua script page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaScript {
	/// The script source.
	pub source: String,
	/// `TITLE` metadata.
	pub title: Option<String>,
	/// `TARAL` metadata: the target API level `major:minor`.
	pub api_level: Option<String>,
	/// The `version` attribute of `sc:script` (TI 34013703, Luna 512).
	pub script_version: Option<String>,
	/// The page's GUID (`sc:guid`), when present.
	pub guid: Option<String>,
	/// Image entries the script uses (`sc:img_info/sc:iname`).
	pub images: Vec<String>,
}

/// Changes to a Lua page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuaEdit {
	/// Replaces the source (stored in CDATA as TI does; line ends normalised to LF).
	SetSource(String),
	/// Edit ▸ Set Script Title: the `TITLE` metadata, at most [`MAX_TITLE`] characters.
	SetTitle(String),
}

/// TI's limit: "The script name must not exceed 32 characters." **[TI]**
pub const MAX_TITLE: usize = 32;

/// The `prop` TI writes on the `TITLE` entry (Stopwatch) **[files]**.
const TITLE_PROP: &str = "2147549184";

pub(crate) fn read(w: &Element, ns: &Ns) -> LuaScript {
	let meta = |key: &str| {
		ns.child(w, "md")
			.and_then(|md| ns.children(md, "mde").find(|e| e.attr("name").as_deref() == Some(key)))
			.map(Element::text)
	};
	let script = ns.child(w, "script");
	LuaScript {
		source: script.map(Element::text).unwrap_or_default(),
		title: meta("TITLE"),
		api_level: meta("TARAL"),
		script_version: script.and_then(|s| s.attr("version")).map(|v| v.into_owned()),
		guid: ns.text(w, "guid"),
		images: ns.children(w, "img_info").filter_map(|i| ns.text(i, "iname")).collect(),
	}
}

/// CDATA sections holding `source`; a `]]>` is split across two sections.
fn cdata(source: &str) -> Vec<Node> {
	let parts: Vec<&str> = source.split("]]>").collect();
	let last = parts.len() - 1;
	parts
		.iter()
		.enumerate()
		.map(|(i, p)| {
			let mut s = String::new();
			if i > 0 {
				s.push('>');
			}
			s.push_str(p);
			if i < last {
				s.push_str("]]");
			}
			Node::CData(s)
		})
		.collect()
}

fn normalise(source: &str) -> String {
	source.replace("\r\n", "\n").replace('\r', "\n")
}

pub(crate) fn new_widget(w: Element, ns: &Ns, source: &str) -> Result<Element, Error> {
	let source = normalise(source);
	check_text(&source)?;
	let mut script = Element::new(&ns.name("script"))
		.attr_with("version", "512")
		.attr_with("id", "0");
	script.children = cdata(&source);
	Ok(w.child_with(ns.text_element("mFlags", "0"))
		.child_with(ns.text_element("value", "-1"))
		.child_with(script))
}

pub(crate) fn apply(w: &mut Element, ns: &Ns, edit: LuaEdit) -> Result<(), Error> {
	let source = match edit {
		LuaEdit::SetSource(s) => s,
		LuaEdit::SetTitle(title) => return set_title(w, ns, &title),
	};
	let source = normalise(&source);
	check_text(&source)?;
	let (i, _) = ns
		.find(w, "script")
		.ok_or_else(|| structure("Lua page without sc:script"))?;
	let Some(script) = w.children[i].as_element_mut() else {
		unreachable!("found as element")
	};
	script.self_closing = false;
	script.children = cdata(&source);
	Ok(())
}

fn set_title(w: &mut Element, ns: &Ns, title: &str) -> Result<(), Error> {
	let title = title.trim();
	if title.is_empty() || title.chars().count() > MAX_TITLE {
		return Err(crate::invalid("The script name must not exceed 32 characters."));
	}
	check_text(title)?;
	// `sc:md` goes before `sc:script`, as TI writes it.
	let md = match ns.find(w, "md") {
		Some((i, _)) => i,
		None => {
			let at = ns.find(w, "script").map_or(w.children.len(), |(i, _)| i);
			w.children.insert(at, Node::Element(Element::new(&ns.name("md"))));
			at
		}
	};
	let md = w.children[md].as_element_mut().ok_or_else(|| structure("sc:md"))?;
	md.self_closing = false;
	let found = md
		.indexed_elements()
		.find(|(_, e)| ns.is(e, "mde") && e.attr("name").as_deref() == Some("TITLE"))
		.map(|(i, _)| i);
	match found {
		Some(i) => md.children[i]
			.as_element_mut()
			.ok_or_else(|| structure("sc:mde"))?
			.set_text(title),
		None => md.children.push(Node::Element(
			ns.text_element("mde", title)
				.attr_with("name", "TITLE")
				.attr_with("prop", TITLE_PROP),
		)),
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn title_is_stored_as_ti_writes_it() {
		let ns = Ns::fixed("sc", "urn:TI.ScriptApp");
		let mut w = new_widget(Element::new("wdgt"), &ns, "x = 1").unwrap();
		apply(&mut w, &ns, LuaEdit::SetTitle(" Stopwatch ".into())).unwrap();
		let xml = w.to_xml();
		assert!(
			xml.contains("<sc:md><sc:mde name=\"TITLE\" prop=\"2147549184\">Stopwatch</sc:mde></sc:md><sc:script"),
			"{xml}"
		);
		apply(&mut w, &ns, LuaEdit::SetTitle("Clock".into())).unwrap();
		assert_eq!(read(&w, &ns).title.as_deref(), Some("Clock"));
		assert!(apply(&mut w, &ns, LuaEdit::SetTitle("x".repeat(MAX_TITLE + 1))).is_err());
		assert!(apply(&mut w, &ns, LuaEdit::SetTitle("  ".into())).is_err());
	}

	#[test]
	fn source_round_trips_through_cdata() {
		let ns = Ns::fixed("sc", "urn:TI.ScriptApp");
		let src = "s = \"a]]>b\" -- <&>\r\nprint(s)";
		let mut w = new_widget(Element::new("wdgt").attr_with("xmlns:sc", "urn:TI.ScriptApp"), &ns, src).unwrap();
		assert!(
			w.to_xml()
				.contains("<![CDATA[s = \"a]]]]><![CDATA[>b\" -- <&>\nprint(s)]]>")
		);
		let back = crate::xml::parse(&w.to_xml()).unwrap().root;
		assert_eq!(read(&back, &ns).source, normalise(src));
		apply(&mut w, &ns, LuaEdit::SetSource("x".into())).unwrap();
		assert_eq!(read(&w, &ns).source, "x");
		assert_eq!(read(&w, &ns).script_version.as_deref(), Some("512"));
		assert!(apply(&mut w, &ns, LuaEdit::SetSource("\u{1}".into())).is_err());
	}
}
