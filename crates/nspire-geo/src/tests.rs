use super::*;

fn close(a: Pt, b: Pt) -> bool {
	a.dist(b) < 1e-9
}

fn pt(f: &Figure, id: Id) -> Pt {
	match f.shapes()[id] {
		Some(Shape::Point(p)) => p,
		ref s => panic!("{id} is {s:?}"),
	}
}

/// A figure with free points at the given places.
fn points(ps: &[(f64, f64)]) -> (Figure, Vec<Id>) {
	let mut f = Figure::new();
	let ids = ps
		.iter()
		.map(|&(x, y)| f.add(Def::Point(Pt::new(x, y))).unwrap())
		.collect();
	(f, ids)
}

#[test]
fn constructions_follow_their_parents() {
	let (mut f, p) = points(&[(0.0, 0.0), (4.0, 0.0), (1.0, 3.0)]);
	let s = f.add(Def::Segment(p[0], p[1])).unwrap();
	let perp = f.add(Def::Perpendicular { to: s, through: p[2] }).unwrap();
	let para = f
		.add(Def::Parallel {
			to: perp,
			through: p[1],
		})
		.unwrap();
	let bis = f.add(Def::PerpBisector(s)).unwrap();
	let mid = f.add(Def::Midpoint(s)).unwrap();
	let ang = f.add(Def::AngleBisector(p[1], p[0], p[2])).unwrap();
	let sh = f.shapes();
	let dir = |id: Id| match sh[id] {
		Some(Shape::Line(a, b)) => (a, (b - a).unit().unwrap()),
		ref s => panic!("{id} is {s:?}"),
	};
	assert_eq!(dir(perp), (Pt::new(1.0, 3.0), Pt::new(0.0, 1.0)));
	assert_eq!(dir(para), (Pt::new(4.0, 0.0), Pt::new(0.0, 1.0)));
	assert_eq!(dir(bis), (Pt::new(2.0, 0.0), Pt::new(0.0, 1.0)));
	assert!(close(pt(&f, mid), Pt::new(2.0, 0.0)));
	// Half of the angle at A between AB (along x) and AC.
	let (v, u) = dir(ang);
	assert!(close(v, Pt::new(0.0, 0.0)));
	assert!((u.angle() - 3f64.atan2(1.0) / 2.0).abs() < 1e-12);
	// B moves: everything built on the segment turns with it.
	f.move_point(p[1], Pt::new(0.0, 4.0));
	assert!(close(pt(&f, mid), Pt::new(0.0, 2.0)));
	let sh = f.shapes();
	assert!(matches!(sh[perp], Some(Shape::Line(a, b)) if close(a, Pt::new(1.0, 3.0)) && close(b, Pt::new(0.0, 3.0))));
	// A straight angle is bisected by the perpendicular at the vertex.
	let (mut g, q) = points(&[(-1.0, 0.0), (0.0, 0.0), (2.0, 0.0)]);
	let straight = g.add(Def::AngleBisector(q[0], q[1], q[2])).unwrap();
	assert!(
		matches!(g.shapes()[straight], Some(Shape::Line(a, b)) if close(a, Pt::default()) && (b - a).x.abs() < 1e-12)
	);
	// They take what TI's tools take.
	assert_eq!(f.add(Def::Midpoint(perp)), Err(Error::WrongKind(perp)));
	assert_eq!(
		f.add(Def::Perpendicular {
			to: p[0],
			through: p[2]
		}),
		Err(Error::WrongKind(p[0]))
	);
	assert_eq!(f.add(Def::AngleBisector(p[0], p[0], p[2])), Err(Error::Degenerate));
	// A segment shrunk to a point has no direction, but still a midpoint.
	f.move_point(p[1], Pt::new(0.0, 0.0));
	let sh = f.shapes();
	assert_eq!((sh[perp].clone(), sh[bis].clone()), (None, None));
	assert!(close(pt(&f, mid), Pt::new(0.0, 0.0)));
}

/// TI's Rectangle (a side and a signed height), its corners as points, and Compass follow their parents.
#[test]
fn rectangles_corners_and_compass_circles_follow() {
	let (mut f, p) = points(&[(0.0, 0.0), (4.0, 0.0), (1.0, 1.0)]);
	let r = f
		.add(Def::RectSide {
			a: p[0],
			b: p[1],
			height: -2.0,
		})
		.unwrap();
	let c = f.add(Def::Vertex { of: r, index: 2 }).unwrap();
	let s = f.add(Def::Segment(p[0], p[1])).unwrap();
	let k = f
		.add(Def::CircleSeg {
			centre: p[2],
			segment: s,
		})
		.unwrap();
	assert_eq!(f.shapes()[c], Some(Shape::Point(Pt::new(4.0, -2.0))));
	f.move_point(p[1], Pt::new(0.0, 4.0));
	let shapes = f.shapes();
	assert_eq!(shapes[c], Some(Shape::Point(Pt::new(2.0, 4.0))));
	assert_eq!(
		shapes[k],
		Some(Shape::Circle {
			centre: Pt::new(1.0, 1.0),
			radius: 4.0
		})
	);
	assert_eq!(f.free_points(c), vec![p[0], p[1]]);
	assert!(
		f.add(Def::RectSide {
			a: p[0],
			b: p[1],
			height: 0.0
		})
		.is_err()
	);
	assert!(
		f.add(Def::CircleSeg {
			centre: p[2],
			segment: r
		})
		.is_err()
	);
	let far = f.add(Def::Vertex { of: r, index: 9 }).unwrap();
	assert_eq!(f.shapes()[far], None);
}

/// Symmetry, Rotation, Reflection, Translation and Dilation images follow their object and what defines the map.
#[test]
fn images_follow_their_object_and_map() {
	use crate::Map;
	let (mut f, p) = points(&[(1.0, 0.0), (3.0, 0.0), (0.0, 0.0), (0.0, 2.0)]);
	let s = f.add(Def::Segment(p[0], p[1])).unwrap();
	let half = f
		.add(Def::Image {
			of: p[0],
			by: Map::HalfTurn(p[2]),
		})
		.unwrap();
	let turn = f
		.add(Def::Image {
			of: s,
			by: Map::Turn {
				centre: p[2],
				degrees: 90.0,
			},
		})
		.unwrap();
	let axis = f.add(Def::Line(p[2], p[3])).unwrap();
	let mirror = f
		.add(Def::Image {
			of: s,
			by: Map::Mirror(axis),
		})
		.unwrap();
	let v = f.add(Def::Vector(p[2], p[3])).unwrap();
	let c = f
		.add(Def::CircleRadius {
			centre: p[0],
			radius: 1.0,
		})
		.unwrap();
	let shifted = f
		.add(Def::Image {
			of: c,
			by: Map::Shift(v),
		})
		.unwrap();
	let big = f
		.add(Def::Image {
			of: c,
			by: Map::Scale {
				centre: p[2],
				factor: -2.0,
			},
		})
		.unwrap();
	let end = f.add(Def::Vertex { of: turn, index: 1 }).unwrap();
	// An image of a segment is a segment to the tools.
	let mid = f.add(Def::Midpoint(turn)).unwrap();
	let sh = f.shapes();
	let pt = |i: usize| match &sh[i] {
		Some(Shape::Point(q)) => *q,
		s => panic!("{s:?}"),
	};
	assert!(close(pt(half), Pt::new(-1.0, 0.0)));
	assert!(close(pt(end), Pt::new(0.0, 3.0)));
	assert!(close(pt(mid), Pt::new(0.0, 2.0)));
	assert!(
		matches!(&sh[mirror], Some(Shape::Segment(a, b)) if close(*a, Pt::new(-1.0, 0.0)) && close(*b, Pt::new(-3.0, 0.0)))
	);
	assert!(
		matches!(&sh[shifted], Some(Shape::Circle { centre, radius }) if close(*centre, Pt::new(1.0, 2.0)) && (*radius - 1.0).abs() < 1e-12)
	);
	assert!(
		matches!(&sh[big], Some(Shape::Circle { centre, radius }) if close(*centre, Pt::new(-2.0, 0.0)) && (*radius - 2.0).abs() < 1e-12)
	);
	f.move_point(p[1], Pt::new(5.0, 0.0));
	assert!(matches!(f.shapes()[end], Some(Shape::Point(q)) if close(q, Pt::new(0.0, 5.0))));
	assert_eq!(
		f.add(Def::Image {
			of: s,
			by: Map::Scale {
				centre: p[2],
				factor: 0.0
			}
		}),
		Err(Error::Degenerate)
	);
	assert_eq!(
		f.add(Def::Image {
			of: s,
			by: Map::Mirror(c)
		}),
		Err(Error::WrongKind(c))
	);
	let not_a_vector = f
		.add(Def::Image {
			of: s,
			by: Map::Shift(s),
		})
		.unwrap();
	assert_eq!(f.shapes()[not_a_vector], None);
}

/// Foreign figures: a polygon of many corners and a long chain of images add and draw in linear time.
#[test]
fn big_polygons_and_image_chains_come_quickly() {
	let n = 100_000;
	let ps: Vec<(f64, f64)> = (0..n).map(|i| (f64::from(i), f64::from(i % 7))).collect();
	let (mut f, p) = points(&ps);
	let start = nspire_test::CpuInstant::now();
	f.add(Def::Polygon(p.clone())).unwrap();
	let mut last = f.add(Def::Segment(p[0], p[1])).unwrap();
	for _ in 0..n {
		last = f
			.add(Def::Image {
				of: last,
				by: crate::Map::HalfTurn(p[2]),
			})
			.unwrap();
	}
	f.add(Def::Midpoint(last)).unwrap();
	assert!(f.shapes().iter().all(Option::is_some));
	assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

/// A locus pays for the corners it copies: big regular polygons before it leave room for few loci.
#[test]
fn loci_pay_for_the_polygons_before_them() {
	let (mut f, p) = points(&[(0.0, 0.0), (1.0, 0.0)]);
	for _ in 0..1000 {
		f.add(Def::RegularPolygon {
			centre: p[0],
			vertex: p[1],
			sides: 1000,
			step: 1,
		})
		.unwrap();
	}
	let circle = f
		.add(Def::CircleRadius {
			centre: p[0],
			radius: 2.0,
		})
		.unwrap();
	let on = f.add(Def::PointOn { on: circle, t: 0.5 }).unwrap();
	let image = f
		.add(Def::Image {
			of: on,
			by: crate::Map::HalfTurn(p[0]),
		})
		.unwrap();
	let loci: Vec<Id> = (0..50)
		.map(|_| {
			f.add(Def::Locus {
				driver: on,
				traced: image,
			})
			.unwrap()
		})
		.collect();
	let start = nspire_test::CpuInstant::now();
	let s = f.shapes();
	let drawn = loci.iter().filter(|&&l| s[l].is_some()).count();
	assert!((1..5).contains(&drawn), "{drawn}");
	assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

/// A locus: the midpoint of a fixed point and a point running round a circle traces a circle of half the size; on
/// a segment it traces a segment, there and back. Many loci over a long chain stay quick.
#[test]
fn loci_trace_their_point() {
	let (mut f, p) = points(&[(0.0, 0.0), (4.0, 0.0), (0.0, 4.0)]);
	let circle = f
		.add(Def::CircleRadius {
			centre: p[0],
			radius: 2.0,
		})
		.unwrap();
	let on = f.add(Def::PointOn { on: circle, t: 0.5 }).unwrap();
	let half = f.add(Def::Segment(on, p[1])).unwrap();
	let mid = f.add(Def::Midpoint(half)).unwrap();
	let locus = f
		.add(Def::Locus {
			driver: on,
			traced: mid,
		})
		.unwrap();
	let seg = f.add(Def::Segment(p[0], p[1])).unwrap();
	let on2 = f.add(Def::PointOn { on: seg, t: 0.5 }).unwrap();
	let half2 = f.add(Def::Segment(on2, p[2])).unwrap();
	let mid2 = f.add(Def::Midpoint(half2)).unwrap();
	let open = f
		.add(Def::Locus {
			driver: on2,
			traced: mid2,
		})
		.unwrap();
	assert_eq!(
		f.add(Def::Locus {
			driver: p[0],
			traced: mid
		}),
		Err(Error::Degenerate)
	);
	let s = f.shapes();
	let Some(Shape::Polygon(round)) = &s[locus] else {
		panic!("{:?}", s[locus])
	};
	assert_eq!(round.len(), crate::LOCUS_POINTS);
	assert!(round.iter().all(|q| (q.dist(Pt::new(2.0, 0.0)) - 1.0).abs() < 1e-9));
	let Some(Shape::Polygon(line)) = &s[open] else {
		panic!("{:?}", s[open])
	};
	assert_eq!(line.len(), 2 * crate::LOCUS_POINTS - 2);
	assert!(close(line[0], Pt::new(0.0, 2.0)) && close(line[crate::LOCUS_POINTS - 1], Pt::new(2.0, 2.0)));
	// 2000 loci over a 2000-point chain: the budget stops them quickly.
	let (mut f, p) = points(&[(0.0, 0.0)]);
	let circle = f
		.add(Def::CircleRadius {
			centre: p[0],
			radius: 1.0,
		})
		.unwrap();
	let on = f.add(Def::PointOn { on: circle, t: 0.0 }).unwrap();
	let mut last = on;
	for _ in 0..2000 {
		let s = f.add(Def::Segment(last, p[0])).unwrap();
		last = f.add(Def::Midpoint(s)).unwrap();
	}
	for _ in 0..2000 {
		f.add(Def::Locus {
			driver: on,
			traced: last,
		})
		.unwrap();
	}
	let start = nspire_test::CpuInstant::now();
	let s = f.shapes();
	assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
	assert!(s.last().unwrap().is_none() && s[s.len() - 2000].is_some());
}

/// A directed angle's mark turns counter-clockwise from the first arm: TI's 281.31° and 78.69° of run 5.
#[test]
fn directed_angle_marks_turn_counter_clockwise() {
	let (a, v, c) = (Pt::new(46.44, 56.5), Pt::new(36.78, 56.5), Pt::new(38.39, 48.45));
	let sweep = |a, c| match crate::dir_angle_mark(a, v, c) {
		Some(Shape::Arc { sweep, radius, .. }) => {
			assert_eq!(radius, 2.67, "as large as in TI's pictures, whatever the arms");
			sweep.to_degrees()
		}
		s => panic!("{s:?}"),
	};
	assert!((sweep(a, c) - 281.3099).abs() < 1e-3, "{}", sweep(a, c));
	assert!((sweep(c, a) - 78.6901).abs() < 1e-3, "{}", sweep(c, a));
	assert!(crate::dir_angle_mark(v, v, c).is_none());
}

/// An angle's mark lies inside the angle whichever arm is given first, and starts on the first arm.
#[test]
fn angle_marks_lie_inside_their_angle() {
	let (a, v, c) = (Pt::new(3.0, 0.0), Pt::new(1.0, 1.0), Pt::new(1.0, 4.0));
	for (from, to) in [(a, c), (c, a)] {
		let mark = crate::angle_mark(from, v, to).unwrap();
		let start = mark.at(0.0).unwrap();
		assert!(((start - v).unit().unwrap() - (from - v).unit().unwrap()).len() < 1e-12);
		let mid = mark.at(0.5).unwrap() - v;
		let bisector = ((a - v).unit().unwrap() + (c - v).unit().unwrap()).unit().unwrap();
		assert!((mid.unit().unwrap() - bisector).len() < 1e-12, "{mid:?}");
		assert!((mid.len() - crate::ANGLE_MARK).abs() < 1e-12);
	}
	assert!(crate::angle_mark(v, v, c).is_none());
}

/// A figure that reaches its free points along 2^40 paths: each object is walked once.
#[test]
fn free_points_of_a_deep_figure_come_quickly() {
	let (mut f, p) = points(&[(0.0, 0.0), (4.0, 0.0)]);
	let mut s = f.add(Def::Segment(p[0], p[1])).unwrap();
	for _ in 0..40 {
		let a = f.add(Def::PointOn { on: s, t: 0.25 }).unwrap();
		let b = f.add(Def::PointOn { on: s, t: 0.75 }).unwrap();
		s = f.add(Def::Segment(a, b)).unwrap();
	}
	assert_eq!(f.free_points(s), vec![p[0], p[1]]);
}

#[test]
fn free_points_move_and_children_follow() {
	let (mut f, p) = points(&[(0.0, 0.0), (4.0, 0.0)]);
	let s = f.add(Def::Segment(p[0], p[1])).unwrap();
	assert!(f.move_point(p[1], Pt::new(4.0, 3.0)));
	assert_eq!(
		f.shapes()[s],
		Some(Shape::Segment(Pt::new(0.0, 0.0), Pt::new(4.0, 3.0)))
	);
	assert!(!f.move_point(s, Pt::new(1.0, 1.0)), "a segment is not a point");
	assert_eq!(f.free_points(s), vec![p[0], p[1]]);
}

#[test]
fn point_on_each_kind_of_object() {
	let (mut f, p) = points(&[(0.0, 0.0), (4.0, 0.0), (0.0, 3.0)]);
	let line = f.add(Def::Line(p[0], p[1])).unwrap();
	let seg = f.add(Def::Segment(p[0], p[1])).unwrap();
	let circle = f
		.add(Def::Circle {
			centre: p[0],
			through: p[1],
		})
		.unwrap();
	let tri = f.add(Def::Triangle(p[0], p[1], p[2])).unwrap();
	// TI's pton_l: the way from the line's first point to the second, one and a half times.
	let on_line = f.add(Def::PointOn { on: line, t: 1.5 }).unwrap();
	let on_seg = f.add(Def::PointOn { on: seg, t: 0.25 }).unwrap();
	let on_circle = f
		.add(Def::PointOn {
			on: circle,
			t: std::f64::consts::FRAC_PI_2,
		})
		.unwrap();
	// The first side is 4 long: three quarters of it.
	let on_tri = f.add(Def::PointOn { on: tri, t: 0.75 }).unwrap();
	assert!(close(pt(&f, on_line), Pt::new(6.0, 0.0)));
	assert!(close(pt(&f, on_seg), Pt::new(1.0, 0.0)));
	assert!(close(pt(&f, on_circle), Pt::new(0.0, 4.0)));
	assert!(close(pt(&f, on_tri), Pt::new(3.0, 0.0)));
	// The parent moves: the point keeps its position on it.
	f.move_point(p[1], Pt::new(8.0, 0.0));
	assert!(close(pt(&f, on_line), Pt::new(12.0, 0.0)));
	assert!(close(pt(&f, on_seg), Pt::new(2.0, 0.0)));
	assert!(close(pt(&f, on_circle), Pt::new(0.0, 8.0)));
	// Dragged, it stays on its object.
	assert!(f.move_point(on_circle, Pt::new(10.0, 10.0)));
	let q = pt(&f, on_circle);
	assert!((q.len() - 8.0).abs() < 1e-9 && (q.x - q.y).abs() < 1e-9);
	assert!(f.move_point(on_seg, Pt::new(20.0, 5.0)));
	assert!(close(pt(&f, on_seg), Pt::new(8.0, 0.0)), "clamped to the end");
}

#[test]
fn point_on_an_arc_and_a_ray() {
	let (mut f, p) = points(&[(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, 0.0)]);
	let arc = f.add(Def::Arc(p[0], p[1], p[2])).unwrap();
	let ray = f.add(Def::Ray(p[3], p[0])).unwrap();
	let half = f.add(Def::PointOn { on: arc, t: 0.5 }).unwrap();
	let back = f.add(Def::PointOn { on: ray, t: -2.0 }).unwrap();
	assert!(close(pt(&f, half), Pt::new(0.0, 1.0)));
	assert!(
		close(pt(&f, back), Pt::new(0.0, 0.0)),
		"a ray has no part behind its start"
	);
	assert!(f.move_point(half, Pt::new(0.0, -5.0)), "below: the nearer end");
	let q = pt(&f, half);
	assert!(close(q, Pt::new(1.0, 0.0)) || close(q, Pt::new(-1.0, 0.0)));
}

#[test]
fn intersections() {
	let (mut f, p) = points(&[(-5.0, 0.0), (5.0, 0.0), (0.0, -5.0), (0.0, 5.0), (0.0, 0.0), (3.0, 0.0)]);
	let h = f.add(Def::Line(p[0], p[1])).unwrap();
	let v = f.add(Def::Segment(p[2], p[3])).unwrap();
	let c = f
		.add(Def::Circle {
			centre: p[4],
			through: p[5],
		})
		.unwrap();
	let c2 = f
		.add(Def::CircleRadius {
			centre: p[5],
			radius: 3.0,
		})
		.unwrap();
	let x = f.add(Def::Intersection { a: h, b: v, index: 0 }).unwrap();
	let lc0 = f.add(Def::Intersection { a: h, b: c, index: 0 }).unwrap();
	let lc1 = f.add(Def::Intersection { a: h, b: c, index: 1 }).unwrap();
	let cc0 = f.add(Def::Intersection { a: c, b: c2, index: 0 }).unwrap();
	let cc1 = f.add(Def::Intersection { a: c, b: c2, index: 1 }).unwrap();
	assert!(close(pt(&f, x), Pt::new(0.0, 0.0)));
	assert!(close(pt(&f, lc0), Pt::new(-3.0, 0.0)), "along the line first");
	assert!(close(pt(&f, lc1), Pt::new(3.0, 0.0)));
	let y = 27f64.sqrt() / 2.0;
	assert!(close(pt(&f, cc0), Pt::new(1.5, y)), "left of centre to centre first");
	assert!(close(pt(&f, cc1), Pt::new(1.5, -y)));
	// The segment is lifted off the line: the crossing is undefined, not moved.
	f.move_point(p[2], Pt::new(0.0, 1.0));
	assert_eq!(f.shapes()[x], None);
	f.move_point(p[2], Pt::new(0.0, -1.0));
	assert!(close(pt(&f, x), Pt::new(0.0, 0.0)));
}

#[test]
fn intersection_with_a_polygon_and_parallel_lines() {
	let (mut f, p) = points(&[
		(0.0, 0.0),
		(4.0, 0.0),
		(4.0, 4.0),
		(-1.0, 2.0),
		(6.0, 2.0),
		(0.0, 1.0),
		(4.0, 1.0),
	]);
	let tri = f.add(Def::Triangle(p[0], p[1], p[2])).unwrap();
	let l = f.add(Def::Line(p[3], p[4])).unwrap();
	let par = f.add(Def::Line(p[5], p[6])).unwrap();
	let a = f.add(Def::Intersection { a: l, b: tri, index: 0 }).unwrap();
	let b = f.add(Def::Intersection { a: l, b: tri, index: 1 }).unwrap();
	let none = f.add(Def::Intersection { a: l, b: par, index: 0 }).unwrap();
	assert!(close(pt(&f, a), Pt::new(2.0, 2.0)));
	assert!(close(pt(&f, b), Pt::new(4.0, 2.0)));
	assert_eq!(f.shapes()[none], None);
}

#[test]
fn lines_segments_rays_vectors() {
	let (mut f, p) = points(&[(1.0, 1.0), (3.0, 2.0)]);
	let defs = [
		Def::Line(p[0], p[1]),
		Def::Segment(p[0], p[1]),
		Def::Ray(p[0], p[1]),
		Def::Vector(p[0], p[1]),
	];
	let ids: Vec<Id> = defs.into_iter().map(|d| f.add(d).unwrap()).collect();
	let (a, b) = (Pt::new(1.0, 1.0), Pt::new(3.0, 2.0));
	let s = f.shapes();
	assert_eq!(s[ids[0]], Some(Shape::Line(a, b)));
	assert_eq!(s[ids[1]], Some(Shape::Segment(a, b)));
	assert_eq!(s[ids[2]], Some(Shape::Ray(a, b)));
	assert_eq!(s[ids[3]], Some(Shape::Vector(a, b)));
	// A line through one point twice is undefined.
	f.move_point(p[1], a);
	assert_eq!(f.shapes()[ids[0]], None);
	assert_eq!(f.add(Def::Segment(p[0], p[0])), Err(Error::Degenerate));
}

#[test]
fn tangent_is_perpendicular_to_the_radius() {
	let (mut f, p) = points(&[(0.0, 0.0), (5.0, 0.0)]);
	let c = f
		.add(Def::Circle {
			centre: p[0],
			through: p[1],
		})
		.unwrap();
	let on = f.add(Def::PointOn { on: c, t: 0.6 }).unwrap();
	let t = f.add(Def::Tangent { to: c, at: on }).unwrap();
	let Some(Shape::Line(a, b)) = f.shapes()[t].clone() else {
		panic!()
	};
	let q = pt(&f, on);
	assert!(close(a, q));
	assert!((b - a).dot(q).abs() < 1e-9);
	assert_eq!(f.add(Def::Tangent { to: p[1], at: on }), Err(Error::WrongKind(p[1])));
}

#[test]
fn circles_and_arcs() {
	let (mut f, p) = points(&[(1.0, 1.0), (4.0, 5.0), (2.0, 0.0), (0.0, 2.0), (-2.0, 0.0)]);
	let c = f
		.add(Def::Circle {
			centre: p[0],
			through: p[1],
		})
		.unwrap();
	let r = f
		.add(Def::CircleRadius {
			centre: p[0],
			radius: 2.5,
		})
		.unwrap();
	let arc = f.add(Def::Arc(p[2], p[3], p[4])).unwrap();
	let cw = f.add(Def::Arc(p[4], p[3], p[2])).unwrap();
	let s = f.shapes();
	assert_eq!(
		s[c],
		Some(Shape::Circle {
			centre: Pt::new(1.0, 1.0),
			radius: 5.0
		})
	);
	assert_eq!(
		s[r],
		Some(Shape::Circle {
			centre: Pt::new(1.0, 1.0),
			radius: 2.5
		})
	);
	let Some(Shape::Arc {
		centre,
		radius,
		start,
		sweep,
	}) = s[arc]
	else {
		panic!()
	};
	assert!(close(centre, Pt::new(0.0, 0.0)) && (radius - 2.0).abs() < 1e-9);
	assert!(
		start.abs() < 1e-9 && (sweep - std::f64::consts::PI).abs() < 1e-9,
		"over the top"
	);
	let Some(Shape::Arc { sweep, .. }) = s[cw] else {
		panic!()
	};
	assert!(
		(sweep + std::f64::consts::PI).abs() < 1e-9,
		"clockwise, still over the top"
	);
	// Three points on a line make no arc.
	f.move_point(p[3], Pt::new(0.0, 0.0));
	assert_eq!(f.shapes()[arc], None);
}

#[test]
fn polygons() {
	let (mut f, p) = points(&[(0.0, 0.0), (4.0, 0.0), (1.0, 3.0), (2.0, 5.0)]);
	let tri = f.add(Def::Triangle(p[0], p[1], p[2])).unwrap();
	let rect = f.add(Def::Rectangle(p[0], p[1], p[2])).unwrap();
	let poly = f.add(Def::Polygon(vec![p[0], p[1], p[3], p[2]])).unwrap();
	let hex = f
		.add(Def::RegularPolygon {
			centre: p[0],
			vertex: p[1],
			sides: 6,
			step: 1,
		})
		.unwrap();
	// TI's {15/2} star: corner 1 is two fifteenths of a turn clockwise from corner 0.
	let star = f
		.add(Def::RegularPolygon {
			centre: p[0],
			vertex: p[1],
			sides: 15,
			step: 2,
		})
		.unwrap();
	let s = f.shapes();
	assert_eq!(
		s[tri],
		Some(Shape::Polygon(vec![
			Pt::new(0.0, 0.0),
			Pt::new(4.0, 0.0),
			Pt::new(1.0, 3.0)
		]))
	);
	let Some(Shape::Polygon(r)) = &s[rect] else { panic!() };
	let want = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)];
	assert!(r.iter().zip(want).all(|(a, (x, y))| close(*a, Pt::new(x, y))));
	assert!(matches!(&s[poly], Some(Shape::Polygon(v)) if v.len() == 4));
	let Some(Shape::Polygon(h)) = &s[hex] else { panic!() };
	assert_eq!(h.len(), 6);
	assert!(h.iter().all(|v| (v.len() - 4.0).abs() < 1e-9));
	assert!(close(h[1], Pt::new(2.0, -(12f64.sqrt()))));
	let Some(Shape::Polygon(st)) = &s[star] else { panic!() };
	let a = -std::f64::consts::TAU * 2.0 / 15.0;
	assert!(st.len() == 15 && close(st[1], Pt::new(4.0 * a.cos(), 4.0 * a.sin())));
	assert!(s[tri].as_ref().unwrap().contains(Pt::new(1.0, 1.0)));
	assert!(!s[tri].as_ref().unwrap().contains(Pt::new(3.9, 2.0)));
	assert_eq!(f.add(Def::Polygon(vec![p[0], p[1]])), Err(Error::Degenerate));
	assert_eq!(
		f.add(Def::RegularPolygon {
			centre: p[0],
			vertex: p[1],
			sides: 2,
			step: 1,
		}),
		Err(Error::Degenerate)
	);
	assert_eq!(
		f.add(Def::RegularPolygon {
			centre: p[0],
			vertex: p[1],
			sides: 5,
			step: 5,
		}),
		Err(Error::Degenerate)
	);
}

#[test]
fn dependents_and_removal() {
	let (mut f, p) = points(&[(0.0, 0.0), (4.0, 0.0), (9.0, 9.0)]);
	let s = f.add(Def::Segment(p[0], p[1])).unwrap();
	let on = f.add(Def::PointOn { on: s, t: 0.5 }).unwrap();
	let c = f
		.add(Def::Circle {
			centre: on,
			through: p[2],
		})
		.unwrap();
	assert_eq!(f.dependents(p[0]), vec![s, on, c]);
	assert_eq!(f.dependents(p[2]), vec![c]);
	assert_eq!(f.free_points(c), vec![p[0], p[1], p[2]]);
	assert_eq!(f.remove(s), vec![s, on, c]);
	assert_eq!(f.shapes()[c], None);
	assert!(f.get(p[1]).is_some());
	assert_eq!(f.add(Def::Segment(p[0], s)), Err(Error::NoObject(s)));
	assert_eq!(f.add(Def::Segment(p[0], 99)), Err(Error::NoObject(99)));
}

#[test]
fn distances_for_hit_testing() {
	let seg = Shape::Segment(Pt::new(0.0, 0.0), Pt::new(4.0, 0.0));
	assert!((seg.distance(Pt::new(2.0, 1.0)) - 1.0).abs() < 1e-12);
	assert!((seg.distance(Pt::new(7.0, 4.0)) - 5.0).abs() < 1e-12);
	let c = Shape::Circle {
		centre: Pt::new(0.0, 0.0),
		radius: 2.0,
	};
	assert!((c.distance(Pt::new(0.0, 5.0)) - 3.0).abs() < 1e-12);
	assert!(c.contains(Pt::new(1.0, 1.0)));
}

#[test]
fn lines_and_rays_with_a_fixed_direction_follow_their_point() {
	let (mut f, p) = points(&[(1.0, 2.0)]);
	let line = f
		.add(Def::LineDir {
			point: p[0],
			dir: Pt::new(3.0, 0.0),
		})
		.expect("line");
	let ray = f
		.add(Def::RayDir {
			point: p[0],
			dir: Pt::new(0.0, -2.0),
		})
		.expect("ray");
	assert_eq!(
		f.add(Def::LineDir {
			point: p[0],
			dir: Pt::new(0.0, 0.0)
		}),
		Err(Error::Degenerate)
	);
	assert!(f.move_point(p[0], Pt::new(2.0, 2.0)));
	let s = f.shapes();
	assert_eq!(s[line], Some(Shape::Line(Pt::new(2.0, 2.0), Pt::new(3.0, 2.0))));
	assert_eq!(s[ray], Some(Shape::Ray(Pt::new(2.0, 2.0), Pt::new(2.0, 1.0))));
}

/// The driving point can be on every object with an end or a way round, and an object leaves its copies.
#[test]
fn loci_run_along_arcs_vectors_and_corners_and_copy_objects() {
	let (mut f, p) = points(&[(0.0, 0.0), (6.0, 0.0), (0.0, 6.0), (10.0, 10.0)]);
	let vector = f.add(Def::Vector(p[0], p[1])).unwrap();
	let arc = f.add(Def::Arc(p[0], p[1], p[2])).unwrap();
	let triangle = f.add(Def::Triangle(p[0], p[1], p[2])).unwrap();
	let half = |q: Pt| (q + Pt::new(10.0, 10.0)) * 0.5;
	let n = crate::LOCUS_POINTS;
	for (on, places, has) in [
		(vector, 2 * n - 2, vec![Pt::new(0.0, 0.0), Pt::new(6.0, 0.0)]),
		(arc, 2 * n - 2, vec![Pt::new(0.0, 0.0), Pt::new(0.0, 6.0)]),
		(
			triangle,
			42,
			vec![Pt::new(0.0, 0.0), Pt::new(6.0, 0.0), Pt::new(0.0, 6.0)],
		),
	] {
		let driver = f.add(Def::PointOn { on, t: 0.3 }).unwrap();
		let seg = f.add(Def::Segment(driver, p[3])).unwrap();
		let mid = f.add(Def::Midpoint(seg)).unwrap();
		let path = f.add(Def::Locus { driver, traced: mid }).unwrap();
		let copies = f.add(Def::Locus { driver, traced: seg }).unwrap();
		let s = f.shapes();
		let (Some(Shape::Polygon(path)), Some(Shape::Curve(copies))) = (&s[path], &s[copies]) else {
			panic!("{:?}, {:?}", s[path], s[copies])
		};
		assert_eq!(path.len(), places);
		assert!(
			has.iter().all(|&q| path.iter().any(|w| close(*w, half(q)))),
			"{on}: {path:?}"
		);
		assert!((n..n + 3).contains(&copies.len()), "{}", copies.len());
		assert!(copies.iter().all(|c| c.len() == 2 && close(c[1], Pt::new(10.0, 10.0))));
	}
}

/// On a circle a length runs counter-clockwise from the point where it starts, and follows it.
/// A length along a triangle goes round its corners in their order (TI 6.3's places), and a negative one back.
#[test]
fn a_length_goes_along_a_triangle_from_a_point_on_it() {
	let mut f = Figure::new();
	let [a, b, c] = [(53.0, 56.0), (59.0, 56.0), (56.0, 59.0)].map(|(x, y)| f.add(Def::Point(Pt::new(x, y))).unwrap());
	let on = f.add(Def::Triangle(a, b, c)).unwrap();
	let from = f
		.add(Def::PointOn {
			on,
			t: 0.845_990_566_037_7,
		})
		.unwrap();
	let mut go = |d: f64| {
		let from = Some(from);
		let by = Distance::Fixed(d);
		let i = f.add(Def::Transfer { on, from, by }).unwrap();
		pt(&f, i)
	};
	let [ahead, back] = [go(2.0), go(-6.0)];
	assert!(
		ahead.dist(Pt::new(58.239_193_128_355_4, 56.760_806_871_644_6)) < 1e-9,
		"{ahead:?}"
	);
	let left = 6.0 - 6.0 * 0.845_990_566_037_7;
	let want = Pt::new(53.0, 56.0) + Pt::new(3.0, 3.0) * (left / 18f64.sqrt());
	assert!(back.dist(want) < 1e-9, "{back:?}");
}

/// The point as far from a focus as from the driver on the directrix draws the parabola.
#[test]
fn a_locus_over_a_line_draws_a_parabola() {
	let mut f = Figure::new();
	let [a, b, focus] = [(0.0, 0.0), (3.0, 0.0), (0.0, 2.0)].map(|(x, y)| f.add(Def::Point(Pt::new(x, y))).unwrap());
	for (path, lowest) in [(Def::Line(a, b), -50.0), (Def::Ray(a, b), 0.0)] {
		let line = f.add(path).unwrap();
		let driver = f.add(Def::PointOn { on: line, t: 0.5 }).unwrap();
		let up = f
			.add(Def::Perpendicular {
				to: line,
				through: driver,
			})
			.unwrap();
		let half = f.add(Def::PerpBisectorOf(driver, focus)).unwrap();
		let p = f
			.add(Def::Intersection {
				a: up,
				b: half,
				index: 0,
			})
			.unwrap();
		let locus = f.add(Def::Locus { driver, traced: p }).unwrap();
		let shapes = f.shapes();
		let Some(Shape::Polygon(v)) = &shapes[locus] else {
			panic!("{:?}", shapes[locus])
		};
		assert!(v.iter().all(|q| (q.y - (q.x * q.x / 4.0 + 1.0)).abs() < 1e-6 * q.y));
		assert!(v.iter().any(|q| q.x > 50.0) && v.iter().map(|q| q.x).fold(0.0, f64::min) <= lowest);
		assert!(v.iter().filter(|q| q.x.abs() < 10.0).count() >= 20);
	}
}

#[test]
fn a_transferred_length_follows_its_circle() {
	let (mut f, p) = points(&[(1.0, 1.0), (3.0, 1.0)]);
	let circle = f
		.add(Def::Circle {
			centre: p[0],
			through: p[1],
		})
		.unwrap();
	let from = f
		.add(Def::PointOn {
			on: circle,
			t: TAU / 4.0,
		})
		.unwrap();
	let by = Distance::Fixed(TAU / 2.0);
	let t = f
		.add(Def::Transfer {
			on: circle,
			from: Some(from),
			by: by.clone(),
		})
		.unwrap();
	assert!(close(pt(&f, t), Pt::new(-1.0, 1.0)));
	assert!(f.move_point(from, Pt::new(5.0, 1.0)));
	assert!(close(pt(&f, t), Pt::new(1.0, 3.0)));
	assert_eq!(
		f.add(Def::Transfer {
			on: circle,
			from: None,
			by
		}),
		Err(Error::WrongKind(circle))
	);
}

#[test]
fn a_transferred_length_follows_its_segment_along_the_ray() {
	let (mut f, p) = points(&[(0.0, 0.0), (3.0, 4.0), (10.0, 0.0), (11.0, 0.0)]);
	let seg = f.add(Def::Segment(p[0], p[1])).expect("segment");
	let ray = f.add(Def::Ray(p[2], p[3])).expect("ray");
	let t = f
		.add(Def::Transfer {
			on: ray,
			from: None,
			by: Distance::Length(vec![seg], 1.0),
		})
		.expect("transfer");
	assert!(close(pt(&f, t), Pt::new(15.0, 0.0)));
	f.move_point(p[1], Pt::new(0.0, 2.0));
	assert!(close(pt(&f, t), Pt::new(12.0, 0.0)));
	let fixed = f
		.add(Def::Transfer {
			on: ray,
			from: None,
			by: Distance::Fixed(-1.0),
		})
		.expect("a fixed distance");
	assert!(close(pt(&f, fixed), Pt::new(9.0, 0.0)));
	assert_eq!(
		f.add(Def::Transfer {
			on: seg,
			from: None,
			by: Distance::Fixed(f64::NAN)
		}),
		Err(Error::Degenerate)
	);
	assert_eq!(
		f.add(Def::Transfer {
			on: p[0],
			from: None,
			by: Distance::Fixed(1.0)
		}),
		Err(Error::WrongKind(p[0]))
	);
	let circle = f
		.add(Def::Circle {
			centre: p[0],
			through: p[1],
		})
		.expect("circle");
	assert!(
		length(&[f.shapes()[circle].as_ref().expect("drawn")])
			.is_some_and(|l| (l - 4.0 * std::f64::consts::PI).abs() < 1e-9)
	);
}

/// Regular Polygon's sides as TI 6.3 showed them for each pointer turn (runs 5 and 7; the turns as the shots were
/// taken, clockwise positive).
#[test]
fn regular_sides_follow_ti_s_turns() {
	let seen = [
		(31.0, (12, 1)),
		(59.0, (6, 1)),
		(90.0, (4, 1)),
		(127.0, (3, 1)),
		(180.0, (3, 1)),
		(40.0, (9, 1)),
		(20.08, (16, 1)),
		(-30.17, (15, 2)),
		(-60.11, (13, 2)),
		(-90.0, (15, 4)),
		(-105.0, (7, 2)),
		(-119.9, (16, 5)),
		(-135.0, (8, 3)),
		(-150.11, (12, 5)),
		(-169.7, (15, 7)),
		(-21.8, (15, 2)),
		// Run 5 showed 14 corners; its denominator was cut off by the page edge.
		(-126.9, (14, 5)),
	];
	for (turn, want) in seen {
		assert_eq!(crate::regular_sides(turn), Some(want), "{turn}°");
	}
	for turn in [10.0, -10.0, 0.0, f64::NAN] {
		assert_eq!(crate::regular_sides(turn), None, "{turn}°");
	}
}

#[test]
fn parabolas_are_as_far_from_the_focus_as_from_the_directrix() {
	let (mut f, p) = points(&[(0.0, 1.0), (0.0, 0.0), (-5.0, -1.0), (5.0, -1.0)]);
	let by_vertex = f.add(Def::Parabola(p[0], p[1])).unwrap();
	let d = f.add(Def::Line(p[2], p[3])).unwrap();
	let by_line = f.add(Def::ParabolaLine { focus: p[0], line: d }).unwrap();
	let sh = f.shapes();
	for id in [by_vertex, by_line] {
		let Some(Shape::Polygon(v)) = &sh[id] else {
			panic!("{:?}", sh[id]);
		};
		// There and back: the far end once, the start once.
		assert_eq!(v.len(), 2 * PARABOLA_POINTS - 2);
		assert!(v.iter().any(|q| close(*q, Pt::new(0.0, 0.0))));
		for q in v {
			assert!((q.dist(Pt::new(0.0, 1.0)) - (q.y + 1.0)).abs() < 1e-6, "{q:?}");
		}
	}
	// The focus on the directrix: nothing drawn. A focus far off: a finite path.
	assert!(f.move_point(p[0], Pt::new(1.0, -1.0)));
	assert_eq!(f.shapes()[by_line], None);
	assert!(f.move_point(p[0], Pt::new(f64::MAX, 0.0)));
	assert!(matches!(&f.shapes()[by_vertex], Some(Shape::Polygon(v)) if v.iter().all(|q| q.is_finite())));
	assert_eq!(f.add(Def::Parabola(p[1], p[1])), Err(Error::Degenerate));
	assert_eq!(
		f.add(Def::ParabolaLine {
			focus: p[1],
			line: p[2]
		}),
		Err(Error::WrongKind(p[2]))
	);
}

#[test]
fn ellipse_keeps_the_sum_of_its_focal_distances_and_follows_its_points() {
	let (mut f, p) = points(&[(-3.0, 0.0), (3.0, 0.0), (0.0, 4.0)]);
	let e = f.add(Def::Ellipse(p[0], p[1], p[2])).unwrap();
	let corners = |f: &Figure| match &f.shapes()[e] {
		Some(Shape::Polygon(v)) => v.clone(),
		s => panic!("{s:?}"),
	};
	let v = corners(&f);
	assert_eq!(v.len(), ELLIPSE_POINTS);
	// Through (0, 4): every corner is 10 from the foci together; corner 0 is the vertex (5, 0).
	assert!(close(v[0], Pt::new(5.0, 0.0)), "{:?}", v[0]);
	for q in &v {
		assert!((q.dist(Pt::new(-3.0, 0.0)) + q.dist(Pt::new(3.0, 0.0)) - 10.0).abs() < 1e-9);
	}
	assert!(v.iter().any(|q| close(*q, Pt::new(0.0, 4.0))));
	assert!(f.move_point(p[1], Pt::new(-3.0, 6.0)));
	let v = corners(&f);
	// Foci (−3, 0) and (−3, 6), 5 and √13 from (0, 4): the vertex is a = (5 + √13) / 2 above the centre (−3, 3).
	assert!(
		close(v[0], Pt::new(-3.0, 3.0 + (5.0 + 13f64.sqrt()) / 2.0)),
		"{:?}",
		v[0]
	);
	// The third point on the line between the foci: no ellipse; the foci on one place: refused.
	assert!(f.move_point(p[2], Pt::new(-3.0, 2.0)));
	assert_eq!(f.shapes()[e], None);
	assert_eq!(f.add(Def::Ellipse(p[0], p[0], p[2])), Err(Error::Degenerate));
	assert!(f.move_point(p[2], Pt::new(f64::MAX, 1.0)));
	assert_eq!(f.shapes()[e], None);
}

/// A hyperbola keeps the difference of its focal distances on both branches, as corners and as drawn pieces; a click
/// on its curve finds it however far out; a point as far from both foci or on their line outside them makes none.
#[test]
fn hyperbola_keeps_the_difference_of_its_focal_distances_on_both_branches() {
	let (mut f, p) = points(&[(-3.0, 0.0), (3.0, 0.0), (2.0, 0.0)]);
	let h = f.add(Def::Hyperbola(p[0], p[1], p[2])).unwrap();
	let (g, k) = (Pt::new(-3.0, 0.0), Pt::new(3.0, 0.0));
	let s = f.shapes();
	let Some(Shape::Curve(branches)) = &s[h] else {
		panic!("{:?}", s[h])
	};
	assert_eq!(branches.len(), 2);
	for (b, side) in branches.iter().zip([1.0, -1.0]) {
		assert_eq!(b.len(), HYPERBOLA_POINTS);
		for q in b {
			assert!((q.dist(g) - q.dist(k) - 4.0 * side).abs() < 1e-9, "{q:?}");
			assert!(q.y.abs() <= 100.0 + 1e-9);
		}
		assert!(b.iter().any(|q| close(*q, Pt::new(2.0 * side, 0.0))));
	}
	// The branches are not joined: the middle between the vertices is off the curve.
	assert!(s[h].as_ref().unwrap().distance(Pt::new(0.0, 0.0)) > 1.9);
	let Some(c @ Conic::Hyperbola { centre, u, v }) = f.conic(h, &s) else {
		panic!("{:?}", f.conic(h, &s))
	};
	for piece in hyperbola_pieces(centre, u, v, 500.0) {
		assert!(piece.iter().any(|q| q.dist(centre) >= 500.0));
		for q in piece {
			let d = q.dist(g) - q.dist(k);
			assert!((d.abs() - 4.0).abs() < 1e-6, "{q:?}");
		}
	}
	// x²/4 − y²/5 = 1 at y = 1000.
	let far = Pt::new((4.0 + 4.0 * 1e6 / 5.0f64).sqrt(), 1000.0);
	assert!(c.distance(far) < 1e-3 && c.distance(Pt::new(0.0, 0.0)) > 1.9);
	assert!(f.move_point(p[2], Pt::new(0.0, 7.0)));
	assert_eq!(f.shapes()[h], None);
	assert!(f.move_point(p[2], Pt::new(5.0, 0.0)));
	assert_eq!(f.shapes()[h], None);
	assert_eq!(f.add(Def::Hyperbola(p[0], p[0], p[2])), Err(Error::Degenerate));
}

/// Conic by Five Points: five points of an ellipse, a hyperbola (on both branches) or a parabola give that conic
/// back; five on two lines, or four on one line, give none. In a figure the conic follows its points.
#[test]
fn five_points_fix_their_conic() {
	let near = |a: Pt, b: Pt| a.dist(b) < 1e-7;
	let turn = |q: Pt| q.rotate(Pt::new(0.0, 0.0), 0.5) + Pt::new(40.0, 30.0);
	// x²/9 + y²/4 = 1, turned and moved.
	let ellipse = [0.3, 1.4, 2.6, 3.9, 5.0].map(|t: f64| turn(Pt::new(3.0 * t.cos(), 2.0 * t.sin())));
	let Some(Conic::Ellipse { centre, u, v }) = conic_through(ellipse) else {
		panic!("{:?}", conic_through(ellipse))
	};
	let mut axes = [u.len(), v.len()];
	axes.sort_by(f64::total_cmp);
	assert!(near(centre, Pt::new(40.0, 30.0)), "{centre:?}");
	assert!((axes[0] - 2.0).abs() < 1e-7 && (axes[1] - 3.0).abs() < 1e-7, "{axes:?}");
	// x² − y²/4 = 1.
	let hyperbola = [(1.0, 0.3), (1.0, -0.8), (1.0, 1.5), (-1.0, 0.5), (-1.0, -1.2)]
		.map(|(side, s): (f64, f64)| turn(Pt::new(side * s.cosh(), 2.0 * s.sinh())));
	let Some(Conic::Hyperbola { centre, u, v }) = conic_through(hyperbola) else {
		panic!("{:?}", conic_through(hyperbola))
	};
	assert!(near(centre, Pt::new(40.0, 30.0)), "{centre:?}");
	assert!(
		(u.len() - 1.0).abs() < 1e-7 && (v.len() - 2.0).abs() < 1e-7,
		"{u:?} {v:?}"
	);
	// y = x²/4: focus (0, 1), vertex (0, 0).
	let parabola = [-4.0, -1.0, 0.5, 2.0, 3.0].map(|x: f64| Pt::new(x, x * x / 4.0));
	let Some(Conic::Parabola { focus, vertex }) = conic_through(parabola) else {
		panic!("{:?}", conic_through(parabola))
	};
	assert!(
		near(focus, Pt::new(0.0, 1.0)) && near(vertex, Pt::new(0.0, 0.0)),
		"{focus:?} {vertex:?}"
	);
	let lines = [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (1.0, -1.0), (2.0, -2.0)].map(|(x, y)| Pt::new(x, y));
	assert_eq!(conic_through(lines), None);
	let four = [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0), (1.0, 5.0)].map(|(x, y)| Pt::new(x, y));
	assert_eq!(conic_through(four), None);
	let (mut f, p) = points(&ellipse.map(|q| (q.x, q.y)));
	let c = f.add(Def::Conic5([p[0], p[1], p[2], p[3], p[4]])).unwrap();
	let s = f.shapes();
	assert!(matches!(s[c], Some(Shape::Polygon(_))));
	assert!(
		ellipse
			.iter()
			.all(|q| f.conic(c, &s).is_some_and(|k| k.distance(*q) < 1e-4))
	);
	assert!(f.move_point(p[4], hyperbola[4]));
	assert!(f.move_point(p[3], hyperbola[3]));
	assert!(f.move_point(p[2], hyperbola[2]));
	assert!(f.move_point(p[1], hyperbola[1]));
	assert!(f.move_point(p[0], hyperbola[0]));
	assert!(matches!(f.shapes()[c], Some(Shape::Curve(_))));
	assert_eq!(
		f.add(Def::Conic5([p[0], p[0], p[2], p[3], p[4]])),
		Err(Error::Degenerate)
	);
}

/// The drawn curves are the conics themselves: an ellipse's points keep the sum of their focal distances, a
/// parabola piece's points are as far from the focus as from the directrix, and an image maps the curve.
#[test]
fn conics_draw_as_exact_curves() {
	let (mut f, p) = points(&[(-3.0, 1.0), (3.0, 1.0), (0.0, 5.0), (2.0, -1.0)]);
	let e = f.add(Def::Ellipse(p[0], p[1], p[2])).unwrap();
	let par = f.add(Def::Parabola(p[3], p[0])).unwrap();
	let img = f
		.add(Def::Image {
			of: e,
			by: Map::Turn {
				centre: p[3],
				degrees: 30.0,
			},
		})
		.unwrap();
	let s = f.shapes();
	let sum = 10.0;
	for (id, foci) in [
		(e, (pt(&f, p[0]), pt(&f, p[1]))),
		(img, {
			let r = |q: Pt| q.rotate(pt(&f, p[3]), 30f64.to_radians());
			(r(pt(&f, p[0])), r(pt(&f, p[1])))
		}),
	] {
		let Some(Conic::Ellipse { centre, u, v }) = f.conic(id, &s) else {
			panic!("{id}: {:?}", f.conic(id, &s))
		};
		for k in 0..36 {
			let (sn, cs) = (TAU * f64::from(k) / 36.0).sin_cos();
			let q = centre + u * cs + v * sn;
			assert!((q.dist(foci.0) + q.dist(foci.1) - sum).abs() < 1e-9, "{id} {k}");
		}
	}
	let Some(Conic::Parabola { focus, vertex }) = f.conic(par, &s) else {
		panic!()
	};
	assert!(close(focus, pt(&f, p[3])) && close(vertex, pt(&f, p[0])));
	// The directrix crosses the axis at 2·vertex − focus.
	let (axis, foot) = ((focus - vertex).unit().unwrap(), vertex * 2.0 - focus);
	let pieces = parabola_pieces(focus, vertex, Pt::new(-20.0, -20.0), Pt::new(20.0, 20.0));
	assert!(!pieces.is_empty());
	for [a, c, b] in &pieces {
		for k in 0..=20 {
			let t = f64::from(k) / 20.0;
			let q = *a * ((1.0 - t) * (1.0 - t)) + *c * (2.0 * t * (1.0 - t)) + *b * (t * t);
			assert!((q.dist(focus) - (q - foot).dot(axis)).abs() < 1e-9, "{q:?}");
		}
	}
	assert_eq!(f.conic(p[0], &s), None);
}

/// The pieces cover every point of the parabola inside the box, wherever the box is, and stay near it.
#[test]
fn parabola_pieces_reach_the_edges_of_any_box() {
	let cases = [
		(
			Pt::new(0.0, 1.0),
			Pt::new(0.0, 0.0),
			Pt::new(-16.0, -11.0),
			Pt::new(16.0, 11.0),
		),
		(
			Pt::new(0.0, 1.0),
			Pt::new(0.0, 0.0),
			Pt::new(80.0, 1700.0),
			Pt::new(100.0, 2400.0),
		),
		(
			Pt::new(5.0, 3.0),
			Pt::new(5.2, 2.0),
			Pt::new(-60.0, 700.0),
			Pt::new(-20.0, 1000.0),
		),
		(
			Pt::new(1e6, 1e6),
			Pt::new(1e6 + 1e-3, 1e6),
			Pt::new(-10.0, -10.0),
			Pt::new(10.0, 10.0),
		),
		(
			Pt::new(0.0, 1e-6),
			Pt::new(0.0, 0.0),
			Pt::new(-16.0, -11.0),
			Pt::new(16.0, 11.0),
		),
	];
	for (focus, vertex, lo, hi) in cases {
		let pieces = parabola_pieces(focus, vertex, lo, hi);
		let p = focus.dist(vertex);
		let (axis, side) = (
			(focus - vertex).unit().unwrap(),
			(focus - vertex).unit().unwrap().perp(),
		);
		let diag = lo.dist(hi);
		let mid = (lo + hi) * 0.5;
		for q in pieces.iter().flatten() {
			assert!(q.dist(mid) < 4.0 * diag, "{q:?} far from the box {lo:?} {hi:?}");
		}
		// Every point of the curve in the box has its s inside one piece's span.
		let spans: Vec<(f64, f64)> = pieces
			.iter()
			.map(|[a, _, b]| ((*a - vertex).dot(side), (*b - vertex).dot(side)))
			.collect();
		let reach = 4.0 * diag + (focus.dist(mid) + diag) * 4.0;
		for k in -100_000..=100_000 {
			let s = reach * f64::from(k) / 100_000.0;
			let q = vertex + side * s + axis * (s * s / (4.0 * p));
			if (lo.x..=hi.x).contains(&q.x) && (lo.y..=hi.y).contains(&q.y) {
				assert!(
					spans.iter().any(|&(a, b)| (a - 1e-9..=b + 1e-9).contains(&s)),
					"s {s} of {focus:?} {vertex:?} not drawn"
				);
			}
		}
	}
	// None of it in the box, or nothing finite: nothing to draw.
	assert!(
		parabola_pieces(
			Pt::new(0.0, 1.0),
			Pt::new(0.0, 0.0),
			Pt::new(-5.0, -9.0),
			Pt::new(5.0, -1.0)
		)
		.is_empty()
	);
	let nan = Pt::new(f64::NAN, 0.0);
	assert!(parabola_pieces(nan, Pt::new(0.0, 0.0), Pt::new(-5.0, -5.0), Pt::new(5.0, 5.0)).is_empty());
	assert!(parabola_pieces(Pt::new(0.0, 1.0), Pt::new(0.0, 0.0), nan, Pt::new(5.0, 5.0)).is_empty());
	let huge = Pt::new(1e300, 1e300);
	assert!(
		parabola_pieces(huge, Pt::new(0.0, 0.0), Pt::new(-5.0, -5.0), Pt::new(5.0, 5.0))
			.iter()
			.flatten()
			.all(|q| q.is_finite())
	);
}

/// The graph of `f` from `lo` to `hi`, a corner every tenth of a unit.
fn graph(f: impl Fn(f64) -> f64 + Send + Sync + 'static, lo: f64, hi: f64) -> Graph {
	let n = ((hi - lo) * 10.0).round() as usize;
	let corners = (0..=n).map(|k| lo + (hi - lo) * k as f64 / n as f64);
	let pieces = vec![corners.map(|x| Pt::new(x, f(x))).collect()];
	Graph {
		f: std::sync::Arc::new(f),
		pieces,
	}
}

#[test]
fn points_and_tangents_follow_a_graph() {
	let mut f = Figure::new();
	let g = f.add(Def::Graph(graph(|x| x * x / 4.0, -8.0, 8.0))).unwrap();
	let p = f.add(Def::PointOn { on: g, t: 2.0 }).unwrap();
	let t = f.add(Def::Tangent { to: g, at: p }).unwrap();
	let shapes = f.shapes();
	assert_eq!(shapes[p], Some(Shape::Point(Pt::new(2.0, 1.0))));
	let Some(Shape::Line(a, b)) = shapes[t] else { panic!() };
	assert!((b - a).unit().unwrap().dist(Pt::new(1.0, 1.0).unit().unwrap()) < 1e-9);
	// Dragged, the point stays on the graph and the tangent goes with it.
	assert!(f.move_point(p, Pt::new(-4.0, 4.0)));
	let shapes = f.shapes();
	let Some(Shape::Point(q)) = shapes[p] else { panic!() };
	assert!(
		q.dist(Pt::new(-4.0, 4.0)) < 0.01 && (q.y - q.x * q.x / 4.0).abs() < 1e-12,
		"{q:?}"
	);
	// A locus over the graph: the point's mirror image across a segment's middle.
	let o = f.add(Def::Point(Pt::new(0.0, 0.0))).unwrap();
	let s = f.add(Def::Segment(o, p)).unwrap();
	let m = f.add(Def::Midpoint(s)).unwrap();
	let l = f.add(Def::Locus { driver: p, traced: m }).unwrap();
	let Some(Shape::Polygon(v)) = f.shapes()[l].clone() else {
		panic!()
	};
	assert!(v.iter().all(|q| (q.y - q.x * q.x / 2.0).abs() < 1e-9));
	// A tangent needs a round object or a graph.
	assert!(f.add(Def::Tangent { to: s, at: p }).is_err());
}

#[test]
fn graphs_cross_graphs_lines_and_circles() {
	let near = |v: Vec<Pt>, want: &[(f64, f64)]| {
		assert_eq!(v.len(), want.len(), "{v:?}");
		for (p, w) in v.iter().zip(want) {
			assert!(p.dist(Pt::new(w.0, w.1)) < 1e-6, "{p:?} is not {w:?}");
		}
	};
	let any = Shape::Point(Pt::new(0.0, 0.0));
	let parabola = graph(|x| x * x, -3.05, 3.02);
	let line = graph(|x| x + 2.0, -5.0, 5.0);
	near(crossings(&parabola, &any, Some(&line)), &[(-1.0, 1.0), (2.0, 4.0)]);
	let at = |y: f64| Shape::Line(Pt::new(0.0, y), Pt::new(1.0, y));
	near(crossings(&parabola, &at(2.25), None), &[(-1.5, 2.25), (1.5, 2.25)]);
	// Touching, between two corners.
	near(crossings(&parabola, &at(0.0), None), &[(0.0, 0.0)]);
	near(crossings(&parabola, &at(-0.1), None), &[]);
	// A segment ends before the second crossing; a vertical line crosses once.
	near(
		crossings(
			&parabola,
			&Shape::Segment(Pt::new(-2.0, 2.25), Pt::new(0.0, 2.25)),
			None,
		),
		&[(-1.5, 2.25)],
	);
	near(
		crossings(&parabola, &Shape::Line(Pt::new(1.23, 0.0), Pt::new(1.23, 1.0)), None),
		&[(1.23, 1.5129)],
	);
	let circle = Shape::Circle {
		centre: Pt::new(0.0, 1.0),
		radius: 1.0,
	};
	near(
		crossings(&parabola, &circle, None),
		&[(-1.0, 1.0), (0.0, 0.0), (1.0, 1.0)],
	);
	// The sign change at a pole is no crossing.
	near(crossings(&graph(|x| 1.0 / (x - 0.55), -3.0, 3.0), &at(0.0), None), &[]);
	// Through a figure, on either side of the pair.
	let mut f = Figure::new();
	let g = f.add(Def::Graph(parabola)).unwrap();
	let o = f.add(Def::Point(Pt::new(0.0, 1.0))).unwrap();
	let c = f.add(Def::CircleRadius { centre: o, radius: 1.0 }).unwrap();
	let i = f.add(Def::Intersection { a: c, b: g, index: 2 }).unwrap();
	let Some(Shape::Point(p)) = f.shapes()[i] else { panic!() };
	assert!(p.dist(Pt::new(1.0, 1.0)) < 1e-6);
}

#[test]
fn the_crossings_of_a_pair_are_worked_out_once() {
	use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
	let calls = Arc::new(AtomicUsize::new(0));
	let count = calls.clone();
	let mut f = Figure::new();
	let wave = graph(
		move |x| {
			count.fetch_add(1, Relaxed);
			x.sin()
		},
		-25.0,
		25.0,
	);
	let g = f.add(Def::Graph(wave)).unwrap();
	let h = f.add(Def::Graph(graph(|x| x / 100.0, -25.0, 25.0))).unwrap();
	let first = f.add(Def::Intersection { a: g, b: h, index: 0 }).unwrap();
	calls.store(0, Relaxed);
	let Some(Shape::Point(p)) = f.shapes()[first] else {
		panic!()
	};
	let one = calls.swap(0, Relaxed);
	assert!(one > 500, "{one}");
	for index in 1..16 {
		f.add(Def::Intersection { a: g, b: h, index }).unwrap();
	}
	let all = f.shapes();
	assert_eq!(all.iter().skip(first).flatten().count(), 15);
	assert_eq!(calls.swap(0, Relaxed), one, "sixteen points of one pair");
	assert_eq!(all[first], Some(Shape::Point(p)));
	// The figure did not change: nothing is worked out again.
	f.shapes();
	assert_eq!(calls.load(Relaxed), 0);
	let free = f.add(Def::Point(Pt::new(1.0, 1.0))).unwrap();
	f.shapes();
	assert!(f.move_point(free, Pt::new(2.0, 1.0)));
	assert_eq!(f.shapes()[free], Some(Shape::Point(Pt::new(2.0, 1.0))));
}

#[test]
fn many_graphs_cross_in_the_same_points_on_any_number_of_threads() {
	let mut f = Figure::new();
	// No two alike, some costly, some with jumps and poles.
	let mut at = 7_u32;
	let mut next = |n: u32| {
		at = at.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
		f64::from((at >> 8) % n)
	};
	let graphs: Vec<Graph> = (0..14)
		.map(|i| {
			let (a, b, c) = (next(40) / 4.0 + 0.3, next(30) / 10.0, next(20) / 10.0 - 1.0);
			graph(
				move |x| match i % 4 {
					0 => (a * x).sin() * b + c,
					1 => c * x + b / 10.0,
					2 => b / (x - c) + (x * a).cos(),
					_ => (0..40).map(|k| (f64::from(k) * x + a).sin()).sum::<f64>() / 10.0,
				},
				-12.0,
				12.0,
			)
		})
		.collect();
	let ids: Vec<Id> = graphs.iter().map(|g| f.add(Def::Graph(g.clone())).unwrap()).collect();
	let mut want = Vec::new();
	for (i, a) in ids.iter().enumerate() {
		for b in &ids[i + 1..] {
			let met = graph::zeros(&graphs[*a], |x| (graphs[*a].f)(x) - (graphs[*b].f)(x));
			for index in 0..30 {
				f.add(Def::Intersection { a: *a, b: *b, index }).unwrap();
				want.push(met.get(index).copied().map(Shape::Point));
			}
		}
	}
	assert!(want.iter().flatten().count() > 300);
	assert!(f.shapes()[ids.len()..] == want);
}

#[test]
fn spread_work_keeps_its_order_and_its_panics() {
	let items: Vec<u64> = (0..1000).collect();
	let own = std::thread::current().id();
	for most in [0, 1, 2, 7, 5000] {
		assert_eq!(
			spread(&items, most, |i| i * i),
			items.iter().map(|i| i * i).collect::<Vec<_>>()
		);
	}
	assert!(
		spread(&items, 1, |_| std::thread::current().id())
			.iter()
			.all(|t| *t == own)
	);
	let seen: std::collections::HashSet<_> = spread(&items, 5000, |_| std::thread::current().id())
		.into_iter()
		.collect();
	assert!(seen.len() <= processors(), "{} threads", seen.len());
	assert!(std::panic::catch_unwind(|| spread(&items, 8, |i| assert!(*i != 500))).is_err());
}

/// A closed or open path drawn with a hand that shakes by `wobble`.
fn drawn(corners: &[Pt], wobble: f64) -> Vec<Pt> {
	let steps = |w: &[Pt]| {
		(0..12)
			.map(|i| w[0] + (w[1] - w[0]) * (f64::from(i) / 12.0))
			.collect::<Vec<_>>()
	};
	let mut out: Vec<Pt> = corners.windows(2).flat_map(steps).collect();
	out.extend(corners.last());
	let shake = |(i, q): (usize, Pt)| {
		let t = i as f64;
		q + Pt::new((t * 1.7).sin(), (t * 2.3).cos()) * wobble
	};
	out.into_iter().enumerate().map(shake).collect()
}

fn ring(a: f64, b: f64, turn: f64) -> Vec<Pt> {
	let at = |i: i32| {
		let t = f64::from(i) * std::f64::consts::TAU / 24.0;
		Pt::new(a * t.cos(), b * t.sin()).rotate(Pt::new(0.0, 0.0), turn) + Pt::new(5.0, 3.0)
	};
	drawn(&(0..=24).map(at).collect::<Vec<_>>(), 0.05)
}

#[test]
fn strokes_are_read_as_what_they_look_like() {
	let p = |x: f64, y: f64| Pt::new(x, y);
	let line = read_stroke(&drawn(&[p(0.0, 0.0), p(5.0, 2.0)], 0.05));
	assert!(
		matches!(line, Some(Stroke::Line(a, b)) if a.dist(p(0.0, 0.0)) < 0.1 && b.dist(p(5.0, 2.0)) < 0.1),
		"{line:?}"
	);
	let circle = read_stroke(&ring(3.0, 2.8, 0.4));
	assert!(
		matches!(circle, Some(Stroke::Circle { centre, radius }) if centre.dist(p(5.0, 3.0)) < 0.2 && (radius - 2.9).abs() < 0.15),
		"{circle:?}"
	);
	for turn in [0.0, 0.5, 1.6] {
		let e = read_stroke(&ring(6.0, 2.5, turn));
		let along = p(turn.cos(), turn.sin());
		assert!(
			matches!(e, Some(Stroke::Ellipse([c, a, b])) if c.dist(p(5.0, 3.0)) < 0.2
				&& (c.dist(a) - 6.0).abs() < 0.3 && (c.dist(b) - 2.5).abs() < 0.3
				&& (a - c).unit().is_some_and(|u| u.cross(along).abs() < 0.1)),
			"{turn}: {e:?}"
		);
	}
	// Begun in the middle of a side as well as at a corner.
	for corners in [
		vec![p(0.0, 0.0), p(6.0, 0.0), p(2.0, 5.0), p(0.0, 0.0)],
		vec![p(3.0, 0.0), p(6.0, 0.0), p(2.0, 5.0), p(0.0, 0.0), p(3.0, 0.0)],
	] {
		let t = read_stroke(&drawn(&corners, 0.05));
		let Some(Stroke::Triangle(found)) = t else {
			panic!("{t:?}");
		};
		for want in [p(0.0, 0.0), p(6.0, 0.0), p(2.0, 5.0)] {
			assert!(found.iter().any(|q| q.dist(want) < 0.35), "{found:?} without {want:?}");
		}
	}
	let r = read_stroke(&drawn(
		&[p(0.0, 0.0), p(8.0, 0.0), p(8.0, 3.0), p(0.0, 3.0), p(0.0, 0.0)],
		0.05,
	));
	let Some(Stroke::Rectangle(c)) = r else {
		panic!("{r:?}");
	};
	assert!((c[1] - c[0]).dot(c[2] - c[1]).abs() < 1e-9, "a right corner: {c:?}");
	for want in [p(0.0, 0.0), p(8.0, 0.0), p(8.0, 3.0), p(0.0, 3.0)] {
		assert!(c.iter().any(|q| q.dist(want) < 0.35), "{c:?} without {want:?}");
	}
	let s = read_stroke(&drawn(
		&[p(0.0, 0.0), p(4.0, 0.2), p(3.9, 4.0), p(0.0, 4.1), p(0.0, 0.0)],
		0.05,
	));
	assert!(
		matches!(s, Some(Stroke::Square(c, v)) if c.dist(p(2.0, 2.0)) < 0.2 && (c.dist(v) - 8_f64.sqrt()).abs() < 0.3),
		"{s:?}"
	);
	let zigzag = [p(0.0, 0.0), p(4.0, 0.3), p(0.0, 0.6), p(4.0, 0.9), p(0.0, 1.2)];
	let e = read_stroke(&drawn(&zigzag, 0.03));
	assert!(
		matches!(e, Some(Stroke::Erase(lo, hi)) if lo.dist(p(0.0, 0.0)) < 0.2 && hi.dist(p(4.0, 1.2)) < 0.2),
		"{e:?}"
	);
	let arc: Vec<Pt> = (0..=12)
		.map(|i| p(3.0, 0.0).rotate(p(0.0, 0.0), f64::from(i) * 0.1))
		.collect();
	assert!(matches!(read_stroke(&arc), Some(Stroke::Arc(_))));
	assert_eq!(read_stroke(&[]), None);
	assert_eq!(read_stroke(&[p(1.0, 1.0), p(1.0, 1.0)]), None);
}

#[test]
fn a_bow_is_a_parabola_and_a_bent_line_is_not() {
	let f = |x: f64| 0.5 * (x - 2.0) * (x - 2.0) - 3.0;
	let bow: Vec<Pt> = (0..=20)
		.map(|i| f64::from(i) * 0.25)
		.map(|x| Pt::new(x, f(x)))
		.collect();
	let [a, b, c] = parabola_of(&bow).expect("a parabola");
	assert!(
		(a - 0.5).abs() < 0.02 && (b + 2.0).abs() < 0.08 && (c + 1.0).abs() < 0.08,
		"{a} {b} {c}"
	);
	let back: Vec<Pt> = bow.iter().rev().copied().collect();
	assert!(parabola_of(&back).is_some());
	let bent: Vec<Pt> = (0..=20)
		.map(|i| f64::from(i) * 0.25 + 4.0)
		.map(|x| Pt::new(x, f(x)))
		.collect();
	assert_eq!(parabola_of(&bent), None);
	assert_eq!(parabola_of(&ring(3.0, 3.0, 0.0)), None);
}

#[test]
fn a_shape_is_in_a_box_when_all_of_it_is() {
	let p = |x: f64, y: f64| Pt::new(x, y);
	let (lo, hi) = (p(0.0, 0.0), p(4.0, 4.0));
	let circle = |radius: f64| Shape::Circle {
		centre: p(2.0, 2.0),
		radius,
	};
	assert!(circle(2.0).within(lo, hi) && !circle(2.1).within(lo, hi));
	assert!(Shape::Segment(p(1.0, 1.0), p(4.0, 0.0)).within(lo, hi));
	assert!(!Shape::Segment(p(1.0, 1.0), p(5.0, 0.0)).within(lo, hi));
	assert!(
		!Shape::Line(p(1.0, 1.0), p(2.0, 2.0)).within(lo, hi),
		"a line has no end"
	);
	// Half a circle that bulges out of the box between its ends.
	let arc = Shape::Arc {
		centre: p(3.0, 2.0),
		radius: 1.5,
		start: -std::f64::consts::FRAC_PI_2,
		sweep: std::f64::consts::PI,
	};
	assert!(!arc.within(lo, hi));
}
