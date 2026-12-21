//! Program Editor (`TI.ProgramEditor`, spec section 7.4): a TI-Basic program or function being edited
//! (`pe:editor`, an r2dtotree in TI's `0mlstatement` layout) and its last stored definition
//! (`pe:laststoredexpr`, mirrored in the problem's `sym`).

use super::{check_text, notes::parse_inner, set_child_text};
use crate::sym::{self, VarKind, Variable};
use crate::xml::{Element, Node, Ns, escape};
use crate::{Error, invalid, structure};
use nspire_math::{BlockKind, LibraryAccess, MathNode};

/// A Program Editor page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
	/// Program or function name.
	pub name: String,
	/// `Prgm` or `Func`.
	pub kind: BlockKind,
	/// A function of one expression, `f(x)=x+1`: no `Func` … `EndFunc` around its one line.
	pub expression: bool,
	/// Library access (`pe:visibility`, absent outside libraries).
	pub access: Option<LibraryAccess>,
	/// Parameter list as typed, e.g. `a,b`.
	pub params: String,
	/// The body lines in the editor.
	pub body: Vec<String>,
	/// The last stored definition (`Define …`), when the program was ever stored.
	pub stored: Option<String>,
	/// The editor holds changes that were not stored (TI's Check Syntax & Store clears it).
	pub dirty: bool,
}

/// Changes to a Program Editor page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramEdit {
	/// Replaces the parameters and body in the editor; the page becomes dirty until [`ProgramEdit::Store`].
	SetBody {
		/// Parameter list, e.g. `a,b`.
		params: String,
		/// Body lines.
		body: Vec<String>,
	},
	/// Stores the editor's definition: `pe:laststoredexpr` and the problem variable; clears the dirty mark.
	/// Syntax checking belongs to the interpreter, before this edit.
	Store,
	/// Takes the stored definition into the editor (TI's Open): nothing is left to store.
	Load,
	/// Changes the library access (TI's Change Library Access); takes effect in `sym` at the next store.
	SetAccess(Option<LibraryAccess>),
	/// Renames the program in the editor; takes effect in `sym` at the next store.
	Rename(String),
}

fn visibility(access: Option<LibraryAccess>) -> &'static str {
	match access {
		Some(LibraryAccess::Public) => "LibPub ",
		Some(LibraryAccess::Private) => "LibPriv ",
		None => "",
	}
}

fn kind_word(kind: BlockKind) -> &'static str {
	match kind {
		BlockKind::Func => "Func",
		BlockKind::Prgm => "Prgm",
	}
}

/// r2dtotree text doubles backslashes (`lib\\fn`).
fn unescape_r2d(s: &str) -> String {
	let mut out = String::with_capacity(s.len());
	let mut chars = s.chars().peekable();
	while let Some(c) = chars.next() {
		out.push(c);
		if c == '\\' && chars.peek() == Some(&'\\') {
			chars.next();
		}
	}
	out
}

fn named(e: &Element, name: &str) -> bool {
	e.name == "node" && e.attr("name").as_deref() == Some(name)
}

fn find_node<'e>(e: &'e Element, pred: &dyn Fn(&Element) -> bool) -> Option<&'e Element> {
	if pred(e) {
		return Some(e);
	}
	e.elements().find_map(|c| find_node(c, pred))
}

/// The linear text of an editor row. TI's editor keeps exponents as `0power` templates; they read back as TI
/// writes them in linear text: `x^2`, `10^(−n)`. A string is a `0mline` template, whose text holds a quote as it is.
fn text_of(e: &Element) -> String {
	linear(e, false)
}

/// The text of a row; `raw` keeps the parentheses of every exponent template (`x^(2)`).
fn linear(e: &Element, raw: bool) -> String {
	let mut s = String::new();
	for c in &e.children {
		match c {
			Node::Element(p) if named(p, "0power") => {
				let exp = p
					.elements()
					.find(|r| named(r, "0el"))
					.map_or_else(String::new, |r| linear(r, raw));
				if !raw && simple_exponent(&exp) {
					s.push('^');
					s.push_str(&exp);
				} else {
					s.push_str(&format!("^({exp})"));
				}
			}
			Node::Element(m) if named(m, "0mline") => {
				let text: String = m.elements().map(|r| linear(r, raw)).collect();
				s.push_str(&format!("\"{}\"", text.replace('"', "\"\"")));
			}
			Node::Element(c) => s.push_str(&linear(c, raw)),
			Node::Text(t) => s.push_str(&unescape_r2d(&crate::xml::unescape(t))),
			Node::CData(t) => s.push_str(t),
		}
	}
	s
}

/// An exponent TI writes without parentheses: one name or unsigned number.
fn simple_exponent(exp: &str) -> bool {
	!exp.is_empty() && exp.chars().all(|c| c.is_alphanumeric() || c == '.' || c == '_')
}

/// One editor row for a line of text. A `^` outside strings becomes a `0power` template and a string a `0mline`
/// template, as TI's editor stores them. A caret in a text leaf is not an operator there. A quote in one is a
/// character of the text: TI's next store makes `""*a*""` of `"a"`.
fn row(line: &str) -> String {
	let chars: Vec<char> = line.chars().collect();
	let mut out = String::from("<node name=\"0el\">");
	let mut text = String::new();
	let mut i = 0;
	while i < chars.len() {
		let c = chars[i];
		if c == '"'
			&& let Some((string, next)) = string(&chars, i + 1)
		{
			out.push_str(&text_leaf(&text, ""));
			text.clear();
			out.push_str(&format!(
				"<node name=\"0mline\">&quot;<node name=\"0el\">{}</node>&quot;</node>",
				text_leaf(&string, "")
			));
			i = next;
			continue;
		}
		if c == '^'
			&& let Some((exp, next)) = exponent(&chars, i + 1)
		{
			out.push_str(&text_leaf(&text, ""));
			text.clear();
			out.push_str(&format!("<node name=\"0power\">^({})</node>", row(&exp)));
			i = next;
			continue;
		}
		text.push(c);
		i += 1;
	}
	out.push_str(&text_leaf(&text, ""));
	out.push_str("</node>");
	out
}

/// The text of a string from after its opening quote at `start`, and the index after its closing quote; `""` is a
/// quote in the text. None without a closing quote.
fn string(chars: &[char], start: usize) -> Option<(String, usize)> {
	let mut text = String::new();
	let mut i = start;
	loop {
		match (chars.get(i)?, chars.get(i + 1)) {
			('"', Some('"')) => i += 1,
			('"', _) => return Some((text, i + 1)),
			_ => {}
		}
		text.push(chars[i]);
		i += 1;
	}
}

/// The exponent after a `^` at `start`: a parenthesised group (without its parentheses) or a signed name or
/// number; the index after it.
fn exponent(chars: &[char], start: usize) -> Option<(String, usize)> {
	if chars.get(start) == Some(&'(') {
		let mut depth = 0;
		for (k, &c) in chars.iter().enumerate().skip(start) {
			match c {
				'(' => depth += 1,
				')' => {
					depth -= 1;
					if depth == 0 {
						return Some((chars[start + 1..k].iter().collect(), k + 1));
					}
				}
				_ => {}
			}
		}
		return None;
	}
	let mut j = start;
	if matches!(chars.get(j), Some('-' | '\u{2212}')) {
		j += 1;
	}
	let body = j;
	while chars
		.get(j)
		.is_some_and(|c| c.is_alphanumeric() || *c == '.' || *c == '_')
	{
		j += 1;
	}
	(j > body).then(|| (chars[start..j].iter().collect(), j))
}

/// A line as the text of its editor row, template punctuation included (`x^2` → `x^(2)`).
fn raw_line(line: &str) -> String {
	parse_inner(&row(line), "row").map_or_else(|_| line.to_owned(), |d| linear(&d.root, true))
}

fn text_leaf(text: &str, attrs: &str) -> String {
	let t = escape(&text.replace('\\', "\\\\")).into_owned();
	if t.is_empty() {
		format!("<leaf name=\"0text\"{attrs}/>")
	} else {
		format!("<leaf name=\"0text\"{attrs}>{t}</leaf>")
	}
}

/// (params, body, whether it is one expression) from the editor tree.
fn from_editor(editor: &str) -> Option<(String, Vec<String>, bool)> {
	let doc = parse_inner(editor, "pe:editor").ok()?;
	let statement = find_node(&doc.root, &|e| named(e, "0mlstatement"))?;
	let mut rows = statement.elements().filter(|e| named(e, "0el"));
	let header = text_of(rows.next()?);
	let params = header
		.split_once('(')
		.and_then(|(_, r)| r.rsplit_once(')'))
		.map(|(p, _)| p.to_owned())?;
	Some(
		match find_node(statement, &|e| named(e, "0prgm") || named(e, "0func")) {
			Some(block) => {
				let body = block.elements().filter(|e| named(e, "0el")).map(text_of).collect();
				(params, body, false)
			}
			None => (params, vec![text_of(rows.next()?)], true),
		},
	)
}

/// The same from a stored definition `Define name(params)=\nPrgm\r:…\r:EndPrgm`.
fn from_stored(stored: &str) -> Option<(String, Vec<String>, bool)> {
	let (header, block) = stored.split_once('=')?;
	let params = header
		.split_once('(')
		.and_then(|(_, r)| r.rsplit_once(')'))
		.map(|(p, _)| p.to_owned())?;
	let block = block.trim_start_matches(['\n', '\r']);
	match nspire_math::parse(block) {
		Ok(MathNode::Block { lines, .. }) => Some((params, lines, false)),
		Ok(_) => Some((params, vec![block.to_owned()], true)),
		_ => None,
	}
}

pub(crate) fn read(w: &Element, ns: &Ns) -> Result<Program, Error> {
	let data = ns
		.child(w, "data")
		.ok_or_else(|| structure("Program Editor without pe:data"))?;
	let text = |k: &str| ns.text(data, k);
	let kind = match text("type").as_deref().map(str::trim) {
		Some(t) if t.eq_ignore_ascii_case("func") => BlockKind::Func,
		_ => BlockKind::Prgm,
	};
	let access = match text("visibility").as_deref().map(str::trim) {
		Some("LibPub") => Some(LibraryAccess::Public),
		Some("LibPriv") => Some(LibraryAccess::Private),
		_ => None,
	};
	let stored = text("laststoredexpr").filter(|s| !s.is_empty());
	let (params, body, expression) = text("editor")
		.as_deref()
		.and_then(from_editor)
		.or_else(|| stored.as_deref().and_then(from_stored))
		.unwrap_or_default();
	Ok(Program {
		name: text("name").unwrap_or_default(),
		kind,
		expression: expression && kind == BlockKind::Func,
		access,
		params,
		body,
		stored,
		dirty: text("dirty").is_some_and(|d| d.trim() != "0"),
	})
}

/// The editor tree in TI's layout: the read-only `Define … name(params)=` header, then one row per body line.
fn editor_tree(p: &Program) -> String {
	let leaf = text_leaf;
	let hidden = leaf("", " hide=\"1\"");
	let mut lines: String = p.body.iter().map(|l| row(l)).collect();
	if lines.is_empty() {
		lines = format!("<node name=\"0el\">{}</node>", leaf("", ""));
	}
	if !p.expression {
		let block = match p.kind {
			BlockKind::Func => "0func",
			BlockKind::Prgm => "0prgm",
		};
		lines =
			format!("<node name=\"0el\">{hidden}<node name=\"{block}\" readonly=\"1\">{lines}</node>{hidden}</node>");
	}
	format!(
		"<r2dtotree><node name=\"0el\">{hidden}<node name=\"0mlstatement\"><node name=\"0el\">{}<leaf name=\"0paren\" \
		 readonly=\"1\" data=\"0\">(</leaf>{}<leaf name=\"0paren\" readonly=\"1\" data=\"2147483648\">)</leaf>{}</node>\\:\
		 {lines}</node>{hidden}</node></r2dtotree>",
		leaf(&format!("Define {}{}", visibility(p.access), p.name), " readonly=\"1\""),
		leaf(&p.params, ""),
		leaf("=", " readonly=\"1\""),
	)
}

impl Program {
	/// The variable's value: what follows `Define name(…)=`, the block or the one expression.
	pub fn value(&self) -> String {
		self.value_of(&self.body)
	}

	fn value_of(&self, body: &[String]) -> String {
		match body {
			[line] if self.expression => line.clone(),
			_ => sym::block_value(self.kind, body),
		}
	}
}

fn check_program(name: &str, params: &str, body: &[String]) -> Result<(), Error> {
	if !sym::valid_name(name) {
		return Err(invalid(format!("{name:?} is not a valid program name")));
	}
	for t in std::iter::once(params).chain(body.iter().map(String::as_str)) {
		check_text(t)?;
		if t.contains(['\r', '\n']) {
			return Err(invalid("a program line cannot hold a line break"));
		}
	}
	Ok(())
}

pub(crate) fn new_widget(w: Element, ns: &Ns, name: &str, kind: BlockKind) -> Result<Element, Error> {
	check_program(name, "", &[])?;
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let program = Program {
		name: name.to_owned(),
		kind,
		expression: false,
		access: None,
		params: String::new(),
		body: Vec::new(),
		stored: None,
		dirty: true,
	};
	let data = Element::new(&ns.name("data"))
		.child_with(t("dirty", "1"))
		.child_with(t("name", name))
		.child_with(t("type", kind_word(kind)))
		.child_with(t("laststoredexpr", ""))
		.child_with(t("editor", &editor_tree(&program)));
	Ok(w.child_with(data)
		.child_with(t("mFlags", "1024"))
		.child_with(t("value", "6")))
}

/// Applies an edit; `widget` is the path from the problem's root to the pane (the store writes `sym` too).
pub(crate) fn apply(root: &mut Element, widget: [usize; 2], ns: &Ns, edit: ProgramEdit) -> Result<(), Error> {
	let w = root.element(&widget).ok_or_else(|| structure("Program Editor pane"))?;
	let mut p = read(w, ns)?;
	let previous = |name: &str| sym::read(root).into_iter().find(|v| sym::same_name(&v.name, name));
	let (mut store, mut load) = (false, false);
	match edit {
		ProgramEdit::SetBody { params, body } => {
			p.params = params;
			p.body = body;
			// More than one line needs a block.
			p.expression &= p.body.len() == 1;
		}
		ProgramEdit::Store => {
			if previous(&p.name).is_some_and(|v| v.is_locked()) {
				return Err(invalid(format!("{} is locked", p.name)));
			}
			store = true;
		}
		ProgramEdit::Load => {
			let v = previous(&p.name).ok_or_else(|| invalid(format!("{} is not stored", p.name)))?;
			load = true;
			(p.body, p.expression) = match (v.body_lines(), v.kind) {
				(Some(lines), _) => (lines, false),
				(None, VarKind::Function) => (vec![v.value.clone()], true),
				_ => return Err(invalid(format!("{} is no program", p.name))),
			};
			p.access = v.access();
			p.kind = if v.kind == VarKind::Function {
				BlockKind::Func
			} else {
				BlockKind::Prgm
			};
			p.name = v.name;
			p.params = v.params.unwrap_or_default();
		}
		ProgramEdit::SetAccess(a) => p.access = a,
		ProgramEdit::Rename(n) => p.name = n,
	}
	check_program(&p.name, &p.params, &p.body)?;
	if store {
		let flags = previous(&p.name).map_or(0, |v| v.flags);
		let var = Variable {
			name: p.name.clone(),
			kind: if p.kind == BlockKind::Func {
				VarKind::Function
			} else {
				VarKind::Program
			},
			value: p.value(),
			params: Some(p.params.clone()),
			flags: sym::with_access(flags, p.access),
		};
		sym::set(root, &var)?;
	}
	let stored = store || load;
	let w = root
		.element_mut(&widget)
		.ok_or_else(|| structure("Program Editor pane"))?;
	let (di, _) = ns
		.find(w, "data")
		.ok_or_else(|| structure("Program Editor without pe:data"))?;
	let Some(data) = w.children[di].as_element_mut() else {
		unreachable!("found as element")
	};
	let set = |data: &mut Element, k: &str, v: &str, after: &[&str]| set_child_text(data, ns, k, v, after);
	set(data, "dirty", if stored { "0" } else { "1" }, &[]);
	// TI writes no pe:visibility for a program outside libraries; an empty one makes it rename the program.
	match p.access {
		Some(a) => set(data, "visibility", visibility(Some(a)), &["dirty"]),
		None => {
			if let Some((i, _)) = ns.find(data, "visibility") {
				data.children.remove(i);
			}
		}
	}
	set(data, "name", &p.name, &["dirty", "visibility"]);
	set(data, "type", kind_word(p.kind), &["name"]);
	if stored {
		// TI keeps the editor's own text here (`i^(2)`), the normal form in `sym` (`i^2`), and takes the editor
		// for the stored program only while this text matches it (oracle, 6.3).
		let raw: Vec<String> = p.body.iter().map(|l| raw_line(l)).collect();
		let stored = format!(
			"Define {}{}({})=\n{}",
			visibility(p.access),
			p.name,
			p.params,
			p.value_of(&raw)
		);
		set(data, "laststoredexpr", &stored, &["type"]);
	}
	// Keep TI's own editor tree (format runs, caret) while it still says the same thing.
	let current = ns.text(data, "editor").unwrap_or_default();
	let header = format!(">Define {}{}<", visibility(p.access), p.name);
	let same =
		current.contains(&header) && from_editor(&current) == Some((p.params.clone(), p.body.clone(), p.expression));
	if !same {
		set(data, "editor", &editor_tree(&p), &["laststoredexpr", "type"]);
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::xml::parse;

	fn tree(body: &[String]) -> String {
		editor_tree(&Program {
			name: "p".into(),
			kind: BlockKind::Prgm,
			expression: false,
			access: None,
			params: String::new(),
			body: body.to_vec(),
			stored: None,
			dirty: true,
		})
	}

	#[test]
	fn exponents_are_templates() {
		let lines: Vec<String> = [
			"Disp i^2",
			"Disp 10^(−n)*2",
			"Disp \"a^b\"",
			"x^",
			"a^-2",
			"f(x^(y^2))",
			"(a)^((b))",
		]
		.map(String::from)
		.to_vec();
		let xml = tree(&lines);
		assert_eq!(xml.matches("0power").count(), 6);
		let (_, body, _) = from_editor(&xml).unwrap();
		assert_eq!(
			body,
			[
				"Disp i^2",
				"Disp 10^(−n)*2",
				"Disp \"a^b\"",
				"x^",
				"a^(-2)",
				"f(x^(y^2))",
				"(a)^((b))"
			]
		);
		// Stable once normalised.
		assert_eq!(from_editor(&tree(&body)).unwrap().1, body);
	}

	/// The tree TI 6.3 wrote for a string with a quote in it, formatting left out (oracle).
	#[test]
	fn strings_are_templates() {
		let ti = r#"<node name="0el"><leaf name="0text">Disp </leaf><node name="0mline">&quot;<node name="0el"><leaf name="0text">hi there&quot;,a=2</leaf></node>&quot;</node><leaf name="0text"/></node>"#;
		assert_eq!(row(r#"Disp "hi there"",a=2""#), ti);
		assert_eq!(raw_line(r#"Disp "hi there"",a=2""#), r#"Disp "hi there"",a=2""#);
		let lines = [
			r#"Disp "k=",x,"a^b""#,
			r#"s:="":t:="""""#,
			r#"If s="lib\f(1)":x^2→y"#,
			r#"Disp "not closed"#,
		]
		.map(String::from);
		let xml = tree(&lines);
		assert_eq!(xml.matches("0mline").count(), 5);
		assert_eq!(from_editor(&xml).unwrap().1, lines);
	}

	/// The forms TI 6.3 wrote for a program typed as `Disp i^2+1` and stored (oracle).
	#[test]
	fn store_matches_ti() {
		let ns = Ns::fixed("pe", "urn:TI.ProgramEditor");
		let w = new_widget(
			Element::new("wdgt").attr_with("xmlns:pe", "urn:TI.ProgramEditor"),
			&ns,
			"pw",
			BlockKind::Prgm,
		)
		.unwrap();
		let mut root = parse("<prob><sym></sym><card></card></prob>").unwrap().root;
		root.children[1]
			.as_element_mut()
			.unwrap()
			.children
			.push(Node::Element(w));
		let body = vec!["Disp i^2+1".to_owned()];
		let set = ProgramEdit::SetBody {
			params: String::new(),
			body,
		};
		apply(&mut root, [1, 0], &ns, set).unwrap();
		apply(&mut root, [1, 0], &ns, ProgramEdit::Store).unwrap();
		let xml = root.to_xml();
		assert!(xml.contains(
			"<sym><e t=\"7\" f=\"0\" c=\"0\"><n>pw</n><p></p><v>Prgm&#13;:Disp i^2+1&#13;:EndPrgm</v></e></sym>"
		));
		assert!(xml.contains(
			"<pe:data><pe:dirty>0</pe:dirty><pe:name>pw</pe:name><pe:type>Prgm</pe:type><pe:laststoredexpr>Define \
			 pw()=\nPrgm&#13;:Disp i^(2)+1&#13;:EndPrgm</pe:laststoredexpr><pe:editor>"
		));
		assert!(xml.contains("Disp i&lt;/leaf&gt;&lt;node name=&quot;0power&quot;&gt;^("));
	}

	#[test]
	fn edit_and_store() {
		let ns = Ns::fixed("pe", "urn:TI.ProgramEditor");
		let w = new_widget(
			Element::new("wdgt").attr_with("xmlns:pe", "urn:TI.ProgramEditor"),
			&ns,
			"greet",
			BlockKind::Prgm,
		)
		.unwrap();
		let mut root = parse("<prob><sym></sym><card></card></prob>").unwrap().root;
		root.children[1]
			.as_element_mut()
			.unwrap()
			.children
			.push(crate::xml::Node::Element(w));
		let at = [1, 0];
		let body = vec!["Disp \"hi\"&n".to_owned(), "lib\\f(1)".to_owned()];
		apply(
			&mut root,
			at,
			&ns,
			ProgramEdit::SetBody {
				params: "n".into(),
				body: body.clone(),
			},
		)
		.unwrap();
		let p = read(root.element(&at).unwrap(), &ns).unwrap();
		assert_eq!(
			(p.params.as_str(), &p.body, p.dirty, p.stored.is_none()),
			("n", &body, true, true)
		);
		assert!(sym::read(&root).is_empty());
		// TI writes no visibility element outside libraries (oracle, 6.3).
		assert!(!root.to_xml().contains("visibility"));
		apply(&mut root, at, &ns, ProgramEdit::SetAccess(Some(LibraryAccess::Public))).unwrap();
		assert!(
			root.to_xml()
				.contains("<pe:dirty>1</pe:dirty><pe:visibility>LibPub </pe:visibility><pe:name>greet</pe:name>")
		);
		apply(&mut root, at, &ns, ProgramEdit::Store).unwrap();
		let p = read(root.element(&at).unwrap(), &ns).unwrap();
		assert!(!p.dirty);
		assert_eq!(
			p.stored.as_deref(),
			Some("Define LibPub greet(n)=\nPrgm\r:Disp \"hi\"&n\r:lib\\f(1)\r:EndPrgm")
		);
		let v = &sym::read(&root)[0];
		assert_eq!(
			(v.kind, v.flags, v.params.as_deref()),
			(VarKind::Program, sym::FLAG_LIB_PUBLIC, Some("n"))
		);
		assert_eq!(v.body_lines().unwrap(), body);
		assert!(root.to_xml().contains("lib\\\\f(1)"));
		assert!(apply(&mut root, at, &ns, ProgramEdit::Rename("1x".into())).is_err());
		assert_eq!(
			from_stored(p.stored.as_deref().unwrap()).unwrap(),
			("n".into(), body, false)
		);
		apply(&mut root, at, &ns, ProgramEdit::SetAccess(None)).unwrap();
		assert!(!root.to_xml().contains("visibility"));
		assert_eq!(read(root.element(&at).unwrap(), &ns).unwrap().access, None);
	}
}
