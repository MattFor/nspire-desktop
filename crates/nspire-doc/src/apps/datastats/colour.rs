//! Color on a Data & Statistics page: lines, regions and the lists behind the points, bars and slices.

use super::*;

/// What Color colours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Coloured {
	/// A movable line, by its name.
	Line(String),
	/// A fit.
	Fit(Regression),
	/// A plotted value or function, by its name.
	Plotted(String),
	/// The normal curve of a histogram.
	NormalPdf,
	/// The fill of the region under a curve.
	Region(ShadeTarget),
	/// The two edges of that region.
	Edges(ShadeTarget),
	/// The fill of the points and bars of a list, or of one of its categories.
	List(String, Option<String>),
}

impl Coloured {
	/// Whether it has a fill colour; the others have a line colour.
	pub fn fills(&self) -> bool {
		matches!(self, Coloured::Region(_) | Coloured::List(..))
	}
}

/// The colours of a list as the page has them: one without a name for its numbers, and one for each category.
pub type ListColours = (String, Vec<(String, u32)>);

fn number(e: &Element, ns: &Ns, local: &str) -> Option<u32> {
	ns.text(e, local)?.trim().parse().ok()
}

/// What an element of `DG_PLOT` draws.
pub(super) fn drawn(e: &Element, ns: &Ns) -> Option<Coloured> {
	if ns.is(e, "PlotLine") {
		return ns.text(e, "SymName").map(Coloured::Line);
	}
	if !ns.is(e, "PlotElement") {
		return None;
	}
	if is_normal_pdf(e, ns) {
		return Some(Coloured::NormalPdf);
	}
	fit_of(e, ns).map(Coloured::Fit).or_else(|| {
		let kind = ns.child(e, "FunctionType")?.attr("value")?;
		let expression = ns.text(e, "Expression")?;
		let name = expression.split_once(":=")?.0.split('(').next()?.trim();
		matches!(kind.trim(), "4" | "6").then(|| Coloured::Plotted(name.to_owned()))
	})
}

fn same(a: &Coloured, b: &Coloured) -> bool {
	match (a, b) {
		(Coloured::Line(a), Coloured::Line(b)) | (Coloured::Plotted(a), Coloured::Plotted(b)) => {
			crate::sym::same_name(a, b)
		}
		_ => a == b,
	}
}

fn line_of(e: &Element, ns: &Ns) -> &'static str {
	if ns.is(e, "PlotLine") {
		"ColorLine"
	} else {
		"ColorPlotLine"
	}
}

/// The colours of the lines and regions of a plot, as stored.
pub(super) fn read(plot: &Element, ns: &Ns) -> Vec<(Coloured, u32)> {
	let lines = plot
		.elements()
		.filter_map(|e| Some((drawn(e, ns)?, number(e, ns, line_of(e, ns))?)));
	let regions = shade::regions(plot, ns).flat_map(|(t, r)| {
		let fill = number(r, ns, "ShadedColor").map(|c| (Coloured::Region(t.clone()), c));
		let edges = number(r, ns, "RegionLineColor").map(|c| (Coloured::Edges(t), c));
		[fill, edges].into_iter().flatten()
	});
	lines.chain(regions).collect()
}

/// The colours of the lists in a page's data source.
pub(super) fn lists(source: &Element, ns: &Ns) -> Vec<ListColours> {
	let colour = |c: &Element| Some((c.text(), c.attr("value")?.trim().parse().ok()?));
	ns.children(source, "DG_ATTRIBUTE")
		.filter_map(|a| {
			Some((
				ns.text(a, "AttrName")?,
				ns.children(a, "Color").filter_map(colour).collect(),
			))
		})
		.collect()
}

impl Plot {
	/// The stored colour of a line or region.
	pub fn colour(&self, of: &Coloured) -> Option<u32> {
		self.colours.iter().find(|c| same(&c.0, of)).map(|c| c.1)
	}
}

/// Gives `new` the colour of the line it takes the place of.
pub(super) fn keep(new: &mut Element, old: &Element, ns: &Ns) {
	if let Some(c) = ns.text(old, "ColorPlotLine") {
		put(new, ns, "ColorPlotLine", &c, &[]);
	}
}

/// Colours a line or region of the page with the palette's colour `name`.
pub(super) fn set(w: &mut Element, ns: &Ns, of: &Coloured, name: &str) -> Result<(), Error> {
	let rgb = object_colour(name, of.fills()).ok_or_else(|| invalid("no such colour"))?;
	let gone = || invalid("this page does not show it");
	let plot = plot_of(w, ns).ok_or_else(gone)?;
	if let Coloured::Region(target) | Coloured::Edges(target) = of {
		let region = shade::region_of(plot, ns, target).ok_or_else(gone)?;
		let local = if of.fills() { "ShadedColor" } else { "RegionLineColor" };
		put(region, ns, local, &rgb.to_string(), &["UpperBoundStr", "ShadedColor"]);
		return Ok(());
	}
	let line = plot
		.children
		.iter_mut()
		.filter_map(Node::as_element_mut)
		.find(|e| drawn(e, ns).is_some_and(|d| same(&d, of)))
		.ok_or_else(gone)?;
	put(line, ns, line_of(line, ns), &rgb.to_string(), &["DrawSquares"]);
	Ok(())
}

/// Gives the variable of a movable line or of a plotted value or function its colour: TI's software draws a movable
/// line on one list in the colour of the variable **[TI]**.
pub(crate) fn set_variable(root: &mut Element, of: &Coloured, name: &str) {
	if let (Coloured::Line(variable) | Coloured::Plotted(variable), Some(rgb)) = (of, graphs::palette_colour(name)) {
		graphs::set_sym_colour(root, variable, rgb);
	}
}

/// Colours a list on every page of the problem: TI keeps one data source for all of them.
pub(crate) fn set_list(
	root: &mut Element,
	ns: &Ns,
	(list, category): (&str, Option<&str>),
	name: &str,
) -> Result<(), Error> {
	let rgb = object_colour(name, true)
		.ok_or_else(|| invalid("no such colour"))?
		.to_string();
	let key = category.unwrap_or_default();
	check_text(key)?;
	let mut found = false;
	let cards = root.children.iter_mut().filter_map(Node::as_element_mut);
	for w in cards.flat_map(|c| c.children.iter_mut().filter_map(Node::as_element_mut)) {
		if !is_page(w) {
			continue;
		}
		let source = child_mut(w, ns, "DG_WIDGET").and_then(|w| child_mut(w, ns, "DG_DATASRC"));
		let entry = source.and_then(|s| {
			s.children
				.iter_mut()
				.filter_map(Node::as_element_mut)
				.find(|a| ns.text(a, "AttrName").is_some_and(|n| crate::sym::same_name(&n, list)))
		});
		let Some(entry) = entry else { continue };
		found = true;
		let own = entry.children.iter_mut().filter_map(Node::as_element_mut);
		match own.into_iter().find(|c| ns.is(c, "Color") && c.text() == key) {
			Some(c) => c.set_attr("value", &rgb),
			None => {
				let c = match category {
					Some(text) => ns.text_element("Color", text),
					None => Element::new(&ns.name("Color")),
				};
				insert(entry, ns, c.attr_with("value", &rgb), &["AttrName", "Color"]);
			}
		}
	}
	if found {
		Ok(())
	} else {
		Err(invalid("the page does not use this list"))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Lines take a line colour, a region and a list's categories a fill colour, each in the form TI stores.
	#[test]
	fn lines_regions_and_categories_take_colours() {
		let ns = Ns::fixed("dg", "urn:TI.DataGrapher");
		let ti = include_str!("../../../tests/datastats/ti-105.xml");
		let mut w = super::super::tests::widget(ti);
		let f1 = Coloured::Plotted("F1".into());
		let region = Coloured::Region(ShadeTarget::Function("f1".into()));
		let colour = |w: &Element, of: &Coloured| super::super::read(w, &ns).plots[0].colour(of);
		assert_eq!(
			[colour(&w, &f1), colour(&w, &region)],
			[Some(0x01_0000), Some(0xC0_C1C0)]
		);
		let paint = |w: &mut Element, of: &Coloured, name: &str| {
			let (of, name) = (of.clone(), name.to_owned());
			super::super::apply(w, &ns, DataStatsEdit::Colour { of, name })
		};
		paint(&mut w, &f1, "Red").expect("line");
		paint(&mut w, &region, "Orange").expect("region");
		let edges = Coloured::Edges(ShadeTarget::Function("f1".into()));
		paint(&mut w, &edges, "Blue").expect("edges");
		assert_eq!(colour(&w, &edges), Some(0x01_00FF));
		assert_eq!(
			[colour(&w, &f1), colour(&w, &region)],
			[Some(0xFE_0000), Some(0xFF_9A33)]
		);
		assert!(paint(&mut w, &Coloured::NormalPdf, "Red").is_err());
		assert!(paint(&mut w, &f1, "None").is_err());

		let page = |n: &str| {
			let text = std::fs::read_to_string(format!("{}/tests/datastats/{n}", env!("CARGO_MANIFEST_DIR")));
			super::super::tests::widget(&text.expect("page"))
		};
		let card = |w: Element| Element::new("card").child_with(w);
		let mut root = Element::new("prob")
			.child_with(card(page("ti-11.xml")))
			.child_with(card(page("ti-12.xml")));
		let lists = |root: &Element| -> Vec<_> {
			let pages = root.elements().flat_map(Element::elements);
			pages
				.map(|w| super::super::read(w, &ns).plots[0].list_colours.clone())
				.collect()
		};
		let name = lists(&root)[0][0].0.clone();
		set_list(&mut root, &ns, (&name.to_uppercase(), None), "Green").expect("numbers");
		set_list(&mut root, &ns, (&name, Some("7")), "Yellow").expect("a category it did not have");
		for l in lists(&root) {
			let own = &l.iter().find(|l| l.0 == name).expect("list").1;
			assert!(
				own.contains(&(String::new(), 0x00_8100)) && own.contains(&("7".into(), 0xFF_FE00)),
				"{own:?}"
			);
		}
		assert!(set_list(&mut root, &ns, ("nolist", None), "Green").is_err());

		// The last one in the file, whatever its kind; the line of a normal probability plot is none of them.
		for (n, want) in [
			("ti-34.xml", Some(Coloured::Fit(Regression::LinearMx))),
			("ti-66.xml", Some(Coloured::Plotted("f1".into()))),
			("ti-92.xml", Some(Coloured::NormalPdf)),
			("ti-126.xml", None),
		] {
			assert_eq!(super::super::read(&page(n), &ns).plots[0].newest, want, "{n}");
		}
	}
}
