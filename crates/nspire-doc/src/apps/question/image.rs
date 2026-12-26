//! Image questions (`qn:scrp`): labels or points on a picture **[files]**. TI keeps the question as the state of a
//! Lua program of its own, in the `sc:state` of a `qn:wdgt`: one statement `s["A"]["b"][1]=VALUE` for each value.
//! An edit replaces only the values that hold the answer there: TI leaves `qn:srsp` and `qn:vinfo` empty **[TI]**.

use std::collections::HashMap;
use std::ops::Range;

use super::super::lua::cdata;
use super::{Answer, Choice, Looks, MAX_TEXT, Ns, QuestionEdit, r2d_source};
use crate::apps::datastats::parse_number;
use crate::xml::Element;
use crate::{Error, structure};

/// The width of the page in the units of TI's program.
const WIDTH: f64 = 32000.0;

/// TI's own limit.
const MAX_SPOTS: usize = 35;

/// A picture with labels or points on it.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageQuestion {
	/// How it is answered.
	pub kind: SpotKind,
	/// The attachment of the picture.
	pub file: Option<String>,
	/// Where the picture is: x, y, width and height as parts of the page width, from under the question text.
	pub at: [f64; 4],
	/// The places to answer at.
	pub spots: Vec<Spot>,
	/// A label is right in capital and small letters.
	pub ignore_case: bool,
}

/// How the places of an image question are answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotKind {
	/// A text for each place.
	Label,
	/// One place.
	One,
	/// Any number of places.
	Several,
}

/// A place on the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
	/// Its letter: A to Z, then 1, 2, …
	pub name: String,
	/// Where its box or button is, as [`ImageQuestion::at`].
	pub at: [f64; 4],
	/// The width of the letter to the left of a box.
	pub letter: f64,
	/// The text the student gave it.
	pub text: String,
	/// The student chose it.
	pub selected: bool,
	/// It is one to choose.
	correct: bool,
	/// The teacher's text for it.
	accepted: String,
}

/// The places of the values in a state, by path (`DropZone.vScreen.1.2`). `None` when it is not such a state.
fn values(state: &str) -> Option<HashMap<String, Range<usize>>> {
	let mut out = HashMap::new();
	let mut rest = state.trim_start().strip_prefix("local s")?;
	loop {
		rest = rest.trim_start();
		if rest.trim_end() == "return s" {
			return Some(out);
		}
		rest = rest.strip_prefix('s')?;
		let mut path = String::new();
		while let Some(key) = rest.strip_prefix('[') {
			let (key, after) = match key.strip_prefix('"') {
				Some(key) => key.split_once("\"]")?,
				None => key.split_once(']')?,
			};
			if !path.is_empty() {
				path.push('.');
			}
			path.push_str(key);
			rest = after;
		}
		rest = rest.strip_prefix('=')?;
		let from = state.len() - rest.len();
		let end = value_end(rest)?;
		out.insert(path, from..from + end);
		rest = &rest[end..];
	}
}

/// Where the value at the start of `text` ends: a string may go over several lines.
fn value_end(text: &str) -> Option<usize> {
	if !text.starts_with('"') {
		return text.find(['\r', '\n']);
	}
	let mut escaped = false;
	for (i, c) in text.char_indices().skip(1) {
		match c {
			_ if escaped => escaped = false,
			'\\' => escaped = true,
			'"' => return Some(i + 1),
			_ => {}
		}
	}
	None
}

/// The text of a Lua string as `%q` writes it.
fn unquoted(value: &str) -> Option<String> {
	let mut chars = value.strip_prefix('"')?.strip_suffix('"')?.chars().peekable();
	let mut out = String::new();
	while let Some(c) = chars.next() {
		if c != '\\' {
			out.push(c);
			continue;
		}
		let c = chars.next()?;
		out.push(match c {
			'r' => '\r',
			'n' => '\n',
			'0'..='9' => {
				let mut code = c.to_digit(10)?;
				for _ in 0..2 {
					let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) else {
						break;
					};
					code = code * 10 + d;
					chars.next();
				}
				char::from_u32(code)?
			}
			c => c,
		});
	}
	Some(out)
}

fn quoted(text: &str) -> String {
	format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A to Z, then 1, 2, … **[TI]**
fn letter(index: usize) -> String {
	match u8::try_from(index) {
		Ok(i @ 0..26) => char::from(b'A' + i).to_string(),
		_ => (index - 25).to_string(),
	}
}

fn text_key(i: usize) -> String {
	format!("QuestionProperties.answers.{}.text", i + 1)
}

fn selected_key(i: usize) -> String {
	format!("QuestionProperties.answers.{}.isSelected", i + 1)
}

const RESPONSE: &str = "QuestionProperties.rfmt";

/// Whether the page shows the correct answer; Clear Answers ends that **[TI]**.
const SHOWN: &str = "QuestionProperties.showCorrect";

/// The widget with the program, in `qn:ques`.
fn program(ques: &Element, ns: &Ns) -> Option<(usize, Ns)> {
	let (i, w) = ns.find(ques, "wdgt")?;
	Some((i, Ns::of(w, "urn:TI.ScriptApp")?))
}

/// The image question in `qn:ques` and its text. `None` when it has another form, which is then never written.
pub(super) fn read(ques: &Element, ns: &Ns) -> Option<(ImageQuestion, (String, Looks))> {
	let (i, sc) = program(ques, ns)?;
	let w = ques.children[i].as_element()?;
	let state = sc.text(w, "state")?;
	let values = values(&state)?;
	let value = |key: &str| values.get(key).map(|r| state[r.clone()].trim_end());
	let text = |key: &str| unquoted(value(key)?);
	let place = |i: usize| -> Option<[f64; 4]> {
		let mut at = [0.0; 4];
		for (k, v) in at.iter_mut().enumerate() {
			let n = parse_number(value(&format!("DropZone.vScreen.{i}.{}", k + 1))?)? / WIDTH;
			*v = Some(n).filter(|n| n.abs() <= 10.0)?;
		}
		(at[2] >= 0.0 && at[3] >= 0.0).then_some(at)
	};
	let kind = match value("QuestionProperties.rfmtid")? {
		"1" => SpotKind::One,
		"2" => SpotKind::Several,
		"5" => SpotKind::Label,
		_ => return None,
	};
	value(RESPONSE)?;
	let mut spots = Vec::new();
	while values.contains_key(&format!("QuestionProperties.answers.{}", spots.len() + 1)) {
		let i = spots.len();
		let key = |name: &str| format!("QuestionProperties.answers.{}.{name}", i + 1);
		let mut at = place(i + 2)?;
		let letter_width = value(&format!("DropZone.vScreen.{}.5", i + 2)).and_then(parse_number);
		let letter_width = letter_width.map_or(0.0, |w| (w / WIDTH).clamp(0.0, 1.0));
		if kind == SpotKind::Label {
			at[0] = at[0].max(letter_width);
		}
		spots.push(Spot {
			name: letter(i),
			at,
			letter: letter_width,
			text: text(&text_key(i))?,
			selected: value(&selected_key(i))? == "true",
			correct: value(&key("isCorrect")) == Some("true"),
			accepted: text(&key("correctAnswer")).unwrap_or_default(),
		});
		if spots.len() > MAX_SPOTS {
			return None;
		}
	}
	// The picture is placed by its centre.
	let [x, y, width, height] = place(1).unwrap_or_default();
	let image = sc
		.children(w, "wdgt")
		.find(|e| e.attr("type").as_deref() == Some("Image"));
	let question = ImageQuestion {
		kind,
		file: image.and_then(|i| sc.text(i, "name")).map(|n| n.trim().to_owned()),
		at: [x - width / 2.0, y - height / 2.0, width, height],
		spots,
		ignore_case: value("QuestionProperties.ignoreCase") == Some("true"),
	};
	let prompt = text("QuestionProperties.prompt").unwrap_or_default();
	Some((question, r2d_source(prompt.trim_end_matches('\0'))))
}

impl ImageQuestion {
	/// The places as the choices of a multiple-choice question; none for labels.
	pub(super) fn choices(&self) -> Vec<Choice> {
		let spots = self.spots.iter().filter(|_| self.kind != SpotKind::Label);
		let choice = |(i, s): (usize, &Spot)| Choice {
			id: Some((i + 1).to_string()),
			text: s.name.clone(),
			looks: Vec::new(),
			correct: s.correct,
		};
		spots.enumerate().map(choice).collect()
	}

	pub(super) fn answer(&self) -> Option<Answer> {
		if self.kind == SpotKind::Label {
			let texts: Vec<String> = self.spots.iter().map(|s| s.text.clone()).collect();
			return texts.iter().any(|t| !t.is_empty()).then_some(Answer::Labels(texts));
		}
		let chosen: Vec<u32> = (1..)
			.zip(&self.spots)
			.filter(|(_, s)| s.selected)
			.map(|(i, _)| i)
			.collect();
		(!chosen.is_empty()).then_some(Answer::Choices(chosen))
	}

	/// Every label must be there and be the teacher's, but for spaces at its ends **[TI]**.
	pub(super) fn check(&self, texts: &[String]) -> Option<bool> {
		if self.spots.iter().all(|s| s.accepted.trim().is_empty()) {
			return None;
		}
		let same = |a: &str, b: &str| match self.ignore_case {
			true => a.trim().to_lowercase() == b.trim().to_lowercase(),
			false => a.trim() == b.trim(),
		};
		let right = |(t, s): (&String, &Spot)| !t.is_empty() && same(t, &s.accepted);
		Some(texts.len() == self.spots.len() && texts.iter().zip(&self.spots).all(right))
	}

	/// The correct answer as TI writes it: a line for each label, the letters of the points.
	pub(super) fn correct_answer(&self) -> Option<String> {
		if self.kind == SpotKind::Label {
			let lines: Vec<String> = self
				.spots
				.iter()
				.map(|s| format!("{}: {}", s.name, s.accepted))
				.collect();
			return self.check(&[]).map(|_| lines.join("\n"));
		}
		let right: Vec<&str> = self
			.spots
			.iter()
			.filter(|s| s.correct)
			.map(|s| s.name.as_str())
			.collect();
		(!right.is_empty()).then(|| right.join(", "))
	}

	/// The response as TI's program puts it together: a quote in a label stays as it is.
	fn response(&self, texts: &[String], chosen: &[u32]) -> String {
		let ids = || chosen.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
		match self.kind {
			SpotKind::Label => {
				let parts: Vec<String> = texts.iter().map(|t| format!("text(\"{t}\")")).collect();
				parts.join("\u{a6}")
			}
			SpotKind::One => format!("choice({})", ids()),
			SpotKind::Several => format!("choices({{{}}})", ids()),
		}
	}
}

/// Stores or clears the answer of `image`, the image question in `ques`.
pub(super) fn apply(ques: &mut Element, ns: &Ns, image: &ImageQuestion, edit: QuestionEdit) -> Result<(), Error> {
	let count = image.spots.len();
	let (texts, chosen) = match (edit, image.kind) {
		(QuestionEdit::Clear, _) => (vec![String::new(); count], Vec::new()),
		(QuestionEdit::Answer(Answer::Labels(texts)), SpotKind::Label) if texts.len() == count => (texts, Vec::new()),
		(QuestionEdit::Answer(Answer::Choices(mut ids)), kind @ (SpotKind::One | SpotKind::Several))
			if (kind == SpotKind::Several || ids.len() == 1)
				&& ids.iter().all(|&i| (1..=count).contains(&(i as usize))) =>
		{
			ids.sort_unstable();
			ids.dedup();
			(Vec::new(), ids)
		}
		_ => return Err(crate::invalid("this answer does not fit the question")),
	};
	if texts.iter().any(|t| t.chars().count() > MAX_TEXT) {
		return Err(crate::invalid("the answer is too long"));
	}
	for t in &texts {
		super::super::check_text(t)?;
		if t.contains(['\r', '\n']) {
			return Err(crate::invalid("a label is one line of text"));
		}
	}
	let (at, sc) = program(ques, ns).ok_or_else(|| structure("the program of an image question"))?;
	let w = ques.children[at].as_element_mut().ok_or_else(|| structure("wdgt"))?;
	let (i, state) = sc.find(w, "state").ok_or_else(|| structure("sc:state"))?;
	let mut state = state.text();
	let values = values(&state).ok_or_else(|| structure("sc:state"))?;
	let mut edits = vec![(RESPONSE.to_owned(), quoted(&image.response(&texts, &chosen)))];
	edits.extend((0..count).map(|i| match image.kind {
		SpotKind::Label => (text_key(i), quoted(&texts[i])),
		_ => (selected_key(i), chosen.contains(&(i as u32 + 1)).to_string()),
	}));
	if chosen.is_empty() && texts.iter().all(String::is_empty) && values.contains_key(SHOWN) {
		edits.push((SHOWN.to_owned(), "false".to_owned()));
	}
	let mut places = Vec::new();
	for (key, new) in edits {
		let place = values.get(&key).ok_or_else(|| structure("sc:state"))?;
		places.push((place.clone(), new));
	}
	// From the end, so that the places before stay right.
	places.sort_by_key(|(place, _)| std::cmp::Reverse(place.start));
	for (place, new) in places {
		state.replace_range(place, &new);
	}
	let stored = w.children[i].as_element_mut().ok_or_else(|| structure("sc:state"))?;
	stored.children = cdata(&state);
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::apps::{App, Question};
	use crate::image::Image;
	use crate::{Document, Edit, PageId, PaneId};

	const PANE: PaneId = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};
	const FILE: &str = "0123456789ABCDEF0123456789ABCDEF.BMP";

	/// A state as TI writes it, for a question with two places. The text has a line break, as a string may.
	fn state(rfmtid: u32, response: &str) -> String {
		let answers: String = (1..=2)
			.map(|i| {
				let at = format!("s[\"QuestionProperties\"][\"answers\"][{i}]");
				format!(
					"{at}={{}}\n{at}[\"correctAnswer\"]=\"Right {i}\"\n{at}[\"text\"]=\"\"\n{at}[\"isSelected\"]=false\n\
					 {at}[\"isCorrect\"]={}\n",
					i == 2
				)
			})
			.collect();
		let places = [
			[16000, 8000, 16000, 16000],
			[2000, 4000, 8000, 2800],
			[20000, 4000, 8000, 2800],
		];
		let places: String = (1..)
			.zip(places)
			.map(|(i, at)| {
				let numbers = (1..)
					.zip(at)
					.map(|(k, v)| format!("s[\"DropZone\"][\"vScreen\"][{i}][{k}]={v}\n"));
				format!(
					"s[\"DropZone\"][\"vScreen\"][{i}]={{}}\n{}",
					numbers.collect::<String>()
				)
			})
			.collect();
		format!(
			"local s\ns={{}}\ns[\"QuestionProperties\"]={{}}\ns[\"QuestionProperties\"][\"showCorrect\"]=true\n\
			 s[\"QuestionProperties\"][\"rfmt\"]={}\ns[\"QuestionProperties\"][\"answers\"]={{}}\n{answers}\
			 s[\"QuestionProperties\"][\"ignoreCase\"]=true\ns[\"QuestionProperties\"][\"rfmtid\"]={rfmtid}\n\
			 s[\"QuestionProperties\"][\"prompt\"]=\"<r2dtotree><node name=\\\"1doc\\\">\\\n<node \
			 name=\\\"1para\\\"><node name=\\\"1rtline\\\"><leaf name=\\\"1word\\\">Say \\\"\\\\what\\\"</leaf></node></node>\
			 </node></r2dtotree>\\000\"\ns[\"DropZone\"]={{}}\ns[\"DropZone\"][\"vScreen\"]={{}}\n{places}\
			 s[\"DropZone\"][\"vScreen\"][2][5]=1600\ns[\"DropZone\"][\"vScreen\"][3][5]=1600\n\
			 s[\"DropZone\"][\"responseType\"]=2\nreturn s",
			quoted(response)
		)
	}

	fn document(state: &str) -> Document {
		let mut pkg = nspire_tns::Package::read(&nspire_tns::notes("", "x").unwrap()).unwrap();
		let e = pkg.entries.iter_mut().find(|e| e.name == "Problem1.xml").unwrap();
		let header = e.cipher_header();
		let xml = format!(
			"<?xml version=\"1.0\" encoding=\"UTF-8\" ?><prob xmlns=\"urn:TI.Problem\" ver=\"1.0\" pbname=\"\"><sym></sym>\
			 <card clay=\"0\" h1=\"10000\" h2=\"10000\" w1=\"10000\" w2=\"10000\"><isDummyCard>0</isDummyCard><flag>0</flag>\
			 <wdgt xmlns:qn=\"urn:TI.QuestionApp\" type=\"TI.QuestionApp\" ver=\"1.0\"><qn:mFlags>0</qn:mFlags>\
			 <qn:value>7</qn:value><qn:schk>true</qn:schk><qn:ques tmpl=\"32768\" vers=\"2.0\"><qn:scrp></qn:scrp>\
			 <qn:srsp><qn:frsp></qn:frsp></qn:srsp><qn:vinfo><qn:rfmt></qn:rfmt></qn:vinfo><qn:wdgt \
			 xmlns:sc=\"urn:TI.ScriptApp\" type=\"TI.ScriptApp\" ver=\"1.0\"><sc:script version=\"33751555\" id=\"2\"> \
			 </sc:script><sc:state><![CDATA[{state}]]></sc:state><sc:wdgt type=\"Image\"><sc:name>{FILE}</sc:name>\
			 </sc:wdgt></qn:wdgt></qn:ques></wdgt></card></prob>"
		);
		e.set_xml(&xml, header).unwrap();
		let mut doc = Document::open(&pkg.write().unwrap()).unwrap();
		let dot = Image {
			width: 1,
			height: 1,
			rgba: vec![255; 4],
		};
		let data = dot.to_bmp().unwrap();
		doc.apply(Edit::SetFile {
			name: FILE.into(),
			data: Some(data),
		})
		.unwrap();
		doc
	}

	fn question(doc: &Document) -> Question {
		match doc.pane(PANE).unwrap().app() {
			Ok(App::Question(q)) => q,
			other => panic!("not a Question page: {other:?}"),
		}
	}

	fn xml(doc: &Document) -> String {
		doc.problem(0).unwrap().element().to_xml()
	}

	fn edit(doc: &mut Document, edit: QuestionEdit) -> Result<(), Error> {
		doc.apply(Edit::Question { pane: PANE, edit }).map(|_| ())
	}

	fn no(_: &str, _: &str) -> bool {
		false
	}

	#[test]
	fn labels_are_answered_in_the_state_alone() {
		let before = state(5, "text(\"\")\u{a6}text(\"\")");
		let mut doc = document(&before);
		let start = xml(&doc);
		let q = question(&doc);
		let image = q.image.clone().unwrap();
		assert_eq!(
			(q.prompt.as_str(), q.answer(), image.kind),
			("Say \"\\what\"", None, SpotKind::Label)
		);
		assert_eq!((image.at, image.file.as_deref()), ([0.25, 0.0, 0.5, 0.5], Some(FILE)));
		let spot = &image.spots[1];
		assert_eq!((spot.name.as_str(), spot.at[0], spot.letter), ("B", 0.625, 0.05));

		let given = Answer::Labels(vec![" right 1".into(), "a\\ \"b\" ]]> c".into()]);
		edit(&mut doc, QuestionEdit::Answer(given.clone())).unwrap();
		let q = question(&doc);
		assert_eq!((q.answer(), q.check(&given, &mut no)), (Some(given), Some(false)));
		let empty = quoted("text(\"\")\u{a6}text(\"\")");
		let new = quoted("text(\" right 1\")\u{a6}text(\"a\\ \"b\" ]]> c\")");
		let want = before
			.replacen(&empty, &new, 1)
			.replacen("[1][\"text\"]=\"\"", "[1][\"text\"]=\" right 1\"", 1)
			.replacen("[2][\"text\"]=\"\"", "[2][\"text\"]=\"a\\\\ \\\"b\\\" ]]> c\"", 1);
		assert_eq!(
			xml(&doc),
			start.replace(&before, &want.replace("]]>", "]]]]><![CDATA[>"))
		);
		// Saved and opened again, it is the same answer.
		let again = Document::open(&doc.save().unwrap()).unwrap();
		assert_eq!(question(&again).answer(), q.answer());

		let right = |a: &str, b: &str| q.check(&Answer::Labels(vec![a.into(), b.into()]), &mut no);
		assert_eq!(
			(right("RIGHT 1", "Right 2 "), right("Right 1", "")),
			(Some(true), Some(false))
		);
		assert_eq!(q.correct_answer().as_deref(), Some("A: Right 1\nB: Right 2"));

		let spaced = Answer::Labels(vec!["a\tb\u{7f}".into(), String::new()]);
		edit(&mut doc, QuestionEdit::Answer(spaced.clone())).unwrap();
		assert_eq!(question(&doc).answer(), Some(spaced));
		doc.undo().unwrap();

		// Clear Answers takes the shown answer off too; done again it is no step.
		edit(&mut doc, QuestionEdit::Clear).unwrap();
		doc.begin("Clear Answers");
		edit(&mut doc, QuestionEdit::Clear).unwrap();
		assert!(!doc.commit());
		assert_eq!(
			xml(&doc),
			start.replace("\"showCorrect\"]=true", "\"showCorrect\"]=false")
		);
		doc.undo().unwrap();
		doc.undo().unwrap();
		assert_eq!(xml(&doc), start);
		for bad in [vec!["one".to_owned()], vec!["a\nb".to_owned(), String::new()]] {
			assert!(edit(&mut doc, QuestionEdit::Answer(Answer::Labels(bad))).is_err());
		}
		assert!(edit(&mut doc, QuestionEdit::Answer(Answer::Choices(vec![1]))).is_err());
	}

	#[test]
	fn points_are_chosen() {
		let mut doc = document(&state(1, "choice()"));
		let choose = |ids: &[u32]| QuestionEdit::Answer(Answer::Choices(ids.to_vec()));
		edit(&mut doc, choose(&[1])).unwrap();
		edit(&mut doc, choose(&[2])).unwrap();
		assert!(xml(&doc).contains("[\"rfmt\"]=\"choice(2)\""));
		let q = question(&doc);
		let check = |ids: &[u32]| q.check(&Answer::Choices(ids.to_vec()), &mut no);
		assert_eq!((q.answer(), q.choices.len()), (Some(Answer::Choices(vec![2])), 2));
		assert_eq!(
			(check(&[2]), check(&[1]), q.correct_answer().as_deref()),
			(Some(true), Some(false), Some("B"))
		);
		for bad in [&[1, 2][..], &[], &[0], &[3]] {
			assert!(edit(&mut doc, choose(bad)).is_err(), "{bad:?}");
		}
		let mut doc = document(&state(2, "choices({})"));
		edit(&mut doc, choose(&[2, 1])).unwrap();
		assert!(xml(&doc).contains("[\"rfmt\"]=\"choices({1,2})\""));
		edit(&mut doc, QuestionEdit::Clear).unwrap();
		assert!(xml(&doc).contains("[\"rfmt\"]=\"choices({})\"") && question(&doc).answer().is_none());
	}

	/// A state of another form is shown as a question that cannot be answered, and never written.
	#[test]
	fn other_states_stay_as_they_are() {
		let good = state(5, "");
		let bad = [
			String::new(),
			good.replace("return s", ""),
			good.replace("[\"rfmtid\"]=5", "[\"rfmtid\"]=7"),
			good.replace("[1][\"text\"]=\"\"", "[1][\"text\"]=nil"),
			good.replace("[2][3]=8000", "[2][3]=1e300"),
			good.replace("[\"rfmtid\"]=5\n", "[\"rfmtid\"]=\"5\n"),
			good.replace("s[\"DropZone\"][\"vScreen\"][3]", "s[\"DropZone\"][\"vScreen\"][4]"),
		];
		for state in bad {
			let mut doc = document(&state);
			let before = xml(&doc);
			let q = question(&doc);
			assert!(q.image.is_none() && q.answer().is_none(), "{state}");
			let answer = Answer::Labels(vec!["a".into(), "b".into()]);
			assert!(edit(&mut doc, QuestionEdit::Answer(answer)).is_err());
			assert_eq!(xml(&doc), before);
		}
	}

	#[test]
	fn a_copied_page_brings_its_picture() {
		let doc = document(&state(1, "choice()"));
		let page = doc.copy_page(PageId { problem: 0, page: 0 }).unwrap();
		let mut other = Document::open(&nspire_tns::notes("", "x").unwrap()).unwrap();
		let at = PageId { problem: 0, page: 0 };
		other.apply(Edit::PastePage { at, page }).unwrap();
		let q = question(&other);
		let file = q.image.unwrap().file.unwrap();
		assert_eq!(other.file(&file).map(|f| &f.data), doc.file(FILE).map(|f| &f.data));
		assert!(other.file(&file).is_some());
	}
}
