//! Values and callbacks that must not hang the space, make it panic or let it grow without a limit.

#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use nspire_physics::{Arbiter, Body, Budget, Constraint, Hooks, Kind, Shape, ShapeKind, Space, Vect};

fn v(x: f64, y: f64) -> Vect {
	Vect { x, y }
}

#[derive(Debug, PartialEq)]
enum Stop {
	Full,
	Late,
	Script,
}

type Call = Box<dyn Fn(&Rc<Arbiter>) -> Result<bool, Stop>>;

struct Script {
	/// Work until the script counts as too long.
	left: Cell<usize>,
	begin: RefCell<Option<Call>>,
	separate: RefCell<Option<Call>>,
}

impl Script {
	fn new() -> Script {
		Script {
			left: Cell::new(3_000_000),
			begin: RefCell::default(),
			separate: RefCell::default(),
		}
	}
}

impl Hooks for Script {
	type Error = Stop;
	fn tick(&self, work: usize) -> Result<(), Stop> {
		self.left.set(self.left.get().checked_sub(work).ok_or(Stop::Late)?);
		Ok(())
	}
	fn full(&self) -> Stop {
		Stop::Full
	}
	fn begin(&self, _: (u32, u32), arb: &Rc<Arbiter>) -> Result<bool, Stop> {
		self.begin.borrow().as_ref().map_or(Ok(true), |f| f(arb))
	}
	fn separate(&self, _: (u32, u32), arb: &Rc<Arbiter>) -> Result<(), Stop> {
		self.separate.borrow().as_ref().map_or(Ok(true), |f| f(arb)).map(|_| ())
	}
}

struct World {
	budget: Rc<Budget>,
	space: Rc<Space>,
	hooks: Script,
}

impl World {
	fn new() -> World {
		let budget = Budget::new(1 << 25);
		let space = Space::new(&budget).unwrap();
		space.gravity.set(v(0.0, -100.0));
		World {
			budget,
			space,
			hooks: Script::new(),
		}
	}

	fn ball(&self, p: Vect, mass: f64, moment: f64, r: f64) -> (Rc<Body>, Rc<Shape>) {
		let b = Body::new(&self.budget, mass, moment).unwrap();
		b.p.set(p);
		self.space.add_body(&b);
		let s = Shape::new(&self.budget, Some(b.clone()), ShapeKind::circle(Vect::ZERO, r)).unwrap();
		self.space.add_shape(&s, &self.hooks).unwrap();
		(b, s)
	}

	fn floor(&self) -> Rc<Shape> {
		let line = ShapeKind::segment(v(-1000.0, 0.0), v(1000.0, 0.0), 1.0);
		let s = Shape::new(&self.budget, None, line).unwrap();
		self.space.add_shape(&s, &self.hooks).unwrap();
		s
	}

	fn step(&self, n: usize) -> Result<(), Stop> {
		(0..n).try_for_each(|_| self.space.step(0.02, &self.hooks))
	}
}

#[test]
fn odd_numbers_neither_hang_nor_panic() {
	let odd = [
		0.0,
		-1.0,
		1e300,
		-1e300,
		1e-300,
		f64::NAN,
		f64::INFINITY,
		f64::NEG_INFINITY,
	];
	for a in odd {
		for b in odd {
			let w = World::new();
			w.floor();
			w.ball(v(a, b), 1.0, 1.0, 5.0);
			w.ball(v(1.0, 3.0), a, b, 5.0);
			w.ball(v(3.0, 3.0), 1.0, 1.0, a).0.v.set(v(b, a));
			let (body, _) = w.ball(v(5.0, 5.0), 1.0, 1.0, 3.0);
			let corners = [v(a, 0.0), v(0.0, b), v(b, a)];
			let s = Shape::new(&w.budget, Some(body.clone()), ShapeKind::poly(&corners, Vect::ZERO)).unwrap();
			w.space.add_shape(&s, &w.hooks).unwrap();
			let gear = Kind::Gear {
				phase: Cell::new(a),
				ratio: Cell::new(b),
			};
			w.space
				.add_constraint(&Constraint::new(&w.budget, Some(body), None, gear).unwrap());
			w.space.sleep_time_threshold.set(b);
			w.step(3).unwrap();
			w.space.step(a, &w.hooks).unwrap();
			w.space.resize_active_hash(a, 10);
			w.space.resize_static_hash(b, 0);
			w.step(3).unwrap();
			w.space.point_query(v(a, b), u32::MAX, 0, &w.hooks, |_| Ok(())).unwrap();
			let far = w
				.space
				.segment_query_first((v(0.0, 0.0), v(a, b)), u32::MAX, 0, &w.hooks);
			assert!(matches!(far, Ok(_) | Err(Stop::Late)));
		}
	}
}

#[test]
fn bodies_that_cannot_move_stay_where_they_are() {
	let w = World::new();
	w.space.gravity.set(Vect::ZERO);
	w.floor();
	let (a, _) = w.ball(v(0.0, 3.0), f64::INFINITY, f64::INFINITY, 5.0);
	let (b, _) = w.ball(v(4.0, 3.0), f64::INFINITY, f64::INFINITY, 5.0);
	w.step(10).unwrap();
	assert_eq!((a.p.get(), b.p.get()), (v(0.0, 3.0), v(4.0, 3.0)));
}

#[test]
fn a_scene_that_is_too_large_ends_with_an_error() {
	// Each of 3000 balls touches each other one.
	let w = World::new();
	for i in 0..3000 {
		w.ball(v(f64::from(i) * 1e-3, 5.0), 1.0, 1.0, 50.0);
	}
	assert_eq!(w.step(1), Err(Stop::Full));
	assert!(!w.space.is_locked() && !w.space.is_stepping());

	// So many turns of the solver.
	let w = World::new();
	w.space.iterations.set(i32::MAX);
	w.ball(Vect::ZERO, 1.0, 1.0, 1.0);
	assert_eq!(w.step(1), Err(Stop::Late));
	assert!(!w.space.resize_active_hash(1.0, usize::MAX));
	assert!(!w.space.resize_static_hash(1.0, 100_000_000));

	let corners = vec![Vect::ZERO; 2000];
	assert!(Shape::new(&w.budget, None, ShapeKind::poly(&corners, Vect::ZERO)).is_none());

	// What is gone gives its bytes back.
	let few = Budget::new(1000);
	assert!((0..100).all(|_| Body::new(&few, 1.0, 1.0).is_some()));
	let kept: Vec<_> = (0..100).map_while(|_| Body::new(&few, 1.0, 1.0)).collect();
	assert!(!kept.is_empty() && kept.len() < 10);
}

#[test]
fn an_error_in_a_handler_leaves_the_space_usable() {
	let w = World::new();
	w.floor();
	let (body, _) = w.ball(v(0.0, 5.0), 1.0, 1.0, 5.0);
	w.space.add_handler(0, 0);
	w.hooks.begin.replace(Some(Box::new(|_| Err(Stop::Script))));
	assert_eq!(w.step(1), Err(Stop::Script));
	assert!(!w.space.is_locked());
	w.hooks.begin.take();
	w.step(100).unwrap();
	assert!((5.0..7.0).contains(&body.p.get().y), "{body:?}");
}

#[test]
fn a_handler_may_step_wake_and_remove() {
	let w = World::new();
	let floor = w.floor();
	let (body, shape) = w.ball(v(0.0, 5.9), 1.0, 1.0, 5.0);
	w.space.add_handler(0, 0);
	let (space, b) = (w.space.clone(), body.clone());
	w.hooks.begin.replace(Some(Box::new(move |arb| {
		assert!(space.is_locked() && arb.is_first_contact() && arb.count() == 1);
		space.step(0.02, &Script::new())?;
		assert!(space.rehash_shape(&arb.shapes().0));
		b.activate();
		Ok(true)
	})));
	let (space, count) = (w.space.clone(), Rc::new(Cell::new(0)));
	let calls = count.clone();
	let gone = floor.clone();
	w.hooks.separate.replace(Some(Box::new(move |arb| {
		calls.set(calls.get() + 1);
		assert!(arb.contact(0).is_some() && arb.contact(1).is_none());
		space.remove_shape(&arb.shapes().0, &Script::new())?;
		space.remove_shape(&gone, &Script::new())?;
		space.remove_body(&arb.bodies().0);
		space.remove_body(&arb.bodies().1);
		Ok(true)
	})));
	w.step(1).unwrap();
	body.p.set(v(0.0, 100.0));
	w.step(5).unwrap();
	assert_eq!(count.get(), 1);
	assert!(body.is_rogue() && !w.space.has_shape(&floor) && !w.space.has_shape(&shape));
}

#[test]
fn groups_layers_sensors_and_a_handler_let_shapes_pass() {
	let passes = |change: &dyn Fn(&World, &Shape, &Shape)| {
		let w = World::new();
		let floor = w.floor();
		let (body, shape) = w.ball(v(0.0, 8.0), 1.0, 1.0, 5.0);
		change(&w, &floor, &shape);
		w.step(100).unwrap();
		body.p.get().y < 0.0
	};
	assert!(!passes(&|_, _, _| {}));
	assert!(passes(&|_, a, b| {
		a.group.set(2);
		b.group.set(2);
	}));
	assert!(passes(&|_, a, b| {
		a.layers.set(1);
		b.layers.set(2);
	}));
	assert!(passes(&|_, a, _| a.sensor.set(true)));
	assert!(passes(&|w, a, _| {
		a.collision_type.set(7);
		w.space.add_handler(0, 7);
		w.hooks.begin.replace(Some(Box::new(|arb| {
			assert_eq!(arb.shapes().1.collision_type.get(), 7);
			Ok(false)
		})));
	}));
}

#[test]
fn bodies_sleep_in_a_group_and_wake_together() {
	let w = World::new();
	let balls: Vec<_> = (0..4)
		.map(|i| w.ball(v(f64::from(i) * 50.0, 5.0), 1.0, 1.0, 5.0))
		.collect();
	w.space.put_to_sleep(&balls[0].0, None);
	w.space.put_to_sleep(&balls[1].0, Some(&balls[0].0));
	w.space.put_to_sleep(&balls[2].0, Some(&balls[1].0));
	w.space.put_to_sleep(&balls[3].0, None);
	w.step(5).unwrap();
	assert!(balls.iter().all(|(b, _)| b.is_sleeping() && b.p.get().y == 5.0));
	balls[2].0.activate();
	w.step(5).unwrap();
	let asleep: Vec<_> = balls.iter().map(|(b, _)| b.is_sleeping()).collect();
	assert_eq!(asleep, [false, false, false, true]);
	drop(w);
	assert!(balls.iter().all(|(b, _)| !b.is_sleeping() && b.is_rogue()));
}

/// A script draws 50 pictures a second, so a step has less than 20 ms.
#[test]
fn a_step_with_a_hundred_bodies_is_fast() {
	let w = World::new();
	w.floor();
	for i in 0..100 {
		let p = v(f64::from(i % 10) * 11.0, 6.0 + f64::from(i / 10) * 11.0);
		w.ball(p, 1.0, 50.0, 5.0);
	}
	let start = Instant::now();
	w.step(200).unwrap();
	let step = start.elapsed() / 200;
	println!("{step:?} a step");
	assert!(step.as_millis() < 20, "{step:?}");
}

#[test]
fn a_query_that_starts_on_the_edge_of_a_cell_meets_the_shape() {
	let budget = Budget::new(1 << 20);
	let space = Space::new(&budget).unwrap();
	let shape = Shape::new(&budget, None, ShapeKind::circle(v(1.0, 22.0), 5.0)).unwrap();
	let hooks = Script::new();
	space.add_shape(&shape, &hooks).unwrap();
	// The original answers nothing from 100, and the circle from 100.5.
	for top in [100.0, 100.5] {
		let hit = space.segment_query_first((v(1.0, top), v(1.0, 0.0)), u32::MAX, 0, &hooks);
		assert!((hit.unwrap().unwrap().t * top - (top - 27.0)).abs() < 1e-9);
	}
}
