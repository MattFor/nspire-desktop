//! Window Settings ▸ XScale and YScale: a step of the axes' marks that does not follow the window.

use super::{
	Element, Error, Node, Ns, axes_of, child_mut, invalid, objs, objs_mut, parse_number, set_window, ti_number,
};
use crate::apps::{check_text, set_child_text};

/// The step of an axis as typed, and its value.
pub type Scale = Option<(String, f64)>;

/// The fields of `axes_system` for an own step, x then y: whether there is one, and its value.
const STEPS: [[&str; 2]; 2] = [["timu", "tivu"], ["timv", "tivv"]];

/// The own steps of the axes, x then y.
pub(super) fn steps(axes: &Element, ns: &Ns) -> [Option<f64>; 2] {
	STEPS.map(|[on, value]| {
		let value = ns.text(axes, value).and_then(|n| parse_number(&n))?;
		(ns.text(axes, on)?.trim() == "1" && value > 0.0 && value.is_finite()).then_some(value)
	})
}

/// The step that `number`, an axis's mark, has of its own. A mark on Auto can still hold a typed text.
pub(super) fn own(number: &Element, ns: &Ns, steps: [Option<f64>; 2]) -> Scale {
	let value = steps[axis(number, ns)?]?;
	let typed = ns.text(ns.child(number, "axistic")?, "eh").unwrap_or_default();
	let typed = typed.trim();
	Some((
		if typed.is_empty() {
			ti_number(value)
		} else {
			typed.to_owned()
		},
		value,
	))
}

/// The mark's text for the step `typed`: `π/2` for `pi/2`.
pub fn shown(typed: &str) -> String {
	nspire_math::parse(typed).map_or_else(|_| typed.to_owned(), |n| nspire_math::to_linear(&n))
}

/// Which axis `number` is the mark of: 0 x, 1 y.
fn axis(number: &Element, ns: &Ns) -> Option<usize> {
	let ty = ns.text(ns.child(number, "axistic")?, "ty")?;
	ty.trim().parse().ok().filter(|i| *i < 2)
}

pub(super) fn scales_of(objs: &Element, ns: &Ns) -> [Scale; 2] {
	let mut scales = [None, None];
	let steps = ns.child(objs, "axes_system").map_or([None; 2], |a| steps(a, ns));
	for n in objs.elements().filter(|e| ns.is(e, "number")) {
		if let Some(i) = axis(n, ns) {
			scales[i] = own(n, ns, steps);
		}
	}
	scales
}

/// Sets both steps; the marks' values and texts follow.
pub(super) fn set_scales(w: &mut Element, ns: &Ns, scales: &[Scale; 2]) -> Result<(), Error> {
	for (typed, v) in scales.iter().flatten() {
		check_text(typed)?;
		if !(*v > 0.0 && v.is_finite()) || typed.trim().is_empty() || typed.len() > 200 {
			return Err(invalid("the scale must be a positive number"));
		}
	}
	let window = axes_of(objs(w, ns), ns).0.ok_or_else(|| invalid("no window"))?;
	if let Some(axes) = child_mut(objs_mut(w, ns)?, ns, "axes_system") {
		for ([on, value], scale) in STEPS.iter().zip(scales) {
			let before = ["srfh", "fsmo", "timu", "timv", "tivu"];
			set_child_text(axes, ns, on, if scale.is_some() { "1" } else { "0" }, &before[..3]);
			if let Some((_, v)) = scale {
				set_child_text(axes, ns, value, &ti_number(*v), &before);
			}
		}
	}
	for n in objs_mut(w, ns)?.children.iter_mut().filter_map(Node::as_element_mut) {
		let Some(i) = Some(&*n).filter(|n| ns.is(n, "number")).and_then(|n| axis(n, ns)) else {
			continue;
		};
		if let Some(mark) = child_mut(n, ns, "axistic") {
			set_child_text(mark, ns, "eh", scales[i].as_ref().map_or("", |s| s.0.trim()), &["ty"]);
		}
		if let Some((_, v)) = &scales[i] {
			set_child_text(n, ns, "num", &ti_number(*v), &["axistic"]);
		}
	}
	set_window(w, ns, window)
}
