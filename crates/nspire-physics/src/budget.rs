//! The memory that all spaces, bodies, shapes and constraints of a program share.

use std::cell::Cell;
use std::rc::Rc;

/// Bytes that objects may still take, and the number of the next shape.
#[derive(Debug)]
pub struct Budget {
	left: Cell<usize>,
	shapes: Cell<u32>,
}

impl Budget {
	/// A budget of `bytes`.
	pub fn new(bytes: usize) -> Rc<Budget> {
		Rc::new(Budget {
			left: Cell::new(bytes),
			shapes: Cell::default(),
		})
	}

	pub(crate) fn next_id(&self) -> u32 {
		self.shapes.replace(self.shapes.get().wrapping_add(1))
	}

	/// The bytes that are left.
	pub fn left(&self) -> usize {
		self.left.get()
	}

	pub(crate) fn take(&self, bytes: usize) -> bool {
		let left = self.left.get().checked_sub(bytes);
		if let Some(left) = left {
			self.left.set(left);
		}
		left.is_some()
	}

	pub(crate) fn give(&self, bytes: usize) {
		self.left.set(self.left.get() + bytes);
	}
}

/// The bytes of one object, given back when it goes.
#[derive(Debug)]
pub(crate) struct Charge(Rc<Budget>, usize);

impl Charge {
	pub(crate) fn new(budget: &Rc<Budget>, bytes: usize) -> Option<Charge> {
		budget.take(bytes).then(|| Charge(budget.clone(), bytes))
	}
}

impl Drop for Charge {
	fn drop(&mut self) {
		self.0.give(self.1);
	}
}
