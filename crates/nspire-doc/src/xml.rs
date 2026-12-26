//! A lossless XML DOM: [`parse`] followed by [`XmlDoc::to_xml`] gives back the input byte for byte.
//!
//! Element and attribute names are kept as written (`prefix:local`), attribute values and text as escaped in
//! the source (`&lt;`, `&#13;` stay literal), CDATA sections apart from text, and the whitespace inside tags
//! that TIXC never produces but a plain-ZIP document might. Comments, processing instructions after the
//! declaration and DOCTYPE are refused: a `.tns` entry cannot carry them (spec section 4.5).
//!
//! The tree stays re-parseable after edits as long as two text nodes are never made adjacent and an element with
//! children is not marked self-closing; the typed views keep both rules.

use std::borrow::Cow;
use std::fmt;

/// Deepest element nesting accepted; TI documents stay far below it.
pub const MAX_DEPTH: usize = 256;

/// Most elements, attributes and texts in one document, all entries together. Each takes about 200 bytes here but
/// as few as 4 in the file. TI's pages use 11 bytes or more for each, so [`nspire_tns::MAX_XML`] of them stay below.
pub(crate) const MAX_ITEMS: usize = 12_000_000;

/// Why XML text could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlError {
	/// Byte offset of the problem.
	pub offset: usize,
	/// What is wrong.
	pub reason: &'static str,
}

impl fmt::Display for XmlError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{} at byte {}", self.reason, self.offset)
	}
}

impl std::error::Error for XmlError {}

/// A parsed XML document: the text before the root element, the root, and the text after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlDoc {
	/// Everything before the root element, normally `<?xml version="1.0" encoding="UTF-8" ?>`.
	pub prolog: String,
	/// The root element.
	pub root: Element,
	/// Whitespace after the root element.
	pub epilog: String,
}

/// A child of an element.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Node {
	/// An element.
	Element(Element),
	/// Character data exactly as written, entity references included (`a &lt; b`).
	Text(String),
	/// The contents of a CDATA section, without `<![CDATA[` and `]]>`.
	CData(String),
}

/// An element with its attributes and children in document order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Element {
	/// Qualified name as written, e.g. `sp:erow`.
	pub name: String,
	/// Attributes in document order.
	pub attrs: Vec<Attr>,
	/// Children in document order.
	pub children: Vec<Node>,
	/// Written as `<name/>` rather than `<name></name>`; only honoured while there are no children.
	pub self_closing: bool,
	end_space: String,
	close_space: String,
}

/// An attribute; `value` is kept as written, entity references included.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Attr {
	/// Qualified name as written, e.g. `xmlns:sp`.
	pub name: String,
	/// Value exactly as written between the quotes.
	pub value: String,
	lead: String,
	eq: String,
	quote: char,
}

impl Attr {
	/// A new attribute holding `value`, escaped.
	pub fn new(name: &str, value: &str) -> Attr {
		Attr {
			name: name.to_owned(),
			value: escape(value).into_owned(),
			lead: " ".into(),
			eq: "=".into(),
			quote: '"',
		}
	}
}

/// Parses XML text losslessly.
///
/// # Errors
/// [`XmlError`] for text that is not well-formed XML, holds comments, DOCTYPE or processing instructions other
/// than a leading declaration, nests deeper than [`MAX_DEPTH`], or holds more than 12 000 000 items.
pub fn parse(xml: &str) -> Result<XmlDoc, XmlError> {
	parse_within(xml, &mut { MAX_ITEMS })
}

/// As [`parse`], but takes each item from `room`, which the entries of one document share.
pub(crate) fn parse_within(xml: &str, room: &mut usize) -> Result<XmlDoc, XmlError> {
	let mut p = Parser { s: xml, pos: 0, room };
	p.space();
	if p.rest().starts_with("<?xml") {
		let end = p.find("?>").ok_or(p.err("unterminated XML declaration"))?;
		p.pos = end + 2;
		p.space();
	}
	let prolog = xml[..p.pos].to_owned();
	if !p.rest().starts_with('<') || p.rest().starts_with("<!") || p.rest().starts_with("<?") {
		return Err(p.err("expected the root element"));
	}
	let root = p.element(1)?;
	let tail = p.space();
	if p.pos != xml.len() {
		return Err(p.err("content after the root element"));
	}
	Ok(XmlDoc {
		prolog,
		root,
		epilog: tail.to_owned(),
	})
}

impl XmlDoc {
	/// The document as XML text.
	pub fn to_xml(&self) -> String {
		let mut out = String::with_capacity(self.prolog.len() + 256);
		out.push_str(&self.prolog);
		self.root.write(&mut out);
		out.push_str(&self.epilog);
		out
	}
}

impl Node {
	/// A text node holding `text`, escaped.
	pub fn text(text: &str) -> Node {
		Node::Text(escape(text).into_owned())
	}

	/// The element, if this is one.
	pub fn as_element(&self) -> Option<&Element> {
		match self {
			Node::Element(e) => Some(e),
			_ => None,
		}
	}

	/// The element, if this is one.
	pub fn as_element_mut(&mut self) -> Option<&mut Element> {
		match self {
			Node::Element(e) => Some(e),
			_ => None,
		}
	}

	fn write(&self, out: &mut String) {
		match self {
			Node::Element(e) => e.write(out),
			Node::Text(t) => out.push_str(t),
			Node::CData(c) => {
				out.push_str("<![CDATA[");
				out.push_str(c);
				out.push_str("]]>");
			}
		}
	}
}

impl Element {
	/// The elements, attributes and texts from here down, as [`parse_within`] counts them.
	pub(crate) fn items(&self) -> usize {
		let below = |n: &Node| match n {
			Node::Element(e) => e.items(),
			Node::Text(_) | Node::CData(_) => 1,
		};
		1 + self.attrs.len() + self.children.iter().map(below).sum::<usize>()
	}

	/// An element without attributes or children, written `<name></name>`.
	pub fn new(name: &str) -> Element {
		Element {
			name: name.to_owned(),
			attrs: Vec::new(),
			children: Vec::new(),
			self_closing: false,
			end_space: String::new(),
			close_space: String::new(),
		}
	}

	/// An element holding `text` (escaped); empty text gives `<name></name>`.
	pub fn with_text(name: &str, text: &str) -> Element {
		let mut e = Element::new(name);
		e.set_text(text);
		e
	}

	/// Builder: adds an attribute.
	pub fn attr_with(mut self, name: &str, value: &str) -> Element {
		self.set_attr(name, value);
		self
	}

	/// Builder: appends a child element.
	pub fn child_with(mut self, child: Element) -> Element {
		self.children.push(Node::Element(child));
		self
	}

	/// Builder: marks the element self-closing (`<name/>`).
	pub fn closed(mut self) -> Element {
		self.self_closing = true;
		self
	}

	/// The part of the name after the prefix.
	pub fn local_name(&self) -> &str {
		self.name.rsplit_once(':').map_or(&self.name, |(_, l)| l)
	}

	/// An attribute's value, entity references decoded.
	pub fn attr(&self, name: &str) -> Option<Cow<'_, str>> {
		self.attrs.iter().find(|a| a.name == name).map(|a| unescape(&a.value))
	}

	/// Sets an attribute (escaped), keeping its position when it exists.
	pub fn set_attr(&mut self, name: &str, value: &str) {
		match self.attrs.iter_mut().find(|a| a.name == name) {
			Some(a) => a.value = escape(value).into_owned(),
			None => self.attrs.push(Attr::new(name, value)),
		}
	}

	/// The text of the direct text and CDATA children, entity references decoded.
	pub fn text(&self) -> String {
		let mut out = String::new();
		for c in &self.children {
			match c {
				Node::Text(t) => out.push_str(&unescape(t)),
				Node::CData(t) => out.push_str(t),
				Node::Element(_) => {}
			}
		}
		out
	}

	/// Replaces the children with `text`, escaped; a self-closing element stays so while the text is empty.
	pub fn set_text(&mut self, text: &str) {
		self.children.clear();
		if !text.is_empty() {
			self.children.push(Node::text(text));
		}
	}

	/// The child elements.
	pub fn elements(&self) -> impl Iterator<Item = &Element> {
		self.children.iter().filter_map(Node::as_element)
	}

	/// The child elements with their index in [`Element::children`].
	pub fn indexed_elements(&self) -> impl Iterator<Item = (usize, &Element)> {
		self.children
			.iter()
			.enumerate()
			.filter_map(|(i, c)| c.as_element().map(|e| (i, e)))
	}

	/// The first child element with this qualified name.
	pub fn child(&self, name: &str) -> Option<&Element> {
		self.elements().find(|e| e.name == name)
	}

	/// The node at a path of child indices below this element (`[]` is not a node: use the element itself).
	pub fn node(&self, path: &[usize]) -> Option<&Node> {
		let (&last, parents) = path.split_last()?;
		self.element(parents)?.children.get(last)
	}

	/// The element at a path of child indices; `[]` is this element.
	pub fn element(&self, path: &[usize]) -> Option<&Element> {
		let mut e = self;
		for &i in path {
			e = e.children.get(i)?.as_element()?;
		}
		Some(e)
	}

	/// The element at a path of child indices; `[]` is this element.
	pub fn element_mut(&mut self, path: &[usize]) -> Option<&mut Element> {
		let mut e = self;
		for &i in path {
			e = e.children.get_mut(i)?.as_element_mut()?;
		}
		Some(e)
	}

	/// Whether the start tags (name, attributes, form) are identical.
	pub(crate) fn same_tag(&self, other: &Element) -> bool {
		self.name == other.name
			&& self.attrs == other.attrs
			&& self.self_closing == other.self_closing
			&& self.end_space == other.end_space
			&& self.close_space == other.close_space
	}

	/// The element without its children.
	pub(crate) fn tag(&self) -> Element {
		Element {
			name: self.name.clone(),
			attrs: self.attrs.clone(),
			children: Vec::new(),
			self_closing: self.self_closing,
			end_space: self.end_space.clone(),
			close_space: self.close_space.clone(),
		}
	}

	/// Takes the start tag of `tag`, keeping the children; returns the old start tag.
	pub(crate) fn swap_tag(&mut self, tag: Element) -> Element {
		let old = self.tag();
		self.name = tag.name;
		self.attrs = tag.attrs;
		self.self_closing = tag.self_closing;
		self.end_space = tag.end_space;
		self.close_space = tag.close_space;
		old
	}

	/// The element as XML text.
	pub fn to_xml(&self) -> String {
		let mut out = String::new();
		self.write(&mut out);
		out
	}

	fn write(&self, out: &mut String) {
		out.push('<');
		out.push_str(&self.name);
		for a in &self.attrs {
			out.push_str(&a.lead);
			out.push_str(&a.name);
			out.push_str(&a.eq);
			out.push(a.quote);
			out.push_str(&a.value);
			out.push(a.quote);
		}
		out.push_str(&self.end_space);
		if self.self_closing && self.children.is_empty() {
			out.push_str("/>");
			return;
		}
		out.push('>');
		for c in &self.children {
			c.write(out);
		}
		out.push_str("</");
		out.push_str(&self.name);
		out.push_str(&self.close_space);
		out.push('>');
	}
}

/// Escapes text the way TI's writer does: `& < > " '` as entities and CR as `&#13;`.
pub fn escape(text: &str) -> Cow<'_, str> {
	if !text.contains(['&', '<', '>', '"', '\'', '\r']) {
		return Cow::Borrowed(text);
	}
	let mut out = String::with_capacity(text.len() + 16);
	for c in text.chars() {
		match c {
			'&' => out.push_str("&amp;"),
			'<' => out.push_str("&lt;"),
			'>' => out.push_str("&gt;"),
			'"' => out.push_str("&quot;"),
			'\'' => out.push_str("&apos;"),
			'\r' => out.push_str("&#13;"),
			c => out.push(c),
		}
	}
	Cow::Owned(out)
}

/// Decodes the predefined entities and character references; anything else is kept literally.
pub fn unescape(raw: &str) -> Cow<'_, str> {
	if !raw.contains('&') {
		return Cow::Borrowed(raw);
	}
	let mut out = String::with_capacity(raw.len());
	let mut rest = raw;
	while let Some(at) = rest.find('&') {
		out.push_str(&rest[..at]);
		rest = &rest[at..];
		match reference(rest) {
			Some((c, len)) => {
				out.push(c);
				rest = &rest[len..];
			}
			None => {
				out.push('&');
				rest = &rest[1..];
			}
		}
	}
	out.push_str(rest);
	Cow::Owned(out)
}

/// Whether XML 1.0 can carry this character at all.
pub fn is_xml_char(c: char) -> bool {
	matches!(c, '\t' | '\n' | '\r' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

/// The character a reference at the start of `s` stands for, and the reference's length.
fn reference(s: &str) -> Option<(char, usize)> {
	// ';' is ASCII, so the slices below stay on character boundaries.
	let end = s.bytes().take(12).position(|b| b == b';')?;
	let body = &s[1..end];
	let c = match body {
		"lt" => '<',
		"gt" => '>',
		"amp" => '&',
		"quot" => '"',
		"apos" => '\'',
		_ => {
			let code = match body.strip_prefix("#x") {
				Some(hex) if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) => {
					u32::from_str_radix(hex, 16).ok()?
				}
				Some(_) => return None,
				None => {
					let dec = body.strip_prefix('#')?;
					if dec.is_empty() || !dec.bytes().all(|b| b.is_ascii_digit()) {
						return None;
					}
					dec.parse().ok()?
				}
			};
			char::from_u32(code).filter(|&c| is_xml_char(c))?
		}
	};
	Some((c, end + 1))
}

struct Parser<'a, 'r> {
	s: &'a str,
	pos: usize,
	room: &'r mut usize,
}

impl<'a> Parser<'a, '_> {
	fn take(&mut self) -> Result<(), XmlError> {
		*self.room = self
			.room
			.checked_sub(1)
			.ok_or(self.err("too many elements and attributes"))?;
		Ok(())
	}

	fn rest(&self) -> &'a str {
		&self.s[self.pos..]
	}

	fn err(&self, reason: &'static str) -> XmlError {
		XmlError {
			offset: self.pos,
			reason,
		}
	}

	fn find(&self, pat: &str) -> Option<usize> {
		self.rest().find(pat).map(|i| self.pos + i)
	}

	fn peek(&self) -> Option<u8> {
		self.s.as_bytes().get(self.pos).copied()
	}

	fn space(&mut self) -> &'a str {
		let start = self.pos;
		while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
			self.pos += 1;
		}
		&self.s[start..self.pos]
	}

	fn name(&mut self) -> Result<&'a str, XmlError> {
		let start = self.pos;
		while let Some(b) = self.peek() {
			if matches!(
				b,
				b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'>' | b'<' | b'=' | b'"' | b'\'' | b'&'
			) {
				break;
			}
			self.pos += 1;
		}
		let name = &self.s[start..self.pos];
		if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') {
			return Err(XmlError {
				offset: start,
				reason: "invalid name",
			});
		}
		Ok(name)
	}

	/// Checks character data (text or an attribute value) up to `end`: valid references, XML characters only.
	fn check_data(&self, start: usize, end: usize) -> Result<(), XmlError> {
		let data = &self.s[start..end];
		for (i, c) in data.char_indices() {
			let bad = if c == '&' {
				reference(&data[i..]).is_none()
			} else {
				!is_xml_char(c)
			};
			if bad {
				return Err(XmlError {
					offset: start + i,
					reason: if c == '&' {
						"invalid entity reference"
					} else {
						"character not allowed in XML"
					},
				});
			}
		}
		Ok(())
	}

	fn element(&mut self, depth: usize) -> Result<Element, XmlError> {
		if depth > MAX_DEPTH {
			return Err(self.err("elements nested too deeply"));
		}
		self.take()?;
		self.pos += 1; // '<'
		let mut e = Element::new(self.name()?);
		loop {
			let ws = self.space();
			match self.peek() {
				Some(b'/') => {
					if !self.rest().starts_with("/>") {
						return Err(self.err("expected />"));
					}
					self.pos += 2;
					e.end_space = ws.to_owned();
					e.self_closing = true;
					return Ok(e);
				}
				Some(b'>') => {
					self.pos += 1;
					e.end_space = ws.to_owned();
					break;
				}
				Some(_) if !ws.is_empty() => e.attrs.push(self.attribute(ws)?),
				_ => return Err(self.err("malformed start tag")),
			}
		}
		loop {
			let rest = self.rest();
			if rest.starts_with("</") {
				self.pos += 2;
				if self.name()? != e.name {
					return Err(self.err("mismatched end tag"));
				}
				e.close_space = self.space().to_owned();
				if self.peek() != Some(b'>') {
					return Err(self.err("malformed end tag"));
				}
				self.pos += 1;
				return Ok(e);
			} else if let Some(body) = rest.strip_prefix("<![CDATA[") {
				let len = body.find("]]>").ok_or(self.err("unterminated CDATA section"))?;
				let start = self.pos + 9;
				if let Some(i) = body[..len].find(|c| !is_xml_char(c)) {
					return Err(XmlError {
						offset: start + i,
						reason: "character not allowed in XML",
					});
				}
				self.take()?;
				e.children.push(Node::CData(body[..len].to_owned()));
				self.pos = start + len + 3;
			} else if rest.starts_with("<!") || rest.starts_with("<?") {
				return Err(self.err("comments, DOCTYPE and processing instructions are not supported"));
			} else if rest.starts_with('<') {
				let mut child = self.element(depth + 1)?;
				// A `Vec` makes room for four at once; most elements hold one child, of 128 bytes.
				child.children.shrink_to_fit();
				child.attrs.shrink_to_fit();
				e.children.push(Node::Element(child));
			} else if rest.is_empty() {
				return Err(self.err("unclosed element"));
			} else {
				let len = rest.find('<').unwrap_or(rest.len());
				self.check_data(self.pos, self.pos + len)?;
				self.take()?;
				e.children.push(Node::Text(rest[..len].to_owned()));
				self.pos += len;
			}
		}
	}

	fn attribute(&mut self, lead: &str) -> Result<Attr, XmlError> {
		self.take()?;
		let name = self.name()?;
		let eq_start = self.pos;
		self.space();
		if self.peek() != Some(b'=') {
			return Err(self.err("expected ="));
		}
		self.pos += 1;
		self.space();
		let eq = &self.s[eq_start..self.pos];
		let quote = match self.peek() {
			Some(q @ (b'"' | b'\'')) => q,
			_ => return Err(self.err("expected a quoted attribute value")),
		};
		self.pos += 1;
		let len = self
			.rest()
			.find(char::from(quote))
			.ok_or(self.err("unterminated attribute value"))?;
		let value = &self.s[self.pos..self.pos + len];
		if value.contains('<') {
			return Err(self.err("< in attribute value"));
		}
		self.check_data(self.pos, self.pos + len)?;
		self.pos += len + 1;
		Ok(Attr {
			name: name.to_owned(),
			value: value.to_owned(),
			lead: lead.to_owned(),
			eq: eq.to_owned(),
			quote: char::from(quote),
		})
	}
}

/// The namespace an application's elements live in, by the prefix its widget declares (spec section 6.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ns {
	prefix: String,
	uri: &'static str,
}

impl Ns {
	/// The namespace `uri` as declared on `widget` (`xmlns:p="uri"`, or a default `xmlns="uri"`).
	pub(crate) fn of(widget: &Element, uri: &'static str) -> Option<Ns> {
		widget.attrs.iter().find_map(|a| {
			let prefix = if a.name == "xmlns" {
				""
			} else {
				a.name.strip_prefix("xmlns:")?
			};
			(unescape(&a.value) == uri).then(|| Ns {
				prefix: prefix.to_owned(),
				uri,
			})
		})
	}

	/// A namespace with a fixed prefix, for new widgets.
	pub(crate) fn fixed(prefix: &str, uri: &'static str) -> Ns {
		Ns {
			prefix: prefix.to_owned(),
			uri,
		}
	}

	pub(crate) fn uri(&self) -> &'static str {
		self.uri
	}

	pub(crate) fn prefix(&self) -> &str {
		&self.prefix
	}

	/// The qualified name of `local` in this namespace.
	pub(crate) fn name(&self, local: &str) -> String {
		if self.prefix.is_empty() {
			local.to_owned()
		} else {
			format!("{}:{local}", self.prefix)
		}
	}

	/// Whether `e` is `local` in this namespace (an element redeclaring the prefix is in another one).
	pub(crate) fn is(&self, e: &Element, local: &str) -> bool {
		// No strings are built: a full spreadsheet page asks this some 400 000 times. Most names differ in length.
		let colon = usize::from(!self.prefix.is_empty());
		e.name.len() == self.prefix.len() + colon + local.len()
			&& self.after_prefix(&e.name) == Some(local)
			&& self.holds(e)
	}

	/// The name of `e` in this namespace, where [`Ns::is`] holds for it.
	pub(crate) fn local<'e>(&self, e: &'e Element) -> Option<&'e str> {
		self.after_prefix(&e.name).filter(|_| self.holds(e))
	}

	fn after_prefix<'e>(&self, name: &'e str) -> Option<&'e str> {
		match self.prefix.is_empty() {
			true => Some(name),
			false => name.strip_prefix(&self.prefix)?.strip_prefix(':'),
		}
	}

	/// Whether the prefix still means this namespace on `e`.
	fn holds(&self, e: &Element) -> bool {
		let declares = |name: &str| match self.prefix.is_empty() {
			true => name == "xmlns",
			false => name.strip_prefix("xmlns:") == Some(self.prefix.as_str()),
		};
		let decl = e.attrs.iter().find(|a| declares(&a.name));
		decl.is_none_or(|a| unescape(&a.value) == self.uri)
	}

	/// The first child `local` of `e` and its index in `e.children`.
	pub(crate) fn find<'e>(&self, e: &'e Element, local: &str) -> Option<(usize, &'e Element)> {
		e.indexed_elements().find(|(_, c)| self.is(c, local))
	}

	/// The first child `local` of `e`.
	pub(crate) fn child<'e>(&self, e: &'e Element, local: &str) -> Option<&'e Element> {
		self.find(e, local).map(|(_, c)| c)
	}

	/// The text of child `local`, decoded.
	pub(crate) fn text(&self, e: &Element, local: &str) -> Option<String> {
		self.child(e, local).map(Element::text)
	}

	/// The children `local` of `e`.
	pub(crate) fn children<'e>(&self, e: &'e Element, local: &'e str) -> impl Iterator<Item = &'e Element> + 'e {
		let ns = self.clone();
		e.elements().filter(move |c| ns.is(c, local))
	}

	/// A new element `local` holding `text`.
	pub(crate) fn text_element(&self, local: &str, text: &str) -> Element {
		Element::with_text(&self.name(local), text)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use proptest::prelude::*;

	#[test]
	fn round_trips_exactly() {
		for xml in [
			"<?xml version=\"1.0\" encoding=\"UTF-8\" ?><a x=\"1\" y='2'><b/><c></c>t &lt; &#13;<![CDATA[<x>&]]></a>",
			"<a\n  x = \"1\"\t/>",
			"  <?xml version=\"1.0\"?>\n<r><e t=\"1\" f=\"0\"><n>x</n><v>{1,2}</v></e>>raw</r >\n",
			"<p:a xmlns:p=\"urn:x\"><p:b xmlns:p=\"urn:y\">é∑\u{1F600}</p:b></p:a>",
		] {
			let doc = parse(xml).unwrap();
			assert_eq!(doc.to_xml(), xml);
		}
	}

	#[test]
	fn rejects_malformed() {
		for bad in [
			"",
			"text",
			"<a>",
			"<a></b>",
			"<a x=1/>",
			"<a x=\"1\"y=\"2\"/>",
			"<a>&bogus;</a>",
			"<a>&#0;</a>",
			"<a><!-- c --></a>",
			"<!DOCTYPE a><a/>",
			"<a/><b/>",
			"<a x=\"<\"/>",
			"<a>\u{1}</a>",
			"<a><![CDATA[x</a>",
		] {
			assert!(parse(bad).is_err(), "{bad:?}");
		}
		let deep = format!("{}{}", "<a>".repeat(MAX_DEPTH + 1), "</a>".repeat(MAX_DEPTH + 1));
		assert_eq!(parse(&deep).unwrap_err().reason, "elements nested too deeply");
	}

	#[test]
	fn elements_keep_no_spare_room() {
		fn spare(e: &Element) -> usize {
			let own = e.children.capacity() - e.children.len() + e.attrs.capacity() - e.attrs.len();
			own + e.elements().map(spare).sum::<usize>()
		}
		let dom = parse("<a><b x=\"1\">1</b><b><c>2</c><c>3</c><c>4</c><c>5</c><c>6</c></b></a>").unwrap();
		assert_eq!(dom.root.elements().map(spare).sum::<usize>(), 0);
	}

	#[test]
	fn entries_share_one_budget() {
		// Two elements, an attribute, a text and a CDATA section.
		let xml = "<a x=\"1\"><b/>t<![CDATA[c]]></a>";
		let mut room = 8;
		assert_eq!(parse_within(xml, &mut room).unwrap().root.items(), 5);
		assert_eq!(room, 3);
		assert_eq!(
			parse_within(xml, &mut room).unwrap_err().reason,
			"too many elements and attributes"
		);
	}

	#[test]
	fn text_and_attributes_decode_and_encode() {
		let doc = parse("<a v=\"&quot;x&apos;\">1 &amp; 2&#13;:&#x41;<![CDATA[&lt;]]></a>").unwrap();
		assert_eq!(doc.root.text(), "1 & 2\r:A&lt;");
		assert_eq!(doc.root.attr("v").as_deref(), Some("\"x'"));
		let mut e = Element::new("t");
		e.set_text("a<b>&\"'\r\n");
		assert_eq!(e.to_xml(), "<t>a&lt;b&gt;&amp;&quot;&apos;&#13;\n</t>");
		e.set_attr("k", "<&>");
		assert_eq!(e.attr("k").as_deref(), Some("<&>"));
		assert_eq!(unescape("&unknown; &#xZZ; &"), "&unknown; &#xZZ; &");
	}

	#[test]
	fn namespaces_resolve_by_declaration() {
		let doc = parse(
			"<wdgt xmlns:tb=\"urn:tabulator\"><tb:table/><tb:functiontable xmlns:tb=\"urn:TI.FunctionTable\"/></wdgt>",
		)
		.unwrap();
		let ns = Ns::of(&doc.root, "urn:tabulator").unwrap();
		assert!(ns.child(&doc.root, "table").is_some());
		assert!(ns.child(&doc.root, "functiontable").is_none());
		let other = parse("<wdgt xmlns:q=\"urn:tabulator\"><q:table/></wdgt>").unwrap();
		assert_eq!(Ns::of(&other.root, "urn:tabulator").unwrap().name("table"), "q:table");
		assert!(Ns::of(&other.root, "urn:none").is_none());
	}

	fn name() -> impl Strategy<Value = String> {
		"[a-z]{1,3}(:[a-z]{1,3})?"
	}

	fn text() -> impl Strategy<Value = String> {
		"[a-z <>&\"'\r\n\té∑]{1,8}"
	}

	fn tree() -> impl Strategy<Value = Element> {
		let leaf = (name(), proptest::collection::vec((name(), text()), 0..3), any::<bool>()).prop_map(
			|(n, attrs, closed)| {
				let mut e = Element::new(&n);
				for (k, v) in attrs {
					e.set_attr(&k, &v);
				}
				e.self_closing = closed;
				e
			},
		);
		leaf.prop_recursive(5, 48, 6, |inner| {
			(
				inner.clone(),
				proptest::collection::vec(
					prop_oneof![
						inner.prop_map(Node::Element),
						text().prop_map(|t| Node::text(&t)),
						"[a-z<&]{0,5}".prop_map(Node::CData)
					],
					0..6,
				),
			)
				.prop_map(|(mut e, kids)| {
					// Adjacent text nodes would merge on re-parse.
					for k in kids {
						let after_text = matches!(e.children.last(), Some(Node::Text(_)));
						if !(after_text && matches!(k, Node::Text(_))) {
							e.children.push(k);
						}
					}
					e
				})
		})
	}

	proptest! {
		#[test]
		fn random_trees_reparse_identically(root in tree()) {
			let doc = XmlDoc { prolog: String::new(), root, epilog: String::new() };
			let text = doc.to_xml();
			let back = parse(&text).unwrap();
			prop_assert_eq!(back.to_xml(), text);
			let mut want = doc.clone();
			normalise(&mut want.root);
			prop_assert_eq!(back, want);
		}

		#[test]
		fn garbage_never_panics(s in "[<>/a-z=\"'&;#!\\[\\]? ]{0,40}") {
			if let Ok(doc) = parse(&s) {
				prop_assert_eq!(doc.to_xml(), s);
			}
		}
	}

	/// What the parser makes of a hand-built tree: self-closing only without children.
	fn normalise(e: &mut Element) {
		if !e.children.is_empty() {
			e.self_closing = false;
		}
		for c in &mut e.children {
			if let Node::Element(c) = c {
				normalise(c);
			}
		}
	}
}
