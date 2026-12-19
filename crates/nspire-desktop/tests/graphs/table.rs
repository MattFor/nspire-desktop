//! GUI case for Table ▸ Split-screen Table (Ctrl+T) beside a Graphs page.

use gtk::prelude::*;
use nspire_doc::apps::GraphsEdit;
use nspire_doc::{Document, Edit, NewApp, PaneId};

use crate::{Ctx, activate_with, check, focus_main, tab};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// f1 = sin(x) on a page; Table ▸ Split-screen Table puts TI's function table beside it (x 0, 1, 2 …, f1's values)
/// as one undo step; a graph typed in the entry line gets its column; Ctrl+T removes the table again.
pub fn editor_graphs_table(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("graphs-table.tns");
	let mut doc = Document::new(NewApp::Graphs);
	doc.apply(Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: nspire_math::parse("sin(x)").map_err(|e| e.to_string())?,
		},
	})
	.map_err(|e| e.to_string())?;
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let rows = || t.graphs_view().map(|v| v.table_rows()).unwrap_or_default();
	let row = |i: usize| rows().get(i).cloned().unwrap_or_default();
	menu("split-table")?;
	c.wait("table beside the graph", || {
		t.pane_count() == 2 && row(3).starts_with("1.|0.84")
	})?;
	check(row(0) == "x|f1(x):=" && row(1) == "sin(x)" && row(2) == "0.|0.", || {
		format!("{:?}", rows())
	})?;
	c.h.pump(200);
	c.h.shot("graphs-table.png")?;
	// A graph typed in the entry line gets a column; Undo takes it away again.
	let v = t.graphs_view().ok_or("no Graphs view")?;
	v.show_entry(true, true);
	c.wait("entry line", || v.entry_shown() && v.prompt.label() == "f2(x)=")?;
	v.entry.set_text("x^2");
	v.entry.set_position(-1);
	v.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f2's column", || {
		row(0) == "x|f1(x):=|f2(x):=" && row(4).ends_with("|4.")
	})
	.map_err(|e| format!("{e}; {:?}", rows()))?;
	w.activate("undo");
	c.wait("f2's column gone", || row(0) == "x|f1(x):=")?;
	w.activate("undo");
	c.wait("table undone", || t.pane_count() == 1)?;
	w.activate("redo");
	c.wait("table redone", || t.pane_count() == 2 && row(3).starts_with("1.|0.84"))?;
	// The table pane takes TI's table menu (s8, K); Lists commands leave the function table alone.
	let g = t.graphs_view().ok_or("no Graphs view")?;
	t.set_active(1);
	c.wait("table pane active", || {
		t.active_kind() == Some(nspire_doc::AppKind::Lists)
	})?;
	let menu = t.tools_menu().ok_or("no menu")?;
	let labels = |m: &gtk::gio::MenuModel| -> Vec<String> {
		let mut out = Vec::new();
		let mut stack = vec![m.clone()];
		while let Some(m) = stack.pop() {
			for i in 0..m.n_items() {
				if let Some(l) = m.item_attribute_value(i, "label", Some(gtk::glib::VariantTy::STRING)) {
					out.extend(l.get::<String>());
				}
				for link in ["submenu", "section"] {
					stack.extend(m.item_link(i, link));
				}
			}
		}
		out
	};
	let all = labels(menu.upcast_ref());
	for want in ["Actions", "Resize", "Table", "Remove Table", "Edit Table Settings..."] {
		check(all.iter().any(|l| l == want), || format!("{want} in {all:?}"))?;
	}
	check(w.action_enabled("graphs-menu"), || "the table's menu is live".into())?;
	activate_with(c, "lists-menu", "fill")?;
	c.h.pump(200);
	let rows3 = || g.table_rows().get(3).cloned().unwrap_or_default();
	check(t.pane_count() == 2 && rows3().starts_with("1.|0.84"), || {
		format!("table after a Lists command: {:?}", g.table_rows())
	})?;
	t.set_active(0);
	// Ctrl+T on the page removes the table, one undo step.
	let v = t.graphs_view().ok_or("no Graphs view")?;
	v.area.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "ctrl+t"])?;
	c.wait("table removed", || t.pane_count() == 1)?;
	check(t.graphs_view().is_some_and(|v| v.table_rows().is_empty()), || {
		"no table rows".into()
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
