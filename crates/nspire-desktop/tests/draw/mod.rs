//! GUI cases for distributions drawn on Data & Statistics pages.

use nspire_doc::Edit;
use nspire_doc::apps::{DataStatsEdit, StatCurve};
use nspire_doc::sym::{VarKind, Variable};

use super::{Ctx, check, focus_main, tab};

/// A Data & Statistics page that holds TI's normal curve for normCdf(0,1,0,1): the curve, the shaded region and
/// its area, from the problem's variables. A new value of a bound moves the region and its area.
pub fn editor_datastats_curve(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	focus_main(c)?;
	w.activate("insert-datastats");
	c.wait("Data & Statistics", || {
		tab(c).is_ok_and(|t| t.datastats_view().is_some())
	})?;
	let t = tab(c)?;
	let pane = nspire_doc::PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	let var = |n: &str, value: &str| Edit::SetVariable {
		problem: 0,
		variable: Variable::new(n, VarKind::Function, value),
	};
	let curve = StatCurve {
		subtype: 14,
		params: vec!["zzz_p3".into(), "zzz_p4".into()],
		label: "normPdf(x,\u{2009}0,\u{2009}1)".into(),
		shade: Some((["zzz_p1".into(), "zzz_p2".into()], [0.0, 1.0])),
	};
	let window = [-3.5, 3.5, 0.0, 0.478_730_736_481_716];
	let mut edits = vec![
		var("zzz_p1", "0"),
		var("zzz_p2", "1"),
		var("zzz_p3", "0"),
		var("zzz_p4", "1"),
	];
	edits.push(Edit::DataStats {
		pane,
		edit: DataStatsEdit::Curve { curve, window },
	});
	check(t.transaction("Draw", edits, None, false), || {
		"the curve was refused".into()
	})?;
	// The page is built again after each edit: the view is looked up each time.
	let drawn = |area: &'static str| {
		let t = t.clone();
		move || {
			t.datastats_view().is_some_and(|v| {
				let (areas, texts) = v.curve_drawn();
				areas == 1 && texts.iter().any(|x| x == area)
			})
		}
	};
	c.wait("normal curve with its area", drawn("Area: .341345"))?;
	let v = t.datastats_view().ok_or("no Data & Statistics view")?;
	check(v.captions() == ("x".into(), "Density".into()), || {
		format!("{:?}", v.captions())
	})?;
	c.h.shot("datastats-curve.png")?;
	// The menu's items act on lists, which the page has none of: all are greyed.
	fn actions(m: &gtk::gio::MenuModel, out: &mut Vec<String>) {
		use gtk::prelude::*;
		for i in 0..m.n_items() {
			let action = m.item_attribute_value(i, "action", Some(gtk::glib::VariantTy::STRING));
			out.extend(action.and_then(|v| v.get::<String>()));
			for link in ["section", "submenu"] {
				if let Some(sub) = m.item_link(i, link) {
					actions(&sub, out);
				}
			}
		}
	}
	let mut all = Vec::new();
	let menu = t.tools_menu().ok_or("tools")?;
	actions(gtk::prelude::Cast::upcast_ref(&menu), &mut all);
	check(!all.is_empty() && all.iter().all(|a| a == "win.unavailable"), || {
		format!("{all:?}")
	})?;
	t.apply(var("zzz_p2", "2"));
	c.wait("the region follows its bound", drawn("Area: .47725"))?;
	w.activate("undo");
	c.wait("undo takes the bound back", drawn("Area: .341345"))?;
	Ok(())
}

/// Lists & Spreadsheet's Normal Cdf with `Shade area` checked: the cell, its variables and a Data & Statistics pane
/// with the shaded curve come as one step, beside the Lists pane. A second Draw splits the right side, a third makes
/// four panes, and a fourth goes on a new page, which shows.
pub fn editor_lists_draw(c: &Ctx) -> Result<(), String> {
	use super::{activate_with, find_button, find_named};
	use gtk::prelude::*;
	use nspire_desktop::model::lists::{Pos, Selection};
	use nspire_doc::App;
	use nspire_doc::apps::NewApp;
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	c.wait("Lists page", || t.lists_view().is_some())?;
	let ask = |col: i32, id: &str, title: &str, values: &[(&str, &str)], shot: Option<&str>| -> Result<(), String> {
		let v = t.lists_view().ok_or("lists")?;
		v.select(Selection::at(Pos::new(col, 1)));
		activate_with(c, "lists-menu", id)?;
		let (dlg, _) = c.h.dialog(title, 10)?;
		for (label, value) in values {
			let f = find_named(dlg.upcast_ref(), label).ok_or_else(|| format!("no field {label}"))?;
			let e = f
				.clone()
				.downcast::<gtk::Entry>()
				.ok()
				.or_else(|| f.first_child().and_then(|c| c.downcast::<gtk::Entry>().ok()))
				.ok_or_else(|| format!("{label} is not an entry"))?;
			e.set_text(value);
		}
		let draw = find_named(dlg.upcast_ref(), "Draw:")
			.and_then(|b| b.downcast::<gtk::CheckButton>().ok())
			.ok_or("no Draw box")?;
		check(!draw.is_active(), || "Draw starts checked".into())?;
		draw.set_active(true);
		if let Some(name) = shot {
			c.h.pump(100);
			c.h.shot(name)?;
		}
		find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
		Ok(())
	};
	let names = || -> Vec<String> {
		let doc = t.doc.borrow();
		doc.problem(0)
			.map(|p| p.variables())
			.unwrap_or_default()
			.into_iter()
			.map(|v| v.name)
			.collect()
	};
	let curve = |pane: usize| match t
		.doc
		.borrow()
		.pane(nspire_doc::PaneId {
			problem: 0,
			page: 0,
			pane,
		})
		.and_then(|p| p.app())
	{
		Ok(App::DataStats(d)) => d.plots.first().and_then(|p| p.curves.first().cloned()),
		_ => None,
	};
	ask(
		0,
		"stat:normCdf",
		"Normal Cdf",
		&[("Lower Bound:", "0"), ("Upper Bound:", "1")],
		Some("lists-draw-form.png"),
	)?;
	c.wait("cell, variables and pane", || {
		t.pane_count() == 2 && names().len() == 4 && curve(1).is_some_and(|k| k.shade.is_some())
	})
	.map_err(|e| format!("{e}: {} panes, {:?}", t.pane_count(), names()))?;
	c.h.pump(300);
	c.h.shot("lists-draw.png")?;
	t.undo();
	c.wait("one undo takes it all back", || {
		t.pane_count() == 1 && names().is_empty()
	})?;
	t.redo();
	c.wait("redo", || t.pane_count() == 2 && names().len() == 4)?;
	// A cell gives its value to the curve.
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(0, 2)));
	v.begin_edit(Some("3".into()));
	v.end_edit(true);
	ask(
		1,
		"stat:tPdf",
		"t Pdf",
		&[("X Value:", "0.5"), ("Deg of Freedom, df:", "a2")],
		None,
	)?;
	c.wait("second pane", || {
		t.pane_count() == 3 && curve(2).is_some_and(|k| k.shade.is_none() && k.label.ends_with("3)"))
	})
	.map_err(|e| format!("{e}: {} panes, {:?}", t.pane_count(), names()))?;
	check(names().last().map(String::as_str) == Some("zzz_p5"), || {
		format!("{:?}", names())
	})?;
	c.h.shot("lists-draw-two.png")?;
	let layout = || t.doc.borrow().problem(0).and_then(|p| p.page(0).map(|g| g.layout()));
	let fields = [("Upper Bound:", "4"), ("Deg of Freedom, df:", "3")];
	ask(2, "stat:chi2Cdf", "χ² Cdf", &fields, None)?;
	c.wait("four panes", || {
		t.pane_count() == 4 && curve(3).is_some_and(|k| k.subtype == 16)
	})?;
	check(layout().is_ok_and(|l| l == nspire_doc::Layout::FOUR), || {
		format!("{:?}", layout())
	})?;
	let fields = [("X Value:", "1"), ("Numerator df:", "5"), ("Denominator df:", "7")];
	ask(3, "stat:FPdf", "F Pdf", &fields, None)?;
	let pages = || t.doc.borrow().problem(0).map_or(0, |p| p.page_count());
	let second = nspire_doc::PageId { problem: 0, page: 1 };
	c.wait("a new page, shown", || {
		pages() == 2 && t.page() == second && t.datastats_view().is_some()
	})
	.map_err(|e| format!("{e}: {} pages, on {:?}", pages(), t.page()))?;
	c.h.pump(300);
	c.h.shot("lists-draw-page.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
