//! A point whose typed coordinates name variables (`ptby2num`): its parents are the axes and two numbers no text
//! shows. A variable is a `num_` with its name, a constant a `num_` without one, and anything else an `expression`
//! (`r_expr`) with a `calc` on it.

use std::collections::HashMap;

use super::{FigObject, POINT_COLOUR, calculate, n, tail};
use crate::xml;

/// The constructor of a point on two numbers.
pub(super) const BY_NUMBERS: &str = "ptby2num";

/// The names of the variables in `expr`.
fn names(expr: &str) -> Vec<String> {
	calculate(expr, &[]).map(|(names, _)| names).unwrap_or_default()
}

/// Whether one of the coordinates `typed` names a variable.
pub(super) fn needed(typed: [&str; 2]) -> bool {
	typed.iter().any(|t| !names(t).is_empty())
}

/// Gives each point on two numbers the expressions these stand for: the file has only their values in the point.
pub(super) fn read(objects: &mut [FigObject]) {
	if objects.iter().all(|o| o.constructor != BY_NUMBERS) {
		return;
	}
	let expressions: HashMap<u32, String> = objects
		.iter()
		.filter(|o| o.class == "expression")
		.filter_map(|o| Some((o.id, o.text.clone()?)))
		.collect();
	let numbers: HashMap<u32, String> = objects
		.iter()
		.filter(|o| o.class == "number")
		.filter_map(|o| {
			let text = match (o.constructor.as_str(), o.parents.as_slice()) {
				("num_", _) => o.name.clone().or_else(|| Some(n(o.value?)))?,
				("calc", [on]) => expressions.get(on)?.clone(),
				_ => return None,
			};
			Some((o.id, text))
		})
		.collect();
	for o in objects.iter_mut().filter(|o| o.constructor == BY_NUMBERS) {
		if let [_, x, y] = o.parents[..]
			&& let (Some(x), Some(y)) = (numbers.get(&x), numbers.get(&y))
		{
			o.typed = Some([x.clone(), y.clone()]);
		}
	}
}

/// The value of each number a point stands on: the point's own coordinate.
pub(super) fn values(objects: &[FigObject]) -> HashMap<u32, f64> {
	let points = objects.iter().filter(|o| o.constructor == BY_NUMBERS);
	points
		.flat_map(|o| {
			let of = |i: usize, k: &str| Some((*o.parents.get(i)?, o.param(k)?));
			[of(1, "x"), of(2, "y")]
		})
		.flatten()
		.collect()
}

/// The two numbers for the coordinates `typed`, with ids from `first`; one not typed stays at `at`. None when a
/// constant has no value.
pub(super) fn numbers_xml(
	p: &str,
	axes: u32,
	first: u32,
	typed: [&str; 2],
	at: [f64; 2],
) -> Option<(String, [u32; 2])> {
	let t = tail(p);
	let number = |id: u32, ctor: &str, digits: u8, v: f64, name: &str| {
		format!(
			"<{p}:number><{p}:id>{id}</{p}:id>{ctor}<{p}:num>{v}</{p}:num><{p}:cpr>{exact}</{p}:cpr><{p}:anst>0</{p}:anst>\
			<{p}:apre>{digits}</{p}:apre><{p}:aloc>0</{p}:aloc><{p}:asho>1</{p}:asho><{p}:acol>0</{p}:acol><{p}:tge>{v}</{p}:tge>\
			<{p}:anfc>1</{p}:anfc><{p}:lbl>{name}</{p}:lbl><{p}:stat>8208</{p}:stat>{t}</{p}:number>",
			v = n(v),
			exact = u8::from(digits > 1),
		)
	};
	let mut body = String::new();
	let mut ids = [first; 2];
	let mut id = first;
	for (k, expr) in typed.into_iter().enumerate() {
		let vars = names(expr);
		if vars.is_empty() || (vars.len() == 1 && vars[0].eq_ignore_ascii_case(expr)) {
			let ctor = format!(
				"<{p}:num_><{p}:rstv>0</{p}:rstv><{p}:aani>0</{p}:aani><{p}:aanb>0</{p}:aanb><{p}:sg>0</{p}:sg></{p}:num_>"
			);
			let v = if vars.is_empty() && !expr.is_empty() {
				calculate(expr, &[])?.1?
			} else {
				at[k]
			};
			body += &number(id, &ctor, 9, v, &vars.concat());
		} else {
			let expr = xml::escape(expr);
			body += &format!(
				"<{p}:expression><{p}:id>{id}</{p}:id><{p}:par>{axes} </{p}:par><{p}:r_expr></{p}:r_expr><{p}:expr>{expr}</{p}:expr>\
				<{p}:prms></{p}:prms><{p}:xtpe>0</{p}:xtpe><{p}:acol>{POINT_COLOUR}</{p}:acol><{p}:relv>{expr}</{p}:relv>\
				<{p}:lbl></{p}:lbl><{p}:stat>16</{p}:stat>{t}</{p}:expression>"
			);
			let ctor = format!(
				"<{p}:par>{id} </{p}:par><{p}:calc><{p}:vars>{list} </{p}:vars><{p}:type>{types}</{p}:type><{p}:iobj></{p}:iobj>\
				<{p}:varl></{p}:varl><{p}:isgm>0</{p}:isgm></{p}:calc>",
				list = xml::escape(&vars.join(" ")),
				types = "1 ".repeat(vars.len()),
			);
			id += 1;
			body += &number(id, &ctor, 1, at[k], "");
		}
		ids[k] = id;
		id += 1;
	}
	Some((body, ids))
}
