//! A space: the bodies, shapes and constraints that act on each other, and the solver.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use crate::arbiter::{Arbiter, Buffer, Contact, State};
use crate::body::Body;
use crate::budget::{Budget, Charge};
use crate::collision::{self, MAX_CONTACTS};
use crate::constraint::Constraint;
use crate::grid::Grid;
use crate::shape::{Hit, Shape};
use crate::vect::Vect;

/// A pair that parted keeps its impulses this many steps.
const PERSISTENCE: u32 = 3;

/// What a space asks of its user while it works. A handler belongs to a pair of collision types.
pub trait Hooks {
	/// Ends the call that was at work.
	type Error;

	/// Called often with the size of the work ahead; an error stops the call. Must not touch the space.
	fn tick(&self, _work: usize) -> Result<(), Self::Error> {
		Ok(())
	}

	/// The error for a budget that is used up.
	fn full(&self) -> Self::Error;

	/// Two shapes begin to touch; `false` lets them pass through each other until they part.
	fn begin(&self, _types: (u32, u32), _arbiter: &Rc<Arbiter>) -> Result<bool, Self::Error> {
		Ok(true)
	}

	/// Two shapes touch, before the solver; `false` lets them pass through each other in this step.
	fn pre_solve(&self, _types: (u32, u32), _arbiter: &Rc<Arbiter>) -> Result<bool, Self::Error> {
		Ok(true)
	}

	/// Two shapes touch, after the solver.
	fn post_solve(&self, _types: (u32, u32), _arbiter: &Rc<Arbiter>) -> Result<(), Self::Error> {
		Ok(())
	}

	/// Two shapes no longer touch.
	fn separate(&self, _types: (u32, u32), _arbiter: &Rc<Arbiter>) -> Result<(), Self::Error> {
		Ok(())
	}

	/// The change of the speed of a body with a `velocity_hook`.
	fn velocity(&self, body: &Rc<Body>, gravity: Vect, damping: f64, dt: f64) -> Result<(), Self::Error> {
		body.update_velocity(gravity, damping, dt);
		Ok(())
	}

	/// The change of the place of a body with a `position_hook`.
	fn position(&self, body: &Rc<Body>, dt: f64) -> Result<(), Self::Error> {
		body.update_position(dt);
		Ok(())
	}
}

/// Bodies that touch or are linked, and so sleep together: the root, then the others, the newest first.
#[derive(Debug)]
struct Component {
	root: Rc<Body>,
	rest: Vec<Rc<Body>>,
}

impl Component {
	fn bodies(&self) -> impl Iterator<Item = &Rc<Body>> {
		std::iter::once(&self.root).chain(self.rest.iter().rev())
	}
}

/// A space.
#[derive(Debug)]
pub struct Space {
	/// Turns of the solver in a step.
	pub iterations: Cell<i32>,
	/// Turns of the solver for elastic shocks; 0 for the simple way.
	pub elastic_iterations: Cell<i32>,
	/// Gravity.
	pub gravity: Cell<Vect>,
	/// The part of its speed that a body keeps in a second.
	pub damping: Cell<f64>,
	/// The speed below which a body counts as idle; 0 to let the space choose.
	pub idle_speed_threshold: Cell<f64>,
	/// How long bodies must be idle before they sleep; infinite for never.
	pub sleep_time_threshold: Cell<f64>,
	static_body: Rc<Body>,
	locked: Cell<u32>,
	stepping: Cell<bool>,
	stamp: Cell<u32>,
	statics: Grid,
	active: Grid,
	bodies: RefCell<Vec<Rc<Body>>>,
	sleeping: RefCell<Vec<Component>>,
	/// Bodies that woke while the space was locked.
	roused: RefCell<Vec<Rc<Body>>>,
	constraints: RefCell<Vec<Rc<Constraint>>>,
	/// Pairs that touch in this step.
	arbiters: RefCell<Vec<Rc<Arbiter>>>,
	/// Pairs that touch or did a moment ago.
	contacts: RefCell<BTreeMap<(u32, u32), Rc<Arbiter>>>,
	/// Contact points of the last steps, the oldest buffer first.
	buffers: RefCell<VecDeque<Rc<Buffer>>>,
	handlers: RefCell<BTreeMap<(u32, u32), (u32, u32)>>,
	budget: Rc<Budget>,
	_charge: Charge,
}

fn sorted(a: u32, b: u32) -> (u32, u32) {
	(a.min(b), a.max(b))
}

/// Takes `item` out as the original does: the last one fills its place.
fn take_out<T>(list: &RefCell<Vec<Rc<T>>>, item: &Rc<T>) {
	let mut list = list.borrow_mut();
	if let Some(i) = list.iter().position(|x| Rc::ptr_eq(x, item)) {
		list.swap_remove(i);
	}
}

impl Space {
	/// An empty space; `None` when the budget is used up.
	pub fn new(budget: &Rc<Budget>) -> Option<Rc<Space>> {
		let charge = Charge::new(budget, size_of::<Space>())?;
		Some(Rc::new(Space {
			iterations: Cell::new(10),
			elastic_iterations: Cell::new(0),
			gravity: Cell::default(),
			damping: Cell::new(1.0),
			idle_speed_threshold: Cell::new(0.0),
			sleep_time_threshold: Cell::new(f64::INFINITY),
			static_body: Body::new_static(),
			locked: Cell::default(),
			stepping: Cell::default(),
			stamp: Cell::default(),
			statics: Grid::new(budget)?,
			active: Grid::new(budget)?,
			bodies: RefCell::default(),
			sleeping: RefCell::default(),
			roused: RefCell::default(),
			constraints: RefCell::default(),
			arbiters: RefCell::default(),
			contacts: RefCell::default(),
			buffers: RefCell::default(),
			handlers: RefCell::default(),
			budget: budget.clone(),
			_charge: charge,
		}))
	}

	/// Whether a query or the search for contacts is at work: nothing may be added or removed.
	pub fn is_locked(&self) -> bool {
		self.locked.get() > 0
	}

	/// Whether a step is at work.
	pub fn is_stepping(&self) -> bool {
		self.stepping.get()
	}

	fn lock(&self) {
		self.locked.set(self.locked.get() + 1);
	}

	fn unlock(&self) {
		self.locked.set(self.locked.get() - 1);
		if !self.is_locked() {
			for body in self.roused.take() {
				self.enter(body);
			}
		}
	}

	/// Runs `f` with the space locked.
	fn guarded<T>(&self, f: impl FnOnce() -> T) -> T {
		self.lock();
		let result = f();
		self.unlock();
		result
	}

	/// Takes a body that woke among the moving ones.
	fn enter(&self, body: Rc<Body>) {
		if self.is_locked() {
			self.roused.borrow_mut().push(body);
			return;
		}
		body.each_shape(|shape| {
			self.statics.remove(shape);
			// A budget that is used up shows in the next step, which fills this grid again.
			self.active.insert(shape);
		});
		self.bodies.borrow_mut().push(body);
	}

	/// Wakes the component of a root.
	pub(crate) fn wake(&self, root: &Rc<Body>) {
		let slot = root.node.slot.get();
		let component = {
			let mut sleeping = self.sleeping.borrow_mut();
			if !sleeping.get(slot).is_some_and(|c| Rc::ptr_eq(&c.root, root)) {
				return;
			}
			let component = sleeping.swap_remove(slot);
			if let Some(moved) = sleeping.get(slot) {
				moved.root.node.slot.set(slot);
			}
			component
		};
		for body in component.bodies() {
			body.node.reset(0.0);
			self.enter(body.clone());
		}
	}

	fn keep_asleep(&self, component: Component) {
		let mut sleeping = self.sleeping.borrow_mut();
		component.root.node.slot.set(sleeping.len());
		sleeping.push(component);
	}

	/// Calls the handler of two collision types from now on.
	pub fn add_handler(&self, a: u32, b: u32) {
		self.handlers.borrow_mut().insert(sorted(a, b), (a, b));
	}

	/// Calls the handler of two collision types no longer.
	pub fn remove_handler(&self, a: u32, b: u32) {
		self.handlers.borrow_mut().remove(&sorted(a, b));
	}

	/// Whether the shape is in the space.
	pub fn has_shape(&self, shape: &Rc<Shape>) -> bool {
		self.active.contains(shape) || self.statics.contains(shape)
	}

	/// Adds a shape, once; one on the static body or on none becomes a static shape.
	pub fn add_shape<H: Hooks>(&self, shape: &Rc<Shape>, hooks: &H) -> Result<(), H::Error> {
		let Some(body) = shape.body().filter(|b| !b.is_static()) else {
			return self.add_static_shape(shape, hooks);
		};
		if self.has_shape(shape) {
			return Ok(());
		}
		body.activate();
		body.shapes.borrow_mut().push(Rc::downgrade(shape));
		shape.update();
		if self.active.insert(shape) {
			Ok(())
		} else {
			Err(hooks.full())
		}
	}

	/// Adds a shape that does not move, once.
	pub fn add_static_shape<H: Hooks>(&self, shape: &Rc<Shape>, hooks: &H) -> Result<(), H::Error> {
		if self.has_shape(shape) {
			return Ok(());
		}
		shape.body_or(&self.static_body);
		self.wake_touching(shape, hooks)?;
		if self.statics.insert(shape) {
			Ok(())
		} else {
			Err(hooks.full())
		}
	}

	/// Removes a shape, static or not, if it is in the space.
	pub fn remove_shape<H: Hooks>(&self, shape: &Rc<Shape>, hooks: &H) -> Result<(), H::Error> {
		if !self.has_shape(shape) {
			return Ok(());
		}
		let body = shape.body().filter(|b| !b.is_static());
		if let Some(body) = body {
			body.activate();
			let mut shapes = body.shapes.borrow_mut();
			if let Some(i) = shapes.iter().rposition(|s| s.as_ptr() == Rc::as_ptr(shape)) {
				shapes.remove(i);
			}
		}
		let was_static = self.statics.contains(shape);
		self.active.remove(shape);
		self.statics.remove(shape);
		let pairs: Vec<_> = {
			let mut contacts = self.contacts.borrow_mut();
			let with_shape = contacts.iter().filter(|(_, arb)| arb.has(shape));
			let keys: Vec<_> = with_shape.map(|(key, _)| *key).collect();
			keys.iter().filter_map(|key| contacts.remove(key)).collect()
		};
		for arb in pairs {
			self.part(&arb, hooks)?;
		}
		if was_static {
			self.wake_touching(shape, hooks)
		} else {
			Ok(())
		}
	}

	/// Calls the handler for a pair that no longer touches.
	fn part<H: Hooks>(&self, arb: &Rc<Arbiter>, hooks: &H) -> Result<(), H::Error> {
		if arb.state.replace(State::Cached) != State::Cached
			&& let Some(types) = arb.handler.get()
		{
			return hooks.separate(types, arb);
		}
		Ok(())
	}

	/// Adds a body, unless it is in a space.
	pub fn add_body(self: &Rc<Space>, body: &Rc<Body>) {
		if body.is_rogue() {
			body.space.replace(Rc::downgrade(self));
			self.bodies.borrow_mut().push(body.clone());
		}
	}

	/// Removes a body, if it is in the space.
	pub fn remove_body(&self, body: &Rc<Body>) {
		if body.space().is_some_and(|s| std::ptr::eq(&*s, self)) {
			body.activate();
			take_out(&self.bodies, body);
			take_out(&self.roused, body);
			body.space.take();
		}
	}

	fn has_constraint(&self, constraint: &Rc<Constraint>) -> bool {
		self.constraints.borrow().iter().any(|c| Rc::ptr_eq(c, constraint))
	}

	/// Adds a constraint, once.
	pub fn add_constraint(&self, constraint: &Rc<Constraint>) {
		if !self.has_constraint(constraint) {
			let (a, b) = constraint.bodies_or(&self.static_body);
			a.activate();
			b.activate();
			self.constraints.borrow_mut().push(constraint.clone());
		}
	}

	/// Removes a constraint, if it is in the space.
	pub fn remove_constraint(&self, constraint: &Rc<Constraint>) {
		if self.has_constraint(constraint) {
			let (a, b) = constraint.bodies_or(&self.static_body);
			a.activate();
			b.activate();
			take_out(&self.constraints, constraint);
		}
	}

	/// Gives the static shapes cells of another size; `false` when the budget is used up.
	pub fn resize_static_hash(&self, dim: f64, count: usize) -> bool {
		self.statics.resize(dim, count)
	}

	/// Gives the moving shapes cells of another size; `false` when the budget is used up.
	pub fn resize_active_hash(&self, dim: f64, count: usize) -> bool {
		self.active.resize(dim, count)
	}

	/// Moves the static shapes to where they are now; `false` when the budget is used up.
	pub fn rehash_static(&self) -> bool {
		let _ = self.statics.each(|shape| {
			shape.update();
			Ok::<(), ()>(())
		});
		self.statics.rehash()
	}

	/// Moves one shape to where it is now; `false` when the budget is used up.
	pub fn rehash_shape(&self, shape: &Rc<Shape>) -> bool {
		shape.update();
		self.active.move_shape(shape) && self.statics.move_shape(shape)
	}

	/// Puts a body of this space to sleep, by itself or with one that sleeps already.
	pub fn put_to_sleep(self: &Rc<Space>, body: &Rc<Body>, group: Option<&Rc<Body>>) {
		if body.is_sleeping() {
			return;
		}
		body.each_shape(|shape| {
			shape.update();
			self.active.remove(shape);
			self.statics.insert(shape);
		});
		body.node.reset(0.0);
		let group = group.map(Body::root);
		let home = group.as_ref().and_then(|root| root.node.asleep_in.borrow().upgrade());
		match (group, home) {
			(Some(root), Some(home)) => {
				if let Some(c) = home.sleeping.borrow_mut().get_mut(root.node.slot.get()) {
					c.rest.push(body.clone());
				}
				body.node.asleep_in.replace(Rc::downgrade(&home));
				body.node.parent.replace(Some(root));
			}
			_ => {
				body.node.asleep_in.replace(Rc::downgrade(self));
				self.keep_asleep(Component {
					root: body.clone(),
					rest: Vec::new(),
				});
			}
		}
		body.node.listed.set(true);
		take_out(&self.bodies, body);
	}

	/// Wakes the bodies that touch a static shape.
	fn wake_touching<H: Hooks>(&self, shape: &Rc<Shape>, hooks: &H) -> Result<(), H::Error> {
		shape.update();
		let room: [Contact; MAX_CONTACTS] = Default::default();
		let touch = |other: &Rc<Shape>| {
			hooks.tick(work(shape, other))?;
			let same_group = shape.group.get() != 0 && shape.group.get() == other.group.get();
			let no_layer = shape.layers.get() & other.layers.get() == 0;
			if same_group || no_layer || shape.sensor.get() || other.sensor.get() {
				return Ok(());
			}
			let (a, b) = in_order(shape, other);
			if collision::collide(a, b, &room) > 0
				&& let Some(body) = other.body()
			{
				body.activate();
			}
			Ok(())
		};
		self.guarded(|| {
			self.active.query(shape, hooks, touch)?;
			self.statics.query(shape, hooks, touch)
		})
	}

	/// Calls `f` with each shape at a point.
	pub fn point_query<H: Hooks>(
		&self,
		p: Vect,
		layers: u32,
		group: u32,
		hooks: &H,
		mut f: impl FnMut(&Rc<Shape>) -> Result<(), H::Error>,
	) -> Result<(), H::Error> {
		let mut at = |shape: &Rc<Shape>| {
			hooks.tick(shape.kind.corners())?;
			if seen(shape, layers, group) && shape.contains(p) {
				f(shape)?;
			}
			Ok(())
		};
		self.guarded(|| {
			self.active.point_query(p, &mut at)?;
			self.statics.point_query(p, &mut at)
		})
	}

	/// Calls `f` with each shape that a segment meets.
	pub fn segment_query<H: Hooks>(
		&self,
		(a, b): (Vect, Vect),
		layers: u32,
		group: u32,
		hooks: &H,
		mut f: impl FnMut(Hit) -> Result<(), H::Error>,
	) -> Result<(), H::Error> {
		let mut at = |shape: &Rc<Shape>| {
			hooks.tick(shape.kind.corners())?;
			if seen(shape, layers, group)
				&& let Some(hit) = shape.segment_query(a, b)
			{
				f(hit)?;
			}
			Ok(1.0)
		};
		self.guarded(|| {
			self.statics.segment_query((a, b), 1.0, hooks, &mut at)?;
			self.active.segment_query((a, b), 1.0, hooks, &mut at)
		})
	}

	/// The first shape that a segment meets, sensors left out.
	pub fn segment_query_first<H: Hooks>(
		&self,
		(a, b): (Vect, Vect),
		layers: u32,
		group: u32,
		hooks: &H,
	) -> Result<Option<Hit>, H::Error> {
		let mut first: Option<Hit> = None;
		for grid in [&self.statics, &self.active] {
			let until = first.as_ref().map_or(1.0, |h| h.t);
			grid.segment_query((a, b), until, hooks, |shape| {
				hooks.tick(shape.kind.corners())?;
				let best = first.as_ref().map_or(1.0, |h| h.t);
				if seen(shape, layers, group)
					&& !shape.sensor.get()
					&& let Some(hit) = shape.segment_query(a, b)
					&& hit.t < best
				{
					first = Some(hit);
				}
				Ok(first.as_ref().map_or(1.0, |h| h.t))
			})?;
		}
		Ok(first)
	}

	/// Moves the time on by `dt`. Inside a step or a query of the same space it does nothing.
	pub fn step<H: Hooks>(self: &Rc<Space>, dt: f64, hooks: &H) -> Result<(), H::Error> {
		if dt == 0.0 || self.is_locked() || self.stepping.replace(true) {
			return Ok(());
		}
		let result = self.run_step(dt, hooks);
		if result.is_err() {
			self.locked.set(1);
			self.unlock();
			self.active.rehash();
		}
		self.stamp.set(self.stamp.get().wrapping_add(1));
		self.stepping.set(false);
		result
	}

	fn run_step<H: Hooks>(self: &Rc<Space>, dt: f64, hooks: &H) -> Result<(), H::Error> {
		let dt_inv = 1.0 / dt;
		self.arbiters.borrow_mut().clear();

		self.each_body(hooks, |body| {
			if body.position_hook.get() {
				return hooks.position(body, dt);
			}
			body.update_position(dt);
			Ok(())
		})?;
		self.active.each(|shape| {
			hooks.tick(shape.kind.corners())?;
			shape.update();
			Ok(())
		})?;

		self.lock();
		self.fresh_buffer(hooks)?;
		if !self.statics.is_empty() {
			self.active
				.each(|shape| self.statics.query(shape, hooks, |other| self.meet(shape, other, hooks)))?;
		}
		self.active.query_rehash(hooks, |a, b| self.meet(a, b, hooks))?;
		self.unlock();

		if self.sleep_time_threshold.get() != f64::INFINITY {
			self.process_components(dt);
		}
		self.filter_contacts(hooks)?;

		for arb in self.arbiters.borrow().iter() {
			arb.pre_step(dt_inv);
		}
		for c in self.constraints.borrow().iter() {
			c.pre_step(dt, dt_inv);
		}
		self.solve(self.elastic_iterations.get(), 1.0, hooks)?;

		let damping = (1.0 / self.damping.get()).powf(-dt);
		self.each_body(hooks, |body| {
			let gravity = self.gravity.get();
			if body.velocity_hook.get() {
				return hooks.velocity(body, gravity, damping, dt);
			}
			body.update_velocity(gravity, damping, dt);
			Ok(())
		})?;
		for arb in self.arbiters.borrow().iter() {
			arb.apply_cached_impulse();
		}
		let elastic = if self.elastic_iterations.get() == 0 { 1.0 } else { 0.0 };
		self.solve(self.iterations.get(), elastic, hooks)?;

		self.lock();
		for arb in self.arbiters.borrow().iter() {
			if let Some(types) = arb.handler.get() {
				hooks.post_solve(types, arb)?;
			}
			arb.state.set(State::Normal);
		}
		self.unlock();
		Ok(())
	}

	/// Calls `f` with each moving body. `f` may add and remove bodies.
	fn each_body<H: Hooks>(
		&self,
		hooks: &H,
		mut f: impl FnMut(&Rc<Body>) -> Result<(), H::Error>,
	) -> Result<(), H::Error> {
		let at = |i: usize| self.bodies.borrow().get(i).cloned();
		let mut i = 0;
		while let Some(body) = at(i) {
			hooks.tick(1)?;
			f(&body)?;
			i += 1;
		}
		Ok(())
	}

	fn solve<H: Hooks>(&self, turns: i32, elastic: f64, hooks: &H) -> Result<(), H::Error> {
		let (arbiters, constraints) = (self.arbiters.borrow(), self.constraints.borrow());
		for _ in 0..turns {
			hooks.tick(1 + arbiters.len() + constraints.len())?;
			for arb in arbiters.iter() {
				arb.apply_impulse(elastic);
			}
			for c in constraints.iter() {
				c.apply_impulse();
			}
		}
		Ok(())
	}

	/// Starts a buffer for contact points: the oldest one, when nobody needs its points any more.
	fn fresh_buffer<H: Hooks>(&self, hooks: &H) -> Result<(), H::Error> {
		let mut buffers = self.buffers.borrow_mut();
		let stamp = self.stamp.get();
		let old = buffers
			.front()
			.is_some_and(|b| stamp.wrapping_sub(b.stamp.get()) > PERSISTENCE);
		let buffer = if old {
			buffers.pop_front()
		} else {
			Buffer::new(&self.budget)
		};
		let buffer = buffer.ok_or_else(|| hooks.full())?;
		buffer.used.set(0);
		buffer.stamp.set(stamp);
		buffers.push_back(buffer);
		Ok(())
	}

	fn newest_buffer(&self) -> Option<Rc<Buffer>> {
		self.buffers.borrow().back().cloned()
	}

	/// Two shapes share a cell: finds out whether they touch, and asks the handler.
	fn meet<H: Hooks>(&self, a: &Rc<Shape>, b: &Rc<Shape>, hooks: &H) -> Result<(), H::Error> {
		hooks.tick(1)?;
		if !a.bb().intersects(b.bb())
			|| (a.group.get() != 0 && a.group.get() == b.group.get())
			|| a.layers.get() & b.layers.get() == 0
		{
			return Ok(());
		}
		let (a, b) = in_order(a, b);
		let (Some(body_a), Some(body_b)) = (a.body(), b.body()) else {
			return Ok(());
		};
		if Rc::ptr_eq(body_a, body_b) {
			return Ok(());
		}
		let types = sorted(a.collision_type.get(), b.collision_type.get());
		let handler = self.handlers.borrow().get(&types).copied();
		let sensor = a.sensor.get() || b.sensor.get();
		if sensor && handler.is_none() {
			return Ok(());
		}

		if self.newest_buffer().is_none_or(|b| b.is_full()) {
			self.fresh_buffer(hooks)?;
		}
		let Some(buffer) = self.newest_buffer() else {
			return Ok(());
		};
		hooks.tick(work(a, b))?;
		let start = buffer.used.get();
		let n = collision::collide(a, b, &buffer.contacts[start..start + MAX_CONTACTS]);
		if n == 0 {
			return Ok(());
		}
		buffer.used.set(start + n);

		let (side_a, side_b) = ((a, body_a), (b, body_b));
		let key = sorted(a.id, b.id);
		let known = self.contacts.borrow().get(&key).cloned();
		let arb = match known {
			Some(arb) => arb,
			None => {
				let arb = Arbiter::new(&self.budget, side_a, side_b).ok_or_else(|| hooks.full())?;
				self.contacts.borrow_mut().insert(key, arb.clone());
				arb
			}
		};
		arb.update((buffer.clone(), start, n), handler, side_a, side_b);
		arb.stamp.set(self.stamp.get());

		let mut solve = !sensor;
		if let Some(types) = handler {
			if arb.state.get() == State::First && !hooks.begin(types, &arb)? {
				arb.state.set(State::Ignore);
			}
			solve = arb.state.get() != State::Ignore && hooks.pre_solve(types, &arb)? && solve;
		}
		if solve && arb.state.get() != State::Ignore {
			self.arbiters.borrow_mut().push(arb);
		} else {
			buffer.used.set(start);
			arb.forget_contacts();
			if arb.state.get() != State::Ignore {
				arb.state.set(State::Normal);
			}
		}
		Ok(())
	}

	/// Tells the handlers which pairs parted, and forgets old pairs.
	fn filter_contacts<H: Hooks>(&self, hooks: &H) -> Result<(), H::Error> {
		let may_sleep = self.sleep_time_threshold.get() != f64::INFINITY;
		let idle = |b: &Rc<Body>| b.is_static() || b.is_sleeping();
		// A copy, because a handler may remove shapes and their pairs.
		let pairs: Vec<_> = self.contacts.borrow().iter().map(|(k, a)| (*k, a.clone())).collect();
		for (key, arb) in pairs {
			hooks.tick(1)?;
			if may_sleep {
				let (a, b) = arb.pair();
				if idle(&a) && idle(&b) {
					arb.state.set(State::Sleep);
					continue;
				} else if arb.state.get() == State::Sleep {
					arb.state.set(State::Normal);
				}
			}
			let age = self.stamp.get().wrapping_sub(arb.stamp.get());
			if age >= 1 {
				self.part(&arb, hooks)?;
			}
			if age >= PERSISTENCE {
				arb.forget_contacts();
				self.contacts.borrow_mut().remove(&key);
			}
		}
		Ok(())
	}

	/// Finds the bodies that hang together and puts those to sleep that were idle long enough.
	fn process_components(self: &Rc<Space>, dt: f64) {
		let dv = self.idle_speed_threshold.get();
		let gravity = self.gravity.get();
		let dvsq = if dv == 0.0 {
			gravity.dot(gravity) * dt * dt
		} else {
			dv * dv
		};
		for body in self.bodies.borrow().iter() {
			let limit = if dvsq == 0.0 { 0.0 } else { body.mass() * dvsq };
			let idle = &body.node.idle;
			idle.set(if body.kinetic_energy() > limit {
				0.0
			} else {
				idle.get() + dt
			});
		}

		let mut rogues = Vec::new();
		for arb in self.arbiters.borrow().iter() {
			let (a, b) = arb.pair();
			merge(&a, &b, &mut rogues);
		}
		for c in self.constraints.borrow().iter() {
			let (a, b) = c.bodies_or(&self.static_body);
			merge(a, b, &mut rogues);
		}

		let mut components: Vec<Component> = Vec::new();
		let bodies = self.bodies.take();
		for body in bodies.iter().chain(&rogues) {
			if body.node.listed.get() {
				continue;
			}
			let root = body.root();
			if !root.node.listed.replace(true) {
				root.node.slot.set(components.len());
				components.push(Component {
					root: root.clone(),
					rest: Vec::new(),
				});
			}
			if !Rc::ptr_eq(&root, body)
				&& let Some(c) = components.get_mut(root.node.slot.get())
			{
				body.node.listed.set(true);
				c.rest.push(body.clone());
			}
		}

		let threshold = self.sleep_time_threshold.get();
		for component in components {
			if component.bodies().any(|b| b.node.idle.get() < threshold) {
				for body in component.bodies() {
					body.node.reset(body.node.idle.get());
					if !body.is_rogue() {
						self.bodies.borrow_mut().push(body.clone());
					}
				}
			} else {
				for body in component.bodies() {
					body.each_shape(|shape| {
						self.active.remove(shape);
						self.statics.insert(shape);
					});
					body.node.asleep_in.replace(Rc::downgrade(self));
				}
				self.keep_asleep(component);
			}
		}
	}
}

impl Drop for Space {
	fn drop(&mut self) {
		for component in self.sleeping.take() {
			for body in component.bodies() {
				body.node.reset(0.0);
			}
		}
	}
}

/// Links the bodies of a pair, unless one of them never moves.
fn merge(a: &Rc<Body>, b: &Rc<Body>, rogues: &mut Vec<Rc<Body>>) {
	if a.is_static() || b.is_static() {
		return;
	}
	let (a_root, b_root) = (a.root(), b.root());
	match (a_root.is_sleeping(), b_root.is_sleeping()) {
		(true, true) => return,
		(false, false) => {}
		_ => {
			a_root.activate();
			b_root.activate();
		}
	}
	for (rogue, other) in [(a, b), (b, a)] {
		if rogue.is_rogue() {
			rogues.push(rogue.clone());
			other.node.idle.set(0.0);
		}
	}
	let (rank_a, rank_b) = (a_root.node.rank.get(), b_root.node.rank.get());
	if rank_a < rank_b {
		a_root.node.parent.replace(Some(b_root));
	} else if !Rc::ptr_eq(&a_root, &b_root) {
		if rank_a == rank_b {
			a_root.node.rank.set(rank_a + 1);
		}
		b_root.node.parent.replace(Some(a_root));
	}
}

fn in_order<'a>(a: &'a Rc<Shape>, b: &'a Rc<Shape>) -> (&'a Rc<Shape>, &'a Rc<Shape>) {
	if a.kind.rank() > b.kind.rank() { (b, a) } else { (a, b) }
}

/// How much work the test of two shapes is.
fn work(a: &Shape, b: &Shape) -> usize {
	1 + a.kind.corners() * b.kind.corners() / 16
}

fn seen(shape: &Shape, layers: u32, group: u32) -> bool {
	(shape.group.get() == 0 || shape.group.get() != group) && shape.layers.get() & layers != 0
}
