//! Math boxes that define variables.

use super::*;

/// `a:=5` in a math box is the problem's variable, saved with it. A box that defines from it follows on every page,
/// one that defines from itself runs only on Enter, and drawing the page keeps a newer value.
pub(super) fn editor_notes_box_defines(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if !giac("editor_notes_box_defines") {
		return Ok(());
	}
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	focus_main(c)?;
	let value = |t: &DocTab, name: &str| -> Option<String> {
		let doc = t.doc.borrow();
		let vars = doc.problem(0).ok()?.variables();
		vars.into_iter().find(|v| v.name == name).map(|v| v.value)
	};
	let is = |t: &DocTab, want: &[(&str, &str)]| -> Result<(), String> {
		c.wait("variables", || {
			want.iter().all(|(n, v)| value(t, n).as_deref() == Some(*v))
		})
		.map_err(|e| {
			let have: Vec<_> = want.iter().map(|(n, _)| (*n, value(t, n))).collect();
			format!("{e}: {have:?}, want {want:?}")
		})
	};
	let v = t.notes_view().ok_or("notes")?;
	let enter = |text: &str| -> Result<(), String> {
		let b = v.buffer();
		b.place_cursor(&b.end_iter());
		let m = v.insert_math_box().ok_or("no math box")?;
		m.set_text(text);
		m.grab_focus();
		let n = v.math_boxes().len();
		c.h.xdotool(&["key", "Return"])?;
		c.wait("result", || v.results().len() == n)
			.map_err(|e| format!("{text}: {e}"))
	};
	enter("a:=5")?;
	is(&t, &[("a", "5")])?;
	for text in ["b:=a+1", "n:=1", "n:=n+a", "Define f(x)=a*x", "b*2", "f(3)"] {
		enter(text)?;
	}
	is(&t, &[("b", "6"), ("n", "6"), ("f", "a*x")])?;
	c.wait("results", || v.results() == ["5", "6", "1", "6", "Done", "12", "15"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	c.h.shot("notes-defines.png")?;
	// A new value from the Calculator: b follows, the box that counts up does not.
	t.insert_page();
	t.insert_app(NewApp::Calculator);
	c.wait("page 1.2", || t.calc_view().is_some())?;
	calc_type(c, "a:=10", false)?;
	is(&t, &[("a", "10"), ("b", "11"), ("n", "6")])?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Notes page again", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	c.wait("the boxes show the new values", || {
		v.results().get(3..) == Some(&["6", "Done", "22", "30"].map(str::to_owned)[..])
	})
	.map_err(|e| format!("{e}: {:?}", v.results()))?;
	is(&t, &[("a", "10"), ("b", "11"), ("n", "6")])?;
	keep_sample(&t, "notes-defines")?;
	let path = c.docs.join("Defines.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page reopened", || t.notes_view().is_some())?;
	is(&t, &[("a", "10"), ("b", "11"), ("n", "6")])?;
	check(!t.dirty(), || "opening the page changed the document".into())?;
	// TI's notice for a command that a math box does not run; the variable stays unlocked.
	let v = t.notes_view().ok_or("notes again")?;
	let m = v.math_boxes().into_iter().next().ok_or("no box")?;
	m.set_text("Lock b");
	m.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	let says = c.h.answer("Error", "OK")?;
	check(says.contains("Lock or Unlock"), || says)?;
	drop((m, v));
	w.activate("undo");
	is(&t, &[("b", "11")])?;
	w.activate("close-document");
	c.wait("closed again", || w.document_titles().len() == open)
}
