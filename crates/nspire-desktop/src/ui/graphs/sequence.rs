//! Sequences `u1(n)=…` on the Graphs page: a dot per term, the label beside the first one, and TI's three entry
//! rows, the body, `Initial Terms:=` and `1≤n≤99 nstep=1`.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use nspire_doc::apps::{Graphs, GraphsEdit, SEQUENCE_RANGE};
use nspire_math::MathNode;
use nspire_math::eval::{Environment, NoEnvironment, compile};
use nspire_math::format::AngleMode;

use super::{COLOURS, Definitions, EntryKind, GraphsView, MathView, SLOTS, colour_of, gdk};
use crate::model::sequence::{Rule, Sequences};
use crate::ui::editor::DocTab;
use nspire_cas::Cas;

/// A sequence as drawn.
pub(super) struct Sequence {
	/// `u1`.
	pub name: String,
	pub body: MathNode,
	/// The first terms as typed.
	pub initial: Vec<MathNode>,
	pub range: [i64; 3],
	pub colour: Option<gdk::RGBA>,
	pub visible: bool,
	pub label: MathView,
	/// `[n, dx, dy]` ([`nspire_doc::apps::Sequence::label`]).
	pub anchor: Option<[f64; 3]>,
	pub id: u32,
	/// `(n, u(n))`, once worked out.
	pub terms: Vec<(f64, f64)>,
}

impl Sequence {
	/// The term nearest `n`, an index into `terms`.
	pub fn nearest(&self, n: f64) -> Option<usize> {
		(0..self.terms.len()).min_by(|&a, &b| {
			let gap = |i: usize| (self.terms[i].0 - n).abs();
			gap(a).total_cmp(&gap(b))
		})
	}
}

/// First terms as typed, `1` or `1,2`; `None` for a syntax error and, as in TI's software, for `{1,2}`.
fn typed_terms(text: &str) -> Option<Vec<MathNode>> {
	match nspire_math::parse(&format!("{{{text}}}")) {
		Ok(MathNode::List(items)) if !items.iter().any(|i| matches!(i, MathNode::List(_))) => Some(items),
		_ => None,
	}
}

fn values(initial: &[MathNode], env: &dyn Environment, angle: AngleMode) -> Vec<f64> {
	initial
		.iter()
		.map(|t| compile(t, "n", env, angle).map_or(f64::NAN, |f| f.eval(0.0)))
		.collect()
}

impl GraphsView {
	/// Take the page's sequences from `graphs`; terms already worked out stay until new ones arrive.
	pub(super) fn reload_sequences(&self, graphs: &Graphs, dark: bool) {
		let old = self.sequences.take();
		for s in &old {
			self.marks.remove(&s.label);
		}
		*self.sequences.borrow_mut() = graphs
			.sequences
			.iter()
			.take(SLOTS as usize)
			.filter_map(|s| {
				let body = nspire_math::parse(&s.expr).ok()?;
				let text = format!("{}(n)={}", s.name, nspire_math::to_linear(&body));
				let label = MathView::new(nspire_math::parse(&text).ok().as_ref());
				let rgb = COLOURS.iter().find(|c| c.1 == s.colour).map_or(s.colour, |c| c.0);
				if rgb != 0 {
					label.add_css_class(&format!("graph-{rgb:06x}"));
				}
				label.set_visible(false);
				self.marks.put(&label, 0.0, 0.0);
				Some(Sequence {
					terms: old
						.iter()
						.find(|o| o.name == s.name && o.body == body && o.range == s.range)
						.map(|o| o.terms.clone())
						.unwrap_or_default(),
					name: s.name.clone(),
					body,
					initial: s.initial.iter().filter_map(|t| nspire_math::parse(t).ok()).collect(),
					range: s.range,
					colour: colour_of(s.colour, dark),
					visible: s.visible,
					label,
					anchor: s.label,
					id: s.id.unwrap_or(0),
				})
			})
			.collect();
	}

	/// Work the terms out on the problem's CAS thread, with its variables.
	pub(super) fn compute_sequences(&self, tab: &DocTab) {
		let rules: Vec<(String, MathNode, Vec<MathNode>, [i64; 3])> = self
			.sequences
			.borrow()
			.iter()
			.map(|s| (s.name.clone(), s.body.clone(), s.initial.clone(), s.range))
			.collect();
		if rules.is_empty() {
			return;
		}
		let generation = self.generation.get();
		let angle = self.angle();
		let cas = tab.cas(self.pane.problem);
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let terms = cas
				.call(move |c| {
					let env = Definitions(c.definitions());
					let initial: Vec<Vec<f64>> = rules.iter().map(|r| values(&r.2, &env, angle)).collect();
					let rules: Vec<Rule> = rules
						.iter()
						.zip(&initial)
						.map(|(r, initial)| Rule {
							name: &r.0,
							body: &r.1,
							initial,
							range: r.3,
						})
						.collect();
					Sequences::new(&rules, &env, angle).terms()
				})
				.await;
			let (Some(v), Some(terms)) = (weak.upgrade().map(GraphsView), terms) else {
				return;
			};
			if v.generation.get() == generation {
				for (s, t) in v.sequences.borrow_mut().iter_mut().zip(terms) {
					s.terms = t;
				}
				v.place_marks();
				v.area.queue_draw();
			}
		});
	}

	/// The first free slot of a sequence on the page.
	pub(super) fn free_sequence_slot(&self) -> u32 {
		let sequences = self.sequences.borrow();
		let used = |n: u32| {
			let name = format!("u{n}");
			sequences.iter().any(|s| s.name.eq_ignore_ascii_case(&name))
		};
		(1..=SLOTS).find(|&n| !used(n)).unwrap_or(SLOTS)
	}

	/// A sequence in the entry line.
	pub(super) fn show_sequence_entry(&self, keep: bool) {
		let name = format!("u{}", self.slot.get());
		let sequences = self.sequences.borrow();
		let found = sequences.iter().find(|s| s.name.eq_ignore_ascii_case(&name));
		let prompt = format!("{name}(n)=");
		if !(keep && self.prompt.label() == prompt) {
			let initial: Vec<String> =
				found.map_or(Vec::new(), |s| s.initial.iter().map(nspire_math::to_linear).collect());
			self.prompt.set_label(&prompt);
			self.entry
				.set_text(&found.map_or(String::new(), |s| nspire_math::to_linear(&s.body)));
			self.entry2.set_text(&initial.join(","));
			self.show_range(found.map_or(SEQUENCE_RANGE, |s| s.range).map(|v| v as f64));
		}
		let (defined, visible) = (found.is_some(), found.is_some_and(|s| s.visible));
		drop(sequences);
		self.prompt2.set_label("Initial Terms:=");
		self.range_marks[0].set_label("≤n≤");
		self.range_marks[1].set_label(" nstep=");
		self.row2.set_visible(true);
		self.range_row.set_visible(true);
		let editable = self.tab.upgrade().is_some_and(|t| !t.is_read_only());
		self.check.set_sensitive(editable && defined);
		if self.check.is_active() != visible {
			self.check.set_active(visible);
		}
	}

	/// The sequence in the entry line as an edit, or TI's message.
	pub(super) fn typed_sequence(&self) -> Result<GraphsEdit, String> {
		let name = format!("u{}", self.slot.get());
		let expr = nspire_math::parse(&self.entry.text()).map_err(|e| format!("Syntax error: {e}"))?;
		let text = self.entry2.text();
		let initial = if text.trim().is_empty() {
			Vec::new()
		} else {
			typed_terms(&text).ok_or("Invalid initial terms")?
		};
		let [first, last, step] = self.typed_range().ok_or("Invalid value(s)")?;
		let whole = |v: f64| (v.fract() == 0.0 && v.abs() < 1e9).then_some(v as i64);
		let (Some(first), Some(last)) = (whole(first), whole(last)) else {
			return Err("Min and max must be integers".into());
		};
		let Some(step) = whole(step).filter(|s| *s > 0) else {
			return Err("nStep must be a positive integer".into());
		};
		if first > last {
			return Err("Error: Invalid value(s).  Minimums must be smaller than maximums".into());
		}
		let range = [first, last, step];
		let known = values(&initial, &NoEnvironment, AngleMode::Radian);
		let rules = [Rule {
			name: &name,
			body: &expr,
			initial: &known,
			range,
		}];
		if Sequences::new(&rules, &NoEnvironment, AngleMode::Radian).too_few_initial(0) {
			return Err("Too few initial terms".into());
		}
		Ok(GraphsEdit::SetSequence {
			name,
			expr,
			initial,
			range,
		})
	}

	/// Enter on a sequence entry: define it, then hide the line.
	pub(super) fn enter_sequence(&self) {
		match self.typed_sequence() {
			Ok(edit) => self.define(edit),
			Err(message) => self.refuse(message),
		}
	}

	/// For tests: a sequence's terms as drawn.
	pub fn sequence_terms(&self, name: &str) -> Option<Vec<(f64, f64)>> {
		self.sequences
			.borrow()
			.iter()
			.find(|s| s.name == name && s.visible)
			.map(|s| s.terms.clone())
	}

	/// Up / Down between a sequence's rows is the entry line's; the kinds with a second row.
	pub(super) fn has_second_row(&self) -> bool {
		matches!(
			self.kind.get(),
			EntryKind::Parametric | EntryKind::Scatter | EntryKind::Sequence
		)
	}
}
