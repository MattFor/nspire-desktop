//! The dots of scatter plots, sequences, discrete graphs and points, in TI's 13 styles.

use gtk::cairo::Context;

/// Draws a dot at pixel `at` in the style `adst`; `unit` is a pixel of the handheld, larger for a picked one.
pub(crate) fn dot(cr: &Context, style: u8, (x, y): (f64, f64), unit: f64) {
	let r = unit
		* match style {
			2 | 3 => 1.5,
			4 | 5 => 2.0,
			6 => 0.5,
			7 | 8 => 3.0,
			9 | 10 => 5.5,
			11 | 12 => 7.25,
			_ => 2.5,
		};
	let empty = matches!(style, 1 | 3 | 8 | 10 | 12);
	// An empty dot has the size of the full one, its line inside. The sizes are measured on TI's pages.
	let r = if empty { r - unit / 2.0 } else { r };
	let arm = |dx: f64, dy: f64| {
		cr.move_to(x - dx, y - dy);
		cr.line_to(x + dx, y + dy);
	};
	cr.new_path();
	match style {
		2 | 3 => cr.rectangle(x - r, y - r, 2.0 * r, 2.0 * r),
		4 => {
			arm(r, r);
			arm(r, -r);
		}
		5 => {
			arm(r, 0.0);
			arm(0.0, r);
		}
		_ => cr.arc(x, y, r, 0.0, std::f64::consts::TAU),
	}
	if empty || matches!(style, 4 | 5) {
		cr.set_line_width(unit);
		cr.set_dash(&[], 0.0);
		let _ = cr.stroke();
	} else {
		let _ = cr.fill();
	}
}

/// A dot of a discrete graph: a square of three pixels.
pub(super) fn square(cr: &Context, (x, y): (f64, f64), unit: f64) {
	cr.rectangle(x - 1.5 * unit, y - 1.5 * unit, 3.0 * unit, 3.0 * unit);
	let _ = cr.fill();
}

/// Lines from dot to dot.
pub(super) fn connect(cr: &Context, points: impl Iterator<Item = (f64, f64)>) {
	cr.new_path();
	for (x, y) in points {
		cr.line_to(x, y);
	}
	let _ = cr.stroke();
}
