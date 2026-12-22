//! Problem variables (`sym`, spec section 6.2) and the library index (MyLib documents, design §1.1).

use crate::document::Document;
use crate::xml::{Element, Node};
use crate::{Error, invalid};
use nspire_math::{BlockKind, LibraryAccess, MathNode, ParseError};
use std::path::{Path, PathBuf};

/// `f` bit of a library-public definition (`Define LibPub`).
pub const FLAG_LIB_PUBLIC: u32 = 0x1_0000;
/// `f` bits of a library-private definition (`Define LibPriv`).
pub const FLAG_LIB_PRIVATE: u32 = 0x3_0000;
/// `f` bit of internal variables TI hides (Question answers) **\[inferred\]**.
pub const FLAG_HIDDEN: u32 = 0x100;
/// `f` bit of Vernier DataQuest run lists **\[inferred\]**.
pub const FLAG_DATAQUEST: u32 = 0x4_0000;
/// `f` bit of a locked variable (`Lock`) **\[inferred\]** from the protected data lists of TI's Periodic Table.
pub const FLAG_LOCKED: u32 = 0x2;

/// The type of a variable (`t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VarKind {
	/// 1: `{1,2,3}`.
	List,
	/// 2: `[[1,2][3,4]]`.
	Matrix,
	/// 3: a number: an integer, a decimal or a fraction of integers.
	Number,
	/// 4: any other expression (`√(2)`, `x+1`, `5.*_m`).
	Expression,
	/// 5: a string, quotes included.
	String,
	/// 6: a TI-Basic function.
	Function,
	/// 7: a TI-Basic program.
	Program,
	/// Any other type number.
	Other(u32),
}

/// The kind of a cell's value.
pub(crate) fn kind_of(value: &str) -> VarKind {
	let number = |s: &str| {
		let s = s.trim().replace('\u{2212}', "-").replace('\u{F000}', "e");
		s.parse::<f64>().is_ok_and(f64::is_finite)
	};
	match value {
		v if v.starts_with('"') => VarKind::String,
		v if v.split('/').count() <= 2 && v.split('/').all(number) => VarKind::Number,
		_ => VarKind::Expression,
	}
}

impl VarKind {
	/// The `t` number.
	pub fn code(self) -> u32 {
		match self {
			VarKind::List => 1,
			VarKind::Matrix => 2,
			VarKind::Number => 3,
			VarKind::Expression => 4,
			VarKind::String => 5,
			VarKind::Function => 6,
			VarKind::Program => 7,
			VarKind::Other(n) => n,
		}
	}

	/// The kind for a `t` number.
	pub fn from_code(n: u32) -> VarKind {
		match n {
			1 => VarKind::List,
			2 => VarKind::Matrix,
			3 => VarKind::Number,
			4 => VarKind::Expression,
			5 => VarKind::String,
			6 => VarKind::Function,
			7 => VarKind::Program,
			n => VarKind::Other(n),
		}
	}
}

/// A stored variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
	/// Name as written (TI compares names without case).
	pub name: String,
	/// Type.
	pub kind: VarKind,
	/// Value as TI linear text, decoded (program lines separated by CR + `:`).
	pub value: String,
	/// Parameter list of functions and programs (`a,b`; empty for none).
	pub params: Option<String>,
	/// Flag bits (`FLAG_*`).
	pub flags: u32,
}

impl Variable {
	/// A plain variable.
	pub fn new(name: &str, kind: VarKind, value: &str) -> Variable {
		Variable {
			name: name.to_owned(),
			kind,
			value: value.to_owned(),
			params: matches!(kind, VarKind::Function | VarKind::Program).then(String::new),
			flags: 0,
		}
	}

	/// The parameter names of a function or program.
	pub fn param_names(&self) -> Vec<String> {
		self.params
			.as_deref()
			.unwrap_or("")
			.split(',')
			.map(str::trim)
			.filter(|s| !s.is_empty())
			.map(str::to_owned)
			.collect()
	}

	/// The value as an expression tree (a [`MathNode::Block`] for functions and programs).
	///
	/// # Errors
	/// The parser's error for text it does not understand.
	pub fn expr(&self) -> Result<MathNode, ParseError> {
		nspire_math::parse(&self.value)
	}

	/// Library access from the flags.
	pub fn access(&self) -> Option<LibraryAccess> {
		match self.flags & FLAG_LIB_PRIVATE {
			FLAG_LIB_PRIVATE => Some(LibraryAccess::Private),
			FLAG_LIB_PUBLIC => Some(LibraryAccess::Public),
			_ => None,
		}
	}

	/// Whether the variable is locked.
	pub fn is_locked(&self) -> bool {
		self.flags & FLAG_LOCKED != 0
	}

	/// Whether TI hides the variable from the Variables menu.
	pub fn is_hidden(&self) -> bool {
		self.flags & FLAG_HIDDEN != 0
	}

	/// The statements of a function or program body (between `Func`/`Prgm` and the closing word).
	pub fn body_lines(&self) -> Option<Vec<String>> {
		match self.expr() {
			Ok(MathNode::Block { lines, .. }) => Some(lines),
			_ => None,
		}
	}
}

/// The flag bits for a library access, keeping the other bits of `flags`.
pub fn with_access(flags: u32, access: Option<LibraryAccess>) -> u32 {
	(flags & !FLAG_LIB_PRIVATE)
		| match access {
			Some(LibraryAccess::Public) => FLAG_LIB_PUBLIC,
			Some(LibraryAccess::Private) => FLAG_LIB_PRIVATE,
			None => 0,
		}
}

/// A function or program value: `Func\r:…\r:EndFunc` (spec section 6.2).
pub fn block_value(kind: BlockKind, lines: &[String]) -> String {
	let (open, close) = match kind {
		BlockKind::Func => ("Func", "EndFunc"),
		BlockKind::Prgm => ("Prgm", "EndPrgm"),
	};
	let mut v = String::from(open);
	for l in lines {
		v.push_str("\r:");
		v.push_str(&nspire_math::ti_spelling(l));
	}
	v.push_str("\r:");
	v.push_str(close);
	v
}

pub use nspire_math::same_name;

/// TI's full-precision form: 14 significant digits, `−` for minus, a trailing `.` on whole numbers, `ᴇ` beyond.
pub fn full_number(x: f64) -> String {
	if x == 0.0 {
		return "0.".to_owned();
	}
	let sign = if x < 0.0 { "\u{2212}" } else { "" };
	let s = format!("{:.13e}", x.abs());
	let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
	let exp: i32 = exp.parse().unwrap_or(0);
	let digits = mantissa.replace('.', "");
	let digits = digits.trim_end_matches('0');
	let body = match usize::try_from(exp) {
		Ok(e) if e < 14 => {
			let int: String = digits.chars().chain(std::iter::repeat('0')).take(e + 1).collect();
			format!("{int}.{}", digits.get(e + 1..).unwrap_or(""))
		}
		Err(_) if exp > -5 => format!("0.{}{digits}", "0".repeat((-exp - 1) as usize)),
		_ => format!("{}.{}\u{F000}{exp}", &digits[..1], &digits[1..]).replace('-', "\u{2212}"),
	};
	format!("{sign}{body}")
}

/// Whether TI accepts `name` as a variable name: a letter first, then letters, digits or `_`, at most 16
/// characters, optionally a `.` and a second part of at most 15 (`stat.RegEqn`, SS p. 110). TI's own letters
/// x̄, ȳ, F and p̂ (Private Use Area) count as letters: the statistics commands store `stat.x̄` and the like.
pub fn valid_name(name: &str) -> bool {
	let letter =
		|c: char| c.is_alphabetic() || c == '_' || matches!(c, '\u{F003}' | '\u{F004}' | '\u{F021}' | '\u{F044}');
	let part = |s: &str, max: usize| {
		let n = s.chars().count();
		n > 0 && n <= max && s.starts_with(letter) && s.chars().all(|c| letter(c) || c.is_alphanumeric())
	};
	match name.split_once('.') {
		Some((a, b)) => part(a, 16) && part(b, 15),
		None => part(name, 16),
	}
}

/// Whether a new variable, function or program may have this name: [`valid_name`], and none of TI's own names. A
/// document may hold one with such a name all the same.
pub fn free_name(name: &str) -> bool {
	valid_name(name) && nspire_math::reserved(name).is_none()
}

fn sym_of(root: &Element) -> Option<(usize, &Element)> {
	root.indexed_elements().find(|(_, e)| e.local_name() == "sym")
}

fn field(e: &Element, local: &str) -> Option<String> {
	e.elements().find(|c| c.local_name() == local).map(Element::text)
}

fn read_entry(e: &Element) -> Option<Variable> {
	if e.local_name() != "e" {
		return None;
	}
	let num = |k: &str| e.attr(k).and_then(|v| v.trim().parse::<u32>().ok());
	Some(Variable {
		name: field(e, "n")?,
		kind: VarKind::from_code(num("t").unwrap_or(0)),
		value: field(e, "v").unwrap_or_default(),
		params: field(e, "p"),
		flags: num("f").unwrap_or(0),
	})
}

/// The variables of a `prob` element in file order.
pub(crate) fn read(root: &Element) -> Vec<Variable> {
	sym_of(root)
		.map(|(_, s)| s.elements().filter_map(read_entry).collect())
		.unwrap_or_default()
}

/// The `e` elements of the variables that `wanted` picks.
pub(crate) fn entries(root: &Element, wanted: impl Fn(&Variable) -> bool) -> Vec<Element> {
	let of = |(_, s): (usize, &Element)| {
		let picked = s.elements().filter(|e| read_entry(e).is_some_and(|v| wanted(&v)));
		picked.cloned().collect()
	};
	sym_of(root).map(of).unwrap_or_default()
}

/// Adds the variables `entries`, which come with a page. As in TI's software, one that the problem has with another
/// value refuses them all, except a hidden one.
pub(crate) fn bring(root: &mut Element, entries: Vec<Element>) -> Result<(), Error> {
	let held = read(root);
	for e in entries {
		let Some(v) = read_entry(&e) else { continue };
		match held.iter().find(|h| same_name(&h.name, &v.name)) {
			Some(_) if v.is_hidden() => {}
			Some(h) if h.kind == v.kind && h.value == v.value && h.params == v.params => {}
			Some(_) => return Err(Error::NameTaken(v.name)),
			None => {
				let i = sym_of(root).map(|(i, _)| i).unwrap_or_else(|| {
					root.children.insert(0, Node::Element(Element::new("sym")));
					0
				});
				if let Some(Node::Element(sym)) = root.children.get_mut(i) {
					sym.self_closing = false;
					sym.children.push(Node::Element(e));
				}
			}
		}
	}
	Ok(())
}

pub(crate) fn names_in_entry(e: &Element) -> Option<String> {
	read_entry(e).map(|v| v.name)
}

pub(crate) fn names_in(sym: &Element) -> Vec<String> {
	sym.elements().filter_map(names_in_entry).collect()
}

/// Stores `var` in a `prob` element: replaces the entry with the same name (keeping attributes and children it
/// does not know) or appends a new one; creates `sym` when missing.
pub(crate) fn set(root: &mut Element, var: &Variable) -> Result<(), Error> {
	if !valid_name(&var.name) {
		return Err(invalid(format!("{:?} is not a valid variable name", var.name)));
	}
	if let Some(c) = [&var.value, var.params.as_deref().unwrap_or("")]
		.iter()
		.flat_map(|s| s.chars())
		.find(|&c| !crate::xml::is_xml_char(c))
	{
		return Err(invalid(format!("character U+{:04X} cannot be stored", u32::from(c))));
	}
	let si = match sym_of(root) {
		Some((i, _)) => i,
		None => {
			root.children.insert(0, Node::Element(Element::new("sym")));
			0
		}
	};
	let Some(Node::Element(sym)) = root.children.get_mut(si) else {
		unreachable!("sym was just found")
	};
	let existing = sym.children.iter().position(|c| {
		c.as_element()
			.and_then(names_in_entry)
			.is_some_and(|n| same_name(&n, &var.name))
	});
	if existing.is_none() && !free_name(&var.name) {
		return Err(invalid(format!("{:?} is a name of TI's own", var.name)));
	}
	let mut e = match existing.and_then(|i| sym.children[i].as_element()) {
		Some(e) => e.clone(),
		None => Element::new("e")
			.attr_with("t", "")
			.attr_with("f", "")
			.attr_with("c", "0")
			.child_with(Element::new("n"))
			.child_with(Element::new("v")),
	};
	e.set_attr("t", &var.kind.code().to_string());
	e.set_attr("f", &var.flags.to_string());
	set_field(&mut e, "n", Some(&var.name), None);
	set_field(&mut e, "p", var.params.as_deref(), Some("n"));
	set_field(&mut e, "v", Some(&var.value), Some("p"));
	match existing {
		Some(i) => sym.children[i] = Node::Element(e),
		None => {
			sym.self_closing = false;
			sym.children.push(Node::Element(e));
		}
	}
	Ok(())
}

/// The `x` field of a variable ([`set_extra`]).
pub(crate) fn extra(root: &Element, name: &str) -> Option<String> {
	let (_, sym) = sym_of(root)?;
	let named = |e: &&Element| names_in_entry(e).is_some_and(|n| same_name(&n, name));
	let e = sym.elements().find(named)?;
	e.elements().find(|c| c.local_name() == "x").map(Element::text)
}

/// Sets the `x` field of a variable: the settings TI keeps beside a sequence or a differential equation.
pub(crate) fn set_extra(root: &mut Element, name: &str, text: &str) {
	let entries = root
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.filter(|e| e.local_name() == "sym")
		.flat_map(|s| s.children.iter_mut().filter_map(Node::as_element_mut));
	for e in entries {
		if names_in_entry(e).is_some_and(|n| same_name(&n, name)) {
			set_field(e, "x", Some(text), Some("v"));
		}
	}
}

/// Sets, creates (after `after`, else after `n`, else first) or with `None` removes child `local` of `e`.
fn set_field(e: &mut Element, local: &str, text: Option<&str>, after: Option<&str>) {
	let at = e
		.children
		.iter()
		.position(|c| c.as_element().is_some_and(|c| c.local_name() == local));
	match (at, text) {
		(Some(i), Some(t)) => {
			if let Some(Node::Element(c)) = e.children.get_mut(i)
				&& c.text() != t
			{
				c.set_text(t);
			}
		}
		(Some(i), None) => {
			e.children.remove(i);
		}
		(None, Some(t)) => {
			let pos = [after, Some("n")]
				.into_iter()
				.flatten()
				.find_map(|a| {
					e.children
						.iter()
						.position(|c| c.as_element().is_some_and(|c| c.local_name() == a))
				})
				.map_or(0, |i| i + 1);
			e.children.insert(pos, Node::Element(Element::with_text(local, t)));
		}
		(None, None) => {}
	}
}

/// Removes a variable by name; `false` when there is none.
pub(crate) fn remove(root: &mut Element, name: &str) -> bool {
	let Some((si, _)) = sym_of(root) else { return false };
	let Some(Node::Element(sym)) = root.children.get_mut(si) else {
		return false;
	};
	match sym.children.iter().position(|c| {
		c.as_element()
			.and_then(names_in_entry)
			.is_some_and(|n| same_name(&n, name))
	}) {
		Some(i) => {
			sym.children.remove(i);
			true
		}
		None => false,
	}
}

/// A library object: a `LibPub`/`LibPriv` definition in problem 1 of a MyLib document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryObject {
	/// Library (document) name, e.g. `linalgcas`.
	pub library: String,
	/// Object name.
	pub name: String,
	/// Function, program or data.
	pub kind: VarKind,
	/// Public (Catalog) or private.
	pub access: LibraryAccess,
	/// Parameter list of functions and programs.
	pub params: Option<String>,
	/// The first comment line of a function or program (TI shows it as Catalog help), without `©`.
	pub help: Option<String>,
	/// The full variable.
	pub variable: Variable,
}

impl LibraryObject {
	/// How code refers to it: `library\name`.
	pub fn qualified_name(&self) -> String {
		format!("{}\\{}", self.library, self.name)
	}
}

/// The library objects a document offers under `library` (its file name): problem 1's library definitions.
pub fn library_objects(doc: &Document, library: &str) -> Vec<LibraryObject> {
	problem_objects(doc, 0, library)
}

/// The library definitions of problem `index` (0-based), under `library`.
pub fn problem_objects(doc: &Document, index: usize, library: &str) -> Vec<LibraryObject> {
	let Ok(problem) = doc.problem(index) else {
		return Vec::new();
	};
	problem
		.variables()
		.into_iter()
		.filter_map(|v| {
			let access = v.access()?;
			let help = v
				.body_lines()
				.and_then(|lines| lines.into_iter().map(|l| l.trim().to_owned()).find(|l| !l.is_empty()))
				.and_then(|l| l.strip_prefix('©').map(|h| h.trim().to_owned()));
			Some(LibraryObject {
				library: library.to_owned(),
				name: v.name.clone(),
				kind: v.kind,
				access,
				params: v.params.clone(),
				help,
				variable: v,
			})
		})
		.collect()
}

/// Every library object in a MyLib folder (its top-level `.tns` documents), as TI's Refresh Libraries builds it.
#[derive(Debug, Clone, Default)]
pub struct LibraryIndex {
	/// Objects, ordered by library then file order.
	pub objects: Vec<LibraryObject>,
	/// Documents that could not be read, with the reason.
	pub errors: Vec<(PathBuf, String)>,
}

impl LibraryIndex {
	/// Scans a folder. Library names longer than 16 characters are skipped as TI does (SS p. 426).
	pub fn scan(dir: &Path) -> LibraryIndex {
		let mut index = LibraryIndex::default();
		let mut paths: Vec<PathBuf> = match std::fs::read_dir(dir) {
			Ok(entries) => entries.filter_map(|e| e.ok().map(|e| e.path())).collect(),
			Err(e) => {
				index.errors.push((dir.to_owned(), e.to_string()));
				return index;
			}
		};
		paths.sort();
		for path in paths {
			let is_tns = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("tns"));
			let Some(stem) = path.file_stem().and_then(|s| s.to_str()).filter(|_| is_tns) else {
				continue;
			};
			if stem.chars().count() > 16 {
				continue;
			}
			match std::fs::read(&path)
				.map_err(|e| e.to_string())
				.and_then(|data| Document::open(&data).map_err(|e| e.to_string()))
			{
				Ok(doc) => index.objects.extend(library_objects(&doc, stem)),
				Err(e) => index.errors.push((path, e)),
			}
		}
		index
	}

	/// The object `library\name`, compared without case.
	pub fn find(&self, qualified: &str) -> Option<&LibraryObject> {
		let (lib, name) = qualified.split_once('\\')?;
		self.objects
			.iter()
			.find(|o| same_name(&o.library, lib) && same_name(&o.name, name))
	}

	/// The public objects, for the Catalog.
	pub fn public(&self) -> impl Iterator<Item = &LibraryObject> {
		self.objects.iter().filter(|o| o.access == LibraryAccess::Public)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::xml::parse;

	#[test]
	fn sum_and_deviation_are_two_variables() {
		let mut root = parse("<prob><sym/></prob>").unwrap().root;
		let names = ["stat.Σx", "stat.σx", "stat.Σx²", "stat.\u{F021}", "Ab"];
		for (i, n) in names.iter().enumerate() {
			set(&mut root, &Variable::new(n, VarKind::Number, &i.to_string())).unwrap();
		}
		set(&mut root, &Variable::new("stat.f", VarKind::Number, "7")).unwrap();
		set(&mut root, &Variable::new("aB", VarKind::Number, "8")).unwrap();
		remove(&mut root, "stat.σx");
		let values: Vec<String> = read(&root).into_iter().map(|v| v.value).collect();
		assert_eq!(values, ["0", "2", "7", "8"]);
	}

	#[test]
	fn reads_and_writes_entries() {
		let mut root = parse(
			"<prob><sym><e t=\"7\" f=\"65536\" c=\"0\"><n>Hello</n><p>a</p><v>Prgm&#13;:©greets&#13;:Disp a&#13;:EndPrgm</v></e></sym></prob>",
		)
		.unwrap()
		.root;
		let vars = read(&root);
		assert_eq!(vars[0].kind, VarKind::Program);
		assert_eq!(vars[0].access(), Some(LibraryAccess::Public));
		assert_eq!(vars[0].body_lines().unwrap(), ["©greets", "Disp a"]);
		let mut v = vars[0].clone();
		v.value = block_value(BlockKind::Prgm, &["Disp a+1".into()]);
		set(&mut root, &v).unwrap();
		assert!(root.to_xml().contains("<v>Prgm&#13;:Disp a+1&#13;:EndPrgm</v>"));
		assert!(root.to_xml().contains("c=\"0\""));
		set(&mut root, &Variable::new("x", VarKind::Number, "−3")).unwrap();
		assert_eq!(read(&root)[1].value, "−3");
		assert!(remove(&mut root, "HELLO"));
		assert!(!remove(&mut root, "hello"));
		assert_eq!(read(&root).len(), 1);
		assert!(set(&mut root, &Variable::new("2x", VarKind::Number, "1")).is_err());
		let mut bare = parse("<prob><card/></prob>").unwrap().root;
		set(&mut bare, &Variable::new("l1", VarKind::List, "{1,2}")).unwrap();
		assert_eq!(
			bare.to_xml(),
			"<prob><sym><e t=\"1\" f=\"0\" c=\"0\"><n>l1</n><v>{1,2}</v></e></sym><card/></prob>"
		);
	}

	#[test]
	fn names() {
		for good in [
			"x",
			"stat.RegEqn",
			"θ1",
			"a_b",
			"abcdefghijklmnop",
			"stat.\u{F003}",
			"stat.\u{F044}",
		] {
			assert!(valid_name(good), "{good}");
		}
		for bad in ["", "1a", "a b", "a.b.c", "abcdefghijklmnopq", "a-b", ".x"] {
			assert!(!valid_name(bad), "{bad}");
		}
		assert!(same_name("ΘA", "θa"));
		assert_eq!(
			with_access(FLAG_LOCKED | FLAG_LIB_PRIVATE, Some(LibraryAccess::Public)),
			0x10002
		);
	}
}
