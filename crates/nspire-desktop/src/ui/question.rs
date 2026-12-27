//! The Question page as a student sees it (TI 6.3, ui-reference 12.25): the question in a grey band, the answer
//! area below. Multiple choice shows round buttons, multiple response check boxes, an open response a text box
//! that takes expression and chem boxes, and the other types a box for each part of the answer. Every answer is
//! stored in the document as TI saves it (`nspire-doc`'s Question edits); Check Answer, only in a self-check
//! document, compares with the teacher's answer; Clear Answers takes answers off again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_cas::{Cas, CasError, GiacCas};
use nspire_doc::apps::{
	Answer, AnswerRun, App, AppKind, Field, FieldRole, Question, QuestionEdit, QuestionKind, SpotKind, answer_runs,
	answer_text, number,
};
use nspire_doc::{Edit, PaneId};
use nspire_math::BinaryOp;
use nspire_math::MathNode;
use nspire_math::eval::{NoEnvironment, Value};
use nspire_math::format::DisplaySettings;

use super::dialogs;
use super::editor::{DocTab, WeakTab};
use super::mathview::MathEdit;
use crate::cas::CasWorker;
use crate::model::calcmenu::Item::{self, Insert, Off, Sub};
use crate::model::mathbox::chem_text;

mod image;
mod prompt;

const CLEAR: Item = Sub(
	"Clear Answers",
	&[
		Insert("Current Question", "clear"),
		Insert("Document", "clear-document"),
	],
);

/// TI's Check Answer messages.
pub const CORRECT: &str = "Your current answer is correct.";
/// The other one.
pub const INCORRECT: &str = "Your current answer is incorrect.";

/// TI's grey text in an empty box of an open response.
pub const HINT: &str = "Student: Type response here.";

/// The graph of a Drop Points question goes from this far below zero to this far above it, both ways.
const SPAN: f64 = 10.0;

/// A Question pane. Clones share it.
#[derive(Clone)]
pub struct QuestionView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::ScrolledWindow,
	/// The question text.
	pub prompt: gtk::Label,
	/// One button per choice or point, in the document's order.
	pub choices: Vec<gtk::CheckButton>,
	/// One box per label on the picture of an image question.
	pub labels: Vec<gtk::Entry>,
	/// The answer box of an open response.
	pub text: Option<gtk::TextView>,
	/// The answer box of a chemistry question.
	pub chem: Option<gtk::Entry>,
	/// The boxes of the other questions, with the teacher's start, in the document's order.
	pub fields: Vec<MathEdit>,
	/// The graph of a Drop Points question.
	pub graph: Option<gtk::DrawingArea>,
	/// `Correct Answer:` after Show Correct Answer, or why an answer is not stored.
	pub shown: gtk::Label,
	/// The expression and chem boxes in the open response.
	insets: RefCell<Vec<(gtk::TextChildAnchor, Inset)>>,
	question: Question,
	dressed: prompt::Dressed,
	tab: WeakTab,
	pane: PaneId,
	/// The view is being filled or rebuilt: toggles are not answers.
	quiet: Cell<bool>,
	detached: Cell<bool>,
	/// The answer last stored, so a flush without a change stores nothing.
	stored: RefCell<Option<Answer>>,
}

/// A box between the words of an open response.
enum Inset {
	Expression(MathEdit),
	Chem(gtk::Entry),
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
			 .question-field { border: 2px solid alpha(currentColor, 0.3); padding: 4px 6px; }\n\
			 .question-correct { font-weight: bold; }\n\
			 .question-spot label { background: white; color: black; font-weight: bold; }\n\
			 .question-spot entry, .question-spot check, .question-spot radio { background: white; color: black; \
			 border: 1px solid black; }\n\
			 .question-spot entry { border-radius: 0; caret-color: black; min-height: 0; padding: 2px 4px; }",
		);
		gtk::style_context_add_provider_for_display(&display, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	}
}

/// A chem field: digits typed after an element become subscripts, as TI shows them.
fn chem_entry(text: &str) -> gtk::Entry {
	let e = gtk::Entry::builder().text(text).has_frame(false).build();
	super::notes::keep_xml_chars_in(&e);
	e.connect_changed(super::notes::subscript_typing);
	e
}

/// What stands before the box `i` of a list question.
fn list_label(f: &Field, i: usize) -> String {
	match f.name.trim() {
		"" => format!("list{}", i + 1),
		_ => f.name.clone(),
	}
}

/// One box per part of the answer, with TI's labels; the two boxes of a point share a row.
fn field_boxes(q: &Question, answer: &gtk::Box) -> Vec<MathEdit> {
	let equation = q.kind == QuestionKind::Equation;
	let left = match (equation, q.function) {
		(false, _) => "",
		(true, false) => "y=",
		(true, true) => "f(x)=",
	};
	let row = || {
		let r = gtk::Box::new(gtk::Orientation::Horizontal, 6);
		answer.append(&r);
		r
	};
	let word = |r: &gtk::Box, text: &str| {
		let l = gtk::Label::new(Some(text));
		// The teacher's name of a list may be a sentence, which must not widen the page.
		if q.kind == QuestionKind::Lists {
			l.set_ellipsize(gtk::pango::EllipsizeMode::End);
			l.set_max_width_chars(20);
			l.set_tooltip_text(Some(text));
		}
		r.append(&l);
	};
	let mut current = row();
	let mut steps = 0;
	let mut out = Vec::new();
	for (i, f) in q.fields.iter().enumerate() {
		let e = MathEdit::new();
		e.set_text(&f.text);
		e.set_editable(f.role != FieldRole::Start);
		e.set_hexpand(true);
		e.add_css_class("question-field");
		let second = q.kind == QuestionKind::Coordinates && i % 2 == 1;
		if i > 0 && !second {
			current = row();
		}
		let name = match (f.role, &q.kind) {
			(FieldRole::Start, _) if equation => "Starting equation:".to_owned(),
			(FieldRole::Start, _) => "Starting expression:".to_owned(),
			(FieldRole::Step, _) => {
				steps += 1;
				if steps == 1 {
					word(&current, "Steps:");
					current = row();
				}
				format!("{steps}.")
			}
			(FieldRole::Answer, QuestionKind::Coordinates) => if second { "," } else { "(" }.to_owned(),
			(FieldRole::Answer, QuestionKind::Lists) => list_label(f, i),
			(FieldRole::Answer, _) if q.show_work => format!("Final answer: {left}"),
			(FieldRole::Answer, QuestionKind::Number) => "Enter number:".to_owned(),
			(FieldRole::Answer, _) if equation => left.to_owned(),
			(FieldRole::Answer, _) => "Enter expression:".to_owned(),
		};
		word(&current, &name);
		current.append(&e);
		if second {
			word(&current, ")");
		}
		let name = match (&q.kind, second) {
			(QuestionKind::Coordinates, false) => "x",
			(QuestionKind::Coordinates, true) => "y",
			_ => name.trim(),
		};
		e.update_property(&[gtk::accessible::Property::Label(name)]);
		out.push(e);
	}
	out
}

/// The graph of a Drop Points question: grid, axes and `points`, with their coordinates if `labels`.
fn draw_points(
	cr: &gtk::cairo::Context,
	ink: &gdk::RGBA,
	(w, h): (f64, f64),
	points: impl Iterator<Item = (f64, f64)>,
	labels: bool,
) {
	let place = |x: f64, y: f64| ((x / SPAN + 1.0) * w / 2.0, (1.0 - y / SPAN) * h / 2.0);
	let colour = |alpha: f32| {
		let part = f64::from;
		cr.set_source_rgba(part(ink.red()), part(ink.green()), part(ink.blue()), part(alpha));
	};
	cr.set_line_width(1.0);
	for k in nspire_plot::ticks(-SPAN, SPAN, 1.0) {
		let (x, y) = place(k, k);
		colour(if k == 0.0 { 1.0 } else { 0.2 });
		cr.move_to(x, 0.0);
		cr.line_to(x, h);
		cr.move_to(0.0, y);
		cr.line_to(w, y);
		let _ = cr.stroke();
	}
	colour(1.0);
	for (px, py) in points {
		let (x, y) = place(px, py);
		cr.new_path();
		cr.arc(x, y, 4.0, 0.0, std::f64::consts::TAU);
		let _ = cr.fill();
		let text = format!("({px},{py})").replace('-', "\u{2212}");
		if let Some(size) = cr.text_extents(&text).ok().filter(|_| labels) {
			// Inside the graph, also beside its right edge and under its top one.
			cr.move_to(
				(x + 6.0).min(w - size.width() - 4.0),
				(y - 6.0).max(size.height() + 2.0),
			);
			let _ = cr.show_text(&text);
		}
	}
}

impl QuestionView {
	/// The view of the Question page on `pane`.
	pub fn new(tab: &DocTab, pane: PaneId, q: &Question) -> QuestionView {
		add_css();
		let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
		let dressed = prompt::Dressed::default();
		let (band, prompt) = prompt::build(tab, q, &dressed);
		body.append(&band);
		let answer = gtk::Box::new(gtk::Orientation::Vertical, 8);
		answer.add_css_class("question-answer");
		body.append(&answer);
		let mut choices = Vec::new();
		let mut text = None;
		let mut chem = None;
		let mut fields = Vec::new();
		let mut graph = None;
		let mut labels = Vec::new();
		match q.kind {
			_ if q.image.is_some() => {}
			QuestionKind::MultipleChoice | QuestionKind::MultipleResponse => {
				let single = q.kind == QuestionKind::MultipleChoice;
				for c in &q.choices {
					let b = gtk::CheckButton::with_label(&c.text);
					if let Some(l) = b.last_child().and_downcast::<gtk::Label>() {
						l.set_wrap(true);
						l.set_xalign(0.0);
						dressed.add(&l, c.looks.clone());
					}
					if single && let Some(first) = choices.first() {
						b.set_group(Some(first));
					}
					answer.append(&b);
					choices.push(b);
				}
			}
			QuestionKind::Open => {
				let lines = gtk::Adjustment::default();
				let t = gtk::TextView::builder()
					.wrap_mode(gtk::WrapMode::WordChar)
					.vadjustment(&lines)
					.css_classes(["question-text"])
					.build();
				t.update_property(&[gtk::accessible::Property::Label("Answer")]);
				// GTK measures a text before it has its width, and drops the resize it asks for as it gets it.
				let weak = t.downgrade();
				lines.connect_changed(move |_| {
					let weak = weak.clone();
					glib::idle_add_local_once(move || {
						if let Some(t) = weak.upgrade() {
							t.queue_resize();
						}
					});
				});
				super::notes::keep_xml_chars(&t.buffer());
				let hint = gtk::Label::builder().label(HINT).can_target(false).build();
				hint.add_css_class("dim-label");
				t.add_overlay(&hint, 0, 0);
				let composed = hint.clone();
				t.connect_preedit_changed(move |t, text| {
					composed.set_visible(text.is_empty() && t.buffer().char_count() == 0);
				});
				t.buffer()
					.connect_changed(move |b| hint.set_visible(b.char_count() == 0));
				answer.append(&t);
				text = Some(t);
			}
			QuestionKind::Chemistry => {
				let e = chem_entry("");
				e.add_css_class("question-field");
				e.update_property(&[gtk::accessible::Property::Label("Answer")]);
				answer.append(&e);
				chem = Some(e);
			}
			QuestionKind::Other(_) => {
				let l = gtk::Label::new(Some(
					"This question is a script of TI's software. It cannot be answered here.",
				));
				l.set_xalign(0.0);
				l.set_wrap(true);
				l.add_css_class("dim-label");
				answer.append(&l);
			}
			_ if q.dropped => {
				let boxes = gtk::Box::new(gtk::Orientation::Vertical, 8);
				fields = field_boxes(q, &boxes);
				let g = gtk::DrawingArea::builder()
					.content_width(220)
					.content_height(220)
					.valign(gtk::Align::Start)
					.accessible_role(gtk::AccessibleRole::Img)
					.build();
				g.update_property(&[gtk::accessible::Property::Label("Graph of the points")]);
				let beside = gtk::Box::new(gtk::Orientation::Horizontal, 16);
				beside.append(&boxes);
				beside.append(&g);
				answer.append(&beside);
				graph = Some(g);
			}
			_ => fields = field_boxes(q, &answer),
		}
		// TI's page has a spreadsheet here.
		if q.kind == QuestionKind::Lists {
			let l = gtk::Label::new(Some("Commas separate the values of a list, as in 1,2,3."));
			l.set_xalign(0.0);
			l.set_wrap(true);
			l.add_css_class("dim-label");
			answer.append(&l);
		}
		for (i, (f, e)) in q.fields.iter().zip(&fields).enumerate().filter(|(_, (f, _))| f.fixed) {
			let name = list_label(f, i);
			let l = gtk::Label::new(Some(&format!(
				"{name}: TI's software shows the teacher's column in place of this answer."
			)));
			l.set_xalign(0.0);
			l.set_wrap(true);
			answer.append(&l);
			e.update_property(&[gtk::accessible::Property::Description(&l.text())]);
		}
		if let Some(image) = &q.image {
			let picture = image::build(tab, image);
			body.insert_child_after(&picture.root, Some(&band));
			(choices, labels) = (picture.choices, picture.labels);
		}
		let shown = gtk::Label::builder().xalign(0.0).wrap(true).visible(false).build();
		answer.append(&shown);
		// Lies over a text with colours, and draws nothing: it is drawn again when the theme or Print changes them.
		let over = gtk::DrawingArea::builder().can_target(false).build();
		let page = gtk::Overlay::builder().child(&body).build();
		if !dressed.is_empty() {
			page.add_overlay(&over);
		}
		let root = gtk::ScrolledWindow::builder()
			.child(&page)
			.hscrollbar_policy(gtk::PolicyType::Never)
			.build();
		root.update_property(&[gtk::accessible::Property::Label("Question")]);
		// A picture gives up its height unless the page takes its natural one.
		if let Some(v) = root.child().and_downcast::<gtk::Viewport>() {
			v.set_vscroll_policy(gtk::ScrollablePolicy::Natural);
		}
		let v = QuestionView(Rc::new(Inner {
			root,
			prompt,
			choices,
			labels,
			text,
			chem,
			fields,
			graph,
			shown,
			insets: RefCell::default(),
			question: q.clone(),
			dressed,
			tab: tab.downgrade(),
			pane,
			quiet: Cell::new(true),
			detached: Cell::new(false),
			stored: RefCell::default(),
		}));
		v.fill();
		let several =
			q.kind == QuestionKind::MultipleResponse || q.image.as_ref().is_some_and(|i| i.kind == SpotKind::Several);
		for b in &v.choices {
			let weak = Rc::downgrade(&v.0);
			b.connect_toggled(move |b| {
				if let Some(v) = weak.upgrade().map(QuestionView)
					&& !v.quiet.get()
					&& (b.is_active() || several)
				{
					v.store(v.answer());
				}
			});
		}
		let boxes = v.fields.iter().map(|f| f.upcast_ref::<gtk::Widget>());
		let boxes = boxes.chain(v.text.iter().map(|t| t.upcast_ref()));
		let boxes = boxes.chain(v.labels.iter().map(|e| e.upcast_ref()));
		for b in boxes.chain(v.chem.iter().map(|e| e.upcast_ref())) {
			super::on_leave(b, Rc::downgrade(&v.0), |v| QuestionView(v).flush());
		}
		for f in &v.fields {
			let weak = Rc::downgrade(&v.0);
			f.connect_activate(move |_| {
				if let Some(v) = weak.upgrade() {
					QuestionView(v).flush();
				}
			});
		}
		for e in &v.labels {
			let weak = Rc::downgrade(&v.0);
			e.connect_activate(move |_| {
				if let Some(v) = weak.upgrade() {
					QuestionView(v).flush();
				}
			});
		}
		v.connect_graph();
		let weak = Rc::downgrade(&v.0);
		over.connect_map(move |_| {
			if let Some(v) = weak.upgrade() {
				v.dressed.recolour();
			}
		});
		let weak = Rc::downgrade(&v.0);
		over.set_draw_func(move |_, _, _, _| {
			if weak.upgrade().is_some_and(|v| !v.dressed.is_coloured()) {
				// A text cannot change while it is drawn.
				let weak = weak.clone();
				glib::idle_add_local_once(move || {
					if let Some(v) = weak.upgrade() {
						v.dressed.recolour();
					}
				});
			}
		});
		v.quiet.set(false);
		v
	}

	/// All that shows of the page has its colours.
	pub(super) fn settled(&self) -> bool {
		self.dressed.is_coloured()
	}

	/// Draws the points that the boxes hold. A click puts the first point without coordinates, or else the nearest
	/// one, on the nearest whole numbers; the boxes take every other value.
	fn connect_graph(&self) {
		let Some(graph) = &self.graph else { return };
		let weak = Rc::downgrade(&self.0);
		graph.set_draw_func(move |g, cr, w, h| {
			if let Some(v) = weak.upgrade() {
				let points = QuestionView(v.clone()).points().into_iter().flatten();
				draw_points(cr, &g.color(), (w.into(), h.into()), points, v.question.show_labels);
			}
		});
		for f in &self.fields {
			let graph = graph.clone();
			f.connect_changed(move |_| graph.queue_draw());
		}
		let click = gtk::GestureClick::new();
		let weak = Rc::downgrade(&self.0);
		click.connect_released(move |c, _, x, y| {
			let (Some(v), Some(g)) = (weak.upgrade().map(QuestionView), c.widget()) else {
				return;
			};
			let at = |p: f64, size: i32| ((p / f64::from(size) * 2.0 - 1.0) * SPAN).round().clamp(-SPAN, SPAN);
			// Adding zero takes the sign off a zero.
			let (x, y) = (at(x, g.width()) + 0.0, 0.0 - at(y, g.height()));
			let points = v.points();
			let far = |p: &Option<(f64, f64)>| p.map_or(-1.0, |p| (p.0 - x).hypot(p.1 - y));
			let nearest = (0..points.len()).min_by(|&a, &b| far(&points[a]).total_cmp(&far(&points[b])));
			if let Some(i) = nearest {
				v.fields[2 * i].set_text(&x.to_string());
				v.fields[2 * i + 1].set_text(&y.to_string());
				g.queue_draw();
				v.flush();
			}
		});
		graph.add_controller(click);
	}

	/// The points that the boxes of a points question hold; `None` for one without two numbers.
	fn points(&self) -> Vec<Option<(f64, f64)>> {
		let boxes = self.fields.as_chunks::<2>().0;
		boxes
			.iter()
			.map(|[x, y]| number(&x.text()).zip(number(&y.text())))
			.collect()
	}

	/// Insert ▸ Expression Box and Chem Box: an empty box at the cursor of the open response, with the keyboard.
	fn add_box(&self, held: &AnswerRun) {
		let Some(view) = &self.text else {
			return;
		};
		let b = view.buffer();
		if let Some(w) = self.insert_box(&mut b.iter_at_mark(&b.get_insert()), held) {
			w.grab_focus();
		}
	}

	/// Shows the stored answer; the boxes of the other questions have theirs from the start.
	fn fill(&self) {
		match self.question.answer() {
			Some(Answer::Choices(ids)) => {
				for (b, c) in self.choices.iter().zip(&self.question.choices) {
					let id = c.id.as_deref().and_then(|i| i.parse::<u32>().ok());
					b.set_active(id.is_some_and(|i| ids.contains(&i)));
				}
			}
			Some(Answer::Labels(texts)) => {
				for (e, t) in self.labels.iter().zip(texts) {
					e.set_text(&t);
				}
			}
			Some(Answer::Text(t)) => {
				if let Some(e) = &self.chem {
					e.set_text(&chem_text(&t));
				}
				if let Some(b) = self.text.as_ref().map(TextViewExt::buffer) {
					// Else Ctrl+Z takes the stored answer away.
					b.begin_irreversible_action();
					for run in answer_runs(&t) {
						match run {
							AnswerRun::Text(t) => b.insert(&mut b.end_iter(), &t),
							held => _ = self.insert_box(&mut b.end_iter(), &held),
						}
					}
					b.end_irreversible_action();
				}
			}
			_ => {}
		}
		// As shown: the box's filter makes a stored CR a LF, which is no edit to store.
		*self.stored.borrow_mut() = self.answer();
	}

	/// Puts an expression or chem box into the open response at `at`; the box, for the keyboard.
	fn insert_box(&self, at: &mut gtk::TextIter, held: &AnswerRun) -> Option<gtk::Widget> {
		let view = self.text.as_ref()?;
		let anchor = view.buffer().create_child_anchor(at);
		let (inset, widget, name) = match held {
			AnswerRun::Text(_) => return None,
			AnswerRun::Expression(t) => {
				let e = MathEdit::new();
				e.set_text(t);
				(
					Inset::Expression(e.clone()),
					e.upcast::<gtk::Widget>(),
					"Expression Box",
				)
			}
			AnswerRun::Chem(t) => {
				let e = chem_entry(t);
				e.set_width_chars(8);
				(Inset::Chem(e.clone()), e.upcast(), "Chem Box")
			}
		};
		widget.add_css_class("math-box");
		widget.update_property(&[gtk::accessible::Property::Label(name)]);
		view.add_child_at_anchor(&widget, &anchor);
		self.insets.borrow_mut().push((anchor, inset));
		Some(widget)
	}

	/// The open response as TI writes it: its words, and its boxes in place.
	fn open_text(&self, view: &gtk::TextView) -> String {
		let b = view.buffer();
		let insets = self.insets.borrow();
		let mut runs = Vec::new();
		let mut words = String::new();
		let mut it = b.start_iter();
		while !it.is_end() {
			let anchor = it.child_anchor();
			let held = anchor
				.and_then(|a| insets.iter().find(|(x, _)| *x == a))
				.map(|(_, i)| match i {
					Inset::Expression(e) => AnswerRun::Expression(e.text()),
					Inset::Chem(e) => AnswerRun::Chem(e.text().into()),
				});
			match held {
				Some(run) => {
					runs.push(AnswerRun::Text(std::mem::take(&mut words)));
					runs.push(run);
				}
				None => words.push(it.char()),
			}
			it.forward_char();
		}
		runs.push(AnswerRun::Text(words));
		answer_text(&runs)
	}

	/// The answer the page shows now.
	pub fn answer(&self) -> Option<Answer> {
		let text = match (&self.text, &self.chem) {
			(Some(t), _) => Some(self.open_text(t)),
			(_, Some(e)) => Some(e.text().into()),
			_ => None,
		};
		if let Some(t) = text {
			return (!t.is_empty()).then_some(Answer::Text(t));
		}
		if !self.labels.is_empty() {
			let texts: Vec<String> = self.labels.iter().map(|e| e.text().into()).collect();
			return texts.iter().any(|t| !t.is_empty()).then_some(Answer::Labels(texts));
		}
		if !self.fields.is_empty() {
			let typed = self.fields.iter().zip(&self.question.fields);
			let texts: Vec<String> = typed
				.filter(|(_, f)| f.role != FieldRole::Start)
				.map(|(e, _)| e.text())
				.collect();
			return texts.iter().any(|t| !t.is_empty()).then_some(Answer::Fields(texts));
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

	fn store(&self, answer: Option<Answer>) -> bool {
		let Some(tab) = self.tab.upgrade() else { return false };
		let edit = answer.map_or(QuestionEdit::Clear, QuestionEdit::Answer);
		tab.apply_from(Edit::Question { pane: self.pane, edit }, Some(self.pane))
	}

	/// Stores typed answers the document does not have yet. A half-typed expression stays on the page, which says so;
	/// the document keeps what that box held.
	pub fn flush(&self) {
		if self.detached.get() || !self.choices.is_empty() {
			return;
		}
		let mut now = self.answer();
		if *self.stored.borrow() == now {
			return;
		}
		let mut bad = false;
		if let Some(Answer::Fields(texts)) = &mut now {
			for (i, t) in texts.iter_mut().enumerate() {
				// The list boxes take the elements without their braces.
				if !t.trim().is_empty()
					&& nspire_math::parse(t).is_err()
					&& nspire_math::parse(&format!("{{{t}}}")).is_err()
				{
					bad = true;
					*t = match &*self.stored.borrow() {
						Some(Answer::Fields(old)) => old.get(i).cloned().unwrap_or_default(),
						_ => String::new(),
					};
				}
			}
		}
		if matches!(&now, Some(Answer::Fields(t)) if t.iter().all(String::is_empty)) {
			now = None;
		}
		self.shown.set_visible(bad);
		if bad {
			self.shown.set_label("Not saved: an answer is not complete.");
			if *self.stored.borrow() == now {
				return;
			}
		}
		if self.store(now.clone()) {
			*self.stored.borrow_mut() = now;
		}
	}

	/// Takes half-typed answers out of their boxes: the document never had them. A teacher's start of a list stays.
	fn drop_typed(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let now = tab.doc.borrow().pane(self.pane).and_then(|p| p.app());
		let Ok(App::Question(now)) = now else { return };
		for (e, f) in self.fields.iter().zip(&now.fields) {
			if f.role != FieldRole::Start {
				e.set_text(&f.text);
			}
		}
		self.shown.set_visible(false);
	}

	/// The view is going away.
	pub fn detach(&self) {
		self.detached.set(true);
	}

	/// Gives the keyboard to the answer area.
	pub fn focus(&self) {
		let typed = self
			.fields
			.iter()
			.find(|f| f.is_editable())
			.map(|f| f.upcast_ref::<gtk::Widget>());
		let other = [
			self.text.as_ref().map(|t| t.upcast_ref()),
			self.chem.as_ref().map(|e| e.upcast_ref()),
			self.labels.first().map(|e| e.upcast_ref()),
			self.choices.first().map(|b| b.upcast_ref()),
			Some(self.prompt.upcast_ref()),
		];
		if let Some(w) = typed.or(other.into_iter().flatten().next()) {
			w.grab_focus();
		}
	}

	/// Whether Clear Answers works here: the document has an answer, or a box can hold one that it does not have yet.
	/// A click right after typing comes before the document has it, so boxes do not wait for that.
	pub fn can_clear(&self) -> bool {
		let boxes = self.text.is_some() || self.chem.is_some() || !(self.fields.is_empty() && self.labels.is_empty());
		boxes || self.tab.upgrade().is_some_and(|t| answered(&t).contains(&self.pane))
	}

	/// Whether Check Answer works: a self-check document with an answer selected.
	pub fn can_check(&self) -> bool {
		self.question.self_check && self.answer().is_some()
	}

	/// TI's verdict on the shown answer: `None` without an answer or anything to compare with, an error when the
	/// math engine could not tell.
	pub async fn verdict(&self) -> Result<Option<bool>, String> {
		let Some(answer) = self.answer() else { return Ok(None) };
		let q = self.question.clone();
		let settings = self.tab.upgrade().map(|t| t.doc.borrow().display_settings());
		let Some(settings) = settings.filter(|_| q.equivalent && matches!(answer, Answer::Fields(_))) else {
			return Ok(q.check(&answer, &mut |_, _| false));
		};
		// An engine of its own: a value the problem gives x would make 5x and x² the same.
		let cas = CasWorker::spawn(Vec::new());
		let told = cas.call(move |c| {
			let mut fault = None;
			let verdict = q.check(&answer, &mut |a, b| {
				equivalent(c, a, b, &settings).unwrap_or_else(|e| {
					fault = Some(e);
					false
				})
			});
			fault.filter(|_| verdict == Some(false)).map_or(Ok(verdict), Err)
		});
		told.await.unwrap_or_else(|| Err("The math engine stopped.".into()))
	}

	/// Show Correct Answer: marks the right choices, or shows the accepted answer under the box.
	pub fn show_correct(&self) {
		for (b, c) in self.choices.iter().zip(&self.question.choices) {
			// TI names the right points under the picture.
			if c.correct && self.question.image.is_none() {
				b.add_css_class("question-correct");
				b.set_label(Some(&format!("{} \u{2713}", c.text)));
			}
		}
		if let Some(a) = self.question.correct_answer() {
			let points = self.question.image.as_ref().map(|i| i.kind);
			let label = if self.question.kind == QuestionKind::Open {
				"Suggested Response:"
			} else if points == Some(SpotKind::Several) {
				"Correct Answers:"
			} else {
				"Correct Answer:"
			};
			let gap = if points == Some(SpotKind::Label) { "\n" } else { " " };
			self.shown.set_label(&format!("{label}{gap}{a}"));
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
		let v = self.clone();
		let parent = win.win.clone();
		glib::spawn_future_local(async move {
			// An answer that changed meanwhile has a verdict of its own.
			let verdict = loop {
				let asked = v.answer();
				let verdict = v.verdict().await;
				if v.answer() == asked {
					break verdict;
				}
			};
			let right = match verdict {
				Ok(Some(right)) => right,
				Ok(None) => return v.show_correct(),
				Err(e) => {
					let text = format!("The answer could not be checked: {e}");
					return dialogs::error(&parent, &text).await;
				}
			};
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

/// Whether two expressions are equivalent: their difference is zero, as it stands or multiplied out.
fn equivalent(c: &mut GiacCas, a: &str, b: &str, settings: &DisplaySettings) -> Result<bool, String> {
	let (Ok(a), Ok(b)) = (nspire_math::parse(a), nspire_math::parse(b)) else {
		return Ok(false);
	};
	let difference = MathNode::binary(BinaryOp::Sub, a, b);
	for entry in [difference.clone(), MathNode::call("expand", vec![difference])] {
		match c.evaluate(&entry, settings) {
			Ok(o) if is_zero(&o.value, settings) => return Ok(true),
			Ok(_) | Err(CasError::Ti(_)) => {}
			Err(e) => return Err(e.to_string()),
		}
	}
	Ok(false)
}

fn is_zero(value: &MathNode, settings: &DisplaySettings) -> bool {
	matches!(
		nspire_math::eval::evaluate(value, &NoEnvironment, settings),
		Ok(Value::Number(n)) if n.to_f64().abs() < 1e-9
	)
}

/// The Document Tools menu of the active Question page: Check Answer works in a self-check document once there is an
/// answer, Insert in an open response, Clear Answers once there is an answer **[TI]**.
pub fn tools_menu(view: Option<&QuestionView>) -> gio::Menu {
	let check = view.is_some_and(QuestionView::can_check);
	let open = view.is_some_and(|v| v.text.is_some());
	let typed = view.is_some_and(QuestionView::can_clear);
	let any = || {
		view.and_then(|v| v.tab.upgrade())
			.is_some_and(|t| !answered(&t).is_empty())
	};
	let items = [
		match typed {
			true => CLEAR,
			false if any() => Sub(
				"Clear Answers",
				&[Off("Current Question"), Insert("Document", "clear-document")],
			),
			false => Sub("Clear Answers", &[Off("Current Question"), Off("Document")]),
		},
		if check {
			Sub("Check Answer", &[Insert("Check Answer", "check")])
		} else {
			Sub("Check Answer", &[Off("Check Answer")])
		},
		if open {
			Sub(
				"Insert",
				&[
					Insert("Expression Box", "expression-box"),
					Insert("Chem Box", "chem-box"),
				],
			)
		} else {
			Sub("Insert", &[Off("Expression Box"), Off("Chem Box")])
		},
		Sub("Format", &[Off("Format text...")]),
	];
	super::editor::calc_menu(&items, "question-menu")
}

/// Runs a menu command of the Question page.
pub fn menu(tab: &DocTab, view: &QuestionView, command: &str) {
	match command {
		"check" => view.check_answer(),
		"expression-box" => view.add_box(&AnswerRun::Expression(String::new())),
		"chem-box" => view.add_box(&AnswerRun::Chem(String::new())),
		"clear" => {
			view.flush();
			if answered(tab).contains(&view.pane) {
				tab.apply(Edit::Question {
					pane: view.pane,
					edit: QuestionEdit::Clear,
				});
			}
			view.drop_typed();
		}
		"clear-document" => {
			view.flush();
			clear_document(tab);
			view.drop_typed();
		}
		_ => {}
	}
}

/// The questions of the document that have an answer to clear.
fn answered(tab: &DocTab) -> Vec<PaneId> {
	let doc = tab.doc.borrow();
	doc.problems()
		.flat_map(|p| p.pages().collect::<Vec<_>>())
		.flat_map(|pg| pg.panes().collect::<Vec<_>>())
		.filter(|p| p.kind() == AppKind::Question)
		// An unanswered question has a response too, an empty one.
		.filter(|p| matches!(p.app(), Ok(App::Question(q)) if q.is_answered()))
		.map(|p| p.id())
		.collect()
}

/// Clear Answers ▸ Document: every answered question of the document, one undo step.
pub fn clear_document(tab: &DocTab) -> bool {
	let clear = |pane| Edit::Question {
		pane,
		edit: QuestionEdit::Clear,
	};
	let edits = answered(tab).into_iter().map(clear).collect();
	tab.transaction("Clear Answers", edits, None, false)
}
