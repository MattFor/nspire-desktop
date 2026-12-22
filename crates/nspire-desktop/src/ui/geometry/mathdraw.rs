//! Actions ▸ MathDraw: points, lines, shapes, angles and parabolas drawn by hand, and a stroke that erases.

use nspire_geo::{Stroke, intersect, parabola_of, read_stroke};

use super::*;

/// How near parallel or perpendicular to an object a drawn line aligns to it, in degrees, unless the problem's
/// variable says otherwise.
const ALIGN: (&str, f64) = ("ti_gg_fd.angle_tol", 12.5);
/// One over the step of a drawn parabola's coefficients, and the variable that changes it.
const QUANT: (&str, f64) = ("ti_gg_fd.par_quant", 32.0);
/// A press that moves less than this, in widget pixels, is a click.
const CLICK: f64 = 6.0;

impl GeometryView {
	/// Why MathDraw cannot be used here, as TI says it.
	pub(super) fn no_mathdraw(&self) -> Option<&'static str> {
		if self.graphs().is_some() {
			return Some("MathDraw is not available in this view");
		}
		// In the page's units, not in pixels: TI's standard window counts as even, whatever the drawn page measures.
		let page = self.page.borrow();
		let p = page.as_ref().filter(|p| p.graphing)?;
		let ([x0, y0], [x1, y1]) = (p.to_page([0.0, 0.0]), p.to_page([1.0, 1.0]));
		(((x1 - x0) / (y1 - y0) - 1.0).abs() > 1e-3).then_some(
			"MathDraw is not available because the x and y scales are not identical. Use Zoom Square, for example, to \
			 make the scales equal.",
		)
	}

	/// A click: a named point in an open place; from point to point a polygon, or back to the first the midpoint.
	pub(super) fn draw_click(&self, x: f64, y: f64) {
		let Some(p) = self.hit(x, y, true) else {
			self.taken.borrow_mut().clear();
			if let Some(id) = self.draw_point(x, y) {
				self.name_next(id);
				self.placed.set(Some(id));
			}
			return;
		};
		let taken = self.taken.borrow().clone();
		match *taken.as_slice() {
			[.., last] if last == p => return,
			[a, b] if a == p => {
				self.apply(
					"Midpoint",
					GeometryEdit::Add {
						kind: Construct::MidpointOfTwo,
						parents: vec![a, b],
					},
				);
			}
			[a, _, _, ..] if a == p => {
				self.apply("Polygon", GeometryEdit::AddPolygon(taken));
			}
			_ => {
				self.taken.borrow_mut().push(p);
				return;
			}
		}
		self.taken.borrow_mut().clear();
	}

	/// The end of a stroke: makes what it looks like, in one undo step.
	pub(super) fn draw_stroke(&self) {
		let Some(tab) = self.tab.upgrade() else { return };
		let before = tab.newest_step();
		self.make_stroke();
		tab.join_since(before);
	}

	fn make_stroke(&self) {
		let stroke = std::mem::take(&mut *self.stroke.borrow_mut());
		let Some(&(x, y)) = stroke.first() else { return };
		if stroke.iter().all(|q| (q.0 - x).hypot(q.1 - y) < CLICK) {
			self.draw_click(x, y);
			return;
		}
		self.taken.borrow_mut().clear();
		let points: Vec<Pt> = stroke.iter().map(|&(x, y)| self.page_at(x, y)).collect();
		// `None` only when the document refuses an edit, which it has said by then.
		let _ = match read_stroke(&points) {
			Some(Stroke::Line(a, b)) => self.draw_line(a, b),
			Some(Stroke::Circle { centre, radius }) => self
				.corner(centre)
				.and_then(|centre| self.apply("Circle", GeometryEdit::AddCircle { centre, radius })),
			Some(Stroke::Ellipse(axes)) => self.draw_ellipse(axes),
			Some(Stroke::Triangle(c)) => self
				.corners(&c)
				.and_then(|c| self.apply("Triangle", GeometryEdit::AddPolygon(c))),
			Some(Stroke::Rectangle([a, b, c, _])) => self.corners(&[a, b]).and_then(|ends| {
				self.apply(
					"Rectangle",
					GeometryEdit::AddRectangle {
						a: ends[0],
						b: ends[1],
						at: [c.x, c.y],
					},
				)
			}),
			Some(Stroke::Square(centre, corner)) => self.draw_square(centre, corner),
			Some(Stroke::Arc([a, _, b])) => self.draw_angle(a, b).or_else(|| self.draw_parabola(&points)),
			Some(Stroke::Erase(lo, hi)) => self.erase(lo, hi),
			None => None,
		};
	}

	/// A new point at a widget pixel: where two objects cross, on one, or free.
	fn draw_point(&self, x: f64, y: f64) -> Option<u32> {
		let at = self.page_at(x, y);
		if let Some([a, b]) = self.crossing_at(x, y) {
			self.apply("Intersection Point(s)", GeometryEdit::AddIntersection { a, b })?;
			return self.hit(x, y, true);
		}
		let on = self.hit_fitting(x, y, Takes::Path);
		self.add_point(on, at)
	}

	/// The two objects that cross next to a widget pixel.
	fn crossing_at(&self, x: f64, y: f64) -> Option<[u32; 2]> {
		let at = self.page_at(x, y);
		let near = |q: Pt| q.dist(at) * self.map().k() <= NEAR;
		let shapes = self.figure.borrow().shapes();
		let crossed: Vec<(u32, Shape)> = {
			let page = self.page.borrow();
			let page = page.as_ref()?;
			let ti = self.ti.borrow();
			ti.iter()
				.zip(shapes.iter())
				.filter(|(t, _)| {
					self.reachable(page, **t)
						&& self
							.object(page, **t)
							.is_some_and(|o| o.shown && Takes::Crossed.fits(&o.class))
				})
				.filter_map(|(t, s)| Some((*t, s.clone()?)))
				.collect()
		};
		crossed.iter().enumerate().find_map(|(i, (a, s))| {
			let (b, _) = crossed[i + 1..]
				.iter()
				.find(|(_, r)| intersect(s, r).into_iter().any(near))?;
			Some([*a, *b])
		})
	}

	/// The point there is at `p`, or a new free one.
	fn corner(&self, p: Pt) -> Option<u32> {
		self.point_near(p).or_else(|| self.add_point(None, p))
	}

	fn corners(&self, at: &[Pt]) -> Option<Vec<u32>> {
		let ids: Vec<u32> = at.iter().map(|&p| self.corner(p)).collect::<Option<_>>()?;
		// Two corners at one point make no shape.
		(1..ids.len()).all(|i| !ids[..i].contains(&ids[i])).then_some(ids)
	}

	fn point_near(&self, p: Pt) -> Option<u32> {
		let (x, y) = self.px_of(p);
		self.hit(x, y, true)
	}

	/// A segment from a point to another, or a line through a point: one at an end, one it passes, or a new one.
	fn draw_line(&self, a: Pt, b: Pt) -> Option<u32> {
		let (start, end) = (self.point_near(a), self.point_near(b));
		if let (Some(p), Some(q)) = (start, end)
			&& p != q
		{
			let edit = GeometryEdit::Add {
				kind: Construct::Segment,
				parents: vec![p, q],
			};
			return self.apply("Segment", edit);
		}
		let along = self.aligned(b - a);
		let from = start
			.or(end)
			.or_else(|| self.passed(a, b))
			.or_else(|| self.add_point(None, a))?;
		let toward = self.point_at(from)? + along;
		self.apply(
			"Line",
			GeometryEdit::AddLine {
				from,
				toward: [toward.x, toward.y],
				ray: false,
			},
		)
	}

	/// The point the stroke from `a` to `b` passes nearest.
	fn passed(&self, a: Pt, b: Pt) -> Option<u32> {
		let stroke = Shape::Segment(a, b);
		let far = |p: Pt| stroke.distance(p) * self.map().k();
		self.points()
			.into_iter()
			.map(|(id, p)| (id, far(p)))
			.filter(|(_, d)| *d <= NEAR)
			.min_by(|a, b| a.1.total_cmp(&b.1))
			.map(|(id, _)| id)
	}

	/// The points this view draws, with their places.
	fn points(&self) -> Vec<(u32, Pt)> {
		let shapes = self.figure.borrow().shapes();
		let ti = self.ti.borrow();
		ti.iter()
			.zip(shapes.iter())
			.filter(|(t, _)| self.drawn(**t))
			.filter_map(|(t, s)| match s {
				Some(Shape::Point(p)) => Some((*t, *p)),
				_ => None,
			})
			.collect()
	}

	/// Direction `d`, turned to be parallel or perpendicular to the straight object or side it nearly is to.
	fn aligned(&self, d: Pt) -> Pt {
		let within = self.setting(ALIGN).clamp(0.0, 45.0).to_radians();
		let quarter = std::f64::consts::FRAC_PI_2;
		let shapes = self.figure.borrow().shapes();
		let ti = self.ti.borrow();
		let sides = ti
			.iter()
			.zip(shapes.iter())
			.filter(|(t, _)| self.drawn(**t))
			.filter_map(|(_, s)| s.as_ref())
			.flat_map(|s| match s {
				Shape::Line(a, b) | Shape::Ray(a, b) | Shape::Segment(a, b) | Shape::Vector(a, b) => vec![(*a, *b)],
				Shape::Polygon(_) => s.edges(),
				_ => Vec::new(),
			});
		let turn = sides
			.map(|(a, b)| {
				let off = d.angle() - (b - a).angle();
				off - quarter * (off / quarter).round()
			})
			.min_by(|a, b| a.abs().total_cmp(&b.abs()));
		match turn {
			Some(turn) if turn.abs() < within => d.rotate(Pt::new(0.0, 0.0), -turn),
			_ => d,
		}
	}

	/// An ellipse by its middle and its half axes' ends: its foci and a point on it.
	fn draw_ellipse(&self, [middle, long, short]: [Pt; 3]) -> Option<u32> {
		// About a point that is there.
		let centre = self.point_near(middle).and_then(|p| self.point_at(p)).unwrap_or(middle);
		let (a, b) = (middle.dist(long), middle.dist(short));
		let reach = (long - middle) * ((a * a - b * b).max(0.0).sqrt() / a);
		let parents = [centre - reach, centre + reach, centre + (short - middle)]
			.into_iter()
			.map(|p| self.add_point(None, p))
			.collect::<Option<Vec<_>>>()?;
		self.apply(
			"Ellipse",
			GeometryEdit::Add {
				kind: Construct::Ellipse,
				parents,
			},
		)
	}

	fn draw_square(&self, middle: Pt, corner: Pt) -> Option<u32> {
		let centre = self.corner(middle)?;
		let vertex = self.corner(self.point_at(centre)? + (corner - middle))?;
		(centre != vertex).then_some(())?;
		self.apply(
			"Regular Polygon",
			GeometryEdit::AddRegularPolygon {
				centre,
				vertex,
				sides: 4,
				step: 1,
			},
		)
	}

	/// An arc from one straight object to another measures the angle between them; their crossing becomes a named
	/// point when there is none.
	fn draw_angle(&self, a: Pt, b: Pt) -> Option<u32> {
		let straight = |p: Pt| {
			let (x, y) = self.px_of(p);
			self.hit_fitting(x, y, Takes::Straight)
		};
		let (one, other) = (straight(a)?, straight(b)?);
		let shape = |id: u32| self.fig_id(id).and_then(|i| self.figure.borrow().shapes()[i].clone());
		let cross = *intersect(&shape(one)?, &shape(other)?).first()?;
		let vertex = match self.point_near(cross) {
			Some(p) => p,
			None => {
				self.apply(
					"Intersection Point(s)",
					GeometryEdit::AddIntersection { a: one, b: other },
				)?;
				let p = self.point_near(cross)?;
				self.name_next(p);
				p
			}
		};
		// A point of the object on the arc's side of the vertex, or a new one where the arc met it.
		let arm = |on: u32, at: Pt| {
			let parents = self
				.page
				.borrow()
				.as_ref()
				.and_then(|p| self.object(p, on))
				.map_or(Vec::new(), |o| o.parents.clone());
			parents
				.into_iter()
				.find(|&p| p != vertex && self.point_at(p).is_some_and(|q| (q - cross).dot(at - cross) > 0.0))
				.or_else(|| self.add_point(Some(on), at))
		};
		let (first, second) = (arm(one, a)?, arm(other, b)?);
		self.apply(
			"Angle",
			GeometryEdit::Measure {
				kind: Measurement::Angle,
				of: vec![first, vertex, second],
				at: None,
			},
		)
	}

	/// On a page with graphs an open bow is a function, its coefficients rounded.
	fn draw_parabola(&self, points: &[Pt]) -> Option<u32> {
		self.host.as_ref()?;
		let graph: Vec<Pt> = {
			let page = self.page.borrow();
			let page = page.as_ref()?;
			points
				.iter()
				.map(|p| page.to_graph([p.x, p.y]))
				.map(|[x, y]| Pt::new(x, y))
				.collect()
		};
		let q = self.setting(QUANT).max(2.0);
		let [a, b, c] = parabola_of(&graph)?.map(|v| (v * q).round() / q);
		if a == 0.0 {
			return None;
		}
		let body: String = [(a, "x^2"), (b, "x"), (c, "")]
			.into_iter()
			.map(|(v, x)| match (v.abs(), if v < 0.0 { '-' } else { '+' }) {
				(0.0, _) => String::new(),
				(1.0, sign) if !x.is_empty() => format!("{sign}{x}"),
				(v, sign) if x.is_empty() => format!("{sign}{v}"),
				(v, sign) => format!("{sign}{v}*{x}"),
			})
			.collect();
		let define = self.on_function.borrow();
		define.as_ref()?(body.trim_start_matches('+'));
		None
	}

	/// Every point in the box goes, with what is built on it.
	fn erase(&self, lo: Pt, hi: Pt) -> Option<u32> {
		let inside = |p: Pt| (lo.x..=hi.x).contains(&p.x) && (lo.y..=hi.y).contains(&p.y);
		let gone: Vec<u32> = self
			.points()
			.into_iter()
			.filter(|(_, p)| inside(*p))
			.map(|(id, _)| id)
			.collect();
		if !gone.is_empty() {
			self.apply("Delete", GeometryEdit::Delete(gone));
		}
		None
	}

	/// Names point `id`, unless the settings did.
	fn name_next(&self, id: u32) {
		let page = self.page.borrow();
		let unnamed = page
			.as_ref()
			.filter(|p| self.object(p, id).is_some_and(|o| o.name.is_none()));
		let name = unnamed.map(Geometry::free_name);
		drop(page);
		if let Some(name) = name {
			self.apply("Label", GeometryEdit::Rename { id, name });
		}
	}

	/// The number the problem's variable holds, or what it is without one.
	fn setting(&self, (name, without): (&str, f64)) -> f64 {
		self.tab
			.upgrade()
			.and_then(|tab| {
				let doc = tab.doc.borrow();
				let all = doc.problem(self.pane.problem).ok()?.variables();
				all.iter()
					.find(|v| v.name.eq_ignore_ascii_case(name))?
					.value
					.parse()
					.ok()
			})
			.filter(|v: &f64| v.is_finite())
			.unwrap_or(without)
	}
}
