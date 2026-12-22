//! Joints, springs and motors between two bodies.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use crate::arbiter::{apply_impulses, k_scalar, mass, relative_velocity};
use crate::body::Body;
use crate::budget::{Budget, Charge};
use crate::vect::{Vect, clamp, or_infinity, v};

type Num = Cell<f64>;
type Vec2 = Cell<Vect>;

/// What a constraint does, with the values a script may change.
#[derive(Debug)]
#[allow(missing_docs)]
pub enum Kind {
	/// Keeps two anchors at a fixed distance.
	Pin { anchr1: Vec2, anchr2: Vec2, dist: Num },
	/// Keeps two anchors within a range of distances.
	Slide {
		anchr1: Vec2,
		anchr2: Vec2,
		min: Num,
		max: Num,
	},
	/// Holds two anchors together.
	Pivot { anchr1: Vec2, anchr2: Vec2 },
	/// Holds an anchor of the second body on a line of the first.
	Groove {
		groove_a: Vec2,
		groove_b: Vec2,
		anchr2: Vec2,
	},
	/// A spring between two anchors.
	Spring {
		anchr1: Vec2,
		anchr2: Vec2,
		rest_length: Num,
		stiffness: Num,
		damping: Num,
	},
	/// A spring that turns.
	RotarySpring {
		rest_angle: Num,
		stiffness: Num,
		damping: Num,
	},
	/// Keeps the angle between the bodies within a range.
	RotaryLimit { min: Num, max: Num },
	/// Turns one way only, in clicks.
	Ratchet { angle: Num, phase: Num, ratchet: Num },
	/// Keeps a ratio of the angles.
	Gear { phase: Num, ratio: Num },
	/// Turns the bodies against each other.
	Motor { rate: Num },
}

/// What the solver works out in a step and what it carries to the next.
#[derive(Debug, Default)]
struct Work {
	r1: Vec2,
	r2: Vec2,
	n: Vec2,
	k1: Vec2,
	k2: Vec2,
	bias_v: Vec2,
	/// Impulse so far of a joint with two directions.
	jv: Vec2,
	mass: Num,
	bias: Num,
	/// Impulse so far of a joint with one direction.
	j: Num,
	j_max: Num,
	/// The part of the speed that a spring's damping takes away in a step.
	coef: Num,
	target: Num,
	clamp: Num,
}

/// A constraint between two bodies.
#[derive(Debug)]
pub struct Constraint {
	a: OnceCell<Rc<Body>>,
	b: OnceCell<Rc<Body>>,
	/// The highest force.
	pub max_force: Cell<f64>,
	/// The part of an error that a step takes back.
	pub bias_coef: Cell<f64>,
	/// The highest speed at which an error is taken back.
	pub max_bias: Cell<f64>,
	/// What it does.
	pub kind: Kind,
	work: Work,
	_charge: Charge,
}

impl Constraint {
	/// A constraint; a missing body is the static body of the space it is added to. `None` when the budget is used up.
	pub fn new(budget: &Rc<Budget>, a: Option<Rc<Body>>, b: Option<Rc<Body>>, kind: Kind) -> Option<Rc<Constraint>> {
		let charge = Charge::new(budget, size_of::<Constraint>())?;
		Some(Rc::new(Constraint {
			a: a.map(OnceCell::from).unwrap_or_default(),
			b: b.map(OnceCell::from).unwrap_or_default(),
			max_force: Cell::new(f64::INFINITY),
			bias_coef: Cell::new(0.1_f32 as f64),
			max_bias: Cell::new(f64::INFINITY),
			kind,
			work: Work::default(),
			_charge: charge,
		}))
	}

	pub(crate) fn bodies_or(&self, fixed: &Rc<Body>) -> (&Rc<Body>, &Rc<Body>) {
		(
			self.a.get_or_init(|| fixed.clone()),
			self.b.get_or_init(|| fixed.clone()),
		)
	}

	/// The impulse of the last step.
	pub fn impulse(&self) -> f64 {
		match self.kind {
			Kind::Pivot { .. } | Kind::Groove { .. } => self.work.jv.get().length(),
			_ => self.work.j.get().abs(),
		}
	}

	/// The normal of a groove joint's line.
	pub fn groove_normal(&self) -> Vect {
		if let Kind::Groove { groove_a, groove_b, .. } = &self.kind {
			(groove_b.get() - groove_a.get()).normalize().perp()
		} else {
			Vect::ZERO
		}
	}

	/// The bodies, when one of them can move.
	fn awake(&self) -> Option<(&Rc<Body>, &Rc<Body>)> {
		let (a, b) = (self.a.get()?, self.b.get()?);
		let idle = |b: &Rc<Body>| b.is_sleeping() || b.is_static();
		(!(idle(a) && idle(b))).then_some((a, b))
	}

	fn limited_bias(&self, bias: f64) -> f64 {
		clamp(bias, -self.max_bias.get(), self.max_bias.get())
	}

	pub(crate) fn pre_step(&self, dt: f64, dt_inv: f64) {
		let Some((a, b)) = self.awake() else {
			return;
		};
		let w = &self.work;
		let j_max = self.max_force.get() * dt;
		let coef = self.bias_coef.get();
		let anchors = |anchr1: &Vec2, anchr2: &Vec2| {
			w.r1.set(anchr1.get().rotate(a.rot()));
			w.r2.set(anchr2.get().rotate(b.rot()));
			(b.p.get() + w.r2.get()) - (a.p.get() + w.r1.get())
		};
		let i_sum = || mass(a.i_inv.get() + b.i_inv.get());
		match &self.kind {
			Kind::Pin { anchr1, anchr2, dist } => {
				let delta = anchors(anchr1, anchr2);
				let now = delta.length();
				w.n.set(delta * (1.0 / or_infinity(now)));
				w.mass.set(mass(k_scalar(a, b, w.r1.get(), w.r2.get(), w.n.get())));
				w.bias.set(self.limited_bias(-coef * dt_inv * (now - dist.get())));
				w.j_max.set(j_max);
				apply_impulses(a, b, w.r1.get(), w.r2.get(), w.n.get() * w.j.get());
			}
			Kind::Slide {
				anchr1,
				anchr2,
				min,
				max,
			} => {
				let delta = anchors(anchr1, anchr2);
				let mut dist = delta.length();
				let mut over = 0.0;
				if dist > max.get() {
					over = dist - max.get();
				} else if dist < min.get() {
					over = min.get() - dist;
					dist = -dist;
				}
				w.n.set(delta * (1.0 / or_infinity(dist)));
				w.mass.set(mass(k_scalar(a, b, w.r1.get(), w.r2.get(), w.n.get())));
				w.bias.set(self.limited_bias(-coef * dt_inv * over));
				w.j_max.set(j_max);
				if w.bias.get() == 0.0 {
					w.j.set(0.0);
				}
				apply_impulses(a, b, w.r1.get(), w.r2.get(), w.n.get() * w.j.get());
			}
			Kind::Pivot { anchr1, anchr2 } => {
				let delta = anchors(anchr1, anchr2);
				self.hold(a, b, delta, dt_inv, j_max);
			}
			Kind::Groove {
				groove_a,
				groove_b,
				anchr2,
			} => {
				let (ta, tb) = (a.local_to_world(groove_a.get()), a.local_to_world(groove_b.get()));
				let n = self.groove_normal().rotate(a.rot());
				let d = ta.dot(n);
				w.n.set(n);
				w.r2.set(anchr2.get().rotate(b.rot()));
				let td = (b.p.get() + w.r2.get()).cross(n);
				let (clamp, at) = if td <= ta.cross(n) {
					(1.0, ta)
				} else if td >= tb.cross(n) {
					(-1.0, tb)
				} else {
					(0.0, n.perp() * -td + n * d)
				};
				w.clamp.set(clamp);
				w.r1.set(at - a.p.get());
				let delta = (b.p.get() + w.r2.get()) - (a.p.get() + w.r1.get());
				self.hold(a, b, delta, dt_inv, j_max);
			}
			Kind::Spring {
				anchr1,
				anchr2,
				rest_length,
				stiffness,
				damping,
			} => {
				let delta = anchors(anchr1, anchr2);
				let dist = delta.length();
				w.n.set(delta * (1.0 / or_infinity(dist)));
				let k = k_scalar(a, b, w.r1.get(), w.r2.get(), w.n.get());
				w.mass.set(mass(k));
				w.target.set(0.0);
				w.coef.set(1.0 - (-damping.get() * dt * k).exp());
				let f = (rest_length.get() - dist) * stiffness.get();
				apply_impulses(a, b, w.r1.get(), w.r2.get(), w.n.get() * (f * dt));
			}
			Kind::RotarySpring {
				rest_angle,
				stiffness,
				damping,
			} => {
				let moment = a.i_inv.get() + b.i_inv.get();
				w.mass.set(mass(moment));
				w.coef.set(1.0 - (-damping.get() * dt * moment).exp());
				turn(a, b, (a.angle() - b.angle() - rest_angle.get()) * stiffness.get() * dt);
			}
			Kind::RotaryLimit { min, max } => {
				let dist = b.angle() - a.angle();
				let over = if dist > max.get() {
					max.get() - dist
				} else if dist < min.get() {
					min.get() - dist
				} else {
					0.0
				};
				self.turn_back(a, b, -coef * dt_inv * over, i_sum(), j_max);
			}
			Kind::Ratchet { angle, phase, ratchet } => {
				let (phase, ratchet) = (phase.get(), ratchet.get());
				let delta = b.angle() - a.angle();
				let diff = angle.get() - delta;
				let mut over = 0.0;
				if diff * ratchet > 0.0 {
					over = diff;
				} else {
					angle.set(((delta - phase) / ratchet).floor() * ratchet + phase);
				}
				self.turn_back(a, b, -coef * dt_inv * over, i_sum(), j_max);
			}
			Kind::Gear { phase, ratio } => {
				let (ratio, ratio_inv) = (ratio.get(), 1.0 / ratio.get());
				w.mass.set(mass(a.i_inv.get() * ratio_inv + ratio * b.i_inv.get()));
				let error = b.angle() * ratio - a.angle() - phase.get();
				w.bias.set(self.limited_bias(-coef * dt_inv * error));
				w.j_max.set(j_max);
				geared(a, b, w.j.get(), ratio_inv);
			}
			Kind::Motor { .. } => {
				w.mass.set(i_sum());
				w.j_max.set(j_max);
				turn(a, b, w.j.get());
			}
		}
	}

	/// The part that pivot and groove joints share.
	fn hold(&self, a: &Body, b: &Body, delta: Vect, dt_inv: f64, j_max: f64) {
		let w = &self.work;
		let (k1, k2) = k_tensor(a, b, w.r1.get(), w.r2.get());
		w.k1.set(k1);
		w.k2.set(k2);
		w.j_max.set(j_max);
		w.bias_v
			.set((delta * (-self.bias_coef.get() * dt_inv)).clamp(self.max_bias.get()));
		apply_impulses(a, b, w.r1.get(), w.r2.get(), w.jv.get());
	}

	/// The part that joints with a limit angle share.
	fn turn_back(&self, a: &Body, b: &Body, bias: f64, i_sum: f64, j_max: f64) {
		let w = &self.work;
		w.mass.set(i_sum);
		w.bias.set(self.limited_bias(bias));
		w.j_max.set(j_max);
		if w.bias.get() == 0.0 {
			w.j.set(0.0);
		}
		turn(a, b, w.j.get());
	}

	pub(crate) fn apply_impulse(&self) {
		let Some((a, b)) = self.awake() else {
			return;
		};
		let w = &self.work;
		let (r1, r2, n) = (w.r1.get(), w.r2.get(), w.n.get());
		let j_max = w.j_max.get();
		// Adds to the impulse so far within its limits and tells the difference.
		let add = |j: f64, low: f64, high: f64| {
			let old = w.j.replace(clamp(w.j.get() + j, low, high));
			w.j.get() - old
		};
		match &self.kind {
			Kind::Pin { .. } => {
				let vrn = relative_velocity(a, b, r1, r2).dot(n);
				let j = add((w.bias.get() - vrn) * w.mass.get(), -j_max, j_max);
				apply_impulses(a, b, r1, r2, n * j);
			}
			Kind::Slide { .. } => {
				if w.bias.get() == 0.0 {
					return;
				}
				let vrn = relative_velocity(a, b, r1, r2).dot(n);
				let j = add((w.bias.get() - vrn) * w.mass.get(), -j_max, 0.0);
				apply_impulses(a, b, r1, r2, n * j);
			}
			Kind::Pivot { .. } | Kind::Groove { .. } => {
				let vr = w.bias_v.get() - relative_velocity(a, b, r1, r2);
				let old = w.jv.get();
				let j = old + v(vr.dot(w.k1.get()), vr.dot(w.k2.get()));
				let free = matches!(self.kind, Kind::Pivot { .. }) || w.clamp.get() * j.cross(n) > 0.0;
				w.jv.set(if free { j } else { j.project(n) }.clamp(j_max));
				apply_impulses(a, b, r1, r2, w.jv.get() - old);
			}
			Kind::Spring { .. } => {
				let vrn = relative_velocity(a, b, r1, r2).dot(n) - w.target.get();
				let damp = -vrn * w.coef.get();
				w.target.set(vrn + damp);
				apply_impulses(a, b, r1, r2, n * (damp * w.mass.get()));
			}
			Kind::RotarySpring { .. } => {
				let wrn = a.w.get() - b.w.get();
				turn(a, b, wrn * w.coef.get() * w.mass.get());
			}
			Kind::RotaryLimit { .. } => {
				if w.bias.get() == 0.0 {
					return;
				}
				let j = -(w.bias.get() + (b.w.get() - a.w.get())) * w.mass.get();
				let (low, high) = if w.bias.get() < 0.0 {
					(0.0, j_max)
				} else {
					(-j_max, 0.0)
				};
				turn(a, b, add(j, low, high));
			}
			Kind::Ratchet { ratchet, .. } => {
				if w.bias.get() == 0.0 {
					return;
				}
				let ratchet = ratchet.get();
				let j = -(w.bias.get() + (b.w.get() - a.w.get())) * w.mass.get();
				let old = w.j.get();
				w.j.set(clamp((old + j) * ratchet, 0.0, j_max * ratchet.abs()) / ratchet);
				turn(a, b, w.j.get() - old);
			}
			Kind::Gear { ratio, .. } => {
				let ratio = ratio.get();
				let wr = b.w.get() * ratio - a.w.get();
				let j = add((w.bias.get() - wr) * w.mass.get(), -j_max, j_max);
				geared(a, b, j, 1.0 / ratio);
			}
			Kind::Motor { rate } => {
				let wr = b.w.get() - a.w.get() + rate.get();
				turn(a, b, add(-wr * w.mass.get(), -j_max, j_max));
			}
		}
	}
}

fn turn(a: &Body, b: &Body, j: f64) {
	a.w.set(a.w.get() - j * a.i_inv.get());
	b.w.set(b.w.get() + j * b.i_inv.get());
}

fn geared(a: &Body, b: &Body, j: f64, ratio_inv: f64) {
	a.w.set(a.w.get() - j * a.i_inv.get() * ratio_inv);
	b.w.set(b.w.get() + j * b.i_inv.get());
}

/// The inverse mass matrix of two anchors.
fn k_tensor(a: &Body, b: &Body, r1: Vect, r2: Vect) -> (Vect, Vect) {
	let m_sum = a.m_inv.get() + b.m_inv.get();
	let (mut k11, mut k12, mut k21, mut k22) = (m_sum, 0.0, 0.0, m_sum);
	for (r, i_inv) in [(r1, a.i_inv.get()), (r2, b.i_inv.get())] {
		let nxy = -r.x * r.y * i_inv;
		k11 += r.y * r.y * i_inv;
		k12 += nxy;
		k21 += nxy;
		k22 += r.x * r.x * i_inv;
	}
	let det_inv = mass(k11 * k22 - k12 * k21);
	(v(k22 * det_inv, -k12 * det_inv), v(-k21 * det_inv, k11 * det_inv))
}
