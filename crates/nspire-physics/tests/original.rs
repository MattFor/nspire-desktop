//! Scenes with the numbers that Chipmunk 5.3.4 itself gives for them, in `original.txt`: a line has the scene, the
//! step, the body, its place, angle, speed and angular speed, and whether it sleeps.

#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::fmt::Write;
use std::rc::Rc;

use nspire_physics::{
	Arbiter, Bb, Body, Budget, Constraint, Hooks, Kind, Shape, ShapeKind, Space, Vect, moment_for_box,
	moment_for_circle, moment_for_poly, moment_for_segment,
};

fn v(x: f64, y: f64) -> Vect {
	Vect { x, y }
}

#[derive(Default)]
struct Calls {
	begun: Cell<u32>,
	ended: Cell<u32>,
	total: Cell<f64>,
}

impl Hooks for Calls {
	type Error = Infallible;
	fn full(&self) -> Infallible {
		panic!("the budget is used up")
	}
	fn begin(&self, _: (u32, u32), _: &Rc<Arbiter>) -> Result<bool, Infallible> {
		self.begun.set(self.begun.get() + 1);
		Ok(true)
	}
	fn post_solve(&self, _: (u32, u32), arb: &Rc<Arbiter>) -> Result<(), Infallible> {
		self.total.set(self.total.get() + arb.total_impulse(true).length());
		Ok(())
	}
	fn separate(&self, _: (u32, u32), _: &Rc<Arbiter>) -> Result<(), Infallible> {
		self.ended.set(self.ended.get() + 1);
		Ok(())
	}
}

struct Scene {
	name: &'static str,
	budget: Rc<Budget>,
	space: Rc<Space>,
	bodies: RefCell<Vec<Rc<Body>>>,
	shapes: RefCell<Vec<Rc<Shape>>>,
	hooks: Calls,
	out: RefCell<String>,
}

impl Scene {
	fn new(name: &'static str, gravity: Vect) -> Scene {
		let budget = Budget::new(1 << 24);
		let space = Space::new(&budget).unwrap();
		space.gravity.set(gravity);
		Scene {
			name,
			budget,
			space,
			bodies: RefCell::default(),
			shapes: RefCell::default(),
			hooks: Calls::default(),
			out: RefCell::default(),
		}
	}

	fn body(&self, mass: f64, moment: f64, p: Vect) -> Rc<Body> {
		let b = Body::new(&self.budget, mass, moment).unwrap();
		b.p.set(p);
		self.space.add_body(&b);
		self.bodies.borrow_mut().push(b.clone());
		b
	}

	fn shape(&self, body: Option<&Rc<Body>>, kind: ShapeKind, e: f64, u: f64) -> Rc<Shape> {
		let s = Shape::new(&self.budget, body.cloned(), kind).unwrap();
		s.e.set(e);
		s.u.set(u);
		let Ok(()) = self.space.add_shape(&s, &self.hooks);
		self.shapes.borrow_mut().push(s.clone());
		s
	}

	fn ball(&self, p: Vect, m: f64, r: f64, e: f64, u: f64) -> Rc<Body> {
		let b = self.body(m, moment_for_circle(m, 0.0, r, Vect::ZERO), p);
		self.shape(Some(&b), ShapeKind::circle(Vect::ZERO, r), e, u);
		b
	}

	fn cuboid(&self, p: Vect, m: f64, w: f64, h: f64, e: f64, u: f64) -> Rc<Body> {
		let (x, y) = (w / 2.0, h / 2.0);
		let corners = [v(-x, -y), v(-x, y), v(x, y), v(x, -y)];
		let b = self.body(m, moment_for_poly(m, &corners, Vect::ZERO), p);
		self.shape(Some(&b), ShapeKind::poly(&corners, Vect::ZERO), e, u);
		b
	}

	fn wall(&self, a: Vect, b: Vect, r: f64, e: f64, u: f64) -> Rc<Shape> {
		self.shape(None, ShapeKind::segment(a, b, r), e, u)
	}

	fn run(&self, steps: usize, every: usize) {
		for k in 1..=steps {
			let Ok(()) = self.space.step(1.0 / 50.0, &self.hooks);
			if k % every == 0 {
				for (i, b) in self.bodies.borrow().iter().enumerate() {
					let (p, s) = (b.p.get(), b.v.get());
					let sleeps = i32::from(b.is_sleeping());
					self.say(
						&format!("{k} {i}"),
						&[p.x, p.y, b.angle(), s.x, s.y, b.w.get()],
						&format!(" {sleeps}"),
					);
				}
			}
		}
	}

	fn say(&self, what: &str, numbers: &[f64], end: &str) {
		let mut out = self.out.borrow_mut();
		write!(out, "{} {what}", self.name).unwrap();
		for n in numbers {
			write!(out, " {n:e}").unwrap();
		}
		writeln!(out, "{end}").unwrap();
	}

	fn id(&self, shape: &Rc<Shape>) -> usize {
		self.shapes.borrow().iter().position(|s| Rc::ptr_eq(s, shape)).unwrap()
	}

	/// The scene did what the original does.
	fn check(self) {
		let own = self.out.take();
		let original: Vec<_> = include_str!("original.txt")
			.lines()
			.filter(|l| l.split(' ').next() == Some(self.name))
			.collect();
		assert_eq!(own.lines().count(), original.len(), "{own}");
		for (a, b) in own.lines().zip(original) {
			// The sines of another C library may differ in the last digit.
			let same = |(a, b): (&str, &str)| match (a.parse::<f64>(), b.parse::<f64>()) {
				(Ok(a), Ok(b)) => (a - b).abs() <= 1e-6 * b.abs().max(1.0),
				_ => a == b,
			};
			assert_eq!(a.split(' ').count(), b.split(' ').count(), "{a}\n{b}");
			assert!(a.split(' ').zip(b.split(' ')).all(same), "\n{a}\n{b}");
		}
	}
}

#[test]
fn a_ball_falls() {
	let s = Scene::new("fall", v(0.0, -100.0));
	s.space.damping.set(0.9);
	s.ball(v(3.0, 500.0), 2.0, 10.0, 0.0, 0.0).w.set(1.0);
	s.run(100, 50);
	s.check();
}

#[test]
fn a_ball_bounces_and_its_handler_is_called() {
	let s = Scene::new("bounce", v(0.0, -200.0));
	s.wall(v(-100.0, 0.0), v(100.0, 0.0), 1.0, 1.0, 0.5);
	s.ball(v(0.0, 100.0), 1.0, 5.0, 0.8, 0.5).v.set(v(10.0, 0.0));
	s.space.add_handler(0, 0);
	s.run(300, 60);
	let h = &s.hooks;
	s.say(
		"calls",
		&[h.begun.get().into(), h.ended.get().into(), h.total.get()],
		"",
	);
	s.check();
}

#[test]
fn boxes_and_a_ball_on_a_slope() {
	let s = Scene::new("slope", v(0.0, -100.0));
	s.wall(v(-200.0, 100.0), v(200.0, -100.0), 2.0, 0.0, 1.0);
	s.cuboid(v(-120.0, 80.0), 2.0, 20.0, 10.0, 0.0, 0.3);
	s.ball(v(-50.0, 50.0), 1.0, 8.0, 0.2, 0.9);
	s.cuboid(v(50.0, 0.0), 1.0, 10.0, 10.0, 0.0, 1.0);
	s.run(150, 50);
	s.check();
}

#[test]
fn a_stack_comes_to_rest() {
	let s = Scene::new("stack", v(0.0, -100.0));
	s.wall(v(-200.0, 0.0), v(200.0, 0.0), 0.0, 0.0, 1.0);
	for i in 0..6 {
		s.cuboid(
			v(f64::from(i % 2), 10.5 + 21.0 * f64::from(i)),
			1.0,
			20.0,
			20.0,
			0.0,
			0.8,
		);
	}
	s.run(300, 100);
	let fastest = s.bodies.borrow().iter().map(|b| b.v.get().length()).fold(0.0, f64::max);
	assert!(fastest < 1.0, "{fastest}");
	s.check();
}

#[test]
fn a_row_of_balls_passes_a_shock_on() {
	let s = Scene::new("elastic", Vect::ZERO);
	s.space.elastic_iterations.set(10);
	s.space.iterations.set(5);
	for i in 0..5 {
		s.ball(v(20.0 * f64::from(i), 0.0), 1.0, 10.0, 1.0, 0.0);
	}
	s.ball(v(-60.0, 1.0), 1.0, 10.0, 1.0, 0.0).v.set(v(100.0, 0.0));
	s.run(80, 40);
	s.check();
}

#[test]
fn a_belt_carries_a_box_and_a_ball() {
	let s = Scene::new("belt", v(0.0, -100.0));
	s.wall(v(-200.0, 0.0), v(200.0, 0.0), 1.0, 0.0, 1.0)
		.surface_v
		.set(v(30.0, 0.0));
	s.cuboid(v(0.0, 10.0), 1.0, 20.0, 16.0, 0.0, 0.7);
	s.ball(v(50.0, 10.0), 1.0, 8.0, 0.0, 0.7);
	s.run(100, 50);
	s.check();
}

#[test]
fn bodies_sleep_and_a_ball_wakes_them() {
	let s = Scene::new("sleep", v(0.0, -100.0));
	s.space.sleep_time_threshold.set(0.5);
	s.wall(v(-200.0, 0.0), v(200.0, 0.0), 0.0, 0.0, 1.0);
	for i in 0..3 {
		s.cuboid(v(0.0, 10.0 + 20.0 * f64::from(i)), 1.0, 20.0, 20.0, 0.0, 0.8);
	}
	s.cuboid(v(100.0, 10.0), 1.0, 20.0, 20.0, 0.0, 0.8);
	s.ball(v(10.0, 400.0), 1.0, 10.0, 0.3, 0.5);
	s.run(300, 50);
	s.check();
}

fn n(x: f64) -> Cell<f64> {
	Cell::new(x)
}

fn at(x: f64, y: f64) -> Cell<Vect> {
	Cell::new(v(x, y))
}

/// Two bodies, the first on a pivot, with a constraint between them.
fn linked(name: &'static str, kind: impl Fn(&Body, &Body) -> Kind) {
	let s = Scene::new(name, v(0.0, -100.0));
	let (a, b) = (s.body(2.0, 300.0, Vect::ZERO), s.body(3.0, 500.0, v(40.0, 10.0)));
	let pivot = Kind::Pivot {
		anchr1: at(0.0, 5.0),
		anchr2: at(0.0, 5.0),
	};
	s.space
		.add_constraint(&Constraint::new(&s.budget, Some(a.clone()), None, pivot).unwrap());
	let c = Constraint::new(&s.budget, Some(a.clone()), Some(b.clone()), kind(&a, &b)).unwrap();
	if name == "motor" {
		c.max_force.set(20000.0);
	}
	s.space.add_constraint(&c);
	a.w.set(1.0);
	b.v.set(v(5.0, 20.0));
	b.w.set(-2.0);
	s.run(100, 25);
	s.say("impulse", &[c.impulse()], "");
	s.check();
}

#[test]
fn joints_hold_as_in_the_original() {
	linked("pin", |a, b| Kind::Pin {
		anchr1: at(5.0, 0.0),
		anchr2: at(-3.0, 2.0),
		dist: n(a.local_to_world(v(5.0, 0.0)).dist(b.local_to_world(v(-3.0, 2.0)))),
	});
	linked("slide", |_, _| Kind::Slide {
		anchr1: at(5.0, 0.0),
		anchr2: at(-3.0, 2.0),
		min: n(20.0),
		max: n(45.0),
	});
	linked("pivot", |a, b| Kind::Pivot {
		anchr1: Cell::new(a.world_to_local(v(20.0, 5.0))),
		anchr2: Cell::new(b.world_to_local(v(20.0, 5.0))),
	});
	linked("pivot2", |_, _| Kind::Pivot {
		anchr1: at(20.0, 5.0),
		anchr2: at(-18.0, -4.0),
	});
	linked("groove", |_, _| Kind::Groove {
		groove_a: at(10.0, 10.0),
		groove_b: at(50.0, -10.0),
		anchr2: at(-5.0, 0.0),
	});
}

#[test]
fn springs_and_gears_turn_as_in_the_original() {
	linked("spring", |_, _| Kind::Spring {
		anchr1: at(5.0, 0.0),
		anchr2: at(-3.0, 2.0),
		rest_length: n(30.0),
		stiffness: n(50.0),
		damping: n(2.0),
	});
	linked("rotary-spring", |_, _| Kind::RotarySpring {
		rest_angle: n(0.5),
		stiffness: n(4000.0),
		damping: n(60.0),
	});
	linked("rotary-limit", |_, _| Kind::RotaryLimit {
		min: n(-0.5),
		max: n(0.75),
	});
	linked("ratchet", |a, b| Kind::Ratchet {
		angle: n(b.angle() - a.angle()),
		phase: n(0.1),
		ratchet: n(0.4),
	});
	linked("gear", |_, _| Kind::Gear {
		phase: n(0.2),
		ratio: n(2.5),
	});
	linked("motor", |_, _| Kind::Motor { rate: n(3.0) });
}

#[test]
fn a_pile_of_forty_shapes_and_queries_in_it() {
	let s = Scene::new("pile", v(0.0, -150.0));
	s.space.damping.set(0.95);
	for (a, b) in [
		(v(-80.0, 0.0), v(80.0, 0.0)),
		(v(-80.0, 0.0), v(-100.0, 200.0)),
		(v(80.0, 0.0), v(100.0, 200.0)),
	] {
		s.wall(a, b, 2.0, 0.4, 0.8);
	}
	for i in 0..40 {
		let p = v(f64::from(-60 + 30 * (i % 5) + i % 3), f64::from(20 + 25 * (i / 5)));
		match i % 3 {
			0 => s.ball(p, 1.0, f64::from(8 + i % 4), 0.3, 0.6),
			1 => s.cuboid(p, 1.5, 16.0, f64::from(12 + i % 5), 0.1, 0.7),
			_ => {
				let (a, b) = (v(-10.0, 0.0), v(10.0, 0.0));
				let body = s.body(1.0, moment_for_segment(1.0, a, b), p);
				s.shape(Some(&body), ShapeKind::segment(a, b, 3.0), 0.2, 0.5);
				body
			}
		};
	}
	s.run(200, 100);

	let p = s.bodies.borrow()[7].p.get();
	let Ok(()) = s.space.point_query(p, u32::MAX, 0, &s.hooks, |shape| {
		s.say(&format!("point {}", s.id(shape)), &[], "");
		Ok(())
	});
	let ends = (v(-150.0, 30.0), v(150.0, 45.0));
	let Ok(()) = s.space.segment_query(ends, u32::MAX, 0, &s.hooks, |hit| {
		s.say(&format!("segment {}", s.id(&hit.shape)), &[hit.t, hit.n.x, hit.n.y], "");
		Ok(())
	});
	let ends = (v(0.0, 310.0), v(10.0, -50.0));
	let Ok(first) = s.space.segment_query_first(ends, u32::MAX, 0, &s.hooks);
	let hit = first.unwrap();
	s.say(&format!("segment {}", s.id(&hit.shape)), &[hit.t, hit.n.x, hit.n.y], "");
	s.check();
}

#[test]
fn boxes_and_moments() {
	assert_eq!(moment_for_box(3.0, 4.0, 2.0), 5.0);
	let bb = Bb {
		l: 0.0,
		b: 0.0,
		r: 10.0,
		t: 5.0,
	};
	assert_eq!(bb.wrap_vect(v(-3.0, 12.0)), v(7.0, 2.0));
	assert_eq!(bb.clamp_vect(v(-3.0, 12.0)), v(0.0, 5.0));
	assert!(!bb.contains_vect(v(0.0, 2.0)) && bb.contains_vect(v(1.0, 2.0)));
}
