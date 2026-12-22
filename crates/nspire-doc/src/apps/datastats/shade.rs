//! Shade Under Function (`ShadedRegion`, run 9): the region between a plotted curve and the horizontal axis.

use super::*;

/// The curve a region lies under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShadeTarget {
	/// A plotted function, by its name.
	Function(String),
	/// A fit.
	Fit(Regression),
	/// The normal curve of a histogram.
	NormalPdf,
}

/// The curve a `PlotElement` draws, if a region can lie under it.
fn target_of(e: &Element, ns: &Ns) -> Option<ShadeTarget> {
	if is_normal_pdf(e, ns) {
		return Some(ShadeTarget::NormalPdf);
	}
	if let Some(fit) = fit_of(e, ns) {
		return Some(ShadeTarget::Fit(fit));
	}
	if ns.child(e, "FunctionType")?.attr("value")?.trim() != "6" {
		return None;
	}
	let expression = ns.text(e, "Expression")?;
	let name = expression.split('(').next()?.trim().to_owned();
	Some(ShadeTarget::Function(name))
}

/// TI's texts for a region without an end.
const ENDLESS: [(&str, f64); 2] = [("NEGINF", f64::NEG_INFINITY), ("POSINF", f64::INFINITY)];

/// The curves with a region, and its element.
pub(super) fn regions<'a>(plot: &'a Element, ns: &'a Ns) -> impl Iterator<Item = (ShadeTarget, &'a Element)> {
	ns.children(plot, "PlotElement")
		.filter_map(|e| Some((target_of(e, ns)?, ns.child(e, "ShadedRegion")?)))
}

/// The regions of a plot with their edges.
pub(super) fn read(plot: &Element, ns: &Ns) -> Vec<(ShadeTarget, [f64; 2])> {
	regions(plot, ns)
		.filter_map(|(target, region)| {
			let edge = |local: &str| {
				let text = ns.text(region, local)?;
				let endless = ENDLESS.iter().find(|(t, _)| *t == text.trim());
				let v = endless.map_or_else(|| text.trim().parse().ok(), |e| Some(e.1))?;
				Some(v).filter(|v: &f64| !v.is_nan())
			};
			let (a, b) = (edge("RegionEdge1")?, edge("RegionEdge2")?);
			Some((target, [a.min(b), a.max(b)]))
		})
		.collect()
}

/// A region as TI writes it. `bounds` names the functions that hold a distribution's bounds.
pub(super) fn region(ns: &Ns, [a, b]: [f64; 2], bounds: Option<&[String; 2]>) -> Element {
	let t = |local: &str, text: &str| ns.text_element(local, text);
	let (lower, upper) = bounds.map_or(("", ""), |[l, u]| (l, u));
	let edge = |v: f64| match ENDLESS.iter().find(|e| e.1 == v) {
		Some((text, _)) if bounds.is_none() => (*text).to_owned(),
		_ => dg_number(v),
	};
	let flag = Element::new(&ns.name("DisableAreaCalculation"))
		.attr_with("value", "0")
		.attr_with("name", "false")
		.closed();
	Element::new(&ns.name("ShadedRegion"))
		.child_with(t("RegionEdge1", &edge(a)))
		.child_with(t("ObjectType1", "-1"))
		.child_with(t("ObjectId1", "-1"))
		.child_with(t("RegionEdge2", &edge(b)))
		.child_with(t("ObjectType", "-1"))
		.child_with(t("ObjectId2", "-1"))
		.child_with(t("IsCDF", if bounds.is_some() { "1" } else { "0" }))
		.child_with(t("LowerBoundStr", lower))
		.child_with(t("UpperBoundStr", upper))
		// TI's grey, 0xC0C0C0.
		.child_with(t("ShadedColor", "12632512"))
		.child_with(t("RegionLineColor", "65536"))
		.child_with(flag)
}

/// The element of the curve `target`.
fn curve_mut<'a>(plot: &'a mut Element, ns: &Ns, target: &ShadeTarget) -> Option<&'a mut Element> {
	let same = |e: &Element| match (target_of(e, ns), target) {
		(Some(ShadeTarget::Function(a)), ShadeTarget::Function(b)) => crate::sym::same_name(&a, b),
		(Some(t), _) => t == *target,
		(None, _) => false,
	};
	plot.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|e| ns.is(e, "PlotElement") && same(e))
}

/// The region under `target`.
pub(super) fn region_of<'a>(plot: &'a mut Element, ns: &Ns, target: &ShadeTarget) -> Option<&'a mut Element> {
	child_mut(curve_mut(plot, ns, target)?, ns, "ShadedRegion")
}

/// Shades between `edges` (one may be infinite) under `target`, or takes its region away. A curve holds one region; its
/// colours stay.
pub(super) fn set(w: &mut Element, ns: &Ns, target: &ShadeTarget, edges: Option<[f64; 2]>) -> Result<(), Error> {
	if edges.is_some_and(|[a, b]| a.is_nan() || b.is_nan() || a >= b) {
		return Err(invalid("a shaded region needs two different edges"));
	}
	let plot = plot_of(w, ns).ok_or_else(|| structure("Data & Statistics page without a plot"))?;
	let e = curve_mut(plot, ns, target).ok_or_else(|| invalid("this page has no such curve"))?;
	let kept = |r: &Element| ["ShadedColor", "RegionLineColor"].map(|local| (local, ns.text(r, local)));
	let colours = ns.child(e, "ShadedRegion").map(kept);
	remove(e, ns, "ShadedRegion");
	if let Some(edges) = edges {
		let mut region = region(ns, edges, None);
		for (local, colour) in colours.into_iter().flatten() {
			if let Some(c) = colour {
				put(&mut region, ns, local, &c, &[]);
			}
		}
		e.children.push(Node::Element(region));
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Run 9: Shade Under Function under `f1(x):=x+1` with two clicks, and away again.
	#[test]
	fn regions_are_written_as_ti_writes_them() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let ti = include_str!("../../../tests/datastats/ti-105.xml");
		let mut w = super::super::tests::widget(ti);
		let shades = |w: &Element| super::super::read(w, &ns).plots[0].shades.clone();
		let f1 = ShadeTarget::Function("f1".into());
		let theirs = [(f1.clone(), [6.219999999999999, 7.419999999999999])];
		assert_eq!(shades(&w), theirs);
		let stored = |w: &mut Element| {
			let plot = plot_of(w, &ns).expect("plot");
			let e = ns
				.children(plot, "PlotElement")
				.find(|e| ns.child(e, "ShadedRegion").is_some());
			e.map(|e| ns.child(e, "ShadedRegion").expect("region").clone())
		};
		let want = stored(&mut w).expect("TI's region");
		let set = |w: &mut Element, t: &ShadeTarget, edges| {
			super::super::apply(w, &ns, DataStatsEdit::Shade(t.clone(), edges))
		};
		set(&mut w, &f1, None).expect("remove");
		assert!(shades(&w).is_empty());
		set(&mut w, &f1, Some(theirs[0].1)).expect("shade");
		let ours = stored(&mut w).expect("our region");
		let texts = |e: &Element| {
			e.elements()
				.map(|c| (c.name.clone(), c.text().trim().to_owned()))
				.collect::<Vec<_>>()
		};
		assert_eq!(texts(&ours)[1..3], texts(&want)[1..3]);
		assert_eq!(texts(&ours)[4..], texts(&want)[4..]);
		assert_eq!(shades(&w), theirs);
		// A region from the left end of the numbers, as TI writes it.
		let endless = [f64::NEG_INFINITY, 3.5];
		set(&mut w, &f1, Some(endless)).expect("endless");
		assert_eq!(texts(&stored(&mut w).expect("region"))[0].1, "NEGINF");
		assert_eq!(shades(&w), [(f1.clone(), endless)]);
		assert!(set(&mut w, &f1, Some([2.0, 2.0])).is_err());
		assert!(set(&mut w, &f1, Some([f64::NAN, 2.0])).is_err());
		assert!(set(&mut w, &ShadeTarget::NormalPdf, Some([1.0, 2.0])).is_err());
	}
}
