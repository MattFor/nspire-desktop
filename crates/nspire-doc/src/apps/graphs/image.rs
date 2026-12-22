//! Pictures behind a page: `gg:wdgt type="Image"` on Graphs and Geometry, `dg:wdgt` on Data & Statistics, with the picture in an attachment.

use super::{Error, Ns, append, fields, invalid, parse_number, set_text, structure};
use crate::xml::Element;

/// The page a picture's place is measured on, in handheld pixels.
const PAGE: [f64; 2] = [318.0, 212.0];

/// A picture behind the page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageImage {
	/// Its attachment, `7F90D22CC0AF4F48759A41D8C006F525.BMP`.
	pub name: String,
	/// x, y, width and height as parts of the page, from its top left corner.
	pub at: [f64; 4],
}

/// Whether `at` is a place TI can hold.
fn usable(at: [f64; 4]) -> bool {
	at.iter().all(|v| v.is_finite() && v.abs() <= 100.0) && at[2] > 0.0 && at[3] > 0.0
}

fn is_image(e: &Element, ns: &Ns) -> bool {
	ns.is(e, "wdgt") && e.attr("type").as_deref() == Some("Image")
}

pub(crate) fn images_of(w: &Element, ns: &Ns) -> Vec<PageImage> {
	w.elements().filter_map(|e| image_of(e, ns)).collect()
}

/// The picture `e` is, if it is one with a usable place.
fn image_of(e: &Element, ns: &Ns) -> Option<PageImage> {
	let number = |k: &str| ns.text(e, k).and_then(|t| parse_number(&t));
	let at = [
		number("ratiox")?,
		number("ratioy")?,
		number("ratiow")?,
		number("ratioh")?,
	];
	let name = ns.text(e, "name")?.trim().to_owned();
	(is_image(e, ns) && usable(at)).then_some(PageImage { name, at })
}

/// `0.050000`, as TI writes these numbers.
fn six(v: f64) -> String {
	format!("{v:.6}")
}

/// A new picture of `size` pixels, before the page's other widgets, where TI has it.
pub(crate) fn add_image(w: &mut Element, ns: &Ns, name: &str, size: (u32, u32), at: [f64; 4]) -> Result<(), Error> {
	if !usable(at) || size.0 == 0 || size.1 == 0 {
		return Err(invalid("not a place for a picture"));
	}
	let p = ns.prefix();
	let (width, height) = (size.0.to_string(), size.1.to_string());
	let head = fields(
		p,
		&[("path", ""), ("name", name), ("width", &width), ("height", &height)],
	);
	let tail = fields(
		p,
		&[
			("scfactorw", &six(at[2] * PAGE[0] / f64::from(size.0))),
			("scfactorh", &six(at[3] * PAGE[1] / f64::from(size.1))),
			("ratiox", &six(at[0])),
			("ratioy", &six(at[1])),
			("ratiow", &six(at[2])),
			("ratioh", &six(at[3])),
			("transp", "0"),
			("appstate", "-1"),
			("ispinned", "0"),
			("bg", "1"),
		],
	);
	let xml = format!(
		"<{p}:wdgt type=\"Image\">{head}<{p}:crop x=\"0\" y=\"0\" w=\"{width}\" h=\"{height}\"/>{tail}</{p}:wdgt>"
	);
	let mut parsed = Element::new("wdgt");
	append(&mut parsed, ns, &xml)?;
	let before = w
		.indexed_elements()
		.find(|(_, e)| ns.is(e, "wdgt"))
		.map_or(w.children.len(), |(i, _)| i);
	w.children.splice(before..before, parsed.children);
	Ok(())
}

/// The fields TI has before a page's first picture. Without `icmode` its software does not draw the picture, and
/// its next save makes it 20 pixels wide.
const PLACE: [&str; 7] = ["icmode", "isx", "isy", "isw", "ish", "imgx", "imgy"];

/// Gives the page [`PLACE`] for its first picture, or takes it off a page without one.
pub(crate) fn set_place(w: &mut Element, ns: &Ns) -> Result<(), Error> {
	let Some(at) = images_of(w, ns).first().map(|i| i.at) else {
		let is = |e: &Element| PLACE.iter().any(|k| ns.is(e, k));
		w.children.retain(|c| c.as_element().is_none_or(|e| !is(e)));
		return Ok(());
	};
	let edge = |i: usize| (at[i] * PAGE[i]).floor().to_string();
	let (x, y) = (edge(0), edge(1));
	if ns.child(w, PLACE[0]).is_some() {
		set_text(w, ns, "imgx", &x);
		set_text(w, ns, "imgy", &y);
		return Ok(());
	}
	// The page's own mode: 1 graphing, 2 plane geometry.
	let mode = ns.child(w, "fig").and_then(|f| ns.text(f, "mode"));
	let mode = mode.as_deref().map_or("1", str::trim);
	let values = [mode, "0", "0", "0", "0", &x, &y];
	let list: Vec<(&str, &str)> = PLACE.into_iter().zip(values).collect();
	let mut parsed = Element::new("wdgt");
	append(&mut parsed, ns, &fields(ns.prefix(), &list))?;
	let before = w
		.indexed_elements()
		.find(|(_, e)| ns.is(e, "wdgt"))
		.map_or(w.children.len(), |(i, _)| i);
	w.children.splice(before..before, parsed.children);
	Ok(())
}

fn position(w: &Element, ns: &Ns, index: usize) -> Result<usize, Error> {
	let mut images = w.indexed_elements().filter(|(_, e)| image_of(e, ns).is_some());
	images
		.nth(index)
		.map(|(i, _)| i)
		.ok_or_else(|| invalid("no such picture"))
}

/// Moves and resizes the picture `index`; TI keeps the size of the picture itself.
pub(crate) fn place_image(w: &mut Element, ns: &Ns, index: usize, at: [f64; 4]) -> Result<(), Error> {
	if !usable(at) {
		return Err(invalid("not a place for a picture"));
	}
	let i = position(w, ns, index)?;
	let e = w.children[i].as_element_mut().ok_or_else(|| structure("wdgt"))?;
	let side = |k: &str| ns.text(e, k).and_then(|t| parse_number(&t)).filter(|v| *v > 0.0);
	let (width, height) = (side("width"), side("height"));
	for (k, v) in ["ratiox", "ratioy", "ratiow", "ratioh"].iter().zip(at) {
		set_text(e, ns, k, &six(v));
	}
	if let Some(width) = width {
		set_text(e, ns, "scfactorw", &six(at[2] * PAGE[0] / width));
	}
	if let Some(height) = height {
		set_text(e, ns, "scfactorh", &six(at[3] * PAGE[1] / height));
	}
	Ok(())
}

pub(crate) fn remove_image(w: &mut Element, ns: &Ns, index: usize) -> Result<(), Error> {
	let i = position(w, ns, index)?;
	w.children.remove(i);
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::{Ns, images_of, set_place};
	use crate::apps::{Graphs, GraphsEdit, PageImage};
	use crate::image::Image;
	use crate::{App, Document, Edit, NewApp, PaneId};

	const PANE: PaneId = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};

	fn graphs(doc: &Document) -> Graphs {
		match doc.pane(PANE).and_then(|p| p.app()) {
			Ok(App::Graphs(g)) => g,
			other => panic!("not a Graphs page: {other:?}"),
		}
	}

	/// A page without the fields before its picture gets them, and one of TI's keeps its `icmode`.
	#[test]
	fn an_older_page_gets_the_fields_of_its_picture() {
		let page = |fields: &str| {
			let xml = format!(
				"<wdgt xmlns:gg=\"urn:TI.GeoGrapher\"><gg:fig></gg:fig>{fields}<gg:wdgt type=\"Image\"><gg:name>a.BMP</gg:name>\
				 <gg:ratiox>0.5</gg:ratiox><gg:ratioy>0.25</gg:ratioy><gg:ratiow>0.1</gg:ratiow><gg:ratioh>0.1</gg:ratioh>\
				 </gg:wdgt></wdgt>"
			);
			crate::xml::parse(&xml).expect("parses").root
		};
		let ns = Ns::fixed("gg", "urn:TI.GeoGrapher");
		let fields = |mode: &str, x: &str, y: &str| {
			format!(
				"<gg:icmode>{mode}</gg:icmode><gg:isx>0</gg:isx><gg:isy>0</gg:isy><gg:isw>0</gg:isw><gg:ish>0</gg:ish>\
				 <gg:imgx>{x}</gg:imgx><gg:imgy>{y}</gg:imgy>"
			)
		};
		let mut old = page("");
		assert_eq!(images_of(&old, &ns).len(), 1);
		set_place(&mut old, &ns).expect("set");
		assert_eq!(old.to_xml(), page(&fields("1", "159", "53")).to_xml());
		let mut of_ti = page(&fields("4", "0", "0"));
		set_place(&mut of_ti, &ns).expect("set");
		assert_eq!(of_ti.to_xml(), page(&fields("4", "159", "53")).to_xml());
	}

	/// The numbers are those of a picture on a Graphs page of TI's own Getting Started document.
	#[test]
	fn a_picture_on_a_geometry_page_names_its_mode() {
		let mut doc = Document::new(NewApp::Geometry);
		let add = GraphsEdit::AddImage {
			name: "A.BMP".into(),
			size: (160, 120),
			at: [0.056_604, 0.0, 0.886_792, 1.0],
		};
		doc.apply(Edit::Graphs { pane: PANE, edit: add }).expect("placed");
		let xml = doc.problem(0).expect("problem").element().to_xml();
		assert!(
			xml.contains("<gg:mode>2</gg:mode>") && xml.contains("</gg:fig><gg:icmode>2</gg:icmode>"),
			"{xml}"
		);
		assert!(xml.contains("<gg:imgx>18</gg:imgx><gg:imgy>0</gg:imgy>"));
	}

	#[test]
	fn a_picture_is_kept_as_ti_keeps_it() {
		let mut doc = Document::new(NewApp::Graphs);
		let image = Image {
			width: 240,
			height: 179,
			rgba: vec![255; 240 * 179 * 4],
		};
		let name = doc.next_image_name(&image).expect("encodes");
		doc.apply(Edit::AddImage { image }).expect("added");
		let at = [0.05, 0.0, 0.89, 1.0];
		let edit = |edit| Edit::Graphs { pane: PANE, edit };
		let add = GraphsEdit::AddImage {
			name: name.clone(),
			size: (240, 179),
			at,
		};
		doc.apply(edit(add)).expect("placed");
		let xml = |doc: &Document| doc.problem(0).expect("problem").element().to_xml();
		let part = format!(
			"</gg:fig><gg:icmode>1</gg:icmode><gg:isx>0</gg:isx><gg:isy>0</gg:isy><gg:isw>0</gg:isw><gg:ish>0</gg:ish>\
			 <gg:imgx>15</gg:imgx><gg:imgy>0</gg:imgy><gg:wdgt type=\"Image\"><gg:path></gg:path><gg:name>{name}</gg:name><gg:width>240</gg:width>\
			 <gg:height>179</gg:height><gg:crop x=\"0\" y=\"0\" w=\"240\" h=\"179\"/><gg:scfactorw>1.179250</gg:scfactorw>\
			 <gg:scfactorh>1.184358</gg:scfactorh><gg:ratiox>0.050000</gg:ratiox><gg:ratioy>0.000000</gg:ratioy>\
			 <gg:ratiow>0.890000</gg:ratiow><gg:ratioh>1.000000</gg:ratioh><gg:transp>0</gg:transp>\
			 <gg:appstate>-1</gg:appstate><gg:ispinned>0</gg:ispinned><gg:bg>1</gg:bg></gg:wdgt><gg:wdgt type=\"Container\">"
		);
		assert!(xml(&doc).contains(&part), "{}", xml(&doc));
		assert_eq!(graphs(&doc).images, [PageImage { name: name.clone(), at }]);
		let at = [0.5, 0.25, 0.25, 0.5];
		doc.apply(edit(GraphsEdit::PlaceImage { index: 0, at })).expect("moved");
		assert_eq!(graphs(&doc).images[0].at, at);
		assert!(xml(&doc).contains("<gg:scfactorw>0.331250</gg:scfactorw>"));
		assert!(xml(&doc).contains("<gg:imgx>159</gg:imgx><gg:imgy>53</gg:imgy>"));
		for bad in [[0.0, 0.0, 0.0, 1.0], [f64::NAN, 0.0, 1.0, 1.0]] {
			assert!(doc.apply(edit(GraphsEdit::PlaceImage { index: 0, at: bad })).is_err());
		}
		assert!(doc.apply(edit(GraphsEdit::RemoveImage(1))).is_err());
		doc.apply(edit(GraphsEdit::RemoveImage(0))).expect("removed");
		assert!(!xml(&doc).contains("<gg:icmode>"));
		assert!(graphs(&doc).images.is_empty() && doc.file(&name).is_none());
		doc.undo().expect("undone");
		assert!(doc.file(&name).is_some());
	}
}
