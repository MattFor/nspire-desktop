//! Data ▸ Summary Plot.

use super::*;
use nspire_doc::apps::PlotKind;

/// Summary Plot starts on the cursor's column, refuses a summary list of strings, draws the sums beside the spreadsheet
/// or on a new page, and undo takes each away at once.
pub fn editor_lists_summary_plot(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	let lists: [(&str, &[&str]); 3] = [
		("xs", &["1", "2", "2", "3"]),
		("cats", &["\"a\"", "\"b\"", "\"a\"", "\"c\""]),
		("counts", &["3", "5", "2.5", "4"]),
	];
	for (column, (name, values)) in lists.iter().enumerate() {
		let name = Some((*name).to_owned());
		let edit = ListsEdit::SetColumnName { column, name };
		doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
		for (row, v) in (1..).zip(*values) {
			let cell = Cell {
				row,
				formula: (*v).to_owned(),
				data: (*v).to_owned(),
			};
			let edit = ListsEdit::SetCell { column, cell };
			doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
		}
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "sheet-summary.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	let count = || t.doc.borrow().problem(0).map(|p| (p.variables().len(), p.page_count()));
	c.wait("the lists", || count().is_ok_and(|n| n.0 == 3))?;
	// Fills the dialog: the lists by name, the place by its number.
	let ask = |x: &str, list: &str, place: u32| -> Result<gtk::Window, String> {
		crate::activate_with(c, "lists-menu", "summary-plot")?;
		let (dlg, _) = c.h.dialog("Summary Plot", 10)?;
		for (field, name) in [("X List:", x), ("Summary List:", list)] {
			let d = drop_down(&dlg, field)?;
			let names = d.model().and_downcast::<gtk::StringList>().ok_or("names")?;
			check(names.string(d.selected()).as_deref() == Some("cats"), || {
				format!("{field} starts on {:?}", names.string(d.selected()))
			})?;
			let at = (0..names.n_items()).find(|&i| names.string(i).as_deref() == Some(name));
			d.set_selected(at.ok_or_else(|| format!("no {name}"))?);
		}
		drop_down(&dlg, "Display On:")?.set_selected(place);
		Ok(dlg)
	};
	let ok = |dlg: &gtk::Window| -> Result<(), String> {
		crate::common::find_button(dlg.upcast_ref(), "OK")
			.ok_or("OK")?
			.emit_clicked();
		Ok(())
	};
	v.select(Selection::at(Pos::new(1, 1)));
	let dlg = ask("xs", "cats", 0)?;
	c.h.pump(100);
	c.h.shot("lists-summary-form.png")?;
	ok(&dlg)?;
	c.h.answer("Evaluation Error", "OK")?;
	drop_down(&dlg, "Summary List:")?.set_selected(1);
	ok(&dlg)?;
	let beside = PaneId { pane: 1, ..PANE };
	let sums = |id: PaneId| {
		let doc = t.doc.borrow();
		let Ok(App::DataStats(page)) = doc.pane(id).ok()?.app() else {
			return None;
		};
		let list = page.plots.first()?.summary.clone()?;
		Some((page.kind()?, page.x.clone()?, list))
	};
	c.wait("the histogram beside the cells", || {
		sums(beside) == Some((PlotKind::Histogram, "xs".into(), "counts".into()))
	})
	.map_err(|e| format!("{e}: {:?}", sums(beside)))?;
	let bars = |n: usize| t.datastats_view().is_some_and(|v| v.bars() == n);
	t.set_active(1);
	c.wait("its three bars", || bars(3))?;
	c.h.pump(200);
	c.h.shot("lists-summary-split.png")?;
	// These bars have no other scale, so the one Undo takes the pane back.
	crate::activate_with(c, "datastats-menu", "scale-1")?;
	t.undo();
	c.wait("one undo", || t.pane_count() == 1)?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(1, 1)));
	ok(&ask("cats", "counts", 1)?)?;
	let next = PaneId { page: 1, ..PANE };
	c.wait("the bar chart on a new page", || {
		sums(next) == Some((PlotKind::BarChart, "cats".into(), "counts".into())) && t.page().page == 1
	})
	.map_err(|e| format!("{e}: {:?}", sums(next)))?;
	c.wait("its three bars", || bars(3))?;
	c.h.pump(200);
	c.h.shot("lists-summary-page.png")?;
	crate::activate_with(c, "datastats-menu", "pie-chart")?;
	c.wait("a pie of the sums", || {
		sums(next) == Some((PlotKind::PieChart, "cats".into(), "counts".into()))
	})?;
	t.undo();
	t.undo();
	c.wait("one page", || count().is_ok_and(|n| n.1 == 1))?;
	close_unsaved(c)
}

fn drop_down(dlg: &gtk::Window, field: &str) -> Result<gtk::DropDown, String> {
	crate::find_named(dlg.upcast_ref(), field)
		.and_downcast::<gtk::DropDown>()
		.ok_or_else(|| format!("{field} is no choice"))
}
