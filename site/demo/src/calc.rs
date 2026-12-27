//! The entry lines, the typesetting and the numbers of the window. The entry line is the program's own editor, and
//! the numbers come from its evaluator, which says itself when an entry needs the exact algebra.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;

use nspire_math::edit::{Caret, Editor, Elem, Kind, palette};
use nspire_math::eval::{Environment, EvalError, UserFunction, Value, evaluate as compute};
use nspire_math::format::{DisplayDigits, DisplaySettings, format_float, format_result};
use nspire_math::layout::{
	CaretStop, FontMetrics, Item, Layout, TextExtent, TextStyle, caret_at, layout_edit_lines, layout_icon, layout_lines,
};
use nspire_math::{BinaryOp, MathNode, name_key, parse, to_linear};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
extern "C" {
	/// Width, height above and depth below the baseline of a text of 100 pixels.
	#[wasm_bindgen(js_namespace = globalThis, js_name = nspireMeasure)]
	fn measured(text: &str, italic: bool, bold: bool) -> Vec<f64>;
}

type Extents = HashMap<(String, bool, bool), TextExtent>;

thread_local! {
	static EXTENTS: RefCell<Extents> = RefCell::default();
	/// The names of each document, and the one that is open.
	static BOOKS: RefCell<HashMap<u32, Book>> = RefCell::default();
	static OPEN: Cell<u32> = const { Cell::new(0) };
	/// The last answer of `evaluate` with all its digits, for `note`.
	static LAST: RefCell<Option<MathNode>> = const { RefCell::new(None) };
}

struct Font;

impl FontMetrics for Font {
	fn measure(&self, text: &str, style: TextStyle, size: f64) -> TextExtent {
		let e = EXTENTS.with_borrow_mut(|all| {
			*all.entry((text.to_owned(), style.italic, style.bold))
				.or_insert_with(|| {
					let m = measured(text, style.italic, style.bold);
					TextExtent {
						width: m[0],
						ascent: m[1],
						descent: m[2],
					}
				})
		});
		let k = size / 100.0;
		TextExtent {
			width: e.width * k,
			ascent: e.ascent * k,
			descent: e.descent * k,
		}
	}
}

fn escaped(text: &str) -> String {
	text.replace('&', "&amp;")
		.replace('<', "&lt;")
		.replace('>', "&gt;")
		.replace('"', "&quot;")
}

/// The drawing, with `under` behind it and `over` before it.
fn svg(l: &Layout, name: &str, under: &str, over: &str) -> String {
	let (w, h) = (l.width + 2.0, l.ascent + l.descent + 2.0);
	// An empty line has only a caret, which is nothing to read out
	let role = if name.is_empty() {
		r#"aria-hidden="true""#.to_owned()
	} else {
		format!(
			r#"role="img" aria-label="{}""#,
			escaped(&nspire_math::chars::to_unicode(name))
		)
	};
	let mut out = format!(
		r#"<svg {role} width="{w:.1}" height="{h:.1}" viewBox="-1 {:.1} {w:.1} {h:.1}">{under}"#,
		-l.ascent - 1.0
	);
	for item in &l.items {
		let _ = match item {
			Item::Text {
				x,
				y,
				text,
				size,
				style,
			} => write!(
				out,
				r#"<text x="{x:.2}" y="{y:.2}" font-size="{size:.2}"{}{}>{}</text>"#,
				if style.italic { r#" font-style="italic""# } else { "" },
				if style.bold { r#" font-weight="bold""# } else { "" },
				escaped(text)
			),
			Item::Line { from, to, width } => write!(
				out,
				r#"<path d="M{:.2} {:.2}L{:.2} {:.2}" stroke-width="{width:.2}"/>"#,
				from.0, from.1, to.0, to.1
			),
			Item::Polyline { points, width, dim } => {
				let d: Vec<String> = points.iter().map(|(x, y)| format!("{x:.2} {y:.2}")).collect();
				let faint = if *dim { r#" class="faint""# } else { "" };
				write!(out, r#"<path d="M{}" stroke-width="{width:.2}"{faint}/>"#, d.join("L"))
			}
		};
	}
	out + over + "</svg>"
}

/// An expression as the program sets it, or the bare text when it cannot be read. `width` 0 is one line.
#[wasm_bindgen]
pub fn typeset(text: &str, size: f64, width: f64) -> String {
	let node = parse(text).unwrap_or_else(|_| MathNode::Symbol(text.to_owned()));
	svg(
		&layout_lines(&node, &Font, size, (width > 0.0).then_some(width)),
		text,
		"",
		"",
	)
}

/// Names and pictures of the Math Templates, in turn.
#[wasm_bindgen]
pub fn templates(size: f64) -> Vec<String> {
	palette()
		.iter()
		.flat_map(|t| {
			[
				t.name.trim_end_matches("...").to_owned(),
				svg(&layout_icon(&t.row, &Font, size), t.name, "", ""),
			]
		})
		.collect()
}

/// An entry line.
#[wasm_bindgen]
#[derive(Default)]
pub struct Entry {
	pub(crate) editor: Editor,
	carets: Vec<CaretStop>,
	start: Option<Caret>,
	past: Vec<Editor>,
	coming: Vec<Editor>,
}

#[wasm_bindgen]
impl Entry {
	#[wasm_bindgen(constructor)]
	pub fn new() -> Entry {
		Entry::default()
	}

	pub fn text(&self) -> String {
		self.editor.text()
	}

	pub fn empty(&self) -> bool {
		self.editor.is_empty()
	}

	pub fn set(&mut self, text: &str) {
		self.keep();
		self.editor = Editor::from_text(text);
	}

	/// More closing brackets than opening ones.
	fn excess(&self) -> bool {
		let text = self.text();
		text.matches(')').count() > text.matches('(').count()
	}

	/// `=` or `,` typed at the end of an exponent or a denominator comes after it: `solve(x^2=2,x)`.
	fn leave(&mut self) {
		loop {
			let mut row = self.editor.row();
			let mut kind = None;
			for &(i, field) in &self.editor.caret().path {
				let Some(Elem::Tpl(t)) = row.get(i) else { return };
				kind = Some((&t.kind, field));
				row = &t.slots[field];
			}
			let ended = self.editor.caret().pos == row.len() && !row.is_empty();
			let last = matches!(kind, Some((Kind::Power, _) | (Kind::Fraction, 1)));
			if !(ended && last && self.editor.right(false)) {
				return;
			}
		}
	}

	/// A `)` typed in a fraction or an exponent, where no bracket is open, closes the one around it: `sin(π/3)`.
	fn close(&mut self, before: Editor) {
		let plain = std::mem::replace(&mut self.editor, before);
		while self.editor.right(false) {
			let outside = self.editor.clone();
			self.editor.type_char(')');
			if !self.excess() {
				return;
			}
			self.editor = outside;
		}
		self.editor = plain;
	}

	pub(crate) fn keep(&mut self) {
		if self.past.last() != Some(&self.editor) {
			self.past.push(self.editor.clone());
		}
		self.coming.clear();
	}

	pub fn undo(&mut self, again: bool) -> bool {
		let (from, to) = if again {
			(&mut self.coming, &mut self.past)
		} else {
			(&mut self.past, &mut self.coming)
		};
		while let Some(e) = from.pop() {
			if e != self.editor {
				to.push(std::mem::replace(&mut self.editor, e));
				return true;
			}
		}
		false
	}

	/// Typed characters; more than one at a time is a paste.
	pub fn write(&mut self, text: &str) {
		self.keep();
		let mut all = text.chars();
		match (all.next(), all.next()) {
			(Some(c), None) => {
				// shortcut: the editor takes no π as the numerator of a typed fraction; goes when nspire-math does
				if c == '/' && self.copy().is_none() && self.editor.left(true) && self.copy().as_deref() != Some("π") {
					self.editor.right(false);
				}
				let before = self.editor.clone();
				if ",=<>≤≥≠|".contains(c) {
					self.leave();
				}
				self.editor.type_char(c);
				if c == ')' && self.excess() {
					self.close(before);
				}
			}
			_ => self.editor.paste(text),
		}
	}

	/// Characters as from the keyboard, one after the other, with the caret `back` steps before the end.
	pub fn insert(&mut self, text: &str, back: usize) {
		self.keep();
		text.chars().for_each(|c| self.editor.type_char(c));
		(0..back).for_each(|_| {
			self.editor.left(false);
		});
	}

	/// Characters as they are: `/` stays a slash.
	pub fn literal(&mut self, text: &str) {
		self.keep();
		self.editor.insert(text.chars().map(Elem::Char).collect());
	}

	pub fn template(&mut self, number: usize) {
		self.keep();
		if let Some(t) = palette().into_iter().nth(number) {
			self.editor.insert_template(t.row, t.start);
		}
	}

	/// A key by its name; whether it did something.
	pub fn key(&mut self, name: &str, shift: bool) -> bool {
		if matches!(name, "Backspace" | "Delete") {
			self.keep();
		}
		let e = &mut self.editor;
		match name {
			"ArrowLeft" => e.left(shift),
			"ArrowRight" => e.right(shift),
			"ArrowUp" => e.vertical(true),
			"ArrowDown" => e.vertical(false),
			"Tab" => e.tab(shift),
			"Backspace" => e.backspace(),
			"Delete" => e.delete(),
			"Home" | "End" => {
				match (shift, name == "End") {
					(true, end) => e.select_to(end),
					(false, true) => e.end(),
					(false, false) => e.home(),
				}
				true
			}
			_ => false,
		}
	}

	pub fn select_all(&mut self) {
		self.editor.select_all();
	}

	pub fn copy(&self) -> Option<String> {
		self.editor.copy()
	}

	pub fn cut(&mut self) -> Option<String> {
		self.keep();
		self.editor.cut()
	}

	/// The caret goes to a place of the last drawing, or the selection reaches to it.
	pub fn point(&mut self, x: f64, y: f64, select: bool) {
		let Some(at) = caret_at(&self.carets, x, y) else { return };
		match (&self.start, select) {
			(Some(from), true) => self.editor.select(&from.clone(), &at),
			_ => {
				self.editor.set_caret(at.clone());
				self.start = Some(at);
			}
		}
	}

	fn stop(&self, at: &Caret) -> Option<&CaretStop> {
		self.carets.iter().find(|c| c.at == *at)
	}

	/// The line with its caret and its selection.
	pub fn draw(&mut self, size: f64, width: f64) -> String {
		let l = layout_edit_lines(self.editor.row(), &Font, size, (width > 0.0).then_some(width));
		self.carets.clone_from(&l.carets);
		let caret = self.editor.caret();
		let place = |pos| {
			self.stop(&Caret {
				path: caret.path.clone(),
				pos,
			})
		};
		let under = self
			.editor
			.selection()
			.and_then(|(a, b)| Some((place(a)?, place(b)?)))
			.map(|(a, b)| {
				let (top, bottom) = (a.top.min(b.top), a.bottom.max(b.bottom));
				format!(
					r#"<rect class="chosen" x="{:.1}" y="{top:.1}" width="{:.1}" height="{:.1}"/>"#,
					a.x.min(b.x),
					(b.x - a.x).abs(),
					bottom - top
				)
			});
		let over = self
			.stop(caret)
			.map(|c| format!(r#"<path class="caret" d="M{:.1} {:.1}V{:.1}"/>"#, c.x, c.top, c.bottom));
		svg(
			&l,
			&self.editor.text(),
			&under.unwrap_or_default(),
			&over.unwrap_or_default(),
		)
	}
}

/// The variables and functions of the document.
#[derive(Default)]
struct Book {
	values: HashMap<String, (String, MathNode)>,
	functions: HashMap<String, (String, UserFunction)>,
}

impl Environment for Book {
	fn variable(&self, name: &str) -> Option<Value> {
		let (_, node) = self.values.get(&name_key(name))?;
		compute(node, &nspire_math::eval::NoEnvironment, &DisplaySettings::default()).ok()
	}

	fn formula(&self, name: &str) -> Option<MathNode> {
		self.values.get(&name_key(name)).map(|(_, node)| node.clone())
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		self.functions.get(&name_key(name)).map(|(_, f)| f.clone())
	}
}

fn with_book<T>(run: impl FnOnce(&mut Book) -> T) -> T {
	BOOKS.with_borrow_mut(|all| run(all.entry(OPEN.get()).or_default()))
}

/// From here on every name is one of this document.
#[wasm_bindgen]
pub fn open_book(document: u32) {
	OPEN.set(document);
}

/// A function of the document, for a graph.
pub fn function(name: &str) -> Option<UserFunction> {
	with_book(|b| b.function(name))
}

/// What an entry stores: its target and the expression.
fn stored(node: &MathNode) -> Option<(&MathNode, &MathNode)> {
	match node {
		MathNode::Binary {
			op: BinaryOp::Assign,
			lhs,
			rhs,
		} => Some((lhs, rhs)),
		MathNode::Binary {
			op: BinaryOp::Store,
			lhs,
			rhs,
		} => Some((rhs, lhs)),
		MathNode::Define { target, body, .. } => Some((target, body)),
		_ => None,
	}
}

/// The name and the parameters of a function to store.
fn parameters(target: &MathNode) -> Option<(&str, Vec<String>)> {
	let MathNode::Call { name, args } = target else {
		return None;
	};
	let names = args.iter().map(|a| match a {
		MathNode::Symbol(s) => Some(s.clone()),
		_ => None,
	});
	Some((name, names.collect::<Option<_>>()?))
}

/// The document learns what an entry and its answer store. `Ans` is the last answer of the Calculator itself: `own`.
#[wasm_bindgen]
pub fn note(entry: &str, answer: &str, own: bool) {
	let full = LAST.take();
	let Ok(node) = parse(entry) else { return };
	with_book(|book| {
		if let MathNode::Command { name, args } = &node
			&& name.eq_ignore_ascii_case("DelVar")
		{
			for a in args {
				if let MathNode::Symbol(s) = a {
					book.values.remove(&name_key(s));
					book.functions.remove(&name_key(s));
				}
			}
			return;
		}
		let value = full.or_else(|| parse(answer).ok());
		match stored(&node) {
			Some((MathNode::Symbol(name), body)) => {
				let value = value
					.filter(|_| !matches!(node, MathNode::Define { .. }))
					.unwrap_or_else(|| body.clone());
				book.functions.remove(&name_key(name));
				book.values.insert(name_key(name), (name.clone(), value));
			}
			Some((target, body)) => {
				if let Some((name, params)) = parameters(target) {
					book.values.remove(&name_key(name));
					let f = UserFunction {
						params,
						body: body.clone(),
					};
					book.functions.insert(name_key(name), (name.to_owned(), f));
				}
			}
			None => {
				if let Some(v) = value.filter(|_| own) {
					book.values.insert("ans".to_owned(), ("ans".to_owned(), v));
				}
			}
		}
	});
}

/// The names of the document and what they hold, in turn.
#[wasm_bindgen]
pub fn names() -> Vec<String> {
	with_book(|b| {
		let values = b
			.values
			.values()
			.filter(|(n, _)| n != "ans")
			.map(|(n, v)| (n.clone(), to_linear(v)));
		let functions = b
			.functions
			.values()
			.map(|(n, f)| (format!("{n}({})", f.params.join(",")), to_linear(&f.body)));
		let mut all: Vec<_> = values.chain(functions).collect();
		all.sort();
		all.into_iter().flat_map(|(n, v)| [n, v]).collect()
	})
}

/// The number that a name holds, or NaN.
#[wasm_bindgen]
pub fn value_of(name: &str) -> f64 {
	match with_book(|b| b.variable(name)) {
		Some(Value::Number(n)) => n.to_f64(),
		_ => f64::NAN,
	}
}

/// One spelling for entries that read the same.
#[wasm_bindgen]
pub fn spelled(text: &str) -> String {
	parse(text).map_or_else(|_| text.to_owned(), |n| to_linear(&n))
}

/// A number with so many digits.
#[wasm_bindgen]
pub fn digits(value: f64, many: u8) -> String {
	let s = DisplaySettings {
		digits: DisplayDigits::FloatN(many),
		..Default::default()
	};
	nspire_math::chars::to_unicode(&to_linear(&format_float(value, &s)))
}

/// The answer to an entry under the settings `modes`, pairs of a mode and its value as in setMode. An entry for the
/// algebra engine gives the error `CAS`.
#[wasm_bindgen]
pub fn evaluate(text: &str, modes: &[u8]) -> Result<String, String> {
	let node = parse(text).map_err(|e| format!("Error: {}", e.message))?;
	let mut settings = DisplaySettings::default();
	for pair in modes.as_chunks::<2>().0 {
		settings.set_mode(pair[0], pair[1]);
	}
	if matches!(&node, MathNode::Command { name, .. } if name.eq_ignore_ascii_case("DelVar")) {
		return Ok("Done".to_owned());
	}
	let what = match stored(&node) {
		Some((target, _)) if parameters(target).is_some() => return Ok("Done".to_owned()),
		Some((MathNode::Symbol(_), body)) => body,
		Some(_) => return Err("Error: Invalid name".to_owned()),
		None => &node,
	};
	match with_book(|b| compute(what, b, &settings)) {
		Ok(_) if matches!(node, MathNode::Define { .. }) => Ok("Done".to_owned()),
		Ok(v) => {
			let v = v.to_node();
			let shown = to_linear(&format_result(&v, &settings));
			LAST.set(Some(v));
			Ok(shown)
		}
		Err(EvalError::NeedsCas) => Err("CAS".to_owned()),
		Err(e) => Err(e.to_string()),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_relation_ends_the_exponent_and_the_denominator() {
		for (typed, text) in [
			("solve(x^2=2,x)", "solve(x^2=2,x)"),
			("{1/2,3}", "{1/2,3}"),
			("2^(x+1)", "2^(x+1)"),
			("x^", "x^()"),
		] {
			let mut e = Entry::new();
			typed.chars().for_each(|c| e.write(&c.to_string()));
			assert_eq!(e.text(), text);
		}
	}
}
