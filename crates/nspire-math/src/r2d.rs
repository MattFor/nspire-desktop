//! r2dtotree math ↔ [`MathNode`].
//!
//! TI stores 2D math (Notes math boxes, the Calculator's `sp:auth`, the Program Editor) as `0el`
//! rows inside an r2dtotree document:
//!
//! ```xml
//! <node name="0el"><leaf name="0text">2</leaf><node name="0fraction">((<node name="0el">…</node>)/(<node name="0el">…</node>))</node><leaf name="0text"/></node>
//! ```
//!
//! Structural nodes carry their own linear punctuation, so the text of a row is valid linear text. The decoder
//! uses exactly that, except for fractions, which stay atomic (`x` followed by a fraction template multiplies;
//! the text `x((a)/(b))` would read as a call). Formatting attributes (`fi`, `fs`, `idK`/`ppK`, …), the
//! `mbox` settings of a live math box and saved carets are ignored.
//!
//! The encoder writes the templates seen in TI's documents (`0fraction`, `0power`, `0sqrt`, `0matrix`, `0list`,
//! `0system`, `0mline`, `0paren`); everything else is written as text, which TI parses on load. The Program
//! Editor's own layout (`0mlstatement` with a `0prgm` body) is decoded but not produced: a `Define` with a block
//! is written as its linear text.

use crate::lexer::{self, Tok, Token};
use crate::node::{BinaryOp, BlockKind, MathNode, SQRT};
use crate::parser::{self, ParseError};
use crate::printer::{PrintOptions, Printer, Sink};
use roxmltree::{Document, Node};
use std::fmt;

/// Why an r2dtotree could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum R2dError {
	/// The XML itself is malformed.
	Xml(String),
	/// The tree does not have the expected shape (e.g. a fraction without two rows).
	Structure(String),
	/// The row's text is not valid TI math.
	Parse(ParseError),
}

impl fmt::Display for R2dError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			R2dError::Xml(m) => write!(f, "malformed r2dtotree XML: {m}"),
			R2dError::Structure(m) => write!(f, "unexpected r2dtotree structure: {m}"),
			R2dError::Parse(e) => write!(f, "{e}"),
		}
	}
}

impl std::error::Error for R2dError {}

impl From<ParseError> for R2dError {
	fn from(e: ParseError) -> Self {
		R2dError::Parse(e)
	}
}

/// One top-level math row of an r2dtotree document.
#[derive(Debug, Clone, PartialEq)]
pub struct MathBox {
	/// The row's linear text (its text nodes concatenated), shown as is when it does not decode.
	pub text: String,
	/// The decoded expression; `Ok(None)` for an empty box.
	pub node: Result<Option<MathNode>, R2dError>,
}

/// Decode one row: either a `<node name="0el">` element or an r2dtotree document (its first math row).
/// `Ok(None)` means the row is empty.
///
/// A Program Editor tree (`0mlstatement` with `0prgm`) decodes to `Define …=` with a [`BlockKind::Prgm`]
/// block: the tree does not say whether it is a `Func`; callers that know (`pe:type`) set the kind.
pub fn from_xml(xml: &str) -> Result<Option<MathNode>, R2dError> {
	let doc = document(xml)?;
	let mut rows = Vec::new();
	top_rows(doc.root_element(), &mut rows);
	match rows.first() {
		Some(row) => decode_row(*row),
		None => Ok(None),
	}
}

/// Attributes of one element: the parser compares each with all others, so 100 000 take minutes. TI's elements have
/// fewer than ten.
const ATTRIBUTES_LIMIT: usize = 100;

fn document(xml: &str) -> Result<Document<'_>, R2dError> {
	if too_many_attributes(xml) {
		return Err(R2dError::Xml(format!(
			"an element has more than {ATTRIBUTES_LIMIT} attributes"
		)));
	}
	Document::parse(xml).map_err(|e| R2dError::Xml(e.to_string()))
}

/// Whether an element of `text` has more than [`ATTRIBUTES_LIMIT`] attributes, counted by their quoted values, as in
/// `nspire-tns`.
fn too_many_attributes(text: &str) -> bool {
	let mut rest = text;
	'markup: while let Some(at) = rest.find('<') {
		rest = &rest[at..];
		for (open, close) in [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")] {
			if let Some(inside) = rest.strip_prefix(open) {
				rest = inside.split_once(close).map_or("", |(_, after)| after);
				continue 'markup;
			}
		}
		let mut values = 0;
		loop {
			let Some(at) = rest.find(['>', '"', '\'']) else {
				return false;
			};
			let quote = rest.as_bytes()[at] as char;
			rest = &rest[at + 1..];
			if quote == '>' {
				break;
			}
			values += 1;
			if values > ATTRIBUTES_LIMIT {
				return true;
			}
			rest = rest.split_once(quote).map_or("", |(_, after)| after);
		}
	}
	false
}

/// Every top-level math row of an r2dtotree document, in document order (Notes math boxes, an entry line).
pub fn math_boxes(r2dtotree: &str) -> Result<Vec<MathBox>, R2dError> {
	let doc = document(r2dtotree)?;
	let mut rows = Vec::new();
	top_rows(doc.root_element(), &mut rows);
	Ok(rows
		.into_iter()
		.map(|row| MathBox {
			text: row_text(row),
			node: decode_row(row),
		})
		.collect())
}

/// The `<node name="0el">` row for an expression.
pub fn to_xml(node: &MathNode) -> String {
	row_xml(node, &PrintOptions::default())
}

/// A minimal r2dtotree document holding one math row (the form TI's handheld accepts without format runs).
pub fn to_r2dtotree(node: &MathNode) -> String {
	format!("<r2dtotree>{}</r2dtotree>", to_xml(node))
}

fn is_named(n: Node, name: &str) -> bool {
	n.is_element() && matches!(n.tag_name().name(), "node" | "leaf") && n.attribute("name") == Some(name)
}

fn top_rows<'a, 'i>(n: Node<'a, 'i>, out: &mut Vec<Node<'a, 'i>>) {
	if is_named(n, "0el") {
		out.push(n);
		return;
	}
	for c in n.children() {
		top_rows(c, out);
	}
}

/// Text of a subtree, without math-box settings and carets.
fn row_text(n: Node) -> String {
	let mut s = String::new();
	collect_text(n, &mut s);
	s
}

fn collect_text(n: Node, out: &mut String) {
	for c in n.children() {
		if c.is_text() {
			unescape_into(c.text().unwrap_or_default(), out);
		} else if is_named(c, "0mline") {
			out.push_str(&string_text(c));
		} else if c.is_element() && !matches!(c.tag_name().name(), "mbox" | "cursor" | "formatManager") {
			collect_text(c, out);
		}
	}
}

/// The linear text of a string template, which holds a quote in the string once; the linear text doubles it.
fn string_text(n: Node) -> String {
	let text: String = rows_of(n).into_iter().map(row_text).collect();
	format!("\"{}\"", text.replace('"', "\"\""))
}

/// A piece of a 2D row: linear text, or a finished subtree that stays atomic.
pub(crate) enum Segment {
	Text(String),
	Node(MathNode),
}

fn decode_row(row: Node) -> Result<Option<MathNode>, R2dError> {
	let mut segments = Vec::new();
	collect_segments(row, &mut segments)?;
	Ok(parse_segments(segments)?)
}

/// Parse a row of text runs and atomic subtrees; `Ok(None)` when it holds only blanks.
pub(crate) fn parse_segments(segments: Vec<Segment>) -> Result<Option<MathNode>, ParseError> {
	let empty = segments
		.iter()
		.all(|s| matches!(s, Segment::Text(t) if t.trim().is_empty()));
	if empty {
		return Ok(None);
	}
	if let [Segment::Text(text)] = segments.as_slice() {
		// Plain text keeps its source, which program blocks need.
		return Ok(Some(parser::parse(text)?));
	}
	let mut tokens: Vec<Token> = Vec::new();
	for s in segments {
		match s {
			Segment::Text(t) => tokens.extend(lexer::lex(&t)),
			Segment::Node(n) => tokens.push(Token {
				tok: Tok::Node(n),
				start: 0,
				end: 0,
				space_before: false,
			}),
		}
	}
	Ok(Some(parser::parse_tokens(tokens)?))
}

/// The text run at the end of a row; a new one after a subtree.
fn text_run(out: &mut Vec<Segment>) -> &mut String {
	if !matches!(out.last(), Some(Segment::Text(_))) {
		out.push(Segment::Text(String::new()));
	}
	match out.last_mut() {
		Some(Segment::Text(t)) => t,
		_ => unreachable!("a text run is last"),
	}
}

/// r2dtotree text escapes a backslash as `\\` (`linalgcas\\rank`); `\:` marks a line break and is kept.
fn unescape_into(text: &str, out: &mut String) {
	let mut chars = text.chars().peekable();
	while let Some(c) = chars.next() {
		out.push(c);
		if c == '\\' && chars.peek() == Some(&'\\') {
			chars.next();
		}
	}
}

fn rows_of<'a, 'i>(n: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
	n.children().filter(|c| is_named(*c, "0el")).collect()
}

fn collect_segments(n: Node, out: &mut Vec<Segment>) -> Result<(), R2dError> {
	for c in n.children() {
		if c.is_text() {
			unescape_into(c.text().unwrap_or_default(), text_run(out));
			continue;
		}
		if !c.is_element() || matches!(c.tag_name().name(), "mbox" | "cursor" | "formatManager") {
			continue;
		}
		if is_named(c, "0fraction") {
			let rows = rows_of(c);
			let [num, den] = rows.as_slice() else {
				return Err(R2dError::Structure("fraction without two rows".into()));
			};
			let part = |r: &Node| decode_row(*r)?.ok_or_else(|| R2dError::Structure("empty fraction part".into()));
			out.push(Segment::Node(MathNode::binary(BinaryOp::Div, part(num)?, part(den)?)));
		} else if is_named(c, "0mline") {
			text_run(out).push_str(&string_text(c));
		} else if is_named(c, "0mlstatement") {
			out.push(Segment::Node(statement(c)?));
		} else if is_named(c, "0prgm") {
			out.push(Segment::Node(MathNode::Block {
				kind: BlockKind::Prgm,
				lines: rows_of(c).into_iter().map(row_text).collect(),
			}));
		} else {
			collect_segments(c, out)?;
		}
	}
	Ok(())
}

/// A Program Editor statement: the `Define …=` header row, `\:`, then a row holding the `0prgm` lines.
fn statement(n: Node) -> Result<MathNode, R2dError> {
	let rows = rows_of(n);
	let Some((header, rest)) = rows.split_first() else {
		return Err(R2dError::Structure("empty multi-line statement".into()));
	};
	let program = rest
		.iter()
		.flat_map(|r| r.descendants())
		.find(|d| is_named(*d, "0prgm"))
		.ok_or_else(|| R2dError::Structure("multi-line statement without a program body".into()))?;
	let mut text = row_text(*header);
	text.push_str("\nPrgm");
	for line in rows_of(program) {
		text.push_str("\r:");
		text.push_str(&row_text(line));
	}
	text.push_str("\r:EndPrgm");
	Ok(parser::parse(&text)?)
}

/// Collects one `0el` row: text runs between structural nodes, brackets with their nesting depth.
struct Row {
	xml: String,
	text: String,
	depth: u32,
}

impl Row {
	fn new() -> Self {
		Row {
			xml: String::new(),
			text: String::new(),
			depth: 0,
		}
	}

	/// Close the pending text run; TI puts a text leaf before and after every structural node.
	fn flush(&mut self) {
		if self.text.is_empty() {
			self.xml.push_str("<leaf name=\"0text\"/>");
		} else {
			self.xml.push_str("<leaf name=\"0text\">");
			escape_into(&self.text, &mut self.xml);
			self.xml.push_str("</leaf>");
			self.text.clear();
		}
	}

	fn finish(mut self) -> String {
		self.flush();
		format!("<node name=\"0el\">{}</node>", self.xml)
	}
}

fn escape_into(s: &str, out: &mut String) {
	for c in s.chars() {
		match c {
			'\\' => out.push_str("\\\\"),
			'&' => out.push_str("&amp;"),
			'<' => out.push_str("&lt;"),
			'>' => out.push_str("&gt;"),
			'"' => out.push_str("&quot;"),
			// Character references survive XML line-end normalisation.
			'\r' => out.push_str("&#13;"),
			'\n' => out.push_str("&#10;"),
			_ => out.push(c),
		}
	}
}

fn row_xml(node: &MathNode, o: &PrintOptions) -> String {
	let mut row = Row::new();
	Printer { out: &mut row, o }.node(node);
	row.finish()
}

impl Sink for Row {
	fn text(&mut self, s: &str) {
		self.text.push_str(s);
	}

	fn paren(&mut self, open: bool) {
		self.flush();
		let (data, glyph) = if open {
			self.depth += 1;
			(self.depth - 1, '(')
		} else {
			self.depth = self.depth.saturating_sub(1);
			(self.depth | 0x8000_0000, ')')
		};
		self.xml
			.push_str(&format!("<leaf name=\"0paren\" data=\"{data}\">{glyph}</leaf>"));
	}

	fn atomic_fractions(&self) -> bool {
		true
	}

	fn template(&mut self, n: &MathNode, o: &PrintOptions) -> bool {
		let body = match n {
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} => format!(
				"<node name=\"0fraction\">(({})/({}))</node>",
				row_xml(lhs, o),
				row_xml(rhs, o)
			),
			MathNode::Call { name, args } if name == SQRT && args.len() == 1 => {
				format!("<node name=\"0sqrt\">√({})</node>", row_xml(&args[0], o))
			}
			MathNode::Call { name, args } if name.eq_ignore_ascii_case("system") && !args.is_empty() => {
				let cells: Vec<String> = args.iter().map(|a| row_xml(a, o)).collect();
				format!("<node name=\"0system\">system({})</node>", cells.join(","))
			}
			MathNode::Matrix(rows) if !rows.is_empty() && rows.iter().all(|r| r.len() == rows[0].len()) => {
				let body: Vec<String> = rows
					.iter()
					.map(|r| r.iter().map(|c| row_xml(c, o)).collect::<Vec<_>>().join(","))
					.collect();
				format!(
					"<node name=\"0matrix\" data=\"{}\">[[{}]]</node>",
					rows[0].len(),
					body.join("][")
				)
			}
			MathNode::List(items) => {
				let mut row = Row::new();
				Printer { out: &mut row, o }.list(items);
				format!("<node name=\"0list\">{{{}}}</node>", row.finish())
			}
			MathNode::Str(s) => {
				let mut text = String::new();
				escape_into(s, &mut text);
				format!(
					"<node name=\"0mline\">&quot;<node name=\"0el\"><leaf name=\"0text\">{text}</leaf></node>&quot;</node>"
				)
			}
			_ => return false,
		};
		self.flush();
		self.xml.push_str(&body);
		true
	}

	fn power(&mut self, exponent: &MathNode, o: &PrintOptions) -> bool {
		self.flush();
		self.xml
			.push_str(&format!("<node name=\"0power\">^({})</node>", row_xml(exponent, o)));
		true
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::parse;

	fn round_trip(text: &str) {
		let node = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
		let xml = to_r2dtotree(&node);
		assert_eq!(from_xml(&xml), Ok(Some(node)), "{text} via {xml}");
	}

	#[test]
	fn an_element_with_too_many_attributes_is_refused() {
		let tree = |n: usize| {
			let attributes: String = (0..n).map(|i| format!(" a{i}=\"'>\"")).collect();
			format!(
				"<!-- it's --><r2dtotree{attributes}><node name=\"0el\"><leaf name=\"0text\">2</leaf></node></r2dtotree>"
			)
		};
		let start = std::time::Instant::now();
		assert!(from_xml(&tree(100)).is_ok_and(|n| n.is_some()));
		assert!(from_xml(&tree(100_000)).is_err());
		assert!(math_boxes(&tree(100_000)).is_err());
		assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
	}

	#[test]
	fn decodes_ti_trees() {
		// Shapes copied from TI documents (formatting attributes trimmed).
		let frac = r#"<node name="0el"><leaf name="0text"/><node name="0fraction">((<node name="0el"><leaf name="0text">y2-y1</leaf></node>)/(<node name="0el"><leaf name="0text">x2-x1</leaf></node>))</node><leaf name="0text"/></node>"#;
		assert_eq!(from_xml(frac).ok().flatten(), parse("(y2-y1)/(x2-x1)").ok());
		let sqrt = r#"<node name="0el"><leaf name="0text"/><node name="0sqrt">√(<node name="0el"><leaf name="0text"/><leaf name="0paren" data="0">(</leaf><leaf name="0text">x2-x1</leaf><leaf name="0paren" data="2147483648">)</leaf><leaf name="0text"/><node name="0power">^(<node name="0el"><leaf name="0text">2</leaf></node>)</node><leaf name="0text"/></node>)</node><leaf name="0text"/></node>"#;
		assert_eq!(from_xml(sqrt).ok().flatten(), parse("√((x2-x1)^2)").ok());
		let call = r#"<node name="0el"><leaf name="0text">simultstep</leaf><leaf name="0paren" data="0">(</leaf><leaf name="0text"/><node name="0matrix" data="2">[[<node name="0el"><leaf name="0text">1</leaf></node>,<node name="0el"><leaf name="0text">2</leaf></node>][<node name="0el"><leaf name="0text">3</leaf></node>,<node name="0el"><leaf name="0text">4</leaf></node>]]</node><leaf name="0text">,</leaf><node name="0matrix" data="1">[[<node name="0el"><leaf name="0text">2</leaf><node name="0power">^(<node name="0el"><leaf name="0text">n</leaf></node>)</node><leaf name="0text"/></node>][<node name="0el"><leaf name="0text">1</leaf></node>]]</node><leaf name="0text"/><leaf name="0paren" data="2147483648">)</leaf><leaf name="0text"/></node>"#;
		assert_eq!(
			from_xml(call).ok().flatten(),
			parse("simultstep([[1,2][3,4]],[[2^n][1]])").ok()
		);
		// A subscript drawn as a one-cell matrix with single brackets.
		let index = r#"<node name="0el"><leaf name="0text">constlist</leaf><node name="0matrix" data="1">[<node name="0el"><leaf name="0text">ñ</leaf></node>]</node><leaf name="0text"/></node>"#;
		assert_eq!(from_xml(index).ok().flatten(), parse("constlist[ñ]").ok());
		let list = r#"<node name="0el"><leaf name="0text"/><node name="0list">{<node name="0el"><leaf name="0text">1,2,3</leaf></node>}</node><leaf name="0text"/></node>"#;
		assert_eq!(from_xml(list).ok().flatten(), parse("{1,2,3}").ok());
		let string = r#"<node name="0el"><leaf name="0text">select</leaf><leaf name="0paren" data="0">(</leaf><leaf name="0text">List,</leaf><node name="0mline">"<node name="0el"><leaf name="0text">boolean_expr(x)</leaf></node>"</node><leaf name="0text"/><leaf name="0paren" data="2147483648">)</leaf><leaf name="0text"/></node>"#;
		assert_eq!(
			from_xml(string).ok().flatten(),
			parse("select(List,\"boolean_expr(x)\")").ok()
		);
		let library = r#"<node name="0el"><leaf name="0text">linalgcas\\rank</leaf><leaf name="0paren" data="0">(</leaf><leaf name="0paren" data="2147483648">)</leaf></node>"#;
		assert_eq!(from_xml(library).ok().flatten(), parse("linalgcas\\rank()").ok());
	}

	#[test]
	fn a_string_template_holds_a_quote_once() {
		let xml = r#"<node name="0el"><leaf name="0text"/><node name="0mline">"<node name="0el"><leaf name="0text">say "hi"</leaf></node>"</node><leaf name="0text">&amp;x</leaf></node>"#;
		let node = parse(r#""say ""hi"""&x"#).expect("valid");
		assert_eq!(from_xml(xml), Ok(Some(node.clone())));
		assert_eq!(to_xml(&node).replace("&quot;", "\""), xml);
		assert_eq!(math_boxes(xml).expect("valid")[0].text, r#""say ""hi"""&x"#);
		// A string of quotes only, and one in the text of a row, as 1.0 wrote it.
		let node = parse(r#"{"""","a"}"#).expect("valid");
		assert_eq!(from_xml(&to_xml(&node)), Ok(Some(node)));
		let xml = r#"<node name="0el"><leaf name="0text">"say ""hi"""</leaf></node>"#;
		assert_eq!(from_xml(xml).ok().flatten(), parse(r#""say ""hi""""#).ok());
	}

	#[test]
	fn fraction_after_name_multiplies() {
		let xml = r#"<node name="0el"><leaf name="0text">x</leaf><node name="0fraction">((<node name="0el"><leaf name="0text">a</leaf></node>)/(<node name="0el"><leaf name="0text">b</leaf></node>))</node><leaf name="0text"/></node>"#;
		assert_eq!(from_xml(xml).ok().flatten(), parse("x*(a/b)").ok());
	}

	#[test]
	fn math_box_settings_and_empty_rows() {
		let doc = r#"<r2dtotree><node name="1doc"><node name="1para"><node name="1rtline"><leaf name="1word">Slope </leaf><node name="0el" flags="8"><mbox><attr iomode="1"/><out><err>0</err></out></mbox><node name="0el"><leaf name="0text">m=2</leaf></node></node><node name="0el"><leaf name="0text"><cursor index="0"/></leaf></node></node></node></node></r2dtotree>"#;
		let boxes = math_boxes(doc).expect("valid document");
		assert_eq!(boxes.len(), 2);
		assert_eq!(boxes[0].text, "m=2");
		assert_eq!(boxes[0].node, Ok(parse("m=2").ok()));
		assert_eq!(boxes[1].node, Ok(None));
	}

	#[test]
	fn program_editor_tree() {
		let xml = r#"<node name="0el"><leaf name="0text"/><node name="0mlstatement"><node name="0el"><leaf name="0text">Define LibPub f</leaf><leaf name="0paren" data="0">(</leaf><leaf name="0text">a</leaf><leaf name="0paren" data="2147483648">)</leaf><leaf name="0text">=</leaf></node>\:<node name="0el"><leaf name="0text"/><node name="0prgm"><node name="0el"><leaf name="0text">©note: here</leaf></node><node name="0el"><leaf name="0text">Disp a</leaf></node></node></node></node></node>"#;
		assert_eq!(
			from_xml(xml).ok().flatten(),
			parse("Define LibPub f(a)=\nPrgm\r:©note: here\r:Disp a\r:EndPrgm").ok()
		);
	}

	#[test]
	fn encoder_writes_templates() {
		let xml = to_xml(&parse("2/(3+x)^2").expect("valid"));
		assert!(xml.contains("<node name=\"0fraction\">"));
		assert!(xml.contains("<leaf name=\"0paren\" data=\"0\">(</leaf>"));
		assert!(xml.contains("<leaf name=\"0paren\" data=\"2147483648\">)</leaf>"));
		assert!(xml.contains("<node name=\"0power\">^("));
		let nested = to_xml(&parse("f(g(x))").expect("valid"));
		assert!(nested.contains("data=\"1\""));
		assert!(nested.contains("data=\"2147483649\""));
	}

	#[test]
	fn encoder_round_trips() {
		for text in [
			"2/(3+x)^2",
			"√(b^2-4*a*c)",
			"x=(−b+√(b^2-4*a*c))/(2*a)",
			"[[1,2/3][x^2,√(2)]]",
			"{1,2/3,\"a<b&c\"}",
			"system(x+y=1,x-y=2)",
			"solve(x^2=2,x)|x>0",
			"(a/b)^2",
			"−(a/b)",
			"f(g(h(x)))",
			"Define f(x)=x^2",
			"ℯ^(−x^2/2)",
			"\u{F008}(x^3,x)",
			"linalgcas\\rank(m)",
			"Define f(x)=Func\r:Local a\r:Return x\r:EndFunc",
		] {
			round_trip(text);
		}
	}

	#[test]
	fn malformed_input_is_an_error() {
		assert!(matches!(from_xml("<node"), Err(R2dError::Xml(_))));
		let bad = r#"<node name="0el"><node name="0fraction">((<node name="0el"><leaf name="0text">1</leaf></node>))</node></node>"#;
		assert!(matches!(from_xml(bad), Err(R2dError::Structure(_))));
		let unparsable = r#"<node name="0el"><leaf name="0text">1+</leaf></node>"#;
		assert!(matches!(from_xml(unparsable), Err(R2dError::Parse(_))));
	}
}
