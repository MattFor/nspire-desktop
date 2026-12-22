//! Window Settings ▸ XScale and YScale: a step of the axes' marks that does not follow the window.

use super::{
	Element, Error, Node, Ns, axes_of, child_mut, invalid, objs, objs_mut, parse_number, set_window, ti_number,
};
use crate::apps::{check_text, set_child_text};

/// The step of an axis as typed, and its value.
pub type Scale = Option<(String, f64)>;

/// The step that `number`, an axis's mark, has of its own.
pub(super) fn own(number: &Element, ns: &Ns) -> Scale {
	let typed = ns.text(ns.child(number, "axistic")?, "eh")?.trim().to_owned();
	let value = ns.text(number, "num").and_then(|n| parse_number(&n))?;
	(!typed.is_empty() && value > 0.0 && value.is_finite()).then_some((typed, value))
}

/// Which axis `number` is the mark of: 0 x, 1 y.
fn axis(number: &Element, ns: &Ns) -> Option<usize> {
	let ty = ns.text(ns.child(number, "axistic")?, "ty")?;
	ty.trim().parse().ok().filter(|i| *i < 2)
}

pub(super) fn scales_of(objs: &Element, ns: &Ns) -> [Scale; 2] {
	let mut scales = [None, None];
	for n in objs.elements().filter(|e| ns.is(e, "number")) {
		if let Some(i) = axis(n, ns) {
			scales[i] = own(n, ns);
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
