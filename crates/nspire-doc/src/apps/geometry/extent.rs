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

/// Lets the lines and rays that versions 1.0.x wrote under `e` show across the page, as those versions drew them.
/// Only for a document that TI's software never saved: TI writes the same numbers and means them.
pub(crate) fn mend_lines(e: &mut Element) {
	if !matches!(e.local_name(), "line" | "ray") {
		e.children
			.iter_mut()
			.filter_map(Node::as_element_mut)
			.for_each(mend_lines);
		return;
	}
	let text = |k: &str| e.elements().find(|c| c.local_name() == k).map(Element::text);
	let old = match (text("sm1").as_deref(), text("sm2").as_deref()) {
		(Some("\u{2212}6"), Some("6")) | (Some("0"), Some(_)) => text("smrt").as_deref() == Some("1"),
		_ => false,
	};
	if !old {
		return;
	}
	for c in e.children.iter_mut().filter_map(Node::as_element_mut) {
		match c.local_name() {
			"sm1" => c.set_text(&format!("\u{2212}{ACROSS}")),
			"sm2" => c.set_text(ACROSS),
			_ => {}
		}
	}
}
