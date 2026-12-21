//! The Table view of a DataQuest page.

use std::rc::Rc;

use gtk::prelude::*;
use nspire_doc::apps::{DataColumn, DataWorld};

/// Columns shown over all runs, far above what a handheld records: GTK builds a cell for each column of every row it
/// shows, and a hostile file may hold thousands of columns.
const MAX_TABLE_COLUMNS: usize = 512;

/// The Table view: every run's columns side by side, headed `run` and the column name. Rows are built only
/// while they show, so long runs cost nothing.
pub fn view(world: &DataWorld) -> gtk::ColumnView {
	let shown = || {
		world
			.runs
			.iter()
			.flat_map(|r| r.columns.iter().map(move |c| (r, c)))
			.take(MAX_TABLE_COLUMNS)
	};
	let rows = shown().map(|(_, c)| c.values.len()).max().unwrap_or(0);
	let model = gtk::StringList::new(&[]);
	for i in 0..rows {
		model.append(&i.to_string());
	}
	let view = gtk::ColumnView::new(Some(gtk::NoSelection::new(Some(model))));
	view.set_show_column_separators(true);
	view.set_show_row_separators(true);
	view.update_property(&[gtk::accessible::Property::Label("Table")]);
	let short = |c: &DataColumn| {
		world
			.sensors
			.iter()
			.find(|s| s.column.is_some() && s.column == c.id && !s.short.is_empty())
			.map_or_else(|| c.name.clone(), |s| s.short.clone())
	};
	for (r, c) in shown() {
		let column = Rc::new(c.clone());
		let factory = gtk::SignalListItemFactory::new();
		factory.connect_setup(|_, item| {
			let l = gtk::Label::new(None);
			l.set_xalign(1.0);
			if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
				item.set_child(Some(&l));
			}
		});
		factory.connect_bind(move |_, item| {
			let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
				return;
			};
			let row = item
				.item()
				.and_downcast::<gtk::StringObject>()
				.and_then(|s| s.string().parse::<usize>().ok());
			if let (Some(row), Some(l)) = (row, item.child().and_downcast::<gtk::Label>()) {
				l.set_label(&column.cell(row));
				if column.is_struck(row) {
					l.add_css_class("dataquest-struck");
				} else {
					l.remove_css_class("dataquest-struck");
				}
			}
		});
		let col = gtk::ColumnViewColumn::new(Some(&format!("{}\n{}", r.name, short(c))), Some(factory));
		col.set_fixed_width(90);
		view.append_column(&col);
	}
	view
}
