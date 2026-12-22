//! The spatial hash: which shapes are near each other.
//!
//! The order in which it finds pairs is the order in which the solver works, so chains, table sizes and hash functions
//! are the original's. A chain is a `Vec` with its head at the end.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::budget::{Budget, Charge};
use crate::shape::Shape;
use crate::space::Hooks;
use crate::vect::{Bb, Vect, min};

const PRIMES: [usize; 29] = [
	5, 13, 23, 47, 97, 193, 389, 769, 1543, 3079, 6151, 12289, 24593, 49157, 98317, 196613, 393241, 786433, 1572869,
	3145739, 6291469, 12582917, 25165843, 50331653, 100663319, 201326611, 402653189, 805306457, 1610612741,
];

/// Places in chains are paid for in blocks.
const BLOCK: usize = 1024;

fn next_prime(n: usize) -> usize {
	PRIMES.into_iter().find(|&p| n <= p).unwrap_or(PRIMES[28])
}

/// A shape's entry in the grid. Without the shape it is an orphan, left in its cells until a query meets it.
#[derive(Debug)]
struct Handle {
	shape: RefCell<Option<Rc<Shape>>>,
	id: u32,
	stamp: Cell<u32>,
	_charge: Charge,
}

impl Handle {
	fn is(&self, shape: &Rc<Shape>) -> bool {
		self.shape.borrow().as_ref().is_some_and(|s| Rc::ptr_eq(s, shape))
	}
}

type Chains = Vec<Vec<Rc<Handle>>>;

#[derive(Debug)]
pub(crate) struct Grid {
	/// The size of a cell.
	dim: Cell<f64>,
	cells: RefCell<Chains>,
	cells_charge: RefCell<Charge>,
	handles: RefCell<Chains>,
	entries: Cell<usize>,
	stamp: Cell<u32>,
	budget: Rc<Budget>,
	/// Free places in chains that are paid for.
	free: Cell<usize>,
	blocks: RefCell<Vec<Charge>>,
}

/// The number of a cell. Out of range it is the farthest one, where the original's is undefined.
fn floor(f: f64) -> i32 {
	f.floor() as i32
}

fn hash(x: i32, y: i32, n: usize) -> usize {
	((x as u32).wrapping_mul(1640531513) ^ (y as u32).wrapping_mul(2654435789)) as usize % n.max(1)
}

fn chains(n: usize) -> Chains {
	(0..n).map(|_| Vec::new()).collect()
}

fn pay_cells(budget: &Rc<Budget>, n: usize) -> Option<Charge> {
	Charge::new(budget, n.checked_mul(size_of::<Vec<Rc<Handle>>>())?)
}

impl Grid {
	pub(crate) fn new(budget: &Rc<Budget>) -> Option<Grid> {
		let n = next_prime(1000);
		Some(Grid {
			dim: Cell::new(100.0),
			cells_charge: RefCell::new(pay_cells(budget, n)?),
			cells: RefCell::new(chains(n)),
			handles: RefCell::new(chains(next_prime(0))),
			entries: Cell::new(0),
			stamp: Cell::new(1),
			budget: budget.clone(),
			free: Cell::new(0),
			blocks: RefCell::default(),
		})
	}

	/// Gives the grid other cells and fills them; `false` when the budget is used up.
	pub(crate) fn resize(&self, dim: f64, count: usize) -> bool {
		let n = next_prime(count);
		let Some(charge) = pay_cells(&self.budget, n) else {
			return false;
		};
		self.clear();
		self.dim.set(dim);
		self.cells.replace(chains(n));
		self.cells_charge.replace(charge);
		self.rehash()
	}

	pub(crate) fn is_empty(&self) -> bool {
		self.entries.get() == 0
	}

	pub(crate) fn contains(&self, shape: &Rc<Shape>) -> bool {
		self.find(shape).is_some()
	}

	fn find(&self, shape: &Rc<Shape>) -> Option<Rc<Handle>> {
		let handles = self.handles.borrow();
		let chain = &handles[shape.id as usize % handles.len()];
		chain.iter().rev().find(|h| h.is(shape)).cloned()
	}

	/// Puts the shape in the cells under its box; `false` when the budget is used up.
	pub(crate) fn insert(&self, shape: &Rc<Shape>) -> bool {
		let hand = match self.find(shape) {
			Some(h) => h,
			None => {
				let Some(charge) = Charge::new(&self.budget, 2 * size_of::<Handle>()) else {
					return false;
				};
				let hand = Rc::new(Handle {
					shape: RefCell::new(Some(shape.clone())),
					id: shape.id,
					stamp: Cell::new(0),
					_charge: charge,
				});
				self.keep(&hand);
				hand
			}
		};
		self.hash_handle(&hand, shape.bb())
	}

	fn keep(&self, hand: &Rc<Handle>) {
		let mut handles = self.handles.borrow_mut();
		let n = handles.len();
		handles[hand.id as usize % n].push(hand.clone());
		self.entries.set(self.entries.get() + 1);
		if self.entries.get() >= n {
			let n = next_prime(n + 1);
			let old = std::mem::replace(&mut *handles, chains(n));
			for hand in old.into_iter().flat_map(|chain| chain.into_iter().rev()) {
				handles[hand.id as usize % n].push(hand);
			}
		}
	}

	pub(crate) fn remove(&self, shape: &Rc<Shape>) {
		let mut handles = self.handles.borrow_mut();
		let n = handles.len();
		let chain = &mut handles[shape.id as usize % n];
		if let Some(i) = chain.iter().rposition(|h| h.is(shape)) {
			chain.remove(i).shape.replace(None);
			self.entries.set(self.entries.get() - 1);
		}
	}

	/// Puts the shape where it is now, if the grid has it; `false` when the budget is used up.
	pub(crate) fn move_shape(&self, shape: &Rc<Shape>) -> bool {
		if !self.contains(shape) {
			return true;
		}
		self.remove(shape);
		self.insert(shape)
	}

	fn clear(&self) {
		let mut freed = 0;
		for chain in self.cells.borrow_mut().iter_mut() {
			freed += chain.len();
			chain.clear();
		}
		self.free.set(self.free.get() + freed);
	}

	/// Puts every shape in its cells again; `false` when the budget is used up.
	pub(crate) fn rehash(&self) -> bool {
		self.clear();
		self.each(|shape| match self.find(shape) {
			Some(hand) if !self.hash_handle(&hand, shape.bb()) => Err(()),
			_ => Ok(()),
		})
		.is_ok()
	}

	fn hash_handle(&self, hand: &Rc<Handle>, bb: Bb) -> bool {
		self.each_cell(bb, |cell| if self.link(cell, hand) { Ok(()) } else { Err(()) })
			.is_ok()
	}

	fn holds(&self, cell: usize, hand: &Rc<Handle>) -> bool {
		let cells = self.cells.borrow();
		cells
			.get(cell)
			.is_some_and(|c| c.iter().rev().any(|h| Rc::ptr_eq(h, hand)))
	}

	/// Makes the shape the head of a cell's chain, unless the chain has it; `false` when the budget is used up.
	fn link(&self, cell: usize, hand: &Rc<Handle>) -> bool {
		if self.holds(cell, hand) {
			return true;
		}
		if self.free.get() == 0 {
			let Some(block) = Charge::new(&self.budget, BLOCK * size_of::<Rc<Handle>>()) else {
				return false;
			};
			self.blocks.borrow_mut().push(block);
			self.free.set(BLOCK);
		}
		if let Some(chain) = self.cells.borrow_mut().get_mut(cell) {
			chain.push(hand.clone());
			self.free.set(self.free.get() - 1);
		}
		true
	}

	/// Calls `f` with each cell under the box.
	fn each_cell<E>(&self, bb: Bb, mut f: impl FnMut(usize) -> Result<(), E>) -> Result<(), E> {
		let dim = self.dim.get();
		let (l, r) = (floor(bb.l / dim), floor(bb.r / dim));
		let (b, t) = (floor(bb.b / dim), floor(bb.t / dim));
		if l > r || b > t {
			return Ok(());
		}
		let n = self.cells.borrow().len();
		let side = |low: i32, high: i32| u64::from(high.abs_diff(low)) + 1;
		if side(l, r).saturating_mul(side(b, t)) > 4 * n as u64 {
			// It covers more than there are cells: once each will do.
			return (0..n).try_for_each(f);
		}
		for i in l..=r {
			for j in b..=t {
				f(hash(i, j, n))?;
			}
		}
		Ok(())
	}

	/// Calls `f` with each shape in the grid. `f` may move shapes.
	pub(crate) fn each<E>(&self, mut f: impl FnMut(&Rc<Shape>) -> Result<(), E>) -> Result<(), E> {
		let len = |i: usize| self.handles.borrow().get(i).map(Vec::len);
		let mut i = 0;
		while let Some(n) = len(i) {
			for k in (0..n).rev() {
				let hand = self.handles.borrow().get(i).and_then(|c| c.get(k)).cloned();
				let shape = hand.and_then(|h| h.shape.borrow().clone());
				if let Some(shape) = shape {
					f(&shape)?;
				}
			}
			i += 1;
		}
		Ok(())
	}

	/// Calls `f` with the shapes of a cell that this query did not see yet, the head of the chain first.
	fn chain<E>(
		&self,
		cell: usize,
		of: Option<&Rc<Shape>>,
		f: &mut impl FnMut(&Rc<Shape>) -> Result<(), E>,
	) -> Result<(), E> {
		let len = || self.cells.borrow().get(cell).map_or(0, Vec::len);
		let mut i = len();
		while i > 0 {
			i -= 1;
			let hand = self.cells.borrow().get(cell).and_then(|c| c.get(i)).cloned();
			let Some(hand) = hand else { continue };
			if hand.stamp.get() == self.stamp.get() {
				continue;
			}
			let other = hand.shape.borrow().clone();
			match other {
				Some(o) if of.is_some_and(|s| Rc::ptr_eq(s, &o)) => {}
				Some(o) => {
					f(&o)?;
					hand.stamp.set(self.stamp.get());
				}
				None => {
					if let Some(c) = self.cells.borrow_mut().get_mut(cell) {
						let before = c.len();
						c.retain(|h| h.shape.borrow().is_some());
						self.free.set(self.free.get() + before - c.len());
					}
					i = len();
				}
			}
		}
		Ok(())
	}

	/// The end of a query: the next one sees every shape again.
	fn done<T>(&self, result: T) -> T {
		self.stamp.set(self.stamp.get().wrapping_add(1));
		result
	}

	/// Calls `f` with each shape whose cells `shape` shares.
	pub(crate) fn query<H: Hooks>(
		&self,
		shape: &Rc<Shape>,
		hooks: &H,
		mut f: impl FnMut(&Rc<Shape>) -> Result<(), H::Error>,
	) -> Result<(), H::Error> {
		self.done(self.each_cell(shape.bb(), |cell| {
			hooks.tick(1)?;
			self.chain(cell, Some(shape), &mut f)
		}))
	}

	/// Fills the grid again and calls `f` with each pair of shapes that share a cell.
	pub(crate) fn query_rehash<H: Hooks>(
		&self,
		hooks: &H,
		mut f: impl FnMut(&Rc<Shape>, &Rc<Shape>) -> Result<(), H::Error>,
	) -> Result<(), H::Error> {
		self.clear();
		self.each(|shape| {
			let Some(hand) = self.find(shape) else {
				return Ok(());
			};
			self.done(self.each_cell(shape.bb(), |cell| {
				hooks.tick(1)?;
				if self.holds(cell, &hand) {
					return Ok(());
				}
				self.chain(cell, Some(shape), &mut |other| f(shape, other))?;
				if self.link(cell, &hand) {
					Ok(())
				} else {
					Err(hooks.full())
				}
			}))
		})
	}

	/// Calls `f` with the shapes in the cell of a point.
	pub(crate) fn point_query<E>(&self, p: Vect, mut f: impl FnMut(&Rc<Shape>) -> Result<(), E>) -> Result<(), E> {
		let dim = self.dim.get();
		let n = self.cells.borrow().len();
		self.done(self.chain(hash(floor(p.x / dim), floor(p.y / dim), n), None, &mut f))
	}

	/// Calls `f` with the shapes in the cells on the way from `a` to `b`, as far as `until`. `f` tells how far to go on.
	pub(crate) fn segment_query<H: Hooks>(
		&self,
		(a, b): (Vect, Vect),
		mut until: f64,
		hooks: &H,
		mut f: impl FnMut(&Rc<Shape>) -> Result<f64, H::Error>,
	) -> Result<(), H::Error> {
		let (a, b) = (a * (1.0 / self.dim.get()), b * (1.0 / self.dim.get()));
		let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
		if !(dx + dy).is_finite() {
			// The original never comes to the end.
			return Ok(());
		}
		let (mut x, mut y) = (floor(a.x), floor(a.y));
		let start = |from: f64, to: f64| {
			if to > from {
				(1, (from + 1.0).floor() - from)
			} else {
				(-1, from - from.floor())
			}
		};
		let ((x_inc, h), (y_inc, v)) = (start(a.x, b.x), start(a.y, b.y));
		let per = |d: f64| if d == 0.0 { f64::INFINITY } else { 1.0 / d };
		let (dt_dx, dt_dy) = (per(dx), per(dy));
		// The original goes past the first cell of a way down or left that starts on the edge of a cell.
		let first = |part: f64, dt: f64| if dt.is_finite() { part * dt } else { dt };
		let (mut next_h, mut next_v) = (first(h, dt_dx), first(v, dt_dy));
		let n = self.cells.borrow().len();
		let mut t = 0.0;
		let mut walk = || {
			while t < until {
				hooks.tick(1)?;
				let mut far = 1.0;
				self.chain(hash(x, y, n), None, &mut |shape| {
					far = min(far, f(shape)?);
					Ok(())
				})?;
				until = min(until, far);
				if next_v < next_h {
					y = y.wrapping_add(y_inc);
					t = next_v;
					next_v += dt_dy;
				} else {
					x = x.wrapping_add(x_inc);
					t = next_h;
					next_h += dt_dx;
				}
			}
			Ok(())
		};
		self.done(walk())
	}
}
