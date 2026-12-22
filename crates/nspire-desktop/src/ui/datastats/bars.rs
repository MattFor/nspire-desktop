//! Plot Properties of a histogram and a box plot, and the normal curve.

use nspire_doc::apps::{DataStatsEdit, HistogramScale, Plot, PlotKind};

use super::super::dialogs;
use super::dialog::{Field, ask};
use super::{DataStatsView, model};

impl DataStatsView {
	/// The page's plot when it is a histogram, with its values.
	fn histogram(&self) -> Option<(Plot, Vec<f64>)> {
		let s = self.state.borrow();
		let page = s.page.as_ref().filter(|p| p.kind() == Some(PlotKind::Histogram))?;
		Some((page.plots.first()?.clone(), model::values(&s.columns, page.binned()?)))
	}

	/// Histogram Scale ▸ Frequency, Percent, Density: the axis runs to the highest bar again, and the normal curve
	/// follows.
	pub(super) fn set_scale(&self, scale: HistogramScale) {
		let other = |p: &Plot| p.scale != scale && p.summary.is_none();
		let Some((plot, values)) = self.histogram().filter(|(p, _)| other(p)) else {
			return;
		};
		let counts = {
			let s = self.state.borrow();
			s.page.clone().and_then(|mut page| {
				page.plots.first_mut()?.scale = scale;
				let spec = model::page_spec(&s.columns, &page)?;
				if page.lying() { spec.x_range } else { spec.y_range }
			})
		};
		let Some([_, top]) = counts else {
			return;
		};
		let mut edits = vec![DataStatsEdit::Scale(scale, top)];
		if let (Some(_), Some([width, ..])) = (&plot.normal_pdf, plot.bins) {
			let pdf = model::histogram::normal(&values, width, scale).map(|(pdf, _)| pdf);
			edits.push(DataStatsEdit::NormalPdf(pdf));
		}
		self.step("Histogram Scale", edits);
	}

	/// Bin Settings ▸ Variable Bin Width: TI's dialog (strings 158 and 223) names the list of boundaries. The window
	/// stays (run 9).
	pub(super) fn bin_list(&self) {
		let (Some(parent), Some((plot, _))) = (self.dialog_parent(), self.histogram()) else {
			return;
		};
		let lists: Vec<String> = self.state.borrow().columns.iter().map(|c| c.name.clone()).collect();
		let now = plot.bin_list.unwrap_or_default();
		let rows = vec![Field::Choice("List of Bin Boundaries:", lists, now)];
		let view = self.clone();
		ask(&parent, "Variable Bin Width Settings", rows, move |v| {
			let list = v.into_iter().next().unwrap_or_default();
			// A list that does not fit is taken: the plot then says why.
			let first = model::values(&view.state.borrow().columns, &list)
				.first()
				.copied()
				.unwrap_or(0.0);
			view.step("Bin Settings", vec![DataStatsEdit::BinList(list, first)]);
			Ok(())
		});
	}

	/// Whether the problem has a list of numbers, whose sums bars can show.
	pub(super) fn has_numbers(&self) -> bool {
		self.state.borrow().columns.iter().any(model::Column::is_numeric)
	}

	/// Add X (or Y) Variable with Summary List: TI's box starts with the first list of strings and the first of
	/// numbers **[TI]**.
	pub(super) fn ask_summary(&self, horizontal: bool) {
		let Some(parent) = self.dialog_parent() else { return };
		let (lists, names, sums) = {
			let s = self.state.borrow();
			let first = |numeric: bool| s.columns.iter().find(|c| c.is_numeric() == numeric);
			let Some(sums) = first(true) else { return };
			let names = first(false).unwrap_or(sums).name.clone();
			let lists: Vec<String> = s.columns.iter().map(|c| c.name.clone()).collect();
			(lists, names, sums.name.clone())
		};
		let list = if horizontal { "X List" } else { "Y List" };
		let rows = vec![
			Field::Choice(list, lists.clone(), names),
			Field::Choice("Summary List", lists, sums),
		];
		let view = self.clone();
		ask(&parent, "Summary Plot", rows, move |v| {
			let on = v.first().map(String::as_str);
			let on = if horizontal { [on, None] } else { [None, on] };
			let edit = v
				.get(1)
				.and_then(|list| model::summary_plot(&view.state.borrow().columns, on, list, PlotKind::Case));
			let edit = edit.ok_or("The summary list must be a list of numbers.")?;
			view.step("Add Summary List", vec![edit]);
			Ok(())
		});
	}

	/// Extend Box Plot Whiskers, or Show Box Plot Outliers.
	pub(super) fn whiskers(&self) {
		let extended = {
			let s = self.state.borrow();
			let page = s.page.as_ref().filter(|p| p.kind() == Some(PlotKind::Box));
			page.and_then(|p| p.plots.first()).map(|p| p.extended)
		};
		if let Some(extended) = extended {
			let label = if extended {
				"Show Box Plot Outliers"
			} else {
				"Extend Box Plot Whiskers"
			};
			self.step(label, vec![DataStatsEdit::ExtendWhiskers(!extended)]);
		}
	}

	/// Analyze ▸ Show Normal PDF, or Hide Normal PDF. The new curve is selected, as TI's.
	pub(super) fn normal_pdf(&self) {
		let Some((plot, values)) = self.histogram() else {
			return;
		};
		if plot.normal_pdf.is_some() {
			self.step("Hide Normal PDF", vec![DataStatsEdit::NormalPdf(None)]);
			return;
		}
		let width = plot.bins.map_or(1.0, |b| b[0]);
		match model::histogram::normal(&values, width, plot.scale) {
			Some((pdf, _)) => {
				if self.step("Show Normal PDF", vec![DataStatsEdit::NormalPdf(Some(pdf))]) {
					self.select(Some(model::Selected::NormalPdf));
				}
			}
			None => {
				if let Some(w) = self.dialog_parent() {
					dialogs::show_error(&w, "Normal PDF cannot be computed".into());
				}
			}
		}
	}
}

/// Draws the dots of a page. Many dots are copies of one drawing for each symbol and colour, on whole pixels: a list
/// of 2500 values stays quick to drag.
pub(super) fn dots(cr: &gtk::cairo::Context, s: &model::Scene, fg: &gtk::gdk::RGBA) {
	const DRAWN: usize = 200;
	let one = |cr: &gtk::cairo::Context, number: usize, x: f64, y: f64, rgb: u32| {
		symbol(cr, number, (x, y, s.radius), rgb);
		gtk::gdk::prelude::GdkCairoContextExt::set_source_color(cr, fg);
		let _ = cr.stroke();
	};
	let half = (1.3 * s.radius).ceil() + 2.0;
	let side = 2.0 * half;
	let mut copies = std::collections::HashMap::new();
	for (i, &(x, y, rgb)) in s.dots.iter().enumerate() {
		let number = s.shapes.get(i).map_or(0, |n| n % 4);
		if s.dots.len() <= DRAWN {
			one(cr, number, x, y, rgb);
			continue;
		}
		let copy = copies.entry((number, rgb)).or_insert_with(|| {
			let content = gtk::cairo::Content::ColorAlpha;
			let surface = cr.target().create_similar(content, side as i32, side as i32).ok()?;
			let to = gtk::cairo::Context::new(&surface).ok()?;
			to.set_line_width(1.0);
			one(&to, number, half, half, rgb);
			Some(surface)
		});
		let (left, top) = ((x - half).round(), (y - half).round());
		match copy {
			Some(surface) if cr.set_source_surface(&*surface, left, top).is_ok() => {
				cr.rectangle(left, top, side, side);
				let _ = cr.fill();
			}
			_ => one(cr, number, x, y, rgb),
		}
	}
}

/// Fills a symbol of a dot chart and leaves its outline as the path.
pub(super) fn symbol(cr: &gtk::cairo::Context, number: usize, at: (f64, f64, f64), rgb: u32) {
	shape(cr, number, at);
	let [red, green, blue] = [16, 8, 0].map(|shift| f64::from((rgb >> shift) & 0xFF) / 255.0);
	cr.set_source_rgb(red, green, blue);
	let _ = cr.fill_preserve();
}

/// Makes a symbol the path: TI's circle, square, triangle, diamond, and again.
pub(super) fn shape(cr: &gtk::cairo::Context, shape: usize, (x, y, r): (f64, f64, f64)) {
	cr.new_path();
	match shape % 4 {
		1 => cr.rectangle(x - r, y - r, 2.0 * r, 2.0 * r),
		2 => {
			cr.move_to(x, y - 1.2 * r);
			cr.line_to(x + 1.2 * r, y + r);
			cr.line_to(x - 1.2 * r, y + r);
			cr.close_path();
		}
		3 => {
			cr.move_to(x, y - 1.3 * r);
			cr.line_to(x + 1.3 * r, y);
			cr.line_to(x, y + 1.3 * r);
			cr.line_to(x - 1.3 * r, y);
			cr.close_path();
		}
		_ => cr.arc(x, y, r, 0.0, std::f64::consts::TAU),
	}
}
