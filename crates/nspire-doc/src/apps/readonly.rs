//! Read-only views of the applications whose XML is only partly decoded (spec sections 7.8–7.10): enough for
//! a preview and for the dependency graph. Their XML is never rewritten, so it survives every edit unchanged.

use super::notes::r2d_plain_text;
use crate::xml::{Element, Ns};

/// Data & Statistics (`TI.DataGrapher`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataStats {
	/// The variable on the x axis.
	pub x: Option<String>,
	/// The variable on the y axis.
	pub y: Option<String>,
	/// The plots.
	pub plots: Vec<Plot>,
	/// Variables of the data source (`DG_DATASRC`).
	pub attributes: Vec<String>,
}

/// One plot of a Data & Statistics page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plot {
	/// `PlotType`, as written.
	pub kind: Option<String>,
	/// `Caption`.
	pub caption: Option<String>,
	/// Expressions of overlaid functions (`LinRegMx  x,y`).
	pub expressions: Vec<String>,
}

/// Question (`TI.QuestionApp`). Correct answers are part of the view; the UI hides them by default.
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
}

/// The type of a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionKind {
	/// `qn:mltc` (multiple choice).
	MultipleChoice,
	/// `qn:open` (open response).
	Open,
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

/// Vernier DataQuest (`TI.vstAppC1W`). Its data sets are the problem's run lists ([`crate::sym::FLAG_DATAQUEST`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vernier {
	/// `vst:app type`.
	pub app_type: Option<String>,
	/// `vst:app/vst:view`: the view shown.
	pub view: Option<String>,
}

pub(super) fn all_named<'e>(e: &'e Element, local: &str, out: &mut Vec<&'e Element>) {
	for c in e.elements() {
		if c.local_name() == local {
			out.push(c);
		}
		all_named(c, local, out);
	}
}

pub(crate) fn data_stats(w: &Element, ns: &Ns) -> DataStats {
	let root = ns.child(w, "DG_WIDGET");
	let graph = root.and_then(|r| ns.child(r, "DG_GRAPH"));
	let mut plots = Vec::new();
	if let Some(g) = graph {
		for p in ns.children(g, "DG_PLOT") {
			let mut exprs = Vec::new();
			all_named(p, "Expression", &mut exprs);
			plots.push(Plot {
				kind: ns.text(p, "PlotType"),
				caption: ns.text(p, "Caption"),
				expressions: exprs.into_iter().map(Element::text).collect(),
			});
		}
	}
	let mut attrs = Vec::new();
	if let Some(src) = root.and_then(|r| ns.child(r, "DG_DATASRC")) {
		all_named(src, "AttrName", &mut attrs);
	}
	DataStats {
		x: graph.and_then(|g| ns.text(g, "XAttr")),
		y: graph.and_then(|g| ns.text(g, "YAttr")),
		plots,
		attributes: attrs.into_iter().map(Element::text).collect(),
	}
}

pub(crate) fn question(w: &Element, ns: &Ns) -> Question {
	let ques = ns.child(w, "ques");
	let body = ques.and_then(|q| {
		q.elements()
			.find(|e| !ns.is(e, "lout") && !ns.is(e, "srsp") && !ns.is(e, "vinfo"))
	});
	let kind = match body.map(Element::local_name) {
		Some("mltc") => QuestionKind::MultipleChoice,
		Some("open") => QuestionKind::Open,
		Some(other) => QuestionKind::Other(other.to_owned()),
		None => QuestionKind::Other(String::new()),
	};
	Question {
		template: ques.and_then(|q| q.attr("tmpl")).map(|t| t.into_owned()),
		kind,
		prompt: body
			.and_then(|b| ns.child(b, "mtxt"))
			.map(r2d_plain_text)
			.unwrap_or_default(),
		choices: body
			.map(|b| {
				ns.children(b, "rlbl")
					.map(|c| Choice {
						id: c.attr("idnt").map(|v| v.into_owned()),
						text: r2d_plain_text(c),
						correct: c.attr("crct").as_deref() == Some("true"),
					})
					.collect()
			})
			.unwrap_or_default(),
	}
}

pub(crate) fn vernier(w: &Element, ns: &Ns) -> Vernier {
	let app = ns.child(w, "app");
	Vernier {
		app_type: app.and_then(|a| a.attr("type")).map(|t| t.into_owned()),
		view: app.and_then(|a| ns.text(a, "view")),
	}
}
