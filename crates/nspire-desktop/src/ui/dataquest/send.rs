//! Send To: the lists of the recorded data on a new page of another application.

use nspire_doc::apps::{DataColumn, DataStatsEdit, GraphsEdit, ListsEdit, NewApp, PlotKind, Run};
use nspire_doc::sym::{VarKind, Variable, same_name};
use nspire_doc::{Edit, PageId, PaneId};

use super::DataQuestView;
use crate::model::datastats as plots;
use crate::ui::graphs::data_window;

/// The columns of a sheet.
const SHEET_COLUMNS: usize = 26;
/// Scatter plots a page names, `s1` to `s99`.
const SCATTERS: usize = 99;

/// The list variable that holds a column, if the problem has it.
fn list_of<'v>(vars: &'v [Variable], run: &Run, column: &DataColumn) -> Option<&'v Variable> {
	let name = run.variable(run.columns.iter().position(|c| c.id == column.id)?)?;
	vars.iter()
		.find(|v| v.kind == VarKind::List && same_name(&v.name, &name))
}

impl DataQuestView {
	/// Lists & Spreadsheet shows every column of every run; Data & Statistics and Graphs plot what Graph 1 traces.
	pub(super) fn send_to(&self, app: NewApp) {
		let Some(tab) = self.tab.upgrade() else { return };
		let at = PageId {
			problem: self.pane.problem,
			page: self.pane.page + 1,
		};
		let pane = PaneId {
			problem: at.problem,
			page: at.page,
			pane: 0,
		};
		let vars = tab
			.doc
			.borrow()
			.problem(at.problem)
			.map(|p| p.variables())
			.unwrap_or_default();
		let world = self.recorded();
		let traces = self.traces(self.shown_graphs()[0]);
		let lists = traces
			.iter()
			.filter_map(|t| Some((list_of(&vars, t.run(), t.x())?, list_of(&vars, t.run(), t.y())?)));
		let content: Vec<Edit> = match app {
			NewApp::Lists => {
				let columns = world.runs.iter().flat_map(|r| r.columns.iter().map(move |c| (r, c)));
				let lists = columns.filter_map(|(r, c)| list_of(&vars, r, c)).take(SHEET_COLUMNS);
				let edits = lists.enumerate().flat_map(|(column, v)| {
					let name = Some(v.name.clone());
					let values = nspire_doc::apps::list_items(&v.value).unwrap_or_default();
					[
						ListsEdit::SetColumnName { column, name },
						ListsEdit::SetColumnValues { column, values },
					]
				});
				vec![Edit::Lists {
					pane,
					edit: ListsEdit::Batch(edits.collect()),
				}]
			}
			NewApp::DataStats => {
				let columns = plots::columns_in(&vars, tab.doc.borrow().display_settings().angle);
				let spec = lists
					.map(|(x, y)| plots::spec(&columns, Some(&x.name), Some(&y.name), PlotKind::Case))
					.next();
				let plot = |spec| Edit::DataStats {
					pane,
					edit: DataStatsEdit::Plot(spec),
				};
				spec.flatten().map(plot).into_iter().collect()
			}
			_ => {
				let scatter = |(i, (x, y)): (usize, (&Variable, &Variable))| GraphsEdit::SetScatter {
					name: format!("s{}", i + 1),
					x: x.name.clone(),
					y: y.name.clone(),
				};
				let mut edits: Vec<GraphsEdit> = lists.take(SCATTERS).enumerate().map(scatter).collect();
				let points: Vec<(f64, f64)> = traces.iter().flat_map(|t| t.points()).collect();
				edits.extend(data_window(points.into_iter()).map(GraphsEdit::SetWindow));
				edits.push(GraphsEdit::SetEntryLine(false));
				edits.into_iter().map(|edit| Edit::Graphs { pane, edit }).collect()
			}
		};
		let mut edits = vec![Edit::AddPage { at, app: Some(app) }];
		edits.extend(content);
		if tab.transaction("Send To", edits, None, false) {
			tab.go_to(at);
		}
	}
}
