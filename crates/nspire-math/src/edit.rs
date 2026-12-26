//! The structural editor behind the 2D entry line and math boxes.
//!
//! [`MathNode`] is semantic and cannot hold what is half typed (`1+`, an open bracket, an empty template field), so
//! the editor keeps its own tree: rows of characters and templates whose fields are rows again. The caret is a path
//! into that tree. Keys follow TI ([`Editor::type_char`]): `/` makes a fraction from the operand before the caret,
//! `^` opens an exponent, `(` opens a bracket whose close bracket stays grey until `)` is typed over it.
//!
//! The linear codec stays the interchange form. [`Editor::node`] reads the rows like an r2dtotree row (characters
//! as linear text, templates as finished subtrees), [`Editor::text`] is linear text, and [`Editor::from_node`] and
//! [`Editor::paste`] turn a tree or linear text back into templates.

use crate::chars::{EULER, GRADIAN, RADIAN, TRANSPOSE, is_name_char};
use crate::node::{BinaryOp, DERIVATIVE, INTEGRAL, MathNode, PRODUCT, SQRT, SUM};
use crate::parser::{ParseError, parse};
use crate::printer::{PrintOptions, Printer, Sink, to_linear};
use crate::r2d::{Segment, parse_segments};

/// A row of the edit tree.
pub type Row = Vec<Elem>;

/// One element of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Elem {
	/// A character of linear text, in TI's document form (`−` negation, private-use `ℯ` and `𝒊`).
	Char(char),
	/// A template with its fields.
	Tpl(Tpl),
}

/// A template: its kind and one row per field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tpl {
	/// What it draws and how it reads.
	pub kind: Kind,
	/// The fields in the order of the linear form, which is also the order Tab walks them.
	pub slots: Vec<Row>,
}

/// Kind of a [`Tpl`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
	/// Numerator and denominator.
	Fraction,
	/// An exponent, raised after the element before it.
	Power,
	/// Brackets around one field.
	Paren {
		/// `)` was typed (or the brackets came from text); until then the close bracket is TI's grey one.
		closed: bool,
	},
	/// A template call (`√`, `root`, `abs`, `log`, `piecewise`, `system`, `∑`, `∏`, the derivative, `∫`,
	/// `limit`) whose fields are its arguments.
	Call(String),
	/// A matrix; the fields are the cells row by row.
	Matrix {
		/// Number of columns.
		cols: usize,
	},
	/// TI's `dd°mm'ss.ss''`: degrees, minutes and seconds.
	Dms,
	/// TI's `subscript`: a base and its subscript, whose digits read as `₀`…`₉` (TI copies `a₁`).
	Subscript,
}

impl Tpl {
	/// A template with `n` empty fields.
	pub fn empty(kind: Kind, n: usize) -> Tpl {
		Tpl {
			kind,
			slots: vec![Vec::new(); n],
		}
	}

	/// The field above (`up`) or below field `s`, for Up and Down.
	fn vertical(&self, s: usize, up: bool) -> Option<usize> {
		let to = match &self.kind {
			Kind::Fraction => (s == usize::from(up)).then_some(usize::from(!up)),
			Kind::Matrix { cols } if up => s.checked_sub((*cols).max(1)),
			Kind::Matrix { cols } => Some(s + (*cols).max(1)),
			Kind::Call(name) => match (name.to_ascii_lowercase().as_str(), self.slots.len(), up) {
				// root(radicand, index): the index sits up left.
				("root", 2, _) => (s == usize::from(!up)).then_some(usize::from(up)),
				// ∑(body, k, lower, upper) and ∫(body, x, lower, upper): ▲ goes to the upper limit.
				(SUM | PRODUCT, 4, true) => (s != 3).then_some(3),
				(SUM | PRODUCT, 4, false) => (s == 0 || s == 3).then_some(1),
				(INTEGRAL, 4, true) => (s != 3).then_some(3),
				(INTEGRAL, 4, false) => (s != 2).then_some(2),
				("piecewise", _, true) => s.checked_sub(2),
				("piecewise", _, false) => Some(s + 2),
				("system", _, true) => s.checked_sub(1),
				("system", _, false) => Some(s + 1),
				_ => None,
			},
			_ => None,
		};
		to.filter(|&t| t < self.slots.len())
	}
}

/// One entry of Utilities ▸ Math Templates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
	/// TI's tooltip name, with `n` for TI's glyph of a number the user picks.
	pub name: &'static str,
	/// What it inserts, empty fields; for a wizard, its form at the dialog's default size.
	pub row: Row,
	/// The field the caret starts in: TI asks for the variable, the lower limit, the index or the base first.
	pub start: usize,
	/// The size dialog it opens first.
	pub wizard: Option<Wizard>,
}

/// A size dialog a template opens before it is inserted (TI's template wizards; default size 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wizard {
	/// `Create Piecewise Function`: the number of pieces.
	Pieces,
	/// `Create a System of Equations`: the number of equations.
	Equations,
	/// `Create a Matrix`: rows and columns.
	Matrix,
}

impl Wizard {
	/// The template for the size picked; `cols` counts for the matrix only.
	pub fn row(self, n: usize, cols: usize) -> Row {
		let n = n.max(1);
		let call = |name: &str, slots: usize| vec![Elem::Tpl(Tpl::empty(Kind::Call(name.to_owned()), slots))];
		match self {
			Wizard::Pieces => call("piecewise", 2 * n),
			Wizard::Equations => call("system", n),
			Wizard::Matrix => matrix(n, cols),
		}
	}
}

/// TI's Math Templates in TI's grid order with TI's names (ui-reference 12.9 tab `2D`, observed in TI 6.3 on
/// 2026-12-05). Not built: the three variants TI's catalog lists but its grid does not show.
pub fn palette() -> Vec<Template> {
	let tpl = |name, row, start| Template {
		name,
		row,
		start,
		wizard: None,
	};
	let one = |kind: Kind, n: usize| vec![Elem::Tpl(Tpl::empty(kind, n))];
	let call = |name: &str, n: usize| one(Kind::Call(name.to_owned()), n);
	let wizard = |name, w: Wizard| Template {
		name,
		row: w.row(3, 3),
		start: 0,
		wizard: Some(w),
	};
	let mut second = Tpl::empty(Kind::Call(DERIVATIVE.to_owned()), 3);
	second.slots[2] = vec![Elem::Char('2')];
	vec![
		tpl("fraction", one(Kind::Fraction, 2), 0),
		tpl("exponent", one(Kind::Power, 1), 0),
		tpl("square root", call(SQRT, 1), 0),
		tpl("nth root", call("root", 2), 1),
		tpl(
			"natural exponential to a power",
			vec![Elem::Char(EULER), Elem::Tpl(Tpl::empty(Kind::Power, 1))],
			0,
		),
		tpl("log to any base", call("log", 2), 1),
		tpl("2-piece piecewise function", call("piecewise", 4), 0),
		wizard("n-piece piecewise function...", Wizard::Pieces),
		tpl("system of 2 equations", call("system", 2), 0),
		wizard("system of n equations...", Wizard::Equations),
		tpl("absolute value", call("abs", 1), 0),
		tpl("dd°mm'ss.ss''", one(Kind::Dms, 3), 0),
		tpl("2-by-2 matrix", matrix(2, 2), 0),
		tpl("1-by-2 matrix", matrix(1, 2), 0),
		tpl("2-by-1 matrix", matrix(2, 1), 0),
		wizard("m-by-n matrix", Wizard::Matrix),
		tpl("sum", call(SUM, 4), 1),
		tpl("product", call(PRODUCT, 4), 1),
		tpl("derivative", call(DERIVATIVE, 2), 1),
		tpl("2nd derivative", vec![Elem::Tpl(second)], 1),
		tpl("nth derivative", call(DERIVATIVE, 3), 1),
		tpl("definite integral", call(INTEGRAL, 4), 2),
		tpl("indefinite integral", call(INTEGRAL, 2), 0),
		tpl("limit", call("limit", 3), 1),
		tpl("subscript", one(Kind::Subscript, 2), 0),
	]
}

/// An empty `rows` × `cols` matrix template.
pub fn matrix(rows: usize, cols: usize) -> Row {
	let (rows, cols) = (rows.max(1), cols.max(1));
	vec![Elem::Tpl(Tpl::empty(Kind::Matrix { cols }, rows * cols))]
}

/// Where the caret stands: the fields walked into from the top row and the position in the innermost row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Caret {
	/// (element index, field index) steps from the top row.
	pub path: Vec<(usize, usize)>,
	/// Position in the row the path ends in; 0 is before its first element.
	pub pos: usize,
}

/// An expression being edited: rows, caret and selection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Editor {
	row: Row,
	caret: Caret,
	/// The other end of the selection, in the caret's row.
	anchor: Option<usize>,
}

impl Editor {
	/// An empty editor.
	pub fn new() -> Editor {
		Editor::default()
	}

	/// `node` with its templates, the caret at the end.
	pub fn from_node(node: &MathNode) -> Editor {
		let row = row_of(node);
		Editor {
			caret: Caret {
				path: Vec::new(),
				pos: row.len(),
			},
			row,
			anchor: None,
		}
	}

	/// Linear text read as a paste reads it.
	pub fn from_text(text: &str) -> Editor {
		let mut e = Editor::new();
		e.paste(text);
		e
	}

	/// The top row.
	pub fn row(&self) -> &Row {
		&self.row
	}

	/// Where the caret is.
	pub fn caret(&self) -> &Caret {
		&self.caret
	}

	/// The selected positions `start..end` in the caret's row.
	pub fn selection(&self) -> Option<(usize, usize)> {
		let a = self.anchor?;
		let p = self.caret.pos;
		(a != p).then(|| (a.min(p), a.max(p)))
	}

	/// Whether nothing is entered.
	pub fn is_empty(&self) -> bool {
		self.row.is_empty()
	}

	/// The expression; `Ok(None)` when empty, an error while it does not parse (an empty field among others).
	pub fn node(&self) -> Result<Option<MathNode>, ParseError> {
		row_node(&self.row)
	}

	/// Linear text: TI's form when the rows hold templates and parse, else what was typed, templates spelled out.
	pub fn text(&self) -> String {
		fragment_text(&self.row)
	}

	/// Every template spelled out (`((1)/(x-2))`, `x^(2)`): the form TI's Graphs store as `gg:expr`.
	pub fn template_text(&self) -> String {
		raw_text(&self.row)
	}

	fn current(&self) -> &Row {
		row_at(&self.row, &self.caret.path)
	}

	fn edit<R>(&mut self, f: impl FnOnce(&mut Row) -> R) -> R {
		let path = self.caret.path.clone();
		with_row(&mut self.row, &path, f)
	}

	/// Put the caret at `caret` (a click); invalid steps are dropped.
	pub fn set_caret(&mut self, caret: Caret) {
		let mut row = &self.row;
		let mut path = Vec::new();
		for &(i, s) in &caret.path {
			match row.get(i) {
				Some(Elem::Tpl(t)) if s < t.slots.len() => {
					path.push((i, s));
					row = &t.slots[s];
				}
				_ => break,
			}
		}
		self.caret = Caret {
			pos: caret.pos.min(row.len()),
			path,
		};
		self.anchor = None;
	}

	/// Select from `from` to `to`, as a drag does: between two places of one row what lies between them, else whole
	/// templates in the innermost row that holds both. The caret ends on `to`'s side.
	pub fn select(&mut self, from: &Caret, to: &Caret) {
		let shared = from.path.iter().zip(&to.path).take_while(|(a, b)| a == b).count();
		// What each end covers in the shared row: its place, or the template it is in.
		let span = |c: &Caret| c.path.get(shared).map_or((c.pos, c.pos), |&(i, _)| (i, i + 1));
		let (a, b) = (span(from), span(to));
		let (anchor, pos) = if a <= b { (a.0, b.1) } else { (a.1, b.0) };
		self.set_caret(Caret {
			path: from.path[..shared].to_vec(),
			pos,
		});
		self.anchor = Some(anchor.min(self.current().len()));
	}

	/// Select everything, the caret at the end.
	pub fn select_all(&mut self) {
		let end = Caret {
			path: Vec::new(),
			pos: self.row.len(),
		};
		self.select(&Caret::default(), &end);
	}

	/// Shift+Home and Shift+End: the selection reaches to the start or the end of the expression.
	pub fn select_to(&mut self, end: bool) {
		let from = Caret {
			path: self.caret.path.clone(),
			pos: self.anchor.unwrap_or(self.caret.pos),
		};
		let to = Caret {
			path: Vec::new(),
			pos: if end { self.row.len() } else { 0 },
		};
		self.select(&from, &to);
	}

	/// A typed character, with TI's keys: `/` takes the operand before the caret (or the selection) as the
	/// numerator of a fraction, `^` opens an exponent, `(` opens brackets, `)` closes the brackets the caret is in.
	pub fn type_char(&mut self, c: char) {
		// `./` and `.^` are TI's element-wise operators.
		let after_dot = self.selection().is_none()
			&& self.caret.pos > 0
			&& self.current().get(self.caret.pos - 1) == Some(&Elem::Char('.'));
		match c {
			'/' | '^' if after_dot => self.splice(vec![Elem::Char(c)], false),
			'/' => self.fraction(),
			'^' => self.insert(vec![Elem::Tpl(Tpl::empty(Kind::Power, 1))]),
			'(' => self.insert(vec![Elem::Tpl(Tpl::empty(Kind::Paren { closed: false }, 1))]),
			')' => self.close_paren(),
			_ => self.splice(vec![Elem::Char(c)], false),
		}
	}

	/// Insert elements (a palette template) in place of the selection; the caret goes into the first field.
	pub fn insert(&mut self, elems: Row) {
		self.splice(elems, true);
	}

	/// Insert a Math Templates entry with the caret in field `start`. An exponent on an empty line gets `Ans` as
	/// its base, as in TI.
	pub fn insert_template(&mut self, row: Row, start: usize) {
		if self.is_empty() && matches!(row.first(), Some(Elem::Tpl(t)) if t.kind == Kind::Power) {
			self.insert("Ans".chars().map(Elem::Char).collect());
		}
		self.insert(row);
		for _ in 0..start {
			self.tab(false);
		}
	}

	/// Paste linear text: templates where it parses, as TI shows pasted text in 2D, else the characters as they are.
	pub fn paste(&mut self, text: &str) {
		let text = text.trim();
		let parsed = if leads_with_operator(text) {
			// `+b/c` reads with a stand-in left operand, which the parser would otherwise drop or refuse.
			parse(&format!("0{text}")).ok().map(|n| row_of(&n)).and_then(|mut r| {
				(r.first() == Some(&Elem::Char('0'))).then(|| {
					r.remove(0);
					r
				})
			})
		} else {
			parse(text).ok().map(|n| row_of(&n))
		};
		let room = MAX_DEPTH - self.caret.path.len().min(MAX_DEPTH);
		let elems = parsed
			.filter(|r| depth(r) <= room)
			.unwrap_or_else(|| text.chars().map(Elem::Char).collect());
		self.splice(elems, false);
	}

	/// The selection as linear text.
	pub fn copy(&self) -> Option<String> {
		let (a, b) = self.selection()?;
		self.current().get(a..b).map(fragment_text)
	}

	/// The selection as linear text, removed.
	pub fn cut(&mut self) -> Option<String> {
		let text = self.copy()?;
		self.delete_selection();
		Some(text)
	}

	fn splice(&mut self, elems: Row, enter: bool) {
		if self.caret.path.len() + depth(&elems) > MAX_DEPTH {
			return;
		}
		self.delete_selection();
		let pos = self.caret.pos;
		let first = elems
			.iter()
			.position(|e| matches!(e, Elem::Tpl(t) if !t.slots.is_empty()))
			.filter(|_| enter);
		let n = elems.len();
		self.edit(|r| {
			let at = pos.min(r.len());
			r.splice(at..at, elems);
		});
		match first {
			Some(k) => {
				self.caret.path.push((pos + k, 0));
				self.caret.pos = 0;
			}
			None => self.caret.pos = pos + n,
		}
	}

	fn delete_selection(&mut self) -> bool {
		let Some((a, b)) = self.selection() else {
			self.anchor = None;
			return false;
		};
		self.edit(|r| {
			let b = b.min(r.len());
			r.drain(a.min(b)..b);
		});
		self.caret.pos = a;
		self.anchor = None;
		true
	}

	fn fraction(&mut self) {
		let pos = self.caret.pos;
		let (start, end) = self
			.selection()
			.unwrap_or_else(|| (operand_start(self.current(), pos), pos));
		let num = self.current().get(start..end).map_or(0, depth);
		if self.caret.path.len() + num + 1 > MAX_DEPTH {
			return;
		}
		self.anchor = None;
		let field = self.edit(|r| {
			let num: Row = r.drain(start..end.min(r.len())).collect();
			let field = usize::from(!num.is_empty());
			r.insert(
				start,
				Elem::Tpl(Tpl {
					kind: Kind::Fraction,
					slots: vec![num, Vec::new()],
				}),
			);
			field
		});
		self.caret.path.push((start, field));
		self.caret.pos = 0;
	}

	fn close_paren(&mut self) {
		self.delete_selection();
		if let Some(&(i, _)) = self.caret.path.last() {
			let parent = self.caret.path[..self.caret.path.len() - 1].to_vec();
			let pos = self.caret.pos;
			let closed = with_row(&mut self.row, &parent, |r| {
				let tail: Row = {
					let Some(Elem::Tpl(t)) = r.get_mut(i) else { return false };
					let Kind::Paren { closed } = &mut t.kind else {
						return false;
					};
					let Some(inner) = t.slots.first_mut() else { return false };
					// A typed bracket stays: `)` inside it, before its end, is a character.
					if *closed && pos < inner.len() {
						return false;
					}
					*closed = true;
					inner.drain(pos.min(inner.len())..).collect()
				};
				r.splice(i + 1..i + 1, tail);
				true
			});
			if closed {
				self.caret.path.pop();
				self.caret.pos = i + 1;
				return;
			}
		}
		self.splice(vec![Elem::Char(')')], false);
	}

	/// Left (`extend`: Shift+Left grows the selection). `false` when the caret cannot move.
	pub fn left(&mut self, extend: bool) -> bool {
		if extend {
			return self.extend(false);
		}
		if let Some((a, _)) = self.selection() {
			self.caret.pos = a;
			self.anchor = None;
			return true;
		}
		self.anchor = None;
		let pos = self.caret.pos;
		if pos == 0 {
			return self.leave(false);
		}
		// Into a template from the right: the end of its last field.
		let enter = match self.current().get(pos - 1) {
			Some(Elem::Tpl(t)) if !t.slots.is_empty() => Some((t.slots.len() - 1, t.slots.last().map_or(0, Vec::len))),
			_ => None,
		};
		match enter {
			Some((s, len)) => {
				self.caret.path.push((pos - 1, s));
				self.caret.pos = len;
			}
			None => self.caret.pos = pos - 1,
		}
		true
	}

	/// Right (`extend`: Shift+Right). `false` when the caret cannot move.
	pub fn right(&mut self, extend: bool) -> bool {
		if extend {
			return self.extend(true);
		}
		if let Some((_, b)) = self.selection() {
			self.caret.pos = b;
			self.anchor = None;
			return true;
		}
		self.anchor = None;
		let pos = self.caret.pos;
		match self.current().get(pos) {
			None => self.leave(true),
			Some(Elem::Tpl(t)) if !t.slots.is_empty() => {
				self.caret.path.push((pos, 0));
				self.caret.pos = 0;
				true
			}
			Some(_) => {
				self.caret.pos = pos + 1;
				true
			}
		}
	}

	/// From the edge of a field to the next field (`forward`) or the previous one, or out of the template.
	fn leave(&mut self, forward: bool) -> bool {
		let Some((i, s)) = self.caret.path.pop() else {
			return false;
		};
		let fields: Vec<usize> = match self.current().get(i) {
			Some(Elem::Tpl(t)) => t.slots.iter().map(Vec::len).collect(),
			_ => Vec::new(),
		};
		match (forward, s) {
			(true, s) if s + 1 < fields.len() => {
				self.caret.path.push((i, s + 1));
				self.caret.pos = 0;
			}
			(true, _) => self.caret.pos = i + 1,
			(false, 0) => self.caret.pos = i,
			(false, s) => {
				self.caret.path.push((i, s - 1));
				self.caret.pos = fields.get(s - 1).copied().unwrap_or(0);
			}
		}
		true
	}

	fn extend(&mut self, forward: bool) -> bool {
		let pos = self.caret.pos;
		let anchor = self.anchor.unwrap_or(pos);
		if forward && pos < self.current().len() {
			self.caret.pos += 1;
		} else if !forward && pos > 0 {
			self.caret.pos -= 1;
		} else if let Some((i, _)) = self.caret.path.pop() {
			// At the edge of a field the selection grows to the whole template.
			self.anchor = Some(if forward { i } else { i + 1 });
			self.caret.pos = if forward { i + 1 } else { i };
			return true;
		} else {
			return false;
		}
		self.anchor = Some(anchor);
		true
	}

	/// Tab (`back`: Shift+Tab): the next (previous) field of the template the caret is in, then out of it.
	/// `false` outside templates.
	pub fn tab(&mut self, back: bool) -> bool {
		self.anchor = None;
		!self.caret.path.is_empty() && self.leave(!back)
	}

	/// Up (`up`) or Down: the field above or below in the innermost template that has one (a denominator's
	/// numerator, an integral's upper limit, the next matrix row). `false` when there is none.
	pub fn vertical(&mut self, up: bool) -> bool {
		for depth in (0..self.caret.path.len()).rev() {
			let (i, s) = self.caret.path[depth];
			let target = match row_at(&self.row, &self.caret.path[..depth]).get(i) {
				Some(Elem::Tpl(t)) => t.vertical(s, up).map(|f| (f, t.slots[f].len())),
				_ => None,
			};
			if let Some((f, len)) = target {
				self.caret.path.truncate(depth);
				self.caret.path.push((i, f));
				self.caret.pos = len;
				self.anchor = None;
				return true;
			}
		}
		false
	}

	/// Home: the start of the expression.
	pub fn home(&mut self) {
		self.caret = Caret::default();
		self.anchor = None;
	}

	/// End: the end of the expression.
	pub fn end(&mut self) {
		self.caret = Caret {
			path: Vec::new(),
			pos: self.row.len(),
		};
		self.anchor = None;
	}

	/// Backspace: the selection, the element before the caret (an empty template with it; into a filled one), or
	/// at the start of a field the template itself, its fields staying in its place. `false` when nothing changed.
	pub fn backspace(&mut self) -> bool {
		if self.delete_selection() {
			return true;
		}
		let pos = self.caret.pos;
		if pos == 0 {
			return self.dissolve(false);
		}
		if matches!(self.current().get(pos - 1), Some(Elem::Tpl(t)) if t.slots.iter().any(|s| !s.is_empty())) {
			return self.left(false);
		}
		self.edit(|r| {
			if pos <= r.len() {
				r.remove(pos - 1);
			}
		});
		self.caret.pos = pos - 1;
		true
	}

	/// Delete: as Backspace, forwards.
	pub fn delete(&mut self) -> bool {
		if self.delete_selection() {
			return true;
		}
		let pos = self.caret.pos;
		let filled = match self.current().get(pos) {
			None => return self.dissolve(true),
			Some(e) => matches!(e, Elem::Tpl(t) if t.slots.iter().any(|s| !s.is_empty())),
		};
		if filled {
			return self.right(false);
		}
		self.edit(|r| {
			if pos < r.len() {
				r.remove(pos);
			}
		});
		true
	}

	/// Remove the template whose field the caret is in and put its fields' contents in its place.
	fn dissolve(&mut self, at_end: bool) -> bool {
		let Some((i, s)) = self.caret.path.pop() else {
			return false;
		};
		let offset = self.edit(|r| {
			if !matches!(r.get(i), Some(Elem::Tpl(_))) {
				return 0;
			}
			let Elem::Tpl(t) = r.remove(i) else { return 0 };
			let mut flat = Vec::new();
			let mut offset = 0;
			for (k, field) in t.slots.into_iter().enumerate() {
				if k == s {
					offset = flat.len() + if at_end { field.len() } else { 0 };
				}
				flat.extend(field);
			}
			r.splice(i..i, flat);
			offset
		});
		self.caret.pos = i + offset;
		true
	}

	/// The matrix cell the caret is in: (path depth, element, field, columns).
	fn matrix_cell(&self) -> Option<(usize, usize, usize, usize)> {
		(0..self.caret.path.len()).rev().find_map(|depth| {
			let (i, s) = self.caret.path[depth];
			match row_at(&self.row, &self.caret.path[..depth]).get(i) {
				Some(Elem::Tpl(Tpl {
					kind: Kind::Matrix { cols },
					..
				})) => Some((depth, i, s, (*cols).max(1))),
				_ => None,
			}
		})
	}

	/// Alt+Enter in a matrix: a new row below the caret's. `false` outside matrices.
	pub fn add_matrix_row(&mut self) -> bool {
		let Some((depth, i, s, cols)) = self.matrix_cell() else {
			return false;
		};
		let at = (s / cols + 1) * cols;
		let parent = self.caret.path[..depth].to_vec();
		with_row(&mut self.row, &parent, |r| {
			if let Some(Elem::Tpl(t)) = r.get_mut(i) {
				let at = at.min(t.slots.len());
				t.slots.splice(at..at, vec![Vec::new(); cols]);
			}
		});
		self.caret.path.truncate(depth);
		self.caret.path.push((i, at + s % cols));
		self.caret.pos = 0;
		self.anchor = None;
		true
	}

	/// Shift+Enter in a matrix: a new column right of the caret's. `false` outside matrices.
	pub fn add_matrix_column(&mut self) -> bool {
		let Some((depth, i, s, cols)) = self.matrix_cell() else {
			return false;
		};
		let (row, col) = (s / cols, s % cols);
		let parent = self.caret.path[..depth].to_vec();
		with_row(&mut self.row, &parent, |r| {
			if let Some(Elem::Tpl(t)) = r.get_mut(i) {
				for k in (0..t.slots.len() / cols).rev() {
					t.slots.insert(k * cols + col + 1, Vec::new());
				}
				t.kind = Kind::Matrix { cols: cols + 1 };
			}
		});
		self.caret.path.truncate(depth);
		self.caret.path.push((i, row * (cols + 1) + col + 1));
		self.caret.pos = 0;
		self.anchor = None;
		true
	}
}

fn row_at<'a>(mut row: &'a Row, path: &[(usize, usize)]) -> &'a Row {
	for &(i, s) in path {
		match row.get(i) {
			Some(Elem::Tpl(t)) if s < t.slots.len() => row = &t.slots[s],
			_ => break,
		}
	}
	row
}

/// Run `f` on the row at `path` (the deepest valid one).
fn with_row<R>(row: &mut Row, path: &[(usize, usize)], f: impl FnOnce(&mut Row) -> R) -> R {
	if let Some((&(i, s), rest)) = path.split_first()
		&& let Some(Elem::Tpl(t)) = row.get_mut(i)
		&& let Some(field) = t.slots.get_mut(s)
	{
		return with_row(field, rest, f);
	}
	f(row)
}

/// Where the operand ending at `end` starts: a name or number, a bracket with the name before it (a call), a
/// list, an index, a template, each with the exponents and post operators after it.
fn operand_start(row: &[Elem], end: usize) -> usize {
	let word = |e: &Elem| matches!(e, Elem::Char(c) if is_name_char(*c) || *c == '.');
	let mut i = end.min(row.len());
	while i > 0 {
		if let Elem::Char(close @ (')' | ']' | '}')) = row[i - 1] {
			// A bracket typed as characters: back to its opener, with the name of a call or index before it.
			let open = match close {
				')' => '(',
				']' => '[',
				_ => '{',
			};
			let mut depth = 0;
			let mut k = i;
			while k > 0 {
				k -= 1;
				match row[k] {
					Elem::Char(c) if c == close => depth += 1,
					Elem::Char(c) if c == open => depth -= 1,
					_ => {}
				}
				if depth == 0 {
					break;
				}
			}
			if depth != 0 {
				return end;
			}
			i = k;
			if close != '}' {
				while i > 0 && word(&row[i - 1]) {
					i -= 1;
				}
			}
			break;
		}
		match &row[i - 1] {
			Elem::Tpl(t) if t.kind == Kind::Power => i -= 1,
			Elem::Char('!' | '%' | '°' | '\'' | RADIAN | GRADIAN | TRANSPOSE) => i -= 1,
			Elem::Tpl(t) => {
				i -= 1;
				if matches!(t.kind, Kind::Paren { .. }) {
					while i > 0 && word(&row[i - 1]) {
						i -= 1;
					}
				}
				break;
			}
			e if word(e) => {
				while i > 0 && word(&row[i - 1]) {
					i -= 1;
				}
				break;
			}
			_ => break,
		}
	}
	i
}

/// Deepest nesting of templates: the rows are walked recursively, and their text must stay within what the parser
/// reads (64 sub-expressions; a bracket after two operators, as in `1+x*(`, takes three).
const MAX_DEPTH: usize = 20;

/// How deep templates nest in `row`.
fn depth(row: &[Elem]) -> usize {
	row.iter()
		.map(|e| match e {
			Elem::Char(_) => 0,
			Elem::Tpl(t) => 1 + t.slots.iter().map(|s| depth(s)).max().unwrap_or(0),
		})
		.max()
		.unwrap_or(0)
}

fn has_2d(row: &[Elem]) -> bool {
	row.iter().any(|e| match e {
		Elem::Char(_) => false,
		Elem::Tpl(t) => !matches!(t.kind, Kind::Paren { .. }) || t.slots.iter().any(|s| has_2d(s)),
	})
}

/// Whether text starts with an infix operator (a copied or pasted part of an expression).
fn leads_with_operator(text: &str) -> bool {
	text.starts_with([
		'+', '*', '/', '^', '=', '≠', '<', '>', '≤', '≥', '|', '→', '▶', '►', '&', '∠',
	])
}

fn fragment_text(row: &[Elem]) -> String {
	if !has_2d(row) {
		return raw_text(row);
	}
	let lead = matches!(row.first(), Some(Elem::Char(c)) if leads_with_operator(c.encode_utf8(&mut [0; 4])));
	let mut whole = Vec::with_capacity(row.len() + 1);
	if lead {
		whole.push(Elem::Char('0'));
	}
	whole.extend_from_slice(row);
	let text = match row_node(&whole) {
		Ok(Some(n)) if lead => to_linear(&n).strip_prefix('0').map(str::to_owned),
		Ok(Some(n)) => Some(to_linear(&n)),
		_ => None,
	};
	text.unwrap_or_else(|| raw_text(row))
}

/// Text that reads back as the same templates even where they do not parse yet.
fn raw_text(row: &[Elem]) -> String {
	let mut s = String::new();
	for e in row {
		let t = match e {
			Elem::Char(c) => {
				s.push(*c);
				continue;
			}
			Elem::Tpl(t) => t,
		};
		let fields: Vec<String> = t.slots.iter().map(|r| raw_text(r)).collect();
		match &t.kind {
			Kind::Paren { .. } => s.push_str(&format!("({})", fields.concat())),
			Kind::Power => s.push_str(&format!("^({})", fields.concat())),
			Kind::Fraction => s.push_str(&format!("(({}))", fields.join(")/("))),
			Kind::Call(name) => s.push_str(&format!("{name}({})", fields.join(","))),
			Kind::Matrix { cols } => {
				let rows: Vec<String> = fields.chunks((*cols).max(1)).map(|r| r.join(",")).collect();
				s.push_str(&format!("[[{}]]", rows.join("][")));
			}
			// As TI copies it: empty minutes and seconds are left out.
			Kind::Dms => {
				let field = |i: usize| fields.get(i).map_or("", String::as_str);
				s.push_str(&format!("{}°", field(0)));
				for (i, mark) in [(1, "'"), (2, "''")] {
					if !field(i).is_empty() {
						s.push_str(&format!("{}{mark}", field(i)));
					}
				}
			}
			// shortcut: only digits have subscript forms here; TI's handling of a letter is not observed.
			Kind::Subscript => {
				s.push_str(fields.first().map_or("", String::as_str));
				let sub = fields.get(1).map_or("", String::as_str);
				s.extend(
					sub.chars()
						.map(|c| c.to_digit(10).and_then(|d| char::from_u32(0x2080 + d)).unwrap_or(c)),
				);
			}
		}
	}
	s
}

fn row_node(row: &[Elem]) -> Result<Option<MathNode>, ParseError> {
	let mut segments = Vec::new();
	collect(row, &mut segments)?;
	parse_segments(segments)
}

fn push_text(out: &mut Vec<Segment>, text: &str) {
	match out.last_mut() {
		Some(Segment::Text(t)) => t.push_str(text),
		_ => out.push(Segment::Text(text.to_owned())),
	}
}

fn syntax_error() -> ParseError {
	ParseError {
		message: "Syntax error".to_owned(),
		offset: 0,
	}
}

/// A template field: empty is an error.
fn field(row: &[Elem]) -> Result<MathNode, ParseError> {
	row_node(row)?.ok_or_else(syntax_error)
}

/// Characters and brackets as linear text, every other template as a finished subtree.
fn collect(row: &[Elem], out: &mut Vec<Segment>) -> Result<(), ParseError> {
	for e in row {
		let t = match e {
			Elem::Char(c) => {
				push_text(out, c.encode_utf8(&mut [0; 4]));
				continue;
			}
			Elem::Tpl(t) => t,
		};
		let fields = || t.slots.iter().map(|r| field(r)).collect::<Result<Vec<_>, _>>();
		let node = match &t.kind {
			Kind::Paren { .. } => {
				push_text(out, "(");
				for r in &t.slots {
					collect(r, out)?;
				}
				push_text(out, ")");
				continue;
			}
			// Text the lexer reads as a DMS number or a name; the degrees and the base are required.
			Kind::Dms | Kind::Subscript => {
				if t.slots.first().is_none_or(Vec::is_empty) {
					return Err(syntax_error());
				}
				push_text(out, &raw_text(std::slice::from_ref(e)));
				continue;
			}
			Kind::Power => {
				push_text(out, "^");
				field(t.slots.first().map_or(&[][..], Vec::as_slice))?
			}
			Kind::Fraction => {
				let mut f = fields()?.into_iter();
				match (f.next(), f.next()) {
					(Some(n), Some(d)) => MathNode::binary(BinaryOp::Div, n, d),
					_ => return Err(syntax_error()),
				}
			}
			Kind::Call(name) => MathNode::call(name, fields()?),
			Kind::Matrix { cols } => {
				MathNode::Matrix(fields()?.chunks((*cols).max(1)).map(<[MathNode]>::to_vec).collect())
			}
		};
		out.push(Segment::Node(node));
	}
	Ok(())
}

/// The calls drawn as templates, by name and argument count.
fn is_template_call(name: &str, n: usize) -> bool {
	match name.to_ascii_lowercase().as_str() {
		SQRT | "abs" => n == 1,
		"root" | "log" => n == 2,
		"piecewise" => n >= 2 && n.is_multiple_of(2),
		"system" => n >= 1,
		SUM | PRODUCT => n == 4,
		DERIVATIVE => n == 2 || n == 3,
		INTEGRAL => n == 2 || n == 4,
		"limit" => n == 3,
		_ => false,
	}
}

/// The rows for a tree, through the linear printer: its text as characters, its brackets as closed brackets, its
/// fractions, exponents, matrices and template calls as templates.
fn row_of(node: &MathNode) -> Row {
	let mut sink = RowSink {
		row: Vec::new(),
		outer: Vec::new(),
	};
	Printer {
		out: &mut sink,
		o: &PrintOptions::default(),
	}
	.node(node);
	while let Some(prev) = sink.outer.pop() {
		let inner = std::mem::replace(&mut sink.row, prev);
		sink.row.push(Elem::Tpl(Tpl {
			kind: Kind::Paren { closed: true },
			slots: vec![inner],
		}));
	}
	sink.row
}

struct RowSink {
	row: Row,
	/// The rows around open brackets.
	outer: Vec<Row>,
}

impl Sink for RowSink {
	fn text(&mut self, s: &str) {
		self.row.extend(s.chars().map(Elem::Char));
	}

	fn paren(&mut self, open: bool) {
		if open {
			self.outer.push(std::mem::take(&mut self.row));
		} else if let Some(prev) = self.outer.pop() {
			let inner = std::mem::replace(&mut self.row, prev);
			self.row.push(Elem::Tpl(Tpl {
				kind: Kind::Paren { closed: true },
				slots: vec![inner],
			}));
		} else {
			self.row.push(Elem::Char(')'));
		}
	}

	fn template(&mut self, n: &MathNode, _o: &PrintOptions) -> bool {
		let (kind, fields): (Kind, Vec<&MathNode>) = match n {
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} => (Kind::Fraction, vec![lhs, rhs]),
			MathNode::Matrix(rows)
				if rows.first().is_some_and(|r| !r.is_empty()) && rows.iter().all(|r| r.len() == rows[0].len()) =>
			{
				(Kind::Matrix { cols: rows[0].len() }, rows.iter().flatten().collect())
			}
			MathNode::Call { name, args }
				if is_template_call(name, args.len()) && !args.contains(&MathNode::Missing) =>
			{
				(Kind::Call(name.clone()), args.iter().collect())
			}
			_ => return false,
		};
		self.row.push(Elem::Tpl(Tpl {
			kind,
			slots: fields.into_iter().map(row_of).collect(),
		}));
		true
	}

	fn power(&mut self, exponent: &MathNode, _o: &PrintOptions) -> bool {
		self.row.push(Elem::Tpl(Tpl {
			kind: Kind::Power,
			slots: vec![row_of(exponent)],
		}));
		true
	}

	fn atomic_fractions(&self) -> bool {
		true
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Keys as TI reads them: characters typed, `→` Right, `←` Left, `↑` Up, `↓` Down, `⌫` Backspace, `⇥` Tab.
	fn keys(e: &mut Editor, keys: &str) {
		for c in keys.chars() {
			match c {
				'→' => {
					e.right(false);
				}
				'←' => {
					e.left(false);
				}
				'↑' => {
					e.vertical(true);
				}
				'↓' => {
					e.vertical(false);
				}
				'⌫' => {
					e.backspace();
				}
				'⇥' => {
					e.tab(false);
				}
				c => e.type_char(c),
			}
		}
	}

	fn typed(k: &str) -> Editor {
		let mut e = Editor::new();
		keys(&mut e, k);
		e
	}

	fn node(text: &str) -> MathNode {
		parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
	}

	fn chars(s: &str) -> Row {
		s.chars().map(Elem::Char).collect()
	}

	fn frac(n: &str, d: &str) -> Elem {
		Elem::Tpl(Tpl {
			kind: Kind::Fraction,
			slots: vec![chars(n), chars(d)],
		})
	}

	#[test]
	fn slash_takes_the_operand_before_it() {
		let e = typed("1/3→+2^10→");
		assert_eq!(e.text(), "1/3+2^10");
		assert_eq!(e.node(), Ok(Some(node("1/3+2^10"))));
		// Without Right, `+` stays in the denominator, as TI types it.
		assert_eq!(typed("1/3+2").node(), Ok(Some(node("1/(3+2)"))));
		for (k, expect) in [
			("2+3/4", "2+3/4"),
			("(a+b)/2", "(a+b)/2"),
			("sin(x)/2", "sin(x)/2"),
			("x^2→/3", "x^2/3"),
			("2x/3", "2*x/3"),
			("5!/2", "5!/2"),
			("{1,2}/2", "{1,2}/2"),
			("m[1]/2", "m[1]/2"),
			("[[1,2]]/2", "[[1,2]]/2"),
			("a ./ b", "a ./ b"),
			("a .^ 2", "a .^ 2"),
		] {
			assert_eq!(typed(k).node(), Ok(Some(node(expect))), "{k}");
		}
		let e = typed("2+3/4");
		assert_eq!(e.row()[2], frac("3", "4"));
		// Nothing before it: an empty numerator takes the caret.
		let e = typed("/");
		assert_eq!(e.caret().path, [(0, 0)]);
		assert!(e.node().is_err());
		assert_eq!(e.text(), "(()/())");
	}

	#[test]
	fn brackets_close_over_the_grey_bracket() {
		let e = typed("solve(f(x)=0,x)");
		assert_eq!(e.text(), "solve(f(x)=0,x)");
		assert_eq!(e.node(), Ok(Some(node("solve(f(x)=0,x)"))));
		// An open bracket still closes in the text, as TI's grey bracket does.
		let e = typed("(1+2");
		assert!(matches!(
			&e.row()[0],
			Elem::Tpl(Tpl {
				kind: Kind::Paren { closed: false },
				..
			})
		));
		assert_eq!(e.text(), "(1+2)");
		// `)` inside an open bracket closes it there; the rest moves out.
		let e = typed("(12←)");
		assert_eq!(e.text(), "(1)2");
		assert_eq!(e.caret(), &Caret { path: vec![], pos: 1 });
		// Inside a typed bracket, before its end, `)` is a character.
		let e = typed("(12)←←)");
		assert_eq!(e.text(), "(1)2)");
		assert_eq!(typed("sqrt(8)").node(), Ok(Some(node("√(8)"))));
	}

	#[test]
	fn exponents_and_typed_definitions() {
		let e = typed("Define f(x)=x^2→-2");
		assert_eq!(e.text(), "Define f(x)=x^2-2");
		assert_eq!(e.node(), Ok(Some(node("Define f(x)=x^2-2"))));
		// TI's exponent keeps what follows until the caret leaves it.
		assert_eq!(typed("x^2-2").node(), Ok(Some(node("x^(2-2)"))));
	}

	#[test]
	fn arrows_walk_fields() {
		let mut e = typed("1/2→");
		assert_eq!(e.caret(), &Caret { path: vec![], pos: 1 });
		let mut seen = Vec::new();
		while e.left(false) {
			seen.push(e.caret().clone());
		}
		let c = |path: &[(usize, usize)], pos| Caret {
			path: path.to_vec(),
			pos,
		};
		assert_eq!(
			seen,
			[
				c(&[(0, 1)], 1),
				c(&[(0, 1)], 0),
				c(&[(0, 0)], 1),
				c(&[(0, 0)], 0),
				c(&[], 0)
			]
		);
		let mut back = Vec::new();
		while e.right(false) {
			back.push(e.caret().clone());
		}
		assert_eq!(
			back,
			[
				c(&[(0, 0)], 0),
				c(&[(0, 0)], 1),
				c(&[(0, 1)], 0),
				c(&[(0, 1)], 1),
				c(&[], 1)
			]
		);
		// Up and Down between numerator and denominator; nowhere to go at the top.
		let mut e = typed("x/y");
		assert!(e.vertical(true));
		assert_eq!(e.caret(), &c(&[(0, 0)], 1));
		keys(&mut e, "2");
		assert_eq!(e.text(), "x2/y");
		assert!(!e.vertical(true));
		assert!(e.vertical(false));
		assert_eq!(e.caret(), &c(&[(0, 1)], 1));
		e.end();
		assert!(!e.vertical(true) && !e.vertical(false));
		// Tab: the next field, then out.
		let mut e = typed("1/");
		e.left(false);
		assert_eq!(e.caret(), &c(&[(0, 0)], 1));
		assert!(e.tab(false));
		assert_eq!(e.caret(), &c(&[(0, 1)], 0));
		assert!(e.tab(false));
		assert_eq!(e.caret(), &c(&[], 1));
		assert!(!e.tab(false));
	}

	#[test]
	fn up_from_an_integrand_goes_to_the_upper_limit() {
		let mut e = Editor::new();
		e.insert(palette()[21].row.clone());
		keys(&mut e, "x^2→⇥x⇥0⇥1");
		assert_eq!(e.node(), Ok(Some(node("∫(x^2,x,0,1)"))));
		let mut e = Editor::new();
		e.insert(palette()[21].row.clone());
		keys(&mut e, "t↑b↓a");
		assert_eq!(e.caret().path, [(0, 2)]);
		let mut e = Editor::from_node(&node("∑(k,k,1,n)"));
		e.set_caret(Caret {
			path: vec![(0, 0)],
			pos: 1,
		});
		assert!(e.vertical(true));
		assert_eq!(e.caret().path, [(0, 3)]);
	}

	#[test]
	fn backspace_dissolves_templates() {
		let mut e = typed("2^3");
		keys(&mut e, "⌫");
		assert_eq!(e.text(), "2^()");
		keys(&mut e, "⌫");
		assert_eq!(e.row(), &chars("2"));
		assert_eq!(e.caret(), &Caret { path: vec![], pos: 1 });
		// At the start of a denominator the fraction goes and both parts stay.
		let mut e = typed("12/34");
		e.left(false);
		e.left(false);
		keys(&mut e, "⌫");
		assert_eq!(e.row(), &chars("1234"));
		assert_eq!(e.caret().pos, 2);
		// Behind a filled template Backspace goes into it; an empty one goes at once.
		let mut e = typed("1/2→");
		keys(&mut e, "⌫");
		assert_eq!(
			e.caret(),
			&Caret {
				path: vec![(0, 1)],
				pos: 1
			}
		);
		keys(&mut e, "⌫⌫");
		assert_eq!(e.row(), &chars("1"));
		let mut e = Editor::new();
		e.insert(palette()[2].row.clone());
		e.right(false);
		assert!(e.backspace());
		assert!(e.is_empty());
		assert!(!e.backspace());
		// Delete at the end of a field dissolves too.
		let mut e = typed("(ab");
		assert!(e.delete());
		assert_eq!(e.row(), &chars("ab"));
	}

	#[test]
	fn a_drag_selects_across_templates() {
		// `a+(1)/(2)*b`: the fraction is element 2.
		let mut e = Editor::from_text("a+1/2*b");
		let at = |path: &[(usize, usize)], pos| Caret {
			path: path.to_vec(),
			pos,
		};
		let mut drag = |from: &Caret, to: &Caret| {
			e.select(from, to);
			(e.selection(), e.caret().clone())
		};
		assert_eq!(drag(&at(&[], 0), &at(&[], 2)), (Some((0, 2)), at(&[], 2)));
		assert_eq!(drag(&at(&[], 5), &at(&[], 4)), (Some((4, 5)), at(&[], 4)));
		// Out of a field or into one: the whole fraction.
		assert_eq!(drag(&at(&[(2, 0)], 1), &at(&[], 5)), (Some((2, 5)), at(&[], 5)));
		assert_eq!(drag(&at(&[], 5), &at(&[(2, 1)], 0)), (Some((2, 5)), at(&[], 2)));
		assert_eq!(drag(&at(&[(2, 0)], 0), &at(&[(2, 1)], 1)), (Some((2, 3)), at(&[], 3)));
		// Inside one field.
		assert_eq!(
			drag(&at(&[(2, 1)], 0), &at(&[(2, 1)], 1)),
			(Some((0, 1)), at(&[(2, 1)], 1))
		);
		// No move selects nothing.
		assert_eq!(drag(&at(&[], 1), &at(&[], 1)), (None, at(&[], 1)));
		// Everything, also from inside a template.
		e.set_caret(at(&[(2, 1)], 0));
		e.select_all();
		assert_eq!((e.selection(), e.caret()), (Some((0, 5)), &at(&[], 5)));
		// Shift+Home and Shift+End, from the end of the caret's selection that stands still.
		e.set_caret(at(&[], 4));
		e.left(true);
		e.select_to(false);
		assert_eq!((e.selection(), e.caret()), (Some((0, 4)), &at(&[], 0)));
		e.select_to(true);
		assert_eq!((e.selection(), e.caret()), (Some((4, 5)), &at(&[], 5)));
		// Out of a template it takes the whole template.
		e.set_caret(at(&[(2, 1)], 1));
		e.select_to(false);
		assert_eq!(e.selection(), Some((0, 3)));
		// Delete then clears a whole expression.
		e.select_all();
		e.delete();
		assert!(e.is_empty());
	}

	#[test]
	fn selection_copy_cut_and_paste() {
		let mut e = typed("a+b");
		assert!(e.left(true) && e.left(true));
		assert_eq!(e.selection(), Some((1, 3)));
		assert_eq!(e.copy().as_deref(), Some("+b"));
		assert_eq!(e.cut().as_deref(), Some("+b"));
		assert_eq!(e.text(), "a");
		// The selection becomes a numerator.
		let mut e = typed("a+b");
		e.left(true);
		e.left(true);
		e.left(true);
		keys(&mut e, "/2");
		assert_eq!(e.node(), Ok(Some(node("(a+b)/2"))));
		// Shift+Left at the start of a field selects the whole template.
		let mut e = typed("1+x/y");
		e.left(false);
		assert!(e.left(true));
		assert_eq!(e.caret().path, Vec::<(usize, usize)>::new());
		assert_eq!(e.selection(), Some((2, 3)));
		assert_eq!(e.copy().as_deref(), Some("x/y"));
		// Typing replaces the selection.
		keys(&mut e, "z");
		assert_eq!(e.text(), "1+z");
		// Paste parses linear text into templates; text that does not parse stays as typed.
		let mut e = Editor::new();
		e.paste("x^2+1/2");
		assert!(matches!(e.row()[1], Elem::Tpl(Tpl { kind: Kind::Power, .. })));
		assert_eq!(e.text(), "x^2+1/2");
		assert_eq!(e.caret().pos, e.row().len());
		// A part that starts with an operator keeps it, both ways.
		let mut e = typed("a+b/c→");
		e.left(true);
		e.left(true);
		assert_eq!(e.cut().as_deref(), Some("+b/c"));
		e.paste("+b/c");
		assert_eq!((e.text().as_str(), e.row().len()), ("a+b/c", 3));
		e.paste("^2");
		assert_eq!(e.text(), "a+(b/c)^2");
		let mut e = typed("3_m►");
		e.paste("_ft");
		assert_eq!(e.text(), "3_m►_ft");
		assert_eq!(Editor::from_text("1+").text(), "1+");
	}

	#[test]
	fn trees_and_text_round_trip() {
		for text in [
			"1/3+2^10",
			"2/(3+x)^2",
			"√(b^2-4*a*c)",
			"x=(−b+√(b^2-4*a*c))/(2*a)",
			"[[1,2/3][x^2,√(2)]]",
			"{1,2/3,\"a<b&c\"}",
			"system(x+y=1,x-y=2)",
			"piecewise(x,x>0,−x,x≤0)",
			"solve(x^2=2,x)|x>0",
			"(a/b)^2",
			"−(a/b)",
			"f(g(h(x)))",
			"Define f(x)=x^2",
			"ℯ^(−x^2/2)",
			"\u{F008}(x^3,x)",
			"\u{F008}(x^3,x,2)",
			"∫(x^2,x,0,1)",
			"∫(sin(x),x)",
			"∑(k^2,k,1,n)",
			"∏(1/k,k,1,5)",
			"limit(1/x,x,0)",
			"limit(1/x,x,0,1)",
			"log(8,2)",
			"root(8,3)",
			"abs(x-1)",
			"x*abs(y)",
			"2^3^2",
			"(2^3)^2",
			"a/b/c",
			"a/(b/c)",
			"x^(−1)",
			"[[1,2][3,4]]^(−1)",
			"√(x)[2]",
			"1→a:2→b:g(a,b)",
			"30°15'10''",
			"tvmPV(48,4,−500,30000,12,12)",
			"amortTbl(12,60,10,5000,,12,12)",
			"Define g(x)=Func\r:Return x\r:EndFunc",
		] {
			let n = node(text);
			let e = Editor::from_node(&n);
			assert_eq!(e.node(), Ok(Some(n.clone())), "{text}: {:?}", e.row());
			assert_eq!(parse(&e.text()), Ok(n), "{text} as {}", e.text());
		}
		assert!(has_2d(Editor::from_node(&node("1/2")).row()));
		assert!(!has_2d(Editor::from_node(&node("f(g(x))")).row()));
	}

	#[test]
	fn palette_templates_fill_to_valid_expressions() {
		for Template { name, row, .. } in palette() {
			// After a number, so the exponent has a base; a subscript needs a name.
			let fill = if name == "subscript" { "x" } else { "1" };
			let mut e = typed("2");
			e.insert(row);
			assert!(!e.caret().path.is_empty(), "{name}: the caret goes into a field");
			assert!(e.node().is_err(), "{name}: empty fields do not parse");
			loop {
				keys(&mut e, fill);
				if !e.tab(false) || e.caret().path.is_empty() {
					break;
				}
			}
			assert!(e.node().is_ok_and(|n| n.is_some()), "{name}: {}", e.text());
		}
		let mut e = Editor::new();
		e.insert(palette()[4].row.clone());
		keys(&mut e, "x");
		assert_eq!(e.node(), Ok(Some(node("ℯ^x"))));
	}

	#[test]
	fn palette_follows_ti() {
		let p = palette();
		assert_eq!(p.len(), 25);
		let names: Vec<&str> = p.iter().map(|t| t.name).collect();
		assert_eq!(names[..3], ["fraction", "exponent", "square root"]);
		assert_eq!(names[11], "dd°mm'ss.ss''");
		assert_eq!(names[23..], ["limit", "subscript"]);
		// TI's copy of each template with a marker typed at the caret (2026-12-05); `Q` is the caret.
		for (i, want) in [
			(0, "((Q)/())"),
			// The editor brackets an exponent only when it needs to; TI copies `Ans^(Q)` and `ℯ^(Q)`.
			(1, "Ans^Q"),
			(2, "√(Q)"),
			(3, "root(,Q)"),
			(4, "\u{F03F}^Q"),
			(5, "log(,Q)"),
			(8, "system(Q,)"),
			(10, "abs(Q)"),
			(11, "Q°"),
			(12, "[[Q,][,]]"),
			(14, "[[Q][]]"),
			(16, "∑(,Q,,)"),
			(17, "∏(,Q,,)"),
			(18, "\u{F008}(,Q)"),
			(19, "\u{F008}(,Q,2)"),
			(21, "∫(,,Q,)"),
			(22, "∫(Q,)"),
			(23, "limit(,Q,)"),
			(24, "Q"),
		] {
			let mut e = Editor::new();
			e.insert_template(p[i].row.clone(), p[i].start);
			keys(&mut e, "Q");
			assert_eq!(e.text(), want, "{}", p[i].name);
		}
		// TI's copy drops trailing empty fields the editor keeps: the last piece's condition, an empty 1 × 2 row's
		// cells, the nth derivative's order, and copies `lim(` where the editor writes `limit(`.
		for (i, want) in [(6, "piecewise(Q,,,)"), (13, "[[Q,]]"), (20, "\u{F008}(,Q,)")] {
			let mut e = Editor::new();
			e.insert_template(p[i].row.clone(), p[i].start);
			keys(&mut e, "Q");
			assert_eq!(e.text(), want, "{}", p[i].name);
		}
		// Filled, TI copies `12°30'15.5''` and `a₁` (session U1, 2026-12-05).
		for (i, typing, want) in [
			(11, "12⇥30⇥15.5", "12°30'15.5''"),
			(11, "12⇥⇥10", "12°10''"),
			(24, "a⇥1", "a₁"),
		] {
			let mut e = Editor::new();
			e.insert_template(p[i].row.clone(), p[i].start);
			keys(&mut e, typing);
			assert_eq!(e.text(), want, "{}", p[i].name);
			assert!(e.node().is_ok_and(|n| n.is_some()), "{want} parses");
		}
		assert_eq!(
			p.iter().filter_map(|t| t.wizard).collect::<Vec<_>>(),
			[Wizard::Pieces, Wizard::Equations, Wizard::Matrix]
		);
		assert_eq!(Wizard::Pieces.row(3, 0), palette()[7].row);
		assert!(matches!(&Wizard::Equations.row(4, 0)[0], Elem::Tpl(t) if t.slots.len() == 4));
		assert_eq!(Wizard::Matrix.row(2, 3), matrix(2, 3));
		// On a line that is not empty the exponent takes the operand before it.
		let mut e = typed("2");
		e.insert_template(p[1].row.clone(), p[1].start);
		keys(&mut e, "3");
		assert_eq!(e.text(), "2^3");
	}

	#[test]
	fn nesting_stays_within_what_reads_back() {
		// Held keys once nested templates until walking the rows overflowed the stack.
		// (keys, whether the result is a whole expression: empty fields and bases are not)
		for (k, whole) in [
			("(", true),
			("^", false),
			("/", false),
			("1/→", false),
			("√", true),
			("1+x*(", true),
		] {
			let mut e = Editor::new();
			// Past the limit; more `1+x*` would only lengthen the innermost sum.
			for _ in 0..MAX_DEPTH + 5 {
				match k {
					"√" => e.insert(palette()[2].row.clone()),
					k => keys(&mut e, k),
				}
			}
			keys(&mut e, "1");
			assert!(depth(e.row()) <= MAX_DEPTH, "{k}: {}", depth(e.row()));
			let text = e.text();
			assert_eq!(e.node().is_ok_and(|n| n.is_some()), whole, "{k}: {text}");
			let _ = Editor::from_text(&text);
		}
		// A paste too deep for templates stays characters.
		let mut e = Editor::new();
		let roots = |n: usize| format!("{}2{}", "√(".repeat(n), ")".repeat(n));
		e.paste(&roots(MAX_DEPTH + 1));
		assert_eq!(depth(e.row()), 0);
		assert_eq!(
			Editor::from_text(&roots(MAX_DEPTH)).row().len(),
			1,
			"templates up to the limit"
		);
		e.paste("√(2)");
		assert_eq!(depth(e.row()), 1);
	}

	#[test]
	fn matrices_grow_rows_and_columns() {
		let mut e = Editor::new();
		e.insert(matrix(2, 2));
		keys(&mut e, "1");
		assert!(e.add_matrix_row());
		assert_eq!(e.caret().path, [(0, 2)]);
		assert!(e.add_matrix_column());
		match &e.row()[0] {
			Elem::Tpl(Tpl {
				kind: Kind::Matrix { cols },
				slots,
			}) => assert_eq!((*cols, slots.len()), (3, 9)),
			other => panic!("{other:?}"),
		}
		assert_eq!(e.caret().path, [(0, 4)]);
		// Down walks the rows.
		e.set_caret(Caret {
			path: vec![(0, 0)],
			pos: 1,
		});
		assert!(e.vertical(false));
		assert_eq!(e.caret().path, [(0, 3)]);
		let mut plain = typed("x");
		assert!(!plain.add_matrix_row() && !plain.add_matrix_column());
	}

	#[test]
	fn template_text_is_the_graphs_form() {
		// TI's own gg:expr for each pasted function (Graphs, 2026-12-05).
		for (typed, stored) in [
			("x^2", "x^(2)"),
			("1/(x-2)", "((1)/(x-2))"),
			("x^3-2*x", "x^(3)-2*x"),
			("√(x)", "√(x)"),
			("abs(x)-3", "abs(x)-3"),
			("2^(x)", "2^(x)"),
			("x/2+1", "((x)/(2))+1"),
			("x^2/4-5", "((x^(2))/(4))-5"),
		] {
			assert_eq!(Editor::from_text(typed).template_text(), stored, "{typed}");
			let node = crate::parse(typed).expect("parses");
			assert_eq!(Editor::from_node(&node).template_text(), stored, "{typed} as a node");
		}
	}
}
