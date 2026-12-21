//! Sliders: one form for every application that shows them. Graphs, Geometry and Data & Statistics hold a slider as
//! a `wdgt type="Slider"` child of their own `wdgt`; Notes keeps the same XML as text in the `sliderString` of an
//! inline leaf.

use super::graphs::ti_number;
use super::notes::parse_inner;
use crate::xml::{Element, Node};
use crate::{Error, invalid};

/// A slider as the document stores it. The numbers are texts, as typed in Slider Settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Slider {
	/// The variable.
	pub name: String,
	/// Its value when the page was stored; the variable itself wins when it exists.
	pub value: String,
	/// Minimum.
	pub min: String,
	/// Maximum.
	pub max: String,
	/// Step Size; `0` is Automatic.
	pub step: String,
	/// Style: vertical instead of horizontal.
	pub vertical: bool,
	/// Minimized: the name, the value and two arrows, without the track.
	pub minimized: bool,
	/// The slider moves by itself.
	pub animate: bool,
	/// Show Variable.
	pub show_variable: bool,
	/// Show Scale.
	pub show_scale: bool,
	/// Display Digits, the position in TI's list: 0 Auto, 1 Float, 2 to 13 Float 1 to 12, 14 to 26 Fix 0 to 12.
	pub digits: u8,
	/// The left and top edge as fractions of the page.
	pub place: [f64; 2],
	/// The track's length in handheld pixels.
	pub track: u32,
}

/// A change to the sliders of a pane, addressed by their order in it.
#[derive(Debug, Clone, PartialEq)]
pub enum SliderEdit {
	/// Adds a slider (not in Notes, where it is a part of the text).
	Add(Box<Slider>),
	/// Changes a slider.
	Set(usize, Box<Slider>),
	/// Deletes a slider; its variable stays.
	Remove(usize),
}

/// The size a slider's place is stored against: a handheld page without its frame.
const PAGE: [f64; 2] = [318.0, 212.0];

/// The track of a new slider in handheld pixels, and what its box is wider than the track.
const TRACK: u32 = 56;
const BOX: u32 = 26;

impl Slider {
	/// TI's new slider for `name`: 1 on −5 to 5, automatic steps, horizontal, Float 3, at the right of the page.
	pub fn new(name: &str) -> Slider {
		Slider {
			name: name.to_owned(),
			value: "1".into(),
			min: "-5".into(),
			max: "5".into(),
			step: "0".into(),
			vertical: false,
			minimized: false,
			animate: false,
			show_variable: true,
			show_scale: true,
			digits: 4,
			place: [0.716_981, 0.25],
			track: TRACK,
		}
	}

	/// The slider of a `wdgt type="Slider"`.
	pub(crate) fn read(e: &Element) -> Option<Slider> {
		if e.attr("type").as_deref() != Some("Slider") {
			return None;
		}
		let text = |local: &str| {
			e.elements()
				.find(|c| c.local_name() == local)
				// A file may hold anything, and each of these is laid out as one line.
				.map(|c| c.text().trim().chars().take(255).collect::<String>())
		};
		let flag = |local: &str, default: bool| text(local).map_or(default, |t| t != "0");
		let int = |local: &str| text(local).and_then(|t| number(&t));
		let new = Slider::new(&text("SliderName")?);
		let kind = int("SliderDisplayDigits").unwrap_or(1.0);
		let digits = int("SliderNumberDigits").unwrap_or(3.0).clamp(0.0, 12.0) as u8;
		Some(Slider {
			value: text("SliderValue").unwrap_or(new.value),
			min: text("SliderMin").unwrap_or(new.min),
			max: text("SliderMax").unwrap_or(new.max),
			step: text("SliderStep").unwrap_or(new.step),
			vertical: flag("SliderOrientation", false),
			minimized: flag("SliderMinimized", false),
			animate: flag("SliderAnimate", false),
			show_variable: flag("SliderShowVar", true),
			show_scale: flag("SliderShowScale", true),
			digits: match flag("SliderAuto", true) {
				true => 0,
				false if kind == 2.0 => digits + 14,
				false => digits + 1,
			},
			place: [
				int("SliderRatioX").unwrap_or(0.0).clamp(0.0, 1.0),
				int("SliderRatioY").unwrap_or(0.0).clamp(0.0, 1.0),
			],
			track: int("SliderTrackSize").map_or(TRACK, |t| t.clamp(24.0, 1000.0) as u32),
			name: new.name,
		})
	}

	/// Writes the slider into its element: a field it already has with the same meaning keeps its text.
	fn write(&self, e: &mut Element) {
		let old = Slider::read(e);
		let same = |f: fn(&Slider) -> &str, new: &str| old.as_ref().is_some_and(|o| f(o) == new);
		let prefix = e
			.name
			.rsplit_once(':')
			.map(|(p, _)| format!("{p}:"))
			.unwrap_or_default();
		let mut put = |local: &str, text: &str| {
			let now = e
				.children
				.iter_mut()
				.filter_map(Node::as_element_mut)
				.find(|c| c.local_name() == local);
			match now {
				Some(c) if c.text() == text => {}
				Some(c) => c.set_text(text),
				None => {
					e.self_closing = false;
					e.children
						.push(Node::Element(Element::with_text(&format!("{prefix}{local}"), text)));
				}
			}
		};
		let bit = |b: bool| if b { "1" } else { "0" };
		let moved = old.as_ref().is_none_or(|o| o.place != self.place);
		let [x, y] = [0, 1].map(|i| (self.place[i] * PAGE[i]).round());
		if old.is_none() {
			put("SliderVersion", "3.0");
		}
		if !same(|o| &o.name, &self.name) {
			put("SliderName", &self.name);
		}
		if moved {
			put("SliderX", &ti_number(x));
			put("SliderY", &ti_number(y));
		}
		put("SliderOrientation", bit(self.vertical));
		put("SliderAnimate", bit(self.animate));
		put("SliderShowVar", bit(self.show_variable));
		put("SliderShowScale", bit(self.show_scale));
		if old.as_ref().is_none_or(|o| o.digits != self.digits) {
			let (kind, digits) = match self.digits {
				0 => (1, 3),
				n @ 1..=13 => (1, n - 1),
				n => (2, (n - 14).min(12)),
			};
			put("SliderDisplayDigits", &kind.to_string());
			put("SliderNumberDigits", &digits.to_string());
		}
		for (local, text, get) in [
			("SliderValue", &self.value, (|o| &o.value) as fn(&Slider) -> &str),
			("SliderMin", &self.min, |o| &o.min),
			("SliderMax", &self.max, |o| &o.max),
			("SliderStep", &self.step, |o| &o.step),
		] {
			if !same(get, text) {
				put(local, text);
			}
		}
		if moved {
			put("SliderRatioX", &format!("{:.6}", self.place[0]));
			put("SliderRatioY", &format!("{:.6}", self.place[1]));
		}
		put("SliderMinimized", bit(self.minimized));
		put("SliderAuto", bit(self.digits == 0));
		put("SliderTrackSize", &self.track.to_string());
		if old.is_none() {
			put("SliderLockedOnSerialization", "0");
			put("SliderVarNameIsDeleted", "0");
		}
		// What TI derives from the fields above and never reads back.
		if old.as_ref().is_none_or(|o| o != self) {
			let height = if self.minimized { self.track } else { self.track + BOX };
			let style = if self.minimized { 2 } else { u8::from(self.vertical) };
			let automatic = number(&self.step).is_some_and(|s| s <= 0.0);
			let decimals = match self.digits {
				0 => -1,
				n @ 1..=13 => i32::from(n) - 1,
				n => i32::from(n) - 14,
			};
			put("SliderHeight", &height.to_string());
			put("SliderWidth", &TRACK.to_string());
			put("SliderStyle", &style.to_string());
			put("SliderSnapTo", bit(!automatic));
			put("SliderResult", &self.digits.to_string());
			put("SliderNumDec", &decimals.to_string());
		}
	}
}

/// A number of a slider: digits with U+2212 or `-` for minus, `e` or U+F000 before an exponent.
pub fn slider_number(text: &str) -> Option<f64> {
	number(text)
}

fn number(text: &str) -> Option<f64> {
	let t = text.trim().replace('\u{2212}', "-").replace('\u{F000}', "e");
	t.parse().ok().filter(|v: &f64| v.is_finite())
}

/// The sliders of a Graphs, Geometry or Data & Statistics `wdgt`, in document order.
pub(crate) fn read_all(w: &Element) -> Vec<Slider> {
	w.elements()
		.filter(|e| e.local_name() == "wdgt")
		.filter_map(Slider::read)
		.collect()
}

/// Applies an edit to the sliders of a Graphs, Geometry or Data & Statistics `wdgt`.
pub(crate) fn apply(w: &mut Element, edit: SliderEdit) -> Result<(), Error> {
	let at = |w: &Element, n: usize| {
		w.indexed_elements()
			.filter(|(_, e)| e.local_name() == "wdgt" && Slider::read(e).is_some())
			.nth(n)
			.map(|(i, _)| i)
			.ok_or_else(|| invalid(format!("no slider {n}")))
	};
	match edit {
		SliderEdit::Add(s) => {
			// Where TI has it: after the last slider, else after the `Container` of a Graphs or Geometry page, else
			// after the last embedded widget. It shares their prefix.
			let kind = |t: &str| {
				let of =
					|e: &Element| e.local_name() == "wdgt" && (t.is_empty() || e.attr("type").as_deref() == Some(t));
				w.indexed_elements().filter(|(_, e)| of(e)).last()
			};
			let last = kind("Slider").or_else(|| kind("Container")).or_else(|| kind(""));
			let (i, name) = last.map_or_else(
				|| (w.children.len(), "wdgt".to_owned()),
				|(i, e)| (i + 1, e.name.clone()),
			);
			let mut e = Element::new(&name).attr_with("type", "Slider").attr_with("ver", "2.0");
			s.write(&mut e);
			w.children.insert(i, Node::Element(e));
		}
		SliderEdit::Set(n, s) => {
			let i = at(w, n)?;
			if let Some(e) = w.children[i].as_element_mut() {
				s.write(e);
			}
		}
		SliderEdit::Remove(n) => {
			let i = at(w, n)?;
			w.children.remove(i);
		}
	}
	Ok(())
}

/// The slider of a Notes leaf, or `None` for another leaf.
pub fn slider_of(leaf: &Element) -> Option<Slider> {
	let text = leaf.attr("sliderString")?;
	Slider::read(&parse_inner(&text, "sliderString").ok()?.root)
}

/// A slider as a part of a Notes paragraph; `old` is the leaf it came from.
pub fn slider_leaf(old: Option<&Element>, slider: &Slider) -> Element {
	let mut leaf = old.cloned().unwrap_or_else(|| {
		Element::new("leaf")
			.attr_with("name", "1widgetNode")
			.attr_with("widgetType", "2")
			.attr_with("id0", "0")
	});
	let mut e = leaf
		.attr("sliderString")
		.and_then(|t| parse_inner(&t, "sliderString").ok())
		.map_or_else(
			|| Element::new("wdgt").attr_with("type", "Slider").attr_with("ver", "2.0"),
			|d| d.root,
		);
	slider.write(&mut e);
	leaf.set_attr("sliderString", &e.to_xml());
	leaf
}
