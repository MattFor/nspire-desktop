//! Pairs of shapes that touch, and the impulses between them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::body::Body;
use crate::budget::{Budget, Charge};
use crate::collision::{MAX_CONTACTS, SLOP};
use crate::shape::Shape;
use crate::vect::{Vect, clamp, max, min, v};

/// How fast shapes that sank into each other part.
const BIAS_COEF: f64 = 0.1_f32 as f64;

/// A contact point.
#[derive(Debug, Default)]
pub(crate) struct Contact {
	p: Cell<Vect>,
	n: Cell<Vect>,
	dist: Cell<f64>,
	r1: Cell<Vect>,
	r2: Cell<Vect>,
	n_mass: Cell<f64>,
	t_mass: Cell<f64>,
	bounce: Cell<f64>,
	jn: Cell<f64>,
	jt: Cell<f64>,
	j_bias: Cell<f64>,
	bias: Cell<f64>,
	hash: Cell<u32>,
}

impl Contact {
	pub(crate) fn init(&self, p: Vect, n: Vect, dist: f64, hash: u32) {
		self.p.set(p);
		self.n.set(n);
		self.dist.set(dist);
		self.jn.set(0.0);
		self.jt.set(0.0);
		self.j_bias.set(0.0);
		self.hash.set(hash);
	}
}

/// Contacts of one step.
#[derive(Debug)]
pub(crate) struct Buffer {
	pub contacts: Box<[Contact]>,
	pub used: Cell<usize>,
	pub stamp: Cell<u32>,
	_charge: Charge,
}

impl Buffer {
	/// As many as fit in the 32 KB of the original.
	const LEN: usize = 240;

	pub(crate) fn new(budget: &Rc<Budget>) -> Option<Rc<Buffer>> {
		let charge = Charge::new(budget, Buffer::LEN * size_of::<Contact>())?;
		Some(Rc::new(Buffer {
			contacts: (0..Buffer::LEN).map(|_| Contact::default()).collect(),
			used: Cell::new(0),
			stamp: Cell::new(0),
			_charge: charge,
		}))
	}

	pub(crate) fn is_full(&self) -> bool {
		self.used.get() + MAX_CONTACTS > Buffer::LEN
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
	Normal,
	First,
	Ignore,
	Sleep,
	Cached,
}

#[derive(Debug)]
struct Side {
	shape: Rc<Shape>,
	body: Rc<Body>,
}

#[derive(Debug, Default)]
struct Contacts {
	buffer: Option<Rc<Buffer>>,
	start: usize,
	n: usize,
}

impl Contacts {
	fn all(&self) -> &[Contact] {
		match &self.buffer {
			Some(b) => &b.contacts[self.start..self.start + self.n],
			None => &[],
		}
	}
}

/// Two shapes that touch.
#[derive(Debug)]
pub struct Arbiter {
	sides: RefCell<(Side, Side)>,
	contacts: RefCell<Contacts>,
	/// Elasticity of the pair; a handler may change it.
	pub e: Cell<f64>,
	/// Friction of the pair; a handler may change it.
	pub u: Cell<f64>,
	surface_vr: Cell<Vect>,
	pub(crate) stamp: Cell<u32>,
	pub(crate) state: Cell<State>,
	/// The types of its handler, in the handler's order.
	pub(crate) handler: Cell<Option<(u32, u32)>>,
	swapped: Cell<bool>,
	_charge: Charge,
}

impl Arbiter {
	pub(crate) fn new(
		budget: &Rc<Budget>,
		a: (&Rc<Shape>, &Rc<Body>),
		b: (&Rc<Shape>, &Rc<Body>),
	) -> Option<Rc<Arbiter>> {
		let charge = Charge::new(budget, size_of::<Arbiter>())?;
		Some(Rc::new(Arbiter {
			sides: RefCell::new((side(a), side(b))),
			contacts: RefCell::default(),
			e: Cell::default(),
			u: Cell::default(),
			surface_vr: Cell::default(),
			stamp: Cell::default(),
			state: Cell::new(State::First),
			handler: Cell::default(),
			swapped: Cell::default(),
			_charge: charge,
		}))
	}

	/// Takes the contacts of a new step and keeps the impulses of those it knows.
	pub(crate) fn update(
		&self,
		(buffer, start, n): (Rc<Buffer>, usize, usize),
		handler: Option<(u32, u32)>,
		a: (&Rc<Shape>, &Rc<Body>),
		b: (&Rc<Shape>, &Rc<Body>),
	) {
		let new = Contacts {
			buffer: Some(buffer),
			start,
			n,
		};
		for old in self.contacts.borrow().all() {
			for c in new.all() {
				if c.hash == old.hash {
					c.jn.set(old.jn.get());
					c.jt.set(old.jt.get());
				}
			}
		}
		self.contacts.replace(new);
		self.handler.set(handler);
		self.swapped
			.set(handler.is_some_and(|(first, _)| a.0.collision_type.get() != first));
		self.e.set(a.0.e.get() * b.0.e.get());
		self.u.set(a.0.u.get() * b.0.u.get());
		self.surface_vr.set(a.0.surface_v.get() - b.0.surface_v.get());
		self.sides.replace((side(a), side(b)));
		if self.state.get() == State::Cached {
			self.state.set(State::First);
		}
	}

	pub(crate) fn forget_contacts(&self) {
		self.contacts.take();
	}

	pub(crate) fn has(&self, shape: &Rc<Shape>) -> bool {
		let s = self.sides.borrow();
		Rc::ptr_eq(&s.0.shape, shape) || Rc::ptr_eq(&s.1.shape, shape)
	}

	/// The bodies, whatever the handler's order.
	pub(crate) fn pair(&self) -> (Rc<Body>, Rc<Body>) {
		let s = self.sides.borrow();
		(s.0.body.clone(), s.1.body.clone())
	}

	/// The shapes, in the order of the handler's collision types.
	pub fn shapes(&self) -> (Rc<Shape>, Rc<Shape>) {
		let s = self.sides.borrow();
		let (a, b) = (s.0.shape.clone(), s.1.shape.clone());
		if self.swapped.get() { (b, a) } else { (a, b) }
	}

	/// The bodies, in the order of the handler's collision types.
	pub fn bodies(&self) -> (Rc<Body>, Rc<Body>) {
		let (a, b) = self.pair();
		if self.swapped.get() { (b, a) } else { (a, b) }
	}

	/// Whether the shapes began to touch in this step.
	pub fn is_first_contact(&self) -> bool {
		self.state.get() == State::First
	}

	/// The number of contact points.
	pub fn count(&self) -> usize {
		self.contacts.borrow().n
	}

	/// Place, normal and depth of the contact point `i`, from 0.
	pub fn contact(&self, i: usize) -> Option<(Vect, Vect, f64)> {
		let contacts = self.contacts.borrow();
		let c = contacts.all().get(i)?;
		let n = c.n.get();
		Some((c.p.get(), if self.swapped.get() { -n } else { n }, c.dist.get()))
	}

	/// The sum of the impulses, with friction or without.
	pub fn total_impulse(&self, friction: bool) -> Vect {
		let sum = self.contacts.borrow().all().iter().fold(Vect::ZERO, |sum, c| {
			sum + if friction {
				c.n.get().rotate(v(c.jn.get(), c.jt.get()))
			} else {
				c.n.get() * c.jn.get()
			}
		});
		if self.swapped.get() { -sum } else { sum }
	}

	pub(crate) fn pre_step(&self, dt_inv: f64) {
		let s = self.sides.borrow();
		let (a, b) = (&*s.0.body, &*s.1.body);
		for c in self.contacts.borrow().all() {
			let (r1, r2, n) = (c.p.get() - a.p.get(), c.p.get() - b.p.get(), c.n.get());
			c.r1.set(r1);
			c.r2.set(r2);
			c.n_mass.set(mass(k_scalar(a, b, r1, r2, n)));
			c.t_mass.set(mass(k_scalar(a, b, r1, r2, n.perp())));
			c.bias.set(-BIAS_COEF * dt_inv * min(0.0, c.dist.get() + SLOP));
			c.j_bias.set(0.0);
			c.bounce.set(relative_velocity(a, b, r1, r2).dot(n) * self.e.get());
		}
	}

	pub(crate) fn apply_cached_impulse(&self) {
		let s = self.sides.borrow();
		let (sa, sb) = (&*s.0.shape, &*s.1.shape);
		self.u.set(sa.u.get() * sb.u.get());
		self.surface_vr.set(sb.surface_v.get() - sa.surface_v.get());
		for c in self.contacts.borrow().all() {
			let j = c.n.get().rotate(v(c.jn.get(), c.jt.get()));
			apply_impulses(&s.0.body, &s.1.body, c.r1.get(), c.r2.get(), j);
		}
	}

	pub(crate) fn apply_impulse(&self, elastic: f64) {
		let s = self.sides.borrow();
		let (a, b) = (&*s.0.body, &*s.1.body);
		for c in self.contacts.borrow().all() {
			let (n, r1, r2) = (c.n.get(), c.r1.get(), c.r2.get());

			let vb1 = a.v_bias.get() + r1.perp() * a.w_bias.get();
			let vb2 = b.v_bias.get() + r2.perp() * b.w_bias.get();
			let vbn = (vb2 - vb1).dot(n);
			let old = c.j_bias.get();
			c.j_bias.set(max(old + (c.bias.get() - vbn) * c.n_mass.get(), 0.0));
			let j = n * (c.j_bias.get() - old);
			a.apply_bias_impulse(-j, r1);
			b.apply_bias_impulse(j, r2);

			let vr = relative_velocity(a, b, r1, r2);
			let vrn = vr.dot(n);
			let old = c.jn.get();
			c.jn.set(max(old + -(c.bounce.get() * elastic + vrn) * c.n_mass.get(), 0.0));
			let jn = c.jn.get() - old;

			let vrt = (vr + self.surface_vr.get()).dot(n.perp());
			let limit = self.u.get() * c.jn.get();
			let old = c.jt.get();
			c.jt.set(clamp(old + -vrt * c.t_mass.get(), -limit, limit));
			let jt = c.jt.get() - old;

			apply_impulses(a, b, r1, r2, n.rotate(v(jn, jt)));
		}
	}
}

fn side((shape, body): (&Rc<Shape>, &Rc<Body>)) -> Side {
	Side {
		shape: shape.clone(),
		body: body.clone(),
	}
}

/// The inverse; nothing for two bodies that cannot move, where the original makes them "not a number".
pub(crate) fn mass(inverse: f64) -> f64 {
	if inverse == 0.0 { 0.0 } else { 1.0 / inverse }
}

pub(crate) fn relative_velocity(a: &Body, b: &Body, r1: Vect, r2: Vect) -> Vect {
	let v1 = a.v.get() + r1.perp() * a.w.get();
	let v2 = b.v.get() + r2.perp() * b.w.get();
	v2 - v1
}

pub(crate) fn apply_impulses(a: &Body, b: &Body, r1: Vect, r2: Vect, j: Vect) {
	a.apply_impulse(-j, r1);
	b.apply_impulse(j, r2);
}

pub(crate) fn k_scalar(a: &Body, b: &Body, r1: Vect, r2: Vect, n: Vect) -> f64 {
	let (r1cn, r2cn) = (r1.cross(n), r2.cross(n));
	a.m_inv.get() + b.m_inv.get() + a.i_inv.get() * r1cn * r1cn + b.i_inv.get() * r2cn * r2cn
}
