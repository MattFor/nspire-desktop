//! Graph Entry/Edit ▸ Sequence.

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// `u1(n)=` over `Initial Terms:=` and `1≤n≤99 nstep=1`: a recursive sequence is drawn as dots, traced from term to
/// term, hidden with its box, redefined in place and undone. TI's messages refuse what it cannot plot.
pub fn editor_graphs_sequence(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join("graphs-sequence.tns");
	let doc = Document::new(NewApp::Graphs);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let view = || t.graphs_view().ok_or_else(|| "no Graphs view".to_owned());
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let stored = || match t.doc.borrow().pane(PANE).and_then(|p| p.app()) {
		Ok(App::Graphs(g)) => g.sequences,
		_ => Vec::new(),
	};
	let terms = |name: &str| view().ok().and_then(|v| v.sequence_terms(name)).unwrap_or_default();
	menu("sequence")?;
	let v = view()?;
	c.wait("sequence entry", || v.entry_shown() && v.prompt.label() == "u1(n)=")?;
	check(v.prompt2.label() == "Initial Terms:=", || v.prompt2.label().to_string())?;
	let range: Vec<String> = v.range_fields.iter().map(|f| f.text().to_string()).collect();
	check(range == ["1", "99", "1"], || format!("{range:?}"))?;
	focus_main(c)?;
	// The first row's Down goes to the initial terms; Enter there plots.
	v.entry.set_text("u1(n-1)+u1(n-2)");
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Down", "1", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Too few initial terms"), || said.clone())?;
	v.entry.set_text("0.5*u1(n-1)+3");
	v.entry2.grab_focus();
	focus_main(c)?;
	c.h.shot("graphs-sequence-entry.png")?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("u1 drawn", || {
		terms("u1").get(..3) == Some(&[(1.0, 1.0), (2.0, 3.5), (3.0, 4.75)]) && terms("u1").len() == 99
	})
	.map_err(|e| format!("{e}: {:?}", terms("u1")))?;
	check(!v.entry_shown(), || "Enter hides the entry line".into())?;
	let s = stored();
	check(
		s.len() == 1 && s[0].initial == ["1"] && s[0].range == [1, 99, 1] && s[0].visible,
		|| format!("{s:?}"),
	)?;
	// A second one uses the first.
	menu("sequence")?;
	c.wait("u2", || v.prompt.label() == "u2(n)=")?;
	v.entry.set_text("u1(n)-n");
	v.range_fields[1].set_text("5");
	v.range_fields[2].set_text("2");
	v.range_fields[2].grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("u2 drawn", || terms("u2") == [(1.0, 0.0), (3.0, 1.75), (5.0, 0.6875)])
		.map_err(|e| format!("{e}: {:?}", terms("u2")))?;
	c.h.pump(150);
	c.h.shot("graphs-sequence.png")?;
	// Trace goes from term to term.
	menu("graph-trace")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Right", "Right"])?;
	c.wait("traced", || {
		view().is_ok_and(|v| {
			v.trace_text()
				.is_some_and(|t| t.starts_with("u1:") && t.ends_with("4.75 ), n= 3"))
		})
	})
	.map_err(|e| format!("{e}: {:?}", view().ok().and_then(|v| v.trace_text())))?;
	c.h.shot("graphs-sequence-trace.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	// Its box hides it; Up from the next free slot steps back to it.
	menu("sequence")?;
	c.wait("u3", || v.entry_shown() && v.prompt.label() == "u3(n)=")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Up", "Up"])?;
	c.wait("u1 back", || v.prompt.label() == "u1(n)=" && v.check.is_active())?;
	check(v.entry2.text() == "1", || v.entry2.text())?;
	v.check.set_active(false);
	c.wait("u1 hidden", || {
		stored().first().is_some_and(|s| !s.visible) && terms("u1").is_empty()
	})?;
	v.check.set_active(true);
	v.entry2.set_text("{2}");
	v.entry2.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Invalid initial terms"), || said.clone())?;
	v.entry2.set_text("2");
	v.entry2.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("redefined", || {
		stored().first().is_some_and(|s| s.initial == ["2"]) && terms("u1").get(1) == Some(&(2.0, 4.0))
	})
	.map_err(|e| format!("{e}: {:?}", stored()))?;
	check(stored().len() == 2, || "redefined in place".into())?;
	w.activate("undo");
	c.wait("undone", || stored().first().is_some_and(|s| s.initial == ["1"]))?;
	custom(c, &t)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Sequence ▸ Custom: `p1` with `x←u1` over `y←u2` is a dot per n, traced and hidden as a sequence is. Anything but a
/// sequence's name is refused with TI's words.
fn custom(c: &Ctx, t: &nspire_desktop::ui::editor::DocTab) -> Result<(), String> {
	let v = t.graphs_view().ok_or("no Graphs view")?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&c.w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	menu("sequence-custom")?;
	c.wait("Custom entry", || {
		v.entry_shown() && v.prompt.label() == "p1  x←" && v.prompt2.label() == "y←"
	})?;
	focus_main(c)?;
	v.entry.set_text("u1(n-1)");
	v.entry.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.h.pump(100);
	c.h.xdotool(&["type", "u2(n)"])?;
	c.h.xdotool(&["key", "Return"])?;
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("Choose a sequence name from the VAR menu"), || {
		said.clone()
	})?;
	v.entry.set_text("u1");
	v.entry2.grab_focus();
	focus_main(c)?;
	c.h.shot("graphs-custom-entry.png")?;
	c.h.xdotool(&["key", "Return"])?;
	// u2 has its terms at n = 1, 3 and 5 only as drawn; the pair takes every n both rules reach.
	c.wait("p1 drawn", || {
		v.sequence_terms("p1")
			.is_some_and(|p| p.get(..3) == Some(&[(1.0, 0.0), (3.5, 1.5), (4.75, 1.75)]))
	})
	.map_err(|e| format!("{e}: {:?}", v.sequence_terms("p1")))?;
	menu("graph-trace")?;
	focus_main(c)?;
	c.h.xdotool(&["key", "Up"])?;
	c.h.pump(60);
	for _ in 0..4 {
		if v.trace_text().is_some_and(|t| t.starts_with("p1:")) {
			break;
		}
		c.h.xdotool(&["key", "Up"])?;
		c.h.pump(60);
	}
	c.wait("p1 traced", || v.trace_text().is_some_and(|t| t.starts_with("p1:")))
		.map_err(|e| format!("{e}: {:?}", v.trace_text()))?;
	c.h.xdotool(&["key", "Right"])?;
	c.h.pump(100);
	c.h.shot("graphs-custom.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	Ok(())
}
