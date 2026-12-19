//! The Question page as a student sees it (TI 6.3, ui-reference 12.25): the question in a grey band, the answer
//! area below. Multiple choice shows round buttons, multiple response check boxes, an open response a text box.
//! Every answer is stored in the document as TI saves it (`nspire-doc`'s Question edits); Check Answer, only in a
//! self-check document, compares with the teacher's answer; Clear Answers takes answers off again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_doc::apps::{Answer, App, Question, QuestionEdit, QuestionKind};
use nspire_doc::{Edit, PaneId};

use super::dialogs;
use super::editor::{DocTab, WeakTab};
use crate::model::calcmenu::Item::{self, Insert, Off, Sub};

/// TI's Question menu. Check Answer works only in a self-check document once an answer is selected **[TI]**.
pub const MENU: &[Item] = &[
	Sub(
		"Clear Answers",
		&[
			Insert("Current Question", "clear"),
			Insert("Document", "clear-document"),
		],
	),
	Sub("Check Answer", &[Off("Check Answer")]),
	Sub("Insert", &[Off("Expression Box"), Off("Chem Box")]),
	Sub("Format", &[Off("Format text...")]),
];

/// The menu once Check Answer works.
pub const CHECK_MENU: &[Item] = &[
	Sub(
		"Clear Answers",
		&[
			Insert("Current Question", "clear"),
			Insert("Document", "clear-document"),
		],
	),
	Sub("Check Answer", &[Insert("Check Answer", "check")]),
	Sub("Insert", &[Off("Expression Box"), Off("Chem Box")]),
	Sub("Format", &[Off("Format text...")]),
];

/// TI's Check Answer messages.
pub const CORRECT: &str = "Your current answer is correct.";
/// The other one.
pub const INCORRECT: &str = "Your current answer is incorrect.";

/// A Question pane. Clones share it.
#[derive(Clone)]
pub struct QuestionView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::ScrolledWindow,
	/// The question text.
	pub prompt: gtk::Label,
	/// One button per choice, in the document's order.
	pub choices: Vec<gtk::CheckButton>,
	/// The answer box of an open response.
	pub text: Option<gtk::TextView>,
	/// `Correct Answer:` after Show Correct Answer.
	pub shown: gtk::Label,
	question: Question,
	tab: WeakTab,
	pane: PaneId,
	/// The view is being filled or rebuilt: toggles are not answers.
	quiet: Cell<bool>,
	detached: Cell<bool>,
	/// The text last stored, so a flush without a change stores nothing.
	stored: RefCell<String>,
}

impl std::ops::Deref for QuestionView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

fn add_css() {
	thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
	if DONE.replace(true) {
		return;
	}
	if let Some(display) = gdk::Display::default() {
		let p = gtk::CssProvider::new();
		p.load_from_string(
			".question-prompt { background: alpha(currentColor, 0.1); padding: 10px 12px; }\n\
			 .question-answer { padding: 12px 24px; }\n\
			 .question-text { border: 2px solid alpha(currentColor, 0.3); padding: 6px; min-height: 5em; }\n\
			 .question-correct { font-weight: bold; }",
		);
		gtk::style_context_add_provider_for_display(&display, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	}
}

impl QuestionView {
	/// The view of the Question page on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId, q: &Question) -> QuestionView {
		add_css();
		let editable = !tab.is_read_only();
		let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
		let prompt = gtk::Label::builder()
			.label(&q.prompt)
			.wrap(true)
			.xalign(0.0)
			.selectable(true)
			.css_classes(["question-prompt"])
			.build();
		body.append(&prompt);
		let answer = gtk::Box::new(gtk::Orientation::Vertical, 8);
		answer.add_css_class("question-answer");
		body.append(&answer);
		let mut choices = Vec::new();
		let mut text = None;
		match q.kind {
			QuestionKind::MultipleChoice | QuestionKind::MultipleResponse => {
				let single = q.kind == QuestionKind::MultipleChoice;
				for c in &q.choices {
					let b = gtk::CheckButton::with_label(&c.text);
					if single && let Some(first) = choices.first() {
						b.set_group(Some(first));
					}
					b.set_sensitive(editable);
					answer.append(&b);
					choices.push(b);
				}
			}
			QuestionKind::Open | QuestionKind::Chemistry => {
				let t = gtk::TextView::builder()
					.wrap_mode(gtk::WrapMode::WordChar)
					.editable(editable)
					.css_classes(["question-text"])
					.build();
				t.update_property(&[gtk::accessible::Property::Label("Answer")]);
				super::notes::keep_xml_chars(&t.buffer());
				answer.append(&t);
				text = Some(t);
			}
			_ => {
				// ponytail: expression, equation, point and list answers are not built yet; the
				// question shows read-only until they are (status file `next:`).
				let l = gtk::Label::new(Some("This question type cannot be answered here yet."));
				l.set_xalign(0.0);
				l.add_css_class("dim-label");
				answer.append(&l);
			}
		}
		let shown = gtk::Label::builder().xalign(0.0).wrap(true).visible(false).build();
		answer.append(&shown);
		let root = gtk::ScrolledWindow::builder()
			.child(&body)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.build();
		root.update_property(&[gtk::accessible::Property::Label("Question")]);
		let v = QuestionView(Rc::new(Inner {
			root,
			prompt,
			choices,
			text,
			shown,
			question: q.clone(),
			tab: tab.downgrade(),
			pane,
			quiet: Cell::new(true),
			detached: Cell::new(false),
			stored: RefCell::default(),
		}));
		v.fill();
		for b in &v.choices {
			let weak = Rc::downgrade(&v.0);
			b.connect_toggled(move |b| {
				if let Some(v) = weak.upgrade().map(QuestionView)
					&& !v.quiet.get()
					&& (b.is_active() || v.question.kind == QuestionKind::MultipleResponse)
				{
					v.store_choices();
				}
			});
		}
		if let Some(t) = &v.text {
			let focus = gtk::EventControllerFocus::new();
			let weak = Rc::downgrade(&v.0);
			focus.connect_leave(move |_| {
				if let Some(v) = weak.upgrade() {
					QuestionView(v).flush();
				}
			});
			t.add_controller(focus);
		}
		v.quiet.set(false);
		v
	}

	/// Shows the stored answer.
	fn fill(&self) {
		match self.question.answer() {
			Some(Answer::Choices(ids)) => {
				for (b, c) in self.choices.iter().zip(&self.question.choices) {
					let id = c.id.as_deref().and_then(|i| i.parse::<u32>().ok());
					b.set_active(id.is_some_and(|i| ids.contains(&i)));
				}
			}
			Some(Answer::Text(t)) => {
				if let Some(v) = &self.text {
					v.buffer().set_text(&t);
				}
				// As shown: the box's filter makes a stored CR a LF, which is no edit to store.
				let shown = match self.answer() {
					Some(Answer::Text(s)) => s,
					_ => t,
				};
				*self.stored.borrow_mut() = shown;
			}
			None => {}
		}
	}

	/// The answer the page shows now.
	pub fn answer(&self) -> Option<Answer> {
		if let Some(t) = &self.text {
			let b = t.buffer();
			let s = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
			return (!s.is_empty()).then_some(Answer::Text(s));
		}
		let ids: Vec<u32> = self
			.choices
			.iter()
			.zip(&self.question.choices)
			.filter(|(b, _)| b.is_active())
			.filter_map(|(_, c)| c.id.as_deref()?.parse().ok())
			.collect();
		(!ids.is_empty()).then_some(Answer::Choices(ids))
	}

	fn store_choices(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let edit = match self.answer() {
			Some(a) => QuestionEdit::Answer(a),
			None => QuestionEdit::Clear,
		};
		tab.apply_from(Edit::Question { pane: self.pane, edit }, Some(self.pane));
	}

	/// Stores typed text the document does not have yet.
	pub fn flush(&self) {
		if self.detached.get() || self.text.is_none() {
			return;
		}
		let now = match self.answer() {
			Some(Answer::Text(t)) => t,
			_ => String::new(),
		};
		if *self.stored.borrow() == now {
			return;
		}
		let Some(tab) = self.tab.upgrade() else { return };
		let edit = if now.is_empty() {
			QuestionEdit::Clear
		} else {
			QuestionEdit::Answer(Answer::Text(now.clone()))
		};
		if tab.apply_from(Edit::Question { pane: self.pane, edit }, Some(self.pane)) {
			*self.stored.borrow_mut() = now;
		}
	}

	/// The view is going away.
	pub fn detach(&self) {
		self.detached.set(true);
	}

	/// Gives the keyboard to the answer area.
	pub fn focus(&self) {
		match (&self.text, self.choices.first()) {
			(Some(t), _) => _ = t.grab_focus(),
			(None, Some(b)) => _ = b.grab_focus(),
			_ => _ = self.prompt.grab_focus(),
		}
	}

	/// Whether Check Answer works: a self-check document with an answer selected.
	pub fn can_check(&self) -> bool {
		self.question.self_check && self.answer().is_some()
	}

	/// TI's verdict on the shown answer: `None` without an answer or anything to compare with.
	pub fn verdict(&self) -> Option<bool> {
		self.question.check(&self.answer()?)
	}

	/// Show Correct Answer: marks the right choices, or shows the accepted answer under the box.
	pub fn show_correct(&self) {
		for (b, c) in self.choices.iter().zip(&self.question.choices) {
			if c.correct {
				b.add_css_class("question-correct");
				b.set_label(Some(&format!("{} \u{2713}", c.text)));
			}
		}
		if let Some(a) = self.question.accepted.first() {
			self.shown.set_label(&format!("Correct Answer: {a}"));
			self.shown.set_visible(true);
		}
	}

	/// Check Answer, as TI asks it: right gives OK, wrong offers Show Correct Answer and Try Again. An open
	/// response gets no verdict: its suggested answer shows at the bottom.
	pub fn check_answer(&self) {
		self.flush();
		if !self.can_check() {
			return;
		}
		let Some(win) = self.tab.upgrade().and_then(|t| t.window()) else {
			return;
		};
		let Some(right) = self.verdict() else {
			self.show_correct();
			return;
		};
		let v = self.clone();
		let parent = win.win.clone();
		glib::spawn_future_local(async move {
			if right {
				dialogs::ask(&parent, "Check Answer", CORRECT, &["OK"], 0).await;
			} else if dialogs::ask(
				&parent,
				"Check Answer",
				INCORRECT,
				&["Show Correct Answer", "Try Again"],
				1,
			)
			.await
				== Some(0)
			{
				v.show_correct();
			}
		});
	}
}

/// The Document Tools menu of the active Question page.
pub fn tools_menu(view: Option<&QuestionView>) -> gio::Menu {
	let items = if view.is_some_and(QuestionView::can_check) {
		CHECK_MENU
	} else {
		MENU
	};
	super::editor::calc_menu(items, "question-menu")
}

/// Runs a menu command of the Question page.
pub fn menu(tab: &DocTab, view: &QuestionView, command: &str) {
	match command {
		"check" => view.check_answer(),
		"clear" => {
			view.flush();
			tab.apply(Edit::Question {
				pane: view.pane,
				edit: QuestionEdit::Clear,
			});
		}
		"clear-document" => {
			view.flush();
			clear_document(tab);
		}
		_ => {}
	}
}

/// Clear Answers ▸ Document: every answered question of the document, one undo step.
pub fn clear_document(tab: &DocTab) -> bool {
	let edits: Vec<Edit> = {
		let doc = tab.doc.borrow();
		doc.problems()
			.flat_map(|p| p.pages().collect::<Vec<_>>())
			.flat_map(|pg| pg.panes().collect::<Vec<_>>())
			.filter(|p| matches!(p.app(), Ok(App::Question(q)) if q.response.is_some()))
			.map(|p| Edit::Question {
				pane: p.id(),
				edit: QuestionEdit::Clear,
			})
			.collect()
	};
	tab.transaction("Clear Answers", edits, None, false)
}
