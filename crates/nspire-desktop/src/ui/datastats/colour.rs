//! Color ▸ Fill Color and Line Color on what is selected, else on the points, bars and slices of the page.

use nspire_doc::apps::{Coloured, DataStatsEdit};

use super::{DataStatsView, model};
use crate::model::calcmenu::Item;
use crate::model::mathbox::{FILLS, LINE_COLORS};
use gtk::gio;

impl DataStatsView {
	/// What Fill Color (`fill`) or Line Color colours now.
	fn coloured(&self, fill: bool) -> Option<Coloured> {
		use model::Selected::{Fit, Line, NormalPdf, Plotted, Region, Text};
		let s = self.state.borrow();
		if s.curve.is_some() {
			return None;
		}
		let of = match s.selected.clone() {
			Some(Line(n)) => Coloured::Line(n),
			Some(Fit(f)) => Coloured::Fit(f),
			Some(Plotted(n)) => Coloured::Plotted(n),
			Some(NormalPdf) => Coloured::NormalPdf,
			Some(Region(t)) if fill => Coloured::Region(t),
			Some(Region(t)) => Coloured::Edges(t),
			Some(Text(_)) => return None,
			None => model::painted(&s.columns, s.page.as_ref()?, s.row)?,
		};
		(of.fills() == fill).then_some(of)
	}

	/// Whether Edit ▸ Color ▸ Fill Color (`fill`) or Line Color has something to colour.
	pub fn takes_colour(&self, fill: bool) -> bool {
		self.coloured(fill).is_some()
	}

	/// Edit ▸ Color: the palette's colour `name` for what is selected.
	pub fn set_colour(&self, name: &str, fill: bool) {
		if let Some(of) = self.coloured(fill).filter(|_| name != "None") {
			let name = name.to_owned();
			let label = if fill { "Fill Color" } else { "Line Color" };
			self.step(label, vec![DataStatsEdit::Colour { of, name }]);
		}
	}

	/// The case at a place of the drawing.
	pub(super) fn case_at(&self, x: f64, y: f64) -> Option<usize> {
		model::cases_at(&self.state.borrow().scene, x, y).first().copied()
	}

	/// Takes the case last clicked; Edit ▸ Color follows.
	pub(super) fn point_at(&self, row: Option<usize>) {
		self.state.borrow_mut().row = row;
		if let Some(w) = self.tab.upgrade().and_then(|t| t.window()) {
			w.update_actions();
		}
	}

	/// The Color item at the end of a right-click menu.
	pub(super) fn add_colours(&self, menu: &gio::Menu) {
		let mut items = Vec::new();
		if self.takes_colour(true) {
			items.push(Item::Sub("Fill Color", FILLS));
		}
		if self.takes_colour(false) {
			items.push(Item::Sub("Line Color", LINE_COLORS));
		}
		if !items.is_empty() {
			let section = gio::Menu::new();
			section.append_submenu(Some("Color"), &super::super::editor::calc_menu(&items, ""));
			menu.append_section(None, &section);
		}
	}
}
