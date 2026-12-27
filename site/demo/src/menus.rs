//! The program's own tables for the window, as JSON: the menu of the Calculator, its dialogs and the keypad.

use nspire_math::chars::to_unicode;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::calc::Entry;
use crate::model::calcmenu::{self, CALCULATIONS, Item, MENU};
use crate::model::graphsmenu;
use crate::model::keypad::{self, Act, Look, Nav, Section};
use crate::model::mathwiz;
use crate::model::symbols::SYMBOLS;
use crate::model::template;
use crate::model::wizards::{self, Kind};

fn text(s: &str) -> String {
	let mut out = String::from("\"");
	for c in s.chars() {
		match c {
			'"' | '\\' => out.extend(['\\', c]),
			c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
			c => out.push(c),
		}
	}
	out.push('"');
	out
}

fn list(items: impl IntoIterator<Item = String>) -> String {
	format!("[{}]", items.into_iter().collect::<Vec<_>>().join(","))
}

fn menu(items: &[Item]) -> String {
	list(items.iter().map(|item| {
		let label = text(&to_unicode(item.label()));
		match item {
			Item::Separator => text("-"),
			Item::Sub(_, items) => list([label, menu(items)]),
			Item::Insert(_, spec) => list([label, text("insert"), text(spec)]),
			Item::Action(_, action) => list([label, text("action"), text(action)]),
			Item::Off(_) => list([label]),
		}
	}))
}

/// The menu of the Calculator, or the part of it that Notes has: `[label, items]`, `[label, what, text]` or `"-"`.
#[wasm_bindgen]
pub fn calculator_menu(notes: bool) -> String {
	menu(if notes { CALCULATIONS } else { MENU })
}

/// The menu of Graphs, of a graph there, of a result or of the empty page.
#[wasm_bindgen]
pub fn graphs_menu(of: &str) -> String {
	menu(match of {
		"graph" => graphsmenu::GRAPH_CONTEXT,
		"result" => graphsmenu::RESULT_CONTEXT,
		"page" => graphsmenu::PAGE_CONTEXT,
		_ => graphsmenu::MENU,
	})
}

/// An equation template: its text and the names of its coefficients.
#[wasm_bindgen]
pub fn equation_template(command: &str) -> Vec<String> {
	let equation = template::equation(command).unwrap_or_default();
	let mut out = vec![String::new()];
	for piece in template::pieces(equation) {
		let text = match piece {
			template::Piece::Text(text) => template::shown(text),
			template::Piece::Field(name) => {
				if !out[1..].iter().any(|n| n == name) {
					out.push(name.to_owned());
				}
				name.to_owned()
			}
		};
		out[0] += &text;
	}
	out
}

/// The relation of a template with `values` for its coefficients and its label, or the program's message.
#[wasm_bindgen]
pub fn template_relation(command: &str, values: Vec<String>) -> Result<Vec<String>, String> {
	let names = equation_template(command).split_off(1);
	let value = |name: &str| names.iter().position(|n| n == name).map_or("", |i| values[i].as_str());
	let equation = template::equation(command).unwrap_or_default();
	let relation = template::relation(equation, value)?;
	Ok(vec![nspire_math::to_linear(&relation), template::form(equation, value)])
}

fn choices<T: AsRef<str>>(all: impl IntoIterator<Item = (T, i32)>) -> String {
	list(
		all.into_iter()
			.map(|(l, v)| list([text(&to_unicode(l.as_ref())), text(&wizards::choice_value(v))])),
	)
}

/// The dialog of a name in the catalog, or nothing.
#[wasm_bindgen]
pub fn wizard_of(insert: &str) -> String {
	wizards::catalog_dialog(insert).unwrap_or_default().to_owned()
}

/// Text with the program's own characters as ones that every font has.
#[wasm_bindgen]
pub fn glyphs(text: &str) -> String {
	to_unicode(text)
}

/// The grid of Utilities ▸ Symbols, seven in a row.
#[wasm_bindgen]
pub fn symbols() -> String {
	SYMBOLS.to_owned()
}

/// A statistics dialog after its first choices: `[title, choices asked first, fields]`; empty for an unknown one.
#[wasm_bindgen]
pub fn dialog(id: &str, stages: &[i32]) -> String {
	let Some(d) = wizards::find(id) else {
		return String::new();
	};
	let asked = d
		.stages
		.iter()
		.map(|s| list([text(&to_unicode(s.label)), choices(s.role.choices())]));
	let fields = d.shown(stages).into_iter().map(|f| {
		let (kind, all) = match f.kind {
			Kind::Value => ("value", list([])),
			Kind::List => ("list", list([])),
			Kind::Matrix => ("matrix", list([])),
			Kind::RegEqn => ("function", list([])),
			Kind::Note => ("note", list([])),
			Kind::Choice(c) => ("choice", choices(c.iter().copied())),
		};
		list([
			text(&to_unicode(&f.label)),
			text(kind),
			text(f.default),
			f.hint.to_string(),
			all,
		])
	});
	list([text(&to_unicode(d.title)), list(asked), list(fields)])
}

/// The command that a dialog enters, or what is missing.
#[wasm_bindgen]
pub fn dialog_command(id: &str, stages: &[i32], values: Vec<String>) -> Result<String, String> {
	wizards::find(id).ok_or("")?.command(stages, &values)
}

/// The line above the coefficients of a polynomial, then their labels.
#[wasm_bindgen]
pub fn coefficients(degree: usize) -> Vec<String> {
	let mut all = vec![mathwiz::roots_header(degree)];
	all.extend(mathwiz::coefficient_labels(degree));
	all
}

#[wasm_bindgen]
pub fn roots_command(coefficients: Vec<String>, complex: bool) -> Result<String, String> {
	mathwiz::roots(&coefficients, complex).map_err(|e| e.1)
}

#[wasm_bindgen]
pub fn de_solve_command(equation: &str, x: &str, y: &str, conditions: Vec<String>) -> Result<String, String> {
	mathwiz::de_solve(equation, x, y, &conditions).map_err(|e| e.1)
}

fn act(a: Act) -> String {
	let one = |kind: &str, s: &str| list([text(kind), text(s)]);
	match a {
		Act::None => list([]),
		Act::Type(s) => one("type", s),
		Act::Operator(s) => one("operator", s),
		Act::Literal(s) => one("literal", s),
		Act::Action(s) => one("action", s),
		Act::CtrlLetter(c) => list([text("key"), text(&c.to_string()), "false".into(), "true".into()]),
		Act::Template(n) => list([text("template"), n.to_string()]),
		Act::Key(nav, shift, ctrl) => {
			let name = match nav {
				Nav::Left => "ArrowLeft",
				Nav::Right => "ArrowRight",
				Nav::Up => "ArrowUp",
				Nav::Down => "ArrowDown",
				Nav::Return => "Enter",
				Nav::BackSpace => "Backspace",
				Nav::Tab => "Tab",
				Nav::Escape => "Escape",
				Nav::Home => "Home",
				Nav::End => "End",
				Nav::PageUp => "PageUp",
				Nav::PageDown => "PageDown",
			};
			list([text("key"), text(name), shift.to_string(), ctrl.to_string()])
		}
		Act::Popup(p) => {
			let (all, _) = keypad::grid(p);
			list([
				text("popup"),
				text(&format!("{p:?}")),
				list(all.iter().map(|s| text(s))),
			])
		}
		Act::Approx => list([text("key"), text("Enter"), "false".into(), "true".into()]),
		Act::Click => one("click", ""),
		Act::Clear => one("clear", ""),
		Act::Quote => one("quote", ""),
		Act::Newline => one("newline", ""),
		Act::Column => one("column", ""),
		Act::Shift => one("shift", ""),
		Act::Ctrl => one("ctrl", ""),
		Act::Caps => one("caps", ""),
	}
}

/// The keys: `[id, label, above, tip, section, column, row, width, look, plain, shift, ctrl]`.
#[wasm_bindgen]
pub fn keys() -> String {
	list(keypad::KEYS.iter().map(|k| {
		let section = match k.section {
			Section::Top => 0,
			Section::Math => 1,
			Section::Alpha => 2,
		};
		let look = match k.look {
			Look::General => "",
			Look::Number => "number",
			Look::Letter => "letter",
			Look::Ctrl => "ctrl",
			Look::Arrow => "arrow",
		};
		list([
			text(k.id),
			text(&to_unicode(k.label)),
			text(&to_unicode(k.above)),
			text(k.tip),
			section.to_string(),
			k.col.to_string(),
			k.row.to_string(),
			k.width.to_string(),
			text(look),
			act(k.plain),
			act(k.shift),
			act(k.ctrl),
		])
	}))
}

#[wasm_bindgen]
impl Entry {
	/// An item of the Calculator's menu, with the caret where `▮` stands.
	pub fn menu(&mut self, spec: &str) {
		self.keep();
		calcmenu::apply(&mut self.editor, spec);
	}

	/// Solve a System of Equations: the template for `n` of them.
	pub fn system(&mut self, n: usize, variables: &str, linear: bool) -> Result<(), String> {
		let names = mathwiz::system_variables(variables).map_err(|e| e.1)?;
		self.keep();
		mathwiz::insert_system(&mut self.editor, n, &names, linear);
		Ok(())
	}

	/// Derivative at a Point.
	pub fn derivative(&mut self, variable: &str, value: &str, order: usize) -> Result<(), String> {
		let row = mathwiz::derivative_at(variable, value, order).map_err(|e| e.1)?;
		self.keep();
		self.editor.insert(row);
		Ok(())
	}

	/// Add New Line, in a program or a template with lines.
	pub fn add_line(&mut self) -> bool {
		self.keep();
		mathwiz::add_new_line(&mut self.editor)
	}
}
