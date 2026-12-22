//! Data ▸ Summary Plot: a histogram or bar chart of one list whose bars are the sums of another.

use gtk::{glib, prelude::*};
use nspire_doc::apps::PlotKind;

use super::{
	dialogs,
	lists::ListsView,
	wizards::{Input, choice, form},
};
use crate::model::datastats as model;

const TITLE: &str = "Summary Plot";
/// TI's error box for a list of strings.
const NOT_NUMERIC: (&str, &str) = ("Evaluation Error", "Invalid summary list. The list must be numeric.");

impl ListsView {
	/// TI's dialog with the problem's lists, both fields on the cursor's column: the plot comes beside the spreadsheet
	/// or on a new page after it, as one undo step.
	pub(super) fn summary_plot(&self) {
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return;
		};
		let Some(win) = self.root.root().and_downcast::<gtk::Window>() else {
			return;
		};
		let page = tab.page();
		let vars = tab
			.doc
			.borrow()
			.problem(page.problem)
			.map(|p| p.variables())
			.unwrap_or_default();
		let lists = model::columns_in(&vars, tab.doc.borrow().display_settings().angle);
		if lists.is_empty() {
			glib::spawn_future_local(async move {
				dialogs::ask(&win, TITLE, model::NO_LISTS, &["OK"], 0).await;
			});
			return;
		}
		let column = self.selection().cursor.col.max(0) as usize;
		let own = self.sheet().columns.get(column).and_then(|c| c.name.clone());
		let at = own
			.and_then(|n| lists.iter().position(|l| nspire_doc::sym::same_name(&l.name, &n)))
			.unwrap_or(0);
		let names = || lists.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
		let pick = |labels: Vec<String>, at: usize| {
			let values = (0..labels.len() as i32).collect();
			Input::Pick(choice(labels, at), values)
		};
		let fields = vec![
			("X List:".to_owned(), pick(names(), at)),
			("Summary List:".to_owned(), pick(names(), at)),
			(
				"Display On:".to_owned(),
				pick(vec!["Split Page".into(), "New Page".into()], 0),
			),
		];
		let plot = move |v: &[String]| {
			let name = |i: usize| Some(lists.get(v.get(i)?.parse::<usize>().ok()?)?.name.as_str());
			model::summary_plot(&lists, [Some(name(0)?), None], name(1)?, PlotKind::Case)
		};
		glib::spawn_future_local(async move {
			let check = {
				let plot = plot.clone();
				move |v: &[String]| match plot(v) {
					Some(_) => Ok(()),
					None => Err((NOT_NUMERIC.0, NOT_NUMERIC.1.to_owned())),
				}
			};
			let Some(v) = form(&win, TITLE, fields, check).await else {
				return;
			};
			let Some(edit) = plot(&v) else { return };
			let new_page = v.get(2).is_some_and(|v| v == "1");
			let (edits, show) = super::datastats::beside(&tab, page, edit, new_page);
			if tab.transaction(TITLE, edits, None, false)
				&& let Some(page) = show
			{
				tab.go_to(page);
			}
		});
	}
}
