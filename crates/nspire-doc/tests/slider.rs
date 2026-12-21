//! Sliders: the stored form, edits, undo and what a slider does not touch.

use nspire_doc::apps::{Slider, SliderEdit, slider_leaf, slider_of};
use nspire_doc::{Document, Edit, NewApp, PaneId};

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

fn sliders(doc: &Document) -> Vec<Slider> {
	doc.pane(PANE).expect("pane").sliders()
}

fn edit(doc: &mut Document, edit: SliderEdit) {
	doc.apply(Edit::Slider { pane: PANE, edit }).expect("edit");
}

#[test]
fn a_slider_survives_a_save_and_undo_restores_the_bytes() {
	for app in [NewApp::Graphs, NewApp::Geometry, NewApp::DataStats] {
		let mut doc = Document::new(app);
		let before = doc.save().unwrap();
		let mut a = Slider::new("a");
		a.max = "2\u{3c0}".into();
		a.digits = 16;
		a.place = [0.25, 0.5];
		edit(&mut doc, SliderEdit::Add(Box::new(a.clone())));
		edit(&mut doc, SliderEdit::Add(Box::new(Slider::new("b"))));
		let mut b = Slider::new("b");
		b.vertical = true;
		b.minimized = true;
		b.animate = true;
		b.show_scale = false;
		b.digits = 5;
		b.value = "0.25".into();
		edit(&mut doc, SliderEdit::Set(1, Box::new(b.clone())));
		assert_eq!(
			doc.problem(0).unwrap().page(0).unwrap().pane_count(),
			1,
			"a slider is no pane"
		);
		let doc2 = Document::open(&doc.save().unwrap()).unwrap();
		assert_eq!(sliders(&doc2), [a, b.clone()]);
		edit(&mut doc, SliderEdit::Remove(0));
		assert_eq!(sliders(&doc), [b]);
		while doc.undo().is_some() {}
		assert_eq!(doc.save().unwrap(), before);
	}
}

/// What TI's software 6.3 writes for Insert Slider and OK.
#[test]
fn a_new_slider_is_stored_as_ti_stores_it() {
	let fields = "Version=3.0 Name=v1 X=228 Y=53 Orientation=0 Animate=0 ShowVar=1 ShowScale=1 DisplayDigits=1 \
		NumberDigits=3 Value=1 Min=-5 Max=5 Step=0 RatioX=0.716981 RatioY=0.250000 Minimized=0 Auto=0 TrackSize=56 \
		LockedOnSerialization=0 VarNameIsDeleted=0 Height=82 Width=56 Style=0 SnapTo=0 Result=4 NumDec=3";
	for (app, prefix, before) in [
		(NewApp::Graphs, "gg", Some("Container")),
		(NewApp::DataStats, "dg", None),
	] {
		let field = |f: &str| {
			let (name, value) = f.split_once('=').expect("a field");
			format!("<{prefix}:Slider{name}>{value}</{prefix}:Slider{name}>")
		};
		let ti = format!(
			"<{prefix}:wdgt type=\"Slider\" ver=\"2.0\">{}</{prefix}:wdgt>",
			fields.split_whitespace().map(field).collect::<String>()
		);
		let mut doc = Document::new(app);
		edit(&mut doc, SliderEdit::Add(Box::new(Slider::new("v1"))));
		let xml = doc.pane(PANE).expect("pane").element().to_xml();
		assert!(xml.contains(&ti), "{ti}\n{xml}");
		let first = xml.find("type=\"Slider\"").expect("a slider");
		if let Some(b) = before.filter(|b| xml.contains(&format!("type=\"{b}\""))) {
			assert!(xml.find(&format!("type=\"{b}\"")).expect("it") < first);
		}
	}
	let mut min = Slider::new("v1");
	min.minimized = true;
	let mut doc = Document::new(NewApp::Graphs);
	edit(&mut doc, SliderEdit::Add(Box::new(Slider::new("v1"))));
	edit(&mut doc, SliderEdit::Set(0, Box::new(min)));
	let xml = doc.pane(PANE).expect("pane").element().to_xml();
	assert!(
		xml.contains("SliderHeight>56<") && xml.contains("SliderStyle>2<"),
		"{xml}"
	);
}

#[test]
fn a_change_keeps_what_it_is_not_about() {
	let mut doc = Document::new(NewApp::Graphs);
	edit(&mut doc, SliderEdit::Add(Box::new(Slider::new("a"))));
	let xml = |d: &Document| d.pane(PANE).unwrap().element().to_xml();
	let before = xml(&doc);
	let mut a = sliders(&doc).remove(0);
	a.value = "2".into();
	edit(&mut doc, SliderEdit::Set(0, Box::new(a)));
	assert_eq!(xml(&doc), before.replace("SliderValue>1<", "SliderValue>2<"));
	// A name of any length is read short and kept whole.
	let long = "a".repeat(300);
	edit(&mut doc, SliderEdit::Add(Box::new(Slider::new(&long))));
	let mut s = sliders(&doc).remove(1);
	assert_eq!(s.name.len(), 255);
	s.max = "7".into();
	edit(&mut doc, SliderEdit::Set(1, Box::new(s)));
	assert!(xml(&doc).contains(&long));
	edit(&mut doc, SliderEdit::Remove(1));
	assert!(
		doc.apply(Edit::Slider {
			pane: PANE,
			edit: SliderEdit::Remove(1)
		})
		.is_err()
	);
	let mut notes = Document::new(NewApp::Notes);
	let add = SliderEdit::Add(Box::new(Slider::new("a")));
	assert!(
		notes.apply(Edit::Slider { pane: PANE, edit: add }).is_err(),
		"a Notes slider is part of the text"
	);
}

#[test]
fn a_notes_leaf_holds_the_slider_as_text() {
	let leaf = slider_leaf(None, &Slider::new("a<b"));
	assert_eq!(slider_of(&leaf).map(|s| s.name).as_deref(), Some("a<b"));
	assert_eq!(slider_of(&nspire_doc::xml::Element::new("leaf")), None);
}
