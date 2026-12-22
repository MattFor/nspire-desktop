//! The Documents Toolbox's Utilities tab: TI's six sections as an accordion (ui-reference 12.9.2). One section is
//! open at a time and takes the height left; the bars below it stand at the bottom.

use gtk::prelude::*;

use super::editor::DocTab;

/// TI's line in a Toolbox tab that needs a document.
pub const NO_DOCUMENT: &str = "Open a document to enable this view.";

/// [`NO_DOCUMENT`] as a widget.
pub fn no_document() -> gtk::Label {
	gtk::Label::builder()
		.label(NO_DOCUMENT)
		.wrap(true)
		.justify(gtk::Justification::Center)
		.margin_top(12)
		.margin_start(12)
		.margin_end(12)
		.css_classes(["dim-label"])
		.build()
}

/// The tab, for a scrolled window; `current` gives the current document. Its pages are `sections` and `none` (no
/// document open). The sections are made when the tab first shows: their lists and grids take a good part of the start.
pub fn pane(current: impl Fn() -> Option<DocTab> + 'static) -> gtk::Stack {
	let sections = gtk::Box::new(gtk::Orientation::Vertical, 2);
	sections.add_css_class("utilities");
	// The pane's overlay scrollbar covers its right edge: keep the grids and boxes clear of it.
	sections.set_margin_end(8);
	let current = std::cell::Cell::new(Some(current));
	sections.connect_map(move |sections| {
		let Some(current) = current.take() else { return };
		let [catalog, operators, units] = super::calc::catalog_bars();
		let bars = [
			super::mathview::template_palette(),
			super::mathview::symbol_palette(),
			catalog,
			operators,
			units,
			super::calc::libraries_bar(current),
		];
		for bar in &bars {
			sections.append(bar);
		}
		accordion(&bars);
		// Wizards On is one setting, whichever section it is changed in.
		let mut checks = bars.iter().filter_map(wizards_on);
		if let Some(first) = checks.next() {
			for other in checks {
				first.bind_property("active", &other, "active").bidirectional().build();
			}
		}
	});
	let stack = gtk::Stack::builder().hhomogeneous(false).vhomogeneous(false).build();
	// The first one shows until a document opens.
	let none = no_document();
	none.set_widget_name("utilities-none");
	stack.add_named(&none, Some("none"));
	stack.add_named(&sections, Some("sections"));
	stack
}

/// The check Wizards On of a section.
fn wizards_on(bar: &gtk::Expander) -> Option<gtk::CheckButton> {
	let mut next = bar.child()?.first_child();
	while let Some(w) = next {
		next = w.next_sibling();
		if let Ok(check) = w.downcast() {
			return Some(check);
		}
	}
	None
}

/// Keep exactly one of `bars` open, as TI does: opening one closes the open one, and a click on the open one's bar
/// leaves it open.
fn accordion(bars: &[gtk::Expander]) {
	for (i, bar) in bars.iter().enumerate() {
		bar.set_vexpand(bar.is_expanded());
		// Weak: a bar held by its own handler is never freed.
		let others: Vec<_> = bars
			.iter()
			.enumerate()
			.filter(|(j, _)| *j != i)
			.map(|(_, b)| b.downgrade())
			.collect();
		bar.connect_expanded_notify(move |b| {
			let others = others.iter().filter_map(gtk::glib::WeakRef::upgrade);
			if b.is_expanded() {
				others.for_each(|o| o.set_expanded(false));
			} else if !others.into_iter().any(|o| o.is_expanded()) {
				b.set_expanded(true);
			}
			b.set_vexpand(b.is_expanded());
		});
	}
}
