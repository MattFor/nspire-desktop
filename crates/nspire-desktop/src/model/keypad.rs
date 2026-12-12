//! The Keypad tab's keys: TI's CX II keypad with what each key does plain, after shift and after ctrl
//! (ui-reference 12.4). The drawing is ours; the functions follow TI's key names and TI 6.3's behaviour.

/// Where a key sits: around the touchpad, the 7-column math block, or the 9-column letter block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
	/// Around the touchpad.
	Top,
	/// The digits and operators.
	Math,
	/// The letters.
	Alpha,
}

/// How a key is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
	/// Most keys.
	General,
	/// The digit keys.
	Number,
	/// The letter keys.
	Letter,
	/// The ctrl key.
	Ctrl,
	/// The touchpad's arrows and click.
	Arrow,
}

/// A key the keypad replays on the document as the computer keyboard would send it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
	/// Left.
	Left,
	/// Right.
	Right,
	/// Up.
	Up,
	/// Down.
	Down,
	/// Enter.
	Return,
	/// Backspace.
	BackSpace,
	/// Tab.
	Tab,
	/// Escape.
	Escape,
	/// Home.
	Home,
	/// End.
	End,
	/// Page Up.
	PageUp,
	/// Page Down.
	PageDown,
}

/// A popup the keypad opens and then drives (digits pick, arrows move, enter takes, esc goes back).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
	/// `menu`: the application's menu.
	Menu,
	/// `ctrl menu`: the context menu.
	Context,
	/// `doc`: the Documents menu.
	Doc,
	/// `var`: the problem's variables.
	Variables,
	/// The trig key.
	Trig,
	/// `π▸`.
	Pi,
	/// `?!▸`.
	Punctuation,
	/// `ctrl =`.
	Relations,
	/// `ctrl catalog`.
	Symbols,
	/// The template key.
	Templates,
	/// The catalog key.
	Catalog,
}

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
	/// Nothing (TI's contrast keys, the touchpad's grab).
	None,
	/// Typed as the keyboard types it.
	Type(&'static str),
	/// An operator: on an empty Calculator entry line `Ans` comes first, as in TI.
	Operator(&'static str),
	/// Inserted as it is, not as typing rules shape it (`÷` stays a `/`); `Ans` first like an operator.
	Literal(&'static str),
	/// A key press, with shift and ctrl.
	Key(Nav, bool, bool),
	/// A letter with ctrl: the window's shortcut for it.
	CtrlLetter(char),
	/// The Math Templates entry at this index of `nspire_math::edit::palette()`.
	Template(usize),
	/// A window action (`win.` left out).
	Action(&'static str),
	/// Open a popup.
	Popup(Popup),
	/// The touchpad's click: takes the item chosen in a popup.
	Click,
	/// Empty the math line (`clear`).
	Clear,
	/// A quote: `""` with the caret inside in a math field, `"` in text (TI's ctrl ×).
	Quote,
	/// Approximate: `approx(` in text, Ctrl+Enter elsewhere (TI's ctrl enter).
	Approx,
	/// A new line in text; nothing in a math field (TI's ↵ on a Calculator line).
	Newline,
	/// The shift key: latched for the next key.
	Shift,
	/// The ctrl key: latched for the next key.
	Ctrl,
	/// The Caps Lock (`ctrl shift`).
	Caps,
	/// A TI function the app does not have yet; the key is drawn insensitive.
	Later,
}

/// One key.
#[derive(Clone, Copy, Debug)]
pub struct Key {
	/// TI's key name (`NSPIRE_KEY_<id>_…` in TI's keypad file, lower case).
	pub id: &'static str,
	/// The key's label.
	pub label: &'static str,
	/// What the faceplate shows above the key: its ctrl function.
	pub above: &'static str,
	/// Tooltip.
	pub tip: &'static str,
	/// Where it sits.
	pub section: Section,
	/// Its column in the section.
	pub col: i32,
	/// Its row in the section.
	pub row: i32,
	/// Columns it spans.
	pub width: i32,
	/// How it is drawn.
	pub look: Look,
	/// What it does.
	pub plain: Act,
	/// What it does after shift.
	pub shift: Act,
	/// What it does after ctrl.
	pub ctrl: Act,
}

impl Key {
	/// What the key does with these latched modifiers; ctrl wins over shift.
	pub fn act(&self, shift: bool, ctrl: bool) -> Act {
		if ctrl {
			self.ctrl
		} else if shift {
			self.shift
		} else {
			self.plain
		}
	}

	/// Whether the key does anything the app has.
	pub fn available(&self) -> bool {
		[self.plain, self.shift, self.ctrl]
			.iter()
			.any(|a| !matches!(a, Act::Later | Act::None))
	}
}

use Act::{Action, Key as K, Literal, Operator, Popup as P, Template, Type};
use Look::{Arrow, Ctrl, General, Letter, Number};
use Nav::*;
use Section::{Alpha, Math, Top};

#[allow(clippy::too_many_arguments)]
const fn key(
	id: &'static str,
	label: &'static str,
	above: &'static str,
	tip: &'static str,
	(section, col, row, width): (Section, i32, i32, i32),
	look: Look,
	plain: Act,
	shift: Act,
	ctrl: Act,
) -> Key {
	Key {
		id,
		label,
		above,
		tip,
		section,
		col,
		row,
		width,
		look,
		plain,
		shift,
		ctrl,
	}
}

const fn digit(id: &'static str, d: &'static str, col: i32, row: i32, ctrl: Act) -> Key {
	key(id, d, "", d, (Math, col, row, 1), Number, Type(d), Act::None, ctrl)
}

const fn letter(id: &'static str, lower: &'static str, upper: &'static str, col: i32, row: i32, c: char) -> Key {
	key(
		id,
		upper,
		"",
		upper,
		(Alpha, col, row, 1),
		Letter,
		Type(lower),
		Type(upper),
		Act::CtrlLetter(c),
	)
}

/// Every key, by section, row and column. The touchpad's five keys sit in columns 2 to 4 of the top rows.
#[rustfmt::skip]
pub const KEYS: &[Key] = &[
	// Around the touchpad.
	key("esc", "esc", "undo", "Escape; ctrl: Undo; shift: Redo", (Top, 0, 0, 1), General, K(Escape, false, false), Action("redo"), Action("undo")),
	key("scratchpad", "scratch", "save", "Scratchpad; ctrl: Save", (Top, 0, 1, 1), General, Act::Later, Act::None, Action("save")),
	key("tab", "tab", "", "Next field; shift: previous; ctrl: next application", (Top, 0, 2, 1), General, K(Tab, false, false), K(Tab, true, false), K(Tab, false, true)),
	key("ctrl", "ctrl", "", "Ctrl: the function above the next key", (Top, 0, 3, 1), Ctrl, Act::Ctrl, Act::Ctrl, Act::Ctrl),
	key("shift", "shift", "CAPS", "Shift; ctrl: Caps Lock", (Top, 1, 3, 1), General, Act::Shift, Act::Shift, Act::Caps),
	key("up", "▲", "", "Up; ctrl: Page Sorter", (Top, 3, 0, 1), Arrow, K(Up, false, false), K(Up, true, false), Action("show-sorter")),
	key("left", "◀", "", "Left; ctrl: previous page", (Top, 2, 1, 1), Arrow, K(Left, false, false), K(Left, true, false), Action("prev-page")),
	key("centerclick", "●", "", "Click", (Top, 3, 1, 1), Arrow, Act::Click, Act::Click, Act::None),
	key("right", "▶", "", "Right; ctrl: next page", (Top, 4, 1, 1), Arrow, K(Right, false, false), K(Right, true, false), Action("next-page")),
	key("down", "▼", "", "Down", (Top, 3, 2, 1), Arrow, K(Down, false, false), K(Down, true, false), Act::Later),
	key("var", "var", "sto→", "Variables; ctrl: store", (Top, 5, 3, 1), General, P(Popup::Variables), Act::None, Operator("→")),
	key("home", "on", "", "Home screen", (Top, 6, 0, 1), General, Act::Later, Act::None, Act::None),
	key("doc", "doc", "+page", "Documents menu; ctrl: insert a page", (Top, 6, 1, 1), General, P(Popup::Doc), Act::None, Action("insert-page")),
	key("menu", "menu", "context", "Application menu; ctrl: context menu", (Top, 6, 2, 1), General, P(Popup::Menu), Act::None, P(Popup::Context)),
	key("backspace", "del", "clear", "Delete; ctrl: clear the line", (Top, 6, 3, 1), General, K(BackSpace, false, false), Act::None, Act::Clear),
	// The math block.
	key("equal", "=", "≠≥▸", "=; ctrl: relations", (Math, 0, 0, 1), General, Operator("="), Act::None, P(Popup::Relations)),
	key("trigpopup", "trig", "?", "Trigonometric functions; ctrl: hints", (Math, 1, 0, 1), General, P(Popup::Trig), Act::None, Act::Later),
	digit("seven", "7", 2, 0, K(Home, false, false)),
	digit("eight", "8", 3, 0, Act::None),
	digit("nine", "9", 4, 0, K(PageUp, false, false)),
	key("template", "⊞", ":=", "Math Templates; ctrl: :=", (Math, 5, 0, 1), General, P(Popup::Templates), Act::None, Type(":=")),
	key("catalog", "catalog", "∞β°", "Catalog; ctrl: symbols", (Math, 6, 0, 1), General, P(Popup::Catalog), Act::None, P(Popup::Symbols)),
	key("caret", "^", "ⁿ√", "Power; ctrl: nth root", (Math, 0, 1, 1), General, Operator("^"), Act::None, Template(3)),
	key("xsquared", "x²", "√", "Square; ctrl: square root", (Math, 1, 1, 1), General, Operator("^2"), Act::None, Template(2)),
	digit("four", "4", 2, 1, Action("group")),
	digit("five", "5", 3, 1, Act::None),
	digit("six", "6", 4, 1, Action("ungroup")),
	key("multiply", "×", "\"\"", "Multiply; ctrl: quotes", (Math, 5, 1, 1), General, Operator("*"), Act::None, Act::Quote),
	key("divide", "÷", "◫", "Divide; ctrl: fraction; shift: \\", (Math, 6, 1, 1), General, Literal("/"), Type("\\"), Template(0)),
	key("etothex", "eˣ", "ln", "Natural exponential; ctrl: ln", (Math, 0, 2, 1), General, Template(4), Act::None, Type("ln(")),
	key("tentothex", "10ˣ", "log", "Power of ten; ctrl: log", (Math, 1, 2, 1), General, Type("10^"), Act::None, Type("log(")),
	digit("one", "1", 2, 2, K(End, false, false)),
	digit("two", "2", 3, 2, Act::None),
	digit("three", "3", 4, 2, K(PageDown, false, false)),
	key("plus", "+", "", "Add; shift: integral", (Math, 5, 2, 1), General, Operator("+"), Template(22), Act::None),
	key("minus", "−", "", "Subtract; shift: derivative", (Math, 6, 2, 1), General, Operator("-"), Template(18), Act::None),
	key("parenleft", "(", "[ ]", "Open bracket; ctrl: [ ]", (Math, 0, 3, 1), General, Type("("), Act::None, Type("[")),
	key("parenright", ")", "{ }", "Close bracket; ctrl: { }", (Math, 1, 3, 1), General, Type(")"), Act::None, Type("{")),
	digit("zero", "0", 2, 3, Act::None),
	key("decimal", ".", "", "Decimal point", (Math, 3, 3, 1), Number, Type("."), Act::None, Act::None),
	key("negative", "(−)", "ans", "Negative; ctrl: Ans", (Math, 4, 3, 1), Number, Type("\u{2212}"), Act::None, Type("Ans")),
	key("enter", "enter", "≈", "Enter; ctrl: approximate", (Math, 5, 3, 2), General, K(Return, false, false), K(Return, true, false), Act::Approx),
	// The letter block.
	key("ee", "EE", "", "Times ten to the power", (Alpha, 0, 0, 1), Letter, Type("\u{F000}"), Act::None, Act::None),
	letter("lca", "a", "A", 1, 0, 'a'),
	letter("lcb", "b", "B", 2, 0, 'b'),
	letter("lcc", "c", "C", 3, 0, 'c'),
	letter("lcd", "d", "D", 4, 0, 'd'),
	letter("lce", "e", "E", 5, 0, 'e'),
	letter("lcf", "f", "F", 6, 0, 'f'),
	letter("lcg", "g", "G", 7, 0, 'g'),
	key("punctuationpopup", "?!▸", "", "Punctuation", (Alpha, 8, 0, 1), Letter, P(Popup::Punctuation), Act::None, Act::None),
	key("pipopup", "π▸", "", "π and other constants", (Alpha, 0, 1, 1), Letter, P(Popup::Pi), Act::None, Act::None),
	letter("lch", "h", "H", 1, 1, 'h'),
	letter("lci", "i", "I", 2, 1, 'i'),
	letter("lcj", "j", "J", 3, 1, 'j'),
	letter("lck", "k", "K", 4, 1, 'k'),
	letter("lcl", "l", "L", 5, 1, 'l'),
	letter("lcm", "m", "M", 6, 1, 'm'),
	letter("lcn", "n", "N", 7, 1, 'n'),
	key("flagpopup", "⚑", "⊞", "Flags; ctrl: Math Templates", (Alpha, 8, 1, 1), Letter, Act::Later, Act::None, P(Popup::Templates)),
	key("comma", ",", "", "Comma", (Alpha, 0, 2, 1), Letter, Type(","), Act::None, Act::None),
	letter("lco", "o", "O", 1, 2, 'o'),
	letter("lcp", "p", "P", 2, 2, 'p'),
	letter("lcq", "q", "Q", 3, 2, 'q'),
	letter("lcr", "r", "R", 4, 2, 'r'),
	letter("lcs", "s", "S", 5, 2, 's'),
	letter("lct", "t", "T", 6, 2, 't'),
	letter("lcu", "u", "U", 7, 2, 'u'),
	key("return", "↵", "", "New line", (Alpha, 8, 2, 1), Letter, Act::Newline, Act::None, Act::None),
	letter("lcv", "v", "V", 1, 3, 'v'),
	letter("lcw", "w", "W", 2, 3, 'w'),
	letter("lcx", "x", "X", 3, 3, 'x'),
	letter("lcy", "y", "Y", 4, 3, 'y'),
	letter("lcz", "z", "Z", 5, 3, 'z'),
	key("space", "space", "", "Space; ctrl: _", (Alpha, 6, 3, 2), Letter, Type(" "), Act::None, Type("_")),
];

/// The grid popups' entries, in TI's order (ui-reference 12.4).
#[rustfmt::skip]
pub fn grid(popup: Popup) -> (&'static [&'static str], usize) {
	match popup {
		Popup::Trig => (&["sin(", "cos(", "tan(", "csc(", "sec(", "cot(", "sin⁻¹(", "cos⁻¹(", "tan⁻¹(", "csc⁻¹(", "sec⁻¹(", "cot⁻¹("], 6),
		Popup::Pi => (&["π", "\u{F02F}", "∞", "\u{F03F}", "θ", "°", "ʳ", "ᵍ", "'"], 5),
		Popup::Punctuation => (&["?", "!", "$", "°", "'", "%", "\"", ":", ";", "_", "\\"], 6),
		Popup::Relations => (&[">", "<", "≠", "≥", "≤", "|"], 3),
		Popup::Symbols => (&[
			"π", "\u{F03F}", "\u{F02F}", "\u{F000}", "∞", "θ", "→", "_", "▸", "°", "ʳ",
			"ᵍ", "'", "∠", "=", "≠", "<", "≤", ">", "≥", "⁻", "+",
			"−", "*", "·", "×", "/", "÷", "^", "±", "\u{F002}", "√", "∏",
			"Σ", "∫", "!", "©", "@", "#", "$", "%", "&", "|", "\"",
			":", ";", ",", ".", "?", "(", ")", "{", "}", "[", "]",
		], 11),
		_ => (&[], 1),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn table() {
		// TI's CX II keypad file names 75 keys besides the touchpad's frame; the app draws them all.
		assert_eq!(KEYS.len(), 75);
		let mut ids: Vec<&str> = KEYS.iter().map(|k| k.id).collect();
		ids.sort_unstable();
		ids.dedup();
		assert_eq!(ids.len(), KEYS.len(), "key ids are unique");
		// No two keys share a cell.
		for (i, a) in KEYS.iter().enumerate() {
			for b in &KEYS[i + 1..] {
				let overlap =
					a.section == b.section && a.row == b.row && a.col < b.col + b.width && b.col < a.col + a.width;
				assert!(!overlap, "{} and {} overlap", a.id, b.id);
			}
		}
		// Ctrl wins over shift; letters type lower case, shift upper case.
		let a = KEYS.iter().find(|k| k.id == "lca").unwrap();
		assert_eq!(a.act(false, false), Type("a"));
		assert_eq!(a.act(true, false), Type("A"));
		assert_eq!(a.act(true, true), Act::CtrlLetter('a'));
		// Only keys whose functions the app lacks are drawn insensitive.
		let off: Vec<&str> = KEYS.iter().filter(|k| !k.available()).map(|k| k.id).collect();
		assert_eq!(off, ["home"]);
		// TI's ctrl ▲ shows the page sorter inside the screen; here the Page Sorter pane.
		assert_eq!(KEYS.iter().find(|k| k.id == "up").unwrap().ctrl, Action("show-sorter"));
		// Templates point at the palette entries they name.
		let palette = nspire_math::edit::palette();
		for (id, name) in [
			("divide", "fraction"),
			("xsquared", "square root"),
			("caret", "nth root"),
		] {
			let k = KEYS.iter().find(|k| k.id == id).unwrap();
			let Act::Template(i) = k.ctrl else { panic!("{id}") };
			assert_eq!(palette[i].name, name, "{id}");
		}
		let Act::Template(i) = KEYS.iter().find(|k| k.id == "etothex").unwrap().plain else {
			panic!()
		};
		assert_eq!(palette[i].name, "natural exponential to a power");
		for (id, name) in [("plus", "indefinite integral"), ("minus", "derivative")] {
			let Act::Template(i) = KEYS.iter().find(|k| k.id == id).unwrap().shift else {
				panic!("{id}")
			};
			assert_eq!(palette[i].name, name, "{id}");
		}
		assert_eq!(grid(Popup::Trig).0.len(), 12);
	}
}
