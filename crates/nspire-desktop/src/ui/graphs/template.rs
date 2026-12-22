//! Graph Entry/Edit ▸ Equation Templates: `e1` with the equation of a line or a conic, a field per coefficient.

use super::{EntryKind, GraphsView, SLOTS};
use crate::model::template::{self, Piece};
use gtk::prelude::*;
use nspire_doc::apps::GraphsEdit;
use std::cell::{Cell, RefCell};

/// The template in the entry line: its row, its equation and its fields by coefficient.
pub(super) struct TemplateRow {
	pub root: gtk::Box,
	pub equation: Cell<&'static str>,
	pub fields: RefCell<Vec<(&'static str, gtk::Entry)>>,
}

impl TemplateRow {
	pub fn new() -> TemplateRow {
		let root = gtk::Box::new(gtk::Orientation::Horizontal, 2);
		root.set_visible(false);
		TemplateRow {
			root,
			equation: Cell::new(""),
			fields: RefCell::default(),
		}
	}
}

impl GraphsView {
	/// A new template from the menu, in the next free `e` name.
	pub(super) fn start_template(&self, equation: &'static str) {
		self.template.equation.set(equation);
		self.start_curve(EntryKind::Template);
	}

	pub(super) fn free_template_slot(&self) -> u32 {
		let relations = self.relations.borrow();
		let used = |n: &u32| {
			let name = format!("e{n}");
			relations.iter().any(|r| r.name.eq_ignore_ascii_case(&name))
		};
		(1..=SLOTS).find(|n| !used(n)).unwrap_or(SLOTS)
	}

	/// The template in the entry line: `e1`, its equation with what the page's `e1` has in its fields.
	pub(super) fn show_template_entry(&self, keep: bool) {
		let name = format!("e{}", self.slot.get());
		let found = self
			.relations
			.borrow()
			.iter()
			.find(|r| r.name.eq_ignore_ascii_case(&name))
			.map(|r| (r.text.clone(), r.visible));
		if !(keep && self.prompt.label() == name) {
			self.prompt.set_label(&name);
			let filled = found.as_ref().and_then(|f| template::filled(&f.0));
			let (equation, values) = filled.unwrap_or_else(|| (self.template.equation.get(), Vec::new()));
			self.fill_template(equation, &values);
		}
		self.row2.set_visible(false);
		self.range_row.set_visible(false);
		let editable = self.tab.upgrade().is_some_and(|t| !t.is_read_only());
		self.check.set_sensitive(editable && found.is_some());
		let visible = found.is_some_and(|f| f.1);
		if self.check.is_active() != visible {
			self.check.set_active(visible);
		}
	}

	fn fill_template(&self, equation: &'static str, values: &[(&str, &str)]) {
		let row = &self.template;
		row.equation.set(equation);
		row.fields.borrow_mut().clear();
		while let Some(w) = row.root.first_child() {
			row.root.remove(&w);
		}
		let editable = self.tab.upgrade().is_some_and(|t| !t.is_read_only());
		for piece in template::pieces(equation) {
			let name = match piece {
				Piece::Text(t) => {
					row.root.append(&gtk::Label::new(Some(&template::shown(t))));
					continue;
				}
				Piece::Field(name) => name,
			};
			let first = row.fields.borrow().iter().find(|f| f.0 == name).map(|f| f.1.clone());
			if let Some(first) = first {
				// The circle's second `a` follows the first.
				let copy = gtk::Label::new(None);
				first.bind_property("text", &copy, "label").sync_create().build();
				row.root.append(&copy);
				continue;
			}
			let field = gtk::Entry::builder().width_chars(3).max_width_chars(5).build();
			field.set_widget_name(&format!("template-{name}"));
			field.set_editable(editable);
			field.set_text(values.iter().find(|v| v.0 == name).map_or("", |v| v.1));
			field.update_property(&[gtk::accessible::Property::Label(name)]);
			let weak = std::rc::Rc::downgrade(&self.0);
			field.connect_activate(move |_| {
				if let Some(v) = weak.upgrade().map(GraphsView) {
					v.enter_template();
				}
			});
			row.root.append(&field);
			row.fields.borrow_mut().push((name, field));
		}
	}

	pub(super) fn focus_template(&self) {
		if let Some((_, field)) = self.template.fields.borrow().first() {
			field.grab_focus();
		}
	}

	/// Enter in a field: plot the equation, or TI's message for what a coefficient cannot be.
	fn enter_template(&self) {
		let values: Vec<(&str, String)> = {
			let fields = self.template.fields.borrow();
			fields.iter().map(|(n, f)| (*n, f.text().to_string())).collect()
		};
		let value = |name: &str| values.iter().find(|v| v.0 == name).map_or("", |v| v.1.as_str());
		match template::relation(self.template.equation.get(), value) {
			Ok(relation) => self.define(GraphsEdit::SetEquation {
				name: format!("e{}", self.slot.get()),
				form: template::form(self.template.equation.get(), value),
				relation,
			}),
			Err(message) => self.refuse(message.into()),
		}
	}

	/// For tests: the fields by coefficient.
	pub fn template_fields(&self) -> Vec<(&'static str, gtk::Entry)> {
		self.template.fields.borrow().clone()
	}
}
