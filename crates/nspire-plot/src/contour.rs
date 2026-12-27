//! Relations in x and y: the zero line of `lhs − rhs` on a grid of samples (marching squares).

use std::collections::{HashMap, VecDeque};

/// A place in pixels.
type Point = (f64, f64);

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
	/// The zero line as segments in pixels. A cell with a value that is not finite draws nothing. Where lines meet, `f`
	/// is asked for its value at pixels between the samples.
	pub fn contour(&self, f: impl Fn(f64, f64) -> f64) -> Vec<[Point; 2]> {
		let rows = self.values.len().checked_div(self.cols).unwrap_or(0);
		let far = [self.cols, rows].map(|n| n.saturating_sub(1) as f64 * self.cell);
		let mut out = Vec::new();
		trace(
			self.values,
			self.cols,
			[(0.0, 0.0), (far[0], far[1])],
			&f,
			FINER,
			&mut out,
		);
		out
	}
}

/// How often a cell where lines meet is divided, and into how many parts each way.
const FINER: usize = 2;
const PARTS: usize = 3;

/// The zero line through samples in rows of `cols` on the rectangle `from` to `to`; a cell where lines meet is
/// divided `finer` times.
fn trace(
	values: &[f64],
	cols: usize,
	[from, to]: [Point; 2],
	f: &dyn Fn(f64, f64) -> f64,
	finer: usize,
	out: &mut Vec<[Point; 2]>,
) {
	let rows = values.len().checked_div(cols).unwrap_or(0);
	if rows < 2 || cols < 2 {
		return;
	}
	let along = |a: f64, b: f64, i: usize, n: usize| if i == n { b } else { a + (b - a) * i as f64 / n as f64 };
	let place = |col: usize, row: usize| (along(from.0, to.0, col, cols - 1), along(from.1, to.1, row, rows - 1));
	let (mut meeting, mut saddles) = (Vec::new(), 0);
	let mut under = meetings(values, cols, 0);
	for row in 0..rows - 1 {
		let over = std::mem::replace(&mut under, meetings(values, cols, row + 1));
		let [up, down] = [row, row + 1].map(|r| &values[r * cols..(r + 1) * cols]);
		for col in 0..cols - 1 {
			let close = over[col] || over[col + 1] || under[col] || under[col + 1];
			// Corners from the top left, along the top first.
			let v = [up[col], up[col + 1], down[col + 1], down[col]];
			let below = v.map(|v| v < 0.0);
			if !close && below == [below[0]; 4] || v.iter().any(|v| !v.is_finite()) {
				continue;
			}
			let (p, q) = (place(col, row), place(col + 1, row + 1));
			let p = [p, (q.0, p.1), q, (p.0, q.1)];
			let saddle = below[0] == below[2] && below[1] == below[3] && below[0] != below[1];
			saddles += usize::from(saddle);
			if finer > 0 && (close || saddle || v.iter().filter(|v| **v == 0.0).count() == 3) {
				meeting.push((v, p));
			} else {
				lines(v, p, out);
			}
		}
	}
	// Lines closer than the samples everywhere: smaller cells take long and show no more.
	let everywhere = finer == FINER && (meeting.len() > values.len() / 4 || saddles > values.len() / 20);
	for (v, p) in meeting {
		if everywhere {
			lines(v, p, out);
			continue;
		}
		let part = |i: usize| {
			let (col, row) = (i % (PARTS + 1), i / (PARTS + 1));
			match (col, row) {
				(0, 0) => v[0],
				(PARTS, 0) => v[1],
				(PARTS, PARTS) => v[2],
				(0, PARTS) => v[3],
				_ => f(along(p[0].0, p[2].0, col, PARTS), along(p[0].1, p[2].1, row, PARTS)),
			}
		};
		let parts: [f64; (PARTS + 1) * (PARTS + 1)] = std::array::from_fn(part);
		let start = out.len();
		trace(&parts, PARTS + 1, [p[0], p[2]], f, finer - 1, out);
		// The cell beside this one has a crossing where its corners put it.
		let (mut ends, mut same) = (0, true);
		for i in 0..4 {
			let on = |q: &&mut Point| if i % 2 == 0 { q.1 == p[i].1 } else { q.0 == p[i].0 };
			let mut there = out[start..].iter_mut().flatten().filter(on);
			match (there.next(), there.next(), crossing(v, p, i)) {
				(None, ..) => {}
				(Some(q), None, Some(to)) => {
					*q = to;
					ends += 1;
				}
				_ => same = false,
			}
		}
		// One straight line after all.
		if same && ends == 2 {
			let end = out.len();
			lines(v, p, out);
			let coarse = out[end];
			let near = (p[2].0 - p[0].0) / 5.0;
			if out[start..end].iter().flatten().all(|at| away(*at, coarse) < near) {
				out.truncate(start);
				out.push(coarse);
			} else {
				out.truncate(end);
			}
		}
	}
}

/// For each sample of `row` whether two zero lines lie closer beside it than the samples: by the parabola through it
/// and its neighbours in the row, or in the column.
fn meetings(values: &[f64], cols: usize, row: usize) -> Vec<bool> {
	let meet = |a: f64, b: f64, c: f64| {
		let (slope, bend) = ((c - a) / 2.0, a - 2.0 * b + c);
		// The square of half the distance of the zeros, times the square of `bend`.
		let apart = slope * slope - 2.0 * b * bend;
		let most = bend * bend;
		(bend != 0.0) & (slope.abs() <= bend.abs()) & (apart >= -0.05 * most) & (apart <= 0.25 * most)
	};
	let line = |r: usize| values.get(r * cols..(r + 1) * cols);
	let mut out = vec![false; cols];
	let Some(here) = line(row) else { return out };
	for (o, v) in out.iter_mut().skip(1).zip(here.windows(3)) {
		*o = meet(v[0], v[1], v[2]);
	}
	if let (Some(over), Some(under)) = (row.checked_sub(1).and_then(line), line(row + 1)) {
		for (o, ((a, b), c)) in out.iter_mut().zip(over.iter().zip(here).zip(under)) {
			*o |= meet(*a, *b, *c);
		}
	}
	out
}

/// How far `at` is from a segment.
fn away(at: Point, [a, b]: [Point; 2]) -> f64 {
	let (dx, dy) = (b.0 - a.0, b.1 - a.1);
	let t = ((at.0 - a.0) * dx + (at.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-12);
	let t = t.clamp(0.0, 1.0);
	(a.0 + t * dx - at.0).hypot(a.1 + t * dy - at.1)
}

/// Where the zero line goes over edge `i` of a cell with the values `v` at its corners `p`.
fn crossing(v: [f64; 4], p: [Point; 4], i: usize) -> Option<Point> {
	let j = (i + 1) % 4;
	let (a, b) = (v[i], v[j]);
	let t = a / (a - b);
	((a < 0.0) != (b < 0.0)).then(|| (p[i].0 + t * (p[j].0 - p[i].0), p[i].1 + t * (p[j].1 - p[i].1)))
}

/// The zero line in a cell with the values `v` at its corners `p`.
fn lines(v: [f64; 4], p: [Point; 4], out: &mut Vec<[Point; 2]>) {
	let hits: [Option<Point>; 4] = std::array::from_fn(|i| crossing(v, p, i));
	if let [Some(a), Some(b), Some(d), Some(e)] = hits {
		// A saddle: the centre's sign says which pair of opposite corners joins; the other two are cut off.
		let centre = v.iter().sum::<f64>() / 4.0;
		out.extend(if (centre < 0.0) == (v[0] < 0.0) {
			[[a, b], [d, e]]
		} else {
			[[e, a], [b, d]]
		});
		return;
	}
	let mut hits = hits.into_iter().flatten();
	// Through a corner, a line has no length in the cells beside it.
	if let (Some(a), Some(b)) = (hits.next(), hits.next())
		&& (b.0 - a.0).hypot(b.1 - a.1) > 1e-6
	{
		out.push([a, b]);
	}
}

/// Segments joined at their common ends into lines, so a dash goes along the line; straight on where lines cross.
pub fn chains(segments: &[[Point; 2]]) -> Vec<Vec<Point>> {
	// Two cells work a common point out in a different order.
	let key = |(x, y): Point| ((x * 1e6).round() as i64, (y * 1e6).round() as i64);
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
			let (mut before, mut end) = if front { (b, a) } else { (a, b) };
			let other = |j: usize, end: Point| {
				let [p, q] = segments[j];
				if key(p) == key(end) { q } else { p }
			};
			loop {
				let way = (end.0 - before.0, end.1 - before.1);
				let straight = |j: &usize| {
					let to = other(*j, end);
					let on = (to.0 - end.0, to.1 - end.1);
					(way.0 * on.0 + way.1 * on.1) / on.0.hypot(on.1).max(1e-9)
				};
				let free = at.get(&key(end)).into_iter().flatten().copied().filter(|j| !used[*j]);
				let Some(next) = free.max_by(|i, j| straight(i).total_cmp(&straight(j))) else {
					break;
				};
				used[next] = true;
				(before, end) = (end, other(next, end));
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

/// A place on a line and the way ahead there, of length 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
	/// The point.
	pub at: Point,
	/// The way ahead.
	pub way: Point,
}

fn way([a, b]: [Point; 2]) -> Point {
	let long = (b.0 - a.0).hypot(b.1 - a.1).max(1e-9);
	((b.0 - a.0) / long, (b.1 - a.1) / long)
}

impl Place {
	/// The line, its segment and the point on it nearest this place; where lines cross, those that go its way.
	fn on<'a>(&self, lines: &'a [Vec<Point>]) -> Option<(&'a [Point], usize, Point)> {
		let foot = |s: &[Point]| {
			let (a, w) = (s[0], way([s[0], s[1]]));
			let long = (s[1].0 - a.0).hypot(s[1].1 - a.1);
			let t = ((self.at.0 - a.0) * w.0 + (self.at.1 - a.1) * w.1).clamp(0.0, long);
			let p = (a.0 + t * w.0, a.1 + t * w.1);
			let aside = 1.0 - (w.0 * self.way.0 + w.1 * self.way.1).abs();
			((p.0 - self.at.0).hypot(p.1 - self.at.1) + aside, p)
		};
		let all = lines
			.iter()
			.flat_map(|l| l.windows(2).enumerate().map(move |(k, s)| (l.as_slice(), k, foot(s))));
		all.min_by(|a, b| a.2.0.total_cmp(&b.2.0))
			.map(|(l, k, (_, p))| (l, k, p))
	}

	/// The place on `lines`, in pixels, nearest `at`: ahead is counter-clockwise on a closed line, else to the right.
	pub fn nearest(lines: &[Vec<Point>], at: Point) -> Option<Place> {
		let (line, k, at) = Place { at, way: (0.0, 0.0) }.on(lines)?;
		let ahead = way([line[k], line[k + 1]]);
		let round = line.windows(2).map(|s| s[0].0 * s[1].1 - s[1].0 * s[0].1).sum::<f64>();
		let back = if closed(line) { round > 0.0 } else { ahead.0 < 0.0 };
		let way = if back { (-ahead.0, -ahead.1) } else { ahead };
		Some(Place { at, way })
	}

	/// The place `step` pixels ahead on its line in `lines`, or back; past an end it goes straight on.
	pub fn along(self, lines: &[Vec<Point>], step: f64) -> Option<Place> {
		let (line, mut k, mut at) = self.on(lines)?;
		let last = line.len() - 2;
		let segment = |k: usize| way([line[k], line[k + 1]]);
		let with = segment(k).0 * self.way.0 + segment(k).1 * self.way.1 >= 0.0;
		let up = with == (step >= 0.0);
		let mut left = step.abs();
		// A closed line shorter than the step ends it.
		for _ in 0..2 * line.len() {
			let to = line[if up { k + 1 } else { k }];
			let long = (to.0 - at.0).hypot(to.1 - at.1);
			let end = !closed(line) && k == if up { last } else { 0 };
			if left <= long || end {
				let w = segment(k);
				let by = if up { left } else { -left };
				at = (at.0 + by * w.0, at.1 + by * w.1);
				break;
			}
			left -= long;
			at = to;
			k = match (up, k) {
				(true, k) if k == last => 0,
				(true, k) => k + 1,
				(false, 0) => last,
				(false, k) => k - 1,
			};
		}
		let w = segment(k);
		let way = if with { w } else { (-w.0, -w.1) };
		Some(Place { at, way })
	}
}

fn closed(line: &[Point]) -> bool {
	matches!(line, [a, .., b] if (a.0 - b.0).hypot(a.1 - b.1) < 1e-6)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_place_goes_along_its_line() {
		// A square of 10 pixels, clockwise on the screen, and a line that crosses its right side.
		let square = vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0, 0.0)];
		let lines = [square, vec![(20.0, 5.0), (5.0, 5.0)]];
		let start = Place::nearest(&lines, (4.0, -3.0)).unwrap();
		assert_eq!((start.at, start.way), ((4.0, 0.0), (-1.0, 0.0)), "counter-clockwise");
		let place = |p: Place, step: f64| p.along(&lines, step).unwrap();
		assert_eq!(place(start, 5.0).at, (0.0, 1.0));
		assert_eq!(place(place(start, 5.0), -5.0), start);
		assert_eq!(place(start, 40.0), start, "all the way round");
		assert_eq!(place(start, -9.0).at, (10.0, 3.0));
		// Over the crossing on the line it is on.
		assert_eq!(place(place(start, -11.0), -2.0).at, (10.0, 7.0));
		let open = Place::nearest(&lines, (12.0, 5.5)).unwrap();
		assert_eq!((open.at, open.way), ((12.0, 5.0), (1.0, 0.0)), "to the right");
		assert_eq!(place(place(open, -2.0), -2.0).at, (8.0, 5.0));
		assert_eq!(place(open, 11.0).at, (23.0, 5.0), "past the end");
		assert_eq!(Place::nearest(&[], (0.0, 0.0)), None);
	}

	#[test]
	fn a_circle_is_traced_on_its_radius() {
		// x² + y² − 9 sampled every 0.25 around the origin, one unit = 4 px, centre at pixel (24, 24).
		let (cols, cell) = (49, 1.0);
		let f = |px: f64, py: f64| (px / 4.0 - 6.0).powi(2) + (py / 4.0 - 6.0).powi(2) - 9.0;
		let values: Vec<f64> = (0..cols * cols)
			.map(|i| f((i % cols) as f64, (i / cols) as f64))
			.collect();
		let segments = Grid {
			values: &values,
			cols,
			cell,
		}
		.contour(f);
		assert!(segments.len() > 40, "{}", segments.len());
		let lines = chains(&segments);
		assert_eq!(lines.len(), 1, "one closed line");
		assert_eq!(lines[0].len(), segments.len() + 1);
		for (px, py) in segments.iter().flatten() {
			let r = ((px - 24.0).powi(2) + (py - 24.0).powi(2)).sqrt() / 4.0;
			assert!((r - 3.0).abs() < 0.05, "radius {r}");
		}
	}

	/// Lines that cross, at slopes and places that lie anyhow on the grid: each goes on across the other without a gap.
	#[test]
	fn lines_that_cross_go_on() {
		let (cols, cell) = (41, 2.0);
		for (i, slope) in [0.0, 0.3, 0.7, 1.0, 1.4, 3.0].into_iter().enumerate() {
			for turn in [0.45, 0.9, std::f64::consts::FRAC_PI_2] {
				let (x0, y0) = (40.0 + 0.37 * i as f64, 40.0 + 0.61 * i as f64);
				let across = |angle: f64, x: f64, y: f64| (y - y0) * angle.cos() - (x - x0) * angle.sin();
				let angle = f64::atan(slope);
				let f = |x, y| across(angle, x, y) * across(angle + turn, x, y);
				let values: Vec<f64> = (0..cols * cols)
					.map(|i| f((i % cols) as f64 * cell, (i / cols) as f64 * cell))
					.collect();
				let grid = Grid {
					values: &values,
					cols,
					cell,
				};
				let segments = grid.contour(f);
				// Every place on both lines has a segment beside it.
				for angle in [angle, angle + turn] {
					for s in -60..=60 {
						let (x, y) = (
							x0 + angle.cos() * f64::from(s) / 2.0,
							y0 + angle.sin() * f64::from(s) / 2.0,
						);
						let beside = segments.iter().any(|s| away((x, y), *s) < 0.75);
						assert!(beside, "slope {slope}, turn {turn}: a gap at {s}");
					}
				}
			}
		}
	}

	#[test]
	fn a_chain_goes_straight_on_at_a_crossing() {
		let o = (5.0, 5.0);
		let segments = [[(0.0, 5.0), o], [o, (5.0, 9.0)], [o, (9.0, 5.0)], [(5.0, 0.0), o]];
		let lines = chains(&segments);
		assert_eq!(
			lines,
			[vec![(0.0, 5.0), o, (9.0, 5.0)], vec![(5.0, 0.0), o, (5.0, 9.0)]]
		);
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
			.contour(|_, _| 0.0)
			.is_empty()
		);
		assert!(
			Grid {
				values: &[],
				cols: 0,
				cell: 1.0
			}
			.contour(|_, _| 0.0)
			.is_empty()
		);
	}
}
