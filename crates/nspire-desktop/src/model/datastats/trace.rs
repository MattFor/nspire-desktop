//! The cases behind each dot, bar and slice: what a click selects, and what Graph Trace visits.

use std::collections::BTreeSet;

use nspire_doc::apps::{DataStats, HistogramScale, PlotKind};

use super::{Column, Item, Scene, find, histogram, share, significant, summary, whole_of};

/// A part of the drawing that stands for cases, by its place in the scene's list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
	/// A point.
	Dot(usize),
	/// A bar.
	Bar(usize),
	/// A pie slice.
	Slice(usize),
	/// A case on a box plot.
	Spot(usize),
	/// A cross on a box plot, or (true) on a line.
	Cross(f64, f64, bool),
}

/// A place Graph Trace stops at.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
	/// What it marks.
	pub mark: Mark,
	/// Its label.
	pub label: String,
	/// The label's left middle or, for a card, its top left.
	pub at: (f64, f64),
	/// The label stands in a box, over the drawing (bar and pie charts).
	pub card: bool,
}

/// The cases (rows from 0) that each dot, bar and slice of a scene stands for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cases {
	/// One per dot; empty where the dots stand for no cases.
	pub dots: Vec<usize>,
	/// Per bar.
	pub bars: Vec<Vec<usize>>,
	/// Per slice.
	pub slices: Vec<Vec<usize>>,
	/// One per case on a box plot.
	pub spots: Vec<usize>,
}

/// The rows with a value in both lists, in list order.
pub(super) fn paired(xs: &Column, ys: &Column) -> Vec<usize> {
	let both = |p: (&Item, &Item)| matches!(p, (Item::Num(_), Item::Num(_)));
	(0..xs.items.len().min(ys.items.len()))
		.filter(|&i| both((&xs.items[i], &ys.items[i])))
		.collect()
}

/// The cases at pixel `(x, y)`: of the point within 6 px, the bar or the slice there.
pub fn cases_at(s: &Scene, x: f64, y: f64) -> Vec<usize> {
	let dots = s.dots.iter().zip(&s.cases.dots);
	let near = dots
		.chain(s.spots.iter().zip(&s.cases.spots))
		.map(|(d, &row)| (row, (d.0 - x).hypot(d.1 - y)))
		.filter(|d| d.1 <= s.radius.max(6.0))
		.min_by(|a, b| a.1.total_cmp(&b.1));
	if let Some((row, _)) = near {
		return vec![row];
	}
	let bar = s
		.rects
		.iter()
		.position(|&(x0, y0, w, h, _)| (x0..=x0 + w).contains(&x) && (y0..=y0 + h).contains(&y));
	if let Some(rows) = bar.and_then(|i| s.cases.bars.get(i)) {
		return rows.clone();
	}
	let slice = s.wedges.iter().position(|&(cx, cy, r, a0, a1, _)| {
		let a = (y - cy).atan2(x - cx).rem_euclid(std::f64::consts::TAU);
		(x - cx).hypot(y - cy) <= r && (a0..a1).contains(&a)
	});
	slice.and_then(|i| s.cases.slices.get(i)).cloned().unwrap_or_default()
}

/// The parts of the scene with selected cases, and the share of their cases that is selected.
pub fn lit(s: &Scene, selected: &BTreeSet<usize>) -> Vec<(Mark, f64)> {
	if selected.is_empty() {
		return Vec::new();
	}
	let share = |rows: &Vec<usize>| {
		let n = rows.iter().filter(|r| selected.contains(r)).count();
		(n > 0).then_some(n as f64 / rows.len() as f64)
	};
	let dots = s.cases.dots.iter().enumerate();
	let dots = dots
		.filter(|d| selected.contains(d.1))
		.map(|(i, _)| (Mark::Dot(i), 1.0));
	let bars = s.cases.bars.iter().enumerate();
	let bars = bars.filter_map(|(i, rows)| Some((Mark::Bar(i), share(rows)?)));
	let slices = s.cases.slices.iter().enumerate();
	let slices = slices.filter_map(|(i, rows)| Some((Mark::Slice(i), share(rows)?)));
	let spots = s.cases.spots.iter().enumerate();
	let spots = spots
		.filter(|d| selected.contains(d.1))
		.map(|(i, _)| (Mark::Spot(i), 1.0));
	dots.chain(bars).chain(slices).chain(spots).collect()
}

/// An end of a bin as Graph Trace writes it, with decimals for the axis's units per pixel (run 9: `2.000`).
fn edge(v: f64, per_pixel: f64) -> String {
	let decimals = (1.0 - per_pixel.log10().floor()).clamp(0.0, 12.0) as usize;
	format!("{v:.decimals$}").replace('-', "\u{2212}")
}

/// Where Graph Trace stops on a page, lowest first, and the stop it starts at.
pub fn stops(s: &Scene, columns: &[Column], page: &DataStats, unit: f64) -> (Vec<Stop>, usize) {
	let Some(kind) = page.kind() else {
		return (Vec::new(), 0);
	};
	let x = find(columns, page.x.as_deref());
	let y = find(columns, page.y.as_deref());
	let number = |c: Option<&Column>, row: usize| match c.and_then(|c| c.items.get(row)) {
		Some(Item::Num(v)) => Some(*v),
		_ => None,
	};
	// The bars of a Summary Plot are sums of this list, not cases.
	let sums = summary(columns, page);
	let mut out: Vec<Stop> = Vec::new();
	match kind {
		PlotKind::Scatter | PlotKind::XyLine | PlotKind::Dot | PlotKind::DotChart => {
			let mut order: Vec<(f64, usize)> = Vec::with_capacity(s.cases.dots.len());
			for (i, &row) in s.cases.dots.iter().enumerate() {
				// Categories have no value: their stacks are visited from the left, those of names on y from the top.
				let place = if x.is_some() { s.dots[i].0 } else { s.dots[i].1 };
				let v = number(x, row).or(number(y, row)).unwrap_or(place);
				order.push((v, i));
			}
			order.sort_by(|a, b| a.0.total_cmp(&b.0));
			for (v, i) in order {
				let (dot, row) = (s.dots[i], s.cases.dots[i]);
				let label = match (number(x, row), number(y, row)) {
					(Some(a), Some(b)) => format!("({}, {})", significant(a), significant(b)),
					(None, None) => x.or(y).and_then(|c| c.text(row)).unwrap_or_default(),
					_ => significant(v),
				};
				out.push(Stop {
					mark: Mark::Dot(i),
					label,
					at: (dot.0 + 24.0 * unit, dot.1 - 12.0 * unit),
					card: false,
				});
			}
		}
		PlotKind::Histogram => {
			let lying = page.lying();
			let scale = page.scale();
			let Some(Ok(bins)) = find(columns, page.binned()).map(|list| histogram::of_page(columns, page, list))
			else {
				return (out, 0);
			};
			let total = histogram::total(&bins);
			let per_pixel = s
				.frame
				.map_or(1.0, |[lo, hi, vlo, vhi, left, right, bottom]| match lying {
					true => (vhi - vlo) / (bottom / unit).max(1.0),
					false => (hi - lo) / ((right - left) / unit).max(1.0),
				});
			for (i, b) in bins.iter().filter(|b| b.cases != 0.0).enumerate() {
				let Some(&(x0, top, w, _, _)) = s.rects.get(i) else {
					break;
				};
				let range = format!("[{}, {})", edge(b.lo, per_pixel), edge(b.hi, per_pixel));
				let height = histogram::height(scale, b, total);
				let label = match (sums, scale) {
					(Some(list), _) => format!("{range} {} = {}", list.name, significant(b.cases)),
					(None, HistogramScale::Frequency) => {
						format!("{range} {} point{}", b.cases, if b.cases == 1.0 { "" } else { "s" })
					}
					(None, HistogramScale::Percent) => format!("{range} {}%", significant(height)),
					(None, HistogramScale::Density) => {
						format!("{range} {} area", significant(height * (b.hi - b.lo)))
					}
				};
				out.push(Stop {
					mark: Mark::Bar(i),
					label,
					at: (x0 + w / 2.0, (top - 26.0 * unit).max(8.0 * unit)),
					card: false,
				});
			}
		}
		PlotKind::Box => return (s.quartiles.clone(), 0),
		PlotKind::BarChart | PlotKind::PieChart => {
			let Some(x) = x.or(y) else {
				return (out, 0);
			};
			let by = find(columns, page.split.as_deref()).filter(|_| sums.is_none());
			let bars = kind == PlotKind::BarChart;
			let marks = if bars { &s.cases.bars } else { &s.cases.slices };
			let (names, counts) = x.tally(sums);
			for (i, rows) in marks.iter().enumerate() {
				let Some(&first) = rows.first() else {
					continue;
				};
				let name = x.text(first).unwrap_or_default();
				let of_name = names.binary_search(&name).map_or(0.0, |c| counts[c]);
				let all = if by.is_some() { of_name } else { whole_of(&counts) };
				let title = match by.and_then(|by| by.text(first)) {
					Some(part) => format!("{name} / {part}"),
					None => name,
				};
				let n = rows.len();
				let label = match sums {
					Some(_) => format!("{title}\n{} ({})", significant(of_name), share(of_name, all)),
					None => {
						let cases = if n == 1 { "case" } else { "cases" };
						format!("{title}\n{n} {cases} ({})", share(n as f64, all))
					}
				};
				let at = if bars {
					let (x0, top, w, _, _) = s.rects[i];
					(x0 + w + 2.0 * unit, top + 11.0 * unit)
				} else {
					let (cx, cy, r, a0, a1, _) = s.wedges[i];
					let a = (a0 + a1) / 2.0;
					(cx + 0.5 * r * a.cos(), cy + 0.5 * r * a.sin())
				};
				out.push(Stop {
					mark: if bars { Mark::Bar(i) } else { Mark::Slice(i) },
					label,
					at,
					card: true,
				});
			}
		}
		PlotKind::NormalProbability => {
			// The cross walks along the line. TI's first step is 1/58.5 of the window; its start is near the middle.
			const STEPS: usize = 58;
			let (Some([lo, hi, vlo, vhi, left, right, bottom]), Some(&(x0, y0, x1, y1))) = (s.frame, s.fits.first())
			else {
				return (out, 0);
			};
			for i in 0..=STEPS {
				let t = i as f64 / STEPS as f64;
				let (px, py) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
				if !(0.0..=bottom).contains(&py) {
					continue;
				}
				let a = lo + (px - left) / (right - left) * (hi - lo);
				let b = vlo + (bottom - py) / bottom * (vhi - vlo);
				out.push(Stop {
					mark: Mark::Cross(px, py, true),
					label: format!("({}, {})", significant(a), significant(b)),
					at: (px + 4.0 * unit, py + 14.0 * unit),
					card: false,
				});
			}
			let middle = out.len() / 2;
			return (out, middle);
		}
		PlotKind::Case => {}
	}
	(out, 0)
}
