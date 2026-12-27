//! Question pages (`TI.QuestionApp`, spec section 7.9): what a student sees and answers. Authoring is Teacher
//! Software and not here; an edit only stores or clears the student's response, as TI 6.3 saves it **[TI]**:
//! the response in `qn:srsp/qn:frsp` (`choice(2)`, `choices({1,3})`, `text("green")`) and in hidden variables of
//! the problem named in `qn:vinfo/qn:vnam` (`{2}`, `{1,3}`, `"green"`). `qn:rfmt` is the response with those names
//! in place of the values. A question answered in boxes has a variable for each box:
//! `promptexpression(…);steps({…});expression(…)`, `equation(y=…);equation(y=…)`, `point(…,…);point(…,…)`,
//! `list({…},"list1")`, where `_` is an empty box. A list question also ends with a spreadsheet (`qn:wdgt` of type
//! `tabulator`), which holds the same values in its cells: TI's software shows and changes those.

use nspire_math::eval::{self, NoEnvironment, Value};
use nspire_math::format::{CalculationMode, DisplaySettings};

use super::lists::{self, Cell, Column, ColumnKind, ListsEdit, Spreadsheet, list_items};
use super::notes::{ImageRef, Looks, r2d_pictures, r2d_styled_text};
use crate::sym::{FLAG_HIDDEN, VarKind, Variable};
use crate::xml::{Element, Node, Ns};
use crate::{Error, structure};

mod image;

pub use image::{ImageQuestion, Spot, SpotKind};

/// A question.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
	/// The template (`tmpl`).
	pub template: Option<String>,
	/// The question type.
	pub kind: QuestionKind,
	/// The question text.
	pub prompt: String,
	/// The colours, bold, subscripts … of its parts.
	pub looks: Looks,
	/// The pictures in the text, each with its line.
	pub pictures: Vec<(usize, ImageRef)>,
	/// The choices of a multiple-choice question.
	pub choices: Vec<Choice>,
	/// The boxes of a question answered in boxes: expression, number, equation, points and lists.
	pub fields: Vec<Field>,
	/// Accepted answers the teacher stored, for Check Answer: a word, an expression, `x,y` of a point.
	pub accepted: Vec<String>,
	/// How far a number may be from the accepted one (`qn:tolr`).
	pub tolerance: f64,
	/// `eqve`: an answer equivalent to an accepted one is right too.
	pub equivalent: bool,
	/// `sywk`: the student shows the steps.
	pub show_work: bool,
	/// The boxes for steps of the work, shown or not (`stno`).
	pub steps: usize,
	/// `type="2"` of an equation: `f(x)=` instead of `y=`.
	pub function: bool,
	/// `type="2"` of a points question: the student drops the points on a graph.
	pub dropped: bool,
	/// `show`: a dropped point shows its coordinates.
	pub show_labels: bool,
	/// The teacher allows Check Answer (`qn:schk`, a self-check document).
	pub self_check: bool,
	/// The student's response as TI stores it (`qn:srsp/qn:frsp`), if any.
	pub response: Option<String>,
	/// The first hidden variable holding the response (`qn:vinfo/qn:vnam`), once the question has one.
	pub variable: Option<String>,
	/// The picture and its places of an image question.
	pub image: Option<ImageQuestion>,
}

/// The type of a question: the body element of `qn:ques`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionKind {
	/// `qn:mltc type="1"`: one choice.
	MultipleChoice,
	/// `qn:mltc type="2"`: several choices.
	MultipleResponse,
	/// `qn:open`.
	Open,
	/// `qn:expn eval="1"`.
	Expression,
	/// `qn:expn eval="3"`.
	Number,
	/// `qn:equa`.
	Equation,
	/// `qn:chem`.
	Chemistry,
	/// `qn:coor`.
	Coordinates,
	/// `qn:list`.
	Lists,
	/// Anything else (the element's local name), such as an image question (`qn:scrp`, see [`Question::image`]).
	Other(String),
}

/// What a box of a question is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldRole {
	/// The teacher's starting expression or equation: shown, not typed.
	Start,
	/// A step of the student's work.
	Step,
	/// An answer.
	Answer,
}

/// One box of a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
	/// What it is for.
	pub role: FieldRole,
	/// The end of its variable's name **[TI]**: `ex2`, `eq2`, `sw1`, `x1`, `l1`.
	pub suffix: String,
	/// Its text in TI's linear form, empty without one.
	pub text: String,
	/// The teacher's name of a list, which may be empty; empty for every other box.
	pub name: String,
	/// The teacher's column for this list takes no answer: it has a formula, a name or linked cells.
	pub fixed: bool,
}

/// A multiple-choice answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
	/// `idnt`.
	pub id: Option<String>,
	/// The answer text.
	pub text: String,
	/// [`Question::looks`] of the text.
	pub looks: Looks,
	/// `crct="true"`.
	pub correct: bool,
}

/// A student's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
	/// The chosen choices, by `idnt` (one for a multiple-choice question).
	Choices(Vec<u32>),
	/// Typed text (open response, chemistry).
	Text(String),
	/// The text of every box but [`FieldRole::Start`], in order.
	Fields(Vec<String>),
	/// The text of every label of an image question, in order.
	Labels(Vec<String>),
}

/// Changes to a Question page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionEdit {
	/// Stores the student's answer.
	Answer(Answer),
	/// Clear Answers: removes the student's answer.
	Clear,
}

/// The longest open response stored (TI's limit is not known; this keeps a pasted text from growing the document
/// without end).
pub const MAX_TEXT: usize = 4096;

/// The most choices read from a page: far above what a teacher writes, low enough that a hostile file cannot make
/// the page build without end.
pub const MAX_CHOICES: usize = 100;

/// The most boxes of one sort read from a page; TI's own limit is five responses.
const MAX_FIELDS: usize = 30;

/// Splits at `sep` outside brackets and strings.
fn split(text: &str, sep: char) -> Vec<&str> {
	let (mut depth, mut quoted, mut from, mut out) = (0_u32, false, 0, Vec::new());
	for (i, c) in text.char_indices() {
		match c {
			'"' => quoted = !quoted,
			_ if quoted => {}
			'(' | '[' | '{' => depth += 1,
			')' | ']' | '}' => depth = depth.saturating_sub(1),
			c if c == sep && depth == 0 => {
				out.push(&text[from..i]);
				from = i + c.len_utf8();
			}
			_ => {}
		}
	}
	out.push(&text[from..]);
	out
}

/// What the parts `name(…)` of a stored answer hold.
fn calls<'t>(text: &'t str, name: &str) -> Vec<&'t str> {
	split(text, ';')
		.into_iter()
		.filter_map(|p| p.trim().strip_prefix(name)?.strip_prefix('(')?.strip_suffix(')'))
		.collect()
}

/// A stored text without its call `name(…)`: hand-made documents hold the bare text, which TI reads too.
fn unwrapped<'t>(text: &'t str, name: &str) -> &'t str {
	calls(text, name).first().copied().unwrap_or(text)
}

/// `_` is an empty box.
fn filled(text: &str) -> String {
	let t = text.trim();
	if t == "_" { String::new() } else { t.to_owned() }
}

/// The right side of an equation in x: `2*x` of `y=2*x` and `f1(x)=2*x`.
pub fn right_side(text: &str) -> &str {
	let Some((left, right)) = text.split_once('=') else {
		return text.trim();
	};
	let left: String = left.to_lowercase().split_whitespace().collect();
	let function = left
		.strip_prefix('f')
		.and_then(|l| l.strip_suffix("(x)"))
		.is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()));
	if left == "y" || function {
		right.trim()
	} else {
		text.trim()
	}
}

/// The number an expression without variables gives.
pub fn number(text: &str) -> Option<f64> {
	let settings = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..DisplaySettings::default()
	};
	match eval::evaluate(&nspire_math::parse(text).ok()?, &NoEnvironment, &settings).ok()? {
		Value::Number(n) => Some(n.to_f64()).filter(|v| v.is_finite()),
		_ => None,
	}
}

/// Whether two texts are the same but for spaces, letter case and needless brackets **[TI]**.
fn same_text(a: &str, b: &str) -> bool {
	let (a, b) = (a.to_lowercase(), b.to_lowercase());
	let bare = |t: &str| t.split_whitespace().collect::<String>();
	bare(&a) == bare(&b) || matches!((nspire_math::parse(&a), nspire_math::parse(&b)), (Ok(a), Ok(b)) if a == b)
}

impl Question {
	/// The student's answer, read back from the stored response.
	pub fn answer(&self) -> Option<Answer> {
		if let Some(image) = &self.image {
			return image.answer();
		}
		if !self.fields.is_empty() {
			let typed = self.fields.iter().filter(|f| f.role != FieldRole::Start);
			let texts: Vec<String> = typed.map(|f| f.text.clone()).collect();
			return texts.iter().any(|t| !t.is_empty()).then_some(Answer::Fields(texts));
		}
		let r = self.response.as_deref()?;
		if let Some(n) = r.strip_prefix("choice(").and_then(|r| r.strip_suffix(')')) {
			return n.trim().parse().ok().map(|n| Answer::Choices(vec![n]));
		}
		if let Some(list) = r.strip_prefix("choices({").and_then(|r| r.strip_suffix("})")) {
			let ids: Vec<u32> = list.split(',').filter_map(|n| n.trim().parse().ok()).collect();
			return (!ids.is_empty()).then_some(Answer::Choices(ids));
		}
		// Chemistry answers of Nspire Desktop 1.0 are `text("…")`.
		let s = ["text(\"", "chemistry(\""]
			.iter()
			.find_map(|p| r.strip_prefix(p))
			.and_then(|r| r.strip_suffix("\")"))?;
		(!s.is_empty()).then(|| Answer::Text(s.replace("\"\"", "\"")))
	}

	/// Whether there is an answer to clear: a list that holds the teacher's start still has none.
	pub fn is_answered(&self) -> bool {
		let lists = || calls(self.response.as_deref().unwrap_or_default(), "list");
		match self.kind {
			QuestionKind::Lists => lists().iter().any(|l| !list_values(l).is_empty()),
			_ => self.answer().is_some(),
		}
	}

	/// The answers in `texts` to compare, one text each: the last box of an expression, `x,y` of a point.
	fn answers(&self, texts: &[String]) -> Vec<String> {
		let typed = self.fields.iter().filter(|f| f.role != FieldRole::Start).zip(texts);
		let answers = typed.filter(|(f, _)| f.role == FieldRole::Answer).map(|(_, t)| t);
		if self.kind == QuestionKind::Coordinates {
			let all: Vec<&String> = answers.collect();
			let point = |p: &[&String]| match p {
				[x, y] if !x.is_empty() && !y.is_empty() => format!("{x},{y}"),
				_ => String::new(),
			};
			return all.chunks(2).map(point).collect();
		}
		answers.cloned().collect()
	}

	/// Check Answer: whether the answer is right; `None` when the question has nothing to compare with. An open
	/// response is never graded: TI shows its suggested answer instead **[TI]**. `same` tells whether two
	/// expressions are equivalent, for the questions that accept that.
	pub fn check(&self, answer: &Answer, same: &mut dyn FnMut(&str, &str) -> bool) -> Option<bool> {
		match answer {
			Answer::Choices(ids) => {
				let right: Vec<u32> = self
					.choices
					.iter()
					.filter(|c| c.correct)
					.filter_map(|c| c.id.as_deref()?.parse().ok())
					.collect();
				if right.is_empty() {
					return None;
				}
				let mut got = ids.clone();
				got.sort_unstable();
				got.dedup();
				let mut want = right;
				want.sort_unstable();
				Some(got == want)
			}
			Answer::Text(t) => {
				if self.kind != QuestionKind::Chemistry || self.accepted.is_empty() {
					return None;
				}
				// Letter case counts: Co is not CO. A subscript digit is that digit.
				let digit = |c| match c {
					'\u{2080}'..='\u{2089}' => char::from_digit(c as u32 - 0x2080, 10).unwrap_or(c),
					c => c,
				};
				let bare = |c: &char| !c.is_whitespace();
				let norm = |s: &str| s.chars().filter(bare).map(digit).collect::<String>();
				Some(self.accepted.iter().any(|a| norm(a) == norm(t)))
			}
			Answer::Labels(texts) => self.image.as_ref()?.check(texts),
			Answer::Fields(texts) => {
				if self.accepted.is_empty() || self.kind == QuestionKind::Lists {
					return None;
				}
				let mut right = |given: &str, want: &str| match self.kind {
					QuestionKind::Number => {
						let near = |a: f64, b: f64| (a - b).abs() <= self.tolerance + 1e-12 * b.abs();
						matches!((number(given), number(want)), (Some(a), Some(b)) if near(a, b))
					}
					QuestionKind::Coordinates => {
						let (a, b) = (split(given, ','), split(want, ','));
						let near = |a: &str, b: &str| {
							same_text(a, b)
								|| matches!((number(a), number(b)), (Some(a), Some(b)) if (a - b).abs() <= 1e-9 * b.abs().max(1.0))
						};
						a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| near(a, b))
					}
					QuestionKind::Equation => {
						let (a, b) = (right_side(given), right_side(want));
						same_text(a, b) || self.equivalent && same(a, b)
					}
					_ => same_text(given, want) || self.equivalent && same(given, want),
				};
				// Every answer needs an accepted one of its own, in any order.
				let mut left: Vec<&String> = self.accepted.iter().collect();
				Some(self.answers(texts).iter().all(|given| {
					let hit = left.iter().position(|want| !given.is_empty() && right(given, want));
					hit.map(|i| left.remove(i)).is_some()
				}))
			}
		}
	}

	/// The accepted answer as Show Correct Answer writes it.
	pub fn correct_answer(&self) -> Option<String> {
		if let Some(image) = &self.image {
			return image.correct_answer();
		}
		let first = self.accepted.first()?;
		Some(match self.kind {
			QuestionKind::Number if self.tolerance > 0.0 => format!("{first} \u{b1} {}", self.tolerance),
			QuestionKind::Equation => {
				let left = if self.function { "f(x)" } else { "y" };
				let all: Vec<String> = self
					.accepted
					.iter()
					.map(|a| format!("{left}={}", right_side(a)))
					.collect();
				all[..self.answer_count().clamp(1, all.len())].join(", ")
			}
			QuestionKind::Coordinates => {
				let all: Vec<String> = self.accepted.iter().map(|a| format!("({a})")).collect();
				all.join(", ")
			}
			_ => first.clone(),
		})
	}

	fn answer_count(&self) -> usize {
		self.fields.iter().filter(|f| f.role == FieldRole::Answer).count()
	}
}

/// A piece of an open response, which holds boxes between its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerRun {
	/// Words.
	Text(String),
	/// An expression box, in TI's linear form.
	Expression(String),
	/// A chem box.
	Chem(String),
}

/// The words and boxes of an open response. TI writes them as `\0el {x^2}` and `\chem {H₂O}` **[TI]**.
pub fn answer_runs(text: &str) -> Vec<AnswerRun> {
	let mut out = Vec::new();
	let mut words = String::new();
	let mut rest = text;
	while let Some(at) = rest.find('\\') {
		words.push_str(&rest[..at]);
		rest = &rest[at..];
		let head = [("\\0el {", true), ("\\chem {", false)]
			.into_iter()
			.find_map(|(head, math)| Some((rest.strip_prefix(head)?, math)));
		if let Some((inner, math)) = head
			&& let Some(end) = split_end(inner)
		{
			if !words.is_empty() {
				out.push(AnswerRun::Text(std::mem::take(&mut words)));
			}
			let held = inner[..end].to_owned();
			out.push(if math {
				AnswerRun::Expression(held)
			} else {
				AnswerRun::Chem(held)
			});
			rest = &inner[end + 1..];
		} else {
			words.push('\\');
			rest = rest.strip_prefix("\\\\").unwrap_or(&rest[1..]);
		}
	}
	words.push_str(rest);
	if !words.is_empty() {
		out.push(AnswerRun::Text(words));
	}
	out
}

/// The `}` that ends a box whose content starts at `inner`.
fn split_end(inner: &str) -> Option<usize> {
	let (mut depth, mut quoted) = (0_u32, false);
	for (i, c) in inner.char_indices() {
		match c {
			'"' => quoted = !quoted,
			_ if quoted => {}
			'{' => depth += 1,
			'}' if depth == 0 => return Some(i),
			'}' => depth -= 1,
			_ => {}
		}
	}
	None
}

/// The stored text of words and boxes: the reverse of [`answer_runs`].
pub fn answer_text(runs: &[AnswerRun]) -> String {
	let text = runs.iter().map(|r| match r {
		AnswerRun::Text(t) => t.replace('\\', "\\\\"),
		AnswerRun::Expression(t) => format!("\\0el {{{t}}}"),
		AnswerRun::Chem(t) => format!("\\chem {{{t}}}"),
	});
	text.collect()
}

/// The pictures of an r2dtotree held in an element, as [`r2d_text`].
fn pictures(e: &Element) -> Vec<(usize, ImageRef)> {
	if e.elements().next().is_some() {
		return r2d_pictures(e);
	}
	crate::xml::parse(&e.text())
		.map(|d| r2d_pictures(&d.root))
		.unwrap_or_default()
}

/// The plain text of an r2dtotree held in an element, either as escaped text (as TI writes it) or as elements.
pub(crate) fn r2d_text(e: &Element) -> String {
	styled(e).0
}

/// [`r2d_text`] with the looks of its parts.
fn styled(e: &Element) -> (String, Looks) {
	if e.elements().next().is_some() {
		return r2d_styled_text(e);
	}
	r2d_source(&e.text())
}

fn r2d_source(xml: &str) -> (String, Looks) {
	crate::xml::parse(xml)
		.map(|d| r2d_styled_text(&d.root))
		.unwrap_or_default()
}

fn body<'e>(ques: &'e Element, ns: &Ns) -> Option<&'e Element> {
	ques.elements()
		.find(|e| !["lout", "srsp", "vinfo"].iter().any(|n| ns.is(e, n)))
}

/// The values in the part `{…},"name"` of a stored list, without the braces.
fn list_values(part: &str) -> &str {
	let list = split(part, ',').first().copied().unwrap_or_default().trim();
	list.strip_prefix('{').and_then(|l| l.strip_suffix('}')).unwrap_or(list)
}

/// The name in the part `{…},"name"` of a stored list.
fn list_name(part: &str) -> Option<String> {
	let name = split(part, ',').get(1)?.trim();
	Some(name.strip_prefix('"')?.strip_suffix('"')?.replace("\"\"", "\""))
}

/// The boxes of a question and what `response` holds in them. `format` is its `qn:rfmt`, which names the lists too.
fn fields(kind: &QuestionKind, body: &Element, names: usize, response: &str, format: &str) -> Vec<Field> {
	let count = |name: &str| -> usize {
		let n = body.attr(name).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
		MAX_FIELDS.min(n)
	};
	let field = |role, suffix: String, text: Option<&str>| Field {
		role,
		suffix,
		text: filled(text.unwrap_or_default()),
		name: String::new(),
		fixed: false,
	};
	let mut out = Vec::new();
	// `promptexpression(…);steps({…});expression(…)` when the work is shown.
	let mut work = |start: &str, prompt: &str| {
		if count("sywk") != 1 {
			return false;
		}
		out.push(field(
			FieldRole::Start,
			start.into(),
			calls(response, prompt).first().copied(),
		));
		let steps = calls(response, "steps").first().copied().unwrap_or_default().trim();
		let steps = steps
			.strip_prefix('{')
			.and_then(|s| s.strip_suffix('}'))
			.unwrap_or(steps);
		let steps = split(steps, ',');
		for i in 0..count("stno") {
			out.push(field(FieldRole::Step, format!("sw{}", i + 1), steps.get(i).copied()));
		}
		true
	};
	match kind {
		QuestionKind::Expression | QuestionKind::Number => {
			work("ex1", "promptexpression");
			let given = calls(response, "expression");
			out.push(field(FieldRole::Answer, "ex2".into(), given.first().copied()));
		}
		QuestionKind::Equation => {
			let answers = if work("eq1", "promptequation") {
				1
			} else {
				count("eqno").clamp(1, 5)
			};
			let given = calls(response, "equation");
			for i in 0..answers {
				let text = given.get(i).map(|t| right_side(t));
				out.push(field(FieldRole::Answer, format!("eq{}", i + 2), text));
			}
		}
		QuestionKind::Coordinates => {
			let given = calls(response, "point");
			for i in 0..names.clamp(1, MAX_FIELDS) {
				let point = given.get(i).map(|t| split(t, ',')).unwrap_or_default();
				out.push(field(FieldRole::Answer, format!("x{}", i + 1), point.first().copied()));
				out.push(field(FieldRole::Answer, format!("y{}", i + 1), point.get(1).copied()));
			}
		}
		QuestionKind::Lists => {
			let given = calls(response, "list");
			let formats = calls(format, "list");
			for i in 0..count("nlst").max(1) {
				let bare = given.get(i).map(|t| list_values(t));
				let name = [&given, &formats].into_iter().find_map(|l| list_name(l.get(i)?));
				out.push(Field {
					name: name.unwrap_or_else(|| format!("list{}", i + 1)),
					..field(FieldRole::Answer, format!("l{}", i + 1), bare)
				});
			}
		}
		_ => {}
	}
	out
}

/// The accepted answers of a body.
fn accepted(kind: &QuestionKind, body: &Element, ns: &Ns) -> Vec<String> {
	let each = |name: &str, call: &str| -> Vec<String> {
		let stored = ns.children(body, "crct").flat_map(|c| ns.children(c, name));
		stored
			.map(|e| filled(unwrapped(&e.text(), call)))
			.filter(|t| !t.is_empty())
			.collect()
	};
	match kind {
		QuestionKind::Expression => each("xact", "expression"),
		QuestionKind::Number => each("tolr", "value"),
		QuestionKind::Equation => each("xact", "equation"),
		QuestionKind::Coordinates => each("crcp", "point"),
		QuestionKind::Chemistry => each("xact", "chemistry")
			.iter()
			.map(|t| t.trim_matches('"').to_owned())
			.collect(),
		// A text match keeps its accepted words as `text("…")` (empty for an explanation).
		QuestionKind::Open => ns
			.text(body, "rstr")
			.and_then(|r| Some(r.strip_prefix("text(\"")?.strip_suffix("\")")?.to_owned()))
			.filter(|t| !t.is_empty())
			.map(|t| t.split('\n').map(str::to_owned).collect())
			.unwrap_or_default(),
		_ => Vec::new(),
	}
}

pub(crate) fn read(w: &Element, ns: &Ns) -> Question {
	let ques = ns.child(w, "ques");
	let body = ques.and_then(|q| body(q, ns));
	let attr = |name: &str| {
		body.and_then(|b| b.attr(name))
			.map(|v| v.into_owned())
			.unwrap_or_default()
	};
	let kind = match body.map(Element::local_name) {
		Some("mltc") if attr("type") == "2" => QuestionKind::MultipleResponse,
		Some("mltc") => QuestionKind::MultipleChoice,
		Some("open") => QuestionKind::Open,
		Some("expn") if attr("eval") == "3" => QuestionKind::Number,
		Some("expn") => QuestionKind::Expression,
		Some("equa") => QuestionKind::Equation,
		Some("chem") => QuestionKind::Chemistry,
		Some("coor") => QuestionKind::Coordinates,
		Some("list") => QuestionKind::Lists,
		Some(other) => QuestionKind::Other(other.to_owned()),
		None => QuestionKind::Other(String::new()),
	};
	let vinfo = ques.and_then(|q| ns.child(q, "vinfo"));
	let variables: Vec<String> = vinfo
		.map(|v| {
			let names = ns.children(v, "vnam").map(Element::text);
			names.filter(|t| !t.is_empty()).collect()
		})
		.unwrap_or_default();
	let response = ques
		.and_then(|q| ns.child(q, "srsp"))
		.and_then(|s| ns.text(s, "frsp"))
		.filter(|t| !t.is_empty());
	let accepted = body.map(|b| accepted(&kind, b, ns)).unwrap_or_default();
	let points = (variables.len() / 2).max(accepted.len());
	let tolerance = body
		.and_then(|b| ns.child(b, "crct"))
		.and_then(|c| ns.text(c, "tolr"))
		.and_then(|t| number(calls(&t, "tolerance").first()?));
	let program = ques.filter(|_| body.is_some_and(|b| ns.is(b, "scrp")));
	let (image, prompt) = program.and_then(|q| image::read(q, ns)).unzip();
	let choice = |c: &Element| {
		let (text, looks) = styled(c);
		Choice {
			id: c.attr("idnt").map(|v| v.into_owned()),
			text,
			looks,
			correct: c.attr("crct").as_deref() == Some("true"),
		}
	};
	let (prompt, looks) = prompt
		.or_else(|| Some(styled(ns.child(body?, "mtxt")?)))
		.unwrap_or_default();
	let mut fields = body
		.map(|b| {
			let format = vinfo.and_then(|v| ns.text(v, "rfmt")).unwrap_or_default();
			fields(&kind, b, points, response.as_deref().unwrap_or_default(), &format)
		})
		.unwrap_or_default();
	if kind == QuestionKind::Lists
		&& let Some((_, _, sheet)) = ques.and_then(|q| sheet(q, ns))
	{
		for (f, c) in fields.iter_mut().zip(&sheet.columns) {
			match shown_list(c) {
				Some(values) => f.text = filled(&values),
				None => f.fixed = !(c.cells.is_empty() && is_plain(c)),
			}
		}
	}
	Question {
		template: ques.and_then(|q| q.attr("tmpl")).map(|t| t.into_owned()),
		pictures: body.and_then(|b| ns.child(b, "mtxt")).map(pictures).unwrap_or_default(),
		prompt,
		looks,
		choices: match (&image, body) {
			(Some(image), _) => image.choices(),
			(None, Some(b)) => ns.children(b, "rlbl").take(MAX_CHOICES).map(choice).collect(),
			(None, None) => Vec::new(),
		},
		fields,
		accepted,
		tolerance: tolerance.unwrap_or(0.0).abs(),
		equivalent: attr("eqve") == "1",
		show_work: attr("sywk") == "1",
		steps: MAX_FIELDS.min(attr("stno").trim().parse().unwrap_or(0)),
		function: kind == QuestionKind::Equation && attr("type") == "2",
		dropped: kind == QuestionKind::Coordinates && attr("type") == "2",
		show_labels: attr("show") == "1",
		self_check: ns.text(w, "schk").as_deref() == Some("true"),
		response,
		variable: variables.into_iter().next(),
		image,
		kind,
	}
}

/// A stored answer: the variables that hold it and the text that names them **[TI]**.
#[derive(Default)]
struct Stored {
	/// The variables by the end of their names, with what the response text shows of each.
	variables: Vec<(String, Variable, String)>,
	/// The response text: words, and places in `variables`.
	pieces: Vec<Piece>,
}

enum Piece {
	Text(String),
	Variable(usize),
}

impl Stored {
	fn word(&mut self, text: &str) {
		self.pieces.push(Piece::Text(text.to_owned()));
	}

	/// A variable with its value, and what the response shows of it.
	fn keep(&mut self, suffix: &str, kind: VarKind, value: &str, shown: &str) -> usize {
		let variable = Variable::new("", kind, value);
		self.variables.push((suffix.to_owned(), variable, shown.to_owned()));
		self.variables.len() - 1
	}

	/// `head VARIABLE tail`, after a `;` when something stands before it.
	fn call(&mut self, head: &str, variable: usize, tail: &str) {
		if !self.pieces.is_empty() {
			self.word(";");
		}
		self.word(head);
		self.pieces.push(Piece::Variable(variable));
		self.word(tail);
	}

	fn text(&self, variable: impl Fn(usize) -> String) -> String {
		let pieces = self.pieces.iter().map(|p| match p {
			Piece::Text(t) => t.clone(),
			Piece::Variable(i) => variable(*i),
		});
		pieces.collect()
	}
}

/// A TI-Basic string: a quote inside is doubled **[TI]**.
fn quoted(text: &str) -> String {
	format!("\"{}\"", text.replace('"', "\"\""))
}

/// `text` as TI's linear form writes it; an answer TI could not read is refused.
fn linear(text: &str) -> Result<String, Error> {
	if text.trim().is_empty() {
		return Ok(String::new());
	}
	super::check_text(text)?;
	let node = nspire_math::parse(text).map_err(|e| crate::invalid(format!("{text:?}: {}", e.message)))?;
	Ok(nspire_math::to_linear(&node))
}

fn stored(q: &Question, answer: &Answer) -> Result<Stored, Error> {
	let mut out = Stored::default();
	match (answer, &q.kind) {
		// No choice is a cleared answer.
		(Answer::Choices(ids), QuestionKind::MultipleChoice) if ids.len() <= 1 => {
			let id = ids.first().map(u32::to_string);
			let list = format!("{{{}}}", id.as_deref().unwrap_or_default());
			let v = out.keep("mcl", VarKind::List, &list, id.as_deref().unwrap_or("_"));
			out.call("choice(", v, ")");
		}
		(Answer::Choices(ids), QuestionKind::MultipleResponse) => {
			let mut ids = ids.clone();
			ids.sort_unstable();
			ids.dedup();
			let list = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
			let list = format!("{{{list}}}");
			let v = out.keep("mcl", VarKind::List, &list, &list);
			out.call("choices(", v, ")");
		}
		(Answer::Text(t), QuestionKind::Open | QuestionKind::Chemistry) => {
			if t.chars().count() > MAX_TEXT {
				return Err(crate::invalid("the answer is too long"));
			}
			super::check_text(t)?;
			let text = quoted(t);
			let (suffix, call) = match q.kind {
				QuestionKind::Open => ("ors", "text("),
				_ => ("chem", "chemistry("),
			};
			let v = out.keep(suffix, VarKind::String, &text, &text);
			out.call(call, v, ")");
		}
		(Answer::Fields(texts), _) if !q.fields.is_empty() => return stored_fields(q, texts),
		_ => return Err(crate::invalid("this answer does not fit the question")),
	}
	Ok(out)
}

fn stored_fields(q: &Question, texts: &[String]) -> Result<Stored, Error> {
	let typed = q.fields.iter().filter(|f| f.role != FieldRole::Start).count();
	if texts.len() != typed {
		return Err(crate::invalid("this answer does not fit the question"));
	}
	if texts.iter().any(|t| t.chars().count() > MAX_TEXT) {
		return Err(crate::invalid("the answer is too long"));
	}
	let mut texts = texts.iter().map(|t| t.trim());
	let mut boxes: Vec<(&Field, String)> = Vec::new();
	for f in &q.fields {
		let text = if f.role == FieldRole::Start {
			f.text.clone()
		} else {
			let t = texts.next().unwrap_or_default();
			match q.kind {
				QuestionKind::Lists if t.starts_with('{') => linear(t)?,
				QuestionKind::Lists => linear(&format!("{{{t}}}"))?,
				QuestionKind::Equation => linear(right_side(t))?,
				_ => linear(t)?,
			}
		};
		boxes.push((f, text));
	}
	let blank = |t: &str| if t.is_empty() { "_".to_owned() } else { t.to_owned() };
	let mut out = Stored::default();
	match q.kind {
		QuestionKind::Coordinates => {
			for p in boxes.as_chunks::<2>().0 {
				let [x, y] = p.each_ref().map(|(f, text)| {
					let text = blank(text);
					out.keep(&f.suffix, VarKind::Number, &text, &text)
				});
				out.call("point(", x, ",");
				out.pieces.push(Piece::Variable(y));
				out.word(")");
			}
		}
		QuestionKind::Lists => {
			for (f, text) in &boxes {
				let v = out.keep(&f.suffix, VarKind::List, text, text);
				out.call("list(", v, &format!(",{})", quoted(&f.name)));
			}
		}
		_ => {
			let equation = q.kind == QuestionKind::Equation;
			let (kind, name) = if equation {
				(VarKind::Function, "equation")
			} else {
				(VarKind::String, "expression")
			};
			let keep = |out: &mut Stored, suffix: &str, text: &str| {
				if equation {
					out.keep(suffix, kind, &blank(text), &blank(text))
				} else {
					out.keep(suffix, kind, &quoted(text), text)
				}
			};
			// TI finds the answer by its place in the names, after those of the steps, shown or not **[TI]**.
			if !q.show_work {
				keep(&mut out, if equation { "eq1" } else { "ex1" }, "");
				for i in 1..=q.steps {
					keep(&mut out, &format!("sw{i}"), "");
				}
			}
			let left = match (equation, q.function) {
				(false, _) => "",
				(true, false) => "y=",
				(true, true) => "f(x)=",
			};
			let mut steps = Vec::new();
			for (f, text) in &boxes {
				let v = keep(&mut out, &f.suffix, text);
				match f.role {
					FieldRole::Start => out.call(&format!("prompt{name}("), v, ")"),
					FieldRole::Step if text.is_empty() => {}
					FieldRole::Step => steps.push(v),
					FieldRole::Answer => {
						if q.show_work {
							out.word(";steps({");
							for (i, s) in steps.iter().enumerate() {
								if i > 0 {
									out.word(",");
								}
								out.pieces.push(Piece::Variable(*s));
							}
							out.word("})");
						}
						out.call(&format!("{name}({left}"), v, ")");
					}
				}
			}
			// TI keeps five answers for an equation, however few the question asks for.
			if equation {
				for i in q.answer_count() + 2..7 {
					keep(&mut out, &format!("eq{i}"), "");
				}
			}
		}
	}
	Ok(out)
}

/// Applies an edit to the problem `root`, whose pane widget is at `path`. `fresh` is a fresh 32-digit hex GUID:
/// the page's GUID when it has none, and the 8 hex digits TI puts in a new answer variable's name.
pub(crate) fn apply(root: &mut Element, path: &[usize], ns: &Ns, edit: QuestionEdit, fresh: &str) -> Result<(), Error> {
	let w = root.element(path).ok_or_else(|| structure("pane"))?;
	let q = read(w, ns);
	if matches!(edit, QuestionEdit::Clear) && q.answer().is_none() {
		return Ok(());
	}
	if let Some(image) = &q.image {
		let w = root.element_mut(path).ok_or_else(|| structure("pane"))?;
		return image::apply(ques_mut(w, ns)?, ns, image, edit);
	}
	let clear = matches!(edit, QuestionEdit::Clear);
	let answer = match edit {
		QuestionEdit::Answer(answer) => answer,
		// Its boxes stay, empty: the teacher's starting expression lives among them.
		QuestionEdit::Clear if !q.fields.is_empty() => {
			let typed = q.fields.iter().filter(|f| f.role != FieldRole::Start);
			Answer::Fields(typed.map(|_| String::new()).collect())
		}
		// TI keeps `text("")` or `choice(_)` and an empty variable **[TI]**: `qn:vinfo` names it, and without it TI
		// takes its name for the answer.
		QuestionEdit::Clear if matches!(q.kind, QuestionKind::Open | QuestionKind::Chemistry) => {
			Answer::Text(String::new())
		}
		QuestionEdit::Clear => Answer::Choices(Vec::new()),
	};
	let mut stored = stored(&q, &answer)?;
	// The lists that still hold the teacher's start have no answer, as in TI's software, and their cells stay **[TI]**.
	let mut started = Vec::new();
	if q.kind == QuestionKind::Lists {
		let answered = calls(q.response.as_deref().unwrap_or_default(), "list");
		for (i, (v, f)) in stored.variables.iter_mut().zip(&q.fields).enumerate() {
			let unanswered = answered.get(i).is_none_or(|l| list_values(l).is_empty());
			let same = clear || linear(&format!("{{{}}}", f.text)).is_ok_and(|start| start == v.2);
			let start = unanswered && !f.text.is_empty() && same;
			if start {
				(v.1, v.2) = (Variable::new("", VarKind::List, "{}"), "{}".into());
			}
			started.push(start);
		}
	}
	let guid = ns
		.text(w, "guid")
		.filter(|g| g.len() >= 15 && g.chars().all(|c| c.is_ascii_hexdigit()))
		.unwrap_or_else(|| fresh.to_owned());
	// `q33F7C25075CC47B.qBCDEF012`: the names TI made stay.
	let own = q.variable.as_deref().and_then(|v| v.rsplit_once('_'));
	// A copy of the page in its problem has them too: the page that changes gets its own.
	let copied = own.is_some_and(|(stem, _)| named_elsewhere(root, w, stem));
	let stem = match own.filter(|_| !copied) {
		Some((stem, _)) => stem.to_owned(),
		None => format!("q{}.q{}", &guid[..15], &fresh[fresh.len() - 8..]),
	};
	let name = |i: usize| format!("{stem}_{}", stored.variables[i].0);
	let response = stored.text(|i| stored.variables[i].2.clone());
	let format = stored.text(name);
	let w = root.element_mut(path).ok_or_else(|| structure("pane"))?;
	if ns.child(w, "guid").is_none() {
		let at = ns.find(w, "ques").map_or(w.children.len(), |(i, _)| i);
		w.children.insert(at, Node::Element(ns.text_element("guid", &guid)));
	}
	let ques = ques_mut(w, ns)?;
	let srsp = ensure(ques, ns, "srsp", &[]);
	srsp.children.clear();
	srsp.self_closing = false;
	srsp.children.push(Node::Element(ns.text_element("frsp", &response)));
	let vinfo = ensure(ques, ns, "vinfo", &["srsp"]);
	let kept = |name: &str| ns.text(vinfo, name).filter(|t| !t.is_empty());
	let labels = kept("lnam").filter(|_| !copied).unwrap_or_else(|| format!("{stem}_l0"));
	let owner = kept("ouid").unwrap_or(guid);
	vinfo.children.clear();
	vinfo.self_closing = false;
	let mut info = vec![("rfmt", format)];
	info.extend((0..stored.variables.len()).map(|i| ("vnam", name(i))));
	info.extend([("lnam", labels.clone()), ("ouid", owner)]);
	for (k, v) in info {
		vinfo.children.push(Node::Element(ns.text_element(k, &v)));
	}
	if q.kind == QuestionKind::Lists {
		let new = stored.variables.iter().zip(&started);
		let new: Vec<_> = new.map(|(v, start)| (!start).then_some(v.2.as_str())).collect();
		fill_sheet(ques, ns, &new)?;
	}
	let known = crate::sym::read(root);
	for (i, (suffix, var, _)) in stored.variables.iter().enumerate() {
		let mut var = var.clone();
		var.name = nspire_math::name_key(&name(i));
		// The teacher's start is not the student's to change.
		if matches!(suffix.as_str(), "ex1" | "eq1") && known.iter().any(|v| v.name == var.name) {
			continue;
		}
		if var.kind == VarKind::Function {
			var.params = Some("x".into());
		}
		var.flags = FLAG_HIDDEN;
		crate::sym::set(root, &var)?;
	}
	if q.kind == QuestionKind::Lists {
		// The names the lists show under, each with the end of its variable.
		let pairs = q.fields.iter().map(|f| format!("{},\"{}\"", quoted(&f.name), f.suffix));
		let pairs: Vec<String> = pairs.collect();
		let mut var = Variable::new(
			&nspire_math::name_key(&labels),
			VarKind::List,
			&format!("{{{}}}", pairs.join(",")),
		);
		var.flags = FLAG_HIDDEN;
		crate::sym::set(root, &var)?;
	}
	Ok(())
}

/// Whether a page of `root` other than `w` keeps its answer in the variables `stem_…`.
fn named_elsewhere(root: &Element, w: &Element, stem: &str) -> bool {
	fn inside<'e>(of: impl Iterator<Item = &'e Element>, name: &str) -> impl Iterator<Item = &'e Element> {
		of.flat_map(Element::elements).filter(move |e| e.local_name() == name)
	}
	let cards = root.elements().filter(|e| e.local_name() == "card");
	let others = cards.flat_map(Element::elements).filter(|e| !std::ptr::eq(*e, w));
	inside(inside(inside(others, "ques"), "vinfo"), "vnam")
		.any(|e| e.text().rsplit_once('_').is_some_and(|(s, _)| s == stem))
}

/// The sheet of a list question: where it is in `ques`, and its columns, one for each list.
fn sheet(ques: &Element, ns: &Ns) -> Option<(usize, Ns, Spreadsheet)> {
	let (i, w) = ns.find(ques, "wdgt")?;
	let tb = Ns::of(w, "urn:tabulator")?;
	let sheet = lists::read(w, &tb);
	Some((i, tb, sheet))
}

/// Whether a column holds only what is typed into its cells.
fn is_plain(c: &Column) -> bool {
	c.kind == ColumnKind::Cell && c.name.is_none() && c.linked.is_empty()
}

/// The values in the cells of a column, from row 1, without braces. They are the answer for TI's software, which
/// makes `qn:frsp` from them: an empty row is `_`, and a formula `=1+1` is `1+1`. A teacher's cells are its start
/// **[TI]**. `None`: the column is empty, or holds what is no answer: a formula or a name of its own, or text that
/// does not parse.
fn shown_list(c: &Column) -> Option<String> {
	if !is_plain(c) {
		return None;
	}
	let text = |row: u32| {
		let formula = &c.cell(row)?.formula;
		Some(formula.strip_prefix('=').unwrap_or(formula)).filter(|t| !t.is_empty())
	};
	let last = c.cells.iter().map(|c| c.row).max()?;
	let list = (1..=last)
		.map(|row| text(row).unwrap_or("_"))
		.collect::<Vec<_>>()
		.join(",");
	(list.len() <= MAX_TEXT && linear(&format!("{{{list}}}")).is_ok()).then_some(list)
}

/// Writes the lists `new` into the cells of the sheet, a value a row, as TI's software stores a typed one. A value
/// that stays keeps its cell, and a `None` its column.
fn fill_sheet(ques: &mut Element, ns: &Ns, new: &[Option<&str>]) -> Result<(), Error> {
	let Some((i, tb, sheet)) = sheet(ques, ns) else {
		return Ok(());
	};
	let mut edits = Vec::new();
	for (column, (c, new)) in sheet.columns.iter().zip(new).enumerate() {
		let empty = c.cells.is_empty() && is_plain(c);
		let (Some(new), Some(old)) = (new, shown_list(c).or_else(|| empty.then(String::new))) else {
			continue;
		};
		let [old, new] = [&format!("{{{old}}}"), *new].map(|l| list_items(l).unwrap_or_default());
		for (row, value) in (1..).zip(&new) {
			if old.get(row as usize - 1) != Some(value) {
				let (formula, data) = (value.clone(), value.clone());
				edits.push(ListsEdit::SetCell {
					column,
					cell: Cell { row, formula, data },
				});
			}
		}
		let gone = c.cells.iter().filter(|c| c.row as usize > new.len());
		edits.extend(gone.map(|c| ListsEdit::ClearCell { column, row: c.row }));
	}
	let w = ques.children[i].as_element_mut().ok_or_else(|| structure("qn:wdgt"))?;
	// The cell that was being typed: TI's software goes on with its text, and an empty one takes the first value.
	if let Some((k, _)) = tb.find(w, "editing") {
		w.children.remove(k);
	}
	if edits.is_empty() {
		return Ok(());
	}
	lists::apply(w, &tb, ListsEdit::Batch(edits))
}

fn ques_mut<'e>(w: &'e mut Element, ns: &Ns) -> Result<&'e mut Element, Error> {
	let (i, _) = ns
		.find(w, "ques")
		.ok_or_else(|| structure("Question page without qn:ques"))?;
	w.children[i].as_element_mut().ok_or_else(|| structure("qn:ques"))
}

/// Child `local` of `e`, created after the last of `after` that exists (else after the body) when missing.
fn ensure<'e>(e: &'e mut Element, ns: &Ns, local: &str, after: &[&str]) -> &'e mut Element {
	let i = match ns.find(e, local) {
		Some((i, _)) => i,
		None => {
			let pos = after
				.iter()
				.rev()
				.find_map(|a| ns.find(e, a).map(|(i, _)| i + 1))
				.or_else(|| {
					body(e, ns)
						.and_then(|b| e.children.iter().position(|c| c.as_element() == Some(b)))
						.map(|i| i + 1)
				})
				.unwrap_or(e.children.len());
			e.self_closing = false;
			e.children.insert(pos, Node::Element(Element::new(&ns.name(local))));
			pos
		}
	};
	e.children[i].as_element_mut().expect("element just found or made")
}

#[cfg(test)]
mod tests {
	use super::super::notes::BLACK;
	use super::*;

	const R2D: &str = "&lt;r2dtotree&gt;&lt;node name=&quot;1doc&quot;&gt;&lt;node name=&quot;1para&quot;&gt;&lt;node \
		name=&quot;1rtline&quot;&gt;&lt;leaf name=&quot;1word&quot;&gt;Pick &lt;/leaf&gt;&lt;leaf \
		name=&quot;1word&quot;&gt;one&lt;/leaf&gt;&lt;/node&gt;&lt;/node&gt;&lt;/node&gt;&lt;/r2dtotree&gt;";

	fn problem(body: &str, schk: &str) -> Element {
		let xml = format!(
			"<prob xmlns=\"urn:TI.Problem\" ver=\"1.0\" pbname=\"\"><sym></sym><card clay=\"0\"><flag>0</flag><wdgt \
			 xmlns:qn=\"urn:TI.QuestionApp\" type=\"TI.QuestionApp\" ver=\"1.0\"><qn:mFlags>0</qn:mFlags>\
			 <qn:value>7</qn:value>{schk}<qn:guid>33F7C25075CC47B2A03B3C86D18DDF8A</qn:guid><qn:ques tmpl=\"2\" \
			 vers=\"2.0\">{body}<qn:lout><qn:pcnt>0.000000</qn:pcnt><qn:ornt>0</qn:ornt></qn:lout></qn:ques></wdgt>\
			 </card></prob>"
		);
		crate::xml::parse(&xml).unwrap().root
	}

	fn ns() -> Ns {
		Ns::fixed("qn", "urn:TI.QuestionApp")
	}

	fn never(_: &str, _: &str) -> bool {
		false
	}

	const PATH: [usize; 2] = [1, 1];
	const FRESH: &str = "00000000000000000000000ABCDEF012";

	/// `H₂O` with a red word, as a teacher formats a question's text. The font alone is no look.
	#[test]
	fn the_text_keeps_its_looks() {
		let entry = |id: u32, look: &str| {
			format!(
				"<formatEntry entryIndex=\"{id}\" entryID=\"{id}\" fc=\"268435199\" fs=\"11\" fn0=\"TI-Nspire Sans\" {look}>\
				 </formatEntry>"
			)
		};
		let tree = format!(
			"<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><leaf name=\"1word\">\u{17c} </leaf>\
			 <leaf name=\"1word\" np=\"3\" pp0=\"1\" id0=\"1\" pp1=\"2\" id1=\"2\" pp2=\"4\" id2=\"1\">H2O </leaf>\
			 <leaf name=\"1word\" np=\"1\" pp0=\"3\" id0=\"3\">red</leaf></node></node></node><formatManager>{}{}{}\
			 </formatManager></r2dtotree>",
			entry(1, "tc=\"0\""),
			entry(2, "tc=\"0\" fesub=\"1\""),
			entry(3, "tc=\"16711680\""),
		);
		let choice = format!("<qn:rlbl idnt=\"1\">{tree}</qn:rlbl>");
		let root = problem(&format!("<qn:mltc><qn:mtxt>{tree}</qn:mtxt>{choice}</qn:mltc>"), "");
		let q = read(root.element(&PATH).unwrap(), &ns());
		assert_eq!(q.prompt, "\u{17c} H2O red");
		let looks: Vec<_> = q
			.looks
			.iter()
			.map(|(at, f)| (&q.prompt[at.clone()], f.subscript, f.color))
			.collect();
		assert_eq!(looks, [("2", true, BLACK), ("red", false, 0xFF_0000)]);
		assert_eq!(q.choices[0].looks, q.looks);
	}

	/// TI 6.3 saved `choice(2)` in `frsp`, a `vinfo` naming `q<GUID 15>.q<8 hex>_mcl`, and `{2}` in that hidden
	/// list (zzq-a, 2026-12-12); a multiple response `choices({1,3})`, an open response `text("green")` in a string.
	/// A picture between two lines of the text, as in TI's activities.
	#[test]
	fn a_picture_in_the_text_is_not_text() {
		let line = |leaves: &str| format!("<node name=\"1para\"><node name=\"1rtline\">{leaves}</node></node>");
		let word = |t: &str| line(&format!("<leaf name=\"1word\">{t}</leaf>"));
		let picture = line(
			"<leaf name=\"1word\" np=\"1\"/><leaf name=\"1widgetNode\" widgetType=\"1\" baseWidth=\"115\" \
			 baseHeight=\"113\"><wdgt type=\"Image\"><path>C:\\</path><name>A.BMP</name><width>433</width>\
			 <height>424</height></wdgt></leaf>",
		);
		let tree = format!(
			"<r2dtotree><node name=\"1doc\">{}{picture}{}</node></r2dtotree>",
			word("Look"),
			word("Pick")
		);
		for held in [tree.clone(), tree.replace('<', "&lt;").replace('>', "&gt;")] {
			let root = problem(&format!("<qn:mltc><qn:mtxt>{held}</qn:mtxt></qn:mltc>"), "");
			let q = read(root.element(&PATH).unwrap(), &ns());
			assert_eq!(q.prompt, "Look\n\nPick");
			let pictures: Vec<_> = q
				.pictures
				.iter()
				.map(|(l, i)| (*l, i.name.as_str(), i.shown_size()))
				.collect();
			assert_eq!(pictures, [(1, "A.BMP", (115, 113))]);
		}
	}

	#[test]
	fn answers_are_stored_as_ti_saves_them() {
		let body = format!(
			"<qn:mltc type=\"1\"><qn:mtxt>{R2D}</qn:mtxt><qn:rlbl idnt=\"1\">{R2D}</qn:rlbl><qn:rlbl idnt=\"2\" \
			 crct=\"true\">{R2D}</qn:rlbl></qn:mltc>"
		);
		let mut root = problem(&body, "<qn:schk>true</qn:schk>");
		let q = read(root.element(&PATH).unwrap(), &ns());
		assert_eq!(
			(q.kind.clone(), q.prompt.as_str(), q.choices.len()),
			(QuestionKind::MultipleChoice, "Pick one", 2)
		);
		assert!(q.self_check && q.response.is_none());
		assert_eq!(q.check(&Answer::Choices(vec![2]), &mut never), Some(true));
		assert_eq!(q.check(&Answer::Choices(vec![1]), &mut never), Some(false));
		apply(
			&mut root,
			&PATH,
			&ns(),
			QuestionEdit::Answer(Answer::Choices(vec![2])),
			FRESH,
		)
		.unwrap();
		let xml = root.to_xml();
		assert!(
			xml.contains(
				"<qn:srsp><qn:frsp>choice(2)</qn:frsp></qn:srsp><qn:vinfo><qn:rfmt>choice(q33F7C25075CC47B.qBCDEF012_mcl)"
			),
			"{xml}"
		);
		assert!(xml.contains("<qn:vnam>q33F7C25075CC47B.qBCDEF012_mcl</qn:vnam><qn:lnam>q33F7C25075CC47B.qBCDEF012_l0</qn:lnam><qn:ouid>33F7C25075CC47B2A03B3C86D18DDF8A</qn:ouid></qn:vinfo><qn:lout>"), "{xml}");
		assert!(
			xml.contains("<e t=\"1\" f=\"256\" c=\"0\"><n>q33f7c25075cc47b.qbcdef012_mcl</n><v>{2}</v></e>"),
			"{xml}"
		);
		let q = read(root.element(&PATH).unwrap(), &ns());
		assert_eq!(q.answer(), Some(Answer::Choices(vec![2])));
		// A second answer keeps the variable TI named.
		apply(
			&mut root,
			&PATH,
			&ns(),
			QuestionEdit::Answer(Answer::Choices(vec![1])),
			"1111111111111111111111111111111F",
		)
		.unwrap();
		assert!(root.to_xml().contains("<v>{1}</v>") && !root.to_xml().contains("1111"));
		apply(&mut root, &PATH, &ns(), QuestionEdit::Clear, FRESH).unwrap();
		let xml = root.to_xml();
		assert!(
			xml.contains("<qn:frsp>choice(_)</qn:frsp>") && xml.contains("_mcl</n><v>{}</v>"),
			"{xml}"
		);
		assert_eq!(read(root.element(&PATH).unwrap(), &ns()).answer(), None);
		// Answers that do not fit the question are refused.
		assert!(
			apply(
				&mut root,
				&PATH,
				&ns(),
				QuestionEdit::Answer(Answer::Text("x".into())),
				FRESH
			)
			.is_err()
		);
		assert!(
			apply(
				&mut root,
				&PATH,
				&ns(),
				QuestionEdit::Answer(Answer::Choices(vec![1, 2])),
				FRESH
			)
			.is_err()
		);

		let mut root = problem(&body.replace("type=\"1\"", "type=\"2\""), "");
		apply(
			&mut root,
			&PATH,
			&ns(),
			QuestionEdit::Answer(Answer::Choices(vec![3, 1])),
			FRESH,
		)
		.unwrap();
		assert!(root.to_xml().contains("<qn:frsp>choices({1,3})</qn:frsp>") && root.to_xml().contains("<v>{1,3}</v>"));
		apply(&mut root, &PATH, &ns(), QuestionEdit::Clear, FRESH).unwrap();
		let q = read(root.element(&PATH).unwrap(), &ns());
		assert_eq!((q.response.as_deref(), q.answer()), (Some("choices({})"), None));
		assert!(root.to_xml().contains("_mcl</n><v>{}</v>"), "{}", root.to_xml());

		let open = format!(
			"<qn:open case=\"0\"><qn:mtxt>{R2D}</qn:mtxt><qn:rstr>text(\"\")</qn:rstr><qn:rsft>text(\"\")</qn:rsft></qn:open>"
		);
		let mut root = problem(&open, "");
		apply(
			&mut root,
			&PATH,
			&ns(),
			QuestionEdit::Answer(Answer::Text("green".into())),
			FRESH,
		)
		.unwrap();
		let xml = root.to_xml();
		assert!(
			xml.contains("<qn:frsp>text(&quot;green&quot;)</qn:frsp>")
				|| xml.contains("<qn:frsp>text(\"green\")</qn:frsp>"),
			"{xml}"
		);
		assert!(
			xml.contains("<e t=\"5\" f=\"256\" c=\"0\"><n>q33f7c25075cc47b.qbcdef012_ors</n>"),
			"{xml}"
		);
		let q = read(root.element(&PATH).unwrap(), &ns());
		assert_eq!(
			(q.answer(), q.check(&Answer::Text("x".into()), &mut never)),
			(Some(Answer::Text("green".into())), None)
		);
		assert!(
			apply(
				&mut root,
				&PATH,
				&ns(),
				QuestionEdit::Answer(Answer::Text("x".repeat(MAX_TEXT + 1))),
				FRESH
			)
			.is_err()
		);
		// Cleared, it keeps its variable, without words.
		apply(&mut root, &PATH, &ns(), QuestionEdit::Clear, FRESH).unwrap();
		let q = read(root.element(&PATH).unwrap(), &ns());
		assert_eq!((q.response.as_deref(), q.answer()), (Some("text(\"\")"), None));
		assert!(
			root.to_xml().contains("_ors</n><v>&quot;&quot;</v>"),
			"{}",
			root.to_xml()
		);

		// Chemistry: a string like an open response, under its own name; graded against the teacher's formula.
		let chem = format!("<qn:chem><qn:mtxt>{R2D}</qn:mtxt><qn:crct><qn:xact>H2O</qn:xact></qn:crct></qn:chem>");
		let mut root = problem(&chem, "<qn:schk>true</qn:schk>");
		apply(
			&mut root,
			&PATH,
			&ns(),
			QuestionEdit::Answer(Answer::Text("H2 O".into())),
			FRESH,
		)
		.unwrap();
		assert!(root.to_xml().contains("_chem</n>"));
		let q = read(root.element(&PATH).unwrap(), &ns());
		let verdicts = (
			q.check(&Answer::Text("H2 O".into()), &mut never),
			q.check(&Answer::Text("h2o".into()), &mut never),
		);
		assert_eq!(verdicts, (Some(true), Some(false)));
	}

	fn set(root: &mut Element, answer: Answer) -> Question {
		apply(root, &PATH, &ns(), QuestionEdit::Answer(answer), FRESH).unwrap();
		read(root.element(&PATH).unwrap(), &ns())
	}

	fn boxes(texts: &[&str]) -> Answer {
		Answer::Fields(texts.iter().map(|&t| t.to_owned()).collect())
	}

	/// The response, its `rfmt` with the stem of the names taken off, and those names.
	fn saved(root: &Element) -> (String, String, Vec<String>) {
		let ques = ns().child(root.element(&PATH).unwrap(), "ques").unwrap().clone();
		let info = ns().child(&ques, "vinfo").unwrap().clone();
		let bare = |t: String| t.replace("q33F7C25075CC47B.qBCDEF012_", "");
		let response = ns().text(ns().child(&ques, "srsp").unwrap(), "frsp").unwrap();
		let names = ns().children(&info, "vnam").map(|e| bare(e.text())).collect();
		(response, bare(ns().text(&info, "rfmt").unwrap()), names)
	}

	fn value(root: &Element, suffix: &str) -> (VarKind, String) {
		let name = format!("q33f7c25075cc47b.qbcdef012_{suffix}");
		let v = crate::sym::read(root).into_iter().find(|v| v.name == name).unwrap();
		assert!(v.is_hidden());
		(v.kind, v.value)
	}

	#[test]
	fn expression_answers() {
		let body = |attrs: &str, answer: &str| {
			format!("<qn:expn {attrs}><qn:mtxt>{R2D}</qn:mtxt><qn:crct>{answer}</qn:crct></qn:expn>")
		};
		let accepted = "<qn:xact>expression(2*x+2)</qn:xact>";
		let mut root = problem(
			&body("type=\"1\" sywk=\"0\" stno=\"2\" eval=\"1\" eqve=\"1\"", accepted),
			"",
		);
		let q = set(&mut root, boxes(&["2(x+1)"]));
		assert_eq!(
			(q.kind.clone(), q.fields.len(), q.equivalent),
			(QuestionKind::Expression, 1, true)
		);
		assert_eq!(
			saved(&root),
			(
				"expression(2*(x+1))".into(),
				"expression(ex2)".into(),
				["ex1", "sw1", "sw2", "ex2"].map(String::from).to_vec()
			)
		);
		assert_eq!(value(&root, "ex2"), (VarKind::String, "\"2*(x+1)\"".into()));
		assert_eq!(q.answer(), Some(boxes(&["2*(x+1)"])));
		let mut asked = Vec::new();
		let verdict = q.check(&q.answer().unwrap(), &mut |a, b| {
			asked.push((a.to_owned(), b.to_owned()));
			true
		});
		assert_eq!((verdict, asked), (Some(true), vec![("2*(x+1)".into(), "2*x+2".into())]));
		// Spaces, letter case and needless brackets never matter; an empty box is wrong.
		assert_eq!(q.check(&boxes(&["(2 X) + 2"]), &mut never), Some(true));
		assert_eq!(q.check(&boxes(&[""]), &mut |_, _| true), Some(false));
		apply(&mut root, &PATH, &ns(), QuestionEdit::Clear, FRESH).unwrap();
		assert_eq!(read(root.element(&PATH).unwrap(), &ns()).answer(), None);
		let refused = apply(&mut root, &PATH, &ns(), QuestionEdit::Answer(boxes(&["2*(x"])), FRESH);
		assert!(refused.is_err());

		// With the steps: the teacher's start stays, and only written steps are listed.
		let mut root = problem(
			&body("type=\"1\" sywk=\"1\" stno=\"3\" eval=\"1\" eqve=\"0\"", accepted),
			"",
		);
		let ques = root.element_mut(&PATH).unwrap();
		let ques = ques_mut(ques, &ns()).unwrap();
		ensure(ques, &ns(), "srsp", &[]).children.push(Node::Element(
			ns().text_element("frsp", "promptexpression(2*(x+1));steps({});expression()"),
		));
		let q = read(root.element(&PATH).unwrap(), &ns());
		assert_eq!(
			(q.fields[0].role, q.fields[0].text.as_str()),
			(FieldRole::Start, "2*(x+1)")
		);
		let q = set(&mut root, boxes(&["2x+2*1", "", "", "2x+2"]));
		assert_eq!(
			saved(&root),
			(
				"promptexpression(2*(x+1));steps({2*x+2*1});expression(2*x+2)".into(),
				"promptexpression(ex1);steps({sw1});expression(ex2)".into(),
				["ex1", "sw1", "sw2", "sw3", "ex2"].map(String::from).to_vec()
			)
		);
		assert_eq!(q.check(&q.answer().unwrap(), &mut never), Some(true));
	}

	#[test]
	fn number_answers() {
		let body = format!(
			"<qn:expn type=\"1\" sywk=\"0\" stno=\"0\" eval=\"3\" eqve=\"0\"><qn:mtxt>{R2D}</qn:mtxt><qn:crct>\
			 <qn:tolr>value(5);tolerance(0.1)</qn:tolr></qn:crct></qn:expn>"
		);
		let q = set(&mut problem(&body, ""), boxes(&["4.95"]));
		assert_eq!((q.kind.clone(), q.tolerance), (QuestionKind::Number, 0.1));
		let verdict = |t: &str| q.check(&boxes(&[t]), &mut never);
		assert_eq!(
			["4.95", "5.1", "10/2", "5.2", "x"].map(verdict),
			[true, true, true, false, false].map(Some)
		);
		assert_eq!(q.correct_answer().as_deref(), Some("5 \u{b1} 0.1"));
	}

	#[test]
	fn equation_answers() {
		let body = format!(
			"<qn:equa type=\"1\" sywk=\"0\" prev=\"0\" stno=\"1\" eqno=\"2\" eqve=\"0\"><qn:mtxt>{R2D}</qn:mtxt>\
			 <qn:crct><qn:xact>equation(y=2*x)</qn:xact></qn:crct><qn:crct><qn:xact>equation(y=x+1)</qn:xact></qn:crct>\
			 </qn:equa>"
		);
		let mut root = problem(&body, "");
		let q = set(&mut root, boxes(&["y=x+1", ""]));
		let names = ["eq1", "sw1", "eq2", "eq3", "eq4", "eq5", "eq6"]
			.map(String::from)
			.to_vec();
		assert_eq!(
			saved(&root),
			(
				"equation(y=x+1);equation(y=_)".into(),
				"equation(y=eq2);equation(y=eq3)".into(),
				names
			)
		);
		assert_eq!(value(&root, "eq2"), (VarKind::Function, "x+1".into()));
		assert_eq!(q.answer(), Some(boxes(&["x+1", ""])));
		// Any order, but each accepted equation once.
		let verdict = |a: &str, b: &str| q.check(&boxes(&[a, b]), &mut never);
		assert_eq!(verdict("x+1", "2x"), Some(true));
		assert_eq!(verdict("x+1", "x+1"), Some(false));
		assert_eq!(verdict("x+1", ""), Some(false));
		assert_eq!(q.correct_answer().as_deref(), Some("y=2*x, y=x+1"));
		let mut root = problem(&body.replace("type=\"1\"", "type=\"2\""), "");
		set(&mut root, boxes(&["f1(x)=x^2", ""]));
		assert_eq!(saved(&root).0, "equation(f(x)=x^2);equation(f(x)=_)");
	}

	#[test]
	fn point_and_list_answers() {
		let body = format!(
			"<qn:coor type=\"1\" prev=\"0\" show=\"1\" eqve=\"0\"><qn:mtxt>{R2D}</qn:mtxt><qn:crct><qn:crcp>point(1,2)\
			 </qn:crcp><qn:crcp>point(-3,1/2)</qn:crcp></qn:crct></qn:coor>"
		);
		let mut root = problem(&body, "");
		let q = set(&mut root, boxes(&["-3", "0.5", "1", "2"]));
		assert_eq!(
			(saved(&root).0, saved(&root).1),
			(
				"point(\u{2212}3,0.5);point(1,2)".into(),
				"point(x1,y1);point(x2,y2)".into()
			)
		);
		assert_eq!(q.check(&q.answer().unwrap(), &mut never), Some(true));
		assert_eq!(q.check(&boxes(&["1", "2", "", ""]), &mut never), Some(false));

		let body = format!("<qn:list nlst=\"2\"><qn:mtxt>{R2D}</qn:mtxt></qn:list>");
		let mut root = problem(&body, "");
		let q = set(&mut root, boxes(&["1,2,3", "{x,y}"]));
		assert_eq!(saved(&root).0, "list({1,2,3},\"list1\");list({x,y},\"list2\")");
		assert_eq!(
			value(&root, "l0"),
			(VarKind::List, "{\"list1\",\"l1\",\"list2\",\"l2\"}".into())
		);
		assert_eq!(q.answer(), Some(boxes(&["1,2,3", "x,y"])));
		assert_eq!(q.check(&q.answer().unwrap(), &mut never), None);
	}

	/// The teacher names the lists: one name with a quote and a comma, one empty, as in TI's own documents.
	#[test]
	fn a_list_answer_keeps_the_names_of_the_teacher() {
		let body = format!(
			"<qn:list nlst=\"3\"><qn:mtxt>{R2D}</qn:mtxt></qn:list>{{}}<qn:vinfo><qn:rfmt>list(q1.q2_l1,\"Organ\");\
			 list(q1.q2_l2,\"5\"\", old\");list(q1.q2_l3,\"\")</qn:rfmt><qn:vnam>q1.q2_l1</qn:vnam>\
			 <qn:vnam>q1.q2_l2</qn:vnam><qn:vnam>q1.q2_l3</qn:vnam><qn:lnam>q1.q2_l0</qn:lnam></qn:vinfo>"
		);
		let response = "<qn:srsp><qn:frsp>list({},\"Organ\");list({},\"5\"\", old\");list({},\"\")</qn:frsp></qn:srsp>";
		for response in [response, "<qn:srsp></qn:srsp>"] {
			let mut root = problem(&body.replace("{}", response), "");
			let q = read(root.element(&PATH).unwrap(), &ns());
			let names: Vec<&str> = q.fields.iter().map(|f| f.name.as_str()).collect();
			assert_eq!(names, ["Organ", "5\", old", ""]);
			set(&mut root, boxes(&["1,2", "", "3"]));
			let answered = "list({1,2},\"Organ\");list({},\"5\"\", old\");list({3},\"\")";
			assert_eq!(saved(&root).0, answered);
			assert_eq!(
				saved(&root).1,
				"list(q1.q2_l1,\"Organ\");list(q1.q2_l2,\"5\"\", old\");list(q1.q2_l3,\"\")"
			);
			let labels = crate::sym::read(&root)
				.into_iter()
				.find(|v| v.name == "q1.q2_l0")
				.unwrap();
			assert_eq!(labels.value, "{\"Organ\",\"l1\",\"5\"\", old\",\"l2\",\"\",\"l3\"}");
			apply(&mut root, &PATH, &ns(), QuestionEdit::Clear, FRESH).unwrap();
			assert_eq!(saved(&root).0, answered.replace("1,2", "").replace('3', ""));
		}
	}

	/// The sheet of a list question as TI's software saves it, with `cells` in its columns.
	fn sheet(cells: &[&str]) -> String {
		let columns = cells.iter().map(|c| {
			format!(
				"<tb:column type=\"cell-column\"><tb:columnWidthNative>142</tb:columnWidthNative><tb:columnWidth>140\
				 </tb:columnWidth><tb:columnCharWidth>17.000000</tb:columnCharWidth><tb:columnFlags>0</tb:columnFlags>\
				 <tb:cells>{c}</tb:cells></tb:column>"
			)
		});
		format!(
			"<qn:wdgt xmlns:tb=\"urn:tabulator\" type=\"tabulator\" ver=\"1.0\"><tb:mFlags>0</tb:mFlags>\
			 <tb:showingLnS>1</tb:showingLnS><tb:table><tb:rowHeights></tb:rowHeights><tb:columns>{}</tb:columns></tb:table>\
			 </qn:wdgt></qn:ques>",
			columns.collect::<String>()
		)
	}

	fn cells(values: &[&str]) -> String {
		let cell = |(row, v): (usize, &&str)| {
			let v = v.replace('"', "&quot;");
			format!("<tb:cell><tb:rowId>{row}</tb:rowId><tb:formula>{v}</tb:formula><tb:data>{v}</tb:data></tb:cell>")
		};
		(1..).zip(values).map(cell).collect()
	}

	/// A page with a list question of two lists, answered with `response`, and `held` in the columns of its sheet.
	fn list_question(response: [&str; 2], held: &[&str]) -> Element {
		let [a, b] = response;
		let body = format!(
			"<qn:list nlst=\"2\"><qn:mtxt>{R2D}</qn:mtxt></qn:list><qn:srsp><qn:frsp>list({{{a}}},\"Organ\");\
			 list({{{b}}},\"Response\")</qn:frsp></qn:srsp>"
		);
		let xml = problem(&body, "").to_xml().replace("</qn:ques>", &sheet(held));
		crate::xml::parse(&xml).unwrap().root
	}

	/// TI 6.3 stores the answers `"skin\""` and 12, and 7, so in an activity of TI.
	#[test]
	fn a_list_answer_fills_the_sheet() {
		let skin = "\"skin\"\"\"";
		let is = |root: &Element, held: [&[&str]; 2]| {
			let (xml, want) = (root.to_xml(), sheet(&held.map(cells).each_ref().map(String::as_str)));
			assert!(xml.contains(&want), "{xml}\nholds not\n{want}");
		};
		let mut root = list_question(["", ""], &["", ""]);
		set(&mut root, boxes(&[&format!("{skin},12"), "7"]));
		is(&root, [&[skin, "12"], &["7"]]);
		assert_eq!(
			saved(&root).0,
			format!("list({{{skin},12}},\"Organ\");list({{7}},\"Response\")")
		);
		// Shorter, longer, and numbers and expressions in TI's form.
		set(&mut root, boxes(&["12", "-5,1.50,1/2,x+1,{1,2}"]));
		is(&root, [&["12"], &["\u{2212}5", "1.5", "1/2", "x+1", "{1,2}"]]);
		set(&mut root, boxes(&["", "\"a,b\",_,3"]));
		is(&root, [&[], &["\"a,b\"", "_", "3"]]);
		apply(&mut root, &PATH, &ns(), QuestionEdit::Clear, FRESH).unwrap();
		is(&root, [&[], &[]]);

		// What TI 6.3 stores for typed values, an empty row and a formula. Those that stay keep their cells.
		let typed = "1/2,2/4,_,0.5,3.,x+1,heart";
		let held: Vec<&str> = typed.split(',').collect();
		let formula = "<tb:cell><tb:rowId>1</tb:rowId><tb:formula>=1+1</tb:formula><tb:data>2</tb:data></tb:cell>";
		let mut root = list_question([typed, "1+1"], &[&cells(&held), formula]);
		let q = read(root.element(&PATH).unwrap(), &ns());
		assert_eq!(q.answer(), Some(boxes(&[typed, "1+1"])));
		set(&mut root, boxes(&[&typed.replace("heart", "\"lung\""), "1+1,4"]));
		assert_eq!(
			saved(&root).0,
			"list({1/2,2/4,_,0.5,3.,x+1,\"lung\"},\"Organ\");list({1+1,4},\"Response\")"
		);
		let xml = root.to_xml();
		assert!(
			xml.contains(&cells(&["1/2", "2/4", "_", "0.5", "3.", "x+1", "\"lung\""])),
			"{xml}"
		);
		let second = cells(&["", "4"]).split_off(cells(&[""]).len());
		assert!(
			xml.contains(&format!("<tb:cells>{formula}{second}</tb:cells>")),
			"{xml}"
		);
		set(&mut root, boxes(&["2,3", "8"]));
		is(&root, [&["2", "3"], &["8"]]);
		// One that the sheet does not show.
		let mut root = list_question(["1,2", ""], &["", ""]);
		set(&mut root, boxes(&["1,2", "3"]));
		is(&root, [&["1", "2"], &["3"]]);
	}

	/// A teacher's cells are the start of the answer, as in TI's software, and stay until the student changes them.
	#[test]
	fn cells_of_the_teacher_start_the_answer() {
		let editing = |root: &Element| {
			root.to_xml()
				.replace("</tb:table>", "</tb:table><tb:editing></tb:editing>")
		};
		let own = cells(&["1", "2"]);
		let start = editing(&list_question(["", ""], &[&own, ""]));
		let mut root = crate::xml::parse(&start).unwrap().root;
		let q = read(root.element(&PATH).unwrap(), &ns());
		assert_eq!(q.answer(), Some(boxes(&["1,2", ""])));
		assert!(!q.is_answered());
		// It is no answer until the student changes it, and Clear Answers leaves it.
		for (second, clear) in [("6", false), ("", true)] {
			let edit = if clear {
				QuestionEdit::Clear
			} else {
				QuestionEdit::Answer(boxes(&["1,2", second]))
			};
			apply(&mut root, &PATH, &ns(), edit, FRESH).unwrap();
			assert_eq!(
				saved(&root).0,
				format!("list({{}},\"Organ\");list({{{second}}},\"Response\")")
			);
			let xml = root.to_xml();
			let held = if clear {
				"<tb:cells></tb:cells>".into()
			} else {
				cells(&["6"])
			};
			assert!(xml.contains(&own) && xml.contains(&held), "{xml}");
			// TI's software would put this empty text into the first cell.
			assert!(!xml.contains("editing"), "{xml}");
			let q = read(root.element(&PATH).unwrap(), &ns());
			assert_eq!(q.answer(), Some(boxes(&["1,2", second])));
		}
		// Once changed it is the student's.
		set(&mut root, boxes(&["1,2,3", ""]));
		assert_eq!(saved(&root).0, "list({1,2,3},\"Organ\");list({},\"Response\")");
		apply(&mut root, &PATH, &ns(), QuestionEdit::Clear, FRESH).unwrap();
		assert!(!root.to_xml().contains("<tb:cell>"));
		let mut root = crate::xml::parse(&start).unwrap().root;
		set(&mut root, boxes(&["", "6"]));
		assert!(!root.to_xml().contains(&own), "a deleted start");

		// A column that no answer can hold stays as it is.
		let broken = cells(&["1", "2*("]);
		let mut root = list_question(["", ""], &[&broken, ""]);
		set(&mut root, boxes(&["9", "8"]));
		let xml = root.to_xml();
		assert!(xml.contains(&broken) && xml.contains(&cells(&["8"])), "{xml}");
		let fields = read(root.element(&PATH).unwrap(), &ns()).fields;
		assert_eq!([0, 1].map(|i| fields[i].fixed), [true, false]);
		assert_eq!(fields[0].text, "9");
	}

	/// Two pages of a problem with the same variables, as Copy and Paste make them: an answer changes one of them.
	#[test]
	fn a_copied_page_has_an_answer_of_its_own() {
		let mut root = list_question(["", ""], &["", ""]);
		set(&mut root, boxes(&["1", "2"]));
		let copy = root.children[1].clone();
		root.children.push(copy);
		let answer = QuestionEdit::Answer(boxes(&["3", "4"]));
		apply(&mut root, &PATH, &ns(), answer, &FRESH.replace("ABC", "123")).unwrap();
		let ns = ns();
		let [now, copied] = [&PATH, &[2, 1]].map(|p| read(root.element(p).unwrap(), &ns));
		assert_ne!(now.variable, copied.variable);
		let known = crate::sym::read(&root);
		for (q, want) in [(now, "{3}"), (copied, "{1}")] {
			let name = q.variable.unwrap();
			let v = known.iter().find(|v| crate::sym::same_name(&v.name, &name)).unwrap();
			assert_eq!(v.value, want);
		}
	}

	/// Boxes between the words of an open response, as TI writes them.
	#[test]
	fn open_responses_hold_boxes() {
		let text = "so \\0el {{1,2}+x} and \\chem {H\u{2082}O} on C:\\\\";
		let runs = answer_runs(text);
		assert_eq!(
			runs,
			[
				AnswerRun::Text("so ".into()),
				AnswerRun::Expression("{1,2}+x".into()),
				AnswerRun::Text(" and ".into()),
				AnswerRun::Chem("H\u{2082}O".into()),
				AnswerRun::Text(" on C:\\".into()),
			]
		);
		assert_eq!(answer_text(&runs), text);
		// No box, no end, a single backslash: words.
		assert_eq!(answer_runs("a\\b \\0el {x"), [AnswerRun::Text("a\\b \\0el {x".into())]);
	}
}
