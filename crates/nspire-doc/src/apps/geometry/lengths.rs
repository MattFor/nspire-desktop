//! Places on lines in documents of versions 1.0.0 and 1.0.1. They wrote the `t` of a place on a line or ray through
//! two points as a length, where TI (and this version) writes the fraction of the way from the first point to the
//! second. The stored `x y` of the point or text tells which of the two its `t` is.

use std::collections::HashMap;

use nspire_geo::Pt;

use super::{FigObject, Geometry, by_ti};

/// How far the place that a `t` gives may be from the stored one.
const NEAR: f64 = 1e-6;

impl Geometry {
	/// Turns such lengths into fractions: on lines through two points, then on images of lines.
	pub(super) fn read_lengths(&mut self) {
		self.lengths_to_fractions(&["line_pp", "ray_pp"], false);
		// Those versions had no figure on a Graphs page, where a length on an image is in graph units.
		if !self.graphing {
			self.lengths_to_fractions(&["symm_po", "refl_lo", "transl_vo", "rot_ao", "rot_pno"], true);
		}
	}

	fn lengths_to_fractions(&mut self, lines: &[&str], images: bool) {
		let is_line =
			|o: &FigObject| matches!(o.class.as_str(), "line" | "ray") && lines.contains(&o.constructor.as_str());
		if !self.objects.iter().any(is_line) {
			return;
		}
		let by_id: HashMap<u32, &FigObject> = self.objects.iter().map(|o| (o.id, o)).collect();
		let of = |o: &FigObject| by_id.get(o.parents.first()?).copied();
		let places: Vec<(usize, &FigObject, Pt)> = (self.objects.iter().enumerate())
			.filter_map(|(i, o)| {
				let (line, shift) = match o.constructor.as_str() {
					"pton_l" => (of(o)?, Pt::new(0.0, 0.0)),
					"text_" if !o.detached => (of(of(o)?)?, Pt::new(o.param("dx")?, o.param("dy")?)),
					_ => return None,
				};
				is_line(line).then_some((i, line, o.at.map(|[x, y]| Pt::new(x, y) - shift)?))
			})
			.collect();
		if places.is_empty() {
			return;
		}
		let image = images.then(|| self.figure()).map(|(fig, ti)| (fig.shapes(), ti));
		let image = image.as_ref().map(|(shapes, ti)| by_ti(shapes, ti));
		let ends = |line: &FigObject| match &image {
			Some(shapes) => shapes.get(&line.id)?.linear().map(|(a, b, ..)| (a, b)),
			None => {
				let mut points = line
					.parents
					.iter()
					.map(|p| by_id.get(p)?.at.map(|[x, y]| Pt::new(x, y)));
				Some((points.next()??, points.next()??))
			}
		};
		let fractions: Vec<(usize, f64)> = (places.into_iter())
			.filter_map(|(i, line, at)| {
				let (a, b) = ends(line)?;
				let t = self.objects[i].param("t")?;
				let fraction = t / a.dist(b);
				let hits = |t: f64| (a + (b - a) * t).dist(at) <= NEAR;
				(!hits(t) && hits(fraction)).then_some((i, fraction))
			})
			.collect();
		for (i, fraction) in fractions {
			for (_, t) in self.objects[i].params.iter_mut().filter(|(k, _)| k == "t") {
				*t = fraction.to_string();
			}
		}
	}
}
