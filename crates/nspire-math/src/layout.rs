//! Toolkit-independent 2D layout: boxes with baselines, positioned text runs and strokes.
//!
//! The UI measures text through [`FontMetrics`] (Pango in the GTK app, a fixed-width stub in tests) and draws the
//! returned [`Item`]s: text at a baseline, lines (fraction bars, radical tops) and polylines (radical signs,
//! stretched brackets and braces), as TI draws its brackets as tall curves. Coordinates are in the metrics' unit
//! with `x` to the right and `y` down; `y = 0` is the baseline of the whole expression.
//!
//! Brackets come from the same rules as the linear printer, except that 2D templates (fractions, radicals,
//! matrices, …) group by themselves. Following TI's display: variables are italic, multiplication is a centred dot
//! and TI's private-use characters are drawn with their Unicode equivalents ([`crate::chars::to_unicode`]).
//!
//! [`layout_edit`] lays out the structural editor's rows ([`crate::edit`]) with the same templates, a box for
//! each empty field and a [`CaretStop`] for every caret position.

use crate::chars;
use crate::edit::{Caret, Elem, Kind, Tpl};
use crate::node::{DERIVATIVE, INTEGRAL, MathNode, PRODUCT, SQRT, SUM, Template, prec};
use crate::printer::{PrintOptions, Printer, Sink, TextKind};

/// Style of a text run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextStyle {
	/// Italic (variables).
	pub italic: bool,
	/// Bold (names that hold a value, [`FontMetrics::known`]).
	pub bold: bool,
}

/// Size of a measured text run.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextExtent {
	/// Advance width.
	pub width: f64,
	/// Height above the baseline.
	pub ascent: f64,
	/// Depth below the baseline (positive).
	pub descent: f64,
}

/// Text measurement supplied by the toolkit.
pub trait FontMetrics {
	/// The extent of `text` in `style` at font size `size`.
	fn measure(&self, text: &str, style: TextStyle, size: f64) -> TextExtent;

	/// Whether a name in an editor's row holds a value: it is then bold, as in a math box of TI's Notes.
	fn known(&self, _name: &str) -> bool {
		false
	}
}

/// One thing to draw.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
	/// A text run whose baseline starts at (`x`, `y`).
	Text {
		/// Left edge.
		x: f64,
		/// Baseline.
		y: f64,
		/// The characters (Unicode, ready for an ordinary font).
		text: String,
		/// Font size.
		size: f64,
		/// Style.
		style: TextStyle,
	},
	/// A straight stroke.
	Line {
		/// Start.
		from: (f64, f64),
		/// End.
		to: (f64, f64),
		/// Stroke width.
		width: f64,
	},
	/// A stroke through points (radical signs, stretched brackets and braces).
	Polyline {
		/// The points in order.
		points: Vec<(f64, f64)>,
		/// Stroke width.
		width: f64,
		/// Drawn faint: an empty field's box or a temporary close bracket in the editor.
		dim: bool,
	},
}

/// A laid-out expression.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
	/// Total width.
	pub width: f64,
	/// Height above the baseline.
	pub ascent: f64,
	/// Depth below the baseline.
	pub descent: f64,
	/// What to draw, relative to the left end of the baseline.
	pub items: Vec<Item>,
	/// Where the caret can stand ([`layout_edit`] only).
	pub carets: Vec<CaretStop>,
}

/// A place the editor's caret can stand, in layout coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct CaretStop {
	/// The caret position.
	pub at: Caret,
	/// Its x.
	pub x: f64,
	/// Top of its row (above the baseline is negative).
	pub top: f64,
	/// Bottom of its row.
	pub bottom: f64,
}

/// Lay out `node` at font size `size`.
pub fn layout(node: &MathNode, metrics: &dyn FontMetrics, size: f64) -> Layout {
	layout_lines(node, metrics, size, None)
}

/// [`layout`] on lines at most `width` wide, when given.
pub fn layout_lines(node: &MathNode, metrics: &dyn FontMetrics, size: f64, width: Option<f64>) -> Layout {
	Ctx {
		m: metrics,
		size,
		icon: false,
	}
	.wrapped_node(node, width)
	.into_layout()
}

/// Lay out the structural editor's top row at font size `size`.
pub fn layout_edit(row: &[Elem], metrics: &dyn FontMetrics, size: f64) -> Layout {
	layout_edit_lines(row, metrics, size, None)
}

/// [`layout_edit`] on lines at most `width` wide, when given.
pub fn layout_edit_lines(row: &[Elem], metrics: &dyn FontMetrics, size: f64, width: Option<f64>) -> Layout {
	Ctx {
		m: metrics,
		size,
		icon: false,
	}
	.edit_row(row, &[], width)
	.into_layout()
}

/// [`layout_edit`] for a palette icon: each empty field is a near-square box, solid and heavy like a glyph stem.
pub fn layout_icon(row: &[Elem], metrics: &dyn FontMetrics, size: f64) -> Layout {
	Ctx {
		m: metrics,
		size,
		icon: true,
	}
	.edit_row(row, &[], None)
	.into_layout()
}

/// The caret position for a click at (`x`, `y`): the nearest stop whose row spans `y`, else the nearest row.
pub fn caret_at(carets: &[CaretStop], x: f64, y: f64) -> Option<Caret> {
	let key = |c: &CaretStop| {
		let dy = if y < c.top { c.top - y } else { (y - c.bottom).max(0.0) };
		(dy, (c.x - x).abs(), -(c.at.path.len() as f64))
	};
	carets
		.iter()
		.min_by(|a, b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal))
		.map(|c| c.at.clone())
}

/// The caret position above or below (`down`) `at` on the next line of a wrapped expression; `None` on the last one.
pub fn caret_on_next_line(carets: &[CaretStop], at: &Caret, down: bool) -> Option<Caret> {
	let here = carets.iter().find(|c| c.at == *at)?;
	let mid = f64::midpoint(here.top, here.bottom);
	let rows = || carets.iter().filter(|c| c.at.path.is_empty());
	let top = if down {
		rows().map(|c| c.top).filter(|&t| t > mid).min_by(f64::total_cmp)
	} else {
		rows().filter(|c| c.bottom < mid).map(|c| c.top).max_by(f64::total_cmp)
	}?;
	rows()
		.filter(|c| c.top == top)
		.min_by(|a, b| (a.x - here.x).abs().total_cmp(&(b.x - here.x).abs()))
		.map(|c| c.at.clone())
}

/// A box: width, ascent, descent, items and caret stops relative to its baseline origin.
#[derive(Debug, Clone, Default)]
struct LBox {
	w: f64,
	a: f64,
	d: f64,
	items: Vec<Item>,
	carets: Vec<CaretStop>,
	split: Split,
}

/// Whether a line of a wrapped expression may start with a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Default)]
enum Split {
	/// Never: an exponent, a bracket.
	#[default]
	No,
	/// When the line holds no operator.
	Any,
	/// The same: a digit of a long number, drawn in one text with its neighbours.
	Digit,
	/// First choice: an operator.
	Operator,
}

/// The boxes of each line when no line is wider than `width`; a single box may be.
fn lines(boxes: &[LBox], width: f64) -> Vec<std::ops::Range<usize>> {
	let mut out = Vec::new();
	let (mut start, mut w, mut at) = (0, 0.0, 0);
	while at < boxes.len() {
		w += boxes[at].w;
		if w > width && at > start {
			let best = |s: Split| (start + 1..=at).rev().find(|&i| boxes[i].split >= s);
			let end = best(Split::Operator).or_else(|| best(Split::Any)).unwrap_or(at);
			out.push(start..end);
			(start, w, at) = (end, 0.0, end);
			continue;
		}
		at += 1;
	}
	out.push(start..boxes.len());
	out
}

impl LBox {
	fn splits(self, split: Split) -> LBox {
		LBox { split, ..self }
	}

	/// Left-aligned lines, `gap` between them; the first one keeps the baseline.
	fn stack(lines: &[LBox], gap: f64) -> LBox {
		let mut out = LBox {
			a: lines.first().map_or(0.0, |l| l.a),
			..LBox::default()
		};
		let mut y = 0.0;
		for (i, l) in lines.iter().enumerate() {
			if i > 0 {
				y += lines[i - 1].d + gap + l.a;
			}
			l.place(0.0, y, &mut out);
			out.w = out.w.max(l.w);
			out.d = y + l.d;
		}
		out
	}

	fn place(&self, dx: f64, dy: f64, out: &mut LBox) {
		for item in &self.items {
			out.items.push(match item {
				Item::Text {
					x,
					y,
					text,
					size,
					style,
				} => Item::Text {
					x: x + dx,
					y: y + dy,
					text: text.clone(),
					size: *size,
					style: *style,
				},
				Item::Line { from, to, width } => Item::Line {
					from: (from.0 + dx, from.1 + dy),
					to: (to.0 + dx, to.1 + dy),
					width: *width,
				},
				Item::Polyline { points, width, dim } => Item::Polyline {
					points: points.iter().map(|(x, y)| (x + dx, y + dy)).collect(),
					width: *width,
					dim: *dim,
				},
			});
		}
		for c in &self.carets {
			out.carets.push(CaretStop {
				at: c.at.clone(),
				x: c.x + dx,
				top: c.top + dy,
				bottom: c.bottom + dy,
			});
		}
	}

	/// Boxes side by side on one baseline.
	fn row(boxes: &[LBox]) -> LBox {
		let mut out = LBox::default();
		for b in boxes {
			b.place(out.w, 0.0, &mut out);
			out.w += b.w;
			out.a = out.a.max(b.a);
			out.d = out.d.max(b.d);
		}
		out
	}

	/// The same drawing without caret stops (a field drawn twice).
	fn drawing(&self) -> LBox {
		LBox {
			carets: Vec::new(),
			..self.clone()
		}
	}

	fn dim(mut self) -> LBox {
		for item in &mut self.items {
			if let Item::Polyline { dim, .. } = item {
				*dim = true;
			}
		}
		self
	}

	fn into_layout(self) -> Layout {
		Layout {
			width: self.w,
			ascent: self.a,
			descent: self.d,
			items: self.items,
			carets: self.carets,
		}
	}
}

#[derive(Clone, Copy)]
struct Ctx<'a> {
	m: &'a dyn FontMetrics,
	size: f64,
	/// Palette icon: fields drawn as solid boxes ([`layout_icon`]).
	icon: bool,
}

impl Ctx<'_> {
	fn smaller(self) -> Self {
		Ctx {
			size: (self.size * 0.7).max(4.0),
			..self
		}
	}

	fn stroke(self) -> f64 {
		// An icon's bars, radicals and brackets match its bold text.
		if self.icon {
			(self.size / 9.0).max(1.0)
		} else {
			(self.size / 18.0).max(0.5)
		}
	}

	/// Height of the math axis (fraction bars, operator centres) above the baseline.
	fn axis(self) -> f64 {
		self.size * 0.3
	}

	fn text(self, text: &str, style: TextStyle) -> LBox {
		let e = self.m.measure(text, style, self.size);
		LBox {
			w: e.width,
			a: e.ascent,
			d: e.descent,
			split: Split::No,
			items: vec![Item::Text {
				x: 0.0,
				y: 0.0,
				text: text.to_owned(),
				size: self.size,
				style,
			}],
			carets: Vec::new(),
		}
	}

	fn plain(self, text: &str) -> LBox {
		self.text(text, TextStyle::default())
	}

	fn space(self, em: f64) -> LBox {
		LBox {
			w: self.size * em,
			..LBox::default()
		}
	}

	fn node(self, n: &MathNode) -> LBox {
		self.wrapped_node(n, None)
	}

	fn wrapped_node(self, n: &MathNode, width: Option<f64>) -> LBox {
		let mut sink = RowSink {
			c: self,
			width,
			boxes: Vec::new(),
			parens: Vec::new(),
			lines: Vec::new(),
		};
		Printer {
			out: &mut sink,
			o: &PrintOptions::default(),
		}
		.node(n);
		sink.finish()
	}

	/// The body of a template in brackets when its outer operator binds looser than `*`.
	fn operand(self, n: &MathNode) -> LBox {
		let inner = self.node(n);
		if n.precedence() < prec::MUL && n.template().is_none() {
			self.bracketed(inner, '(', ')')
		} else {
			inner
		}
	}

	fn fraction(self, num: LBox, den: LBox) -> LBox {
		let gap = self.size * 0.15;
		let pad = self.size * 0.1;
		let w = num.w.max(den.w) + 2.0 * pad;
		let axis = self.axis();
		let mut out = LBox {
			w,
			a: axis + gap + num.d + num.a,
			d: (den.a + den.d + gap - axis).max(0.0),
			..LBox::default()
		};
		num.place((w - num.w) / 2.0, -axis - gap - num.d, &mut out);
		den.place((w - den.w) / 2.0, -axis + gap + den.a, &mut out);
		out.items.push(Item::Line {
			from: (0.0, -axis),
			to: (w, -axis),
			width: self.stroke(),
		});
		out
	}

	fn radical(self, body: LBox, index: Option<LBox>) -> LBox {
		let gap = self.size * 0.12;
		let tick = self.size * 0.55;
		let lead = index.as_ref().map_or(0.0, |i| (i.w - tick * 0.5).max(0.0));
		let top = -(body.a + gap);
		let bottom = body.d;
		let x0 = lead;
		let mut out = LBox {
			w: lead + tick + body.w + gap,
			a: body.a + gap + self.stroke(),
			d: body.d,
			..LBox::default()
		};
		out.items.push(Item::Polyline {
			points: vec![
				(x0, -self.axis()),
				(x0 + tick * 0.25, -self.axis() - self.size * 0.08),
				(x0 + tick * 0.5, bottom),
				(x0 + tick, top),
				(out.w, top),
			],
			width: self.stroke(),
			dim: false,
		});
		body.place(lead + tick, 0.0, &mut out);
		if let Some(i) = index {
			let y = -self.axis() - self.size * 0.1 - i.d;
			i.place(0.0, y, &mut out);
			out.a = out.a.max(-y + i.a);
		}
		out
	}

	/// A bracket glyph stretched over `a` above and `d` below the baseline, as a polyline.
	fn bracket(self, kind: char, a: f64, d: f64) -> LBox {
		let h = a + d;
		let w = self.size * 0.35;
		let (top, bottom) = (-a, d);
		let mid = (top + bottom) / 2.0;
		let points = match kind {
			'(' => (0..=8)
				.map(|i| {
					let t = f64::from(i) / 8.0 * std::f64::consts::PI;
					(w * (0.9 - 0.6 * t.sin()), mid - (h / 2.0) * t.cos())
				})
				.collect(),
			')' => (0..=8)
				.map(|i| {
					let t = f64::from(i) / 8.0 * std::f64::consts::PI;
					(w * (0.1 + 0.6 * t.sin()), mid - (h / 2.0) * t.cos())
				})
				.collect(),
			'[' => vec![(w * 0.8, top), (w * 0.25, top), (w * 0.25, bottom), (w * 0.8, bottom)],
			']' => vec![(w * 0.2, top), (w * 0.75, top), (w * 0.75, bottom), (w * 0.2, bottom)],
			'{' => vec![
				(w * 0.9, top),
				(w * 0.5, top + h * 0.05),
				(w * 0.5, mid - h * 0.05),
				(w * 0.1, mid),
				(w * 0.5, mid + h * 0.05),
				(w * 0.5, bottom - h * 0.05),
				(w * 0.9, bottom),
			],
			_ => vec![(w * 0.5, top), (w * 0.5, bottom)],
		};
		LBox {
			w,
			a,
			d,
			split: Split::No,
			items: vec![Item::Polyline {
				points,
				width: self.stroke(),
				dim: false,
			}],
			carets: Vec::new(),
		}
	}

	/// How far brackets around `inner` reach above and below the baseline.
	fn bracket_extent(self, inner: &LBox) -> (f64, f64) {
		let pad = self.size * 0.05;
		(inner.a.max(self.size * 0.7) + pad, inner.d.max(self.size * 0.2) + pad)
	}

	fn bracketed(self, inner: LBox, open: char, close: char) -> LBox {
		let (a, d) = self.bracket_extent(&inner);
		LBox::row(&[self.bracket(open, a, d), inner, self.bracket(close, a, d)])
	}

	/// Rows stacked and centred on the axis (matrix cells, piecewise and system lines).
	fn grid(self, rows: &[Vec<LBox>]) -> LBox {
		let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
		let gap_x = self.size * 0.6;
		let gap_y = self.size * 0.25;
		let widths: Vec<f64> = (0..cols)
			.map(|j| rows.iter().filter_map(|r| r.get(j)).map(|b| b.w).fold(0.0, f64::max))
			.collect();
		let heights: Vec<(f64, f64)> = rows
			.iter()
			.map(|r| {
				(
					r.iter().map(|b| b.a).fold(0.0, f64::max),
					r.iter().map(|b| b.d).fold(0.0, f64::max),
				)
			})
			.collect();
		let total: f64 =
			heights.iter().map(|(a, d)| a + d).sum::<f64>() + gap_y * (rows.len().saturating_sub(1)) as f64;
		let w = widths.iter().sum::<f64>() + gap_x * (cols.saturating_sub(1)) as f64;
		let top = -self.axis() - total / 2.0;
		let mut out = LBox {
			w,
			a: -top,
			d: total + top,
			..LBox::default()
		};
		let mut y = top;
		for (row, (a, d)) in rows.iter().zip(&heights) {
			let mut x = 0.0;
			for (j, cell) in row.iter().enumerate() {
				let col_w = widths[j];
				cell.place(x + (col_w - cell.w) / 2.0, y + a, &mut out);
				x += col_w + gap_x;
			}
			y += a + d + gap_y;
		}
		out
	}

	/// A big operator (∑, ∏, ∫) with its limits.
	fn big_operator(self, glyph: &str, lower: Option<LBox>, upper: Option<LBox>, side_limits: bool) -> LBox {
		let big = Ctx {
			size: self.size * 1.6,
			..self
		};
		let sym = big.plain(glyph);
		let shift = (sym.a - sym.d) / 2.0 - self.axis();
		let mut out = LBox {
			w: sym.w,
			a: sym.a - shift,
			d: sym.d + shift,
			..LBox::default()
		};
		sym.place(0.0, shift, &mut out);
		let gap = self.size * 0.1;
		if side_limits {
			let mut extra: f64 = 0.0;
			let tall = |b: &Option<LBox>| b.as_ref().map_or(0.0, |b| b.a + b.d);
			let sign = out.a + out.d;
			// Limits too tall to stand beside each other: the one of more than half the sign goes past its end.
			let over = (tall(&upper) + gap + tall(&lower) - sign).max(0.0);
			let up = (tall(&upper) + gap / 2.0 - sign / 2.0).clamp(0.0, over);
			out.a += up;
			out.d += over - up;
			if let Some(u) = upper {
				u.place(sym.w, -out.a + u.a, &mut out);
				extra = extra.max(u.w);
			}
			if let Some(l) = lower {
				l.place(sym.w * 0.6, out.d - l.d, &mut out);
				extra = extra.max(l.w - sym.w * 0.4);
			}
			out.w += extra;
			return out;
		}
		let w = [Some(sym.w), upper.as_ref().map(|u| u.w), lower.as_ref().map(|l| l.w)]
			.into_iter()
			.flatten()
			.fold(0.0, f64::max);
		let mut centred = LBox {
			w,
			a: out.a,
			d: out.d,
			..LBox::default()
		};
		out.place((w - sym.w) / 2.0, 0.0, &mut centred);
		if let Some(u) = upper {
			let y = -centred.a - gap - u.d;
			u.place((w - u.w) / 2.0, y, &mut centred);
			centred.a = -y + u.a;
		}
		if let Some(l) = lower {
			let y = centred.d + gap + l.a;
			l.place((w - l.w) / 2.0, y, &mut centred);
			centred.d = y + l.d;
		}
		centred
	}

	/// A brace before stacked lines (piecewise, system).
	fn braced(self, rows: &[Vec<LBox>]) -> LBox {
		let g = self.grid(rows);
		LBox::row(&[self.bracket('{', g.a, g.d), self.space(0.15), g])
	}

	/// `∑` or `∏` with `var=lower` below and `upper` above (the three at the smaller size), then the body.
	fn sum(self, glyph: &str, var: LBox, lower: LBox, upper: LBox, body: LBox) -> LBox {
		let low = LBox::row(&[var, self.smaller().plain("="), lower]);
		let op = self.big_operator(glyph, Some(low), Some(upper), false);
		LBox::row(&[op, self.space(0.1), body])
	}

	/// `∫` with optional (smaller) bounds, the integrand and `d var`.
	fn integral(self, bounds: Option<(LBox, LBox)>, body: LBox, var: LBox) -> LBox {
		let (lo, hi) = bounds.map_or((None, None), |(a, b)| (Some(a), Some(b)));
		let op = self.big_operator("∫", lo, hi, true);
		LBox::row(&[op, self.space(0.1), body, self.space(0.15), self.plain("d"), var])
	}

	/// `d/dvar` (with a smaller order as `dⁿ/dvarⁿ`) before the body in brackets, as in TI: `d/dx(x·x)|x=2`.
	fn derivative(self, var: LBox, order: Option<LBox>, body: LBox) -> LBox {
		let (num, den) = match order {
			// TI's palette icons write the order over `d` only: `d²/d□`, `dⁿ/d□`.
			Some(n) if self.icon => (
				LBox::row(&[self.plain("d"), raise(n, self.size * 0.45)]),
				LBox::row(&[self.plain("d"), var]),
			),
			Some(n) => {
				let sup = |b: LBox, n: LBox| LBox::row(&[b, raise(n, self.size * 0.45)]);
				(
					sup(self.plain("d"), n.drawing()),
					sup(LBox::row(&[self.plain("d"), var]), n),
				)
			}
			None => (self.plain("d"), LBox::row(&[self.plain("d"), var])),
		};
		let body = if self.icon {
			body
		} else {
			self.bracketed(body, '(', ')')
		};
		LBox::row(&[self.fraction(num, den), self.space(0.05), body])
	}

	/// `lim` over `var→point` (smaller, with an optional direction sign), then the body.
	fn limit(self, var: LBox, point: LBox, sign: Option<&str>, body: LBox) -> LBox {
		let small = self.smaller();
		let mut under = vec![var, small.plain("→"), point];
		if let Some(sign) = sign {
			under.push(raise(small.smaller().plain(sign), self.size * 0.25));
		}
		let lim = self.plain("lim");
		let below = LBox::row(&under);
		let w = lim.w.max(below.w);
		let mut op = LBox {
			w,
			a: lim.a,
			d: lim.d + self.size * 0.1 + below.a + below.d,
			..LBox::default()
		};
		lim.place((w - lim.w) / 2.0, 0.0, &mut op);
		below.place((w - below.w) / 2.0, lim.d + self.size * 0.1 + below.a, &mut op);
		LBox::row(&[op, self.space(0.15), body])
	}

	/// `log` with a lowered (smaller) base, then the bracketed argument.
	fn log(self, base: LBox, argument: LBox) -> LBox {
		let mut lowered = LBox {
			w: base.w,
			d: base.d + base.a * 0.6,
			..LBox::default()
		};
		base.place(0.0, base.a * 0.6, &mut lowered);
		// TI's palette icon has no brackets: `log□ □`.
		let argument = if self.icon {
			LBox::row(&[self.space(0.15), argument])
		} else {
			self.bracketed(argument, '(', ')')
		};
		LBox::row(&[self.plain("log"), lowered, argument])
	}

	fn matrix(self, rows: &[Vec<LBox>]) -> LBox {
		self.bracketed(self.grid(rows), '[', ']')
	}

	fn template(self, t: Template<'_>) -> Option<LBox> {
		let small = self.smaller();
		Some(match t {
			Template::Fraction { numerator, denominator } => {
				self.fraction(self.node(numerator), self.node(denominator))
			}
			Template::Sqrt(x) => self.radical(self.node(x), None),
			Template::NthRoot { radicand, index } => self.radical(self.node(radicand), Some(small.node(index))),
			Template::Abs(x) => self.bracketed(self.node(x), '|', '|'),
			Template::Matrix(rows) => {
				let cells: Vec<Vec<LBox>> = rows.iter().map(|r| r.iter().map(|c| self.node(c)).collect()).collect();
				self.matrix(&cells)
			}
			Template::Piecewise(args) => {
				let rows: Vec<Vec<LBox>> = args
					.chunks(2)
					.map(|p| {
						let mut row = vec![self.node(&p[0])];
						if let Some(cond) = p.get(1) {
							row.push(LBox::row(&[self.plain(", "), self.node(cond)]));
						}
						row
					})
					.collect();
				self.braced(&rows)
			}
			Template::System(args) => {
				let rows: Vec<Vec<LBox>> = args.iter().map(|a| vec![self.node(a)]).collect();
				self.braced(&rows)
			}
			Template::Sum {
				body,
				variable,
				lower,
				upper,
			}
			| Template::Product {
				body,
				variable,
				lower,
				upper,
			} => {
				let glyph = if matches!(t, Template::Sum { .. }) {
					"∑"
				} else {
					"∏"
				};
				self.sum(
					glyph,
					small.node(variable),
					small.node(lower),
					small.node(upper),
					self.operand(body),
				)
			}
			Template::Integral { body, variable, bounds } => self.integral(
				bounds.map(|(a, b)| (small.node(a), small.node(b))),
				self.operand(body),
				self.node(variable),
			),
			Template::Derivative { body, variable, order } => {
				self.derivative(self.node(variable), order.map(|n| small.node(n)), self.node(body))
			}
			Template::Limit {
				body,
				variable,
				point,
				direction,
			} => {
				let sign = direction.map(|dir| {
					match crate::eval::evaluate(dir, &crate::eval::NoEnvironment, &Default::default()) {
						Ok(crate::eval::Value::Number(n)) if n.to_f64() < 0.0 => "−",
						_ => "+",
					}
				});
				self.limit(small.node(variable), small.node(point), sign, self.operand(body))
			}
			Template::Log { argument, base } => self.log(small.node(base?), self.node(argument)),
			Template::Power { .. } | Template::Exp(_) | Template::Dms { .. } => return None,
		})
	}

	/// A box standing for an empty template field. In an icon it is near-square and solid, its stroke as heavy as a
	/// bold stem, so it reads as a field and not as a missing glyph.
	fn placeholder(self) -> LBox {
		let (w, a, d, i, width) = if self.icon {
			// TI's icon fields: a box taller than wide (about 0.54 × 0.7 em) with an edge a quarter of its width.
			let s = self.size;
			let width = (s * 0.13).max(1.0);
			let i = s * 0.05 + width / 2.0;
			(s * 0.54 + 2.0 * i - width, s * 0.7 + i - width / 2.0, 0.0, i, width)
		} else {
			// TI's entry-line fields: 0.65 × 0.95 em.
			(
				self.size * 0.77,
				self.size * 0.83,
				self.size * 0.24,
				self.size * 0.06,
				self.stroke() * 0.75,
			)
		};
		LBox {
			w,
			a,
			d,
			split: Split::No,
			items: vec![Item::Polyline {
				points: vec![(i, -a + i), (w - i, -a + i), (w - i, d - i), (i, d - i), (i, -a + i)],
				width,
				dim: false,
			}],
			carets: Vec::new(),
		}
	}

	/// An editor row at `path`, with a caret stop before each element and at the end.
	fn edit_row(self, row: &[Elem], path: &[(usize, usize)], width: Option<f64>) -> LBox {
		let mut boxes: Vec<LBox> = Vec::with_capacity(row.len());
		let looks = looks(row, &|name| self.m.known(name));
		for (k, e) in row.iter().enumerate() {
			let b = match e {
				Elem::Char('*') if looks[k] != Look::Quoted => self.plain("·").splits(Split::Operator),
				Elem::Char(c) => self
					.text(
						&chars::to_unicode(c.encode_utf8(&mut [0; 4])),
						TextStyle {
							italic: looks[k] == Look::Variable,
							bold: looks[k] == Look::Known,
						},
					)
					.splits(match c {
						_ if looks[k] == Look::Quoted => Split::Any,
						'+' | '-' | '\u{2212}' | '=' | '<' | '>' | '≠' | '≤' | '≥' => Split::Operator,
						'(' | ')' | ',' | '!' => Split::No,
						_ => Split::Any,
					}),
				Elem::Tpl(t) => {
					let base = boxes.last().map_or(self.size * 0.7, |b| b.a);
					let split = if matches!(t.kind, Kind::Power) {
						Split::No
					} else {
						Split::Any
					};
					self.edit_template(t, path, k, base).splits(split)
				}
			};
			boxes.push(b);
		}
		let field = row.is_empty() && !path.is_empty();
		let on_line = |span: std::ops::Range<usize>, last: bool| {
			let boxes = &boxes[span.clone()];
			let mut out = if field { self.placeholder() } else { LBox::row(boxes) };
			// An icon's field keeps only its box's height, so the icon stays compact.
			if !(field && self.icon) {
				let strut = self.m.measure("0", TextStyle::default(), self.size);
				out.a = out.a.max(strut.ascent);
				out.d = out.d.max(strut.descent);
			}
			let mut x = if field { self.size * 0.12 } else { 0.0 };
			// The caret between two lines stands at the start of the second one.
			for pos in span.start..span.end + usize::from(last) {
				out.carets.push(CaretStop {
					at: Caret {
						path: path.to_vec(),
						pos,
					},
					x,
					top: -out.a,
					bottom: out.d,
				});
				x += boxes.get(pos - span.start).map_or(0.0, |b| b.w);
			}
			out
		};
		match width.map(|w| lines(&boxes, w)) {
			Some(spans) if spans.len() > 1 => {
				let end = spans.len() - 1;
				let rows: Vec<LBox> = spans
					.into_iter()
					.enumerate()
					.map(|(i, s)| on_line(s, i == end))
					.collect();
				LBox::stack(&rows, self.size * 0.25)
			}
			_ => on_line(0..boxes.len(), true),
		}
	}

	/// Template `t`, element `k` of the row at `path`; `base` is the ascent of the element before it.
	fn edit_template(self, t: &Tpl, path: &[(usize, usize)], k: usize, base: f64) -> LBox {
		let small = self.smaller();
		let field = |c: Ctx, s: usize| {
			let mut p = path.to_vec();
			p.push((k, s));
			let b = t
				.slots
				.get(s)
				.map_or_else(|| c.placeholder(), |r| c.edit_row(r, &p, None));
			// TI draws the fields that may stay empty light grey.
			let optional = match &t.kind {
				Kind::Dms => s > 0,
				Kind::Call(name) => name == INTEGRAL && s > 1,
				_ => false,
			};
			if optional && !self.icon && t.slots.get(s).is_none_or(Vec::is_empty) {
				b.dim()
			} else {
				b
			}
		};
		let n = t.slots.len();
		match &t.kind {
			Kind::Fraction => self.fraction(field(self, 0), field(self, 1)),
			Kind::Power => {
				let sup = field(small, 0);
				// Nothing before the exponent: a box stands for its base.
				let stand_in = (k == 0).then(|| self.placeholder());
				let base = stand_in.as_ref().map_or(base, |p| p.a);
				let dy = (base - sup.a * 0.5).max(self.size * 0.4);
				match stand_in {
					Some(p) => LBox::row(&[p, raise(sup, dy)]),
					None => raise(sup, dy),
				}
			}
			Kind::Paren { closed } => {
				let mut inner = field(self, 0);
				// TI leaves empty brackets empty; the caret stands in their middle.
				if !self.icon && t.slots.first().is_some_and(Vec::is_empty) {
					let digit = self.m.measure("0", TextStyle::default(), self.size);
					inner.items.clear();
					(inner.w, inner.a, inner.d) = (self.size * 0.24, digit.ascent, digit.descent);
				}
				let (a, d) = self.bracket_extent(&inner);
				let close = self.bracket(')', a, d);
				let close = if *closed { close } else { close.dim() };
				LBox::row(&[self.bracket('(', a, d), inner, close])
			}
			Kind::Dms => LBox::row(&[
				field(self, 0),
				self.plain("°"),
				field(self, 1),
				self.plain("'"),
				field(self, 2),
				self.plain("''"),
			]),
			Kind::Subscript => {
				let sub = field(small, 1);
				let dy = self.size * 0.25;
				let mut low = LBox {
					w: sub.w,
					a: (sub.a - dy).max(0.0),
					d: sub.d + dy,
					..LBox::default()
				};
				sub.place(0.0, dy, &mut low);
				LBox::row(&[field(self, 0), low])
			}
			Kind::Matrix { cols } => {
				let cells: Vec<LBox> = (0..n).map(|s| field(self, s)).collect();
				let rows: Vec<Vec<LBox>> = cells.chunks((*cols).max(1)).map(<[LBox]>::to_vec).collect();
				self.matrix(&rows)
			}
			Kind::Call(name) => match (name.to_ascii_lowercase().as_str(), n) {
				(SQRT, 1) => self.radical(field(self, 0), None),
				("root", 2) => self.radical(field(self, 0), Some(field(small, 1))),
				("abs", 1) => self.bracketed(field(self, 0), '|', '|'),
				("log", 2) => self.log(field(small, 1), field(self, 0)),
				("piecewise", _) => {
					let rows: Vec<Vec<LBox>> = (0..n)
						.step_by(2)
						.map(|s| vec![field(self, s), LBox::row(&[self.plain(", "), field(self, s + 1)])])
						.collect();
					self.braced(&rows)
				}
				("system", _) => self.braced(&(0..n).map(|s| vec![field(self, s)]).collect::<Vec<_>>()),
				(SUM | PRODUCT, 4) => self.sum(
					if name == SUM { "∑" } else { "∏" },
					field(small, 1),
					field(small, 2),
					field(small, 3),
					field(self, 0),
				),
				(DERIVATIVE, 2 | 3) => {
					// The nth derivative's icon names its empty order `n`.
					let order = match t.slots.get(2) {
						Some(r) if r.is_empty() && self.icon => Some(small.plain("n")),
						Some(_) => Some(field(small, 2)),
						None => None,
					};
					self.derivative(field(self, 1), order, field(self, 0))
				}
				(INTEGRAL, 2 | 4) => self.integral(
					(n == 4).then(|| (field(small, 2), field(small, 3))),
					field(self, 0),
					field(self, 1),
				),
				("limit", 3) => self.limit(field(small, 1), field(small, 2), None, field(self, 0)),
				_ => {
					let mut args = Vec::new();
					for s in 0..n {
						if s > 0 {
							args.push(self.plain(","));
						}
						args.push(field(self, s));
					}
					LBox::row(&[
						self.plain(&chars::to_unicode(name)),
						self.bracketed(LBox::row(&args), '(', ')'),
					])
				}
			},
		}
	}
}

/// A box raised by `dy` (a superscript).
fn raise(b: LBox, dy: f64) -> LBox {
	let mut out = LBox {
		w: b.w,
		a: b.a + dy,
		d: (b.d - dy).max(0.0),
		..LBox::default()
	};
	b.place(0.0, -dy, &mut out);
	out
}

/// How a character of the editor's row is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
	Plain,
	/// Part of a variable's name: italic.
	Variable,
	/// Part of a name that holds a value: bold.
	Known,
	/// Inside quotes: as typed.
	Quoted,
}

/// Names TI draws upright though nothing in brackets follows them.
pub(crate) fn upright(name: &str) -> bool {
	matches!(
		name,
		"Ans" | "Done" | "undef" | "true" | "false" | "and" | "or" | "xor" | "not"
	)
}

/// The look of each element of an editor row: names of variables are italic; functions (a bracket follows), commands
/// (an argument follows after a space), units and quoted text are upright. A `known` name is bold.
fn looks(row: &[Elem], known: &dyn Fn(&str) -> bool) -> Vec<Look> {
	let char_at = |i: usize| match row.get(i) {
		Some(Elem::Char(c)) => Some(*c),
		_ => None,
	};
	let starts = |c: char| c.is_alphabetic() && !matches!(c, 'π' | 'ʳ' | 'ᵍ' | 'ℯ' | '𝒊');
	// The end of the name or number that starts at `i`.
	let end = |i: usize| {
		(i..)
			.find(|&j| !char_at(j).is_some_and(|c| starts(c) || c.is_ascii_digit() || matches!(c, '_' | '.')))
			.unwrap_or(i)
	};
	let word = |i: usize| (i..end(i)).filter_map(char_at).collect::<String>();
	let mut out = vec![Look::Plain; row.len()];
	let mut i = 0;
	while i < row.len() {
		i = match char_at(i) {
			Some('"') => {
				let close = (i + 1..row.len())
					.find(|&j| char_at(j) == Some('"'))
					.unwrap_or(row.len());
				out[i..close].fill(Look::Quoted);
				close + 1
			}
			Some('_') => end(i),
			Some(c) if c.is_ascii_digit() => (i..)
				.find(|&j| !char_at(j).is_some_and(|c| c.is_ascii_digit() || c == '.'))
				.unwrap_or(i),
			Some(c) if starts(c) => {
				let e = end(i);
				let call = char_at(e) == Some('(')
					|| matches!(row.get(e), Some(Elem::Tpl(t)) if matches!(t.kind, Kind::Paren { .. }));
				let command = char_at(e) == Some(' ')
					&& char_at(e + 1).is_some_and(|c| starts(c) || c.is_ascii_digit() || c == '"')
					&& !matches!(word(e + 1).as_str(), "and" | "or" | "xor");
				if known(&word(i)) {
					out[i..e].fill(Look::Known);
				} else if !(call || command || upright(&word(i))) {
					out[i..e].fill(Look::Variable);
				}
				e
			}
			_ => i + 1,
		};
	}
	out
}

/// Collects one row of boxes from the printer.
struct RowSink<'a> {
	c: Ctx<'a>,
	/// How wide a line may be.
	width: Option<f64>,
	boxes: Vec<LBox>,
	/// Where each open bracket goes (index into `boxes`).
	parens: Vec<usize>,
	/// The lines above `boxes`: each line of a `Func` or `Prgm` block gets its own, as TI shows a `Define`.
	lines: Vec<LBox>,
}

impl RowSink<'_> {
	fn finish(mut self) -> LBox {
		// Unclosed brackets (not produced by the printer) are drawn at text height.
		while let Some(i) = self.parens.pop() {
			let b = self.c.plain("(");
			self.boxes.insert(i, b);
		}
		self.end_line();
		if self.lines.len() == 1 {
			return self.lines.remove(0);
		}
		LBox::stack(&self.lines, self.c.size * 0.25)
	}

	fn end_line(&mut self) {
		let boxes = std::mem::take(&mut self.boxes);
		let spans = lines(&boxes, self.width.unwrap_or(f64::INFINITY));
		for s in spans {
			let mut row: Vec<LBox> = Vec::new();
			for b in &boxes[s] {
				match (row.last_mut(), b.items.first()) {
					(Some(last), Some(Item::Text { text: digit, .. }))
						if last.split == Split::Digit && b.split == Split::Digit =>
					{
						if let Some(Item::Text { text, .. }) = last.items.first_mut() {
							text.push_str(digit);
						}
						last.w += b.w;
					}
					_ => row.push(b.clone()),
				}
			}
			self.lines.push(LBox::row(&row));
		}
	}
}

impl Sink for RowSink<'_> {
	fn text(&mut self, s: &str) {
		match s {
			// The line feed TI writes before a block: `Prgm` stays on the `Define` line.
			"\n" => {}
			// A block's line break; the colon only separates lines in the text form.
			"\r:" if self.parens.is_empty() => {
				self.end_line();
			}
			_ if !s.is_empty() => {
				let b = self.c.plain(&chars::to_unicode(s));
				self.boxes.push(b);
			}
			_ => {}
		}
	}

	fn styled(&mut self, s: &str, kind: TextKind) {
		// A long number goes on in the next line.
		if self.width.is_some() && s.len() > 8 && s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
			let mut seen = std::collections::HashMap::new();
			for c in s.chars() {
				let b = seen
					.entry(c)
					.or_insert_with(|| self.c.plain(c.encode_utf8(&mut [0; 4])).splits(Split::Digit));
				self.boxes.push(b.clone());
			}
			return;
		}
		let text = match (kind, s) {
			(TextKind::Operator, "*") => "·".to_owned(),
			(TextKind::Operator, op)
				if op.trim().len() > 1 || matches!(op, "=" | "≠" | "<" | ">" | "≤" | "≥" | "→" | "|") =>
			{
				format!(" {} ", op.trim())
			}
			_ => chars::to_unicode(s),
		};
		let style = TextStyle {
			italic: kind == TextKind::Variable && !upright(s),
			bold: false,
		};
		let split = if kind == TextKind::Operator {
			Split::Operator
		} else {
			Split::Any
		};
		let b = self.c.text(&text, style).splits(split);
		self.boxes.push(b);
	}

	fn paren(&mut self, open: bool) {
		if open {
			self.parens.push(self.boxes.len());
			return;
		}
		let Some(start) = self.parens.pop() else {
			let b = self.c.plain(")");
			self.boxes.push(b);
			return;
		};
		let inner = &self.boxes[start..];
		let pad = self.c.size * 0.05;
		let a = inner.iter().map(|b| b.a).fold(self.c.size * 0.7, f64::max) + pad;
		let d = inner.iter().map(|b| b.d).fold(self.c.size * 0.2, f64::max) + pad;
		let open_box = self.c.bracket('(', a, d);
		let close_box = self.c.bracket(')', a, d);
		self.boxes.insert(start, open_box);
		self.boxes.push(close_box);
	}

	fn atomic_fractions(&self) -> bool {
		true
	}

	fn template(&mut self, n: &MathNode, _o: &PrintOptions) -> bool {
		let Some(t) = n.template() else { return false };
		match self.c.template(t) {
			Some(b) => {
				self.boxes.push(b.splits(Split::Any));
				true
			}
			None => false,
		}
	}

	fn power(&mut self, exponent: &MathNode, _o: &PrintOptions) -> bool {
		let base_a = self.boxes.last().map_or(self.c.size * 0.7, |b| b.a);
		let sup = self.c.smaller().node(exponent);
		let dy = (base_a - sup.a * 0.5).max(self.c.size * 0.4);
		self.boxes.push(raise(sup, dy));
		true
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::parse;

	/// Every character 0.6 em wide, 0.75 em above and 0.25 em below the baseline.
	struct Mono;

	impl FontMetrics for Mono {
		fn measure(&self, text: &str, _style: TextStyle, size: f64) -> TextExtent {
			TextExtent {
				width: text.chars().count() as f64 * 0.6 * size,
				ascent: 0.75 * size,
				descent: 0.25 * size,
			}
		}
	}

	fn lay(text: &str) -> Layout {
		layout(&parse(text).expect("valid"), &Mono, 10.0)
	}

	fn texts(l: &Layout) -> Vec<String> {
		l.items
			.iter()
			.filter_map(|i| match i {
				Item::Text { text, .. } => Some(text.clone()),
				_ => None,
			})
			.collect()
	}

	#[test]
	fn plain_row() {
		let l = lay("2*x+1");
		assert_eq!(texts(&l), vec!["2", "·", "x", "+", "1"]);
		assert_eq!(l.ascent, 7.5);
		assert_eq!(l.descent, 2.5);
		let italic: Vec<bool> = l
			.items
			.iter()
			.filter_map(|i| match i {
				Item::Text { style, .. } => Some(style.italic),
				_ => None,
			})
			.collect();
		assert_eq!(italic, vec![false, false, true, false, false]);
	}

	#[test]
	fn a_name_with_a_value_is_bold() {
		struct Holds;
		impl FontMetrics for Holds {
			fn measure(&self, text: &str, style: TextStyle, size: f64) -> TextExtent {
				Mono.measure(text, style, size)
			}
			fn known(&self, name: &str) -> bool {
				matches!(name, "ab" | "f")
			}
		}
		let row: Vec<Elem> = "f(a)+ab*\"ab\"".chars().map(Elem::Char).collect();
		let l = layout_edit(&row, &Holds, 10.0);
		let bold = l.items.iter().filter_map(|i| match i {
			Item::Text { text, style, .. } if style.bold => Some(text.as_str()),
			_ => None,
		});
		assert_eq!(bold.collect::<String>(), "fab");
	}

	#[test]
	fn the_editor_draws_names_as_ti_does() {
		let styled = |text: &str| -> String {
			let e = crate::edit::Editor::from_text(text);
			let l = layout_edit(e.row(), &Mono, 10.0);
			l.items
				.iter()
				.filter_map(|i| match i {
					Item::Text { text, style, .. } if style.italic => Some(text.to_uppercase()),
					Item::Text { text, .. } => Some(text.to_lowercase()),
					_ => None,
				})
				.collect()
		};
		// Italic names show in upper case here.
		assert_eq!(styled("2*xy+3x1"), "2·XY+3·X1");
		assert_eq!(styled("sin(a)"), "sinA");
		assert_eq!(styled("Ans+a"), "ans+A");
		assert_eq!(styled("a or b"), "A or B");
		assert_eq!(styled("OneVar a,b"), "onevar A,B");
		assert_eq!(styled("\"a*b\""), "\"a*b\"");
		assert_eq!(styled("5*_m"), "5·_m");
	}

	#[test]
	fn fraction_stacks_around_a_bar() {
		let row = lay("a");
		let f = lay("a/(b+c)");
		assert!(f.ascent > row.ascent && f.descent > row.descent);
		// No brackets around a 2D denominator.
		assert!(!texts(&f).iter().any(|t| t == "(" || t == ")"));
		let bars: Vec<_> = f.items.iter().filter(|i| matches!(i, Item::Line { .. })).collect();
		assert_eq!(bars.len(), 1);
		// The numerator is centred over the wider denominator.
		let x_of = |name: &str| {
			f.items.iter().find_map(|i| match i {
				Item::Text { text, x, .. } if text == name => Some(*x),
				_ => None,
			})
		};
		let a = x_of("a").expect("numerator");
		let b = x_of("b").expect("denominator");
		assert!(a > b);
	}

	#[test]
	fn powers_are_raised_and_smaller() {
		let l = lay("x^2");
		let (base, sup) = (&l.items[0], &l.items[1]);
		let (Item::Text { y: y0, size: s0, .. }, Item::Text { y: y1, size: s1, .. }) = (base, sup) else {
			panic!("text items")
		};
		assert!(y1 < y0);
		assert!(s1 < s0);
		assert!(l.ascent > 7.5);
	}

	#[test]
	fn brackets_stretch_over_their_content() {
		let flat = lay("(a+b)*c");
		let tall = lay("(a/b+c)*d");
		let height = |l: &Layout| {
			l.items
				.iter()
				.find_map(|i| match i {
					Item::Polyline { points, .. } => {
						let ys: Vec<f64> = points.iter().map(|p| p.1).collect();
						Some(ys.iter().cloned().fold(f64::MIN, f64::max) - ys.iter().cloned().fold(f64::MAX, f64::min))
					}
					_ => None,
				})
				.expect("a bracket")
		};
		assert!(height(&tall) > height(&flat));
	}

	#[test]
	fn tall_limits_of_an_integral_stay_apart() {
		// The baseline and size of a text of one character.
		let of = |l: &Layout, name: &str| {
			l.items.iter().find_map(|i| match i {
				Item::Text { text, y, size, .. } if text == name => Some((*y, *size)),
				_ => None,
			})
		};
		let apart = |text: &str, low: &str, high: &str| {
			let l = lay(text);
			let ((lower, small), (upper, size)) = (of(&l, low).expect("lower"), of(&l, high).expect("upper"));
			assert!(lower - 0.75 * small > upper + 0.25 * size, "{text}: {lower} {upper}");
			assert!(upper + l.ascent >= 0.0 && lower <= l.descent);
		};
		apart("∫(√(tan(x)),x,0,π/2)", "0", "2");
		apart("∫(x,x,3/4,5)", "3", "5");
		apart("∫(x,x,3/4,5/6)", "3", "6");
		assert_eq!(lay("∫(x,x,0,1)").ascent, lay("∫(x,x)").ascent);
	}

	#[test]
	fn templates_lay_out() {
		for text in [
			"√(x+1)",
			"root(8,3)",
			"abs(x)",
			"[[1,2][3,4]]",
			"piecewise(x,x>0,−x,x≤0)",
			"system(x+y=1,x-y=2)",
			"Σ(k^2,k,1,n)",
			"Π(1/k,k,1,5)",
			"∫(x^2,x,0,1)",
			"∫(sin(x),x)",
			"d(x^3,x)",
			"d(x^3,x,2)",
			"limit(1/x,x,0,1)",
			"log(8,2)",
			"\u{F03F}^(x^2)",
			"30°15'10\"",
			"{1,2,3}",
			"\"text\"",
			"Define f(x)=x^2",
		] {
			let l = lay(text);
			assert!(l.width > 0.0 && l.ascent > 0.0, "{text}");
			assert!(!l.items.is_empty(), "{text}");
		}
		// The matrix grid has its brackets and every cell.
		let m = lay("[[1,2][3,4]]");
		assert_eq!(texts(&m), vec!["1", "2", "3", "4"]);
		assert_eq!(m.items.iter().filter(|i| matches!(i, Item::Polyline { .. })).count(), 2);
		// Private-use characters are drawn as Unicode.
		assert_eq!(texts(&lay("2*\u{F02F}")), vec!["2", "·", "\u{1D48A}"]);
	}

	#[test]
	fn a_defined_program_shows_one_line_per_block_line() {
		// The colons of `\r:` were once drawn under the line, where the history row clips them.
		let one = lay("Define f(x)=x^2");
		let l = lay("Define spin()=Prgm:Loop:EndLoop:EndPrgm");
		assert_eq!(texts(&l), ["Define ", "spin", "=", "Prgm", "Loop:EndLoop", "EndPrgm"]);
		// Three lines, as TI stores the entry: `Define spin()=Prgm`, `Loop:EndLoop`, `EndPrgm`.
		let ys: Vec<f64> = l
			.items
			.iter()
			.filter_map(|i| match i {
				Item::Text { y, .. } => Some(*y),
				_ => None,
			})
			.collect();
		let mut rows = ys.clone();
		rows.dedup_by(|a, b| (*a - *b).abs() < 1.0);
		assert_eq!(rows.len(), 3, "{ys:?}");
		assert!(l.ascent + l.descent > 2.5 * (one.ascent + one.descent));
	}

	fn edit(keys: &str) -> crate::edit::Editor {
		let mut e = crate::edit::Editor::new();
		for c in keys.chars() {
			e.type_char(c);
		}
		e
	}

	#[test]
	fn long_rows_wrap_before_an_operator_and_numbers_anywhere() {
		let line = |l: &Layout, y: f64| -> String {
			let text = |i: &Item| match i {
				Item::Text { y: at, text, .. } if (at - y).abs() < 0.01 => Some(text.clone()),
				_ => None,
			};
			l.items.iter().filter_map(text).collect()
		};
		// 60 wide: ten characters.
		let wrapped = |t: &str| layout_lines(&parse(t).expect("valid"), &Mono, 10.0, Some(60.0));
		let l = wrapped("aaaa+bbbb+cc");
		assert_eq!((line(&l, 0.0), line(&l, 12.5)), ("aaaa+bbbb".into(), "+cc".into()));
		assert_eq!((l.width, l.ascent, l.descent), (54.0, 7.5, 15.0));
		let l = wrapped("123456789012345");
		assert_eq!((line(&l, 0.0), line(&l, 12.5)), ("1234567890".into(), "12345".into()));
		assert_eq!(l.items.len(), 2, "one text a line");
		assert_eq!(wrapped("a+b"), lay("a+b"), "a short one keeps its line");
		// The editor breaks at the same places, and the caret between two lines stands on the second one.
		let e = edit("aaaa+bbbb+cc");
		let l = layout_edit_lines(e.row(), &Mono, 10.0, Some(60.0));
		assert_eq!(line(&l, 12.5), "+cc");
		assert_eq!(l.carets.len(), 13);
		assert_eq!((l.carets[8].x, l.carets[9].x, l.carets[12].x), (48.0, 0.0, 18.0));
		assert!(l.carets[8].bottom <= l.carets[9].top);
		// Up and Down go to the place nearest above or below.
		let step = |pos, down| {
			let at = Caret { path: Vec::new(), pos };
			caret_on_next_line(&l.carets, &at, down).map(|c| c.pos)
		};
		assert_eq!(
			(step(2, true), step(7, true), step(10, true)),
			(Some(11), Some(12), None)
		);
		assert_eq!((step(11, false), step(2, false)), (Some(2), None));
	}

	/// The fractions of both limits of an integral stay apart.
	#[test]
	fn tall_limits_do_not_touch() {
		let l = lay("∫(1/x,x,5/2,π/3)");
		let at = |name: &str| {
			l.items
				.iter()
				.find_map(|i| match i {
					Item::Text { text, y, size, .. } if text == name => Some((*y, *size)),
					_ => None,
				})
				.expect(name)
		};
		let ((three, _), (five, size)) = (at("3"), at("5"));
		assert!(five - three > size, "{three} {five}");
	}

	#[test]
	fn editor_rows_have_a_caret_stop_per_position() {
		let e = edit("12/3");
		let l = layout_edit(e.row(), &Mono, 10.0);
		// Top row: before and after the fraction; numerator: 3 stops; denominator: 2.
		let at = |path: &[(usize, usize)]| l.carets.iter().filter(|c| c.at.path == path).count();
		assert_eq!((at(&[]), at(&[(0, 0)]), at(&[(0, 1)])), (2, 3, 2));
		// The numerator's stops sit above the denominator's.
		let y = |path: &[(usize, usize)]| {
			l.carets
				.iter()
				.find(|c| c.at.path == path)
				.map(|c| c.top)
				.unwrap_or(0.0)
		};
		assert!(y(&[(0, 0)]) < y(&[(0, 1)]));
		// A click on the numerator lands there.
		let n = l
			.carets
			.iter()
			.find(|c| c.at.path == [(0, 0)] && c.at.pos == 2)
			.expect("numerator end");
		let hit = caret_at(&l.carets, n.x, (n.top + n.bottom) / 2.0).expect("a caret");
		assert_eq!(hit, n.at);
		// Clicks left of everything go to the start of the top row.
		assert_eq!(
			caret_at(&l.carets, -5.0, 0.0).map(|c| (c.path, c.pos)),
			Some((Vec::new(), 0))
		);
	}

	#[test]
	fn empty_fields_draw_a_box_and_open_brackets_a_dim_close() {
		// Fields, and those of them that may stay empty: a fraction, the definite integral, degrees-minutes-seconds.
		let palette = crate::edit::palette();
		for (name, fields, optional) in [("fraction", 2, 0), ("definite integral", 4, 2), ("dd°mm'ss.ss''", 3, 2)] {
			let t = palette.iter().find(|t| t.name == name).unwrap();
			let l = layout_edit(&t.row, &Mono, 10.0);
			let boxes: Vec<bool> = l
				.items
				.iter()
				.filter_map(|i| match i {
					Item::Polyline { points, dim, .. } if points.first() == points.last() => Some(*dim),
					_ => None,
				})
				.collect();
			let dim = boxes.iter().filter(|d| **d).count();
			assert_eq!((boxes.len(), dim), (fields, optional), "{name}");
		}
		// Empty brackets hold no box, but a place for the caret.
		let call = layout_edit(edit("f()").row(), &Mono, 10.0);
		let full = |i: &Item| matches!(i, Item::Polyline { points, .. } if points.first() == points.last());
		assert!(!call.items.iter().any(full));
		assert_eq!(call.ascent, layout_edit(edit("f(1)").row(), &Mono, 10.0).ascent);
		let mut stops: Vec<f64> = call.carets.iter().map(|c| c.x).collect();
		stops.sort_by(f64::total_cmp);
		assert!(stops.len() == 4 && stops.windows(2).all(|w| w[0] < w[1]), "{stops:?}");
		// An empty top row draws nothing but keeps a line's height for the caret.
		let empty = layout_edit(&[], &Mono, 10.0);
		assert!(empty.items.is_empty() && empty.ascent > 0.0 && empty.carets.len() == 1);
		let open = layout_edit(edit("(1").row(), &Mono, 10.0);
		let closed = layout_edit(edit("(1)").row(), &Mono, 10.0);
		let dim = |l: &Layout| {
			l.items
				.iter()
				.filter(|i| matches!(i, Item::Polyline { dim: true, .. }))
				.count()
		};
		assert_eq!((dim(&open), dim(&closed)), (1, 0));
	}

	#[test]
	fn icon_fields_are_heavy_boxes_as_ti_draws_them() {
		let row = crate::edit::palette()[0].row.clone();
		let l = layout_icon(&row, &Mono, 20.0);
		let boxes: Vec<_> = l
			.items
			.iter()
			.filter_map(|i| match i {
				Item::Polyline { points, width, dim } if points.len() == 5 => Some((points, *width, *dim)),
				_ => None,
			})
			.collect();
		assert_eq!(boxes.len(), 2);
		for (points, width, dim) in boxes {
			// TI 6.3, 400 % capture: outer 10 × 13 px, edge 2 px, so the hole is about half the width.
			let (w, h) = ((points[1].0 - points[0].0).abs(), (points[2].1 - points[1].1).abs());
			let (outer_w, outer_h, hole_w) = (w + width, h + width, w - width);
			assert!(
				!dim && width >= 2.0 && (0.7..0.85).contains(&(outer_w / outer_h)) && hole_w / outer_w < 0.6,
				"{points:?} {width}"
			);
		}
	}

	/// TI's icons: `log□ □` without brackets, `dⁿ/d□ □` with `n` as the order and none under the line.
	#[test]
	fn log_and_derivative_icons_as_ti_draws_them() {
		let palette = crate::edit::palette();
		let texts = |name: &str| {
			let t = palette.iter().find(|t| t.name == name).unwrap();
			let l = layout_icon(&t.row, &Mono, 20.0);
			l.items
				.iter()
				.filter_map(|i| match i {
					Item::Text { text, .. } => Some(text.clone()),
					_ => None,
				})
				.collect::<Vec<_>>()
				.concat()
		};
		assert_eq!(texts("log to any base"), "log");
		// Brackets are 9-point arcs; the log icon has only its two field boxes.
		let log = palette.iter().find(|t| t.name == "log to any base").unwrap();
		let lines = layout_icon(&log.row, &Mono, 20.0)
			.items
			.iter()
			.filter(|i| matches!(i, Item::Polyline { .. }))
			.count();
		assert_eq!(lines, 2);
		assert_eq!(texts("nth derivative"), "dnd");
		assert_eq!(texts("2nd derivative"), "d2d");
	}

	/// The two brackets stand around the body, whatever it is.
	#[test]
	fn a_derivative_has_its_body_in_brackets() {
		let brackets = |s: &str| {
			let l = layout(&crate::parse(s).unwrap(), &Mono, 20.0);
			l.items.iter().filter(|i| matches!(i, Item::Polyline { .. })).count()
		};
		assert_eq!(brackets("d(x*x,x)|x=2"), 2);
		assert_eq!(brackets("d(x+1,x,2)"), 2);
	}

	#[test]
	fn every_palette_template_lays_out() {
		for crate::edit::Template { name, row, .. } in crate::edit::palette() {
			let l = layout_edit(&row, &Mono, 10.0);
			assert!(l.width > 0.0 && !l.items.is_empty(), "{name}");
			assert!(l.carets.len() > 2, "{name}");
		}
	}
}
