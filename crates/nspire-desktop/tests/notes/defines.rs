//! Math boxes that define variables.

use super::*;
use nspire_cas::{Cas, Definition};
use nspire_desktop::ui::notes::NotesView;
use nspire_doc::apps::App;
use nspire_math::edit::Editor;
use std::cell::Cell;
use std::rc::Rc;

/// The document at `path` with the warnings `codes` in its first math box's result.
fn with_warning(path: &Path, codes: &str) -> Result<(), String> {
	let text = |e: &dyn std::fmt::Display| e.to_string();
	let bytes = std::fs::read(path).map_err(|e| text(&e))?;
	let mut pkg = nspire_tns::Package::read(&bytes).map_err(|e| text(&e))?;
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml");
	let e = e.ok_or("Problem1.xml")?;
	let xml = e.xml().map_err(|e| text(&e))?;
	let new = xml.replacen("&lt;warn&gt;{}", &format!("&lt;warn&gt;{codes}"), 1);
	check(new != xml, || "no result in the document".into())?;
	let header = e.cipher_header();
	e.set_xml(&new, header).map_err(|e| text(&e))?;
	std::fs::write(path, pkg.write().map_err(|e| text(&e))?).map_err(|e| text(&e))
}

fn value_of(t: &DocTab, name: &str) -> Option<String> {
	let doc = t.doc.borrow();
	let vars = doc.problem(0).ok()?.variables();
	vars.into_iter().find(|v| v.name == name).map(|v| v.value)
}

/// A box that takes too long after a change of what it reads says so; one that does not read it keeps its result.
pub(super) fn editor_notes_slow_box(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if !giac("editor_notes_slow_box") {
		return Ok(());
	}
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "Define v(x)=Func:While x>0:EndWhile:Return x:EndFunc", false)?;
	t.insert_page();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	focus_main(c)?;
	let v = t.notes_view().ok_or("notes")?;
	let enter = |text: &str| -> Result<(), String> {
		let b = v.buffer();
		b.place_cursor(&b.end_iter());
		let m = v.insert_math_box().ok_or("no math box")?;
		m.set_text(text);
		text_behind(&v);
		m.grab_focus();
		let n = v.math_boxes().len();
		c.h.xdotool(&["key", "Return"])?;
		c.wait("result", || v.results().len() == n)
			.map_err(|e| format!("{text}: {e}"))
	};
	for text in ["a:=0", "v(a)", "b:=v(a)+1", "2+3"] {
		enter(text)?;
	}
	c.wait("results", || v.results() == ["0", "0", "1", "5"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	let m = v.math_boxes().into_iter().next().ok_or("no box")?;
	m.set_text("a:=1");
	m.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	let stopped = ["1", "Error: Break", "Error: Break", "5"];
	// Each of two runs may take a minute by the clock.
	let start = std::time::Instant::now();
	while v.results() != stopped && start.elapsed().as_secs() < 130 {
		c.h.pump(200);
	}
	c.h.shot("notes-slow-box.png")?;
	check(v.results() == stopped, || format!("{:?}", v.results()))?;
	// A file has no results of the old value, but the boxes stay evaluated; the next change gives them new ones.
	let saved = || -> Result<Vec<(Option<String>, bool)>, String> {
		let file = nspire_doc::Document::open(&t.bytes()?).map_err(|e| e.to_string())?;
		let Ok(App::Notes(n)) = file.pane(t.active_pane()).and_then(|p| p.app()) else {
			return Err("no Notes page".into());
		};
		let result = |m: &nspire_doc::apps::MathBox| Some(nspire_math::to_linear(&m.result()?.ok()?));
		Ok(n.boxes().map(|m| (result(m), m.evaluated())).collect())
	};
	let of = |r: [Option<&str>; 4]| r.map(|r| (r.map(str::to_owned), true)).to_vec();
	let now = saved()?;
	check(now == of([Some("1"), None, None, Some("5")]), || {
		format!("saved {now:?}")
	})?;
	m.set_text("a:=0");
	m.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.h.wait("results again", 40, || v.results() == ["0", "0", "1", "5"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	c.h.pump(500);
	let now = saved()?;
	check(now == of([Some("0"), Some("0"), Some("1"), Some("5")]), || {
		format!("saved {now:?}")
	})?;
	drop((m, v, t));
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// `a:=5` in a math box is the problem's variable, saved with it. A box that defines from it follows on every page,
/// one that defines from itself runs once per change, and drawing the page keeps a newer value.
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
	let value = value_of;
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
		text_behind(&v);
		m.grab_focus();
		let n = v.math_boxes().len();
		c.h.xdotool(&["key", "Return"])?;
		c.wait("result", || v.results().len() == n)
			.map_err(|e| format!("{text}: {e}"))
	};
	enter("a:=5")?;
	is(&t, &[("a", "5")])?;
	for text in ["b:=a+1", "n:=1", "n:=n+a", "Define LibPub f(x)=a*x", "b*2", "f(3)"] {
		enter(text)?;
	}
	is(&t, &[("b", "6"), ("n", "6"), ("f", "a*x")])?;
	c.wait("results", || v.results() == ["5", "6", "6", "6", "Done", "12", "15"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	let texts = |v: &NotesView| v.math_boxes().iter().map(|m| m.text()).collect::<Vec<_>>();
	// The box that gave n its first value keeps only the name.
	let have = texts(&v);
	check(have[..4] == ["a:=5", "b:=a+1", "n", "n:=n+a"], || {
		format!("boxes {have:?}")
	})?;
	let page = t.active_pane();
	let first = || match t.doc.borrow().pane(page).and_then(|p| p.app()) {
		Ok(App::Notes(n)) => n.boxes().next().map(|m| (m.text().to_owned(), m.full_result())),
		_ => None,
	};
	let holds = |text: &str, result: &str| {
		c.wait("the first box", || {
			first() == Some((text.to_owned(), Some(result.to_owned())))
		})
		.map_err(|e| format!("{e}: {:?}, want {text} {result}", first()))
	};
	c.h.shot("notes-defines.png")?;
	// A new value from the Calculator: b follows, and the box that counts up counts once.
	t.insert_page();
	t.insert_app(NewApp::Calculator);
	c.wait("page 1.2", || t.calc_view().is_some())?;
	calc_type(c, "a:=10", false)?;
	is(&t, &[("a", "10"), ("b", "11"), ("n", "16")])?;
	holds("a", "10")?;
	t.undo();
	holds("a:=5", "5")?;
	is(&t, &[("a", "5"), ("b", "6"), ("n", "6")])?;
	t.redo();
	holds("a", "10")?;
	is(&t, &[("a", "10"), ("b", "11"), ("n", "16")])?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Notes page again", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	c.wait("the boxes show the new values", || {
		v.results() == ["10", "11", "16", "16", "Done", "22", "30"]
	})
	.map_err(|e| format!("{e}: {:?}", v.results()))?;
	is(&t, &[("a", "10"), ("b", "11"), ("n", "16")])?;
	keep_sample(&t, "notes-defines")?;
	let path = c.docs.join("Defines.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	with_warning(&path, "{10009}")?;
	w.open_computer_document(path);
	c.wait("reopened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page reopened", || t.notes_view().is_some())?;
	is(&t, &[("a", "10"), ("b", "11"), ("n", "16")])?;
	check(!t.dirty(), || "opening the page changed the document".into())?;
	// A box with a result has its input blue and its result green, as in TI's Notes.
	let colours = || {
		let entry = t.notes_view()?.math_boxes().into_iter().next()?;
		let result = entry.next_sibling()?.first_child()?;
		Some((entry.color(), result.color()))
	};
	c.wait("a blue input and a green result", || {
		colours().is_some_and(|(input, result)| input.blue() > input.red() + 0.3 && result.green() > result.red() + 0.3)
	})
	.map_err(|e| format!("{e}: {:?}", colours()))?;
	let f = t.doc.borrow().problem(0).map_err(|e| e.to_string())?.variable("f");
	check(
		f.and_then(|f| f.access()) == Some(nspire_math::LibraryAccess::Public),
		|| "f lost its library access".into(),
	)?;
	// TI's notice for a command that a math box does not run; the variable stays unlocked.
	let v = t.notes_view().ok_or("notes again")?;
	let m = v.math_boxes().into_iter().next().ok_or("no box")?;
	// The mark of a warning that came with the stored result; Enter runs the box again, without one.
	let mark = m
		.parent()
		.and_then(|b| find_button(&b, "\u{26A0}"))
		.ok_or("no warning mark")?;
	c.wait("the warning mark", || mark.is_visible())?;
	c.h.shot("notes-warning.png")?;
	mark.emit_clicked();
	let says = c.h.answer("Warning", "OK")?;
	check(says.contains("larger"), || says)?;
	m.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("no warning mark", || !mark.is_visible())?;
	m.set_text("Lock b");
	m.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	let says = c.h.answer("Error", "OK")?;
	check(says.contains("Lock or Unlock"), || says)?;
	drop((m, v));
	w.activate("undo");
	is(&t, &[("b", "11")])?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed again", || w.document_titles().len() == open)
}

/// Boxes `b:=5`, `b+1` and `b:=6`: the first keeps only the name and shows the new value. An answer that comes after
/// the text of its box changed shows nowhere, whether Enter or a changed variable asked for it.
pub(super) fn editor_notes_answer_of_older_text(c: &Ctx) -> Result<(), String> {
	if !giac("editor_notes_answer_of_older_text") {
		return Ok(());
	}
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	focus_main(c)?;
	let v = t.notes_view().ok_or("notes")?;
	for (n, text) in ["b:=5", "b+1", "b:=6"].into_iter().enumerate() {
		let b = v.buffer();
		b.place_cursor(&b.end_iter());
		let m = v.insert_math_box().ok_or("no math box")?;
		m.set_text(text);
		text_behind(&v);
		m.grab_focus();
		c.h.xdotool(&["key", "Return"])?;
		c.wait("result", || v.results().len() == n + 1)
			.map_err(|e| format!("{text}: {e}"))?;
	}
	let first = v.math_boxes().first().cloned().ok_or("no box")?;
	c.wait("the first box keeps the name", || first.text() == "b")?;
	c.wait("every answer", || t.settled())?;
	c.h.pump(300);
	c.h.shot("notes-older-answer.png")?;
	check(v.results() == ["6", "7", "6"], || format!("{:?}", v.results()))?;
	let hold = || {
		let (gate, held) = mpsc::channel::<()>();
		let engine = t.cas(0);
		glib::spawn_future_local(async move {
			let wait = move |_: &mut nspire_cas::GiacCas| held.recv_timeout(Duration::from_secs(20)).is_ok();
			engine.call(wait).await
		});
		gate
	};
	let second = v.math_boxes().get(1).cloned().ok_or("no second box")?;
	for enter in [false, true] {
		second.set_text("b+1");
		v.flush();
		let gate = hold();
		if enter {
			second.grab_focus();
			c.h.xdotool(&["key", "Return"])?;
			c.h.pump(100);
		} else {
			v.evaluate_all();
		}
		second.edit(|e| {
			e.end();
			e.type_char('0');
		});
		gate.send(()).map_err(|e| e.to_string())?;
		c.wait("the engine", || t.settled())?;
		c.h.pump(300);
		check(v.results() == ["6", "6"], || {
			format!("Enter {enter}: {:?} for {:?}", v.results(), second.text())
		})?;
	}
	drop((first, second, v, t));
	focus::close(c)
}

/// One value per name: the graph of a function from a math box, its tangent and the Calculator agree after a new
/// value, Undo, Redo and a reopen. Where a box and the stored variable disagree, or none is stored, the box wins as
/// the document opens, as in TI's software, and that is nothing to save.
pub(super) fn editor_notes_box_and_graph(c: &Ctx) -> Result<(), String> {
	use nspire_doc::Edit;
	use nspire_doc::apps::Geometry;
	use nspire_doc::sym::{VarKind, Variable};
	let w = &c.w;
	if !giac("editor_notes_box_and_graph") {
		return Ok(());
	}
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	focus_main(c)?;
	let v = t.notes_view().ok_or("notes")?;
	for (n, text) in ["f(x):=a*x^2-1", "a:=2"].into_iter().enumerate() {
		let b = v.buffer();
		b.place_cursor(&b.end_iter());
		let m = v.insert_math_box().ok_or("no math box")?;
		m.set_text(text);
		text_behind(&v);
		m.grab_focus();
		c.h.xdotool(&["key", "Return"])?;
		c.wait("result", || v.results().len() == n + 1)?;
	}
	t.insert_page();
	t.insert_app(NewApp::Graphs);
	c.wait("Graphs", || t.graphs_view().is_some())?;
	let g = t.graphs_view().ok_or("no Graphs view")?;
	g.entry.set_text("f(x)");
	g.entry.set_position(-1);
	g.entry.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("f1", || !g.entry_shown() && !g.values_at(0.0).is_empty())?;
	w.activate_with("graphs-menu", "tangent");
	let graph = PageId { problem: 0, page: 1 };
	let (px, py) = {
		let doc = t.doc.borrow();
		let pane = doc.pane(PaneId {
			problem: 0,
			page: 1,
			pane: 0,
		});
		let figure = pane.and_then(|p| Geometry::of(&p)).map_err(|e| e.to_string())?;
		figure.to_page([1.0, 1.0]).into()
	};
	for _ in 0..2 {
		let figure = g.figure().ok_or("no figure over the graphs")?;
		geometry::click(c, &figure, px, py)?;
	}
	// The curve is a*x^2-1 and the slope of its tangent beside x=1 near 2a.
	let slope = |text: &String| -> Option<f64> {
		let digits = text.strip_prefix("y=")?;
		let end = digits
			.find(|c: char| !c.is_ascii_digit() && c != '.')
			.unwrap_or(digits.len());
		digits[..end].parse().ok()
	};
	let state = |t: &DocTab, a: f64| -> Result<(), String> {
		t.go_to(graph);
		c.wait("the graph page", || t.graphs_view().is_some())?;
		let seen = || {
			let g = t.graphs_view();
			let curve = g.as_ref().and_then(|g| g.values_at(1.0).first().and_then(|v| v.2));
			let line = g.and_then(|g| g.figure()?.mark_texts().iter().find_map(slope));
			(curve, line, value_of(t, "a"))
		};
		c.wait("one value of a", || {
			let (curve, line, stored) = seen();
			curve.is_some_and(|y| (y - (a - 1.0)).abs() < 1e-9)
				&& line.is_some_and(|m| (m - 2.0 * a).abs() < 0.2 * a)
				&& stored.is_some_and(|s| s.parse() == Ok(a))
		})
		.map_err(|e| format!("{e} {a}: {:?}", seen()))
	};
	state(&t, 2.0)?;
	let before = t.bytes()?;
	t.insert_page();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let calc = t.page();
	calc_type(c, "a:=1", false)?;
	state(&t, 1.0)?;
	c.h.shot("notes-and-graph.png")?;
	t.undo();
	state(&t, 2.0)?;
	t.redo();
	state(&t, 1.0)?;
	t.go_to(calc);
	c.wait("Calculator again", || t.calc_view().is_some())?;
	let (_, zeros) = calc_type(c, "solve(f(x)=0,x)", false)?;
	check(zeros == "x=−1 or x=1", || zeros)?;
	let path = c.docs.join("Box and graph.tns");
	w.save_tab_to(&t, &path)?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;

	let mut old = nspire_doc::Document::open(&before).map_err(|e| e.to_string())?;
	let variable = Variable::new("a", VarKind::Number, "1");
	old.apply(Edit::SetVariable { problem: 0, variable })
		.map_err(|e| e.to_string())?;
	let conflict = c.docs.join("Conflict.tns");
	std::fs::write(&conflict, old.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	for name in ["a", "f"] {
		let name = name.to_owned();
		old.apply(Edit::DeleteVariable { problem: 0, name })
			.map_err(|e| e.to_string())?;
	}
	let missing = c.docs.join("Missing.tns");
	std::fs::write(&missing, old.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	for (path, a) in [(path, 1.0), (conflict, 2.0), (missing, 2.0)] {
		w.open_computer_document(path.clone());
		c.wait("reopened", || w.document_titles().len() == open + 1)?;
		let t = tab(c)?;
		state(&t, a).map_err(|e| format!("{}: {e}", path.display()))?;
		check(!t.dirty() && !t.can_undo_redo().0, || {
			format!("{}: opening changed the document", path.display())
		})?;
		t.insert_page();
		t.insert_app(NewApp::Calculator);
		c.wait("a Calculator", || t.calc_view().is_some())?;
		let (_, answer) = calc_type(c, "a", false)?;
		check(answer.parse() == Ok(a), || format!("{}: a is {answer}", path.display()))?;
		w.activate("close-document");
		c.h.answer("Save Document", "No")?;
		c.wait("closed again", || w.document_titles().len() == open)?;
	}
	Ok(())
}

/// The arrow keys go from the text into a math box and out of it at its ends, above it and below it.
pub(super) fn editor_notes_box_keys(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	v.buffer().set_text("one\n\nthree");
	v.buffer().place_cursor(&v.buffer().iter_at_offset(4));
	let m = v.insert_math_box().ok_or("no math box")?;
	m.set_text("12");
	m.grab_focus();
	focus_main(c)?;
	let keys = |keys: &str| -> Result<(), String> {
		let mut args = vec!["key"];
		args.extend(keys.split(' '));
		c.h.xdotool(&args).map(drop)
	};
	let is = |step: &str, text: &str, math: &str| {
		let seen = || {
			let b = v.buffer();
			let text = b.slice(&b.start_iter(), &b.end_iter(), true);
			(text.replace('\u{fffc}', "#"), m.text())
		};
		c.wait(step, || seen() == (text.to_owned(), math.to_owned()))
			.map_err(|e| format!("{e}: {:?}", seen()))
	};
	keys("End Right a")?;
	is("Right leaves the box", "one\n#a\nthree", "12")?;
	keys("Left Left 3")?;
	is("Left enters it at its end", "one\n#a\nthree", "123")?;
	keys("Home Left b")?;
	is("Left leaves it", "one\nb#a\nthree", "123")?;
	keys("Right 4")?;
	is("Right enters it at its start", "one\nb#a\nthree", "4123")?;
	// The line the letter lands in; the column depends on the font.
	let line = |step: &str, n: i32, letter: char| {
		c.wait(step, || {
			let b = v.buffer();
			let (Some(from), to) = (b.iter_at_line(n), b.iter_at_line(n + 1)) else {
				return false;
			};
			let to = to.unwrap_or_else(|| b.end_iter());
			b.slice(&from, &to, true).contains(letter) && m.text() == "4123"
		})
	};
	keys("Up c")?;
	line("Up leaves it", 0, 'c')?;
	m.grab_focus();
	keys("Down d")?;
	line("Down leaves it", 2, 'd')?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// `doc` with a new first page of evaluated math boxes, written to the documents folder.
fn with_boxes(c: &Ctx, name: &str, mut doc: nspire_doc::Document, texts: &[String]) -> Result<PathBuf, String> {
	use nspire_doc::Edit;
	use nspire_doc::apps::{MathBox, NotesEdit, Paragraph};
	let at = PageId { problem: 0, page: 0 };
	let app = Some(NewApp::Notes);
	doc.apply(Edit::AddPage { at, app }).map_err(|e| e.to_string())?;
	let one = nspire_math::MathNode::int(1);
	for (index, text) in texts.iter().enumerate() {
		let math = MathBox::from_text(text).with_result(&one, &one, false);
		let paragraph = Paragraph::new(vec![Inline::Math(math)]);
		let edit = NotesEdit::InsertParagraph { index, paragraph };
		let pane = PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		};
		doc.apply(Edit::Notes { pane, edit }).map_err(|e| e.to_string())?;
	}
	let path = c.docs.join(name);
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	Ok(path)
}

/// A document from elsewhere with boxes that call a function without end: opened and drawn, it leaves the engine to the
/// Calculator after Break. F12 and Esc stop the box after Enter, and nothing runs on once the document is closed.
pub(super) fn editor_notes_endless_box(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if !giac("editor_notes_endless_box") {
		return Ok(());
	}
	let engines = || {
		let tasks = std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten();
		tasks
			.filter(|t| std::fs::read_to_string(t.path().join("comm")).is_ok_and(|n| n.trim() == "nspire-cas"))
			.count()
	};
	let open = w.document_titles().len();
	let before = engines();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(c, "Define w()=Func:While true:EndWhile:Return 1:EndFunc", false)?;
	let doc = nspire_doc::Document::open(&t.bytes()?).map_err(|e| e.to_string())?;
	// A tab held here would keep its engine.
	drop(t);
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	let boxes = ["w()".to_owned(), "x:=w()".to_owned()];
	let path = with_boxes(c, "Endless.tns", doc, &boxes)?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	focus_main(c)?;
	v.view.grab_focus();
	c.h.pump(500);
	c.h.xdotool(&["key", "F12"])?;
	c.h.pump(200);
	let start = std::time::Instant::now();
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("Calculator page", || t.calc_view().is_some())?;
	let (_, two) = calc_type(c, "1+1", false)?;
	check(two == "2" && start.elapsed().as_secs() < 8, || {
		format!("{two} after {:?}", start.elapsed())
	})?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Notes page again", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let m = v.math_boxes().into_iter().next().ok_or("no box")?;
	text_behind(&v);
	let says = |text: &str| texts(v.root.upcast_ref()).iter().any(|t| t == text);
	for key in ["F12", "Escape"] {
		m.set_text("w()+1");
		m.grab_focus();
		focus_main(c)?;
		c.h.xdotool(&["key", "Return"])?;
		c.h.pump(500);
		check(!says("Error: Break"), || "stopped by itself".into())?;
		c.h.xdotool(&["key", key])?;
		c.wait("the box says Break", || says("Error: Break"))
			.map_err(|e| format!("{key}: {e}"))?;
		m.set_text("1+1");
		c.h.xdotool(&["key", "Return"])?;
		c.wait("the engine answers again", || {
			v.results().first().is_some_and(|r| r == "2")
		})?;
	}
	c.h.shot("notes-endless.png")?;
	m.set_text("w()+1");
	c.h.xdotool(&["key", "Return"])?;
	c.h.pump(300);
	drop((m, v, t));
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed again", || w.document_titles().len() == open)?;
	c.wait("no engine left", || engines() <= before)
		.map_err(|e| format!("{e}: {} engines, {before} before", engines()))
}

/// One variable that hundreds of math boxes follow, half of them one after the other: they run once for the change, and
/// the window goes on meanwhile.
pub(super) fn editor_notes_many_followers(c: &Ctx) -> Result<(), String> {
	const HALF: usize = 150;
	let w = &c.w;
	if !giac("editor_notes_many_followers") {
		return Ok(());
	}
	let open = w.document_titles().len();
	// The chain stands with its end first.
	let chain = (2..=HALF).rev().map(|i| format!("c{i}:=c{}+1", i - 1));
	let boxes: Vec<String> = chain
		.chain(["c1:=a+1".to_owned()])
		.chain((1..=HALF).map(|i| format!("b{i}:=a+{i}")))
		.collect();
	let doc = nspire_doc::Document::new(NewApp::Calculator);
	w.open_computer_document(with_boxes(c, "Many.tns", doc, &boxes)?);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let ends = |values: [&str; 4]| {
		let names = ["c150", "c1", "b150", "b1"];
		names
			.iter()
			.zip(values)
			.all(|(n, v)| value_of(&t, n).as_deref() == Some(v))
	};
	let have = || ["c150", "c1", "b150", "b1"].map(|n| value_of(&t, n));
	c.wait("the boxes run as it opens", || ends(["a+150", "a+1", "a+150", "a+1"]))
		.map_err(|e| format!("{e}: {:?}", have()))?;
	let timed = |what: &str, change: &dyn Fn() -> Result<(), String>, values: [&str; 4]| {
		let last = Rc::new(Cell::new((CpuInstant::now(), Duration::ZERO)));
		let l = last.clone();
		let ticks = glib::timeout_add_local(Duration::from_millis(5), move || {
			let (at, longest) = l.get();
			l.set((CpuInstant::now(), longest.max(at.elapsed())));
			glib::ControlFlow::Continue
		});
		let start = std::time::Instant::now();
		let done = change().and_then(|()| c.wait("the boxes follow", || ends(values) && t.settled()));
		let (took, (_, longest)) = (start.elapsed(), last.get());
		ticks.remove();
		eprintln!("many followers, {what}: {took:?}, longest stop {longest:?}");
		done.map_err(|e| format!("{what}: {e}: {:?}", have()))?;
		check(longest.as_secs() < 1, || {
			format!("{what}: the window stood for {longest:?}")
		})?;
		t.undo();
		check(ends(["a+150", "a+1", "a+150", "a+1"]), || {
			format!("{what}, undone: {:?}", have())
		})
	};
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("Calculator", || t.calc_view().is_some())?;
	let calc = || calc_type(c, "a:=5", false).map(|_| ());
	timed("on another page", &calc, ["155", "6", "155", "6"])?;
	t.go_to(PageId { problem: 0, page: 0 });
	c.wait("Notes page", || t.notes_view().is_some() && t.settled())?;
	let v = t.notes_view().ok_or("notes")?;
	let b = v.buffer();
	b.place_cursor(&b.end_iter());
	let m = v.insert_math_box().ok_or("no math box")?;
	m.set_text("a:=7");
	v.flush();
	focus_main(c)?;
	m.grab_focus();
	let enter = || c.h.xdotool(&["key", "Return"]).map(|_| ());
	timed("on the page in sight", &enter, ["157", "8", "157", "8"])?;
	// Undo takes back an entry that still runs before the change whose boxes it waited for.
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("Calculator again", || t.calc_view().is_some())?;
	calc_type(c, "Define w()=Func:While true:EndWhile:EndFunc", false)?;
	calc_type(c, "a:=9", false)?;
	let calc = t.calc_view().ok_or("Calculator")?;
	calc.entry.set_text("w()");
	calc.entry.emit_activate();
	c.wait("the boxes follow before the entry", || ends(["159", "10", "159", "10"]))?;
	c.h.pump(200);
	t.undo();
	check(calc.entry.text() == "w()" && ends(["159", "10", "159", "10"]), || {
		format!("Undo: {:?} in the line, {:?}", calc.entry.text(), have())
	})?;
	drop((m, v, calc, t));
	focus::close(c)
}

/// A slow math box and a variable that changes again, or goes back, while the box runs: the document never gets a
/// result of a value that is gone, and it gets that of the last one.
pub(super) fn editor_notes_late_results(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if !giac("editor_notes_late_results") {
		return Ok(());
	}
	let open = w.document_titles().len();
	let doc = nspire_doc::Document::new(NewApp::Calculator);
	w.open_computer_document(with_boxes(c, "Late.tns", doc, &["b:=w(a)".to_owned()])?);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let (notes, calculator) = (PageId { problem: 0, page: 0 }, PageId { problem: 0, page: 1 });
	let sheet = PaneId {
		problem: 0,
		page: 1,
		pane: 0,
	};
	t.go_to(calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	calc_type(
		c,
		"Define w(n)=Func:Local i:For i,1,abs(n):EndFor:Return n:EndFunc",
		false,
	)?;
	// How far the loop counts in about two seconds.
	let start = std::time::Instant::now();
	calc_type(c, "w(1)", false)?;
	let typed = start.elapsed();
	let start = std::time::Instant::now();
	calc_type(c, "w(30000)", false)?;
	let loops = start.elapsed().saturating_sub(typed).as_secs_f64().max(0.01);
	#[expect(clippy::cast_possible_truncation, reason = "a small count")]
	let slow = (30_000.0 * 2.0 / loops).min(1e9) as i64;
	let have = || (value_of(&t, "a"), value_of(&t, "b"));
	let both = |v: &str| have() == (Some(v.to_owned()), Some(v.to_owned()));
	let is = |what: &str, v: &str| {
		c.h.wait(what, 40, || both(v))
			.map_err(|e| format!("{e}: {:?}, want {v}", have()))
	};
	// Also what the page and a saved copy say, once every run had the time to end.
	let stays = |what: &str, v: &str| -> Result<(), String> {
		c.h.pump(3500);
		let bytes = t.bytes()?;
		let saved = nspire_doc::Document::open(&bytes).map_err(|e| e.to_string())?;
		let problem = saved.problem(0).map_err(|e| e.to_string())?;
		let vars = problem.variables();
		let var = |n: &str| vars.iter().find(|x| x.name == n).map(|x| x.value.clone());
		let result = problem.pages().flat_map(|p| p.panes().collect::<Vec<_>>());
		let result = result.filter_map(|p| match p.app() {
			Ok(App::Notes(n)) => n.boxes().next().and_then(|m| m.result()?.ok()),
			_ => None,
		});
		let result = result.map(|r| nspire_math::to_linear(&r)).next();
		let all = [var("a"), var("b"), result];
		check(both(v) && all.iter().all(|x| x.as_deref() == Some(v)), || {
			format!("{what}: {:?}, saved {all:?}, want {v}", have())
		})
	};
	let set = |problem: usize, value: &str, by_engine: bool| {
		// A slider tells the engine first.
		if by_engine {
			let (cas, node) = (t.cas(problem), nspire_math::parse(value).map_err(|e| e.message)?);
			let settings = t.doc.borrow().display_settings();
			glib::spawn_future_local(async move {
				cas.call(move |c| c.define("a", Definition::Value(node), &settings).is_ok())
					.await
			});
		}
		let variable = nspire_doc::sym::Variable::new("a", nspire_doc::sym::VarKind::Number, value);
		let edit = nspire_doc::Edit::SetVariable { problem, variable };
		let sheet = PaneId { problem, ..sheet };
		check(t.transaction("Set", vec![edit], Some(sheet), by_engine), || {
			"not stored".into()
		})
	};
	calc_type(c, "a:=2", false)?;
	is("a quick run", "2")?;

	// Undo while the box runs, then Redo.
	let first = slow.to_string();
	calc_type(c, &format!("a:={first}"), false)?;
	c.h.pump(300);
	check(have() == (Some(first.clone()), Some("2".into())), || {
		format!("the box is too quick: {:?}", have())
	})?;
	t.undo();
	stays("Undo", "2")?;
	check(t.can_undo_redo().1, || "no Redo".into())?;
	t.redo();
	is("Redo", &first)?;

	// Another value from outside the engine (a spreadsheet), then from beside it (a slider that moves on).
	for (by_engine, last) in [(false, "3"), (true, "4")] {
		set(0, &(slow + 1).to_string(), by_engine)?;
		c.h.pump(300);
		for v in [&(slow + 2).to_string(), &(slow + 3).to_string(), last] {
			set(0, v, by_engine)?;
			c.h.pump(50);
		}
		is("the last value", last)?;
		stays("the last value", last)?;
	}
	// One Undo takes back the last value; the boxes of the one before it never ran.
	t.undo();
	is("Undo to a value whose box did not run", &(slow + 3).to_string())?;
	// Redo is there still, and the way back needs no run.
	t.redo();
	is("Redo to the last value", "4")?;
	t.undo();
	check(both(&(slow + 3).to_string()), || format!("Undo again: {:?}", have()))?;

	// Enter in the box itself, and a value from a slider meanwhile.
	t.go_to(notes);
	c.wait("Notes page", || t.notes_view().is_some() && t.settled())?;
	let v = t.notes_view().ok_or("notes")?;
	text_behind(&v);
	v.flush();
	focus_main(c)?;
	let m = v.math_boxes().remove(0);
	for last in ["5", "6"] {
		m.grab_focus();
		c.h.xdotool(&["key", "Return"])?;
		c.h.pump(300);
		set(0, last, last == "5")?;
		is("Enter, then another value", last)?;
		stays("Enter, then another value", last)?;
		check(v.results() == [last], || format!("on the page: {:?}", v.results()))?;
	}
	// Break after such a value ends the box: it does not start again.
	let long = |more: i64| (slow.saturating_mul(20) + more).to_string();
	set(0, &long(0), false)?;
	c.h.pump(300);
	m.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.h.pump(300);
	set(0, &long(1), false)?;
	c.h.pump(300);
	c.h.xdotool(&["key", "Escape"])?;
	c.h.wait("Break", 10, || v.results() == ["Error: Break"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	c.h.pump(2000);
	check(v.results() == ["Error: Break"], || {
		format!("after Break: {:?}", v.results())
	})?;
	set(0, "6", false)?;
	is("a value after Break", "6")?;
	// Text typed while the box runs: Undo takes it back alone, and Redo brings it again.
	let last = (slow + 5).to_string();
	set(0, &last, false)?;
	c.h.pump(300);
	let b = v.buffer();
	b.insert(&mut b.end_iter(), "typed");
	v.flush();
	is("the box after the text", &last)?;
	t.undo();
	c.h.pump(100);
	is("Undo of the text", &last)?;
	let text = || t.notes_view().map(|v| v.text()).unwrap_or_default();
	check(!text().contains("typed") && t.can_undo_redo().1, || {
		format!("{:?}, Undo and Redo {:?}", text(), t.can_undo_redo())
	})?;
	t.redo();
	check(text().contains("typed"), || format!("Redo: {:?}", text()))?;
	stays("Redo of the text", &last)?;

	// A problem put before this one while the box runs, then taken away.
	drop((m, b, v));
	let moved = |at: usize| {
		let doc = t.doc.borrow();
		let vars = doc.problem(at).map(|p| p.variables()).unwrap_or_default();
		let own = |n: &str| vars.iter().find(|x| x.name == n).map(|x| x.value.clone());
		(own("a"), own("b"))
	};
	let steps = [(slow + 6, 1), (slow + 7, 0)];
	for (value, at) in steps {
		set(1 - at, &value.to_string(), false)?;
		c.h.pump(300);
		check(moved(1 - at).0 != moved(1 - at).1, || "the box is too quick".into())?;
		if at == 1 {
			t.apply(nspire_doc::Edit::AddProblem { at: 0, app: None });
		} else {
			t.apply(nspire_doc::Edit::DeleteProblem { problem: 0 });
		}
		let want = Some(value.to_string());
		c.h.wait("the box of the problem that moved", 40, || {
			moved(at) == (want.clone(), want.clone())
		})
		.map_err(|e| format!("{e}: {:?}, want {value}", moved(at)))?;
	}
	drop(t);
	focus::close(c)
}

/// A box left without Enter, new or changed, has no result when another box sets a variable that it reads: the document
/// would not have it.
pub(super) fn editor_notes_box_without_enter(c: &Ctx) -> Result<(), String> {
	if !giac("editor_notes_box_without_enter") {
		return Ok(());
	}
	let open = c.w.document_titles().len();
	let doc = nspire_doc::Document::new(NewApp::Notes);
	let boxes = ["a:=2", "a+1", "a+2"].map(str::to_owned);
	c.w.open_computer_document(with_boxes(c, "Without-enter.tns", doc, &boxes)?);
	c.wait("opened", || c.w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let v = t.notes_view().ok_or("notes")?;
	c.wait("the results", || v.results() == ["2", "3", "4"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	focus_main(c)?;
	let all = v.math_boxes();
	all[1].grab_focus();
	c.h.xdotool(&["key", "End", "0"])?;
	c.wait("typed", || all[1].text() == "a+10")?;
	let b = v.buffer();
	b.place_cursor(&b.end_iter());
	let new = v.insert_math_box().ok_or("no math box")?;
	new.grab_focus();
	c.h.xdotool(&["type", "a*7"])?;
	c.wait("typed", || new.text() == "a*7")?;
	all[0].set_text("a:=5");
	all[0].grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the box that has a result", || v.results().contains(&"7".to_owned()))
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	c.wait("every answer", || t.settled())?;
	c.h.pump(300);
	check(v.results() == ["5", "7"], || format!("{:?}", v.results()))?;
	new.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.wait("its result", || v.results() == ["5", "7", "35"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	drop((all, new, v, t));
	focus::close(c)
}

/// The first sign typed in an evaluated box takes its result away, also on the page. The same input brings it back.
pub(super) fn editor_notes_changed_box(c: &Ctx) -> Result<(), String> {
	if !giac("editor_notes_changed_box") {
		return Ok(());
	}
	let open = c.w.document_titles().len();
	let doc = nspire_doc::Document::new(NewApp::Notes);
	let boxes = ["a:=2".to_owned(), "a+1".to_owned()];
	c.w.open_computer_document(with_boxes(c, "Changed.tns", doc, &boxes)?);
	c.wait("opened", || c.w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let v = t.notes_view().ok_or("notes")?;
	c.wait("the results", || v.results() == ["2", "3"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	let m = v.math_boxes().get(1).cloned().ok_or("second box")?;
	m.grab_focus();
	focus_main(c)?;
	c.h.xdotool(&["key", "End", "0"])?;
	c.wait("typed", || m.text() == "a+10")?;
	check(v.results() == ["2"], || format!("typed: {:?}", v.results()))?;
	v.flush();
	c.h.xdotool(&["key", "BackSpace", "1", "Return"])?;
	c.wait("the new result", || v.results() == ["2", "13"])
		.map_err(|e| format!("{e}: {:?}", v.results()))?;
	m.grab_focus();
	m.edit(|e| {
		e.end();
		e.type_char('5');
	});
	check(v.results() == ["2"], || format!("changed again: {:?}", v.results()))?;
	m.edit(Editor::backspace);
	check(v.results() == ["2", "13"], || {
		format!("the evaluated input again: {:?}", v.results())
	})?;
	drop((m, v, t));
	focus::close(c)
}

/// A Python program that stores a variable in a loop: the program does not wait for the math boxes, and they have the
/// last value in the end.
pub(super) fn editor_notes_box_follows_python(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if !giac("editor_notes_box_follows_python") {
		return Ok(());
	}
	let open = w.document_titles().len();
	let doc = nspire_doc::Document::new(NewApp::PythonShell);
	w.open_computer_document(with_boxes(c, "Loop.tns", doc, &["b:=a+1".to_owned()])?);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("Shell page", || !t.shell_views().is_empty())?;
	let shell = t.shell_views().first().cloned().ok_or("shell")?;
	let start = std::time::Instant::now();
	for line in [
		"from ti_system import *",
		"n = [store_value('a', i) for i in range(1, 301)]",
		"print('stored', len(n))",
	] {
		c.h.wait(line, 60, || !t.python.running())?;
		shell.entry.set_text(line);
		shell.entry.emit_activate();
	}
	c.h.wait("the program", 60, || t.python.transcript().ends_with("stored 300\n"))?;
	let program = start.elapsed();
	c.wait("the box has the last value", || {
		value_of(&t, "b").as_deref() == Some("301")
	})
	.map_err(|e| format!("{e}: {:?}", value_of(&t, "b")))?;
	eprintln!(
		"300 stores: the program {program:?}, the box after {:?}",
		start.elapsed()
	);
	drop((shell, t));
	focus::close(c)
}

/// A math box in the answer of a Q&A page defines a variable for the question's boxes and the rest of the problem.
pub(super) fn editor_notes_answer_defines(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if !giac("editor_notes_answer_defines") {
		return Ok(());
	}
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	w.activate("notes-template-qa");
	c.wait("Q&A page", || t.notes_view().and_then(|v| v.answer()).is_some())?;
	focus_main(c)?;
	let v = t.notes_view().ok_or("question")?;
	let a = v.answer().ok_or("answer")?;
	let enter = |v: &NotesView, text: &str| -> Result<(), String> {
		let m = v.insert_math_box().ok_or("no math box")?;
		m.set_text(text);
		text_behind(v);
		m.grab_focus();
		c.h.xdotool(&["key", "Return"])?;
		c.wait("result", || !v.results().is_empty())
			.map_err(|e| format!("{text}: {e}"))
	};
	enter(&v, "a+1")?;
	enter(&a, "a:=5")?;
	c.wait("the question's box follows", || v.results() == ["6"])
		.map_err(|e| format!("{e}: {:?}, answer {:?}", v.results(), a.results()))?;
	check(value_of(&t, "a").as_deref() == Some("5"), || {
		format!("{:?}", value_of(&t, "a"))
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// On a full page the box that is typed in stays in sight: a new one after Enter, one that grows, and one that a
/// result above it moves.
pub(super) fn editor_notes_box_in_sight(c: &Ctx) -> Result<(), String> {
	focus_main(c)?;
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	v.insert_math_box().ok_or("no box")?;
	let mut hidden = Vec::new();
	let mut look = |what: String| -> Result<(), String> {
		c.wait("settled", || t.settled())?;
		c.h.pump(400);
		let entry = v.math_boxes().pop().ok_or("no box")?;
		check(entry.has_focus(), || {
			format!("{what}: the last box has not the keyboard")
		})?;
		let b = entry.compute_bounds(&v.root).ok_or("no place")?;
		if b.y() < 0.0 || b.y() + b.height() > v.root.height() as f32 {
			hidden.push((what, b.y(), b.height(), v.root.height()));
		}
		Ok(())
	};
	for i in 1..=18 {
		let last = || v.math_boxes().pop().ok_or("no box");
		last()?.set_text(match i {
			// Its result is higher than the page.
			14 => "newmat(24,2)",
			6 | 12 | 18 => "1/(1+1/(1+1/3))",
			_ => "1/7+10",
		});
		look(format!("box {i}"))?;
		last()?.emit_activate();
		look(format!("after {i}"))?;
	}
	c.h.shot("notes-full.png")?;
	// The wheel goes its way, also when GTK measures the lines that come into sight.
	let last = v.math_boxes().pop().ok_or("no box")?;
	let page = last
		.ancestor(gtk::TextView::static_type())
		.and_downcast::<gtk::TextView>();
	let a = page.and_then(|p| p.vadjustment()).ok_or("no adjustment")?;
	let p = v.root.compute_point(&c.w.win, &gtk::graphene::Point::new(200.0, 200.0));
	let p = p.ok_or("no place")?;
	c.h.xdotool(&["mousemove", &p.x().round().to_string(), &p.y().round().to_string()])?;
	let mut places = vec![a.value()];
	for _ in 0..4 {
		c.h.xdotool(&["click", "4"])?;
		c.h.pump(600);
		places.push(a.value());
	}
	drop((last, a, v, t));
	focus::close(c)?;
	check(hidden.is_empty(), || format!("{} hidden: {hidden:?}", hidden.len()))?;
	let steps: Vec<f64> = places.windows(2).map(|w| w[0] - w[1]).collect();
	check(steps.iter().all(|s| (10.0..300.0).contains(s)), || {
		format!("wheel steps {steps:?}")
	})
}

/// A box that shows an error runs again after its variable changes.
pub(super) fn editor_notes_error_box(c: &Ctx) -> Result<(), String> {
	let open = c.w.document_titles().len();
	let doc = nspire_doc::Document::new(NewApp::Notes);
	let boxes = ["b:={1,2}", "7"].map(str::to_owned);
	c.w.open_computer_document(with_boxes(c, "Error-box.tns", doc, &boxes)?);
	c.wait("opened", || c.w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let v = t.notes_view().ok_or("notes")?;
	c.wait("the results", || v.results().len() == 2)?;
	focus_main(c)?;
	let all = v.math_boxes();
	all[1].set_text("b+{1,2,3}");
	all[1].grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.wait("settled", || t.settled())?;
	c.h.pump(500);
	all[0].set_text("b:={1,2,3}");
	all[0].grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.wait("settled", || t.settled())?;
	c.h.pump(1500);
	all[1].grab_focus();
	c.h.pump(200);
	let (now, error) = (v.results(), v.current_error());
	drop((all, v, t));
	focus::close(c)?;
	check(error.is_none() && now[1] == "{2,4,6}", || format!("{now:?} {error:?}"))
}
