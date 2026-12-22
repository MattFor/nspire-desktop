//! Attributes of each kind of graph: what the dialog offers, what the page draws and the file keeps.

use gtk::prelude::*;
use nspire_doc::apps::{App, Graphs, GraphsEdit};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Document, Edit, NewApp, PaneId};

use crate::common::find_button;
use crate::{Ctx, check, focus_main, tab};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// `a*x/4+3`, a line in t, a sequence and a scatter plot, with their variables.
fn page() -> Result<Document, String> {
	let body = |t: &str| nspire_math::parse(t).map_err(|e| e.to_string());
	let mut doc = Document::new(NewApp::Graphs);
	let vars = [
		("a", VarKind::Number, "2"),
		("l1", VarKind::List, "{-9,-8,-7}"),
		("l2", VarKind::List, "{-5,-4.5,-5}"),
	];
	for (name, kind, value) in vars {
		let variable = Variable::new(name, kind, value);
		doc.apply(Edit::SetVariable { problem: 0, variable })
			.map_err(|e| e.to_string())?;
	}
	let edits = [
		GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: body("a*x/4+3")?,
		},
		GraphsEdit::AddParametric {
			x: body("t-8")?,
			y: body("(-3)+a*t/4")?,
			range: [0.0, 6.0, 0.5],
			slot: None,
		},
		GraphsEdit::SetSequence {
			name: "u1".into(),
			expr: body("n/a-6")?,
			initial: Vec::new(),
			range: [1, 9, 1],
		},
		GraphsEdit::SetScatter {
			name: "s1".into(),
			x: "l1".into(),
			y: "l2".into(),
		},
	];
	for edit in edits {
		doc.apply(Edit::Graphs { pane: PANE, edit })
			.map_err(|e| e.to_string())?;
	}
	Ok(doc)
}

/// The cases of this file, a group of their own.
pub const TESTS: &[(&str, crate::Test)] = &[("graphs_attributes", graphs_attributes)];

fn graphs_attributes(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("graphs-attributes.tns");
	std::fs::write(&path, page()?.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let view = || t.graphs_view().ok_or("no Graphs view");
	let stored = || -> Result<Graphs, String> {
		match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => Ok(g),
			other => Err(format!("{other:?}")),
		}
	};
	c.wait("the terms", || {
		view().is_ok_and(|v| v.sequence_terms("u1").is_some_and(|t| t.len() == 9))
	})?;
	// The dialog of a function: the label `y=2*x/4+3`, and dots two apart.
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let label = |name: &str| view().ok().and_then(|v| v.label_text(name)).unwrap_or_default();
	check(label("f1") == "f1(x)=a*x/4+3", || label("f1"))?;
	menu("attributes")?;
	view()?.click_at(-6.0, 0.0);
	let (dlg, _) = c.h.dialog("Attributes", 10)?;
	let named = |name: &str| crate::find_named(dlg.upcast_ref(), name).ok_or_else(|| format!("no {name}"));
	let choose = |name: &str, at: u32| -> Result<(), String> {
		let drop = named(name)?.downcast::<gtk::DropDown>().map_err(|_| name.to_owned())?;
		drop.set_selected(at);
		Ok(())
	};
	check(!named("step-size")?.is_sensitive(), || "a line has no step".into())?;
	choose("label-style", 4)?;
	choose("label-parameters", 1)?;
	choose("graph", 1)?;
	c.h.shot("graphs-attributes-dialog.png")?;
	let step = named("step-size")?.downcast::<gtk::Entry>().map_err(|_| "step-size")?;
	check(step.is_sensitive(), || "a discrete graph has a step".into())?;
	let ok = || find_button(dlg.upcast_ref(), "OK").ok_or("no OK");
	step.set_text("0");
	ok()?.emit_clicked();
	c.h.answer("Error", "OK")?;
	let count = named("number-of-points")?
		.downcast::<gtk::Entry>()
		.map_err(|_| "number-of-points")?;
	count.set_text("4");
	check(step.text() == "4", || {
		format!("4 points are {} apart on a width of 20", step.text())
	})?;
	step.set_text("2");
	check(count.text() == "9", || format!("{} points 2 apart", count.text()))?;
	ok()?.emit_clicked();
	c.wait("the label", || label("f1") == "y=2*x/4+3")?;
	let look = |id: Option<u32>| {
		let looks = stored().map(|g| g.looks).unwrap_or_default();
		looks.into_iter().find(|l| Some(l.0) == id).map(|l| l.1)
	};
	let f1 = look(stored()?.functions[0].id).ok_or("f1 looks as before")?;
	check((f1.label, f1.values, f1.points, f1.step) == (4, true, 1, 2.0), || {
		format!("{f1:?}")
	})?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Escape"])?;
	// The others: dots with lines, a dot style, values in the label.
	let v = view()?;
	v.set_attributes("x1".into(), vec![("adsp", 2), ("alps", 1)], None);
	view()?.set_attributes("u1".into(), vec![("adst", 3), ("adct", 1), ("apst", 2)], None);
	view()?.set_attributes("s1".into(), vec![("adst", 9), ("adcn", 1)], None);
	c.wait("labels with values", || {
		label("x1").ends_with("y1(t)=−3+2*t/4)")
			&& view().is_ok_and(|v| v.sequence_terms("u1").is_some_and(|t| t.len() == 9))
	})
	.map_err(|e| format!("{e}: {:?}", label("x1")))?;
	check(stored()?.looks.len() == 4, || {
		format!("{:?}", stored().map(|g| g.looks))
	})?;
	c.h.pump(300);
	c.h.shot("graphs-attributes-looks.png")?;
	// The label follows the variable.
	t.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("a", VarKind::Number, "3"),
	});
	c.wait("the new value", || label("f1") == "y=3*x/4+3")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}
