//! The names of objects: a point's hangs at the point, any other object's at a place on it.

use std::collections::HashMap;

use super::{
	FigObject, Geometry, LINE_H, POINT_COLOUR, append, conic_angle, is_conic, label_width, n, object_mut, objs_mut,
	position, set_text, tail,
};
use crate::apps::check_text;
use crate::xml::{self, Element, Ns};
use crate::{Error, invalid};
use nspire_geo::{Conic, Figure, Pt, Shape};

/// The ways TI builds a label, a point's first.
pub(super) const CONSTRUCTORS: [&str; 6] = ["lbl_p", "lbl_l", "lbl_c", "lbl_ca", "lbl_pol", "lbl_gco"];

/// How TI builds the label of an object of `class`.
fn constructor(class: &str) -> Option<&'static str> {
	match class {
		"point" => Some("lbl_p"),
		"line" | "ray" | "segment" | "vector" => Some("lbl_l"),
		"circle" => Some("lbl_c"),
		"circle_arc" => Some("lbl_ca"),
		"triangle" | "polygon" => Some("lbl_pol"),
		c if is_conic(c) => Some("lbl_gco"),
		_ => None,
	}
}

impl FigObject {
	/// Whether the object can have a label.
	pub fn takes_label(&self) -> bool {
		constructor(&self.class).is_some()
	}

	/// This is the name of an object.
	pub fn is_name(&self) -> bool {
		CONSTRUCTORS.contains(&self.constructor.as_str())
	}
}

impl Geometry {
	/// The text and the top left corner of `o`, the label of anything but a point; `conic` is the curve it is on.
	pub(super) fn label_place(
		&self,
		o: &FigObject,
		unit: f64,
		shapes: &HashMap<u32, &Shape>,
		conic: impl FnOnce(u32) -> Option<Conic>,
	) -> Option<(String, Pt, bool)> {
		if o.constructor == CONSTRUCTORS[0] || !o.is_name() {
			return None;
		}
		let (&of, t) = (o.parents.first()?, o.param("t").unwrap_or(0.0));
		let on = if o.constructor == "lbl_gco" {
			conic(of)?.at(conic_angle(t))?
		} else {
			shapes.get(&of)?.at(t * unit)?
		};
		let d = Pt::new(o.param("dx").unwrap_or(0.0), o.param("dy").unwrap_or(0.0));
		Some((o.text.clone()?, on + d, true))
	}
}

/// Names object `id`, or with an empty `name` takes its name away. A new label of anything but a point has its corner
/// at `at`, without it on the object; `next` is the label's id.
pub(super) fn rename(
	w: &mut Element,
	ns: &Ns,
	page: &Geometry,
	(fig, ti): (&Figure, &[u32]),
	(id, next): (u32, u32),
	name: &str,
	at: Option<Pt>,
) -> Result<(), Error> {
	let none = || invalid(format!("no object {id} that takes a name"));
	let o = page.objects.iter().find(|o| o.id == id).ok_or_else(none)?;
	let ctor = constructor(&o.class).ok_or_else(none)?;
	check_text(name)?;
	if name.chars().any(char::is_control) {
		return Err(invalid("a name is one line"));
	}
	let (t, d, corner) = if ctor == "lbl_p" {
		let [x, y] = o.at.ok_or_else(none)?;
		(0.0, Pt::default(), Pt::new(x, y))
	} else {
		let shapes = fig.shapes();
		let place = |i: usize| {
			let shape = shapes[i].as_ref()?;
			let near = at.or_else(|| shape.at(0.5))?;
			let (t, on) = match fig.rail(i, &shapes) {
				Some(conic) => conic.project(near)?,
				None => shape.project(near)?,
			};
			let corner = at.unwrap_or(on);
			Some((position(ctor, t) / page.line_unit(o), corner - on, corner))
		};
		let i = ti.iter().position(|&t| t == id);
		i.and_then(place).ok_or_else(none)?
	};
	let label = page.objects.iter().find(|o| o.class == "label" && o.parents == [id]);
	let p = ns.prefix();
	let objs = objs_mut(w, ns)?;
	if let Some(e) = object_mut(objs, ns, id) {
		set_text(e, ns, "lbl", name);
	}
	match label {
		Some(l) if name.is_empty() => {
			objs.children.retain(|c| {
				c.as_element()
					.is_none_or(|e| ns.text(e, "id").and_then(|t| t.trim().parse::<u32>().ok()) != Some(l.id))
			});
		}
		Some(l) => {
			if let Some(e) = object_mut(objs, ns, l.id) {
				set_text(e, ns, "chrs", &format!("1 1 3 0 0 0 {name}\n"));
				set_text(e, ns, "w", &n(label_width(name)));
			}
		}
		None if name.is_empty() => {}
		None => {
			let body = format!(
				"<{p}:label><{p}:id>{next}</{p}:id><{p}:par>{id} </{p}:par><{p}:{ctor}><{p}:t>{t}</{p}:t><{p}:dx>{dx}</{p}:dx>\
				<{p}:dy>{dy}</{p}:dy></{p}:{ctor}><{p}:chrs>{chrs}</{p}:chrs><{p}:deta>0</{p}:deta><{p}:atta>1</{p}:atta>\
				<{p}:x>{x}</{p}:x><{p}:y>{y}</{p}:y><{p}:w>{lw}</{p}:w><{p}:h>{h}</{p}:h><{p}:atco>{POINT_COLOUR}</{p}:atco>\
				<{p}:afon>0</{p}:afon><{p}:asho>1</{p}:asho><{p}:ldis>0</{p}:ldis><{p}:tgtr>0</{p}:tgtr><{p}:tgtb>0</{p}:tgtb>\
				<{p}:tgfr>0</{p}:tgfr><{p}:tgfb>0</{p}:tgfb><{p}:lbl></{p}:lbl><{p}:stat>0</{p}:stat>{end}</{p}:label>",
				t = n(t),
				dx = n(d.x),
				dy = n(d.y),
				chrs = xml::escape(&format!("1 1 3 0 0 0 {name}\n")),
				x = n(corner.x),
				y = n(corner.y),
				lw = n(label_width(name)),
				h = n(LINE_H),
				end = tail(p),
			);
			append(objs, ns, &body)?;
		}
	}
	Ok(())
}
