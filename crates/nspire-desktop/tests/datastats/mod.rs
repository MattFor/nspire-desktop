//! GUI cases for Data & Statistics pages.

pub mod plots;

use gtk::prelude::*;
use nspire_doc::apps::{App, DataStats, PlotKind};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Edit, PaneId};

use super::{Ctx, calc_type, check, focus_main, keep_sample, tab};

const PAGE: PaneId = PaneId {
	problem: 0,
	page: 1,
	pane: 0,
};

/// Insert ▸ Data & Statistics after a Calculator page that stored two lists. The page shows the case plot; a click
/// on the horizontal axis's prompt lists the lists, and choosing the numeric one draws its dot plot (quick plot)
/// with equal values stacked. A string list on the vertical axis splits the plot into rows in the category colours.
/// Undo takes each variable off again.
/// Every item label of `menu`, its sections and submenus.
fn menu_labels(menu: &gtk::gio::Menu) -> Vec<String> {
	menu_items(menu).into_iter().map(|i| i.0).collect()
}

/// The items of `menu`, and whether each can be used.
pub fn menu_items(menu: &gtk::gio::Menu) -> Vec<(String, bool)> {
	fn walk(m: &gtk::gio::MenuModel, out: &mut Vec<(String, bool)>) {
		for i in 0..m.n_items() {
			let text = |name: &str| {
				m.item_attribute_value(i, name, Some(gtk::glib::VariantTy::STRING))
					.and_then(|v| v.get::<String>())
			};
			out.extend(text("label").map(|l| (l, text("action").as_deref() != Some("win.unavailable"))));
			for link in ["section", "submenu"] {
				if let Some(sub) = m.item_link(i, link) {
					walk(&sub, out);
				}
			}
		}
	}
	let mut out = Vec::new();
	walk(menu.upcast_ref(), &mut out);
	out
}

pub fn editor_datastats(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Calculator", || tab(c).is_ok_and(|t| t.calc_view().is_some()))?;
	let (_, r) = calc_type(c, "num2:={2,3,1,4,5,3,6,7}", false)?;
	check(r.contains("2,3,1"), || r.clone())?;
	let t = tab(c)?;
	t.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new(
			"zcat",
			VarKind::List,
			"{\"a\",\"b\",\"a\",\"c\",\"b\",\"a\",\"c\",\"a\"}",
		),
	});
	w.activate("insert-datastats");
	c.wait("Data & Statistics", || {
		tab(c).is_ok_and(|t| t.datastats_view().is_some())
	})?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	let page = || -> Result<DataStats, String> {
		match t.doc.borrow().pane(PAGE).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => Ok(d),
			other => Err(format!("{other:?}")),
		}
	};
	let prompt = "Click to add variable".to_owned();
	c.wait("case plot", || v.dots().len() == 8)?;
	check(v.captions() == (prompt.clone(), prompt.clone()), || {
		format!("{:?}", v.captions())
	})?;
	check(v.caption_text().as_deref() == Some("Caption: zcat"), || {
		format!("{:?}", v.caption_text())
	})?;
	c.h.shot("datastats-case-plot.png")?;
	// Quick plot: the prompt under the horizontal axis lists the lists by name.
	v.x_caption.emit_clicked();
	c.wait("variable list", || v.picking())?;
	check(v.choices() == ["num2", "zcat"], || format!("{:?}", v.choices()))?;
	c.h.shot("datastats-variable-list.png")?;
	v.choose("num2");
	c.wait("dot plot", || page().is_ok_and(|d| d.x.as_deref() == Some("num2")))?;
	let d = page()?;
	check(
		d.kind() == Some(PlotKind::Dot) && d.range(true) == Some([0.4, 7.6]),
		|| format!("{d:?}"),
	)?;
	let dots = v.dots();
	// The two 3s stack: one x, two heights.
	let stacked = dots
		.iter()
		.filter(|a| dots.iter().filter(|b| b.0 == a.0).count() == 2)
		.count();
	check(dots.len() == 8 && stacked == 2, || format!("{dots:?}"))?;
	c.h.shot("datastats-dot-plot.png")?;
	// Plot Type: box plot, histogram and normal probability plot, as TI writes them.
	let plot_type = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.datastats-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	for (cmd, kind, rects, shot) in [
		("box-plot", PlotKind::Box, 1, "datastats-box-plot.png"),
		("histogram", PlotKind::Histogram, 7, "datastats-histogram.png"),
		(
			"normal-probability",
			PlotKind::NormalProbability,
			0,
			"datastats-normal-probability.png",
		),
	] {
		plot_type(cmd)?;
		c.wait(cmd, || page().is_ok_and(|d| d.kind() == Some(kind)))?;
		check(v.rects() == rects, || format!("{cmd}: {} boxes or bars", v.rects()))?;
		c.h.shot(shot)?;
	}
	let d = page()?;
	const Z: f64 = 1.840_944_653_223_055;
	check(
		d.range(false)
			.is_some_and(|[a, b]| (a + Z).abs() < 1e-12 && (b - Z).abs() < 1e-12),
		|| format!("{d:?}"),
	)?;
	check(v.captions().1 == "Expected z", || format!("{:?}", v.captions()))?;
	plot_type("dot-plot")?;
	c.wait("dot plot again", || {
		page().is_ok_and(|d| d.kind() == Some(PlotKind::Dot))
	})?;
	// A string list on the vertical axis: one row per category. Its first letter finds it in the list.
	v.y_caption.emit_clicked();
	c.wait("variable list", || v.picking())?;
	focus_main(c)?;
	c.h.xdotool(&["key", "z"])?;
	c.wait("the name with z", || v.choice().as_deref() == Some("zcat"))?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("split", || page().is_ok_and(|d| d.y.as_deref() == Some("zcat")))?;
	let colours: std::collections::BTreeSet<u32> = v.dots().iter().map(|d| d.2).collect();
	check(colours.len() == 3, || format!("{:?}", v.dots()))?;
	c.h.shot("datastats-split.png")?;
	// A split box plot: one box per category, in its colour.
	plot_type("box-plot")?;
	c.wait("split box plot", || {
		page().is_ok_and(|d| d.kind() == Some(PlotKind::Box))
	})?;
	check(v.rects() == 3, || format!("{} boxes", v.rects()))?;
	c.h.shot("datastats-split-box.png")?;
	keep_sample(&t, "datastats-ui")?;
	// <none> takes the variable off; undo puts it back.
	v.y_caption.emit_clicked();
	c.wait("variable list", || v.picking())?;
	check(v.choices().first().map(String::as_str) == Some("<none>"), || {
		format!("{:?}", v.choices())
	})?;
	// The list opens on the variable in use, not on the row that takes it off.
	check(v.choice().as_deref() == Some("zcat"), || format!("{:?}", v.choice()))?;
	c.h.shot("datastats-variable-in-use.png")?;
	v.choose("<none>");
	c.wait("split removed", || page().is_ok_and(|d| d.y.is_none()))?;
	w.activate("undo");
	c.wait("split back", || page().is_ok_and(|d| d.y.as_deref() == Some("zcat")))?;
	// The split box plot, the split, four plot types and the list on x.
	for _ in 0..7 {
		w.activate("undo");
	}
	c.wait("case plot again", || page().is_ok_and(|d| d.x.is_none()))?;
	// Undo draws the page anew.
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	c.wait("prompt again", || v.captions().0 == prompt && v.dots().len() == 8)?;
	// Plot Properties: Add X Variable opens the list; Clear All takes every variable off.
	plot_type("add-x")?;
	c.wait("variable list", || v.picking())?;
	v.choose("num2");
	c.wait("x again", || page().is_ok_and(|d| d.x.is_some()))?;
	plot_type("clear-all")?;
	c.wait("cleared", || page().is_ok_and(|d| d.x.is_none() && d.y.is_none()))?;
	// Two numeric lists: the quick plot is a scatter plot; Plot Type ▸ XY Line Plot joins the cases.
	t.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("num3", VarKind::List, "{1,4,2,5,3,6,8,7}"),
	});
	for (cmd, list) in [("add-x", "num2"), ("add-y", "num3")] {
		plot_type(cmd)?;
		c.wait("variable list", || v.picking())?;
		v.choose(list);
		c.wait(list, || {
			page().is_ok_and(|d| [&d.x, &d.y].contains(&&Some(list.to_owned())))
		})?;
	}
	let d = page()?;
	check(d.kind() == Some(PlotKind::Scatter), || format!("{d:?}"))?;
	check(v.dots().len() == 8 && v.captions().1 == "num3", || {
		format!("{:?} {:?}", v.dots(), v.captions())
	})?;
	c.h.shot("datastats-scatter.png")?;
	// Plot Properties ▸ Connect Data Points joins the cases as XY Line Plot does; then it reads Hide Connecting Lines.
	plot_type("connect-points")?;
	c.wait("connected", || page().is_ok_and(|d| d.kind() == Some(PlotKind::XyLine)))?;
	let labels = menu_labels(&t.tools_menu().ok_or("tools")?);
	check(labels.iter().any(|l| l == "Hide Connecting Lines"), || {
		format!("{labels:?}")
	})?;
	plot_type("connect-points")?;
	c.wait("lines hidden", || {
		page().is_ok_and(|d| d.kind() == Some(PlotKind::Scatter))
	})?;
	// Analyze ▸ Add Movable Line also stores the function m1; Regression ▸ Show Linear (mx+b) draws the fit.
	plot_type("movable-line")?;
	c.wait("movable line", || {
		page().is_ok_and(|d| d.plots.first().is_some_and(|p| p.movables.len() == 1))
	})?;
	let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
	check(vars.iter().any(|v| v.name == "m1"), || format!("{vars:?}"))?;
	c.h.shot("datastats-movable-line.png")?;
	// Regression ▸ Show Linear (mx+b) runs TI's LinRegMx on the problem's engine: its stat. variables are stored.
	plot_type("regression-0")?;
	let fits = || page().map(|d| d.plots.first().map(|p| p.expressions.clone()).unwrap_or_default());
	c.wait("regression", || fits().is_ok_and(|e| e == ["LinRegMx  num2,num3"]))?;
	let names = |t: &nspire_desktop::ui::editor::DocTab| -> Vec<String> {
		let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
		vars.into_iter()
			.map(|v| v.name)
			.filter(|n| n.starts_with("stat."))
			.collect()
	};
	let stats = names(&t);
	for want in [
		"stat.m",
		"stat.b",
		"stat.r",
		"stat.r\u{B2}",
		"stat.regeqn",
		"stat.resid",
		"stat.xreg",
	] {
		check(stats.iter().any(|n| n == want), || format!("{want}: {stats:?}"))?;
	}
	c.wait("fit drawn", || v.fit_label().is_some_and(|l| l.starts_with("y = ")))?;
	c.h.shot("datastats-regression.png")?;
	// A second fit adds up, as TI's; the menu reads Hide for each fit shown; Hide takes only its own off.
	plot_type("regression-3")?;
	c.wait("quadratic", || {
		fits().is_ok_and(|e| e == ["LinRegMx  num2,num3", "QuadReg  num2,num3"])
	})?;
	check(names(&t).contains(&"stat.a".to_owned()), || format!("{:?}", names(&t)))?;
	c.wait("quadratic drawn", || {
		v.fit_label().is_some_and(|l| l.contains("x\u{B2}"))
	})?;
	let labels = menu_labels(&t.tools_menu().ok_or("tools")?);
	for want in ["Hide Linear (mx+b)", "Hide Quadratic", "Show Cubic"] {
		check(labels.iter().any(|l| l == want), || format!("{want}: {labels:?}"))?;
	}
	c.h.shot("datastats-two-fits.png")?;
	// Residuals ▸ Show Residual Squares on the selected quadratic fit; undo takes them off.
	let fit_squares = || {
		page()
			.ok()
			.and_then(|d| d.plots.into_iter().next())
			.map(|p| p.fit_squares)
			.unwrap_or_default()
	};
	plot_type("residual-squares")?;
	c.wait("fit squares", || {
		fit_squares() == [nspire_doc::apps::Regression::Quadratic]
	})?;
	c.wait("fit squares drawn", || {
		let (n, label) = v.residual_squares_drawn();
		n > 0 && label.is_some()
	})?;
	c.h.shot("datastats-fit-squares.png")?;
	w.activate("undo");
	c.wait("fit squares undone", || fit_squares().is_empty())?;
	plot_type("regression-0")?;
	c.wait("linear hidden", || fits().is_ok_and(|e| e == ["QuadReg  num2,num3"]))?;
	w.activate("undo");
	c.wait("undo brings it back", || fits().is_ok_and(|e| e.len() == 2))?;
	// Undo builds the page's view again.
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	c.wait("both fits drawn", || v.fit_label().is_some())?;
	// Add Movable Line again adds m2 (run 5); it is selected, so Remove and Lock act on it.
	plot_type("movable-line")?;
	let lines = || -> Vec<(String, f64, f64, bool)> {
		page()
			.ok()
			.and_then(|d| d.plots.into_iter().next())
			.map(|p| p.movables.into_iter().map(|l| (l.name, l.m, l.b, l.locked)).collect())
			.unwrap_or_default()
	};
	c.wait("second line", || lines().len() == 2)?;
	check(lines()[1].0 == "m2", || format!("{:?}", lines()))?;
	let labels = menu_labels(&t.tools_menu().ok_or("tools")?);
	check(labels.iter().any(|l| l == "Remove Movable Line"), || {
		format!("{labels:?}")
	})?;
	// A drag by the middle moves m2; by its end it turns (run 6). One undo step each.
	let drag = |t_along: f64, dy: i32| -> Result<(), String> {
		let (ax, ay) = v.line_point("m2", t_along).ok_or("m2 not drawn")?;
		let pt = v
			.area
			.compute_point(&w.win, &gtk::graphene::Point::new(ax as f32, ay as f32))
			.ok_or("area position")?;
		let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
		c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
		c.h.pump(150);
		c.h.xdotool(&["mousedown", "1"])?;
		c.h.pump(150);
		for i in 1..=10 {
			c.h.xdotool(&["mousemove", &x.to_string(), &(y + dy * i / 10).to_string()])?;
			c.h.pump(30);
		}
		c.h.xdotool(&["mouseup", "1"])?;
		Ok(())
	};
	let (_, m0, b0, _) = lines()[1].clone();
	drag(0.5, -30)?;
	c.wait("moved", || lines()[1].2 > b0 + 1e-6)?;
	check((lines()[1].1 - m0).abs() < 1e-9, || format!("{:?}", lines()))?;
	let (_, m1, _, _) = lines()[1].clone();
	drag(0.95, -30)?;
	c.wait("turned", || (lines()[1].1 - m1).abs() > 1e-6)?;
	let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
	let m2 = vars.iter().find(|v| v.name == "m2").map(|v| v.value.clone());
	let want = nspire_doc::apps::Movable {
		name: "m2".into(),
		m: lines()[1].1,
		b: lines()[1].2,
		..Default::default()
	};
	check(m2.as_deref() == Some(want.function().as_str()), || format!("{m2:?}"))?;
	c.h.shot("datastats-movable-drag.png")?;
	// Residuals ▸ Show Residual Squares on the selected m2: a square per case and the sum in its label (run 6).
	let squares = || {
		page()
			.ok()
			.and_then(|d| d.plots.into_iter().next())
			.and_then(|p| p.movables.into_iter().find(|l| l.name == "m2"))
			.and_then(|l| l.squares)
	};
	let sum = |m: f64, b: f64| -> f64 {
		let (xs, ys) = (
			[2.0, 3.0, 1.0, 4.0, 5.0, 3.0, 6.0, 7.0],
			[1.0, 4.0, 2.0, 5.0, 3.0, 6.0, 8.0, 7.0],
		);
		xs.iter().zip(ys).map(|(x, y)| (y - (m * x + b)).powi(2)).sum()
	};
	plot_type("residual-squares")?;
	c.wait("residual squares", || squares().is_some())?;
	let (_, m, b, _) = lines()[1].clone();
	// The page keeps the sum as its label shows it, six digits.
	let text = nspire_doc::apps::squares_text;
	check(squares().is_some_and(|s| text(s) == text(sum(m, b))), || {
		format!("{:?} {}", squares(), sum(m, b))
	})?;
	c.wait("squares drawn", || {
		let (n, label) = v.residual_squares_drawn();
		n > 0 && label.is_some_and(|l| l.starts_with("Sum of squares = "))
	})?;
	let labels = menu_labels(&t.tools_menu().ok_or("tools")?);
	check(labels.iter().any(|l| l == "Hide Residual Squares"), || {
		format!("{labels:?}")
	})?;
	c.h.shot("datastats-residual-squares.png")?;
	w.activate("undo");
	c.wait("undo hides the squares", || squares().is_none() && lines().len() == 2)?;
	w.activate("redo");
	c.wait("redo shows them", || squares().is_some())?;
	plot_type("lock-intercept")?;
	c.wait("locked", || lines()[1].3 && lines()[1].2 == 0.0)?;
	// The sum follows the line.
	check(
		squares().is_some_and(|s| text(s) == text(sum(lines()[1].1, 0.0))),
		|| format!("{:?}", squares()),
	)?;
	let labels = menu_labels(&t.tools_menu().ok_or("tools")?);
	check(labels.iter().any(|l| l == "Unlock Movable Line Intercept"), || {
		format!("{labels:?}")
	})?;
	plot_type("remove")?;
	c.wait("removed", || lines().len() == 1)?;
	let gone = !t
		.doc
		.borrow()
		.problem(0)
		.is_ok_and(|p| p.variables().iter().any(|v| v.name == "m2"));
	check(gone, || "m2 still defined".into())?;
	let labels = menu_labels(&t.tools_menu().ok_or("tools")?);
	check(labels.iter().any(|l| l == "Remove"), || format!("{labels:?}"))?;
	w.activate("undo");
	c.wait("undo brings m2 back", || lines().len() == 2)?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	// Plot Type ▸ XY Line Plot keeps the lines and fits (run 5).
	plot_type("xy-line")?;
	c.wait("X-Y line", || page().is_ok_and(|d| d.kind() == Some(PlotKind::XyLine)))?;
	check(lines().len() == 2 && fits().is_ok_and(|e| e.len() == 2), || {
		format!("{:?}", lines())
	})?;
	c.wait("fit drawn on the X-Y line", || v.fit_label().is_some())?;
	c.h.shot("datastats-xy-line.png")?;
	// A string list on x: TI's dot chart, then Plot Type ▸ Bar Chart and Pie Chart, each category in its colour.
	plot_type("clear-all")?;
	c.wait("cleared", || page().is_ok_and(|d| d.x.is_none() && d.y.is_none()))?;
	plot_type("add-x")?;
	c.wait("variable list", || v.picking())?;
	v.choose("zcat");
	c.wait("dot chart", || {
		page().is_ok_and(|d| d.kind() == Some(PlotKind::DotChart))
	})?;
	let colours: std::collections::BTreeSet<u32> = v.dots().iter().map(|d| d.2).collect();
	check(v.dots().len() == 8 && colours.len() == 3, || format!("{:?}", v.dots()))?;
	c.h.shot("datastats-dot-chart.png")?;
	plot_type("bar-chart")?;
	c.wait("bar chart", || {
		page().is_ok_and(|d| d.kind() == Some(PlotKind::BarChart))
	})?;
	check(v.rects() == 3 && v.captions().1 == "Frequency", || {
		format!("{} bars, {:?}", v.rects(), v.captions())
	})?;
	c.h.shot("datastats-bar-chart.png")?;
	// Plot Properties ▸ Show All Labels: a count over each bar (a 4, b 2, c 2); the item then reads Hide All Labels.
	let all_labels = || page().is_ok_and(|d| d.plots.first().is_some_and(|p| p.all_labels));
	plot_type("all-labels")?;
	c.wait("all labels", all_labels)?;
	let labels = ["4 (50.0%)", "2 (25.0%)", "2 (25.0%)"];
	c.wait("counts drawn", || v.turned() == labels)
		.map_err(|e| format!("{e}: {:?}", v.anchored()))?;
	let labels = menu_labels(&t.tools_menu().ok_or("tools")?);
	check(labels.iter().any(|l| l == "Hide All Labels"), || format!("{labels:?}"))?;
	c.h.shot("datastats-all-labels.png")?;
	w.activate("undo");
	c.wait("labels undone", || !all_labels())?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	c.wait("counts gone", || v.turned().is_empty())?;
	plot_type("pie-chart")?;
	c.wait("pie chart", || {
		page().is_ok_and(|d| d.kind() == Some(PlotKind::PieChart))
	})?;
	check(v.wedges() == 3, || format!("{} slices", v.wedges()))?;
	c.h.shot("datastats-pie-chart.png")?;
	// Quick Graph of Lists & Spreadsheet: the Calculator page gets a Data & Statistics pane on its right.
	t.go_to(nspire_doc::PageId { problem: 0, page: 0 });
	c.wait("first page", || t.page().page == 0)?;
	check(
		nspire_desktop::ui::datastats::quick_graph(&t, "num2", Some("num3")),
		|| "quick graph".into(),
	)?;
	let beside = PaneId {
		problem: 0,
		page: 0,
		pane: 1,
	};
	c.wait("quick graph", || {
		match t.doc.borrow().pane(beside).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => d.kind() == Some(PlotKind::Scatter),
			_ => false,
		}
	})?;
	c.h.shot("datastats-quick-graph.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Analyze ▸ Plot Value and Plot Function on a scatter plot, as TI's run 6: the entry `v1 :=` opens in the axis
/// band; Enter draws the value as a vertical line with its label `v1:=3.` and stores `v1`, as one undo step. Plot
/// Function draws `f1(x):=x+1` and defines `f1`; Remove Plotted Function takes the graph off and keeps `f1`.
pub fn editor_datastats_plotted(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Calculator", || tab(c).is_ok_and(|t| t.calc_view().is_some()))?;
	let t = tab(c)?;
	for (name, value) in [("x3", "{1,2,3,4,5}"), ("y3", "{9,7,6,4,2}")] {
		t.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new(name, VarKind::List, value),
		});
	}
	w.activate("insert-datastats");
	c.wait("Data & Statistics", || {
		tab(c).is_ok_and(|t| t.datastats_view().is_some())
	})?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	let page = || -> Result<DataStats, String> {
		match t.doc.borrow().pane(PAGE).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => Ok(d),
			other => Err(format!("{other:?}")),
		}
	};
	v.set_variable(true, Some("x3".into()));
	c.wait("x3", || page().is_ok_and(|d| d.x.is_some()))?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	v.set_variable(false, Some("y3".into()));
	c.wait("scatter", || page().is_ok_and(|d| d.kind() == Some(PlotKind::Scatter)))?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.datastats-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let plotted = || -> Vec<(String, bool)> {
		page()
			.ok()
			.and_then(|d| d.plots.into_iter().next())
			.map(|p| p.plotted.into_iter().map(|q| (q.name, q.function)).collect())
			.unwrap_or_default()
	};
	let var = |name: &str| -> Option<String> {
		let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
		vars.into_iter().find(|v| v.name == name).map(|v| v.value)
	};
	// Plot Value: TI's entry `v1 :=` under the plot.
	menu("plot-value")?;
	c.wait("value entry", || v.entry_prompt().as_deref() == Some("v1 :="))?;
	c.h.shot("datastats-plot-value-entry.png")?;
	v.entry.set_text("3");
	v.entry.emit_activate();
	c.wait("value plotted", || plotted() == [("v1".to_owned(), false)])?;
	check(var("v1").as_deref() == Some("3."), || format!("{:?}", var("v1")))?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	c.wait("value drawn", || {
		v.plotted_labels() == ["v1:=3."] && v.thick_lines() == 1
	})?;
	let labels = menu_labels(&t.tools_menu().ok_or("tools")?);
	check(labels.iter().any(|l| l == "Remove Plotted Value"), || {
		format!("{labels:?}")
	})?;
	c.h.shot("datastats-plot-value.png")?;
	// One undo step takes the value and v1 off; redo puts both back.
	w.activate("undo");
	c.wait("value undone", || plotted().is_empty() && var("v1").is_none())?;
	w.activate("redo");
	c.wait("value redone", || plotted().len() == 1 && var("v1").is_some())?;
	// Plot Function: `f1(x) :=`, drawn thick with its label; v1 stays drawn, thin.
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	menu("plot-function")?;
	c.wait("function entry", || v.entry_prompt().as_deref() == Some("f1(x) :="))?;
	// A wrong entry stays for a correction.
	v.entry.set_text("2x+");
	v.entry.emit_activate();
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Syntax error") && !said.contains("byte"), || said.clone())?;
	c.wait("the entry stays", || {
		v.entry_prompt().as_deref() == Some("f1(x) :=") && v.entry.text() == "2x+"
	})?;
	// Another entry is open when the error of the first one comes: what is typed there stays.
	v.entry.set_text("2x+");
	v.entry.emit_activate();
	menu("plot-value")?;
	c.wait("value entry", || v.entry_prompt().as_deref() == Some("v2 :="))?;
	v.entry.set_text("12");
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("2x+"), || said.clone())?;
	check(
		v.entry_prompt().as_deref() == Some("v2 :=") && v.entry.text() == "12",
		|| format!("{:?} {}", v.entry_prompt(), v.entry.text()),
	)?;
	focus_main(c)?;
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("the value entry closed", || v.entry_prompt().is_none())?;
	menu("plot-function")?;
	c.wait("function entry", || v.entry_prompt().as_deref() == Some("f1(x) :="))?;
	v.entry.set_text("x+1");
	v.entry.emit_activate();
	c.wait("function plotted", || plotted().len() == 2)?;
	check(var("f1").as_deref() == Some("x+1"), || format!("{:?}", var("f1")))?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	c.wait("function drawn", || {
		v.plotted_labels() == ["f1(x):=x+1"] && v.thick_lines() > 1
	})?;
	c.h.shot("datastats-plot-function.png")?;
	// Escape closes the entry without plotting.
	menu("plot-value")?;
	c.wait("second value entry", || v.entry_prompt().as_deref() == Some("v2 :="))?;
	v.entry.set_text("4");
	focus_main(c)?;
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("entry closed", || v.entry_prompt().is_none())?;
	check(plotted().len() == 2, || format!("{:?}", plotted()))?;
	// Remove Plotted Function on the selected f1: the graph goes, f1 stays (run 6).
	menu("remove")?;
	c.wait("function removed", || plotted() == [("v1".to_owned(), false)])?;
	// Two values typed while the engine is busy get a name each.
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	let (gate, held) = std::sync::mpsc::channel::<()>();
	let _busy = t.cas(0).start(move |_| held.recv());
	for text in ["4", "5"] {
		menu("plot-value")?;
		c.wait("value entry", || v.entry_prompt().as_deref() == Some("v2 :="))?;
		v.entry.set_text(text);
		v.entry.emit_activate();
	}
	drop(gate);
	c.wait("two values", || {
		plotted().len() == 3 && [var("v2"), var("v3")] == [Some("4.".to_owned()), Some("5.".to_owned())]
	})?;
	w.activate("undo");
	w.activate("undo");
	c.wait("one value", || plotted().len() == 1 && var("v2").is_none())?;
	check(var("f1").as_deref() == Some("x+1"), || format!("{:?}", var("f1")))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Plot Properties ▸ Histogram Properties ▸ Bin Settings ▸ Equal Bin Width on a histogram: TI's dialog shows the
/// width and alignment, refuses a width of 0 with TI's message, and OK sets new bins and their window as one undo
/// step.
pub fn editor_datastats_bins(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	c.h.xdotool(&["key", "1"])?;
	c.wait("Calculator", || tab(c).is_ok_and(|t| t.calc_view().is_some()))?;
	let t = tab(c)?;
	t.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("a1", VarKind::List, "{1,2,2,3,3,3,4,5,10}"),
	});
	w.activate("insert-datastats");
	c.wait("Data & Statistics", || {
		tab(c).is_ok_and(|t| t.datastats_view().is_some())
	})?;
	let page = || -> Result<DataStats, String> {
		match t.doc.borrow().pane(PAGE).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => Ok(d),
			other => Err(format!("{other:?}")),
		}
	};
	let bins = || page().ok().and_then(|d| d.plots.first().and_then(|p| p.bins));
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	v.set_variable(true, Some("a1".into()));
	c.wait("a1", || page().is_ok_and(|d| d.x.is_some()))?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.datastats-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	menu("histogram")?;
	c.wait("histogram", || bins() == Some([1.0, 1.0, 0.0]))?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	c.wait("six bars", || v.rects() == 6)?;
	menu("bin-equal")?;
	let (dlg, text) = c.h.dialog("Equal Bin Width Settings", 10)?;
	check(text.contains("Width:") && text.contains("Alignment:"), || text.clone())?;
	let field = |name: &str| {
		super::find_named(dlg.upcast_ref(), name)
			.and_then(|w| w.downcast::<gtk::Entry>().ok())
			.ok_or_else(|| format!("no {name}"))
	};
	check(
		field("width")?.text() == "1" && field("alignment")?.text() == "0",
		|| format!("{} {}", field("width").map(|e| e.text()).unwrap_or_default(), text),
	)?;
	field("width")?.set_text("0");
	super::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Width must be a number greater than zero"), || {
		said.clone()
	})?;
	field("width")?.set_text("2");
	field("alignment")?.set_text("0.5");
	c.h.shot("datastats-bin-settings.png")?;
	super::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("new bins", || bins() == Some([2.0, 0.5, 0.5]))?;
	check(
		page().is_ok_and(|d| d.range(true) == Some([-1.0, 13.0]) && d.range(false) == Some([0.0, 4.6])),
		|| format!("{:?}", page().map(|d| d.axes)),
	)?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	c.wait("four bars", || v.rects() == 4)?;
	c.h.shot("datastats-bins.png")?;
	w.activate("undo");
	c.wait("bins undone", || bins() == Some([1.0, 1.0, 0.0]))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Dragging a point of a scatter plot: both lists take the values under the pointer, the cells of the Lists &
/// Spreadsheet columns bound to them follow, and one undo puts all back. Graph Trace then steps through the points
/// by x with the arrow keys.
pub fn editor_datastats_point_drag(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	focus_main(c)?;
	c.wait("Press menu page", || w.action_enabled("insert-lists"))?;
	c.h.xdotool(&["key", "4"])?;
	c.wait("Lists page", || t.lists_view().is_some())?;
	let sheet = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	for (column, name) in [(0, "xs"), (1, "ys")] {
		t.apply(Edit::Lists {
			pane: sheet,
			edit: nspire_doc::apps::ListsEdit::SetColumnName {
				column,
				name: Some(name.into()),
			},
		});
	}
	for (name, value) in [("xs", "{1,2,3,4,5}"), ("ys", "{9,7,6,4,2}")] {
		t.apply(Edit::SetVariable {
			problem: 0,
			variable: Variable::new(name, VarKind::List, value),
		});
	}
	let cells = |column: usize| match t.doc.borrow().pane(sheet).and_then(|p| p.app()) {
		Ok(App::Lists(s)) => s
			.columns
			.get(column)
			.and_then(|c| nspire_doc::apps::list_items(&c.list_text()))
			.unwrap_or_default(),
		_ => Vec::new(),
	};
	c.wait("bound columns", || cells(1) == ["9", "7", "6", "4", "2"])
		.map_err(|e| format!("{e}: {:?}", cells(1)))?;
	w.activate("insert-datastats");
	c.wait("Data & Statistics", || {
		tab(c).is_ok_and(|t| t.datastats_view().is_some())
	})?;
	let page = || -> Result<DataStats, String> {
		match t.doc.borrow().pane(PAGE).and_then(|p| p.app()) {
			Ok(App::DataStats(d)) => Ok(d),
			other => Err(format!("{other:?}")),
		}
	};
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	v.set_variable(true, Some("xs".into()));
	c.wait("xs", || page().is_ok_and(|d| d.x.is_some()))?;
	v.set_variable(false, Some("ys".into()));
	c.wait("scatter plot", || {
		page().is_ok_and(|d| d.kind() == Some(PlotKind::Scatter))
	})?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	c.wait("five points", || v.dots().len() == 5)?;
	let items = |name: &str| {
		t.doc
			.borrow()
			.problem(0)
			.ok()
			.and_then(|p| p.variable(name))
			.and_then(|v| nspire_doc::apps::list_items(&v.value))
			.unwrap_or_default()
	};
	let at = |i: usize| -> Result<(i32, i32), String> {
		let (ax, ay, _) = v.dots()[i];
		let pt = v
			.area
			.compute_point(&w.win, &gtk::graphene::Point::new(ax as f32, ay as f32))
			.ok_or("area position")?;
		Ok((pt.x().round() as i32, pt.y().round() as i32))
	};
	// A click on a point leaves its lists.
	let (x, y) = at(0)?;
	c.h.xdotool(&["mousemove", &x.to_string(), &(y + 2).to_string()])?;
	c.h.pump(150);
	c.h.xdotool(&["mousedown", "1"])?;
	c.h.pump(150);
	c.h.xdotool(&["mouseup", "1"])?;
	c.h.pump(300);
	check(
		items("xs") == ["1", "2", "3", "4", "5"] && items("ys") == ["9", "7", "6", "4", "2"],
		|| format!("{:?} {:?}", items("xs"), items("ys")),
	)?;
	let (ax, ay, _) = v.dots()[2];
	let pt = v
		.area
		.compute_point(&w.win, &gtk::graphene::Point::new(ax as f32, ay as f32))
		.ok_or("area position")?;
	let (x, y) = (pt.x().round() as i32, pt.y().round() as i32);
	c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
	c.h.pump(150);
	c.h.xdotool(&["mousedown", "1"])?;
	c.h.pump(150);
	for i in 1..=10 {
		c.h.xdotool(&["mousemove", &x.to_string(), &(y - 3 * i).to_string()])?;
		c.h.pump(30);
	}
	c.h.xdotool(&["mouseup", "1"])?;
	c.wait("ys moved", || items("ys").get(2).is_some_and(|s| s != "6"))?;
	let num = |s: &str| s.parse::<f64>().unwrap_or(f64::NAN);
	let (xs, ys) = (items("xs"), items("ys"));
	check(
		num(&ys[2]) > 6.5 && xs == ["1", "2", "3", "4", "5"] && ys[..2] == ["9", "7"] && ys[3..] == ["4", "2"],
		|| format!("{xs:?} {ys:?}"),
	)?;
	check(cells(1) == ys && cells(0) == xs, || {
		format!("{:?} {:?}", cells(0), cells(1))
	})?;
	c.h.shot("datastats-point-drag.png")?;
	w.activate("undo");
	c.wait("undone", || {
		items("ys") == ["9", "7", "6", "4", "2"] && items("xs") == ["1", "2", "3", "4", "5"]
	})?;
	check(cells(1) == ["9", "7", "6", "4", "2"], || format!("{:?}", cells(1)))?;
	// Analyze ▸ Graph Trace: the first point by x, then Right and Left step through the points, Escape ends it.
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.datastats-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	menu("graph-trace")?;
	c.wait("trace on", || v.trace_label().as_deref() == Some("(1, 9)"))?;
	c.h.xdotool(&["key", "Right"])?;
	c.wait("next point", || v.trace_label().as_deref() == Some("(2, 7)"))?;
	c.h.shot("datastats-trace.png")?;
	c.h.xdotool(&["key", "Left", "Left"])?;
	c.wait("first point", || v.trace_label().as_deref() == Some("(1, 9)"))?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("trace off", || v.trace_label().is_none())?;
	// Actions ▸ Remove is Analyze ▸ Remove.
	let labels = menu_labels(&t.tools_menu().ok_or("tools")?);
	check(labels.iter().filter(|l| *l == "Remove").count() == 2, || {
		format!("{labels:?}")
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
