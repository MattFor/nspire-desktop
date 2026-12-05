//! The Calculator's math wizards (ui-reference 12.17): what their fields put in the entry line. TI pastes the
//! command and leaves it there unevaluated; the widgets are `ui::mathwiz`.

/// A TI error box: its title and its text.
pub type Refusal = (&'static str, String);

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

#[cfg(test)]
mod tests {
	use super::*;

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
