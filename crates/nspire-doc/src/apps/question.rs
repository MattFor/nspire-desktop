//! Question pages (`TI.QuestionApp`, spec section 7.9): what a student sees and answers. Authoring is Teacher
//! Software and not here; an edit only stores or clears the student's response, as TI 6.3 saves it **[TI]**:
//! the response in `qn:srsp/qn:frsp` (`choice(2)`, `choices({1,3})`, `text("green")`) and in a hidden variable
//! of the problem named in `qn:vinfo/qn:vnam` (`{2}`, `{1,3}`, `"green"`).

use super::notes::r2d_plain_text;
use crate::sym::{FLAG_HIDDEN, VarKind, Variable};
use crate::xml::{Element, Node, Ns};
use crate::{Error, structure};

/// A question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
	/// The template (`tmpl`).
	pub template: Option<String>,
	/// The question type.
	pub kind: QuestionKind,
	/// The question text.
	pub prompt: String,
	/// The choices of a multiple-choice question.
	pub choices: Vec<Choice>,
	/// Accepted answers the teacher stored (`qn:crct/qn:xact`, `qn:rstr` of a text match), for Check Answer.
	pub accepted: Vec<String>,
	/// The teacher allows Check Answer (`qn:schk`, a self-check document).
	pub self_check: bool,
	/// The student's response as TI stores it (`qn:srsp/qn:frsp`), if any.
	pub response: Option<String>,
	/// The hidden variable holding the response (`qn:vinfo/qn:vnam`), once the question has one.
	pub variable: Option<String>,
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
	/// `qn:expn` (expression or number).
	Expression,
	/// `qn:equa`.
	Equation,
	/// `qn:chem`.
	Chemistry,
	/// `qn:coor`.
	Coordinates,
	/// `qn:list`.
	Lists,
	/// Anything else (the element's local name).
	Other(String),
}

/// A multiple-choice answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
	/// `idnt`.
	pub id: Option<String>,
	/// The answer text.
	pub text: String,
	/// `crct="true"`.
	pub correct: bool,
}

/// A student's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
	/// The chosen choices, by `idnt` (one for a multiple-choice question).
	Choices(Vec<u32>),
	/// Typed text (open response).
	Text(String),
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

impl Question {
	/// The student's answer, read back from the stored response.
	pub fn answer(&self) -> Option<Answer> {
		let r = self.response.as_deref()?;
		if let Some(n) = r.strip_prefix("choice(").and_then(|r| r.strip_suffix(')')) {
			return n.trim().parse().ok().map(|n| Answer::Choices(vec![n]));
		}
		if let Some(list) = r.strip_prefix("choices({").and_then(|r| r.strip_suffix("})")) {
			return Some(Answer::Choices(
				list.split(',').filter_map(|n| n.trim().parse().ok()).collect(),
			));
		}
		let s = r.strip_prefix("text(\"").and_then(|r| r.strip_suffix("\")"))?;
		Some(Answer::Text(s.replace("\"\"", "\"")))
	}

	/// Check Answer: whether the answer is right; `None` when the question has nothing to compare with. An open
	/// response is never graded: TI shows its suggested answer instead **[TI]**.
	pub fn check(&self, answer: &Answer) -> Option<bool> {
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
				// ponytail: spaces ignored, letter case kept (Co is not CO); TI's own chemistry match is not observed.
				let norm = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
				Some(self.accepted.iter().any(|a| norm(a) == norm(t)))
			}
		}
	}
}

/// The plain text of an r2dtotree held in an element, either as escaped text (as TI writes it) or as elements.
fn r2d_text(e: &Element) -> String {
	if e.elements().next().is_some() {
		return r2d_plain_text(e);
	}
	crate::xml::parse(&e.text())
		.map(|d| r2d_plain_text(&d.root))
		.unwrap_or_default()
}

fn body<'e>(ques: &'e Element, ns: &Ns) -> Option<&'e Element> {
	ques.elements()
		.find(|e| !["lout", "srsp", "vinfo"].iter().any(|n| ns.is(e, n)))
}

pub(crate) fn read(w: &Element, ns: &Ns) -> Question {
	let ques = ns.child(w, "ques");
	let body = ques.and_then(|q| body(q, ns));
	let kind = match body.map(|b| (b.local_name(), b.attr("type"))) {
		Some(("mltc", t)) if t.as_deref() == Some("2") => QuestionKind::MultipleResponse,
		Some(("mltc", _)) => QuestionKind::MultipleChoice,
		Some(("open", _)) => QuestionKind::Open,
		Some(("expn", _)) => QuestionKind::Expression,
		Some(("equa", _)) => QuestionKind::Equation,
		Some(("chem", _)) => QuestionKind::Chemistry,
		Some(("coor", _)) => QuestionKind::Coordinates,
		Some(("list", _)) => QuestionKind::Lists,
		Some((other, _)) => QuestionKind::Other(other.to_owned()),
		None => QuestionKind::Other(String::new()),
	};
	let mut accepted = Vec::new();
	if let Some(b) = body {
		for c in ns.children(b, "crct") {
			accepted.extend(ns.children(c, "xact").map(Element::text).filter(|t| !t.is_empty()));
		}
		// A text match keeps its accepted words as `text("…")` (empty for an explanation).
		if let Some(t) = ns
			.text(b, "rstr")
			.and_then(|r| Some(r.strip_prefix("text(\"")?.strip_suffix("\")")?.to_owned()))
			&& !t.is_empty()
		{
			accepted.extend(t.split('\n').map(str::to_owned));
		}
	}
	let vinfo = ques.and_then(|q| ns.child(q, "vinfo"));
	Question {
		template: ques.and_then(|q| q.attr("tmpl")).map(|t| t.into_owned()),
		kind,
		prompt: body.and_then(|b| ns.child(b, "mtxt")).map(r2d_text).unwrap_or_default(),
		choices: body
			.map(|b| {
				ns.children(b, "rlbl")
					.take(MAX_CHOICES)
					.map(|c| Choice {
						id: c.attr("idnt").map(|v| v.into_owned()),
						text: r2d_text(c),
						correct: c.attr("crct").as_deref() == Some("true"),
					})
					.collect()
			})
			.unwrap_or_default(),
		accepted,
		self_check: ns.text(w, "schk").as_deref() == Some("true"),
		response: ques
			.and_then(|q| ns.child(q, "srsp"))
			.and_then(|s| ns.text(s, "frsp"))
			.filter(|t| !t.is_empty()),
		variable: vinfo.and_then(|v| ns.text(v, "vnam")).filter(|t| !t.is_empty()),
	}
}

/// TI's response text and variable for an answer: (`frsp`, `rfmt` function, variable suffix, variable).
fn stored(q: &Question, answer: &Answer) -> Result<(String, &'static str, &'static str, VarKind, String), Error> {
	Ok(match (answer, &q.kind) {
		(Answer::Choices(ids), QuestionKind::MultipleChoice) if ids.len() == 1 => (
			format!("choice({})", ids[0]),
			"choice",
			"mcl",
			VarKind::List,
			format!("{{{}}}", ids[0]),
		),
		(Answer::Choices(ids), QuestionKind::MultipleResponse) if !ids.is_empty() => {
			let mut ids = ids.clone();
			ids.sort_unstable();
			ids.dedup();
			let list = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
			(
				format!("choices({{{list}}})"),
				"choices",
				"mcl",
				VarKind::List,
				format!("{{{list}}}"),
			)
		}
		// TI 6.3 stores a chemistry answer as it stores an open response (zzq-b, 2026-12-12).
		(Answer::Text(t), QuestionKind::Open | QuestionKind::Chemistry) => {
			if t.chars().count() > MAX_TEXT {
				return Err(crate::invalid("the answer is too long"));
			}
			super::check_text(t)?;
			// ponytail: a quote inside the answer is doubled as in TI-Basic strings; TI's own form is not observed.
			let quoted = t.replace('"', "\"\"");
			(
				format!("text(\"{quoted}\")"),
				"text",
				"ors",
				VarKind::String,
				format!("\"{quoted}\""),
			)
		}
		_ => return Err(crate::invalid("this answer does not fit the question")),
	})
}

/// Applies an edit to the problem `root`, whose pane widget is at `path`. `fresh` is a fresh 32-digit hex GUID:
/// the page's GUID when it has none, and the 8 hex digits TI puts in a new answer variable's name.
pub(crate) fn apply(root: &mut Element, path: &[usize], ns: &Ns, edit: QuestionEdit, fresh: &str) -> Result<(), Error> {
	let w = root.element(path).ok_or_else(|| structure("pane"))?;
	let q = read(w, ns);
	match edit {
		QuestionEdit::Clear => {
			let w = root.element_mut(path).ok_or_else(|| structure("pane"))?;
			if let Some(s) = ques_child_mut(w, ns, "srsp") {
				s.children.clear();
				s.self_closing = false;
			}
			if let Some(v) = &q.variable {
				crate::sym::remove(root, v);
			}
			Ok(())
		}
		QuestionEdit::Answer(answer) => {
			let (frsp, func, suffix, kind, value) = stored(&q, &answer)?;
			let guid = ns
				.text(w, "guid")
				.filter(|g| g.len() >= 15 && g.chars().all(|c| c.is_ascii_hexdigit()))
				.unwrap_or_else(|| fresh.to_owned());
			let name = match &q.variable {
				Some(v) => v.clone(),
				None => format!("q{}.q{}_{suffix}", &guid[..15], &fresh[fresh.len() - 8..]),
			};
			let w = root.element_mut(path).ok_or_else(|| structure("pane"))?;
			if ns.child(w, "guid").is_none() {
				let at = ns.find(w, "ques").map_or(w.children.len(), |(i, _)| i);
				w.children.insert(at, Node::Element(ns.text_element("guid", &guid)));
			}
			let ques = ques_mut(w, ns)?;
			let srsp = ensure(ques, ns, "srsp", &[]);
			srsp.children.clear();
			srsp.self_closing = false;
			srsp.children.push(Node::Element(ns.text_element("frsp", &frsp)));
			if q.variable.is_none() {
				let lnam = format!("{}_l0", name.rsplit_once('_').map_or(name.as_str(), |(a, _)| a));
				let vinfo = ensure(ques, ns, "vinfo", &["srsp"]);
				vinfo.children.clear();
				vinfo.self_closing = false;
				for (k, v) in [
					("rfmt", format!("{func}({name})")),
					("vnam", name.clone()),
					("lnam", lnam),
					("ouid", guid),
				] {
					vinfo.children.push(Node::Element(ns.text_element(k, &v)));
				}
			}
			let mut var = Variable::new(&name.to_lowercase(), kind, &value);
			var.flags = FLAG_HIDDEN;
			crate::sym::set(root, &var)
		}
	}
}

fn ques_mut<'e>(w: &'e mut Element, ns: &Ns) -> Result<&'e mut Element, Error> {
	let (i, _) = ns
		.find(w, "ques")
		.ok_or_else(|| structure("Question page without qn:ques"))?;
	w.children[i].as_element_mut().ok_or_else(|| structure("qn:ques"))
}

fn ques_child_mut<'e>(w: &'e mut Element, ns: &Ns, local: &str) -> Option<&'e mut Element> {
	let q = ques_mut(w, ns).ok()?;
	let (i, _) = ns.find(q, local)?;
	q.children[i].as_element_mut()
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

	const PATH: [usize; 2] = [1, 1];
	const FRESH: &str = "00000000000000000000000ABCDEF012";

	/// TI 6.3 saved `choice(2)` in `frsp`, a `vinfo` naming `q<GUID 15>.q<8 hex>_mcl`, and `{2}` in that hidden
	/// list (zzq-a, 2026-12-12); a multiple response `choices({1,3})`, an open response `text("green")` in a string.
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
		assert_eq!(q.check(&Answer::Choices(vec![2])), Some(true));
		assert_eq!(q.check(&Answer::Choices(vec![1])), Some(false));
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
			xml.contains("<qn:srsp></qn:srsp>") && !xml.contains("_mcl</n>"),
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
			(q.answer(), q.check(&Answer::Text("x".into()))),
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

		// Chemistry: stored as an open response, graded against the teacher's formula.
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
		assert!(root.to_xml().contains("_ors</n>"));
		let q = read(root.element(&PATH).unwrap(), &ns());
		let verdicts = (
			q.check(&Answer::Text("H2 O".into())),
			q.check(&Answer::Text("h2o".into())),
		);
		assert_eq!(verdicts, (Some(true), Some(false)));
	}
}
