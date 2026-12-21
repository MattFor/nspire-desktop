//! Relations in x and y: the zero line of `lhs − rhs` on a grid of samples (marching squares).

use std::collections::{HashMap, VecDeque};

/// A grid of samples `cell` pixels apart: `values[row * cols + col]` is the value at pixel
/// `(col * cell, row * cell)`.
pub struct Grid<'a> {
	/// The samples, row by row.
	pub values: &'a [f64],
	/// Samples in a row.
	pub cols: usize,
	/// Pixels between two samples.
	pub cell: f64,
}

impl Grid<'_> {
	fn at(&self, col: usize, row: usize) -> f64 {
		self.values[row * self.cols + col]
	}

	fn rows(&self) -> usize {
		self.values.len().checked_div(self.cols).unwrap_or(0)
	}

	/// The zero line as segments in pixels. A cell with a value that is not finite draws nothing.
	pub fn contour(&self) -> Vec<[(f64, f64); 2]> {
		let mut out = Vec::new();
		let c = self.cell;
		for row in 0..self.rows().saturating_sub(1) {
			for col in 0..self.cols.saturating_sub(1) {
				// Corners counter-clockwise from the top left, with their pixel positions.
				let corners = [(col, row), (col + 1, row), (col + 1, row + 1), (col, row + 1)];
				let v = corners.map(|(x, y)| self.at(x, y));
				if v.iter().any(|v| !v.is_finite()) {
					continue;
				}
				let p = corners.map(|(x, y)| (x as f64 * c, y as f64 * c));
				// The crossing on each edge whose ends differ in sign.
				let mut hits = Vec::with_capacity(4);
				for i in 0..4 {
					let j = (i + 1) % 4;
					let (a, b) = (v[i], v[j]);
					if (a < 0.0) != (b < 0.0) {
						let t = a / (a - b);
						hits.push((p[i].0 + t * (p[j].0 - p[i].0), p[i].1 + t * (p[j].1 - p[i].1)));
					}
				}
				match hits[..] {
					[a, b] => out.push([a, b]),
					// A saddle: the centre's sign says which pair of opposite corners joins; the other two are cut off.
					[a, b, d, e] => {
						let centre = v.iter().sum::<f64>() / 4.0;
						if (centre < 0.0) == (v[0] < 0.0) {
							out.push([a, b]);
							out.push([d, e]);
						} else {
							out.push([e, a]);
							out.push([b, d]);
						}
					}
					_ => {}
				}
			}
		}
		out
	}
}

/// Segments joined at their common ends into lines, so a dash goes along the line.
pub fn chains(segments: &[[(f64, f64); 2]]) -> Vec<Vec<(f64, f64)>> {
	// Two cells work a common point out in a different order.
	let key = |(x, y): (f64, f64)| ((x * 1e6).round() as i64, (y * 1e6).round() as i64);
	let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
	for (i, s) in segments.iter().enumerate() {
		for p in s {
			at.entry(key(*p)).or_default().push(i);
		}
	}
	let mut used = vec![false; segments.len()];
	let mut lines = Vec::new();
	for i in 0..segments.len() {
		if std::mem::replace(&mut used[i], true) {
			continue;
		}
		let [a, b] = segments[i];
		let mut line = VecDeque::from([a, b]);
		for front in [false, true] {
			let mut end = if front { a } else { b };
			while let Some(&next) = at.get(&key(end)).and_then(|l| l.iter().find(|j| !used[**j])) {
				used[next] = true;
				let [p, q] = segments[next];
				end = if key(p) == key(end) { q } else { p };
				if front {
					line.push_front(end);
				} else {
					line.push_back(end);
				}
			}
		}
		lines.push(line.into());
	}
	lines
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_circle_is_traced_on_its_radius() {
		// x² + y² − 9 sampled every 0.25 around the origin, one unit = 4 px, centre at pixel (24, 24).
		let (cols, cell) = (49, 1.0);
		let values: Vec<f64> = (0..cols * cols)
			.map(|i| {
				let (x, y) = ((i % cols) as f64 / 4.0 - 6.0, (i / cols) as f64 / 4.0 - 6.0);
				x * x + y * y - 9.0
			})
			.collect();
		let segments = Grid {
			values: &values,
			cols,
			cell,
		}
		.contour();
		assert!(segments.len() > 40, "{}", segments.len());
		let lines = chains(&segments);
		assert_eq!(lines.len(), 1, "one closed line");
		assert_eq!(lines[0].len(), segments.len() + 1);
		for (px, py) in segments.iter().flatten() {
			let r = ((px - 24.0).powi(2) + (py - 24.0).powi(2)).sqrt() / 4.0;
			assert!((r - 3.0).abs() < 0.05, "radius {r}");
		}
	}

	#[test]
	fn values_without_a_number_draw_nothing() {
		let values = [f64::NAN, -1.0, 1.0, 1.0];
		assert!(
			Grid {
				values: &values,
				cols: 2,
				cell: 1.0
			}
			.contour()
			.is_empty()
		);
		assert!(
			Grid {
				values: &[],
				cols: 0,
				cell: 1.0
			}
			.contour()
			.is_empty()
		);
	}
}
