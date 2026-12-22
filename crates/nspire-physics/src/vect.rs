//! Vectors and bounding boxes.

use std::ops::{Add, Mul, Neg, Sub};

// Not `f64::min` and `f64::max`: with NaN these give the second operand, as the original does.
pub(crate) fn min(a: f64, b: f64) -> f64 {
	if a < b { a } else { b }
}

pub(crate) fn max(a: f64, b: f64) -> f64 {
	if a > b { a } else { b }
}

pub(crate) fn clamp(v: f64, low: f64, high: f64) -> f64 {
	min(max(v, low), high)
}

/// `v`, or infinity for 0: what a length is divided by.
pub(crate) fn or_infinity(v: f64) -> f64 {
	if v == 0.0 { f64::INFINITY } else { v }
}

/// A vector.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vect {
	/// To the right.
	pub x: f64,
	/// Up, or down on a page whose y goes down.
	pub y: f64,
}

/// A vector from its components.
pub(crate) const fn v(x: f64, y: f64) -> Vect {
	Vect { x, y }
}

impl Add for Vect {
	type Output = Vect;
	fn add(self, o: Vect) -> Vect {
		v(self.x + o.x, self.y + o.y)
	}
}

impl Sub for Vect {
	type Output = Vect;
	fn sub(self, o: Vect) -> Vect {
		v(self.x - o.x, self.y - o.y)
	}
}

impl Neg for Vect {
	type Output = Vect;
	fn neg(self) -> Vect {
		v(-self.x, -self.y)
	}
}

impl Mul<f64> for Vect {
	type Output = Vect;
	fn mul(self, s: f64) -> Vect {
		v(self.x * s, self.y * s)
	}
}

impl Vect {
	/// The null vector.
	pub const ZERO: Vect = v(0.0, 0.0);

	/// The unit vector at an angle in radians.
	pub fn for_angle(a: f64) -> Vect {
		v(a.cos(), a.sin())
	}

	/// The angle in radians.
	pub fn angle(self) -> f64 {
		self.y.atan2(self.x)
	}

	/// The scalar product.
	pub fn dot(self, o: Vect) -> f64 {
		self.x * o.x + self.y * o.y
	}

	/// The z component of the vector product.
	pub fn cross(self, o: Vect) -> f64 {
		self.x * o.y - self.y * o.x
	}

	/// The length.
	pub fn length(self) -> f64 {
		self.dot(self).sqrt()
	}

	/// The square of the length.
	pub fn length_sq(self) -> f64 {
		self.dot(self)
	}

	/// The distance to `o`.
	pub fn dist(self, o: Vect) -> f64 {
		(self - o).length()
	}

	/// The square of the distance to `o`.
	pub fn dist_sq(self, o: Vect) -> f64 {
		(self - o).length_sq()
	}

	/// Whether `o` is nearer than `dist`.
	pub fn near(self, o: Vect, dist: f64) -> bool {
		self.dist_sq(o) < dist * dist
	}

	/// Turned by 90 degrees.
	pub fn perp(self) -> Vect {
		v(-self.y, self.x)
	}

	/// Turned by -90 degrees.
	pub fn rperp(self) -> Vect {
		v(self.y, -self.x)
	}

	/// The projection onto `o`.
	pub fn project(self, o: Vect) -> Vect {
		o * (self.dot(o) / o.dot(o))
	}

	/// The product as complex numbers: turned by the angle of a unit vector `o`.
	pub fn rotate(self, o: Vect) -> Vect {
		v(self.x * o.x - self.y * o.y, self.x * o.y + self.y * o.x)
	}

	/// The inverse of [`Vect::rotate`].
	pub fn unrotate(self, o: Vect) -> Vect {
		v(self.x * o.x + self.y * o.y, self.y * o.x - self.x * o.y)
	}

	/// The point at `t` (0 to 1) on the way to `o`.
	pub fn lerp(self, o: Vect, t: f64) -> Vect {
		self * (1.0 - t) + o * t
	}

	/// The point `d` further towards `o`.
	pub fn lerp_const(self, o: Vect, d: f64) -> Vect {
		self + (o - self).clamp(d)
	}

	/// Unit vectors: the one at `t` (0 to 1) of the turn to `o`.
	pub fn slerp(self, o: Vect, t: f64) -> Vect {
		let omega = self.dot(o).acos();
		if omega == 0.0 {
			return self;
		}
		let denom = 1.0 / omega.sin();
		self * (((1.0 - t) * omega).sin() * denom) + o * ((t * omega).sin() * denom)
	}

	/// Unit vectors: turned towards `o` by at most `a` radians.
	pub fn slerp_const(self, o: Vect, a: f64) -> Vect {
		let angle = self.dot(o).acos();
		self.slerp(o, min(a, angle) / angle)
	}

	/// The unit vector of the same direction; not a number for the null vector.
	pub fn normalize(self) -> Vect {
		self * (1.0 / self.length())
	}

	/// The unit vector of the same direction, or the null vector.
	pub fn normalize_safe(self) -> Vect {
		if self == Vect::ZERO {
			Vect::ZERO
		} else {
			self.normalize()
		}
	}

	/// No longer than `len`.
	pub fn clamp(self, len: f64) -> Vect {
		if self.dot(self) > len * len {
			self.normalize() * len
		} else {
			self
		}
	}
}

/// A bounding box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bb {
	/// Left.
	pub l: f64,
	/// Bottom.
	pub b: f64,
	/// Right.
	pub r: f64,
	/// Top.
	pub t: f64,
}

impl Bb {
	/// Whether the boxes overlap or touch.
	pub fn intersects(self, o: Bb) -> bool {
		self.l <= o.r && o.l <= self.r && self.b <= o.t && o.b <= self.t
	}

	/// Whether `o` lies inside and touches no edge.
	pub fn contains(self, o: Bb) -> bool {
		self.l < o.l && self.r > o.r && self.b < o.b && self.t > o.t
	}

	/// Whether `p` lies inside and touches no edge.
	pub fn contains_vect(self, p: Vect) -> bool {
		self.l < p.x && self.r > p.x && self.b < p.y && self.t > p.y
	}

	/// The box around both.
	pub fn merge(self, o: Bb) -> Bb {
		Bb {
			l: min(self.l, o.l),
			b: min(self.b, o.b),
			r: max(self.r, o.r),
			t: max(self.t, o.t),
		}
	}

	/// The box around this one and `p`.
	pub fn expand(self, p: Vect) -> Bb {
		self.merge(Bb {
			l: p.x,
			b: p.y,
			r: p.x,
			t: p.y,
		})
	}

	/// The point of the box nearest to `p`.
	pub fn clamp_vect(self, p: Vect) -> Vect {
		v(min(max(self.l, p.x), self.r), min(max(self.b, p.y), self.t))
	}

	/// `p` moved by whole widths and heights into the box.
	pub fn wrap_vect(self, p: Vect) -> Vect {
		let wrap = |p: f64, low: f64, high: f64| {
			let size = (high - low).abs();
			let rest = (p - low) % size;
			(if rest > 0.0 { rest } else { rest + size }) + low
		};
		v(wrap(p.x, self.l, self.r), wrap(p.y, self.b, self.t))
	}
}
