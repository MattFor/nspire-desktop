//! GUI cases for the question types answered in boxes, and for boxes in an open response.

use gtk::prelude::*;
use nspire_desktop::ui::question::{CORRECT, INCORRECT, QuestionView};
use nspire_doc::apps::{Answer, App, Question};
use nspire_doc::image::Image;
use nspire_doc::{Document, Edit, PageId, PaneId};

use super::apps::{card, r2d};
use super::{Ctx, Test, check, tab};

pub const TESTS: &[(&str, Test)] = &[
	("question_boxes", question_boxes),
	("question_open_boxes", question_open_boxes),
	("question_drop_points", question_drop_points),
	("question_image", question_image),
	("question_text_picture", question_text_picture),
	("question_colours", question_colours),
];

/// The picture of the image questions.
const PICTURE: &str = "0123456789ABCDEF0123456789ABCDEF.BMP";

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
	let mut doc = Document::open(&pkg.write().unwrap()).unwrap();
	let half = |x: usize| {
		if x < 20 {
			[90, 140, 200, 255]
		} else {
			[230, 200, 120, 255]
		}
	};
	let picture = Image {
		width: 40,
		height: 40,
		rgba: (0..1600).flat_map(|i| half(i % 40)).collect(),
	};
	doc.apply(Edit::SetFile {
		name: PICTURE.into(),
		data: Some(picture.to_bmp().unwrap()),
	})
	.unwrap();
	std::fs::write(&path, doc.save().unwrap()).map_err(|e| e.to_string())?;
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

/// The body of an image question with two places, in TI's form: `rfmtid` 1 takes one point, 2 several, 5 labels.
fn image_question(page: usize, rfmtid: u32) -> String {
	let empty = ["choice()", "choices({})", "", "", "text(\\\"\\\")\u{a6}text(\\\"\\\")"][rfmtid as usize - 1];
	let answers: String = [("cell", 1), ("root", 2)]
		.map(|(right, i)| {
			let at = format!("s[\"QuestionProperties\"][\"answers\"][{i}]");
			format!(
				"{at}={{}}\n{at}[\"correctAnswer\"]=\"{right}\"\n{at}[\"text\"]=\"\"\n{at}[\"isSelected\"]=false\n\
				 {at}[\"isCorrect\"]={}\n",
				i == 2 || rfmtid == 2
			)
		})
		.concat();
	let places: String = [
		(1, [16000, 10000, 20000, 20000, 0]),
		(2, [2600, 6600, 10000, 2800, 1600]),
		(3, [15700, 12000, 10000, 2800, 1600]),
	]
	.iter()
	.flat_map(|(i, at)| {
		let head = format!("s[\"DropZone\"][\"vScreen\"][{i}]={{}}\n");
		let numbers = (1..)
			.zip(at)
			.map(move |(k, v)| format!("s[\"DropZone\"][\"vScreen\"][{i}][{k}]={v}\n"));
		std::iter::once(head).chain(numbers)
	})
	.collect();
	format!(
		"<qn:scrp></qn:scrp><qn:srsp><qn:frsp></qn:frsp></qn:srsp><qn:wdgt xmlns:sc=\"urn:TI.ScriptApp\" \
		 type=\"TI.ScriptApp\" ver=\"1.0\"><sc:state><![CDATA[local s\ns={{}}\ns[\"QuestionProperties\"]={{}}\n\
		 s[\"QuestionProperties\"][\"showCorrect\"]=false\ns[\"QuestionProperties\"][\"rfmt\"]=\"{empty}\"\n\
		 s[\"QuestionProperties\"][\"answers\"]={{}}\n{answers}s[\"QuestionProperties\"][\"ignoreCase\"]=true\n\
		 s[\"QuestionProperties\"][\"rfmtid\"]={rfmtid}\ns[\"QuestionProperties\"][\"prompt\"]=\"<r2dtotree><node \
		 name=\\\"1doc\\\"><node name=\\\"1para\\\"><node name=\\\"1rtline\\\"><leaf name=\\\"1word\\\">Question {page}\
		 </leaf></node></node></node></r2dtotree>\\000\"\ns[\"DropZone\"]={{}}\ns[\"DropZone\"][\"vScreen\"]={{}}\n\
		 {places}return s]]></sc:state><sc:wdgt type=\"Image\"><sc:name>{PICTURE}</sc:name></sc:wdgt></qn:wdgt>"
	)
}

/// Pictures in the question's text stand between its lines at their size, whatever their share of the page
/// (`ratiow`), and not wider than the page; a missing one shows its name.
fn question_text_picture(c: &Ctx) -> Result<(), String> {
	let word = |t: &str| format!("<leaf name=\"1word\">{t}</leaf>");
	let picture = |name: &str, w: u32, h: u32| {
		format!(
			"<leaf name=\"1widgetNode\" widgetType=\"1\" baseWidth=\"{w}\" baseHeight=\"{h}\"><wdgt type=\"Image\">\
			 <path>C:\\</path><name>{name}</name><width>40</width><height>40</height><ratiow>0.162791</ratiow>\
			 <ratioh>0.250000</ratioh></wdgt></leaf>"
		)
	};
	let lines = [
		word("Question 0"),
		picture(PICTURE, 80, 60),
		word("Which part is blue?"),
		picture(PICTURE, 900, 90),
		picture("GONE.BMP", 80, 60),
	];
	let lines = lines.map(|l| format!("<node name=\"1para\"><node name=\"1rtline\">{l}</node></node>"));
	let body = format!(
		"<qn:mltc type=\"1\"><qn:mtxt><r2dtotree><node name=\"1doc\">{}</node></r2dtotree></qn:mtxt>\
		 <qn:rlbl idnt=\"1\" crct=\"true\">{}</qn:rlbl><qn:rlbl idnt=\"2\">{}</qn:rlbl></qn:mltc>",
		lines.concat(),
		r2d("Left"),
		r2d("Right")
	);
	on_questions(c, "zzquestion-picture.tns", &[body], |t, show| {
		let v = show(0)?;
		let band = v.prompt.parent().ok_or("no band")?;
		let mut parts = Vec::new();
		let mut next = band.first_child();
		while let Some(w) = next {
			next = w.next_sibling();
			parts.push(w);
		}
		let text = |i: usize| parts[i].downcast_ref::<gtk::Label>().map(|l| l.text().to_string());
		check(parts.len() == 5, || format!("{} parts", parts.len()))?;
		check(text(2).as_deref() == Some("Which part is blue?"), || {
			format!("{:?}", text(2))
		})?;
		check(text(4).as_deref() == Some("[GONE.BMP]"), || format!("{:?}", text(4)))?;
		c.wait("the layout", || parts[1].width() > 0)?;
		let size = |i: usize| parts[i].first_child().map_or((0, 0), |p| (p.width(), p.height()));
		check(size(1) == (120, 90), || format!("{:?}", size(1)))?;
		let wide = size(3);
		check(wide.0 <= band.width() && wide.0 > 9 * wide.1, || format!("{wide:?}"))?;
		c.h.shot("question-text-picture.png")?;
		v.choices[0].set_active(true);
		c.wait("an answer", || {
			stored(&t.doc.borrow(), 0).is_some_and(|q| q.answer() == Some(Answer::Choices(vec![1])))
		})
	})
}

/// An image question: labels typed beside their letters, one point, several points, each where the teacher put it.
fn question_image(c: &Ctx) -> Result<(), String> {
	let bodies = [image_question(0, 5), image_question(1, 1), image_question(2, 2)];
	on_questions(c, "zzquestion-image.tns", &bodies, |t, show| {
		let w = &c.w;
		let answer = |page: usize| stored(&t.doc.borrow(), page).and_then(|q| q.answer());
		let labels = |a: &str, b: &str| Some(Answer::Labels(vec![a.into(), b.into()]));

		let v = show(0)?;
		check(v.labels.len() == 2 && v.choices.is_empty(), || "no labels".into())?;
		// The box starts where the teacher put it, its letter is left of it.
		let picture = v.labels[1].parent().and_then(|p| p.parent()).ok_or("no picture")?;
		let at = v.labels[1].compute_bounds(&picture).ok_or("no place")?;
		let part = [at.x(), at.y(), at.width()].map(|v| v / picture.width() as f32);
		let near = |(got, want): (&f32, f32)| (got - want).abs() < 0.01;
		check(part.iter().zip([0.49, 0.375, 0.3125]).all(near), || format!("{part:?}"))?;
		v.focus();
		c.h.xdotool(&["type", "Cell"])?;
		c.h.xdotool(&["key", "Tab"])?;
		c.wait("the first label", || answer(0) == labels("Cell", ""))?;
		c.h.xdotool(&["type", "root"])?;
		c.h.xdotool(&["key", "Return"])?;
		c.wait("the second label", || answer(0) == labels("Cell", "root"))?;
		c.h.shot("question-image-labels.png")?;
		w.activate_with("question-menu", "check");
		let (_, text) = c.h.dialog("Check Answer", 60)?;
		check(text.contains(CORRECT), || text)?;
		c.h.answer("Check Answer", "OK")?;

		// Clear Answers on a page without an answer is no step: after it, Undo brings the unsaved mark back.
		w.activate("save");
		c.wait("saved", || !t.dirty())?;
		show(1)?;
		w.activate_with("question-menu", "clear");
		w.activate("undo");
		c.wait("undo of the label", || answer(0) == labels("Cell", ""))?;
		check(t.dirty(), || "an undone answer counts as saved".into())?;
		w.activate("redo");
		c.wait("redo of the label", || {
			answer(0) == labels("Cell", "root") && !t.dirty()
		})?;

		let v = show(1)?;
		v.focus();
		c.h.xdotool(&["key", "space"])?;
		c.wait("the point", || answer(1) == Some(Answer::Choices(vec![1])))?;
		w.activate_with("question-menu", "check");
		c.h.answer("Check Answer", "Show Correct Answer")?;
		c.wait("the right point", || v.shown.label() == "Correct Answer: B")?;
		c.h.shot("question-image-point.png")?;

		let v = show(2)?;
		v.choices[1].set_active(true);
		v.choices[0].set_active(true);
		c.wait("the points", || answer(2) == Some(Answer::Choices(vec![1, 2])))?;
		v.choices[1].set_active(false);
		c.wait("one point fewer", || answer(2) == Some(Answer::Choices(vec![1])))?;
		c.h.shot("question-image-points.png")?;

		w.activate_with("question-menu", "clear-document");
		c.wait("all cleared", || (0..3).all(|p| answer(p).is_none()))?;
		let v = show(0)?;
		check(v.labels.iter().all(|e| e.text().is_empty()), || {
			"a label is still there".into()
		})?;
		w.activate("undo");
		c.wait("undo", || {
			answer(0) == labels("Cell", "root") && answer(2) == Some(Answer::Choices(vec![1]))
		})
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
		// TI's software shows the sheet: the teacher started the first list there.
		format!(
			"<qn:list nlst=\"2\"><qn:mtxt>{}</qn:mtxt></qn:list><qn:srsp><qn:frsp>list({{}},\"Organ\");list({{}},\"Mass\")\
			 </qn:frsp></qn:srsp><qn:wdgt xmlns:tb=\"urn:tabulator\" type=\"tabulator\" ver=\"1.0\"><tb:table><tb:columns>\
			 <tb:column type=\"cell-column\"><tb:cells><tb:cell><tb:rowId>1</tb:rowId><tb:formula>&quot;skin&quot;\
			 </tb:formula><tb:data>&quot;skin&quot;</tb:data></tb:cell></tb:cells></tb:column>\
			 <tb:column type=\"cell-column\"><tb:cells></tb:cells></tb:column></tb:columns></tb:table></qn:wdgt>",
			q(5)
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
		// The verdict is on what the box holds by the time it comes.
		w.activate_with("question-menu", "check");
		c.h.pump(0);
		v.fields[0].set_text("(x+1)*(x+1)");
		let (_, text) = c.h.dialog("Check Answer", 60)?;
		check(text.contains(CORRECT), || format!("{text}, not {CORRECT}"))?;
		c.h.answer("Check Answer", "OK")?;
		v.fields[0].set_text("36");
		v.flush();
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

		// Clear Answers takes a half-typed answer off a page without a stored one.
		let v = show(3)?;
		v.fields[0].set_text("2*(");
		w.activate_with("question-menu", "clear");
		check(v.fields[0].text().is_empty() && !v.shown.is_visible(), || {
			v.fields[0].text()
		})?;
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
		c.wait("undo", || response(4).starts_with("list({1,2,3}"))?;

		let v = show(5)?;
		let texts = || {
			t.question_view()
				.map(|v| v.fields.iter().map(|f| f.text().to_string()).collect::<Vec<_>>())
		};
		check(texts() == Some(vec!["\"skin\"".into(), "".into()]), || {
			format!("{:?}", texts())
		})?;
		v.fields[1].set_text("4");
		w.activate_with("question-menu", "clear");
		c.wait("cleared", || response(5) == "list({},\"Organ\");list({},\"Mass\")")?;
		w.activate("undo");
		c.wait("undo", || response(5) == "list({},\"Organ\");list({4},\"Mass\")")?;
		w.activate("undo");
		c.wait("the start", || response(5) == "list({},\"Organ\");list({},\"Mass\")")?;
		// The teacher's start is no answer: Clear Answers makes no step of it, which would end Redo.
		w.activate_with("question-menu", "clear");
		c.wait("the start stays", || {
			texts() == Some(vec!["\"skin\"".into(), "".into()])
		})?;
		check(t.can_undo_redo().1, || "Clear Answers made a step".into())?;
		w.activate("redo");
		c.wait("the list again", || response(5).ends_with("list({4},\"Mass\")"))
	})
}

/// The teacher's colours are lighter in a dark theme, also when the theme changes while the page shows, and as stored
/// on paper. A long choice goes on in the next line, and an answer box keeps its height when its page comes back.
fn question_colours(c: &Ctx) -> Result<(), String> {
	let tree = |text: &str| {
		let xml = format!(
			"<r2dtotree><node name=\"1doc\"><node name=\"1para\"><node name=\"1rtline\"><leaf name=\"1word\" np=\"1\" \
			 pp0=\"1\" id0=\"1\">{text}</leaf></node></node></node><formatManager><formatEntry entryIndex=\"1\" \
			 entryID=\"1\" fc=\"268435199\" fs=\"11\" fn0=\"TI-Nspire Sans\" tc=\"128\"></formatEntry></formatManager>\
			 </r2dtotree>"
		);
		xml.replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
	};
	let long = "A choice with so many words that they cannot stand in one line of the page ".repeat(3);
	let choice = |i: usize, text: &str| format!("<qn:rlbl idnt=\"{i}\">{}</qn:rlbl>", tree(text));
	let bodies = [
		format!(
			"<qn:mltc type=\"1\"><qn:mtxt>{}</qn:mtxt>{}{}</qn:mltc>",
			tree("Question 0"),
			choice(1, &long),
			choice(2, "short")
		),
		format!(
			"<qn:open case=\"0\"><qn:mtxt>{}</qn:mtxt><qn:rstr>text(\"\")</qn:rstr><qn:rsft>text(\"\")</qn:rsft></qn:open>",
			tree("Question 1")
		),
	];
	let settings = gtk::Settings::default().ok_or("no settings")?;
	let dark = |on| settings.set_gtk_application_prefer_dark_theme(on);
	let before = settings.is_gtk_application_prefer_dark_theme();
	let done = on_questions(c, "zzquestion-colours.tns", &bodies, |t, show| {
		dark(false);
		let v = show(0)?;
		let blue = || -> Option<u16> {
			let all = t.question_view()?.prompt.attributes()?.attributes();
			let text = all.iter().find(|a| a.type_() == gtk::pango::AttrType::Foreground)?;
			Some(text.downcast_ref::<gtk::pango::AttrColor>()?.color().blue())
		};
		let stored = 128 * 0x101;
		c.wait("the stored colour", || blue() == Some(stored))?;
		let (page, wide) = (v.root.width(), v.choices[0].width());
		check(
			wide <= page && v.choices[0].height() > 2 * v.choices[1].height(),
			|| format!("{wide} of {page}, {} high", v.choices[0].height()),
		)?;
		c.h.shot("question-colours-light.png")?;
		// Clear Answers is grey until a choice is taken.
		let works = || {
			let items = t
				.tools_menu()
				.map(|m| crate::datastats::menu_items(&m))
				.unwrap_or_default();
			items.contains(&("Current Question".into(), true))
		};
		check(!works(), || "Clear Answers works without an answer".into())?;
		v.choices[1].set_active(true);
		c.wait("Clear Answers", works)?;
		c.w.activate("undo");
		c.wait("grey again", || !works())?;
		dark(true);
		c.wait("a lighter colour", || blue() > Some(stored))?;
		c.h.pump(200);
		c.h.shot("question-colours-dark.png")?;
		t.content.add_css_class("paper");
		c.wait("the stored colour on paper", || blue() == Some(stored) && t.settled())?;
		c.h.shot("question-colours-paper.png")?;
		t.content.remove_css_class("paper");
		c.wait("the lighter colour again", || blue() > Some(stored))?;
		dark(false);
		let height = || {
			let v = show(1)?;
			c.h.pump(300);
			Ok::<_, String>(v.text.as_ref().map(|b| b.height()))
		};
		let first = height()?;
		c.h.shot("question-open-first.png")?;
		show(0)?;
		let again = height()?;
		c.h.shot("question-open-again.png")?;
		check(first == again, || format!("{first:?}, then {again:?}"))?;
		// The same with an answer that needs several lines.
		let v = show(1)?;
		let text = v.text.clone().ok_or("no text box")?;
		text.buffer().set_text(&format!("{long}\nand\nanother\nline"));
		v.flush();
		let first = height()?;
		c.h.shot("question-open-full.png")?;
		show(0)?;
		let again = height()?;
		c.h.shot("question-open-full-again.png")?;
		check(first == again && first > Some(100), || {
			format!("{first:?}, then {again:?}")
		})
	});
	dark(before);
	done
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
		c.h.pump(300);
		c.h.shot("question-open-boxes.png")?;
		let height = v.text.as_ref().map(|b| b.height());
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
		check(view.first_child().is_some(), || "the boxes are gone".into())?;
		c.h.pump(300);
		c.h.shot("question-open-boxes-again.png")?;
		check(Some(view.height()) == height, || {
			format!("{height:?}, then {}", view.height())
		})
	})
}
