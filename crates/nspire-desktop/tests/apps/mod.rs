//! GUI cases for Question, DataQuest, Widget and Lua pages.

use gtk::prelude::*;
use nspire_desktop::ui::question::{CORRECT, INCORRECT};
use nspire_doc::apps::{Answer, App, Question};
use nspire_doc::{Document, PageId, PaneId};

use super::{Ctx, check, tab};

fn r2d(text: &str) -> String {
	let words: Vec<String> = text.split(' ').map(str::to_owned).collect();
	let leaves: String = words
		.iter()
		.enumerate()
		.map(|(i, w)| {
			let sp = if i + 1 < words.len() { " " } else { "" };
			format!("&lt;leaf name=&quot;1word&quot;&gt;{w}{sp}&lt;/leaf&gt;")
		})
		.collect();
	format!(
		"&lt;r2dtotree&gt;&lt;node name=&quot;1doc&quot;&gt;&lt;node name=&quot;1para&quot;&gt;&lt;node \
		 name=&quot;1rtline&quot;&gt;{leaves}&lt;/node&gt;&lt;/node&gt;&lt;/node&gt;&lt;/r2dtotree&gt;"
	)
}

fn card(schk: bool, tmpl: u32, body: &str) -> String {
	format!(
		"<card clay=\"0\" h1=\"10000\" h2=\"10000\" w1=\"10000\" w2=\"10000\"><isDummyCard>0</isDummyCard><flag>0\
		 </flag><wdgt xmlns:qn=\"urn:TI.QuestionApp\" type=\"TI.QuestionApp\" ver=\"1.0\"><qn:mFlags>0</qn:mFlags>\
		 <qn:value>7</qn:value><qn:cry>0</qn:cry><qn:legal>none</qn:legal><qn:schk>{schk}</qn:schk><qn:ques \
		 tmpl=\"{tmpl}\" vers=\"2.0\">{body}<qn:lout><qn:pcnt>0.000000</qn:pcnt><qn:ornt>0</qn:ornt></qn:lout>\
		 </qn:ques></wdgt></card>"
	)
}

fn choices(kind: u32, prompt: &str, list: &[(&str, bool)]) -> String {
	let labels: String = list
		.iter()
		.enumerate()
		.map(|(i, (t, right))| {
			let crct = if *right { " crct=\"true\"" } else { "" };
			format!("<qn:rlbl idnt=\"{}\"{crct}>{}</qn:rlbl>", i + 1, r2d(t))
		})
		.collect();
	format!(
		"<qn:mltc type=\"{kind}\"><qn:mtxt>{}</qn:mtxt>{labels}</qn:mltc>",
		r2d(prompt)
	)
}

/// A self-check document as TI 6.3 saves one (zzq-a, 2026-12-12): one choice, several choices, open response.
/// The second page has no GUID, as in a document from older software.
fn question_doc() -> Vec<u8> {
	let mut pkg = nspire_tns::Package::read(&nspire_tns::notes("", "x").unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
	let open = format!(
		"<qn:open case=\"0\"><qn:mtxt>{}</qn:mtxt><qn:rstr>text(\"\")</qn:rstr><qn:rsft>text(\"\")</qn:rsft>\
		 </qn:open>",
		r2d("Name a colour")
	);
	let first = card(
		true,
		2,
		&choices(
			1,
			"Pick one colour",
			&[("red", false), ("green", true), ("blue", false)],
		),
	)
	.replace(
		"<qn:ques",
		"<qn:guid>33F7C25075CC47B2A03B3C86D18DDF8A</qn:guid><qn:ques",
	);
	let xml = format!(
		"<?xml version=\"1.0\" encoding=\"UTF-8\" ?><prob xmlns=\"urn:TI.Problem\" ver=\"1.0\" pbname=\"\"><sym>\
		 </sym>{first}{}{}</prob>",
		card(
			true,
			2,
			&choices(2, "Pick the vowels", &[("a", true), ("b", false), ("e", true)])
		),
		card(true, 1, &open),
	);
	let header = e.cipher_header();
	e.set_xml(&xml, header).unwrap();
	pkg.write().unwrap()
}

fn pane(page: usize) -> PaneId {
	PaneId {
		problem: 0,
		page,
		pane: 0,
	}
}

fn stored(doc: &Document, page: usize) -> Result<Question, String> {
	match doc.pane(pane(page)).and_then(|p| p.app()) {
		Ok(App::Question(q)) => Ok(q),
		other => Err(format!("{other:?}")),
	}
}

/// A teacher's self-check document. The student picks a choice, ticks several, types an answer: each is stored
/// as TI stores it, with its hidden variable. Check Answer says whether the choice is right and can show the right
/// one; Clear Answers ▸ Current Question and ▸ Document take answers off; Undo puts them back. Saving keeps them.
pub fn editor_question(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("zzquestion.tns");
	std::fs::write(&path, question_doc()).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("Question document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Question page", || t.question_view().is_some())?;
	let v = t.question_view().ok_or("no Question view")?;
	check(v.prompt.text() == "Pick one colour" && v.choices.len() == 3, || {
		format!("{:?} {}", v.prompt.text(), v.choices.len())
	})?;
	check(!v.can_check(), || "Check Answer works without an answer".into())?;
	c.h.shot("question-choice.png")?;

	// One choice: `choice(2)` and the hidden list `{2}`.
	v.choices[1].set_active(true);
	c.wait("answer stored", || {
		stored(&t.doc.borrow(), 0).is_ok_and(|q| q.response.as_deref() == Some("choice(2)"))
	})?;
	let var = stored(&t.doc.borrow(), 0)?.variable.ok_or("no answer variable")?;
	check(var.starts_with("q33F7C25075CC47B.q") && var.ends_with("_mcl"), || {
		var.clone()
	})?;
	let hidden = t
		.doc
		.borrow()
		.problem(0)
		.map(|p| p.variables())
		.unwrap_or_default()
		.into_iter()
		.find(|x| x.name == var.to_lowercase())
		.ok_or("no hidden variable")?;
	check(hidden.is_hidden() && hidden.value == "{2}", || format!("{hidden:?}"))?;

	// Check Answer: right, then wrong with Show Correct Answer.
	check(v.can_check(), || "Check Answer does not work with an answer".into())?;
	w.activate_with("question-menu", "check");
	let text = c.h.answer("Check Answer", "OK")?;
	check(text.contains(CORRECT), || text.clone())?;
	v.choices[0].set_active(true);
	c.wait("new answer", || {
		stored(&t.doc.borrow(), 0).is_ok_and(|q| q.response.as_deref() == Some("choice(1)"))
	})?;
	w.activate_with("question-menu", "check");
	let (_, text) = c.h.dialog("Check Answer", 20)?;
	check(text.contains(INCORRECT) && text.contains("Try Again"), || text.clone())?;
	c.h.shot("question-check-incorrect.png")?;
	c.h.answer("Check Answer", "Show Correct Answer")?;
	check(v.choices[1].label().is_some_and(|l| l.ends_with('\u{2713}')), || {
		format!("{:?}", v.choices[1].label())
	})?;
	c.h.shot("question-correct-shown.png")?;

	// Clear Answers ▸ Current Question removes the answer and its variable; Undo brings both back.
	w.activate_with("question-menu", "clear");
	c.wait("cleared", || {
		stored(&t.doc.borrow(), 0).is_ok_and(|q| q.response.is_none())
	})?;
	let gone = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
	check(gone.iter().all(|x| x.name != var.to_lowercase()), || {
		format!("{gone:?}")
	})?;
	let v = t.question_view().ok_or("no view after clear")?;
	check(v.choices.iter().all(|b| !b.is_active()), || {
		"a choice is still on".into()
	})?;
	w.activate("undo");
	c.wait("undo", || {
		stored(&t.doc.borrow(), 0).is_ok_and(|q| q.response.as_deref() == Some("choice(1)"))
	})?;

	// Several choices: `choices({1,3})`; the page without a GUID gets one.
	t.go_to(PageId { problem: 0, page: 1 });
	c.wait("page 2", || {
		t.question_view().is_some_and(|v| v.prompt.text() == "Pick the vowels")
	})?;
	let v = t.question_view().ok_or("no view on page 2")?;
	v.choices[2].set_active(true);
	v.choices[0].set_active(true);
	c.wait("two choices", || {
		stored(&t.doc.borrow(), 1).is_ok_and(|q| q.response.as_deref() == Some("choices({1,3})"))
	})?;
	check(v.verdict() == Some(true), || format!("{:?}", v.verdict()))?;

	// Open response: typed text is stored when the box loses the keyboard.
	t.go_to(PageId { problem: 0, page: 2 });
	c.wait("page 3", || t.question_view().is_some_and(|v| v.text.is_some()))?;
	let v = t.question_view().ok_or("no view on page 3")?;
	let tv = v.text.clone().ok_or("no text box")?;
	tv.grab_focus();
	tv.buffer().set_text("green \"leaf\"");
	c.h.shot("question-open.png")?;
	v.flush();
	let q = stored(&t.doc.borrow(), 2)?;
	check(q.answer() == Some(Answer::Text("green \"leaf\"".into())), || {
		format!("{q:?}")
	})?;
	// The teacher left no answer to compare with: Check Answer has nothing to say.
	check(v.verdict().is_none(), || format!("{:?}", v.verdict()))?;

	// Saving keeps every answer; Clear Answers ▸ Document takes all of them off in one step.
	t.save_to(&path)?;
	let back = Document::open(&std::fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let answers: Vec<_> = (0..3).map(|p| stored(&back, p).ok().and_then(|q| q.response)).collect();
	check(
		answers
			== [
				Some("choice(1)".into()),
				Some("choices({1,3})".into()),
				Some("text(\"green \"\"leaf\"\"\")".into()),
			],
		|| format!("{answers:?}"),
	)?;
	w.activate_with("question-menu", "clear-document");
	c.wait("all cleared", || {
		(0..3).all(|p| stored(&t.doc.borrow(), p).is_ok_and(|q| q.response.is_none()))
	})?;
	w.activate("undo");
	c.wait("undo all", || {
		(0..3).all(|p| stored(&t.doc.borrow(), p).is_ok_and(|q| q.response.is_some()))
	})?;
	// Undo went back to the saved state: the document closes without asking.
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// A DataQuest page over one recorded run, laid out as Getting Started 5.7: Time against Temperature from a
/// temperature sensor, 1 sample/s for 20 s.
fn dataquest_doc(runs: usize) -> (Vec<u8>, Vec<f64>) {
	let mut pkg = nspire_tns::Package::read(&nspire_tns::notes("", "x").unwrap()).unwrap();
	let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
	let temps: Vec<f64> = (1..=20).map(|t| 70.0 + 90.0 * (-f64::from(t) / 5.0).exp()).collect();
	let cels = |v: &[f64]| {
		v.iter()
			.map(|v| format!("0-1;&quot;{v:.9}&quot;"))
			.collect::<Vec<_>>()
			.join(",")
	};
	let times: Vec<f64> = (1..=20).map(f64::from).collect();
	let axis = |label: &str, lo: u32, hi: u32, step: u32| {
		let ticks: String = (lo..=hi)
			.step_by(step as usize)
			.map(|t| format!("<vst:tick>{t}</vst:tick>"))
			.collect();
		format!(
			"<vst:axis><vst:label>{label}</vst:label><vst:rangeMin>{lo}</vst:rangeMin><vst:rangeMax>{hi}</vst:rangeMax>{ticks}</vst:axis>"
		)
	};
	let column = |name: &str, id: u32, prec: u32, unit: &str, v: &[f64]| {
		format!(
			"<vst:dataColumnPrettyName>{name}</vst:dataColumnPrettyName><vst:dataColumn type=\"17\"><vst:stamp>{id}\
			 </vst:stamp><vst:prec>{prec}</vst:prec><vst:unit>{unit}</vst:unit><vst:expr></vst:expr><vst:cels>{}\
			 </vst:cels></vst:dataColumn>",
			cels(v)
		)
	};
	let run = |i: usize| {
		format!(
			"<vst:dataSetPrettyName>run{}</vst:dataSetPrettyName><vst:dataSet type=\"16\"><vst:stamp>{}</vst:stamp>\
			 {}{}</vst:dataSet>",
			i + 1,
			237 + i,
			column("Time", 431, 0, "s", &times),
			column("Temperature", 428, 1, "°F", &temps),
		)
	};
	let controller = format!(
		"<controller><controller xmlns:vst=\"urn:vstController\" type=\"3\"><vst:dataWorld type=\"4\">{}\
		 </vst:dataWorld><vst:snsw type=\"5\"><vst:snsr type=\"8\"><vst:col>428</vst:col>\
		 <vst:sensorcolnamelng>Temperature</vst:sensorcolnamelng><vst:sensorcolnameshrt>Temp</vst:sensorcolnameshrt>\
		 <vst:sensordispunit>°F</vst:sensordispunit></vst:snsr></vst:snsw><vst:dataCollection type=\"28\">\
		 <vst:mode>1</vst:mode><vst:tbi>1.0000000000000000</vst:tbi><vst:tbd>20.0000000000000000</vst:tbd>\
		 </vst:dataCollection></controller></controller>",
		(0..runs).map(run).collect::<String>(),
	);
	let page = format!(
		"<card clay=\"0\" h1=\"10000\" h2=\"10000\" w1=\"10000\" w2=\"10000\"><isDummyCard>0</isDummyCard><flag>0\
		 </flag><wdgt xmlns:vst=\"urn:TI.vstAppC1W\" type=\"TI.vstAppC1W\" ver=\"1.0\"><vst:mFlags>2048</vst:mFlags>\
		 <vst:value>9</vst:value><vst:app type=\"18\"><vst:view>1</vst:view><vst:graphView type=\"21\">{}\
		 <vst:baseId>431</vst:baseId><vst:graph type=\"30\"><vst:title></vst:title><vst:traceId>428</vst:traceId>{}\
		 </vst:graph></vst:graphView></vst:app></wdgt></card>",
		axis("Time (s)", 0, 20, 5),
		axis("Temperature (°F) ", 70, 170, 20),
	);
	let xml = format!(
		"<?xml version=\"1.0\" encoding=\"UTF-8\" ?><prob xmlns=\"urn:TI.Problem\" ver=\"1.0\" pbname=\"\"><sym>\
		 </sym>{controller}{page}</prob>"
	);
	let header = e.cipher_header();
	e.set_xml(&xml, header).unwrap();
	(pkg.write().unwrap(), temps)
}

/// A page of recorded data opens on its Meter view with the collection settings. Graph plots the run against
/// time on the stored axes, Table lists it under the sensor's short name, and each view choice is stored as
/// TI stores it. Analyze ▸ Statistics gives TI's figures; Start Collection stays off without a sensor.
pub fn editor_dataquest(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::{GRAPH, METER, TABLE};
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("zzdataquest.tns");
	let (bytes, temps) = dataquest_doc(1);
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("DataQuest document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("DataQuest page", || t.dataquest_view().is_some())?;
	let v = t.dataquest_view().ok_or("no DataQuest view")?;
	let stored = || match t.doc.borrow().pane(pane(0)).and_then(|p| p.app()) {
		Ok(App::Vernier(p)) => p.view,
		_ => None,
	};
	check(v.view() == METER, || format!("{}", v.view()))?;
	let side = super::common::texts(v.root.upcast_ref()).join("|");
	check(
		side.contains("Time Based") && side.contains("1 samples/s") && side.contains("20 s") && side.contains("°F"),
		|| side.clone(),
	)?;
	check(side.contains("Start Collection"), || side.clone())?;
	c.h.shot("dataquest-meter.png")?;

	v.buttons[1].set_active(true);
	c.wait("Graph stored", || stored().as_deref() == Some("2"))?;
	check(v.view() == GRAPH, || format!("{}", v.view()))?;
	let (run, x, y) = v.plotted().ok_or("nothing plotted")?;
	check(run == "run1" && x.name == "Time" && y.name == "Temperature", || {
		format!("{run} {} {}", x.name, y.name)
	})?;
	c.h.shot("dataquest-graph.png")?;

	w.activate_with("dataquest-menu", "table");
	c.wait("Table stored", || stored().as_deref() == Some("3"))?;
	check(v.view() == TABLE, || format!("{}", v.view()))?;
	let heads: Vec<String> = (0..v.table.columns().n_items())
		.filter_map(|i| {
			v.table
				.columns()
				.item(i)
				.and_downcast::<gtk::ColumnViewColumn>()?
				.title()
		})
		.map(String::from)
		.collect();
	check(heads == ["run1\nTime", "run1\nTemp"], || format!("{heads:?}"))?;
	c.h.shot("dataquest-table.png")?;

	// Statistics over the axis range 0..20: all 20 readings, sample deviation.
	w.activate_with("dataquest-menu", "statistics");
	let (_, text) = c.h.dialog("Stats", 20)?;
	let mean = temps.iter().sum::<f64>() / 20.0;
	let want = format!("Mean: {mean:.9}");
	check(
		text.contains("Stats: on run1.Temperature") && text.contains("Range: [0, 20]") && text.contains(&want),
		|| text.clone(),
	)?;
	c.h.shot("dataquest-statistics.png")?;
	c.h.answer("Stats", "OK")?;
	check(v.view() == GRAPH, || "Statistics shows the graph".into())?;

	// Integral: TI's box; after OK the area stays shaded and its value shows beside the graph.
	w.activate_with("dataquest-menu", "integral");
	let (_, text) = c.h.dialog("Integral", 20)?;
	// The page stores the readings with 9 decimals.
	let readings: Vec<f64> = temps.iter().map(|t| format!("{t:.9}").parse().unwrap_or(0.0)).collect();
	let area: f64 = readings.windows(2).map(|p| (p[0] + p[1]) / 2.0).sum();
	let want = format!("Area: {area:.9}");
	check(
		text.contains("Integral: on run1.Temperature") && text.contains("Samples: 20") && text.contains(&want),
		|| text.clone(),
	)?;
	c.h.answer("Integral", "OK")?;
	c.wait("area beside the graph", || {
		super::common::texts(v.root.upcast_ref()).contains(&want)
	})?;
	c.h.shot("dataquest-integral.png")?;

	// Curve Fit: TI's box for each fit, numbered from the second; the fits stay drawn and listed beside the graph
	// until Remove ▸ Remove All.
	w.activate_with("dataquest-menu", "fit-linear");
	let (_, text) = c.h.dialog("Fit: Linear", 20)?;
	check(
		text.contains("Curve Fit on run1.Temperature") && text.contains("mx + b") && text.contains("Samples: 20"),
		|| text.clone(),
	)?;
	c.h.answer("Fit: Linear", "OK")?;
	w.activate_with("dataquest-menu", "fit-exponential");
	let (_, text) = c.h.dialog("Fit2: Exponential (ab^x)", 20)?;
	check(text.contains("Curve Fit2 on run1.Temperature"), || text.clone())?;
	c.h.answer("Fit2: Exponential (ab^x)", "OK")?;
	// Power has no value at x = 0, where the graph starts: the curve starts at the first finite point.
	w.activate_with("dataquest-menu", "fit-power");
	let (_, text) = c.h.dialog("Fit3: Power (ax^b)", 20)?;
	check(text.contains("ax^b") && text.contains("r²: "), || text.clone())?;
	c.h.answer("Fit3: Power (ax^b)", "OK")?;
	let listed = |t: &str| super::common::texts(v.root.upcast_ref()).iter().any(|s| s == t);
	c.wait("fits beside the graph", || {
		listed("Fit: Linear") && listed("Fit2: Exponential (ab^x)") && listed("Fit3: Power (ax^b)")
	})?;
	c.h.shot("dataquest-fits.png")?;
	w.activate_with("dataquest-menu", "remove-all");
	c.wait("fits removed", || !listed("Fit: Linear") && !listed("Integral:"))?;

	// Statistics went back to Graph, one step; Undo returns to Table.
	w.activate("undo");
	c.wait("undo view", || stored().as_deref() == Some("3"))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;

	// 40 runs of two columns: the Table shows the first 32 columns of all runs together.
	let path = c.docs.join("zzdataquest-runs.tns");
	std::fs::write(&path, dataquest_doc(40).0).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("DataQuest document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("DataQuest page", || t.dataquest_view().is_some())?;
	let v = t.dataquest_view().ok_or("no DataQuest view")?;
	w.activate_with("dataquest-menu", "table");
	c.wait("Table", || v.view() == TABLE)?;
	let n = v.table.columns().n_items();
	check(n == 32, || format!("{n} columns"))?;
	drop((v, t));
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Insert ▸ Script Editor ▸ Insert Script: TI's title prompt refuses a long title, then a Lua page with the title
/// opens in the Script Editor. Set Script stores the text; Close on changed text asks to save first. Edit Script
/// opens the page again with what was stored.
pub fn editor_script(c: &Ctx) -> Result<(), String> {
	use nspire_desktop::ui::scripteditor::{TITLE_PROMPT, TITLE_TOO_LONG};
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let lua = || match t
		.doc
		.borrow()
		.pane(PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		})
		.and_then(|p| p.app())
	{
		Ok(App::Lua(s)) => Some(s),
		_ => None,
	};
	let typed = |title: &str| -> Result<String, String> {
		let (d, text) = c.h.dialog("Script Title", 20)?;
		let e = super::find_entry(d.upcast_ref()).ok_or("no title field")?;
		e.set_text(title);
		drop((e, d));
		c.h.answer("Script Title", "OK")?;
		Ok(text)
	};
	w.activate("insert-script");
	let text = typed(&"x".repeat(33))?;
	check(text.contains(TITLE_PROMPT), || text.clone())?;
	let refused = c.h.answer("Error", "OK")?;
	check(refused.contains(TITLE_TOO_LONG), || refused.clone())?;
	typed("Stopwatch")?;
	c.wait("Lua page", || {
		lua().is_some_and(|s| s.title.as_deref() == Some("Stopwatch"))
	})?;
	let ed =
		c.h.window("Script Editor - Stopwatch")
			.ok_or("no Script Editor window")?;
	let view = super::common::texts(ed.upcast_ref());
	let tv = find_text_view(ed.upcast_ref()).ok_or("no script text")?;
	tv.buffer()
		.set_text("function on.paint(gc)\n  gc:drawString(\"hi\", 10, 10)\nend\n");
	c.h.shot("script-editor.png")?;
	gtk::prelude::WidgetExt::activate_action(&ed, "script.set-script", None).map_err(|e| e.to_string())?;
	c.wait("script stored", || {
		lua().is_some_and(|s| s.source.contains("gc:drawString"))
	})?;
	// Changed text: Close asks; No keeps the stored script.
	tv.buffer().insert_at_cursor("-- more\n");
	gtk::prelude::WidgetExt::activate_action(&ed, "script.close", None).map_err(|e| e.to_string())?;
	let asked = c.h.answer("Save Script", "No")?;
	check(asked.contains("unsaved content in Stopwatch"), || asked.clone())?;
	c.wait("editor closed", || c.h.window("Script Editor - Stopwatch").is_none())?;
	check(lua().is_some_and(|s| !s.source.contains("-- more")), || {
		format!("{:?}", lua())
	})?;
	drop((ed, view));
	w.activate("edit-script");
	c.wait("editor again", || c.h.window("Script Editor - Stopwatch").is_some())?;
	let ed = c.h.window("Script Editor - Stopwatch").ok_or("no editor")?;
	let tv = find_text_view(ed.upcast_ref()).ok_or("no script text")?;
	let b = tv.buffer();
	check(
		b.text(&b.start_iter(), &b.end_iter(), false).contains("drawString"),
		|| "text not loaded".into(),
	)?;
	// A page put in front moves the script's page; Set Script still finds it.
	check(
		t.apply(nspire_doc::Edit::AddPage {
			at: nspire_doc::PageId { problem: 0, page: 0 },
			app: None,
		}),
		|| "page not added".into(),
	)?;
	b.insert(&mut b.end_iter(), "-- moved\n");
	gtk::prelude::WidgetExt::activate_action(&ed, "script.set-script", None).map_err(|e| e.to_string())?;
	let moved = match t
		.doc
		.borrow()
		.pane(PaneId {
			problem: 0,
			page: 1,
			pane: 0,
		})
		.and_then(|p| p.app())
	{
		Ok(App::Lua(s)) => s.source,
		other => return Err(format!("{other:?}")),
	};
	check(moved.contains("-- moved"), || moved.clone())?;
	// Text not yet set: closing the document asks the editor's question first. Cancel keeps both open; Yes
	// sets the script, then the document asks to be saved.
	b.insert(&mut b.end_iter(), "-- unset\n");
	drop((tv, b));
	w.activate("close-document");
	c.h.answer("Save Script", "Cancel")?;
	check(w.document_titles().len() == open + 1, || "closed after Cancel".into())?;
	w.activate("close-document");
	c.h.answer("Save Script", "Yes")?;
	let set = match t.doc.borrow().pane(PaneId {
		problem: 0,
		page: 1,
		pane: 0,
	}) {
		Ok(p) => matches!(p.app(), Ok(App::Lua(s)) if s.source.contains("-- unset")),
		Err(_) => false,
	};
	check(set, || "script not set".into())?;
	drop(t);
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	c.wait("editor closed", || !ed.is_visible())
}

fn find_text_view(w: &gtk::Widget) -> Option<gtk::TextView> {
	if let Ok(t) = w.clone().downcast::<gtk::TextView>() {
		return Some(t);
	}
	let mut c = w.first_child();
	while let Some(child) = c {
		if let Some(t) = find_text_view(&child) {
			return Some(t);
		}
		c = child.next_sibling();
	}
	None
}

/// Insert ▸ Widget lists the documents in MyWidgets (beside the library folder) in TI's `Widgets` dialog; Add puts
/// page 1 of the chosen one after the current page. Undo takes it off again.
pub fn editor_widget(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::{LuaEdit, NewApp};
	let dir = nspire_desktop::ui::widgets::folder();
	check(
		dir.starts_with(&c.h.home) && std::env::var_os("NSPIRE_GUI_CHILD").is_some(),
		|| format!("{} is outside the scratch home", dir.display()),
	)?;
	let mut widget = Document::new(NewApp::Lua {
		source: "function on.paint(gc) gc:drawString(\"0:00:00\", 10, 20) end\n".into(),
	});
	widget
		.apply(nspire_doc::Edit::Lua {
			pane: pane(0),
			edit: LuaEdit::SetTitle("Clock".into()),
		})
		.map_err(|e| e.to_string())?;
	std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
	let file = dir.join("zzclock.tns");
	let bytes = widget.save().map_err(|e| e.to_string())?;
	std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
	let second = dir.join("zzdial.tns");
	std::fs::write(&second, &bytes).map_err(|e| e.to_string())?;
	let w = &c.w;
	let open = w.document_titles().len();
	w.activate("new");
	c.wait("new document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let pages = || t.doc.borrow().problem(0).map(|p| p.page_count()).unwrap_or(0);
	let before = pages();
	w.activate("insert-widget");
	let (_, text) = c.h.dialog("Widgets", 20)?;
	check(text.contains("zzclock") && text.contains("zzdial"), || text.clone())?;
	c.h.shot("widget-dialog.png")?;
	c.h.answer("Widgets", "Add")?;
	for f in [&file, &second] {
		std::fs::remove_file(f).map_err(|e| e.to_string())?;
	}
	c.wait("widget page", || pages() == before + 1)?;
	let added = match t
		.doc
		.borrow()
		.pane(PaneId {
			problem: 0,
			page: before,
			pane: 0,
		})
		.and_then(|p| p.app())
	{
		Ok(App::Lua(s)) => s,
		other => return Err(format!("{other:?}")),
	};
	check(
		added.title.as_deref() == Some("Clock") && added.source.contains("0:00:00"),
		|| format!("{added:?}"),
	)?;
	check(t.page().page == before, || format!("{:?}", t.page()))?;
	w.activate("undo");
	c.wait("undo", || pages() == before)?;
	// Undo went back to the new, unchanged document: it closes without asking.
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// The host processes this test process started that still run.
fn lua_hosts() -> usize {
	let me = std::process::id().to_string();
	std::fs::read_dir("/proc")
		.into_iter()
		.flatten()
		.flatten()
		.filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
		.filter(|stat| {
			let comm = stat.split(['(', ')']).nth(1).unwrap_or_default();
			let ppid = stat.rsplit(')').next().unwrap_or_default().split_whitespace().nth(1);
			comm == "nspire-lua-host" && ppid == Some(me.as_str())
		})
		.count()
}

/// A Lua page runs its script in nspire-lua-host: `on.paint` draws, the timer and errors reach the page, and closing
/// the document stops the host.
pub fn editor_lua(c: &Ctx) -> Result<(), String> {
	use nspire_doc::apps::NewApp;
	let source = "local n = 0\n\
		function on.paint(gc)\n  gc:setColorRGB(0, 90, 160)\n  gc:fillRect(10, 10, 120, 40)\n  \
		gc:setColorRGB(255, 255, 255)\n  gc:setFont('sansserif', 'b', 16)\n  gc:drawString('ticks ' .. n, 18, 30, 'middle')\n  \
		gc:setColorRGB(0, 0, 0)\n  gc:drawArc(150, 10, 40, 40, 0, 270)\n  gc:fillPolygon({200,50, 240,10, 240,50})\nend\n\
		function on.timer()\n  n = n + 1\n  platform.window:invalidate()\n  if n == 40 then timer.stop(); error('forty ticks') end\nend\n\
		timer.start(0.05)\n";
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("zzlua.tns");
	let bytes = Document::new(NewApp::Lua { source: source.into() })
		.save()
		.map_err(|e| e.to_string())?;
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	let before = lua_hosts();
	w.open_computer_document(path);
	c.wait("Lua document", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let root = t.window().ok_or("no window")?.win.clone();
	// The script errors after 40 ticks of 50 ms: the page draws until then.
	let t0 = std::time::Instant::now();
	c.wait("first ticks", || t0.elapsed() > std::time::Duration::from_millis(400))?;
	check(lua_hosts() == before + 1, || format!("{} hosts", lua_hosts()))?;
	c.h.shot("lua-page.png")?;
	// TI's error page takes the page's place and the script stops.
	c.wait("TI's error page", || {
		super::common::texts(root.upcast_ref()).iter().any(|s| {
			s.starts_with("Error\n\nPage 1.1 has encountered an error.") && s.ends_with("Line 15:\nforty ticks")
		})
	})?;
	c.wait("host stopped by the error", || lua_hosts() == before)?;
	c.h.shot("lua-error.png")?;
	drop((t, root));
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;
	c.wait("host stopped", || lua_hosts() == before)?;

	// A timer handler that never returns: the first overrun stops the script for good, so the window does not
	// stall again on every tick.
	let path = c.docs.join("zzlualoop.tns");
	let source = "timer.start(0.01)\nfunction on.timer() while true do end end\n";
	let bytes = Document::new(NewApp::Lua { source: source.into() })
		.save()
		.map_err(|e| e.to_string())?;
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("Lua document", || w.document_titles().len() == open + 1)?;
	let root = tab(c)?.window().ok_or("no window")?.win.clone();
	c.wait("overrun on TI's error page", || {
		super::common::texts(root.upcast_ref())
			.iter()
			.any(|s| s.ends_with("the script ran too long"))
	})?;
	c.wait("host stopped by the overrun", || lua_hosts() == before)?;
	check(shown_error(root.upcast_ref()), || "error page not shown".into())?;
	// Five quick turns of the main loop: no tick blocks it any more.
	let t0 = std::time::Instant::now();
	for _ in 0..5 {
		c.wait("a turn", || true)?;
	}
	check(t0.elapsed() < std::time::Duration::from_millis(500), || {
		format!("{:?}", t0.elapsed())
	})?;
	drop(root);
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;

	// A handler of 300 ms under a 10 ms timer stays inside the time limit; the app rests four times as long
	// between ticks, so the main loop is free most of the time.
	let path = c.docs.join("zzluaslow.tns");
	let source = "timer.start(0.01)\nfunction on.timer()\n  local t = timer.getMilliSecCounter()\n  \
		while timer.getMilliSecCounter() - t < 300 do end\nend\n";
	let bytes = Document::new(NewApp::Lua { source: source.into() })
		.save()
		.map_err(|e| e.to_string())?;
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("Lua document", || w.document_titles().len() == open + 1)?;
	let (start, mut blocked) = (std::time::Instant::now(), std::time::Duration::ZERO);
	while start.elapsed() < std::time::Duration::from_secs(3) {
		let t = std::time::Instant::now();
		c.wait("a turn", || true)?;
		if t.elapsed() > std::time::Duration::from_millis(100) {
			blocked += t.elapsed();
		}
	}
	check(blocked < std::time::Duration::from_millis(1200), || {
		format!("main loop blocked {blocked:?} of 3 s")
	})?;
	check(lua_hosts() == before + 1, || "the slow script was stopped".into())?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;

	// The same for a paint of 300 ms that a 10 ms timer and the paint itself invalidate (defect row 64): the draw
	// function runs on.paint on the GTK thread, so a redraw rests too.
	let path = c.docs.join("zzluaslowpaint.tns");
	let source = "timer.start(0.01)\nfunction on.timer() platform.window:invalidate() end\n\
		function on.paint(gc)\n  local t = timer.getMilliSecCounter()\n  \
		while timer.getMilliSecCounter() - t < 300 do end\n  platform.window:invalidate()\nend\n";
	let bytes = Document::new(NewApp::Lua { source: source.into() })
		.save()
		.map_err(|e| e.to_string())?;
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("Lua document", || w.document_titles().len() == open + 1)?;
	let (start, mut blocked) = (std::time::Instant::now(), std::time::Duration::ZERO);
	while start.elapsed() < std::time::Duration::from_secs(3) {
		let t = std::time::Instant::now();
		c.wait("a turn", || true)?;
		if t.elapsed() > std::time::Duration::from_millis(100) {
			blocked += t.elapsed();
		}
	}
	check(blocked < std::time::Duration::from_millis(1200), || {
		format!("main loop blocked {blocked:?} of 3 s by a slow paint")
	})?;
	check(lua_hosts() == before + 1, || "the slow painter was stopped".into())?;
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)?;

	// on.paint fails inside the draw function: the error page still takes the page's place.
	let path = c.docs.join("zzluapaint.tns");
	let source = "function on.paint(gc)\n  gc:drawString('x', 1, 1)\n  local t = nil\n  t.x = 1\nend\n";
	let bytes = Document::new(NewApp::Lua { source: source.into() })
		.save()
		.map_err(|e| e.to_string())?;
	std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("Lua document", || w.document_titles().len() == open + 1)?;
	let root = tab(c)?.window().ok_or("no window")?.win.clone();
	c.wait("paint error page shown", || shown_error(root.upcast_ref()))?;
	check(
		super::common::texts(root.upcast_ref())
			.iter()
			.any(|s| s.ends_with("Line 4:\nattempt to index local 't' (a nil value)")),
		|| "paint error text".into(),
	)?;
	c.h.shot("lua-paint-error.png")?;
	drop(root);
	w.activate("close-document");
	c.wait("closed", || w.document_titles().len() == open)
}

/// Whether TI's error page of a Lua page shows below `w`.
fn shown_error(w: &gtk::Widget) -> bool {
	if w.has_css_class("lua-error") {
		return w.is_mapped();
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if shown_error(&ch) {
			return true;
		}
		c = ch.next_sibling();
	}
	false
}
