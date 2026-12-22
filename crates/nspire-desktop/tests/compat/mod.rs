//! GUI case for the TI compatibility mode.

use super::*;

/// The case of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("ti_compatibility_mode", ti_compatibility_mode),
	("ti_compatibility_sheet", ti_compatibility_sheet),
];

/// A spreadsheet calculates again when the mode changes, on a page that is not shown too, and keeps its random numbers.
fn ti_compatibility_sheet(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::{App, Cell, ListsEdit};
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Lists);
	let pane = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	for (row, formula, data) in [
		(1, "=poissCdf(100000,99990,100010)", "0.026488"),
		(2, "=a1+1", "1.026488"),
		(3, "=randInt(1,6)", "77"),
	] {
		let (formula, data) = (formula.to_owned(), data.to_owned());
		let cell = Cell { row, formula, data };
		let edit = ListsEdit::SetCell { column: 0, cell };
		check(t.apply(Edit::Lists { pane, edit }), || format!("cell {row}"))?;
	}
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let cells = || -> Vec<String> {
		let doc = t.doc.borrow();
		match doc.pane(pane).and_then(|p| p.app()) {
			Ok(App::Lists(s)) => s.columns[0].cells.iter().map(|c| c.data.clone()).collect(),
			_ => Vec::new(),
		}
	};
	let holds = |want: [&str; 3]| cells().iter().zip(want).all(|(c, w)| c.starts_with(w));
	let turned = |on: bool, want: [&str; 3]| {
		w.set_ti_compatibility(on);
		c.wait("the values", || holds(want))
			.map_err(|e| format!("{e} with the mode {on}: {:?}", cells()))
	};
	let r = turned(true, ["0.0193", "1.0193", "77"]).and_then(|()| turned(false, ["0.026488", "1.026488", "77"]));
	w.set_ti_compatibility(false);
	r?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Preferences ▸ Advanced ▸ TI compatibility mode, by the keyboard: off at first, on with a notice in the status bar
/// that opens Preferences, and the open page calculates again while the document stays unchanged.
fn ti_compatibility_mode(c: &Ctx) -> Result<(), String> {
	let r = both_states(c);
	// The switch is one for the process: the cases after this one need it off.
	c.w.set_ti_compatibility(false);
	r
}

fn both_states(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let root = w.win.upcast_ref::<gtk::Widget>();
	let notice = find_named(root, "status-ti-compatibility").ok_or("no notice")?;
	check(!notice.is_mapped(), || "the mode is on at the start".into())?;
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.insert_math_box().ok_or("no math box")?;
	c.h.pump(200);
	let results = |t: &DocTab| t.notes_view().map(|v| v.results().join("\n")).unwrap_or_default();
	c.h.xdotool(&["type", "--delay", "20", "poissCdf(100000,99990,100010)"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the right answer", || results(&t).contains("0.026488"))
		.map_err(|e| format!("{e}: {}", results(&t)))?;
	let path = c.docs.join("compat.tns");
	t.save_to(&path)?;
	let toggle = || -> Result<gtk::Window, String> {
		let (dlg, text) = c.h.dialog("Preferences", 10)?;
		check(
			text.contains("Advanced") && text.contains("Some answers are then wrong."),
			|| text.clone(),
		)?;
		let switch = find_named(dlg.upcast_ref(), "ti-compatibility").ok_or("no switch")?;
		c.h.focus(&dlg)?;
		// Tab goes there; Space turns it.
		for _ in 0..20 {
			if switch.has_focus() {
				break;
			}
			c.h.xdotool(&["key", "Tab"])?;
			c.h.pump(50);
		}
		check(switch.has_focus(), || "Tab does not reach the switch".into())?;
		c.h.xdotool(&["key", "space"])?;
		Ok(dlg)
	};
	w.activate("preferences");
	let dlg = toggle()?;
	c.wait("notice", || notice.is_mapped())?;
	c.h.shot("compat-1-preferences.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("closed", || !dlg.is_visible())?;
	c.wait("TI's answer", || results(&t).contains("0.0193"))
		.map_err(|e| format!("{e}: {}", results(&t)))?;
	check(!w.document_titles().iter().any(|n| n.starts_with('*')), || {
		format!("marked as changed: {:?}", w.document_titles())
	})?;
	check(w.config.borrow().ti_compatibility(), || "not kept".into())?;
	c.h.shot("compat-2-page.png")?;
	// The Exact item of the Mode menu, as TI inserts it and as it works.
	let exact = |want: &str| -> Result<(), String> {
		let mut e = nspire_math::edit::Editor::default();
		nspire_desktop::model::calcmenu::apply(&mut e, "setMode(5,3)▮");
		check(e.text() == want, || e.text())
	};
	exact("setMode(5,4)")?;
	// The notice opens Preferences, by the keyboard too.
	focus_main(c)?;
	check(notice.grab_focus(), || "the notice takes no keyboard".into())?;
	c.h.xdotool(&["key", "Return"])?;
	let dlg = toggle()?;
	c.wait("no notice", || !notice.is_mapped())?;
	c.h.xdotool(&["key", "Escape"])?;
	c.wait("closed", || !dlg.is_visible())?;
	c.wait("the right answer again", || results(&t).contains("0.026488"))
		.map_err(|e| format!("{e}: {}", results(&t)))?;
	exact("setMode(5,3)")?;
	w.activate("close-document");
	if c.h.window("Save Document").is_some() {
		c.h.answer("Save Document", "No")?;
	}
	c.wait("closed", || w.document_titles().len() == open)
}
