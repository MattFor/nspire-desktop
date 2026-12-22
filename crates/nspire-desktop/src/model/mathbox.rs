//! Notes: the Document Tools menu and Edit ▸ Color (ui-reference 12.13); the Math Box Attributes dialog's fields
//! (ui-reference 12.13, TI's resources) with the values tns-format 7.1 records for them, and what the attributes
//! change in how a box is shown and evaluated; a chem box's text.

use super::calcmenu::Item::{self, Action, Off, Separator, Sub};
use nspire_doc::apps::{App, Inline, MathBox, Notes, NotesEdit, Paragraph};
use nspire_doc::deps::{DependencyGraph, Dependent, symbols};
use nspire_doc::{Edit, PaneId, ProblemRef};
use nspire_math::format::{AngleMode, DisplayDigits, DisplaySettings};
use nspire_math::{BinaryOp, MathNode, name_key};
use std::collections::{BTreeSet, HashMap};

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

/// The fill colours of what always has one.
pub const FILLS: &[Item] = palette!("notes-fill-color");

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
		MathNode::Symbol(s) => Some((name_key(s), value)),
		MathNode::Call { name, .. } => Some((name_key(name), None)),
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

/// A math box that defines a variable each time it runs: an active one that was evaluated.
struct Definer {
	me: Dependent,
	name: String,
	pane: PaneId,
	math: MathBox,
}

/// The [`Definer`]s of a problem's Notes pages, in page order.
fn definers(problem: &ProblemRef<'_>) -> Vec<Definer> {
	let mut found = Vec::new();
	for pane in problem.pages().flat_map(|p| p.panes().collect::<Vec<_>>()) {
		let (id, Ok(App::Notes(n))) = (pane.id(), pane.app()) else {
			continue;
		};
		found.extend(n.boxes().enumerate().filter_map(|(index, m)| {
			let name = m.expr().filter(|_| m.active() && m.evaluated()).and_then(defines)?.0;
			Some(Definer {
				me: Dependent::MathBox { pane: id, index },
				name,
				pane: id,
				math: m.clone(),
			})
		}));
	}
	found
}

/// `boxes` so that each one runs after those that define what it reads; a circle starts at its first box.
fn in_order(graph: &DependencyGraph, boxes: Vec<Definer>) -> Vec<Definer> {
	let place: HashMap<&Dependent, usize> = boxes.iter().enumerate().map(|(i, b)| (&b.me, i)).collect();
	// How many boxes still give each name; its readers wait for all of them.
	let mut gives: HashMap<&str, usize> = HashMap::new();
	for b in &boxes {
		*gives.entry(&b.name).or_default() += 1;
	}
	let reads = |name: &str| -> Vec<usize> {
		let found = graph.affected(&[name]);
		let places = found.iter().filter_map(|d| place.get(d).copied());
		places.filter(|&j| boxes[j].name != name).collect()
	};
	let readers: HashMap<&str, Vec<usize>> = gives.keys().map(|&name| (name, reads(name))).collect();
	let mut waits = vec![0_usize; boxes.len()];
	readers.values().flatten().for_each(|&j| waits[j] += 1);
	let mut left: BTreeSet<usize> = (0..boxes.len()).collect();
	let mut ready: BTreeSet<usize> = left.iter().copied().filter(|&i| waits[i] == 0).collect();
	let mut order = vec![0; boxes.len()];
	for at in 0..boxes.len() {
		let Some(i) = ready.pop_first().or_else(|| left.first().copied()) else {
			break;
		};
		left.remove(&i);
		order[i] = at;
		let name = boxes[i].name.as_str();
		if let Some(n) = gives.get_mut(name) {
			*n -= 1;
			if *n > 0 {
				continue;
			}
		}
		for &j in &readers[name] {
			waits[j] -= 1;
			if waits[j] == 0 && left.contains(&j) {
				ready.insert(j);
			}
		}
	}
	let mut boxes: Vec<_> = order.into_iter().zip(boxes).collect();
	boxes.sort_by_key(|(at, _)| *at);
	boxes.into_iter().map(|(_, b)| b).collect()
}

/// The math boxes that a document runs as it opens, each after those it reads: those that define variables, once one
/// of them disagrees with what the problem stores. TI runs its boxes then, and their values win (ui-reference
/// 12.13.3). The boxes of a variable that counts on itself (`n:=n+1`) stay out: each opening would count again.
pub fn at_open(problem: &ProblemRef<'_>) -> Vec<MathBox> {
	let mut boxes = definers(problem);
	let counts: BTreeSet<String> = boxes
		.iter()
		.filter(|b| b.math.expr().is_some_and(|e| symbols(e).contains(&b.name)))
		.map(|b| b.name.clone())
		.collect();
	boxes.retain(|b| !counts.contains(&b.name));
	let vars: HashMap<String, _> = problem
		.variables()
		.into_iter()
		.map(|v| (name_key(&v.name), v.value.clone()))
		.collect();
	let agrees = |b: &Definer| {
		let Some(value) = vars.get(&b.name) else { return false };
		let given = b.math.expr().and_then(function_body).cloned().or_else(|| {
			b.math.expr().and_then(defines)?.1?;
			nspire_math::parse(&b.math.full_result()?).ok()
		});
		given.is_none() || given == nspire_math::parse(value).ok()
	};
	if boxes.iter().all(agrees) {
		return Vec::new();
	}
	let boxes = in_order(&problem.dependencies(), boxes);
	boxes.into_iter().map(|b| b.math).collect()
}

/// The math boxes of a problem's Notes pages that define a variable from one of `changed` (`b:=a+1` after `a`
/// changed) or from another such box, each after those it reads. Those in `ran` have run for this change. One that
/// gives a changed variable its value, itself or through other boxes and columns, would never settle and stays out.
pub fn followers(problem: &ProblemRef<'_>, changed: &[String], ran: &[MathBox]) -> Vec<(PaneId, MathBox)> {
	let boxes = definers(problem);
	if boxes.is_empty() {
		return Vec::new();
	}
	let graph = problem.dependencies();
	let mut gives: HashMap<Dependent, String> = boxes.iter().map(|b| (b.me.clone(), b.name.clone())).collect();
	for pane in problem.pages().flat_map(|p| p.panes().collect::<Vec<_>>()) {
		let (id, Ok(App::Lists(s))) = (pane.id(), pane.app()) else {
			continue;
		};
		gives.extend(s.columns.into_iter().enumerate().filter_map(|(column, c)| {
			let me = Dependent::Column { pane: id, column };
			Some((me, name_key(&c.formula.and(c.name)?)))
		}));
	}
	// What each variable is computed from.
	let mut from: HashMap<&str, Vec<&str>> = HashMap::new();
	for name in gives.values().map(String::as_str).collect::<BTreeSet<_>>() {
		for given in graph.affected(&[name]).iter().filter_map(|d| gives.get(d)) {
			from.entry(given).or_default().push(name);
		}
	}
	let changed: Vec<String> = changed.iter().map(|n| name_key(n)).collect();
	let mut causes: BTreeSet<&str> = changed.iter().map(String::as_str).collect();
	let mut queue: Vec<&str> = causes.iter().copied().collect();
	while let Some(name) = queue.pop() {
		for &n in from.get(name).into_iter().flatten() {
			if causes.insert(n) {
				queue.push(n);
			}
		}
	}
	let mut open: HashMap<Dependent, Definer> = boxes
		.into_iter()
		.filter(|b| !causes.contains(b.name.as_str()) && !ran.contains(&b.math))
		.map(|b| (b.me.clone(), b))
		.collect();
	let mut run: Vec<Definer> = Vec::new();
	let mut hit = graph.affected(&changed.iter().map(String::as_str).collect::<Vec<_>>());
	let (mut at, mut asked) = (0, BTreeSet::new());
	loop {
		run.extend(hit.iter().filter_map(|d| open.remove(d)));
		let Some(b) = run.get(at) else { break };
		hit = if asked.insert(b.name.clone()) {
			graph.affected(&[&b.name])
		} else {
			Vec::new()
		};
		at += 1;
	}
	let run = in_order(&graph, run);
	run.into_iter().map(|b| (b.pane, b.math)).collect()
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
/// dialog's order.
pub type Field = (&'static str, &'static str, Vec<(String, String)>);

/// The dialog's fields in TI's order.
pub fn fields() -> Vec<Field> {
	let list = |items: &[(&str, &str)]| {
		items
			.iter()
			.map(|(t, v)| ((*t).to_owned(), (*v).to_owned()))
			.collect::<Vec<_>>()
	};
	let digits = std::iter::once("Auto".to_owned())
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
				("None", "0"),
				("\u{25b8}", "1"),
				("=", "2"),
				("\u{2260}", "3"),
				("\u{2248}", "4"),
				("\u{2245}", "5"),
				("\u{21d2}", "6"),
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
		Some("0") => "",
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
	let changed: BTreeSet<String> = changed.iter().map(|n| name_key(n)).collect();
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
				MathNode::Symbol(s) if changed.contains(&name_key(s)) && !own.contains(m) => {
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
		assert_eq!(follow(&["A"], &[]), ["b:=a+1", "c:=b+f(1)", "v:=u+a", "u:=v+1"]);
		assert_eq!(follow(&["b"], &[]), ["c:=b+f(1)"]);
		assert_eq!(follow(&["l"], &[]), ["s:=sum(l)"]);
		// Boxes run once for a change, and not when they lead back to it.
		assert_eq!(follow(&["A"], &[math("b:=a+1")]), ["c:=b+f(1)", "v:=u+a", "u:=v+1"]);
		assert!(follow(&["m"], &[]).is_empty() && follow(&["u"], &[]).is_empty());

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
		assert_eq!((value("symbol", "None"), symbol(Some("0"))), (Some("0"), ""));
		// The values seen in TI's files: 0, 1, 2, 14, 16.
		assert_eq!(value("digits", "Auto"), Some("0"));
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
