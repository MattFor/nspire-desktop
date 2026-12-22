//! Sequences `u1(n)=…` on the Graphs page: a dot per term, the label beside the first one, and TI's three entry
//! rows, the body, `Initial Terms:=` and `1≤n≤99 nstep=1`.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use nspire_doc::apps::{Graphs, GraphsEdit, SEQUENCE_RANGE, label_body};
use nspire_doc::sym::Variable;
use nspire_math::MathNode;
use nspire_math::eval::{Environment, NoEnvironment, compile};
use nspire_math::format::AngleMode;

use super::{Definitions, EntryKind, GraphsView, MathView, SLOTS, colour_of, gdk, shown_colour};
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
	/// Custom: the sequences x and y come from; `body` is the two calls then.
	pub pair: Option<[String; 2]>,
	/// `(n, u(n))`, or a term of each of the pair, once worked out.
	pub terms: Vec<(f64, f64)>,
	/// n of each term.
	pub numbers: Vec<f64>,
}

impl Sequence {
	/// The term nearest `n`, an index into `terms`.
	pub fn nearest(&self, n: f64) -> Option<usize> {
		(0..self.terms.len()).min_by(|&a, &b| {
			let gap = |i: usize| (self.numbers[i] - n).abs();
			gap(a).total_cmp(&gap(b))
		})
	}

	/// n where Trace arrives from graph point `at`: the same x, or the nearest dot of a Custom plot.
	pub fn near(&self, at: (f64, f64)) -> Option<f64> {
		if self.pair.is_none() {
			return self.numbers.get(self.nearest(at.0)?).copied();
		}
		let apart = |i: &usize| (self.terms[*i].0 - at.0).hypot(self.terms[*i].1 - at.1);
		let i = (0..self.terms.len()).min_by(|a, b| apart(a).total_cmp(&apart(b)))?;
		self.numbers.get(i).copied()
	}
}

/// First terms as typed, `1` or `1,2`; `None` for a syntax error and, as in TI's software, for `{1,2}`.
fn typed_terms(text: &str) -> Option<Vec<MathNode>> {
	match nspire_math::parse(&format!("{{{text}}}")) {
		Ok(MathNode::List(items)) if !items.iter().any(|i| matches!(i, MathNode::List(_))) => Some(items),
		_ => None,
	}
}

/// A Custom entry's sequence: `u1` or `u1(n)`.
fn typed_name(text: &str) -> Option<String> {
	let name = match nspire_math::parse(text).ok()? {
		MathNode::Symbol(name) => name,
		MathNode::Call { name, args } if matches!(args.as_slice(), [MathNode::Symbol(n)] if n.eq_ignore_ascii_case("n")) => {
			name
		}
		_ => return None,
	};
	let slot = name.to_lowercase().strip_prefix('u')?.parse::<u32>().ok()?;
	(1..=SLOTS).contains(&slot).then(|| format!("u{slot}"))
}

/// TI's message for anything else in a Custom entry.
const NO_SEQUENCE: &str = "Invalid input.\nChoose a sequence name from the VAR menu or type the name of a sequence. \
	For example, to choose sequence u1, select it from the VAR menu or type u1 or u1(n).";

/// `name(u1(n),u2(n))`.
fn calls(name: String, pair: &[String; 2]) -> MathNode {
	let term = |u: &String| MathNode::Call {
		name: u.clone(),
		args: vec![MathNode::Symbol("n".into())],
	};
	MathNode::Call {
		name,
		args: pair.iter().map(term).collect(),
	}
}

fn values(initial: &[MathNode], env: &dyn Environment, angle: AngleMode) -> Vec<f64> {
	initial
		.iter()
		.map(|t| compile(t, "n", env, angle).map_or(f64::NAN, |f| f.eval(0.0)))
		.collect()
}

/// A sequence to work out: its name, its body, its first terms as typed and its range.
pub type KeptSequence = (String, MathNode, Vec<MathNode>, [i64; 3]);

/// What `f` reads from the sequences `rules`, with the problem's variables.
pub fn with_sequences<T>(c: &impl Cas, rules: &[KeptSequence], angle: AngleMode, f: impl FnOnce(&Sequences) -> T) -> T {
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
	f(&Sequences::new(&rules, &env, angle))
}

impl GraphsView {
	/// Take the page's sequences from `graphs`; terms already worked out stay until new ones arrive.
	pub(super) fn reload_sequences(&self, graphs: &Graphs, dark: bool, vars: &[Variable]) {
		let old = self.sequences.take();
		for s in &old {
			self.marks.remove(&s.label);
		}
		*self.sequences.borrow_mut() = graphs
			.sequences
			.iter()
			.take(SLOTS as usize)
			.filter_map(|s| {
				let (body, shown) = match &s.pair {
					Some(pair) => (calls(String::new(), pair), Some(calls(format!("{}:", s.name), pair))),
					None => {
						let body = nspire_math::parse(&s.expr).ok()?;
						let look = self.look(s.id.unwrap_or(0));
						let text = format!("{}(n)={}", s.name, label_body(&body, "n", look, vars));
						(body, nspire_math::parse(&text).ok())
					}
				};
				let label = MathView::new(shown.as_ref());
				let rgb = shown_colour(s.colour);
				if rgb != 0 {
					label.add_css_class(&format!("graph-{rgb:06x}"));
				}
				label.set_visible(false);
				self.marks.put(&label, 0.0, 0.0);
				let (terms, numbers) = old
					.iter()
					.find(|o| o.name == s.name && o.body == body && o.range == s.range)
					.map(|o| (o.terms.clone(), o.numbers.clone()))
					.unwrap_or_default();
				Some(Sequence {
					terms,
					numbers,
					pair: s.pair.clone(),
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
		type Pair = ([String; 2], [i64; 3]);
		let mut rules: Vec<KeptSequence> = Vec::new();
		// Per sequence of the page its rule, or the pair and the range of a Custom one.
		let mut plots: Vec<Result<usize, Pair>> = Vec::new();
		for s in self.sequences.borrow().iter() {
			plots.push(match &s.pair {
				Some(pair) => Err((pair.clone(), s.range)),
				None => {
					rules.push((s.name.clone(), s.body.clone(), s.initial.clone(), s.range));
					Ok(rules.len() - 1)
				}
			});
		}
		if plots.is_empty() {
			return;
		}
		let generation = self.generation.get();
		let angle = self.angle();
		let cas = tab.cas(self.pane.problem);
		let weak = Rc::downgrade(&self.0);
		glib::spawn_future_local(async move {
			let terms = cas
				.call(move |c| {
					with_sequences(c, &rules, angle, |all| {
						let terms = all.terms();
						let points = |plot: &Result<usize, _>| match plot {
							Ok(i) => terms[*i].iter().map(|t| (t.0, *t)).collect(),
							Err((pair, range)) => all.pairs(pair, *range),
						};
						plots.iter().map(points).collect::<Vec<Vec<(f64, (f64, f64))>>>()
					})
				})
				.await;
			let (Some(v), Some(terms)) = (weak.upgrade().map(GraphsView), terms) else {
				return;
			};
			if v.generation.get() == generation {
				for (s, t) in v.sequences.borrow_mut().iter_mut().zip(terms) {
					(s.numbers, s.terms) = t.into_iter().unzip();
				}
				v.place_marks();
				v.area.queue_draw();
			}
		});
	}

	/// The first free slot of a sequence on the page, or of a Custom plot.
	pub(super) fn free_sequence_slot(&self, custom: bool) -> u32 {
		let sequences = self.sequences.borrow();
		let used = |n: u32| {
			let name = format!("{}{n}", if custom { 'p' } else { 'u' });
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
		self.show_term_rows(defined, visible);
	}

	/// A Custom plot in the entry line: `p1` with `x←` over `y←`.
	pub(super) fn show_custom_entry(&self, keep: bool) {
		let name = format!("p{}", self.slot.get());
		let sequences = self.sequences.borrow();
		let found = sequences.iter().find(|s| s.name.eq_ignore_ascii_case(&name));
		let prompt = format!("{name}  x←");
		if !(keep && self.prompt.label() == prompt) {
			self.prompt.set_label(&prompt);
			let [x, y] = found.and_then(|s| s.pair.clone()).unwrap_or_default();
			self.entry.set_text(&x);
			self.entry2.set_text(&y);
			self.show_range(found.map_or(SEQUENCE_RANGE, |s| s.range).map(|v| v as f64));
		}
		let (defined, visible) = (found.is_some(), found.is_some_and(|s| s.visible));
		drop(sequences);
		self.prompt2.set_label("y←");
		self.show_term_rows(defined, visible);
	}

	/// The rows and the box a sequence and a Custom plot share.
	fn show_term_rows(&self, defined: bool, visible: bool) {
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

	/// The Custom plot in the entry line as an edit, or TI's message.
	fn typed_custom(&self) -> Result<GraphsEdit, String> {
		let name = |text: &str| typed_name(text).ok_or(NO_SEQUENCE);
		Ok(GraphsEdit::SetCustom {
			name: format!("p{}", self.slot.get()),
			pair: [name(&self.entry.text())?, name(&self.entry2.text())?],
			range: self.typed_terms()?,
		})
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
		let range = self.typed_terms()?;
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

	/// nmin, nmax and nstep as typed, or TI's message.
	fn typed_terms(&self) -> Result<[i64; 3], String> {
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
		Ok([first, last, step])
	}

	/// Enter on a sequence or Custom entry: define it, then hide the line.
	pub(super) fn enter_sequence(&self) {
		let edit = if self.kind.get() == EntryKind::Custom {
			self.typed_custom()
		} else {
			self.typed_sequence()
		};
		match edit {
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
			EntryKind::Parametric | EntryKind::Scatter | EntryKind::Sequence | EntryKind::Custom
		)
	}
}
