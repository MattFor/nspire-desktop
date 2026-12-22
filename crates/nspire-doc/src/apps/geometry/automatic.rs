//! What Graphs & Geometry Settings add while one draws: a name on each new point (Automatically label points), and
//! whole angles in a triangle (Constrain geometric triangle angles to integers).

use super::{Element, Error, Geometry, GeometryEdit, HashSet, Ns, POINTS, Pt, Settings, change, read};

impl Geometry {
	/// The first of `A` to `Z`, `A1` to `Z1` and so on that names no point of the page.
	pub fn free_name(&self) -> String {
		let used: HashSet<&str> = self
			.objects
			.iter()
			.filter(|o| o.constructor == "lbl_p")
			.filter_map(|o| o.text.as_deref())
			.collect();
		(0u32..)
			.flat_map(|n| ('A'..='Z').map(move |c| if n == 0 { c.to_string() } else { format!("{c}{n}") }))
			.find(|name| !used.contains(name.as_str()))
			.unwrap_or_default()
	}

	/// Where corner `id` of a triangle goes instead of `at` for whole angles in the page's unit. The other two stay.
	fn whole_corner(&self, id: u32, at: Pt) -> Option<Pt> {
		let unit = match self.angle {
			2 => std::f64::consts::PI / 180.0,
			3 => std::f64::consts::PI / 200.0,
			_ => return None,
		};
		let point = |id: u32| self.objects.iter().find(|o| o.id == id);
		let place = |id: u32| point(id)?.at.map(|[x, y]| Pt::new(x, y));
		point(id).filter(|o| !self.graphing && POINTS.contains(&o.constructor.as_str()))?;
		let mut triangles = self.objects.iter().filter(|o| o.constructor == "triangle_ppp");
		let corners = &triangles.find(|o| o.parents.contains(&id))?.parents;
		let k = corners.iter().position(|c| *c == id)?;
		let (a, b) = (*corners.get((k + 1) % 3)?, *corners.get((k + 2) % 3)?);
		whole_angles(place(a)?, place(b)?, at, unit)
	}
}

/// The place next to `c` that makes every angle of the triangle `a` `b` `c` a whole number of `unit`s.
fn whole_angles(a: Pt, b: Pt, c: Pt, unit: f64) -> Option<Pt> {
	let (along, side) = ((b - a).unit()?, (b - a).cross(c - a));
	let half = (std::f64::consts::PI / unit).round();
	let whole = |p: Pt, q: Pt| {
		let (u, v) = (q - p, c - p);
		(u.cross(v).abs().atan2(u.dot(v)) / unit).round().max(1.0)
	};
	let mut at_a = whole(a, b).min(half - 2.0);
	let mut at_b = whole(b, a).min(half - 2.0);
	// Each corner keeps at least one unit.
	while at_a + at_b > half - 1.0 {
		if at_a > at_b { at_a -= 1.0 } else { at_b -= 1.0 }
	}
	let reach = a.dist(b) * (at_b * unit).sin() / ((at_a + at_b) * unit).sin();
	let turn = (at_a * unit).copysign(side);
	let to = a + along.rotate(Pt::new(0.0, 0.0), turn) * reach;
	to.is_finite().then_some(to)
}

/// Applies `edit` to the Geometry pane at `path`; `settings` are the document's ([`super::settings`]).
pub(super) fn apply(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	mut edit: GeometryEdit,
	settings: Settings,
) -> Result<(), Error> {
	if !settings.name && !settings.whole {
		return change(root, path, ns, edit, settings);
	}
	let page = |root: &mut Element| {
		root.element_mut(&path).map(|w| Geometry {
			angle: settings.angle,
			..read(w, ns)
		})
	};
	let known: HashSet<u32> = page(root).iter().flat_map(|p| &p.objects).map(|o| o.id).collect();
	if settings.whole
		&& let GeometryEdit::Move(moves) = &mut edit
		&& let [(id, at)] = moves.as_mut_slice()
		&& let Some(to) = page(root).and_then(|p| p.whole_corner(*id, Pt::new(at[0], at[1])))
	{
		*at = [to.x, to.y];
	}
	change(root, path, ns, edit, settings)?;
	let after = page(root).unwrap_or_default();
	let new = || after.objects.iter().filter(|o| !known.contains(&o.id));
	if settings.whole {
		let last = new()
			.filter(|o| o.constructor == "triangle_ppp")
			.find_map(|o| o.parents.last());
		let to = last.and_then(|&id| {
			let [x, y] = after.objects.iter().find(|o| o.id == id)?.at?;
			Some((id, after.whole_corner(id, Pt::new(x, y))?))
		});
		if let Some((id, to)) = to {
			change(root, path, ns, GeometryEdit::Move(vec![(id, [to.x, to.y])]), settings)?;
		}
	}
	if settings.name {
		// The crossings of graphs come sixteen at a time, most of them without a place.
		let points = new().filter(|o| o.class == "point" && o.name.is_none() && o.constructor != "obj_seq");
		for id in points.map(|o| o.id) {
			let name = page(root).unwrap_or_default().free_name();
			change(root, path, ns, GeometryEdit::Rename { id, name }, settings)?;
		}
	}
	Ok(())
}

#[cfg(test)]
#[test]
fn a_triangle_gets_whole_angles() {
	let (a, b) = (Pt::new(1.0, 1.0), Pt::new(5.0, 2.0));
	for (c, unit) in [
		(Pt::new(2.3, 4.7), 180.0),
		(Pt::new(2.3, -4.7), 180.0),
		(Pt::new(9.0, 1.1), 200.0),
		(Pt::new(3.0, 1.5), 180.0),
	] {
		let to = whole_angles(a, b, c, std::f64::consts::PI / unit).expect("a corner");
		for (p, q, r) in [(a, b, to), (b, to, a), (to, a, b)] {
			let (u, v) = (q - p, r - p);
			let angle = u.cross(v).abs().atan2(u.dot(v)) / std::f64::consts::PI * unit;
			assert!((angle - angle.round()).abs() < 1e-6 && angle > 0.5, "{angle} at {c:?}");
		}
		assert!(
			(b - a).cross(c - a) * (b - a).cross(to - a) >= 0.0,
			"{c:?} changed sides"
		);
	}
	assert!(whole_angles(a, a, b, 0.01).is_none());
}
