//! GUI cases for the items of the Data & Statistics menu, each on a page of its own document.

use gtk::prelude::*;
use nspire_desktop::ui::datastats::DataStatsView;
use nspire_desktop::ui::editor::DocTab;
use nspire_doc::apps::{App, Cell, DataStats, ListsEdit, Plot, PlotKind, ResidualTarget};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Edit, PaneId};

use super::{menu_items, menu_labels};
use crate::{Ctx, check, focus_main};

/// The cases of this file, run in this order by one app.
pub const TESTS: &[(&str, crate::Test)] = &[
	("editor_datastats_window", editor_datastats_window),
	("editor_datastats_residual_plot", editor_datastats_residual_plot),
	("editor_datastats_narrow", editor_datastats_narrow),
	("editor_datastats_histogram", editor_datastats_histogram),
	("editor_datastats_categories", editor_datastats_categories),
	("editor_datastats_select", editor_datastats_select),
	("editor_datastats_text", editor_datastats_text),
	("editor_datastats_shade", editor_datastats_shade),
	("editor_datastats_curves", editor_datastats_curves),
	("editor_datastats_cell_formulas", editor_datastats_cell_formulas),
	("editor_datastats_settings", editor_datastats_settings),
	("editor_datastats_context_menu", editor_datastats_context_menu),
	("editor_datastats_names_on_y", editor_datastats_names_on_y),
	("editor_datastats_image", editor_datastats_image),
	("editor_datastats_colour", editor_datastats_colour),
	("editor_datastats_caption", editor_datastats_caption),
	("editor_datastats_vertical_line", editor_datastats_vertical_line),
	("editor_datastats_vertical_list", editor_datastats_vertical_list),
	("editor_datastats_many_labels", editor_datastats_many_labels),
	("editor_datastats_tools", editor_datastats_tools),
	("editor_datastats_summary_list", editor_datastats_summary_list),
	("editor_datastats_lying_histogram", editor_datastats_lying_histogram),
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
			let w = crate::find_named(dlg.upcast_ref(), name).ok_or_else(|| format!("no {name}"))?;
			if let Some(e) = w.downcast_ref::<gtk::Entry>() {
				e.set_text(value);
				continue;
			}
			let list = w.downcast::<gtk::DropDown>().map_err(|_| format!("{name}: no value"))?;
			let names = list.model().and_downcast::<gtk::StringList>().ok_or("names")?;
			let at = (0..names.n_items()).find(|&i| names.string(i).is_some_and(|s| s == *value));
			list.set_selected(at.ok_or_else(|| format!("no {value}"))?);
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

	/// The items of the menu that can be used.
	fn on(&self) -> Vec<String> {
		let items = self.t.tools_menu().map(|m| menu_items(&m)).unwrap_or_default();
		items.into_iter().filter(|i| i.1).map(|i| i.0).collect()
	}

	/// The open menu of a right click.
	fn context(&self) -> Option<gtk::Widget> {
		let v = self.view().ok()?;
		crate::frame::find_type(&v.area.parent()?, "GtkPopoverMenu").filter(gtk::Widget::is_visible)
	}

	/// Presses the left button at `from` on the page and lets it go at `to` (view pixels).
	fn drag(&self, from: (f64, f64), to: (f64, f64)) -> Result<(), String> {
		self.press("1", from, to)
	}

	/// A place of the drawing on the screen.
	fn on_screen(&self, p: (f64, f64)) -> Result<[String; 2], String> {
		let p = self
			.view()?
			.area
			.compute_point(&self.c.w.win, &gtk::graphene::Point::new(p.0 as f32, p.1 as f32))
			.ok_or("area position")?;
		Ok([p.x().round().to_string(), p.y().round().to_string()])
	}

	fn press(&self, button: &str, from: (f64, f64), to: (f64, f64)) -> Result<(), String> {
		let ([x0, y0], [x1, y1]) = (self.on_screen(from)?, self.on_screen(to)?);
		self.c.h.xdotool(&["mousemove", &x0, &y0])?;
		self.c.h.pump(150);
		self.c.h.xdotool(&["mousedown", button])?;
		self.c.h.pump(100);
		if from != to {
			self.c.h.xdotool(&["mousemove", &x1, &y1])?;
			self.c.h.pump(150);
		}
		self.c.h.xdotool(&["mouseup", button])?;
		self.c.h.pump(200);
		Ok(())
	}

	/// Chooses `label` in the open menu of a right click.
	fn choose(&self, label: &str) -> Result<(), String> {
		let item = || {
			let l = crate::find_label(&self.context()?, label)?;
			l.ancestor(gtk::glib::Type::from_name("GtkModelButton")?)
		};
		self.c.wait(label, || item().is_some())?;
		check(item().is_some_and(|i| i.activate()), || {
			format!("{label} does not activate")
		})
	}

	fn close(self) -> Result<(), String> {
		self.c.w.activate("close-document");
		self.c.h.answer("Save Document", "No")?;
		self.c.wait("closed", || self.c.w.document_titles().len() == self.open)
	}
}

/// In a narrow pane the names of the vertical axes stand beside the numbers.
fn editor_datastats_narrow(c: &Ctx) -> Result<(), String> {
	let lists = [("hours", "{1,2,3,4,5,6,7,8}"), ("score", "{52,55,61,64,70,71,78,83}")];
	let p = Page::new(c, &lists, Some("hours"), Some("score"))?;
	p.menu("regression-0")?;
	c.wait("fit", || p.view().is_ok_and(|v| v.fit_label().is_some()))?;
	p.menu("residual-plot")?;
	c.wait("residuals", || p.view().is_ok_and(|v| v.residual_points().len() == 8))?;
	p.t.apply(Edit::SetLayout {
		page: PAGE.page_id(),
		layout: nspire_doc::Layout::LEFT_RIGHT,
	});
	c.h.pump(300);
	p.t.set_active(0);
	c.wait("the plot", || p.view().is_ok())?;
	c.h.pump(300);
	c.h.shot("datastats-narrow.png")?;
	let v = p.view()?;
	let texts = texts_of(v.root.upcast_ref(), v.root.upcast_ref());
	let (names, numbers): (Vec<_>, Vec<_>) = texts
		.into_iter()
		.filter(|t| t.1.x() < 60.0 && t.1.y() > 0.0)
		.partition(|t| t.0 == "Residual" || t.0 == "score");
	let over = |n: &(String, gtk::graphene::Rect)| numbers.iter().find(|t| n.1.intersection(&t.1).is_some());
	let hit = names.iter().find_map(|n| Some((n, over(n)?)));
	check(names.len() == 2 && numbers.len() > 4 && hit.is_none(), || {
		format!("{hit:?} of {names:?} {numbers:?}")
	})?;
	p.t.content.add_css_class("paper");
	c.h.pump(300);
	c.h.shot("datastats-paper.png")?;
	p.t.content.remove_css_class("paper");
	p.close()
}

/// The shown labels under `w` and where they stand in `root`.
fn texts_of(w: &gtk::Widget, root: &gtk::Widget) -> Vec<(String, gtk::graphene::Rect)> {
	let mut out = Vec::new();
	if let Some(l) = w.downcast_ref::<gtk::Label>().filter(|l| l.is_mapped()) {
		out.extend(l.compute_bounds(root).map(|b| (l.text().to_string(), b)));
	}
	let mut child = w.first_child();
	while let Some(x) = child {
		out.extend(texts_of(&x, root));
		child = x.next_sibling();
	}
	out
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
	// The labels need a decimal now, so the plot begins further right, as TI's does.
	let there = at(3)?;
	check(
		(5.0..20.0).contains(&(there.0 - case.0)) && (there.1 - case.1).abs() < 1.5,
		|| format!("{there:?} {case:?}"),
	)?;
	// Escape ends it: the click after it picks a point.
	c.h.xdotool(&["key", "Escape"])?;
	c.h.pump(150);
	p.drag(case, case)?;
	check(near([2.25, 3.5, 4.5, 7.0]), || format!("{:?}", p.window()))?;
	p.menu("zoom-out")?;
	p.drag(there, there)?;
	c.wait("zoomed out", || near([1.5, 4.0, 3.0, 8.0]))
		.map_err(|e| format!("{e}: {:?}", p.window()))?;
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

/// Histogram Properties, Show Normal PDF and the box plot's whiskers, on the data of TI's pages.
pub fn editor_datastats_histogram(c: &Ctx) -> Result<(), String> {
	let lists = [
		("a1", "{1,2,2,3,3,3,4,5,10}"),
		("bb", "{0,2,3,6,12}"),
		("down", "{0,6,3,12}"),
	];
	let p = Page::new(c, &lists, Some("a1"), None)?;
	p.has_item("Extend Box Plot Whiskers")?;
	p.menu("histogram")?;
	c.wait("histogram", || p.window() == [Some([0.5, 12.5]), Some([0.0, 3.45])])?;
	let top = |want: f64| p.window()[1].is_some_and(|y| (y[1] - want).abs() < 1e-3);
	p.menu("normal-pdf")?;
	c.wait("normal PDF", || p.plot().normal_pdf.is_some())?;
	p.has_item("Hide Normal PDF")?;
	c.h.shot("datastats-normal-pdf.png")?;
	p.menu("scale-1")?;
	c.wait("percent", || top(38.3333))?;
	let label = || p.plot().normal_pdf.unwrap_or_default();
	check(label() == "100*normPdf(x,3.66667,2.64575)", label)?;
	c.h.shot("datastats-percent.png")?;
	p.menu("scale-2")?;
	c.wait("density", || top(0.383333))?;
	check(label() == "normPdf(x,3.66667,2.64575)", label)?;
	// One undo step takes the scale and the curve's label back.
	c.w.activate("undo");
	c.wait("undo", || top(38.3333) && label().starts_with("100*"))?;
	p.menu("scale-0")?;
	c.wait("frequency", || top(3.45))?;
	// The boundaries take the curve off and leave the window; Zoom - Data then fits it.
	p.menu("bin-list")?;
	p.answer("Variable Bin Width Settings", &[("list of bin boundaries", "bb")])?;
	c.wait("boundaries", || p.plot().bin_list.as_deref() == Some("bb"))?;
	check(p.plot().normal_pdf.is_none() && top(3.45), || {
		format!("{:?}", p.window())
	})?;
	p.menu("zoom-data")?;
	c.wait("all bars", || p.window() == [Some([-0.5, 13.5]), Some([0.0, 5.75])])
		.map_err(|e| format!("{e}: {:?}", p.window()))?;
	check(p.plot().bin_list.is_some(), || {
		"Zoom - Data took the boundaries off".into()
	})?;
	c.h.shot("datastats-variable-bins.png")?;
	p.menu("bin-list")?;
	p.answer("Variable Bin Width Settings", &[("list of bin boundaries", "down")])?;
	c.wait("descending", || p.plot().bin_list.as_deref() == Some("down"))?;
	c.h.shot("datastats-bins-message.png")?;
	p.menu("bin-equal")?;
	p.answer("Equal Bin Width Settings", &[("width", "2")])?;
	c.wait("equal bins", || p.plot().bin_list.is_none())?;
	p.menu("box-plot")?;
	c.wait("box plot", || p.view().is_ok_and(|v| v.dots().len() == 1))?;
	p.menu("whiskers")?;
	c.wait("whiskers to the ends", || p.view().is_ok_and(|v| v.dots().is_empty()))?;
	p.has_item("Show Box Plot Outliers")?;
	c.w.activate("undo");
	c.wait("outlier again", || p.view().is_ok_and(|v| v.dots().len() == 1))?;
	p.close()?;
	// Equal values have no deviation.
	let p = Page::new(c, &[("k", "{3,3,3}")], Some("k"), None)?;
	p.menu("histogram")?;
	c.wait("one bar", || p.plot().bins.is_some())?;
	p.menu("normal-pdf")?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("cannot be computed"), || said.clone())?;
	p.close()
}

/// Force Categorical and Force Numeric on both axes, a box plot per category, and Actions ▸ Sort.
pub fn editor_datastats_categories(c: &Ctx) -> Result<(), String> {
	let lists = [
		("a1", "{1,2,2,3,3,3,4,5,10}"),
		("b1", "{2,4,4,6,8,9,12,13,15}"),
		("e1", "{\"d\",\"b\",\"a\",\"d\",\"c\",\"b\",\"d\",\"e\",\"f\",\"g\"}"),
	];
	let p = Page::new(c, &lists, Some("a1"), Some("b1"))?;
	let kind = |k: PlotKind, nominal: [bool; 2]| p.page().is_ok_and(|d| d.kind() == Some(k) && d.nominal == nominal);
	p.has_item("Force Categorical Y")?;
	p.menu("force-x")?;
	c.wait("categories on x", || kind(PlotKind::Dot, [true, false]))?;
	p.has_item("Force Numeric X")?;
	c.h.shot("datastats-force-x.png")?;
	p.menu("box-plot")?;
	c.wait("a box per category", || p.view().is_ok_and(|v| v.rects() == 6))?;
	c.h.shot("datastats-boxes-upright.png")?;
	p.menu("force-x")?;
	c.wait("numbers again", || kind(PlotKind::Scatter, [false, false]))?;
	p.menu("force-y")?;
	c.wait("categories on y", || kind(PlotKind::Dot, [false, true]))?;
	c.w.activate("undo");
	c.wait("undo", || kind(PlotKind::Scatter, [false, false]))?;
	p.close()?;
	let p = Page::new(c, &lists, Some("e1"), None)?;
	p.menu("bar-chart")?;
	p.menu("all-labels")?;
	let first = || {
		p.view()
			.ok()
			.and_then(|v| v.turned().first().cloned())
			.unwrap_or_default()
	};
	c.wait("a first", || first() == "1 (10.0%)")?;
	p.menu("sort-value")?;
	c.wait("the tallest first", || first() == "3 (30.0%)")
		.map_err(|e| format!("{e}: {}", first()))?;
	c.h.shot("datastats-sorted.png")?;
	p.menu("sort-alpha")?;
	c.wait("a first again", || first() == "1 (10.0%)")?;
	// Split Categories by Variable: the list comes from a popup; a dot chart keeps the split.
	p.menu("split")?;
	c.wait("the lists", || p.view().is_ok_and(|v| v.picking()))?;
	p.view()?.choose("a1");
	c.wait("split bars", || p.view().is_ok_and(|v| v.rects() == 36))?;
	c.h.shot("datastats-split-bars.png")?;
	p.menu("dot-chart")?;
	let split = || p.page().ok().and_then(|d| d.split);
	c.wait("split dots", || {
		kind_of(&p) == Some(PlotKind::DotChart) && split().as_deref() == Some("a1")
	})?;
	c.h.shot("datastats-split-dots.png")?;
	p.menu("unsplit")?;
	c.wait("no split", || {
		split().is_none() && p.view().is_ok_and(|v| v.dots().len() == 10)
	})?;
	c.w.activate("undo");
	c.wait("split again", || split().is_some())?;
	p.close()
}

fn kind_of(p: &Page) -> Option<PlotKind> {
	p.page().ok().and_then(|d| d.kind())
}

/// A click selects cases on every page of the problem, Select All Points selects all, and Graph Trace walks over bars.
pub fn editor_datastats_select(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,2,3,3,3,4,5,10}"), ("b1", "{2,4,4,6,8,9,12,13,15}")];
	let p = Page::new(c, &lists, Some("a1"), Some("b1"))?;
	let cases = || {
		p.view()
			.map(|v| v.selected_cases().into_iter().collect::<Vec<_>>())
			.unwrap_or_default()
	};
	let at = |i: usize| p.view().map(|v| (v.dots()[i].0, v.dots()[i].1));
	p.drag(at(0)?, at(0)?)?;
	c.wait("one case", || cases() == [0])
		.map_err(|e| format!("{e}: {:?}", cases()))?;
	p.drag(at(7)?, at(7)?)?;
	c.wait("two cases", || cases() == [0, 7])
		.map_err(|e| format!("{e}: {:?}", cases()))?;
	c.h.shot("datastats-selected.png")?;
	// The histogram of the same list shows its share of them; a click beside every bar ends the selection.
	p.menu("remove-y")?;
	p.menu("histogram")?;
	c.wait("histogram", || p.view().is_ok_and(|v| v.rects() == 6))?;
	check(cases() == [0, 7], || format!("{:?}", cases()))?;
	c.h.shot("datastats-selected-bars.png")?;
	p.menu("graph-trace")?;
	let label = || p.view().ok().and_then(|v| v.trace_label()).unwrap_or_default();
	c.wait("the first bin", || label() == "[1.000, 2.000) 1 point")
		.map_err(|e| format!("{e}: {}", label()))?;
	c.h.xdotool(&["key", "Right"])?;
	c.wait("the next bin", || label() == "[2.000, 3.000) 2 points")
		.map_err(|e| format!("{e}: {}", label()))?;
	c.h.shot("datastats-trace-bars.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("no trace", || label().is_empty())?;
	p.menu("select-all")?;
	c.wait("all cases", || cases().len() == 9)?;
	for (kind, shot) in [("box-plot", "box"), ("normal-probability", "normal")] {
		p.menu(kind)?;
		p.menu("graph-trace")?;
		c.wait("a trace", || !label().is_empty())?;
		c.h.shot(&format!("datastats-trace-{shot}.png"))?;
	}
	let (x, y) = at(0)?;
	p.drag((x, y - 60.0), (x, y - 60.0))?;
	c.wait("nothing selected", || cases().is_empty())
		.map_err(|e| format!("{e}: {:?}", cases()))?;
	p.close()
}

/// Insert Text, a click elsewhere, moving, Hide Text, Show Text, editing with Enter and Remove.
pub fn editor_datastats_text(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,2,3,10}"), ("b1", "{2,4,4,6,15}")];
	let p = Page::new(c, &lists, Some("a1"), Some("b1"))?;
	let texts = || {
		p.page()
			.ok()
			.and_then(|d| d.plots.first().map(|q| q.texts.clone()))
			.unwrap_or_default()
	};
	let text = || texts().first().map(|t| t.text.clone()).unwrap_or_default();
	p.menu("insert-text")?;
	c.wait("a text box", || {
		p.view().is_ok_and(|v| v.text_entry().is_some_and(|e| e.has_focus()))
	})?;
	c.h.shot("datastats-text-box.png")?;
	c.h.xdotool(&["type", "--delay", "30", "hello there"])?;
	c.h.pump(100);
	p.drag((90.0, 20.0), (90.0, 20.0))?;
	c.wait("the text", || text() == "hello there")
		.map_err(|e| format!("{e}: {:?}", texts()))?;
	check(p.view()?.text_entry().is_none(), || "still typing".into())?;
	// A click selects it and a drag moves it.
	let scale = {
		let area = p.view()?.area.clone();
		(f64::from(area.width()) / 318.0, f64::from(area.height()) / 212.0)
	};
	let [x, y, ..] = texts()[0].area;
	let from = ((x + 8.0) * scale.0, (y + 8.0) * scale.1);
	p.has_item("Insert Text")?;
	p.drag(from, (from.0 + 40.0 * scale.0, from.1))?;
	c.wait("moved", || (texts()[0].area[0] - x - 40.0).abs() < 1.5)
		.map_err(|e| format!("{e}: {:?}", texts()))?;
	c.h.shot("datastats-text.png")?;
	p.menu("hide-text")?;
	c.wait("hidden", || !texts()[0].shown)?;
	p.has_item("Show Text")?;
	p.menu("hide-text")?;
	c.wait("shown", || texts()[0].shown)?;
	let at = (from.0 + 40.0 * scale.0, from.1);
	p.drag(at, at)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("typing again", || {
		p.view().is_ok_and(|v| v.text_entry().is_some_and(|e| e.has_focus()))
	})?;
	c.h.xdotool(&["key", "ctrl+End"])?;
	c.h.xdotool(&["type", "--delay", "30", " you"])?;
	c.h.pump(100);
	// Leaving the page keeps what was typed.
	p.t.flush();
	c.wait("edited", || text() == "hello there you")
		.map_err(|e| format!("{e}: {}", text()))?;
	p.drag(at, at)?;
	p.menu("remove")?;
	c.wait("removed", || texts().is_empty())?;
	c.w.activate("undo");
	c.wait("back", || text() == "hello there you")?;
	p.close()
}

/// Shade Under Function under a plotted function: two clicks, Escape, the region's menu item and undo.
pub fn editor_datastats_shade(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,2,3,10}"), ("b1", "{2,4,4,6,15}")];
	let p = Page::new(c, &lists, Some("a1"), Some("b1"))?;
	let shades = || {
		p.page()
			.ok()
			.and_then(|d| d.plots.first().map(|q| q.shades.clone()))
			.unwrap_or_default()
	};
	p.menu("plot-function")?;
	c.h.xdotool(&["type", "--delay", "30", "x+1"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the function", || p.page().is_ok_and(|d| d.plots[0].plotted.len() == 1))?;
	c.wait("drawn", || p.view().is_ok_and(|v| v.shade_ready()))?;
	let (w, h) = {
		let area = p.view()?.area.clone();
		(f64::from(area.width()), f64::from(area.height()))
	};
	let at = |x: f64| (w * x, h * 0.75);
	p.menu("shade")?;
	p.drag(at(0.5), at(0.5))?;
	c.h.xdotool(&["key", "Escape"])?;
	c.h.pump(100);
	check(shades().is_empty(), || format!("{:?}", shades()))?;
	p.menu("shade")?;
	p.drag(at(0.5), at(0.5))?;
	c.h.shot("datastats-shade-half.png")?;
	p.drag(at(0.7), at(0.7))?;
	c.wait("shaded", || shades().len() == 1)?;
	let [a, b] = shades()[0].1;
	let area = format!("{:.3}", (b * b / 2.0 + b) - (a * a / 2.0 + a));
	c.wait("its area", || p.view().is_ok_and(|v| v.anchored().contains(&area)))
		.map_err(|e| format!("{e}: {area} {:?}", p.view().map(|v| v.anchored())))?;
	c.h.shot("datastats-shade.png")?;
	p.drag((w * 0.6, h * 0.79), (w * 0.6, h * 0.79))?;
	p.has_item("Remove Shaded Region")?;
	p.menu("remove")?;
	c.wait("gone", || shades().is_empty())?;
	c.w.activate("undo");
	c.wait("back", || shades().len() == 1)?;
	// Undo computes the fit again: without a curve the menu item is off.
	c.wait("a curve to shade under", || p.view().is_ok_and(|v| v.shade_ready()))?;
	// The box near the left end takes the edge to −∞.
	p.menu("shade")?;
	// A move while the page is drawn anew is lost, so the pointer goes on as a hand does.
	for i in 0..20 {
		let [x, y] = p.on_screen((w * 0.15 + f64::from(i), h * 0.2))?;
		c.h.xdotool(&["mousemove", &x, &y])?;
		c.h.pump(100);
		if p.view()?.endless_box().is_some() {
			break;
		}
	}
	c.wait("the box", || p.view().is_ok_and(|v| v.endless_box().is_some()))?;
	c.h.shot("datastats-shade-endless.png")?;
	let end = p.view()?.endless_box().ok_or("box")?;
	p.drag(end, end)?;
	p.drag(at(0.6), at(0.6))?;
	c.wait("shaded from the left end", || {
		shades()
			.first()
			.is_some_and(|r| r.1[0] == f64::NEG_INFINITY && r.1[1].is_finite())
	})?;
	c.h.shot("datastats-shade-from-left.png")?;
	p.close()
}

/// A new fit is selected and its menu items are there at once; a click beside it ends that, a click on it brings it
/// back.
pub fn editor_datastats_curves(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,3,4,10}"), ("b1", "{1,2,3,4,10}")];
	let p = Page::new(c, &lists, Some("a1"), Some("b1"))?;
	let dots = || p.view().map(|v| v.dots()).unwrap_or_default();
	c.wait("five points", || dots().len() == 5)?;
	p.menu("regression-0")?;
	// Remove in Actions and in Analyze names the selected curve; its own item stands in Regression.
	let items = || p.t.tools_menu().map(|m| menu_labels(&m)).unwrap_or_default();
	let selected = || items().iter().filter(|l| *l == "Hide Linear (mx+b)").count() == 3;
	c.wait("the new fit is selected", selected)?;
	// The menu knows the fit before the engine has its line, and a line that is not drawn takes no click.
	c.wait("its line", || p.view().is_ok_and(|v| v.fit_label().is_some()))?;
	let (a, b) = (dots()[3], dots()[4]);
	let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
	let beside = (middle.0, middle.1 + 60.0);
	p.drag(beside, beside)?;
	c.wait("nothing selected", || !selected())?;
	p.drag(middle, middle)?;
	c.wait("selected by a click", selected)?;
	p.close()
}

/// Settings ▸ Settings... stores Display Digits and Diagnostics in the document, and Undo takes them back; the plot
/// types that the page's lists cannot make are grey.
pub fn editor_datastats_settings(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,4,10}"), ("b1", "{2,4,6,15}")];
	let p = Page::new(c, &lists, Some("a1"), None)?;
	let has = |on: &[&str], off: &[&str]| {
		let items = p.on();
		let has = |l: &&str| items.iter().any(|i| i == l);
		check(on.iter().all(has) && !off.iter().any(has), || format!("{items:?}"))
	};
	c.wait("a dot plot", || kind_of(&p) == Some(PlotKind::Dot))?;
	has(
		&[
			"Dot Plot",
			"Box Plot",
			"Histogram",
			"Normal Probability Plot",
			"Add Movable Line",
		],
		&["Scatter Plot", "XY Line Plot", "Bar Chart", "Show Linear (mx+b)"],
	)?;
	p.view()?.set_variable(false, Some("b1".into()));
	c.wait("a scatter plot", || kind_of(&p) == Some(PlotKind::Scatter))?;
	has(
		&["Scatter Plot", "XY Line Plot", "Show Linear (mx+b)", "Add Movable Line"],
		&["Dot Plot", "Histogram", "Pie Chart"],
	)?;
	let stored = || {
		let doc = p.t.doc.borrow();
		["ds_dispdig", "ds_diagnostics"].map(|n| doc.setting(n))
	};
	let before = stored();
	p.menu("regression-0")?;
	let label = |want: &str| p.view().is_ok_and(|v| v.fit_label().as_deref() == Some(want));
	c.wait("the fit's label", || label("y = 1.42051\u{b7}x+0.712821"))
		.map_err(|e| format!("{e}: {:?}", p.view().map(|v| v.fit_label())))?;
	p.menu("settings")?;
	let (dlg, body) = c.h.dialog("Data & Statistics Settings", 10)?;
	check(body.contains("Display Digits:") && body.contains("Diagnostics"), || {
		body.clone()
	})?;
	c.h.shot("datastats-settings.png")?;
	crate::find_named(dlg.upcast_ref(), "ds_diagnostics")
		.and_then(|w| w.downcast::<gtk::CheckButton>().ok())
		.ok_or("Diagnostics")?
		.set_active(true);
	p.answer("Data & Statistics Settings", &[("ds_dispdig", "Float 3")])?;
	let after = [Some("4".to_owned()), Some("1".to_owned())];
	c.wait("stored", || stored() == after)?;
	c.wait("three digits and r\u{b2}", || {
		label("y = 1.42\u{b7}x+0.713\nr\u{b2} = 0.996")
	})
	.map_err(|e| format!("{e}: {:?}", p.view().map(|v| v.fit_label())))?;
	c.h.shot("datastats-settings-label.png")?;
	c.w.activate("undo");
	c.wait("undone", || stored() == before)?;
	c.wait("the label is back", || label("y = 1.42051\u{b7}x+0.712821"))?;
	p.close()
}

/// Add Movable Line on a plot of one list stands at a value, which is the number `m1`; a drag moves it sideways.
pub fn editor_datastats_vertical_line(c: &Ctx) -> Result<(), String> {
	let p = Page::new(c, &[("a1", "{1,2,2,3,10}"), ("b1", "{2,4,6,8,15}")], Some("a1"), None)?;
	c.wait("a dot plot", || kind_of(&p) == Some(PlotKind::Dot))?;
	p.menu("movable-line")?;
	let line = || p.page().ok()?.plots.first()?.movables.first().cloned();
	let number = || {
		p.t.doc
			.borrow()
			.problem(0)
			.ok()?
			.variable("m1")
			.map(|v| (v.kind, v.value))
	};
	c.wait("a vertical line", || line().is_some_and(|l| l.vertical))?;
	check(number() == Some((VarKind::Number, "5.5".into())), || {
		format!("{:?}", number())
	})?;
	c.wait("its value", || {
		p.view().is_ok_and(|v| v.anchored().iter().any(|a| a == "5.5"))
	})?;
	c.h.shot("datastats-vertical-line.png")?;
	let from = p.view()?.line_point("m1", 0.8).ok_or("no line")?;
	p.drag(from, (from.0 + 60.0, from.1 - 40.0))?;
	c.wait("moved", || line().is_some_and(|l| l.m > 5.6))?;
	let moved = line().ok_or("line")?;
	check(number() == Some((VarKind::Number, moved.function())), || {
		format!("{:?}", number())
	})?;
	// Another plot of the list keeps the line and the plotted value.
	p.menu("plot-value")?;
	p.view()?.entry.set_text("3");
	p.view()?.entry.emit_activate();
	c.wait("a value", || p.plot().plotted.len() == 1)?;
	for (kind, is) in [
		("box-plot", PlotKind::Box),
		("histogram", PlotKind::Histogram),
		("normal-probability", PlotKind::NormalProbability),
		("dot-plot", PlotKind::Dot),
	] {
		p.menu(kind)?;
		c.wait(kind, || kind_of(&p) == Some(is))?;
		check(line() == Some(moved.clone()) && p.plot().plotted.len() == 1, || {
			format!("{kind}: {:?}", p.plot())
		})?;
		c.wait("drawn", || {
			p.view()
				.is_ok_and(|v| v.line_point("m1", 0.5).is_some() && !v.plotted_labels().is_empty())
		})?;
		c.h.shot(&format!("datastats-vertical-line-{kind}.png"))?;
	}
	// A list on y makes another plot: the line of one list goes.
	p.view()?.set_variable(false, Some("b1".into()));
	c.wait("a scatter plot", || {
		kind_of(&p) == Some(PlotKind::Scatter) && line().is_none()
	})?;
	p.menu("movable-line")?;
	c.wait("a sloped line", || line().is_some_and(|l| !l.vertical))?;
	p.menu("regression-0")?;
	c.wait("a fit", || p.plot().regressions.len() == 1)?;
	for (kind, is) in [("xy-line", PlotKind::XyLine), ("scatter", PlotKind::Scatter)] {
		p.menu(kind)?;
		c.wait(kind, || kind_of(&p) == Some(is))?;
		check(line().is_some() && p.plot().regressions.len() == 1, || {
			format!("{kind}: {:?}", p.plot())
		})?;
	}
	p.close()
}

/// A right click opens the menu of the plot, or of the line under the pointer; so does the Menu key.
pub fn editor_datastats_context_menu(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,3,4,10}"), ("b1", "{1,2,3,4,10}")];
	let p = Page::new(c, &lists, Some("a1"), None)?;
	c.wait("a dot plot", || kind_of(&p) == Some(PlotKind::Dot))?;
	let shown = || p.context().map(|m| crate::texts(&m)).unwrap_or_default();
	let size = |v: &DataStatsView| (f64::from(v.area.width()), f64::from(v.area.height()));
	let (w, h) = size(&p.view()?);
	p.press("3", (w * 0.7, h * 0.2), (w * 0.7, h * 0.2))?;
	let plots = ["Box Plot", "Histogram", "Normal Probability Plot"];
	c.wait("the plot's menu", || {
		plots.iter().all(|l| shown().iter().any(|s| s == l))
	})?;
	c.h.shot("datastats-context.png")?;
	let m = p.context().ok_or("menu")?;
	let item = crate::find_label(&m, "Box Plot")
		.and_then(|l| l.ancestor(gtk::glib::Type::from_name("GtkModelButton")?))
		.ok_or("Box Plot")?;
	check(item.activate(), || "Box Plot does not activate".into())?;
	c.wait("a box plot", || kind_of(&p) == Some(PlotKind::Box))?;
	c.wait("the menu closes", || p.context().is_none())?;
	p.view()?.set_variable(false, Some("b1".into()));
	c.wait("five points", || p.view().is_ok_and(|v| v.dots().len() == 5))?;
	p.menu("regression-0")?;
	c.wait("a fit", || p.view().is_ok_and(|v| v.fit_label().is_some()))?;
	let dots = p.view()?.dots();
	let middle = ((dots[3].0 + dots[4].0) / 2.0, (dots[3].1 + dots[4].1) / 2.0);
	p.press("3", middle, middle)?;
	let line = [
		"Remove Regression",
		"Shade Under Function",
		"Show Residual Squares",
		"Show Residual Plot",
		"Graph Trace",
	];
	c.wait("the line's menu", || {
		let items = shown();
		items.iter().take(line.len()).eq(line.iter()) && items.iter().any(|i| i == "Line Color")
	})?;
	c.h.shot("datastats-context-line.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the menu closes", || p.context().is_none())?;
	// Under the plot and beside it: the menus of the axes.
	p.press("3", (w * 0.4, h * 0.88), (w * 0.4, h * 0.88))?;
	// The items of the Zoom submenu are texts of the menu too.
	let has = |on: &[&str], off: &[&str]| {
		let items = shown();
		let has = |l: &&str| items.iter().any(|i| i == l);
		on.iter().all(has) && !off.iter().any(has)
	};
	let plot = ["Zoom", "Connect Data Points"];
	let axis = ["Force Categorical X", "Remove X Variable", "Zoom"];
	c.wait("the horizontal axis's menu", || {
		has(&axis, &["Add X Variable", "Split Categories by Variable", plot[1]])
	})?;
	c.h.shot("datastats-context-axis.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the menu closes", || p.context().is_none())?;
	p.drag((middle.0, middle.1 + 60.0), (middle.0, middle.1 + 60.0))?;
	c.h.xdotool(&["key", "Menu"])?;
	c.wait("the Menu key", || has(&plot, &["Histogram", axis[1]]))?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the menu closes", || p.context().is_none())?;
	p.close()
}

/// Insert ▸ Image puts a picture behind the plot. Select Image moves, resizes and deletes it; Escape leaves it.
pub fn editor_datastats_image(c: &Ctx) -> Result<(), String> {
	let p = Page::new(c, &[("a1", "{1,2,2,3,10}")], Some("a1"), None)?;
	c.wait("a dot plot", || kind_of(&p) == Some(PlotKind::Dot))?;
	check(c.w.action_enabled("insert-image"), || "Insert ▸ Image is off".into())?;
	check(!p.on().iter().any(|l| l == "Select Image"), || {
		"Select Image without a picture".into()
	})?;
	let (width, height) = (159, 106);
	let tile = |i: u32| {
		if (i % width / 20 + i / width / 20).is_multiple_of(2) {
			[200, 60, 40, 255]
		} else {
			[240, 220, 120, 255]
		}
	};
	let rgba = (0..width * height).flat_map(tile).collect();
	let image = nspire_doc::image::Image { width, height, rgba };
	check(p.view()?.insert_image(image), || "not inserted".into())?;
	let place = || p.view().ok().and_then(|v| v.pictures().0.first().copied());
	c.wait("drawn", || place() == Some([0.0, 0.0, 1.0, 1.0]))?;
	check(p.view()?.pictures().1 == Some(0), || "not selected".into())?;
	p.has_item("Deselect Image")?;
	c.h.shot("datastats-image.png")?;
	let v = p.view()?;
	let (w, h) = (f64::from(v.area.width()), f64::from(v.area.height()));
	let near = |want: [f64; 4]| {
		c.wait(&format!("{want:?}"), || {
			place().is_some_and(|p| p.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.02))
		})
		.map_err(|e| format!("{e}: {:?}", place()))
	};
	p.drag((w * 0.99, h * 0.99), (w * 0.49, h * 0.49))?;
	near([0.0, 0.0, 0.5, 0.5])?;
	p.drag((w * 0.25, h * 0.25), (w * 0.5, h * 0.4))?;
	near([0.25, 0.15, 0.5, 0.5])?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("let go", || p.view().is_ok_and(|v| v.pictures().1.is_none()))?;
	c.h.shot("datastats-image-moved.png")?;
	c.h.xdotool(&["key", "Delete"])?;
	c.h.pump(100);
	check(place().is_some(), || "Delete without a selection".into())?;
	p.menu("select-image")?;
	c.wait("selected", || p.view().is_ok_and(|v| v.pictures().1 == Some(0)))?;
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("removed", || p.page().is_ok_and(|d| d.images.is_empty()))?;
	c.wait("no Select Image", || {
		!p.on()
			.iter()
			.any(|l| l.ends_with("select Image") || l == "Select Image")
	})?;
	c.w.activate("undo");
	c.wait("back", || place().is_some())?;
	p.close()
}

/// Names on the vertical axis alone: dot, bar and pie chart, with a split, sums and a trace; numbers there also give a
/// normal probability plot.
pub fn editor_datastats_names_on_y(c: &Ctx) -> Result<(), String> {
	let lists = [
		("c1", "{\"cat\",\"dog\",\"cat\",\"elephant\"}"),
		("c2", "{\"m\",\"f\",\"f\",\"m\"}"),
		("n1", "{1,2,3,7}"),
	];
	let p = Page::new(c, &lists, None, Some("c1"))?;
	c.wait("a dot chart", || kind_of(&p) == Some(PlotKind::DotChart))?;
	c.wait("four dots", || p.view().is_ok_and(|v| v.dots().len() == 4))?;
	let dots = p.view()?.dots();
	check(dots[0].1 == dots[1].1 && dots[0].0 < dots[1].0, || format!("{dots:?}"))?;
	c.h.shot("datastats-names-dots.png")?;
	p.menu("bar-chart")?;
	c.wait("three bars", || p.view().is_ok_and(|v| v.rects() == 3))?;
	p.menu("all-labels")?;
	c.wait("labels", || p.plot().all_labels)?;
	c.h.shot("datastats-names-bars.png")?;
	p.menu("graph-trace")?;
	c.wait("the first bar", || p.view().is_ok_and(|v| v.trace_label().is_some()))?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the trace ends", || p.view().is_ok_and(|v| v.trace_label().is_none()))?;
	p.menu("split")?;
	c.wait("the lists", || p.view().is_ok_and(|v| v.picking()))?;
	p.view()?.choose("c2");
	c.wait("a split", || p.page().is_ok_and(|d| d.split.as_deref() == Some("c2")))?;
	c.wait("a bar for each pair", || p.view().is_ok_and(|v| v.rects() == 6))?;
	c.h.shot("datastats-names-split.png")?;
	c.w.activate("undo");
	c.wait("one list", || p.page().is_ok_and(|d| d.split.is_none()))?;
	p.menu("pie-chart")?;
	c.wait("a pie", || kind_of(&p) == Some(PlotKind::PieChart))?;
	c.h.shot("datastats-names-pie.png")?;
	p.view()?.set_variable(false, Some("n1".into()));
	c.wait("a dot plot", || kind_of(&p) == Some(PlotKind::Dot))?;
	p.menu("normal-probability")?;
	c.wait("a normal probability plot", || {
		kind_of(&p) == Some(PlotKind::NormalProbability) && p.view().is_ok_and(|v| v.dots().len() == 4)
	})?;
	c.h.shot("datastats-names-normal.png")?;
	p.close()
}

/// Color: a right click on a bar fills its category, Edit ▸ Color a numeric list's points and a selected line.
pub fn editor_datastats_colour(c: &Ctx) -> Result<(), String> {
	let lists = [("c1", "{\"a\",\"b\",\"a\",\"c\"}"), ("n1", "{1,2,3,5}")];
	let p = Page::new(c, &lists, Some("c1"), None)?;
	p.menu("bar-chart")?;
	c.wait("three bars", || p.view().is_ok_and(|v| v.rects() == 3))?;
	let v = p.view()?;
	let bar = (f64::from(v.area.width()) * 0.25, f64::from(v.area.height()) * 0.6);
	p.press("3", bar, bar)?;
	c.wait("the bar's menu", || {
		p.context()
			.is_some_and(|m| crate::find_label(&m, "Fill Color").is_some())
	})?;
	c.h.shot("datastats-colour-menu.png")?;
	p.choose("Red")?;
	let colour = |list: &str, name: &str| {
		let lists = p.plot().list_colours;
		let own = lists.into_iter().find(|l| l.0 == list)?;
		own.1.into_iter().find(|c| c.0 == name).map(|c| c.1)
	};
	c.wait("a red bar", || colour("c1", "a") == Some(0xFF_0100))?;
	c.wait("the menu closes", || p.context().is_none())?;
	c.h.shot("datastats-colour-bar.png")?;
	c.w.activate("undo");
	c.wait("undo", || colour("c1", "a") == Some(0x1E_91FF))?;

	p.view()?.set_variable(true, Some("n1".into()));
	c.wait("four points", || p.view().is_ok_and(|v| v.dots().len() == 4))?;
	c.wait("Fill Color", || c.w.action_enabled("notes-fill-color"))?;
	c.w.activate_with("notes-fill-color", "Green");
	c.wait("green points", || {
		p.view().is_ok_and(|v| v.dots().iter().all(|d| d.2 == 0x00_8100))
	})?;
	check(!c.w.action_enabled("line-color"), || {
		"a line colour without a line".into()
	})?;
	p.menu("movable-line")?;
	c.wait("Line Color", || c.w.action_enabled("line-color"))?;
	c.w.activate_with("line-color", "Magenta");
	c.wait("a magenta line", || {
		p.plot().colours.first().is_some_and(|l| l.1 == 0xFE_00FF)
	})?;
	c.wait("its label in that colour", || {
		p.view().is_ok_and(|v| v.coloured_labels().len() == 1)
	})?;
	c.h.shot("datastats-colour-line.png")?;
	let settings = gtk::Settings::default().ok_or("no settings")?;
	// A dark page has a lighter navy.
	c.w.activate_with("line-color", "Navy");
	c.wait("a navy line", || {
		p.plot().colours.first().is_some_and(|l| l.1 != 0xFE_00FF)
	})?;
	c.h.pump(200);
	let light = p.view()?.coloured_labels();
	settings.set_gtk_application_prefer_dark_theme(true);
	c.wait("the label in the shade for a dark theme", || {
		p.view().is_ok_and(|v| v.coloured_labels() != light)
	})?;
	c.h.shot("datastats-colour-dark.png")?;
	settings.set_gtk_application_prefer_dark_theme(false);
	c.wait("the label as before", || {
		p.view().is_ok_and(|v| v.coloured_labels() == light)
	})?;
	c.w.activate_with("line-color", "Magenta");
	c.wait("magenta again", || {
		p.plot().colours.first().is_some_and(|l| l.1 == 0xFE_00FF)
	})?;
	// A drag of the line keeps its colour.
	let at = p.view()?.line_point("m1", 0.5).ok_or("line")?;
	p.drag(at, (at.0 + 40.0, at.1))?;
	c.wait("the line moves", || {
		p.plot().movables.first().is_some_and(|l| l.m > 3.05)
	})?;
	check(p.plot().colours[0].1 == 0xFE_00FF, || format!("{:?}", p.plot().colours))?;
	p.close()
}

/// Set Caption on the case plot: the list whose values label the cases; it stays when a list is plotted.
pub fn editor_datastats_caption(c: &Ctx) -> Result<(), String> {
	let lists = [("c1", "{\"a\",\"b\"}"), ("n1", "{1,2}")];
	let p = Page::new(c, &lists, None, None)?;
	let caption = |name: &str| {
		p.view()
			.is_ok_and(|v| v.caption_text().is_some_and(|t| t.ends_with(name)))
	};
	c.wait("the case plot", || caption("c1"))?;
	let v = p.view()?;
	let clear = (f64::from(v.area.width()) * 0.5, f64::from(v.area.height()) * 0.03);
	p.press("3", clear, clear)?;
	p.choose("Set Caption")?;
	c.wait("the lists", || {
		p.view().is_ok_and(|v| v.picking() && v.choices() == ["c1", "n1"])
	})?;
	c.h.shot("datastats-caption.png")?;
	p.view()?.choose("n1");
	c.wait("the new caption", || caption("n1"))?;
	p.view()?.set_variable(true, Some("n1".into()));
	c.wait("a dot plot", || kind_of(&p) == Some(PlotKind::Dot))?;
	check(p.page()?.caption() == Some("n1"), || format!("{:?}", p.plot().caption))?;
	c.w.activate("undo");
	c.w.activate("undo");
	c.wait("undo", || caption("c1"))?;
	p.close()
}

/// A list on the vertical axis alone gives an upright dot plot or box plot; a list on the other axis joins it.
pub fn editor_datastats_vertical_list(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,2,3,10}"), ("b1", "{2,4,6,8,15}")];
	let p = Page::new(c, &lists, None, Some("a1"))?;
	c.wait("a dot plot", || kind_of(&p) == Some(PlotKind::Dot))?;
	c.wait("five dots", || p.view().is_ok_and(|v| v.dots().len() == 5))?;
	let dots = p.view()?.dots();
	check(
		dots[1].1 == dots[2].1 && dots[1].0 < dots[2].0 && dots[0].1 > dots[4].1,
		|| format!("{dots:?}"),
	)?;
	c.h.shot("datastats-vertical-dots.png")?;
	p.menu("graph-trace")?;
	c.wait("the lowest value", || {
		p.view().is_ok_and(|v| v.trace_label().as_deref() == Some("1"))
	})?;
	c.h.xdotool(&["key", "Escape"])?;
	let on = p.on();
	check(
		on.iter().any(|l| l == "Box Plot") && !on.iter().any(|l| l == "Plot Function"),
		|| format!("{on:?}"),
	)?;
	// A movable line and a plotted value lie across the plot, and another plot of the list keeps them.
	p.menu("movable-line")?;
	let line = || p.page().ok()?.plots.first()?.movables.first().cloned();
	c.wait("a line", || line().is_some_and(|l| l.on_y && l.m == 5.5))?;
	c.wait("the line drawn", || {
		p.view().is_ok_and(|v| {
			let ends = [0.1, 0.9].map(|t| v.line_point("m1", t));
			matches!(ends, [Some(a), Some(b)] if a.1 == b.1 && a.0 < b.0)
		})
	})?;
	let from = p.view()?.line_point("m1", 0.8).ok_or("no line")?;
	p.drag(from, (from.0 + 40.0, from.1 - 60.0))?;
	c.wait("moved up", || line().is_some_and(|l| l.m > 5.6))?;
	let moved = line().ok_or("line")?;
	p.menu("plot-value")?;
	p.view()?.entry.set_text("3");
	p.view()?.entry.emit_activate();
	c.wait("a value", || p.plot().plotted.len() == 1)?;
	c.h.shot("datastats-vertical-lines.png")?;
	for (kind, is) in [("histogram", PlotKind::Histogram), ("box-plot", PlotKind::Box)] {
		p.menu(kind)?;
		c.wait(kind, || kind_of(&p) == Some(is))?;
		check(line() == Some(moved.clone()) && p.plot().plotted.len() == 1, || {
			format!("{kind}: {:?}", p.plot())
		})?;
		c.wait("drawn", || p.view().is_ok_and(|v| v.line_point("m1", 0.5).is_some()))?;
		c.h.shot(&format!("datastats-vertical-{kind}.png"))?;
	}
	p.view()?.set_variable(true, Some("b1".into()));
	c.wait("a scatter plot", || kind_of(&p) == Some(PlotKind::Scatter))?;
	p.menu("remove-x")?;
	c.wait("the list on y stays", || {
		p.page()
			.is_ok_and(|d| d.x.is_none() && d.y.as_deref() == Some("a1") && d.kind() == Some(PlotKind::Dot))
	})?;
	p.close()
}

/// A drag of a point writes its cell only when the column holds formulas, and a cell with a formula does not move.
pub fn editor_datastats_cell_formulas(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let t = c.w.new_document();
	focus_main(c)?;
	c.wait("Press menu page", || c.w.action_enabled("insert-lists"))?;
	c.h.xdotool(&["key", "4"])?;
	c.wait("Lists page", || t.lists_view().is_some())?;
	let lists = |edit| t.apply(Edit::Lists { pane: PAGE, edit });
	for (column, name) in [(0, "xs"), (1, "ys")] {
		let name = Some(name.into());
		lists(ListsEdit::SetColumnName { column, name });
	}
	for row in 1..=5u32 {
		let y = if row == 3 { "=9".into() } else { format!("=a{row}^2") };
		for (column, formula, data) in [(0, format!("={row}"), row), (1, y, row * row)] {
			let data = data.to_string();
			let cell = Cell { row, formula, data };
			lists(ListsEdit::SetCell { column, cell });
		}
	}
	let formulas = || match t.doc.borrow().pane(PAGE).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s.columns[1].cells.iter().map(|c| c.formula.clone()).collect::<Vec<_>>(),
		_ => Vec::new(),
	};
	let list = || {
		let var = t.doc.borrow().problem(0).ok().and_then(|p| p.variable("ys"));
		nspire_doc::apps::list_items(&var.map(|v| v.value).unwrap_or_default()).unwrap_or_default()
	};
	c.wait("computed", || list() == ["1", "4", "9", "16", "25"])
		.map_err(|e| format!("{e}: {:?}", list()))?;
	let before = formulas();
	c.w.activate("insert-datastats");
	c.wait("Data & Statistics", || t.datastats_view().is_some())?;
	let p = Page { c, t: t.clone(), open };
	p.view()?.set_variable(true, Some("xs".into()));
	c.h.pump(300);
	p.view()?.set_variable(false, Some("ys".into()));
	c.wait("five points", || {
		p.view().is_ok_and(|v| v.dots().len() == 5 && v.captions().1 == "ys")
	})?;
	let dot = |i: usize| p.view().map(|v| (v.dots()[i].0, v.dots()[i].1));
	let at = dot(3)?;
	p.drag(at, (at.0, at.1 - 40.0))?;
	c.h.pump(500);
	check(formulas() == before && list()[3] == "16", || {
		format!("{:?} {:?}", formulas(), list())
	})?;
	let at = dot(2)?;
	p.drag(at, (at.0, at.1 - 40.0))?;
	c.wait("point 3 moved", || list()[2] != "9")
		.map_err(|e| format!("{e}: {:?} {:?}", list(), formulas()))?;
	let now = formulas();
	check(now[2] == format!("={}", list()[2]), || format!("{now:?} {:?}", list()))?;
	check((0..5).filter(|&i| i != 2).all(|i| now[i] == before[i]), || {
		format!("{before:?} {now:?}")
	})?;
	p.close()
}

/// Show All Labels on 200 names split by 200 names: only bars with room get one, and the window goes on.
pub fn editor_datastats_many_labels(c: &Ctx) -> Result<(), String> {
	let names = |stem: &str, n: usize| {
		let all: Vec<String> = (0..200).map(|i| format!("\"{stem}{}\"", i % n)).collect();
		format!("{{{}}}", all.join(","))
	};
	let lists = [
		("many", names("m", 200)),
		("parts", names("p", 200)),
		("few", names("f", 5)),
	];
	let lists: Vec<(&str, &str)> = lists.iter().map(|(n, v)| (*n, v.as_str())).collect();
	let labels = |p: &Page| p.view().map_or(0, |v| v.turned().len());
	for (x, by, least) in [("many", "parts", 0), ("few", "few", 5)] {
		let p = Page::new(c, &lists, Some(x), None)?;
		p.menu("bar-chart")?;
		c.wait("a bar chart", || kind_of(&p) == Some(PlotKind::BarChart))?;
		p.menu("split")?;
		c.wait("the lists", || p.view().is_ok_and(|v| v.picking()))?;
		p.view()?.choose(by);
		c.wait("split bars", || p.page().is_ok_and(|d| d.split.as_deref() == Some(by)))?;
		let before = nspire_test::CpuInstant::now();
		p.menu("all-labels")?;
		c.wait("all labels", || p.plot().all_labels)?;
		c.h.pump(200);
		let took = before.elapsed();
		check(took.as_secs() < 3, || format!("{x} by {by}: {took:?}"))?;
		check((least..=100).contains(&labels(&p)), || {
			format!("{x} by {by}: {}", labels(&p))
		})?;
		p.close()?;
	}
	Ok(())
}

/// The rows of the Document Tools follow the first list on an axis at once, and its removal.
pub fn editor_datastats_tools(c: &Ctx) -> Result<(), String> {
	fn row(w: &gtk::Widget, label: &str) -> Option<gtk::Widget> {
		let own = w.downcast_ref::<gtk::Button>().and_then(gtk::prelude::ButtonExt::child);
		if own.is_some_and(|l| {
			l.downcast_ref::<gtk::Label>()
				.is_some_and(|l| l.text().ends_with(label))
		}) {
			return Some(w.clone());
		}
		let mut child = w.first_child();
		while let Some(c) = child {
			if let Some(found) = row(&c, label) {
				return Some(found);
			}
			child = c.next_sibling();
		}
		None
	}
	const ITEMS: [&str; 4] = [
		"Window Settings...",
		"Force Categorical X",
		"Box Plot",
		"Add Y Summary List",
	];
	let p = Page::new(c, &[("a1", "{1,2,2,3,10}")], None, None)?;
	let on = || ITEMS.map(|i| row(c.w.win.upcast_ref(), i).is_some_and(|r| r.is_sensitive()));
	check(on() == [false; 4], || format!("{:?}", on()))?;
	p.menu("add-x")?;
	c.wait("the lists", || p.view().is_ok_and(|v| v.picking()))?;
	p.view()?.choose("a1");
	c.wait("the tools", || on() == [true; 4])
		.map_err(|e| format!("{e}: {:?}", on()))?;
	c.h.shot("datastats-tools.png")?;
	p.menu("remove-x")?;
	c.wait("no tools", || on() == [false; 4])
		.map_err(|e| format!("{e}: {:?}", on()))?;
	p.close()
}

/// Add Y Summary List: grey without a list on x, sums as bars, Graph Trace over them, Undo, Remove Y Variable.
pub fn editor_datastats_summary_list(c: &Ctx) -> Result<(), String> {
	const ITEM: &str = "Add Y Summary List";
	let lists = [
		("a1", "{1,2,2,3,3,3,4,5,10}"),
		("b1", "{2,4,4,6,8,9,12,13,15}"),
		("e1", "{\"d\",\"b\"}"),
	];
	let p = Page::new(c, &lists, None, None)?;
	let has = |item: &str| p.on().iter().any(|l| l == item);
	check(!has(ITEM), || format!("{:?}", p.on()))?;
	// A page without lists asks for both, and starts with the first strings and the first numbers.
	let on = || p.page().map(|d| (d.x, d.y, p.plot().summary)).unwrap_or_default();
	let name = |n: &str| Some(n.to_owned());
	p.menu("sums-of-y")?;
	p.answer("Summary Plot", &[("summary list", "e1")])?;
	c.h.answer("Error", "OK")?;
	p.answer("Summary Plot", &[("summary list", "b1")])?;
	c.wait("lying bars", || on() == (None, name("e1"), name("b1")))?;
	c.h.shot("datastats-summary-asked.png")?;
	c.w.activate("undo");
	c.wait("no list", || on().1.is_none())?;
	let axis = {
		let v = p.view()?;
		(f64::from(v.area.width()) * 0.6, f64::from(v.area.height()) * 0.97)
	};
	p.press("3", axis, axis)?;
	p.choose("Add X Variable with Summary List")?;
	c.h.dialog("Summary Plot", 10)?;
	c.h.shot("datastats-summary-plot.png")?;
	p.answer("Summary Plot", &[])?;
	c.wait("bars", || on() == (name("e1"), None, name("a1")))?;
	c.w.activate("undo");
	c.wait("no list", || on().0.is_none())?;
	p.view()?.set_variable(true, Some("a1".into()));
	c.wait("a dot plot", || kind_of(&p) == Some(PlotKind::Dot))?;
	check(has(ITEM) && !has("Remove Y Variable"), || format!("{:?}", p.on()))?;
	let sums = || p.plot().summary;
	let add = |list: &str| -> Result<(), String> {
		p.menu("add-y-summary")?;
		c.wait("the lists", || p.view().is_ok_and(|v| v.picking()))?;
		p.view()?.choose(list);
		Ok(())
	};
	add("b1")?;
	c.wait("bars", || {
		kind_of(&p) == Some(PlotKind::Histogram) && p.view().is_ok_and(|v| v.rects() == 6)
	})?;
	check(sums().as_deref() == Some("b1"), || format!("{:?}", sums()))?;
	check(has("Histogram") && !has("Dot Plot"), || format!("{:?}", p.on()))?;
	c.h.shot("datastats-summary-list.png")?;
	p.menu("graph-trace")?;
	let label = || p.view().ok().and_then(|v| v.trace_label()).unwrap_or_default();
	c.wait("the first sum", || label() == "[1.000, 2.000) b1 = 2")
		.map_err(|e| format!("{e}: {}", label()))?;
	c.h.xdotool(&["key", "Right"])?;
	c.wait("the second sum", || label() == "[2.000, 3.000) b1 = 8")
		.map_err(|e| format!("{e}: {}", label()))?;
	c.h.shot("datastats-summary-trace.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("no trace", || label().is_empty())?;
	// A list of strings has no sums: the page stays.
	add("e1")?;
	c.h.pump(200);
	check(sums().as_deref() == Some("b1"), || format!("{:?}", sums()))?;
	c.w.activate("undo");
	c.wait("the dot plot again", || {
		sums().is_none() && kind_of(&p) == Some(PlotKind::Dot)
	})?;
	add("b1")?;
	c.wait("bars again", || sums().is_some())?;
	check(has("Remove Y Variable"), || format!("{:?}", p.on()))?;
	p.menu("remove-y")?;
	c.wait("no sums", || {
		sums().is_none() && p.page().is_ok_and(|d| d.x.as_deref() == Some("a1"))
	})?;
	p.close()
}

/// A list on y alone: its histogram lies, Bin Settings and Histogram Scale take the right axes, Add X Summary List
/// makes the bars sums, and Remove X Variable takes them off.
pub fn editor_datastats_lying_histogram(c: &Ctx) -> Result<(), String> {
	let lists = [("a1", "{1,2,2,3,3,3,4,5,10}"), ("b1", "{2,4,4,6,8,9,12,13,15}")];
	let p = Page::new(c, &lists, None, None)?;
	let has = |item: &str| p.on().iter().any(|l| l == item);
	p.view()?.set_variable(false, Some("a1".into()));
	c.wait("a dot plot", || kind_of(&p) == Some(PlotKind::Dot))?;
	check(
		has("Add X Summary List") && !has("Add Y Summary List") && !has("Add Y Variable"),
		|| format!("{:?}", p.on()),
	)?;
	p.menu("histogram")?;
	c.wait("lying bars", || {
		p.page().is_ok_and(|d| d.lying()) && p.view().is_ok_and(|v| v.rects() == 6)
	})?;
	let ranges = || p.page().map(|d| (d.range(true), d.range(false))).unwrap_or_default();
	// The file keeps 16 digits of a number.
	let counts_to = |top: f64| {
		let counted = |[lo, hi]: [f64; 2]| lo == 0.0 && (hi - top).abs() < 1e-9;
		ranges().0.is_some_and(counted) && ranges().1 == Some([0.5, 12.5])
	};
	check(counts_to(1.15 * 3.0), || format!("{:?}", ranges()))?;
	c.h.shot("datastats-lying.png")?;
	p.menu("scale-1")?;
	c.wait("percent", || {
		p.plot().scale == nspire_doc::apps::HistogramScale::Percent
	})?;
	check(counts_to(115.0 / 3.0), || format!("{:?}", ranges()))?;
	c.h.shot("datastats-lying-percent.png")?;
	p.menu("scale-0")?;
	c.wait("cases", || counts_to(1.15 * 3.0))?;
	p.menu("add-x-summary")?;
	c.wait("the lists", || p.view().is_ok_and(|v| v.picking()))?;
	p.view()?.choose("b1");
	c.wait("sums", || p.plot().summary.as_deref() == Some("b1"))?;
	check(counts_to(1.15 * 23.0), || format!("{:?}", ranges()))?;
	check(has("Remove X Variable") && !has("Add X Variable"), || {
		format!("{:?}", p.on())
	})?;
	c.h.shot("datastats-lying-sums.png")?;
	p.menu("graph-trace")?;
	let label = || p.view().ok().and_then(|v| v.trace_label()).unwrap_or_default();
	c.wait("the first sum", || label() == "[1.000, 2.000) b1 = 2")
		.map_err(|e| format!("{e}: {}", label()))?;
	c.h.shot("datastats-lying-trace.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	p.menu("remove-x")?;
	c.wait("no sums", || {
		p.plot().summary.is_none() && p.page().is_ok_and(|d| d.y.as_deref() == Some("a1"))
	})?;
	p.close()
}
