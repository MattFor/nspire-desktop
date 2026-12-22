//! GUI cases for the question types answered in boxes, and for boxes in an open response.

use gtk::prelude::*;
use nspire_desktop::ui::question::{CORRECT, INCORRECT, QuestionView};
use nspire_doc::apps::{Answer, App, Question};
use nspire_doc::{Document, PageId, PaneId};

use super::apps::{card, r2d};
use super::{Ctx, Test, check, tab};

pub const TESTS: &[(&str, Test)] = &[
	("question_boxes", question_boxes),
	("question_open_boxes", question_open_boxes),
	("question_drop_points", question_drop_points),
];

/// Opens a self-check document of `bodies`, one question a page; `test` gets a call that shows a page.
fn on_questions(
	c: &Ctx,
	name: &str,
	bodies: &[String],
	test: impl FnOnce(
		&nspire_desktop::ui::editor::DocTab,
		&dyn Fn(usize) -> Result<QuestionView, String>,
	) -> Result<(), String>,
) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let mut pkg = nspire_tns::Package::read(&nspire_tns::notes("", "x").unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
	let cards: String = bodies.iter().map(|b| card(true, 11, b)).collect();
	// The problem gives x a value, which a check of 5x against x² must not use.
	let xml = format!(
		"<?xml version=\"1.0\" encoding=\"UTF-8\" ?><prob xmlns=\"urn:TI.Problem\" ver=\"1.0\" pbname=\"\"><sym>\
		 <e t=\"3\" f=\"0\" c=\"0\"><n>x</n><v>5</v></e></sym>{cards}</prob>"
	);
	let header = e.cipher_header();
	e.set_xml(&xml, header).unwrap();
	let path = c.docs.join(name);
	std::fs::write(&path, pkg.write().unwrap()).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("Question document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let show = |page: usize| -> Result<QuestionView, String> {
		t.go_to(PageId { problem: 0, page });
		let title = format!("Question {page}");
		c.wait("the page", || {
			t.question_view().is_some_and(|v| v.prompt.text() == title)
		})?;
		t.question_view().ok_or_else(|| "no Question view".into())
	};
	test(&t, &show)?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

fn stored(d: &Document, page: usize) -> Option<Question> {
	let id = PaneId {
		problem: 0,
		page,
		pane: 0,
	};
	match d.pane(id).and_then(|p| p.app()) {
		Ok(App::Question(q)) => Some(q),
		_ => None,
	}
}

/// A Drop Points question: a click on its graph fills the next point, a click with all of them set moves the nearest
/// one, and the boxes still take typed values.
fn question_drop_points(c: &Ctx) -> Result<(), String> {
	let body = format!(
		"<qn:coor type=\"2\" prev=\"0\" show=\"1\" eqve=\"0\"><qn:mtxt>{}</qn:mtxt><qn:crct><qn:crcp>point(3,4)\
		 </qn:crcp><qn:crcp>point(-5,0)</qn:crcp></qn:crct></qn:coor>",
		r2d("Question 0")
	);
	on_questions(c, "zzquestion-drop.tns", &[body], |t, show| {
		let v = show(0)?;
		let graph = v.graph.clone().ok_or("no graph")?;
		let response = || stored(&t.doc.borrow(), 0).and_then(|q| q.response).unwrap_or_default();
		let click = |x: f32, y: f32| -> Result<(), String> {
			let (w, h) = (graph.width() as f32, graph.height() as f32);
			let at = gtk::graphene::Point::new((x / 10.0 + 1.0) * w / 2.0, (1.0 - y / 10.0) * h / 2.0);
			let p = graph.compute_point(&c.w.win, &at).ok_or("graph position")?;
			let [x, y] = [p.x(), p.y()].map(|v| v.round().to_string());
			c.h.xdotool(&["mousemove", &x, &y, "click", "1"]).map(|_| ())
		};
		for (x, y, want) in [
			(3.2, 3.8, "point(3,4);point(_,_)"),
			(-4.8, 1.1, "point(3,4);point(\u{2212}5,1)"),
			(-5.1, 0.2, "point(3,4);point(\u{2212}5,0)"),
		] {
			click(x, y)?;
			c.wait("the dropped point", || response() == want)
				.map_err(|e| format!("{e}: {}, not {want}", response()))?;
		}
		c.h.shot("question-drop-points.png")?;
		c.w.activate_with("question-menu", "check");
		let (_, text) = c.h.dialog("Check Answer", 60)?;
		check(text.contains(CORRECT), || text.clone())?;
		c.h.answer("Check Answer", "OK")?;
		v.fields[0].set_text("1/2");
		v.flush();
		check(response() == "point(1/2,4);point(\u{2212}5,0)", response)
	})
}

/// Expression, number, equation, point and list questions: answers typed into their boxes are stored as TI saves
/// them, Check Answer compares them, and Clear Answers empties them.
fn question_boxes(c: &Ctx) -> Result<(), String> {
	let q = |page: usize| r2d(&format!("Question {page}"));
	let crct = |list: &[&str]| -> String { list.iter().map(|x| format!("<qn:crct>{x}</qn:crct>")).collect() };
	let bodies = [
		format!(
			"<qn:expn type=\"1\" sywk=\"0\" stno=\"0\" eval=\"1\" eqve=\"1\"><qn:mtxt>{}</qn:mtxt>{}</qn:expn>",
			q(0),
			crct(&["<qn:xact>expression(x^2+2*x+1)</qn:xact>"])
		),
		format!(
			"<qn:expn type=\"1\" sywk=\"1\" stno=\"2\" eval=\"3\" eqve=\"0\"><qn:mtxt>{}</qn:mtxt>{}</qn:expn>",
			q(1),
			crct(&["<qn:tolr>value(5);tolerance(0.1)</qn:tolr>"])
		),
		format!(
			"<qn:equa type=\"1\" sywk=\"0\" prev=\"0\" stno=\"0\" eqno=\"2\" eqve=\"1\"><qn:mtxt>{}</qn:mtxt>{}</qn:equa>",
			q(2),
			crct(&[
				"<qn:xact>equation(y=2*x)</qn:xact>",
				"<qn:xact>equation(y=(x+1)^2)</qn:xact>"
			])
		),
		format!(
			"<qn:coor type=\"1\" prev=\"0\" show=\"1\" eqve=\"0\"><qn:mtxt>{}</qn:mtxt>{}</qn:coor>",
			q(3),
			crct(&["<qn:crcp>point(1,2)</qn:crcp>"])
		),
		// The teacher named the first list only.
		format!(
			"<qn:list nlst=\"2\"><qn:mtxt>{}</qn:mtxt></qn:list><qn:srsp><qn:frsp>list({{}},\"Organ\");list({{}},\"\")\
			 </qn:frsp></qn:srsp>",
			q(4)
		),
	];
	on_questions(c, "zzquestion-boxes.tns", &bodies, |t, show| {
		let w = &c.w;
		let response = |page: usize| {
			stored(&t.doc.borrow(), page)
				.and_then(|q| q.response)
				.unwrap_or_default()
		};
		let is = |page: usize, want: &str| {
			let got = response(page);
			check(got == want, || format!("page {page}: {got}, not {want}"))
		};
		let verdict = |title: &str| -> Result<(), String> {
			w.activate_with("question-menu", "check");
			let (_, text) = c.h.dialog("Check Answer", 60)?;
			check(text.contains(title), || format!("{text}, not {title}"))
		};

		let v = show(0)?;
		check(v.fields.len() == 1 && !v.can_check(), || {
			format!("{} boxes", v.fields.len())
		})?;
		v.focus();
		c.h.xdotool(&["type", "(x+1)*(x+1)"])?;
		c.h.xdotool(&["key", "Return"])?;
		c.wait("stored on Enter", || response(0) == "expression((x+1)*(x+1))")?;
		verdict(CORRECT)?;
		c.h.answer("Check Answer", "OK")?;
		// Right only for the x of the problem.
		v.fields[0].set_text("36");
		verdict(INCORRECT)?;
		c.h.answer("Check Answer", "Show Correct Answer")?;
		check(v.shown.label() == "Correct Answer: x^2+2*x+1", || {
			v.shown.label().into()
		})?;
		c.h.shot("question-expression.png")?;
		is(0, "expression(36)")?;
		// Half an expression stays on the page and out of the document.
		v.fields[0].set_text("2*(x");
		v.flush();
		check(v.shown.label().starts_with("Not saved"), || v.shown.label().into())?;
		is(0, "expression(36)")?;
		v.fields[0].set_text("36");
		v.flush();

		let v = show(1)?;
		check(v.fields.len() == 4 && !v.fields[0].is_editable(), || {
			format!("{} boxes", v.fields.len())
		})?;
		v.fields[1].set_text("10/2");
		v.fields[3].set_text("4.95");
		v.flush();
		is(1, "promptexpression();steps({10/2});expression(4.95)")?;
		verdict(CORRECT)?;
		c.h.answer("Check Answer", "OK")?;
		c.h.shot("question-work.png")?;

		let v = show(2)?;
		v.fields[0].set_text("x^2+2x+1");
		v.fields[1].set_text("y=(x");
		v.flush();
		// The complete answer is stored, the other one stays in its box.
		is(2, "equation(y=x^2+2*x+1);equation(y=_)")?;
		check(v.shown.is_visible() && v.fields[1].text() == "y=(x", || {
			v.fields[1].text()
		})?;
		v.fields[1].set_text("y=x+x");
		v.flush();
		is(2, "equation(y=x^2+2*x+1);equation(y=x+x)")?;
		verdict(CORRECT)?;
		c.h.answer("Check Answer", "OK")?;
		c.h.shot("question-equation.png")?;

		let v = show(3)?;
		v.fields[0].set_text("1");
		v.fields[1].set_text("2.5");
		v.flush();
		is(3, "point(1,2.5)")?;
		verdict(INCORRECT)?;
		c.h.answer("Check Answer", "Try Again")?;
		c.h.shot("question-point.png")?;

		let v = show(4)?;
		v.fields[0].set_text("1,2,3");
		v.flush();
		is(4, "list({1,2,3},\"Organ\");list({},\"\")")?;
		let name = |i: usize| -> Option<String> {
			let l = v.fields[i].prev_sibling()?.downcast::<gtk::Label>().ok()?;
			Some(l.text().into())
		};
		let names = [name(0), name(1)];
		check(names == [Some("Organ".into()), Some("list2".into())], || {
			format!("{names:?}")
		})?;
		c.h.shot("question-lists.png")?;
		w.activate_with("question-menu", "clear");
		c.wait("cleared", || response(4) == "list({},\"Organ\");list({},\"\")")?;
		let v = show(4)?;
		check(v.fields.iter().all(|f| f.text().is_empty()), || {
			"a list is still there".into()
		})?;
		w.activate("undo");
		c.wait("undo", || response(4).starts_with("list({1,2,3}"))
	})
}

/// Insert ▸ Expression Box and Chem Box in an open response, and a chemistry answer with its subscripts.
fn question_open_boxes(c: &Ctx) -> Result<(), String> {
	let bodies = [
		format!(
			"<qn:open case=\"0\"><qn:mtxt>{}</qn:mtxt><qn:rstr>text(\"\")</qn:rstr><qn:rsft>text(\"\")</qn:rsft></qn:open>",
			r2d("Question 0")
		),
		format!(
			"<qn:chem><qn:mtxt>{}</qn:mtxt><qn:crct><qn:xact>chemistry(\"H2O\")</qn:xact></qn:crct></qn:chem>",
			r2d("Question 1")
		),
	];
	on_questions(c, "zzquestion-open.tns", &bodies, |t, show| {
		let w = &c.w;
		let response = |page: usize| {
			stored(&t.doc.borrow(), page)
				.and_then(|q| q.response)
				.unwrap_or_default()
		};
		let v = show(0)?;
		v.focus();
		let typed = |keys: &str, now: &str| {
			c.h.xdotool(&["type", keys])?;
			let answer = || match v.answer() {
				Some(Answer::Text(t)) => t,
				_ => String::new(),
			};
			c.wait(keys, || answer() == now)
				.map_err(|e| format!("{e}: {}", answer()))
		};
		typed("so ", "so ")?;
		w.activate_with("question-menu", "expression-box");
		typed("x^2", "so \\0el {x^2}")?;
		let view = v.text.clone().ok_or("no text box")?;
		view.grab_focus();
		view.buffer().place_cursor(&view.buffer().end_iter());
		typed(" of ", "so \\0el {x^2} of ")?;
		w.activate_with("question-menu", "chem-box");
		typed("H2O", "so \\0el {x^2} of \\chem {H\u{2082}O}")?;
		c.h.shot("question-open-boxes.png")?;
		v.flush();
		let want = "text(\"so \\0el {x^2} of \\chem {H\u{2082}O}\")";
		check(response(0) == want, || response(0))?;

		// Another page and back: the boxes are there again, and nothing is stored anew.
		let v = show(1)?;
		v.focus();
		c.h.xdotool(&["type", "H2O"])?;
		c.wait("subscript", || {
			v.chem.as_ref().is_some_and(|e| e.text() == "H\u{2082}O")
		})?;
		w.activate_with("question-menu", "check");
		c.h.answer("Check Answer", "OK")?;
		check(response(1) == "chemistry(\"H\u{2082}O\")", || response(1))?;
		let v = show(0)?;
		let undo = t.doc.borrow().can_undo();
		v.flush();
		check(response(0) == want && t.doc.borrow().can_undo() == undo, || response(0))?;
		let view = v.text.clone().ok_or("no text box")?;
		check(view.first_child().is_some(), || "the boxes are gone".into())
	})
}
