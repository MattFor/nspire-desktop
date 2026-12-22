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
	/// The images of `_R.IMG`: the name the script uses and the attachment (`_RES` metadata).
	pub resources: Vec<(String, String)>,
	/// What the script's `on.save` gave: Lua text that builds a table (`sc:state`).
	pub state: Option<String>,
	/// File ▸ Set Minimum API (`REQAL` metadata).
	pub minimum_api: Option<(u8, u8)>,
	/// What its author lets others do with it (`PERM` metadata **[TI]**).
	pub access: ScriptAccess,
	/// What [`LuaEdit::SetAccess`] stored of the password (`PASSW` metadata).
	pub password: Option<String>,
}

/// File ▸ Set Permissions of TI's Script Editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScriptAccess {
	/// Unprotected.
	#[default]
	All,
	/// The script can be viewed, but not edited.
	View,
	/// It only runs.
	Run,
}

impl LuaScript {
	/// The lower half of `version`.
	fn level(&self) -> Option<u32> {
		let version = self.script_version.as_deref().and_then(|v| v.parse::<u32>().ok());
		version.map(|v| v & 0xffff)
	}

	/// Lines TI puts before the script: one unless its version is 2.7, which its error page counts **[TI]**.
	pub fn lines_before(&self) -> u32 {
		u32::from(self.level() != Some(0x207))
	}

	/// The API level the script runs at when it names none: the lower half of `version` (512 is 2.0, 34013703 is 2.7);
	/// scripts from before 2.0 have no version **[TI]**.
	pub fn default_api(&self) -> &'static str {
		match self.level() {
			None | Some(0..0x200) => "1.0",
			Some(0x200) => "2.0",
			Some(0x201..=0x202) => "2.2",
			Some(0x203) => "2.3",
			Some(0x204) => "2.4",
			Some(0x205) => "2.5",
			Some(0x206) => "2.6",
			Some(_) => "2.7",
		}
	}
}

/// Changes to a Lua page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuaEdit {
	/// Replaces the source (stored in CDATA as TI does; line ends normalised to LF).
	SetSource(String),
	/// Edit ▸ Set Script Title: the `TITLE` metadata, at most [`MAX_TITLE`] characters.
	SetTitle(String),
	/// Saving a document: what `on.save` gave, or nothing (removes the last one).
	SetState(String),
	/// File ▸ Set Minimum API: the lowest level that runs the script; `None` removes it.
	SetMinimumApi(Option<(u8, u8)>),
	/// The images of `_R.IMG`: name and attachment, as in [`LuaScript::resources`].
	SetImages(Vec<(String, String)>),
	/// File ▸ Set Permissions; a protected script needs the `PASSW` text of its password.
	SetAccess(ScriptAccess, String),
}

/// TI's limit: "The script name must not exceed 32 characters." **[TI]**
pub const MAX_TITLE: usize = 32;

/// The `prop` TI writes on the `TITLE` entry (Stopwatch) **[files]**.
const TITLE_PROP: &str = "2147549184";
const NUMBERS_PROP: &str = "134217728";
const STRINGS_PROP: &str = "67108864";
const BYTES_PROP: &str = "536871168";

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
		resources: meta("_RES").and_then(|r| resources(&r)).unwrap_or_default(),
		state: ns.text(w, "state"),
		minimum_api: meta("REQAL").and_then(|v| {
			let (major, minor) = v.split_once(':')?;
			Some((major.trim().parse().ok()?, minor.trim().parse().ok()?))
		}),
		access: match meta("PERM").and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0) {
			p if p & 4 != 0 => ScriptAccess::Run,
			p if p & (2 | 8) != 0 => ScriptAccess::View,
			_ => ScriptAccess::All,
		},
		password: meta("PASSW"),
	}
}

/// `_RES`: a count, then that many strings with their lengths, each number as three letters `A`-`P` for hex digits.
/// The strings are pairs of attachment and name.
fn resources(text: &str) -> Option<Vec<(String, String)>> {
	let text: Vec<char> = text.chars().collect();
	let mut at = 0_usize;
	let mut take = |n: usize| {
		let s = text.get(at..at.checked_add(n)?)?;
		at += n;
		Some(s.iter().collect::<String>())
	};
	let number = |s: String| {
		s.bytes().try_fold(0, |n, b| {
			matches!(b, b'A'..=b'P').then(|| n * 16 + usize::from(b - b'A'))
		})
	};
	let count = number(take(3)?)?;
	let mut strings = Vec::new();
	for _ in 0..count {
		let n = number(take(3)?)?;
		strings.push(take(n)?);
	}
	let pairs = strings.as_chunks::<2>().0;
	Some(pairs.iter().map(|[file, name]| (name.clone(), file.clone())).collect())
}

/// `n` as three letters `A`-`P` for hex digits.
pub(crate) fn letters(n: usize) -> String {
	[8, 4, 0]
		.map(|bits| char::from(b'A' + (n >> bits & 15) as u8))
		.iter()
		.collect()
}

/// The text of `_RES`, the other way round from [`resources`].
fn resource_list(images: &[(String, String)]) -> Result<String, Error> {
	if images.len() * 2 > 0xFFF || images.iter().any(|(n, f)| n.len().max(f.len()) > 0xFFF) {
		return Err(crate::invalid("A script holds at most 2047 images."));
	}
	let mut text = letters(images.len() * 2);
	for s in images.iter().flat_map(|(name, file)| [file, name]) {
		check_text(s)?;
		text += &letters(s.chars().count());
		text += s;
	}
	Ok(text)
}

/// CDATA sections holding `source`; a `]]>` is split across two sections.
pub(super) fn cdata(source: &str) -> Vec<Node> {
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

/// The page as TI 6.3 writes a new one: API level 2.7 (`version`) for a script that names none.
pub(crate) fn new_widget(w: Element, ns: &Ns, guid: &str, source: &str) -> Result<Element, Error> {
	let source = normalise(source);
	check_text(&source)?;
	let mut script = Element::new(&ns.name("script"))
		.attr_with("version", "34013703")
		.attr_with("id", "0");
	script.children = cdata(&source);
	let fields = [
		("mFlags", "0"),
		("value", "0"),
		("cry", "0"),
		("legal", "none"),
		("schk", "false"),
		("guid", guid),
	];
	let mut w = (fields.iter())
		.fold(w, |w, (name, text)| w.child_with(ns.text_element(name, text)))
		.child_with(script);
	set_meta(&mut w, ns, "_VER", NUMBERS_PROP, Some("1:1"))?;
	Ok(w)
}

pub(crate) fn apply(w: &mut Element, ns: &Ns, edit: LuaEdit) -> Result<(), Error> {
	let source = match edit {
		LuaEdit::SetSource(s) => s,
		LuaEdit::SetTitle(title) => return set_title(w, ns, &title),
		LuaEdit::SetState(state) => return set_state(w, ns, &state),
		LuaEdit::SetMinimumApi(level) => {
			let level = level.map(|(major, minor)| format!("{major}:{minor}"));
			return set_meta(w, ns, "REQAL", NUMBERS_PROP, level.as_deref());
		}
		LuaEdit::SetImages(images) => {
			let list = (!images.is_empty()).then(|| resource_list(&images)).transpose()?;
			set_image_files(w, ns, &images);
			return set_meta(w, ns, "_RES", STRINGS_PROP, list.as_deref());
		}
		LuaEdit::SetAccess(access, password) => {
			let (bits, password) = match access {
				ScriptAccess::All => ("1", None),
				_ if password.is_empty() => {
					return Err(crate::invalid("The selected permission level requires a password."));
				}
				ScriptAccess::View => ("10", Some(password.as_str())),
				ScriptAccess::Run => ("12", Some(password.as_str())),
			};
			password.map_or(Ok(()), check_text)?;
			set_meta(w, ns, "PERM", NUMBERS_PROP, Some(bits))?;
			return set_meta(w, ns, "PASSW", BYTES_PROP, password);
		}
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

/// One `sc:img_info` for each attachment, behind `sc:guid` **[TI]**. Without it TI's software gives the script no `_R`
/// and drops the attachment when it saves.
fn set_image_files(w: &mut Element, ns: &Ns, images: &[(String, String)]) {
	w.children
		.retain(|c| !c.as_element().is_some_and(|c| ns.is(c, "img_info")));
	let at = ns.find(w, "guid").map_or(0, |(i, _)| i + 1);
	let new = images.iter().map(|(_, file)| {
		let info = Element::new(&ns.name("img_info"));
		let info = info.child_with(ns.text_element("tpath", ""));
		Node::Element(info.child_with(ns.text_element("iname", file)))
	});
	w.children.splice(at..at, new);
}

fn set_state(w: &mut Element, ns: &Ns, state: &str) -> Result<(), Error> {
	check_text(state)?;
	match ns.find(w, "state") {
		Some((i, _)) if state.is_empty() => {
			w.children.remove(i);
		}
		Some((i, _)) => {
			if let Some(e) = w.children[i].as_element_mut() {
				e.set_text(state);
			}
		}
		None if state.is_empty() => {}
		None => w.children.push(Node::Element(ns.text_element("state", state))),
	}
	Ok(())
}

fn set_title(w: &mut Element, ns: &Ns, title: &str) -> Result<(), Error> {
	let title = title.trim();
	if title.is_empty() || title.chars().count() > MAX_TITLE {
		return Err(crate::invalid("The script name must not exceed 32 characters."));
	}
	check_text(title)?;
	set_meta(w, ns, "TITLE", TITLE_PROP, Some(title))
}

/// Sets the entry `name` of `sc:md`, or removes it.
fn set_meta(w: &mut Element, ns: &Ns, name: &str, prop: &str, value: Option<&str>) -> Result<(), Error> {
	// `sc:md` goes before `sc:script`, as TI writes it.
	let md = match ns.find(w, "md") {
		Some((i, _)) => i,
		None if value.is_none() => return Ok(()),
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
		.find(|(_, e)| ns.is(e, "mde") && e.attr("name").as_deref() == Some(name))
		.map(|(i, _)| i);
	match (found, value) {
		(Some(i), Some(value)) => md.children[i]
			.as_element_mut()
			.ok_or_else(|| structure("sc:mde"))?
			.set_text(value),
		(Some(i), None) => _ = md.children.remove(i),
		(None, Some(value)) => md.children.push(Node::Element(
			ns.text_element("mde", value)
				.attr_with("name", name)
				.attr_with("prop", prop),
		)),
		(None, None) => {}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn title_is_stored_as_ti_writes_it() {
		let ns = Ns::fixed("sc", "urn:TI.ScriptApp");
		let mut w = new_widget(Element::new("wdgt"), &ns, "A1", "x = 1").unwrap();
		apply(&mut w, &ns, LuaEdit::SetTitle(" Stopwatch ".into())).unwrap();
		let xml = w.to_xml();
		assert!(
			xml.contains(
				"<sc:guid>A1</sc:guid><sc:md><sc:mde name=\"_VER\" prop=\"134217728\">1:1</sc:mde>\
				<sc:mde name=\"TITLE\" prop=\"2147549184\">Stopwatch</sc:mde></sc:md><sc:script version=\"34013703\""
			),
			"{xml}"
		);
		apply(&mut w, &ns, LuaEdit::SetTitle("Clock".into())).unwrap();
		assert_eq!(read(&w, &ns).title.as_deref(), Some("Clock"));
		assert!(apply(&mut w, &ns, LuaEdit::SetTitle("x".repeat(MAX_TITLE + 1))).is_err());
		assert!(apply(&mut w, &ns, LuaEdit::SetTitle("  ".into())).is_err());
	}

	#[test]
	fn what_a_script_keeps_in_its_page() {
		let ns = Ns::fixed("sc", "urn:TI.ScriptApp");
		let mut w = new_widget(Element::new("wdgt"), &ns, "A1", "x = 1").unwrap();
		let before = w.to_xml();
		apply(&mut w, &ns, LuaEdit::SetState("local s\ns={}\nreturn s".into())).unwrap();
		assert_eq!(read(&w, &ns).state.as_deref(), Some("local s\ns={}\nreturn s"));
		apply(&mut w, &ns, LuaEdit::SetState(String::new())).unwrap();
		assert_eq!(w.to_xml(), before);
		assert!(apply(&mut w, &ns, LuaEdit::SetState("\u{1}".into())).is_err());
		apply(&mut w, &ns, LuaEdit::SetMinimumApi(Some((2, 3)))).unwrap();
		assert_eq!(read(&w, &ns).minimum_api, Some((2, 3)));
		apply(&mut w, &ns, LuaEdit::SetMinimumApi(None)).unwrap();
		assert_eq!(w.to_xml(), before);
		for (bits, access) in [
			("12", ScriptAccess::Run),
			("10", ScriptAccess::View),
			("1", ScriptAccess::All),
			("0", ScriptAccess::All),
		] {
			set_meta(&mut w, &ns, "PERM", NUMBERS_PROP, Some(bits)).unwrap();
			assert_eq!(read(&w, &ns).access, access, "{bits}");
		}
		assert!(apply(&mut w, &ns, LuaEdit::SetAccess(ScriptAccess::Run, String::new())).is_err());
		apply(&mut w, &ns, LuaEdit::SetAccess(ScriptAccess::Run, "aGFzaA==".into())).unwrap();
		let s = read(&w, &ns);
		assert_eq!((s.access, s.password.as_deref()), (ScriptAccess::Run, Some("aGFzaA==")));
		apply(&mut w, &ns, LuaEdit::SetAccess(ScriptAccess::All, String::new())).unwrap();
		let s = read(&w, &ns);
		assert_eq!((s.access, s.password), (ScriptAccess::All, None));
		set_meta(&mut w, &ns, "PERM", NUMBERS_PROP, None).unwrap();
		assert_eq!((read(&w, &ns).default_api(), read(&w, &ns).lines_before()), ("2.7", 0));
		let luna = LuaScript {
			script_version: Some("512".into()),
			..read(&w, &ns)
		};
		assert_eq!((luna.default_api(), luna.lines_before()), ("2.0", 1));
		let found = resources("AACAAFA.BMPAADcat").unwrap();
		assert_eq!(found, [("cat".to_owned(), "A.BMP".to_owned())]);
		assert_eq!(resource_list(&found).unwrap(), "AACAAFA.BMPAADcat");
		let dog = ("dog".to_owned(), "B.BMP".to_owned());
		apply(&mut w, &ns, LuaEdit::SetImages(vec![dog, found[0].clone()])).unwrap();
		apply(&mut w, &ns, LuaEdit::SetImages(found)).unwrap();
		let xml = w.to_xml();
		assert!(
			xml.contains("</sc:guid><sc:img_info><sc:tpath></sc:tpath><sc:iname>A.BMP</sc:iname></sc:img_info><sc:md>")
		);
		apply(&mut w, &ns, LuaEdit::SetImages(Vec::new())).unwrap();
		assert!(!w.to_xml().contains("img_info"));
		for bad in ["", "AAB", "AABAAZ", "AABPPPx", "aab"] {
			assert_eq!(resources(bad), None, "{bad}");
		}
	}

	#[test]
	fn source_round_trips_through_cdata() {
		let ns = Ns::fixed("sc", "urn:TI.ScriptApp");
		let src = "s = \"a]]>b\" -- <&>\r\nprint(s)";
		let mut w = new_widget(
			Element::new("wdgt").attr_with("xmlns:sc", "urn:TI.ScriptApp"),
			&ns,
			"A1",
			src,
		)
		.unwrap();
		assert!(
			w.to_xml()
				.contains("<![CDATA[s = \"a]]]]><![CDATA[>b\" -- <&>\nprint(s)]]>")
		);
		let back = crate::xml::parse(&w.to_xml()).unwrap().root;
		assert_eq!(read(&back, &ns).source, normalise(src));
		apply(&mut w, &ns, LuaEdit::SetSource("x".into())).unwrap();
		assert_eq!(read(&w, &ns).source, "x");
		assert_eq!(read(&w, &ns).script_version.as_deref(), Some("34013703"));
		assert!(apply(&mut w, &ns, LuaEdit::SetSource("\u{1}".into())).is_err());
	}
}
