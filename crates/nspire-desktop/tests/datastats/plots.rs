//! GUI cases for the items of the Data & Statistics menu, each on a page of its own document.

use gtk::prelude::*;
use nspire_desktop::ui::datastats::DataStatsView;
use nspire_desktop::ui::editor::DocTab;
use nspire_doc::apps::{App, DataStats, Plot, ResidualTarget};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Edit, PaneId};

use super::menu_labels;
use crate::{Ctx, check, focus_main};

/// The cases of this file, run in this order by one app.
pub const TESTS: &[(&str, crate::Test)] = &[
	("editor_datastats_window", editor_datastats_window),
	("editor_datastats_residual_plot", editor_datastats_residual_plot),
];

const PAGE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// A new document whose only page plots `x` (and `y`) of its lists.
struct Page<'c> {
	c: &'c Ctx<'c>,
	t: DocTab,
	open: usize,
}

impl<'c> Page<'c> {
	fn new(c: &'c Ctx<'c>, lists: &[(&str, &str)], x: Option<&str>, y: Option<&str>) -> Result<Page<'c>, String> {
		let open = c.w.document_titles().len();
		let t = c.w.new_document();
		focus_main(c)?;
		c.wait("Press menu page", || c.w.action_enabled("insert-datastats"))?;
		for (name, value) in lists {
			t.apply(Edit::SetVariable {
				problem: 0,
				variable: Variable::new(name, VarKind::List, value),
			});
		}
		c.h.xdotool(&["key", "5"])?;
		c.wait("Data & Statistics", || t.datastats_view().is_some())?;
		let p = Page { c, t, open };
		for (horizontal, name) in [(true, x), (false, y)] {
			if let Some(name) = name {
				p.view()?.set_variable(horizontal, Some(name.into()));
				c.wait(name, || {
					p.page()
						.is_ok_and(|d| if horizontal { d.x } else { d.y }.as_deref() == Some(name))
				})?;
			}
		}
		Ok(p)
	}

	/// The view: undo builds it again, so it is asked for each time.
	fn view(&self) -> Result<DataStatsView, String> {
		self.t
			.datastats_view()
			.ok_or_else(|| "no Data & Statistics view".into())
	}

	fn page(&self) -> Result<DataStats, String> {
		match self.t.doc.borrow().pane(PAGE).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => Ok(d),
			other => Err(format!("{other:?}")),
		}
	}

	fn plot(&self) -> Plot {
		self.page()
			.ok()
			.and_then(|d| d.plots.into_iter().next())
			.unwrap_or_default()
	}

	fn menu(&self, command: &str) -> Result<(), String> {
		gtk::prelude::WidgetExt::activate_action(&self.c.w.win, "win.datastats-menu", Some(&command.to_variant()))
			.map_err(|e| e.to_string())
	}

	/// The menu shows an item of this label.
	fn has_item(&self, label: &str) -> Result<(), String> {
		let labels = menu_labels(&self.t.tools_menu().ok_or("tools")?);
		check(labels.iter().any(|l| l == label), || format!("{label}: {labels:?}"))
	}

	/// Fills the named entries of the open dialog `title` and presses OK.
	fn answer(&self, title: &str, values: &[(&str, &str)]) -> Result<(), String> {
		let (dlg, _) = self.c.h.dialog(title, 10)?;
		for (name, value) in values {
			crate::find_named(dlg.upcast_ref(), name)
				.and_then(|w| w.downcast::<gtk::Entry>().ok())
				.ok_or_else(|| format!("no {name}"))?
				.set_text(value);
		}
		crate::common::find_button(dlg.upcast_ref(), "OK")
			.ok_or("OK")?
			.emit_clicked();
		Ok(())
	}

	/// The page's window: horizontal, then vertical range.
	fn window(&self) -> [Option<[f64; 2]>; 2] {
		self.page().map_or([None, None], |d| [d.range(true), d.range(false)])
	}

	/// Presses the left button at `from` on the page and lets it go at `to` (view pixels).
	fn drag(&self, from: (f64, f64), to: (f64, f64)) -> Result<(), String> {
		let v = self.view()?;
		let at = |p: (f64, f64)| -> Result<[String; 2], String> {
			let p = v
				.area
				.compute_point(&self.c.w.win, &gtk::graphene::Point::new(p.0 as f32, p.1 as f32))
				.ok_or("area position")?;
			Ok([p.x().round().to_string(), p.y().round().to_string()])
		};
		let ([x0, y0], [x1, y1]) = (at(from)?, at(to)?);
		self.c.h.xdotool(&["mousemove", &x0, &y0])?;
		self.c.h.pump(150);
		self.c.h.xdotool(&["mousedown", "1"])?;
		self.c.h.pump(100);
		if from != to {
			self.c.h.xdotool(&["mousemove", &x1, &y1])?;
			self.c.h.pump(150);
		}
		self.c.h.xdotool(&["mouseup", "1"])?;
		self.c.h.pump(200);
		Ok(())
	}

	fn close(self) -> Result<(), String> {
		self.c.w.activate("close-document");
		self.c.h.answer("Save Document", "No")?;
		self.c.wait("closed", || self.c.w.document_titles().len() == self.open)
	}
}

/// Analyze ▸ Residuals ▸ Show Residual Plot on a fit (run 7): a point per case under the scatter plot; the plot moves to
/// a line added after it and back when the line goes (run 6); Hide takes it off.
pub fn editor_datastats_residual_plot(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,2,3,3,3,4,5,10}"), ("b1", "{2,4,4,6,8,9,12,13,15}")];
	let p = Page::new(c, &lists, Some("a1"), Some("b1"))?;
	p.has_item("Show Residual Plot")?;
	// Nothing selected: the item does nothing.
	p.menu("residual-plot")?;
	check(p.plot().residual.is_none(), || "a residual plot of nothing".into())?;
	p.menu("regression-0")?;
	c.wait("fit", || p.view().is_ok_and(|v| v.fit_label().is_some()))?;
	p.menu("residual-plot")?;
	let fit = ResidualTarget::Fit(nspire_doc::apps::Regression::LinearMx);
	c.wait("residual plot", || p.plot().residual.as_ref() == Some(&fit))?;
	c.wait("nine residuals", || {
		p.view().is_ok_and(|v| v.residual_points().len() == 9)
	})?;
	p.has_item("Hide Residual Plot")?;
	c.h.shot("datastats-residual-plot.png")?;
	// The case 4, 12 lies above the line, 10, 15 under it.
	let v = p.view()?;
	let (points, dots) = (v.residual_points(), v.dots());
	let lowest = dots.iter().map(|d| d.1).fold(0.0, f64::max);
	check(points.iter().all(|r| r.1 > lowest) && points[6].1 < points[8].1, || {
		format!("{points:?} {dots:?}")
	})?;
	p.menu("movable-line")?;
	c.wait("residuals of the line", || {
		p.plot().residual == Some(ResidualTarget::Line("m1".into()))
	})?;
	p.menu("remove")?;
	c.wait("back to the fit", || p.plot().residual.as_ref() == Some(&fit))?;
	p.menu("residual-plot")?;
	c.wait("hidden", || p.plot().residual.is_none())?;
	c.wait("no residuals", || {
		p.view().is_ok_and(|v| v.residual_points().is_empty())
	})?;
	c.w.activate("undo");
	c.wait("undo shows it", || p.plot().residual.is_some())?;
	p.close()
}

/// Window / Zoom: Window Settings... sets the window its dialog shows, refuses a minimum above its maximum, and the page
/// draws that window. Zoom - In and Zoom - Out wait for a click, whose value stays in its place, or a box; Zoom - Data
/// shows all data again.
pub fn editor_datastats_window(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,2,3,3,3,4,5,10}"), ("b1", "{2,4,4,6,8,9,12,13,15}")];
	let p = Page::new(c, &lists, Some("a1"), Some("b1"))?;
	let all = [Some([0.1, 10.9]), Some([0.7, 16.3])];
	let is = |want: [Option<[f64; 2]>; 2]| {
		let near = |a: Option<[f64; 2]>, b: Option<[f64; 2]>| {
			a.zip(b)
				.is_some_and(|(a, b)| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9)
		};
		let now = p.window();
		near(now[0], want[0]) && near(now[1], want[1])
	};
	c.wait("all data", || is(all))?;
	let before = p.view()?.dots();
	p.menu("window-settings")?;
	p.answer("Window Settings", &[("xmin", "6"), ("xmax", "5")])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Minimums must be smaller"), || said.clone())?;
	let ends = [("xmin", "0"), ("xmax", "5"), ("ymin", "0"), ("ymax", "10")];
	p.answer("Window Settings", &ends)?;
	c.wait("window", || is([Some([0.0, 5.0]), Some([0.0, 10.0])]))?;
	c.wait("points moved", || p.view().is_ok_and(|v| v.dots() != before))?;
	c.h.shot("datastats-window.png")?;
	// The case 3, 6 stays where it is; the next click zooms again.
	let at = |i: usize| p.view().map(|v| (v.dots()[i].0, v.dots()[i].1));
	let case = at(3)?;
	p.menu("zoom-in")?;
	p.drag(case, case)?;
	let near = |want: [f64; 4]| {
		let now = p.window();
		let now = [now[0], now[1]].into_iter().flatten().flatten();
		now.zip(want).all(|(a, b)| (a - b).abs() < 0.05)
	};
	c.wait("zoomed in", || near([1.5, 4.0, 3.0, 8.0]))
		.map_err(|e| format!("{e}: {:?}", p.window()))?;
	p.drag(case, case)?;
	c.wait("zoomed in twice", || near([2.25, 3.5, 4.5, 7.0]))
		.map_err(|e| format!("{e}: {:?}", p.window()))?;
	let there = at(3)?;
	check((there.0 - case.0).abs() < 1.5 && (there.1 - case.1).abs() < 1.5, || {
		format!("{there:?} {case:?}")
	})?;
	// Escape ends it: the click after it picks a point.
	c.h.xdotool(&["key", "Escape"])?;
	c.h.pump(150);
	p.drag(case, case)?;
	check(near([2.25, 3.5, 4.5, 7.0]), || format!("{:?}", p.window()))?;
	p.menu("zoom-out")?;
	p.drag(case, case)?;
	p.drag(case, case)?;
	c.wait("zoomed out twice", || near([0.0, 5.0, 0.0, 10.0]))
		.map_err(|e| format!("{e}: {:?}", p.window()))?;
	// A box from the case 2, 4 to 3, 9.
	let (a, b) = (at(1)?, at(5)?);
	p.menu("zoom-in")?;
	p.drag(a, b)?;
	c.wait("zoomed to the box", || near([2.0, 3.0, 4.0, 9.0]))
		.map_err(|e| format!("{e}: {:?}", p.window()))?;
	c.w.activate("undo");
	c.wait("undo a zoom", || near([0.0, 5.0, 0.0, 10.0]))?;
	p.menu("zoom-data")?;
	c.wait("all data again", || is(all))?;
	// As TI: a list that changes leaves the window alone, and Zoom - Data shows its new values.
	let last = at(8)?;
	p.t.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("a1", VarKind::List, "{1,2,2,3,3,3,4,5,30}"),
	});
	c.wait("the case moved out", || at(8) != Ok(last))?;
	check(is(all), || format!("{:?}", p.window()))?;
	p.menu("zoom-data")?;
	c.wait("the new values", || near([-1.9, 32.9, 0.7, 16.3]))
		.map_err(|e| format!("{e}: {:?}", p.window()))?;
	for _ in 0..3 {
		c.w.activate("undo");
	}
	c.wait("undo", || near([0.0, 5.0, 0.0, 10.0]))?;
	p.close()?;
	// An axis of counts starts at 0: the dialog does not ask for it.
	let p = Page::new(c, &lists[..1], Some("a1"), None)?;
	p.menu("histogram")?;
	c.wait("histogram", || p.window() == [Some([0.5, 12.5]), Some([0.0, 3.45])])
		.map_err(|e| format!("{e}: {:?}", p.window()))?;
	p.menu("window-settings")?;
	let (dlg, _) = c.h.dialog("Window Settings", 10)?;
	check(crate::find_named(dlg.upcast_ref(), "ymin").is_none(), || {
		"YMin of counts".into()
	})?;
	p.answer("Window Settings", &[("xmax", "14"), ("ymax", "6")])?;
	c.wait("new window", || p.window() == [Some([0.5, 14.0]), Some([0.0, 6.0])])?;
	p.close()
}
