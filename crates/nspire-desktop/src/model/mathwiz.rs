//! The Calculator's math wizards (ui-reference 12.17): what their fields put in the entry line. TI pastes the
//! command and leaves it there unevaluated; the widgets are `ui::mathwiz`.

use nspire_math::edit::{Caret, Editor, Elem, Kind, Row, Tpl, Wizard};

/// A TI error box: its title and its text.
pub type Refusal = (&'static str, String);

/// TI's error for a name that cannot be a variable (`2` typed as `Variable:`).
pub fn not_a_name(text: &str) -> Refusal {
	let message = format!(
		"{text} Argument must be a variable name.\n\nMake sure that the name:\n• does not begin with a digit\n• does not \
		 contain spaces or special characters\n• does not use underscore or period in invalid manner\n• does not \
		 exceed the length limitations"
	);
	("Input Error", message)
}

/// Solve a System of (Linear) Equations' variables as TI writes them after the system: `{x,y}`.
pub fn system_variables(text: &str) -> Result<String, Refusal> {
	let names: Vec<&str> = text.split(',').map(str::trim).filter(|n| !n.is_empty()).collect();
	if names.is_empty() {
		// ponytail: TI's title for this message is not seen yet.
		return Err((
			"Input Error",
			"Missing Variable Name\n\nProvide at least one variable name".to_owned(),
		));
	}
	if let Some(bad) = names.iter().find(|n| !nspire_doc::sym::valid_name(n)) {
		return Err(not_a_name(bad));
	}
	Ok(format!("{{{}}}", names.join(",")))
}

/// Put `solve(system(▮,▮),{x,y})` (`linSolve` with `linear`) at the editor's caret, the caret in the first
/// equation, as TI's wizard leaves the entry line.
pub fn insert_system(e: &mut Editor, n: usize, variables: &str, linear: bool) {
	let name = if linear { "linSolve" } else { "solve" };
	let mut inner = Wizard::Equations.row(n, 0);
	inner.push(Elem::Char(','));
	inner.extend(variables.chars().map(Elem::Char));
	let mut row: Row = name.chars().map(Elem::Char).collect();
	let call = row.len();
	let mut paren = Tpl::empty(Kind::Paren { closed: true }, 1);
	paren.slots[0] = inner;
	row.push(Elem::Tpl(paren));
	let start = e.selection().map_or(e.caret().pos, |(s, _)| s);
	let mut path = e.caret().path.clone();
	e.insert(row);
	path.extend([(start + call, 0), (0, 0)]);
	e.set_caret(Caret { path, pos: 0 });
}

/// TI's message for a coefficient that is not a number.
const NUMERIC: &str = "Input argument must be numeric\nOnly inputs containing numeric values are allowed.";

/// `n` in subscript digits (`₁₂`).
fn subscript(n: usize) -> String {
	n.to_string()
		.chars()
		.filter_map(|c| c.to_digit(10).and_then(|d| char::from_u32(0x2080 + d)))
		.collect()
}

/// `n` in superscript digits (`¹²`).
fn superscript(n: usize) -> String {
	n.to_string()
		.chars()
		.map(|c| match c {
			'1' => '¹',
			'2' => '²',
			'3' => '³',
			_ => c.to_digit(10).and_then(|d| char::from_u32(0x2070 + d)).unwrap_or(c),
		})
		.collect()
}

/// The line above the coefficients: `a₂x² + a₁x + a₀ = 0`, from degree 3 on `a₁₂x¹² + . . . + a₁x + a₀ = 0`.
pub fn roots_header(degree: usize) -> String {
	let top = match degree {
		0 | 1 => String::new(),
		2 => "a₂x² + ".to_owned(),
		n => format!("a{}x{} + . . . + ", subscript(n), superscript(n)),
	};
	format!("{top}a₁x + a₀ = 0")
}

/// The coefficient fields, highest power first: `a₂=`, `a₁=`, `a₀=`.
pub fn coefficient_labels(degree: usize) -> Vec<String> {
	(0..=degree).rev().map(|k| format!("a{}=", subscript(k))).collect()
}

/// A coefficient as a number, TI's `−` read as `-`.
fn number(text: &str) -> Option<f64> {
	text.trim().replace('\u{2212}', "-").parse().ok()
}

/// Roots of a Polynomial's OK: `polyRoots(x^2+3*x+2,x)` (`cPolyRoots` for complex roots) from the coefficients,
/// highest power first. TI checks from the top: an empty field (numbered from `a₀` as field 1), a field that is
/// not a number, a zero leading coefficient.
pub fn roots(coeffs: &[String], complex: bool) -> Result<String, Refusal> {
	let degree = coeffs.len().saturating_sub(1);
	for (i, c) in coeffs.iter().enumerate() {
		let k = degree - i;
		if c.trim().is_empty() {
			let message = format!("Required field is empty!\nField #{}:\n  a{}:", k + 1, subscript(k));
			return Err(("Input Error", message));
		}
		if number(c).is_none() {
			return Err(("Error", NUMERIC.to_owned()));
		}
	}
	if coeffs.first().and_then(|c| number(c)) == Some(0.0) {
		// ponytail: TI's title for this message is not seen yet.
		return Err((
			"Error",
			"Highest degree polynomial coefficient cannot be zero.".to_owned(),
		));
	}
	let mut poly = String::new();
	for (i, c) in coeffs.iter().enumerate() {
		let k = degree - i;
		let c = c.trim().replace('\u{2212}', "-");
		if number(&c) == Some(0.0) {
			continue;
		}
		let power = match k {
			0 => String::new(),
			1 => "x".to_owned(),
			_ => format!("x^{k}"),
		};
		let term = match c.as_str() {
			"1" if k > 0 => power,
			"-1" if k > 0 => format!("-{power}"),
			_ if k == 0 => c,
			_ => format!("{c}*{power}"),
		};
		if !poly.is_empty() && !term.starts_with('-') {
			poly.push('+');
		}
		poly.push_str(&term);
	}
	let f = if complex { "cPolyRoots" } else { "polyRoots" };
	Ok(format!("{f}({poly},x)"))
}

/// Derivative at a Point's OK: `d/dx(▮)|x=2` for TI's entry line, the caret going into the empty expression
/// (`order` 2 and up adds the order to the template). TI checks the fields in order.
pub fn derivative_at(variable: &str, value: &str, order: usize) -> Result<Row, Refusal> {
	let (variable, value) = (variable.trim(), value.trim());
	for (n, (label, text)) in [("Variable:", variable), ("Value:", value)].into_iter().enumerate() {
		if text.is_empty() {
			return Err((
				"Input Error",
				format!("Required field is empty!\nField #{}:\n  {label}", n + 1),
			));
		}
	}
	if !nspire_doc::sym::valid_name(variable) {
		return Err(not_a_name(variable));
	}
	let chars = |s: &str| -> Row { s.chars().map(Elem::Char).collect() };
	let mut d = Tpl::empty(
		Kind::Call(nspire_math::DERIVATIVE.to_owned()),
		if order > 1 { 3 } else { 2 },
	);
	d.slots[1] = chars(variable);
	if order > 1 {
		d.slots[2] = chars(&order.to_string());
	}
	let mut row = vec![Elem::Tpl(d)];
	// A leading minus is TI's negation sign.
	let value = value
		.strip_prefix('-')
		.map_or(value.to_owned(), |v| format!("\u{2212}{v}"));
	row.extend(chars(&format!("|{variable}={value}")));
	Ok(row)
}

/// Differential Equation Solver's OK: `deSolve(y'=2*y and y(0)=1,x,y)`, the conditions joined to the equation
/// with `and`, empty ones left out.
pub fn de_solve(equation: &str, independent: &str, dependent: &str, conditions: &[String]) -> Result<String, Refusal> {
	let fields = [
		("Equation", equation.trim()),
		("Independent Var", independent.trim()),
		("Dependent Var", dependent.trim()),
	];
	if let Some((n, (label, _))) = fields.iter().enumerate().find(|(_, (_, t))| t.is_empty()) {
		// ponytail: TI's strings give the parts (phoenix/mwiz 88-91); the box itself is not seen yet.
		return Err((
			"Input Error",
			format!("Required field is empty!\nField # {}:\n  {label}", n + 1),
		));
	}
	let mut eq = fields[0].1.to_owned();
	for c in conditions.iter().map(|c| c.trim()).filter(|c| !c.is_empty()) {
		eq = format!("{eq} and {c}");
	}
	Ok(format!("deSolve({eq},{},{})", fields[1].1, fields[2].1))
}

/// Functions & Programs ▸ Add New Line (TI, session s4): in an entry of several lines (`Func`…`EndFunc`), a new
/// line `:  ` after the caret's line, the caret on it. A one-line entry is left as it is (`false`).
pub fn add_new_line(e: &mut Editor) -> bool {
	let row = e.row();
	if !row.contains(&Elem::Char('\n')) {
		return false;
	}
	let caret = e.caret();
	let at = caret.path.first().map_or(caret.pos, |&(i, _)| i);
	let end = row
		.iter()
		.skip(at)
		.position(|x| *x == Elem::Char('\n'))
		.map_or(row.len(), |k| at + k);
	e.set_caret(Caret {
		path: Vec::new(),
		pos: end,
	});
	e.insert("\n:  ".chars().map(Elem::Char).collect());
	true
}

#[cfg(test)]
mod tests {
	use super::*;

	/// TI: `Func`, `a`, Add New Line, `b` copies as `Func⏎:  a⏎:  b⏎:EndFunc`; `1+2` takes no new line.
	#[test]
	fn add_new_line_as_ti() {
		let mut e = Editor::new();
		crate::model::calcmenu::apply(&mut e, "Func\n:  ▮\n:EndFunc");
		e.type_char('a');
		assert!(add_new_line(&mut e));
		e.type_char('b');
		assert_eq!(e.text(), "Func\n:  a\n:  b\n:EndFunc");
		let mut one = Editor::from_text("1+2");
		assert!(!add_new_line(&mut one));
		assert_eq!(one.text(), "1+2");
	}

	fn texts(v: &[&str]) -> Vec<String> {
		v.iter().map(|s| (*s).to_owned()).collect()
	}

	/// TI 6.3's dialog and entry line (`_study/calc-dialogs`, session e).
	#[test]
	fn roots_as_ti_fills_them() {
		assert_eq!(roots_header(2), "a₂x² + a₁x + a₀ = 0");
		assert_eq!(roots_header(12), "a₁₂x¹² + . . . + a₁x + a₀ = 0");
		assert_eq!(coefficient_labels(2), ["a₂=", "a₁=", "a₀="]);
		assert_eq!(
			roots(&texts(&["1", "3", "2"]), false).unwrap(),
			"polyRoots(x^2+3*x+2,x)"
		);
		let mut twelve = texts(&["1", "0", "1"]);
		twelve.resize(13, String::new());
		assert_eq!(
			roots(&twelve, true),
			Err(("Input Error", "Required field is empty!\nField #10:\n  a₉:".to_owned()))
		);
		assert_eq!(roots(&texts(&["x", "1"]), false), Err(("Error", NUMERIC.to_owned())));
	}

	/// TI's entry line after the wizard (`_study/calc-dialogs`, session e2): `solve(system(,),{x,y})`,
	/// `linSolve(system(,,),{x,y,z})`.
	#[test]
	fn systems_as_ti_inserts_them() {
		assert_eq!(system_variables(" x, y ").unwrap(), "{x,y}");
		assert!(system_variables(" , ").is_err());
		assert_eq!(
			system_variables("x,2").unwrap_err().1.lines().next(),
			Some("2 Argument must be a variable name.")
		);
		let mut e = Editor::new();
		insert_system(&mut e, 2, "{x,y}", false);
		e.type_char('x');
		assert_eq!(e.caret().path.len(), 2);
		let text = e.text();
		assert!(text.starts_with("solve(") && text.ends_with(",{x,y})"), "{text}");
		let mut l = Editor::new();
		insert_system(&mut l, 3, "{x,y,z}", true);
		assert!(l.text().starts_with("linSolve("), "{}", l.text());
	}

	/// TI's entry line after the wizard (`_study/calc-dialogs`, session e3): d/dx(▮)|x=2, copied as `(,x)|x=2`.
	#[test]
	fn derivative_at_as_ti_inserts_it() {
		let mut e = Editor::new();
		e.insert(derivative_at("x", "2", 1).unwrap());
		assert!(e.caret().path.len() == 1 && e.caret().pos == 0, "{:?}", e.caret());
		e.type_char('x');
		assert_eq!(e.text(), format!("{}(x,x)|x=2", nspire_math::DERIVATIVE));
		let mut second = Editor::new();
		second.insert(derivative_at("t", "-1", 2).unwrap());
		assert!(second.text().ends_with("|t=\u{2212}1"), "{}", second.text());
		assert_eq!(
			derivative_at("x", "", 1),
			Err((
				"Input Error",
				"Required field is empty!\nField #2:\n  Value:".to_owned()
			))
		);
		assert_eq!(
			derivative_at("2", "1", 1).unwrap_err().1.lines().next(),
			Some("2 Argument must be a variable name.")
		);
	}

	/// TI's entry line after the wizard (`_study/calc-dialogs`, session e4).
	#[test]
	fn de_solve_as_ti_pastes_it() {
		let cond = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
		assert_eq!(
			de_solve("y'=2*y", "x", "y", &cond(&["y(0)=1", ""])).unwrap(),
			"deSolve(y'=2*y and y(0)=1,x,y)"
		);
		assert_eq!(
			de_solve("y'=2*y", "x", "y", &cond(&["", ""])).unwrap(),
			"deSolve(y'=2*y,x,y)"
		);
		assert_eq!(
			de_solve("y'=2*y", "x", " ", &[]).unwrap_err().1,
			"Required field is empty!\nField # 3:\n  Dependent Var"
		);
	}
	#[test]
	fn roots_leave_out_zero_terms() {
		assert_eq!(roots(&texts(&["1", "0", "1"]), true).unwrap(), "cPolyRoots(x^2+1,x)");
		assert_eq!(
			roots(&texts(&["2", "−3", "1"]), false).unwrap(),
			"polyRoots(2*x^2-3*x+1,x)"
		);
		assert_eq!(
			roots(&texts(&["-1", "0", "1", "0"]), false).unwrap(),
			"polyRoots(-x^3+x,x)"
		);
		assert!(roots(&texts(&["0", "1"]), false).is_err());
	}
}
