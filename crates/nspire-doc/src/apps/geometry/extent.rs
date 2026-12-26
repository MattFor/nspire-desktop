//! The part of a line or ray that shows. TI's file gives it (`sm1`, `sm2`); versions 1.0.x drew every line and ray
//! across the page, whatever they wrote there.

use std::collections::{HashMap, HashSet};

use nspire_geo::Shape;

use super::{FigObject, Geometry, by_ti};
use crate::xml::{Element, Node};

/// How far a new line shows each way from its first point: TI's 6 units. Versions 1.0.x wrote exactly 6 on lines that
/// they drew across the page, so that a new line's number is another one.
pub(super) const NEW_END: &str = "6.000001";
/// What TI writes as 0 for a new line through one point; versions 1.0.x wrote exactly 0.
pub(super) const NEW_START: &str = "\u{2212}0.000001";
/// How far a line goes past the points on it.
const PAST: f64 = 2.0;
/// The extent of a line that crosses the page.
const ACROSS: &str = "1000";

impl Geometry {
	/// Where each line and ray of `shapes` begins and ends to show, in page units after its first point along its
	/// direction. One that grows goes 2 units past the points on it.
	pub fn line_parts(&self, shapes: &[Option<Shape>], ti: &[u32]) -> HashMap<u32, [f64; 2]> {
		let mut parts: HashMap<u32, [f64; 2]> = (self.objects.iter()).filter_map(|o| Some((o.id, o.extent?))).collect();
		if parts.is_empty() {
			return parts;
		}
		let shape = by_ti(shapes, ti);
		let grows = |o: &FigObject| o.grows && o.extent.is_some();
		let growing: HashSet<u32> = self.objects.iter().filter(|o| grows(o)).map(|o| o.id).collect();
		let mut grow = |line: u32, point: u32| {
			let (Some(Shape::Line(a, b) | Shape::Ray(a, b)), Some(Shape::Point(p))) =
				(shape.get(&line), shape.get(&point))
			else {
				return;
			};
			let (Some(dir), Some(part)) = ((*b - *a).unit(), parts.get_mut(&line)) else {
				return;
			};
			let t = (*p - *a).dot(dir);
			// A point's mirror image has the line as a parent too, and is not on it.
			if (*a + dir * t).dist(*p) <= 1e-6 * (1.0 + t.abs()) {
				*part = [part[0].min(t - PAST), part[1].max(t + PAST)];
			}
		};
		// The lines that an intersection point is on are the parents of its sequence.
		let sequences: HashMap<u32, &[u32]> = (self.objects.iter())
			.filter(|o| o.class == "sequence")
			.map(|o| (o.id, &*o.parents))
			.collect();
		for o in &self.objects {
			if o.class == "point" {
				let through = o.parents.iter().filter_map(|p| sequences.get(p)).copied().flatten();
				(o.parents.iter().chain(through))
					.filter(|l| growing.contains(l))
					.for_each(|&l| grow(l, o.id));
			} else if grows(o) && matches!(o.constructor.as_str(), "line_pp" | "ray_pp" | "line_p" | "ray_p") {
				o.parents.iter().for_each(|&p| grow(o.id, p));
			}
		}
		for (line, part) in &mut parts {
			if matches!(shape.get(line), Some(Shape::Ray(..))) {
				part[0] = part[0].max(0.0);
			}
		}
		parts
	}
}

/// The start of a line or ray that has the numbers that versions 1.0.x wrote on every one.
fn old_start(e: &Element) -> Option<String> {
	if !matches!(e.local_name(), "line" | "ray") {
		return None;
	}
	let text = |k: &str| e.elements().find(|c| c.local_name() == k).map(Element::text);
	let start = match (text("sm1")?, text("sm2")?) {
		(a, b) if a == "0" || (a == "\u{2212}6" && b == "6") => a,
		_ => return None,
	};
	(text("smrt")? == "1").then_some(start)
}

pub(crate) fn has_old_lines(e: &Element) -> bool {
	old_start(e).is_some() || e.elements().any(has_old_lines)
}

fn set_ends(e: &mut Element, ends: &impl Fn(&str) -> [Option<String>; 2]) {
	let Some(start) = old_start(e) else {
		let inner = e.children.iter_mut().filter_map(Node::as_element_mut);
		return inner.for_each(|c| set_ends(c, ends));
	};
	for (name, text) in ["sm1", "sm2"].into_iter().zip(ends(&start)) {
		let mut inner = e.children.iter_mut().filter_map(Node::as_element_mut);
		if let Some((c, text)) = inner.find(|c| c.local_name() == name).zip(text) {
			c.set_text(&text);
		}
	}
}

/// Lets the lines and rays that versions 1.0.x wrote under `e` show across the page, as those versions drew them.
/// Only for a document that TI's software never saved: TI writes the same numbers and means them. This version saves
/// such a document without them ([`keep_lines`]).
pub(crate) fn mend_lines(e: &mut Element) {
	set_ends(e, &|_| [Some(format!("\u{2212}{ACROSS}")), Some(ACROSS.into())]);
}

/// Gives the lines and rays under `e` that mean the numbers of versions 1.0.x others beside them, so that
/// [`mend_lines`] leaves them as they are.
pub(crate) fn keep_lines(e: &mut Element) {
	set_ends(e, &|start| match start {
		"0" => [Some(NEW_START.into()), None],
		_ => [None, Some(NEW_END.into())],
	});
}
