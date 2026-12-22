//! Wrap expressions of a math box.

use super::*;
use nspire_doc::apps::{MathBox, NotesEdit, Paragraph};

/// A long math box goes on in the next line inside the page, its result under it; with Wrap expressions off it
/// stays on one line.
pub(super) fn editor_notes_wrap(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let sum = (1..=40).map(|n| n.to_string()).collect::<Vec<_>>().join("+");
	let node = nspire_math::parse(&sum).map_err(|e| format!("{e:?}"))?;
	let short = nspire_math::parse("1/3").map_err(|e| format!("{e:?}"))?;
	let wrapped = MathBox::from_text(&sum).with_result(&node, &node, false);
	let boxes = [
		wrapped.clone(),
		wrapped.with_setting("wrap", "false"),
		MathBox::from_text("1/3").with_result(&short, &short, false),
	];
	for (index, m) in boxes.into_iter().enumerate() {
		let edit = NotesEdit::InsertParagraph {
			index,
			paragraph: Paragraph::new(vec![Inline::Math(m)]),
		};
		let pane = t.active_pane();
		check(t.apply(Edit::Notes { pane, edit }), || format!("no box {index}"))?;
	}
	t.render();
	let v = t.notes_view().ok_or("notes")?;
	c.wait("three boxes", || v.math_boxes().len() == 3)?;
	let sizes = || -> Vec<(i32, i32)> {
		let boxes = v.math_boxes();
		let frames = boxes.iter().filter_map(|m| m.parent());
		frames.map(|p| (p.width(), p.height())).collect()
	};
	let page = || v.view.width();
	c.wait("wrapped boxes", || {
		let s = sizes();
		s.len() == 3 && s[0].0 > page() / 2 && s[0].0 <= page() && s[0].1 > 4 * s[2].1 / 2
	})
	.map_err(|e| format!("{e}: {:?} on a page of {}", sizes(), page()))?;
	c.h.shot("notes-wrap.png")?;
	check(sizes()[1].0 > page(), || format!("one line: {:?}", sizes()))?;
	// The result stands under the input.
	let m = v.math_boxes()[0].clone();
	let below = m
		.next_sibling()
		.and_then(|r| r.compute_point(&m, &gtk::graphene::Point::new(0.0, 0.0)));
	check(below.is_some_and(|p| p.y() >= m.height() as f32), || {
		format!("{below:?}")
	})?;
	// A short text is on one line again, and a page of another width wraps anew.
	let tall = sizes()[0].1;
	m.set_text("1+2");
	c.wait("a low box", || sizes()[0].1 < tall)?;
	m.set_text(&sum);
	c.h.pump(300);
	// Down goes to the next line of the box, and leaves it from the last one.
	focus_main(c)?;
	m.grab_focus();
	c.h.xdotool(&["key", "Home", "Down"])?;
	let caret = || m.editor().caret().pos;
	c.wait("the second line", || caret() > 10)
		.map_err(|e| format!("{e}: caret at {}", caret()))?;
	check(m.has_focus(), || "Down left the box".into())?;
	c.h.shot("notes-wrap-caret.png")?;
	c.h.xdotool(&["key", "ctrl+a"])?;
	c.h.pump(200);
	c.h.shot("notes-wrap-selected.png")?;
	let handheld = sizes()[0];
	t.set_preview(nspire_doc::PageSize::Computer);
	c.wait("the other width", || {
		let s = sizes();
		s[0].0 <= page() && s[0] != handheld
	})
	.map_err(|e| format!("{e}: {:?} on a page of {}, before {handheld:?}", sizes(), page()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
