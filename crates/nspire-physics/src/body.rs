//! Bodies: mass, place and speed.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::budget::{Budget, Charge};
use crate::shape::Shape;
use crate::space::Space;
use crate::vect::{Vect, clamp};

/// A rigid body. Set the fields freely; [`Body::activate`] first wakes a sleeping one.
#[derive(Debug)]
pub struct Body {
	m: Cell<f64>,
	pub(crate) m_inv: Cell<f64>,
	i: Cell<f64>,
	pub(crate) i_inv: Cell<f64>,
	/// Place of the centre of gravity.
	pub p: Cell<Vect>,
	/// Speed.
	pub v: Cell<Vect>,
	/// Force.
	pub f: Cell<Vect>,
	pub(crate) a: Cell<f64>,
	/// Angular speed in radians.
	pub w: Cell<f64>,
	/// Torque.
	pub t: Cell<f64>,
	rot: Cell<Vect>,
	/// The highest speed.
	pub v_limit: Cell<f64>,
	/// The highest angular speed.
	pub w_limit: Cell<f64>,
	pub(crate) v_bias: Cell<Vect>,
	pub(crate) w_bias: Cell<f64>,
	/// A step calls `Hooks::velocity` in place of [`Body::update_velocity`].
	pub velocity_hook: Cell<bool>,
	/// A step calls `Hooks::position` in place of [`Body::update_position`].
	pub position_hook: Cell<bool>,
	/// The space it was added to; dead for a rogue body.
	pub(crate) space: RefCell<Weak<Space>>,
	/// Its shapes that are in a space, the newest last.
	pub(crate) shapes: RefCell<Vec<Weak<Shape>>>,
	pub(crate) node: Node,
	_charge: Option<Charge>,
}

/// The body's place in the graph of bodies that touch, for sleep.
#[derive(Debug, Default)]
pub(crate) struct Node {
	pub parent: RefCell<Option<Rc<Body>>>,
	/// It is in the list of a component: during a step any, otherwise a sleeping one.
	pub listed: Cell<bool>,
	pub rank: Cell<u32>,
	pub idle: Cell<f64>,
	/// The space that holds the component it sleeps in.
	pub asleep_in: RefCell<Weak<Space>>,
	/// Of a root: the place of its component in the list.
	pub slot: Cell<usize>,
}

impl Node {
	pub(crate) fn reset(&self, idle: f64) {
		self.parent.replace(None);
		self.listed.set(false);
		self.rank.set(0);
		self.idle.set(idle);
	}
}

impl Body {
	/// A body with this mass and moment of inertia; `None` when the budget is used up.
	pub fn new(budget: &Rc<Budget>, mass: f64, moment: f64) -> Option<Rc<Body>> {
		let charge = Charge::new(budget, size_of::<Body>())?;
		Some(Rc::new(Body::with(mass, moment, Some(charge))))
	}

	pub(crate) fn new_static() -> Rc<Body> {
		let b = Body::with(f64::INFINITY, f64::INFINITY, None);
		b.node.idle.set(f64::INFINITY);
		Rc::new(b)
	}

	fn with(mass: f64, moment: f64, charge: Option<Charge>) -> Body {
		Body {
			m: Cell::new(mass),
			m_inv: Cell::new(1.0 / mass),
			i: Cell::new(moment),
			i_inv: Cell::new(1.0 / moment),
			p: Cell::default(),
			v: Cell::default(),
			f: Cell::default(),
			a: Cell::default(),
			w: Cell::default(),
			t: Cell::default(),
			rot: Cell::new(Vect::for_angle(0.0)),
			v_limit: Cell::new(f64::INFINITY),
			w_limit: Cell::new(f64::INFINITY),
			v_bias: Cell::default(),
			w_bias: Cell::default(),
			velocity_hook: Cell::default(),
			position_hook: Cell::default(),
			space: RefCell::default(),
			shapes: RefCell::default(),
			node: Node::default(),
			_charge: charge,
		}
	}

	/// The mass.
	pub fn mass(&self) -> f64 {
		self.m.get()
	}

	/// Changes the mass.
	pub fn set_mass(&self, mass: f64) {
		self.m.set(mass);
		self.m_inv.set(1.0 / mass);
	}

	/// The moment of inertia.
	pub fn moment(&self) -> f64 {
		self.i.get()
	}

	/// Changes the moment of inertia.
	pub fn set_moment(&self, moment: f64) {
		self.i.set(moment);
		self.i_inv.set(1.0 / moment);
	}

	/// The angle in radians.
	pub fn angle(&self) -> f64 {
		self.a.get()
	}

	/// Turns the body to an angle in radians.
	pub fn set_angle(&self, a: f64) {
		self.a.set(a);
		self.rot.set(Vect::for_angle(a));
	}

	/// The unit vector of the angle.
	pub fn rot(&self) -> Vect {
		self.rot.get()
	}

	/// The usual change of the speed in a step of `dt`.
	pub fn update_velocity(&self, gravity: Vect, damping: f64, dt: f64) {
		let v = self.v.get() * damping + (gravity + self.f.get() * self.m_inv.get()) * dt;
		self.v.set(v.clamp(self.v_limit.get()));
		let limit = self.w_limit.get();
		let w = self.w.get() * damping + self.t.get() * self.i_inv.get() * dt;
		self.w.set(clamp(w, -limit, limit));
	}

	/// The usual change of the place in a step of `dt`.
	pub fn update_position(&self, dt: f64) {
		self.p.set(self.p.get() + (self.v.get() + self.v_bias.get()) * dt);
		self.set_angle(self.a.get() + (self.w.get() + self.w_bias.get()) * dt);
		self.v_bias.set(Vect::ZERO);
		self.w_bias.set(0.0);
	}

	/// Takes force and torque away.
	pub fn reset_forces(&self) {
		self.f.set(Vect::ZERO);
		self.t.set(0.0);
	}

	/// Adds a force that acts at `r` from the centre of gravity.
	pub fn apply_force(&self, force: Vect, r: Vect) {
		self.f.set(self.f.get() + force);
		self.t.set(self.t.get() + r.cross(force));
	}

	/// Changes the speed by an impulse at `r` from the centre of gravity.
	pub fn apply_impulse(&self, j: Vect, r: Vect) {
		self.v.set(self.v.get() + j * self.m_inv.get());
		self.w.set(self.w.get() + self.i_inv.get() * r.cross(j));
	}

	pub(crate) fn apply_bias_impulse(&self, j: Vect, r: Vect) {
		self.v_bias.set(self.v_bias.get() + j * self.m_inv.get());
		self.w_bias.set(self.w_bias.get() + self.i_inv.get() * r.cross(j));
	}

	/// The place in the world of a point of the body.
	pub fn local_to_world(&self, p: Vect) -> Vect {
		self.p.get() + p.rotate(self.rot.get())
	}

	/// The point of the body at a place in the world.
	pub fn world_to_local(&self, p: Vect) -> Vect {
		(p - self.p.get()).unrotate(self.rot.get())
	}

	/// Twice the kinetic energy, as the original counts it.
	pub fn kinetic_energy(&self) -> f64 {
		// A static body has an infinite mass: 0 · ∞ is not a number.
		let part = |square: f64, mass: f64| if square == 0.0 { 0.0 } else { square * mass };
		let w = self.w.get();
		part(self.v.get().length_sq(), self.m.get()) + part(w * w, self.i.get())
	}

	/// Whether the body is in no space.
	pub fn is_rogue(&self) -> bool {
		self.space.borrow().strong_count() == 0
	}

	/// The space it was added to.
	pub fn space(&self) -> Option<Rc<Space>> {
		self.space.borrow().upgrade()
	}

	/// Whether it is the body of a space that never moves.
	pub fn is_static(&self) -> bool {
		self.node.idle.get() == f64::INFINITY
	}

	/// Whether it sleeps.
	pub fn is_sleeping(&self) -> bool {
		self.node.listed.get()
	}

	/// Wakes the body and all that sleep with it.
	pub fn activate(self: &Rc<Body>) {
		let root = self.root();
		if root.is_sleeping() {
			let space = root.node.asleep_in.borrow().upgrade();
			if let Some(space) = space {
				space.wake(&root);
			}
		}
	}

	/// The body that stands for its component.
	pub(crate) fn root(self: &Rc<Body>) -> Rc<Body> {
		let mut root = self.clone();
		loop {
			let up = root.node.parent.borrow().clone();
			match up {
				Some(p) => root = p,
				None => break,
			}
		}
		// The next search is short.
		let mut b = self.clone();
		while !Rc::ptr_eq(&b, &root) {
			let up = b.node.parent.replace(Some(root.clone()));
			match up {
				Some(p) => b = p,
				None => break,
			}
		}
		root
	}

	/// Its shapes in a space, the newest first.
	pub(crate) fn each_shape(&self, mut f: impl FnMut(&Rc<Shape>)) {
		let shapes: Vec<_> = self.shapes.borrow().iter().rev().filter_map(Weak::upgrade).collect();
		shapes.iter().for_each(&mut f);
	}
}
