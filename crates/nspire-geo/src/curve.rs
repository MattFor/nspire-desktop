//! Points on an exact conic, its tangents and its crossings. In a frame of its own each conic is a quotient of forms of
//! degree two in the cosine and sine of one angle φ, from 0 to π, so each question is a zero of a smooth function of φ.

use std::f64::consts::PI;

use crate::{Conic, Graph, Pt, Shape, graph};

/// Samples of one turn of φ.
const SAMPLES: usize = 720;

/// The frame of a conic, and the point at φ in it as `[X, Y, W]`: the point is `origin + x·X/W + y·Y/W`.
struct Frame {
	origin: Pt,
	x: Pt,
	y: Pt,
	/// X, Y and W with their slopes, from the cosine and sine of φ.
	form: fn(f64, f64) -> [[f64; 2]; 3],
	/// 0 on the conic, from X, Y and W.
	side: fn([f64; 3]) -> f64,
}

impl Conic {
	fn frame(self) -> Option<Frame> {
		let f = match self {
			Conic::Ellipse { centre, u, v } => Frame {
				origin: centre,
				x: u,
				y: v,
				form: |c, s| {
					[
						[c * c - s * s, -4.0 * c * s],
						[2.0 * c * s, 2.0 * (c * c - s * s)],
						[1.0, 0.0],
					]
				},
				side: |[x, y, w]| x * x + y * y - w * w,
			},
			Conic::Hyperbola { centre, u, v } => Frame {
				origin: centre,
				x: u,
				y: v,
				form: |c, s| {
					[
						[1.0, 0.0],
						[2.0 * c * s, 2.0 * (c * c - s * s)],
						[c * c - s * s, -4.0 * c * s],
					]
				},
				side: |[x, y, w]| x * x - y * y - w * w,
			},
			Conic::Parabola { focus, vertex } => Frame {
				origin: vertex,
				x: (focus - vertex).perp() * -2.0,
				y: focus - vertex,
				form: |c, s| [[c * s, c * c - s * s], [s * s, 2.0 * c * s], [c * c, -2.0 * c * s]],
				side: |[x, y, w]| x * x - y * w,
			},
		};
		let area = f.x.cross(f.y);
		(area.is_finite() && area != 0.0 && f.origin.is_finite()).then_some(f)
	}

	/// The same curve from a level `u` where it has one: how TI counts the places on a conic through five points, by
	/// completing the square in x. `u` and `v` are then no axes, but each is in the direction of the curve at the other.
	pub(crate) fn level(self) -> Conic {
		let (centre, u, v, sign) = match self {
			Conic::Ellipse { centre, u, v } => (centre, u, v, 1.0),
			Conic::Hyperbola { centre, u, v } => (centre, u, v, -1.0),
			Conic::Parabola { .. } => return self,
		};
		// u·uᵀ ± v·vᵀ is the same for every such pair.
		let (xx, xy, yy) = (
			u.x * u.x + sign * v.x * v.x,
			u.x * u.y + sign * v.x * v.y,
			u.y * u.y + sign * v.y * v.y,
		);
		let up = Pt::new(xy / yy, 1.0) * yy.abs().sqrt();
		let flat = Pt::new((xx - xy * xy / yy).abs().sqrt(), 0.0);
		if !(up.is_finite() && flat.is_finite() && flat.x > 0.0 && up.y > 0.0) {
			return self;
		}
		match self {
			Conic::Ellipse { .. } => Conic::Ellipse { centre, u: flat, v: up },
			// The branches open to the side, or up and down.
			_ if yy < 0.0 => Conic::Hyperbola { centre, u: flat, v: up },
			_ => Conic::Hyperbola { centre, u: up, v: flat },
		}
	}

	/// The point at `t`, an angle from 0 to π: half the angle in an ellipse's own axes from the end of `u`; on a parabola
	/// its tangent is the distance from the axis over twice that of focus and vertex, on a hyperbola the tangent of its
	/// double the part of `v`. Nothing at a point too far away.
	pub fn at(self, t: f64) -> Option<Pt> {
		self.frame()?.at(t)
	}

	/// The place on the curve nearest to `p` and the point there (see [`Conic::at`]).
	pub fn project(self, p: Pt) -> Option<(f64, Pt)> {
		let f = self.frame()?;
		let q = p - f.origin;
		// The way from `p` to the curve is at right angles to the curve.
		let across = |t: f64| {
			let [[x, dx], [y, dy], [w, dw]] = f.forms(t);
			let (n, dn) = (f.x * x + f.y * y, f.x * dx + f.y * dy);
			let (to, along) = (n - q * w, dn * w - n * dw);
			to.dot(along)
		};
		// A point on the curve is its own nearest one.
		let (x, y) = (q.cross(f.y) / f.x.cross(f.y), f.x.cross(q) / f.x.cross(f.y));
		let own = match self {
			Conic::Ellipse { .. } => y.atan2(x) / 2.0,
			Conic::Hyperbola { .. } => (y * x.signum()).atan2(x.signum()) / 2.0,
			Conic::Parabola { .. } => x.atan(),
		};
		zeros(across, 0.0)
			.into_iter()
			.chain([own.rem_euclid(PI)])
			.filter_map(|t| Some((t, f.at(t)?)))
			.min_by(|a, b| a.1.dist(p).total_cmp(&b.1.dist(p)))
	}

	/// The direction of the tangent at `t`, of length 1.
	pub fn direction(self, t: f64) -> Option<Pt> {
		let f = self.frame()?;
		let [[x, dx], [y, dy], [w, dw]] = f.forms(t);
		((f.x * dx + f.y * dy) * w - (f.x * x + f.y * y) * dw).unit()
	}

	/// 0 on the curve, with a sign for each of its sides; near the curve about the distance.
	fn side(self, p: Pt) -> f64 {
		let Some(f) = self.frame() else { return f64::NAN };
		let at = |p: Pt| (f.side)(f.inside(p - f.origin, 1.0));
		let h = 1e-6 * f.x.len().min(f.y.len());
		let slope = Pt::new(
			at(p + Pt::new(h, 0.0)) - at(p - Pt::new(h, 0.0)),
			at(p + Pt::new(0.0, h)) - at(p - Pt::new(0.0, h)),
		);
		at(p) / (slope.len() / (2.0 * h)).max(1.0 / f.x.len().max(f.y.len()))
	}

	/// Where the curve crosses or touches `other`, from left to right: another conic when `conic` is given, else a
	/// straight or round shape. Two conics that are one curve cross nowhere.
	pub fn crossings(self, other: &Shape, conic: Option<Conic>) -> Vec<Pt> {
		let Some(f) = self.frame() else { return Vec::new() };
		let round = |(centre, r): (Pt, f64)| Conic::Ellipse {
			centre,
			u: Pt::new(r, 0.0),
			v: Pt::new(0.0, r),
		};
		// The same scale all along the curve: 1 is far away from `other`.
		let ts = if let Some((a, b, ..)) = other.linear().filter(|_| conic.is_none()) {
			let Some(n) = (b - a).unit().map(Pt::perp) else {
				return Vec::new();
			};
			let k = [f.x.dot(n), f.y.dot(n), (f.origin - a).dot(n)];
			let size = k.iter().fold(0.0, |s: f64, v| s + v.abs());
			zeros(
				|t| {
					let v = f.point(t);
					let long = v.iter().fold(0.0, |s: f64, v| s + v * v).sqrt();
					(k[0] * v[0] + k[1] * v[1] + k[2] * v[2]) / (long * size)
				},
				TOUCH,
			)
		} else if let Some(g) = conic.or(other.round().map(round)).and_then(Conic::frame) {
			let by = f.origin - g.origin;
			zeros(
				|t| {
					let [x, y, w] = f.point(t);
					let v = g.inside(f.x * x + f.y * y + by * w, w);
					(g.side)(v) / (v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
				},
				TOUCH,
			)
		} else {
			return Vec::new();
		};
		// Two parabolas with axes in one direction meet at infinity: what comes near there is no crossing.
		let on = |p: &Pt| match (conic, other.linear()) {
			(Some(c), _) => c.side(*p).abs() < 1e-7,
			(_, Some((a, b, ..))) => ((*p - a).cross(b - a) / a.dist(b)).abs() < 1e-7 && other.holds(*p),
			_ => other.holds(*p),
		};
		let mut out: Vec<Pt> = ts
			.into_iter()
			.filter_map(|t| f.at(t))
			.filter(|p| p.dist(f.origin) < 1e4 && on(p))
			.collect();
		out.sort_by(|a, b| {
			let (a, b) = (across(*a), across(*b));
			a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
		});
		out
	}

	/// Where graph `g` crosses or touches the curve, from left to right.
	pub fn meets(self, g: &Graph) -> Vec<Pt> {
		graph::zeros(g, |x| self.side(Pt::new(x, (g.f)(x))))
	}

	/// The length once round an ellipse; the others have none.
	pub fn length(self) -> Option<f64> {
		let Conic::Ellipse { u, v, .. } = self else { return None };
		// By the arithmetic and geometric mean of the half axes.
		let (a, b) = (u.len(), v.len());
		let (mut x, mut y, mut m, mut s) = (a.max(b), a.min(b), 1.0, 0.0);
		if y <= 1e-9 * x {
			return Some(4.0 * x);
		}
		while x - y > 1e-9 * x {
			(x, y) = ((x + y) / 2.0, (x * y).sqrt());
			m *= 2.0;
			s += m * (x - y) * (x - y);
		}
		let l = PI * ((a + b) * (a + b) - s) / (x + y);
		l.is_finite().then_some(l)
	}

	/// The area inside an ellipse; the others have none.
	pub fn area(self) -> Option<f64> {
		match self {
			Conic::Ellipse { u, v, .. } => Some(PI * u.cross(v).abs()).filter(|a| a.is_finite()),
			_ => None,
		}
	}
}

impl Frame {
	fn forms(&self, t: f64) -> [[f64; 2]; 3] {
		let (s, c) = t.sin_cos();
		(self.form)(c, s)
	}

	fn point(&self, t: f64) -> [f64; 3] {
		self.forms(t).map(|v| v[0])
	}

	/// X, Y and W of the place `q/w` from the origin.
	fn inside(&self, q: Pt, w: f64) -> [f64; 3] {
		let area = self.x.cross(self.y);
		[q.cross(self.y) / area, self.x.cross(q) / area, w]
	}

	fn at(&self, t: f64) -> Option<Pt> {
		let [x, y, w] = self.point(t);
		let p = self.origin + (self.x * x + self.y * y) * (1.0 / w);
		(w.abs() > 1e-9 * x.hypot(y) && p.is_finite()).then_some(p)
	}
}

/// What orders points from left to right, and from below where one is over another up to rounding.
pub fn across(p: Pt) -> (f64, f64) {
	((p.x * 1e8).round(), p.y)
}

/// How near to 0, on a scale of 1, a function that does not change its sign counts as a touch.
const TOUCH: f64 = 1e-11;

/// The zeros from 0 to π of `f`, smooth and repeating after π (its sign may turn over): where its sign changes, and
/// where it touches 0 within `touch`. None when it is 0 all over.
fn zeros(f: impl Fn(f64) -> f64, touch: f64) -> Vec<f64> {
	let step = PI / SAMPLES as f64;
	// Between the places that figures like best: the ends of the axes.
	let at = |k: usize| (k as f64 + 0.382) * step;
	let v: Vec<f64> = (0..SAMPLES + 2).map(|k| f(at(k))).collect();
	if v.iter().all(|y| y.abs() <= 1e-9 && touch > 0.0) {
		return Vec::new();
	}
	let bisect = |mut lo: f64, mut hi: f64| {
		let below = f(lo) < 0.0;
		for _ in 0..60 {
			let m = (lo + hi) / 2.0;
			if (f(m) < 0.0) == below { lo = m } else { hi = m }
		}
		(lo + hi) / 2.0
	};
	let mut out = Vec::new();
	for k in 0..SAMPLES {
		let (a, b, c) = (v[k], v[k + 1], v[k + 2]);
		if a == 0.0 {
			out.push(at(k));
		} else if a * b < 0.0 {
			out.push(bisect(at(k), at(k + 1)));
		} else if a * b > 0.0 && b * c > 0.0 && b.abs() < a.abs() && b.abs() <= c.abs() {
			// Nearest to 0 between its neighbours: it may touch there, or cross twice.
			let up = b.signum();
			let (mut lo, mut hi) = (at(k), at(k + 2));
			for _ in 0..80 {
				let (p, q) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
				if up * f(p) < up * f(q) { hi = q } else { lo = p }
			}
			let m = (lo + hi) / 2.0;
			let low = up * f(m);
			if low.abs() <= touch {
				out.push(m);
			} else if low < 0.0 {
				out.extend([bisect(at(k), m), bisect(m, at(k + 2))]);
			}
		}
	}
	for t in &mut out {
		*t = t.rem_euclid(PI);
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{conic_of, intersect};

	const ORIGIN: Pt = Pt { x: 0.0, y: 0.0 };

	/// An ellipse, a parabola and a hyperbola, `k` times as large, turned by `turn` and moved by `by`.
	fn conics(k: f64, turn: f64, by: Pt) -> [Conic; 3] {
		let p = |x: f64, y: f64| (Pt::new(x, y) * k).rotate(ORIGIN, turn);
		[
			Conic::Ellipse {
				centre: by,
				u: p(5.0, 0.0),
				v: p(0.0, 3.0),
			},
			Conic::Parabola {
				focus: by + p(0.0, 0.5),
				vertex: by,
			},
			Conic::Hyperbola {
				centre: by,
				u: p(1.5, 0.0),
				v: p(0.0, 2.0),
			},
		]
	}

	fn near(got: &[Pt], want: &[(f64, f64)]) {
		// A touch is as exact as the root of rounding.
		let same = got.len() == want.len() && got.iter().zip(want).all(|(p, w)| p.dist(Pt::new(w.0, w.1)) < 1e-7);
		assert!(same, "{got:?} is not {want:?}");
	}

	#[test]
	fn lines_cross_conics_where_algebra_says() {
		let [e, p, h] = conics(1.0, 0.0, ORIGIN);
		let line = |a: (f64, f64), b: (f64, f64)| Shape::Line(Pt::new(a.0, a.1), Pt::new(b.0, b.1));
		near(
			&e.crossings(&line((-1.0, 0.0), (1.0, 0.0)), None),
			&[(-5.0, 0.0), (5.0, 0.0)],
		);
		near(
			&e.crossings(&line((3.0, 0.0), (3.0, 1.0)), None),
			&[(3.0, -2.4), (3.0, 2.4)],
		);
		near(&e.crossings(&line((0.0, 3.0), (1.0, 3.0)), None), &[(0.0, 3.0)]);
		near(&e.crossings(&line((0.0, 3.001), (1.0, 3.001)), None), &[]);
		// y = x²/2; a line along its axis crosses once.
		near(
			&p.crossings(&line((0.0, 2.0), (1.0, 2.0)), None),
			&[(-2.0, 2.0), (2.0, 2.0)],
		);
		near(&p.crossings(&line((3.0, 0.0), (3.0, 1.0)), None), &[(3.0, 4.5)]);
		near(&p.crossings(&line((0.0, 0.0), (1.0, 0.0)), None), &[(0.0, 0.0)]);
		// Both branches, one of them, and a line between them.
		near(
			&h.crossings(&line((0.0, 0.0), (1.0, 0.0)), None),
			&[(-1.5, 0.0), (1.5, 0.0)],
		);
		near(
			&h.crossings(&line((2.5, 0.0), (2.5, 1.0)), None),
			&[(2.5, -8.0 / 3.0), (2.5, 8.0 / 3.0)],
		);
		near(&h.crossings(&line((0.0, 0.0), (0.0, 1.0)), None), &[]);
		// An asymptote, and a line in its direction.
		near(&h.crossings(&line((0.0, 0.0), (1.5, 2.0)), None), &[]);
		assert_eq!(h.crossings(&line((1.0, 0.0), (2.5, 2.0)), None).len(), 1);
		// A segment and a ray keep what is on them.
		let part = Shape::Segment(Pt::new(0.0, 0.0), Pt::new(9.0, 0.0));
		near(&e.crossings(&part, None), &[(5.0, 0.0)]);
		near(
			&e.crossings(&Shape::Ray(Pt::new(0.0, 0.0), Pt::new(-1.0, 0.0)), None),
			&[(-5.0, 0.0)],
		);
		let circle = Shape::Circle {
			centre: ORIGIN,
			radius: 4.0,
		};
		let x = (16.0f64 - 2.25 * 2.25).sqrt();
		near(
			&e.crossings(&circle, None),
			&[(-x, -2.25), (-x, 2.25), (x, -2.25), (x, 2.25)],
		);
	}

	/// The same curve, with `u` or `v` level.
	#[test]
	fn a_level_conic_is_the_same_curve() {
		for turn in [0.0, 0.3, 1.1, 1.9, 2.8] {
			for c in conics(1.0, turn, Pt::new(3.0, 1.0)) {
				let l = c.level();
				for i in 0..40 {
					let Some(p) = l.at(PI * (f64::from(i) + 0.3) / 40.0) else {
						continue;
					};
					assert!(c.side(p).abs() < 1e-9 * (1.0 + p.len()), "{c:?} {l:?} {p:?}");
				}
				match l {
					Conic::Ellipse { u, v, .. } => assert!(u.y == 0.0 && u.x > 0.0 && v.y > 0.0),
					Conic::Hyperbola { u, v, .. } => assert!(u.y == 0.0 && v.y > 0.0 || v.y == 0.0 && u.y > 0.0),
					Conic::Parabola { .. } => assert_eq!(c, l),
				}
			}
		}
	}

	#[test]
	fn conics_cross_conics() {
		let [e, p, _] = conics(1.0, 0.0, ORIGIN);
		let any = Shape::Point(ORIGIN);
		// The same ellipse on its side.
		let side = Conic::Ellipse {
			centre: ORIGIN,
			u: Pt::new(0.0, 5.0),
			v: Pt::new(3.0, 0.0),
		};
		let k = (225.0f64 / 34.0).sqrt();
		near(&e.crossings(&any, Some(side)), &[(-k, -k), (-k, k), (k, -k), (k, k)]);
		// One curve crosses itself nowhere, and parabolas moved along the axis meet only at infinity.
		near(&e.crossings(&any, Some(e)), &[]);
		for up in [0.01, 1.0, 40.0] {
			let above = Conic::Parabola {
				focus: Pt::new(0.0, 0.5 + up),
				vertex: Pt::new(0.0, up),
			};
			near(&p.crossings(&any, Some(above)), &[]);
		}
		// Touching from inside at one end: y²/9 + (x−3)²/4 = 1 is inside e but for (5, 0).
		let inner = Conic::Ellipse {
			centre: Pt::new(3.0, 0.0),
			u: Pt::new(2.0, 0.0),
			v: Pt::new(0.0, 1.0),
		};
		near(&e.crossings(&any, Some(inner)), &[(5.0, 0.0)]);
	}

	/// At every size: each crossing lies on both curves, and there are as many as sides of fine corners cross.
	#[test]
	fn crossings_are_on_both_curves_at_every_size() {
		for k in [1e-3, 1.0, 300.0] {
			let mut found = 0;
			for i in 0..40 {
				let f = f64::from(i);
				let by = Pt::new((f * 0.7).sin(), (f * 1.3).cos()) * (3.0 * k);
				let (a, b) = (conics(k, 0.3, ORIGIN), conics(0.8 * k, 0.37 * f, by));
				for a in a {
					let line = Shape::Line(by, by + Pt::new(f.cos(), f.sin()));
					let ends = a.crossings(&line, None);
					assert!(ends.len() <= 2 && ends.iter().all(|p| a.side(*p).abs() < 1e-9 * k.max(1.0)));
					for b in b {
						let all = a.crossings(&line, Some(b));
						found += all.len();
						assert!(all.len() <= 4, "{a:?} {b:?} {all:?}");
						for p in &all {
							let off = a.side(*p).abs().max(b.side(*p).abs());
							assert!(off < 1e-9 * k.max(1.0), "{p:?} is {off} off {a:?} and {b:?}");
						}
						if let (Conic::Ellipse { .. }, Conic::Ellipse { .. }) = (a, b) {
							let corners = |c: Conic| {
								let at = |n: i32| c.at(PI * f64::from(n) / 400.0);
								Shape::Polygon((0..400).filter_map(at).collect())
							};
							assert_eq!(all.len(), intersect(&corners(a), &corners(b)).len(), "{a:?} {b:?}");
						}
					}
				}
			}
			assert!(found > 300, "{found} at {k}");
		}
	}

	#[test]
	fn a_tangent_touches_once_and_the_nearest_point_is_nearest() {
		for c in conics(1.0, 0.4, Pt::new(40.0, 50.0)) {
			for i in 0..60 {
				let t = PI * (f64::from(i) + 0.21) / 60.0;
				let Some(p) = c.at(t).filter(|p| p.dist(Pt::new(40.0, 50.0)) < 60.0) else {
					continue;
				};
				let (again, q) = c.project(p).expect("a place");
				assert!(p.dist(q) < 1e-9, "{p:?} {q:?}");
				let d = c.direction(again).expect("a direction");
				let line = Shape::Line(p, p + d);
				let touch = c.crossings(&line, None);
				assert!(touch.len() == 1 && touch[0].dist(p) < 1e-4, "{c:?} {p:?}: {touch:?}");
				// Beside the curve: no sample of it is nearer.
				for off in [-1.3, 0.4, 7.0] {
					let from = p + d.perp() * off;
					let best = c.project(from).expect("a place").1.dist(from);
					let nearer = (0..1000)
						.filter_map(|k| c.at(PI * f64::from(k) / 1000.0))
						.find(|q| q.dist(from) < best - 1e-9);
					assert_eq!(nearer, None, "{c:?} from {from:?}, {best}");
				}
			}
		}
	}

	#[test]
	fn an_ellipse_has_a_length_and_an_area() {
		for (a, b) in [(5.0, 3.0), (3.0, 5.0), (1e-3, 1e-3), (400.0, 1.0)] {
			let e = Conic::Ellipse {
				centre: ORIGIN,
				u: Pt::new(a, 0.0),
				v: Pt::new(0.0, b),
			};
			// The sum over equal steps of the angle is exact to rounding.
			let n = 20_000;
			let step = |k: i32| {
				let (s, c) = (2.0 * PI * f64::from(k) / f64::from(n)).sin_cos();
				(a * s).hypot(b * c)
			};
			let sum = (0..n).map(step).sum::<f64>() * 2.0 * PI / f64::from(n);
			let got = e.length().expect("a length");
			assert!((got / sum - 1.0).abs() < 1e-10, "{a} {b}: {got} {sum}");
			assert!((e.area().expect("an area") / (PI * a * b) - 1.0).abs() < 1e-14);
		}
		let [_, p, h] = conics(1.0, 0.0, ORIGIN);
		assert!([p, h].iter().all(|c| c.length().is_none() && c.area().is_none()));
	}

	#[test]
	fn degenerate_conics_and_far_places_are_safe() {
		let flat = Conic::Ellipse {
			centre: ORIGIN,
			u: Pt::new(5.0, 0.0),
			v: ORIGIN,
		};
		let nan = Conic::Parabola {
			focus: Pt::new(f64::NAN, 0.0),
			vertex: ORIGIN,
		};
		let line = Shape::Line(ORIGIN, Pt::new(1.0, 1.0));
		for c in [flat, nan] {
			assert!(c.at(1.0).is_none() && c.project(ORIGIN).is_none() && c.crossings(&line, None).is_empty());
		}
		let [e, p, h] = conics(1.0, 0.0, ORIGIN);
		assert!(p.at(PI / 2.0).is_none() && h.at(PI / 4.0).is_none());
		assert!(e.crossings(&Shape::Line(ORIGIN, ORIGIN), None).is_empty());
		assert!(e.crossings(&Shape::Polygon(vec![ORIGIN]), None).is_empty());
		// The centre of a circle is as near to every place.
		let c = conic_of([1.0, 0.0, 1.0, 0.0, 0.0, -4.0]).expect("a circle");
		assert!((c.project(ORIGIN).expect("some place").1.len() - 2.0).abs() < 1e-9);
	}
}
