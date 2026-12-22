//! Python editor and shell (`TI.PythonEditor`, `TI.PythonShell`, spec section 7.3). The program source is an
//! attachment named by `py:name`; `name.pyt` is the editor's working copy, read when `py:dirf` is negative.

use super::set_child_text;
use crate::document::Document;
use crate::xml::{Element, Ns};
use crate::{Error, invalid};

/// Python file stems are identifiers of at most 237 characters (spec section 7.3).
const MAX_NAME: usize = 237;

/// A Python editor page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonEditor {
	/// Program file name, e.g. `hello.py`.
	pub name: String,
	/// `py:dirf`: 0 for a saved program; negative when unsaved edits live in the `.pyt` working copy.
	pub dirf: i64,
	/// The program text: the `.pyt` when `dirf < 0` and it exists, else the `.py` (else the `.pyt`); `None` when
	/// the document holds neither.
	pub source: Option<String>,
	/// The entry `source` came from.
	pub source_file: Option<String>,
}

/// A Python shell page (its history is not saved).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonShell {
	/// `pysh:name`, normally `Python Shell`.
	pub name: String,
}

/// Changes to a Python editor page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PythonEdit {
	/// Saves new program text (line ends normalised to LF): the `.py` entry (and an existing `.pyt`) get the
	/// text and `py:dirf` becomes 0, as TI's desktop software leaves a saved program.
	SetSource(String),
	/// Renames the program file (with or without `.py`); its entries follow.
	Rename(String),
}

/// Whether `name` (with or without `.py`) is a valid Python program name: an ASCII identifier of at most 237
/// characters.
pub fn valid_python_name(name: &str) -> bool {
	let stem = name.strip_suffix(".py").unwrap_or(name);
	stem.len() <= MAX_NAME
		&& stem.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
		&& stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The `.py` file name for a program name.
pub(crate) fn file_name(name: &str) -> Result<String, Error> {
	if !valid_python_name(name) {
		return Err(invalid(format!(
			"Python program name {name:?} must be an ASCII identifier of at most {MAX_NAME} characters"
		)));
	}
	Ok(format!("{}.py", name.strip_suffix(".py").unwrap_or(name)))
}

/// The working-copy name of a `.py` file.
pub(crate) fn working_copy(file: &str) -> String {
	format!("{}t", file)
}

/// LF line ends, no byte-order mark.
pub(crate) fn normalise_source(text: &str) -> String {
	text.strip_prefix('\u{feff}')
		.unwrap_or(text)
		.replace("\r\n", "\n")
		.replace('\r', "\n")
}

pub(crate) fn read_editor(doc: &Document, w: &Element, ns: &Ns) -> PythonEditor {
	let data = ns.child(w, "data");
	let name = data.and_then(|d| ns.text(d, "name")).unwrap_or_default();
	let dirf = data
		.and_then(|d| ns.text(d, "dirf"))
		.and_then(|v| v.trim().parse().ok())
		.unwrap_or(0);
	let pyt = working_copy(&name);
	let order = if dirf < 0 { [&pyt, &name] } else { [&name, &pyt] };
	let found = order.into_iter().find_map(|n| doc.file(n));
	PythonEditor {
		name,
		dirf,
		source: found.map(|f| String::from_utf8_lossy(&f.data).into_owned()),
		source_file: found.map(|f| f.name.clone()),
	}
}

pub(crate) fn read_shell(w: &Element, ns: &Ns) -> PythonShell {
	PythonShell {
		name: ns.child(w, "data").and_then(|d| ns.text(d, "name")).unwrap_or_default(),
	}
}

/// Sets `py:data/py:dirf` (and `py:name` when given) on the editor widget.
pub(crate) fn set_dirf(w: &mut Element, ns: &Ns, dirf: i64, name: Option<&str>) -> Result<(), Error> {
	let (i, _) = ns
		.find(w, "data")
		.ok_or_else(|| crate::structure("Python editor without py:data"))?;
	let Some(data) = w.children[i].as_element_mut() else {
		unreachable!("found as element")
	};
	if let Some(n) = name {
		set_child_text(data, ns, "name", n, &[]);
	}
	set_child_text(data, ns, "dirf", &dirf.to_string(), &["name"]);
	Ok(())
}

/// The programs that the Python editors in `e` show.
pub(crate) fn program_names(e: &Element, out: &mut Vec<String>) {
	if e.local_name() == "wdgt" && super::AppKind::of(e) == super::AppKind::PythonEditor {
		let name = super::AppKind::PythonEditor
			.ns(e)
			.ok()
			.and_then(|ns| ns.text(ns.child(e, "data")?, "name"));
		out.extend(name);
	}
	for c in e.elements() {
		program_names(c, out);
	}
}

/// Every Python editor in `e` that shows the program `old` shows `new`.
pub(crate) fn rename_program(e: &mut Element, old: &str, new: &str) -> Result<(), Error> {
	if e.local_name() == "wdgt" && super::AppKind::of(e) == super::AppKind::PythonEditor {
		let ns = super::AppKind::PythonEditor.ns(e)?;
		let data = ns.child(e, "data");
		if data.and_then(|d| ns.text(d, "name")).as_deref() == Some(old) {
			let dirf = data
				.and_then(|d| ns.text(d, "dirf"))
				.and_then(|v| v.trim().parse().ok());
			set_dirf(e, &ns, dirf.unwrap_or(0), Some(new))?;
		}
	}
	for c in e.children.iter_mut().filter_map(crate::xml::Node::as_element_mut) {
		rename_program(c, old, new)?;
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names() {
		for good in ["a", "_x", "hello.py", "Z9_", &"x".repeat(237)] {
			assert!(valid_python_name(good), "{good}");
		}
		for bad in ["", ".py", "1abc", "a-b", "a b", "ąę", "a.b.py", &"x".repeat(238)] {
			assert!(!valid_python_name(bad), "{bad}");
		}
		assert_eq!(file_name("prog").unwrap(), "prog.py");
		assert_eq!(normalise_source("\u{feff}a\r\nb\rc"), "a\nb\nc");
	}
}
