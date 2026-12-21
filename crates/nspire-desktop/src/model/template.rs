//! Graph Entry/Edit ▸ Equation Templates: a relation with fields for its coefficients.

use nspire_math::MathNode;
use nspire_math::eval::{NoEnvironment, compile};
use nspire_math::format::AngleMode;

/// Per template its command, its equation, `{h}` a coefficient's field, and TI's name for it.
pub const TEMPLATES: [(&str, &str, &str); 13] = [
	("template-line-slope", "y={m}*x+{b}", "lin_expr1"),
	("template-line-vertical", "x={c}", "lin_expr2"),
	("template-line-standard", "{a}*x+{b}*y={c}", "lin_expr3"),
	("template-parabola-vertex-y", "y={a}*(x-{h})^2+{k}", "par_vtx_x"),
	("template-parabola-standard-y", "y={a}*x^2+{b}*x+{c}", "par_std_x"),
	("template-parabola-vertex-x", "x={a}*(y-{k})^2+{h}", "par_vtx_y"),
	("template-parabola-standard-x", "x={a}*y^2+{b}*y+{c}", "par_std_y"),
	("template-circle-center", "(x-{h})^2+(y-{k})^2={r}^2", "cir_center"),
	(
		"template-circle-standard",
		"{a}*x^2+{a}*y^2+{b}*x+{c}*y+{d}=0",
		"cir_std",
	),
	("template-ellipse", "(x-{h})^2/{a}^2+(y-{k})^2/{b}^2=1", "ellip_center"),
	("template-hyperbola-x", "(x-{h})^2/{a}^2-(y-{k})^2/{b}^2=1", "hyp_e_w"),
	("template-hyperbola-y", "(y-{k})^2/{a}^2-(x-{h})^2/{b}^2=1", "hyp_n_s"),
	("template-conic", "{a}*x^2+{b}*x*y+{c}*y^2+{d}*x+{e}*y+{f}=0", "con_gen"),
];

/// The equation of a menu command.
pub fn equation(command: &str) -> Option<&'static str> {
	TEMPLATES.iter().find(|t| t.0 == command).map(|t| t.1)
}

/// A piece of an equation's row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece<'a> {
	/// Fixed text.
	Text(&'a str),
	/// The field of a coefficient.
	Field(&'a str),
}

/// `equation` in pieces, left to right.
pub fn pieces(equation: &str) -> Vec<Piece<'_>> {
	equation
		.split('{')
		.enumerate()
		.flat_map(|(i, part)| match part.split_once('}') {
			Some((name, text)) if i > 0 => [Some(Piece::Field(name)), Some(Piece::Text(text))],
			_ => [Some(Piece::Text(part)), None],
		})
		.flatten()
		.filter(|p| *p != Piece::Text(""))
		.collect()
}

/// Fixed text as it is shown: `·` and raised digits, as TI draws the equation.
pub fn shown(text: &str) -> String {
	text.replace("^2", "²").replace('*', "·").replace('-', "−")
}

/// The relation with `value(name)` typed in each field, or TI's message for what it refuses.
pub fn relation<'v>(equation: &str, value: impl Fn(&str) -> &'v str) -> Result<MathNode, &'static str> {
	let mut text = String::new();
	for (i, piece) in pieces(equation).into_iter().enumerate() {
		match piece {
			Piece::Text(t) => text += t,
			Piece::Field(name) => {
				let typed = value(name).trim();
				if typed.is_empty() {
					return Err("Required field is empty!");
				}
				let number = number(typed).ok_or("Coefficients must evaluate to numeric values")?;
				if number == 0.0 && i > 0 && text.ends_with('/') {
					return Err("Denominator cannot be zero");
				}
				text += &format!("({typed})");
			}
		}
	}
	nspire_math::parse(&text).map_err(|_| "Invalid Input")
}

/// TI's name for `equation` with `value(name)` of its coefficients in order: `ellip_center(1,4,0,2)`.
pub fn form<'v>(equation: &str, value: impl Fn(&str) -> &'v str) -> String {
	let mut seen: Vec<&str> = Vec::new();
	for piece in pieces(equation) {
		if let Piece::Field(name) = piece
			&& !seen.contains(&name)
		{
			seen.push(name);
		}
	}
	let plain = |v: &str| v.chars().all(|c| c.is_ascii_digit() || c == '.');
	let shown = |v: &str| {
		if plain(v) {
			v.to_owned()
		} else {
			format!("({})", v.replace('-', "\u{2212}"))
		}
	};
	let values: Vec<String> = seen.iter().map(|n| shown(value(n).trim())).collect();
	let name = TEMPLATES.iter().find(|t| t.1 == equation).map_or("", |t| t.2);
	format!("{name}({})", values.join(","))
}

fn number(text: &str) -> Option<f64> {
	let node = nspire_math::parse(text).ok()?;
	let f = compile(&node, "", &NoEnvironment, AngleMode::Radian).ok()?;
	Some(f.eval(0.0)).filter(|v| v.is_finite())
}

/// The equation a relation made by a template has, with what each field holds.
pub fn filled(typed: &str) -> Option<(&'static str, Vec<(&'static str, &str)>)> {
	TEMPLATES
		.iter()
		.find_map(|&(_, equation, _)| Some((equation, values(equation, typed)?)))
}

fn values<'t>(equation: &'static str, typed: &'t str) -> Option<Vec<(&'static str, &'t str)>> {
	let mut rest = typed;
	let mut field = None;
	let mut found: Vec<(&str, &str)> = Vec::new();
	for piece in pieces(equation).into_iter().map(Some).chain([None]) {
		let text = match piece {
			Some(Piece::Field(name)) => {
				field = Some(name);
				continue;
			}
			Some(Piece::Text(t)) => t,
			None => "",
		};
		let at = match field {
			Some(_) if text.is_empty() => rest.len(),
			Some(_) => rest.find(text)?,
			None => rest.starts_with(text).then_some(0)?,
		};
		if let Some(name) = field.take() {
			let value = &rest[..at];
			number(value)?;
			match found.iter().find(|f| f.0 == name) {
				Some(f) if f.1 != value => return None,
				Some(_) => {}
				None => found.push((name, value)),
			}
		}
		rest = &rest[at + text.len()..];
	}
	rest.is_empty().then_some(found)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn typed(command: &str, values: &[(&str, &'static str)]) -> Result<String, &'static str> {
		let value = |name: &str| values.iter().find(|v| v.0 == name).map_or("", |v| v.1);
		relation(equation(command).expect("a template"), value).map(|n| nspire_math::to_linear(&n))
	}

	#[test]
	fn templates_become_relations_of_their_fields() {
		assert_eq!(
			pieces("y={m}*x+{b}"),
			[
				Piece::Text("y="),
				Piece::Field("m"),
				Piece::Text("*x+"),
				Piece::Field("b")
			]
		);
		assert_eq!(
			typed("template-line-slope", &[("m", "1/2"), ("b", "3")]).as_deref(),
			Ok("y=1/2*x+3")
		);
		let ellipse = [("h", "1"), ("a", "4"), ("k", "0"), ("b", "2")];
		assert_eq!(
			typed("template-ellipse", &ellipse).as_deref(),
			Ok("(x-1)^2/4^2+(y-0)^2/2^2=1")
		);
		let flat = [("h", "1"), ("a", "0"), ("k", "4"), ("b", "2")];
		assert_eq!(typed("template-ellipse", &flat), Err("Denominator cannot be zero"));
		assert_eq!(typed("template-line-vertical", &[]), Err("Required field is empty!"));
		let unknown = Err("Coefficients must evaluate to numeric values");
		assert_eq!(typed("template-line-vertical", &[("c", "q")]), unknown);
		assert_eq!(typed("template-line-vertical", &[("c", "1/0")]), unknown);
		for (_, equation, _) in TEMPLATES {
			for value in ["2", "-1/2"] {
				let made = relation(equation, |_| value).expect(equation);
				assert!(nspire_doc::apps::is_relation(&made, &[]), "{equation}");
				let typed = nspire_math::to_linear(&made);
				let (found, fields) = filled(&typed).expect(&typed);
				assert_eq!(found, equation, "{typed}");
				let again = relation(found, |n| fields.iter().find(|f| f.0 == n).map_or("", |f| f.1));
				assert_eq!(again.as_ref(), Ok(&made), "{typed}");
			}
		}
		assert_eq!(filled("x^2+y^2=9"), None);
		// As TI 6.3 saved them.
		let at = |values: &'static [(&str, &str)]| move |n: &str| values.iter().find(|v| v.0 == n).map_or("", |v| v.1);
		let circle = equation("template-circle-center").expect("a template");
		let values = at(&[("h", "-5"), ("k", "3"), ("r", "2")]);
		assert_eq!(form(circle, values), "cir_center((\u{2212}5),3,2)");
		let ellipse = equation("template-ellipse").expect("a template");
		let values = at(&[("h", "11"), ("a", "4"), ("k", "0"), ("b", "2")]);
		assert_eq!(form(ellipse, values), "ellip_center(11,4,0,2)");
	}
}
