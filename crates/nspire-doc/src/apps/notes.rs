//! Notes (`TI.Notepad`, spec section 7.1): rich text paragraphs with live math boxes and images, stored as an
//! r2dtotree document escaped into `np:fmtxt`.
//!
//! Edits work paragraph by paragraph: paragraphs that are not touched keep their XML exactly (layout lines,
//! format runs, saved caret); an edited paragraph is written as one layout line of words, as TI's handheld
//! accepts it (spec section 8.4).

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use super::check_text;
use crate::xml::{self, Attr, Element, Node, Ns, XmlDoc, escape};
use crate::{Error, invalid, structure};
use nspire_math::{MathNode, r2d, to_linear};

/// A Q&A page's question and answer, and a Proof page's statements and reasons (spec section 7.1).
const QUESTION: &str = "fmqatq";
const ANSWER: &str = "fmqata";
const STATEMENTS: &str = "fmprfs";
const REASONS: &str = "fmprfr";
/// Every element that holds a part of the text.
const PARTS: [&str; 5] = ["fmtxt", QUESTION, ANSWER, STATEMENTS, REASONS];

/// The r2dtotree of an empty note: one empty paragraph.
pub(crate) const EMPTY: &str = "<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\">\
	<leaf name=\"1word\"/></node></node></node></r2dtotree>";

/// Settings of a new math box, as TI writes them for a box inserted with the default settings.
const MATH_BOX_SETTINGS: [(&str, &str); 8] = [
	("iomode", "1"),
	("digits", "0"),
	("angle", "0"),
	("symbol", "1"),
	("wrap", "true"),
	("warn", "true"),
	("comp", "1"),
	("active", "true"),
];

/// `attr id0` of a box never evaluated (tns-format 7.1).
const NOT_EVALUATED: &str = "2147483647";

/// The first `formatEntry` TI 6.3 writes: TI-Nspire Sans 11, black (`tc="1"`), no fill.
const DEFAULT_FORMAT: &str = "<formatEntry entryIndex=\"0\" entryID=\"0\" entryRefCnt=\"2147483647\" tc=\"1\" \
	fc=\"268435199\" fs=\"11\" fst=\"0\" cc=\"0\" fest=\"0\" feun=\"0\" fesub=\"0\" fesup=\"0\" fn0=\"TI-Nspire Sans\">\
	</formatEntry>";

/// Attributes of a `formatEntry` that [`TextFormat`] holds, and its bookkeeping.
const FORMAT_OWN_ATTRS: [&str; 12] = [
	"entryIndex",
	"entryID",
	"entryRefCnt",
	"fst",
	"feun",
	"fest",
	"fesub",
	"fesup",
	"tc",
	"fc",
	"fs",
	"fn0",
];

/// `fc` of text without a fill (the fill palette's `None`).
pub const NO_FILL: u32 = 268_435_199;

/// `tc` of black text (entry 0's colour).
pub const BLACK: u32 = 1;

/// The size list of TI's format bar (`fs`), in points.
pub const SIZES: [u16; 7] = [7, 9, 10, 11, 12, 16, 24];

/// TI's colour palette in its 5 × 3 grid's reading order: the names of Edit ▸ Color ▸ Text Color with the `fc`
/// (fill) and `tc` (text) value each is saved as (tns-format 7.1; the two differ in their lowest bits).
pub const PALETTE: [(&str, u32, u32); 15] = [
	("Navy", 384, 129),
	("Blue", 511, 254),
	("Brown", 10_040_320, 10_040_065),
	("Red", 16_711_936, 16_711_681),
	("Magenta", 16_712_191, 16_711_934),
	("Green", 33_024, 32_769),
	("Dodger Blue", 2_003_455, 2_003_198),
	("Orange", 16_751_155, 16_750_900),
	("Yellow", 16_776_704, 16_776_961),
	("White", 16_776_959, 16_777_214),
	("Light Gray", 14_737_888, 14_737_633),
	("Medium Gray", 12_632_512, 12_632_257),
	("Gray", 8_948_104, 8_947_849),
	("Dark Gray", 5_592_661, 5_592_406),
	("Black", 256, BLACK),
];

/// The fonts of TI's font list (`fn0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Font {
	/// `TI-Nspire Sans`, the font of text.
	#[default]
	Sans,
	/// `TI-Nspire`, the font of math boxes.
	Math,
}

impl Font {
	/// The name TI's list shows and `fn0` holds.
	pub fn name(self) -> &'static str {
		match self {
			Font::Sans => "TI-Nspire Sans",
			Font::Math => "TI-Nspire",
		}
	}

	/// The font of `fn0`; `None` for a font TI's list does not have.
	pub fn of(name: &str) -> Option<Font> {
		[Font::Sans, Font::Math].into_iter().find(|f| f.name() == name)
	}
}

/// A Notes page.
#[derive(Debug, Clone, PartialEq)]
pub struct Notes {
	/// Paragraphs in order.
	pub paragraphs: Vec<Paragraph>,
	/// An OS 1.x Notes page (`np:txt`, version 1.0): shown as plain text, not editable.
	pub legacy: bool,
	/// The text formats runs refer to (`formatManager`), in file order.
	pub formats: Vec<FormatEntry>,
	/// The second part of a Q&A or Proof page: the answer below the question (`np:fmqatq`, `np:fmqata`) or the
	/// reasons beside the statements (`np:fmprfs`, `np:fmprfr`), held in place of `np:fmtxt`; each part is a
	/// whole r2dtotree with its own formats.
	pub answer: Option<Box<Notes>>,
	/// The page's template.
	pub template: Template,
	/// A Q&A page's answer is hidden (Templates ▸ Hide Answer (Q&A): `qah="1"` on `np:fmqata`).
	pub answer_hidden: bool,
}

/// A Notes page's template (Templates menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Template {
	/// Plain text (`np:fmtxt`).
	#[default]
	Default,
	/// A question with an answer.
	Qa,
	/// Statements beside reasons.
	Proof,
}

/// The attributes of a text format (tns-format 7.1): bold and italic are `formatEntry` `fst` bits 1 and 2;
/// underline, strikethrough, subscript and superscript are `feun`, `fest`, `fesub` and `fesup`; font, size and
/// colours are `fn0`, `fs`, `tc` and `fc`. The default is TI's entry 0: TI-Nspire Sans 11, black, no fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextFormat {
	/// Bold.
	pub bold: bool,
	/// Italic.
	pub italic: bool,
	/// Underlined.
	pub underline: bool,
	/// Struck through.
	pub strike: bool,
	/// Subscript.
	pub subscript: bool,
	/// Superscript.
	pub superscript: bool,
	/// Font (`fn0`); a font TI's list does not have reads as [`Font::Sans`].
	pub font: Font,
	/// Size in points (`fs`).
	pub size: u16,
	/// Text colour (`tc`, [`PALETTE`]); `0`, which older documents write, reads as [`BLACK`].
	pub color: u32,
	/// Fill colour (`fc`, [`PALETTE`]), [`NO_FILL`] for none.
	pub fill: u32,
}

impl Default for TextFormat {
	fn default() -> TextFormat {
		TextFormat {
			bold: false,
			italic: false,
			underline: false,
			strike: false,
			subscript: false,
			superscript: false,
			font: Font::Sans,
			size: 11,
			color: BLACK,
			fill: NO_FILL,
		}
	}
}

/// One `formatEntry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatEntry {
	/// `entryID`, which runs refer to ([`TextRun::format`]).
	pub id: u32,
	/// Its attributes.
	pub format: TextFormat,
	/// The entry's other attributes (`cc`, anything not decoded, a font not in TI's list) equal the first entry's,
	/// so `format` describes it fully next to that entry.
	pub plain: bool,
}

impl Notes {
	/// The format of a run's format id; the first entry's for `None`, plain text when the note has none.
	pub fn format_of(&self, id: Option<u32>) -> TextFormat {
		let entry = match id {
			Some(id) => self.formats.iter().find(|f| f.id == id),
			None => self.formats.first(),
		};
		entry.map(|f| f.format).unwrap_or_default()
	}
}

impl Notes {
	/// The math boxes of the page in order; those of the second part (answer, reasons) come last.
	pub fn boxes(&self) -> impl Iterator<Item = &MathBox> {
		let second = self.answer.iter().flat_map(|a| &a.paragraphs);
		let items = self.paragraphs.iter().chain(second).flat_map(|p| &p.items);
		items.filter_map(|i| match i {
			Inline::Math(m) => Some(m),
			_ => None,
		})
	}

	/// The text, one line per paragraph; math boxes as their linear text.
	pub fn plain_text(&self) -> String {
		self.paragraphs
			.iter()
			.map(Paragraph::plain_text)
			.collect::<Vec<_>>()
			.join("\n")
	}
}

/// One paragraph.
#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
	/// The paragraph's content in order.
	pub items: Vec<Inline>,
	source: Option<Element>,
}

impl Paragraph {
	/// A new paragraph.
	pub fn new(items: Vec<Inline>) -> Paragraph {
		Paragraph { items, source: None }
	}

	/// A new paragraph of plain text.
	pub fn text(text: &str) -> Paragraph {
		let items = if text.is_empty() {
			Vec::new()
		} else {
			vec![Inline::Text(TextRun {
				text: text.to_owned(),
				format: None,
			})]
		};
		Paragraph::new(items)
	}

	/// The paragraph's text; math boxes as their linear text.
	pub fn plain_text(&self) -> String {
		let mut s = String::new();
		for i in &self.items {
			match i {
				Inline::Text(t) => s.push_str(&t.text),
				Inline::Math(m) => s.push_str(m.text()),
				Inline::Image(_) | Inline::Other(_) => {}
			}
		}
		s
	}

	fn read(p: Element) -> Paragraph {
		let mut items = Vec::new();
		for c in p.elements() {
			if named(c, "node", "1rtline") {
				for i in c.elements() {
					read_inline(i, &mut items);
				}
			} else {
				read_inline(c, &mut items);
			}
		}
		Paragraph { items, source: Some(p) }
	}

	fn write(&self) -> Result<Element, Error> {
		if let Some(s) = &self.source {
			return Ok(s.clone());
		}
		let mut line = Element::new("node").attr_with("name", "1rtline");
		for item in &self.items {
			match item {
				Inline::Text(run) => {
					check_text(&run.text)?;
					if run.text.contains('\n') {
						return Err(invalid("a paragraph cannot hold a line break; use another paragraph"));
					}
					for word in words(&run.text) {
						line.children.push(Node::Element(leaf(run.format, word)));
					}
				}
				Inline::Math(m) => line.children.push(Node::Element(m.write()?)),
				Inline::Image(i) => line.children.push(Node::Element(i.write())),
				Inline::Other(e) => line.children.push(Node::Element(e.clone())),
			}
		}
		if line.children.is_empty() {
			line.children.push(Node::Element(leaf(None, "")));
		}
		Ok(Element::new("node").attr_with("name", "1para").child_with(line))
	}
}

/// Content inside a paragraph.
#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
	/// Styled text.
	Text(TextRun),
	/// A math box.
	Math(MathBox),
	/// An embedded image.
	Image(ImageRef),
	/// Anything else (chemistry boxes, line segments, …), kept as is.
	Other(Element),
}

/// A run of text in one format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRun {
	/// The text, spaces included.
	pub text: String,
	/// Index of the `formatEntry` (font, size, colour, attributes) the run uses; `None` for the default.
	pub format: Option<u32>,
}

/// A live math box.
#[derive(Debug, Clone, PartialEq)]
pub struct MathBox {
	text: String,
	expr: Option<MathNode>,
	error: Option<String>,
	settings: Vec<(String, String)>,
	element: Option<Element>,
}

impl MathBox {
	/// A new math box holding `expr`, with the default box settings.
	pub fn new(expr: &MathNode) -> MathBox {
		MathBox {
			text: to_linear(expr),
			expr: Some(expr.clone()),
			error: None,
			settings: default_settings(),
			element: None,
		}
	}

	/// A new math box from linear text; text that does not parse is stored as typed (TI parses it on load).
	pub fn from_text(text: &str) -> MathBox {
		match nspire_math::parse(text) {
			Ok(n) => MathBox::new(&n),
			Err(e) => MathBox {
				text: text.to_owned(),
				expr: None,
				error: Some(e.to_string()),
				settings: default_settings(),
				element: None,
			},
		}
	}

	/// The box's linear text.
	pub fn text(&self) -> &str {
		&self.text
	}

	/// The expression; `None` when empty or not decodable (see [`MathBox::error`]).
	pub fn expr(&self) -> Option<&MathNode> {
		self.expr.as_ref()
	}

	/// Why the box did not decode.
	pub fn error(&self) -> Option<&str> {
		self.error.as_deref()
	}

	/// The box settings (`mbox/attr`: `iomode`, `digits`, `angle`, `active`, …) as written.
	pub fn settings(&self) -> &[(String, String)] {
		&self.settings
	}

	/// Whether the box is evaluated (TI's Activate and Deactivate): `attr active`, `true` in every box seen;
	/// `false` for a deactivated box **\[inferred\]**.
	pub fn active(&self) -> bool {
		!self.settings.iter().any(|(k, v)| k == "active" && v == "false")
	}

	/// Whether the box was evaluated (Enter, Ctrl+Enter): `comp` other than `1`, the value of a box never evaluated
	/// (tns-format 7.1). TI shows no result for such a box until Enter.
	pub fn evaluated(&self) -> bool {
		self.setting("comp") != Some("1")
	}

	/// The box activated or deactivated. A box read from a document keeps the rest of its XML.
	pub fn with_active(self, active: bool) -> MathBox {
		if self.active() == active {
			return self;
		}
		self.with_setting("active", if active { "true" } else { "false" })
	}

	/// One box setting (`mbox/attr`), as written.
	pub fn setting(&self, name: &str) -> Option<&str> {
		self.settings.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
	}

	/// The box with one setting set (tns-format 7.1: `iomode`, `symbol`, `digits`, `angle`, `wrap`, `warn`, …). A
	/// box read from a document keeps the rest of its XML, unknown attributes and elements included.
	pub fn with_setting(mut self, name: &str, value: &str) -> MathBox {
		if self.setting(name) == Some(value) {
			return self;
		}
		match self.settings.iter_mut().find(|(k, _)| k == name) {
			Some(s) => s.1 = value.to_owned(),
			None => self.settings.push((name.to_owned(), value.to_owned())),
		}
		match self.element.as_mut().and_then(|e| child_mut(mbox_mut(e)?, "attr")) {
			Some(a) => a.set_attr(name, value),
			// No settings element to patch: the box is written anew from its text and settings.
			None => self.element = None,
		}
		self
	}

	/// The box holding new text: its settings and other XML stay, its stored result goes (`comp="1"`, never
	/// evaluated, as tns-format 7.1 records such a box). Text that reads as the box's own (`2/3.` typed, `2/(3.)`
	/// stored) changes nothing.
	pub fn with_text(&self, text: &str) -> MathBox {
		let new = MathBox::from_text(text);
		if new.text == self.text {
			return self.clone();
		}
		let row = new
			.write()
			.ok()
			.and_then(|e| e.elements().find(|c| named(c, "node", "0el")).cloned());
		let (Some(mut e), Some(row)) = (self.element.clone(), row) else {
			let fresh = MathBox {
				settings: self.settings.clone(),
				..new
			};
			return fresh.with_setting("comp", "1");
		};
		match e
			.children
			.iter_mut()
			.find(|c| matches!(c, Node::Element(x) if named(x, "node", "0el")))
		{
			Some(c) => *c = Node::Element(row),
			None => e.children.push(Node::Element(row)),
		}
		MathBox::read(&e).without_result()
	}

	/// The box in the page's default format, for a page with another table: a box names the entries of its own page.
	pub fn without_formats(&self) -> MathBox {
		fn shed(e: &mut Element) {
			let run = |a: &Attr| ["np", "id", "pp"].contains(&a.name.trim_end_matches(|c: char| c.is_ascii_digit()));
			e.attrs.retain(|a| !run(a));
			e.children.iter_mut().filter_map(Node::as_element_mut).for_each(shed);
		}
		let Some(mut e) = self.element.clone() else {
			return self.clone();
		};
		shed(&mut e);
		MathBox::read(&e)
	}

	/// The box without a stored result, as tns-format 7.1 records a box never evaluated: `comp="1"`, `out` only
	/// `<err>0</err>`, no result node, `attr id0` `2147483647` where the box has one.
	pub fn without_result(&self) -> MathBox {
		let Some(mut e) = self.element.clone() else {
			return self.clone().with_setting("comp", "1");
		};
		let mut input = false;
		e.children.retain(|c| match c {
			Node::Element(x) if named(x, "node", "0el") => !std::mem::replace(&mut input, true),
			_ => true,
		});
		if let Some(m) = mbox_mut(&mut e) {
			if let Some(a) = child_mut(m, "attr") {
				a.set_attr("comp", "1");
				if a.attr("id0").is_some() {
					a.set_attr("id0", NOT_EVALUATED);
				}
			}
			set_out(m, Element::new("out").child_with(Element::with_text("err", "0")));
		}
		MathBox::read(&e)
	}

	/// The stored result (tns-format 7.1: the read-only result node of an evaluated or deactivated box), as shown:
	/// the expression, or the node's text when it does not decode. `None` for a box without a result.
	pub fn result(&self) -> Option<Result<MathNode, String>> {
		let row = self
			.element
			.as_ref()?
			.elements()
			.filter(|c| named(c, "node", "0el"))
			.nth(1)?;
		let b = r2d::math_boxes(&row.to_xml()).ok()?.into_iter().next()?;
		match b.node {
			Ok(Some(n)) => Some(Ok(n)),
			Ok(None) => None,
			Err(_) => Some(Err(b.text)),
		}
	}

	/// The stored full-precision result (`out/full`).
	pub fn full_result(&self) -> Option<String> {
		let m = self.element.as_ref()?.elements().find(|c| c.name == "mbox")?;
		Some(m.child("out")?.child("full")?.text())
	}

	/// The codes of the warnings that came with the stored result (`out/warn`).
	pub fn warnings(&self) -> Vec<u32> {
		let m = self
			.element
			.as_ref()
			.and_then(|e| e.elements().find(|c| c.name == "mbox"));
		let warn = m.and_then(|m| m.child("out")?.child("warn").map(Element::text));
		super::calculator::warning_codes(&warn.unwrap_or_default())
	}

	/// The box with its result stored as tns-format 7.1 records an evaluated box: `display` as the read-only result
	/// node, `full` in `out/full`, `comp` 2 (Enter) or 3 (`approx`, Ctrl+Enter). The result run keeps the format
	/// entry of the box's previous result (`attr id0`); a box without one gets a result without format runs and no
	/// `attr id0`. The same result again changes nothing but the warnings, which go.
	pub fn with_result(&self, display: &MathNode, full: &MathNode, approx: bool) -> MathBox {
		let comp = if approx { "3" } else { "2" };
		let full = to_linear(full);
		if self.setting("comp") == Some(comp)
			&& self.warnings().is_empty()
			&& self.full_result().as_deref() == Some(full.as_str())
			&& matches!(self.result(), Some(Ok(n)) if to_linear(&n) == to_linear(display))
		{
			return self.clone();
		}
		let (Ok(mut e), Ok(row)) = (self.write(), parse_inner(&r2d::to_xml(display), "math box")) else {
			return self.clone();
		};
		let rows: Vec<usize> = e
			.children
			.iter()
			.enumerate()
			.filter(|(_, c)| matches!(c, Node::Element(x) if named(x, "node", "0el")))
			.map(|(i, _)| i)
			.collect();
		let Some(&input) = rows.first() else {
			return self.clone();
		};
		let attr_id = e
			.elements()
			.find(|c| c.name == "mbox")
			.and_then(|m| m.child("attr"))
			.and_then(|a| a.attr("id0"))
			.filter(|v| v != NOT_EVALUATED)
			.map(|v| v.into_owned());
		let format = rows
			.get(1)
			.and_then(|&i| e.children[i].as_element())
			.and_then(first_run)
			.or(attr_id);
		for &i in rows.iter().skip(1).rev() {
			e.children.remove(i);
		}
		let mut row = row.root;
		mark_result(&mut row, format.as_deref());
		// The row names the run's entry too (tns-format 7.1).
		if let Some(f) = &format {
			row.set_attr("id0", f);
		}
		e.children.insert(input + 1, Node::Element(row));
		if let Some(m) = mbox_mut(&mut e) {
			if let Some(a) = child_mut(m, "attr") {
				a.set_attr("comp", comp);
				match &format {
					Some(f) => a.set_attr("id0", f),
					None => a.attrs.retain(|x| x.name != "id0"),
				}
			}
			set_out(
				m,
				Element::new("out")
					.child_with(Element::with_text("full", &full))
					.child_with(Element::with_text("warn", "{}"))
					.child_with(Element::with_text("err", "0")),
			);
		}
		MathBox::read(&e)
	}

	fn read(e: &Element) -> MathBox {
		let settings = e
			.elements()
			.find(|c| c.name == "mbox")
			.and_then(|m| m.child("attr"))
			.map(|a| {
				a.attrs
					.iter()
					.map(|x| (x.name.clone(), xml::unescape(&x.value).into_owned()))
					.collect()
			})
			.unwrap_or_default();
		let row = e.elements().find(|c| named(c, "node", "0el"));
		let decoded = row.map(|r| r2d::math_boxes(&r.to_xml()));
		let (text, expr, error) = match decoded {
			Some(Ok(rows)) => match rows.into_iter().next() {
				Some(b) => match b.node {
					// The linear text of the tree, not the row's template punctuation (`((1)/(2))`).
					Ok(Some(n)) => (to_linear(&n), Some(n), None),
					Ok(None) => (b.text, None, None),
					Err(err) => (b.text, None, Some(err.to_string())),
				},
				None => (String::new(), None, None),
			},
			Some(Err(err)) => (String::new(), None, Some(err.to_string())),
			None => (String::new(), None, None),
		};
		MathBox {
			text,
			expr,
			error,
			settings,
			element: Some(e.clone()),
		}
	}

	fn write(&self) -> Result<Element, Error> {
		if let Some(e) = &self.element {
			return Ok(e.clone());
		}
		check_text(&self.text)?;
		let row = match &self.expr {
			Some(n) => r2d::to_xml(n),
			None => format!(
				"<node name=\"0el\"><leaf name=\"0text\">{}</leaf></node>",
				escape(&self.text.replace('\\', "\\\\"))
			),
		};
		let row = parse_inner(&row, "math box")?.root;
		let mut attr = Element::new("attr").closed();
		for (k, v) in &self.settings {
			attr.set_attr(k, v);
		}
		let mbox = Element::new("mbox")
			.child_with(attr)
			.child_with(Element::new("out").child_with(Element::with_text("err", "0")));
		Ok(Element::new("node")
			.attr_with("name", "0el")
			.attr_with("flags", "8")
			.child_with(mbox)
			.child_with(row))
	}
}

/// The text of a chem box (Insert ▸ Chem Box, tns-format 7.1: a `0el` with `flags="32"` and no `mbox`, holding one
/// `0el` with the text), which a paragraph keeps as [`Inline::Other`]; `None` for any other element.
pub fn chem_text(e: &Element) -> Option<String> {
	fn all(e: &Element, out: &mut String) {
		for c in &e.children {
			match c {
				Node::Element(c) if c.name != "cursor" => all(c, out),
				Node::Element(_) => {}
				Node::Text(t) => out.push_str(&xml::unescape(t)),
				Node::CData(t) => out.push_str(t),
			}
		}
	}
	if !named(e, "node", "0el") || e.attr("flags").as_deref() != Some("32") {
		return None;
	}
	let mut s = String::new();
	if let Some(row) = e.elements().find(|c| named(c, "node", "0el")) {
		all(row, &mut s);
	}
	Some(s)
}

/// A chem box holding `text` (characters XML cannot hold are dropped). A box edited from `old` keeps its
/// attributes and those of its row and first run; the run's `pp0` follows the text.
pub fn chem_box(old: Option<&Element>, text: &str) -> Inline {
	let text: String = text.chars().filter(|&c| xml::is_xml_char(c)).collect();
	if let Some(old) = old
		&& chem_text(old).as_deref() == Some(text.as_str())
	{
		return Inline::Other(old.clone());
	}
	let leaf = |old: Option<&Element>| {
		let mut l = old
			.cloned()
			.unwrap_or_else(|| Element::new("leaf").attr_with("name", "0text"));
		l.set_text(&text);
		if l.attr("pp0").is_some() {
			l.set_attr("pp0", &text.chars().count().to_string());
		}
		l
	};
	let row = old.and_then(|o| o.elements().find(|c| named(c, "node", "0el")));
	if let (Some(old), Some(row)) = (old, row) {
		let mut e = old.clone();
		let mut r = row.clone();
		r.children = vec![Node::Element(leaf(row.elements().find(|c| c.name == "leaf")))];
		if let Some(c) = e
			.children
			.iter_mut()
			.find(|c| matches!(c, Node::Element(x) if named(x, "node", "0el")))
		{
			*c = Node::Element(r);
		}
		return Inline::Other(e);
	}
	Inline::Other(
		Element::new("node")
			.attr_with("name", "0el")
			.attr_with("flags", "32")
			.child_with(Element::new("node").attr_with("name", "0el").child_with(leaf(None))),
	)
}

/// Insert ▸ Shape (tns-format 7.1): each leaf name with TI's menu name. The first three draw a mark before their
/// text and carry `ef="0"`; the others draw it over the text.
pub const SHAPES: [(&str, &str); 7] = [
	("1angle", "Angle"),
	("1tri", "Triangle"),
	("1circle", "Circle"),
	("1line", "Line"),
	("1lineseg", "Segment"),
	("1ray", "Ray"),
	("1vector", "Vector"),
];

/// Text and the id of its format; `None` for the default.
pub type FormatRun = (Option<u32>, String);

/// The runs of a leaf's text, each with its format id. `np` counts them; `ppK` is where run K ends, counted from the
/// start of the leaf.
fn runs_of(e: &Element) -> Vec<FormatRun> {
	let text = e.text();
	let np = e.attr("np").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(64);
	if np == 0 {
		return vec![(None, text)];
	}
	let mut chars = text.chars();
	let mut done = 0;
	(0..np)
		.map(|k| {
			let num = |a: &str| e.attr(&format!("{a}{k}")).and_then(|v| v.trim().parse::<usize>().ok());
			let end = num("pp").unwrap_or(0);
			let part = if k + 1 == np {
				chars.by_ref().collect()
			} else {
				chars.by_ref().take(end.saturating_sub(done)).collect()
			};
			done = done.max(end);
			(num("id").map(|v| v as u32), part)
		})
		.collect()
}

/// The kind (index in [`SHAPES`]) and the runs of text of a shape, which a paragraph keeps as [`Inline::Other`];
/// `None` for any other element.
pub fn shape_runs(e: &Element) -> Option<(usize, Vec<FormatRun>)> {
	let name = e.attr("name")?;
	let kind = SHAPES.iter().position(|(n, _)| *n == name)?;
	(e.name == "leaf" && e.elements().all(|c| c.name == "cursor")).then(|| (kind, runs_of(e)))
}

/// A shape holding `runs`, each with its format id (characters XML cannot hold are dropped). One edited from `old`
/// keeps its other attributes; a new one of `kind` is TI's form.
pub fn shape(old: Option<&Element>, kind: usize, runs: &[FormatRun]) -> Inline {
	let mut own: Vec<FormatRun> = Vec::new();
	for (format, text) in runs {
		let text: String = text.chars().filter(|&c| xml::is_xml_char(c)).collect();
		match own.last_mut() {
			Some((f, t)) if f == format => t.push_str(&text),
			Some(_) if text.is_empty() => {}
			Some((f, t)) if t.is_empty() => (*f, *t) = (*format, text),
			_ => own.push((*format, text)),
		}
	}
	if own.is_empty() {
		own.push((None, String::new()));
	}
	if let Some(old) = old
		&& shape_runs(old).is_some_and(|(_, r)| r == own)
	{
		return Inline::Other(old.clone());
	}
	let mut e = old.cloned().unwrap_or_else(|| {
		let mut e = leaf(None, "");
		e.set_attr("name", SHAPES[kind.min(SHAPES.len() - 1)].0);
		if kind < 3 {
			e.set_attr("ef", "0");
		}
		e
	});
	// TI writes the runs right after the name.
	let of_run = |n: &str| {
		n == "np"
			|| ["id", "pp"].iter().any(|p| {
				n.strip_prefix(p)
					.is_some_and(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
			})
	};
	let (before, after): (Vec<_>, Vec<_>) = std::mem::take(&mut e.attrs)
		.into_iter()
		.filter(|a| !of_run(&a.name))
		.partition(|a| a.name == "name");
	e.attrs = before;
	if own.iter().any(|(f, _)| f.is_some()) {
		e.set_attr("np", &own.len().to_string());
		let mut end = 0;
		for (k, (format, text)) in own.iter().enumerate() {
			end += text.chars().count();
			e.set_attr(&format!("id{k}"), &format.unwrap_or(0).to_string());
			e.set_attr(&format!("pp{k}"), &end.to_string());
		}
	}
	e.attrs.extend(after);
	// The mark has the format of the text where all of it has one.
	if let [(Some(f), _)] = own[..]
		&& e.attr("ef").is_some()
	{
		e.set_attr("ef", &f.to_string());
	}
	let text: String = own.into_iter().map(|(_, t)| t).collect();
	e.set_text(&text);
	e.self_closing = text.is_empty();
	Inline::Other(e)
}

/// An image placed in the text (`1widgetNode`, spec section 7.12).
#[derive(Debug, Clone, PartialEq)]
pub struct ImageRef {
	/// The BMP entry name.
	pub name: String,
	/// Width in pixels.
	pub width: u32,
	/// Height in pixels.
	pub height: u32,
	element: Option<Element>,
}

impl ImageRef {
	/// A new image reference shown at its own size.
	pub fn new(name: &str, width: u32, height: u32) -> ImageRef {
		ImageRef {
			name: name.to_owned(),
			width,
			height,
			element: None,
		}
	}

	fn read(leaf: &Element) -> ImageRef {
		let w = leaf.child("wdgt");
		let get = |k: &str| w.and_then(|w| w.child(k)).map(Element::text).unwrap_or_default();
		ImageRef {
			name: get("name"),
			width: get("width").trim().parse().unwrap_or(0),
			height: get("height").trim().parse().unwrap_or(0),
			element: Some(leaf.clone()),
		}
	}

	/// The size the image had in the window that saved it (`baseWidth` × `baseHeight`); its own size until it is
	/// resized.
	pub fn shown_size(&self) -> (u32, u32) {
		let get = |k: &str| {
			self.element
				.as_ref()
				.and_then(|e| e.attr(k))
				.and_then(|v| v.trim().parse().ok())
				.filter(|&v| v > 0)
		};
		(
			get("baseWidth").unwrap_or(self.width),
			get("baseHeight").unwrap_or(self.height),
		)
	}

	/// The size a text area `area` handheld pixels wide of a Notes page shows the image at: a resized image keeps
	/// its share of the width (`ratiow`) in every pane, and its shape. The text of a question has no shares:
	/// [`ImageRef::shown_size`].
	pub fn size_in(&self, area: f64) -> (u32, u32) {
		/// TI writes the share of a smaller image as if it were as wide as this, and shows it at its size.
		const LEAST: u32 = 20;
		let (width, height) = self.shown_size();
		if width < LEAST {
			return (width, height);
		}
		let ratio = |k: &str| -> Option<f64> {
			let w = self.element.as_ref()?.child("wdgt")?;
			w.child(k)?.text().trim().parse().ok()
		};
		let share = ratio("ratiow").filter(|r| *r > 0.0 && r.is_finite());
		// An image as it was put in has 1 and 1 at any size.
		let Some(share) = share.filter(|r| *r != 1.0 || ratio("ratioh") != Some(1.0)) else {
			return (width, height);
		};
		let shown = share * area;
		let side = |v: f64| v.round().max(1.0) as u32;
		(side(shown), side(shown * f64::from(height) / f64::from(width.max(1))))
	}

	/// The image shown at `width` × `height` in a text area `area` wide, stored as TI stores a resize: `baseWidth`
	/// and `baseHeight`, the scale against its own size and the share of the text area (212 high on a whole page);
	/// its own size and crop stay **[files]**.
	pub fn with_size(&self, width: u32, height: u32, area: f64) -> ImageRef {
		let (width, height) = (width.max(1), height.max(1));
		let mut leaf = self.write();
		leaf.set_attr("baseWidth", &width.to_string());
		leaf.set_attr("baseHeight", &height.to_string());
		let ratio = |a: u32, b: f64| format!("{:.6}", f64::from(a) / b.max(1.0));
		if let Some(w) = child_mut(&mut leaf, "wdgt") {
			for (k, v) in [
				("scfactorw", ratio(width, self.width.into())),
				("scfactorh", ratio(height, self.height.into())),
				("ratiow", ratio(width, area)),
				("ratioh", ratio(height, 212.0)),
			] {
				if let Some(c) = child_mut(w, k) {
					c.set_text(&v);
				}
			}
		}
		ImageRef {
			element: Some(leaf),
			..self.clone()
		}
	}

	fn write(&self) -> Element {
		if let Some(e) = &self.element {
			return e.clone();
		}
		let (w, h) = (self.width.to_string(), self.height.to_string());
		let t = Element::with_text;
		let widget = Element::new("wdgt")
			.attr_with("type", "Image")
			.child_with(Element::new("path"))
			.child_with(t("name", &self.name))
			.child_with(t("width", &w))
			.child_with(t("height", &h))
			.child_with(
				Element::new("crop")
					.attr_with("x", "0")
					.attr_with("y", "0")
					.attr_with("w", &w)
					.attr_with("h", &h)
					.closed(),
			)
			.child_with(t("scfactorw", "1.000000"))
			.child_with(t("scfactorh", "1.000000"))
			.child_with(t("ratiox", "0.000000"))
			.child_with(t("ratioy", "0.000000"))
			.child_with(t("ratiow", "1.000000"))
			.child_with(t("ratioh", "1.000000"))
			.child_with(t("transp", "0"))
			.child_with(t("appstate", "-1"))
			.child_with(t("ispinned", "0"))
			.child_with(t("bg", "0"))
			.child_with(Element::new("alias"));
		Element::new("leaf")
			.attr_with("name", "1widgetNode")
			.attr_with("widgetType", "1")
			.attr_with("isSelected", "0")
			.attr_with("baseWidth", &w)
			.attr_with("baseHeight", &h)
			.child_with(widget)
	}
}

/// Changes to a Notes page.
#[derive(Debug, Clone, PartialEq)]
pub enum NotesEdit {
	/// Replaces paragraph `index`.
	SetParagraph {
		/// Paragraph index.
		index: usize,
		/// New content.
		paragraph: Paragraph,
	},
	/// Inserts a paragraph before `index` (`index` = count appends).
	InsertParagraph {
		/// Position.
		index: usize,
		/// Content.
		paragraph: Paragraph,
	},
	/// Removes paragraph `index` (the last paragraph becomes an empty one).
	RemoveParagraph(usize),
	/// Replaces all paragraphs with plain text, one paragraph per line.
	SetText(String),
	/// Adds a `formatEntry` with `format`, its other attributes copied from the first entry (TI's default entry
	/// when the note has none). Refused when `id` is taken.
	AddFormat {
		/// Its `entryID`.
		id: u32,
		/// Its attributes.
		format: TextFormat,
	},
	/// Applies a change to the answer of a Q&A page or the reasons of a Proof page ([`Notes::answer`]).
	Answer(Box<NotesEdit>),
	/// Turns the page into another template: Default keeps the text (the first part, then the second), Q&A and
	/// Proof start empty, as TI warns ("Changing templates will erase the text you have entered").
	Template(Template),
	/// Hides (`true`) or shows a Q&A page's answer; its text stays.
	HideAnswer(bool),
}

fn read_formats(root: &Element) -> Vec<FormatEntry> {
	let Some(fm) = root.elements().find(|e| e.name == "formatManager") else {
		return Vec::new();
	};
	let entries: Vec<&Element> = fm.elements().filter(|e| e.name == "formatEntry").collect();
	// An unknown font counts as another attribute: the entry is reused only where that font is the first's too.
	let own = |e: &Element| -> Vec<(String, String)> {
		e.attrs
			.iter()
			.filter(|a| {
				!FORMAT_OWN_ATTRS.contains(&a.name.as_str())
					|| (a.name == "fn0" && Font::of(&xml::unescape(&a.value)).is_none())
			})
			.map(|a| (a.name.clone(), a.value.clone()))
			.collect()
	};
	let base = entries.first().map(|e| own(e));
	entries
		.iter()
		.filter_map(|e| {
			let num = |k: &str| e.attr(k).and_then(|v| v.trim().parse::<u32>().ok());
			let fst = num("fst").unwrap_or(0);
			let d = TextFormat::default();
			Some(FormatEntry {
				id: num("entryID")?,
				format: TextFormat {
					bold: fst & 1 != 0,
					italic: fst & 2 != 0,
					underline: num("feun").unwrap_or(0) != 0,
					strike: num("fest").unwrap_or(0) != 0,
					subscript: num("fesub").unwrap_or(0) != 0,
					superscript: num("fesup").unwrap_or(0) != 0,
					font: e.attr("fn0").and_then(|f| Font::of(&f)).unwrap_or_default(),
					size: e
						.attr("fs")
						.and_then(|v| v.trim().parse().ok())
						.filter(|&s| s > 0)
						.unwrap_or(d.size),
					color: num("tc").filter(|&c| c != 0).unwrap_or(d.color),
					fill: num("fc").unwrap_or(d.fill),
				},
				plain: base.as_ref() == Some(&own(e)),
			})
		})
		.collect()
}

/// The part's `formatManager`, made with TI's default entry when the part has none.
fn table_mut(root: &mut Element) -> Result<&mut Element, Error> {
	if root.name != "r2dtotree" {
		return Err(structure("Notes text without an r2dtotree root"));
	}
	let existing = root
		.indexed_elements()
		.find(|(_, e)| e.name == "formatManager")
		.map(|(i, _)| i);
	let at = match existing {
		Some(i) => i,
		None => {
			let entry = parse_inner(DEFAULT_FORMAT, "format entry")?.root;
			let fm = Element::new("formatManager")
				.attr_with("tableSize", "1")
				.attr_with("capacity", "10")
				.child_with(entry);
			if root.attr("version").is_none() {
				root.set_attr("version", "1");
			}
			root.self_closing = false;
			root.children.insert(0, Node::Element(fm));
			0
		}
	};
	root.children[at]
		.as_element_mut()
		.ok_or_else(|| structure("formatManager"))
}

fn add_format(root: &mut Element, id: u32, format: TextFormat) -> Result<(), Error> {
	let fm = table_mut(root)?;
	let entries: Vec<&Element> = fm.elements().filter(|e| e.name == "formatEntry").collect();
	if entries
		.iter()
		.any(|e| e.attr("entryID").and_then(|v| v.trim().parse::<u32>().ok()) == Some(id))
	{
		return Err(invalid(format!("format entry {id} exists")));
	}
	let first = entries
		.first()
		.ok_or_else(|| structure("formatManager without entries"))?;
	let mut entry = (*first).clone();
	entry.set_attr(
		"fst",
		&(u8::from(format.bold) | u8::from(format.italic) << 1).to_string(),
	);
	let flag = |on: bool| if on { "1" } else { "0" };
	entry.set_attr("feun", flag(format.underline));
	entry.set_attr("fest", flag(format.strike));
	entry.set_attr("fesub", flag(format.subscript));
	entry.set_attr("fesup", flag(format.superscript));
	entry.set_attr("tc", &format.color.to_string());
	entry.set_attr("fc", &format.fill.to_string());
	entry.set_attr("fs", &format.size.to_string());
	entry.set_attr("fn0", format.font.name());
	push_entries(fm, vec![(entry, id)]);
	Ok(())
}

/// Adds each entry with its id to the table `fm`, growing the table as TI does.
fn push_entries(fm: &mut Element, mut new: Vec<(Element, u32)>) {
	let index = fm.elements().filter(|e| e.name == "formatEntry").count();
	for (k, (entry, id)) in new.iter_mut().enumerate() {
		entry.set_attr("entryIndex", &(index + k).to_string());
		entry.set_attr("entryID", &id.to_string());
		entry.set_attr("entryRefCnt", "1");
	}
	let size = index + new.len();
	let mut capacity = fm
		.attr("capacity")
		.and_then(|v| v.trim().parse::<usize>().ok())
		.unwrap_or(0);
	fm.set_attr("tableSize", &size.to_string());
	if capacity < size {
		// TI grows the table by a quarter: 10, 12, 15, 18, 22 (sizes 11, 14, 15 and 20 in the corpus).
		while capacity < size {
			capacity += (capacity / 4).max(1);
		}
		fm.set_attr("capacity", &capacity.to_string());
	}
	let last = fm
		.indexed_elements()
		.filter(|(_, e)| e.name == "formatEntry")
		.last()
		.map_or(fm.children.len(), |(i, _)| i + 1);
	fm.children
		.splice(last..last, new.into_iter().map(|(e, _)| Node::Element(e)));
}

/// The attributes of `leaf` and `node` that hold a format in the text of an older version, each with the attribute
/// of a `formatEntry` for it. `ft` has none.
const OWN_FORMATS: [(&str, &str); 11] = [
	("tc", "tc"),
	("fc", "fc"),
	("fs", "fs"),
	("fst", "fst"),
	("cc", "cc"),
	("fest", "fest"),
	("feun", "feun"),
	("fesub", "fesub"),
	("fesup", "fesup"),
	("fn", "fn0"),
	("ft", ""),
];

/// The styles of older versions with the format that TI 6.3 gives their words, which it saves as `1word`.
const STYLES: [(&str, &str, u32); 3] = [("1title", "feun", 1), ("1subhead", "fst", 2), ("1keyword", "fst", 1)];

/// The formats of one run in an older version's text.
#[derive(Default)]
struct OldRun {
	formats: Vec<(String, String)>,
	/// `ppK`.
	end: Option<String>,
}

/// Gives the text of an older version the form that TI 6.3 saves. Older versions wrote the formats of a text on its
/// own element (`fi="1"`, `tc0`, `fst0`, …) and had three styles of words; the runs of newer text name an entry of the
/// page's table.
fn name_formats(root: &mut Element) -> Result<(), Error> {
	fn style_of(e: &Element) -> Option<&'static (&'static str, &'static str, u32)> {
		let name = e.attr("name").filter(|_| e.name == "leaf")?;
		STYLES.iter().find(|s| s.0 == name)
	}
	fn old(e: &Element) -> bool {
		e.attr("fi").is_some() || style_of(e).is_some() || e.elements().any(old)
	}
	if root.name != "r2dtotree" || !old(root) {
		return Ok(());
	}
	let default = parse_inner(DEFAULT_FORMAT, "format entry")?.root;
	let look = |e: &Element| OWN_FORMATS.map(|(_, a)| e.attr(a).map(|v| v.into_owned()));
	let (mut known, mut table) = (HashMap::new(), HashMap::new());
	for e in table_mut(root)?.elements().filter(|e| e.name == "formatEntry") {
		if let Some(id) = e.attr("entryID").and_then(|v| v.trim().parse::<u32>().ok()) {
			known.entry(look(e)).or_insert(id);
			table.insert(id, e.clone());
		}
	}
	let mut next = table.keys().max().map_or(0, |m| m.wrapping_add(1));
	let mut new = Vec::new();
	let mut id_of = |run: &OldRun, style: Option<&(&str, &str, u32)>| -> u32 {
		let mut entry = default.clone();
		for (name, value) in &run.formats {
			let value = value.trim();
			let number = value.parse::<i64>().unwrap_or(0);
			let to = OWN_FORMATS.iter().find(|(n, _)| n == name).map_or("", |f| f.1);
			match to {
				"" => {
					if let Some(e) = table.get(&(number as u32)).filter(|_| name == "id") {
						entry = e.clone();
					}
				}
				"fn0" if value.is_empty() => {}
				"fn0" => entry.set_attr(to, value),
				// Black and the usual size.
				"tc" | "fs" if number <= 0 => {}
				"fest" | "feun" | "fesub" | "fesup" => entry.set_attr(to, if number == 0 { "0" } else { "1" }),
				_ if value.parse::<u32>().is_ok() => entry.set_attr(to, value),
				_ => {}
			}
		}
		if let Some((_, format, value)) = style {
			let own = entry.attr(format).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
			entry.set_attr(format, &(own | value).to_string());
		}
		*known.entry(look(&entry)).or_insert_with(|| {
			while table.contains_key(&next) {
				next = next.wrapping_add(1);
			}
			table.insert(next, entry.clone());
			new.push((entry, next));
			next
		})
	};
	fn walk(e: &mut Element, id_of: &mut impl FnMut(&OldRun, Option<&(&str, &str, u32)>) -> u32) {
		let style = style_of(e);
		let own = e.attr("fi").is_some() && e.attr("id0").is_none();
		if own || style.is_some() {
			let mut np = e.attr("np").and_then(|v| v.trim().parse::<usize>().ok());
			let mut runs = BTreeMap::<usize, OldRun>::new();
			if np.is_none() && style.is_some() {
				np = Some(1);
				runs.entry(0).or_default().end = Some(e.text().chars().count().to_string());
			}
			let mut kept = Vec::new();
			for a in std::mem::take(&mut e.attrs) {
				let name = a.name.trim_end_matches(|c: char| c.is_ascii_digit());
				let k = a.name[name.len()..].parse::<usize>().unwrap_or(0);
				let value = || xml::unescape(&a.value).into_owned();
				match name {
					"fi" | "np" => {}
					"pp" if np.is_some() => runs.entry(k).or_default().end = Some(value()),
					"id" => runs.entry(k).or_default().formats.push((name.to_owned(), value())),
					_ if OWN_FORMATS.iter().any(|(n, _)| *n == name) => {
						runs.entry(k).or_default().formats.push((name.to_owned(), value()));
					}
					_ => kept.push(a),
				}
			}
			let (first, after): (Vec<_>, Vec<_>) = kept.into_iter().partition(|a| a.name == "name");
			e.attrs = first;
			if let Some(np) = np {
				let runs: Vec<_> = runs.range(..np).map(|(_, r)| r).collect();
				e.attrs.push(Attr::new("np", &runs.len().to_string()));
				for (k, run) in runs.into_iter().enumerate() {
					e.attrs
						.push(Attr::new(&format!("id{k}"), &id_of(run, style).to_string()));
					e.attrs
						.push(Attr::new(&format!("pp{k}"), run.end.as_deref().unwrap_or("0")));
				}
			} else if let Some(run) = runs.get(&0) {
				e.attrs.push(Attr::new("id0", &id_of(run, None).to_string()));
			}
			e.attrs.extend(after);
			if style.is_some() {
				e.set_attr("name", "1word");
			}
		}
		for c in e.children.iter_mut().filter_map(Node::as_element_mut) {
			walk(c, id_of);
		}
	}
	walk(root, &mut id_of);
	push_entries(table_mut(root)?, new);
	Ok(())
}

fn default_settings() -> Vec<(String, String)> {
	MATH_BOX_SETTINGS
		.iter()
		.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
		.collect()
}

fn named(e: &Element, tag: &str, name: &str) -> bool {
	e.name == tag && e.attr("name").as_deref() == Some(name)
}

fn child_mut<'a>(e: &'a mut Element, name: &str) -> Option<&'a mut Element> {
	e.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|c| c.name == name)
}

fn mbox_mut(e: &mut Element) -> Option<&mut Element> {
	child_mut(e, "mbox")
}

fn set_out(mbox: &mut Element, out: Element) {
	match child_mut(mbox, "out") {
		Some(o) => *o = out,
		None => mbox.children.push(Node::Element(out)),
	}
}

/// The format entry (`id0`) of the first run in a result node.
fn first_run(e: &Element) -> Option<String> {
	if e.name == "leaf" {
		return e.attr("id0").map(|v| v.into_owned());
	}
	e.elements().find_map(first_run)
}

/// Marks a result node's leaves read-only, and gives its text leaves one run in `format` (tns-format 7.1).
fn mark_result(e: &mut Element, format: Option<&str>) {
	if e.name == "leaf" {
		e.set_attr("readonly", "1");
		let len = e.text().chars().count();
		if let (Some(f), true) = (format, len > 0 && e.attr("name").as_deref() == Some("0text")) {
			e.set_attr("np", "1");
			e.set_attr("id0", f);
			e.set_attr("pp0", &len.to_string());
		}
	}
	for c in e.children.iter_mut().filter_map(Node::as_element_mut) {
		mark_result(c, format);
	}
}

/// Turns the page into `template` (see [`NotesEdit::Template`]); the parts take the place of the old ones.
fn set_template(w: &mut Element, ns: &Ns, template: Template) -> Result<(), Error> {
	let (old, first, second) = parts(w, ns);
	if old == template {
		return Ok(());
	}
	let at = ns
		.find(w, first)
		.map(|(i, _)| i)
		.ok_or_else(|| structure("this Notes page has the OS 1.x format, which is read-only"))?;
	let new = match template {
		Template::Default => {
			let mut inner = parse_inner(&ns.text(w, first).unwrap_or_default(), &ns.name(first))?;
			if let Some(text) = ns.text(w, second) {
				let mut other = parse_inner(&text, &ns.name(second))?;
				name_formats(&mut inner.root)?;
				name_formats(&mut other.root)?;
				merge_part(&mut inner.root, &other.root)?;
			}
			vec![ns.text_element("fmtxt", &inner.to_xml())]
		}
		Template::Qa => vec![
			ns.text_element(QUESTION, EMPTY),
			ns.text_element(ANSWER, EMPTY).attr_with("qah", "0"),
		],
		Template::Proof => vec![ns.text_element(STATEMENTS, EMPTY), ns.text_element(REASONS, EMPTY)],
	};
	let is_part = |n: &Node| {
		n.as_element()
			.is_some_and(|e| PARTS.iter().any(|p| e.name == ns.name(p)))
	};
	let before = w.children[..at].iter().filter(|n| is_part(n)).count();
	w.children.retain(|n| !is_part(n));
	let at = at - before;
	w.children.splice(at..at, new.into_iter().map(Node::Element));
	Ok(())
}

/// An id for a new format entry beside `ids`: one past the highest, else (past `u32::MAX`, a foreign file) the
/// lowest free one. `None` without ids.
pub fn new_format_id(ids: &[u32]) -> Option<u32> {
	let max = *ids.iter().max()?;
	Some(
		max.checked_add(1)
			.unwrap_or_else(|| (0..u32::MAX).find(|i| !ids.contains(i)).unwrap_or(u32::MAX)),
	)
}

/// Appends the paragraphs of the part `second` to the part `first`. The format entries they use move to
/// `first`'s table: an equal entry is reused, another is added under a new id.
fn merge_part(first: &mut Element, second: &Element) -> Result<(), Error> {
	let entries = |root: &Element| -> Vec<Element> {
		root.elements()
			.find(|e| e.name == "formatManager")
			.map(|fm| fm.elements().filter(|e| e.name == "formatEntry").cloned().collect())
			.unwrap_or_default()
	};
	let key = |e: &Element| -> Vec<(String, String)> {
		e.attrs
			.iter()
			.filter(|a| !matches!(a.name.as_str(), "entryIndex" | "entryID" | "entryRefCnt"))
			.map(|a| (a.name.clone(), a.value.clone()))
			.collect()
	};
	let id = |e: &Element| e.attr("entryID").map(|v| v.trim().to_owned());
	let mut map = HashMap::new();
	for e in entries(second) {
		let Some(old) = id(&e) else { continue };
		let ours = entries(first);
		let new = match ours.iter().find(|f| key(f) == key(&e)).and_then(id) {
			Some(i) => i,
			None => {
				let ids: Vec<u32> = ours.iter().filter_map(|f| id(f)?.parse().ok()).collect();
				let next = new_format_id(&ids).unwrap_or(0);
				push_entries(table_mut(first)?, vec![(e, next)]);
				next.to_string()
			}
		};
		map.insert(old, new);
	}
	fn remap(e: &mut Element, map: &HashMap<String, String>) {
		for a in &mut e.attrs {
			let is_id = a
				.name
				.strip_prefix("id")
				.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
			if let Some(new) = map.get(a.value.trim()).filter(|_| is_id) {
				a.value.clone_from(new);
			}
		}
		for c in e.children.iter_mut().filter_map(Node::as_element_mut) {
			remap(c, map);
		}
	}
	let paras: Vec<Node> = doc_node(second)
		.and_then(|p| second.element(&p))
		.map(|d| {
			d.elements()
				.filter(|c| named(c, "node", "1para"))
				.map(|p| {
					let mut p = p.clone();
					remap(&mut p, &map);
					Node::Element(p)
				})
				.collect()
		})
		.unwrap_or_default();
	let path = doc_node(first).ok_or_else(|| structure("Notes text without a 1doc node"))?;
	let doc = first.element_mut(&path).ok_or_else(|| structure("1doc"))?;
	doc.self_closing = false;
	doc.children.extend(paras);
	Ok(())
}

pub(crate) fn parse_inner(text: &str, what: &str) -> Result<XmlDoc, Error> {
	xml::parse(text).map_err(|error| Error::Xml {
		entry: what.to_owned(),
		error,
	})
}

fn read_inline(e: &Element, items: &mut Vec<Inline>) {
	let name = e.attr("name");
	match (e.name.as_str(), name.as_deref()) {
		// The last three are styles, which a page with the root `1doc` still names: it has no table for their looks.
		("leaf", Some("1word" | "1title" | "1subhead" | "1keyword")) => {
			for (format, text) in runs_of(e) {
				push_text(items, TextRun { text, format });
			}
		}
		// A chem box (`flags="32"`) has no `mbox` and is never evaluated.
		("node", Some("0el")) if e.attr("flags").as_deref() != Some("32") => items.push(Inline::Math(MathBox::read(e))),
		("leaf", Some("1widgetNode")) if e.attr("sliderString").is_none() => {
			items.push(Inline::Image(ImageRef::read(e)))
		}
		("cursor", _) => {}
		_ => items.push(Inline::Other(e.clone())),
	}
}

/// Appends text, merging it into the previous run when the format matches.
fn push_text(items: &mut Vec<Inline>, run: TextRun) {
	if run.text.is_empty() {
		return;
	}
	if let Some(Inline::Text(prev)) = items.last_mut()
		&& prev.format == run.format
	{
		prev.text.push_str(&run.text);
		return;
	}
	items.push(Inline::Text(run));
}

/// Words with their trailing spaces (spec section 8.4).
pub(crate) fn words(text: &str) -> Vec<&str> {
	let mut out = Vec::new();
	let mut start = 0;
	let mut in_space = false;
	for (i, c) in text.char_indices() {
		if c == ' ' {
			in_space = true;
		} else if in_space {
			out.push(&text[start..i]);
			start = i;
			in_space = false;
		}
	}
	if start < text.len() {
		out.push(&text[start..]);
	}
	out
}

fn leaf(format: Option<u32>, text: &str) -> Element {
	let mut e = Element::new("leaf").attr_with("name", "1word");
	if let Some(f) = format {
		e.set_attr("np", "1");
		e.set_attr("id0", &f.to_string());
		e.set_attr("pp0", &text.chars().count().to_string());
	}
	if text.is_empty() {
		e.self_closing = true;
	} else {
		e.set_text(text);
	}
	e
}

/// The child index path of the `1doc` node: the root itself or one of its children.
fn doc_node(root: &Element) -> Option<Vec<usize>> {
	if named(root, "node", "1doc") {
		return Some(Vec::new());
	}
	root.indexed_elements()
		.find(|(_, c)| named(c, "node", "1doc"))
		.map(|(i, _)| vec![i])
}

/// One r2dtotree part of a Notes page.
fn read_part(w: &Element, ns: &Ns, local: &str) -> Result<Option<Notes>, Error> {
	let Some(fm) = ns.child(w, local) else {
		return Ok(None);
	};
	let mut inner = parse_inner(&fm.text(), &ns.name(local))?;
	name_formats(&mut inner.root)?;
	let formats = read_formats(&inner.root);
	// Taken, not copied: a page may hold thousands of images, each a tree of twenty elements.
	let paragraphs = doc_node(&inner.root)
		.and_then(|p| inner.root.element_mut(&p))
		.map(|d| std::mem::take(&mut d.children))
		.unwrap_or_default()
		.into_iter()
		.filter_map(|n| match n {
			Node::Element(p) if named(&p, "node", "1para") => Some(Paragraph::read(p)),
			_ => None,
		})
		.collect();
	Ok(Some(Notes {
		paragraphs,
		legacy: false,
		formats,
		answer: None,
		template: Template::Default,
		answer_hidden: false,
	}))
}

/// The page's template and the elements of its two parts (the second empty for Default).
fn parts(w: &Element, ns: &Ns) -> (Template, &'static str, &'static str) {
	if ns.find(w, QUESTION).is_some() {
		(Template::Qa, QUESTION, ANSWER)
	} else if ns.find(w, STATEMENTS).is_some() {
		(Template::Proof, STATEMENTS, REASONS)
	} else {
		(Template::Default, "fmtxt", "")
	}
}

pub(crate) fn read(w: &Element, ns: &Ns) -> Result<Notes, Error> {
	let (template, first, second) = parts(w, ns);
	if let Some(mut notes) = read_part(w, ns, first)? {
		notes.template = template;
		if !second.is_empty() {
			notes.answer = read_part(w, ns, second)?.map(Box::new);
		}
		notes.answer_hidden =
			template == Template::Qa && ns.find(w, ANSWER).and_then(|(_, a)| a.attr("qah")).as_deref() == Some("1");
		return Ok(notes);
	}
	let text = ns.text(w, "txt").unwrap_or_default();
	Ok(Notes {
		paragraphs: text.split('\n').map(Paragraph::text).collect(),
		legacy: true,
		formats: Vec::new(),
		answer: None,
		template: Template::Default,
		answer_hidden: false,
	})
}

#[cfg(test)]
fn apply(w: &mut Element, ns: &Ns, edit: NotesEdit) -> Result<(), Error> {
	apply_all(w, ns, vec![edit])
}

/// Applies `edits` in order; those of one text that follow each other read and write it once.
pub(crate) fn apply_all(w: &mut Element, ns: &Ns, edits: Vec<NotesEdit>) -> Result<(), Error> {
	let on_text = |e: &NotesEdit| !matches!(e, NotesEdit::Template(_) | NotesEdit::HideAnswer(_));
	let mut edits = edits.into_iter().peekable();
	while let Some(edit) = edits.next() {
		if !on_text(&edit) {
			change_page(w, ns, edit)?;
			continue;
		}
		let answer = matches!(edit, NotesEdit::Answer(_));
		let mut same = vec![edit];
		while let Some(e) = edits.next_if(|e| on_text(e) && matches!(e, NotesEdit::Answer(_)) == answer) {
			same.push(e);
		}
		change_text(w, ns, answer, same)?;
	}
	Ok(())
}

/// The template, and whether the answer shows.
fn change_page(w: &mut Element, ns: &Ns, edit: NotesEdit) -> Result<(), Error> {
	match edit {
		NotesEdit::Template(t) => return set_template(w, ns, t),
		NotesEdit::HideAnswer(hide) => {
			let (i, _) = ns
				.find(w, ANSWER)
				.ok_or_else(|| structure("this Notes page has no answer"))?;
			if let Some(a) = w.children[i].as_element_mut() {
				a.set_attr("qah", if hide { "1" } else { "0" });
			}
		}
		_ => {}
	}
	Ok(())
}

/// Adds TI 6.3's default format to a table without it while some text has no format: TI's software gives such text the
/// default, and without one in the table it writes that over the second entry, whose text loses its look.
fn keep_second_format(root: &mut Element) -> Result<(), Error> {
	fn bare(e: &Element) -> bool {
		(e.name == "leaf" && e.attr("id0").is_none()) || e.elements().any(bare)
	}
	if !bare(root) {
		return Ok(());
	}
	let default = parse_inner(DEFAULT_FORMAT, "format entry")?.root;
	let Some(fm) = child_mut(root, "formatManager") else {
		return Ok(());
	};
	let look = |e: &Element| FORMAT_OWN_ATTRS[3..].iter().all(|a| e.attr(a) == default.attr(a));
	let entries: Vec<&Element> = fm.elements().filter(|e| e.name == "formatEntry").collect();
	if entries.len() < 2 || entries.iter().any(|e| look(e)) {
		return Ok(());
	}
	let ids: Vec<u32> = entries
		.iter()
		.filter_map(|e| e.attr("entryID")?.trim().parse().ok())
		.collect();
	if let Some(id) = new_format_id(&ids) {
		push_entries(fm, vec![(default, id)]);
	}
	Ok(())
}

/// Whether TI's software drops a look of a Notes page in `e` that nobody edited ([`keep_second_format`]).
pub(crate) fn loses_format(e: &Element) -> bool {
	if e.local_name() != "wdgt" {
		return e.elements().any(loses_format);
	}
	let Some(ns) = notes_ns(e) else { return false };
	let entries = |e: &Element| {
		let table = e.elements().find(|c| c.name == "formatManager");
		table.map_or(0, |t| t.elements().count())
	};
	let (_, first, second) = parts(e, &ns);
	[first, second].iter().any(|local| {
		let text = ns.text(e, local).filter(|t| t.contains("<formatEntry"));
		let Some(mut inner) = text.and_then(|t| parse_inner(&t, local).ok()) else {
			return false;
		};
		name_formats(&mut inner.root).is_ok() && {
			let had = entries(&inner.root);
			keep_second_format(&mut inner.root).is_ok() && entries(&inner.root) > had
		}
	})
}

/// Gives each such page in `e` the entry that keeps the look.
pub(crate) fn keep_formats(e: &mut Element) {
	if e.local_name() != "wdgt" {
		let inner = e.children.iter_mut().filter_map(Node::as_element_mut);
		inner.for_each(keep_formats);
	} else if let Some(ns) = notes_ns(e).filter(|_| loses_format(e)) {
		// A page that cannot be read stays as it is.
		let _ = change_text(e, &ns, false, Vec::new());
		if !parts(e, &ns).2.is_empty() {
			let _ = change_text(e, &ns, true, Vec::new());
		}
	}
}

fn notes_ns(widget: &Element) -> Option<Ns> {
	let kind = super::AppKind::of(widget);
	(kind == super::AppKind::Notes).then(|| kind.ns(widget).ok())?
}

/// Applies `edits` to the text of the page, or of its `answer`.
fn change_text(w: &mut Element, ns: &Ns, answer: bool, edits: Vec<NotesEdit>) -> Result<(), Error> {
	let (_, first, second) = parts(w, ns);
	let local = if answer { second } else { first };
	let (fi, fm) = ns.find(w, local).ok_or_else(|| {
		structure(if local == "fmtxt" {
			"this Notes page has the OS 1.x format, which is read-only"
		} else {
			"this Notes page has no answer"
		})
	})?;
	let mut inner = parse_inner(&fm.text(), &ns.name(local))?;
	name_formats(&mut inner.root)?;
	for edit in edits {
		match edit {
			NotesEdit::Answer(e) => match *e {
				NotesEdit::Answer(_) | NotesEdit::Template(_) | NotesEdit::HideAnswer(_) => {
					return Err(invalid("an answer has no answer or template"));
				}
				e => edit_text(&mut inner.root, e)?,
			},
			e => edit_text(&mut inner.root, e)?,
		}
	}
	keep_second_format(&mut inner.root)?;
	let text = inner.to_xml();
	if let Some(fm) = w.children[fi].as_element_mut() {
		fm.set_text(&text);
	}
	Ok(())
}

fn edit_text(root: &mut Element, edit: NotesEdit) -> Result<(), Error> {
	if let NotesEdit::AddFormat { id, format } = edit {
		return add_format(root, id, format);
	}
	let path = doc_node(root).ok_or_else(|| structure("Notes text without a 1doc node"))?;
	let doc = root.element_mut(&path).ok_or_else(|| structure("1doc"))?;
	let paras: Vec<usize> = doc
		.indexed_elements()
		.filter(|(_, c)| named(c, "node", "1para"))
		.map(|(i, _)| i)
		.collect();
	let out_of_range = |i: usize| invalid(format!("no paragraph {i}"));
	match edit {
		NotesEdit::SetParagraph { index, paragraph } => {
			let at = *paras.get(index).ok_or_else(|| out_of_range(index))?;
			doc.children[at] = Node::Element(paragraph.write()?);
		}
		NotesEdit::InsertParagraph { index, paragraph } => {
			let at = match paras.get(index) {
				Some(&i) => i,
				None if index == paras.len() => paras.last().map_or(doc.children.len(), |i| i + 1),
				None => return Err(out_of_range(index)),
			};
			doc.self_closing = false;
			doc.children.insert(at, Node::Element(paragraph.write()?));
		}
		NotesEdit::RemoveParagraph(index) => {
			let at = *paras.get(index).ok_or_else(|| out_of_range(index))?;
			if paras.len() == 1 {
				doc.children[at] = Node::Element(Paragraph::text("").write()?);
			} else {
				doc.children.remove(at);
			}
		}
		NotesEdit::SetText(text) => {
			let text = text.replace("\r\n", "\n").replace('\r', "\n");
			let new = text
				.split('\n')
				.map(|l| Paragraph::text(l).write())
				.collect::<Result<Vec<_>, _>>()?;
			let at = paras.first().copied().unwrap_or(doc.children.len());
			for &i in paras.iter().rev() {
				doc.children.remove(i);
			}
			doc.self_closing = false;
			for (k, p) in new.into_iter().enumerate() {
				doc.children.insert(at + k, Node::Element(p));
			}
		}
		NotesEdit::AddFormat { .. } | NotesEdit::Answer(_) | NotesEdit::Template(_) | NotesEdit::HideAnswer(_) => {}
	}
	Ok(())
}

/// The parts of a plain text, in bytes, that do not look as TI's default text does.
pub type Looks = Vec<(Range<usize>, TextFormat)>;

/// The plain text of an r2dtotree held as elements (Question prompts and choices): one line per paragraph.
pub fn r2d_plain_text(e: &Element) -> String {
	r2d_styled_text(e).0
}

/// [`r2d_plain_text`] with the looks of its parts. The font does not count: a question's own text is in TI-Nspire,
/// which nobody chose there.
pub(crate) fn r2d_styled_text(e: &Element) -> (String, Looks) {
	let mut e = e.clone();
	let at = e.indexed_elements().find(|(_, c)| c.name == "r2dtotree").map(|c| c.0);
	let tree = match at {
		Some(i) => e.children[i].as_element_mut(),
		None => Some(&mut e),
	};
	let formats = tree.map_or_else(Vec::new, |t| {
		// On an error the words show without their looks.
		let _ = name_formats(t);
		read_formats(t)
	});
	#[derive(Default)]
	struct Out {
		text: String,
		runs: Vec<(Range<usize>, u32)>,
		begun: bool,
	}
	fn walk(e: &Element, out: &mut Out) {
		for c in e.elements() {
			if named(c, "node", "1para") {
				if std::mem::replace(&mut out.begun, true) {
					out.text.push('\n');
				}
				text_of(c, out);
			} else {
				walk(c, out);
			}
		}
	}
	fn text_of(e: &Element, out: &mut Out) {
		for c in &e.children {
			match c {
				Node::Text(t) => out.text.push_str(&xml::unescape(t)),
				Node::CData(t) => out.text.push_str(t),
				Node::Element(c) if named(c, "leaf", "1word") => {
					for (format, run) in runs_of(c) {
						let from = out.text.len();
						out.text.push_str(&run);
						out.runs.extend(format.map(|id| (from..out.text.len(), id)));
					}
				}
				Node::Element(c) if !matches!(c.name.as_str(), "mbox" | "formatManager" | "cursor" | "wdgt") => {
					text_of(c, out)
				}
				Node::Element(_) => {}
			}
		}
	}
	let mut out = Out::default();
	walk(&e, &mut out);
	let mut looks = Looks::new();
	for (at, id) in out.runs.into_iter().filter(|r| !r.0.is_empty()) {
		let Some(entry) = formats.iter().find(|f| f.id == id) else {
			continue;
		};
		let look = TextFormat {
			font: Font::default(),
			..entry.format
		};
		if look == TextFormat::default() {
			continue;
		}
		match looks.last_mut() {
			Some((r, f)) if r.end == at.start && *f == look => r.end = at.end,
			_ => looks.push((at, look)),
		}
	}
	(out.text, looks)
}

/// The pictures in an r2dtotree, each with its line of [`r2d_plain_text`].
pub(crate) fn r2d_pictures(e: &Element) -> Vec<(usize, ImageRef)> {
	fn walk(e: &Element, line: &mut usize, out: &mut Vec<(usize, ImageRef)>) {
		for c in e.elements() {
			if named(c, "leaf", "1widgetNode") {
				let picture = ImageRef::read(c);
				if !picture.name.is_empty() {
					out.push((line.saturating_sub(1), picture));
				}
			} else {
				*line += usize::from(named(c, "node", "1para"));
				walk(c, line, out);
			}
		}
	}
	let mut out = Vec::new();
	walk(e, &mut 0, &mut out);
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	fn widget(fmtxt: &str) -> Element {
		let ns = Ns::fixed("np", "urn:TI.Notepad");
		Element::new("wdgt")
			.attr_with("xmlns:np", "urn:TI.Notepad")
			.attr_with("type", "TI.Notepad")
			.child_with(ns.text_element("fmtxt", fmtxt))
	}

	#[test]
	fn a_page_of_an_older_version_keeps_its_formats() {
		let entry = |id: u8, tc: u32, fst: u8| {
			format!(
				"<formatEntry entryIndex=\"{id}\" entryID=\"{id}\" entryRefCnt=\"9\" tc=\"{tc}\" fc=\"268435199\" fs=\"11\" \
				 fst=\"{fst}\" cc=\"0\" fest=\"0\" feun=\"0\" fesub=\"0\" fesup=\"0\" fn0=\"TI-Nspire Sans\"></formatEntry>"
			)
		};
		let page = |first: u32| {
			let mut w = widget(&format!(
				"<r2dtotree version=\"1\"><formatManager tableSize=\"2\" capacity=\"10\">{}{}</formatManager><node \
				 name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><leaf name=\"1word\" np=\"1\" id0=\"1\" \
				 pp0=\"3\">red</leaf></node></node></node></r2dtotree>",
				entry(0, first, 0),
				entry(1, 16_711_681, 1),
			));
			let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
			let paragraph = Paragraph::new(vec![]);
			apply(&mut w, &ns, NotesEdit::InsertParagraph { index: 1, paragraph }).unwrap();
			read(&w, &ns).unwrap().formats
		};
		let formats = page(0);
		assert_eq!((formats.len(), formats[1].format.color), (3, 16_711_681));
		assert_eq!((formats[2].id, formats[2].format.bold), (2, false));
		// TI 6.3's own table has the default.
		assert_eq!(page(1).len(), 2);
		// The save gives a page that nobody edited the default too.
		for (first, want) in [(0, 3), (1, 2)] {
			let table = [entry(0, first, 0), entry(1, 16_711_681, 1)].concat();
			let word = "<leaf name=\"1word\" np=\"1\" id0=\"1\" pp0=\"3\">red</leaf><node name=\"0el\"><leaf \
			            name=\"0text\">x</leaf></node>";
			let mut card = Element::new("card");
			card.children.push(Node::Element(widget(&format!(
				"<r2dtotree version=\"1\"><formatManager>{table}</formatManager><node name=\"1doc\"><node name=\"1para\">\
				 <node name=\"1rtline\">{word}</node></node></node></r2dtotree>"
			))));
			assert_eq!(loses_format(&card), want == 3);
			keep_formats(&mut card);
			let w = card.elements().next().unwrap();
			let n = read(w, &Ns::of(w, "urn:TI.Notepad").unwrap()).unwrap();
			assert_eq!(n.formats.len(), want);
			assert!(!loses_format(&card));
		}
	}

	/// Text of an older version, as TI's activities hold it: the formats are on the words. TI 6.3 saves them in a table
	/// and gives `red ` the same end (its Save As of an activity, 2026-12-26).
	#[test]
	fn formats_on_the_words_become_a_table() {
		let run = |k: u8, tc: u32, fst: u8, rest: &str| {
			format!(
				"tc{k}=\"{tc}\" fc{k}=\"268435199\" fn{k}=\"\" fs{k}=\"0\" fst{k}=\"{fst}\" fest{k}=\"0\" feun{k}=\"0\" \
				 fesub{k}=\"0\" fesup{k}=\"0\" cc{k}=\"0\" {rest}"
			)
		};
		let word = |runs: &str, text: &str| format!("<leaf name=\"1word\" fi=\"1\" {runs} ucf=\"1\">{text}</leaf>");
		let red = word(&format!("np=\"1\" {}", run(0, 16_711_681, 1, "pp0=\"3\"")), "red ");
		let two = format!("np=\"2\" {}{}", run(0, 0, 0, "pp0=\"1\" "), run(1, 1, 2, "pp1=\"2\""));
		let under = word("np=\"1\" tc0=\"0\" fs0=\"9\" feun0=\"-1\" pp0=\"5\"", "under");
		let math = "<node name=\"0el\" fi=\"1\" tc=\"254\" fc=\"268435199\" ft=\"0\" fn0=\"\" fs=\"11\" fst=\"0\" \
		            fest=\"0\"><leaf name=\"0text\">x</leaf></node>";
		let line = |s: &str| format!("<node name=\"1para\"><node name=\"1rtline\">{s}</node></node>");
		let old = format!(
			"<r2dtotree><node name=\"1doc\">{}{}</node></r2dtotree>",
			line(&format!("{red}{}{math}", word(&two, "ab"))),
			line(&format!("{under}<leaf name=\"1word\"> plain</leaf>")),
		);
		let mut w = widget(&old);
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		let looks = |w: &Element| -> Vec<(String, TextFormat)> {
			let n = read(w, &ns).unwrap();
			let texts = n.paragraphs.iter().flat_map(|p| &p.items).filter_map(|i| match i {
				Inline::Text(r) => Some((r.text.clone(), n.format_of(r.format))),
				_ => None,
			});
			texts.collect()
		};
		let d = TextFormat::default();
		let bold = TextFormat {
			bold: true,
			color: 16_711_681,
			..d
		};
		let expected = [
			("red ".to_owned(), bold),
			("a".to_owned(), d),
			("b".to_owned(), TextFormat { italic: true, ..d }),
			(
				"under".to_owned(),
				TextFormat {
					underline: true,
					size: 9,
					..d
				},
			),
			(" plain".to_owned(), d),
		];
		assert_eq!(looks(&w), expected);
		assert_eq!(ns.text(&w, "fmtxt").unwrap(), old, "reading changes nothing");
		// A question holds the same tree.
		let (text, shown) = r2d_styled_text(&parse_inner(&old, "question").unwrap().root);
		assert_eq!(text, "red abx\nunder plain");
		assert_eq!(shown[0], (0..4, bold));

		// Question and answer in the old form become one text.
		let mut qa = Element::new("wdgt")
			.attr_with("xmlns:np", "urn:TI.Notepad")
			.child_with(ns.text_element("mFlags", "1024"))
			.child_with(ns.text_element("fmqatq", &old))
			.child_with(ns.text_element("fmqata", &old));
		apply(&mut qa, &ns, NotesEdit::Template(Template::Default)).unwrap();
		assert_eq!(looks(&qa), [&expected[..], &expected[..]].concat());

		// An edit of the second paragraph, with a format that the page has and a new one.
		let n = read(&w, &ns).unwrap();
		let mut items = n.paragraphs[1].items.clone();
		let new = TextFormat { strike: true, ..d };
		for (text, format) in [("!", Some(1)), ("?", Some(9))] {
			items.push(Inline::Text(TextRun {
				text: text.into(),
				format,
			}));
		}
		apply(&mut w, &ns, NotesEdit::AddFormat { id: 9, format: new }).unwrap();
		let paragraph = Paragraph::new(items);
		apply(&mut w, &ns, NotesEdit::SetParagraph { index: 1, paragraph }).unwrap();
		let mut after = expected.to_vec();
		after.extend([("!".to_owned(), bold), ("?".to_owned(), new)]);
		assert_eq!(looks(&w), after);
		let xml = ns.text(&w, "fmtxt").unwrap();
		assert!(!xml.contains("fi=") && !xml.contains("ft="), "{xml}");
		assert!(xml.contains("<formatManager tableSize=\"6\" capacity=\"10\">"), "{xml}");
		assert!(
			xml.contains("<leaf name=\"1word\" np=\"1\" id0=\"1\" pp0=\"3\" ucf=\"1\">red </leaf>"),
			"{xml}"
		);
		assert!(
			xml.contains("<leaf name=\"1word\" np=\"2\" id0=\"0\" pp0=\"1\" id1=\"2\" pp1=\"2\" ucf=\"1\">"),
			"{xml}"
		);
		assert!(xml.contains("<node name=\"0el\" id0=\"3\"><leaf"), "{xml}");
	}

	#[test]
	fn styles_without_a_table_are_text() {
		let line = "<leaf name=\"1title\">T </leaf><leaf name=\"1subhead\">S </leaf><leaf name=\"1keyword\">K</leaf>";
		let w = widget(&format!(
			"<node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\">{line}</node></node></node>"
		));
		let n = read(&w, &Ns::of(&w, "urn:TI.Notepad").unwrap()).unwrap();
		assert_eq!(n.plain_text(), "T S K");
	}

	/// TI 6.3 saves the three styles of older versions as formats of plain words (its Save As, 2026-12-26).
	#[test]
	fn styles_of_older_versions_are_formats() {
		let w = widget(
			"<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><leaf name=\"1title\">T </leaf>\
			 <leaf name=\"1subhead\" fi=\"1\" np=\"1\" tc0=\"254\" fc0=\"268435199\" pp0=\"1\">S </leaf><leaf \
			 name=\"1keyword\" fi=\"1\" np=\"1\" fst0=\"2\" pp0=\"1\">K</leaf></node></node></node></r2dtotree>",
		);
		let n = read(&w, &Ns::of(&w, "urn:TI.Notepad").unwrap()).unwrap();
		let looks: Vec<_> = n.paragraphs[0]
			.items
			.iter()
			.map(|i| {
				let Inline::Text(r) = i else { panic!() };
				(r.text.as_str(), n.format_of(r.format))
			})
			.collect();
		let d = TextFormat::default();
		let title = TextFormat { underline: true, ..d };
		let subhead = TextFormat {
			italic: true,
			color: 254,
			..d
		};
		let keyword = TextFormat {
			italic: true,
			bold: true,
			..d
		};
		assert_eq!(looks, [("T ", title), ("S ", subhead), ("K", keyword)]);
	}

	#[test]
	fn a_box_has_the_warnings_of_its_result() {
		let n = nspire_math::parse("x^2").unwrap();
		let m = MathBox::from_text("√(x^2)^2").with_result(&n, &n, false);
		assert_eq!(m.warnings(), [0; 0]);
		let mut e = m.write().unwrap();
		*mbox_mut(&mut e)
			.and_then(|m| child_mut(child_mut(m, "out")?, "warn"))
			.unwrap() = Element::with_text("warn", "{10009,10012}");
		let m = MathBox::read(&e);
		assert_eq!(m.warnings(), [10009, 10012]);
		assert_eq!(m.with_result(&n, &n, true).warnings(), [0; 0], "evaluated again");
		assert_eq!(m.with_text("x").warnings(), [0; 0], "another input");
	}

	#[test]
	fn reads_runs_math_and_images() {
		let w = widget(
			"<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><leaf name=\"1word\" np=\"2\" \
			 id0=\"0\" pp0=\"3\" id1=\"1\" pp1=\"2\">Big T<cursor index=\"0\"/></leaf><leaf name=\"1word\">x &lt; </leaf>\
			 <node name=\"0el\" flags=\"8\"><mbox><attr iomode=\"1\"/><out><err>0</err></out></mbox><node \
			 name=\"0el\"><leaf name=\"0text\">a+1</leaf></node></node></node></node><node name=\"1para\"><node \
			 name=\"1rtline\"><leaf name=\"1widgetNode\"><wdgt type=\"Image\"><name>AB.BMP</name><width>4</width>\
			 <height>2</height></wdgt></leaf></node></node></node></r2dtotree>",
		);
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		let notes = read(&w, &ns).unwrap();
		let p = &notes.paragraphs[0].items;
		assert_eq!(
			p[0],
			Inline::Text(TextRun {
				text: "Big".into(),
				format: Some(0)
			})
		);
		assert!(matches!(&p[1], Inline::Text(t) if t.text == " T" && t.format == Some(1)));
		assert!(matches!(&p[2], Inline::Text(t) if t.text == "x < "));
		let Inline::Math(m) = &p[3] else { panic!() };
		assert_eq!(m.text(), "a+1");
		assert_eq!(m.settings()[0], ("iomode".into(), "1".into()));
		assert!(m.expr().is_some());
		assert!(matches!(&notes.paragraphs[1].items[0], Inline::Image(i) if i.name == "AB.BMP" && i.width == 4));
		assert_eq!(notes.plain_text(), "Big Tx < a+1\n");
	}

	#[test]
	fn image_resize_as_ti_stores_it() {
		// TI's corner drag of a 64 × 48 image.
		let i = ImageRef::new("A.BMP", 64, 48);
		assert_eq!(i.shown_size(), (64, 48));
		let r = i.with_size(81, 60, 305.0);
		assert_eq!((r.shown_size(), r.width, r.height), ((81, 60), 64, 48));
		// The same share of a narrower pane; one as it was put in has its own size in each.
		assert_eq!([305.0, 145.0].map(|w| r.size_in(w)), [(81, 60), (39, 29)]);
		assert_eq!([305.0, 145.0].map(|w| i.size_in(w)), [(64, 48); 2]);
		assert_eq!(i.with_size(136, 92, 145.0).size_in(145.0), (136, 92));
		// As TI saves one of 5 × 3: the share of 20.
		let small = r#"<leaf baseWidth="5" baseHeight="3"><wdgt type="Image"><width>5</width><height>3</height>
			<ratiow>0.065574</ratiow><ratioh>0.094340</ratioh></wdgt></leaf>"#;
		let small = ImageRef::read(&crate::xml::parse(small).expect("parses").root);
		assert_eq!([305.0, 145.0].map(|w| small.size_in(w)), [(5, 3); 2]);
		let xml = r.write().to_xml();
		for part in [
			"baseWidth=\"81\"",
			"baseHeight=\"60\"",
			"<width>64</width>",
			"<crop x=\"0\" y=\"0\" w=\"64\" h=\"48\"/>",
			"<scfactorw>1.265625</scfactorw>",
			"<scfactorh>1.250000</scfactorh>",
			"<ratiow>0.265574</ratiow>",
			"<ratioh>0.283019</ratioh>",
		] {
			assert!(xml.contains(part), "{part}: {xml}");
		}
		// A drag of the right edge: only the width fields change.
		let e = i.with_size(81, 48, 305.0).write().to_xml();
		assert!(
			e.contains("<scfactorh>1.000000</scfactorh>") && e.contains("baseHeight=\"48\""),
			"{e}"
		);
	}

	#[test]
	fn edits_touch_only_their_paragraph() {
		let original = "<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><leaf name=\"1word\" \
		                np=\"1\" id0=\"0\" pp0=\"6\">Keep  </leaf></node></node><node name=\"1para\"/></node></r2dtotree>";
		let mut w = widget(original);
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		apply(
			&mut w,
			&ns,
			NotesEdit::SetParagraph {
				index: 1,
				paragraph: Paragraph::new(vec![
					Inline::Text(TextRun {
						text: "a <b> ".into(),
						format: Some(0),
					}),
					Inline::Math(MathBox::from_text("x^2")),
				]),
			},
		)
		.unwrap();
		let text = ns.text(&w, "fmtxt").unwrap();
		assert!(text.starts_with(&original[..original.find("<node name=\"1para\"/>").unwrap()]));
		assert!(text.contains("<leaf name=\"1word\" np=\"1\" id0=\"0\" pp0=\"2\">a </leaf>"));
		assert!(text.contains("pp0=\"4\">&lt;b&gt; </leaf>"));
		assert!(text.contains("<node name=\"0el\" flags=\"8\"><mbox><attr iomode=\"1\""));
		let back = read(&w, &ns).unwrap();
		assert_eq!(back.paragraphs[1].plain_text(), "a <b> x^2");
		apply(&mut w, &ns, NotesEdit::RemoveParagraph(0)).unwrap();
		apply(&mut w, &ns, NotesEdit::RemoveParagraph(0)).unwrap();
		assert_eq!(read(&w, &ns).unwrap().plain_text(), "");
		apply(&mut w, &ns, NotesEdit::SetText("one\r\ntwo".into())).unwrap();
		assert_eq!(read(&w, &ns).unwrap().plain_text(), "one\ntwo");
		assert!(apply(&mut w, &ns, NotesEdit::RemoveParagraph(5)).is_err());
		let bad = NotesEdit::InsertParagraph {
			index: 0,
			paragraph: Paragraph::text("a\u{1}"),
		};
		assert!(apply(&mut w, &ns, bad).is_err());
	}

	#[test]
	fn format_entries() {
		let mut w = widget(EMPTY);
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		assert!(read(&w, &ns).unwrap().formats.is_empty());
		let bold = TextFormat {
			bold: true,
			..TextFormat::default()
		};
		apply(&mut w, &ns, NotesEdit::AddFormat { id: 1, format: bold }).unwrap();
		let text = ns.text(&w, "fmtxt").unwrap();
		assert!(
			text.starts_with(
				"<r2dtotree version=\"1\"><formatManager tableSize=\"2\" capacity=\"10\"><formatEntry \
			                  entryIndex=\"0\" entryID=\"0\" entryRefCnt=\"2147483647\""
			),
			"{text}"
		);
		assert!(text.contains(
			"entryIndex=\"1\" entryID=\"1\" entryRefCnt=\"1\" tc=\"1\" fc=\"268435199\" fs=\"11\" fst=\"1\""
		));
		apply(
			&mut w,
			&ns,
			NotesEdit::SetParagraph {
				index: 0,
				paragraph: Paragraph::new(vec![Inline::Text(TextRun {
					text: "Hi".into(),
					format: Some(1),
				})]),
			},
		)
		.unwrap();
		let notes = read(&w, &ns).unwrap();
		assert_eq!(notes.formats.len(), 2);
		assert!(notes.formats.iter().all(|f| f.plain));
		assert_eq!(notes.format_of(Some(1)), bold);
		assert_eq!(notes.format_of(None), TextFormat::default());
		assert!(apply(&mut w, &ns, NotesEdit::AddFormat { id: 1, format: bold }).is_err());
		let all = TextFormat {
			bold: true,
			italic: true,
			underline: true,
			..TextFormat::default()
		};
		apply(&mut w, &ns, NotesEdit::AddFormat { id: 7, format: all }).unwrap();
		assert_eq!(read(&w, &ns).unwrap().format_of(Some(7)), all);
		assert!(ns.text(&w, "fmtxt").unwrap().contains(
			"entryID=\"7\" entryRefCnt=\"1\" tc=\"1\" fc=\"268435199\" fs=\"11\" fst=\"3\" cc=\"0\" fest=\"0\" feun=\"1\""
		));
		let marks = TextFormat {
			strike: true,
			superscript: true,
			..TextFormat::default()
		};
		apply(&mut w, &ns, NotesEdit::AddFormat { id: 8, format: marks }).unwrap();
		assert!(
			ns.text(&w, "fmtxt")
				.unwrap()
				.contains("entryID=\"8\" entryRefCnt=\"1\" tc=\"1\" fc=\"268435199\" fs=\"11\" fst=\"0\" cc=\"0\" fest=\"1\" feun=\"0\" fesub=\"0\" fesup=\"1\"")
		);
		let notes = read(&w, &ns).unwrap();
		assert_eq!(notes.format_of(Some(8)), marks);
		assert!(
			notes.formats.iter().all(|f| f.plain),
			"the new attributes are not font, size or colour"
		);
		let sub = TextFormat {
			subscript: true,
			..TextFormat::default()
		};
		apply(&mut w, &ns, NotesEdit::AddFormat { id: 9, format: sub }).unwrap();
		assert_eq!(read(&w, &ns).unwrap().format_of(Some(9)), sub);
	}

	#[test]
	fn colours_fonts_sizes() {
		// TI 6.3's entries: Light Gray text, Yellow fill, 9 pt, the math font; an older `tc="0"`.
		let entry = |i: u32, tc: u32, fc: u32, fs: u16, fname: &str, cc: u32| {
			format!(
				"<formatEntry entryIndex=\"{i}\" entryID=\"{i}\" entryRefCnt=\"2\" tc=\"{tc}\" fc=\"{fc}\" fs=\"{fs}\" \
				 fst=\"0\" cc=\"{cc}\" fest=\"0\" feun=\"0\" fesub=\"0\" fesup=\"0\" fn0=\"{fname}\"></formatEntry>"
			)
		};
		let entries = [
			entry(0, 1, NO_FILL, 11, "TI-Nspire Sans", 0),
			entry(1, 14_737_633, NO_FILL, 11, "TI-Nspire Sans", 0),
			entry(2, 1, 16_776_704, 9, "TI-Nspire", 0),
			entry(3, 0, NO_FILL, 11, "Comic", 0),
			entry(4, 129, NO_FILL, 24, "TI-Nspire Sans", 5),
		]
		.concat();
		let mut w = widget(&format!(
			"<r2dtotree version=\"1\"><formatManager tableSize=\"5\" capacity=\"10\">{entries}</formatManager><node \
			 name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><leaf name=\"1word\" np=\"1\" id0=\"1\" \
			 pp0=\"2\">ab</leaf></node></node></node></r2dtotree>"
		));
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		let notes = read(&w, &ns).unwrap();
		let f: Vec<TextFormat> = notes.formats.iter().map(|e| e.format).collect();
		assert_eq!(f[0], TextFormat::default());
		assert_eq!((f[1].color, f[1].fill), (14_737_633, NO_FILL));
		assert_eq!((f[2].fill, f[2].size, f[2].font), (16_776_704, 9, Font::Math));
		assert_eq!(
			(f[3].color, f[3].font),
			(BLACK, Font::Sans),
			"tc 0 is black, an unknown font reads as Sans"
		);
		assert_eq!(
			notes.formats.iter().map(|e| e.plain).collect::<Vec<_>>(),
			[true, true, true, false, false],
			"an unknown font or another cc is not described by the format"
		);
		// A new entry writes every attribute of its format; the others come from the first entry.
		let red_bold = TextFormat {
			bold: true,
			color: PALETTE[3].2,
			fill: PALETTE[8].1,
			size: 16,
			font: Font::Math,
			..TextFormat::default()
		};
		apply(
			&mut w,
			&ns,
			NotesEdit::AddFormat {
				id: 5,
				format: red_bold,
			},
		)
		.unwrap();
		assert!(ns.text(&w, "fmtxt").unwrap().contains(
			"<formatEntry entryIndex=\"5\" entryID=\"5\" entryRefCnt=\"1\" tc=\"16711681\" fc=\"16776704\" fs=\"16\" fst=\"1\" \
			 cc=\"0\" fest=\"0\" feun=\"0\" fesub=\"0\" fesup=\"0\" fn0=\"TI-Nspire\"></formatEntry>"
		));
		let back = read(&w, &ns).unwrap();
		assert_eq!((back.format_of(Some(5)), back.formats[5].plain), (red_bold, true));
		// The palette's names and values (tns-format 7.1).
		assert_eq!(
			PALETTE.map(|p| p.0).join(","),
			"Navy,Blue,Brown,Red,Magenta,Green,Dodger Blue,Orange,Yellow,White,Light Gray,Medium Gray,Gray,Dark Gray,Black"
		);
		assert_eq!(
			(PALETTE[14].1, PALETTE[14].2, PALETTE[6].1, PALETTE[6].2),
			(256, 1, 2_003_455, 2_003_198)
		);
		// The table grows as TI's does: 11 entries in 12, 15 in 15, 20 in 22.
		let mut seen = Vec::new();
		for id in 6..20 {
			apply(&mut w, &ns, NotesEdit::AddFormat { id, format: red_bold }).unwrap();
			let text = ns.text(&w, "fmtxt").unwrap();
			let head = &text[text.find("<formatManager").unwrap()..];
			seen.push(head[..head.find('>').unwrap()].to_owned());
		}
		for (size, cap) in [(11, 12), (14, 15), (15, 15), (16, 18), (20, 22)] {
			assert_eq!(
				seen[size - 7],
				format!("<formatManager tableSize=\"{size}\" capacity=\"{cap}\"")
			);
		}
	}

	#[test]
	fn math_boxes_activate_in_place() {
		let w = widget(
			"<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><node name=\"0el\" flags=\"8\">\
			 <mbox><attr iomode=\"1\" active=\"true\" id0=\"7\"/><out><err>0</err></out></mbox><node name=\"0el\" \
			 id0=\"0\"><leaf name=\"0text\" np=\"1\" id0=\"3\" pp0=\"1\">x</leaf><node name=\"0fraction\">((<node \
			 name=\"0el\"><leaf name=\"0text\">a</leaf></node>)/(<node name=\"0el\"><leaf name=\"0text\">b</leaf></node>\
			 ))</node></node></node></node></node></node></r2dtotree>",
		);
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		let notes = read(&w, &ns).unwrap();
		let Inline::Math(m) = &notes.paragraphs[0].items[0] else {
			panic!()
		};
		// A name before a fraction is a product, not a call.
		assert_eq!(m.text(), "x*(a/b)");
		assert!(m.active());
		let off = m.clone().with_active(false);
		assert!(!off.active());
		let xml = off.write().unwrap().to_xml();
		assert!(xml.contains("<attr iomode=\"1\" active=\"false\" id0=\"7\"/>"), "{xml}");
		assert!(
			xml.contains("np=\"1\" id0=\"3\" pp0=\"1\">x</leaf>"),
			"the rest is kept: {xml}"
		);
		assert_eq!(off.clone().with_active(true).write().unwrap(), m.write().unwrap());
		let new = MathBox::from_text("1+1").with_active(false);
		assert!(!new.active());
		assert!(new.write().unwrap().to_xml().contains("active=\"false\""));
	}

	#[test]
	fn math_box_attributes() {
		// tns-format 7.1's box, plus an attribute and an element nobody decoded.
		let w = widget(
			"<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><node name=\"0el\" flags=\"8\" \
			 id0=\"1\"><mbox><attr iomode=\"1\" digits=\"0\" angle=\"0\" symbol=\"1\" wrap=\"true\" warn=\"true\" \
			 comp=\"2\" active=\"true\" id0=\"3\" zz=\"7\"/><out><full>5</full><warn>{}</warn><err>0</err></out>\
			 <updatevars/></mbox><node name=\"0el\" id0=\"2\"><leaf name=\"0text\" np=\"1\" id0=\"2\" pp0=\"3\">2+3</leaf>\
			 </node><node name=\"0el\" id0=\"3\"><leaf name=\"0text\" readonly=\"1\" np=\"1\" id0=\"3\" pp0=\"1\">5</leaf>\
			 </node></node></node></node></node></r2dtotree>",
		);
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		let notes = read(&w, &ns).unwrap();
		let Inline::Math(m) = &notes.paragraphs[0].items[0] else {
			panic!()
		};
		assert_eq!((m.text(), m.setting("symbol")), ("2+3", Some("1")));
		let changed = m.clone().with_setting("iomode", "3").with_setting("digits", "14");
		let xml = changed.write().unwrap().to_xml();
		assert!(
			xml.contains(
				"<attr iomode=\"3\" digits=\"14\" angle=\"0\" symbol=\"1\" wrap=\"true\" warn=\"true\" comp=\"2\" \
				 active=\"true\" id0=\"3\" zz=\"7\"/>"
			),
			"{xml}"
		);
		assert!(xml.contains("<updatevars/>") && xml.contains("readonly=\"1\""), "{xml}");
		let mut w2 = w.clone();
		let p = Paragraph::new(vec![Inline::Math(changed)]);
		apply(&mut w2, &ns, NotesEdit::SetParagraph { index: 0, paragraph: p }).unwrap();
		let back = read(&w2, &ns).unwrap();
		let Inline::Math(b) = &back.paragraphs[0].items[0] else {
			panic!()
		};
		assert_eq!(
			(b.setting("iomode"), b.setting("digits"), b.setting("zz")),
			(Some("3"), Some("14"), Some("7"))
		);
		assert_eq!(
			m.clone().with_setting("symbol", "1"),
			*m,
			"an unchanged value writes nothing"
		);
		// New text keeps the settings and the unknown parts; the old result goes.
		let edited = b.with_text("2+4");
		let xml = edited.write().unwrap().to_xml();
		assert_eq!(edited.text(), "2+4");
		assert!(
			xml.contains("iomode=\"3\"") && xml.contains("comp=\"1\"") && xml.contains("zz=\"7\""),
			"{xml}"
		);
		assert!(
			xml.contains("<out><err>0</err></out><updatevars/>") && !xml.contains("readonly"),
			"{xml}"
		);
		assert!(xml.contains("id0=\"2147483647\""), "{xml}");
		let fresh = MathBox::from_text("1").with_setting("symbol", "2").with_text("x");
		assert_eq!((fresh.setting("symbol"), fresh.setting("comp")), (Some("2"), Some("1")));
		// A chem box is not a math box.
		let chem = widget(
			"<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><node name=\"0el\" \
			 flags=\"32\" id0=\"1\"><node name=\"0el\" id0=\"1\"><leaf name=\"0text\" np=\"1\" id0=\"1\" pp0=\"1\">H</leaf>\
			 </node></node></node></node></node></r2dtotree>",
		);
		let notes = read(&chem, &ns).unwrap();
		assert!(matches!(notes.paragraphs[0].items[0], Inline::Other(_)));
	}

	#[test]
	fn stored_results() {
		let num = |s: &str| nspire_math::parse(s).unwrap();
		// A new box evaluated: tns-format 7.1's evaluated form, without format runs.
		let m = MathBox::from_text("2+3").with_result(&num("5"), &num("5"), false);
		let xml = m.write().unwrap().to_xml();
		assert!(xml.contains("comp=\"2\""), "{xml}");
		assert!(m.evaluated() && !MathBox::from_text("2+3").evaluated());
		assert!(!m.without_result().evaluated());
		// The typed text of an evaluated box (`2/3.`, stored as `2/(3.)`) keeps the result; new text drops it.
		let f = MathBox::from_text("2/3.").with_result(&num("0.666667"), &num("0.666667"), false);
		assert!(f.text() != "2/3." && f.with_text("2/3.").evaluated() && f.with_text("2/3.").result().is_some());
		assert!(!f.with_text("2/4.").evaluated());
		assert!(
			xml.contains("<out><full>5</full><warn>{}</warn><err>0</err></out>"),
			"{xml}"
		);
		assert!(
			xml.ends_with("<node name=\"0el\"><leaf name=\"0text\" readonly=\"1\">5</leaf></node></node>"),
			"{xml}"
		);
		assert!(!xml.contains("id0"), "{xml}");
		assert_eq!(m.result(), Some(Ok(num("5"))));
		assert_eq!(m.full_result().as_deref(), Some("5"));
		// Stored in a page and read back.
		let w = widget(EMPTY);
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		let mut w2 = w.clone();
		let p = Paragraph::new(vec![Inline::Math(m.clone())]);
		apply(&mut w2, &ns, NotesEdit::SetParagraph { index: 0, paragraph: p }).unwrap();
		let Inline::Math(back) = &read(&w2, &ns).unwrap().paragraphs[0].items[0] else {
			panic!()
		};
		assert_eq!((back.result(), back.setting("comp")), (Some(Ok(num("5"))), Some("2")));
		let approx = back.with_result(&num("0.333333"), &num("0.33333333333333"), true);
		assert_eq!(approx.setting("comp"), Some("3"));
		assert_eq!(approx.full_result().as_deref(), Some("0.33333333333333"));
		// TI's box: the same result changes nothing, a new one keeps its format entry.
		let w = widget(
			"<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><node name=\"0el\" flags=\"8\" \
			 id0=\"1\"><mbox><attr iomode=\"1\" digits=\"0\" angle=\"0\" symbol=\"1\" wrap=\"true\" warn=\"true\" \
			 comp=\"2\" active=\"false\" id0=\"3\"/><out><full>5</full><warn>{}</warn><err>0</err></out></mbox>\
			 <node name=\"0el\" id0=\"2\"><leaf name=\"0text\" np=\"1\" id0=\"2\" pp0=\"3\">2+3</leaf></node>\
			 <node name=\"0el\" id0=\"3\"><leaf name=\"0text\" readonly=\"1\" np=\"1\" id0=\"3\" pp0=\"1\">5</leaf>\
			 </node></node></node></node></node></r2dtotree>",
		);
		let Inline::Math(ti) = &read(&w, &ns).unwrap().paragraphs[0].items[0] else {
			panic!()
		};
		assert_eq!((ti.result(), ti.active()), (Some(Ok(num("5"))), false));
		assert_eq!(ti.with_result(&num("5"), &num("5"), false), *ti);
		let xml = ti.with_result(&num("12"), &num("12"), false).write().unwrap().to_xml();
		assert!(xml.contains("comp=\"2\" active=\"false\" id0=\"3\"/>"), "{xml}");
		assert!(
			xml.contains(
				"pp0=\"3\">2+3</leaf></node><node name=\"0el\" id0=\"3\"><leaf name=\"0text\" readonly=\"1\" np=\"1\" id0=\"3\" \
				 pp0=\"2\">12</leaf></node></node>"
			),
			"{xml}"
		);
		// Back to never evaluated; evaluated again without a format entry of its own.
		let none = ti.without_result();
		let xml = none.write().unwrap().to_xml();
		assert!(
			xml.contains("comp=\"1\" active=\"false\" id0=\"2147483647\"/><out><err>0</err></out>"),
			"{xml}"
		);
		assert_eq!((none.result(), none.full_result()), (None, None));
		let xml = none.with_result(&num("5"), &num("5"), false).write().unwrap().to_xml();
		assert!(
			xml.contains("active=\"false\"/>") && xml.contains("readonly=\"1\">5<"),
			"{xml}"
		);
	}

	#[test]
	fn chem_boxes() {
		let Inline::Other(e) = chem_box(None, "H\u{2082}O + O\u{2082}") else {
			panic!()
		};
		assert_eq!(
			e.to_xml(),
			"<node name=\"0el\" flags=\"32\"><node name=\"0el\"><leaf name=\"0text\">H\u{2082}O + O\u{2082}</leaf></node>\
			 </node>"
		);
		assert_eq!(chem_text(&e).as_deref(), Some("H\u{2082}O + O\u{2082}"));
		// tns-format 7.1's box: the same text keeps it, new text keeps its attributes and counts `pp0`.
		let ti = xml::parse(
			"<node name=\"0el\" flags=\"32\" id0=\"1\"><node name=\"0el\" id0=\"1\"><leaf name=\"0text\" np=\"1\" \
			 id0=\"1\" pp0=\"8\">H\u{2082}O + O\u{2082}</leaf></node></node>",
		)
		.unwrap()
		.root;
		assert_eq!(chem_box(Some(&ti), "H\u{2082}O + O\u{2082}"), Inline::Other(ti.clone()));
		let Inline::Other(e) = chem_box(Some(&ti), "H\u{2082}") else {
			panic!()
		};
		assert_eq!(
			e.to_xml(),
			"<node name=\"0el\" flags=\"32\" id0=\"1\"><node name=\"0el\" id0=\"1\"><leaf name=\"0text\" np=\"1\" \
			 id0=\"1\" pp0=\"2\">H\u{2082}</leaf></node></node>"
		);
		let mb = MathBox::from_text("1").write().unwrap();
		assert_eq!(chem_text(&mb), None);
	}

	#[test]
	fn shapes() {
		// TI's Triangle holding "in" (run 6): kept while the text stays, `pp0` follows new text.
		let ti = xml::parse("<leaf name=\"1tri\" np=\"1\" id0=\"0\" pp0=\"2\" ef=\"0\">in</leaf>")
			.unwrap()
			.root;
		let one = |format: Option<u32>, text: &str| [(format, text.to_owned())];
		assert_eq!(shape_runs(&ti), Some((1, one(Some(0), "in").to_vec())));
		assert_eq!(shape(Some(&ti), 0, &one(Some(0), "in")), Inline::Other(ti.clone()));
		let Inline::Other(e) = shape(Some(&ti), 0, &one(Some(0), "abc")) else {
			panic!()
		};
		assert_eq!(
			e.to_xml(),
			"<leaf name=\"1tri\" np=\"1\" id0=\"0\" pp0=\"3\" ef=\"0\">abc</leaf>"
		);
		// New shapes in TI's form; only the first three carry `ef`.
		let new = |kind, format| match shape(None, kind, &one(format, "in")) {
			Inline::Other(e) => e.to_xml(),
			_ => panic!(),
		};
		assert_eq!(
			new(0, Some(0)),
			"<leaf name=\"1angle\" np=\"1\" id0=\"0\" pp0=\"2\" ef=\"0\">in</leaf>"
		);
		assert_eq!(
			new(6, Some(2)),
			"<leaf name=\"1vector\" np=\"1\" id0=\"2\" pp0=\"2\">in</leaf>"
		);
		assert_eq!(new(3, None), "<leaf name=\"1line\">in</leaf>");
		// TI's empty Triangle: self-closed, `pp0` 0.
		let Inline::Other(e) = shape(None, 1, &one(Some(0), "")) else {
			panic!()
		};
		assert_eq!(
			e.to_xml(),
			"<leaf name=\"1tri\" np=\"1\" id0=\"0\" pp0=\"0\" ef=\"0\"/>"
		);
		// TI's Triangle with a bold C, and what a change of its runs leaves.
		let text = "<leaf name=\"1tri\" np=\"2\" id0=\"0\" pp0=\"2\" id1=\"1\" pp1=\"3\" ef=\"0\" ucf=\"1\" ucfa=\"1\">ABC</leaf>";
		let two = xml::parse(text).unwrap().root;
		let runs = |r: &[(u32, &str)]| r.iter().map(|(f, t)| (Some(*f), (*t).to_owned())).collect::<Vec<_>>();
		assert_eq!(shape_runs(&two), Some((1, runs(&[(0, "AB"), (1, "C")]))));
		assert_eq!(
			shape(Some(&two), 1, &runs(&[(0, "A"), (0, "B"), (1, "C")])),
			Inline::Other(two.clone())
		);
		let changed = |r: &[(u32, &str)]| match shape(Some(&two), 1, &runs(r)) {
			Inline::Other(e) => e.to_xml(),
			_ => panic!(),
		};
		assert_eq!(
			changed(&[(1, "A"), (0, "B"), (1, "CD")]),
			"<leaf name=\"1tri\" np=\"3\" id0=\"1\" pp0=\"1\" id1=\"0\" pp1=\"2\" id2=\"1\" pp2=\"4\" ef=\"0\" ucf=\"1\" ucfa=\"1\">ABCD</leaf>"
		);
		assert_eq!(
			changed(&[(1, "ABC")]),
			"<leaf name=\"1tri\" np=\"1\" id0=\"1\" pp0=\"3\" ef=\"1\" ucf=\"1\" ucfa=\"1\">ABC</leaf>"
		);
		assert_eq!(shape_runs(&leaf(None, "in")), None);
	}

	#[test]
	fn runs_end_where_pp_says() {
		// TI's `ppK` count from the start of the leaf (tns-format 7.1): "abc" in three formats.
		let e = xml::parse(
			"<leaf name=\"1word\" np=\"3\" id0=\"0\" pp0=\"1\" id1=\"1\" pp1=\"2\" id2=\"0\" pp2=\"3\">abc</leaf>",
		)
		.unwrap()
		.root;
		let mut items = Vec::new();
		read_inline(&e, &mut items);
		let runs: Vec<(String, Option<u32>)> = items
			.iter()
			.filter_map(|i| match i {
				Inline::Text(r) => Some((r.text.clone(), r.format)),
				_ => None,
			})
			.collect();
		assert_eq!(
			runs,
			[
				("a".to_owned(), Some(0)),
				("b".to_owned(), Some(1)),
				("c".to_owned(), Some(0))
			]
		);
	}

	#[test]
	fn qa_pages() {
		let ns = Ns::fixed("np", "urn:TI.Notepad");
		let part = |t: &str| {
			format!(
				"<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><leaf name=\"1word\">{t}\
				 </leaf></node></node></node></r2dtotree>"
			)
		};
		let mut w = Element::new("wdgt")
			.attr_with("xmlns:np", "urn:TI.Notepad")
			.child_with(ns.text_element("fmqatq", &part("Why?")))
			.child_with(ns.text_element("fmqata", &part("Because.")).attr_with("qah", "1"));
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		let notes = read(&w, &ns).unwrap();
		assert!(!notes.legacy);
		assert_eq!(notes.plain_text(), "Why?");
		assert_eq!(
			notes.answer.as_ref().map(|a| a.plain_text()).as_deref(),
			Some("Because.")
		);
		// Hide Answer (Q&A) flips `qah` only; the answer's text stays.
		assert!(notes.answer_hidden);
		apply(&mut w, &ns, NotesEdit::HideAnswer(false)).unwrap();
		let shown = read(&w, &ns).unwrap();
		assert!(!shown.answer_hidden && shown.answer.map(|a| a.plain_text()).as_deref() == Some("Because."));
		apply(&mut w, &ns, NotesEdit::HideAnswer(true)).unwrap();
		assert!(read(&w, &ns).unwrap().answer_hidden);
		let nested = NotesEdit::Answer(Box::new(NotesEdit::HideAnswer(true)));
		assert!(apply(&mut w, &ns, nested).is_err());
		apply(&mut w, &ns, NotesEdit::SetText("How?".into())).unwrap();
		let answer = NotesEdit::Answer(Box::new(NotesEdit::SetText("So.".into())));
		apply(&mut w, &ns, answer).unwrap();
		let back = read(&w, &ns).unwrap();
		assert_eq!(back.plain_text(), "How?");
		assert_eq!(back.answer.map(|a| a.plain_text()).as_deref(), Some("So."));
		assert!(ns.find(&w, "fmtxt").is_none());
		assert_eq!(ns.child(&w, "fmqata").and_then(|a| a.attr("qah")).as_deref(), Some("1"));
		let nested = NotesEdit::Answer(Box::new(NotesEdit::Answer(Box::new(NotesEdit::SetText(String::new())))));
		assert!(apply(&mut w, &ns, nested).is_err());
		let mut plain = widget(EMPTY);
		let ns = Ns::of(&plain, "urn:TI.Notepad").unwrap();
		assert!(read(&plain, &ns).unwrap().answer.is_none());
		let answer = NotesEdit::Answer(Box::new(NotesEdit::SetText("So.".into())));
		assert!(apply(&mut plain, &ns, answer).is_err());
	}

	#[test]
	fn format_ids_past_u32_max() {
		assert_eq!(new_format_id(&[]), None);
		assert_eq!(new_format_id(&[1, 3]), Some(4));
		assert_eq!(new_format_id(&[u32::MAX, 0, 1]), Some(2));
		// A foreign Q&A page whose bold entry is u32::MAX: Default moves the answer's italic to a free id.
		let entry = |i: u32, fst: u32| {
			format!(
				"<formatEntry entryIndex=\"{i}\" entryID=\"{i}\" entryRefCnt=\"2\" tc=\"1\" fc=\"268435199\" fs=\"11\" \
				 fst=\"{fst}\" cc=\"0\" fest=\"0\" feun=\"0\" fesub=\"0\" fesup=\"0\" fn0=\"TI-Nspire Sans\"></formatEntry>"
			)
		};
		let part = |entries: &str, id: u32| {
			format!(
				"<r2dtotree version=\"1\"><formatManager tableSize=\"2\" capacity=\"10\">{entries}</formatManager><node \
				 name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><leaf name=\"1word\" np=\"1\" id0=\"{id}\" \
				 pp0=\"1\">x</leaf></node></node></node></r2dtotree>"
			)
		};
		let ns = Ns::fixed("np", "urn:TI.Notepad");
		let mut w = Element::new("wdgt")
			.attr_with("xmlns:np", "urn:TI.Notepad")
			.child_with(ns.text_element("fmqatq", &part(&(entry(0, 0) + &entry(u32::MAX, 1)), u32::MAX)))
			.child_with(
				ns.text_element("fmqata", &part(&(entry(0, 0) + &entry(1, 2)), 1))
					.attr_with("qah", "0"),
			);
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		apply(&mut w, &ns, NotesEdit::Template(Template::Default)).unwrap();
		let n = read(&w, &ns).unwrap();
		let runs: Vec<(Option<u32>, bool, bool)> = n
			.paragraphs
			.iter()
			.flat_map(|p| &p.items)
			.filter_map(|i| match i {
				Inline::Text(r) => Some((r.format, n.format_of(r.format).bold, n.format_of(r.format).italic)),
				_ => None,
			})
			.collect();
		assert_eq!(runs, [(Some(u32::MAX), true, false), (Some(1), false, true)]);
	}

	#[test]
	fn templates() {
		// A Q&A page whose answer has its own table: italic as entry 1, the question's bold as entry 2.
		let entry = |i: u32, fst: u32| {
			format!(
				"<formatEntry entryIndex=\"{i}\" entryID=\"{i}\" entryRefCnt=\"2\" tc=\"1\" fc=\"268435199\" fs=\"11\" \
				 fst=\"{fst}\" cc=\"0\" fest=\"0\" feun=\"0\" fesub=\"0\" fesup=\"0\" fn0=\"TI-Nspire Sans\"></formatEntry>"
			)
		};
		let part = |entries: &str, runs: &str| {
			format!(
				"<r2dtotree version=\"1\"><formatManager tableSize=\"2\" capacity=\"10\">{entries}</formatManager><node \
				 name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\">{runs}</node></node></node></r2dtotree>"
			)
		};
		let run = |id: u32, t: &str| {
			format!(
				"<leaf name=\"1word\" np=\"1\" id0=\"{id}\" pp0=\"{}\">{t}</leaf>",
				t.len()
			)
		};
		let ns = Ns::fixed("np", "urn:TI.Notepad");
		let question = part(&(entry(0, 0) + &entry(1, 1)), &(run(0, "q ") + &run(1, "bold")));
		let answer = part(
			&(entry(0, 0) + &entry(1, 2) + &entry(2, 1)),
			&(run(1, "it") + &run(2, "b")),
		);
		let mut w = Element::new("wdgt")
			.attr_with("xmlns:np", "urn:TI.Notepad")
			.child_with(ns.text_element("mFlags", "1024"))
			.child_with(ns.text_element("fmqatq", &question))
			.child_with(ns.text_element("fmqata", &answer).attr_with("qah", "0"));
		let ns = Ns::of(&w, "urn:TI.Notepad").unwrap();
		assert_eq!(read(&w, &ns).unwrap().template, Template::Qa);
		// Default keeps the question's lines, then the answer's (ui-reference 12.13.1); bold is reused, italic added.
		apply(&mut w, &ns, NotesEdit::Template(Template::Default)).unwrap();
		let n = read(&w, &ns).unwrap();
		assert_eq!((n.template, n.answer.is_none()), (Template::Default, true));
		assert_eq!(n.plain_text(), "q bold\nitb");
		let styled: Vec<(String, bool, bool)> = n
			.paragraphs
			.iter()
			.flat_map(|p| &p.items)
			.filter_map(|i| match i {
				Inline::Text(r) => Some((r.text.clone(), n.format_of(r.format).bold, n.format_of(r.format).italic)),
				_ => None,
			})
			.collect();
		let want = [
			("q ", false, false),
			("bold", true, false),
			("it", false, true),
			("b", true, false),
		];
		assert_eq!(styled, want.map(|(t, b, i)| (t.to_owned(), b, i)));
		assert_eq!(n.formats.len(), 3);
		let names: Vec<String> = w.elements().map(|e| e.name.clone()).collect();
		assert_eq!(names, ["np:mFlags", "np:fmtxt"]);
		// Proof starts empty; its statements and reasons are edited apart.
		apply(&mut w, &ns, NotesEdit::Template(Template::Proof)).unwrap();
		let n = read(&w, &ns).unwrap();
		assert_eq!((n.template, n.plain_text().as_str()), (Template::Proof, ""));
		apply(&mut w, &ns, NotesEdit::SetText("s1".into())).unwrap();
		apply(
			&mut w,
			&ns,
			NotesEdit::Answer(Box::new(NotesEdit::SetText("r1".into()))),
		)
		.unwrap();
		let n = read(&w, &ns).unwrap();
		assert_eq!(n.plain_text(), "s1");
		assert_eq!(n.answer.map(|a| a.plain_text()).as_deref(), Some("r1"));
		assert!(ns.text(&w, "fmprfr").is_some_and(|t| t.contains(">r1<")));
		// Q&A starts empty with its answer shown; a template has no template of its own.
		apply(&mut w, &ns, NotesEdit::Template(Template::Qa)).unwrap();
		let names: Vec<String> = w.elements().map(|e| e.name.clone()).collect();
		assert_eq!(names, ["np:mFlags", "np:fmqatq", "np:fmqata"]);
		assert_eq!(ns.child(&w, "fmqata").and_then(|a| a.attr("qah")).as_deref(), Some("0"));
		let nested = NotesEdit::Answer(Box::new(NotesEdit::Template(Template::Default)));
		assert!(apply(&mut w, &ns, nested).is_err());
	}

	#[test]
	fn words_keep_their_spaces() {
		assert_eq!(words("  a  b c"), ["  ", "a  ", "b ", "c"]);
		assert!(words("").is_empty());
	}
}
