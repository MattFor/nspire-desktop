//! Print and PDF hold what every page shows once its engine has answered.

use std::rc::Rc;

use nspire_doc::apps::GraphsEdit;
use nspire_link::Screenshot;

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[
	("print_waits_for_graphs", print_waits_for_graphs),
	("print_cancel", print_cancel),
];

/// The sheets of `t`, still in work.
fn printing(t: &DocTab) -> Rc<RefCell<Option<Vec<Screenshot>>>> {
	let got = Rc::new(RefCell::new(None));
	let (g, t) = (got.clone(), t.clone());
	glib::spawn_future_local(async move {
		let sheets = nspire_desktop::ui::print::sheets(&t).await;
		*g.borrow_mut() = Some(sheets.into_iter().map(|(_, s)| s).collect());
	});
	got
}

/// Three problems, each with a Graphs page of its own `f1`, opened and never looked at.
pub(super) fn graphs(c: &Ctx, name: &str) -> Result<DocTab, String> {
	let mut doc = Document::new(NewApp::Graphs);
	for (problem, body) in ["x^2", "2*x", "4*sin(x)"].iter().enumerate() {
		if problem > 0 {
			let app = Some(NewApp::Graphs);
			doc.apply(Edit::AddProblem { at: problem, app })
				.map_err(|e| e.to_string())?;
		}
		let expr = nspire_math::parse(body).map_err(|e| e.to_string())?;
		let edit = GraphsEdit::SetFunction {
			name: "f1".into(),
			expr,
		};
		let pane = PaneId {
			problem,
			page: 0,
			pane: 0,
		};
		doc.apply(Edit::Graphs { pane, edit }).map_err(|e| e.to_string())?;
	}
	let path = c.docs.join(name);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let open = c.w.tabs().len();
	c.w.open_computer_document(path);
	c.wait("a new tab", || c.w.tabs().len() == open + 1)?;
	tab(c)
}

pub(super) fn close(c: &Ctx) -> Result<(), String> {
	let open = c.w.tabs().len();
	c.w.activate("close-document");
	c.wait("closed", || c.w.tabs().len() + 1 == open)
}

/// The engine of `problem` has work for `ms`.
fn occupy(t: &DocTab, problem: usize, ms: u64) {
	let cas = t.cas(problem);
	glib::spawn_future_local(async move {
		cas.call(move |_| std::thread::sleep(Duration::from_millis(ms))).await;
	});
}

fn print_waits_for_graphs(c: &Ctx) -> Result<(), String> {
	let t = graphs(c, "print-graphs.tns")?;
	// The engine of the last page answers late: a dialog shows.
	occupy(&t, 2, 1500);
	let got = printing(&t);
	let (dialog, text) = c.h.dialog("Print", 20)?;
	c.h.shot("print-dialog.png")?;
	drop(dialog);
	c.wait("sheets", || got.borrow().is_some())?;
	check(text.contains("of 3"), || format!("the dialog says {text:?}"))?;
	check(c.h.window("Print").is_none(), || "the dialog stays open".into())?;
	let sheets = got.take().unwrap_or_default();
	// f1 is blue, all else on the page is grey.
	let blue: Vec<usize> = sheets
		.iter()
		.map(|s| s.rgb.chunks(3).filter(|p| p[2] > p[0].saturating_add(60)).count())
		.collect();
	check(blue.len() == 3 && blue.iter().all(|n| *n > 200), || {
		format!("blue pixels of the graph on each sheet: {blue:?}")
	})?;
	check(t.page().problem == 0, || format!("left on {:?}", t.page()))?;
	// Its label is blue too.
	let label = common::find_class(t.content.upcast_ref(), "graph-0000ff").ok_or("no label")?;
	t.content.add_css_class("paper");
	c.h.pump(200);
	let colour = label.color();
	t.content.remove_css_class("paper");
	check(colour.blue() > colour.red() + 0.5, || format!("the label is {colour}"))?;
	drop(t);
	close(c)
}

fn print_cancel(c: &Ctx) -> Result<(), String> {
	let t = graphs(c, "print-cancel.tns")?;
	occupy(&t, 1, 4000);
	let got = printing(&t);
	c.h.answer("Print", "Cancel")?;
	c.wait("the end", || got.borrow().is_some())?;
	let n = got.take().map_or(0, |s| s.len());
	check(n == 0, || format!("{n} sheets after Cancel"))?;
	check(t.page().problem == 0, || format!("left on {:?}", t.page()))?;
	check(!t.content.has_css_class("paper"), || "the page stays white".into())?;
	drop(t);
	close(c)?;
	// Many quick pages take long too: the dialog says so, and Escape ends it.
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	for _ in 0..40 {
		t.insert_page();
		t.insert_app(NewApp::Notes);
	}
	t.go_to(PageId { problem: 0, page: 3 });
	let got = printing(&t);
	let (dialog, text) = c.h.dialog("Print", 20)?;
	check(text.contains("Page "), || text.clone())?;
	c.h.pump(300);
	c.h.shot("print-long.png")?;
	c.h.focus(&dialog)?;
	drop(dialog);
	c.h.xdotool(&["key", "Escape"])?;
	c.h.wait("the end after Escape", 5, || got.borrow().is_some())?;
	let n = got.take().map_or(0, |s| s.len());
	check(n == 0 && t.page().page == 3, || {
		format!("{n} sheets, on {:?}", t.page())
	})?;
	drop(t);
	c.w.activate("close-document");
	c.h.answer("Save Document", "No").map(drop)
}
