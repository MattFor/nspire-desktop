//! GUI case for Trace ▸ Trace All on a Graphs page.

use gtk::prelude::*;
use nspire_doc::apps::GraphsEdit;
use nspire_doc::{Document, Edit, NewApp, PaneId};

use crate::{Ctx, check, focus_main, tab};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// f1 = sin(x) and f2 = 0.5; Trace All puts a point on both at one x and lists both, as TI (session I): Right
/// gives `f1: ( 0.3 , 0.2955 )` over `f2: ( 0.3 , 0.5 )`; Escape ends it.
pub fn editor_graphs_trace_all(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("graphs-trace-all.tns");
	let mut doc = Document::new(NewApp::Graphs);
	for (name, expr) in [("f1", "sin(x)"), ("f2", "0.5")] {
		doc.apply(Edit::Graphs {
			pane: PANE,
			edit: GraphsEdit::SetFunction {
				name: name.into(),
				expr: nspire_math::parse(expr).map_err(|e| e.to_string())?,
			},
		})
		.map_err(|e| e.to_string())?;
	}
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Graphs view", || t.graphs_view().is_some())?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
	c.wait("compiled", || v.values_at(0.0).iter().all(|f| f.2.is_some()))?;
	gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&"trace-all".to_variant()))
		.map_err(|e| e.to_string())?;
	let text = || v.trace_text().unwrap_or_default();
	c.wait("both graphs traced", || {
		let t = text();
		t.starts_with("f1: ( 0") && t.contains("\nf2: ( 0") && t.ends_with(", 0.5 )")
	})
	.map_err(|e| format!("{e}; {:?}", text()))?;
	v.area.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Right"])?;
	c.wait("Right by the trace step", || {
		text() == "f1: ( 0.3 , 0.2955 )\nf2: ( 0.3 , 0.5 )"
	})
	.map_err(|e| format!("{e}; {:?}", text()))?;
	c.h.pump(200);
	c.h.shot("graphs-trace-all.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("trace ended", || v.trace_text().is_none())?;
	check(!t.dirty(), || "Trace All changes nothing in the document".into())?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}
