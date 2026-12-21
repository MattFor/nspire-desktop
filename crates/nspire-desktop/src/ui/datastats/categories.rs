//! Categories: numbers read as names, and the order the categories stand in.

use nspire_doc::apps::{DataStatsEdit, PlotKind, Sort};

use super::{Column, DataStatsView, model};

impl DataStatsView {
	/// The problem's lists as stored, whatever the page reads them as.
	pub(super) fn stored_lists(&self) -> Vec<Column> {
		let Some(tab) = self.tab.upgrade() else {
			return Vec::new();
		};
		let doc = tab.doc.borrow();
		doc.problem(self.pane.problem)
			.map(|p| model::columns_in(&p.variables(), doc.display_settings().angle))
			.unwrap_or_default()
	}

	/// The menu's label of Force Categorical or Force Numeric for an axis, and whether its list can be read both ways.
	pub(super) fn force_item(&self, horizontal: bool) -> (String, bool) {
		let s = self.state.borrow();
		let page = s.page.as_ref();
		let list = page.and_then(|p| if horizontal { p.x.clone() } else { p.y.clone() });
		let nominal = page.is_some_and(|p| p.nominal[usize::from(!horizontal)]);
		drop(s);
		let numbers = list.as_deref().is_some_and(|n| {
			self.stored_lists()
				.iter()
				.any(|c| nspire_doc::sym::same_name(&c.name, n) && c.is_numeric())
		});
		let axis = if horizontal { "X" } else { "Y" };
		let to = if nominal || list.is_none() {
			"Numeric"
		} else {
			"Categorical"
		};
		// An empty X axis reads Categorical, an empty Y axis Numeric (run 9).
		let to = if horizontal && list.is_none() {
			"Categorical"
		} else {
			to
		};
		(format!("Force {to} {axis}"), numbers)
	}

	/// Plot Properties ▸ Force Categorical or Force Numeric: reads the numbers of an axis's list as names, or as
	/// numbers again, as one undo step.
	pub(super) fn force(&self, horizontal: bool) {
		let (label, on) = self.force_item(horizontal);
		if !on {
			return;
		}
		let spec = {
			let Some(mut page) = self.state.borrow().page.clone() else {
				return;
			};
			let nominal = &mut page.nominal[usize::from(!horizontal)];
			*nominal = !*nominal;
			let lists = model::as_read(self.stored_lists(), &page);
			let kind = page.kind().unwrap_or(PlotKind::Case);
			model::spec(&lists, page.x.as_deref(), page.y.as_deref(), kind)
		};
		if let Some(spec) = spec {
			self.step(&label, vec![DataStatsEdit::Plot(spec)]);
		}
	}

	/// Plot Properties ▸ Split Categories by Variable, or Remove Split Variable without `by`.
	pub(super) fn split(&self, by: Option<&str>) {
		if let Some(edit) = self.split_edit(by) {
			let label = if by.is_some() {
				"Split Categories by Variable"
			} else {
				"Remove Split Variable"
			};
			self.step(label, vec![edit]);
		}
	}

	/// The edit that splits a dot chart or bar chart by a list, or takes the split off.
	pub(super) fn split_edit(&self, by: Option<&str>) -> Option<DataStatsEdit> {
		let page = self.state.borrow().page.clone()?;
		if by.is_none() && page.split.is_none() {
			return None;
		}
		let (var, top) = model::split(&self.stored_lists(), &page, by)?;
		Some(DataStatsEdit::Split(var, top))
	}

	/// Actions ▸ Sort. A page without categories has nothing to sort.
	pub(super) fn sort(&self, sort: Sort) {
		let places = {
			let s = self.state.borrow();
			let Some(p) = s.page.as_ref() else {
				return;
			};
			[&p.x, &p.y]
				.into_iter()
				.flatten()
				.filter_map(|n| s.columns.iter().find(|c| nspire_doc::sym::same_name(&c.name, n)))
				.find(|c| !c.is_numeric())
				.map(|c| c.order(sort, model::summary(&s.columns, p)))
		};
		if let Some(places) = places {
			self.step("Sort", vec![DataStatsEdit::Sort(sort, places)]);
		}
	}
}
