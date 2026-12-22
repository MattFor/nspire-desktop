//! Notes: the Document Tools menu and Edit ▸ Color (ui-reference 12.13); the Math Box Attributes dialog's fields
//! (ui-reference 12.13, TI's resources) with the values tns-format 7.1 records for them, and what the attributes
//! change in how a box is shown and evaluated; a chem box's text.

use super::calcmenu::Item::{self, Action, Off, Separator, Sub};
use nspire_doc::apps::{App, Inline, MathBox, Notes, NotesEdit, Paragraph};
use nspire_doc::deps::{Dependent, symbols};
use nspire_doc::{Edit, PaneId, ProblemRef};
use nspire_math::format::{AngleMode, DisplayDigits, DisplaySettings};
use nspire_math::{BinaryOp, MathNode};
use std::collections::BTreeSet;

/// TI's fifteen colours in its palette's order (`nspire_doc::apps::PALETTE`), each running `win.<action>` with the
/// colour's name; items before them come first.
macro_rules! palette {
	($action:literal $(, $last:expr)*) => {
		&[
			Action("Navy", concat!($action, "::Navy")),
			Action("Blue", concat!($action, "::Blue")),
			Action("Brown", concat!($action, "::Brown")),
			Action("Red", concat!($action, "::Red")),
			Action("Magenta", concat!($action, "::Magenta")),
			Action("Green", concat!($action, "::Green")),
			Action("Dodger Blue", concat!($action, "::Dodger Blue")),
			Action("Orange", concat!($action, "::Orange")),
			Action("Yellow", concat!($action, "::Yellow")),
			Action("White", concat!($action, "::White")),
			Action("Light Gray", concat!($action, "::Light Gray")),
			Action("Medium Gray", concat!($action, "::Medium Gray")),
			Action("Gray", concat!($action, "::Gray")),
			Action("Dark Gray", concat!($action, "::Dark Gray")),
			Action("Black", concat!($action, "::Black")),
			$($last,)*
		]
	};
}

/// Text colours, as Edit ▸ Color ▸ Text Color lists them.
pub const TEXT_COLORS: &[Item] = palette!("notes-text-color");

/// Fill colours: the fifteen colours, then `None`, as Edit ▸ Color ▸ Fill Color lists them (ui-reference 12.13.1).
pub const FILL_COLORS: &[Item] = palette!("notes-fill-color", Action("None", "notes-fill-color::None"));

/// Line colours, as Edit ▸ Color ▸ Line Color lists them.
pub const LINE_COLORS: &[Item] = palette!("line-color");

/// Edit ▸ Color in TI's order. Line colour is for graphs; on text TI disables it.
pub const COLOR: &[Item] = &[
	Sub("Fill Color", FILL_COLORS),
	Sub("Line Color", LINE_COLORS),
	Sub("Text Color", TEXT_COLORS),
];

/// The Notes Document Tools menu in TI's order (ui-reference 12.13). Items the app does not have yet are shown
/// insensitive. The Format menu ends with the format bar's bold … subscript, which TI has on the bar only.
const MENU: &[Item] = &[
	Sub("Actions", ACTIONS),
	Sub(
		"Templates",
		&[
			Action("Q&A", "notes-template-qa"),
			Action("Proof", "notes-template-proof"),
			Action("Default", "notes-template-default"),
			Action("Hide Answer (Q&A)", "notes-hide-answer"),
		],
	),
	Sub(
		"Insert",
		&[
			Action("Math Box", "notes-math-box"),
			Action("Chem Box", "notes-chem-box"),
			Sub(
				"Shape",
				&[
					Action("Angle", "notes-shape::Angle"),
					Action("Triangle", "notes-shape::Triangle"),
					Action("Circle", "notes-shape::Circle"),
					Action("Line", "notes-shape::Line"),
					Action("Segment", "notes-shape::Segment"),
					Action("Ray", "notes-shape::Ray"),
					Action("Vector", "notes-shape::Vector"),
				],
			),
			Sub(
				"Comment",
				&[
					Action("Teacher", "notes-comment::Teacher"),
					Action("Reviewer", "notes-comment::Reviewer"),
				],
			),
			Action("Slider", "notes-slider"),
		],
	),
	Sub(
		"Format",
		&[
			Action("Format text...", "notes-format-text"),
			Off("Line color"),
			Sub("Fill color", FILL_COLORS),
			Sub("Text color", TEXT_COLORS),
			Separator,
			Action("Bold text", "notes-bold"),
			Action("Italic text", "notes-italic"),
			Action("Underline text", "notes-underline"),
			Action("Strikethrough", "notes-strike"),
			Action("Superscript", "notes-superscript"),
			Action("Subscript", "notes-subscript"),
		],
	),
	Sub(
		"Math Box Options",
		&[
			Action("Math Box Attributes...", "notes-math-attributes"),
			Separator,
			Action("Show Warning Info...", "notes-show-warning"),
			Action("Show Error...", "notes-show-error"),
		],
	),
	Sub("Calculations", super::calcmenu::CALCULATIONS),
];

/// The Templates menu while the answer is hidden: TI changes the last label.
const TEMPLATES_HIDDEN: Item = Sub(
	"Templates",
	&[
		Action("Q&A", "notes-template-qa"),
		Action("Proof", "notes-template-proof"),
		Action("Default", "notes-template-default"),
		Action("Show Answer (Q&A)", "notes-hide-answer"),
	],
);

/// The menu of a Notes page whose answer is `hidden` or not.
pub fn menu(hidden: bool) -> Vec<Item> {
	let mut menu = MENU.to_vec();
	if hidden {
		menu[1] = TEMPLATES_HIDDEN;
	}
	menu
}

/// The variable or function a definition (`a:=5`, `5→a`, `Define f(x)=x`) names, in lower case, and the value a math
/// box shows for it (`None`: `Done`). `None` for any other expression.
pub fn defines(n: &MathNode) -> Option<(String, Option<&MathNode>)> {
	let (target, value) = match n {
		MathNode::Binary {
			op: BinaryOp::Assign,
			lhs,
			rhs,
		} => (lhs, Some(&**rhs)),
		MathNode::Binary {
			op: BinaryOp::Store,
			lhs,
			rhs,
		} => (rhs, Some(&**lhs)),
		MathNode::Define { target, .. } => (target, None),
		_ => return None,
	};
	match &**target {
		MathNode::Symbol(s) => Some((s.to_lowercase(), value)),
		MathNode::Call { name, .. } => Some((name.to_lowercase(), None)),
		_ => None,
	}
}

/// What a box that defines a function (`f(x):=x^2`) says the function is.
fn function_body(n: &MathNode) -> Option<&MathNode> {
	let (target, body) = match n {
		MathNode::Binary {
			op: BinaryOp::Assign,
			lhs,
			rhs,
		} => (lhs, rhs),
		MathNode::Binary {
			op: BinaryOp::Store,
			lhs,
			rhs,
		} => (rhs, lhs),
		MathNode::Define { target, body, .. } => (target, body),
		_ => return None,
	};
	matches!(**target, MathNode::Call { .. }).then_some(body)
}

/// What a math box shows without storing again: a definition's value, any other expression itself; `None` for a
/// definition that shows `Done` or counts on its own variable.
pub fn shown(n: MathNode) -> Option<MathNode> {
	match defines(&n) {
		Some((name, value)) => value.filter(|v| !symbols(v).contains(&name)).cloned(),
		None => Some(n),
	}
}

/// The math boxes that a document runs as it opens, in page order: those that define variables, once one of them
/// disagrees with what the problem stores. TI runs its boxes then, and their values win (ui-reference 12.13.3). The
/// boxes of a variable that counts on itself (`n:=n+1`) stay out: each opening would count again.
pub fn at_open(problem: &ProblemRef<'_>) -> Vec<MathBox> {
	let notes = problem.pages().flat_map(|p| p.panes().collect::<Vec<_>>());
	let notes = notes.filter_map(|p| match p.app() {
		Ok(App::Notes(n)) => Some(n),
		_ => None,
	});
	let mut boxes: Vec<(String, MathBox)> = notes
		.flat_map(|n| {
			let run = n.boxes().filter(|m| m.active() && m.evaluated());
			run.filter_map(|m| Some((defines(m.expr()?)?.0, m.clone())))
				.collect::<Vec<_>>()
		})
		.collect();
	let counts: BTreeSet<String> = boxes
		.iter()
		.filter(|(name, m)| m.expr().is_some_and(|e| symbols(e).contains(name)))
		.map(|(name, _)| name.clone())
		.collect();
	boxes.retain(|(name, _)| !counts.contains(name));
	let vars = problem.variables();
	let agrees = |(name, m): &(String, MathBox)| {
		let Some(v) = vars.iter().find(|v| v.name.to_lowercase() == *name) else {
			return false;
		};
		let given = m.expr().and_then(function_body).cloned().or_else(|| {
			m.expr().and_then(defines)?.1?;
			nspire_math::parse(&m.full_result()?).ok()
		});
		given.is_none() || given == nspire_math::parse(&v.value).ok()
	};
	if boxes.iter().all(agrees) {
		return Vec::new();
	}
	boxes.into_iter().map(|(_, m)| m).collect()
}

/// The math boxes of a problem's Notes pages that define a variable from one of `changed` (`b:=a+1` after `a`
/// changed), in page order. Only active boxes that were evaluated count. One that its own variable leads back to
/// (`n:=n+a`) would never settle: it runs once, and not again while it is in `ran`.
pub fn followers(problem: &ProblemRef<'_>, changed: &[String], ran: &[MathBox]) -> Vec<(PaneId, MathBox)> {
	let (mut boxes, mut columns) = (Vec::new(), Vec::new());
	for page in problem.pages() {
		for pane in page.panes() {
			match pane.app() {
				Ok(App::Notes(n)) => {
					boxes.extend(n.boxes().enumerate().filter_map(|(index, m)| {
						let name = m.expr().filter(|_| m.active() && m.evaluated()).and_then(defines)?.0;
						let me = Dependent::MathBox { pane: pane.id(), index };
						Some((me, name, pane.id(), m.clone()))
					}));
				}
				Ok(App::Lists(s)) => columns.extend(s.columns.into_iter().enumerate().filter_map(|(column, c)| {
					let me = Dependent::Column {
						pane: pane.id(),
						column,
					};
					Some((me, c.formula.and(c.name)?.to_lowercase()))
				})),
				_ => {}
			}
		}
	}
	if boxes.is_empty() {
		return Vec::new();
	}
	let graph = problem.dependencies();
	let affected = |names: &BTreeSet<String>| graph.affected(&names.iter().map(String::as_str).collect::<Vec<_>>());
	let hit = affected(&changed.iter().cloned().collect());
	let settles = |me: &Dependent, name: &str| {
		let mut names = BTreeSet::from([name.to_owned()]);
		loop {
			let next = affected(&names);
			if next.contains(me) {
				return false;
			}
			let known = names.len();
			names.extend(boxes.iter().filter(|b| next.contains(&b.0)).map(|b| b.1.clone()));
			names.extend(columns.iter().filter(|c| next.contains(&c.0)).map(|c| c.1.clone()));
			if names.len() == known {
				return true;
			}
		}
	};
	let run: Vec<bool> = boxes
		.iter()
		.map(|(me, name, _, m)| hit.contains(me) && (!ran.contains(m) || settles(me, name)))
		.collect();
	boxes
		.into_iter()
		.zip(run)
		.filter(|(_, run)| *run)
		.map(|((_, _, pane, m), _)| (pane, m))
		.collect()
}

/// The Notes Actions menu in TI's order (ui-reference 12.13).
pub const ACTIONS: &[Item] = &[
	Action("Evaluate (Enter)", "notes-evaluate"),
	Action("Approximate (Ctrl+Enter)", "notes-approximate"),
	Action("Evaluate & Replace", "notes-evaluate-replace"),
	Separator,
	Action("Deactivate", "notes-deactivate"),
	Action("Deactivate All", "notes-deactivate-all"),
	Action("Activate", "notes-activate"),
	Action("Activate All", "notes-activate-all"),
];

/// One field of the dialog: the `mbox/attr` attribute, TI's label and its choices as (text, saved value), in the
/// dialog's order. Choices whose saved value is not recorded are left out (`None` and `≡` of Insert Symbol).
pub type Field = (&'static str, &'static str, Vec<(String, String)>);

/// The dialog's fields in TI's order.
pub fn fields() -> Vec<Field> {
	let list = |items: &[(&str, &str)]| {
		items
			.iter()
			.map(|(t, v)| ((*t).to_owned(), (*v).to_owned()))
			.collect::<Vec<_>>()
	};
	let digits = std::iter::once("Use Document Settings".to_owned())
		.chain(std::iter::once("Float".to_owned()))
		.chain((1..=12).map(|n| format!("Float {n}")))
		.chain((0..=12).map(|n| format!("Fix {n}")))
		.enumerate()
		// The saved value is the list position, 0 being the document's setting.
		.map(|(i, t)| (t, i.to_string()))
		.collect();
	let switch = [("Enabled", "true"), ("Disabled", "false")];
	vec![
		(
			"iomode",
			"Input & Output:",
			list(&[
				("Show Input & Output", "1"),
				("Hide Input", "2"),
				("Hide Output", "3"),
				("No Calculation", "4"),
			]),
		),
		(
			"symbol",
			"Insert Symbol:",
			list(&[
				("\u{21d2}", "6"),
				("\u{25b8}", "1"),
				("=", "2"),
				("\u{2260}", "3"),
				("\u{2245}", "5"),
				("\u{2248}", "4"),
			]),
		),
		("digits", "Display Digits:", digits),
		(
			"angle",
			"Angle:",
			list(&[("Auto", "0"), ("Radian", "1"), ("Degree", "2"), ("Gradian", "3")]),
		),
		("wrap", "Wrap expressions:", list(&switch)),
		("warn", "Show warning:", list(&switch)),
	]
}

/// TI's default value of an attribute.
pub fn default(name: &str) -> &'static str {
	match name {
		"iomode" | "symbol" => "1",
		"wrap" | "warn" => "true",
		_ => "0",
	}
}

/// The symbol shown between input and result for a saved `symbol` value; `▸` for values not recorded.
pub fn symbol(value: Option<&str>) -> &'static str {
	match value {
		Some("2") => "=",
		Some("3") => "\u{2260}",
		Some("4") => "\u{2248}",
		Some("5") => "\u{2245}",
		Some("6") => "\u{21d2}",
		_ => "\u{25b8}",
	}
}

/// The document's settings with a box's own Display Digits and Angle (`0`, or a value not recorded, keeps the
/// document's).
pub fn box_settings(mut doc: DisplaySettings, digits: Option<&str>, angle: Option<&str>) -> DisplaySettings {
	match digits.and_then(|d| d.trim().parse::<u8>().ok()) {
		Some(1) => doc.digits = DisplayDigits::Float,
		Some(n @ 2..=13) => doc.digits = DisplayDigits::FloatN(n - 1),
		Some(n @ 14..=26) => doc.digits = DisplayDigits::Fix(n - 14),
		_ => {}
	}
	match angle {
		Some("1") => doc.angle = AngleMode::Radian,
		Some("2") => doc.angle = AngleMode::Degree,
		Some("3") => doc.angle = AngleMode::Gradian,
		_ => {}
	}
	doc
}

/// The math boxes that gave a variable of `changed` its value (`a:=5`, `5→a`) before something else did, with the
/// variable's name: TI leaves only the name in them (ui-reference 12.13.2). `own` are the boxes whose run made the
/// change.
pub fn overtaken(problem: &ProblemRef<'_>, changed: &[String], own: &[MathBox]) -> Vec<(PaneId, MathBox, String)> {
	let changed: BTreeSet<String> = changed.iter().map(|n| n.to_lowercase()).collect();
	let mut found = Vec::new();
	for pane in problem.pages().flat_map(|p| p.panes().collect::<Vec<_>>()) {
		let Ok(App::Notes(n)) = pane.app() else { continue };
		found.extend(n.boxes().filter_map(|m| {
			let expr = m.expr().filter(|_| m.active() && m.evaluated())?;
			let target = match expr {
				MathNode::Binary {
					op: BinaryOp::Assign,
					lhs: target,
					..
				}
				| MathNode::Binary {
					op: BinaryOp::Store,
					rhs: target,
					..
				} => target,
				_ => return None,
			};
			match &**target {
				MathNode::Symbol(s) if changed.contains(&s.to_lowercase()) && !own.contains(m) => {
					Some((pane.id(), m.clone(), s.clone()))
				}
				_ => None,
			}
		}));
	}
	found
}

/// The edits that put the second box of each pair where the first one stands.
pub fn swap(problem: &ProblemRef<'_>, swaps: &[(MathBox, MathBox)]) -> Vec<Edit> {
	fn part(notes: &Notes, swaps: &[(MathBox, MathBox)]) -> Vec<NotesEdit> {
		let changed = notes.paragraphs.iter().enumerate().filter_map(|(index, p)| {
			let mut items = p.items.clone();
			let mut any = false;
			for i in &mut items {
				if let Inline::Math(m) = i
					&& let Some((_, new)) = swaps.iter().find(|(old, _)| old == m)
				{
					*m = new.clone();
					any = true;
				}
			}
			any.then(|| NotesEdit::SetParagraph {
				index,
				paragraph: Paragraph::new(items),
			})
		});
		changed.collect()
	}
	let mut edits = Vec::new();
	for pane in problem.pages().flat_map(|p| p.panes().collect::<Vec<_>>()) {
		let Ok(App::Notes(n)) = pane.app() else { continue };
		let answer = n.answer.iter().flat_map(|a| part(a, swaps));
		let all = part(&n, swaps)
			.into_iter()
			.chain(answer.map(|e| NotesEdit::Answer(Box::new(e))));
		edits.extend(all.map(|edit| Edit::Notes { pane: pane.id(), edit }));
	}
	edits
}

/// A chem box's text as TI shows what was typed (ui-reference 12.13): digits as subscripts, one space either side
/// of `+`. Text already in that form stays as it is.
pub fn chem_text(typed: &str) -> String {
	let mut out = String::new();
	for c in typed.chars() {
		match c {
			// Only a count after an element, a bracket or another count; a leading digit is a coefficient.
			'0'..='9'
				if out
					.chars()
					.last()
					.is_some_and(|p| p.is_alphabetic() || matches!(p, ')' | ']' | '\u{2080}'..='\u{2089}')) =>
			{
				out.extend(char::from_u32(0x2080 + u32::from(c) - u32::from('0')));
			}
			'+' => {
				out.truncate(out.trim_end_matches(' ').len());
				out.push_str(" + ");
			}
			' ' if out.ends_with(" + ") => {}
			c => out.push(c),
		}
	}
	out
}

/// The messages of the warnings a box's stored result came with, a line each.
pub fn warnings(m: &nspire_doc::apps::MathBox) -> Option<String> {
	let lines: Vec<String> = m
		.warnings()
		.into_iter()
		.map(|code| {
			let known = nspire_cas::error::WARNINGS.iter().find(|(c, _)| u32::from(*c) == code);
			known.map_or_else(|| format!("Warning {code}"), |(_, text)| (*text).to_owned())
		})
		.collect();
	(!lines.is_empty()).then(|| lines.join("\n"))
}

/// What TI says instead of evaluating a math box that edits a program, locks a variable, clears the one-letter
/// variables, or defines something that is not `name=` or `name(…)=` **\[TI\]**.
pub fn notice(text: &str) -> Option<&'static str> {
	// Neither strings nor a comment hold commands.
	let code = text.split('\u{a9}').next().unwrap_or_default();
	let code: Vec<&str> = code.split('"').step_by(2).collect();
	let code = code.join("\"\"").to_lowercase();
	let words: Vec<&str> = code
		.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '\\'))
		.filter(|w| !w.is_empty())
		.collect();
	for w in &words {
		match *w {
			"prgm" | "endprgm" => return Some("Notes does not support editing programs. Use Program Editor."),
			"lock" | "unlock" => {
				return Some("Notes does not support executing Lock or Unlock commands. Use Calculator instead.");
			}
			"clearaz" => return Some("Notes does not support executing ClearAZ command. Use Calculator instead."),
			_ => {}
		}
	}
	let rest = code.trim_start().strip_prefix("define ")?.trim_start();
	let rest = ["libpub ", "libpriv "]
		.iter()
		.find_map(|p| rest.strip_prefix(p))
		.unwrap_or(rest)
		.trim_start();
	let after = rest.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '.');
	let named = after.len() < rest.len() && !rest.starts_with(|c: char| c.is_ascii_digit());
	let defined = named && after.trim_start().starts_with(['=', '(']);
	(!defined).then_some(
		"This syntax for defining variables is not supported in Notes math boxes. Use Calculator or a user-defined \
		 program instead.",
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn notices_name_what_a_box_does_not_run() {
		for (text, says) in [
			("Define p()=Prgm:Disp 1:EndPrgm", "editing programs"),
			("Lock a", "Lock or Unlock"),
			("unLock a", "Lock or Unlock"),
			("ClearAZ", "ClearAZ"),
			("Define 5=a", "This syntax"),
			("Define a", "This syntax"),
		] {
			assert!(notice(text).is_some_and(|n| n.contains(says)), "{text}");
		}
		for text in [
			"a:=5",
			"Define a=5",
			"Define LibPub f(x)=x^2",
			"Define f(x)=Func:Return x:EndFunc",
			"lock1+2",
			"\"Lock a\"",
			"1+1\u{a9}Lock a",
			"",
		] {
			assert_eq!(notice(text), None, "{text}");
		}
	}

	#[test]
	fn boxes_that_define_from_a_changed_variable() {
		use nspire_doc::apps::{Inline, ListsEdit, NewApp, NotesEdit, Paragraph};
		use nspire_doc::sym::{VarKind, Variable};
		use nspire_doc::{Document, Edit, PageId};
		let parse = |t: &str| nspire_math::parse(t).unwrap();
		let defined = |t: &str| defines(&parse(t)).map(|(n, v)| (n, v.map(nspire_math::to_linear)));
		assert_eq!(defined("A:=5+1"), Some(("a".into(), Some("5+1".into()))));
		assert_eq!(defined("7→c"), Some(("c".into(), Some("7".into()))));
		assert_eq!(defined("Define f(x)=x^2"), Some(("f".into(), None)));
		assert_eq!(defined("f(x):=x^2"), Some(("f".into(), None)));
		assert_eq!(defined("a+1"), None);
		assert_eq!(shown(parse("a:=5")), Some(parse("5")));
		assert_eq!(shown(parse("a+1")), Some(parse("a+1")));
		assert_eq!(shown(parse("a:=a+1")), None);

		let mut d = Document::new(NewApp::Notes);
		let pane = PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		};
		let one = MathNode::int(1);
		let math = |t: &str| MathBox::from_text(t).with_result(&one, &one, false);
		let boxed = |t: &str| Inline::Math(math(t));
		let texts = [
			"b:=a+1",
			"b*2",
			"c:=b+f(1)",
			"a:=a+1",
			"s:=sum(l)",
			"t:=sum(m)",
			"u:=v+1",
			"v:=u+a",
		];
		let mut items: Vec<Inline> = texts.iter().map(|t| boxed(t)).collect();
		// A box never evaluated and a deactivated one define nothing.
		items.push(Inline::Math(MathBox::from_text("w:=a")));
		if let Inline::Math(m) = boxed("x:=a") {
			items.push(Inline::Math(m.with_active(false)));
		}
		let paragraph = Paragraph::new(items);
		let edit = NotesEdit::SetParagraph { index: 0, paragraph };
		d.apply(Edit::Notes { pane, edit }).unwrap();
		let mut f = Variable::new("f", VarKind::Function, "a*x");
		f.params = Some("x".into());
		d.apply(Edit::SetVariable {
			problem: 0,
			variable: f,
		})
		.unwrap();
		// Column m reads t, and t reads m.
		let at = PageId { problem: 0, page: 1 };
		d.apply(Edit::AddPage {
			at,
			app: Some(NewApp::Lists),
		})
		.unwrap();
		let sheet = PaneId {
			problem: 0,
			page: 1,
			pane: 0,
		};
		for edit in [
			ListsEdit::SetColumnFormula {
				column: 0,
				formula: Some("=t+{1,2}".into()),
			},
			ListsEdit::SetColumnName {
				column: 0,
				name: Some("m".into()),
			},
		] {
			d.apply(Edit::Lists { pane: sheet, edit }).unwrap();
		}
		let follow = |names: &[&str], ran: &[MathBox]| -> Vec<String> {
			let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
			let boxes = followers(&d.problem(0).unwrap(), &names, ran);
			boxes.into_iter().map(|(_, m)| m.text().to_owned()).collect()
		};
		assert_eq!(follow(&["A"], &[]), ["b:=a+1", "c:=b+f(1)", "a:=a+1", "v:=u+a"]);
		assert_eq!(follow(&["b"], &[]), ["c:=b+f(1)"]);
		assert_eq!(follow(&["l"], &[]), ["s:=sum(l)"]);
		// Boxes that lead back to themselves run once.
		let ran: Vec<MathBox> = texts.iter().map(|t| math(t)).collect();
		assert_eq!(follow(&["A"], &ran), ["b:=a+1", "c:=b+f(1)"]);
		assert!(follow(&["m"], &ran).is_empty() && follow(&["u"], &ran).is_empty());

		// The document has no b yet: its boxes run as it opens, without those that count on themselves.
		let opens = |d: &Document| -> Vec<String> {
			let boxes = at_open(&d.problem(0).unwrap());
			boxes.into_iter().map(|m| m.text().to_owned()).collect()
		};
		assert_eq!(
			opens(&d),
			["b:=a+1", "c:=b+f(1)", "s:=sum(l)", "t:=sum(m)", "u:=v+1", "v:=u+a"]
		);
		let set = |d: &mut Document, names: &[&str], value: &str| {
			for n in names {
				let variable = Variable::new(n, VarKind::Number, value);
				d.apply(Edit::SetVariable { problem: 0, variable }).unwrap();
			}
		};
		set(&mut d, &["b", "c", "s", "t", "u", "v"], "1");
		assert!(opens(&d).is_empty(), "the variables hold what the boxes gave");
		set(&mut d, &["c"], "2");
		assert_eq!(opens(&d).len(), 6);

		// The boxes that gave a changed variable its value, without the one that changed it.
		let problem = d.problem(0).unwrap();
		let old = |names: &[&str], own: &[MathBox]| -> Vec<String> {
			let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
			let boxes = overtaken(&problem, &names, own);
			boxes
				.into_iter()
				.map(|(_, m, name)| format!("{} {name}", m.text()))
				.collect()
		};
		assert_eq!(old(&["B", "x", "w"], &[]), ["b:=a+1 b"]);
		let (_, b, _) = overtaken(&problem, &["b".into()], &[]).remove(0);
		assert!(old(&["b"], std::slice::from_ref(&b)).is_empty());
		let edits = swap(&problem, &[(b.clone(), b.with_text("b"))]);
		assert_eq!(edits.len(), 1);
		d.apply(edits.into_iter().next().unwrap()).unwrap();
		let Ok(App::Notes(n)) = d.pane(pane).unwrap().app() else {
			panic!("Notes")
		};
		let texts: Vec<_> = n.boxes().map(MathBox::text).collect();
		assert!(texts.contains(&"b") && !texts.contains(&"b:=a+1"), "{texts:?}");
	}

	#[test]
	fn menus_follow_ti() {
		let labels = |items: &[Item]| items.iter().map(Item::label).collect::<Vec<_>>();
		assert_eq!(
			labels(MENU),
			[
				"Actions",
				"Templates",
				"Insert",
				"Format",
				"Math Box Options",
				"Calculations"
			]
		);
		for (hidden, last) in [(false, "Hide Answer (Q&A)"), (true, "Show Answer (Q&A)")] {
			let Sub("Templates", items) = menu(hidden)[1] else {
				panic!("Templates")
			};
			assert_eq!(labels(items), ["Q&A", "Proof", "Default", last]);
		}
		// The palettes name TI's colours in the document model's order, each with its own target.
		let names: Vec<&str> = nspire_doc::apps::PALETTE.iter().map(|p| p.0).collect();
		assert_eq!(labels(TEXT_COLORS), names);
		assert_eq!(labels(&FILL_COLORS[..15]), names);
		assert_eq!(FILL_COLORS[15].label(), "None", "TI lists None last");
		for (items, action) in [(TEXT_COLORS, "notes-text-color"), (FILL_COLORS, "notes-fill-color")] {
			for i in items {
				let Action(label, a) = i else { panic!("{i:?}") };
				assert_eq!(*a, format!("{action}::{label}"));
			}
		}
		assert_eq!(labels(COLOR), ["Fill Color", "Line Color", "Text Color"]);
	}

	#[test]
	fn actions_in_tis_order() {
		let labels: Vec<&str> = ACTIONS
			.iter()
			.filter(|i| !matches!(i, Separator))
			.map(Item::label)
			.collect();
		assert_eq!(
			labels,
			[
				"Evaluate (Enter)",
				"Approximate (Ctrl+Enter)",
				"Evaluate & Replace",
				"Deactivate",
				"Deactivate All",
				"Activate",
				"Activate All"
			]
		);
		assert!(matches!(ACTIONS[3], Separator));
	}

	#[test]
	fn chem_text_as_ti_shows_it() {
		assert_eq!(chem_text("H2O+O2"), "H\u{2082}O + O\u{2082}");
		assert_eq!(chem_text("H\u{2082}O + O\u{2082}"), "H\u{2082}O + O\u{2082}");
		assert_eq!(chem_text("CO2  +  H2O"), "CO\u{2082} + H\u{2082}O");
		assert_eq!(chem_text("C6H12O6"), "C\u{2086}H\u{2081}\u{2082}O\u{2086}");
		assert_eq!(chem_text("Na+"), "Na + ");
		// A digit that does not follow an element or a bracket is a coefficient and stays as typed.
		assert_eq!(chem_text("2H2+O2"), "2H\u{2082} + O\u{2082}");
		assert_eq!(chem_text("Ca(OH)2"), "Ca(OH)\u{2082}");
	}

	#[test]
	fn values_as_tns_format_records_them() {
		let f = fields();
		let names: Vec<&str> = f.iter().map(|(n, _, _)| *n).collect();
		assert_eq!(names, ["iomode", "symbol", "digits", "angle", "wrap", "warn"]);
		let value = |name: &str, text: &str| {
			f.iter()
				.find(|(n, _, _)| *n == name)
				.and_then(|(_, _, c)| c.iter().find(|(t, _)| t == text))
				.map(|(_, v)| v.as_str())
		};
		assert_eq!(value("iomode", "No Calculation"), Some("4"));
		assert_eq!(value("symbol", "\u{2248}"), Some("4"));
		assert_eq!(value("symbol", "None"), None, "its saved value is not recorded");
		// The values seen in TI's files: 0, 1, 2, 14, 16.
		assert_eq!(value("digits", "Use Document Settings"), Some("0"));
		assert_eq!(value("digits", "Float"), Some("1"));
		assert_eq!(value("digits", "Float 1"), Some("2"));
		assert_eq!(value("digits", "Float 12"), Some("13"));
		assert_eq!(value("digits", "Fix 0"), Some("14"));
		assert_eq!(value("digits", "Fix 2"), Some("16"));
		assert_eq!(value("digits", "Fix 12"), Some("26"));
		assert_eq!(value("angle", "Gradian"), Some("3"));
		assert_eq!(value("warn", "Disabled"), Some("false"));
		for (name, _, choices) in &f {
			assert!(choices.iter().any(|(_, v)| *v == default(name)), "{name}");
		}
		for v in ["1", "2", "3", "4", "5", "6"] {
			assert_eq!(value("symbol", symbol(Some(v))), Some(v));
		}
	}

	#[test]
	fn digits_and_angle_override_the_document() {
		let doc = DisplaySettings::default();
		assert_eq!(box_settings(doc, Some("0"), Some("0")), doc);
		let s = box_settings(doc, Some("16"), Some("2"));
		assert_eq!((s.digits, s.angle), (DisplayDigits::Fix(2), AngleMode::Degree));
		assert_eq!(box_settings(doc, Some("2"), None).digits, DisplayDigits::FloatN(1));
		assert_eq!(box_settings(doc, Some("1"), None).digits, DisplayDigits::Float);
		assert_eq!(box_settings(doc, Some("99"), Some("9")), doc);
	}
}
